// Meta gems share their action list. Energy triggers share one pool
// across enabled spells. Totems instead lend their stats to each socket.
use super::*;
use crate::document::{attr, children};
use xmltree::Element;

pub(super) const MIRAGE: &str = "MetaMirageDeadeyePlayer";
#[derive(Deserialize)]
pub(super) struct Mirage {
    eligible: Vec<String>,
    pub(super) grants: Vec<u32>,
    pub(super) damage: f64,
}
#[derive(Deserialize)]
pub(super) struct Rules {
    pub(super) mirage: Mirage,
    freeze_duration: f64,
    penalty: f64,
    penalty_duration: f64,
    pub(super) totems: HashMap<String, TotemRule>,
    pub(super) triggers: HashMap<String, TriggerData>,
    supports: HashMap<String, (String, f64)>,
}

#[derive(Deserialize)]
struct Invocation {
    base: f64,
    quality: f64,
    cooldown: f64,
}

#[derive(Deserialize)]
pub(super) struct TriggerData {
    grants: Vec<u32>,
    capacity: Option<Invocation>,
    invocation_skill: bool,
    ignite: f64,
    freeze: f64,
    pub(super) name: String,
    more: f64,
    inc: Vec<f64>,
    event: Event,
    gain: f64,
    quality: f64,
    energy_quality: f64,
    levels: Vec<f64>,
    spells: HashMap<String, f64>,
    no_cost: bool,
}
#[derive(Deserialize, Clone, Copy)]
enum Event {
    Ailments,
    Critical,
    Melee,
    Dodge,
    Charm,
    Block,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnergyTrigger {
    pub maximum: f64,
    pub per_second: f64,
    pub rate: f64,
    pub cap: Option<f64>,
}

#[derive(Clone)]
pub(super) struct Socket {
    rule: &'static TriggerData,
    costs: Vec<f64>,
    level: usize,
    quality: f64,
    increase: f64,
    refund: f64,
    capacity_increase: f64,
}

#[derive(Deserialize)]
pub(super) struct TotemRule {
    eligible: Vec<String>,
    grants: Vec<u32>,
    limits: Vec<f64>,
    fixed: bool,
    damage: f64,
    cooldown: f64,
    duration_quality: f64,
    speed: f64,
    data: attacks::TotemData,
}
impl TotemRule {
    pub(super) fn stats(
        &self,
        b: &Build,
        mods: &Mods,
        level: usize,
        creature_level: usize,
        quality: Option<f64>,
    ) -> Totem {
        let mut data = self.data;
        data.limit = self.limits[level.clamp(1, self.limits.len()) - 1];
        if let Some(q) = quality {
            data.duration += (q * self.duration_quality * 1000.).trunc() / 1000.;
        } else {
            // The linked action inherits the parent's creature level and
            // limit. Totem duration is only present on the placement action.
            data.duration = 0.;
            data.cast = None;
        }
        data.resolve(b, mods, creature_level, self.fixed)
    }
}

pub(super) struct TotemSocket {
    rule: &'static TotemRule,
    group: usize,
}
impl TotemSocket {
    pub(super) fn grants(&self) -> &[u32] {
        &self.rule.grants
    }
    pub(super) fn stats(&self, b: &Build, mods: &Mods, out: &Stats) -> Totem {
        let group = b.socket_groups().nth(self.group).unwrap();
        let parent = game().skills.source_gem(group).unwrap();
        // The hidden support keeps the parent's global bonuses, but
        // does not inherit its corruption or other support gem levels.
        let level = reservation::uncorrupted_level(parent, out).clamp(1, 40) as usize;
        self.rule.stats(b, mods, level, level, None)
    }
    pub(super) fn apply(&self, mods: &mut Mods) {
        mods.0.entry("Speed").or_default().more *= 1. + self.rule.speed / 100.;
        mods.0.entry("Damage").or_default().more *= 1. + self.rule.damage / 100.;
        mods.0.entry("CooldownRecovery").or_default().inc += self.rule.cooldown;
    }
}

// Keep the selected action and its supports. A sibling socketed
// skill must never be evaluated as a support.
pub(super) fn read_proxy<'a>(
    group: &'a Element,
    index: usize,
    gems: &mut Vec<&'a Element>,
) -> Option<Option<TotemSocket>> {
    let parent = *gems.first()?;
    let id = attr(parent, "skillId");
    let rule = game().skills.meta.totems.get(id);
    if id != MIRAGE && rule.is_none() {
        return Some(None);
    }
    if attr(parent, "enabled") == "false" {
        return None;
    }
    let number = attr(group, "mainActiveSkill").parse::<usize>().unwrap_or(1);
    let selected = actions(group).into_iter().find(|a| a.number == number);
    let sibling = selected
        .as_ref()
        .is_some_and(|a| a.part.is_some_and(|part| part > 1));
    let target = match selected {
        Some(a) if a.enabled => a.source,
        Some(_) => return None,
        None => parent,
    };
    gems.retain(|g| {
        !std::ptr::eq(*g, parent)
            && !game().meta_accepts(attr(parent, "skillId"), attr(g, "skillId"))
    });
    gems.insert(0, target);
    Some(
        rule.filter(|_| !sibling && !std::ptr::eq(parent, target))
            .map(|rule| TotemSocket { rule, group: index }),
    )
}
impl Game {
    pub fn is_meta(&self, id: &str) -> bool {
        id == MIRAGE || self.is_energy_trigger(id) || self.skills.meta.totems.contains_key(id)
    }
    pub fn meta_accepts(&self, parent: &str, skill: &str) -> bool {
        if parent == MIRAGE {
            return self
                .skills
                .meta
                .mirage
                .eligible
                .binary_search_by(|s| s.as_str().cmp(skill))
                .is_ok();
        }
        self.skills.meta.totems.get(parent).is_some_and(|t| {
            t.eligible
                .binary_search_by(|s| s.as_str().cmp(skill))
                .is_ok()
        }) || self
            .skills
            .meta
            .triggers
            .get(parent)
            .is_some_and(|t| t.spells.contains_key(skill))
    }
    pub fn is_energy_support(&self, id: &str) -> bool {
        self.skills.meta.supports.contains_key(id)
    }
    pub fn is_energy_trigger(&self, id: &str) -> bool {
        self.skills.meta.triggers.contains_key(id)
    }
}

pub(crate) struct Action<'a> {
    pub number: usize,
    pub part: Option<usize>,
    pub source: &'a Element,
    pub effect: Option<&'static str>,
    pub enabled: bool,
}
// The parent, socketed spells and granted actions share one sequence in
// the saved build. Only actual spells contribute to the energy threshold.
pub(crate) fn actions(group: &Element) -> Vec<Action<'_>> {
    let skills = &game().skills;
    let Some(parent) = skills.source_gem(group) else {
        return vec![];
    };
    let id = attr(parent, "skillId");
    if !game().is_meta(id) {
        return vec![];
    }
    let spell = |g: &Element| game().meta_accepts(id, attr(g, "skillId"));
    let mut actions = vec![];
    let mut number = 0;
    for g in children(group, "Gem") {
        if std::ptr::eq(g, parent) {
            number += 1;
            if id == MIRAGE {
                for part in [1, 2] {
                    actions.push(Action {
                        number,
                        source: g,
                        part: Some(part),
                        effect: None,
                        enabled: attr(g, "enabled") != "false",
                    });
                    if part == 1 {
                        number += 1;
                    }
                }
            } else if skills.meta.totems.contains_key(id) || skills.utility.contains_key(id) {
                actions.push(Action {
                    number,
                    source: g,
                    part: None,
                    effect: None,
                    enabled: attr(g, "enabled") != "false",
                });
            }
            continue;
        }
        let source = if spell(g) {
            g
        } else if let Some((source, effects)) = children(group, "Gem")
            .filter(|s| spell(s) && attr(s, "enabled") != "false")
            .find_map(|s| {
                skills
                    .granted_actions(g, attr(s, "skillId"))
                    .map(|effects| (s, effects))
            })
        {
            for effect in effects {
                number += 1;
                actions.push(Action {
                    number,
                    part: None,
                    source,
                    effect: Some(effect),
                    enabled: true,
                });
            }
            continue;
        } else {
            continue;
        };
        // Two native effects are numbered separately from their parent
        // gem. The first inherits the totem support. A triggered sibling
        // such as Ice Fragments still deals its own independent hit.
        let key = attr(source, "skillId");
        if (id == MIRAGE || skills.meta.totems.contains_key(id))
            && skills.action_binding(key, 1).is_some()
        {
            for (part, _) in game().skill_parts(key) {
                if let Some((_, skill, stat)) = skills.action_binding(key, part)
                    && crate::document::stat_set(source, skill) == Some(stat)
                {
                    number += 1;
                    actions.push(Action {
                        number,
                        source,
                        part: Some(part),
                        effect: None,
                        enabled: attr(source, "enabled") != "false",
                    });
                }
            }
            continue;
        }
        number += 1;
        actions.push(Action {
            number,
            part: None,
            source,
            effect: None,
            enabled: attr(source, "enabled") != "false",
        });
    }
    actions
}

impl Rules {
    // Measure 32 freezes after the same 32-freeze warmup as CalcTriggers.
    // Jump directly to the next freeze or penalty expiry, even for tiny hits.
    fn freezes(&self, rate: f64, buildup: f64, duration: f64) -> f64 {
        if rate <= 0. || buildup <= 0. {
            return 0.;
        }
        let mut expiries = std::collections::VecDeque::new();
        let mut hit = 0.;
        let mut start = 0.;
        for freeze in 0..64 {
            if freeze == 32 {
                start = hit;
            }
            expiries.push_back(hit / rate + self.penalty_duration);
            hit += (duration * self.freeze_duration * rate - 1e-9)
                .ceil()
                .max(1.);
            let mut total = 0.;
            loop {
                while expiries
                    .front()
                    .is_some_and(|expiry| expiry * rate <= hit + 1e-9)
                {
                    expiries.pop_front();
                }
                let per_hit = buildup / (1. + self.penalty * expiries.len() as f64);
                let needed = ((100. - total) / per_hit - 1e-9).ceil();
                let available = expiries
                    .front()
                    .map_or(f64::INFINITY, |expiry| (expiry * rate - hit - 1e-9).ceil());
                if needed <= available {
                    hit += needed - 1.;
                    break;
                }
                total += available * per_hit;
                hit += available;
            }
        }
        32. * rate / (hit - start)
    }
}

impl TriggerData {
    fn elemental_gain(
        &self,
        source: &Stats,
        power: f64,
        threshold: f64,
        limit: f64,
    ) -> Option<(f64, f64)> {
        let (ailments, rate, chance, other) = if let Some(a) = &source.attack {
            (
                &a.main.ailments,
                a.hits_per_second,
                a.main.hit_chance,
                a.off.as_ref(),
            )
        } else {
            let spell = source.spell.as_ref()?;
            (
                &spell.ailments,
                spell.hits_per_second,
                spell.hit_chance,
                None,
            )
        };
        let average = |value: f64, get: fn(&HandHit) -> f64| {
            other.map_or(value, |hand| (value + get(hand)) / 2.)
        };
        let hits = rate * ailments.hit_multiplier * average(chance, |h| h.hit_chance) / 100.;
        let shocks = hits * average(ailments.shock.per_hit, |h| h.ailments.shock.per_hit) / 100.;
        let ignites = hits * average(ailments.ignite.per_hit, |h| h.ailments.ignite.per_hit) / 100.;
        let freezes = game().skills.meta.freezes(
            hits,
            average(ailments.buildup[0], |h| h.ailments.buildup[0]),
            average(ailments.freeze_duration_mod, |h| {
                h.ailments.freeze_duration_mod
            }),
        );
        let events = shocks + ignites + freezes;
        if events <= 0. {
            return None;
        }
        let ignite = average(ailments.burning.unmitigated, |h| {
            h.ailments.burning.unmitigated
        });
        let total = shocks * (self.gain / 100. * power).min(limit)
            + ignites
                * (self.ignite / 100. * power * ignite / threshold)
                    .min(power)
                    .min(limit)
            + freezes * (self.freeze / 100. * power).min(limit);
        Some((total / events, events))
    }

    fn hit_gain(
        &self,
        source: &Stats,
        power: f64,
        threshold: f64,
        base: f64,
    ) -> Option<(f64, f64)> {
        let crit = matches!(self.event, Event::Critical);
        // CalcTriggers consumes the per-type rolls already calculated by
        // CalcOffence, including luck and the source skill's crit multiplier.
        let damage = |hit: &HitBreakdown| -> f64 {
            let values = if crit {
                &hit.critical_average
            } else {
                &hit.combined_average
            };
            values.iter().sum()
        };
        let (damage, rate) = if let Some(a) = &source.attack {
            let hand = |h: &HandHit| {
                (
                    damage(&h.breakdown),
                    if crit { h.crit_chance } else { h.hit_chance },
                )
            };
            let (mut amount, mut chance) = hand(&a.main);
            if let Some(second) = &a.off {
                let (other, p) = hand(second);
                amount = if amount > 0. && other > 0. {
                    (amount + other) / 2.
                } else {
                    amount + other
                };
                chance = (chance + p) / 2.;
            }
            (
                amount,
                a.hits_per_second * a.main.ailments.hit_multiplier * chance / 100.,
            )
        } else if let Some(s) = &source.spell {
            (
                damage(&s.breakdown),
                s.hits_per_second
                    * s.ailments.hit_multiplier
                    * (if crit { s.crit_chance } else { s.hit_chance })
                    / 100.,
            )
        } else {
            return None;
        };
        let gain = (base / 100. * power * damage / threshold).min(power);
        Some((gain, rate))
    }
}

impl Socket {
    pub(super) fn uses_dodge_roll(&self) -> bool {
        matches!(self.rule.event, Event::Dodge)
    }

    // PoB numbers active skills separately from support gems. Rebuild
    // the selected spell's links without treating sibling spells as supports.
    pub(super) fn read(b: &Build, index: usize, gems: &mut Vec<&Element>) -> Option<Option<Self>> {
        let rules = &game().skills.meta;
        let group = b.socket_groups().nth(index)?;
        let parent = *gems.first()?;
        let rule = rules.triggers.get(attr(parent, "skillId"))?;
        if attr(parent, "enabled") == "false" {
            return None;
        }
        let selected = attr(group, "mainActiveSkill").parse::<usize>().ok()?;
        let target = actions(group)
            .into_iter()
            .find(|a| a.enabled && a.number == selected)?
            .source;
        // A selected invocation has its own cooldown. Socketed spells
        // contribute to trigger calculations only when selected themselves.
        if std::ptr::eq(target, parent) {
            gems.truncate(1);
            return Some(None);
        }
        let mut spell = None;
        let mut links = Vec::new();
        let mut costs = Vec::new();
        let mut increase = 0.;
        let mut capacity_increase = 0.;
        let mut refund = 0.;
        let mut families = Vec::new();
        for &g in gems.iter().skip(1) {
            let id = attr(g, "skillId");
            if let Some(&cost) = rule.spells.get(id) {
                if attr(g, "enabled") != "false" {
                    costs.push(cost);
                    if std::ptr::eq(g, target) {
                        spell = Some(g);
                    }
                }
            } else if attr(g, "enabled") != "false" {
                if let Some((stat, value)) = rules.supports.get(id) {
                    if families.contains(&stat) {
                        return None;
                    }
                    families.push(stat);
                    match stat.as_str() {
                        "MaximumEnergy" if rule.capacity.is_some() => capacity_increase += value,
                        "EnergyGenerated" => increase += value,
                        "EnergyRefundChance" => refund += value,
                        _ => return None,
                    }
                } else {
                    links.push(g);
                }
            }
        }
        // An invalid link must not silently convert a meta group to a self-cast spell.
        let spell = spell?;
        links.insert(0, spell);
        *gems = links;
        Some(Some(Self {
            rule,
            costs,
            level: attr(parent, "level")
                .parse::<usize>()
                .ok()?
                .clamp(1, rule.levels.len()),
            quality: f64::from(b.gem_quality(parent)),
            increase,
            refund,
            capacity_increase,
        }))
    }

    pub(super) fn grants(&self) -> &[u32] {
        &self.rule.grants
    }
    pub(super) fn damage(&self, mods: &mut Mods) {
        let damage = mods.0.entry("Damage").or_default();
        damage.inc += self.rule.inc.get(self.level - 1).copied().unwrap_or(0.);
        damage.more *= 1. + self.rule.more / 100.;
    }
    pub(super) fn is_invocation(&self) -> bool {
        self.rule.invocation_skill
    }
    pub(super) fn no_cost(&self) -> bool {
        self.rule.no_cost
    }

    // Aggregate equal refund outcomes as we go. Excess energy is discarded
    // for automatic triggers, so each outcome takes a whole number of events.
    fn events(&self, maximum: f64, award: f64, refund: f64) -> f64 {
        let mut outcomes = std::collections::BTreeMap::from([(0_i64, 1.)]);
        if refund > 0. {
            for &cost in &self.costs {
                let mut next = std::collections::BTreeMap::new();
                for (retained, chance) in outcomes {
                    if refund < 1. {
                        *next.entry(retained).or_insert(0.) += chance * (1. - refund);
                    }
                    *next
                        .entry(retained + round(cost * 50.) as i64)
                        .or_insert(0.) += chance * refund;
                }
                outcomes = next;
            }
        }
        outcomes
            .into_iter()
            .map(|(retained, chance)| {
                chance * ((maximum - retained as f64 / 100.) / award - 1e-9).ceil()
            })
            .sum::<f64>()
    }

    pub(super) fn calculate(
        &self,
        b: &Build,
        stats: &mut Stats,
        mods: &Mods,
        cooldown: Option<f64>,
    ) -> Option<f64> {
        let ailments = matches!(self.rule.event, Event::Ailments);
        let hit = ailments || matches!(self.rule.event, Event::Critical | Event::Melee);
        let event_rate = match self.rule.event {
            Event::Ailments | Event::Critical | Event::Melee => 0.,
            Event::Dodge => {
                // CalcSetup starts a roll at 4.6 metres in one second.
                let movement = stats.defence.movement;
                let speed = mods.get("DodgeRollSpeed").factor() * movement;
                if mods.get("CannotDodgeRoll").flat > 0. || speed <= 0. {
                    0.
                } else {
                    let distance = mods.get("DodgeRollDistance").value(4.6) * movement.sqrt();
                    (distance + 1e-9).floor() * speed.sqrt() * mods.action_speed()
                }
            }
            Event::Charm => b.charm_charges_per_second(),
            Event::Block => {
                let d = &stats.defence;
                // Each type can only block hits that make it past that type's evasion.
                let blocked = |i: usize| {
                    d.effective_block[i]
                        * (1. - d.evade_by_type[i] / 100.)
                        * (1. - d.dodge[i / 2].max(0.) / 100.)
                };
                let chance = match b.incoming_category() {
                    "Melee" => blocked(0),
                    "Projectile" => blocked(1),
                    "Spell" => blocked(2),
                    "SpellProjectile" => blocked(3),
                    "Untyped" => d.effective_block[0],
                    _ => (0..4).map(blocked).sum::<f64>() / 4.,
                };
                let interval = ehp::enemy_skill_time(b, mods);
                if interval > 0. {
                    chance / 100. / interval
                } else {
                    0.
                }
            }
        };
        let mut energy = mods.get("EnergyGenerated");
        energy.inc += self.rule.levels[self.level - 1]
            + self.increase
            + (self.quality * self.rule.energy_quality).trunc();
        let base = self.rule.gain + (self.quality * self.rule.quality).trunc();
        // The source stat and the rounded award are both in hundredths of Energy.
        let maximum = self.costs.iter().sum::<f64>();
        let capacity = self.rule.capacity.as_ref().map(|invocation| {
            let mut scale = mods.get("MaximumEnergy");
            scale.inc += self.capacity_increase;
            round((invocation.base + (self.quality * invocation.quality).trunc()) * scale.factor())
        });
        if capacity.is_some_and(|n| maximum > n) {
            stats.omitted.push((
                self.rule.name.clone(),
                "Socketed spells exceed Energy capacity. PoB assumes self-casting.".into(),
            ));
            return None;
        }
        let (award, event_rate) = if hit {
            let crit = matches!(self.rule.event, Event::Critical);
            let power = b.monster_power();
            let threshold = game().ailments.thresholds[b.enemy_level() - 1];
            let mut best = None;
            triggers::sources(
                b,
                stats,
                true,
                crit || ailments,
                ailments,
                false,
                |source, melee, source_factor| {
                    let multiplier = energy.factor() * source_factor;
                    let limit = capacity
                        .filter(|_| multiplier > 0.)
                        .map_or(f64::INFINITY, |n| n / multiplier);
                    let result = if ailments {
                        self.rule.elemental_gain(&source, power, threshold, limit)
                    } else if crit || melee {
                        self.rule.hit_gain(&source, power, threshold, base)
                    } else {
                        None
                    };
                    let Some((gain, rate)) = result else {
                        return;
                    };
                    let award = (gain * multiplier * 100. + 1e-9).floor() / 100.;
                    let score = if award > 0. {
                        rate / (maximum / award - 1e-9).ceil()
                    } else {
                        0.
                    };
                    if best.is_none_or(|(prior, _, _)| score > prior) {
                        best = Some((score, award, rate));
                    }
                },
            );
            if let Some((_, award, rate)) = best {
                if award * rate <= 0. {
                    stats.energy_trigger = Some(EnergyTrigger {
                        maximum: 0.,
                        per_second: 0.,
                        rate: 0.,
                        cap: None,
                    });
                    return Some(0.);
                }
                (award, rate)
            } else {
                (0., 0.)
            }
        } else {
            ((base * energy.factor() + 1e-9).floor() / 100., event_rate)
        };
        if award <= 0. || event_rate <= 0. {
            stats.omitted.push((
                self.rule.name.clone(),
                "No Energy generated. PoB assumes self-casting.".into(),
            ));
            return None;
        }
        let refund = ((self.refund + mods.get("EnergyRefundChance").flat) / 100.).clamp(0., 1.);
        let half = if capacity.is_some() {
            (mods.get("EnergyConsumeHalfChance").flat / 100.).clamp(0., 1.)
        } else {
            0.
        };
        // Invocations carry excess Energy forward. Each spell independently
        // rolls for half cost and then for a refund of half of what it spent.
        let average_cost = maximum * (1. - half / 2.) * (1. - refund / 2.);
        let events = if capacity.is_some() {
            average_cost / award
        } else {
            self.events(maximum, award, refund)
        };
        let mut cap = cooldown.filter(|n| *n > 0.).map(f64::recip);
        if let (Some(stored), Some(invocation)) = (capacity, &self.rule.capacity)
            && let Some(time) = offence::cooldown(Some(invocation.cooldown), 1, mods)
            && time > 0.
        {
            let limit = (stored / average_cost + 1e-9).floor() / time;
            cap = Some(cap.map_or(limit, |existing| existing.min(limit)));
        }
        let rate = (event_rate / events).min(cap.unwrap_or(f64::INFINITY));
        stats.energy_trigger = Some(EnergyTrigger {
            maximum,
            per_second: award * event_rate,
            rate,
            cap,
        });
        Some(rate)
    }
}
