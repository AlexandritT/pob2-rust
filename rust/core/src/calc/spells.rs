use super::*;
use attacks::{Enemy, TYPES};
use offence::{Selection, costs, critical};
// A mark or curse can be the selected cast without producing a hit.
// Keep the cost and timing separate from damage, recovery and Full DPS.
#[derive(Deserialize)]
pub(super) struct LinkedAction {
    pub id: String,
    pub effect: String,
    #[serde(default)]
    pub(super) effect_first: bool,
    pub quality: Option<Vec<EffectMod>>,
    pub label: String,
    pub(super) placement: Option<attacks::TotemData>,
}
#[derive(Deserialize)]
pub(super) struct Utility {
    pub(super) roll: offence::CastRules,
    durations: offence::Durations,
    channel_stages: Option<u32>,
    no_cost: bool,
    curse_delay: Option<f64>,
    area: Option<area::Base>,
    detonation: Option<offence::Detonation>,
    movement: Option<offence::Movement>,
    pub(super) first: usize,
    quality: Vec<EffectMod>,
    timing_only: bool,
    weapons: Vec<String>,
    requires_shield: bool,
    fixed_time: bool,
    warcry: bool,
    // Lunar Blessing has the Warcry type but uses regular cast timing.
    pub(super) warcry_type: bool,
    pub pulse: Option<attacks::TotemData>,
    #[serde(default)]
    pub(super) meta_totem: bool,
    pub link: Option<LinkedAction>,
    name: String,
    time: f64,
    pub(super) flags: u64,
    pub(super) levels: Vec<UtilityLevel>,
}
#[derive(Deserialize)]
pub(super) struct UtilityLevel {
    crit: f64,
    cost: offence::BaseCosts,
    #[serde(default)]
    fire: f64,
    cooldown: Option<f64>,
    stored: u32,
    duration: f64,
}
#[derive(Debug, PartialEq)]
pub struct UtilityCast {
    pub channel_time: Option<f64>,
    pub channel_speed: Option<f64>,
    pub name: &'static str,
    pub level: usize,
    pub speed: f64,
    pub cooldown: Option<f64>,
    pub duration: Option<f64>,
    pub costs: Costs,
}
pub(super) fn usable_weapon(weapons: &[String], items: &[Item]) -> bool {
    weapons.is_empty()
        || weapons.iter().any(|k| k == "None")
        || items
            .iter()
            .filter(|i| i.slot.as_ref().is_some_and(|s| s.starts_with("Weapon ")))
            .any(|i| attacks::equipped_weapon(&i.raw).is_some_and(|w| weapons.contains(&w.kind)))
}
impl Utility {
    pub(super) fn usable(&self, items: &[Item]) -> bool {
        if self.requires_shield
            && !items.iter().any(|i| {
                i.slot
                    .as_ref()
                    .is_some_and(|slot| slot.starts_with("Weapon 2"))
                    && game()
                        .skills
                        .offhands
                        .get(item_base(&i.raw))
                        .is_some_and(|kind| kind == "Shield")
            })
        {
            return false;
        }
        usable_weapon(&self.weapons, items)
    }

    pub fn applies(&self, m: &EffectMod) -> bool {
        // Placing the totem is the player's cast. Cast speed granted to
        // spells used by the totem belongs only to the linked action.
        if m.totem
            && m.stat == "Speed"
            && (self.meta_totem || self.link.as_ref().is_some_and(|l| l.placement.is_some()))
        {
            return false;
        }
        if ActionRoll::applies(m) {
            return !m.attack_keyword && self.flags & m.flags == m.flags;
        }
        if self.curse_delay.is_some()
            && matches!(
                m.stat.as_str(),
                "CurseDelay" | "CurseActivation" | "CurseDelayBase"
            )
        {
            return self.flags & m.flags == m.flags;
        }
        if (self.warcry && m.stat == "WarcrySpeed")
            || (self.warcry_type && matches!(m.stat.as_str(), "BuffEffect" | "WarcryEffect"))
        {
            return true;
        }
        if (self.link.as_ref().is_some_and(|l| l.placement.is_some())
            || self.pulse.is_some()
            || self.meta_totem)
            && matches!(
                m.stat.as_str(),
                "TotemLife" | "TotemDuration" | "TotemPlacementSpeed" | "ActiveTotemLimit"
            )
        {
            return true;
        }
        self.flags & m.flags == m.flags
            && matches!(
                m.stat.as_str(),
                "Speed"
                    | "AreaOfEffect"
                    | "AreaOfEffectRadius"
                    | "CooldownRecovery"
                    | "CooldownRecoveryFromTemporalis"
                    | "CooldownChanceNotConsume"
                    | "AdditionalCooldownUses"
                    | "ManaCost"
                    | "Cost"
                    | "CostEfficiency"
                    | "ManaCostEfficiency"
                    | "ESCost"
                    | "WardCost"
                    | "WardCostEfficiency"
                    | "ESCostEfficiency"
                    | "ManaCostAsEnergyShieldCost"
                    | "HybridManaAndLifeCost_Life"
                    | "BaseManaCostAsLifeCost"
                    | "LifeCost"
                    | "LifeCostEfficiency"
                    | "Duration"
                    | "PrimaryDuration"
            )
    }
    pub fn calculate(
        &'static self,
        selection: Selection,
        mut mods: Mods,
        distance: f64,
        b: &Build,
        out: &mut Stats,
    ) -> Option<UtilityCast> {
        let level = selection
            .effective_level(&mods, self.first + self.levels.len() - 1)
            .max(self.first);
        let row = &self.levels[level - self.first];
        let stored = selection.stored_uses(row.stored);
        let multiplier = selection.apply_main(&mut mods, self.flags, distance, stored, out);
        for m in &self.quality {
            mods.add_scaled(m, (m.value * selection.quality).trunc());
        }
        out.non_hit_roll = Enemy::read(b).map(|enemy| {
            self.roll.calculate(
                &enemy,
                &mods,
                mods.override_or("SpellBaseCritChance", row.crit),
            )
        });
        out.area = self
            .area
            .as_ref()
            .and_then(|a| a.calculate(&mods, level, selection.quality, 0.));
        out.detonation_time = self.detonation.as_ref().map(|d| d.time(&mods));
        out.skill_movement = self.movement.as_ref().map(|m| m.retained(&mods));
        out.duration_modifiers = Some(self.durations.modifiers(&mods));
        let placement = self
            .link
            .as_ref()
            .and_then(|l| l.placement.as_ref())
            .map(|t| t.stats(b, &mods, level))
            .or_else(|| {
                game().skills.meta.totems.get(&selection.id).map(|t| {
                    t.stats(
                        b,
                        &mods,
                        level,
                        selection.creature_level(&mods),
                        Some(selection.quality),
                    )
                })
            });
        if let Some(mut totem) = placement {
            totem.placement = Some(Placement {
                gem_level: level,
                name: self.name.clone(),
                speed: mods.combined(&["Speed", "TotemCastSpeed"]).factor() / self.time,
                costs: row.cost.resolve(&mods, multiplier, totem.placement_rate),
            });
            out.totem = Some(totem);
            return None;
        }
        // Primary duration also covers item skills, totems and warcries
        // with distinct timing rules. Keep that value on UtilityCast.
        let times = offence::durations(&self.durations, &mods, level, selection.quality);
        out.skill_durations[1..].copy_from_slice(&times[1..]);
        if let Some(base) = self.curse_delay {
            let base = base + mods.get("CurseDelayBase").flat;
            let delay =
                base / mods.get("CurseActivation").factor() * mods.get("CurseDelay").factor();
            out.curse = Some(CurseCast {
                effect: mods.get("CurseEffect").factor(),
                base_delay: base,
                delay: (delay * offence::TICK_RATE).ceil() / offence::TICK_RATE,
            });
        }
        if game().is_energy_trigger(&selection.id) {
            out.omitted.push((
                self.name.clone(),
                "Select a socketed spell to see energy gain and trigger rate.".into(),
            ));
        } else if selection.id == "LeylinesPlayer" {
            if !b.condition("OnLeyline") {
                out.omitted.push((
                    self.name.clone(),
                    "Enable On a Leyline to include Runic Ward drain. PoB omits the damage bonus."
                        .into(),
                ));
            }
        } else if selection.id == "ChargeRegulationPlayer" {
            out.omitted.push((self.name.clone(), "PoB has no matching stat for the Power Charge critical chance bonus. Frenzy and Endurance buffs use the configured charges.".into()));
        } else if self.timing_only
            && !self.warcry
            && !(selection.id == "AttritionPlayer" && out.attrition.is_some())
            && !(selection.id == "ScavengedPlatingPlayer" && out.scavenged_plating.is_some())
            && !(selection.id == "TrinityPlayer" && out.trinity.is_some())
            && !(selection.id == "BerserkPlayer" && mods.get("BerserkLifeLossPerRage").flat > 0.)
            && !matches!(
                selection.id.as_str(),
                "SoulOfferingPlayer" | "PainOfferingPlayer"
            )
        {
            let message = match selection.id.as_str() {
                meta::MIRAGE | "MirageDeadeyeSpawnPlayer" => {
                    "Select the socketed attack to inspect its damage. Mirage activity over time is unknown."
                }
                "CombatFrenzyPlayer" => {
                    "The cooldown limits charge gain. Set the current Frenzy charges in Configuration."
                }
                "PlagueBearerPlayer" => {
                    "Calcs shows storage capacity. Stored damage and release DPS are unavailable."
                }
                "SorceryWardPlayer" => {
                    "Calcs includes hit absorption when the barrier is active. Replenishment between hits is unavailable."
                }
                "TimeOfNeedPlayer" => {
                    "The repeat interval is available. Periodic healing and ailment removal are unavailable."
                }
                "GhostDancePlayer" => {
                    "The repeat interval is available. Energy shield gained from consuming Ghost Shrouds is unavailable."
                }
                "SacrificePlayer" => {
                    "Minion revival speed is included. Consuming minions as corpses is unavailable."
                }
                "AlchemistsBoonPlayer" => {
                    "Advanced quality uses flask conditions. Flask recovery shared with allies is unavailable."
                }
                id if game().has_remnant(id) => {
                    "Calcs shows remnant effects. Collection frequency is unknown."
                }
                _ => "Only cast timing, duration and resource costs are available.",
            };
            out.omitted.push((self.name.clone(), message.into()));
        }
        let cooldown = offence::cooldown(row.cooldown, stored, &mods);
        if let Some(pulse) = &self.pulse {
            out.totem = Some(pulse.stats(b, &mods, level));
            out.omitted.push((
                self.name.clone(),
                "Damage from triggered hazards is unavailable".into(),
            ));
        }
        if self.warcry_type {
            out.warcry_effect = Some(warcry_effect(b, &mods, row.duration, cooldown));
        }
        let speed = if self.fixed_time && self.time > 0. {
            self.time.recip()
        } else if self.warcry {
            warcry_rate(&self.name, &mods, cooldown, out)
        } else {
            if selection.id == "WolfLunarBlessingPlayer" {
                out.omitted
                    .push((self.name.clone(), "Rage and wolf buffs".into()));
            }
            cast_rate(self.time, &mods, cooldown, 1., selection.totem.is_none())
        };

        let speed = selection
            .socket
            .as_ref()
            .and_then(|socket| socket.calculate(b, out, &mods, cooldown))
            .unwrap_or(speed);
        let uses = if let Some(link) = &selection.totem {
            let totem = link.stats(b, &mods, out);
            let rate = totem.placement_rate;
            out.totem = Some(totem);
            rate
        } else if speed > 0. {
            speed
        } else {
            cooldown.map_or(0., f64::recip)
        };
        let cost = if self.no_cost || selection.socket.as_ref().is_some_and(meta::Socket::no_cost) {
            Costs::default()
        } else {
            row.cost.resolve(&mods, multiplier, uses)
        };
        // PoB measures each stage before limiting uses by cooldown and server ticks.
        let channel_speed = self
            .channel_stages
            .map(|_| uncapped_rate(self.time, &mods, true));
        Some(UtilityCast {
            channel_speed,
            channel_time: self
                .channel_stages
                .zip(channel_speed)
                .map(|(cap, rate)| f64::from(selection.stages.min(cap)) / rate),
            name: &self.name,
            level,
            speed,
            duration: (row.duration > 0.).then(|| duration(row.duration, &mods)),
            cooldown,
            costs: cost,
        })
    }
}

#[derive(Deserialize)]
pub(super) struct InfernalData {
    power_per: f64,
    cap: f64,
    quality: f64,
}

#[derive(Debug, PartialEq)]
pub struct Empowerment {
    pub power: f64,
    pub count: f64,
    pub uptime: f64,
    pub duration: f64,
    pub cooldown: f64,
    pub cast_time: f64,
    pub fire_gain: f64,
}

fn warcry_selection(b: &Build, id: &str) -> Option<Selection> {
    b.socket_groups().enumerate().find_map(|(i, group)| {
        let active = game().skills.source_gem(group)?;
        if crate::document::attr(active, "skillId") != id {
            return None;
        }
        Selection::read_effect(b, i, None).filter(|s| s.id == id)
    })
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct WarcryTiming {
    pub cooldown: f64,
    pub cast_time: f64,
    pub duration: f64,
}

pub type SeismicTiming = WarcryTiming;

pub(super) struct AuxiliaryCry {
    selection: Selection,
    mods: Mods,
}
impl AuxiliaryCry {
    pub fn read(b: &Build, id: &str) -> Option<Self> {
        Some(Self {
            selection: warcry_selection(b, id)?,
            mods: Mods::default(),
        })
    }
    pub fn modifier(&mut self, m: &'static EffectMod, scale: f64) -> bool {
        if m.flags == 0
            && m.scaling.is_none()
            && matches!(
                m.stat.as_str(),
                "WarcrySpeed"
                    | "CooldownRecovery"
                    | "CooldownRecoveryFromTemporalis"
                    | "AdditionalCooldownUses"
                    | "Duration"
                    | "PrimaryDuration"
            )
        {
            self.mods.add(m, scale);
            return true;
        }
        false
    }
    pub fn timing(mut self, b: &Build, action_speed: f64) -> Option<WarcryTiming> {
        // CalcOffence evaluates each cry in its own skill configuration,
        // using the unrounded duration even when the attack is selected.
        let skills = &game().skills;
        let selection = &self.selection;
        let mods = &mut self.mods;
        let (cooldown, stored, base) = if let Some(skill) = skills.utility.get(&selection.id) {
            selection.apply(mods, skill.flags, b.distance_units());
            let level = selection
                .effective_level(mods, skill.first + skill.levels.len() - 1)
                .max(skill.first);
            let row = &skill.levels[level - skill.first];
            (row.cooldown, row.stored, row.duration)
        } else {
            let skill = skills.spells.get(&selection.id)?;
            selection.apply(mods, skill.flags, b.distance_units());
            let level = selection.effective_level(mods, skill.levels.len());
            let row = &skill.levels[level - 1];
            (row.cooldown, row.stored, skill.warcry_duration)
        };
        Some(WarcryTiming {
            cooldown: offence::cooldown(cooldown, stored, mods).unwrap_or_default(),
            cast_time: warcry_time(mods, action_speed),
            duration: mods
                .combined(&["Duration", "PrimaryDuration", "DamagingAilmentDuration"])
                .value(base + mods.get("DurationMs").flat / 1000.)
                .max(0.),
        })
    }
}

pub(super) struct InfernalCry {
    skill: &'static Utility,
    selection: Selection,
    mods: Mods,
}
impl InfernalCry {
    pub fn read(b: &Build) -> Option<Self> {
        let selection = warcry_selection(b, "InfernalCryPlayer")?;
        Some(Self {
            skill: &game().skills.utility[&selection.id],
            selection,
            mods: Mods::default(),
        })
    }
    pub fn modifier(&mut self, m: &'static EffectMod, scale: f64) -> bool {
        if m.scaling.is_none() && (self.skill.applies(m) || m.stat == "ExtraEmpoweredAttacks") {
            self.mods.add(m, scale);
            return true;
        }
        false
    }
    pub fn extra(&mut self, percent: u32, count: u32) {
        self.mods.add_flat(
            "ExtraEmpoweredAttacks",
            f64::from(percent) * f64::from(count) / 100.,
        );
    }
    pub fn calculate(mut self, b: &Build, speed: f64, out: &mut Stats) -> Empowerment {
        let data = &game().skills.infernal;
        let mods = &mut self.mods;
        self.selection.report_omissions(out);
        self.selection
            .apply(mods, self.skill.flags, b.distance_units());
        let level = self
            .selection
            .effective_level(mods, self.skill.levels.len());
        let row = &self.skill.levels[level - 1];
        let power = out.warcry_buff_power;
        let base = (power.min(data.cap) / data.power_per).floor();
        let count = if base > 0. {
            mods.get("ExtraEmpoweredAttacks").value(base)
        } else {
            0.
        };
        let cast_time = warcry_time(mods, out.defence.action_speed);
        let cooldown =
            offence::cooldown(row.cooldown, row.stored, mods).expect("Infernal Cry cooldown");
        // The empowered attack breakdown reports the unrounded duration.
        let duration = mods
            .combined(&["Duration", "PrimaryDuration", "DamagingAilmentDuration"])
            .value(row.duration + mods.get("DurationMs").flat / 1000.)
            .max(0.);
        let uptime = if speed > 0. {
            (count / speed / (cooldown + cast_time) * f64::from(row.stored.max(1)) * 100.).min(100.)
        } else {
            0.
        };
        let fire_gain = (row.fire + (data.quality * self.selection.quality).trunc())
            * if b.warcry_max_hit() {
                1.
            } else {
                uptime / 100.
            };
        Empowerment {
            power,
            count,
            uptime,
            cast_time,
            cooldown,
            duration,
            fire_gain,
        }
    }
}

fn duration(base: f64, mods: &Mods) -> f64 {
    let duration = mods
        .combined(&["Duration", "PrimaryDuration"])
        .value(base + mods.get("DurationMs").flat / 1000.);
    (duration * offence::TICK_RATE).ceil() / offence::TICK_RATE
}
pub(super) fn warcry_power(b: &Build, mods: &Mods) -> (f64, f64) {
    let power = mods.get("WarcryPower");
    let base = b.enemy_power() + power.flat;
    // ModDB returns the first override, in insertion order. The config
    // override precedes both legacy flags. Only buffs use the increase
    // and the ordinary minimum from "have a minimum of ... Power".
    let forced = b
        .warcry_power()
        .filter(|&n| n > 0)
        .map(f64::from)
        .or_else(|| (base < 10. && mods.get("CryWolfMinimumPower").flat > 0.).then_some(10.))
        .or_else(|| (mods.get("WarcryInfinitePower").flat > 0.).then_some(999999.));
    if let Some(n) = forced {
        return (n, n);
    }
    (
        base,
        (base * (1. + power.inc / 100.)).max(mods.get("MinimumWarcryPower").flat),
    )
}
fn warcry_time(mods: &Mods, action_speed: f64) -> f64 {
    // CalcSetup supplies a shared 0.8 s base, even for Ferocious Roar.
    (mods.get("WarcrySpeed").factor() * action_speed / 0.8)
        .min(offence::TICK_RATE)
        .recip()
}
fn warcry_effect(b: &Build, mods: &Mods, base_duration: f64, cooldown: Option<f64>) -> f64 {
    // WarcryEffectMod uses the raw duration divided by the tick-rounded
    // cooldown. DurationUptime instead uses the displayed, rounded duration.
    let uptime = if b.warcry_max_hit() {
        1.
    } else {
        let raw = mods
            .combined(&["Duration", "PrimaryDuration", "DamagingAilmentDuration"])
            .value(base_duration + mods.get("DurationMs").flat / 1000.);
        cooldown.map_or(1., |cd| (raw / cd).min(1.))
    };
    mods.combined(&["WarcryEffect", "BuffEffect"]).factor() * uptime
}
fn warcry_rate(name: &str, mods: &Mods, cooldown: Option<f64>, out: &mut Stats) -> f64 {
    let time = warcry_time(mods, mods.action_speed());
    let speed = time.recip();
    out.warcry_time = Some(time);
    out.omitted.push((
        name.into(),
        "Some warcry buffs and empowered attack effects are unavailable.".into(),
    ));
    speed.min(cooldown.map_or(f64::INFINITY, f64::recip))
}

#[derive(Debug, PartialEq)]
pub struct CurseCast {
    pub effect: f64,
    pub base_delay: f64,
    pub delay: f64,
}

#[derive(Debug, PartialEq)]
pub struct Seals {
    pub maximum: f64,
    pub cooldown: f64,
    pub time_to_full: f64,
    pub hit_interval: Option<f64>,
    pub burst_damage: Option<f64>,
    pub dps_multiplier: f64,
}

impl Seals {
    fn apply(b: &Build, spell: &Spell, mods: &mut Mods) -> Option<Self> {
        let maximum = mods.get("SealCount").flat;
        let frequency = mods.get("SealGainFrequency");
        // Tul’s Avalanche grants a seal count without a timed refill.
        // Only timed seals can change area, DPS or cast intervals.
        if maximum <= 0.
            || spell.time <= 0.
            || (frequency.flat <= 0.
                && (mods.get("AreaSeal").flat > 0. || mods.get("DamageSeal").flat > 0.))
        {
            return None;
        }
        let cooldown = spell.time * frequency.flat / frequency.factor() / 100.;
        let time_to_full = maximum * cooldown;
        let rate = mods.get("Speed").factor() / spell.time;
        let damage = mods.get("DamageSeal").flat > 0.;
        let area = mods.get("AreaSeal").flat > 0.;
        let waiting = b.wait_for_max_seals();
        let penalty = mods.get("SealRepeatPenalty").factor();
        let mut hit_interval = None;
        // CalcOffence compares the fill time with 1.1 times cast rate.
        // The pinned version also uses that interval directly for mana use.
        if area || (damage && spell.hit_interval == 0.) {
            if waiting {
                hit_interval = Some(time_to_full.max(rate * 1.1));
            }
            if damage {
                let more = if waiting {
                    maximum * penalty
                } else {
                    round(10000. * penalty / cooldown / (rate * 1.1)) / 10000.
                };
                // ModList:MoreInternal rounds each local group to two places.
                let dps = mods.0.entry("DPS").or_default();
                dps.more = round(dps.more * (1. + more) * 100.) / 100.;
            }
            if area {
                let bonus = (penalty - 1.) * 100.;
                let increased = if waiting {
                    maximum * bonus
                } else {
                    round(bonus / cooldown / rate * 100.) / 100.
                };
                mods.0.entry("AreaOfEffect").or_default().inc += increased;
            }
        }
        Some(Self {
            maximum,
            cooldown,
            time_to_full,
            hit_interval,
            burst_damage: None,
            dps_multiplier: mods.get("DPS").factor(),
        })
    }
}

fn uncapped_rate(time: f64, mods: &Mods, self_cast: bool) -> f64 {
    if time == 0. {
        return 0.;
    }
    round(mods.get("Speed").factor().max(0.) * 100.) / 100. / time
        * if self_cast { mods.action_speed() } else { 1. }
}
impl Spell {
    pub(super) fn breaks_armour(&self) -> bool {
        self.ailment_mods
            .iter()
            .any(|m| m.stat == "CanArmourBreak" && m.value > 0.)
    }
    pub(super) fn direct_source(&self) -> bool {
        !self.triggered && self.totem.is_none()
    }
    pub(super) fn can_trigger_on_cast(&self) -> bool {
        self.totem.is_none()
    }
    pub(super) fn independent_hits(&self) -> bool {
        self.hit_interval > 0.
            && matches!(
                self.support_trigger,
                Some(triggers::SupportTrigger::Unconfigured)
            )
    }
}
fn cast_rate(time: f64, mods: &Mods, cooldown: Option<f64>, repeats: f64, self_cast: bool) -> f64 {
    uncapped_rate(time, mods, self_cast)
        .min(offence::TICK_RATE * repeats)
        .min(cooldown.map_or(f64::INFINITY, |cd| repeats / cd))
}

#[derive(Deserialize)]
pub(super) struct Spell {
    pub(super) sibling: Option<String>,
    #[serde(default)]
    pub(super) weapons: Vec<String>,
    durations: offence::Durations,
    trajectory: Option<projectile::Base>,
    area: Option<area::Base>,
    detonation: Option<offence::Detonation>,
    movement: Option<offence::Movement>,
    #[serde(default)]
    elemental: bool,
    #[serde(default)]
    fire_spell: bool,
    #[serde(default)]
    cascade: bool,
    warcry_eligible: bool,
    warcry: bool,
    warcry_duration: f64,
    storm_duration: f64,
    pub(super) totem: Option<attacks::TotemData>,
    part: usize,
    label: String,
    #[serde(default)]
    alternates: Vec<Spell>,
    pub dot: Option<decay::DotSource>,
    channel: bool,
    pub(super) max_stages: u32,
    min_channel: f64,
    stage_damage: f64,
    projectiles: u32,
    can_cull: bool,
    show_average: bool,
    #[serde(default)]
    physical_to_fire: f64,
    #[serde(default)]
    fixed_time: bool,
    double_damage_chance: Option<f64>,
    crystal_life: Option<Vec<f64>>,
    pub(super) quality: Option<Vec<EffectMod>>,
    triggered: bool,
    pub(super) non_weapon: bool,
    can_hit: bool,
    chaos_corpse: bool,
    pub(super) support_trigger: Option<triggers::SupportTrigger>,
    mana_fraction: f64,
    damage_per_enemy_power: Option<f64>,
    lightning_infusion: Option<[f64; 2]>,
    stone_limit: Option<u32>,
    ignite_mana_fraction: f64,
    energy_factor: f64,
    ailment_only: bool,
    ailment_mods: Vec<EffectMod>,
    pub(super) name: String,
    element: String,
    time: f64,
    hit_interval: f64,
    pub(super) exposure: f64,
    flags: u64,
    levels: Vec<Level>,
    secondary: bool,
}
#[derive(Deserialize)]
struct Level {
    thorns_buff: Option<[f64; 2]>,
    armour_step: Option<f64>,
    corrupted_blood: Option<f64>,
    periodic: Option<damage::Periodic>,
    buildup: Vec<EffectMod>,
    multiplier: f64,
    corpse_fraction: f64,
    damage: damage::Ranges,
    crit: f64,
    mana: i32,
    mana_per_minute: i32,
    ward: i32,
    life_percent: i32,
    cooldown: Option<f64>,
    stored: u32,
}

#[derive(Debug, PartialEq)]
pub struct SpellHit {
    pub repeats: f64,
    pub corrupted_blood: Option<f64>,
    /// Non-weapon attacks share the single hit calculation, with attack flags.
    pub non_weapon_attack: bool,
    pub trigger: Option<Trigger>,
    pub overlaps: Option<f64>,
    pub channel_time: Option<f64>,
    pub corpse_life: Option<f64>,
    pub summary: DamageSummary,
    pub recovery: [Recovery; 3],
    pub decay: Option<Decay>,
    pub dot: Option<SpellDot>,
    pub level: usize,
    pub ailments: Ailments,
    pub damage: [[f64; 2]; 5],
    pub breakdown: HitBreakdown,
    pub cooldown: Option<f64>,
    pub name: String,
    pub element: &'static str,
    pub min: f64,
    pub max: f64,
    pub mana_cost: i32,
    pub costs: Costs,
    pub crit_chance: f64,
    pub crit_multiplier: f64,
    pub speed: f64,
    pub hits_per_second: f64,
    pub average_hit: f64,
    pub hit_chance: f64,
    pub average_damage: f64,
    pub dps: f64,
}

impl Spell {
    pub(super) fn linked_stat(&self, part: usize) -> Option<usize> {
        self.alternates
            .iter()
            .find(|s| s.part + 1 == part)
            .map(|s| s.part)
    }
}

pub(super) struct Cast {
    spell: &'static Spell,
    level: &'static Level,
    pub(super) enemy: Enemy,
    pub selected: Selection,
    pub(super) index: usize,
}

impl Game {
    pub fn skill_parts(&self, id: &str) -> impl Iterator<Item = (usize, &str)> {
        self.attack_parts(id)
            .chain(
                self.skills
                    .spells
                    .get(id)
                    .and_then(|s| {
                        s.sibling.as_ref().map(|key| {
                            [
                                (1, s.label.as_str()),
                                (2, self.skills.spells[key].label.as_str()),
                            ]
                        })
                    })
                    .into_iter()
                    .flatten(),
            )
            .chain(
                self.skills
                    .utility
                    .get(id)
                    .and_then(|skill| skill.link.as_ref())
                    .into_iter()
                    .flat_map(|link| {
                        if link.effect_first {
                            [(1, link.label.as_str()), (2, "Buff")]
                        } else {
                            [
                                (
                                    1,
                                    if link.placement.is_some() {
                                        "Placement"
                                    } else {
                                        "Buff"
                                    },
                                ),
                                (2, link.label.as_str()),
                            ]
                        }
                        .into_iter()
                        .chain(
                            self.skills
                                .spells
                                .get(&link.effect)
                                .into_iter()
                                .flat_map(|spell| {
                                    spell
                                        .alternates
                                        .iter()
                                        .map(|s| (s.part + 1, s.label.as_str()))
                                }),
                        )
                    }),
            )
            .chain(
                self.skills
                    .spells
                    .get(id)
                    .into_iter()
                    .filter(|s| !s.alternates.is_empty())
                    .flat_map(|s| std::iter::once(s).chain(&s.alternates))
                    .map(|s| (s.part, s.label.as_str())),
            )
    }
    pub fn stage_limit(&self, id: &str) -> Option<u32> {
        self.stage_limit_at_quality(id, 0)
    }
    pub fn stage_limit_at_quality(&self, id: &str, quality: i32) -> Option<u32> {
        self.skills
            .spells
            .get(id)
            .map(|s| s.max_stages)
            .or_else(|| {
                self.skills
                    .attacks
                    .get(id)
                    .map(|a| a.stage_limit(f64::from(quality)))
            })
            .or_else(|| self.skills.utility.get(id)?.channel_stages)
            .filter(|&limit| limit > 0)
    }
}
// CalcPerform merges equal debuff names before counting them. Poison is
// one debuff regardless of the number of stacks on the target.
fn effigy_multiplier(b: &Build) -> f64 {
    use crate::document::attr;
    let skills = &game().skills;
    let mut effects = vec![];
    for group in b.active_groups() {
        let Some(g) = group.get_child("Gem") else {
            continue;
        };
        let id = attr(g, "skillId");
        if attr(g, "enabled") == "false" || attr(g, "enableGlobal1") == "false" {
            continue;
        }
        if let Some(name) = skills.chaos_debuffs.get(id)
            && !effects.contains(&name)
        {
            effects.push(name);
        }
    }
    let count = effects.len() + usize::from(b.condition("EnemyPoisoned"));
    1. + skills.chaos_dps * count as f64 / 100.
}
impl Cast {
    pub fn directly_used(&self) -> bool {
        self.spell.direct_source()
            && self.selected.socket.is_none()
            && self.selected.totem.is_none()
    }
    pub fn is_warcry(&self) -> bool {
        self.spell.warcry
    }
    pub(super) fn flags(&self) -> u64 {
        if let Some(dot) = self
            .spell
            .dot
            .as_ref()
            .filter(|d| d.part == self.selected.part)
        {
            // Essence Drain retains projectile stats on its DoT part,
            // while Soulrend has a separate non-projectile debuff.
            (if dot.scales_with_spell {
                game().skills.spell_dot_flags
            } else {
                game().skills.dot_flag
            }) | if dot.projectile {
                game().skills.projectile_flag
            } else {
                0
            }
        } else {
            self.spell.flags
        }
    }
    pub(super) fn can_hit(&self) -> bool {
        self.spell.can_hit
            && !self
                .spell
                .dot
                .as_ref()
                .is_some_and(|dot| dot.part == self.selected.part)
    }
    pub(super) fn hit_recently(&self) -> bool {
        self.can_hit() && !self.spell.ailment_only && !self.is_totem()
    }
    pub(super) fn trigger_energy_factor(&self) -> f64 {
        self.spell.energy_factor
    }
    pub(super) fn trigger_source(&self, ailments: bool, chained: bool) -> bool {
        (chained || self.selected.socket.is_none() && !self.spell.triggered)
            && if self.spell.ailment_only {
                ailments
            } else {
                self.spell.can_hit
            }
            && !self.is_totem()
    }
    pub(super) fn projectile_spell(&self) -> bool {
        !self.is_attack() && !self.spell.warcry && self.flags() & game().skills.projectile_flag != 0
    }
    pub(super) fn uses_thorns(&self) -> bool {
        self.flags() & game().skills.thorns_flag != 0
    }
    pub(super) fn is_secondary(&self) -> bool {
        self.spell.secondary
    }
    pub(super) fn is_attack(&self) -> bool {
        self.spell.non_weapon
    }
    pub fn is_fire_spell(&self) -> bool {
        self.spell.fire_spell
    }
    pub fn is_totem(&self) -> bool {
        self.spell.totem.is_some() || self.selected.totem.is_some()
    }
    pub fn channel(&self) -> bool {
        self.spell.channel
    }
    pub fn resource_modifier(&self, line: &str) -> Option<(&'static str, f64)> {
        if self.is_attack() || self.spell.warcry {
            return None;
        }
        let text = line.to_ascii_lowercase();
        let roll = |s: &str| s.parse::<u32>().ok().map(f64::from);
        if let Some(v) = text.strip_suffix("% of spell mana cost converted to life cost") {
            return Some(("HybridManaAndLifeCost_Life", roll(v)?));
        }
        if let Some(v) = text.strip_suffix("% increased spell damage per 10 spirit") {
            return Some(("SpellDamagePerTenSpirit", roll(v)?));
        }
        if self.channel() {
            return None;
        }
        let text = text.strip_prefix("non-channelling ")?;
        if let Some(v) = text
            .strip_prefix("spells cost an additional ")
            .and_then(|s| s.strip_suffix("% of your maximum life"))
        {
            return Some(("SpellCostFromLife", roll(v)?));
        }
        let text = text.strip_suffix(" per 100 maximum life")?;
        if let Some(v) = text
            .strip_prefix("skills have ")
            .and_then(|s| s.strip_suffix("% increased spell critical hit chance"))
        {
            return Some(("SpellCritPerHundredLife", roll(v)?));
        }
        let v = text
            .strip_prefix("spells have ")?
            .strip_suffix("% increased magnitude of ailments")?;
        Some(("SpellAilmentPerHundredLife", roll(v)?))
    }
    pub fn selected(b: &Build, selected: Selection) -> Option<Self> {
        let primary = game().skills.spells.get(selected.id.as_str())?;
        let spell = if selected.part == primary.part
            || primary
                .dot
                .as_ref()
                .is_some_and(|d| d.part == selected.part)
        {
            primary
        } else {
            primary
                .alternates
                .iter()
                .find(|s| s.part == selected.part)?
        };
        // The reported gem level is inherited from the linked active gem.
        // A one-row support action uses that row at every inherited level.
        let level = if spell.support_trigger.is_some() && spell.levels.len() == 1 {
            &spell.levels[0]
        } else {
            spell.levels.get(selected.level.checked_sub(1)?)?
        };
        let index = TYPES
            .iter()
            .position(|s| s.eq_ignore_ascii_case(&spell.element))?;
        let enemy = Enemy::read(b)?;
        Some(Self {
            spell,
            level,
            index,
            enemy,
            selected,
        })
    }

    pub fn has_decay(&self) -> bool {
        self.spell.dot.as_ref().is_some_and(|source| source.decay)
    }
    pub fn ailment_effects(&self, mods: &Mods, effects: &mut Mods) {
        let lv = self.selected.effective_level(mods, self.spell.levels.len());
        self.selected.apply_ailments(
            effects,
            &self.spell.levels[lv - 1].buildup,
            &self.spell.ailment_mods,
        );
    }
    pub fn periodic(&self) -> Option<&damage::Periodic> {
        self.level.periodic.as_ref()
    }
    pub fn applies(&self, m: &EffectMod) -> bool {
        if self.spell.storm_duration > 0.
            && matches!(
                m.stat.as_str(),
                "Duration" | "PrimaryDuration" | "CooldownChanceNotConsume"
            )
        {
            return true;
        }
        if self.spell.warcry
            && matches!(
                m.stat.as_str(),
                "WarcrySpeed" | "Duration" | "PrimaryDuration" | "BuffEffect" | "WarcryEffect"
            )
        {
            return true;
        }
        if self.is_totem()
            && matches!(
                m.stat.as_str(),
                "TotemLife"
                    | "TotemDuration"
                    | "TotemPlacementSpeed"
                    | "ActiveTotemLimit"
                    | "TotemActionSpeed"
                    | "DamageLifeLeechToPlayer"
            )
        {
            return true;
        }
        if m.flags & self.flags() != m.flags {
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
            return self.spell.trajectory.is_some();
        }
        if m.stat == "ProjectileSpeed" {
            return self.flags() & game().skills.projectile_flag != 0 && m.kind != "BASE";
        }
        if self.spell.dot.is_some() {
            match m.stat.as_str() {
                "Duration" | "PrimaryDuration" | "DecayInflicted" => return true,
                "DotMultiplier"
                | "ChaosDotMultiplier"
                | "ColdDotMultiplier"
                | "PhysicalDotMultiplier" => {
                    return m.kind == "BASE";
                }
                _ => (),
            }
        }
        if m.stat == "IceCrystalLife" {
            return self.spell.crystal_life.is_some() && m.kind != "BASE";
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
            "DamageWithLifeCost" => m.kind != "BASE",
            "CullPercent" => m.kind == "INC",
            "ElementalPenetration"
            | "FirePenetration"
            | "ColdPenetration"
            | "LightningPenetration"
            | "ChaosPenetration"
            | "IgnoreNonNegativeEleRes"
            | "HitsInvertEleResChance" => m.kind == "BASE",
            "CooldownRecoveryFromTemporalis" => self.level.cooldown.is_some(),
            "CooldownChanceNotConsume" | "CooldownRecovery" | "AdditionalCooldownUses" => {
                self.level.cooldown.is_some() || self.selected.support_cooldown().is_some()
            }
            "CritChance" | "CritMultiplier" => true,
            _ => false,
        }
    }

    pub fn calculate(
        mut self,
        b: &Build,
        mut mods: Mods,
        stats: &mut Stats,
        periodic_mods: Mods,
    ) -> SpellHit {
        if let Some((gem, maximum)) = self.selected.item_grant {
            self.selected.level = gem.granted_level(b, stats, maximum.min(self.spell.levels.len()));
        }
        if let Some(limit) = self.spell.stone_limit {
            stats.stone_limit = Some(limit);
            stats.omitted.push((
                self.spell.name.clone(),
                "PoB provides a summoning limit and duration but no minion damage for this skill."
                    .into(),
            ));
        }
        let item_rule = match self.selected.id.as_str() {
            "UniqueBreachLightningBoltPlayer" => Some(triggers::Rule::Resonance),
            "UniqueDuskVigilTriggeredBlazingClusterPlayer" => Some(triggers::Rule::SpellCast),
            "UniqueEarthboundTriggeredSparkPlayer" => Some(triggers::Rule::ShockedKill),
            _ => None,
        };
        if self.spell.triggered
            && item_rule.is_none()
            && self.spell.storm_duration == 0.
            && self.spell.support_trigger.is_none()
        {
            triggers::unconfigured(stats, &self.spell.name);
        }
        let level = self
            .selected
            .effective_level(&mods, self.spell.levels.len());
        let data = &self.spell.levels[level - 1];
        let stored = self.selected.stored_uses(data.stored);
        self.selected
            .apply_ailments(&mut mods, &data.buildup, &self.spell.ailment_mods);
        if let Some(step) = data.armour_step {
            let bonus = (f64::from(stats.armour) / step).floor().min(200.);
            mods.0.entry("Damage").or_default().more *= 1. + bonus / 100.;
        }
        if self.selected.id == "TriggeredElementalDischargePlayer" {
            mods.add_flat("DealNoPhysical", 1.);
            mods.add_flat("DealNoChaos", 1.);
            for (condition, stat) in [
                ("IgniteConsumed", "DealNoFire"),
                ("FreezeConsumed", "DealNoCold"),
                ("ShockConsumed", "DealNoLightning"),
            ] {
                if !b.condition(condition) {
                    mods.add_flat(stat, 1.);
                }
            }
        }
        if let Some(chance) = self.spell.double_damage_chance {
            mods.add_flat("DoubleDamageChance", chance);
        }
        if self.uses_thorns() {
            if let Some(buff) = &stats.scavenged_plating {
                mods.add_flat("PhysicalMin", buff.thorns[0]);
                mods.add_flat("PhysicalMax", buff.thorns[1]);
            }
            let percent = mods.get("LightningThornsFromMana").flat;
            if percent > 0. {
                let lightning = (percent * (f64::from(stats.mana) * 0.01)).ceil();
                mods.add_flat("LightningMin", lightning);
                mods.add_flat("LightningMax", lightning);
            }
            // Nature's Exchange is a global effect. Only the strongest
            // enabled instance contributes, even across different groups.
            let skills = &game().skills;
            let cold = b
                .socket_groups()
                .enumerate()
                .filter_map(|(i, group)| {
                    let effect = skills
                        .support_actions(group)
                        .into_iter()
                        .filter_map(GroupAction::grant)
                        .find(|id| *id == "TriggeredMorrigansInsightPlayer")?;
                    let source = Selection::read_effect(b, i, Some(effect))?;
                    let levels = &skills.spells[effect].levels;
                    levels[source.effective_level(&mods, levels.len()) - 1].thorns_buff
                })
                .max_by(|a, b| a[1].total_cmp(&b[1]));
            if let Some([lo, hi]) = cold {
                mods.add_flat("ColdMin", lo);
                mods.add_flat("ColdMax", hi);
            }
        }
        if self.spell.ignite_mana_fraction > 0. {
            // Burning Inscription overrides only Ignite's source. It cannot
            // turn maximum mana into a hit, leech or other ailments.
            mods.add_flat("NeverCrit", 1.);
            mods.add_flat("EnemyIgniteChance", 100.);
            mods.add_flat(
                "IgniteFireHitDamage",
                (f64::from(stats.mana) * self.spell.ignite_mana_fraction).ceil(),
            );
        }
        if self.spell.ailment_only {
            mods.add_flat("AilmentOnly", 1.);
        }
        if self.spell.can_cull {
            mods.add_flat("CanCull", 1.);
        }
        let global = self.spell.dot.as_ref().map(|_| mods.clone());
        let cost_mult =
            self.selected
                .apply_main(&mut mods, self.flags(), self.enemy.distance, stored, stats);
        if b.condition("EnemyBurning") || b.condition("EnemyIgnited") {
            let more = mods.get("DamageAgainstBurning").more;
            mods.0.entry("Damage").or_default().more *= more;
        }
        if let Some(rate) = self.spell.damage_per_enemy_power {
            mods.0.entry("Damage").or_default().more *= 1. + b.enemy_power() * rate / 100.;
        }
        if let Some([damage, chains]) = self.spell.lightning_infusion
            && b.condition("ArcLightningInfused")
            && mods.get("CannotConsumeInfusion").flat == 0.
        {
            mods.0.entry("Damage").or_default().more *= 1. + damage / 100.;
            mods.add_flat("ChainCountMax", chains);
        }
        offence::ruthless(b, &mut mods);
        stats.duration_modifiers = Some(self.spell.durations.modifiers(&mods));
        stats.ice_crystal_life = self
            .spell
            .crystal_life
            .as_ref()
            .map(|values| values[level - 1] * mods.get("IceCrystalLife").factor());
        stats.skill_durations =
            offence::durations(&self.spell.durations, &mods, level, self.selected.quality);
        stats.detonation_time = self.spell.detonation.as_ref().map(|d| d.time(&mods));
        stats.skill_movement = self.spell.movement.as_ref().map(|m| m.retained(&mods));
        if let Some(path) = &self.spell.trajectory
            && (!path.projectile || self.flags() & game().skills.projectile_flag != 0)
        {
            path.calculate(b, stats, &mut mods, level, self.selected.quality);
        }
        if self.projectile_spell()
            && let Some(chains) = &stats.chains
        {
            let per = mods.get("ProjectileDamagePerChainRemaining").flat;
            if per != 0. {
                mods.0.entry("Damage").or_default().more *=
                    1. + (chains.remaining + 0.0001).floor() * per / 100.;
            }
        }
        stats.projectile_speed = damage::apply_projectile_mods(&mut mods, self.flags());
        // Only the resolved maximum resources are available here. Add the
        // life cost before supports and flat cost adjustments.
        let cost = mods.get("SpellCostFromLife").flat;
        if cost > 0. {
            mods.add_flat(
                "BaseLifeCost",
                (f64::from(stats.life) * cost / 100.).floor(),
            );
        }
        for (source, key, count) in [
            ("SpellDamagePerTenSpirit", "Damage", stats.spirit / 10),
            ("SpellCritPerHundredLife", "CritChance", stats.life / 100),
            (
                "SpellAilmentPerHundredLife",
                "AilmentMagnitude",
                stats.life / 100,
            ),
        ] {
            let value = mods.get(source).flat;
            if value != 0. {
                mods.0.entry(key).or_default().inc += value * f64::from(count);
            }
        }
        let spell = !self.spell.warcry && !self.is_attack();
        if spell && !self.channel() {
            mods.add_flat("DamageGainAsLightning", mods.get("ArchmageLightning").flat);
            mods.add_flat("ManaCostBase", mods.get("ArchmageMana").flat);
        }
        rage::apply_hit(b, stats.rage, &mut mods, self.is_attack(), spell);
        offence::conditional_damage(b, stats, &mut mods, false, spell, self.spell.elemental);
        let cooldown = offence::cooldown(data.cooldown, stored, &mods);
        // Cooldowns constrain complete repeat sequences. Only the first
        // cast pays the resource cost, while every repeat deals damage.
        let repeats = offence::repeats(&mods, self.spell.cascade);
        let mode = b.config("repeatMode", "string").unwrap_or("AVERAGE");
        if repeats > 1. && mode != "NONE" {
            let weight = if mode == "AVERAGE" {
                (repeats - 1.) / repeats
            } else {
                1.
            };
            let bonus = mods.get("RepeatAreaOfEffect").inc * weight;
            mods.0.entry("AreaOfEffect").or_default().inc += bonus;
            if mode == "FINAL" {
                mods.0.entry("DPS").or_default().more *= 1. - 1. / repeats;
            }
        }
        stats.seals = Seals::apply(b, self.spell, &mut mods);
        let seal_interval = stats.seals.as_ref().and_then(|seals| seals.hit_interval);
        stats.area = self.spell.area.as_ref().and_then(|a| {
            a.apply_conditions(&mut mods, b, stats);
            a.calculate(&mods, level, self.selected.quality, 0.)
        });
        let mut speed = if self.spell.fixed_time && self.spell.time > 0. {
            self.spell.time.recip()
        } else if self.spell.warcry {
            if self.spell.warcry_duration > 0. {
                let duration = mods
                    .combined(&["Duration", "PrimaryDuration"])
                    .value(self.spell.warcry_duration);
                stats.warcry_duration =
                    Some((duration * offence::TICK_RATE).ceil() / offence::TICK_RATE);
            }
            stats.warcry_effect = Some(warcry_effect(
                b,
                &mods,
                self.spell.warcry_duration,
                cooldown,
            ));
            warcry_rate(&self.spell.name, &mods, cooldown, stats)
        } else {
            cast_rate(
                self.spell.time,
                &mods,
                cooldown,
                repeats,
                !self.spell.triggered && !self.is_totem() && self.selected.socket.is_none(),
            )
        };
        if let Some(socket) = &self.selected.socket {
            if let Some(rate) = socket.calculate(b, stats, &mods, cooldown) {
                speed = rate;
            }
            socket.damage(&mut mods);
        }
        let trigger = if self.spell.storm_duration > 0. {
            triggers::calculate(b, stats, triggers::Rule::Storm, cooldown, stored, &mods)
        } else {
            None
        };
        if self.spell.storm_duration > 0. && trigger.is_none() {
            stats.omitted.push((
                self.spell.name.clone(),
                "No eligible elemental spell to trigger the storm".into(),
            ));
            // The granting passive supplies a cooldown-limited rate when
            // CalcTriggers falls back to a self-cast with no source.
            if mods.get("TriggerOnCrit").flat > 0. {
                speed = cooldown.map_or(0., f64::recip);
            }
        }
        let overlaps = trigger.map(|t| {
            speed = t.rate;
            let count = speed * duration(self.spell.storm_duration, &mods);
            mods.0.entry("DPS").or_default().more *= count;
            count
        });
        let trigger = if let Some(rule) = item_rule {
            let trigger = triggers::calculate(b, stats, rule, cooldown, stored, &mods);
            if let Some(t) = trigger {
                speed = t.rate;
            } else {
                stats.omitted.push((
                    self.spell.name.clone(),
                    "No eligible trigger source, showing self-cast rate".into(),
                ));
            }
            trigger
        } else if let Some(rule) = &self.spell.support_trigger {
            let t = rule.calculate(
                b,
                stats,
                cooldown,
                stored,
                &mods,
                self.selected.trigger_source,
            );
            if let Some(t) = t {
                speed = t.rate;
            }
            t
        } else {
            trigger
        };
        let totem = self
            .spell
            .totem
            .as_ref()
            .map(|t| t.stats(b, &mods, level))
            .or_else(|| {
                self.selected
                    .totem
                    .as_ref()
                    .map(|t| t.stats(b, &mods, stats))
            });
        let uses = if let Some(totem) = totem {
            let rate = totem.placement_rate;
            mods.add_flat("TotemAttack", 1.);
            mods.add_flat("TotemsSummoned", totem.ailment_sources);
            speed *= mods.get("TotemActionSpeed").factor() * mods.get("TotemCastSpeed").factor();
            stats.totem = Some(totem);
            rate
        } else if speed == 0. {
            cooldown.map_or(0., f64::recip)
        } else {
            speed
        };
        // Spells bypass evasion. Block reduces successful hits, independently
        // of the critical roll. Ailments applied without a hit bypass block.
        let hit_chance = if self.spell.ailment_only {
            100.
        } else {
            self.enemy.after_block(100., self.is_attack(), &mods)
        };
        let roll = critical(
            &mods,
            mods.override_or("SpellBaseCritChance", data.crit),
            100.,
            self.selected.never_crit(),
        );
        let (crit_chance, crit_multiplier) = (roll.chance, roll.multiplier);
        let costs = if self
            .selected
            .socket
            .as_ref()
            .is_some_and(meta::Socket::no_cost)
        {
            Costs::default()
        } else {
            costs(
                &mods,
                data.mana,
                data.mana_per_minute,
                data.ward,
                data.life_percent,
                cost_mult,
                (if mods.get("DamageSeal").flat > 0. {
                    seal_interval.unwrap_or(uses)
                } else {
                    uses
                }) / repeats,
            )
        };
        if spell
            && f64::from(costs.life) + costs.life_per_second >= 1.
            && let Some(bonus) = mods.0.remove("DamageWithLifeCost")
        {
            let damage = mods.0.entry("Damage").or_default();
            damage.inc += bonus.inc;
            damage.more *= bonus.more;
        }
        let (decay, dot) = if let Some((source, global)) = self.spell.dot.as_ref().zip(global) {
            let (decay, dot) = source.calculate(b, &self, level, &global, &mods, stats);
            (source.decay.then_some(decay), dot)
        } else {
            (None, None)
        };
        if spell && costs.mana > 0 {
            mods.add_flat("DamageGainAsLightning", mods.get("ManaTempest").flat);
            mods.add_flat("CanCull", mods.get("ManaTempestCull").flat);
        }
        if let Some(effect) = &dot {
            recovery::non_hit(stats, &mods, self.is_totem());
            return SpellHit {
                repeats,
                corrupted_blood: None,
                non_weapon_attack: self.is_attack(),
                trigger,
                overlaps,
                channel_time: None,
                corpse_life: None,
                recovery: Default::default(),
                summary: DamageSummary::new(
                    0.,
                    0.,
                    (self.spell.warcry_eligible && b.warcry_max_hit())
                        || self.spell.show_average && cooldown.is_none(),
                    effect.dps,
                )
                // CalcOffence applies culling to CombinedDPS even when
                // the selected stat set reports only damage over time.
                .with_cull(b, &mods, crit_chance, speed * hit_chance / 100.),
                level,
                decay,
                dot,
                name: if self.spell.part > 1 {
                    format!("{} · {}", self.spell.name, self.spell.label)
                } else {
                    self.spell.name.clone()
                },
                element: TYPES[self.index],
                breakdown: HitBreakdown::new(roll, &mods),
                damage: [[0.; 2]; 5],
                cooldown,
                min: 0.,
                max: 0.,
                mana_cost: costs.mana,
                costs,
                speed,
                crit_chance,
                crit_multiplier,
                hits_per_second: 0.,
                average_hit: 0.,
                hit_chance,
                average_damage: 0.,
                dps: 0.,
                ailments: Ailments::base(self.enemy.threshold, &mods, crit_chance),
            };
        }
        damage::from_life_cost(&mut mods, costs.life);
        if self.spell.mana_fraction > 0. {
            stats.uses_current_mana = true;
            let current = f64::from(stats.mana) * (f64::from(b.current_mana_percent()) / 100.);
            let damage = (current * self.spell.mana_fraction).ceil();
            mods.add_flat("FireMin", damage);
            mods.add_flat("FireMax", damage);
        }
        let mut base = damage::KEYS.map(|pair| pair.map(|key| mods.get(key).flat));
        for (range, skill) in base.iter_mut().zip(data.damage) {
            for (v, n) in range.iter_mut().zip(skill) {
                *v = (*v + n) * data.multiplier;
            }
        }
        let corpse_life = (data.corpse_fraction > 0.).then(|| {
            b.corpse_life()
                .map(f64::from)
                .unwrap_or_else(|| game().monster_life[b.enemy_level() - 1])
        });
        if let Some(life) = corpse_life {
            let element = if self.spell.support_trigger.is_some() {
                self.index
            } else if self.spell.chaos_corpse {
                mods.add_flat("PoisonChance", 100.);
                4
            } else {
                0
            };
            for v in &mut base[element] {
                *v += life
                    * (data.corpse_fraction + mods.get("CorpsePermille").flat / 1000.)
                    * data.multiplier;
            }
        }
        if !self.spell.can_hit || self.selected.inactive_grant {
            base = [[0.; 2]; 5];
        }
        let stages = f64::from(self.selected.stages.min(self.spell.max_stages));
        let per_stage = mods.get("DamagingAilmentPerStage").flat;
        if per_stage != 0. {
            mods.0.entry("DamagingAilmentMagnitude").or_default().more *=
                1. + stages * per_stage / 100.;
        }
        // Bonestorm builds a volley per cast. Flameblast scales the release's damage.
        let volleys = if self.spell.projectiles > 0 {
            (stages / f64::from(self.spell.projectiles)).ceil()
        } else {
            stages
        };
        let channel_time = (stages > 0.).then(|| (volleys / speed).max(self.spell.min_channel));
        damage::finish_skill_multipliers(&mut mods, stages * self.spell.stage_damage);
        let damage::Hit {
            breakdown,
            raw,
            damage,
            critical: crit_damage,
            average: average_hit,
        } = damage::hit(
            base,
            [0., self.spell.physical_to_fire, 0., 0., 0.],
            &mods,
            &self.enemy,
            roll,
            1.,
        );
        let average_hit = if self.spell.ailment_only {
            0.
        } else {
            average_hit
        };
        let average_damage = average_hit * hit_chance / 100.;
        if let Some(seals) = &mut stats.seals
            && mods.get("DamageSeal").flat > 0.
        {
            seals.burst_damage = Some(
                average_damage
                    * (1. + (seals.maximum - 1.) * mods.get("SealRepeatPenalty").factor()),
            );
        }
        let [min, max] = damage[self.index];
        let hits_per_second = if self.selected.inactive_grant {
            0.
        } else if let Some(triggers::SupportTrigger::Toads(interval)) = self.spell.support_trigger {
            speed / interval
        } else if let Some(t) = seal_interval {
            t.recip()
        } else if let Some(time) = channel_time
            && self.spell.projectiles > 0
        {
            stages / time
        } else if self.spell.hit_interval > 0. {
            self.spell.hit_interval.recip()
        } else {
            speed
        };
        // Bonestorm's stages multiply damage per volley. HitSpeed in
        // CalcOffence counts releases, even for a volley of several bones.
        let hit_time = if matches!(
            self.spell.support_trigger,
            Some(triggers::SupportTrigger::Toads(_))
        ) {
            Some(hits_per_second.recip())
        } else if let Some(interval) = seal_interval {
            Some(interval)
        } else if self.spell.projectiles > 0 && channel_time.is_some() {
            channel_time
        } else {
            (self.spell.hit_interval > 0.).then_some(self.spell.hit_interval)
        };
        stats.hit_timing = hit_time.map(|interval| [interval, interval.recip()]);
        let landed_rate = hits_per_second * hit_chance / 100.;
        let total_hit = average_damage
            * mods.get("DPS").factor()
            * hits_per_second
            * if self.selected.id == "DarkEffigyProjectilePlayer" {
                effigy_multiplier(b)
            } else {
                1.
            };
        let ailments = if !self.spell.can_hit && !self.spell.ailment_only {
            Ailments::base(self.enemy.threshold, &mods, crit_chance)
        } else {
            ailments::Source {
                prevent_elemental: self.selected.prevent_ailments(),
                raw,
                crit_chance,
                crit_multiplier,
                hit_chance,
                rate: hits_per_second,
                cooldown,
            }
            .calculate(&self.enemy, &mods, &damage, &crit_damage, false, false)
        };
        SpellHit {
            repeats,
            corrupted_blood: data.corrupted_blood,
            non_weapon_attack: self.is_attack(),
            trigger,
            overlaps,
            channel_time,
            corpse_life,
            recovery: recovery::calculate(
                b,
                &mods,
                recovery::Source {
                    normal: &damage,
                    critical: &crit_damage,
                    crit: crit_chance,
                    rate: landed_rate,
                    local: None,
                },
                None,
                false,
            ),
            summary: DamageSummary::new(
                total_hit,
                average_damage,
                (self.spell.warcry_eligible && b.warcry_max_hit())
                    || self.spell.show_average
                        && (cooldown.is_none() || self.spell.time == 0.)
                        && self.spell.hit_interval == 0.,
                ailments.dps(None),
            )
            .with_periodic(
                data.periodic.as_ref(),
                periodic_mods,
                &self.enemy,
                &self.selected,
                stats.skill_durations[0],
            )
            .with_cull(b, &mods, crit_chance, landed_rate),
            decay,
            dot,
            level: if self.spell.support_trigger.is_some() {
                self.selected.effective_level(&mods, 40)
            } else {
                level
            },
            ailments,
            name: if self.spell.part > 1 {
                format!("{} · {}", self.spell.name, self.spell.label)
            } else {
                self.spell.name.clone()
            },
            element: TYPES[self.index],
            breakdown,
            damage,
            cooldown,
            min,
            max,
            mana_cost: costs.mana,
            costs,
            speed,
            crit_chance,
            crit_multiplier,
            hits_per_second,
            average_hit,
            hit_chance,
            average_damage,
            dps: total_hit,
        }
    }
}
