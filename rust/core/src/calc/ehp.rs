// CalcDefence reduces pools in reverse damage-type order. Chaos can drain
// twice as much shield, so combining the five types before this step changes
// the result even when no damage bypasses shield.
use super::*;
use attacks::TYPES;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Recoup {
    pub total: f64,
    pub peak: f64,
    pub average: f64,
}

/// Regeneration based on physical hit damage prevented by mitigation.
/// PoB adds this to recoup rates, but keeps the amounts separate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreventionRecovery {
    pub percent: f64,
    pub seconds: f64,
    pub total: f64,
}

#[derive(Debug, PartialEq)]
pub struct IncomingHit {
    /// Base enemy damage, damage after enemy modifiers, and damage after shifting types.
    pub incoming: [f64; 5],
    pub enemy_damage: [f64; 5],
    pub shifted: [f64; 5],
    pub hit_multiplier: [f64; 5],
    pub physical_overwhelm: f64,
    pub applied_armour: [f64; 5],
    pub resistance_multiplier: [f64; 5],
    pub damaging_hits: f64,
    pub mitigated_hits: f64,
    pub taken: [f64; 5],
    pub reduction: [f64; 5],
    pub avoid: [f64; 5],
    pub projectile_avoid: f64,
    pub evade: f64,
    pub crit_chance: f64,
    pub crit_reduction: f64,
    pub crit_effect: f64,
    pub not_hit: f64,
    pub damage_chance: f64,
    pub hits: f64,
    pub ehp: f64,
    /// Life, mana, energy shield and Ward, before weighting by block chance.
    pub on_block: [f64; 4],
    pub delayed: f64,
    pub delayed_loss: Option<Recoup>,
    pub net_recoup: Option<Recoup>,
    /// Base recoup then the additional five damage-type percentages, for each resource.
    pub recoup_percent: [[f64; 6]; 3],
    pub recoupable: [f64; 5],
    pub recoup: Option<[Recoup; 3]>,
    pub prevention: [Option<PreventionRecovery>; 3],
    pub survival_time: f64,
}

impl IncomingHit {
    pub fn total_enemy_damage(&self) -> f64 {
        self.enemy_damage.iter().sum()
    }
    pub fn total_shifted(&self) -> f64 {
        self.shifted.iter().sum()
    }
    pub fn total_taken(&self) -> f64 {
        self.taken.iter().sum()
    }
}

#[derive(Clone, Copy)]
struct Pools {
    allies: [(f64, f64); 3],
    aegis: f64,
    elemental_aegis: f64,
    guard: f64,
    recoupable: [f64; 5],
    track_recoup: bool,
    gain: Option<[f64; 4]>,
    prevent: f64,
    delayed: f64,
    life: f64,
    mana: f64,
    es: f64,
    ward: f64,
    bypass: [f64; 5],
    eternal_life: bool,
    mom: [f64; 5],
}

impl Pools {
    fn receive(&mut self, damage: &[f64; 5], count: f64) -> (f64, f64) {
        let mut es_left = f64::INFINITY;
        let mut mana_left = f64::INFINITY;
        let mut excess = 0.;
        // CalcDefence resolves shared protection in forward order. It
        // reverses the order for ES, where chaos costs twice as much.
        let mut remaining = [0.; 5];
        for i in [0, 3, 2, 1, 4] {
            let mut left = damage[i] * count;
            if left <= 0. {
                continue;
            }
            for (life, percent) in &mut self.allies {
                if *life > 0. && *percent > 0. {
                    let diverted = (left * (*percent / 100.)).min(*life);
                    *life -= diverted;
                    left -= diverted;
                }
            }
            // Damage taken by allies is excluded. Damage that reaches our
            // shield or mana still counts, including the final hit's overkill.
            if self.track_recoup {
                self.recoupable[i] += left;
            }
            // Shared barriers are spent once across the damage types of
            // this hit and the following hits, before guard and ward.
            if (1..=3).contains(&i) {
                let absorbed = self.elemental_aegis.min(left);
                self.elemental_aegis -= absorbed;
                left -= absorbed;
            }
            let absorbed = self.aegis.min(left);
            self.aegis -= absorbed;
            left -= absorbed;
            let absorbed = self.guard.min(left);
            remaining[i] = left - absorbed;
            self.guard -= absorbed;
        }
        for i in [4, 1, 2, 3, 0] {
            let mut left = remaining[i];
            if left <= 0. {
                continue;
            }
            let life_hit = self.life / (1. - self.prevent);
            let fraction = self.mom[i];
            let mana = if fraction < 1. {
                self.mana.min(life_hit / (1. - fraction) - life_hit)
            } else {
                self.mana
            };
            let bypass = self.bypass[i] / 100.;
            let multiplier = if i == 4 { 2. } else { 1. };
            if self.es > 0. && self.eternal_life {
                // Bypassing damage is prevented until this hit exhausts ES.
                let protected = left.min(self.es / (1. - bypass) / multiplier);
                self.es -= protected * (1. - bypass) * multiplier;
                es_left = es_left.min(self.es);
                left -= protected;
            } else if self.es > 0. && bypass < 1. {
                let pool = if bypass > 0. {
                    self.es
                        .min((mana + life_hit) / bypass * multiplier - (mana + life_hit))
                } else {
                    self.es
                };
                let absorbed = (left * (1. - bypass)).min(pool / multiplier);
                es_left = es_left.min(pool - absorbed * multiplier);
                self.es -= absorbed * multiplier;
                left -= absorbed;
            }
            let spent = mana.min(left * fraction);
            mana_left = mana_left.min(mana - spent);
            self.mana -= spent;
            left -= spent;
            // Only damage reaching life is delayed. Overkill cannot generate
            // additional loss, and Ward applies after this split.
            if self.prevent > 0. {
                excess += (left - life_hit).max(0.);
                left = left.min(life_hit);
                let delayed = left * self.prevent;
                self.delayed += delayed;
                left -= delayed;
            }
            if self.life > 0. {
                let loss = left.min(self.life - 1.);
                self.life -= loss;
                left -= loss;
                let ward = self.ward.min(left);
                self.ward -= ward;
                left -= ward;
                let loss = left.min(self.life);
                self.life -= loss;
                left -= loss;
            }
            excess += left;
        }
        let finite = |v: f64| if v.is_finite() { v } else { 0. };
        (
            excess,
            (self.life / (1. - self.prevent) + self.ward + finite(mana_left) + finite(es_left))
                .floor(),
        )
    }

    fn restore(&mut self, initial: &Self, gains: [f64; 4], count: f64, cap: f64) {
        let restore =
            |remaining: f64, max: f64, gain: f64| (remaining + gain * count).min(max * cap);
        self.life = restore(self.life, initial.life, gains[0]);
        self.mana = restore(self.mana, initial.mana, gains[1]);
        self.es = restore(self.es, initial.es, gains[2]);
        self.ward = restore(self.ward, initial.ward, gains[3]);
    }

    // Batch the middle of long sequences using PoB's recursive estimate.
    // Only the last pass removes overkill. A batched probe starts without Ward.
    fn hits(self, damage: [f64; 5], iterations: &mut u32, cycles: f64) -> (f64, Self) {
        let total = damage.iter().sum::<f64>();
        if total == 0. || self.prevent == 1. {
            return (f64::INFINITY, self);
        }
        let mut pools = self;
        if cycles > 1. {
            pools.ward = 0.;
        }
        let mut count = 1.;
        let mut hits = 0.;
        while pools.life > 0. && *iterations < 50 {
            *iterations += 1;
            // PoB credits all but the last recovery in a batch in advance.
            // Only surviving a hit qualifies for the final recovery.
            let batch = cycles * count;
            if let Some(gains) = self.gain
                && batch > 1.
            {
                pools.restore(&self, gains, batch - 1., batch);
            }
            let (excess, _) = pools.receive(&damage, count);
            if pools.life > 0. {
                if total >= 100_000_000. {
                    return (f64::INFINITY, pools);
                }
                if let Some(gains) = self.gain {
                    pools.restore(&self, gains, 1., 1.);
                }
            }
            hits += count;
            if pools.life == 0. && cycles == 1. {
                hits -= excess / total;
            }
            if pools.life > 0. && hits == 1. && *iterations < 50 {
                let speed = if self.prevent > 0. || self.track_recoup || self.gain.is_some() {
                    4.
                } else {
                    8.
                };
                let (batches, _) = self.hits(damage.map(|v| v * speed), iterations, cycles * speed);
                if batches.is_infinite() {
                    return (batches, pools);
                }
                count = ((batches - 1.) * speed - 1.).max(1.);
            } else {
                count = 1.;
            }
        }
        if total * hits >= 100_000_000. {
            (f64::INFINITY, pools)
        } else {
            (hits.max(0.), pools)
        }
    }
}

pub(super) fn accepts(stat: &str, kind: &str) -> bool {
    if matches!(
        stat,
        "EnemyCritChance" | "BlindedEnemyCritChance" | "EnemyCritMultiplier"
    ) {
        return kind == "INC";
    }
    if kind == "BASE" {
        if stat
            .split_once("DamageTaken")
            .is_some_and(|(prefix, suffix)| {
                (prefix.is_empty() || TYPES.contains(&prefix))
                    && matches!(
                        suffix,
                        "" | "WhenHit"
                            | "FromAttacks"
                            | "FromProjectileAttacks"
                            | "FromMeleeAttacks"
                            | "FromSpells"
                            | "FromSpellProjectiles"
                    )
            })
        {
            return true;
        }
        return matches!(
            stat,
            "AvoidPhysicalDamageChance"
                | "AvoidFireDamageChance"
                | "AvoidColdDamageChance"
                | "AvoidLightningDamageChance"
                | "AvoidChaosDamageChance"
                | "AvoidProjectilesChance"
                | "EnemyUnluckyCrit"
                | "ReduceCritExtraDamage"
                | "LifeOnBlock"
                | "ManaOnBlock"
                | "AttackDodgeChance"
                | "SpellDodgeChance"
                | "SpellDodgeChanceMax"
                | "EnergyShieldOnSpellBlock"
                | "EnergyShieldOnBlock"
                | "WardOnBlock"
                | "LifeRecoup"
                | "ManaRecoup"
                | "EnergyShieldRecoup"
                | "4SecondRecoup"
                | "4SecondLifeRecoup"
                | "AddLifeRecoupToEnergyShieldRecoup"
                | "AddManaRecoupToEnergyShieldRecoup"
                | "LifeLossPrevented"
                | "LifeLossLost"
                | "TakenFromCompanionBeforeYou"
                | "TakenFromCompanionBeforeYouFromDeflected"
                | "TakenFromSpectresBeforeYou"
                | "TakenFromTotemsBeforeYou"
        ) || RESOURCES.iter().any(|resource| {
            stat.strip_suffix("Recoup")
                .and_then(|s| s.strip_suffix(resource))
                .is_some_and(|prefix| TYPES.contains(&prefix))
        }) || stat.contains("DamageTakenAs")
            || stat.contains("DamageFromHitsTakenAs")
            || ((stat.starts_with("ArmourAppliesTo")
                || stat.starts_with("EvasionAppliesTo")
                || stat.starts_with("EnergyShieldAppliesTo"))
                && stat.ends_with("DamageTaken"))
            || stat == "ArmourDoesNotApplyToPhysicalDamageTaken";
    }
    if matches!(stat, "AttackDamageTaken" | "SpellDamageTaken") {
        return true;
    }
    let Some((prefix, tail)) = stat.split_once("DamageTaken") else {
        return false;
    };
    (prefix.is_empty() || prefix == "Elemental" || TYPES.contains(&prefix))
        && matches!(tail, "" | "WhenHit" | "OverTime")
}

pub(super) fn taken_multiplier(mods: &Mods, i: usize, suffix: &str, category: Option<&str>) -> f64 {
    let kind = TYPES[i];
    let mut modifier = mods.combined(&[
        "DamageTaken",
        &format!("{kind}DamageTaken"),
        &format!("DamageTaken{suffix}"),
        &format!("{kind}DamageTaken{suffix}"),
    ]);
    if (1..=3).contains(&i) {
        let elemental = mods.combined(&[
            "ElementalDamageTaken",
            &format!("ElementalDamageTaken{suffix}"),
        ]);
        modifier.inc += elemental.inc;
        modifier.more *= elemental.more;
    }
    if let Some(key) = category {
        let extra = mods.get(key);
        modifier.inc += extra.inc;
        modifier.more *= extra.more;
    }
    modifier.factor().max(0.)
}

// Each shift is applied to the original incoming type exactly once.
fn shift(mods: &Mods, i: usize, hit: bool) -> [f64; 5] {
    let mut row = std::array::from_fn(|j| {
        if i == j {
            return 0.;
        }
        let to = TYPES[j];
        let amount = |from: &str| {
            mods.get(&format!("{from}DamageTakenAs{to}")).flat
                + if hit {
                    mods.get(&format!("{from}DamageFromHitsTakenAs{to}")).flat
                } else {
                    0.
                }
        };
        (amount(TYPES[i])
            + if (1..=3).contains(&i) {
                amount("Elemental")
            } else {
                0.
            })
            / 100.
    });
    row[i] = (1. - row.iter().sum::<f64>()).max(0.);
    row
}

// A flat change applies after resistances and armour, before the taken
// multiplier. Average uses half attacks, half spells and a quarter of each
// projectile-specific amount (CalcDefence, takenFlat).
fn flat_taken(mods: &Mods, kind: &str, category: &str) -> f64 {
    let specific = |suffix: &str| mods.get(&format!("{kind}DamageTaken{suffix}")).flat;
    let both = |suffix: &str| specific(suffix) + mods.get(&format!("DamageTaken{suffix}")).flat;
    both("")
        + both("WhenHit")
        + match category {
            "Melee" => both("FromAttacks") + specific("FromMeleeAttacks"),
            "Projectile" => both("FromAttacks") + specific("FromProjectileAttacks"),
            "Spell" | "SpellProjectile" => both("FromSpells") + specific("FromSpellProjectiles"),
            "Average" => {
                (both("FromAttacks") + both("FromSpells")) * 0.5
                    + (specific("FromProjectileAttacks") + both("FromSpellProjectiles")) * 0.25
            }
            _ => 0.,
        }
}
struct Mitigation {
    taken_flat: f64,
    armour: f64,
    flat: f64,
    cap: f64,
    overwhelm: f64,
    resist: f64,
    mult: f64,
}
impl Mitigation {
    fn reduction(&self, raw: f64, round_armour: bool) -> f64 {
        let armour = if self.armour > 0. {
            100. * self.armour / (self.armour + 10. * raw)
        } else {
            0.
        };
        let armour = if round_armour { round(armour) } else { armour };
        ((armour + self.flat).min(self.cap) - self.overwhelm).clamp(0., self.cap)
    }
    fn taken(&self, raw: f64, round_armour: bool) -> f64 {
        if raw <= 0. {
            return 0.;
        }
        let reduction = self.reduction(raw, round_armour);
        (raw * self.resist * (1. - reduction / 100.) + self.taken_flat).max(0.) * self.mult
    }

    // Solve for the incoming damage needed to exhaust this destination alone.
    fn maximum(&self, pool: f64, fraction: f64) -> f64 {
        if fraction == 0. || self.mult == 0. {
            return f64::INFINITY;
        }
        let unmitigated = (pool / self.mult - self.taken_flat) / fraction / self.resist;
        if self.armour == 0. && fraction == 1. {
            let dr = self.resist
                * (1. - (self.flat.min(self.cap) - self.overwhelm).clamp(0., self.cap) / 100.);
            return (pool / dr - self.taken_flat).max(0.) / self.mult;
        }
        let reduction = (self.flat - self.overwhelm) / 100.;
        let ratio = 10. * fraction;
        let a = ratio * (1. - reduction);
        let b = -self.armour * reduction - unmitigated * ratio;
        let raw = if a == 0. {
            f64::INFINITY
        } else {
            ((b * b + 4. * a * unmitigated * self.armour).max(0.).sqrt() - b) / (2. * a)
        };
        let maximum = unmitigated / (1. - (self.cap - self.overwhelm) / 100.);
        raw.min(maximum).max(unmitigated).floor()
    }
}

// CalcDefence refines a split hit against the shared pools. The mitigation
// equation uses unrounded armour here and rounds each destination separately.
fn maximum_hit(
    shares: [f64; 5],
    mitigation: &[Mitigation; 5],
    limits: [f64; 5],
    pools: Pools,
) -> f64 {
    let mut raw = (0..5)
        .map(|i| mitigation[i].maximum(limits[i], shares[i]))
        .fold(f64::INFINITY, f64::min);
    if !raw.is_finite() || !shares.iter().any(|&v| v > 0. && v < 1.) {
        return raw;
    }
    let mut previous: f64 = 0.;
    for pass in 0..8 {
        let mut current = pools;
        let taken = std::array::from_fn(|i| round(mitigation[i].taken(raw * shares[i], false)));
        let (excess, remaining) = current.receive(&taken, 1.);
        let diff = excess - remaining;
        let ratio = (0..5)
            .filter(|&i| shares[i] > 0. && limits[i] > 0.)
            .map(|i| (diff + limits[i]) / limits[i])
            .fold(0., f64::max);
        let step = if previous != 0. {
            ((diff - previous) / previous).abs().min(2.)
        } else {
            1.
        };
        let adjust = if step > 1. {
            -diff / step
        } else if pass > 0 {
            -diff * step
        } else {
            0.
        };
        raw = (raw + adjust) / if ratio > 0. { ratio.sqrt() } else { 1. };
        if diff.abs() < 1. {
            break;
        }
        previous = diff;
    }
    raw
}

fn prevention_recovery(mods: &Mods) -> [Option<PreventionRecovery>; 3] {
    let mut values = [None; 3];
    for (i, stat) in [
        (0, "PreventedPhysicalLifeRecovery"),
        (2, "PreventedPhysicalESRecovery"),
    ] {
        let base = mods.get(stat).flat;
        if base <= 0. {
            continue;
        }
        let key = RESOURCES[i];
        if mods.get(&format!("No{key}Regen")).flat > 0.
            || mods.get(&format!("CannotGain{key}")).flat > 0.
        {
            continue;
        }
        let percent = base
            * mods.get(&format!("{key}Regen")).factor()
            * mods.get(&format!("{key}RecoveryRate")).factor();
        let seconds = if i == 0 {
            mods.get("PreventedPhysicalLifeDuration").flat
        } else {
            4.
        };
        values[i] = Some(PreventionRecovery {
            percent,
            seconds,
            total: 0.,
        });
    }
    values
}

fn recoup_percent(mods: &Mods, rates: [f64; 3]) -> [[f64; 6]; 3] {
    let mut percent = [[0.; 6]; 3];
    for (i, key) in RESOURCES.iter().enumerate() {
        let rate = rates[i];
        // Sacrosanctum shares the original percentages, before each pool's recovery rate.
        let share = i < 2
            && mods
                .get(&format!("Add{key}RecoupToEnergyShieldRecoup"))
                .flat
                > 0.;
        for (j, kind) in std::iter::once("").chain(TYPES).enumerate() {
            let raw = mods.get(&format!("{kind}{key}Recoup")).flat;
            if share {
                percent[2][j] += raw;
            }
            percent[i][j] = (percent[i][j] + raw) * rate;
        }
    }
    percent
}
impl Recoup {
    fn over(total: f64, seconds: f64, survival: f64) -> Self {
        Self {
            total,
            peak: total / seconds,
            average: total / (survival + seconds),
        }
    }
}
fn recoup(mods: &Mods, damage: [f64; 5], survival: f64, percent: [[f64; 6]; 3]) -> [Recoup; 3] {
    std::array::from_fn(|i| {
        let seconds = if mods.get("4SecondRecoup").flat > 0.
            || i == 0 && mods.get("4SecondLifeRecoup").flat > 0.
        {
            4.
        } else {
            8.
        };
        let total = damage
            .iter()
            .enumerate()
            .map(|(j, value)| value * (percent[i][0] + percent[i][j + 1]) / 100.)
            .sum();
        Recoup::over(total, seconds, survival)
    })
}

pub(super) fn enemy_skill_time(b: &Build, mods: &Mods) -> f64 {
    let ms = b.enemy_hit_value(EnemyHitInput::TimeMs);
    ms / 1000.
        / (1.
            + (mods.get("TemporalChainsActionSpeed").flat.max(-75.)
                - mods.get("EnemyActionSlow").flat)
                / 100.)
            .max(0.)
}

fn enemy_damage_values(b: &Build) -> Option<[f64; 5]> {
    let rules = &game().defence;
    let level = b.enemy_level();
    let (level, mult) = match b.enemy() {
        "None" => (level, 1. / 4.40),
        "Boss" => (level, 4. / 4.40),
        "Pinnacle" => (level.max(82), 8. / 4.40),
        "Uber" => (level.max(82), 10. / 4.25),
        _ => return None,
    };
    let base = round(rules.damage[level - 1] * 1.5 * mult);
    let chaos = round(base / if b.enemy() == "Uber" { 4. } else { 2.5 });

    Some(std::array::from_fn(|i| {
        b.config(&format!("enemy{}Damage", TYPES[i]), "number")
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(if i == 4 { chaos } else { base })
    }))
}

#[derive(Debug, PartialEq)]
pub struct IncomingDot {
    /// Damage from this source before and after shifts and mitigation.
    /// Enemy damage is kept separate from damage inflicted by the build.
    pub incoming: [f64; 5],
    pub taken: [f64; 5],
    /// Life, mana, energy shield and runic ward per second.
    /// The enemy view includes the build's own losses and hit recovery.
    pub net: [f64; 4],
}

pub(super) fn build_dot(out: &Stats, mods: &Mods) -> Option<IncomingDot> {
    let incoming = TYPES.map(|kind| mods.get(&format!("{kind}Degen")).flat);
    mitigated_dot(incoming, out, mods)
}

pub(super) fn incoming_dot(b: &Build, out: &Stats, mods: &Mods) -> Option<IncomingDot> {
    let d = &out.defence;
    let incoming = if b.incoming_category() == "DamageOverTime" {
        enemy_damage_values(b)?
    } else {
        // CalcDefence uses chance to decide whether to display a possible
        // ignite. It does not scale the damage of one ignite by its chance.
        let hit = d.incoming.as_ref()?;
        let ignite = &d.protection.ailments[2];
        if hit.crit_chance <= 10.1
            || hit.shifted[1] <= 0.
            || ignite.duration == 0.
            || ignite.avoid >= 100.
            || ignite.effect == 0.
            || mods.get("CritsOnYouDontAlwaysApplyElementalAilments").flat > 0.
        {
            return None;
        }
        let crit = 1. + hit.crit_chance / 100. * 0.5 * (1. - hit.crit_reduction / 100.);
        let fire =
            hit.shifted[1] * game().ailments.damage[0] * (crit / hit.crit_effect) * ignite.effect
                / 100.;
        [0., fire, 0., 0., 0.]
    };
    let mut dot = mitigated_dot(incoming, out, mods)?;
    // Comprehensive recovery also accounts for the build's own losses,
    // average recoup and delayed life loss from the configured hit.
    if let Some(build) = &d.build_dot {
        for (i, rate) in dot.net.iter_mut().enumerate() {
            *rate += build.net[i] - out.regeneration[i].net;
        }
    }
    if let Some(hit) = &d.incoming {
        if let Some(recoup) = hit.recoup {
            for (rate, recoup) in dot.net.iter_mut().zip(recoup) {
                *rate += recoup.average;
            }
        }
        if let Some(loss) = hit.delayed_loss {
            dot.net[0] -= loss.average;
        }
    }
    Some(dot)
}

fn mitigated_dot(incoming: [f64; 5], out: &Stats, mods: &Mods) -> Option<IncomingDot> {
    let d = &out.defence;
    let mut taken = [0.; 5];
    for (i, amount) in incoming.iter().enumerate() {
        if *amount <= 0. {
            continue;
        }
        for (j, pct) in shift(mods, i, false).into_iter().enumerate() {
            if pct > 0. {
                taken[j] += amount * pct * d.dot_multiplier[j];
            }
        }
    }
    if taken.iter().sum::<f64>() == 0. {
        return None;
    }
    let mut net = std::array::from_fn(|i| out.regeneration[i].net);
    // Only regenerating energy shield absorbs sustained loss in this view.
    let es = out.regeneration[2].net > 0.;
    for (i, damage) in taken.iter().enumerate() {
        let mana = (d.mana_before_life + d.additional_mana_before_life[i]) / 100.;
        let bypass = if es { d.es_bypass[i] / 100. } else { 1. };
        if mods.get("EnergyShieldProtectsMana").flat > 0. {
            net[0] -= damage * (1. - mana);
            net[2] -= damage * (1. - bypass) * mana;
        } else {
            net[0] -= damage * bypass * (1. - mana);
            net[2] -= damage * (1. - bypass);
        }
        net[1] -= damage * bypass * mana;
    }
    Some(IncomingDot {
        incoming,
        taken,
        net,
    })
}

pub(super) fn calculate(
    b: &Build,
    stats: &Stats,
    d: &mut Defence,
    mods: &Mods,
    life: f64,
    modifies_taken: bool,
) -> Option<IncomingHit> {
    let category = b.incoming_category();
    let block = match category {
        "Average" => d.average_block,
        "DamageOverTime" => 0.,
        "Melee" | "Untyped" => d.effective_block[0],
        "Projectile" => d.effective_block[1],
        "Spell" => d.effective_block[2],
        "SpellProjectile" => d.effective_block[3],
        _ => return None,
    };
    let rules = &game().defence;
    let number = |key: &str, default: f64| {
        b.config(key, "number")
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(default)
    };
    let base_damage = enemy_damage_values(b)?;
    let flat = |key: &str| mods.get(key).flat;
    let worst = match b.config("EHPUnluckyWorstOf", "number") {
        Some("2") => 2,
        Some("4") => 4,
        _ => 1,
    };
    let avoid = TYPES.map(|kind| flat(&format!("Avoid{kind}DamageChance")).min(rules.avoid_cap));
    let projectile_avoid = flat("AvoidProjectilesChance").min(rules.avoid_cap);
    let typed = avoid.iter().any(|v| *v > 0.);
    let projectile_weight = match category {
        "Projectile" | "SpellProjectile" => 1.,
        "Average" => 0.5,
        _ => 0.,
    };
    // With any type-specific avoidance, projectile avoidance joins those
    // percentages after mitigation. Otherwise it avoids whole hits.
    let projectile = if typed { 0. } else { projectile_avoid };
    let chance = |v: f64| 100. * (v / 100.).powi(worst);
    let missed = std::array::from_fn::<_, 4, _>(|i| {
        let projectile = if i % 2 == 1 { projectile } else { 0. };
        100. - (1. - d.evade_by_type[i] / 100.)
            * (1. - d.dodge[i / 2].max(0.) / 100.)
            * (1. - d.avoid_all_hits / 100.)
            * (1. - projectile / 100.)
            * 100.
    });
    let (evade, not_hit) = match category {
        "Melee" => (d.evade_by_type[0], missed[0]),
        "Projectile" => (d.evade_by_type[1], missed[1]),
        "Spell" => (d.evade_by_type[2], missed[2]),
        "SpellProjectile" => (d.evade_by_type[3], missed[3]),
        "Untyped" => (0., d.avoid_all_hits),
        "DamageOverTime" => (0., 0.),
        _ => {
            // CalcDefence averages the two attack evade chances with the two spell miss chances.
            let evade = (d.evade_by_type[0] + d.evade_by_type[1] + missed[2] + missed[3]) / 4.;
            (evade, missed.iter().sum::<f64>() / 4.)
        }
    };
    let (evade, not_hit) = (chance(evade), chance(not_hit));
    let mut crit_chance = (b.enemy_hit_value(EnemyHitInput::CritChance)
        * mods.get("EnemyCritChance").factor()
        * (1. - evade / 100.))
        .clamp(0., 100.);
    if flat("EnemyNeverCrit") > 0. {
        crit_chance = 0.;
    } else if flat("EnemyUnluckyCrit") > 0. {
        crit_chance = crit_chance * crit_chance / 100.;
    }
    let crit_reduction = flat("ReduceCritExtraDamage").min(100.);
    // CalcDefence scales the attacker's extra hit damage first. The
    // defender's reduction also affects ailments and remains independent.
    let bonus = (b.enemy_hit_value(EnemyHitInput::CritDamage)
        * mods.get("EnemyCritMultiplier").factor())
    .max(0.);
    let crit_effect = 1. + crit_chance / 100. * bonus / 100. * (1. - crit_reduction / 100.);
    let incoming = if category == "DamageOverTime" {
        [0.; 5]
    } else {
        base_damage
    };
    let mut modified = [0.; 5];
    let mut mom = [0.; 5];
    let mut shifted = [0.; 5];
    // ModDB rounds the product of MORE modifiers for Damage once,
    // then combines it with Intimidate's separate INC penalty.
    let more = (1. + flat("EnfeebleDamage") / 100.) * (1. + stats.marked_enemy_damage / 100.);
    let enemy_damage = round(more * 100.) / 100. * (1. - flat("EnemyIntimidated") / 100.);
    // In the common case all damage stays in its original pool. Avoid
    // constructing every possible source / destination modifier name.
    let shifted_types = mods.0.keys().any(|key| key.contains("TakenAs"));
    let shifts: [_; 5] = std::array::from_fn(|i| {
        if shifted_types {
            shift(mods, i, true)
        } else {
            let mut row = [0.; 5];
            row[i] = 1.;
            row
        }
    });
    let mitigation: [_; 5] = std::array::from_fn(|i| {
        let kind = TYPES[i];
        let mut applies = if i == 0 && flat("ArmourDoesNotApplyToPhysicalDamageTaken") == 0. {
            100.
        } else {
            0.
        };
        applies += flat(&format!("ArmourAppliesTo{kind}DamageTaken"));
        if (1..=3).contains(&i) {
            applies += flat("ArmourAppliesToElementalDamageTaken");
        }
        let attack = || taken_multiplier(mods, i, "WhenHit", Some("AttackDamageTaken"));
        let spell = || taken_multiplier(mods, i, "WhenHit", Some("SpellDamageTaken"));
        let mult = match category {
            _ if !modifies_taken => 1.,
            "Melee" | "Projectile" => attack(),
            "Spell" | "SpellProjectile" => spell(),
            "Average" => (attack() + spell()) / 2.,
            _ => taken_multiplier(mods, i, "WhenHit", None),
        };
        Mitigation {
            taken_flat: flat_taken(mods, kind, category),
            // ArmourDefense scales only the armour contribution. Shield
            // contributes separately and retains its full pool for absorption.
            armour: f64::from(stats.armour) * applies / 100. * (1. + flat("ArmourDefense") / 100.)
                + f64::from(stats.evasion)
                    * flat(&format!("EvasionAppliesTo{kind}DamageTaken")).max(0.)
                    / 100.
                + f64::from(stats.energy_shield)
                    * flat(&format!("EnergyShieldAppliesTo{kind}DamageTaken")).max(0.)
                    / 100.
                + if (1..=3).contains(&i) {
                    f64::from(stats.energy_shield)
                        * flat("EnergyShieldAppliesToElementalDamageTaken")
                        / 100.
                } else {
                    0.
                },
            resist: 1. - d.effective_resist[i] / 100.,
            flat: flat(&format!("{kind}DamageReduction")),
            overwhelm: if category == "DamageOverTime" {
                0.
            } else if i == 0 {
                b.enemy_hit_value(EnemyHitInput::PhysicalOverwhelm)
            } else {
                number(&format!("enemy{kind}Overwhelm"), 0.)
            },
            mult: if i == 4 && flat("ChaosInoculation") > 0. {
                0.
            } else {
                mult
            },
            cap: d.reduction_cap[i],
        }
    });
    for i in 0..5 {
        // CalcDefence adds enemy gain-as from the original physical
        // component. The unmodified total remains the basis for EHP.
        let extra = if i == 4 {
            incoming[0] * flat("EnemyExtraChaos") / 100.
        } else {
            0.
        };
        modified[i] = (incoming[i] + extra) * crit_effect * enemy_damage;
        for (value, fraction) in shifted.iter_mut().zip(shifts[i]) {
            *value += modified[i] * fraction;
        }
        mom[i] = (d.mana_before_life + d.additional_mana_before_life[i]).max(0.) / 100.;
    }
    let reduction = std::array::from_fn(|i| mitigation[i].reduction(shifted[i], true));
    d.hit_reduction = Some(reduction);
    let taken = std::array::from_fn(|i| mitigation[i].taken(shifted[i], true));
    let effect = (1. - block / 100. * (1. - d.damage_on_block / 100.))
        * (1. - d.deflect_chance * d.deflect_effect / 10000.);
    let on_block = [
        if flat("CannotRecoverLifeOutsideLeech") > 0. {
            0.
        } else {
            flat("LifeOnBlock")
        },
        flat("ManaOnBlock"),
        flat("EnergyShieldOnBlock"),
        flat("WardOnBlock"),
    ];
    let mut recovery = on_block;
    recovery[2] += d.shield_on_spell_block
        * match category {
            "Spell" | "SpellProjectile" => 1.,
            "Average" => 0.5,
            _ => 0.,
        };
    let gain = (b.block_recovery_enabled() && block > 0. && recovery.iter().any(|n| *n > 0.))
        .then(|| recovery.map(|n| n * block / 100.));
    let mut prevention = prevention_recovery(mods);
    let pools = Pools {
        gain,
        allies: d.allies,
        aegis: d.aegis,
        elemental_aegis: d.elemental_aegis,
        guard: d.guard,
        track_recoup: prevention.iter().flatten().any(|r| r.percent > 0.)
            || mods.0.keys().any(|k| {
                k.ends_with("Recoup")
                    && !k.starts_with("4Second")
                    && !k.starts_with("Add")
                    && flat(k) > 0.
            }),
        recoupable: [0.; 5],
        prevent: d.prevented_life_loss / 100.,
        delayed: 0.,
        life,
        mana: f64::from(stats.mana_reservation.available.max(0)),
        es: d.es_recovery_cap,
        ward: if flat("WardBypass") == 0. {
            f64::from(stats.ward)
        } else {
            0.
        },
        mom,
        bypass: d.es_bypass,
        eternal_life: flat("EternalLife") > 0.,
    };
    d.hit_pools = std::array::from_fn(|i| {
        let mut pool = d.hit_pools[i] + d.guard + d.aegis;
        if (1..=3).contains(&i) {
            pool += d.elemental_aegis;
        }
        for (life, percent) in d.allies {
            if life > 0. && percent > 0. {
                let fraction = percent / 100.;
                pool += if fraction >= 1. {
                    life
                } else {
                    life.min(pool * fraction / (1. - fraction))
                };
            }
        }
        pool
    });
    d.max_hit = std::array::from_fn(|i| {
        round(maximum_hit(shifts[i], &mitigation, d.hit_pools, pools) / enemy_damage)
    });
    // Maximum hit uses the same pools for a DoT configuration. No hit
    // occurred, so hit avoidance, recoup and hit-based EHP are absent.
    if category == "DamageOverTime" {
        return None;
    }
    let avoided = if typed {
        avoid.map(|v| chance((v + projectile_avoid * projectile_weight).min(rules.avoid_cap)))
    } else {
        [0.; 5]
    };
    let damage = std::array::from_fn(|i| taken[i] * (effect * (1. - avoided[i] / 100.)));
    let (mitigated_hits, remaining) = pools.hits(damage, &mut 0, 1.);
    let damaging_hits = if damage == taken && pools.gain.is_none() && !pools.track_recoup {
        mitigated_hits
    } else {
        Pools {
            gain: None,
            track_recoup: false,
            ..pools
        }
        .hits(taken, &mut 0, 1.)
        .0
    };
    let hits = mitigated_hits / (1. - not_hit / 100.);
    let total = incoming.iter().sum::<f64>();
    if total <= 0. {
        return None;
    }
    let survival_time = hits * d.enemy_skill_time;
    let recoup_percent = if pools.track_recoup {
        recoup_percent(mods, d.recovery_rate)
    } else {
        [[0.; 6]; 3]
    };
    let recoup = pools.track_recoup.then(|| {
        let mut rates = recoup(mods, remaining.recoupable, survival_time, recoup_percent);
        let prevented = mitigated_hits * (shifted[0] - taken[0]);
        for (i, entry) in prevention.iter_mut().enumerate() {
            let Some(value) = entry else { continue };
            if mods.get(&format!("UnaffectedBy{}Regen", RESOURCES[i])).flat > 0. {
                continue;
            }
            value.total = prevented * value.percent / 100.;
            let extra = Recoup::over(value.total, value.seconds, survival_time);
            rates[i].peak += extra.peak;
            rates[i].average += extra.average;
        }
        rates
    });
    let delayed_loss = (pools.prevent > 0.).then(|| {
        Recoup::over(
            remaining.delayed * flat("LifeLossLost") / 100.,
            4.,
            survival_time,
        )
    });
    let life_recoup = recoup.map(|r| r[0]).unwrap_or_default();
    let net_recoup = (life_recoup.average > 0. || pools.prevent > 0.).then(|| {
        let loss = delayed_loss.unwrap_or_default();
        Recoup {
            total: life_recoup.total - loss.total,
            peak: life_recoup.peak - loss.peak,
            average: life_recoup.average - loss.average,
        }
    });
    Some(IncomingHit {
        damaging_hits,
        mitigated_hits,
        delayed_loss,
        net_recoup,
        prevention,
        recoup_percent,
        shifted,
        enemy_damage: modified,
        physical_overwhelm: mitigation[0].overwhelm,
        applied_armour: std::array::from_fn(|i| mitigation[i].armour),
        resistance_multiplier: std::array::from_fn(|i| mitigation[i].resist),
        hit_multiplier: std::array::from_fn(|i| {
            if shifted[i] > 0. {
                taken[i] / shifted[i]
            } else {
                0.
            }
        }),
        incoming,
        reduction,
        taken,
        crit_effect,
        not_hit,
        avoid,
        projectile_avoid,
        evade,
        crit_chance,
        crit_reduction,
        damage_chance: effect * (100. - avoided.iter().sum::<f64>() / 5.),
        hits,
        ehp: hits * total,
        on_block,
        delayed: remaining.delayed,
        survival_time,
        recoupable: remaining.recoupable,
        recoup,
    })
}
