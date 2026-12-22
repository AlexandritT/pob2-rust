// Persistent buffs are collected before they are applied. Two copies
// provide the strongest bonus for each stat, independent of socket order.
use super::*;

// Persistent supports give each tier its own named buff. Repeated copies
// of the same tier grant it once, even across weapon sets.
#[derive(Clone, Copy, Deserialize, PartialEq)]
pub(super) enum Linked {
    Clarity,
    Vitality,
    Precision,
    Herbalism,
    Cannibalism,
    Thornskin,
    Direstrike,
    WarmBlooded,
    CoolHeaded,
    StrongHearted,
    Mysticism,
}

impl Linked {
    pub(super) fn apply(self, out: &Stats, mods: &mut Mods, base: f64, effect: f64) {
        let value = scaled(base, effect);
        match self {
            Self::Clarity => mods.0.entry("ManaRegen").or_default().inc += value,
            Self::Vitality => mods.add_flat("LifeRegenPercent", base * effect / 60.),
            Self::Herbalism => mods.0.entry("FlaskLifeRecovery").or_default().inc += value,
            Self::Precision => mods.0.entry("Accuracy").or_default().inc += value,
            Self::Cannibalism => {
                let amount = (f64::from(out.life) * value / 100.).ceil();
                mods.add_flat("LifeOnKill", amount);
            }
            Self::Thornskin => mods.add_flat("Thornskin", value),
            Self::Direstrike => mods.add_flat("Direstrike", value),
            Self::Mysticism => {
                let bonus = mods.0.entry("Mysticism").or_default();
                bonus.flat = bonus.flat.max(value);
            }
            Self::WarmBlooded | Self::CoolHeaded | Self::StrongHearted => {
                let key = match self {
                    Self::WarmBlooded => "SelfFreezeDuration",
                    Self::CoolHeaded => "SelfIgniteDuration",
                    _ => "SelfShockDuration",
                };
                mods.0.entry(key).or_default().more *= 1. + value / 100.;
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Buffs {
    revival: Option<f64>,
    minion_life: f64,
    wind_evasion: f64,
    poison_magnitude: f64,
    regulation: [f64; 3],
    ward_drain: f64,
    rage_effect: f64,
    maximum_rage: f64,
    alternate: HashMap<&'static str, f64>,
}
impl Buffs {
    pub(super) fn record(
        &mut self,
        b: &Build,
        gem: BuffSource<'_>,
        skill: &'static Active,
        out: &mut Stats,
        effect: f64,
        advanced: bool,
    ) {
        let rules = &game().skills.reservations;
        if advanced && let Some((stat, rate)) = &skill.alt_buff {
            let value = (gem.quality * rate).trunc();
            let entry = self.alternate.entry(stat.as_str()).or_default();
            *entry = entry.max(scaled(value, effect));
        }
        match gem.id {
            "WindDancerPlayer" => {
                let [limit, per_stage] = rules.wind_dancer;
                let stages =
                    f64::from(b.skill_counter("windDancerStacks")).min(scaled(limit, effect));
                self.wind_evasion = self.wind_evasion.max(stages * scaled(per_stage, effect));
            }
            "PlagueBearerPlayer" => {
                let rule = &rules.plague;
                let level = gem.level.clamp(1, rule.capacity.len() as i64) as usize - 1;
                let maximum = out.plague_bearer_capacity.get_or_insert(0.);
                *maximum = maximum.max(scaled(rule.capacity[level], effect));
                // MultiplierThreshold with upper=true includes the boundary.
                if advanced && b.enemy_ailment_stacks()[1] <= rule.threshold {
                    let value = (gem.quality * rule.quality).trunc();
                    self.poison_magnitude = self.poison_magnitude.max(scaled(value, effect));
                }
            }
            "CombatFrenzyPlayer" => {
                let rule = &rules.frenzy;
                let level = gem.level.clamp(1, rule.cooldown.len() as i64) as usize - 1;
                let quality = if advanced { gem.quality } else { 0. };
                let seconds = (rule.cooldown[level] + (quality * rule.quality).trunc()) / rule.div;
                let cooldown = out.combat_frenzy_cooldown.get_or_insert(0.);
                *cooldown = cooldown.max(scaled(seconds, effect));
            }
            "AttritionPlayer" => {
                rules.attrition.apply(b, gem, out, effect);
            }
            "SacrificePlayer" => {
                let rule = &rules.sacrifice;
                let level = gem.level.clamp(1, rule.revival.len() as i64) as usize - 1;
                let quality = gem.quality;

                let speed = scaled(
                    rule.revival[level] + (quality * rule.quality).trunc(),
                    effect,
                );
                self.revival = Some(self.revival.map_or(speed, |prev| prev.max(speed)));
                if advanced {
                    self.minion_life = self
                        .minion_life
                        .max(scaled((quality * rule.life).trunc(), effect));
                }
            }
            "ScavengedPlatingPlayer" => {
                rules.plating.apply(b, gem, out, effect, advanced);
            }
            "BerserkPlayer" => {
                let rule = &rules.berserk;
                let level = gem.level.clamp(1, rule.rage_effect.len() as i64) as usize;
                let quality = gem.quality;

                self.rage_effect = self.rage_effect.max(scaled(
                    rule.rage_effect[level - 1] + (quality * rule.quality).trunc(),
                    effect,
                ));
                if advanced {
                    self.maximum_rage = self
                        .maximum_rage
                        .max(scaled((quality * rule.maximum).trunc(), effect));
                }
            }
            "LeylinesPlayer" if b.condition("OnLeyline") => {
                let drain = &rules.leyline_drain;
                let level = gem.level.clamp(1, drain.len() as i64) as usize;
                self.ward_drain = self.ward_drain.max(scaled(drain[level - 1], effect));
            }
            "ChargeRegulationPlayer" => {
                let rule = &rules.regulation;
                let level = gem.level.clamp(1, rule.speed.len() as i64) as usize - 1;

                if out.charges[1] > 0 {
                    self.regulation[0] = self.regulation[0].max(scaled(rule.speed[level], effect));
                }
                if out.charges[2] > 0 {
                    self.regulation[1] =
                        self.regulation[1].max(scaled(rule.defences[level], effect));
                }
                if advanced {
                    let per_charge = (gem.quality * rule.damage_per_charge).trunc();
                    self.regulation[2] = self.regulation[2].max(scaled(per_charge, effect));
                }
            }
            "TrinityPlayer" => {
                let rule = &rules.trinity;
                let count = b.skill_counter("configResonanceCount");
                let level = gem.level.clamp(1, rule.damage.len() as i64) as usize;

                let quality = gem.quality;
                let buff = out.trinity.get_or_insert_default();
                // Scale the per-step modifier before multiplying by completed steps.
                buff.damage = buff
                    .damage
                    .max(scaled(rule.damage[level - 1], effect) * f64::from(count / rule.div));
                if count >= rule.threshold {
                    buff.speed = buff
                        .speed
                        .max(scaled((quality * rule.speed).trunc(), effect));
                }
                if advanced {
                    buff.conversion = buff
                        .conversion
                        .max(scaled((quality * rule.conversion).trunc(), effect));
                }
            }

            _ => (),
        }
    }

    pub(super) fn apply(self, out: &mut Stats, mods: &mut Mods, effect: f64) {
        let Self {
            revival,
            minion_life,
            wind_evasion,
            poison_magnitude,
            regulation,
            ward_drain,
            rage_effect,
            maximum_rage,
            alternate,
        } = self;
        if ward_drain > 0. {
            mods.add_flat("WardDegen", ward_drain);
            out.omitted.push((
                "Leylines".into(),
                "Runic Ward drain applies. The damage bonus has no matching stat in PoB.".into(),
            ));
        }
        if wind_evasion > 0. {
            mods.0.entry("Evasion").or_default().more *= 1. + wind_evasion / 100.;
        }
        if poison_magnitude > 0. {
            mods.0.entry("PoisonMagnitude").or_default().inc += poison_magnitude;
        }
        if out.attrition.as_ref().is_some_and(|buff| buff.culling) {
            mods.add_flat("CanCull", 1.);
        }
        if let Some(speed) = revival {
            mods.0.entry("MinionRevivalSpeed").or_default().more *= 1. + speed / 100.;
            mods.add_flat("SacrificeMinionLife", minion_life);
        }
        if let Some(buff) = &out.scavenged_plating {
            mods.0.entry("Armour").or_default().more *= 1. + buff.armour / 100.;
        }
        if rage_effect > 0. {
            mods.0.entry("RageEffect").or_default().inc += rage_effect;
            mods.add_flat("MaximumRage", maximum_rage);
            // Life loss is a percentage scaled to hundredths before the Rage multiplier.
            let loss = (game().skills.reservations.berserk.loss * effect * 100.).floor() / 100.;
            mods.add_flat("BerserkLifeLossPerRage", loss);
        }
        for (stat, value) in alternate {
            mods.0.entry(stat).or_default().inc += value;
        }
        let [mut speed, defences, per_charge] = regulation;
        if defences > 0. {
            for stat in ["Armour", "Evasion", "EnergyShield"] {
                mods.0.entry(stat).or_default().more *= 1. + defences / 100.;
            }
        }
        if per_charge > 0. {
            mods.0.entry("Damage").or_default().inc +=
                per_charge * out.charges.iter().map(|&n| f64::from(n)).sum::<f64>();
        }
        if let Some(buff) = &out.trinity {
            mods.0.entry("ElementalDamage").or_default().more *= 1. + buff.damage / 100.;
            speed += buff.speed;
            mods.add_flat("PhysicalDamageConvertToRandom", buff.conversion);
        }
        if speed > 0. {
            for key in ["Speed", "WarcrySpeed", "TotemPlacementSpeed"] {
                mods.0.entry(key).or_default().inc += speed;
            }
        }
    }
}
