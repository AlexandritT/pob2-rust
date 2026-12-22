#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
results="$work/results"
# Summarise Rust diagnostics separately from numeric comparisons. No Lua or
# Docker is needed to inspect an imported build or a group of fixtures.
if [[ ${1:-} == --limitations ]]; then
    shift
    POB_PARITY_LIMITATIONS=1 cargo run --locked --quiet -p pob-core --example parity -- "$@" > "$work/diagnostics"
    awk -F '\t' -v counts="$work/counts" '
        $1!="BUILD" {bad=1; exit}
        $2!="" {partial++; for(i=2;i<=NF;i++) seen[$i]++}
        END {
            if (bad || !NR) {print "Expected build fixtures or --build paths" > "/dev/stderr"; exit 1}
            printf "Builds reporting limitations %d / %d (%.2f%%)\n",partial,NR,100*partial/NR
            for (label in seen) printf "%7d  %s\n", seen[label],label > counts
        }
    ' "$work/diagnostics"
    if [[ -s $work/counts ]]; then
        LC_ALL=C sort -k1,1nr -k2 "$work/counts" | sed -n '1,15p'
    fi
    exit 0
fi
# Inventory the exact output keys referenced by the pinned Calcs tab. A
# referenced field is counted once, regardless of how many builds expose it.
# This measures test breadth only. It does not execute the comparisons.
if [[ ${1:-} == --inventory ]]; then
    shift
    missing=0
    if [[ ${1:-} == --missing ]]; then
        missing=1
        shift
    fi
    cargo run --locked --quiet -p pob-core --example parity -- "$@" |
        awk -F '\t' '{n=split($2,stats," ");for(i=1;i<=n;i++){split(stats[i],field,"=");seen[field[1]]=1}}END{for(k in seen) print k}' > "$work/keys"
    test -s "$work/keys"
    docker compose run --rm -T -v "$PWD/scripts/calcs-fields.lua:/tmp/calcs-fields.lua:ro" -e "SHOW_MISSING=$missing" -v "$work/keys:/tmp/keys:ro" busted-tests sh -c 'cd src && LUA_PATH="../runtime/lua/?.lua;../runtime/lua/?/init.lua;;" luajit -' <<'LUA'
dofile("HeadlessWrapper.lua")
local all, sections = dofile("/tmp/calcs-fields.lua")
local keys = {}
for key in io.lines("/tmp/keys") do keys[key] = true end
local function report(name, fields)
    local n, checked, missing = 0, 0, {}
    for key in pairs(fields) do
        n = n + 1
        if keys[key] then checked = checked + 1 else table.insert(missing, key) end
    end
    if n > 0 then
        print(string.format("%-24s %4d / %4d   %5.1f%%", name, checked, n, checked * 100 / n))
        if os.getenv("SHOW_MISSING") == "1" and fields ~= all and #missing > 0 then
            table.sort(missing)
            print("    " .. table.concat(missing, ", "))
        end
    end
end
print("Calcs output names present in generated comparisons")
for _, section in ipairs(sections) do
    report(section.name, section.fields)
end
report("Distinct fields", all)
LUA
    exit 0
fi

# Headless PoB retains some state between imports. Start a fresh process for
# each batch so memory use stays bounded as the fixture library grows.
cargo run --locked --quiet -p pob-core --example parity -- "$@" > "$work/all"
test -s "$work/all"
split -l 160 "$work/all" "$work/cases-"
for cases in "$work"/cases-*; do
    echo "Comparing batch ${cases##*-}"
    docker compose run --rm -T -v "$PWD/scripts/calcs-fields.lua:/tmp/calcs-fields.lua:ro" -v "$cases:/tmp/parity.tsv:ro" busted-tests sh -c 'cd src && LUA_PATH="../runtime/lua/?.lua;../runtime/lua/?/init.lua;;" luajit -'  > "$results" <<'LUA'
dofile("HeadlessWrapper.lua")
local count, checks, errors = 0, 0, 0
local index = dofile("/tmp/calcs-fields.lua")
local names = {}
for key in pairs(index) do
    local hand, stat = key:match("^(%w+)%.(%w+)$")
    table.insert(names, {key=key, hand=hand, stat=stat or key})
end
local present, checked, nonzero, checkedNonzero = 0, 0, 0, 0
for row in io.lines("/tmp/parity.tsv") do
    local class, expected, xml = row:match("^(.-)\t(.-)\t(.+)$")
    assert(xml, "invalid parity fixture")
    xml = xml:gsub(string.char(30), "\n")
    -- Skill UUIDs can repeat across unrelated builds. A cached sword attack
    -- from an earlier row must not drive this build's trigger frequency.
    wipeGlobalCache()
    loadBuildFromXML(xml, "Parity")
    assert(not launch.promptMsg, launch.promptMsg)
    assert(build.spec.curClassName == class, class)
    for id in xml:match(' nodes="(.-)"'):gmatch("%d+") do
        assert(build.spec.allocNodes[tonumber(id)], "missing passive " .. id)
    end
    local output = build.calcsTab.mainOutput
    local mainSkill = build.calcsTab.mainEnv.player.mainSkill
    local lifeUsed=mainSkill.skillModList:GetMultiplier("LifeFlaskChargeConsumed",mainSkill.skillCfg)
    local manaUsed=mainSkill.skillModList:GetMultiplier("ManaFlaskChargeConsumed",mainSkill.skillCfg)
    local extraCharge = mainSkill.skillModList:Sum("BASE",mainSkill.skillCfg,"AdditionalChargeChance")
    local stones = mainSkill.skillModList:Sum("BASE",mainSkill.skillCfg,"ActiveSkitteringStoneLimit")
    local skill = xml:match('skillId="(.-)"')
    -- Cached groups retain their supports but have no active skill. Verify
    -- regenerated groups and cached links, including distinct equipment slots.
    local function grant(source)
        return source and (source:match("^Tree:") or source:match("^Item:"))
    end
    if xml:find('source="Tree:',1,true) or xml:find('removedSource="Tree:',1,true)
        or xml:find('source="Item:',1,true) or xml:find('removedSource="Item:',1,true) then
        skill = nil
        local tabs = build.skillsTab
        local cache = tabs.skillSets[tabs.activeSkillSetId].removedSocketGroupList
        local active = 0
        for _, section in ipairs(common.xml.ParseXML(xml)[1]) do
            if section.elem == "Skills" then
                for _, set in ipairs(section) do
                    if set.elem == "SkillSet" and set.attrib.id == section.attrib.activeSkillSet then
                        for _, group in ipairs(set) do
                            local a = group.attrib
                            if group.elem == "Skill" then
                                local actual
                                if a.removed ~= "true" then
                                    active = active + 1
                                    if active == 1 and group[1] then skill = group[1].attrib.skillId end
                                    if grant(a.source) then
                                        actual = assert(tabs.socketGroupList[active], a.source)
                                        assert(actual.source == a.source, a.source)
                                        local first = actual.gemList[1]
                                        assert((first.sourceLevel or first.level) == tonumber(group[1].attrib.level), a.source)
                                        if a.source:match("^Item:") then assert(actual.slot == a.slot, a.source) end
                                    end
                                elseif grant(a.removedSource) then
                                    local key = table.concat({a.removedSource, a.removedSlot or "", a.removedSkillId}, "\0")
                                    actual = assert(cache[key], a.removedSource)
                                    assert((actual.includeInFullDPS or false) == (a.includeInFullDPS == "true"), a.removedSource)
                                end
                                if actual then
                                    assert(#actual.gemList == #group, "grant group size")
                                    for i, gem in ipairs(group) do
                                        assert(actual.gemList[i].skillId == gem.attrib.skillId, gem.attrib.skillId)
                                    end
                                end
                            end
                        end
                    end
                end
            end
        end
    end
    if skill then
        assert(build.skillsTab.socketGroupList[1].gemList[1].skillId == skill, skill)
    end
    local selectedGroup = build.skillsTab.socketGroupList[build.mainSocketGroup]
    local selectedGem = selectedGroup and selectedGroup.gemList[1]
    if selectedGem and selectedGem.skillId and selectedGem.skillId:match("^CommandSquire") then
        assert(mainSkill.activeEffect.grantedEffect.id=="MeleeUnarmedPlayer", "Changed Squire command fallback for "..selectedGem.skillId)
    end
    -- PoB can retain a gem in the group but fall back to a default
    -- unarmed attack when the active skill is disabled or incompatible.
    if skill and skill~="MeleeUnarmedPlayer" and expected:find(" TotalDPS=0 ",1,true) and not expected:find("MainHand.",1,true) then
        assert(mainSkill.activeEffect.grantedEffect.id~="MeleeUnarmedPlayer","Unexpected unarmed fallback for "..skill)
    end
    -- Acidic Concoction and Earthquake can set the radius twice in either order.
    -- Check both independent source values and the exact result for the
    -- source selected by this Lua process. Never accept an arbitrary radius.
    local radii
    local useLow
    if expected:find("RadiusBaseLow=",1,true) then
        local main = build.calcsTab.mainEnv.player.mainSkill
        radii = {}
        for _,entry in ipairs(main.skillModList:List(main.skillCfg,"SkillData")) do
            if entry.key == "radius" then table.insert(radii,entry.value) end
        end
        assert(#radii==2 and main.skillData.radius==radii[2],"changed radius precedence")
        table.sort(radii)
        useLow=main.skillData.radius==radii[1]
    end
    -- CalcActiveSkill reads the scalar while merging each local stat.
    -- Identify the order from the original modifier list, independently
    -- of the output values, then check the same branch for every field.
    local lateQuality = 0
    if expected:find("~",1,true) then
        local source="Skill:"..mainSkill.activeEffect.grantedEffect.id
        local applied = false
        for _,mod in ipairs(mainSkill.baseSkillModList) do
            if mod.source==source then
                if mod.name=="Multiplier:ConsumedFrenzyChargeEffect" then
                    applied=true
                elseif not applied and mod[1] and mod[1].scalar=="ConsumedFrenzyChargeEffect" then
                    if mod.name=="SplitCount" or mod.name=="ChainCountMax" then
                        lateQuality=lateQuality+1
                    elseif mod.name=="Damage" then
                        lateQuality=lateQuality+(mod[1].type=="MultiplierThreshold" and 2 or 4)
                    end
                end
            end
        end
        assert(applied and lateQuality<=7,"missing local charge quality on "..source)
    end
    local curses = {}
    local curseCount=0
    for _,curse in ipairs(build.calcsTab.mainEnv.curseSlots or {}) do
        if not curse.isMark then
            curses[curse.name:gsub(" ","")]=1
            curseCount=curseCount+1
        end
    end
    -- ItemsTab includes global instant recovery in the per-use tooltip.
    -- CalcPerform uses only the flask-local value for ongoing recovery.
    local instant = {}
    for i=1,2 do
        local slot=build.itemsTab.slots["Flask "..i]
        local item=slot and build.itemsTab.items[slot.selItemId]
        if item and item.flaskData then
            local kind, data=item.base.subType,item.flaskData
            local db=build.calcsTab.mainEnv.modDB
            local fraction=(data.instantPerc+db:Sum("BASE",nil,"FlaskInstantRecovery",kind.."FlaskInstantRecovery"))/100
            local effect=1+db:Sum("INC",{actor="player"},"FlaskEffect")/100
            local recovery="Flask"..kind.."Recovery"
            local amount=data[kind:lower().."Base"]*fraction*(1+db:Sum("INC",nil,recovery)/100)*db:More(nil,recovery)
            local low=kind=="Life" and math.max(0,db:More(nil,"FlaskLifeRecoveryLowLife")-1) or 0
            local key=kind.."Flask"..i.."Instant"
            instant[key]=amount*(effect+low)
            if kind=="Life" then
                instant[key.."ES"]=db:Flag(nil,"LifeFlaskAppliesToEnergyShield") and instant[key] or 0
                if db:Flag(nil,"LifeFlaskDoesNotApply") then instant[key]=0 end
            end
        end
    end
    local points
    if expected:find(" PassivesUsed=",1,true) then
        -- Read the actual point display. Estimating level must not edit
        -- these manually levelled comparison fixtures.
        build:EstimatePlayerProgress()
        local display=build.controls.pointDisplay
        local text=display.str:gsub("%^x%x%x%x%x%x%x",""):gsub("%^%d","")
        local used, maximum, setMax=text:match("^%s*(%d+)%s*/%s*(%d+)%s+%d+%s*/%s*(%d+)")
        local _,asc,_,sockets,one,two,three=build.spec:CountAllocNodes()
        points={PassivesUsed=tonumber(used),PassivesMax=tonumber(maximum),AscendancyUsed=asc,SocketsUsed=sockets,
            WeaponSet1Used=one,WeaponSet2Used=two,WeaponSet3Used=three,WeaponSetMax=tonumber(setMax),
            RequiredLevel=tonumber(display.req:match("Required Level: (%d+)"))}
    end
    local fields, compared = 0, {}
    for key, expectedValue in expected:gmatch("([%w.:]+)=([^ ]+)") do
        if expectedValue:find("~",1,true) then
            expectedValue=expectedValue:match("~"..lateQuality..":([^~]+)") or expectedValue:match("^[^~]+")
        end
        local hand, stat = key:match("^(%w+)%.(%w+)$")
        if radii and (key=="AreaOfEffectRadius" or key=="AreaOfEffectRadiusMetres") then
            local high,low = expectedValue:match("^([^|]+)|([^|]+)$")
            expectedValue=useLow and low or high
        end
        local value = (expectedValue == "unlimited" or expectedValue == "inf") and math.huge or assert(tonumber(expectedValue))
        local actual = hand and output[hand] and output[hand][stat] or nil
        if hand == "MinionHit" and output.Minion then
            actual = (output.Minion.MainHand or output.Minion)[stat]
        end
        if not hand then actual = output[key] or instant[key] or (points and points[key]) end
        -- CalcPerform leaves zero requirements unset.
        if key=="ReqStr" or key=="ReqDex" or key=="ReqInt" then actual=output[key] or 0 end
        if key:match("^Req%a+String$") and type(actual)=="string" and actual:sub(1,#colorCodes.NEGATIVE)==colorCodes.NEGATIVE then
            actual=-assert(tonumber(actual:sub(1+#colorCodes.NEGATIVE)))
        end
        if key=="PierceCountString" then
            if actual=="All targets" then actual=math.huge elseif actual=="Cannot pierce" then actual=-1 end
        end
        if key=="RemnantsAffectAllies" then actual=output.RemnantsAffectAllies and 1 or 0 end
        -- A missing trigger rule is different from a configured trigger
        -- that cannot find a source. Detect new upstream handlers even
        -- when the resulting fallback speed happens to stay the same.
        if key=="TriggerUsesOwnRate" then
            local configured = require("Modules.CalcBase").hasTriggerConfig(mainSkill)
                or (mainSkill.triggeredBy and mainSkill.skillData.energyPerCastTimeMs)
            actual = (not configured and not output.SkillTriggerRate) and 1 or 0
        end
        if key=="LifeFlaskChargeConsumed" then actual=lifeUsed end
        if key=="ManaFlaskChargeConsumed" then actual=manaUsed end
        if key=="AdditionalChargeChance" then actual=extraCharge end
        if key=="CombatFrenzyCooldown" or key=="PlagueBearerMaxDamage" then
            actual=build.calcsTab.mainEnv.modDB:Sum("BASE",nil,key)
        end
        if key=="WarcryBuffPower" then
            local db=build.calcsTab.mainEnv.modDB
            actual=db:Override(nil,"WarcryPower") or math.max(db:Sum("BASE",nil,"WarcryPower")*(1+db:Sum("INC",nil,"WarcryPower")/100),db:Sum("BASE",nil,"MinimumWarcryPower"))
        end
        if key=="NativeSealCount" then actual=mainSkill.skillModList:Sum("BASE",mainSkill.skillCfg,"SealCount") end
        if key=="CanArmourBreak" then actual=build.calcsTab.mainEnv.modDB:GetCondition("CanArmourBreak") and 1 or 0 end
        if key=="ActiveSkitteringStoneLimit" then actual=stones end
        if key=="ApplyCriticalWeakness" then actual=build.calcsTab.mainEnv.modDB:Flag(nil,"ApplyCriticalWeakness") and 1 or 0 end
        if key=="LootQuantity" or key=="LootRarity" then actual=build.calcsTab.mainEnv.modDB:Sum("INC",nil,key) end
        if key=="CurseCount" then actual=curseCount end
        if hand=="Curse" then actual=curses[stat] end
        if key=="CorruptedBloodAmount" then actual=build.calcsTab.mainEnv.player.mainSkill.skillData.CorruptedBloodAmount end
        if hand=="Inc" or hand=="Base" then
            local db=build.calcsTab.mainEnv.player.modDB
            -- CalcSections combines the flask-wide and resource-specific modifiers.
            local common=stat:match("^Life(FlaskCharges%a+)$") or stat:match("^Mana(FlaskCharges%a+)$")
            actual=common and db:Sum("INC",nil,stat,common) or db:Sum(hand:upper(),nil,stat)
        end
        if key=="AddedFreezeThreshold" then actual=build.calcsTab.mainEnv.player.modDB:Sum("BASE",nil,"FreezeThreshold") end
        if key=="IncreasedFreezeThreshold" then actual=build.calcsTab.mainEnv.player.modDB:Sum("INC",nil,"FreezeThreshold") end
        if key=="AllocatedConnectedNotable" then actual=build.calcsTab.mainEnv.player.modDB:Sum("BASE",nil,"Multiplier:AllocatedConnectedNotable") end
        if key=="ActiveWeaponSet" then actual=build.calcsTab.mainEnv.weaponSet end
        if key=="LinkedSupports" then actual=#build.calcsTab.mainEnv.player.mainSkill.effectList-1 end
        if key=="RadiusBaseLow" then actual=radii[1] end
        if key=="RadiusBaseHigh" then actual=radii[2] end
        if key:match("SupportGems$") then actual=build.calcsTab.mainEnv.modDB:GetMultiplier(key) end
        if key=="MinionPresenceCount" then actual=build.calcsTab.mainEnv.player.modDB:GetMultiplier("MinionPresenceCount") end
        if not (type(actual) == "number" and (value == actual or math.abs(value - actual) <= 1e-8)) then
            errors = errors + 1
            io.stderr:write(string.format("Case %d %s L%d %s %s Rust %s PoB %s\n",
                count + 1, class, build.characterLevel, skill or "", key, expectedValue, tostring(actual)))
        end
        compared[key] = true
        fields = fields + 1
    end
    -- Missing values stay in the denominator. Strings, flags and missing
    -- Lua outputs cannot participate in a numeric comparison.
    for _, field in ipairs(names) do
        local actor = output
        if field.hand then actor = output[field.hand] end
        local value = type(actor) == "table" and actor[field.stat]
        if type(value) == "number" then
            present = present + 1
            if compared[field.key] then checked = checked + 1 end
            if value ~= 0 then
                nonzero = nonzero + 1
                if compared[field.key] then
                    checkedNonzero = checkedNonzero + 1
                else
                    field.missed = (field.missed or 0) + 1
                    field.example = field.example or mainSkill.activeEffect.grantedEffect.id
                end
            end
        end
    end
    local active = skill and data.skills[skill]
    if active and active.support then
        active = build.calcsTab.mainEnv.player.mainSkill.activeEffect.grantedEffect
    end
    local reservation = active and active.skillTypes[SkillType.HasReservation] and not expected:find(" TotalDPS=",1,true)
    local required = skill and not reservation and 46 or 30
    local weaponAction=mainSkill.skillTypes[SkillType.CrossbowAmmoSkill]
        or (output.TotemPlacementSpeed and output.MainHand and not expected:find(" AverageDamage=",1,true))
    local hands=not weaponAction and (expected:find("MainHand.",1,true) or expected:find("OffHand.",1,true))
    local utility = not hands and expected:find(" Duration=",1,true) and not expected:find(" TotalDot=",1,true) and not expected:find(" AverageHit=",1,true)
    local activeId = build.calcsTab.mainEnv.player.mainSkill.activeEffect.grantedEffect.id
    local timedCast=expected:match(" Speed=[^ ]+ ManaCost=[^ ]+ TotalDPS=0") and (utility or not expected:find("Minion.Life=",1,true))
    if timedCast then
        utility=true
        required=output.Duration and 34 or 33
    elseif expected:find(" WarcryCastTime=",1,true) and not expected:find(" AverageHit=",1,true) then
        utility=true
        required = output.Duration and 34 or 33
    elseif utility then
        required = 34
    elseif hands and expected:find("MainHand.", 1, true) then
        required = expected:find("OffHand.", 1, true) and 68 or 51
        if output.FiringRate then required = required + 9 end
    elseif expected:find("OffHand.",1,true) then
        required = 51
    elseif (output.Minion and expected:find("Minion.Life=",1,true) and not reservation and not expected:find(" AverageHit=",1,true)) or (output.TotemPlacementSpeed and not expected:find(" AverageHit=",1,true)) or build.calcsTab.mainEnv.player.mainSkill.skillTypes[SkillType.CrossbowAmmoSkill] then
        required = 33
    end
    -- Optional fields such as CanArmourBreak must not change the type
    -- of action or add hit and resource checks to a reservation.
    local baseFields = required
    local dots={"Ignite","Poison","Bleed"}
    local function ailmentFields(hit)
        local count=12 -- ten infliction chances and the two enemy stun stats
        if hit.KnockbackChance then count=count+1 end
        if hit.KnockbackDistance then count=count+1 end
        for _,name in ipairs(dots) do
            if hit[name.."DPS"] then count=count+1 end
            if hit[name.."ChancePerHit"] or hit[name.."Chance"] then count=count+1 end
        end
        -- Ignite and Shock source ranges exist even if infliction is disabled.
        for _,name in ipairs({"Ignite","Shock","Poison","Bleed"}) do
            for _,kind in ipairs({"Physical","Fire","Cold","Lightning","Chaos"}) do
                if (hit[name..kind.."Min"] or 0)~=0 or (hit[name..kind.."Max"] or 0)~=0 then count=count+2 end
            end
        end
        return count
    end
    local function ailmentTotals(actor)
        local count=actor.EnemyAilmentThreshold and 1 or 0
        for _,stat in ipairs({"FreezeDurationMod","ShockChance","ShockDuration","ShockEffectMod","ChillDuration","ChillEffectMod"}) do
            if actor[stat] then count=count+1 end
        end
        for _,name in ipairs(dots) do
            if actor[name.."ChancePerHit"] then
                count=count+6
                if actor[name.."EffMult"] then count=count+3 end
            end
        end
        return count
    end
    local function hitFields(hit)
        local count=4 -- range, critical effect and chance before accuracy
        if hit.PreBifurcateCritChance then count=count+1 end
        if hit.CritBifurcates then count=count+1 end
        for _,kind in ipairs({"Physical","Fire","Cold","Lightning","Chaos"}) do
            if hit[kind.."EffMult"] then count=count+3 end -- mitigation and both pre-mitigation averages
        end
        return count
    end
    if hands then
        required=required+3+ailmentTotals(output) -- accuracy, hit chance and attack time
        for _,name in ipairs(dots) do
            if output[name.."Chance"] then required=required+1 end
            if output[name.."DPS"] then required=required+1 end
        end
    end
    if hands and expected:find("MainHand.", 1, true) then required = required + ailmentFields(output.MainHand) + hitFields(output.MainHand) + 1 end
    if expected:find("OffHand.", 1, true) then required = required + ailmentFields(output.OffHand) + hitFields(output.OffHand) + 1 end
    if baseFields == 46 then required = required + 2 + ailmentFields(output) + hitFields(output) + ailmentTotals(output) end
    if stones>0 then required=required+1 end
    if output.CurseDelay and timedCast then required=required+3 end
    if output.SealMax then
        required=required+3
    end
    if hands or expected:find(" AverageHit=",1,true) then
        required=required+3 -- repeats and burst
        required=required+2 -- attack critical rolls or spell hit chance and damage
    end
    if expected:find(" DpsMultiplier=",1,true) then required=required+1 end
    if (output.ArmourBreakPerHit or 0)>0 then required=required+1 end
    if hands and activeId=="FreezingSalvoPlayer" then required=required+1 end
    if (hands and (activeId=="GaleStrikePlayer" or activeId=="PoisonBurstArrowPlayer")
        and build.calcsTab.mainEnv.useAltGemQualityStats and (output.GemQuality or 0)>0)
        or (output.ArmourBreakPerHit or 0)>0 or xml:find('skillId="SupportUulNetolsEmbracePlayer"',1,true)
        or build.calcsTab.mainEnv.modDB:GetCondition("CanArmourBreak")
        or expected:find(" CanArmourBreak=",1,true) then required=required+1 end
    if expected:find(" TriggerUsesOwnRate=",1,true) then required=required+1 end
    if output.MaxEnergy and output.SkillTriggerRate then
        required=required+3+(output.TriggerRateCap and 1 or 0)
    elseif output.SkillTriggerRate == 0 and not output.EffectiveSourceRate then required=required+1
    elseif output.SkillTriggerRate then required=required+3 end
    if build.calcsTab.mainEnv.player.mainSkill.skillData.CorruptedBloodAmount then required=required+1 end
    if output.TriggerOverlaps then required=required+1 end
    if not reservation and not utility then
        for _,key in ipairs({"ChainMaxString","SplitCountString","ForkCountString"}) do
            if type(output[key])=="number" then required=required+1 end
        end
        if output.PierceCountString then required=required+1 end
        if output.ChainMax then required=required+4 end
        if output.ProjectileSpeedMod then
            required=required+4+(output.PiercedCount and 1 or 0)+(output.SplitCount and 1 or 0)+(output.ForkCountMax and 3 or 0)
        end
    end
    if not utility and baseFields ~= 33 and baseFields ~= 30 then required = required + 3 end
    if output.BlindEffectMod then required=required+1 end
    if output.DecayInflictedTotal then
        required = required + 3
        if output.DecayInflicted then required = required + 1 end
    end
    if not reservation and output.ChaosDot and output.ChaosDot > 0 then required = required + 2 end
    local main = build.calcsTab.mainEnv.player.mainSkill
    -- With damage over time disabled, a pure debuff retains its duration and
    -- a zero TotalDot. PoB omits the damage-type field and has no hit pass.
    local disabledDot = not reservation and not main.activeEffect.statSet.skillFlags.hit
        and (main.skillData.ChaosDot or main.skillData.ColdDot or main.skillData.PhysicalDot)
        and main.skillModList:Flag(main.skillCfg,"DealNoDamageOverTime")
    if disabledDot then required=required+1 end
    -- Physical ground effects can inherit a hit calculation from an attack
    -- or trigger even if their own stat set has hit=false (e.g. Blood Nova).
    local standalonePhysical = activeId=="TornadoPlayer" or activeId=="TriggeredSandDiskBloodGroundPlayer"
    local pureDot = disabledDot or (standalonePhysical and (output.PhysicalDot or 0)>0) or (output.ChaosDot or 0)>0 or (output.ColdDot or 0)>0
    local hitPass=hands or expected:find(" AverageHit=",1,true)
    if expected:find(" DurationMod=",1,true) then
        required=required+2
        for _,name in ipairs({"DurationUptime","DurationSecondaryUptime","DurationTertiaryUptime"}) do
            if output[name] then required=required+1 end
        end
    end
    for _,prefix in ipairs({"","MainHand.","OffHand."}) do
        if expected:find(" "..prefix.."TotalMin=",1,true) then required=required+6 end
    end
    if hitPass and output.HitTime then required=required+2 end
    local summon = expected:find(" Minion.Life=",1,true) and not utility and not reservation
    if (hitPass or summon) and output.Duration then required=required+1 end
    if hitPass or timedCast then
        if output.DurationSecondary then required=required+1 end
        if output.DurationTertiary then required=required+1 end
    end
    if not reservation and ((output.PhysicalDot or 0)>0 or (output.FireDot or 0)>0 or (output.ColdDot or 0)>0) then required = required + 2 end
    if baseFields ~= 30 then required = required + 3 end -- upfront life and both resource rates
    if weaponAction then
        required=required+18 -- culling, hand and player rolls, speed, ailments and warcry multipliers
    elseif not hitPass and expected:find(" EnemyAilmentThreshold=",1,true) then
        required=required+12 -- culling, player cast roll, repeats, ailments and warcry multipliers
    end
    if output.EffectiveCooldown and not reservation then required=required+1 end
    if not reservation and output.Cooldown and output.Cooldown > 0 then required = required + 1 end
    if expected:find("TotalDotDPS=",1,true) and not pureDot then
        required = required + 4 -- freeze, electrocute, heavy stun, pin
        required = required + 39 -- leech, effective base and gain on hit/kill for all three resources
        if expected:find("MainHand.",1,true) and expected:find("OffHand.",1,true) then required=required+3 end
    end
    for _, group in ipairs(build.skillsTab.socketGroupList) do
        if group.includeInFullDPS then required=required+2 break end
    end
    if (output.ESCost or 0)>0 or (output.ESPerSecondCost or 0)>0 then required=required+2 end
    if (output.ESPercentPerSecondCost or 0)>0 then required=required+1 end
    if (output.ManaPercentCost or 0)>0 then required=required+1 end
    if (output.RageCost or 0)>0 then required=required+1 end
    if (output.RagePerSecondCost or 0)>0 then required=required+1 end
    if (output.WardCost or 0)>0 or (output.WardPerSecondCost or 0)>0 then required = required + 2 end
    if (output.ManaPercentPerSecondCost or 0)>0 or ((output.LifePercentCost or 0)==0 and (output.LifePercentPerSecondCost or 0)>0) then required = required + 2 end
    if (output.LifePercentCost or 0)>0 then required = required + 2 end
    for _,kind in ipairs({"Spectre","Totem","Companion"}) do
        if (output[kind.."AllyDamageMitigation"] or 0)~=0 then required=required+2 end
    end
    required=required+12 -- flask and charm breakdown including empty slots
    required=required+2 -- freeze-specific threshold modifiers
    required=required+8 -- specialised evasion ratings and derived attribute, pool and defence values
    required=required+16 -- totem resistances are part of the player defence pass
    if output.SpiritReservedMod then required=required+1 end
    if output.StoredUses then required=required+1 end
    if output.TotemPlacementSpeed then required=required+5 end
    if output.ActiveTotemLimit then required=required+2 end
    if output.FistOfWarUptimeRatio or output.AncestralEmpowermentUptimeRatio or output.AncestralEmpowermentCombinedUptimeRatio or output.AncestralCallUptimeRatio then
        required=required+6
        if output.FistOfWarUptimeRatio or output.AncestralCallUptimeRatio then required=required+1 end
        if output.AncestralEmpowermentCombinedUptimeRatio then required=required+7 end
    end
    if (output.BoostedAttackUptimeRatio or 0)>0 then required=required+4 end
    if expected:find("TotalDotDPS=",1,true) then required=required+2 end -- theoretical warcry multipliers
    if (output.ExertedAttackUptimeRatio or 0)>0 then required=required+4 end
    if output.InfernalCryCalculated then required=required+5 end
    if output.SeismicCryCalculated then required=required+5 end
    if output.AncestralCryCalculated then required=required+5 end
    if expected:find(" WarcryCastTime=",1,true) or expected:find(" InfernalCryCastTime=",1,true) then required=required+2 end
    if output.WarcryEffectMod then required=required+1 end
    if output.WarcryCastTime then
        required=required+1
    end
    if expected:find(" CullPercent=",1,true) then
        required=required+3 -- enemy regeneration modifiers, per attack hand or cast
        if expected:find(" MainHand.Accuracy=",1,true) and expected:find(" OffHand.Accuracy=",1,true) then required=required+3 end
    end
    if output.PerfectTiming then required = required + 1 end
    required=required+2+curseCount -- active curses and curse limit
    if (hands or utility or not expected:find(" AverageHit=",1,true)) and expected:find(" GemLevel=",1,true) then required=required+1 end
    required=required+1 -- ActiveWeaponSet is a property of the calculation environment.
    if build.spec.allocNodes[9988] or build.spec.allocatedSmithBodyArmourNodeCount > 0 then required=required+1 end
    if expected:find(" LinkedSupports=",1,true) then required=required+1 end
    if output.DetonationTime then required=required+1 end
    if output.ChannelTime then required = required + (utility and 2 or 1) end
    if expected:find("Minion.Life=",1,true) then
        required = required + 32 + ailmentFields(output.Minion.MainHand or output.Minion) + ailmentTotals(output.Minion)
        if (output.Minion.FireBuildDegen or 0)>0 then required=required+3 end
    end
    if output.MarkEffectMod or output.AuraEffectMod or output.LinkEffectMod then required=required+1 end
    for _,key in ipairs({"LifeFlask1MaxCharges","LifeFlask2MaxCharges","ManaFlask1MaxCharges","ManaFlask2MaxCharges"}) do
        if output[key] then required=required+(key:find("^Life") and 3 or 2) end
    end
    if lifeUsed~=0 then required=required+1 end
    if manaUsed~=0 then required=required+1 end
    if extraCharge~=0 then required=required+1 end
    if output.StrikeTargets then required=required+1 end
    if output.WeaponRangeMetre then required=required+1 end
    if not hitPass and expected:find(" Speed=",1,true) then required=required+1 end
    if expected:find(" Speed=",1,true) or expected:find("Minion.Life=",1,true) then
        required=required+3 -- leech durations, including non-damaging actions
        if not expected:find("LifeLeechBaseEffective=",1,true) then
            required=required+3 -- player gain on kill without a hit
        end
    end
    if points then required=required+12 end
    required=required+1 -- player skill granting Critical Weakness
    required=required+5 -- loot totals, rarity multiplier and enemy-specific bonuses
    required=required+3 -- attribute requirement warnings
    if output.ParryRangeNonProj then required=required+2 end
    if output.ParryDebuffMagnitudeMod then required=required+1 end
    if output.ActiveMinionLimit then required=required+1 end
    if output.SummonedMinionsPerCast then required=required+1 end
    if output.MinionRevivalSpeed then required=required+1 end
    if output.IceCrystalLife then required=required+1 end
    if output.GemQuality then required=required+1 end
    if output.Spirit == 0 then required=required-2 end
    required=required+(output.Mana == 0 and 2 or 4) -- mana reservation
    if not output.EnergyShieldRecharge then required = required - 1 end
    if not output.EnergyShieldRechargeDelay then required = required - 1 end
    if output.LifeRecharge then required = required + 1 end
    if expected:find("TotalDotDPS=",1,true) then
        required=required+2
        for _, element in ipairs({"Physical","Fire","Cold","Lightning","Chaos"}) do
            if output[element.."DotEffMult"] then required=required+1 end
        end
    end
    if output.Minion then
        local dots = 0
        for _, element in ipairs({"Physical","Fire","Cold","Lightning","Chaos"}) do
            if (output.Minion[element.."Dot"] or 0)>0 then dots=dots+1 end
        end
        if dots>0 then required=required+3+2*dots end
    end
    if output.Minion and output.Minion.Rage and expected:find("Minion.Life=",1,true) then required=required+5 end
    if output.RemnantEffectMod then
        required=required+2
        for _,key in ipairs({"LifeGainPerRemnant","ManaGainPerRemnant","ChaosGainPerFlame","BreachFlameLifeLeech","BreachFlameManaLeech"}) do
            if output[key] then required=required+1 end
        end
    end
    required=required+35 -- player ailments, debuffs, stuns and weapon swap
    required=required+7 -- dodge, excess and effective chance, spell block recovery
    required=required+4 -- evasion by hit type
    required=required+7 -- four local gear totals and three requirement multipliers
    if output.RawArmourDefense then required=required+1 end
    required=required+7 -- flask charges, effects and charm limit
    required=required+1 -- Tribute from conquered passives
    required=required+3 -- summed support and maximum item/gem requirements
    if radii then required=required+2 end
    if expected:find("AreaOfEffectMod=",1,true) then
        required=required+1+(output.AreaOfEffectRadius and 2 or 0)+(output.AreaOfEffectRadiusSecondary and 3 or 0)+(output.AreaOfEffectRadiusTertiary and 3 or 0)
    end
    if expected:find("MovementSpeedWhileUsingSkill=",1,true) then required=required+2 end
    if expected:find("RedSupportGems=",1,true) then required=required+3 end
    if expected:find("MinionPresenceCount=",1,true) then required=required+1 end
    for _,key in ipairs({"CombatFrenzyCooldown","PlagueBearerMaxDamage"}) do
        if build.calcsTab.mainEnv.modDB:Sum("BASE",nil,key) ~= 0 then required=required+1 end
    end
    if output.Rage then required=required+8 end
    required=required+3 -- Nightguard, reserved, unreserved
    if output.AnyAegis then required=required+5 end
    if (output.sharedGuardAbsorb or 0)>0 then required=required+1 end
    required=required+1+(output.ElusiveEffectMod and 1 or 0) -- avoidance from Elusive
    required=required+11 -- recovery rates, enemy time, block effect, second minimum hit and reduction caps
    required=required+14 -- cancellable life, Low Life threshold and shared/type-specific pools with mana
    required=required+7 -- prevented life loss, LifeHitPool and five TotalHitPool values
    if (output.anyRecoup or 0)>0 then required=required+14 end
    for _,resource in ipairs({"Life","EnergyShield"}) do
        if output["PhysicalDamageMitigated"..resource.."PseudoRecoup"] then required=required+3 end
    end
    if (output.LifeLossLostOverTime or 0)>0 then required=required+1 end
    required=required+12 -- recoverable life, six mana diversion and five DoT multipliers
    if output.DamageTakenOnBlock then required=required+1 end
    if output.TotalBuildDegen then
        required=required+6
        for _,element in ipairs({"Physical","Fire","Cold","Lightning","Chaos"}) do
            if (output[element.."BuildDegen"] or 0)>0 then required=required+1 end
        end
    end
    if output.TotalDegen then
        required=required+6
        for _,element in ipairs({"Physical","Fire","Cold","Lightning","Chaos"}) do
            if (output[element.."EnemyDegen"] or 0)>0 then required=required+1 end
        end
    end
    required=required+5 -- damage reduction, including the zero hit in DoT mode
    if output.TotalEHP and output.totalEnemyDamageIn>0 then
        required=required+63 -- hit totals and details, enemy and shifted damage, recoup and hit counts
        required=required+14 -- penetration, overwhelm, effective armour and resistance multipliers
        if output.LifeLossLostAvg then required=required+2 end
        if output.netLifeRecoupAndLossLostOverTimeAvg then required=required+2 end
    end
    if output.ShockStackCount then required=required+1 end
    required = required + 2 -- action speed and effective movement
    required=required+2+(output.PresenceMod and 1 or 0) -- radii and modifier
    required=required+5 -- mark limit, maximum and effective shock and chill
    required = required + 13 -- block variants, energy shield cap and bypass
    required = required + 16 -- regeneration, degeneration, recovery and percentage
    required = required + 54 -- avoidance, recovery, thresholds, charges, pools and reservations
    assert(fields == required, string.format("incomplete comparison in case %d %s, got %d fields and expected %d",count+1,skill or "",fields,required))
    checks = checks + fields
    print("SAVED", expected, common.base64.encode(build:SaveDB("code")))
    count = count + 1
    -- The interactive planner defers collection for responsiveness. Free old
    -- builds during long comparison runs so CI memory stays bounded.
    if count % 40 == 0 then collectgarbage("collect") end
end
assert(errors == 0, errors .. " mismatches in " .. checks .. " comparisons")
assert(count > 0)
for _, field in ipairs(names) do
    if field.missed then print("UNCHECKED", field.key, field.missed, field.example) end
end
print("COVERAGE", checked, present, checkedNonzero, nonzero)
print(count .. " builds matched PoB across " .. checks .. " values")
LUA
    grep "builds matched PoB" "$results"
    grep -E '^(COVERAGE|UNCHECKED)[[:space:]]' "$results" >> "$work/coverage"
    cargo run --locked --quiet -p pob-core --example parity -- --verify "$(wc -l < "$cases")" < "$results"
done

# A repeated default can account for most unchecked values. Aggregate by
# field as well so smaller, build-specific gaps remain visible.
awk '$1=="UNCHECKED" {missing[$2]+=$3; example[$2]=$4} END {for (key in missing) print missing[key],key,example[key]}' "$work/coverage" |
    LC_ALL=C sort -k1,1nr -k2,2 | awk '{printf "Unchecked nonzero Calcs field %s in %d builds (e.g. %s)\n",$2,$1,$3}'
awk '
    $1=="COVERAGE" {checked+=$2; present+=$3; checkedNonzero+=$4; nonzero+=$5}
    END {
        if (!present) exit 1
        printf "Numeric Calcs values checked %d / %d (%.2f%%)\n",checked,present,100*checked/present
        if (nonzero) printf "Nonzero Calcs values checked %d / %d (%.2f%%)\n",checkedNonzero,nonzero,100*checkedNonzero/nonzero
    }
' "$work/coverage"
