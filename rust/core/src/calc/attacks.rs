use super::*;
use offence::{Selection, Target, costs, critical};

pub(super) const TYPES: [&str; 5] = ["Physical", "Fire", "Cold", "Lightning", "Chaos"];
use damage::KEYS as RANGES;

pub(super) fn equipped_weapon(raw: &str) -> Option<&'static Weapon> {
    weapon_base(raw).map(|entry| &entry.data)
}
pub(super) fn weapon_base(raw: &str) -> Option<&'static Base<Weapon>> {
    let candidates = game().skills.weapons.get(item_base(raw))?;
    if let [entry] = candidates.as_slice() {
        return Some(entry);
    }
    let mut local = Mods::default();
    let mut quality = 0.;
    let mut reported = [None; 4];
    for line in item_lines(raw).skip(1) {
        let value = |key: &str| {
            line.strip_prefix(key)?
                .split_whitespace()
                .next()?
                .trim_end_matches('%')
                .parse::<f64>()
                .ok()
        };
        if let Some(v) = value("Quality: ") {
            quality = v;
        } else if let Some(v) = value("Attacks per Second: ") {
            reported[0] = Some(v);
        } else if let Some(v) = value("Critical Hit Chance: ") {
            reported[1] = Some(v);
        } else if let Some((min, max)) = line
            .strip_prefix("Physical Damage: ")
            .and_then(|s| s.split_whitespace().next()?.split_once('-'))
        {
            reported[2] = min.parse().ok();
            reported[3] = max.parse().ok();
        } else if let Some((0, values)) = damage::added(&line.to_ascii_lowercase()) {
            for (key, n) in RANGES[0].into_iter().zip(values) {
                local.add_flat(key, n);
            }
        } else if let Some((mods, scale)) = game().modifiers(line) {
            for m in mods.iter().filter(|m| is_local(m)) {
                local.add(m, scale);
            }
        }
    }
    items::select_base(candidates, raw, |w| {
        let physical = |i: usize| {
            round(
                (w.damage[0][i] + local.get(RANGES[0][i]).flat)
                    * local.get("PhysicalDamage").factor()
                    * (1. + quality / 100.),
            )
        };
        let values = [
            round(local.get("Speed").value(w.rate) * 100.) / 100.,
            round(local.get("CritChance").value(w.crit) * 100.) / 100.,
            physical(0),
            physical(1),
        ];
        values
            .into_iter()
            .zip(reported)
            .filter(|(v, want)| want.is_some_and(|n| (n - v).abs() < 0.01))
            .count() as i32
    })
}

#[derive(Deserialize)]
pub(super) struct Weapon {
    range: Option<f64>,
    pub(super) melee: bool,
    pub(super) kind: String,
    flags: u64,
    defaults: HashMap<String, Vec<String>>,
    parry: Option<(String, bool, bool)>,
    damage: [[f64; 2]; 5],
    rate: f64,
    reload: Option<f64>,
    crit: f64,
}
#[derive(Deserialize)]
pub(super) struct Ammo {
    repeatable: bool,
    movement: Option<offence::Movement>,
    name: String,
    pub(super) shot: String,
    bolts: Vec<u32>,
    reload: f64,
}
impl Skills {
    pub(crate) fn shot(&self, id: &str) -> Option<&str> {
        self.attacks.get(id)?.ammo.as_ref().map(|a| a.shot.as_str())
    }
    pub(super) fn attack(&self, id: &str, part: usize) -> Option<&Attack> {
        let primary = self.attacks.get(id)?;
        if part == 1 {
            Some(primary)
        } else {
            primary.alternates.iter().find(|a| a.part == part)
        }
    }
    pub(crate) fn action_binding(&self, id: &str, part: usize) -> Option<(usize, &str, usize)> {
        if let Some(link) = self.utility.get(id).and_then(|skill| skill.link.as_ref()) {
            return match part {
                1 if link.effect_first => Some((1, &link.effect, 1)),
                2 if link.effect_first => Some((2, &link.id, 1)),
                1 => Some((1, &link.id, 1)),
                2 => Some((2, &link.effect, 1)),
                _ => self
                    .spells
                    .get(&link.effect)?
                    .linked_stat(part)
                    .map(|index| (2, link.effect.as_str(), index)),
            };
        }
        if let Some((key, spell)) = self.spells.get_key_value(id)
            && let Some(sibling) = &spell.sibling
        {
            return match part {
                1 => Some((1, key, 1)),
                2 => Some((2, sibling, 1)),
                _ => None,
            };
        }
        self.attack(id, part)?
            .binding
            .as_ref()
            .map(|(n, effect, index)| (*n, effect.as_str(), *index))
    }
    pub(crate) fn has_ammo(&self, id: &str) -> bool {
        self.attacks.get(id).is_some_and(|a| a.ammo.is_some())
    }
}
impl Game {
    pub fn attack_weapons(&self, id: &str) -> Option<&[String]> {
        if self.skills.spells.get(id).is_some_and(|s| s.non_weapon) {
            return Some(&[]);
        }
        let id = self
            .skills
            .utility
            .get(id)
            .and_then(|u| u.link.as_ref())
            .map_or(id, |l| l.effect.as_str());
        self.skills.attacks.get(id).map(|a| a.weapons.as_slice())
    }
    pub fn attack_parts(&self, id: &str) -> impl Iterator<Item = (usize, &str)> {
        self.skills
            .attacks
            .get(id)
            .into_iter()
            .filter(|a| !a.alternates.is_empty())
            .flat_map(|a| std::iter::once(a).chain(&a.alternates))
            .map(|a| (a.part, a.label.as_str()))
    }
}
#[derive(Deserialize)]
pub(super) struct Attack {
    repeatable: bool,
    single_target: bool,
    vaal: bool,
    grenade: bool,
    durations: offence::Durations,
    trajectory: Option<projectile::Base>,
    area: Option<area::Base>,
    detonation: Option<offence::Detonation>,
    movement: Option<offence::Movement>,
    native_seals: Option<f64>,
    pub(super) grants_rage: bool,
    warcry_eligible: bool,
    final_strike: bool,
    slam: bool,
    strike: bool,
    elemental: bool,
    pub(super) barrageable: bool,
    empower: bool,
    projectile: bool,
    arrow: bool,
    #[serde(default)]
    ballista_skill: bool,
    #[serde(default)]
    trap: bool,
    timing: Option<f64>,
    #[serde(default)]
    perfect: bool,
    pub(super) totem: Option<TotemData>,
    pub(super) binding: Option<(usize, String, usize)>,
    part_speed: f64,
    form: Option<Form>,
    independent_cooldown: bool,
    unique_damage: f64,
    whirlwind: Option<(f64, u32)>,
    windstorm_gain: f64,
    part: usize,
    label: String,
    #[serde(default)]
    alternates: Vec<Attack>,
    show_average: bool,
    crystal_life: Option<Vec<f64>>,
    pub(super) quality: Option<Vec<EffectMod>>,
    no_hit: bool,
    triggered: bool,
    pub(super) support_trigger: Option<triggers::SupportTrigger>,
    dual_only: bool,
    main_only: bool,
    melee: bool,
    pub(super) energy_factor: f64,
    ailment_only: bool,
    ailment_mods: Vec<EffectMod>,
    pub(super) ammo: Option<Ammo>,
    pub(super) max_stages: u32,
    stage_damage: f64,
    stage_dps: f64,
    stage_fire: f64,
    channel: bool,
    min_channel: f64,
    pub(super) exposure: f64,
    interval: f64,
    always_hit: bool,
    can_cull: bool,
    pub(super) name: String,
    flags: u64,
    weapons: Vec<String>,
    conversion: [f64; 5],
    dual_speed: f64,
    dual_damage: f64,
    double_hits: bool,
    pub(super) granted: bool,
    levels: Vec<Level>,
}
#[derive(Deserialize, Clone, Copy)]
pub(super) struct TotemData {
    roll: Option<offence::CastRules>,
    #[serde(default)]
    ballista: bool,
    life: f64,
    pub(super) duration: f64,
    pub(super) limit: f64,
    pub(super) cast: Option<f64>,
}
impl Selection {
    // CalcPerform uses the main action’s limit before calculating defences.
    // Even a different enabled totem can activate a configured count, but
    // its own base limit is not added to the selected skill.
    pub(super) fn totem_counts(
        selected: Option<&Self>,
        b: &Build,
        mods: &Mods,
        out: &Stats,
    ) -> Option<(f64, f64)> {
        let skills = &game().skills;
        if let Some(socket) = selected.and_then(|s| s.totem.as_ref()) {
            let t = socket.stats(b, mods, out);
            return Some((t.limit, t.summoned));
        }
        if let Some(skill) = selected
            && let Some(rule) = skills.meta.totems.get(&skill.id)
        {
            let level = skill.effective_level(mods, 40);
            let t = rule.stats(
                b,
                mods,
                level,
                skill.creature_level(mods),
                Some(skill.quality),
            );
            return Some((t.limit, t.summoned));
        }
        let native = |id: &str, part| {
            skills
                .attack(id, part)
                .and_then(|s| s.totem)
                .or_else(|| skills.spells.get(id).and_then(|s| s.totem))
                .or_else(|| {
                    skills.utility.get(id).and_then(|s| {
                        s.pulse
                            .or_else(|| s.link.as_ref().and_then(|l| l.placement))
                    })
                })
        };
        if let Some(data) = selected.and_then(|s| native(&s.id, s.part)) {
            let (limit, summoned, _) = data.counts(b, mods, false);
            return Some((limit, summoned));
        }
        if b.enabled_groups().any(|(g, _)| {
            skills.source_gem(g).is_some_and(|gem| {
                let id = crate::document::attr(gem, "skillId");
                crate::document::attr(gem, "enabled") != "false"
                    && (native(id, 1).is_some() || skills.meta.totems.contains_key(id))
            })
        }) {
            let limit = TotemData::modified_limit(0., mods).max(0.);
            Some((limit, b.summoned_totems().map_or(limit, f64::from)))
        } else {
            None
        }
    }
}
impl TotemData {
    fn modified_limit(base: f64, mods: &Mods) -> f64 {
        mods.get("ActiveTotemLimit").value(base)
            * if mods.get("DoubleTotemLimit").flat > 0. {
                2.
            } else {
                1.
            }
    }
    fn counts(&self, b: &Build, mods: &Mods, fixed: bool) -> (f64, f64, f64) {
        let base = self.limit
            + if self.ballista {
                mods.get("ActiveBallistaLimit").flat
            } else {
                0.
            };
        let limit = if fixed {
            base
        } else {
            Self::modified_limit(base, mods)
        };
        let configured = b.summoned_totems().map(f64::from);
        // A fixed override changes the displayed limit. Ailment applications
        // instead use the BASE modifiers unless the user supplies a count.
        let sources = configured.unwrap_or_else(|| {
            if fixed {
                Self::modified_limit(0., mods)
            } else {
                limit
            }
        });
        (limit, configured.unwrap_or(limit), sources)
    }

    pub(super) fn stats(&self, b: &Build, mods: &Mods, gem_level: usize) -> Totem {
        self.resolve(b, mods, gem_level, false)
    }
    pub(super) fn resolve(&self, b: &Build, mods: &Mods, gem_level: usize, fixed: bool) -> Totem {
        // The placed object uses the gem's creature level. CalcOffence
        // reads limit and duration from the selected action, not its sibling.
        let rules = &game().skills.minions;
        let level = rules.levels[gem_level.min(rules.levels.len()) - 1];
        let life_modifier = mods.get("TotemLife").factor();
        let life = round((rules.life[level - 1] * self.life).floor() * life_modifier);
        let (limit, summoned, ailment_sources) = self.counts(b, mods, fixed);
        let placement_rate = mods.get("TotemPlacementSpeed").factor() * mods.action_speed() / 0.6;
        let duration = (mods.get("TotemDuration").value(
            self.duration
                + if self.cast.is_some() {
                    mods.get("TotemDurationMs").flat / 1000.
                } else {
                    0.
                },
        ) * offence::TICK_RATE)
            .ceil()
            / offence::TICK_RATE;
        Totem {
            level,
            life,
            limit,
            summoned,
            ailment_sources,
            duration,
            placement_rate,
            placement_time: placement_rate.recip(),
            life_modifier,
            placement_cooldown: None,
            placement: None,
        }
    }
}
#[derive(Debug, PartialEq)]
pub struct Totem {
    pub level: usize,
    pub life: f64,
    pub limit: f64,
    pub summoned: f64,
    pub(super) ailment_sources: f64,
    pub duration: f64,
    pub placement_rate: f64,
    pub placement_time: f64,
    pub life_modifier: f64,
    pub placement_cooldown: Option<f64>,
    pub placement: Option<Placement>,
}
#[derive(Debug, PartialEq)]
pub struct Placement {
    pub gem_level: usize,
    pub name: String,
    pub speed: f64,
    pub costs: Costs,
}
#[derive(Deserialize)]
struct ShieldDamage {
    base: [f64; 2],
    added: [f64; 2],
    divisor: f64,
    evasion: bool,
    time: f64,
    crit: f64,
}
#[derive(Deserialize)]
struct Level {
    crit: Option<f64>,
    periodic: Option<damage::Periodic>,
    buildup: Vec<EffectMod>,
    gain_cold: f64,
    gain_fire: f64,
    shield: Option<ShieldDamage>,
    cooldown: Option<f64>,
    stored: u32,
    requirement: u32,
    offhand_time: Option<f64>,
    multiplier: f64,
    speed: f64,
    extra_time: f64,
    mana: i32,
    mana_per_minute: i32,
    ward: i32,
    life: i32,
}
#[derive(Deserialize)]
pub(crate) struct Enemies {
    pub(super) armour: Vec<f64>,
    pub(super) evasion: Vec<f64>,
    bosses: [[f64; 2]; 2],
    pub(super) presence_radius: f64,
    pub(super) surrounded_minimum: f64,
    accuracy_per_level: f64,
    distance_penalty: f64,
    reduction_cap: f64,
}
#[derive(Debug, PartialEq)]
pub struct WeaponRoll {
    pub speed: f64,
    pub accuracy: f64,
    pub accuracy_hit_chance: f64,
}
#[derive(Debug, PartialEq)]
pub struct LoadAction {
    pub gem_level: usize,
    pub name: String,
    pub speed: f64,
    pub mana_cost: i32,
    pub costs: Costs,
    pub dps: f64,
}

#[derive(Debug, PartialEq)]
pub struct Crossbow {
    pub bolts: f64,
    /// None when ammunition is never consumed.
    pub effective_bolts: Option<f64>,
    pub firing_rate: f64,
    pub firing_time: f64,
    pub reload_time: f64,
    pub effective_reload_time: f64,
    pub reload_rate: f64,
    pub conserve_chance: f64,
    pub instant_chance: f64,
}

#[derive(Debug, PartialEq)]
pub struct AttackHit {
    pub(super) projectile: bool,
    pub(super) melee: bool,
    pub trigger: Option<Trigger>,
    pub summary: DamageSummary,
    pub recovery: [Recovery; 3],
    pub shield_attack: bool,
    pub hits_per_second: f64,
    pub channel_time: Option<f64>,
    pub perfect_timing: Option<f64>,
    pub cooldown: Option<f64>,
    pub crossbow: Option<Crossbow>,
    pub name: String,
    pub level: usize,
    pub speed: f64,
    pub dps: f64,
    pub double_hits: bool,
    pub burst_hits: Option<f64>,
    pub average_damage: f64,
    pub mana_cost: i32,
    pub costs: Costs,
    pub main: HandHit,
    pub off: Option<HandHit>,
}
#[derive(Debug, PartialEq)]
pub struct HandHit {
    pub ailments: Ailments,
    pub(super) raw: damage::Ranges,
    crit_damage: damage::Ranges,
    pub accuracy: i32,
    /// Chance to pass the accuracy check, before the enemy can block.
    pub accuracy_hit_chance: f64,
    pub hit_chance: f64,
    pub crit_chance: f64,
    pub crit_multiplier: f64,
    pub speed: f64,
    /// Non-critical ranges after mitigation, in physical, fire, cold, lightning, chaos order.
    pub damage: [[f64; 2]; 5],
    pub breakdown: HitBreakdown,
    pub average_hit: f64,
    pub average_damage: f64,
}

pub(super) struct Enemy {
    pub(super) bleed_chance: f64,
    pub(super) extra_bleed_damage: bool,
    pub(super) stack_counts: [u32; 3],
    pub threshold: f64,
    pub crit_only: bool,
    armour: f64,
    pub(super) crushed: bool,
    ignore_mode: Option<bool>,
    pub(super) evasion: f64,
    pub(super) poise: f64,
    pub(super) dazed: bool,
    block: f64,
    pub(super) distance: f64,
    pub(super) full_life: bool,
    pub(super) ailment_consumed: bool,
    pub(super) taken: f64,
    pub(super) dot_taken: f64,
    pub(super) targets: [Target; 4],
}
impl Enemy {
    pub(super) fn read(b: &Build) -> Option<Self> {
        let data = &game().enemies;
        let number = |key: &str, default: f64| match b.config(key, "number") {
            Some(raw) => raw.parse::<f64>().ok().filter(|n| n.is_finite()),
            None => Some(default),
        };
        let boss = matches!(b.enemy(), "Pinnacle" | "Uber");
        let uber = b.enemy() == "Uber";
        let level = b.enemy_level();
        // ConfigOptions clamps boss armour and evasion placeholders independently of leech and ailment level.
        let defence_level = if boss { level.max(82) } else { level };
        let [armour, evasion] = if boss {
            data.bosses[usize::from(uber)]
        } else {
            [1., 1.]
        };
        Some(Self {
            bleed_chance: 0.,
            extra_bleed_damage: b.condition("EnemyMoving") || b.condition("BleedAggravated"),
            stack_counts: b.enemy_ailment_stacks(),
            // ConfigOptions adds the unique and boss multipliers before rounding.
            dazed: b.condition("EnemyDazed"),
            poise: (game().ailments.poise[level - 1]
                * match b.enemy() {
                    "Boss" => 6. * 3.13,
                    "Pinnacle" | "Uber" => 6. * 9.38,
                    _ => 1.,
                })
            .floor(),
            threshold: *game().ailments.thresholds.get(level - 1)?,
            crit_only: b.config("ailmentMode", "string") == Some("CRIT"),
            crushed: b.condition("EnemyCrushed"),
            armour: number(
                "enemyArmour",
                round(data.armour.get(defence_level - 1)? * armour),
            )?
            .max(0.),
            ignore_mode: match b.config("ChanceToIgnoreEnemyPhysicalDamageReductionMode", "string")
            {
                Some("MAX") => Some(true),
                Some("MIN") => Some(false),
                _ => None,
            },
            evasion: if b.condition("EnemyPinned") {
                0.
            } else {
                number(
                    "enemyEvasion",
                    round(data.evasion.get(defence_level - 1)? * evasion),
                )?
                .max(0.)
                    * if b.condition("EnemyMaimed") { 0.85 } else { 1. }
            },
            block: b.enemy_block_chance()?,
            distance: b.distance_units(),
            full_life: b.condition("EnemyFullLife"),
            ailment_consumed: b.condition("AilmentConsumed"),
            dot_taken: if uber { 0.3 } else { 1. },
            taken: if uber { 0.3 } else { 1. },
            targets: [
                Target::new(b, "Fire")?,
                Target::new(b, "Cold")?,
                Target::new(b, "Lightning")?,
                Target::new(b, "Chaos")?,
            ],
        })
    }
    // The enemy flag also applies to minion attacks. Spell hits still
    // check block against the same enemy.
    pub(super) fn after_block(&self, accuracy: f64, attack: bool, mods: &Mods) -> f64 {
        if attack && mods.get("EnemyCannotBlockAttacks").flat > 0. {
            accuracy
        } else {
            accuracy * (1. - self.block / 100.)
        }
    }
    pub(super) fn break_armour(&mut self, b: &Build, mods: &Mods) {
        if !b.condition("EnemyArmourBroken") {
            return;
        }
        let minimum = if mods.get("CanArmourBreakBelowZero").flat > 0. {
            -self.armour
        } else {
            0.
        };
        self.armour = if b.fully_broken() {
            minimum
        } else {
            (self.armour - f64::from(b.armour_break())).max(minimum)
        };
    }
    pub(super) fn apply_curses(&mut self, mods: &Mods) {
        self.bleed_chance = mods.get("CursedBleedChance").flat;
        if self.armour > 0. {
            self.armour = (self.armour - mods.get("IgnoreEnemyArmourAmount").flat).max(0.);
        }
        for (i, target) in self.targets.iter_mut().enumerate() {
            target.resistance = (target.resistance
                + mods
                    .get(if i == 3 {
                        "CursedChaosResist"
                    } else {
                        "CursedElementalResist"
                    })
                    .flat)
                .max(-200.);
        }
    }
    fn hit_chance(&self, accuracy: f64, mods: &Mods) -> f64 {
        let penalty = if mods.get("NoAccuracyDistancePenalty").flat > 0. {
            0.
        } else {
            (game().enemies.distance_penalty * mods.get("AccuracyPenalty").factor()).floor()
        };
        let falloff = 1. - (self.distance.clamp(20., 90.) - 20.) / 70. * penalty / 100.;
        let adjusted = (accuracy * falloff).floor();
        round(adjusted * 1.25 / (adjusted + self.evasion * 0.3) * 100.).clamp(5., 100.)
    }
    pub(super) fn physical(&self, avg: f64, mods: &Mods, critical: bool) -> f64 {
        if avg <= 0. || self.armour == 0. && !self.crushed {
            return self.taken;
        }
        let mut ignore = mods
            .get("ChanceToIgnoreEnemyPhysicalDamageReduction")
            .flat
            .min(100.);
        if ignore > 0.
            && ignore < 100.
            && let Some(max) = self.ignore_mode
        {
            ignore = if max { 100. } else { 0. };
        }
        if ignore >= 100. {
            return self.taken;
        }
        // CalcDefence uses the magnitude for the denominator even below zero.
        let chance = if self.armour > 0. && critical && mods.get("CritIgnoreArmour").flat > 0. {
            1.
        } else {
            mods.get("ChanceToIgnoreEnemyArmour").flat.min(100.) / 100.
        };
        let flat = if self.crushed { -15. } else { 0. };
        let reduction = (flat
            + self.armour / (self.armour.abs() + avg * 10.) * 100. * (1. - chance))
            .clamp(-100., game().enemies.reduction_cap);
        let effective = if reduction > 0. {
            reduction * (1. - ignore / 100.)
        } else {
            reduction
        };
        (1. - effective / 100.) * self.taken
    }
}

pub(super) struct Hand {
    physical_per_block: [f64; 2],
    physical_per_ten_spirit: [f64; 2],
    cold_per_mana: [f64; 2],
    ailments: Mods,
    weapon: &'static Weapon,
    pub(super) local: Mods,
    pub(super) quality: f64,
}
impl Hand {
    pub(super) fn crit(&self) -> f64 {
        self.local.override_or(
            "WeaponCritOverride",
            round(self.local.get("CritChance").value(self.weapon.crit) * 100.) / 100.,
        )
    }
    fn base_crit(&self, mods: &Mods) -> f64 {
        if self.weapon.kind == "Unarmed" {
            self.crit()
        } else {
            mods.override_or("WeaponBaseCritChance", self.crit())
        }
    }
    pub(super) fn damage(&self, mut base: damage::Ranges, stats: &Stats) -> damage::Ranges {
        let local = &self.local;
        for (i, range) in base.iter_mut().enumerate() {
            for (j, v) in range.iter_mut().enumerate() {
                *v += local.get(RANGES[i][j]).flat;
                if i == 0 {
                    *v = round(
                        *v * local.get("PhysicalDamage").factor() * (1. + self.quality / 100.),
                    );
                    if local.get("NoWeaponPhysical").flat > 0. {
                        *v = 0.;
                    }
                    *v += self.physical_per_block[j] * stats.defence.block.floor()
                        + self.physical_per_ten_spirit[j] * f64::from(stats.spirit / 10);
                } else if i == 2 {
                    *v += (self.cold_per_mana[j] * (f64::from(stats.mana) * 0.01)).ceil();
                }
            }
        }
        base
    }
    pub(super) fn weapon_damage(&self, stats: &Stats) -> damage::Ranges {
        self.damage(self.weapon.damage, stats)
    }
    // Weapon range is stored in tenths of a metre. The unarmed fallback
    // has a separate modifier pool and never receives local weapon rolls.
    fn reach(&self, mods: &Mods) -> f64 {
        if let Some(base) = self.weapon.range {
            base + self.local.get("WeaponRange").flat
                + 10. * self.local.get("WeaponRangeMetre").flat
                + (self.quality / 10.
                    * self
                        .local
                        .get("AlternateQualityLocalWeaponRangePer10Quality")
                        .flat)
                    .floor()
                + mods.get("MeleeWeaponRange").flat
                + 10. * mods.get("MeleeWeaponRangeMetre").flat
        } else {
            6. + mods.get("UnarmedRange").flat + 10. * mods.get("UnarmedRangeMetre").flat
        }
    }
    pub(super) fn rate(&self) -> f64 {
        round(self.local.get("Speed").value(self.weapon.rate) * 100.) / 100.
    }
    pub(super) fn new(weapon: &'static Weapon) -> Self {
        Self {
            weapon,
            physical_per_block: [0.; 2],
            physical_per_ten_spirit: [0.; 2],
            cold_per_mana: [0.; 2],
            ailments: Mods::default(),
            local: Mods::default(),
            quality: 0.,
        }
    }
}

const MACE_UNARMED: &str =
    "can attack as though using a one handed mace while both of your hand slots are empty";

pub(super) struct Strike {
    requires_grenade_override: bool,
    hollow_palm: bool,
    empty_hands: bool,
    use_gloves: bool,
    glove_damage: Option<damage::Ranges>,
    parry_grant: Option<&'static str>,
    pub active: Selection,
    skill: &'static Attack,
    level: &'static Level,
    main: Hand,
    pub shield_values: [f64; 2],
    off: Option<Hand>,
    pub(super) enemy: Enemy,
}
#[derive(Deserialize, Clone, Copy)]
pub(super) enum Form {
    Bear,
    Wolf,
    Wyvern,
}

impl Form {
    pub(super) fn apply(self, mods: &mut Mods, level: i32) {
        match self {
            Form::Bear => {
                mods.add_flat("Armour", 10. * f64::from(level + 1));
                mods.add_flat("ArmourAppliesToElementalDamageTaken", 30.);
            }
            Form::Wolf => mods.0.entry("MovementSpeed").or_default().inc += 30.,
            Form::Wyvern => {
                for stat in [
                    "EnergyShieldRechargeFaster",
                    "StunThreshold",
                    "AilmentThreshold",
                ] {
                    mods.0.entry(stat).or_default().inc += 50.;
                }
            }
        }
    }
}
#[derive(Debug, PartialEq)]
pub struct EmpoweredHit {
    pub uptime: f64,
    pub increased: f64,
    pub boosted_final: bool,
    /// Damage from modifiers specific to ancestrally boosted attacks.
    pub boosted_damage: f64,
}
#[derive(Debug, PartialEq)]
pub struct AncestralBoost {
    /// Fist of War alone, before adding the alternating slam bonus and capping uptime.
    pub fist_average: Option<f64>,
    pub cooldown: Option<f64>,
    pub source: &'static str,
    pub bonus: f64,
    pub uptime: f64,
    pub average: f64,
    pub maximum: f64,
    pub selected: f64,
    pub targets: Option<u32>,
}
impl Strike {
    fn ancestral(&self, b: &Build, mods: &mut Mods, speed: f64) -> Option<AncestralBoost> {
        if !self.skill.warcry_eligible {
            return None;
        }
        let empowered = self.skill.slam && mods.get("AncestralEmpowerment").flat > 0.;
        let fist = mods.get("FistOfWarCooldown").flat;
        let call = mods.get("AncestralCallCooldown").flat;
        let (source, cooldown) = if self.skill.slam && fist > 0. {
            (
                if empowered {
                    "AncestralEmpowermentCombined"
                } else {
                    "FistOfWar"
                },
                fist,
            )
        } else if empowered {
            ("AncestralEmpowerment", 0.)
        } else if call > 0. && !self.skill.channel {
            ("AncestralCall", call)
        } else {
            return None;
        };
        // CalcOffence caps the sum of the alternating and cooldown-based uptimes.
        let alternating = if empowered { 0.5 } else { 0. };
        let periodic = if cooldown > 0. {
            (speed * cooldown).recip().min(1.)
        } else {
            0.
        };
        let fraction = (alternating + periodic).min(1.);
        let effect = 1. + mods.get("AncestralBoostEffect").flat;
        // CalcSetup grants more damage to slams and extra targets to strikes.
        let more = if self.skill.slam { 0.3 * effect } else { 0. };
        let average = 1. + more * fraction;
        let maximum = 1. + more;
        let best = b.warcry_max_hit();
        let inc = mods.get("AncestralBoostDamage").inc;
        let weight = if best || self.skill.final_strike && mods.get("BoostFinalStrike").flat > 0. {
            1.
        } else {
            fraction
        };
        mods.0.entry("Damage").or_default().inc += inc * weight;
        let area = mods.get("AncestralBoostAreaOfEffect").inc
            + if self.skill.slam { 25. * effect } else { 0. };
        mods.0.entry("AreaOfEffect").or_default().inc += area * weight;
        // calcAncestralBoost sets the global DamageEffect. The weapon
        // pass reads its own unchanged multiplier. Only the increased
        // damage above feeds the pinned main-hand and off-hand hits.
        Some(AncestralBoost {
            fist_average: (empowered && fist > 0.).then_some(1. + more * periodic),
            cooldown: (cooldown > 0.).then_some(cooldown),
            selected: if best { maximum } else { average },
            source,
            bonus: more,
            uptime: fraction * 100.,
            average,
            maximum,
            targets: (self.skill.strike && !self.skill.slam).then_some(1 + 2 * effect as u32),
        })
    }

    pub(super) fn form(&self) -> Option<Form> {
        self.skill.form
    }
    pub(super) fn apply_form(&self, mods: &mut Mods, level: i32) {
        if let Some(form) = self.skill.form {
            form.apply(mods, level);
        }
    }
    pub fn parry_grant(&self) -> Option<&'static str> {
        self.parry_grant
    }
    pub fn uses_staff(&self) -> bool {
        self.main.weapon.kind == "Staff"
    }
    pub(super) fn usable_with_weapon(&self, grenades: bool) -> bool {
        !self.requires_grenade_override || grenades
    }
    pub fn can_exert_strike(&self) -> bool {
        self.skill.warcry_eligible && self.skill.single_target
    }
    pub fn can_exert_slam(&self) -> bool {
        self.skill.warcry_eligible && self.skill.slam
    }
    pub fn can_empower(&self) -> bool {
        self.skill.empower
    }
    pub fn hit_recently(&self) -> bool {
        !self.skill.no_hit
            && !self.skill.ailment_only
            && !self.active.loading
            && !self.is_trap()
            && !self.is_totem()
    }
    pub fn direct_attack(&self) -> bool {
        self.skill.direct_source() && !self.is_totem() && self.active.socket.is_none()
    }
    pub fn is_trap(&self) -> bool {
        self.skill.trap
    }
    pub fn is_ballista_skill(&self) -> bool {
        self.skill.ballista_skill
    }
    pub fn is_arrow(&self) -> bool {
        self.skill.arrow
    }
    pub fn is_totem(&self) -> bool {
        self.skill.totem.is_some()
            || self.active.totem.is_some()
            || game().skills.meta.totems.contains_key(&self.active.id)
    }
    pub fn channel(&self) -> bool {
        self.skill.channel
    }
    pub fn selected(
        b: &Build,
        items: &[Item],
        selected: Option<Selection>,
        weapon_default: bool,
        hollow_palm: bool,
    ) -> Option<Self> {
        let data = &game().skills;
        let weapon = |slot: &str| {
            items
                .iter()
                .find(|it| it.slot.as_deref().is_some_and(|s| s.starts_with(slot)))
        };
        let main = match weapon("Weapon 1") {
            Some(item) => equipped_weapon(&item.raw)?,
            None => data.unarmed.get(&b.plan.class().id)?,
        };
        let other = weapon("Weapon 2").map(|it| item_base(&it.raw));
        let off = weapon("Weapon 2").and_then(|item| equipped_weapon(&item.raw));
        let off_kind = match (other, off) {
            (_, Some(w))
                if w.kind == main.kind
                    && matches!(
                        main.kind.as_str(),
                        "One Hand Mace" | "One Hand Sword" | "Dagger"
                    ) =>
            {
                w.kind.as_str()
            }
            (Some(name), None)
                if main.kind == "Bow"
                    && game()
                        .item_bases
                        .get(name)
                        .is_some_and(|b| b.kind == "Wand") =>
            {
                "Unarmed"
            }
            (Some(name), None) if data.sceptres.contains_key(name) => "Unarmed",
            (Some(name), None) => match data.offhands.get(name)?.as_str() {
                "Quiver" if main.kind == "Bow" => "Unarmed",
                "Shield"
                    if matches!(
                        main.kind.as_str(),
                        "One Hand Mace" | "One Hand Sword" | "Dagger" | "Spear" | "Unarmed"
                    ) =>
                {
                    "Any"
                }
                "Focus"
                    if matches!(
                        main.kind.as_str(),
                        "One Hand Mace" | "One Hand Sword" | "Dagger" | "Spear" | "Unarmed"
                    ) =>
                {
                    "Unarmed"
                }
                _ => return None,
            },
            (None, None) => "Unarmed",
            _ => return None,
        };
        let grants = main
            .defaults
            .get(off_kind)
            .or_else(|| main.defaults.get("Any"))?;
        let shield = weapon("Weapon 2")
            .and_then(|item| items::armour(&item.raw))
            .and_then(|a| a.grant.as_deref());
        let shield_default = match shield {
            Some("Raise Shield") => Some("ShieldBlockPlayer"),
            Some("Parry") => Some("ParryPlayer"),
            _ => None,
        };
        let parry = |w: &'static Weapon, slot: &str| {
            let (id, off_only, implicit) = w.parry.as_ref()?;
            if *off_only && slot == "Weapon 1" {
                return None;
            }
            let raw = &weapon(slot)?.raw;
            if raw
                .lines()
                .any(|l| l.contains("{disabled}") && l.ends_with("Grants Skill: Parry"))
            {
                return None;
            }
            (*implicit || raw.lines().any(|l| l.trim() == "Grants Skill: Parry"))
                .then_some(id.as_str())
        };
        let weapon_parry =
            parry(main, "Weapon 1").or_else(|| off.and_then(|w| parry(w, "Weapon 2")));
        let mut active = match selected {
            Some(active) => active,
            // CalcSetup falls back to Punch if the weapon grants no active
            // skill. The equipped talisman still supplies the damage and speed.
            None if weapon_default && main.kind == "Talisman" && grants.is_empty() => {
                Selection::default_attack("MeleeUnarmedPlayer")
            }
            // The unarmed fallback exists only for a build with no active
            // groups. It is not a granted attack for triggering other skills.
            None if weapon_default
                && main.kind == "Unarmed"
                && shield_default.is_none()
                && b.socket_groups().next().is_some() =>
            {
                return None;
            }
            None if weapon_default => {
                let default = shield_default
                    .filter(|_| main.kind == "Unarmed")
                    .or_else(|| grants.first().map(String::as_str))?;
                Selection::default_attack(default)
            }
            None => return None,
        };
        let skill = data.attack(&active.id, active.part)?;
        let shield_attack = skill.weapons.iter().any(|k| k == "Shield");
        let valid_weapon = if shield_attack {
            shield.is_some()
        } else {
            skill.weapons.is_empty()
                || skill.weapons.contains(&main.kind)
                || (active.id == "MeleeUnarmedPlayer" && weapon_default)
        };
        // The active tree and equipped keystones are resolved after the
        // weapon pass. Defer the extra permission only for a real martial
        // main hand. A wand is not present in the martial weapon table.
        let requires_grenade_override =
            !valid_weapon && skill.grenade && weapon("Weapon 1").is_some();
        let empty_hands = weapon("Weapon 1").is_none() && weapon("Weapon 2").is_none();
        // Reject unusable attacks before selecting the action. Reserved
        // skills can still supply a buff without a usable attack.
        let hollow_palm = hollow_palm && skill.weapons.iter().any(|w| w == "Staff");
        let as_mace = empty_hands
            && skill.weapons.iter().any(|w| w == "One Hand Mace")
            && items
                .iter()
                .filter(|item| item.slot.as_deref() == Some("Gloves"))
                .any(|g| {
                    item_lines(&g.raw)
                        .skip(1)
                        .any(|s| s.eq_ignore_ascii_case(MACE_UNARMED))
                });
        let unarmed_override = !valid_weapon && (hollow_palm || as_mace);
        if (!valid_weapon && !requires_grenade_override && !unarmed_override)
            || (skill.dual_only && off.is_none())
        {
            return None;
        }
        // Display grants from a weapon implicit follow the same level cap
        // as the default attacks shared by every base of that weapon type.
        let implicit_parry = weapon_parry == Some(active.id.as_str());
        // An explicit saved strike can be enabled by the empty-hand
        // permission below. Without an item grant its own level survives.
        if (skill.granted || implicit_parry) && !unarmed_override {
            let granted = if shield_attack {
                shield_default == Some(active.id.as_str())
            } else {
                implicit_parry || grants.contains(&active.id)
            };
            if !granted {
                return None;
            }
            active.level = skill.granted_level(b, &active.id)?;
            // CalcSetup replaces the placeholder gem with the weapon grant.
            active.quality = 0.;
        }
        let level = skill.levels.get(active.level.checked_sub(1)?)?;
        let enemy = Enemy::read(b)?;
        Some(Self {
            requires_grenade_override,
            hollow_palm,
            empty_hands,
            use_gloves: false,
            glove_damage: None,
            active,
            skill,
            level,
            parry_grant: weapon_parry
                .or(shield_default.filter(|id| *id == "ParryPlayer"))
                .or_else(|| {
                    grants
                        .iter()
                        .any(|g| g == "ParrySwordPlayer")
                        .then_some("ParrySwordPlayer")
                }),
            main: Hand::new(main),
            shield_values: [0.; 2],
            off: off.map(Hand::new),
            enemy,
        })
    }

    pub(super) fn has_glove_damage(&self) -> bool {
        self.glove_damage.is_some()
    }
    pub(super) fn facebreaker(&mut self, line: &str, b: &Build) -> bool {
        if !self.empty_hands {
            return false;
        }
        let text = line.to_ascii_lowercase();
        match text.as_str() {
            MACE_UNARMED => {}
            "unarmed attacks that would use an equipped one hand mace's damage use this item's damage" =>
            {
                self.use_gloves = true;
            }
            _ => {
                let Some((base, extra)) = text
                    .strip_prefix("has ")
                    .and_then(|s| s.strip_suffix(" per boss's face broken"))
                    .and_then(|s| s.split_once(" damage, "))
                else {
                    return false;
                };
                let Some((base, kind)) = base.rsplit_once(' ') else {
                    return false;
                };
                let Some(index) = TYPES.iter().position(|t| t.eq_ignore_ascii_case(kind)) else {
                    return false;
                };
                let range = |s: &str| -> Option<[f64; 2]> {
                    let (a, z) = s.split_once(" to ")?;
                    Some([
                        f64::from(a.parse::<u32>().ok()?),
                        f64::from(z.parse::<u32>().ok()?),
                    ])
                };
                let (Some(base), Some(per)) = (range(base), range(extra)) else {
                    return false;
                };
                let count = f64::from(b.skill_counter("configBossFaceBroken"));
                let damage = self.glove_damage.get_or_insert([[0.; 2]; 5]);
                damage[index] = std::array::from_fn(|i| base[i] + per[i] * count);
            }
        }
        true
    }
    fn hand(&mut self, slot: &str) -> Option<&mut Hand> {
        if self.level.shield.is_some() {
            return None;
        }
        if slot.starts_with("Weapon 1") {
            Some(&mut self.main)
        } else if slot.starts_with("Weapon 2") {
            self.off.as_mut()
        } else {
            None
        }
    }
    pub fn quality(&mut self, slot: &str, q: f64) {
        if let Some(h) = self.hand(slot) {
            h.quality = q;
        }
    }
    pub fn local(&mut self, slot: &str, m: &'static EffectMod, scale: f64) -> bool {
        if let Some(h) = self.hand(slot) {
            if m.stat == "ReloadSpeed" && h.weapon.reload.is_none() {
                return false;
            }
            h.local.add(m, scale);
            true
        } else {
            false
        }
    }
    pub fn ailment_effects(&self, mods: &Mods, effects: &mut Mods) {
        let lv = self.active.effective_level(mods, self.skill.levels.len());
        self.active.apply_ailments(
            effects,
            &self.skill.levels[lv - 1].buildup,
            &self.skill.ailment_mods,
        );
    }
    pub fn periodic(&self) -> Option<&damage::Periodic> {
        self.level.periodic.as_ref()
    }
    pub fn applies(&self, m: &EffectMod) -> bool {
        let mask = self.skill.flags
            | if self.level.shield.is_some() {
                0
            } else {
                self.main.weapon.flags
            };
        if m.flags & mask != m.flags {
            return false;
        }
        // CalcOffence reports the modifier even for parts with no timer.
        if matches!(
            m.stat.as_str(),
            "Duration" | "PrimaryDuration" | "SecondaryDuration" | "TertiaryDuration"
        ) {
            return true;
        }
        if projectile::applies(m) {
            return self.skill.trajectory.is_some();
        }
        if m.stat == "ProjectileSpeed" {
            return self.skill.flags & game().skills.projectile_flag != 0 && m.kind != "BASE";
        }
        if (m.attack_keyword || m.flags & game().skills.attack_flag != 0)
            && m.scaling.is_some()
            && m.kind == "BASE"
            && RANGES.iter().any(|pair| pair.contains(&m.stat.as_str()))
        {
            return true;
        }
        if m.stat == "IceCrystalLife" {
            return self.skill.crystal_life.is_some() && m.kind != "BASE";
        }
        if damage::hit_modifier(m)
            || offence::applies_cost(m)
            || damage::applies(m)
            || ailments::applies(m)
            || recovery::applies(m)
        {
            return true;
        }
        match m.stat.as_str() {
            "Multiplier:ExtraConsumablePowerCharges" => self.uses_staff(),
            "TotemPlacementSpeed"
            | "TotemActionSpeed"
            | "TotemLife"
            | "TotemDuration"
            | "ActiveTotemLimit"
            | "DamageLifeLeechToPlayer" => self.is_totem(),
            "AdditionalStrikeTarget" => {
                self.skill.melee && self.skill.single_target && !self.skill.vaal
            }
            "MeleeWeaponRange" | "UnarmedRange" | "MeleeWeaponRangeMetre" | "UnarmedRangeMetre" => {
                self.skill.melee && self.skill.single_target && m.kind == "BASE"
            }
            "GrenadesUseMainHandMartialWeapon" | "GrenadeActivateTwice" => self.skill.grenade,
            "AncestralEmpowerment" => self.skill.slam && self.skill.warcry_eligible,
            "AlwaysEmpowered" => true,
            "EmpoweredIncrease" | "AncestralBoostDamage" | "AncestralBoostAreaOfEffect" => {
                m.kind == "INC" && self.skill.warcry_eligible
            }
            "PerfectTiming" => self.skill.timing.is_some(),
            "MinPhysicalDamage" | "MaxPhysicalDamage" => m.kind == "MORE",
            "WeaponBaseCritChance" => self.main.weapon.kind != "Unarmed",
            "CullPercent" => m.kind == "INC",
            "ManaCostBase" => m.kind == "BASE",
            "CooldownRecoveryFromTemporalis" => self.level.cooldown.is_some(),
            "CooldownChanceNotConsume" | "CooldownRecovery" | "AdditionalCooldownUses" => {
                self.level.cooldown.is_some() || self.active.support_cooldown().is_some()
            }
            "ReloadSpeed" => self.skill.ammo.is_some() && m.kind != "BASE",
            "CrossbowBoltCount" | "ChanceToNotConsumeAmmo" | "InstantReloadChance" => {
                self.skill.ammo.is_some() && m.kind == "BASE"
            }
            "CritChance"
            | "CritMultiplier"
            | "Accuracy"
            | "AccuracyPenalty"
            | "NoAccuracyDistancePenalty" => true,
            "ElementalPenetration"
            | "FirePenetration"
            | "ColdPenetration"
            | "LightningPenetration"
            | "ChaosPenetration"
            | "IgnoreNonNegativeEleRes"
            | "HitsInvertEleResChance" => m.kind == "BASE",
            _ => false,
        }
    }

    pub(super) fn weapon_modifier(&mut self, slot: &str, line: &str) -> bool {
        let Some(hand) = self.hand(slot) else {
            return false;
        };
        match line {
            "no physical damage" => hand.local.add_flat("NoWeaponPhysical", 1.),
            "always hits" => hand.local.add_flat("CannotBeEvaded", 1.),
            "hits with this weapon have no critical damage bonus" => {
                hand.local.add_flat("NoCritMultiplier", 1.)
            }
            "always deals critical hits against heavy stunned enemies" => {
                hand.local.add_flat("CritHeavyStun", 1.)
            }
            "all damage from hits with this weapon contributes to pin buildup" => {
                hand.ailments.add_flat("CanPin", 1.)
            }
            "all damage from hits with this weapon contributes to freeze buildup" => {
                hand.ailments.add_flat("CanFreeze", 1.)
            }
            "all damage from hits with this weapon contributes to chill magnitude" => {
                hand.ailments.add_flat("CanChill", 1.)
            }
            "always poison on hit with this weapon" => hand.ailments.add_flat("AlwaysPoison", 1.),
            _ => {
                if let Some(n) = line
                    .strip_prefix("attacks with this weapon penetrate ")
                    .and_then(|s| s.strip_suffix("% elemental resistances"))
                    .and_then(|s| s.parse::<u32>().ok())
                {
                    hand.local.add_flat("ElementalPenetration", f64::from(n));
                } else if let Some(n) = line
                    .strip_prefix("this weapon's critical hit chance is ")
                    .and_then(|s| s.strip_suffix('%'))
                    .and_then(|s| s.parse::<u32>().ok())
                {
                    hand.local.add_flat("WeaponCritOverride", f64::from(n));
                } else if let Some((low, high)) = line
                    .strip_prefix("attacks with this weapon have added cold damage equal to ")
                    .and_then(|s| s.strip_suffix("% of maximum mana"))
                    .and_then(|s| s.split_once("% to "))
                    && let (Ok(low), Ok(high)) = (low.parse::<u32>(), high.parse::<u32>())
                {
                    hand.cold_per_mana = [f64::from(low), f64::from(high)];
                } else {
                    return false;
                }
            }
        }
        true
    }
    // Full-line flat ranges have two independent rolls, outside the cache's
    // single-variable templates. Only the unqualified form is local to a weapon.
    pub fn added(&mut self, source: &str, line: &str, mods: &mut Mods) -> bool {
        let text = line.to_ascii_lowercase();
        if let Some((range, stat)) = text
            .strip_prefix("hits with this weapon have ")
            .and_then(|v| v.split_once(" added physical damage per "))
            && let Some((low, high)) = range.split_once(" to ")
            && let (Ok(low), Ok(high)) = (low.parse::<u32>(), high.parse::<u32>())
            && let Some(hand) = self.hand(source)
        {
            let bonus = match stat {
                "1% block chance" => &mut hand.physical_per_block,
                "10 spirit" => &mut hand.physical_per_ten_spirit,
                _ => return false,
            };
            bonus[0] += f64::from(low);
            bonus[1] += f64::from(high);
            return true;
        }
        let (text, global) = match text.strip_suffix(" to attacks") {
            Some(t) => (t, true),
            None => (text.as_str(), false),
        };
        let Some((i, [low, high])) = damage::added(text) else {
            return false;
        };
        let target = if !global && let Some(h) = self.hand(source) {
            &mut h.local
        } else {
            mods
        };
        target.add_flat(RANGES[i][0], low);
        target.add_flat(RANGES[i][1], high);
        true
    }

    fn hand_speed(&self, hand: &Hand, mods: &Mods, offhand_time: Option<f64>) -> f64 {
        let shield = self.level.shield.as_ref();
        // CalcOffence overrides the off-hand source rate before applying global speed.
        let time = shield.map_or_else(
            || offhand_time.unwrap_or_else(|| hand.rate().recip()),
            |s| s.time,
        );
        // CalcOffence rounds the combined speed modifier before dividing base time.
        let dual = if self.off.is_some() {
            self.skill.dual_speed
        } else {
            1.
        };
        let speed_mod =
            round(mods.get("Speed").factor().max(0.) * dual * self.skill.part_speed * 100.) / 100.;
        let mut speed = self.level.speed / (time + self.level.extra_time) * speed_mod;
        if !self.is_totem() && !self.skill.triggered && !self.skill.trap {
            speed *= mods.action_speed();
        }
        if !self.skill.independent_cooldown
            && let Some(cd) = offence::cooldown(
                self.level.cooldown,
                self.active.stored_uses(self.level.stored),
                mods,
            )
        {
            speed = speed.min(cd.recip());
        }
        if self.is_totem() {
            speed *= 1. + mods.get("TotemActionSpeed").inc / 100.;
        }
        if !self.skill.channel {
            speed = speed.min(offence::TICK_RATE);
        }
        speed
    }
    fn weapon_roll(
        &self,
        hand: &Hand,
        global: &mut Mods,
        base_accuracy: f64,
        crit: f64,
    ) -> (f64, f64, f64, offence::Critical) {
        let local = &hand.local;
        global.extend_stats(
            local,
            &[
                "Accuracy",
                "CritMultiplier",
                "NoCritMultiplier",
                "ElementalPenetration",
            ],
        );
        if local.get("CritHeavyStun").flat > 0. && global.get("EnemyHeavyStunned").flat > 0. {
            global.add_flat("CritChanceOverride", 100.);
        }
        let accuracy = global.get("Accuracy").value(base_accuracy).floor().max(0.);
        let confirm = if !self.active.loading && (self.skill.always_hit || self.skill.ailment_only)
            || local.get("CannotBeEvaded").flat > 0.
        {
            100.
        } else {
            self.enemy.hit_chance(accuracy, global)
        };
        let hit_chance = if !self.active.loading && self.skill.ailment_only {
            100.
        } else {
            self.enemy.after_block(confirm, true, global)
        };
        let roll = critical(global, crit, confirm, false);
        (accuracy, confirm, hit_chance, roll)
    }
    fn non_hit_weapon(
        &self,
        mut mods: Mods,
        accuracy: f64,
        speed: f64,
        repeatable: bool,
    ) -> ActionRoll {
        let base_crit = self.main.base_crit(&mods);
        let (accuracy, accuracy_hit_chance, hit_chance, roll) =
            self.weapon_roll(&self.main, &mut mods, accuracy, base_crit);
        ActionRoll::new(
            &self.enemy,
            &mods,
            roll,
            hit_chance,
            repeatable,
            Some(WeaponRoll {
                speed,
                accuracy,
                accuracy_hit_chance,
            }),
        )
    }
    fn calculate_hand(
        &self,
        hand: &Hand,
        mods: &mut Mods,
        base_accuracy: f64,
        stats: &Stats,
        offhand_time: Option<f64>,
    ) -> HandHit {
        let mut global = mods.clone();
        let weapon = hand.weapon;
        let shield = self.level.shield.as_ref();
        let crit = self
            .level
            .crit
            .unwrap_or_else(|| shield.map_or_else(|| hand.base_crit(mods), |s| s.crit));
        let speed = self.hand_speed(hand, mods, offhand_time);
        let (accuracy, confirm, hit_chance, roll) =
            self.weapon_roll(hand, &mut global, base_accuracy, crit);
        // CalcOffence adds the reroll modifier to the skill's shared list.
        // Local weapon bonuses stay on this hand's private copy.
        if roll.shared_bonus_percent != 0. && self.off.is_some() {
            mods.0.entry("RerollCritMultiplier").or_default().more *=
                1. + roll.shared_bonus_percent / 100.;
        }
        let (crit_chance, crit_multiplier) = (roll.chance, roll.multiplier);
        let mut base = if self.use_gloves && self.skill.weapons.iter().any(|w| w == "One Hand Mace")
        {
            self.glove_damage.unwrap_or_default()
        } else {
            weapon.damage
        };
        if let Some(s) = shield {
            base = [[0.; 2]; 5];
            let rating = self.shield_values[0] + if s.evasion { self.shield_values[1] } else { 0. };
            base[0] =
                std::array::from_fn(|j| s.base[j] + s.added[j] * (rating / s.divisor).floor());
        }
        base = hand.damage(base, stats);
        // Penetrate uses only this weapon's flat accuracy before Dexterity,
        // global accuracy and distance falloff. Both endpoints get the bonus.
        let physical = (hand.local.get("Accuracy").flat
            * (global.get("WeaponAccuracyAsPhysical").flat / 100.))
            .ceil();
        for value in &mut base[0] {
            *value += physical;
        }
        for (range, keys) in base.iter_mut().zip(RANGES) {
            for (v, key) in range.iter_mut().zip(keys) {
                *v = (*v + global.get(key).flat) * self.level.multiplier;
            }
        }
        // A ground effect with hit=false has no source ranges. This differs
        // from fakeHit, which retains rolls for ignite or poison.
        if self.skill.no_hit {
            base = [[0.; 2]; 5];
        }
        let more = if self.off.is_some() {
            self.skill.dual_damage
        } else {
            1.
        };
        let damage::Hit {
            breakdown,
            raw,
            damage,
            critical: crit_damage,
            average: average_hit,
        } = damage::hit(
            base,
            self.skill.conversion,
            &global,
            &self.enemy,
            roll,
            more,
        );
        let average_hit = if self.skill.ailment_only {
            0.
        } else {
            average_hit
        };
        HandHit {
            breakdown,
            crit_damage,
            raw,
            ailments: Ailments {
                threshold: self.enemy.threshold,
                ..Default::default()
            },
            accuracy: accuracy as i32,
            accuracy_hit_chance: confirm,
            hit_chance,
            crit_chance,
            crit_multiplier,
            speed,
            damage,
            average_hit,
            average_damage: average_hit * hit_chance / 100.,
        }
    }

    // CalcOffence applies the server tick limit before accounting for downtime.
    fn crossbow(&self, ammo: &Ammo, mods: &Mods, main: &mut HandHit) -> Option<Crossbow> {
        let firing_rate = main.speed;
        let bolts =
            f64::from(*ammo.bolts.get(self.active.level - 1)?) + mods.get("CrossbowBoltCount").flat;
        // Item.lua rounds after local attack and reload speed. Global increases
        // then stack additively, before the ammo and support multipliers.
        let speeds = ["ReloadSpeed", "Speed"];
        let local = self.main.local.combined(&speeds).factor();
        let base = round(self.main.weapon.reload? / local * 100.) / 100.;
        let reload_time = base / (mods.combined(&speeds).factor() * ammo.reload);
        if !reload_time.is_finite() || reload_time <= 0. || firing_rate <= 0. || bolts < 0. {
            return None;
        }
        let instant_chance = mods.get("InstantReloadChance").flat.min(100.);
        let conserve_chance = mods.get("ChanceToNotConsumeAmmo").flat;
        let effective_reload_time = reload_time * (1. - instant_chance / 100.);
        let effective_bolts =
            (conserve_chance < 100.).then(|| bolts / (1. - conserve_chance.max(0.) / 100.));
        let firing_time = effective_bolts.unwrap_or(0.) / firing_rate;
        main.speed = effective_bolts.map_or(firing_rate, |n| {
            if n == 0. {
                0.
            } else {
                n / (firing_time + effective_reload_time)
            }
        });
        Some(Crossbow {
            bolts,
            effective_bolts,
            firing_rate,
            firing_time,
            reload_time,
            reload_rate: reload_time.recip(),
            effective_reload_time,
            conserve_chance,
            instant_chance,
        })
    }

    pub fn calculate(
        mut self,
        b: &Build,
        out: &mut Stats,
        mut mods: Mods,
        periodic_mods: Mods,
        infernal: Option<spells::InfernalCry>,
    ) {
        let hollow = self.hollow_palm;
        let mace = self.skill.weapons.iter().any(|w| w == "One Hand Mace");
        if !self.usable_with_weapon(mods.get("GrenadesUseMainHandMartialWeapon").flat > 0.) {
            out.omitted.push((
                self.skill.name.clone(),
                "This weapon requires Trarthan Ingenuity to use grenades.".into(),
            ));
            return;
        }
        // Keep the off hand through item parsing so its local rolls stay
        // on that weapon. Only the main hand contributes a grenade hit.
        if self.requires_grenade_override {
            self.off = None;
        }
        self.active.report_main(out);
        let rule = match self.active.id.as_str() {
            "ElementalExpressionTriggeredPlayer" => {
                Some(triggers::Rule::Expression(&self.skill.label))
            }
            "HollowResonancePlayer" => Some(triggers::Rule::Resonance),
            "RainOfBladesTriggeredPlayer" => Some(triggers::Rule::FallingBlade),
            _ => None,
        };
        if self.skill.triggered && rule.is_none() && self.skill.support_trigger.is_none() {
            triggers::unconfigured(out, &self.skill.name);
        }
        let creature_level = self.active.creature_level(&mods);
        self.active.level = self.active.effective_level(&mods, self.skill.levels.len());
        self.level = &self.skill.levels[self.active.level - 1];
        // CalcSetup supplies a second unarmed source as though using a
        // staff. The character still has no equipped weapon in either slot.
        if hollow && !self.skill.main_only {
            self.off = Some(Hand::new(self.main.weapon));
        }
        if hollow && !(self.use_gloves && mace) {
            let Some(&[min, max]) = game().skills.hollow_palm.get(self.active.level - 1) else {
                out.omitted.push((
                    self.skill.name.clone(),
                    "Hollow Palm damage unavailable at this level".into(),
                ));
                return;
            };
            mods.add_flat("PhysicalMin", min);
            mods.add_flat("PhysicalMax", max);
        }
        if b.enemy() != "None" && self.skill.unique_damage != 0. {
            mods.0.entry("Damage").or_default().more *= 1. + self.skill.unique_damage / 100.;
        }
        if self.level.life > 0 {
            mods.add_flat("BaseLifeCost", f64::from(self.level.life));
        }
        let stages = f64::from(
            self.active
                .stages
                .min(self.skill.stage_limit(self.active.quality)),
        );
        if stages > 0. {
            mods.0.entry("Damage").or_default().more *=
                1. + self.skill.stage_damage * stages / 100.;
            mods.add_flat("DamageGainAsFire", self.skill.stage_fire * stages);
            mods.0.entry("DPS").or_default().more *= 1. + self.skill.stage_dps * stages / 100.;
        }
        // CalcTools builds quality stats on each part, including the
        // initial strike where the stat set has no base elemental gain.
        let gain = self.skill.windstorm_gain + self.active.quality_value("WhirlwindGainAsElement");
        if gain > 0. {
            for (key, active) in [
                "DamageGainAsCold",
                "DamageGainAsFire",
                "DamageGainAsLightning",
            ]
            .into_iter()
            .zip(b.whirlwind_buffs())
            {
                if active {
                    mods.add_flat(key, gain);
                }
            }
        }
        if let Some((base, limit)) = self.skill.whirlwind {
            out.whirlwind_limit = Some(limit + 1);
            let extra = b.whirlwind_stages().saturating_sub(1).min(limit);
            let per_stage = base + self.active.quality_value("WhirlwindDamagePerStage");
            mods.0.entry("Damage").or_default().more *= 1. + per_stage * f64::from(extra) / 100.;
        }
        if self.skill.ailment_only {
            mods.add_flat("AilmentOnly", 1.);
        }
        if self.skill.can_cull {
            mods.add_flat("CanCull", 1.);
        }
        self.active
            .apply_ailments(&mut mods, &self.level.buildup, &self.skill.ailment_mods);
        let stored = self.active.stored_uses(self.level.stored);
        let multiplier = self.active.apply_main(
            &mut mods,
            self.skill.flags,
            self.enemy.distance,
            stored,
            out,
        );
        if self.skill.melee && self.skill.single_target {
            let reach = std::iter::once(&self.main)
                .chain(self.off.as_ref())
                .map(|hand| hand.reach(&mods) + mods.get("StrikeRange").flat)
                .fold(100., f64::min);
            out.weapon_range_metres = Some((reach + 2.) / 10.);
            out.strike_targets = Some(1 + mods.get("AdditionalStrikeTarget").flat as u32);
        }
        // The final strike tag belongs to the selected stat set. A later
        // explosion or projectile on the same gem can be non-final again.
        let boosted_final = self.skill.final_strike && mods.get("BoostFinalStrike").flat > 0.;
        if !self.skill.final_strike {
            let speed = mods.get("NonFinalStrikeSpeed").inc;
            mods.0.entry("Speed").or_default().inc += speed;
        } else if boosted_final {
            mods.add_flat("SkillEmpowered", 1.);
        }
        offence::ruthless(b, &mut mods);
        if self.enemy.distance <= 20. {
            let penalty = mods.get("CloseAccuracy").more;
            mods.0.entry("Accuracy").or_default().more *= penalty;
        }
        out.duration_modifiers = Some(self.skill.durations.modifiers(&mods));
        if !self.active.loading {
            out.ice_crystal_life =
                self.skill.crystal_life.as_ref().map(|values| {
                    values[self.active.level - 1] * mods.get("IceCrystalLife").factor()
                });
        }
        if !self.active.loading {
            out.skill_durations = offence::durations(
                &self.skill.durations,
                &mods,
                self.active.level,
                self.active.quality,
            );
            out.detonation_time = self.skill.detonation.as_ref().map(|d| d.time(&mods));
            out.skill_movement = self.skill.movement.as_ref().map(|m| m.retained(&mods));
            out.armour_break_per_hit = mods.get("ArmourBreakPerHit").value(0.);
            // A skill socketed in Ancestral Warrior Totem retains its own
            // flat break, but does not grant the player its global buff.
            if self.active.totem.is_none() {
                out.can_armour_break |=
                    out.armour_break_per_hit > 0. || mods.get("QualityCanArmourBreak").flat > 0.;
            }
            // Freezing Salvo has a SealCount modifier but does not set
            // HasSeals. CalcOffence never computes its recharge timing.
            out.native_seals = self
                .skill
                .native_seals
                .map(|base| base + mods.get("QualitySealCount").flat);
        }
        if b.fully_broken() {
            let more = mods.get("BrokenArmourStun").more;
            mods.0.entry("EnemyHeavyStunBuildup").or_default().more *= more;
        }
        rage::apply_hit(b, out.rage, &mut mods, true, false);
        offence::conditional_damage(
            b,
            out,
            &mut mods,
            self.skill.melee,
            false,
            self.skill.elemental,
        );
        if self.uses_staff() {
            for (stat, bonus) in [
                ("LightningMin", "StaffLightningMin"),
                ("LightningMax", "StaffLightningMax"),
            ] {
                mods.add_flat(
                    stat,
                    mods.get(bonus).flat * f64::from(out.removable_charges[0]),
                );
            }
        }
        if self.skill.barrageable
            && !self.is_totem()
            && !self.skill.triggered
            && !self.active.loading
        {
            offence::barrage(b, out, &mut mods);
        }
        let burst_hits = mods.0.get("FlickersPerPowerConsumed").copied().map(|m| {
            let scale = 1.
                + (mods.get("ConsumedChargeEffect").flat
                    + mods.get("ConsumedPowerChargeEffect").flat)
                    / 100.;
            let extra = m.flat * scale * f64::from(out.removable_charges[0]);
            // Flicker Strike's preDamageFunc uses a 3.85x repeat rate. The
            // first strike uses normal speed, so average their durations.
            let count = 1. + extra;
            mods.0.entry("Speed").or_default().more *=
                round(100. * count / (1. + extra / 3.85)) / 100.;
            count
        });
        // A trap tool or the ThrowsTrap tag alone does not grant KeywordFlag.Trap.
        if self.skill.trap {
            let multiplier = mods.get("TrapDamage").more;
            mods.0.entry("Damage").or_default().more *= multiplier;
        }
        let perfect_timing = self
            .skill
            .timing
            .map(|base| base * mods.get("PerfectTiming").factor());
        if self.skill.perfect {
            let bonus = mods.get("PerfectTimingDamage").flat;
            mods.0.entry("Damage").or_default().more *= 1. + bonus / 100.;
        }
        let ward_base = self.level.ward
            + (mods.get("WardCostBase").flat * (f64::from(out.ward) * 0.01)).ceil() as i32;
        if !self.active.loading {
            if let Some(path) = &self.skill.trajectory {
                path.calculate(b, out, &mut mods, self.active.level, self.active.quality);
            }
            out.projectile_speed = damage::apply_projectile_mods(&mut mods, self.skill.flags);
        }
        let action_costs = |uses| {
            costs(
                &mods,
                self.level.mana,
                self.level.mana_per_minute,
                ward_base,
                0,
                multiplier,
                uses,
            )
        };
        let dex = out.attributes[1];
        let accuracy = (b.level() - 1) as f64 * game().enemies.accuracy_per_level
            + dex as f64
                * mods.inherent_multiplier("NoDexBonusToAccuracy")
                * mods.override_or("DexAccBonusOverride", game().dex_accuracy);
        if let Some(rule) = game().skills.meta.totems.get(&self.active.id) {
            let mut totem = rule.stats(
                b,
                &mods,
                self.active.level,
                creature_level,
                Some(self.active.quality),
            );
            totem.placement_cooldown = offence::cooldown(self.level.cooldown, stored, &mods);
            let speed = self.hand_speed(&self.main, &mods, None);
            totem.placement = Some(Placement {
                gem_level: self.active.level,
                name: self.skill.name.clone(),
                speed,
                costs: action_costs(totem.placement_rate),
            });
            out.totem = Some(totem);
            recovery::non_hit(out, &mods, true);
            out.non_hit_roll =
                Some(self.non_hit_weapon(mods, accuracy, speed, self.skill.repeatable));
            return;
        }
        if let Some(link) = &self.active.totem {
            out.totem = Some(link.stats(b, &mods, out));
        }
        if let Some(t) = &self.skill.totem {
            let mut totem = t.stats(b, &mods, self.active.level);
            totem.placement = t.cast.map(|cast| Placement {
                gem_level: self.active.level,
                name: self.skill.name.clone(),
                speed: round(mods.combined(&["Speed", "TotemCastSpeed"]).factor() * 100.)
                    / (100. * cast),
                costs: action_costs(totem.placement_rate),
            });
            out.totem = Some(totem);
            if let Some(roll) = &t.roll {
                out.non_hit_roll = Some(roll.calculate(&self.enemy, &mods, 0.));
                recovery::non_hit(out, &mods, true);
                return;
            }
        }
        if self.active.loading {
            if let Some(ammo) = &self.skill.ammo {
                let rate = self.main.rate();
                let speed = rate * round(mods.get("Speed").factor().max(0.) * 100.) / 100.
                    * mods.action_speed();
                let costs = action_costs(speed);
                recovery::non_hit(out, &mods, false);
                out.skill_movement = ammo.movement.as_ref().map(|m| m.retained(&mods));
                out.non_hit_roll =
                    Some(self.non_hit_weapon(mods, accuracy, speed, ammo.repeatable));
                out.loading = Some(LoadAction {
                    gem_level: self.active.level,
                    name: ammo.name.clone(),
                    speed,
                    mana_cost: costs.mana,
                    costs,
                    dps: 0.,
                });
            }
            return;
        }
        if ward_base != 0
            || mods.get("LifeCostStep").flat > 0.
            || mods.get("AddedPhysicalFromLifeCost").flat > 0.
        {
            let upfront = action_costs(0.);
            damage::from_life_cost(&mut mods, upfront.life);
            let ward = f64::from(upfront.ward);
            for (index, key) in [
                (0, "PhysicalDamagePerWardCost"),
                (2, "ColdDamagePerWardCost"),
            ] {
                let value = (mods.get(key).flat * (ward * 0.01)).ceil();
                for stat in RANGES[index] {
                    mods.add_flat(stat, value);
                }
            }
        }
        if let Some(t) = &out.totem {
            mods.add_flat("TotemAttack", 1.);
            mods.add_flat("TotemsSummoned", t.ailment_sources);
        }
        if self.level.gain_cold != 0. {
            mods.add_flat("DamageGainAsCold", self.level.gain_cold);
        }
        if self.level.gain_fire != 0. {
            mods.add_flat("DamageGainAsFire", self.level.gain_fire);
        }
        if infernal.is_some()
            || mods.get("FistOfWarCooldown").flat > 0.
            || mods.get("AncestralCallCooldown").flat > 0.
            || mods.get("AncestralEmpowerment").flat > 0.
        {
            let main_speed = self.hand_speed(&self.main, &mods, None);
            let speed = self.off.as_ref().map_or(main_speed, |off| {
                2. / (main_speed.recip()
                    + self.hand_speed(off, &mods, self.level.offhand_time).recip())
            });
            out.ancestral = self.ancestral(b, &mut mods, speed);
            if let Some(targets) = &mut out.strike_targets
                && let Some(ancestral) = out.ancestral.as_mut().and_then(|a| a.targets.as_mut())
            {
                *targets += *ancestral - 1;
                *ancestral = *targets;
            }
            if let Some(cry) = infernal {
                let result = cry.calculate(b, speed, out);
                if self.skill.melee {
                    mods.add_flat("DamageGainAsFire", result.fire_gain);
                }
                out.infernal = Some(result);
            }
        }
        // Infernal Cry and ancestral boosts overlap. PoB uses the highest
        // uptime, and separately checks the Empowered condition for damage.
        if boosted_final && out.ancestral.is_none() {
            if !self.skill.slam
                && let Some(targets) = &mut out.strike_targets
            {
                *targets += 2 * (1. + mods.get("AncestralBoostEffect").flat) as u32;
            }
            let inc = mods.get("AncestralBoostDamage").inc;
            mods.0.entry("Damage").or_default().inc += inc;
            let area = mods.get("AncestralBoostAreaOfEffect").inc;
            mods.0.entry("AreaOfEffect").or_default().inc += area;
        }
        let uptime = if (boosted_final || mods.get("AlwaysEmpowered").flat > 0.)
            && self.skill.warcry_eligible
        {
            100.
        } else {
            out.ancestral
                .as_ref()
                .map_or(0., |t| t.uptime)
                .max(out.infernal.as_ref().map_or(0., |cry| cry.uptime))
        };
        if uptime > 0. {
            let increased = if offence::empowered(b, &mods) {
                mods.get("EmpoweredIncrease").inc
            } else {
                0.
            };
            let weight = if b.warcry_max_hit() {
                1.
            } else {
                uptime / 100.
            };
            mods.0.entry("Damage").or_default().inc += increased * weight;
            out.empowered = Some(EmpoweredHit {
                uptime,
                increased,
                boosted_final,
                boosted_damage: mods.get("AncestralBoostDamage").factor(),
            });
        }
        if !self.active.loading {
            out.area = self.skill.area.as_ref().and_then(|a| {
                a.apply_conditions(&mut mods, b, out);
                a.calculate(&mods, self.active.level, self.active.quality, stages)
            });
        }
        damage::finish_skill_multipliers(&mut mods, 0.);
        if b.condition("EnemyHeavyStunned") {
            mods.add_flat("EnemyHeavyStunned", 1.);
        }
        let mut main = self.calculate_hand(&self.main, &mut mods, accuracy, out, None);
        let crossbow = if let Some(ammo) = &self.skill.ammo {
            let Some(cycle) = self.crossbow(ammo, &mods, &mut main) else {
                return;
            };
            Some(cycle)
        } else {
            None
        };
        let mut off = self
            .off
            .as_ref()
            .map(|w| self.calculate_hand(w, &mut mods, accuracy, out, self.level.offhand_time));
        let cooldown = offence::cooldown(self.level.cooldown, stored, &mods);
        let trigger = if let Some(grant) = &self.skill.support_trigger {
            grant.calculate(b, out, cooldown, stored, &mods, self.active.trigger_source)
        } else {
            rule.and_then(|r| triggers::calculate(b, out, r, cooldown, stored, &mods))
        };
        if rule.is_some() && trigger.is_none() {
            out.omitted.push((
                self.skill.name.clone(),
                "No eligible trigger source, showing self-cast rate".into(),
            ));
        }
        if let Some(Trigger { rate, .. }) = trigger {
            main.speed = rate;
            if let Some(other) = &mut off {
                other.speed = rate;
            }
        }
        let (speed, average_damage) = if let Some(other) = &off {
            (
                2. / (main.speed.recip() + other.speed.recip()),
                (main.average_damage + other.average_damage) / 2.,
            )
        } else {
            (main.speed, main.average_damage)
        };
        let double_hits = off.is_some() && self.skill.double_hits;
        // Detonating Arrow's explosion has no stage stat of its own. Its
        // release time is zero and CalcOffence caps the resulting hit rate.
        let channel_time = match self.active.id.as_str() {
            "PlasmaBlastAmmoPlayer" | "ShieldChargePlayer" => {
                Some(speed.recip().max(self.skill.min_channel))
            }
            _ => game()
                .stage_limit(&self.active.id)
                .map(|_| (stages / speed).max(self.skill.min_channel)),
        };
        let hits_per_second = if let Some(time) = channel_time {
            let rate = time.recip().min(offence::TICK_RATE);
            if self.active.id != "PlasmaBlastAmmoPlayer" {
                out.hit_timing = Some([time, rate]);
            }
            rate
        } else if self.skill.interval > 0. {
            out.hit_timing = Some([self.skill.interval, self.skill.interval.recip()]);
            self.skill.interval.recip()
        } else {
            speed.min(self.skill.min_channel.recip()) * if double_hits { 2. } else { 1. }
        };
        // Extra detonations scale DPS, after limiting uses by the cooldown.
        // They do not speed up throws or multiply the per-use cost.
        // Salvo sets HasSeals and SealCount, but the pinned SkillStatMap
        // only supplies SealGainFrequency for cast-time-based spell seals.
        let maximum = mods.get("SealCount").flat;
        if maximum > 0. {
            out.seals = Some(Seals {
                maximum,
                cooldown: 0.,
                time_to_full: 0.,
                hit_interval: None,
                burst_damage: None,
                dps_multiplier: mods.get("DPS").factor(),
            });
        }
        let dps = average_damage * hits_per_second * mods.dps_multiplier();
        {
            for (hand, source) in std::iter::once(&mut main)
                .chain(off.iter_mut())
                .zip(std::iter::once(&self.main).chain(self.off.as_ref()))
            {
                if self.skill.no_hit {
                    hand.ailments = Ailments::base(self.enemy.threshold, &mods, hand.crit_chance);
                    continue;
                }
                let mut combined;
                let mods = if source.ailments.0.is_empty() {
                    &mods
                } else {
                    combined = mods.clone();
                    for (key, value) in &source.ailments.0 {
                        combined.add_flat(key, value.flat);
                    }
                    &combined
                };
                hand.ailments = ailments::Source {
                    raw: hand.raw,
                    prevent_elemental: self.active.prevent_ailments(),
                    crit_chance: hand.crit_chance,
                    crit_multiplier: hand.crit_multiplier,
                    hit_chance: hand.hit_chance,
                    rate: hits_per_second,
                    // The instant and trigger paths bypass the per-hand
                    // cooldown assignment in CalcOffence.
                    cooldown: cooldown.filter(|_| self.skill.part_speed != 0. && trigger.is_none()),
                }
                .calculate(
                    &self.enemy,
                    mods,
                    &hand.damage,
                    &hand.crit_damage,
                    self.skill.melee,
                    false,
                );
            }
        }
        // Ammo costs are paid per reload. Unlimited ammunition has no
        // further cost, even though the firing rate stays nonzero.
        let uses = crossbow.as_ref().map_or_else(
            || {
                out.totem.as_ref().map_or_else(
                    || {
                        if speed == 0. {
                            cooldown.map_or(0., f64::recip)
                        } else {
                            speed
                        }
                    },
                    |t| t.placement_rate,
                )
            },
            |x| {
                x.effective_bolts
                    .filter(|n| *n > 0.)
                    .map_or(0., |_| (x.firing_time + x.effective_reload_time).recip())
            },
        );
        let costs = costs(
            &mods,
            self.level.mana,
            self.level.mana_per_minute,
            ward_base,
            0,
            multiplier,
            uses,
        );
        // The crossbow reload pass always restores sustained DPS, including
        // when maximum-hit mode selected per-use damage earlier.
        let per_use = crossbow.is_none()
            && ((self.skill.warcry_eligible && b.warcry_max_hit())
                || self.skill.show_average
                    && trigger.is_none()
                    && (self.is_totem()
                        || self.skill.triggered
                        || cooldown.is_none()
                        || self.skill.part_speed == 0.)
                    && self.skill.interval == 0.);
        let recovery = recovery::calculate(
            b,
            &mods,
            main.recovery_source(&self.main, hits_per_second),
            off.as_ref()
                .zip(self.off.as_ref())
                .map(|(h, w)| h.recovery_source(w, hits_per_second)),
            double_hits,
        );
        out.attack = Some(AttackHit {
            trigger,
            projectile: self.skill.projectile,
            melee: self.skill.melee,
            recovery,
            summary: DamageSummary::new(
                dps,
                average_damage,
                per_use,
                main.ailments.dps(off.as_ref().map(|o| &o.ailments)),
            )
            .with_periodic(
                self.level.periodic.as_ref(),
                periodic_mods,
                &self.enemy,
                &self.active,
                out.skill_durations[0],
            )
            .with_cull(
                b,
                &mods,
                main.crit_chance,
                hits_per_second * main.hit_chance / 100.,
            ),
            hits_per_second,
            channel_time,
            perfect_timing,
            shield_attack: self.level.shield.is_some(),
            cooldown,
            crossbow,
            name: if self.skill.part > 1 {
                format!("{} · {}", self.skill.name, self.skill.label)
            } else {
                self.skill.name.clone()
            },
            level: self.active.level,
            speed,
            burst_hits,
            average_damage,
            double_hits,
            dps,
            mana_cost: costs.mana,
            costs,
            main,
            off,
        });
    }
}

impl AttackHit {
    // Both alternating and double hits roll separately for each weapon.
    pub fn crit_chance(&self) -> f64 {
        self.off.as_ref().map_or(self.main.crit_chance, |o| {
            (o.crit_chance + self.main.crit_chance) / 2.
        })
    }

    pub fn crit_multiplier(&self) -> f64 {
        self.off.as_ref().map_or(self.main.crit_multiplier, |o| {
            (o.crit_multiplier + self.main.crit_multiplier) / 2.
        })
    }

    pub fn accuracy_hit_chance(&self) -> f64 {
        self.off
            .as_ref()
            .map_or(self.main.accuracy_hit_chance, |o| {
                (o.accuracy_hit_chance + self.main.accuracy_hit_chance) / 2.
            })
    }

    pub fn hit_chance(&self) -> f64 {
        self.off.as_ref().map_or(self.main.hit_chance, |o| {
            (o.hit_chance + self.main.hit_chance) / 2.
        })
    }
}
impl HandHit {
    fn recovery_source<'a>(&'a self, hand: &'a Hand, hps: f64) -> recovery::Source<'a> {
        recovery::Source {
            normal: &self.damage,
            critical: &self.crit_damage,
            crit: self.crit_chance,
            rate: hps * self.hit_chance / 100.,
            local: Some(&hand.local),
        }
    }
}
pub(super) fn is_local(m: &EffectMod) -> bool {
    !m.global
        && m.scaling.is_none()
        && ((m.flags == 0
            && matches!(
                m.stat.as_str(),
                "CritChance"
                    | "CritMultiplier"
                    | "Accuracy"
                    | "PhysicalDamage"
                    | "WeaponRange"
                    | "WeaponRangeMetre"
                    | "AlternateQualityLocalWeaponRangePer10Quality"
            ))
            || (m.flags == game().skills.attack_flag
                && m.kind == "BASE"
                && matches!(
                    m.stat.as_str(),
                    "PhysicalDamageLifeLeech"
                        | "PhysicalDamageManaLeech"
                        | "LifeOnHit"
                        | "ManaOnHit"
                ))
            || (m.flags == game().skills.attack_flag
                && matches!(m.stat.as_str(), "Speed" | "ReloadSpeed")
                && m.kind == "INC"))
}

impl Attack {
    pub(super) fn breaks_armour(&self, level: i64) -> bool {
        let level = level.clamp(1, self.levels.len() as i64) as usize;
        self.levels[level - 1]
            .buildup
            .iter()
            .chain(&self.ailment_mods)
            .any(|m| {
                matches!(m.stat.as_str(), "ArmourBreakPerHit" | "CanArmourBreak") && m.value > 0.
            })
    }
    pub(super) fn stage_limit(&self, quality: f64) -> u32 {
        let extra = self
            .quality
            .iter()
            .flatten()
            .filter(|m| m.stat == "Multiplier:DetonatingArrowMaxStages")
            .map(|m| (quality * m.value) as u32)
            .sum::<u32>();
        self.max_stages.saturating_add(extra)
    }
    pub(super) fn granted_level(&self, b: &Build, id: &str) -> Option<usize> {
        let gem = game().gems.iter().find(|g| g.skill == id)?;
        self.levels
            .iter()
            .take(gem.level as usize)
            .rposition(|l| l.requirement <= u32::from(b.level()))
            .map(|index| index + 1)
    }
    pub(super) fn direct_source(&self) -> bool {
        !self.triggered && !self.trap && self.totem.is_none()
    }
    pub(super) fn trigger_source(
        &self,
        out: &mut Stats,
        ailments: bool,
        chained: bool,
    ) -> Option<bool> {
        if self.trap || self.totem.is_some() || self.no_hit || (self.ailment_only && !ailments) {
            return None;
        }
        if self.triggered && !chained {
            out.omitted
                .push((self.name.clone(), "Chained trigger source".into()));
            return None;
        }
        Some(self.melee)
    }
}
