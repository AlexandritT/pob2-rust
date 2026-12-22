use super::*;
use crate::document::attr;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trigger {
    pub source_rate: f64,
    pub rate: f64,
    pub cap: f64,
    pub effective_cooldown: f64,
}

pub(super) fn unconfigured(out: &mut Stats, name: &str) {
    out.unconfigured_trigger = true;
    out.omitted.push((
        name.into(),
        "PoB has no trigger rule for this action. DPS uses the skill’s own rate. Actual trigger frequency is unknown.".into(),
    ));
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Rule<'a> {
    Expression(&'a str),
    Resonance,
    Storm,
    FallingBlade,
    SpellCast,
    ShockedKill,
}
// Energy gain excludes triggered skills. Ordinary triggers can use a spell
// in a meta gem even while the parent is selected in the Skills tab.
fn candidates(b: &Build, chained: bool, mut visit: impl FnMut(&Build, usize, Selection)) {
    let skills = &game().skills;
    let main = b.main_skill();
    for (i, group) in b.socket_groups().enumerate() {
        if i == main || b.trigger_path.contains(&i) {
            continue;
        }
        let Some(parent) = skills.source_gem(group) else {
            continue;
        };
        let id = attr(parent, "skillId");
        if game().is_energy_trigger(id) {
            if chained {
                for action in meta::actions(group)
                    .into_iter()
                    .filter(|a| a.enabled && a.effect.is_none() && !std::ptr::eq(a.source, parent))
                {
                    let mut source = b.clone();
                    source.set_meta_spell(i, action.number);
                    if let Some(sel) = Selection::read(&source, i) {
                        visit(&source, i, sel);
                    }
                }
            }
            continue;
        }
        // CalcTriggers iterates active skills in socket order, including
        // the original spell when a granted action is selected.
        let actions = skills.support_actions(group);
        let mut evaluate = |source: &Build| {
            if let Some(sel) = Selection::read(source, i) {
                visit(source, i, sel);
            }
        };
        if !actions.is_empty() {
            let mut source = b.clone();
            for (index, action) in actions.into_iter().enumerate() {
                if action == GroupAction::Native(2)
                    && (skills.has_ammo(id)
                        || id == "DarkEffigyPlayer" && attr(parent, "enableGlobal2") != "true")
                {
                    continue;
                }
                source.set_support_action(i, index + 1);
                evaluate(&source);
            }
        } else if skills.action_binding(id, 1).is_some() {
            let mut source = b.clone();
            for part in offence::active_parts(parent) {
                source.set_skill_part(i, part);
                evaluate(&source);
            }
        } else if attr(group, "mainActiveSkill") == "2" && skills.has_ammo(id) {
            // Reload is a display action. Only the shot can supply hits.
            let mut firing = b.clone();
            firing.set_loading(i, false);
            evaluate(&firing);
        } else {
            evaluate(b);
        }
    }
}

fn source_stats(b: &Build, i: usize) -> Stats {
    let mut source = b.clone();
    source.trigger_path.push(b.main_skill());
    source.select_skill(i);
    source.calculate_selected()
}

pub(super) fn sources(
    b: &Build,
    out: &mut Stats,
    attacks: bool,
    spells: bool,
    ailments: bool,
    chained: bool,
    mut consider: impl FnMut(Stats, bool, f64),
) {
    if attacks {
        let weapon = b.calculate_action(None, true);
        let melee = weapon.attack.as_ref().is_some_and(|a| a.melee);
        consider(weapon, melee, 1.);
    }
    candidates(b, chained, |b, i, sel| {
        if sel.totem.is_some() || game().skills.meta.totems.contains_key(&sel.id) {
            return;
        }
        let skills = &game().skills;
        let (melee, energy) = if let Some(skill) = skills.attack(&sel.id, sel.part) {
            if !attacks {
                return;
            }
            let Some(melee) = skill.trigger_source(out, ailments, chained) else {
                return;
            };
            (melee, skill.energy_factor)
        } else if spells && skills.spells.contains_key(&sel.id) {
            let Some(cast) =
                Cast::selected(b, sel).filter(|cast| cast.trigger_source(ailments, chained))
            else {
                return;
            };
            (false, cast.trigger_energy_factor())
        } else {
            return;
        };
        consider(source_stats(b, i), melee, energy);
    });
}
// CalcTriggers selects the source with the most critical hits per second.
// The selected skill and its granting passive determine the actual trigger roll.
pub(super) fn calculate(
    b: &Build,
    out: &mut Stats,
    rule: Rule<'_>,
    cooldown: Option<f64>,
    stored: u32,
    mods: &Mods,
) -> Option<Trigger> {
    if rule == Rule::SpellCast {
        // Dusk Vigil ranks sources by their hit rate, then triggers once
        // per cast of the winner. Non-hitting spells such as curses qualify.
        let skills = &game().skills;
        let mut best = None;
        candidates(b, true, |b, index, sel| {
            if sel.totem.is_some()
                || !skills
                    .action_types
                    .get(&sel.id)
                    .is_some_and(|t| t.contains(&skills.spell_type))
                || skills
                    .spells
                    .get(&sel.id)
                    .is_some_and(|s| !s.can_trigger_on_cast())
            {
                return;
            }
            let stats = source_stats(b, index);
            let (score, rate) = if let Some(s) = stats.spell {
                (s.hits_per_second, s.speed)
            } else if let Some(s) = stats.utility {
                (s.speed, s.speed)
            } else {
                return;
            };
            if best.is_none_or(|(prev, _)| score > prev) {
                best = Some((score, rate));
            }
        });
        return best.map(|(_, rate)| aligned(rate, 100., cooldown, 1., stored > 1));
    }
    let expression = matches!(rule, Rule::Expression(_));
    let storm = rule == Rule::Storm;
    let blades = rule == Rule::FallingBlade;
    let ignores_ticks = stored > 1 || mods.get("AdditionalCooldownUses").flat > 0.;
    let on_crit = rule == Rule::Resonance || mods.get("TriggerOnCrit").flat > 0.;
    let consumed = if b.average_cooldown() {
        1. - mods.get("CooldownChanceNotConsume").flat
    } else {
        1.
    };
    let mut best = None;
    let consider = |stats: Stats, melee: bool, _| {
        let (rate, crit, chance) = if let Some(a) = stats.attack {
            if (expression && !melee) || (blades && !a.projectile) {
                return;
            }
            let chance = |h: &HandHit| {
                if !on_crit {
                    h.hit_chance
                } else {
                    h.crit_chance
                }
            };
            let mut p = chance(&a.main);
            if a.double_hits
                && let Some(off) = &a.off
            {
                p = 100. - (100. - p) * (100. - chance(off)) / 100.;
            }
            (a.hits_per_second, a.main.crit_chance, p)
        } else if !expression
            && !blades
            && let Some(s) = stats.spell
        {
            if storm && (s.non_weapon_attack || !s.damage[1..4].iter().any(|range| range[1] > 0.)) {
                return;
            }
            (
                s.hits_per_second,
                s.crit_chance,
                if on_crit { s.crit_chance } else { s.hit_chance },
            )
        } else {
            return;
        };
        let score = if blades || rule == Rule::ShockedKill {
            rate
        } else {
            rate * crit
        };
        if best.is_none_or(|(previous, _, _)| score > previous) {
            best = Some((score, rate, chance));
        }
    };
    sources(
        b,
        out,
        !storm,
        !expression && !blades,
        false,
        true,
        consider,
    );
    let (_, rate, mut chance) = best?;
    if rule == Rule::ShockedKill && !b.condition("EnemyShocked") {
        chance = 0.;
    }
    let mut trigger = aligned(rate, chance, cooldown, consumed, ignores_ticks);
    if let Rule::Expression(label) = rule
        && let Some(i) = match label {
            "Fiery Explosion" => Some(0),
            "Arcing Bolt" => Some(1),
            "Icy Wave" => Some(2),
            _ => None,
        }
    {
        let total = out.attributes.iter().sum::<i32>();
        trigger.rate *= if total > 0 {
            f64::from(out.attributes[i]) / f64::from(total)
        } else {
            1. / 3.
        };
    }
    Some(trigger)
}
fn aligned(
    rate: f64,
    chance: f64,
    cooldown: Option<f64>,
    consumed: f64,
    ignores_ticks: bool,
) -> Trigger {
    let cooldown = cooldown.unwrap_or_default();
    let effective_cooldown = cooldown * consumed;
    let cap = effective_cooldown.recip();
    let events = (cooldown * rate - 1e-9).ceil().max(1.);
    let speed = if rate <= 0. || chance <= 0. {
        0.
    } else if ignores_ticks {
        (rate * chance / 100.).min(cap)
    } else {
        rate / ((events - 1.) * consumed + 100. / chance)
    };
    Trigger {
        source_rate: rate,
        rate: speed,
        cap,
        effective_cooldown,
    }
}

#[derive(Deserialize)]
pub(super) enum SupportTrigger {
    Kill(String, f64),
    Critical,
    Ignited,
    Use,
    Toads(f64),
    Unconfigured,
}
impl SupportTrigger {
    pub(super) fn calculate(
        &self,
        b: &Build,
        out: &mut Stats,
        cooldown: Option<f64>,
        stored: u32,
        mods: &Mods,
        source_effect: Option<&str>,
    ) -> Option<Trigger> {
        if matches!(self, Self::Toads(_)) {
            return None;
        }
        if matches!(self, Self::Unconfigured) {
            unconfigured(out, "Support action");
            return None;
        }
        // Only the linked active skill can trigger its own supports. Critical
        // chance already includes accuracy. For kill triggers PoB assumes
        // every hit kills an enemy with the configured condition.
        let source = Selection::read_effect(b, b.main_skill(), source_effect)?;
        let crit = matches!(self, Self::Critical);
        if crit
            && (source.socket.is_some()
                || source.totem.is_some()
                || game()
                    .skills
                    .spells
                    .get(&source.id)
                    .is_some_and(|s| !s.direct_source())
                || game()
                    .skills
                    .attack(&source.id, source.part)
                    .is_some_and(|a| !a.direct_source()))
        {
            out.omitted.push((
                "Mana Flare".into(),
                "No eligible direct hit. PoB assumes self-casting.".into(),
            ));
            return None;
        }
        let stats = b.calculate_action(Some(source), false);
        let (rate, accuracy) = if let Some(cast) = stats.utility {
            (cast.speed, 100.)
        } else if let Some(attack) = stats.attack {
            let chance = |h: &HandHit| if crit { h.crit_chance } else { h.hit_chance };
            let mut p = chance(&attack.main);
            if attack.double_hits
                && let Some(off) = attack.off
            {
                p = 100. - (100. - p) * (100. - chance(&off)) / 100.;
            }
            (
                if matches!(self, Self::Use) {
                    attack.speed
                } else {
                    attack.hits_per_second
                },
                p,
            )
        } else if let Some(spell) = stats.spell {
            (
                spell.hits_per_second,
                if crit {
                    spell.crit_chance
                } else {
                    spell.hit_chance
                },
            )
        } else {
            out.omitted
                .push(("Support trigger".into(), "Linked hit is unavailable".into()));
            (0., 0.)
        };
        let chance = match self {
            Self::Kill(condition, n) if b.condition(condition) => accuracy * n / 100.,
            Self::Use => 100.,
            Self::Critical => accuracy,
            Self::Ignited if b.condition("EnemyIgnited") => accuracy,
            _ => 0.,
        };
        let consumed = if b.average_cooldown() {
            1. - mods.get("CooldownChanceNotConsume").flat
        } else {
            1.
        };
        let ignores_ticks = stored > 1 || mods.get("AdditionalCooldownUses").flat > 0.;
        Some(aligned(rate, chance, cooldown, consumed, ignores_ticks))
    }
}
