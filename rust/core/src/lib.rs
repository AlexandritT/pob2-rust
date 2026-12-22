//! Platform-independent planner. Only the host build script reads the upstream files.
mod calc;
mod character;
pub use character::CharacterImport;
mod conditions;
mod skill_types;
pub use conditions::CONDITIONS;
mod document;
mod tree;
pub use calc::{
    ActionRoll, AilmentDefence, AilmentEffect, Ailments, AncestralBoost, Area, AttackHit,
    Attrition, Burst, Chains, Chance, CharmUse, Costs, Crossbow, CurseCast, DamageOverTime,
    DamageSummary, Decay, Defence, DurationModifiers, Empowerment, EnergyTrigger, FlaskStats,
    FullDps, HandHit, HitBreakdown, IncomingDot, IncomingHit, LoadAction, Loot, Minion,
    PeriodicDamage, Placement, PreventionRecovery, Projectiles, RESOURCES, Rage, Recoup, Recovery,
    Regeneration, Remnant, Reservation, ScavengedPlating, Seals, SeismicTiming, SelfDefences,
    SpellDot, SpellHit, Stats, Totem, Trigger, Trinity, UtilityCast, WarcryTiming, WeaponRoll,
};
pub use document::{EnemyHitInput, GemInstance, Item, Skill};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, OnceLock},
};
pub use tree::{Change, PassivePoints, Plan};
pub const CHARGE_NAMES: [&str; 3] = ["Power", "Frenzy", "Endurance"];
use xmltree::Element;

pub type Id = u32;

#[derive(Deserialize)]
pub struct Class {
    pub id: Id,
    pub name: String,
    pub attributes: [i32; 3],
    pub start: Id,
    pub ascendancies: Vec<Ascendancy>,
}
#[derive(Deserialize)]
pub struct Ascendancy {
    pub id: String,
    pub name: String,
    base: Option<String>,
}
#[derive(Deserialize)]
pub struct Effect {
    pub name: String,
    pub stats: Vec<String>,
    pub icon: Option<[u32; 4]>,
}
#[derive(Deserialize, Debug, PartialEq, Eq, Copy, Clone)]
pub enum Kind {
    Start,
    Quest,
    Attribute,
    Normal,
    Notable,
    Keystone,
    Socket,
}
#[derive(Deserialize)]
pub struct Node {
    pub id: Id,
    pub pos: [f32; 2],
    pub kind: Kind,
    apply_to_armour: bool,
    free: bool,
    pub ascendancy: Option<String>,
    pub links: Vec<Id>,
    /// Signed radii for directed orbit connectors in the tree data.
    pub curves: Vec<(Id, f32)>,
    effect: Effect,
    options: BTreeMap<String, Effect>,
    /// In PoB's display order. The first effect is the default allocation.
    pub variants: Vec<(Id, Effect)>,
    /// Parent node and required effect. No effect denotes a preview only.
    pub requires_variant: Option<(Id, Option<Id>)>,
    /// All listed passives must already be allocated to enter this node.
    pub prerequisites: Vec<Id>,
}
impl Node {
    pub fn base_name(&self) -> &str {
        &self.effect.name
    }
}
#[derive(Deserialize)]
pub struct Gem {
    base_name: Option<String>,
    pub id: String,
    pub name: String,
    pub variant: String,
    pub skill: String,
    pub level: u32,
    pub tags: String,
    keywords: Vec<String>,
    requirements: [i32; 3],
    pub kind: String,
}
#[derive(Deserialize)]
pub struct Quest {
    pub key: String,
    pub label: String,
    pub stat: String,
}
#[derive(Deserialize)]
struct Augment {
    kind: String,
    stats: Vec<(u32, bool, String)>,
}
#[derive(Deserialize)]
struct ItemBase {
    name: String,
    kind: String,
    subtype: String,
    augment_group: String,
    free_grants: bool,
    quality: Option<u32>,
    attributes: [i32; 3],
    consumable: Option<Consumable>,
}
#[derive(Deserialize)]
struct Consumable {
    charges: f64,
    used: f64,
    trigger: Option<String>,
    duration: f64,
    amount: f64,
    buff: Vec<String>,
}
#[derive(Deserialize)]
pub struct Game {
    timeless: calc::Timeless,
    mod_precision: HashMap<String, HashMap<String, i32>>,
    pub version: String,
    target: String,
    pub classes: Vec<Class>,
    pub nodes: Vec<Node>,
    pub gems: Vec<Gem>,
    pub uniques: Vec<String>,
    legacies: HashMap<String, Vec<calc::EffectMod>>,
    catalysts: HashMap<String, Vec<String>>,
    roll_units: HashMap<String, Vec<(u16, u16, bool)>>,
    item_bases: HashMap<String, ItemBase>,
    augments: HashMap<String, HashMap<String, Augment>>,
    pub quests: Vec<Quest>,
    progression: Vec<(u32, u32)>,
    pub slots: Vec<String>,
    inventory: BTreeMap<String, (String, u32)>,
    jewel_slots: Vec<Id>,
    resist_max: i32,
    life_per_level: i32,
    mana_per_level: i32,
    armour: HashMap<String, Vec<calc::Base<calc::Armour>>>,
    defence: calc::Rules,
    base_evasion: i32,
    dex_accuracy: f64,
    mana_regen: f64,
    es_recharge: f64,
    monster_life: Vec<f64>,
    leech_resistance: Vec<f64>,
    leech_cap: f64,
    inevitable_crit_penalty: f64,
    crit_bonus: f64,
    cull: [f64; 3],
    skills: calc::Skills,
    enemies: calc::Enemies,
    ailments: calc::AilmentRules,
    mods: HashMap<String, Vec<calc::EffectMod>>,
    rolls: HashMap<String, Vec<calc::EffectMod>>,
    #[serde(skip)]
    index: HashMap<Id, usize>,
    #[serde(skip)]
    keystones: HashMap<String, Id>,
    #[serde(skip)]
    notables: HashMap<String, Id>,
    item_variants: HashMap<String, (String, String)>,
    tree_grants: HashMap<String, usize>,
    crit_triggers: HashMap<String, String>,
    named_keystones: Vec<String>,
    #[serde(skip)]
    gem_index: HashMap<String, usize>,
}

pub fn game() -> &'static Game {
    static GAME: OnceLock<Game> = OnceLock::new();
    GAME.get_or_init(|| {
        let mut g: Game =
            serde_json::from_slice(include_bytes!(concat!(env!("OUT_DIR"), "/game.json")))
                .expect("compiled game data");
        g.index_modifiers();
        g.gem_index = g
            .gems
            .iter()
            .enumerate()
            .map(|(i, gem)| (gem.id.clone(), i))
            .collect();
        let mut edges = vec![];
        for (i, node) in g.nodes.iter().enumerate() {
            if node.kind == Kind::Keystone && g.named_keystones.contains(&node.effect.name) {
                g.keystones
                    .insert(node.effect.name.to_ascii_lowercase(), node.id);
            }
            if node.kind == Kind::Notable && node.ascendancy.is_none() && node.variants.is_empty() {
                g.notables.insert(node.effect.name.clone(), node.id);
            }
            assert!(g.index.insert(node.id, i).is_none());
            edges.extend(node.links.iter().map(|&other| (node.id, other)));
        }
        for (a, b) in edges {
            g.nodes[g.index[&b]].links.push(a);
        }
        for n in &mut g.nodes {
            n.links.sort_unstable();
            n.links.dedup();
        }
        g
    })
}
impl Game {
    pub fn node(&self, id: Id) -> Option<&Node> {
        self.index.get(&id).map(|&i| &self.nodes[i])
    }
}

#[derive(Clone, PartialEq)]
pub struct Build {
    pub plan: Plan,
    level: u8,
    pub notes: String,
    // Retain untouched sections and inactive sets when editing an imported build.
    doc: Arc<Element>,
    original: Option<Plan>,
    // Only set on a calculation snapshot. Never serialized into the gem.
    skill_quality_bonus: i32,
    late_charge_quality: u8,
    // Ancestors of this calculation snapshot, as in Calcs.limitedSkills.
    trigger_path: Vec<usize>,
}
impl Default for Build {
    fn default() -> Self {
        let xml = br#"<PathOfBuilding2>
            <Build viewMode="TREE" mainSocketGroup="1"/>
            <Tree activeSpec="1"><Spec/></Tree>
            <Skills activeSkillSet="1"><SkillSet id="1"/></Skills>
            <Items activeItemSet="1" weaponSet="1"><ItemSet id="1" weaponSet="1"/></Items>
            <Config activeConfigSet="1"><ConfigSet id="1"/></Config>
        </PathOfBuilding2>"#;
        Self {
            plan: Plan::new(2).expect("Ranger"),
            level: 1,
            notes: String::new(),
            doc: Arc::new(Element::parse(xml.as_slice()).unwrap()),
            original: None,
            skill_quality_bonus: 0,
            late_charge_quality: 0,
            trigger_path: Vec::new(),
        }
    }
}
impl Build {
    pub fn level(&self) -> u8 {
        self.level
    }
    pub fn set_level(&mut self, level: u8) {
        self.level = level.clamp(1, 100);
        self.sync_tree_skills();
    }
}
