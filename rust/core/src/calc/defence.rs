use super::*;

// A chance and a defence multiplier can both vary on the same line.
// Keep the legacy double-armour wording accepted by ModParser.
pub(super) fn armour_chance(line: &str) -> Option<(f64, f64)> {
    let (chance, amount) = line.split_once("% chance to defend with ")?;
    let chance = f64::from(chance.parse::<u32>().ok()?.min(100)) / 100.;
    let amount = if amount == "double armour" {
        200
    } else {
        amount.strip_suffix("% of armour")?.parse::<u32>().ok()?
    };
    Some((chance, f64::from(amount.checked_sub(100)?)))
}

const SLOTS: [&str; 6] = [
    "Helmet",
    "Gloves",
    "Boots",
    "Body Armour",
    "Weapon 2",
    "Weapon 3",
];

#[derive(Default)]
pub(super) struct Gear {
    base: [[f64; 4]; SLOTS.len()],
    pub(super) bonuses: Vec<(&'static EffectMod, f64)>,
}

impl Gear {
    pub(super) fn add(&mut self, slot: &str, index: usize, value: f64) {
        let slot = slot
            .strip_suffix(" Swap")
            .or_else(|| slot.strip_suffix(" Set 3"))
            .unwrap_or(slot);
        if let Some(i) = SLOTS.iter().position(|&s| s == slot) {
            self.base[i][index] += value;
        }
    }
    // Thresholds use the item's own defences, before global modifiers
    // or conversions. An empty slot contributes zero to both ratings.
    pub(super) fn ratings(&self, slot: &str) -> [f64; 4] {
        self.base[SLOTS.iter().position(|&s| s == slot).unwrap()]
    }
    pub(super) fn lower_rating(&self, slot: &str) -> i32 {
        let [armour, evasion, ..] = self.ratings(slot);
        armour.min(evasion) as i32
    }
    pub(super) fn totals(&self) -> [f64; 4] {
        std::array::from_fn(|i| self.base.iter().map(|base| base[i]).sum())
    }
    // CalcDefence keeps converted armour and evasion in their original
    // slots. Slot increases add to global increases before MORE applies.
    pub(super) fn scaled(
        &self,
        global: &[modifiers::Modifier; 4],
        mods: &Mods,
        convert: impl Fn(&mut [f64; 4]),
    ) -> [f64; 4] {
        let mut totals = [0.; 4];
        for (slot, mut base) in SLOTS.into_iter().zip(self.base) {
            if base == [0.; 4] {
                continue;
            }
            convert(&mut base);
            let mut ratings = *global;
            for &(m, scale) in &self.bonuses {
                if m.slots.iter().any(|s| s == slot)
                    && let Some(i) = DEFENCES.iter().position(|&name| name == m.stat)
                {
                    ratings[i].add(m, scale);
                    if m.stat == "EnergyShield"
                        && m.kind == "INC"
                        && mods.get("EnergyShieldToWard").flat > 0.
                    {
                        ratings[3].add(m, scale);
                    }
                }
            }
            for i in 0..4 {
                totals[i] += ratings[i].scale_defence(base[i]);
            }
        }
        totals
    }
}

// CalcDefence resolves these from the actor even if the selected skill
// does not summon a totem. Player resistance penalties do not transfer.
#[derive(Default, Debug, PartialEq)]
pub struct TotemResists {
    pub resistances: [i32; 4],
    pub totals: [i32; 4],
    pub caps: [i32; 4],
}
impl TotemResists {
    pub(super) fn calculate(mods: &Mods) -> Self {
        let res = mods.get("TotemElementalResist");
        let total = ((40. + res.flat) * res.factor().max(0.)) as i32;
        let cap = (75. + mods.get("TotemElementalResistMax").flat).min(90.) as i32;
        let elemental = total.min(cap).max(-200);
        Self {
            resistances: [elemental, elemental, elemental, 20],
            totals: [total, total, total, 20],
            caps: [cap, cap, cap, 75],
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct Armour {
    pub values: [i32; 4],
    pub block: f64,
    pub grant: Option<String>,
    pub penalty: f64,
}

#[derive(Deserialize)]
pub(crate) struct Rules {
    pub damage: Vec<f64>,
    pub crit_bonus: f64,
    pub accuracy: Vec<f64>,
    pub evade_max: f64,
    pub dodge_max: f64,
    pub swap_ms: f64,
    pub stun_duration: f64,
    pub stun_base: f64,
    pub stun_min: f64,
    pub stun_physical: f64,
    pub stun_melee: f64,
    pub ticks: f64,
    pub rage_max: f64,
    pub avoid_cap: f64,
    pub block_max: f64,
    pub reduction_max: f64,
    pub low_pool_threshold: f64,
    pub deflect_effect: f64,
    pub ward_regen: f64,
    pub charges: [i32; 3],
}

#[derive(Debug, Default, PartialEq)]
pub struct Defence {
    /// Redirected hit damage as (available life, percent), in the order
    /// spectres, totems, companions. Only damage from hits can use this life.
    pub allies: [(f64, f64); 3],
    pub aegis: f64,
    pub elemental_aegis: f64,
    pub guard: f64,
    pub nightguard: f64,
    pub reserved_nightguard: f64,
    pub incoming: Option<IncomingHit>,
    pub build_dot: Option<IncomingDot>,
    pub incoming_dot: Option<IncomingDot>,
    /// Enemy fire, cold and lightning penetration, before resistance limits.
    pub penetration: [f64; 3],
    pub(super) effective_resist: [f64; 5],
    pub evade: f64,
    /// Melee, projectile attack, spell, projectile spell.
    pub evasion_by_type: [f64; 4],
    /// Evade chances in the same order as the ratings above.
    pub evade_by_type: [f64; 4],
    /// Attack and spell dodge, separate from the dodge roll action.
    pub dodge: [f64; 2],
    pub avoid_all_hits: f64,
    pub dodge_over: [f64; 2],
    pub shield_on_spell_block: f64,
    pub deflection: f64,
    pub deflect_chance: f64,
    pub deflect_effect: f64,
    pub shield_block: f64,
    pub block: f64,
    pub block_max: f64,
    pub block_over: f64,
    pub projectile_block: f64,
    pub spell_projectile_block: f64,
    /// Attack, projectile attack, spell and projectile spell.
    pub effective_block: [f64; 4],
    pub average_block: f64,
    pub es_recovery_cap: f64,
    pub es_bypass: [f64; 5],
    pub spell_block: f64,
    pub spell_block_max: f64,
    pub spell_block_over: f64,
    pub movement: f64,
    pub action_speed: f64,
    pub effective_movement: f64,
    pub recharge_delay: Option<f64>,
    pub stun_threshold: f64,
    pub protection: SelfDefences,
    pub ailment_threshold: f64,
    /// The pinned planner exposes the freeze-specific modifiers in ModDB,
    /// without reporting a final freeze threshold.
    pub freeze_threshold_added: f64,
    pub freeze_threshold_increase: f64,
    /// Physical, fire, cold, lightning, chaos.
    /// Percentage of life loss from hits delayed over four seconds.
    pub prevented_life_loss: f64,
    pub life_hit_pool: f64,
    pub life_recoverable: f64,
    pub low_life_percentage: f64,
    pub cancellable_life_percent: f64,
    /// Life and accessible mana before energy shield, ward and ally diversion.
    /// The first entry is shared and the rest follow Build::DAMAGE_TYPES.
    pub mana_effective_life: [f64; 6],
    pub mana_hit_pool: [f64; 6],
    pub mana_before_life: f64,
    pub additional_mana_before_life: [f64; 5],
    pub dot_multiplier: [f64; 5],
    /// Resource recovery multipliers in RESOURCES order.
    pub recovery_rate: [f64; 3],
    pub enemy_skill_time: f64,
    /// Mitigation for the configured hit. With damage over time selected
    /// PoB still evaluates a zero-damage hit, independent of DoT mitigation.
    pub hit_reduction: Option<[f64; 5]>,
    pub reduction_cap: [f64; 5],
    pub damage_on_block: f64,
    pub hit_pools: [f64; 5],
    pub pools: [f64; 5],
    pub max_hit: [f64; 5],
    pub dot_ehp: [f64; 5],
}

impl Rules {
    pub(super) fn reduction_cap(&self, mods: &Mods, index: usize) -> f64 {
        if index == 0 && mods.get("HalfPhysicalReductionCap").flat > 0. {
            self.reduction_max.min(50.)
        } else {
            self.reduction_max
        }
    }
}
impl Defence {
    /// The power calculation ranks the two weakest types, including ties.
    pub fn second_minimum_max_hit(&self) -> f64 {
        let mut hits = self.max_hit;
        hits.sort_unstable_by(f64::total_cmp);
        hits[1]
    }

    pub(super) fn calculate(
        b: &Build,
        out: &Stats,
        mods: &Mods,
        shield: f64,
        base_life: f64,
    ) -> Self {
        let rules = &game().defence;
        let flat = |k: &str| mods.get(k).flat;
        let mut d = Self {
            shield_block: shield,
            avoid_all_hits: flat("AvoidAllDamageFromHitsChance").min(rules.avoid_cap),
            recovery_rate: RESOURCES.map(|res| recovery::recovery_rate(mods, res)),
            enemy_skill_time: ehp::enemy_skill_time(b, mods),
            reduction_cap: std::array::from_fn(|i| rules.reduction_cap(mods, i)),
            ..Self::default()
        };
        // PercentStat evaluates after armour and evasion, rounded up.
        let ward = ((f64::from(out.armour) + f64::from(out.evasion))
            * 0.01
            * flat("AegisFromArmourEvasion"))
        .ceil();
        if flat("CeremonialAblution") > 0. {
            d.aegis = ward;
        } else {
            d.elemental_aegis = ward;
        }
        let guard_base = if flat("GuardMaximumBasedOnEnergyShield") > 0. {
            out.energy_shield
        } else {
            out.life
        };
        d.guard = flat("GuardAbsorbLimit")
            .max(f64::from(b.guard_amount()))
            .min(2. * f64::from(guard_base));
        d.nightguard = mods.get("Nightguard").value(0.);
        d.reserved_nightguard = f64::from(b.reserved_nightguard()).min(d.nightguard);
        let mut accuracy = round(
            rules.accuracy[b.enemy_level() - 1]
                * mods.get("EnemyAccuracy").factor()
                * (1. - out.blind_penalty / 100.),
        );
        if flat("EnemyAccuracyDistancePenalty") > 0. {
            let distance = b.distance_units().clamp(20., 120.);
            accuracy = (accuracy * (1. - (distance - 20.) / 100. * 0.9)).floor();
        }
        let evasion = f64::from(out.evasion);
        d.evasion_by_type = [
            "MeleeEvasion",
            "ProjectileEvasion",
            "SpellEvasion",
            "SpellProjectileEvasion",
        ]
        .map(|stat| round(evasion * mods.get(stat).factor()).max(0.));
        let cap = mods
            .0
            .get("EvadeChanceMax")
            .map_or(rules.evade_max, |m| m.flat);
        let base_evade = |rating: f64| {
            let hit = round((1. - 0.95 * rating / (rating + 4. * accuracy)) * 100.).clamp(5., 100.);
            100. - hit + flat("EvadeChance")
        };
        if flat("CannotEvade") > 0. {
            d.evade_by_type = [0.; 4];
            d.evade = 0.;
        } else if flat("AlwaysEvade") > 0. {
            d.evade_by_type = [100.; 4];
            d.evade = 100.;
        } else {
            let [melee, projectile, spell, spell_projectile] = d.evasion_by_type;
            let adjusted = |rating: f64, chance: &[&str]| {
                (base_evade(rating) * mods.combined(chance).factor()).clamp(0., cap)
            };
            d.evade_by_type = [
                adjusted(melee, &["EvadeChance", "MeleeEvadeChance"]),
                adjusted(projectile, &["EvadeChance", "ProjectileEvadeChance"]),
                adjusted(spell, &["EvadeChance", "SpellEvadeChance"]),
                adjusted(
                    spell_projectile,
                    &[
                        "EvadeChance",
                        "ProjectileEvadeChance",
                        "SpellProjectileEvadeChance",
                    ],
                ),
            ];
            // CalcDefence displays the unspecialised chance only when melee
            // differs from all three of the other chances.
            let melee = d.evade_by_type[0];
            d.evade = if d.evade_by_type[1..].contains(&melee) {
                melee
            } else {
                base_evade(evasion).min(cap)
            };
            if flat("UnluckyEvade") > 0. {
                d.evade = d.evade * d.evade / 100.;
                d.evade_by_type = d.evade_by_type.map(|n| n * n / 100.);
            }
        }
        let spell_cap = mods
            .0
            .get("SpellDodgeCapOverride")
            .map_or(75. + flat("SpellDodgeChanceMax"), |m| m.flat);
        for (i, (key, cap)) in [
            ("AttackDodgeChance", rules.dodge_max),
            ("SpellDodgeChance", spell_cap),
        ]
        .into_iter()
        .enumerate()
        {
            let total = flat(key);
            d.dodge[i] = total.min(cap);
            d.dodge_over[i] = (total - cap).max(0.);
        }
        d.shield_on_spell_block = flat("EnergyShieldOnSpellBlock");
        d.deflection = flat("DeflectionRating")
            + (evasion * flat("EvasionGainAsDeflection") / 100.
                + f64::from(out.armour) * flat("ArmourGainAsDeflection") / 100.)
                * mods.get("DeflectionRating").factor();
        if d.deflection >= 1. {
            d.deflect_chance = (100.
                - round(accuracy / (accuracy + d.deflection * 0.12) * 150. - 50.))
            .clamp(0., 95.);
        }
        if flat("DeflectIsLucky") > 0. {
            d.deflect_chance = (1. - (1. - d.deflect_chance / 100.).powi(2)) * 100.;
        }
        d.deflect_effect = (rules.deflect_effect + flat("DeflectEffect")).clamp(0., 100.);
        let cap = mods.override_or(
            "BlockChanceMaxOverride",
            rules.block_max + flat("BlockChanceMax"),
        );
        d.block_max = cap.min(90.);
        d.spell_block_max = (cap + flat("SpellBlockChanceMax")).min(90.);
        // Keep ShieldBlockChance local to the item. Renly’s Training changes
        // only the base used to calculate the player's chance to block.
        let base = mods.override_or("ReplaceShieldBlock", shield);
        let block = round(mods.get("BlockChance").value(base));
        d.block = block.min(d.block_max);
        d.block_over = (block - d.block_max).max(0.);
        let spells = round(d.block + flat("SpellBlockChance") * mods.get("BlockChance").factor());
        d.spell_block = spells.min(d.spell_block_max);
        d.spell_block_over = (spells - d.spell_block_max).max(0.);
        d.projectile_block = (d.block
            + flat("ProjectileBlockChance") * mods.get("BlockChance").factor())
        .min(d.block_max);
        d.spell_projectile_block = (d.spell_block
            + flat("ProjectileSpellBlockChance") * mods.get("SpellBlockChance").factor())
        .min(d.spell_block_max)
        .max(d.projectile_block)
        .max(0.);
        if flat("CannotBlockAttacks") > 0. {
            d.block = 0.;
            d.projectile_block = 0.;
        }
        if flat("CannotBlockSpells") > 0. {
            d.spell_block = 0.;
            d.spell_projectile_block = 0.;
        }
        let worst = match b.config("EHPUnluckyWorstOf", "number") {
            Some("2") => 1,
            Some("4") => 2,
            _ => 0,
        };
        let effective = |chance: f64, attack: bool| {
            let lucky = flat("AllBlockLucky") > 0. || attack && flat("BlockChanceIsLucky") > 0.;
            let power = worst + i32::from(flat("AllBlockUnlucky") > 0.) - i32::from(lucky);
            let chance = chance.max(0.) / 100.;
            if power < 0 {
                100. * (1. - (1. - chance).powi(2))
            } else {
                100. * chance.powi(1 << power)
            }
        };
        d.effective_block = [
            effective(d.block, true),
            effective(d.projectile_block, false),
            effective(d.spell_block, false),
            effective(d.spell_projectile_block, false),
        ];
        d.average_block = d.effective_block.iter().sum::<f64>() / 4.;
        d.action_speed = mods.action_speed();
        d.movement = round(1000. * mods.get("MovementSpeed").value(1.)) / 1000.;
        d.effective_movement = round(d.movement * d.action_speed * 1000.) / 1000.;
        let life = f64::from(out.life);
        let es = f64::from(out.energy_shield);
        d.es_recovery_cap = es;
        if flat("ArmourESRecoveryCap") > 0. {
            d.es_recovery_cap = d.es_recovery_cap.min(f64::from(out.armour));
        }
        if flat("EvasionESRecoveryCap") > 0. {
            d.es_recovery_cap = d.es_recovery_cap.min(evasion);
        }
        if b.config("conditionLowEnergyShield", "boolean") == Some("true") {
            d.es_recovery_cap = d.es_recovery_cap.min(es * rules.low_pool_threshold);
        }
        let stun = if mods.0.contains_key("StunThresholdEnergyShieldPercent") {
            es * flat("StunThresholdEnergyShieldPercent") / 100.
        } else if mods.0.contains_key("StunThresholdManaPercent") {
            f64::from(out.mana) * flat("StunThresholdManaPercent") / 100.
        } else if flat("ChaosInoculation") > 0. {
            base_life
        } else {
            life
        };
        d.stun_threshold = mods
            .get("StunThreshold")
            .value(stun + es * flat("ESToStunThresholdPercent") / 100.);
        // Preserve PercentStat evaluation order before rounding up in ModStore.
        d.ailment_threshold = mods
            .get("AilmentThreshold")
            .value((50. * (life * 0.01)).ceil());
        let available = f64::from(out.life_reservation.available.max(1));
        let freeze = mods.get("FreezeThreshold");
        d.freeze_threshold_added = freeze.flat;
        d.freeze_threshold_increase = freeze.inc;
        d.low_life_percentage = 100. * reservation::low_threshold(mods, "LowLifePercentage");
        // Widow's Reign can cancel skill reservations. ExtraLifeReserved
        // is committed even when life lost to damage becomes reserved.
        d.cancellable_life_percent = 100. - flat("ExtraLifeReserved");
        let life = if flat("DamageInsteadReservesLife") > 0. {
            (d.cancellable_life_percent / 100. * life).max(1.)
        } else if b.condition("LowLife") {
            (life * d.low_life_percentage / 100.).max(1.).min(available)
        } else {
            available
        };
        d.life_recoverable = life;
        d.damage_on_block = flat("BlockEffect");
        d.mana_before_life = flat("DamageTakenFromManaBeforeLife").min(100.);
        let prevented = flat("LifeLossPrevented").clamp(0., 100.);
        d.prevented_life_loss = prevented;
        d.life_hit_pool = if prevented == 100. {
            f64::INFINITY
        } else {
            life / (1. - prevented / 100.)
        };
        let available_mana = f64::from(out.mana_reservation.available.max(0));
        let mana_pool = |base: f64, mana: f64| {
            if base.is_infinite() || mana <= 0. {
                base
            } else if mana >= 100. {
                base + available_mana
            } else {
                base + available_mana.min(base * mana / (100. - mana))
            }
        };
        d.mana_effective_life[0] = mana_pool(life, d.mana_before_life);
        d.mana_hit_pool[0] = mana_pool(d.life_hit_pool, d.mana_before_life);
        let reduction = flat("PhysicalDamageReduction").clamp(0., d.reduction_cap[0]);
        if b.incoming_category() != "DamageOverTime" {
            d.penetration = [
                EnemyHitInput::FirePen,
                EnemyHitInput::ColdPen,
                EnemyHitInput::LightningPen,
            ]
            .map(|key| b.enemy_hit_value(key));
        }
        let modifies_taken = mods.0.keys().any(|k| {
            k.ends_with("DamageTaken")
                || k.ends_with("DamageTakenWhenHit")
                || k.ends_with("DamageTakenOverTime")
        });
        for (i, kind) in attacks::TYPES.iter().enumerate() {
            d.additional_mana_before_life[i] =
                flat(&format!("{kind}DamageTakenFromManaBeforeLife"))
                    .min(100. - d.mana_before_life);
            let mana = (d.mana_before_life + d.additional_mana_before_life[i]).max(0.);
            let es = d.es_recovery_cap / if i == 4 { 2. } else { 1. };
            d.es_bypass[i] = (flat("AllEnergyShieldBypass")
                + flat(&format!("{kind}EnergyShieldBypass")))
            .clamp(0., 100.);
            let bypass = d.es_bypass[i] / 100.;
            d.mana_effective_life[i + 1] = mana_pool(life, mana);
            d.mana_hit_pool[i + 1] = mana_pool(d.life_hit_pool, mana);
            let pool_with_life = |protected: f64| {
                // Bypass can exhaust life before the rest of the shield is used.
                let pool = if flat("EternalLife") > 0. && es > 0. {
                    protected + es / (1. - bypass)
                } else if bypass > 0. {
                    (protected + es).min(protected / bypass)
                } else {
                    protected + es
                };
                if flat("WardBypass") == 0. {
                    pool + f64::from(out.ward)
                } else {
                    pool
                }
            };
            // Delayed life loss and ally diversion are hit-only protections.
            d.hit_pools[i] = pool_with_life(d.mana_hit_pool[i + 1]);
            d.pools[i] = pool_with_life(d.mana_effective_life[i + 1]);

            let resist =
                if i == 0 || (i == 3 && mods.get("SelfIgnoreLightningResistance").flat > 0.) {
                    0.
                } else {
                    f64::from(out.resistances[i - 1])
                };
            let pen = if b.incoming_category() == "DamageOverTime" {
                0.
            } else {
                match i {
                    1..=3 => d.penetration[i - 1],
                    _ => b
                        .config(&format!("enemy{kind}Pen"), "number")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or_default(),
                }
            };
            d.effective_resist[i] = if resist > 0. {
                (resist - pen).max(0.)
            } else {
                resist
            };
            if i == 4 && flat("ChaosInoculation") > 0. {
                d.dot_ehp[i] = f64::INFINITY;
                continue;
            }
            d.dot_multiplier[i] = (1. - if i == 0 { reduction } else { resist } / 100.)
                * if modifies_taken {
                    ehp::taken_multiplier(mods, i, "OverTime", None)
                } else {
                    1.
                };
            d.dot_ehp[i] = d.pools[i] / d.dot_multiplier[i];
        }
        let pool = |key: &str| {
            b.config(key, "number")
                .and_then(|s| s.parse::<u32>().ok())
                .map_or_else(|| flat(key), f64::from)
        };
        d.allies = [
            (pool("TotalSpectreLife"), flat("TakenFromSpectresBeforeYou")),
            (pool("TotalTotemLife"), flat("TakenFromTotemsBeforeYou")),
            (
                pool("TotalCompanionLife"),
                flat("TakenFromCompanionBeforeYou")
                    + flat("TakenFromCompanionBeforeYouFromDeflected") * d.deflect_chance / 100.,
            ),
        ];
        d.incoming = ehp::calculate(b, out, &mut d, mods, life, modifies_taken);
        d.protection = SelfDefences::calculate(b, mods, &d, f64::from(out.energy_shield));
        d
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct AilmentDefence {
    pub name: &'static str,
    pub avoid: f64,
    pub duration: f64,
    pub effect: f64,
}

#[derive(Debug, Default, PartialEq)]
pub struct SelfDefences {
    pub swap_factor: f64,
    pub ailments: [AilmentDefence; 6],
    pub blind_avoid: f64,
    pub impale_avoid: f64,
    pub blind_duration: f64,
    pub curse_avoid: f64,
    pub silence_avoid: f64,
    pub curse_effect: f64,
    pub exposure_effect: f64,
    pub wither_effect: f64,
    pub debuff_expiration: f64,
    pub light_radius: f64,
    pub swap_ms: f64,
    pub stun_avoid: f64,
    pub stun_chance: f64,
    pub stun_duration: f64,
    pub block_duration: f64,
    pub interrupt_avoid: f64,
}

pub(super) fn accepts(name: &str, kind: &str) -> bool {
    match name {
        "AvoidBlind"
        | "AvoidImpale"
        | "AvoidCurse"
        | "AvoidStun"
        | "AvoidInterruptStun"
        | "AvoidAilments"
        | "AvoidElementalAilments"
        | "AvoidBleed"
        | "AvoidPoison"
        | "AvoidIgnite"
        | "AvoidChill"
        | "AvoidFreeze"
        | "AvoidShock"
        | "AvoidBrittle"
        | "AvoidScorch"
        | "AvoidSap"
        | "BlindImmune"
        | "CurseImmune"
        | "SilenceImmune"
        | "StunImmune"
        | "ChillImmune"
        | "FreezeImmune"
        | "ShockImmune"
        | "IgniteImmune"
        | "BleedImmune"
        | "PoisonImmune"
        | "ElementalAilmentImmune"
        | "IgniteDurationAppliesToElementalAilments"
        | "ShockAvoidAppliesToElementalAilments"
        | "SelfDebuffExpirationRate"
        | "SelfPoisonDebuffExpirationRate" => kind == "BASE",
        "StunDuration" | "StunRecovery" | "BlockRecovery" => kind == "INC",
        "LightRadius"
        | "WeaponSwapSpeed"
        | "CurseEffectOnSelf"
        | "ExposureEffectOnSelf"
        | "WitherEffectOnSelf"
        | "SelfBlindDuration"
        | "SelfAilmentDuration"
        | "SelfElementalAilmentDuration"
        | "SelfBleedDuration"
        | "SelfPoisonDuration"
        | "SelfIgniteDuration"
        | "SelfChillDuration"
        | "SelfFreezeDuration"
        | "SelfShockDuration"
        | "SelfBleedEffect"
        | "SelfPoisonEffect"
        | "SelfIgniteEffect"
        | "SelfChillEffect"
        | "SelfFreezeEffect"
        | "SelfShockEffect" => kind != "BASE",
        _ => false,
    }
}

impl SelfDefences {
    fn calculate(b: &Build, mods: &Mods, d: &Defence, es: f64) -> Self {
        let rules = &game().defence;
        let flat = |key: &str| mods.get(key).flat;
        let factor = |key: &str| mods.get(key).factor();
        let avoid = |key: &str, immune: &str| {
            if flat(immune) > 0. {
                100.
            } else {
                flat(key).min(100.)
            }
        };
        let curse_avoid = avoid("AvoidCurse", "CurseImmune");
        let expiration = 100. + flat("SelfDebuffExpirationRate");
        let ailments = ["Bleed", "Poison", "Ignite", "Chill", "Freeze", "Shock"].map(|name| {
            let elemental = !matches!(name, "Bleed" | "Poison");
            let mut chance = flat(&format!("Avoid{name}")) + flat("AvoidAilments");
            let duration_key = format!("Self{name}Duration");
            let mut duration = mods.combined(&[&duration_key, "SelfAilmentDuration"]);
            if elemental {
                chance += flat("AvoidElementalAilments");
                if name != "Shock" && flat("ShockAvoidAppliesToElementalAilments") > 0. {
                    chance += flat("AvoidShock");
                }
                let extra =
                    if name != "Ignite" && flat("IgniteDurationAppliesToElementalAilments") > 0. {
                        mods.combined(&["SelfElementalAilmentDuration", "SelfIgniteDuration"])
                    } else {
                        mods.get("SelfElementalAilmentDuration")
                    };
                duration.inc += extra.inc;
                duration.more *= extra.more;
            }
            let immune = flat(&format!("{name}Immune")) > 0.
                || elemental && flat("ElementalAilmentImmune") > 0.;
            AilmentDefence {
                name,
                avoid: if immune {
                    100.
                } else {
                    chance.min(100.).floor()
                },
                duration: 10000. * duration.factor()
                    / (expiration + flat(&format!("Self{name}DebuffExpirationRate"))),
                effect: 100. * factor(&format!("Self{name}Effect")),
            }
        });
        let taken = d.incoming.as_ref().map_or([0.; 5], |hit| hit.taken);
        let damage = taken.iter().sum::<f64>();
        let mut susceptible = 100. - avoid("AvoidStun", "StunImmune");
        if es > damage {
            susceptible *= 0.5;
        }
        let recovery = |speed: f64| {
            if susceptible == 0. {
                return 0.;
            }
            (rules.stun_duration * factor("StunDuration") / speed * rules.ticks).ceil()
                / rules.ticks
        };
        let mut stun_damage = (damage + taken[0] * 0.25) * rules.stun_physical;
        if b.incoming_category() != "Average" {
            stun_damage *= (1. + 3. * rules.stun_melee) / 4.;
        }
        let chance = (rules.stun_base * stun_damage / d.stun_threshold).min(100.);
        Self {
            ailments,
            curse_avoid,
            silence_avoid: if flat("SilenceImmune") > 0. {
                100.
            } else {
                curse_avoid
            },
            blind_avoid: avoid("AvoidBlind", "BlindImmune"),
            impale_avoid: flat("AvoidImpale").min(100.),
            light_radius: factor("LightRadius"),
            swap_factor: factor("WeaponSwapSpeed"),
            swap_ms: rules.swap_ms / factor("WeaponSwapSpeed"),
            curse_effect: (100. * factor("CurseEffectOnSelf")).max(0.),
            exposure_effect: 100. * factor("ExposureEffectOnSelf"),
            wither_effect: 100. * factor("WitherEffectOnSelf"),
            debuff_expiration: 10000. / expiration,
            blind_duration: 10000. * factor("SelfBlindDuration") / expiration,
            stun_avoid: 100. - susceptible,
            stun_chance: if chance > rules.stun_min {
                chance * susceptible / 100.
            } else {
                0.
            },
            stun_duration: recovery(factor("StunRecovery")),
            block_duration: recovery(mods.combined(&["StunRecovery", "BlockRecovery"]).factor()),
            interrupt_avoid: flat("AvoidInterruptStun").min(100.),
        }
    }
}
