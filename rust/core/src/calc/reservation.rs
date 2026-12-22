// CalcDefence calculates each group's flat reservation independently, then
// sums percentage reservations before rounding up against maximum life.
mod buffs;
use super::*;
use crate::document::{attr, children};

#[derive(Deserialize)]
pub(super) struct Rules {
    effects: HashMap<String, SkillEffect>,
    sorcery_ward: [f64; 2],
    trinity: TrinityRules,
    regulation: ChargeRegulation,
    leyline_drain: Vec<f64>,
    berserk: Berserk,
    plating: PlatingRules,
    sacrifice: Sacrifice,
    attrition: AttritionRules,
    wind_dancer: [f64; 2],
    plague: PlagueBearer,
    frenzy: CombatFrenzy,
    magma: [f64; 3],
    boon: [f64; 2],
    motes: HashMap<String, (usize, f64, f64)>,
    active: HashMap<String, Active>,
    remnants: HashMap<String, RemnantData>,
    supports: HashMap<String, Support>,
    curses: Vec<String>,
    magnitude: Vec<f64>,
    marks: HashMap<String, Curse>,
    curse_stats: HashMap<String, Curse>,
    curse_support: f64,
    priority: HashMap<String, i32>,
}
#[derive(Deserialize)]
struct PlagueBearer {
    capacity: Vec<f64>,
    threshold: u32,
    quality: f64,
}
#[derive(Deserialize)]
struct CombatFrenzy {
    cooldown: Vec<f64>,
    div: f64,
    quality: f64,
}
#[derive(Deserialize)]
struct AttritionRules {
    div: u32,
    hit: f64,
    max: Vec<f64>,
    cull: Vec<f64>,
    quality: f64,
}
#[derive(Debug, PartialEq)]
pub struct Attrition {
    pub eligible: bool,
    pub damage: f64,
    pub cull_seconds: f64,
    pub culling: bool,
}
// Resolve the source once per group. A support can modify a persistent
// skill even when another action is selected, without changing saved gems.
#[derive(Clone, Copy)]
struct BuffSource<'a> {
    id: &'a str,
    level: i64,
    quality: f64,
}

impl<'a> BuffSource<'a> {
    fn read(b: &Build, out: &Stats, group: &xmltree::Element, gem: &'a xmltree::Element) -> Self {
        let id = attr(gem, "skillId");
        let (level, quality) = game().skills.link_properties(group, id);
        Self {
            id,
            level: gem_level(gem, out).saturating_add(level as i64),
            quality: f64::from(b.gem_quality(gem).saturating_add_signed(quality)),
        }
    }
}

impl AttritionRules {
    fn apply(&self, b: &Build, gem: BuffSource<'_>, out: &mut Stats, effect: f64) {
        let level = gem.level.clamp(1, self.max.len() as i64) as usize - 1;
        let eligible = b.enemy() != "None" || b.condition("EnemyRareOrUnique");
        let seconds = b.skill_counter("enemyMultiplierEnemyPresenceSeconds");
        let cull_seconds = scaled(
            self.cull[level] + (gem.quality * self.quality).trunc(),
            effect,
        );
        // PoB caps total hit damage after counting complete time intervals.
        // Presence radius has already been resolved before these buffs.
        let damage = if eligible {
            (f64::from(seconds / self.div) * scaled(self.hit, effect))
                .min(scaled(self.max[level], effect))
        } else {
            0.
        };
        let buff = out.attrition.get_or_insert(Attrition {
            eligible,
            damage,
            cull_seconds,
            culling: false,
        });
        buff.damage = buff.damage.max(damage);
        buff.cull_seconds = buff.cull_seconds.min(cull_seconds);
        buff.culling = eligible && f64::from(seconds) >= buff.cull_seconds;
    }
}
#[derive(Deserialize)]
struct Sacrifice {
    revival: Vec<f64>,
    quality: f64,
    life: f64,
}
#[derive(Deserialize)]
struct PlatingRules {
    limit: f64,
    armour: f64,
    quality: f64,
    min: Vec<f64>,
    max: Vec<f64>,
}

#[derive(Default, Debug, PartialEq)]
pub struct ScavengedPlating {
    pub stacks: f64,
    pub limit: f64,
    pub armour: f64,
    pub thorns: [f64; 2],
}

impl PlatingRules {
    fn apply(&self, b: &Build, gem: BuffSource<'_>, out: &mut Stats, effect: f64, advanced: bool) {
        let level = gem.level.clamp(1, self.min.len() as i64) as usize - 1;
        let bonus = if advanced {
            (gem.quality * self.quality).trunc()
        } else {
            0.
        };
        let buff = out.scavenged_plating.get_or_insert_default();
        // Buff effect scales both the cap and each per-stack modifier separately.
        buff.limit = scaled(self.limit, effect);
        buff.stacks = f64::from(b.skill_counter("scavengedPlatingStacks")).min(buff.limit);
        buff.armour = buff
            .armour
            .max(scaled(self.armour + bonus, effect) * buff.stacks);
        for (total, value) in buff
            .thorns
            .iter_mut()
            .zip([self.min[level], self.max[level]])
        {
            *total = total.max(scaled(value, effect) * buff.stacks);
        }
    }
}

#[derive(Deserialize)]
struct Berserk {
    rage_effect: Vec<f64>,
    quality: f64,
    maximum: f64,
    loss: f64,
}
#[derive(Deserialize)]
struct ChargeRegulation {
    speed: Vec<f64>,
    defences: Vec<f64>,
    damage_per_charge: f64,
}
#[derive(Deserialize)]
struct TrinityRules {
    damage: Vec<f64>,
    div: u32,
    threshold: u32,
    speed: f64,
    conversion: f64,
}

#[derive(Default, Debug, PartialEq)]
pub struct Trinity {
    pub damage: f64,
    pub speed: f64,
    pub conversion: f64,
}

#[derive(Deserialize)]
struct Curse {
    #[serde(default)]
    expiration: Option<Vec<f64>>,
    #[serde(default)]
    gain: f64,
    #[serde(default)]
    gain_quality: f64,
    #[serde(default)]
    enemy_damage: f64,
    name: String,
    levels: Vec<f64>,
    quality: f64,
}
#[derive(Deserialize)]
pub(super) struct Aura {
    stat: String,
    values: Vec<f64>,
    quality: f64,
}
#[derive(Deserialize)]
struct RemnantData {
    values: Vec<f64>,
    quality: f64,
    flame: Option<[f64; 3]>,
}
#[derive(Debug, Default, PartialEq)]
pub struct Remnant {
    pub effect: f64,
    pub allies: bool,
    pub life: Option<f64>,
    pub mana: Option<f64>,
    pub flames: Option<[f64; 3]>,
}
#[derive(Deserialize)]
struct Archmage {
    cost: Vec<f64>,
    gain: f64,
}
#[derive(Deserialize)]
struct Banner {
    action: String,
    effects: Vec<BannerEffect>,
}
#[derive(Deserialize)]
struct BannerEffect {
    modifier: EffectMod,
    levels: Vec<f64>,
}
#[derive(Deserialize)]
struct Active {
    alt_buff: Option<(String, f64)>,
    charge_quality: f64,
    requires_shield: bool,
    banner: Option<Banner>,
    reserved: bool,
    stored: Option<Vec<Option<u32>>>,
    weapons: Vec<String>,
    archmage: Option<Archmage>,
    aura: Option<Aura>,
    flat: Vec<f64>,
    mana: Option<Vec<[f64; 2]>>,
    multiple: bool,
    skill_types: Vec<u32>,
    totem: bool,
    rage: Option<(Vec<f64>, f64, f64)>,
    free: f64,
    per_curse: f64,
    efficiency: [f64; 2],
    spirit_efficiency: [f64; 2],
}
fn buff_effect(mods: &Mods) -> f64 {
    mods.combined(&["BuffEffect", "BuffEffectOnSelf"]).factor() * mods.get("Magnitude").factor()
}

// Shared buffs and debuffs come from enabled groups, even when their
// source isn't selected. Repeated copies provide the strongest effect.
pub(super) fn global_quality(b: &Build, items: &[Item], mods: &mut Mods) {
    let rules = &game().skills;
    let advanced = b.plan.contains(14429);
    let bow = items
        .iter()
        .any(|item| item.in_weapon_slot("Weapon 1", "Bow"));
    if !advanced && !bow {
        return;
    }
    let mut strongest = HashMap::<&str, f64>::new();
    for group in b.active_groups() {
        let Some(gem) = rules
            .source_gem(group)
            .filter(|g| attr(g, "enabled") != "false")
        else {
            continue;
        };
        let id = attr(gem, "skillId");
        let Some((key, rate)) = rules.global_quality.get(id) else {
            continue;
        };
        if key == "FrozenEnemyTaken" && !b.condition("EnemyFrozen") {
            continue;
        }
        let weapons = rules
            .reservations
            .active
            .get(id)
            .map(|rule| rule.weapons.as_slice())
            .or_else(|| game().attack_weapons(id));
        if let Some(weapons) = weapons
            && !weapons.is_empty()
            && !weapons.iter().any(|kind| {
                items
                    .iter()
                    .any(|item| item.in_weapon_slot("Weapon 1", kind))
            })
        {
            continue;
        }
        let quality = f64::from(
            b.gem_quality(gem)
                .saturating_add_signed(rules.link_properties(group, id).1),
        );
        if id == "ElectrocutingArrowPlayer" {
            let [base, bonus] = rules.arrow_gain;
            let gain = strongest.entry("DamageGainAsLightning").or_default();
            *gain = gain.max(base + (bonus * quality).trunc());
        }
        if !advanced {
            continue;
        }
        let value = (rate * quality).trunc();
        let entry = strongest.entry(key).or_default();
        *entry = entry.max(value);
    }
    let effect = buff_effect(mods);
    for (key, amount) in strongest {
        if key == "DamageGainAsLightning" {
            mods.add_flat(key, scaled(amount, effect));
        } else if matches!(key, "ElectrocutingArrowTaken" | "FrozenEnemyTaken") {
            mods.add_flat("EnemyQualityDamageTaken", amount);
        } else {
            mods.0.entry(key).or_default().inc += scaled(amount, effect);
        }
    }
}
/// A weapon mismatch disables the hit and its gem modifiers. The
/// reservation itself still applies to the character.
pub(super) fn selected_quality(
    b: &Build,
    items: &[Item],
    shield: bool,
) -> Option<Result<f64, &'static str>> {
    let (gems, _) = b.group_gems(b.main_skill())?;
    let gem = *gems.first()?;
    if attr(gem, "enabled") == "false" {
        return None;
    }
    if let Some(rule) = game().skills.reservations.active.get(attr(gem, "skillId")) {
        if rule.requires_shield && !shield {
            return Some(Err("This skill requires a shield."));
        }
        let weapon = items
            .iter()
            .find(|i| i.slot.as_ref().is_some_and(|s| s.starts_with("Weapon 1")))
            .and_then(|i| attacks::equipped_weapon(&i.raw));
        let kind = weapon.map_or("Unarmed", |w| w.kind.as_str());
        if !rule.weapons.is_empty() && !rule.weapons.iter().any(|s| s == kind) {
            return Some(Err("The equipped weapon cannot use this skill."));
        }
    }
    Some(Ok(f64::from(b.gem_quality(gem))))
}

#[derive(Deserialize)]
pub(super) struct Support {
    exposure_per_armour: Option<[f64; 3]>,
    plating: HashMap<String, f64>,
    pub family: String,
    remnant_effect: f64,
    selfless: bool,
    minion_link: bool,
    pub minion_level: i64,
    pub grants_rage: bool,
    pub below_max_speed: f64,
    pub minion_life: f64,
    pub mana: f64,
    pub elemental_resist: f64,
    pub command_damage: f64,
    pub damage_per_undead_type: f64,
    pub non_command_damage: f64,
    pub fire_resist: f64,
    pub fire_degen: f64,
    pub instability: f64,
    omission: Option<String>,
    pub command_recovery: f64,
    redirect: f64,
    pub minion_damage: f64,
    eligible: Vec<String>,
    flat: f64,
    multiplier: f64,
    convert: f64,
    linked_buff: Option<(buffs::Linked, f64)>,
    pub linked_quality: i32,
    pub companion_ratings: [f64; 2],
}
#[derive(Debug, PartialEq, Default)]
pub struct Reservation {
    pub reserved: i32,
    pub available: i32,
    pub percent: f64,
    pub available_percent: f64,
}
impl Rules {
    pub(super) fn banner_link(&self, source: &str, key: &str) -> bool {
        self.active.get(source).is_some_and(|s| s.banner.is_some())
            && self.supports.get(key).is_some_and(|s| {
                (s.exposure_per_armour.is_some() || !s.plating.is_empty())
                    && s.eligible.iter().any(|id| id == source)
            })
    }
    pub(super) fn minion_link(&self, id: &str, active: &str) -> Option<&Support> {
        self.supports.get(id).filter(|s| {
            s.minion_link
                && s.eligible
                    .binary_search_by(|k| k.as_str().cmp(active))
                    .is_ok()
        })
    }
}
pub(super) fn low_threshold(mods: &Mods, key: &str) -> f64 {
    let threshold = mods.get(key).flat;
    if threshold > 0. {
        threshold
    } else {
        game().defence.low_pool_threshold
    }
}

impl Reservation {
    pub(super) fn low(&self, maximum: i32, threshold: f64) -> bool {
        maximum > 0 && f64::from(self.available) / f64::from(maximum) <= threshold
    }

    fn from_amount(amount: f64, maximum: i32) -> Self {
        let amount = amount as i32;
        let available = maximum.saturating_sub(amount);
        // PoB omits percentages when a pool is disabled. Keep the absolute
        // deficit available to the UI without manufacturing NaN.
        if maximum == 0 {
            return Self {
                reserved: 0,
                available,
                percent: 0.,
                available_percent: 0.,
            };
        }
        Self {
            reserved: amount.min(maximum),
            available,
            percent: (f64::from(amount) / f64::from(maximum) * 100.).min(100.),
            available_percent: f64::from(available) / f64::from(maximum) * 100.,
        }
    }
}

pub(super) fn gem_level(link: &xmltree::Element, out: &Stats) -> i64 {
    uncorrupted_level(link, out).saturating_add(attr(link, "corruptLevel").parse().unwrap_or(0))
}
pub(super) fn uncorrupted_level(link: &xmltree::Element, out: &Stats) -> i64 {
    level_with_bonuses(link, out, attr(link, "level").parse::<i64>().unwrap_or(1))
}
fn level_with_bonuses(link: &xmltree::Element, out: &Stats, mut lv: i64) -> i64 {
    if let Some(gem) = game()
        .gem_index
        .get(attr(link, "gemId"))
        .map(|&i| &game().gems[i])
        .filter(|gem| gem.skill == attr(link, "skillId"))
    {
        for (_, line) in out.applied.iter().chain(&out.omitted) {
            if let Some(n) = gem.level_bonus(line, attr(link, "corrupted") == "true") {
                lv = lv.saturating_add(i64::from(n));
            }
        }
    }
    lv
}

pub(super) struct Grant {
    free: bool,
    pub(super) slot: String,
    pub(super) gem: &'static Gem,
    pub(super) aura: Option<&'static Aura>,
    level: usize,
}
impl Game {
    // Some grants use the gem's base type (Skeletal Warrior Minion).
    pub(crate) fn granted_gem(&self, name: &str) -> Option<&Gem> {
        self.gems.iter().find(|g| g.name == name).or_else(|| {
            self.gems.iter().find(|g| {
                g.base_name.as_deref() == Some(name)
                    && self.minion_actions(&g.skill).next().is_some()
            })
        })
    }
}
impl Grant {
    pub(super) fn parse(slot: &str, line: &str, base: &str) -> Option<Self> {
        // ModParser adds this triggered level-one curse with no supports.
        let grant = if line.eq_ignore_ascii_case("Curse Enemies with Enfeeble on Block") {
            "Level 1 Enfeeble"
        } else {
            line.strip_prefix("Grants Skill: ")?
        };
        let (level, name) = if let Some(s) = grant.strip_prefix("Level ") {
            let (n, name) = s.split_once(' ')?;
            (n.parse::<usize>().ok()?.checked_sub(1)?, name)
        } else if grant == "Pinnacle of Power" {
            (
                game().skills.utility["PinnacleOfPowerPlayer"].first - 1,
                grant,
            )
        } else {
            return None;
        };
        let gem = game().granted_gem(name)?;
        let aura = game()
            .skills
            .reservations
            .active
            .get(&gem.skill)
            .and_then(|s| s.aura.as_ref());
        let reservation = game()
            .skills
            .reservations
            .active
            .get(&gem.skill)
            .is_some_and(|r| {
                !r.flat.is_empty() && r.flat[0] > 0. && r.flat.first() == r.flat.last() && !r.totem
            });
        if aura.is_none()
            && !reservation
            && !game().skills.minions.limits.contains_key(&gem.skill)
            && game().minion_actions(&gem.skill).next().is_none()
            && !matches!(
                gem.skill.as_str(),
                "PinnacleOfPowerPlayer"
                    | "MalicePlayer"
                    | "SigilOfPowerPlayer"
                    | "EnfeeblePlayer"
                    | "RunicTemperingPlayer"
            )
        {
            return None;
        }
        Some(Self {
            free: game()
                .item_bases
                .get(base)
                .is_some_and(|base| base.free_grants),
            slot: slot.into(),
            gem,
            aura,
            level,
        })
    }
    // An item can grant several skills. Reuse a saved linked group when
    // present, or evaluate a temporary group without editing the build.
    fn granted_group(&self, b: &Build) -> Option<Element> {
        let skill = &self.gem.skill;
        if self.disabled(b) {
            return None;
        }
        let curse = skill == "EnfeeblePlayer";
        // PoB adds a socket group on save even for a non-reserving
        // summon. Count the item grant before the first save as well.
        if !curse
            && skill != "HyenaCacklePlayer"
            && !game().skills.minions.limits.contains_key(skill)
        {
            let rule = game().skills.reservations.active.get(skill)?;
            if rule.flat.first().copied().unwrap_or(0.) <= 0.
                || rule.flat.first() != rule.flat.last()
            {
                return None;
            }
        }
        let mut group = Element::new("Skill");
        group.attributes.insert("slot".into(), self.slot.clone());
        let mut main = Element::new("Gem");
        let level = (self.level + 1).to_string();
        for (key, value) in [
            ("skillId", skill.as_str()),
            ("nameSpec", self.gem.name.as_str()),
            ("level", level.as_str()),
        ] {
            main.attributes.insert(key.into(), value.into());
        }
        group.children.push(xmltree::XMLNode::Element(main));
        for source in b.active_groups().filter(|g| attr(g, "slot") == self.slot) {
            let mut gems = children(source, "Gem");
            let Some(gem) = gems.next() else {
                continue;
            };
            if attr(gem, "skillId") == skill {
                return None;
            }
            if !curse
                && attr(source, "source").is_empty()
                && game()
                    .skills
                    .reservations
                    .supports
                    .contains_key(attr(gem, "skillId"))
            {
                group.children.extend(
                    children(source, "Gem")
                        .cloned()
                        .map(xmltree::XMLNode::Element),
                );
            }
        }
        Some(group)
    }
    pub(super) fn disabled(&self, b: &Build) -> bool {
        b.socket_groups().any(|group| {
            attr(group, "slot") == self.slot
                && children(group, "Gem").next().is_some_and(|gem| {
                    attr(gem, "skillId") == self.gem.skill
                        && (attr(group, "enabled") == "false" || attr(gem, "enabled") == "false")
                })
        })
    }
    // CalcSetup:getGrantedSkillLevel checks the character and all three
    // requirements against each possible level of an item-granted skill.
    pub(super) fn level(&self, b: &Build, out: &Stats) -> usize {
        self.gem.granted_level(b, out, self.level + 1) - 1
    }
}

impl Gem {
    // CalcSetup passes no attribute database for grants from the tree.
    pub(crate) fn tree_level(&self, character_level: u8) -> usize {
        game().skills.gem_requirements[&self.skill]
            .iter()
            .take(self.level as usize)
            .rposition(|&level| level <= u32::from(character_level))
            .unwrap_or_default()
            + 1
    }

    // Item grants can be attacks, spells or summons without a reservation.
    // Use the granted gem's requirements, independent of the selected action.
    pub(super) fn granted_level(&self, b: &Build, out: &Stats, maximum: usize) -> usize {
        game().skills.gem_requirements[&self.skill]
            .iter()
            .take(maximum)
            .rposition(|&lv| self.meets_requirement(b, out, lv))
            .unwrap_or_default()
            + 1
    }

    fn meets_requirement(&self, b: &Build, out: &Stats, requirement: u32) -> bool {
        requirement <= u32::from(b.level)
            && self
                .attribute_requirements(requirement)
                .into_iter()
                .zip(out.attributes)
                .all(|(n, available)| n <= available)
    }
}

// CalcSetup counts an active gem once even if it has several granted
// effects. Both weapon sets contribute. A single attribute grants two motes.
fn barrier(b: &Build, mods: &mut Mods) {
    let mut granted = mods.get("VirtuousBarrier").flat > 0.;
    let mut quality = None;
    for g in b.socket_groups() {
        let Some(gem) = g
            .get_child("Gem")
            .filter(|gem| attr(gem, "skillId") == "VirtuousBarrierPlayer")
        else {
            continue;
        };
        if attr(g, "enabled") != "false" && attr(gem, "enabled") != "false" {
            quality = Some(b.gem_quality(gem));
        } else if !attr(g, "source").is_empty() {
            granted = false;
        }
    }
    if quality.is_none() && !granted {
        return;
    }
    let mut count = [3.; 3];
    let data = game();
    for (group, _) in b.enabled_groups() {
        for (i, gem) in children(group, "Gem").enumerate() {
            if attr(gem, "enabled") == "false" || (i == 0 && !attr(group, "source").is_empty()) {
                continue;
            }
            let Some(&idx) = data.gem_index.get(attr(gem, "gemId")) else {
                continue;
            };
            let active = &data.gems[idx];
            // A support such as Barbs also grants an active skill. It counts
            // once even when the player selects the linked weapon attack.
            if active.kind == "Support" && !data.skills.support_grants_skill(gem) {
                continue;
            }
            let weights = active.requirements.map(|n| n > 0);
            let value = if weights.iter().filter(|v| **v).count() == 1 {
                2.
            } else {
                1.
            };
            for (total, required) in count.iter_mut().zip(weights) {
                if required {
                    *total += value;
                }
            }
        }
    }
    let q = f64::from(quality.unwrap_or_default());
    // Scale the per-mote modifier before PoB applies its count multiplier.
    let effect = buff_effect(mods);
    for (stat, &(index, base, bonus)) in &data.skills.reservations.motes {
        mods.0.entry(stat).or_default().inc +=
            count[index] * scaled(base + (q * bonus).trunc(), effect);
    }
}

#[derive(Deserialize)]
enum SkillEffect {
    Aura,
    BannerAura,
    Mark,
    Link,
}

pub(super) fn displayed_action<'a>(b: &Build, source: &'a str) -> &'a str {
    let Some(active) = game().skills.reservations.active.get(source) else {
        return source;
    };
    // Banners display the placement action before the reservation.
    if let Some(banner) = active.banner.as_ref()
        && b.socket_groups()
            .nth(b.main_skill())
            .is_some_and(|group| matches!(attr(group, "mainActiveSkill"), "" | "1"))
    {
        return &banner.action;
    }
    source
}

pub(super) fn skill_effect(id: &str, mods: &Mods, out: &mut Stats) {
    // CalcOffence reports these separately from the effect applied to
    // each recipient in CalcPerform. Marks still use CurseEffect there.
    match game().skills.reservations.effects.get(id) {
        Some(effect @ (SkillEffect::Aura | SkillEffect::BannerAura)) => {
            let mut scale = mods.combined(&["AuraEffect", "SkillAuraEffectOnSelf"]);
            if matches!(effect, SkillEffect::BannerAura) {
                scale.inc += mods.get("BannerAuraEffect").inc;
            }
            out.aura_effect =
                Some(scale.factor() * mods.combined(&["Magnitude", "AuraMagnitude"]).factor())
        }
        Some(SkillEffect::Mark) => out.mark_effect = Some(mods.get("MarkEffect").factor()),
        Some(SkillEffect::Link) => {
            out.link_effect = Some(mods.combined(&["LinkEffect", "BuffEffect"]).factor())
        }
        None => (),
    }
}

// Resolve auras before pool conversions and resistance caps. Reservation
// is calculated separately once maximum life and spirit are available.
pub(super) fn auras(
    b: &Build,
    out: &mut Stats,
    mods: &mut Mods,
    summon: Option<&mut minions::Summon>,
    flags: u64,
    conditions: &[&str],
    grants: &[Grant],
) {
    let rules = &game().skills.reservations;
    barrier(b, mods);
    let magnitude = mods.combined(&["Magnitude", "AuraMagnitude"]).factor();
    let mut scale = mods.combined(&[
        "AuraEffect",
        "BuffEffect",
        "BuffEffectOnSelf",
        "AuraEffectOnSelf",
        "AuraBuffEffect",
        "SkillAuraEffectOnSelf",
    ]);
    let player = scale.factor() * magnitude;
    scale.inc += mods.get("BannerAuraEffect").inc;
    let banner_scale = scale.factor() * magnitude;
    let ally = mods.combined(&["AuraEffect", "BuffEffect"]).factor() * magnitude;
    let mut banners = HashMap::new();
    let planted = b.condition("BannerPlanted");
    let mut strongest = Mods::default();
    let mut minion = Mods::default();
    let mut record = |aura: &'static Aura, value: f64| {
        let entry = strongest.0.entry(&aura.stat).or_default();
        entry.flat = entry.flat.max((value * player).floor());
        if summon.is_some() {
            let entry = minion.0.entry(&aura.stat).or_default();
            entry.flat = entry.flat.max((value * ally).floor());
        }
    };
    for grant in grants {
        if let Some(aura) = grant.aura
            && !grant.disabled(b)
        {
            record(aura, aura.values[grant.level(b, out)]);
        }
    }
    // CalcSetup keeps enabled aura groups from the other weapon set
    // in the active skill list. The Spirit cost still uses the current set.
    let mut rage_regen = 0_f64;
    let mut buffs = buffs::Buffs::default();
    let mut block = 0_f64;
    let mut flask_speed = 0_f64;
    let attack = flags & game().skills.attack_flag != 0;
    let effect = buff_effect(mods);
    let advanced = b.plan.contains(14429);
    for (group, active_set) in b.enabled_groups() {
        let Some(gem) = game()
            .skills
            .source_gem(group)
            .filter(|g| attr(g, "enabled") != "false")
        else {
            continue;
        };
        let Some(skill) = rules.active.get(attr(gem, "skillId")) else {
            continue;
        };
        let source = BuffSource::read(b, out, group, gem);
        buffs.record(b, source, skill, out, effect, advanced);
        match attr(gem, "skillId") {
            "MagmaBarrierPlayer" if conditions.contains(&"UsingShield") => {
                let [base, normal, alt] = rules.magma;
                let q = source.quality;
                // Both quality stats increase block. The second is a
                // separate modifier despite the word "maximum" in its ID.
                let value = scaled(base + (q * normal).trunc(), effect)
                    + if advanced {
                        scaled((q * alt).trunc(), effect)
                    } else {
                        0.
                    };
                block = block.max(value);
            }
            "AlchemistsBoonPlayer" if advanced => {
                let rate = if attack && conditions.contains(&"UsingLifeFlask") {
                    rules.boon[0]
                } else if flags & game().skills.cast_flag != 0
                    && conditions.contains(&"UsingManaFlask")
                {
                    rules.boon[1]
                } else {
                    0.
                };
                flask_speed = flask_speed.max(scaled((rate * source.quality).trunc(), player));
            }
            _ => (),
        }
        if active_set
            && attr(gem, "skillId") == "SorceryWardPlayer"
            && mods.get("SorceryWard").flat > 0.
        {
            let [base, per_quality] = rules.sorcery_ward;
            let value = base + (per_quality * source.quality).trunc();
            let bonus = mods.0.entry("AegisFromArmourEvasion").or_default();
            bonus.flat = bonus.flat.max(value);
        }
        // Eternal Rage enables bonuses that affect armour and evasion,
        // before calculating the cost of reservations.
        if active_set && let Some((values, per_quality, div)) = &skill.rage {
            let level = source.level.clamp(1, values.len() as i64) as usize;
            let quality = source.quality;
            rage_regen =
                rage_regen.max((values[level - 1] + (per_quality * quality).trunc()) / div);
        }
        if planted && let Some(banner) = &skill.banner {
            let level = source.level.max(1) as usize;
            // Multiple copies of an aura do not stack.
            for effect in &banner.effects {
                let value = effect.levels[level.min(effect.levels.len()) - 1];
                let entry = banners
                    .entry(effect.modifier.stat.as_str())
                    .or_insert((&effect.modifier, value));
                entry.1 = entry.1.max(value);
            }
        }
        let Some(aura) = skill.aura.as_ref() else {
            continue;
        };
        // An imported item group may still show the level from before
        // the last equipment change. Re-evaluate it from the item grant.
        if attr(group, "source").starts_with("Item:")
            || grants
                .iter()
                .any(|g| attr(group, "slot") == g.slot && attr(gem, "skillId") == g.gem.skill)
        {
            continue;
        }
        let level = source.level.clamp(1, aura.values.len() as i64) as usize;
        let q = source.quality;
        let value = aura.values[level - 1] + (q * aura.quality).trunc();
        record(aura, value);
    }
    buffs.apply(out, mods, effect);
    if block > 0. {
        mods.0.entry("BlockChance").or_default().inc += block;
    }
    if flask_speed > 0. {
        mods.0.entry("Speed").or_default().inc += flask_speed;
    }
    mods.add_flat("RageRegen", rage_regen);
    // BannerPlanted is a condition on the recipient. Minions do not satisfy it.
    for (effect, value) in banners.into_values() {
        // Flask charge generation is read before auras in CalcPerform.
        if effect.flags == 0 || (attack && effect.flags == game().skills.attack_flag) {
            mods.add_scaled(effect, (value * banner_scale).floor());
        }
    }
    if let Some(summon) = summon
        && mods.get("SelfAurasCannotAffectAllies").flat == 0.
    {
        summon.apply_auras(&minion);
    }
    for (key, m) in strongest.0 {
        mods.add_flat(key, m.flat);
    }
}

pub(super) fn remnant_modifier(line: &str) -> Option<(&'static str, f64)> {
    if let Some(n) = amount_between(line, "Remnants can be collected from ", "% further away") {
        return Some(("RemnantPickupRange", n));
    }
    if let Some(n) = amount_between(line, "", "% chance to create an additional Remnant") {
        return Some(("AdditionalRemnantChance", n));
    }
    match line {
        "Grants Skill: Into the Breach" => Some(("IntoTheBreach", 1.)),
        "Effect and Duration of Flames of Chayula on you is doubled" => {
            Some(("BreachFlameEffectDoubled", 1.))
        }
        "All Flames of Chayula that you manifest are Blue"
        | "All Flames of Chayula that you manifest are Red" => Some(("NoPurpleFlames", 1.)),
        "All Flames of Chayula that you manifest are Purple" => Some(("BreachFlameOnlyPurple", 1.)),
        _ => {
            let (n, kind) = line
                .strip_prefix("Remnants you create have ")
                .or_else(|| line.strip_prefix("Remnants have "))?
                .split_once("% ")?;
            // The pinned ModParser only maps increased effect. Keep
            // reduced-effect runes visible in the omitted lines.
            if !kind.eq_ignore_ascii_case("increased effect") {
                return None;
            }
            Some(("RemnantEffect", f64::from(n.parse::<u32>().ok()?)))
        }
    }
}

// CalcPerform applies Purple Flames as a single buff. Resolve the per-flame
// amount on its source first, including rounding, then choose the recipient.
pub(super) fn remnants(b: &Build, out: &mut Stats, mods: &mut Mods, selected: Option<&Selection>) {
    let rules = &game().skills.reservations;
    // Collection distance and extra drops affect availability, never the
    // magnitude of a single remnant or the configured number collected.
    out.remnant_pickup_increase = mods.get("RemnantPickupRange").flat;
    out.additional_remnant_chance = mods.get("AdditionalRemnantChance").flat.min(100.);
    let mut gain = [0_f64; 2];
    let mut implicit = mods.get("IntoTheBreach").flat > 0.;
    for (index, group) in b.socket_groups().enumerate() {
        let Some(gem) = game().skills.source_gem(group) else {
            continue;
        };
        let gems = children(group, "Gem").filter(|g| !std::ptr::eq(*g, gem));
        let id = attr(gem, "skillId");
        // A support may grant a separate action which generates remnants
        // even though the original attack does not (Engulf in Darkness).
        let id = if index == b.main_skill()
            && let Some(action) = selected
        {
            game()
                .skills
                .action_binding(&action.id, action.part)
                .map_or(action.id.as_str(), |(_, key, _)| key)
        } else {
            id
        };
        if id == "IntoTheBreachPlayer" {
            implicit = false;
        }
        let data = rules.remnants.get(id);
        // Rip adds GeneratesRemnants to the linked attack. The final link
        // set already accounts for support order and exclusions.
        let granted = selected.filter(|s| index == b.main_skill() && s.grants_remnants());
        if data.is_none() && granted.is_none() {
            continue;
        }
        if attr(group, "enabled") == "false" || attr(gem, "enabled") == "false" {
            continue;
        }
        let mut effect = mods.get("RemnantEffect").flat;
        let mut allies = false;
        let mut families = Vec::new();
        for link in gems.filter(|g| attr(g, "enabled") != "false") {
            let Some(support) = rules.supports.get(attr(link, "skillId")) else {
                continue;
            };
            if families.contains(&support.family.as_str())
                || !(support.eligible.iter().any(|s| s == id)
                    || granted.is_some_and(|s| s.has_support_family(&support.family)))
            {
                continue;
            }
            families.push(support.family.as_str());
            effect += support.remnant_effect;
            allies |= support.selfless;
        }
        let value = data.map_or(0., |data| {
            let source = BuffSource::read(b, out, group, gem);
            let level = source.level.clamp(1, data.values.len() as i64) as usize;
            data.values[level - 1] + (data.quality * source.quality).trunc()
        });
        if matches!(id, "IntoTheBreachPlayer" | "AncientGiftsPlayer") {
            effect += value;
        }
        let effect = 1. + effect / 100.;
        let mut remnant = Remnant {
            effect,
            allies,
            ..Default::default()
        };
        match id {
            "LifeRemnantsPlayer" => remnant.life = Some((value * effect).floor()),
            "ManaRemnantsPlayer" => remnant.mana = Some((value * effect).floor()),
            "SanguineRevelryPlayer" if allies => {
                mods.0.entry("AllyRemnantRage").or_default().flat = f64::from(b.minion_rage())
            }
            "SanguineRevelryPlayer" => mods.add_flat("CanGainRage", 1.),
            _ => {}
        }
        if let Some([chaos, life, mana]) = data.and_then(|data| data.flame) {
            let double = !allies && mods.get("BreachFlameEffectDoubled").flat > 0.;
            let chaos = (chaos * effect * if double { 2. } else { 1. }).floor();
            remnant.flames = Some([chaos, (life * effect).floor(), (mana * effect).floor()]);
            let i = usize::from(allies);
            gain[i] = gain[i].max(chaos);
        }
        if b.main_skill() == index {
            out.remnant = Some(remnant);
        }
    }
    if implicit {
        let data = &rules.remnants["IntoTheBreachPlayer"];
        let i = game().skills.gem_requirements["IntoTheBreachPlayer"]
            .iter()
            .take(20)
            .rposition(|&lv| lv <= u32::from(b.level()))
            .unwrap_or_default();
        let effect = 1. + (data.values[i] + mods.get("RemnantEffect").flat) / 100.;
        gain[0] = (data.flame.unwrap()[0]
            * effect
            * if mods.get("BreachFlameEffectDoubled").flat > 0. {
                2.
            } else {
                1.
            })
        .floor();
    }
    if mods.get("NoPurpleFlames").flat == 0. {
        let stacks = f64::from(b.skill_counter("purpleFlameStacks").min(10));
        for (key, value) in ["DamageGainAsChaos", "AllyExtraChaos"]
            .into_iter()
            .zip(gain)
        {
            if value > 0. {
                mods.add_flat(key, stacks * value);
            }
        }
    }
}

pub(super) fn calculate(
    b: &Build,
    out: &mut Stats,
    mods: &mut Mods,
    grants: &[Grant],
    selected_id: Option<&str>,
    scoped: &[(&EffectMod, f64)],
    items: &[Item],
) {
    let selected_group = b.socket_groups().nth(b.main_skill());
    let rules = &game().skills.reservations;
    let mut spirit = 0.;
    let mut mana_flat = 0.;
    let mut mana_percent = 0.;
    let mut curses = Vec::new();
    let mut minion_curses = Vec::new();
    let mut unlimited = Vec::new();
    let mut other_sets = HashMap::new();
    let mut counted = Vec::new();
    let mut presence = 0;
    let priority = |key: &str| rules.priority.get(key).copied().unwrap_or_default();
    let mut marks = vec![];
    let mut gains = [0_f64; 2];
    let mut spirit_percent = 0.;
    let mut life_percent = mods.get("ExtraLifeReserved").flat;
    let mut linked_buffs = Vec::new();
    let mut plating = Mods::default();
    let item_groups: Vec<_> = grants.iter().filter_map(|g| g.granted_group(b)).collect();
    for (group, active_set) in b
        .enabled_groups()
        .chain(item_groups.iter().map(|g| (g, true)))
    {
        let Some(gem) = game()
            .skills
            .source_gem(group)
            .filter(|g| attr(g, "enabled") != "false")
        else {
            continue;
        };
        let gems = children(group, "Gem")
            .filter(|g| !std::ptr::eq(*g, gem) && attr(g, "enabled") != "false");
        let id = attr(gem, "skillId");
        // PoB retains debuffs across weapon swaps. Their magnitude and
        // gem levels use the cast's set, while only the active set reserves.
        if id == "AssassinsMarkPlayer" {
            out.omitted.push((
                attr(gem, "nameSpec").into(),
                "Set Critical Weakness stacks under Enemy debuffs after consuming the mark.".into(),
            ));
        }
        let (source_stats, source_mods) = if !active_set
            && (rules.marks.contains_key(id)
                || children(group, "Gem")
                    .any(|g| rules.curse_stats.contains_key(attr(g, "skillId"))))
        {
            let set = Build::resolved_set(group, b.item_weapon_set());
            let source = other_sets
                .entry(set)
                .or_insert_with(|| b.prepare(None, false, set, Vec::new()));
            (&source.out, &source.mods)
        } else {
            (&*out, &*mods)
        };
        let source_quality = source_mods.get("SkillQuality").flat as i32;
        if let Some(data) = rules.marks.get(id) {
            let lv = gem_level(gem, source_stats).clamp(1, data.levels.len() as i64) as usize;
            let q = Build::quality_with_bonus(gem, source_quality);
            let value = data.levels[lv - 1] + (f64::from(q) * data.quality).trunc();
            let priority = |s: &str| rules.priority.get(s).copied().unwrap_or_default();
            let slot = attr(group, "slot").trim_end_matches(" Swap");
            let rank = priority(slot) + priority(&data.name);
            let effect = source_mods.get("CurseEffect").factor();
            let quality = if b.plan.contains(14429) {
                f64::from(q)
            } else {
                0.
            };
            marks.push((
                rank,
                id,
                data.name.as_str(),
                (value * effect).round(),
                round((quality * data.enemy_damage).trunc() * effect),
            ));
            // The elemental gain is a buff, even when another mark wins
            // the enemy slot. Sniper's damage penalty belongs to the mark.
            let gain = scaled(
                data.gain + (quality * data.gain_quality).trunc(),
                buff_effect(source_mods),
            );
            if id == "FreezingMarkPlayer" {
                gains[0] = gains[0].max(gain);
            }
            if id == "VoltaicMarkPlayer" {
                gains[1] = gains[1].max(gain);
            }
            if id == "BloodhoundsMarkPlayer" {
                out.omitted
                    .push((data.name.clone(), "Explosion damage unavailable".into()));
            }
            continue;
        }
        // Blasphemy reserves per linked curse, including curses that lose
        // the priority check. Keep priority independent of the reserved cost.
        let aura = rules.active.get(id).is_some_and(|a| a.per_curse > 0.);
        let trigger = game().is_meta(id);
        if aura || trigger || rules.curse_stats.contains_key(id) {
            let level = gem_level(gem, source_stats);
            let multiplier = if aura {
                1. + rules.magnitude[level.clamp(1, rules.magnitude.len() as i64) as usize - 1]
                    / 100.
            } else {
                1.
            };
            let support = if gems
                .clone()
                .any(|g| attr(g, "skillId") == "SupportCurseEffectPlayer")
            {
                rules.curse_support
            } else {
                0.
            };
            let slot = attr(group, "slot").trim_end_matches(" Swap");
            let source = if aura { priority("CurseFromAura") } else { 0 };
            for (index, link) in children(group, "Gem").enumerate() {
                if attr(link, "enabled") == "false"
                    || (!std::ptr::eq(link, gem)
                        && !aura
                        && !game().meta_accepts(id, attr(link, "skillId")))
                {
                    continue;
                }
                let key = attr(link, "skillId");
                let Some(data) = rules.curse_stats.get(key) else {
                    continue;
                };
                let lv = gem_level(link, source_stats)
                    .saturating_add(game().skills.link_levels(group, key) as i64);
                let quality = Build::quality_with_bonus(link, source_quality);
                let mut scale = source_mods.get("CurseEffect");
                if aura {
                    scale.inc += source_mods.get("AuraEffect").inc;
                }
                scale.inc += (data.quality * f64::from(quality)).trunc() + support;
                let level_index = lv.clamp(1, data.levels.len() as i64) as usize - 1;
                let factor =
                    multiplier * scale.factor() * if b.enemy() == "None" { 1. } else { 0.5 };
                let rank = source
                    + priority(slot)
                    + priority(&data.name)
                    + priority("SocketPriorityBase") * (index + 1).min(8) as i32;
                let bypass = !aura
                    && !trigger
                    && gems
                        .clone()
                        .any(|g| game().skills.unlimited_curse(attr(g, "skillId"), key));
                let slots = if bypass { &mut unlimited } else { &mut curses };
                let value = (data.levels[level_index] * factor).round();
                let expiration = data
                    .expiration
                    .as_ref()
                    .map_or(0., |v| (v[level_index] * factor).round());
                slots.push((rank, key, data.name.as_str(), value, expiration));
            }
        }
        if rules.active.get(id).is_some_and(|s| s.banner.is_some()) {
            // CalcSetup.addBestSupport replaces an earlier family member
            // with the last enabled one. The buff survives a weapon swap.
            let link = gems
                .clone()
                .map(|g| attr(g, "skillId"))
                .filter(|key| rules.banner_link(id, key))
                .last();
            if let Some(key) = link {
                let support = &rules.supports[key];
                if let Some([per, divisor, cap]) = support.exposure_per_armour
                    && b.condition("BannerPlanted")
                {
                    let value = (per * (f64::from(out.armour) / divisor).floor()).min(cap);
                    let exposure = mods.0.entry("BannerExposure").or_default();
                    exposure.flat = exposure.flat.max(value);
                }
                // The pinned data has no source of RefractionMinimumValour.
                // Its threshold is zero, including before planting.
                for (name, value) in &support.plating {
                    let entry = plating.0.entry(name).or_default();
                    entry.flat = entry.flat.max(*value);
                }
            }
        }
        if !active_set {
            // Linked buffs persist on the other set even when its
            // reservation is absent from the current Spirit total.
            if rules.active.contains_key(id) {
                for link in gems {
                    if let Some(s) = rules.supports.get(attr(link, "skillId"))
                        && s.eligible.iter().any(|key| key == id)
                        && let Some(buff) = s.linked_buff
                        && !linked_buffs.contains(&buff)
                    {
                        linked_buffs.push(buff);
                    }
                }
            }
            continue;
        }
        let grant = grants
            .iter()
            .find(|g| g.slot == attr(group, "slot") && g.gem.skill == id);
        if let Some(limit) = game().skills.minions.limits.get(id)
            && (limit.key != "ActiveSpectreLimit" || minions::species(b, gem).is_some())
        {
            let linked = gems.clone().filter_map(|link| {
                let key = attr(link, "skillId");
                Some((key, rules.minion_link(key, id)?))
            });
            let count = linked.clone().count();
            let quality_bonus: i32 = linked.clone().map(|(_, s)| s.linked_quality).sum();
            let bonus: i64 = linked
                .map(|(key, s)| s.minion_level + game().skills.conditional_bonus(key, count))
                .sum();
            let base_level = grant.map_or_else(
                || gem_level(gem, out),
                |g| level_with_bonuses(gem, out, g.level(b, out) as i64 + 1),
            );
            let level = base_level.saturating_add(bonus).max(1) as usize;
            let base = limit.base(
                level,
                f64::from(b.gem_quality(gem).saturating_add_signed(quality_bonus)),
            );
            // CalcPerform counts each type once. Temporary bonuses apply to
            // the selected skill in CalcOffence, not the presence multiplier.
            if !counted.contains(&limit.key.as_str()) {
                counted.push(limit.key.as_str());
                presence += (base + mods.get(&limit.key).flat) as u32;
            }
            if selected_id == Some(id) && selected_group.is_some_and(|g| std::ptr::eq(g, group)) {
                out.active_minion_limit = Some(limit.maximum(base, mods));
            }
        }
        let Some(active) = rules.active.get(id) else {
            continue;
        };
        // Ancestral Bond charges for the configured group count. The
        // summoned override and maximum are independent of that count.
        let mut extra = if active.totem {
            let cost = mods.get("TotemSpirit").flat;
            if cost == 0. {
                continue;
            }
            cost
        } else {
            0.
        };
        let monster = minions::species(b, gem);
        if let Some(species) = monster {
            if species.oil_exposure > mods.get("MinionExposure").flat {
                mods.0.entry("MinionExposure").or_default().flat = species.oil_exposure;
            }
            let extra = crate::document::minion_index(gem) > species.actions_len()
                && minions::explosion(gem, gems.clone()).is_some();
            if !extra && species.action(gem).unmapped_lightning {
                out.omitted.push((
                    attr(gem, "nameSpec").into(),
                    "Lightning damage over time has no mapping in this PoB revision".into(),
                ));
            }
            if !extra && species.action(gem).unavailable {
                out.omitted.push((
                    attr(gem, "nameSpec").into(),
                    "Monster action unavailable".into(),
                ));
            }
            let effect = if b.enemy() == "None" { 1. } else { 0.5 };
            let mut add = |name: &'static str, key, value, bleed| {
                let rank = priority(name) + priority("SocketPriorityBase");
                minion_curses.push((rank, key, name, value * effect, bleed * effect));
            };
            if let Some([physical, bleed]) = species.vulnerability {
                add("Vulnerability", "SerpentClanCurse", physical, bleed);
            }
            if let Some(resist) = species.despair {
                add("Despair", "AzmeriFabricationDespair", resist, 0.);
            }
            if let Some(damage) = species.enfeeble {
                // Only the non-unique damage stat has a value on this action.
                add(
                    "Enfeeble",
                    "AzmeriFabricationEnfeeble",
                    if b.enemy() == "None" { damage } else { 0. },
                    0.,
                );
            }
        }
        if active.flat.is_empty()
            || (matches!(id, "SummonSpectrePlayer" | "SummonBeastPlayer") && monster.is_none())
        {
            out.omitted.push((
                attr(gem, "nameSpec").into(),
                "Reservation depends on the selected minion".into(),
            ));
            continue;
        }
        if let Some(archmage) = &active.archmage {
            let level = grant.map_or_else(
                || gem_level(gem, out).clamp(1, archmage.cost.len() as i64) as usize - 1,
                |g| g.level(b, out),
            );
            let mana = f64::from(out.mana);
            // ModStore rounds PercentStat up, but PerStat counts whole hundreds.
            for (key, value) in [
                (
                    "ArchmageMana",
                    (archmage.cost[level] * (mana * 0.01)).ceil(),
                ),
                ("ArchmageLightning", archmage.gain * (mana / 100.).floor()),
            ] {
                let entry = mods.0.entry(key).or_default();
                entry.flat = entry.flat.max(value);
            }
        }
        let mut level = if active.mana.is_some() || active.flat.first() != active.flat.last() {
            gem_level(gem, out)
        } else {
            1
        };
        let mut conditional = None;
        let mut quality_bonus = 0;
        let mut families = Vec::<&str>::new();
        let mut convert = 0.;
        let mut mult = 1.;
        for link in gems {
            let key = attr(link, "skillId");
            if active.per_curse > 0.
                && rules
                    .curses
                    .binary_search_by(|k| k.as_str().cmp(key))
                    .is_ok()
            {
                extra += active.per_curse;
            }
            let Some(support) = rules.supports.get(key) else {
                continue;
            };
            if families.contains(&support.family.as_str())
                || support
                    .eligible
                    .binary_search_by(|s| s.as_str().cmp(id))
                    .is_err()
            {
                continue;
            }
            families.push(support.family.as_str());
            if let Some(reason) = &support.omission {
                out.omitted
                    .push((attr(link, "nameSpec").into(), reason.clone()));
            }
            if game().skills.conditional_level(key) {
                conditional = Some(key);
            }
            if support.redirect > 0. {
                mods.add_flat("TakenFromCompanionBeforeYou", support.redirect);
            }
            quality_bonus += support.linked_quality;
            level = level.saturating_add(support.minion_level);
            extra += support.flat;
            convert += support.convert;
            mult *= 1. + support.multiplier / 100.;
            if let Some(buff) = support.linked_buff
                && !linked_buffs.contains(&buff)
            {
                linked_buffs.push(buff);
            }
        }
        if let Some(key) = conditional {
            level = level.saturating_add(game().skills.conditional_bonus(key, families.len()));
        }
        let percent = monster.is_some() && id == "SummonBeastPlayer";
        let free_grant = grant.is_some_and(|g| g.free);
        let base = monster.map_or_else(
            || {
                if free_grant {
                    0.
                } else {
                    active.flat[level.clamp(1, active.flat.len() as i64) as usize - 1]
                }
            },
            |s| if percent { s.percent } else { s.flat },
        ) + extra;
        // A weapon mismatch stops CalcActiveSkill before local gem
        // modifiers are added. The base reservation is still payable.
        let quality = if spells::usable_weapon(&active.weapons, items) {
            f64::from(b.gem_quality(gem).saturating_add_signed(quality_bonus))
        } else {
            0.
        };
        let count = if active.multiple || active.totem {
            (f64::from(crate::document::skill_count(group, gem))
                - active.free
                - mods.get("MinionFreeSpiritCount").flat)
                .max(0.)
        } else {
            1.
        };
        let multiplier = (mult * 10000.).floor() / 10000.;
        let reservation_modifier = |stat: &str, resource: &str| {
            let mut result = mods.combined(&[stat, resource]);
            for &(m, scale) in scoped {
                // Each separate SkillType tag must match the reserving gem.
                if m.stat == stat
                    && let Some((types, negated)) = &m.skill_type
                    && types
                        .iter()
                        .all(|ty| active.skill_types.contains(ty) != *negated)
                {
                    result.add(m, scale);
                }
            }
            result
        };
        let quality_bonus = |[normal, alternate]: [f64; 2]| {
            (normal * quality).trunc()
                + if b.plan.contains(14429) {
                    (alternate * quality).trunc()
                } else {
                    0.
                }
        };
        let efficiency_for = |resource: &str| {
            let mut efficiency = reservation_modifier("ReservationEfficiency", resource);
            efficiency.inc += quality_bonus(active.efficiency);
            if resource == "SpiritReservationEfficiency" {
                efficiency.inc += quality_bonus(active.spirit_efficiency);
            }
            efficiency
        };
        // Keep CalcDefence's order of division. For example, 15 / 1.5 / 0.8
        // rounds to 13, while 15 / (1.5 * 0.8) rounds to 12.
        let reserved = |base: f64, cost: modifiers::Modifier, efficiency: modifiers::Modifier| {
            base * multiplier * (100. + cost.inc) / 100. * cost.more
                / (1. + efficiency.inc / 100.)
                / efficiency.more
        };
        if let Some(levels) = &active.mana
            && !free_grant
        {
            let [flat, percent] = levels[level.clamp(1, levels.len() as i64) as usize - 1];
            let efficiency = efficiency_for("ManaReservationEfficiency");
            if efficiency.factor() > 0. {
                let cost = reservation_modifier("Reserved", "ManaReserved");
                mana_flat += round(reserved(flat, cost, efficiency).max(0.)) * count;
                mana_percent += round(reserved(percent, cost, efficiency).max(0.) * 100.) / 100.;
            } else {
                out.omitted.push((
                    attr(gem, "nameSpec").into(),
                    "Non-positive mana reservation efficiency".into(),
                ));
            }
        }
        let part = if convert > 0. { "Life" } else { "Spirit" };
        let cost = reservation_modifier("Reserved", &format!("{part}Reserved"));
        let efficiency = efficiency_for(if convert > 0. {
            "LifeReservationEfficiency"
        } else {
            "SpiritReservationEfficiency"
        });
        if selected_id == Some(id) && selected_group.is_some_and(|g| std::ptr::eq(g, group)) {
            out.additional_charge_chance = (active.charge_quality * quality).trunc();
            if let Some(uses) = &active.stored {
                let n = gem_level(gem, out).clamp(1, uses.len() as i64) as usize;
                out.stored_uses =
                    uses[n - 1].map(|v| f64::from(v) + mods.get("AdditionalCooldownUses").flat);
            }
            // CalcOffence displays the Spirit factor even when the skill
            // reserves life instead or the base reservation is free.
            if active.reserved {
                let spirit_eff = if convert > 0. {
                    efficiency_for("SpiritReservationEfficiency")
                } else {
                    efficiency
                };
                let factor = reservation_modifier("Reserved", "SpiritReserved").factor();
                out.spirit_reserved_mod = Some(if factor > 0. && multiplier > 0. {
                    factor * multiplier / spirit_eff.factor().max(0.)
                } else {
                    0.
                });
            }
        }
        if base == 0. || cost.factor() <= 0. {
            continue;
        }
        if efficiency.factor() <= 0. {
            out.omitted.push((
                attr(gem, "nameSpec").into(),
                "Non-positive reservation efficiency".into(),
            ));
            continue;
        }
        let amount = reserved(
            if convert > 0. { base * convert } else { base },
            cost,
            efficiency,
        );
        if convert > 0. {
            life_percent += round(amount * 100.) / 100.;
        } else if percent {
            spirit_percent += round(amount * 100.) / 100.;
        } else {
            spirit += round(amount) * count;
        }
    }
    let per = mods.get("DamagePerMinion").flat;
    if per != 0. {
        let summoned = b
            .config("multiplierSummonedMinion", "number")
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|&v| v != 0)
            .unwrap_or(presence);
        mods.0.entry("Damage").or_default().inc += per * f64::from(summoned);
    }
    out.minions_in_presence = b.minions_in_presence().unwrap_or(presence);
    mods.add_flat("MinionPresenceCount", f64::from(out.minions_in_presence));
    if !plating.0.is_empty() {
        let scale = buff_effect(mods);
        for (key, value) in plating.0 {
            mods.add_flat(key, (value.flat * scale).floor());
        }
    }
    let effect = buff_effect(mods);
    for (buff, value) in linked_buffs {
        buff.apply(out, mods, value, effect);
    }
    spirit += (f64::from(out.spirit) * spirit_percent / 100.).ceil();
    out.spirit_reservation = Reservation::from_amount(spirit, out.spirit);
    out.mana_reservation = Reservation::from_amount(
        mana_flat + (f64::from(out.mana) * mana_percent / 100.).ceil(),
        out.mana,
    );
    out.life_reservation =
        Reservation::from_amount((f64::from(out.life) * life_percent / 100.).ceil(), out.life);
    for (key, value) in ["DamageGainAsCold", "DamageGainAsLightning"]
        .into_iter()
        .zip(gains)
    {
        if value > 0. {
            mods.add_flat(key, value);
        }
    }
    marks.sort_by_key(|m| std::cmp::Reverse(m.0));
    out.mark_limit = mods.get("EnemyMarkLimit").total(1) as usize;
    for (_, id, name, value, enemy_damage) in marks {
        if out.marks.len() >= out.mark_limit {
            break;
        }
        if out.marks.iter().any(|(n, _, _)| *n == name) {
            continue;
        }
        let label = match id {
            "FreezingMarkPlayer" => {
                mods.add_flat("MarkedFreeze", value);
                "more freeze buildup"
            }
            "VoltaicMarkPlayer" => {
                mods.add_flat("MarkedElectrocute", value);
                "increased electrocute buildup"
            }
            "SnipersMarkPlayer" => {
                mods.add_flat("MarkedCrit", value);
                out.marked_enemy_damage = enemy_damage;
                "additional critical damage"
            }
            "BloodhoundsMarkPlayer" => "explosion threshold",
            _ => unreachable!(),
        };
        out.marks.push((name, value, label));
    }
    // CalcPerform considers player sources first. Stable ordering keeps
    // the player's curse on ties, while higher-ranked minion curses win.
    let limit = if mods.get("CurseLimitIsMaximumPowerCharges").flat > 0. {
        out.max_charges[0]
    } else {
        mods.get("EnemyCurseLimit").total(1)
    };
    out.curse_limit = limit.max(0) as usize;
    // CalcPerform replaces the last lower-priority slot, even if another
    // slot has a lower rank. Exempt curses compete only with their namesake.
    let mut slots = Vec::new();
    let ordinary = curses.into_iter().chain(minion_curses).map(|c| (c, false));
    for (curse, bypass) in ordinary.chain(unlimited.into_iter().map(|c| (c, true))) {
        let (rank, _, name, _, _) = curse;
        if let Some(slot) = slots.iter_mut().find(|(_, _, n, _, _)| *n == name) {
            if slot.0 < rank {
                *slot = curse;
            }
        } else if bypass || slots.len() < out.curse_limit {
            slots.push(curse);
        } else if let Some(slot) = slots.iter_mut().rev().find(|s| s.0 < rank) {
            *slot = curse;
        }
    }
    for (_, key, name, value, secondary) in slots {
        let stat = match key {
            "SerpentClanCurse" => {
                mods.add_flat("CursedBleedChance", secondary);
                "CursedPhysicalTaken"
            }
            "AzmeriFabricationDespair" => "CursedChaosResist",
            "AzmeriFabricationEnfeeble" => "EnfeebleDamage",
            "TemporalChainsPlayer" => {
                // Only the winning curse affects expiration. This is a
                // separate level stat from the action speed penalty.
                mods.0.entry("EnemyBuffExpireFaster").or_default().more *= 1. + secondary / 100.;
                "TemporalChainsActionSpeed"
            }
            "DespairPlayer" => "CursedChaosResist",
            "ElementalWeaknessPlayer" => "CursedElementalResist",
            "VulnerabilityPlayer" => "IgnoreEnemyArmourAmount",
            "EnfeeblePlayer" => "EnfeebleDamage",
            _ => continue,
        };
        mods.add_flat(stat, value);
        let label = match key {
            "SerpentClanCurse" => "Minion Vulnerability · physical damage taken",
            "AzmeriFabricationDespair" => "Minion Despair",
            "AzmeriFabricationEnfeeble" => "Minion Enfeeble",
            _ => name,
        };
        out.curses.push((label, value));
    }
}

impl Game {
    pub(crate) fn multiple_reservation(&self, id: &str) -> bool {
        self.skills
            .reservations
            .active
            .get(id)
            .is_some_and(|a| a.multiple)
    }
    pub fn has_remnant(&self, id: &str) -> bool {
        self.skills.reservations.remnants.contains_key(id)
    }
    pub fn has_barrier(&self, id: &str) -> bool {
        id == "VirtuousBarrierPlayer"
    }
    pub fn has_base_reservation(&self, skill: &str) -> bool {
        self.skills
            .reservations
            .active
            .get(skill)
            .is_some_and(|s| s.flat.iter().any(|v| *v > 0.))
            && skill != "SummonSpectrePlayer"
    }
    pub fn has_aura(&self, skill: &str) -> bool {
        skill == "MalicePlayer"
            || self
                .skills
                .reservations
                .active
                .get(skill)
                .is_some_and(|s| s.aura.is_some() || s.per_curse > 0.)
    }
    pub fn has_mark(&self, skill: &str) -> bool {
        self.skills.reservations.marks.contains_key(skill)
    }
    pub fn has_curse(&self, skill: &str) -> bool {
        self.skills.reservations.curse_stats.contains_key(skill)
    }
    pub fn supports_reservation(&self, skill: &str, active: Option<&str>) -> bool {
        self.skills
            .reservations
            .supports
            .get(skill)
            .is_some_and(|s| {
                active.is_none_or(|id| s.eligible.binary_search_by(|k| k.as_str().cmp(id)).is_ok())
            })
    }
    pub fn has_reservation(&self, skill: &str) -> bool {
        self.skills
            .reservations
            .active
            .get(skill)
            .is_some_and(|s| !s.totem)
    }
}
