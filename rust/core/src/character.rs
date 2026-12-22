//! PoE 2 Get Character response to a new, editable PoB document.
//! Authentication and transport belong to the caller.
use super::*;
use serde_json::Value;

pub struct CharacterImport {
    pub name: String,
    pub league: String,
    pub build: Build,
    pub warnings: Vec<String>,
}

#[derive(Deserialize)]
struct Character {
    name: String,
    class: String,
    level: u8,
    #[serde(default)]
    league: String,
    passives: Passives,
    equipment: Option<Vec<Value>>,
    jewels: Option<Vec<Value>>,
    skills: Option<Vec<Value>>,
}

#[derive(Deserialize)]
struct Passives {
    hashes: Vec<Id>,
    specialisations: Option<Value>,
    skill_overrides: Option<Value>,
    quest_stats: Option<Vec<String>>,
    alternate_ascendancy: Option<u32>,
    mastery_effects: Option<Value>,
}

fn fields(value: &Option<Value>) -> Result<impl Iterator<Item = (&String, &Value)>, String> {
    match value {
        Some(Value::Object(map)) => Ok(Some(map).into_iter().flatten()),
        None => Ok(None.into_iter().flatten()),
        // Lua JSON encoders can represent an empty map as [].
        Some(Value::Array(a)) if a.is_empty() => Ok(None.into_iter().flatten()),
        _ => Err("Invalid passive tree metadata".into()),
    }
}

fn plan(class: &str, p: &Passives, warnings: &mut Vec<String>) -> Result<Plan, String> {
    let (base, asc) = game()
        .classes
        .iter()
        .find_map(|c| {
            if c.name == class {
                Some((c.id, 0))
            } else {
                c.ascendancies
                    .iter()
                    .position(|a| a.id == class || a.name == class)
                    .map(|i| (c.id, i + 1))
            }
        })
        .ok_or_else(|| format!("Unknown PoE 2 class or ascendancy {class}"))?;
    if p.alternate_ascendancy.unwrap_or_default() != 0 {
        return Err("Secondary ascendancies are not supported yet".into());
    }
    if p.mastery_effects.as_ref().is_some_and(|v| {
        v.as_object().is_some_and(|m| !m.is_empty()) || v.as_array().is_some_and(|a| !a.is_empty())
    }) {
        warnings.push("Mastery effects were skipped.".into());
    }
    let mut plan = Plan::new(base)?;
    plan.select_ascendancy(asc)?;
    plan.nodes.extend(&p.hashes);
    for (key, ids) in fields(&p.specialisations)? {
        let set = match key.as_str() {
            "set1" => 1,
            "set2" => 2,
            "set3" => 3,
            _ => return Err(format!("Unknown weapon set {key}")),
        };
        for id in ids.as_array().ok_or("Invalid weapon set nodes")? {
            let id = id
                .as_u64()
                .and_then(|v| Id::try_from(v).ok())
                .ok_or("Invalid passive ID")?;
            if plan.weapon_sets.insert(id, set).is_some() {
                return Err(format!("Conflicting weapon sets for passive {id}"));
            }
            plan.nodes.insert(id);
        }
    }
    for (key, info) in fields(&p.skill_overrides)? {
        let id = key.parse().map_err(|_| "Invalid passive override")?;
        let Some(node) = game().node(id).filter(|_| plan.contains(id)) else {
            continue;
        };
        let name = info["name"].as_str().unwrap_or_default();
        if node.kind == Kind::Attribute {
            let choice = node
                .options
                .iter()
                .find_map(|(k, v)| (v.name == name).then(|| k.parse().ok()).flatten())
                .ok_or_else(|| format!("Unknown attribute {name} on passive {id}"))?;
            plan.attributes.insert(id, choice);
        } else if !node.variants.is_empty() {
            let (effect, _) = node
                .variants
                .iter()
                .find(|(_, v)| v.name == name)
                .ok_or_else(|| format!("Unknown variant {name} on passive {id}"))?;
            plan.variants.insert(id, *effect);
        }
    }
    plan.restore_variants()?;
    plan.validate()?;
    Ok(plan)
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn display(s: &str) -> String {
    let mut rest = s;
    let mut result = String::new();
    while let Some((before, after)) = rest.split_once('[') {
        let Some((tag, tail)) = after.split_once(']') else {
            break;
        };
        result.push_str(before);
        result.push_str(tag.rsplit('|').next().unwrap());
        rest = tail;
    }
    result.push_str(rest);
    result
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn slot(item: &Value) -> Option<String> {
    let id = text(&item["inventoryId"]);
    let x = u32::try_from(item["x"].as_u64().unwrap_or(0)).ok()?;
    if id == "PassiveJewels" {
        return game()
            .jewel_slots
            .get(x as usize)
            .map(|id| format!("Jewel {id}"));
    }
    game().inventory.iter().find_map(|(name, (key, pos))| {
        ((key == id || key.strip_suffix('1') == Some(id)) && (key != "Flask1" || x == *pos))
            .then(|| name.clone())
    })
}

fn number(s: &str) -> Option<i32> {
    s.split(|c: char| !c.is_ascii_digit() && c != '-')
        .find_map(|s| s.parse().ok())
}

fn raw_item(item: &Value, warnings: &mut Vec<String>) -> Result<String, String> {
    let rarity = match item["frameType"].as_u64() {
        Some(0 | 11) => "NORMAL",
        Some(1 | 12) => "MAGIC",
        Some(2 | 13) => "RARE",
        Some(3 | 14) => "UNIQUE",
        Some(9 | 10) => "RELIC",
        _ => return Err("unrecognized item rarity".into()),
    };
    let name = display(text(&item["name"]));
    let ty = display(text(&item["typeLine"]));
    if ty.is_empty() {
        return Err("missing item type".into());
    }
    let mut lines = vec![format!("Rarity: {rarity}")];
    if !name.is_empty() {
        lines.push(name);
    }
    lines.push(ty.trim_start_matches("Synthesised ").into());
    if let Some(level) = item["ilvl"].as_u64() {
        lines.push(format!("Item Level: {level}"));
    }
    let mut quality = 0;
    for p in list(&item["properties"]) {
        let key = display(text(&p["name"]));
        let value = text(&p["values"][0][0]);
        match key.as_str() {
            "Armour" | "Energy Shield" | "Runic Ward" | "Evasion Rating" => {
                let sum: i64 = list(&p["values"])
                    .iter()
                    .filter_map(|v| number(text(&v[0])))
                    .map(i64::from)
                    .sum();
                lines.push(format!("{}: {sum}", key.trim_end_matches(" Rating")));
            }
            "Quality" => quality = number(value).unwrap_or(0),
            "Radius" | "Limited to" => lines.push(format!("{key}: {}", display(value))),
            _ => (),
        }
    }
    // Unqualified drops have zero quality. Saved PoB item text can otherwise
    // take the planner's default crafting quality.
    if quality != 0
        || matches!(
            text(&item["inventoryId"]),
            "Weapon"
                | "Weapon2"
                | "Weapon3"
                | "Offhand"
                | "Offhand2"
                | "Offhand3"
                | "BodyArmour"
                | "Helm"
                | "Boots"
                | "Gloves"
                | "Flask"
        )
    {
        lines.push(format!("Quality: {quality}"));
    }
    let sockets = list(&item["sockets"])
        .iter()
        .filter(|s| s["type"] != "jewel")
        .count();
    if sockets > 0 {
        lines.push(format!("Sockets: {}", vec!["S"; sockets].join(" ")));
    }
    let mut runes = Vec::new();
    for socket in list(&item["socketedItems"]) {
        let rune = display(
            socket["baseType"]
                .as_str()
                .unwrap_or_else(|| text(&socket["typeLine"])),
        );
        if game().augments.contains_key(&rune) && sockets > 0 {
            runes.push(format!("Rune: {rune}"));
        } else {
            warnings.push(format!(
                "{ty} • Check socketed item {rune}. Only reported rune modifiers were retained."
            ));
        }
    }
    // Rebuilding only a subset of runes would discard the other cached modifiers.
    if runes.len() == list(&item["socketedItems"]).len() && runes.len() <= sockets {
        lines.extend(runes);
    }
    let mut implicit = vec![];
    for (field, marker) in [
        ("enchantMods", "{enchant}"),
        ("runeMods", "{rune}"),
        ("implicitMods", ""),
    ] {
        append_mods(&mut implicit, item, field, marker);
    }
    for grant in list(&item["grantedSkills"]) {
        implicit.push(display(&format!(
            "{}: {}",
            text(&grant["name"]),
            text(&grant["values"][0][0])
        )));
    }
    lines.push(format!("Implicits: {}", implicit.len()));
    lines.extend(implicit);
    for (field, marker) in [
        ("explicitMods", ""),
        ("craftedMods", "{crafted}"),
        ("fracturedMods", "{fractured}"),
    ] {
        append_mods(&mut lines, item, field, marker);
    }
    for (key, label) in [
        ("corrupted", "Corrupted"),
        ("mirrored", "Mirrored"),
        ("sanctified", "Sanctified"),
    ] {
        if item[key] == true {
            lines.push(label.into());
        }
    }
    Ok(lines.join("\n"))
}

fn append_mods(lines: &mut Vec<String>, item: &Value, field: &str, marker: &str) {
    for m in list(&item[field]) {
        let description = m.as_str().unwrap_or_else(|| text(&m["description"]));
        let flags = m.get("flags").unwrap_or(m);
        let mut prefix = marker.to_owned();
        for flag in ["fractured", "crafted", "desecrated", "mutated"] {
            if flags[flag] == true {
                prefix.push_str(&format!("{{{flag}}}"));
            }
        }
        lines.extend(
            description
                .lines()
                .map(|s| format!("{prefix}{}", display(s))),
        );
    }
}

fn gem(data: &Value) -> Option<&'static Gem> {
    let name = display(text(&data["typeLine"]));
    let support = data["support"] == true;
    let name = if support {
        name.trim_end_matches(" Support")
    } else {
        &name
    };
    game().gems.iter().find(|g| {
        (g.kind == "Support") == support
            && (g.name.eq_ignore_ascii_case(name)
                || g.base_name
                    .as_deref()
                    .is_some_and(|s| s.trim_end_matches(" Support").eq_ignore_ascii_case(name)))
    })
}

fn add_gem(build: &mut Build, data: &Value, g: &Gem, group: Option<usize>) -> Result<(), String> {
    let el = build.append_gem(g, group)?;
    let mut base = None;
    for prop in list(&data["properties"]) {
        let value = text(&prop["values"][0][0]);
        let Some(n) = number(value) else { continue };
        let key = match display(text(&prop["name"])).as_str() {
            "Level" => "level",
            "Quality" => "quality",
            _ if value.contains(" from Gem") => {
                base = Some(n);
                continue;
            }
            _ if value.contains(" from Corruption") => "corruptLevel",
            _ => continue,
        };
        if !(-100..=100).contains(&n) || (key == "level" && n < 1) {
            return Err(format!("Invalid {key} for {}", g.name));
        }
        el.attributes.insert(key.into(), n.to_string());
    }
    if let Some(n) = base {
        if !(1..=100).contains(&n) {
            return Err(format!("Invalid base level for {}", g.name));
        }
        el.attributes.insert("level".into(), n.to_string());
    }
    if data["corrupted"] == true {
        el.attributes.insert("corrupted".into(), "true".into());
    }
    Ok(())
}

fn skills(build: &mut Build, groups: &[Value], warnings: &mut Vec<String>) -> Result<(), String> {
    let grants = build.skills();
    let mut used = std::collections::HashSet::new();
    let mut count = grants.len();
    let mut largest = 0;
    let mut main = 0;
    for data in groups {
        let name = display(text(&data["typeLine"]));
        let skill = gem(data);
        let granted = grants.iter().enumerate().position(|(i, s)| {
            !used.contains(&i)
                && s.gems
                    .first()
                    .is_some_and(|v| v.name == name || skill.is_some_and(|g| g.skill == v.skill))
        });
        let group = if let Some(index) = granted {
            used.insert(index);
            index
        } else if let Some(g) = skill {
            add_gem(build, data, g, None)?;
            count += 1;
            count - 1
        } else {
            warnings.push(format!("Skipped unknown skill {name} and its links."));
            continue;
        };
        let mut size = 1;
        for link in list(&data["socketedItems"]) {
            if let Some(g) = gem(link) {
                add_gem(build, link, g, Some(group))?;
                size += 1;
            } else {
                warnings.push(format!(
                    "Skipped {} linked to {name}.",
                    display(text(&link["typeLine"]))
                ));
            }
        }
        // ImportTab:GuessMainSocketGroup keeps the first group on ties.
        if size > largest {
            largest = size;
            main = group;
        }
    }
    if largest > 0 {
        build.select_skill(main);
    }
    Ok(())
}

// Quest totals can combine multiple rewards. Consume larger matching rewards
// first so that 70 Spirit resolves to 40 + 30, just as in ImportQuestRewardConfig.
fn quests(build: &mut Build, stats: &[String], warnings: &mut Vec<String>) {
    fn stat(s: &str) -> (String, i32) {
        let s = display(s).trim().to_lowercase();
        let n = number(&s).unwrap_or_default();
        (s.replace(&n.to_string(), "#"), n)
    }
    let mut totals = HashMap::new();
    for line in stats {
        let (key, n) = stat(line);
        if key.contains("weapon set passive skill points") {
            continue;
        }
        let total = totals.entry(key).or_insert(0i64);
        *total += i64::from(n);
    }
    let mut rewards = game()
        .quests
        .iter()
        .map(|q| (q, stat(&q.stat)))
        .collect::<Vec<_>>();
    rewards.sort_by_key(|(_, (_, n))| std::cmp::Reverse(*n));
    for (q, (key, n)) in rewards {
        let total = totals.entry(key).or_default();
        let take = n > 0 && *total >= n.into();
        build.set_quest(q, take);
        if take {
            *total -= i64::from(n);
        }
    }
    if totals.values().any(|&v| v != 0) {
        warnings.push("Some quest rewards could not be matched. Review Configuration.".into());
    }
}

impl CharacterImport {
    /// Accept a Get Character response or its character object, never a list entry.
    pub fn parse(input: &str) -> Result<Self, String> {
        if input.len() > 8 * 1024 * 1024 {
            return Err("Character JSON exceeds 8 MiB".into());
        }
        let mut data: Value = serde_json::from_str(input).map_err(|e| {
            format!(
                "Invalid character JSON at line {}, column {}",
                e.line(),
                e.column()
            )
        })?;
        let raw = if data.get("character").is_some() {
            data["character"].take()
        } else {
            data
        };
        let c: Character = serde_json::from_value(raw).map_err(|_| {
            "Expected a full PoE 2 character with passive hashes. A character list entry cannot be imported."
        })?;
        if !(1..=100).contains(&c.level) || c.name.trim().is_empty() {
            return Err("Invalid character name or level".into());
        }
        let mut warnings = vec![];
        let mut build = Build {
            plan: plan(&c.class, &c.passives, &mut warnings)?,
            ..Build::default()
        };
        build.set_level(c.level);
        if !build.plan.uses_tree_rewards() {
            if let Some(stats) = c.passives.quest_stats {
                quests(&mut build, &stats, &mut warnings);
            } else {
                warnings.push("No quest data. Review the default rewards in Configuration.".into());
            }
        }
        if c.equipment.is_none() {
            warnings.push("No equipment data.".into());
        }
        if c.skills.is_none() {
            warnings.push("No skill data.".into());
        }
        let items = c.equipment.unwrap_or_default();
        let jewels = c.jewels.unwrap_or_default();
        let groups = c.skills.unwrap_or_default();
        if items.len() + jewels.len() > 256
            || groups.len() > 128
            || groups.iter().any(|g| list(&g["socketedItems"]).len() > 32)
        {
            return Err("Too many items or skills for a single character".into());
        }
        for item in items.iter().chain(&jewels) {
            let Some(slot) = slot(item) else {
                warnings.push(format!(
                    "Skipped {} in unknown slot {}.",
                    text(&item["typeLine"]),
                    text(&item["inventoryId"])
                ));
                continue;
            };
            let raw = match raw_item(item, &mut warnings) {
                Ok(raw) => raw,
                Err(reason) => {
                    warnings.push(format!("Skipped {slot} • {reason}"));
                    continue;
                }
            };
            let id = build.add_item(&raw)?;
            if let Some(node) = slot.strip_prefix("Jewel ") {
                if let Err(err) = build.socket_jewel(&id, Some(node.parse().unwrap())) {
                    warnings.push(format!("{slot} left unequipped • {err}"));
                }
            } else {
                build.equip(&id, Some(&slot));
            }
        }
        for item in build.items() {
            if item.base_type().is_none() {
                warnings.push(format!(
                    "Unknown item base in {}. Check its modifiers in Calcs.",
                    item.slot.as_deref().unwrap_or("jewel socket")
                ));
            }
        }
        skills(&mut build, &groups, &mut warnings)?;
        if let Some(adjusted) = build.reconcile_weapons() {
            build = adjusted;
        }
        Ok(Self {
            name: c.name,
            league: c.league,
            build,
            warnings,
        })
    }
}
