// CalcOffence computes leech from post-mitigation damage. Flat gain on hit
// uses hit frequency and bypasses the leech cap and enemy resistance.
use super::*;
use attacks::TYPES;
use damage::Ranges;

pub const RESOURCES: [&str; 3] = ["Life", "Mana", "EnergyShield"];

pub(super) fn recovery_rate(mods: &Mods, res: &str) -> f64 {
    if res == "Life" && mods.get("CannotRecoverLifeOutsideLeech").flat > 0. {
        1.
    } else {
        mods.get(&format!("{res}RecoveryRate")).factor()
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Recovery {
    pub on_hit: f64,
    pub on_hit_rate: f64,
    pub on_kill: f64,
    pub average: f64,
    /// Before resistance and recovery scaling. First source (spell or primary weapon) and second weapon.
    pub base_effective: [f64; 2],
    pub duration: f64,
    pub instances: f64,
    pub instant: f64,
    pub instant_rate: f64,
    pub over_time_rate: f64,
    pub amount: f64,
    pub rate: f64,
    pub per_hit: f64,
}

impl Recovery {
    pub fn gain(&self, per_use: bool) -> f64 {
        if per_use {
            self.per_hit + self.on_hit
        } else {
            self.rate + self.on_hit_rate
        }
    }
}
pub(super) fn applies(m: &EffectMod) -> bool {
    let key = m.stat.as_str();
    match m.kind.as_str() {
        "BASE" => {
            matches!(
                key,
                "LifeOnKill"
                    | "ManaOnKill"
                    | "EnergyShieldOnKill"
                    | "LifeOnHit"
                    | "ManaOnHit"
                    | "EnergyShieldOnHit"
            ) || key.split_once("Damage").is_some_and(|(source, stat)| {
                matches!(stat, "LifeLeech" | "ManaLeech" | "EnergyShieldLeech")
                    && (matches!(source, "" | "Elemental") || TYPES.contains(&source))
            }) || matches!(
                key,
                "InstantLifeLeech"
                    | "InstantManaLeech"
                    | "InstantEnergyShieldLeech"
                    | "CannotGainLife"
                    | "CannotGainMana"
                    | "CannotGainEnergyShield"
                    | "CannotLeechLife"
                    | "CannotLeechMana"
                    | "CannotLeechEnergyShield"
                    | "CannotLeechLifeFromCrit"
            ) || matches!(
                key,
                "GhostReaver"
                    | "ManaLeechRecoversEnergyShield"
                    | "UnaffectedByNonInstantLifeLeech"
                    | "ImmortalAmbition"
            ) || key.contains("LeechBasedOn")
                || key.ends_with("LeechFromPhysicalDamage")
        }
        _ => key.ends_with("LeechAmount") || key.ends_with("LeechRate"),
    }
}

pub(super) struct Source<'a> {
    pub normal: &'a Ranges,
    pub critical: &'a Ranges,
    pub crit: f64,
    pub rate: f64,
    pub local: Option<&'a Mods>,
}

#[derive(Default, Clone, Copy)]
struct Rolls {
    low: f64,
    high: f64,
    average: f64,
}
impl Rolls {
    fn capped(ranges: &Ranges, percent: [f64; 5], mods: &Mods, crit: bool) -> Self {
        let avg: [f64; 5] = std::array::from_fn(|i| damage::mean(mods, i, ranges[i], crit));
        let total: f64 = avg.iter().sum();
        let mut roll = Self::default();
        for (i, [low, high]) in ranges.iter().copied().enumerate() {
            if high <= 0. || percent[i] <= 0. {
                continue;
            }
            // Vary one type at a time, holding all the others at their mean.
            let amount = |value: f64| {
                let sum = total - avg[i] + value;
                if sum > 0. {
                    game().leech_cap.min(sum) * (value / sum) * percent[i] / 100.
                } else {
                    0.
                }
            };
            roll.low += amount(low);
            roll.high += amount(high);
            roll.average += amount(avg[i]);
        }
        roll
    }
    fn effective(self, n: f64) -> f64 {
        if n <= 0. {
            0.
        } else if n <= 1. {
            (self.low + self.high) / 2.
        } else {
            self.low + n / (n + 1.) * (self.high - self.low)
        }
    }
    fn mean(self, rhs: Self) -> Self {
        Self {
            low: (self.low + rhs.low) / 2.,
            high: (self.high + rhs.high) / 2.,
            average: (self.average + rhs.average) / 2.,
        }
    }
}
struct Hand {
    hit: Rolls,
    critical: Rolls,
    chance: f64,
    instances: f64,
    effective: f64,
}
impl Hand {
    fn new(hit: Rolls, critical: Rolls, chance: f64, count: f64) -> Self {
        let crit_count = if critical.high > 0. {
            count * chance
        } else {
            0.
        };
        let instances = crit_count
            + if hit.high > 0. {
                count * (1. - chance)
            } else {
                0.
            };
        let crit_active = if instances > 0. {
            1. - (1. - crit_count / instances).powf(instances.max(1.))
        } else {
            0.
        };
        let effective = critical.effective(crit_count) * crit_active
            + hit.effective(instances) * (1. - crit_active);
        Self {
            hit,
            critical,
            chance,
            instances,
            effective,
        }
    }
    fn avg(&self) -> f64 {
        self.critical.average * self.chance + self.hit.average * (1. - self.chance)
    }
    fn combine(&self, other: &Self, double: bool) -> (f64, f64) {
        if double {
            let pooled = if self.effective > 0. && other.effective > 0. {
                Self::new(
                    self.hit.mean(other.hit),
                    self.critical.mean(other.critical),
                    (self.chance + other.chance) / 2.,
                    self.instances.max(1.) + other.instances.max(1.),
                )
                .effective
            } else {
                0.
            };
            (
                self.effective.max(other.effective).max(pooled),
                self.instances.max(other.instances),
            )
        } else {
            let n = self.instances + other.instances;
            let effective = if n > 0. && n < 1. {
                (self.instances * self.effective + other.instances * other.effective) / n
            } else {
                self.effective.max(other.effective)
            };
            (effective, n)
        }
    }
}

impl Source<'_> {
    fn percent(&self, mods: &Mods, res: &str) -> [f64; 5] {
        let flat = |key: &str| mods.get(key).flat + self.local.map_or(0., |m| m.get(key).flat);
        if flat(&format!("CannotLeech{res}")) > 0. || flat(&format!("CannotGain{res}")) > 0. {
            return [0.; 5];
        }
        if mods.get("TotemAttack").flat > 0. {
            return [if res == "Life" {
                flat("DamageLifeLeechToPlayer")
            } else {
                0.
            }; 5];
        }
        let phys = flat(&format!("PhysicalDamage{res}Leech"));
        let all = flat(&format!("Damage{res}Leech"));
        let elemental = flat(&format!("ElementalDamage{res}Leech"));
        std::array::from_fn(|i| {
            if i == 0 && flat(&format!("No{res}LeechFromPhysicalDamage")) > 0. {
                return 0.;
            }
            let kind = TYPES[i];
            let ele = (1..=3).contains(&i);
            let convert = flat(&format!("{res}LeechBasedOn{kind}Damage")) > 0.
                || ele && flat(&format!("{res}LeechBasedOnElementalDamage")) > 0.;
            all + flat(&format!("{kind}Damage{res}Leech"))
                + if ele { elemental } else { 0. }
                + if convert { phys } else { 0. }
        })
    }
    fn hand(&self, mods: &Mods, res: &str, duration: f64, dual: bool) -> Hand {
        let mut percent = self.percent(mods, res);
        if mods.get("GhostReaver").flat > 0. {
            if res == "Life" {
                percent = [0.; 5];
            }
            if res == "EnergyShield" {
                let life = self.percent(mods, "Life");
                for i in 0..5 {
                    percent[i] += life[i];
                }
            }
        }
        let hit = Rolls::capped(self.normal, percent, mods, false);
        let critical = if res == "Life" && mods.get("CannotLeechLifeFromCrit").flat > 0. {
            Rolls::default()
        } else {
            Rolls::capped(self.critical, percent, mods, true)
        };
        Hand::new(
            hit,
            critical,
            self.crit / 100.,
            duration * self.rate / if dual { 2. } else { 1. },
        )
    }
}

// CalcOffence sets these for the player even on a non-damaging action.
// A duration by itself does not imply an active leech instance.
fn timing(mods: &Mods, res: &str) -> (f64, f64) {
    let mut fraction = (mods.get(&format!("Instant{res}Leech")).flat / 100.).clamp(0., 1.);
    if res == "EnergyShield" && mods.get("ManaLeechRecoversEnergyShield").flat > 0. {
        fraction = (fraction + mods.get("InstantManaLeech").flat / 100.).min(1.);
    }
    let duration = if fraction >= 1. {
        0.
    } else {
        1. / mods.get(&format!("{res}LeechRate")).factor().max(0.01)
    };
    (fraction, duration)
}

fn gain_blocked(mods: &Mods, res: &str) -> bool {
    mods.get(&format!("CannotGain{res}")).flat > 0.
        || (res == "Life" && mods.get("CannotRecoverLifeOutsideLeech").flat > 0.)
}

fn on_kill(mods: &Mods, res: &str, blocked: bool) -> f64 {
    if blocked || mods.get("TotemAttack").flat > 0. {
        0.
    } else {
        mods.get(&format!("{res}OnKill")).flat.floor()
    }
}

// The player's gain is independent of the minion's damage and hit rate.
// CalcOffence also reports leech duration for actions without a hit.
pub(super) fn non_hit(out: &mut Stats, mods: &Mods, totem: bool) {
    out.non_hit_leech = Some(RESOURCES.map(|res| timing(mods, res).1));
    out.non_hit_on_kill = Some(if totem {
        [0.; 3]
    } else {
        RESOURCES.map(|res| on_kill(mods, res, gain_blocked(mods, res)))
    });
}

pub(super) fn calculate(
    b: &Build,
    mods: &Mods,
    main: Source<'_>,
    other: Option<Source<'_>>,
    double: bool,
) -> [Recovery; 3] {
    let relevant = |m: &Mods| {
        m.0.keys()
            .any(|k| k.contains("Leech") || k.ends_with("OnHit") || k.ends_with("OnKill"))
    };
    if !relevant(mods)
        && !main.local.is_some_and(relevant)
        && !other.as_ref().and_then(|s| s.local).is_some_and(relevant)
    {
        return std::array::from_fn(|_| Recovery {
            duration: 1.,
            ..Default::default()
        });
    }
    let enemy = (1. - game().leech_resistance[b.enemy_level() - 1] / 10000.).max(0.);
    let mean = |f: &dyn Fn(&Source<'_>) -> f64| {
        other
            .as_ref()
            .map_or_else(|| f(&main), |o| (f(&main) + f(o)) / 2.)
    };
    let mut result = RESOURCES.map(|res| {
        let (fraction, duration) = timing(mods, res);
        let first = main.hand(mods, res, duration, other.is_some());
        let base = |hand: &Hand| {
            if fraction >= 1. {
                hand.avg()
            } else {
                hand.effective
            }
        };
        let mut base_effective = [base(&first), 0.];
        let (average, effective, instances) = if let Some(source) = &other {
            let second = source.hand(mods, res, duration, true);
            base_effective[1] = base(&second);
            let (amount, n) = first.combine(&second, double);
            ((first.avg() + second.avg()) / 2., amount, n)
        } else {
            (first.avg(), first.effective, first.instances)
        };
        let factor = mods.get(&format!("{res}LeechAmount")).factor().max(0.) * enemy;
        let recovery = recovery_rate(mods, res);
        let instant = average * factor * fraction;
        let instant_rate = instant * mean(&|s| s.rate);
        let overtime = effective * factor * (1. - fraction);
        let over_time_rate = if duration > 0. {
            overtime / duration * recovery * instances.min(1.)
        } else {
            0.
        };
        let blocked = gain_blocked(mods, res);
        let key = format!("{res}OnHit");
        let gain = |s: &Source<'_>| {
            if blocked || mods.get("TotemAttack").flat > 0. || mods.get("AilmentOnly").flat > 0. {
                0.
            } else {
                mods.get(&key).flat + s.local.map_or(0., |m| m.get(&key).flat)
            }
        };
        Recovery {
            on_hit: mean(&gain),
            on_hit_rate: mean(&|s| gain(s) * s.rate),
            on_kill: on_kill(mods, res, blocked),
            average,
            base_effective,
            duration,
            instances,
            instant,
            instant_rate,
            over_time_rate,
            amount: instant + overtime,
            rate: instant_rate + over_time_rate,
            per_hit: instant + average * factor * (1. - fraction) * recovery,
        }
    });
    let [life, _, es] = &mut result;
    if mods.get("UnaffectedByNonInstantLifeLeech").flat > 0. {
        life.over_time_rate = 0.;
        life.instances = 0.;
        life.rate = life.instant_rate;
        life.amount = life.instant;
        life.per_hit = life.instant;
    }
    if mods.get("ImmortalAmbition").flat > 0.
        && b.config("conditionFullLife", "boolean") == Some("true")
        && b.config("conditionLeechingLife", "boolean") == Some("true")
    {
        es.rate += std::mem::take(&mut life.rate);
        es.amount += std::mem::take(&mut life.amount);
        es.per_hit += std::mem::take(&mut life.per_hit);
    }
    result
}

#[derive(Debug, Default, PartialEq)]
pub struct Regeneration {
    pub loss: f64,
    pub recovery: f64,
    pub net: f64,
    pub percent: f64,
}

pub(super) fn regeneration(b: &Build, out: &mut Stats, mods: &Mods) {
    let data = game();
    let flag = |key: &str| mods.get(key).flat > 0.;
    let redirect = flag("ZealotsOath")
        || flag("ZealotsOathAtFullLife")
            && b.config("conditionFullLife", "boolean") == Some("true");
    let mut overflow = 0.;
    let mut ward_gain = 0.;
    for (index, (res, pool, inherent, regen)) in [
        ("Life", out.life, 0., &mut out.life_regen),
        (
            "Mana",
            out.mana,
            if flag("NoInherentManaRegen") {
                0.
            } else {
                data.mana_regen
            },
            &mut out.mana_regen,
        ),
        ("EnergyShield", out.energy_shield, 0., &mut out.es_regen),
        (
            "Ward",
            out.ward,
            data.defence.ward_regen,
            &mut out.ward_regen,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let pool = f64::from(pool);
        let rate = mods.combined(&[&format!("{res}Regen"), &format!("{res}RecoveryRate")]);
        let percent = mods.get(&format!("{res}RegenPercent")).flat;
        let raw = if flag(&format!("No{res}Regen")) || flag(&format!("CannotGain{res}")) {
            0.
        } else {
            rate.value(pool * inherent + pool * percent / 100.)
        };
        *regen = tenths(raw);
        // Mana contributes its unrounded regeneration to Ward before degeneration.
        if res == "Mana" && flag("ManaRegenerationRecoversWard") {
            ward_gain = raw;
        }
        let loss = mods
            .get(&format!("{res}Degen"))
            .value(pool * mods.get(&format!("{res}DegenPercent")).flat / 100.)
            .max(0.);
        // Ward has no standalone RecoveryRateMod in CalcDefence.
        let recovery = match res {
            "Ward" => ward_gain + mods.get("WardRecovery").flat,
            _ => mods.get(&format!("{res}Recovery")).flat * recovery_rate(mods, res),
        };
        let mut net = if flag(&format!("UnaffectedBy{res}Regen")) {
            0.
        } else {
            *regen
        } - loss
            + recovery;
        if res == "Life" && redirect && net > 0. {
            overflow = std::mem::take(&mut net) - recovery;
        }
        if res == "EnergyShield" {
            net += overflow;
        }
        out.regeneration[index] = Regeneration {
            loss,
            recovery,
            net,
            percent: if pool > 0. {
                tenths(net / pool * 100.)
            } else {
                0.
            },
        };
    }
    let life = flag("EnergyShieldRechargeAppliesToLife") && !flag("CannotRecoverLifeOutsideLeech");
    let es = !flag("NoEnergyShieldRecharge") && !flag("CannotGainEnergyShield");
    let recharge = |pool: i32, stat: &str| {
        tenths(
            f64::from(pool)
                * data.es_recharge
                * mods.get("EnergyShieldRecharge").factor()
                * mods.get(stat).factor(),
        )
    };
    if life {
        out.life_recharge = Some(recharge(out.life, "LifeRecoveryRate"));
    }
    if es {
        out.es_recharge = Some(recharge(out.energy_shield, "EnergyShieldRecoveryRate"));
    } else if !life {
        out.es_recharge = Some(0.);
    }
    if life || es {
        let faster = mods.get("EnergyShieldRechargeFaster");
        out.defence.recharge_delay = Some(
            mods.override_or("EnergyShieldRechargeBase", 4. + faster.flat)
                / (1. + faster.inc / 100.),
        );
    }
}
