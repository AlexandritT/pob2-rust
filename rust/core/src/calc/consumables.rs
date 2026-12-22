use super::*;

/// Per-use effects are event based. They do not imply a use rate.
#[derive(Debug, Default, PartialEq)]
pub struct CharmUse {
    pub slot: String,
    pub trigger: Option<&'static str>,
    pub capacity: f64,
    pub cost: f64,
    pub gain_on_kill: f64,
    pub life: f64,
    pub energy_shield_recharge: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct FlaskStats {
    pub effect: f64,
    pub charm_effect: f64,
    pub charm_limit: u32,
    pub empty_charms: u32,
    pub charms: Vec<CharmUse>,
    /// Includes local charge gain. Global rates above remain unmodified.
    pub charges_per_second: [f64; 2],
    pub local_gain: [f64; 2],
    pub mana_per_use: [f64; 2],
    pub can_have_genius: bool,
    pub charm_charge_gen: f64,
    pub flask_duration: f64,
    pub charm_duration: f64,
    /// Increased charges gained and used, separate from passive generation.
    pub flask_gained: f64,
    pub flask_used: f64,
    pub life_gained: f64,
    pub life_used: f64,
    pub mana_gained: f64,
    pub mana_used: f64,
    pub charm_gained: f64,
    pub charm_used: f64,
    pub charge_gen: f64,
    pub life_charge_gen: f64,
    pub mana_charge_gen: f64,
    pub utility_charge_gen: f64,
    /// Capacity of each equipped flask, independent of its active switch.
    pub life_max: [Option<f64>; 2],
    pub mana_max: [Option<f64>; 2],
    /// Per-use amounts from the item tooltip, independent of the active switch.
    pub instant: [f64; 2],
    pub instant_energy_shield: [f64; 2],
    pub life_consumed: f64,
    pub mana_consumed: f64,
}

impl FlaskStats {
    pub(super) fn finish_life_recovery(&mut self, mods: &Mods) {
        let factor = mods.get("FlaskLifeRecovery").factor();
        for (i, life) in self.life_max.iter().enumerate() {
            if life.is_some() {
                self.instant[i] *= factor;
                self.mana_per_use[i] *= factor;
                self.instant_energy_shield[i] *= factor;
            }
        }
    }
    fn calculate(&mut self, mods: &Mods) {
        let charge_gen = mods.get("FlaskChargesGenerated").flat;
        let charm_limit = if mods.get("CannotUseCharms").flat > 0. {
            0
        } else {
            mods.get("CharmLimit").flat.min(3.) as u32
        };
        *self = Self {
            effect: mods.get("FlaskEffect").inc,
            charm_effect: mods.get("CharmEffect").inc,
            charm_limit,
            empty_charms: charm_limit,
            can_have_genius: self.can_have_genius,
            charm_charge_gen: mods.get("CharmChargesGenerated").flat,
            flask_duration: mods.get("FlaskDuration").inc,
            charm_duration: mods.get("CharmDuration").inc,
            flask_gained: mods.get("FlaskChargesGained").inc,
            flask_used: mods.get("FlaskChargesUsed").inc,
            life_gained: mods
                .combined(&["FlaskChargesGained", "LifeFlaskChargesGained"])
                .inc,
            life_used: mods
                .combined(&["FlaskChargesUsed", "LifeFlaskChargesUsed"])
                .inc,
            mana_gained: mods
                .combined(&["FlaskChargesGained", "ManaFlaskChargesGained"])
                .inc,
            mana_used: mods
                .combined(&["FlaskChargesUsed", "ManaFlaskChargesUsed"])
                .inc,
            charm_gained: mods.get("CharmChargesGained").inc,
            charm_used: mods.get("CharmChargesUsed").inc,
            charge_gen,
            life_charge_gen: charge_gen + mods.get("LifeFlaskChargesGenerated").flat,
            mana_charge_gen: charge_gen + mods.get("ManaFlaskChargesGenerated").flat,
            utility_charge_gen: charge_gen + mods.get("UtilityFlaskChargesGenerated").flat,
            ..Self::default()
        }
    }

    pub(super) fn apply_supports(&mut self, mods: &mut Mods) {
        // PercentStat floors each flask separately before summing. The
        // cost uses equipped flasks even when recovery is inactive.
        let consumed = |slots: [Option<f64>; 2], percent: f64| {
            slots
                .into_iter()
                .flatten()
                .map(|n| (n * percent / 100.).floor())
                .sum::<f64>()
        };
        self.life_consumed = consumed(self.life_max, mods.get("LifeFlaskMaxChargesPercent").flat);
        self.mana_consumed = consumed(self.mana_max, mods.get("ManaFlaskMaxChargesPercent").flat);
        if self.life_consumed > 0. {
            let amount = mods.get("BleedPerLifeFlaskCharge").flat * self.life_consumed;
            mods.0.entry("BleedMagnitude").or_default().more *= 1. + amount / 100.;
        }
        if self.mana_consumed > 0. {
            mods.add_flat(
                "DamageGainAsLightning",
                mods.get("LightningPerManaFlaskCharge").flat * self.mana_consumed,
            );
        }
    }
}

impl Calculation {
    pub(super) fn flask_generation(&self, line: &str) -> Option<(&'static str, f64, bool)> {
        let (line, mut enabled) =
            if let Some(s) = line.strip_prefix("while a unique enemy is in your presence, ") {
                (s, self.conditions.contains(&"EnemyRareOrUnique"))
            } else if let Some(s) =
                line.strip_prefix("while a pinnacle atlas boss is in your presence, ")
            {
                (s, self.conditions.contains(&"PinnacleBoss"))
            } else {
                (line, true)
            };
        if let Some(rest) = line.strip_prefix("charms gain ") {
            let n = rest
                .strip_suffix(" charges per second")
                .or_else(|| rest.strip_suffix(" charge per second"))?
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.)?;
            return Some(("CharmChargesGenerated", n, enabled));
        }
        let (kind, amount) = line.split_once("flasks gain ")?;
        let key = match kind {
            "" => "FlaskChargesGenerated",
            "life " => "LifeFlaskChargesGenerated",
            "mana " => "ManaFlaskChargesGenerated",
            "utility " => "UtilityFlaskChargesGenerated",
            _ => return None,
        };
        let (n, interval) = amount.split_once(' ')?;
        let n = if n == "a" {
            1.
        } else {
            n.parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.)?
        };
        let interval = interval
            .strip_prefix("charges ")
            .or_else(|| interval.strip_prefix("charge "))?;
        let rate = match interval {
            "per second" => n,
            "per second if you've hit a unique enemy recently" => {
                // PoB calculates flask generation before the main skill sets HitRecently.
                enabled &=
                    self.conditions.contains(&"EnemyRareOrUnique") && self.configured_hit_recently;
                n
            }
            _ => {
                n / f64::from(
                    interval
                        .strip_prefix("every ")?
                        .strip_suffix(" seconds")?
                        .parse::<u32>()
                        .ok()
                        .filter(|v| *v > 0)?,
                )
            }
        };
        Some((key, rate, enabled))
    }

    pub(super) fn consumables(&mut self, mut equipped: Vec<(String, String, bool)>) {
        if self.out.flasks.can_have_genius && self.conditions.contains(&"AlchemistsGenius") {
            let effect = 1. + self.mods.get("BuffEffectOnSelf").inc / 100.;
            self.mods.0.entry("FlaskEffect").or_default().inc += (10. * effect).floor();
            self.mods.0.entry("FlaskChargesGained").or_default().inc += (20. * effect).floor();
        }
        // Only active charms enter the list. A later belt or a prohibition
        // can change whether any of them fit. Evaluate their conditions now.
        if self.mods.get("CharmLimit").flat > 0.
            && self.mods.get("CannotUseCharms").flat == 0.
            && equipped
                .iter()
                .any(|(slot, _, active)| *active && slot.starts_with("Charm "))
        {
            self.conditions.push("UsingCharm");
            for (source, line) in std::mem::take(&mut self.charm_lines) {
                self.apply(&source, &line, None);
            }
        } else {
            self.out.inactive.append(&mut self.charm_lines);
        }
        self.out.flasks.calculate(&self.mods);
        if equipped.is_empty() {
            return;
        }
        equipped.sort_by(|a, b| a.0.cmp(&b.0));
        let mut recovery = [None, None];
        let mut buffs: Vec<(&EffectMod, f64)> = Vec::new();
        for (slot, raw, enabled) in equipped {
            let mut lines = item_lines(&raw);
            let name = lines.next().unwrap_or_default();
            let Some((base, data)) = game()
                .item_bases
                .get(name)
                .and_then(|b| b.consumable.as_ref().map(|d| (b, d)))
            else {
                self.out.omitted.push((slot, name.into()));
                continue;
            };
            let charm = base.kind == "Charm";
            if charm {
                if self.out.flasks.empty_charms == 0 {
                    continue;
                }
                self.out.flasks.empty_charms -= 1;
            }
            let mut local = Mods::default();
            let mut quality = 0.;
            let mut use_effect = CharmUse::default();
            let mut ward_regen = 0.;
            let mut conditional = Vec::new();
            for line in lines {
                if let Some(([m], scale)) = game().modifiers(line)
                    && (matches!(
                        (m.stat.as_str(), m.kind.as_str()),
                        ("FlaskCharges", "BASE" | "INC")
                    ) || (charm && m.stat == "FlaskChargesUsed" && m.kind == "INC")
                        || (!charm
                            && matches!(
                                (m.stat.as_str(), m.kind.as_str()),
                                ("FlaskRecovery" | "FlaskChargesGained", "INC")
                                    | ("FlaskInstantRecovery", "BASE")
                            )))
                    && m.flags == 0
                    && m.condition.is_none()
                    && m.scaling.is_none()
                {
                    local.add(m, scale);
                    self.out.applied.push((slot.clone(), line.into()));
                } else if let Some(q) = line
                    .strip_prefix("Quality: ")
                    .and_then(|s| s.trim_end_matches('%').parse::<f64>().ok())
                {
                    quality = q;
                } else if !charm
                    && base.subtype == "Life"
                    && let Some(percent) =
                        amount_between(line, "Removes ", "% of Life Recovered from Mana when used")
                {
                    local.add_flat("ManaRemovedPerLifeRecovered", percent);
                    self.out.applied.push((slot.clone(), line.into()));
                } else if !enabled {
                    continue;
                } else if charm && data.trigger.as_deref() == Some(line) {
                    use_effect.trigger = data.trigger.as_deref();
                    self.out.applied.push((slot.clone(), line.into()));
                } else if charm
                    && let Some(chance) =
                        amount_between(line, "", "% Chance to gain a charge when you kill an enemy")
                {
                    use_effect.gain_on_kill += chance;
                    self.out.applied.push((slot.clone(), line.into()));
                } else if charm
                    && let Some(life) = amount_between(line, "Recover ", " Life when Used")
                {
                    use_effect.life += life;
                    self.out.applied.push((slot.clone(), line.into()));
                } else if charm && line == "Energy Shield Recharge starts on use" {
                    use_effect.energy_shield_recharge = true;
                    self.out.applied.push((slot.clone(), line.into()));
                } else if !charm
                    && let Some(([m], scale)) = game().modifiers(line)
                    && matches!(
                        (m.stat.as_str(), m.kind.as_str()),
                        ("FlaskLifeRecoveryLowLife", "MORE") | ("LifeDegenPercent", "BASE")
                    )
                    && m.flags == 0
                    && m.scaling.is_none()
                    && let Some((name, false)) = &m.condition
                    && (name.matches(&["LowLife", "LowMana"])
                        || name.matches(&["NoRunicWard", "UsingFlask"]))
                {
                    if name.matches(&self.conditions) {
                        conditional.push((m, m.value * scale));
                        self.out.applied.push((slot.clone(), line.into()));
                    } else {
                        self.out.inactive.push((slot.clone(), line.into()));
                    }
                } else if let Some(([m], scale)) = game().modifiers(line)
                    && m.flags == 0
                    && m.condition.is_none()
                    && m.scaling.is_none()
                    && matches!(
                        (m.stat.as_str(), m.kind.as_str()),
                        ("Duration", "INC" | "MORE")
                            | (
                                "FlaskEffect" | "CharmEffect" | "LocalEffect" | "FlaskRecoveryRate",
                                "INC"
                            )
                            | (
                                "LifeFlaskEffectNotRemoved" | "ManaFlaskEffectNotRemoved",
                                "BASE"
                            )
                    )
                {
                    local.add(m, scale);
                    self.out.applied.push((slot.clone(), line.into()));
                } else if !charm
                    && let Some(([m], scale)) = game().modifiers(line)
                    && m.stat == "WardRegenPercent"
                    && m.kind == "BASE"
                    && m.condition
                        .as_ref()
                        .is_some_and(|(var, neg)| var.matches(&["UsingFlask"]) && !*neg)
                {
                    ward_regen += m.value * scale;
                    self.out.applied.push((slot.clone(), line.into()));
                } else if charm
                    && line.eq_ignore_ascii_case("Defend with 200% of Armour during effect")
                {
                    self.apply(&slot, "Defend with 200% of Armour", None);
                } else if !line.is_empty()
                    && line != "--------"
                    && !line.split_once(": ").is_some_and(|(key, value)| {
                        matches!(key, "Implicits" | "Item Level" | "LevelReq")
                            && value.parse::<u32>().is_ok()
                    })
                {
                    self.out.omitted.push((slot.clone(), line.into()));
                }
            }
            let effect = if charm { "CharmEffect" } else { "FlaskEffect" };
            let mut inc =
                local.get(effect).inc + local.get("LocalEffect").inc + self.mods.get(effect).inc;
            if charm
                && raw
                    .lines()
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case("Rarity: MAGIC"))
            {
                inc += self.mods.get("MagicCharmEffect").inc;
            }
            let factor = 1. + inc / 100.;
            if charm {
                use_effect.slot = slot.clone();
                use_effect.capacity = local.get("FlaskCharges").value(data.charges);
                let cost = local.get("FlaskChargesUsed").value(data.used).floor();
                use_effect.cost = (cost * self.mods.get("CharmChargesUsed").factor()).floor();
                use_effect.life = scaled(use_effect.life, factor);
                self.out.flasks.charms.push(use_effect);
                // Base buffs on two copies of the same charm share a single
                // maximum. Both copies still consume an available slot.
                for buff in &data.buff {
                    if let Some(([m], scale)) = game().modifiers(buff)
                        && matches!(
                            m.stat.as_str(),
                            "ChaosResist" | "FireResist" | "ColdResist" | "LightningResist"
                        )
                    {
                        let value = scaled(m.value * scale, factor);
                        if let Some((_, old)) =
                            buffs.iter_mut().find(|(other, _)| other.stat == m.stat)
                        {
                            *old = old.max(value);
                        } else {
                            buffs.push((m, value));
                        }
                        self.out.applied.push((slot.clone(), buff.clone()));
                    } else {
                        self.apply(&slot, buff, None);
                    }
                }
            } else {
                let index = match slot.as_str() {
                    "Flask 1" => 0,
                    "Flask 2" => 1,
                    _ => continue,
                };
                let capacity = match base.subtype.as_str() {
                    "Life" => &mut self.out.flasks.life_max,
                    "Mana" => &mut self.out.flasks.mana_max,
                    _ => continue,
                };
                capacity[index] = Some(local.get("FlaskCharges").value(data.charges));
                let amount =
                    data.amount * (1. + quality / 100.) * local.get("FlaskRecovery").factor();
                if enabled {
                    self.mods
                        .add_flat("WardRegenPercent", scaled(ward_regen, factor));
                    for (m, value) in conditional {
                        self.mods.add_scaled(m, scaled(value, factor));
                    }
                }
                recovery[index] = Some((
                    base.subtype.as_str(),
                    amount,
                    data,
                    local,
                    enabled.then_some(factor),
                ));
            }
        }
        for (m, value) in buffs {
            self.mods.add_scaled(m, value);
        }
        // ItemsTab combines the flask's instant percentage with global
        // bonuses. CalcPerform uses only the local one for sustained recovery.
        for (index, dose) in recovery.into_iter().enumerate() {
            let Some((resource, amount, data, local, active)) = dose else {
                continue;
            };
            let total = amount * self.mods.get(&format!("Flask{resource}Recovery")).factor();
            let flasks = &mut self.out.flasks;
            let (generation, global_gain) = if resource == "Life" {
                (flasks.life_charge_gen, flasks.life_gained)
            } else {
                (flasks.mana_charge_gen, flasks.mana_gained)
            };
            flasks.local_gain[index] = local.get("FlaskChargesGained").inc;
            flasks.charges_per_second[index] =
                generation * (1. + (global_gain + flasks.local_gain[index]) / 100.);
            let percent = local.get("FlaskInstantRecovery").flat
                + self.mods.get("FlaskInstantRecovery").flat
                + self
                    .mods
                    .get(&format!("{resource}FlaskInstantRecovery"))
                    .flat;
            let effect = 1. + self.out.flasks.effect / 100.;
            let low = if resource == "Life" {
                (self.mods.get("FlaskLifeRecoveryLowLife").more - 1.).max(0.)
            } else {
                0.
            };
            // Apply global life recovery to the per-use tooltip after persistent
            // buffs. CalcPerform already uses the earlier value for gradual recovery.
            let instant_base = if resource == "Life" { amount } else { total };
            let instant = instant_base * percent / 100. * (effect + low);
            // Per-use cost is a fraction of the full potential recovery.
            // finish_life_recovery applies persistent bonuses afterwards.
            self.out.flasks.mana_per_use[index] =
                amount * (effect + low) * local.get("ManaRemovedPerLifeRecovered").flat / 100.;
            if resource == "Life" && self.mods.get("LifeFlaskAppliesToEnergyShield").flat > 0. {
                self.out.flasks.instant_energy_shield[index] = instant;
            }
            if resource != "Life" || self.mods.get("LifeFlaskDoesNotApply").flat == 0. {
                self.out.flasks.instant[index] = instant;
            }
            if let Some(factor) = active {
                self.flask(resource, data, &local, total, factor);
            }
        }
    }
    fn flask(&mut self, resource: &str, data: &Consumable, local: &Mods, total: f64, effect: f64) {
        let life = resource == "Life";
        if life && self.mods.get("CannotRecoverLifeOutsideLeech").flat > 0. {
            return;
        }
        let guard = self
            .mods
            .get(&format!("GuardFrom{resource}FlaskRecovery"))
            .flat;
        if guard > 0. {
            let amount = total * self.mods.get("FlaskDuration").factor() * guard / 100.;
            let limit = self.mods.0.entry("GuardAbsorbLimit").or_default();
            limit.flat = limit.flat.max(amount);
        }
        let persist = format!("{resource}FlaskEffectNotRemoved");
        if local.get(&persist).flat + self.mods.get(&persist).flat == 0. {
            return;
        }
        let duration = tenths(
            data.duration * local.get("Duration").factor()
                / local.get("FlaskRecoveryRate").factor(),
        );
        if duration <= 0. {
            return;
        }
        // Global flask duration increases both gradual recovery and duration.
        let mut gradual = total * (1. - local.get("FlaskInstantRecovery").flat / 100.);
        let more = self.mods.get("FlaskLifeRecoveryLowLife").more;
        let global_effect = 1. + self.out.flasks.effect / 100.;
        if life && more > 1. && global_effect > 0. {
            // PoB undoes global effect on the Low Life bonus alone before
            // applying the final flask effect to the recovery per second.
            gradual *= 1. + (more - 1.) / global_effect;
        }
        let rate = gradual / duration
            * self.mods.get("FlaskRecoveryRate").factor()
            * self
                .mods
                .get(&format!("Flask{resource}RecoveryRate"))
                .factor();
        let per_second = scaled(rate, effect);
        if life {
            if self.mods.get("LifeFlaskDoesNotApply").flat == 0. {
                self.mods.add_flat("LifeRecovery", per_second);
            }
            if self.mods.get("LifeFlaskAppliesToEnergyShield").flat > 0. {
                self.mods.add_flat("EnergyShieldRecovery", per_second);
            }
            let ward = self.mods.get("LifeFlaskRecoveryAppliesToWard").flat;
            if ward > 0. {
                self.mods
                    .add_flat("WardRecovery", scaled(rate * ward / 100., effect));
            }
        } else {
            self.mods.add_flat("ManaRecovery", per_second);
            if self.mods.get("ManaFlaskAppliesToLife").flat > 0. {
                self.mods.add_flat("LifeRecovery", per_second);
            }
        }
    }
}
