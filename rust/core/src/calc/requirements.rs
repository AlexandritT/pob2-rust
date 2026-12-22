// CalcSetup collects local item requirements and enabled gems. CalcPerform
// then applies global multipliers and substitutions against final attributes.
use super::*;
use crate::document::{attr, children};

impl Gem {
    pub(super) fn attribute_requirements(&self, level: u32) -> [i32; 3] {
        self.requirements.map(|ratio| {
            let n =
                round((5. + (f64::from(level) - 3.) * 1.7) * (f64::from(ratio) / 100.).powf(0.9))
                    as i32
                    + 4;
            if n < 8 { 0 } else { n }
        })
    }
}

#[derive(Default)]
pub(super) struct ItemRequirements {
    flat: [i32; 3],
    inc: [i32; 3],
    convert: [f64; 3],
    none: bool,
}
const NAMES: [&str; 3] = ["Strength", "Dexterity", "Intelligence"];
impl ItemRequirements {
    pub fn apply(&mut self, line: &str) -> bool {
        if line == "Has no Attribute Requirements" {
            self.none = true;
            return true;
        }
        if let Some((n, attribute)) = line
            .strip_prefix("Convert ")
            .and_then(|s| s.split_once("% of Requirements to "))
            && let Some(i) = NAMES.iter().position(|&s| s == attribute)
            && let Ok(n) = n.parse::<u32>()
        {
            self.convert[i] += f64::from(n) / 100.;
            return true;
        }
        let Some((amount, rest)) = line.split_once(' ') else {
            return false;
        };
        let (values, n, name) = if let Some(percent) = amount.strip_suffix('%') {
            let Some((direction, name)) = rest.split_once(' ') else {
                return false;
            };
            let Ok(n) = percent.parse::<i32>() else {
                return false;
            };
            let n = match direction {
                "increased" => n,
                "reduced" => n.saturating_neg(),
                _ => return false,
            };
            (&mut self.inc, n, name)
        } else {
            let Ok(n) = amount.parse::<i32>() else {
                return false;
            };
            (&mut self.flat, n, rest)
        };
        let mut found = false;
        for (value, attr) in values.iter_mut().zip(NAMES) {
            if name == "Attribute Requirements"
                || name.strip_suffix(" Requirement").is_some_and(|s| {
                    s == attr || (s == "Strength and Intelligence" && attr != "Dexterity")
                })
            {
                *value = value.saturating_add(n);
                found = true;
            }
        }
        found
    }
    fn local(&self, base: [i32; 3]) -> [i32; 3] {
        if self.none {
            return [0; 3];
        }
        let base = base.map(f64::from);
        std::array::from_fn(|i| {
            let j = (i + 1) % 3;
            let k = (i + 2) % 3;
            let converted = self.convert[i] * (base[j] + base[k])
                + (base[i] + f64::from(self.flat[i]))
                - base[i] * (self.convert[j] + self.convert[k]);
            (converted * (1. + f64::from(self.inc[i]) / 100.)).floor() as i32
        })
    }
}

#[derive(Default)]
pub(super) struct Requirements {
    items: Vec<([i32; 3], bool, bool)>,
    heavy_slots: Vec<i32>,
    armour_per_requirement: Vec<f64>,
    global: modifiers::Modifier,
    weapon: modifiers::Modifier,
    gems: modifiers::Modifier,
    highest: bool,
    strength: bool,
    ignore: bool,
}
impl Requirements {
    pub fn item(&mut self, slot: &str, raw: &str, name: &str, local: ItemRequirements) {
        let data = game();
        let (base, weapon, melee) = if let Some(w) = attacks::weapon_base(raw) {
            (w.attributes, true, w.data.melee)
        } else if let Some(a) = data
            .armour
            .get(name)
            .and_then(|v| items::select_base(v, raw, |_| 0))
        {
            (a.attributes, false, false)
        } else if let Some(base) = data.item_bases.get(name) {
            (base.attributes, false, false)
        } else {
            return;
        };
        let values = local.local(base);
        if values.iter().any(|&v| v > 0) {
            if matches!(slot, "Boots" | "Gloves" | "Helmet") && values[0] > 0 {
                self.heavy_slots.push(values[0]);
            }
            self.items.push((values, weapon, melee));
        }
    }

    // PercentStat reads the individual slots after global reductions.
    // Ignoring requirements hides the warning without removing those stats.
    pub fn armour(&self) -> f64 {
        let mut armour = 0.;
        for &req in &self.heavy_slots {
            let strength = (f64::from(req) * self.global.factor()).floor();
            for pct in &self.armour_per_requirement {
                armour += (strength * pct).ceil();
            }
        }
        armour
    }
    pub fn global(&mut self, line: &str) -> bool {
        let lower = line.to_ascii_lowercase();
        if let Some(pct)=lower.strip_prefix("gain armour equal to ").and_then(|n|n.strip_suffix("% of total strength requirements of equipped boots, gloves and helmet")).or_else(||lower.strip_suffix("% of strength requirements from boots, gloves and helmets also added to armour")).and_then(|n|n.parse::<u32>().ok()){
            self.armour_per_requirement.push(f64::from(pct)/100.);
            return true;
        }
        match lower.as_str() {
            "ignore attribute requirements" => self.ignore = true,
            "attribute requirements of gems can be satisfied by your highest attribute"
            | "attribute requirements of gems can be satisified by your highest attribute" => {
                self.highest = true
            }
            "strength can satisfy other attribute requirements of melee weapons and melee skills" => {
                self.strength = true
            }
            "skill gems have no attribute requirements" => self.gems.more = 0.,
            "triple attribute requirements of martial weapons" => self.weapon.more *= 3.,
            _ => {
                let Some((who, percent)) = lower.split_once(" have ") else {
                    return false;
                };
                let Some((n, kind)) = percent.split_once("% ") else {
                    return false;
                };
                let Ok(n) = n.parse::<u32>() else {
                    return false;
                };
                let n = f64::from(n);
                match (who, kind) {
                    ("skill gems", "more attribute requirements") => {
                        self.gems.more *= 1. + n / 100.
                    }
                    ("equipment and skill gems", "increased attribute requirements") => {
                        self.global.inc += n
                    }
                    ("equipment and skill gems", "reduced attribute requirements") => {
                        self.global.inc -= n
                    }
                    ("martial weapons", "increased attribute requirements") => self.weapon.inc += n,
                    ("martial weapons", "reduced attribute requirements") => self.weapon.inc -= n,
                    _ => return false,
                }
            }
        }
        true
    }
    pub fn factors(&self) -> [f64; 3] {
        let scale = |m: &modifiers::Modifier| {
            (1. + (self.global.inc + m.inc) / 100.) * self.global.more * m.more
        };
        [self.global.factor(), scale(&self.gems), scale(&self.weapon)]
    }
    pub fn calculate(&self, b: &Build, out: &Stats) -> [i32; 3] {
        if self.ignore {
            return [0; 3];
        }
        let highest = *out.attributes.iter().max().unwrap();
        let mut required = out.support_gems.map(|count| count * 5);
        let mut consider = |base: [i32; 3], scale: f64, melee: bool, gem: bool| {
            for (i, n) in base.into_iter().enumerate() {
                let n = (f64::from(n) * scale).floor() as i32;
                if gem && self.highest && n <= highest
                    || self.strength && melee && i != 0 && n <= out.attributes[0]
                {
                    continue;
                }
                // Under Adaptive Capability PoB tests each gem against the
                // highest attribute, even if an earlier item required more.
                required[i] = if gem && self.highest {
                    n
                } else {
                    required[i].max(n)
                };
            }
        };
        let [item_factor, gem_factor, weapon_factor] = out.requirement_factors;
        for &(item, weapon, melee) in &self.items {
            consider(
                item,
                if weapon { weapon_factor } else { item_factor },
                melee,
                false,
            );
        }
        let data = game();
        for group in b.socket_groups().filter(|g| attr(g, "enabled") != "false") {
            for (i, g) in children(group, "Gem").enumerate() {
                if attr(g, "enabled") == "false" || (i == 0 && !attr(group, "source").is_empty()) {
                    continue;
                }
                let Some(&idx) = data.gem_index.get(attr(g, "gemId")) else {
                    continue;
                };
                let gem = &data.gems[idx];
                let Some(levels) = data.skills.gem_requirements.get(&gem.skill) else {
                    continue;
                };
                let level = attr(g, "level")
                    .parse::<usize>()
                    .unwrap_or(1)
                    .clamp(1, levels.len());
                consider(
                    gem.attribute_requirements(levels[level - 1]),
                    gem_factor,
                    gem.keywords.iter().any(|k| k == "melee"),
                    true,
                );
            }
        }
        required
    }
}
