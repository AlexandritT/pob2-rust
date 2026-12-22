// Configured enemy debuffs are independent of the chance for the selected
// attack to inflict them. Withered needs an enabled source on an available set.
use super::*;
use crate::document::{attr, children};

impl Build {
    pub fn enemy_shock(&self) -> u32 {
        if !self.condition("EnemyShocked") {
            return 0;
        }
        let minimum = game().ailments.base_shock;
        self.config("conditionShockEffect", "number")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(minimum)
            .max(minimum)
    }
    pub fn enemy_chill(&self) -> u32 {
        if !self.condition("EnemyChilled") {
            return 0;
        }
        self.config("conditionEnemyChilledEffect", "number")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(30)
            .max(30)
    }
    pub fn withered_stacks(&self) -> u32 {
        self.config("multiplierWitheredStackCount", "number")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0)
            .min(10)
    }
}

// CalcPerform applies chill and freeze independently to action speed.
// Freeze uses the chill effect modifier but ignores slowing potency.
pub(super) fn player_ailments(b: &Build, conditions: &[&str], mods: &mut Mods) {
    // Shocked Ground sets the condition, but only the explicit Shock
    // option adds the damage-taken modifier in ConfigOptions.
    if b.condition("Shocked") {
        mods.0.entry("DamageTaken").or_default().inc += 15.;
    }
    if conditions.contains(&"Frozen") {
        let slow = (70. * mods.get("SelfChillEffect").factor()).floor().max(0.);
        mods.add_action_speed(-slow);
    }
    if conditions.contains(&"Chilled") {
        let base = b
            .config("conditionChilledEffect", "number")
            .and_then(|n| n.parse::<f64>().ok())
            .unwrap_or(30.);
        let extra = if conditions.contains(&"ChilledSelf") {
            mods.get("EnemyChillMagnitude").inc / 100.
        } else {
            0.
        };
        let cap = mods
            .0
            .get("ChillMaxOverride")
            .map_or(f64::from(game().ailments.max_chill), |m| m.flat);
        let effect = (base * (mods.get("SelfChillEffect").factor() + extra))
            .floor()
            .max(0.)
            .min(cap);
        let change = if mods.get("SelfChillEffectIsReversed").flat > 0. {
            effect
        } else {
            -effect * mods.get("SlowEffectOnSelf").factor()
        };
        mods.add_action_speed(change);
    }
}

// CalcPerform compares the effective magnitudes after scaling each source.
// A support only strengthens an exposure the same socket group can apply.
fn exposure(b: &Build, mods: &Mods) -> [f64; 3] {
    let rules = &game().skills;
    let mut sources = Vec::new();
    let mut conditional = None::<f64>;
    for key in ["ItemExposure", "MinionExposure", "BannerExposure"] {
        let base = mods.get(key).flat;
        if base > 0. {
            sources.push((base, 0.));
        }
    }
    for group in b.active_groups() {
        let mut gems = children(group, "Gem");
        let Some(gem) = gems.next().filter(|g| attr(g, "enabled") != "false") else {
            continue;
        };
        let id = attr(gem, "skillId");
        let mut source = false;
        let mut bonus = 0_f64;
        for link in gems.filter(|g| attr(g, "enabled") != "false") {
            if let Some((applies, effect)) = rules.exposure_link(attr(link, "skillId"), id) {
                source |= applies;
                bonus = bonus.max(effect);
            }
        }
        if let Some(attack) = rules.attacks.get(id) {
            source |= attack.quality.iter().flatten().any(|m| {
                m.stat == "ElementalExposureChance"
                    && (m.value * f64::from(b.gem_quality(gem))).trunc() > 0.
            });
        }
        if source {
            conditional = Some(conditional.unwrap_or_default().max(bonus));
        }
        let base = if let Some(attack) = rules.attacks.get(id) {
            let quality = b.gem_quality(gem);
            let alternate = rules
                .alternate_quality
                .get(id)
                .filter(|_| b.plan.contains(14429));
            let extra = attack
                .quality
                .iter()
                .flatten()
                .chain(alternate.into_iter().flatten())
                .filter(|m| m.stat == "OilExposure")
                .map(|m| (m.value * f64::from(quality)).trunc())
                .sum::<f64>();
            attack.exposure + extra
        } else {
            rules.spells.get(id).map_or(0., |s| s.exposure)
        };
        if base > 0. {
            sources.push((base, bonus));
        }
    }
    let boss = if b.enemy() == "None" { 1. } else { 0.5 };
    ["Fire", "Cold", "Lightning"].map(|element| {
        let extra =
            mods.get("ExtraExposure").flat + mods.get(&format!("Extra{element}Exposure")).flat;
        let global = mods.get(&format!("{element}ExposureEffect")).inc;
        let config = if b.condition(&format!("Enemy{element}Exposure"))
            && (conditional.is_some() || mods.get(&format!("{element}ExposureChance")).flat > 0.)
        {
            Some((20., conditional.unwrap_or_default()))
        } else {
            None
        };
        sources
            .iter()
            .copied()
            .chain(config)
            .map(|(base, effect)| ((base + extra) * (1. + (global + effect) / 100.) * boss).floor())
            .fold(0., f64::max)
    })
}
// Wasting can come from a different item than its bonuses. Resolve it only
// after collecting the whole loadout. PoB truncates each resistance line
// independently and leaves bonuses granted to the player unscaled.
#[derive(Default)]
pub(super) struct Wasting {
    on_hit: bool,
    magnitude: f64,
    effects: Vec<(&'static str, f64, String, String)>,
}

impl Wasting {
    pub(super) fn parse(&mut self, source: &str, line: &str, lower: &str) -> bool {
        let (stat, value) = match lower {
            "inflict abyssal wasting on hit" => {
                self.on_hit = true;
                ("", 0.)
            }
            "abyssal wasting you inflict also prevents targets from inflicting elemental ailments" => {
                ("ElementalAilmentImmune", 1.)
            }
            "targets affected by abyssal wasting you inflict are blinded" => ("EnemyBlinded", 1.),
            "abyssal wasting you inflict also prevents targets from dealing critical hits" => {
                ("EnemyNeverCrit", 1.)
            }
            _ => {
                let Some((value, tail)) = lower
                    .strip_prefix("abyssal wasting also applies -")
                    .unwrap_or(lower)
                    .split_once("% ")
                else {
                    return false;
                };
                let Ok(value) = value.parse::<u32>() else {
                    return false;
                };
                let value = f64::from(value);
                if lower.starts_with("abyssal wasting also applies -") {
                    (
                        match tail {
                            "to fire resistance" => "WastingFire",
                            "to cold resistance" => "WastingCold",
                            "to lightning resistance" => "WastingLightning",
                            "to chaos resistance" => "WastingChaos",
                            _ => return false,
                        },
                        -value,
                    )
                } else {
                    let key = match tail {
                        "increased magnitude of abyssal wasting you inflict" => {
                            self.magnitude += value;
                            ""
                        }
                        "reduced magnitude of abyssal wasting you inflict" => {
                            self.magnitude -= value;
                            ""
                        }
                        "increased accuracy rating against enemies affected by abyssal wasting" => {
                            "Accuracy"
                        }
                        "increased chance to inflict ailments against enemies affected by abyssal wasting" => {
                            "AilmentChance"
                        }
                        "increased immobilisation buildup against targets affected by abyssal wasting" => {
                            "EnemyImmobilisationBuildup"
                        }
                        "chance to inflict withered with hits against targets affected by abyssal wasting" => {
                            "WastingWither"
                        }
                        "of mana leeched from targets affected by abyssal wasting is instant" => {
                            "InstantManaLeech"
                        }
                        "of life leeched from targets affected by abyssal wasting is instant" => {
                            "InstantLifeLeech"
                        }
                        _ => return false,
                    };
                    (key, value)
                }
            }
        };
        self.effects.push((stat, value, source.into(), line.into()));
        true
    }

    pub(super) fn apply(self, hit: bool, out: &mut Stats, mods: &mut Mods) {
        for (key, value, source, line) in self.effects {
            if !self.on_hit || !hit {
                out.inactive.push((source, line));
                continue;
            }
            match key {
                "" => {}
                "Accuracy" | "AilmentChance" | "EnemyImmobilisationBuildup" => {
                    mods.0.entry(key).or_default().inc += value
                }
                "WastingFire" | "WastingCold" | "WastingLightning" | "WastingChaos" => {
                    mods.add_flat(key, (value * (100. + self.magnitude) / 100.).trunc())
                }
                _ => mods.add_flat(key, value),
            }
            out.applied.push((source, line));
        }
    }
}

pub(super) fn maximum_override(line: &str) -> Option<(&'static str, u32)> {
    match line {
        "targets can be affected by two of your shocks at the same time" => {
            return Some(("ShockStacksMax", 2));
        }
        "targets can be affected by two of your chills at the same time" => {
            return Some(("ChillStacksMax", 2));
        }
        _ => {}
    }
    let (key, value) = if let Some(value) = line
        .strip_prefix("you can apply up to ")
        .and_then(|s| s.strip_suffix(" shocks to each enemy"))
    {
        ("ShockStacksMax", value)
    } else if let Some(value) = line
        .strip_prefix("maximum effect of shock is ")
        .and_then(|s| s.strip_suffix("% increased damage taken"))
        .or_else(|| {
            line.strip_prefix("your shocks can increase damage taken by up to a maximum of ")
                .and_then(|s| s.strip_suffix('%'))
        })
    {
        ("ShockMaxOverride", value)
    } else {
        (
            "ChillMaxOverride",
            line.strip_prefix("your chills can reduce action speed by up to a maximum of ")
                .or_else(|| {
                    line.strip_prefix("your chills can slow targets by up to a maximum of ")
                })?
                .strip_suffix('%')?,
        )
    };
    Some((key, value.parse().ok()?))
}

const ENEMY_REGEN: [(&str, &str, &str); 3] = [
    ("life", "EnemyLifeRegenInPresence", "CursedEnemyLifeRegen"),
    ("mana", "EnemyManaRegenInPresence", "CursedEnemyManaRegen"),
    (
        "energy shield",
        "EnemyESRegenInPresence",
        "CursedEnemyESRegen",
    ),
];

pub(super) fn enemy_recovery(out: &mut Stats, mods: &mut Mods, in_presence: bool) {
    // CalcPerform sets Cursed for every occupied slot, including marks,
    // even though a mark doesn't increase the CurseOnEnemy multiplier.
    let cursed = !out.curses.is_empty() || !out.marks.is_empty();
    if cursed {
        mods.add_flat("EnemyLifeReserved", mods.get("CursedEnemyReservation").flat);
    }
    for (value, (_, nearby, curse)) in out.enemy_regeneration.iter_mut().zip(ENEMY_REGEN) {
        if in_presence {
            *value += mods.get(nearby).flat;
        }
        if cursed {
            *value += mods.get(curse).flat;
        }
    }
}

pub(super) fn presence_modifier(line: &str) -> Option<(&'static str, f64)> {
    let percent = |start: &str, end: &str| {
        line.strip_prefix(start)?
            .strip_suffix(end)?
            .parse::<u32>()
            .ok()
            .map(f64::from)
    };
    if let Some((amount, resist)) = line
        .strip_prefix("enemies in your presence have ")
        .and_then(|s| s.split_once("% to "))
    {
        let key = match resist {
            "fire resistance" => "EnemyFireResistInPresence",
            "cold resistance" => "EnemyColdResistInPresence",
            "lightning resistance" => "EnemyLightningResistInPresence",
            "chaos resistance" => "EnemyChaosResistInPresence",
            "all elemental resistances" => "EnemyElementalResistInPresence",
            _ => return None,
        };
        return Some((key, f64::from(amount.parse::<i32>().ok()?)));
    }
    if let Some((cursed, effect)) = line
        .strip_prefix("targets cursed by you have ")
        .map(|s| (true, s))
        .or_else(|| {
            line.strip_prefix("enemies in your presence have ")
                .map(|s| (false, s))
        })
        && let Some(regen) = effect.strip_suffix(" regeneration rate")
    {
        let (amount, rest) = regen.split_once("% ")?;
        let (direction, resource) = rest.split_once(' ')?;
        let (_, nearby, curse) = ENEMY_REGEN
            .into_iter()
            .find(|&(name, _, _)| name == resource)?;
        let sign = match direction {
            "reduced" => -1.,
            "increased" => 1.,
            _ => return None,
        };
        return Some((
            if cursed { curse } else { nearby },
            sign * f64::from(amount.parse::<u32>().ok()?),
        ));
    }
    match line {
        "your aura buffs do not affect allies" => Some(("SelfAurasCannotAffectAllies", 1.)),
        "enemies in your presence have no elemental resistances" => {
            Some(("ZeroElementalResistInPresence", 1.))
        }
        "enemies in your presence have lightning resistance equal to yours" => {
            Some(("MatchLightningResistInPresence", 1.))
        }
        "enemies in your presence have exposure" => Some(("ExposureInPresence", 20.)),
        "enemies in your presence are blinded" => Some(("BlindInPresence", 1.)),
        "nearby enemies are blinded" => Some(("EnemyBlinded", 1.)),
        "enemies in your presence are intimidated" => Some(("IntimidateInPresence", 1.)),
        _ => {
            let end = "% of damage as extra chaos damage";
            if let Some(amount) = percent("enemies in your presence are slowed by ", "%") {
                Some(("SlowInPresence", amount))
            } else if let Some(amount) = percent("enemies in your presence gain ", end) {
                Some(("EnemyExtraChaosInPresence", amount))
            } else {
                percent(
                    "enemies in your presence have at least ",
                    "% of life reserved",
                )
                .map(|n| ("EnemyReservationInPresence", n))
                .or_else(|| {
                    percent("targets cursed by you have at least ", "% of life reserved")
                        .map(|n| ("CursedEnemyReservation", n))
                })
            }
        }
    }
}

// CalcPerform scales the radius first, then its area, and rounds down only
// after converting back to distance units. An enemy on the edge is inside.
fn scaled_radius(radius: f64, area_factor: f64) -> f64 {
    let area = std::f64::consts::PI * (radius * radius) * area_factor;
    (area / std::f64::consts::PI).sqrt().floor()
}
pub(super) fn surrounded_radius(mods: &Mods) -> f64 {
    // Data.lua, misc.SurroundedRadiusBase (in tenths of a metre).
    scaled_radius(30., mods.get("SurroundedArea").factor())
}
pub(super) fn presence(b: &Build, out: &mut Stats, mods: &mut Mods) -> bool {
    let modifier = mods.get("PresenceRadius");
    let base = game().enemies.presence_radius + modifier.flat;
    let radius = base * modifier.factor() * (1. + mods.get("PresenceRadiusDoubled").flat);
    out.presence_modifier = (radius != base).then_some(radius / base);
    let units = scaled_radius(radius, mods.get("PresenceArea").factor());
    out.presence_radius_metres = units / 10.;
    let inside = b.distance_units().max(0.) <= units;
    if inside {
        mods.add_flat("EnemyActionSlow", mods.get("SlowInPresence").flat);
        if mods.get("BlindInPresence").flat > 0. {
            mods.add_flat("EnemyBlinded", 1.);
        }
        let exposure = mods.get("ExposureInPresence").flat;
        if exposure > 0. {
            let value = mods.0.entry("ItemExposure").or_default();
            value.flat = value.flat.max(exposure);
        }
        mods.add_flat(
            "EnemyLifeReserved",
            mods.get("EnemyReservationInPresence").flat,
        );
        mods.add_flat(
            "EnemyExtraChaos",
            mods.get("EnemyExtraChaosInPresence").flat,
        );
    }
    if b.condition("EnemyIntimidated") || (inside && mods.get("IntimidateInPresence").flat > 0.) {
        mods.add_flat("EnemyIntimidated", 10.);
    }
    inside
}

pub(super) fn calculate(b: &Build, out: &mut Stats, mods: &mut Mods, effects: &Mods) {
    out.exposure = exposure(b, mods);
    if b.condition("EnemyBlinded") || mods.get("EnemyBlinded").flat > 0. {
        // CalcDefence displays maximum effect. CalcPerform caps it at
        // the requested value before rounding the negative multiplier down.
        let linked = b
            .active_groups()
            .filter_map(|g| game().skills.blind_effect(g))
            .sum::<f64>();
        let maximum = 100. + mods.get("EnemyBlindEffect").inc + linked;
        let applied = b
            .blind_override()
            .map_or(maximum, |n| maximum.min(f64::from(n)));
        let crit = mods.get("BlindedEnemyCritChance").inc;
        if crit != 0. {
            mods.0.entry("EnemyCritChance").or_default().inc += crit;
        }
        out.blind_effect = Some(maximum);
        out.blind_penalty = -(-20. * (applied / 100.)).floor();
    }
    // Configuration is a lower bound. A stronger scaled base from the
    // selected skill takes precedence before the magnitude cap.
    let scaled = |configured: u32, base: u32, cap: u32, key: &str| {
        if configured == 0 {
            return 0;
        }
        let mut magnitude = mods.combined(&[key, "AilmentMagnitude"]);
        let skill = effects.get(key);
        magnitude.inc += skill.inc;
        magnitude.more *= skill.more;
        let factor = magnitude.factor();
        configured
            .max((f64::from(base) * factor).floor() as u32)
            .min(cap)
    };
    // Explicit maximums take precedence over increases to the default cap.
    out.maximum_shock = mods
        .0
        .get("ShockMaxOverride")
        .map_or_else(|| mods.get("ShockMax").total(100) as u32, |m| m.flat as u32);
    out.maximum_chill = mods
        .0
        .get("ChillMaxOverride")
        .map_or(game().ailments.max_chill, |m| m.flat as u32);
    out.shock_effect = scaled(
        b.enemy_shock(),
        game().ailments.base_shock,
        out.maximum_shock,
        "EnemyShockMagnitude",
    );
    out.chill_effect = scaled(
        b.enemy_chill(),
        30,
        out.maximum_chill,
        "EnemyChillMagnitude",
    );
    out.maximum_shock_stacks = mods.0.get("ShockStacksMax").map_or(1, |m| m.flat as u32);
    out.maximum_chill_stacks = mods.0.get("ChillStacksMax").map_or(1, |m| m.flat as u32);
    out.shock_stacks = b.shock_stacks().min(out.maximum_shock_stacks);
    out.chill_stacks = b.chill_stacks().min(out.maximum_chill_stacks);
    out.shock_effect = out.shock_effect.saturating_mul(out.shock_stacks);
    // CalcPerform uses ShockStacks (including its cap) for the action
    // speed penalty only when chill can stack. CurrentChill uses ChillStacks.
    let slow_stacks = if out.maximum_chill_stacks > 1 {
        out.shock_stacks
    } else {
        1
    };
    let slow = f64::from(out.chill_effect)
        * f64::from(slow_stacks)
        * if b.enemy() == "None" { 1. } else { 0.5 };
    out.chill_effect = out.chill_effect.saturating_mul(out.chill_stacks);
    let freeze = if b.condition("EnemyFrozen") { 70. } else { 0. };
    mods.add_flat("EnemyActionSlow", slow + freeze);
    let stacks = f64::from(b.withered_stacks());
    if stacks == 0. {
        return;
    }
    let mut player = mods.get("WastingWither").flat > 0.;
    let mut minion = false;
    // CalcSetup composes active skills from all weapon sets. Their enemy
    // debuffs persist even when only the main set reserves spirit.
    let items = b.item_weapon_set();
    for (group, _) in b.enabled_groups() {
        if Build::resolved_set(group, items) > out.weapon_set_count {
            continue;
        }
        let mut gems = children(group, "Gem");
        let Some(first) = gems.next().filter(|g| attr(g, "enabled") != "false") else {
            continue;
        };
        let id = attr(first, "skillId");
        player |= matches!(id, "WitheringPresencePlayer" | "WitherPlayer");
        for g in gems.filter(|g| {
            attr(g, "enabled") != "false" && attr(g, "skillId") == "SupportWitheringTouchPlayer"
        }) {
            if let Some(&idx) = game().gem_index.get(attr(g, "gemId"))
                // Withered is an enemy debuff. A secondary hit such as
                // Chayula's Will also supplies it to the selected attack.
                && (game().supports_hit(&game().gems[idx], Some(id))
                    || game().skills.supports_secondary(attr(g, "skillId"), id))
            {
                if game().skills.minions.summons.contains_key(id) {
                    minion = true;
                } else {
                    player = true;
                }
            }
        }
    }
    let effect = if player {
        (5. * (1. + mods.get("WitherEffect").inc / 100.)).floor()
    } else {
        0.
    };
    out.wither_dot = stacks * effect.max(if minion { 5. } else { 0. });
    if mods.get("WitheredAddsChaosHitDamageTaken").flat > 0. {
        out.wither_hit = stacks * effect;
    }
}

impl attacks::Enemy {
    // DamageTaken is MORE with the Attack flag. It scales mitigated hits
    // independently of Shock, with no change to damaging ailments.
    pub(super) fn parry(&mut self, magnitude: f64) {
        let factor = 1. + magnitude / 100.;
        self.taken *= factor;
        for target in &mut self.targets {
            target.taken *= factor;
        }
    }
    pub(super) fn apply_debuffs(&mut self, out: &Stats, mods: &Mods, minion: bool) {
        self.evasion = round(self.evasion * (1. - out.blind_penalty / 100.));
        let increased_taken = f64::from(out.shock_effect)
            + mods.get("EnemyIntimidated").flat
            + mods.get("EnemyQualityDamageTaken").flat
            + mods.get("EnemyDamageTaken").inc;
        let hit = 1. + increased_taken / 100.;
        let dot = if !minion && mods.get("DealNoDamageOverTime").flat > 0. {
            0.
        } else {
            1. + (increased_taken + out.wither_dot) / 100.
        };
        let physical = mods.get("CursedPhysicalTaken").flat / 100.;
        if dot > 0. {
            self.dot_taken *= dot + physical;
        } else {
            self.dot_taken = 0.;
        }
        let broken = mods.get("BrokenArmourTaken").flat / 100.;
        self.taken *= hit + physical + broken;
        for (i, target) in self.targets.iter_mut().enumerate() {
            let wasting = [
                "WastingFire",
                "WastingCold",
                "WastingLightning",
                "WastingChaos",
            ][i];
            let mut resistance = target.resistance + mods.get(wasting).flat;
            let mut taken = 0.;
            if i == 1 {
                resistance += mods.get("EnemyColdResist").flat;
                taken = mods.get("EnemyColdDamageTaken").inc / 100.;
            }
            target.resistance = resistance.max(-200.);
            target.dot_taken *= if dot > 0. { dot + taken } else { 0. };
            let extra = if broken > 0.
                && (mods.get("ArmourBreakAll").flat > 0.
                    || mods
                        .get(
                            [
                                "ArmourBreakFire",
                                "ArmourBreakCold",
                                "ArmourBreakLightning",
                                "",
                            ][i],
                        )
                        .flat
                        > 0.)
            {
                broken
            } else {
                0.
            };
            target.taken *= taken
                + extra
                + if i == 3 {
                    hit + out.wither_hit / 100.
                } else {
                    hit
                };
        }
    }
}
