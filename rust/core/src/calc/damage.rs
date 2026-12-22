// Shared hit calculation. Conversion acts on unscaled source damage. Extra
// damage is based on the converted ranges, never on another gain.
use super::*;
use attacks::{Enemy, TYPES};

pub(super) type Ranges = [[f64; 2]; 5];
pub(super) const KEYS: [[&str; 2]; 5] = [
    ["PhysicalMin", "PhysicalMax"],
    ["FireMin", "FireMax"],
    ["ColdMin", "ColdMax"],
    ["LightningMin", "LightningMax"],
    ["ChaosMin", "ChaosMax"],
];

pub(super) fn added(line: &str) -> Option<(usize, [f64; 2])> {
    let mut words = line.strip_prefix("adds ")?.split_whitespace();
    let low = words.next()?.parse::<u32>().ok()?;
    if words.next()? != "to" {
        return None;
    }
    let high = words.next()?.parse::<u32>().ok()?;
    let kind = words.next()?;
    if words.next()? != "damage" || words.next().is_some() {
        return None;
    }
    Some((
        TYPES.iter().position(|t| t.eq_ignore_ascii_case(kind))?,
        [low.into(), high.into()],
    ))
}

// Ranges on Thorns are separate endpoints, including the two
// percentages of maximum Life. Each is rounded after the life pass.
pub(super) fn thorns(line: &str) -> Option<(usize, [f64; 2], bool)> {
    let (kind, lo, hi, percent) = if let Some((kind, amount)) = line
        .strip_prefix("gain ")
        .and_then(|s| s.split_once(" thorns damage equal to "))
    {
        let range = amount.strip_suffix("% of maximum life")?;
        let (lo, hi) = range.split_once("% - ").unwrap_or((range, range));
        (kind, lo, hi, true)
    } else {
        let (range, kind) = line.strip_suffix(" thorns damage")?.rsplit_once(' ')?;
        let (lo, hi) = range.split_once(" to ")?;
        (kind, lo, hi, false)
    };
    Some((
        TYPES.iter().position(|t| t.eq_ignore_ascii_case(kind))?,
        [
            lo.parse::<u32>().ok()?.into(),
            hi.parse::<u32>().ok()?.into(),
        ],
        percent,
    ))
}

fn transfer(stat: &str) -> Option<(&str, usize, bool)> {
    let (src, dst, gain) = if let Some((src, dst)) = stat.split_once("DamageGainAs") {
        (src, dst, true)
    } else {
        let (src, dst) = stat.split_once("DamageConvertTo")?;
        (src, dst, false)
    };
    if !matches!(src, "" | "NonChaos" | "Elemental") && !TYPES.contains(&src) {
        return None;
    }
    Some((src, TYPES.iter().position(|t| *t == dst)?, gain))
}

pub(super) fn hit_modifier(m: &EffectMod) -> bool {
    m.kind != "BASE"
        && matches!(
            m.stat.as_str(),
            "Damage"
                | "PhysicalDamage"
                | "ElementalDamage"
                | "FireDamage"
                | "ColdDamage"
                | "LightningDamage"
                | "ChaosDamage"
                | "Speed"
        )
}

pub(super) fn applies(m: &EffectMod) -> bool {
    if matches!(m.stat.as_str(), "AreaOfEffect" | "AreaOfEffectRadius") {
        return true;
    }
    if m.stat == "ArmourBreakPerHit" {
        return m.kind == "INC";
    }
    m.kind == "BASE"
        && (m.stat == "AddedPhysicalFromLifeCost"
            || transfer(&m.stat).is_some()
            || matches!(
                m.stat.as_str(),
                "DamageGainAsRandom"
                    | "PhysicalDamageGainAsRandom"
                    | "DoubleDamageChance"
                    | "TripleDamageChance"
                    | "DoubleDamageChanceOnCrit"
                    | "CritIgnoreElementalResistance"
                    | "CritIgnoreLightningResistance"
                    | "CritIgnorePositiveResistance"
                    | "CritBonusOverride"
                    | "PoisonOnCrit"
                    | "CritIgnoreArmour"
                    | "ChanceToIgnoreEnemyArmour"
                    | "ChanceToIgnoreEnemyPhysicalDamageReduction"
                    | "NoCritMultiplier"
                    | "FireOnly"
                    | "InevitableCriticalHits"
                    | "BifurcateCrit"
                    | "CritChanceLucky"
                    | "LuckyHitsChance"
                    | "PhysicalLuckyHitsChance"
                    | "FireLuckyHitsChance"
                    | "ColdLuckyHitsChance"
                    | "LightningLuckyHitsChance"
                    | "ChaosLuckyHitsChance"
                    | "CritLucky"
                    | "LightningNoCritLucky"
            ))
}

// Random gains use the Config selection before damage conversion.
// In Average mode PoB divides the gain between all three elements.
pub(super) fn random_element(mods: &mut Mods, b: &Build) {
    // CalcSetup adds this to each actor using the enemy's configured
    // stacks. The swarm enables the control, not the multiplier itself.
    let stacks = b.faerie_fire_stacks();
    if stacks > 0 {
        mods.add_flat("DamageGainAsRandom", 2. * f64::from(stacks));
    }
    let mode = b.random_element();
    for (source, targets) in [
        (
            "DamageGainAsRandom",
            [
                "DamageGainAsFire",
                "DamageGainAsCold",
                "DamageGainAsLightning",
            ],
        ),
        (
            "PhysicalDamageConvertToRandom",
            [
                "PhysicalDamageConvertToFire",
                "PhysicalDamageConvertToCold",
                "PhysicalDamageConvertToLightning",
            ],
        ),
        (
            "PhysicalDamageGainAsRandom",
            [
                "PhysicalDamageGainAsFire",
                "PhysicalDamageGainAsCold",
                "PhysicalDamageGainAsLightning",
            ],
        ),
    ] {
        let amount = mods.get(source).flat;
        if amount <= 0. {
            continue;
        }
        for (name, key) in ["FIRE", "COLD", "LIGHTNING"].into_iter().zip(targets) {
            if mode == "AVERAGE" {
                mods.add_flat(key, amount / 3.);
            } else if mode == name {
                mods.add_flat(key, amount);
            }
        }
    }
}

pub(super) fn from_life_cost(mods: &mut Mods, life: i32) {
    let life = f64::from(life);
    let chaos = mods.get("ChaosPerThreeLifeCost").flat;
    if chaos > 0. {
        mods.add_flat("DamageGainAsChaos", chaos * (life / 3.).floor());
    }
    let added = (life * mods.get("AddedPhysicalFromLifeCost").flat / 100.).floor();
    if added > 0. {
        for stat in KEYS[0] {
            mods.add_flat(stat, added);
        }
    }
    let step = mods.get("LifeCostStep").flat;
    if step > 0. {
        let gain = (life / step).floor() * mods.get("PhysicalGainPerLifeStep").flat;
        mods.add_flat(
            "DamageGainAsPhysical",
            gain.min(mods.get("LifeCostGainLimit").flat),
        );
    }
}

pub(super) fn apply_projectile_mods(mods: &mut Mods, flags: u64) -> Option<f64> {
    if flags & crate::game().skills.projectile_flag == 0 {
        return None;
    }
    if mods.0.contains_key("WallFireMin") {
        for (src, dest) in [
            ("WallFireMin", "FireMin"),
            ("WallFireMax", "FireMax"),
            ("WallLightningMin", "LightningMin"),
            ("WallLightningMax", "LightningMax"),
        ] {
            mods.add_flat(dest, mods.get(src).flat);
        }
    }
    let converted = mods.get("CastSpeedToProjectileSpeed").flat * mods.get("Speed").inc / 100.;
    if converted != 0. {
        mods.0.entry("ProjectileSpeed").or_default().inc += converted;
    }
    let speed = mods.get("ProjectileSpeed");
    if mods.get("ProjectileSpeedAppliesToProjectileDamage").flat > 0. {
        // Ballistics copies increases and reductions. More/less affects travel only.
        mods.0.entry("Damage").or_default().inc += speed.inc;
    }
    Some(speed.factor())
}

fn convert(base: Ranges, mut skill: [f64; 5], mods: &Mods) -> Ranges {
    // Quality contributes before global conversion. Only scale when the
    // combined skill destinations would spend more than the original hit.
    skill[1] += mods.get("SkillPhysicalDamageConvertToFire").flat / 100.;
    skill[2] += mods.get("SkillPhysicalDamageConvertToCold").flat / 100.;
    let total = skill.iter().sum::<f64>();
    if total > 1. {
        skill = skill.map(|n| n / total);
    }
    let mut global = [[0.; 5]; 5];
    let mut gain = [[0.; 5]; 5];
    let only_cold = mods.get("DamageGainIsOnlyCold").flat > 0.;
    for (name, value) in &mods.0 {
        let Some((src, to, extra)) = transfer(name) else {
            continue;
        };
        for (i, kind) in TYPES.iter().enumerate() {
            if src.is_empty()
                || src == *kind
                || (src == "Elemental" && (1..4).contains(&i))
                || (src == "NonChaos" && i < 4)
            {
                let table = if extra { &mut gain } else { &mut global };
                table[i][if extra && only_cold { 2 } else { to }] += value.flat;
            }
        }
    }
    for row in &mut global {
        let total = row.iter().sum::<f64>().max(100.);
        for part in row {
            *part /= total;
        }
    }
    let mut result = [[0.; 2]; 5];
    for (i, range) in base.iter().enumerate() {
        if *range == [0., 0.] {
            continue;
        }
        // Global conversion can act on each skill destination exactly once.
        let mut parts = if i == 0 { skill } else { [0.; 5] };
        let remaining = (1. - parts.iter().sum::<f64>()).max(0.);
        let original = parts;
        for (from, row) in global.iter().enumerate() {
            let share = if from == i { remaining } else { original[from] };
            if share == 0. {
                continue;
            }
            for (to, &pct) in row.iter().enumerate() {
                if from != i {
                    parts[from] -= share * pct;
                }
                parts[to] += share * pct;
            }
        }
        let parts = parts.map(|n| round(n * 100.));
        let kept = 1. - (parts.iter().sum::<f64>() / 100.).min(1.);
        for (to, dest) in result.iter_mut().enumerate() {
            let fraction = parts[to] / 100. + if i == to { kept } else { 0. };
            for j in 0..2 {
                dest[j] += range[j] * fraction;
            }
        }
    }
    let converted = result;
    for (from, row) in gain.iter().enumerate() {
        for (to, &value) in row.iter().enumerate() {
            if value > 0. {
                for j in 0..2 {
                    result[to][j] += converted[from][j] * (value / 100.);
                }
            }
        }
    }
    result
}

#[derive(Debug, Default, PartialEq)]
pub struct HitBreakdown {
    /// Damage before mitigation, after lucky rolls, by damage type.
    pub critical_average: [f64; 5],
    /// Pre-mitigation damage weighted by the confirmed critical strike chance.
    pub combined_average: [f64; 5],
    /// Non-critical damage summed across types, after mitigation.
    pub total: [f64; 2],
    /// Enemy mitigation and damage taken multipliers on a non-critical hit.
    pub effective: [Option<f64>; 5],
    /// Average critical strike multiplier before enemy mitigation.
    pub crit_effect: f64,
    /// Effective chance after excluding hits that instead deal triple damage.
    pub double_damage_chance: f64,
    pub triple_damage_chance: f64,
    pub critical_double_chance: f64,
    pub pre_effective_crit_chance: f64,
    pub pre_bifurcate_crit_chance: Option<f64>,
    /// Expected crits per success, or double-crit percent with inevitable crits.
    pub crit_bifurcates: Option<f64>,
}
impl HitBreakdown {
    pub fn scaled_damage_effect(&self) -> f64 {
        1. + self.double_damage_chance / 100. + 2. * self.triple_damage_chance / 100.
    }
    pub(super) fn new(roll: offence::Critical, mods: &Mods) -> Self {
        let fraction = roll.chance / 100.;
        let multiplier = roll.multiplier;
        let triple = mods.get("TripleDamageChance").flat.min(100.);
        let critical_double = mods.get("DoubleDamageChanceOnCrit").flat.min(100.);
        let mut double =
            (mods.get("DoubleDamageChance").flat + critical_double * fraction).min(100.);
        if triple > 0. {
            double = (double - triple * double / 100.).max(0.);
        }
        Self {
            double_damage_chance: double,
            triple_damage_chance: triple,
            critical_double_chance: critical_double,
            pre_effective_crit_chance: roll.before_accuracy,
            pre_bifurcate_crit_chance: roll.single,
            crit_bifurcates: roll.bifurcates,
            crit_effect: 1. - fraction + fraction * multiplier,
            ..Default::default()
        }
    }
}
pub(super) struct Hit {
    pub breakdown: HitBreakdown,
    pub damage: Ranges,
    pub raw: Ranges,
    pub critical: Ranges,
    pub average: f64,
}
// ModList:MoreInternalMulti rounds each modifier name separately, then
// multiplies the result by its parent. Monster effectiveness is already
// rounded by the actor calculation and must not be rounded a second time.
pub(super) fn finish_skill_multipliers(mods: &mut Mods, stage_bonus: f64) {
    if stage_bonus != 0. {
        mods.0.entry("Damage").or_default().more *= 1. + stage_bonus / 100.;
    }
    for name in [
        "Damage",
        "ElementalDamage",
        "PhysicalDamage",
        "FireDamage",
        "ColdDamage",
        "LightningDamage",
        "ChaosDamage",
    ] {
        if let Some(m) = mods.0.get_mut(name) {
            m.more = round(m.more * 100.) / 100.;
        }
    }
    let actor = mods.get("ActorDamage").more;
    if actor != 1. {
        mods.0.entry("Damage").or_default().more *= actor;
    }
}
// CalcOffence rolls each type separately. A lucky hit uses the higher
// of two rolls. Keep the bounds unchanged for ignite and shock chance.
pub(super) fn mean(mods: &Mods, i: usize, [low, high]: [f64; 2], critical: bool) -> f64 {
    let ordinary = (low + high) / 2.;
    if low == high {
        return ordinary;
    }
    let typed = [
        "PhysicalLuckyHitsChance",
        "FireLuckyHitsChance",
        "ColdLuckyHitsChance",
        "LightningLuckyHitsChance",
        "ChaosLuckyHitsChance",
    ];
    let chance = if (critical && mods.get("CritLucky").flat > 0.)
        || (!critical && i == 3 && mods.get("LightningNoCritLucky").flat > 0.)
    {
        1.
    } else {
        (mods.get("LuckyHitsChance").flat + mods.get(typed[i]).flat).min(100.) / 100.
    };
    ordinary * (1. - chance) + (low / 3. + 2. * high / 3.) * chance
}

pub(super) fn hit(
    base: Ranges,
    conversion: [f64; 5],
    mods: &Mods,
    enemy: &Enemy,
    roll: offence::Critical,
    more: f64,
) -> Hit {
    let (chance, crit) = (roll.chance, roll.multiplier);
    let mut breakdown = HitBreakdown::new(roll, mods);
    let scaled = breakdown.scaled_damage_effect();
    let mut critical = [[0.; 2]; 5];
    let mut damage = convert(base, conversion, mods);
    let mut raw = [[0.; 2]; 5];
    let mut normal = 0.;
    let mut crit_avg = 0.;
    for (i, t) in TYPES.iter().enumerate() {
        if mods
            .get(
                [
                    "DealNoPhysical",
                    "DealNoFire",
                    "DealNoCold",
                    "DealNoLightning",
                    "DealNoChaos",
                ][i],
            )
            .flat
            > 0.
            || (i != 1 && mods.get("FireOnly").flat > 0.)
            || ((1..=3).contains(&i) && mods.get("DealNoElemental").flat > 0.)
        {
            damage[i] = [0.; 2];
            continue;
        }
        let specific = format!("{t}Damage");
        let factor = if (1..=3).contains(&i) {
            mods.combined(&["Damage", &specific, "ElementalDamage"])
        } else {
            mods.combined(&["Damage", &specific])
        };
        let bounds = if i == 0 {
            [
                mods.get("MinPhysicalDamage").more,
                mods.get("MaxPhysicalDamage").more,
            ]
        } else {
            [1.; 2]
        };
        for (value, bound) in damage[i].iter_mut().zip(bounds) {
            *value = round(*value * (1. + factor.inc / 100.) * (factor.more * more) * bound)
                .max(0.)
                * scaled;
        }
        raw[i] = damage[i];
        let avg = mean(mods, i, damage[i], false);
        let crit_roll = mean(mods, i, damage[i], true) * crit;
        breakdown.critical_average[i] = crit_roll;
        let fraction = chance / 100.;
        breakdown.combined_average[i] = crit_roll * fraction + avg * (1. - fraction);
        let (mult, crit_mult) = if i == 0 {
            (
                enemy.physical(avg, mods, false),
                enemy.physical(crit_roll, mods, true),
            )
        } else {
            let target = &enemy.targets[i - 1];
            let normal = target.multiplier(mods, t);
            let bypass = i != 4
                && (mods.get("CritIgnoreElementalResistance").flat > 0.
                    || (i == 3 && mods.get("CritIgnoreLightningResistance").flat > 0.)
                    || (target.resistance >= 0.
                        && mods.get("CritIgnorePositiveResistance").flat > 0.));
            (normal, if bypass { target.taken } else { normal })
        };
        critical[i] = damage[i].map(|v| v * crit * crit_mult);
        damage[i] = damage[i].map(|v| v * mult);
        if raw[i] != [0.; 2] {
            breakdown.effective[i] = Some(mult);
        }
        breakdown.total[0] += damage[i][0];
        breakdown.total[1] += damage[i][1];
        normal += avg * mult;
        crit_avg += crit_roll * crit_mult;
    }
    Hit {
        breakdown,
        critical,
        raw,
        damage,
        average: normal * (1. - chance / 100.) + crit_avg * chance / 100.,
    }
}

#[derive(Deserialize)]
pub(super) struct Periodic {
    element: usize,
    flags: u64,
    base: f64,
}

impl Periodic {
    pub fn applies(&self, m: &EffectMod) -> bool {
        // "With attacks" checks the skill keyword, which survives removal
        // of the Attack flag from the damage over time calculation.
        let mask = self.flags
            | if m.attack_keyword {
                game().skills.attack_flag
            } else {
                0
            };
        mask & m.flags == m.flags
            && match m.stat.as_str() {
                "Damage" | "PhysicalDamage" | "ElementalDamage" | "FireDamage" | "ColdDamage" => {
                    m.kind != "BASE"
                }
                "DotMultiplier"
                | "PhysicalDotMultiplier"
                | "FireDotMultiplier"
                | "ColdDotMultiplier" => m.kind == "BASE",
                _ => false,
            }
    }
}
impl DamageSummary {
    pub(super) fn with_periodic(
        mut self,
        source: Option<&Periodic>,
        mut mods: Mods,
        enemy: &Enemy,
        skill: &Selection,
        duration: Option<f64>,
    ) -> Self {
        let Some(source) = source else {
            return self;
        };
        skill.apply(&mut mods, source.flags, enemy.distance);
        let dot = periodic_rate(source.element, source.base, &mods, enemy, duration);
        let rate = dot.instance_dps();
        if rate == 0. {
            return self;
        }
        self.periodic = Some(dot);
        let total = (self.dot_dps + rate).min(ailments::DOT_CAP);
        if !self.per_use {
            self.combined += total - self.dot_dps;
        }
        self.dot_dps = total;
        self
    }
}

pub(super) fn periodic_rate(
    index: usize,
    base: f64,
    mods: &Mods,
    enemy: &Enemy,
    duration: Option<f64>,
) -> PeriodicDamage {
    let element = TYPES[index];
    let damage = format!("{element}Damage");
    let multiplier = mods
        .combined(&["DotMultiplier", &format!("{element}DotMultiplier")])
        .flat;
    let (factor, taken) = if index == 0 {
        (
            mods.combined(&["Damage", &damage]).factor(),
            enemy.dot_taken,
        )
    } else {
        (
            if index == 4 {
                mods.combined(&["Damage", &damage]).factor()
            } else {
                mods.combined(&["Damage", &damage, "ElementalDamage"])
                    .factor()
            },
            enemy.targets[index - 1].dot_multiplier(),
        )
    };
    // StatThreshold uses an inclusive upper bound on the tick-rounded
    // duration. The damage flag is Dot, so this cannot scale the initial hit.
    let short = if duration.unwrap_or_default() <= 1. {
        mods.get("ShortDurationDot").factor()
    } else {
        1.
    };
    let opening = if enemy.full_life {
        mods.get("DotAgainstFullLife").more
    } else {
        1.
    };
    let drained = if enemy.ailment_consumed {
        mods.get("DotAfterConsumption").more
    } else {
        1.
    };
    let rate = base * factor * (1. + multiplier / 100.) * taken * short * opening * drained;
    PeriodicDamage {
        element,
        dps: rate,
        effective: taken,
    }
}
