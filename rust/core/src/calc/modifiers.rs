use super::*;

#[derive(Deserialize, Clone, PartialEq)]
#[serde(untagged)]
pub(super) enum Condition {
    Single(String),
    Any(Vec<String>),
    All { all: [String; 2] },
}
impl Condition {
    pub(super) fn matches(&self, active: &[&str]) -> bool {
        match self {
            Self::Single(name) => active.contains(&name.as_str()),
            Self::Any(names) => names.iter().any(|name| active.contains(&name.as_str())),
            Self::All { all } => all.iter().all(|name| active.contains(&name.as_str())),
        }
    }
}

#[derive(Deserialize, Clone, PartialEq)]
pub(crate) struct EffectMod {
    pub stat: String,
    pub kind: String,
    pub value: f64,
    pub flags: u64,
    pub global: bool,
    #[serde(default)]
    pub(super) scaling: Option<Scaling>,
    #[serde(default)]
    pub(super) condition: Option<(Condition, bool)>,
    #[serde(default)]
    pub(super) minion: bool,
    #[serde(default)]
    pub(super) attack_keyword: bool,
    #[serde(default)]
    pub(super) totem: bool,
    #[serde(default)]
    pub(super) distance: Option<DistanceRamp>,
    #[serde(default)]
    pub(super) fire_spell: bool,
    #[serde(default)]
    pub(super) minimum_supports: Option<[i32; 3]>,
    #[serde(default)]
    pub(super) warcry: bool,
    #[serde(default)]
    pub(super) companion_only: bool,
    #[serde(default)]
    pub(super) arrow: bool,
    /// An ExtraAura restricted to allies, distinct from minion modifiers.
    #[serde(default)]
    pub(super) allies_only: bool,
    #[serde(default)]
    pub(super) skill_type: Option<(Box<[u32]>, bool)>,
    #[serde(default)]
    pub(super) slots: Box<[String]>,
    #[serde(default)]
    pub(super) threshold: Option<Box<CountThreshold>>,
    #[serde(default)]
    pub(super) minion_condition: Option<MinionCondition>,
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
pub(super) enum MinionCondition {
    FullLife,
    FullEnergyShield,
    CommandableSkill,
    HitRecently,
}

#[derive(Deserialize, Clone, PartialEq)]
enum ThresholdSource {
    #[serde(rename = "enemyDistance")]
    EnemyDistance,
    BuriedBladesInPresence,
}
#[derive(Deserialize, Clone, PartialEq)]
pub(super) struct CountThreshold {
    source: ThresholdSource,
    limit: f64,
    upper: bool,
    nearby: bool,
}
impl CountThreshold {
    pub(super) fn multiplier(&self, distance: f64, nearby: u32, buried_blades: i32) -> f64 {
        let value = match self.source {
            ThresholdSource::EnemyDistance => distance,
            ThresholdSource::BuriedBladesInPresence => f64::from(buried_blades),
        };
        // ModStore's upper and lower thresholds both include equality.
        if (self.upper && value > self.limit) || (!self.upper && value < self.limit) {
            0.
        } else if self.nearby {
            f64::from(nearby)
        } else {
            1.
        }
    }
}

#[derive(Deserialize, Clone, PartialEq)]
pub(super) struct DistanceRamp([[f64; 2]; 2]);
impl DistanceRamp {
    pub(super) fn factor(&self, distance: f64) -> f64 {
        let [[start, near], [end, far]] = self.0;
        near + (far - near) * ((distance - start) / (end - start)).clamp(0., 1.)
    }
}

#[derive(Deserialize, Clone, PartialEq)]
pub(super) struct Scaling {
    source: String,
    divisor: f64,
    limit: Option<f64>,
    limit_total: bool,
    base: f64,
}

impl Scaling {
    pub fn recent_poison_cap(&self) -> Option<f64> {
        self.limit
            .filter(|_| self.source == "PoisonAppliedRecently")
    }
    pub fn needs_defence(&self) -> bool {
        matches!(
            self.source.as_str(),
            "BlockChance"
                | "MinionPresenceCount"
                | "LowestOfArmourAndEvasion"
                | "LifePercent"
                | "Mana"
                | "ManaPercent"
                | "ManaPercentFloor"
        )
    }
    pub fn by_rage(&self) -> bool {
        matches!(self.source.as_str(), "Rage" | "RageEffect")
    }
    pub fn by_life(&self) -> bool {
        self.source == "Life"
    }
    pub fn by_spirit(&self) -> bool {
        self.source == "Spirit"
    }
    pub fn by_level(&self) -> bool {
        self.source == "Level"
    }
    pub fn value(&self, out: &Stats, gear: &defence::Gear, b: &Build, value: f64) -> f64 {
        let amount = match self.source.as_str() {
            "TotemsSummoned" => out.totems_summoned as i32,
            "LowestAttribute" => *out.attributes.iter().min().unwrap(),
            "LowestOfArmourAndEvasion" => out.armour.min(out.evasion),
            "LowestOfArmourAndEvasionOnHelmet" => gear.lower_rating("Helmet"),
            "LowestOfArmourAndEvasionOnBoots" => gear.lower_rating("Boots"),
            "BodyEnergyShieldPercent" => {
                return (gear.ratings("Body Armour")[2] * (value / self.divisor)).ceil();
            }
            source if source.starts_with("ArmourPercentOn") => {
                let slot = source.trim_start_matches("ArmourPercentOn");
                return (gear.ratings(slot)[0] * (value / self.divisor)).ceil();
            }
            "ArmourOnHelmet" => gear.ratings("Helmet")[0] as i32,
            "ArmourOnGloves" => gear.ratings("Gloves")[0] as i32,
            "EnergyShieldOnHelmet" => gear.ratings("Helmet")[2] as i32,
            "EnergyShieldOnBoots" => gear.ratings("Boots")[2] as i32,
            "EnergyShieldOnBody Armour" => gear.ratings("Body Armour")[2] as i32,
            "EvasionOnBody Armour" => gear.ratings("Body Armour")[1] as i32,
            "ArmourAndEvasionOnShield" => {
                let [armour, evasion, ..] = gear.ratings("Weapon 2");
                (armour + evasion) as i32
            }
            "Str" => out.attributes[0],
            "Dex" => out.attributes[1],
            "Int" => out.attributes[2],
            "Level" => i32::from(b.level),
            "MinionPresenceCount" => out.minions_in_presence.min(i32::MAX as u32) as i32,
            "ComboStacks" => b.skill_counter("multiplierCombo").min(i32::MAX as u32) as i32,
            "PoisonAppliedRecently" => b
                .skill_counter("multiplierPoisonAppliedRecently")
                .min(i32::MAX as u32) as i32,
            "HazardsTriggeredPast8s" => b
                .skill_counter("multiplierHazardsTriggeredPast8s")
                .min(i32::MAX as u32) as i32,
            "WarcryUsedRecently" => {
                if b.condition("UsedWarcryRecently") {
                    b.skill_counter("multiplierWarcryUsedRecently") as i32
                } else {
                    0
                }
            }
            "DifferentAmmoFired" => game().skills.recent_types(
                b,
                "multiplierDifferentAmmoFired",
                game().skills.ammo_type,
            ),
            "DifferentGrenadeFired" => game().skills.recent_types(
                b,
                "multiplierDifferentGrenadeFired",
                game().skills.grenade_type,
            ),
            "Life" => out.life,
            "Spirit" => out.spirit,
            "BlockChance" => out.defence.block as i32,
            "EvasionOnAllArmourItems" => out.gear[1] as i32,
            "EnergyShieldOnAllArmourItems" => out.gear[2] as i32,
            "LifePercent" => return (f64::from(out.life) * (value / self.divisor)).ceil(),
            "Mana" => out.mana,
            "ManaPercent" => return (f64::from(out.mana) * (value / self.divisor)).ceil(),
            "ManaPercentFloor" => return (f64::from(out.mana) * (value / self.divisor)).floor(),
            "GrandSpectrum" => out.grand_spectrums,
            "AllocatedConnectedNotable" => out.smith_notables.unwrap_or_default(),
            "BuriedBladesInPresence" => out.buried_blades,
            "Rage" => out.rage.map_or(0, |r| r.current as i32),
            "RageEffect" => out.rage.map_or(0, |r| r.effect as i32),
            "StunnedRecently" => out.stuns_recently,
            "RedSupportGems" => out.support_gems[0],
            "GreenSupportGems" => out.support_gems[1],
            "BlueSupportGems" => out.support_gems[2],
            "PowerCharge" => out.charges[0],
            "FrenzyCharge" => out.charges[1],
            "EnduranceCharge" => out.charges[2],
            "RemovablePowerCharge" => out.removable_charges[0],
            "RemovableFrenzyCharge" => out.removable_charges[1],
            "RemovableEnduranceCharge" => out.removable_charges[2],
            _ => unreachable!("validated in build.rs"),
        };
        let mult = (f64::from(amount) / self.divisor + 0.0001).floor();
        let limit = self.limit.unwrap_or(f64::INFINITY);
        if self.limit_total {
            (value * mult + self.base).min(limit)
        } else {
            value * mult.min(limit) + self.base
        }
    }
}

impl Calculation {
    /// Effects with an incomplete parse in ModCache. Return the activation
    /// state separately so Calcs distinguishes a disabled or unrelated skill.
    pub(super) fn skill_bonus(&mut self, line: &str) -> Option<bool> {
        if let Some(value) = amount_between(line, "Hazards have ", "% Surpassing Chance to Rearm") {
            let skill = self
                .cast
                .as_ref()
                .map(|c| &c.selected)
                .or_else(|| self.strike.as_ref().map(|s| &s.active));
            if skill.and_then(|s| s.has_type(game().skills.hazard_type)) != Some(true) {
                return Some(false);
            }
            self.out.hazard_rearm_chance += value;
        } else if let Some(value) =
            amount_between(line, "Sand Disks have ", "% increased Area of Effect")
        {
            if self
                .strike
                .as_ref()
                .is_none_or(|s| s.active.id != "SandDiskPlayer")
            {
                return Some(false);
            }
            self.mods.0.entry("AreaOfEffect").or_default().inc += value;
        } else if let Some(value) =
            amount_between(line, "Poisons you inflict deal Damage ", "% slower")
        {
            self.out.slower_poison += value;
            if self.ignore_slower_poison {
                return Some(false);
            }
            // CalcOffence divides the faster factor by the slower factor.
            self.mods.0.entry("PoisonSlower").or_default().inc += value;
        } else if let Some(value) = amount_between(line, "", "% reduced Projectile Range") {
            self.mods.add_flat("ProjectileRangeReduction", value);
        } else {
            let value = amount_between(
                line,
                "",
                "% chance for Attacks to Maim on Hit against Poisoned Enemies",
            )?;
            if !self.conditions.contains(&"EnemyPoisoned")
                || !(self.strike.is_some() || self.cast.as_ref().is_some_and(Cast::is_attack))
            {
                return Some(false);
            }
            self.out.maim_on_hit = (self.out.maim_on_hit + value).min(100.);
        }
        Some(true)
    }
}

// Permit exactly one decimal roll. Preserve every other character, including
// the sign, so an extra condition can never match an unconditional line.
fn roll(line: &str) -> Option<(String, f64)> {
    let start = line.find(|c: char| c.is_ascii_digit())?;
    let end = line[start..]
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .map_or(line.len(), |n| start + n);
    let n: f64 = line[start..end].parse().ok()?;
    if !n.is_finite() || n > i32::MAX as f64 {
        return None;
    }
    Some((format!("{}#{}", &line[..start], &line[end..]), n))
}

// A duration, interval or amount in these lines enables the configuration
// control. It does not supply the current number of stacks on the enemy.
pub(super) fn grants_critical_weakness(line: &str) -> bool {
    if !line.contains("critical weakness") {
        return false;
    }
    if matches!(
        line,
        "enemies in your presence gain critical weakness every second"
            | "inflicts critical weakness on hit"
    ) {
        return true;
    }
    roll(line).is_some_and(|(pattern,_)|matches!(pattern.as_str(),
        "every second, inflicts critical weakness on enemies in your presence for # second" |
        "every second, inflicts critical weakness on enemies in your presence for # seconds" |
        "applies critical weakness to enemies every # second" |
        "applies critical weakness to enemies every # seconds" |
        "apply # critical weakness to enemies when consuming a mark on them"
    ))
}
impl Game {
    pub(crate) fn index_modifiers(&mut self) {
        // Only infer a template where every cached output is the literal
        // magnitude or its negative. Exclude ambiguous templates entirely.
        for (line, values) in std::mem::take(&mut self.mods) {
            let key = line.to_ascii_lowercase();
            if let Some((pattern, n)) = roll(&key)
                && n != 0.
                // Further numbers must stay literal, e.g. the divisor
                // in "increased Spell Damage per 10 Spirit".
                && (!pattern.contains(|c: char| c.is_ascii_digit())
                    || self.rolls.contains_key(&pattern)
                    || pattern == "#% of life loss from hits is prevented, then that much life is lost over 4 seconds instead"
                    || values.iter().all(|m| m.scaling.is_some()))
            {
                let mut normalized = values.clone();
                // An explicit mapping may distribute a roll between several types.
                // Compare at the cached roll before rejecting non-unit coefficients.
                let known = self.rolls.get(&pattern);
                for (i, m) in normalized.iter_mut().enumerate() {
                    let factor = known
                        .and_then(|row| row.get(i))
                        .map_or(m.value.signum(), |entry| entry.value);
                    if (m.value - factor * n).abs() > 1e-10 || factor == 0. {
                        normalized.clear();
                        break;
                    }
                    m.value = factor;
                }
                self.rolls
                    .entry(pattern)
                    .and_modify(|known| {
                        if *known != normalized {
                            known.clear();
                        }
                    })
                    .or_insert(normalized);
            }
            self.mods
                .entry(key)
                .and_modify(|known| {
                    if *known != values {
                        known.clear();
                    }
                })
                .or_insert(values);
        }
    }

    pub(super) fn modifiers(&self, line: &str) -> Option<(&[EffectMod], f64)> {
        let mut key = line.to_ascii_lowercase().replace(
            "increased ailment threshold",
            "increased elemental ailment threshold",
        );
        // The exported belt implicit uses "Slot" for the entire roll range.
        // A character export pluralizes the resolved roll.
        if key.starts_with("has ") && key.ends_with(" charm slots") {
            key.pop();
        }
        if let Some(values) = self.mods.get(&key) {
            return (!values.is_empty()).then_some((values, 1.));
        }
        let (pattern, number) = roll(&key)?;
        let values = self.rolls.get(&pattern)?;
        (!values.is_empty()).then_some((values, number))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Modifier {
    pub flat: f64,
    pub inc: f64,
    pub more: f64,
}
impl Default for Modifier {
    fn default() -> Self {
        Self {
            flat: 0.,
            inc: 0.,
            more: 1.,
        }
    }
}
impl Modifier {
    pub fn add(&mut self, m: &EffectMod, scale: f64) {
        self.add_value(m, m.value * scale);
    }
    fn add_value(&mut self, m: &EffectMod, value: f64) {
        match m.kind.as_str() {
            "BASE" => self.flat += value,
            "MAX" => self.flat = self.flat.max(value),
            "INC" => self.inc += value,
            "MORE" => self.more *= 1. + value / 100.,
            _ => unreachable!(),
        }
    }
    // CalcDefence multiplies left to right before rounding the combined
    // rating. Combining the factors first can change half-point ties.
    pub(super) fn scale_defence(&self, base: f64) -> f64 {
        base * (1. + self.inc / 100.) * self.more
    }
    pub fn factor(&self) -> f64 {
        (1. + self.inc / 100.) * self.more
    }
    pub fn value(&self, base: f64) -> f64 {
        (base + self.flat) * self.factor()
    }
    pub fn total(&self, base: i32) -> i32 {
        round(self.value(base as f64)).max(0.) as i32
    }
}

#[derive(Default, Clone)]
pub(super) struct Mods(pub(super) HashMap<&'static str, Modifier>);
impl Mods {
    // Blackened Heart uses the granting player's final mana for both actors.
    pub fn unholy_might(&self, mana: i32) -> f64 {
        0.3 * (100. + self.get("UnholyMightPerHundredMana").flat * f64::from(mana / 100))
    }
    pub fn inherent_multiplier(&self, disabled: &str) -> f64 {
        if self.get("NoAttributeBonuses").flat > 0. || self.get(disabled).flat > 0. {
            0.
        } else if self.get("DoubledInherentAttributeBonuses").flat > 0. {
            2.
        } else {
            1.
        }
    }
    pub fn override_or(&self, key: &str, default: f64) -> f64 {
        self.0.get(key).map_or(default, |v| v.flat)
    }
    // CalcPerform gives each actor a single copy even when a passive,
    // an item and a Configuration option all grant the same buff.
    pub(super) fn combat_buffs(&mut self, b: &Build, cast: bool) {
        let multiplier = self.get("BuffEffectOnSelf").factor();
        if b.condition("Onslaught") || self.get("Onslaught").flat > 0. {
            let effect = (10. * (multiplier + self.get("OnslaughtEffect").inc / 100.)).floor();
            self.0.entry("Speed").or_default().inc += 2. * effect;
            self.0.entry("WarcrySpeed").or_default().inc += 2. * effect;
            self.0.entry("MovementSpeed").or_default().inc += effect;
        }
        if b.condition("Adrenaline") || self.get("Adrenaline").flat > 0. {
            self.0.entry("Damage").or_default().inc += (100. * multiplier).floor();
            self.0.entry("Speed").or_default().inc += (25. * multiplier).floor();
            self.0.entry("MovementSpeed").or_default().inc += (25. * multiplier).floor();
            self.add_flat("PhysicalDamageReduction", (10. * multiplier).floor());
        }
        if b.condition("ArcaneSurge") || self.get("ArcaneSurge").flat > 0. {
            let effect = multiplier + self.get("ArcaneSurgeEffect").inc / 100.;
            let regen = if self.get("ArcaneSurgeLifeRegen").flat > 0. {
                "LifeRegen"
            } else {
                "ManaRegen"
            };
            self.0.entry(regen).or_default().more *= 1. + 0.2 * effect;
            if cast {
                self.0.entry("Speed").or_default().inc += 15. * effect;
            }
        }
        let stacks = f64::from(b.skill_counter("multiplierTailwind").min(10));
        if stacks > 0. {
            self.0.entry("Speed").or_default().inc += 2. * stacks;
            self.0.entry("MovementSpeed").or_default().inc += stacks;
            self.0.entry("Evasion").or_default().inc += 10. * stacks;
        }
    }
    pub(super) fn action_speed(&self) -> f64 {
        let mut speed = self.get("ActionSpeed");
        if self.get("UnaffectedBySlows").flat == 0. {
            speed.inc += self.get("ActionSpeedReduction").inc;
        }
        speed.factor().max(0.)
    }

    // Relentless Pursuit discards each negative modifier, even if the
    // combined action speed is above base. Reversed chill is positive.
    pub(super) fn add_action_speed(&mut self, value: f64) {
        let key = if value < 0. {
            "ActionSpeedReduction"
        } else {
            "ActionSpeed"
        };
        self.0.entry(key).or_default().inc += value;
    }

    pub fn dps_multiplier(&self) -> f64 {
        (1. + self.get("GrenadeActivateTwice").flat.min(100.) / 100.) * self.get("DPS").factor()
    }
    pub fn add_flat(&mut self, key: &'static str, value: f64) {
        self.0.entry(key).or_default().flat += value;
    }
    pub fn extend_stats(&mut self, other: &Mods, names: &[&str]) {
        for (key, value) in &other.0 {
            if !names.contains(key) {
                continue;
            }
            let entry = self.0.entry(key).or_default();
            entry.inc += value.inc;
            entry.flat += value.flat;
            entry.more *= value.more;
        }
    }
    pub fn add(&mut self, m: &'static EffectMod, scale: f64) {
        // ModDB:Override returns the first matching value.
        if m.kind == "OVERRIDE" {
            self.0.entry(&m.stat).or_insert_with(|| Modifier {
                flat: m.value * scale,
                ..Modifier::default()
            });
        } else {
            self.add_scaled(m, m.value * scale);
        }
    }
    pub fn add_scaled(&mut self, m: &'static EffectMod, value: f64) {
        if m.stat == "ActionSpeed" && m.kind == "INC" {
            self.add_action_speed(value);
        } else {
            self.0.entry(&m.stat).or_default().add_value(m, value);
        }
    }
    pub fn get(&self, name: &str) -> Modifier {
        self.0.get(name).copied().unwrap_or_default()
    }
    pub fn combined(&self, names: &[&str]) -> Modifier {
        let mut sum = Modifier::default();
        for name in names {
            let m = self.get(name);
            sum.flat += m.flat;
            sum.inc += m.inc;
            sum.more *= m.more;
        }
        sum
    }
}
