use super::*;
use crate::calc::GroupAction;
use base64::{
    Engine,
    engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD},
};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use std::io::{Read, Write};
use xmltree::XMLNode;

/// Optional numeric inputs for the enemy attack used by defence and trigger calculations.
/// An explicit zero overrides the encounter default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyHitInput {
    TimeMs,
    CritChance,
    CritDamage,
    PhysicalOverwhelm,
    FirePen,
    ColdPen,
    LightningPen,
}
impl EnemyHitInput {
    fn key(self) -> &'static str {
        match self {
            Self::TimeMs => "enemySpeed",
            Self::CritChance => "enemyCritChance",
            Self::CritDamage => "enemyCritDamage",
            Self::PhysicalOverwhelm => "enemyPhysicalOverwhelm",
            Self::FirePen => "enemyFirePen",
            Self::ColdPen => "enemyColdPen",
            Self::LightningPen => "enemyLightningPen",
        }
    }
}
const LIMIT: usize = 16 * 1024 * 1024;
const ATTRS: [&str; 3] = ["strNodes", "dexNodes", "intNodes"];
pub(crate) fn attr<'a>(el: &'a Element, key: &str) -> &'a str {
    el.attributes.get(key).map_or("", String::as_str)
}
pub(crate) fn minion_selection(gem: &Element, count: usize) -> (usize, usize) {
    let action = minion_index(gem).min(count);
    let part = children(gem, "MinionSkillIndexLookup")
        .find(|lookup| attr(lookup, "grantedEffect") == attr(gem, "skillId"))
        .and_then(|lookup| {
            children(lookup, "MinionSkillIndexMap")
                .find(|m| attr(m, "skillIndex").parse().ok() == Some(action))
        })
        .and_then(|m| attr(m, "statSetIndex").parse().ok())
        .unwrap_or(1);
    (action, part)
}
pub(crate) fn minion_index(gem: &Element) -> usize {
    attr(gem, "skillMinionSkill")
        .parse::<usize>()
        .unwrap_or(1)
        .max(1)
}
fn put(el: &mut Element, key: &str, value: impl ToString) {
    el.attributes.insert(key.into(), value.to_string());
}
pub(crate) fn children<'a>(
    el: &'a Element,
    name: &'a str,
) -> impl Iterator<Item = &'a Element> + Clone {
    el.children
        .iter()
        .filter_map(XMLNode::as_element)
        .filter(move |e| e.name == name)
}
// As in calcs.resolveStatSetIndex, a patch can remove a single stat set.
// Check against the source data, including parts the Rust engine cannot yet
// calculate. Preserve unknown effects and independent sidebar/Calcs choices.
fn repair_stat_sets(skills: &mut Element) {
    fn elements<'a>(
        node: &'a mut Element,
        name: &'static str,
    ) -> impl Iterator<Item = &'a mut Element> {
        node.children
            .iter_mut()
            .filter_map(XMLNode::as_mut_element)
            .filter(move |e| e.name == name)
    }
    fn repair(node: &mut Element, key: &str, count: usize) {
        if let Ok(index) = attr(node, key).parse::<i64>()
            && !(1..=count as i64).contains(&index)
        {
            put(node, key, 1);
        }
    }
    for gem in elements(skills, "SkillSet")
        .flat_map(|set| elements(set, "Skill"))
        .flat_map(|group| elements(group, "Gem"))
    {
        let creature = attr(gem, "skillMinion").to_owned();
        let calcs_creature = attr(gem, "skillMinionCalcs").to_owned();
        for row in gem.children.iter_mut().filter_map(XMLNode::as_mut_element) {
            let id = attr(row, "grantedEffect");
            match row.name.as_str() {
                "StatSetIndex" | "StatSetCalcsIndex" => {
                    if let Some(&count) = game().skills.stat_set_counts.get(id) {
                        repair(row, "index", count);
                    }
                }
                "MinionSkillIndexLookup" | "MinionSkillIndexLookupCalcs" => {
                    let id = id.to_owned();
                    let selected = if row.name == "MinionSkillIndexLookupCalcs" {
                        &calcs_creature
                    } else {
                        &creature
                    };
                    for map in elements(row, "MinionSkillIndexMap") {
                        if let Ok(action) = attr(map, "skillIndex").parse::<usize>()
                            && let Some(count) = game()
                                .minion_actions_for(&id, selected)
                                .filter(|&(i, _, _)| i == action)
                                .map(|(_, part, _)| part)
                                .max()
                        {
                            repair(map, "statSetIndex", count);
                        }
                    }
                }
                _ => (),
            }
        }
    }
}
fn append<'a>(el: &'a mut Element, name: &str) -> &'a mut Element {
    el.children.push(XMLNode::Element(Element::new(name)));
    el.children.last_mut().unwrap().as_mut_element().unwrap()
}
fn ensure<'a>(el: &'a mut Element, name: &str) -> &'a mut Element {
    if el.get_child(name).is_none() {
        append(el, name);
    }
    el.get_mut_child(name).unwrap()
}
fn text(el: &Element) -> String {
    el.get_text().unwrap_or_default().trim().to_string()
}
fn ids(value: &str) -> Result<Vec<Id>, String> {
    if value.is_empty() {
        return Ok(vec![]);
    }
    value
        .split(',')
        .map(|s| s.trim().parse().map_err(|_| format!("Invalid node ID {s}")))
        .collect()
}
fn joined(ids: impl Iterator<Item = Id>) -> String {
    ids.map(|i| i.to_string()).collect::<Vec<_>>().join(",")
}
fn active_spec_mut(doc: &mut Element) -> &mut Element {
    let tree = doc.get_mut_child("Tree").unwrap();
    let selected = index(tree).unwrap();
    tree.children
        .iter_mut()
        .filter_map(XMLNode::as_mut_element)
        .filter(|e| e.name == "Spec")
        .nth(selected)
        .unwrap()
}

// An item added after import can reuse the missing ID.
fn discard_missing_jewels(doc: &mut Element) {
    let ids: std::collections::HashSet<_> = children(doc.get_child("Items").unwrap(), "Item")
        .map(|item| attr(item, "id").to_owned())
        .collect();
    let tree = doc.get_mut_child("Tree").unwrap();
    for spec in tree
        .children
        .iter_mut()
        .filter_map(XMLNode::as_mut_element)
        .filter(|e| e.name == "Spec")
    {
        if let Some(sockets) = spec.get_mut_child("Sockets") {
            sockets.children.retain(|entry| {
                !entry
                    .as_element()
                    .is_some_and(|e| e.name == "Socket" && !ids.contains(attr(e, "itemId")))
            });
        }
    }
}

fn index(tree: &Element) -> Result<usize, String> {
    tree.attributes
        .get("activeSpec")
        .map_or(Some(1), |s| s.parse::<usize>().ok())
        .and_then(|i| i.checked_sub(1))
        .ok_or("Invalid active spec".into())
}
fn parse(input: &str) -> Result<Element, String> {
    let input = input.trim();
    if input.len() > LIMIT * 2 {
        return Err("Build exceeds size limit".into());
    }
    let mut xml = Vec::new();
    if input.starts_with('<') {
        xml.extend(input.as_bytes());
    } else {
        let bytes = URL_SAFE
            .decode(input)
            .or_else(|_| URL_SAFE_NO_PAD.decode(input))
            .map_err(|_| "Paste PoB XML or a share code, not a link")?;
        ZlibDecoder::new(bytes.as_slice())
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut xml)
            .map_err(|_| "Invalid compressed build")?;
    }
    if xml.len() > LIMIT {
        return Err("Build exceeds 16 MiB".into());
    }
    // xmltree builds recursively. Bound nesting before handing it untrusted input.
    let mut depth = 0;
    for event in xml::EventReader::new(xml.as_slice()) {
        use xml::reader::XmlEvent::*;
        match event.map_err(|e| e.to_string())? {
            Doctype { .. } => return Err("Document types are not supported".into()),
            StartElement { .. } => {
                depth += 1;
                if depth > 48 {
                    return Err("XML nesting limit exceeded".into());
                }
            }
            EndElement { .. } => depth -= 1,
            _ => (),
        }
    }
    Element::parse(xml.as_slice()).map_err(|e| e.to_string())
}

impl Build {
    pub fn import(input: &str) -> Result<Self, String> {
        let mut doc = parse(input)?;
        if doc.name != "PathOfBuilding2" {
            return Err("Expected a Path of Building 2 build".into());
        }
        let b = doc.get_child("Build").ok_or("Missing Build")?;
        let level = attr(b, "level")
            .parse()
            .ok()
            .filter(|v| (1..=100).contains(v))
            .ok_or("Invalid level")?;
        let tree = doc.get_child("Tree").ok_or("Missing Tree")?;
        let spec = children(tree, "Spec")
            .nth(index(tree)?)
            .ok_or("Missing active tree")?;
        if attr(spec, "treeVersion") != game().version {
            return Err(format!(
                "Only tree {} is supported. Convert a copy in PoB first.",
                game().version
            ));
        }
        if !matches!(attr(spec, "secondaryAscendClassId"), "" | "nil" | "0") {
            return Err("Secondary ascendancies cannot be edited yet".into());
        }
        let class = spec
            .attributes
            .get("classInternalId")
            .or_else(|| spec.attributes.get("classId"))
            .ok_or("Missing class")?
            .parse()
            .map_err(|_| "Invalid class")?;
        let mut plan = Plan::new(class)?;
        let asc = match spec.attributes.get("ascendancyInternalId") {
            Some(id) if id.is_empty() => 0,
            Some(id) => {
                plan.class()
                    .ascendancies
                    .iter()
                    .position(|a| a.id == *id)
                    .ok_or("Unknown ascendancy")?
                    + 1
            }
            None => attr(spec, "ascendClassId")
                .parse()
                .map_err(|_| "Invalid ascendancy")?,
        };
        plan.select_ascendancy(asc)?;
        plan.nodes.extend(ids(spec
            .attributes
            .get("nodes")
            .ok_or("Missing passive node list")?)?);
        if let Some(a) = spec
            .get_child("Overrides")
            .and_then(|o| o.get_child("AttributeOverride"))
        {
            if a.get_child("other").is_some() {
                return Err("Unsupported attribute overrides".into());
            }
            for (i, key) in ATTRS.iter().enumerate() {
                for id in ids(attr(a, key))? {
                    if game().node(id).is_none_or(|n| n.kind != Kind::Attribute)
                        || plan.attributes.insert(id, i as u8 + 1).is_some()
                    {
                        return Err("Invalid attribute selection".into());
                    }
                }
            }
        }
        for entry in spec.children.iter().filter_map(XMLNode::as_element) {
            if let Some(set) = entry.name.strip_prefix("WeaponSet") {
                let set = set
                    .parse::<u8>()
                    .ok()
                    .filter(|s| (1..=3).contains(s))
                    .ok_or("Unknown weapon set")?;
                for id in ids(entry
                    .attributes
                    .get("nodes")
                    .ok_or("Missing weapon-set passive list")?)?
                {
                    if plan.weapon_sets.insert(id, set).is_some() {
                        return Err("Passive assigned to multiple weapon sets".into());
                    }
                }
            }
        }
        if let Some(overrides) = spec.get_child("Overrides") {
            for entry in children(overrides, "VariantOverride") {
                let id = attr(entry, "nodeId")
                    .parse()
                    .map_err(|_| "Invalid passive choice node")?;
                let effect = attr(entry, "effectId")
                    .parse()
                    .map_err(|_| "Invalid passive choice effect")?;
                if plan.variants.insert(id, effect).is_some() {
                    return Err(format!("Duplicate choice on passive {id}"));
                }
            }
        }
        plan.tree_rewards = attr(spec, "treeQuestRewards") == "true";
        plan.restore_variants()?;
        plan.validate()?;
        let notes = doc.get_child("Notes").map(text).unwrap_or_default();
        for (parent, set, active) in [
            ("Skills", "SkillSet", "activeSkillSet"),
            ("Items", "ItemSet", "activeItemSet"),
            ("Config", "ConfigSet", "activeConfigSet"),
        ] {
            let section = ensure(&mut doc, parent);
            if section.get_child(set).is_none() {
                if section.children.iter().any(|n| n.as_element().is_some()) {
                    return Err(format!("Legacy {parent} layout is unsupported"));
                }
                put(section, active, 1);
                put(append(section, set), "id", 1);
            }
            if !children(section, set).any(|s| attr(s, "id") == attr(section, active)) {
                return Err(format!("Invalid {active}"));
            }
        }
        discard_missing_jewels(&mut doc);
        repair_stat_sets(doc.get_mut_child("Skills").unwrap());
        let mut build = Self {
            level,
            notes,
            original: Some(plan.clone()),
            skill_quality_bonus: 0,
            late_charge_quality: 0,
            trigger_path: Vec::new(),
            plan,
            doc: Arc::new(doc),
        };
        build.sync_granted_skills();
        build.sync_tree_skills();
        Ok(build)
    }

    pub fn xml(&self) -> String {
        let mut doc = self
            .tree_snapshot()
            .map_or_else(|| (*self.doc).clone(), |b| Arc::unwrap_or_clone(b.doc));
        let b = doc.get_mut_child("Build").unwrap();
        put(b, "level", self.level);
        put(b, "characterLevelAutoMode", false);
        put(b, "targetVersion", &game().target);
        put(b, "className", &self.plan.class().name);
        put(
            b,
            "ascendClassName",
            self.plan.ascendancy().map_or("None", |a| a.name.as_str()),
        );
        // Cached outputs from the previous planner must not survive an edit.
        b.children.retain(|n| {
            !n.as_element().is_some_and(|e| {
                matches!(
                    e.name.as_str(),
                    "PlayerStat" | "MinionStat" | "FullDPSSkill" | "Buffs"
                )
            })
        });
        if self.original.as_ref() != Some(&self.plan) {
            let spec = active_spec_mut(&mut doc);
            put(spec, "treeVersion", &game().version);
            put(spec, "classId", self.plan.class().id);
            put(spec, "classInternalId", self.plan.class().id);
            put(spec, "ascendClassId", self.plan.ascendancy_id());
            put(
                spec,
                "ascendancyInternalId",
                self.plan.ascendancy().map_or("", |a| a.id.as_str()),
            );
            put(spec, "nodes", joined(self.plan.allocated()));
            // Keep the reward model even after the last quest node is refunded.
            if self.plan.uses_tree_rewards() {
                put(spec, "treeQuestRewards", true);
            } else {
                spec.attributes.remove("treeQuestRewards");
            }
            spec.take_child("URL");
            spec.children.retain(|node| {
                !node
                    .as_element()
                    .is_some_and(|e| e.name.starts_with("WeaponSet"))
            });
            for set in 1..=3 {
                let nodes = joined(
                    self.plan
                        .weapon_sets
                        .iter()
                        .filter_map(|(&id, &mode)| (mode == set).then_some(id)),
                );
                if !nodes.is_empty() {
                    put(append(spec, &format!("WeaponSet{set}")), "nodes", nodes);
                }
            }
            let overrides = ensure(spec, "Overrides");
            overrides
                .children
                .retain(|n| !n.as_element().is_some_and(|e| e.name == "VariantOverride"));
            for (&id, &effect) in &self.plan.variants {
                let entry = append(overrides, "VariantOverride");
                put(entry, "nodeId", id);
                put(entry, "effectId", effect);
            }
            let a = ensure(overrides, "AttributeOverride");
            for (i, key) in ATTRS.iter().enumerate() {
                put(
                    a,
                    key,
                    joined(
                        self.plan
                            .attributes
                            .iter()
                            .filter(|(_, v)| **v as usize == i + 1)
                            .map(|(&id, _)| id),
                    ),
                );
            }
        }
        if doc.get_child("Notes").map(text).unwrap_or_default() != self.notes {
            ensure(&mut doc, "Notes").children = vec![XMLNode::Text(self.notes.clone())];
        }
        let mut out = vec![];
        doc.write(&mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    pub fn code(&self) -> String {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(self.xml().as_bytes()).unwrap();
        URL_SAFE.encode(encoder.finish().unwrap())
    }
    fn set(&self, name: &'static str) -> &Element {
        let (section, id) = self.active(name);
        children(section, name)
            .find(|s| attr(s, "id") == id)
            .unwrap()
    }
    fn active(&self, name: &str) -> (&Element, &str) {
        let parent = match name {
            "SkillSet" => "Skills",
            "ItemSet" => "Items",
            "ConfigSet" => "Config",
            _ => unreachable!(),
        };
        let section = self.doc.get_child(parent).unwrap();
        (section, attr(section, &format!("active{name}")))
    }
    fn set_mut(&mut self, name: &str) -> &mut Element {
        let (section, id) = self.active(name);
        let (parent, id) = (section.name.clone(), id.to_owned());
        Arc::make_mut(&mut self.doc)
            .get_mut_child(parent.as_str())
            .unwrap()
            .children
            .iter_mut()
            .filter_map(XMLNode::as_mut_element)
            .find(|s| s.name == name && attr(s, "id") == id)
            .unwrap()
    }

    pub fn set_item_weapon_set(&mut self, set: u8) {
        if (1..=3).contains(&set) {
            let active = self.set_mut("ItemSet");
            active.attributes.remove("useSecondWeaponSet");
            put(active, "weaponSet", set);
            let items = Arc::make_mut(&mut self.doc).get_mut_child("Items").unwrap();
            items.attributes.remove("useSecondWeaponSet");
            put(items, "weaponSet", set);
        }
    }
    pub fn item_weapon_set(&self) -> u8 {
        let set = self.set("ItemSet");
        attr(set, "weaponSet")
            .parse()
            .unwrap_or(if attr(set, "useSecondWeaponSet") == "true" {
                2
            } else {
                1
            })
    }
    // SkillsTab resolves a group assigned to several sets against the
    // Items tab first. The main group's resolved set determines equipment.
    pub(crate) fn resolved_set(group: &Element, items: u8) -> u8 {
        let choices = group_weapon_sets(group);
        let allowed = |n: &u8| matches!(n, 1..=3) && choices[usize::from(*n) - 1];
        if allowed(&items) {
            items
        } else {
            (1..=3).find(allowed).unwrap_or(items)
        }
    }
    pub(crate) fn socket_groups(&self) -> impl Iterator<Item = &Element> {
        children(self.set("SkillSet"), "Skill").filter(|s| attr(s, "removed") != "true")
    }
    pub fn weapon_set(&self) -> u8 {
        let items = self.item_weapon_set();
        self.socket_groups()
            .nth(self.main_skill())
            .map_or(items, |g| Self::resolved_set(g, items))
    }
    pub(crate) fn enabled_groups(&self) -> impl Iterator<Item = (&Element, bool)> {
        let items = self.item_weapon_set();
        let active = self.weapon_set();
        self.socket_groups()
            .filter(|group| attr(group, "enabled") != "false")
            .map(move |group| (group, Self::resolved_set(group, items) == active))
    }
    pub(crate) fn active_groups(&self) -> impl Iterator<Item = &Element> {
        self.enabled_groups()
            .filter_map(|(group, active)| active.then_some(group))
    }
    pub(crate) fn group_gems(&self, index: usize) -> Option<(Vec<&Element>, bool)> {
        let group = self.socket_groups().nth(index)?;
        if attr(group, "enabled") == "false"
            || Self::resolved_set(group, self.item_weapon_set()) != self.weapon_set()
        {
            return None;
        }
        let mut gems: Vec<_> = children(group, "Gem").collect();
        if let Some(source) = game().skills.source_gem(group)
            && let Some(pos) = gems.iter().position(|g| std::ptr::eq(*g, source))
        {
            gems[..=pos].rotate_right(1);
        }
        let selected = attr(group, "mainActiveSkill").parse::<usize>().unwrap_or(1);
        let actions = game().skills.support_actions(group);
        let loading = if !actions.is_empty() {
            gems.first()
                .is_some_and(|g| game().skills.has_ammo(attr(g, "skillId")))
                && actions.get(selected.saturating_sub(1)) == Some(&GroupAction::Native(2))
        } else if gems.first().is_some_and(|g| {
            game().is_meta(attr(g, "skillId"))
                || game()
                    .skills
                    .action_binding(attr(g, "skillId"), 1)
                    .is_some()
        }) {
            false
        } else {
            match attr(group, "mainActiveSkill") {
                "" | "1" => false,
                "2" => true,
                _ => return None,
            }
        };
        Some((gems, loading))
    }
    pub(crate) fn config(&self, name: &str, kind: &str) -> Option<&str> {
        self.input(name).map(|n| attr(n, kind))
    }
    pub fn skills(&self) -> Vec<Skill> {
        self.socket_groups()
            .map(|s| Skill {
                item_slot: item_source_slot(s).map(str::to_owned),
                tree_node: attr(s, "source")
                    .strip_prefix("Tree:")
                    .and_then(|s| s.parse().ok()),
                weapon_sets: group_weapon_sets(s),
                meta_action: game()
                    .skills
                    .source_gem(s)
                    .filter(|g| game().is_meta(attr(g, "skillId")))
                    .map(|_| attr(s, "mainActiveSkill").parse().unwrap_or(1)),
                full_dps: attr(s, "includeInFullDPS") == "true",
                count: s.get_child("Gem").map_or(1, |g| skill_count(s, g)),
                part: Self::part_target(s).and_then(|(gem, id)| {
                    game().skill_parts(id).next()?;
                    attack_part(s, gem, id)
                }),
                summon_count: s
                    .get_child("Gem")
                    .filter(|g| game().multiple_reservation(attr(g, "skillId")))
                    .map(|g| skill_count(s, g)),
                enabled: attr(s, "enabled") != "false",
                dot: s.get_child("Gem").and_then(|g| {
                    let id = attr(g, "skillId");
                    game()
                        .skills
                        .has_dot_part(id)
                        .then(|| stat_set(g, id) == Some(2))
                }),
                loading: game()
                    .skills
                    .source_gem(s)
                    .filter(|g| game().skills.has_ammo(attr(g, "skillId")))
                    .and_then(|_| {
                        let n = attr(s, "mainActiveSkill").parse::<usize>().unwrap_or(1);
                        match game().skills.support_actions(s).get(n.saturating_sub(1)) {
                            Some(GroupAction::Granted(_)) => None,
                            Some(GroupAction::Native(i)) => Some(*i == 2),
                            None => Some(n == 2),
                        }
                    }),
                gems: children(s, "Gem")
                    .map(|g| GemInstance {
                        global_effect: global_support(attr(g, "skillId"))
                            .map(|name| (name, attr(g, "enableGlobal2") == "true")),
                        stages: game()
                            .stage_limit_at_quality(
                                attr(g, "skillId"),
                                attr(g, "quality").parse().unwrap_or(0),
                            )
                            .map(|limit| {
                                attr(g, "skillStageCount")
                                    .parse::<u32>()
                                    .unwrap_or(1)
                                    .clamp(1, limit)
                            }),
                        skill: attr(g, "skillId").into(),
                        name: attr(g, "nameSpec").into(),
                        level: attr(g, "level").parse().unwrap_or(1),
                        quality: attr(g, "quality").parse().unwrap_or(0),
                        enabled: attr(g, "enabled") != "false",
                    })
                    .collect(),
            })
            .collect()
    }
    pub fn main_skill(&self) -> usize {
        attr(self.doc.get_child("Build").unwrap(), "mainSocketGroup")
            .parse::<usize>()
            .unwrap_or(1)
            .saturating_sub(1)
    }
    pub fn select_skill(&mut self, index: usize) {
        if index < self.skills().len() {
            put(
                Arc::make_mut(&mut self.doc).get_mut_child("Build").unwrap(),
                "mainSocketGroup",
                index + 1,
            )
        }
    }
    fn group(&mut self, index: usize) -> Option<&mut Element> {
        self.set_mut("SkillSet")
            .children
            .iter_mut()
            .filter_map(XMLNode::as_mut_element)
            .filter(|s| s.name == "Skill" && attr(s, "removed") != "true")
            .nth(index)
    }
    fn remove_group(&mut self, index: usize) {
        let set = self.set_mut("SkillSet");
        let (pos, _) = set
            .children
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                n.as_element()
                    .is_some_and(|g| g.name == "Skill" && attr(g, "removed") != "true")
            })
            .nth(index)
            .unwrap();
        set.children.remove(pos);
    }
    pub fn set_group_weapon_sets(&mut self, index: usize, allowed: [bool; 3]) {
        if let Some(group) = self.group(index) {
            if item_source_slot(group).is_some_and(|slot| slot.starts_with("Weapon ")) {
                return;
            }
            for (key, on) in ["set1", "set2", "set3"].into_iter().zip(allowed) {
                put(group, key, on);
            }
        }
    }
    pub fn set_group_enabled(&mut self, index: usize, enabled: bool) {
        if let Some(group) = self.group(index) {
            put(group, "enabled", enabled);
        }
    }
    pub fn include_in_full_dps(&mut self, index: usize, include: bool) {
        if let Some(group) = self.group(index) {
            put(group, "includeInFullDPS", include);
        }
    }
    pub fn set_group_count(&mut self, index: usize, count: u32) {
        if let Some(group) = self.group(index) {
            put(group, "groupCount", count);
        }
    }
    pub fn set_summon_count(&mut self, index: usize, count: u32) {
        let Some(group) = self.group(index) else {
            return;
        };
        if !group
            .get_child("Gem")
            .is_some_and(|g| game().multiple_reservation(attr(g, "skillId")))
        {
            return;
        }
        if group.attributes.contains_key("groupCount") {
            put(group, "groupCount", count);
        } else if let Some(gem) = group.get_mut_child("Gem") {
            put(gem, "count", count);
        }
    }
    pub(crate) fn monster_key<'a>(&'a self, gem: &'a Element) -> Option<&'a str> {
        let library = match attr(gem, "skillId") {
            "SummonBeastPlayer" => "BeastCompanion",
            "SummonSpectrePlayer" => "Spectre",
            _ => return None,
        };
        let selected = attr(gem, "skillMinion");
        let mut ids = children(self.doc.get_child("Build")?, library).map(|node| attr(node, "id"));
        let first = ids.next()?;
        Some(if first == selected || ids.any(|s| s == selected) {
            selected
        } else {
            first
        })
    }
    pub fn minion_action(&self, index: usize) -> Option<(usize, usize)> {
        let gem = self.socket_groups().nth(index)?.get_child("Gem")?;
        Some(minion_selection(gem, self.minion_choices(index).last()?.0))
    }
    pub fn set_minion_action(&mut self, index: usize, action: usize, part: usize) -> bool {
        if !self
            .minion_choices(index)
            .any(|(i, j, _)| i == action && j == part)
        {
            return false;
        }
        let Some(g) = self.group(index).and_then(|s| s.get_mut_child("Gem")) else {
            return false;
        };
        let id = attr(g, "skillId").to_owned();
        for (key, lookup) in [
            ("skillMinionSkill", "MinionSkillIndexLookup"),
            ("skillMinionSkillCalcs", "MinionSkillIndexLookupCalcs"),
        ] {
            put(g, key, action);
            let pos = g.children.iter().position(|n| {
                n.as_element()
                    .is_some_and(|e| e.name == lookup && attr(e, "grantedEffect") == id)
            });
            let node = if let Some(i) = pos {
                g.children[i].as_mut_element().unwrap()
            } else {
                let n = append(g, lookup);
                put(n, "grantedEffect", &id);
                n
            };
            node.children.retain(|n| {
                !n.as_element().is_some_and(|e| {
                    e.name == "MinionSkillIndexMap"
                        && attr(e, "skillIndex").parse().ok() == Some(action)
                })
            });
            let row = append(node, "MinionSkillIndexMap");
            put(row, "skillIndex", action);
            put(row, "statSetIndex", part);
        }
        true
    }
    pub fn monster_action(&self, index: usize) -> Option<usize> {
        let gem = self.socket_groups().nth(index)?.get_child("Gem")?;
        let count = self.monster_choices(index).count();
        (count > 0).then(|| minion_index(gem).min(count))
    }
    pub fn set_monster_action(&mut self, index: usize, action: usize) -> bool {
        if !self.monster_choices(index).any(|(i, _, _)| i == action) {
            return false;
        }
        let g = self.group(index).unwrap().get_mut_child("Gem").unwrap();
        for key in ["skillMinionSkill", "skillMinionSkillCalcs"] {
            put(g, key, action);
        }
        true
    }
    pub fn selected_monster(&self, index: usize) -> Option<&str> {
        self.monster_key(self.socket_groups().nth(index)?.get_child("Gem")?)
    }
    pub fn set_summon_type(&mut self, index: usize, key: &str) -> bool {
        if !self.summon_types(index).any(|(id, _)| id == key) {
            return false;
        }
        let Some(g) = self.group(index).and_then(|s| s.get_mut_child("Gem")) else {
            return false;
        };
        for k in ["skillMinion", "skillMinionCalcs"] {
            put(g, k, key);
        }
        self.set_minion_action(index, 1, 1)
    }
    pub fn set_monster(&mut self, index: usize, key: &str) -> bool {
        let Some(name) = game().monster_name(key) else {
            return false;
        };
        let Some(g) = self.group(index).and_then(|s| s.get_mut_child("Gem")) else {
            return false;
        };
        let (library, label) = match attr(g, "skillId") {
            "SummonBeastPlayer" => ("BeastCompanion", "Companion"),
            "SummonSpectrePlayer" => ("Spectre", "Spectre"),
            _ => return false,
        };
        put(g, "nameSpec", format!("{label}: {name}"));
        for k in ["skillMinion", "skillMinionCalcs"] {
            put(g, k, key);
        }
        for k in ["skillMinionSkill", "skillMinionSkillCalcs"] {
            put(g, k, 1);
        }
        let build = Arc::make_mut(&mut self.doc).get_mut_child("Build").unwrap();
        if !children(build, library).any(|entry| attr(entry, "id") == key) {
            put(append(build, library), "id", key);
        }
        true
    }
    // A stat set belongs to the gem that grants that particular effect.
    // Other gems may hold independent choices in the same socket group.
    fn part_target(group: &Element) -> Option<(&Element, &str)> {
        let skills = &game().skills;
        if let Some(effect) = skills.selected_grant(group) {
            let gem = children(group, "Gem").find(|g| {
                attr(g, "enabled") != "false" && skills.grants_effect(attr(g, "skillId"), effect)
            })?;
            return Some((gem, effect));
        }
        let mut gem = skills.source_gem(group)?;
        if game().is_meta(attr(gem, "skillId")) {
            let action = attr(group, "mainActiveSkill").parse::<usize>().unwrap_or(1);
            if let Some(a) = crate::calc::meta::actions(group)
                .into_iter()
                .find(|a| a.number == action)
            {
                gem = a.source;
            }
        }
        Some((gem, attr(gem, "skillId")))
    }
    pub fn part_skill(&self, index: usize) -> Option<&str> {
        Self::part_target(self.socket_groups().nth(index)?).map(|(_, id)| id)
    }
    pub fn set_skill_part(&mut self, index: usize, part: usize) {
        let Some(group) = self.group(index) else {
            return;
        };
        let Some((target, id)) = Self::part_target(group) else {
            return;
        };
        let Some(pos) = group
            .children
            .iter()
            .position(|n| n.as_element().is_some_and(|g| std::ptr::eq(g, target)))
        else {
            return;
        };
        let absolute = crate::calc::meta::actions(group)
            .into_iter()
            .find(|a| std::ptr::eq(a.source, target) && a.part == Some(part))
            .map(|a| a.number);
        let absolute = absolute.or_else(|| {
            let (n, _, _) = game().skills.action_binding(id, part)?;
            game()
                .skills
                .support_actions(group)
                .iter()
                .position(|a| *a == GroupAction::Native(n))
                .map(|i| i + 1)
        });
        let key = id.to_owned();
        let id = key.as_str();
        let Some(g) = group.children[pos].as_mut_element() else {
            return;
        };
        if let Some((action, effect, index)) = game().skills.action_binding(id, part) {
            if action == 2 && id == "DarkEffigyPlayer" {
                put(g, "enableGlobal2", true);
            }
            Self::write_part(g, effect, index);
            let action = absolute.unwrap_or(action);
            for key in ["mainActiveSkill", "mainActiveSkillCalcs"] {
                put(group, key, action);
            }
        } else if game().skill_parts(id).any(|(i, _)| i == part) {
            let effect = game().skills.shot(id).unwrap_or(id).to_owned();
            Self::write_part(g, &effect, part);
        }
    }
    pub fn set_dot_part(&mut self, index: usize, dot: bool) {
        let Some(g) = self.group(index).and_then(|s| s.get_mut_child("Gem")) else {
            return;
        };
        let id = attr(g, "skillId").to_owned();
        if !game().skills.has_dot_part(&id) {
            return;
        }
        Self::write_part(g, &id, if dot { 2 } else { 1 });
    }
    fn write_part(g: &mut Element, id: &str, index: usize) {
        for key in ["StatSetIndex", "StatSetCalcsIndex"] {
            g.children.retain(|node| {
                !node
                    .as_element()
                    .is_some_and(|n| n.name == key && attr(n, "grantedEffect") == id)
            });
            let part = append(g, key);
            put(part, "grantedEffect", id);
            put(part, "index", index);
        }
        g.attributes.remove("statSetIndex");
        g.attributes.remove("statSetIndexCalcs");
    }
    pub fn support_actions(&self, index: usize) -> Option<(usize, Vec<&'static str>)> {
        let group = self.socket_groups().nth(index)?;
        let actions = game().skills.support_actions(group);
        if actions.is_empty() {
            return None;
        }
        let selected = attr(group, "mainActiveSkill").parse().unwrap_or(1);
        let id = attr(game().skills.source_gem(group)?, "skillId");
        Some((
            selected,
            actions
                .into_iter()
                .map(|action| match action {
                    GroupAction::Granted(effect) => game().skills.effect_label(effect),
                    GroupAction::Native(1) if game().skills.has_ammo(id) => "Fire",
                    GroupAction::Native(2) if game().skills.has_ammo(id) => "Load ammunition",
                    GroupAction::Native(n) => game()
                        .skill_parts(id)
                        .find(|(part, _)| {
                            game()
                                .skills
                                .action_binding(id, *part)
                                .is_some_and(|a| a.0 == n)
                        })
                        .map_or("Main skill", |(_, label)| label),
                })
                .collect(),
        ))
    }
    pub fn set_support_action(&mut self, index: usize, action: usize) {
        if let Some(group) = self.group(index) {
            let count = game().skills.support_actions(group).len();
            if count > 0 && (1..=count).contains(&action) {
                for key in ["mainActiveSkill", "mainActiveSkillCalcs"] {
                    put(group, key, action);
                }
            }
        }
    }
    fn selected_support(&self, index: usize) -> Option<GroupAction<'static>> {
        let group = self.socket_groups().nth(index)?;
        let action = attr(group, "mainActiveSkill").parse::<usize>().unwrap_or(1);
        game()
            .skills
            .support_actions(group)
            .get(action.saturating_sub(1))
            .copied()
    }
    fn restore_support(&mut self, index: usize, previous: Option<GroupAction<'_>>) {
        // Removing a granted action clamps each saved selection independently.
        let count = self
            .minion_choices(index)
            .last()
            .map(|v| v.0)
            .or_else(|| self.monster_choices(index).last().map(|v| v.0));
        if let Some(count) = count
            && let Some(g) = self.group(index).and_then(|s| s.get_mut_child("Gem"))
        {
            for key in ["skillMinionSkill", "skillMinionSkillCalcs"] {
                if attr(g, key).parse::<usize>().is_ok_and(|n| n > count) {
                    put(g, key, count);
                }
            }
        }
        if let Some(id) = previous
            && let Some(group) = self.group(index)
        {
            let actions = game().skills.support_actions(group);
            let action = actions
                .iter()
                .position(|&x| x == id)
                .or_else(|| actions.iter().position(|a| *a == GroupAction::Native(1)))
                .map_or_else(
                    || match id {
                        GroupAction::Native(n) => n,
                        _ => 1,
                    },
                    |i| i + 1,
                );
            for key in ["mainActiveSkill", "mainActiveSkillCalcs"] {
                put(group, key, action);
            }
        }
    }
    pub fn meta_choices(&self, index: usize) -> Vec<(usize, &str, bool)> {
        let Some(group) = self.socket_groups().nth(index) else {
            return vec![];
        };
        crate::calc::meta::actions(group)
            .into_iter()
            .map(|a| {
                if let Some(part) = a.part
                    && let Some((_, label)) = game()
                        .skill_parts(attr(a.source, "skillId"))
                        .find(|(n, _)| *n == part)
                {
                    return (a.number, label, a.enabled);
                }
                let label = a.effect.map_or_else(
                    || attr(a.source, "nameSpec"),
                    |id| game().skills.effect_label(id),
                );
                (a.number, label, a.enabled)
            })
            .collect()
    }
    pub fn set_meta_spell(&mut self, index: usize, action: usize) {
        if let Some(group) = self.group(index)
            && crate::calc::meta::actions(group)
                .iter()
                .any(|a| a.enabled && a.number == action)
        {
            for key in ["mainActiveSkill", "mainActiveSkillCalcs"] {
                put(group, key, action);
            }
        }
    }
    pub fn monster_power(&self) -> f64 {
        self.config("monsterPower", "number")
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 0.)
            .unwrap_or(20.)
    }
    pub fn set_monster_power(&mut self, n: f64) {
        if n.is_finite() && n >= 0. {
            self.set_input("monsterPower", "number", n)
        }
    }
    /// Upstream ModParser currently omits the slower line on Idol of Thruldana.
    pub fn pob_poison_rate(&self) -> bool {
        self.config("pobIgnoreSlowerPoison", "boolean") == Some("true")
    }
    pub fn set_pob_poison_rate(&mut self, on: bool) {
        if on {
            self.set_input("pobIgnoreSlowerPoison", "boolean", true);
        } else {
            self.remove_input("pobIgnoreSlowerPoison");
        }
    }
    pub fn charm_charges_per_second(&self) -> f64 {
        self.config("multiplierCharmChargesUsedPerSecond", "number")
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v > 0.)
            .unwrap_or(0.)
    }
    pub fn set_charm_charges_per_second(&mut self, n: f64) {
        if n.is_finite() && n > 0. {
            self.set_input("multiplierCharmChargesUsedPerSecond", "number", n)
        } else {
            self.remove_input("multiplierCharmChargesUsedPerSecond")
        }
    }
    pub fn set_loading(&mut self, index: usize, loading: bool) {
        if let Some(group) = self.group(index)
            && game()
                .skills
                .source_gem(group)
                .is_some_and(|g| game().skills.has_ammo(attr(g, "skillId")))
        {
            let n = if loading { 2 } else { 1 };
            let action = game()
                .skills
                .support_actions(group)
                .iter()
                .position(|a| *a == GroupAction::Native(n))
                .map_or(n, |i| i + 1);
            for key in ["mainActiveSkill", "mainActiveSkillCalcs"] {
                put(group, key, action);
            }
        }
    }
    pub fn add_gem(&mut self, gem: &Gem, group: Option<usize>) -> Result<(), String> {
        self.append_gem(gem, group).map(|_| ())
    }
    pub(crate) fn append_gem(
        &mut self,
        gem: &Gem,
        group: Option<usize>,
    ) -> Result<&mut Element, String> {
        let parent = if let Some(i) = group {
            self.group(i).ok_or("Choose a skill first")?
        } else {
            let s = append(self.set_mut("SkillSet"), "Skill");
            for key in ["enabled", "set1", "set2", "set3"] {
                put(s, key, true)
            }
            put(s, "mainActiveSkill", 1);
            s
        };
        let g = append(parent, "Gem");
        put(g, "nameSpec", &gem.name);
        put(g, "gemId", &gem.id);
        put(g, "variantId", &gem.variant);
        put(g, "skillId", &gem.skill);
        if gem.skill == "DarkEffigyPlayer" || global_support(&gem.skill).is_some() {
            put(g, "enableGlobal2", true);
        }
        put(g, "enabled", true);
        put(g, "level", gem.level);
        put(g, "quality", 0);
        Ok(g)
    }
    pub fn update_gem(&mut self, i: usize, j: usize, value: &GemInstance) {
        let previous = self.selected_support(i);
        let granted = j == 0
            && self.socket_groups().nth(i).is_some_and(|s| {
                attr(s, "source").starts_with("Tree:") || item_source_slot(s).is_some()
            });
        if let Some(g) = self.group(i).and_then(|s| {
            s.children
                .iter_mut()
                .filter_map(XMLNode::as_mut_element)
                .filter(|g| g.name == "Gem")
                .nth(j)
        }) {
            if !granted {
                put(g, "enabled", value.enabled);
                put(g, "level", value.level);
                put(g, "quality", value.quality);
            }
            if let Some((_, enabled)) = value.global_effect {
                put(g, "enableGlobal2", enabled);
            }

            if let Some(n) = value.stages
                && let Some(limit) =
                    game().stage_limit_at_quality(attr(g, "skillId"), value.quality)
            {
                put(g, "skillStageCount", n.clamp(1, limit));
            }
        }
        self.restore_support(i, previous);
    }
    pub fn remove_gem(&mut self, i: usize, j: usize) {
        let previous = self.selected_support(i);
        let Some(s) = self.group(i) else { return };
        if j == 0 && (attr(s, "source").starts_with("Tree:") || item_source_slot(s).is_some()) {
            return;
        }
        if let Some((idx, _)) = s
            .children
            .iter()
            .enumerate()
            .filter(|(_, n)| n.as_element().is_some_and(|g| g.name == "Gem"))
            .nth(j)
        {
            s.children.remove(idx);
        }
        if s.get_child("Gem").is_none() {
            let main = self.main_skill();
            self.remove_group(i);
            self.select_skill(if main == i {
                0
            } else {
                main - usize::from(main > i)
            });
        } else {
            self.restore_support(i, previous);
        }
    }
    // Socket assignments live on the active passive spec. Switching item
    // sets or refunding the socket must not erase its saved jewel.
    pub fn socket_jewel(&mut self, id: &str, node: Option<Id>) -> Result<(), String> {
        let item = self
            .items()
            .into_iter()
            .find(|i| i.id == id)
            .ok_or("Missing jewel")?;
        if !item.is_jewel() {
            return Err("Only jewels fit in a passive socket".into());
        }
        if let Some(n) = node
            && (!self.plan.contains(n) || !game().node(n).is_some_and(|v| v.kind == Kind::Socket))
        {
            return Err("Choose an allocated jewel socket".into());
        }
        if item.slot.is_some() {
            self.equip(id, None);
        }
        let sockets = ensure(active_spec_mut(Arc::make_mut(&mut self.doc)), "Sockets");
        sockets.children.retain(|entry| {
            !entry.as_element().is_some_and(|s| {
                s.name == "Socket"
                    && (attr(s, "itemId") == id
                        || node.is_some_and(|n| attr(s, "nodeId").parse::<Id>() == Ok(n)))
            })
        });
        if let Some(n) = node {
            let entry = append(sockets, "Socket");
            put(entry, "nodeId", n);
            put(entry, "itemId", id);
        }
        Ok(())
    }
    pub fn items(&self) -> Vec<Item> {
        let set = self.set("ItemSet");
        let tree = self.doc.get_child("Tree").unwrap();
        let spec = children(tree, "Spec").nth(index(tree).unwrap()).unwrap();
        let jewels: HashMap<_, _> = spec
            .get_child("Sockets")
            .into_iter()
            .flat_map(|s| children(s, "Socket"))
            .filter_map(|s| Some((attr(s, "itemId"), attr(s, "nodeId").parse::<Id>().ok()?)))
            .collect();
        children(self.doc.get_child("Items").unwrap(), "Item")
            .map(|item| {
                let id = attr(item, "id");
                Item {
                    jewel_socket: jewels.get(id).copied(),
                    id: id.into(),
                    raw: text(item),
                    slot: children(set, "Slot")
                        .find(|s| attr(s, "itemId") == id)
                        .map(|s| attr(s, "name").into()),
                }
            })
            .collect()
    }
    pub fn add_item(&mut self, raw: &str) -> Result<String, String> {
        // The paste path in Item:Item normalises dash separators. XML
        // imports use ParseRaw directly and must retain the saved text.
        let raw = raw.trim().replace(['‐', '‑', '‒', '–', '—', '―', '−'], "-");
        let raw = raw
            .strip_prefix("Item Class: ")
            .and_then(|s| s.split_once('\n'))
            .map_or(raw.as_str(), |(_, item)| item.trim_start());
        if !raw.starts_with("Rarity: ") || raw.lines().count() < 2 {
            return Err("Paste item text starting with Item Class or Rarity".into());
        }
        let items = Arc::make_mut(&mut self.doc).get_mut_child("Items").unwrap();
        let id = children(items, "Item")
            .filter_map(|n| attr(n, "id").parse::<u32>().ok())
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or("Item ID overflow")?
            .to_string();
        let item = append(items, "Item");
        put(item, "id", &id);
        item.children.push(XMLNode::Text(raw.into()));
        Ok(id)
    }
    /// Flask and charm activation belongs to the slot in the selected item set.
    pub fn slot_active(&self, name: &str) -> bool {
        children(self.set("ItemSet"), "Slot")
            .any(|s| attr(s, "name") == name && attr(s, "active") == "true")
    }
    pub fn set_slot_active(&mut self, name: &str, active: bool) {
        if !name.starts_with("Charm ") && !name.starts_with("Flask ") {
            return;
        }
        if let Some(s) = self
            .set_mut("ItemSet")
            .children
            .iter_mut()
            .filter_map(XMLNode::as_mut_element)
            .find(|s| {
                s.name == "Slot"
                    && attr(s, "name") == name
                    && !matches!(attr(s, "itemId"), "" | "0")
            })
        {
            put(s, "active", active)
        }
    }
    pub fn equip(&mut self, id: &str, slot: Option<&str>) {
        if !self.items().iter().any(|item| item.id == id) {
            return;
        }
        let set = self.set_mut("ItemSet");
        let mut done = false;
        for s in set
            .children
            .iter_mut()
            .filter_map(XMLNode::as_mut_element)
            .filter(|s| s.name == "Slot")
        {
            if attr(s, "itemId") == id {
                put(s, "itemId", 0)
            }
            if Some(attr(s, "name")) == slot {
                put(s, "itemId", id);
                done = true;
            }
        }
        if let Some(name) = slot.filter(|_| !done) {
            let s = append(set, "Slot");
            put(s, "name", name);
            put(s, "itemId", id)
        }
        self.sync_granted_skills();
    }
    /// CalcSetup caches only state that differs from a fresh granted skill.
    fn customized_grant(group: &Element) -> bool {
        children(group, "Gem").nth(1).is_some()
            || !attr(group, "label").trim().is_empty()
            || attr(group, "enabled") == "false"
            || attr(group, "includeInFullDPS") == "true"
            || (!item_source_slot(group).is_some_and(|slot| slot.starts_with("Weapon "))
                && ["set1", "set2", "set3"]
                    .iter()
                    .any(|key| attr(group, key) == "false"))
            || ["groupCount", "mainActiveSkill", "mainActiveSkillCalcs"]
                .iter()
                .any(|key| !matches!(attr(group, key), "" | "1"))
    }

    /// Refresh the editable skill list after direct changes to the passive plan.
    /// Calculating or exporting a build also resolves outstanding changes.
    pub fn sync_tree_skills(&mut self) {
        if let Some(updated) = self.tree_snapshot() {
            *self = updated;
        }
    }

    pub(crate) fn tree_snapshot(&self) -> Option<Self> {
        let data = game();
        let mut grants = BTreeMap::new();
        for id in self.plan.allocated() {
            let Some(node) = data.node(id) else { continue };
            for line in &self.plan.effect(node).stats {
                if line.starts_with("Grants Skill: ")
                    && let Some(&index) = data.tree_grants.get(line)
                {
                    let gem = &data.gems[index];
                    grants.insert((format!("Tree:{id}"), gem.skill.as_str()), gem);
                }
            }
        }
        // Changes to the level of an existing grant must leave the user's
        // supports, chosen stat set and Full DPS settings intact.
        let mut updated = None;
        let main = self.main_skill();
        let mut selected = main;
        let mut removed = 0;
        for (i, group) in self.socket_groups().enumerate() {
            let source = attr(group, "source");
            if !source.starts_with("Tree:") {
                continue;
            }
            let Some(first) = group.get_child("Gem") else {
                continue;
            };
            let skill = attr(first, "skillId");
            if let Some(gem) = grants.remove(&(source.to_owned(), skill)) {
                let level = gem.tree_level(self.level);
                if attr(first, "level").parse::<usize>() != Ok(level)
                    || attr(first, "enabled") == "false"
                    || attr(first, "quality").parse::<u32>().unwrap_or(0) != 0
                    || attr(first, "gemId").is_empty()
                {
                    let build = updated.get_or_insert_with(|| self.clone());
                    let first = build
                        .group(i - removed)
                        .unwrap()
                        .get_mut_child("Gem")
                        .unwrap();
                    put(first, "level", level);
                    put(first, "gemId", &gem.id);
                    put(first, "quality", 0);
                    put(first, "enabled", true);
                }
            } else if data
                .tree_grants
                .values()
                .any(|&index| data.gems[index].skill == skill)
            {
                let build = updated.get_or_insert_with(|| self.clone());
                let group = build.group(i - removed).unwrap();
                if Self::customized_grant(group) {
                    Self::cache_grant(group, source, skill);
                } else {
                    build.remove_group(i - removed);
                }
                if i < main {
                    selected = selected.saturating_sub(1);
                } else if i == main {
                    selected = 0;
                }
                removed += 1;
            }
        }
        for ((source, skill), gem) in grants {
            let level = gem.tree_level(self.level);
            let set = updated
                .get_or_insert_with(|| self.clone())
                .set_mut("SkillSet");
            // Older saves can lack source metadata. CalcSetup only adopts
            // a group when the skill data marks it fromTree and its level
            // matches. A user-created copy at a different level stays separate.
            if data.skills.from_tree.binary_search(&gem.skill).is_ok()
                && let Some(group) = set
                    .children
                    .iter_mut()
                    .filter_map(XMLNode::as_mut_element)
                    .find(|g| {
                        g.name == "Skill"
                            && attr(g, "removed") != "true"
                            && attr(g, "source").is_empty()
                            && g.get_child("Gem").is_some_and(|first| {
                                attr(first, "skillId") == skill
                                    && attr(first, "level").parse::<usize>() == Ok(level)
                            })
                    })
            {
                put(group, "source", source);
                group.attributes.remove("slot");
                let first = group.get_mut_child("Gem").unwrap();
                put(first, "enabled", true);
                put(first, "gemId", &gem.id);
                put(first, "quality", 0);
                continue;
            }
            Self::restore_grant(set, &source, "", gem, level);
        }
        if let Some(build) = &mut updated
            && selected != main
        {
            put(
                Arc::make_mut(&mut build.doc)
                    .get_mut_child("Build")
                    .unwrap(),
                "mainSocketGroup",
                selected + 1,
            );
        }
        updated
    }

    fn cache_grant(group: &mut Element, source: &str, skill: &str) {
        group.take_child("Gem");
        group.attributes.remove("source");
        let slot = group.attributes.remove("slot").unwrap_or_default();
        put(group, "removed", true);
        put(group, "removedSource", source);
        put(group, "removedSlot", slot);
        put(group, "removedSkillId", skill);
    }
    fn restore_grant(set: &mut Element, source: &str, slot: &str, gem: &Gem, level: usize) {
        // PoB caches a removed group without its first gem. Restoring
        // at the end keeps all other active group indices stable.
        let skill = &gem.skill;
        let cached = set.children.iter().position(|n| {
            n.as_element().is_some_and(|g| {
                g.name == "Skill"
                    && attr(g, "removed") == "true"
                    && attr(g, "removedSource") == source
                    && attr(g, "removedSlot") == slot
                    && attr(g, "removedSkillId") == skill.as_str()
            })
        });
        let mut group = if let Some(pos) = cached {
            let XMLNode::Element(mut g) = set.children.remove(pos) else {
                unreachable!()
            };
            for key in ["removed", "removedSource", "removedSlot", "removedSkillId"] {
                g.attributes.remove(key);
            }
            g
        } else {
            let mut g = Element::new("Skill");
            put(&mut g, "enabled", true);
            put(&mut g, "mainActiveSkill", 1);
            g
        };
        put(&mut group, "source", source);
        let mut first = Element::new("Gem");
        put(&mut first, "skillId", skill);
        put(&mut first, "nameSpec", &gem.name);
        put(&mut first, "gemId", &gem.id);
        put(&mut first, "variantId", &gem.variant);
        put(&mut first, "enabled", true);
        put(&mut first, "quality", 0);
        put(&mut first, "level", level);
        group.children.insert(0, XMLNode::Element(first));
        if !slot.is_empty() {
            put(&mut group, "slot", slot);
            if slot.starts_with("Weapon ") {
                let n = if slot.ends_with(" Swap") {
                    2
                } else if slot.ends_with(" Set 3") {
                    3
                } else {
                    1
                };
                for i in 1..=3 {
                    put(&mut group, &format!("set{i}"), i == n);
                }
            }
        }
        set.children.push(XMLNode::Element(group));
    }
    fn sync_granted_skills(&mut self) {
        for mut item in self.items() {
            let grants = item.granted_skills();
            if grants.is_empty() {
                continue;
            }
            let mut lines = item.raw.lines().map(str::trim);
            let (Some(rarity), Some(name)) = (lines.next(), lines.next()) else {
                continue;
            };
            let source = if rarity.eq_ignore_ascii_case("Rarity: UNIQUE")
                || rarity.eq_ignore_ascii_case("Rarity: RARE")
            {
                let Some(base) = lines.next() else { continue };
                format!("Item:{}:{name}, {base}", item.id)
            } else {
                format!("Item:{}:{name}", item.id)
            };
            for (gem, level) in grants {
                let matches = |g: &Element| {
                    g.name == "Skill"
                        && attr(g, "source") == source
                        && g.get_child("Gem")
                            .is_some_and(|first| attr(first, "skillId") == gem.skill)
                };
                let pos = self.socket_groups().position(matches);
                if let Some(index) = pos {
                    let group = self.group(index).unwrap();
                    if Some(attr(group, "slot")) == item.slot.as_deref() {
                        // The equipped item supplies the source, even when a
                        // saved group omits gemId or records a capped level.
                        let first = group.get_mut_child("Gem").unwrap();
                        put(first, "gemId", &gem.id);
                        put(first, "level", level);
                        put(first, "quality", 0);
                        put(first, "enabled", true);
                        continue;
                    }
                    if Self::customized_grant(group) {
                        Self::cache_grant(group, &source, &gem.skill);
                    } else {
                        self.remove_group(index);
                    }
                    let main = self.main_skill();
                    if main >= index {
                        let selected = if main == index { 0 } else { main - 1 };
                        put(
                            Arc::make_mut(&mut self.doc).get_mut_child("Build").unwrap(),
                            "mainSocketGroup",
                            selected + 1,
                        );
                    }
                }
                let set = self.set_mut("SkillSet");
                // Early Rust saves retained the source gem in a removed group.
                if let Some(legacy) = set
                    .children
                    .iter_mut()
                    .filter_map(XMLNode::as_mut_element)
                    .find(|g| matches(g) && attr(g, "removed") == "true")
                {
                    Self::cache_grant(legacy, &source, &gem.skill);
                }
                if let Some(slot) = item.slot.as_deref() {
                    Self::restore_grant(set, &source, slot, gem, level);
                }
            }
        }
    }
    fn input(&self, key: &str) -> Option<&Element> {
        children(self.set("ConfigSet"), "Input").find(|n| attr(n, "name") == key)
    }
    pub fn corpse_life(&self) -> Option<u32> {
        self.config("detonateDeadCorpseLife", "number")
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|&n| n > 0)
    }
    fn set_enemy_effect(&mut self, toggle: &str, key: &str, value: u32) {
        if value == 0 {
            self.remove_input(toggle);
            self.remove_input(key);
        } else {
            self.set_input(toggle, "boolean", true);
            self.set_input(key, "number", value);
        }
    }
    pub fn shock_stacks(&self) -> u32 {
        self.config("ShockStacks", "number")
            .and_then(|s| s.parse().ok())
            .unwrap_or(1)
            .max(1)
    }
    pub fn chill_stacks(&self) -> u32 {
        self.config("ChillStacks", "number")
            .and_then(|s| s.parse().ok())
            .unwrap_or(1)
            .max(1)
    }
    pub fn set_shock_stacks(&mut self, n: u32) {
        if n <= 1 {
            self.remove_input("ShockStacks");
        } else {
            self.set_input("ShockStacks", "number", n);
        }
    }
    pub fn set_chill_stacks(&mut self, n: u32) {
        if n <= 1 {
            self.remove_input("ChillStacks");
        } else {
            self.set_input("ChillStacks", "number", n);
        }
    }
    pub fn set_enemy_shock(&mut self, value: u32) {
        self.set_enemy_effect("conditionEnemyShocked", "conditionShockEffect", value);
    }
    pub fn set_enemy_chill(&mut self, value: u32) {
        self.set_enemy_effect(
            "conditionEnemyChilled",
            "conditionEnemyChilledEffect",
            value,
        );
    }
    // Order matches the damaging ailments in CalcOffence.
    pub const ENEMY_AILMENTS: [&'static str; 3] = ["Ignite", "Poison", "Bleed"];
    const STACK_INPUTS: [&'static str; 3] = [
        "multiplierIgniteOnEnemy",
        "multiplierPoisonOnEnemy",
        "multiplierBleedsOnEnemy",
    ];
    pub fn enemy_ailment_stacks(&self) -> [u32; 3] {
        Self::STACK_INPUTS.map(|key| {
            self.config(key, "number")
                .and_then(|raw| raw.parse().ok())
                .unwrap_or(0)
        })
    }
    pub fn set_enemy_ailment_stacks(&mut self, name: &str, count: u32) {
        if let Some(i) = Self::ENEMY_AILMENTS.iter().position(|&n| n == name) {
            let key = Self::STACK_INPUTS[i];
            if count == 0 {
                self.remove_input(key);
            } else {
                self.set_input(key, "number", count);
            }
        }
    }
    pub(crate) fn summoned_totems(&self) -> Option<u32> {
        self.config("TotemsSummoned", "number")?.parse().ok()
    }
    pub fn set_summoned_totems(&mut self, count: Option<u32>) {
        if let Some(n) = count {
            self.set_input("TotemsSummoned", "number", n);
        } else {
            self.remove_input("TotemsSummoned");
        }
    }
    /// Explicit zero stacks differs from a missing count, which PoB defaults to ten.
    pub fn critical_weakness(&self) -> Option<u32> {
        self.condition("EnemyCriticalWeakness").then(|| {
            self.config("enemyCriticalWeaknessStacks", "number")
                .and_then(|n| n.parse::<i32>().ok())
                .unwrap_or(10)
                .clamp(0, 10) as u32
        })
    }
    pub fn set_critical_weakness(&mut self, stacks: Option<u32>) {
        if let Some(n) = stacks {
            self.set_input("conditionEnemyCriticalWeakness", "boolean", true);
            self.set_input("enemyCriticalWeaknessStacks", "number", n.min(10));
        } else {
            self.remove_input("conditionEnemyCriticalWeakness");
            self.remove_input("enemyCriticalWeaknessStacks");
        }
    }
    pub fn faerie_fire_stacks(&self) -> u32 {
        self.config("multiplierFaerieFireStackCount", "number")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0)
            .min(10)
    }
    pub fn set_faerie_fire_stacks(&mut self, stacks: u32) {
        self.set_input("multiplierFaerieFireStackCount", "number", stacks.min(10));
    }
    pub fn set_withered_stacks(&mut self, value: u32) {
        self.set_input("multiplierWitheredStackCount", "number", value.min(10));
    }
    pub fn set_ally_life(&mut self, index: usize, n: Option<u32>) {
        let Some(&key) = ["TotalSpectreLife", "TotalTotemLife", "TotalCompanionLife"].get(index)
        else {
            return;
        };
        if let Some(n) = n {
            self.set_input(key, "number", n);
        } else {
            self.remove_input(key);
        }
    }
    pub fn set_corpse_life(&mut self, n: Option<u32>) {
        if let Some(n) = n.filter(|&n| n > 0) {
            self.set_input("detonateDeadCorpseLife", "number", n);
        } else {
            self.remove_input("detonateDeadCorpseLife");
        }
    }
    /// A missing count and zero both mean maximum break in ConfigOptions.
    pub fn armour_break(&self) -> u32 {
        self.config("multiplierArmourBreak", "number")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    }
    pub fn set_armour_break(&mut self, amount: u32) {
        if amount == 0 {
            self.remove_input("multiplierArmourBreak");
        } else {
            self.set_input("multiplierArmourBreak", "number", amount);
        }
    }
    pub(crate) fn fully_broken(&self) -> bool {
        self.condition("EnemyArmourBroken") && self.armour_break() == 0
    }
    fn condition_key(name: &str) -> String {
        match name {
            "CastDashRecently" => "conditionUsedDashRecently".into(),
            "ArcLightningInfused" => "arcLightningInfused".into(),
            "BannerPlanted" => "bannerPlanted".into(),
            "OnLeyline" => "onLeyline".into(),
            "CompanionInPresence" => "companionInPresence".into(),
            "EldritchEmpowermentSacrifice" => "eldritchEmpowermentSacrifice".into(),
            "ParryActive" => "parryActive".into(),
            "FlameWallAddedDamage" => "flameWallAddedDamage".into(),
            "FlameWallInfused" => "flameWallInfused".into(),
            "AlchemistsGenius" | "Elusive" | "Onslaught" | "ArcaneSurge" | "UnholyMight"
            | "Adrenaline" => {
                format!("buff{name}")
            }
            "MinionsFullLife" => "minionsConditionFullLife".into(),
            "MinionsFullEnergyShield" => "minionsConditionFullEnergyShield".into(),
            "MinionsCreatedRecently" => "minionsConditionCreatedRecently".into(),
            "MinionOnslaught" => "minionBuffOnslaught".into(),
            "MinionUnholyMight" => "minionbuffUnholyMight".into(),
            "EnemyHigherLifePercent" => "clashCondition".into(),
            "Moved2m" => "momentumDamage".into(),
            "RecentLightningSkill" => "risingTempestLightning".into(),
            "RecentColdSkill" => "risingTempestCold".into(),
            "ChilledSelf" => "conditionSelfChill".into(),
            "RecentFireSkill" => "risingTempestFire".into(),
            _ => format!("condition{name}"),
        }
    }
    pub(crate) fn blocked_recently(&self) -> bool {
        [
            "BlockedRecently",
            "BlockedAttackRecently",
            "BlockedSpellRecently",
            "ParriedRecently",
        ]
        .iter()
        .any(|k| self.condition(k))
    }
    pub fn condition(&self, name: &str) -> bool {
        let value = self.config(&Self::condition_key(name), "boolean");
        // ConfigOptions defaults companionInPresence to true. HaveCompanion
        // is a separate guard, independent of the saved checkbox state.
        value.map_or(name == "CompanionInPresence", |v| v == "true")
    }
    pub fn set_condition(&mut self, name: &str, on: bool) {
        if !crate::CONDITIONS.iter().any(|(key, _)| *key == name) {
            return;
        }
        let key = Self::condition_key(name);
        if on != (name == "CompanionInPresence") {
            self.set_input(&key, "boolean", on);
        } else {
            self.remove_input(&key);
        }
    }
    pub fn quest(&self, q: &Quest) -> bool {
        !self.plan.uses_tree_rewards()
            && self
                .input(&q.key)
                .is_none_or(|n| attr(n, "boolean") != "false")
    }

    pub fn minions_in_presence(&self) -> Option<u32> {
        // ConfigTab skips zero for a count (unlike countAllowZero).
        self.config("multiplierMinionsInPresence", "number")?
            .parse()
            .ok()
            .filter(|&count| count > 0)
    }
    pub fn set_minions_in_presence(&mut self, count: Option<u32>) {
        if let Some(n) = count {
            self.set_input("multiplierMinionsInPresence", "number", n);
        } else {
            self.remove_input("multiplierMinionsInPresence");
        }
    }
    pub fn minion_rage(&self) -> u32 {
        self.config("multiplierMinionRage", "number")
            .and_then(|s| s.parse().ok())
            .unwrap_or_default()
    }
    pub fn set_minion_rage(&mut self, n: u32) {
        if n == 0 {
            self.remove_input("multiplierMinionRage");
        } else {
            self.set_input("multiplierMinionRage", "number", n);
        }
    }
    pub fn rage(&self) -> u32 {
        self.config("multiplierRage", "number")
            .and_then(|s| s.parse().ok())
            .unwrap_or_default()
    }
    pub fn set_rage(&mut self, n: u32) {
        if n == 0 {
            self.remove_input("multiplierRage");
        } else {
            self.set_input("multiplierRage", "number", n);
        }
    }
    pub fn current_mana_percent(&self) -> u32 {
        self.config("multiplierCurrentManaPercentage", "number")
            .and_then(|n| n.parse::<i32>().ok())
            .unwrap_or(100)
            .clamp(0, 100) as u32
    }
    pub fn set_current_mana_percent(&mut self, value: u32) {
        self.set_input("multiplierCurrentManaPercentage", "number", value.min(100));
    }
    pub fn current_shield_percent(&self) -> u32 {
        self.config("multiplierCurrentEnergyShield", "number")
            .and_then(|v| v.parse::<u32>().ok())
            // ConfigTab treats zero in a count field as its placeholder.
            .filter(|v| *v != 0)
            .unwrap_or(100)
            .min(150)
    }
    pub fn set_current_shield_percent(&mut self, value: u32) {
        self.set_input("multiplierCurrentEnergyShield", "number", value.min(150));
    }
    pub fn gamblesprint_speed(&self) -> u32 {
        self.config("GamblesprintMovementSpeed", "number")
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|v| *v <= 40 && *v % 10 == 0)
            .unwrap_or(20)
    }
    pub fn set_gamblesprint_speed(&mut self, value: u32) {
        if value <= 40 && value.is_multiple_of(10) {
            self.set_input("GamblesprintMovementSpeed", "number", value);
        }
    }
    pub fn guard_amount(&self) -> u32 {
        self.config("guardAmount", "number")
            .and_then(|n| n.parse().ok())
            .unwrap_or_default()
    }
    pub fn set_guard_amount(&mut self, value: u32) {
        if value == 0 {
            self.remove_input("guardAmount");
        } else {
            self.set_input("guardAmount", "number", value);
        }
    }
    pub fn reserved_nightguard(&self) -> u32 {
        self.config("reservedNightguard", "number")
            .and_then(|n| n.parse().ok())
            .unwrap_or_default()
    }
    pub fn set_reserved_nightguard(&mut self, value: u32) {
        if value == 0 {
            self.remove_input("reservedNightguard");
        } else {
            self.set_input("reservedNightguard", "number", value);
        }
    }
    // ConfigOptions applies these enemy conditions in Effective mode.
    // Keep them separate from explicit enemy settings in the saved build.
    const WHIRLWIND_BUFFS: [(&str, &str); 3] = [
        ("whirlwindBuffCold", "conditionEnemyChilled"),
        ("whirlwindBuffFire", "conditionEnemyIgnited"),
        ("whirlwindBuffLightning", "conditionEnemyShocked"),
    ];
    pub fn whirlwind_buffs(&self) -> [bool; 3] {
        Self::WHIRLWIND_BUFFS.map(|(key, _)| self.config(key, "boolean") == Some("true"))
    }
    pub fn set_whirlwind_buffs(&mut self, buffs: [bool; 3]) {
        for ((key, _), active) in Self::WHIRLWIND_BUFFS.into_iter().zip(buffs) {
            if active {
                self.set_input(key, "boolean", true);
            } else {
                self.remove_input(key);
            }
        }
    }
    pub(crate) fn whirlwind_snapshot(&self) -> Option<Self> {
        let mut updated = None;
        for ((_, condition), active) in Self::WHIRLWIND_BUFFS
            .into_iter()
            .zip(self.whirlwind_buffs())
        {
            if active && self.config(condition, "boolean") != Some("true") {
                updated
                    .get_or_insert_with(|| self.clone())
                    .set_input(condition, "boolean", true);
            }
        }
        updated
    }
    pub fn whirlwind_stages(&self) -> u32 {
        self.config("whirlwindStages", "number")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1)
            .clamp(1, 4)
    }
    pub fn set_whirlwind_stages(&mut self, n: u32) {
        if n <= 1 {
            self.remove_input("whirlwindStages");
        } else {
            self.set_input("whirlwindStages", "number", n.min(4));
        }
    }
    pub fn warcry_power(&self) -> Option<u32> {
        self.config("multiplierWarcryPower", "number")?.parse().ok()
    }
    pub fn set_warcry_power(&mut self, value: Option<u32>) {
        if let Some(value) = value {
            self.set_input("multiplierWarcryPower", "number", value);
        } else {
            self.remove_input("multiplierWarcryPower");
        }
    }
    pub fn demon_form(&self) -> bool {
        self.config("inDemonForm", "boolean") != Some("false")
    }
    pub fn set_demon_form(&mut self, enabled: bool) {
        self.set_input("inDemonForm", "boolean", enabled);
    }
    pub const SKILL_COUNTERS: [(&'static str, &'static str); 32] = [
        ("conditionChilledEffect", "Chill effect on you (%)"),
        (
            "multiplierIncisionStackCount",
            "Incision stacks on enemy (max 10)",
        ),
        ("incisionConsumedRecently", "Incisions consumed recently"),
        (
            "multiplierPoisonAppliedRecently",
            "Poisons applied recently",
        ),
        ("windDancerStacks", "Wind Dancer stages"),
        ("purpleFlameStacks", "Purple Flames collected (max 10)"),
        ("unwillingOfferingPower", "Power of culled enemy"),
        ("skillPierceCount", "Targets pierced"),
        ("skillChainCount", "Times chained"),
        ("skillForkCount", "Times forked"),
        ("demonFormStacks", "Demonflame stacks"),
        ("sigilOfPowerStages", "Sigil of Power stages"),
        (
            "SecondsSinceInevitableCrit",
            "Seconds since Inexorable Critical",
        ),
        (
            "multiplierNonInstantSpellCastRecently",
            "Non-instant spells cast recently",
        ),
        (
            "multiplierDifferentAmmoFired",
            "Distinct ammo types fired in 10 s",
        ),
        (
            "multiplierDifferentGrenadeFired",
            "Distinct grenade types fired in 10 s",
        ),
        (
            "multiplierHazardsTriggeredPast8s",
            "Hazards triggered in 8 s",
        ),
        ("multiplierWarcryUsedRecently", "Warcries used recently"),
        (
            "enemyMultiplierEnemyPresenceSeconds",
            "Seconds enemy spent in Presence",
        ),
        ("configResonanceCount", "Trinity resonance"),
        ("scavengedPlatingStacks", "Scavenged Plating stacks"),
        ("multiplierCombo", "Combo"),
        ("multiplierChannelling", "Seconds channelling"),
        ("adhesiveGrenadesStationary", "Seconds grenade stationary"),
        ("conditionStationary", "Seconds stationary"),
        ("multiplierTailwind", "Tailwind stacks"),
        ("multiplierNearbyEnemies", "Nearby enemies"),
        (
            "multiplierBuriedBladesInPresence",
            "Buried Blades in your Presence",
        ),
        ("multiplierStunnedRecently", "Times stunned recently"),
        ("stoicismSeconds", "Seconds building Stoicism"),
        ("configBossFaceBroken", "Boss faces broken"),
        ("overrideBuffElusive", "Elusive effect % (0 for average)"),
    ];
    pub fn skill_counter(&self, key: &str) -> u32 {
        if key == "conditionStationary" && self.config(key, "boolean") == Some("true") {
            return 1;
        }
        // ConfigTab treats zero as an unset count. Stunned Recently
        // supplies a placeholder of one while its condition is active.
        let count = self
            .config(key, "number")
            .and_then(|s| s.parse::<u32>().ok());
        if matches!(
            key,
            "multiplierDifferentAmmoFired" | "multiplierDifferentGrenadeFired"
        ) {
            return count.unwrap_or(1).max(1);
        }
        if matches!(
            key,
            "multiplierStunnedRecently" | "multiplierWarcryUsedRecently"
        ) {
            return count.unwrap_or(1).clamp(1, 100);
        }
        if key == "configResonanceCount" {
            return count.unwrap_or_default().min(300);
        }
        count.unwrap_or(match key {
            "SecondsSinceInevitableCrit" | "demonFormStacks" | "purpleFlameStacks" => 10,
            "sigilOfPowerStages" => 1,
            _ => 0,
        })
    }
    pub fn set_skill_counter(&mut self, key: &str, n: u32) {
        let n = if key == "configResonanceCount" {
            n.min(300)
        } else {
            n
        };
        if !Self::SKILL_COUNTERS.iter().any(|(k, _)| *k == key) {
            return;
        }
        if n == 0
            && !matches!(
                key,
                "SecondsSinceInevitableCrit"
                    | "sigilOfPowerStages"
                    | "purpleFlameStacks"
                    | "multiplierStunnedRecently"
            )
        {
            self.remove_input(key)
        } else {
            self.set_input(key, "number", n)
        }
    }
    pub fn blind_override(&self) -> Option<u32> {
        self.config("overrideBuffBlinded", "number")
            .and_then(|n| n.parse().ok())
    }
    pub fn set_blind_override(&mut self, value: Option<u32>) {
        if let Some(n) = value {
            self.set_input("overrideBuffBlinded", "number", n)
        } else {
            self.remove_input("overrideBuffBlinded")
        }
    }
    pub fn average_cooldown(&self) -> bool {
        self.config("cooldownMode", "string") == Some("AVERAGE")
    }
    pub fn set_average_cooldown(&mut self, on: bool) {
        if on {
            self.set_input("cooldownMode", "string", "AVERAGE");
        } else {
            self.remove_input("cooldownMode");
        }
    }
    pub fn wait_for_max_seals(&self) -> bool {
        self.config("waitForMaxSeals", "boolean") == Some("true")
    }
    pub fn set_wait_for_max_seals(&mut self, on: bool) {
        if on {
            self.set_input("waitForMaxSeals", "boolean", true);
        } else {
            self.remove_input("waitForMaxSeals");
        }
    }
    pub fn ruthless_max_hit(&self) -> bool {
        self.config("ruthlessSupportMode", "string") == Some("MAX")
    }
    pub fn set_ruthless_max_hit(&mut self, on: bool) {
        if on {
            self.set_input("ruthlessSupportMode", "string", "MAX");
        } else {
            self.remove_input("ruthlessSupportMode");
        }
    }
    pub fn resource_gain_mode(&self) -> &'static str {
        match self.config("resourceGainMode", "string") {
            Some("MIN") => "MIN",
            Some("MAX") => "MAX",
            _ => "AVERAGE",
        }
    }
    pub fn set_resource_gain_mode(&mut self, mode: &str) {
        match mode {
            "MAX" | "MIN" => self.set_input("resourceGainMode", "string", mode),
            "AVERAGE" => self.remove_input("resourceGainMode"),
            _ => (),
        }
    }
    pub fn armour_calculation_mode(&self) -> &'static str {
        match self.config("armourCalculationMode", "string") {
            Some("MAX") => "MAX",
            Some("AVERAGE") => "AVERAGE",
            _ => "MIN",
        }
    }
    pub fn set_armour_calculation_mode(&mut self, mode: &str) {
        match mode {
            "MAX" | "AVERAGE" => self.set_input("armourCalculationMode", "string", mode),
            "MIN" => self.remove_input("armourCalculationMode"),
            _ => (),
        }
    }
    pub fn warcry_max_hit(&self) -> bool {
        self.config("warcryMode", "string") == Some("MAX")
    }
    pub fn set_warcry_max_hit(&mut self, on: bool) {
        if on {
            self.set_input("warcryMode", "string", "MAX");
        } else {
            self.remove_input("warcryMode");
        }
    }
    pub fn block_recovery_enabled(&self) -> bool {
        self.config("DisableEHPGainOnBlock", "boolean") != Some("true")
    }
    pub fn set_block_recovery_enabled(&mut self, enabled: bool) {
        if enabled {
            self.remove_input("DisableEHPGainOnBlock");
        } else {
            self.set_input("DisableEHPGainOnBlock", "boolean", true);
        }
    }
    pub fn enemy_hit_override(&self, input: EnemyHitInput) -> Option<f64> {
        self.config(input.key(), "number")?
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
    }
    pub fn enemy_hit_value(&self, input: EnemyHitInput) -> f64 {
        self.enemy_hit_override(input)
            .unwrap_or_else(|| match input {
                EnemyHitInput::TimeMs => 700.,
                EnemyHitInput::CritChance => 5.,
                EnemyHitInput::CritDamage => game().defence.crit_bonus,
                EnemyHitInput::PhysicalOverwhelm => 0.,
                EnemyHitInput::FirePen | EnemyHitInput::ColdPen | EnemyHitInput::LightningPen => {
                    match self.enemy() {
                        "Pinnacle" => 3.,
                        "Uber" => 8.,
                        _ => 0.,
                    }
                }
            })
    }
    pub fn set_enemy_hit_override(&mut self, input: EnemyHitInput, value: Option<u32>) {
        if let Some(n) = value {
            self.set_input(input.key(), "number", n);
        } else {
            self.remove_input(input.key());
        }
    }

    pub fn incoming_category(&self) -> &str {
        self.config("enemyDamageType", "string")
            .unwrap_or("Average")
    }
    pub fn set_incoming_category(&mut self, category: &str) {
        if Self::INCOMING_CATEGORIES.contains(&category) || category == "DamageOverTime" {
            self.set_input("enemyDamageType", "string", category);
        }
    }
    pub const INCOMING_CATEGORIES: [&'static str; 6] = [
        "Average",
        "Melee",
        "Projectile",
        "Spell",
        "SpellProjectile",
        "Untyped",
    ];
    pub const DAMAGE_TYPES: [&'static str; 5] = crate::calc::DAMAGE_TYPES;
    /// An omitted component follows the upstream level and boss defaults.
    /// Explicit zero removes that damage type from a mixed hit.
    pub fn incoming_damage(&self, index: usize) -> Option<u32> {
        let kind = Self::DAMAGE_TYPES.get(index)?;
        self.config(&format!("enemy{kind}Damage"), "number")?
            .parse()
            .ok()
    }
    pub fn set_incoming_damage(&mut self, index: usize, value: Option<u32>) {
        if let Some(kind) = Self::DAMAGE_TYPES.get(index) {
            let key = format!("enemy{kind}Damage");
            if let Some(n) = value {
                self.set_input(&key, "number", n);
            } else {
                self.remove_input(&key);
            }
        }
    }
    pub fn enemy_block_chance(&self) -> Option<f64> {
        let value = self
            .config("enemyBlockChance", "number")
            .unwrap_or("0")
            .parse::<f64>()
            .ok()?;
        value.is_finite().then(|| value.clamp(0., 100.))
    }
    pub fn set_enemy_block_chance(&mut self, percent: f64) {
        if percent.is_finite() {
            self.set_input("enemyBlockChance", "number", percent.clamp(0., 100.));
        }
    }
    pub fn random_element(&self) -> &str {
        self.config("physMode", "string").unwrap_or("AVERAGE")
    }
    pub fn set_random_element(&mut self, mode: &str) {
        if matches!(mode, "AVERAGE" | "FIRE" | "COLD" | "LIGHTNING") {
            self.set_input("physMode", "string", mode);
        }
    }
    pub fn enemy_distance(&self) -> u32 {
        self.distance_units() as u32
    }
    pub fn distance_units(&self) -> f64 {
        self.config("enemyDistance", "number")
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(20.)
    }
    pub fn set_enemy_distance(&mut self, units: impl Into<f64>) {
        let units = units.into();
        if units.is_finite() {
            self.set_input("enemyDistance", "number", units.max(0.));
        }
    }
    pub fn enemy(&self) -> &str {
        self.config("enemyIsBoss", "string").unwrap_or("Pinnacle")
    }
    // ConfigOptions adds 20 Power in each of the three boss presets.
    pub(crate) fn enemy_power(&self) -> f64 {
        match self.enemy() {
            "Boss" | "Pinnacle" | "Uber" => 20.,
            _ => 0.,
        }
    }
    pub fn set_enemy(&mut self, kind: &str) {
        if matches!(kind, "None" | "Boss" | "Pinnacle" | "Uber") {
            self.set_input("enemyIsBoss", "string", kind);
        }
    }
    pub fn penalty(&self) -> i32 {
        self.input("resistancePenalty")
            .and_then(|n| attr(n, "number").parse().ok())
            .unwrap_or(-60)
    }
    fn remove_input(&mut self, key: &str) {
        let set = self.set_mut("ConfigSet");
        set.children.retain(|n| {
            !n.as_element()
                .is_some_and(|s| s.name == "Input" && attr(s, "name") == key)
        });
    }
    fn set_input(&mut self, key: &str, kind: &str, value: impl ToString) {
        self.remove_input(key);
        let input = append(self.set_mut("ConfigSet"), "Input");
        put(input, "name", key);
        put(input, kind, value);
    }
    /// The optional count overrides the maximum while charges are enabled.
    pub fn charge_setting(&self, index: usize) -> (bool, Option<i32>) {
        let name = crate::CHARGE_NAMES[index];
        (
            self.config(&format!("use{name}Charges"), "boolean") == Some("true"),
            self.config(&format!("override{name}Charges"), "number")
                .and_then(|v| v.parse().ok()),
        )
    }
    pub fn set_charges(&mut self, index: usize, enabled: bool, count: Option<i32>) {
        let name = crate::CHARGE_NAMES[index];
        self.set_input(&format!("use{name}Charges"), "boolean", enabled);
        let key = format!("override{name}Charges");
        if let Some(count) = count {
            self.set_input(&key, "number", count.max(0));
        } else {
            self.remove_input(&key);
        }
    }
    pub fn set_quest(&mut self, q: &Quest, on: bool) {
        self.set_input(&q.key, "boolean", on)
    }
    pub fn set_penalty(&mut self, value: i32) {
        self.set_input("resistancePenalty", "number", value.clamp(-60, 0))
    }
    pub fn custom_mods(&self) -> String {
        let blocks = children(self.set("ConfigSet"), "CustomModifierBlock");
        if blocks.clone().next().is_none() {
            return self
                .config("customMods", "string")
                .unwrap_or_default()
                .into();
        }
        blocks
            .filter(|b| attr(b, "enabled") != "false")
            .map(text)
            .collect::<Vec<_>>()
            .join("\n")
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct GemInstance {
    pub global_effect: Option<(&'static str, bool)>,
    pub stages: Option<u32>,
    pub skill: String,
    pub name: String,
    pub level: u32,
    pub quality: i32,
    pub enabled: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Skill {
    /// Passive supplying the first gem, if its level follows the character.
    pub tree_node: Option<Id>,
    /// Equipment controlling this group's source gem and, for weapons, its set.
    pub item_slot: Option<String>,
    pub weapon_sets: [bool; 3],
    /// One-based active skill in a meta group, including the parent.
    pub meta_action: Option<usize>,
    pub full_dps: bool,
    pub count: u32,
    /// One-based PoB stat set of the selected firing or casting effect.
    pub part: Option<usize>,
    pub summon_count: Option<u32>,
    /// Some for spells with a choice between a projectile and damage over time.
    pub dot: Option<bool>,
    /// Some for a crossbow group with separate fire and load actions.
    pub loading: Option<bool>,
    pub enabled: bool,
    pub gems: Vec<GemInstance>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub jewel_socket: Option<Id>,
    pub id: String,
    pub raw: String,
    pub slot: Option<String>,
}

pub(crate) fn attack_part(group: &Element, g: &Element, id: &str) -> Option<usize> {
    if game().skills.action_binding(id, 1).is_none() {
        return stat_set(g, game().skills.shot(id).unwrap_or(id));
    }
    if id == "DarkEffigyPlayer" && attr(g, "enableGlobal2") != "true" {
        return Some(1);
    }
    let selected = match attr(group, "mainActiveSkill") {
        "" => 1,
        n => n.parse::<usize>().ok()?,
    };
    if let Some(action) = crate::calc::meta::actions(group)
        .into_iter()
        .find(|a| a.number == selected && std::ptr::eq(a.source, g))
    {
        return action.part;
    }
    let selected = match game()
        .skills
        .support_actions(group)
        .get(selected.saturating_sub(1))
    {
        Some(GroupAction::Native(i)) => *i,
        Some(GroupAction::Granted(_)) => 1,
        None => selected,
    };
    game()
        .skill_parts(id)
        .map(|(i, _)| i)
        .chain([1])
        .find(|&i| {
            game()
                .skills
                .action_binding(id, i)
                .is_some_and(|(action, effect, index)| {
                    action == selected && stat_set(g, effect) == Some(index)
                })
        })
}
impl Item {
    pub(crate) fn level_grant(line: &str) -> Option<(&'static Gem, usize)> {
        let (level, name) = line.strip_prefix("Grants Skill: Level ")?.split_once(' ')?;
        let data = game();
        // A cached ExtraSkill disambiguates normal and triggered versions.
        let gem = data
            .tree_grants
            .get(line)
            .map(|&index| &data.gems[index])
            .or_else(|| data.granted_gem(name))?;
        Some((gem, level.parse::<usize>().ok()?.clamp(1, 40)))
    }

    pub(crate) fn granted_skills(&mut self) -> Vec<(&'static Gem, usize)> {
        if !self.raw.contains("Grants Skill:") {
            return vec![];
        }
        self.resolve();
        let data = game();
        // Channelled and minion grants use their own effect. Triggered
        // weapons below can replace the effect with an item variant.
        if !self.raw.contains("Trigger ") {
            return self
                .raw
                .lines()
                .filter_map(|line| Self::level_grant(line.trim()))
                .filter(|(gem, _)| {
                    gem.skill == "RunicTemperingPlayer"
                        || data.minion_actions(&gem.skill).next().is_some()
                        || (data.skills.is_spell(&gem.skill)
                            && !data.has_base_reservation(&gem.skill))
                })
                .collect();
        }
        let Some((base, variant)) = self
            .raw
            .lines()
            .find_map(|line| data.item_variants.get(&line.trim().to_ascii_lowercase()))
        else {
            return vec![];
        };
        if !data.skills.is_spell(variant) {
            return vec![];
        }
        self.raw
            .lines()
            .filter_map(|line| {
                let (level, name) = line
                    .trim()
                    .strip_prefix("Grants Skill: Level ")?
                    .split_once(' ')?;
                let gem = data
                    .gems
                    .iter()
                    .find(|g| g.name == name && &g.skill == base)
                    .and_then(|_| data.gems.iter().find(|g| &g.skill == variant))
                    .or_else(|| {
                        data.gems.iter().find(|g| {
                            g.name == name
                                && data.skills.is_spell(&g.skill)
                                && !data.item_variants.values().any(|v| v.1 == g.skill)
                        })
                    })?;
                Some((gem, level.parse::<usize>().ok()?.clamp(1, 40)))
            })
            .collect()
    }
}

pub(crate) fn global_support(id: &str) -> Option<&'static str> {
    match id {
        "SupportDecayingHexPlayer" => Some("Profane Decay"),
        "SupportMorrigansInsight" => Some("Nature's Exchange"),
        _ => None,
    }
}
pub(crate) fn stat_set(g: &Element, id: &str) -> Option<usize> {
    let index = children(g, "StatSetIndex")
        .find(|n| attr(n, "grantedEffect") == id)
        .map(|n| attr(n, "index"))
        .unwrap_or_else(|| attr(g, "statSetIndex"));
    match index {
        "" | "nil" => Some(1),
        n => n.parse().ok(),
    }
}

fn item_source_slot(group: &Element) -> Option<&str> {
    attr(group, "source")
        .starts_with("Item:")
        .then(|| attr(group, "slot"))
}

pub(crate) fn group_weapon_sets(group: &Element) -> [bool; 3] {
    let first = attr(group, "set1") != "false";
    let second = attr(group, "set2") != "false";
    let third = match attr(group, "set3") {
        "" => first && second,
        value => value == "true",
    };
    [first, second, third]
}
pub(crate) fn skill_count(group: &Element, gem: &Element) -> u32 {
    attr(group, "groupCount")
        .parse()
        .or_else(|_| attr(gem, "count").parse())
        .unwrap_or(1)
}
