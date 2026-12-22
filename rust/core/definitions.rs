// Host-only extraction of declarative gear and gem data.
use mlua::{IntoLua, Lua, Table};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs};

fn file(lua: &Lua, name: &str) -> mlua::Result<mlua::Function> {
    let path = format!("../../src/Data/{name}.lua");
    println!("cargo:rerun-if-changed={path}");
    lua.load(fs::read(&path)?).set_name(path).eval()
}

// ItemTools.applyRange resolves rolls in internal units before rounding
// to display precision. Keep the scalability flag for multi-value lines.
pub fn roll_units(lua: &Lua) -> mlua::Result<Value> {
    let path = "../../src/Data/ModScalability.lua";
    println!("cargo:rerun-if-changed={path}");
    let rows: Table = lua.load(fs::read(path)?).set_name(path).eval()?;
    let mut precision = BTreeMap::new();
    for pair in rows.pairs::<String, Table>() {
        let (key, values) = pair?;
        let mut units = Vec::new();
        for value in values.sequence_values::<Table>() {
            let mut unit = (1, 1);
            let value = value?;
            if let Some(formats) = value.get::<Option<Table>>("formats")? {
                for format in formats.sequence_values::<String>() {
                    let format = format?;
                    let input = match format.as_str() {
                        "divide_by_two_0dp" => 2,
                        "divide_by_three" => 3,
                        "divide_by_four" => 4,
                        "divide_by_five" => 5,
                        "divide_by_six" => 6,
                        "divide_by_twelve" => 12,
                        "divide_by_fifteen_0dp" => 15,
                        "divide_by_twenty" => 20,
                        "locations_to_metres"
                        | "deciseconds_to_seconds"
                        | "divide_by_twenty_then_double_0dp" => 10,
                        "divide_by_one_thousand" => 1000,
                        "divide_by_ten_thousand_1dp" => 10000,
                        s if s.starts_with("divide_by_ten_") => 10,
                        s if s.starts_with("divide_by_one_hundred") => 100,
                        s if s.starts_with("per_minute_to_per_second") => 60,
                        s if s.starts_with("milliseconds_to_seconds") => 1000,
                        _ => continue,
                    };
                    let display = if format.contains("_0dp") {
                        1
                    } else if format.contains("_1dp") {
                        10
                    } else if format.contains("_2dp") {
                        100
                    } else if input < 10 {
                        1
                    } else if input < 100 {
                        10
                    } else {
                        100
                    };
                    unit = (input, display);
                }
            }
            units.push((unit.0, unit.1, value.get::<bool>("isScalable")?));
        }
        if units.len() > 1 || units.iter().any(|&u| u != (1, 1, true)) {
            precision.insert(key, units);
        }
    }
    Ok(json!(precision))
}

// Read the declarative legacy table without executing CalcPerform.
pub fn legacies(lua: &Lua) -> mlua::Result<Value> {
    let path = "../../src/Modules/CalcPerform.lua";
    println!("cargo:rerun-if-changed={path}");
    let source = fs::read_to_string(path)?;
    let (_, body) = source
        .split_once("local legacies = {")
        .expect("Mageblood legacies");
    let (body, _) = body.split_once("\n}").expect("legacy table end");
    let table: Table = lua.load(format!("return {{{body}\n}}")).eval()?;
    let mut result = BTreeMap::new();
    for pair in table.pairs::<String, Table>() {
        let (key, def) = pair?;
        let name = key.strip_prefix("LegacyOf").expect("legacy name");
        let mut effects = Vec::new();
        for row in def.get::<Table>("effects")?.sequence_values::<Table>() {
            let row = row?;
            let kind = row.get::<String>("type")?;
            assert!(matches!(kind.as_str(), "INC" | "BASE" | "MORE"));
            effects.push(json!([
                row.get::<String>("stat")?,
                kind,
                row.get::<f64>("value")?,
                0,
                true
            ]));
        }
        result.insert(format!("legacy of {}", name.to_ascii_lowercase()), effects);
    }
    assert!(!result.is_empty());
    Ok(json!(result))
}

pub fn catalysts(lua: &Lua) -> mlua::Result<BTreeMap<String, Vec<String>>> {
    let path = "../../src/Classes/Item.lua";
    println!("cargo:rerun-if-changed={path}");
    let source = fs::read_to_string(path)?;
    let (_, body) = source
        .split_once("local catalystList = ")
        .expect("catalyst names");
    let (body, _) = body
        .split_once("local function getCatalystScalar")
        .expect("catalyst tags");
    let (names, descriptors, tags): (Vec<String>, Vec<String>, Vec<Vec<String>>) = lua
        .load(format!(
            "local catalystList = {body} return catalystList, catalystDescriptorList, catalystTags"
        ))
        .eval()?;
    assert_eq!(names.len(), tags.len());
    assert_eq!(descriptors.len(), tags.len());
    let mut catalysts = BTreeMap::new();
    for ((name, descriptor), tags) in names.into_iter().zip(descriptors).zip(tags) {
        catalysts.insert(name, tags.clone());
        catalysts.insert(descriptor, tags);
    }
    Ok(catalysts)
}

// Stat order also identifies which lines stack in Item:UpdateRunes.
pub fn augments(runes: Table) -> mlua::Result<Value> {
    let mut result = BTreeMap::new();
    for pair in runes.pairs::<String, Table>() {
        let (name, slots) = pair?;
        let mut entries = BTreeMap::new();
        for pair in slots.pairs::<String, Table>() {
            let (slot, entry) = pair?;
            let mut stats = Vec::new();
            for (bonded, table) in [
                (false, Some(entry.clone())),
                (true, entry.get::<Option<Table>>("bonded")?),
            ] {
                if let Some(table) = table {
                    let order = table
                        .get::<Option<Vec<u32>>>("statOrder")?
                        .unwrap_or_default();
                    for (i, line) in table.sequence_values::<String>().enumerate() {
                        stats.push((order.get(i).copied().unwrap_or_default(), bonded, line?));
                    }
                }
            }
            entries.insert(slot, (entry.get::<String>("type")?, stats));
        }
        result.insert(name, entries);
    }
    Ok(json!(result))
}

// Use the same catalogue as Data.lua, including obsolete base names on imports.
pub fn item_bases(lua: &Lua, renames: Table) -> mlua::Result<Value> {
    let path = "../../src/Modules/Data.lua";
    println!("cargo:rerun-if-changed={path}");
    let data = fs::read_to_string(path)?;
    let (_, types) = data.split_once("local itemTypes = {").expect("item types");
    let (body, _) = types.split_once("\n}").expect("end of item types");
    let bases = lua.create_table()?;
    for name in lua
        .load(format!("return {{{body}\n}}"))
        .eval::<Vec<String>>()?
    {
        file(lua, &format!("Bases/{name}"))?.call::<()>(bases.clone())?;
    }
    let mut names = BTreeMap::new();
    for pair in bases.pairs::<String, Table>() {
        let (_, base) = pair?;
        let name = base.get::<String>("name")?;
        let tags = base.get::<Table>("tags")?;
        let augment_group = if base.contains_key("weapon")? {
            "weapon"
        } else if base.contains_key("armour")? {
            "armour"
        } else if tags.get::<bool>("wand")?
            || tags.get::<bool>("staff")?
            || tags.get::<bool>("sceptre")?
        {
            "caster"
        } else {
            ""
        };
        let req = base.get::<Option<Table>>("req")?;
        let attributes = ["str", "dex", "int"].map(|k| {
            req.as_ref()
                .and_then(|r| r.get::<Option<i32>>(k).expect("attribute requirement"))
                .unwrap_or_default()
        });
        names.insert(
            name.clone(),
            (
                name,
                base.get::<String>("type")?,
                base.get::<Option<String>>("subType")?.unwrap_or_default(),
                augment_group,
                base.get::<bool>("grantedSkillsHaveNoReservation")?,
                base.get::<Option<u32>>("quality")?,
                attributes,
                if let Some(t) = base.get::<Option<Table>>("flask")?.or(base.get::<Option<Table>>("charm")?) {
                    Some(json!({
                        "duration":t.get::<f64>("duration")?,
                        "charges":t.get::<f64>("chargesMax")?,
                        "used":t.get::<f64>("chargesUsed")?,
                        "trigger":base.get::<Option<String>>("implicit")?.filter(|s| s.starts_with("Used when ")) ,
                        "amount":t.get::<Option<f64>>("life")?.or(t.get::<Option<f64>>("mana")?).unwrap_or_default(),
                        "buff":t.get::<Option<Vec<String>>>("buff")?.unwrap_or_default(),
                    }))
                } else {None},
            ),
        );
    }
    for pair in renames.pairs::<String, String>() {
        let (old, new) = pair?;
        if let Some(base) = names.get(&new) {
            names.insert(old, base.clone());
        }
    }
    Ok(json!(names))
}

fn gear_base(id: &str, base: &Table, data: Value) -> mlua::Result<Value> {
    let req = base.get::<Table>("req")?;
    Ok(
        json!({"data":data,"id":id,"hidden":base.get::<bool>("hidden")?,
        "level":req.get::<Option<i32>>("level")?.unwrap_or(1),
        "attributes":(["str","dex","int"].map(|key|req.get::<Option<i32>>(key).expect("attribute requirement").unwrap_or_default())),
        "implicits":base.get::<Option<String>>("implicit")?.unwrap_or_default()}),
    )
}
fn sorted_bases(mut bases: BTreeMap<String, Vec<Value>>) -> Value {
    for choices in bases.values_mut() {
        choices.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    }
    json!(bases)
}
pub fn armour(lua: &Lua) -> mlua::Result<Value> {
    let bases = lua.create_table()?;
    for name in ["helmet", "body", "boots", "gloves", "shield", "focus"] {
        file(lua, &format!("Bases/{name}"))?.call::<()>(bases.clone())?;
    }
    let mut result = BTreeMap::<String, Vec<Value>>::new();
    for pair in bases.pairs::<String, Table>() {
        let (id, base) = pair?;
        if let Some(a) = base.get::<Option<Table>>("armour")? {
            let values = ["Armour", "Evasion", "EnergyShield", "Ward"]
                .map(|k| a.get::<Option<i32>>(k).expect("armour base").unwrap_or(0));
            result.entry(base.get::<String>("name")?).or_default().push(gear_base(&id,&base,json!({
                    "values":values,
                    "grant":base.get::<Option<String>>("implicit")?.as_deref().and_then(|v|v.lines().next()?.strip_prefix("Grants Skill: ")),
                    "block":a.get::<Option<f64>>("BlockChance")?.unwrap_or_default(),
                    "penalty":a.get::<Option<f64>>("MovementPenalty")?.unwrap_or_default()
                }))?);
        }
    }
    Ok(sorted_bases(result))
}

// The default stat set can prohibit one ailment or change its magnitude.
// Never apply modifiers from an alternate hit or from the loading action.
fn show_average(set: &Table) -> mlua::Result<bool> {
    if let Some(base) = set.get::<Option<Table>>("baseMods")? {
        for item in base.pairs::<u32, mlua::Value>() {
            if matches!(item?.1, mlua::Value::Boolean(true)) {
                return Ok(true);
            }
        }
    }
    let overrides = set.get::<Option<Table>>("statMap")?;
    for key in set.get::<Table>("stats")?.sequence_values::<String>() {
        let key = key?;
        if matches!(
            key.as_str(),
            "base_skill_show_average_damage_instead_of_dps" | "skill_requires_X_ultimate_charge"
        ) {
            if let Some(map) = &overrides
                && map.contains_key(key.as_str())?
            {
                continue;
            }
            return Ok(true);
        }
    }
    Ok(false)
}

fn ailment_mods(set: &Table) -> mlua::Result<Vec<Value>> {
    let mut mods = vec![];
    if let Some(base) = set.get::<Option<Table>>("baseMods")? {
        for entry in base.pairs::<u32, mlua::Value>() {
            if let mlua::Value::String(s) = entry?.1
                && let Some(value) = s.to_str()?.strip_prefix("EnemyIgniteChance=")
            {
                mods.push(json!([
                    "EnemyIgniteChance",
                    "BASE",
                    value.parse::<f64>().expect("numeric ignite chance"),
                    0,
                    false
                ]));
            }
        }
    }
    if let Some(constants) = set.get::<Option<Table>>("constantStats")? {
        let poison_uses_duration = set
            .get::<Vec<String>>("stats")?
            .iter()
            .any(|key| key == "poison_duration_is_skill_duration");
        // CalcTools adds repeated entries for a stat before applying its modifier.
        let mut totals = BTreeMap::<String, f64>::new();
        for row in constants.sequence_values::<Table>() {
            let row = row?;
            *totals.entry(row.get::<String>(1)?).or_default() +=
                row.get::<Option<f64>>(2)?.unwrap_or(0.);
        }
        for (key, value) in totals {
            let stat = match key.as_str() {
                "armour_break_physical_damage_%_dealt_as_armour_break"
                | "armour_break_fire_damage_%_dealt_as_armour_break" => {
                    mods.push(json!(["CanArmourBreak", "BASE", value, 0, false]));
                    continue;
                }
                "base_skill_effect_duration" if poison_uses_duration => {
                    mods.push(json!([
                        "PoisonSkillDuration",
                        "BASE",
                        value / 1000.,
                        0,
                        false
                    ]));
                    continue;
                }
                "shock_effect_+%" | "shock_duration_+%" | "freeze_duration_+%" => {
                    let name = match key.as_str() {
                        "shock_effect_+%" => "EnemyShockMagnitude",
                        "shock_duration_+%" => "EnemyShockDuration",
                        _ => "EnemyFreezeDuration",
                    };
                    mods.push(json!([name, "INC", value, 0, false]));
                    continue;
                }
                "base_chance_to_poison_on_hit_%" => {
                    mods.push(json!(["PoisonChance", "BASE", value, 0, false]));
                    continue;
                }
                "base_chance_to_inflict_bleeding_%" => {
                    mods.push(json!(["BleedChance", "BASE", value, 0, false]));
                    continue;
                }
                "active_skill_projectile_speed_+%_final" => "ProjectileSpeed",
                "active_skill_poison_effect_+%_final" => "PoisonMagnitude",
                "active_skill_bleeding_effect_+%_final" => "BleedMagnitude",
                "active_skill_ignite_chance_+%_final" => "EnemyIgniteChance",
                "active_skill_shock_chance_+%_final"
                | "thunderstorm_wet_debuff_shock_chance_on_+%_final" => "EnemyShockChance",
                "active_skill_ignite_duration_+%_final" => "EnemyIgniteDuration",
                "active_skill_ignite_damage_+%_final" | "active_skill_ignite_effect_+%_final" => {
                    "IgniteMagnitude"
                }
                _ => continue,
            };
            mods.push(json!([stat, "MORE", value, 0, false]));
        }
    }
    for stat in set.get::<Table>("stats")?.sequence_values::<String>() {
        let stat = stat?;
        let prevent_both = matches!(
            stat.as_str(),
            "cannot_inflict_elemental_ailments"
                | "cannot_inflict_status_ailments"
                | "active_skill_never_freeze_shock_ignite"
        );
        let buildup = match stat.as_str() {
            "cannot_pin" => Some("CannotPin"),
            "cannot_electrocute" => Some("CannotElectrocute"),
            "cannot_stun" => Some("CannotHeavyStun"),
            "global_cannot_crit" => Some("NeverCrit"),
            "base_lightning_damage_can_electrocute" => Some("LightningCanElectrocute"),
            "base_all_damage_can_pin" => Some("CanPin"),
            "physical_damage_can_freeze" => Some("PhysicalCanFreeze"),
            "never_freeze" | "never_freeze_or_chill" => Some("CannotFreeze"),
            _ if prevent_both => Some("CannotFreeze"),
            _ => None,
        };
        if let Some(key) = buildup {
            mods.push(json!([key, "BASE", 1, 0, false]));
        }
        if matches!(
            stat.as_str(),
            "display_fake_attack_hit_poison" | "global_poison_on_hit"
        ) {
            mods.push(json!(["PoisonChance", "BASE", 100, 0, false]));
        }
        if matches!(
            stat.as_str(),
            "display_fake_attack_hit_ignite" | "always_ignite"
        ) {
            mods.push(json!(["EnemyIgniteChance", "BASE", 100, 0, false]));
        }
        if matches!(
            stat.as_str(),
            "attacks_inflict_bleeding_on_hit" | "global_bleed_on_hit"
        ) {
            mods.push(json!(["BleedChance", "BASE", 100, 0, false]));
        }
        if stat == "skill_triggered_manually_by_other_skill" {
            mods.push(json!(["SkillEmpowered", "BASE", 1, 0, false]));
        }
        if stat == "cannot_poison" {
            mods.push(json!(["CannotPoison", "BASE", 1, 0, false]));
        }
        if stat == "cannot_cause_bleeding" {
            mods.push(json!(["CannotBleed", "BASE", 1, 0, false]));
        }
        if prevent_both || stat == "never_shock" {
            mods.push(json!(["CannotShock", "BASE", 1, 0, false]));
        }
        if prevent_both || stat == "never_ignite" {
            mods.push(json!(["CannotIgnite", "BASE", 1, 0, false]));
        }
    }
    Ok(mods)
}

// CalcActiveSkill enables chaining on projectile parts and on selected
// non-projectile beams. Stat sets can have very different travel rules.
fn trajectory(skill: &Table, set: &Table, types: &Table) -> mlua::Result<Option<Value>> {
    let flags = set.get::<Table>("baseFlags")?;
    let projectile = flags.get::<bool>("projectile")?;
    if !projectile && !flags.get::<bool>("chaining")? {
        return Ok(None);
    }
    let keys = set.get::<Vec<String>>("stats")?;
    let has = |key: &str| keys.iter().any(|k| k == key);
    let mut values = std::collections::BTreeMap::<String, f64>::new();
    if let Some(rows) = set.get::<Option<Table>>("constantStats")? {
        for row in rows.sequence_values::<Table>() {
            let row = row?;
            *values.entry(row.get::<String>(1)?).or_default() += row.get::<f64>(2)?;
        }
    }
    let mut quality = std::collections::BTreeMap::<String, f64>::new();
    if let Some(rows) = skill.get::<Option<Table>>("qualityStats")? {
        for row in rows.sequence_values::<Table>() {
            let row = row?;
            quality.insert(row.get::<String>(1)?, row.get::<f64>(2)?);
        }
    }
    let mut stats = vec![];
    for (key, stat, offset) in [
        ("base_number_of_projectiles", "ProjectileCount", -1.),
        ("number_of_additional_projectiles", "ProjectileCount", 0.),
        ("number_of_chains", "ChainCountMax", 0.),
        ("additional_beam_only_chains", "BeamChainCountMax", 0.),
        ("number_of_additional_forks_base", "ForkCountMax", 0.),
        ("projectile_number_to_split", "SplitCount", 0.),
        (
            "lightning_spear_additional_number_to_split_when_charged",
            "SplitsWithFrenzy",
            0.,
        ),
        (
            "projectile_base_number_of_targets_to_pierce",
            "PierceCount",
            0.,
        ),
        (
            "projectile_chance_to_chain_1_extra_time_from_terrain_%",
            "TerrainChainChance",
            0.,
        ),
        (
            "spell_skills_fire_2_additional_projectiles_final_chance_%",
            "TwoAdditionalProjectilesChance",
            0.,
        ),
        (
            "spiral_volley_X_chains_per_frenzy_charge_consumed",
            "ChainsPerFrenzy",
            0.,
        ),
        (
            "lightning_strike_base_number_of_projectiles_per_power_charge",
            "ProjectilesPerPower",
            0.,
        ),
        (
            "rain_of_arrows_projectile_count_multiplier_per_frenzy_charge",
            "ProjectilesWithFrenzy",
            0.,
        ),
    ] {
        if has(key) || values.contains_key(key) || quality.contains_key(key) {
            // Both parts list the constant, only the spear maps it to splits.
            if stat == "SplitsWithFrenzy" {
                let Some(map) = set.get::<Option<Table>>("statMap")? else {
                    continue;
                };
                if !map.contains_key(key)? {
                    continue;
                }
            }
            let levels = if has(key) {
                stat_column(set, key)?
            } else {
                vec![]
            };
            stats.push(json!([
                stat,
                values.get(key).copied().unwrap_or_default(),
                offset,
                quality.get(key).copied().unwrap_or_default(),
                levels
            ]));
        }
    }
    let split = has("modifiers_to_number_of_projectiles_instead_apply_to_splitting");
    let chain = has("modifiers_to_number_of_projectiles_instead_apply_to_chaining");
    let beam = has("active_skill_beam_splits_instead_of_chaining");
    Ok(Some(json!({
        "projectile":projectile, "stats":stats,
        "no_chain":has("base_projectiles_cannot_chain") || beam,
        "no_pierce":has("cannot_pierce"),"always_pierce":has("always_pierce"),
        "no_fork":has("projectiles_cannot_fork"),
        "no_split":has("projectile_behaviour_only_explode") || has("projectiles_cannot_split") || skill.get::<Table>("skillTypes")?.get::<bool>(types.get::<u32>("ProjectileNumber")?)?,
        "fixed":split || chain || has("number_of_projectiles_cannot_be_modified") || has("modifiers_to_projectile_count_do_not_apply") || has("base_modifiers_to_projectile_count_do_not_apply"),
        "extra_splits":split,"extra_chains":chain,"chain_splits":beam
    })))
}

fn area(skill: &Table, set: &Table) -> mlua::Result<Option<Value>> {
    const RADII: [&str; 3] = [
        "active_skill_base_area_of_effect_radius",
        "active_skill_base_secondary_area_of_effect_radius",
        "active_skill_base_tertiary_area_of_effect_radius",
    ];
    let mut fixed = [None; 3];
    // Alchemist's Boon sets its aura radius directly in baseMods.
    // A statMap assignment with a nil value instead redirects a stat below.
    if let Some(base) = set.get::<Option<Table>>("baseMods")? {
        for entry in base.pairs::<u32, mlua::Value>() {
            if let mlua::Value::Table(row) = entry?.1
                && let Some(radius) = row.get::<Option<f64>>("radius")?
            {
                fixed[0] = Some(radius);
            }
        }
    }
    let mut per_stage = 0.;
    let mut poison_more = 0.;
    let mut power_more = 0.;
    let mut power_extra = 0.;
    let overrides = set.get::<Option<Table>>("statMap")?;
    let area_flag = set.get::<Table>("baseFlags")?.get::<bool>("area")?;
    let mut quality = [0.; 5];
    let mut radius_more = 0.;
    if let Some(stats) = set.get::<Option<Table>>("constantStats")? {
        for row in stats.sequence_values::<Table>() {
            let row = row?;
            let name = row.get::<String>(1)?;
            if let Some(i) = RADII.iter().position(|&k| k == name) {
                // A stat set may inherit one radius and add its own (Supercharged Slam).
                *fixed[i].get_or_insert(0.) += row.get::<f64>(2)?;
            }
            match name.as_str() {
                "poisonous_concoction_area_of_effect_+%_final_per_active_poison_consumed" => {
                    poison_more = row.get::<f64>(2)?
                }
                "bone_spear_power_charged_aoe_+" => power_extra = row.get::<f64>(2)?,
                "bone_spear_power_charged_aoe_+%_final_per_additional_power_charge" => {
                    power_more = row.get::<f64>(2)?
                }
                _ => (),
            }
            if name == "aftershock_radius_+_per_previous_aftershock" {
                per_stage = row.get::<f64>(2)?;
            }
            if name == "active_skill_area_of_effect_radius_+%_final" {
                radius_more = row.get::<f64>(2)?;
            }
        }
    }
    if let Some(rows) = skill.get::<Option<Table>>("qualityStats")? {
        for row in rows.sequence_values::<Table>() {
            let row = row?;
            let name = row.get::<String>(1)?;
            if let Some(i) = RADII
                .iter()
                .copied()
                .chain([
                    "base_skill_area_of_effect_+%",
                    "active_skill_area_of_effect_+%_final",
                ])
                .position(|k| k == name)
            {
                quality[i] = row.get::<f64>(2)?;
            }
        }
    }
    let stats = set.get::<Vec<String>>("stats")?;
    let mut levels = [vec![], vec![], vec![]];
    for (i, key) in RADII.iter().enumerate() {
        if stats.iter().any(|k| k == key) {
            levels[i] = stat_column(set, key)?;
        }
    }
    // Local skill() assignments replace the destination. Quality on the
    // original radius cannot add to a different stat used by this part.
    let mut competing = None;
    if let Some(map) = overrides {
        for (i, key) in RADII.iter().enumerate() {
            if let Some(mapping) = map.get::<Option<Table>>(*key)? {
                let primary = mapping.get::<Option<String>>(1)?.as_deref() == Some("radius");
                if primary && i == 0 {
                    continue;
                }
                let source = (
                    fixed[i].take(),
                    std::mem::take(&mut levels[i]),
                    std::mem::take(&mut quality[i]),
                );
                if primary {
                    // CalcOffence reads the last radius assignment. The original
                    // stat can include a base, a level column and a quality bonus.
                    competing = Some((fixed[0], std::mem::take(&mut levels[0]), quality[0]));
                    (fixed[0], levels[0], quality[0]) = source;
                }
            }
        }
    }
    if fixed[0].is_none() && levels[0].is_empty() && quality[0] == 0. && !area_flag {
        // Advanced Thaumaturgy can create a radius even on the base part.
        let mut grants_radius = false;
        if let Some(rows) = skill.get::<Option<Table>>("altQualityStats")? {
            for row in rows.sequence_values::<Table>() {
                grants_radius |= row?.get::<String>(1)? == RADII[0];
            }
        }
        if !grants_radius {
            return Ok(None);
        }
    }
    Ok(Some(
        json!({"fixed":fixed,"levels":levels,"quality":quality,"radius_more":radius_more,"area_flag":area_flag,"competing":competing,"per_stage":per_stage,"poison_more":poison_more,"power_more":power_more,"power_extra":power_extra}),
    ))
}

fn durations(skill: &Table, set: &Table) -> mlua::Result<Value> {
    let mut timers = Vec::new();
    let stats = set.get::<Vec<String>>("stats")?;
    for (index, key) in [
        "base_skill_effect_duration",
        "base_secondary_skill_effect_duration",
        "base_tertiary_skill_effect_duration",
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(map) = set.get::<Option<Table>>("statMap")?
            && map.contains_key(key)?
        {
            continue;
        }
        let mut ms = 0.;
        if let Some(constants) = set.get::<Option<Table>>("constantStats")? {
            for row in constants.sequence_values::<Table>() {
                let row = row?;
                if row.get::<String>(1)? == key {
                    ms += row.get::<f64>(2)?;
                }
            }
        }
        let levels = if stats.iter().any(|s| s == key) {
            stat_column(set, key)?
        } else {
            vec![]
        };
        let mut quality = 0.;
        if let Some(rows) = skill.get::<Option<Table>>("qualityStats")? {
            for row in rows.sequence_values::<Table>() {
                let row = row?;
                if row.get::<String>(1)? == key {
                    quality += row.get::<f64>(2)?;
                }
            }
        }
        if ms != 0. || !levels.is_empty() || quality != 0. {
            timers.push(json!({"index":index,"ms":ms,"levels":levels,"quality":quality}));
        }
    }
    let pauses = stats
        .iter()
        .any(|s| s == "display_this_skill_cooldown_does_not_recover_during_buff");
    Ok(json!({"timers":timers,"pauses_cooldown":pauses}))
}

fn detonation(skill: &Table, set: &Table, types: &Table) -> mlua::Result<Option<Value>> {
    let tags = skill.get::<Table>("skillTypes")?;
    if !tags.get::<bool>(types.get::<u32>("DetonatesAfterTime")?)? {
        return Ok(None);
    }
    // The type belongs to the action. Each individual stat set can omit
    // the duration (for example, the first hit of Explosive Spear).
    let mut ms = 0.;
    if let Some(rows) = set.get::<Option<Table>>("constantStats")? {
        for row in rows.sequence_values::<Table>() {
            let row = row?;
            if row.get::<String>(1)? == "base_skill_detonation_time" {
                ms += row.get::<f64>(2)?;
            }
        }
    }
    Ok(Some(json!({"seconds":ms/1000.})))
}
fn movement(skill: &Table, set: &Table, types: &Table) -> mlua::Result<Option<Value>> {
    let kinds = skill.get::<Table>("skillTypes")?;
    if !kinds.get::<bool>(types.get::<u32>("UsableWhileMoving")?)? {
        return Ok(None);
    }
    let mut penalty = 0.;
    if let Some(constants) = set.get::<Option<Table>>("constantStats")? {
        for entry in constants.sequence_values::<Table>() {
            let row = entry?;
            if row.get::<String>(1)? == "movement_speed_+%_final_while_performing_action" {
                penalty -= row.get::<f64>(2)? / 100.;
            }
        }
    }
    Ok(Some(
        json!({"penalty":penalty,"blocking":kinds.get::<bool>(types.get::<u32>("ActiveBlock")?)?}),
    ))
}

// CalcOffence.repeatSkillTypesCheck is independent of support eligibility.
fn repeatable(skill: &Table, types: &Table) -> mlua::Result<bool> {
    let tags = skill.get::<Table>("skillTypes")?;
    for name in [
        "Instant",
        "Channel",
        "Triggered",
        "Retaliation",
        "NonRepeatable",
    ] {
        if let Some(tag) = types.get::<Option<u32>>(name)?
            && tags.get::<bool>(tag)?
        {
            return Ok(false);
        }
    }
    Ok(true)
}
fn cast_rules(skill: &Table, set: &Table, types: &Table) -> mlua::Result<Value> {
    let fake_hit = set.get::<Table>("baseFlags")?.get::<bool>("fakeHit")?
        || set
            .get::<Vec<String>>("stats")?
            .iter()
            .any(|s| s == "display_statset_no_hit_damage");
    let mut crit_bonus = 0.;
    if let Some(stats) = set.get::<Option<Table>>("constantStats")? {
        for row in stats.sequence_values::<Table>() {
            let row = row?;
            if row.get::<String>(1)? == "base_critical_strike_multiplier_+" {
                crit_bonus += row.get::<f64>(2)?;
            }
        }
    }
    Ok(
        json!({"repeatable":repeatable(skill,types)?,"fake_hit":fake_hit,"crit_bonus":crit_bonus,
        "spell":set.get::<Table>("baseFlags")?.get::<bool>("spell")?}),
    )
}
fn elemental_skill(tags: &Table, types: &Table) -> mlua::Result<bool> {
    for name in ["Cold", "Fire", "Lightning"] {
        if tags.get::<bool>(types.get::<u32>(name)?)? {
            return Ok(true);
        }
    }
    Ok(false)
}
// CalcOffence skips the entire empowered-hit pass for these skill types.
fn warcry_eligible(tags: &Table, types: &Table) -> mlua::Result<bool> {
    for name in [
        "NeverExertable",
        "Triggered",
        "OtherThingUsesSkill",
        "Retaliation",
    ] {
        if let Some(tag) = types.get::<Option<u32>>(name)?
            && tags.get::<bool>(tag)?
        {
            return Ok(false);
        }
    }
    Ok(true)
}

// Only quality stats whose effect on the default hit is understood.
// None disables the estimate when a build actually has quality.
fn quality(skill: &Table) -> mlua::Result<Option<Vec<Value>>> {
    let Some(rows) = skill.get::<Option<Table>>("qualityStats")? else {
        return Ok(None);
    };
    let mut mods = vec![];
    for entry in rows.sequence_values::<Table>() {
        let row = entry?;
        let (stat, kind) = match row.get::<String>(1)?.as_str() {
            "detonating_arrow_max_number_of_stages" => {
                ("Multiplier:DetonatingArrowMaxStages", "BASE")
            }
            "wind_blast_damage_+%_final_from_distance" => {
                let ramp = skill
                    .get::<Table>("statSets")?
                    .get::<Table>(1)?
                    .get::<Table>("statMap")?
                    .get::<Table>(row.get::<String>(1)?)?
                    .get::<[[f64; 2]; 2]>(1)?;
                mods.push(json!([
                    "Damage",
                    "MORE",
                    row.get::<f64>(2)?,
                    0,
                    false,
                    null,
                    null,
                    false,
                    false,
                    false,
                    ramp
                ]));
                continue;
            }
            "active_skill_damage_+%_final_vs_burning_enemies" => ("DamageAgainstBurning", "MORE"),
            "inflict_exposure_on_hit_%_chance" => ("ElementalExposureChance", "BASE"),
            "sandstorm_swipe_storm_damage_+%_final_per_stage" => {
                ("WhirlwindDamagePerStage", "BASE")
            }
            "melee_range_+" => ("StrikeRange", "BASE"),
            "chance_to_gain_1_more_charge_%" => ("AdditionalChargeChance", "BASE"),
            "base_skill_effect_duration"
                if matches!(
                    skill.get::<String>("name")?.as_str(),
                    "Essence Drain" | "Soulrend" | "Unearth" | "Tornado" | "Blood Pool"
                ) =>
            {
                ("DurationMs", "BASE")
            }
            "lightning_strike_damage_+%_final_per_power_charge" => {
                ("DamagePerPowerConsumed", "BASE")
            }
            "non_skill_base_all_damage_%_to_gain_as_physical" => ("DamageGainAsPhysical", "BASE"),
            "skill_base_oil_exposure_-_to_total_elemental_resistance" => ("OilExposure", "BASE"),
            "base_skill_effect_duration" | "base_secondary_skill_effect_duration"
                if skill.get::<String>("name")? == "Decompose" =>
            {
                continue;
            }
            "active_skill_gain_%_of_damage_as_extra_chaos_per_curse_on_target"
            | "minion_movement_speed_+%"
            | "maim_effect_+%"
            | "trigger_toad_spawn_chance_%"
            | "rune_hazard_arming_time_ms"
            | "rune_hazard_detonate_time_ms"
            | "arsonist_destructive_link_%_of_life_as_fire_damage"
            | "midnight_star_max_ice_crystals"
            | "maximum_number_of_arctic_armour_stationary_stacks"
            | "herald_of_thunder_storm_max_hits"
            | "herald_of_ash_%_overkill_damage_as_fire_attack_damage"
            | "skill_herald_bleeding_enemies_explode_for_%_blood_loss_as_unscalable_physical_damage"
            | "anvil_hit_limit" => continue,
            // The timer already reads the quality stat in durations(). Only
            // separate damage-over-time rows need the DurationMs modifier.
            "base_skill_effect_duration"
                if matches!(
                    skill.get::<String>("name")?.as_str(),
                    "Sand of the Dunes"
                        | "His Foul Emergence"
                        | "Reap"
                        | "Molten Crash"
                        | "Sandblast"
                ) =>
            {
                continue;
            }
            "gain_x_rage_on_attack_hit"
            | "channelled_skill_suppress_ongoing_rage_cost_for_first_X_ms"
            | "wing_blast_chance_to_gain_power_charge_on_stun_%"
            | "wyvern_devour_flask_charm_charge_gain_chance_%" => continue,
            "perfect_timing_window_ms_+%" => ("PerfectTiming", "INC"),
            "base_totem_duration" => ("TotemDurationMs", "BASE"),
            "base_number_of_totems_allowed" => ("ActiveTotemLimit", "BASE"),
            "base_skill_area_of_effect_+%" | "freezing_trap_number_of_secondary_explosions" => {
                continue;
            }
            "active_skill_ignite_effect_+%_final" => ("IgniteMagnitude", "MORE"),
            "active_skill_electrocutes_as_though_dealt_damage_+%_final" => {
                ("EnemyElectrocuteBuildup", "MORE")
            }
            "shock_effect_+%" => ("EnemyShockMagnitude", "INC"),
            "shock_duration_+%" => ("EnemyShockDuration", "INC"),
            "active_skill_shock_effect_+%_final" => ("EnemyShockMagnitude", "MORE"),
            "active_skill_chill_effect_+%_final" => ("EnemyChillMagnitude", "MORE"),
            "active_skill_damage_+%_final_vs_chilled_enemies" => ("ChilledDamage", "BASE"),
            "base_cast_speed_+%" => ("Speed", "INC"),
            "active_skill_quality_duration_+%_final" => ("Duration", "MORE"),
            "active_skill_hit_damage_stun_multiplier_+%_final" => ("EnemyHeavyStunBuildup", "MORE"),
            "active_skill_hit_damage_freeze_multiplier_+%_final" => ("EnemyFreezeBuildup", "MORE"),
            "active_skill_pins_as_though_dealt_damage_+%_final" => ("EnemyPinBuildup", "MORE"),
            "active_skill_cold_damage_+%_final" => ("ColdDamage", "MORE"),
            "base_reduce_enemy_cold_resistance_%" => ("ColdPenetration", "BASE"),
            "base_reduce_enemy_fire_resistance_%" => ("FirePenetration", "BASE"),
            "base_reduce_enemy_lightning_resistance_%" => ("LightningPenetration", "BASE"),
            "active_skill_fire_damage_+%_final" => ("FireDamage", "MORE"),
            "active_skill_damage_+%_final" => ("Damage", "MORE"),
            "active_skill_bleeding_effect_+%_final" => ("BleedMagnitude", "MORE"),
            "active_skill_ignite_duration_+%_final" => ("EnemyIgniteDuration", "MORE"),
            "active_skill_poison_effect_+%_final" => ("PoisonMagnitude", "MORE"),
            "base_poison_duration_+%" => ("EnemyPoisonDuration", "INC"),
            "active_skill_base_all_damage_%_to_gain_as_chaos" => ("DamageGainAsChaos", "BASE"),
            "corpse_explosion_monster_life_permillage_physical" => ("CorpsePermille", "BASE"),
            "gem_quality_earthquake_damaging_ailment_effect_+%_final" => {
                ("AilmentMagnitude", "MORE")
            }
            "base_number_of_crossbow_bolts" => ("CrossbowBoltCount", "BASE"),
            "skill_effect_duration_+%" => ("Duration", "INC"),
            "base_cooldown_speed_+%" => ("CooldownRecovery", "INC"),
            "base_projectile_speed_+%" => ("ProjectileSpeed", "INC"),
            "active_skill_cast_speed_+%_final" => ("Speed", "MORE"),
            "accuracy_range_penalty_+%" => ("AccuracyPenalty", "INC"),
            // Not mapped by SkillStatMap in the pinned engine.
            "active_skill_stun_threshold_+%_while_performing_action"
            | "brinerot_conduit_maximum_durability"
            | "redblade_forge_maximum_durability"
            | "tempest_of_the_mutewind_projectile_added_cold_damage_%_of_weapon_damage"
            | "base_power_charge_skip_consume_chance_%"
            | "channelled_slam_max_stages_from_quality"
            | "active_skill_projectile_damage_+%_final_if_pierced_enemy" => continue,
            "movement_speed_penalty_+%_while_performing_action" => ("MovementSpeedPenalty", "INC"),
            "skill_speed_+%" | "attack_speed_+%" => ("Speed", "INC"),
            "active_skill_lightning_damage_+%_final" => ("LightningDamage", "MORE"),
            "active_skill_physical_damage_+%_final" => ("PhysicalDamage", "MORE"),
            "active_skill_critical_strike_chance_+%_final" => ("CritChance", "MORE"),
            "active_skill_shock_chance_+%_final" => ("EnemyShockChance", "MORE"),
            "active_skill_ignite_chance_+%_final" => ("EnemyIgniteChance", "MORE"),
            "active_skill_base_physical_damage_%_to_gain_as_cold" => {
                ("PhysicalDamageGainAsCold", "BASE")
            }
            // Electrocuting Arrow's extra lightning is a shared buff.
            "electrocuting_arrow_%_damage_gained_as_extra_lightning_on_debuffed_target" => continue,
            // These affect coverage, additional hits or separate skill parts.
            "dummy_stat_display_nothing"
            | "active_skill_base_area_of_effect_radius"
            | "active_skill_base_secondary_area_of_effect_radius"
            | "base_number_of_projectiles"
            | "number_of_chains"
            | "projectile_number_to_split"
            | "spell_skills_fire_2_additional_projectiles_final_chance_%"
            | "slam_aftershock_chance_%"
            | "shade_maximum_life_+%"
            | "blade_vortex_number_of_extractions_per_use_time"
            | "sandstorm_waltz_max_stages"
            | "projectile_base_number_of_targets_to_pierce"
            | "empyrean_descent_number_of_explosions"
            | "base_number_of_tornado_shots_allowed"
            | "active_skill_area_of_effect_+%_final"
            | "contagion_number_of_additional_targets"
            | "incinerate_maximum_fuel"
            | "skill_additional_fissure_chance_%"
            | "base_number_of_entangle_roots_allowed"
            | "blood_tendrils_beam_count"
            | "grim_pillars_number_of_pillars_to_create"
            | "volatile_dead_base_number_of_corpses_to_consume"
            | "blight_cone_angle_+%"
            | "base_chance_to_not_consume_corpse_%"
            | "chance_%_to_spawn_another_infusion_remnant"
            | "explosive_concoction_number_of_secondary_projectiles"
            | "exposure_effect_+%"
            | "chance_to_gain_1_more_random_charge_%"
            | "armour_breaker_armour_break_amount_+%_final"
            | "armour_break_for_%_of_poison_damage_over_poison_duration"
            | "final_strike_number_of_spirit_strikes"
            | "disengage_%_chance_for_additional_shockwave"
            | "base_number_of_earthquakes_allowed"
            | "base_maximum_seals_for_skill"
            | "arctic_tomb_armour_+%_final_per_stage"
            | "chance_to_not_consume_parried_%"
            | "base_number_of_frozen_locus_allowed"
            | "lightning_rod_%_chance_for_additional_burst_on_landing"
            | "number_of_lightning_rods_allowed"
            | "rapid_assault_%_chance_to_attach_additional_spear"
            | "rain_of_arrows_arrow_speed_+%"
            | "chance_to_retain_40%_of_glory_on_use_%"
            | "hazard_rearm_surpassing_%_chance"
            | "spear_wall_maximum_active_spears"
            | "base_number_of_overcharged_spears_allowed"
            | "thunderous_leap_%_chance_for_shocked_ground_when_detonating"
            | "twister_%_chance_for_additional_twister"
            | "active_skill_knockback_distance_+%_final" => continue,
            _ => return Ok(None),
        };
        mods.push(json!([stat, kind, row.get::<f64>(2)?, 0, false]));
    }
    Ok(Some(mods))
}

fn enabled_types(types: &Table) -> mlua::Result<Vec<u32>> {
    let mut keys = Vec::new();
    for entry in types.clone().pairs::<u32, bool>() {
        let (key, on) = entry?;
        if on {
            keys.push(key);
        }
    }
    keys.sort_unstable();
    Ok(keys)
}

// SkillType requirements in the upstream tables use postfix expressions.
// Evaluate them once for each supported first hit on the build host.
fn matches_types(
    expression: &Table,
    types: &Table,
    minion: Option<&Table>,
    operators: [u32; 3],
) -> mlua::Result<bool> {
    let expression = expression
        .clone()
        .sequence_values::<u32>()
        .collect::<mlua::Result<Vec<_>>>()?;
    Ok(crate::skill_types::matches(&expression, operators, |key| {
        types.get::<bool>(key).expect("skill type")
            || minion.is_some_and(|m| m.get::<bool>(key).expect("minion skill type"))
    }))
}

// Quality text alone is not a calculation rule. A missing stat mapping
// must not suppress the level's native hit. Reject partial matches and
// callbacks, including effects that apply only to a secondary stat set.
fn display_only_quality(skill: &Table, rows: &Table, global: &Table) -> mlua::Result<bool> {
    if rows.is_empty()
        // These callbacks read timing, stages or additional strikes.
        // None reads an unmapped quality stat (fuel, impale or full life).
        || (skill.contains_key("preDamageFunc")?
            && !matches!(
                skill.get::<String>("name")?.as_str(),
                "Shield Charge" | "Flicker Strike" | "Bonestorm" | "Incinerate"
            ))
        || skill.contains_key("postDamageFunc")?
    {
        return Ok(false);
    }
    let mut maps = vec![global.clone()];
    for set in std::iter::once(Ok(skill.clone()))
        .chain(skill.get::<Table>("statSets")?.sequence_values::<Table>())
    {
        if let Some(map) = set?.get::<Option<Table>>("statMap")? {
            maps.push(map);
        }
    }
    for row in rows.sequence_values::<Table>() {
        let name = row?.get::<String>(1)?;
        for map in &maps {
            if let Some(rule) = map.get::<Option<Table>>(name.as_str())?
                && !rule.is_empty()
            {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn unmapped_support(skill: &Table, global: &Table) -> mlua::Result<bool> {
    if !skill.get::<bool>("support")?
        || skill.get::<bool>("hidden")?
        || skill.get::<Table>("statSets")?.raw_len() != 1
        || skill.get::<Table>("levels")?.raw_len() != 1
        || skill.contains_key("qualityStats")?
        || skill.contains_key("preDamageFunc")?
        || skill.contains_key("postDamageFunc")?
    {
        return Ok(false);
    }
    let set = skill.get::<Table>("statSets")?.get::<Table>(1)?;
    if set.contains_key("baseMods")?
        || set
            .get::<Table>("baseFlags")?
            .pairs::<String, bool>()
            .next()
            .is_some()
    {
        return Ok(false);
    }
    let mut names = set.get::<Vec<String>>("stats")?;
    if let Some(rows) = set.get::<Option<Table>>("constantStats")? {
        for row in rows.sequence_values::<Table>() {
            names.push(row?.get(1)?);
        }
    }
    // Daze has no stats at all. Both global and local maps can also
    // explicitly mark a stat as display-only with an empty table.
    // A statMap can contain obsolete keys (e.g. Uhtred's Rite).
    // Only a rule matching an actual stat can affect this skill.
    let local = set.get::<Option<Table>>("statMap")?;
    for name in names {
        for map in std::iter::once(global).chain(local.as_ref()) {
            if let Some(rule) = map.get::<Option<Table>>(name.as_str())?
                && !rule.is_empty()
            {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn constant(set: &Table, name: &str, id: &str) -> mlua::Result<f64> {
    for row in set
        .get::<Table>("constantStats")?
        .sequence_values::<Table>()
    {
        let row = row?;
        if row.get::<String>(1)? == name {
            return row.get(2);
        }
    }
    panic!("missing stat {name} on {id}");
}

pub fn skills(
    lua: &Lua,
    defaults: &Table,
    displays: &Table,
    gems: &[Value],
    linked_effects: &Table,
    misc: &Table,
) -> mlua::Result<Value> {
    // The host uses Lua 5.4. Supply the bit operations used during table
    // construction. Modifier functions are deliberately not evaluated.
    lua.load(
        r#"
        bit = {
            band = function(a,b) return a & b end,
            bor = function(a,b) return a | b end,
            bxor = function(a,b) return a ~ b end,
            bnot = function(a) return ~a end
        }
        function copyTable(t) local r={} for k,v in pairs(t) do r[k]=v end return r end
    "#,
    )
    .exec()?;
    println!("cargo:rerun-if-changed=../../src/Data/Global.lua");
    lua.load(fs::read("../../src/Data/Global.lua")?)
        .set_name("Global.lua")
        .exec()?;
    let skills = lua.create_table()?;
    let ignore = lua.create_function(|_, _: mlua::MultiValue| Ok(()))?;
    let base_mod =
        lua.create_function(
            |lua, (name, kind, value, rest): (String, String, mlua::Value, mlua::MultiValue)| {
                if let Some(effect) = rest.get(2).and_then(|t| t.as_table())
                    && effect
                        .get::<String>("effectName")
                        .is_ok_and(|s| s == "Refractive Plating")
                {
                    assert_eq!(kind, "BASE");
                    assert_eq!(effect.get::<String>("effectType")?, "Buff");
                    let gate = rest[3].as_table().expect("missing Refraction threshold");
                    assert_eq!(gate.get::<String>("type")?, "MultiplierThreshold");
                    assert_eq!(gate.get::<String>("var")?, "ValourStacks");
                    assert_eq!(
                        gate.get::<String>("thresholdVar")?,
                        "RefractionMinimumValour"
                    );
                    return name.into_lua(lua);
                }
                if let Some(tag) = rest.get(2).and_then(|v| v.as_table())
                    && tag
                        .get::<String>("var")
                        .is_ok_and(|v| v == "ResonanceCount")
                    && rest.get(3).and_then(|v| v.as_table()).is_some_and(|v| {
                        v.get::<String>("effectName").is_ok_and(|s| s == "Trinity")
                    })
                {
                    return Ok(mlua::Value::Table(tag.clone()));
                }
                if name == "AilmentMagnitude"
                    && kind == "INC"
                    && let Some(tag) = rest.get(3).and_then(|v| v.as_table())
                    && tag.get::<String>("var").is_ok_and(|s| s == "PoisonStacks")
                    && tag.get::<bool>("upper")?
                {
                    assert_eq!(tag.get::<String>("actor")?, "enemy");
                    return Ok(mlua::Value::Table(tag.clone()));
                }
                if name == "Damage"
                    && kind == "MORE"
                    && let Some(tag) = rest.get(3).and_then(|v| v.as_table())
                    && tag
                        .get::<String>("var")
                        .is_ok_and(|s| s == "EnemyPresenceSeconds")
                {
                    assert_eq!(tag.get::<String>("actor")?, "enemy");
                    assert_eq!(tag.get::<String>("limitVar")?, "AttritionMaxDamage");
                    assert!(tag.get::<bool>("limitTotal")?);
                    return Ok(mlua::Value::Table(tag.clone()));
                }
                if name == "FireExposure"
                    && kind == "BASE"
                    && let Some(tag) = rest.get(4).and_then(|tag| tag.as_table())
                    && tag.get::<String>("type").is_ok_and(|s| s == "PerStat")
                    && tag.get::<String>("stat").is_ok_and(|s| s == "Armour")
                {
                    assert_eq!(tag.get::<String>("actor")?, "player");
                    assert!(tag.get::<bool>("limitTotal")?);
                    return Ok(mlua::Value::Table(tag.clone()));
                }
                if rest
                    .get(2)
                    .and_then(|t| t.as_table())
                    .is_some_and(|tag| tag.get::<String>("var").is_ok_and(|s| s == "BannerPlanted"))
                    && rest.get(3).and_then(|t| t.as_table()).is_some_and(|tag| {
                        tag.get::<String>("effectType").is_ok_and(|s| s == "Aura")
                    })
                {
                    let effect = lua.create_table()?;
                    effect.set("stat", name)?;
                    effect.set("kind", kind)?;
                    effect.set("flags", rest[0].clone())?;
                    return Ok(mlua::Value::Table(effect));
                }
                if kind == "INC"
                    && let Some(tag) = rest.get(2).and_then(|t| t.as_table())
                    && let Ok(var) = tag.get::<String>("var")
                    && let Some(index) = [
                        "StrengthMoteSkillCount",
                        "DexterityMoteSkillCount",
                        "IntelligenceMoteSkillCount",
                    ]
                    .iter()
                    .position(|s| *s == var)
                {
                    let pair = lua.create_table()?;
                    pair.set("stat", name)?;
                    pair.set("attribute", index)?;
                    return Ok(mlua::Value::Table(pair));
                }
                if name == "SupportedGemProperty"
                    && kind == "LIST"
                    && let Some(tag) = rest.get(2).and_then(|t| t.as_table())
                    && tag.get::<String>("var").is_ok_and(|k| k == "SupportCount")
                {
                    assert!(tag.get::<bool>("equals")?);
                    assert_eq!(tag.get::<String>("type")?, "MultiplierThreshold");
                    return tag.get::<mlua::Value>("threshold");
                }
                if name == "DamageGainAsPhysical"
                    && kind == "BASE"
                    && let Some(tag) = rest.get(2).and_then(|t| t.as_table())
                    && tag.get::<String>("type").is_ok_and(|k| k == "PerStat")
                    && tag.get::<String>("stat").is_ok_and(|k| k == "LifeCost")
                {
                    return Ok(mlua::Value::Table(tag.clone()));
                }
                if name == "Damage"
                    && kind == "MORE"
                    && let Some(tag) = rest.get(2).and_then(|t| t.as_table())
                    && tag.get::<String>("type").is_ok_and(|k| k == "DistanceRamp")
                {
                    return tag.get::<mlua::Value>("ramp");
                }
                if name == "Damage"
                    && kind == "MORE"
                    && let Some(tag) = rest.get(2).and_then(|v| v.as_table())
                    && tag
                        .get::<String>("var")
                        .is_ok_and(|k| k == "WhirlwindStageAfterFirst")
                {
                    return tag.get::<mlua::Value>("limit");
                }
                (if name == "DPS"
                    && kind == "MORE"
                    && rest
                        .get(2)
                        .and_then(|tag| tag.as_table())
                        .is_some_and(|tag| {
                            tag.get::<String>("var")
                                .is_ok_and(|v| v == "SuperchargedSlamStage")
                        })
                {
                    value.as_integer().map(|n| format!("StageDPS={n}"))
                } else if name == "DPS"
                    && kind == "MORE"
                    && rest
                        .get(2)
                        .and_then(|v| v.as_table())
                        .is_some_and(|t| t.get::<String>("var").is_ok_and(|k| k == "ChaosDebuff"))
                {
                    value.as_integer().map(|n| format!("ChaosDebuffDPS={n}"))
                } else if name == "Multiplier:ChaosDebuff" && kind == "BASE" {
                    let tag = rest
                        .get(2)
                        .and_then(|v| v.as_table())
                        .expect("chaos debuff tag");
                    assert_eq!(value.as_integer(), Some(1));
                    Some(format!("ChaosDebuff={}", tag.get::<String>("effectName")?))
                } else if name == "DoubleDamageChance"
                    && kind == "BASE"
                    && rest.len() == 2
                    && rest.iter().all(|n| n.as_integer() == Some(0))
                {
                    value
                        .as_integer()
                        .map(|n| format!("DoubleDamageChance={n}"))
                } else if name == "EnemyIgniteChance" && kind == "BASE" && rest.is_empty() {
                    value
                        .as_number()
                        .or_else(|| value.as_integer().map(|n| n as f64))
                        .map(|n| format!("EnemyIgniteChance={n}"))
                } else {
                    None
                })
                .into_lua(lua)
            },
        )?;
    let skill_flag = lua.create_function(|_, name: String| {
        Ok((name == "CooldownDoesNotLimitSkillSpeed").then_some(name))
    })?;
    let show_average_flag = lua.create_function(|lua, (key, enabled): (String, mlua::Value)| {
        Ok(match key.as_str() {
            "showAverage" => mlua::Value::Boolean(matches!(enabled, mlua::Value::Boolean(true))),
            "corpseExplosionLifeMultiplier" if !enabled.is_nil() => {
                let pair = lua.create_table()?;
                pair.set("fraction", enabled)?;
                mlua::Value::Table(pair)
            }
            "minChannelTime" => enabled,
            "radius" if !enabled.is_nil() => {
                let pair = lua.create_table()?;
                pair.set("radius", enabled)?;
                mlua::Value::Table(pair)
            }
            "radius" | "radiusExtra" => mlua::Value::String(lua.create_string(key)?),
            "dotIsArea" if enabled == mlua::Value::Boolean(true) => {
                mlua::Value::String(lua.create_string("dotIsArea")?)
            }
            _ => mlua::Value::Nil,
        })
    })?;
    let skill_files = [
        "act_int", "sup_int", "act_dex", "act_str", "other", "sup_dex", "sup_str",
    ];
    for name in skill_files {
        file(lua, &format!("Skills/{name}"))?.call::<()>((
            skills.clone(),
            &base_mod,
            &skill_flag,
            &show_average_flag,
        ))?;
    }
    let flag = lua.globals().get::<Table>("ModFlag")?;
    let types = lua.globals().get::<Table>("SkillType")?;
    let channel = types.get::<u32>("Channel")?;
    let operators = [
        types.get::<u32>("AND")?,
        types.get::<u32>("OR")?,
        types.get::<u32>("NOT")?,
    ];
    let common = flag.get::<u32>("Spell")? | flag.get::<u32>("Cast")? | flag.get::<u32>("Hit")?;
    let mut result = BTreeMap::new();
    // The granting support owns the trigger condition, while the linked
    // action owns the damage and skill types.
    let mut explosions = BTreeMap::new();
    for (id, condition, element) in [
        ("SupportBoneShrapnelPlayer", "EnemyPinned", "physical"),
        ("SupportFrozenSpitePlayer", "EnemyFrozen", "cold"),
        (
            "SupportEonyrsThunderPlayer",
            "EnemyElectrocuted",
            "lightning",
        ),
        ("SupportFieryDeathPlayer", "EnemyIgnited", "fire"),
    ] {
        let effect = linked_effects
            .get::<Table>(id)?
            .get::<String>("additionalGrantedEffectId1")?;
        let mut chance = None;
        for key in [id, effect.as_str()] {
            let set = skills
                .get::<Table>(key)?
                .get::<Table>("statSets")?
                .get::<Table>(1)?;
            if let Some(constants) = set.get::<Option<Table>>("constantStats")? {
                for row in constants.sequence_values::<Table>() {
                    let row = row?;
                    let stat = row.get::<String>(1)?;
                    // Fiery Death takes its chance from the support, not the
                    // display stat on the explosion itself.
                    if stat == "chance_to_trigger_fiery_death_on_ignited_enemy_death_%"
                        || stat.starts_with("triggered_by_")
                    {
                        chance.get_or_insert(row.get::<f64>(2)?);
                    }
                }
            }
        }
        explosions.insert(
            effect,
            (id, condition, element, chance.expect("explosion chance")),
        );
    }
    let mut granted_hits = BTreeMap::new();
    let mut support_actions = BTreeMap::new();
    for (effect, &(id, condition, _, chance)) in &explosions {
        support_actions.insert(id, vec![effect.clone()]);
        granted_hits.insert(effect.clone(), json!({"Kill":[condition,chance]}));
    }
    // Modules/Data.lua adds these effects after loading the gem export.
    for id in [
        "SupportBarbsPlayer",
        "SupportBarbsPlayerTwo",
        "SupportBarbsPlayerThree",
    ] {
        let effect = id.replacen("Support", "Triggered", 1);
        support_actions.insert(id, vec![effect.clone()]);
        granted_hits.insert(effect, json!("Unconfigured"));
    }
    for (id, rule) in [
        ("SupportDoedresUndoingPlayer", "Toads"),
        ("SupportEmpoweredSparksPlayer", "Unconfigured"),
        ("SupportEmpoweredSparksPlayerTwo", "Unconfigured"),
        ("SupportBoneSpirePlayer", "Unconfigured"),
        ("SupportLundarasGalePlayer", "Unconfigured"),
        ("SupportFlamePillarPlayer", "Unconfigured"),
        ("SupportBurstingPlaguePlayer", "Unconfigured"),
        ("SupportChargedMarkPlayer", "Unconfigured"),
        ("SupportHaemocrystalsPlayer", "Unconfigured"),
        ("SupportReprievePlayer", "Unconfigured"),
        ("SupportSoleraisSpitePlayer", "Unconfigured"),
        ("SupportTrickstersShardPlayer", "Unconfigured"),
        ("SupportOverchannelPlayer", "Unconfigured"),
        ("SupportKnockbackWavePlayer", "Unconfigured"),
        ("SupportXibaquasRendingPlayer", "Unconfigured"),
        ("SupportBattershoutPlayer", "Unconfigured"),
        ("SupportSkitteringStonePlayer", "Unconfigured"),
        ("SupportSkitteringStonePlayerTwo", "Unconfigured"),
        ("SupportQuillburstPlayer", "Unconfigured"),
        ("SupportMorrigansInsight", "Unconfigured"),
        ("SupportBloodNovaPlayer", "Unconfigured"),
        ("SupportBurningRunesPlayer", "Unconfigured"),
        ("SupportWastingHexPlayer", "Unconfigured"),
        ("SupportCreepingChillPlayer", "Unconfigured"),
        ("SupportDeadlyResolvePlayer", "Unconfigured"),
        ("SupportElementalDischargePlayer", "Unconfigured"),
        ("SupportHayoxisBindingPlayer", "Unconfigured"),
        ("ViciousHexSupportPlayer", "Use"),
        ("SupportImpendingDoomTwoPlayer", "Unconfigured"),
        ("SupportDecayingHexPlayer", "Use"),
        ("SupportCorruptingCryPlayer", "Use"),
        ("SupportCorruptingCryPlayerTwo", "Use"),
        ("SupportCorruptingCryPlayerThree", "Use"),
    ] {
        let effect = linked_effects
            .get::<Table>(id)?
            .get::<String>("additionalGrantedEffectId1")?;
        support_actions.insert(id, vec![effect.clone()]);
        let data = if rule == "Toads" {
            let set = skills
                .get::<Table>(id)?
                .get::<Table>("statSets")?
                .get::<Table>(1)?;
            let interval = constant(&set, "doedre_cursed_ground_toad_spawn_interval_ms", id)?;
            json!({"Toads":interval/1000.})
        } else {
            json!(rule)
        };
        granted_hits.insert(effect, data);
    }
    // Two actions on these supports are alternatives selected by the
    // source type. The spell is first and the non-weapon attack second.
    for (id, rule) in [
        ("SupportExplosiveGrowthPlayer", "Unconfigured"),
        ("SupportExplosiveGrowthPlayerTwo", "Unconfigured"),
        ("SupportCatalysingElementsPlayer", "Unconfigured"),
        ("SupportDeadlyCurrentPlayer", "Unconfigured"),
        ("SupportStaticShocksPlayer", "Unconfigured"),
        ("SupportShockingRiftPlayer", "Unconfigured"),
        ("SupportManaFlarePlayer", "Critical"),
        ("SupportManaFlareTwoPlayer", "Unconfigured"),
        ("SupportFanTheFlamesPlayer", "Ignited"),
        ("SupportFanTheFlamesPlayerTwo", "Ignited"),
    ] {
        let record = linked_effects.get::<Table>(id)?;
        let mut actions = vec![];
        for (index, kind) in [(1, "Spell"), (2, "Attack")] {
            let effect = record.get::<String>(format!("additionalGrantedEffectId{index}"))?;
            assert!(
                skills
                    .get::<Table>(effect.as_str())?
                    .get::<Table>("skillTypes")?
                    .get::<bool>(types.get::<u32>(kind)?)?
            );
            granted_hits.insert(effect.clone(), json!(rule));
            actions.push(effect);
        }
        support_actions.insert(id, actions);
    }
    // Living Lightning adds both variants, including effects omitted
    // from the gem's display order. CalcActiveSkill appends those last.
    let minion_actions = lua.create_table()?;
    file(lua, "Skills/minion")?.call::<()>((&minion_actions, &ignore, &ignore, &ignore))?;
    let mut unavailable_hits = BTreeMap::new();
    for id in [
        "SupportLivingLightningPlayer",
        "SupportLivingLightningPlayerTwo",
    ] {
        let record = linked_effects.get::<Table>(id)?;
        let mut order = record.get::<Vec<u32>>("grantedEffectDisplayOrder")?;
        assert_eq!(order.remove(0), 0);
        let mut n = 1;
        while record.contains_key(format!("additionalGrantedEffectId{n}"))? {
            if !order.contains(&n) {
                order.push(n);
            }
            n += 1;
        }
        let mut actions = Vec::new();
        for n in order {
            let effect = record.get::<String>(format!("additionalGrantedEffectId{n}"))?;
            if effect.starts_with("LivingLightningZap") {
                unavailable_hits.insert(
                    effect.clone(),
                    minion_actions
                        .get::<Table>(effect.as_str())?
                        .get::<String>("name")?,
                );
            } else {
                granted_hits.insert(effect.clone(), json!("Unconfigured"));
            }
            actions.push(effect);
        }
        support_actions.insert(id, actions);
    }
    // These pairs use the equipped weapon for their attack variant.
    // Normalize both display orders to [spell, attack] for granted_action.
    for &(id, weapon_index) in PAIRED_WEAPON_HITS {
        let record = linked_effects.get::<Table>(id)?;
        let spell =
            record.get::<String>(format!("additionalGrantedEffectId{}", 3 - weapon_index))?;
        let attack = record.get::<String>(format!("additionalGrantedEffectId{weapon_index}"))?;
        assert!(
            skills
                .get::<Table>(attack.as_str())?
                .get::<Table>("skillTypes")?
                .get::<bool>(types.get::<u32>("Attack")?)?
        );
        granted_hits.insert(spell.clone(), json!("Unconfigured"));
        support_actions.insert(id, vec![spell, attack]);
    }
    // Only stat sets whose first hit and conditions are covered by the oracle.
    for id in [
        "SeismicCryPlayer",
        "WolfArcticHowlPlayer",
        "DarkEffigyProjectilePlayer",
        "FlameEffigyProjectilePlayer",
        "TriggeredChargedflamePlayer",
        "TriggeredFrostflamePlayer",
        "CulturalBannerKalguurRunePlayer",
        "CulturalBannerVaalBloodPoolPlayer",
        "TriggeredArcticTombPlayer",
        "GalvanicFieldBuffPlayer",
        "TriggeredSkitteringStoneOnSlamPlayer",
        "UniqueAtziriHeraldPlayer",
        "EnervatingNovaPlayer",
        "ByrnabasTornadoColdPlayer",
        "ByrnabasTornadoLightningPlayer",
        "TriggeredBloodMoonCrystalPlayer",
        "TriggeredThunderousImpactPlayer",
        "TriggeredMountainsWakePlayer",
        "ExplodingPoisonToadPlayer",
        "ConductiveRunesPlayer",
        "TriggeredBloodNovaFromLifeFlaskPlayer",
        "ValakosChargePlayer",
        "EternalScreamsPlayer",
        "CorpsewadeCorpseCloudPlayer",
        "ElementalStormPlayer",
        "ChayulasGraspPlayer",
        "CorpseCloudPlayer",
        "ChayulaCloneBodySwapPlayer",
        "FrostflameNovaPlayer",
        "FungalTerrainPlayer",
        "HeartOfIcePlayer",
        "VolatileDeadPlayer",
        "BitterDeadPlayer",
        "BlazingGlarePlayer",
        "BunkerbusterPlayer",
        "DetonateLivingPlayer",
        "ExsanguinatePlayer",
        "GeyserPlayer",
        "GrimPillarsPlayer",
        "HisFoulEmergencePlayer",
        "HisWinnowingFlamePlayer",
        "MomentOfVulnerabilityPlayer",
        "ScatteringCalamityPlayer",
        "SkyfallPlayer",
        "UniqueBreachLightningBoltPlayer",
        "UniqueDuskVigilTriggeredBlazingClusterPlayer",
        "UniqueEarthboundTriggeredSparkPlayer",
        "BoneBlastPlayer",
        "BonestormPlayer",
        "WeaponGrantedChaosboltPlayer",
        "DetonateDeadPlayer",
        "FireboltPlayer",
        "FlameblastPlayer",
        "FreezingShardsPlayer",
        "IcestormPlayer",
        "LightningBoltPlayer",
        "PowerSiphonPlayer",
        "ReapPlayer",
        "ArohonguiBloodMoonPlayer",
        "ArohonguiBloodMoonFragmentsPlayer",
        "ShardOfWinterPlayer",
        "ShardOfWinterFragmentsPlayer",
        "VileDisruptionPlayer",
        "SparkPlayer",
        "BoneCagePlayer",
        "CoilingBoltsPlayer",
        "CometPlayer",
        "EmberFusilladePlayer",
        "EssenceDrainPlayer",
        "ProfaneRitualPlayer",
        "SoulExtractionPlayer",
        "FlamewalkerPlayer",
        "RadiancePlayer",
        "HarbingerOfMadnessPlayer",
        "TriggeredSandDiskBloodGroundPlayer",
        "TornadoPlayer",
        "ContagionPlayer",
        "SoulrendPlayer",
        "FirestormPlayer",
        "FrostBombPlayer",
        "FrostDartsPlayer",
        "ArcticArmourPlayer",
        "HeraldOfAshPlayer",
        "HeraldOfBloodPlayer",
        "HeraldOfChayulaPlayer",
        "BlackPowderBlitzPlayer",
        "MidnightStarPlayer",
        "FrostWallPlayer",
        "HexblastPlayer",
        "LightningConduitPlayer",
        "LightningWarpPlayer",
        "LivingBombPlayer",
        "OrbOfStormsPlayer",
        "SnapPlayer",
        "FlameWallPlayer",
        "IncineratePlayer",
        "CandlemakersIncineratePlayer",
        "SolarOrbPlayer",
        "UnearthPlayer",
        "CrushingEarthPlayer",
        "EntanglePlayer",
        "ThrashingVinesPlayer",
        "ThunderstormPlayer",
        "VolcanoPlayer",
        "FireballPlayer",
        "FrostboltPlayer",
        "IceNovaPlayer",
        "ArcPlayer",
        "BallLightningPlayer",
        "EyeOfWinterPlayer",
        "RunicTemperingPlayer",
    ]
    .into_iter()
    .chain(granted_hits.keys().map(String::as_str))
    {
        let skill = skills.get::<Table>(id)?;
        let sets = skill.get::<Table>("statSets")?;
        let mut parts = vec![];
        for part in 1..=sets.raw_len() {
            if id == "ExsanguinatePlayer" && part > 1 {
                continue;
            }
            let set = sets.get::<Table>(part)?;
            let flags = set.get::<Table>("baseFlags")?;
            if part > 1
                && matches!(
                    id,
                    "SoulrendPlayer" | "EssenceDrainPlayer" | "ContagionPlayer"
                )
            {
                continue;
            }
            let stats = set.get::<Table>("stats")?;
            let dot = match id {
                "TriggeredDecayingHexPlayer" => Some(spell_dot(&skill, 1, "chaos")?),
                "TriggeredWastingHexPlayer" => Some(spell_dot(&skill, 1, "chaos")?),
                "TriggeredCreepingChillPlayer" => Some(spell_dot(&skill, 1, "cold")?),
                "TornadoPlayer" | "TriggeredSandDiskBloodGroundPlayer" => {
                    Some(spell_dot(&skill, 1, "physical")?)
                }
                "BitterDeadPlayer" if part == 4 => Some(spell_dot(&skill, 4, "cold")?),
                "ContagionPlayer" | "ProfaneRitualPlayer" | "SoulExtractionPlayer" => {
                    Some(spell_dot(&skill, 1, "chaos")?)
                }
                "SoulrendPlayer" | "EssenceDrainPlayer" => Some(spell_dot(&skill, 2, "chaos")?),
                _ => None,
            };
            let pure_dot = dot.as_ref().is_some_and(|d| d["part"] == part);
            // Infusions and alternate hits can replace the primary damage range,
            // repeat a stat with a new value or deal several damage types at once.
            let elements = ["physical", "fire", "cold", "lightning", "chaos"];
            let warcry = flags.get::<bool>("warcry")?;
            // These attacks use the actor's single hit pass, with no weapon
            // hand or accuracy roll. Their own ranges still scale as attacks.
            let non_weapon = flags.get::<bool>("nonWeaponAttack")?;
            // CalcActiveSkill infers a hit for projectiles and attacks, but
            // preserves an explicit false on non-damaging skill parts.
            let tags = skill.get::<Table>("skillTypes")?;
            let can_hit = flags.get::<Option<bool>>("hit")?.unwrap_or(
                tags.get::<bool>(types.get::<u32>("Hit")?)?
                    || tags.get::<bool>(types.get::<u32>("Attack")?)?
                    || tags.get::<bool>(types.get::<u32>("Projectile")?)?,
            );
            let keys = stats
                .clone()
                .sequence_values::<String>()
                .collect::<mlua::Result<Vec<_>>>()?;
            let secondary_base = keys
                .iter()
                .any(|s| s.starts_with("secondary_minimum_base_"));
            let (min_prefix, max_prefix) = if non_weapon {
                ("main_hand_weapon_minimum_", "main_hand_weapon_maximum_")
            } else if warcry || secondary_base {
                ("secondary_minimum_base_", "secondary_maximum_base_")
            } else {
                ("spell_minimum_base_", "spell_maximum_base_")
            };
            let mut ranges = vec![];
            for (index, key) in keys.iter().enumerate() {
                if let Some(element) = key
                    .strip_prefix(min_prefix)
                    .and_then(|s| s.strip_suffix("_damage"))
                {
                    assert_eq!(keys[index + 1], format!("{max_prefix}{element}_damage"));
                    let kind = elements
                        .iter()
                        .position(|e| *e == element)
                        .expect("spell damage type");
                    ranges.push((index + 1, kind));
                }
            }
            let setup = part == 1
                && matches!(
                    id,
                    "TriggeredBloodMoonCrystalPlayer"
                        | "MidnightStarPlayer"
                        | "BitterDeadPlayer"
                        | "ChayulasGraspPlayer"
                        | "CorpsewadeCorpseCloudPlayer"
                        | "ValakosChargePlayer"
                        | "ElementalStormPlayer"
                        | "CorpseCloudPlayer"
                        | "FrostflameNovaPlayer"
                        | "FungalTerrainPlayer"
                        | "CulturalBannerVaalBloodPoolPlayer"
                        | "TriggeredArcticTombPlayer"
                        | "GalvanicFieldBuffPlayer"
                        | "VolatileDeadPlayer"
                );
            let explosion = explosions.get(id);
            let granted = granted_hits.get(id);
            let stone_limit = if id.starts_with("TriggeredSkitteringStone") {
                Some(constant(&set, "maximum_hatching_elementals_allowed", id)? as u32)
            } else {
                None
            };
            let thorns = flags.get::<bool>("thorns")?;
            if !non_weapon
                && !thorns
                && !pure_dot
                && !setup
                && ranges.is_empty()
                && granted.is_none()
                && stone_limit.is_none()
            {
                assert!(part > 1, "missing damage for {id}");
                continue;
            }
            let mut element = if let Some((_, _, element, _)) = explosion {
                *element
            } else if id == "TriggeredDecayingHexPlayer" {
                "chaos"
            } else if id.starts_with("TriggeredCorruptingCry") {
                "physical"
            } else if (granted.is_some() || stone_limit.is_some()) && ranges.is_empty() && !pure_dot
            {
                "fire"
            } else if pure_dot {
                match id {
                    "BitterDeadPlayer" | "TriggeredCreepingChillPlayer" => "cold",
                    "TornadoPlayer" | "TriggeredSandDiskBloodGroundPlayer" => "physical",
                    _ => "chaos",
                }
            } else {
                ranges.first().map_or("physical", |r| elements[r.1])
            };
            // PoB checks skill types for added damage to spells but uses
            // the stat set's Spell flag for increased damage and speed.
            // Charged Sparks and Eonyr's Thunder differ in opposite directions.
            let secondary = (secondary_base && !warcry)
                || id == "TriggeredSandDiskBloodGroundPlayer"
                || (granted.is_some()
                    && !non_weapon
                    && !tags.get::<bool>(types.get::<u32>("Spell")?)?);
            let secondary_mask = (secondary_base && !warcry)
                || id == "TriggeredSandDiskBloodGroundPlayer"
                || (granted.is_some() && !flags.get::<bool>("spell")?);
            let mut mask = if thorns {
                flag.get::<u32>("Thorns")? | flag.get::<u32>("Hit")?
            } else if non_weapon {
                flag.get::<u32>("Attack")? | flag.get::<u32>("Hit")?
            } else if warcry || secondary_mask {
                // CalcActiveSkill assigns Cast independently of Spell. A
                // secondary crystal hit can inherit cast speed without
                // inheriting spell damage.
                flag.get::<u32>("Hit")? | flag.get::<u32>("Cast")?
            } else {
                common
            };
            if flags.get::<bool>("projectile")? {
                mask |= flag.get::<u32>("Projectile")?;
            }
            if flags.get::<bool>("area")? {
                mask |= flag.get::<u32>("Area")?;
            }
            let mut max_stages = 0;
            let mut min_channel = 0.;
            let mut stage_damage = 0.;
            // ProjectileCount defaults to one even when the explosion stat set
            // doesn't repeat the projectile count from the initial hit.
            let mut projectiles = u32::from(id == "BonestormPlayer");
            let mut time = if thorns && flags.get::<bool>("triggeredOnHitBySupportedSkill")? {
                skill.get::<Option<f64>>("castTime")?.unwrap_or(1.)
            } else {
                skill.get::<f64>("castTime")?
            };
            let corpse = keys
                .iter()
                .position(|s| s == "corpse_explosion_monster_life_permillage_physical");
            let can_cull = keys.iter().any(|s| {
                matches!(
                    s.as_str(),
                    "spells_have_culling_strike" | "kill_enemy_on_hit_if_under_10%_life"
                )
            });
            let mut energy_factor = 1.;
            let mut hit_interval: f64 = 0.;
            let mut chaos_corpse = 0.;
            let mut fraction = 0.;
            let mut mana_fraction = 0.;
            let mut ignite_mana_fraction = 0.;
            if explosion.is_some()
                && let Some(base) = set.get::<Option<Table>>("baseMods")?
            {
                for pair in base.pairs::<u32, mlua::Value>() {
                    if let mlua::Value::Table(row) = pair?.1
                        && let Some(value) = row.get::<Option<f64>>("fraction")?
                    {
                        fraction = value;
                    }
                }
            }
            let mut extra_crit = 0.;
            let mut storm_duration = 0.;
            let mut warcry_duration = 0.;
            let mut exposure = 0.;
            if let Some(constants) = set.get::<Option<Table>>("constantStats")? {
                for entry in constants.sequence_values::<Table>() {
                    let stat = entry?;
                    let key = stat.get::<String>(1)?;
                    match key.as_str() {
                        "additional_base_critical_strike_chance" => {
                            extra_crit += stat.get::<f64>(2)? / 100.
                        }
                        "active_skill_energy_generated_+%_final" => {
                            energy_factor += stat.get::<f64>(2)? / 100.
                        }
                        "support_burning_runes_base_fire_damage_equal_to_%_maximum_mana" => {
                            ignite_mana_fraction = stat.get::<f64>(2)? / 100.;
                        }
                        "support_mana_flare_%_of_current_mana_consumed" => {
                            mana_fraction = stat.get::<f64>(2)? / 100.
                        }
                        "ice_fragments_%_enemy_maximum_life_dealt_as_secondary_cold_damage"
                        | "corpse_explosion_monster_life_%"
                        | "skill_specific_stat_description_mode"
                            if explosion.is_some() =>
                        {
                            fraction = stat.get::<f64>(2)? / 100.;
                        }
                        "corpse_explosion_monster_life_permillage_chaos" => {
                            chaos_corpse = stat.get::<f64>(2)? / 1000.
                        }
                        "base_skill_effect_duration" if id == "ElementalStormPlayer" => {
                            storm_duration = stat.get::<f64>(2)? / 1000.
                        }
                        "base_skill_effect_duration" if warcry => {
                            warcry_duration = stat.get::<f64>(2)? / 1000.
                        }
                        "base_spell_cast_time_ms" => time += stat.get::<f64>(2)? / 1000.,
                        "incinerate_maximum_stages" if id == "IncineratePlayer" => {
                            max_stages = stat.get::<u32>(2)?
                        }
                        "flameblast_maximum_stages"
                        | "base_number_of_allowed_bone_storm_projectiles" => {
                            max_stages = stat.get::<u32>(2)?
                        }
                        "base_minimum_channel_time_ms" => min_channel = stat.get::<f64>(2)? / 1000.,
                        "charged_blast_spell_damage_+%_final_per_stack" => {
                            stage_damage = stat.get::<f64>(2)?
                        }
                        "base_number_of_projectiles" if id == "BonestormPlayer" => {
                            projectiles = stat.get::<u32>(2)?
                        }
                        "volcano_fires_projectiles_every_x_ms" if part == 2 => {
                            hit_interval = stat.get::<f64>(2)? / 1000.
                        }
                        "twister_hit_interval_ms"
                        | "tornado_base_damage_interval_ms"
                        | "base_galvanic_field_beam_delay_ms"
                        | "ball_lightning_base_hit_frequency_ms"
                        | "fire_storm_fireball_delay_ms"
                        | "rain_hit_delay_ms"
                        | "solar_orb_base_pulse_frequency_ms"
                        | "lightning_storm_hit_frequency_ms"
                        | "lightning_storm_hit_prevention_duration_ms"
                            if set.get::<Option<Table>>("statMap")?.is_some_and(|m| {
                                m.contains_key(key.as_str()).expect("hit interval stat")
                            }) =>
                        {
                            hit_interval = hit_interval.max(stat.get::<f64>(2)? / 1000.)
                        }
                        "active_skill_all_elemental_exposure_magnitude" => {
                            exposure = stat.get::<f64>(2)?
                        }
                        _ => (),
                    }
                }
            }
            let mut levels = vec![];
            let damage = set.get::<Table>("levels")?;
            for (i, l) in skill
                .get::<Table>("levels")?
                .sequence_values::<Table>()
                .enumerate()
            {
                let l = l?;
                // CalcTools falls back to row one for single-row stat sets.
                let d = damage.get::<Table>(if damage.raw_len() == 1 { 1 } else { i + 1 })?;
                let cost = l.get::<Option<Table>>("cost")?;
                let resource = |name: &str| -> mlua::Result<i32> {
                    Ok(cost
                        .as_ref()
                        .map(|c| c.get::<Option<i32>>(name))
                        .transpose()?
                        .flatten()
                        .unwrap_or_default())
                };
                let interp = d.get::<Option<Table>>("statInterpolation")?;
                let mut damage = [[0.; 2]; 5];
                if !pure_dot {
                    for &(column, kind) in &ranges {
                        for (offset, value) in damage[kind].iter_mut().enumerate() {
                            assert_eq!(
                                interp
                                    .as_ref()
                                    .expect("damage interpolation")
                                    .get::<i32>(column + offset)?,
                                1,
                                "{id} interpolation changed"
                            );
                            *value += d.get::<f64>(column + offset)?;
                        }
                    }
                    if let Some(k) = damage.iter().position(|pair| pair[1] > 0.) {
                        element = elements[k];
                    }
                }
                let corpse_fraction = if explosion.is_some() {
                    assert!(fraction > 0., "missing corpse fraction for {id}");
                    fraction
                } else if let Some(index) = corpse {
                    d.get::<f64>(index + 1)? / 1000.
                } else {
                    chaos_corpse
                };
                let multiplier = if non_weapon || granted.is_some() {
                    d.get::<Option<f64>>("baseMultiplier")?
                        .or(l.get::<Option<f64>>("baseMultiplier")?)
                        .unwrap_or(1.)
                } else {
                    1.
                };
                let corrupted_blood = keys
                    .iter()
                    .position(|k| k == "skill_corrupted_blood_amount_to_apply")
                    .map(|i| d.get::<f64>(i + 1))
                    .transpose()?;
                let thorns_buff = if let Some(column) = keys
                    .iter()
                    .position(|k| k == "morrigan_ward_thorns_minimum_base_cold_damage")
                {
                    assert_eq!(
                        keys[column + 1],
                        "morrigan_ward_thorns_maximum_base_cold_damage"
                    );
                    Some([d.get::<f64>(column + 1)?, d.get::<f64>(column + 2)?])
                } else {
                    None
                };
                let armour_step = keys
                    .iter()
                    .position(|k| k == "dangerous_resolve_attack_damage_+1%_final_per_X_armour")
                    .map(|i| d.get::<f64>(i + 1))
                    .transpose()?;
                levels.push(json!({"thorns_buff":thorns_buff,"armour_step":armour_step,"corrupted_blood":corrupted_blood,"multiplier":multiplier,"buildup":level_modifiers(&set,&keys,&d)?,"periodic":if pure_dot{None}else{periodic(&set,&flag,&keys,&d,Some(misc))?},"corpse_fraction":corpse_fraction,"damage":damage,
                "mana_per_minute":resource("ManaPerMinute")?,"ward":resource("Ward")?,"life_percent":resource("LifePercent")?,
                "crit":extra_crit+d.get::<Option<f64>>("critChance")?.or(l.get::<Option<f64>>("critChance")?).unwrap_or_default(),"mana":resource("Mana")?,
                "cooldown":l.get::<Option<f64>>("cooldown")?, "stored":l.get::<Option<u32>>("storedUses")?.unwrap_or_default()}));
            }
            let mut definition = json!({"durations":durations(&skill,&set)?,"detonation":detonation(&skill,&set,&types)?, "movement": movement(&skill,&set,&types)? ,"area":area(&skill,&set)?,"trajectory":trajectory(&skill,&set,&types)?,"elemental":elemental_skill(&skill.get::<Table>("skillTypes")?,&types)?,"energy_factor":energy_factor,"non_weapon":non_weapon,"triggered":skill.get::<Table>("skillTypes")?.get::<bool>(types.get::<u32>("Triggered")?)?,"can_hit":can_hit,"secondary":secondary,"chaos_corpse":chaos_corpse>0.,"support_trigger":granted,"mana_fraction":mana_fraction,"ignite_mana_fraction":ignite_mana_fraction,"cascade":skill.get::<Table>("skillTypes")?.get::<bool>(types.get::<u32>("Cascadable")?)?,"fire_spell":skill.get::<Table>("skillTypes")?.get::<bool>(types.get::<u32>("Fire")?)? && skill.get::<Table>("skillTypes")?.get::<bool>(types.get::<u32>("Spell")?)?,"warcry_eligible":warcry_eligible(&skill.get::<Table>("skillTypes")?,&types)?,"warcry":warcry,"warcry_duration":warcry_duration,"storm_duration":storm_duration,"ailment_only":flags.get::<bool>("fakeHit")?,"part":part,"label":set.get::<String>("label")?,"name":skill.get::<String>("name")?, "element": element,
            "max_stages":max_stages,"stage_damage":stage_damage,"min_channel":min_channel,"projectiles":projectiles,
            "can_cull":can_cull,
            "time":time, "flags":mask, "dot":dot,
            "channel":skill.get::<Table>("skillTypes")?.get::<bool>(channel)?,
            "quality":if warcry {Some(vec![])} else {quality(&skill)?},"show_average":show_average(&set)?,"ailment_mods":ailment_mods(&set)?, "hit_interval":hit_interval,"exposure":exposure, "levels":levels});
            if thorns && let Some(base) = set.get::<Option<Table>>("baseMods")? {
                for pair in base.pairs::<u32, mlua::Value>() {
                    if let mlua::Value::String(raw) = pair?.1
                        && let Some(chance) = raw.to_str()?.strip_prefix("DoubleDamageChance=")
                    {
                        definition["double_damage_chance"] =
                            json!(chance.parse::<f64>().expect("numeric double damage chance"));
                    }
                }
            }
            if tags.get::<bool>(types.get::<u32>("Herald")?)?
                && skill.contains_key("weaponTypes")?
            {
                definition["weapons"] = json!(
                    skill
                        .get::<BTreeMap<String, bool>>("weaponTypes")?
                        .into_keys()
                        .collect::<Vec<_>>()
                );
            }
            if id == "BlackPowderBlitzPlayer" {
                definition["physical_to_fire"] = json!(
                    constant(
                        &set,
                        "active_skill_base_physical_damage_%_to_convert_to_fire",
                        id
                    )? / 100.
                );
                definition["fixed_time"] = json!(
                    keys.iter()
                        .any(|k| k == "spell_cast_time_cannot_be_modified")
                );
            }
            if id == "HarbingerOfMadnessPlayer" {
                definition["damage_per_enemy_power"] = json!(constant(
                    &set,
                    "harbinger_of_madness_damage_+%_final_per_power_of_source_enemy",
                    id
                )?);
            }
            if id == "ArcPlayer" {
                definition["lightning_infusion"] = json!([
                    constant(&set, "arc_damage_+%_final_from_infusion_consumption", id)?,
                    constant(&set, "arc_chains_gained_from_infusion_consumption", id)?,
                ]);
            }
            definition["crystal_life"] = json!(crystal_life(&skill, &set, &types)?);
            if let Some(limit) = stone_limit {
                definition["stone_limit"] = json!(limit);
            }
            parts.push(definition);
        }
        let mut spell = parts.remove(0);
        spell["alternates"] = json!(parts);
        if matches!(id, "ArohonguiBloodMoonPlayer" | "ShardOfWinterPlayer") {
            spell["sibling"] = json!(
                linked_effects
                    .get::<Table>(id)?
                    .get::<String>("additionalGrantedEffectId1")?
            );
        }
        result.insert(id, spell);
    }
    let mapped_stat = lua.create_function(|_, (name, kind): (String, String)| {
        Ok(if kind == "BASE" { Some(name) } else { None })
    })?;
    let stat_map = file(lua, "SkillStatMap")?.call::<Table>((&mapped_stat, &ignore, &ignore))?;
    let parry = stat_map
        .get::<Table>("base_skill_applies_parry")?
        .get::<Table>(1)?
        .get::<f64>("value")?;
    let parry_set = skills
        .get::<Table>("ParryPlayer")?
        .get::<Table>("statSets")?
        .get::<Table>(1)?;
    let range = |key: &str| -> mlua::Result<f64> {
        let divisor = parry_set
            .get::<Table>("statMap")?
            .get::<Table>(key)?
            .get::<f64>("div")?;
        Ok(constant(&parry_set, key, "ParryPlayer")? / divisor)
    };
    let parry_range = [
        range("base_maximum_active_block_distance_for_non_projectiles")?,
        range("base_maximum_active_block_distance_for_projectiles")?,
    ];
    // Detonate Minion also exists as a standalone player gem. Its exported
    // attack lives with the Skeletal Arsonist actions.
    let detonate = "DestructiveLinkSkeletonBombadierMinion";
    skills.set(detonate, minion_actions.get::<Table>(detonate)?)?;
    let mut attacks = attacks(
        &skills,
        &flag,
        linked_effects,
        channel,
        &types,
        &stat_map,
        &misc.get::<Table>("totemLifeMult")?,
    )?;
    for &(id, rule) in WEAPON_TRIGGERS {
        let effect = linked_effects
            .get::<Table>(id)?
            .get::<String>("additionalGrantedEffectId1")?;
        if id == "SupportVolcanicEruptionPlayer" {
            let set = skills
                .get::<Table>(id)?
                .get::<Table>("statSets")?
                .get::<Table>(1)?;
            assert_eq!(
                constant(
                    &set,
                    "support_volcanic_eruption_%_chance_to_trigger_vs_ignited_enemies",
                    id
                )?,
                100.
            );
        }
        let attack = attacks.get_mut(&effect).expect("weapon support action");
        attack["support_trigger"] = json!(rule);
        for alternate in attack["alternates"].as_array_mut().unwrap() {
            alternate["support_trigger"] = json!(rule);
        }
        support_actions.insert(id, vec![effect]);
    }
    let mut native_hits = BTreeMap::new();
    for &id in NATIVE_WEAPON_HITS {
        let effect = linked_effects
            .get::<Table>(id)?
            .get::<String>("additionalGrantedEffectId1")?;
        let attack = attacks.get_mut(&effect).expect("secondary weapon hit");
        attack["support_trigger"] = json!("Unconfigured");
        native_hits.insert(id, effect);
    }
    for &(id, _) in PAIRED_WEAPON_HITS {
        let attack = attacks
            .get_mut(&support_actions[id][1])
            .expect("paired weapon hit");
        attack["support_trigger"] = json!("Unconfigured");
    }
    let weapons = weapons(lua, &flag, defaults, displays, gems)?;
    // Only weapon defaults use the character-level grant check. Other fromItem
    // effects can appear as explicit groups with their own gem level.
    for weapon in weapons
        .as_object()
        .unwrap()
        .values()
        .flat_map(|v| v.as_array().unwrap())
    {
        for granted in weapon["data"]["defaults"].as_object().unwrap().values() {
            for id in granted.as_array().unwrap() {
                if let Some(attack) = attacks.get_mut(id.as_str().unwrap()) {
                    attack["granted"] = json!(true);
                    for part in attack["alternates"].as_array_mut().unwrap() {
                        part["granted"] = json!(true);
                    }
                }
            }
        }
    }
    let mut chaos_debuffs = BTreeMap::new();
    let mut chaos_dps = 0.;
    for k in result.keys() {
        for set in skills
            .get::<Table>(*k)?
            .get::<Table>("statSets")?
            .sequence_values::<Table>()
        {
            let Some(base) = set?.get::<Option<Table>>("baseMods")? else {
                continue;
            };
            for item in base.pairs::<u32, mlua::Value>() {
                let mlua::Value::String(item) = item?.1 else {
                    continue;
                };
                let item = item.to_str()?;
                if let Some(name) = item.strip_prefix("ChaosDebuff=")
                    && name != "Poison"
                {
                    chaos_debuffs.insert(*k, name.to_owned());
                }
                if let Some(n) = item.strip_prefix("ChaosDebuffDPS=") {
                    assert_eq!(*k, "DarkEffigyProjectilePlayer");
                    chaos_dps = n.parse::<f64>().expect("effigy DPS per effect");
                }
            }
        }
    }
    // Meta energy is based on each socketed spell's original cast time.
    // These secondary granted effects carry the links' eligibility and cost.
    let constants = misc.get::<Table>("gameConstants")?;
    let mut energy_triggers = BTreeMap::new();
    for (id, event, gain_stat) in [
        (
            "MetaCastOnElementalAilmentPlayer",
            "Ailments",
            "cast_on_shock_gain_X_centienergy_per_monster_power_on_shock",
        ),
        (
            "MetaElementalInvocationPlayer",
            "Ailments",
            "elemental_invocation_gain_X_centienergy_per_monster_power_on_shock",
        ),
        (
            "MetaCastOnCritPlayer",
            "Critical",
            "cast_on_crit_gain_X_centienergy_per_monster_power_on_crit",
        ),
        (
            "MetaCastFireSpellOnHitPlayer",
            "Melee",
            "cast_fire_spell_on_hit_gain_X_centienergy_per_monster_power_on_hit",
        ),
        (
            "MetaCastLightningSpellOnHitPlayer",
            "Melee",
            "cast_lightning_spell_on_hit_gain_X_centienergy_per_monster_power_on_hit",
        ),
        (
            "MetaCastOnDodgePlayer",
            "Dodge",
            "cast_on_dodge_roll_gain_X_centienergy_per_unit_travelled_while_dodge_rolling",
        ),
        (
            "MetaCastCurseOnBlockPlayer",
            "Block",
            "cast_on_block_gain_X_centienergy_on_block",
        ),
        (
            "MetaCastOnBlockPlayer",
            "Block",
            "cast_on_block_gain_X_centienergy_on_block",
        ),
        (
            "MetaCastOnCharmUsePlayer",
            "Charm",
            "cast_on_using_charm_gain_X_centienergy_per_charm_charge_used_on_using_charm",
        ),
    ] {
        let parent = skills.get::<Table>(id)?;
        let invocation = id == "MetaElementalInvocationPlayer";
        let link = skills.get::<Table>(if invocation {
            "SupportElementalInvocationPlayer".into()
        } else {
            format!("Support{id}")
        })?;
        let set = parent.get::<Table>("statSets")?.get::<Table>(1)?;
        let triggered = link.get::<Table>("statSets")?.get::<Table>(1)?;
        let gain = constant(&set, gain_stat, id)?;
        let ms = constant(
            &triggered,
            "generic_ongoing_trigger_1_maximum_energy_per_Xms_total_cast_time",
            id,
        )?;
        let triggered_stats = triggered.get::<Vec<String>>("stats")?;
        let no_cost = triggered_stats.iter().any(|s| s == "no_cost");
        let invocation_skill = triggered_stats
            .iter()
            .any(|s| s == "generic_ongoing_triggerer_is_invocation_skill");
        let mut quality = 0.;
        let mut capacity_quality = 0.;
        let mut energy_quality = 0.;
        for row in parent
            .get::<Table>("qualityStats")?
            .sequence_values::<Table>()
        {
            let row = row?;
            if row.raw_len() >= 3 && row.get::<Table>(3)?.raw_len() != 0 {
                continue;
            }
            match row.get::<String>(1)?.as_str() {
                "generic_ongoing_trigger_maximum_energy" => capacity_quality = row.get(2)?,
                "energy_generated_+%" => energy_quality = row.get(2)?,
                s if s == gain_stat => quality = row.get(2)?,
                _ => (),
            }
        }
        let keys = set.get::<Vec<String>>("stats")?;
        let index = keys
            .iter()
            .position(|s| s == "energy_generated_+%")
            .expect("meta energy stat")
            + 1;
        let levels = set
            .get::<Table>("levels")?
            .sequence_values::<Table>()
            .map(|row| row?.get::<f64>(index))
            .collect::<mlua::Result<Vec<_>>>()?;
        let mut spells = BTreeMap::new();
        let required = link.get::<Table>("requireSkillTypes")?;
        let excluded = link.get::<Table>("excludeSkillTypes")?;
        for key in result
            .keys()
            .copied()
            .chain(CURSE_STATS.map(|(key, _)| key))
        {
            let spell = skills.get::<Table>(key)?;
            let kinds = spell.get::<Table>("skillTypes")?;
            let time = spell.get::<Option<f64>>("castTime")?.unwrap_or_default();
            if time > 0.
                && !spell.get::<bool>("cannotBeSupported")?
                && matches_types(&required, &kinds, None, operators)?
                && !matches_types(&excluded, &kinds, None, operators)?
            {
                spells.insert(key, time * 1000. / ms);
            }
        }
        let more = if event == "Critical" {
            constant(&triggered, "trigger_meta_gem_damage_+%_final", id)?
        } else {
            0.
        };
        let inc = if event == "Melee" {
            assert_eq!(
                triggered.get::<Table>("stats")?.get::<String>(1)?,
                "damage_+%"
            );
            triggered
                .get::<Table>("levels")?
                .sequence_values::<Table>()
                .map(|row| row?.get::<f64>(1))
                .collect::<mlua::Result<Vec<_>>>()?
        } else {
            vec![]
        };
        let capacity = if invocation {
            Some(
                json!({"base":constant(&set,"generic_ongoing_trigger_maximum_energy",id)?, "quality":capacity_quality,
                "cooldown":parent.get::<Table>("levels")?.get::<Table>(1)?.get::<f64>("cooldown")?}),
            )
        } else {
            None
        };
        let element = |kind: &str| -> mlua::Result<f64> {
            if event == "Ailments" {
                constant(&set, &gain_stat.replace("shock", kind), id)
            } else {
                Ok(0.)
            }
        };
        energy_triggers.insert(id,json!({"grants":link.get::<Option<Vec<u32>>>("addSkillTypes")?.unwrap_or_default(),"capacity":capacity,"invocation_skill":invocation_skill,"ignite":element("ignite")?,"freeze":element("freeze")?,"more":more,"inc":inc,"name":parent.get::<String>("name")?,"spells":spells,"no_cost":no_cost,"gain":gain,"event":event,"quality":quality,"energy_quality":energy_quality,"levels":levels}));
    }
    let mut energy_supports = BTreeMap::new();
    for id in [
        "SupportBoundlessEnergyPlayer",
        "SupportBoundlessEnergyPlayerTwo",
        "SupportEnergyRetentionPlayer",
        "SupportEnergyCapacitorPlayer",
    ] {
        let set = skills
            .get::<Table>(id)?
            .get::<Table>("statSets")?
            .get::<Table>(1)?;
        let row = set.get::<Table>("constantStats")?.get::<Table>(1)?;
        let stat = match row.get::<String>(1)?.as_str() {
            "trigger_skills_refund_half_energy_spent_chance_%" => "EnergyRefundChance",
            "skill_maximum_energy_+%" => "MaximumEnergy",
            "energy_generated_+%" => "EnergyGenerated",
            key => panic!("unexpected Energy modifier {id} {key}"),
        };
        energy_supports.insert(id, (stat, row.get::<f64>(2)?));
    }
    let mut supported_types = BTreeMap::new();
    let mut result_infernal = Value::Null;
    // The second stat set grants both projectile buffs even when the
    // displayed action is the wall itself.
    let wall = skills
        .get::<Table>("FlameWallPlayer")?
        .get::<Table>("statSets")?
        .get::<Table>(2)?;
    let projectile_buffs = [
        stat_column(&wall, "flame_wall_minimum_added_fire_damage")?,
        stat_column(&wall, "flame_wall_maximum_added_fire_damage")?,
        stat_column(
            &wall,
            "flame_wall_minimum_added_lightning_damage_to_add_to_projectile",
        )?,
        stat_column(
            &wall,
            "flame_wall_maximum_added_lightning_damage_to_add_to_projectile",
        )?,
    ];
    let mut staff_lightning = [vec![], vec![]];
    let mut pinnacle = [0.; 2];
    let tempering = skills
        .get::<Table>("RunicTemperingPlayer")?
        .get::<Table>("statSets")?
        .get::<Table>(1)?
        .get::<Table>("constantStats")?
        .get::<Table>(1)?;
    assert_eq!(
        tempering.get::<String>(1)?,
        "runic_tempering_damage_taken_+%_final"
    );
    let runic_tempering = tempering.get::<f64>(2)?;
    let mut sigil_cap = 0;
    let mut sigil = vec![];
    let mut offerings = [vec![], vec![], vec![]];
    let mut tempest = vec![];
    let mut barrage = [0.; 4];
    let mut demon_damage = 0.;
    let mut demon_speed = vec![];
    let mut demon_degen = vec![];
    let mut demon_quality = 0.;
    let mut utility = BTreeMap::new();
    let mut meta_totems = BTreeMap::new();
    // These casts only have resource, timing and duration calculations.
    let timing_only = [
        "AlchemistsBoonPlayer",
        "AncientGiftsPlayer",
        "ArchmagePlayer",
        "AttritionPlayer",
        "BarkskinPlayer",
        "BerserkPlayer",
        "BlinkReservationPlayer",
        "BriarpatchPlayer",
        "ChargeRegulationPlayer",
        "CloakOfDarknessPlayer",
        "CombatFrenzyPlayer",
        "ConvalescencePlayer",
        "DeadRingerPlayer",
        "ElementalConfluxPlayer",
        "EternalRagePlayer",
        "ExplosiveTransmutationPlayer",
        "GrimBargainPlayer",
        "GrimFeastPlayer",
        "IntoTheBreachPlayer",
        "IronWardPlayer",
        "LeylinesPlayer",
        "LifeRemnantsPlayer",
        "LingeringIllusionPlayer",
        "ManaRemnantsPlayer",
        "MetaCastOnMeleeKillPlayer",
        "MetaCastOnMeleeStunPlayer",
        "MetaCastOnMinionDeathPlayer",
        "MetaRemnantsOfKalguurPlayer",
        "OverwhelmingPresencePlayer",
        "PlagueBearerPlayer",
        "RagingSpiritsPlayer",
        "SacrificePlayer",
        "SanguineRevelryPlayer",
        "SavageFuryPlayer",
        "ScavengedPlatingPlayer",
        "ScrapCollectorPlayer",
        "SiphonElementsPlayer",
        "SpiritsOfSoleraiPlayer",
        "TrailOfCaltropsPlayer",
        "TrinityPlayer",
        "VerisiumManifestationPlayer",
        "WitheringPresencePlayer",
        "MetaBarrierInvocationPlayer",
        "MetaReapersInvocationPlayer",
        "GhostDancePlayer",
        "TimeOfNeedPlayer",
        "RavenousSwarmPlayer",
        "BloodBoilPlayer",
        "LeechBearerPlayer",
        "WeaponmasterBloodLossReservationPlayer",
        "CadigansMasterworkPlayer",
        "MetaDeadeyeMarksPlayer",
        "EnduringLegacyReservationPlayer",
        "CulturalBannerEzomytePlayer",
        "FulminationPlayer",
        "OakswornFlamePlayer",
        "PowerLeylinesPlayer",
        "PrimalBountyPlayer",
        "PyromanticPactPlayer",
        "ScapegoatPlayer",
        "SerpentBearerPlayer",
        "SirensScalesPlayer",
        "StoneWardPlayer",
        "TransiencePlayer",
        "WarmthPlayer",
        "MalicePlayer",
        "AlignFatePlayer",
        "IdleHandsPlayer",
        "MirrorOfRefractionPlayer",
        "MetaSpellslingerPlayer",
        "BeetleSwarmPlayer",
        "BastionOfLightPlayer",
        "BloodHarvestReservationPlayer",
        "FuturePastPlayer",
        "RaiseHuskPlayer",
        "DemonMagusPlayer",
        "ChayulaClonePlayer",
        "SummonMistRavenPlayer",
        "SoulCrystalPlayer",
        "SpiritVesselPlayer",
        "SquireCompanionPlayer",
        "WerewolfPackPlayer",
        "LightlessStalkerPlayer",
        "TameBeastPlayer",
        "CovenantOfGhorrPlayer",
        "CurtainCallPlayer",
        "DancingMiragesPlayer",
        "DominatePlayer",
        "EternalMarchPlayer",
        "IntoTheShadowsPlayer",
        "EternalManaTempestPlayer",
        "SorceryWardPlayer",
        "SummonSpiritOfNgamahuPlayer",
        "TriggeredAbyssalApparitionPlayer",
        "MetaAnimusSplintersPlayer",
        "DetonatePlayer",
        "SuspendInTimePlayer",
        "BoneOfferingPlayer",
        "PainOfferingPlayer",
        "SoulOfferingPlayer",
        "ChargedflameReservationPlayer",
        "FrostflameReservationPlayer",
        "CulturalBannerKalguurPlayer",
        "MetaMirageDeadeyePlayer",
        "MirageDeadeyeSpawnPlayer",
        "BlackPowderBlitzReservationPlayer",
        "CulturalBannerVaalPlayer",
        "ArcticTombPlayer",
        "TemperWeaponPlayer",
        "BrinerotLivingLightningPlayer",
        "ShadowIllusionPlayer",
        "VoidIllusionPlayer",
        "HonourboundBladeEmpowermentPlayer",
        "CulturalBannerKaruiPlayer",
        "CulturalBannerMarakethPlayer",
        "ShadowIllusionSpawnPlayer",
        "VoidIllusionSpawnPlayer",
        "WardboundMinionsPlayer",
        "RunicReprievePlayer",
        "ApocalypsePlayer",
        "ArchonOfChayulaPlayer",
        "BloodRagePlayer",
        "BloodSacrificePlayer",
        "ContingencyPlanPlayer",
        "EmpoweredMedallionPlayer",
        "RitualSacrificePlayer",
        "BlinkSandPlayer",
        "SelfSacrificePlayer",
        "ShadowstepPlayer",
        "UnboundAvatarPlayer",
        "HolyflameLinkPlayer",
        "DemonFormPlayer",
        "AnimusExchangePlayer",
        "BlessingOfLunarisPlayer",
        "BloodstalkerPlayer",
        "StaffConsecratePlayer",
        "CovenantOfBeidatPlayer",
        "CovenantOfKtashPlayer",
        "EchoingStrikesPlayer",
        "EclipsePlayer",
        "EncaseInJadePlayer",
        "FeastOfFleshPlayer",
        "HollowShellPlayer",
        "InevitableAgonyPlayer",
        "ManaDrainPlayer",
        "MantraOfDestructionPlayer",
        "MeditatePlayer",
        "PoweredByVerisiumPlayer",
        "ReflectionPlayer",
        "CurseOfRepulsionPlayer",
        "SacredGroundPlayer",
        "ShockAndAwePlayer",
        "SlicingWindsPlayer",
        "TheStarsAnswerPlayer",
        "TimeFreezePlayer",
        "TimeSnapPlayer",
        "TriskelionCascadePlayer",
        "UnleashPlayer",
        "WitherPlayer",
        "TemporalRiftPlayer",
        "FortifyingCryPlayer",
    ]
    .into_iter()
    .chain(energy_triggers.keys().copied())
    .collect::<Vec<_>>();
    for id in [
        "VirtuousBarrierPlayer",
        "BlasphemyPlayer",
        "WarBannerPlayer",
        "DefianceBannerPlayer",
        "DreadBannerPlayer",
        "BarragePlayer",
        "ChargedStaffPlayer",
        "EmergencyReloadPlayer",
        "IceTippedArrowsPlayer",
        "PinnacleOfPowerPlayer",
        "SigilOfPowerPlayer",
        "ManaTempestPlayer",
        "RefutationPlayer",
        "SiegeOfTimePlayerTimeFreeze",
        "RainOfBladesPlayer",
        "AncestralCryPlayer",
        "InfernalCryPlayer",
        "IntimidatePlayer",
        "WhispersOfTheDamnedPlayer",
        "FerociousRoarMetaPlayer",
        "WolfLunarBlessingPlayer",
        "SummonMetaTotemSpellTotemPlayer",
        "DarkEffigyPlayer",
        "FlameEffigyPlayer",
        "IzarosPrototypePlayer",
        "IzarosPrototypePulsePlayer",
        "AssassinsMarkPlayer",
        "SnipersMarkPlayer",
        "BloodhoundsMarkPlayer",
        "FreezingMarkPlayer",
        "VoltaicMarkPlayer",
    ]
    .into_iter()
    .chain(CURSE_STATS.map(|(id, _)| id))
    .chain(AURA_STATS.map(|(id, _, _)| id))
    .chain(timing_only.iter().copied())
    {
        let skill = skills.get::<Table>(id)?;
        let set = skill.get::<Table>("statSets")?.get::<Table>(1)?;
        let kinds = skill.get::<Table>("skillTypes")?;
        supported_types.insert(id, kinds);
        let warcry = set.get::<Table>("baseFlags")?.get::<bool>("warcry")?;
        let mut flags = if warcry {
            0
        } else {
            flag.get::<u32>("Spell")? | flag.get::<u32>("Cast")?
        };
        if set.get::<Table>("baseFlags")?.get::<bool>("area")? {
            flags |= flag.get::<u32>("Area")?;
        }
        let stats = set.get::<Vec<String>>("stats")?;
        let fixed_time = stats
            .iter()
            .any(|key| key == "spell_cast_time_cannot_be_modified");
        let requires_shield = skill
            .get::<Table>("skillTypes")?
            .get::<bool>(types.get::<u32>("RequiresShield")?)?;
        let position = stats
            .iter()
            .position(|key| key == "base_skill_effect_duration");
        let mut interval = None;
        let mut duration = 0.;
        let mut limit = 0.;
        let mut curse_delay = None;
        let mut channel_stages = None;
        let mut power_per = 0.;
        let mut power_cap = 0.;
        for pair in set
            .get::<Option<Table>>("constantStats")?
            .as_ref()
            .into_iter()
            .flat_map(|rows| rows.sequence_values::<Table>())
        {
            let pair = pair?;
            match pair.get::<String>(1)?.as_str() {
                "imbue_weapon_max_exerts" => {
                    let div = set
                        .get::<Table>("statMap")?
                        .get::<Table>("imbue_weapon_max_exerts")?
                        .get::<u32>("div")?;
                    channel_stages = Some(pair.get::<u32>(2)? / div);
                }
                "curse_delay_duration_ms" => curse_delay = Some(pair.get::<f64>(2)? / 1000.),
                "base_cooldown_modifiable_repeat_interval_ms" => {
                    interval = Some(pair.get::<f64>(2)? / 1000.)
                }
                "base_skill_effect_duration" | "base_totem_duration" => {
                    duration = pair.get::<f64>(2)?
                }
                "elemental_power_elemental_damage_+%_final_per_power_charge" => {
                    pinnacle[0] = pair.get(2)?
                }
                "demon_form_spell_damage_+%_final_per_stack" => {
                    demon_damage = pair.get::<f64>(2)?
                }
                "circle_of_power_max_stages" => sigil_cap = pair.get::<u32>(2)?,
                "empower_barrage_base_number_of_barrage_repeats" => barrage[0] = pair.get(2)?,
                "empower_barrage_number_of_barrage_repeats_per_frenzy_charge" => {
                    barrage[1] = pair.get(2)?
                }
                "empower_barrage_damage_-%_final_with_repeated_projectiles" => {
                    barrage[2] = pair.get(2)?
                }
                "warcry_empowers_per_X_monster_power" => power_per = pair.get::<f64>(2)?,
                "warcry_empowers_per_X_monster_power_mp_cap" => power_cap = pair.get::<f64>(2)?,
                "base_number_of_totems_allowed" => limit = pair.get::<f64>(2)?,
                _ => (),
            }
        }
        // Item skills may only have a single level, starting above one.
        let no_cost = stats.iter().any(|key| key == "no_cost");
        let mut levels = vec![];
        let rows = skill
            .get::<Table>("levels")?
            .pairs::<usize, Table>()
            .collect::<mlua::Result<BTreeMap<_, _>>>()?;
        let first = *rows.keys().next().expect("missing utility levels");
        for (i, level) in rows {
            assert_eq!(i, first + levels.len(), "gap in levels for {id}");
            let ms = if let Some(k) = position {
                set.get::<Table>("levels")?
                    .get::<Table>(i)?
                    .get::<f64>(k + 1)?
            } else {
                duration
            };
            let cost = level
                .get::<Option<BTreeMap<String, i32>>>("cost")?
                .unwrap_or_default();
            let interval = if let Some(k) = stats
                .iter()
                .position(|s| s == "base_cooldown_modifiable_repeat_interval_ms")
            {
                Some(
                    set.get::<Table>("levels")?
                        .get::<Table>(i)?
                        .get::<f64>(k + 1)?
                        / 1000.,
                )
            } else {
                interval
            };
            // SkillStatMap adds the repeat interval to the base cooldown.
            let innate = level.get::<Option<f64>>("cooldown")?;
            let cooldown = match (innate, interval) {
                (Some(a), Some(b)) => Some(a + b),
                _ => innate.or(interval),
            };
            levels.push(json!({"cost":cost,"duration":ms/1000.,"crit":level.get::<Option<f64>>("critChance")?.unwrap_or_default(),"cooldown":cooldown,"stored":level.get::<Option<u32>>("storedUses")?.unwrap_or_default()}));
        }
        let totem_id = |skill: &Table| -> mlua::Result<usize> {
            Ok(skill.get::<Option<usize>>("skillTotemId")?.unwrap_or(
                match skill.get::<Option<usize>>("color")? {
                    Some(2) => 2,
                    Some(3) => 3,
                    _ => 1,
                },
            ))
        };
        let life = misc.get::<Table>("totemLifeMult")?;
        let pulse = if interval.is_some() && stats.iter().any(|s| s == "skill_used_by_totem") {
            Some(
                json!({"life":life.get::<f64>(totem_id(&skill)?)?,"duration":0.,"limit":0.,"cast":null}),
            )
        } else {
            None
        };
        let link = if id == "MetaMirageDeadeyePlayer" {
            let effect = linked_effects
                .get::<Table>(id)?
                .get::<String>("additionalGrantedEffectId2")?;
            assert_eq!(effect, "MirageDeadeyeSpawnPlayer");
            Some(
                json!({"id":id,"effect":effect,"label":"Summon Mirage","effect_first":true,"quality":quality(&skill)?}),
            )
        } else if matches!(
            id,
            "RainOfBladesPlayer"
                | "TemperWeaponPlayer"
                | "ChargedflameReservationPlayer"
                | "FrostflameReservationPlayer"
                | "CulturalBannerKalguurPlayer"
                | "BlackPowderBlitzReservationPlayer"
                | "CulturalBannerVaalPlayer"
                | "ArcticTombPlayer"
        ) {
            let effect = linked_effects
                .get::<Table>(id)?
                .get::<String>("additionalGrantedEffectId1")?;
            assert!(attacks.get(&effect).is_some() || result.contains_key(effect.as_str()));
            let action = skills.get::<Table>(effect.as_str())?;
            Some(
                json!({"quality":if id=="BlackPowderBlitzReservationPlayer"{quality(&action)?}else{quality(&skill)?},"id":id,"effect":effect,"effect_first":id=="BlackPowderBlitzReservationPlayer","label":action.get::<String>("name")?}),
            )
        } else if limit > 0. {
            let effect = linked_effects
                .get::<Table>(id)?
                .get::<String>("additionalGrantedEffectId1")?;
            let action = skills.get::<Table>(effect.as_str())?;
            if effect != "IzarosPrototypePulsePlayer" {
                let projectile = result.get_mut(effect.as_str()).expect("effigy projectile");
                projectile["totem"] = json!({"life":life.get::<f64>(totem_id(&action)?)?,"duration":0.,"limit":0.,"cast":null});
            }
            Some(
                json!({"quality":quality(&skill)?,"id":id,"effect":effect,"label":action.get::<String>("name")?,
              "placement":{"life":life.get::<f64>(totem_id(&skill)?)?,"duration":duration/1000.,"limit":limit,"cast":skill.get::<f64>("castTime")?}}),
            )
        } else {
            None
        };
        if id == "InfernalCryPlayer" {
            let gain_key = "infernal_cry_exerted_attack_all_damage_%_to_gain_as_fire_%";
            let gain_index = set
                .get::<Vec<String>>("stats")?
                .iter()
                .position(|k| k == gain_key)
                .expect("Infernal Cry fire gain")
                + 1;
            let quality = skill.get::<Table>("qualityStats")?.get::<Table>(1)?;
            assert_eq!(quality.get::<String>(1)?, gain_key);
            assert!(power_per > 0. && power_cap > 0.);
            for (i, row) in levels.iter_mut().enumerate() {
                row["fire"] = json!(
                    set.get::<Table>("levels")?
                        .get::<Table>(i + 1)?
                        .get::<f64>(gain_index)?
                );
            }
            result_infernal =
                json!({"power_per":power_per,"cap":power_cap,"quality":quality.get::<f64>(2)?});
        }
        match id {
            "ChargedStaffPlayer" => {
                staff_lightning = [
                    stat_column(
                        &set,
                        "charged_staff_attack_minimum_added_lightning_damage_per_stack",
                    )?,
                    stat_column(
                        &set,
                        "charged_staff_attack_maximum_added_lightning_damage_per_stack",
                    )?,
                ]
            }
            "PinnacleOfPowerPlayer" => {
                let row = skill.get::<Table>("qualityStats")?.get::<Table>(1)?;
                assert_eq!(
                    row.get::<String>(1)?,
                    "elemental_power_elemental_damage_+%_final_per_power_charge"
                );
                pinnacle[1] = row.get(2)?;
            }
            "SigilOfPowerPlayer" => {
                sigil = stat_column(&set, "circle_of_power_spell_damage_+%_final_per_stage")?
            }
            "PainOfferingPlayer" => {
                offerings[0] = stat_column(&set, "pain_offering_attack_and_cast_speed_+%")?;
                offerings[1] = stat_column(&set, "pain_offering_damage_+%")?;
            }
            "SoulOfferingPlayer" => {
                offerings[2] = stat_column(&set, "power_offering_buff_spell_damage_+%")?;
            }
            "ManaTempestPlayer" => {
                tempest = stat_column(
                    &set,
                    "non_skill_base_all_damage_%_to_gain_as_lightning_with_spells_from_buff",
                )?
            }
            _ => (),
        }
        if id == "BarragePlayer" {
            let row = skill.get::<Table>("qualityStats")?.get::<Table>(1)?;
            assert_eq!(
                row.get::<String>(1)?,
                "empower_barrage_damage_-%_final_with_repeated_projectiles"
            );
            barrage[3] = row.get(2)?;
        }
        if id == "DemonFormPlayer" {
            demon_speed = stat_column(&set, "demon_form_grants_cast_speed_+%")?;
            demon_degen = stat_column(&set, "demon_form_life_loss_per_minute_per_stack")?;
            let row = skill.get::<Table>("qualityStats")?.get::<Table>(1)?;
            assert_eq!(row.get::<String>(1)?, "demon_form_grants_cast_speed_+%");
            demon_quality = row.get::<f64>(2)?;
        }
        let weapons = skill
            .get::<Option<BTreeMap<String, bool>>>("weaponTypes")?
            .unwrap_or_default()
            .into_keys()
            .collect::<Vec<_>>();
        let mut quality_mods = vec![];
        if link.is_none()
            && (curse_delay.is_some()
                || timing_only.contains(&id)
                || matches!(
                    id,
                    "EmergencyReloadPlayer"
                        | "IceTippedArrowsPlayer"
                        | "RefutationPlayer"
                        | "ChargedStaffPlayer"
                ))
        {
            for row in skill
                .get::<Option<Table>>("qualityStats")?
                .as_ref()
                .into_iter()
                .flat_map(|t| t.sequence_values::<Table>())
            {
                let row = row?;
                let (stat, kind) = match row.get::<String>(1)?.as_str() {
                    "base_cooldown_speed_+%" => ("CooldownRecovery", "INC"),
                    "curse_effect_+%" => ("CurseEffect", "INC"),
                    "base_curse_delay_+%" => ("CurseDelay", "INC"),
                    "base_skill_effect_duration" => ("DurationMs", "BASE"),
                    "skill_effect_duration_+%" => ("Duration", "INC"),
                    "base_cast_speed_+%" => ("Speed", "INC"),
                    _ => continue,
                };
                quality_mods.push(json!([stat, kind, row.get::<f64>(2)?, 0, false]));
            }
        }
        utility.insert(id,json!({"roll":cast_rules(&skill,&set,&types)?,"meta_totem":id=="SummonMetaTotemSpellTotemPlayer","warcry_type":skill.get::<Table>("skillTypes")?.get::<bool>(types.get::<u32>("Warcry")?)?,"durations":durations(&skill,&set)?,"channel_stages":channel_stages,"no_cost":no_cost,"curse_delay":curse_delay,"detonation":detonation(&skill,&set,&types)?, "movement": movement(&skill,&set,&types)? ,"area":area(&skill,&set)?,"weapons":weapons,"fixed_time":fixed_time,"requires_shield":requires_shield,"quality":quality_mods,"timing_only":id!="DemonFormPlayer"&&timing_only.contains(&id),"first":first,"warcry":warcry,"pulse":pulse,"link":link,"time":skill.get::<f64>("castTime")?,"flags":flags,"levels":levels,"name":skill.get::<String>("name")?}));
    }
    // Capture direct modifiers without stripping a condition, multiplier
    // or keyword restriction from a more complex SkillStatMap entry.
    let direct_mod =
        lua.create_function(
            |lua,
             (name, kind, value, args): (
                String,
                String,
                mlua::Value,
                mlua::Variadic<mlua::Value>,
            )| {
                if !value.is_nil()
                    || !args.is_empty()
                    || !matches!(kind.as_str(), "BASE" | "INC" | "MORE")
                {
                    return Ok(None);
                }
                Ok(Some(lua.create_sequence_from([name, kind])?))
            },
        )?;
    let quality_map = file(lua, "SkillStatMap")?.call::<Table>((&direct_mod, &ignore, &ignore))?;
    // The extraction callbacks above return nil for rules they don't use.
    // Preserve every call here to distinguish a genuinely empty map from
    // an unrecognised effect, even for conditions and nested modifiers.
    let marker = lua.create_function(|_, _: mlua::MultiValue| Ok(true))?;
    let global_rules = file(lua, "SkillStatMap")?.call::<Table>((&marker, &marker, &marker))?;
    let support_rules = lua.create_table()?;
    for name in skill_files {
        file(lua, &format!("Skills/{name}"))?.call::<()>((
            &support_rules,
            &marker,
            &marker,
            &marker,
        ))?;
    }
    // A single gem can grant multiple attacks. Only classify a quality
    // stat as display-only after checking every distinct action's rules.
    let display_only = |id: &str, data: &Value, rows: &Table| -> mlua::Result<bool> {
        let actions = data["alternates"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|part| part["binding"][1].as_str())
            .filter(|&key| key != id);
        for action in std::iter::once(id).chain(actions) {
            if !display_only_quality(&support_rules.get::<Table>(action)?, rows, &global_rules)? {
                return Ok(false);
            }
        }
        Ok(true)
    };
    let mut display_alt_quality = BTreeMap::new();
    let mut global_quality = BTreeMap::new();
    let arrow = skills.get::<Table>("ElectrocutingArrowPlayer")?;
    let stat = "electrocuting_arrow_%_damage_gained_as_extra_lightning_on_debuffed_target";
    let arrow_quality = arrow.get::<Table>("qualityStats")?.get::<Table>(1)?;
    assert_eq!(arrow_quality.get::<String>(1)?, stat);
    let arrow_gain = [
        constant(
            &arrow.get::<Table>("statSets")?.get::<Table>(1)?,
            stat,
            "ElectrocutingArrowPlayer",
        )?,
        arrow_quality.get::<f64>(2)?,
    ];
    let mut alternate_quality = BTreeMap::new();
    for (id, data) in result.iter().map(|(&id, v)| (id, v)).chain(
        attacks
            .as_object()
            .unwrap()
            .iter()
            .map(|(id, v)| (id.as_str(), v)),
    ) {
        // Granted actions may have different support eligibility from
        // the socketed gem (for example, a trap throw and its explosion).
        if !data["binding"].is_null() {
            for part in std::iter::once(data).chain(data["alternates"].as_array().unwrap()) {
                let action = part["binding"][1].as_str().unwrap();
                let effect = skills.get::<Table>(action)?;
                if !effect.get::<bool>("cannotBeSupported")? {
                    supported_types.insert(action, effect.get::<Table>("skillTypes")?);
                }
            }
        }
        let shot = data["ammo"]["shot"].as_str().unwrap_or(id);
        let skill = skills.get::<Table>(shot)?;
        // Ammo quality is evaluated on the firing action. Only compile
        // additional effects with direct, unconditional SkillStatMap entries
        // or a stat whose conditions are evaluated by its action below.
        if let Some(rows) = skill.get::<Option<Table>>("altQualityStats")? {
            let mut effects = Vec::new();
            let mut display = false;
            let mut supported = true;
            for row in rows.sequence_values::<Table>() {
                let row = row?;
                let stat = row.get::<String>(1)?;
                // These quality effects belong to the source skill's buff
                // or debuff and remain active when another skill is selected.
                let global = match stat.as_str() {
                    "herald_of_ash_fire_damage_+%" => Some("FireDamage"),
                    "herald_of_ice_cold_damage_+%" => Some("ColdDamage"),
                    "herald_of_thunder_lightning_damage_+%" => Some("LightningDamage"),
                    "herald_of_blood_global_physical_damage_granted_+%" => Some("PhysicalDamage"),
                    "electrocuting_arrow_damage_taken_+%" => Some("ElectrocutingArrowTaken"),
                    "frozen_monsters_take_increased_damage" => Some("FrozenEnemyTaken"),
                    _ => None,
                };
                if let Some(key) = global {
                    global_quality.insert(id, (key, row.get::<f64>(2)?));
                    continue;
                }
                let local = match stat.as_str() {
                    "gem_quality_earthquake_damaging_ailment_effect_+%_final" => {
                        Some(("DamagingAilmentMagnitude", "MORE"))
                    }
                    "gem_quality_flameblast_damaging_ailment_effect_per_stage_+%_final" => {
                        Some(("DamagingAilmentPerStage", "BASE"))
                    }
                    "active_skill_projectile_damage_+%_final_for_each_remaining_chain" => {
                        Some(("ProjectileDamagePerChainRemaining", "BASE"))
                    }
                    "recover_%_maximum_life_on_cull" => Some(("LifeOnKillPercent", "BASE")),
                    "number_of_additional_forks_base" => Some(("ForkCountMax", "BASE")),
                    "active_skill_minion_attack_speed_+%_final" => {
                        Some(("LocalMinionAttackSpeed", "MORE"))
                    }
                    "base_maximum_seals_for_skill" => Some(("QualitySealCount", "BASE")),
                    "armour_break_physical_damage_%_dealt_as_armour_break"
                    | "armour_break_for_%_of_poison_damage_over_poison_duration" => {
                        Some(("QualityCanArmourBreak", "BASE"))
                    }
                    "windstorm_gain_all_damage_%_as_corresponding_element_if_empowered" => {
                        Some(("WhirlwindGainAsElement", "BASE"))
                    }
                    "active_skill_base_physical_damage_%_to_convert_to_cold" => {
                        Some(("SkillPhysicalDamageConvertToCold", "BASE"))
                    }
                    "active_skill_base_physical_damage_%_to_convert_to_fire" => {
                        Some(("SkillPhysicalDamageConvertToFire", "BASE"))
                    }
                    "active_skill_base_area_of_effect_radius" => Some(("QualityRadius", "BASE")),
                    "active_skill_base_secondary_area_of_effect_radius" => {
                        Some(("QualityRadiusSecondary", "BASE"))
                    }
                    "base_skill_effect_duration" => Some(("QualityDurationMs", "BASE")),
                    "chance_%_to_double_effect_of_removing_charges" => {
                        Some(("QualityChargeEffect", "BASE"))
                    }
                    "skill_base_oil_exposure_-_to_total_elemental_resistance" => {
                        Some(("OilExposure", "BASE"))
                    }
                    "active_skill_attack_speed_+%_final" if attacks.get(id).is_some() => {
                        Some(("Speed", "MORE"))
                    }
                    "active_skill_cast_speed_+%_final" if result.contains_key(id) => {
                        Some(("Speed", "MORE"))
                    }
                    "melee_range_+" => Some(("StrikeRange", "BASE")),
                    "active_skill_ignite_effect_+%_final" => Some(("IgniteMagnitude", "MORE")),
                    "active_skill_bleeding_effect_+%_final" => Some(("BleedMagnitude", "MORE")),
                    "damage_+%_vs_frozen_enemies" => Some(("HitDamageAgainstFrozen", "INC")),
                    "active_skill_damage_+%_final_against_heavy_stunned_enemies" => {
                        Some(("DamageAgainstHeavyStunned", "MORE"))
                    }
                    _ => None,
                };
                if let Some((key, kind)) = local {
                    effects.push(json!([key, kind, row.get::<f64>(2)?, 0, false]));
                    continue;
                }
                let Some(mapped) = quality_map.get::<Option<Table>>(stat.as_str())? else {
                    // A second, unmapped quality stat must not discard a
                    // mapped one (Living Bomb, Gladiator's Prowess).
                    let single = lua.create_sequence_from([row])?;
                    if display_only(shot, data, &single)? {
                        display = true;
                        continue;
                    }
                    supported = false;
                    break;
                };
                if mapped.raw_len() != 1 {
                    supported = false;
                    break;
                }
                let Some(entry) = mapped.get::<Option<Table>>(1)? else {
                    supported = false;
                    break;
                };
                let key = entry.get::<String>(1)?;
                let kind = entry.get::<String>(2)?;
                if !matches!(
                    key.as_str(),
                    "AreaOfEffect"
                        | "Damage"
                        | "PhysicalDamage"
                        | "FireDamage"
                        | "ColdDamage"
                        | "LightningDamage"
                        | "ChaosDamage"
                        | "DamageGainAsCold"
                        | "DamageGainAsLightning"
                        | "DamageGainAsFire"
                        | "DamageGainAsChaos"
                        | "PhysicalDamageGainAsFire"
                        | "CritChance"
                        | "ProjectileCount"
                        | "ChainCountMax"
                        | "Duration"
                        | "CooldownRecovery"
                        | "EnemyShockMagnitude"
                        | "EnemyChillMagnitude"
                        | "EnemyFreezeDuration"
                        | "EnemyHeavyStunBuildup"
                        | "EnemyFreezeBuildup"
                        | "EnemyImmobilisationBuildup"
                        | "EnemyPoisonDuration"
                        | "AdditionalChargeChance"
                        | "PerfectTiming"
                        | "MovementSpeedPenalty"
                        | "IceCrystalLife"
                        | "LightningLuckyHitsChance"
                        | "ActiveTotemLimit"
                        | "AftershockChance"
                ) {
                    supported = false;
                    break;
                }
                effects.push(json!([key, kind, row.get::<f64>(2)?, 0, false]));
            }
            if supported && (display || !effects.is_empty()) {
                if display {
                    display_alt_quality.insert(id, skill.get::<String>("name")?);
                }
                alternate_quality.insert(id, effects);
            }
        }
        if !skill.get::<bool>("cannotBeSupported")? {
            supported_types.insert(id, skill.get::<Table>("skillTypes")?);
        }
    }
    let mut mirage = None;
    // A proxy gem supplies both an action and a support. Its
    // skill-type expression decides which other gems can be socketed.
    for (id, support) in [
        (
            "SummonMetaTotemSpellTotemPlayer",
            "SupportMetaTotemSpellTotemPlayer",
        ),
        (
            "AncestralWarriorTotemPlayer",
            "SupportAncestralWarriorTotemPlayer",
        ),
        ("MetaMortarCannonPlayer", "SupportMortarCannonPlayer"),
        ("MetaMirageDeadeyePlayer", "SupportMirageDeadeyePlayer"),
    ] {
        let skill = skills.get::<Table>(id)?;
        let set = skill.get::<Table>("statSets")?.get::<Table>(1)?;
        let link = skills.get::<Table>(support)?;
        let linked = link.get::<Table>("statSets")?.get::<Table>(1)?;
        let required = link.get::<Table>("requireSkillTypes")?;
        let excluded = link.get::<Table>("excludeSkillTypes")?;
        let mut eligible = Vec::new();
        for (&key, kinds) in &supported_types {
            if matches_types(&required, kinds, None, operators)?
                && !matches_types(&excluded, kinds, None, operators)?
            {
                eligible.push(key);
            }
        }
        if id == "MetaMirageDeadeyePlayer" {
            mirage = Some(
                json!({"grants":link.get::<Vec<u32>>("addSkillTypes")?,"eligible":eligible,"damage":constant(&linked,"support_lingering_mirage_damage_+%_final",support)?}),
            );
            continue;
        }
        let life = misc
            .get::<Table>("totemLifeMult")?
            .get::<f64>(skill.get::<Option<usize>>("skillTotemId")?.unwrap_or(1))?;
        let quality = skill.get::<Table>("qualityStats")?.get::<Table>(1)?;
        let duration_quality = if quality.get::<String>(1)? == "base_totem_duration" {
            quality.get::<f64>(2)? / 1000.
        } else {
            0.
        };
        let duration = constant(&set, "base_totem_duration", id)? / 1000.;
        let fixed = id == "AncestralWarriorTotemPlayer";
        let mortar = id == "MetaMortarCannonPlayer";
        let (limits, speed, damage, cooldown) = if fixed {
            (
                vec![constant(&set, "non_modifiable_totem_limit", id)?],
                0.,
                0.,
                0.,
            )
        } else if mortar {
            (
                vec![constant(&set, "base_number_of_totems_allowed", id)?],
                constant(
                    &linked,
                    "support_grenade_ballista_attack_speed_+%_final",
                    support,
                )?,
                constant(&linked, "support_grenade_ballista_damage_+%_final", support)?,
                constant(&linked, "base_cooldown_speed_+%", support)?,
            )
        } else {
            (
                stat_column(&set, "base_number_of_totems_allowed")?,
                constant(&linked, "support_spell_totem_cast_speed_+%_final", support)?,
                0.,
                0.,
            )
        };
        meta_totems.insert(id,json!({"grants":link.get::<Vec<u32>>("addSkillTypes")?,"eligible":eligible,"limits":limits,"fixed":fixed,"damage":damage,"cooldown":cooldown,"duration_quality":duration_quality,"speed":speed,
            "data":{"life":life,"duration":duration,"limit":0.,"cast":skill.get::<f64>("castTime")?}}));
    }
    let mut action_types = BTreeMap::new();
    for (&id, types) in &supported_types {
        action_types.insert(id, enabled_types(types)?);
    }
    let mut sibling_types = BTreeMap::<&str, Vec<Vec<u32>>>::new();
    for &source in supported_types.keys() {
        let Some(gem) = linked_effects.get::<Option<Table>>(source)? else {
            continue;
        };
        let mut index = 1;
        while let Some(effect) =
            gem.get::<Option<String>>(format!("additionalGrantedEffectId{index}"))?
        {
            index += 1;
            let Some(skill) = skills.get::<Option<Table>>(effect)? else {
                continue;
            };
            if skill.get::<bool>("support")? || skill.get::<bool>("cannotBeSupported")? {
                continue;
            }
            if let Some(types) = skill.get::<Option<Table>>("skillTypes")? {
                let mut values = Vec::new();
                for entry in types.pairs::<u32, bool>() {
                    let (key, on) = entry?;
                    if on {
                        values.push(key);
                    }
                }
                sibling_types.entry(source).or_default().push(values);
            }
        }
    }
    let mut supports = BTreeMap::new();
    let reservations = reservations(lua, &skills, &types, operators, misc, linked_effects)?;
    let implemented = [
        "SupportDeadlyHeraldsPlayer",
        "SupportDiallasDesirePlayer",
        "SupportAtzirisCommunionPlayer",
        "SupportClarityPlayer",
        "SupportClarityPlayerTwo",
        "SupportVitalityPlayer",
        "SupportVitalityPlayerTwo",
        "SupportTacatisIrePlayer",
        "SupportEnergyShieldOnShockKillPlayer",
        "SupportIntenseAgonyPlayer",
        "SupportUnerringPowerPlayer",
        "SupportGlacierPlayer",
        "SupportIciclePlayer",
        "SupportRunicExtractionPlayer",
        "SupportEshsProwess",
        "SupportPrototypeSeventeenPlayer",
        "SupportUhtredsConstellation",
        "SupportTulsAvalanche",
        "SupportArmourDemolisherPlayer",
        "SupportArmourDemolisherPlayerTwo",
        "SupportAmbrosiaPlayer",
        "SupportAmbrosiaPlayerTwo",
        "SupportConcoctPlayer",
        "SupportConcoctPlayerTwo",
        "SupportChargeProfusionPlayer",
        "SupportChargeProfusionPlayerTwo",
        "SupportHeightenedChargesPlayer",
        "SupportDrainedAilmentPlayer",
        "SupportArmsLengthPlayer",
        "SupportKnockbackPlayer",
        "SupportCommiseratePlayer",
        "SupportBlazingCriticalPlayer",
        "SupportIncisionPlayer",
        "SupportIceBitePlayer",
        "SupportIceBitePlayerTwo",
        "SupportInnervatePlayer",
        "SupportEmbitterPlayer",
        "SupportExecratePlayer",
        "SupportFerocityPlayer",
        "SupportCracklingBarrierPlayer",
        "SupportConcussiveRunesPlayer",
        "SupportGambleshotPlayer",
        "SupportOisinsOathPlayer",
        "SupportRigwaldsFerocityPlayer",
        "SupportStoicismPlayer",
        "SupportStoicismPlayerTwo",
        "SupportVilentasPropulsionPlayer",
        "SupportAdhesiveGrenadesPlayer",
        "SupportAdhesiveGrenadesPlayerTwo",
        "SupportAftershockChancePlayer",
        "SupportAftershockChancePlayerTwo",
        "SupportArakaalisLustPlayer",
        "SupportAutoReloadPlayer",
        "SupportBlindsidePlayer",
        "SupportInterludePlayer",
        "SupportInterludePlayerTwo",
        "SupportInterludePlayerThree",
        "SupportSelflessRemnantsPlayer",
        "SupportBlindPlayer",
        "SupportBlindPlayerTwo",
        "SupportRagingCryPlayer",
        "SupportRakiatasFlowPlayer",
        "SupportCrescendoPlayerTwo",
        "SupportCrescendoPlayerThree",
        "SupportBurgeonPlayer",
        "SupportBurgeonPlayerTwo",
        "SupportChargeInhibitionPlayer",
        "SupportCulminationPlayer",
        "SupportCulminationPlayerTwo",
        "SupportDauntlessPlayer",
        "SupportRearmPlayer",
        "SupportRearmPlayerTwo",
        "SupportHardyTotemsPlayer",
        "SupportHardyTotemsPlayerTwo",
        "SupportHardyTotemsPlayerThree",
        "SupportUrgentTotemsPlayer",
        "SupportUrgentTotemsPlayerTwo",
        "SupportUrgentTotemsPlayerThree",
        "SupportCloseCombatPlayer",
        "SupportCloseCombatPlayerTwo",
        "SupportFarCombatPlayer",
        "SupportFarCombatPlayerTwo",
        "SupportMultishotPlayer",
        "SupportMultishotPlayerTwo",
        "SupportNovaProjectilesPlayer",
        "SupportNovaProjectilesTwoPlayer",
        "SupportRagePlayer",
        "SupportRagePlayerTwo",
        "SupportRagePlayerThree",
        "SupportRageforgedPlayer",
        "SupportRageforgedPlayerTwo",
        "SupportMeleePhysicalDamagePlayer",
        "SupportHourglassPlayer",
        "SupportMobilityPlayer",
        "SupportDeliberationPlayer",
        "SupportExecutePlayer",
        "SupportExecutePlayerTwo",
        "SupportExecutePlayerThree",
        "CompressedDurationSupportPlayer",
        "CompressedDurationSupportPlayerTwo",
        "ProlongedDurationSupportPlayer",
        "ProlongedDurationSupportPlayerTwo",
        "SupportFirePenetrationPlayerTwo",
        "SupportEfficiencyPlayer",
        "SupportEfficiencyPlayerTwo",
        "SupportIgniteDurationPlayer",
        "SupportIgniteDurationPlayerTwo",
        "SupportWitheringTouchPlayer",
        "SupportIgnitePlayer",
        "SupportIgnitePlayerTwo",
        "SupportIgnitePlayerThree",
        "SupportDeadlyIgnitesPlayer",
        "SupportDeadlyIgnitesPlayerTwo",
        "SupportDeadlyIgnitesPlayerThree",
        "SupportProjectileDecelerationPlayer",
        "SupportProjectileDecelerationPlayerTwo",
        "SupportShockPlayer",
        "SupportLastingShockPlayer",
        "SupportElementalArmamentPlayer",
        "SupportElementalArmamentPlayerTwo",
        "SupportCooldownRecoveryPlayer",
        "SupportCooldownRecoveryPlayerTwo",
        "SupportPayloadPlayer",
        "SupportLongFusePlayer",
        "SupportLongFusePlayerTwo",
        "SupportPlannedFusePlayer",
        "SupportShortFusePlayer",
        "SupportShortFusePlayerTwo",
        "SupportEscalatingPoisonPlayer",
        "SupportAcrimonyPlayer",
        "SupportSwiftAfflictionPlayer",
        "SupportSwiftAfflictionPlayerTwo",
        "SupportSwiftAfflictionPlayerThree",
        "SupportFocusedCursePlayer",
        "SupportBloodCoatingPlayer",
        "SupportScouringFlamePlayer",
        "SupportRunicInfusionPlayer",
        "SupportOlrothsHubrisPlayer",
        "SupportFreshClipPlayer",
        "SupportFreshClipPlayerTwo",
        "SupportLifeLeechPlayer",
        "SupportLifeLeechPlayerTwo",
        "SupportLifeLeechPlayerThree",
        "SupportManaLeechPlayer",
        "SupportCullingStrikePlayer",
        "SupportCullingStrikePlayerTwo",
        "SupportDecayPlayer",
        "SupportPoisonPlayer",
        "SupportPoisonPlayerTwo",
        "SupportBleedPlayer",
        "SupportBleedPlayerTwo",
        "SupportBleedPlayerThree",
        "SupportDeadlyPoisonPlayer",
        "SupportDeadlyPoisonPlayerTwo",
        "SupportAddedFireDamagePlayer",
        "SupportAddedLightningDamagePlayer",
        "SupportAddedChaosDamagePlayer",
        "SupportAddedColdDamagePlayer",
        "SupportBrutalityPlayer",
        "SupportBrutalityPlayerTwo",
        "SupportBrutalityPlayerThree",
        "SupportHeftPlayer",
        "SupportAtzirisImpatiencePlayer",
        "SupportClashPlayer",
        "SupportDelayedReactionPlayer",
        "SupportKaomsMadnessPlayer",
        "SupportMomentumPlayer",
        "SupportOverextendPlayer",
        "SupportPursuitPlayer",
        "SupportPursuitPlayerTwo",
        "SupportPursuitPlayerThree",
        "SupportRetreatPlayer",
        "SupportRetreatPlayerTwo",
        "SupportRetreatPlayerThree",
        "SupportTempestuousTempoPlayer",
        "SupportUpheavalPlayerTwo",
        "SupportRapidCastingPlayerThree",
        "SupportUpheavalPlayer",
        "SupportGarukhansResolvePlayer",
        "SupportExcisePlayer",
        "SupportInevitableCriticalsPlayer",
        "SupportInevitableCriticalsPlayerTwo",
        "SupportAtaluiBloodlettingPlayer",
        "SupportBloodMagicPlayer",
        "SupportPinpointCriticalPlayer",
        "SupportInfusionInhibitionPlayer",
        "SupportZerphisLegacyPlayer",
        "SupportBreachlordsAmalgam",
        "SupportVruunsInevitability",
        "SupportFrenziedRipostePlayer",
        "SupportStyrnsFerocity",
        "SupportStyrnsMountain",
        "SupportBreachlordsRift",
        "SupportEmpoweredCullPlayer",
        "SupportMorganasTempestPlayer",
        "SupportVoranasSiege",
        "SupportConcentratedAreaPlayer",
        "SupportMagnifiedAreaPlayer",
        "SupportMagnifiedAreaPlayerTwo",
        "SupportLightningMasteryPlayer",
        "SupportFireMasteryPlayer",
        "SupportUhtredExodusPlayer",
        "SupportUhtredOmenPlayer",
        "SupportUhtredAuguryPlayer",
        "SupportColdMasteryPlayer",
        "SupportPhysicalMasteryPlayer",
        "SupportAtzirisAllurePlayer",
        "SupportChaosMasteryPlayer",
        "SupportElementalPenetrationPlayer",
        "SupportRapidAttacksPlayerThree",
        "SupportCombatReloadPlayer",
        "SupportTasaliosRhythmPlayer",
        "SupportExpansePlayer",
        "SupportOverreachPlayer",
        "SupportRitualisticCursePlayer",
        "SupportCurseEffectPlayer",
        "SupportExpandPlayer",
        "SupportUnleashPlayer",
        "SupportSalvoPlayer",
        "SupportDanseMacabrePlayer",
        "SupportSacrificalOfferingPlayer",
        "SupportKulemaksDominionPlayer",
        "SupportChaoticFreezePlayer",
        "SupportFreezeforkPlayer",
        "SupportSevirasMalicePlayer",
        "SupportStormchainPlayer",
        "SupportFlamepiercePlayer",
        "SupportEscalatingTotemsPlayer",
        "SupportZarokhsRevoltPlayer",
        "SupportPietysMercyPlayer",
        "SupportChainPlayer",
        "SupportChainPlayerTwo",
        "SupportChainPlayerThree",
        "SupportForkPlayer",
        "SupportPiercePlayer",
        "SupportPiercePlayerTwo",
        "SupportPiercePlayerThree",
        "SupportProjectileAccelerationPlayer",
        "SupportProjectileAccelerationPlayerTwo",
        "SupportProjectileAccelerationPlayerThree",
        "SupportTulsStillnessPlayer",
        "SupportUulNetolsEmbracePlayer",
        "SupportXophsPyrePlayer",
        "SupportEshsRadiancePlayer",
        "SupportExtractionPlayer",
        "SupportRicochetPlayer",
        "SupportRicochetPlayerTwo",
        "SupportWildshardsPlayer",
        "SupportWildshardsPlayerTwo",
        "SupportNimbleReloadPlayer",
        "SupportStreamlinedRoundsPlayer",
        "SupportDoubleBarrelPlayer",
        "SupportDoubleBarrelPlayerTwo",
        "SupportDoubleBarrelPlayerThree",
        "SupportAmmoConservationPlayer",
        "SupportAmmoConservationPlayerTwo",
        "SupportAmmoConservationPlayerThree",
        "SupportRapidAttacksPlayer",
        "SupportRapidAttacksPlayerTwo",
        "SupportFreezePlayer",
        "SupportElectrocutePlayer",
        "SupportPinPlayer",
        "SupportPinPlayerTwo",
        "SupportPinPlayerThree",
        "SupportBrinkPlayer",
        "SupportBrinkPlayerTwo",
        "SupportLifeOnCullPlayer",
        "SupportReinforcedTotemsPlayer",
        "SupportReinforcedTotemsPlayerTwo",
        "RuthlessSupportPlayer",
        "SupportStunPlayer",
        "SupportStunPlayerTwo",
        "SupportStunPlayerThree",
        "SupportRapidCastingPlayer",
        "SupportRapidCastingPlayerTwo",
        "SupportConsideredCastingPlayer",
        "SupportControlledDestructionPlayer",
        "SupportElementalFocusPlayer",
        "SupportIncreasedCriticalDamagePlayer",
        "SupportDeepCutsPlayer",
        "SupportDeepCutsPlayerTwo",
        "SupportWallFortressPlayer",
        "SupportWallFortressPlayerTwo",
        "SupportBitingFrostPlayer",
        "SupportBitingFrostPlayerTwo",
        "SupportImmolatePlayer",
        "SupportHitAndRunPlayer",
        "SupportSecondWindPlayer",
        "SupportSecondWindPlayerTwo",
        "SupportSecondWindPlayerThree",
        "SupportCalculatedTrapsPlayer",
        "SupportSpellCascadePlayer",
        "SupportSpellEchoPlayer",
        "SupportZarokhsRefrainPlayer",
        "SupportIncreaseLimitPlayer",
        "SupportIncreaseLimitPlayerTwo",
        "SupportWindowOfOpportunityPlayer",
        "SupportWindowOfOpportunityPlayerTwo",
        "SupportColdExposurePlayer",
        "SupportFireExposurePlayer",
        "SupportLightningExposurePlayer",
        "SupportPotentExposurePlayer",
        "SupportExposingCryPlayer",
        "SupportMinionPactPlayer",
        "SupportMinionPactPlayerTwo",
        "SupportAdmixturePlayer",
        "SupportPoisonPlayerThree",
        "SupportBleedPlayerFour",
        "SupportBloodlustPlayer",
        "SupportExploitWeaknessPlayer",
        "SupportChargedShotsPlayer",
        "SupportChargedShotsPlayerTwo",
        "SupportDerangePlayer",
        "SupportOverchargeTwoPlayer",
        "SupportOverchargePlayer",
        "SupportLastingFrostPlayer",
        "SupportHeightenedAccuracyPlayer",
        "SupportHeightenedAccuracyPlayerTwo",
        "SupportOpenWoundPlayer",
        "SupportOpenWoundPlayerTwo",
        "FistOfWarSupportPlayer",
        "FistOfWarSupportPlayerTwo",
        "FistOfWarSupportPlayerThree",
        "SupportAncestralCallPlayer",
        "SupportAncestralCallPlayerTwo",
        "SupportFrostfirePlayer",
        "SupportZenithPlayer",
        "SupportZenithPlayerTwo",
        "SupportElementalArmamentPlayerThree",
        "SupportDefyPlayer",
        "SupportDefyPlayerTwo",
        "SupportHyrrisDrawPlayer",
    ];
    let mut display_quality = BTreeMap::new();
    for (id, data) in result.iter().map(|(&id, v)| (id, v)).chain(
        attacks
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.as_str(), v)),
    ) {
        if data["quality"].is_null()
            && data["ammo"].is_null()
            && let Some(skill) = support_rules.get::<Option<Table>>(id)?
            && let Some(rows) = skill.get::<Option<Table>>("qualityStats")?
            && display_only(id, data, &rows)?
        {
            display_quality.insert(id, skill.get::<String>("name")?);
        }
    }
    // Some exported support stats are display-only in the pinned calculator.
    // Preserve type grants, colour, family and cost after checking both stat
    // maps. Never infer a damage modifier from the game's description.
    let candidates = gems
        .iter()
        .filter(|g| g["kind"] == "Support")
        .filter_map(|g| g["skill"].as_str())
        .filter(|id| !implemented.contains(id));
    for id in implemented.iter().copied().chain(candidates) {
        let granted = support_actions.get(id);
        // These supports supply an actor buff through the reservation pass.
        // They still need link compatibility, colour and cost on the main skill.
        let actor_buff = !reservations["supports"][id]["linked_buff"].is_null();
        let link_only = !actor_buff && !implemented.contains(&id) && granted.is_none();
        if link_only
            && (id.is_empty()
                || !skills.contains_key(id)?
                || linked_effects.contains_key(id)?
                || supports.contains_key(id))
        {
            continue;
        }

        let support = skills.get::<Table>(id)?;
        if link_only && !unmapped_support(&support_rules.get::<Table>(id)?, &global_rules)? {
            continue;
        }
        let set = support.get::<Table>("statSets")?.get::<Table>(1)?;
        let family = match support.get::<Option<Table>>("gemFamily")? {
            Some(family) => family.get::<String>(1)?,
            None => id.to_owned(),
        };
        let cost = support
            .get::<Table>("levels")?
            .get::<Table>(1)?
            .get::<Option<f64>>("manaMultiplier")?
            .unwrap_or(0.);
        let support_level = support.get::<Table>("levels")?.get::<Table>(1)?;
        let cooldown = support_level.get::<Option<f64>>("cooldown")?;
        let stored = support_level.get::<Option<u32>>("storedUses")?;
        let mut modifier_types = vec![];
        let mut mods = vec![];
        let mut level_bonus = 0;
        let mut quality_bonus = 0;
        let mut required_links = None;
        let mut unmapped = if link_only {
            Some((
                support.get::<String>("name")?,
                "PoB has no calculation mapping for this effect. Skill types, colour and cost are included.",
            ))
        } else {
            None
        };
        if !link_only && !actor_buff {
            for entry in set
                .get::<Option<Table>>("constantStats")?
                .as_ref()
                .into_iter()
                .flat_map(|t| t.sequence_values::<Table>())
            {
                let stat = entry?;
                let mut value = stat.get::<f64>(2)?;
                let (key, kind) = match stat.get::<String>(1)?.as_str() {
                    "return_%_of_maximum_mana_as_lightning_damage_to_attacker_while_channelling" => {
                        ("CracklingBarrier", "BASE")
                    }
                    "critical_strike_chance_+%_per_5_rage" => ("CritPerFiveRage", "BASE"),
                    "lose_%_of_maximum_rage_on_dealing_critical_strike" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Critical chance uses configured Rage. Rage loss on critical strikes is unavailable.",
                        ));
                        continue;
                    }
                    "create_verisium_remmant_on_kill_enemy_%" | "base_remnant_duration_ms" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Ward cost is included. Remnant creation and duration are unavailable.",
                        ));
                        continue;
                    }
                    "skill_gain_seal_every_x_hits_blocked" | "skill_echoes_per_seal_broken" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "PoB counts seals but omits seal gain on block and echoes per seal.",
                        ));
                        continue;
                    }
                    "support_uhtred_damage_+%_final_per_different_cooldown_skill_in_last_8_seconds"
                    | "added_cooldown_count_if_not_instant" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Cooldown recovery and cost are included. Extra uses and damage from recent skills are unavailable.",
                        ));
                        continue;
                    }
                    "support_crescendo_non_final_strike_attack_speed_+%" => {
                        ("NonFinalStrikeSpeed", "INC")
                    }
                    // Life conversion is applied to the group's reservation.
                    "skill_reserves_X_life_permyriad_per_spirit_instead_of_spirit" => continue,
                    // Resolved on the remnant source, not on the hit.
                    "remnant_effect_+%" | "remnant_delay_X_ms" => continue,
                    "blind_effect_+%" => ("LinkedBlindEffect", "INC"),
                    "faster_poison_%_per_current_rage" => ("PoisonFasterPerRage", "BASE"),
                    "support_recover_%_maximum_energy_shield_killing_shocked_enemies" => {
                        ("ShieldOnShockedKillPercent", "BASE")
                    }
                    "support_chaotic_assassination_damage_over_time_+%_final_against_full_life_enemies" => {
                        ("DotAgainstFullLife", "MORE")
                    }
                    "support_chaotic_assassination_skill_effect_duration_+%_final" => {
                        ("Duration", "MORE")
                    }
                    "support_discount_skill_cost_+%_final_if_empowered" => {
                        ("EmpoweredCost", "MORE")
                    }
                    "support_discount_accuracy_rating_+%_final_if_empowered" => {
                        ("EmpoweredAccuracy", "MORE")
                    }
                    "recover_%_maximum_life_on_cull" => ("LifeOnKillPercent", "BASE"),
                    // PoB stores these on the skill, but CalcDefence reads
                    // totem resistances from the actor's modifier database.
                    "totem_elemental_resistance_%"
                    | "totem_maximum_all_elemental_resistances_%" => continue,
                    "support_ruthless_big_hit_max_count" => ("RuthlessBlowMaxCount", "BASE"),
                    "support_ruthless_big_hit_stun_damage_+%_final" => {
                        ("RuthlessBlowStunMultiplier", "BASE")
                    }
                    "support_corrupting_cry_area_of_effect_+%_final" => ("AreaOfEffect", "MORE"),
                    "support_corrupting_cry_%_life_cost_per_supported_skill_trigger_or_use_recently_up_to_30%"
                    | "support_impending_doom_curse_duration_+%_final"
                    | "vicious_hex_explosion_delay_ms_maximum"
                    | "support_%_chance_to_trigger_forward_sword_on_attack_hit"
                    | "support_%_chance_trigger_flesh_chunks_on_applying_bleed"
                    | "support_%_chance_trigger_flesh_chunks_on_slice"
                    | "support_%_chance_trigger_flesh_chunks_on_windblade_stack_hit"
                    | "support_trigger_buried_blade_on_hit_%"
                    | "support_trigger_buried_blade_on_hit_base_minimum_interval_ms"
                    | "support_lundaras_gale_base_repeat_interval_ms"
                    | "consume_shock_or_electrocute_of_X_enemies_to_trigger_shocking_rift"
                    | "grounding_shocks_chance_%_to_create_orb_on_shocking_enemy"
                    | "support_%_chance_to_trigger_deadly_current_on_shock_or_electrocute"
                    | "support_on_power_charge_gain_next_X_spells_trigger_charged_spark_on_use"
                    | "try_consuming_shock_or_electrocute_to_trigger_shocking_rift_in_radius_on_hit"
                    | "support_volcanic_eruption_%_chance_to_trigger_vs_ignited_enemies"
                    | "chance_to_trigger_fiery_death_on_ignited_enemy_death_%" => continue,
                    "offering_spells_effect_+%"
                    | "offering_spells_effect_+%_if_consumed_additional_skeleton" => {
                        ("OfferingEffect", "INC")
                    }
                    "support_danse_macabre_offering_skill_damage_+%_final_if_consumed_additional_skeleton"
                    | "support_ablation_offering_skill_damage_+%_final" => ("Damage", "MORE"),
                    "cascadeable_offering_support_offering_casted_spell_damage_+%_final" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Spells repeated by offerings are unavailable.",
                        ));
                        continue;
                    }
                    "freezefork_minimum_added_cold_damage_if_forked_from_frozen_enemy"
                    | "freezefork_maximum_added_cold_damage_if_forked_from_frozen_enemy"
                    | "flamepierce_minimum_added_fire_damage_if_pierced_ignited_enemy"
                    | "flamepierce_maximum_added_fire_damage_if_pierced_ignited_enemy" => continue,
                    "consume_freeze_on_hit_to_inflict_corrupted_blood_%_damage_dealt" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Freeze is prevented. Damage from Corrupted Blood is unavailable.",
                        ));
                        continue;
                    }
                    "curse_area_of_effect_+%" => ("AreaOfEffect", "INC"),
                    "curse_effect_+%" => ("CurseEffect", "INC"),
                    "support_swift_affliction_non_ailment_damage_over_time_+%_final_if_duration_below_1_second" => {
                        ("ShortDurationDot", "MORE")
                    }
                    "support_focus_curse_curse_delay_+%_final"
                    | "support_ritual_curse_curse_delay_+%_final" => ("CurseDelay", "MORE"),
                    "support_reach_accuracy_within_2m_+%_final" => ("CloseAccuracy", "MORE"),
                    "crossbow_load_x_bolts_on_dodge" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "PoB omits the extra bolts, dodge reloads and manual reload restriction for this link.",
                        ));
                        continue;
                    }
                    "gain_X_tasalios_perfection_on_perfect_timing" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "The timing window is included. Perfection on perfect timing is unavailable.",
                        ));
                        continue;
                    }
                    "support_glacier_ice_crystal_maximum_life_+%_final"
                    | "support_icicle_ice_crystal_maximum_life_+%_final" => {
                        ("IceCrystalLife", "MORE")
                    }
                    "base_maximum_seals_for_skill" => ("SealCount", "BASE"),
                    "base_skill_seal_gain_interval_ms"
                    | "skill_additional_projectiles_per_seal_broken" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "PoB counts Salvo seals but leaves the interval at zero and omits extra projectiles.",
                        ));
                        continue;
                    }
                    "totem_duration_+%" => ("TotemDuration", "INC"),
                    "totem_skill_skill_speed_+%_per_second_of_totem_current_lifetime_up_to_cap"
                    | "totem_skill_skill_speed_+%_from_totem_current_lifetime_cap" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Totem duration is included. Speed from time spent alive is unavailable.",
                        ));
                        continue;
                    }
                    "support_%_of_total_cast_time_as_base_skill_seal_gain_interval" => {
                        ("SealGainFrequency", "BASE")
                    }
                    "skill_area_of_effect_+%_per_broken_seal" => {
                        mods.push(json!(["AreaSeal", "BASE", 1, 0, false]));
                        ("SealRepeatPenalty", "MORE")
                    }
                    "support_spell_rapid_fire_repeat_use_damage_+%_final" => {
                        mods.push(json!(["DamageSeal", "BASE", 1, 0, false]));
                        ("SealRepeatPenalty", "MORE")
                    }
                    "skill_rapid_fire_repeats_per_broken_seal" if value == 1. => continue,
                    "base_skill_gain_es_cost_%_of_mana_cost" => {
                        ("ManaCostAsEnergyShieldCost", "BASE")
                    }
                    "support_derange_damage_over_time_+%_final" => {
                        mods.push(json!([
                            "Damage",
                            "MORE",
                            value,
                            flag.get::<u32>("Dot")?,
                            false
                        ]));
                        continue;
                    }
                    "support_additional_accurary_rating_+%_final" => ("Accuracy", "MORE"),
                    "shock_effect_+%" => ("EnemyShockMagnitude", "INC"),
                    "freeze_duration_+%" => ("EnemyFreezeDuration", "INC"),
                    "base_bleed_duration_+%" => ("EnemyBleedDuration", "INC"),
                    "support_physical_damage_taken_while_bleeding_+%" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Physical damage taken while bleeding is absent from the reference calculation.",
                        ));
                        continue;
                    }
                    "support_ancestral_slam_big_hit_max_count" if value == 1. => continue,
                    "ancestral_slam_interval_duration" => {
                        value /= 1000.;
                        ("FistOfWarCooldown", "BASE")
                    }
                    "ancestral_call_spirit_strike_interval_ms" => {
                        value /= 1000.;
                        ("AncestralCallCooldown", "BASE")
                    }
                    "maximum_critical_strike_chance_is_%_from_support_garukhans_resolve" => {
                        ("CritChanceCap", "BASE")
                    }
                    "support_combo_finisher_required_number_of_combo_stacks" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Combo requirements are excluded from attack frequency.",
                        ));
                        continue;
                    }
                    "support_crit_cooldown_crit_chance_+%_final" => ("CritChance", "MORE"),
                    "support_inevitable_criticals_critical_strike_chance_+%_per_second" => {
                        ("CritChancePerSecond", "BASE")
                    }
                    "support_inevitable_criticals_critical_strike_chance_+%_cap" => {
                        ("CritChancePerSecondCap", "BASE")
                    }
                    "support_inevitable_criticals_critical_strike_multiplier_+%_final_per_second" => {
                        ("CritBonusPerSecond", "BASE")
                    }
                    "support_inevitable_criticals_critical_strike_multiplier_+%_final_cap" => {
                        ("CritBonusPerSecondCap", "BASE")
                    }
                    "support_melee_damage_+%_final_vs_higher_percent_life_target" => {
                        ("ClashHigher", "BASE")
                    }
                    "support_melee_damage_+%_final_vs_lower_percent_life_target" => {
                        ("ClashLower", "BASE")
                    }
                    "support_momentum_distance_travelled_to_gain_momentum" => continue,
                    "support_momnetum_damage_+%_final_with_momentum" => ("MomentumDamage", "BASE"),
                    "support_elemental_damage_+%_final_per_different_elemental_skill_used_in_the_past_8_seconds" => {
                        ("DamagePerRecentElement", "BASE")
                    }
                    "support_cast_speed_+%_per_num_unique_spells_cast_in_last_8_seconds" => {
                        mods.push(json!([
                            "SpeedPerRecentSpell",
                            "BASE",
                            value,
                            flag.get::<u32>("Cast")?,
                            false
                        ]));
                        continue;
                    }
                    "support_advancing_assault_melee_damage_+%_final_if_projectile_attack_damage_hit_in_past_8_seconds"
                    | "support_advancing_assault_melee_damage_+%_final_if_projectile_attack_damage_hit_in_past_4_seconds" =>
                    {
                        mods.push(json!([
                            "MeleeAfterProjectile",
                            "BASE",
                            value,
                            flag.get::<u32>("Melee")?,
                            false
                        ]));
                        continue;
                    }
                    "support_retreating_assault_projectile_damage_+%_final_if_melee_hit_in_past_8_seconds"
                    | "support_retreating_assault_projectile_damage_+%_final_if_melee_hit_in_past_4_seconds" =>
                    {
                        mods.push(json!([
                            "ProjectileAfterMelee",
                            "BASE",
                            value,
                            flag.get::<u32>("Projectile")?,
                            false
                        ]));
                        continue;
                    }
                    key @ ("support_advancing_assault_projectile_damage_+%_final"
                    | "support_retreating_assault_melee_damage_+%_final"
                    | "support_additional_fissures_damage_+%_final") => {
                        let mask = if key.contains("advancing") {
                            "Projectile"
                        } else if key.contains("retreating") {
                            "Melee"
                        } else {
                            "Hit"
                        };
                        mods.push(json!([
                            "Damage",
                            "MORE",
                            value,
                            flag.get::<u32>(mask)?,
                            false
                        ]));
                        continue;
                    }
                    "support_additional_fissures_skill_speed_+%_final" => ("Speed", "MORE"),
                    "support_overextend_critical_strike_multiplier_+%_final" => {
                        ("CritMultiplier", "MORE")
                    }
                    "support_sunblast_hazard_hazard_damage_+%_final" => ("Damage", "MORE"),
                    "support_upheaval_area_of_effect_+%_final"
                    | "support_concentrated_effect_skill_area_of_effect_+%_final"
                    | "support_spell_cascade_area_of_effect_+%_final" => ("AreaOfEffect", "MORE"),
                    "base_skill_area_of_effect_+%" => ("AreaOfEffect", "INC"),
                    key @ ("base_number_of_additional_fissures"
                    | "daze_self_on_critical_hit_for_X_ms"
                    | "lose_%_of_life_es_and_mana_when_skill_is_used"
                    | "support_delayed_reaction_base_hazard_duration_override") => {
                        let detail = match key {
                            "base_number_of_additional_fissures" => {
                                "Extra fissure hits are excluded."
                            }
                            "daze_self_on_critical_hit_for_X_ms" => {
                                "Self-inflicted Daze is excluded."
                            }
                            "lose_%_of_life_es_and_mana_when_skill_is_used" => {
                                "Resource loss on use is excluded."
                            }
                            _ => "The hazard delay is excluded from activation timing.",
                        };
                        unmapped = Some((support.get::<String>("name")?, detail));
                        continue;
                    }
                    "support_increased_armour_break_armour_break_amount_+%_final" => {
                        // CalcOffence reads ArmourBreakPerHit. This link maps to
                        // ArmourBreakEffect and has no effect on that output.
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "The pinned PoB calculation does not apply Armour Break Effect to break per hit.",
                        ));
                        continue;
                    }
                    "support_rigwald_attack_speed_+%_in_weapon_set_one" => ("SpeedInSet1", "BASE"),
                    "support_rigwald_attack_speed_+%_in_weapon_set_two" => ("SpeedInSet2", "BASE"),
                    "support_rigwald_damage_+%_final_in_weapon_set_one" => ("DamageInSet1", "BASE"),
                    "support_rigwald_damage_+%_final_in_weapon_set_two" => ("DamageInSet2", "BASE"),
                    "cast_speed_additive_modifiers_also_apply_to_projectile_speed_at_%_value" => {
                        ("CastSpeedToProjectileSpeed", "BASE")
                    }
                    "support_no_fear_damage_+%_final_per_second_up_to_30%" => {
                        ("StoicismDamage", "BASE")
                    }
                    "skill_consume_frenzy_charge_to_gain_skill_speed_+%_final" => {
                        ("SpeedWithRemovableFrenzy", "BASE")
                    }
                    "support_ailment_cooldown_ailment_chance_+%_final" => {
                        for stat in [
                            "EnemyIgniteChance",
                            "EnemyShockChance",
                            "PoisonChance",
                            "BleedChance",
                        ] {
                            mods.push(json!([stat, "MORE", value, 0, false]));
                        }
                        continue;
                    }
                    "consume_%_of_maximum_mana_flask_charges_on_skill_use" => {
                        ("ManaFlaskMaxChargesPercent", "BASE")
                    }
                    "consume_%_of_maximum_life_flask_charges_on_skill_use" => {
                        ("LifeFlaskMaxChargesPercent", "BASE")
                    }
                    "gain_%_damage_as_lighting_per_mana_flask_charge_consumed" => {
                        ("LightningPerManaFlaskCharge", "BASE")
                    }
                    "support_concoct_bleed_effect_+%_final_per_life_flask_charge_consumed" => {
                        ("BleedPerLifeFlaskCharge", "BASE")
                    }
                    "chance_to_gain_1_more_charge_%" => ("AdditionalChargeChance", "BASE"),
                    "chance_to_gain_1_more_random_charge_%" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Chance for an extra charge is included. Random charge generation is unavailable.",
                        ));
                        continue;
                    }
                    "chance_%_to_double_effect_of_removing_charges" => {
                        ("ConsumedChargeEffect", "BASE")
                    }
                    "support_drained_ailment_damage_over_time_+%_final_if_ailment_consumed" => {
                        ("DotAfterConsumption", "MORE")
                    }
                    "support_arms_length_knockback_distance_+%_final" => {
                        ("EnemyKnockbackDistance", "MORE")
                    }
                    "generic_knockback_distance_limit" => continue,
                    "support_ailment_effect_+%_final_while_afflicted_by_relevant_ailment" => {
                        ("Commiserate", "MORE")
                    }
                    "support_blazing_crits_gain_%_fire_damage_with_attacks_on_critical_hit" => {
                        ("BlazingCritical", "BASE")
                    }
                    "support_blazing_crits_base_duration_ms" => continue,
                    "apply_X_incision_on_hit" => ("CanInflictIncision", "BASE"),
                    "support_incision_bleeding_effect_+%_final_per_incision_consumed_recently_up_to_30%" => {
                        ("BleedMagnitudePerIncision", "BASE")
                    }
                    "support_ice_bite_buff_grant_%_added_cold_attack_damage" => ("IceBite", "BASE"),
                    "support_innervate_buff_grant_%_added_lightning_attack_damage" => {
                        ("Innervate", "BASE")
                    }
                    "support_innervate_chance_to_shock_+%_final" => ("EnemyShockChance", "MORE"),
                    "support_innervate_buff_base_duration_ms"
                    | "support_ice_bite_base_buff_duration"
                    | "support_ice_bite_vs_unique_buff_duration_+%_final" => continue,
                    "support_culmination_damage_+%_final_per_combo_stack" => {
                        ("DamagePerCombo", "BASE")
                    }
                    "skill_maximum_number_of_combo_stacks" => ("ComboStacksMax", "BASE"),
                    "support_chanelling_damage_+%_final_per_second_channelling" => {
                        ("ChannelDamage", "BASE")
                    }
                    "support_channelling_damage_cap" => ("ChannelCap", "BASE"),
                    "support_unseen_critical_damage_multiplier_+%_final_vs_blinded_enemies" => {
                        ("BlindCritBonus", "BASE")
                    }
                    "support_unseen_critical_strike_chance_+%_final_vs_blinded_enemies" => {
                        ("BlindCritChance", "BASE")
                    }
                    "support_charge_inhibitor_damage_+%_final_if_you_have_charge" => {
                        ("DamageWithCharge", "BASE")
                    }
                    "support_debilitate_hit_damage_+%_final_per_poison_stack" => {
                        ("HitPerPoison", "BASE")
                    }
                    "support_debilitate_hit_damage_+%_final_max" => ("PoisonHitCap", "BASE"),
                    "grenade_hit_damage_+%_final_per_500_ms_stopped_up_to_cap" => {
                        ("StationaryGrenadeHit", "BASE")
                    }
                    "grenade_hit_damage_+%_final_per_500_ms_stopped_cap" => {
                        ("StationaryGrenadeCap", "BASE")
                    }
                    "support_unmoving_damage_+%_final_per_250_ms_stationary" => {
                        ("StationaryHit", "BASE")
                    }
                    "support_unmoving_damage_multiplier_cap" => ("StationaryCap", "BASE"),
                    "skill_cannot_be_used_unless_stationary_for_X_ms" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Stationary time requirements for using the skill are not enforced.",
                        ));
                        continue;
                    }
                    "slam_aftershock_chance_%" | "hazard_rearm_surpassing_%_chance" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Additional activations are not included in the initial hit.",
                        ));
                        continue;
                    }
                    "mixed_maladies_poison_effect_+%_final_vs_bleeding" => {
                        ("PoisonAgainstBleeding", "BASE")
                    }
                    "mixed_maladies_bleed_effect_+%_final_vs_poisoned" => {
                        ("BleedAgainstPoisoned", "BASE")
                    }
                    "support_bloodlust_melee_physical_damage_+%_final_vs_bleeding_enemies" => {
                        ("MeleePhysicalAgainstBleeding", "BASE")
                    }
                    "support_gem_consume_enemy_fully_broken_armour_to_gain_damage_+%_final" => {
                        ("ConsumeBrokenArmour", "BASE")
                    }
                    "support_spell_damage_+%_final_while_above_90%_maximum_mana" => {
                        ("FullManaSpellDamage", "BASE")
                    }
                    "base_mana_cost_efficiency_+%" => ("ManaCostEfficiency", "INC"),
                    "ignite_effect_+%_final_against_frozen_enemies" => {
                        ("IgniteAgainstFrozen", "BASE")
                    }
                    "support_charged_shots_%_damage_to_gain_as_lightning" => {
                        value /= set
                            .get::<Table>("statMap")?
                            .get::<Table>("support_charged_shots_%_damage_to_gain_as_lightning")?
                            .get::<f64>("div")?;
                        ("DamageGainAsLightning", "BASE")
                    }
                    "support_charged_shots_applies_every_X_shots" => continue,
                    key @ ("support_frostfire_ignite_effect_+%_final_per_freeze_consumption"
                    | "support_charged_shots_recover_%_mana_cost_on_use") => {
                        let text = match key {
                            "support_frostfire_ignite_effect_+%_final_per_freeze_consumption" => {
                                "The bonus per freeze consumed is unavailable."
                            }
                            "support_charged_shots_recover_%_mana_cost_on_use" => {
                                "Mana recovery every third shot is unavailable."
                            }
                            _ => unreachable!(),
                        };
                        unmapped = Some((support.get::<String>("name")?, text));
                        continue;
                    }
                    "support_minion_pact_user_life_%_removed_from_nearby_minion" => continue,
                    "support_minion_pact_damage_+%_final" => ("MinionPactDamage", "BASE"),
                    "inflict_exposure_for_x_ms_on_ignite"
                    | "inflict_exposure_for_x_ms_on_shock"
                    | "support_apply_exposure_for_X_ms_on_freeze"
                    | "all_exposure_on_hit_for_duration_ms" => ("ExposureDuration", "BASE"),
                    "exposure_effect_+%" => ("ExposureEffect", "INC"),
                    "support_morrigans_refuge_damage_+%_final_vs_frozen_enemies"
                    | "support_active_skill_consume_enemy_freeze_to_gain_damage_+%_final" => {
                        ("ConsumeFreezeDamage", "BASE")
                    }
                    "non_skill_base_all_damage_%_to_gain_as_fire_with_attacks_vs_burning_enemies" => {
                        ("GainFireAgainstBurning", "BASE")
                    }
                    "support_mobile_assault_skill_speed_+%_final"
                    | "support_multicast_cast_speed_+%_final" => ("Speed", "MORE"),
                    "support_window_of_opportunity_perfect_timing_damage_+%_final" => {
                        ("PerfectTimingDamage", "BASE")
                    }
                    "perfect_timing_window_ms_+%" => ("PerfectTiming", "INC"),
                    "base_limit_+" | "support_storm_skill_limit_+" => {
                        ("AdditionalCooldownUses", "BASE")
                    }
                    // Enables the armour break configuration. The percentage
                    // in the skill data does not override the configured state.
                    "support_break_%_armour_on_freeze_or_electrocute" => {
                        ("BreakFrozenOrElectrocutedArmour", "BASE")
                    }
                    "area_of_effect_+%_per_combo_stack" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "PoB maps the combo limit but does not scale area per combo stack.",
                        ));
                        continue;
                    }
                    "consume_parry_debuff_on_hit_to_gain_X_frenzy_charges" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Parry consumption and charge generation are unavailable. Set Frenzy charges in Configuration.",
                        ));
                        continue;
                    }
                    "support_knights_ferocity_crush_on_hit_ms" => {
                        mods.push(json!(["CrushOnHit", "BASE", 1, 0, false]));
                        continue;
                    }
                    "crushed_target_%_physical_damage_taken_as_armour_break" => {
                        mods.push(json!(["BreakCrushedArmour", "BASE", 1, 0, false]));
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Crush is included. Configure the enemy's remaining armour separately.",
                        ));
                        continue;
                    }
                    "knights_legacy_non_active_blocking_melee_skill_damage_+%_final_to_grant_if_active_blocked_with_supported_skills_recently" => {
                        ("StyrnsMountain", "BASE")
                    }
                    "support_knights_legacy_heavy_stun_threshold_+%_final_while_performing_action" =>
                    {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "The damage bonus uses Blocked recently. The heavy stun threshold during the action is unavailable.",
                        ));
                        continue;
                    }
                    "support_infusion_inhibitor_damage_+%_final_if_you_have_infusion" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Arc cannot consume its infusion. PoB has no damage mapping for holding an infusion.",
                        ));
                        continue;
                    }
                    "active_skill_requires_X_glory"
                    | "active_skill_generates_%_of_life_spent_as_glory" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Damage and area are included. Glory accumulation and requirements are unavailable.",
                        ));
                        continue;
                    }
                    "support_zerphis_legacy_area_of_effect_+%" => {
                        modifier_types =
                            vec![types.get::<u32>("Warcry")?, types.get::<u32>("Area")?];
                        ("AreaOfEffect", "MORE")
                    }
                    "support_zerphis_legacy_damage_+%_final" => ("Damage", "MORE"),
                    "support_approaching_storms_area_of_effect_+%_final" => {
                        ("AreaOfEffect", "MORE")
                    }
                    "support_approaching_storms_movement_speed_+%_final"
                    | "support_storm_base_movement_speed" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Storm area and stored uses are included. Storm movement and targeting are unavailable.",
                        ));
                        continue;
                    }
                    "support_voranas_siege_hit_damage_+%_final_vs_isolated_enemies" => {
                        ("HitAgainstIsolated", "BASE")
                    }
                    "support_limit_skill_effect_duration_+%_final" => ("Duration", "MORE"),
                    "base_cooldown_speed_+%_final" => ("CooldownRecovery", "MORE"),
                    "support_deep_cuts_bleeding_effect_+%_final" => ("BleedMagnitude", "MORE"),
                    "support_deep_cuts_hit_damage_+%_final"
                    | "support_wall_fortress_hit_damage_+%_final"
                    | "support_spell_cascade_damage_+%_final" => ("Damage", "MORE"),
                    "support_trap_damage_+%_final" => ("TrapDamage", "MORE"),
                    "support_spell_echo_number_of_echo_cascades" => ("RepeatCount", "BASE"),
                    "wall_maximum_length_+%"
                    | "skill_unusable_until_moved_X_distance"
                    | "support_spell_cascade_number_of_cascades_per_side"
                    | "support_spell_cascade_area_of_effect_+%_for_cascade" => continue,
                    "echoed_spell_area_of_effect_+%" => ("RepeatAreaOfEffect", "INC"),
                    "restore_%_life_on_skill_use_per_1000_ms_cooldown" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Life restored per use is unavailable.",
                        ));
                        continue;
                    }
                    "empowered_skills_treat_enemy_resistances_as_negated_on_elemental_damage_hit_%_chance" => {
                        ("EmpoweredInvertChance", "BASE")
                    }
                    "warcry_grant_X_rage_per_5_power" | "gain_x_rage_on_melee_hit" => {
                        ("CanGainRage", "BASE")
                    }
                    "support_rage_attack_damage_+%_final" => ("Damage", "MORE"),
                    "support_rage_attack_speed_+%_while_not_at_maximum_rage" => {
                        ("BelowMaxRageSpeed", "BASE")
                    }
                    "support_rageforged_consumes_X_rage_to_enrage_skill_use" => {
                        ("RageforgedThreshold", "BASE")
                    }
                    "support_rageforged_enraged_damage_+%_final" => ("RageforgedDamage", "BASE"),
                    "rage_skip_consume_chance_%" => continue,
                    "support_melee_physical_damage_+%_final" => {
                        mods.push(json!([
                            "PhysicalDamage",
                            "MORE",
                            value,
                            flag.get::<u32>("Melee")?,
                            false
                        ]));
                        continue;
                    }
                    "support_melee_physical_damage_attack_speed_+%_final" => ("Speed", "MORE"),
                    "support_hourglass_damage_+%_final"
                    | "support_deliberation_damage_+%_final"
                    | "support_reduced_duration_damage_+%_final" => ("Damage", "MORE"),
                    "support_hourglass_display_cooldown_time_ms" => {
                        assert_eq!(cooldown, Some(value / 1000.));
                        continue;
                    }
                    "support_mobility_damage_+%_final" => ("Damage", "MORE"),
                    "support_mobility_movement_speed_penalty_+%_final_while_performing_action"
                    | "support_deliberation_movement_speed_penalty_+%_final_while_performing_action" => {
                        ("MovementSpeedPenalty", "MORE")
                    }
                    "support_executioner_damage_vs_enemies_on_low_life_+%_final" => {
                        ("ExecuteEnemy", "BASE")
                    }
                    "support_executioner_damage_+%_final_while_on_low_life" => {
                        ("ExecutePlayer", "BASE")
                    }
                    "support_more_duration_skill_effect_duration_+%_final"
                    | "support_reduced_duration_skill_effect_duration_+%_final" => {
                        ("Duration", "MORE")
                    }
                    // These two definitions still map the previous duration. Fail the
                    // build if upstream connects the actual stat so we port its effect.
                    key
                    @ ("support_damage_+%_final_per_crossbow_bolt_reloaded_in_past_8_seconds"
                    | "support_damage_+%_final_per_crossbow_bolt_reloaded_in_past_4_seconds") => {
                        assert!(
                            !set.get::<Table>("statMap")?.contains_key(key)?
                                && !stat_map.contains_key(key)?,
                            "{id} now has a reload damage mapping"
                        );
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "PoB has no damage calculation for this support’s reload bonus.",
                        ));
                        continue;
                    }
                    "support_withered_base_duration_ms"
                    | "withered_on_hit_chance_%_for_every_100%_target_ailment_threshold_dealt_as_chaos_damage" =>
                    {
                        continue;
                    }
                    key @ ("support_close_combat_attack_damage_+%_final_from_distance"
                    | "support_far_combat_attack_damage_+%_final_from_distance") => {
                        let ramp = set
                            .get::<Table>("statMap")?
                            .get::<Table>(key)?
                            .get::<Vec<Vec<f64>>>(1)?;
                        mods.push(json!([
                            "Damage", "MORE", value, 0, true, null, null, false, false, false, ramp
                        ]));
                        continue;
                    }
                    "support_multiple_damage_+%_final"
                    | "support_nova_projectiles_damage_+%_final" => ("Damage", "MORE"),
                    "support_scattershot_skill_speed_+%_final"
                        if id == "SupportHyrrisDrawPlayer" =>
                    {
                        assert!(
                            !set.contains_key("statMap")?
                                && !stat_map
                                    .contains_key("support_scattershot_skill_speed_+%_final")?
                        );
                        continue;
                    }
                    "support_scattershot_skill_speed_+%_final" => {
                        mods.push(json!(["TotemPlacementSpeed", "MORE", value, 0, false]));
                        ("Speed", "MORE")
                    }
                    "support_multiple_arrows_projectile_speed_+%_final" => {
                        assert!(
                            !stat_map.contains_key(
                                "support_multiple_arrows_projectile_speed_+%_final"
                            )?
                        );
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "PoB omits both listed speed penalties.",
                        ));
                        continue;
                    }
                    "terrain_arrow_attachment_chance_reduction_+%" => continue,
                    "number_of_additional_projectiles" => ("ProjectileCount", "BASE"),
                    "support_inspiration_cost_+%_final" => ("Cost", "MORE"),
                    key @ ("support_attack_skills_elemental_damage_+%_final"
                    | "support_elemental_armament_attack_damage_+%_final_per_elemental_ailment_on_target")
                        if id == "SupportElementalArmamentPlayerThree" =>
                    {
                        // Elemental Confluence lacks the local mapping present on both Armament tiers.
                        assert!(
                            !stat_map.contains_key(key)?
                                && !set
                                    .get::<Option<Table>>("statMap")?
                                    .is_some_and(|map| map.contains_key(key).unwrap()),
                            "review {key} mapping"
                        );
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "The elemental and per-ailment damage bonuses have no mapping in this PoB revision.",
                        ));
                        continue;
                    }
                    "support_attack_skills_elemental_damage_+%_final" => {
                        ("ElementalDamage", "MORE")
                    }
                    "ignite_duration_+%" => ("EnemyIgniteDuration", "INC"),
                    "support_ignition_chance_to_ignite_+%_final" => ("EnemyIgniteChance", "MORE"),
                    "faster_burn_%" => ("IgniteFaster", "INC"),
                    // Searing Flame III has the constants but no local statMap in this
                    // version. Do not apply the mappings from ranks I and II to it.
                    key @ ("support_stronger_ignites_hit_damage_+%_final"
                    | "support_stronger_ignites_ignite_effect_+%_final")
                        if id == "SupportDeadlyIgnitesPlayerThree" =>
                    {
                        assert!(
                            !set.get::<Option<Table>>("statMap")?
                                .is_some_and(|map| map.contains_key(key).unwrap())
                                && !stat_map.contains_key(key)?,
                            "{id} now has an ignite mapping"
                        );
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "PoB has no damage calculation for this rank’s hit and ignite modifiers.",
                        ));
                        continue;
                    }
                    "support_stronger_ignites_hit_damage_+%_final" => {
                        mods.push(json!([
                            "Damage",
                            "MORE",
                            value,
                            flag.get::<u32>("Hit")?,
                            false
                        ]));
                        continue;
                    }
                    "support_stronger_ignites_ignite_effect_+%_final" => {
                        ("IgniteMagnitude", "MORE")
                    }
                    "support_conduction_chance_to_shock_+%_final"
                    | "support_lasting_shock_chance_to_shock_+%_final" => {
                        ("EnemyShockChance", "MORE")
                    }
                    "support_cooldown_reduction_cooldown_recovery_+%"
                    | "base_cooldown_speed_+%" => ("CooldownRecovery", "INC"),
                    "support_short_fuse_damage_+%_final" => ("Damage", "MORE"),
                    "number_of_additional_poison_stacks" => ("PoisonStacks", "BASE"),
                    "support_multi_poison_poison_duration_+%_final" => {
                        ("EnemyPoisonDuration", "MORE")
                    }
                    "support_deceleration_projectile_damage_+%_final" => {
                        mods.push(json!([
                            "Damage",
                            "MORE",
                            value,
                            flag.get::<u32>("Projectile")?,
                            false
                        ]));
                        continue;
                    }
                    "support_acrimony_damage_over_time_+%_final"
                    | "support_rapid_decay_damage_over_time_+%_final" => {
                        mods.push(json!([
                            "Damage",
                            "MORE",
                            value,
                            flag.get::<u32>("Dot")?,
                            false
                        ]));
                        continue;
                    }
                    "support_swift_affliction_damaging_ailment_effect_+%_final" => {
                        ("AilmentMagnitude", "MORE")
                    }
                    "support_swift_affliction_skill_effect_and_damaging_ailment_duration_+%_final" =>
                    {
                        mods.push(json!(["Duration", "MORE", value, 0, false]));
                        ("DamagingAilmentDuration", "MORE")
                    }
                    "grenade_skill_%_chance_to_explode_twice" => ("GrenadeActivateTwice", "BASE"),
                    "support_slower_projectiles_projectile_speed_+%_final" => {
                        ("ProjectileSpeed", "MORE")
                    }
                    "base_projectile_speed_+%" => ("ProjectileSpeed", "INC"),
                    "non_skill_base_fire_damage_%_to_gain_as_chaos" => {
                        ("FireDamageGainAsChaos", "BASE")
                    }
                    "non_skill_base_cold_damage_%_to_gain_as_chaos" => {
                        ("ColdDamageGainAsChaos", "BASE")
                    }
                    "non_skill_base_physical_damage_%_to_gain_as_chaos" => {
                        ("PhysicalDamageGainAsChaos", "BASE")
                    }
                    // SkillStatMap supplies a global condition, not a flat
                    // amount of armour removed from the configured enemy.
                    "chaos_damage_%_dealt_as_armour_break" => ("CanArmourBreak", "BASE"),
                    "non_skill_base_lightning_damage_%_to_gain_as_chaos" => {
                        ("LightningDamageGainAsChaos", "BASE")
                    }
                    "sacrifice_%_life_on_skill_use" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Life sacrificed on use is excluded from recovery.",
                        ));
                        continue;
                    }
                    "enemies_within_x_units_avoid_your_projectiles" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Nearby enemy projectile avoidance is excluded.",
                        ));
                        continue;
                    }
                    "shock_duration_+%" => ("EnemyShockDuration", "INC"),
                    "skill_enemies_affected_by_non_ailment_damage_over_time_life_regeneration_rate_+%" =>
                    {
                        continue;
                    }
                    "support_fast_forward_detonation_time_+%_final" => ("DetonationTime", "MORE"),
                    "skill_detonation_time_+%" => ("DetonationTime", "INC"),
                    "base_grenade_limit" => continue,
                    "support_long_fuse_detonation_damage_+%_final" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "PoB does not apply the listed detonation damage bonus.",
                        ));
                        continue;
                    }
                    "support_hypothermia_hit_damage_freeze_multiplier_+%_final" => {
                        ("EnemyFreezeBuildup", "MORE")
                    }
                    "support_brink_hit_damage_stun_multiplier_+%_final"
                    | "support_overpower_hit_damage_stun_multiplier_+%_final" => {
                        ("EnemyHeavyStunBuildup", "MORE")
                    }
                    "support_overpower_damage_+%_final" => ("Damage", "MORE"),
                    "support_pin_pin_buildup_+%_final" => ("EnemyPinBuildup", "MORE"),
                    "support_pin_spell_pinned_art_variation"
                    | "support_pin_pin_duration_+%_final" => {
                        continue;
                    }
                    "pinned_enemies_have_enemy_critical_strike_chance_+%_against_self" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "The critical hit chance bonus against pinned enemies is unavailable.",
                        ));
                        continue;
                    }
                    "support_scouring_flame_ignite_effect_+%_final" => ("IgniteMagnitude", "MORE"),
                    "base_skill_ward_cost_as_%_of_life_and_mana_cost" => {
                        mods.push(json!([
                            "WardCostAsPercentOfManaCost",
                            "BASE",
                            value,
                            0,
                            false
                        ]));
                        ("WardCostAsPercentOfLifeCost", "BASE")
                    }
                    "base_ward_cost_+_%_of_maximum_ward" => ("WardCostBase", "BASE"),
                    "added_physical_damage_%_ward_cost" => ("PhysicalDamagePerWardCost", "BASE"),
                    "added_cold_damage_%_ward_cost" => ("ColdDamagePerWardCost", "BASE"),
                    "base_life_leech_from_physical_attack_damage_permyriad" => {
                        value /= 100.;
                        ("PhysicalDamageLifeLeech", "BASE")
                    }
                    "base_mana_leech_from_physical_attack_damage_permyriad" => {
                        value /= 100.;
                        ("PhysicalDamageManaLeech", "BASE")
                    }
                    "non_skill_base_all_damage_%_to_gain_as_fire" => ("DamageGainAsFire", "BASE"),
                    "non_skill_base_all_damage_%_to_gain_as_cold" => ("DamageGainAsCold", "BASE"),
                    "non_skill_base_all_damage_%_to_gain_as_lightning" => {
                        ("DamageGainAsLightning", "BASE")
                    }
                    "non_skill_base_all_damage_%_to_gain_as_chaos" => ("DamageGainAsChaos", "BASE"),
                    "non_skill_base_all_damage_%_to_gain_as_physical" => {
                        ("DamageGainAsPhysical", "BASE")
                    }
                    "support_cold_and_fire_damage_+%_final" => {
                        mods.push(json!(["ColdDamage", "MORE", value, 0, false]));
                        ("FireDamage", "MORE")
                    }
                    "support_cold_and_lightning_damage_+%_final" => {
                        mods.push(json!(["ColdDamage", "MORE", value, 0, false]));
                        ("LightningDamage", "MORE")
                    }
                    "support_fire_and_lightning_damage_+%_final" => {
                        mods.push(json!(["FireDamage", "MORE", value, 0, false]));
                        ("LightningDamage", "MORE")
                    }
                    "support_steel_infusion_elemental_damage_+%_final" => {
                        ("ElementalDamage", "MORE")
                    }
                    "support_brutality_physical_damage_+%_final" => ("PhysicalDamage", "MORE"),
                    "support_heft_maximum_physical_damage_+%_final" => {
                        ("MaxPhysicalDamage", "MORE")
                    }
                    "base_penetrate_elemental_resistances_%" => ("ElementalPenetration", "BASE"),
                    "base_skill_cost_life_instead_of_mana_%" => {
                        ("HybridManaAndLifeCost_Life", "BASE")
                    }
                    key @ "gain_%_of_damage_as_physical_per_20_life_cost_up_to_40_%" => {
                        let tag = set
                            .get::<Table>("statMap")?
                            .get::<Table>(key)?
                            .get::<Table>(1)?;
                        assert!(tag.get::<bool>("limitTotal")?);
                        mods.push(json!([
                            "LifeCostStep",
                            "BASE",
                            tag.get::<f64>("div")?,
                            0,
                            false
                        ]));
                        mods.push(json!([
                            "LifeCostGainLimit",
                            "BASE",
                            tag.get::<f64>("limit")?,
                            0,
                            false
                        ]));
                        ("PhysicalGainPerLifeStep", "BASE")
                    }
                    "blood_magic_skill_life_cost_+%_final" => ("LifeCost", "MORE"),
                    "support_pinpoint_critical_strike_chance_+%_final" => ("CritChance", "MORE"),
                    "support_pinpoint_critical_strike_multiplier_+%_final" => {
                        ("CritMultiplier", "MORE")
                    }
                    "support_area_concentrate_area_damage_+%_final" => {
                        mods.push(json!([
                            "Damage",
                            "MORE",
                            value,
                            flag.get::<u32>("Area")?,
                            false
                        ]));
                        continue;
                    }
                    "support_totem_life_+%_final" => ("TotemLife", "MORE"),
                    "summon_totem_cast_speed_+%" => ("TotemPlacementSpeed", "INC"),
                    "totem_skill_attack_speed_+%" => {
                        mods.push(json!([
                            "Speed",
                            "INC",
                            value,
                            flag.get::<u32>("Attack")?,
                            false
                        ]));
                        continue;
                    }
                    "totem_skill_cast_speed_+%" => ("TotemCastSpeed", "INC"),
                    "support_hardy_totems_trigger_splinter_explosion_on_death_chance_%" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "The explosion on totem death is unavailable.",
                        ));
                        continue;
                    }
                    "support_deadly_heralds_damage_+%_final" => ("Damage", "MORE"),
                    "supported_active_skill_gem_quality_%" => {
                        quality_bonus = stat.get::<i32>(2)?;
                        continue;
                    }
                    "support_faster_attacks_damage_+%_final" => ("Damage", "MORE"),
                    k if k.starts_with("supported_active_skill_gem_level_+_if_") => {
                        required_links = Some(
                            set.get::<Table>("statMap")?
                                .get::<Table>(k)?
                                .get::<usize>(1)?,
                        );
                        level_bonus = stat.get::<i32>(2)?;
                        continue;
                    }
                    k if k.starts_with("supported_") && k.ends_with("_skill_gem_level_+") => {
                        level_bonus = stat.get::<i32>(2)?;
                        continue;
                    }
                    "number_of_chains" => ("ChainCountMax", "BASE"),
                    "support_dominus_grasp_chain_count_+%_final" => ("ChainCountMax", "MORE"),
                    "support_chain_hit_damage_+%_final_after_chaining" => {
                        ("DamageAfterChain", "MORE")
                    }
                    "support_fork_forked_projectile_damage_+%_final" => ("DamageAfterFork", "MORE"),
                    "base_chance_to_pierce_%" => ("PierceChance", "BASE"),
                    "support_pierce_projectile_damage_+%_final_if_pierced_enemy" => {
                        ("DamageAfterPierce", "MORE")
                    }
                    "support_pierce_damage_+%_final_per_pierced_target" => {
                        ("MoreDamagePerPierce", "BASE")
                    }
                    "projectile_chance_to_chain_1_extra_time_from_terrain_%" => {
                        ("TerrainChainChance", "BASE")
                    }
                    "spell_skill_%_chance_to_fire_8_additional_projectiles_in_nova" => continue,
                    "support_decay_decay_inflicted_+%_final" => ("DecayInflicted", "MORE"),
                    "support_decay_damage_+%_final" => ("Damage", "MORE"),
                    "support_culling_strike_threshold_+%_on_cull_for_seconds_from_code" => continue,
                    "base_chance_to_inflict_bleeding_%" => ("BleedChance", "BASE"),
                    "base_chance_to_poison_on_hit_%" => ("PoisonChance", "BASE"),
                    "support_deadly_poison_hit_damage_+%_final" => ("Damage", "MORE"),
                    "support_deadly_poison_poison_effect_+%_final" => ("PoisonMagnitude", "MORE"),
                    "reload_speed_+%" => ("ReloadSpeed", "INC"),
                    key @ "support_double_barrel_number_of_crossbow_bolts_+" => {
                        // Double Barrel supplies a local stat map. Ratha's Assault
                        // has the same constant but no mapping in this revision.
                        if !set
                            .get::<Option<Table>>("statMap")?
                            .is_some_and(|map| map.contains_key(key).unwrap_or(false))
                        {
                            assert_eq!(id, "SupportCombatReloadPlayer");
                            continue;
                        }
                        ("CrossbowBoltCount", "BASE")
                    }
                    "crossbow_attack_%_chance_to_not_consume_ammo" => {
                        ("ChanceToNotConsumeAmmo", "BASE")
                    }
                    "support_auto_shotgun_projectile_count_+%_final" if value == 0. => continue,
                    "support_auto_shotgun_attack_speed_+%_final" => ("Speed", "MORE"),
                    "support_auto_shotgun_damage_+%_final" => ("Damage", "MORE"),
                    "support_auto_shotgun_reload_speed_+%_final"
                    | "support_ammo_conservation_crossbow_reload_speed_+%_final" => {
                        ("ReloadSpeed", "MORE")
                    }
                    "support_double_barrel_crossbow_reload_speed_-%_final" => {
                        value = -value;
                        ("ReloadSpeed", "MORE")
                    }
                    "base_cast_speed_+%" | "attack_speed_+%" => ("Speed", "INC"),
                    "support_slow_cast_cast_speed_+%_final" => ("Speed", "MORE"),
                    "support_controlled_destruction_spell_damage_+%_final"
                    | "support_slow_cast_spell_damage_+%_final" => ("Damage", "MORE"),
                    "support_gem_elemental_damage_+%_final" => ("ElementalDamage", "MORE"),
                    "base_critical_strike_multiplier_+" => ("CritMultiplier", "INC"),
                    "support_critical_damage_critical_strike_chance_+%_final" => {
                        ("CritChance", "MORE")
                    }
                    "flame_pillar_support_maximum_pillars_per_skill_use"
                    | "pillar_of_flame_consume_ignite_to_create_X_pillars"
                    | "pillar_of_flame_X_additional_pillars_on_consuming_aggravated_ignite"
                    | "support_bursting_plague_store_%_poison_applied_magnitude_towards_burst"
                    | "support_bursting_plague_max_value_%_of_max_life"
                    | "haemocrystals_X_additional_crystals_on_consuming_aggravated_bleed"
                    | "skill_used_by_fractured_mimic_spell_damage_+%_final"
                    | "support_overflowing_channel_become_prepared_after_X_ms_of_channel_time"
                    | "support_overflowing_channel_damage_+%_final"
                    | "overflowing_channel_support_area_of_effect_+%"
                    | "deal_thorns_damage_on_hit_for_X_hits_after_thorns_trigger"
                    | "deal_thorns_damage_twice_on_hit_for_X_hits_after_thorns_trigger"
                    | "trigger_spiked_gauntlets_for_X_hits_after_thorns_trigger"
                    | "support_creeping_chill_consume_X_power_charges_to_trigger_on_ice_crystals"
                    | "base_number_of_runic_aftershocks_allowed"
                    | "runic_boosted_attack_damage_%_gained_as_physical"
                    | "support_slam_spend_%_supported_skill_cost_as_ward_for_runic_boost"
                    | "support_on_endurance_charge_gain_next_X_attacks_trigger_seviras_wrath_beam_on_use"
                    | "support_on_frenzy_charge_gain_next_X_attacks_trigger_empowered_moonbeam_on_use"
                    | "maximum_dangerous_resolve_stacks"
                    | "dangerous_resolve_stack_duration_ms"
                    | "gain_dangerous_resolve_stack_per_X_ms_channeling"
                    | "dangerous_resolve_explosion_cooldown_ms"
                    | "trigger_from_hayhoxis_binding_after_x_ms"
                    | "maximum_curse_zones_allowed"
                    | "max_toads_per_doedre_cursed_ground"
                    | "doedre_cursed_ground_toad_spawn_interval_ms" => continue,
                    key => panic!("unhandled support stat {id} {key}"),
                };
                mods.push(json!([key, kind, value, 0, false]));
            }
        }
        let mut never_crit = false;
        let mut prevent_ailments = false;
        if !link_only && !actor_buff {
            for key in set.get::<Table>("stats")?.sequence_values::<String>() {
                match key?.as_str() {
                    "support_trigger_pummel_on_heavy_stun" => {
                        assert!(
                            !skills.contains_key("ConcussiveRunesPlayer")?,
                            "check newly exported Runic Shockwave"
                        );
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "The pinned PoB data has no skill definition for Runic Shockwave. Its damage and Ward cost are unavailable.",
                        ));
                    }
                    "lightning_damage_roll_always_min_or_max" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "The extra lightning gem level is included. PoB omits the minimum or maximum roll restriction.",
                        ));
                    }
                    "remnants_affect_allies_in_presence_instead" => {}
                    // Surprise Attack gives a chance to blind. As in PoB,
                    // the configured enemy condition controls its application.
                    "repeat_last_step_of_combo_attack" | "blind_on_hit_vs_enemies_on_full_life" => {
                    }
                    "final_strike_is_ancestrally_boosted" => {
                        mods.push(json!(["BoostFinalStrike", "BASE", 1, 0, false]))
                    }
                    "culling_strike_vs_rare_or_unique_enemy" => {
                        mods.push(json!(["CullRare", "BASE", 1, 0, false]))
                    }
                    "hits_ignore_enemy_fire_resistance" => {
                        mods.push(json!(["IgnoreFireResistance", "BASE", 1, 0, false]))
                    }
                    "grenade_only_detonate_from_detonators"
                    | "hazards_trigger_at_end_of_duration_instead" => (),
                    key
                    @ ("cannot_miss_against_full_life_enemies" | "shocks_reflected_to_self") => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            if key == "shocks_reflected_to_self" {
                                "Reflected shock is unavailable."
                            } else {
                                "Guaranteed hits against full-life targets are absent from the reference calculation."
                            },
                        ));
                    }
                    "support_ancestral_call_strike_is_ancestral_boosted" => (),
                    "double_ancestral_boost_effect" => {
                        mods.push(json!(["AncestralBoostEffect", "BASE", 1, 0, false]))
                    }
                    "skill_using_no_fear" | "skill_cannot_generate_frenzy_charges" => (),
                    "all_damage_gained_as_cold_instead" => {
                        mods.push(json!(["DamageGainIsOnlyCold", "BASE", 1, 0, false]))
                    }
                    "mana_leech_from_elemental_instead" => {
                        for stat in [
                            "ManaLeechBasedOnElementalDamage",
                            "NoManaLeechFromPhysicalDamage",
                        ] {
                            mods.push(json!([stat, "BASE", 1, 0, false]));
                        }
                    }
                    "projectile_randomly_fork_chain_or_pierce" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Extra hits from random projectile behaviour are excluded.",
                        ));
                    }
                    "attacks_roll_crits_twice" => {
                        mods.push(json!(["BifurcateCrit", "BASE", 1, 0, false]))
                    }
                    "supported_by_inevitable_criticals" => (),
                    "chaos_damage_can_freeze" => {
                        mods.push(json!(["ChaosCanFreeze", "BASE", 1, 0, false]))
                    }
                    "base_chaos_damage_can_ignite" => {
                        mods.push(json!(["ChaosCanIgnite", "BASE", 1, 0, false]))
                    }
                    "chaos_damage_can_shock" => {
                        mods.push(json!(["ChaosCanShock", "BASE", 1, 0, false]))
                    }
                    "projectile_speed_additive_modifiers_also_apply_to_projectile_damage" => mods
                        .push(json!([
                            "ProjectileSpeedAppliesToProjectileDamage",
                            "BASE",
                            1,
                            0,
                            false
                        ])),
                    "attack_damage_is_lucky_if_surrounded" => {
                        mods.push(json!(["LuckySurrounded", "BASE", 1, 0, false]))
                    }
                    "skills_are_usable_without_mana_cost_while_surrounded" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "PoB does not waive the mana cost while surrounded.",
                        ));
                    }
                    "apply_coated_in_blood_on_killing_a_bleeding_enemy" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Coated in Blood on kill is unavailable.",
                        ));
                    }
                    "cannot_cause_bleeding" => {
                        mods.push(json!(["CannotBleed", "BASE", 1, 0, false]))
                    }
                    "cannot_break_armour" | "consume_all_freeze_on_ignite" => (),
                    "freezefork_fork_once_on_hitting_frozen_enemy"
                    | "always_chain_from_shocked_enemies"
                    | "flamepierce_pierce_one_ignited_enemy" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Ailment prevention is included. Conditional damage and extra projectile hits are unavailable.",
                        ));
                    }
                    "hits_cannot_consume_corrupted_blood"
                    | "skill_offering_targets_an_additional_skeleton"
                    | "cascadeable_spells_occur_from_offering" => (),
                    "support_chaotic_freeze_dots_allow_enemies_to_be_frozen_by_chaos_damage" => {
                        mods.push(json!(["ChaosCanFreeze", "BASE", 1, 0, false]))
                    }
                    "curse_ignores_curse_limit" => {
                        mods.push(json!(["CursesIgnoreCurseLimit", "BASE", 1, 0, false]))
                    }
                    "curses_reflected_to_self" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "The curse bypasses the limit. Curse reflection has no mapping in PoB.",
                        ));
                    }
                    "curse_apply_as_curse_zone"
                    | "spawn_doedre_toads_on_cursed_ground"
                    | "consume_armour_break_to_trigger_rune_forged_blades"
                    | "consume_enemy_fully_broken_armour_to_trigger_armour_implosion"
                    | "grounding_rod_create_rod_on_electrocuting_enemy"
                    | "support_armour_explosion"
                    | "trigger_caltrops_at_end_of_projectile_flight"
                    | "trigger_poison_spore_pustule"
                    | "support_lundaras_gale_cooldown_recovery_modifiers_also_apply_to_repeat_interval"
                    | "support_bone_spire_trigger_on_hit"
                    | "support_catalysing_elements_triggers_elemental_discharge"
                    | "support_explosive_growth_trigger_explosion_on_plant_growth"
                    | "support_trigger_brambleslam_on_slam"
                    | "support_crater_trigger_fissure_on_landing"
                    | "warcry_triggers_corrupting_cry"
                    | "warcry_triggers_paquates_pact"
                    | "curse_triggers_decaying_hex"
                    | "trigger_doom_blast_when_target_is_killed"
                    | "trigger_doom_blast_when_curse_is_removed"
                    | "support_fan_the_flames_trigger_explosion_on_hit_vs_ignited_enemies"
                    | "support_trigger_mana_flare_on_crit"
                    | "support_trigger_mana_flare_on_cast_if_on_full_mana_and_mana_cost"
                    | "trigger_bone_shrapnel_explosion_on_killing_pinned_enemy"
                    | "trigger_ballistic_ice_chunks_on_killing_frozen_enemy"
                    | "support_electrocute_lineage_triggers_explosion" => (),
                    "cannot_pin" => mods.push(json!(["CannotPin", "BASE", 1, 0, false])),
                    "never_shock" => mods.push(json!(["CannotShock", "BASE", 1, 0, false])),
                    "never_freeze" => mods.push(json!(["CannotFreeze", "BASE", 1, 0, false])),
                    "never_ignite" => mods.push(json!(["CannotIgnite", "BASE", 1, 0, false])),
                    "support_double_number_of_cooldown_uses" => {
                        // PoB maps cooldown recovery but has no stat mapping
                        // for the separate doubling of stored uses.
                        unmapped = Some((
                            support.get::<String>("name")?,
                            if id == "SupportSecondWindPlayerThree" {
                                "Extra cooldown uses and life restoration are unavailable."
                            } else {
                                "Extra cooldown uses are unavailable."
                            },
                        ));
                    }
                    "support_active_skill_consume_enemy_freeze_to_apply_chill"
                    | "wall_is_created_in_a_circle_instead"
                    | "support_planned_trap_cannot_be_triggered_by_enemies"
                    | "hazard_can_be_detonated_by_detonator_skills" => (),
                    "wither_on_hit_chance_rollovercapped" => (),
                    "global_cannot_crit" => never_crit = true,
                    "base_lightning_damage_can_electrocute" => {
                        mods.push(json!(["LightningCanElectrocute", "BASE", 1, 0, false]))
                    }
                    "support_pin_physical_damage_can_pin" => {
                        mods.push(json!(["PhysicalCanPin", "BASE", 1, 0, false]))
                    }
                    "support_pin_buildup_pin_instead_of_stun" => mods.push(json!([
                        "PinBuildupInsteadOfHeavyStunBuildup",
                        "BASE",
                        1,
                        0,
                        false
                    ])),
                    "cannot_cause_stun_but_allow_stun_buildup" => (),
                    "deal_no_elemental_damage" => {
                        mods.push(json!(["ElementalDamage", "MORE", -100, 0, false]))
                    }
                    "base_deal_no_chaos_damage" => {
                        mods.push(json!(["ChaosDamage", "MORE", -100, 0, false]))
                    }
                    // Retention at full life does not change CalcOffence's per-hit or steady rate.
                    "physical_damage_can_freeze" => {
                        mods.push(json!(["PhysicalCanFreeze", "BASE", 1, 0, false]))
                    }
                    "storm_skills_spawn_at_initiator_location"
                    | "self_targeted_storm_skills_target_a_location_instead" => continue,
                    "support_empowered_culling_strike" => {
                        mods.push(json!(["ExtraEmpowerCull", "BASE", 1, 0, false]))
                    }
                    "fully_broken_armour_and_sundered_armour_you_inflict_also_applies_to_cold_and_lightning_damage" => {
                        for key in ["ArmourBreakCold", "ArmourBreakLightning"] {
                            mods.push(json!([key, "BASE", 1, 0, false]));
                        }
                    }
                    "projectiles_return" | "returning_projectiles_always_pierce" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Cooldown and stored uses are included. Returning projectile hits are unavailable.",
                        ));
                    }
                    "cannot_consume_infusions" => {
                        mods.push(json!(["CannotConsumeInfusion", "BASE", 1, 0, false]))
                    }
                    "base_cannot_apply_parried" => {
                        mods.push(json!(["CannotParry", "BASE", 1, 0, false]))
                    }
                    "global_knockback" => {
                        // SkillStatMap sets EnemyKnockbackChance, but CalcOffence
                        // tests the Knockback flag instead.
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "PoB applies the distance bonus but does not grant knockback from this support alone.",
                        ))
                    }
                    "remove_ailment_when_applying_relevant_ailment" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Ailment removal after application is unavailable. Set current ailments in Configuration.",
                        ))
                    }
                    "crossbow_reload_on_heavy_stun" => {
                        unmapped = Some((
                            support.get::<String>("name")?,
                            "Reloading on heavy stun is not included in the sustained cycle.",
                        ))
                    }
                    "cannot_consume_power_frenzy_endurance_charges" => {
                        mods.push(json!(["CannotConsumeCharges", "BASE", 1, 0, false]))
                    }
                    "grenade_skill_does_not_bounce_off_ground"
                    | "cannot_inflict_blind"
                    | "random_projectile_direction"
                    | "base_skill_is_sealed_skill"
                    | "active_skill_cannot_manually_reload" => (),
                    "support_scouring_flame_ignite_art_variation"
                    | "life_leech_from_source_not_removed_at_full_life"
                    | "projectiles_nova" => (),
                    "always_pierce" => mods.push(json!(["PierceAllTargets", "BASE", 1, 0, false])),
                    "projectiles_fork" => {
                        mods.push(json!(["ForkOnce", "BASE", 1, 0, false]));
                        mods.push(json!(["ForkCountMax", "BASE", 1, 0, false]));
                    }
                    "support_trigger_shocked_ground_on_mark_activate"
                    | "trigger_haemocrystals_on_hit_vs_bleeding_enemy"
                    | "skill_triggers_reprieve_on_skill_use"
                    | "trigger_solerais_spite_orb_on_hit_vs_ignited_enemies"
                    | "support_tricksters_shard_trigger_fractured_self_on_cast"
                    | "support_knockback_wave_on_stunned"
                    | "support_vaal_lineage_trigger_detonate_on_landing"
                    | "supported_skill_triggers_living_lightning_on_dealing_lightning_damage"
                    | "support_hatching_elementals_triggered_on_shatter"
                    | "consume_enemy_freeze_to_trigger_morrigan_ward"
                    | "support_trigger_blood_nova_on_attack_hit"
                    | "triggers_burning_runes_on_placing_ground_rune"
                    | "curse_triggers_wasting_hex"
                    | "consume_armour_break_to_trigger_battershout_explosion"
                    | "support_trigger_destructive_escape_on_entering_stealth"
                    | "support_trigger_empowered_fire_explosion_on_kill"
                    | "support_stomping_ground"
                    | "trigger_volatile_shades_explosion_on_shade_death"
                    | "poison_clouds_trigger_cloud_of_vipers"
                    | "support_frozen_fragments_create_ice_fragment_every_X_life_lost"
                    | "consume_ignite_freeze_shock_on_hit_to_trigger_elemental_discharge" => (),
                    "active_skill_never_freeze_shock_ignite"
                    | "cannot_inflict_elemental_ailments" => prevent_ailments = true,
                    key => panic!("unhandled support stat {id} {key}"),
                }
            }
        }
        let required = support.get::<Table>("requireSkillTypes")?;
        let excluded = support.get::<Table>("excludeSkillTypes")?;
        let mut eligible = vec![];
        let required = required
            .sequence_values::<u32>()
            .collect::<mlua::Result<Vec<_>>>()?;
        let excluded = excluded
            .sequence_values::<u32>()
            .collect::<mlua::Result<Vec<_>>>()?;
        let grants = support.get::<Vec<u32>>("addSkillTypes")?;
        for (&key, types) in &action_types {
            let has = |k| types.contains(&k);
            if (required.is_empty() || crate::skill_types::matches(&required, operators, has))
                && !crate::skill_types::matches(&excluded, operators, has)
            {
                eligible.push(key);
            }
        }
        // Source gem properties see all the gem's active effects,
        // including effects that do not appear in the selected hit pass.
        let mut sibling_sources = Vec::new();
        for (&source, kinds) in &sibling_types {
            if !eligible.contains(&source)
                && kinds.iter().any(|types| {
                    let has = |k| types.contains(&k);
                    (required.is_empty() || crate::skill_types::matches(&required, operators, has))
                        && !crate::skill_types::matches(&excluded, operators, has)
                })
            {
                sibling_sources.push(source);
            }
        }
        if link_only && eligible.is_empty() {
            continue;
        }
        supports.insert(
            id,
            json!({"granted":granted,"required":required,"excluded":excluded,"grants":grants,"grants_remnants":grants.contains(&types.get::<u32>("GeneratesRemnants")?),"link_only":link_only,
                "color":support.get::<u8>("color")?,"eligible":eligible,"stored":stored,"modifier_types":modifier_types,"cooldown":cooldown,"level_bonus":level_bonus,"quality_bonus":quality_bonus,"required_links":required_links,"sibling_sources":sibling_sources,"unmapped":unmapped,
                "family":family, "cost":cost, "mods":mods, "never_crit":never_crit,"prevent_ailments":prevent_ailments,
            }),
        );
    }
    let mut support_colors = BTreeMap::new();
    let mut supports_with_quality = std::collections::BTreeSet::new();
    for entry in skills.pairs::<String, Table>() {
        let (id, skill) = entry?;
        if !skill.get::<bool>("support")? {
            continue;
        }
        for key in ["qualityStats", "altQualityStats"] {
            if let Some(stats) = skill.get::<Option<Table>>(key)?
                && stats.raw_len() > 0
            {
                supports_with_quality.insert(id.clone());
                break;
            }
        }
        if !skill.get::<bool>("hidden")?
            && let Some(color @ 1..=3) = skill.get::<Option<u8>>("color")?
        {
            support_colors.insert(id, color);
        }
    }
    let mut from_tree = Vec::new();
    let mut gem_requirements = BTreeMap::new();
    let mut stat_set_counts = BTreeMap::new();
    let mut empty_commands = Vec::new();
    let command_type = types.get::<u32>("CommandsMinions")?;
    let mut parry_sources = vec![];
    for entry in skills.pairs::<String, Table>() {
        let (id, skill) = entry?;
        if skill.get::<bool>("fromTree")? {
            from_tree.push(id.clone());
        }
        if !skill.get::<bool>("support")?
            && let Some(levels) = skill.get::<Option<Table>>("levels")?
        {
            let mut requirements = Vec::new();
            for (lv, row) in levels
                .pairs::<usize, Table>()
                .collect::<mlua::Result<BTreeMap<_, _>>>()?
            {
                requirements.resize(
                    lv,
                    row.get::<Option<u32>>("levelRequirement")?
                        .unwrap_or_default(),
                );
            }
            if !requirements.is_empty() {
                gem_requirements.insert(id.clone(), requirements);
            }
        }
        let sets = skill.get::<Option<Table>>("statSets")?;
        if sets.as_ref().is_none_or(|s| s.raw_len() == 0)
            && let Some(tags) = skill.get::<Option<Table>>("skillTypes")?
            && tags.get::<bool>(command_type)?
        {
            empty_commands.push(id.clone());
        }
        if let Some(sets) = sets {
            stat_set_counts.insert(id.clone(), sets.raw_len());
            for set in sets.sequence_values::<Table>() {
                if set?
                    .get::<Option<Vec<String>>>("stats")?
                    .unwrap_or_default()
                    .iter()
                    .any(|k| k == "base_skill_applies_parry")
                {
                    parry_sources.push(id);
                    break;
                }
            }
        }
    }
    parry_sources.sort();
    from_tree.sort();
    empty_commands.sort();
    Ok(json!({
        "demon":{"speed":demon_speed,"degen":demon_degen,"damage":demon_damage,"quality":demon_quality},
        "from_tree":from_tree,"gem_requirements":gem_requirements,"stat_set_counts":stat_set_counts,"empty_commands":empty_commands,"parry":{"effect":parry,"range":parry_range,"sources":parry_sources},"support_colors":support_colors,"supports_with_quality":supports_with_quality,
        "unarmed": unarmed(lua,misc,&flag)?,
        "hollow_palm":misc.get::<Vec<Vec<f64>>>("hollowPalmAddedPhys")?,
        "offhands": offhands(lua)?,"sceptres":sceptres(lua)?,
        "staff_lightning":staff_lightning,"runic_tempering":runic_tempering,"sigil":sigil,"sigil_cap":sigil_cap,"tempest":tempest,"offerings":offerings,"pinnacle":pinnacle,"projectile_buffs":projectile_buffs,"barrage":barrage,"infernal":result_infernal,"chaos_debuffs":chaos_debuffs,"chaos_dps":chaos_dps,"utility":utility,"spells": result, "projectile_flag":flag.get::<u32>("Projectile")?, "cooldown_type":types.get::<u32>("Cooldown")?,"spell_type":types.get::<u32>("Spell")?,
        "arrow_gain":arrow_gain,"global_quality":global_quality,"display_alt_quality":display_alt_quality,"display_quality":display_quality,"alternate_quality":alternate_quality,"non_weapon_type":types.get::<u32>("NonWeaponAttack")?,
        "movement_type":types.get::<u32>("Movement")?,
        "ammo_type":types.get::<u32>("CrossbowAmmoSkill")?,
        "hazard_type":types.get::<u32>("Hazard")?,
        "grenade_type":types.get::<u32>("Grenade")?,"spell_flag":flag.get::<u32>("Spell")?,"thorns_flag":flag.get::<u32>("Thorns")?, "dot_flag":flag.get::<u32>("Dot")?,"spell_dot_flags":flag.get::<u32>("Dot")? | flag.get::<u32>("Spell")? | flag.get::<u32>("Cast")?,
        "unavailable_hits":unavailable_hits,"native_hits":native_hits,"action_types":action_types,"operators":operators,"supports": supports,
        "minions":minion_rules(lua,&skills,misc,&stat_map,minion_actions)?,
        "meta":{"freeze_duration":constants.get::<f64>("FreezeDuration")?,
            "penalty":constants.get::<f64>("FreezeThresholdModifier")?/100.,
            "penalty_duration":constants.get::<f64>("FreezeModifierDuration")?,
            "mirage":mirage,"totems":meta_totems,"triggers":energy_triggers,"supports":energy_supports},
        "reservations":reservations,
        "weapons": weapons,
        "attacks": attacks,
        "attack_flag": flag.get::<u32>("Attack")?, "cast_flag":flag.get::<u32>("Cast")?,
    }))
}

// A stat set can use a hit range for ailments alongside a separately
// scaled damage-per-minute stat. PoB removes hit, spell and attack flags
// from this damage unless the skill opts in.
fn periodic(
    set: &Table,
    flags: &Table,
    stats: &[String],
    level: &Table,
    misc: Option<&Table>,
) -> mlua::Result<Option<Value>> {
    let mut mask = flags.get::<u32>("Dot")?;
    if set.get::<Table>("baseFlags")?.get::<bool>("melee")? {
        mask |= flags.get::<u32>("Melee")?;
    }
    if stats
        .iter()
        .any(|k| k == "projectile_damage_modifiers_apply_to_skill_dot")
    {
        mask |= flags.get::<u32>("Projectile")?;
    }
    if let Some(base) = set.get::<Option<Table>>("baseMods")? {
        for entry in base.pairs::<u32, mlua::Value>() {
            if let mlua::Value::String(s) = entry?.1
                && s.to_str()? == "dotIsArea"
            {
                mask |= flags.get::<u32>("Area")?;
            }
        }
    }
    for (index, key) in stats.iter().enumerate() {
        let element = match key.as_str() {
            "base_physical_damage_to_deal_per_minute" => 0,
            "base_fire_damage_to_deal_per_minute" => 1,
            "base_cold_damage_to_deal_per_minute" => 2,
            _ => continue,
        };
        let rate = level.get::<f64>(index + 1)?;
        if rate > 0. {
            let rate = match level
                .get::<Table>("statInterpolation")?
                .get::<u32>(index + 1)?
            {
                1 => rate,
                3 => {
                    let n = level.get::<f64>("actorLevel")? - 1.;
                    let base = misc
                        .expect("player spell effectiveness")
                        .get::<Table>("gameConstants")?
                        .get::<f64>("SkillDamageBaseEffectiveness")?
                        * set.get::<Option<f64>>("baseEffectiveness")?.unwrap_or(1.);
                    let linear = set
                        .get::<Option<f64>>("incrementalEffectiveness")?
                        .unwrap_or_default();
                    let growth = set
                        .get::<Option<f64>>("damageIncrementalEffectiveness")?
                        .unwrap_or_default();
                    (base * (1. + linear * n) * (1. + growth).powf(n) * rate).round()
                }
                mode => panic!("unsupported periodic interpolation {mode}"),
            };
            if stats
                .iter()
                .any(|k| k == "spell_damage_modifiers_apply_to_skill_dot")
            {
                mask |= flags.get::<u32>("Spell")?;
            }
            return Ok(Some(
                json!({"element":element,"base":rate/60.,"flags":mask}),
            ));
        }
    }
    Ok(None)
}

// Some spells inflict or consume Decay even with their projectile selected.
// Keep the damage and the Decay rates separate, as only the former scales
// with damage modifiers.
fn spell_dot(skill: &Table, index: usize, element: &str) -> mlua::Result<Value> {
    let set = skill.get::<Table>("statSets")?.get::<Table>(index)?;
    let stats = set
        .get::<Table>("stats")?
        .sequence_values::<String>()
        .collect::<mlua::Result<Vec<_>>>()?;
    let decay = stats.iter().any(|s| {
        matches!(
            s.as_str(),
            "base_decay_to_inflict_per_minute" | "base_decay_to_consume_per_minute"
        )
    });
    let decay_only = stats
        .iter()
        .any(|s| s == "base_decay_to_inflict_per_minute")
        && !stats
            .iter()
            .any(|s| s.starts_with("base_chaos_damage_to_deal_per_minute"));
    let scales_with_spell = decay_only
        || stats
            .iter()
            .any(|k| k == "spell_damage_modifiers_apply_to_skill_dot");
    let mut constant_damage = 0.;
    let damage_key = format!("base_{element}_damage_to_deal_per_minute");
    let mut duration = None;
    for row in set
        .get::<Table>("constantStats")?
        .sequence_values::<Table>()
    {
        let row = row?;
        if row.get::<String>(1)? == damage_key {
            constant_damage += row.get::<f64>(2)? / 60.;
        }
        if row.get::<String>(1)? == "base_skill_effect_duration" {
            duration = Some(row.get::<f64>(2)? / 1000.);
        }
    }
    let mut levels = vec![];
    for level in set.get::<Table>("levels")?.sequence_values::<Table>() {
        let level = level?;
        let rate = |key: &str| -> mlua::Result<f64> {
            if let Some(i) = stats.iter().position(|s| s == key) {
                assert_eq!(
                    level.get::<Table>("statInterpolation")?.get::<u32>(i + 1)?,
                    1
                );
                return Ok(level.get::<f64>(i + 1)? / 60.);
            }
            Ok(0.)
        };
        levels.push(json!({
            "base":constant_damage+rate(&damage_key)?,
            "bonus":rate("base_chaos_damage_to_deal_per_minute_if_target_has_decay")?,
            "inflicted":rate("base_decay_to_inflict_per_minute")?,
            "removed":rate("base_decay_to_consume_per_minute")?,
        }));
    }
    Ok(
        json!({"decay":decay,"scales_with_spell":scales_with_spell,"part":if decay_only{0}else{index},"projectile":set.get::<Table>("baseFlags")?.get::<bool>("projectile")?, "duration":duration, "levels":levels}),
    )
}

fn weapons(
    lua: &Lua,
    flag: &Table,
    defaults: &Table,
    displays: &Table,
    gems: &[Value],
) -> mlua::Result<Value> {
    let info = data_table(lua, &lua.create_table()?, "weaponTypeInfo")?;
    let bases = lua.create_table()?;
    for name in [
        "bow", "crossbow", "mace", "spear", "staff", "sword", "dagger", "talisman", "traptool",
    ] {
        file(lua, &format!("Bases/{name}"))?.call::<()>(bases.clone())?;
    }
    let mut result = BTreeMap::<String, Vec<Value>>::new();
    for entry in bases.pairs::<String, Table>() {
        let (id, base) = entry?;
        let Some(w) = base.get::<Option<Table>>("weapon")? else {
            continue;
        };
        let kind = base.get::<String>("type")?;
        let class = base
            .get::<Option<String>>("subType")?
            .unwrap_or_else(|| kind.clone());
        let class = if kind == "Trap" {
            "TrapTool"
        } else {
            class.as_str()
        };
        let Some(grants) = defaults.get::<Option<Table>>(class)? else {
            continue;
        };
        let mut skills = BTreeMap::new();
        for entry in grants.pairs::<String, Table>() {
            let (off, ids) = entry?;
            let mut matches = vec![];
            for id in ids.sequence_values::<String>() {
                let id = id?;
                if let Some(gem) = gems.iter().find(|g| g["id"] == id) {
                    matches.push(&gem["skill"]);
                }
            }
            skills.insert(off, matches);
        }
        // CalcActiveSkill:getWeaponFlags combines the family with weapon
        // properties stored above bit 31, independent of the hit's own tags.
        let weapon = info.get::<Table>(kind.as_str())?;
        let mask = flag.get::<u64>(weapon.get::<String>("flag")?)?
            | flag.get::<u64>(if weapon.get::<bool>("oneHand")? {
                "Weapon1H"
            } else {
                "Weapon2H"
            })?
            | flag.get::<u64>(if weapon.get::<bool>("melee")? {
                "WeaponMelee"
            } else {
                "WeaponRanged"
            })?;
        let mut damage = vec![];
        for t in ["Physical", "Fire", "Cold", "Lightning", "Chaos"] {
            damage.push([
                w.get::<Option<f64>>(format!("{t}Min"))?.unwrap_or(0.),
                w.get::<Option<f64>>(format!("{t}Max"))?.unwrap_or(0.),
            ]);
        }
        let parry = if let Some(display) = displays
            .get::<Option<Table>>(kind.as_str())?
            .map(|t| t.get::<Option<Table>>("Grants Skill: Parry"))
            .transpose()?
            .flatten()
        {
            let game_id = display.get::<String>("gameId")?;
            let gem = gems
                .iter()
                .find(|g| g["id"] == game_id)
                .expect("weapon Parry skill");
            let implicit = base
                .get::<Option<String>>("implicit")?
                .is_some_and(|s| s.lines().any(|l| l == "Grants Skill: Parry"));
            Some(json!([
                gem["skill"],
                display.get::<bool>("offHandOnly")?,
                implicit
            ]))
        } else {
            None
        };
        result.entry(base.get::<String>("name")?).or_default().push(gear_base(&id,&base,json!({"kind":kind,"melee":weapon.get::<bool>("melee")?,"flags":mask,"defaults":skills,"damage":damage,"parry":parry,
            "range":w.get::<Option<f64>>("Range")?,"reload":w.get::<Option<f64>>("ReloadTimeBase")?,"rate":w.get::<f64>("AttackRateBase")?,"crit":w.get::<f64>("CritChanceBase")?}))?);
    }
    Ok(sorted_bases(result))
}

// PoB stores the shot and its ammunition as two effects of the same gem.
// The default attack lists the shot first, ammunition gems list the loader first.
fn ammunition(loader: &Table, shot: &str, types: &Table) -> mlua::Result<Value> {
    let set = loader.get::<Table>("statSets")?.get::<Table>(1)?;
    let mut reload = 1.;
    // Requiem explicitly has no ammunition. Its linked loader still supplies
    // a reload time and its firing action reports a zero base bolt count.
    let no_ammo = set
        .get::<Table>("stats")?
        .sequence_values::<String>()
        .collect::<mlua::Result<Vec<_>>>()?
        .iter()
        .any(|k| k == "crossbow_ammo_has_no_ammo");
    let mut count = no_ammo.then_some(0);
    for row in set
        .get::<Table>("constantStats")?
        .sequence_values::<Table>()
    {
        let row = row?;
        match row.get::<String>(1)?.as_str() {
            "base_number_of_crossbow_bolts" => count = Some(row.get::<u32>(2)?),
            "active_skill_reload_speed_+%_final" => reload += row.get::<f64>(2)? / 100.,
            _ => (),
        }
    }
    let index = set
        .get::<Table>("stats")?
        .sequence_values::<String>()
        .collect::<mlua::Result<Vec<_>>>()?
        .iter()
        .position(|s| s == "base_number_of_crossbow_bolts");
    let mut bolts = vec![];
    for level in set.get::<Table>("levels")?.sequence_values::<Table>() {
        let level = level?;
        bolts.push(match index {
            Some(i) => level.get::<u32>(i + 1)?,
            None => count.expect("missing bolt count"),
        });
    }
    Ok(
        json!({"repeatable":repeatable(loader,types)?,"movement":movement(loader,&set,types)?,"name":loader.get::<String>("name")?,"shot":shot,"reload":reload,"bolts":bolts}),
    )
}

fn shield_damage(set: &Table, level: usize, l: &Table, stat_map: &Table) -> mlua::Result<Value> {
    let stats = set
        .get::<Table>("stats")?
        .sequence_values::<String>()
        .collect::<mlua::Result<Vec<_>>>()?;
    let values = set.get::<Table>("levels")?.get::<Table>(level)?;
    let mut base = [0.; 2];
    let mut added = [0.; 2];
    let mut divisor = 0.;
    let mut evasion = false;
    let mut read = |key: &str, value: f64| {
        for (j, end) in ["minimum", "maximum"].iter().enumerate() {
            if key == format!("off_hand_weapon_{end}_physical_damage") {
                base[j] = value;
            }
            if let Some(per) =
                key.strip_prefix(&format!("off_hand_{end}_added_physical_damage_per_"))
            {
                divisor = per
                    .split('_')
                    .next()
                    .unwrap()
                    .parse::<f64>()
                    .expect("shield divisor");
                evasion = per.contains("evasion_rating");
                // Only mapped per-stat bonuses participate in the PoB calculation.
                if stat_map.contains_key(key).expect("shield stat") {
                    added[j] = value;
                }
            }
        }
    };
    for (i, key) in stats.iter().enumerate() {
        if let Some(value) = values.get::<Option<f64>>(i + 1)? {
            read(key, value);
        }
    }
    for entry in set
        .get::<Table>("constantStats")?
        .sequence_values::<Table>()
    {
        let row = entry?;
        read(&row.get::<String>(1)?, row.get::<f64>(2)?);
    }
    assert!(divisor > 0.);
    Ok(
        json!({"base":base,"added":added,"divisor":divisor,"evasion":evasion,
        "time":l.get::<f64>("attackTime")?/1000.,"crit":l.get::<f64>("critChance")?}),
    )
}

// Repeated stat names in one stat set are added before the More multiplier.
fn level_modifiers(set: &Table, stats: &[String], level: &Table) -> mlua::Result<Vec<Value>> {
    let mut totals = BTreeMap::<_, f64>::new();
    let key = |name: &str| match name {
        "active_skill_consume_enemy_fully_broken_armour_to_gain_hit_damage_stun_multiplier_+%" => {
            Some(("BrokenArmourStun", "MORE"))
        }
        "lightning_strike_damage_+%_final_when_charged" => Some(("DamageOnPowerConsumed", "BASE")),
        "lightning_strike_damage_+%_final_per_power_charge" => {
            Some(("DamagePerPowerConsumed", "BASE"))
        }
        "spiral_volley_damage_+%_final_when_frenzy_charges_consumed" => {
            Some(("DamageOnFrenzyConsumed", "BASE"))
        }
        "spiral_volley_damage_+%_final_per_frenzy_charge_consumed" => {
            Some(("DamagePerFrenzyConsumed", "BASE"))
        }
        "flicker_strike_additional_flickers_from_power_charges" => {
            Some(("FlickersPerPowerConsumed", "BASE"))
        }
        "melee_range_+" => Some(("StrikeRange", "BASE")),
        "melee_weapon_range_+" => Some(("MeleeWeaponRange", "BASE")),
        "chance_to_gain_1_more_charge_%" => Some(("AdditionalChargeChance", "BASE")),
        "apply_X_armour_break_on_hit" => Some(("ArmourBreakPerHit", "BASE")),
        "active_skill_shock_effect_+%_final" => Some(("EnemyShockMagnitude", "MORE")),
        "active_skill_chill_effect_+%_final" => Some(("EnemyChillMagnitude", "MORE")),
        "shield_charge_hit_damage_stun_multiplier_when_fully_charged_+%_final"
        | "active_skill_hit_damage_stun_multiplier_+%_final" => {
            Some(("EnemyHeavyStunBuildup", "MORE"))
        }
        "active_skill_hit_damage_freeze_multiplier_+%_final" => {
            Some(("EnemyFreezeBuildup", "MORE"))
        }
        "active_skill_electrocutes_as_though_dealt_damage_+%_final" => {
            Some(("EnemyElectrocuteBuildup", "MORE"))
        }
        "active_skill_pins_as_though_dealt_damage_+%_final" => Some(("EnemyPinBuildup", "MORE")),
        _ => None,
    };
    if let Some(constants) = set.get::<Option<Table>>("constantStats")? {
        for row in constants.sequence_values::<Table>() {
            let row = row?;
            let name = row.get::<String>(1)?;
            if let Some(stat) = key(&name) {
                *totals.entry((name, stat)).or_default() += row.get::<f64>(2)?;
            }
        }
    }
    for (i, name) in stats.iter().enumerate() {
        if let Some(stat) = key(name) {
            *totals.entry((name.clone(), stat)).or_default() += level.get::<f64>(i + 1)?;
        }
    }
    Ok(totals
        .into_iter()
        .map(|((_, (stat, kind)), value)| json!([stat, kind, value, 0, false]))
        .collect())
}

const NATIVE_WEAPON_HITS: &[&str] = &["InfernalCryPlayer"];
const PAIRED_WEAPON_HITS: &[(&str, u8)] = &[
    ("SupportCloudOfVipersPlayer", 1),
    ("SupportSplinteringIcePlayer", 2),
];
const WEAPON_TRIGGERS: &[(&str, &str)] = &[
    ("SupportExplosiveRetreatPlayer", "Unconfigured"),
    ("SupportFistOfKalguurPlayer", "Unconfigured"),
    ("SupportSevirasWrathPlayer", "Unconfigured"),
    ("SupportInfernalEmpowermentPlayer", "Unconfigured"),
    ("SupportLunarBombardmentPlayer", "Unconfigured"),
    ("SupportStompingGroundPlayer", "Unconfigured"),
    ("SupportVolatileShadesPlayer", "Unconfigured"),
    ("SupportArmourExplosionPlayer", "Unconfigured"),
    ("SupportArmourImplosionPlayer", "Unconfigured"),
    ("SupportBladeEruptionPlayer", "Unconfigured"),
    ("SupportCaltropsPlayer", "Unconfigured"),
    ("SupportDismemberPlayer", "Unconfigured"),
    ("SupportDismemberPlayerTwo", "Unconfigured"),
    ("SupportGougePlayer", "Unconfigured"),
    ("SupportGroundingRodPlayer", "Unconfigured"),
    ("SupportImpalingBladePlayer", "Unconfigured"),
    ("SupportImpalingBladePlayerTwo", "Unconfigured"),
    ("SupportImpalingBladePlayerThree", "Unconfigured"),
    ("SupportPoisonSporesPlayer", "Unconfigured"),
    ("SupportRuneforgedBladesPlayer", "Unconfigured"),
    ("SupportBrambleslamPlayer", "Use"),
    ("SupportCraterPlayer", "Use"),
    ("SupportVolcanicEruptionPlayer", "Ignited"),
];
fn attacks(
    skills: &Table,
    flag: &Table,
    linked_effects: &Table,
    channel: u32,
    types: &Table,
    stat_map: &Table,
    totem_life: &Table,
) -> mlua::Result<Value> {
    let mut granted = std::collections::BTreeSet::new();
    for &id in NATIVE_WEAPON_HITS {
        granted.insert(
            linked_effects
                .get::<Table>(id)?
                .get::<String>("additionalGrantedEffectId1")?,
        );
    }
    for &(id, index) in PAIRED_WEAPON_HITS {
        granted.insert(
            linked_effects
                .get::<Table>(id)?
                .get::<String>(format!("additionalGrantedEffectId{index}"))?,
        );
    }
    for &(id, _) in WEAPON_TRIGGERS {
        granted.insert(
            linked_effects
                .get::<Table>(id)?
                .get::<String>("additionalGrantedEffectId1")?,
        );
    }
    let dual_only = types.get::<u32>("DualWieldOnly")?;
    let mut result = BTreeMap::new();
    for id in [
        "TemperWeaponCombustionPlayer",
        "RainOfBladesTriggeredPlayer",
        "SiegeOfTimePlayer",
        "AnchorDropPlayer",
        "WeaponmasterTriggeredBladePillarPlayer",
        "TriggeredBuriedBladeFromFrenzyChargePlayer",
        "ChaosSpearTriggerChaosSurgePlayer",
        "TrapConduitBeamPlayer",
        "ReleaseDartsPlayer",
        "ElementalExpressionTriggeredPlayer",
        "AmazonTriggerElementalSurgePlayer",
        "EngulfedInDarknessFromHitWithChaosSkillsPlayer",
        "TriggeredFleshChunksOnKillPlayer",
        "GeminiSurgePlayer",
        "HollowResonancePlayer",
        "IceFragmentsPlayer",
        "TriggeredImpalingBladeOnStunPlayer",
        "TriggeredMoltenShowerPlayer",
        "TriggeredMoonbeamFromPowerChargePlayer",
        "ReleaseToxinsPlayer",
        "SandDiskPlayer",
        "SmashToSmithereensPlayer",
        "TriggeredToxicPustuleOnPoisonPlayer",
        "VividStampedePlayer",
        "BatwingBrumePlayer",
        "BonespearFieldPlayer",
        "CrushingFearPlayer",
        "DuplicityPlayer",
        "FragmentsOfThePastPlayer",
        "GuillotineDropPlayer",
        "HollowFocusPlayer",
        "MaligarosPerfectionPlayer",
        "MoltenForgeFallPlayer",
        "PhantasmalArrowPlayer",
        "RighteousDescentPlayer",
        "ShatteringSpitePlayer",
        "SiegeOfSandsPlayer",
        "NightfallSoaringMidnightPlayer",
        "StarbornOnslaughtPlayer",
        "TasaliosChargePlayer",
        "VoltaicBarrierPlayer",
        "AcidicConcoctionPlayer",
        "BleedingConcoctionPlayer",
        "ExplosiveConcoctionPlayer",
        "FulminatingConcoctionPlayer",
        "ShatteringConcoctionPlayer",
        "AncestralWarriorTotemPlayer",
        "MetaMortarCannonPlayer",
        "ShockwaveTotemPlayer",
        "ArtilleryBallistaPlayer",
        "SiegeBallistaPlayer",
        "ShrapnelTrapThrowPlayer",
        "FireTrapThrowPlayer",
        "ClusterTrapThrowPlayer",
        "ElectrocutionTrapThrowPlayer",
        "FreezingTrapThrowPlayer",
        "ConcussiveTrapThrowPlayer",
        "PoisonTrapThrowPlayer",
        "NullTrapThrowPlayer",
        "WeaverTrapThrowPlayer",
        "WolfCrossSlashPlayer",
        "WyvernDevourPlayer",
        "WyvernFlameBreathPlayer",
        "FuriousSlamPlayer",
        "BearFuryOfTheMountainPlayer",
        "LunarAssaultPlayer",
        "BearMaulPlayer",
        "MoltenCrashPlayer",
        "OilBarragePlayer",
        "WolfPouncePlayer",
        "BearRampagePlayer",
        "WyvernRendPlayer",
        "RollingMagmaPlayer",
        "WolfShredPlayer",
        "StormhuntPlayer",
        "WalkingCalamityPlayer",
        "WingBlastPlayer",
        "DestructiveLinkSkeletonBombadierMinion",
        "MeleeUnarmedPlayer",
        "MeleeBowPlayer",
        "ElectrocutingArrowPlayer",
        "EscapeShotPlayer",
        "FreezingSalvoPlayer",
        "MagneticSalvoPlayer",
        "RainOfArrowsPlayer",
        "ShockchainArrowPlayer",
        "SpiralVolleyPlayer",
        "TornadoShotPlayer",
        "ToxicGrowthPlayer",
        "VineArrowPlayer",
        "BlazingVortexPlayer",
        "BloodHuntPlayer",
        "CullTheWeakPlayer",
        "DisengagePlayer",
        "ElementalSunderingPlayer",
        "ExplosiveSpearPlayer",
        "FangsOfFrostPlayer",
        "GlacialLancePlayer",
        "LightningSpearPlayer",
        "PrimalStrikesPlayer",
        "RakePlayer",
        "RapidAssaultPlayer",
        "SpearOfSolarisPlayer",
        "SpearfieldPlayer",
        "StormLancePlayer",
        "ThunderousLeapPlayer",
        "TwisterPlayer",
        "WhirlingSlashPlayer",
        "WhirlwindLancePlayer",
        "WindSerpentsFuryPlayer",
        "FlickerStrikePlayer",
        "FrozenLocusPlayer",
        "GlacialCascadePlayer",
        "HandOfChayulaPlayer",
        "KillingPalmPlayer",
        "CracklingPalmPlayer",
        "GelidPalmPlayer",
        "ShatteringPalmPlayer",
        "SiphoningStrikePlayer",
        "StaggeringPalmPlayer",
        "TempestBellPlayer",
        "TempestFlurryPlayer",
        "VaultingImpactPlayer",
        "WaveOfFrostPlayer",
        "WhirlingAssaultPlayer",
        "GaleStrikePlayer",
        "EarthshatterPlayer",
        "BrinerotConduitPlayer",
        "ShadowIllusionPlayer",
        "VoidIllusionPlayer",
        "HonourboundBladeEmpowermentPlayer",
        "CulturalBannerKaruiPlayer",
        "CulturalBannerMarakethPlayer",
        "ToxicDomainPlayer",
        "MountedChargePlayer",
        "MutewindTempestPlayer",
        "RedbladeForgePlayer",
        "MetaHollowFormPlayer",
        "ForgeHammerPlayer",
        "HammerOfTheGodsPlayer",
        "LeapSlamPlayer",
        "MoltenBlastPlayer",
        "RollingSlamPlayer",
        "StampedePlayer",
        "SunderPlayer",
        "VolcanicFissurePlayer",
        "ShieldBlockPlayer",
        "ParryPlayer",
        "ShieldWallPlayer",
        "ShieldThrowPlayer",
        "ResonatingShieldPlayer",
        "ShieldChargePlayer",
        "ExplosiveGrenadePlayer",
        "ClusterGrenadePlayer",
        "FlashGrenadePlayer",
        "OilGrenadePlayer",
        "ShockGrenadePlayer",
        "ToxicGrenadePlayer",
        "SulphiteGrenadePlayer",
        "DetonatingArrowPlayer",
        "SuperchargedSlamPlayer",
        "SnipePlayer",
        "PerfectDrawPlayer",
        "PerfectStrikePlayer",
        "GatheringStormPlayer",
        "PerfectSquallPlayer",
        "GravenStakesAmmoPlayer",
        "CrossbowRequiemAmmoPlayer",
        "MeleeGrenadeLauncherPlayer",
        "KineticOverloadPlayer",
        "MeleeCrossbowPlayer",
        "ExplosiveShotAmmoPlayer",
        "ArmourPiercingBoltsAmmoPlayer",
        "FragmentationRoundsAmmoPlayer",
        "GalvanicRoundsAmmoPlayer",
        "GlacialBoltAmmoPlayer",
        "HailstormRoundsAmmoPlayer",
        "HighVelocityRoundsAmmoPlayer",
        "IceShardsAmmoPlayer",
        "IncendiaryShotAmmoPlayer",
        "PermafrostBoltsAmmoPlayer",
        "PlasmaBlastAmmoPlayer",
        "RapidShotAmmoPlayer",
        "ShockburstShardsAmmoPlayer",
        "SiegeCascadeAmmoPlayer",
        "StormblastBoltsAmmoPlayer",
        "ArcticCyclonePlayer",
        "BladeConduitPlayer",
        "BladeOfNightPlayer",
        "BladePlungePlayer",
        "BladeVortexPlayer",
        "ChannelledBloodiedBladePlayer",
        "ChannelledSandScourPlayer",
        "ChargedSlashPlayer",
        "CobraLashPlayer",
        "CyclonePlayer",
        "EarthrendPlayer",
        "EngagePlayer",
        "EtherealKnivesPlayer",
        "EvisceratePlayer",
        "FangsOfAgnarDividePlayer",
        "GladiatorsProwessPlayer",
        "HaemorrhagePlayer",
        "InfernalStepPlayer",
        "Melee1HSwordPlayer",
        "Melee2HSwordPlayer",
        "MeleeDaggerDaggerPlayer",
        "MeleeDaggerPlayer",
        "MeleeSwordShieldPlayer",
        "MeleeSwordSwordPlayer",
        "NightmarePlayer",
        "ParrySwordPlayer",
        "ParryDaggerPlayer",
        "ParrySwordTwoHandPlayer",
        "RedirectionPlayer",
        "PerforatePlayer",
        "PestilentVolleyPlayer",
        "RainOfSteelPlayer",
        "RendingDashPlayer",
        "SandblastPlayer",
        "ShadowAssaultPlayer",
        "ShadowExtractionPlayer",
        "ShroudPlayer",
        "SkewerPlayer",
        "TearThroughRealityPlayer",
        "ViperStrikePlayer",
        "VipersBitePlayer",
        "WhirlingBladesPlayer",
        "WorldcutterPlayer",
        "Melee1HMacePlayer",
        "Melee2HMacePlayer",
        "MeleeMaceMacePlayer",
        "MeleeQuarterstaffPlayer",
        "MeleeSpearPlayer",
        "MeleeSpearOffHandPlayer",
        "SpearThrowPlayer",
        "HeraldOfThunderPlayer",
        "HeraldOfIcePlayer",
        "LightningArrowPlayer",
        "IceShotPlayer",
        "PoisonBurstArrowPlayer",
        "StormcallerArrowPlayer",
        "LightningRodPlayer",
        "GasArrowPlayer",
        "BoneshatterPlayer",
        "ArmourBreakerPlayer",
        "EarthquakePlayer",
        "IceStrikePlayer",
        "FallingThunderPlayer",
        "StormWavePlayer",
    ]
    .into_iter()
    .chain(granted.iter().map(String::as_str))
    {
        let mut ammo = None;
        let mut costs = None;
        let mut shot = id.to_owned();
        if id.ends_with("AmmoPlayer") || id == "MeleeCrossbowPlayer" {
            let gem = linked_effects.get::<Table>(id)?;
            let other = gem.get::<String>("additionalGrantedEffectId1")?;
            let order = gem.get::<Option<Vec<u32>>>("grantedEffectDisplayOrder")?;
            let loader = if id == "MeleeCrossbowPlayer" {
                assert!(order.is_none(), "changed action order for {id}");
                skills.get::<Table>(other)?
            } else {
                assert_eq!(
                    order.as_deref(),
                    Some([1, 0].as_slice()),
                    "changed action order for {id}"
                );
                shot = other;
                skills.get::<Table>(id)?
            };
            ammo = Some(ammunition(&loader, &shot, types)?);
            costs = Some(loader.get::<Table>("levels")?);
        }
        // Traps expose triggered effects first, followed by the throw. Each
        // effect can have its own stat sets. Keep both original indices for XML.
        let trap = id.ends_with("TrapThrowPlayer");
        let source = skills.get::<Table>(id)?;
        // Meta totems link a support instead of a second native hit.
        let totem = source
            .get::<Option<usize>>("skillTotemId")?
            .filter(|_| id != "AncestralWarriorTotemPlayer");
        let all_actions = matches!(
            id,
            "BrinerotConduitPlayer"
                | "RedbladeForgePlayer"
                | "MutewindTempestPlayer"
                | "ShadowIllusionPlayer"
                | "VoidIllusionPlayer"
                | "HonourboundBladeEmpowermentPlayer"
                | "CulturalBannerKaruiPlayer"
                | "CulturalBannerMarakethPlayer"
                | "ToxicDomainPlayer"
        );
        let paired = matches!(
            id,
            "BladeOfNightPlayer"
                | "NightmarePlayer"
                | "ShadowAssaultPlayer"
                | "ShadowExtractionPlayer"
                | "ViperStrikePlayer"
                | "BladePlungePlayer"
                | "EarthrendPlayer"
                | "EscapeShotPlayer"
                | "ShatteringPalmPlayer"
                | "StaggeringPalmPlayer"
                | "StormhuntPlayer"
                | "WalkingCalamityPlayer"
                | "WolfShredPlayer"
                | "DuplicityPlayer"
                | "FragmentsOfThePastPlayer"
                | "MoltenForgeFallPlayer"
                | "NightfallSoaringMidnightPlayer"
                | "SiegeOfSandsPlayer"
                | "VoltaicBarrierPlayer"
        );
        let linked = all_actions || trap || paired || totem.is_some() || id == "SiegeOfTimePlayer";
        let actions = if linked {
            let gem = linked_effects.get::<Table>(id)?;
            let order =
                if let Some(order) = gem.get::<Option<Vec<usize>>>("grantedEffectDisplayOrder")? {
                    order
                } else if all_actions {
                    let mut indices = vec![0];
                    while gem.contains_key(format!("additionalGrantedEffectId{}", indices.len()))? {
                        indices.push(indices.len());
                    }
                    indices
                } else if trap {
                    vec![0]
                } else {
                    vec![0, 1]
                };
            order
                .into_iter()
                .map(|i| {
                    if i == 0 {
                        Ok(id.to_string())
                    } else {
                        gem.get::<String>(format!("additionalGrantedEffectId{i}"))
                    }
                })
                .collect::<mlua::Result<Vec<_>>>()?
        } else {
            vec![shot]
        };
        let source_levels = skills.get::<Table>(id)?.get::<Table>("levels")?;
        let mut parts = vec![];
        for (action, effect) in actions.into_iter().enumerate() {
            // This subskill has its own weapon restriction and is not a trap hit.
            if trap && effect == "EngulfedInDarknessPlayer" {
                continue;
            }
            let skill = skills.get::<Table>(effect.as_str())?;
            let tags = skill.get::<Table>("skillTypes")?;
            let eligible = warcry_eligible(&tags, types)?;
            let empower = eligible && tags.get::<bool>(types.get::<u32>("Melee")?)?;
            let mut form = None;
            for name in ["Bear", "Wolf", "Wyvern"] {
                if skill
                    .get::<Table>("skillTypes")?
                    .get::<bool>(types.get::<u32>(name)?)?
                {
                    form = Some(name);
                }
            }
            let sets = skill.get::<Table>("statSets")?;
            for index in 1..=sets.raw_len() {
                let set = sets.get::<Table>(index)?;
                // Use the upstream stat set index even when a part is skipped.
                if index > 1
                    && (!set.get::<Table>("baseFlags")?.get::<bool>("attack")?
                        || matches!((id, index), ("OilGrenadePlayer" | "VineArrowPlayer", 2)))
                {
                    continue;
                }
                let label = set.get::<String>("label")?;
                let flags = set.get::<Table>("baseFlags")?;
                // The placement action is a cast. Only the attack performed
                // by the placed totem uses the attack and weapon flags.
                let mut mask = if totem.is_some() && action == 0 {
                    flag.get::<u32>("Cast")?
                } else {
                    flag.get::<u32>("Attack")?
                        | flag.get::<u32>("Hit")?
                        | flag.get::<u32>("Weapon")?
                };
                for (key, name) in [
                    ("projectile", "Projectile"),
                    ("area", "Area"),
                    ("melee", "Melee"),
                    ("melee", "MeleeHit"),
                ] {
                    if flags.get::<bool>(key)? {
                        mask |= flag.get::<u32>(name)?;
                    }
                }
                let mut conversion = [0.; 5];
                let shield = flags.get::<bool>("shieldAttack")?;
                if shield {
                    mask &= !flag.get::<u32>("Weapon")?;
                }
                let mut energy_factor = 1.;
                let mut exposure: f64 = 0.;
                let mut native_seals = None;
                let mut gain_fire = 0.;
                let mut interval: f64 = 0.;
                let base_stats = set
                    .get::<Table>("stats")?
                    .sequence_values::<String>()
                    .collect::<mlua::Result<Vec<_>>>()?;
                let ailment_only = flags.get::<bool>("fakeHit")?
                    || base_stats
                        .iter()
                        .any(|s| s == "display_statset_no_hit_damage");
                let always_hit = base_stats.iter().any(|s| s == "global_always_hit");
                let can_cull = base_stats
                    .iter()
                    .any(|s| s == "kill_enemy_on_hit_if_under_10%_life");
                let mut grants_rage = false;
                for other in skill.get::<Table>("statSets")?.sequence_values::<Table>() {
                    if let Some(constants) = other?.get::<Option<Table>>("constantStats")? {
                        for entry in constants.sequence_values::<Table>() {
                            let row = entry?;
                            if row.get::<String>(1)? == "active_skill_energy_generated_+%_final" {
                                energy_factor = 1. + row.get::<f64>(2)? / 100.;
                            }
                            if row.get::<String>(1)? == "gain_x_rage_on_attack_hit" {
                                grants_rage = true;
                            }
                            if row.get::<String>(1)? == "all_exposure_on_hit_magnitude" {
                                exposure = exposure.max(row.get::<f64>(2)?);
                            }
                        }
                    }
                }
                let mut min_channel = 0.;
                let mut stage_dps = 0.;
                let mut independent_cooldown = false;
                if let Some(base) = set.get::<Option<Table>>("baseMods")? {
                    for entry in base.pairs::<u32, mlua::Value>() {
                        match entry?.1 {
                            mlua::Value::Number(time) => min_channel = time,
                            mlua::Value::String(value) => {
                                if value.to_str()? == "CooldownDoesNotLimitSkillSpeed" {
                                    independent_cooldown = true;
                                }
                                if let Some(factor) = value.to_str()?.strip_prefix("StageDPS=") {
                                    stage_dps = factor.parse::<f64>().expect("stage DPS");
                                }
                            }
                            _ => (),
                        }
                    }
                }
                let mut whirlwind = None;
                let mut windstorm_gain = 0.;
                let mut unique_damage = 0.;
                let mut max_stages = 0;
                let mut stage_damage = 0.;
                let mut timing = tags
                    .get::<bool>(types.get::<u32>("PerfectTiming")?)?
                    .then_some(0.);
                let perfect = base_stats.iter().any(|key| key == "perfectly_timed");
                let mut stage_fire = 0.;
                // CalcOffence reports zero rate for instant actions without a trigger rate.
                let mut part_speed = if skill.get::<Option<f64>>("castTime")? == Some(0.) {
                    0.
                } else {
                    1.
                };
                let mut dual_speed = 1.;
                let mut dual_damage = 1.;
                let mut double_hits = false;
                let unarmed = id == "MeleeUnarmedPlayer"
                    || skill
                        .get::<Option<BTreeMap<String, bool>>>("weaponTypes")?
                        .is_some_and(|w| w.len() == 1 && w.contains_key("None"))
                    // A support-granted weapon hit retains the source weapon
                    // even if its unarmed fallback replaces the class base.
                    || (!granted.contains(id) && base_stats.iter().any(|stat| {
                        stat == "replace_main_hand_unarmed_attack_stats_with_nothing_type"
                    }));
                if unarmed {
                    mask &= !flag.get::<u32>("Weapon")?;
                    mask |= flag.get::<u32>("Unarmed")?;
                }
                if let Some(stats) = set.get::<Option<Table>>("constantStats")? {
                    for row in stats.sequence_values::<Table>() {
                        let row = row?;
                        let key = row.get::<String>(1)?;
                        match key.as_str() {
                            "windstorm_gain_all_damage_%_as_corresponding_element_if_empowered" => {
                                windstorm_gain = row.get::<f64>(2)?;
                            }
                            "sandstorm_swipe_storm_damage_+%_final_per_stage" => {
                                if let Some(map) = set.get::<Option<Table>>("statMap")?
                                    && let Some(rule) = map.get::<Option<Table>>(key.as_str())?
                                    && let Some(limit) = rule.get::<Option<u32>>(1)?
                                {
                                    whirlwind = Some((row.get::<f64>(2)?, limit));
                                }
                            }
                            "perfect_strike_timing_window_base_ms" if timing.is_some() => {
                                timing = Some(row.get::<f64>(2)? / 1000.)
                            }
                            "solaris_spear_pulse_delay_ms"
                            | "overcharged_spear_base_frequency_ms"
                            | "rain_of_arrows_delay_per_arrow"
                            | "rain_hit_delay_ms"
                            | "twister_hit_interval_ms"
                                if set.get::<Option<Table>>("statMap")?.is_some_and(|map| {
                                    map.contains_key(key.as_str()).expect("skill stat key")
                                }) =>
                            {
                                interval = interval.max(row.get::<f64>(2)? / 1000.)
                            }
                            "base_maximum_seals_for_skill" => {
                                native_seals = Some(row.get::<f64>(2)?)
                            }
                            "active_skill_base_all_damage_%_to_gain_as_fire" => {
                                gain_fire += row.get::<f64>(2)?
                            }
                            "base_minimum_channel_time_ms"
                                if flags.get::<bool>("channelRelease")? =>
                            {
                                min_channel = row.get::<f64>(2)? / 1000.
                            }
                            "skill_base_oil_exposure_-_to_total_elemental_resistance" => {
                                exposure = row.get::<f64>(2)?
                            }
                            "channelled_slam_max_stages"
                            | "detonating_arrow_max_number_of_stages" => {
                                max_stages = row.get::<u32>(2)?
                            }
                            "channelled_slam_damage_+%_final_per_stage" => {
                                stage_damage = row.get::<f64>(2)?
                            }
                            "detonating_arrow_all_damage_%_to_gain_as_fire_per_stage"
                                if set.get::<Table>("statMap")?.contains_key(
                                    "detonating_arrow_all_damage_%_to_gain_as_fire_per_stage",
                                )? =>
                            {
                                stage_fire = row.get::<f64>(2)?
                            }
                            "boneshatter_damage_+%_final_if_created_from_unique" => {
                                unique_damage = row.get::<f64>(2)?
                            }
                            "active_skill_attack_speed_+%_final"
                            | "supplementary_stat_container_attack_speed_+%_final" => {
                                part_speed *= 1. + row.get::<f64>(2)? / 100.
                            }
                            "active_skill_attack_speed_+%_final_while_dual_wielding" => {
                                dual_speed += row.get::<f64>(2)? / 100.
                            }
                            "active_skill_damage_+%_final_while_dual_wielding" => {
                                dual_damage += row.get::<f64>(2)? / 100.;
                                double_hits = true;
                            }
                            _ => (),
                        }
                        if let Some(to) =
                            key.strip_prefix("active_skill_base_physical_damage_%_to_convert_to_")
                        {
                            let index = ["physical", "fire", "cold", "lightning", "chaos"]
                                .iter()
                                .position(|&s| s == to)
                                .expect("conversion type");
                            conversion[index] += row.get::<f64>(2)? / 100.;
                        }
                    }
                }
                let mut levels = vec![];
                for entry in skill.get::<Table>("levels")?.sequence_values::<Table>() {
                    let l = entry?;
                    // CalcActiveSkill overlays the selected stat set on the gem level.
                    let part = set
                        .get::<Table>("levels")?
                        .get::<Option<Table>>(levels.len() + 1)?;
                    let value = |k: &str| -> mlua::Result<Option<f64>> {
                        if let Some(part) = &part
                            && let Some(n) = part.get::<Option<f64>>(k)?
                        {
                            return Ok(Some(n));
                        }
                        l.get::<Option<f64>>(k)
                    };
                    let shield_damage = if shield {
                        Some(shield_damage(&set, levels.len() + 1, &l, stat_map)?)
                    } else {
                        None
                    };
                    let mana = if let Some(costs) = &costs {
                        costs
                            .get::<Table>(levels.len() + 1)?
                            .get::<Option<Table>>("cost")?
                            .map(|c| c.get::<i32>("Mana"))
                            .transpose()?
                            .unwrap_or(0)
                    } else {
                        l.get::<Option<Table>>("cost")?
                            .map(|c| c.get::<Option<i32>>("Mana"))
                            .transpose()?
                            .flatten()
                            .unwrap_or_default()
                    };
                    let gain_cold = if let Some(col) = base_stats
                        .iter()
                        .position(|s| s == "active_skill_base_all_damage_%_to_gain_as_cold")
                    {
                        part.as_ref().unwrap_or(&l).get::<f64>(col + 1)?
                    } else {
                        0.
                    };
                    // Concoctions and palms add their level's damage to the class's
                    // unarmed base via SkillStatMap. The displayed throw time
                    // has no mapping in the reference calculation.
                    let mut hit_mods =
                        level_modifiers(&set, &base_stats, part.as_ref().unwrap_or(&l))?;
                    if unarmed {
                        for (col, stat) in base_stats.iter().enumerate() {
                            if !stat.starts_with("main_hand_weapon_")
                                && !stat.starts_with("attack_minimum_added_")
                                && !stat.starts_with("attack_maximum_added_")
                            {
                                continue;
                            }
                            let name = stat_map.get::<Table>(stat.as_str())?.get::<String>(1)?;
                            let damage = part.as_ref().unwrap_or(&l).get::<f64>(col + 1)?;
                            hit_mods.push(json!([name, "BASE", damage, 0, false]));
                        }
                    }
                    let repeat_interval = base_stats
                        .iter()
                        .position(|s| s == "base_cooldown_modifiable_repeat_interval_ms")
                        .and_then(|i| part.as_ref().and_then(|row| row.get::<f64>(i + 1).ok()))
                        .filter(|&ms| ms > 0.)
                        .map(|ms| ms / 1000.);
                    let ward = l
                        .get::<Option<Table>>("cost")?
                        .map(|c| c.get::<Option<i32>>("Ward"))
                        .transpose()?
                        .flatten()
                        .unwrap_or_default();
                    levels.push(json!({"ward":ward,"crit":if unarmed || granted.contains(id) {value("critChance")?}else{None},"life":l.get::<Option<Table>>("cost")?.map(|c|c.get::<Option<i32>>("Life")).transpose()?.flatten().unwrap_or_default(),"gain_cold":gain_cold,"gain_fire":gain_fire,"buildup":hit_mods,"periodic":periodic(&set,flag,&base_stats,part.as_ref().unwrap_or(&l),None)?,"requirement":if trap {source_levels.get::<Table>(levels.len()+1)?.get::<u32>("levelRequirement")?} else {l.get::<u32>("levelRequirement")?},
                "offhand_time":l.get::<Option<f64>>("attackTime")?.map(|v| v/1000.),
                "multiplier":value("baseMultiplier")?.unwrap_or(1.),
                "speed":1.+value("attackSpeedMultiplier")?.unwrap_or(0.)/100.,
                "extra_time":value("additionalAttackTime")?.unwrap_or(0.),
                "shield":shield_damage,"cooldown":l.get::<Option<f64>>("cooldown")?.or(repeat_interval),
                "stored":l.get::<Option<u32>>("storedUses")?.unwrap_or_default(),
                "mana_per_minute":l.get::<Option<Table>>("cost")?.map(|c|c.get::<Option<i32>>("ManaPerMinute")).transpose()?.flatten().unwrap_or_default(),
                "mana":mana}));
                }
                let weapons = if trap {
                    vec!["Trap".to_owned(), "Unarmed".to_owned()]
                } else if shield {
                    vec!["Shield".to_owned()]
                } else if unarmed {
                    vec!["Unarmed".to_owned()]
                } else if !skill.contains_key("weaponTypes")? {
                    assert!(
                        linked
                            || tags.get::<bool>(types.get::<u32>("Triggered")?)?
                            || (granted.contains(id)
                                && tags.get::<bool>(types.get::<u32>("SkillGrantedBySupport")?)?)
                            || matches!(
                                id,
                                "RighteousDescentPlayer"
                                    | "MountedChargePlayer"
                                    | "DestructiveLinkSkeletonBombadierMinion"
                            ),
                        "review unrestricted weapon eligibility for {id}"
                    );
                    Vec::new()
                } else {
                    skill
                        .get::<Table>("weaponTypes")?
                        .pairs::<String, bool>()
                        .map(|p| p.map(|(k, _)| k))
                        .collect::<mlua::Result<Vec<_>>>()?
                };
                let binding = linked.then_some((action + 1, &effect, index));
                let index = if linked { parts.len() + 1 } else { index };
                let totem_data = if let Some(key) = totem {
                    let mut duration = 0.;
                    let mut limit = 0.;
                    for raw in set
                        .get::<Table>("constantStats")?
                        .sequence_values::<Table>()
                    {
                        let pair = raw?;
                        match pair.get::<String>(1)?.as_str() {
                            "base_totem_duration" => duration = pair.get::<f64>(2)? / 1000.,
                            "base_number_of_totems_allowed" => limit = pair.get::<f64>(2)?,
                            _ => (),
                        }
                    }
                    Some(
                        json!({"roll":if action == 0 {Some(cast_rules(&skill,&set,types)?)}else{None},"ballista":tags.get::<bool>(types.get::<u32>("TotemsAreBallistae")?)?,"life":totem_life.get::<f64>(key)?,"duration":duration,"limit":limit,"cast":if action==0 {Some(skill.get::<f64>("castTime")?)}else{None}}),
                    )
                } else {
                    None
                };
                let mut part = json!({
                    "durations":durations(&skill,&set)?,"detonation":detonation(&skill,&set,types)?, "movement": movement(&skill,&set,types)? ,"area":area(&skill,&set)?,"trajectory":trajectory(&skill,&set,types)?,
                    "trap":flags.get::<bool>("trap")?,
                    "timing":timing,
                    "perfect":perfect,
                    "native_seals":native_seals,
                    "grants_rage":grants_rage,
                    "warcry_eligible":eligible,"slam":tags.get::<bool>(types.get::<u32>("Slam")?)?,"strike":tags.get::<bool>(types.get::<u32>("Strike")?)?,
                    "elemental":elemental_skill(&tags,types)?,"barrageable":tags.get::<bool>(types.get::<u32>("Barrageable")?)?,
                    "empower":empower,
                    "grenade":totem.is_none() && tags.get::<bool>(types.get::<u32>("Grenade")?)?,
                    "projectile":tags.get::<bool>(types.get::<u32>("Projectile")?)?,
                    "arrow":base_stats.iter().any(|key|key=="skill_can_fire_arrows"),
                    "ballista_skill":base_stats.iter().any(|key|key=="base_skill_is_ballistified"),
                    "totem":totem_data,
                    "binding":binding,
                    "form":form,
                    "independent_cooldown":independent_cooldown,
                    "stage_dps":stage_dps,
                    "max_stages":max_stages,
                    "stage_damage":stage_damage,
                    "stage_fire":stage_fire,
                    "no_hit":flags.get::<Option<bool>>("hit")?==Some(false),
                    "triggered":tags.get::<bool>(types.get::<u32>("Triggered")?)?,
                    "dual_only":skill.get::<Table>("skillTypes")?.get::<bool>(dual_only)?,
                    "main_only":types.get::<Option<u32>>("MainHandOnly")?.map(|key|tags.get::<bool>(key)).transpose()?.unwrap_or(false) || flags.get::<bool>("forceMainHand")?,
                    "repeatable":repeatable(&skill,types)?,"single_target":tags.get::<bool>(types.get::<u32>("MeleeSingleTarget")?)?,
                    "vaal":tags.get::<bool>(types.get::<u32>("Vaal")?)?,
                    "melee":flags.get::<bool>("melee")?,
                    "energy_factor":energy_factor,"ailment_only":ailment_only,
                    "part_speed":part_speed,
                    "whirlwind":whirlwind,
                    "windstorm_gain":windstorm_gain,
                    "unique_damage":unique_damage,
                    "part":index,
                    "label":label,
                    "quality":if matches!(id,"MetaMortarCannonPlayer"|"AncestralWarriorTotemPlayer") {Some(vec![])}else{quality(if linked {&skill} else {&source})?}
                });
                let details = json!({
                    "show_average":show_average(&set)?,
                    "ailment_mods":ailment_mods(&set)?,
                    "final_strike":base_stats.iter().any(|s|s=="is_final_strike"),
                    "always_hit":always_hit,
                    "can_cull":can_cull,
                    "interval":interval,
                    "exposure":exposure,
                    "min_channel":min_channel,
                    "ammo":ammo,
                    "channel":skill.get::<Table>("skillTypes")?.get::<bool>(channel)?,
                    "name":skill.get::<String>("name")?,
                    "flags":mask,
                    "weapons":weapons,
                    "conversion":conversion,
                    "dual_speed":dual_speed,
                    "dual_damage":dual_damage,
                    "double_hits":double_hits,
                    "granted":matches!(id,"ShieldBlockPlayer" | "ParryPlayer"),
                    "levels":levels
                });
                part["crystal_life"] = json!(crystal_life(&skill, &set, types)?);
                if let (Value::Object(main), Value::Object(extra)) = (&mut part, details) {
                    main.extend(extra);
                }
                parts.push(part);
            }
        }
        let mut primary = parts.remove(0);
        primary["alternates"] = json!(parts);
        result.insert(id, primary);
    }
    Ok(json!(result))
}

pub fn enemies(misc: &Table, bosses: Table) -> mlua::Result<Value> {
    let mut totals = [[0.; 3]; 2];
    for entry in bosses.pairs::<String, Table>() {
        let (_, boss) = entry?;
        for row in totals
            .iter_mut()
            .take(if boss.get::<bool>("isUber")? { 2 } else { 1 })
        {
            row[0] += boss.get::<f64>("armourMult")?;
            row[1] += boss.get::<f64>("evasionMult")?;
            row[2] += 1.;
        }
    }
    let multipliers = totals.map(|[a, e, n]| [(100. + a / n) / 100., (100. + e / n) / 100.]);
    let table = |key| {
        misc.get::<Table>(key)?
            .sequence_values::<f64>()
            .collect::<mlua::Result<Vec<_>>>()
    };
    let stats = misc.get::<Table>("characterConstants")?;
    Ok(
        json!({"armour":table("monsterArmourTable")?,"evasion":table("monsterEvasionTable")?,"bosses":multipliers,
        "presence_radius":stats.get::<f64>("base_presence_radius")?,
        "surrounded_minimum":misc.get::<Table>("gameConstants")?.get::<f64>("BaseRequiredEnemiesToBeConsideredSurrounded")?,
        "accuracy_per_level":stats.get::<f64>("accuracy_rating_per_level")?,
        "distance_penalty":-stats.get::<f64>("accuracy_rating_+%_final_at_max_distance_scaled")?,
        "reduction_cap":misc.get::<Table>("monsterConstants")?.get::<f64>("maximum_physical_damage_reduction_%")?}),
    )
}

// Read individual inline tables without initializing the planner UI.
pub fn data_table(lua: &Lua, misc: &Table, name: &str) -> mlua::Result<Table> {
    let path = "../../src/Modules/Data.lua";
    println!("cargo:rerun-if-changed={path}");
    let source = fs::read_to_string(path)?;
    let (_, start) = source
        .split_once(&format!("data.{name} = {{"))
        .unwrap_or_else(|| panic!("missing data.{name}"));
    let (body, _) = start.split_once("\n}").expect("end of data table");
    let env = lua.create_table()?;
    env.set("data", misc.clone())?;
    lua.load(format!("return {{{body}\n}}"))
        .set_environment(env)
        .eval::<Table>()
}
// PassiveSpec replaces ordinary Abyss nodes without consulting the seed.
// Read the same conqueror IDs, replacement text and versioned radii as PoB.
pub fn timeless(
    lua: &Lua,
    misc: &Table,
    version: &str,
    parser: &str,
    legion: &Table,
) -> mlua::Result<Value> {
    let versions = data_table(lua, misc, "jewelRadii")?;
    let parts = |s: &str| {
        let (a, b) = s.split_once('_').expect("tree version");
        (a.parse::<u32>().unwrap(), b.parse::<u32>().unwrap())
    };
    let (_, radii) = versions
        .pairs::<String, Table>()
        .collect::<mlua::Result<Vec<_>>>()?
        .into_iter()
        .filter(|(key, _)| parts(key) <= parts(version))
        .max_by_key(|(key, _)| parts(key))
        .expect("jewel radii");
    let multiplier = misc
        .get::<Table>("gameConstants")?
        .get::<f64>("PassiveTreeJewelDistanceMultiplier")?;
    let mut ranges = BTreeMap::new();
    for radius in radii.sequence_values::<Table>() {
        let radius = radius?;
        if radius.get::<f64>("inner")? == 0. {
            ranges.insert(
                radius.get::<String>("label")?,
                radius.get::<f64>("outer")? * multiplier,
            );
        }
    }
    let ids = parser
        .split_once("local conquerorList = ")
        .expect("conqueror list")
        .1
        .split_once("\n}")
        .unwrap()
        .0;
    let mut replacements = BTreeMap::new();
    for n in legion.get::<Table>("nodes")?.sequence_values::<Table>() {
        let n = n?;
        replacements.insert(
            n.get::<String>("id")?,
            json!({"name":n.get::<String>("dn")?,"stats":crate::strings(&n,"sd")?}),
        );
    }
    let mut keystones = BTreeMap::new();
    for row in lua
        .load(format!("return {ids}}}"))
        .eval::<Table>()?
        .pairs::<String, Table>()
    {
        let (name, owner) = row?;
        let kind = owner.get::<String>("type")?;
        let key = format!("{}_keystone_{}", kind, owner.get::<u32>("id")?);
        if let Some(effect) = replacements.get(&key) {
            keystones.insert(name, json!([kind == "abyss", effect]));
        }
    }
    Ok(json!({"radii":ranges,"keystones":keystones,"small":replacements["abyss_small_tribute"]}))
}
fn unarmed(lua: &Lua, misc: &Table, flags: &Table) -> mlua::Result<Value> {
    let table = data_table(lua, misc, "unarmedWeaponData")?;
    let mut data = BTreeMap::new();
    for entry in table.pairs::<u32, Table>() {
        let (id, w) = entry?;
        data.insert(id,json!({"kind":"Unarmed","melee":false,"flags":flags.get::<u32>("Unarmed")?,
            "defaults":{"Any":["MeleeUnarmedPlayer"]},
            "damage":[[w.get::<f64>("PhysicalMin")?,w.get::<f64>("PhysicalMax")?],[0,0],[0,0],[0,0],[0,0]],
            "crit":w.get::<f64>("CritChance")?,"rate":w.get::<f64>("AttackRate")?}));
    }
    Ok(json!(data))
}

fn sceptres(lua: &Lua) -> mlua::Result<BTreeMap<String, i32>> {
    let bases = lua.create_table()?;
    file(lua, "Bases/sceptre")?.call::<()>(bases.clone())?;
    let mut values = BTreeMap::new();
    for entry in bases.pairs::<String, Table>() {
        let (_, base) = entry?;
        let spirit = base.get::<i32>("spirit")?;
        let old = values.insert(base.get::<String>("name")?, spirit);
        assert!(old.is_none_or(|n| n == spirit));
    }
    Ok(values)
}
fn offhands(lua: &Lua) -> mlua::Result<Value> {
    let bases = lua.create_table()?;
    for name in ["shield", "focus", "quiver"] {
        file(lua, &format!("Bases/{name}"))?.call::<()>(bases.clone())?;
    }
    let mut types = BTreeMap::new();
    for pair in bases.pairs::<String, Table>() {
        let (_, base) = pair?;
        types.insert(base.get::<String>("name")?, base.get::<String>("type")?);
    }
    Ok(json!(types))
}
fn crystal_life(skill: &Table, set: &Table, types: &Table) -> mlua::Result<Option<Vec<f64>>> {
    if !skill
        .get::<Table>("skillTypes")?
        .get::<bool>(types.get::<u32>("IceCrystal")?)?
    {
        return Ok(None);
    }
    // Glacial Bolt's projectile has the skill type but no crystal life.
    if !set
        .get::<Vec<String>>("stats")?
        .iter()
        .any(|s| s == "frost_wall_maximum_life")
    {
        return Ok(Some(vec![0.; set.get::<Table>("levels")?.raw_len()]));
    }
    stat_column(set, "frost_wall_maximum_life").map(Some)
}

fn stat_column(set: &Table, stat: &str) -> mlua::Result<Vec<f64>> {
    let keys = set
        .get::<Table>("stats")?
        .sequence_values::<String>()
        .collect::<mlua::Result<Vec<_>>>()?;
    // Multiple columns may have the same key (e.g. Cold-Infused Spark).
    // CalcTools adds all of them before applying the stat map.
    let indices = keys
        .iter()
        .enumerate()
        .filter_map(|(i, k)| (k == stat).then_some(i + 1))
        .collect::<Vec<_>>();
    assert!(!indices.is_empty(), "missing level stat {stat}");
    set.get::<Table>("levels")?
        .sequence_values::<Table>()
        .map(|row| {
            let row = row?;
            let modes = row.get::<Table>("statInterpolation")?;
            let mut total = 0.;
            for &i in &indices {
                assert_eq!(modes.get::<i32>(i)?, 1, "{stat} interpolation");
                total += row.get::<f64>(i)?;
            }
            Ok(total)
        })
        .collect()
}
const AURA_STATS: [(&str, &str, &str); 5] = [
    (
        "ImpurityPlayer",
        "ChaosResist",
        "base_skill_buff_chaos_damage_resistance_%_to_apply",
    ),
    (
        "PurityOfFirePlayer",
        "FireResist",
        "base_skill_buff_fire_damage_resistance_%_to_apply",
    ),
    (
        "PurityOfIcePlayer",
        "ColdResist",
        "base_skill_buff_cold_damage_resistance_%_to_apply",
    ),
    (
        "PurityOfLightningPlayer",
        "LightningResist",
        "base_skill_buff_lightning_damage_resistance_%_to_apply",
    ),
    (
        "DisciplinePlayer",
        "EnergyShieldTotal",
        "base_skill_buff_total_maximum_energy_shield_+_to_apply",
    ),
];

const CURSE_STATS: [(&str, &str); 5] = [
    (
        "TemporalChainsPlayer",
        "base_skill_debuff_action_speed_+%_final_to_inflict",
    ),
    (
        "DespairPlayer",
        "base_skill_buff_chaos_damage_resistance_%_to_apply",
    ),
    (
        "ElementalWeaknessPlayer",
        "base_skill_buff_all_elements_resistance_%_to_apply",
    ),
    ("EnfeeblePlayer", "base_skill_buff_damage_+%_final_to_apply"),
    (
        "VulnerabilityPlayer",
        "base_skill_buff_total_armour_-_to_grant",
    ),
];

// Reservation is independent of which skill is selected in the sidebar.
// Read amounts and compatibility from the same gem records as the hit data.
fn reservations(
    lua: &Lua,
    skills: &Table,
    types: &Table,
    operators: [u32; 3],
    misc: &Table,
    linked_effects: &Table,
) -> mlua::Result<Value> {
    let mut active = BTreeMap::new();
    let mut support_targets = BTreeMap::new();
    let mut remnants = BTreeMap::new();
    let mut supports = BTreeMap::new();
    let mut curses = vec![];
    // The current multiplier divides by 30 despite the historical stat name.
    let trinity_skill = skills.get::<Table>("TrinityPlayer")?;
    let set = trinity_skill.get::<Table>("statSets")?.get::<Table>(1)?;
    let map = set.get::<Table>("statMap")?;
    let damage = "trinity_damage_+%_final_to_grant_per_50_resonance";
    let quality = trinity_skill
        .get::<Table>("qualityStats")?
        .get::<Table>(1)?;
    let speed = quality.get::<String>(1)?;
    let alt = trinity_skill
        .get::<Table>("altQualityStats")?
        .get::<Table>(1)?;
    assert_eq!(
        alt.get::<String>(1)?,
        "trinity_%_physical_damage_to_convert_to_random_element_granted"
    );
    let div = map
        .get::<Table>(damage)?
        .get::<Table>(1)?
        .get::<u32>("div")?;
    assert!(div > 0);
    let trinity = json!({
        "damage":stat_column(&set,damage)?, "div":div,
        "threshold":map.get::<Table>(speed)?.get::<Table>(1)?.get::<u32>("threshold")?,
        "speed":quality.get::<f64>(2)?, "conversion":alt.get::<f64>(2)?
    });
    let leylines = skills
        .get::<Table>("LeylinesPlayer")?
        .get::<Table>("statSets")?
        .get::<Table>(1)?;
    let drain = "skill_leylines_ward_degeneration_per_minute";
    let map = leylines.get::<Table>("statMap")?;
    // The damage column has no matching map entry in the pinned version.
    // Revisit both the calculation and its warning when the upstream keys agree.
    assert!(!map.contains_key("skill_leylines_damage_+%_final")?);
    let divisor = map.get::<Table>(drain)?.get::<f64>("div")?;
    let leyline_drain = stat_column(&leylines, drain)?
        .into_iter()
        .map(|n| n / divisor)
        .collect::<Vec<_>>();
    let regulation = skills.get::<Table>("ChargeRegulationPlayer")?;
    let set = regulation.get::<Table>("statSets")?.get::<Table>(1)?;
    let alt = regulation
        .get::<Table>("altQualityStats")?
        .get::<Table>(1)?;
    assert_eq!(
        alt.get::<String>(1)?,
        "charge_regulation_damage_per_charge_granted_+%"
    );
    // The current Power Charge stat differs from the key in statMap.
    // CalcPerform grants only the Frenzy and Endurance threshold buffs.
    let regulation = json!({
        "speed":stat_column(&set,"charge_mastery_skill_speed_+%_with_frenzy_charges")?,
        "defences":stat_column(&set,"charge_mastery_armour_evasion_energy_shield_+%_final_with_endurance_charges")?,
        "damage_per_charge":alt.get::<f64>(2)?
    });
    let berserk = skills.get::<Table>("BerserkPlayer")?;
    let set = berserk.get::<Table>("statSets")?.get::<Table>(1)?;
    let effect = berserk.get::<Table>("qualityStats")?.get::<Table>(1)?;
    let maximum = berserk.get::<Table>("altQualityStats")?.get::<Table>(1)?;
    assert_eq!(maximum.get::<String>(1)?, "berserk_maximum_rage_granted_+");
    let loss = "skill_base_life_loss_%_per_minute_per_rage_while_not_losing_rage_to_apply";
    let div = set
        .get::<Table>("statMap")?
        .get::<Table>(loss)?
        .get::<f64>("div")?;
    let berserk = json!({
        "rage_effect":stat_column(&set,&effect.get::<String>(1)?)?,
        "quality":effect.get::<f64>(2)?, "maximum":maximum.get::<f64>(2)?,
        "loss":constant(&set,loss,"BerserkPlayer")?/div,
    });
    let wind = "WindDancerPlayer";
    let set = skills
        .get::<Table>(wind)?
        .get::<Table>("statSets")?
        .get::<Table>(1)?;
    let wind_dancer = [
        constant(&set, "wind_dancer_maximum_number_of_stages", wind)?,
        constant(&set, "wind_dancer_evasion_rating_+%_final_per_stage", wind)?,
    ];
    let skill = skills.get::<Table>("PlagueBearerPlayer")?;
    let set = skill.get::<Table>("statSets")?.get::<Table>(1)?;
    let alt = skill.get::<Table>("altQualityStats")?.get::<Table>(1)?;
    let key = "poison_effect_+%_vs_non_poisoned_enemies";
    assert_eq!(alt.get::<String>(1)?, key);
    let threshold = set
        .get::<Table>("statMap")?
        .get::<Table>(key)?
        .get::<Table>(1)?
        .get::<u32>("threshold")?;
    let plague = json!({"capacity":stat_column(&set,"plague_bearer_maximum_stored_poison_damage")?,
        "threshold":threshold,"quality":alt.get::<f64>(2)?});
    let skill = skills.get::<Table>("CombatFrenzyPlayer")?;
    let set = skill.get::<Table>("statSets")?.get::<Table>(1)?;
    let alt = skill.get::<Table>("altQualityStats")?.get::<Table>(1)?;
    let key = "skill_combat_frenzy_x_ms_cooldown";
    assert_eq!(alt.get::<String>(1)?, key);
    let div = set
        .get::<Table>("statMap")?
        .get::<Table>(key)?
        .get::<f64>("div")?;
    assert!(div > 0.);
    let frenzy = json!({"cooldown":stat_column(&set,key)?,"quality":alt.get::<f64>(2)?,"div":div});
    let id = "MagmaBarrierPlayer";
    let skill = skills.get::<Table>(id)?;
    let set = skill.get::<Table>("statSets")?.get::<Table>(1)?;
    let quality = skill.get::<Table>("qualityStats")?.get::<Table>(1)?;
    let alt = skill.get::<Table>("altQualityStats")?.get::<Table>(1)?;
    assert_eq!(
        alt.get::<String>(1)?,
        "magma_barrier_maximum_block_chance_granted_%"
    );
    let magma = [
        constant(&set, &quality.get::<String>(1)?, id)?,
        quality.get::<f64>(2)?,
        alt.get::<f64>(2)?,
    ];
    let boon = skills
        .get::<Table>("AlchemistsBoonPlayer")?
        .get::<Table>("altQualityStats")?;
    let life = boon.get::<Table>(1)?;
    let mana = boon.get::<Table>(2)?;
    assert_eq!(
        life.get::<String>(1)?,
        "alchemists_boon_attack_speed_granted_+%_during_life_flask"
    );
    assert_eq!(
        mana.get::<String>(1)?,
        "alchemists_boon_cast_speed_granted_+%_during_mana_flask"
    );
    let boon = [life.get::<f64>(2)?, mana.get::<f64>(2)?];
    let id = "AttritionPlayer";
    let skill = skills.get::<Table>(id)?;
    let set = skill.get::<Table>("statSets")?.get::<Table>(1)?;
    let quality = skill.get::<Table>("qualityStats")?.get::<Table>(1)?;
    let cull = "skill_attrition_culling_strike_at_x_or_more_stacks";
    assert_eq!(quality.get::<String>(1)?, cull);
    let hit = "skill_attrition_hit_damage_+%_final_vs_rare_or_unique_enemy_per_second_ever_in_presence_up_to_max";
    let div = set
        .get::<Table>("statMap")?
        .get::<Table>(hit)?
        .get::<Table>(1)?
        .get::<u32>("div")?;
    assert!(div > 0);
    let attrition = json!({
        "div":div,"hit":constant(&set,hit,id)?,
        "max":stat_column(&set,"skill_attrition_presence_max_seconds")?,
        "cull":stat_column(&set,cull)?,"quality":quality.get::<f64>(2)?,
    });
    let sacrifice = skills.get::<Table>("SacrificePlayer")?;
    let set = sacrifice.get::<Table>("statSets")?.get::<Table>(1)?;
    let quality = sacrifice.get::<Table>("qualityStats")?.get::<Table>(1)?;
    let alt = sacrifice.get::<Table>("altQualityStats")?.get::<Table>(1)?;
    assert_eq!(
        quality.get::<String>(1)?,
        "harvester_minion_resummon_speed_+%_final"
    );
    assert_eq!(alt.get::<String>(1)?, "sacrifice_minion_life_granted_+%");
    let sacrifice = json!({
        "revival":stat_column(&set,&quality.get::<String>(1)?)?,
        "quality":quality.get::<f64>(2)?,
        "life":alt.get::<f64>(2)?,
    });
    let id = "ScavengedPlatingPlayer";
    let plating = skills.get::<Table>(id)?;
    let set = plating.get::<Table>("statSets")?.get::<Table>(1)?;
    let alt = plating.get::<Table>("altQualityStats")?.get::<Table>(1)?;
    assert_eq!(
        alt.get::<String>(1)?,
        "scavenged_plating_armour_+%_final_per_stack"
    );
    let plating = json!({
        "limit":constant(&set,"scavenged_plating_maximum_stacks_display",id)?,
        "armour":constant(&set,&alt.get::<String>(1)?,id)?,
        "quality":alt.get::<f64>(2)?,
        "min":stat_column(&set,"scavenged_plating_thorns_minimum_physical_damage")?,
        "max":stat_column(&set,"scavenged_plating_thorns_maximum_physical_damage")?,
    });
    let ward = skills.get::<Table>("SorceryWardPlayer")?;
    let ward_set = ward.get::<Table>("statSets")?.get::<Table>(1)?;
    let ward_stat = "aegis_unique_shield_max_value_from_%_armour_evasion";
    let quality = ward.get::<Table>("qualityStats")?.get::<Table>(1)?;
    assert_eq!(quality.get::<String>(1)?, ward_stat);
    let sorcery_ward = [
        constant(&ward_set, ward_stat, "SorceryWardPlayer")?,
        quality.get::<f64>(2)?,
    ];
    let barrier = skills.get::<Table>("VirtuousBarrierPlayer")?;
    let set = barrier.get::<Table>("statSets")?.get::<Table>(1)?;
    let mut motes = BTreeMap::new();
    let mut bonus = BTreeMap::new();
    for row in barrier
        .get::<Table>("qualityStats")?
        .sequence_values::<Table>()
    {
        let row = row?;
        bonus.insert(row.get::<String>(1)?, row.get::<f64>(2)?);
    }
    for pair in set.get::<Table>("statMap")?.pairs::<String, Table>() {
        let (key, map) = pair?;
        let m = map.get::<Table>(1)?;
        let base = constant(&set, &key, "VirtuousBarrierPlayer")?;
        let quality = bonus.get(&key).copied().unwrap_or_default();
        motes.insert(
            m.get::<String>("stat")?,
            (m.get::<usize>("attribute")?, base, quality),
        );
    }
    let blasphemy = skills.get::<Table>("SupportBlasphemyPlayer")?;
    let column = |skill: &Table, stat: &str| -> mlua::Result<Vec<f64>> {
        let set = skill.get::<Table>("statSets")?.get::<Table>(1)?;
        stat_column(&set, stat)
    };
    let magnitude = column(&blasphemy, "support_blasphemy_curse_effect_+%_final")?;
    let priority = data_table(lua, misc, "cursePriority")?
        .pairs::<String, i32>()
        .collect::<mlua::Result<BTreeMap<_, _>>>()?;
    let mut marks = BTreeMap::new();
    for (id, stat) in [
        (
            "FreezingMarkPlayer",
            "freezing_mark_hit_damage_freeze_multiplier_+%_final",
        ),
        (
            "VoltaicMarkPlayer",
            "thaumaturgist_mark_hit_damage_electrocute_multiplier_+%",
        ),
        (
            "SnipersMarkPlayer",
            "enemy_additional_critical_strike_multiplier_against_self",
        ),
        (
            "BloodhoundsMarkPlayer",
            "hunters_mark_%_of_max_threshold_to_trigger_explosion_on_death",
        ),
    ] {
        let skill = skills.get::<Table>(id)?;
        let mut quality = 0.;
        for row in skill
            .get::<Table>("qualityStats")?
            .sequence_values::<Table>()
        {
            let row = row?;
            if row.get::<String>(1)? == stat {
                quality = row.get(2)?;
            }
        }
        let mut gain = 0.;
        let mut gain_quality = 0.;
        let mut enemy_damage = 0.;
        if let Some(rows) = skill.get::<Option<Table>>("altQualityStats")? {
            for row in rows.sequence_values::<Table>() {
                let row = row?;
                match row.get::<String>(1)?.as_str() {
                    "freezing_mark_damage_buff_damage_%_to_gain_as_cold"
                    | "thaumaturgist_mark_damage_buff_damage_%_to_gain_as_lightning" => {
                        gain_quality = row.get::<f64>(2)?
                    }
                    "gem_quality_marked_enemy_damage_dealt_+%_final" => {
                        enemy_damage = row.get::<f64>(2)?
                    }
                    _ => (),
                }
            }
        }
        let mut constant = None;
        let set = skill.get::<Table>("statSets")?.get::<Table>(1)?;
        for row in set
            .get::<Table>("constantStats")?
            .sequence_values::<Table>()
        {
            let row = row?;
            match row.get::<String>(1)?.as_str() {
                "freezing_mark_damage_buff_damage_%_to_gain_as_cold"
                | "thaumaturgist_mark_damage_buff_damage_%_to_gain_as_lightning" => {
                    gain = row.get::<f64>(2)?
                }
                key if key == stat => constant = Some(row.get::<f64>(2)?),
                _ => (),
            }
        }
        let levels = if let Some(value) = constant {
            vec![value]
        } else {
            column(&skill, stat)?
        };
        marks.insert(id,json!({"name":skill.get::<String>("name")?,"quality":quality,"levels":levels,"gain":gain,"gain_quality":gain_quality,"enemy_damage":enemy_damage}));
    }
    let mut curse_stats = BTreeMap::new();
    for (id, stat) in CURSE_STATS {
        let skill = skills.get::<Table>(id)?;
        let mut quality = 0.;
        for row in skill
            .get::<Table>("qualityStats")?
            .sequence_values::<Table>()
        {
            let row = row?;
            if row.get::<String>(1)? == "curse_effect_+%" {
                quality = row.get::<f64>(2)?;
            }
        }
        let expiration = if id == "TemporalChainsPlayer" {
            Some(column(
                &skill,
                "base_temporal_chains_other_buff_time_passed_+%_to_apply",
            )?)
        } else {
            None
        };
        curse_stats.insert(id,json!({"expiration":expiration,"name":skill.get::<String>("name")?,"quality":quality,"levels":column(&skill,stat)?}));
    }
    let mut curse_support = 0.;
    for row in skills
        .get::<Table>("SupportCurseEffectPlayer")?
        .get::<Table>("statSets")?
        .get::<Table>(1)?
        .get::<Table>("constantStats")?
        .sequence_values::<Table>()
    {
        let row = row?;
        if row.get::<String>(1)? == "curse_effect_+%" {
            curse_support = row.get::<f64>(2)?;
        }
    }
    let curse_require = blasphemy.get::<Table>("requireSkillTypes")?;
    let mut effects = BTreeMap::new();
    let curse_exclude = blasphemy.get::<Table>("excludeSkillTypes")?;
    for pair in skills.pairs::<String, Table>() {
        let (id, skill) = pair?;
        if skill.get::<bool>("support")? {
            let Some(level) = skill.get::<Table>("levels")?.get::<Option<Table>>(1)? else {
                continue;
            };
            let flat = level
                .get::<Option<f64>>("spiritReservationFlat")?
                .unwrap_or_default();
            let multiplier = level
                .get::<Option<f64>>("reservationMultiplier")?
                .unwrap_or_default();
            let minion_link = matches!(
                id.as_str(),
                "SupportWitheringTouchPlayer"
                    | "SupportRagePlayer"
                    | "SupportRagePlayerTwo"
                    | "SupportRagePlayerThree"
                    | "SupportFeedingFrenzyPlayer"
                    | "SupportFeedingFrenzyPlayerTwo"
                    | "SupportMeatShieldPlayer"
                    | "SupportMeatShieldPlayerTwo"
                    | "SupportBiddingPlayer"
                    | "SupportBiddingPlayerTwo"
                    | "SupportBiddingPlayerThree"
                    | "SupportCommandment"
                    | "SupportMinionInstabilityPlayer"
                    | "SupportBrutusBrainPlayer"
                    | "SupportRomirasRequitalPlayer"
                    | "SupportInfernalLegionPlayer"
                    | "SupportInfernalLegionPlayerTwo"
                    | "SupportInfernalLegionPlayerThree"
                    | "SupportCrazedMinionsPlayer"
                    | "SupportCrazedMinionsTwoPlayer"
                    | "SupportTecrodsRevengePlayer"
                    | "SupportViridisLeadPlayer"
                    | "SupportDeathmarchPlayer"
                    | "SupportLastGaspPlayer"
                    | "SupportKurgalsLeashPlayer"
                    | "SupportElementalArmyPlayer"
                    | "SupportMinionMeleeSplashPlayer"
                    | "SupportMinionMeleeSplashPlayerTwo"
                    | "SupportHulkingMinionsPlayer"
                    | "SupportTangMazusThuriblePlayer"
                    | "SupportDiallasDesirePlayer"
                    | "SupportMinionMasteryPlayer"
                    | "SupportUhtredExodusPlayer"
                    | "SupportUhtredOmenPlayer"
                    | "SupportUhtredAuguryPlayer"
                    | "SupportLoyaltyPlayer"
                    | "SupportMusterPlayer"
            );
            let remnant = matches!(
                id.as_str(),
                "SupportInterludePlayer"
                    | "SupportInterludePlayerTwo"
                    | "SupportInterludePlayerThree"
                    | "SupportSelflessRemnantsPlayer"
            );
            if flat == 0.
                && !remnant
                && multiplier == 0.
                && id != "SupportAtzirisCommunionPlayer"
                && !minion_link
            {
                continue;
            }
            let mut convert = 0.;
            let mut linked_buff = None;
            let mut linked_quality = 0;
            let mut companion_ratings = [0.; 2];
            let mut minion_damage = 0.;
            let mut minion_life = 0.;
            let mut elemental_resist = 0.;
            let mut command_damage = 0.;
            let mut non_command_damage = 0.;
            let mut damage_per_undead_type = 0.;
            let mut instability = 0.;
            let mut fire_resist = 0.;
            let mut fire_degen = 0.;
            let mut command_recovery = 0.;
            let mut redirect = 0.;
            let mut minion_level = 0;
            let mut exposure_per_armour = None;
            let mut plating = BTreeMap::new();
            let mut remnant_effect = 0.;
            let mut grants_rage = false;
            let mut below_max_speed = 0.;
            let set = skill.get::<Table>("statSets")?.get::<Table>(1)?;
            if minion_link
                && set.get::<Vec<String>>("stats")?.iter().any(|s| {
                    matches!(
                        s.as_str(),
                        "minions_are_gigantic" | "companions_are_gigantic"
                    )
                })
            {
                minion_life = misc
                    .get::<Table>("gameConstants")?
                    .get::<f64>("GiganticMagnitude")?;
                minion_damage = minion_life;
            }
            if let Some(rows) = set.get::<Option<Table>>("constantStats")? {
                for row in rows.sequence_values::<Table>() {
                    let row = row?;
                    match row.get::<String>(1)?.as_str() {
                        "explode_on_low_life_%_maximum_life_to_deal" => {
                            instability = row.get::<f64>(2)?
                        }
                        "minion_fire_damage_resistance_%" => fire_resist = row.get::<f64>(2)?,
                        "minion_fire_damage_%_of_maximum_life_taken_per_minute" => {
                            // PerStat uses final Life. The skill map converts
                            // percent per minute into a fraction per second.
                            let map = set
                                .get::<Table>("statMap")?
                                .get::<Table>(row.get::<String>(1)?)?;
                            fire_degen = row.get::<f64>(2)? / map.get::<f64>("div")?;
                        }
                        "support_undead_minion_damage_+%_final_per_different_persistent_undead_minion" => {
                            damage_per_undead_type = row.get::<f64>(2)?
                        }
                        "support_minion_damage_with_non_command_skills_+%_final" => {
                            non_command_damage = row.get::<f64>(2)?
                        }
                        "support_command_skill_damage_+%_final" => {
                            command_damage = row.get::<f64>(2)?
                        }
                        "minion_command_skill_cooldown_speed_+%" => {
                            command_recovery = row.get::<f64>(2)?
                        }
                        "minion_elemental_resistance_%" => elemental_resist = row.get::<f64>(2)?,
                        "support_meat_shield_minion_damage_+%_final"
                        | "feeding_frenzy_minion_damage_+%_final" => {
                            minion_damage = row.get::<f64>(2)?
                        }
                        "support_trusty_companion_minion_life_+%_final" => {
                            minion_life = row.get::<f64>(2)?
                        }
                        "support_loyalty_parent_damage_takes_%_from_companion_life" => {
                            redirect = row.get::<f64>(2)?
                        }
                        key @ ("support_tempered_valour_%_armour_to_apply_to_elemental_damage"
                        | "support_tempered_valour_deflection_rating_%_of_evasion_rating") => {
                            let names = set.get::<Table>("statMap")?.get::<Vec<String>>(key)?;
                            assert!(
                                !names.is_empty(),
                                "missing Refractive Plating mapping for {key}"
                            );
                            for name in names {
                                plating.insert(name, row.get::<f64>(2)?);
                            }
                        }
                        key @
                        "support_tempered_valour_banner_applies_%_elemental_exposure_per_1000_armour" =>
                        {
                            let scaling = set
                                .get::<Table>("statMap")?
                                .get::<Table>(key)?
                                .get::<Table>(1)?;
                            exposure_per_armour = Some([
                                row.get::<f64>(2)?,
                                scaling.get::<f64>("div")?,
                                scaling.get::<f64>("limit")?,
                            ]);
                        }
                        "remnant_effect_+%" => remnant_effect = row.get::<f64>(2)?,
                        "gain_x_rage_on_melee_hit" => grants_rage = true,
                        "support_rage_attack_speed_+%_while_not_at_maximum_rage" => {
                            below_max_speed = row.get::<f64>(2)?
                        }
                        "companion_evasion_rating_+_per_10_summoner_evasion_rating" => {
                            companion_ratings[0] = row.get::<f64>(2)?
                        }
                        "companion_deflection_rating_+_per_10_summoner_deflection_rating" => {
                            companion_ratings[1] = row.get::<f64>(2)?
                        }
                        "supported_active_skill_gem_quality_%" => {
                            linked_quality = row.get::<i32>(2)?
                        }
                        "supported_active_skill_gem_level_+"
                        | "supported_minion_skill_gem_level_+" => {
                            minion_level = row.get::<i64>(2)?
                        }
                        "skill_reserves_X_life_permyriad_per_spirit_instead_of_spirit" => {
                            convert = row.get::<f64>(2)? / 100.
                        }
                        key => {
                            let kind = match key {
                                "support_clarity_mana_regeneration_rate_+%" => "Clarity",
                                "support_vitality_life_regeneration_rate_per_minute_%" => {
                                    "Vitality"
                                }
                                "support_herbalism_life_recovery_+%_from_life_flasks" => {
                                    "Herbalism"
                                }
                                "support_precision_accuracy_rating_+%" => "Precision",
                                "support_cannibalism_recover_%_maximum_life_on_kill" => {
                                    "Cannibalism"
                                }
                                "support_thorns_spirit_cost_thorns_damage_+%" => "Thornskin",
                                "support_attack_damage_spirit_cost_attack_damage_+%_on_low_life" => {
                                    "Direstrike"
                                }
                                "support_freeze_protection_spirit_cost_freeze_duration_on_self_+%_final" => {
                                    "WarmBlooded"
                                }
                                "support_ignite_protection_spirit_cost_ignite_duration_on_self_+%_final" => {
                                    "CoolHeaded"
                                }
                                "support_shock_protection_spirit_cost_shock_duration_on_self_+%_final" => {
                                    "StrongHearted"
                                }
                                "skill_mysticism_effect_+%" => "Mysticism",
                                _ => continue,
                            };
                            linked_buff = Some((kind, row.get::<f64>(2)?));
                        }
                    }
                }
            }
            if set
                .get::<Vec<String>>("stats")?
                .iter()
                .any(|s| s == "you_have_mysticism_while_on_full_energy_shield")
            {
                linked_buff.get_or_insert(("Mysticism", 0.));
            }
            let family = match skill.get::<Option<Table>>("gemFamily")? {
                Some(f) => f.get::<String>(1)?,
                None => id.clone(),
            };
            let mana = level
                .get::<Option<f64>>("manaMultiplier")?
                .unwrap_or_default();
            if set
                .get::<Vec<String>>("stats")?
                .iter()
                .any(|s| s == "minions_deal_no_damage")
            {
                minion_damage = -100.;
            }
            let omission = match id.as_str() {
                "SupportInfernalLegionPlayer"
                | "SupportInfernalLegionPlayerTwo"
                | "SupportInfernalLegionPlayerThree" => {
                    Some("Self-damage is included. PoB has no mapping for the nearby enemy ignite.")
                }
                "SupportBrutusBrainPlayer" => Some("Minion immunity to damage is unavailable."),
                "SupportRomirasRequitalPlayer" => {
                    Some("Recoup from redirected damage has no mapping in this PoB revision.")
                }
                "SupportCrazedMinionsPlayer"
                | "SupportCrazedMinionsTwoPlayer"
                | "SupportTecrodsRevengePlayer"
                | "SupportViridisLeadPlayer"
                | "SupportDeathmarchPlayer"
                | "SupportLastGaspPlayer"
                | "SupportKurgalsLeashPlayer" => Some(
                    "PoB has no calculation mapping for this minion effect. Reservation and costs are included.",
                ),
                _ => None,
            };
            let selfless = set
                .get::<Vec<String>>("stats")?
                .iter()
                .any(|s| s == "remnants_affect_allies_in_presence_instead");
            supports.insert(id,(skill,json!({"plating":plating,"exposure_per_armour":exposure_per_armour,"selfless":selfless,"remnant_effect":remnant_effect,"instability":instability,"omission":omission,"fire_resist":fire_resist,"fire_degen":fire_degen,"damage_per_undead_type":damage_per_undead_type,"non_command_damage":non_command_damage,"mana":mana,"flat":flat,"multiplier":multiplier,"convert":convert,"family":family,"linked_buff":linked_buff,"linked_quality":linked_quality,"companion_ratings":companion_ratings,"minion_link":minion_link,"grants_rage":grants_rage,"below_max_speed":below_max_speed,"minion_damage":minion_damage,"minion_life":minion_life,"elemental_resist":elemental_resist,"command_damage":command_damage,"command_recovery":command_recovery,"minion_level":minion_level,"redirect":redirect})));
            continue;
        }
        let Some(tags) = skill.get::<Option<Table>>("skillTypes")? else {
            continue;
        };
        for effect in ["Aura", "Mark", "Link"] {
            if tags.get::<bool>(types.get::<u32>(effect)?)? {
                let effect = if effect == "Aura" && tags.get::<bool>(types.get::<u32>("Banner")?)? {
                    "BannerAura"
                } else {
                    effect
                };
                effects.insert(id.clone(), effect);
            }
        }
        if matches_types(&curse_require, &tags, None, operators)?
            && !matches_types(&curse_exclude, &tags, None, operators)?
        {
            curses.push(id.clone());
        }
        if tags.get::<bool>(types.get::<u32>("GeneratesRemnants")?)? {
            let set = skill.get::<Table>("statSets")?.get::<Table>(1)?;
            let values = match id.as_str() {
                "IntoTheBreachPlayer" | "AncientGiftsPlayer" => {
                    column(&skill, "remnant_effect_+%")?
                }
                "LifeRemnantsPlayer" => column(&skill, "life_remnants_gain_per_globe")?,
                "ManaRemnantsPlayer" => column(&skill, "mana_remnants_mana_gain_per_globe")?,
                _ => vec![0.],
            };
            let mut quality = 0.;
            for row in skill
                .get::<Table>("qualityStats")?
                .sequence_values::<Table>()
            {
                let row = row?;
                if matches!(
                    row.get::<String>(1)?.as_str(),
                    "remnant_effect_+%" | "mana_remnants_mana_gain_per_globe"
                ) {
                    quality = row.get::<f64>(2)?;
                }
            }
            let flame = if id == "IntoTheBreachPlayer" {
                Some([
                    constant(&set, "breach_flame_chaos_addition_%", &id)?,
                    constant(&set, "breach_flame_life_leech_%", &id)?,
                    constant(&set, "breach_flame_mana_leech_%", &id)?,
                ])
            } else {
                None
            };
            remnants.insert(
                id.clone(),
                json!({"values":values,"quality":quality,"flame":flame}),
            );
            support_targets.insert(id.clone(), tags.clone());
        }
        // Raise Zombie and Unearth create minions without reserving Spirit.
        if skill.contains_key("minionList")? {
            support_targets.insert(id.clone(), tags.clone());
        }
        let totem = tags.get::<bool>(types.get::<u32>("SummonsTotem")?)?;
        let aura = AURA_STATS
            .into_iter()
            .find(|&(skill, _, _)| skill == id)
            .map(|(_, stat, key)| (stat, key));
        if !totem
            && aura.is_none()
            && (!tags.get::<bool>(types.get::<u32>("HasReservation")?)?
                || tags.get::<bool>(types.get::<u32>("ReservationBecomesCost")?)?)
        {
            continue;
        }
        let banner = if tags.get::<bool>(types.get::<u32>("Banner")?)?
            && let Some(record) = linked_effects.get::<Option<Table>>(id.as_str())?
            && let Some(order) = record.get::<Option<Vec<u32>>>("grantedEffectDisplayOrder")?
            && let Some(&index) = order.first().filter(|&&n| n > 0)
        {
            let action = record.get::<String>(format!("additionalGrantedEffectId{index}"))?;
            let set = skills
                .get::<Table>(action.as_str())?
                .get::<Table>("statSets")?
                .get::<Table>(1)?;
            let map = set.get::<Table>("statMap")?;
            let mut effects = Vec::new();
            // Only columns with an active BannerPlanted aura mapping reach
            // CalcPerform. Unmapped display stats do not affect the actor.
            for stat in set.get::<Vec<String>>("stats")? {
                let Some(row) = map.get::<Option<Table>>(stat.as_str())? else {
                    continue;
                };
                let divisor = row.get::<Option<f64>>("div")?.unwrap_or(1.);
                for modifier in row.sequence_values::<Table>() {
                    let modifier = modifier?;
                    let flags = modifier.get::<u64>("flags")?;
                    let levels = stat_column(&set, &stat)?
                        .into_iter()
                        .map(|n| n / divisor)
                        .collect::<Vec<_>>();
                    effects.push(json!({"modifier":[modifier.get::<String>("stat")?,modifier.get::<String>("kind")?,1.,flags,false],"levels":levels}));
                }
            }
            assert!(!effects.is_empty(), "missing planted effects on {action}");
            Some(json!({"action":action,"effects":effects}))
        } else {
            None
        };
        let reserved = tags.get::<bool>(types.get::<u32>("HasReservation")?)?
            && !tags.get::<bool>(types.get::<u32>("ReservationBecomesCost")?)?;
        let multiple = tags.get::<bool>(types.get::<u32>("MultipleReservation")?)?;
        // Some legacy skills define just one level, keyed by its actual
        // number (e.g. level 8). Lua's sequence iterator skips these rows.
        let levels = skill
            .get::<Table>("levels")?
            .pairs::<usize, Table>()
            .collect::<mlua::Result<BTreeMap<_, _>>>()?;
        let mut flat = Vec::new();
        let mut mana = Vec::new();
        let mut stored = Vec::new();
        for (index, level) in levels {
            assert!(
                flat.is_empty() || index == flat.len() + 1,
                "unexpected gap in {id} levels"
            );
            mana.resize(
                index,
                [
                    level
                        .get::<Option<f64>>("manaReservationFlat")?
                        .unwrap_or_default(),
                    level
                        .get::<Option<f64>>("manaReservationPercent")?
                        .unwrap_or_default(),
                ],
            );
            flat.resize(
                index,
                level
                    .get::<Option<f64>>("spiritReservationFlat")?
                    .unwrap_or_default(),
            );
            stored.resize(index, level.get::<Option<u32>>("storedUses")?);
        }
        let mut per_curse = 0.;
        let mut free = 0.;
        if multiple || tags.get::<bool>(types.get::<u32>("IsBlasphemy")?)? {
            let set = skill.get::<Table>("statSets")?.get::<Table>(1)?;
            if let Some(rows) = set.get::<Option<Table>>("constantStats")? {
                for row in rows.sequence_values::<Table>() {
                    let row = row?;
                    match row.get::<String>(1)?.as_str() {
                        "blasphemy_base_spirit_reservation_per_socketed_curse" => {
                            per_curse = row.get::<f64>(2)?
                        }
                        "first_X_minions_have_0_base_spirit_reservation" => {
                            free = row.get::<f64>(2)?
                        }
                        _ => (),
                    }
                }
            }
        }
        let mut efficiency = [0.; 2];
        let mut spirit_efficiency = [0.; 2];
        let mut charge_quality = 0.;
        for (i, key) in ["qualityStats", "altQualityStats"].into_iter().enumerate() {
            let Some(rows) = skill.get::<Option<Table>>(key)? else {
                continue;
            };
            for row in rows.sequence_values::<Table>() {
                let row = row?;
                match row.get::<String>(1)?.as_str() {
                    "chance_to_gain_1_more_charge_%" if i == 0 => {
                        charge_quality = row.get::<f64>(2)?
                    }
                    "base_reservation_efficiency_+%" => efficiency[i] = row.get::<f64>(2)?,
                    "base_spirit_reservation_efficiency_+%" => {
                        spirit_efficiency[i] = row.get::<f64>(2)?
                    }
                    _ => (),
                }
            }
        }
        let archmage = if id == "ArchmagePlayer" {
            let set = skill.get::<Table>("statSets")?.get::<Table>(1)?;
            let key = "archmage_max_mana_permyriad_to_add_to_non_channelled_spell_mana_cost";
            let divisor = set
                .get::<Table>("statMap")?
                .get::<Table>(key)?
                .get::<f64>("div")?;
            let gain = set.get::<Table>("constantStats")?.get::<Table>(1)?;
            assert_eq!(
                gain.get::<String>(1)?,
                "archmage_all_damage_%_to_gain_as_lightning_to_grant_to_non_channelling_spells_per_100_max_mana"
            );
            let cost = stat_column(&set, key)?
                .into_iter()
                .map(|n| n / divisor)
                .collect::<Vec<_>>();
            Some(json!({"cost":cost,"gain":gain.get::<f64>(2)?}))
        } else {
            None
        };
        let rage = if id == "EternalRagePlayer" {
            let stat = "ceaseless_rage_base_rage_regeneration_per_minute";
            let quality = skill.get::<Table>("qualityStats")?.get::<Table>(1)?;
            assert_eq!(quality.get::<String>(1)?, stat);
            let map = skill
                .get::<Table>("statSets")?
                .get::<Table>(1)?
                .get::<Table>("statMap")?
                .get::<Table>(stat)?;
            Some((
                column(&skill, stat)?,
                quality.get::<f64>(2)?,
                map.get::<f64>("div")?,
            ))
        } else {
            None
        };
        let skill_types = enabled_types(&tags)?;
        support_targets.insert(id.clone(), tags.clone());
        let aura = if let Some((stat, key)) = aura {
            let q = skill.get::<Table>("qualityStats")?.get::<Table>(1)?;
            let quality = q.get::<f64>(2)?;
            // Discipline's quality stat has no GlobalEffect tag. Only
            // the flat total energy shield is transferred to the actor.
            let recharge =
                q.get::<String>(1)? == "base_skill_buff_energy_shield_recharge_rate_+%_to_apply";
            assert!(recharge || q.get::<String>(1)? == key);
            Some(
                json!({"stat":stat,"values":column(&skill,key)?,"quality":if recharge{0.}else{quality}}),
            )
        } else {
            None
        };
        // The current export uses spirit for most reservations. Do not
        // allocate a second level table for skills with no mana component.
        let mana = mana.iter().any(|row| *row != [0.; 2]).then_some(mana);
        let weapons = skill
            .get::<Option<BTreeMap<String, bool>>>("weaponTypes")?
            .unwrap_or_default()
            .into_keys()
            .collect::<Vec<_>>();
        let stored = stored.iter().any(Option::is_some).then_some(stored);
        let requires_shield = tags.get::<bool>(types.get::<u32>("RequiresShield")?)?;
        let alt_buff = if matches!(
            id.as_str(),
            "TimeOfNeedPlayer" | "ManaRemnantsPlayer" | "MetaCastOnCritPlayer"
        ) {
            let row = skill.get::<Table>("altQualityStats")?.get::<Table>(1)?;
            let stat = match row.get::<String>(1)?.as_str() {
                "cast_on_crit_global_critical_hit_chance_granted_+%" => "CritChance",
                "time_of_need_global_life_regeneration_rate_granted_+%" => "LifeRegen",
                "mana_remnants_global_mana_regeneration_rate_granted_+%" => "ManaRegen",
                unknown => panic!("unknown alternate quality for {id}: {unknown}"),
            };
            Some((stat, row.get::<f64>(2)?))
        } else {
            None
        };
        active.insert(id,(tags,json!({"alt_buff":alt_buff,"charge_quality":charge_quality,"requires_shield":requires_shield,"stored":stored,"reserved":reserved,"banner":banner,"weapons":weapons,"mana":mana,"archmage":archmage,"aura":aura,"skill_types":skill_types,"rage":rage,"flat":flat,"totem":totem,"multiple":multiple,"free":free,"per_curse":per_curse,"efficiency":efficiency,"spirit_efficiency":spirit_efficiency})));
    }
    let mut linked = BTreeMap::new();
    for (id, (support, mut info)) in supports {
        let required = support.get::<Table>("requireSkillTypes")?;
        let excluded = support.get::<Table>("excludeSkillTypes")?;
        let mut eligible = vec![];
        for (key, tags) in &support_targets {
            if !active.contains_key(key)
                && !remnants.contains_key(key)
                && info["minion_link"] != true
            {
                continue;
            }
            // CalcTools tests required tags against the summon and its minion.
            // Exclusions are evaluated against the summon alone.
            let minion = if support.get::<bool>("ignoreMinionTypes")? {
                None
            } else {
                skills
                    .get::<Table>(key.as_str())?
                    .get::<Option<Table>>("minionSkillTypes")?
            };
            if (required.raw_len() == 0
                || matches_types(&required, tags, minion.as_ref(), operators)?)
                && !matches_types(&excluded, tags, None, operators)?
            {
                eligible.push(key);
            }
        }
        info["eligible"] = json!(eligible);
        linked.insert(id, info);
    }
    curses.sort();
    let active = active
        .into_iter()
        .map(|(id, (_, data))| (id, data))
        .collect::<BTreeMap<_, _>>();
    Ok(
        json!({"effects":effects,"remnants":remnants,"motes":motes,"sorcery_ward":sorcery_ward,"trinity":trinity,"regulation":regulation,"leyline_drain":leyline_drain,"berserk":berserk,"plating":plating,"sacrifice":sacrifice,"attrition":attrition,"magma":magma,"boon":boon,"wind_dancer":wind_dancer,"plague":plague,"frenzy":frenzy,"active":active,"supports":linked,"curses":curses,"priority":priority,"marks":marks,"curse_stats":curse_stats,"curse_support":curse_support,"magnitude":magnitude}),
    )
}

// The summon points at the actor definition, whose first skill is selected by
// default. Keep monster tables and skill coefficients in the host data export.
// Base spell damage uses the actor level and interpolation mode 3.
fn minion_spell(set: &Table, misc: &Table) -> mlua::Result<Option<Value>> {
    let row = set.get::<Table>("levels")?.get::<Table>(1)?;
    let Some(interpolation) = row.get::<Option<Table>>("statInterpolation")? else {
        return Ok(None);
    };
    let stats = set.get::<Vec<String>>("stats")?;
    let mut range = [[0.; 2]; 5];
    let mut found = false;
    let mut additional = vec![];
    for (i, element) in ["physical", "fire", "cold", "lightning", "chaos"]
        .iter()
        .enumerate()
    {
        let min = format!("spell_minimum_base_{element}_damage");
        let max = format!("spell_maximum_base_{element}_damage");
        for (k, _) in stats.iter().enumerate().filter(|(_, key)| **key == min) {
            if stats.get(k + 1) != Some(&max)
                || interpolation.get::<i32>(k + 1)? != 3
                || interpolation.get::<i32>(k + 2)? != 3
            {
                return Ok(None);
            }
            let values = [row.get::<f64>(k + 1)?, row.get::<f64>(k + 2)?];
            // Each repeated stat is interpolated and rounded before summation.
            if range[i] == [0.; 2] {
                range[i] = values;
            } else {
                additional.push((i, values));
            }
            found = true;
        }
    }
    let mut periodic = Vec::new();
    for (col, stat) in stats.iter().enumerate() {
        let element = match stat.as_str() {
            "base_physical_damage_to_deal_per_minute" | "base_physical_damage_taken_per_minute" => {
                0
            }
            "base_fire_damage_to_deal_per_minute" => 1,
            "base_cold_damage_to_deal_per_minute" => 2,
            "base_chaos_damage_to_deal_per_minute" => 4,
            _ => continue,
        };
        if interpolation.get::<i32>(col + 1)? != 3 {
            return Ok(None);
        }
        periodic.push((element, row.get::<f64>(col + 1)?));
    }
    if !found && periodic.is_empty() {
        return Ok(None);
    }
    Ok(Some(json!({
        "periodic":periodic,"additional":additional,
        "base":misc.get::<Table>("gameConstants")?.get::<f64>("SkillDamageBaseEffectiveness")? * set.get::<Option<f64>>("baseEffectiveness")?.unwrap_or(1.),
        "linear":set.get::<f64>("incrementalEffectiveness")?,
        "growth":set.get::<Option<f64>>("damageIncrementalEffectiveness")?.unwrap_or_default(),
        "range":range
    })))
}
fn minion_rules(
    lua: &Lua,
    skills: &Table,
    misc: &Table,
    stat_map: &Table,
    actions: Table,
) -> mlua::Result<Value> {
    let block =
        lua.create_function(|lua, (key, kind, value): (String, String, mlua::Value)| {
            Ok(
                if (key == "Condition:CanGainRage" && kind == "FLAG")
                    || (key == "Life" && kind == "OVERRIDE")
                    || (key == "BlockChance" && kind == "BASE")
                    || (key == "EnemyHeavyStunBuildup" && kind == "MORE")
                {
                    mlua::Value::Table(lua.create_sequence_from([
                        mlua::Value::String(lua.create_string(key)?),
                        value,
                    ])?)
                } else {
                    mlua::Value::Nil
                },
            )
        })?;
    let ignore = lua.create_function(|_, _: mlua::MultiValue| Ok(()))?;
    let actors = file(lua, "Minions")?.call::<Table>((block, &ignore))?;

    let action_data = lua.create_function(|_, (key, value): (String, mlua::Value)| {
        Ok(if key == "cooldown" {
            value
        } else {
            mlua::Value::Nil
        })
    })?;
    file(lua, "Skills/spectre")?.call::<()>((&actions, &ignore, &ignore, &action_data))?;
    let species = spectres(lua, &actions, misc, stat_map)?;
    let companion_set = skills
        .get::<Table>("SummonBeastPlayer")?
        .get::<Table>("statSets")?
        .get::<Table>(1)?;
    assert_eq!(
        companion_set.get::<Table>("stats")?.get::<String>(1)?,
        "active_skill_minion_damage_+%_final"
    );
    let companion_damage = companion_set
        .get::<Table>("levels")?
        .sequence_values::<Table>()
        .map(|l| l?.get::<f64>(1))
        .collect::<mlua::Result<Vec<_>>>()?;
    let spectre_fixup = data_table(lua, misc, "misc")?.get::<f64>("SpectreBeastDamageFixup")?;
    let mut summons = BTreeMap::new();
    let mut summon_casts = BTreeMap::new();
    let mut limits = BTreeMap::new();
    let mut summon_skills = Vec::new();
    let mut persistent_undead = std::collections::BTreeSet::new();
    let mut companions = std::collections::BTreeSet::new();
    let tags = lua.globals().get::<Table>("SkillType")?;
    let undead_types = [
        tags.get::<u32>("Minion")?,
        tags.get::<u32>("Persistent")?,
        tags.get::<u32>("CreatesUndeadMinion")?,
    ];
    let constants = misc.get::<Table>("characterConstants")?;
    let companion = tags.get::<u32>("CreatesCompanion")?;
    let mut revival = BTreeMap::new();
    for entry in skills.pairs::<String, Table>() {
        let (id, skill) = entry?;
        if let Some(types) = skill.get::<Option<Table>>("skillTypes")? {
            if types.get::<bool>(companion)? {
                companions.insert(id.clone());
            }
            if types.get::<bool>(undead_types[0])?
                && types.get::<bool>(undead_types[1])?
                && types.get::<bool>(undead_types[2])?
            {
                persistent_undead.insert(id.clone());
            }
        }
        if let Some(sets) = skill.get::<Option<Table>>("statSets")?
            && let Some(set) = sets.get::<Option<Table>>(1)?
            && let Some(stats) = set.get::<Option<Vec<String>>>("stats")?
            && stats.iter().any(|k| k == "is_resummoning_minion")
        {
            let constant = if companions.contains(&id) {
                "global_companion_resummon_time_ms"
            } else {
                "global_resummon_time_ms"
            };
            let mut ms = constants.get::<f64>(constant)?;
            if let Some(rows) = set.get::<Option<Table>>("constantStats")? {
                for row in rows.sequence_values::<Table>() {
                    let row = row?;
                    if row.get::<String>(1)? == "minion_base_resummon_time_ms" {
                        ms = row.get(2)?;
                    }
                }
            }
            revival.insert(id.clone(), ms / 1000.);
        }
        if let Some(sets) = skill.get::<Option<Table>>("statSets")?
            && let Some(set) = sets.get::<Option<Table>>(1)?
            && let Some(flags) = set.get::<Option<Table>>("baseFlags")?
            && flags.get::<bool>("minion")?
        {
            summon_skills.push(id.clone());
            // Data.lua assigns all monsters loaded from Spectres the same
            // limit. Named minions carry their own limit key in Minions.
            let limit = if matches!(id.as_str(), "SummonBeastPlayer" | "SummonSpectrePlayer") {
                Some("ActiveSpectreLimit".to_owned())
            } else if let Some(list) = skill.get::<Option<Table>>("minionList")?
                && let Some(key) = list.get::<Option<String>>(1)?
                && let Some(actor) = actors.get::<Option<Table>>(key)?
            {
                actor.get::<Option<String>>("limit")?
            } else {
                None
            };
            if let Some(key) = limit {
                let matches = |name: &str| -> mlua::Result<bool> {
                    let Some(map) = stat_map.get::<Option<Table>>(name)? else {
                        return Ok(false);
                    };
                    Ok(
                        matches!(map.get::<mlua::Value>(1)?,mlua::Value::String(v) if v==key.as_str()),
                    )
                };
                let mut values = vec![0.];
                for name in set.get::<Vec<String>>("stats")? {
                    if matches(&name)? {
                        values = stat_column(&set, &name)?;
                        break;
                    }
                }
                if let Some(rows) = set.get::<Option<Table>>("constantStats")? {
                    for row in rows.sequence_values::<Table>() {
                        let row = row?;
                        if matches(&row.get::<String>(1)?)? {
                            for value in &mut values {
                                *value += row.get::<f64>(2)?;
                            }
                        }
                    }
                }
                let mut quality = 0.;
                if let Some(rows) = skill.get::<Option<Table>>("qualityStats")? {
                    for row in rows.sequence_values::<Table>() {
                        let row = row?;
                        if matches(&row.get::<String>(1)?)? {
                            quality += row.get::<f64>(2)?;
                        }
                    }
                }
                limits.insert(id.clone(),json!({"key":key,"values":values,"quality":quality,"temporary":flags.get::<bool>("duration")?}));
            }
        }
        // The summoner's timing belongs to the skill gem. A single
        // creature can be used by both Bind Spectre and Tame Beast.
        let variable_creature = matches!(id.as_str(), "SummonBeastPlayer" | "SummonSpectrePlayer");
        if !variable_creature
            && !id.starts_with("SummonSkeletal")
            && !matches!(
                id.as_str(),
                "RaiseZombiePlayer"
                    | "SummonWaterDjinnPlayer"
                    | "SummonSandDjinnPlayer"
                    | "SummonFireDjinnPlayer"
                    | "ManifestWeaponPlayer"
                    | "AncestralSpiritsPlayer"
                    | "WardboundMinionsPlayer"
                    | "SummonSpiralingConspiracyPlayer"
                    | "AzmerianSwarmPlayer"
                    | "SupportingFirePlayer"
                    | "CorpseBeetlesPlayer"
                    | "UnearthPlayer"
                    | "RhoaMountPlayer"
                    | "SummonAzmerianWolfPlayer"
                    | "HyenaCacklePlayer"
                    | "SummonInfernalHoundPlayer"
                    | "WolfPackPlayer"
                    | "WildProtectorPlayer"
            )
        {
            continue;
        }
        let reserved = lua
            .globals()
            .get::<Table>("SkillType")?
            .get::<u32>("HasReservation")?;
        if matches!(id.as_str(), "RaiseZombiePlayer" | "AncestralSpiritsPlayer")
            || skill.get::<Table>("skillTypes")?.get::<bool>(reserved)?
        {
            let mut mana = vec![];
            if id == "RaiseZombiePlayer" {
                for row in skill.get::<Table>("levels")?.sequence_values::<Table>() {
                    mana.push(row?.get::<Table>("cost")?.get::<i32>("Mana")?);
                }
            }
            let set = skill.get::<Table>("statSets")?.get::<Table>(1)?;
            let key = "base_cooldown_modifiable_repeat_interval_ms";
            let interval = if set.get::<Vec<String>>("stats")?.iter().any(|s| s == key) {
                stat_column(&set, key)?
            } else {
                vec![]
            };
            summon_casts.insert(
                id.clone(),
                json!({"types":enabled_types(&skill.get::<Table>("skillTypes")?)?,"time":skill.get::<f64>("castTime")?, "mana":mana,"roll":cast_rules(&skill,&set,&tags)?,"interval_ms":interval,"durations":durations(&skill,&set)?,"movement":movement(&skill,&set,&tags)?}),
            );
        }
        if variable_creature {
            continue;
        }
        let mut creatures = vec![];
        for key in skill
            .get::<Table>("minionList")?
            .sequence_values::<String>()
        {
            let key = key?;
            let actor = actors.get::<Table>(key.as_str())?;
            let mut rage_quality = 0.;
            let mut rage_speed = 0.;
            let mut damage_per_str = 0.;
            let mut speed_per_dex = 0.;
            let mut random = 0.;
            if let Some(constants) = skill
                .get::<Table>("statSets")?
                .get::<Table>(1)?
                .get::<Option<Table>>("constantStats")?
            {
                for row in constants.sequence_values::<Table>() {
                    let row = row?;
                    match row.get::<String>(1)?.as_str() {
                        "attack_speed_+%_per_rage" => rage_speed = row.get::<f64>(2)?,
                        "active_skill_minion_1%_attack_speed_+%_per_X_player_dexterity" => {
                            speed_per_dex = row.get::<f64>(2)?
                        }
                        "minion_1%_damage_+%_per_X_player_strength" => {
                            damage_per_str = row.get::<f64>(2)?
                        }
                        "non_skill_base_physical_damage_%_to_convert_to_random_element" => {
                            random = row.get::<f64>(2)?
                        }
                        _ => (),
                    }
                }
            }
            let mut quality = [0.; 5];
            for q in skill
                .get::<Table>("qualityStats")?
                .sequence_values::<Table>()
            {
                let q = q?;
                let index = match q.get::<String>(1)?.as_str() {
                    "active_skill_minion_life_+%_final" => 0,
                    "active_skill_minion_damage_+%_final" => 1,
                    "minion_maximum_life_%_to_gain_as_maximum_energy_shield" => 2,
                    "minion_rage_effect_+%" => {
                        rage_quality = q.get::<f64>(2)?;
                        continue;
                    }
                    "minion_attack_speed_+%" if id == "ManifestWeaponPlayer" => 3,
                    "minion_cast_speed_+%" => 3,
                    "active_skill_minion_hit_damage_stun_multiplier_+%_final" => 4,
                    _ => continue,
                };
                quality[index] = q.get::<f64>(2)?;
            }
            let number = |key, default| {
                actor
                    .get::<Option<f64>>(key)
                    .expect("minion stat")
                    .unwrap_or(default)
            };

            let mut block = 0.;
            let mut stun = 1.;
            let mut can_rage = false;
            let mut life_override = None;
            for modifier in actor.get::<Table>("modList")?.pairs::<i32, Table>() {
                let (_, row) = modifier?;
                if row.get::<String>(1)? == "Condition:CanGainRage" {
                    can_rage = row.get::<bool>(2)?;
                    continue;
                }
                let value = row.get::<f64>(2)?;
                if row.get::<String>(1)? == "Life" {
                    life_override = Some(value);
                } else if row.get::<String>(1)? == "BlockChance" {
                    block += value;
                } else {
                    stun *= 1. + value / 100.;
                }
            }
            let types = lua.globals().get::<Table>("SkillType")?;
            let kinds = skill.get::<Table>("skillTypes")?;
            let companion = kinds.get::<bool>(types.get::<u32>("Companion")?)?
                && !kinds.get::<bool>(types.get::<u32>("MinionsAreUndamagable")?)?;
            let mut choices = Vec::new();
            let mut action_index = 0;
            for action in actor.get::<Table>("skillList")?.sequence_values::<String>() {
                let action = action?;
                let Some(hit) = actions.get::<Option<Table>>(action.as_str())? else {
                    continue;
                };
                action_index += 1;
                let levels = hit.get::<Table>("levels")?;
                let rank = levels.raw_len();
                let level = levels.get::<Table>(rank)?;
                assert_eq!(
                    level.get::<i32>("levelRequirement")?,
                    0,
                    "review scaling of {action}"
                );
                for (j, set) in hit
                    .get::<Table>("statSets")?
                    .sequence_values::<Table>()
                    .enumerate()
                {
                    let set = set?;
                    let set_rank = set.get::<Table>("levels")?.get::<Option<Table>>(rank)?;
                    let field = |key: &str| -> mlua::Result<Option<f64>> {
                        Ok(set_rank
                            .as_ref()
                            .map(|row| row.get::<Option<f64>>(key))
                            .transpose()?
                            .flatten()
                            .or(level.get::<Option<f64>>(key)?))
                    };
                    let flags = set.get::<Table>("baseFlags")?;
                    let attack = flags.get::<bool>("attack")?;
                    assert!(
                        !attack || actor.get::<bool>("baseDamageIgnoresAttackSpeed")?,
                        "review attack time scaling of {action}"
                    );
                    let mut actor_mods = ailment_mods(&set)?;
                    actor_mods.extend(level_modifiers(&set, &[], &set)?);
                    let mut convert = [0.; 5];
                    let mut volleys = None;
                    if let Some(constants) = set.get::<Option<Table>>("constantStats")? {
                        for row in constants.sequence_values::<Table>() {
                            let row = row?;
                            match row.get::<String>(1)?.as_str() {
                                "active_skill_base_physical_damage_%_to_convert_to_fire" => {
                                    convert[1] = row.get::<f64>(2)? / 100.
                                }
                                "active_skill_base_physical_damage_%_to_convert_to_chaos" => {
                                    convert[4] = row.get::<f64>(2)? / 100.
                                }
                                "base_critical_strike_multiplier_+" => actor_mods.push(json!([
                                    "CritMultiplier",
                                    "BASE",
                                    row.get::<f64>(2)?,
                                    0,
                                    false
                                ])),
                                "death_from_above_number_of_volleys" => {
                                    volleys = Some(row.get::<f64>(2)?)
                                }
                                "bleed_on_hit_with_attacks_%" => actor_mods.push(json!([
                                    "BleedChance",
                                    "BASE",
                                    row.get::<f64>(2)?,
                                    0,
                                    false
                                ])),
                                _ => (),
                            }
                        }
                    }
                    let mut spell = minion_spell(&set, misc)?;
                    if !attack && spell.is_none() {
                        let mut range = [[0.; 2]; 5];
                        let row = set.get::<Table>("levels")?.get::<Table>(1)?;
                        for (i, stat) in set.get::<Vec<String>>("stats")?.iter().enumerate() {
                            match stat.as_str() {
                                "secondary_minimum_base_cold_damage" => {
                                    range[2][0] = row.get(i + 1)?
                                }
                                "secondary_maximum_base_cold_damage" => {
                                    range[2][1] = row.get(i + 1)?
                                }
                                _ => (),
                            }
                        }
                        spell = Some(json!({"base":1,"linear":0,"growth":0,"range":range}));
                    }
                    let (time, crit) = if attack {
                        (
                            actor.get::<f64>("attackTime")?
                                / (1. + field("attackSpeedMultiplier")?.unwrap_or_default() / 100.),
                            actor.get::<f64>("critChance")?,
                        )
                    } else {
                        (
                            hit.get::<f64>("castTime")?,
                            field("critChance")?.unwrap_or_default(),
                        )
                    };
                    let cooldown = field("cooldown")?
                        .map(|cd| (cd, level.get::<u32>("storedUses").unwrap_or(1)));
                    let label = set.get::<String>("label")?;
                    let name = hit.get::<String>("name")?;
                    let title = if hit.get::<Table>("statSets")?.raw_len() > 1 {
                        format!("{name} · {label}")
                    } else {
                        name.clone()
                    };
                    let no_hit = flags.get::<Option<bool>>("hit")? == Some(false);
                    let ailment_only = flags.get::<bool>("fakeHit")?;
                    let command = set
                        .get::<Vec<String>>("stats")?
                        .iter()
                        .any(|s| s == "is_commandable_skill");
                    choices.push(json!({"command":command,"ailment_only":ailment_only,"can_rage":can_rage,"rage_quality":rage_quality,"rage_speed":rage_speed,"companion":companion,
                   "action":action_index,"part":j+1,"title":title,"base_multiplier":if no_hit {0.}else{field("baseMultiplier")?.unwrap_or(1.)},"cooldown":cooldown,
                   "name":actor.get::<String>("name")?, "skill":name,
                   "life":actor.get::<f64>("life")?, "es":number("energyShield",0.),
                   "armour":number("armour",1.),"evasion":number("evasion",1.),
                   "resists":(["fireResist","coldResist","lightningResist","chaosResist"].map(|k|number(k,0.))),
                   "damage":number("damage",1.),"spread":number("damageSpread",0.),
                   "melee":flags.get::<bool>("melee")?,"stun":stun,"block":block,"time":time,"crit":crit,"convert":convert,
                   "life_override":life_override,"volleys":volleys,"damage_per_str":damage_per_str,"speed_per_dex":speed_per_dex,"random":random,
                   "spell":if attack {None}else{spell.as_ref()},"attack_dot":if attack {spell.as_ref()}else{None},"quality":quality,"ailment_mods":actor_mods
                }));
                }
            }
            assert!(!choices.is_empty(), "{id}");
            creatures.push(json!({"key":key,"actions":choices}));
        }
        assert!(!creatures.is_empty(), "{id}");
        summons.insert(id, creatures);
    }
    let bonus = |k| {
        misc.get::<Table>(k)?
            .get::<f64>("base_critical_hit_damage_bonus")
    };
    let manifest_weapons = skills
        .get::<Table>("ManifestWeaponPlayer")?
        .get::<BTreeMap<String, bool>>("weaponTypes")?
        .into_keys()
        .collect::<Vec<_>>();
    summon_skills.sort();
    Ok(
        json!({"manifest_weapons":manifest_weapons,"companions":companions,"persistent_undead":persistent_undead,"summon_casts":summon_casts,"summon_skills":summon_skills,"revival":revival,"species":species,"companion_damage":companion_damage,"spectre_fixup":spectre_fixup,"summons":summons,"limits":limits,"levels":misc.get::<Vec<usize>>("minionLevelTable")?,
            "life":misc.get::<Vec<f64>>("monsterAllyLifeTable")?,
            "damage":misc.get::<Vec<f64>>("monsterAllyDamageTable")?,
            "crit":bonus("monsterConstants")?+bonus("playerMinionIntrinsicStats")?,
            "cast":lua.globals().get::<Table>("ModFlag")?.get::<u32>("Cast")?
        }),
    )
}

// Keep every monster available for Spirit and life calculations. Only expose
// actions whose relevant offensive modifiers are understood.
fn spectres(lua: &Lua, skills: &Table, misc: &Table, stat_map: &Table) -> mlua::Result<Value> {
    let curse = skills
        .get::<Table>("SerpentClanCurse")?
        .get::<Table>("statSets")?
        .get::<Table>(1)?
        .get::<Table>("constantStats")?;
    let curse_stat = |id: &str, stat: &str| -> mlua::Result<f64> {
        let rows = skills
            .get::<Table>(id)?
            .get::<Table>("statSets")?
            .get::<Table>(1)?
            .get::<Table>("constantStats")?;
        for row in rows.sequence_values::<Table>() {
            let row = row?;
            if row.get::<String>(1)? == stat {
                return row.get(2);
            }
        }
        panic!("missing {stat} on {id}")
    };
    let despair = curse_stat("AzmeriFabricationDespair", "base_chaos_damage_resistance_%")?;
    let enfeeble = curse_stat(
        "AzmeriFabricationEnfeeble",
        "base_skill_buff_damage_+%_final_to_apply",
    )?;
    let oil = skills
        .get::<Table>("MMSVaalGuardOilTrap")?
        .get::<Table>("statSets")?
        .get::<Table>(1)?;
    let oil_stat = oil
        .get::<Vec<String>>("stats")?
        .iter()
        .position(|s| s == "skill_base_oil_exposure_-_to_total_elemental_resistance")
        .expect("oil exposure");
    let oil_exposure = oil
        .get::<Table>("levels")?
        .get::<Table>(1)?
        .get::<f64>(oil_stat + 1)?;
    let mut vulnerability = [0.; 2];
    for row in curse.sequence_values::<Table>() {
        let row = row?;
        match row.get::<String>(1)?.as_str() {
            "physical_damage_taken_+%" => vulnerability[0] = row.get(2)?,
            "receive_bleeding_chance_%_when_hit_by_attack" => vulnerability[1] = row.get(2)?,
            _ => (),
        }
    }
    let modifier =
        lua.create_function(|lua, args: mlua::MultiValue| lua.create_sequence_from(args))?;
    let hit_type = lua.globals().get::<Table>("SkillType")?.get::<u32>("Hit")?;
    let actors = file(lua, "Spectres")?.call::<Table>((&modifier, &modifier))?;
    let mut result = BTreeMap::new();
    for entry in actors.pairs::<String, Table>() {
        let (id, t) = entry?;
        // CalcActiveSkill skips actions without a data definition. A monster
        // with no known actions receives the default basic attack.
        let actions = t.get::<Vec<String>>("skillList")?;
        let mut choices = vec![];
        for key in &actions {
            if skills.contains_key(key.as_str())? {
                choices.push(monster_action(&t, key, skills, misc, stat_map, hit_type)?);
            }
        }
        if choices.is_empty() {
            choices.push(monster_action(
                &t,
                "MeleeAtAnimationSpeed",
                skills,
                misc,
                stat_map,
                hit_type,
            )?);
        }
        let companion = ["Fire", "Cold", "Lightning", "Chaos"].map(|k| {
            t.get::<Option<f64>>(format!("companion{k}Resist"))
                .expect("companion resistance")
                .unwrap_or_default()
        });
        result.insert(id,json!({
            "oil_exposure":if actions.iter().any(|a|a=="MMSVaalGuardOilTrap"){oil_exposure}else{0.},
            "enfeeble":actions.iter().any(|a|a=="AzmeriFabricationEnfeeble").then_some(enfeeble),
            "despair":actions.iter().any(|a|a=="AzmeriFabricationDespair").then_some(despair),
            "vulnerability":actions.iter().any(|a|a=="SerpentClanCurse").then_some(vulnerability),
            "companion_resists":companion, "actions":choices,
            "flat":t.get::<f64>("spectreReservation")?,"percent":t.get::<f64>("companionReservation")?,
                    }));
    }
    Ok(json!(result))
}

fn monster_action(
    t: &Table,
    action: &str,
    skills: &Table,
    misc: &Table,
    stat_map: &Table,
    hit_type: u32,
) -> mlua::Result<Value> {
    let skill = skills.get::<Table>(action)?;
    let set = skill.get::<Table>("statSets")?.get::<Table>(1)?;
    let flags = set.get::<Table>("baseFlags")?;
    // CalcActiveSkill uses the last level the minion qualifies for.
    // Every rank in these monster action tables has level requirement 0.
    let levels = skill.get::<Table>("levels")?;
    let level = levels.get::<Table>(levels.raw_len())?;
    // Sulphur Gas exports a lightning component but the pinned SkillStatMap
    // only maps its physical damage. Flag it until upstream has a mapping.
    let lightning_dot = "base_lightning_damage_to_deal_per_minute";
    let unmapped_lightning = set
        .get::<Vec<String>>("stats")?
        .iter()
        .any(|s| s == lightning_dot);
    if unmapped_lightning {
        assert!(
            !stat_map.contains_key(lightning_dot)?,
            "review lightning DoT mapping"
        );
    }
    assert_eq!(
        level.get::<i32>("levelRequirement")?,
        0,
        "review level scaling for {action}"
    );
    let spell = if flags.get::<bool>("spell")? || action == "VaalBloodPriestDetonateDead" {
        // These actions have a cast rate but no direct spell damage.
        // An empty spell must never fall back to the actor's attack.
        match action {
            "MPAVaalHumanoidCannon"
            | "MPSAbyssPaleEliteSnowBall"
            | "AzmeriFabricationDespair"
            | "GSWarlockRaiseBugs"
            | "CGESanctumBlackStriderWeb"
            | "SSMJellyfishNettlerMinions"
            | "MudBurrowerMaggotSummon"
            | "AzmeriFabricationTemporalChains"
            | "AzmeriFabricationEnfeeble"
            | "SerpentClanCurse"
            | "GraveyardGhostDashToTarget"
            | "TBBreachElitePaleLightningBoltSpammableLeft" => {
                Some(json!({"base":0,"linear":0,"growth":0,"range":([[0,0];5])}))
            }
            _ => minion_spell(&set, misc)?,
        }
    } else {
        None
    };
    let attack_dot = if flags.get::<bool>("attack")? && flags.get::<bool>("duration")? {
        minion_spell(&set, misc)?
    } else {
        None
    };
    let mut supported = flags.get::<bool>("attack")? || spell.is_some();
    let ranged = matches!(
        t.get::<Option<String>>("weaponType1")?.as_deref(),
        Some("Bow" | "Crossbow")
    );
    let melee = flags.get::<bool>("melee")? && !(ranged && flags.get::<bool>("projectile")?);
    // Some movement actions have attack timing but no Hit skill type.
    let base_multiplier = if flags.get::<bool>("attack")?
        && !skill.get::<Table>("skillTypes")?.get::<bool>(hit_type)?
    {
        0.
    } else {
        level.get::<Option<f64>>("baseMultiplier")?.unwrap_or(1.)
    };
    let mut duration = level.get::<Option<f64>>("cooldown")?;
    if let Some(base) = set.get::<Option<Table>>("baseMods")? {
        for pair in base.pairs::<u32, f64>() {
            duration = Some(pair?.1);
        }
    }
    let cooldown = duration.map(|time| (time, level.get::<u32>("storedUses").unwrap_or(1)));
    let mut convert = [0.; 5];
    let mut block = 0.;
    let mut mods = ailment_mods(&set)?;
    for stat in set.get::<Table>("stats")?.sequence_values::<String>() {
        match stat?.as_str() {
            "cannot_stun" => mods.push(json!(["CannotHeavyStun", "BASE", 1, 0, false])),
            "always_ignite" => mods.push(json!(["EnemyIgniteChance", "BASE", 100, 0, false])),
            _ => (),
        }
    }
    if let Some(n) = level.get::<Option<f64>>("attackSpeedMultiplier")? {
        mods.push(json!(["Speed", "MORE", n, 0, false]));
    }
    if let Some(rows) = set.get::<Option<Table>>("constantStats")? {
        for row in rows.sequence_values::<Table>() {
            let row = row?;
            let value = row.get::<Option<f64>>(2)?.unwrap_or_default();
            match row.get::<String>(1)?.as_str() {
                "active_skill_base_physical_damage_%_to_convert_to_fire" => {
                    convert[1] += value / 100.
                }
                "active_skill_base_physical_damage_%_to_convert_to_cold" => {
                    convert[2] += value / 100.
                }
                "active_skill_base_physical_damage_%_to_convert_to_lightning" => {
                    convert[3] += value / 100.
                }
                "active_skill_attack_speed_+%_final" => {
                    mods.push(json!(["Speed", "MORE", value, 0, false]))
                }
                "active_skill_cast_speed_+%_final" => {
                    mods.push(json!(["Speed", "MORE", value, 0, false]))
                }
                "active_skill_projectile_damage_+%_final" => {
                    mods.push(json!(["Damage", "MORE", value, 0, false]))
                }
                // These data entries lack a corresponding stat mapping in the pinned revision.
                key @ ("maim_on_hit_%"
                | "main_hand_local_chance_to_bleed_on_hit_%"
                | "chance_to_poison_on_hit_with_attacks_%"
                | "monster_reverse_point_blank_damage_-%_at_minimum_range"
                | "voll_slam_damage_+%_final_at_centre") => {
                    assert!(
                        !stat_map.contains_key(key)?
                            && !set
                                .get::<Option<Table>>("statMap")?
                                .is_some_and(|map| map.contains_key(key).unwrap()),
                        "review new {key} mapping"
                    );
                }
                "skill_speed_+%" => mods.push(json!(["Speed", "INC", value, 0, false])),
                "active_skill_base_cold_damage_%_to_convert_to_chaos" => {
                    mods.push(json!(["ColdDamageConvertToChaos", "BASE", value, 0, false]))
                }
                "shock_chance_+%" => mods.push(json!(["EnemyShockChance", "INC", value, 0, false])),
                "active_skill_base_physical_damage_%_to_convert_to_chaos" => {
                    convert[4] += value / 100.
                }
                "active_skill_hit_damage_freeze_multiplier_+%_final" => {
                    mods.push(json!(["EnemyFreezeBuildup", "MORE", value, 0, false]))
                }
                "active_skill_hit_damage_stun_multiplier_+%_final" => {
                    mods.push(json!(["EnemyHeavyStunBuildup", "MORE", value, 0, false]))
                }
                "hit_damage_freeze_multiplier_+%" => {
                    mods.push(json!(["EnemyFreezeBuildup", "INC", value, 0, false]))
                }
                "bleed_on_hit_with_attacks_%" if flags.get::<bool>("attack")? => {
                    mods.push(json!(["BleedChance", "BASE", value, 0, false]))
                }
                "base_poison_duration_+%" => {
                    mods.push(json!(["EnemyPoisonDuration", "INC", value, 0, false]))
                }
                // ShockAsThoughDealing affects magnitude, not chance.
                "active_skill_shock_as_though_damage_+%_final" => (),
                // Unmapped visual, movement and placement parameters in the pinned data.
                key @ ("alternate_minion"
                | "arc_chain_distance"
                | "arc_to_minion_monster_variety_hash"
                | "base_knockback_speed_+%"
                | "base_skill_debuff_action_speed_+%_final_to_inflict"
                | "base_temporal_chains_other_buff_time_passed_+%_to_apply"
                | "damage_vs_tiki_totems_+%"
                | "exsanguinate_angle"
                | "exsanguinate_base_chain_distance"
                | "exsanguinate_base_distance"
                | "exsanguinate_base_secondary_distance"
                | "exsanguinate_secondary_angle"
                | "generic_skill_trigger_id"
                | "ground_blood_art_variation"
                | "ground_caustic_art_variation"
                | "ground_fire_art_variation"
                | "ground_oil_art_variation"
                | "ground_sulphite_art_variation"
                | "ground_web_art_variation"
                | "hex_remove_at_effect_variance"
                | "leap_slam_minimum_distance"
                | "minimum_rain_of_spores_movement_speed_+%_final_cap"
                | "monster_projectile_variation"
                | "non_skill_base_physical_damage_%_to_gain_as_fire"
                | "number_of_monsters_to_summon"
                | "number_of_projectiles_override"
                | "projectile_ballistic_angle_override"
                | "projectile_minimum_range"
                | "rain_of_spores_vines_movement_speed_+%_final"
                | "skill_visual_scale_+%"
                | "spark_min_time_between_target_clearing_ms"
                | "spark_random_duration_%"
                | "summon_specific_monsters_radius_+%"
                | "upheaval_number_of_spikes"
                | "walk_emerge_extra_distance"
                | "wall_maximum_length") => assert!(!stat_map.contains_key(key)?, "review {key}"),
                // Handled in ailment_mods, global curses, or unrelated to the selected hit.
                "accuracy_rating_+%"
                | "active_skill_base_area_of_effect_radius"
                | "active_skill_ignite_effect_+%_final"
                | "apply_X_armour_break_on_hit"
                | "base_chance_to_poison_on_hit_%"
                | "base_movement_velocity_+%"
                | "base_number_of_arrows"
                | "base_projectile_speed_+%"
                | "base_secondary_skill_effect_duration"
                | "base_skill_buff_damage_+%_final_to_apply"
                | "base_skill_detonation_time"
                | "global_chance_to_blind_on_hit_%"
                | "knockback_distance_+%"
                | "physical_damage_taken_+%"
                | "receive_bleeding_chance_%_when_hit_by_attack"
                | "generic_skill_trigger_skills_with_id"
                | "shock_art_variation"
                | "damage_hit_effect_index"
                | "base_skill_area_of_effect_+%"
                | "skill_effect_duration_+%"
                | "base_chaos_damage_resistance_%"
                | "ballistic_bounce_behavior_variation"
                | "monster_mortar_bounce_angle_variance"
                | "mortar_projectile_distance_override"
                | "base_chance_to_inflict_bleeding_%"
                | "projectile_ballistic_gravity_override"
                | "ignite_art_variation"
                | "base_number_of_projectiles"
                | "number_of_additional_projectiles"
                | "number_of_chains"
                | "active_skill_shock_chance_+%_final"
                | "active_skill_ignite_chance_+%_final"
                | "active_skill_area_of_effect_radius_+%_final"
                | "base_skill_effect_duration"
                | "projectile_speed_variation_+%"
                | "movement_speed_+%_final_while_performing_action"
                | "movement_speed_acceleration_+%_per_second_while_performing_action"
                | "active_skill_projectile_speed_+%_variation_final"
                | "spectral_throw_deceleration_override"
                | "monster_breaks_brequel_npc_concentration" => (),
                "ignite_chance_+%" => {
                    mods.push(json!(["EnemyIgniteChance", "INC", value, 0, false]))
                }
                "monster_penalty_against_minions_damage_+%_final_vs_player_minions"
                | "attack_maximum_action_distance_+"
                | "main_hand_local_maim_on_hit_%"
                | "main_hand_base_maximum_attack_distance"
                | "melee_range_+"
                | "spell_maximum_action_distance_+%"
                | "arrow_projectile_variation"
                | "projectile_angle_variance"
                | "projectile_spread_radius" => (),
                _ => supported = false,
            }
        }
    }
    for entry in t.get::<Table>("modList")?.sequence_values::<Table>() {
        let entry = entry?;
        let key = entry.get::<String>(1)?;
        let mode = entry.get::<String>(2)?;
        let amount = entry.get::<f64>(3)?;
        let keywords = entry.get::<u32>(5)?;
        let stat = match key.as_str() {
            "StunDuration"
            | "EnemyCurseLimit"
            | "BlockEffect"
            | "KnockbackImmune"
            | "MeleeWeaponRange"
            | "DamageTaken"
            | "NoEnergyShieldRecharge"
            | "ChaosNotDoubleESDamage"
            | "CurseImmune"
            | "EnduranceChargesMax"
            | "FrenzyChargesMax"
            | "PowerChargesMax"
            | "StunImmune"
            | "PhysicalDamageLifeLeech"
            | "Condition:CanArmourBreak" => continue,
            "BlockChance" if mode == "BASE" => {
                block += amount;
                continue;
            }
            "SkillPhysicalDamageConvertToCold" => {
                convert[2] += amount / 100.;
                continue;
            }
            "AilmentMagnitude" if keywords == 2097152 => "PoisonMagnitude",
            "AilmentMagnitude" if keywords == 4194304 => "BleedMagnitude",
            "Speed"
            | "PhysicalDamage"
            | "PoisonChance"
            | "BleedChance"
            | "DamageGainAsCold"
            | "DamageGainAsChaos"
            | "DamageGainAsLightning"
            | "EnemyPoisonDuration"
            | "EnemyHeavyStunBuildup"
            | "EnemyFreezeBuildup"
            | "BlockChanceMax"
            | "PhysicalCanShock"
            | "EnemyShockMagnitude"
            | "PhysicalCanFreeze"
                if keywords == 0 =>
            {
                &key
            }
            _ => {
                supported = false;
                continue;
            }
        };
        let mode = match mode.as_str() {
            "FLAG" => "BASE",
            s @ ("BASE" | "INC" | "MORE") => s,
            other => panic!("unhandled {key} modifier {other}"),
        };
        mods.push(json!([stat, mode, amount, 0, false]));
    }
    let field = |key: &str, default| {
        t.get::<Option<f64>>(key)
            .expect("monster stat")
            .unwrap_or(default)
    };
    let (time, crit) = if spell.is_some() {
        (
            skill.get::<f64>("castTime")?,
            level.get::<Option<f64>>("critChance")?.unwrap_or(0.),
        )
    } else {
        (field("attackTime", 1.), field("critChance", 0.))
    };
    let damage = field("damage", 1.)
        * if t.get::<bool>("baseDamageIgnoresAttackSpeed")? {
            1.
        } else {
            time
        };
    let resists = ["fire", "cold", "lightning", "chaos"].map(|k| field(&format!("{k}Resist"), 0.));
    Ok(
        json!({"unmapped_lightning":unmapped_lightning,"unavailable":!supported,"name":t.get::<String>("name")?,"skill":skill.get::<String>("name")?,"companion":false,"cast":null,
                    "life":field("life",1.),"es":field("energyShield",0.),"armour":field("armour",1.),"evasion":field("evasion",1.),
                    "resists":resists,"block":block,"crit":crit,"time":time,"cooldown":cooldown,
                    "damage":damage,"spread":field("damageSpread",0.),"melee":melee,"stun":1.,"convert":convert,
                    "spell":spell,"attack_dot":attack_dot,"base_multiplier":base_multiplier,"quality":[0,0,0,0,0],"ailment_mods":mods}
        ),
    )
}
