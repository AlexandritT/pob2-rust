#![recursion_limit = "256"]

// Convert the trusted, checked-in upstream tables once on the build host.
// Neither a Lua VM nor a source checkout is required by the resulting binary.
#[path = "src/conditions.rs"]
mod conditions;
mod definitions;
#[path = "src/skill_types.rs"]
mod skill_types;
use mlua::{Lua, Table};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::{env, fs, path::PathBuf};

// ModCache may express a single condition as a one-entry list. Do not
// flatten multiple conditions or actor-specific checks into a player flag.
fn player_condition(m: &Table, after: usize) -> mlua::Result<Option<(Value, bool)>> {
    if m.raw_len() != after + 1 {
        return Ok(None);
    }
    let tag = m.get::<Table>(after + 1)?;
    if tag.get::<String>("type")? == "ItemCondition"
        && tag.get::<Option<String>>("itemSlot")?.as_deref() == Some("Body Armour")
        && tag.get::<Option<String>>("rarityCond")?.as_deref() == Some("NORMAL")
        && tag.clone().pairs::<mlua::Value, mlua::Value>().count() == 3
    {
        return Ok(Some((json!("NormalBodyArmour"), false)));
    }
    if tag.get::<String>("type")? == "ActorCondition" {
        if tag.get::<String>("actor")? != "enemy" || tag.clone().pairs::<String,mlua::Value>().any(|k| !matches!(k, Ok((name,_)) if matches!(name.as_str(),"type"|"actor"|"var"|"varList"|"neg"))) {
            return Ok(None);
        }
        let names = match (
            tag.get::<Option<String>>("var")?,
            tag.get::<Option<Vec<String>>>("varList")?,
        ) {
            (Some(var), None) => vec![var],
            (None, Some(list)) if !list.is_empty() => list,
            _ => return Ok(None),
        };
        // ActorCondition varList is an OR, evaluated once even if several
        // ailments are active. Never drop an unrecognised branch.
        let mut result = Vec::new();
        for var in names {
            let name = if var == "ArmourFullyBroken" {
                "EnemyArmourBroken".to_owned()
            } else {
                format!("Enemy{var}")
            };
            if !matches!(
                var.as_str(),
                "NearbyRareOrUniqueEnemy"
                    | "Shocked"
                    | "Chilled"
                    | "Scorched"
                    | "Brittle"
                    | "Sapped"
            ) && !conditions::CONDITIONS.iter().any(|(key, _)| key == &name)
            {
                return Ok(None);
            }
            result.push(name);
        }
        return Ok(Some((json!(result), tag.get::<bool>("neg")?)));
    }
    if tag.get::<String>("type")? != "Condition" {
        return Ok(None);
    }
    for k in tag.clone().pairs::<String, mlua::Value>() {
        if !matches!(k?.0.as_str(), "type" | "var" | "varList" | "neg") {
            return Ok(None);
        }
    }
    let name = if let Some(s) = tag.get::<Option<String>>("var")? {
        s
    } else if let Some(list) = tag.get::<Option<Table>>("varList")?
        && list.raw_len() == 1
    {
        list.get::<String>(1)?
    } else {
        return Ok(None);
    };
    if matches!(
        name.as_str(),
        "DualWielding"
            | "Unarmed"
            | "UsingMartialWeapon"
            | "Stationary"
            | "UsingStaff"
            | "UsingShield"
            | "UsingFocus"
            | "AffectedByArcaneSurge"
            | "InvocationSkill"
            | "BallistaSkill"
            | "Shapeshifted"
            | "BearForm"
            | "WolfForm"
            | "WyvernForm"
            | "MajorityRedSocketedSupports"
            | "MajorityGreenSocketedSupports"
            | "MajorityBlueSocketedSupports"
            | "MostNumerousRedSocketedSupports"
            | "MostNumerousGreenSocketedSupports"
            | "MostNumerousBlueSocketedSupports"
    ) || conditions::CONDITIONS.iter().any(|(k, _)| *k == name)
    {
        Ok(Some((json!(name), tag.get::<bool>("neg")?)))
    } else {
        Ok(None)
    }
}

// An outer ActorCondition checks the enemy from the player's side. An
// EnemyModifier can instead carry its own Condition inside the target DB.
// Keep these scopes separate and reject extra tags rather than dropping them.
fn target_modifier(m: &Table, wrapper: &str) -> mlua::Result<Option<Value>> {
    if !matches!(
        wrapper,
        "EnemyModifier" | "CanCull" | "CritChance" | "AilmentMagnitude"
    ) || m.get::<i64>("flags")? != 0
        || m.get::<i64>("keywordFlags")? != 0
    {
        return Ok(None);
    }
    let target = wrapper == "EnemyModifier";
    let inner = if target {
        if m.get::<String>("type")? != "LIST" {
            return Ok(None);
        }
        let nested = m.get::<Table>("value")?;
        let Some(inner) = nested.get::<Option<Table>>("mod")? else {
            return Ok(None);
        };
        if nested.pairs::<mlua::Value, mlua::Value>().count() != 1
            || inner.get::<i64>("flags")? != 0
            || inner.get::<i64>("keywordFlags")? != 0
        {
            return Ok(None);
        }
        inner
    } else {
        m.clone()
    };
    let (tag, outer) = match (m.raw_len(), inner.raw_len(), target) {
        (1, 0, true) | (1, 1, false) => (m.get::<Table>(1)?, true),
        (0, 1, true) => (inner.get::<Table>(1)?, false),
        _ => return Ok(None),
    };
    if outer {
        if tag.get::<String>("type")? != "ActorCondition"
            || tag.get::<Option<String>>("actor")?.as_deref() != Some("enemy")
        {
            return Ok(None);
        }
    } else if tag.get::<String>("type")? != "Condition" {
        return Ok(None);
    }
    if tag.clone().pairs::<mlua::Value, mlua::Value>().count() != 2 + usize::from(outer) {
        return Ok(None);
    }
    let Some(state) = tag.get::<Option<String>>("var")? else {
        return Ok(None);
    };
    let stat = inner.get::<String>("name")?;
    let kind = inner.get::<String>("type")?;
    let condition = json!([format!("Enemy{state}"), false]);
    let result = match (target, state.as_str(), stat.as_str(), kind.as_str()) {
        // Blind can also be applied by Presence or Abyssal Wasting.
        (true, "Blinded", "CritChance", "INC") => json!([
            "BlindedEnemyCritChance",
            kind,
            inner.get::<f64>("value")?,
            0,
            true
        ]),
        (true, "Frozen" | "Electrocuted" | "Marked", "DamageTaken", "INC")
        | (true, "Frozen", "ColdDamageTaken", "INC")
        | (true, "Frozen", "ColdResist", "BASE")
        | (true, "Marked", "Accuracy", "INC") => json!([
            format!("Enemy{stat}"),
            kind,
            inner.get::<f64>("value")?,
            0,
            true,
            null,
            condition
        ]),
        (true, "Marked", "NeverCrit" | "Condition:NeverCrit", "FLAG")
            if inner.get::<bool>("value")? =>
        {
            json!(["EnemyNeverCrit", "BASE", 1, 0, true, null, condition])
        }
        (false, "Marked", "CritChance" | "AilmentMagnitude", "INC") => json!([
            stat,
            kind,
            inner.get::<f64>("value")?,
            0,
            true,
            null,
            condition
        ]),
        (false, "Marked", "CanCull", "FLAG") if inner.get::<bool>("value")? => {
            json!(["CanCull", "BASE", 1, 0, true, null, condition])
        }
        _ => return Ok(None),
    };
    Ok(Some(result))
}

// Preserve only the complete tags whose inputs we can resolve. In particular,
// an actor, a second condition or a dynamic limit changes the meaning.
fn scaling(tag: Table) -> mlua::Result<Option<Value>> {
    let source = match tag.get::<String>("type")?.as_str() {
        "PerStat" => "stat",
        "Multiplier" => "var",
        _ => return Ok(None),
    };
    let Some(key) = tag.get::<Option<String>>(source)? else {
        return Ok(None);
    };
    // Escalating Toxins caps the bonus across all copies, not each source.
    if source == "var"
        && key == "PoisonAppliedRecently"
        && tag.get::<Option<String>>("globalLimitKey")?.as_deref() == Some("NoxiousStrike")
        && tag.clone().pairs::<String, mlua::Value>().count() == 4
    {
        return Ok(Some(json!([
            key,
            1.,
            tag.get::<f64>("globalLimit")?,
            true,
            0.
        ])));
    }
    let skill_limit = match key.as_str() {
        "DifferentAmmoFired" => Some("AmmoTypes"),
        "DifferentGrenadeFired" => Some("GrenadeTypes"),
        _ => None,
    };
    if tag.get::<Option<String>>("limitVar")?.as_deref() != skill_limit {
        return Ok(None);
    }
    for field in tag.clone().pairs::<String, mlua::Value>() {
        let name = field?.0;
        if name != source
            && name != "limitVar"
            && !matches!(
                name.as_str(),
                "type" | "div" | "limit" | "limitTotal" | "base"
            )
        {
            return Ok(None);
        }
    }
    if !matches!(
        (source, key.as_str()),
        (
            "stat",
            "Str"
                | "Dex"
                | "Int"
                | "Spirit"
                | "BlockChance"
                | "TotemsSummoned"
                | "LowestAttribute"
                | "LowestOfArmourAndEvasion"
                | "LowestOfArmourAndEvasionOnHelmet"
                | "LowestOfArmourAndEvasionOnBoots"
                | "ArmourOnGloves"
                | "ArmourOnHelmet"
                | "EnergyShieldOnHelmet"
                | "EnergyShieldOnBoots"
                | "EnergyShieldOnBody Armour"
                | "EvasionOnBody Armour"
        ) | (
            "var",
            "PowerCharge"
                | "FrenzyCharge"
                | "EnduranceCharge"
                | "ComboStacks"
                | "BuriedBladesInPresence"
                | "DifferentAmmoFired"
                | "DifferentGrenadeFired"
                | "MinionPresenceCount"
                | "HazardsTriggeredPast8s"
                | "WarcryUsedRecently"
                | "Rage"
                | "RageEffect"
                | "StunnedRecently"
                | "RemovablePowerCharge"
                | "RemovableFrenzyCharge"
                | "RemovableEnduranceCharge"
                | "RedSupportGems"
                | "GreenSupportGems"
                | "BlueSupportGems"
                | "GrandSpectrum"
                | "AllocatedConnectedNotable"
                | "Level"
        )
    ) {
        return Ok(None);
    }
    let divisor = tag.get::<Option<f64>>("div")?.unwrap_or(1.);
    if divisor <= 0. {
        return Ok(None);
    }
    Ok(Some(json!([
        key,
        divisor,
        tag.get::<Option<f64>>("limit")?,
        tag.get::<bool>("limitTotal")?,
        tag.get::<Option<f64>>("base")?.unwrap_or_default()
    ])))
}

fn count_threshold(m: &Table) -> mlua::Result<Option<Value>> {
    if !(1..=2).contains(&m.raw_len()) {
        return Ok(None);
    }
    let tag = m.get::<Table>(1)?;
    let source = tag.get::<Option<String>>("var")?;
    if tag.get::<String>("type")? != "MultiplierThreshold"
        || !matches!((source.as_deref(),m.raw_len()), (Some("enemyDistance"),_) | (Some("BuriedBladesInPresence"),1))
        || tag.clone().pairs::<String,mlua::Value>().any(|entry| !matches!(entry,Ok((k,_)) if matches!(k.as_str(),"type" | "threshold" | "upper" | "var"))) {
        return Ok(None);
    }
    // Viciousness adds a separate multiplier after testing the distance.
    let nearby = m.raw_len() == 2;
    if nearby {
        let count = m.get::<Table>(2)?;
        if count.get::<String>("type")? != "Multiplier"
            || count.get::<Option<String>>("var")?.as_deref() != Some("NearbyEnemies")
            || count.pairs::<String, mlua::Value>().count() != 2
        {
            return Ok(None);
        }
    }
    Ok(Some(
        json!({"source":source,"limit": tag.get::<f64>("threshold")?, "upper":tag.get::<bool>("upper")?, "nearby":nearby}),
    ))
}

// A line can require all three colours at once. Reject any extra tags
// rather than turning a partially understood condition into an active one.
fn support_thresholds(m: &Table) -> mlua::Result<Option<[i32; 3]>> {
    if m.raw_len() == 0 {
        return Ok(None);
    }
    let mut limits = [0; 3];
    for i in 1..=m.raw_len() {
        let tag = m.get::<Table>(i)?;
        if tag.get::<String>("type")? != "MultiplierThreshold"
            || tag
                .clone()
                .pairs::<String, mlua::Value>()
                .any(|p| !matches!(p,Ok((k,_)) if matches!(k.as_str(),"type"|"var"|"threshold")))
        {
            return Ok(None);
        }
        let name = tag.get::<String>("var")?;
        let Some(index) = ["RedSupportGems", "GreenSupportGems", "BlueSupportGems"]
            .iter()
            .position(|&k| k == name)
        else {
            return Ok(None);
        };
        limits[index] = tag.get::<i32>("threshold")?;
    }
    Ok(Some(limits))
}

fn strings(table: &Table, key: &str) -> mlua::Result<Vec<String>> {
    match table.get::<Option<Table>>(key)? {
        Some(t) => t.sequence_values().collect(),
        None => Ok(vec![]),
    }
}

fn effect(t: &Table, icons: &Table) -> mlua::Result<Value> {
    let icon = t.get::<Option<String>>("icon")?.unwrap_or_default();
    let rect = icons
        .get::<Option<Table>>(icon)?
        .map(|r| ["x", "y", "w", "h"].map(|key| r.get::<u32>(key).expect("sprite coordinate")));
    Ok(json!({"name": t.get::<String>("name")?, "stats":strings(t,"stats")?, "icon":rect}))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let lua = Lua::new();
    let load = |file: &str| -> mlua::Result<Table> {
        let path = format!("../../src/{file}");
        println!("cargo:rerun-if-changed={path}");
        lua.load(fs::read(&path)?).set_name(path).eval()
    };
    println!("cargo:rerun-if-changed=../../src/GameVersions.lua");
    lua.load(fs::read("../../src/GameVersions.lua")?).exec()?;
    let version = lua.globals().get::<String>("latestTreeVersion")?;
    println!("cargo:tree_version={version}");
    let target = lua.globals().get::<String>("liveTargetVersion")?;
    let tree = load(&format!("TreeData/{version}/tree.lua"))?;
    let groups = tree.get::<Table>("groups")?;
    let icons = tree
        .get::<Table>("spriteCoords")?
        .get::<Table>("skills.webp")?;
    let constants = tree.get::<Table>("constants")?;
    let radii = constants.get::<Table>("orbitRadii")?;
    let angles = constants.get::<Table>("orbitAnglesByOrbit")?;
    let mut nodes = Vec::new();
    let mut starts = std::collections::BTreeMap::new();
    for entry in tree.get::<Table>("nodes")?.pairs::<mlua::Value, Table>() {
        let (_, n) = entry?;
        let Some(group) = n.get::<Option<u32>>("group")? else {
            continue;
        };
        if n.get::<bool>("isOnlyImage")? {
            continue;
        }
        let id = n.get::<u32>("skill")?;
        let g = groups.get::<Table>(group)?;
        let orbit = n.get::<u32>("orbit")? + 1;
        let angle = angles
            .get::<Table>(orbit)?
            .get::<f64>(n.get::<u32>("orbitIndex")? + 1)?;
        let radius = radii.get::<f64>(orbit)?;
        let pos = [
            g.get::<f64>("x")? + radius * angle.sin(),
            g.get::<f64>("y")? - radius * angle.cos(),
        ];
        let classes = strings(&n, "classesStart")?;
        for class in &classes {
            starts.insert(class.clone(), id);
        }
        let mut links = vec![];
        let mut curves = vec![];
        if let Some(t) = n.get::<Option<Table>>("connections")? {
            for link in t.sequence_values::<Table>() {
                let link = link?;
                let dest = link.get::<u32>("id")?;
                if !tree
                    .get::<Table>("nodes")?
                    .get::<Table>(dest)?
                    .get::<bool>("isOnlyImage")?
                {
                    links.push(dest);
                    let orbit = link.get::<i32>("orbit")?;
                    if orbit != 0 && radii.contains_key(orbit.unsigned_abs() + 1)? {
                        let signed_radius =
                            radii.get::<f32>(orbit.unsigned_abs() + 1)? * orbit.signum() as f32;
                        curves.push((dest, signed_radius));
                    }
                }
            }
        }
        let prerequisites = n
            .get::<Option<Table>>("unlockConstraint")?
            .map(|rule| rule.get::<Vec<u32>>("nodes"))
            .transpose()?
            .unwrap_or_default();
        let mut options = serde_json::Map::new();
        if n.get::<bool>("isSwitchable")? || n.get::<bool>("isAttribute")? {
            for pair in n.get::<Table>("options")?.pairs::<String, Table>() {
                let (key, option) = pair?;
                if option.contains_key("name")? {
                    options.insert(key, effect(&option, &icons)?);
                }
            }
        }
        let mut variants = Vec::new();
        if n.get::<bool>("isMultipleChoiceVariant")? {
            for option in n.get::<Table>("options")?.sequence_values::<Table>() {
                let option = option?;
                variants.push((option.get::<u32>("effectId")?, effect(&option, &icons)?));
            }
        }
        let requires_variant = if let Some(req) = n.get::<Option<Table>>("variantRequirement")? {
            Some((
                req.get::<u32>("nodeId")?,
                req.get::<Option<u32>>("effectId")?,
            ))
        } else {
            None
        };
        let kind = if !classes.is_empty() || n.get::<bool>("isAscendancyStart")? {
            "Start"
        } else if n.get::<bool>("isAttribute")? {
            "Attribute"
        } else if n.get::<bool>("isJewelSocket")? {
            "Socket"
        } else if n.get::<bool>("isKeystone")? {
            "Keystone"
        } else if n.get::<bool>("isNotable")? {
            "Notable"
        } else {
            "Normal"
        };
        nodes.push(
            json!({"id":id,"pos":pos,"links":links,"curves":curves,"kind":kind,"effect":effect(&n,&icons)?,
            "apply_to_armour":n.get::<bool>("applyToArmour")?,
            "free":n.contains_key("isFreeAllocate")? || (n.contains_key("ascendancyName")? && n.get::<bool>("isMultipleChoiceOption")?),
            "prerequisites":prerequisites,"variants":variants,"requires_variant":requires_variant,"options":options,"ascendancy":n.get::<Option<String>>("ascendancyName")?}),
        );
    }
    // PoB #2970 added detached quest passives without bumping treeVersion.
    // Keep the original graph and atlas for the pinned Lua reference, and read
    // only the new quest nodes from the matching upstream JSON export.
    let path = format!("../../src/TreeData/{version}/tree.json");
    println!("cargo:rerun-if-changed={path}");
    let export: Value = serde_json::from_slice(&fs::read(path)?)?;
    for n in export["nodes"]
        .as_object()
        .ok_or("Missing exported nodes")?
        .values()
    {
        if n["isQuestReward"] != true {
            continue;
        }
        let id = n["skill"].as_u64().ok_or("Missing reward ID")?;
        let group =
            &export["groups"][n["group"].as_u64().ok_or("Missing reward group")? as usize - 1];
        assert!(
            n["isFreeAllocate"] == true && n["orbit"] == 0 && n["connections"] == json!([]),
            "Quest passive {id} requires a connected tree implementation"
        );
        let effect = |v: &Value| json!({"name":v["name"], "stats":v["stats"]});
        let variants: Vec<_> = n["options"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|opt| json!([opt["effectId"], effect(opt)]))
            .collect();
        nodes.push(json!({"id":id,"pos":[group["x"],group["y"]],"kind":"Quest",
            "links":[],"curves":[],"effect":effect(n),"apply_to_armour":false,"free":true,
            "prerequisites":[],"variants":variants,"options":{}}));
    }
    nodes.sort_by_key(|n| n["id"].as_u64());
    let mut classes = vec![];
    for c in tree.get::<Table>("classes")?.sequence_values::<Table>() {
        let c = c?;
        let name = c.get::<String>("name")?;
        let mut asc = vec![];
        for a in c.get::<Table>("ascendancies")?.sequence_values::<Table>() {
            let a = a?;
            asc.push(
                json!({"id":a.get::<String>("internalId")?,"name":a.get::<String>("name")?,
                "base":a.get::<Option<String>>("replace")?}),
            );
        }
        classes.push(json!({"id":c.get::<u32>("integerId")?,"name":name,"start":starts[&name],
            "attributes":[c.get::<i32>("base_str")?,c.get::<i32>("base_dex")?,c.get::<i32>("base_int")?],
            "ascendancies":asc}));
    }
    let mut gems = vec![];
    let linked_effects = lua.create_table()?;
    for entry in load("Data/Gems.lua")?.pairs::<String, Table>() {
        let (_, g) = entry?;
        let id = g.get::<String>("gameId")?;
        let mut keywords = vec![];
        if let Some(tags) = g.get::<Option<Table>>("tags")? {
            for pair in tags.pairs::<String, bool>() {
                let (key, on) = pair?;
                if on {
                    keywords.push(key);
                }
            }
        }
        keywords.sort();
        let requirements = ["reqStr", "reqDex", "reqInt"].map(|k| {
            g.get::<Option<i32>>(k)
                .expect("gem requirement")
                .unwrap_or_default()
        });
        if g.contains_key("additionalGrantedEffectId1")? {
            linked_effects.set(g.get::<String>("grantedEffectId")?, g.clone())?;
        }
        gems.push(
            json!({"id":id,"name":g.get::<String>("name")?,"base_name":g.get::<Option<String>>("baseTypeName")?,"variant":g.get::<String>("variantId")?,
            "skill":g.get::<String>("grantedEffectId")?,"kind":g.get::<String>("gemType")?,
            "keywords":keywords,"requirements":requirements,
            "tags":g.get::<Option<String>>("tagString")?.unwrap_or_default(),
            "level":g.get::<u32>("naturalMaxLevel")?}),
        );
    }
    gems.sort_by(|a, b| {
        (a["name"].as_str(), a["variant"].as_str())
            .cmp(&(b["name"].as_str(), b["variant"].as_str()))
    });
    let mut uniques = vec![];
    println!("cargo:rerun-if-changed=../../src/Data/Uniques");
    for file in fs::read_dir("../../src/Data/Uniques")? {
        let file = file?.file_name().into_string().unwrap();
        if !file.ends_with(".lua") {
            continue;
        }
        for item in load(&format!("Data/Uniques/{file}"))?.sequence_values::<String>() {
            uniques.push(item?.trim().to_owned());
        }
    }
    uniques.sort();
    let mut quests = vec![];
    // Build:EstimatePlayerProgress includes point rewards even for quests
    // with no configuration checkbox. Each act starts after the prior one.
    let mut progression = vec![(1u32, 0u32)];
    for q in load("Data/QuestRewards.lua")?.sequence_values::<Table>() {
        let q = q?;
        if let Some(points) = q.get::<Option<u32>>("questPoints")? {
            let act = q.get::<usize>("Act")?
                + if q.get::<Option<String>>("Type")?.as_deref() == Some("Cruel") {
                    3
                } else {
                    0
                };
            if act == progression.len() {
                progression.push((0, progression[act - 1].1));
            }
            let entry = progression
                .get_mut(act)
                .expect("quest point rewards in act order");
            entry.0 = entry.0.max(q.get::<u32>("AreaLevel")?);
            entry.1 += points;
        }
        if q.get::<Option<bool>>("useConfig")? == Some(false) {
            continue;
        }
        if let Some(stat) = q.get::<Option<String>>("Stat")? {
            let (act, area, info) = (
                q.get::<String>("Description")?,
                q.get::<String>("Area")?,
                q.get::<String>("Info")?,
            );
            quests.push(json!({"key":format!("quest{act}{area}{info}"),"label":format!("{act} · {area}"),"stat":stat}));
        }
    }
    let misc_data = load("Data/Misc.lua")?;
    let enemies = definitions::enemies(&misc_data, load("Data/Bosses.lua")?)?;
    let misc = misc_data.get::<Table>("characterConstants")?;
    let bases = definitions::item_bases(&lua, load("Data/RenamedBases_1_0.lua")?)?;
    let armour = definitions::armour(&lua)?;
    let skills = definitions::skills(
        &lua,
        &load("Data/CharacterMeleeSkills.lua")?,
        &load("Data/CharacterSkillDisplayMods.lua")?,
        &gems,
        &linked_effects,
        &misc_data,
    )?;
    let flag = lua.globals().get::<Table>("ModFlag")?;
    let mut supported_flags = 0;
    for key in [
        "Spell",
        "Thorns",
        "Dot",
        "Hit",
        "Cast",
        "Area",
        "Projectile",
        "Attack",
        "Unarmed",
        "Melee",
        "MeleeHit",
        "Weapon",
        "Weapon1H",
        "Weapon2H",
        "WeaponRanged",
        "WeaponMelee",
        "Bow",
        "Crossbow",
        "Staff",
        "Mace",
        "Dagger",
        "Sword",
        "Spear",
    ] {
        supported_flags |= flag.get::<i64>(key)?;
    }
    let keywords = lua.globals().get::<Table>("KeywordFlag")?;
    let ailments = [
        (
            keywords.get::<i64>("Bleed")?
                | keywords.get::<i64>("Poison")?
                | keywords.get::<i64>("Ignite")?,
            "DamagingAilmentMagnitude",
        ),
        (keywords.get::<i64>("Bleed")?, "BleedMagnitude"),
        (keywords.get::<i64>("Ignite")?, "IgniteMagnitude"),
        (keywords.get::<i64>("Poison")?, "PoisonMagnitude"),
    ];
    let types = lua.globals().get::<Table>("SkillType")?;
    let meta = types.get::<u32>("Meta")?;
    let aura = types.get::<u32>("Aura")?;
    let banner = types.get::<u32>("Banner")?;
    let active_block = types.get::<u32>("ActiveBlock")?;
    let combo_stacking = types.get::<u32>("ComboStacking")?;
    let creates_companion = types.get::<u32>("CreatesCompanion")?;
    // CalcActiveSkill derives these single keywords directly from
    // SkillType. Added damage never changes an action's element tags.
    let mut typed_keywords = BTreeMap::new();
    for key in [
        "Fire",
        "Lightning",
        "Cold",
        "Chaos",
        "Physical",
        "Movement",
        "Vaal",
        "Curse",
    ] {
        let ty = if key == "Curse" { "AppliesCurse" } else { key };
        typed_keywords.insert(keywords.get::<i64>(key)?, types.get::<u32>(ty)?);
    }
    let elemental_keywords = keywords.get::<i64>("Fire")?
        | keywords.get::<i64>("Cold")?
        | keywords.get::<i64>("Lightning")?;
    let elemental_types = [
        types.get::<u32>("Fire")?,
        types.get::<u32>("Cold")?,
        types.get::<u32>("Lightning")?,
    ];
    let keyword_trap = keywords.get::<i64>("Trap")?;
    let keyword_warcry = keywords.get::<i64>("Warcry")?;
    let keyword_bow = keywords.get::<i64>("Bow")?;
    let bow = flag.get::<i64>("Bow")?;
    let keyword_arrow = lua
        .globals()
        .get::<Table>("KeywordFlag")?
        .get::<i64>("Arrow")?;
    let keyword_totem = lua
        .globals()
        .get::<Table>("KeywordFlag")?
        .get::<i64>("Totem")?;
    let keyword_attack = lua
        .globals()
        .get::<Table>("KeywordFlag")?
        .get::<i64>("Attack")?;
    let keyword_spell = lua
        .globals()
        .get::<Table>("KeywordFlag")?
        .get::<i64>("Spell")?;
    let spell = flag.get::<i64>("Spell")?;
    let attack = flag.get::<i64>("Attack")?;
    let hit = flag.get::<i64>("Hit")?;
    let keyword_hit = keywords.get::<i64>("Hit")?;
    let crossbow_skill = lua
        .globals()
        .get::<Table>("SkillType")?
        .get::<i64>("CrossbowSkill")?;
    // Only accept complete numeric modifiers with fully supported tags.
    let mut mods = serde_json::Map::new();
    let mut item_variants = std::collections::BTreeMap::new();
    let mut tree_grants = std::collections::BTreeMap::new();
    let mut crit_triggers = std::collections::BTreeMap::new();
    for pair in load("Data/ModCache.lua")?.pairs::<String, Table>() {
        let (line, entry) = pair?;
        if entry.contains_key(2)? {
            continue;
        }
        let Some(list) = entry.get::<Option<Table>>(1)? else {
            continue;
        };
        // Resolve unconditional skill grants against the same sorted gem
        // catalog that the editor and calculation core use.
        if line.starts_with("Grants Skill: ") {
            for row in list.clone().sequence_values::<Table>() {
                let row = row?;
                if row.raw_len() == 0
                    && row.get::<Option<String>>("name")?.as_deref() == Some("ExtraSkill")
                    && let Some(id) = row
                        .get::<Table>("value")?
                        .get::<Option<String>>("skillId")?
                    && let Some(index) = gems.iter().position(|g| g["skill"] == id)
                {
                    tree_grants.insert(line.clone(), index);
                }
            }
        }
        if list.raw_len() == 1
            && let Some(row) = list.get::<Option<Table>>(1)?
            && row.get::<Option<String>>("name")?.as_deref() == Some("ExtraSkillVariant")
        {
            let value = row.get::<Table>("value")?;
            item_variants.insert(
                line.to_ascii_lowercase(),
                (
                    value.get::<String>("skillId")?,
                    value.get::<String>("variantId")?,
                ),
            );
            continue;
        }
        // Ascendancy passives set triggerOnCrit on one granted effect.
        // A standalone gem with the same ID does not carry that flag.
        if let Some(id) = crit_trigger(&list)? {
            crit_triggers.insert(line.to_ascii_lowercase(), id);
            continue;
        }
        let mut values = vec![];
        for m in list.sequence_values::<Table>() {
            let m = m?;
            // Preserve negation. Reject compound conditions unless a
            // dedicated rule below knows how to handle the other tags.
            let type_tag = |m: &Table, index: usize| -> mlua::Result<Option<(u32, bool)>> {
                let tag = m.get::<Table>(index)?;
                if tag.get::<String>("type")? != "SkillType"
                    || !tag.clone().pairs::<String, mlua::Value>()
                        .all(|p| matches!(p,Ok((k,_)) if matches!(k.as_str(),"type" | "skillType" | "neg")))
                { return Ok(None); }
                let negated = tag.get::<bool>("neg")?;
                Ok(tag.get::<Option<u32>>("skillType")?.map(|ty| (ty, negated)))
            };
            let required_type = if m.raw_len() == 1 {
                type_tag(&m, 1)?
            } else {
                None
            };
            let companion_only = required_type == Some((creates_companion, false));
            let wrapper = m.get::<String>("name")?;
            if let Some(effect) = target_modifier(&m, &wrapper)? {
                values.push(effect);
                continue;
            }
            let allies_only = wrapper == "ExtraAura" && m.raw_len() == 0;
            let minion = (allies_only
                || wrapper == "MinionModifier" && (m.raw_len() == 0 || companion_only))
                && m.get::<i64>("flags")? == 0
                && m.get::<i64>("keywordFlags")? == 0
                && m.get::<String>("type")? == "LIST";
            let mut minion_condition = None;
            let m = if minion {
                let nested = m.get::<Table>("value")?;
                let Some(inner) = nested.get::<Option<Table>>("mod")? else {
                    values.clear();
                    break;
                };
                // Parent resistance overrides (Carrion Call) read the
                // player's capped values, not the minion's own modifiers.
                if !allies_only
                    && !companion_only
                    && nested.clone().pairs::<mlua::Value, mlua::Value>().count() == 1
                    && inner.get::<i64>("flags")? == 0
                    && inner.get::<i64>("keywordFlags")? == 0
                {
                    let stat = inner.get::<String>("name")?;
                    let kind = inner.get::<String>("type")?;
                    if kind == "OVERRIDE"
                        && inner.raw_len() == 1
                        && matches!(
                            stat.as_str(),
                            "FireResist" | "ColdResist" | "LightningResist" | "ChaosResist"
                        )
                        && let tag = inner.get::<Table>(1)?
                        && tag.get::<String>("type")? == "PerStat"
                        && tag.get::<Option<String>>("actor")?.as_deref() == Some("parent")
                        && tag.get::<String>("stat")? == stat
                        && tag.pairs::<mlua::Value, mlua::Value>().count() == 3
                        && inner.get::<f64>("value")? == 1.
                    {
                        values.push(json!([
                            format!("Parent{stat}"),
                            "BASE",
                            1,
                            0,
                            true,
                            null,
                            null,
                            true
                        ]));
                        continue;
                    }
                    if kind == "FLAG"
                        && inner.raw_len() == 0
                        && inner.get::<bool>("value")?
                        && matches!(
                            stat.as_str(),
                            "Condition:UnholyMight" | "Condition:Onslaught"
                        )
                    {
                        values.push(json!([
                            stat.trim_start_matches("Condition:"),
                            "BASE",
                            1,
                            0,
                            true,
                            null,
                            null,
                            true
                        ]));
                        continue;
                    }
                }
                // Conditions nested in MinionModifier belong to the monster's action.
                if !allies_only && inner.raw_len() == 1 {
                    let tag = inner.get::<Table>(1)?;
                    if tag.get::<String>("type")? == "Condition"
                        && let Some(var) = tag.get::<Option<String>>("var")?
                        && matches!(
                            var.as_str(),
                            "CommandableSkill" | "HitRecently" | "FullLife" | "FullEnergyShield"
                        )
                        && tag.pairs::<mlua::Value, mlua::Value>().count() == 2
                    {
                        minion_condition = Some(var);
                    }
                }
                if inner.raw_len() != usize::from(minion_condition.is_some())
                    || (allies_only
                        && (!nested.get::<bool>("onlyAllies")?
                            || !matches!(
                                inner.get::<String>("type")?.as_str(),
                                "BASE" | "INC" | "MORE"
                            )))
                    || nested.clone().pairs::<mlua::Value, mlua::Value>().count()
                        != 1 + usize::from(allies_only)
                {
                    values.clear();
                    break;
                }
                inner
            } else {
                m
            };
            let global = m.raw_len() == 1 && m.get::<Table>(1)?.get::<String>("type")? == "Global";
            let mut keyword = m.get::<i64>("keywordFlags")?;
            let flags = m.get::<i64>("flags")?
                | if keyword == keyword_bow && m.get::<String>("name")? == "Damage" {
                    // CalcActiveSkill derives this keyword from weapon one's Bow flag.
                    keyword = 0;
                    bow
                } else if keyword == keyword_attack {
                    attack
                } else if keyword == keyword_hit {
                    // Periodic damage loses the hit keyword and hit flag.
                    hit
                } else if keyword == keyword_spell {
                    spell
                } else {
                    0
                };
            let name = m.get::<String>("name")?;
            let kind = m.get::<String>("type")?;
            let name = if name == "AilmentMagnitude"
                && let Some((_, stat)) = ailments.iter().find(|(k, _)| *k == keyword)
            {
                keyword = 0;
                stat.to_string()
            } else {
                name
            };
            if !minion && flags == 0 && keyword == 0 && name == "ArmourDefense" && kind == "MAX" {
                let condition = player_condition(&m, 0)?;
                let value = m.get::<f64>("value")?;
                if m.raw_len() == 0 || condition.is_some() {
                    values.push(json!([name, kind, value, 0, true, null, condition]));
                    continue;
                }
            }
            // The life-cost threshold uses the resolved cost, including
            // conversions and per-second payments for channelled spells.
            if !minion
                && flags == spell
                && keyword == keyword_spell
                && name == "Damage"
                && matches!(kind.as_str(), "INC" | "MORE")
                && m.raw_len() == 1
                && let tag = m.get::<Table>(1)?
                && tag.get::<String>("type")? == "StatThreshold"
                && tag
                    .get::<Option<Vec<String>>>("statList")?
                    .is_some_and(|list| list == ["LifeCost", "LifePerSecondCost"])
                && tag.get::<Option<f64>>("threshold")? == Some(1.)
                && tag.pairs::<mlua::Value, mlua::Value>().count() == 3
            {
                values.push(json!([
                    "DamageWithLifeCost",
                    kind,
                    m.get::<f64>("value")?,
                    flags,
                    true
                ]));
                continue;
            }
            // CalcOffence uses separate on-hit and on-crit chance rolls.
            // Its damaging ailment configuration always sets CriticalStrike
            // for the magnitude lookup, even at zero critical chance.
            if !minion
                && m.raw_len() == 1
                && (keyword == 0 || keyword == keyword_spell)
                && flags & !supported_flags == 0
            {
                let tag = m.get::<Table>(1)?;
                if tag.get::<String>("type")? == "Condition"
                    && tag.get::<Option<String>>("var")?.as_deref() == Some("CriticalStrike")
                    && tag.pairs::<mlua::Value, mlua::Value>().count() == 2
                    && let Some(stat) = match (name.as_str(), kind.as_str()) {
                        ("BleedChance", "BASE") => Some("BleedChanceOnCrit"),
                        ("PoisonChance", "BASE") => Some("PoisonChanceOnCrit"),
                        (
                            "BleedMagnitude"
                            | "PoisonMagnitude"
                            | "IgniteMagnitude"
                            | "EnemyShockMagnitude"
                            | "EnemyChillMagnitude"
                            | "EnemyFreezeBuildup"
                            | "EnemyHeavyStunBuildup"
                            | "DamagingAilmentMagnitude",
                            "INC" | "MORE",
                        ) => Some(name.as_str()),
                        _ => None,
                    }
                {
                    values.push(json!([stat, kind, m.get::<f64>("value")?, flags, true]));
                    continue;
                }
            }
            // Banner magnitudes use AuraEffect in the modifier cache.
            if name == "AuraEffect"
                && required_type == Some((banner, false))
                && !minion
                && flags == 0
                && keyword == 0
                && kind == "INC"
            {
                values.push(json!([
                    "BannerAuraEffect",
                    kind,
                    m.get::<f64>("value")?,
                    0,
                    false
                ]));
                continue;
            }
            // Magnitude is multiplied separately from AuraEffect by
            // CalcPerform. Retain the restriction even if another skill
            // is selected when applying an aura to the player or allies.
            if name == "Magnitude"
                && required_type == Some((aura, false))
                && !minion
                && flags == 0
                && keyword == 0
                && matches!(kind.as_str(), "INC" | "MORE")
            {
                values.push(json!([
                    "AuraMagnitude",
                    kind,
                    m.get::<f64>("value")?,
                    0,
                    false
                ]));
                continue;
            }
            if name == "PoisonCanStack"
                && kind == "FLAG"
                && m.raw_len() == 0
                && flags == 0
                && keyword == 0
                && m.get::<bool>("value")?
            {
                // Nonzero PoisonStacks is only emitted together with this flag.
                continue;
            }
            // ActorCondition with only actor="player" selects effects on the flask user.
            if matches!(
                name.as_str(),
                "FlaskEffect" | "CharmEffect" | "MagicCharmEffect" | "MagicUtilityFlaskEffect"
            ) && kind == "INC"
                && m.raw_len() == 1
                && flags == 0
                && keyword == 0
            {
                let tag = m.get::<Table>(1)?;
                if tag.get::<String>("type")? == "ActorCondition"
                    && tag.get::<String>("actor")? == "player"
                    && tag.pairs::<String, mlua::Value>().count() == 2
                {
                    values.push(json!([name, "INC", m.get::<f64>("value")?, 0, false]));
                    continue;
                }
            }
            if kind == "FLAG"
                && matches!(
                    name.as_str(),
                    "IgniteImmune"
                        | "ShockImmune"
                        | "ChillImmune"
                        | "FreezeImmune"
                        | "BleedImmune"
                        | "PoisonImmune"
                        | "StunImmune"
                        | "BlindImmune"
                        | "CurseImmune"
                        | "SilenceImmune"
                        | "ElementalAilmentImmune"
                )
                && flags == 0
                && keyword == 0
                && m.get::<bool>("value")?
            {
                let condition = player_condition(&m, 0)?;
                if condition.is_some() || m.raw_len() == 0 {
                    values.push(json!([name, "BASE", 1, 0, false, null, condition]));
                    continue;
                }
            }
            // Iron Grip and Iron Will pair their damage scaling with a flag
            // removing the inherent Strength bonus. Keep both parts together.
            if kind == "FLAG"
                && matches!(
                    name.as_str(),
                    "NoStrBonusToLife"
                        | "NoIntBonusToMana"
                        | "NoDexBonusToAccuracy"
                        | "DamageInsteadReservesLife"
                        | "LifeFlaskEffectNotRemoved"
                        | "ManaFlaskEffectNotRemoved"
                        | "LifeFlaskAppliesToEnergyShield"
                        | "LifeFlaskDoesNotApply"
                        | "ManaFlaskAppliesToLife"
                )
                && m.raw_len() == 0
                && flags == 0
                && keyword == 0
                && m.get::<bool>("value")?
            {
                values.push(json!([name, "BASE", 1, 0, false]));
                continue;
            }
            if !minion
                && keyword == 0
                && kind == "FLAG"
                && m.raw_len() == 0
                && m.get::<bool>("value")?
                && ((flags == 0
                    && matches!(
                        name.as_str(),
                        "PhysicalCanShock"
                            | "FireCanShock"
                            | "ColdCanShock"
                            | "ChaosCanShock"
                            | "EldritchEmpowerment"
                            | "UnaffectedBySlows"
                            | "EternalLife"
                            | "Condition:NoInherentManaRegen"
                            | "Condition:CannotSprint"
                            | "Condition:CanGainRage"
                    ))
                    || (name == "CanPin" && flags & !supported_flags == 0))
            {
                let key = name.strip_prefix("Condition:").unwrap_or(&name);
                values.push(json!([key, "BASE", 1, flags, true]));
                continue;
            }
            if kind == "OVERRIDE" && !minion && flags == 0 && keyword == 0 {
                if name == "ReplaceShieldBlock"
                    && let Some(condition) = player_condition(&m, 0)?
                {
                    values.push(json!([
                        name,
                        kind,
                        m.get::<f64>("value")?,
                        0,
                        true,
                        null,
                        condition
                    ]));
                    continue;
                }
                if name == "BlockChanceMax" && m.raw_len() == 0 {
                    values.push(json!([
                        "BlockChanceMaxOverride",
                        kind,
                        m.get::<f64>("value")?,
                        0,
                        true
                    ]));
                    continue;
                }
                if name == "CritChanceBase"
                    && m.raw_len() == 1
                    && let tag = m.get::<Table>(1)?
                    && tag.get::<String>("type")? == "SkillType"
                    && tag.get::<Option<u32>>("skillType")? == Some(2)
                    && tag.pairs::<mlua::Value, mlua::Value>().count() == 2
                {
                    values.push(json!([
                        "SpellBaseCritChance",
                        kind,
                        m.get::<f64>("value")?,
                        0,
                        true
                    ]));
                    continue;
                }
            }
            if !minion
                && kind == "BASE"
                && flags == 0
                && keyword == 0
                && m.raw_len() == 1
                && matches!(name.as_str(), "Mana" | "EnergyShield" | "Spirit")
                && let tag = m.get::<Table>(1)?
                && tag.get::<String>("type")? == "PerStat"
                && tag.get::<Option<String>>("stat")?.as_deref() == Some("Life")
                && let div = tag.get::<f64>("div")?
                && div > 0.
                && tag.pairs::<mlua::Value, mlua::Value>().count() == 3
            {
                values.push(json!([
                    name,
                    kind,
                    m.get::<f64>("value")?,
                    0,
                    true,
                    ["Life", div, null, false, 0]
                ]));
                continue;
            }
            if name == "WeaponBaseCritChance"
                && kind == "OVERRIDE"
                && !minion
                && flags == 0
                && keyword == 0
                && m.raw_len() == 0
            {
                values.push(json!([name, kind, m.get::<f64>("value")?, 0, true]));
                continue;
            }
            if !minion
                && m.raw_len() == 0
                && keyword == elemental_keywords
                && flags == 0
                && kind == "INC"
                && name == "Speed"
            {
                values.push(json!({"stat":name,"kind":kind,"value":m.get::<f64>("value")?,"flags":0,"global":true,"skill_type":[elemental_types,false]}));
                continue;
            }
            let inversion = name == "HitsInvertEleResChance" && kind == "CHANCE";
            // Only firing attacks use these two stats. Keep the exact skill-type
            // restriction even if the bonus also requires a recent reload.
            let bolts = matches!(
                name.as_str(),
                "ChanceToNotConsumeAmmo" | "CrossbowBoltCount"
            ) && m.raw_len() >= 1
                && m.get::<Table>(1)?.get::<String>("type")? == "SkillType"
                && m.get::<Table>(1)?.get::<i64>("skillType")? == crossbow_skill;
            let ramp = if m.raw_len() == 1
                && m.get::<Table>(1)?.get::<String>("type")? == "DistanceRamp"
            {
                Some(m.get::<Table>(1)?.get::<Vec<Vec<f64>>>("ramp")?)
            } else {
                None
            };
            let keyword_type = typed_keywords.get(&keyword).copied().filter(|_| {
                !minion
                    && m.raw_len() == 0
                    && matches!(
                        name.as_str(),
                        "Speed"
                            | "CritChance"
                            | "CritMultiplier"
                            | "Damage"
                            | "ManaCost"
                            | "AreaOfEffect"
                            | "Duration"
                            | "ChainChance"
                            | "PoisonChance"
                    )
            });
            let skill_type = required_type
                .filter(|&(ty, negated)| {
                    // Active block uses the separate blocking penalty below, including
                    // on skill parts whose base action lacks the ActiveBlock tag.
                    if name == "MovementSpeedPenalty" && ty == active_block {
                        return false;
                    }
                    if matches!(name.as_str(), "ReservationEfficiency" | "Reserved") {
                        return !minion
                            && flags == 0
                            && keyword == 0
                            && matches!(kind.as_str(), "INC" | "MORE");
                    }
                    if negated {
                        return false;
                    }
                    !minion
                        && (keyword == 0 || (keyword == keyword_spell && name == "Damage"))
                        && matches!(
                            name.as_str(),
                            "Damage"
                                | "Speed"
                                | "MinPhysicalDamage"
                                | "MaxPhysicalDamage"
                                | "WarcrySpeed"
                                | "TotemPlacementSpeed"
                                | "AreaOfEffect"
                                | "Duration"
                                | "CooldownRecovery"
                                | "AdditionalCooldownUses"
                                | "ProjectileCount"
                                | "GrenadeActivateTwice"
                                | "DetonationTime"
                                | "CostEfficiency"
                                | "MovementSpeedPenalty"
                                | "ManaCostEfficiency"
                        )
                })
                .or_else(|| keyword_type.map(|ty| (ty, false)))
                .map(|(ty, negated)| (vec![ty], negated));
            // A Solid Plan requires two independent positive tags. Reservation
            // rules are matched per gem and never accept a skillTypeList.
            let skill_type = if !minion
                && flags == 0
                && keyword == 0
                && name == "Reserved"
                && matches!(kind.as_str(), "INC" | "MORE")
                && m.raw_len() == 2
                && let (Some((a, false)), Some((b, false))) = (type_tag(&m, 1)?, type_tag(&m, 2)?)
            {
                Some((vec![a, b], false))
            } else {
                skill_type
            };
            // Wildsurge Incantation uses a single SkillType tag listing
            // alternatives. Preserve the Spell keyword independently.
            let skill_type = if !minion
                && m.raw_len() == 1
                && keyword == keyword_spell
                && matches!(name.as_str(), "Damage" | "Cost" | "Duration")
                && let tag = m.get::<Table>(1)?
                && tag.get::<String>("type")? == "SkillType"
                && let Some(types) = tag.get::<Option<Vec<u32>>>("skillTypeList")?
                && !types.is_empty()
                && tag.pairs::<mlua::Value, mlua::Value>().count() == 2
            {
                Some((types, false))
            } else {
                skill_type
            };
            // The two Hollow Palm bonuses scale from item ratings, before
            // global defence modifiers. Retain the empty-hand condition.
            if !minion
                && keyword == 0
                && flags == attack
                && m.raw_len() == 2
                && let cond = m.get::<Table>(1)?
                && cond.get::<String>("type")? == "Condition"
                && cond.get::<Option<String>>("var")?.as_deref() == Some("HollowPalm")
                && cond.pairs::<mlua::Value, mlua::Value>().count() == 2
                && let stat = m.get::<Table>(2)?
                && stat.get::<String>("type")? == "PerStat"
                && let Some(source) = stat.get::<Option<String>>("stat")?
                && matches!(
                    (name.as_str(), kind.as_str(), source.as_str()),
                    ("Speed", "MORE", "EvasionOnAllArmourItems")
                        | ("CritChance", "BASE", "EnergyShieldOnAllArmourItems")
                )
                && let divisor = stat.get::<f64>("div")?
                && divisor > 0.
                && stat.pairs::<mlua::Value, mlua::Value>().count() == 3
            {
                values.push(json!([
                    name,
                    kind,
                    m.get::<f64>("value")?,
                    flags,
                    true,
                    [source, divisor, null, false, 0],
                    ["HollowPalm", false]
                ]));
                continue;
            }
            // ModStore adds both local ratings before dividing, and requires
            // the off-hand item to be a shield.
            let shield_scale = if m.raw_len() == 2
                && flags == attack
                && keyword == 0
                && !minion
                && let tag = m.get::<Table>(1)?
                && tag.get::<String>("type")? == "PerStat"
                && tag
                    .get::<Option<Vec<String>>>("statList")?
                    .is_some_and(|list| list == ["ArmourOnWeapon 2", "EvasionOnWeapon 2"])
                && let div = tag.get::<f64>("div")?
                && div > 0.
                && tag.pairs::<mlua::Value, mlua::Value>().count() == 3
                && player_condition(&m, 1)? == Some((json!("UsingShield"), false))
            {
                Some(json!(["ArmourAndEvasionOnShield", div, null, false, 0]))
            } else {
                None
            };
            let shield = shield_scale.is_some();
            // Chakra has a capped multiplier and a skill restriction. Keep
            // both tags so ordinary quarterstaff strikes cannot gain damage.
            let (scale, skill_type) = if !minion
                && flags == 0
                && keyword == 0
                && name == "Damage"
                && kind == "INC"
                && m.raw_len() == 2
                && let tag = m.get::<Table>(2)?
                && tag.get::<String>("type")? == "SkillType"
                && tag.get::<Option<u32>>("skillType")? == Some(combo_stacking)
                && tag.pairs::<mlua::Value, mlua::Value>().count() == 2
                && let count = m.get::<Table>(1)?
                && count.get::<Option<String>>("var")?.as_deref() == Some("ComboStacks")
                && let Some(scale) = scaling(count)?
            {
                (Some(scale), Some((vec![combo_stacking], false)))
            } else if !minion
                && keyword == 0
                && flags == spell
                && name == "Damage"
                && kind == "INC"
                && m.raw_len() == 1
                && let tag = m.get::<Table>(1)?
                && tag.get::<String>("type")? == "PerStat"
                && tag.get::<Option<String>>("stat")?.as_deref() == Some("Mana")
                && let divisor = tag.get::<f64>("div")?
                && divisor > 0.
                && tag.pairs::<mlua::Value, mlua::Value>().count() == 3
            {
                (Some(json!(["Mana", divisor, null, false, 0])), skill_type)
            } else if m.raw_len() == 1 {
                (scaling(m.get::<Table>(1)?)?, skill_type)
            } else {
                (shield_scale, skill_type)
            };
            // SlotName restricts the final scaling of one item's defences.
            // Only accept a trailing condition if it is understood below.
            let slots = if (1..=2).contains(&m.raw_len())
                && flags == 0 && keyword == 0 && !minion
                && matches!(name.as_str(), "Armour" | "Evasion" | "EnergyShield" | "Ward")
                && matches!(kind.as_str(), "INC" | "MORE")
                && let tag = m.get::<Table>(1)?
                && tag.get::<String>("type")? == "SlotName"
                && tag.clone().pairs::<String, mlua::Value>().all(|p| matches!(p,Ok((k,_)) if matches!(k.as_str(),"type" | "slotName" | "slotNameList")))
            {
                if let Some(slot) = tag.get::<Option<String>>("slotName")? {
                    vec![slot]
                } else { tag.get::<Vec<String>>("slotNameList")? }
            } else { Vec::new() };
            // EnergyGenerated is read only by the parent meta skill in
            // CalcTriggers. Do not require the selected spell to be Meta.
            let meta_energy = name == "EnergyGenerated"
                && !minion
                && keyword == 0
                && flags == 0
                && m.raw_len() >= 1
                && m.get::<Table>(1)?.get::<String>("type")? == "SkillType"
                && m.get::<Table>(1)?.get::<u32>("skillType")? == meta
                && !m.get::<Table>(1)?.get::<bool>("neg")?;
            let prefix = usize::from(
                shield || bolts || meta_energy || minion_condition.is_some() || !slots.is_empty(),
            );
            // CalcActiveSkill sets KeywordFlag.Trap from the chosen action's
            // base flags. The ThrowsTrap skill type alone is insufficient.
            let trap = keyword == keyword_trap
                && !minion
                && flags == 0
                && m.raw_len() == 0
                && matches!(
                    name.as_str(),
                    "CooldownRecovery" | "Damage" | "CritMultiplier" | "CritChance"
                );
            let condition = if trap {
                Some((json!("TrapSkill"), false))
            } else if name == "LifeDegenPercent"
                && m.raw_len() == 2
                && prefix == 0
                && ["NoRunicWard", "UsingFlask"]
                    .iter()
                    .enumerate()
                    .all(|(i, key)| {
                        m.get::<Table>(i + 1).is_ok_and(|tag| {
                            tag.get::<String>("type").is_ok_and(|s| s == "Condition")
                                && tag.get::<String>("var").is_ok_and(|s| s == *key)
                                && tag.pairs::<mlua::Value, mlua::Value>().count() == 2
                        })
                    })
            {
                // Uhtred's Chalice requires both conditions, including on custom lines.
                Some((json!({"all":["NoRunicWard","UsingFlask"]}), false))
            } else {
                player_condition(&m, prefix)?
            };
            let minimum_supports = support_thresholds(&m)?;
            let threshold = count_threshold(&m)?;
            if (m.raw_len() != prefix
                && !global
                && skill_type.is_none()
                && ramp.is_none()
                && threshold.is_none()
                && condition.is_none()
                && minimum_supports.is_none()
                && scale.is_none())
                || flags & !supported_flags != 0
                || (keyword != 0
                    && !trap
                    && keyword_type.is_none()
                    && keyword != keyword_attack
                    && keyword != keyword_spell
                    && !(keyword == keyword_hit
                        && matches!(name.as_str(), "Damage" | "CritMultiplier"))
                    && keyword != keyword_warcry
                    && keyword != keyword_totem
                    && keyword != keyword_arrow)
                || !(inversion || matches!(kind.as_str(), "BASE" | "INC" | "MORE"))
                || !matches!(
                    m.get::<mlua::Value>("value")?,
                    mlua::Value::Integer(_) | mlua::Value::Number(_)
                )
            {
                values.clear();
                break;
            }
            if !m.get::<f64>("value")?.is_finite() {
                values.clear();
                break;
            }
            values.push(json!([
                name,
                if inversion { "BASE" } else { &kind },
                if inversion {
                    m.get::<f64>("value")? * 100.
                } else {
                    m.get::<f64>("value")?
                },
                flags,
                global
                    || skill_type.is_some()
                    || threshold.is_some()
                    || scale.is_some()
                    || condition.is_some()
                    || keyword == keyword_totem,
                scale,
                condition,
                minion,
                keyword == keyword_attack && name.ends_with("Damage"),
                keyword == keyword_totem,
                ramp,
                false,
                minimum_supports,
                keyword == keyword_warcry,
                minion && companion_only,
                keyword == keyword_arrow,
                allies_only,
                skill_type,
                slots,
                threshold,
                minion_condition
            ]));
        }
        if !values.is_empty() {
            mods.insert(line, Value::Array(values));
        }
    }
    mods.insert(
        "Cannot Regenerate Mana if you haven't dealt a Critical Hit Recently".into(),
        json!([[
            "NoManaRegen",
            "BASE",
            1,
            0,
            true,
            null,
            ["CritRecently", true]
        ]]),
    );
    mods.insert(
        "Immobilise enemies at 50% buildup instead of 100%".into(),
        json!([["EnemyPoiseThreshold", "MORE", -50, 0, true]]),
    );
    // Custom modifiers need not have an example roll in ModCache. Read the
    // same simple names and flags as ModParser. Omit tagged and keyword forms.
    let parser = "../../src/Modules/ModParser.lua";
    println!("cargo:rerun-if-changed={parser}");
    println!("cargo:rerun-if-changed=src/conditions.rs");
    let source = fs::read_to_string(parser)?;
    let (_, names) = source
        .split_once("local modNameList = {")
        .expect("modifier names");
    let (names, _) = names.split_once("\n}").expect("modifier names end");
    let names = lua
        .load(format!("local bor = bit.bor; return {{{names}}}"))
        .set_name(parser)
        .eval::<Table>()?;
    let mut rolls = serde_json::Map::new();
    // These two MinionModifier tags explicitly name the player as the
    // source of RageEffect, even when the minion has its own Rage.
    for (text, stat, flags) in [("damage", "Damage", 0), ("attack speed", "Speed", attack)] {
        rolls.insert(
            format!("every rage also grants you #% increased minion {text}"),
            json!([[
                stat,
                "INC",
                1,
                flags,
                true,
                ["RageEffect", 1, null, false, 0],
                null,
                true
            ]]),
        );
    }
    rolls.insert(
        "every five rage also grants you #% increased movement speed".into(),
        json!([[
            "MovementSpeed",
            "INC",
            1,
            0,
            true,
            ["Rage", 5, null, false, 0]
        ]]),
    );
    // ModParser emits one PercentStat for each worn armour piece. ModStore
    // rounds each one up independently, excluding the off-hand shield.
    for item in ["item ", ""] {
        rolls.insert(format!("gain additional stun threshold equal to #% of {item}armour on equipped armour items"),
            json!(["Helmet","Gloves","Boots","Body Armour"].map(|slot|
                json!(["StunThreshold","BASE",1,0,true,[format!("ArmourPercentOn{slot}"),100,null,false,0]])
            )));
        rolls.insert(format!("gain additional maximum life equal to #% of the {item}energy shield on equipped body armour"),
            json!([["Life","BASE",1,0,true,["BodyEnergyShieldPercent",100,null,false,0]]]));
    }
    mods.insert(
        "Gain Energy Shield from Equipped Body Armour as extra maximum Life".into(),
        json!([[
            "Life",
            "BASE",
            1,
            0,
            true,
            ["EnergyShieldOnBody Armour", 1, null, false, 0]
        ]]),
    );
    // PercentStat uses the actor's final pool. The attack cost asks for
    // floor before ModStore rounds the result up, added damage does not.
    for element in ["Physical", "Fire", "Cold", "Lightning", "Chaos"] {
        let values = ["Min", "Max"].map(|bound| {
            json!([
                format!("{element}{bound}"),
                "BASE",
                1,
                attack,
                true,
                ["LifePercent", 100, null, false, 0]
            ])
        });
        rolls.insert(
            format!(
                "attacks have added {} damage equal to #% of maximum life",
                element.to_ascii_lowercase()
            ),
            json!(values),
        );
    }
    rolls.insert(
        "attacks have added maximum lightning damage equal to #% of maximum mana".into(),
        json!([[
            "LightningMax",
            "BASE",
            1,
            attack,
            true,
            ["ManaPercent", 100, null, false, 0]
        ]]),
    );
    rolls.insert(
        "attacks cost an additional #% of your maximum mana".into(),
        json!([[
            "ManaCostBase",
            "BASE",
            1,
            attack,
            true,
            ["ManaPercentFloor", 100, null, false, 0]
        ]]),
    );
    // The Ready Stance case in TestCombatStateConditions also checks
    // this generic conditional roll, absent from the current cache.
    rolls.insert(
        "#% increased cast speed if you have used a skill recently".into(),
        json!([[
            "Speed",
            "INC",
            1,
            flag.get::<u32>("Cast")?,
            true,
            null,
            ["UsedSkillRecently", false]
        ]]),
    );
    rolls.insert(
        "attacks gain added physical damage equal to #% of their life cost".into(),
        json!([["AddedPhysicalFromLifeCost", "BASE", 1, attack, true]]),
    );
    // KeywordFlag.Totem is a restriction on the selected skill, even when
    // the wording would otherwise grant an ordinary attack modifier.
    rolls.insert(
        "#% of damage dealt by your totems is leeched to you as life".into(),
        json!([[
            "DamageLifeLeechToPlayer",
            "BASE",
            1,
            0,
            true,
            null,
            null,
            false,
            false,
            true
        ]]),
    );
    for (kind, word, sign) in [
        ("INC", "increased", 1),
        ("INC", "reduced", -1),
        ("MORE", "more", 1),
        ("MORE", "less", -1),
    ] {
        rolls.insert(
            format!("#% {word} warcry speed"),
            json!([["WarcrySpeed", kind, sign, 0, false]]),
        );
        rolls.insert(
            format!("#% {word} totem attack speed"),
            json!([[
                "Speed", kind, sign, attack, true, null, null, false, false, true
            ]]),
        );
    }
    for pair in names.pairs::<String, mlua::Value>() {
        let (name, value) = pair?;
        let (stats, flags) = match value {
            mlua::Value::String(s) => (vec![s.to_str()?.to_owned()], 0),
            mlua::Value::Table(t)
                if t.clone().pairs::<mlua::Value, mlua::Value>().all(|entry| {
                    matches!(entry, Ok((mlua::Value::Integer(_), _)))
                        || matches!(entry, Ok((mlua::Value::String(k),_)) if k.as_bytes()==b"flags")
                }) =>
            {
                (
                    t.clone()
                        .sequence_values::<String>()
                        .collect::<mlua::Result<Vec<_>>>()?,
                    t.get::<Option<i64>>("flags")?.unwrap_or(0),
                )
            }
            _ => continue,
        };
        if flags & !supported_flags != 0 || stats.is_empty() {
            continue;
        }
        if ((name.starts_with("to avoid ") || name.starts_with("to ignore "))
            && stats.iter().all(|n| n.starts_with("Avoid")))
            || (name.starts_with("to dodge ")
                && stats
                    .iter()
                    .all(|n| matches!(n.as_str(), "AttackDodgeChance" | "SpellDodgeChance")))
        {
            rolls.insert(
                format!("#% chance {name}"),
                Value::Array(
                    stats
                        .iter()
                        .map(|stat| json!([stat, "BASE", 1, flags, false]))
                        .collect(),
                ),
            );
        }
        if (stats == ["Ward"] || stats == ["DeflectionRating"]) && flags == 0 {
            rolls.insert(
                format!("+# to {name}"),
                json!([[stats[0], "BASE", 1, 0, false]]),
            );
        }
        if stats.iter().all(|name| {
            (name.starts_with("Instant") && name.ends_with("Leech")) || name.ends_with("Recoup")
        }) {
            rolls.insert(
                format!("#% of {name}"),
                Value::Array(
                    stats
                        .iter()
                        .map(|stat| json!([stat, "BASE", 1, flags, false]))
                        .collect(),
                ),
            );
        }
        for (word, kind, sign) in [
            ("increased", "INC", 1),
            ("reduced", "INC", -1),
            ("more", "MORE", 1),
            ("less", "MORE", -1),
        ] {
            let key = format!("#% {word} {name}");
            // ModParser explicitly overrides the normal item-local rule for this wording.
            let global = key == "#% increased maximum energy shield";
            rolls.insert(
                key,
                Value::Array(
                    stats
                        .iter()
                        .map(|stat| json!([stat, kind, sign, flags, global]))
                        .collect(),
                ),
            );
        }
    }
    rolls.insert(
        "minions gain #% of their maximum life as extra maximum energy shield".into(),
        json!([[
            "LifeGainAsEnergyShield",
            "BASE",
            1,
            0,
            false,
            null,
            null,
            true
        ]]),
    );
    rolls.insert(
        "minions have #% increased maximum energy shield".into(),
        json!([["EnergyShield", "INC", 1, 0, false, null, null, true]]),
    );
    // Recently created is a condition on the owner. The pool checks are
    // nested inside MinionModifier and follow the recipient on conversion.
    rolls.insert(
        "minions created recently have #% increased attack and cast speed".into(),
        json!([[
            "Speed",
            "INC",
            1,
            0,
            true,
            null,
            ["MinionsCreatedRecently", false],
            true
        ]]),
    );
    for (text, stat, kind, condition) in [
        (
            "minions deal #% increased damage while on full life",
            "Damage",
            "INC",
            "FullLife",
        ),
        (
            "minions deal #% increased damage while on full energy shield",
            "Damage",
            "INC",
            "FullEnergyShield",
        ),
        (
            "minions have #% chance to deal double damage while they are on full life",
            "DoubleDamageChance",
            "BASE",
            "FullLife",
        ),
    ] {
        rolls.insert(text.into(),json!([{"stat":stat,"kind":kind,"value":1,"flags":0,"global":true,"minion":true,"minion_condition":condition}]));
    }
    // ModParser wraps gain-as-extra effects in a MinionModifier. Ordinary
    // "as" (without "extra") has a different upstream stat name.
    for from in [
        "Physical",
        "Fire",
        "Cold",
        "Lightning",
        "Chaos",
        "Elemental",
    ] {
        for to in ["Physical", "Fire", "Cold", "Lightning", "Chaos"] {
            if from != to {
                rolls.insert(
                    format!("minions gain #% of {from} damage as extra {to} damage")
                        .to_ascii_lowercase(),
                    json!([[
                        format!("{from}DamageGainAs{to}"),
                        "BASE",
                        1,
                        0,
                        false,
                        null,
                        null,
                        true
                    ]]),
                );
            }
        }
    }
    special_modifiers(&mut rolls, &mut mods);
    rolls.insert(
        "#% chance for spell skills to fire 2 additional projectiles".into(),
        json!([["TwoAdditionalProjectilesChance", "BASE", 1, spell, false]]),
    );
    // Enemy flags apply to all sources of damage. Keep the unconditional
    // form separate from the pinned and cursed target variants.
    for (line, key) in [
        ("bleeding you inflict is aggravated", "AggravateBleed"),
        (
            "your bleeding does not deal extra damage while the enemy is moving",
            "NoExtraBleedDamageToMovingEnemy",
        ),
        (
            "your bleeding does not deal extra damage while the enemy is moving and cannot be aggravated",
            "NoExtraBleedDamageToMovingEnemy",
        ),
    ] {
        mods.insert(line.into(), json!([[key, "BASE", 1, 0, false]]));
    }
    for suffix in ["second", "seconds"] {
        rolls.insert(
            format!("base bleeding duration is # {suffix}"),
            json!([["BleedDurationBase", "BASE", 1, 0, false]]),
        );
    }
    rolls.insert(
        "totems reserve # spirit each".into(),
        json!([["TotemSpirit", "BASE", 1, 0, true]]),
    );
    rolls.insert(
        "+# to ballista totem limit".into(),
        json!([["ActiveBallistaLimit", "BASE", 1, 0, true]]),
    );
    mods.insert(
        "your totem limit is doubled".into(),
        json!([["DoubleTotemLimit", "BASE", 1, 0, true]]),
    );
    // Fire and Spell are both required skill types. A spell with added
    // fire damage does not acquire the Fire tag.
    let fire_spell = |key| {
        json!([[
            key, "BASE", 1, 0, true, null, null, false, false, false, null, true
        ]])
    };
    rolls.insert(
        "fire spells convert #% of fire damage to chaos damage".into(),
        fire_spell("FireDamageConvertToChaos"),
    );
    mods.insert(
        "chaos damage from fire spells contributes to flammability and ignite magnitudes".into(),
        fire_spell("ChaosCanIgnite"),
    );
    mods.insert(
        "ignite inflicted with fire spells deals chaos damage instead of fire damage".into(),
        fire_spell("IgniteToChaos"),
    );
    for (word, sign) in [("more", 1), ("less", -1)] {
        for (life, condition) in [("full", "FullLife"), ("low", "LowLife")] {
            rolls.insert(
                format!("#% {word} critical damage bonus when on {life} life"),
                json!([[
                    "CritMultiplier",
                    "MORE",
                    sign,
                    0,
                    true,
                    null,
                    [condition, false]
                ]]),
            );
        }
    }
    for (word, kind, sign) in [
        ("increased", "INC", 1),
        ("reduced", "INC", -1),
        ("more", "MORE", 1),
        ("less", "MORE", -1),
    ] {
        // Keep custom rolls for wording variants absent from ModCache.
        for (scope, negated) in [("companion", false), ("non-companion", true)] {
            rolls.insert(
                format!("#% {word} reservation efficiency of {scope} skills"),
                json!([{"stat":"ReservationEfficiency","kind":kind,"value":sign,
                    "flags":0,"global":true,"skill_type":[[creates_companion],negated]}]),
            );
        }
    }
    mods.insert(
        "hits ignore non-negative elemental resistances of frozen enemies".into(),
        json!([[
            "IgnoreNonNegativeEleRes",
            "BASE",
            1,
            0,
            true,
            null,
            ["EnemyFrozen", false]
        ]]),
    );
    mods.insert(
        "you can break enemy armour to below 0".into(),
        json!([["CanArmourBreakBelowZero", "BASE", 1, 0, true]]),
    );
    mods.insert(
        "critical hits ignore monster armour".into(),
        json!([["CritIgnoreArmour", "BASE", 1, 0, true]]),
    );
    for (text, types) in [
        (
            "fully broken armour you inflict increases all damage taken from hits instead",
            &["All"][..],
        ),
        (
            "fully broken armour you inflict also increases cold and lightning damage taken from hits",
            &["Cold", "Lightning"][..],
        ),
        (
            "fully broken armour you inflict also increases fire damage taken from hits",
            &["Fire"][..],
        ),
    ] {
        mods.insert(
            text.into(),
            Value::Array(
                types
                    .iter()
                    .map(|t| json!([format!("ArmourBreak{t}"), "BASE", 1, 0, true]))
                    .collect(),
            ),
        );
    }
    incoming_modifiers(&mut rolls, &mut mods);
    recovery_modifiers(&mut rolls, &mut mods, &flag)?;
    let mut inventory = std::collections::BTreeMap::new();
    for entry in load("Data/InventorySlots.lua")?.pairs::<String, Table>() {
        let (name, slot) = entry?;
        inventory.insert(
            name,
            (slot.get::<String>("id")?, slot.get::<u32>("slot_x")?),
        );
    }
    let slots = inventory.keys().collect::<Vec<_>>();
    let jewel_slots = tree.get::<Vec<u32>>("jewelSlots")?;
    let constants = misc_data.get::<Table>("gameConstants")?;
    let legion = load("Data/TimelessJewelData/LegionPassives.lua")?;
    let timeless = definitions::timeless(&lua, &misc_data, &version, &source, &legion)?;
    let rules = definitions::data_table(&lua, &misc_data, "misc")?;
    let defence = json!({
        "swap_ms":misc.get::<f64>("base_weapon_swap_duration_ms")?,
        "low_pool_threshold":rules.get::<f64>("LowPoolThreshold")?,
        "stun_duration":rules.get::<f64>("StunBaseDuration")?,
        "stun_base":rules.get::<f64>("StunBaseMult")?,
        "stun_min":rules.get::<f64>("MinStunChanceNeeded")?,
        "stun_physical":rules.get::<f64>("PhysicalStunMult")?,
        "stun_melee":rules.get::<f64>("MeleeStunMult")?,
        "ticks":rules.get::<f64>("ServerTickRate")?,
        "damage":misc_data.get::<Vec<f64>>("monsterDamageTable")?,
        "crit_bonus":misc_data.get::<Table>("monsterConstants")?.get::<f64>("base_critical_hit_damage_bonus")?,
        "accuracy":misc_data.get::<Vec<f64>>("monsterAccuracyTable")?,
        "evade_max":constants.get::<f64>("DefaultMaxEvadeChancePercent")?,
        "dodge_max":rules.get::<f64>("DodgeChanceCap")?,
        "rage_max":constants.get::<f64>("BaseMaximumRage")?,
        "avoid_cap":rules.get::<f64>("AvoidChanceCap")?,
        "block_max":misc.get::<f64>("object_inherent_base_maximum_block_%_from_ot")?,
        "reduction_max":misc.get::<f64>("maximum_physical_damage_reduction_%")?,
        "deflect_effect":constants.get::<f64>("BasePercentDamageDeflected")?,
        "ward_regen":constants.get::<f64>("BaseWardRegenerationPercentPerMinute")?/6000.,
        "charges":[misc.get::<i32>("max_power_charges")?, misc.get::<i32>("max_frenzy_charges")?, misc.get::<i32>("max_endurance_charges")?]
    });
    let stun = |table: &Table| -> mlua::Result<[f64; 2]> {
        Ok([
            table.get::<f64>("physical_hit_damage_stun_multiplier_+%_final_from_ot")?,
            table.get::<f64>("melee_hit_damage_stun_multiplier_+%_final_from_ot")?,
        ]
        .map(|v| 1. + v / 100.))
    };
    let ailments = json!({
        "poise":misc_data.get::<Vec<f64>>("monsterPoiseThresholdTable")?,
        "stun":[stun(&misc)?,stun(&misc_data.get::<Table>("monsterConstants")?)?],
        "buildup":(["Freeze","Electrocute","HeavyStun","Pin"].map(|name|constants.get::<f64>(format!("{name}DamageScale")).expect("buildup damage scale"))),
        "thresholds":misc_data.get::<Vec<f64>>("monsterAilmentThresholdTable")?,
        "ignite":constants.get::<f64>("IgniteChanceMultiplier")?,
        "base_shock":constants.get::<u32>("BaseShockMagnitude")?,
        "max_chill":constants.get::<u32>("ChillMaxEffect")?,
        "shock_duration":constants.get::<f64>("BaseShockDuration")?,
        "chill_duration":constants.get::<f64>("BaseChillDuration")?,
        "shock":constants.get::<f64>("ShockChanceMultiplier")?,
        "flammability":constants.get::<f64>("BaseFlammabilityDuration")?,
        "chill":constants.get::<f64>("ChillEffectMultiplier")?,
        "duration":(["Ignite","Poison","Bleeding"].map(|name|constants.get::<f64>(format!("Base{name}Duration")).expect("ailment duration"))),
        "damage":(["Ignite","Poison","Bleeding"].map(|name|constants.get::<f64>(format!("{name}HitDamagePercentPerMinute")).expect("ailment damage")/6000.)),
    });
    // Only the names in ModParser's list grant a keystone when entered as text.
    // Allocating the node directly still uses the stats on the active tree.
    let named = definitions::data_table(&lua, &misc_data, "keystones")?
        .sequence_values::<String>()
        .collect::<mlua::Result<Vec<_>>>()?;
    let precision = definitions::data_table(&lua, &misc_data, "highPrecisionMods")?
        .pairs::<String, BTreeMap<String, i32>>()
        .collect::<mlua::Result<BTreeMap<_, _>>>()?;
    let data = json!({"timeless":timeless,"mod_precision":precision,"item_variants":item_variants,"tree_grants":tree_grants,"crit_triggers":crit_triggers,"named_keystones":named,"rolls":rolls,"ailments":ailments,"defence":defence,"enemies":enemies,"armour":armour, "skills":skills,
        "dex_accuracy":definitions::data_table(&lua,&misc_data,"misc")?.get::<f64>("AccuracyPerDexBase")?,
        "base_evasion":misc.get::<i32>("base_evasion_rating")?,
        "mana_regen":misc.get::<f64>("character_inherent_mana_regeneration_rate_per_minute_%")? / 6000.,
        "es_recharge":misc.get::<f64>("energy_shield_recharge_rate_per_minute_%")? / 6000.,
        "cull":(["Normal","Rare","Unique"].map(|rarity|constants.get::<f64>(format!("CullingStrike{rarity}Threshold")).expect("culling threshold"))),
        "monster_life":misc_data.get::<Vec<f64>>("monsterLifeTable")?,
        "leech_resistance":misc_data.get::<Vec<f64>>("monsterLeechResistanceTable")?,
        "leech_cap":constants.get::<f64>("EffectiveMaxDamageForLeech")?,
        "inevitable_crit_penalty":misc_data.get::<f64>("inevitableCritDamageBonusPerReroll")?,
        "crit_bonus":misc.get::<f64>("base_critical_hit_damage_bonus")?,
        "slots":slots,"inventory":inventory,"jewel_slots":jewel_slots,"resist_max":misc.get::<i32>("base_maximum_all_resistances_%")?,"mods":mods,"version":version,"target":target,"classes":classes,"nodes":nodes,
        "gems":gems,"uniques":uniques,"item_bases":bases,"augments":definitions::augments(load("Data/ModRunes.lua")?)?,"roll_units":definitions::roll_units(&lua)?,"catalysts":definitions::catalysts(&lua)?,"legacies":definitions::legacies(&lua)?,"quests":quests,"progression":progression,
        "life_per_level":misc.get::<i32>("life_per_level")?,"mana_per_level":misc.get::<i32>("mana_per_level")?});
    fs::write(
        PathBuf::from(env::var("OUT_DIR")?).join("game.json"),
        serde_json::to_vec(&data)?,
    )?;
    Ok(())
}

fn crit_trigger(list: &Table) -> mlua::Result<Option<String>> {
    if list.raw_len() != 2 {
        return Ok(None);
    }
    let mut id = None;
    for (i, expected) in ["triggered", "triggerOnCrit"].into_iter().enumerate() {
        let m = list.get::<Table>(i + 1)?;
        if m.get::<String>("name")? != "ExtraSkillMod" || m.raw_len() != 1 {
            return Ok(None);
        }
        let tag = m.get::<Table>(1)?;
        if tag.get::<String>("type")? != "SkillId" {
            return Ok(None);
        }
        let skill = tag.get::<String>("skillId")?;
        if id.as_ref().is_some_and(|prev| prev != &skill) {
            return Ok(None);
        }
        let inner = m.get::<Table>("value")?.get::<Table>("mod")?;
        if inner.get::<String>("name")? != "SkillData" || inner.raw_len() != 0 {
            return Ok(None);
        }
        let data = inner.get::<Table>("value")?;
        if data.get::<String>("key")? != expected || !data.get::<bool>("value")? {
            return Ok(None);
        }
        id = Some(skill);
    }
    Ok(id)
}

// Special text forms in ModParser which aren't ordinary numeric rolls.
// The names and effects of keystones themselves come from the active tree.
fn special_modifiers(
    rolls: &mut serde_json::Map<String, Value>,
    mods: &mut serde_json::Map<String, Value>,
) {
    // ModRunes includes stat lines not present in the item modifier cache.
    // The divisors and limits are literals in these ModParser templates.
    for (pattern, stat, kind, value, source, divisor, limit) in [
        (
            "+# to armour per 1 spirit",
            "Armour",
            "BASE",
            1,
            "Spirit",
            1,
            None,
        ),
        (
            "#% increased movement speed per 15 spirit, up to a maximum of 40%",
            "MovementSpeed",
            "INC",
            1,
            "Spirit",
            15,
            Some(40),
        ),
        (
            "-# to spirit per 2 levels",
            "Spirit",
            "BASE",
            -1,
            "Level",
            2,
            None,
        ),
        (
            "gain #% of damage as fire damage per 2% chance to block",
            "DamageGainAsFire",
            "BASE",
            1,
            "BlockChance",
            2,
            None,
        ),
    ] {
        rolls.insert(
            pattern.into(),
            json!([[
                stat,
                kind,
                value,
                0,
                true,
                [source, divisor, limit, limit.is_some(), 0]
            ]]),
        );
    }
    rolls.insert(
        "#% increased mana cost efficiency if you haven't dodge rolled recently".into(),
        json!([[
            "ManaCostEfficiency",
            "INC",
            1,
            0,
            true,
            null,
            ["DodgeRolledRecently", true]
        ]]),
    );
    rolls.insert(
        "gain #% of damage as extra damage of all elements".into(),
        json!([
            ["DamageGainAsLightning", "BASE", 1, 0, true],
            ["DamageGainAsCold", "BASE", 1, 0, true],
            ["DamageGainAsFire", "BASE", 1, 0, true]
        ]),
    );
    rolls.insert(
        "temporary minion skills have +# to limit of minions summoned".into(),
        json!([["TemporaryMinionLimit", "BASE", 1, 0, false]]),
    );
    for (pattern, stat) in [
        ("#% chance to deal double damage", "DoubleDamageChance"),
        ("#% chance to deal triple damage", "TripleDamageChance"),
        (
            "your critical hits have a #% chance to deal double damage",
            "DoubleDamageChanceOnCrit",
        ),
    ] {
        rolls.insert(pattern.into(), json!([[stat, "BASE", 1, 0, false]]));
    }
    for (pattern, stat, sign) in [
        (
            "#% reduced slowing potency of debuffs on you",
            "SlowEffectOnSelf",
            -1,
        ),
        (
            "#% increased slowing potency of debuffs on you",
            "SlowEffectOnSelf",
            1,
        ),
        (
            "#% increased knockback distance",
            "EnemyKnockbackDistance",
            1,
        ),
        (
            "#% reduced knockback distance",
            "EnemyKnockbackDistance",
            -1,
        ),
        (
            "#% increased quantity of items dropped by slain normal enemies",
            "LootQuantityNormalEnemies",
            1,
        ),
        (
            "#% increased rarity of items dropped by slain magic enemies",
            "LootRarityMagicEnemies",
            1,
        ),
        (
            "#% increased bonuses gained from left equipped ring",
            "EffectOfBonusesFromRing 1",
            1,
        ),
        (
            "#% increased bonuses gained from right equipped ring",
            "EffectOfBonusesFromRing 2",
            1,
        ),
        (
            "#% increased effect of consecrated ground you create",
            "ConsecratedGroundEffect",
            1,
        ),
        (
            "#% reduced effect of consecrated ground you create",
            "ConsecratedGroundEffect",
            -1,
        ),
        ("#% increased effect of incision", "IncisionEffect", 1),
        ("#% increased effect of your marks", "MarkEffect", 1),
        ("#% increased aura effect", "AuraEffect", 1),
        ("#% increased effect of auras on you", "AuraEffectOnSelf", 1),
        (
            "auras from your skills have #% increased effect on you",
            "SkillAuraEffectOnSelf",
            1,
        ),
        ("#% increased buff effect", "BuffEffect", 1),
        ("#% reduced enemy stun threshold", "EnemyStunThreshold", -1),
        ("#% increased enemy stun threshold", "EnemyStunThreshold", 1),
        (
            "stuns from critical hits have #% increased duration",
            "EnemyStunDurationOnCrit",
            1,
        ),
    ] {
        rolls.insert(pattern.into(), json!([[stat, "INC", sign, 0, false]]));
    }
    let mut rings = vec![];
    for slot in ["Ring 1", "Ring 2", "Ring 3", "Amulet"] {
        rings.push(json!([
            format!("EffectOfBonusesFrom{slot}"),
            "INC",
            1,
            0,
            false
        ]));
        if slot == "Ring 3" {
            rolls.insert(
                "#% increased bonuses gained from equipped rings".into(),
                json!(rings),
            );
        }
    }
    rolls.insert(
        "#% increased bonuses gained from equipped rings and amulets".into(),
        json!(rings),
    );
    for (suffix, stat) in [
        ("rarity of items found", "LootRarity"),
        ("rarity of items dropped", "LootRarity"),
        ("quantity of items found", "LootQuantity"),
        ("quantity of items dropped", "LootQuantity"),
        ("item quantity", "LootQuantity"),
    ] {
        for (prefix, kind, sign) in [
            ("increased", "INC", 1),
            ("reduced", "INC", -1),
            ("more", "MORE", 1),
            ("less", "MORE", -1),
        ] {
            rolls.insert(
                format!("#% {prefix} {suffix}"),
                json!([[stat, kind, sign, 0, false]]),
            );
        }
    }
    mods.insert(
        "increases and reductions to companion damage also apply to you".into(),
        json!([["CompanionDamageAppliesToPlayer", "BASE", 1, 0, true]]),
    );
    for element in ["", "Physical", "Fire", "Cold", "Lightning", "Chaos"] {
        let name = format!("{element}LuckyHitsChance");
        let prefix = if element.is_empty() {
            String::new()
        } else {
            format!("{} ", element.to_ascii_lowercase())
        };
        rolls.insert(
            format!("#% chance for {prefix}damage with hits to be lucky"),
            json!([[name, "BASE", 1, 0, false]]),
        );
        // ModParser's generic "Your Damage with Hits is Lucky" returns
        // no modifiers in this revision. Only the typed forms are mapped.
        if element.is_empty() {
            continue;
        }
        mods.insert(
            format!("{prefix}damage with hits is lucky"),
            json!([[name, "BASE", 100, 0, false]]),
        );
    }
    mods.insert(
        "damage with hits is lucky against enemies that are on low life".into(),
        json!([[
            "LuckyHitsChance",
            "BASE",
            100,
            0,
            true,
            null,
            ["EnemyLowLife", false]
        ]]),
    );
    for verb in ["affect", "affects"] {
        for (source, key) in [
            ("damage", "MinionDamageAppliesToPlayer"),
            ("attack speed", "MinionAttackSpeedAppliesToPlayer"),
        ] {
            let phrase = format!("increases and reductions to minion {source} also {verb} you");
            mods.insert(phrase.clone(), json!([[key, "BASE", 100, 0, true]]));
            if source == "damage" {
                rolls.insert(
                    format!("{phrase} at #% of their value"),
                    json!([[key, "BASE", 1, 0, true]]),
                );
            }
        }
    }
    mods.insert(
        "projectiles fork".into(),
        json!([
            ["ForkOnce", "BASE", 1, 0, true],
            ["ForkCountMax", "BASE", 1, 0, true]
        ]),
    );
    mods.insert(
        "projectiles pierce an additional target".into(),
        json!([["PierceCount", "BASE", 1, 0, true]]),
    );
    for (phrase, stat, kind, value) in [
        (
            "projectiles pierce # additional targets",
            "PierceCount",
            "BASE",
            1,
        ),
        (
            "projectiles deal #% increased damage with hits for each time they have pierced",
            "HitDamagePerPierce",
            "INC",
            1,
        ),
        (
            "projectiles have #% increased critical hit chance for each time they have pierced",
            "CritChancePerPierce",
            "INC",
            1,
        ),
        (
            "benefits from consuming frenzy charges for your skills have #% chance to be doubled",
            "ConsumedFrenzyChargeEffect",
            "BASE",
            1,
        ),
        (
            "benefits from consuming power charges for your skills have #% chance to be doubled",
            "ConsumedPowerChargeEffect",
            "BASE",
            1,
        ),
        (
            "skills deal #% increased damage per connected red support gem",
            "SkillDamageIncreasedPerRedSupport",
            "BASE",
            1,
        ),
        (
            "skills have #% increased skill speed per connected green support gem",
            "SkillSpeedIncreasedPerGreenSupport",
            "BASE",
            1,
        ),
        (
            "skills have #% increased critical hit chance per connected blue support gem",
            "SkillCritChanceIncreasedPerBlueSupport",
            "BASE",
            1,
        ),
        (
            "#% reduced movement speed penalty while actively blocking",
            "BlockingMovementPenalty",
            "INC",
            -1,
        ),
        (
            "#% reduced movement speed penalty while blocking",
            "BlockingMovementPenalty",
            "INC",
            -1,
        ),
        (
            "#% reduced movement speed penalty from using skills while moving",
            "MovementSpeedPenalty",
            "INC",
            -1,
        ),
        (
            "#% less movement speed penalty from using skills while moving",
            "MovementSpeedPenalty",
            "MORE",
            -1,
        ),
        ("#% reduced detonation time", "DetonationTime", "INC", -1),
        ("#% increased blind effect", "EnemyBlindEffect", "INC", 1),
        (
            "#% increased effect of blind from melee weapons",
            "EnemyBlindEffect",
            "INC",
            1,
        ),
        ("#% increased detonation time", "DetonationTime", "INC", 1),
        ("grants # passive skill point", "ExtraPoints", "BASE", 1),
        ("grants # passive skill points", "ExtraPoints", "BASE", 1),
        (
            "# passive skill points become weapon set skill points",
            "PassivePointsToWeaponSetPoints",
            "BASE",
            1,
        ),
        (
            "+# weapon set passive skill points",
            "WeaponSetPassivePoints",
            "BASE",
            1,
        ),
        ("break #% increased armour", "ArmourBreakPerHit", "INC", 1),
        // ModParser uses these to enable the configuration flag. Their
        // percentages are not flat armour break on the selected attack.
        (
            "break armour equal to #% of hit damage dealt",
            "CanArmourBreak",
            "BASE",
            1,
        ),
        (
            "break #% of armour on heavy stunning an enemy",
            "CanArmourBreak",
            "BASE",
            1,
        ),
        (
            "break armour on critical hit with spells equal to #% of physical damage dealt",
            "SpellCritArmourBreak",
            "BASE",
            1,
        ),
        (
            "#% chance to ignore enemy armour",
            "ChanceToIgnoreEnemyArmour",
            "BASE",
            1,
        ),
        (
            "#% chance to ignore enemy physical damage reduction",
            "ChanceToIgnoreEnemyPhysicalDamageReduction",
            "BASE",
            1,
        ),
        (
            "hits have #% chance to ignore enemy physical damage reduction",
            "ChanceToIgnoreEnemyPhysicalDamageReduction",
            "BASE",
            1,
        ),
        (
            "#% chance for trigger skills to refund half of energy spent",
            "EnergyRefundChance",
            "BASE",
            1,
        ),
        (
            "invocated spells have #% chance to consume half as much energy",
            "EnergyConsumeHalfChance",
            "BASE",
            1,
        ),
        (
            "invocated skills have #% increased maximum energy",
            "MaximumEnergy",
            "INC",
            1,
        ),
        ("#% faster dodge roll", "DodgeRollSpeed", "INC", 1),
        (
            "+# metres to dodge roll distance",
            "DodgeRollDistance",
            "BASE",
            1,
        ),
        (
            "+# metre to dodge roll distance",
            "DodgeRollDistance",
            "BASE",
            1,
        ),
        (
            "+# metre to dodge roll distance if you've dodge rolled recently",
            "DodgeRollDistance",
            "BASE",
            1,
        ),
        (
            "+# metres to dodge roll distance if you've dodge rolled recently",
            "DodgeRollDistance",
            "BASE",
            1,
        ),
    ] {
        rolls.insert(phrase.into(), json!([[stat, kind, value, 0, false]]));
    }
    rolls.insert(
        "blue: skills have #% less cost".into(),
        json!([[
            "Cost",
            "MORE",
            -1,
            0,
            true,
            null,
            ["MostNumerousBlueSocketedSupports", false]
        ]]),
    );
    mods.insert(
        "no movement speed penalty while shield is raised".into(),
        json!([["BlockingMovementPenalty", "MORE", -100, 0, true]]),
    );
    rolls.insert(
        "#% reduced movement speed penalty while readied".into(),
        json!([[
            "MovementSpeedPenalty",
            "INC",
            -1,
            0,
            true,
            null,
            ["Readied", false]
        ]]),
    );
    rolls.insert(
        "green: #% less movement speed penalty from using skills while moving".into(),
        json!([[
            "MovementSpeedPenalty",
            "MORE",
            -1,
            0,
            true,
            null,
            ["MostNumerousGreenSocketedSupports", false]
        ]]),
    );
    mods.insert(
        "your curse limit is equal to your maximum power charges".into(),
        json!([["CurseLimitIsMaximumPowerCharges", "BASE", 1, 0, true]]),
    );
    for (text, key) in [
        ("onslaught", "Onslaught"),
        ("arcane surge", "ArcaneSurge"),
        ("unholy might", "UnholyMight"),
        ("adrenaline", "Adrenaline"),
    ] {
        for prefix in ["", "you have "] {
            mods.insert(
                format!("{prefix}{text}"),
                json!([[key, "BASE", 1, 0, true]]),
            );
        }
        mods.insert(
            format!("you have {text} while on low life"),
            json!([[key, "BASE", 1, 0, true, null, ["LowLife", false]]]),
        );
    }
    for (text, key) in [
        ("effect of onslaught on you", "OnslaughtEffect"),
        ("onslaught effect", "OnslaughtEffect"),
        ("effect of arcane surge on you", "ArcaneSurgeEffect"),
        ("effect of buffs on you", "BuffEffectOnSelf"),
    ] {
        for (word, sign) in [("increased", 1), ("reduced", -1)] {
            rolls.insert(
                format!("#% {word} {text}"),
                json!([[key, "INC", sign, 0, false]]),
            );
        }
    }
    mods.insert(
        "arcane surge grants more life regeneration rate instead of mana regeneration rate".into(),
        json!([["ArcaneSurgeLifeRegen", "BASE", 1, 0, true]]),
    );
    mods.insert(
        "trigger skills refund half of energy spent".into(),
        json!([["EnergyRefundChance", "BASE", 100, 0, false]]),
    );
    mods.insert(
        "cannot dodge roll or sprint".into(),
        json!([
            ["CannotDodgeRoll", "BASE", 1, 0, false],
            ["CannotSprint", "BASE", 1, 0, true]
        ]),
    );
    mods.insert(
        "evasion rating is doubled while sprinting".into(),
        json!([[
            "DoubleEvasionWhileSprinting",
            "BASE",
            1,
            0,
            true,
            null,
            ["Sprinting", false]
        ]]),
    );
    // ModParser expands all resistances to the three elements plus chaos.
    for (sign, scale) in [("+", 1), ("-", -1), ("", 1)] {
        rolls.insert(
            format!("{sign}#% to all resistances"),
            json!([
                ["ElementalResist", "BASE", scale, 0, true],
                ["ChaosResist", "BASE", scale, 0, true]
            ]),
        );
    }
    // ModParser's unqualified elemental ailment source overrides.
    for (wording, flags) in [
        (
            "your elemental damage can shock",
            &["ColdCanShock", "FireCanShock"][..],
        ),
        (
            "elemental damage from hits contributes to flammability, ignite, and chill magnitudes, freeze buildup, and shock chance",
            &[
                "FireCanChill",
                "FireCanFreeze",
                "FireCanShock",
                "ColdCanIgnite",
                "ColdCanShock",
                "LightningCanIgnite",
                "LightningCanChill",
                "LightningCanFreeze",
            ][..],
        ),
        ("your fire damage can shock", &["FireCanShock"][..]),
        (
            "all damage can freeze",
            &[
                "PhysicalCanFreeze",
                "LightningCanFreeze",
                "FireCanFreeze",
                "ChaosCanFreeze",
            ][..],
        ),
        (
            "all your damage can freeze",
            &[
                "PhysicalCanFreeze",
                "LightningCanFreeze",
                "FireCanFreeze",
                "ChaosCanFreeze",
            ][..],
        ),
        ("your cold damage can ignite", &["ColdCanIgnite"][..]),
        (
            "your lightning damage can ignite",
            &["LightningCanIgnite"][..],
        ),
        (
            "your fire damage can shock but not ignite",
            &["FireCanShock", "FireCannotIgnite"][..],
        ),
        (
            "your cold damage can ignite but not freeze or chill",
            &["ColdCanIgnite", "ColdCannotFreeze", "ColdCannotChill"][..],
        ),
        (
            "fire damage from hits contributes to shock chance instead of flammability and ignite magnitudes",
            &["FireCanShock", "FireCannotIgnite"][..],
        ),
        (
            "cold damage from hits contributes to flammability and ignite magnitudes instead of chill magnitude or freeze buildup",
            &["ColdCanIgnite", "ColdCannotFreeze", "ColdCannotChill"][..],
        ),
        (
            "lightning damage from hits contributes to freeze buildup instead of shock chance",
            &["LightningCanFreeze", "LightningCannotShock"][..],
        ),
        (
            "chaos damage from hits also contributes to freeze buildup",
            &["ChaosCanFreeze"][..],
        ),
        (
            "chaos damage from hits also contributes to electrocute buildup",
            &["ChaosCanElectrocute"][..],
        ),
        (
            "cannot immobilise enemies",
            &[
                "CannotElectrocute",
                "CannotFreeze",
                "CannotHeavyStun",
                "CannotPin",
            ][..],
        ),
        (
            "cannot inflict elemental ailments",
            &["CannotIgnite", "CannotChill", "CannotFreeze", "CannotShock"][..],
        ),
        ("your cold damage cannot freeze", &["ColdCannotFreeze"][..]),
        ("your cold damage cannot chill", &["ColdCannotChill"][..]),
        (
            "your lightning damage can freeze but not shock",
            &["LightningCanFreeze", "LightningCannotShock"][..],
        ),
        ("your chaos damage can shock", &["ChaosCanShock"][..]),
        (
            "chaos damage from hits also contributes to shock chance",
            &["ChaosCanShock"][..],
        ),
        ("your chaos damage can chill", &["ChaosCanChill"][..]),
        (
            "ignite you inflict deals chaos damage instead of fire damage",
            &["IgniteToChaos"][..],
        ),
        (
            "elemental damage also contributes to bleeding magnitude",
            &["FireCanBleed", "ColdCanBleed", "LightningCanBleed"][..],
        ),
        (
            "bleeding you inflict deals fire damage instead of physical damage",
            &["BleedToFire"][..],
        ),
        ("physical damage is pinning", &["PhysicalCanPin"][..]),
        ("your chaos damage can ignite", &["ChaosCanIgnite"][..]),
        (
            "chaos damage can ignite, chill and shock",
            &["ChaosCanIgnite", "ChaosCanChill", "ChaosCanShock"][..],
        ),
        ("your physical damage can chill", &["PhysicalCanChill"][..]),
        (
            "physical damage from hits contributes to chill magnitude and freeze buildup",
            &["PhysicalCanChill", "PhysicalCanFreeze"][..],
        ),
        ("your physical damage can shock", &["PhysicalCanShock"][..]),
        (
            "your physical damage can freeze",
            &["PhysicalCanFreeze"][..],
        ),
        (
            "your lightning damage can freeze",
            &["LightningCanFreeze"][..],
        ),
    ] {
        mods.insert(
            wording.into(),
            Value::Array(
                flags
                    .iter()
                    .map(|flag| json!([flag, "BASE", 1, 0, true]))
                    .collect(),
            ),
        );
    }
    // ExtraAura grants the same four flags to the actor and nearby allies.
    // Keep separate rows so disabling allied auras leaves the actor intact.
    for text in [
        "all damage from you and allies in your presence contributes to ignite chance and magnitude",
        "all damage from you and allies in your presence contributes to flammability and ignite magnitudes",
    ] {
        let mut rows = Vec::new();
        for flag in [
            "PhysicalCanIgnite",
            "ColdCanIgnite",
            "LightningCanIgnite",
            "ChaosCanIgnite",
        ] {
            rows.push(json!([flag, "BASE", 1, 0, true]));
            rows.push(json!({"stat":flag, "kind":"BASE", "value":1, "flags":0, "global":true, "minion":true,"allies_only":true}));
        }
        mods.insert(text.into(), Value::Array(rows));
    }
    // ModParser accepts each damage type independently. Keep the general
    // "Can" flag separate from a source-specific permission.
    for ailment in ["Bleed", "Poison", "Ignite"] {
        let word = ailment.to_ascii_lowercase();
        for text in [
            format!("all damage can {word}"),
            format!("all damage with hits can {word}"),
            format!("all damage from hits contributes to {word} magnitude"),
        ] {
            mods.insert(text, json!([[format!("Can{ailment}"), "BASE", 1, 0, true]]));
        }
    }
    for kind in ["Fire", "Cold", "Lightning", "Chaos"] {
        let word = kind.to_ascii_lowercase();
        mods.insert(
            format!("{word} damage also contributes to bleeding magnitude"),
            json!([[format!("{kind}CanBleed"), "BASE", 1, 0, true]]),
        );
        if kind != "Chaos" {
            for prefix in ["", "your "] {
                mods.insert(
                    format!("{prefix}{word} damage can poison"),
                    json!([[format!("{kind}CanPoison"), "BASE", 1, 0, true]]),
                );
            }
        }
    }
    for noun in ["enemy", "enemies"] {
        rolls.insert(
            format!("non-vaal strike skills target # additional nearby {noun}"),
            json!([["AdditionalStrikeTarget", "BASE", 1, 0, false]]),
        );
    }
    rolls.insert(
        "skills have -# seconds to cooldown".into(),
        json!([["CooldownRecoveryFromTemporalis", "BASE", -1, 0, false]]),
    );
    rolls.insert(
        "skills have #% chance to not consume a cooldown when used".into(),
        json!([["CooldownChanceNotConsume", "BASE", 0.01, 0, false]]),
    );
    for (phrase, stat, value) in [
        (
            "physical damage taken bypasses energy shield",
            "PhysicalEnergyShieldBypass",
            100,
        ),
        (
            "all damage taken bypasses energy shield",
            "AllEnergyShieldBypass",
            100,
        ),
        ("all damage taken bypasses runic ward", "WardBypass", 100),
        (
            "you cannot recover energy shield to above armour",
            "ArmourESRecoveryCap",
            1,
        ),
        (
            "cannot recover energy shield to above armour",
            "ArmourESRecoveryCap",
            1,
        ),
        (
            "cannot recover energy shield to above evasion rating",
            "EvasionESRecoveryCap",
            1,
        ),
        (
            "stun threshold is based on energy shield instead of life",
            "StunThresholdEnergyShieldPercent",
            100,
        ),
        (
            "the effect of chill on you is reversed",
            "SelfChillEffectIsReversed",
            1,
        ),
        ("cannot evade enemy attacks", "CannotEvade", 1),
        ("attacks against you always hit", "CannotEvade", 1),
        ("attacks cannot hit you", "AlwaysEvade", 1),
        (
            "enemies have an accuracy penalty against you based on distance",
            "EnemyAccuracyDistancePenalty",
            1,
        ),
        (
            "monsters cannot block your attacks",
            "EnemyCannotBlockAttacks",
            1,
        ),
        ("knocks enemies back on hit", "Knockback", 1),
        ("cannot block attacks", "CannotBlockAttacks", 1),
        ("you cannot block", "CannotBlockAttacks", 1),
        ("cannot block attack damage", "CannotBlockAttacks", 1),
        ("cannot block spells", "CannotBlockSpells", 1),
        ("cannot block spell damage", "CannotBlockSpells", 1),
        ("chance to block damage is lucky", "BlockChanceIsLucky", 1),
    ] {
        mods.insert(phrase.into(), json!([[stat, "BASE", value, 0, false]]));
    }
    mods.insert(
        "knockback direction is reversed".into(),
        json!([["EnemyKnockbackDistance", "MORE", -200, 0, false]]),
    );
    mods.insert(
        "cannot block".into(),
        json!([
            ["CannotBlockAttacks", "BASE", 1, 0, false],
            ["CannotBlockSpells", "BASE", 1, 0, false]
        ]),
    );
    for (text, flag) in [("lucky", "AllBlockLucky"), ("unlucky", "AllBlockUnlucky")] {
        for prefix in ["", "your "] {
            mods.insert(
                format!("{prefix}chance to block is {text}"),
                json!([[flag, "BASE", 1, 0, false]]),
            );
        }
    }
    for (pattern, key) in [
        (
            "stun threshold is based on #% of your energy shield instead of life",
            "StunThresholdEnergyShieldPercent",
        ),
        (
            "stun threshold is based on #% of your mana instead of life",
            "StunThresholdManaPercent",
        ),
        (
            "#% of your energy shield is added to your stun threshold",
            "ESToStunThresholdPercent",
        ),
        (
            "+#% block chance against projectiles",
            "ProjectileBlockChance",
        ),
        (
            "warcries empower # additional attacks",
            "ExtraEmpoweredAttacks",
        ),
        (
            "warcries empower # additional attack",
            "ExtraEmpoweredAttacks",
        ),
        ("warcries have a minimum of # power", "MinimumWarcryPower"),
        ("warcries have minimum of # power", "CryWolfMinimumPower"),
        ("+# to maximum rage", "MaximumRage"),
        ("+# to minimum rage", "MinimumRage"),
        (
            "inherent rage loss starts # seconds later",
            "InherentRageLossDelay",
        ),
        (
            "inherent rage loss starts # second later",
            "InherentRageLossDelay",
        ),
        ("base maximum nightguard is #", "Nightguard"),
        ("+# to maximum nightguard", "Nightguard"),
        ("recover # life when you block", "LifeOnBlock"),
        (
            "recover # energy shield when you block spell damage",
            "EnergyShieldOnSpellBlock",
        ),
        (
            "+#% to maximum chance to dodge spell hits",
            "SpellDodgeChanceMax",
        ),
        ("recover # runic ward when you block", "WardOnBlock"),
        ("# life gained when you block", "LifeOnBlock"),
        ("# mana gained when you block", "ManaOnBlock"),
        ("# energy shield when you block", "EnergyShieldOnBlock"),
        ("#% chance to block", "BlockChance"),
        ("#% chance to block spells", "SpellBlockChance"),
        ("#% chance to block spell damage", "SpellBlockChance"),
        ("+#% to spell block chance", "SpellBlockChance"),
        (
            "#% chance to block projectile attack damage",
            "ProjectileBlockChance",
        ),
        (
            "#% chance to block projectile spell damage",
            "ProjectileSpellBlockChance",
        ),
    ] {
        rolls.insert(pattern.into(), json!([[key, "BASE", 1, 0, false]]));
    }
    for (word, n) in [("", 5), ("non-chaos ", 4)] {
        rolls.insert(
            format!("#% of {word}damage taken bypasses energy shield"),
            Value::Array(
                ["Physical", "Lightning", "Cold", "Fire", "Chaos"]
                    .iter()
                    .take(n)
                    .map(|t| json!([format!("{t}EnergyShieldBypass"), "BASE", 1, 0, false]))
                    .collect(),
            ),
        );
    }
    mods.insert(
        "immune to chaos damage and bleeding".into(),
        json!([
            ["ChaosInoculation", "BASE", 1, 0, false],
            ["BleedImmune", "BASE", 1, 0, false]
        ]),
    );
    for (text, key, kind, value) in [
        ("maximum life is 1", "OneLife", "BASE", 1),
        ("immune to chaos damage", "ChaosInoculation", "BASE", 1),
        (
            "maximum life becomes 1, immune to chaos damage",
            "ChaosInoculation",
            "BASE",
            1,
        ),
        (
            "gain no inherent bonuses from attributes",
            "NoAttributeBonuses",
            "BASE",
            1,
        ),
        (
            "gain no inherent bonuses from strength",
            "NoStrBonusToLife",
            "BASE",
            1,
        ),
        (
            "gain no inherent bonuses from intelligence",
            "NoIntBonusToMana",
            "BASE",
            1,
        ),
        (
            "gain no inherent bonuses from dexterity",
            "NoDexBonusToAccuracy",
            "BASE",
            1,
        ),
        (
            "gain no inherent bonus from strength",
            "NoStrBonusToLife",
            "BASE",
            1,
        ),
        (
            "gain no inherent bonus from intelligence",
            "NoIntBonusToMana",
            "BASE",
            1,
        ),
        (
            "strength provides no inherent bonus to maximum life",
            "NoStrBonusToLife",
            "BASE",
            1,
        ),
        (
            "strength provides no bonus to maximum life",
            "NoStrBonusToLife",
            "BASE",
            1,
        ),
        (
            "intelligence provides no inherent bonus to maximum mana",
            "NoIntBonusToMana",
            "BASE",
            1,
        ),
        (
            "intelligence provides no bonus to maximum mana",
            "NoIntBonusToMana",
            "BASE",
            1,
        ),
        (
            "inherent bonuses from intelligence, strength and dexterity are doubled",
            "DoubledInherentAttributeBonuses",
            "BASE",
            1,
        ),
        (
            "inherent bonuses gained from attributes are doubled",
            "DoubledInherentAttributeBonuses",
            "BASE",
            1,
        ),
        ("cannot have energy shield", "CannotHaveES", "BASE", 1),
        (
            "you have no elemental resistances",
            "NoElementalResist",
            "BASE",
            1,
        ),
        (
            "lightning resistance does not affect lightning damage taken",
            "SelfIgnoreLightningResistance",
            "BASE",
            1,
        ),
        (
            "evasion rating is doubled if you have not been hit recently",
            "DoubleEvasionBeforeHit",
            "BASE",
            1,
        ),
        (
            "gain 0% to 40% increased movement speed at random when hit, until hit again",
            "HaveGamblesprint",
            "BASE",
            1,
        ),
        (
            "armour is increased by uncapped fire resistance",
            "ArmourIncreasedByUncappedFireRes",
            "BASE",
            1,
        ),
        (
            "energy shield is increased by uncapped cold resistance",
            "EnergyShieldIncreasedByUncappedColdRes",
            "BASE",
            1,
        ),
        (
            "evasion rating is increased by uncapped lightning resistance",
            "EvasionRatingIncreasedByUncappedLightningRes",
            "BASE",
            1,
        ),
        (
            "elemental ailment threshold is increased by uncapped chaos resistance",
            "AilmentThresholdIncreasedByUncappedChaosRes",
            "BASE",
            1,
        ),
        (
            "maximum physical damage reduction is 50%",
            "HalfPhysicalReductionCap",
            "BASE",
            1,
        ),
        (
            "current energy shield also grants elemental damage reduction",
            "EnergyShieldElementalDefence",
            "BASE",
            1,
        ),
        (
            "defend against hits as though you had 1% more armour per 1% current energy shield",
            "ArmourDefencePerShield",
            "BASE",
            1,
        ),
        ("you are blind", "Blind", "BASE", 1),
        (
            "the effect of blind on you is reversed",
            "BlindEffectReversed",
            "BASE",
            1,
        ),
        (
            "ignore all movement penalties from armour",
            "IgnoreMovementPenalties",
            "BASE",
            1,
        ),
        ("you have no mana", "NoMana", "BASE", 1),
        (
            "all damage is taken from mana before life",
            "DamageTakenFromManaBeforeLife",
            "BASE",
            100,
        ),
        (
            "converts all evasion rating to armour",
            "EvasionConvertToArmour",
            "BASE",
            100,
        ),
        (
            "convert all armour to evasion rating",
            "ArmourConvertToEvasion",
            "BASE",
            100,
        ),
        (
            "converts all energy shield to mana",
            "EnergyShieldConvertToMana",
            "BASE",
            100,
        ),
        (
            "maximum energy shield cannot be converted",
            "EnergyShieldCannotBeConverted",
            "BASE",
            1,
        ),
        (
            "you can use grenade skills with any main hand martial weapon",
            "GrenadesUseMainHandMartialWeapon",
            "BASE",
            1,
        ),
        (
            "every second slam skill you use yourself is ancestrally boosted",
            "AncestralEmpowerment",
            "BASE",
            1,
        ),
        (
            "all attacks count as empowered attacks",
            "AlwaysEmpowered",
            "BASE",
            1,
        ),
        ("mana costs are doubled", "ManaCost", "MORE", 100),
        ("doubles mana costs", "ManaCost", "MORE", 100),
        (
            "skill mana costs converted to life costs",
            "HybridManaAndLifeCost_Life",
            "BASE",
            100,
        ),
        (
            "inherent life granted by strength is halved",
            "HalvesLifeFromStrength",
            "BASE",
            1,
        ),
        (
            "evasion rating is doubled against projectile attacks",
            "ProjectileEvasion",
            "MORE",
            100,
        ),
        (
            "evasion rating is doubled against melee attacks",
            "MeleeEvasion",
            "MORE",
            100,
        ),
        ("chance to evade is unlucky", "UnluckyEvade", "BASE", 1),
        ("chance to deflect is lucky", "DeflectIsLucky", "BASE", 1),
        (
            "you have no accuracy penalty at distance",
            "NoAccuracyDistancePenalty",
            "BASE",
            1,
        ),
        ("accuracy rating is doubled", "Accuracy", "MORE", 100),
        (
            "inevitable critical hits",
            "InevitableCriticalHits",
            "BASE",
            1,
        ),
        ("bifurcates critical hits", "BifurcateCrit", "BASE", 1),
        (
            "your critical hit chance is lucky",
            "CritChanceLucky",
            "BASE",
            1,
        ),
        (
            "lightning damage with non-critical hits is lucky",
            "LightningNoCritLucky",
            "BASE",
            1,
        ),
        (
            "your damage with critical hits is lucky",
            "CritLucky",
            "BASE",
            1,
        ),
        ("no critical damage bonus", "NoCritMultiplier", "BASE", 1),
        (
            "you have no critical damage bonus",
            "NoCritMultiplier",
            "BASE",
            1,
        ),
        (
            "critical hits ignore enemy monster elemental resistances",
            "CritIgnoreElementalResistance",
            "BASE",
            1,
        ),
        (
            "critical hits ignore enemy monster lightning resistance",
            "CritIgnoreLightningResistance",
            "BASE",
            1,
        ),
        (
            "critical hits ignore non-negative enemy monster elemental resistances",
            "CritIgnorePositiveResistance",
            "BASE",
            1,
        ),
        ("critical hits poison the enemy", "PoisonOnCrit", "BASE", 1),
        ("deal no non-fire damage", "FireOnly", "BASE", 1),
        (
            "withered you inflict also increases chaos hit damage taken",
            "WitheredAddsChaosHitDamageTaken",
            "BASE",
            1,
        ),
        (
            "you deal no damage over time",
            "DealNoDamageOverTime",
            "BASE",
            1,
        ),
    ] {
        mods.insert(
            text.into(),
            json!([[key, kind, value, 0, key == "Accuracy"]]),
        );
    }
    for (pattern, stat) in [
        ("your critical damage bonus is #%", "CritBonusOverride"),
        (
            "your maximum energy shield is equal to #% of your strength",
            "StrengthAsMaximumES",
        ),
        (
            "dexterity's accuracy bonus instead grants +# to accuracy rating per dexterity",
            "DexAccBonusOverride",
        ),
        (
            "your base energy shield recharge delay is # seconds",
            "EnergyShieldRechargeBase",
        ),
        (
            "regenerate # life per second per maximum energy shield",
            "LifeRegenPerMaximumES",
        ),
        (
            "gain #% of maximum life as extra maximum energy shield",
            "LifeGainAsEnergyShield",
        ),
        (
            "gain #% of life as extra maximum energy shield",
            "LifeGainAsEnergyShield",
        ),
        (
            "gain #% of maximum mana as extra maximum energy shield",
            "ManaGainAsEnergyShield",
        ),
        (
            "gain #% of mana as extra maximum energy shield",
            "ManaGainAsEnergyShield",
        ),
        (
            "#% of maximum life converted to energy shield",
            "LifeConvertToEnergyShield",
        ),
        ("gain #% of maximum mana as armour", "ManaGainAsArmour"),
        (
            "gain #% of evasion rating as extra armour",
            "EvasionGainAsArmour",
        ),
        (
            "convert #% of maximum energy shield to maximum mana",
            "EnergyShieldConvertToMana",
        ),
        (
            "#% of maximum mana converted to energy shield",
            "ManaConvertToEnergyShield",
        ),
        (
            "#% of damage converted to fire damage",
            "DamageConvertToFire",
        ),
    ] {
        rolls.insert(pattern.into(), json!([[stat, "BASE", 1, 0, false]]));
    }
}

// Damage shifts have a source and destination, unlike ordinary damage rolls.
fn incoming_modifiers(
    rolls: &mut serde_json::Map<String, Value>,
    mods: &mut serde_json::Map<String, Value>,
) {
    for (text, key, value) in [
        (
            "rage grants spell damage instead of attack damage",
            "RageSpellDamage",
            1,
        ),
        (
            "increases and reductions to mana regeneration rate also apply to rage regeneration rate",
            "ManaRegenAppliesToRageRegen",
            1,
        ),
        ("no rage effect", "NoRageEffect", 1),
        ("no inherent loss of rage", "InherentRageLossIsPrevented", 1),
        (
            "inherent effects from having rage are doubled",
            "RageEffect",
            100,
        ),
        (
            "inherent effects from having rage are tripled",
            "RageEffect",
            200,
        ),
    ] {
        let kind = if key == "RageEffect" { "MORE" } else { "BASE" };
        mods.insert(text.into(), json!([[key, kind, value, 0, false]]));
    }
    for phrase in [
        "on melee hit",
        "on melee weapon hit",
        "on attack hit",
        "when you kill an enemy",
        "when you use a warcry",
        "when hit by an enemy",
        "on hit with axes or swords",
        "on hit with axes",
        "on hit with retaliation skills",
    ] {
        rolls.insert(
            format!("gain # rage {phrase}"),
            json!([["CanGainRage", "BASE", 1, 0, false]]),
        );
    }
    for (text, key, sign) in [
        (
            "debuffs on you expire #% faster",
            "SelfDebuffExpirationRate",
            1,
        ),
        (
            "poisons on you expire #% slower",
            "SelfPoisonDebuffExpirationRate",
            -1,
        ),
    ] {
        rolls.insert(text.into(), json!([[key, "BASE", sign, 0, false]]));
    }
    // The condition suppresses an existing Blind. The immunity also
    // contributes to the avoidance breakdown.
    mods.insert(
        "cannot be blinded".into(),
        json!([
            ["CannotBeBlinded", "BASE", 1, 0, false],
            ["BlindImmune", "BASE", 1, 0, false]
        ]),
    );
    for (text, key) in [
        ("cannot be stunned", "StunImmune"),
        ("cannot be poisoned", "PoisonImmune"),
        ("you are immune to bleeding", "BleedImmune"),
        ("cannot be inflicted with bleeding", "BleedImmune"),
        ("bleeding cannot be inflicted on you", "BleedImmune"),
        (
            "modifiers to ignite duration on you apply to all elemental ailments",
            "IgniteDurationAppliesToElementalAilments",
        ),
        (
            "modifiers to chance to avoid being shocked apply to all elemental ailments",
            "ShockAvoidAppliesToElementalAilments",
        ),
    ] {
        mods.insert(text.into(), json!([[key, "BASE", 1, 0, false]]));
    }
    for (ailment, verb) in [
        ("Chill", "chilled"),
        ("Shock", "shocked"),
        ("Freeze", "frozen"),
        ("Ignite", "ignited"),
    ] {
        let stat = format!("{ailment}Immune");
        for text in [
            format!("cannot be {verb}"),
            format!("immune to {ailment}").to_lowercase(),
            format!("immunity to {ailment}").to_lowercase(),
        ] {
            mods.insert(text, json!([[stat, "BASE", 1, 0, false]]));
        }
    }
    for (word, sign) in [("slower", -1), ("faster", 1)] {
        rolls.insert(
            format!("inherent loss of rage is #% {word}"),
            json!([["InherentRageLoss", "INC", sign, 0, false]]),
        );
    }
    let kinds = ["Physical", "Fire", "Cold", "Lightning", "Chaos"];
    for (text, key) in [
        (
            "maximum amount of guard is based on maximum energy shield instead",
            "GuardMaximumBasedOnEnergyShield",
        ),
        ("you have no spirit", "NoSpirit"),
    ] {
        mods.insert(text.into(), json!([[key, "BASE", 1, 0, false]]));
    }
    // ModParser also accepts this transfer in the custom modifier box.
    mods.insert(
        "life recovery from flasks applies to energy shield instead".into(),
        json!([
            ["LifeFlaskAppliesToEnergyShield", "BASE", 1, 0, true],
            ["LifeFlaskDoesNotApply", "BASE", 1, 0, true]
        ]),
    );
    mods.insert(
        "warcries empower an additional attack".into(),
        json!([["ExtraEmpoweredAttacks", "BASE", 1, 0, false]]),
    );
    mods.insert(
        "warcries have infinite power".into(),
        json!([["WarcryInfinitePower", "BASE", 1, 0, false]]),
    );
    rolls.insert(
        "#% increased total power counted by warcries".into(),
        json!([["WarcryPower", "INC", 1, 0, false]]),
    );
    let base = |key: String, amount: f64| json!([key, "BASE", amount, 0, false]);
    for (text, key) in [
        (
            "recoup effects instead occur over 4 seconds",
            "4SecondRecoup",
        ),
        (
            "life recoup effects instead occur over 4 seconds",
            "4SecondLifeRecoup",
        ),
        (
            "damage taken recouped as life is also recouped as energy shield",
            "AddLifeRecoupToEnergyShieldRecoup",
        ),
        (
            "damage taken recouped as mana is also recouped as energy shield",
            "AddManaRecoupToEnergyShieldRecoup",
        ),
    ] {
        mods.insert(text.into(), json!([base(key.into(), 1.)]));
    }
    mods.insert(
        "enemy critical hit chance against you is unlucky".into(),
        json!([base("EnemyUnluckyCrit".into(), 1.)]),
    );
    for text in ["elusive", "gain elusive on critical hit"] {
        mods.insert(text.into(), json!([base("CanBeElusive".into(), 1.)]));
    }
    for on in ["kill", "critical hit"] {
        rolls.insert(
            format!("#% chance to gain elusive on {on}"),
            json!([base("CanBeElusive".into(), 1.)]),
        );
    }
    rolls.insert(
        "elusive is removed from you at #% effect".into(),
        json!([["ElusiveEffectMinThreshold", "OVERRIDE", 1, 0, true]]),
    );
    mods.insert(
        "you take no extra damage from critical hits while elusive".into(),
        json!([base("ElusiveCritProtection".into(), 1.)]),
    );
    mods.insert(
        "take no extra damage from critical hits".into(),
        json!([base("ReduceCritExtraDamage".into(), 100.)]),
    );
    for (word, sign) in [("increased", 1), ("reduced", -1)] {
        rolls.insert(
            format!("hits have #% {word} critical hit chance against you"),
            json!([["EnemyCritChance", "INC", sign, 0, false]]),
        );
        rolls.insert(
            format!("hits against you have #% {word} critical damage bonus"),
            json!([["EnemyCritMultiplier", "INC", sign, 0, true]]),
        );
        rolls.insert(
            format!("you take #% {word} extra damage from critical hits"),
            json!([base("ReduceCritExtraDamage".into(), -f64::from(sign))]),
        );
    }
    for from in kinds.into_iter().chain(["Elemental"]) {
        let name = from.to_ascii_lowercase();
        let key = format!("ArmourAppliesTo{from}DamageTaken");
        for end in ["", " taken from hits"] {
            let phrase = format!("armour also applies to {name} damage{end}");
            rolls.insert(format!("#% of {phrase}"), json!([base(key.clone(), 1.)]));
            mods.insert(phrase, json!([base(key.clone(), 100.)]));
        }
        for to in kinds {
            if from == to {
                continue;
            }
            for (suffix, tag) in [("", ""), (" from hits", "FromHits")] {
                let text = format!(
                    "#% of {name} damage{suffix} taken as {}",
                    to.to_ascii_lowercase()
                );
                let effect = json!([base(format!("{from}Damage{tag}TakenAs{to}"), 1.)]);
                rolls.insert(format!("{text} damage"), effect.clone());
                if suffix.is_empty()
                    && matches!(
                        (from, to),
                        ("Physical" | "Cold", "Fire") | ("Fire" | "Cold", "Lightning")
                    )
                {
                    rolls.insert(text, effect);
                }
            }
        }
    }
    let elements = ["Fire", "Cold", "Lightning"];
    let mut armour = elements
        .map(|k| base(format!("ArmourAppliesTo{k}DamageTaken"), 100.))
        .to_vec();
    armour.push(base("ArmourDoesNotApplyToPhysicalDamageTaken".into(), 1.));
    mods.insert("armour applies to fire, cold and lightning damage taken from hits instead of physical damage".into(),json!(armour));
    rolls.insert(
        "#% of armour applies to fire, cold and lightning damage taken from hits".into(),
        json!(elements.map(|k| base(format!("ArmourAppliesTo{k}DamageTaken"), 1.))),
    );
    rolls.insert(
        "#% of physical damage from hits taken as damage of a random element".into(),
        json!(elements.map(|k| base(format!("PhysicalDamageFromHitsTakenAs{k}"), 1. / 3.))),
    );
}

// Numeric special forms from ModParser. Keep weapon-local "Leeches"
// distinct from "Leech", which can also apply to spells.
fn recovery_modifiers(
    rolls: &mut serde_json::Map<String, Value>,
    mods: &mut serde_json::Map<String, Value>,
    flags: &Table,
) -> mlua::Result<()> {
    let attack = flags.get::<u32>("Attack")?;
    let spell = flags.get::<u32>("Spell")?;
    let hit = flags.get::<u32>("Hit")?;
    let pools = [
        ("life", "Life"),
        ("mana", "Mana"),
        ("energy shield", "EnergyShield"),
    ];
    let effect = |name: String, value: f64, mask: u32| json!([name, "BASE", value, mask, false]);
    for kind in ["Physical", "Fire", "Cold", "Lightning", "Chaos"] {
        for phrase in ["damage taken per second", "damage per second"] {
            rolls.insert(
                format!("# {} {phrase}", kind.to_lowercase()),
                json!([effect(format!("{kind}Degen"), 1., 0)]),
            );
        }
    }
    for (word, res) in pools
        .into_iter()
        .chain([("runic ward", "Ward"), ("rage", "Rage")])
    {
        for (verb, stat) in [("regenerate", "Regen"), ("lose", "Degen")] {
            rolls.insert(
                format!("{verb} # {word} per second"),
                json!([effect(format!("{res}{stat}"), 1., 0)]),
            );
            for maximum in ["", "maximum "] {
                rolls.insert(
                    format!("{verb} #% of {maximum}{word} per second"),
                    json!([effect(format!("{res}{stat}Percent"), 1., 0)]),
                );
            }
        }
    }
    for (phrase, stats) in [
        (
            "life regeneration is applied to energy shield instead",
            &["ZealotsOath"][..],
        ),
        (
            "excess life recovery from regeneration is applied to energy shield",
            &["ZealotsOathAtFullLife"],
        ),
        (
            "mana recovery from regeneration is also applied to runic ward",
            &["ManaRegenerationRecoversWard"],
        ),
        (
            "increases and reductions to maximum energy shield instead apply to ward",
            &["EnergyShieldToWard"],
        ),
        ("life recharges", &["EnergyShieldRechargeAppliesToLife"]),
        (
            "life recharges instead of energy shield",
            &[
                "EnergyShieldRechargeAppliesToLife",
                "NoEnergyShieldRecharge",
            ],
        ),
        ("life regeneration has no effect", &["NoLifeRegen"]),
        (
            "life recovery from regeneration is not applied",
            &["UnaffectedByLifeRegen"],
        ),
        (
            "mana recovery from regeneration is not applied",
            &["UnaffectedByManaRegen"],
        ),
        (
            "cannot leech or regenerate mana",
            &["NoManaRegen", "CannotLeechMana"],
        ),
        (
            "cannot recover life other than from leech",
            &["CannotRecoverLifeOutsideLeech", "NoLifeRegen"],
        ),
        ("cannot recharge energy shield", &["NoEnergyShieldRecharge"]),
        (
            "you cannot recharge energy shield",
            &["NoEnergyShieldRecharge"],
        ),
        (
            "energy shield does not recharge",
            &["NoEnergyShieldRecharge"],
        ),
        (
            "you cannot regenerate energy shield",
            &["NoEnergyShieldRegen"],
        ),
        (
            "cannot recharge or regenerate energy shield",
            &["NoEnergyShieldRecharge", "NoEnergyShieldRegen"],
        ),
    ] {
        mods.insert(
            phrase.into(),
            Value::Array(stats.iter().map(|s| effect(s.to_string(), 1., 0)).collect()),
        );
    }
    for (resource, res) in pools {
        for kind in [
            "Physical",
            "Fire",
            "Cold",
            "Lightning",
            "Chaos",
            "Elemental",
        ] {
            let word = kind.to_ascii_lowercase();
            let key = format!("{kind}Damage{res}Leech");
            for (prefix, scope, mask) in [
                ("leech", "", 0),
                ("leeches", "", attack),
                ("leech", "attack ", attack),
                ("leeches", "attack ", attack),
            ] {
                rolls.insert(
                    format!("{prefix} #% of {word} {scope}damage as {resource}"),
                    json!([effect(key.clone(), 1., mask)]),
                );
            }
            for (scope, mask) in [("", 0), ("attack ", attack)] {
                rolls.insert(
                    format!("#% of {word} {scope}damage leeched as {resource}"),
                    json!([effect(key.clone(), 1., mask)]),
                );
            }
        }
        for (suffix, mask) in [
            ("", 0),
            (" with attacks", attack),
            (" with attack skills", attack),
            (" with spells", spell),
        ] {
            for phrase in [
                "per enemy hit",
                "gained for each enemy hit",
                "for each enemy hit",
            ] {
                for prefix in ["gain ", "+", ""] {
                    rolls.insert(
                        format!("{prefix}# {resource} {phrase}{suffix}"),
                        json!([effect(format!("{res}OnHit"), 1., hit | mask)]),
                    );
                }
            }
        }
        for phrase in ["per enemy killed", "on kill"] {
            for prefix in ["gain ", "+", ""] {
                rolls.insert(
                    format!("{prefix}# {resource} {phrase}"),
                    json!([effect(format!("{res}OnKill"), 1., 0)]),
                );
            }
        }
        for (suffix, kind, sign) in [
            ("faster", "INC", 1),
            ("slower", "INC", -1),
            ("more quickly", "MORE", 1),
            ("less quickly", "MORE", -1),
        ] {
            rolls.insert(
                format!("leech {resource} #% {suffix}"),
                json!([[format!("{res}LeechRate"), kind, sign, 0, false]]),
            );
        }
        for (phrase, stat) in [
            ("cannot gain", format!("CannotGain{res}")),
            ("cannot leech", format!("CannotLeech{res}")),
        ] {
            if phrase == "cannot leech" && res == "EnergyShield" {
                continue;
            }
            mods.insert(format!("{phrase} {resource}"), json!([effect(stat, 1., 0)]));
        }
        if res != "EnergyShield" {
            mods.insert(
                format!("{resource} leech is instant"),
                json!([effect(format!("Instant{res}Leech"), 100., 0)]),
            );
        }
    }
    for kind in ["Elemental", "Fire", "Cold", "Lightning", "Chaos"] {
        for resource in ["", "life ", "mana ", "energy shield "] {
            for (suffix, replace) in [("instead of", true), ("as well as", false)] {
                let mut values = Vec::new();
                for (word, res) in pools {
                    if !resource.is_empty() && resource.trim() != word {
                        continue;
                    }
                    values.push(effect(format!("{res}LeechBasedOn{kind}Damage"), 1., 0));
                    if replace {
                        values.push(effect(format!("No{res}LeechFromPhysicalDamage"), 1., 0));
                    }
                }
                for your in ["", "your "] {
                    let kind = kind.to_ascii_lowercase();
                    mods.insert(format!("{resource}leech recovers based on {your}{kind} damage {suffix} physical damage"),json!(values));
                }
            }
        }
    }
    for (phrase, stat) in [
        (
            "life leech effects recover energy shield instead while on full life",
            "ImmortalAmbition",
        ),
        (
            "life leech is converted to energy shield leech",
            "GhostReaver",
        ),
        (
            "mana leech effects also recover energy shield",
            "ManaLeechRecoversEnergyShield",
        ),
        (
            "life recovery from non-instant leech is not applied",
            "UnaffectedByNonInstantLifeLeech",
        ),
        (
            "cannot leech life from critical hits",
            "CannotLeechLifeFromCrit",
        ),
    ] {
        mods.insert(phrase.into(), json!([effect(stat.into(), 1., 0)]));
    }
    rolls.insert(
        "leech #% faster".into(),
        json!(pools.map(|(_, res)| json!([format!("{res}LeechRate"), "INC", 1, 0, false]))),
    );
    Ok(())
}
