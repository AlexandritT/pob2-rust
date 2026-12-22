// CalcPerform counts the strongest source of each skill across enabled groups.
// Selecting a projectile changes its hit output, but not this debuff.
use super::*;
use offence::TICK_RATE;

#[derive(Deserialize)]
pub(super) struct DotSource {
    pub decay: bool,
    pub scales_with_spell: bool,
    pub projectile: bool,
    pub part: usize,
    duration: Option<f64>,
    levels: Vec<Level>,
}

#[derive(Deserialize)]
struct Level {
    base: f64,
    bonus: f64,
    inflicted: f64,
    removed: f64,
}

#[derive(Debug, PartialEq)]
pub struct SpellDot {
    pub effective: f64,
    pub dps: f64,
    pub duration: Option<f64>,
}

#[derive(Debug, PartialEq)]
pub struct Decay {
    pub inflicted: f64,
    pub total: f64,
    pub removed: f64,
    pub uptime: f64,
}

impl Skills {
    pub(crate) fn has_dot_part(&self, id: &str) -> bool {
        self.spells
            .get(id)
            .and_then(|s| s.dot.as_ref())
            .is_some_and(|d| d.part == 2)
    }
}

// Decay is an actor-wide result, even when the selected skill does not
// inflict it. Preserve the selected skill's local modifiers separately.
pub(super) fn aggregate(
    b: &Build,
    global: &Mods,
    stats: &Stats,
    selected: Option<(&str, f64, f64)>,
) -> Decay {
    let mut rates = BTreeMap::new();
    if let Some((id, inflicted, removed)) = selected {
        rates.insert(id.to_string(), (inflicted, removed));
    }
    for (index, group) in b.socket_groups().enumerate() {
        let skills = &game().skills;
        let actions = skills.support_actions(group);
        let primary = skills
            .source_gem(group)
            .map(|g| crate::document::attr(g, "skillId"));
        for effect in std::iter::once(None).chain(
            actions
                .iter()
                .copied()
                .filter_map(GroupAction::grant)
                .map(Some),
        ) {
            let Some(id) = effect.or(primary) else {
                continue;
            };
            if index == b.main_skill() && selected.is_some_and(|s| s.0 == id) {
                continue;
            }
            let Some(dot) = skills.spells.get(id).and_then(|s| s.dot.as_ref()) else {
                continue;
            };
            let Some(other) = Selection::read_effect(b, index, effect) else {
                continue;
            };
            let mut local = Mods::default();
            local.extend_stats(global, &["DecayInflicted"]);
            for (_, line) in stats.applied.iter().chain(&stats.omitted) {
                if let Some(n) = other.level_bonus(line) {
                    local.add_flat("GemLevel", f64::from(n));
                }
            }
            let data = &dot.levels[other.effective_level(&local, dot.levels.len()) - 1];
            other.apply(
                &mut local,
                game().skills.spell_dot_flags,
                b.distance_units(),
            );
            let rate = rates.entry(other.id).or_default();
            rate.0 = rate
                .0
                .max(data.inflicted * local.get("DecayInflicted").factor());
            rate.1 = rate.1.max(data.removed);
        }
    }
    let total = rates.values().map(|r| r.0).sum::<f64>();
    let removed = rates.values().map(|r| r.1).sum::<f64>();
    let uptime = if b.config("conditionEnemyAlwaysDecayed", "boolean") == Some("true") {
        1.
    } else if removed > 0. {
        (total / removed).min(1.)
    } else {
        f64::from(total > 0.)
    };
    Decay {
        inflicted: selected.map_or(0., |s| s.1),
        total,
        removed,
        uptime: uptime * 100.,
    }
}

impl DotSource {
    pub fn calculate(
        &self,
        b: &Build,
        cast: &Cast,
        level: usize,
        global: &Mods,
        mods: &Mods,
        stats: &Stats,
    ) -> (Decay, Option<SpellDot>) {
        let main = &cast.selected;
        let source = &self.levels[level - 1];
        let inflicted = source.inflicted * mods.get("DecayInflicted").factor();
        let decay = aggregate(
            b,
            global,
            stats,
            Some((&main.id, inflicted, source.removed)),
        );
        let uptime = decay.uptime / 100.;
        let dot = (main.part == self.part).then(|| {
            let duration =
                mods.combined(&["Duration", "PrimaryDuration", "DamagingAilmentDuration"]);
            let seconds = self.duration.map(|v| {
                duration
                    .value(v + mods.get("DurationMs").flat / 1000.)
                    .max(0.)
            });
            let duration = seconds.map(|v| (v * TICK_RATE).ceil() / TICK_RATE);
            let rate = damage::periodic_rate(
                cast.index,
                source.base + source.bonus * uptime,
                mods,
                &cast.enemy,
                duration,
            );
            SpellDot {
                dps: rate.dps,
                effective: rate.effective,
                duration,
            }
        });
        (decay, dot)
    }
}
