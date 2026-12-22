use super::*;

mod consumables;
pub use consumables::{CharmUse, FlaskStats};
mod items;
pub(crate) use items::{Base, Timeless};
mod projectile;
pub use projectile::{Chains, Projectiles};
mod area;
pub use area::Area;
mod rage;
pub use rage::Rage;
mod full_dps;
pub use full_dps::FullDps;
mod ailments;
pub(crate) use ailments::Rules as AilmentRules;
pub use ailments::{AilmentEffect, Ailments, Chance, DamageOverTime};
mod attacks;
mod damage;
pub use damage::HitBreakdown;
mod debuffs;
mod defence;
mod ehp;
pub use defence::{AilmentDefence, Defence, SelfDefences, TotemResists};
pub(crate) use defence::{Armour, Rules};
pub use ehp::{IncomingDot, IncomingHit, PreventionRecovery, Recoup};
pub(crate) mod meta;
pub use meta::EnergyTrigger;
mod minions;
pub use minions::Minion;
mod modifiers;
mod offence;
mod triggers;
pub(crate) use attacks::Enemies;
use attacks::Strike;
pub use triggers::Trigger;
pub(crate) const DAMAGE_TYPES: [&str; 5] = attacks::TYPES;
pub use attacks::{
    AncestralBoost, AttackHit, Crossbow, EmpoweredHit, HandHit, LoadAction, Placement, Totem,
    WeaponRoll,
};
use offence::Selection;
pub use offence::{ActionRoll, Costs, DurationModifiers};
mod recovery;
pub use recovery::{RESOURCES, Recovery, Regeneration};
mod requirements;
mod reservation;
pub use reservation::{Attrition, Remnant, Reservation, ScavengedPlating, Trinity};
mod spells;
pub(crate) use modifiers::EffectMod;
use modifiers::Mods;
pub(crate) use offence::{GroupAction, Skills};
use spells::Cast;
mod decay;
pub use decay::{Decay, SpellDot};
pub use spells::{
    CurseCast, Empowerment, Seals, SeismicTiming, SpellHit, UtilityCast, WarcryTiming,
};

#[derive(Default, Debug, PartialEq)]
pub struct Loot {
    pub rarity: f64,
    pub quantity: f64,
    pub rarity_multiplier: f64,
    pub normal_quantity: f64,
    pub magic_rarity: f64,
}

// CalcActiveSkill scales each charge modifier when it encounters it during
// pairs(stats). A skill's own quality can be merged after any subset of
// these modifiers. Other sources are already in the modifier list.
const CHARGE_TRAVEL: u8 = 1;
const CHARGE_INITIAL: u8 = 2;
const CHARGE_PER: u8 = 4;

#[derive(Default, Debug, PartialEq)]
pub struct Stats {
    /// Results for charge modifiers merged before the gem's own quality.
    /// The primary result always applies the quality bonus first.
    pub charge_variants: Vec<(u8, Stats)>,
    charge_effects: u8,
    /// Weapon set used by the main skill after equipment restrictions.
    pub weapon_set: u8,
    pub weapon_set_count: u8,
    pub passives: PassivePoints,
    non_hit_leech: Option<[f64; 3]>,
    pub non_hit_on_kill: Option<[f64; 3]>,
    pub uses_current_shield: bool,
    pub uses_current_mana: bool,
    pub gamblesprint: bool,
    /// Visible socketed supports in enabled groups, ordered red, green, blue.
    pub support_gems: [i32; 3],
    pub stuns_recently: i32,
    pub buried_blades: i32,
    pub grand_spectrums: i32,
    pub smith_notables: Option<i32>,
    pub tribute: i32,
    pub curse: Option<CurseCast>,
    pub seals: Option<Seals>,
    pub area: Option<Area>,
    pub chains: Option<Chains>,
    pub projectiles: Option<Projectiles>,
    pub energy_trigger: Option<EnergyTrigger>,
    /// The selected triggered action has no activation rule in CalcTriggers.
    /// Its displayed speed is the action's own rate.
    pub unconfigured_trigger: bool,
    pub ancestral: Option<AncestralBoost>,
    pub empowered: Option<EmpoweredHit>,
    pub barrage_multiplier: Option<f64>,
    pub armour_break_per_hit: f64,
    /// At least one supported source enables the enemy armour break option.
    pub can_armour_break: bool,
    pub native_seals: Option<f64>,
    pub projectile_speed: Option<f64>,
    /// Fraction of ordinary movement speed retained while using the selected skill.
    /// Primary, secondary and tertiary durations for the selected hit.
    pub skill_durations: [Option<f64>; 3],
    /// Primary, secondary and tertiary uptime percentages when cooldown-limited.
    pub skill_uptime: [Option<f64>; 3],
    pub duration_modifiers: Option<DurationModifiers>,
    pub ice_crystal_life: Option<f64>,
    pub minion_revival_time: Option<f64>,
    pub active_minion_limit: Option<f64>,
    pub summoned_per_cast: Option<f64>,
    pub stone_limit: Option<u32>,
    pub remnant: Option<Remnant>,
    pub remnant_pickup_increase: f64,
    pub additional_remnant_chance: f64,
    pub hazard_rearm_chance: f64,
    pub maim_on_hit: f64,
    pub slower_poison: f64,
    pub recent_poison_duration: f64,
    pub weapon_quality_limit: Option<u32>,
    pub detonation_time: Option<f64>,
    /// Quality of the selected skill after bonuses on its active weapon set.
    pub gem_quality: Option<f64>,
    /// The selected reservation lacks its required weapon or shield.
    pub disabled_reservation: Option<&'static str>,
    pub linked_supports: Option<usize>,
    pub additional_charge_chance: f64,
    pub combat_frenzy_cooldown: Option<f64>,
    pub plague_bearer_capacity: Option<f64>,
    pub stored_uses: Option<f64>,
    /// Fraction of uses which leave the cooldown available.
    pub cooldown_preservation: f64,
    /// Includes preservation only in average mode. Raw timers still govern uptime.
    pub effective_cooldown: Option<f64>,
    /// Interval and frequency of the skill's hit events before projectile
    /// and stage multipliers. A release can produce several damaging hits.
    pub hit_timing: Option<[f64; 2]>,
    pub spirit_reserved_mod: Option<f64>,
    pub skill_movement: Option<f64>,
    pub aura_effect: Option<f64>,
    pub mark_effect: Option<f64>,
    pub attrition: Option<Attrition>,
    pub trinity: Option<Trinity>,
    pub scavenged_plating: Option<ScavengedPlating>,
    pub link_effect: Option<f64>,
    pub parry_effect: f64,
    pub parry_magnitude: Option<f64>,
    /// Non-projectile and projectile parry ranges in metres.
    pub parry_range: Option<[f64; 2]>,
    pub weapon_range_metres: Option<f64>,
    pub strike_targets: Option<u32>,
    pub blind_effect: Option<f64>,
    pub cannot_sprint: bool,
    pub has_dodge_roll_mitigation: bool,
    pub can_be_elusive: bool,
    pub eldritch_empowerment: bool,
    pub has_facebreaker_damage: bool,
    pub elusive_effect: Option<f64>,
    pub blind_penalty: f64,
    pub presence_radius_metres: f64,
    pub presence_modifier: Option<f64>,
    /// Enemy regeneration rate modifiers in RESOURCES order, in percent.
    pub enemy_regeneration: [f64; 3],
    pub surrounded_radius_metres: f64,
    pub surrounded: bool,
    pub mark_limit: usize,
    pub marked_enemy_damage: f64,
    pub maximum_shock: u32,
    pub maximum_shock_stacks: u32,
    pub maximum_chill_stacks: u32,
    pub shock_stacks: u32,
    pub chill_stacks: u32,
    pub maximum_chill: u32,
    pub shock_effect: u32,
    pub chill_effect: u32,
    pub wither_hit: f64,
    pub wither_dot: f64,
    pub exposure: [f64; 3],
    pub has_companion: bool,
    pub minions_in_presence: u32,
    active_totem_limit: Option<f64>,
    totems_summoned: f64,
    pub attributes: [i32; 3],
    pub required_attributes: [i32; 3],
    /// Item, gem and weapon requirement multipliers.
    pub requirement_factors: [f64; 3],
    /// Local armour, evasion, energy shield and ward from equipped items.
    pub gear: [f64; 4],
    pub armour_defence: Option<f64>,
    pub has_armour_chance: bool,
    pub has_chance_on_kill: bool,
    pub whirlwind_limit: Option<u32>,
    pub applies_critical_weakness: bool,
    pub loot: Loot,
    pub flasks: FlaskStats,
    pub life: i32,
    pub mana: i32,
    pub spirit: i32,
    pub spirit_reservation: Reservation,
    pub life_reservation: Reservation,
    pub mana_reservation: Reservation,
    /// In order of fire, cold, lightning and chaos.
    pub resistances: [i32; 4],
    pub resist_totals: [i32; 4],
    pub overcap: [i32; 4],
    pub missing: [i32; 4],
    pub armour: i32,
    pub evasion: i32,
    pub energy_shield: i32,
    /// Includes shield that can scale other effects even when it cannot absorb hits.
    pub maximum_energy_shield: i32,
    pub ward: i32,
    pub life_regen: f64,
    pub mana_regen: f64,
    pub es_regen: f64,
    pub ward_regen: f64,
    pub defence: Defence,
    /// Power, frenzy and endurance charges.
    pub max_charges: [i32; 3],
    pub min_charges: [i32; 3],
    pub charges: [i32; 3],
    pub removable_charges: [i32; 3],
    pub charge_duration: [f64; 3],
    pub es_recharge: Option<f64>,
    pub life_recharge: Option<f64>,
    /// Life, mana, energy shield and Runic Ward, before incoming damage.
    pub regeneration: [Regeneration; 4],
    pub full_dps: Option<FullDps>,
    pub minion: Option<Minion>,
    pub spell: Option<SpellHit>,
    pub rage: Option<Rage>,
    pub infernal: Option<Empowerment>,
    pub seismic: Option<SeismicTiming>,
    pub ancestral_cry: Option<WarcryTiming>,
    /// CalcPerform reports base power for per-power modifiers separately
    /// from the effective power used by warcry buffs.
    pub warcry_power: f64,
    pub warcry_buff_power: f64,
    pub warcry_time: Option<f64>,
    pub warcry_effect: Option<f64>,
    pub warcry_duration: Option<f64>,
    pub utility: Option<UtilityCast>,
    pub secondary_decay: Option<Decay>,
    pub totem: Option<Totem>,
    pub totem_resists: TotemResists,
    pub attack: Option<AttackHit>,
    pub loading: Option<LoadAction>,
    /// Offensive modifiers for the selected action when it deals no hit damage.
    pub non_hit_roll: Option<ActionRoll>,
    pub marks: Vec<(&'static str, f64, &'static str)>,
    pub curse_limit: usize,
    pub curses: Vec<(&'static str, f64)>,
    pub applied: Vec<(String, String)>,
    pub inactive: Vec<(String, String)>,
    pub omitted: Vec<(String, String)>,
}

/// Direct damage over time from a skill, excluding damaging ailments.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PeriodicDamage {
    pub element: &'static str,
    pub dps: f64,
    pub effective: f64,
}

impl PeriodicDamage {
    pub fn instance_dps(self) -> f64 {
        self.dps.min(ailments::DOT_CAP)
    }
}

/// The reference displays average damage per use for some skills instead
/// of sustained DPS. Preserve the unit when presenting the combined value.
#[derive(Debug, PartialEq)]
pub struct DamageSummary {
    pub periodic: Option<PeriodicDamage>,
    pub dot_dps: f64,
    pub combined: f64,
    pub per_use: bool,
    pub cull_percent: f64,
}

struct Culling {
    threshold: f64,
    critical_only: bool,
}

impl Culling {
    fn resolve(b: &Build, mods: &Mods) -> Option<Self> {
        let regular = mods.get("CanCull").flat > 0.;
        let critical = mods.get("CritCanCull").flat > 0.;
        let rare = mods.get("CullRare").flat > 0.;
        if !(regular || critical || rare) || mods.get("AilmentOnly").flat > 0. {
            return None;
        }
        let rarity = if b.enemy() != "None" {
            2
        } else if b.config("conditionEnemyRareOrUnique", "boolean") == Some("true") {
            1
        } else {
            0
        };
        let critical_only = !(regular || rare && rarity != 0);
        (!critical_only || critical).then(|| Self {
            threshold: game().cull[rarity] * (1. + mods.get("CullPercent").inc / 100.),
            critical_only,
        })
    }
    fn percent(&self, crit: f64, hit_rate: f64) -> f64 {
        if self.critical_only {
            self.threshold * (1. - (1. - crit / 100.).powf(hit_rate))
        } else {
            self.threshold
        }
    }
}

impl DamageSummary {
    pub(super) fn new(hit: f64, average: f64, per_use: bool, dot: f64) -> Self {
        let dot_dps = dot.min(ailments::DOT_CAP);
        Self {
            periodic: None,
            dot_dps,
            combined: if per_use { average } else { hit + dot_dps },
            per_use,
            cull_percent: 0.,
        }
    }
    fn with_cull(mut self, b: &Build, mods: &Mods, crit: f64, hit_rate: f64) -> Self {
        let reserved = mods.get("EnemyLifeReserved").flat;
        if reserved > 0. && reserved < 100. {
            self.combined *= 100. / (100. - reserved);
        }
        if let Some(cull) = Culling::resolve(b, mods) {
            self.cull_percent = cull.percent(crit, hit_rate);
        }
        self.combined *= (100. / (100. - self.cull_percent)).max(1.);
        self
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Burst {
    pub repeats: f64,
    pub hits: f64,
    pub damage: f64,
}

impl Stats {
    /// The two independent damage modifiers can see different quality bonuses.
    /// Exclude the duplicate results that differ only in projectile travel.
    pub fn charge_hit_dps(&self) -> impl Iterator<Item = f64> + '_ {
        std::iter::once(self)
            .chain(
                self.charge_variants
                    .iter()
                    .filter(|(order, _)| order & CHARGE_TRAVEL == 0)
                    .map(|(_, s)| s),
            )
            .filter_map(|result| result.attack.as_ref().map(|hit| hit.dps))
    }
    /// Level shown for the selected player action in Calcs. A disabled
    /// reservation exits CalcActiveSkill before gem modifiers are added.
    /// CalcPerform clamps that empty sum to one. Its saved level still
    /// determines the reservation cost and survives a weapon swap.
    pub fn gem_level(&self) -> Option<usize> {
        if self.disabled_reservation.is_some() {
            return Some(1);
        }
        if let Some(place) = self.totem.as_ref().and_then(|t| t.placement.as_ref()) {
            return Some(place.gem_level);
        }
        if let Some(action) = &self.utility {
            return self.gem_quality.map(|_| action.level);
        }
        if let Some(hit) = &self.attack {
            return self.gem_quality.map(|_| hit.level);
        }
        self.loading
            .as_ref()
            .map(|s| s.gem_level)
            .or_else(|| self.spell.as_ref().map(|s| s.level))
            .or_else(|| self.minion.as_ref().map(|m| m.gem_level))
    }

    /// CalcOffence writes the shared burst from the last weapon pass.
    /// Averaged weapon damage and steady-state DPS use separate rules.
    pub fn burst(&self) -> Option<Burst> {
        if let Some(attack) = &self.attack {
            let hits = attack.burst_hits.unwrap_or(1.);
            let hand = attack.off.as_ref().unwrap_or(&attack.main);
            return Some(Burst {
                repeats: 1.,
                hits,
                damage: hits * hand.average_damage,
            });
        }
        let spell = self.spell.as_ref()?;
        let repeats = spell.repeats;
        if let Some(seals) = &self.seals
            && let Some(damage) = seals.burst_damage
        {
            return Some(Burst {
                repeats,
                hits: seals.maximum,
                damage,
            });
        }
        Some(Burst {
            repeats,
            hits: repeats,
            damage: spell.average_damage * repeats,
        })
    }

    /// Speed relative to base movement, including action speed and the skill penalty.
    pub fn movement_during_skill(&self) -> Option<f64> {
        self.skill_movement
            .map(|fraction| fraction * self.defence.movement)
    }

    /// Seconds per player leech instance for life, mana and energy shield.
    pub fn leech_durations(&self) -> Option<[f64; 3]> {
        self.recovery()
            .map(|pools| pools.each_ref().map(|v| v.duration))
            .or(self.non_hit_leech)
    }

    pub fn recovery(&self) -> Option<&[Recovery; 3]> {
        self.attack.as_ref().map(|h| &h.recovery).or_else(|| {
            self.spell
                .as_ref()
                .filter(|h| h.dot.is_none())
                .map(|h| &h.recovery)
        })
    }

    /// Single applications for the selected player skill, before ailment or Full DPS aggregation.
    pub fn periodic_damage(&self) -> Option<PeriodicDamage> {
        if let Some(hit) = &self.spell
            && let Some(dot) = &hit.dot
        {
            return Some(PeriodicDamage {
                element: hit.element,
                dps: dot.dps,
                effective: dot.effective,
            });
        }
        self.damage_summary()?.periodic
    }

    /// Limit and configured count from the selected skill, including
    /// builds where a different socket group provides the totem.
    pub fn totem_counts(&self) -> Option<(f64, f64)> {
        self.totem
            .as_ref()
            .map(|t| (t.limit, t.summoned))
            .or_else(|| {
                self.active_totem_limit
                    .map(|limit| (limit, self.totems_summoned))
            })
    }
    /// Infernal Cry adds fire damage separately. Only ancestral effects
    /// change the theoretical offensive warcry multipliers in the pinned skills.
    pub fn warcry_multipliers(&self) -> [f64; 2] {
        self.ancestral
            .as_ref()
            .map_or([1., 1.], |v| [v.average, v.maximum])
    }

    pub fn boosted_attack(&self) -> Option<(f64, f64)> {
        let empowered = self.empowered.as_ref()?;
        let uptime = if empowered.boosted_final {
            100.
        } else {
            self.ancestral.as_ref()?.uptime
        };
        Some((uptime, empowered.boosted_damage))
    }

    pub fn damage_summary(&self) -> Option<&DamageSummary> {
        self.attack
            .as_ref()
            .map(|h| &h.summary)
            .or_else(|| self.spell.as_ref().map(|h| &h.summary))
    }

    /// Time per use of the selected player action. Minion attacks and
    /// totem hits have their own speed, distinct from summoning or placing.
    pub fn action_time(&self) -> Option<f64> {
        let speed = self
            .attack
            .as_ref()
            .map(|v| v.speed)
            .or_else(|| self.spell.as_ref().map(|v| v.speed))
            .or_else(|| self.utility.as_ref().map(|v| v.speed))
            .or_else(|| self.loading.as_ref().map(|v| v.speed))
            .or_else(|| self.minion.as_ref()?.cast.as_ref().map(|v| v.speed))
            .or_else(|| self.totem.as_ref()?.placement.as_ref().map(|v| v.speed))?;
        let triggered = self
            .spell
            .as_ref()
            .is_some_and(|s| s.trigger.is_some() || self.energy_trigger.is_some());
        Some(if speed == 0. && !triggered {
            0.
        } else {
            speed.recip()
        })
    }

    pub fn costs(&self) -> Option<&Costs> {
        self.attack
            .as_ref()
            .map(|a| &a.costs)
            .or_else(|| self.spell.as_ref().map(|h| &h.costs))
            .or_else(|| self.utility.as_ref().map(|h| &h.costs))
            .or_else(|| self.loading.as_ref().map(|h| &h.costs))
            .or_else(|| self.minion.as_ref()?.cast.as_ref().map(|p| &p.costs))
            .or_else(|| self.totem.as_ref()?.placement.as_ref().map(|p| &p.costs))
    }
}

fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}
// ModStore:ScaleAddList leaves unscaled values intact. For scaled modifiers
// PoB keeps one decimal on fractional values and truncates integral rolls.
fn scaled(value: f64, factor: f64) -> f64 {
    if factor == 1. {
        value
    } else if value.fract() != 0. {
        (value * factor * 10.).floor() / 10.
    } else {
        (round(value * factor * 100.) / 100.).trunc()
    }
}

fn tenths(v: f64) -> f64 {
    round(v * 10.) / 10.
}

const DEFENCES: [&str; 4] = ["Armour", "Evasion", "EnergyShield", "Ward"];
const LOCAL: [&[&str]; 4] = [
    &[
        "Armour",
        "ArmourAndEvasion",
        "ArmourAndEnergyShield",
        "Defences",
    ],
    &[
        "Evasion",
        "ArmourAndEvasion",
        "EvasionAndEnergyShield",
        "Defences",
    ],
    &[
        "EnergyShield",
        "ArmourAndEnergyShield",
        "EvasionAndEnergyShield",
        "Defences",
    ],
    &["Ward", "Defences"],
];

struct Calculation {
    distance: f64,
    nearby_enemies: u32,
    equipment: items::Counts,
    equipped: Vec<Item>,
    conditions: Vec<&'static str>,
    configured_hit_recently: bool,
    ignore_slower_poison: bool,
    low_pools: Vec<&'static str>,
    uses_low_pool: bool,
    roll_mitigation: Option<modifiers::Modifier>,
    armour_mode: &'static str,
    resource_gain_mode: &'static str,
    surrounded_lines: Vec<(String, String)>,
    surge_lines: Vec<(String, String)>,
    charm_lines: Vec<(String, String)>,
    keystones: Vec<Id>,
    out: Stats,
    mods: Mods,
    periodic: Vec<(&'static EffectMod, f64)>,
    summon: Option<minions::Summon>,
    minion_mods: Vec<(&'static EffectMod, f64)>,
    gear: defence::Gear,
    cast: Option<Cast>,
    utility: Option<(&'static spells::Utility, Selection)>,
    infernal: Option<spells::InfernalCry>,
    seismic: Option<spells::AuxiliaryCry>,
    ancestral_cry: Option<spells::AuxiliaryCry>,
    strike: Option<Strike>,
    weapon: bool,
    shield: Option<f64>,
    scaled: Vec<(&'static EffectMod, f64)>,
    shield_recoup: HashMap<String, HashMap<&'static str, f64>>,
    amulet_to_minions: bool,
    jewellery: [Vec<(&'static EffectMod, f64)>; 4],
    legacies: items::Legacies,
    wasting: debuffs::Wasting,
    requirements: requirements::Requirements,
    granted_skills: Vec<reservation::Grant>,
    reservation_modifiers: Vec<(&'static EffectMod, f64)>,
    sprint_modifiers: Vec<(&'static EffectMod, f64)>,
    sprint_lines: Vec<(String, String)>,
    marked_modifiers: Vec<(&'static EffectMod, f64)>,
    marked_lines: Vec<(String, String)>,
    pool_bonuses: Vec<(&'static str, f64)>,
}

fn selected_skill_id<'a>(b: &'a Build, selected: Option<&'a Selection>) -> Option<&'a str> {
    use crate::document::attr;
    if let Some(action) = selected {
        // Selection has resolved linked casts to their granted effect.
        // Only weapon attacks retain a part index on the source gem.
        return Some(
            game()
                .skills
                .attack(&action.id, action.part)
                .and_then(|attack| attack.binding.as_ref())
                .map_or(action.id.as_str(), |(_, id, _)| id),
        );
    }
    let group = b.socket_groups().nth(b.main_skill())?;
    let gem = game().skills.source_gem(group)?;
    (attr(group, "enabled") != "false" && attr(gem, "enabled") != "false")
        .then(|| attr(gem, "skillId"))
}

fn amount_between(line: &str, prefix: &str, suffix: &str) -> Option<f64> {
    line.strip_prefix(prefix)?
        .strip_suffix(suffix)?
        .parse::<u32>()
        .ok()
        .map(f64::from)
}

impl Calculation {
    fn keystone(&mut self, id: Id) {
        if self.keystones.contains(&id) {
            return;
        }
        self.keystones.push(id);
        self.keystone_effect(&game().node(id).unwrap().effect);
    }
    fn keystone_effect(&mut self, effect: &Effect) {
        let weapon = std::mem::take(&mut self.weapon);
        for block in &effect.stats {
            // A heading can restrict every following line to a subset of skills.
            if block.lines().any(|s| s.trim_end().ends_with(':')) {
                let combined = block.split_whitespace().collect::<Vec<_>>().join(" ");
                if let Some(parsed) = game().modifiers(&combined) {
                    self.apply_effects(&effect.name, Some(block), None, Some(parsed));
                } else {
                    self.out.omitted.push((effect.name.clone(), block.clone()));
                }
                continue;
            }
            for line in block.lines() {
                self.apply(&effect.name, line, None);
            }
        }
        self.weapon = weapon;
    }

    fn copied_weapon(&mut self, slot: &str) -> Option<&mut attacks::Hand> {
        if !slot.starts_with("Weapon 1") {
            return None;
        }
        self.summon.as_mut()?.copied_weapon.as_mut()
    }
    fn apply(&mut self, source: &str, line: &str, local: Option<&mut Mods>) {
        let line = line.trim();
        if let Some(amount) = line
            .strip_suffix(" to Tribute")
            .and_then(|v| v.parse::<i32>().ok())
        {
            self.out.tribute += amount;
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        let scaled_line;
        let line = if let Some((base, count)) = self.equipment.per_equipment(line) {
            if count == 0 {
                self.out.inactive.push((source.into(), line.into()));
                return;
            }
            scaled_line = items::rolled(base, 0.5, count as f64, 1.);
            scaled_line.as_str()
        } else {
            line
        };
        if matches!(
            (source, line),
            (
                "Arcane Archery",
                "You can equip a Wand while wielding a Bow"
            ) | (
                "Lord of the Wilds",
                "You can equip a non-Unique Sceptre while wielding a Talisman"
            )
        ) {
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(value) = line
            .strip_suffix("% to Quality of all Skills")
            .and_then(|n| n.parse::<i32>().ok())
        {
            self.mods.add_flat("SkillQuality", f64::from(value));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some((key, amount)) = reservation::remnant_modifier(line) {
            self.mods.add_flat(key, amount);
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(active) = self.skill_bonus(line) {
            let log = if active {
                &mut self.out.applied
            } else {
                &mut self.out.inactive
            };
            log.push((source.into(), line.into()));
            return;
        }
        if line == "Chaos Resistance is doubled" {
            // ModCache caps the shared ChaosResistDoubled multiplier at one.
            if self.mods.get("ChaosResistDoubled").flat == 0. {
                self.mods.add_flat("ChaosResistDoubled", 1.);
                self.mods.0.entry("ChaosResist").or_default().more *= 2.;
            }
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if line == "Sorcery Ward's Barrier can also take Physical and Chaos Damage from Hits" {
            self.mods.add_flat("CeremonialAblution", 1.);
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if line == "Grants Skill: Virtuous Barrier" {
            self.mods.add_flat("VirtuousBarrier", 1.);
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if (line.contains("equirement") || line.contains("EQUIREMENT"))
            && self.requirements.global(line)
        {
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if line.eq_ignore_ascii_case("Cannot use Charms") {
            self.mods.add_flat("CannotUseCharms", 1.);
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if line.is_empty() {
            return;
        }
        if line
            .lines()
            .any(|part| part.eq_ignore_ascii_case("Gain an additional Weapon Set"))
        {
            self.out.weapon_set_count = 3;
            if !line.contains('\n') {
                self.out.applied.push((source.into(), line.into()));
                return;
            }
        }
        if let Some(lines) = line
            .strip_prefix("For each colour of Socketed Support Gem that is most numerous, gain:\n")
            .or_else(||line.strip_prefix("Gain immunity to an Elemental Ailment if you have more socketed Support Gems of one colour than any other:\n"))
        {
            for part in lines.lines() {
                self.apply(source, part, None);
            }
            return;
        }
        // The tree wraps the sacrifice and its conditional damage together.
        // ModCache only has a complete rule for the second line. Keep the
        // unmodelled shield expenditure visible in the omissions.
        if source == "Eldritch Empowerment"
            && let Some((cost, bonus)) = line.split_once('\n')
        {
            self.out.omitted.push((source.into(), cost.into()));
            self.apply(source, bonus, local);
            return;
        }
        if line.contains('\n')
            && game()
                .mods
                .contains_key(&line.replace('\n', " ").to_ascii_lowercase())
        {
            self.apply(source, &line.replace('\n', " "), local);
            return;
        }
        if line.contains("if you have at\nleast ") {
            self.apply(source, &line.replace("at\nleast ", "at least "), local);
            return;
        }
        if let Some(id) = game().crit_triggers.get(&line.to_ascii_lowercase())
            && self
                .cast
                .as_ref()
                .map(|s| &s.selected.id)
                .or_else(|| self.strike.as_ref().map(|s| &s.active.id))
                == Some(id)
        {
            self.mods.add_flat("TriggerOnCrit", 1.);
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(&id) = game().keystones.get(&line.to_ascii_lowercase()) {
            self.keystone(id);
            return;
        }
        if line.starts_with(['+', '-'])
            && let Some(amount) = self
                .cast
                .as_ref()
                .map(|s| &s.selected)
                .or_else(|| self.utility.as_ref().map(|(_, s)| s))
                .or_else(|| self.strike.as_ref().map(|s| &s.active))
                .and_then(|s| s.level_bonus(line))
        {
            self.mods.add_flat("GemLevel", f64::from(amount));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some((stat, amount)) = self
            .cast
            .as_ref()
            .and_then(|spell| spell.resource_modifier(line))
        {
            self.mods.add_flat(stat, amount);
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(channel) = self
            .cast
            .as_ref()
            .map(|c| c.channel())
            .or_else(|| self.strike.as_ref().map(|s| s.channel()))
            .or_else(|| self.utility.as_ref().map(|_| false))
            .or_else(|| {
                self.summon
                    .as_ref()
                    .is_some_and(|s| s.has_cast())
                    .then_some(false)
            })
            && let Some((key, amount)) = offence::cost_modifier(line, channel)
            && (key != "ChaosPerThreeLifeCost" || self.cast.is_some() || self.strike.is_some())
        {
            self.mods.add_flat(key, amount);
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if line.eq_ignore_ascii_case("Your Offerings affect you instead of your Minions") {
            self.mods.add_flat("OfferingsOnPlayer", 1.);
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(amount) = line
            .strip_prefix("Offerings created by Culling Enemies have ")
            .and_then(|s| s.strip_suffix("% increased Effect per Power of Culled Enemy"))
            .and_then(|n| n.parse::<u32>().ok())
        {
            self.mods
                .add_flat("OfferingEffectPerPower", f64::from(amount));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        let cull = if line.eq_ignore_ascii_case("Culling Strike")
            || ((self.cast.as_ref().is_some_and(|c| !c.is_attack())
                || self.utility.as_ref().is_some_and(|(u, _)| u.roll.spell))
                && line.eq_ignore_ascii_case("Your Spells have Culling Strike"))
        {
            Some("CanCull")
        } else if line.eq_ignore_ascii_case("Critical Hits have Culling Strike")
            || line.eq_ignore_ascii_case("Your Critical Hits have Culling Strike")
        {
            Some("CritCanCull")
        } else {
            None
        };
        if let Some(key) = cull {
            self.mods.add_flat(key, 1.);
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if line.eq_ignore_ascii_case("Never deal Critical Hits") {
            self.mods.add_flat("NeverCrit", 1.);
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        let lower = line.to_ascii_lowercase();
        if lower == "gem quality grants socketed skills an additional effect"
            && let Some(selected) = self
                .cast
                .as_ref()
                .map(|s| &s.selected)
                .or_else(|| self.strike.as_ref().map(|s| &s.active))
            && game().supports_advanced_quality(&selected.id)
        {
            if selected.quality > 0.
                && let Some(name) = game().skills.display_alt_quality.get(&selected.id)
            {
                self.out.omitted.push((
                    name.clone(),
                    "PoB has no calculation for at least one Advanced Thaumaturgy effect on this gem.".into(),
                ));
            } else {
                self.out.applied.push((source.into(), line.into()));
            }
            return;
        }
        if lower
            == "while you are not on low mana, you and allies in your presence have unholy might"
        {
            if !self.conditions.contains(&"LowMana") {
                self.mods.add_flat("NecromanticConduit", 1.);
                self.out.applied.push((source.into(), line.into()));
            }
            return;
        }
        if let Some(n) = lower.strip_suffix(
            "% increased magnitude of unholy might buffs you grant per 100 maximum mana",
        ) && let Ok(value) = n.parse::<u32>()
        {
            self.mods
                .add_flat("UnholyMightPerHundredMana", f64::from(value));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(percent) = lower
            .strip_prefix("attacks using your weapons have added physical damage equal")
            .and_then(|s| s.trim_start().strip_prefix("to "))
            .and_then(|s| s.strip_suffix("% of the accuracy rating on the weapon"))
            .and_then(|s| s.parse::<u32>().ok())
        {
            if self.strike.as_ref().is_some_and(|strike| {
                strike.active.has_type(game().skills.non_weapon_type) != Some(true)
            }) {
                self.mods
                    .add_flat("WeaponAccuracyAsPhysical", f64::from(percent));
                self.out.applied.push((source.into(), line.into()));
            } else {
                self.out.inactive.push((source.into(), line.into()));
            }
            return;
        }
        if let Some((n, resource)) = lower.split_once("% chance to recover all ")
            && let Some(pool) = resource.strip_suffix(" when you kill an enemy")
            && let Some(key) = match pool {
                "life" => Some("LifeOnKill"),
                "mana" => Some("ManaOnKill"),
                "energy shield" => Some("EnergyShieldOnKill"),
                _ => None,
            }
            && let Ok(chance) = n.parse::<u32>()
        {
            self.out.has_chance_on_kill = true;
            let percent = match self.resource_gain_mode {
                "MIN" => 0.,
                "MAX" => 100.,
                _ => f64::from(chance),
            };
            self.pool_bonuses.push((key, percent));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some((chance, bonus)) = defence::armour_chance(&lower) {
            // ModParser emits mutually exclusive MAX modifiers. In minimum
            // mode the guaranteed part still counts at 100% chance.
            let weight = match self.armour_mode {
                "MAX" => 1.,
                "AVERAGE" => chance,
                _ => chance.floor(),
            };
            let defence = self.mods.0.entry("ArmourDefense").or_default();
            defence.flat = defence.flat.max(bonus * weight);
            self.out.has_armour_chance |= chance < 1.;
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(hand) = self.copied_weapon(source)
            && let Some((i, range)) = damage::added(&lower)
        {
            for (stat, value) in damage::KEYS[i].into_iter().zip(range) {
                hand.local.add_flat(stat, value);
            }
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if lower == "flammability magnitude is doubled" {
            // ModParser puts all sources under the same global 100% limit.
            self.mods.0.entry("EnemyIgniteChance").or_default().more = 2.;
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if modifiers::grants_critical_weakness(&lower) {
            self.out.applies_critical_weakness = true;
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if lower.ends_with(" while you have an active charm")
            && !self.conditions.contains(&"UsingCharm")
        {
            self.charm_lines.push((source.into(), line.into()));
            return;
        }
        if lower == "gain alchemist's genius when you use a flask"
            || lower
                .strip_suffix("% chance to gain alchemist's genius when you use a flask")
                .is_some_and(|n| n.parse::<u32>().is_ok())
        {
            self.out.flasks.can_have_genius = true;
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        // Radius modifiers and the required enemy count can be on later
        // items. Evaluate conditional lines once those inputs are complete.
        if lower.ends_with(" while you have arcane surge")
            && !self.conditions.contains(&"AffectedByArcaneSurge")
        {
            self.surge_lines.push((source.into(), line.into()));
            return;
        }
        if lower.ends_with(" while surrounded") && !self.conditions.contains(&"Surrounded") {
            self.surrounded_lines.push((source.into(), line.into()));
            return;
        }
        if let Some(cap) = lower
            .strip_prefix("maximum chance to dodge spell hits is ")
            .and_then(|line| line.strip_suffix('%'))
            .and_then(|v| v.parse::<u32>().ok())
        {
            self.mods.0.entry("SpellDodgeCapOverride").or_default().flat = f64::from(cap);
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(cap) = lower
            .strip_prefix("maximum chance to evade is ")
            .and_then(|line| line.strip_suffix('%'))
            .and_then(|v| v.parse::<u32>().ok())
        {
            let value = self.mods.0.entry("EvadeChanceMax").or_default();
            value.flat = value.flat.max(f64::from(cap));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(cast) = &self.cast
            && let Some((i, values)) = if !self.weapon
                && let Some(roll) = damage::added(&lower)
            {
                Some(roll)
            } else if !cast.is_secondary() {
                lower
                    .strip_suffix(if cast.is_attack() {
                        " to attacks"
                    } else {
                        " to spells"
                    })
                    .and_then(damage::added)
            } else {
                None
            }
        {
            for (key, value) in damage::KEYS[i].into_iter().zip(values) {
                self.mods.add_flat(key, value);
            }
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(strike) = self.strike.as_mut()
            && strike.added(source, line, &mut self.mods)
        {
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        // Local ranges belong to the weapon. Explicit attack ranges can
        // also apply to non-weapon attacks, which were checked above.
        if self.strike.is_none()
            && (self.cast.is_some() || self.utility.is_some() || self.summon.is_some())
            && ((self.weapon && damage::added(&lower).is_some())
                || lower
                    .strip_suffix(" to attacks")
                    .and_then(damage::added)
                    .is_some())
        {
            self.out.inactive.push((source.into(), line.into()));
            return;
        }
        if self.cast.as_ref().is_some_and(Cast::uses_thorns)
            && let Some((element, range, percent)) = damage::thorns(&lower)
        {
            for (key, value) in damage::KEYS[element].into_iter().zip(range) {
                if percent {
                    self.pool_bonuses.push((key, value));
                } else {
                    self.mods.add_flat(key, value);
                }
            }
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if self
            .strike
            .as_mut()
            .is_some_and(|strike| strike.weapon_modifier(source, &lower))
        {
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(key) = match lower.as_str() {
            "causes double stun buildup" => Some("DoubleStunBuildup"),
            "crushes enemies on hit" => Some("CrushOnHit"),
            "deal no elemental damage" => Some("DealNoElemental"),
            _ => None,
        } {
            self.mods.add_flat(key, 1.);
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some((key, n)) = [
            (
                "inflict elemental exposure on hit, lowering total elemental resistances by ",
                "%",
                "ItemExposure",
            ),
            (
                "totems gain +",
                "% to all elemental resistances",
                "TotemElementalResist",
            ),
            (
                "totems gain +",
                "% to all maximum elemental resistances",
                "TotemElementalResistMax",
            ),
            ("", "% increased damage per minion", "DamagePerMinion"),
        ]
        .into_iter()
        .find_map(|(prefix, suffix, key)| {
            Some((
                key,
                lower
                    .strip_prefix(prefix)?
                    .strip_suffix(suffix)?
                    .parse::<u32>()
                    .ok()?,
            ))
        }) {
            self.mods.add_flat(key, f64::from(n));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(n) = lower
            .strip_prefix("bear skills convert ")
            .and_then(|v| v.strip_suffix("% of physical damage to fire damage"))
            .and_then(|v| v.parse::<u32>().ok())
        {
            if matches!(
                self.strike.as_ref().and_then(Strike::form),
                Some(attacks::Form::Bear)
            ) {
                self.mods
                    .add_flat("PhysicalDamageConvertToFire", f64::from(n));
                self.out.applied.push((source.into(), line.into()));
            } else {
                self.out.inactive.push((source.into(), line.into()));
            }
            return;
        }
        if self.legacies.record(&lower) {
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(amount) = lower
            .strip_prefix("while not on full life, sacrifice ")
            .and_then(|v| v.strip_suffix("% of maximum mana per second to recover that much life"))
            .and_then(|v| v.parse::<u32>().ok())
        {
            if self.conditions.contains(&"FullLife") {
                self.out.inactive.push((source.into(), line.into()));
            } else {
                self.mods.add_flat("ManaDegenPercent", f64::from(amount));
                self.pool_bonuses.push(("LifeRecovery", f64::from(amount)));
                self.out.applied.push((source.into(), line.into()));
            }
            return;
        }
        if let Some(active) = projectile::item_modifier(self, source, &lower) {
            let log = if active {
                &mut self.out.applied
            } else {
                &mut self.out.inactive
            };
            log.push((source.into(), line.into()));
            return;
        }
        if lower
            .strip_prefix("gain ")
            .and_then(|v| v.strip_suffix(" rage on hit"))
            .is_some_and(|v| v.parse::<u32>().is_ok())
        {
            self.mods.add_flat("CanGainRage", 1.);
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some((prevented, lost)) = lower
            .strip_prefix("when taking damage from hits, ")
            .and_then(|s| {
                s.strip_suffix("% of life loss prevented this way is lost over 4 seconds")
            })
            .and_then(|s| s.split_once("% of life loss is prevented, then "))
            && let (Ok(prevented), Ok(lost)) = (prevented.parse::<u32>(), lost.parse::<u32>())
        {
            self.mods
                .add_flat("LifeLossPrevented", f64::from(prevented));
            self.mods.add_flat("LifeLossLost", f64::from(lost));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if (lower.contains("flasks gain ") || lower.starts_with("charms gain "))
            && let Some((key, value, enabled)) = self.flask_generation(&lower)
        {
            if enabled {
                self.mods.add_flat(key, value);
                self.out.applied.push((source.into(), line.into()));
            } else {
                self.out.inactive.push((source.into(), line.into()));
            }
            return;
        }
        if lower.contains("abyssal wasting") && self.wasting.parse(source, line, &lower) {
            return;
        }
        if lower == "presence radius is doubled" {
            // The shared PresenceRadiusDoubledLimit caps all sources at 100% more.
            self.mods.0.entry("PresenceRadiusDoubled").or_default().flat = 1.;
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some((key, cap)) = debuffs::maximum_override(&lower) {
            // ModDB:Override returns the first applicable value, even for zero.
            self.mods
                .0
                .entry(key)
                .or_insert_with(|| modifiers::Modifier {
                    flat: f64::from(cap),
                    ..Default::default()
                });
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some((key, value)) = debuffs::presence_modifier(&lower) {
            self.mods.add_flat(key, value);
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some((n, key)) = [
            (
                "gain ",
                "% of damage as fire damage per 1% chance to block",
                "FirePerBlock",
            ),
            (
                "",
                "% increased block chance per 100 total item armour on equipped armour items",
                "BlockPerItemArmour",
            ),
        ]
        .into_iter()
        .find_map(|(prefix, suffix, key)| {
            Some((
                lower
                    .strip_prefix(prefix)?
                    .strip_suffix(suffix)?
                    .parse::<u32>()
                    .ok()?,
                key,
            ))
        }) {
            self.mods.add_flat(key, f64::from(n));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        // ModParser emits a MAX limit, so several Guard sources cannot be added.
        if let Some(amount) = lower
            .strip_prefix("also grants ")
            .and_then(|v| v.strip_suffix(" guard"))
            .and_then(|v| v.parse::<u32>().ok())
        {
            let limit = self.mods.0.entry("GuardAbsorbLimit").or_default();
            limit.flat = limit.flat.max(f64::from(amount));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some((amount, rest)) = lower.split_once("% of physical damage prevented from hits ")
            && let Ok(percent) = amount.parse::<f64>()
            && percent.is_finite()
            && percent >= 0.
        {
            if let Some(seconds) = rest
                .strip_prefix("in the past ")
                .and_then(|v| v.strip_suffix(" seconds is regenerated as life per second"))
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|n| *n > 0)
            {
                self.mods.add_flat(
                    "PreventedPhysicalLifeRecovery",
                    percent * f64::from(seconds),
                );
                self.mods
                    .add_flat("PreventedPhysicalLifeDuration", f64::from(seconds));
                self.out.applied.push((source.into(), line.into()));
                return;
            }
            if rest == "recently is regenerated as energy shield per second" {
                self.mods
                    .add_flat("PreventedPhysicalESRecovery", percent * 4.);
                self.out.applied.push((source.into(), line.into()));
                return;
            }
        }
        if let Some(pct) = lower
            .strip_suffix("% of maximum life taken as chaos damage per second")
            .and_then(|s| s.parse::<u32>().ok())
        {
            self.pool_bonuses.push(("ChaosDegen", f64::from(pct)));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(pct) = lower
            .strip_prefix("lose ")
            .and_then(|v| v.strip_suffix("% of maximum life on kill"))
            .and_then(|s| s.parse::<u32>().ok())
        {
            self.pool_bonuses.push(("LifeOnKill", -f64::from(pct)));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some((amount, pool)) = lower
            .strip_prefix("recover ")
            .and_then(|v| v.split_once("% of "))
            && let Ok(percent) = amount.parse::<u32>()
            && let Some(key) = match pool {
                "maximum life on kill" | "life on kill" => Some("LifeOnKill"),
                "maximum mana on kill" | "mana on kill" => Some("ManaOnKill"),
                "energy shield on kill" => Some("EnergyShieldOnKill"),
                "maximum life when you block" => Some("LifeOnBlock"),
                "your maximum mana when you block" => Some("ManaOnBlock"),
                "energy shield when you block" => Some("EnergyShieldOnBlock"),
                _ => None,
            }
        {
            self.pool_bonuses.push((key, f64::from(percent)));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(amount) = lower
            .strip_prefix("recover energy shield equal to ")
            .or_else(|| lower.strip_prefix("replenishes energy shield by "))
            .and_then(|s| s.strip_suffix("% of armour when you block"))
            .and_then(|s| s.parse::<u32>().ok())
        {
            self.pool_bonuses
                .push(("ArmourAsShieldOnBlock", f64::from(amount)));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some((amount, stat)) = line
            .strip_prefix("Add ")
            .and_then(|v| v.split_once("% of maximum Energy Shield to your "))
            && let Ok(percent) = amount.parse::<u32>()
            && let Some(key) = match stat {
                "Ailment Threshold" => Some("AilmentThreshold"),
                "Stun Threshold" => Some("StunThreshold"),
                "Freeze Threshold" => Some("FreezeThreshold"),
                _ => None,
            }
        {
            self.pool_bonuses.push((key, f64::from(percent)));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some((key, percent)) = lower
            .strip_prefix("gain ")
            .and_then(|s| s.strip_suffix("% of evasion rating as extra ailment threshold"))
            .map(|s| ("EvasionAsAilmentThreshold", s))
            .or_else(|| {
                lower
                    .strip_prefix("regenerate mana equal to ")
                    .and_then(|s| s.strip_suffix("% of maximum life per second"))
                    .map(|s| ("LifeAsManaRegen", s))
            })
            && let Ok(value) = percent.parse::<u32>()
        {
            self.pool_bonuses.push((key, f64::from(value)));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some((n, name)) = line.to_ascii_lowercase().split_once(" to minimum ")
            && let Ok(value) = n.parse::<i32>()
            && let Some(key) = match name {
                "power charge" | "power charges" => Some("PowerChargesMin"),
                "frenzy charge" | "frenzy charges" => Some("FrenzyChargesMin"),
                "endurance charge" | "endurance charges" => Some("EnduranceChargesMin"),
                _ => None,
            }
        {
            self.mods.add_flat(key, f64::from(value));
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        if let Some(cry) = &mut self.infernal
            && let Some((percent, count)) = lower
                .strip_prefix("warcries have ")
                .and_then(|t| t.split_once("% chance to empower "))
            && let Some(count) = count
                .strip_suffix(" additional attacks")
                .or_else(|| count.strip_suffix(" additional attack"))
            && let (Ok(percent), Ok(count)) = (percent.parse(), count.parse())
        {
            cry.extra(percent, count);
            self.out.applied.push((source.into(), line.into()));
            return;
        }
        let mut parsed = game().modifiers(line);
        // Custom Ward conditions do not have examples for every stat in
        // ModCache. Resolve the unqualified stat with the existing parser.
        if parsed.is_none() && lower.ends_with("runic ward") {
            for (suffix, condition) in [
                (" while missing runic ward", "MissingRunicWard"),
                (" while you are missing runic ward", "MissingRunicWard"),
                (" while on low runic ward", "LowRunicWard"),
                (" while you have no runic ward", "NoRunicWard"),
            ] {
                if let Some(base) = lower.strip_suffix(suffix)
                    && let Some((values, scale)) = game().modifiers(base)
                    && values.iter().all(|m| m.condition.is_none())
                {
                    if !self.conditions.contains(&condition) {
                        self.out.inactive.push((source.into(), line.into()));
                        return;
                    }
                    parsed = Some((values, scale));
                    break;
                }
            }
        }
        if let Some((values, scale)) = parsed
            && let Some(index) = items::JEWELLERY.iter().position(|slot| *slot == source)
        {
            for m in values {
                self.jewellery[index].push((m, m.value * scale));
            }
        }
        self.apply_effects(source, Some(line), local, parsed);
    }

    fn energy_socket(&self) -> Option<&meta::Socket> {
        self.cast
            .as_ref()
            .map(|cast| &cast.selected)
            .or_else(|| self.utility.as_ref().map(|(_, selected)| selected))?
            .socket
            .as_ref()
    }
    fn apply_effects(
        &mut self,
        source: &str,
        line: Option<&str>,
        mut local: Option<&mut Mods>,
        parsed: Option<(&'static [EffectMod], f64)>,
    ) {
        let mut handled = false;
        let mut inactive = true;
        let mut marked = false;
        let mut sprint = false;
        if let Some((values, scale)) = parsed {
            handled = true;
            for m in values {
                if let Some((types, negated)) = &m.skill_type {
                    // Each enabled gem reserves independently of the action
                    // selected in Calcs, including item grants and conversions.
                    if matches!(m.stat.as_str(), "ReservationEfficiency" | "Reserved") {
                        self.reservation_modifiers.push((m, scale));
                        inactive = false;
                        continue;
                    }
                    let selected = self
                        .cast
                        .as_ref()
                        .map(|s| &s.selected)
                        .or_else(|| self.strike.as_ref().map(|s| &s.active))
                        .or_else(|| self.utility.as_ref().map(|(_, s)| s));
                    match selected
                        .and_then(|s| s.has_any_type(types))
                        .or_else(|| self.summon.as_ref()?.cast_has_type(types))
                    {
                        Some(on) if on == *negated => continue,
                        Some(_) => (),
                        None => {
                            handled = false;
                            continue;
                        }
                    }
                }
                if m.minimum_supports.is_some_and(|minimum| {
                    minimum
                        .into_iter()
                        .zip(self.out.support_gems)
                        .any(|(need, n)| n < need)
                }) {
                    continue;
                }
                let roll = matches!(m.stat.as_str(), "DodgeRollSpeed" | "DodgeRollDistance");
                if roll
                    && !self
                        .energy_socket()
                        .is_some_and(meta::Socket::uses_dodge_roll)
                {
                    continue;
                }
                // Empowerment also comes from supports applied later in the
                // attack pass. The uptime calculation evaluates this condition.
                if let Some((name, negated)) = &m.condition
                    && m.stat != "EmpoweredIncrease"
                {
                    // Equipment and passives may still prohibit sprinting.
                    if !negated
                        && name.matches(&["Sprinting"])
                        && matches!(
                            m.stat.as_str(),
                            "MovementSpeed"
                                | "Evasion"
                                | "BlockChance"
                                | "StunImmune"
                                | "DoubleEvasionWhileSprinting"
                        )
                    {
                        self.sprint_modifiers.push((m, scale));
                        sprint = true;
                        continue;
                    }
                    // The active Mark is chosen after resolving gem and item grants.
                    if !negated && name.matches(&["EnemyMarked"]) {
                        self.marked_modifiers.push((m, scale));
                        marked = true;
                        continue;
                    }
                    if m.stat == "DamageTakenWhenHit" && !negated && name.matches(&["InDodgeRoll"])
                    {
                        self.roll_mitigation.get_or_insert_default().add(m, scale);
                        inactive &= !name.matches(&self.conditions);
                        continue;
                    }
                    // CalcTriggers assumes continuous rolls for distance and
                    // roll speed only. Costs still use the configured condition.
                    let mut active = name.matches(&self.conditions)
                        || (roll && name.matches(&["DodgeRolledRecently"]));
                    // CalcPerform resolves buffs, loot, flasks and resistances
                    // before CalcDefence establishes conditions from reservation.
                    if !active
                        && name.matches(&["LowLife", "LowMana"])
                        && !m.stat.contains("Resist")
                        && !m.stat.starts_with("Loot")
                        && !m.stat.contains("Flask")
                        && !matches!(m.stat.as_str(), "Onslaught" | "UnholyMight" | "ArcaneSurge")
                    {
                        self.uses_low_pool = true;
                        active = name.matches(&self.low_pools);
                    }
                    if active == *negated {
                        continue;
                    }
                }
                if !m.slots.is_empty() {
                    self.gear.bonuses.push((m, scale));
                    inactive = false;
                    continue;
                }
                if m.arrow && !self.strike.as_ref().is_some_and(Strike::is_arrow) {
                    continue;
                }
                let scale = if let Some(threshold) = &m.threshold {
                    let factor = threshold.multiplier(
                        self.distance,
                        self.nearby_enemies,
                        self.out.buried_blades,
                    );
                    if factor == 0. {
                        continue;
                    }
                    scale * factor
                } else if let Some(ramp) = &m.distance {
                    scale * ramp.factor(self.distance)
                } else {
                    scale
                };
                if m.fire_spell && !self.cast.as_ref().is_some_and(Cast::is_fire_spell) {
                    continue;
                }
                if m.totem
                    && !self.strike.as_ref().is_some_and(Strike::is_totem)
                    && !self.cast.as_ref().is_some_and(Cast::is_totem)
                    && !self
                        .utility
                        .as_ref()
                        .is_some_and(|(u, _)| u.link.is_some() || u.pulse.is_some() || u.meta_totem)
                {
                    continue;
                }
                if matches!(
                    m.stat.as_str(),
                    "MinionDamageAppliesToPlayer"
                        | "MinionAttackSpeedAppliesToPlayer"
                        | "CompanionDamageAppliesToPlayer"
                ) {
                    // CalcOffence uses the largest applicable conversion, not
                    // the sum of independent grants of the same effect.
                    let amount = &mut self.mods.0.entry(&m.stat).or_default().flat;
                    *amount = amount.max(m.value * scale);
                    inactive = false;
                    continue;
                }
                if m.minion {
                    if m.scaling.as_ref().is_some_and(|s| s.by_rage()) {
                        self.scaled.push((m, scale));
                        inactive = false;
                        continue;
                    }
                    self.minion_mods.push((m, scale));
                    if let Some(summon) = &mut self.summon {
                        handled &= summon.apply(m, scale);
                        inactive = false;
                    }
                    continue;
                }
                let was_inactive = inactive;
                inactive = false;
                let key = m.stat.as_str();
                // Integrated Efficiency uses the first matching FLAG value,
                // regardless of how many sources grant that colour's bonus.
                if matches!(
                    key,
                    "SkillDamageIncreasedPerRedSupport"
                        | "SkillSpeedIncreasedPerGreenSupport"
                        | "SkillCritChanceIncreasedPerBlueSupport"
                ) {
                    self.mods
                        .0
                        .entry(key)
                        .or_insert_with(|| modifiers::Modifier {
                            flat: m.value * scale,
                            ..Default::default()
                        });
                    continue;
                }
                if self.weapon
                    && let Some(hand) = self.copied_weapon(source)
                {
                    if attacks::is_local(m) {
                        hand.local.add(m, scale);
                        continue;
                    }
                    if key == "MaximumRage" {
                        hand.local.add(m, scale);
                    }
                }
                if self.weapon && attacks::is_local(m) {
                    if let Some(strike) = &mut self.strike {
                        handled &= strike.local(source, m, scale);
                    } else if self.cast.is_some() || self.utility.is_some() || self.summon.is_some()
                    {
                        // The weapon was parsed, but this action doesn't use
                        // its attack stats. Copied weapons are handled above.
                        inactive = was_inactive;
                    } else {
                        handled = false;
                    }
                    continue;
                }
                if let Some(item) = local.as_deref_mut()
                    && !m.global
                    && m.flags == 0
                    && m.kind != "MORE"
                    && (LOCAL.iter().any(|names| names.contains(&key))
                        || (key == "BlockChance"
                            && self.shield.is_some_and(|v| v > 0.)
                            && source.starts_with("Weapon 2")))
                {
                    item.add(m, scale);
                    continue;
                }
                // An attack can have multiple cries active. Apply the modifier to
                // each independently before filtering it for the attack.
                let mut empowered = false;
                if m.skill_type.is_none() {
                    empowered |= self
                        .infernal
                        .as_mut()
                        .is_some_and(|cry| cry.modifier(m, scale));
                    empowered |= self
                        .ancestral_cry
                        .as_mut()
                        .is_some_and(|cry| cry.modifier(m, scale));
                    empowered |= self
                        .seismic
                        .as_mut()
                        .is_some_and(|cry| cry.modifier(m, scale));
                }
                if m.warcry
                    && !self.cast.as_ref().is_some_and(Cast::is_warcry)
                    && !self.utility.as_ref().is_some_and(|(u, _)| u.warcry_type)
                {
                    handled &= empowered;
                    continue;
                }
                let character = m.flags == 0
                    && match key {
                        "WarcryPower" => matches!(m.kind.as_str(), "BASE" | "INC"),
                        "MinimumWarcryPower" | "WarcryInfinitePower" | "CryWolfMinimumPower" => {
                            m.kind == "BASE"
                        }
                        "ArmourDefense" => m.kind == "MAX",
                        "TotemDuration" => m.kind != "BASE",
                        "EnemyPoiseThreshold" => ailments::applies(m),
                        "CanBeElusive" | "ElusiveCritProtection" => m.kind == "BASE",
                        "ElusiveEffectMinThreshold"
                        | "ReplaceShieldBlock"
                        | "BlockChanceMaxOverride"
                        | "SpellBaseCritChance" => m.kind == "OVERRIDE",
                        "FireResConvertToCold"
                        | "FireResConvertToLightning"
                        | "FireMaxResConvertToCold"
                        | "FireMaxResConvertToLightning"
                        | "EldritchEmpowerment"
                        | "UnaffectedBySlows"
                        | "EternalLife"
                        | "NoInherentManaRegen"
                        | "RageCostBase" => m.kind == "BASE",
                        "ElusiveEffect" => m.kind != "BASE",
                        "LifeLeechRate"
                        | "ManaLeechRate"
                        | "EnergyShieldLeechRate"
                        | "InstantLifeLeech"
                        | "InstantManaLeech"
                        | "InstantEnergyShieldLeech"
                        | "ManaLeechRecoversEnergyShield" => recovery::applies(m),
                        "RageRegen"
                        | "RageRegenPercent"
                        | "RageRecoveryRate"
                        | "RageDegen"
                        | "RageDegenPercent"
                        | "ManaRegenAppliesToRageRegen" => true,
                        "Multiplier:DemonFlameMaximum" => m.kind == "BASE",
                        "ParryDebuffMagnitude"
                        | "ParryRangeNonProj"
                        | "ParryRangeProj"
                        | "DetonationTime"
                        | "MovementSpeedPenalty"
                        | "BlockingMovementPenalty" => m.kind != "BASE",
                        "RageEffect" | "MaximumRage" | "InherentRageLoss" => true,
                        "Onslaught"
                        | "Adrenaline"
                        | "ArcaneSurge"
                        | "UnholyMight"
                        | "ArcaneSurgeLifeRegen" => m.kind == "BASE",
                        "OnslaughtEffect"
                        | "ArcaneSurgeEffect"
                        | "BuffEffectOnSelf"
                        | "FullyBrokenArmourEffect" => m.kind == "INC",
                        "ConsumedPowerChargeEffect"
                        | "ConsumedFrenzyChargeEffect"
                        | "CanArmourBreak"
                        | "ExtraPoints"
                        | "PassivePointsToWeaponSetPoints"
                        | "WeaponSetPassivePoints"
                        | "SpellCritArmourBreak"
                        | "CanArmourBreakBelowZero"
                        | "ArmourBreakAll"
                        | "ArmourBreakCold"
                        | "ArmourBreakLightning"
                        | "ArmourBreakFire"
                        | "TotemElementalResist"
                        | "TotemElementalResistMax"
                        | "TotemSpirit"
                        | "DoubleTotemLimit"
                        | "ActiveTotemLimit"
                        | "ActiveBallistaLimit"
                        | "CanGainRage"
                        | "MinimumRage"
                        | "RageSpellDamage"
                        | "NoRageEffect"
                        | "InherentRageLossDelay"
                        | "InherentRageLossIsPrevented" => m.kind == "BASE",
                        "EnergyConsumeHalfChance"
                        | "MaximumEnergy"
                        | "EnergyGenerated"
                        | "EnergyRefundChance"
                        | "DodgeRollSpeed"
                        | "DodgeRollDistance" => self.energy_socket().is_some(),
                        "CannotDodgeRoll" | "CannotSprint" => m.kind == "BASE",
                        "Nightguard" => matches!(m.kind.as_str(), "BASE" | "INC"),
                        "LowManaPercentage"
                        | "LowLifePercentage"
                        | "GuardMaximumBasedOnEnergyShield"
                        | "NoSpirit" => m.kind == "BASE",
                        "Reserved"
                        | "ManaReserved"
                        | "SpiritReserved"
                        | "LifeReserved"
                        | "CurseEffect"
                        | "AuraMagnitude"
                        | "BannerAuraEffect"
                        | "AuraEffect"
                        | "SkillAuraEffectOnSelf"
                        | "AuraEffectOnSelf"
                        | "SlowEffectOnSelf"
                        | "EffectOfBonusesFromRing 1"
                        | "EffectOfBonusesFromRing 2"
                        | "EffectOfBonusesFromRing 3"
                        | "EffectOfBonusesFromFocus"
                        | "EffectOfBonusesFromWand"
                        | "EffectOfBonusesFromQuiver"
                        | "EffectOfBonusesFromAmulet"
                        | "LootRarity"
                        | "LootQuantity"
                        | "LootQuantityNormalEnemies"
                        | "LootRarityMagicEnemies"
                        | "IncisionEffect"
                        | "MarkEffect"
                        | "BuffEffect"
                        | "ReservationEfficiency"
                        | "ManaReservationEfficiency"
                        | "SpiritReservationEfficiency"
                        | "LifeReservationEfficiency" => m.kind != "BASE",
                        "ExtraLifeReserved"
                        | "MinionFreeSpiritCount"
                        | "TemporaryMinionLimit"
                        | "ActiveSpectreLimit" => m.kind == "BASE",
                        "ActionSpeed" | "MinionRevivalSpeed" => m.kind == "INC",
                        "ChargeDuration"
                        | "PowerChargesDuration"
                        | "FrenzyChargesDuration"
                        | "EnduranceChargesDuration"
                        | "MovementSpeed"
                        | "EnergyShieldRechargeFaster"
                        | "StunThreshold"
                        | "AilmentThreshold"
                        | "FreezeThreshold"
                        | "BlockChance"
                        | "DeflectionRating"
                        | "WardRegen"
                        | "WardRecoveryRate" => true,
                        "FlaskDuration"
                        | "CharmDuration"
                        | "FlaskChargesGained"
                        | "FlaskChargesUsed"
                        | "LifeFlaskChargesGained"
                        | "LifeFlaskChargesUsed"
                        | "ManaFlaskChargesGained"
                        | "ManaFlaskChargesUsed"
                        | "CharmChargesGained"
                        | "CharmChargesUsed"
                        | "FlaskEffect"
                        | "MagicUtilityFlaskEffect"
                        | "CharmEffect"
                        | "MagicCharmEffect"
                        | "FlaskRecoveryRate"
                        | "FlaskLifeRecoveryRate"
                        | "FlaskManaRecoveryRate" => m.kind == "INC",
                        "FlaskLifeRecovery" | "FlaskManaRecovery" => m.kind != "BASE",
                        "CharmLimit"
                        | "FlaskInstantRecovery"
                        | "LifeFlaskInstantRecovery"
                        | "ManaFlaskInstantRecovery"
                        | "LifeFlaskEffectNotRemoved"
                        | "ManaFlaskEffectNotRemoved"
                        | "LifeFlaskAppliesToEnergyShield"
                        | "LifeFlaskDoesNotApply"
                        | "ManaFlaskAppliesToLife"
                        | "LifeFlaskRecoveryAppliesToWard"
                        | "GuardFromManaFlaskRecovery"
                        | "GuardFromLifeFlaskRecovery" => m.kind == "BASE",
                        "FireExposureEffect"
                        | "ColdExposureEffect"
                        | "LightningExposureEffect"
                        | "EnemyDamageTaken"
                        | "EnemyColdDamageTaken"
                        | "EnemyBlindEffect"
                        | "WitherEffect" => m.kind == "INC",
                        "SurroundedMinimum" => m.kind == "BASE",
                        "SurroundedArea" | "PresenceArea" | "PresenceRadius" => {
                            matches!(m.kind.as_str(), "INC" | "MORE" | "BASE")
                        }
                        "ExtraExposure"
                        | "EnemyColdResist"
                        | "ExtraFireExposure"
                        | "ExtraColdExposure"
                        | "ExtraLightningExposure"
                        | "FireExposureChance"
                        | "ColdExposureChance"
                        | "LightningExposureChance" => m.kind == "BASE",
                        "WitheredAddsChaosHitDamageTaken"
                        | "DealNoDamageOverTime"
                        | "ShockMax"
                        | "EnemyMarkLimit"
                        | "CurseLimitIsMaximumPowerCharges"
                        | "EnemyCurseLimit"
                        | "BlockEffect"
                        | "WardBypass"
                        | "ArmourESRecoveryCap"
                        | "EvasionESRecoveryCap"
                        | "StunThresholdEnergyShieldPercent"
                        | "StunThresholdManaPercent"
                        | "ESToStunThresholdPercent"
                        | "CannotEvade"
                        | "AlwaysEvade"
                        | "EnemyAccuracyDistancePenalty"
                        | "SelfChillEffectIsReversed"
                        | "EnemyCannotBlockAttacks"
                        | "CannotBlockAttacks"
                        | "CannotBlockSpells"
                        | "ProjectileBlockChance"
                        | "ProjectileSpellBlockChance"
                        | "AllBlockLucky"
                        | "AllBlockUnlucky"
                        | "BlockChanceIsLucky"
                        | "OneLife"
                        | "ChaosInoculation"
                        | "NoMana"
                        | "DoubleEvasionBeforeHit"
                        | "HaveGamblesprint"
                        | "ArmourIncreasedByUncappedFireRes"
                        | "EnergyShieldIncreasedByUncappedColdRes"
                        | "EvasionRatingIncreasedByUncappedLightningRes"
                        | "AilmentThresholdIncreasedByUncappedChaosRes"
                        | "HalfPhysicalReductionCap"
                        | "EnergyShieldElementalDefence"
                        | "ArmourDefencePerShield"
                        | "SelfIgnoreLightningResistance"
                        | "NoElementalResist"
                        | "IgnoreMovementPenalties"
                        | "Blind"
                        | "CannotBeBlinded"
                        | "BlindEffectReversed"
                        | "NoAttributeBonuses"
                        | "NoStrBonusToLife"
                        | "NoDexBonusToAccuracy"
                        | "NoIntBonusToMana"
                        | "DexAccBonusOverride"
                        | "DoubledInherentAttributeBonuses"
                        | "StrengthAsMaximumES"
                        | "CannotHaveES"
                        | "LifeRegenPerMaximumES"
                        | "LifeGainAsWard"
                        | "LifeGainAsEnergyShield"
                        | "LifeConvertToEnergyShield"
                        | "ManaGainAsEnergyShield"
                        | "ManaGainAsArmour"
                        | "EvasionGainAsArmour"
                        | "EnergyShieldRechargeBase"
                        | "HalvesLifeFromStrength"
                        | "EnergyShieldConvertToMana"
                        | "ManaConvertToEnergyShield"
                        | "EnergyShieldCannotBeConverted"
                        | "ArmourConvertToEvasion"
                        | "EvasionConvertToArmour"
                        | "UnluckyEvade"
                        | "DeflectIsLucky"
                        | "NoLifeRegen"
                        | "NoManaRegen"
                        | "NoEnergyShieldRegen"
                        | "NoEnergyShieldRecharge"
                        | "CannotGainLife"
                        | "CannotGainMana"
                        | "CannotGainEnergyShield"
                        | "DamageInsteadReservesLife"
                        | "CannotRecoverLifeOutsideLeech"
                        | "UnaffectedByLifeRegen"
                        | "UnaffectedByManaRegen"
                        | "EnergyShieldRechargeAppliesToLife"
                        | "ZealotsOath"
                        | "ZealotsOathAtFullLife"
                        | "ManaRegenerationRecoversWard"
                        | "EnergyShieldToWard"
                        | "PhysicalDegen"
                        | "FireDegen"
                        | "ColdDegen"
                        | "LightningDegen"
                        | "ChaosDegen"
                        | "LifeDegen"
                        | "ManaDegen"
                        | "EnergyShieldDegen"
                        | "WardDegen"
                        | "LifeDegenPercent"
                        | "ManaDegenPercent"
                        | "EnergyShieldDegenPercent"
                        | "WardDegenPercent"
                        | "SpellBlockChance"
                        | "SpellBlockChanceMax"
                        | "BlockChanceMax"
                        | "EvasionGainAsDeflection"
                        | "ArmourGainAsDeflection"
                        | "DeflectEffect"
                        | "PhysicalDamageReduction"
                        | "WardRegenPercent"
                        | "PowerChargesMax"
                        | "FrenzyChargesMax"
                        | "EnduranceChargesMax" => m.kind == "BASE",
                        k if defence::accepts(k, &m.kind) => true,
                        k if ehp::accepts(k, &m.kind) => true,
                        k if k.ends_with("EnergyShieldBypass")
                            || k.ends_with("DamageTakenFromManaBeforeLife") =>
                        {
                            m.kind == "BASE"
                        }
                        // ModCache also emits one entry for each individual attribute.
                        "All" | "DexInt" | "StrInt" | "StrDex" => continue,
                        "Str" | "Dex" | "Int" | "Life" | "Mana" | "Spirit" | "Armour"
                        | "Evasion" | "EnergyShield" | "Ward" | "ArmourAndEvasion"
                        | "FireResist" | "ColdResist" | "LightningResist" | "ChaosResist"
                        | "ElementalResist" | "LifeRegen" | "ManaRegen" | "EnergyShieldRegen" => {
                            true
                        }
                        "EvadeChance" => true,
                        "MeleeEvasion"
                        | "ProjectileEvasion"
                        | "MeleeEvadeChance"
                        | "ProjectileEvadeChance"
                        | "SpellEvadeChance"
                        | "Defences"
                        | "ConsecratedGroundEffect"
                        | "LifeRecoveryRate"
                        | "ManaRecoveryRate"
                        | "EnergyShieldRecoveryRate"
                        | "EnergyShieldRecharge" => m.kind != "BASE",
                        "FireResistMax"
                        | "ColdResistMax"
                        | "LightningResistMax"
                        | "ChaosResistMax"
                        | "ElementalResistMax"
                        | "LifeRegenPercent"
                        | "ManaRegenPercent"
                        | "EnergyShieldRegenPercent" => m.kind == "BASE",
                        _ => false,
                    };
                let periodic = self
                    .cast
                    .as_ref()
                    .and_then(Cast::periodic)
                    .or_else(|| self.strike.as_ref().and_then(Strike::periodic))
                    .is_some_and(|dot| {
                        (!m.attack_keyword
                            || self.strike.is_some()
                            || self.cast.as_ref().is_some_and(Cast::is_attack))
                            && dot.applies(m)
                    });
                if periodic {
                    self.periodic.push((m, scale));
                }
                if character
                    || self.summon.as_ref().is_some_and(|s| s.cast_modifier(m))
                    || self.strike.as_ref().is_some_and(|s| s.applies(m))
                    || self.utility.as_ref().is_some_and(|(u, _)| u.applies(m))
                    || self.cast.as_ref().is_some_and(|c| c.applies(m))
                {
                    if m.scaling.is_none() {
                        if key.ends_with("EnergyShieldRecoup") {
                            self.shield_recoup
                                .entry(source.to_owned())
                                .or_default()
                                .entry(key)
                                .or_insert(m.value * scale);
                        }
                        self.mods.add(m, scale);
                    } else if (matches!(key, "Str" | "Dex" | "Int") || key.ends_with("ChargesMax"))
                        && !m.scaling.as_ref().is_some_and(|scale| scale.by_level())
                    {
                        // These are inputs to scaling, so a second pass would be circular.
                        handled = false;
                    } else {
                        self.scaled.push((m, scale));
                    }
                } else if !periodic && !empowered {
                    // A utility action or summon cast has no player hit.
                    // Minion bonuses, copied weapons and applicable cast speed
                    // have already been handled above. Keep unknown actions partial.
                    let hit = self.strike.is_some() || self.cast.is_some();
                    let non_hit = !hit && (self.utility.is_some() || self.summon.is_some());
                    // Cooldown recovery has no timer to modify on a direct hit
                    // without an innate or support-added cooldown. Trigger and
                    // proxy actions can have separate timers of their own.
                    let no_cooldown = key == "CooldownRecovery"
                        && m.flags == 0
                        && matches!(m.kind.as_str(), "INC" | "MORE")
                        && (self.cast.as_ref().is_some_and(Cast::directly_used)
                            || self.strike.as_ref().is_some_and(Strike::direct_attack));
                    // Skill Speed emits separate speed, warcry and placement
                    // modifiers. An unused component does not invalidate the rest.
                    if no_cooldown
                        || (damage::hit_modifier(m)
                            && ((hit && m.flags != 0)
                                || (non_hit && !m.totem && (key != "Speed" || m.flags != 0))))
                        // A persistent summon may have no timed player cast.
                        // Unused player speed never modifies the creature.
                        || (key == "Speed" && non_hit && self.summon.is_some() && !m.totem)
                        || (matches!(key, "WarcrySpeed" | "TotemPlacementSpeed")
                            && (hit || non_hit))
                    {
                        inactive = was_inactive;
                    } else {
                        handled = false;
                    }
                }
            }
        }
        let Some(line) = line else { return };
        let log = if handled && inactive && sprint {
            &mut self.sprint_lines
        } else if handled && inactive && marked {
            &mut self.marked_lines
        } else if handled && inactive {
            &mut self.out.inactive
        } else if handled {
            &mut self.out.applied
        } else {
            &mut self.out.omitted
        };
        log.push((source.into(), line.into()));
    }

    fn item(&mut self, b: &Build, slot: &str, raw: &str) {
        let mut lines = item_lines(raw);
        let name = lines.next().unwrap_or_default();
        let mut requirements = requirements::ItemRequirements::default();
        let base = items::armour(raw);
        let sceptre = game()
            .skills
            .sceptres
            .get(name)
            .filter(|_| slot.starts_with("Weapon "));
        // Only martial bases have weaponData. Unqualified critical
        // damage on caster items remains global in Item:BuildModList.
        self.weapon = slot.starts_with("Weapon ") && game().skills.weapons.contains_key(name);
        if base.is_none() && matches!(slot, "Helmet" | "Gloves" | "Boots" | "Body Armour") {
            self.out.omitted.push((slot.into(), name.into()));
        }
        if let Some(a) = base {
            self.mods.add_flat("ArmourMovementPenalty", a.penalty);
            if slot.starts_with("Weapon 2") && a.block > 0. {
                self.shield = Some(a.block);
            }
        }
        // Item.lua removes this base defence locally, before other gear is
        // summed. The strength-based override is applied later to the player.
        let mut no_local_es = name == "Revered Vestments"
            && raw
                .lines()
                .nth(1)
                .is_some_and(|title| title.trim() == "Geofri's Sanctuary");
        let mut quality = 0.;
        let mut local = Mods::default();
        for line in lines {
            // The socket multiplier in this EnemyModifier has no actor
            // override. CalcPerform evaluates it on the enemy, which has
            // no equipped sockets. The unconditional Soul Core still works.
            if line.starts_with("Hits against you have ")
                && line.ends_with("% reduced Critical Damage Bonus per Socket filled")
            {
                self.out.inactive.push((slot.into(), line.into()));
                continue;
            }
            if line.starts_with("Sockets: ") || line.eq_ignore_ascii_case("Corrupted") {
                continue;
            }
            // The quality property already includes the player's applied quality.
            // Raising the limit must not improve the weapon a second time.
            if slot.starts_with("Weapon 1")
                && let Some(bonus) = line
                    .strip_suffix("% to Maximum Quality")
                    .and_then(|n| n.parse::<u32>().ok())
                && let Some(limit) = game().item_bases.get(name).and_then(|base| base.quality)
            {
                let max = self.out.weapon_quality_limit.get_or_insert(limit);
                *max = max.saturating_add(bonus);
                self.out.applied.push((slot.into(), line.into()));
                continue;
            }
            if base.is_some() && line.eq_ignore_ascii_case("Has no Energy Shield") {
                no_local_es = true;
                self.out.applied.push((slot.into(), line.into()));
                continue;
            }
            if let Some(q) = line.strip_prefix("Quality: ")
                && let Ok(n) = q
                    .trim_start_matches('+')
                    .trim_end_matches('%')
                    .parse::<i32>()
            {
                quality = f64::from(n);
                if let Some(hand) = self.copied_weapon(slot) {
                    hand.quality = quality;
                }
                if let Some(s) = self.strike.as_mut() {
                    s.quality(slot, quality);
                }
                continue;
            }
            // Spear Throw comes from the weapon's default attack list.
            // ModParser leaves this display-only implicit empty.
            if line.eq_ignore_ascii_case("Grants Skill: Spear Throw") {
                self.out.inactive.push((slot.into(), line.into()));
                continue;
            }
            // Strike::selected already obtains this grant from the shield base.
            if slot.starts_with("Weapon 2")
                && line == "Grants Skill: Raise Shield"
                && base.and_then(|a| a.grant.as_deref()) == Some("Raise Shield")
            {
                self.out.applied.push((slot.into(), line.into()));
                continue;
            }
            if slot.starts_with("Weapon ") && line == "Grants Skill: Parry" {
                self.mods.add_flat("CanParry", 1.);
                self.out.applied.push((slot.into(), line.into()));
                continue;
            }
            if let Some(grant) = reservation::Grant::parse(slot, line, name) {
                if grant.aura.is_none()
                    && game().minion_actions(&grant.gem.skill).next().is_none()
                    && !matches!(
                        grant.gem.skill.as_str(),
                        "ArchmagePlayer"
                            | "RunicTemperingPlayer"
                            | "MalicePlayer"
                            | "PinnacleOfPowerPlayer"
                            | "SigilOfPowerPlayer"
                            | "EnfeeblePlayer"
                    )
                    && !grant.disabled(b)
                {
                    self.out.omitted.push((
                        slot.into(),
                        match grant.gem.skill.as_str() {
                            id if game().skills.minions.limits.contains_key(id) => format!(
                                "{}: summon count included, minion damage unavailable for this item grant",
                                grant.gem.name
                            ),
                            _ => format!(
                                "{}: only reservation and linked reservation effects calculated",
                                grant.gem.name
                            ),
                        },
                    ));
                }
                self.granted_skills.push(grant);
                self.out.applied.push((slot.into(), line.into()));
                continue;
            }
            if let Some((gem, _)) = Item::level_grant(line)
                && game().skills.is_spell(&gem.skill)
                && b.socket_groups().any(|group| {
                    use crate::document::attr;
                    attr(group, "source").starts_with("Item:")
                        && attr(group, "slot") == slot
                        && group
                            .get_child("Gem")
                            .is_some_and(|g| attr(g, "skillId") == gem.skill)
                })
            {
                self.out.applied.push((slot.into(), line.into()));
                continue;
            }
            if sceptre.is_some() {
                if line.starts_with("Spirit: ") {
                    continue;
                }
                if let Some((values, scale)) = game().modifiers(line)
                    && let [m] = values
                    && m.stat == "Spirit"
                    && m.flags == 0
                    && !m.global
                    && m.kind != "MORE"
                {
                    local.add(m, scale);
                    self.out.applied.push((slot.into(), line.into()));
                    continue;
                }
            }
            if line
                .strip_prefix("Allocates ")
                .is_some_and(|name| game().notables.contains_key(name))
            {
                self.out.applied.push((slot.into(), line.into()));
                continue;
            }
            // PoB writes already-computed ratings above the actual item mods.
            if line == "--------"
                || line.split_once(": ").is_some_and(|(key, value)| {
                    (matches!(key, "Implicits" | "Item Level" | "LevelReq")
                        || (base.is_some()
                            && matches!(
                                key,
                                "Armour" | "Evasion" | "Energy Shield" | "Ward" | "Runic Ward"
                            )))
                        && value.parse::<u32>().is_ok()
                })
            {
                continue;
            }
            if line.contains("equirement") && requirements.apply(line) {
                self.out.applied.push((slot.into(), line.into()));
                continue;
            }
            if slot == "Gloves"
                && let Some(strike) = &mut self.strike
                && strike.facebreaker(line, b)
            {
                self.out.has_facebreaker_damage |= strike.has_glove_damage();
                self.out.applied.push((slot.into(), line.into()));
                continue;
            }
            if slot == "Amulet" && self.amulet_to_minions {
                self.talisman_bonus(line);
            } else {
                self.apply(slot, line, base.map(|_| &mut local));
            }
        }
        self.requirements.item(slot, raw, name, requirements);
        self.weapon = false;
        if let Some(&spirit) = sceptre {
            self.mods
                .add_flat("Spirit", f64::from(local.get("Spirit").total(spirit)));
        }
        // Item.lua calculates and rounds each local defence before it can
        // contribute to the global pool in CalcDefence.
        if let Some(base) = base {
            if base.block > 0. && slot.starts_with("Weapon 2") {
                self.shield = Some(local.get("BlockChance").value(base.block).floor());
            }
            for (i, names) in LOCAL.iter().enumerate() {
                if i == 2 && no_local_es {
                    continue;
                }
                let rating = round(
                    local.combined(names).value(base.values[i] as f64) * (1. + quality / 100.),
                );
                self.gear.add(slot, i, rating);
                if i < 2
                    && slot.starts_with("Weapon 2")
                    && let Some(s) = self.strike.as_mut()
                {
                    s.shield_values[i] = rating;
                }
            }
        }
    }

    fn finish(mut self, b: &Build, weapon_default: bool) -> Stats {
        let data = game();
        let out = &mut self.out;
        let mut mods = self.mods;
        self.legacies.apply(&mut mods);
        (out.warcry_power, out.warcry_buff_power) = spells::warcry_power(b, &mods);
        self.wasting.apply(
            self.strike.is_some() || self.cast.as_ref().is_some_and(Cast::can_hit),
            out,
            &mut mods,
        );
        // ModDB:ReplaceMod replaces the first matching shield recoup on the
        // same source, retaining the percentages granted by other sources.
        for first in self.shield_recoup.values() {
            if first.keys().any(|k| k.starts_with("Add")) {
                for (stat, amount) in first {
                    if !stat.starts_with("Add") {
                        mods.add_flat(stat, -amount);
                    }
                }
            }
        }
        let level = i32::from(b.level);
        // Per-level rolls can change attributes and charge limits. Apply
        // them before evaluating modifiers which depend on those stats.
        self.scaled.retain(|&(m, factor)| {
            let scale = m.scaling.as_ref().unwrap();
            if !scale.by_level() {
                return true;
            }
            mods.add_scaled(m, scale.value(out, &self.gear, b, m.value * factor));
            false
        });
        let [s, d, i] = b.plan.class().attributes;
        out.attributes = [
            mods.get("Str").total(s),
            mods.get("Dex").total(d),
            mods.get("Int").total(i),
        ];
        out.gear = self.gear.totals();
        out.requirement_factors = self.requirements.factors();
        out.required_attributes = self.requirements.calculate(b, out);
        let armour = self.requirements.armour();
        if armour != 0. {
            mods.add_flat("Armour", armour);
        }
        if let Some(stacks) = b.critical_weakness() {
            mods.add_flat("SelfCritChance", f64::from(stacks));
        }
        out.cannot_sprint = mods.get("CannotSprint").flat > 0.;
        if self.conditions.contains(&"Sprinting") && !out.cannot_sprint {
            // CalcSetup grants this increase independently of sprint-specific gear.
            mods.0.entry("MovementSpeed").or_default().inc += 50.;
            for (m, scale) in self.sprint_modifiers {
                mods.add(m, scale);
            }
            out.applied.extend(self.sprint_lines);
        } else {
            out.inactive.extend(self.sprint_lines);
        }
        // A later modifier can prohibit rolling even with the box checked.
        if let Some(rolling) = self.roll_mitigation
            && mods.get("CannotDodgeRoll").flat == 0.
        {
            out.has_dodge_roll_mitigation = true;
            if b.condition("InDodgeRoll") {
                mods.0.entry("DamageTakenWhenHit").or_default().more *= rolling.more;
            }
        }
        out.eldritch_empowerment = mods.get("EldritchEmpowerment").flat > 0.;
        out.can_be_elusive = mods.get("CanBeElusive").flat > 0.;
        out.passives.extra = mods.get("ExtraPoints").flat as u32;
        out.passives.converted = mods.get("PassivePointsToWeaponSetPoints").flat as u32;
        out.passives.weapon_bonus = mods.get("WeaponSetPassivePoints").flat as u32;
        out.can_armour_break = mods.get("CanArmourBreak").flat > 0.
            || (mods.get("SpellCritArmourBreak").flat > 0. && mods.get("NeverCrit").flat == 0.);
        if out.can_be_elusive && b.condition("Elusive") {
            let max = 100.
                * mods
                    .combined(&["ElusiveEffect", "BuffEffectOnSelf"])
                    .factor();
            let average = (max + mods.get("ElusiveEffectMinThreshold").flat) / 2.;
            let effect = match b.skill_counter("overrideBuffElusive") {
                0 => average,
                value => f64::from(value).min(max),
            };
            out.elusive_effect = Some(effect);
            mods.add_flat(
                "AvoidAllDamageFromHitsChance",
                (15. * (effect / 100.)).floor(),
            );
            mods.0.entry("MovementSpeed").or_default().inc += (30. * (effect / 100.)).floor();
            if mods.get("ElusiveCritProtection").flat > 0. {
                mods.add_flat("ReduceCritExtraDamage", 100.);
            }
        }
        mods.combat_buffs(
            b,
            self.strike.is_none() && !self.cast.as_ref().is_some_and(Cast::is_attack),
        );
        if let Some(summon) = &mut self.summon {
            summon.combat_buffs(b);
        }
        let hollow_palm = self.conditions.contains(&"HollowPalm");
        let grenades = mods.get("GrenadesUseMainHandMartialWeapon").flat > 0.;
        offence::linked_buffs(
            b,
            out,
            &mut mods,
            |id| {
                Strike::selected(
                    b,
                    &self.equipped,
                    Some(Selection::default_attack(id)),
                    false,
                    hollow_palm,
                )
                .is_some_and(|s| s.usable_with_weapon(grenades))
            },
            &self.granted_skills,
            self.summon.as_mut(),
            self.cast
                .as_ref()
                .is_some_and(|cast| !cast.is_attack() && !cast.is_warcry())
                || self.utility.as_ref().is_some_and(|(u, _)| u.roll.spell),
        );
        // Charge Regulation checks held charges, including minimum charges.
        for (i, name) in CHARGE_NAMES.iter().enumerate() {
            let max = mods
                .get(&format!("{name}ChargesMax"))
                .total(data.defence.charges[i]);
            let min = mods.get(&format!("{name}ChargesMin")).total(0);
            let (enabled, count) = b.charge_setting(i);
            let current = if enabled { count.unwrap_or(max) } else { 0 }.max(min.min(max));
            out.max_charges[i] = max;
            out.min_charges[i] = min;
            out.charges[i] = current;
            out.removable_charges[i] = (current - min).max(0);
        }
        if out.removable_charges[0] > 0 {
            out.removable_charges[0] +=
                mods.get("Multiplier:ExtraConsumablePowerCharges").flat as i32;
        }
        reservation::auras(
            b,
            out,
            &mut mods,
            self.summon.as_mut(),
            if self.strike.is_some() || self.cast.as_ref().is_some_and(Cast::is_attack) {
                data.skills.attack_flag
            } else if let Some(cast) = &self.cast {
                cast.flags()
            } else {
                self.utility.as_ref().map_or(0, |(s, _)| s.flags)
            },
            &self.conditions,
            &self.granted_skills,
        );
        damage::random_element(&mut mods, b);
        if let Some(strike) = &self.strike {
            strike.apply_form(&mut mods, level);
        }
        let selected = self
            .cast
            .as_ref()
            .map(|s| &s.selected)
            .or_else(|| self.strike.as_ref().map(|s| &s.active))
            .or_else(|| self.utility.as_ref().map(|(_, s)| s));
        if let Some((limit, count)) = Selection::totem_counts(selected, b, &mods, out) {
            out.active_totem_limit = Some(limit);
            out.totems_summoned = count;
        }
        self.scaled.retain(|&(m, scale)| {
            let scaling = m.scaling.as_ref().unwrap();
            if scaling.needs_defence()
                || scaling.by_life()
                || scaling.by_spirit()
                || scaling.by_rage()
            {
                return true;
            }
            let mut value = scaling.value(out, &self.gear, b, m.value * scale);
            if let Some(cap) = scaling.recent_poison_cap() {
                value = value.min((cap - out.recent_poison_duration).max(0.));
                out.recent_poison_duration += value;
            }
            mods.add_scaled(m, value);
            false
        });
        reservation::remnants(b, out, &mut mods, selected);
        if out.hazard_rearm_chance > 0. {
            // CalcOffence scales expected activations, not the initial hit.
            mods.0.entry("DPS").or_default().more *= 1. + out.hazard_rearm_chance / 100.;
        }
        // Resolve Rage after modifiers to its effect (including per-blade
        // increases), before Rage-dependent ratings and regeneration.
        if self
            .scaled
            .iter()
            .any(|(m, _)| m.scaling.as_ref().is_some_and(|s| s.by_rage()))
        {
            out.rage = rage::player(b, &mods);
        }
        let life_per_str = if mods.get("HalvesLifeFromStrength").flat > 0. {
            1.
        } else {
            2.
        };
        let base_life = f64::from(16 + level * data.life_per_level)
            + life_per_str
                * mods.inherent_multiplier("NoStrBonusToLife")
                * f64::from(out.attributes[0])
            + mods.get("Life").flat;
        let ci = mods.get("ChaosInoculation").flat > 0.;
        let one_life = ci || mods.get("OneLife").flat > 0.;
        let life_to_es = mods.get("LifeConvertToEnergyShield").flat.min(100.);
        out.life = if one_life {
            1
        } else {
            round(base_life * (1. - life_to_es / 100.) * mods.get("Life").factor()).max(1.) as i32
        };
        // Beidat's passives read maximum life before reservation. Their
        // grants must precede Spirit-dependent modifiers and ES conversion.
        self.scaled.retain(|&(m, scale)| {
            let scaling = m.scaling.as_ref().unwrap();
            if !scaling.by_life() {
                return true;
            }
            mods.add_scaled(m, scaling.value(out, &self.gear, b, m.value * scale));
            false
        });
        out.spirit = if mods.get("NoSpirit").flat > 0. {
            0
        } else {
            mods.get("Spirit").total(0).max(1)
        };
        self.scaled.retain(|&(m, scale)| {
            let scaling = m.scaling.as_ref().unwrap();
            if scaling.needs_defence() {
                return true;
            }
            if m.minion {
                let factor = scaling.value(out, &self.gear, b, scale);
                self.minion_mods.push((m, factor));
                if let Some(summon) = &mut self.summon {
                    summon.apply(m, factor);
                }
                return false;
            }
            mods.add_scaled(m, scaling.value(out, &self.gear, b, m.value * scale));
            false
        });
        // Both sources share EvasionDoubledLimit in ModStore.
        if mods.get("DoubleEvasionWhileSprinting").flat > 0.
            || (mods.get("DoubleEvasionBeforeHit").flat > 0.
                && !self.conditions.contains(&"BeenHitRecently"))
        {
            mods.0.entry("Evasion").or_default().more *= 2.;
        }
        out.gamblesprint = mods.get("HaveGamblesprint").flat > 0.;
        if out.gamblesprint {
            mods.0.entry("MovementSpeed").or_default().inc += f64::from(b.gamblesprint_speed());
        }
        out.uses_current_shield = mods.get("EnergyShieldElementalDefence").flat > 0.
            || mods.get("ArmourDefencePerShield").flat > 0.;
        let mut armour_bonus = mods.get("ArmourDefense").flat;
        if out.uses_current_shield {
            let current = f64::from(b.current_shield_percent());
            if mods.get("ArmourDefencePerShield").flat > 0. {
                armour_bonus = armour_bonus.max(current);
            }
            if mods.get("EnergyShieldElementalDefence").flat > 0. {
                mods.add_flat("EnergyShieldAppliesToElementalDamageTaken", current);
            }
        }
        if armour_bonus > 0. {
            mods.0.entry("ArmourDefense").or_default().flat = armour_bonus;
        }
        out.armour_defence = (armour_bonus > 0.).then_some(100. + armour_bonus);
        if mods.get("DoubleStunBuildup").flat > 0. {
            mods.0.entry("EnemyHeavyStunBuildup").or_default().more *= 2.;
        }
        if self.conditions.contains(&"OnConsecratedGround") {
            let effect = 1. + mods.get("ConsecratedGroundEffect").inc / 100.;
            mods.add_flat("LifeRegenPercent", 5. * effect);
            mods.0.entry("CurseEffectOnSelf").or_default().inc -= 50. * effect;
        }
        debuffs::player_ailments(b, &self.conditions, &mut mods);
        let in_presence = debuffs::presence(b, out, &mut mods);
        out.loot.rarity = mods.get("LootRarity").inc;
        out.loot.quantity = mods.get("LootQuantity").inc;
        out.charge_duration = CHARGE_NAMES.map(|name| {
            (mods
                .combined(&["ChargeDuration", &format!("{name}ChargesDuration")])
                .factor()
                * (15. + mods.get("ChargeDuration").flat))
                .floor()
        });
        if mods.get("IgnoreMovementPenalties").flat == 0. {
            mods.add_flat("MovementSpeed", -mods.get("ArmourMovementPenalty").flat);
        }
        if mods.get("Blind").flat > 0. && mods.get("CannotBeBlinded").flat == 0. {
            let factor = if mods.get("BlindEffectReversed").flat > 0. {
                1.2
            } else {
                0.8
            };
            for key in ["Accuracy", "Evasion"] {
                mods.0.entry(key).or_default().more *= factor;
            }
        }
        // CalcDefence converts base ratings first. Only the destination's
        // increases and multipliers scale a converted amount.
        let base_mana = f64::from(30 + level * data.mana_per_level)
            + 2. * mods.inherent_multiplier("NoIntBonusToMana") * f64::from(out.attributes[2])
            + mods.get("Mana").flat;
        game().skills.demon.apply(
            b,
            out,
            &mut mods,
            self.cast.as_ref().is_some_and(|c| !c.is_attack()) || self.utility.is_some(),
        );
        // Coal Stoker copies Fire-specific modifiers before the campaign
        // penalty and shared elemental bonuses enter the resistance totals.
        for (kind, key, max_key) in [
            ("Cold", "ColdResist", "ColdResistMax"),
            ("Lightning", "LightningResist", "LightningResistMax"),
        ] {
            let share = mods.get(&format!("FireResConvertTo{kind}")).flat / 100.;
            if share != 0. {
                let fire = mods.get("FireResist");
                let target = mods.0.entry(key).or_default();
                target.flat += fire.flat * share;
                target.inc += fire.inc * share;
                target.more *= 1. + (fire.more - 1.) * share;
            }
            let max_share = mods.get(&format!("FireMaxResConvertTo{kind}")).flat / 100.;
            if max_share != 0. {
                mods.add_flat(max_key, mods.get("FireResistMax").flat * max_share);
            }
        }
        for (i, name) in ["FireResist", "ColdResist", "LightningResist", "ChaosResist"]
            .iter()
            .enumerate()
        {
            let (r, penalty, extra) = if i == 3 {
                (mods.get(name), 0, 0.)
            } else {
                (
                    mods.combined(&[name, "ElementalResist"]),
                    b.penalty(),
                    mods.get("ElementalResistMax").flat,
                )
            };
            let total = if i != 3 && mods.get("NoElementalResist").flat > 0. {
                0
            } else {
                ((r.flat + penalty as f64) * r.factor().max(0.)) as i32
            };
            let cap = (data.resist_max as f64 + extra + mods.get(&format!("{name}Max")).flat)
                .min(90.) as i32;
            out.resist_totals[i] = total;
            out.resistances[i] = total.min(cap).max(-200);
            out.overcap[i] = total.saturating_sub(cap).max(0);
            out.missing[i] = (cap - out.resistances[i]).max(0);
        }
        // These flags each apply once. The source is the uncapped
        // resistance after penalties, including any negative value.
        for (index, flag, key) in [
            (0, "ArmourIncreasedByUncappedFireRes", "Armour"),
            (1, "EnergyShieldIncreasedByUncappedColdRes", "EnergyShield"),
            (2, "EvasionRatingIncreasedByUncappedLightningRes", "Evasion"),
            (
                3,
                "AilmentThresholdIncreasedByUncappedChaosRes",
                "AilmentThreshold",
            ),
        ] {
            if mods.get(flag).flat > 0. {
                mods.0.entry(key).or_default().inc += f64::from(out.resist_totals[index]);
            }
        }
        let block_inc = mods.get("BlockPerItemArmour").flat * (out.gear[0] / 100.).floor();
        if block_inc > 0. {
            mods.0.entry("BlockChance").or_default().inc += block_inc;
        }
        let mut ratings = std::array::from_fn::<_, 4, _>(|i| {
            if i < 2 {
                mods.combined(&[DEFENCES[i], "Defences", "ArmourAndEvasion"])
            } else {
                mods.combined(&[DEFENCES[i], "Defences"])
            }
        });
        if mods.get("EnergyShieldToWard").flat > 0. {
            ratings[3].inc += mods.get("EnergyShield").inc;
        }
        let mut bases = ratings.map(|r| r.flat);
        bases[1] += f64::from(data.base_evasion);
        let fraction = |key: &str| mods.get(key).flat.clamp(0., 100.) / 100.;
        let es_conversion = if mods.get("EnergyShieldCannotBeConverted").flat > 0. {
            0.
        } else {
            fraction("EnergyShieldConvertToMana")
        };
        let convert = |base: &mut [f64; 4]| {
            let armour = base[0] * fraction("ArmourConvertToEvasion");
            base[0] -= armour;
            base[1] += armour;
            let evasion = base[1] * fraction("EvasionConvertToArmour");
            base[0] += evasion + base[1] * mods.get("EvasionGainAsArmour").flat / 100.;
            base[1] -= evasion;
        };
        convert(&mut bases);
        let gear = self.gear.scaled(&ratings, &mods, |base| {
            convert(base);
            base[2] *= 1. - es_conversion;
        });
        let total_es = mods.get("EnergyShieldTotal").flat;
        let overridden_es = mods
            .0
            .get("StrengthAsMaximumES")
            .map(|m| round(f64::from(out.attributes[0]) * m.flat / 100.));
        // Gear already lost its converted portion in the per-slot pass.
        // Both sources contribute mana, but only global ES remains in bases.
        let global_to_mana = (bases[2] + overridden_es.unwrap_or_default()) * es_conversion;
        let to_mana = out.gear[2] * es_conversion + global_to_mana;
        let to_es = fraction("ManaConvertToEnergyShield");
        let life_source = if one_life { 1. } else { base_life };
        let mana_source = if mods.get("NoMana").flat > 0. {
            0.
        } else {
            base_mana + to_mana
        };
        bases[2] +=
            round(life_source * (life_to_es + mods.get("LifeGainAsEnergyShield").flat) / 100.)
                + round(
                    mana_source * (to_es * 100. + mods.get("ManaGainAsEnergyShield").flat) / 100.,
                )
                - global_to_mana;
        bases[3] += round(life_source * mods.get("LifeGainAsWard").flat / 100.);
        bases[0] += round(mana_source * mods.get("ManaGainAsArmour").flat / 100.);
        out.mana = if mods.get("NoMana").flat > 0. {
            0
        } else {
            round(
                (base_mana * (1. - to_es) + to_mana) * mods.get("Mana").factor()
                    + total_es * es_conversion,
            )
            .max(1.) as i32
        };
        if b.condition("UnholyMight")
            || mods.get("UnholyMight").flat > 0.
            || mods.get("NecromanticConduit").flat > 0.
        {
            mods.add_flat(
                "DamageGainAsChaos",
                mods.unholy_might(out.mana) * mods.get("BuffEffectOnSelf").factor(),
            );
        }
        let totals = [0., 0., total_es * (1. - es_conversion), 0.];
        [out.armour, out.evasion, out.energy_shield, out.ward] = std::array::from_fn(|i| {
            round(gear[i] + ratings[i].scale_defence(bases[i]) + totals[i]).max(0.) as i32
        });
        out.maximum_energy_shield = overridden_es.map_or(out.energy_shield, |v| v as i32);
        out.energy_shield = if mods.get("CannotHaveES").flat > 0. {
            0
        } else {
            out.maximum_energy_shield
        };
        let regen = mods.get("LifeRegenPerMaximumES").flat;
        if regen != 0. {
            mods.add_flat("LifeRegen", regen * f64::from(out.maximum_energy_shield));
        }
        // PercentStat rounds each source up before summing it with other modifiers.
        for (stat, percent) in self.pool_bonuses {
            let pool = match stat {
                "LifeOnKill" | "LifeOnBlock" | "ChaosDegen" | "LifeAsManaRegen" => out.life,
                "EvasionAsAilmentThreshold" => out.evasion,
                name if damage::KEYS.iter().flatten().any(|k| *k == name) => out.life,
                "ManaOnKill" | "ManaOnBlock" | "LifeRecovery" => out.mana,
                "ArmourAsShieldOnBlock" => out.armour,
                _ => out.energy_shield,
            };
            let stat = match stat {
                "ArmourAsShieldOnBlock" => "EnergyShieldOnBlock",
                "LifeAsManaRegen" => "ManaRegen",
                "EvasionAsAilmentThreshold" => "AilmentThreshold",
                _ => stat,
            };
            mods.add_flat(stat, (f64::from(pool) * (percent / 100.)).ceil());
        }
        if !self.cast.as_ref().is_some_and(Cast::has_decay) {
            let decay = decay::aggregate(b, &mods, out, None);
            if decay.total != 0. || decay.removed != 0. || decay.uptime != 0. {
                out.secondary_decay = Some(decay);
            }
        }
        let selected_id = selected_skill_id(b, selected)
            .filter(|_| out.disabled_reservation.is_none())
            .map(|id| reservation::displayed_action(b, id));
        if let Some(id) = selected_id {
            minions::selected_limits(id, selected, out, &mods);
            out.minion_revival_time = minions::revival_time(id, &mods);
            reservation::skill_effect(id, &mods, out);
        }
        reservation::calculate(
            b,
            out,
            &mut mods,
            &self.granted_skills,
            selected_id,
            &self.reservation_modifiers,
            &self.equipped,
        );
        out.flasks.finish_life_recovery(&mods);
        if self.cast.as_ref().is_some_and(Cast::uses_thorns) {
            mods.0.entry("Damage").or_default().inc += mods.get("Thornskin").flat;
        }
        if let Some(bonus) = mods.0.get("Mysticism")
            && self.conditions.contains(&"FullEnergyShield")
        {
            let effect =
                (15. * (1. + (mods.get("BuffEffectOnSelf").inc + bonus.flat) / 100.)).floor();
            if self
                .cast
                .as_ref()
                .is_some_and(|s| s.flags() & data.skills.spell_flag != 0)
            {
                mods.0.entry("Damage").or_default().more *= 1. + effect / 100.;
            }
            if selected_id.is_some_and(|id| {
                data.skills
                    .action_types
                    .get(id)
                    .is_some_and(|types| types.contains(&data.skills.spell_type))
            }) {
                mods.add_flat("SpellCostESInsteadOfMana", 1.);
            }
        }
        if out.marks.is_empty() {
            out.inactive.extend(self.marked_lines);
        } else {
            out.applied.extend(self.marked_lines);
            for (m, scale) in self.marked_modifiers {
                mods.add(m, scale);
            }
        }
        let low_life = out.life_reservation.low(
            out.life,
            reservation::low_threshold(&mods, "LowLifePercentage"),
        );
        if (low_life || b.condition("LowLife"))
            && (self.strike.is_some() || self.cast.as_ref().is_some_and(Cast::is_attack))
        {
            mods.0.entry("Damage").or_default().inc += mods.get("Direstrike").flat;
        }
        if low_life {
            mods.add_flat("ReservedLowLife", 1.);
        }
        // Reservation conversion, efficiency and rounding require the final
        // pools. Replay the selected action once only if a modifier needs it.
        // Keep the explicit configuration separate for LifeRecoverable.
        if self.uses_low_pool && self.low_pools.is_empty() {
            let mut low = Vec::new();
            if low_life && !b.condition("LowLife") {
                low.push("LowLife");
            }
            if out.mana_reservation.low(
                out.mana,
                reservation::low_threshold(&mods, "LowManaPercentage"),
            ) && !b.condition("LowMana")
            {
                low.push("LowMana");
            }
            if !low.is_empty() {
                let action = self
                    .cast
                    .map(|cast| cast.selected)
                    .or_else(|| self.strike.map(|strike| strike.active))
                    .or_else(|| self.utility.map(|(_, action)| action));
                return b
                    .prepare(action, weapon_default, b.weapon_set(), low)
                    .finish(b, weapon_default);
            }
        }
        debuffs::enemy_recovery(out, &mut mods, in_presence);
        // Recovery includes regeneration modifiers supplied by reservations.
        out.rage = rage::player(b, &mods);
        if let Some(rage) = out.rage {
            let loss = mods.get("BerserkLifeLossPerRage").flat * rage.current;
            if loss > 0. {
                mods.add_flat("LifeDegenPercent", loss);
            }
        }
        if b.fully_broken() {
            mods.add_flat(
                "BrokenArmourTaken",
                25. * (1. + mods.get("FullyBrokenArmourEffect").inc / 100.),
            );
        }
        if let Some(action) = selected {
            action.commiserate(b, &mut mods);
        }
        let mut effects = Mods::default();
        if b.condition("EnemyShocked") || b.condition("EnemyChilled") {
            if let Some(cast) = &self.cast {
                cast.ailment_effects(&mods, &mut effects);
                cast.selected.support_magnitude(&mut effects);
            }
            if let Some(strike) = &self.strike {
                strike.ailment_effects(&mods, &mut effects);
                strike.active.support_magnitude(&mut effects);
            }
        }
        debuffs::calculate(b, out, &mut mods, &effects);
        // A parry skill reports its own range and debuff modifier even
        // while ParryActive is off. Only an active debuff changes damage.
        if let Some(action) = selected {
            let skills = &game().skills;
            if action.id == "ParryPlayer" {
                let [melee, projectile] = skills.parry.range;
                out.parry_range = Some([
                    melee * mods.get("ParryRangeNonProj").factor(),
                    projectile * mods.get("ParryRangeProj").factor(),
                ]);
            }
            let magnitude = mods.get("ParryDebuffMagnitude").factor();
            if magnitude != 1. && skills.parry.sources.contains(&action.id) {
                out.parry_magnitude = Some(magnitude);
            }
        }
        if b.condition("ParryActive") {
            let rules = &game().skills;
            use crate::document::attr;
            let grant = self
                .strike
                .as_ref()
                .and_then(Strike::parry_grant)
                .or_else(|| (mods.get("CanParry").flat > 0.).then_some("ParryPlayer"));
            // CalcSetup recreates the gem of a granted default attack while
            // retaining its socket group's enabled state on import.
            let mut implicit = grant.is_some();
            let enabled = b.socket_groups().any(|group| {
                let Some(gem) = group.get_child("Gem") else {
                    return false;
                };
                let id = attr(gem, "skillId");
                if Some(id) == grant {
                    implicit = false;
                    return attr(group, "enabled") != "false";
                }
                attr(group, "enabled") != "false"
                    && attr(gem, "enabled") != "false"
                    && rules.parry.sources.iter().any(|s| s == id)
            }) || implicit;
            if enabled {
                out.parry_effect =
                    (rules.parry.effect * mods.get("ParryDebuffMagnitude").factor()).floor();
                if let Some(strike) = &mut self.strike {
                    strike.enemy.parry(out.parry_effect);
                }
                if let Some(cast) = self.cast.as_mut().filter(|c| c.is_attack()) {
                    cast.enemy.parry(out.parry_effect);
                }
                if let Some(summon) = &mut self.summon {
                    summon.parry(out.parry_effect);
                }
            }
        }
        for (target, minion) in [
            (self.cast.as_mut().map(|s| &mut s.enemy), false),
            (self.strike.as_mut().map(|s| &mut s.enemy), false),
            (self.summon.as_mut().map(|s| &mut s.enemy), true),
        ] {
            if let Some(enemy) = target {
                for (target, amount) in enemy.targets.iter_mut().zip(out.exposure) {
                    target.resistance -= amount;
                }
                enemy.crushed |= mods.get("CrushOnHit").flat > 0.;
                enemy.break_armour(b, &mods);
                if !out.curses.is_empty() {
                    enemy.apply_curses(&mods);
                }
                enemy.bleed_chance += mods.get("IncisionBleedChance").flat;
                enemy.extra_bleed_damage |= mods.get("AggravateBleed").flat > 0.;
                enemy.apply_debuffs(out, &mods, minion);
                if in_presence {
                    let elemental = mods.get("EnemyElementalResistInPresence").flat;
                    for (i, key) in [
                        "EnemyFireResistInPresence",
                        "EnemyColdResistInPresence",
                        "EnemyLightningResistInPresence",
                        "EnemyChaosResistInPresence",
                    ]
                    .iter()
                    .enumerate()
                    {
                        let target = &mut enemy.targets[i];
                        target.resistance = (target.resistance
                            + mods.get(key).flat
                            + if i < 3 { elemental } else { 0. })
                        .clamp(-200., 75.);
                    }
                    if mods.get("ZeroElementalResistInPresence").flat > 0. {
                        for target in &mut enemy.targets[..3] {
                            target.resistance = 0.;
                        }
                    } else if mods.get("MatchLightningResistInPresence").flat > 0. {
                        enemy.targets[2].resistance = f64::from(out.resistances[2].min(75));
                    }
                }
            }
        }
        if (mods.get("TakenFromCompanionBeforeYou").flat > 0.
            || mods.get("TakenFromCompanionBeforeYouFromDeflected").flat > 0.)
            && b.config("TotalCompanionLife", "number").is_none()
        {
            let life = minions::Summon::ally_life(b, false, out, &mods, &self.minion_mods);
            mods.add_flat("TotalCompanionLife", life);
        }
        if mods.get("TakenFromSpectresBeforeYou").flat > 0.
            && b.config("TotalSpectreLife", "number").is_none()
        {
            let life = minions::Summon::ally_life(b, true, out, &mods, &self.minion_mods);
            mods.add_flat("TotalSpectreLife", life);
        }
        out.totem_resists = TotemResists::calculate(&mods);
        out.defence = Defence::calculate(b, out, &mods, self.shield.unwrap_or_default(), base_life);
        // Auxiliary cries have their own warcry speed and cooldown, but use
        // the actor's final action speed, including chill and slow immunity.
        out.ancestral_cry = self
            .ancestral_cry
            .and_then(|cry| cry.timing(b, out.defence.action_speed));
        out.seismic = self
            .seismic
            .and_then(|cry| cry.timing(b, out.defence.action_speed));
        for (m, scale) in self.scaled {
            let scaling = m.scaling.as_ref().unwrap();
            mods.add_scaled(m, scaling.value(out, &self.gear, b, m.value * scale));
        }
        let block = out.defence.block.floor();
        let gain = mods.get("FirePerBlock").flat;
        if gain != 0. {
            mods.add_flat("DamageGainAsFire", gain * block);
        }
        recovery::regeneration(b, out, &mods);
        out.defence.build_dot = ehp::build_dot(out, &mods);
        out.defence.incoming_dot = ehp::incoming_dot(b, out, &mods);
        let mut periodic_mods = Mods::default();
        for (m, scale) in self.periodic {
            let base = m.value * scale;
            periodic_mods.add_scaled(
                m,
                m.scaling
                    .as_ref()
                    .map_or(base, |s| s.value(out, &self.gear, b, base)),
            );
        }
        if let Some(mut summon) = self.summon {
            summon.resolve_grant(b, out, &self.granted_skills);
            let primary = self.cast.is_none() && self.strike.is_none() && self.utility.is_none();
            summon.calculate_main(out, &mods, primary);
        }
        if self.cast.is_some() || self.strike.is_some() {
            let attack = self.strike.is_some() || self.cast.as_ref().is_some_and(Cast::is_attack);
            if attack && self.conditions.contains(&"CritRecently") {
                mods.add_flat("DamageGainAsFire", mods.get("BlazingCriticalBuff").flat);
            }
            minions::apply_to_player(&mut mods, attack, &self.conditions, &self.minion_mods);
        }
        if self.strike.is_none()
            && self.cast.is_none()
            && (self.utility.is_some() || out.minion.is_some())
        {
            recovery::non_hit(
                out,
                &mods,
                self.utility
                    .as_ref()
                    .is_some_and(|(skill, _)| skill.meta_totem),
            );
        }
        // CalcOffence also emits a threshold for zero-damage actions.
        // Wait for their own speed, separately from the minion or totem.
        let action_cull = self
            .cast
            .is_none()
            .then(|| Culling::resolve(b, &mods))
            .flatten();
        if let Some((skill, selected)) = self.utility {
            selected.report_main(out);
            out.utility = skill.calculate(selected, mods, self.distance, b, out);
        } else if let Some(cast) = self.cast {
            cast.selected.report_main(out);
            out.spell = Some(cast.calculate(b, mods, out, periodic_mods));
        } else if let Some(strike) = self.strike {
            strike.calculate(b, out, mods, periodic_mods, self.infernal);
        }
        if out.minion.is_none() && out.action_time().is_none() {
            out.non_hit_leech = None;
            out.non_hit_on_kill = None;
        }
        if let Some(cull) = action_cull
            && let Some(time) = out.action_time()
            && let Some(roll) = &mut out.non_hit_roll
            && !roll.fake_hit
        {
            let rate = if time > 0. {
                roll.hit_chance / 100. / time
            } else {
                0.
            };
            roll.cull_percent = cull.percent(roll.crit_chance, rate);
        }
        out.calculate_timing(b);
        self.out
    }
}

impl Build {
    fn enemy_level(&self) -> usize {
        let boss = matches!(self.enemy(), "Pinnacle" | "Uber");
        self.config("enemyLevel", "number")
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&n| n > 0)
            .unwrap_or(if boss { 82 } else { self.level() as usize })
            .clamp(1, 85)
    }
    // SkillsTab reconciles a disabled group when a different weapon set can
    // use it. Resolve on a copy so looking at DPS never edits the saved XML.
    pub(crate) fn reconcile_weapons(&self) -> Option<Build> {
        use crate::document::attr;
        let data = game();
        let mut adjusted = None;
        let mut equipment = None;
        let active = self.item_weapon_set();
        for (index, group) in self.socket_groups().enumerate() {
            if attr(group, "enabled") == "false"
                || !attr(group, "sourceItem").is_empty()
                || attr(group, "source") == "Default Attack"
            {
                continue;
            }
            let Some(gem) = data.skills.source_gem(group) else {
                continue;
            };
            let id = attr(gem, "skillId");
            let Some(required) = data
                .attack_weapons(id)
                .or_else(|| data.skills.spells.get(id).map(|s| s.weapons.as_slice()))
            else {
                continue;
            };
            if required.is_empty() || required.iter().any(|w| w == "None") {
                continue;
            }
            let set = Self::resolved_set(group, active);
            let gear = equipment.get_or_insert_with(|| self.items());
            let has_weapon = |n: u8| {
                gear.iter().any(|i| {
                    i.slot
                        .as_deref()
                        .is_some_and(|s| s.starts_with("Weapon ") && weapon_slot_set(s) == n)
                        && data
                            .item_bases
                            .get(item_base(&i.raw))
                            .is_some_and(|base| required.contains(&base.kind))
                })
            };
            if has_weapon(set) || !(1..=3).any(has_weapon) {
                continue;
            }
            let check = |n| {
                let Some(action) = Selection::read(self, index) else {
                    return (false, 0);
                };
                let calc = self.prepare(Some(action), false, n, Vec::new());
                (
                    calc.strike.is_some() || calc.cast.is_some() || calc.utility.is_some(),
                    calc.out.weapon_set_count,
                )
            };
            let (usable, count) = check(set);
            if usable {
                continue;
            }
            let mut valid = [false; 3];
            for n in 1..=count {
                if n != set && has_weapon(n) {
                    valid[usize::from(n - 1)] = check(n).0;
                }
            }
            if !valid.contains(&true) {
                continue;
            }
            let mut enabled = crate::document::group_weapon_sets(group);
            for (slot, ok) in enabled.iter_mut().zip(valid) {
                *slot &= ok;
            }
            if !enabled.contains(&true) {
                enabled = valid;
            }
            adjusted
                .get_or_insert_with(|| self.clone())
                .set_group_weapon_sets(index, enabled);
        }
        adjusted
    }
    fn charge_quality(&self, mods: &Mods, effect: u8) -> f64 {
        if self.late_charge_quality & effect == 0 {
            mods.get("QualityChargeEffect").flat / 100.
        } else {
            0.
        }
    }
    pub fn calculate(&self) -> Stats {
        let updated = self.tree_snapshot();
        let build = updated.as_ref().unwrap_or(self);
        let effective = build.whirlwind_snapshot();
        let build = effective.as_ref().unwrap_or(build);
        build
            .reconcile_weapons()
            .as_ref()
            .unwrap_or(build)
            .calculate_resolved()
    }
    fn calculate_resolved(&self) -> Stats {
        let mut result = self.calculate_selected();
        result.passives = PassivePoints {
            extra: result.passives.extra,
            converted: result.passives.converted,
            weapon_bonus: result.passives.weapon_bonus,
            ..self.plan.point_usage()
        };
        if let Some(group) = self.socket_groups().nth(self.main_skill())
            && game()
                .skills
                .support_actions(group)
                .into_iter()
                .filter_map(GroupAction::grant)
                .chain(
                    meta::actions(group)
                        .into_iter()
                        .filter(|a| a.enabled)
                        .filter_map(|a| a.effect),
                )
                .any(|id| game().skills.unavailable_hits.contains_key(id))
        {
            result.omitted.push((
                "Living Bolt".into(),
                "PoB reports an infinite hit rate. Living Bolt damage is unavailable.".into(),
            ));
        }
        result.full_dps = full_dps::calculate(self, &result);
        if result.charge_effects != 0 && self.late_charge_quality == 0 {
            let mut snapshot = self.clone();
            for late in 1..=result.charge_effects {
                if late & !result.charge_effects == 0 {
                    snapshot.late_charge_quality = late;
                    result
                        .charge_variants
                        .push((late, snapshot.calculate_resolved()));
                }
            }
        }
        result
    }
    fn gem_quality(&self, gem: &xmltree::Element) -> u32 {
        Self::quality_with_bonus(gem, self.skill_quality_bonus)
    }
    fn quality_with_bonus(gem: &xmltree::Element, bonus: i32) -> u32 {
        use crate::document::attr;
        let base = attr(gem, "quality").parse::<u32>().unwrap_or_default();
        if bonus != 0
            && let Some(&idx) = game().gem_index.get(attr(gem, "gemId"))
            && game().gems[idx]
                .keywords
                .iter()
                .any(|k| k == "grants_active_skill")
        {
            return base.saturating_add_signed(bonus);
        }
        base
    }
    fn calculate_selected(&self) -> Stats {
        let default = self.socket_groups().next().is_none();
        let calc = self.prepare(
            Selection::read(self, self.main_skill()),
            default,
            self.weapon_set(),
            Vec::new(),
        );
        // Skill selection needs quality before resolving local modifiers.
        // Only repeat that pass if this weapon set changes global quality.
        let bonus = calc.mods.get("SkillQuality").flat as i32;
        if bonus != self.skill_quality_bonus {
            let mut adjusted = self.clone();
            adjusted.skill_quality_bonus = bonus;
            return adjusted
                .calculate_action(Selection::read(&adjusted, adjusted.main_skill()), default);
        }
        calc.finish(self, default)
    }
    fn calculate_action(&self, selected: Option<Selection>, weapon_default: bool) -> Stats {
        self.prepare(selected, weapon_default, self.weapon_set(), Vec::new())
            .finish(self, weapon_default)
    }
    // Auxiliary effects can originate on another weapon set. Read that
    // set's equipment and passives without recursively evaluating skills.
    fn prepare(
        &self,
        selected: Option<Selection>,
        weapon_default: bool,
        weapon_set: u8,
        low_pools: Vec<&'static str>,
    ) -> Calculation {
        let data = game();
        let mut consumables = Vec::new();
        let mut items = self.items();
        items.retain_mut(|item| {
            if let Some(id) = item.jewel_socket {
                if !self.plan.contains(id)
                    || !item.is_jewel()
                    || game().node(id).is_none_or(|n| n.kind != Kind::Socket)
                {
                    return false;
                }
                item.slot = Some(format!("Jewel {id}"));
            }
            let Some(slot) = &item.slot else {
                return false;
            };
            let set = weapon_slot_set(slot);
            if slot.starts_with("Charm ") || slot.starts_with("Flask ") {
                let active = self.slot_active(slot);
                if active || slot.starts_with("Flask ") {
                    item.resolve();
                    let slot = item.slot.as_deref().unwrap();
                    // ItemsTab permits only life in the first flask slot and
                    // mana in the second. Preserve the original imported XML.
                    if let Some(base) = game().item_bases.get(item_base(&item.raw))
                        && base.kind == "Flask"
                        && !matches!(
                            (slot, base.subtype.as_str()),
                            ("Flask 1", "Life") | ("Flask 2", "Mana")
                        )
                    {
                        return false;
                    }
                    consumables.push((
                        item.slot.take().unwrap(),
                        std::mem::take(&mut item.raw),
                        active,
                    ));
                }
                return false;
            }
            !slot.starts_with("Weapon ") || set == weapon_set
        });
        let bonded = items.iter().any(|i| i.raw.contains("Sockets: "))
            && self.plan.allocated().any(|id| {
                self.plan.active_in(id, weapon_set)
                    && data.node(id).is_some_and(|n| {
                        self.plan.effect(n).stats.iter().any(|s| s == items::BONDED)
                    })
            });
        let mut equipment = items::Counts::default();
        // A conquered keystone can change off-hand legality. Resolve jewels
        // first, then count only gear that survives the weapon checks.
        for item in items.iter_mut().filter(|i| i.jewel_socket.is_some()) {
            item.resolve_equipped(bonded, &mut equipment);
        }
        let conquest = items.iter().find_map(items::Conquest::read);
        let custom = self.custom_mods();
        let allocated_keystone = |name: &str| {
            self.plan.allocated().any(|id| {
                self.plan.active_in(id, weapon_set)
                    && data.node(id).is_some_and(|n| {
                        n.kind == Kind::Keystone
                            && self.plan.effect(n).name == name
                            && !conquest.as_ref().is_some_and(|j| j.contains(n))
                    })
            })
        };
        // Ignore an incompatible saved wand before reading grants,
        // requirements or weapon flags. Preserve the original XML.
        if items.iter().any(|i| i.in_weapon_slot("Weapon 2", "Wand"))
            && items.iter().any(|i| i.in_weapon_slot("Weapon 1", "Bow"))
            && !allocated_keystone("Arcane Archery")
        {
            items.retain(|i| !i.in_weapon_slot("Weapon 2", "Wand"));
        }
        // ItemsTab rejects unique and relic sceptres even when Lord of
        // the Wilds permits a sceptre beside a talisman during import.
        if items
            .iter()
            .any(|i| i.in_weapon_slot("Weapon 1", "Talisman"))
        {
            items.retain(|i| {
                !i.in_weapon_slot("Weapon 2", "Sceptre")
                    || !["Unique", "Relic"]
                        .iter()
                        .any(|r| item_rarity(&i.raw).eq_ignore_ascii_case(r))
            });
        }
        for item in items.iter_mut().filter(|i| i.jewel_socket.is_none()) {
            item.resolve_equipped(bonded, &mut equipment);
        }
        let occupied = |slot: &str| {
            items
                .iter()
                .any(|item| item.slot.as_deref().is_some_and(|s| s.starts_with(slot)))
        };
        let unarmed = !occupied("Weapon 1");
        let hollow_palm = unarmed
            && !occupied("Weapon 2")
            && (allocated_keystone("Hollow Palm Technique")
                || custom
                    .lines()
                    .chain(items.iter().flat_map(|item| item_lines(&item.raw).skip(1)))
                    .any(|s| s.trim().eq_ignore_ascii_case("Hollow Palm Technique")));
        let form = match selected.as_ref().map(|s| s.id.as_str()) {
            Some("WolfLunarBlessingPlayer" | "WolfArcticHowlPlayer") => Some(attacks::Form::Wolf),
            Some("FerociousRoarMetaPlayer") => Some(attacks::Form::Bear),
            _ => None,
        };
        let missing_talisman = form.is_some()
            && !items.iter().any(|i| {
                i.slot.as_deref().is_some_and(|s| s.starts_with("Weapon 1"))
                    && attacks::equipped_weapon(&i.raw).is_some_and(|w| w.kind == "Talisman")
            });
        // CalcSetup uses the unarmed effect with the equipped weapon's stats
        // when the chosen command has no active skill of its own.
        let command = selected
            .as_ref()
            .is_some_and(|s| data.has_command_fallback(&s.id));
        let selected = if command {
            Some(Selection::default_attack("MeleeUnarmedPlayer"))
        } else {
            selected
        };
        let weapon_default = weapon_default || command;
        let (cast, strike, utility) = match selected {
            Some(_) if missing_talisman => (None, None, None),
            Some(s) if data.skills.spells.contains_key(&s.id) => {
                let cast = spells::usable_weapon(&data.skills.spells[&s.id].weapons, &items)
                    .then(|| Cast::selected(self, s))
                    .flatten();
                (cast, None, None)
            }
            Some(s) if s.part == 1 && data.skills.utility.contains_key(&s.id) => {
                let skill = &data.skills.utility[&s.id];
                (None, None, skill.usable(&items).then_some((skill, s)))
            }
            active => (
                None,
                Strike::selected(self, &items, active, weapon_default, hollow_palm),
                None,
            ),
        };
        let has_companion = self.has_companion();
        let mut conditions: Vec<_> = CONDITIONS
            .iter()
            .filter(|(k, _)| {
                if *k == "Elusive" {
                    // A checked box alone does not grant Elusive.
                    false
                } else if *k == "CompanionInPresence" {
                    has_companion && self.condition(k)
                } else if *k == "BlockedRecently" {
                    self.blocked_recently()
                } else if *k == "EnemyPoisoned" {
                    self.condition(k) || self.enemy_ailment_stacks()[1] > 0
                } else if *k == "EnemyArmourBroken" {
                    self.fully_broken()
                } else {
                    self.condition(k)
                }
            })
            .map(|(k, _)| *k)
            .collect();
        if items.iter().any(|item| {
            item.slot.as_deref() == Some("Body Armour")
                && item_rarity(&item.raw).eq_ignore_ascii_case("NORMAL")
                && game()
                    .item_bases
                    .get(item_base(&item.raw))
                    .is_some_and(|base| base.kind == "Body Armour")
        }) {
            conditions.push("NormalBodyArmour");
        }
        if strike.as_ref().is_some_and(Strike::is_trap) {
            conditions.push("TrapSkill");
        }
        if cast
            .as_ref()
            .and_then(|s| s.selected.socket.as_ref())
            .is_some_and(meta::Socket::is_invocation)
        {
            conditions.push("InvocationSkill");
        }
        if strike.as_ref().is_some_and(Strike::is_ballista_skill) {
            conditions.push("BallistaSkill");
        }
        if conditions.contains(&"NoRunicWard") {
            conditions.push("LowRunicWard");
        }
        if conditions.contains(&"LowRunicWard") {
            conditions.push("MissingRunicWard");
        }
        // ConfigOptions also allows these conditions without a flask in
        // the slot. They affect conditional modifiers, not item activation.
        if conditions.contains(&"UsingLifeFlask") || conditions.contains(&"UsingManaFlask") {
            conditions.push("UsingFlask");
        }
        for (_, raw, _) in consumables.iter().filter(|(_, _, active)| *active) {
            if let Some(base) = game().item_bases.get(item_base(raw))
                && base.kind == "Flask"
            {
                conditions.push("UsingFlask");
                conditions.push(if base.subtype == "Life" {
                    "UsingLifeFlask"
                } else {
                    "UsingManaFlask"
                });
            }
        }
        if self.skill_counter("SecondsSinceInevitableCrit") < 4
            && !conditions.contains(&"CritRecently")
        {
            conditions.push("CritRecently");
        }
        if conditions.contains(&"CritRecently") {
            conditions.extend(["SkillCritRecently", "CritInPast8Sec"]);
        }
        if let Some(current) = strike
            .as_ref()
            .and_then(Strike::form)
            .or(form.filter(|_| !missing_talisman))
        {
            conditions.push("Shapeshifted");
            conditions.push(match current {
                attacks::Form::Bear => "BearForm",
                attacks::Form::Wolf => "WolfForm",
                attacks::Form::Wyvern => "WyvernForm",
            });
        }
        if self.enemy() != "None" {
            conditions.push("EnemyRareOrUnique");
        }
        if matches!(self.enemy(), "Pinnacle" | "Uber") {
            conditions.push("PinnacleBoss");
        }
        // CalcPerform assumes direct hits in combat. A placement, a
        // proxy's hit or the loading action does not count as a player hit.
        let cast_hit = cast.as_ref().is_some_and(Cast::hit_recently);
        if cast_hit && !cast.as_ref().is_some_and(Cast::is_attack) {
            conditions.push("HitSpellRecently");
        }
        if self.skill_counter("multiplierNearbyRareOrUniqueEnemies") > 0 {
            conditions.push("EnemyNearbyRareOrUniqueEnemy");
        }
        if items.iter().any(|i| {
            i.slot.as_deref().is_some_and(|s| s.starts_with("Weapon "))
                && attacks::equipped_weapon(&i.raw).is_some_and(|w| w.kind == "Staff")
        }) {
            conditions.push("UsingStaff");
        }
        let configured_hit_recently = self.condition("HitRecently")
            || self.condition("HitSpellRecently")
            || self.condition("HitMeleeRecently")
            || self.condition("HitProjectileRecently");
        if cast_hit || strike.as_ref().is_some_and(Strike::hit_recently) || configured_hit_recently
        {
            conditions.push("HitRecently");
        }
        let stuns_recently = if self.condition("StunnedRecently") {
            conditions.push("BeenHitRecently");
            self.skill_counter("multiplierStunnedRecently") as i32
        } else {
            0
        };
        if conditions.contains(&"BeenSavageHitRecently") {
            conditions.push("BeenHitRecently");
        }
        if conditions.contains(&"CastDashRecently") {
            conditions.push("UsedTravelSkillRecently");
        }
        if conditions.contains(&"UsedTravelSkillRecently") {
            conditions.push("UsedMovementSkillRecently");
        }
        if [
            "UsedFireSkillRecently",
            "UsedColdSkillRecently",
            "UsedMinionSkillRecently",
            "UsedMovementSkillRecently",
            "UsedSkillFromReadyStanceRecently",
            "AttackedRecently",
            "CastSpellRecently",
            "UsedWarcryRecently",
        ]
        .iter()
        .any(|k| conditions.contains(k))
        {
            conditions.push("UsedSkillRecently");
        }
        // CalcPerform infers these flags from the main action separately
        // from the explicit Configuration flags that imply UsedSkillRecently.
        if strike.as_ref().is_some_and(Strike::is_totem)
            || cast.as_ref().is_some_and(Cast::is_totem)
        {
            conditions.push("SummonedTotemRecently");
        } else if strike.as_ref().is_some_and(Strike::direct_attack)
            || cast
                .as_ref()
                .is_some_and(|a| a.directly_used() && a.is_attack())
        {
            conditions.push("AttackedRecently");
        } else if cast
            .as_ref()
            .is_some_and(|a| a.directly_used() && !a.is_secondary() && !a.is_warcry())
            || utility
                .as_ref()
                .is_some_and(|(u, s)| u.roll.spell && s.socket.is_none() && !u.meta_totem)
        {
            conditions.push("CastSpellRecently");
        }
        let movement = data.skills.movement_type;
        if strike
            .as_ref()
            .is_some_and(|s| s.direct_attack() && s.active.has_type(movement) == Some(true))
            || cast
                .as_ref()
                .is_some_and(|s| s.directly_used() && s.selected.has_type(movement) == Some(true))
        {
            conditions.push("UsedMovementSkillRecently");
        }
        // Old builds stored the stationary duration as a checkbox. Any
        // positive duration enables the condition, even below one second.
        if self.config("conditionStationary", "boolean") == Some("true")
            || self
                .config("conditionStationary", "number")
                .and_then(|n| n.parse::<f64>().ok())
                .is_some_and(|n| n > 0.)
        {
            conditions.push("Stationary");
        }
        if items.iter().any(|i| {
            i.slot
                .as_deref()
                .is_some_and(|slot| slot.starts_with("Weapon 1") || slot.starts_with("Weapon 2"))
                && data.skills.weapons.contains_key(item_base(&i.raw))
        }) {
            conditions.push("UsingMartialWeapon");
        }
        // Ground implies the ailment. The reverse does not grant ground bonuses.
        for (ground, ailment) in [
            ("OnChilledGround", "Chilled"),
            ("OnIgnitedGround", "Ignited"),
            ("OnShockedGround", "Shocked"),
        ] {
            if conditions.contains(&ground) && !conditions.contains(&ailment) {
                conditions.push(ailment);
            }
        }
        if self.condition("EnemyIgnited") {
            conditions.push("EnemyBurning");
        }
        for state in ["EnemyScorched", "EnemyBrittle", "EnemySapped"] {
            if self.condition(state) {
                conditions.push(state);
            }
        }
        if self.enemy_shock() > 0 {
            conditions.push("EnemyShocked");
        }
        if self.enemy_chill() > 0 {
            conditions.push("EnemyChilled");
        }
        if self.condition("EnemyHeavyStunned") {
            conditions.push("EnemyStunned");
        }
        if [
            "EnemyHeavyStunned",
            "EnemyPinned",
            "EnemyElectrocuted",
            "EnemyFrozen",
        ]
        .iter()
        .any(|name| self.condition(name))
        {
            conditions.push("EnemyImmobilised");
        }
        if conditions.iter().any(|c| c.starts_with("Leeching")) {
            conditions.push("Leeching");
        }
        if unarmed {
            conditions.push("Unarmed");
        }
        if hollow_palm {
            conditions.push("HollowPalm");
        }
        if let Some(off) = items
            .iter()
            .find(|i| i.slot.as_deref().is_some_and(|s| s.starts_with("Weapon 2")))
        {
            let base = item_base(&off.raw);
            match data.skills.offhands.get(base).map(String::as_str) {
                Some("Shield") => conditions.push("UsingShield"),
                Some("Focus") => conditions.push("UsingFocus"),
                _ => (),
            }
            if data.skills.weapons.contains_key(base)
                && items.iter().any(|i| {
                    i.slot.as_deref().is_some_and(|s| s.starts_with("Weapon 1"))
                        && data.skills.weapons.contains_key(item_base(&i.raw))
                })
            {
                conditions.push("DualWielding");
            }
        }
        // CalcSetup counts all enabled groups across both weapon sets.
        // This differs from Integrated Efficiency's per-action support list.
        let mut support_gems = [0; 3];
        for (group, _) in self.enabled_groups() {
            for gem in crate::document::children(group, "Gem") {
                if crate::document::attr(gem, "enabled") != "false"
                    && let Some(&color) = data
                        .skills
                        .support_colors
                        .get(crate::document::attr(gem, "skillId"))
                {
                    support_gems[color - 1] += 1;
                }
            }
        }
        let most = support_gems.into_iter().max().unwrap();
        // Crystallised Immunities requires a unique leading colour. Gem Studded also counts ties.
        if support_gems.iter().filter(|&&n| n == most).count() == 1 {
            let i = support_gems.iter().position(|&n| n == most).unwrap();
            conditions.push(
                [
                    "MajorityRedSocketedSupports",
                    "MajorityGreenSocketedSupports",
                    "MajorityBlueSocketedSupports",
                ][i],
            );
        }
        for (name, count) in [
            "MostNumerousRedSocketedSupports",
            "MostNumerousGreenSocketedSupports",
            "MostNumerousBlueSocketedSupports",
        ]
        .into_iter()
        .zip(support_gems)
        {
            if count > 0 && count == most {
                conditions.push(name);
            }
        }
        let reservation_quality =
            if !weapon_default && strike.is_none() && cast.is_none() && utility.is_none() {
                reservation::selected_quality(self, &items, conditions.contains(&"UsingShield"))
            } else {
                None
            };
        let mut calc = Calculation {
            amulet_to_minions: false,
            jewellery: Default::default(),
            distance: self.distance_units(),
            nearby_enemies: self.skill_counter("multiplierNearbyEnemies"),
            equipment,
            surrounded_lines: Vec::new(),
            surge_lines: Vec::new(),
            charm_lines: Vec::new(),
            conditions,
            configured_hit_recently,
            ignore_slower_poison: self.pob_poison_rate(),
            low_pools,
            uses_low_pool: false,
            roll_mitigation: None,
            armour_mode: self.armour_calculation_mode(),
            resource_gain_mode: self.resource_gain_mode(),
            keystones: Vec::new(),
            out: Stats {
                stuns_recently,
                buried_blades: self
                    .skill_counter("multiplierBuriedBladesInPresence")
                    .min(i32::MAX as u32) as i32,
                has_companion,
                disabled_reservation: reservation_quality.and_then(Result::err),
                gem_quality: reservation_quality.map(Result::unwrap_or_default),
                weapon_set,
                weapon_set_count: if self.item_weapon_set() == 3 || weapon_set == 3 {
                    3
                } else {
                    2
                },
                support_gems,
                ..Default::default()
            },
            mods: Mods::default(),
            periodic: vec![],
            gear: defence::Gear::default(),
            summon: (!weapon_default)
                .then(|| minions::Summon::read(self, self.main_skill(), &items))
                .flatten(),
            minion_mods: vec![],
            cast,
            utility,
            ancestral_cry: if strike.as_ref().is_some_and(Strike::can_exert_strike) {
                spells::AuxiliaryCry::read(self, "AncestralCryPlayer")
            } else {
                None
            },
            seismic: if strike.as_ref().is_some_and(Strike::can_exert_slam) {
                spells::AuxiliaryCry::read(self, "SeismicCryPlayer")
            } else {
                None
            },
            infernal: if strike.as_ref().is_some_and(Strike::can_empower) {
                spells::InfernalCry::read(self)
            } else {
                None
            },
            strike,
            weapon: false,
            shield: None,
            scaled: Vec::new(),
            shield_recoup: Default::default(),
            equipped: Vec::new(),
            legacies: items::Legacies::default(),
            wasting: Default::default(),
            requirements: Default::default(),
            granted_skills: Vec::new(),
            reservation_modifiers: Vec::new(),
            sprint_modifiers: Vec::new(),
            sprint_lines: Vec::new(),
            marked_modifiers: Vec::new(),
            marked_lines: Vec::new(),
            pool_bonuses: Vec::new(),
        };
        if command {
            calc.out.omitted.push(("Minion command".into(), "PoB has no stats for this command. Showing the default attack, excluded from Full DPS.".into()));
        }
        if let Some(reason) = calc.out.disabled_reservation {
            calc.out
                .omitted
                .push(("Selected skill".into(), reason.into()));
        }
        if !weapon_default
            && calc.cast.is_none()
            && calc.utility.is_none()
            && let Some(group) = self.socket_groups().nth(self.main_skill())
            && let Some(parent) = group.get_child("Gem")
            && let Some(rule) = data
                .skills
                .meta
                .triggers
                .get(crate::document::attr(parent, "skillId"))
        {
            calc.out.omitted.push((
                rule.name.clone(),
                "Select an enabled, compatible spell and check the linked supports.".into(),
            ));
        }
        if let Some(form) = form {
            form.apply(&mut calc.mods, i32::from(self.level));
            if missing_talisman {
                calc.out
                    .omitted
                    .push(("Warcry".into(), "Requires a talisman".into()));
            }
        }
        for q in &data.quests {
            if self.quest(q) {
                calc.apply(&q.label, &q.stat, None);
            }
        }
        // Item-granted notables share their effects with the tree but do not
        // spend points, connect paths or become part of the saved allocation.
        let mut granted = Vec::new();
        for item in items.iter().filter(|item| item.slot.is_some()) {
            for line in item_lines(&item.raw).skip(1) {
                if let Some(id) = line
                    .strip_prefix("Allocates ")
                    .and_then(|name| data.notables.get(name))
                    && !(self.plan.contains(*id) && self.plan.active_in(*id, weapon_set))
                    && !granted.contains(id)
                {
                    granted.push(*id);
                }
            }
        }
        for id in self
            .plan
            .allocated()
            .filter(|&id| self.plan.active_in(id, weapon_set))
            .chain(granted)
        {
            let node = data.node(id).unwrap();
            // PassiveSpec counts tagged notables, not neighbours on the graph.
            // Keep a visible zero when Smith's Masterwork has no qualifying nodes.
            if id == 9988 {
                calc.out.smith_notables.get_or_insert(0);
            }
            if node.kind == Kind::Notable && node.apply_to_armour {
                *calc.out.smith_notables.get_or_insert(0) += 1;
            }
            if let Some(jewel) = conquest.as_ref().filter(|j| j.contains(node)) {
                match node.kind {
                    Kind::Keystone => {
                        calc.keystone_effect(jewel.keystone);
                        continue;
                    }
                    Kind::Attribute if jewel.abyss => {
                        calc.apply("Undying Hate", "+3 to Tribute", None)
                    }
                    Kind::Normal if jewel.abyss => {
                        let small = &data.timeless.small;
                        for line in &small.stats {
                            calc.apply(&small.name, line, None);
                        }
                        continue;
                    }
                    _ => (),
                }
            }
            if node.kind == Kind::Keystone {
                if node.effect.name == "Necromantic Talisman" {
                    calc.out
                        .applied
                        .push((node.effect.name.clone(), node.effect.stats.join("\n")));
                    calc.amulet_to_minions = true;
                    continue;
                }
                calc.keystone(id);
                continue;
            }
            let effect = self.plan.effect(node);
            for line in &effect.stats {
                if line == items::BONDED
                    || (!matches!(
                        line.as_str(),
                        "Grants Skill: Virtuous Barrier" | "Grants Skill: Into the Breach"
                    ) && data.tree_grants.contains_key(line))
                {
                    if line == "Grants Skill: Sorcery Ward" {
                        calc.mods.add_flat("SorceryWard", 1.);
                    }
                    calc.out.applied.push((effect.name.clone(), line.clone()));
                } else {
                    calc.apply(&effect.name, line, None);
                }
            }
        }
        let focus_effect = calc.mods.get("EffectOfBonusesFromFocus").factor() - 1.;
        let wand_effect = calc.mods.get("EffectOfBonusesFromWand").factor();
        let mut quiver = None;
        for item in &items {
            if let Some(slot) = item.slot.as_deref() {
                if item.jewel_socket.is_some()
                    && item
                        .raw
                        .lines()
                        .nth(1)
                        .is_some_and(|s| s.contains("Grand Spectrum"))
                {
                    calc.out.grand_spectrums += 1;
                }
                calc.item(self, slot, &item.raw);
                if wand_effect != 1.
                    && slot.starts_with("Weapon ")
                    && data
                        .item_bases
                        .get(item_base(&item.raw))
                        .is_some_and(|b| b.kind == "Wand")
                {
                    calc.offhand_bonus(&item.raw, "Wand", wand_effect);
                }
                if slot.starts_with("Weapon 2") {
                    match data
                        .skills
                        .offhands
                        .get(item_base(&item.raw))
                        .map(String::as_str)
                    {
                        Some("Quiver") => quiver = Some(item.raw.as_str()),
                        Some("Focus") => calc.offhand_bonus(&item.raw, "Focus", focus_effect),
                        _ => {}
                    }
                }
            }
        }
        for line in custom.lines() {
            calc.apply("Configuration", line, None);
        }
        if let Some(raw) = quiver {
            let factor = calc.mods.get("EffectOfBonusesFromQuiver").inc / 100.;
            calc.offhand_bonus(raw, "Quiver", factor);
        }
        calc.jewellery_bonus(0);
        // CalcPerform snapshots the sorting multiplier and enemy bonuses
        // before applying ring effects, flasks and charms.
        let rarity = calc.mods.get("LootRarity");
        let quantity = calc.mods.get("LootQuantity").inc;
        let special = |key, base| {
            let extra = calc.mods.get(key).inc;
            if extra > 0. { extra + base } else { 0. }
        };
        calc.out.loot = Loot {
            rarity: rarity.inc,
            quantity,
            rarity_multiplier: rarity.factor(),
            normal_quantity: special("LootQuantityNormalEnemies", quantity),
            magic_rarity: special("LootRarityMagicEnemies", rarity.inc),
        };
        for index in 1..items::JEWELLERY.len() {
            calc.jewellery_bonus(index);
        }
        calc.consumables(consumables);
        calc.out.surrounded_radius_metres = debuffs::surrounded_radius(&calc.mods) / 10.;
        calc.out.surrounded = calc.conditions.contains(&"Surrounded")
            || (data.enemies.surrounded_minimum + calc.mods.get("SurroundedMinimum").flat <= 1.
                && calc.distance.max(0.) / 10. <= calc.out.surrounded_radius_metres);
        if calc.out.surrounded && !calc.surrounded_lines.is_empty() {
            calc.conditions.push("Surrounded");
            for (source, line) in std::mem::take(&mut calc.surrounded_lines) {
                calc.apply(&source, &line, None);
            }
        } else {
            calc.out.inactive.append(&mut calc.surrounded_lines);
        }
        if calc.conditions.contains(&"ArcaneSurge") || calc.mods.get("ArcaneSurge").flat > 0. {
            calc.conditions.push("AffectedByArcaneSurge");
            for (source, line) in std::mem::take(&mut calc.surge_lines) {
                calc.apply(&source, &line, None);
            }
        } else {
            calc.out.inactive.append(&mut calc.surge_lines);
        }
        reservation::global_quality(self, &items, &mut calc.mods);
        calc.equipped = items;
        calc
    }
}

impl Item {
    fn in_weapon_slot(&self, slot: &str, kind: &str) -> bool {
        if !self.slot.as_deref().is_some_and(|s| s.starts_with(slot)) {
            return false;
        }
        if self.raw.contains("{variant:") || self.raw.contains("{version:") {
            self.base_type().is_some_and(|(ty, _)| ty == kind)
        } else {
            game()
                .item_bases
                .get(item_base(&self.raw))
                .is_some_and(|base| base.kind == kind)
        }
    }
    /// Type and subtype after applying the saved version and base selection.
    pub fn base_type(&self) -> Option<(&'static str, &'static str)> {
        let mut item = self.clone();
        item.resolve();
        let base = game().item_bases.get(item_base(&item.raw))?;
        Some((&base.kind, &base.subtype))
    }
    pub fn is_jewel(&self) -> bool {
        let base = item_base(&self.raw);
        game()
            .item_bases
            .get(base)
            .is_some_and(|base| base.kind == "Jewel")
    }
}
fn weapon_slot_set(slot: &str) -> u8 {
    if slot.ends_with(" Swap") {
        2
    } else if slot.ends_with(" Set 3") {
        3
    } else {
        1
    }
}
fn item_rarity(raw: &str) -> &str {
    raw.lines()
        .next()
        .and_then(|s| s.trim().strip_prefix("Rarity: "))
        .unwrap_or_default()
}
fn item_lines(raw: &str) -> impl Iterator<Item = &str> {
    let mut lines = raw.lines().skip(1).map(str::trim);
    let rarity = item_rarity(raw);
    let titled = ["Rare", "Unique", "Relic"]
        .iter()
        .any(|r| rarity.eq_ignore_ascii_case(r));
    if titled {
        lines.next();
    }
    let name = lines.next().unwrap_or_default();
    let bases = &game().item_bases;
    let base = bases
        .get(name)
        .or_else(|| {
            if !titled {
                // PoB takes the longest match. A newer base can contain a renamed one.
                bases
                    .iter()
                    .filter(|(key, _)| name.contains(key.as_str()))
                    .max_by_key(|(key, _)| (key.len(), *key))
                    .map(|(_, base)| base)
            } else {
                let bare = name.strip_prefix("Superior ").unwrap_or(name);
                bases.get(bare.split_once(" (").map_or(bare, |p| p.0))
            }
        })
        .map_or(name, |base| base.name.as_str());
    std::iter::once(base).chain(lines)
}
fn item_base(raw: &str) -> &str {
    item_lines(raw).next().unwrap_or_default()
}
