use super::*;
use crate::document::{attr, children};
use std::borrow::Cow;

#[derive(Deserialize)]
pub(super) struct Parry {
    pub effect: f64,
    pub range: [f64; 2],
    pub sources: Vec<String>,
}

#[derive(Deserialize)]
pub(crate) struct Skills {
    pub(super) demon: DemonForm,
    pub(crate) from_tree: Vec<String>,
    pub(super) gem_requirements: HashMap<String, Vec<u32>>,
    empty_commands: Vec<String>,
    pub(crate) stat_set_counts: HashMap<String, usize>,
    pub(super) parry: Parry,
    pub(super) support_colors: HashMap<String, usize>,
    supports_with_quality: std::collections::HashSet<String>,
    staff_lightning: [Vec<f64>; 2],
    pinnacle: [f64; 2],
    runic_tempering: f64,
    sigil: Vec<f64>,
    sigil_cap: u32,
    tempest: Vec<f64>,
    offerings: [Vec<f64>; 3],
    barrage: [f64; 4],
    projectile_buffs: [Vec<f64>; 4],
    pub(super) meta: meta::Rules,
    pub(super) minions: minions::Rules,
    pub(super) reservations: reservation::Rules,
    pub(super) unarmed: HashMap<Id, attacks::Weapon>,
    pub(super) hollow_palm: Vec<[f64; 2]>,
    pub(super) sceptres: HashMap<String, i32>,
    pub(super) offhands: HashMap<String, String>,
    pub(super) weapons: HashMap<String, Vec<items::Base<attacks::Weapon>>>,
    pub(super) attacks: HashMap<String, attacks::Attack>,
    pub(super) attack_flag: u64,
    pub(super) cast_flag: u64,
    pub(super) projectile_flag: u64,
    pub(super) spell_dot_flags: u64,
    pub(super) dot_flag: u64,
    pub(super) spell_flag: u64,
    pub(super) thorns_flag: u64,
    pub(super) chaos_debuffs: HashMap<String, String>,
    pub(super) chaos_dps: f64,
    pub(super) infernal: spells::InfernalData,
    pub(super) utility: HashMap<String, spells::Utility>,
    pub(super) spells: HashMap<String, spells::Spell>,
    cooldown_type: u32,
    pub(super) spell_type: u32,
    pub(super) movement_type: u32,
    pub(super) ammo_type: u32,
    pub(super) hazard_type: u32,
    pub(super) grenade_type: u32,
    pub(super) non_weapon_type: u32,
    pub(super) action_types: HashMap<String, Vec<u32>>,
    pub(super) arrow_gain: [f64; 2],
    pub(super) global_quality: HashMap<String, (String, f64)>,
    pub(super) display_alt_quality: HashMap<String, String>,
    pub(super) alternate_quality: HashMap<String, Vec<EffectMod>>,
    display_quality: HashMap<String, String>,
    operators: [u32; 3],
    pub(super) unavailable_hits: HashMap<String, String>,
    native_hits: HashMap<String, String>,
    supports: HashMap<String, Support>,
}
// A saved action index can name a native gem effect (including Load)
// or a support hit. Stat sets are variants of the same action.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GroupAction<'a> {
    Native(usize),
    Granted(&'a str),
}
impl<'a> GroupAction<'a> {
    pub(super) fn grant(self) -> Option<&'a str> {
        if let Self::Granted(id) = self {
            Some(id)
        } else {
            None
        }
    }
}
// One selected stat set per enabled effect, independent of which action
// the sidebar displays. Both Full DPS and trigger sources use this list.
pub(super) fn active_parts(gem: &xmltree::Element) -> impl Iterator<Item = usize> {
    let id = attr(gem, "skillId");
    game().skill_parts(id).filter_map(move |(part, _)| {
        let (action, effect, stat) = game().skills.action_binding(id, part)?;
        // On import SkillsTab defaults the second global effect to off.
        if id == "DarkEffigyPlayer" && action == 2 && attr(gem, "enableGlobal2") != "true" {
            return None;
        }
        (crate::document::stat_set(gem, effect) == Some(stat)).then_some(part)
    })
}
impl Skills {
    // Quality on an imported support is inert when neither quality table
    // defines stats. Keep support effects with real quality rules gated.
    pub(super) fn accepts_link_quality(&self, gem: &xmltree::Element) -> bool {
        let q = attr(gem, "quality");
        matches!(q, "" | "0")
            || (q.parse::<u32>().is_ok()
                && !self.supports_with_quality.contains(attr(gem, "skillId")))
    }
    pub(crate) fn is_spell(&self, id: &str) -> bool {
        self.spells.contains_key(id)
    }
    // CalcPerform caps recent ammo and grenade counts by distinct active
    // granted effects. Firing parts, duplicate groups and repeats add no types.
    pub(super) fn recent_types(&self, b: &Build, key: &str, kind: u32) -> i32 {
        let count = b.skill_counter(key);
        let mut ids = std::collections::HashSet::new();
        // Ammo bonuses require a crossbow. It grants UnloadAmmoPlayer,
        // the load action of MeleeCrossbowPlayer, even without a gem.
        if kind == self.ammo_type {
            ids.insert("MeleeCrossbowPlayer");
        }
        if ids.len() >= count as usize {
            return count as i32;
        }
        for (group, _) in b.enabled_groups() {
            let Some(gem) = self
                .source_gem(group)
                .filter(|g| attr(g, "enabled") != "false")
            else {
                continue;
            };
            let id = attr(gem, "skillId");
            // For ammo, action_types describes firing. has_ammo identifies
            // the paired load action that carries CrossbowAmmoSkill.
            if (kind == self.ammo_type && self.has_ammo(id))
                || self
                    .action_types
                    .get(id)
                    .is_some_and(|types| types.contains(&kind))
            {
                ids.insert(id);
                if ids.len() >= count as usize {
                    break;
                }
            }
        }
        ids.len() as i32
    }
    pub(crate) fn source_gem<'a>(
        &self,
        group: &'a xmltree::Element,
    ) -> Option<&'a xmltree::Element> {
        let mut active = None;
        for g in children(group, "Gem") {
            let id = attr(g, "skillId");
            if id == meta::MIRAGE
                || self.meta.triggers.contains_key(id)
                || self.meta.totems.contains_key(id)
            {
                return Some(g);
            }
            if active.is_none() && !self.supports.contains_key(id) {
                active = Some(g);
            }
        }
        active
    }

    pub(super) fn granted_actions(&self, g: &xmltree::Element, id: &str) -> Option<&[String]> {
        let key = attr(g, "skillId");
        if attr(g, "enabled") == "false"
            || crate::document::global_support(key).is_some() && attr(g, "enableGlobal2") != "true"
        {
            return None;
        }
        let link = self.supports.get(key)?;
        let effects = link.granted.as_ref()?;
        if !link.compatible(id) && key != "SupportDoedresUndoingPlayer" {
            return None;
        }
        let attack =
            self.attacks.contains_key(id) || self.spells.get(id).is_some_and(|s| s.non_weapon);
        // Only two-entry lists are alternative spell and attack variants.
        if effects.len() == 2 {
            let i = usize::from(attack);
            Some(&effects[i..=i])
        } else {
            Some(effects)
        }
    }
    // A second support may attach to a sibling with its own hit interval
    // (Lundara's Gale). Only consider independently calculated hits, so
    // trigger evaluation cannot cycle back into the requesting action.
    fn sibling_source(&self, group: &xmltree::Element, link: &Support, id: &str) -> Option<&str> {
        if link.granted.is_none() || link.compatible(id) {
            return None;
        }
        children(group, "Gem")
            .filter_map(|gem| self.granted_actions(gem, id))
            .flatten()
            .map(String::as_str)
            .find(|&effect| {
                link.compatible(effect)
                    && self
                        .spells
                        .get(effect)
                        .is_some_and(|spell| spell.independent_hits())
            })
    }
    // PoB assigns action numbers in socket order, including when supports
    // precede their source. Meta gems have their own socket bindings.
    pub(crate) fn support_actions(&self, group: &xmltree::Element) -> Vec<GroupAction<'_>> {
        let Some(active) = self.source_gem(group) else {
            return vec![];
        };
        let id = attr(active, "skillId");
        if game().is_meta(id) {
            return vec![];
        }
        let mut actions = vec![];
        for g in children(group, "Gem") {
            if std::ptr::eq(active, g) {
                actions.push(GroupAction::Native(1));
                if let Some(native) = self.native_hits.get(id) {
                    actions.push(GroupAction::Granted(native));
                }
                continue;
            }
            let source = self
                .supports
                .get(attr(g, "skillId"))
                .and_then(|link| self.sibling_source(group, link, id))
                .unwrap_or(id);
            if let Some(effects) = self.granted_actions(g, source) {
                actions.extend(
                    effects
                        .iter()
                        .map(|effect| GroupAction::Granted(effect.as_str())),
                );
            } else if attr(g, "enabled") != "false"
                && !self.supports.contains_key(attr(g, "skillId"))
            {
                return vec![];
            }
        }
        if actions.len() < 2 {
            return vec![];
        }
        let count = if self.has_ammo(id) {
            2
        } else if self.action_binding(id, 1).is_some() {
            game()
                .skill_parts(id)
                .filter_map(|(part, _)| self.action_binding(id, part).map(|t| t.0))
                .max()
                .unwrap_or(1)
        } else {
            1
        };
        if count > 1 {
            let pos = actions
                .iter()
                .position(|a| *a == GroupAction::Native(1))
                .unwrap()
                + 1;
            actions.splice(pos..pos, (2..=count).map(GroupAction::Native));
        }
        actions
    }
    pub(crate) fn selected_grant(&self, group: &xmltree::Element) -> Option<&str> {
        let action = attr(group, "mainActiveSkill").parse::<usize>().unwrap_or(1);
        self.support_actions(group)
            .get(action.saturating_sub(1))
            .copied()
            .and_then(GroupAction::grant)
            .or_else(|| {
                meta::actions(group)
                    .into_iter()
                    .find(|a| a.number == action)
                    .and_then(|a| a.effect)
            })
    }
    pub(super) fn support_grants_skill(&self, gem: &xmltree::Element) -> bool {
        let key = attr(gem, "skillId");
        self.supports.get(key).is_some_and(|s| s.granted.is_some())
            && (crate::document::global_support(key).is_none()
                || attr(gem, "enableGlobal2") == "true")
    }
    pub(crate) fn grants_effect(&self, key: &str, effect: &str) -> bool {
        self.native_hits.get(key).is_some_and(|id| id == effect)
            || self
                .supports
                .get(key)
                .and_then(|s| s.granted.as_ref())
                .is_some_and(|ids| ids.iter().any(|id| id == effect))
    }
    pub(crate) fn effect_label(&self, id: &str) -> &str {
        if let Some(label) = self.unavailable_hits.get(id) {
            label
        } else if id.starts_with("TriggeredLivingLightningAttack") {
            "Living Lightning (Attack)"
        } else if id.starts_with("TriggeredLivingLightningSpell") {
            "Living Lightning (Spell)"
        } else if id == "InfernalCryCorpseExplosionPlayer" {
            "Combust (Infernal Cry)"
        } else if id == "TriggeredInfernalEmpowermentExplosionPlayer" {
            "Combust (Infernal Empowerment)"
        } else if let Some(a) = self.attacks.get(id) {
            &a.name
        } else {
            &self.spells[id].name
        }
    }

    pub(super) fn supports_secondary(&self, link: &str, source: &str) -> bool {
        self.supports
            .get(link)
            .is_some_and(|support| support.sibling(source))
    }

    pub(super) fn unlimited_curse(&self, link: &str, active: &str) -> bool {
        self.supports.get(link).is_some_and(|s| {
            s.compatible(active) && s.mods.iter().any(|m| m.stat == "CursesIgnoreCurseLimit")
        })
    }
    pub(super) fn link_levels(&self, group: &xmltree::Element, id: &str) -> isize {
        self.link_properties(group, id).0
    }
    pub(super) fn link_properties(&self, group: &xmltree::Element, id: &str) -> (isize, i32) {
        let links = children(group, "Gem")
            .filter(|g| attr(g, "enabled") != "false")
            .filter_map(|g| self.supports.get(attr(g, "skillId")))
            .filter(|s| s.compatible(id) || s.sibling(id));
        let count = links.clone().count();
        links.fold((0, 0), |(level, quality), s| {
            (level + s.bonus(count), quality + s.quality_bonus)
        })
    }
    pub(super) fn conditional_level(&self, id: &str) -> bool {
        self.supports
            .get(id)
            .is_some_and(|s| s.required_links.is_some())
    }
    pub(super) fn conditional_bonus(&self, id: &str, count: usize) -> i64 {
        self.supports
            .get(id)
            .filter(|s| s.required_links.is_some())
            .map_or(0, |s| s.bonus(count) as i64)
    }
    pub(super) fn blind_effect(&self, group: &xmltree::Element) -> Option<f64> {
        let gem = self.source_gem(group)?;
        if attr(gem, "enabled") == "false" {
            return None;
        }
        let id = attr(gem, "skillId");
        children(group, "Gem")
            .filter(|link| attr(link, "enabled") != "false")
            .filter_map(|link| self.supports.get(attr(link, "skillId")))
            .filter(|link| link.compatible(id))
            .flat_map(|link| &link.mods)
            .filter(|m| m.stat == "LinkedBlindEffect")
            .map(|m| m.value)
            .reduce(f64::max)
    }
    pub(super) fn exposure_link(&self, link: &str, id: &str) -> Option<(bool, f64)> {
        let support = self.supports.get(link).filter(|s| s.compatible(id))?;
        let mut source = false;
        let mut effect = 0.;
        for m in &support.mods {
            match m.stat.as_str() {
                "ExposureDuration" => source = true,
                "ExposureEffect" => effect = m.value,
                _ => (),
            }
        }
        Some((source, effect))
    }
    pub(super) fn grants_rage(&self, link: &str, id: &str) -> bool {
        self.supports
            .get(link)
            .is_some_and(|s| s.mods.iter().any(|m| m.stat == "CanGainRage") && s.compatible(id))
            || self
                .reservations
                .minion_link(link, id)
                .is_some_and(|s| s.grants_rage)
    }
}
#[derive(Deserialize)]
struct Support {
    granted: Option<Vec<String>>,
    required: Vec<u32>,
    excluded: Vec<u32>,
    grants: Vec<u32>,
    grants_remnants: bool,
    link_only: bool,
    color: u8,
    eligible: Vec<String>,
    stored: Option<u32>,
    modifier_types: Vec<u32>,
    cooldown: Option<f64>,
    unmapped: Option<(String, String)>,
    level_bonus: isize,
    quality_bonus: i32,
    required_links: Option<usize>,
    sibling_sources: Vec<String>,
    family: String,
    cost: f64,
    mods: Vec<EffectMod>,
    never_crit: bool,
    prevent_ailments: bool,
}

impl Support {
    fn matches(&self, types: &[u32], operators: [u32; 3]) -> bool {
        let has = |k| types.contains(&k);
        (self.required.is_empty() || crate::skill_types::matches(&self.required, operators, has))
            && !crate::skill_types::matches(&self.excluded, operators, has)
    }
    fn sibling(&self, source: &str) -> bool {
        self.sibling_sources
            .binary_search_by(|k| k.as_str().cmp(source))
            .is_ok()
    }
    fn bonus(&self, n: usize) -> isize {
        if self.required_links.is_none_or(|threshold| threshold == n) {
            self.level_bonus
        } else {
            0
        }
    }
    fn compatible(&self, active: &str) -> bool {
        self.eligible
            .binary_search_by(|s| s.as_str().cmp(active))
            .is_ok()
    }
}

pub(super) struct Selection {
    pub(super) socket: Option<meta::Socket>,
    pub(super) totem: Option<meta::TotemSocket>,
    mirage: bool,
    pub(super) inactive_grant: bool,
    pub(super) trigger_source: Option<&'static str>,
    pub id: String,
    pub part: usize,
    pub stages: u32,
    pub loading: bool,
    pub(super) item_grant: Option<(&'static Gem, usize)>,
    gem: Option<&'static Gem>,
    corrupted: bool,
    pub(super) quality: f64,
    quality_mods: &'static [EffectMod],
    extra_quality: &'static [EffectMod],
    pub level: usize,
    support_levels: isize,
    has_links: bool,
    supports: Vec<&'static Support>,
    // Secondary effects can have different types from their parent gem.
    types: Option<Cow<'static, [u32]>>,
}

fn is_ailment_stat(key: &str) -> bool {
    key.ends_with("Buildup") || key.ends_with("Magnitude") || key == "EnemyIgniteChance"
}
impl Skills {
    // CalcActiveSkill adds types from each compatible link and retries
    // rejected ones until the group stops changing. Recheck exclusions
    // against that final set. Keep the single-link fast path for ordinary gems.
    fn linked_types(&self, action: &str, links: &[&Support], extra: &[u32]) -> Option<Vec<u32>> {
        if extra.is_empty() && !links.iter().any(|s| !s.grants.is_empty()) {
            return None;
        }
        let mut types = self.action_types.get(action)?.clone();
        types.extend_from_slice(extra);
        loop {
            let before = types.len();
            for link in links {
                if !link.grants.is_empty() && link.matches(&types, self.operators) {
                    for &t in &link.grants {
                        if !types.contains(&t) {
                            types.push(t);
                        }
                    }
                }
            }
            if before == types.len() {
                return Some(types);
            }
        }
    }
}
impl Selection {
    fn resolved_types(action: &str, linked: Option<Vec<u32>>) -> Option<Cow<'static, [u32]>> {
        linked.map(Cow::Owned).or_else(|| {
            game()
                .skills
                .action_types
                .get(action)
                .map(|types| Cow::Borrowed(types.as_slice()))
        })
    }
    pub(super) fn has_any_type(&self, required: &[u32]) -> Option<bool> {
        let types = self.types.as_ref()?;
        Some(required.iter().any(|ty| types.contains(ty)))
    }
    pub(super) fn has_type(&self, ty: u32) -> Option<bool> {
        Some(self.types.as_ref()?.contains(&ty))
    }

    pub fn default_attack(id: &str) -> Self {
        Self {
            socket: None,
            totem: None,
            mirage: false,
            inactive_grant: false,
            trigger_source: None,
            id: id.into(),
            part: 1,
            stages: 1,
            loading: false,
            item_grant: None,
            gem: None,
            corrupted: false,
            quality: 0.,
            quality_mods: &[],
            extra_quality: &[],
            level: 1,
            support_levels: 0,
            has_links: false,
            supports: vec![],
            types: Self::resolved_types(id, None),
        }
    }
    pub fn read(b: &Build, index: usize) -> Option<Self> {
        let group = b.socket_groups().nth(index)?;
        let effect = game().skills.selected_grant(group);
        Self::read_effect(b, index, effect)
    }
    pub(super) fn read_effect(b: &Build, index: usize, effect: Option<&str>) -> Option<Self> {
        let group = b.socket_groups().nth(index)?;
        let (mut gems, loading) = b.group_gems(index)?;
        let parent = *gems.first()?;
        let totem = meta::read_proxy(group, index, &mut gems)?;
        let mirage =
            attr(parent, "skillId") == meta::MIRAGE && !std::ptr::eq(parent, *gems.first()?);
        let socket = if game().is_energy_trigger(attr(gems.first()?, "skillId")) {
            meta::Socket::read(b, index, &mut gems)?
        } else {
            None
        };
        let (&active, supports) = gems.split_first()?;
        let id = attr(active, "skillId");
        let id = if index == b.main_skill() {
            reservation::displayed_action(b, id)
        } else {
            id
        };
        let skills = &game().skills;
        // A hidden granted skill cannot be its own source, including in a
        // malformed import that uses the action ID in place of an active gem.
        if attr(active, "enabled") == "false"
            || skills
                .attacks
                .get(id)
                .is_some_and(|a| a.support_trigger.is_some())
            || skills
                .spells
                .get(id)
                .is_some_and(|s| s.support_trigger.is_some())
        {
            return None;
        }
        if game().has_command_fallback(id) {
            return Some(Self::default_attack(id));
        }
        let base_level = |gem: &xmltree::Element| {
            let corruption = match attr(gem, "corruptLevel") {
                "" => 0,
                n => n.parse::<i32>().ok()?,
            };
            let base = attr(gem, "level").parse::<i32>().ok()?.max(1);
            Some(base.checked_add(corruption)?.max(1) as usize)
        };
        let gem_data = |g: &xmltree::Element| {
            game()
                .gem_index
                .get(attr(g, "gemId"))
                .map(|&i| &game().gems[i])
                .filter(|gem| gem.skill == attr(g, "skillId"))
        };
        let sockets = supports
            .iter()
            .copied()
            .filter(|g| attr(g, "enabled") != "false")
            // Socketed curses are separate active gems, not support links.
            .filter(|g| id != "BlasphemyPlayer" || !game().has_curse(attr(g, "skillId")))
            // Banner supports modify the persistent effect separately from placement.
            .filter(|g| {
                !skills
                    .reservations
                    .banner_link(attr(active, "skillId"), attr(g, "skillId"))
            });
        let mut enabled = sockets
            .clone()
            .map(|gem| {
                if !skills.accepts_link_quality(gem) {
                    return None;
                }
                skills.supports.get(attr(gem, "skillId"))
            })
            .collect::<Option<Vec<_>>>()?;
        // Hidden meta supports change eligibility before a granted action
        // inherits its source level, including Mana Flare on a triggered spell.
        let implicit_types: &[u32] = if mirage {
            &skills.meta.mirage.grants
        } else if let Some(socket) = &socket {
            socket.grants()
        } else {
            totem.as_ref().map_or(&[], meta::TotemSocket::grants)
        };
        if let Some(effect) = effect {
            let mut selected = Self::default_attack(effect);
            let mut source = active;
            selected.has_links = true;
            let types = skills.linked_types(id, &enabled, implicit_types);
            for (gem, link) in sockets.zip(enabled) {
                let grants = skills.grants_effect(attr(gem, "skillId"), effect);
                if grants {
                    selected.part = crate::document::stat_set(gem, effect)?;
                    // The granted active effect receives global skill quality
                    // even though the granting support has no quality tag.
                    let base = attr(gem, "quality").parse::<u32>().unwrap_or_default();
                    selected.quality = f64::from(base.saturating_add_signed(b.skill_quality_bonus));
                }
                if grants
                    && !types.as_ref().map_or_else(
                        || link.compatible(id),
                        |t| link.matches(t, skills.operators),
                    )
                {
                    // An excluded support can still grant an action. It then
                    // has its own gem level, e.g. Buried Blade after the
                    // source gains CreatesBuriedBlades.
                    source = gem;
                    selected.inactive_grant = effect == "ChaosFrogExplosionPlayer";
                    selected.trigger_source = skills.sibling_source(group, link, id);
                }
                if link.compatible(effect) {
                    selected.supports.push(link);
                }
            }
            // The support inherits the source's final level. Its own tags
            // must never apply mastery or global level bonuses a second time.
            let source_id = attr(source, "skillId");
            selected.level =
                if let Some(attack) = skills.attacks.get(source_id).filter(|a| a.granted) {
                    attack.granted_level(b, source_id)?
                } else {
                    base_level(source)?
                };
            selected.support_levels = skills.link_levels(group, attr(source, "skillId"));
            selected.types =
                Self::resolved_types(effect, skills.linked_types(effect, &selected.supports, &[]));
            selected.gem = gem_data(source);
            selected.corrupted = attr(source, "corrupted") == "true";
            return Some(selected);
        }
        let attack = skills.attacks.contains_key(id);
        let part = if skills.action_binding(id, 1).is_some() {
            crate::document::attack_part(group, active, id)?
        } else if let Some(shot) = skills.shot(id) {
            if crate::document::stat_set(active, id)? != 1 && shot != id {
                return None;
            }
            if loading {
                1
            } else {
                crate::document::stat_set(active, shot)?
            }
        } else {
            crate::document::stat_set(active, id)?
        };
        let utility_action = skills
            .action_binding(id, part)
            .is_some_and(|(_, effect, _)| skills.utility.contains_key(effect));
        let linked_utility = utility_action
            || skills
                .utility
                .get(id)
                .is_some_and(|skill| skill.link.is_some());
        let ammo = skills.attacks.get(id).and_then(|a| a.ammo.as_ref());
        if (loading && ammo.is_none()) || !matches!(attr(active, "skillPart"), "" | "1") {
            return None;
        }
        let linked_quality: i32 = enabled.iter().map(|s| s.quality_bonus).sum();
        let quality = f64::from(b.gem_quality(active).saturating_add_signed(linked_quality));
        let quality_mods = if let Some(link) = skills
            .utility
            .get(id)
            .and_then(|u| u.link.as_ref())
            .filter(|link| (part == 1 || link.id == "RainOfBladesPlayer") && quality > 0.)
        {
            link.quality.as_deref()?
        } else if quality == 0.
            || skills.utility.contains_key(id)
            || utility_action
            || skills.display_quality.contains_key(id)
        {
            &[][..]
        } else if attack {
            skills.attack(id, part)?.quality.as_deref()?
        } else {
            skills.spells.get(id)?.quality.as_deref()?
        };
        let level = base_level(active)?;
        let action = skills
            .action_binding(id, part)
            .map_or(id, |(_, key, _)| key);
        let types = skills.linked_types(action, &enabled, implicit_types);
        // A hidden meta support affects the active skill's effect list
        // but not the source gem's visible support count.
        let mut siblings = Vec::new();
        for index in (0..enabled.len()).rev() {
            let support = enabled[index];
            let applies = types.as_ref().map_or_else(
                || support.compatible(action),
                |t| support.matches(t, skills.operators),
            );
            if !applies {
                if support.sibling(id) {
                    siblings.push(support);
                    enabled.remove(index);
                    continue;
                }
                // A known skill with an incompatible link still has a hit.
                // Unknown skill types cannot establish incompatibility.
                // A socket can support the placement, the linked hit or
                // both. Check each against its own final skill types.
                if totem.is_some()
                    || skills.meta.totems.contains_key(action)
                    || skills.action_types.contains_key(action)
                    || support
                        .granted
                        .as_ref()
                        .is_some_and(|g| g.iter().any(|e| e == "ChaosFrogExplosionPlayer"))
                    || skills.sibling_source(group, support, action).is_some()
                    || support.compatible(action)
                    || game().skill_parts(id).any(|(part, _)| {
                        skills
                            .action_binding(id, part)
                            .is_some_and(|(_, other, _)| support.compatible(other))
                    })
                {
                    enabled.remove(index);
                    continue;
                }
                return None;
            }
            if enabled[index + 1..]
                .iter()
                .any(|s| s.family == support.family)
            {
                return None;
            }
        }
        let types = Self::resolved_types(action, types);
        let (action, part) =
            if linked_utility || skills.spells.get(id).is_some_and(|s| s.sibling.is_some()) {
                let (_, key, index) = skills.action_binding(id, part)?;
                (key, index)
            } else {
                (id, part)
            };
        Some(Self {
            socket,
            totem,
            mirage,
            inactive_grant: false,
            trigger_source: None,
            id: action.into(),
            part,
            stages: match attr(active, "skillStageCount") {
                "" => 1,
                s => s.parse::<u32>().ok()?.max(1),
            },
            loading,
            item_grant: if attr(group, "source").starts_with("Item:")
                && skills.spells.contains_key(id)
            {
                b.items()
                    .into_iter()
                    .find(|item| item.slot.as_deref() == Some(attr(group, "slot")))
                    .and_then(|mut item| {
                        item.granted_skills()
                            .into_iter()
                            .find(|(g, _)| g.skill == id)
                    })
            } else {
                None
            },
            gem: gem_data(active),
            corrupted: attr(active, "corrupted") == "true",
            quality,
            quality_mods,
            // Earthquake maps its ailment bonus on Impact only.
            extra_quality: if b.plan.contains(14429)
                && !loading
                && (id != "EarthquakePlayer" || part == 1)
            {
                skills.alternate_quality.get(id).map_or(&[], Vec::as_slice)
            } else {
                &[]
            },
            level,
            has_links: !supports.is_empty(),
            support_levels: enabled
                .iter()
                .chain(&siblings)
                .map(|s| s.bonus(enabled.len() + siblings.len()))
                .sum(),
            supports: enabled,
            types,
        })
    }
    // ModParser's global gem levels match every keyword, unlike the display
    // tag string which leaves out the skill type. Never match a partial line.
    pub fn level_bonus(&self, line: &str) -> Option<i32> {
        self.gem?.level_bonus(line, self.corrupted)
    }
}
impl Gem {
    pub(super) fn level_bonus(&self, line: &str, corrupted: bool) -> Option<i32> {
        let lower = line.to_ascii_lowercase();
        let (amount, description) = lower.split_once(" to level of all ")?;
        if !amount.starts_with(['+', '-']) {
            return None;
        }
        let mut description = description;
        for (i, suffix) in [
            " with a strength requirement",
            " with a dexterity requirement",
            " with an intelligence requirement",
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(base) = description.strip_suffix(suffix) {
                if self.requirements[i] <= 1 {
                    return None;
                }
                description = base;
                break;
            }
        }
        let tags = description
            .strip_suffix("skills")
            .or_else(|| description.strip_suffix("skill gems"))?
            .trim_end();
        let has = |name: &str| self.keywords.iter().any(|k| k == name);
        let matches = tags.eq_ignore_ascii_case(&self.name)
            || tags.split_whitespace().all(|tag| match tag {
                "corrupted" => corrupted,
                "elemental" => has("cold") || has("fire") || has("lightning"),
                "aoe" => has("area"),
                _ => has(tag),
            });
        matches.then(|| amount.parse().ok()).flatten()
    }
}

impl Selection {
    // CalcActiveSkill finds the totem base before merging SupportedGemProperty.
    pub fn creature_level(&self, mods: &Mods) -> usize {
        self.level
            .saturating_add_signed(mods.get("GemLevel").flat as isize)
            .clamp(1, 40)
    }
    pub fn effective_level(&self, mods: &Mods, maximum: usize) -> usize {
        self.level
            .saturating_add_signed(mods.get("GemLevel").flat as isize + self.support_levels)
            .clamp(1, maximum)
    }
    // Quality and a level or constant stat can contribute to the same
    // percentage. CalcTools adds them before applying other MORE modifiers.
    pub fn apply_ailments(
        &self,
        mods: &mut Mods,
        level: &'static [EffectMod],
        constants: &'static [EffectMod],
    ) {
        let base = level.iter().chain(constants);
        for m in base.clone() {
            // Wet is a GlobalEffect buff, excluded for totems by CalcPerform.
            if self.totem.is_some()
                && self.id == "ThunderstormPlayer"
                && m.stat == "EnemyShockChance"
            {
                continue;
            }
            let bonus = if is_ailment_stat(&m.stat) {
                self.quality_value(&m.stat)
            } else {
                0.
            };
            mods.add_scaled(m, m.value + bonus);
        }
        for m in self.quality_mods.iter().chain(self.extra_quality) {
            if is_ailment_stat(&m.stat) && !base.clone().any(|l| l.stat == m.stat) {
                mods.add_scaled(m, (m.value * self.quality).trunc());
            }
        }
    }
    pub fn quality_value(&self, key: &str) -> f64 {
        self.quality_mods
            .iter()
            .chain(self.extra_quality)
            .filter(|m| m.stat == key)
            .map(|m| (m.value * self.quality).trunc())
            .sum()
    }
    // Commiserate checks the player, separately for each ailment. Apply
    // the local bonus before the configured enemy magnitudes are resolved.
    pub fn commiserate(&self, b: &Build, mods: &mut Mods) {
        let Some(effect) = self
            .supports
            .iter()
            .flat_map(|s| &s.mods)
            .find(|m| m.stat == "Commiserate")
        else {
            return;
        };
        for (condition, key) in [
            ("Bleeding", "BleedMagnitude"),
            ("Ignited", "IgniteMagnitude"),
            ("Poisoned", "PoisonMagnitude"),
            ("Shocked", "EnemyShockMagnitude"),
            ("Chilled", "EnemyChillMagnitude"),
            ("Frozen", "EnemyFreezeBuildup"),
        ] {
            if b.condition(condition) {
                mods.0.entry(key).or_default().more *= 1. + effect.value / 100.;
            }
        }
    }
    // Enemy debuffs are resolved before hit supports are applied. Only
    // project the relevant effects here so the hit still gets one copy.
    pub fn support_magnitude(&self, effects: &mut Mods) {
        for m in self.supports.iter().flat_map(|s| &s.mods) {
            if matches!(
                m.stat.as_str(),
                "EnemyShockMagnitude" | "EnemyChillMagnitude"
            ) {
                effects.add(m, 1.);
            }
        }
    }
    pub(super) fn grants_remnants(&self) -> bool {
        self.supports.iter().any(|s| s.grants_remnants)
    }
    pub(super) fn has_support_family(&self, family: &str) -> bool {
        self.supports.iter().any(|s| s.family == family)
    }
    pub fn support_cooldown(&self) -> Option<f64> {
        self.supports.iter().find_map(|s| s.cooldown)
    }
    // CalcActiveSkill applies the active gem last, overriding the stored
    // uses from a support only if the gem specifies its own value.
    pub fn stored_uses(&self, base: u32) -> u32 {
        if base > 0 {
            base
        } else {
            self.supports
                .iter()
                .rev()
                .find_map(|s| s.stored)
                .unwrap_or(0)
        }
    }
    pub fn apply(&self, mods: &mut Mods, flags: u64, distance: f64) -> f64 {
        // CalcTools truncates each quality bonus before adding the level stat.
        for m in self.quality_mods.iter().chain(self.extra_quality) {
            if is_ailment_stat(&m.stat) || m.stat == "LocalMinionAttackSpeed" {
                continue;
            }
            let value = (m.value * self.quality).trunc();
            // The additional fork stat grants ForkTwice, but needs a
            // separate source of ForkOnce to enable forking.
            if m.stat == "ForkCountMax" && self.quality > 0. {
                mods.add_flat("ForkTwice", 1.);
            }
            mods.add_scaled(
                m,
                m.distance
                    .as_ref()
                    .map_or(value, |ramp| round(value * ramp.factor(distance))),
            );
        }
        // CalcOffence counts links on this action, after filtering disabled
        // and incompatible gems. Colourless supports grant no bonus.
        for (colour, source, stats) in [
            (1, "SkillDamageIncreasedPerRedSupport", &["Damage"][..]),
            (
                2,
                "SkillSpeedIncreasedPerGreenSupport",
                &["Speed", "WarcrySpeed", "TotemPlacementSpeed"][..],
            ),
            (
                3,
                "SkillCritChanceIncreasedPerBlueSupport",
                &["CritChance"][..],
            ),
        ] {
            let bonus = mods.get(source).flat;
            if bonus != 0. {
                let count = self.supports.iter().filter(|s| s.color == colour).count();
                for stat in stats {
                    mods.0.entry(stat).or_default().inc += bonus * count as f64;
                }
            }
        }
        if self.mirage {
            mods.0.entry("Damage").or_default().more *=
                1. + game().skills.meta.mirage.damage / 100.;
            mods.add_flat("CannotConsumeCharges", 1.);
        }
        if let Some(t) = &self.totem {
            t.apply(mods);
        }
        // Styrn's Mountain requires ActiveBlock on the source and
        // excludes that same skill type from receiving the buff.
        if let Some(effect) = mods.0.get("NonBlockingDamage").map(|m| m.flat)
            && !game().skills.supports["SupportStyrnsMountain"].compatible(&self.id)
        {
            mods.0.entry("Damage").or_default().more *= 1. + effect / 100.;
        }
        let mut cost_mult = 1.;
        for support in &self.supports {
            cost_mult *= 1. + support.cost / 100.;
            // CalcActiveSkill adds the support's cooldown as a flat modifier.
            // Temporalis only reduces a skill's innate cooldown.
            if let Some(added) = support.cooldown {
                mods.add_flat("CooldownRecovery", added);
            }
            // A support may link to more skills than receive its modifiers.
            if !support.modifier_types.is_empty()
                && !support
                    .modifier_types
                    .iter()
                    .any(|&ty| self.has_type(ty) == Some(true))
            {
                continue;
            }
            for m in &support.mods {
                if flags & m.flags == m.flags {
                    if let Some(ramp) = &m.distance {
                        // ModList rounds the resulting MORE multiplier to two decimals.
                        mods.add_scaled(m, round(m.value * ramp.factor(distance)));
                    } else {
                        mods.add(m, 1.);
                    }
                }
            }
        }
        cost_mult
    }
    pub fn apply_main(
        &self,
        mods: &mut Mods,
        flags: u64,
        distance: f64,
        stored: u32,
        stats: &mut Stats,
    ) -> f64 {
        let cost = self.apply(mods, flags, distance);
        if mods.get("CooldownChanceNotConsume").flat > 0. {
            if self.has_type(game().skills.cooldown_type) == Some(true) {
                stats.cooldown_preservation = mods.get("CooldownChanceNotConsume").flat;
            } else {
                mods.0.remove("CooldownChanceNotConsume");
            }
        }
        // Reservation quality (Combat Frenzy) was applied before linked supports.
        stats.additional_charge_chance += mods.get("AdditionalChargeChance").flat;
        stats.flasks.apply_supports(mods);
        stats.stored_uses =
            (stored > 0).then(|| f64::from(stored) + mods.get("AdditionalCooldownUses").flat);
        cost
    }
    pub fn report_main(&self, stats: &mut Stats) {
        // The automatic unarmed fallback has no gem instance in CalcPerform.
        if self.gem.is_some() || self.id != "MeleeUnarmedPlayer" {
            stats.gem_quality = Some(self.quality);
        }
        let implicit = self.mirage || self.socket.is_some() || self.totem.is_some();
        if self.has_links || implicit {
            stats.linked_supports = Some(self.supports.len() + usize::from(implicit));
        }
        self.report_omissions(stats);
    }
    pub fn report_omissions(&self, stats: &mut Stats) {
        if self.quality > 0.
            && let Some(name) = game()
                .skills
                .display_quality
                .get(self.gem.map_or(self.id.as_str(), |g| g.skill.as_str()))
        {
            stats.omitted.push((
                name.clone(),
                "The pinned PoB data has no calculation for this gem’s standard quality effect."
                    .into(),
            ));
        }
        stats
            .omitted
            .extend(self.supports.iter().filter_map(|s| s.unmapped.clone()));
    }
    pub fn prevent_ailments(&self) -> bool {
        self.supports.iter().any(|s| s.prevent_ailments)
    }
    pub fn never_crit(&self) -> bool {
        self.supports.iter().any(|s| s.never_crit)
    }
}

#[derive(Deserialize)]
pub(super) struct Durations {
    pub timers: Vec<Duration>,
    pauses_cooldown: bool,
}
#[derive(Debug, PartialEq)]
pub struct DurationModifiers {
    pub primary: f64,
    pub totem: f64,
    pub pauses_cooldown: bool,
}

impl Durations {
    pub(super) fn modifiers(&self, mods: &Mods) -> DurationModifiers {
        DurationModifiers {
            primary: mods
                .combined(&["Duration", "PrimaryDuration", "DamagingAilmentDuration"])
                .factor()
                .max(0.),
            totem: mods.get("TotemDuration").factor().max(0.),
            pauses_cooldown: self.pauses_cooldown,
        }
    }
}

impl Stats {
    pub(super) fn calculate_timing(&mut self, b: &Build) {
        let cooldown = self
            .attack
            .as_ref()
            .and_then(|a| a.cooldown)
            .or_else(|| self.spell.as_ref().and_then(|s| s.cooldown))
            .or_else(|| self.utility.as_ref().and_then(|u| u.cooldown))
            .or_else(|| self.minion.as_ref().and_then(|m| m.summon_cooldown))
            .or_else(|| self.totem.as_ref().and_then(|t| t.placement_cooldown));
        self.effective_cooldown = cooldown.map(|cd| {
            if b.average_cooldown() {
                cd * (1. - self.cooldown_preservation)
            } else {
                cd
            }
        });
        let Some(modifiers) = &self.duration_modifiers else {
            return;
        };
        let Some(cd) = cooldown.filter(|&t| t > 0.) else {
            return;
        };
        let mut timers = self.skill_durations;
        timers[0] = self
            .warcry_duration
            .or_else(|| self.utility.as_ref().and_then(|u| u.duration))
            .or_else(|| self.spell.as_ref()?.dot.as_ref()?.duration)
            .or(timers[0]);
        self.skill_uptime = timers.map(|t| {
            t.filter(|&t| t > 0.).map(|seconds| {
                let cycle = if modifiers.pauses_cooldown {
                    cd + seconds
                } else {
                    cd
                };
                100. * (seconds / cycle).min(1.)
            })
        });
    }
}

#[derive(Deserialize)]
pub(super) struct Duration {
    index: usize,
    ms: f64,
    levels: Vec<f64>,
    quality: f64,
}
pub(super) fn durations(
    durations: &Durations,
    mods: &Mods,
    level: usize,
    quality: f64,
) -> [Option<f64>; 3] {
    let mut result = [None; 3];
    for timer in &durations.timers {
        let key = ["PrimaryDuration", "SecondaryDuration", "TertiaryDuration"][timer.index];
        let m = mods.combined(&["Duration", key, "DamagingAilmentDuration"]);
        let ms = timer.ms
            + timer.levels.get(level - 1).copied().unwrap_or_default()
            + (timer.quality * quality).trunc()
            + if timer.index == 0 {
                mods.get("QualityDurationMs").flat
            } else {
                0.
            };
        let base = ms / 1000. + mods.get("Duration").flat + mods.get(key).flat;
        if base > 0. {
            result[timer.index] = Some((base * m.factor().max(0.) * TICK_RATE).ceil() / TICK_RATE);
        }
    }
    result
}

#[derive(Deserialize)]
pub(super) struct Detonation {
    seconds: f64,
}
impl Detonation {
    pub(super) fn time(&self, mods: &Mods) -> f64 {
        self.seconds * mods.get("DetonationTime").factor()
    }
}
#[derive(Deserialize)]
pub(super) struct Movement {
    penalty: f64,
    blocking: bool,
}

impl Movement {
    // CalcOffence reports minimum movement during the action. Acceleration,
    // action speed and cooldowns don't enter this multiplier.
    pub(super) fn retained(&self, mods: &Mods) -> f64 {
        let penalty = if self.blocking {
            mods.combined(&["MovementSpeedPenalty", "BlockingMovementPenalty"])
        } else {
            mods.get("MovementSpeedPenalty")
        };
        1. - self.penalty * penalty.factor().max(0.)
    }
}

#[derive(Deserialize)]
pub(super) struct DemonForm {
    speed: Vec<f64>,
    degen: Vec<f64>,
    quality: f64,
    damage: f64,
}
impl DemonForm {
    pub(super) fn apply(&self, b: &Build, out: &Stats, mods: &mut Mods, cast: bool) {
        if out.life < 2 || !b.demon_form() {
            return;
        }
        // Like auras, Demon Form remains active across weapon swaps.
        for (group, _) in b.enabled_groups() {
            let Some(gem) = group.get_child("Gem").filter(|g| {
                attr(g, "skillId") == "DemonFormPlayer"
                    && attr(g, "enabled") != "false"
                    && attr(g, "enableGlobal1") != "false"
            }) else {
                continue;
            };
            let i = reservation::gem_level(gem, out).clamp(1, self.speed.len() as i64) as usize - 1;
            let stacks = f64::from(b.skill_counter("demonFormStacks"))
                .min(10. + mods.get("Multiplier:DemonFlameMaximum").flat);
            mods.add_flat("LifeDegen", self.degen[i] * stacks / 60.);
            if cast {
                let q = f64::from(b.gem_quality(gem));
                mods.0.entry("Speed").or_default().inc +=
                    self.speed[i] + (q * self.quality).trunc();
                mods.0.entry("Damage").or_default().more *= 1. + self.damage * stacks / 100.;
            }
            break;
        }
    }
}
// The bonus is global. Innervate's shock chance penalty stays local to
// the supported skill, and duplicate buffs only grant their strongest value.
pub(super) fn linked_buffs(
    b: &Build,
    stats: &mut Stats,
    mods: &mut Mods,
    can_attack: impl Fn(&str) -> bool,
    grants: &[reservation::Grant],
    summon: Option<&mut minions::Summon>,
    spell: bool,
) {
    let frozen = b.condition("FrozenEnemyRecently");
    let kill = b.condition("KilledShockedLast3Seconds");
    let wall = b.condition("FlameWallAddedDamage");
    let mut wall_level = 0;
    let rules = &game().skills;
    let mut staff = [0_f64; 2];
    let mut pinnacle: f64 = 0.;
    let mut sigil: f64 = 0.;
    let mut tempering = false;
    let mut tempest: f64 = 0.;
    let mut offerings = [0_f64; 3];
    let power = f64::from(b.skill_counter("unwillingOfferingPower").min(20));
    let effect = mods.get("OfferingEffectPerPower").flat * power;
    for grant in grants.iter().filter(|g| g.aura.is_none() && !g.disabled(b)) {
        match grant.gem.skill.as_str() {
            // Malice enables the configuration control. The configured
            // number of stacks is independent of the source.
            "MalicePlayer" => stats.applies_critical_weakness = true,
            "PinnacleOfPowerPlayer" => {
                pinnacle =
                    rules.pinnacle[0] * (1. + mods.get("ConsumedPowerChargeEffect").flat / 100.)
            }
            "RunicTemperingPlayer" => tempering = true,
            "SigilOfPowerPlayer" => sigil = sigil.max(rules.sigil[grant.level(b, stats)]),
            _ => (),
        }
    }
    let mut cold: f64 = 0.;
    let mut lightning: f64 = 0.;
    let mut fire: f64 = 0.;
    let mut incision = false;
    let mut break_crushed = false;
    for group in b.active_groups() {
        let Some(main) = game()
            .skills
            .source_gem(group)
            .filter(|g| attr(g, "enabled") != "false")
        else {
            continue;
        };
        let gems = children(group, "Gem").filter(|g| !std::ptr::eq(*g, main));
        let id = attr(main, "skillId");
        match id {
            "MalicePlayer" => stats.applies_critical_weakness = true,
            "RunicTemperingPlayer" => tempering = true,
            "BoneOfferingPlayer" => stats.omitted.push((
                "Bone Offering".into(),
                "Shield damage reduction is unavailable.".into(),
            )),
            "EmergencyReloadPlayer" => stats.omitted.push((
                "Emergency Reload".into(),
                "Clip refill and empowered damage are absent from the reference calculation".into(),
            )),
            "IceTippedArrowsPlayer" => stats.omitted.push((
                "Ice-Tipped Arrows".into(),
                "Empowered conversion is absent from the reference calculation".into(),
            )),
            _ => (),
        }
        // Armour break availability is a player buff. The amount per
        // hit stays on the attack supplying it.
        let breaks_armour = rules.spells.get(id).is_some_and(|s| s.breaks_armour())
            || rules.attacks.get(id).is_some_and(|attack| {
                attack.breaks_armour(reservation::gem_level(main, stats))
                    || b.plan.contains(14429)
                        && rules.alternate_quality.get(id).is_some_and(|effects| {
                            effects.iter().any(|m| {
                                m.stat == "QualityCanArmourBreak"
                                    && (m.value * f64::from(b.gem_quality(main))).trunc() > 0.
                            })
                        })
            });
        if !breaks_armour
            && !frozen
            && !kill
            && !gems.clone().any(|g| {
                matches!(
                    attr(g, "skillId"),
                    "SupportChaoticFreezePlayer"
                        | "SupportUulNetolsEmbracePlayer"
                        | "SupportBreachlordsRift"
                        | "SupportStyrnsMountain"
                        | "SupportStyrnsFerocity"
                        | "SupportCracklingBarrierPlayer"
                        | "SupportBlazingCriticalPlayer"
                        | "SupportIncisionPlayer"
                        | "SupportBleedPlayerFour"
                )
            })
            && !matches!(
                id,
                "ChargedStaffPlayer"
                    | "PinnacleOfPowerPlayer"
                    | "SigilOfPowerPlayer"
                    | "UnleashPlayer"
                    | "ManaTempestPlayer"
                    | "PainOfferingPlayer"
                    | "SoulOfferingPlayer"
                    | "FlameWallPlayer"
            )
        {
            continue;
        }
        // A compatible support on an unusable attack cannot apply a
        // debuff to an enemy hit by another skill.
        if rules.attacks.contains_key(id) && !can_attack(id) {
            continue;
        }
        stats.can_armour_break |= breaks_armour;
        let mut level = reservation::gem_level(main, stats);
        if attr(group, "source").starts_with("Item:") && id == "SigilOfPowerPlayer" {
            let Some(grant) = grants.iter().find(|g| g.gem.skill == id && !g.disabled(b)) else {
                continue;
            };
            level = grant.level(b, stats) as i64 + 1;
        }
        level = level.saturating_add(game().skills.link_levels(group, id) as i64);
        let mut consumed = 0.;
        let mut offering_bonus = effect;
        for link in gems.filter(|g| attr(g, "enabled") != "false") {
            if let Some(rule) = game()
                .skills
                .supports
                .get(attr(link, "skillId"))
                .filter(|r| r.compatible(attr(main, "skillId")))
            {
                for m in &rule.mods {
                    match m.stat.as_str() {
                        "ConsumedChargeEffect" => consumed += m.value,
                        "OfferingEffect" => offering_bonus += m.value,
                        "ChaosCanFreeze"
                            if attr(link, "skillId") == "SupportChaoticFreezePlayer" =>
                        {
                            mods.add_flat("ChaosCanFreeze", 1.)
                        }
                        "CracklingBarrier"
                            if b.condition("Channelling")
                                || b.skill_counter("multiplierChannelling") > 0 =>
                        {
                            let amount =
                                &mut mods.0.entry("LightningThornsFromMana").or_default().flat;
                            *amount = amount.max(m.value);
                        }
                        "BlazingCritical" => fire = fire.max(m.value),
                        "ArmourBreakCold" => mods.add_flat("ArmourBreakCold", 1.),
                        "ArmourBreakLightning" => mods.add_flat("ArmourBreakLightning", 1.),
                        "CanArmourBreak" => stats.can_armour_break = true,
                        "BreakCrushedArmour" => break_crushed = true,
                        "BreakFrozenOrElectrocutedArmour"
                            if b.condition("EnemyFrozen") || b.condition("EnemyElectrocuted") =>
                        {
                            stats.can_armour_break = true
                        }
                        "CanInflictIncision" => incision = true,
                        "CrushOnHit" => mods.add_flat("CrushOnHit", 1.),
                        "StyrnsMountain" if b.blocked_recently() => {
                            let amount = &mut mods.0.entry("NonBlockingDamage").or_default().flat;
                            *amount = amount.max(m.value);
                        }
                        // CalcActiveSkill copies the tags from the actual Empowered flag.
                        // A compatible link alone does not grant Culling Strike.
                        "ExtraEmpowerCull" if id == "ManaTempestPlayer" => {
                            mods.add_flat("ManaTempestCull", 1.)
                        }
                        "ExtraEmpowerCull" if id == "UnleashPlayer" && spell => {
                            mods.add_flat("CanCull", 1.)
                        }
                        "IceBite" if frozen => cold = cold.max(m.value),
                        "Innervate" if kill => lightning = lightning.max(m.value),
                        _ => (),
                    }
                }
            }
        }
        let scale = 1. + (consumed + mods.get("ConsumedPowerChargeEffect").flat) / 100.;
        let value = |v: &[f64]| v[level.clamp(1, v.len() as i64) as usize - 1];
        let offering =
            |i: usize| (value(&rules.offerings[i]) * (1. + offering_bonus / 100.)).floor();
        match id {
            "ChargedStaffPlayer" if b.charge_setting(0).0 => {
                for (bonus, values) in staff.iter_mut().zip(&rules.staff_lightning) {
                    *bonus = bonus.max(value(values) * scale);
                }
            }
            "PinnacleOfPowerPlayer" => {
                let q = f64::from(b.gem_quality(main));
                let [base, quality] = rules.pinnacle;
                pinnacle = pinnacle.max((base + (quality * q).trunc()) * scale);
            }
            "SigilOfPowerPlayer" => sigil = sigil.max(value(&rules.sigil)),
            "PainOfferingPlayer" => {
                offerings[0] = offerings[0].max(offering(0));
                offerings[1] = offerings[1].max(offering(1));
            }
            "SoulOfferingPlayer" => offerings[2] = offerings[2].max(offering(2)),
            "ManaTempestPlayer" => tempest = tempest.max(value(&rules.tempest)),
            "FlameWallPlayer" if wall => wall_level = wall_level.max(level),
            _ => (),
        }
    }
    if break_crushed && (mods.get("CrushOnHit").flat > 0. || b.condition("EnemyCrushed")) {
        stats.can_armour_break = true;
    }
    // Soul is inherently player-only. Unwilling Offering redirects Pain
    // to the player, and caps the effect bonus at 20 monster power.
    let [speed, damage, soul] = offerings;
    if spell && soul > 0. {
        mods.0.entry("Damage").or_default().inc += soul;
    }
    if speed > 0. || damage > 0. {
        if mods.get("OfferingsOnPlayer").flat > 0. {
            mods.0.entry("Speed").or_default().inc += speed;
            mods.0.entry("Damage").or_default().inc += damage;
        } else if let Some(summon) = summon {
            summon.pain_offering(speed, damage);
        }
    }
    if staff[1] > 0. {
        mods.add_flat("StaffLightningMin", staff[0]);
        mods.add_flat("StaffLightningMax", staff[1]);
    }
    if pinnacle > 0. {
        mods.add_flat("PinnacleOfPower", pinnacle);
        for key in [
            "ColdCanIgnite",
            "ColdCanShock",
            "FireCanFreeze",
            "FireCanShock",
            "LightningCanFreeze",
            "LightningCanIgnite",
        ] {
            mods.add_flat(key, 1.);
        }
    }
    if sigil > 0. {
        mods.add_flat(
            "SigilOfPower",
            sigil * f64::from(b.skill_counter("sigilOfPowerStages").min(rules.sigil_cap)),
        );
    }
    if tempest > 0. {
        mods.add_flat("ManaTempest", tempest);
    }
    if wall_level > 0 {
        let values = &game().skills.projectile_buffs;
        let i = (wall_level as usize).min(values[0].len()) - 1;
        mods.add_flat("WallFireMin", values[0][i]);
        mods.add_flat("WallFireMax", values[1][i]);
        if b.condition("FlameWallInfused") {
            mods.add_flat("WallLightningMin", values[2][i]);
            mods.add_flat("WallLightningMax", values[3][i]);
        }
    }
    if incision {
        // Incision is a debuff on the enemy. Its bleed chance is shared,
        // while consumed stacks scale only the supported skill.
        let stacks = f64::from(b.skill_counter("multiplierIncisionStackCount").min(10));
        mods.add_flat(
            "IncisionBleedChance",
            10. * stacks * mods.get("IncisionEffect").factor(),
        );
    }
    mods.add_flat("BlazingCriticalBuff", fire);
    mods.add_flat("DamageGainAsCold", cold);
    if tempering {
        mods.0.entry("DamageTaken").or_default().more *= 1. + rules.runic_tempering / 100.;
    }
    mods.add_flat("DamageGainAsLightning", lightning);
}

pub(super) fn barrage(b: &Build, out: &mut Stats, mods: &mut Mods) {
    let rules = &game().skills;
    let [base, per, penalty, quality] = rules.barrage;
    let mut bonus: f64 = 0.;
    for group in b.active_groups() {
        let Some(gem) = rules
            .source_gem(group)
            .filter(|g| attr(g, "skillId") == "BarragePlayer" && attr(g, "enabled") != "false")
        else {
            continue;
        };
        let q = f64::from(b.gem_quality(gem));
        let mut effect = mods.get("ConsumedFrenzyChargeEffect").flat;
        let gems = children(group, "Gem").filter(|g| !std::ptr::eq(*g, gem));
        for link in gems.filter(|g| attr(g, "enabled") != "false") {
            if let Some(rule) = rules
                .supports
                .get(attr(link, "skillId"))
                .filter(|r| r.compatible("BarragePlayer"))
            {
                effect += rule
                    .mods
                    .iter()
                    .filter(|m| m.stat == "ConsumedChargeEffect")
                    .map(|m| m.value)
                    .sum::<f64>();
            }
        }
        let repeats = base + per * (1. + effect / 100.) * f64::from(out.removable_charges[1]);
        // CalcOffence passes this factor to a MORE modifier as a percentage.
        let more = (1. + repeats) * (1. - (penalty + (q * quality).trunc()) / 100.);
        bonus = bonus.max(more);
    }
    if bonus > 0. {
        mods.0.entry("DPS").or_default().more *= round((1. + bonus / 100.) * 100.) / 100.;
        out.barrage_multiplier = Some(mods.dps_multiplier());
    }
}
// CalcOffence rounds the chance to a whole percent in average mode.
// Maximum mode retains only the Ruthless hits in the sustained DPS rate.
pub(super) fn ruthless(b: &Build, mods: &mut Mods) {
    let count = mods.get("RuthlessBlowMaxCount").flat;
    if count <= 0. {
        return;
    }
    let chance = if b.ruthless_max_hit() {
        mods.0.entry("DPS").or_default().more /= count;
        1.
    } else {
        round(100. / count) / 100.
    };
    let more = mods.get("RuthlessBlowStunMultiplier").flat * chance;
    mods.0.entry("EnemyHeavyStunBuildup").or_default().more *= 1. + more / 100.;
}
pub(super) fn empowered(b: &Build, mods: &Mods) -> bool {
    b.condition("Empowered")
        || [
            "SkillEmpowered",
            "AlwaysEmpowered",
            "FistOfWarCooldown",
            "AncestralCallCooldown",
            "AncestralEmpowerment",
        ]
        .iter()
        .any(|key| mods.get(key).flat > 0.)
}
pub(super) fn conditional_damage(
    b: &Build,
    stats: &Stats,
    mods: &mut Mods,
    melee: bool,
    spell: bool,
    elemental: bool,
) {
    if let Some(buff) = &stats.attrition {
        mods.0.entry("ActorDamage").or_default().more *= 1. + buff.damage / 100.;
    }
    if let Some(bonus) = mods.0.get("BleedMagnitudePerIncision") {
        let more = (bonus.flat * f64::from(b.skill_counter("incisionConsumedRecently"))).min(30.);
        mods.0.entry("BleedMagnitude").or_default().more *= 1. + more / 100.;
    }
    if mods.get("EmpoweredInvertChance").flat > 0. && empowered(b, mods) {
        mods.add_flat(
            "HitsInvertEleResChance",
            mods.get("EmpoweredInvertChance").flat,
        );
    }
    if let Some(rate) = mods.0.get("ShieldOnShockedKillPercent")
        && b.enemy_shock() > 0
    {
        let amount = (f64::from(stats.energy_shield) * rate.flat / 100.).ceil();
        mods.add_flat("EnergyShieldOnKill", amount);
    }
    if mods.0.contains_key("EmpoweredCost") && empowered(b, mods) {
        for (stat, source) in [("Cost", "EmpoweredCost"), ("Accuracy", "EmpoweredAccuracy")] {
            mods.0.entry(stat).or_default().more *= mods.get(source).more;
        }
    }
    if let Some(rate) = mods.0.get("LifeOnKillPercent") {
        let amount = (f64::from(stats.life) * (rate.flat / 100.)).ceil();
        mods.add_flat("LifeOnKill", amount);
    }
    if mods.get("LuckySurrounded").flat > 0. && stats.surrounded {
        mods.add_flat("LuckyHitsChance", 100.);
    }
    if spell {
        mods.0.entry("ActorDamage").or_default().more *= 1. + mods.get("SigilOfPower").flat / 100.;
    }
    if elemental {
        mods.0.entry("Damage").or_default().more *=
            1. + mods.get("PinnacleOfPower").flat * f64::from(stats.removable_charges[0]) / 100.;
    }
    if mods.0.contains_key("SpeedInSet1") {
        let (speed, damage) = match b.weapon_set() {
            1 => ("SpeedInSet1", "DamageInSet1"),
            2 => ("SpeedInSet2", "DamageInSet2"),
            _ => ("", ""),
        };
        let inc = mods.get(speed).flat;
        let factor = 1. + mods.get(damage).flat / 100.;
        mods.0.entry("Speed").or_default().inc += inc;
        mods.0.entry("Damage").or_default().more *= factor;
    }
    if let Some(rate) = mods.0.get("StoicismDamage")
        && !b.condition("DodgeRolledRecently")
        && !b.condition("UsedTravelSkillRecently")
        && !b.condition("CastDashRecently")
    {
        // ConfigOptions caps the total bonus at 20 even though the
        // upstream stat name still refers to 30 percent.
        let bonus = (rate.flat * f64::from(b.skill_counter("stoicismSeconds").min(20))).min(20.);
        mods.0.entry("Damage").or_default().more *= 1. + bonus / 100.;
    }
    let can_consume = mods.get("CannotConsumeCharges").flat == 0.;
    let scale =
        |key: &str| 1. + (mods.get("ConsumedChargeEffect").flat + mods.get(key).flat) / 100.;
    let frenzy_scale = scale("ConsumedFrenzyChargeEffect");
    let power_scale = scale("ConsumedPowerChargeEffect");
    // Falling Thunder's projectile has a fixed bonus and a scaled bonus
    // per charge. Spiral Volley scales both, unless consumption is blocked.
    for (count, first, per, first_scale, scale) in [
        (
            stats.removable_charges[0],
            "DamageOnPowerConsumed",
            "DamagePerPowerConsumed",
            1.,
            power_scale,
        ),
        (
            if can_consume {
                stats.removable_charges[1]
            } else {
                0
            },
            "DamageOnFrenzyConsumed",
            "DamagePerFrenzyConsumed",
            frenzy_scale + b.charge_quality(mods, CHARGE_INITIAL),
            frenzy_scale + b.charge_quality(mods, CHARGE_PER),
        ),
    ] {
        if count > 0
            && let Some(initial) = mods.0.get(first)
        {
            let once = initial.flat * first_scale;
            let total = mods.get(per).flat * f64::from(count) * scale;
            mods.0.entry("Damage").or_default().more *= (1. + once / 100.) * (1. + total / 100.);
        }
    }
    if can_consume
        && stats.removable_charges[1] > 0
        && let Some(speed) = mods.0.get("SpeedWithRemovableFrenzy")
    {
        let factor = 1. + speed.flat * frenzy_scale / 100.;
        for key in ["Speed", "WarcrySpeed", "TotemPlacementSpeed"] {
            mods.0.entry(key).or_default().more *= factor;
        }
    }
    if let Some(rate) = mods.0.get("SpeedPerRecentSpell") {
        let inc = rate.flat * f64::from(b.skill_counter("multiplierNonInstantSpellCastRecently"));
        mods.0.entry("Speed").or_default().inc += inc;
    }
    if let Some(rate) = mods.0.get("DamagePerRecentElement") {
        let n = ["RecentLightningSkill", "RecentColdSkill", "RecentFireSkill"]
            .into_iter()
            .filter(|key| b.condition(key))
            .count();
        let more = rate.flat * n as f64;
        mods.0.entry("ElementalDamage").or_default().more *= 1. + more / 100.;
    }
    if melee && mods.0.contains_key("ClashHigher") {
        let change = mods
            .get(if b.condition("EnemyHigherLifePercent") {
                "ClashHigher"
            } else {
                "ClashLower"
            })
            .flat;
        mods.0.entry("Damage").or_default().more *= 1. + change / 100.;
    }
    if mods.get("CritChancePerSecond").flat > 0. {
        let elapsed = f64::from(b.skill_counter("SecondsSinceInevitableCrit"));
        let inc = (elapsed * mods.get("CritChancePerSecond").flat)
            .min(mods.get("CritChancePerSecondCap").flat);
        let penalty = (elapsed * mods.get("CritBonusPerSecond").flat)
            .max(mods.get("CritBonusPerSecondCap").flat);
        mods.0.entry("CritChance").or_default().inc += inc;
        mods.0.entry("CritMultiplier").or_default().more *= 1. + penalty / 100.;
    }
    // Culmination limits the number of stacks. The other supports cap
    // the resulting percentage after multiplying by the number of intervals.
    if let Some(rate) = mods.0.get("DamagePerCombo") {
        let count =
            f64::from(b.skill_counter("multiplierCombo")).min(mods.get("ComboStacksMax").flat);
        let factor = 1. + rate.flat * count / 100.;
        mods.0.entry("Damage").or_default().more *= factor;
    }
    for (stat, cap, key, intervals) in [
        ("ChannelDamage", "ChannelCap", "multiplierChannelling", 1.),
        (
            "StationaryGrenadeHit",
            "StationaryGrenadeCap",
            "adhesiveGrenadesStationary",
            1.,
        ),
        ("StationaryHit", "StationaryCap", "conditionStationary", 4.),
        (
            "HitPerPoison",
            "PoisonHitCap",
            "multiplierPoisonOnEnemy",
            1.,
        ),
    ] {
        if let Some(rate) = mods.0.get(stat) {
            let bonus =
                (rate.flat * intervals * f64::from(b.skill_counter(key))).min(mods.get(cap).flat);
            mods.0.entry("Damage").or_default().more *= 1. + bonus / 100.;
        }
    }
    if stats.charges.iter().any(|n| *n > 0)
        && let Some(bonus) = mods.0.get("DamageWithCharge").map(|m| m.flat)
    {
        mods.0.entry("Damage").or_default().more *= 1. + bonus / 100.;
    }

    for (stat, condition, target, eligible) in [
        (
            "MeleePhysicalAgainstBleeding",
            "EnemyBleeding",
            "PhysicalDamage",
            melee,
        ),
        (
            "PoisonAgainstBleeding",
            "EnemyBleeding",
            "PoisonMagnitude",
            true,
        ),
        (
            "BleedAgainstPoisoned",
            "EnemyPoisoned",
            "BleedMagnitude",
            true,
        ),
        (
            "IgniteAgainstFrozen",
            "EnemyFrozen",
            "IgniteMagnitude",
            true,
        ),
        (
            "MeleeAfterProjectile",
            "HitProjectileRecently",
            "Damage",
            true,
        ),
        ("ProjectileAfterMelee", "HitMeleeRecently", "Damage", true),
        ("HitAgainstIsolated", "EnemyIsolated", "Damage", true),
        ("MomentumDamage", "Moved2m", "Damage", true),
        ("BlindCritBonus", "EnemyBlinded", "CritMultiplier", true),
        ("BlindCritChance", "EnemyBlinded", "CritChance", true),
        (
            "ConsumeBrokenArmour",
            "EnemyArmourBroken",
            "Damage",
            b.fully_broken(),
        ),
        ("FullManaSpellDamage", "FullMana", "Damage", spell),
    ] {
        if eligible
            && let Some(value) = mods.0.get(stat).map(|m| m.flat)
            && (if condition == "EnemyBlinded" {
                stats.blind_effect.is_some()
            } else {
                b.condition(condition)
            })
        {
            mods.0.entry(target).or_default().more *= 1. + value / 100.;
        }
    }
}
/// The selected player action can have offensive modifiers without
/// causing a hit. This roll never contributes to damage or recovery.
#[derive(Debug, PartialEq)]
pub struct ActionRoll {
    pub(super) fake_hit: bool,
    pub cull_percent: f64,
    pub weapon: Option<WeaponRoll>,
    pub hit_chance: f64,
    pub crit_chance: f64,
    pub crit_multiplier: f64,
    pub crit_effect: f64,
    pub repeats: f64,
    pub stun_threshold_mod: f64,
    pub stun_duration: f64,
    pub freeze_duration_mod: f64,
    pub ailment_threshold: f64,
}
impl ActionRoll {
    pub(super) fn new(
        enemy: &attacks::Enemy,
        mods: &Mods,
        roll: Critical,
        hit_chance: f64,
        repeatable: bool,
        weapon: Option<WeaponRoll>,
    ) -> Self {
        let ailments = Ailments::base(enemy.threshold, mods, roll.chance);
        Self {
            fake_hit: false,
            cull_percent: 0.,
            weapon,
            hit_chance,
            crit_chance: roll.chance,
            crit_multiplier: roll.multiplier,
            crit_effect: damage::HitBreakdown::new(roll, mods).crit_effect,
            repeats: repeats(mods, repeatable),
            stun_threshold_mod: ailments.enemy_stun_threshold_mod,
            stun_duration: ailments.enemy_stun_duration,
            freeze_duration_mod: ailments.freeze_duration_mod,
            ailment_threshold: enemy.threshold,
        }
    }
    pub(super) fn applies(m: &EffectMod) -> bool {
        match m.stat.as_str() {
            "CritChance" | "CritMultiplier" | "NoCritMultiplier" | "CritBonusOverride" => true,
            "CullPercent" => m.kind == "INC",
            "EnemyStunThreshold"
            | "EnemyStunDuration"
            | "EnemyStunDurationOnCrit"
            | "DoubleEnemyStunDurationChance"
            | "EnemyFreezeDuration"
            | "EnemyAilmentDuration"
            | "EnemyElementalAilmentDuration" => ailments::applies(m),
            _ => false,
        }
    }
}
pub(super) fn repeats(mods: &Mods, repeatable: bool) -> f64 {
    if repeatable {
        1. + mods.get("RepeatCount").flat
    } else {
        1.
    }
}
#[derive(Deserialize, Clone, Copy)]
pub(super) struct CastRules {
    pub(super) spell: bool,
    repeatable: bool,
    fake_hit: bool,
    crit_bonus: f64,
}
impl CastRules {
    pub(super) fn calculate(&self, enemy: &attacks::Enemy, mods: &Mods, base: f64) -> ActionRoll {
        // A stat set can grant its own critical damage bonus (Kelari).
        // This bonus belongs to the player cast alone.
        let mut local;
        let mods = if self.crit_bonus != 0. {
            local = mods.clone();
            local.0.entry("CritMultiplier").or_default().inc += self.crit_bonus;
            &local
        } else {
            mods
        };
        // CalcOffence skips block for fakeHit, even when the creature's
        // own spell or attack must still roll against the same enemy.
        let chance = if self.fake_hit {
            100.
        } else {
            enemy.after_block(100., false, mods)
        };
        let mut roll = ActionRoll::new(
            enemy,
            mods,
            critical(mods, base, 100., false),
            chance,
            self.repeatable,
            None,
        );
        roll.fake_hit = self.fake_hit;
        roll
    }
}
#[derive(Default, Clone, Copy)]
pub(super) struct Critical {
    pub chance: f64,
    pub multiplier: f64,
    pub before_accuracy: f64,
    pub single: Option<f64>,
    pub bifurcates: Option<f64>,
    /// MORE CritMultiplier added to the shared skill by this roll.
    pub shared_bonus_percent: f64,
}
pub(super) fn critical(mods: &Mods, base: f64, confirm: f64, never: bool) -> Critical {
    if never || mods.get("NeverCrit").flat != 0. {
        return Critical::default();
    }
    // CalcOffence caps the single roll before the accuracy confirmation.
    let cap = mods.0.get("CritChanceCap").map_or(100., |v| v.flat);
    let total = mods.get("CritChance").value(base) + mods.get("SelfCritChance").flat;
    let before_accuracy = mods.override_or(
        "CritChanceOverride",
        (round(total * 100.) / 100.).clamp(0., cap),
    );
    let guaranteed = mods.get("CritChanceOverride").flat == 100.;
    let mut chance = if guaranteed {
        100.
    } else {
        before_accuracy * confirm / 100.
    };
    let roll_twice = |p: f64| (1. - (1. - p / 100.).powi(2)) * 100.;
    if mods.get("CritChanceLucky").flat > 0. {
        chance = roll_twice(chance);
    }
    let single = chance;
    let bifurcate = mods.get("BifurcateCrit").flat > 0.;
    if bifurcate {
        chance = roll_twice(chance);
    }
    let bonus = mods.get("CritMultiplier");
    let mut rerolls = mods.get("RerollCritMultiplier").more;
    let mut bifurcate_factor = 1.;
    let mut bifurcates = None;
    let mut shared_bonus_percent = 0.;
    let no_bonus = mods.get("NoCritMultiplier").flat > 0.;
    if !guaranteed && mods.get("InevitableCriticalHits").flat > 0. && chance > 0. {
        // Only a failed stage incurs the next additive penalty. With
        // bifurcation either roll can finish a stage, and both can pay out.
        let p = chance / 100.;
        let mut expected = 0.;
        for stage in 0..100 {
            let remaining = 1. + game().inevitable_crit_penalty / 100. * f64::from(stage);
            if remaining <= 0. {
                break;
            }
            expected += remaining * (1. - p).powi(stage) * p;
        }
        if bifurcate {
            expected *= 2. * single / chance;
            // PoB displays the conditional probability as a percentage for inevitable crits.
            bifurcates = Some(single.powi(2) / chance);
        }
        shared_bonus_percent = round((expected - 1.) * 100.);
        rerolls *= 1. + shared_bonus_percent / 100.;
        chance = 100.;
    } else if bifurcate && !no_bonus {
        // Ordinary bifurcation instead reports the expected number of crits on a success.
        let factor = 1.
            + if chance > 0. {
                single.powi(2) / 100. / chance
            } else {
                0.
            };
        bifurcate_factor = factor;
        // The current hand uses the exact value. The following hand
        // reads the percentage floored to two decimals by Common.floor.
        shared_bonus_percent = ((factor - 1.) * 10_000. + 0.0001).floor() / 100.;
        bifurcates = Some(factor);
    }
    // MoreInternal rounds the product on the skill list before
    // multiplying by the parent list's critical damage modifiers.
    let mut extra = mods.override_or(
        "CritBonusOverride",
        (game().crit_bonus + bonus.flat)
            * (1. + bonus.inc / 100.)
            * bonus.more
            * (round(rerolls * 100.) / 100.),
    ) / 100.
        * bifurcate_factor;
    extra += mods.get("MarkedCrit").flat / 100.;
    let multiplier = if no_bonus {
        1.
    } else {
        1. + round(extra * 100.).max(0.) / 100.
    };
    Critical {
        chance,
        multiplier,
        before_accuracy,
        single: Some(single),
        bifurcates,
        shared_bonus_percent,
    }
}

pub(super) struct Target {
    pub(super) resistance: f64,
    pub(super) taken: f64,
    pub(super) dot_taken: f64,
}
impl Target {
    pub fn new(b: &Build, element: &str) -> Option<Self> {
        let boss = b.enemy();
        let default = match boss {
            "None" => 0.,
            "Boss" => 30.,
            "Pinnacle" | "Uber" => 50.,
            _ => return None,
        };
        let resistance = match b.config(&format!("enemy{element}Resist"), "number") {
            Some(raw) => raw.parse::<f64>().ok()?,
            None if element == "Chaos" => 0.,
            None => default,
        };
        if !(-200. ..=75.).contains(&resistance) {
            return None;
        }
        Some(Self {
            resistance,
            dot_taken: if boss == "Uber" { 0.3 } else { 1. },
            taken: if boss == "Uber" { 0.3 } else { 1. },
        })
    }
    pub fn dot_multiplier(&self) -> f64 {
        (1. - self.resistance / 100.) * self.dot_taken
    }
    pub fn multiplier(&self, mods: &Mods, element: &str) -> f64 {
        if element == "Fire" && mods.get("IgnoreFireResistance").flat > 0. {
            return self.taken;
        }
        let (pen, invert) = if element == "Chaos" {
            (mods.get("ChaosPenetration").flat, 0.)
        } else {
            (
                mods.combined(&["ElementalPenetration", &format!("{element}Penetration")])
                    .flat,
                (mods.get("HitsInvertEleResChance").flat / 100.).clamp(0., 1.),
            )
        };
        // Ignore is evaluated separately for each possible resistance
        // after inversion. Negative resistances still increase hit damage.
        let ignore = element != "Chaos" && mods.get("IgnoreNonNegativeEleRes").flat > 0.;
        let penetrate = |r: f64| {
            if r > 0. {
                if ignore { 0. } else { (r - pen).max(0.) }
            } else {
                r
            }
        };
        let resist =
            penetrate(self.resistance) * (1. - invert) + penetrate(-self.resistance) * invert;
        (1. - resist / 100.) * self.taken
    }
}

// CalcOffence first splits the supported base cost and positive flat
// additions. Each resource then applies its own cost and efficiency stages.
#[derive(Debug, Default, PartialEq)]
pub struct Costs {
    pub es: i32,
    pub es_per_second: f64,
    pub es_percent_per_second: f64,
    pub rage: i32,
    pub rage_per_second: f64,
    pub ward: i32,
    pub ward_per_second: f64,
    pub mana_percent: f64,
    pub mana_percent_per_second: f64,
    pub life_percent: f64,
    pub life_percent_per_second: f64,
    pub mana: i32,
    pub life: i32,
    pub mana_per_second: f64,
    pub life_per_second: f64,
}

pub(super) fn applies_cost(m: &EffectMod) -> bool {
    match m.stat.as_str() {
        "ManaCostAsEnergyShieldCost" | "HybridManaAndLifeCost_Life" | "BaseManaCostAsLifeCost" => {
            m.kind == "BASE"
        }
        "ESCost" | "ESCostEfficiency" | "LifeCost" | "LifeCostEfficiency" | "WardCost"
        | "WardCostEfficiency" => m.kind != "BASE",
        "Cost" | "ManaCost" | "ManaCostEfficiency" | "CostEfficiency" => m.kind != "BASE",
        _ => false,
    }
}

pub(super) fn cost_modifier(line: &str, channel: bool) -> Option<(&'static str, f64)> {
    let text = line.to_ascii_lowercase();
    let text = if let Some(t) = text.strip_prefix("non-channelling skills have ") {
        if channel {
            return None;
        }
        t
    } else {
        &text
    };
    if let Some(v) = text
        .strip_prefix("skills gain ")
        .and_then(|v| v.strip_suffix("% of damage as chaos damage per 3 life cost"))
    {
        return Some(("ChaosPerThreeLifeCost", f64::from(v.parse::<u32>().ok()?)));
    }
    if text == "skills cost life instead of mana" {
        return Some(("CostLifeInsteadOfMana", 1.));
    }
    if let Some(amount) = text
        .strip_prefix("skills cost life instead of ")
        .and_then(|s| s.strip_suffix("% of mana cost"))
    {
        return Some((
            "HybridManaAndLifeCost_Life",
            amount.parse::<u32>().ok()?.into(),
        ));
    }
    if let Some(amount) = text
        .strip_prefix("skills gain a base energy shield cost equal to ")
        .and_then(|s| s.strip_suffix("% of base mana cost"))
    {
        return Some((
            "ManaCostAsEnergyShieldCost",
            amount.parse::<u32>().ok()?.into(),
        ));
    }
    let (n, kind) = text.split_once(" to total ")?;
    let stat = match kind {
        "mana cost" | "mana cost of skills" => "ManaCost",
        "life cost" | "life cost of skills" => "LifeCost",
        _ => return None,
    };
    Some((stat, n.parse::<i32>().ok()?.into()))
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase", deny_unknown_fields)]
pub(super) struct BaseCosts {
    pub mana: i32,
    life: i32,
    #[serde(rename = "ES")]
    es: i32,
    ward: i32,
    mana_per_minute: i32,
    ward_per_minute: i32,
    mana_percent: i32,
    life_percent: i32,
    mana_percent_per_minute: i32,
    life_percent_per_minute: i32,
    #[serde(rename = "ESPercentPerMinute")]
    es_percent_per_minute: i32,
}
pub(super) fn costs(
    mods: &Mods,
    base: i32,
    per_minute: i32,
    ward: i32,
    life_percent: i32,
    support_multiplier: f64,
    uses: f64,
) -> Costs {
    BaseCosts {
        mana: base,
        mana_per_minute: per_minute,
        ward,
        life_percent,
        ..Default::default()
    }
    .resolve(mods, support_multiplier, uses)
}
impl BaseCosts {
    pub(super) fn resolve(&self, mods: &Mods, support_multiplier: f64, uses: f64) -> Costs {
        let multiplier = (support_multiplier * 10000.).floor() / 10000.;
        let mana = mods.get("ManaCost");
        let life = mods.get("LifeCost");
        let generic = mods.get("Cost");
        let instead = mods.get("CostLifeInsteadOfMana").flat > 0.;
        let mysticism = mods.get("SpellCostESInsteadOfMana").flat > 0. && !instead;
        let hybrid = (mods.get("HybridManaAndLifeCost_Life").flat / 100.).clamp(0., 1.);
        let additional = mods.get("BaseManaCostAsLifeCost").flat / 100.;
        let adjust = |mut cost: f64,
                      modifier: modifiers::Modifier,
                      efficiency: &str,
                      flat: f64,
                      upfront: bool| {
            for factor in [
                1. + (modifier.inc + generic.inc) / 100.,
                modifier.more,
                generic.more,
            ] {
                cost = if factor < 1. {
                    (cost * factor).ceil()
                } else {
                    (cost * factor).floor()
                }
                .max(0.);
            }
            cost /= mods.combined(&[efficiency, "CostEfficiency"]).factor();
            if upfront {
                (round(cost) + flat + generic.flat).max(0.)
            } else {
                cost.max(0.)
            }
        };
        let intrinsic_life =
            ((mods.get("BaseLifeCost").flat + f64::from(self.life)) * multiplier).floor();
        let split = |base: f64, upfront: bool| {
            let supported = (base * multiplier).floor();
            let life_base = if instead {
                supported
            } else {
                round(round(supported * hybrid) + supported * additional)
            };
            let life_flat = if instead {
                mana.flat.max(0.)
            } else {
                round(mana.flat.max(0.) * hybrid)
            };
            let mut mana_cost = if instead || mysticism {
                0.
            } else {
                adjust(supported, mana, "ManaCostEfficiency", mana.flat, upfront)
            };
            if hybrid > 0. {
                mana_cost = ((1. - hybrid) * mana_cost).floor();
            }
            (
                mana_cost,
                adjust(
                    life_base + if upfront { intrinsic_life } else { 0. },
                    life,
                    "LifeCostEfficiency",
                    life.flat + life_flat,
                    upfront,
                ),
            )
        };
        // Scouring Flame uses each resource's supported base separately, before
        // flat costs, increases and efficiency. Blood Magic moves the base first.
        let base_mana = f64::from(self.mana) + mods.get("ManaCostBase").flat;
        let supported = (base_mana * multiplier).floor();
        let life_base = if instead {
            supported
        } else {
            round(round(supported * hybrid) + supported * additional)
        };
        let mana_base = if instead { 0. } else { supported };
        let extra_ward = round(mana_base * mods.get("WardCostAsPercentOfManaCost").flat / 100.)
            + round(
                (life_base + intrinsic_life) * mods.get("WardCostAsPercentOfLifeCost").flat / 100.,
            );
        let rage_base = mods.get("RageCostBase").flat;
        let rage = if rage_base > 0. {
            adjust(
                (rage_base * multiplier).floor(),
                mods.get("RageCost"),
                "RageCostEfficiency",
                mods.get("RageCost").flat,
                true,
            )
        } else {
            0.
        };
        let w = mods.get("WardCost");
        let ward = adjust(
            (f64::from(self.ward) * multiplier).floor() + extra_ward,
            w,
            "WardCostEfficiency",
            w.flat,
            true,
        );
        let per_second = |n: i32| round(f64::from(n) * 100. / 60.) / 100.;
        let (mana, life) = split(base_mana, true);
        let rate = per_second(self.mana_per_minute);
        let (mana_rate, life_rate) = split(rate, false);
        let (mana_percent, converted) = split(f64::from(self.mana_percent), false);
        let life_percent = converted
            + adjust(
                (f64::from(self.life_percent) * multiplier).floor(),
                mods.get("LifeCost"),
                "LifeCostEfficiency",
                0.,
                false,
            );
        let percent_rate = per_second(self.mana_percent_per_minute);
        let (mana_drain, converted_drain) = split(percent_rate, false);
        let life_drain = converted_drain
            + adjust(
                (per_second(self.life_percent_per_minute) * multiplier).floor(),
                mods.get("LifeCost"),
                "LifeCostEfficiency",
                0.,
                false,
            );
        // The extra ES cost uses the supported mana base before cost efficiency,
        // flat changes and hybrid life costs. CalcOffence converts upfront costs to
        // life before ES, but processes ongoing ES costs before ongoing life costs.
        let extra = if mysticism {
            1.
        } else {
            mods.get("ManaCostAsEnergyShieldCost").flat / 100.
        };
        let es_cost = |base: f64, intrinsic: f64, upfront| {
            if intrinsic == 0. && (extra <= 0. || (upfront && instead)) {
                return 0.;
            }
            adjust(
                round(intrinsic * multiplier + base * extra),
                mods.get("ESCost"),
                "ESCostEfficiency",
                if mysticism {
                    mods.get("ManaCost").flat.max(0.)
                } else {
                    0.
                },
                upfront,
            )
        };
        let es = es_cost(mana_base, f64::from(self.es), true);
        Costs {
            es: es as i32,
            es_per_second: if self.mana_per_minute > 0 {
                es_cost((rate * multiplier).floor(), 0., false)
            } else {
                es * uses
            },
            es_percent_per_second: es_cost(
                (percent_rate * multiplier).floor(),
                per_second(self.es_percent_per_minute),
                false,
            ),
            rage: rage as i32,
            rage_per_second: rage * uses,
            ward: ward as i32,
            ward_per_second: if self.ward_per_minute > 0 {
                adjust(
                    (per_second(self.ward_per_minute) * multiplier).floor(),
                    w,
                    "WardCostEfficiency",
                    0.,
                    false,
                )
            } else {
                ward * uses
            },
            life_percent,
            mana_percent,
            mana_percent_per_second: if self.mana_percent_per_minute > 0 {
                mana_drain
            } else {
                mana_percent * uses
            },
            life_percent_per_second: if life_drain > 0. {
                life_drain
            } else {
                life_percent * uses
            },
            mana: mana as i32,
            life: life as i32,
            mana_per_second: if self.mana_per_minute > 0 {
                mana_rate
            } else {
                mana * uses
            },
            life_per_second: if self.mana_per_minute > 0 {
                life_rate
            } else {
                life * uses
            },
        }
    }
}

pub(super) const TICK_RATE: f64 = 1. / 0.033;
pub(super) fn cooldown(base: Option<f64>, stored: u32, mods: &Mods) -> Option<f64> {
    let recovery = mods.get("CooldownRecovery");
    if base.is_none() && recovery.flat <= 0. {
        return None;
    }
    let temporalis = base.map_or(0., |_| mods.get("CooldownRecoveryFromTemporalis").flat);
    let mut time =
        (base.unwrap_or_default() + recovery.flat + temporalis) / recovery.factor().max(0.);
    if temporalis != 0. {
        time = time.max(0.1);
    }
    Some(
        if stored > 1 || mods.get("AdditionalCooldownUses").flat > 0. {
            time
        } else {
            (time * TICK_RATE).ceil() / TICK_RATE
        },
    )
}

impl Game {
    pub fn quality_without_rule(&self, id: &str) -> bool {
        self.skills.display_quality.contains_key(id)
    }
    /// Hit gems checked with Advanced Thaumaturgy. Missing source rules
    /// are reported in Stats::omitted, including partially mapped effects.
    pub fn supports_advanced_quality(&self, id: &str) -> bool {
        (self.skills.alternate_quality.contains_key(id)
            || self.skills.global_quality.contains_key(id))
            && (self.quality_without_rule(id)
                || self
                    .skills
                    .attacks
                    .get(id)
                    .is_some_and(|a| a.quality.is_some())
                || self
                    .skills
                    .spells
                    .get(id)
                    .is_some_and(|s| s.quality.is_some()))
    }
    /// PoB skips commands without a stat set when building the active skill list.
    pub fn has_command_fallback(&self, id: &str) -> bool {
        self.skills
            .empty_commands
            .iter()
            .any(|command| command == id)
    }
    /// Timing and resource costs for casts without a direct hit.
    pub fn supports_utility(&self, skill: &str) -> bool {
        self.skills.utility.contains_key(skill)
    }

    /// The pinned engine applies the link but has no mapped skill stats for it.
    pub fn link_only_support(&self, id: &str) -> bool {
        self.skills.supports.get(id).is_some_and(|s| s.link_only)
    }

    /// Coverage of this gem in isolation. Other socket choices, the weapon
    /// and the selected skill part can still prevent a calculation.
    pub fn supports_hit(&self, gem: &Gem, active: Option<&str>) -> bool {
        if gem.kind == "Support" {
            if let Some(id) = active
                && !self.skills.spells.contains_key(id)
                && (self.skills.minions.summons.contains_key(id)
                    || matches!(id, "SummonSpectrePlayer" | "SummonBeastPlayer"))
            {
                return self
                    .skills
                    .reservations
                    .minion_link(&gem.skill, id)
                    .is_some();
            }
            self.skills
                .supports
                .get(&gem.skill)
                .is_some_and(|support| active.is_none_or(|id| support.compatible(id)))
        } else {
            self.skills.attacks.contains_key(&gem.skill)
                || self.skills.spells.contains_key(&gem.skill)
                || self
                    .skills
                    .utility
                    .get(&gem.skill)
                    .is_some_and(|u| u.link.is_some())
                || self.skills.minions.summons.contains_key(&gem.skill)
                || matches!(
                    gem.skill.as_str(),
                    "SummonSpectrePlayer" | "SummonBeastPlayer"
                )
        }
    }

    /// Socketable main skills with a damage calculation for the default part.
    pub fn hit_gems(&self, attack: bool) -> impl Iterator<Item = &Gem> {
        self.gems.iter().filter(move |gem| {
            if let Some(cast) = self.skills.spells.get(&gem.skill) {
                return cast.non_weapon == attack;
            }
            attack
                && (self.skills.attacks.contains_key(&gem.skill)
                    || self
                        .skills
                        .utility
                        .get(&gem.skill)
                        .and_then(|u| u.link.as_ref())
                        .is_some_and(|l| self.skills.attacks.contains_key(&l.effect)))
        })
    }
}
