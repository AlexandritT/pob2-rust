// CalcOffence uses unmitigated rolls for damaging ailments. Shock instead
// uses the lightning hit after mitigation. Chill checks the mitigated cold average.
use super::*;
use attacks::Enemy;

#[derive(Deserialize)]
pub(crate) struct Rules {
    pub poise: Vec<f64>,
    buildup: [f64; 4],
    pub(super) stun: [[f64; 2]; 2],
    pub thresholds: Vec<f64>,
    ignite: f64,
    shock: f64,
    pub(super) base_shock: u32,
    pub(super) max_chill: u32,
    shock_duration: f64,
    chill_duration: f64,
    chill: f64,
    flammability: f64,
    duration: [f64; 3],
    pub(super) damage: [f64; 3],
}

#[derive(Default, Debug, PartialEq)]
pub struct Ailments {
    /// Percentage of the target threshold per successful hit. Order is
    /// freeze, electrocute, heavy stun, pin.
    pub buildup: [f64; 4],
    pub(super) hit_multiplier: f64,
    pub freeze_duration_mod: f64,
    pub enemy_stun_threshold_mod: f64,
    pub enemy_stun_duration: f64,
    /// Signed distance in game units. None means the hit cannot knock back.
    pub knockback_distance: Option<f64>,
    pub shock_effect: Option<AilmentEffect>,
    pub chill_effect: Option<AilmentEffect>,
    pub threshold: f64,
    pub ignite: Chance,
    pub shock: Chance,
    /// Damage ranges after mitigation, before capping Shock chance.
    pub shock_sources: [[f64; 2]; 5],
    pub chill: Chance,
    pub poison: Chance,
    pub bleed: Chance,
    pub burning: DamageOverTime,
    pub poisoning: DamageOverTime,
    pub bleeding: DamageOverTime,
}

#[derive(Default, Debug, PartialEq)]
pub struct DamageOverTime {
    /// Pre-mitigation ranges contributing to this ailment, by damage type.
    pub sources: [[f64; 2]; 5],
    pub average_roll: f64,
    pub chance: f64,
    pub magnitude: f64,
    pub effective: Option<f64>,
    /// Damage of a single fresh application over its duration, before mitigation.
    pub unmitigated: f64,
    pub dps: f64,
    pub duration: f64,
    pub stacks: f64,
    pub maximum: f64,
}

impl DamageOverTime {
    /// CalcOffence averages both attack passes, including a weapon
    /// which cannot apply the ailment.
    pub fn combined_chance(&self, off: Option<&Self>) -> Option<f64> {
        if let Some(other) = off {
            Some((self.chance + other.chance) / 2.)
        } else {
            (self.maximum > 0.).then_some(self.chance)
        }
    }

    /// Stack limit and damage over the full duration for alternating weapons.
    /// A single-instance ailment keeps the last hand's applied damage.
    /// Stackable damage uses each hand's share of successful applications.
    pub fn alternating_totals(&self, off: &Self, hit_chance: [f64; 2]) -> (f64, Option<f64>) {
        let damage = |dot: &Self| dot.effective.map(|_| dot.dps * dot.duration);
        let main_damage = damage(self);
        let off_damage = damage(off);
        let maximum = self.maximum.max(off.maximum);
        if maximum <= 1. {
            return (maximum, off_damage.or(main_damage));
        }
        let limit = (if main_damage.is_some() {
            self.maximum
        } else {
            0.
        } + if off_damage.is_some() {
            off.maximum
        } else {
            0.
        }) / 2.;
        let total = match (main_damage, off_damage) {
            (Some(main), Some(other)) => {
                let a = self.chance * hit_chance[0];
                let b = off.chance * hit_chance[1];
                (a + b > 0.).then(|| (main * a + other * b) / (a + b))
            }
            _ => main_damage.or(off_damage),
        };
        (limit, total)
    }

    /// The Calcs row weights the strongest roll by one stack's share.
    /// Stackable ailments use a separate total for sustained DPS.
    pub fn combined_dps(&self, off: Option<&Self>) -> Option<f64> {
        let main = self.effective.map(|_| self.dps);
        let Some(other) = off.filter(|o| o.effective.is_some()) else {
            return main;
        };
        let Some(first) = main else {
            return Some(other.dps);
        };
        let best = other.maximum.max(1.).recip();
        Some(first.max(other.dps) * best + first.min(other.dps) * (1. - best))
    }
}

#[derive(Default, Debug, PartialEq, Clone, Copy)]
pub struct AilmentEffect {
    pub duration: f64,
    pub magnitude: f64,
}

#[derive(Default, Debug, PartialEq)]
pub struct Chance {
    pub on_hit: f64,
    pub on_crit: f64,
    pub per_hit: f64,
}

pub(super) struct Source {
    pub raw: damage::Ranges,
    pub crit_chance: f64,
    pub crit_multiplier: f64,
    pub hit_chance: f64,
    pub rate: f64,
    pub cooldown: Option<f64>,
    pub prevent_elemental: bool,
}

pub(super) fn applies(m: &EffectMod) -> bool {
    match m.stat.as_str() {
        "EnemyStunThreshold" | "EnemyStunDurationOnCrit" => m.kind == "INC",
        "Knockback" | "DoubleEnemyStunDurationChance" => m.kind == "BASE",
        "EnemyKnockbackDistance"
        | "EnemyStunDuration"
        | "EnemyFreezeBuildup"
        | "EnemyHeavyStunBuildup"
        | "EnemyElectrocuteBuildup"
        | "EnemyPinBuildup"
        | "EnemyImmobilisationBuildup" => m.kind != "BASE",
        "EnemyIgniteChance" | "EnemyShockChance" | "AilmentChance" | "PoisonChance"
        | "BleedChance" | "BleedChanceOnCrit" | "PoisonChanceOnCrit" => true,
        "EnemyPoiseThreshold" => m.kind == "MORE",
        "CannotIgnite"
        | "CannotChill"
        | "CannotFreeze"
        | "CannotShock"
        | "CannotPin"
        | "CanPin"
        | "PhysicalCanPin"
        | "CannotHeavyStun"
        | "CannotElectrocute"
        | "CanPoison"
        | "ChaosCanElectrocute"
        | "IgniteToChaos"
        | "BleedToFire"
        | "CanIgnite"
        | "CanBleed"
        | "FireCanPoison"
        | "ColdCanPoison"
        | "LightningCanPoison"
        | "PhysicalCanIgnite"
        | "ColdCanBleed"
        | "LightningCanBleed"
        | "ChaosCanBleed"
        | "FireCanBleed"
        | "ChaosCanChill"
        | "ChaosCanFreeze"
        | "ChaosCanIgnite"
        | "ChaosCanShock"
        | "ColdCanIgnite"
        | "ColdCanShock"
        | "ColdCannotChill"
        | "ColdCannotFreeze"
        | "FireCanFreeze"
        | "FireCanShock"
        | "FireCannotIgnite"
        | "LightningCanFreeze"
        | "LightningCanIgnite"
        | "LightningCannotShock"
        | "PhysicalCanChill"
        | "FireCanChill"
        | "LightningCanChill"
        | "PhysicalCanFreeze"
        | "PhysicalCanShock"
        | "BleedDurationBase"
        | "AggravateBleed"
        | "NoExtraBleedDamageToMovingEnemy" => m.kind == "BASE",
        "PoisonStacks" => m.kind != "INC",
        "EnemyFreezeDuration"
        | "EnemyShockDuration"
        | "EnemyChillDuration"
        | "EnemyIgniteDuration"
        | "EnemyBleedDuration"
        | "EnemyPoisonDuration"
        | "EnemyAilmentDuration"
        | "EnemyPhysicalAilmentDuration"
        | "EnemyChaosAilmentDuration"
        | "EnemyElementalAilmentDuration"
        | "DamagingAilmentDuration"
        | "IgniteFaster"
        | "IgniteSlower"
        | "BleedFaster"
        | "BleedSlower"
        | "PoisonFaster"
        | "PoisonSlower"
        | "BleedMagnitude"
        | "PoisonMagnitude"
        | "IgniteMagnitude"
        | "EnemyShockMagnitude"
        | "EnemyChillMagnitude"
        | "DamagingAilmentMagnitude"
        | "AilmentMagnitude"
        | "AilmentEffect" => m.kind != "BASE",
        _ => false,
    }
}

impl Ailments {
    // CalcOffence evaluates these modifiers even for a non-hitting pass.
    pub(super) fn base(threshold: f64, mods: &Mods, crit_chance: f64) -> Self {
        let reduction = -mods.get("EnemyStunThreshold").inc;
        let effective = if reduction > 75. {
            75. + (reduction - 75.) * 25. / (reduction - 50.)
        } else {
            reduction
        };
        let mut stun = mods.get("EnemyStunDuration");
        stun.inc += mods.get("EnemyStunDurationOnCrit").inc * crit_chance / 100.;
        let double = mods.get("DoubleEnemyStunDurationChance").flat.min(100.);
        let inc = mods
            .combined(&[
                "EnemyFreezeDuration",
                "EnemyAilmentDuration",
                "EnemyElementalAilmentDuration",
            ])
            .inc;
        Self {
            threshold,
            freeze_duration_mod: 1. + inc / 100.,
            knockback_distance: (mods.get("Knockback").flat > 0.)
                .then(|| round(4. * mods.get("EnemyKnockbackDistance").factor())),
            enemy_stun_threshold_mod: 1. - effective / 100.,
            enemy_stun_duration: 0.35 * stun.factor() * (1. + double / 100.),
            ..Default::default()
        }
    }
}

impl Source {
    pub fn calculate(
        &self,
        enemy: &Enemy,
        mods: &Mods,
        hit: &damage::Ranges,
        critical: &damage::Ranges,
        melee: bool,
        minion: bool,
    ) -> Ailments {
        let rules = &game().ailments;
        let crit = self.crit_chance / 100.;
        let chance = |normal: f64, critical: f64| {
            let on_hit = if enemy.crit_only {
                0.
            } else {
                normal.min(100.)
            };
            let on_crit = critical.min(100.);
            Chance {
                on_hit,
                on_crit,
                per_hit: on_hit * (1. - crit) + on_crit * crit,
            }
        };
        let elemental = |[low, high]: [f64; 2], factor: f64, name: &str, duration: f64| {
            if self.prevent_elemental || mods.get(&format!("Cannot{name}")).flat > 0. {
                return Chance::default();
            }
            let scaling = mods.combined(&[&format!("Enemy{name}Chance"), "AilmentChance"]);
            let base = (low + high) / 2. / enemy.threshold * factor;
            let normal = scaling.value(base);
            let critical = scaling.value(base * self.crit_multiplier);
            let other = (normal * (1. - crit) + critical * crit)
                * (self.hit_chance / 100. * self.rate * mods.dps_multiplier() * duration - 1.)
                    .max(0.);
            chance(normal + other, critical + other)
        };
        let flat = |key: &str| {
            let bonus = if key == "BleedChance" {
                enemy.bleed_chance
            } else {
                0.
            };
            if key == "PoisonChance" && mods.get("AlwaysPoison").flat > 0. {
                return chance(100., 100.);
            }
            let scaling = mods.combined(&[key, "AilmentChance"]);
            let extra = if key == "BleedChance" {
                "BleedChanceOnCrit"
            } else {
                "PoisonChanceOnCrit"
            };
            let critical = if key == "PoisonChance" && mods.get("PoisonOnCrit").flat > 0. {
                100.
            } else {
                scaling.value(bonus + mods.get(extra).flat)
            };
            chance(scaling.value(bonus), critical)
        };
        // CalcOffence weights the mitigated rolls by critical chance. Physical
        // stun has its own multiplier before the melee multiplier on the sum.
        let mut buildup = [0.; 4];
        if mods.get("AilmentOnly").flat == 0. {
            let [physical_stun, melee_stun] = rules.stun[usize::from(minion)];
            let avg: [f64; 5] = std::array::from_fn(|i| {
                damage::mean(mods, i, hit[i], false) * (1. - crit)
                    + damage::mean(mods, i, critical[i], true) * crit
            });
            let total = avg.iter().sum::<f64>();
            if !self.prevent_elemental && mods.get("CannotFreeze").flat == 0. {
                if mods.get("ColdCannotFreeze").flat == 0. {
                    buildup[0] = avg[2];
                }
                for (i, key) in [
                    (0, "PhysicalCanFreeze"),
                    (1, "FireCanFreeze"),
                    (3, "LightningCanFreeze"),
                    (4, "ChaosCanFreeze"),
                ] {
                    if mods.get(key).flat > 0. || mods.get("CanFreeze").flat > 0. {
                        buildup[0] += avg[i];
                    }
                }
            }
            if !self.prevent_elemental && mods.get("CannotElectrocute").flat == 0. {
                if mods.get("LightningCanElectrocute").flat > 0. {
                    buildup[1] = avg[3];
                }
                if mods.get("ChaosCanElectrocute").flat > 0. {
                    buildup[1] += avg[4];
                }
            }
            buildup[2] =
                // CalcSetup gives every actor ColdCannotHeavyStun.
                (total - avg[2] + avg[0] * (physical_stun - 1.)) * if melee { melee_stun } else { 1. };
            if mods.get("CanPin").flat > 0. {
                buildup[3] = total;
            } else if mods.get("PhysicalCanPin").flat > 0. {
                buildup[3] = avg[0];
            }
            if mods.get("CannotPin").flat > 0. {
                buildup[3] = 0.;
            }
            buildup[0] *= 1. + mods.get("MarkedFreeze").flat / 100.;
            buildup[1] *= 1. + mods.get("MarkedElectrocute").flat / 100.;
            // Daze modifies the enemy's heavy stun buildup only. It does
            // not transfer to pin when the skill converts stun modifiers.
            if enemy.dazed {
                buildup[2] *= 1.5;
            }
            let pin_instead = mods.get("PinBuildupInsteadOfHeavyStunBuildup").flat > 0.;
            if pin_instead || mods.get("CannotHeavyStun").flat > 0. {
                buildup[2] = 0.;
            }
            let poise = (enemy.poise * mods.get("EnemyPoiseThreshold").factor()).floor();
            for (i, key) in [
                "EnemyFreezeBuildup",
                "EnemyElectrocuteBuildup",
                "EnemyHeavyStunBuildup",
                "EnemyPinBuildup",
            ]
            .iter()
            .enumerate()
            {
                let scale = if i == 3 && pin_instead {
                    mods.combined(&[key, "EnemyHeavyStunBuildup", "EnemyImmobilisationBuildup"])
                } else {
                    mods.combined(&[key, "EnemyImmobilisationBuildup"])
                };
                buildup[i] *= rules.buildup[i] / poise * 100. * scale.factor();
            }
        }
        // Ignite uses pre-mitigation damage. Shock and chill use the
        // mitigated hit. A type can contribute only once to each ailment.
        let source = |damage: &damage::Ranges,
                      default: usize,
                      block: &str,
                      disabled: &str,
                      extra: &[(usize, &str)],
                      all: bool| {
            let mut ranges = [[0.; 2]; 5];
            // canDoAilment checks the general prohibition on the default
            // type. Explicit alternative sources remain in the breakdown.
            if !self.prevent_elemental
                && mods.get(disabled).flat == 0.
                && mods.get(block).flat == 0.
            {
                ranges[default] = damage[default];
            }
            for &(i, key) in extra {
                if all || mods.get(key).flat > 0. {
                    ranges[i] = damage[i];
                }
            }
            ranges
        };
        let sum = |sources: &damage::Ranges| {
            std::array::from_fn(|i| sources.iter().map(|range| range[i]).sum::<f64>())
        };
        let shock_sources = source(
            hit,
            3,
            "LightningCannotShock",
            "CannotShock",
            &[
                (0, "PhysicalCanShock"),
                (1, "FireCanShock"),
                (2, "ColdCanShock"),
                (4, "ChaosCanShock"),
            ],
            false,
        );
        let chill = if mods.get("CanChill").flat > 0. {
            sum(hit)
        } else {
            sum(&source(
                hit,
                2,
                "ColdCannotChill",
                "CannotChill",
                &[
                    (0, "PhysicalCanChill"),
                    (1, "FireCanChill"),
                    (3, "LightningCanChill"),
                    (4, "ChaosCanChill"),
                ],
                false,
            ))
        };
        let mut raw = self.raw;
        let override_fire = mods.get("IgniteFireHitDamage").flat;
        if override_fire > 0. {
            raw[1] = [override_fire; 2];
        }
        let ignite_source = source(
            &raw,
            1,
            "FireCannotIgnite",
            "CannotIgnite",
            &[
                (0, "PhysicalCanIgnite"),
                (2, "ColdCanIgnite"),
                (3, "LightningCanIgnite"),
                (4, "ChaosCanIgnite"),
            ],
            mods.get("CanIgnite").flat > 0.,
        );
        let ignition = sum(&ignite_source);
        let mut result = Ailments {
            buildup,
            ignite: elemental(ignition, rules.ignite, "Ignite", rules.flammability),
            shock_sources,
            // Fake hits retain the source breakdown but cannot inflict Shock.
            shock: if mods.get("AilmentOnly").flat > 0. {
                Chance::default()
            } else {
                elemental(sum(&shock_sources), rules.shock, "Shock", 0.)
            },
            chill: if !self.prevent_elemental
                && mods.get("CannotChill").flat == 0.
                && chill.iter().sum::<f64>() / 2. > enemy.threshold / rules.chill
            {
                chance(100., 100.)
            } else {
                Chance::default()
            },
            poison: if mods.get("CannotPoison").flat == 0. {
                flat("PoisonChance")
            } else {
                Chance::default()
            },
            bleed: if mods.get("CannotBleed").flat == 0. {
                flat("BleedChance")
            } else {
                Chance::default()
            },
            ..Ailments::base(enemy.threshold, mods, self.crit_chance)
        };
        // Data.lua caps slower expiration at 75%.
        let debuff_duration = mods.get("EnemyBuffExpireFaster").factor().max(0.25).recip();
        let duration_mod =
            |key| mods.combined(&[key, "EnemyAilmentDuration", "EnemyElementalAilmentDuration"]);
        let effect = |chance: &Chance, base: f64, duration, magnitude| {
            (chance.per_hit > 0.).then(|| AilmentEffect {
                duration: base * duration_mod(duration).factor() * debuff_duration,
                magnitude: mods.combined(&[magnitude, "AilmentMagnitude"]).factor(),
            })
        };
        result.shock_effect = effect(
            &result.shock,
            rules.shock_duration,
            "EnemyShockDuration",
            "EnemyShockMagnitude",
        );
        result.chill_effect = effect(
            &result.chill,
            rules.chill_duration,
            "EnemyChillDuration",
            "EnemyChillMagnitude",
        );
        // CalcOffence records the Flammability sources before testing
        // whether the actor can ignite or deal damage over time.
        result.burning.sources = ignite_source;
        // A hit can still inflict a non-damaging ailment when the actor cannot deal DoT.
        if !minion && mods.get("DealNoDamageOverTime").flat > 0. {
            return result;
        }
        let dot = |index: usize, chance: &Chance, sources: damage::Ranges, mitigation: f64| {
            let range = sum(&sources);
            if chance.on_hit + chance.on_crit <= 0. {
                return DamageOverTime::default();
            }
            let name = crate::Build::ENEMY_AILMENTS[index];
            let kind = ["Elemental", "Chaos", "Physical"][index];
            let maximum = if index == 0 && override_fire > 0. {
                1.
            } else {
                mods.get(&format!("{name}Stacks")).value(1.).max(1.)
            };
            let faster = mods.get(&format!("{name}Faster")).factor()
                / mods.get(&format!("{name}Slower")).factor();
            let bleed_base = mods.get("BleedDurationBase").flat;
            let poison_skill = mods.get("PoisonSkillDuration").flat;
            let mut duration_mod = mods.combined(&[
                &format!("Enemy{name}Duration"),
                "EnemyAilmentDuration",
                &format!("Enemy{kind}AilmentDuration"),
                "DamagingAilmentDuration",
            ]);
            let base = if index == 1 && poison_skill > 0. {
                // Poisonburst Arrow's burst also uses skill duration.
                let skill = mods.get("Duration");
                duration_mod.inc += skill.inc;
                duration_mod.more *= skill.more;
                poison_skill
            } else if index == 2 && bleed_base > 0. {
                bleed_base
            } else {
                rules.duration[index]
            };
            let duration = base * duration_mod.factor().max(0.) / faster * debuff_duration;
            // With no repeat rate or cooldown CalcOffence assumes one use.
            // Requiem, for example, has a firing action but zero base bolts.
            let applications = match self.cooldown {
                Some(cd) if self.rate == 0. => duration / cd,
                Some(cd) => self.rate.min(cd.recip()) * duration,
                None if self.rate > 0. => self.rate * duration,
                None => 1.,
            };
            let applications = if mods.get("TotemAttack").flat > 0. {
                applications * mods.get("TotemsSummoned").flat
            } else {
                applications
            };
            let stacks = match enemy.stack_counts[index] {
                0 => {
                    applications * self.hit_chance / 100. * chance.per_hit / 100.
                        * mods.dps_multiplier()
                }
                count => f64::from(count),
            };
            // PoB estimates the strongest overlapping rolls and the chance
            // that at least one of them came from a critical strike.
            let potential = stacks / maximum;
            let roll = if potential > 1. {
                (stacks - (maximum - 1.) / 2.) / (stacks + 1.)
            } else {
                0.5
            };
            let amount = range[0] + (range[1] - range[0]) * roll;
            let critical = 1. - (1. - crit).powf(potential.max(1.));
            let from_hit = (1. - critical) * chance.on_hit;
            let from_crit = critical * chance.on_crit;
            let mut magnitude = mods
                .combined(&[
                    "AilmentMagnitude",
                    "DamagingAilmentMagnitude",
                    &format!("{name}Magnitude"),
                ])
                .factor();
            // The enemy moving or bleeding being aggravated grants one magnitude bonus,
            // before mitigation and before calculating the energy from an application.
            if index == 2
                && enemy.extra_bleed_damage
                && mods.get("NoExtraBleedDamageToMovingEnemy").flat == 0.
            {
                magnitude *= 2.;
            }
            let scale = rules.damage[index] * magnitude;
            let rate = mods.get("AilmentEffect").factor() * faster;
            let weighted = |normal: f64, critical: f64| {
                if normal + critical > 0. {
                    (normal + self.crit_multiplier * critical) / (normal + critical)
                } else {
                    0.
                }
            };
            let base = amount * weighted(from_hit, from_crit) * scale;
            // Trigger energy uses the mean fresh application, before selecting the strongest stacks.
            let unmitigated = (range[0] + range[1]) / 2.
                * weighted((1. - crit) * chance.on_hit, crit * chance.on_crit)
                * scale
                * rate
                * duration;
            DamageOverTime {
                sources,
                average_roll: roll * 100.,
                chance: from_hit + from_crit,
                magnitude,
                effective: (base > 0.).then_some(mitigation),
                unmitigated,
                dps: (base * rate * stacks.min(maximum) * mitigation).min(DOT_CAP),
                duration,
                stacks,
                maximum,
            }
        };
        if result.ignite.on_hit + result.ignite.on_crit > 0. {
            result.burning = dot(
                0,
                &result.ignite,
                ignite_source,
                enemy.targets[if mods.get("IgniteToChaos").flat > 0. {
                    3
                } else {
                    0
                }]
                .dot_multiplier(),
            );
        }
        result.hit_multiplier = mods.dps_multiplier();
        let mut poison = self.raw;
        if mods.get("CanPoison").flat == 0. {
            for (range, key) in poison[1..4].iter_mut().zip([
                "FireCanPoison",
                "ColdCanPoison",
                "LightningCanPoison",
            ]) {
                if mods.get(key).flat == 0. {
                    *range = [0.; 2];
                }
            }
        }
        result.poisoning = dot(1, &result.poison, poison, enemy.targets[3].dot_multiplier());
        let mut bleed = [[0.; 2]; 5];
        bleed[0] = self.raw[0];
        // Blistering Bond grants independent source and damage type
        // modifiers. Apply resistance only after summing the raw rolls.
        let all = mods.get("CanBleed").flat > 0.;
        for (i, key) in [
            "FireCanBleed",
            "ColdCanBleed",
            "LightningCanBleed",
            "ChaosCanBleed",
        ]
        .into_iter()
        .enumerate()
        {
            if all || mods.get(key).flat > 0. {
                bleed[i + 1] = self.raw[i + 1];
            }
        }
        let taken = if mods.get("BleedToFire").flat > 0. {
            enemy.targets[0].dot_multiplier()
        } else {
            enemy.dot_taken
        };
        result.bleeding = dot(2, &result.bleed, bleed, taken);
        result
    }
}

// The game stores damage per minute as a signed 32-bit integer.
pub(super) const DOT_CAP: f64 = (i32::MAX / 60) as f64;

impl Ailments {
    /// CalcOffence averages both weapon passes, counting an absent
    /// hand-specific effect as zero when the skill alternates hands.
    pub fn combined_effects(&self, off: Option<&Self>) -> [Option<AilmentEffect>; 2] {
        let Some(off) = off else {
            return [self.shock_effect, self.chill_effect];
        };
        let average = |a: Option<AilmentEffect>, b: Option<AilmentEffect>| {
            let a = a.unwrap_or_default();
            let b = b.unwrap_or_default();
            Some(AilmentEffect {
                duration: (a.duration + b.duration) / 2.,
                magnitude: (a.magnitude + b.magnitude) / 2.,
            })
        };
        [
            average(self.shock_effect, off.shock_effect),
            average(self.chill_effect, off.chill_effect),
        ]
    }
    pub(super) fn dps(&self, other: Option<&Self>) -> f64 {
        self.rates(other).into_iter().sum()
    }
    pub(super) fn rates(&self, other: Option<&Self>) -> [f64; 3] {
        let Some(other) = other else {
            return [self.poisoning.dps, self.burning.dps, self.bleeding.dps];
        };
        // CalcOffence combines stackable DPS across alternating weapons.
        // For ailments with a single damaging instance the stronger roll wins.
        let combine = |a: &DamageOverTime, b: &DamageOverTime| {
            if a.maximum.max(b.maximum) > 1. {
                (a.dps + b.dps) / 2.
            } else {
                a.dps.max(b.dps)
            }
        };
        [
            combine(&self.poisoning, &other.poisoning),
            combine(&self.burning, &other.burning),
            combine(&self.bleeding, &other.bleeding),
        ]
    }
}
