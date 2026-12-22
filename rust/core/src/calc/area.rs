use super::*;

#[derive(Deserialize)]
pub(super) struct Base {
    fixed: [Option<f64>; 3],
    levels: [Vec<f64>; 3],
    quality: [f64; 5],
    radius_more: f64,
    area_flag: bool,
    competing: Option<(Option<f64>, Vec<f64>, f64)>,
    per_stage: f64,
    poison_more: f64,
    power_more: f64,
    power_extra: f64,
}

#[derive(Debug, PartialEq)]
pub struct Area {
    pub multiplier: f64,
    /// Primary, secondary and tertiary radii in game units (ten per metre).
    pub radii: [Option<f64>; 3],
    /// When upstream assigns two distinct values to the same radius in
    /// unspecified table order, preserve both inputs and the other result.
    pub conflicting_bases: Option<[f64; 2]>,
    pub alternative_radius: Option<f64>,
}

impl Base {
    pub fn apply_conditions(&self, mods: &mut Mods, b: &Build, stats: &Stats) {
        let power = f64::from(stats.removable_charges[0]);
        if power > 0. {
            mods.add_flat("AreaOfEffect", self.power_extra);
            mods.0.entry("AreaOfEffect").or_default().more *= 1. + power * self.power_more / 100.;
        }
        if self.poison_more != 0. {
            mods.0.entry("AreaOfEffect").or_default().more *=
                1. + f64::from(b.enemy_ailment_stacks()[1]) * self.poison_more / 100.;
        }
    }

    pub fn calculate(&self, mods: &Mods, level: usize, quality: f64, stages: f64) -> Option<Area> {
        let mut bonus = self.quality.map(|n| (n * quality).trunc());
        bonus[0] += mods.get("QualityRadius").flat;
        bonus[1] += mods.get("QualityRadiusSecondary").flat;
        // Quality can grant a radius to a non-area stat set. A zero
        // quality bonus leaves the skill without any area output.
        if !self.area_flag && self.fixed[0].is_none() && self.levels[0].is_empty() && bonus[0] == 0.
        {
            return None;
        }
        let area = mods.get("AreaOfEffect");
        // CalcOffence rounds the increased and more factors separately,
        // truncates the combined percentage, then converts area to distance.
        let inc = (100. + area.inc + bonus[3]).round();
        let more = (area.more * (100. + bonus[4])).round().max(0.);
        let multiplier = (inc * more / 100.).trunc().max(0.) / 100.;
        let radius_mod = mods.get("AreaOfEffectRadius").factor() * (1. + self.radius_more / 100.);
        let percent = ((100. * multiplier.sqrt()).floor() * radius_mod).floor();
        let mut radii = [None; 3];
        let mut conflicting_bases = None;
        let mut alternative_radius = None;
        for (i, radius) in radii.iter_mut().enumerate() {
            let scaled = self.levels[i].get(level - 1).copied();
            if scaled.is_none() && self.fixed[i].is_none() && bonus[i] == 0. {
                if i == 0 {
                    break;
                }
                continue;
            }
            let source = self.fixed[i].unwrap_or_default() + scaled.unwrap_or_default() + bonus[i];
            let extra = (self.per_stage * stages).min(30.) + if i == 0 { area.flat } else { 0. };
            let scaled_radius = |base: f64| ((base + extra) * percent / 100.).floor();
            *radius = Some(scaled_radius(source));
            if i == 0
                && let Some((base, values, per_quality)) = &self.competing
            {
                let other = base.unwrap_or_default()
                    + values.get(level - 1).copied().unwrap_or_default()
                    + (per_quality * quality).trunc();
                if other != 0. && source != other {
                    conflicting_bases = Some([source, other]);
                    alternative_radius = Some(scaled_radius(other));
                }
            }
        }
        Some(Area {
            multiplier,
            radii,
            conflicting_bases,
            alternative_radius,
        })
    }
}
