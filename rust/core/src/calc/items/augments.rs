// Socket names in saved builds are authoritative. Cached rune text is
// retained when a legacy name can no longer be looked up.
use super::*;

const BONDED_IDOLS: &str =
    "Other Idols socketed in this item gain the benefits of their Bonded modifiers";
pub(crate) const BONDED: &str = "Gain the benefits of Bonded modifiers on Runes and Idols";

fn slot(base: &ItemBase) -> String {
    match (base.kind.as_str(), base.subtype.as_str()) {
        (_, "Warstaff") => "quarterstaff".into(),
        ("Shield", "Armour") => "tower shield".into(),
        ("Shield", "Evasion") => "buckler".into(),
        ("Shield", "Armour/Evasion") => "targe".into(),
        ("Shield", "Armour/Energy Shield") => "crest shield".into(),
        _ => base.kind.to_ascii_lowercase(),
    }
}

#[derive(Default)]
struct Stat {
    pattern: String,
    values: Vec<f64>,
}

impl Stat {
    // Item:UpdateRunes combines all numbers on lines with the same
    // stat order, including both ends of an added damage range.
    fn add(&mut self, mut text: &str) {
        let first = self.pattern.is_empty();
        let mut index = 0;
        while let Some(i) = text.find(|c: char| c.is_ascii_digit()) {
            let Some((value, rest)) = fixed_number(&text[i..]) else {
                break;
            };
            if first {
                self.pattern.push_str(&text[..i]);
                self.pattern.push('#');
                self.values.push(value);
            } else if let Some(v) = self.values.get_mut(index) {
                *v += value;
            }
            index += 1;
            text = rest;
        }
        if first {
            self.pattern.push_str(text);
        }
    }

    fn render(&self, increase: f64, disabled: bool) -> String {
        let mut text = String::new();
        let mut tail = self.pattern.as_str();
        for &v in &self.values {
            let (before, after) = tail.split_once('#').unwrap();
            text.push_str(before);
            // ScaleAddMod adds the independently rounded bonus to the original.
            let extra = scaled(v, increase / 100.);
            let value = if disabled { extra } else { v + extra };
            text.push_str(&(round(value * 100.) / 100.).to_string());
            tail = after;
        }
        text.push_str(tail);
        text
    }
}

fn bonus(text: &str) -> Option<(&str, f64)> {
    let (value, kind) = text.split_once("% increased effect of Socketed ")?;
    let key = match kind {
        "Runes" => "Rune",
        "Soul Cores" => "SoulCore",
        "Augment Items" => "All",
        _ => return None,
    };
    Some((key, value.parse().ok()?))
}

// Find the fewest sockets that explain a merged line. Prefer higher
// tiers first, as Item:ParseRaw does. Values include both damage rolls.
fn combination(
    candidates: &BTreeMap<&'static str, Stat>,
    target: &Stat,
    size: usize,
) -> Option<Vec<&'static str>> {
    let mut options: Vec<_> = candidates
        .iter()
        .filter(|(_, v)| v.pattern == target.pattern)
        .collect();
    options.sort_by(|a, b| b.1.values.partial_cmp(&a.1.values).unwrap());
    // Fixed point keys let alternative combinations share a partial sum.
    let units = |stat: &Stat| {
        stat.values
            .iter()
            .map(|v| (v * 10000.).round() as i64)
            .collect::<Vec<_>>()
    };
    let target = units(target);
    let mut sums = BTreeMap::from([(vec![0i64; target.len()], Vec::new())]);
    for _ in 0..size {
        let mut next = BTreeMap::new();
        for &(&name, stat) in &options {
            let delta = units(stat);
            for (values, used) in &sums {
                let total = values
                    .iter()
                    .zip(&delta)
                    .map(|(a, b)| a.saturating_add(*b))
                    .collect::<Vec<_>>();
                if total.iter().zip(&target).any(|(a, b)| a > b) {
                    continue;
                }
                let mut picked = used.clone();
                picked.push(name);
                if total == target {
                    return Some(picked);
                }
                next.entry(total).or_insert(picked);
            }
        }
        if next.is_empty() {
            break;
        }
        sums = next;
    }
    None
}

#[derive(Default)]
struct Rules {
    group: String,
    specific: String,
    extra: Vec<String>,
    bonuses: HashMap<String, f64>,
}

impl Rules {
    fn read(&mut self, line: &str) -> bool {
        if let Some((key, value)) = bonus(line) {
            *self.bonuses.entry(key.into()).or_default() += value;
        } else if let Some(slot) =
            line.strip_prefix("This item gains bonuses from Socketed Items as though it was a ")
        {
            self.group = "armour".into();
            self.specific = slot.to_ascii_lowercase();
        } else if let Some(slot) = line.strip_prefix(
            "This item gains bonuses from Socketed Soul Cores as though it was also a ",
        ) {
            self.extra.push(if slot == "Shield" {
                "targe".into()
            } else {
                slot.to_ascii_lowercase()
            });
        } else {
            return false;
        }
        true
    }

    fn matches(&self, key: &str, kind: &str) -> bool {
        key == self.group
            || key == self.specific
            || kind == "SoulCore" && self.extra.iter().any(|s| s == key)
    }

    fn increase(&self, kind: &str) -> f64 {
        self.bonuses.get("All").copied().unwrap_or_default()
            + self.bonuses.get(kind).copied().unwrap_or_default()
    }

    fn infer(&self, lines: &[String], size: usize) -> Vec<&'static str> {
        // Multiple slots can contribute to a single Soul Core stat. Conversely,
        // one augment with multiple stats must only consume one socket.
        let mut by_pattern = HashMap::<String, BTreeMap<&str, Stat>>::new();
        for (name, slots) in &game().augments {
            for (key, entry) in slots {
                if !self.matches(key, &entry.kind) {
                    continue;
                }
                let increase = self.increase(&entry.kind);
                for (_, bonded, text) in &entry.stats {
                    if *bonded {
                        continue;
                    }
                    let mut s = Stat::default();
                    let line = if increase == 0. {
                        text.clone()
                    } else {
                        rolled(text, 1., 1. + increase / 100., 1.)
                    };
                    s.add(&line);
                    by_pattern
                        .entry(s.pattern)
                        .or_default()
                        .entry(name)
                        .or_default()
                        .add(&line);
                }
            }
        }
        let mut names = Vec::new();
        for line in lines {
            let mut stat = Stat::default();
            stat.add(line);
            let Some(options) = by_pattern.get(&stat.pattern) else {
                continue;
            };
            if let Some(mut found) = combination(options, &stat, size) {
                for used in &names {
                    if let Some(i) = found.iter().position(|s| s == used) {
                        found.swap_remove(i);
                    }
                }
                if names.len() + found.len() <= size {
                    names.extend(found);
                }
            }
        }
        names
    }
}

pub(super) struct Sockets<'a> {
    names: Vec<&'a str>,
    rebuild: bool,
    disabled: Vec<String>,
    infer_size: usize,
    cached_lines: Vec<String>,
}

impl<'a> Sockets<'a> {
    pub(super) fn read(raw: &'a str) -> Self {
        let mut names = Vec::new();
        let mut size = 0;
        let mut disabled = Vec::new();
        for line in raw.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix("Rune: ") {
                names.push(name);
            } else if let Some(s) = line.strip_prefix("Sockets: ") {
                size = s.matches('S').count();
            } else if line.contains("{disabled}") && line.contains("{rune}") {
                let mut stat = Stat::default();
                stat.add(Affix::parse(&line.replace("{disabled}", ""), false, 1).text);
                disabled.push(stat.pattern);
            }
        }
        let rebuild = !names.is_empty()
            && names
                .iter()
                .all(|&s| s == "None" || game().augments.contains_key(s))
            && game().item_bases.contains_key(item_base(raw));
        let infer_size = if names.is_empty() { size } else { 0 };
        names.truncate(size);
        names.retain(|&s| s != "None");
        Self {
            names,
            rebuild,
            disabled,
            infer_size,
            cached_lines: Vec::new(),
        }
    }

    pub(super) fn count(&self, counts: &mut Counts) {
        for &name in &self.names {
            if let Some(entry) = game()
                .augments
                .get(name)
                .and_then(|slots| slots.values().next())
            {
                if entry.kind == "Idol" {
                    counts.idols += 1;
                } else {
                    counts.others += 1;
                }
            }
        }
    }

    pub(super) fn cached(&mut self, affix: &Affix) -> bool {
        if self.rebuild {
            return affix.kind == "rune" || affix.text.starts_with("Rune: ");
        }
        if self.infer_size > 0 && affix.kind == "rune" {
            self.cached_lines.push(affix.render(1.));
            return true;
        }
        false
    }

    pub(super) fn append(&mut self, raw: &mut String, bonded: bool) {
        let mut rules = Rules::default();
        if let Some(base) = game().item_bases.get(item_base(raw)) {
            rules.group = base.augment_group.clone();
            rules.specific = slot(base);
        }
        let mut result = String::with_capacity(raw.len());
        let mut per_socket = Vec::new();
        for line in raw.lines() {
            if let Some(prefix) = line.strip_suffix(" per Socket filled")
                && !prefix.starts_with("Hits against you have ")
            {
                per_socket.push(prefix);
                continue;
            }
            if (self.rebuild || !self.cached_lines.is_empty()) && rules.read(line) {
                continue;
            }
            result.push_str(line);
            result.push('\n');
        }
        if !self.cached_lines.is_empty() {
            self.names = rules.infer(&self.cached_lines, self.infer_size);
            self.rebuild = !self.names.is_empty();
            if !self.rebuild {
                for text in &self.cached_lines {
                    result.push_str(text);
                    result.push('\n');
                }
            }
        }
        if !self.names.is_empty() {
            for prefix in per_socket {
                result.push_str(&rolled(prefix, 0.5, self.names.len() as f64, 1.));
                result.push('\n');
            }
        }
        *raw = result;
        if !self.rebuild {
            return;
        }
        let mut stats = BTreeMap::<_, Stat>::new();
        let mut unlock = false;
        for &name in &self.names {
            let slots = &game().augments[name];
            for (key, entry) in slots {
                if !rules.matches(key, &entry.kind) {
                    continue;
                }
                let source = entry
                    .stats
                    .iter()
                    .any(|(_, b, line)| !b && line == BONDED_IDOLS);
                unlock |= source;
                for (order, is_bonded, line) in &entry.stats {
                    if !is_bonded && bonus(line).is_some() {
                        // Legacy of Runeseeker's Call scales other socket
                        // stats and its own Bonded mana bonus.
                        rules.read(line);
                    } else if line != BONDED_IDOLS {
                        stats
                            .entry((*order, &entry.kind, *is_bonded, source))
                            .or_default()
                            .add(line);
                    }
                }
            }
        }
        for ((_, kind, is_bonded, source), stat) in stats {
            let display = if is_bonded {
                format!("Bonded: {}", stat.pattern)
            } else {
                stat.pattern.clone()
            };
            let disabled = self
                .disabled
                .iter()
                .position(|k| k == &display)
                .is_some_and(|i| {
                    self.disabled.swap_remove(i);
                    true
                });
            let increase = rules.increase(kind);
            // Item:BuildModList skips a disabled base stat, but the
            // separate effect pass still adds its bonus to baseList
            // when no bondedModList was created.
            if disabled {
                if increase == 0. {
                    continue;
                }
            } else if is_bonded && !(bonded || unlock && kind == "Idol" && !source) {
                continue;
            }
            raw.push_str(&stat.render(increase, disabled));
            raw.push('\n');
        }
    }
}
