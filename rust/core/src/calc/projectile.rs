use super::*;

#[derive(Deserialize)]
struct TravelStat {
    stat: String,
    base: f64,
    offset: f64,
    quality: f64,
    levels: Vec<f64>,
}

#[derive(Deserialize)]
pub(super) struct Base {
    stats: Vec<TravelStat>,
    pub(super) projectile: bool,
    no_chain: bool,
    no_fork: bool,
    no_pierce: bool,
    no_split: bool,
    always_pierce: bool,
    fixed: bool,
    extra_splits: bool,
    extra_chains: bool,
    chain_splits: bool,
}

#[derive(Debug, PartialEq)]
pub struct Chains {
    pub maximum: f64,
    pub used: f64,
    pub remaining: f64,
    pub terrain_chance: f64,
}

#[derive(Debug, PartialEq)]
pub struct Projectiles {
    /// Expected number fired, including fractional chances. This does
    /// not imply all projectiles hit one enemy.
    pub count: f64,
    pub range_multiplier: f64,
    pub two_additional_chance: f64,
    pub split: Option<f64>,
    pub forks: Option<f64>,
    pub forked: f64,
    pub pierce: Option<f64>,
    pub pierced: f64,
    pub pierce_all: bool,
}

// These effects depend on the equipped ring slot or the current arrow
// action. A weapon switch can change eligibility without changing the item.
pub(super) fn item_modifier(calc: &mut Calculation, slot: &str, line: &str) -> Option<bool> {
    let (active, key) = match line {
        "projectiles from spells cannot pierce" => (
            calc.cast.as_ref().is_some_and(Cast::projectile_spell),
            "CannotPierce",
        ),
        "arrows fork" | "arrows pierce all targets after forking" => (
            calc.strike.as_ref().is_some_and(Strike::is_arrow),
            if line == "arrows fork" {
                "ForkOnce"
            } else {
                "PierceAfterFork"
            },
        ),
        _ => {
            let (required, effect) = if let Some(effect) =
                line.strip_prefix("left ring slot: projectiles from spells ")
            {
                ("Ring 1", effect)
            } else {
                (
                    "Ring 2",
                    line.strip_prefix("right ring slot: projectiles from spells ")?,
                )
            };
            let key = match effect {
                "fork" => "ForkOnce",
                "cannot chain" => "CannotChain",
                "chain +1 times" => "ChainCountMax",
                "cannot fork" => "CannotFork",
                _ => return None,
            };
            (
                slot == required && calc.cast.as_ref().is_some_and(Cast::projectile_spell),
                key,
            )
        }
    };
    if active {
        calc.mods.add_flat(key, 1.);
        if key == "ForkOnce" {
            calc.mods.add_flat("ForkCountMax", 1.);
        }
    }
    Some(active)
}
pub(super) fn applies(m: &EffectMod) -> bool {
    match m.stat.as_str() {
        "HitDamagePerPierce" | "CritChancePerPierce" => m.kind == "INC",
        "ChainCountMax" | "ProjectileCount" => matches!(m.kind.as_str(), "BASE" | "MORE"),
        "TerrainChainChance"
        | "ChainChance"
        | "SurpassingProjectileChance"
        | "TwoAdditionalProjectilesChance"
        | "PierceCount"
        | "PierceChance"
        | "ForkOnce"
        | "ForkCountMax"
        | "SplitCount" => m.kind == "BASE",
        _ => false,
    }
}

impl Base {
    pub fn calculate(
        &'static self,
        b: &Build,
        out: &mut Stats,
        mods: &mut Mods,
        level: usize,
        quality: f64,
    ) {
        for row in &self.stats {
            let value = row.base
                + row.levels.get(level - 1).copied().unwrap_or_default()
                + (quality * row.quality).trunc();
            // A positive quality creates a stat even if CalcTools truncates
            // its value to zero. SkillStatMap still applies the base offset.
            if value != 0. || (quality > 0. && row.quality != 0. && row.offset != 0.) {
                mods.add_flat(&row.stat, value + row.offset);
                if row.stat == "ForkCountMax" {
                    mods.add_flat("ForkTwice", 1.);
                }
            }
        }
        let frenzy = if mods.get("CannotConsumeCharges").flat > 0. {
            0.
        } else {
            f64::from(out.removable_charges[1])
        };
        let scale = 1.
            + (mods.get("ConsumedChargeEffect").flat + mods.get("ConsumedFrenzyChargeEffect").flat)
                / 100.;
        if frenzy > 0. {
            let chains = frenzy * mods.get("ChainsPerFrenzy").flat;
            let splits = mods.get("SplitsWithFrenzy").flat;
            let travel_scale = scale + b.charge_quality(mods, CHARGE_TRAVEL);
            mods.add_flat("ChainCountMax", chains * travel_scale);
            mods.add_flat("SplitCount", splits * travel_scale);
            if mods.get("QualityChargeEffect").flat != 0. {
                if chains != 0. || splits != 0. {
                    out.charge_effects |= CHARGE_TRAVEL;
                }
                if mods.get("DamageOnFrenzyConsumed").flat != 0. {
                    out.charge_effects |= CHARGE_INITIAL;
                }
                if mods.get("DamagePerFrenzyConsumed").flat != 0. {
                    out.charge_effects |= CHARGE_PER;
                }
            }
        }
        let power = f64::from(out.removable_charges[0]);
        let per_power = mods.get("ProjectilesPerPower").flat;
        // Falling Thunder subtracts the default projectile even at zero charges.
        if per_power != 0. {
            mods.add_flat("ProjectileCount", power * per_power - 1.);
        }
        let chance = mods.get("TwoAdditionalProjectilesChance").flat;
        let count = mods.get("ProjectileCount");
        let extra = count.flat + (chance * 2. + mods.get("SurpassingProjectileChance").flat) / 100.;
        let more = count.more
            * if frenzy > 0. {
                1. + scale * mods.get("ProjectilesWithFrenzy").flat / 100.
            } else {
                1.
            };
        if !self.no_chain && mods.get("CannotChain").flat == 0. {
            let base = if self.projectile {
                mods.get("ChainCountMax")
            } else {
                mods.combined(&["ChainCountMax", "BeamChainCountMax"])
            };
            let maximum = (base.flat + mods.get("ChainChance").flat / 100.) * base.more
                + if self.extra_chains { extra * more } else { 0. };
            let used = maximum.min(f64::from(b.skill_counter("skillChainCount")));
            out.chains = Some(Chains {
                maximum,
                used,
                remaining: (maximum - used).max(0.),
                terrain_chance: mods.get("TerrainChainChance").flat.min(100.),
            });
            if used >= 1. {
                let penalty = mods.get("DamageAfterChain").more;
                mods.0.entry("Damage").or_default().more *= penalty;
            }
        }
        if !self.projectile {
            return;
        }
        let split = (!self.no_split).then(|| {
            let mut value = mods.get("SplitCount").flat;
            if self.extra_splits {
                value += extra * more;
            }
            if self.chain_splits {
                value += mods.get("ChainCountMax").flat;
            }
            value
        });
        let forks =
            (!self.no_fork && mods.get("CannotFork").flat == 0. && mods.get("ForkOnce").flat > 0.)
                .then(|| {
                    let max = if mods.get("ForkTwice").flat > 0. {
                        2.
                    } else {
                        1.
                    };
                    mods.get("ForkCountMax").flat.min(max)
                });
        let forked = forks
            .unwrap_or_default()
            .min(f64::from(b.skill_counter("skillForkCount")));
        let pierce_all = mods.get("CannotPierce").flat == 0.
            && !self.no_pierce
            && (self.always_pierce
                || mods.get("PierceAllTargets").flat > 0.
                || (forked >= 1. && mods.get("PierceAfterFork").flat > 0.));
        let pierce = (!self.no_pierce && mods.get("CannotPierce").flat == 0.).then(|| {
            if pierce_all {
                100.
            } else {
                mods.get("PierceCount").flat + mods.get("PierceChance").flat / 100.
            }
        });
        let pierced = pierce
            .unwrap_or_default()
            .min(f64::from(b.skill_counter("skillPierceCount")));
        // PerStat uses complete targets. The displayed limit can be fractional.
        let targets = (pierced + 0.0001).floor();
        if targets > 0. {
            let damage = mods.get("HitDamagePerPierce").inc;
            let crit = mods.get("CritChancePerPierce").inc;
            let penalty = mods.get("DamageAfterPierce").more
                * (1. + mods.get("MoreDamagePerPierce").flat * targets / 100.);
            mods.0.entry("Damage").or_default().inc += damage * targets;
            mods.0.entry("Damage").or_default().more *= penalty;
            mods.0.entry("CritChance").or_default().inc += crit * targets;
        }
        if forked >= 1. {
            let penalty = mods.get("DamageAfterFork").more;
            mods.0.entry("Damage").or_default().more *= penalty;
        }
        out.projectiles = Some(Projectiles {
            range_multiplier: (1. - mods.get("ProjectileRangeReduction").flat / 100.).max(0.),
            count: if self.fixed { 1. } else { (1. + extra) * more },
            two_additional_chance: chance.min(100.),
            split,
            forks,
            forked,
            pierce,
            pierced,
            pierce_all,
        });
    }
}
