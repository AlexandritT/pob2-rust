use super::*;
use std::collections::{BTreeSet, VecDeque};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Plan {
    class: Id,
    ascendancy: usize,
    pub(crate) tree_rewards: bool,
    pub(crate) weapon_sets: BTreeMap<Id, u8>,
    pub(crate) nodes: BTreeSet<Id>,
    pub(crate) variants: BTreeMap<Id, Id>,
    pub(crate) attributes: BTreeMap<Id, u8>,
}
#[derive(Debug, PartialEq)]
pub enum Change {
    Allocate(Vec<Id>),
    Refund(Vec<Id>),
}

#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
pub struct PassivePoints {
    pub used: u32,
    pub ascendancy: u32,
    pub sockets: u32,
    pub sets: [u32; 3],
    pub extra: u32,
    pub converted: u32,
    pub weapon_bonus: u32,
}

impl PassivePoints {
    pub fn maximum(self) -> u32 {
        99 + game().progression.last().unwrap().1 + self.extra
    }
    pub fn set_maximum(self) -> u32 {
        // PoB reports WeaponSetPassivePoints separately. Only converted
        // points raise the per-set limit in EstimatePlayerProgress.
        game().progression.last().unwrap().1 + self.converted
    }
    pub fn required_level(self) -> u32 {
        let acts = &game().progression;
        for (i, &(start, rewards)) in acts.iter().enumerate() {
            let level = (self.used + 1)
                .saturating_sub(rewards + self.extra)
                .clamp(start, 100);
            if acts.get(i + 1).is_none_or(|&(next, _)| level <= next) {
                return level;
            }
        }
        unreachable!("the first act always exists")
    }
}

impl Plan {
    pub fn new(class: Id) -> Result<Self, String> {
        let c = game()
            .classes
            .iter()
            .find(|c| c.id == class)
            .ok_or("Unknown class")?;
        Ok(Self {
            class,
            ascendancy: 0,
            tree_rewards: false,
            weapon_sets: BTreeMap::new(),
            nodes: BTreeSet::from([c.start]),
            variants: BTreeMap::new(),
            attributes: BTreeMap::new(),
        })
    }
    pub fn class(&self) -> &'static Class {
        game().classes.iter().find(|c| c.id == self.class).unwrap()
    }
    pub fn ascendancy(&self) -> Option<&'static Ascendancy> {
        self.ascendancy
            .checked_sub(1)
            .map(|i| &self.class().ascendancies[i])
    }
    pub fn ascendancy_id(&self) -> usize {
        self.ascendancy
    }
    pub fn ascendancy_start(&self) -> Option<Id> {
        self.ascendancy()?;
        self.nodes.iter().copied().find(|&id| {
            game()
                .node(id)
                .is_some_and(|n| n.kind == Kind::Start && n.ascendancy.is_some())
        })
    }
    pub fn select_ascendancy(&mut self, id: usize) -> Result<(), String> {
        if id == self.ascendancy {
            return Ok(());
        }
        if id > self.class().ascendancies.len() {
            return Err("Unknown ascendancy".into());
        }
        let mut next = self.clone();
        next.ascendancy = id;
        for id in self
            .allocated()
            .filter(|&id| game().node(id).unwrap().ascendancy.is_some())
        {
            next.remove(id);
        }
        if id != 0 {
            let start = game()
                .nodes
                .iter()
                .find(|n| n.kind == Kind::Start && n.ascendancy.is_some() && next.visible(n))
                .ok_or("Missing ascendancy start")?;
            next.nodes.insert(start.id);
        }
        // Changing away from Oracle can also remove routes in the main tree.
        next.prune();
        *self = next;
        Ok(())
    }
    pub fn variant(&self, id: Id) -> Option<Id> {
        self.variants.get(&id).copied()
    }

    /// Choosing a different Warband refunds only the dependent branch.
    pub fn choose_variant(&mut self, id: Id, effect: Id) -> Result<(), String> {
        if !self.contains(id)
            || !game()
                .node(id)
                .is_some_and(|n| n.variants.iter().any(|v| v.0 == effect))
        {
            return Err(format!(
                "Unknown or unallocated passive choice {id}/{effect}"
            ));
        }
        if self.variants.insert(id, effect) != Some(effect) {
            self.nodes.retain(|&node| {
                let requirement = game().node(node).and_then(|n| n.requires_variant);
                match requirement {
                    Some((parent, required)) if parent == id => required == Some(effect),
                    _ => true,
                }
            });
        }
        Ok(())
    }

    /// Legacy links may identify the Warband only by an allocated child.
    pub(crate) fn restore_variants(&mut self) -> Result<(), String> {
        for &id in &self.nodes {
            if game().node(id).is_some_and(|n| n.kind == Kind::Quest) {
                self.tree_rewards = true;
            }
            if let Some((parent, Some(effect))) = game().node(id).and_then(|n| n.requires_variant)
                && self.contains(parent)
                && *self.variants.entry(parent).or_insert(effect) != effect
            {
                return Err(format!(
                    "Passive {id} conflicts with the choice on {parent}"
                ));
            }
        }
        for (&node, &effect) in &self.variants {
            if !self.contains(node)
                || !game()
                    .node(node)
                    .is_some_and(|n| n.variants.iter().any(|v| v.0 == effect))
            {
                return Err(format!("Invalid passive choice {node}/{effect}"));
            }
        }
        Ok(())
    }

    /// Older 1.0 builds use Configuration rewards instead of detached nodes.
    pub fn uses_tree_rewards(&self) -> bool {
        self.tree_rewards
    }
    pub fn visible(&self, n: &Node) -> bool {
        if n.kind == Kind::Quest {
            return self.tree_rewards;
        }
        if !n.prerequisites.iter().all(|&id| self.contains(id)) {
            return false;
        }
        if let Some((parent, required)) = n.requires_variant
            && self.variant(parent) != required
        {
            return false;
        }
        match &n.ascendancy {
            None => n.kind != Kind::Start || self.class().start == n.id,
            Some(name) => self
                .ascendancy()
                .is_some_and(|a| &a.name == name || a.base.as_ref() == Some(name)),
        }
    }
    pub fn effect<'a>(&self, n: &'a Node) -> &'a Effect {
        if !n.variants.is_empty()
            && let Some(selected) = self.variant(n.id)
            && let Some((_, effect)) = n.variants.iter().find(|v| v.0 == selected)
        {
            return effect;
        }
        if let Some(a) = self.attributes.get(&n.id) {
            return &n.options[&a.to_string()];
        }
        n.options
            .get(&self.class().name)
            .or_else(|| self.ascendancy().and_then(|a| n.options.get(&a.name)))
            .unwrap_or(&n.effect)
    }
    pub fn search(&self, query: &str) -> Vec<Id> {
        let lower = query.to_lowercase();
        let words: Vec<_> = lower
            .split('"')
            .enumerate()
            .flat_map(|(i, s)| {
                if i % 2 == 0 {
                    s.split_whitespace().collect()
                } else {
                    vec![s]
                }
            })
            .filter(|w| !w.is_empty())
            .collect();
        if words.is_empty() {
            return vec![];
        }
        let mut results: Vec<_> = game()
            .nodes
            .iter()
            .filter(|n| self.visible(n) && n.kind != Kind::Start)
            .filter(|n| {
                let e = self.effect(n);
                let mut text = format!("{} {}", e.name, e.stats.join(" ")).to_lowercase();
                if !n.variants.is_empty() {
                    text.push(' ');
                    text.push_str(&n.base_name().to_lowercase());
                    for (_, option) in &n.variants {
                        text.push(' ');
                        text.push_str(&option.name.to_lowercase());
                    }
                }
                words.iter().all(|w| text.contains(w))
            })
            .collect();
        results.sort_by_key(|n| (!self.effect(n).name.to_lowercase().contains(&lower), n.id));
        results.into_iter().map(|n| n.id).collect()
    }
    pub fn allocated(&self) -> impl Iterator<Item = Id> + '_ {
        self.nodes.iter().copied()
    }
    pub fn contains(&self, id: Id) -> bool {
        self.nodes.contains(&id)
    }
    /// Zero denotes a passive shared by all weapon sets.
    pub fn allocation_mode(&self, id: Id) -> u8 {
        self.weapon_sets.get(&id).copied().unwrap_or(0)
    }
    pub(crate) fn active_in(&self, id: Id, set: u8) -> bool {
        self.weapon_sets
            .get(&id)
            .is_none_or(|&assigned| assigned == set)
    }
    fn eligible(node: &Node, set: u8) -> bool {
        if matches!(node.requires_variant, Some((_, None))) {
            return false;
        }
        set == 0
            || (set <= 3
                && node.ascendancy.is_none()
                && !matches!(
                    node.kind,
                    Kind::Start | Kind::Keystone | Kind::Socket | Kind::Quest
                ))
    }
    pub fn points(&self) -> (usize, usize) {
        let p = self.point_usage();
        (p.used as usize, p.ascendancy as usize)
    }
    pub(crate) fn point_usage(&self) -> PassivePoints {
        let mut p = PassivePoints::default();
        for id in self.allocated() {
            let n = game().node(id).unwrap();
            if let set @ 1..=3 = self.allocation_mode(id) {
                p.sets[usize::from(set - 1)] += 1;
            }
            if n.kind == Kind::Start || n.free {
                continue;
            }
            p.sockets += u32::from(n.kind == Kind::Socket);
            if n.ascendancy.is_some() {
                p.ascendancy += 1;
            } else {
                p.used += 1;
            }
        }
        // Points allocated in different sets can be spent again in each.
        p.used -= p.sets.iter().sum::<u32>() - p.sets.into_iter().max().unwrap();
        p
    }
    // A target starts a multi-source BFS from the allocation. Without a target,
    // traverse allocated nodes from the roots to check connectivity.
    // Shared routes may cross sockets. Weapon-set routes may use an existing
    // shared socket, but eligible() prevents them from buying a new one.
    fn walk(&self, target: Option<Id>, set: u8) -> HashMap<Id, Id> {
        let mut seen = HashMap::new();
        let mut queue = VecDeque::new();
        for id in self.allocated() {
            if self.active_in(id, set)
                && (target.is_some()
                    || matches!(game().node(id).unwrap().kind, Kind::Start | Kind::Quest))
            {
                seen.insert(id, id);
                queue.push_back(id);
            }
        }
        while let Some(id) = queue.pop_front() {
            let n = game().node(id).unwrap();
            for &next in &n.links {
                if seen.contains_key(&next)
                    || !self.active_in(next, set)
                    || (target.is_none() && !self.contains(next))
                {
                    continue;
                }
                let other = game().node(next).unwrap();
                if other.kind == Kind::Start
                    || other.ascendancy != n.ascendancy
                    || !self.visible(other)
                    || (target.is_some() && !self.contains(next) && !Self::eligible(other, set))
                {
                    continue;
                }
                seen.insert(next, id);
                if Some(next) == target {
                    return seen;
                }
                queue.push_back(next);
            }
        }
        seen
    }
    // A shared node must have a shared path to a start. A weapon-specific
    // branch can also use passives from that same weapon set.
    fn disconnected(&self) -> Vec<Id> {
        let mut lost = Vec::new();
        for set in 0..=3 {
            if set != 0 && !self.weapon_sets.values().any(|&s| s == set) {
                continue;
            }
            let connected = self.walk(None, set);
            lost.extend(
                self.allocated()
                    .filter(|&id| self.allocation_mode(id) == set && !connected.contains_key(&id)),
            );
        }
        lost
    }
    fn remove(&mut self, id: Id) {
        self.nodes.remove(&id);
        self.weapon_sets.remove(&id);
        self.attributes.remove(&id);
        self.variants.remove(&id);
    }
    fn prune(&mut self) {
        // A lost connector may itself have unlocked another branch.
        loop {
            let lost = self.disconnected();
            if lost.is_empty() {
                break;
            }
            for id in lost {
                self.remove(id);
            }
        }
    }
    pub fn preview(&self, id: Id) -> Option<Change> {
        self.preview_in(id, 0)
    }
    pub fn preview_in(&self, id: Id, set: u8) -> Option<Change> {
        let n = game().node(id)?;
        if n.kind == Kind::Start || !self.visible(n) {
            return None;
        }
        if self.contains(id) {
            let mut next = self.clone();
            next.remove(id);
            next.prune();
            return Some(Change::Refund(
                self.nodes.difference(&next.nodes).copied().collect(),
            ));
        }
        if !Self::eligible(n, set) {
            return None;
        }
        if n.kind == Kind::Quest {
            return Some(Change::Allocate(vec![id]));
        }
        let parent = self.walk(Some(id), set);
        let mut path = vec![];
        let mut cur = id;
        while !self.contains(cur) {
            path.push(cur);
            cur = *parent.get(&cur)?;
        }
        path.reverse();
        Some(Change::Allocate(path))
    }
    pub fn toggle(&mut self, id: Id, attribute: u8) -> Result<(), String> {
        self.toggle_in(id, attribute, 0)
    }
    pub fn toggle_in(&mut self, id: Id, attribute: u8, set: u8) -> Result<(), String> {
        match self.preview_in(id, set).ok_or("No route from this class")? {
            Change::Refund(nodes) => {
                for id in nodes {
                    self.remove(id);
                }
            }
            Change::Allocate(nodes) => {
                if !(1..=3).contains(&attribute) {
                    return Err("Unknown attribute".into());
                }
                for id in nodes {
                    self.nodes.insert(id);
                    if set != 0 {
                        self.weapon_sets.insert(id, set);
                    }
                    let node = game().node(id).unwrap();
                    if let Some((effect, _)) = node.variants.first() {
                        self.variants.insert(id, *effect);
                    }
                    if node.kind == Kind::Attribute {
                        self.attributes.insert(id, attribute);
                    }
                }
            }
        }
        Ok(())
    }
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.allocated().any(|id| {
            !game()
                .node(id)
                .is_some_and(|n| self.visible(n) && Self::eligible(n, 0))
        }) {
            return Err("Unknown or incompatible passive node".into());
        }
        if self
            .weapon_sets
            .iter()
            .any(|(&id, &set)| !self.contains(id) || !Self::eligible(game().node(id).unwrap(), set))
        {
            return Err("Invalid weapon-set passive allocation".into());
        }
        if !self.disconnected().is_empty() {
            return Err(
                "This build needs special passive connections that Rust cannot edit yet".into(),
            );
        }
        Ok(())
    }
}
