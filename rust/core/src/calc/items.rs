// Resolve PoB item metadata on the calculation copy only. The build retains
// inactive variants and the original roll ranges for subsequent exports.
use super::*;

#[derive(Deserialize)]
pub(crate) struct Timeless {
    radii: HashMap<String, f64>,
    keystones: HashMap<String, (bool, Effect)>,
    pub(super) small: Effect,
}

pub(super) struct Conquest {
    centre: [f32; 2],
    radius: f64,
    pub(super) abyss: bool,
    pub(super) keystone: &'static Effect,
}

impl Conquest {
    pub(super) fn read(item: &Item) -> Option<Self> {
        let centre = game().node(item.jewel_socket?)?.pos;
        if item_base(&item.raw) != "Timeless Jewel" {
            return None;
        }
        let data = &game().timeless;
        let radius = *data
            .radii
            .get(item.raw.lines().find_map(|l| l.strip_prefix("Radius: "))?)?;
        let owner = item.raw.lines().find_map(|l| {
            let s = l
                .strip_prefix("Glorifying the defilement of ")
                .and_then(|s| s.split_once(" souls in tribute to "))
                .or_else(|| {
                    l.strip_prefix("Remembrancing ")
                        .and_then(|s| s.split_once(" songworthy deeds by the line of "))
                })?;
            s.0.parse::<u32>().ok()?;
            data.keystones.get(&s.1.to_ascii_lowercase())
        })?;
        Some(Self {
            centre,
            radius,
            abyss: owner.0,
            keystone: &owner.1,
        })
    }
    pub(super) fn contains(&self, node: &Node) -> bool {
        let [x, y] = node.pos;
        node.ascendancy.is_none()
            && f64::from(x - self.centre[0]).powi(2) + f64::from(y - self.centre[1]).powi(2)
                <= self.radius.powi(2)
    }
}

mod augments;
pub(super) use augments::BONDED;
#[derive(Default)]
pub(super) struct Counts {
    idols: usize,
    others: usize,
    resistances: [usize; 4],
    rarities: [usize; 4],
    corrupted: usize,
    uncorrupted: usize,
}

#[derive(Default)]
struct ResistanceMods([bool; 4]);
impl ResistanceMods {
    fn include(&mut self, line: &str, counts: &Counts) {
        if !line.contains("esist") {
            return;
        }
        // The bonus counts an item once per resistance, even if the value
        // is negative or several affixes supply the same resistance.
        // CalcSetup inspects the stat names before evaluating multipliers.
        // Two rings can qualify each other even with no other resistances.
        let base = counts.per_equipment(line).map_or(line, |(base, _)| base);
        if let Some((mods, _)) = game().modifiers(base) {
            for effect in mods.iter().filter(|m| m.kind == "BASE" && !m.minion) {
                match effect.stat.as_str() {
                    "ElementalResist" => self.0[..3].fill(true),
                    "FireResist" => self.0[0] = true,
                    "ColdResist" => self.0[1] = true,
                    "LightningResist" => self.0[2] = true,
                    "ChaosResist" => self.0[3] = true,
                    _ => (),
                }
            }
        }
    }
}
impl Counts {
    const RARITIES: [&str; 4] = ["normal", "magic", "rare", "unique"];
    fn add_item(&mut self, raw: &str, flags: ResistanceMods) {
        for (count, grants) in self.resistances.iter_mut().zip(flags.0) {
            *count += usize::from(grants);
        }
        let rarity = item_rarity(raw);
        if let Some(i) = Self::RARITIES
            .iter()
            .position(|r| rarity.eq_ignore_ascii_case(r))
        {
            self.rarities[i] += 1;
        } else if rarity.eq_ignore_ascii_case("Relic") {
            self.rarities[3] += 1;
        }
        if raw
            .lines()
            .any(|l| l.trim().eq_ignore_ascii_case("Corrupted"))
        {
            self.corrupted += 1;
        } else {
            self.uncorrupted += 1;
        }
    }
    pub(super) fn per_equipment<'a>(&self, line: &'a str) -> Option<(&'a str, usize)> {
        if let Some(m) = line
            .strip_suffix(" per Idol in your Equipment")
            .or_else(|| line.strip_suffix(" per Idol socketed in your Equipment"))
        {
            return Some((m, self.idols));
        }
        if let Some(m) = line.strip_suffix(" per non-Idol Augment in your Equipment") {
            return Some((m, self.others));
        }
        if !line.contains("Item") && !line.contains("item") {
            return None;
        }
        let text = line.to_ascii_lowercase();
        if let Some((base, resist)) = text.split_once(" per equipped item with a ") {
            let kind = resist.strip_suffix(" resistance modifier")?;
            let index = ["fire", "cold", "lightning", "chaos"]
                .iter()
                .position(|&k| k == kind)?;
            return Some((&line[..base.len()], self.resistances[index]));
        }
        let count = |kind: &str| match kind {
            "corrupted" => Some(self.corrupted),
            "uncorrupted" => Some(self.uncorrupted),
            _ => Self::RARITIES
                .iter()
                .position(|&r| r == kind)
                .map(|i| self.rarities[i]),
        };
        if let Some((base, tail)) = text.split_once(" for each ") {
            let kind = tail
                .strip_suffix(" item equipped")
                .or_else(|| tail.strip_prefix("equipped ")?.strip_suffix(" item"))
                .or_else(|| tail.strip_suffix(" item you have equipped"))?;
            return Some((&line[..base.len()], count(kind)?));
        }
        if let Some((base, tail)) = text.split_once(" with a ") {
            let kind = tail.strip_suffix(" item equipped")?;
            return Some((&line[..base.len()], usize::from(count(kind)? > 0)));
        }
        let (base, condition) = text.split_once(" if ")?;
        let active = match condition {
            "no equipped items are corrupted"
            | "no worn items are corrupted"
            | "you wear no corrupted items" => self.corrupted == 0,
            "all equipped items are corrupted" | "all worn items are corrupted" => {
                self.uncorrupted == 0
            }
            _ => return None,
        };
        Some((&line[..base.len()], usize::from(active)))
    }
}

pub(super) const JEWELLERY: [&str; 4] = ["Amulet", "Ring 1", "Ring 2", "Ring 3"];

impl Calculation {
    // CalcSetup scales each quiver line, but combines equivalent Focus
    // modifiers before adding the negative bonus from Instruments of Power.
    pub(super) fn offhand_bonus(&mut self, raw: &str, slot: &str, factor: f64) {
        if factor == 0. && slot != "Wand" {
            return;
        }
        let attack = self.strike.is_some() || self.cast.as_ref().is_some_and(Cast::is_attack);
        let mut effects = Vec::new();
        let mut rolls = damage::Ranges::default();
        for line in item_lines(raw).skip(1) {
            let lower = line.to_ascii_lowercase();
            let damage = if attack {
                lower.strip_suffix(" to attacks").unwrap_or(&lower)
            } else if self.cast.as_ref().is_some_and(|cast| !cast.is_secondary()) {
                lower.strip_suffix(" to spells").unwrap_or(&lower)
            } else {
                ""
            };
            if let Some((index, range)) = damage::added(damage) {
                for (j, roll) in range.into_iter().enumerate() {
                    if slot != "Quiver" {
                        rolls[index][j] += roll;
                    } else {
                        self.mods
                            .add_flat(damage::KEYS[index][j], scaled(roll, factor));
                    }
                }
            } else if let Some((values, scale)) = game().modifiers(line) {
                for m in values {
                    // Local defences were consumed in Item:BuildModList
                    // before CalcSetup reads the list for the slot.
                    if slot == "Focus"
                        && !m.global
                        && m.flags == 0
                        && m.kind != "MORE"
                        && LOCAL.iter().any(|names| names.contains(&m.stat.as_str()))
                    {
                        continue;
                    }
                    effects.push((m, m.value * scale));
                }
            }
        }
        for (keys, values) in damage::KEYS.iter().zip(rolls) {
            for (&key, value) in keys.iter().zip(values) {
                if value != 0. {
                    let scaled = scaled(value, factor);
                    self.mods.add_flat(
                        key,
                        if slot == "Wand" {
                            scaled - value
                        } else {
                            scaled
                        },
                    );
                }
            }
        }
        self.slot_bonuses(slot, effects, factor);
    }

    // CalcSetup gives the original amulet to the minion. The separate
    // increased amulet bonus is still applied to the player as usual.
    pub(super) fn talisman_bonus(&mut self, line: &str) {
        let mut handled = false;
        let mut active = false;
        if let Some((values, scale)) = game().modifiers(line) {
            handled = !values.is_empty();
            for m in values {
                self.jewellery[0].push((m, m.value * scale));
                // A MinionModifier owned by the minion does not apply
                // to the minion itself.
                if m.minion {
                    continue;
                }
                if m.condition.is_some() || m.scaling.is_some() || m.skill_type.is_some() {
                    handled = false;
                    continue;
                }
                self.minion_mods.push((m, scale));
                if let Some(summon) = &mut self.summon {
                    handled &= summon.apply(m, scale);
                    active = true;
                }
            }
        }
        let log = if !handled {
            &mut self.out.omitted
        } else if active {
            &mut self.out.applied
        } else {
            &mut self.out.inactive
        };
        log.push(("Amulet".into(), line.into()));
    }

    pub(super) fn jewellery_bonus(&mut self, index: usize) {
        let slot = JEWELLERY[index];
        if self.jewellery[index].is_empty() {
            return;
        }
        let factor = self.mods.get(&format!("EffectOfBonusesFrom{slot}")).inc / 100.;
        if factor <= 0. {
            return;
        }
        let effects = std::mem::take(&mut self.jewellery[index]);
        self.slot_bonuses(slot, effects, factor);
    }

    fn slot_bonuses(&mut self, slot: &str, effects: Vec<(&'static EffectMod, f64)>, factor: f64) {
        // CalcSetup scales each amulet line. CalcPerform groups equal
        // ring modifiers (including their flags and conditions) first.
        let mut grouped: Vec<(&EffectMod, f64)> = Vec::new();
        for (m, value) in effects {
            if !matches!(slot, "Amulet" | "Quiver")
                && matches!(m.kind.as_str(), "INC" | "BASE")
                && let Some((_, total)) = grouped.iter_mut().find(|(other, _)| {
                    m.stat == other.stat
                        && **other
                            == EffectMod {
                                value: other.value,
                                ..m.clone()
                            }
                })
            {
                *total += value;
            } else {
                grouped.push((m, value));
            }
        }
        for (m, value) in grouped {
            self.scale_bonus(slot, m, value, factor);
        }
    }

    fn scale_bonus(&mut self, slot: &str, m: &'static EffectMod, value: f64, factor: f64) {
        if m.value == 0. {
            return;
        }
        let amount = if factor != 1.
            && let Some(&precision) = game()
                .mod_precision
                .get(&m.stat)
                .and_then(|types| types.get(&m.kind))
        {
            let power = 10_f64.powi(precision);
            (value * factor * power).floor() / power
        } else {
            scaled(value, factor)
        };
        // A wand is scaled directly, unlike the separate negative
        // bonus applied to a Focus. Subtract the original *after* rounding.
        let amount = if slot == "Wand" {
            amount - value
        } else {
            amount
        };
        if amount != 0. {
            self.apply_effects(
                slot,
                None,
                None,
                Some((std::slice::from_ref(m), amount / m.value)),
            );
        }
    }
}

#[derive(Default)]
pub(super) struct Legacies {
    selected: Vec<&'static str>,
    duplicates: u32,
    effect: f64,
}
impl Legacies {
    pub(super) fn record(&mut self, line: &str) -> bool {
        if let Some((key, _)) = game().legacies.get_key_value(line) {
            if self.selected.contains(&key.as_str()) {
                self.duplicates += 1;
            } else {
                self.selected.push(key);
            }
            true
        } else if let Some(n) = line
            .strip_prefix("all mage's legacies have ")
            .and_then(|v| v.strip_suffix("% increased effect per duplicate mage's legacy you have"))
            .and_then(|v| v.parse::<u32>().ok())
        {
            self.effect += f64::from(n);
            true
        } else {
            false
        }
    }
    pub(super) fn apply(self, mods: &mut Mods) {
        // Duplicates scale every distinct legacy. PoB floors each effect
        // before it is added, including maximum resistance bonuses.
        let multiplier = 1. + f64::from(self.duplicates) * (self.effect / 100.);
        for key in self.selected {
            for effect in &game().legacies[key] {
                mods.add_scaled(effect, (effect.value * multiplier).floor());
            }
        }
    }
}
fn ids(spec: &str) -> impl Iterator<Item = usize> + '_ {
    spec.split(|ch: char| !ch.is_ascii_digit())
        .filter_map(|s| s.parse().ok())
}

fn tag<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    line.split('{').skip(1).find_map(|s| {
        s.strip_prefix(key)?
            .strip_prefix(':')?
            .split_once('}')
            .map(|p| p.0)
    })
}

#[derive(Default)]
struct Selection {
    version: usize,
    base: usize,
    variants: Vec<usize>,
    groups: BTreeMap<usize, usize>,
    duplicate: bool,
}

impl Selection {
    fn read(raw: &str) -> Self {
        let mut config = HashMap::new();
        let mut versions = 0;
        let mut variants = 0;
        let mut requested = BTreeMap::new();
        for (name, value) in raw.lines().filter_map(|l| l.trim().split_once(": ")) {
            match name {
                "Version" => versions += 1,
                "Variant" => variants += 1,
                "Selected Variant Group" => {
                    if let Some((g, v)) = value.split_once('=')
                        && let (Ok(g), Ok(v)) =
                            (g.trim().parse::<usize>(), v.trim().parse::<usize>())
                    {
                        requested.insert(g, v);
                    }
                }
                _ => {
                    config.insert(name, value);
                }
            }
        }
        let selected = |name: &str, default: usize| {
            config
                .get(name)
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(default)
        };
        let version = selected("Selected Version", versions).max(1).min(versions);
        let mut result = Self {
            version,
            base: selected("Selected Base Variant", 1),
            ..Self::default()
        };
        // Each group prefers its eligible, distinct saved choice. Reserve
        // those choices before filling empty groups in ascending order.
        if raw.contains("{group:") {
            let mut choices = BTreeMap::<usize, std::collections::BTreeSet<usize>>::new();
            for line in raw.lines() {
                let (Some(groups), Some(options)) = (tag(line, "group"), tag(line, "variant"))
                else {
                    continue;
                };
                for group in ids(groups).filter(|&g| g != 0) {
                    if tag(line, "version").is_none_or(|v| ids(v).any(|id| id == version)) {
                        choices
                            .entry(group)
                            .or_default()
                            .extend(ids(options).filter(|&v| v > 0 && v <= variants));
                    }
                }
            }
            let mut used = std::collections::BTreeSet::new();
            for (group, v) in requested {
                if choices.get(&group).is_some_and(|opts| opts.contains(&v)) && used.insert(v) {
                    result.groups.insert(group, v);
                }
            }
            for (group, opts) in choices {
                result.groups.entry(group).or_insert_with(|| {
                    opts.into_iter()
                        .find(|v| used.insert(*v))
                        .unwrap_or_default()
                });
            }
        } else if variants != 0 {
            result.variants.push(
                selected("Selected Variant", variants)
                    .max(usize::from(versions > 0))
                    .min(variants),
            );
            if versions == 0 {
                result.duplicate = config.get("Allow Duplicate Variants") == Some(&"true");
                for suffix in ["", " Two", " Three", " Four", " Five"] {
                    if config.get(format!("Has Alt Variant{suffix}").as_str()) == Some(&"true") {
                        result.variants.push(
                            selected(&format!("Selected Alt Variant{suffix}"), variants)
                                .min(variants),
                        );
                    }
                }
            }
        }
        result
    }

    fn count(&self, line: &str) -> usize {
        if tag(line, "version").is_some_and(|values| !ids(values).any(|i| i == self.version))
            || tag(line, "base").is_some_and(|values| !ids(values).any(|i| i == self.base))
        {
            return 0;
        }
        let Some(values) = tag(line, "variant") else {
            return usize::from(tag(line, "group").is_none());
        };
        let matches = |i: &usize| ids(values).any(|v| v == *i);
        if let Some(groups) = tag(line, "group") {
            return usize::from(ids(groups).any(|g| self.groups.get(&g).is_some_and(matches)));
        }
        let count = self.variants.iter().filter(|v| matches(v)).count();
        if self.duplicate { count } else { count.min(1) }
    }
}

// Parse signed endpoints independently so negative and descending ranges
// such as (-20--10) and (10--5) use the same interpolation as ItemTools.
fn range(s: &str) -> Option<(f64, f64)> {
    let i = s
        .as_bytes()
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, b)| **b == b'-')?
        .0;
    let (a, b) = (s[..i].parse::<f64>().ok()?, s[i + 1..].parse::<f64>().ok()?);
    (a.is_finite() && b.is_finite()).then_some((a, b))
}
// Advanced copy writes current(min-max) or current(base). Keep each
// supplied roll independently, including legacy values outside the range.
fn number(rest: &str, position: f64) -> Option<(f64, &str)> {
    if let Some((pair, tail)) = rest.strip_prefix('(')?.split_once(')') {
        let (a, b) = range(pair)?;
        return Some((a + position * (b - a), tail));
    }
    None
}

fn fixed_number(rest: &str) -> Option<(f64, &str)> {
    let n = rest
        .bytes()
        .take_while(|byte| byte.is_ascii_digit() || *byte == b'.')
        .count();
    let v = rest[..n].parse::<f64>().ok()?;
    let mut tail = &rest[n..];
    if let Some((spec, end)) = tail.strip_prefix('(').and_then(|s| s.split_once(')'))
        && (range(spec).is_some() || spec.parse::<f64>().is_ok())
    {
        tail = end;
    }
    Some((v, tail))
}

pub(super) fn rolled(line: &str, position: f64, scalar: f64, corruption: f64) -> String {
    if line.contains('#') {
        return line.into();
    }
    let mut pattern = String::new();
    let mut numbers = Vec::new();
    let mut rest = line;
    while let Some(i) = rest.find(|c: char| c == '(' || c.is_ascii_digit()) {
        pattern.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some((value, tail)) = number(rest, position).or_else(|| fixed_number(rest)) else {
            pattern.push(rest.as_bytes()[0] as char);
            rest = &rest[1..];
            continue;
        };
        if !value.is_finite() {
            return line.into();
        }
        let sign = if pattern.ends_with(['+', '-']) {
            pattern.pop()
        } else {
            None
        };
        numbers.push((sign, value, rest.starts_with('(')));
        pattern.push('#');
        rest = tail;
    }
    if numbers.is_empty() {
        return line.into();
    }
    pattern.push_str(rest);
    let units = game().roll_units.get(&pattern);
    let has_ranges = numbers.iter().any(|(_, _, ranged)| *ranged);
    let mut output = String::new();
    let mut tail = pattern.as_str();
    for (i, (sign, value, ranged)) in numbers.into_iter().enumerate() {
        let (prefix, next) = tail.split_once('#').unwrap();
        output.push_str(prefix);
        let (input, display, scalable) = units.and_then(|u| u.get(i)).copied().unwrap_or((
            1,
            1,
            ranged || (!has_ranges && i == 0),
        ));
        let (input, display) = (f64::from(input), f64::from(display));
        let value = if sign == Some('-') { -value } else { value };
        let mut internal = (value * input).round();
        if scalable {
            if corruption != 1. {
                internal = (internal * corruption + 0.5).trunc();
            }
            if scalar != 1. {
                internal = (internal * scalar).trunc();
            }
        }
        let mut rounded = (internal / input * display).round() / display;
        tail = next;
        if rounded < 0. {
            for (word, opposite) in [
                ("% increased ", "% reduced "),
                ("% reduced ", "% increased "),
                ("% more ", "% less "),
                ("% less ", "% more "),
            ] {
                if let Some(t) = next.strip_prefix(word) {
                    output.push_str(&(-rounded).to_string());
                    output.push_str(opposite);
                    tail = t;
                    break;
                }
            }
            if tail != next {
                continue;
            }
        } else if rounded == 0. {
            rounded = 0.;
        } else if sign == Some('+') {
            output.push('+');
        }
        output.push_str(&rounded.to_string());
    }
    output.push_str(tail);
    output
}

fn metadata(line: &str) -> bool {
    line.split_once(": ").is_some_and(|(key, _)| {
        matches!(
            key,
            "Variant"
                | "Version"
                | "Base Variant"
                | "Source"
                | "League"
                | "Allow Duplicate Variants"
                | "Selected Version"
                | "Selected Base Variant"
                | "Selected Variant Group"
                | "Unique ID"
                | "Prefix"
                | "Suffix"
                | "Crafted"
                | "Charm Slots"
        ) || key.starts_with("Selected Variant")
            || key.starts_with("Selected Alt Variant")
            || key.starts_with("Has Alt Variant")
    })
}
fn flag(s: &str) -> bool {
    matches!(
        s,
        "crafted"
            | "custom"
            | "enchant"
            | "fractured"
            | "implicit"
            | "desecrated"
            | "mutated"
            | "rune"
            | "unscalable"
            | "prefix"
            | "suffix"
    )
}
#[derive(Default)]
struct Affix<'a> {
    text: &'a str,
    kind: &'static str,
    tags: Vec<&'a str>,
    fixed: bool,
    copies: usize,
    position: f64,
    corruption: f64,
}

impl<'a> Affix<'a> {
    fn parse(line: &'a str, implicit: bool, copies: usize) -> Self {
        let numeric = |key, default| {
            tag(line, key)
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|x| x.is_finite())
                .unwrap_or(default)
        };
        let mut result = Self {
            text: line,
            kind: if implicit { "implicit" } else { "explicit" },
            copies,
            position: numeric("range", 0.5),
            corruption: numeric("corruptedRange", 1.),
            ..Self::default()
        };
        while let Some((key, tail)) = result
            .text
            .strip_prefix('{')
            .and_then(|s| s.split_once('}'))
        {
            if let Some(tags) = key.strip_prefix("tags:") {
                result.tags.extend(tags.split(',').map(str::trim));
            } else if flag(key) {
                result.set_flag(key)
            } else if !matches!(
                key.split(':').next(),
                Some("version" | "variant" | "group" | "range" | "corruptedRange" | "base")
            ) {
                break;
            }
            result.text = tail.trim_start();
        }
        if let Some((text, suffix)) = result
            .text
            .strip_suffix(')')
            .and_then(|s| s.rsplit_once(" ("))
            && flag(suffix)
        {
            result.set_flag(suffix);
            result.text = text;
        }
        for suffix in [" - Unscalable Value", " — Unscalable Value"] {
            if let Some(text) = result.text.strip_suffix(suffix) {
                result.fixed = true;
                result.text = text;
            }
        }
        result
    }
    fn set_flag(&mut self, key: &'a str) {
        match key {
            "implicit" => self.kind = "implicit",
            "rune" => self.kind = "rune",
            "enchant" => self.kind = "enchant",
            "unscalable" => self.fixed = true,
            "desecrated" | "prefix" | "suffix" => self.tags.push(key),
            _ => {}
        }
    }
    fn render(&self, scalar: f64) -> String {
        if scalar == 1. && self.corruption == 1. && !self.text.contains('(') {
            self.text.into()
        } else {
            rolled(self.text, self.position, scalar, self.corruption)
        }
    }
}

struct Magnitude {
    filter: String,
    percent: f64,
    double: bool,
}
impl Magnitude {
    fn read(text: &str) -> Option<Self> {
        let text = text.to_ascii_lowercase();
        if let Some(filter) = text.strip_suffix(" modifier magnitudes are doubled") {
            return Some(Self {
                filter: filter.into(),
                percent: 100.,
                double: true,
            });
        }
        let (amount, rest) = text.split_once("% ")?;
        let (change, rest) = rest.split_once(' ')?;
        let percent = amount.parse::<f64>().ok()?
            * match change {
                "increased" => 1.,
                "reduced" => -1.,
                _ => return None,
            };
        let filter = match rest {
            "effect of prefixes" => "prefix",
            "effect of suffixes" => "suffix",
            "modifier magnitudes" => "",
            _ => rest.strip_suffix(" modifier magnitudes")?,
        };
        Some(Self {
            filter: filter.into(),
            percent,
            double: false,
        })
    }
    fn applies(&self, affix: &Affix) -> bool {
        if affix.kind == "rune" || affix.text.starts_with("Grants Skill: ") {
            return false;
        }
        let tags = &affix.tags;
        if self.filter == "explicit physical and chaos damage" {
            return affix.kind == "explicit"
                && tags.contains(&"damage")
                && (tags.contains(&"physical") || tags.contains(&"chaos"));
        }
        self.filter.split_whitespace().all(|word| match word {
            "implicit" | "explicit" | "enchant" => word == affix.kind,
            "enchantment" => affix.kind == "enchant",
            "defence" => tags.contains(&"defences"),
            _ => tags.contains(&word),
        })
    }
}

impl Item {
    pub(crate) fn resolve(&mut self) {
        self.resolve_equipped(false, &mut Counts::default());
    }

    pub(super) fn resolve_equipped(&mut self, bonded: bool, counts: &mut Counts) {
        let raw = &self.raw;
        let mut resistance_mods = ResistanceMods::default();
        let mut sockets = (raw.contains("Rune: ")
            || raw.contains(" per Socket filled")
            || raw.contains("(rune)")
            || raw.contains("{rune}"))
        .then(|| augments::Sockets::read(raw));
        if sockets.is_none()
            && !raw.contains(['{', '('])
            && !raw.lines().any(|line| metadata(line.trim()))
            && !raw.contains("Catalyst")
            && !raw.to_ascii_lowercase().contains("modifier magnitudes")
            && !raw.contains("effect of ")
        {
            if self.jewel_socket.is_none() {
                for line in item_lines(raw).skip(1) {
                    resistance_mods.include(line, counts);
                }
                counts.add_item(raw, resistance_mods);
            }
            return;
        }
        let selection = Selection::read(raw);
        let mut catalyst = None;
        let mut quality = 20.;
        let mut implicit = 0_usize;
        let mut affixes = Vec::new();
        let mut advanced = String::new();
        let mut lines = Vec::new();
        for line in raw.lines().map(str::trim) {
            if line.starts_with("{ ") && line.ends_with(" }") {
                advanced.clear();
                for word in line.split_whitespace() {
                    let key = word.to_ascii_lowercase();
                    if flag(&key) {
                        advanced.push_str(&format!("{{{key}}}"));
                    }
                }
                if let Some((_, tags)) = line.trim_end_matches(" }").split_once(" - ") {
                    advanced.push_str(&format!(
                        "{{tags:{}}}",
                        tags.split("  - ")
                            .next()
                            .unwrap_or_default()
                            .to_ascii_lowercase()
                            .replace(' ', "")
                    ));
                }
                continue;
            }
            if line == "--------" {
                advanced.clear();
            }
            lines.push(format!("{advanced}{line}"));
        }
        // Item:ParseRaw encounters bases before it defaults an unspecified
        // variant to the last choice. The last visible base wins even when
        // that choice has no base tag of its own (Voll's Protector).
        let implicit_variant = selection.version == 0
            && selection.groups.is_empty()
            && !lines.iter().any(|l| l.starts_with("Selected Variant: "));
        let mut tagged_base = None;
        for line in &lines {
            let line = line.as_str();
            if let Some((n, id)) = line
                .strip_prefix("Base Type Id: ")
                .and_then(|v| v.split_once('='))
            {
                if n.trim().parse() == Ok(selection.base) {
                    affixes.push(Affix {
                        kind: "base",
                        text: id.trim(),
                        fixed: true,
                        copies: 1,
                        ..Affix::default()
                    });
                }
                continue;
            }
            if metadata(line) {
                continue;
            }
            if let Some((key, v)) = line.split_once(": ") {
                match key {
                    "Catalyst" => {
                        catalyst = game().catalysts.get(v);
                        continue;
                    }
                    "CatalystQuality" => {
                        quality = v.parse().unwrap_or(20.);
                        continue;
                    }
                    "Implicits" => {
                        implicit = v.parse().unwrap_or_default();
                        continue;
                    }
                    _ => {
                        if let Some(name) = key
                            .strip_prefix("Quality (")
                            .and_then(|s| s.strip_suffix(" Modifiers)"))
                        {
                            catalyst = game().catalysts.get(name);
                            quality = v
                                .split('%')
                                .next()
                                .and_then(|s| s.parse().ok())
                                .unwrap_or(20.);
                            continue;
                        }
                    }
                }
            }
            let copies = selection.count(line);
            let mut affix = Affix::parse(line, implicit > 0, copies);
            if implicit_variant
                && tag(line, "variant").is_some()
                && game().item_bases.contains_key(affix.text)
            {
                affix.copies = 1;
                affix.fixed = true;
                tagged_base = Some(affix);
                continue;
            }
            // Property lines are not explicit modifiers, even when they
            // contain numbers such as quality, socket counts or item level.
            if line.split_once(": ").is_some_and(|(key, _)| {
                matches!(
                    key,
                    "Quality"
                        | "Sockets"
                        | "Item Level"
                        | "LevelReq"
                        | "Armour"
                        | "Evasion"
                        | "Energy Shield"
                        | "Ward"
                )
            }) {
                affix.fixed = true;
            }
            if !line.is_empty() && line != "--------" {
                implicit = implicit.saturating_sub(1);
            }
            // Keep a disabled Parry marker to suppress the weapon's implicit skill.
            if copies == 0
                || (line.contains("{disabled}") && !line.ends_with("Grants Skill: Parry"))
                || sockets.as_mut().is_some_and(|s| s.cached(&affix))
            {
                continue;
            }
            affixes.push(affix);
        }
        if let Some(base) = tagged_base {
            affixes.insert(affixes.len().min(2), base);
        }
        let modifiers: Vec<_> = affixes
            .iter()
            .filter(|a| a.text.contains("agnitude") || a.text.contains("effect of "))
            .filter_map(|a| Magnitude::read(&a.render(1.)))
            .collect();
        let mut resolved = String::with_capacity(raw.len());
        for affix in affixes {
            let mut scalar = 1.;
            if !affix.fixed {
                if catalyst
                    .is_some_and(|tags| affix.tags.iter().any(|tag| tags.iter().any(|t| t == tag)))
                {
                    scalar = (100. + quality) / 100.;
                }
                for magnitude in &modifiers {
                    if magnitude.applies(&affix) {
                        if magnitude.double {
                            scalar *= 2.;
                        } else {
                            scalar += magnitude.percent / 100.;
                        }
                    }
                }
            }
            let text = affix.render(scalar);
            if !modifiers.is_empty() && Magnitude::read(&text).is_some() {
                continue;
            }
            if matches!(affix.kind, "implicit" | "explicit") {
                resistance_mods.include(&text, counts);
            }
            for _ in 0..affix.copies {
                if affix.kind == "base" {
                    resolved.push_str("Base Type Id: ");
                }
                resolved.push_str(&text);
                resolved.push('\n');
            }
        }
        if let Some(sockets) = &mut sockets {
            sockets.append(&mut resolved, bonded);
            sockets.count(counts);
        }
        if self.jewel_socket.is_none() {
            counts.add_item(&resolved, resistance_mods);
        }
        self.raw = resolved;
    }
}

// Lua's default base is the first visible candidate by level and ID.
// Keeping all candidates also preserves explicitly saved legacy bases.
#[derive(Deserialize)]
pub(crate) struct Base<T> {
    id: String,
    hidden: bool,
    level: i32,
    pub(super) attributes: [i32; 3],
    implicits: String,
    pub(super) data: T,
}
fn implicit_key(line: &str) -> String {
    let mut key = String::new();
    let mut numeric = false;
    let mut tag = false;
    for c in line.chars() {
        if c == '{' {
            tag = true;
        }
        if tag {
            tag = c != '}';
            continue;
        }
        if c.is_ascii_digit() || c == '.' && numeric {
            if !numeric {
                key.push('#');
            }
            numeric = true;
        } else {
            numeric = false;
            key.push(c.to_ascii_lowercase());
        }
    }
    key.replace("(#-#)", "#").replace("(-#-#)", "#")
}
fn requirements(line: &str) -> Option<(i32, [Option<i32>; 3])> {
    let mut words = line.split_whitespace();
    let level = words.next()?.trim_end_matches(',').parse().ok()?;
    let mut attributes = [None; 3];
    let mut value = None;
    for word in words {
        if let Ok(n) = word.parse::<i32>() {
            value = Some(n);
        } else if let Some(i) = ["Str", "Dex", "Int"]
            .iter()
            .position(|name| word.starts_with(name))
        {
            attributes[i] = value.take();
        }
    }
    Some((level, attributes))
}
pub(super) fn select_base<'a, T>(
    bases: &'a [Base<T>],
    raw: &str,
    tie: impl Fn(&T) -> i32,
) -> Option<&'a Base<T>> {
    if let [base] = bases {
        return Some(base);
    }
    let mut level = None;
    let mut attributes = [None; 3];
    let mut implicits = Vec::new();
    for line in raw.lines().map(str::trim) {
        if let Some(id) = line.strip_prefix("Base Type Id: ")
            && let Some(base) = bases.iter().find(|b| b.id == id)
        {
            return Some(base);
        }
        if let Some(req) = [
            "Requires Level ",
            "Requires: Level ",
            "LevelReq: ",
            "Requires Level: ",
            "Level: ",
        ]
        .iter()
        .find_map(|prefix| line.strip_prefix(prefix))
            && let Some((n, attrs)) = requirements(req)
        {
            level = Some(n);
            if attrs.iter().any(Option::is_some) {
                attributes = attrs;
            }
        }
        implicits.push(implicit_key(line));
    }
    bases.iter().min_by_key(|b| {
        let mut score = b
            .implicits
            .lines()
            .map(|s| {
                if implicits.contains(&implicit_key(s)) {
                    1
                } else {
                    -1
                }
            })
            .sum::<i32>();
        if let Some(l) = level {
            score += i32::from(l == b.level) - i32::from(l < b.level);
        }
        for (actual, want) in b.attributes.iter().zip(attributes) {
            if let Some(v) = want {
                score += if v == *actual { 1 } else { -1 };
            }
        }
        (-score, -tie(&b.data), b.hidden, b.level, &b.id)
    })
}
pub(super) fn armour(raw: &str) -> Option<&'static Armour> {
    select_base(game().armour.get(item_base(raw))?, raw, |_| 0).map(|base| &base.data)
}
