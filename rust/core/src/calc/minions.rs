// Each actor has its own modifier list. Only the target and explicit
// MinionModifier entries are shared with the summoner.
use super::*;
use crate::document::{attr, children};

#[derive(Deserialize)]
pub(super) struct Rules {
    manifest_weapons: Vec<String>,
    companions: std::collections::HashSet<String>,
    species: BTreeMap<String, Species>,
    revival: HashMap<String, f64>,
    companion_damage: Vec<f64>,
    spectre_fixup: f64,
    pub(super) summons: HashMap<String, Vec<Creature>>,
    pub(super) limits: HashMap<String, Limit>,
    persistent_undead: std::collections::HashSet<String>,
    summon_skills: Vec<String>,
    summon_casts: HashMap<String, SummonCast>,
    pub(super) levels: Vec<usize>,
    pub(super) life: Vec<f64>,
    damage: Vec<f64>,
    crit: f64,
    cast: u64,
}
#[derive(Deserialize)]
struct SummonCast {
    types: Vec<u32>,
    roll: offence::CastRules,
    durations: offence::Durations,
    movement: Option<offence::Movement>,
    time: f64,
    mana: Vec<i32>,
    interval_ms: Vec<f64>,
}

#[derive(Deserialize)]
pub(super) struct Limit {
    pub key: String,
    pub values: Vec<f64>,
    pub quality: f64,
    temporary: bool,
}
impl Limit {
    pub fn base(&self, level: usize, quality: f64) -> f64 {
        self.values[level.clamp(1, self.values.len()) - 1] + (quality * self.quality).trunc()
    }
    pub fn maximum(&self, base: f64, mods: &Mods) -> f64 {
        let bonus = if self.temporary {
            mods.get("TemporaryMinionLimit").flat
        } else {
            0.
        };
        (base + bonus + mods.get(&self.key).flat).floor()
    }
}
pub(super) fn selected_limits(id: &str, action: Option<&Selection>, out: &mut Stats, mods: &Mods) {
    let rules = &game().skills.minions;
    if rules
        .summon_skills
        .binary_search_by(|s| s.as_str().cmp(id))
        .is_ok()
    {
        out.summoned_per_cast = Some(mods.get("MinionPerCastCount").flat.floor().max(1.));
    }
    if let Some(limit) = rules.limits.get(id)
        && let Some(action) = action
    {
        let level = action.effective_level(mods, limit.values.len());
        out.active_minion_limit = Some(limit.maximum(limit.base(level, action.quality), mods));
    }
}
#[derive(Deserialize)]
pub(super) struct Species {
    actions: Vec<Actor>,
    pub(super) flat: f64,
    pub(super) percent: f64,
    companion_resists: [f64; 4],

    pub(super) oil_exposure: f64,
    pub(super) enfeeble: Option<f64>,
    pub(super) despair: Option<f64>,
    pub(super) vulnerability: Option<[f64; 2]>,
}
// Revival belongs to the summoning skill, including reservations without
// a supported monster attack. The modifier is on the owner, not the minion.
pub(super) fn revival_time(id: &str, mods: &Mods) -> Option<f64> {
    let base = game().skills.minions.revival.get(id)?;
    Some(base / mods.get("MinionRevivalSpeed").factor())
}

impl Species {
    pub(super) fn actions_len(&self) -> usize {
        self.actions.len()
    }
    pub(super) fn action(&self, g: &xmltree::Element) -> &Actor {
        &self.actions[crate::document::minion_index(g).min(self.actions.len()) - 1]
    }
}
#[derive(Deserialize)]
pub(super) struct Creature {
    key: String,
    actions: Vec<Actor>,
}

fn summon_actions(g: &xmltree::Element) -> Option<&'static [Actor]> {
    game()
        .creature(attr(g, "skillId"), attr(g, "skillMinion"))
        .map(|v| v.actions.as_slice())
}

const INSTABILITY: &str = "Minion Instability";

fn next_action(b: &Build, g: &xmltree::Element) -> Option<usize> {
    if let Some(s) = species(b, g) {
        return Some(s.actions.len() + 1);
    }
    Some(summon_actions(g)?.last()?.action + 1)
}
pub(super) fn explosion<'a>(
    g: &xmltree::Element,
    links: impl Iterator<Item = &'a xmltree::Element>,
) -> Option<f64> {
    let id = attr(g, "skillId");
    links
        .filter(|link| attr(link, "enabled") != "false")
        .filter_map(|link| {
            game()
                .skills
                .reservations
                .minion_link(attr(link, "skillId"), id)
        })
        .map(|s| s.instability)
        .find(|&pct| pct > 0.)
}
impl Build {
    fn extra_minion_action(&self, index: usize) -> Option<usize> {
        let mut gems = crate::document::children(self.socket_groups().nth(index)?, "Gem");
        let gem = gems.next()?;
        explosion(gem, gems)?;
        next_action(self, gem)
    }
    pub fn summon_types(&self, index: usize) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.socket_groups()
            .nth(index)
            .and_then(|s| s.get_child("Gem"))
            .and_then(|g| game().skills.minions.summons.get(attr(g, "skillId")))
            .into_iter()
            .flatten()
            .map(|v| (v.key.as_str(), v.actions[0].name.as_str()))
    }
    pub fn selected_summon(&self, index: usize) -> Option<&'static str> {
        let g = self.socket_groups().nth(index)?.get_child("Gem")?;
        Some(
            &game()
                .creature(attr(g, "skillId"), attr(g, "skillMinion"))?
                .key,
        )
    }
    pub fn minion_choices(
        &self,
        index: usize,
    ) -> impl Iterator<Item = (usize, usize, &'static str)> {
        let actions = self
            .socket_groups()
            .nth(index)
            .and_then(|s| s.get_child("Gem"))
            .and_then(summon_actions);
        let extra = actions.and_then(|_| self.extra_minion_action(index));
        actions
            .into_iter()
            .flatten()
            .map(|a| (a.action, a.part, a.title.as_str()))
            .chain(extra.map(|i| (i, 1, INSTABILITY)))
    }
    pub fn monster_choices(
        &self,
        index: usize,
    ) -> impl Iterator<Item = (usize, &'static str, bool)> {
        self.selected_monster(index)
            .into_iter()
            .flat_map(move |key| {
                game().monster_actions(key).chain(
                    self.extra_minion_action(index)
                        .map(|n| (n, INSTABILITY, true)),
                )
            })
    }
}
impl Game {
    fn creature(&self, id: &str, key: &str) -> Option<&Creature> {
        let list = self.skills.minions.summons.get(id)?;
        list.iter().find(|v| v.key == key).or_else(|| list.first())
    }
    pub(crate) fn minion_actions_for(
        &self,
        id: &str,
        key: &str,
    ) -> impl Iterator<Item = (usize, usize, &str)> {
        self.creature(id, key)
            .into_iter()
            .flat_map(|v| &v.actions)
            .map(|a| (a.action, a.part, a.title.as_str()))
    }
    pub fn minion_actions(&self, id: &str) -> impl Iterator<Item = (usize, usize, &str)> {
        self.minion_actions_for(id, "")
    }
    pub fn monsters(&self) -> impl Iterator<Item = (&str, &str, bool)> {
        self.skills.minions.species.iter().map(|(id, s)| {
            (
                id.as_str(),
                s.actions[0].name.as_str(),
                !s.actions[0].unavailable,
            )
        })
    }
    pub fn monster_actions(&self, id: &str) -> impl Iterator<Item = (usize, &str, bool)> {
        self.skills
            .minions
            .species
            .get(id)
            .into_iter()
            .flat_map(|s| s.actions.iter())
            .enumerate()
            .map(|(i, a)| (i + 1, a.skill.as_str(), !a.unavailable))
    }
    pub fn monster_name(&self, id: &str) -> Option<&str> {
        Some(&self.skills.minions.species.get(id)?.actions[0].name)
    }
}
pub(super) fn species(b: &Build, g: &xmltree::Element) -> Option<&'static Species> {
    game().skills.minions.species.get(b.monster_key(g)?)
}
#[derive(Deserialize)]
pub(super) struct Actor {
    #[serde(default)]
    action: usize,
    #[serde(default)]
    part: usize,
    #[serde(default)]
    title: String,
    #[serde(default)]
    ailment_only: bool,
    #[serde(default)]
    command: bool,
    #[serde(default)]
    pub(super) unavailable: bool,
    #[serde(default)]
    pub(super) unmapped_lightning: bool,
    #[serde(default)]
    can_rage: bool,
    #[serde(default)]
    rage_quality: f64,
    #[serde(default)]
    rage_speed: f64,
    companion: bool,
    base_multiplier: f64,
    name: String,
    skill: String,
    life: f64,
    es: f64,
    armour: f64,
    evasion: f64,
    block: f64,
    resists: [f64; 4],
    time: f64,
    cooldown: Option<(f64, u32)>,
    crit: f64,
    damage: f64,
    melee: bool,
    spread: f64,
    convert: [f64; 5],
    life_override: Option<f64>,
    volleys: Option<f64>,
    #[serde(default)]
    damage_per_str: f64,
    #[serde(default)]
    speed_per_dex: f64,
    #[serde(default)]
    random: f64,
    spell: Option<Spell>,
    attack_dot: Option<Spell>,
    ailment_mods: Vec<EffectMod>,
    stun: f64,
    quality: [f64; 5],
}
#[derive(Deserialize)]
struct Spell {
    base: f64,
    linear: f64,
    growth: f64,
    range: damage::Ranges,
    #[serde(default)]
    additional: Vec<(usize, [f64; 2])>,
    #[serde(default)]
    periodic: Vec<(usize, f64)>,
}

#[derive(Debug, PartialEq)]
pub struct Minion {
    pub periodic: Vec<PeriodicDamage>,
    pub rage: Option<Rage>,
    pub cast: Option<Placement>,
    pub summon_cooldown: Option<f64>,
    pub ailments: Ailments,
    pub name: &'static str,
    pub skill: &'static str,
    /// Effective level of the summoning gem, before the monster level lookup.
    pub gem_level: usize,
    pub level: usize,
    pub life: i32,
    pub life_regen: f64,
    /// Fire damage per second taken by this minion, after resistance.
    pub fire_degen: f64,
    pub energy_shield: i32,
    pub armour: i32,
    pub evasion: i32,
    pub deflection: f64,
    pub block: f64,
    pub resistances: [f64; 4],
    pub speed: f64,
    pub hit_chance: f64,
    pub crit_chance: f64,
    pub crit_multiplier: f64,
    pub average_damage: f64,
    pub dps: f64,
    pub damage: damage::Ranges,
}

pub(super) struct Summon {
    grant_slot: Option<String>,
    full_life: bool,
    full_energy_shield: bool,
    pub(super) copied_weapon: Option<attacks::Hand>,
    instability: Option<f64>,
    cost_multiplier: f64,
    rage: Option<u32>,
    species: Option<&'static Species>,
    actor: &'static Actor,
    gem: &'static Gem,
    level: i64,
    corrupted: bool,
    quality: f64,
    mods: Mods,
    shield_from_life: Vec<f64>,
    ally_auras: Vec<(&'static EffectMod, f64)>,
    pub(super) enemy: attacks::Enemy,
}
// Apply the conversion on the player hit only. In particular, Inspiring
// Ally must not tag the selected skill as a companion for other modifiers.
pub(super) fn apply_to_player(
    mods: &mut Mods,
    attack: bool,
    conditions: &[&str],
    bonuses: &[(&EffectMod, f64)],
) {
    let damage = mods.get("MinionDamageAppliesToPlayer").flat / 100.;
    let speed = mods.get("MinionAttackSpeedAppliesToPlayer").flat / 100.;
    let companion = mods.get("CompanionDamageAppliesToPlayer").flat > 0.;
    if damage == 0. && speed == 0. && !companion {
        return;
    }
    for &(m, scale) in bonuses {
        let active = match m.minion_condition {
            None => true,
            Some(modifiers::MinionCondition::FullLife) => conditions.contains(&"FullLife"),
            Some(modifiers::MinionCondition::FullEnergyShield) => {
                conditions.contains(&"FullEnergyShield")
            }
            _ => false,
        };
        if !m.minion
            || m.allies_only
            || !active
            || m.kind != "INC"
            || m.flags != 0 && !(attack && m.flags == game().skills.attack_flag)
        {
            continue;
        }
        let factor = match m.stat.as_str() {
            "Damage" if m.companion_only && companion => 1.,
            "Damage" if !m.companion_only => damage,
            "Speed" if attack && !m.companion_only => speed,
            _ => continue,
        };
        let dest = if m.stat == "Speed" { "Speed" } else { "Damage" };
        mods.0.entry(dest).or_default().inc += factor * scale * m.value;
    }
}
impl Minion {
    pub fn net_life_regen(&self) -> f64 {
        self.life_regen - self.fire_degen
    }

    pub fn periodic_dps(&self) -> f64 {
        self.periodic
            .iter()
            .map(|dot| dot.dps)
            .sum::<f64>()
            .min(ailments::DOT_CAP)
    }
}

impl Build {
    pub(super) fn has_companion(&self) -> bool {
        let companions = &game().skills.minions.companions;
        // CalcPerform sets HaveCompanion from the active skill list.
        // This includes an enabled summon on the alternate weapon set.
        self.enabled_groups().any(|(group, _)| {
            children(group, "Gem").any(|gem| {
                attr(gem, "enabled") != "false" && companions.contains(attr(gem, "skillId"))
            })
        })
    }
}

impl Summon {
    pub(super) fn parry(&mut self, magnitude: f64) {
        if self.instability.is_none() && self.actor.spell.is_none() {
            self.enemy.parry(magnitude);
        }
    }
    pub fn read(b: &Build, index: usize, items: &[Item]) -> Option<Self> {
        let mut summon = Self::from_group(b, index)?;
        if summon.gem.skill == "ManifestWeaponPlayer" {
            let item = items.iter().find(|i| {
                i.slot
                    .as_deref()
                    .is_some_and(|slot| slot.starts_with("Weapon 1"))
            })?;
            let weapon = attacks::equipped_weapon(&item.raw)?;
            if !game()
                .skills
                .minions
                .manifest_weapons
                .contains(&weapon.kind)
            {
                return None;
            }
            summon.copied_weapon = Some(attacks::Hand::new(weapon));
        }
        if summon.instability.is_none() && summon.actor.unavailable {
            return None;
        }
        Some(summon)
    }
    fn from_group(b: &Build, index: usize) -> Option<Self> {
        let (mut gems, loading) = b.group_gems(index)?;
        meta::read_proxy(b.socket_groups().nth(index)?, index, &mut gems)?;
        let (&g, links) = gems.split_first()?;
        let id = attr(g, "skillId");
        let species = species(b, g);
        // ExtraMinionSkill follows the monster's own actions. Only the
        // monster stats and summoning gem carry over to the explosion.
        let next = next_action(b, g)?;
        let extra = explosion(g, links.iter().copied());
        let (action, part) =
            crate::document::minion_selection(g, if extra.is_some() { next } else { next - 1 });
        let instability = extra.filter(|_| part == 1 && next == action);
        let actor = if instability.is_some() {
            if let Some(s) = species {
                s.actions.first()?
            } else {
                summon_actions(g)?.first()?
            }
        } else if let Some(s) = species {
            if part != 1 {
                return None;
            }
            s.action(g)
        } else {
            summon_actions(g)?
                .iter()
                .find(|a| a.action == action && a.part == part)?
        };
        let gem = &game().gems[*game().gem_index.get(attr(g, "gemId"))?];
        if loading
            || gem.skill != id
            || attr(g, "enabled") == "false"
            || crate::document::stat_set(g, id) != Some(1)
        {
            return None;
        }
        let mut mods = Mods::default();
        let mut quality = b.gem_quality(g);
        let mut can_rage = actor.can_rage;
        let mut cost_multiplier = 1.;
        let mut families = vec![];
        let enabled = links.iter().filter(|s| attr(s, "enabled") != "false");
        let count = enabled.clone().count();
        for link in enabled {
            let support = game()
                .skills
                .reservations
                .minion_link(attr(link, "skillId"), id)?;
            if !game().skills.accepts_link_quality(link)
                || families.contains(&support.family.as_str())
            {
                return None;
            }
            families.push(support.family.as_str());
            cost_multiplier *= 1. + support.mana / 100.;
            if support.damage_per_undead_type != 0. {
                // CalcPerform counts each active granted effect once, regardless
                // of the number of socket groups or individual skeletons.
                let skills = &game().skills;
                let types = b
                    .active_groups()
                    .filter_map(|g| skills.source_gem(g))
                    .filter(|g| attr(g, "enabled") != "false")
                    .map(|g| attr(g, "skillId"))
                    .filter(|id| skills.minions.persistent_undead.contains(*id))
                    .collect::<std::collections::HashSet<_>>();
                mods.0.entry("Damage").or_default().more *=
                    1. + support.damage_per_undead_type * types.len() as f64 / 100.;
            }
            can_rage |= support.grants_rage;
            if support.below_max_speed != 0. {
                mods.add_flat("BelowMaxRageSpeed", support.below_max_speed);
            }
            let bonus = game()
                .skills
                .conditional_bonus(attr(link, "skillId"), count);
            mods.add_flat("GemLevel", (support.minion_level + bonus) as f64);
            quality = quality.saturating_add_signed(support.linked_quality);
            let [evasion, deflection] = support.companion_ratings;
            if evasion != 0. || deflection != 0. {
                mods.add_flat("EvasionPerTenParentEvasion", evasion);
                mods.add_flat("DeflectionPerTenParentDeflection", deflection);
            }
            mods.add_flat("ElementalResist", support.elemental_resist);
            mods.add_flat("FireResist", support.fire_resist);
            mods.add_flat("FireDegenPerLife", support.fire_degen);
            if instability.is_none() && actor.command {
                mods.0.entry("Damage").or_default().more *= 1. + support.command_damage / 100.;
                mods.0.entry("CooldownRecovery").or_default().inc += support.command_recovery;
            } else {
                mods.0.entry("Damage").or_default().more *= 1. + support.non_command_damage / 100.;
            }
            mods.0.entry("Life").or_default().more *= 1. + support.minion_life / 100.;
            mods.0.entry("Damage").or_default().more *= 1. + support.minion_damage / 100.;
        }
        if b.plan.contains(14429)
            && instability.is_none()
            && actor.spell.is_none()
            && let Some(effects) = game().skills.alternate_quality.get(id)
        {
            for effect in effects
                .iter()
                .filter(|m| m.stat == "LocalMinionAttackSpeed")
            {
                let value = (effect.value * f64::from(quality)).trunc();
                mods.0.entry("Speed").or_default().more *= 1. + value / 100.;
            }
        }
        Some(Self {
            copied_weapon: None,
            full_life: b.condition("MinionsFullLife"),
            full_energy_shield: b.condition("MinionsFullEnergyShield"),
            grant_slot: b
                .socket_groups()
                .nth(index)
                .filter(|group| attr(group, "source").starts_with("Item:"))
                .map(|group| attr(group, "slot").to_owned()),
            instability,
            cost_multiplier,
            rage: can_rage.then(|| b.minion_rage()),
            species,
            actor,
            gem,
            level: attr(g, "level")
                .parse::<i64>()
                .ok()?
                .saturating_add(attr(g, "corruptLevel").parse().unwrap_or(0)),
            corrupted: attr(g, "corrupted") == "true",
            quality: f64::from(quality),
            mods,
            shield_from_life: Vec::new(),
            ally_auras: Vec::new(),
            enemy: attacks::Enemy::read(b)?,
        })
    }
    pub(super) fn cast_has_type(&self, types: &[u32]) -> Option<bool> {
        let cast = game().skills.minions.summon_casts.get(&self.gem.skill)?;
        Some(types.iter().any(|k| cast.types.contains(k)))
    }
    pub(super) fn has_cast(&self) -> bool {
        game()
            .skills
            .minions
            .summon_casts
            .contains_key(&self.gem.skill)
    }
    pub(super) fn cast_modifier(&self, m: &EffectMod) -> bool {
        let rules = &game().skills.minions;
        let Some(cast) = rules.summon_casts.get(&self.gem.skill) else {
            return false;
        };
        if ActionRoll::applies(m) || offence::applies_cost(m) {
            return !m.attack_keyword && (m.flags == 0 || m.flags == rules.cast);
        }
        match m.stat.as_str() {
            "Speed" => cast.time > 0. && (m.flags == 0 || m.flags == rules.cast),
            "Duration" | "PrimaryDuration" | "TotemDuration" => m.flags == 0,
            "MovementSpeedPenalty" => m.flags == 0 && cast.movement.is_some(),
            "CooldownRecovery" | "CooldownRecoveryFromTemporalis" => {
                m.flags == 0 && !cast.interval_ms.is_empty()
            }
            _ => false,
        }
    }
    pub fn apply(&mut self, m: &'static EffectMod, scale: f64) -> bool {
        use modifiers::MinionCondition;
        if (m.minion_condition == Some(MinionCondition::FullLife) && !self.full_life)
            || (m.minion_condition == Some(MinionCondition::FullEnergyShield)
                && !self.full_energy_shield)
        {
            return true;
        }
        if m.minion_condition == Some(MinionCondition::HitRecently)
            && self.instability.is_none()
            && (self.actor.ailment_only || self.actor.base_multiplier == 0.)
        {
            return true;
        }
        if m.minion_condition == Some(MinionCondition::CommandableSkill)
            && (!self.actor.command
                || self.instability.is_some()
                || matches!(m.stat.as_str(), "WarcrySpeed" | "TotemPlacementSpeed"))
        {
            return true;
        }
        if m.companion_only && !game().skills.minions.companions.contains(&self.gem.skill) {
            return true;
        }
        if m.stat == "LifeGainAsEnergyShield" && m.kind == "BASE" && m.flags == 0 {
            self.shield_from_life.push(m.value * scale);
            return true;
        }
        if m.flags != 0 {
            let rules = &game().skills;
            if m.flags != rules.attack_flag && m.flags != rules.minions.cast {
                return false;
            }
            if self.instability.is_some()
                || (m.flags == rules.attack_flag) == self.actor.spell.is_some()
            {
                return true;
            }
        }
        let flat_damage =
            m.kind == "BASE" && damage::KEYS.iter().flatten().any(|&key| key == m.stat);
        if !flat_damage
            && !matches!(
                m.stat.as_str(),
                "UnholyMight"
                    | "Onslaught"
                    | "ParentFireResist"
                    | "ParentColdResist"
                    | "ParentLightningResist"
                    | "ParentChaosResist"
                    | "Damage"
                    | "PhysicalDamage"
                    | "ElementalDamage"
                    | "FireDamage"
                    | "ColdDamage"
                    | "LightningDamage"
                    | "ChaosDamage"
                    | "Speed"
                    | "CooldownRecovery"
                    | "CritChance"
                    | "CritMultiplier"
                    | "Life"
                    | "LifeRegen"
                    | "LifeRegenPercent"
                    | "LifeRecoveryRate"
                    | "EnergyShield"
                    | "Armour"
                    | "Evasion"
                    | "FireResist"
                    | "ColdResist"
                    | "LightningResist"
                    | "ChaosResist"
                    | "ElementalResist"
                    | "BlockChance"
            )
            && !damage::applies(m)
            && !ailments::applies(m)
        {
            return false;
        }
        if m.allies_only {
            // The aura restriction can be on a later item or passive.
            self.ally_auras.push((m, scale));
        } else {
            self.mods.add(m, scale);
        }
        true
    }
    // CalcPerform sums one life pool per damageable companion in the
    // active set, independently of the main skill and Full DPS count.
    pub(super) fn ally_life(
        b: &Build,
        spectres: bool,
        stats: &Stats,
        player: &Mods,
        bonuses: &[(&'static EffectMod, f64)],
    ) -> f64 {
        b.socket_groups()
            .enumerate()
            .filter_map(|(index, group)| {
                let id = attr(group.get_child("Gem")?, "skillId");
                let included = if spectres {
                    id == "SummonSpectrePlayer"
                } else {
                    id == "SummonBeastPlayer"
                        || game()
                            .skills
                            .minions
                            .summons
                            .get(id)
                            .is_some_and(|a| a[0].actions[0].companion)
                };
                if !included {
                    return None;
                }
                let mut summon = Self::from_group(b, index)?;
                for &(effect, scale) in bonuses {
                    summon.apply(effect, scale);
                }
                Some(f64::from(summon.calculate(stats, player).life))
            })
            .sum()
    }
    pub(super) fn combat_buffs(&mut self, b: &Build) {
        if self.instability.is_none() && self.actor.random > 0. {
            self.mods
                .add_flat("PhysicalDamageConvertToRandom", self.actor.random);
        }
        damage::random_element(&mut self.mods, b);
        if b.condition("MinionOnslaught") || self.mods.get("Onslaught").flat > 0. {
            self.mods.0.entry("Speed").or_default().inc += 20.;
        }
        if b.condition("MinionUnholyMight") {
            self.mods.add_flat("UnholyMight", 1.);
        }
    }
    pub(super) fn pain_offering(&mut self, speed: f64, damage: f64) {
        self.mods.0.entry("Speed").or_default().inc += speed;
        self.mods.0.entry("Damage").or_default().inc += damage;
    }
    pub(super) fn apply_auras(&mut self, auras: &Mods) {
        for (key, m) in &auras.0 {
            self.mods.add_flat(key, m.flat);
        }
    }
    pub(super) fn resolve_grant(&mut self, b: &Build, out: &Stats, grants: &[reservation::Grant]) {
        if let Some(slot) = &self.grant_slot
            && let Some(grant) = grants
                .iter()
                .find(|g| g.slot == *slot && g.gem.skill == self.gem.skill)
        {
            self.level = grant.level(b, out) as i64 + 1;
        }
    }
    pub fn calculate_main(self, out: &mut Stats, player: &Mods, primary: bool) {
        let id = &self.gem.skill;
        let quality = self.quality;
        if primary && out.gem_quality.is_some() {
            out.gem_quality = Some(quality);
        }
        if primary && let Some(cast) = game().skills.minions.summon_casts.get(id) {
            out.non_hit_roll = Some(cast.roll.calculate(&self.enemy, player, 0.));
        }
        let mut minion = self.calculate(out, player);
        if !primary {
            // A separate player action controls the selected skill's timing.
            minion.cast = None;
            minion.summon_cooldown = None;
        } else if let Some(cast) = game().skills.minions.summon_casts.get(id) {
            out.duration_modifiers = Some(cast.durations.modifiers(player));
            out.skill_durations =
                offence::durations(&cast.durations, player, minion.gem_level, quality);
            out.skill_movement = cast.movement.as_ref().map(|m| m.retained(player));
        }
        out.minion = Some(minion);
    }

    fn calculate(mut self, out: &Stats, player: &Mods) -> Minion {
        let data = game();
        let rules = &data.skills.minions;
        let a = self.actor;
        let attack = self.instability.is_none() && a.spell.is_none();
        let allies = player.get("SelfAurasCannotAffectAllies").flat == 0.;
        if self.mods.get("UnholyMight").flat > 0.
            || (allies && player.get("NecromanticConduit").flat > 0.)
        {
            let gain = if allies {
                player.unholy_might(out.mana)
            } else {
                30.
            };
            self.mods.add_flat("DamageGainAsChaos", gain);
        }
        if allies {
            for (effect, scale) in self.ally_auras {
                self.mods.add(effect, scale);
            }
        }
        for (_, line) in out.applied.iter().chain(&out.omitted) {
            if let Some(n) = self.gem.level_bonus(line, self.corrupted) {
                self.level = self.level.saturating_add(i64::from(n));
            }
        }
        self.level = self
            .level
            .saturating_add(self.mods.get("GemLevel").flat as i64);
        let level = rules.levels[self.level.clamp(1, rules.levels.len() as i64) as usize - 1];
        let i = level - 1;
        let [life_more, mut damage_more, extra_es, cast_speed, stun_more] =
            a.quality.map(|q| (q * self.quality).trunc());
        let mods = &mut self.mods;
        if let Some(rate) = mods.0.get("EvasionPerTenParentEvasion") {
            mods.add_flat("Evasion", f64::from(out.evasion / 10) * rate.flat);
        }
        if let Some(rate) = mods.0.get("DeflectionPerTenParentDeflection") {
            mods.add_flat(
                "DeflectionRating",
                (out.defence.deflection / 10.).floor() * rate.flat,
            );
        }
        if let Some(hand) = &self.copied_weapon {
            mods.extend_stats(
                &hand.local,
                &["CritMultiplier", "NoCritMultiplier", "MaximumRage"],
            );
        }
        // Poise belongs to the shared enemy, including when a minion hits.
        mods.extend_stats(player, &["EnemyPoiseThreshold"]);
        mods.add_flat("DamageGainAsChaos", player.get("AllyExtraChaos").flat);
        if let Some(remnant) = player.0.get("AllyRemnantRage") {
            self.rage = Some(remnant.flat as u32);
        }
        let rage = self.rage.map(|n| {
            mods.0.entry("RageEffect").or_default().inc += (a.rage_quality * self.quality).trunc();
            let rage = rage::calculate(n, mods);
            if attack {
                let bonus = if rage.current < rage.maximum {
                    mods.get("BelowMaxRageSpeed").flat
                } else {
                    0.
                };
                mods.0.entry("Speed").or_default().inc += a.rage_speed * rage.effect + bonus;
                mods.0.entry("Damage").or_default().more *= 1. + rage.effect / 100.;
            }
            rage
        });
        for stat in [
            "MarkedCrit",
            "MarkedFreeze",
            "MarkedElectrocute",
            "SelfCritChance",
        ] {
            if player.get(stat).flat != 0. {
                mods.add_flat(stat, player.get(stat).flat);
            }
        }
        if a.damage_per_str > 0. {
            mods.0.entry("Damage").or_default().inc +=
                (f64::from(out.attributes[0]) / a.damage_per_str).floor();
        }
        if a.speed_per_dex > 0. && attack {
            mods.0.entry("Speed").or_default().inc +=
                (f64::from(out.attributes[1]) / a.speed_per_dex).floor();
        }
        if self.instability.is_none() {
            for m in &a.ailment_mods {
                mods.add(m, 1.);
            }
        }
        let melee = if attack && a.melee {
            data.ailments.stun[1][1]
        } else {
            1.
        };
        // ModDB rounds the product of more modifiers for this stat to two decimals.
        let stun = mods.0.entry("EnemyHeavyStunBuildup").or_default();
        stun.more = round(stun.more * a.stun * melee * (100. + stun_more)) / 100.;
        let mut life = mods.get("Life");
        life.inc += player.get("SacrificeMinionLife").flat;
        let base_life = (rules.life[i] * a.life).floor() + life.flat;
        let life = a.life_override.unwrap_or_else(|| {
            round(base_life * (1. - a.es) * life.factor() * (1. + life_more / 100.)).max(1.)
        });
        // CalcActiveSkill scales added attack damage by the monster's
        // damage multiplier, except for Spectres and Companions. Intrinsic
        // attack damage already includes this factor below.
        let added = if attack && self.species.is_none() {
            a.damage
        } else {
            1.
        };
        let mut base = damage::KEYS.map(|pair| pair.map(|k| mods.get(k).flat * added));
        // Monster damage correction applies to the actor, including spell hits.
        let table = if self.species.is_some() {
            let table = data.defence.damage[i];
            let fixup = round(rules.damage[i] / table * rules.spectre_fixup * 100.) / 100.;
            let bonus = if self.gem.skill == "SummonBeastPlayer" {
                rules.companion_damage
                    [self.level.clamp(1, rules.companion_damage.len() as i64) as usize - 1]
            } else {
                self.quality
            };
            damage_more = round(fixup * (100. + bonus)) - 100.;
            table
        } else {
            rules.damage[i]
        };
        let mut periodic = Vec::new();
        let (speed, cooldown, crit, convert, volleys) = if let Some(percent) = self.instability {
            base = [[0.; 2]; 5];
            base[1] = [life * percent / 100.; 2];
            (1., None, 0., [0.; 5], 1.)
        } else {
            if let Some(spell) = a.spell.as_ref().or(a.attack_dot.as_ref()) {
                // CalcTools interpolates these short spell tables by actor level.
                let factor = spell.base
                    * (1. + spell.linear * i as f64)
                    * (1. + spell.growth).powi(i as i32);
                for &(element, per_minute) in &spell.periodic {
                    let rate = round(factor * per_minute) / 60. * (1. + damage_more / 100.);
                    periodic.push(damage::periodic_rate(
                        element,
                        rate,
                        mods,
                        &self.enemy,
                        None,
                    ));
                }
                if a.spell.is_some() {
                    for (index, pair) in &spell.additional {
                        for (value, amount) in base[*index].iter_mut().zip(pair) {
                            *value += round(factor * amount);
                        }
                    }
                    // Serpent Clan's curse only grants bleed chance to attacks.
                    self.enemy.bleed_chance = player.get("IncisionBleedChance").flat;
                    for (v, m) in base.iter_mut().flatten().zip(spell.range.iter().flatten()) {
                        *v += round(factor * m);
                    }
                }
            }
            if let Some(hand) = &self.copied_weapon {
                for (value, weapon) in base
                    .iter_mut()
                    .flatten()
                    .zip(hand.weapon_damage(out).into_iter().flatten())
                {
                    *value += weapon;
                }
            } else if a.spell.is_none() {
                let damage = table.floor() * a.damage;
                base[0][0] += (damage * (1. - a.spread)).floor();
                base[0][1] += (damage * (1. + a.spread)).floor();
            }
            for amount in base.iter_mut().flatten() {
                *amount *= a.base_multiplier;
            }
            let mut speed = mods.get("Speed");
            speed.inc += cast_speed;
            let mut speed = if a.time == 0. && a.spell.is_some() {
                0.
            } else {
                let rate = self.copied_weapon.as_ref().map_or(1., attacks::Hand::rate);
                (speed.factor() * rate / a.time).min(offence::TICK_RATE)
            };
            let cooldown = a
                .cooldown
                .and_then(|(cd, n)| offence::cooldown(Some(cd), n, mods));
            if let Some(cd) = cooldown {
                speed = speed.min(cd.recip());
            }
            let crit = self
                .copied_weapon
                .as_ref()
                .map_or(a.crit, attacks::Hand::crit);
            (speed, cooldown, crit, a.convert, a.volleys.unwrap_or(1.))
        };
        mods.add_flat("CritMultiplier", rules.crit - data.crit_bonus);
        let roll = offence::critical(mods, crit, 100., false);
        let (crit_chance, crit_multiplier) = (roll.chance, roll.multiplier);
        let hit = damage::hit(
            base,
            convert,
            mods,
            &self.enemy,
            roll,
            1. + damage_more / 100.,
        );
        let hit_chance = if self.instability.is_none() && a.ailment_only {
            100.
        } else {
            self.enemy.after_block(100., attack, player)
        };
        // Gas clouds retain raw rolls for ailment calculations but do no hit damage.
        let average_damage = if self.instability.is_none() && a.ailment_only {
            mods.add_flat("CannotHeavyStun", 1.);
            0.
        } else {
            hit.average * hit_chance / 100.
        };
        let mut resistances = self
            .species
            .filter(|_| self.gem.skill == "SummonBeastPlayer")
            .map_or(a.resists, |s| s.companion_resists);
        for (i, key) in ["FireResist", "ColdResist", "LightningResist", "ChaosResist"]
            .into_iter()
            .enumerate()
        {
            if mods.get(&format!("Parent{key}")).flat > 0. {
                resistances[i] = f64::from(out.resistances[i]).min(f64::from(data.resist_max));
                continue;
            }
            let total = resistances[i]
                + mods.get(key).flat
                + if i < 3 {
                    mods.get("ElementalResist").flat
                } else {
                    0.
                };
            resistances[i] = total.clamp(-200., f64::from(data.resist_max));
        }
        let life_regen = tenths(
            mods.combined(&["LifeRegen", "LifeRecoveryRate"])
                .value(life * mods.get("LifeRegenPercent").flat / 100.),
        );
        let fire_degen = life * mods.get("FireDegenPerLife").flat * (1. - resistances[0] / 100.);
        // Storm Mage quality uses PercentStat on final life, after conversion.
        // ModStore rounds each PercentStat grant up independently
        // before the minion's increased Energy Shield is applied.
        let es = round(base_life * a.es)
            + (extra_es * (life * 0.01)).ceil()
            + self
                .shield_from_life
                .iter()
                .map(|pct| (life * (pct / 100.)).ceil())
                .sum::<f64>();
        let summon = rules.summon_casts.get(&self.gem.skill);
        let summon_cooldown = summon.and_then(|cast| {
            let i = self.level.max(1) as usize - 1;
            let ms = cast
                .interval_ms
                .get(i)
                .or_else(|| cast.interval_ms.last())?;
            offence::cooldown(Some(ms / 1000.), 1, player)
        });
        let cast = summon.map(|cast| {
            let speed = if cast.time == 0. {
                0.
            } else {
                round(player.get("Speed").factor() * 100.) / 100. / cast.time
                    * player.action_speed()
            };
            let speed = summon_cooldown.map_or(speed, |cd| speed.min(cd.recip()));
            let cost = if cast.mana.is_empty() {
                0
            } else {
                cast.mana[self.level.clamp(1, cast.mana.len() as i64) as usize - 1]
            };
            Placement {
                gem_level: self.level.max(1) as usize,
                name: self.gem.name.clone(),
                speed,
                costs: offence::costs(player, cost, 0, 0, 0, self.cost_multiplier, speed),
            }
        });
        Minion {
            periodic: periodic.into_iter().filter(|dot| dot.dps > 0.).collect(),
            rage,
            cast,
            summon_cooldown,
            ailments: ailments::Source {
                raw: hit.raw,
                crit_chance,
                crit_multiplier,
                hit_chance,
                rate: speed,
                cooldown,
                prevent_elemental: false,
            }
            .calculate(&self.enemy, mods, &hit.damage, &hit.critical, false, true),
            name: &a.name,
            skill: if self.instability.is_some() {
                INSTABILITY
            } else if a.title.is_empty() {
                &a.skill
            } else {
                &a.title
            },
            gem_level: self.level.max(1) as usize,
            level,
            life: life as i32,
            life_regen,
            fire_degen,
            energy_shield: mods.get("EnergyShield").total(es as i32)
                + mods.get("EnergyShieldTotal").flat as i32,
            armour: mods
                .get("Armour")
                .total(round(data.enemies.armour[i] * a.armour) as i32),
            deflection: mods.get("DeflectionRating").flat,
            evasion: mods
                .get("Evasion")
                .total(round(data.enemies.evasion[i] * a.evasion) as i32),
            block: mods
                .get("BlockChance")
                .value(a.block)
                .min(data.defence.block_max + mods.get("BlockChanceMax").flat),
            resistances,
            speed,
            hit_chance,
            crit_chance,
            crit_multiplier,
            average_damage,
            dps: average_damage * speed * volleys,
            damage: hit.damage,
        }
    }
}
