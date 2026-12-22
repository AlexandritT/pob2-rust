//! Write reference inputs and Rust outputs for scripts/parity.sh.
mod common;
use pob_core::{Build, Plan, game};

fn ailments(fields: &mut Vec<String>, prefix: &str, a: &pob_core::Ailments) {
    if let Some(distance) = a.knockback_distance {
        fields.push(format!(
            "{prefix}KnockbackChance=100 {prefix}KnockbackDistance={distance}"
        ));
    } else {
        fields.push(format!("{prefix}KnockbackChance=0"));
    }
    fields.push(format!(
        "{prefix}EnemyStunThresholdMod={} {prefix}EnemyStunDuration={}",
        a.enemy_stun_threshold_mod, a.enemy_stun_duration
    ));
    for (key, chance) in [
        ("Ignite", &a.ignite),
        ("Shock", &a.shock),
        ("Bleed", &a.bleed),
        ("Poison", &a.poison),
        ("Chill", &a.chill),
    ] {
        fields.push(format!(
            "{prefix}{key}ChanceOnHit={} {prefix}{key}ChanceOnCrit={}",
            chance.on_hit, chance.on_crit
        ));
    }
    for (key, dot) in [
        ("Ignite", &a.burning),
        ("Poison", &a.poisoning),
        ("Bleed", &a.bleeding),
    ] {
        if dot.effective.is_some() {
            fields.push(format!("{prefix}{key}DPS={}", dot.dps));
        }
        if dot.maximum > 0. {
            fields.push(format!("{prefix}{key}Chance={}", dot.chance));
        }
    }
    for (key, ranges) in [
        ("Ignite", &a.burning.sources),
        ("Shock", &a.shock_sources),
        ("Poison", &a.poisoning.sources),
        ("Bleed", &a.bleeding.sources),
    ] {
        for (kind, &[min, max]) in Build::DAMAGE_TYPES.iter().zip(ranges) {
            if min != 0. || max != 0. {
                fields.push(format!(
                    "{prefix}{key}{kind}Min={min} {prefix}{key}{kind}Max={max}"
                ));
            }
        }
    }
}

fn ailment_totals(
    fields: &mut Vec<String>,
    prefix: &str,
    a: &pob_core::Ailments,
    off: Option<&pob_core::Ailments>,
) {
    let freeze = off.map_or(a.freeze_duration_mod, |o| {
        (a.freeze_duration_mod + o.freeze_duration_mod) / 2.
    });
    fields.push(format!("{prefix}FreezeDurationMod={freeze}"));
    if off.is_some() || a.shock.on_hit + a.shock.on_crit > 0. {
        let chance = off.map_or(a.shock.per_hit, |o| {
            (a.shock.per_hit + o.shock.per_hit) / 2.
        });
        fields.push(format!("{prefix}ShockChance={chance}"));
    }
    for (name, effect) in ["Shock", "Chill"].into_iter().zip(a.combined_effects(off)) {
        if let Some(e) = effect {
            fields.push(format!(
                "{prefix}{name}Duration={} {prefix}{name}EffectMod={}",
                e.duration, e.magnitude
            ));
        }
    }
    if a.threshold > 0. {
        fields.push(format!("{prefix}EnemyAilmentThreshold={}", a.threshold));
    }
    for (key, first, second) in [
        (
            "Ignite",
            (&a.ignite, &a.burning),
            off.map(|o| (&o.ignite, &o.burning)),
        ),
        (
            "Poison",
            (&a.poison, &a.poisoning),
            off.map(|o| (&o.poison, &o.poisoning)),
        ),
        (
            "Bleed",
            (&a.bleed, &a.bleeding),
            off.map(|o| (&o.bleed, &o.bleeding)),
        ),
    ] {
        // The last hand able to apply this ailment writes the shared duration and stack information.
        let (chance, dot) = second.filter(|(_, d)| d.maximum > 0.).unwrap_or(first);
        if dot.maximum == 0. {
            continue;
        }
        let key = format!("{prefix}{key}");
        fields.push(format!("{key}ChancePerHit={} {key}Duration={} {key}RollAverage={} {key}MagnitudeEffect={} {key}StackPotentialPercent={}",chance.per_hit,dot.duration,dot.average_roll,dot.magnitude,100.*dot.stacks/dot.maximum));
        let dealt = second
            .map(|(_, d)| d)
            .filter(|d| d.effective.is_some())
            .unwrap_or(first.1);
        if let Some(mult) = dealt.effective {
            fields.push(format!(
                "{key}EffMult={mult} {key}UnmitigatedDamage={}",
                dealt.unmitigated
            ));
        }
        if off.is_none() {
            fields.push(format!("{key}StacksMax={}", dot.maximum));
            if dealt.effective.is_some() {
                fields.push(format!("{key}Damage={}", dealt.dps * dealt.duration));
            }
        }
    }
}

fn hit_breakdown(fields: &mut Vec<String>, prefix: &str, hit: &pob_core::HitBreakdown) {
    let [low, high] = hit.total;
    let double = hit.double_damage_chance;
    let triple = hit.triple_damage_chance;
    fields.push(format!("{prefix}DoubleDamageChance={double} {prefix}DoubleDamageChanceOnCrit={} {prefix}TripleDamageChance={triple} {prefix}ScaledDamageEffect={} {prefix}DoubleDamageEffect={} {prefix}TripleDamageEffect={}",hit.critical_double_chance,hit.scaled_damage_effect(),double/100.,2.*triple/100.));
    fields.push(format!(
        "{prefix}TotalMin={low} {prefix}TotalMax={high} {prefix}CritEffect={}",
        hit.crit_effect
    ));
    fields.push(format!(
        "{prefix}PreEffectiveCritChance={}",
        hit.pre_effective_crit_chance
    ));
    if let Some(n) = hit.pre_bifurcate_crit_chance {
        fields.push(format!("{prefix}PreBifurcateCritChance={n}"));
    }
    if let Some(n) = hit.crit_bifurcates {
        fields.push(format!("{prefix}CritBifurcates={n}"));
    }
    for (i, kind) in Build::DAMAGE_TYPES.iter().enumerate() {
        if hit.effective[i].is_some() {
            fields.push(format!(
                "{prefix}{kind}StoredCritAvg={} {prefix}{kind}StoredCombinedAvg={}",
                hit.critical_average[i], hit.combined_average[i]
            ));
        }
    }
    for (kind, value) in Build::DAMAGE_TYPES.iter().zip(hit.effective) {
        if let Some(n) = value {
            fields.push(format!("{prefix}{kind}EffMult={n}"));
        }
    }
}
fn stats(b: &Build) -> String {
    let mut s = b.calculate();
    let variants = std::mem::take(&mut s.charge_variants);
    let base = stat_fields(b, s);
    if variants.is_empty() {
        return base;
    }
    let mut fields: Vec<_> = base.split_ascii_whitespace().map(String::from).collect();
    for (mask, variant) in variants {
        let alternative = stat_fields(b, variant);
        assert_eq!(alternative.split_ascii_whitespace().count(), fields.len());
        for ((field, base), alt) in fields
            .iter_mut()
            .zip(base.split_ascii_whitespace())
            .zip(alternative.split_ascii_whitespace())
        {
            if base == alt {
                continue;
            }
            let (key, value) = alt.split_once('=').unwrap();
            assert_eq!(base.split_once('=').unwrap().0, key);
            field.push_str(&format!("~{mask}:{value}"));
        }
    }
    fields.join(" ")
}
fn stat_fields(b: &Build, s: pob_core::Stats) -> String {
    let [str, dex, int] = s.attributes;
    let [rs, rd, ri] = s.required_attributes;
    let flasks = &s.flasks;
    let mut fields = vec![
        format!("ActiveWeaponSet={}", s.weapon_set),
        format!("Tribute={}", s.tribute),
        format!(
            "ApplyCriticalWeakness={}",
            u8::from(s.applies_critical_weakness)
        ),
        format!(
            "LootRarity={} LootQuantity={} EffectiveLootRarityMod={} LootQuantityNormalEnemies={} LootRarityMagicEnemies={}",
            s.loot.rarity,
            s.loot.quantity,
            s.loot.rarity_multiplier,
            s.loot.normal_quantity,
            s.loot.magic_rarity
        ),
        format!(
            "EmptyCharms={} Base.CharmChargesGenerated={} Inc.CharmDuration={} Inc.FlaskDuration={} Inc.FlaskChargesGained={} Inc.FlaskChargesUsed={} Inc.LifeFlaskChargesGained={} Inc.LifeFlaskChargesUsed={} Inc.ManaFlaskChargesGained={} Inc.ManaFlaskChargesUsed={} Inc.CharmChargesGained={} Inc.CharmChargesUsed={}",
            flasks.empty_charms,
            flasks.charm_charge_gen,
            flasks.charm_duration,
            flasks.flask_duration,
            flasks.flask_gained,
            flasks.flask_used,
            flasks.life_gained,
            flasks.life_used,
            flasks.mana_gained,
            flasks.mana_used,
            flasks.charm_gained,
            flasks.charm_used
        ),
        format!(
            "FlaskEffect={} CharmEffect={} CharmLimit={} FlaskChargeGen={} LifeFlaskChargeGen={} ManaFlaskChargeGen={} UtilityFlaskChargeGen={}",
            flasks.effect,
            flasks.charm_effect,
            flasks.charm_limit,
            flasks.charge_gen,
            flasks.life_charge_gen,
            flasks.mana_charge_gen,
            flasks.utility_charge_gen
        ),
        format!(
            "Str={str} Dex={dex} Int={int} ReqStr={rs} ReqDex={rd} ReqInt={ri} Life={} Mana={} Spirit={}",
            s.life, s.mana, s.spirit
        ),
        format!(
            "Armour={} Evasion={} EnergyShield={} Ward={}",
            s.armour, s.evasion, s.energy_shield, s.ward
        ),
        format!(
            "LifeRegen={} ManaRegen={} EnergyShieldRegen={}",
            s.life_regen, s.mana_regen, s.es_regen
        ),
    ];
    // The player flag also applies when the selected action is a
    // placement or a utility cast, both of which finish before hit fields.
    if s.can_armour_break
        || s.armour_break_per_hit > 0.
        || b.skills().iter().any(|g| {
            g.gems.iter().any(|gem| {
                matches!(
                    gem.skill.as_str(),
                    "SupportUulNetolsEmbracePlayer"
                        | "SupportBreachlordsRift"
                        | "SupportStyrnsFerocity"
                        | "ArmourBreakerPlayer"
                        | "ArmourPiercingBoltsAmmoPlayer"
                        | "PoisonBurstArrowPlayer"
                        | "ResonatingShieldPlayer"
                        | "GaleStrikePlayer"
                )
            })
        })
    {
        fields.push(format!("CanArmourBreak={}", u8::from(s.can_armour_break)));
    }
    let points = s.passives;
    if b.plan.allocated().nth(1).is_some()
        || points.extra + points.converted + points.weapon_bonus > 0
    {
        let [one, two, three] = points.sets;
        fields.push(format!("ExtraPoints={} WeaponSetPassivePoints={} PassivePointsToWeaponSetPoints={} PassivesUsed={} PassivesMax={} AscendancyUsed={} SocketsUsed={} WeaponSet1Used={one} WeaponSet2Used={two} WeaponSet3Used={three} WeaponSetMax={} RequiredLevel={}",
            points.extra, points.weapon_bonus, points.converted, points.used, points.maximum(), points.ascendancy, points.sockets, points.set_maximum(), points.required_level()));
    }
    if let Some(time) = s.action_time() {
        fields.push(format!("Time={time}"));
    }
    if let Some(gains) = s.non_hit_on_kill {
        for (res, gain) in pob_core::RESOURCES.into_iter().zip(gains) {
            fields.push(format!("{res}OnKill={gain}"));
        }
    }
    if let Some(durations) = s.leech_durations() {
        for (res, duration) in pob_core::RESOURCES.into_iter().zip(durations) {
            fields.push(format!("{res}LeechDuration={duration}"));
        }
    }
    // A negative value represents PoB's red warning for an unmet requirement.
    for ((attr, req), value) in ["Str", "Dex", "Int"]
        .into_iter()
        .zip(s.required_attributes)
        .zip(s.attributes)
    {
        let display = if req > 0 && req > value { -req } else { req };
        fields.push(format!("Req{attr}String={display}"));
    }
    fields.push(format!(
        "EnemyMarkLimit={} MaximumShock={} MaximumChill={} CurrentShock={} CurrentChill={}",
        s.mark_limit, s.maximum_shock, s.maximum_chill, s.shock_effect, s.chill_effect
    ));
    if s.maximum_shock_stacks > 1 {
        fields.push(format!("ShockStackCount={}", s.shock_stacks));
    }
    fields.push(format!(
        "PresenceRadiusMetres={} SurroundedRadiusMetres={}",
        s.presence_radius_metres, s.surrounded_radius_metres
    ));
    if let Some(factor) = s.presence_modifier {
        fields.push(format!("PresenceMod={factor}"));
    }
    for (i, element) in ["Fire", "Cold", "Lightning", "Chaos"].iter().enumerate() {
        fields.push(format!("{element}Resist={} {element}ResistTotal={} {element}ResistOverCap={} Missing{element}Resist={}",
            s.resistances[i],s.resist_totals[i],s.overcap[i],s.missing[i]));
    }
    if let Some(area) = &s.area {
        fields.push(format!("AreaOfEffectMod={}", area.multiplier));
        for (suffix, radius) in ["", "Secondary", "Tertiary"].into_iter().zip(area.radii) {
            if let Some(r) = radius {
                if suffix.is_empty()
                    && let (Some([a, b]), Some(other)) =
                        (area.conflicting_bases, area.alternative_radius)
                {
                    let (high, low) = if a > b { (r, other) } else { (other, r) };
                    fields.push(format!("RadiusBaseLow={} RadiusBaseHigh={} AreaOfEffectRadius={high}|{low} AreaOfEffectRadiusMetres={}|{}",a.min(b),a.max(b),high/10.,low/10.));
                    continue;
                }
                fields.push(format!(
                    "AreaOfEffectRadius{suffix}={r} AreaOfEffectRadius{suffix}Metres={}",
                    r / 10.
                ));
                if !suffix.is_empty() {
                    fields.push(format!("AreaOfEffectMod{suffix}={}", area.multiplier));
                }
            }
        }
    }
    if let Some(n) = s.smith_notables {
        fields.push(format!("AllocatedConnectedNotable={n}"));
    }
    if let Some(n) = s.linked_supports {
        fields.push(format!("LinkedSupports={n}"));
    }
    if let Some(t) = s.detonation_time {
        fields.push(format!("DetonationTime={t}"));
    }
    if let Some(effect) = s.blind_effect {
        fields.push(format!("BlindEffectMod={effect}"));
    }
    if let Some(fraction) = s.skill_movement {
        fields.push(format!(
            "MovementSpeedWhileUsingSkill={} MovementSpeedWhileUsingSkillPercent={}",
            s.movement_during_skill().unwrap(),
            fraction * 100.
        ));
    }
    if b.plan.contains(30996) || b.custom_mods().contains("Support Gems Socketed") {
        let [r, g, b] = s.support_gems;
        fields.push(format!(
            "RedSupportGems={r} GreenSupportGems={g} BlueSupportGems={b}"
        ));
    }
    if let Some(full) = &s.full_dps {
        assert!(full.unavailable.is_empty(), "{:?}", full.unavailable);
        fields.push(format!("FullDPS={} FullDotDPS={}", full.total, full.dot));
    }
    if let Some(d) = &s.secondary_decay {
        fields.push(format!(
            "DecayInflictedTotal={} DecayRemovedTotal={} DecayUptimeRatio={}",
            d.total, d.removed, d.uptime
        ));
    }
    if let Some(costs) = s.costs() {
        if costs.es != 0 || costs.es_per_second != 0. {
            fields.push(format!(
                "ESCost={} ESPerSecondCost={}",
                costs.es, costs.es_per_second
            ));
        }
        if costs.es_percent_per_second != 0. {
            fields.push(format!(
                "ESPercentPerSecondCost={}",
                costs.es_percent_per_second
            ));
        }
        if costs.mana_percent != 0. {
            fields.push(format!("ManaPercentCost={}", costs.mana_percent));
        }
        if costs.rage != 0 {
            fields.push(format!("RageCost={}", costs.rage));
            if costs.rage_per_second > 0. {
                fields.push(format!("RagePerSecondCost={}", costs.rage_per_second));
            }
        }
        if costs.ward != 0 || costs.ward_per_second != 0. {
            fields.push(format!(
                "WardCost={} WardPerSecondCost={}",
                costs.ward, costs.ward_per_second
            ));
        }
        if costs.mana_percent_per_second != 0.
            || costs.life_percent == 0. && costs.life_percent_per_second != 0.
        {
            fields.push(format!(
                "ManaPercentPerSecondCost={} LifePercentPerSecondCost={}",
                costs.mana_percent_per_second, costs.life_percent_per_second
            ));
        }
        if costs.life_percent != 0. {
            fields.push(format!(
                "LifePercentCost={} LifePercentPerSecondCost={}",
                costs.life_percent, costs.life_percent_per_second
            ));
        }
        fields.push(format!(
            "LifeCost={} ManaPerSecondCost={} LifePerSecondCost={}",
            costs.life, costs.mana_per_second, costs.life_per_second
        ));
    }
    for (key, r, maximum) in [
        ("Spirit", &s.spirit_reservation, s.spirit),
        ("Mana", &s.mana_reservation, s.mana),
        ("Life", &s.life_reservation, s.life),
    ] {
        fields.push(format!(
            "{key}Reserved={} {key}Unreserved={}",
            r.reserved, r.available
        ));
        if maximum > 0 {
            fields.push(format!(
                "{key}ReservedPercent={} {key}UnreservedPercent={}",
                r.percent, r.available_percent
            ));
        }
    }
    if let Some(x) = s.rage {
        fields.push(format!(
            "RageRegen={} RageRegenRecovery={} RageRegenPercent={}",
            x.regeneration, x.recovery, x.recovery_percent
        ));
        fields.push(format!(
            "Rage={} MaximumRage={} RageEffect={} InherentRageLoss={} InherentRageLossDelay={}",
            x.current, x.maximum, x.effect, x.loss, x.delay
        ));
    }
    let d = &s.defence;
    fields.push(format!("AvoidAllDamageFromHitsChance={}", d.avoid_all_hits));
    if let Some(effect) = s.elusive_effect {
        fields.push(format!("ElusiveEffectMod={effect}"));
    }

    fields.push(format!(
        "EnergyShieldOnSpellBlock={}",
        d.shield_on_spell_block
    ));
    for (i, name) in ["Attack", "Spell"].into_iter().enumerate() {
        fields.push(format!(
            "{name}DodgeChance={} {name}DodgeChanceOverCap={} Effective{name}DodgeChance={}",
            d.dodge[i],
            d.dodge_over[i],
            d.dodge[i].max(0.)
        ));
    }
    let protection = &d.protection;
    for ailment in &protection.ailments {
        let name = ailment.name;
        fields.push(format!(
            "{name}AvoidChance={} Self{name}Duration={} Self{name}Effect={}",
            ailment.avoid, ailment.duration, ailment.effect
        ));
    }
    for (key, value) in [
        ("BlindAvoidChance", protection.blind_avoid),
        ("ImpaleAvoidChance", protection.impale_avoid),
        ("SelfBlindDuration", protection.blind_duration),
        ("CurseAvoidChance", protection.curse_avoid),
        ("SilenceAvoidChance", protection.silence_avoid),
        ("CurseEffectOnSelf", protection.curse_effect),
        ("ExposureEffectOnSelf", protection.exposure_effect),
        ("WitherEffectOnSelf", protection.wither_effect),
        ("DebuffExpirationModifier", protection.debuff_expiration),
        ("LightRadiusMod", protection.light_radius),
        ("WeaponSwapSpeed", protection.swap_ms),
        ("WeaponSwapSpeedMod", protection.swap_factor),
        ("StunAvoidChance", protection.stun_avoid),
        ("SelfStunChance", protection.stun_chance),
        ("StunDuration", protection.stun_duration),
        ("BlockDuration", protection.block_duration),
        ("InterruptStunAvoidChance", protection.interrupt_avoid),
    ] {
        fields.push(format!("{key}={value}"));
    }

    fields.push(format!("LowestAttribute={} TotalAttr={} LowestOfArmourAndEvasion={} LowestOfMaximumLifeAndMaximumMana={}",
        str.min(dex).min(int),i64::from(str)+i64::from(dex)+i64::from(int),s.armour.min(s.evasion),s.life.min(s.mana)));
    for ((kind, n), rating) in ["Melee", "Projectile", "Spell", "SpellProjectile"]
        .into_iter()
        .zip(d.evade_by_type)
        .zip(d.evasion_by_type)
    {
        fields.push(format!("{kind}Evasion={rating}"));
        fields.push(format!("{kind}EvadeChance={n}"));
    }
    let [items, gems, weapons] = s.requirement_factors;
    fields.push(format!("GlobalItemAttributeRequirements={items} GlobalGemAttributeRequirements={gems} GlobalWeaponAttributeRequirements={weapons}"));
    for (key, n) in ["Armour", "Evasion", "EnergyShield", "Ward"]
        .into_iter()
        .zip(s.gear)
    {
        fields.push(format!("Gear:{key}={n}"));
    }
    if let Some(n) = s.armour_defence {
        fields.push(format!("RawArmourDefense={n}"));
    }
    for (kind, (life, percent)) in ["Spectre", "Totem", "Companion"].into_iter().zip(d.allies) {
        if percent != 0. {
            fields.push(format!(
                "Total{kind}Life={life} {kind}AllyDamageMitigation={percent}"
            ));
        }
    }
    fields.push(format!(
        "Nightguard={} ReservedNightguard={} UnreservedNightguard={}",
        d.nightguard,
        d.reserved_nightguard,
        d.nightguard - d.reserved_nightguard
    ));
    if d.aegis > 0. || d.elemental_aegis > 0. {
        fields.push(format!("sharedAegis={} sharedElementalAegis={} FireAegisDisplay={} ColdAegisDisplay={} LightningAegisDisplay={}",d.aegis,d.elemental_aegis,d.elemental_aegis,d.elemental_aegis,d.elemental_aegis));
    }
    if d.guard > 0. {
        fields.push(format!("sharedGuardAbsorb={}", d.guard));
    }
    fields.push(format!(
        "preventedLifeLossTotal={} LifeHitPool={} LifeRecoverable={} sharedMindOverMatter={}",
        d.prevented_life_loss, d.life_hit_pool, d.life_recoverable, d.mana_before_life
    ));
    fields.push(format!(
        "LowLifePercentage={} sharedManaEffectiveLife={} sharedMoMHitPool={}",
        d.low_life_percentage, d.mana_effective_life[0], d.mana_hit_pool[0]
    ));
    fields.push(format!(
        "LifeCancellableReservation={}",
        d.cancellable_life_percent
    ));
    for (key, rate) in ["Life", "Mana", "EnergyShield"]
        .into_iter()
        .zip(d.recovery_rate)
    {
        fields.push(format!("{key}RecoveryRateMod={rate}"));
    }
    fields.push(format!(
        "enemySkillTime={} BlockEffect={} SecondMinimalMaximumHitTaken={}",
        d.enemy_skill_time,
        100. - d.damage_on_block,
        d.second_minimum_max_hit()
    ));
    for (kind, cap) in Build::DAMAGE_TYPES.iter().zip(d.reduction_cap) {
        fields.push(format!("{kind}DamageReductionMax={cap}"));
    }
    if d.damage_on_block != 100. {
        fields.push(format!("DamageTakenOnBlock={}", d.damage_on_block));
    }
    for (i, kind) in Build::DAMAGE_TYPES.iter().enumerate() {
        fields.push(format!(
            "{kind}MindOverMatter={} {kind}TakenDotMult={} {kind}ManaEffectiveLife={} {kind}MoMHitPool={}",
            d.additional_mana_before_life[i], d.dot_multiplier[i], d.mana_effective_life[i+1],d.mana_hit_pool[i+1]
        ));
    }
    let mut build_degen = 0.;
    if let Some(dot) = &d.build_dot {
        build_degen = dot.taken.iter().sum::<f64>();
        fields.push(format!(
            "TotalBuildDegen={build_degen} TotalNetRegen={}",
            dot.net.iter().sum::<f64>()
        ));
        for (res, n) in ["Life", "Mana", "EnergyShield", "Ward"]
            .into_iter()
            .zip(dot.net)
        {
            fields.push(format!("Net{res}Regen={n}"));
        }
        for (kind, rate) in Build::DAMAGE_TYPES.into_iter().zip(dot.taken) {
            if rate > 0. {
                fields.push(format!("{kind}BuildDegen={rate}"));
            }
        }
    }
    if let Some(dot) = &d.incoming_dot {
        fields.push(format!(
            "TotalDegen={} ComprehensiveTotalNetRegen={}",
            build_degen + dot.taken.iter().sum::<f64>(),
            dot.net.iter().sum::<f64>()
        ));
        for (res, n) in ["Life", "Mana", "EnergyShield", "Ward"]
            .into_iter()
            .zip(dot.net)
        {
            fields.push(format!("ComprehensiveNet{res}Regen={n}"));
        }
        for (kind, rate) in Build::DAMAGE_TYPES.into_iter().zip(dot.taken) {
            if rate > 0. {
                fields.push(format!("{kind}EnemyDegen={rate}"));
            }
        }
    }
    if let Some(hit) = &d.incoming {
        let [fire, cold, lightning] = d.penetration;
        fields.push(format!("FireEnemyPen={fire} ColdEnemyPen={cold} LightningEnemyPen={lightning} PhysicalEnemyOverwhelm={}",hit.physical_overwhelm));
        fields.push(format!("ConfiguredEvadeChance={} EnemyCritChance={} CritExtraDamageReduction={} AvoidProjectilesChance={}",hit.evade,hit.crit_chance,hit.crit_reduction,hit.projectile_avoid));
        fields.push(format!(
            "NumberOfDamagingHits={} NumberOfMitigatedDamagingHits={}",
            hit.damaging_hits, hit.mitigated_hits
        ));
        for (i, kind) in Build::DAMAGE_TYPES.iter().enumerate() {
            fields.push(format!(
                "{kind}EnemyDamage={} {kind}TakenDamage={} {kind}TakenHitMult={} {kind}EffectiveAppliedArmour={} {kind}ResistTakenHitMulti={}",
                hit.enemy_damage[i], hit.shifted[i], hit.hit_multiplier[i],hit.applied_armour[i],hit.resistance_multiplier[i]
            ));
        }
        if let Some(loss) = hit.delayed_loss {
            fields.push(format!(
                "LifeLossLostAvg={} LifeLossLostMax={}",
                loss.average, loss.peak
            ));
        }
        if let Some(net) = hit.net_recoup {
            fields.push(format!(
                "netLifeRecoupAndLossLostOverTimeAvg={} netLifeRecoupAndLossLostOverTimeMax={}",
                net.average, net.peak
            ));
        }
        for (pool, values) in pob_core::RESOURCES.iter().zip(hit.recoup_percent) {
            for (kind, n) in std::iter::once("").chain(Build::DAMAGE_TYPES).zip(values) {
                fields.push(format!("{kind}{pool}Recoup={n}"));
            }
        }
        for (key, amount) in Build::DAMAGE_TYPES.iter().zip(hit.avoid) {
            fields.push(format!("Avoid{key}DamageChance={amount}"));
        }
        for (key, amount) in ["Life", "Mana", "EnergyShield", "Ward"]
            .iter()
            .zip(hit.on_block)
        {
            fields.push(format!("{key}OnBlock={amount}"));
        }
        for (key, entry) in pob_core::RESOURCES.iter().zip(hit.prevention) {
            if let Some(value) = entry {
                fields.push(format!("PhysicalDamageMitigated{key}PseudoRecoup={} PhysicalDamageMitigated{key}PseudoRecoupDuration={} Total{key}PseudoRecoup={}",value.percent,value.seconds,value.total));
            }
        }
        if let Some(recoup) = hit.recoup {
            for (key, value) in pob_core::RESOURCES.iter().zip(recoup) {
                fields.push(format!("Total{key}RecoupRecovery={} {key}RecoupRecoveryMax={} {key}RecoupRecoveryAvg={}",value.total,value.peak,value.average));
            }
            for (key, amount) in ["Physical", "Fire", "Cold", "Lightning", "Chaos"]
                .iter()
                .zip(hit.recoupable)
            {
                fields.push(format!("{key}RecoupableDamageTaken={amount}"));
            }
        }
        if hit.delayed > 0. {
            fields.push(format!("LifeLossLostOverTime={}", hit.delayed));
        }
        fields.push(format!(
            "totalEnemyDamage={} totalTakenDamage={} totalTakenHit={}",
            hit.total_enemy_damage(),
            hit.total_shifted(),
            hit.total_taken()
        ));
        fields.push(format!("totalEnemyDamageIn={} EnemyCritEffect={} ConfiguredNotHitChance={} ConfiguredDamageChance={} TotalNumberOfHits={} TotalEHP={} EHPSurvivalTime={}",hit.incoming.iter().sum::<f64>(),hit.crit_effect,hit.not_hit,hit.damage_chance,hit.hits,hit.ehp,hit.survival_time));
        for (kind, v) in ["Physical", "Fire", "Cold", "Lightning", "Chaos"]
            .into_iter()
            .zip(hit.taken)
        {
            fields.push(format!("{kind}TakenHit={v}"));
        }
    }
    if let Some(reduction) = d.hit_reduction {
        for (key, n) in Build::DAMAGE_TYPES.iter().zip(reduction) {
            fields.push(format!("{key}DamageReduction={n}"));
        }
    }
    if let Some(rate) = s.es_recharge {
        fields.push(format!("EnergyShieldRecharge={rate}"));
    }
    if let Some(delay) = d.recharge_delay {
        fields.push(format!("EnergyShieldRechargeDelay={delay}"));
    }
    if let Some(rate) = s.life_recharge {
        fields.push(format!("LifeRecharge={rate}"));
    }
    for (res, r) in ["Life", "Mana", "EnergyShield", "Ward"]
        .into_iter()
        .zip(&s.regeneration)
    {
        fields.push(format!(
            "{res}RegenRecovery={} {res}Degen={} {res}Recovery={} {res}RegenPercent={}",
            r.net, r.loss, r.recovery, r.percent
        ));
    }
    for (key, value) in [
        ("EnergyShieldRecoveryCap", d.es_recovery_cap),
        ("ProjectileBlockChance", d.projectile_block),
        ("SpellProjectileBlockChance", d.spell_projectile_block),
        ("EffectiveBlockChance", d.effective_block[0]),
        ("EffectiveProjectileBlockChance", d.effective_block[1]),
        ("EffectiveSpellBlockChance", d.effective_block[2]),
        ("EffectiveSpellProjectileBlockChance", d.effective_block[3]),
        ("EffectiveAverageBlockChance", d.average_block),
        ("EvadeChance", d.evade),
        ("DeflectionRating", d.deflection),
        ("DeflectChance", d.deflect_chance),
        ("DeflectEffect", d.deflect_effect),
        ("MovementSpeedMod", d.movement),
        ("ActionSpeedMod", d.action_speed),
        ("EffectiveMovementSpeedMod", d.effective_movement),
        ("ShieldBlockChance", d.shield_block),
        ("BlockChance", d.block),
        ("BlockChanceMax", d.block_max),
        ("BlockChanceOverCap", d.block_over),
        ("SpellBlockChance", d.spell_block),
        ("SpellBlockChanceMax", d.spell_block_max),
        ("SpellBlockChanceOverCap", d.spell_block_over),
        ("AddedFreezeThreshold", d.freeze_threshold_added),
        ("IncreasedFreezeThreshold", d.freeze_threshold_increase),
        ("StunThreshold", d.stun_threshold),
        ("AilmentThreshold", d.ailment_threshold),
        ("WardRegen", s.ward_regen),
    ] {
        fields.push(format!("{key}={value}"));
    }
    for (i, key) in pob_core::CHARGE_NAMES.into_iter().enumerate() {
        fields.push(format!("{key}ChargesMax={} {key}ChargesMin={} {key}Charges={} Removable{key}Charges={} {key}ChargesDuration={}",s.max_charges[i],s.min_charges[i],s.charges[i],s.removable_charges[i],s.charge_duration[i]));
    }
    for (i, key) in ["Physical", "Fire", "Cold", "Lightning", "Chaos"]
        .iter()
        .enumerate()
    {
        fields.push(format!(
            "{key}EnergyShieldBypass={} {key}TotalPool={} {key}TotalHitPool={} {key}MaximumHitTaken={} {key}DotEHP={}",
            d.es_bypass[i], d.pools[i], d.hit_pools[i], d.max_hit[i], d.dot_ehp[i]
        ));
    }
    // PoB writes these to the actor (the last damage pass for two weapons).
    let buildup = s
        .attack
        .as_ref()
        .map(|h| ("", &h.off.as_ref().unwrap_or(&h.main).ailments))
        .or_else(|| {
            s.spell
                .as_ref()
                .filter(|h| h.dot.is_none())
                .map(|h| ("", &h.ailments))
        })
        .into_iter()
        .chain(s.minion.as_ref().map(|m| ("Minion.", &m.ailments)));
    for (prefix, a) in buildup {
        for (key, v) in ["Freeze", "Electrocute", "HeavyStun", "Pin"]
            .iter()
            .zip(a.buildup)
        {
            fields.push(format!("{prefix}{key}BuildupAvg={v}"));
        }
    }
    if s.damage_summary().is_some() || s.non_hit_roll.is_some() {
        let [avg, max] = s.warcry_multipliers();
        fields.push(format!(
            "TheoreticalOffensiveWarcryEffect={avg} TheoreticalMaxOffensiveWarcryEffect={max}"
        ));
    }
    if let Some(d) = s.damage_summary() {
        if let Some(pools) = s.recovery() {
            for (res, r) in pob_core::RESOURCES.into_iter().zip(pools) {
                let (prefix, dual) = s.attack.as_ref().map_or(("", false), |attack| {
                    (
                        if attack.shield_attack {
                            "OffHand."
                        } else {
                            "MainHand."
                        },
                        attack.off.is_some(),
                    )
                });
                fields.push(format!(
                    "{prefix}{res}LeechBaseEffective={}",
                    r.base_effective[0]
                ));
                if dual {
                    fields.push(format!(
                        "OffHand.{res}LeechBaseEffective={}",
                        r.base_effective[1]
                    ));
                }
                for (stat, value) in [
                    ("OnHit", r.on_hit),
                    ("OnHitRate", r.on_hit_rate),
                    ("OnKill", r.on_kill),
                    ("LeechAmountAvg", r.average),
                    ("LeechInstances", r.instances),
                    ("LeechAmountInstant", r.instant),
                    ("LeechRateInstant", r.instant_rate),
                    ("LeechRateOverTime", r.over_time_rate),
                    ("LeechAmountTotal", r.amount),
                    ("LeechRateTotal", r.rate),
                    ("LeechAmountPerHit", r.per_hit),
                    (
                        if d.per_use {
                            "LeechGainPerHit"
                        } else {
                            "LeechGainRate"
                        },
                        r.gain(d.per_use),
                    ),
                ] {
                    fields.push(format!("{res}{stat}={value}"));
                }
            }
        }
        let dot = s.periodic_damage();
        let instance = dot.map_or(0., |v| v.instance_dps());
        fields.push(format!(
            "TotalDotInstance={instance} TotalDotCalcSection={instance}"
        ));
        if let Some(dot) = dot {
            fields.push(format!("TotalDot={instance}"));
            if dot.dps != 0. {
                fields.push(format!(
                    "{0}Dot={1} {0}DotEffMult={2}",
                    dot.element, dot.dps, dot.effective
                ));
            }
        }
        fields.push(format!(
            "TotalDotDPS={} CombinedDPS={} CullPercent={}",
            d.dot_dps, d.combined, d.cull_percent
        ));
    }
    {
        fields.push(format!(
            "EnemyCurseLimit={} CurseCount={}",
            s.curse_limit,
            s.curses.len()
        ));
        for (label, _) in &s.curses {
            let name = label
                .trim_start_matches("Minion ")
                .split(" · ")
                .next()
                .unwrap()
                .replace(' ', "");
            fields.push(format!("Curse.{name}=1"));
        }
    }
    for (name, v) in [
        ("Aura", s.aura_effect),
        ("Mark", s.mark_effect),
        ("Link", s.link_effect),
    ] {
        if let Some(n) = v {
            fields.push(format!("{name}EffectMod={n}"));
        }
    }
    if let Some(n) = s.combat_frenzy_cooldown {
        fields.push(format!("CombatFrenzyCooldown={n}"));
    }
    if let Some(n) = s.plague_bearer_capacity {
        fields.push(format!("PlagueBearerMaxDamage={n}"));
    }
    if s.additional_charge_chance != 0. {
        fields.push(format!(
            "AdditionalChargeChance={}",
            s.additional_charge_chance
        ));
    }
    for (kind, slots, consumed) in [
        ("Life", flasks.life_max, flasks.life_consumed),
        ("Mana", flasks.mana_max, flasks.mana_consumed),
    ] {
        for (i, capacity) in slots.into_iter().enumerate() {
            if let Some(n) = capacity {
                fields.push(format!(
                    "{kind}Flask{}MaxCharges={n} {kind}Flask{}Instant={}",
                    i + 1,
                    i + 1,
                    flasks.instant[i]
                ));
                if kind == "Life" {
                    fields.push(format!(
                        "LifeFlask{}InstantES={}",
                        i + 1,
                        flasks.instant_energy_shield[i]
                    ));
                }
            }
        }
        if consumed != 0. {
            fields.push(format!("{kind}FlaskChargeConsumed={consumed}"));
        }
    }
    let enemy_regen = |prefix: &str| {
        let [life, mana, es] = s.enemy_regeneration;
        format!(
            "{prefix}EnemyLifeRegen={life} {prefix}EnemyManaRegen={mana} {prefix}EnemyEnergyShieldRegen={es}"
        )
    };
    if let Some(roll) = &s.non_hit_roll {
        fields.push(format!("CullPercent={}", roll.cull_percent));
        fields.push(format!("HitChance={} CritChance={} CritMultiplier={} Repeats={} EnemyAilmentThreshold={} FreezeDurationMod={}",roll.hit_chance,roll.crit_chance,roll.crit_multiplier,roll.repeats,roll.ailment_threshold,roll.freeze_duration_mod));
        let prefix = if let Some(weapon) = &roll.weapon {
            fields.push(format!("MainHand.Accuracy={} MainHand.AccuracyHitChance={} MainHand.HitChance={} MainHand.CritChance={} MainHand.CritMultiplier={} MainHand.Speed={}",weapon.accuracy,weapon.accuracy_hit_chance,roll.hit_chance,roll.crit_chance,roll.crit_multiplier,weapon.speed));
            "MainHand."
        } else {
            ""
        };
        fields.push(format!(
            "{prefix}CritEffect={} {prefix}EnemyStunThresholdMod={} {prefix}EnemyStunDuration={}",
            roll.crit_effect, roll.stun_threshold_mod, roll.stun_duration
        ));
        fields.push(enemy_regen(prefix));
    }
    if let Some([time, speed]) = s.hit_timing {
        fields.push(format!("HitTime={time} HitSpeed={speed}"));
    }
    if let Some(cd) = s.effective_cooldown {
        fields.push(format!("EffectiveCooldown={cd}"));
    }
    if let Some(n) = s.strike_targets {
        fields.push(format!("StrikeTargets={n}"));
    }
    if let Some(n) = s.weapon_range_metres {
        fields.push(format!("WeaponRangeMetre={n}"));
    }
    if let Some(n) = s.parry_magnitude {
        fields.push(format!("ParryDebuffMagnitudeMod={n}"));
    }
    if let Some([close, projectile]) = s.parry_range {
        fields.push(format!(
            "ParryRangeNonProj={close} ParryRangeProj={projectile}"
        ));
    }
    if let Some(n) = s.active_minion_limit {
        fields.push(format!("ActiveMinionLimit={n}"));
    }
    if let Some(n) = s.summoned_per_cast {
        fields.push(format!("SummonedMinionsPerCast={n}"));
    }
    if let Some(n) = s.minion_revival_time {
        fields.push(format!("MinionRevivalSpeed={n}"));
    }
    if let Some(n) = s.ice_crystal_life {
        fields.push(format!("IceCrystalLife={n}"));
    }
    if let Some(m) = &s.duration_modifiers {
        fields.push(format!(
            "DurationMod={} TotemDurationMod={}",
            m.primary, m.totem
        ));
    }
    if let Some(burst) = s.burst() {
        fields.push(format!(
            "Repeats={} AverageBurstHits={} AverageBurstDamage={}",
            burst.repeats, burst.hits, burst.damage
        ));
    }
    if let Some((uptime, factor)) = s.boosted_attack() {
        fields.push(format!("BoostedAttackUptimeRatio={uptime} BoostedAttackAvgDmg={factor} BoostedAttackMaxHitEffect={factor} BoostedAttackHitEffect={}",factor*uptime/100.));
    }
    if let Some(level) = s.gem_level() {
        fields.push(format!("GemLevel={level}"));
    }
    if let Some(q) = s.gem_quality {
        fields.push(format!("GemQuality={q}"));
    }
    if let Some(n) = s.spirit_reserved_mod {
        fields.push(format!("SpiritReservedMod={n}"));
    }
    if let Some(n) = s.stored_uses {
        fields.push(format!("StoredUses={n}"));
    }
    let t = &s.totem_resists;
    for (i, element) in ["Fire", "Cold", "Lightning", "Chaos"].iter().enumerate() {
        let (value, total, cap) = (t.resistances[i], t.totals[i], t.caps[i]);
        fields.push(format!("Totem{element}Resist={value} Totem{element}ResistTotal={total} Totem{element}ResistOverCap={} MissingTotem{element}Resist={}",(total-cap).max(0),(cap-value).max(0)));
    }
    if let Some((limit, summoned)) = s.totem_counts() {
        fields.push(format!(
            "ActiveTotemLimit={limit} TotemsSummoned={summoned}"
        ));
    }
    if let Some(t) = s.totem {
        fields.push(format!(
            "TotemPlacementTime={} TotemLifeMod={}",
            t.placement_time, t.life_modifier
        ));
        fields.push(format!(
            "TotemPlacementSpeed={} TotemDuration={} TotemLife={}",
            t.placement_rate, t.duration, t.life
        ));
        if let Some(cd) = t.placement_cooldown {
            fields.push(format!("Cooldown={cd}"));
        }
        if let Some(place) = t.placement {
            fields.push(format!(
                "Speed={} TotalDPS=0 ManaCost={}",
                place.speed, place.costs.mana
            ));
            return fields.join(" ");
        }
    }
    if s.warcry_time.is_some() || s.infernal.is_some() {
        fields.push(format!(
            "WarcryPower={} WarcryBuffPower={}",
            s.warcry_power, s.warcry_buff_power
        ));
    }
    if let Some(effect) = s.warcry_effect {
        fields.push(format!("WarcryEffectMod={effect}"));
    }
    if let Some(time) = s.warcry_time {
        fields.push(format!("WarcryCastTime={time}"));
    }
    for (i, key) in ["Duration", "DurationSecondary", "DurationTertiary"]
        .iter()
        .enumerate()
    {
        if let Some(value) = s.skill_uptime[i] {
            fields.push(format!("{key}Uptime={value}"));
        }
        if i == 0
            && (s.warcry_duration.is_some() || s.spell.as_ref().is_some_and(|h| h.dot.is_some()))
        {
            continue;
        }
        if let Some(value) = s.skill_durations[i] {
            fields.push(format!("{key}={value}"));
        }
    }
    if let Some(remnant) = &s.remnant {
        fields.push(format!(
            "RemnantEffectMod={} RemnantsAffectAllies={}",
            remnant.effect,
            u8::from(remnant.allies)
        ));
        if let Some(n) = remnant.life {
            fields.push(format!("LifeGainPerRemnant={n}"));
        }
        if let Some(n) = remnant.mana {
            fields.push(format!("ManaGainPerRemnant={n}"));
        }
        if let Some([chaos, life, mana]) = remnant.flames {
            fields.push(format!(
                "ChaosGainPerFlame={chaos} BreachFlameLifeLeech={life} BreachFlameManaLeech={mana}"
            ));
        }
    }
    if let Some(n) = s.stone_limit {
        fields.push(format!("ActiveSkitteringStoneLimit={n}"));
    }
    if let Some(duration) = s.warcry_duration {
        fields.push(format!("Duration={duration}"));
    }
    if let Some(curse) = &s.curse {
        fields.push(format!(
            "CurseEffectMod={} CurseDelayBase={} CurseDelay={}",
            curse.effect, curse.base_delay, curse.delay
        ));
    }
    if let Some(u) = s.utility {
        if let Some(rate) = u.channel_speed {
            fields.push(format!("ChannelSpeed={rate}"));
        }
        if let Some(time) = u.channel_time {
            fields.push(format!("ChannelTime={time}"));
        }
        fields.push(format!(
            "Speed={} ManaCost={} TotalDPS=0",
            u.speed, u.costs.mana
        ));
        if let Some(t) = u.duration {
            fields.push(format!("Duration={t}"));
        }
        if let Some(t) = u.cooldown {
            fields.push(format!("Cooldown={t}"));
        }
        if s.minion.is_none() && s.energy_trigger.is_none() {
            return fields.join(" ");
        }
    }
    if let Some(t) = &s.empowered {
        let factor = 1. + t.increased / 100.;
        fields.push(format!("ExertedAttackUptimeRatio={} ExertedAttackAvgDmg={factor} ExertedAttackHitEffect={} ExertedAttackMaxHitEffect={factor}",t.uptime,factor*t.uptime/100.));
    }
    if let Some(t) = &s.ancestral {
        let name = t.source;
        fields.push(format!("{name}UptimeRatio={} Avg{name}DamageEffect={} Max{name}DamageEffect={} {name}DamageEffect={}",t.uptime,t.average,t.maximum,t.selected));
        fields.push(format!(
            "Avg{name}Damage={} {name}DamageMultiplier={}",
            t.bonus, t.bonus
        ));
        if let Some(cd) = t.cooldown {
            let key = if t.targets.is_some() {
                "AncestralCall"
            } else {
                "FistOfWar"
            };
            fields.push(format!("{key}Cooldown={cd}"));
        }
        if let Some(avg) = t.fist_average {
            let selected = if b.warcry_max_hit() { t.maximum } else { avg };
            fields.push(format!("AvgFistOfWarDamageEffect={avg} MaxFistOfWarDamageEffect={} FistOfWarDamageEffect={selected} AvgFistOfWarDamage={} FistOfWarDamageMultiplier={} AncestralEmpowermentDamageMultiplier={}",t.maximum,t.bonus,t.bonus,t.bonus));
        }
    }
    // No skill in the pinned data supplies NumAncestralExerts or
    // NumSeismicExerts. Check that assumption directly against PoB.
    if let Some(cry) = s.ancestral_cry {
        fields.push(format!("AncestralCryCastTime={} AncestralCryDuration={} AncestralCryCooldown={} AncestralExertsCount=0 AncestralUpTimeRatio=0",cry.cast_time,cry.duration,cry.cooldown));
    }
    if let Some(cry) = s.seismic {
        fields.push(format!(
            "SeismicCryCastTime={} SeismicCryDuration={} SeismicCryCooldown={} SeismicExertsCount=0 SeismicUpTimeRatio=0",
            cry.cast_time, cry.duration, cry.cooldown
        ));
    }
    if let Some(cry) = s.infernal {
        fields.push(format!("InfernalCryCastTime={} InfernalCryDuration={} InfernalCryCooldown={} InfernalEmpoweredCount={} InfernalCryUptimeRatio={}",cry.cast_time,cry.duration,cry.cooldown,cry.count,cry.uptime));
    }
    if let Some(t) = s
        .attack
        .as_ref()
        .and_then(|a| a.trigger)
        .or_else(|| s.spell.as_ref().and_then(|s| s.trigger))
    {
        fields.push(format!(
            "EffectiveSourceRate={} SkillTriggerRate={} TriggerRateCap={}",
            t.source_rate, t.rate, t.cap
        ));
        if t.cap.is_finite() {
            assert_eq!(s.effective_cooldown, Some(t.effective_cooldown));
        }
    }
    if s.unconfigured_trigger {
        fields.push("TriggerUsesOwnRate=1".into());
    }
    if let Some(t) = s.energy_trigger {
        if t.maximum == 0. {
            fields.push(format!("SkillTriggerRate={}", t.rate));
        } else {
            fields.push(format!(
                "MaxEnergy={} EnergyPerSecond={} SkillTriggerRate={}",
                t.maximum, t.per_second, t.rate
            ));
            if let Some(cap) = t.cap {
                fields.push(format!("TriggerRateCap={cap}"));
            }
        }
    }
    if let Some(seals) = &s.seals {
        fields.push(format!(
            "SealMax={} SealCooldown={} TimeMaxSeals={} DpsMultiplier={}",
            seals.maximum, seals.cooldown, seals.time_to_full, seals.dps_multiplier
        ));
    }
    if let Some(multi) = s.barrage_multiplier {
        fields.push(format!("DpsMultiplier={multi}"));
    }
    if let Some(n) = s.native_seals {
        fields.push(format!("NativeSealCount={n}"));
    }
    if s.armour_break_per_hit > 0. {
        fields.push(format!("ArmourBreakPerHit={}", s.armour_break_per_hit));
    }
    if let Some(chains) = &s.chains {
        fields.push(format!("ChainMaxString={}", chains.maximum));
        fields.push(format!(
            "ChainMax={} Chain={} ChainRemaining={} TerrainChain={}",
            chains.maximum, chains.used, chains.remaining, chains.terrain_chance
        ));
    }
    if let Some(proj) = &s.projectiles {
        fields.push(format!(
            "ProjectileCount={} TwoAdditionalProjectiles={} PierceCount={}",
            proj.count,
            proj.two_additional_chance,
            proj.pierce.unwrap_or_default()
        ));
        let display = match proj.pierce {
            None => -1.,
            Some(_) if proj.pierce_all => f64::INFINITY,
            Some(count) => count,
        };
        fields.push(format!("PierceCountString={display}"));
        if proj.pierce.is_some() {
            fields.push(format!("PiercedCount={}", proj.pierced));
        }
        if let Some(split) = proj.split {
            fields.push(format!("SplitCount={split} SplitCountString={split}"));
        }
        if let Some(forks) = proj.forks {
            fields.push(format!(
                "ForkCountMax={forks} ForkCountString={forks} ForkedCount={} ForkRemaining={}",
                proj.forked,
                forks - proj.forked
            ));
        }
    }
    if let Some(speed) = s.projectile_speed {
        fields.push(format!("ProjectileSpeedMod={speed}"));
    }
    if let Some(attack) = s.attack {
        fields.push(format!(
            "Speed={} AverageDamage={} TotalDPS={} ManaCost={}",
            attack.speed, attack.average_damage, attack.dps, attack.mana_cost
        ));
        if let Some(time) = attack.perfect_timing {
            fields.push(format!("PerfectTiming={time}"));
        }
        if let Some(time) = attack.channel_time {
            fields.push(format!("ChannelTime={time}"));
        }
        if let Some(x) = &attack.crossbow {
            let shots = x
                .effective_bolts
                .map_or_else(|| "unlimited".into(), |n| n.to_string());
            fields.push(format!(
                "FiringRate={} BoltCount={} EffectiveBoltCount={shots} TotalFiringTime={}",
                x.firing_rate, x.bolts, x.firing_time,
            ));
            fields.push(format!(
                "ReloadTime={} ReloadRate={} EffectiveReloadTime={}",
                x.reload_time, x.reload_rate, x.effective_reload_time,
            ));
            fields.push(format!(
                "ChanceToNotConsumeAmmo={} ChanceToReloadInstantly={}",
                x.conserve_chance, x.instant_chance,
            ));
        }
        if let Some(cd) = attack.cooldown {
            fields.push(format!("Cooldown={cd}"));
        }
        fields.push(format!(
            "CritChance={} CritMultiplier={} AccuracyHitChance={} HitChance={}",
            attack.crit_chance(),
            attack.crit_multiplier(),
            attack.accuracy_hit_chance(),
            attack.hit_chance(),
        ));
        ailment_totals(
            &mut fields,
            "",
            &attack.main.ailments,
            attack.off.as_ref().map(|o| &o.ailments),
        );
        let main = &attack.main.ailments;
        let off = attack.off.as_ref().map(|o| &o.ailments);
        for (key, dot, other) in [
            ("Ignite", &main.burning, off.map(|o| &o.burning)),
            ("Poison", &main.poisoning, off.map(|o| &o.poisoning)),
            ("Bleed", &main.bleeding, off.map(|o| &o.bleeding)),
        ] {
            if let (Some(other), Some(hand)) = (other, &attack.off)
                && (dot.maximum > 0. || other.maximum > 0.)
            {
                let (limit, damage) =
                    dot.alternating_totals(other, [attack.main.hit_chance, hand.hit_chance]);
                fields.push(format!("{key}StacksMax={limit}"));
                if let Some(value) = damage {
                    fields.push(format!("{key}Damage={value}"));
                }
            }
            if let Some(chance) = dot.combined_chance(other) {
                fields.push(format!("{key}Chance={chance}"));
            }
            if let Some(rate) = dot.combined_dps(other) {
                fields.push(format!("{key}DPS={rate}"));
            }
        }
        let primary = if attack.shield_attack {
            "OffHand"
        } else {
            "MainHand"
        };
        for (hand, h) in [(primary, &attack.main)]
            .into_iter()
            .chain(attack.off.as_ref().map(|o| ("OffHand", o)))
        {
            hit_breakdown(&mut fields, &format!("{hand}."), &h.breakdown);
            fields.push(enemy_regen(&format!("{hand}.")));
            ailments(&mut fields, &format!("{hand}."), &h.ailments);
            fields.push(format!("{hand}.Accuracy={} {hand}.AccuracyHitChance={} {hand}.HitChance={} {hand}.CritChance={} {hand}.CritMultiplier={} {hand}.Speed={} {hand}.AverageHit={} {hand}.AverageDamage={}",h.accuracy,h.accuracy_hit_chance,h.hit_chance,h.crit_chance,h.crit_multiplier,h.speed,h.average_hit,h.average_damage));
            for (t, [min, max]) in ["Physical", "Fire", "Cold", "Lightning", "Chaos"]
                .iter()
                .zip(h.damage)
            {
                fields.push(format!("{hand}.{t}Min={min} {hand}.{t}Max={max}"));
            }
        }
    } else if let Some(load) = s.loading {
        fields.push(format!(
            "Speed={} TotalDPS={} ManaCost={}",
            load.speed, load.dps, load.mana_cost
        ));
    } else if !b.skills().is_empty()
        && (s.spell.is_some()
            || (s.minion.is_none()
                && !b
                    .skills()
                    .get(b.main_skill())
                    .and_then(|group| group.gems.first())
                    .is_some_and(|g| game().has_reservation(&g.skill))))
    {
        fields.push(enemy_regen(""));
        let hit = s
            .spell
            .expect("expected a supported spell in this comparison");
        if let Some(n) = hit.overlaps {
            fields.push(format!("TriggerOverlaps={n}"));
        }
        if let Some(time) = hit.channel_time {
            fields.push(format!("ChannelTime={time}"));
        }
        if let Some(n) = hit.corrupted_blood {
            fields.push(format!("CorruptedBloodAmount={n}"));
        }
        if let Some(d) = &hit.decay {
            fields.push(format!(
                "DecayInflicted={} DecayInflictedTotal={} DecayRemovedTotal={} DecayUptimeRatio={}",
                d.inflicted, d.total, d.removed, d.uptime
            ));
        }
        if let Some(time) = hit.dot.as_ref().and_then(|dot| dot.duration) {
            fields.push(format!("Duration={time}"));
        }
        hit_breakdown(&mut fields, "", &hit.breakdown);
        ailments(&mut fields, "", &hit.ailments);
        ailment_totals(&mut fields, "", &hit.ailments, None);
        for (kind, [min, max]) in ["Physical", "Fire", "Cold", "Lightning", "Chaos"]
            .iter()
            .zip(hit.damage)
        {
            fields.push(format!("{kind}Min={min} {kind}Max={max}"));
        }
        if let Some(cd) = hit.cooldown {
            fields.push(format!("Cooldown={cd}"));
        }
        fields.push(format!(
            "HitChance={} AverageDamage={} CritChance={} CritMultiplier={} Speed={} AverageHit={} TotalDPS={} ManaCost={}",
            hit.hit_chance,
            hit.average_damage,
            hit.crit_chance,
            hit.crit_multiplier,
            hit.speed,
            hit.average_hit,
            hit.dps,
            hit.mana_cost
        ));
    }
    if s.minions_in_presence > 0 || b.minions_in_presence().is_some() {
        fields.push(format!("MinionPresenceCount={}", s.minions_in_presence));
    }
    if let Some(m) = s.minion {
        if let Some(r) = m.rage {
            fields.push(format!("Minion.Rage={} Minion.MaximumRage={} Minion.RageEffect={} Minion.InherentRageLoss={} Minion.InherentRageLossDelay={}",r.current,r.maximum,r.effect,r.loss,r.delay));
        }
        if let Some(cd) = m.summon_cooldown {
            fields.push(format!("Cooldown={cd}"));
        }
        if let Some(cast) = &m.cast {
            fields.push(format!(
                "Speed={} ManaCost={} TotalDPS=0",
                cast.speed, cast.costs.mana
            ));
        }
        if !m.periodic.is_empty() {
            let rate = m.periodic_dps();
            fields.push(format!("Minion.TotalDot={rate} Minion.TotalDotInstance={rate} Minion.TotalDotCalcSection={rate}"));
            for dot in &m.periodic {
                fields.push(format!(
                    "Minion.{0}Dot={1} Minion.{0}DotEffMult={2}",
                    dot.element, dot.dps, dot.effective
                ));
            }
        }
        ailments(&mut fields, "MinionHit.", &m.ailments);
        ailment_totals(&mut fields, "Minion.", &m.ailments, None);
        for (kind, [min, max]) in ["Physical", "Fire", "Cold", "Lightning", "Chaos"]
            .into_iter()
            .zip(m.damage)
        {
            fields.push(format!(
                "MinionHit.{kind}Min={min} MinionHit.{kind}Max={max}"
            ));
        }
        fields.push(format!(
            "Minion.LifeRegen={0} Minion.LifeRegenRecovery={0}",
            m.life_regen
        ));
        if m.fire_degen > 0. {
            fields.push(format!(
                "Minion.NetLifeRegen={0} Minion.TotalBuildDegen={1} Minion.FireBuildDegen={1}",
                m.net_life_regen(),
                m.fire_degen
            ));
        }
        fields.push(format!("Minion.DeflectionRating={}", m.deflection));
        fields.push(format!("Minion.Life={} Minion.EnergyShield={} Minion.Armour={} Minion.Evasion={} Minion.BlockChance={}",m.life,m.energy_shield,m.armour,m.evasion,m.block));
        for (key, n) in ["Fire", "Cold", "Lightning", "Chaos"]
            .into_iter()
            .zip(m.resistances)
        {
            fields.push(format!("Minion.{key}Resist={n}"));
        }
        fields.push(format!("Minion.Speed={} Minion.HitChance={} Minion.CritChance={} Minion.CritMultiplier={} Minion.AverageDamage={} Minion.TotalDPS={}",m.speed,m.hit_chance,m.crit_chance,m.crit_multiplier,m.average_damage,m.dps));
    }
    fields.join(" ")
}
fn configured(b: &Build, inputs: &str, custom: &str) -> Build {
    let prior = b.custom_mods();
    let xml = b.xml().replace(r#"<ConfigSet id="1" />"#,r#"<ConfigSet id="1"></ConfigSet>"#)
        .replacen("</ConfigSet>",&format!(r#"{inputs}<CustomModifierBlock enabled="true" title="Fixture">{custom}</CustomModifierBlock></ConfigSet>"#),1);
    let b = Build::import(&xml).unwrap();
    let expected = if prior.is_empty() {
        custom.to_string()
    } else {
        format!("{prior}\n{custom}")
    };
    assert_eq!(b.custom_mods(), expected);
    b
}

fn spell_sample() -> Build {
    let mut b = Build::default();
    b.set_level(85);
    let gloves = b.add_item("Rarity: RARE\nStorm Fist\nRuneforged Adherent Cuffs\nQuality: 20\nImplicits: 0\n31% increased Armour and Energy Shield\n+17 to maximum Energy Shield\n+51 to maximum Life").unwrap();
    b.equip(&gloves, Some("Gloves"));
    let gem = |id: &str| game().gems.iter().find(|g| g.skill == id).unwrap();
    b.add_gem(gem("SparkPlayer"), None).unwrap();
    b.add_gem(gem("SupportRapidCastingPlayerTwo"), Some(0))
        .unwrap();
    let mut b = configured(
        &b,
        "",
        "Regenerate 2% of maximum Energy Shield per second\n13% increased Energy Shield Recovery rate\n17% increased Life Recovery rate\nRegenerate 1.5% of maximum Life per second\n50% less Mana Recovery Rate\n18% increased maximum Runic Ward\n22% increased Spell Damage\n20% reduced Mana Cost of Skills",
    );
    b.set_enemy("Boss");
    b
}

fn gear_cases() {
    let mut b = Build::default();
    let ring=b.add_item("Rarity: RARE\nParity Loop\nGold Ring\nImplicits: 0\n+137 to maximum Life\n+17% to Fire and Cold Resistances\n+161% to all Elemental Resistances\n+3% to Maximum Fire Resistance\n+22% to Maximum Cold Resistance\n+31% to Chaos Resistance").unwrap();
    b.equip(&ring, Some("Ring 1"));
    emit(&b);
    let helm=b.add_item("Rarity: RARE\nIron Crown\nRusted Greathelm\nQuality: 20\nImplicits: 0\n+13 to Armour\n33% increased Armour\n+15 to maximum Energy Shield").unwrap();
    b.equip(&helm, Some("Helmet"));
    let focus=b.add_item("Rarity: RARE\nParity Heart\nTwig Focus\nQuality: 20\nImplicits: 0\n+17 to maximum Energy Shield\n37% increased Energy Shield").unwrap();
    b.equip(&focus, Some("Weapon 2 Swap"));
    let b = configured(
        &b,
        "",
        "34% increased Armour and Evasion\n+100 to Evasion Rating\n20% increased maximum Energy Shield\nRegenerate 2% of maximum Life per second\n20% increased Mana Regeneration Rate\n12.7 Life Regeneration per second\n10% increased Energy Shield Recharge Rate",
    );
    emit(&b);
    let swap = Build::import(&b.xml().replace("weaponSet=\"1\"", "weaponSet=\"2\"")).unwrap();
    let bonus = "70% increased Energy Shield from Equipped Helmet\n40% increased Energy Shield from Equipped Focus\n100% increased Armour, Evasion and Energy Shield from Equipped Shield\n+33 to maximum Energy Shield";
    for build in [&b, &swap] {
        let boosted = configured(build, "", bonus);
        assert_eq!(boosted.calculate().gear, build.calculate().gear);
        emit(&boosted);
    }
    assert_ne!(b.calculate().energy_shield, swap.calculate().energy_shield);
    emit(&swap);
}

fn reservation_sample() -> Build {
    let mut b = Build::default();
    b.set_level(85);
    for (id, group) in [
        ("ArcticArmourPlayer", None),
        ("SupportClarityPlayer", Some(0)),
        ("SupportVitalityPlayer", Some(0)),
        ("BlasphemyPlayer", None),
        ("DespairPlayer", Some(1)),
        ("SupportAtzirisCommunionPlayer", Some(1)),
    ] {
        support_or_skill(&mut b, id, group);
    }
    b
}
fn support_or_skill(b: &mut Build, id: &str, group: Option<usize>) {
    let gem = game()
        .gems
        .iter()
        .find(|g| g.skill == id)
        .unwrap_or_else(|| panic!("{id}"));
    b.add_gem(gem, group).unwrap();
}
fn remnant_hit_cases() {
    for link in ["SupportInterludePlayer", "SupportSelflessRemnantsPlayer"] {
        for reverse in [false, true] {
            let mut b = attack("Wooden Club", "BoneshatterPlayer", true);
            let mut links = ["SupportRipPlayer", link];
            if reverse {
                links.reverse();
            }
            for id in links {
                support(&mut b, id);
            }
            let stats = b.calculate();
            assert!(stats.remnant.is_some(), "{:?}", stats.omitted);
            emit(&b);
        }
    }
    for id in [
        "FrostBombPlayer",
        "OrbOfStormsPlayer",
        "LightningWarpPlayer",
        "EngulfedInDarknessFromHitWithChaosSkillsPlayer",
    ] {
        let b = if id == "EngulfedInDarknessFromHitWithChaosSkillsPlayer" {
            attack("Shortsword", id, true)
        } else {
            stage_sample(id, 1, 0)
        };
        emit(&b);
        for link in [
            "SupportInterludePlayer",
            "SupportInterludePlayerTwo",
            "SupportInterludePlayerThree",
            "SupportSelflessRemnantsPlayer",
        ] {
            let mut c = b.clone();
            support(&mut c, link);
            emit(&c);
        }
    }
}
fn shared_remnant_cases() {
    let mut reversed = minion_sample("SummonSkeletalBrutesPlayer", 20, 0);
    add_linked_group(
        &mut reversed,
        "SanguineRevelryPlayer",
        "SupportSelflessRemnantsPlayer",
        true,
    );
    reversed.set_rage(12);
    reversed.set_minion_rage(20);
    emit(&reversed);
    let mut b = minion_sample("SummonSkeletalBrutesPlayer", 20, 0);
    add_decay_gem(&mut b, "SanguineRevelryPlayer", 20, None);
    b.set_rage(12);
    b.select_skill(0);
    for n in [0, 20, 40] {
        b.set_minion_rage(n);
        emit(&b);
        let mut shared = b.clone();
        support_or_skill(&mut shared, "SupportSelflessRemnantsPlayer", Some(1));
        shared.select_skill(0);
        emit(&shared);
    }
    let class = game().classes.iter().find(|c| c.name == "Monk").unwrap();
    let mut b = stage_sample("FireballPlayer", 1, 0);
    b.plan = Plan::new(class.id).unwrap();
    b.plan
        .select_ascendancy(
            class
                .ascendancies
                .iter()
                .position(|a| a.name == "Acolyte of Chayula")
                .unwrap()
                + 1,
        )
        .unwrap();
    b.plan.toggle(50098, 1).unwrap();
    for level in [1, 27, 65, 85, 100] {
        b.set_level(level);
        emit(&b);
        emit(&configured(
            &b,
            "",
            "Effect and Duration of Flames of Chayula on you is doubled",
        ));
    }
}
fn remnant_cases() {
    remnant_hit_cases();
    shared_remnant_cases();
    for id in [
        "IntoTheBreachPlayer",
        "ManaRemnantsPlayer",
        "LifeRemnantsPlayer",
        "SanguineRevelryPlayer",
        "AncientGiftsPlayer",
    ] {
        for (level, q, link) in [
            (1, 0, None),
            (9, 13, Some("SupportInterludePlayer")),
            (20, 20, Some("SupportInterludePlayerTwo")),
            (20, 0, Some("SupportInterludePlayerThree")),
        ] {
            let mut b = stage_sample(id, 1, q);
            let mut gem = b.skills()[0].gems[0].clone();
            gem.level = level;
            b.update_gem(0, 0, &gem);
            if let Some(link) = link {
                support(&mut b, link);
            }
            emit(&b);
            support(&mut b, "SupportSelflessRemnantsPlayer");
            emit(&configured(
                &b,
                "",
                "Remnants you create have 25% increased effect",
            ));
        }
    }
    for mut b in [
        stage_sample("FireballPlayer", 1, 0),
        attack("Heavy Bow", "LightningArrowPlayer", false),
        stage_sample("SummonSkeletalSnipersPlayer", 1, 0),
    ] {
        b.set_level(85);
        b.include_in_full_dps(0, true);
        add_decay_gem(&mut b, "IntoTheBreachPlayer", 20, None);
        b.select_skill(0);
        emit(&b);
        for n in [0, 3, 10, 15] {
            b.set_skill_counter("purpleFlameStacks", n);
            emit(&b);
        }
        for line in [
            "Effect and Duration of Flames of Chayula on you is doubled",
            "All Flames of Chayula that you manifest are Blue",
            "All Flames of Chayula that you manifest are Red",
            "All Flames of Chayula that you manifest are Purple",
            "Remnants you create have 75% reduced effect",
        ] {
            emit(&configured(&b, "", line));
        }
        support_or_skill(&mut b, "SupportSelflessRemnantsPlayer", Some(1));
        b.select_skill(0);
        emit(&b);
        emit(&configured(
            &b,
            "",
            "Effect and Duration of Flames of Chayula on you is doubled",
        ));
    }
}
fn heavy_armour_cases() {
    let mut b = stage_sample("FireballPlayer", 1, 0);
    let bonus = "Gain Armour equal to 150% of total Strength Requirements of Equipped Boots, Gloves and Helmet";
    for (slot, name, mods) in [
        ("Helmet", "Ancient Visor", ""),
        (
            "Boots",
            "Blacksteel Sabatons",
            "25% reduced Attribute Requirements",
        ),
        ("Gloves", "Ancient Mitts", "+50 Strength Requirement"),
        ("Body Armour", "Abyssal Cuirass", ""),
    ] {
        let id = b
            .add_item(&format!("Rarity: RARE\nTest\n{name}\nImplicits: 0\n{mods}"))
            .unwrap();
        b.equip(&id, Some(slot));
        emit(&b);
        emit(&configured(&b, "", bonus));
    }
    for other in [
        "Equipment and Skill Gems have 25% reduced Attribute Requirements",
        "Ignore Attribute Requirements",
        "50% increased Armour",
        "50% of Strength Requirements from Boots, Gloves and Helmets also added to Armour",
    ] {
        emit(&configured(&b, "", &format!("{bonus}\n{other}")));
    }
    let mut tree = b.clone();
    tree.plan.toggle(59589, 1).unwrap();
    emit(&tree);
}
fn requirement_cases() {
    heavy_armour_cases();
    for (skill, base) in [
        ("PrimalStrikesPlayer", "Hardwood Spear"),
        ("LightningArrowPlayer", "Heavy Bow"),
        ("BoneshatterPlayer", "Brigand Mace"),
    ] {
        let mut b = attack(base, skill, false);
        b.set_level(85);
        for line in [
            "",
            "Martial Weapons have 20% reduced Attribute Requirements",
            "Triple Attribute Requirements of Martial Weapons",
            "Skill Gems have 50% more Attribute Requirements",
            "Equipment and Skill Gems have 25% reduced Attribute Requirements",
            "Skill Gems have no Attribute Requirements",
            "+300 to Strength\nStrength can satisfy other Attribute Requirements of Melee Weapons and Melee Skills",
            "+300 to Intelligence\nAttribute Requirements of Gems can be satisfied by your highest Attribute",
            "Ignore Attribute Requirements",
        ] {
            emit(&configured(&b, "", line));
        }
    }
    for line in [
        "",
        "+50 Dexterity Requirement",
        "50% increased Strength Requirement",
        "25% reduced Attribute Requirements",
        "Has no Attribute Requirements",
        "Convert 40% of Requirements to Strength",
        "Convert 40% of Requirements to Intelligence\n+20 Dexterity Requirement",
    ] {
        let mut b = stage_sample("FireballPlayer", 1, 0);
        let mut gem = b.skills()[0].gems[0].clone();
        gem.level = 1;
        b.update_gem(0, 0, &gem);
        let item = b
            .add_item(&format!(
                "Rarity: RARE\nTest\nRazor Quarterstaff\nImplicits: 0\n{line}"
            ))
            .unwrap();
        b.equip(&item, Some("Weapon 1"));
        emit(&b);
        for link in [
            "SupportRapidCastingPlayer",
            "SupportAddedFireDamagePlayer",
            "SupportAddedColdDamagePlayer",
        ] {
            support(&mut b, link);
        }
        emit(&b);
    }
}
fn sparse_reservation_cases() {
    for id in [
        "RhoaMountPlayer",
        "SummonSkeletalFrostMagesPlayer",
        "EternalRagePlayer",
        "LingeringIllusionPlayer",
        "MetaCastOnElementalAilmentPlayer",
        "MetaFeralInvocationPlayer",
        "MetaMirageArcherPlayer",
    ] {
        let mut b = decay_build("FireballPlayer", 20);
        add_decay_gem(&mut b, id, 20, None);
        b.select_skill(0);
        b.plan = ascendancy("Gemling Legionnaire");
        let mut gem = b.skills()[1].gems[0].clone();
        gem.quality = 19;
        b.update_gem(1, 0, &gem);
        emit(&b);
        b.plan.toggle(14429, 1).unwrap();
        emit(&b);
        emit(&configured(
            &b,
            "",
            "20% increased Spirit Reservation Efficiency",
        ));
        let base = match id {
            "MetaFeralInvocationPlayer" => "Roaring Talisman",
            "MetaMirageArcherPlayer" => "Heavy Bow",
            _ => continue,
        };
        let item = b.add_item(&format!("Rarity: NORMAL\n{base}")).unwrap();
        b.equip(&item, Some("Weapon 1"));
        emit(&b);
    }
    requirement_cases();
    for skill in ["MetaCastOnMeleeKillPlayer", "MetaCastOnMeleeStunPlayer"] {
        let mut b = stage_sample("FireballPlayer", 1, 0);
        add_decay_gem(&mut b, skill, 8, None);
        b.select_skill(0);
        for enabled in [true, false] {
            b.set_group_weapon_sets(1, [enabled, !enabled, false]);
            assert_eq!(
                b.calculate().spirit_reservation.reserved,
                if enabled { 60 } else { 0 }
            );
            emit(&b);
            emit(&configured(
                &b,
                "",
                "25% increased Reservation Efficiency of Skills",
            ));
        }
    }
}
fn reservation_cases() {
    // The reservation belongs to the persistent skill, the buff to its actor.
    for family in [
        "Clarity",
        "Vitality",
        "Precision",
        "Cannibalism",
        "Direstrike",
        "Mysticism",
        "Herbalism",
        "Thornskin",
        "Warmblooded",
        "StrongHearted",
        "Coolheaded",
    ] {
        let mut sample = match family {
            "Mysticism" => stage_sample("FireballPlayer", 20, 0),
            "Thornskin" => {
                let mut b = attack("Wooden Club", "BoneshatterPlayer", true);
                support(&mut b, "SupportBarbsPlayer");
                b.set_support_action(0, 2);
                configured(&b, "", "11 to 19 Physical Thorns damage")
            }
            _ => attack("Heavy Bow", "LightningArrowPlayer", false),
        };
        sample.set_level(85);
        if family == "Herbalism" {
            let id = sample
                .add_item("Rarity: MAGIC\nUltimate Life Flask\nImplicits: 0\n25% of Recovery applied Instantly")
                .unwrap();
            sample.equip(&id, Some("Flask 1"));
            sample.set_slot_active("Flask 1", true);
        }
        let mut sample = configured(&sample, "", "+200 to Spirit\n+500 to maximum Energy Shield");
        let single = matches!(family, "Warmblooded" | "StrongHearted" | "Coolheaded");
        for (group, skill) in [(1, "ArcticArmourPlayer"), (2, "TimeOfNeedPlayer")] {
            add_decay_gem(&mut sample, skill, 20, None);
            let tier = if group == 1 || single { "" } else { "Two" };
            add_decay_gem(
                &mut sample,
                &format!("Support{family}Player{tier}"),
                1,
                Some(group),
            );
            sample.select_skill(0);
            if let Some(flag) = match family {
                "Direstrike" => Some("LowLife"),
                "Mysticism" => Some("FullEnergyShield"),
                _ => None,
            } {
                sample.set_condition(flag, false);
                emit(&sample);
                sample.set_condition(flag, true);
            }
            emit(&sample);
            emit(&configured(&sample, "", "25% increased Buff Effect"));
            if group == 1 {
                sample.select_skill(group);
                emit(&sample);
                sample.select_skill(0);
            }
        }
        sample.set_group_enabled(1, false);
        emit(&sample);
        if family == "Mysticism" {
            for line in [
                "+4 to Total Mana Cost\n50% increased Mana Cost Efficiency",
                "Skill Mana Costs Converted to Life Costs\n+4 to Total Mana Cost",
                "Skills Cost Life instead of 15% of Mana Cost\n+4 to Total Mana Cost",
                "23% increased Effect of Buffs on you",
            ] {
                emit(&configured(&sample, "", line));
            }
        }
        sample.set_group_enabled(2, false);
        emit(&sample);
    }
    sparse_reservation_cases();
    let mut mixed = minion_sample("SummonSkeletalWarriorsPlayer", 20, 0);
    add_decay_gem(&mut mixed, "WolfPackPlayer", 20, None);
    add_decay_gem(&mut mixed, "HeraldOfIcePlayer", 20, None);
    add_decay_gem(&mut mixed, "EternalRagePlayer", 20, None);
    let mods = "+450 to Spirit\n25% increased Reservation Efficiency of Minion Skills\n12% increased Reservation Efficiency of Skills which create Undead Minions\n10% increased Reservation Efficiency of non-Minion Skills\n20% increased Reservation Efficiency of Herald Skills\n30% more Reservation Efficiency of Companion Skills\n20% less Reservation Efficiency of non-Companion Skills";
    let mut mixed = configured(&mixed, "", mods);
    let mut tactician = ascendancy("Tactician");
    tactician.toggle(15044, 1).unwrap();
    for mut b in [mixed.clone(), reservation_sample()] {
        b.plan = tactician.clone();
        for group in 0..b.skills().len() {
            b.select_skill(group);
            emit(&b);
        }
        emit(&configured(
            &b,
            "",
            "25% increased Life Reservation Efficiency\n20% increased Spirit Reservation Efficiency",
        ));
    }
    let mut total = None;
    for group in 0..4 {
        mixed.select_skill(group);
        let stats = mixed.calculate();
        assert_eq!(
            *total.get_or_insert(stats.spirit_reservation.reserved),
            stats.spirit_reservation.reserved
        );
        emit(&mixed);
    }
    let mut trigger = energy_sample("MetaCastOnDodgePlayer", &["SparkPlayer"], 1);
    add_decay_gem(&mut trigger, "EternalRagePlayer", 20, None);
    emit(&configured(
        &trigger,
        "",
        "+180 to Spirit\nMeta Skills have 25% increased Reservation Efficiency",
    ));
    let mut banner = stage_sample("WarBannerReservationPlayer", 1, 0);
    banner = configured(&banner, "", "25% increased Aura Effect");
    assert_eq!(banner.calculate().aura_effect, Some(1.25));
    emit(&banner);
    let mut sample = reservation_sample();
    let stats = sample.calculate();
    assert!(stats.spell.is_some() && stats.effective_cooldown.is_some());
    emit(&sample);
    let mut conversion = sample.skills()[1].gems[2].clone();
    conversion.enabled = false;
    sample.update_gem(1, 2, &conversion);
    emit(&sample);
    let disabled = sample
        .xml()
        .replacen(r#"set1="true""#, r#"set1="false""#, 1);
    emit(&Build::import(&disabled).unwrap());
    let mut bow = attack("Heavy Bow", "LightningArrowPlayer", false);
    let weapon = bow.items()[0].id.clone();
    bow.equip(&weapon, Some("Weapon 1 Swap"));
    support_or_skill(&mut bow, "ArcticArmourPlayer", None);
    let swapped = bow.xml().replacen(r#"set1="true""#, r#"set1="false""#, 1);
    emit(&Build::import(&swapped).unwrap());
    emit(&Build::import(&swapped.replace(r#"weaponSet="1""#, r#"weaponSet="2""#)).unwrap());
    for gem in game()
        .gems
        .iter()
        .filter(|g| game().has_base_reservation(&g.skill))
    {
        let id = gem.skill.as_str();
        let mut b = Build::default();
        b.add_gem(gem, None).unwrap();
        let mut active = b.skills()[0].gems[0].clone();
        active.level = 20;
        b.update_gem(0, 0, &active);
        if matches!(
            id,
            "BarkskinPlayer"
                | "BriarpatchPlayer"
                | "ElementalConfluxPlayer"
                | "RagingSpiritsPlayer"
                | "ScavengedPlatingPlayer"
                | "SpiritsOfSoleraiPlayer"
                | "WitheringPresencePlayer"
        ) {
            assert!(
                b.calculate()
                    .utility
                    .is_some_and(|action| action.duration.is_some()),
                "{id}"
            );
        }
        emit(&b);
        if !id.starts_with("SummonSkeletal")
            && !matches!(
                id,
                "ArchmagePlayer"
                    | "ArcticArmourPlayer"
                    | "GhostDancePlayer"
                    | "ManaRemnantsPlayer"
                    | "GrimFeastPlayer"
                    | "HeraldOfIcePlayer"
                    | "HeraldOfThunderPlayer"
                    | "TimeOfNeedPlayer"
                    | "CombatFrenzyPlayer"
                    | "WindDancerPlayer"
            )
        {
            continue;
        }
        active.quality = 20;
        active.level = 12;
        b.update_gem(0, 0, &active);
        emit(&configured(
            &b,
            "",
            "17% increased Reservation Efficiency\n+25 to Spirit",
        ));
        if id.starts_with("SummonSkeletal") {
            b.set_summon_count(0, 3);
            emit(&b);
            if id == "SummonSkeletalBrutesPlayer" {
                support(&mut b, "SupportHulkingMinionsPlayer");
                emit(&b);
            }
            if id == "SummonSkeletalWarriorsPlayer" {
                b.set_summon_count(0, 8);
                emit(&b);
                let group = b.xml().replace("<Skill ", r#"<Skill groupCount="2" "#);
                emit(&Build::import(&group).unwrap());
            }
        }
    }
    for link in [
        "SupportClarityPlayer",
        "SupportClarityPlayerTwo",
        "SupportVitalityPlayer",
        "SupportVitalityPlayerTwo",
        "SupportAtzirisCommunionPlayer",
    ] {
        let mut b = Build::default();
        support_or_skill(&mut b, "ArcticArmourPlayer", None);
        support(&mut b, link);
        assert!(b.calculate().spell.is_some(), "{link}");
        emit(&b);
        emit(&configured(
            &b,
            "",
            "15% increased Spirit Reservation Efficiency\n50% increased Life Reservation Efficiency",
        ));
    }
    let mut b = Build::default();
    support_or_skill(&mut b, "BlasphemyPlayer", None);
    support(&mut b, "DespairPlayer");
    emit(&b);
    let mut effect = b.clone();
    support(&mut effect, "SupportCurseEffectPlayer");
    emit(&effect);
    let mut life = b.clone();
    support(&mut life, "SupportAtzirisCommunionPlayer");
    let stats = life.calculate();
    assert!(stats.utility.is_some() && stats.area.is_some());
    assert_eq!(stats.linked_supports, Some(1));
    emit(&life);
    emit(&configured(
        &life,
        "",
        "100% increased Life Reservation Efficiency",
    ));
    let mut spark = Build::default();
    support_or_skill(&mut spark, "SparkPlayer", None);
    support(&mut spark, "SupportExecutePlayerThree");
    for (threshold, reserve) in [(false, 64), (false, 65), (true, 24), (true, 25)] {
        let mut low = spark.clone();
        if threshold {
            unique_item(&mut low, "Coward's Legacy", "Belt");
        }
        let case = configured(
            &low,
            "",
            &format!(
                "Reserves {reserve}% of Life\n+25% to Fire Resistance while on Low Life\n100% increased Damage while on Low Life\nRegenerate 3% of maximum Life per second while on Low Life\nYou have Onslaught while on Low Life"
            ),
        );
        assert!(!case.condition("LowLife"));
        emit(&case);
    }
    let mut widow = life.clone();
    unique_item(&mut widow, "Widow's Reign", "Body Armour");
    widow.set_level(85);
    emit(&widow);
    widow.set_condition("LowLife", true);
    emit(&configured(&widow, "", "Reserves 25% of Life"));
    support(&mut b, "TemporalChainsPlayer");
    emit(&b);
    let mut curse = b.skills()[0].gems[2].clone();
    curse.enabled = false;
    b.update_gem(0, 2, &curse);
    emit(&b);
}

fn condition_cases() {
    let recent = [
        (
            "NonCritRecently",
            "25% increased Critical Damage Bonus if you've dealt a Non-Critical Hit Recently",
        ),
        (
            "ChilledEnemyRecently",
            "30% increased Elemental Damage if you've Chilled an Enemy Recently",
        ),
        (
            "IgnitedEnemyRecently",
            "30% increased Elemental Damage if you've Ignited an Enemy Recently",
        ),
        (
            "StunnedEnemyRecently",
            "12% increased Area of Effect if you have Stunned an Enemy Recently",
        ),
        (
            "ShapeshiftToAnimal",
            "40% increased Attack Damage if you have Shapeshifted to an Animal form Recently",
        ),
        (
            "ShapeshiftToHuman",
            "12% increased Spell Damage if you have Shapeshifted to Human form Recently",
        ),
        (
            "UsedFireSkillRecently",
            "25% increased Cold Damage if you have used a Fire Skill Recently",
        ),
        (
            "UsedColdSkillRecently",
            "25% increased Fire Damage if you have used a Cold Skill Recently",
        ),
        (
            "UsedMovementSkillRecently",
            "15% increased Attack and Cast Speed if you've used a Movement Skill Recently",
        ),
        (
            "TriggeredSkillRecently",
            "40% increased Damage if you've Triggered a Skill Recently",
        ),
        (
            "BeenSavageHitRecently",
            "10% increased Damage taken if you've taken a Savage Hit Recently",
        ),
    ];
    let mut mods = String::from(
        "+1000 to Armour\n30% increased Armour if you have been Hit Recently\n10% increased Cast Speed if you have used a Skill Recently\nAdds 5 to 13 Cold Damage\nAdds 5 to 13 Fire Damage",
    );
    for (_, line) in recent {
        mods.push('\n');
        mods.push_str(line);
    }
    for b in [
        stage_sample("FireballPlayer", 20, 0),
        attack("Forge Maul", "BoneshatterPlayer", true),
    ] {
        let mut sample = configured(&b, "", &mods);
        emit(&sample);
        for key in recent.iter().map(|(key, _)| *key).chain([
            "UsedTravelSkillRecently",
            "CastDashRecently",
            "UsedMinionSkillRecently",
        ]) {
            sample.set_condition(key, true);
            let saved = Build::import(&sample.xml()).unwrap();
            assert!(saved.condition(key));
            emit(&saved);
            sample.set_condition(key, false);
        }
        for (key, _) in recent {
            sample.set_condition(key, true);
        }
        emit(&sample);
    }
    // Using a movement skill directly activates movement-specific bonuses
    // without the generic flag implied by the Configuration checkbox.
    for b in [
        stage_sample("LightningWarpPlayer", 20, 0),
        attack("Hardwood Spear", "DisengagePlayer", true),
    ] {
        emit(&configured(&b, "", &mods));
    }
    for mut b in [
        attack("Heavy Bow", "LightningArrowPlayer", false),
        stage_sample("FireballPlayer", 20, 0),
        minion_sample("SummonSkeletalFrostMagesPlayer", 20, 0),
    ] {
        b.plan = ascendancy("Amazon");
        b.plan.toggle(55796, 1).unwrap();
        b.plan.toggle(35187, 1).unwrap();
        for target in [false, true] {
            for nearby in [false, true] {
                b.set_condition("EnemyHasOpenWeakness", target);
                b.set_condition("OpenWeaknessEnemyPresence", nearby);
                let saved = Build::import(&b.xml()).unwrap();
                assert_eq!(saved.condition("EnemyHasOpenWeakness"), target);
                assert_eq!(saved.condition("OpenWeaknessEnemyPresence"), nearby);
                emit(&saved);
            }
        }
    }
    for mut b in [
        stage_sample("FireballPlayer", 20, 0),
        attack("Forge Maul", "BoneshatterPlayer", true),
    ] {
        b.plan = ascendancy("Lich");
        b.plan.toggle(58932, 1).unwrap();
        let mut b = configured(&b, "", "+100 to maximum Energy Shield");
        emit(&b);
        b.set_condition("EldritchEmpowermentSacrifice", true);
        let b_saved = Build::import(&b.xml()).unwrap();
        assert!(b_saved.condition("EldritchEmpowermentSacrifice"));
        assert!(b_saved.calculate().eldritch_empowerment);
        emit(&b_saved);
        b.plan.toggle(58932, 1).unwrap();
        assert!(!b.calculate().eldritch_empowerment);
        emit(&b);
    }
    let mut b = configured(
        &stage_sample("FireballPlayer", 20, 0),
        "",
        "+500 to Evasion Rating\n+100 to maximum Energy Shield\n30% increased Evasion Rating while you have Energy Shield\n4% increased Movement Speed if you've used a Mark Recently\n40% increased Critical Damage Bonus if you've gained a Power Charge Recently\n30% increased Elemental Damage if you've Shocked an Enemy Recently\n25% increased Mana Regeneration Rate if you have Shocked an Enemy Recently",
    );
    b.set_enemy_shock(20);
    b.set_charges(0, true, Some(2));
    emit(&b);
    for flag in [
        "CastMarkRecently",
        "HaveEnergyShield",
        "GainedPowerChargeRecently",
        "ShockedEnemyRecently",
    ] {
        b.set_condition(flag, true);
        emit(&b);
        b.set_condition(flag, false);
    }
    let mut recent = configured(
        &spell_sample(),
        "",
        "+1000 to Evasion Rating\n50% increased Evasion Rating if Energy Shield Recharge has started in the past 2 seconds\n5% increased Movement Speed if you've Pinned an Enemy Recently",
    );
    recent.set_condition("EnemyPinned", true);
    emit(&recent);
    recent.set_condition("EnemyPinned", false);
    recent.set_condition("PinnedEnemyRecently", true);
    emit(&recent);
    recent.set_condition("EnergyShieldRechargePastTwoSec", true);
    emit(&recent);
    for mut b in [
        attack("Heavy Bow", "LightningArrowPlayer", true),
        stage_sample("FireballPlayer", 20, 0),
    ] {
        b.include_in_full_dps(0, true);
        let mods = "15% increased Attack Damage against Maimed Enemies\n15% increased Damage against Dazed Enemies\n40% increased Spell Damage if a Minion has been killed Recently\n25% increased Damage if you have Consumed a Corpse Recently";
        for key in [
            "EnemyMaimed",
            "EnemyDazed",
            "MinionsDiedRecently",
            "ConsumedCorpseRecently",
        ] {
            b.set_condition(key, true);
            emit(&configured(&b, "", mods));
            b.set_condition(key, false);
        }
        b.set_condition("EnemyBlinded", true);
        b.set_condition("EnemyMaimed", true);
        emit(&configured(&b, "", mods));
    }
    let mut surge = stage_sample("FireballPlayer", 20, 0);
    let boost = "15% increased Spell Damage while you have Arcane Surge\n12% increased Area of Effect while you have Arcane Surge";
    emit(&configured(&surge, "", boost));
    emit(&configured(
        &surge,
        "",
        &format!("{boost}\nYou have Arcane Surge"),
    ));
    surge.set_condition("ArcaneSurge", true);
    emit(&configured(&surge, "", boost));
    for mut b in [
        attack("Shortsword", "ElementalExpressionTriggeredPlayer", false),
        attack("Wooden Club", "ShockwaveTotemPlayer", false),
    ] {
        if b.calculate().totem.is_some() {
            b.set_skill_part(0, 2);
        }
        emit(&configured(
            &b,
            "",
            "Regenerate 7.5 Life per second if you have cast a Spell Recently\n8% increased Attack and Cast Speed if you've summoned a Totem Recently",
        ));
    }

    for mut b in [
        stage_sample("FireballPlayer", 1, 0),
        attack("Forge Maul", "LeapSlamPlayer", true),
    ] {
        add_decay_gem(&mut b, "InfernalCryPlayer", 20, None);
        b.select_skill(0);
        let mods = "8% increased Damage for each time you've Warcried Recently\n10% increased Movement Speed if you've used a Warcry Recently\n10% increased Cast Speed if you've Attacked Recently\n30% increased Attack Damage if you've Cast a Spell Recently\n8% increased Attack and Cast Speed if you've summoned a Totem Recently\nRegenerate 7.5 Life per second if you have cast a Spell Recently";
        for (enabled, n) in [(false, 4), (true, 0), (true, 4), (true, 102)] {
            for flag in [
                "UsedWarcryRecently",
                "SummonedTotemRecently",
                "AttackedRecently",
                "CastSpellRecently",
            ] {
                b.set_condition(flag, enabled);
            }
            b.set_skill_counter("multiplierWarcryUsedRecently", n);
            emit(&configured(&b, "", mods));
        }
    }

    for base in [
        stage_sample("FireballPlayer", 1, 0),
        attack("Heavy Bow", "LightningArrowPlayer", true),
        stage_sample("ContagionPlayer", 1, 0),
    ] {
        let mut b = configured(
            &base,
            "",
            "Opening Blows deal 60% increased Damage\nOpening Blows have 45% increased Critical Damage Bonus\nGain 10 Life on dealing an Opening Blow",
        );
        emit(&b);
        b.set_condition("OpeningBlow", true);
        emit(&b);
    }

    let fireball = stage_sample("FireballPlayer", 1, 0);
    for stationary in [
        "",
        r#"<Input name="conditionStationary" boolean="true"/>"#,
        r#"<Input name="conditionStationary" number="0.5"/>"#,
        r#"<Input name="conditionStationary" number="3"/>"#,
    ] {
        emit(&configured(
            &fireball,
            stationary,
            "+1500 Armour while stationary\n15% increased Armour while stationary\n10% additional Physical Damage Reduction while stationary\nRegenerate 1% of maximum Life per second while stationary\n15% increased Life Regeneration Rate while stationary\n20% increased Mana Regeneration Rate while stationary",
        ));
    }
    let mut stunned = configured(
        &attack("Heavy Bow", "LightningArrowPlayer", false),
        "",
        "100% increased Evasion Rating if you haven't been Hit Recently\n20% increased Stun Threshold if you haven't been Stunned Recently\n100% increased Stun Threshold for each time you've been Stunned Recently\n20% increased Attack Damage if you have been Heavy Stunned Recently",
    );
    emit(&stunned);
    stunned.set_condition("StunnedRecently", true);
    emit(&stunned);
    for n in [0, 3, 101] {
        stunned.set_skill_counter("multiplierStunnedRecently", n);
        emit(&stunned);
    }
    stunned.set_condition("StunnedRecently", false);
    emit(&stunned);
    let mut caster = configured(
        &fireball,
        "",
        "15% increased Spell Damage while wielding a Martial Weapon\n15% increased Spell Damage if you have consumed an Elemental Infusion Recently\n15% increased Damage if you have used a skill from Ready Stance Recently\n10% increased Cast Speed if you have used a Skill Recently\n8% increased Movement Speed while in Stealth\n40% increased Mana Regeneration rate while in Stealth\n30% increased Evasion Rating if Stealth has broken Recently",
    );
    for name in [
        "InStealth",
        "StealthBrokenRecently",
        "UsedSkillFromReadyStanceRecently",
        "InfusionConsumedRecently",
    ] {
        caster.set_condition(name, true);
        emit(&caster);
        caster.set_condition(name, false);
    }
    for base in ["Withered Wand", "Wooden Club"] {
        let id = caster.add_item(&format!("Rarity: NORMAL\n{base}")).unwrap();
        caster.equip(&id, Some("Weapon 1"));
        emit(&caster);
    }

    let mut spell = Build::default();
    spell.set_level(85);
    support_or_skill(&mut spell, "BoneCagePlayer", None);
    let mut bow = attack("Heavy Bow", "LightningArrowPlayer", false);
    bow.set_level(85);
    let hits = "15% increased Damage with Hits against Blinded Enemies\n24% increased Damage with Hits against Enemies that are on Low Life\n14% increased Damage with Hits against Burning Enemies\n20% increased Damage with Hits against Rare and Unique Enemies\n100% increased Damage with Hits against Hindered Enemies\n12% increased Damage with Hits against Enemies affected by Elemental Ailments\n30% increased Damage with Hits against Enemies affected by Ailments";
    for base in [bow.clone(), stage_sample("EssenceDrainPlayer", 1, 0)] {
        let mut b = configured(&base, "", hits);
        assert!(
            b.calculate().omitted.is_empty(),
            "{:?}",
            b.calculate().omitted
        );
        emit(&b);
        for key in [
            "EnemyPoisoned",
            "EnemyIgnited",
            "EnemyBlinded",
            "EnemyLowLife",
            "EnemyHindered",
            "EnemyRareOrUnique",
        ] {
            b.set_condition(key, true);
            emit(&b);
        }
        b.set_enemy_shock(20);
        emit(&b);
    }
    let mut dot = decay_build("EssenceDrainPlayer", 20);
    dot.set_condition("EnemyIgnited", true);
    emit(&configured(&dot, "", hits));
    for (base, name, mods) in [
        (
            &bow,
            "KilledRecently",
            "10% increased Damage if you've Killed Recently",
        ),
        (
            &bow,
            "BlockedRecently",
            "+2250 Armour if you've Blocked Recently",
        ),
        (
            &bow,
            "BeenHitRecently",
            "100% increased Evasion Rating if you haven't been Hit Recently\n15% increased Attack Speed if you've been Hit Recently",
        ),
        (&bow, "Moving", "12% increased Attack Damage while moving"),
        (
            &bow,
            "Surrounded",
            "15% more Damage while Surrounded\n10% increased Movement Speed while Surrounded",
        ),
        (
            &bow,
            "LowLife",
            "100% increased Damage while on Low Life\n+125 to Evasion Rating while on Low Life",
        ),
        (
            &bow,
            "LowMana",
            "100% increased Damage while on Low Mana\n15% increased Attack Speed while not on Low Mana",
        ),
        (
            &bow,
            "LeechingMana",
            "15% increased Attack Speed while Leeching",
        ),
        (
            &spell,
            "FullLife",
            "10% increased Cast Speed when on Full Life\n+1000 to Evasion Rating while on Full Life",
        ),
        (
            &spell,
            "FullMana",
            "12% increased Cast Speed while on Full Mana",
        ),
        (
            &spell,
            "FullEnergyShield",
            "12% increased Spell Damage while on Full Energy Shield\n+100 to maximum Energy Shield",
        ),
    ] {
        let mut b = configured(base, "", mods);
        emit(&b);
        b.set_condition(name, true);
        emit(&b);
    }
    for base in [
        attack("Wooden Club", "MeleeMaceMacePlayer", false),
        attack("Wooden Club", "", false),
    ] {
        let mut b = configured(
            &base,
            "",
            "10% increased Attack Damage while Dual Wielding\n+5% Chance to Block Attack Damage while Dual Wielding\n+10% Chance to Block Attack Damage while holding a Shield",
        );
        emit(&b);
        if !b.skills().is_empty() {
            continue;
        }
        let id = b
            .add_item("Rarity: NORMAL\nSplintered Tower Shield")
            .unwrap();
        b.equip(&id, Some("Weapon 2"));
        emit(&b);
    }
    let mut b = configured(
        &bow,
        "",
        "Leech 5% of Physical Damage as Life\n20% of Life Leech is Instant\nLife Leech effects recover Energy Shield instead while on Full Life",
    );
    b.set_condition("FullLife", true);
    b.set_condition("LeechingLife", true);
    emit(&b);
    for id in ["SupportFreshClipPlayer", "SupportFreshClipPlayerTwo"] {
        let mut b = attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", false);
        support(&mut b, id);
        emit(&b);
        emit(&configured(
            &b,
            r#"<Input name="multiplierBoltsReloadedPer6Seconds" number="63"/><Input name="multiplierBoltsReloadedPer8Seconds" number="63"/>"#,
            "",
        ));
    }
    for chance in [30, 100] {
        let mut b = configured(
            &attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", false),
            "",
            &format!(
                "Bolts fired by Crossbow Attacks have {chance}% chance to not expend Ammunition if you've Reloaded Recently"
            ),
        );
        emit(&b);
        b.set_condition("ReloadedRecently", true);
        emit(&b);
    }
}

fn bypass_cases() {
    let mut b = Build::default();
    b.set_level(55);
    let base = "+2307 to maximum Energy Shield\n+200 to maximum Runic Ward\n+700 to Armour\n+500 to Evasion Rating\n+25% to Block chance";
    for extra in [
        "All damage taken bypasses Runic Ward",
        "All damage taken bypasses Energy Shield",
        "Physical damage taken bypasses Energy Shield\n45% of damage taken bypasses Energy Shield",
        "30% of non-Chaos Damage taken bypasses Energy Shield\nMind Over Matter",
        "You cannot Recover Energy Shield to above Armour",
        "Cannot Recover Energy Shield to above Evasion Rating\nStun Threshold is based on 30% of your Energy Shield instead of Life",
        "Stun Threshold is based on 75% of your Mana instead of Life\n15% of your Energy Shield is added to your Stun Threshold",
        "Stun Threshold is based on Energy Shield instead of Life\n15% increased Stun Threshold",
        "Cannot block attacks\n15% chance to Block Projectile Spell Damage",
        "Cannot block spells\n12% chance to Block Projectile Attack Damage",
        "10% chance to Block Spells\n+20% Block Chance against Projectiles",
        "Cannot block attacks\n+15% to Block Projectile Spell Damage",
        "Cannot block spells\n+12% to Block Projectile Attack Damage",
        "Cannot block\nCannot evade enemy attacks",
        "Your chance to block is lucky\nAttacks cannot hit you",
        "Your chance to block is unlucky",
        "Chance to block damage is lucky",
        "Recover 1% of maximum Life on Kill\nRecover 2% of maximum Mana on Kill\nRecover 1% of maximum Mana on Kill\nRecover 2% of Energy Shield on Kill",
    ] {
        emit(&configured(&b, "", &format!("{base}\n{extra}")));
    }
    emit(&configured(
        &b,
        r#"<Input name="conditionLowEnergyShield" boolean="true"/>"#,
        base,
    ));
    emit(&configured(
        &b,
        r#"<Input name="EHPUnluckyWorstOf" number="4"/>"#,
        base,
    ));
    emit(&configured(
        &b,
        r#"<Input name="enemyDistance" number="90"/>"#,
        &format!("{base}\nEnemies have an Accuracy Penalty against you based on Distance"),
    ));
}

fn keystone_cases() {
    let mut wilds = minion_sample("SummonSkeletalWarriorsPlayer", 20, 0);
    add_decay_gem(&mut wilds, "HeraldOfIcePlayer", 20, None);
    let mut wilds = configured(
        &wilds,
        "",
        "+300 to Spirit\n20% increased Reservation Efficiency of Skills",
    );
    let talisman = wilds.add_item("Rarity: NORMAL\nRabid Talisman").unwrap();
    wilds.equip(&talisman, Some("Weapon 1"));
    let sceptre = wilds
        .add_item(
            "Rarity: RARE\nTest Sceptre\nStoic Sceptre\nImplicits: 0\n+41 to maximum Energy Shield",
        )
        .unwrap();
    wilds.equip(&sceptre, Some("Weapon 2"));
    emit(&wilds);
    wilds.plan.toggle(61942, 1).unwrap();
    emit(&wilds);
    let unique=wilds.add_item("Rarity: UNIQUE\nTest Sceptre\nStoic Sceptre\nImplicits: 0\n+41 to maximum Energy Shield").unwrap();
    wilds.equip(&unique, Some("Weapon 2"));
    emit(&wilds);
    wilds.set_item_weapon_set(2);
    emit(&wilds);
    wilds.select_skill(1);
    emit(&wilds);
    let mut beast = attack("Roaring Talisman", "BearMaulPlayer", true);
    beast.plan.toggle(61942, 1).unwrap();
    let off = beast
        .add_item(
            "Rarity: RARE\nTest Sceptre\nStoic Sceptre\nImplicits: 0\n+41 to maximum Energy Shield",
        )
        .unwrap();
    beast.equip(&off, Some("Weapon 2"));
    emit(&beast);
    let mut swap = attack("Razor Quarterstaff", "FallingThunderPlayer", true);
    let bow = swap.add_item("Rarity: NORMAL\nCrude Bow").unwrap();
    swap.equip(&bow, Some("Weapon 1 Swap"));
    add_decay_gem(&mut swap, "LightningArrowPlayer", 20, None);
    for i in 0..2 {
        swap.include_in_full_dps(i, true);
    }
    for set in [1, 2] {
        swap.set_item_weapon_set(set);
        for i in 0..2 {
            swap.select_skill(i);
            emit(&swap);
        }
    }
    for id in [
        "FirestormPlayer",
        "ThunderstormPlayer",
        "EntanglePlayer",
        "ThrashingVinesPlayer",
        "FireballPlayer",
    ] {
        let b = stage_sample(id, 1, 0);
        emit(&configured(
            &b,
            "",
            "Wildsurge Incantation\n20% increased Skill Effect Duration\n25% increased Cost Efficiency",
        ));
    }
    emit(&configured(
        &attack("Heavy Bow", "VineArrowPlayer", true),
        "",
        "Wildsurge Incantation",
    ));
    let mut bow = attack("Heavy Bow", "LightningArrowPlayer", false);
    bow.set_level(85);
    let mut spell = Build::default();
    spell.set_level(85);
    support_or_skill(&mut spell, "BoneCagePlayer", None);
    let base = "+300 to maximum Energy Shield\n35% increased maximum Energy Shield\n+250 to Armour\n45% increased Armour\n+3000 to Evasion Rating\n17% increased Evasion Rating\nGain Deflection Rating equal to 15% of Evasion Rating\n+33 to maximum Life\n35% increased maximum Life\n25% increased maximum Mana\nRegenerate 5 Life per second\nLeech 5% of Physical Damage as Life\nGain 10 Life per Enemy Hit";
    for key in [
        "Iron Reflexes",
        "Chaos Inoculation",
        "Mind Over Matter",
        "Blood Magic",
        "Resolute Technique",
        "Eldritch Battery",
        "Glancing Blows",
        "Giant's Blood",
        "Vaal Pact",
        "Eternal Youth",
        "Zealot's Oath",
        "Avatar of Fire",
        "No Critical Damage Bonus",
        "Convert 35% of maximum Energy Shield to maximum Mana",
        "Eldritch Battery\nMaximum Energy Shield cannot be Converted",
        "30% of maximum Mana converted to Energy Shield",
        "Convert all Armour to Evasion Rating",
    ] {
        for b in [&bow, &spell] {
            emit(&configured(b, "", &format!("{base}\n{key}")));
        }
    }
    emit(&configured(
        &spell,
        r#"<Input name="conditionFullLife" boolean="true" />"#,
        &format!("{base}\nZealot's Oath"),
    ));
    let mut gear = spell.clone();
    let id=gear.add_item("Rarity: RARE\nTest\nRusted Greathelm\nQuality: 20\nImplicits: 0\n+200 to maximum Energy Shield\n+200 to Evasion Rating").unwrap();
    gear.equip(&id, Some("Helmet"));
    for key in ["Iron Reflexes", "Eldritch Battery", "Chaos Inoculation"] {
        emit(&configured(&gear, "", &format!("{base}\n{key}")));
    }
}

fn regeneration_cases() {
    let mut b = Build::default();
    b.set_level(80);
    let base = "+300 to maximum Energy Shield\n+100 to maximum Runic Ward\nRegenerate 2% of maximum Life per second\nRegenerate 3% of Energy Shield per second\nRegenerate 3.5 Mana per second";
    for extra in [
        "Life regeneration is applied to Energy Shield instead\nLose 3 Life per second",
        "Life regeneration has no effect\nCannot leech or regenerate Mana",
        "Life Recovery from Regeneration is not applied\nLose 1% of Life per second",
        "Cannot recharge or regenerate Energy Shield",
        "Life recharges\n25% increased Life Recovery rate\n20% increased Energy Shield Recharge Rate",
        "Life recharges instead of Energy Shield\n10% faster start of Energy Shield Recharge",
        "Mana Recovery from Regeneration is also applied to Runic Ward\nLose 5% of maximum Mana per second\n40% less Mana Regeneration Rate",
        "100% increased maximum Energy Shield\n50% more maximum Energy Shield\nIncreases and Reductions to maximum Energy Shield instead apply to Ward",
        "Regenerate 3% of maximum Runic Ward per second\nLose 10% of maximum Runic Ward per second",
    ] {
        emit(&configured(&b, "", &format!("{base}\n{extra}")));
    }
}

fn leech_sample() -> Build {
    let mut b = attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", false);
    b.set_level(85);
    configured(
        &b,
        "",
        "Leech 8% of Physical Damage as Life\nLife Leech recovers based on Elemental Damage as well as Physical Damage\n25% of Life Leech is Instant\nGain 15 Life per Enemy Hit with Attacks\nGain 4 Mana per Enemy Hit\nGain 10 Energy Shield per Enemy Killed",
    )
}
fn leech_cases() {
    for b in [
        stage_sample("DespairPlayer", 1, 0),
        minion_sample("SummonSkeletalWarriorsPlayer", 17, 0),
        decay_build("EssenceDrainPlayer", 20),
    ] {
        emit(&configured(
            &b,
            "",
            "Leech Life 25% faster\nLeech Mana 50% slower\n100% of Energy Shield Leech is Instant",
        ));
    }
    emit(&leech_sample());
    for id in [
        "SupportLifeLeechPlayer",
        "SupportLifeLeechPlayerTwo",
        "SupportLifeLeechPlayerThree",
        "SupportManaLeechPlayer",
    ] {
        for mut b in [
            attack("Heavy Bow", "LightningArrowPlayer", false),
            attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", false),
        ] {
            b.set_level(85);
            support(&mut b, id);
            assert!(b.calculate().attack.is_some(), "incompatible {id}");
            emit(&b);
        }
    }
    let low = r#"<Input name="enemyLevel" number="1" />"#;
    let base = "Leech 5% of Physical Damage as Life\nLeech 4% of Physical Damage as Mana\nLeech 3% of Physical Damage as Energy Shield\nLeech 2% of Elemental Damage as Life\nGain 15 Life per Enemy Hit with Attacks\nGain 10 Mana per Enemy Hit\nGain 5 Energy Shield per Enemy Killed";
    let mut bow = attack("Heavy Bow", "LightningArrowPlayer", false);
    bow.set_level(85);
    for extra in [
        "50% increased amount of Life Leeched\nLeech Life 25% faster\nLeech Energy Shield 20% more quickly",
        "Leech Life 150% slower\nLeech Mana 50% less quickly",
        "20% of Life Leech is Instant\nLife Recovery from non-Instant Leech is not applied",
        "100% of Leech is Instant",
        "Life Leech is Converted to Energy Shield Leech",
        "Cannot Leech Life\nCannot Gain Mana",
        "Cannot recover Life other than from Leech\n15% increased Life Recovery Rate",
        "Cannot Leech or Regenerate Mana",
        "Life Leech is converted to Energy Shield Leech\nCannot Gain Energy Shield",
        "Cannot Gain Life\nCannot Gain Energy Shield",
        "Cannot Leech Life from Critical Hits\n300% increased Critical Hit Chance",
        "Adds 42000 to 80000 Physical Damage to Attacks\nAdds 12000 to 42000 Fire Damage to Attacks\nLeech 4% of Fire Damage as Mana\n25% of Life Leech is Instant",
        "Leech recovers based on your Lightning Damage instead of Physical Damage",
        "Leech 40% faster\n20% of Mana Leech is Instant\nMana Leech effects also recover Energy Shield",
    ] {
        emit(&configured(&bow, low, &format!("{base}\n{extra}")));
    }
    for skill in ["BoneCagePlayer", "FireballPlayer", "VolcanoPlayer"] {
        let mut b = Build::default();
        b.set_level(85);
        support_or_skill(&mut b, skill, None);
        emit(&configured(
            &b,
            "",
            &format!(
                "{base}\nGain 2 Energy Shield per Enemy Hit with Spells\nLife Leech recovers based on Fire Damage instead of Physical Damage\n10% of Life Leech is Instant"
            ),
        ));
    }
    let mut dual = attack("Wooden Club", "MeleeMaceMacePlayer", false);
    dual.set_level(85);
    let id=dual.add_item("Rarity: RARE\nFirst\nWooden Club\nImplicits: 0\nLeeches 5% of Physical Damage as Life\nAdds 11 to 75 Physical Damage").unwrap();
    dual.equip(&id, Some("Weapon 1"));
    emit(&configured(&dual, low, "20% of Life Leech is Instant"));
    for extra in ["Leech Life 300% faster", "200% increased Attack Speed"] {
        emit(&configured(&dual, low, &format!("{base}\n{extra}")));
    }
}

fn cull_cases() {
    for id in ["EssenceDrainPlayer", "SoulrendPlayer"] {
        let mut b = decay_build(id, 20);
        b.include_in_full_dps(0, true);
        emit(&configured(&b, "", "Critical Hits have Culling Strike"));
        add_decay_gem(&mut b, "DespairPlayer", 20, None);
        b.select_skill(0);
        emit(&configured(
            &b,
            "",
            "Targets Cursed by you have at least 15% of Life Reserved",
        ));
        emit(&configured(
            &b,
            "",
            "Targets Cursed by you have at least 15% of Life Reserved\nCulling Strike",
        ));
    }
    for mut b in [
        attack("Heavy Bow", "LightningArrowPlayer", true),
        decay_build("FireballPlayer", 20),
        decay_build("EssenceDrainPlayer", 20),
        minion_sample("SummonSkeletalWarriorsPlayer", 20, 0),
    ] {
        add_decay_gem(&mut b, "AttritionPlayer", 20, None);
        let mut gem = b.skills()[1].gems[0].clone();
        gem.quality = 20;
        b.update_gem(1, 0, &gem);
        b.select_skill(0);
        b.include_in_full_dps(0, true);
        for sec in [0, 1, 2, 25, 26, 31, 118, 150] {
            let input =
                format!(r#"<Input name="enemyMultiplierEnemyPresenceSeconds" number="{sec}"/>"#);
            let mut test = configured(&b, &input, "");
            emit(&test);
            if sec == 31 {
                for rare in [false, true] {
                    emit(&configured(
                        &b,
                        &format!(
                            r#"{input}<Input name="enemyIsBoss" string="None"/><Input name="conditionEnemyRareOrUnique" boolean="{rare}"/>"#
                        ),
                        "",
                    ));
                }
                emit(&configured(&b, &input, "25% increased Buff Effect"));
                test.plan = ascendancy("Gemling Legionnaire");
                test.plan.toggle(14429, 1).unwrap();
                emit(&test);
                test.set_group_enabled(1, false);
                emit(&test);
            }
        }
    }
    for id in ["ManaTempestPlayer", "UnleashPlayer", "InfernalCryPlayer"] {
        let mut b = stage_sample("SparkPlayer", 20, 0);
        b.include_in_full_dps(0, true);
        add_decay_gem(&mut b, id, 20, None);
        support_or_skill(&mut b, "SupportEmpoweredCullPlayer", Some(1));
        b.select_skill(0);
        emit(&b);
        emit(&configured(&b, "", "Skills Cost Life instead of Mana"));
        b.select_skill(1);
        emit(&b);
        if id == "UnleashPlayer" {
            assert_eq!(b.calculate().non_hit_roll.unwrap().cull_percent, 5.);
        }
        emit(&configured(
            &b,
            "",
            "Culling Strike\n30% increased Culling Strike Threshold",
        ));
    }
    for enemy in [
        r#"<Input name="enemyIsBoss" string="None" />"#,
        r#"<Input name="enemyIsBoss" string="None" /><Input name="conditionEnemyRareOrUnique" boolean="true" />"#,
        "",
    ] {
        let base = attack("Hardwood Spear", "CullTheWeakPlayer", false);
        emit(&configured(
            &base,
            enemy,
            "30% increased Culling Strike Threshold",
        ));
        let mut b = attack("Heavy Bow", "LightningArrowPlayer", false);
        emit(&configured(&b, enemy, "Culling Strike"));
        emit(&configured(&b, enemy, "Critical Hits have Culling Strike"));
        for id in [
            "SupportCullingStrikePlayer",
            "SupportCullingStrikePlayerTwo",
        ] {
            let mut linked = b.clone();
            support(&mut linked, id);
            emit(&configured(&linked, enemy, ""));
        }
        b = Build::default();
        b.add_gem(
            game()
                .gems
                .iter()
                .find(|g| g.skill == "SparkPlayer")
                .unwrap(),
            None,
        )
        .unwrap();
        emit(&configured(&b, enemy, "Your Spells have Culling Strike"));
    }
}
fn rain_sample(weapon: &str, source: &str, rolled: bool) -> Build {
    let mut b = attack(weapon, "RainOfBladesPlayer", rolled);
    support_or_skill(&mut b, source, None);
    b.select_skill(0);
    b.include_in_full_dps(0, true);
    b.set_skill_part(0, 2);
    b
}
fn rain_cases() {
    attack_actions([("Shortsword", "SiegeOfTimePlayer")]);
    for (weapon, source) in [
        ("Heavy Bow", "LightningArrowPlayer"),
        ("Forge Maul", "SparkPlayer"),
        ("Gemini Crossbow", "GalvanicRoundsAmmoPlayer"),
        ("Hardwood Spear", "SpearThrowPlayer"),
    ] {
        for rolled in [false, true] {
            let mut b = rain_sample(weapon, source, rolled);
            let mut g = b.skills()[0].gems[0].clone();
            for q in [0, 20] {
                g.quality = q;
                b.update_gem(0, 0, &g);
                for part in 1..=2 {
                    b.set_skill_part(0, part);
                    let s = b.calculate();
                    if part == 1 {
                        assert!(s.utility.is_some())
                    } else {
                        assert!(s.attack.is_some(), "{weapon}");
                    }
                    emit(&b);
                    if part == 2 && source == "GalvanicRoundsAmmoPlayer" {
                        let mut loading = b.clone();
                        loading.set_loading(1, true);
                        emit(&loading);
                    }
                }
            }
        }
    }
}
fn non_weapon_cases() {
    for id in [
        "TriggeredThunderousImpactPlayer",
        "TriggeredMountainsWakePlayer",
        "ExplodingPoisonToadPlayer",
        "ConductiveRunesPlayer",
        "TriggeredBloodNovaFromLifeFlaskPlayer",
    ] {
        let mut b = attack("Shortsword", id, true);
        b.include_in_full_dps(0, true);
        let count = game().skill_parts(id).count().max(1);
        for part in 1..=count {
            for (level, quality) in [(1, 0), (20, 0), (20, 20)] {
                let mut g = b.skills()[0].gems[0].clone();
                g.level = level;
                g.quality = quality;
                b.update_gem(0, 0, &g);
                b.set_skill_part(0, part);
                let cast = b
                    .calculate()
                    .spell
                    .unwrap_or_else(|| panic!("{id} {part} {quality}"));
                assert!(cast.non_weapon_attack);
                let mut plain = Build::default();
                plain.set_level(85);
                support_or_skill(&mut plain, id, None);
                plain.update_gem(0, 0, &g);
                plain.set_skill_part(0, part);
                emit(&plain);
                emit(&b);
            }
        }
    }
}
fn storm_sample(source: &str, part: usize) -> Build {
    let mut b = Build::default();
    b.set_level(85);
    support_or_skill(&mut b, "ElementalStormPlayer", None);
    support_or_skill(&mut b, source, None);
    b.select_skill(0);
    b.set_skill_part(0, part);
    b
}
fn storm_cases() {
    for source in ["SparkPlayer", "EssenceDrainPlayer", "FireballPlayer"] {
        for part in 1..=4 {
            let mut b = storm_sample(source, part);
            for (cfg, mods) in [
                ("", ""),
                ("", "Trigger Elemental Storm on Critical Hit with Spells"),
                ("", "Skills have -1 seconds to Cooldown"),
                (
                    "",
                    "Trigger Elemental Storm on Critical Hit with Spells\nSkills have -5 seconds to Cooldown",
                ),
                (
                    r#"<Input name="cooldownMode" string="AVERAGE"/>"#,
                    "Trigger Elemental Storm on Critical Hit with Spells\nSkills have 50% chance to not consume a cooldown when used",
                ),
                (
                    r#"<Input name="cooldownMode" string="AVERAGE"/>"#,
                    "Skills have 50% chance to not consume a cooldown when used",
                ),
                (
                    "",
                    "30% increased Skill Effect Duration\n50% increased Cast Speed\n100% increased Critical Hit Chance for Spells",
                ),
            ] {
                let c = configured(&b, cfg, mods);
                assert_eq!(
                    c.calculate().spell.unwrap().trigger.is_some(),
                    source != "EssenceDrainPlayer"
                );
                emit(&c);
            }
            support_or_skill(&mut b, "BallLightningPlayer", None);
            b.select_skill(0);
            emit(&b);
        }
    }
}
fn equipped_trigger_cases() {
    for (name, slot) in [
        ("Choir of the Storm", "Amulet"),
        ("Dusk Vigil", "Weapon 1"),
        ("Earthbound", "Weapon 1"),
    ] {
        let mut b = if slot == "Amulet" {
            stage_sample("SparkPlayer", 1, 0)
        } else {
            Build::default()
        };
        b.set_level(85);
        unique_item(&mut b, name, slot);
        assert_eq!(b.skills().len(), 2, "{name}");
        b.select_skill(1);
        b.set_condition("EnemyShocked", true);
        for bonus in ["", "+240 to Intelligence"] {
            let c = configured(&b, "", bonus);
            for i in 0..2 {
                let mut c = c.clone();
                c.select_skill(i);
                let hit = c.calculate().spell.expect(name);
                if i == 1 {
                    assert!(hit.trigger.is_some(), "{name}");
                }
                emit(&c);
            }
        }
        if slot == "Weapon 1" {
            b.include_in_full_dps(1, true);
            support_or_skill(&mut b, "SupportRapidCastingPlayer", Some(0));
            emit(&b);
            let original = b.calculate();
            let id = b.items()[0].id.clone();
            b.equip(&id, None);
            assert!(b.skills().is_empty());
            b = Build::import(&b.xml()).unwrap();
            b.equip(&id, Some(slot));
            b.select_skill(1);
            assert_eq!(b.skills()[0].gems.len(), 2);
            assert_eq!(b.calculate(), original);
            emit(&configured(&b, "", "+240 to Intelligence"));
        }
    }
}
fn trigger_chain_cases() {
    for source in ["ShardOfWinterPlayer", "ArohonguiBloodMoonPlayer"] {
        let mut b = storm_sample(source, 1);
        for part in [1, 2] {
            b.set_skill_part(1, part);
            emit(&b);
        }
    }
    // Changing the displayed support action must not hide the spell
    // powering a different group.
    for mut b in [storm_sample("SparkPlayer", 1), {
        let mut b = energy_sample("MetaCastOnCritPlayer", &["CometPlayer"], 2);
        add_decay_gem(&mut b, "SparkPlayer", 20, None);
        b.select_skill(0);
        b
    }] {
        support_or_skill(&mut b, "SupportManaFlarePlayer", Some(1));
        b.select_skill(0);
        for action in [1, 2] {
            b.set_support_action(1, action);
            assert_eq!(b.support_actions(1).unwrap().0, action);
            emit(&b);
        }
    }
    // Mana Flare needs an untriggered source, unlike Dusk Vigil.
    for parent in ["MetaCastOnCritPlayer", "MetaCastOnDodgePlayer"] {
        let mut b = energy_sample(parent, &["CometPlayer"], 2);
        b.include_in_full_dps(0, false);
        support_or_skill(&mut b, "SupportManaFlarePlayer", Some(0));
        add_decay_gem(&mut b, "SparkPlayer", 20, None);
        b.select_skill(0);
        for action in [3, 2] {
            b.set_meta_spell(0, action);
            assert_eq!(b.skills()[0].meta_action, Some(action));
            emit(&b);
        }
    }
    for id in [
        "UniqueDuskVigilTriggeredBlazingClusterPlayer",
        "ElementalStormPlayer",
        "UniqueBreachLightningBoltPlayer",
    ] {
        let mut b = energy_sample("MetaCastOnDodgePlayer", &["SparkPlayer"], 2);
        add_decay_gem(&mut b, id, 1, None);
        b.select_skill(1);
        for action in [2, 1] {
            b.set_meta_spell(0, action);
            emit(&b);
            emit(&configured(&b, "", "25% faster Dodge Roll"));
        }
        b.set_group_weapon_sets(0, [false, true, false]);
        emit(&b);
    }
    let mut b = storm_sample("UniqueBreachLightningBoltPlayer", 1);
    for i in 0..2 {
        b.select_skill(i);
        emit(&b);
    }
    add_decay_gem(&mut b, "SparkPlayer", 20, None);
    for i in 0..2 {
        b.select_skill(i);
        emit(&b);
    }
}
fn item_trigger_cases() {
    for id in [
        "UniqueBreachLightningBoltPlayer",
        "UniqueDuskVigilTriggeredBlazingClusterPlayer",
        "UniqueEarthboundTriggeredSparkPlayer",
    ] {
        for source in [
            "SparkPlayer",
            "DespairPlayer",
            "BallLightningPlayer",
            "FireballPlayer",
        ] {
            let mut b = stage_sample(id, 1, 0);
            add_decay_gem(&mut b, source, 20, None);
            b.select_skill(0);
            b.include_in_full_dps(0, true);
            for shocked in [false, true] {
                b.set_condition("EnemyShocked", shocked);
                let c = if shocked {
                    configured(
                        &b,
                        "",
                        "100% increased Critical Hit Chance for Spells\n30% increased Cast Speed\n50% increased Cooldown Recovery Rate",
                    )
                } else {
                    b.clone()
                };
                let hit = c.calculate().spell.unwrap();
                assert_eq!(
                    hit.trigger.is_some(),
                    source != "DespairPlayer" || id.contains("DuskVigil"),
                    "{id} {source}"
                );
                emit(&c);
            }
        }
    }
}
fn trigger_source_cases() {
    for id in [
        "HollowResonancePlayer",
        "ElementalExpressionTriggeredPlayer",
    ] {
        for source in ["SparkPlayer", "BonespearFieldPlayer"] {
            for rolled in [false, true] {
                let mut b = attack("Shortsword", id, rolled);
                support_or_skill(&mut b, source, None);
                b.select_skill(0);
                b.include_in_full_dps(0, true);
                for mods in [
                    "",
                    "100% increased Critical Hit Chance for Spells\n50% increased Cast Speed",
                    "100% increased Attack Speed\n+40 to Dexterity",
                    "Trigger Elemental Expression on Melee Critical Hit",
                ] {
                    let c = configured(&b, "", mods);
                    assert!(c.calculate().attack.unwrap().trigger.is_some());
                    emit(&c);
                }
            }
        }
    }
}
fn triggered_cases() {
    attack_actions([
        ("Forge Maul", "AnchorDropPlayer"),
        ("Shortsword", "WeaponmasterTriggeredBladePillarPlayer"),
        ("Shortsword", "TriggeredBuriedBladeFromFrenzyChargePlayer"),
        ("Shortsword", "ChaosSpearTriggerChaosSurgePlayer"),
        ("Shortsword", "TrapConduitBeamPlayer"),
        ("Shortsword", "ReleaseDartsPlayer"),
        ("Shortsword", "ElementalExpressionTriggeredPlayer"),
        ("Shortsword", "AmazonTriggerElementalSurgePlayer"),
        (
            "Shortsword",
            "EngulfedInDarknessFromHitWithChaosSkillsPlayer",
        ),
        ("Shortsword", "TriggeredFleshChunksOnKillPlayer"),
        ("Shortsword", "GeminiSurgePlayer"),
        ("Shortsword", "HollowResonancePlayer"),
        ("Shortsword", "IceFragmentsPlayer"),
        ("Shortsword", "TriggeredImpalingBladeOnStunPlayer"),
        ("Shortsword", "TriggeredMoltenShowerPlayer"),
        ("Shortsword", "TriggeredMoonbeamFromPowerChargePlayer"),
        ("Shortsword", "ReleaseToxinsPlayer"),
        ("Shortsword", "SandDiskPlayer"),
        ("Shortsword", "SmashToSmithereensPlayer"),
        ("Shortsword", "TriggeredToxicPustuleOnPoisonPlayer"),
        ("Shortsword", "VividStampedePlayer"),
    ]);
    spell_actions([
        "ValakosChargePlayer",
        "EternalScreamsPlayer",
        "CorpsewadeCorpseCloudPlayer",
        "ElementalStormPlayer",
    ]);
}
fn granted_attack_cases() {
    attack_actions([
        ("Glass Shank", "BatwingBrumePlayer"),
        ("Shortsword", "BonespearFieldPlayer"),
        ("Razor Quarterstaff", "CrushingFearPlayer"),
        ("Glass Shank", "DuplicityPlayer"),
        ("Shortsword", "FragmentsOfThePastPlayer"),
        ("Shortsword", "GuillotineDropPlayer"),
        ("Shortsword", "HollowFocusPlayer"),
        ("Shortsword", "MaligarosPerfectionPlayer"),
        ("Forge Maul", "MoltenForgeFallPlayer"),
        ("Heavy Bow", "PhantasmalArrowPlayer"),
        ("Hardwood Spear", "RighteousDescentPlayer"),
        ("Hardwood Spear", "ShatteringSpitePlayer"),
        ("Shortsword", "SiegeOfSandsPlayer"),
        ("Shield", "NightfallSoaringMidnightPlayer"),
        ("Forge Maul", "StarbornOnslaughtPlayer"),
        ("Hardwood Spear", "TasaliosChargePlayer"),
        ("Shortsword", "VoltaicBarrierPlayer"),
    ]);
}
// Explicit expectations keep a missing secondary hit from passing as a utility cast.
fn expect_weapon_action(b: &Build, id: &str, part: usize) {
    let stats = b.calculate();
    let utility = matches!(
        (id, part),
        ("SiegeOfTimePlayer", 2)
            | ("BrinerotConduitPlayer", 3)
            | ("ShadowIllusionPlayer" | "VoidIllusionPlayer", 1 | 2)
            | (
                "HonourboundBladeEmpowermentPlayer"
                    | "CulturalBannerKaruiPlayer"
                    | "CulturalBannerMarakethPlayer",
                1
            )
    );
    assert!(
        if utility {
            stats.utility.is_some()
        } else {
            stats.attack.is_some()
        },
        "{id} {part}"
    );
}
fn attack_actions<'a>(actions: impl IntoIterator<Item = (&'a str, &'a str)>) {
    for (base, id) in actions {
        for (level, quality, rolled) in [(1, 0, false), (20, 0, true), (20, 20, true)] {
            let mut b = if matches!(base, "Shield" | "Unarmed") {
                let mut b = if base == "Shield" {
                    shield_sample()
                } else {
                    Build::default()
                };
                support_or_skill(&mut b, id, None);
                b
            } else {
                attack(base, id, rolled)
            };
            let mut g = b.skills()[0].gems[0].clone();
            g.quality = quality;
            g.level = level;
            b.update_gem(0, 0, &g);
            b.include_in_full_dps(0, true);
            let mut parts = game().attack_parts(id).collect::<Vec<_>>();
            if parts.is_empty() {
                parts.push((1, "Primary"));
            }
            for (part, _) in parts {
                b.set_skill_part(0, part);
                expect_weapon_action(&b, id, part);
                emit(&b);
            }
        }
    }
}
fn blade_cases() {
    for base in ["Shortsword", "Montante", "Glass Shank"] {
        for rolled in [true, false] {
            let b = attack(base, "", rolled);
            assert!(b.calculate().attack.is_some(), "{base}");
            emit(&b);
        }
    }
    for gem in game().hit_gems(true) {
        let id = gem.skill.as_str();
        if id == "ShockwaveTotemPlayer" {
            continue;
        }
        let kinds = game().attack_weapons(id).unwrap();
        for (kind, base) in [
            ("One Hand Sword", "Shortsword"),
            ("Two Hand Sword", "Montante"),
            ("Dagger", "Glass Shank"),
        ] {
            if (id == "ParrySwordTwoHandPlayer" && kind != "Two Hand Sword")
                || !kinds.iter().any(|s| s == kind)
                || (kind == "Two Hand Sword"
                    && matches!(
                        id,
                        "MeleeSwordSwordPlayer" | "ParrySwordPlayer" | "GladiatorsProwessPlayer"
                    ))
            {
                continue;
            }
            for rolled in [false, true] {
                let mut b = attack(base, id, rolled);
                if matches!(id, "RainOfBladesPlayer" | "TemperWeaponPlayer") {
                    b.set_skill_part(0, 2);
                }
                expect_weapon_action(&b, id, b.skills()[0].part.unwrap_or(1));
                emit(&b);
            }
        }
    }
}

fn weapon_cases() {
    let mut staff = stage_sample("MeleeQuarterstaffPlayer", 1, 0);
    let mut strike = staff.skills()[0].gems[0].clone();
    strike.level = 1;
    staff.update_gem(0, 0, &strike);
    emit(&configured(&staff, "", "Hollow Palm Technique"));
    let mut fire = stage_sample("BoneshatterPlayer", 1, 0);
    let gloves=fire.add_item("Rarity: RARE\nFire Fist\nStocky Mitts\nImplicits: 0\nHas 9 to 14 Fire damage, +3 to +5 per Boss's Face Broken\nCan Attack as though using a One Handed Mace while both of your hand slots are empty\nUnarmed Attacks that would use an Equipped One Hand Mace's damage use this Item's damage").unwrap();
    fire.equip(&gloves, Some("Gloves"));
    fire.set_skill_counter("configBossFaceBroken", 10);
    emit(&fire);
    let weapon = fire.add_item("Rarity: NORMAL\nWooden Club").unwrap();
    fire.equip(&weapon, Some("Weapon 1"));
    emit(&fire);
    for (id, level) in [
        ("IceStrikePlayer", 1),
        ("IceStrikePlayer", 20),
        ("FallingThunderPlayer", 15),
    ] {
        let mut b = stage_sample(id, 1, 0);
        let mut g = b.skills()[0].gems[0].clone();
        g.level = level;
        b.update_gem(0, 0, &g);
        let mut b = configured(&b, "", "Hollow Palm Technique");
        emit(&b);
        let body=b.add_item("Rarity: RARE\nTest\nHermit Garb\nImplicits: 0\n+217 to Evasion Rating\n+112 to maximum Energy Shield").unwrap();
        b.equip(&body, Some("Body Armour"));
        emit(&b);
        let staff = b.add_item("Rarity: NORMAL\nWrapped Quarterstaff").unwrap();
        b.equip(&staff, Some("Weapon 1"));
        emit(&b);
    }
    for id in ["BoneshatterPlayer", "IceStrikePlayer"] {
        let mut b = stage_sample(id, 1, 0);
        unique_item(&mut b, "Facebreaker", "Gloves");
        for broken in [0, 60] {
            let extra = if id == "IceStrikePlayer" {
                "Hollow Palm Technique"
            } else {
                "+80 to Strength"
            };
            emit(&configured(
                &b,
                &format!(r#"<Input name="configBossFaceBroken" number="{broken}"/>"#),
                extra,
            ));
        }
    }
    let mut strike = attack("Forge Maul", "BoneshatterPlayer", true);
    let single = configured(
        &strike,
        "",
        "Non-Vaal Strike Skills target 1 additional nearby Enemy",
    );
    assert_eq!(single.calculate().strike_targets, Some(2));
    emit(&single);
    support(&mut strike, "SupportAncestralCallPlayer");
    let boosted = configured(
        &strike,
        "",
        "Non-Vaal Strike Skills target 2 additional nearby Enemies",
    );
    assert_eq!(boosted.calculate().strike_targets, Some(5));
    emit(&boosted);
    let mut dual = attack("Wooden Club", "MeleeMaceMacePlayer", false);
    let weapon = dual
        .add_item("Rarity: MAGIC\nWooden Club\n+10 to Weapon Range")
        .unwrap();
    dual.equip(&weapon, Some("Weapon 1"));
    for b in [
        Build::default(),
        dual,
        attack("Forge Maul", "BoneshatterPlayer", true),
    ] {
        let b = configured(&b, "", "+0.2 metres to Melee Strike Range");
        assert!(b.calculate().weapon_range_metres.is_some());
        emit(&b);
    }
    for id in [
        "ElectrocutingArrowPlayer",
        "EscapeShotPlayer",
        "FreezingSalvoPlayer",
        "MagneticSalvoPlayer",
        "RainOfArrowsPlayer",
        "ShockchainArrowPlayer",
        "SpiralVolleyPlayer",
        "TornadoShotPlayer",
        "ToxicGrowthPlayer",
        "VineArrowPlayer",
        "BlazingVortexPlayer",
    ] {
        for rolled in [false, true] {
            let b = attack("Heavy Bow", id, rolled);
            assert!(b.calculate().attack.is_some(), "{id}");
            emit(&b);
        }
    }
    for id in [
        "BloodHuntPlayer",
        "CullTheWeakPlayer",
        "DisengagePlayer",
        "ElementalSunderingPlayer",
        "ExplosiveSpearPlayer",
        "FangsOfFrostPlayer",
        "GlacialLancePlayer",
        "LightningSpearPlayer",
        "PrimalStrikesPlayer",
        "RakePlayer",
        "RapidAssaultPlayer",
        "SpearOfSolarisPlayer",
        "SpearfieldPlayer",
        "StormLancePlayer",
        "ThunderousLeapPlayer",
        "TwisterPlayer",
        "WhirlingSlashPlayer",
        "WhirlwindLancePlayer",
        "WindSerpentsFuryPlayer",
    ] {
        for rolled in [false, true] {
            let b = attack("Hardwood Spear", id, rolled);
            assert!(b.calculate().attack.is_some(), "{id}");
            emit(&b);
        }
    }
    for id in [
        "FlickerStrikePlayer",
        "FrozenLocusPlayer",
        "GlacialCascadePlayer",
        "HandOfChayulaPlayer",
        "KillingPalmPlayer",
        "ShatteringPalmPlayer",
        "SiphoningStrikePlayer",
        "StaggeringPalmPlayer",
        "TempestBellPlayer",
        "TempestFlurryPlayer",
        "VaultingImpactPlayer",
        "WaveOfFrostPlayer",
        "WhirlingAssaultPlayer",
        "GaleStrikePlayer",
    ] {
        for rolled in [false, true] {
            let b = attack("Razor Quarterstaff", id, rolled);
            assert!(b.calculate().attack.is_some(), "{id}");
            emit(&b);
        }
    }
    for id in [
        "EarthshatterPlayer",
        "ForgeHammerPlayer",
        "HammerOfTheGodsPlayer",
        "LeapSlamPlayer",
        "MoltenBlastPlayer",
        "RollingSlamPlayer",
        "StampedePlayer",
        "SunderPlayer",
        "VolcanicFissurePlayer",
    ] {
        for rolled in [false, true] {
            let b = attack("Forge Maul", id, rolled);
            assert!(b.calculate().attack.is_some(), "{id}");
            emit(&b);
        }
    }
}

fn defence_cases() {
    let mut b = stage_sample("SparkPlayer", 1, 0);
    unique_item(&mut b, "Coward's Legacy", "Belt");
    for low in [false, true] {
        b.set_condition("LowLife", low);
        emit(&configured(
            &b,
            "",
            "+265 to maximum Life\n+125 to maximum Mana\n30% of Damage is taken from Mana before Life\n25% of Life loss from Hits is prevented, then that much Life is lost over 4 seconds instead",
        ));
    }
    for id in [
        "ExplosiveGrenadePlayer",
        "ClusterGrenadePlayer",
        "FlashGrenadePlayer",
        "OilGrenadePlayer",
        "ShockGrenadePlayer",
        "ToxicGrenadePlayer",
        "SulphiteGrenadePlayer",
    ] {
        emit(&attack("Makeshift Crossbow", id, false));
        emit(&attack("Gemini Crossbow", id, true));
    }
    for (base, id) in [
        ("Leather Buckler", ""),
        ("Splintered Tower Shield", "ShieldWallPlayer"),
        ("Splintered Tower Shield", "ShieldThrowPlayer"),
        ("Splintered Tower Shield", "ShieldChargePlayer"),
        ("Splintered Tower Shield", "ResonatingShieldPlayer"),
    ] {
        let mut b = Build::default();
        b.set_level(85);
        let shield = b
            .add_item(&format!(
                "Rarity: RARE\nParity Shield\n{base}\nQuality: 20\nImplicits: 0\n+41 to Armour"
            ))
            .unwrap();
        b.equip(&shield, Some("Weapon 2"));
        if !id.is_empty() {
            b.add_gem(game().gems.iter().find(|g| g.skill == id).unwrap(), None)
                .unwrap();
        }
        emit(&b);
    }

    let from_base = shield_sample();
    let explicit = Build::import(
        &from_base
            .xml()
            .replace("Implicits: 0", "Implicits: 1\nGrants Skill: Raise Shield"),
    )
    .unwrap();
    let stats = explicit.calculate();
    assert_eq!(stats.attack, from_base.calculate().attack);
    assert!(
        stats
            .applied
            .iter()
            .any(|(_, line)| line == "Grants Skill: Raise Shield"),
        "{:?}",
        stats.omitted
    );
    emit(&explicit);
    emit(&from_base);
    let mut b = Build::default();
    b.set_level(85);
    let shield=b.add_item("Rarity: RARE\nParity Shield\nSplintered Tower Shield\nQuality: 20\nImplicits: 0\n+4% to Block chance").unwrap();
    b.equip(&shield, Some("Weapon 2"));
    let plate = b.add_item("Rarity: NORMAL\nSteel Plate").unwrap();
    b.equip(&plate, Some("Body Armour"));
    emit(&configured(
        &b,
        "",
        "+70% to Block chance\n+10% to maximum Block chance\n30% increased Movement Speed",
    ));
    let mut attack = b.clone();
    add_decay_gem(&mut attack, "ShieldChargePlayer", 20, None);
    let bonus = "+100 to Armour\n25% increased Armour\n43% increased Armour from Equipped Body Armour\n20% more Armour from Equipped Body Armour\n100% increased Armour, Evasion and Energy Shield from Equipped Shield\n40% increased Energy Shield from Equipped Focus";
    let boosted = configured(&attack, "", bonus);
    assert_eq!(
        boosted.calculate().attack.unwrap().dps,
        attack.calculate().attack.unwrap().dps
    );
    emit(&boosted);
    let mut converted = b.clone();
    let boots = converted
        .add_item("Rarity: RARE\nParity Feet\nRough Greaves\nImplicits: 0\n+57 to Evasion Rating")
        .unwrap();
    converted.equip(&boots, Some("Boots"));
    emit(&configured(
        &converted,
        "",
        &format!(
            "{bonus}\nConvert all Armour to Evasion Rating\nEvasion Rating from Equipped Body Armour is halved\nEvasion Rating from Equipped Helmet, Gloves and Boots is doubled"
        ),
    ));
    b.equip(&plate, None);
    b.equip(&shield, None);
    for custom in [
        "+10000 to Armour\n+4000 to Evasion Rating\n+50% to Chaos Resistance\n10% additional Physical Damage Reduction\n+300 to maximum Energy Shield",
        "+9000 to Evasion Rating\nGain Deflection Rating equal to 15% of Evasion Rating\n20% increased Deflection Rating",
        "+300 to maximum Energy Shield\n+50 to maximum Runic Ward\n+80% to all Elemental Resistances\n20% increased Stun Threshold\n15% increased Ailment Threshold\n10% faster start of Energy Shield Recharge",
        "+973 to maximum Energy Shield\nAdd 8% of maximum Energy Shield to your Stun Threshold\nAdd 12% of maximum Energy Shield to your Stun Threshold\nAdd 12% of maximum Energy Shield to your Ailment Threshold",
        "+973 to maximum Energy Shield\nAdd 15% of maximum Energy Shield to your Freeze Threshold\nAdd 50% of maximum Energy Shield to your Freeze Threshold\n25% increased Freeze Threshold",
        "30% of Damage is taken from Mana before Life\n+1 to Maximum Frenzy Charges\n+2 to Maximum Power Charges\n+1 to Maximum Endurance Charges",
        "15% additional Physical Damage Reduction\n+133% to all Elemental Resistances",
    ] {
        emit(&configured(&b, "", custom));
    }
}

fn shield_sample() -> Build {
    let mut b = Build::default();
    b.set_level(85);
    let shield=b.add_item("Rarity: RARE\nParity Shield\nSplintered Tower Shield\nQuality: 20\nImplicits: 0\n+4% to Block chance").unwrap();
    b.equip(&shield, Some("Weapon 2"));
    configured(
        &b,
        "",
        "+500 to maximum Energy Shield\n+40% to Fire Resistance\n+1000 to Evasion Rating\n15% increased Movement Speed\n40% increased Block chance",
    )
}

fn decay_build(id: &str, level: u32) -> Build {
    let mut b = Build::default();
    b.set_level(85);
    add_decay_gem(&mut b, id, level, None);
    b.set_dot_part(0, true);
    b
}

fn add_decay_gem(b: &mut Build, id: &str, level: u32, group: Option<usize>) {
    support_or_skill(b, id, group);
    let skills = b.skills();
    let index = group.unwrap_or(skills.len() - 1);
    let mut gem = skills[index].gems.last().unwrap().clone();
    gem.level = level;
    b.update_gem(index, skills[index].gems.len() - 1, &gem);
}
fn decay_sample() -> Build {
    let mut b = decay_build("SoulrendPlayer", 20);
    add_decay_gem(&mut b, "EssenceDrainPlayer", 20, None);
    add_decay_gem(&mut b, "SupportDecayPlayer", 1, Some(1));
    add_decay_gem(&mut b, "ContagionPlayer", 20, None);
    b
}
fn decay_cases() {
    for id in ["EssenceDrainPlayer", "SoulrendPlayer", "ContagionPlayer"] {
        let mut b = decay_build(id, 20);
        support(&mut b, "SupportDrainedAilmentPlayer");
        b.include_in_full_dps(0, true);
        for consumed in [false, true] {
            b.set_condition("AilmentConsumed", consumed);
            b.set_dot_part(0, true);
            emit(&b);
            if id != "ContagionPlayer" {
                b.set_dot_part(0, false);
                emit(&b);
            }
        }
    }
    for id in [
        "ContagionPlayer",
        "EssenceDrainPlayer",
        "SoulrendPlayer",
        "ProfaneRitualPlayer",
        "SoulExtractionPlayer",
    ] {
        for level in [1, 10, 20, 31] {
            let mut b = decay_build(id, level);
            emit(&b);
            emit(&configured(
                &b,
                r#"<Input name="enemyIsBoss" string="Pinnacle" />"#,
                "30% increased Cast Speed\n25% increased Chaos Damage\n40% increased Spell Damage\n50% increased Damage over Time\n20% increased Skill Effect Duration\n17% increased Decay inflicted",
            ));
            if matches!(id, "EssenceDrainPlayer" | "SoulrendPlayer") {
                let mut g = b.skills()[0].gems[0].clone();
                g.quality = 20;
                b.update_gem(0, 0, &g);
                emit(&b);
                b.set_dot_part(0, false);
                emit(&b);
            }
        }
        let mut b = decay_build(id, 20);
        if !matches!(id, "SoulrendPlayer" | "SoulExtractionPlayer") {
            add_decay_gem(&mut b, "SupportDecayPlayer", 1, Some(0));
            emit(&b);
        } else {
            emit(&configured(
                &b,
                r#"<Input name="conditionEnemyAlwaysDecayed" boolean="true" />"#,
                "",
            ));
        }
    }
    let mut extraction = decay_build("SoulExtractionPlayer", 20);
    add_decay_gem(&mut extraction, "ProfaneRitualPlayer", 20, None);
    emit(&extraction);
    let mut b = decay_sample();
    emit(&b);
    add_decay_gem(&mut b, "EssenceDrainPlayer", 18, None);
    emit(&b);
    emit(&configured(
        &b,
        "",
        "50% more Decay inflicted\n100% increased Damage\n+2 to Level of all Chaos Spell Skills",
    ));
    let mut g = b.skills()[1].gems[0].clone();
    g.enabled = false;
    b.update_gem(1, 0, &g);
    emit(&b);
}

fn dot_cases() {
    let mut spell = Build::default();
    spell.set_level(85);
    spell
        .add_gem(
            game()
                .gems
                .iter()
                .find(|g| g.skill == "BoneCagePlayer")
                .unwrap(),
            None,
        )
        .unwrap();
    for mut base in [
        spell,
        attack("Heavy Bow", "LightningArrowPlayer", true),
        attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
    ] {
        for id in [
            "SupportPoisonPlayer",
            "SupportPoisonPlayerTwo",
            "SupportBleedPlayer",
            "SupportBleedPlayerTwo",
            "SupportBleedPlayerThree",
        ] {
            let mut b = base.clone();
            support(&mut b, id);
            emit(&b);
        }
        support(&mut base, "SupportPoisonPlayerTwo");
        for id in [
            "SupportDeadlyPoisonPlayer",
            "SupportDeadlyPoisonPlayerTwo",
            "SupportAddedChaosDamagePlayer",
            "SupportElementalFocusPlayer",
        ] {
            let mut b = base.clone();
            support(&mut b, id);
            emit(&b);
        }
    }
    for id in ["BoneCagePlayer", "EssenceDrainPlayer"] {
        let mut b = Build::default();
        b.add_gem(game().gems.iter().find(|g| g.skill == id).unwrap(), None)
            .unwrap();
        for custom in [
            "50% chance to Poison on Hit\nAdds 20 to 60 Physical Damage to Spells\nAdds 3 to 23 Chaos Damage to Spells\n30% chance to inflict Bleeding",
            "100% chance to Poison on Hit\nTargets can be affected by +2 of your Poisons at the same time",
            "70% chance to Poison on Hit\nTargets can be affected by +1 of your Poisons at the same time\nDouble the number of your Poisons that targets can be affected by at the same time",
        ] {
            emit(&configured(
                &b,
                r#"<Input name="enemyChaosResist" number="25"/>"#,
                custom,
            ));
        }
    }
}

fn infernal_sample() -> Build {
    let mut b = attack("Wrapped Quarterstaff", "MeleeQuarterstaffPlayer", false);
    b.set_level(85);
    add_decay_gem(&mut b, "InfernalCryPlayer", 20, None);
    b.select_skill(0);
    b.set_warcry_power(Some(20));
    configured(
        &b,
        "",
        "Warcries have 15% chance to Empower 3 additional Attacks",
    )
}
fn inactive_buff_cases(b: &Build) {
    assert_eq!(b.skills().len(), 2);
    let xml = b.xml();
    let (first, second) = xml.split_once("</Skill>").unwrap();
    for (from, to) in [
        (r#"<Skill enabled="true""#, r#"<Skill enabled="false""#),
        (r#"set1="true""#, r#"set1="false""#),
        (r#"<Gem enabled="true""#, r#"<Gem enabled="false""#),
        (
            r#"<Gem enabled="true""#,
            r#"<Gem enableGlobal1="false" enabled="true""#,
        ),
    ] {
        assert!(second.contains(from));
        let build =
            Build::import(&format!("{first}</Skill>{}", second.replacen(from, to, 1))).unwrap();
        emit(&build);
    }
}
fn demon_cases() {
    let mut spark = Build::default();
    spark.set_level(85);
    add_decay_gem(&mut spark, "SparkPlayer", 20, None);
    for mut b in [spark, attack("Forge Maul", "LeapSlamPlayer", true)] {
        add_decay_gem(&mut b, "DemonFormPlayer", 20, None);
        b.select_skill(0);
        b.include_in_full_dps(0, true);
        inactive_buff_cases(&b);
        for q in [0, 20] {
            let mut gem = b.skills()[1].gems[0].clone();
            gem.quality = q;
            b.update_gem(1, 0, &gem);
            for count in [1, 7, 15] {
                b.set_skill_counter("demonFormStacks", count);
                b.set_demon_form(true);
                emit(&b);
                emit(&configured(&b, "", "Demonflame has no maximum"));
                emit(&configured(&b, "", "Chaos Inoculation"));
                b.set_demon_form(false);
                emit(&b);
            }
        }
    }
}
fn tornado_cases() {
    for (level, quality) in [(1, 0), (20, 0), (20, 20)] {
        let mut b = Build::default();
        b.set_level(95);
        add_decay_gem(&mut b, "TornadoPlayer", level, None);
        let mut gem = b.skills()[0].gems[0].clone();
        gem.quality = quality;
        b.update_gem(0, 0, &gem);
        b.include_in_full_dps(0, true);
        assert!(b.calculate().spell.unwrap().dot.unwrap().dps > 0.);
        for mods in [
            "",
            "35% increased Cast Speed\n27% increased Skill Effect Duration\n25% increased Cost Efficiency",
            "32% increased Spell Damage",
            "44% increased Physical Damage",
            "20% increased Area Damage",
            "50% increased Damage over Time",
        ] {
            emit(&configured(&b, "", mods));
        }
    }
}
fn persistent_cooldown_cases() {
    utility_actions([
        "MetaBarrierInvocationPlayer",
        "MetaElementalInvocationPlayer",
        "MetaReapersInvocationPlayer",
    ]);
    utility_actions([
        "GhostDancePlayer",
        "TimeOfNeedPlayer",
        "RavenousSwarmPlayer",
    ]);
    for (level, q) in [(1, 0), (20, 0), (20, 20)] {
        let mut b = Build::default();
        b.set_level(85);
        add_decay_gem(&mut b, "ArcticArmourPlayer", level, None);
        let mut gem = b.skills()[0].gems[0].clone();
        gem.quality = q;
        b.update_gem(0, 0, &gem);
        b.include_in_full_dps(0, true);
        assert!(b.calculate().spell.is_some());
        emit(&b);
        emit(&configured(
            &b,
            "",
            "35% increased Cold Damage\nAdds 5 to 12 Cold Damage to Spells\n40% increased Cast Speed\n25% increased Cooldown Recovery Rate\n50% increased Freeze Buildup",
        ));
    }
}
fn persistent_timing_cases() {
    persistent_cooldown_cases();
    utility_actions([
        "BloodBoilPlayer",
        "LeechBearerPlayer",
        "WeaponmasterBloodLossReservationPlayer",
        "CadigansMasterworkPlayer",
        "MetaDeadeyeMarksPlayer",
        "EnduringLegacyReservationPlayer",
        "CulturalBannerEzomytePlayer",
        "FulminationPlayer",
        "OakswornFlamePlayer",
        "PowerLeylinesPlayer",
        "PrimalBountyPlayer",
        "PyromanticPactPlayer",
        "ScapegoatPlayer",
        "SerpentBearerPlayer",
        "SirensScalesPlayer",
        "StoneWardPlayer",
        "TransiencePlayer",
        "WarmthPlayer",
        "MalicePlayer",
        "AlignFatePlayer",
        "IdleHandsPlayer",
        "MirrorOfRefractionPlayer",
        "MetaSpellslingerPlayer",
        "BeetleSwarmPlayer",
        "BastionOfLightPlayer",
        "BloodHarvestReservationPlayer",
        "FuturePastPlayer",
        "RaiseHuskPlayer",
        "TameBeastPlayer",
    ]);
}
fn runic_tempering_cases() {
    let mut b = stage_sample("SparkPlayer", 1, 0);
    b.set_level(95);
    unique_item(&mut b, "Serle's Grit", "Weapon 1");
    let item = b.items()[0].id.clone();
    assert_eq!(b.skills()[1].gems[0].skill, "RunicTemperingPlayer");
    b.select_skill(1);
    b.include_in_full_dps(1, true);
    let mut b = configured(&b, "", "10 to 20 Fire Thorns damage");
    let before = b.calculate().spell.unwrap();
    assert!(before.dps > 0.);
    emit(&b);
    b.select_skill(0);
    b.equip(&item, None);
    assert_eq!(b.skills().len(), 1);
    let mut b = Build::import(&b.code()).unwrap();
    b.equip(&item, Some("Weapon 1"));
    assert_eq!(b.skills().len(), 2);
    b.select_skill(1);
    assert_eq!(before, b.calculate().spell.unwrap());
    emit(&b);
    for (level, quality) in [(1, 0), (20, 0), (20, 20)] {
        let mut b = Build::default();
        b.set_level(95);
        add_decay_gem(&mut b, "RunicTemperingPlayer", level, None);
        let mut gem = b.skills()[0].gems[0].clone();
        gem.quality = quality;
        b.update_gem(0, 0, &gem);
        let empty = b.calculate().spell.unwrap();
        assert_eq!(empty.dps, 0.);
        emit(&b);
        emit(&configured(
            &b,
            "",
            "35% increased Cast Speed\n27% increased Skill Effect Duration\n25% increased Cooldown Recovery Rate\n25% increased Cost Efficiency\n50% increased Runic Ward Cost Efficiency",
        ));
        if quality == 0 {
            b.include_in_full_dps(0, true);
            for source in [
                "8 to 12 Physical Thorns damage",
                "Gain Physical Thorns damage equal to 8% - 12% of maximum Life",
                "15 to 25 Fire Thorns damage",
                "8 to 12 Physical Thorns damage\n50% increased Thorns Damage",
            ] {
                let hit = configured(&b, "", source);
                assert!(hit.calculate().spell.unwrap().dps > 0.);
                emit(&hit);
            }
        }
    }
}
fn granted_timing_cases() {
    runic_tempering_cases();
    persistent_timing_cases();
    spell_actions([
        "EnervatingNovaPlayer",
        "ByrnabasTornadoColdPlayer",
        "ByrnabasTornadoLightningPlayer",
        "TriggeredBloodMoonCrystalPlayer",
    ]);
    utility_actions([
        "CovenantOfGhorrPlayer",
        "CurtainCallPlayer",
        "DancingMiragesPlayer",
        "DominatePlayer",
        "EternalMarchPlayer",
        "IntoTheShadowsPlayer",
        "EternalManaTempestPlayer",
        "SorceryWardPlayer",
        "SummonSpiritOfNgamahuPlayer",
        "TriggeredAbyssalApparitionPlayer",
        "MetaAnimusSplintersPlayer",
        "DetonatePlayer",
        "SuspendInTimePlayer",
    ]);
}
fn utility_timing_cases() {
    utility_actions([
        "RunicReprievePlayer",
        "ApocalypsePlayer",
        "ArchonOfChayulaPlayer",
        "BloodRagePlayer",
        "BloodSacrificePlayer",
        "ContingencyPlanPlayer",
        "EmpoweredMedallionPlayer",
        "RitualSacrificePlayer",
        "BlinkSandPlayer",
        "SelfSacrificePlayer",
        "ShadowstepPlayer",
        "UnboundAvatarPlayer",
        "HolyflameLinkPlayer",
        "DemonFormPlayer",
        "AnimusExchangePlayer",
        "BlessingOfLunarisPlayer",
        "BloodstalkerPlayer",
        "StaffConsecratePlayer",
        "CovenantOfBeidatPlayer",
        "CovenantOfKtashPlayer",
        "EchoingStrikesPlayer",
        "EclipsePlayer",
        "EncaseInJadePlayer",
        "FeastOfFleshPlayer",
        "HollowShellPlayer",
        "InevitableAgonyPlayer",
        "ManaDrainPlayer",
        "MantraOfDestructionPlayer",
        "MeditatePlayer",
        "PoweredByVerisiumPlayer",
        "ReflectionPlayer",
        "CurseOfRepulsionPlayer",
        "SacredGroundPlayer",
        "ShockAndAwePlayer",
        "SlicingWindsPlayer",
        "TheStarsAnswerPlayer",
        "TimeFreezePlayer",
        "TimeSnapPlayer",
        "TriskelionCascadePlayer",
        "UnleashPlayer",
        "WitherPlayer",
        "TemporalRiftPlayer",
        "FortifyingCryPlayer",
    ]);
}
fn utility_actions<'a>(actions: impl IntoIterator<Item = &'a str>) {
    for id in actions {
        for (level, q) in [(1, 0), (20, 0), (20, 20)] {
            let mut b = Build::default();
            b.set_level(95);
            add_decay_gem(&mut b, id, level, None);
            if id == "FortifyingCryPlayer" {
                assert!(b.calculate().utility.is_none());
                let shield = b
                    .add_item("Rarity: NORMAL\nSplintered Tower Shield")
                    .unwrap();
                b.equip(&shield, Some("Weapon 2"));
            }
            let weapon = match id {
                "MantraOfDestructionPlayer" => Some("Razor Quarterstaff"),
                "ArchonOfChayulaPlayer"
                | "EchoingStrikesPlayer"
                | "ReflectionPlayer"
                | "ShockAndAwePlayer"
                | "SlicingWindsPlayer" => Some("Shortsword"),
                _ => None,
            };
            if let Some(name) = weapon {
                assert!(b.calculate().utility.is_none(), "{id} without weapon");
                let it = b
                    .add_item(&format!("Rarity: RARE\nTest\n{name}\nImplicits: 0"))
                    .unwrap();
                b.equip(&it, Some("Weapon 1"));
            }
            let mut gem = b.skills()[0].gems[0].clone();
            gem.quality = q;
            b.update_gem(0, 0, &gem);
            assert!(b.calculate().utility.is_some(), "{id}");
            emit(&b);
            emit(&configured(
                &b,
                "",
                "35% increased Cast Speed\n27% increased Skill Effect Duration\n25% increased Cooldown Recovery Rate\n25% increased Cost Efficiency\n50% increased Runic Ward Cost Efficiency",
            ));
        }
    }
}
fn parry_cases() {
    let mut shield = Build::default();
    shield.set_level(85);
    let off = shield
        .add_item(
            "Rarity: RARE\nGuard\nDesert Buckler\nQuality: 20\nImplicits: 1\nGrants Skill: Parry",
        )
        .unwrap();
    shield.equip(&off, Some("Weapon 2"));
    for line in [
        "",
        "20% increased Parry Range",
        "30% increased Parry Range\n50% increased Parried Debuff Magnitude",
    ] {
        let b = configured(&shield, "", line);
        assert!(b.calculate().parry_range.is_some());
        emit(&b);
    }

    for (base, skill, source) in [
        ("Glass Shank", "ParryDaggerPlayer", None),
        ("Balanced Longsword", "ParrySwordTwoHandPlayer", None),
        ("Shortsword", "ParrySwordPlayer", None),
        ("Razor Quarterstaff", "RedirectionPlayer", None),
        (
            "Razor Quarterstaff",
            "MeleeQuarterstaffPlayer",
            Some("RedirectionPlayer"),
        ),
        ("Wooden Club", "RollingSlamPlayer", Some("ParryPlayer")),
        ("Wooden Club", "BoneshatterPlayer", Some("ParryPlayer")),
        ("Wooden Club", "BoneCagePlayer", Some("ParryPlayer")),
        ("Shortsword", "MeleeSwordSwordPlayer", None),
        ("Balanced Longsword", "Melee2HSwordPlayer", None),
        ("Wooden Club", "RollingSlamPlayer", None),
        ("Forge Maul", "LeapSlamPlayer", Some("RefutationPlayer")),
    ] {
        let mut b = attack(base, skill, true);
        if source == Some("ParryPlayer") {
            let off=b.add_item("Rarity: RARE\nGuard\nDesert Buckler\nQuality: 20\nImplicits: 1\nGrants Skill: Parry").unwrap();
            b.equip(&off, Some("Weapon 2"));
        }
        if let Some(id) = source {
            add_decay_gem(&mut b, id, 20, None);
            b.select_skill(0);
        }
        b.include_in_full_dps(0, true);
        emit(&b);
        b.set_condition("ParryActive", true);
        if source.is_some() {
            inactive_buff_cases(&b);
        }
        for line in [
            "",
            "50% increased Parried Debuff Magnitude",
            "33% increased Parried Debuff Magnitude\n100% chance to inflict Bleeding",
        ] {
            emit(&configured(&b, "", line));
        }
        b.set_enemy_shock(25);
        emit(&b);
        if source == Some("RefutationPlayer") {
            b.select_skill(1);
            emit(&b);
        }
    }
}
fn secondary_weapon_cases() {
    for (base, id) in [
        ("Glass Shank", "BladeOfNightPlayer"),
        ("Glass Shank", "NightmarePlayer"),
        ("Glass Shank", "ShadowAssaultPlayer"),
        ("Glass Shank", "ShadowExtractionPlayer"),
        ("Glass Shank", "ViperStrikePlayer"),
        ("Montante", "BladePlungePlayer"),
        ("Montante", "EarthrendPlayer"),
        ("Heavy Bow", "EscapeShotPlayer"),
        ("Razor Quarterstaff", "ShatteringPalmPlayer"),
        ("Razor Quarterstaff", "StaggeringPalmPlayer"),
        ("Roaring Talisman", "StormhuntPlayer"),
        ("Roaring Talisman", "WalkingCalamityPlayer"),
    ] {
        for rolled in [false, true] {
            let mut b = attack(base, id, rolled);
            b.include_in_full_dps(0, true);
            assert!(game().skill_parts(id).count() >= 2, "{id}");
            for (part, _) in game().skill_parts(id) {
                b.set_skill_part(0, part);
                expect_weapon_action(&b, id, part);
                emit(&b);
            }
        }
    }
}
fn crescendo_cases() {
    for (base, id) in [
        ("Razor Quarterstaff", "IceStrikePlayer"),
        ("Wrapped Quarterstaff", "TempestFlurryPlayer"),
        ("Roaring Talisman", "WolfShredPlayer"),
        ("Hardwood Spear", "PrimalStrikesPlayer"),
        ("Shortsword", "HaemorrhagePlayer"),
        ("Shortsword", "PerforatePlayer"),
    ] {
        for link in ["SupportCrescendoPlayerTwo", "SupportCrescendoPlayerThree"] {
            let mut b = attack(base, id, true);
            support(&mut b, link);
            b.include_in_full_dps(0, true);
            for (part, _) in game().skill_parts(id) {
                b.set_skill_part(0, part);
                assert!(b.calculate().attack.is_some(), "{id} {part} {link}");
                emit(&b);
                let mut extra = configured(
                    &b,
                    "",
                    "Empowered Attacks deal 35% increased Damage\nAncestrally Boosted Attacks deal 30% increased Damage\n50% increased Attack Speed",
                );
                support(&mut extra, "SupportRakiatasFlowPlayer");
                emit(&extra);
                if link.ends_with("Three") && id == "IceStrikePlayer" {
                    support(&mut extra, "SupportAncestralCallPlayer");
                    emit(&extra);
                }
            }
        }
    }
}
fn empowered_cases() {
    for (id, link) in [
        ("BoneshatterPlayer", None),
        ("BoneshatterPlayer", Some("SupportAncestralCallPlayer")),
        ("RollingSlamPlayer", Some("FistOfWarSupportPlayerThree")),
        ("EarthquakePlayer", None),
        ("SparkPlayer", None),
    ] {
        let mut base = if id == "SparkPlayer" {
            stage_sample(id, 1, 0)
        } else {
            attack("Forge Maul", id, true)
        };
        if let Some(link) = link {
            support(&mut base, link);
        }
        support(&mut base, "SupportRakiatasFlowPlayer");
        base.include_in_full_dps(0, true);
        for flag in [false, true] {
            base.set_condition("Empowered", flag);
            for line in [
                "",
                "All Attacks count as Empowered Attacks",
                "Every second Slam Skill you use yourself is Ancestrally Boosted",
            ] {
                if id == "SparkPlayer" && !line.is_empty() {
                    continue;
                }
                let mut b = configured(
                    &base,
                    "",
                    format!("Empowered Attacks deal 60% increased Damage\n{line}").trim(),
                );
                for best in [false, true] {
                    b.set_warcry_max_hit(best);
                    emit(&b);
                }
            }
        }
    }
    for id in ["InfernalCryPlayer", "SeismicCryPlayer"] {
        let mut b = attack("Forge Maul", "RollingSlamPlayer", true);
        support(&mut b, "FistOfWarSupportPlayer");
        add_decay_gem(&mut b, id, 20, None);
        support_or_skill(&mut b, "SupportRagingCryPlayer", Some(1));
        b.set_warcry_power(Some(30));
        for rage in [0, 20, 40] {
            b.set_rage(rage);
            let b = configured(&b, "", "Empowered Attacks deal 30% increased Damage");
            assert!(b.calculate().rage.is_some());
            emit(&b);
        }
    }
}
fn ancestral_cases() {
    for skill in ["LeapSlamPlayer", "RollingSlamPlayer", "BoneshatterPlayer"] {
        let strike = skill == "BoneshatterPlayer";
        let links = if strike {
            &[
                "SupportAncestralCallPlayer",
                "SupportAncestralCallPlayerTwo",
            ][..]
        } else {
            &[
                "",
                "FistOfWarSupportPlayer",
                "FistOfWarSupportPlayerTwo",
                "FistOfWarSupportPlayerThree",
            ][..]
        };
        for &link in links {
            let mut base = attack("Forge Maul", skill, true);
            if !link.is_empty() {
                support(&mut base, link);
            }
            base.include_in_full_dps(0, true);
            for alternating in [false, true] {
                if (strike && alternating) || (!alternating && link.is_empty()) {
                    continue;
                }
                let change = if alternating {
                    "Every second Slam Skill you use yourself is Ancestrally Boosted"
                } else {
                    ""
                };
                for extra in [
                    "",
                    "60% increased Attack Speed\nAncestrally Boosted Attacks deal 30% increased Damage",
                    "75% reduced Attack Speed",
                ] {
                    let mut b = configured(&base, "", format!("{change}\n{extra}").trim());
                    assert!(
                        b.calculate().ancestral.is_some(),
                        "{skill} {link} {:?}",
                        b.calculate().omitted
                    );
                    emit(&b);
                    b.set_warcry_max_hit(true);
                    emit(&b);
                }
            }
        }
    }
}
fn infernal_cases() {
    for mut b in [
        spell_sample(),
        attack("Heavy Bow", "LightningArrowPlayer", false),
        crossbow_sample(),
    ] {
        b.set_warcry_max_hit(true);
        emit(&b);
    }
    let sample = infernal_sample();
    assert_eq!(sample.calculate().infernal.unwrap().count, 2.45);
    emit(&sample);
    for (enemy, power, line, base, buffed) in [
        (
            "Pinnacle",
            None,
            "50% increased total Power counted by Warcries",
            20.,
            30.,
        ),
        ("None", None, "Warcries have a minimum of 15 Power", 0., 15.),
        ("None", None, "Warcries have minimum of 10 Power", 10., 10.),
        (
            "Pinnacle",
            None,
            "Warcries have infinite Power",
            999999.,
            999999.,
        ),
        ("Pinnacle", Some(9), "Warcries have infinite Power", 9., 9.),
        (
            "None",
            Some(7),
            "Warcries have a minimum of 15 Power",
            7.,
            7.,
        ),
    ] {
        let mut b = configured(&sample, "", line);
        b.set_warcry_power(power);
        b.set_enemy(enemy);
        for index in [0, 1] {
            b.select_skill(index);
            let stats = b.calculate();
            assert_eq!(
                (stats.warcry_power, stats.warcry_buff_power),
                (base, buffed),
                "{line}"
            );
            emit(&b);
        }
    }
    for (base, id) in [
        ("Razor Quarterstaff", "IceStrikePlayer"),
        ("Wrapped Quarterstaff", "MeleeQuarterstaffPlayer"),
        ("Glass Shank", "MeleeDaggerDaggerPlayer"),
    ] {
        let mut b = attack(base, id, false);
        b.set_level(85);
        add_decay_gem(&mut b, "InfernalCryPlayer", 20, None);
        b.select_skill(0);
        b.include_in_full_dps(0, true);
        for power in [None, Some(0), Some(9), Some(10), Some(20), Some(55)] {
            b.set_warcry_power(power);
            emit(&b);
        }
        b.set_warcry_max_hit(true);
        emit(&b);
        b.set_warcry_max_hit(false);
        let mut g = b.skills()[1].gems[0].clone();
        g.quality = 20;
        b.update_gem(1, 0, &g);
        emit(&configured(
            &b,
            "",
            "30% increased Warcry Speed\n20% increased Attack Speed\n30% increased Skill Effect Duration\n40% increased Cooldown Recovery Rate\nWarcries empower an additional Attack",
        ));
        g.enabled = false;
        b.update_gem(1, 0, &g);
        emit(&b);
    }
}
fn combat_buff_cases() {
    for base in [
        spell_sample(),
        attack("Razor Quarterstaff", "MeleeQuarterstaffPlayer", true),
        attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
        energy_sample("MetaCastOnDodgePlayer", &["SparkPlayer"], 2),
        minion_sample("SummonSkeletalWarriorsPlayer", 20, 0),
    ] {
        let base = configured(
            &base,
            "",
            "+500 to Evasion Rating\nRegenerate 20 Life per second\nRegenerate 13 Mana per second",
        );
        for (key, name) in [
            ("Onslaught", "Onslaught"),
            ("ArcaneSurge", "Arcane Surge"),
            ("UnholyMight", "Unholy Might"),
            ("Adrenaline", "Adrenaline"),
        ] {
            let mut b = base.clone();
            b.set_condition(key, true);
            emit(&b);
            emit(&configured(&b, "", &format!("You have {name}")));
            emit(&configured(
                &b,
                "",
                "35% increased effect of Buffs on you\n50% increased effect of Onslaught on you\n50% increased effect of Arcane Surge on you",
            ));
            let mut low = configured(&base, "", &format!("You have {name} while on Low Life"));
            low.set_condition("LowLife", true);
            emit(&low);
        }
        let mut b = base.clone();
        for stacks in [1, 6, 10, 14] {
            b.set_skill_counter("multiplierTailwind", stacks);
            emit(&b);
        }
        b.set_condition("Onslaught", true);
        b.set_condition("ArcaneSurge", true);
        emit(&configured(
            &b,
            "",
            "Arcane Surge grants more Life Regeneration Rate instead of Mana Regeneration Rate",
        ));
    }
    for id in [
        "SummonSkeletalWarriorsPlayer",
        "SummonSkeletalFrostMagesPlayer",
    ] {
        let mut b = minion_sample(id, 20, 0);
        for key in ["MinionOnslaught", "MinionUnholyMight"] {
            b.set_condition(key, true);
            emit(&b);
        }
    }
}
fn wall_cases() {
    for mut base in [
        spell_sample(),
        attack("Heavy Bow", "LightningArrowPlayer", true),
        attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
        attack("Razor Quarterstaff", "MeleeQuarterstaffPlayer", true),
    ] {
        base.include_in_full_dps(0, true);
        base.set_condition("FlameWallAddedDamage", true);
        emit(&base);
        for level in [1, 10, 20] {
            let mut b = base.clone();
            add_decay_gem(&mut b, "FlameWallPlayer", level, None);
            b.select_skill(0);
            for part in 1..=2 {
                b.set_skill_part(1, part);
                for infused in [false, true] {
                    b.set_condition("FlameWallInfused", infused);
                    emit(&b);
                }
            }
            b.set_condition("FlameWallAddedDamage", false);
            emit(&b);
        }
    }
}
fn weapon_buffs() {
    for (base, skill, id) in [
        (
            "Razor Quarterstaff",
            "MeleeQuarterstaffPlayer",
            "ChargedStaffPlayer",
        ),
        (
            "Razor Quarterstaff",
            "FallingThunderPlayer",
            "ChargedStaffPlayer",
        ),
        (
            "Razor Quarterstaff",
            "IceStrikePlayer",
            "ChargedStaffPlayer",
        ),
        ("Warmonger Bow", "IceShotPlayer", "ChargedStaffPlayer"),
        (
            "Warmonger Bow",
            "LightningArrowPlayer",
            "IceTippedArrowsPlayer",
        ),
        (
            "Warmonger Bow",
            "SpiralVolleyPlayer",
            "IceTippedArrowsPlayer",
        ),
        (
            "Gemini Crossbow",
            "GalvanicRoundsAmmoPlayer",
            "EmergencyReloadPlayer",
        ),
        (
            "Gemini Crossbow",
            "ArmourPiercingBoltsAmmoPlayer",
            "EmergencyReloadPlayer",
        ),
    ] {
        for level in [1, 20] {
            let mut b = attack(base, skill, true);
            b.include_in_full_dps(0, true);
            add_decay_gem(&mut b, id, level, None);
            b.select_skill(0);
            emit(&b);
            if id == "ChargedStaffPlayer" {
                for n in [1, 3] {
                    b.set_charges(0, true, Some(n));
                    emit(&b);
                }
                add_decay_gem(&mut b, "SupportHeightenedChargesPlayer", 1, Some(1));
                b.select_skill(0);
                emit(&b);
            }
            if id != "ChargedStaffPlayer" || base == "Razor Quarterstaff" {
                b.select_skill(1);
                emit(&b);
                let mut gem = b.skills()[1].gems[0].clone();
                gem.quality = 20;
                b.update_gem(1, 0, &gem);
                emit(&b);
            }
        }
    }
}
fn power_buffs() {
    for raw in [
        "Rarity: UNIQUE\nAdonia's Ego\nSiphoning Wand\nImplicits: 0\nGrants Skill: Pinnacle of Power",
        "Rarity: RARE\nSigil Test\nChiming Staff\nImplicits: 1\nGrants Skill: Level 19 Sigil of Power",
    ] {
        for level in [1, 40, 85, 94] {
            let mut b = Build::default();
            b.set_level(level);
            add_decay_gem(&mut b, "SparkPlayer", 1, None);
            let item = b.add_item(raw).unwrap();
            b.equip(&item, Some("Weapon 1"));
            b.set_charges(0, true, Some(3));
            b.set_skill_counter("sigilOfPowerStages", 3);
            b.include_in_full_dps(0, true);
            emit(&b);
            emit(&configured(&b, "", "+180 to Intelligence"));
        }
    }
    for id in [
        "PinnacleOfPowerPlayer",
        "SigilOfPowerPlayer",
        "ManaTempestPlayer",
    ] {
        for skill in [
            "FireballPlayer",
            "SparkPlayer",
            "LightningArrowPlayer",
            "SpiralVolleyPlayer",
        ] {
            let mut b = if matches!(skill, "FireballPlayer" | "SparkPlayer") {
                let mut b = Build::default();
                b.set_level(85);
                add_decay_gem(&mut b, skill, 20, None);
                b
            } else {
                attack("Warmonger Bow", skill, true)
            };
            b.include_in_full_dps(0, true);
            add_decay_gem(&mut b, id, 20, None);
            b.select_skill(0);
            emit(&b);
            match id {
                "PinnacleOfPowerPlayer" => {
                    for quality in [0, 13, 20] {
                        let mut gem = b.skills()[1].gems[0].clone();
                        gem.quality = quality;
                        b.update_gem(1, 0, &gem);
                        for count in [1, 3] {
                            b.set_charges(0, true, Some(count));
                            emit(&b);
                        }
                    }
                    add_decay_gem(&mut b, "SupportHeightenedChargesPlayer", 1, Some(1));
                    b.select_skill(0);
                    emit(&b);
                }
                "SigilOfPowerPlayer" => {
                    for n in [0, 2, 4, 7] {
                        b.set_skill_counter("sigilOfPowerStages", n);
                        emit(&b);
                    }
                }
                _ => {
                    emit(&configured(&b, "", "Skills Cost Life instead of Mana"));
                }
            }
            if skill == "FireballPlayer" {
                b.select_skill(1);
                emit(&b);
                if id == "ManaTempestPlayer" {
                    for line in [
                        "Skills Cost Life instead of Mana",
                        "100% increased Mana Cost of Skills",
                        "25% increased Cost Efficiency of Skills",
                    ] {
                        emit(&configured(&b, "", line));
                    }
                }
            }
        }
    }
}
fn barrage_cases() {
    for first in [false, true] {
        let mut b = attack("Warmonger Bow", "IceShotPlayer", true);
        add_linked_group(
            &mut b,
            "BarragePlayer",
            "SupportHeightenedChargesPlayer",
            first,
        );
        b.set_charges(1, true, Some(3));
        emit(&b);
    }
    for id in [
        "IceShotPlayer",
        "LightningArrowPlayer",
        "SpiralVolleyPlayer",
        "PoisonBurstArrowPlayer",
    ] {
        let mut b = attack("Warmonger Bow", id, true);
        b.include_in_full_dps(0, true);
        add_decay_gem(&mut b, "BarragePlayer", 20, None);
        b.select_skill(0);
        for quality in [0, 13, 20] {
            let mut gem = b.skills()[1].gems[0].clone();
            gem.quality = quality;
            b.update_gem(1, 0, &gem);
            for count in [0, 1, 3] {
                b.set_charges(1, count > 0, Some(count));
                emit(&b);
                emit(&configured(
                    &b,
                    "",
                    "Benefits from consuming Frenzy Charges for your Skills have 50% chance to be doubled",
                ));
            }
        }
        b.select_skill(1);
        emit(&b);
    }
}

fn linked_buff_cases() {
    for first in [false, true] {
        let mut b = stage_sample("BoneCagePlayer", 1, 0);
        add_linked_group(
            &mut b,
            "LightningArrowPlayer",
            "SupportIncisionPlayer",
            first,
        );
        b.set_skill_counter("multiplierIncisionStackCount", 3);
        emit(&b);
        let bow = b
            .add_item("Rarity: NORMAL\nHeavy Bow\nImplicits: 0")
            .unwrap();
        b.equip(&bow, Some("Weapon 1"));
        emit(&b);
    }
    for source in [0, 1] {
        let mut b = attack("Heavy Bow", "LightningArrowPlayer", true);
        add_decay_gem(&mut b, "SparkPlayer", 20, None);
        add_decay_gem(&mut b, "SupportBlazingCriticalPlayer", 1, Some(source));
        b.include_in_full_dps(0, true);
        b.include_in_full_dps(1, true);
        for selected in 0..=1 {
            b.select_skill(selected);
            for crit in [false, true] {
                b.set_condition("CritRecently", crit);
                emit(&b);
            }
            b.set_condition("CritRecently", false);
            for seconds in [3, 4] {
                b.set_skill_counter("SecondsSinceInevitableCrit", seconds);
                emit(&b);
            }
        }
    }
    let mut b = attack("Heavy Bow", "LightningArrowPlayer", true);
    let mut bleed = attack("Forge Maul", "BoneshatterPlayer", true);
    support(&mut bleed, "SupportBleedPlayerFour");
    bleed.set_skill_counter("multiplierIncisionStackCount", 4);
    bleed.set_condition("EnemyBleeding", true);
    emit(&bleed);
    support(&mut b, "SupportIncisionPlayer");
    add_decay_gem(&mut b, "BoneCagePlayer", 20, None);
    for (stacks, consumed) in [(0, 0), (3, 0), (3, 5), (10, 10), (12, 14)] {
        b.set_skill_counter("multiplierIncisionStackCount", stacks);
        b.set_skill_counter("incisionConsumedRecently", consumed);
        for selected in 0..=1 {
            b.select_skill(selected);
            emit(&b);
            if stacks == 3 {
                emit(&configured(&b, "", "20% increased Effect of Incision"));
            }
        }
    }
    for id in [
        "SupportIceBitePlayer",
        "SupportIceBitePlayerTwo",
        "SupportInnervatePlayer",
    ] {
        let mut b = attack("Heavy Bow", "LightningArrowPlayer", true);
        support(&mut b, id);
        add_decay_gem(&mut b, "SparkPlayer", 20, None);
        b.include_in_full_dps(0, true);
        b.include_in_full_dps(1, true);
        for i in 0..=1 {
            b.select_skill(i);
            for value in [false, true] {
                b.set_condition("FrozenEnemyRecently", value);
                b.set_condition("KilledShockedLast3Seconds", value);
                emit(&b);
                emit(&configured(
                    &b,
                    "",
                    "Gain 25% of Damage as Extra Cold Damage",
                ));
            }
        }
        let mut link = b.skills()[0].gems[1].clone();
        link.enabled = false;
        b.update_gem(0, 1, &link);
        emit(&b);
        link.enabled = true;
        b.update_gem(0, 1, &link);
        add_decay_gem(
            &mut b,
            if id == "SupportInnervatePlayer" {
                "SupportIceBitePlayerTwo"
            } else {
                "SupportInnervatePlayer"
            },
            1,
            Some(1),
        );
        for i in 0..=1 {
            b.select_skill(i);
            emit(&b);
        }
    }
}

fn flicker_sample() -> Build {
    let mut b = attack("Razor Quarterstaff", "FlickerStrikePlayer", true);
    b.set_charges(0, true, Some(2));
    b.include_in_full_dps(0, true);
    b
}
fn flicker_cases() {
    for mut b in [
        flicker_sample(),
        attack("Razor Quarterstaff", "FallingThunderPlayer", true),
    ] {
        b.set_skill_part(
            0,
            if b.skills()[0].gems[0].skill == "FlickerStrikePlayer" {
                1
            } else {
                2
            },
        );
        for key in ["", "SupportHeightenedChargesPlayer"] {
            let mut b = b.clone();
            if !key.is_empty() {
                support(&mut b, key);
            }
            for count in [0, 1, 2, 3] {
                b.set_charges(0, count > 0, Some(count));
                for line in [
                    "",
                    "+1 to Minimum Power Charges",
                    "Quarterstaff Skills that consume Power Charges count as consuming an additional Power Charge",
                    "Benefits from consuming Power Charges for your Skills have 50% chance to be doubled",
                    "22% increased Attack Speed\nLeech 3% of Physical Damage as Life",
                ] {
                    let test = configured(&b, "", line);
                    assert!(test.calculate().attack.is_some());
                    emit(&test);
                }
            }
        }
    }
}

fn consumed_charge_cases() {
    for (level, q) in [(1, 0), (12, 13), (20, 20)] {
        let mut b = stage_sample("SparkPlayer", 1, 0);
        add_decay_gem(&mut b, "CombatFrenzyPlayer", level, None);
        let mut gem = b.skills()[1].gems[0].clone();
        gem.quality = q;
        b.update_gem(1, 0, &gem);
        b.select_skill(0);
        emit(&b);
        b.plan = ascendancy("Gemling Legionnaire");
        b.plan.toggle(14429, 1).unwrap();
        emit(&b);
        let mut linked = b.clone();
        add_decay_gem(&mut linked, "SupportDiallasDesirePlayer", 1, Some(1));
        for index in [0, 1] {
            linked.select_skill(index);
            let saved = linked.xml();
            emit(&linked);
            assert_eq!(linked.xml(), saved);
        }
        emit(&configured(&b, "", "25% increased Buff Effect"));
        b.select_skill(1);
        emit(&b);
        b.select_skill(0);
        b.set_group_enabled(1, false);
        emit(&b);
    }
    let mut bow = attack("Heavy Bow", "LightningArrowPlayer", false);
    support(&mut bow, "SupportRapidAttacksPlayer");
    support(&mut bow, "SupportNimbleReloadPlayer");
    emit(&bow);
    for (level, q) in [(1, 0), (20, 13), (20, 20)] {
        let mut b = Build::default();
        b.set_level(85);
        add_decay_gem(&mut b, "PowerSiphonPlayer", level, None);
        let mut gem = b.skills()[0].gems[0].clone();
        gem.quality = q;
        b.update_gem(0, 0, &gem);
        emit(&b);
    }
    for id in [
        "SupportChargeProfusionPlayer",
        "SupportChargeProfusionPlayerTwo",
    ] {
        let mut siphon = Build::default();
        siphon.set_level(85);
        add_decay_gem(&mut siphon, "PowerSiphonPlayer", 20, None);
        for (mut b, expected) in [
            (attack("Forge Maul", "BoneshatterPlayer", false), 30.),
            (siphon, 106.),
            (attack("Heavy Bow", "LightningArrowPlayer", false), 0.),
        ] {
            support(&mut b, id);
            let s = b.calculate();
            assert_eq!(s.additional_charge_chance, expected, "{id}");
            if expected > 0. && id.ends_with("Two") {
                assert!(
                    s.omitted
                        .iter()
                        .any(|(_, why)| why.contains("Random charge"))
                );
            }
            emit(&b);
        }
    }
    for (base, id, index) in [
        ("Warmonger Bow", "SpiralVolleyPlayer", 1),
        ("Hardwood Spear", "LightningSpearPlayer", 1),
        ("Razor Quarterstaff", "FallingThunderPlayer", 0),
        ("Heavy Bow", "LightningArrowPlayer", 1),
    ] {
        let mut base = attack(base, id, true);
        base.include_in_full_dps(0, true);
        if id == "LightningSpearPlayer" {
            let mut gem = base.skills()[0].gems[0].clone();
            for (quality, count) in [(0, 1.), (1, 0.), (9, 0.), (10, 1.)] {
                gem.quality = quality;
                base.update_gem(0, 0, &gem);
                assert_eq!(base.calculate().projectiles.unwrap().count, count);
                emit(&base);
            }
        }
        if id == "LightningArrowPlayer" {
            support(&mut base, "SupportFerocityPlayer");
        }
        for part in 1..=game().skill_parts(id).count().max(1) {
            base.set_skill_part(0, part);
            let mut base = base.clone();
            for quality in [0, 20] {
                let mut gem = base.skills()[0].gems[0].clone();
                gem.quality = quality;
                base.update_gem(0, 0, &gem);
                if base.calculate().attack.is_none() {
                    assert!(quality > 0);
                    continue;
                }
                for count in [0, 1, 3] {
                    base.set_charges(index, count > 0, Some(count));
                    let charge = pob_core::CHARGE_NAMES[index];
                    let effect = format!(
                        "Benefits from consuming {charge} Charges for your Skills have 50% chance to be doubled"
                    );
                    emit(&base);
                    emit(&configured(&base, "", &effect));
                    emit(&configured(
                        &base,
                        "",
                        &format!("+1 to Minimum {charge} Charges"),
                    ));
                    for key in [
                        "SupportHeightenedChargesPlayer",
                        "SupportChargeInhibitionPlayer",
                    ] {
                        let gem = game().gems.iter().find(|g| g.skill == key).unwrap();
                        if !game().supports_hit(gem, Some(id)) {
                            continue;
                        }
                        let mut linked = base.clone();
                        support(&mut linked, key);
                        emit(&linked);
                        emit(&configured(&linked, "", &effect));
                    }
                }
            }
        }
    }
}
fn weapon_link_cases() {
    for (weapon, id) in [
        ("Gemini Crossbow", "GalvanicRoundsAmmoPlayer"),
        ("Razor Quarterstaff", "MeleeQuarterstaffPlayer"),
        ("Heavy Bow", "LightningArrowPlayer"),
        ("", "SparkPlayer"),
        ("", "FrostboltPlayer"),
    ] {
        let attack_skill = !weapon.is_empty();
        let mut base = if attack_skill {
            attack(weapon, id, true)
        } else {
            let mut b = Build::default();
            b.set_level(85);
            add_decay_gem(&mut b, id, 20, None);
            b
        };
        base.include_in_full_dps(0, true);
        let mut links = vec![
            "Embitter",
            "Gambleshot",
            "OisinsOath",
            "Ferocity",
            "Execrate",
        ];
        if attack_skill {
            links.extend(["RigwaldsFerocity", "Stoicism", "StoicismPlayerTwo"]);
        } else {
            links.push("VilentasPropulsion");
        }
        for link in links {
            let mut b = base.clone();
            let support = if link.ends_with("Two") {
                format!("Support{link}")
            } else {
                format!("Support{link}Player")
            };
            let gem = game().gems.iter().find(|g| g.skill == support).unwrap();
            if !game().supports_hit(gem, Some(id)) {
                continue;
            }
            add_decay_gem(&mut b, &support, 1, Some(0));
            assert!(
                b.calculate().attack.is_some() || b.calculate().spell.is_some(),
                "{id} {link}"
            );
            emit(&b);
            match link {
                "Stoicism" | "StoicismPlayerTwo" => {
                    for seconds in [1, 4, 8, 35] {
                        b.set_skill_counter("stoicismSeconds", seconds);
                        emit(&b);
                    }
                    for key in [
                        "DodgeRolledRecently",
                        "UsedTravelSkillRecently",
                        "CastDashRecently",
                        "UsedMovementSkillRecently",
                    ] {
                        b.set_condition(key, true);
                        emit(&b);
                        b.set_condition(key, false);
                    }
                }
                "RigwaldsFerocity" => {
                    let raw = b.items()[0].raw.clone();
                    let item = b.add_item(&raw).unwrap();
                    b.equip(&item, Some("Weapon 1 Swap"));
                    let xml = b.xml().replacen(r#"set1="true""#, r#"set1="false""#, 1);
                    let swapped = Build::import(&xml).unwrap();
                    assert!(swapped.calculate().attack.is_some());
                    emit(&swapped);
                }
                "Ferocity" => {
                    b.set_charges(1, true, Some(1));
                    emit(&b);
                    emit(&configured(&b, "", "+1 to Minimum Frenzy Charges"));
                }
                "VilentasPropulsion" => {
                    for line in [
                        "32% increased Cast Speed",
                        "20% reduced Cast Speed\n30% increased Projectile Speed",
                    ] {
                        emit(&configured(&b, "", line));
                    }
                }
                "Execrate" => emit(&configured(
                    &b,
                    "",
                    "30% chance to Poison on Hit\n25% chance to inflict Bleeding\nGain 30% of Damage as Extra Fire Damage\nGain 30% of Damage as Extra Lightning Damage",
                )),
                _ => emit(&configured(
                    &b,
                    "",
                    "Leech 5% of Physical Damage as Mana\nGain 30% of Damage as Extra Fire Damage\nGain 40% of Damage as Extra Chaos Damage",
                )),
            }
        }
    }
}

fn block_link_cases() {
    for shield in [false, true] {
        let mut b = decay_build("FireballPlayer", 20);
        if shield {
            let item = b
                .add_item("Rarity: NORMAL\nSplintered Tower Shield")
                .unwrap();
            b.equip(&item, Some("Weapon 2"));
        }
        add_decay_gem(&mut b, "MagmaBarrierPlayer", 20, None);
        b.select_skill(0);
        let mut b = configured(&b, "", "+20% to Block chance");
        emit(&b);
        let mut gem = b.skills()[1].gems[0].clone();
        gem.quality = 20;
        b.update_gem(1, 0, &gem);
        emit(&b);
        b.plan = ascendancy("Gemling Legionnaire");
        b.plan.toggle(14429, 1).unwrap();
        emit(&b);
        emit(&configured(&b, "", "25% increased Buff Effect"));
        b.set_group_enabled(1, false);
        emit(&b);
    }
    let mut ferocity = shield_sample();
    add_decay_gem(&mut ferocity, "ShieldChargePlayer", 20, None);
    support_or_skill(&mut ferocity, "SupportStyrnsFerocity", Some(0));
    add_decay_gem(&mut ferocity, "ShieldWallPlayer", 20, None);
    for i in 0..2 {
        ferocity.select_skill(i);
        emit(&ferocity);
    }
    let mut riposte = attack("Forge Maul", "LeapSlamPlayer", false);
    support(&mut riposte, "SupportFrenziedRipostePlayer");
    for parry in [false, true] {
        riposte.set_condition("ParryActive", parry);
        emit(&riposte);
    }
    let mut b = shield_sample();
    add_decay_gem(&mut b, "ResonatingShieldPlayer", 20, None);
    support_or_skill(&mut b, "SupportStyrnsMountain", Some(0));
    add_decay_gem(&mut b, "ShieldWallPlayer", 20, None);
    add_decay_gem(&mut b, "SparkPlayer", 20, None);
    for i in 0..3 {
        b.include_in_full_dps(i, true);
    }
    for i in 0..3 {
        b.select_skill(i);
        for after in ["", "BlockedRecently", "ParriedRecently"] {
            let mut sample = b.clone();
            if !after.is_empty() {
                sample.set_condition(after, true);
            }
            emit(&sample)
        }
    }
}
fn armour_break_cases() {
    let mut anvil = stage_sample("BonestormPlayer", 7, 0);
    anvil.plan = ascendancy("Warbringer");
    anvil.plan.toggle(58704, 1).unwrap();
    emit(&anvil);
    let base = stage_sample("BonestormPlayer", 7, 0);
    for line in [
        "Break 40% of Armour on Heavy Stunning an Enemy",
        "Break Armour on Critical Hit with Spells equal to 10% of Physical Damage dealt",
    ] {
        emit(&configured(&base, "", line));
        emit(&configured(
            &base,
            "",
            &format!("{line}\nNever deal Critical Hits"),
        ));
    }
    for (weapon, source) in [
        ("Forge Maul", "ArmourBreakerPlayer"),
        ("Gemini Crossbow", "ArmourPiercingBoltsAmmoPlayer"),
        ("Heavy Bow", "PoisonBurstArrowPlayer"),
        ("Wrapped Quarterstaff", "GaleStrikePlayer"),
        ("Heavy Bow", "ArmourBreakerPlayer"),
    ] {
        let mut b = attack(weapon, source, true);
        let mut gem = b.skills()[0].gems[0].clone();
        gem.quality = 20;
        b.update_gem(0, 0, &gem);
        add_decay_gem(&mut b, "FireballPlayer", 20, None);
        b.select_skill(1);
        emit(&b);
        if matches!(source, "PoisonBurstArrowPlayer" | "GaleStrikePlayer") {
            b.plan = ascendancy("Gemling Legionnaire");
            b.plan.toggle(14429, 1).unwrap();
            emit(&b);
        }
        gem.enabled = false;
        b.update_gem(0, 0, &gem);
        emit(&b);
    }
    for mut b in [
        stage_sample("CrushingEarthPlayer", 1, 0),
        attack("Shortsword", "SmashToSmithereensPlayer", true),
    ] {
        emit(&b);
        add_decay_gem(&mut b, "FireballPlayer", 20, None);
        b.select_skill(1);
        emit(&b);
    }
    block_link_cases();
    for mut b in [
        attack("Forge Maul", "BoneshatterPlayer", true),
        stage_sample("BonestormPlayer", 7, 0),
    ] {
        support(&mut b, "SupportUulNetolsEmbracePlayer");
        b.include_in_full_dps(0, true);
        emit(&b);
        add_decay_gem(&mut b, "FireballPlayer", 18, None);
        b.select_skill(1);
        emit(&b);
        let mut link = b.skills()[0].gems[1].clone();
        link.enabled = false;
        b.update_gem(0, 1, &link);
        emit(&b);
    }
    let mut shield = Build::default();
    shield.set_level(85);
    let item=shield.add_item("Rarity: RARE\nParity Shield\nSplintered Tower Shield\nQuality: 20\nImplicits: 0\n+41 to Armour").unwrap();
    shield.equip(&item, Some("Weapon 2"));
    add_decay_gem(&mut shield, "ResonatingShieldPlayer", 20, None);
    for mut b in [
        attack("Gemini Crossbow", "ArmourPiercingBoltsAmmoPlayer", true),
        attack("Forge Maul", "ArmourBreakerPlayer", true),
        shield,
        stage_sample("BonestormPlayer", 7, 0),
    ] {
        b.set_level(85);
        b.include_in_full_dps(0, true);
        let b = configured(
            &b,
            r#"<Input name="enemyArmour" number="1000"/>"#,
            "Leech 3% of Physical Damage as Life",
        );
        for line in [
            "Break 30% increased Armour",
            "You can Break Enemy Armour to below 0",
            "Critical Hits ignore Monster Armour",
            "30% chance to ignore Enemy Armour",
            "Hits have 35% chance to Ignore Enemy Physical Damage Reduction",
        ] {
            let mut test = configured(&b, "", line);
            emit(&test);
            test.set_condition("EnemyArmourBroken", true);
            for amount in [0, 400, 1500, 2300] {
                test.set_armour_break(amount);
                emit(&test);
            }
        }
        for mode in ["MAX", "MIN"] {
            emit(&configured(
                &b,
                &format!(
                    r#"<Input name="ChanceToIgnoreEnemyPhysicalDamageReductionMode" string="{mode}"/>"#
                ),
                "Hits have 35% chance to Ignore Enemy Physical Damage Reduction",
            ));
        }
        for support in [
            "SupportArmourDemolisherPlayer",
            "SupportArmourDemolisherPlayerTwo",
        ] {
            let mut test = b.clone();
            add_decay_gem(&mut test, support, 1, Some(0));
            emit(&test);
        }
    }
}
fn broken_cases() {
    for id in ["IceNovaPlayer", "SparkPlayer", "FireballPlayer"] {
        let mut b = stage_sample(id, 20, 0);
        b.include_in_full_dps(0, true);
        add_decay_gem(&mut b, "FrostboltPlayer", 20, None);
        support_or_skill(&mut b, "SupportBreachlordsRift", Some(1));
        if id == "FireballPlayer" {
            b.select_skill(0);
            for key in ["EnemyFrozen", "EnemyElectrocuted"] {
                let mut afflicted = b.clone();
                afflicted.set_condition(key, true);
                emit(&afflicted);
            }
        }
        for index in [0, 1] {
            b.select_skill(index);
            for broken in [false, true] {
                b.set_condition("EnemyArmourBroken", broken);
                emit(&b);
            }
        }
    }
    let mut ice = Build::default();
    add_decay_gem(&mut ice, "IceNovaPlayer", 20, None);
    for mut b in [attack("Forge Maul", "LeapSlamPlayer", false), ice] {
        b.set_level(85);
        b.include_in_full_dps(0, true);
        for key in [
            "30% increased effect of Fully Broken Armour",
            "Fully Broken Armour you inflict increases all Damage Taken from Hits instead",
            "Fully Broken Armour you inflict also increases Cold and Lightning Damage Taken from Hits",
            "Fully Broken Armour you inflict also increases Fire Damage Taken from Hits",
        ] {
            let mut b = configured(
                &b,
                "",
                &format!(
                    "{key}\nAdds 10 to 15 Fire Damage to Attacks\nAdds 50 to 100 Cold Damage to Attacks\nAdds 150 to 180 Chaos Damage to Attacks\n100% chance to inflict Bleeding"
                ),
            );
            for shock in [0, 27] {
                for broken in [true, false] {
                    b.set_enemy_shock(shock);
                    b.set_condition("EnemyArmourBroken", broken);
                    emit(&b);
                }
            }
        }
    }
}
fn target_cases() {
    let mut ice = Build::default();
    add_decay_gem(&mut ice, "IceNovaPlayer", 20, None);
    let mut fire = Build::default();
    add_decay_gem(&mut fire, "FireballPlayer", 20, None);
    for kind in ["None", "Pinnacle"] {
        for mut b in [attack("Forge Maul", "LeapSlamPlayer", false), ice.clone()] {
            b.set_level(85);
            b.set_enemy(kind);
            let b = configured(
                &b,
                "",
                "Gain 25% of Cold Damage as Extra Fire Damage against Frozen targets\n25% increased Critical Damage Bonus against Enemies that are on Low Life\n20% increased Damage against Immobilised Enemies\n30% increased Damage against Enemies with Fully Broken Armour\n100% increased Melee Damage against Ignited Enemies\n20% increased Attack Damage against Bleeding Enemies\n15% more Damage against Rare and Unique enemies\n13% increased Damage for each type of Elemental Ailment on Enemy\nLeech 2% of Physical Damage as Life",
            );
            for name in [
                "",
                "EnemyPinned",
                "EnemyFrozen",
                "EnemyBleeding",
                "EnemyRareOrUnique",
                "EnemyHeavyStunned",
                "EnemyImmobilised",
                "EnemyElectrocuted",
                "EnemyLowLife",
                "EnemyIgnited",
                "EnemyArmourBroken",
                "EnemyShocked",
                "EnemyChilled",
                "all",
            ] {
                let mut b = b.clone();
                if name == "EnemyChilled" || name == "all" {
                    b.set_enemy_chill(32);
                }
                if name == "EnemyShocked" || name == "all" {
                    b.set_enemy_shock(24);
                }
                if name == "all" {
                    for key in ["EnemyFrozen", "EnemyIgnited", "EnemyElectrocuted"] {
                        b.set_condition(key, true);
                    }
                } else if !name.is_empty() {
                    b.set_condition(name, true);
                }
                emit(&b);
            }
        }
    }
    for res in [-50, 50] {
        for chance in [0, 40, 100] {
            let mut b = configured(
                &fire,
                &format!(
                    r#"<Input name="enemyIsBoss" string="None"/><Input name="enemyFireResist" number="{res}"/>"#
                ),
                &format!(
                    "Hits have {chance}% chance to treat Enemy Monster Elemental Resistance values as inverted\nHits ignore non-negative Elemental Resistances of Frozen Enemies"
                ),
            );
            for active in [false, true] {
                b.set_condition("EnemyFrozen", active);
                emit(&b);
            }
        }
    }
}
fn concoction_cases() {
    for id in [
        "AcidicConcoctionPlayer",
        "BleedingConcoctionPlayer",
        "ExplosiveConcoctionPlayer",
        "FulminatingConcoctionPlayer",
        "ShatteringConcoctionPlayer",
    ] {
        for (level, quality) in [(1, 0), (10, 0), (20, 20), (40, 20)] {
            let mut b = Build::default();
            b.set_level(85);
            add_decay_gem(&mut b, id, level, None);
            let mut g = b.skills()[0].gems[0].clone();
            g.quality = quality;
            b.update_gem(0, 0, &g);
            b.include_in_full_dps(0, true);
            for part in std::iter::once(1)
                .chain(game().attack_parts(id).map(|(i, _)| i).filter(|&i| i != 1))
            {
                b.set_skill_part(0, part);
                assert!(b.calculate().attack.is_some(), "{id} {part} {quality}");
                emit(&b);
                emit(&configured(
                    &b,
                    "",
                    "Adds 11 to 17 Physical Damage to Attacks\n25% increased Projectile Damage\n12% increased Attack Speed\nLeech 2% of Physical Damage as Life\n50% chance to Poison on Hit",
                ));
            }
        }
    }
}
fn timing_cases() {
    for b in [
        attack("Makeshift Crossbow", "ExplosiveGrenadePlayer", true),
        stage_sample("FrostBombPlayer", 1, 0),
        stage_sample("SeismicCryPlayer", 1, 0),
    ] {
        let mut b = configured(
            &b,
            "",
            "Skills have 50% chance to not consume a cooldown when used\n37% increased Cooldown Recovery Rate",
        );
        let base = b.calculate();
        emit(&b);
        b.set_average_cooldown(true);
        let averaged = b.calculate();
        assert_eq!(
            averaged.effective_cooldown,
            Some(base.effective_cooldown.unwrap() * 0.5)
        );
        assert_eq!(base.action_time(), averaged.action_time());
        emit(&b);
    }
    for mut b in [
        stage_sample("SparkPlayer", 20, 0),
        attack("Heavy Bow", "LightningArrowPlayer", true),
    ] {
        support(&mut b, "SupportBreachlordsAmalgam");
        emit(&b);
        emit(&configured(&b, "", "37% increased Cooldown Recovery Rate"));
    }
    for (id, weapon) in [
        ("SnipePlayer", "Heavy Bow"),
        ("GatheringStormPlayer", "Razor Quarterstaff"),
        ("PerfectStrikePlayer", "Forge Maul"),
        ("PerfectDrawPlayer", "Shortsword"),
        ("PerfectSquallPlayer", "Heavy Bow"),
    ] {
        for link in [
            "SupportWindowOfOpportunityPlayer",
            "SupportWindowOfOpportunityPlayerTwo",
        ] {
            let mut b = attack(weapon, id, true);
            support(&mut b, link);
            for (part, _) in game().attack_parts(id) {
                b.set_skill_part(0, part);
                assert!(b.calculate().attack.is_some(), "{id} {part}");
                emit(&b);
            }
        }
    }
}
fn hit_link_cases() {
    for b in [
        attack("Makeshift Crossbow", "ExplosiveGrenadePlayer", true),
        stage_sample("FrostBombPlayer", 1, 0),
    ] {
        emit(&configured(&b, "", "Skills have +1 to Limit"));
    }

    for (base, id, links) in [
        (
            "Forge Maul",
            "LeapSlamPlayer",
            &[
                "SupportDeepCutsPlayer",
                "SupportDeepCutsPlayerTwo",
                "SupportHitAndRunPlayer",
                "SupportImmolatePlayer",
            ][..],
        ),
        (
            "",
            "FrostWallPlayer",
            &["SupportWallFortressPlayer", "SupportWallFortressPlayerTwo"][..],
        ),
        (
            "",
            "FrostBombPlayer",
            &[
                "SupportIncreaseLimitPlayer",
                "SupportIncreaseLimitPlayerTwo",
            ][..],
        ),
        (
            "",
            "CometPlayer",
            &[
                "SupportBitingFrostPlayer",
                "SupportBitingFrostPlayerTwo",
                "SupportSpellEchoPlayer",
                "SupportZarokhsRefrainPlayer",
                "SupportSpellCascadePlayer",
            ][..],
        ),
        (
            "Makeshift Crossbow",
            "ExplosiveGrenadePlayer",
            &[
                "SupportSecondWindPlayer",
                "SupportSecondWindPlayerTwo",
                "SupportSecondWindPlayerThree",
            ][..],
        ),
        (
            "Clay Trap",
            "FireTrapThrowPlayer",
            &["SupportCalculatedTrapsPlayer"][..],
        ),
    ] {
        for link in links {
            let mut b = if base.is_empty() {
                let mut b = Build::default();
                add_decay_gem(&mut b, id, 20, None);
                b
            } else {
                attack(base, id, false)
            };
            b.set_level(85);
            support(&mut b, link);
            b.include_in_full_dps(0, true);
            let mut b = configured(
                &b,
                "",
                "100% chance to inflict Bleeding\nLeech 2% of Physical Damage as Life\nAdds 75 to 100 Fire Damage to Attacks",
            );
            for part in
                std::iter::once(1).chain(game().skill_parts(id).map(|(i, _)| i).filter(|&i| i != 1))
            {
                b.set_skill_part(0, part);
                for active in [false, true] {
                    b.set_condition("EnemyBurning", active);
                    b.set_condition("EnemyFrozen", active);
                    let stats = b.calculate();
                    assert!(
                        stats.attack.is_some() || stats.spell.is_some(),
                        "{id} {link} {part}"
                    );
                    emit(&b);
                }
            }
        }
    }
}
fn blackflame_cases() {
    let spell = |id| {
        let mut b = Build::default();
        add_decay_gem(&mut b, id, 20, None);
        b
    };
    for mut b in [
        spell("FireballPlayer"),
        spell("FireboltPlayer"),
        spell("SparkPlayer"),
        attack("Forge Maul", "MoltenBlastPlayer", false),
    ] {
        b.set_level(85);
        b.include_in_full_dps(0, true);
        for enemy in ["None", "Pinnacle"] {
            b.set_enemy(enemy);
            for key in [
                "Blackflame Covenant",
                "Fire Spells Convert 50% of Fire Damage to Chaos Damage",
                "Chaos Damage from Fire Spells Contributes to Flammability and Ignite Magnitudes",
                "Ignite inflicted with Fire Spells deals Chaos Damage instead of Fire Damage",
                "Blackflame Covenant\n50% increased Chaos Damage\n20% increased Fire Damage\n30% chance to Poison on Hit",
            ] {
                emit(&configured(
                    &b,
                    "",
                    &format!(
                        "Adds 50 to 100 Fire Damage to Spells\nAdds 20 to 70 Chaos Damage to Spells\n{key}"
                    ),
                ));
            }
        }
        let mut b = configured(
            &b,
            "",
            "Pain Attunement\n50% increased Critical Damage Bonus",
        );
        for (full, low) in [(false, false), (true, false), (false, true)] {
            b.set_condition("FullLife", full);
            b.set_condition("LowLife", low);
            emit(&b);
        }
    }
}
fn bleeding_cases() {
    for level in [1, 10, 20, 40] {
        for quality in [0, 20] {
            let mut b = minion_sample("UnearthPlayer", level, quality);
            b.include_in_full_dps(0, true);
            b.set_group_count(0, 3);
            let stats = b.calculate();
            assert!(
                stats.minion.is_some() && stats.spell.is_some(),
                "level {level} quality {quality} minion {} {:?}",
                stats.minion.is_some(),
                stats.omitted
            );
            emit(&b);
            emit(&configured(
                &b,
                "",
                "Minions deal 50% increased Damage\n25% increased Spell Damage",
            ));
        }
    }
    let mut spell = Build::default();
    support_or_skill(&mut spell, "UnearthPlayer", None);
    for mut b in [attack("Forge Maul", "LeapSlamPlayer", false), spell] {
        b.set_level(85);
        b.include_in_full_dps(0, true);
        for extra in [
            "",
            "Crimson Assault",
            "Base Bleeding Duration is 1 second\n40% increased Bleeding Duration",
            "Your Bleeding does not deal extra damage while the enemy is moving and cannot be aggravated",
            "Bleeding you inflict is Aggravated\n25% more Magnitude of Bleeding you inflict",
        ] {
            let mut b = configured(
                &b,
                "",
                format!("100% chance to inflict Bleeding\n{extra}").trim(),
            );
            for (moving, aggravated) in [(false, false), (true, false), (false, true), (true, true)]
            {
                b.set_condition("EnemyMoving", moving);
                b.set_condition("BleedAggravated", aggravated);
                let values = stats(&b);
                assert!(values.contains("BleedDPS="), "{:?}", b.calculate().omitted);
                emit(&b);
            }
        }
    }
}
fn revival_cases() {
    for id in [
        "SummonSkeletalWarriorsPlayer",
        "RhoaMountPlayer",
        "DemonMagusPlayer",
    ] {
        for (level, quality) in [(1, 0), (20, 0), (20, 20)] {
            let mut b = minion_sample(id, 20, 0);
            add_decay_gem(&mut b, "SacrificePlayer", level, None);
            let mut gem = b.skills()[1].gems[0].clone();
            gem.quality = quality;
            b.update_gem(1, 0, &gem);
            b.select_skill(0);
            emit(&b);
            if quality > 0 {
                emit(&configured(&b, "", "Minions Revive 20% faster"));
                b.plan = ascendancy("Gemling Legionnaire");
                b.plan.toggle(14429, 1).unwrap();
                emit(&b);
                emit(&configured(&b, "", "25% increased Buff Effect"));
                b.set_group_enabled(1, false);
                emit(&b);
            }
        }
    }
    // These skills have resummon timers but no creature list in the pinned data.
    for id in [
        "DemonMagusPlayer",
        "ChayulaClonePlayer",
        "SummonMistRavenPlayer",
        "SoulCrystalPlayer",
        "SpiritVesselPlayer",
        "SquireCompanionPlayer",
        "WerewolfPackPlayer",
        "LightlessStalkerPlayer",
    ] {
        for (level, quality) in [(1, 0), (20, 20)] {
            let b = minion_sample(id, level, quality);
            for bonus in ["", "Minions Revive 20% faster\n25% increased Cast Speed"] {
                let b = configured(&b, "", bonus);
                let stats = b.calculate();
                assert!(
                    stats.utility.is_some()
                        && stats.minion_revival_time.is_some()
                        && stats.minion.is_none(),
                    "{id}"
                );
                emit(&b);
            }
        }
    }

    for id in ["UnearthPlayer", "SummonSkeletalWarriorsPlayer"] {
        let b = minion_sample(id, 20, 0);
        let boosted = configured(
            &b,
            "",
            "Temporary Minion Skills have +2 to Limit of Minions summoned",
        );
        let normal = b.calculate();
        let fast = configured(&b, "", "4% increased Skill Speed");
        let stats = fast.calculate();
        assert_eq!(
            normal.minion.as_ref().unwrap().speed,
            stats.minion.as_ref().unwrap().speed
        );
        if id == "UnearthPlayer" {
            assert!(stats.spell.unwrap().speed > normal.spell.as_ref().unwrap().speed);
        }
        assert!(
            !stats
                .omitted
                .iter()
                .any(|(_, line)| line == "4% increased Skill Speed"),
            "{id}"
        );
        emit(&fast);
        let added = boosted.calculate();
        assert_eq!(normal.minions_in_presence, added.minions_in_presence);
        assert_eq!(
            added.active_minion_limit.unwrap() - normal.active_minion_limit.unwrap(),
            if id == "UnearthPlayer" { 2. } else { 0. }
        );
        emit(&boosted);
    }
    for id in [
        "RhoaMountPlayer",
        "SummonSkeletalBrutesPlayer",
        "SummonSkeletalWarriorsPlayer",
    ] {
        let base = minion_sample(id, 20, 0);
        for line in [
            "",
            "Minions Revive 15% faster",
            "Minions Revive 20% faster",
            "Minions Revive 15% faster\nMinions Revive 20% faster",
        ] {
            let b = configured(&base, "", line);
            assert!(b.calculate().minion_revival_time.is_some(), "{id}");
            emit(&b);
        }
    }
}

fn squire_cases() {
    for id in [
        "CommandSquireLeapSlamPlayer",
        "CommandSquireShieldWallPlayer",
        "CommandSquireWarcryPlayer",
    ] {
        assert!(game().has_command_fallback(id));
        for weapon in [false, true] {
            let mut b = if weapon {
                attack("Heavy Bow", id, true)
            } else {
                minion_sample(id, 1, 0)
            };
            if weapon {
                add_decay_gem(&mut b, "SquireCompanionPlayer", 20, None);
                b.select_skill(0);
            }
            b.include_in_full_dps(0, true);
            let stats = b.calculate();
            assert_eq!(stats.full_dps.unwrap().total, 0.);
            assert!(
                stats
                    .omitted
                    .iter()
                    .any(|(name, _)| name == "Minion command")
            );
            emit(&b);
        }
    }
}
fn manifest_cases() {
    let id = "ManifestWeaponPlayer";
    for base in [
        "Wooden Club",
        "Forge Maul",
        "Glass Shank",
        "Rabid Talisman",
        "Shortsword",
        "Montante",
        "Razor Quarterstaff",
        "Hardwood Spear",
    ] {
        for (level, quality, rolled) in [(1, 0, false), (20, 0, true), (20, 20, true)] {
            let mut b = attack(base, id, rolled);
            b.set_level(85);
            let mut g = b.skills()[0].gems[0].clone();
            g.level = level;
            g.quality = quality;
            b.update_gem(0, 0, &g);
            b.include_in_full_dps(0, true);
            for (action, part, _) in b.minion_choices(0).collect::<Vec<_>>() {
                assert!(b.set_minion_action(0, action, part));
                let stats = b.calculate();
                assert!(stats.minion.is_some(), "{base} {action}");
                if rolled {
                    assert!(
                        stats
                            .applied
                            .iter()
                            .any(|(source, line)| source == "Weapon 1"
                                && line == "Adds 7 to 19 Physical Damage")
                    );
                    for name in [
                        "36% increased Attack Damage",
                        "17% increased Physical Damage",
                        "Adds 6 to 17 Fire Damage to Attacks",
                        "22% increased Attack Speed",
                    ] {
                        assert!(
                            stats.inactive.iter().any(|(_, line)| line == name),
                            "{base} {action}: {name}"
                        );
                    }
                }
                emit(&b);
            }
        }
    }
    let mut rage = Build::default();
    rage.set_level(85);
    add_decay_gem(&mut rage, id, 20, None);
    rage.set_summon_count(0, 3);
    assert!(rage.calculate().minion.is_none());
    let weapon = rage
        .add_item("Rarity: RARE\nForged\nRabid Talisman\nImplicits: 1\n+10 to Maximum Rage")
        .unwrap();
    rage.equip(&weapon, Some("Weapon 1"));
    support(&mut rage, "SupportRagePlayerThree");
    for n in [30, 40, 50] {
        rage.set_minion_rage(n);
        assert!(rage.calculate().minion.unwrap().rage.is_some());
        emit(&rage);
    }
}
fn minion_rage_cases() {
    for (id, quality, link) in [
        ("SummonSkeletalReaversPlayer", 0, ""),
        ("SummonSkeletalReaversPlayer", 20, ""),
        ("SummonSkeletalBrutesPlayer", 0, "SupportRagePlayer"),
        ("SummonSkeletalBrutesPlayer", 0, "SupportRagePlayerTwo"),
        ("SummonSkeletalBrutesPlayer", 20, "SupportRagePlayerThree"),
        ("SummonSkeletalReaversPlayer", 20, "SupportRagePlayerThree"),
    ] {
        let mut b = minion_sample(id, 20, quality);
        if !link.is_empty() {
            support(&mut b, link);
        }
        b.set_rage(13);
        for n in [0, 20, 29, 30, 40] {
            b.set_minion_rage(n);
            let stats = b.calculate();
            assert!(
                stats.minion.as_ref().is_some_and(|m| m.rage.is_some()),
                "{id} {link} {:?}",
                stats.omitted
            );
            emit(&b);
        }
    }
}
fn eternal_rage_cases() {
    let mut b = attack("Forge Maul", "LeapSlamPlayer", false);
    b.set_level(85);
    add_decay_gem(&mut b, "EternalRagePlayer", 1, None);
    b.select_skill(0);
    for (level, quality) in [(1, 0), (1, 15), (10, 20), (20, 0), (40, 20)] {
        let mut gem = b.skills()[1].gems[0].clone();
        gem.level = level;
        gem.quality = quality;
        b.update_gem(1, 0, &gem);
        for count in [0, 13, 30] {
            b.set_rage(count);
            assert!(b.calculate().rage.is_some());
            emit(&b);
            emit(&configured(
                &b,
                "",
                "Regenerate 6% of your maximum Rage per second\nRegenerate 5 Rage per second\n50% increased Mana Regeneration Rate\nIncreases and Reductions to Mana Regeneration Rate also apply to Rage Regeneration Rate",
            ));
        }
    }
}
fn rage_cases() {
    let mut berserk = attack("Forge Maul", "LeapSlamPlayer", false);
    berserk.set_level(85);
    add_decay_gem(&mut berserk, "BerserkPlayer", 20, None);
    let mut gem = berserk.skills()[1].gems[0].clone();
    gem.quality = 20;
    berserk.update_gem(1, 0, &gem);
    berserk.set_rage(10);
    emit(&berserk);
    let mut berserk = configured(
        &berserk,
        "",
        "Gain 1 Rage on Melee Hit\nRegenerate 50 Life per second",
    );
    for n in [0, 1, 13, 45] {
        berserk.set_rage(n);
        emit(&berserk);
    }
    emit(&configured(&berserk, "", "No Rage Effect"));
    emit(&configured(&berserk, "", "25% increased Buff Effect"));
    berserk.plan = ascendancy("Gemling Legionnaire");
    berserk.plan.toggle(14429, 1).unwrap();
    emit(&berserk);
    berserk.set_group_weapon_sets(1, [false, true, false]);
    emit(&berserk);
    berserk.set_group_enabled(1, false);
    emit(&berserk);

    let ratings = "+311 to Armour\n+234 to Evasion Rating\nEvery Rage also grants 1% increased Armour\nEvery Rage also grants 1% increased Evasion Rating\nEvery Rage also grants 1% increased Stun Threshold\nEvery Rage also grants 1 Life Regeneration per second\nEvery 5 Rage also grants 5% of Damage taken Recouped as Life\nEvery Rage also grants 1% increased physical Damage Taken\nEvery five Rage also grants you 3% increased Movement Speed";
    let damage = "Every 10 Rage also grants 12% increased Physical Damage\nEvery Rage also grants 1% increased Fire Damage\nGain 1% of Physical Damage as Extra Fire Damage per Rage\nEvery 2 Rage also grants 1% more Spell damage\nEvery Rage also grants 2% increased Spell Damage\nEvery Rage also grants 1% increased Totem Damage\nEvery Rage also grants 1% increased Totem Stun Buildup";
    for mut b in [
        attack("Forge Maul", "LeapSlamPlayer", false),
        stage_sample("FireballPlayer", 1, 0),
        totem_sample(),
    ] {
        for (count, effect) in [
            (0, ""),
            (9, ""),
            (13, "25% increased Rage effect"),
            (30, "No Rage Effect"),
        ] {
            b.set_rage(count);
            emit(&configured(
                &b,
                "",
                &format!("Gain 1 Rage on Melee Hit\n{effect}\n{ratings}\n{damage}"),
            ));
        }
    }
    let minion = "Every Rage also grants you 1% increased Minion Attack Speed\nEvery Rage also grants you 1% increased Minion Damage";
    for mut b in [
        minion_sample("SummonSkeletalReaversPlayer", 20, 0),
        attack("Forge Maul", "LeapSlamPlayer", true),
    ] {
        b.set_minion_rage(7);
        for count in [0, 13, 30] {
            b.set_rage(count);
            emit(&configured(
                &b,
                "",
                &format!(
                    "Gain 1 Rage on Melee Hit\n25% increased Rage effect\n{minion}\nIncreases and Reductions to Minion Damage also affect you\nIncreases and Reductions to Minion Attack Speed also affect you"
                ),
            ));
        }
    }

    for id in ["BearMaulPlayer", "BearFuryOfTheMountainPlayer"] {
        let mut b = attack("Roaring Talisman", id, false);
        b.set_level(85);
        for n in [0, 10, 30, 45] {
            b.set_rage(n);
            assert!(b.calculate().rage.is_some());
            emit(&b);
        }
    }
    for id in [
        "SupportRagePlayer",
        "SupportRagePlayerTwo",
        "SupportRagePlayerThree",
        "SupportRageforgedPlayer",
        "SupportRageforgedPlayerTwo",
    ] {
        let mut b = attack("Forge Maul", "LeapSlamPlayer", false);
        b.set_level(85);
        support(&mut b, id);
        for n in [0, 9, 10, 29, 30, 45] {
            b.set_rage(n);
            assert!(b.calculate().attack.is_some(), "{id}");
            emit(&b);
            emit(&configured(
                &b,
                "",
                "Gain 5 Rage on Melee Hit\n+5 to Maximum Rage\n20% increased Rage Effect\nInherent loss of Rage is 30% slower\nInherent Rage Loss starts 2 seconds later",
            ));
        }
    }
    for text in [
        "+10 to Minimum Rage\nNo inherent loss of Rage",
        "Inherent Effects from having Rage are doubled",
        "No Rage Effect",
        "Rage grants Spell Damage instead of Attack Damage",
    ] {
        let mut b = Build::default();
        b.set_level(85);
        add_decay_gem(&mut b, "SparkPlayer", 20, None);
        b.set_rage(5);
        emit(&configured(
            &b,
            "",
            &format!("Gain 1 Rage on Melee Hit\n{text}"),
        ));
    }
}
fn extra_link_cases() {
    for (id, supports) in [
        (
            "LeapSlamPlayer",
            &[
                "SupportMeleePhysicalDamagePlayer",
                "SupportHourglassPlayer",
                "SupportExecutePlayer",
                "SupportExecutePlayerTwo",
                "SupportExecutePlayerThree",
            ][..],
        ),
        (
            "SparkPlayer",
            &["SupportHourglassPlayer", "SupportExecutePlayerThree"][..],
        ),
        (
            "EssenceDrainPlayer",
            &[
                "ProlongedDurationSupportPlayer",
                "ProlongedDurationSupportPlayerTwo",
                "CompressedDurationSupportPlayer",
                "CompressedDurationSupportPlayerTwo",
            ][..],
        ),
        ("SeismicCryPlayer", &["SupportDeliberationPlayer"][..]),
    ] {
        for link in supports {
            let mut b = if id == "LeapSlamPlayer" {
                attack("Forge Maul", id, false)
            } else {
                let mut b = Build::default();
                add_decay_gem(&mut b, id, 20, None);
                b
            };
            b.set_level(85);
            support(&mut b, link);
            assert!(b.calculate().damage_summary().is_some(), "{id} {link}");
            emit(&b);
            if link.contains("Execute") {
                for (enemy, player) in [(true, false), (false, true), (true, true)] {
                    b.set_condition("LowLife", player);
                    b.set_condition("EnemyLowLife", enemy);
                    emit(&b);
                }
            } else {
                emit(&configured(
                    &b,
                    "",
                    "40% increased Cooldown Recovery Rate\n20% increased Skill Effect Duration",
                ));
            }
        }
    }
}
// Add a second group in either socket order, keeping the original
// group selected to measure the effect on the recipient.
fn add_linked_group(b: &mut Build, skill: &str, link: &str, support_first: bool) {
    if support_first {
        support_or_skill(b, link, None);
        add_decay_gem(b, skill, 20, Some(1));
    } else {
        add_decay_gem(b, skill, 20, None);
        support_or_skill(b, link, Some(1));
    }
    b.select_skill(0);
}
fn warcry_cases() {
    for id in ["BoneshatterPlayer", "RollingSlamPlayer", "LeapSlamPlayer"] {
        let mut b = attack("Forge Maul", id, true);
        add_decay_gem(&mut b, "AncestralCryPlayer", 20, None);
        b.select_skill(0);
        emit(&b);
        add_decay_gem(&mut b, "SeismicCryPlayer", 20, None);
        add_decay_gem(&mut b, "InfernalCryPlayer", 20, None);
        b.set_warcry_power(Some(20));
        b.select_skill(0);
        emit(&b);
        let mut b = configured(
            &b,
            "",
            "30% increased Warcry Speed\n25% increased Skill Effect Duration\n15% increased Warcry Cooldown Recovery Rate",
        );
        emit(&b);
        b.set_condition("Chilled", true);
        emit(&b);
        b.set_group_enabled(1, false);
        emit(&b);
    }
    // Imported groups can put the support before the active gem. Check
    // the separate melee attack receiving the cry in both socket orders.
    for id in ["InfernalCryPlayer", "SeismicCryPlayer"] {
        for first in [false, true] {
            let mut b = attack("Forge Maul", "RollingSlamPlayer", true);
            add_linked_group(&mut b, id, "SupportCorruptingCryPlayer", first);
            b.set_warcry_power(Some(20));
            b.include_in_full_dps(0, true);
            let b = configured(&b, "", "30% increased Warcry Speed");
            let stats = b.calculate();
            assert_eq!(stats.infernal.is_some(), id == "InfernalCryPlayer");
            assert_eq!(stats.seismic.is_some(), id == "SeismicCryPlayer");
            emit(&b);
        }
    }
    let mut slam = attack("Forge Maul", "RollingSlamPlayer", true);
    support(&mut slam, "SupportHourglassPlayer");
    add_decay_gem(&mut slam, "InfernalCryPlayer", 20, None);
    add_decay_gem(&mut slam, "SeismicCryPlayer", 20, None);
    slam.set_skill_counter("multiplierWarcryPower", 20);
    for group in 0..3 {
        slam.select_skill(group);
        for custom in [
            "Skills have -1 seconds to Cooldown",
            "Skills have -10 seconds to Cooldown\n40% increased Cooldown Recovery Rate",
            "40% increased Cooldown Recovery Rate",
        ] {
            emit(&configured(&slam, "", custom));
        }
    }
    slam.select_skill(0);
    slam.set_condition("Chilled", true);
    for speed in [
        "15% increased Action Speed",
        "15% increased Action Speed\nYour speed is unaffected by Slows",
        "The Effect of Chill on you is reversed",
    ] {
        emit(&configured(&slam, "", speed));
    }
    for id in ["RollingSlamPlayer", "LeapSlamPlayer", "BoneshatterPlayer"] {
        let mut b = attack("Forge Maul", id, true);
        add_decay_gem(&mut b, "SeismicCryPlayer", 20, None);
        b.select_skill(0);
        b.include_in_full_dps(0, true);
        let mods = "30% increased Warcry Speed\n15% increased Warcry Cooldown Recovery Rate";
        emit(&configured(&b, "", mods));
        add_decay_gem(&mut b, "InfernalCryPlayer", 20, None);
        b.select_skill(0);
        let both = configured(&b, "", mods);
        let stats = both.calculate();
        assert_eq!(stats.seismic.is_some(), id != "BoneshatterPlayer");
        assert!(stats.infernal.is_some());
        emit(&both);
    }
    for mut b in [
        attack("Forge Maul", "LeapSlamPlayer", true),
        attack("Forge Maul", "ArmourBreakerPlayer", true),
        stage_sample("InfernalCryPlayer", 20, 0),
    ] {
        support(&mut b, "SupportZerphisLegacyPlayer");
        emit(&b);
    }
    for id in [
        "AncestralCryPlayer",
        "InfernalCryPlayer",
        "IntimidatePlayer",
        "WhispersOfTheDamnedPlayer",
        "WolfLunarBlessingPlayer",
        "FerociousRoarMetaPlayer",
        "SeismicCryPlayer",
        "WolfArcticHowlPlayer",
    ] {
        for level in [1, 20, 40] {
            let mut b = if id.starts_with("Wolf") || id.starts_with("Ferocious") {
                attack("Roaring Talisman", "", false)
            } else {
                Build::default()
            };
            b.set_level(85);
            add_decay_gem(&mut b, id, level, None);
            let stats = b.calculate();
            assert!(
                stats.utility.is_some() || stats.spell.is_some(),
                "{id} {:?}",
                stats.omitted
            );
            emit(&b);
            if level == 20 {
                let mut best = configured(&b, "", "10% increased Warcry Buff Effect");
                emit(&best);
                best.set_warcry_max_hit(true);
                emit(&best);
                let mut g = b.skills()[0].gems[0].clone();
                g.quality = 20;
                b.update_gem(0, 0, &g);
                let b = configured(
                    &b,
                    "",
                    "30% increased Warcry Speed\n40% increased Cooldown Recovery Rate\n30% increased Skill Effect Duration\n20% increased Area Damage",
                );
                emit(&b);
            }
        }
    }
}
fn utility_cases() {
    for id in [
        "AssassinsMarkPlayer",
        "SnipersMarkPlayer",
        "BloodhoundsMarkPlayer",
        "FreezingMarkPlayer",
        "VoltaicMarkPlayer",
        "EnfeeblePlayer",
        "DespairPlayer",
        "ElementalWeaknessPlayer",
        "TemporalChainsPlayer",
        "VulnerabilityPlayer",
    ] {
        for lv in [1, 20, 40] {
            let mut b = Build::default();
            b.set_level(85);
            add_decay_gem(&mut b, id, lv, None);
            assert!(b.calculate().utility.is_some(), "{id}");
            emit(&b);
            if lv == 20 {
                let mut g = b.skills()[0].gems[0].clone();
                g.quality = 20;
                b.update_gem(0, 0, &g);
                let b = configured(
                    &b,
                    "",
                    "21% increased Cast Speed\n36% increased Mana Cost Efficiency\n40% increased Cooldown Recovery Rate\n20% increased Skill Effect Duration",
                );
                emit(&b);
            }
        }
    }
}
fn mark_cases() {
    let mut mark = decay_build("FireballPlayer", 20);
    add_decay_gem(&mut mark, "SnipersMarkPlayer", 20, None);
    mark.select_skill(0);
    mark.plan = ascendancy("Gemling Legionnaire");
    let mut gem = mark.skills()[1].gems[0].clone();
    gem.quality = 20;
    mark.update_gem(1, 0, &gem);
    emit(&mark);
    mark.plan.toggle(14429, 1).unwrap();
    for q in [0, 19, 20] {
        gem.quality = q;
        mark.update_gem(1, 0, &gem);
        emit(&mark);
        emit(&configured(&mark, "", "40% increased Effect of your Marks"));
        emit(&configured(
            &mark,
            "",
            "30% increased Effect of your Curses",
        ));
    }
    add_decay_gem(&mut mark, "EnfeeblePlayer", 20, None);
    mark.select_skill(0);
    emit(&mark);
    mark.set_condition("EnemyIntimidated", true);
    emit(&mark);
    add_decay_gem(&mut mark, "FreezingMarkPlayer", 20, None);
    mark.select_skill(0);
    emit(&mark);
    mark.set_group_enabled(1, false);
    emit(&mark);
    add_decay_gem(&mut mark, "VoltaicMarkPlayer", 20, None);
    let mut gem = mark.skills()[4].gems[0].clone();
    gem.quality = 20;
    mark.update_gem(4, 0, &gem);
    mark.select_skill(0);
    emit(&mark);
    emit(&configured(&mark, "", "25% increased Buff Effect"));
    mark.set_group_enabled(3, false);
    emit(&mark);
    // A curse alone must not turn on either the target's penalties or
    // the player's bonuses against marked enemies.
    for base in [
        stage_sample("FireballPlayer", 1, 0),
        attack("Heavy Bow", "LightningArrowPlayer", false),
        minion_sample("SummonSkeletalFrostMagesPlayer", 20, 0),
    ] {
        let mut b = configured(
            &base,
            r#"<Input name="enemyCritChance" number="35"/><Input name="enemyCritDamage" number="100"/>"#,
            "+2000 to Evasion Rating\nEnemies you Mark have 10% reduced Accuracy Rating\nEnemies you Mark take 10% increased Damage\nEnemies you Mark cannot deal Critical Hits\n45% increased Critical Hit Chance against Marked Enemies\n25% increased Magnitude of Ailments you inflict against Marked Enemies\nCulling Strike against Enemies you Mark",
        );
        b.set_level(85);
        add_decay_gem(&mut b, "ElementalWeaknessPlayer", 20, None);
        add_decay_gem(&mut b, "FreezingMarkPlayer", 20, None);
        for enabled in [false, true] {
            b.set_group_enabled(2, enabled);
            let stats = b.calculate();
            assert_eq!(stats.marks.len(), usize::from(enabled));
            let applied = if enabled {
                &stats.applied
            } else {
                &stats.inactive
            };
            assert!(
                applied
                    .iter()
                    .any(|(_, line)| line == "Culling Strike against Enemies you Mark")
            );
            assert_eq!(stats.defence.incoming.unwrap().crit_chance == 0., enabled);
            emit(&b);
        }
    }

    for id in [
        "FreezingMarkPlayer",
        "VoltaicMarkPlayer",
        "SnipersMarkPlayer",
        "BloodhoundsMarkPlayer",
    ] {
        for (level, q) in [(1, 0), (20, 20), (30, 0)] {
            let mut b = Build::default();
            b.set_level(85);
            add_decay_gem(&mut b, "SparkPlayer", 20, None);
            if id == "VoltaicMarkPlayer" {
                support_or_skill(&mut b, "SupportElectrocutePlayer", Some(0));
            }
            add_decay_gem(&mut b, id, level, None);
            let mut g = b.skills()[1].gems[0].clone();
            g.quality = q;
            b.update_gem(1, 0, &g);
            assert_eq!(b.calculate().marks.len(), 1);
            emit(&b);
            add_decay_gem(&mut b, "ElementalWeaknessPlayer", 20, None);
            b.set_enemy("None");
            assert_eq!(b.calculate().curses.len(), 1);
            emit(&b);
        }
    }
    let mut fire = stage_sample("FireballPlayer", 1, 0);
    add_decay_gem(&mut fire, "SnipersMarkPlayer", 20, None);
    let amulet = fire.add_item("Rarity: RARE\nTest\nGold Amulet\nImplicits: 0\nInflicts Critical Weakness on Hit\n45% increased Critical Hit Chance against Marked Enemies").unwrap();
    fire.equip(&amulet, Some("Amulet"));
    fire.set_critical_weakness(Some(3));
    for enabled in [true, false] {
        fire.set_group_enabled(1, enabled);
        emit(&Build::import(&fire.code()).unwrap());
    }
    let mut mixed = Build::default();
    mixed.set_level(85);
    for id in [
        "SparkPlayer",
        "FreezingMarkPlayer",
        "SnipersMarkPlayer",
        "VoltaicMarkPlayer",
    ] {
        add_decay_gem(&mut mixed, id, 20, None);
    }
    assert_eq!(mixed.calculate().marks[0].0, "Sniper's Mark");
    emit(&mixed);
    let mut minion = creature("Lightless Moray");
    add_decay_gem(&mut minion, "SnipersMarkPlayer", 20, None);
    emit(&minion);
    let mut b = attack("Shortsword", "MeleeSwordSwordPlayer", true);
    add_decay_gem(&mut b, "SnipersMarkPlayer", 20, None);
    emit(&b);
    emit(&configured(&mixed, "", "79% increased Curse Magnitudes"));
}
fn curse_limit_cases() {
    for skill in ["FireballPlayer", "EssenceDrainPlayer"] {
        let mut b = stage_sample(skill, 1, 0);
        add_decay_gem(&mut b, "ElementalWeaknessPlayer", 20, None);
        add_decay_gem(&mut b, "DespairPlayer", 20, None);
        add_decay_gem(&mut b, "EnfeeblePlayer", 20, None);
        for line in [
            "",
            "You can apply one fewer Curse",
            "You can apply an additional Curse",
            "Your Curse Limit is equal to your maximum Power Charges",
        ] {
            let mut c = configured(&b, "", line);
            emit(&c);
            add_decay_gem(&mut c, "SupportAtzirisAllurePlayer", 1, Some(1));
            if line.is_empty() {
                assert_eq!(c.calculate().curses.len(), 2);
            }
            emit(&c);
            c.select_skill(1);
            emit(&c);
            c.select_skill(0);
            add_decay_gem(&mut c, "ElementalWeaknessPlayer", 5, None);
            emit(&c);
        }
    }
}
fn curse_cases() {
    let mut timed = configured(
        &stage_sample("FireballPlayer", 1, 0),
        "",
        "Adds 20 to 50 Chaos Damage to Spells\n100% chance to Poison on Hit",
    );
    add_decay_gem(&mut timed, "TemporalChainsPlayer", 20, None);
    timed.select_skill(0);
    emit(&timed);
    add_decay_gem(&mut timed, "DespairPlayer", 20, None);
    timed.select_skill(0);
    emit(&timed);
    for (id, skill) in [
        ("TemporalChainsPlayer", "SparkPlayer"),
        ("EnfeeblePlayer", "FireballPlayer"),
        ("DespairPlayer", "ContagionPlayer"),
        ("ElementalWeaknessPlayer", "FireballPlayer"),
        ("VulnerabilityPlayer", "BonestormPlayer"),
    ] {
        let mut b = Build::default();
        b.set_level(85);
        support_or_skill(&mut b, skill, None);
        let mut direct = b.clone();
        add_decay_gem(&mut direct, id, 20, None);
        emit(&direct);
        let mut boosted = configured(&direct, "", "79% increased Curse Magnitudes");
        boosted.set_enemy("Pinnacle");
        add_decay_gem(&mut boosted, "SupportCurseEffectPlayer", 1, Some(1));
        emit(&boosted);
        add_decay_gem(&mut b, "BlasphemyPlayer", 10, None);
        add_decay_gem(&mut b, id, 12, Some(1));
        let other = if id == "DespairPlayer" {
            "EnfeeblePlayer"
        } else {
            "DespairPlayer"
        };
        let mut mixed = b.clone();
        add_decay_gem(&mut mixed, other, 20, None);
        assert_eq!(mixed.calculate().curses, b.calculate().curses);
        emit(&mixed);
        add_decay_gem(&mut direct, other, 12, None);
        assert_eq!(direct.calculate().curses[0].0, "Despair");
        emit(&direct);
        for enemy in ["None", "Pinnacle"] {
            for custom in ["", "79% increased Curse Magnitudes"] {
                let mut c = configured(&b, "", custom);
                c.set_enemy(enemy);
                assert_eq!(c.calculate().curses.len(), 1);
                emit(&c);
            }
        }
        let mut g = b.skills()[1].gems[1].clone();
        g.quality = 20;
        b.update_gem(1, 1, &g);
        add_decay_gem(&mut b, "SupportCurseEffectPlayer", 1, Some(1));
        emit(&b);
    }
}

fn wasting_cases() {
    for (slot, base) in [("Weapon 1", "Wooden Club"), ("Ring 1", "Iron Ring")] {
        let mut b = stage_sample("FireballPlayer", 1, 0);
        let id=b.add_item(&format!("Rarity: RARE\nTest\n{base}\nImplicits: 0\nAdds 7 to 21 Cold Damage\nAdds 1 to 3 Chaos Damage to Spells")).unwrap();
        b.equip(&id, Some(slot));
        emit(&b);
    }
    let bonuses = "Abyssal Wasting also applies -15% to Fire Resistance\nAbyssal Wasting also applies -9% to Lightning Resistance\nAbyssal Wasting also applies -8% to Cold Resistance\nAbyssal Wasting also applies -11% to Chaos Resistance\n30% increased Accuracy Rating against Enemies affected by Abyssal Wasting\n40% increased chance to inflict Ailments against Enemies affected by Abyssal Wasting\n30% increased Immobilisation buildup against targets affected by Abyssal Wasting\n20% of Mana Leeched from targets affected by Abyssal Wasting is Instant\n30% of Life Leeched from targets affected by Abyssal Wasting is Instant\n99% chance to inflict Withered with Hits against targets affected by Abyssal Wasting";
    for mut base in [
        attack("Heavy Bow", "LightningArrowPlayer", false),
        stage_sample("FireballPlayer", 1, 0),
        stage_sample("ContagionPlayer", 1, 0),
        stage_sample("SummonSkeletalSnipersPlayer", 1, 0),
    ] {
        base.set_level(85);
        let base = configured(
            &base,
            r#"<Input name="multiplierWitheredStackCount" number="7"/>"#,
            "Leech 5% of Physical Damage as Life\nLeech 4% of Physical Damage as Mana\n50% chance to Poison on Hit\nAdds 10 to 40 Cold Damage\nAdds 5 to 25 Chaos Damage",
        );
        for extra in [
            "",
            "Inflict Abyssal Wasting on Hit",
            "Inflict Abyssal Wasting on Hit\n60% increased Magnitude of Abyssal Wasting you inflict",
            "60% increased Magnitude of Abyssal Wasting you inflict\nInflict Abyssal Wasting on Hit\n60% increased Magnitude of Abyssal Wasting you inflict",
            "Inflict Abyssal Wasting on Hit\nTargets affected by Abyssal Wasting you inflict are Blinded",
            "Inflict Abyssal Wasting on Hit\nAbyssal Wasting you inflict also prevents targets from dealing Critical Hits",
            "Inflict Abyssal Wasting on Hit\nAbyssal Wasting you inflict also prevents targets from inflicting Elemental Ailments",
        ] {
            emit(&configured(
                &base,
                "",
                format!("{bonuses}\n{extra}").trim_end(),
            ));
        }
    }
}
fn blind_cases() {
    // Enemy critical chance modifiers add before evasion, even when Blind's
    // accuracy and evasion penalties are capped by the configured effect.
    let mut enemy = configured(
        &Build::default(),
        r#"<Input name="enemyCritChance" number="40"/><Input name="enemyCritDamage" number="100"/>"#,
        "Hits have 20% increased Critical Hit Chance against you\nEnemies Blinded by you have 30% reduced Critical Hit Chance",
    );
    enemy.set_level(85);
    enemy.set_incoming_category("Untyped");
    enemy.set_blind_override(Some(50));
    for (blind, chance) in [(false, 48.), (true, 36.)] {
        enemy.set_condition("EnemyBlinded", blind);
        let stats = enemy.calculate();
        assert!((stats.defence.incoming.unwrap().crit_chance - chance).abs() < 1e-8);
        emit(&enemy);
    }

    for link in [
        None,
        Some("SupportBlindPlayer"),
        Some("SupportBlindPlayerTwo"),
    ] {
        let mut b = attack("Heavy Bow", "LightningArrowPlayer", false);
        if let Some(link) = link {
            support(&mut b, link);
        }
        b.set_level(85);
        b.set_condition("EnemyFullLife", true);
        for blind in [false, true] {
            b.set_condition("EnemyBlinded", blind);
            let stats = b.calculate();
            assert_eq!(stats.blind_effect.is_some(), blind);
            emit(&b);
            for amount in [None, Some(50), Some(125), Some(250)] {
                let mut build = configured(
                    &b,
                    "",
                    "+1300 to Evasion Rating\n25% increased Blind Effect",
                );
                build.set_blind_override(amount);
                emit(&build);
            }
        }
    }
    let mut b = attack("Wooden Club", "BoneshatterPlayer", false);
    b.set_condition("EnemyBlinded", true);
    add_decay_gem(&mut b, "SparkPlayer", 20, None);
    support_or_skill(&mut b, "SupportBlindPlayerTwo", Some(1));
    emit(&b);
    support(&mut b, "SupportBlindPlayerTwo");
    emit(&b);
}
fn debuff_cases() {
    // Config stores Faerie Fire stacks on the enemy. Minions get their own
    // gain, while the swarm also converts its physical damage at zero stacks.
    for mut base in [
        stage_sample("FireballPlayer", 1, 0),
        attack("Heavy Bow", "LightningArrowPlayer", false),
        minion_sample("SummonSkeletalWarriorsPlayer", 20, 0),
        minion_sample("AzmerianSwarmPlayer", 20, 0),
    ] {
        base.set_level(85);
        base.include_in_full_dps(0, true);
        for (element, stacks) in [
            ("AVERAGE", 1),
            ("FIRE", 0),
            ("FIRE", 7),
            ("COLD", 10),
            ("LIGHTNING", 15),
        ] {
            let mut b = configured(
                &base,
                &format!(r#"<Input name="multiplierFaerieFireStackCount" number="{stacks}"/>"#),
                "",
            );
            b.set_random_element(element);
            assert_eq!(b.faerie_fire_stacks(), stacks.min(10));
            let mut saved = base.clone();
            saved.set_faerie_fire_stacks(stacks);
            assert_eq!(
                Build::import(&saved.code()).unwrap().faerie_fire_stacks(),
                stacks.min(10)
            );
            emit(&b);
        }
    }

    // Freeze changes only the cold portion for Biting Frost and Deep Freeze.
    // Damage taken by the enemy also affects other types, DoTs and minions.
    let frozen = "Enemies Frozen by you have -8% to Cold Resistance\nEnemies Frozen by you take 20% increased Cold Damage\nEnemies Frozen by you take 50% increased Damage";
    for base in [
        attack("Razor Quarterstaff", "IceStrikePlayer", false),
        stage_sample("IceNovaPlayer", 1, 0),
        decay_build("EssenceDrainPlayer", 20),
        minion_sample("SummonSkeletalFrostMagesPlayer", 20, 0),
    ] {
        let mut b = configured(
            &base,
            "",
            &format!("{frozen}\nEnemies you Electrocute have 20% increased Damage taken"),
        );
        b.set_enemy_shock(25);
        for (freeze, electrocute) in [(false, false), (true, false), (false, true), (true, true)] {
            b.set_condition("EnemyFrozen", freeze);
            b.set_condition("EnemyElectrocuted", electrocute);
            emit(&b);
        }
    }

    let base = stage_sample("SparkPlayer", 1, 0);
    let shock_two = "Targets can be affected by two of your Shocks at the same time";
    let chill_two = "Targets can be affected by two of your Chills at the same time";
    for line in [
        "",
        shock_two,
        chill_two,
        "You can apply up to 3 Shocks to each Enemy",
        &format!("{shock_two}\n{chill_two}"),
    ] {
        let mut b = configured(&base, "", line);
        emit(&b);
        b.set_enemy_chill(35);
        b.set_chill_stacks(2);
        emit(&b);
        b.set_enemy_shock(42);
        for (shock, chill) in [(1, 1), (2, 1), (1, 2), (4, 4)] {
            b.set_shock_stacks(shock);
            b.set_chill_stacks(chill);
            let saved = Build::import(&b.xml()).unwrap();
            assert_eq!((saved.shock_stacks(), saved.chill_stacks()), (shock, chill));
            emit(&saved);
        }
    }
    for (line, shock, chill) in [
        ("+40% to Maximum Effect of Shock", 128, 50),
        (
            "+40% to Maximum Effect of Shock\nMaximum effect of Shock is 65% increased Damage taken",
            65,
            50,
        ),
        (
            "Your Chills can Slow targets by up to a maximum of 35%",
            100,
            35,
        ),
        (
            "Your Shocks can increase Damage taken by up to a maximum of 75%\nYour Chills can reduce Action Speed by up to a maximum of 40%",
            75,
            40,
        ),
    ] {
        let mut b = configured(&base, "", line);
        b.set_enemy_shock(128);
        b.set_enemy_chill(50);
        let stats = b.calculate();
        assert_eq!(
            (stats.shock_effect, stats.chill_effect),
            (shock, chill),
            "{line}"
        );
        emit(&b);
    }
    let mut fire = Build::default();
    add_decay_gem(&mut fire, "FireballPlayer", 20, None);
    for base in [fire, attack("Heavy Bow", "LightningArrowPlayer", false)] {
        let mut b = configured(
            &base,
            "",
            "Adds 25 to 105 Physical Damage to Spells\n50% chance to Poison on Hit\nTargets can be affected by +2 of your Poisons at the same time\n30% chance to inflict Bleeding",
        );
        let baseline = b.calculate();
        for counts in [[1, 2, 3], [7, 8, 9], [0; 3]] {
            for (name, count) in Build::ENEMY_AILMENTS.into_iter().zip(counts) {
                b.set_enemy_ailment_stacks(name, count);
            }
            assert_eq!(b.enemy_ailment_stacks(), counts);
            if counts == [0; 3] {
                assert_eq!(b.calculate(), baseline);
            }
            emit(&b);
        }
    }
    for id in [
        "FireballPlayer",
        "EssenceDrainPlayer",
        "FlameWallPlayer",
        "ContagionPlayer",
        "SummonSkeletalSnipersPlayer",
    ] {
        let mut base = Build::default();
        base.set_level(85);
        add_decay_gem(&mut base, id, 15, None);
        let mut inactive = base.clone();
        inactive.set_withered_stacks(5);
        emit(&inactive);
        add_decay_gem(&mut base, "WitheringPresencePlayer", 15, None);
        for (shock, chill, stacks) in [(12, 10, 1), (55, 42, 5), (100, 50, 10)] {
            let mut b = base.clone();
            b.set_enemy_shock(shock);
            b.set_enemy_chill(chill);
            b.set_withered_stacks(stacks);
            assert_eq!(b.calculate().wither_dot, f64::from(stacks) * 5.);
            emit(&b);
        }
        let boosted = configured(
            &base,
            r#"<Input name="multiplierWitheredStackCount" number="15" />"#,
            "20% increased Withered Magnitude\nWithered you inflict also increases Chaos Hit Damage Taken\nYou deal no Damage over Time",
        );
        assert_eq!(boosted.calculate().wither_hit, 60.);
        emit(&boosted);
    }
    for id in ["EssenceDrainPlayer", "SummonSkeletalSnipersPlayer"] {
        let mut b = Build::default();
        add_decay_gem(&mut b, id, 15, None);
        support(&mut b, "SupportWitheringTouchPlayer");
        let b = configured(
            &b,
            r#"<Input name="multiplierWitheredStackCount" number="10"/>"#,
            "Withered you inflict also increases Chaos Hit Damage Taken\nYou deal no Damage over Time",
        );
        emit(&b);
    }
}

fn self_defence_cases() {
    let effects = "Gain 15% of Damage as Extra Cold Damage while on Chilled Ground\nGain 15% of Damage as Extra Fire Damage while on Ignited Ground\nGain 15% of Damage as Extra Lightning Damage while on Shocked Ground";
    for b in [
        stage_sample("FireballPlayer", 20, 0),
        attack("Hardwood Spear", "DisengagePlayer", true),
    ] {
        for (ground, ailment) in [
            ("OnChilledGround", "Chilled"),
            ("OnShockedGround", "Shocked"),
            ("OnIgnitedGround", "Ignited"),
        ] {
            for (standing, affected) in [(true, false), (false, true), (true, true)] {
                let mut sample = configured(&b, "", effects);
                sample.set_condition(ground, standing);
                sample.set_condition(ailment, affected);
                emit(&sample);
            }
        }
    }
    for mut b in [
        stage_sample("FireballPlayer", 20, 0),
        minion_sample("SummonSkeletalFrostMagesPlayer", 20, 0),
    ] {
        b.set_level(85);
        for extra in [
            "",
            "40% increased Effect of Consecrated Ground you create",
            "30% reduced Effect of Curses on you\n50% increased Life Regeneration rate",
        ] {
            b.set_condition("OnConsecratedGround", true);
            emit(&configured(&b, "", extra));
        }
    }
    for line in [
        "20% chance to Avoid Ailments\n15% chance to Avoid Elemental Ailments\n40% chance to Avoid being Ignited\n80% chance to Avoid being Poisoned",
        "15% chance to Avoid being Shocked\nModifiers to Chance to Avoid being Shocked apply to all Elemental Ailments\n12% chance to Avoid being Frozen",
        "30% reduced Ignite Duration on you\nModifiers to Ignite Duration on you apply to all Elemental Ailments\n10% reduced Duration of Ailments on you\n15% less Duration of Elemental Ailments on you",
        "Debuffs on you expire 25% faster\nPoisons on you expire 10% slower\n40% increased Bleeding Duration on you",
        "30% reduced Effect of Chill and Shock on you\n60% reduced Magnitude of Ignite on you\n15% reduced Magnitude of Bleeding on you",
        "15% reduced Effect of Exposure on you\n25% reduced Effect of Withered on you\n150% reduced Effect of Curses on you",
        "15% increased Light Radius\n50% increased Weapon Swap Speed\n20% chance to Avoid Blind\n55% chance to Avoid being Impaled",
        "Cannot be Stunned\nCannot be Frozen\nCannot be Shocked\nCannot be Poisoned",
        "40% chance to Avoid being Stunned\n60% chance to Ignore Stuns while Casting\n20% increased Stun and Block Recovery\n10% reduced Stun Duration on you",
        "+9000 to maximum Energy Shield\n20% chance to Avoid being Stunned\n100% increased Stun Threshold",
        "+3000 to maximum Life\n+300 to maximum Energy Shield\n25% increased Stun Recovery",
    ] {
        let mut b = configured(&Build::default(), "", line);
        b.set_level(80);
        assert!(
            b.calculate().omitted.is_empty(),
            "{:?}",
            b.calculate().omitted
        );
        for kind in ["Average", "Melee", "SpellProjectile"] {
            b.set_incoming_category(kind);
            emit(&b);
        }
    }
    for colour in [
        "SupportExecutePlayer",
        "SupportPiercePlayer",
        "SupportRapidCastingPlayer",
    ] {
        let mut b = stage_sample("FireballPlayer", 1, 0);
        b.plan.toggle(5332, 1).unwrap();
        support_or_skill(&mut b, colour, Some(0));
        emit(&b);
        let other = if colour == "SupportExecutePlayer" {
            "SupportPiercePlayer"
        } else {
            "SupportExecutePlayer"
        };
        support_or_skill(&mut b, other, Some(0));
        emit(&b);
    }
}

fn avoidance_cases() {
    let shield = shield_sample();
    let bonuses = "12% increased Movement Speed while Sprinting\n100% increased Block chance while Sprinting\n25% increased Evasion Rating while Sprinting\nCannot be Heavy Stunned while Sprinting";
    for mods in [
        String::new(),
        bonuses.to_owned(),
        format!("{bonuses}\nYou cannot Sprint"),
        format!("Cannot Dodge Roll or Sprint\n{bonuses}"),
        format!("{bonuses}\nEvasion Rating is doubled while Sprinting"),
        format!(
            "{bonuses}\nEvasion Rating is doubled while Sprinting\nEvasion Rating is doubled if you have not been Hit Recently"
        ),
    ] {
        for sprinting in [false, true] {
            let mut b = configured(&shield, "", &mods);
            b.set_condition("Sprinting", sprinting);
            assert_eq!(
                b.calculate().cannot_sprint,
                mods.contains("cannot Sprint") || mods.contains("Cannot Dodge Roll")
            );
            emit(&b);
        }
    }
    for (source, rolling, kind) in [
        ("Bulwark", false, "Melee"),
        ("Bulwark", true, "Melee"),
        ("Bulwark", true, "DamageOverTime"),
        (
            "+100% of Armour applies to Elemental Damage",
            false,
            "DamageOverTime",
        ),
        (
            "Bulwark\nCannot Dodge Roll or Sprint",
            true,
            "SpellProjectile",
        ),
        (
            "Take 15% less Damage from Hits while Dodge Rolling",
            true,
            "SpellProjectile",
        ),
    ] {
        let mut b = configured(
            &Build::default(),
            "",
            &format!("+1750 to maximum Life\n+2400 to Armour\n{source}"),
        );
        b.set_level(82);
        b.set_incoming_category(kind);
        b.set_condition("InDodgeRoll", rolling);
        emit(&b);
    }
    for (source, enabled, value) in [
        ("", true, 0),
        ("Elusive", false, 0),
        ("Gain Elusive on Critical Hit", true, 0),
        (
            "30% chance to gain Elusive on Kill\n30% increased Elusive Effect",
            true,
            112,
        ),
        (
            "Elusive\nElusive is removed from you at 50% effect",
            true,
            0,
        ),
        (
            "Elusive\nYou take no extra damage from Critical Hits while Elusive",
            true,
            150,
        ),
    ] {
        let mut b=configured(&Build::default(),"",format!("+2400 to maximum Life\n+2100 to Evasion Rating\n25% chance to Avoid Projectiles\n20% chance to Dodge Attacks\n{source}").trim_end());
        b.set_level(80);
        b.set_condition("Elusive", enabled);
        b.set_skill_counter("overrideBuffElusive", value);
        for kind in ["Average", "SpellProjectile", "Untyped"] {
            b.set_incoming_category(kind);
            emit(&b);
        }
    }
    for (custom, worst) in [
        (
            "Evasion Rating is doubled against Projectile Attacks\n25% chance to Avoid Projectiles",
            2,
        ),
        (
            "Evasion Rating is doubled against Melee Attacks\nChance to Evade is Unlucky",
            1,
        ),
        (
            "60% increased Evasion Rating against Projectile Attacks\n40% increased Chance to Evade Spells\n15% more Chance to Evade Melee Attacks",
            1,
        ),
        (
            "Maximum Chance to Evade is 25%\n20% increased Chance to Evade Projectile Attacks",
            1,
        ),
        (
            "20% chance to Dodge Attacks\n10% chance to Dodge Spell Hits\n25% chance to Avoid Projectiles",
            2,
        ),
        (
            "90% chance to Dodge Attacks and Spells\nMaximum Chance to Dodge Spell Hits is 60%",
            1,
        ),
        (
            "+1200 to maximum Energy Shield\n+25% to Spell Block Chance\nRecover 100 Energy Shield when you Block Spell Damage",
            1,
        ),
        ("10% chance to Avoid Cold Damage from Hits", 1),
        ("25% chance to Avoid Projectiles", 1),
        (
            "25% chance to Avoid Projectiles\n40% chance to Avoid Chaos Damage from Hits",
            2,
        ),
        (
            "30% chance to Avoid Elemental Damage from Hits\n70% chance to Avoid Fire Damage when Hit\n45% chance to Avoid Projectiles",
            1,
        ),
        (
            "25% chance to Avoid Physical Damage from Hits\n20% chance to Avoid Lightning Damage when Hit",
            4,
        ),
        (
            "Hits have 20% reduced Critical Hit Chance against you\nYou take 40% reduced extra Damage from Critical Hits",
            1,
        ),
        (
            "Enemy Critical Hit Chance against you is Unlucky\nHits have 30% increased Critical Hit Chance against you\nYou take 10% increased extra Damage from Critical Hits",
            2,
        ),
        (
            "Hits against you have 25% reduced Critical Damage Bonus\nYou take 30% reduced extra Damage from Critical Hits",
            1,
        ),
        (
            "Hits against you have 90% reduced Critical Damage Bonus\nHits against you have 20% reduced Critical Damage Bonus",
            1,
        ),
        ("Take no extra damage from Critical Hits", 1),
    ] {
        let mut b = configured(
            &Build::default(),
            &format!(
                r#"<Input name="EHPUnluckyWorstOf" number="{worst}"/><Input name="enemyCritChance" number="45"/><Input name="enemyCritDamage" number="120"/>"#
            ),
            &format!("+2400 to maximum Life\n+2100 to Evasion Rating\n{custom}"),
        );
        b.set_level(80);
        for kind in Build::INCOMING_CATEGORIES {
            b.set_incoming_category(kind);
            assert!(
                b.calculate().omitted.is_empty(),
                "{:?}",
                b.calculate().omitted
            );
            emit(&b);
        }
    }
}
fn block_recovery_cases() {
    for custom in [
        "45 Life gained when you Block",
        "Recover 75 Life when you Block\nRecover 3% of maximum Life when you Block",
        "Recover 4% of your maximum Mana when you Block\n15 Mana gained when you Block\n30% of Damage is taken from Mana before Life",
        "+1200 to maximum Energy Shield\nRecover 5% of Energy Shield when you Block",
        "+600 to maximum Energy Shield\n+2300 to Armour\nRecover Energy Shield equal to 2% of Armour when you Block",
        "+300 to Runic Ward\nRecover 100 Runic Ward when you Block",
        "10% of Damage taken Recouped as Life\nRecover 5% of maximum Life when you Block",
        "Recover 120 Life when you Block\nCannot Recover Life other than from Leech",
    ] {
        for n in [150, 850, 15000] {
            let mut b = configured(
                &Build::default(),
                "",
                &format!("+2500 to maximum Life\n+43% to Block Chance\n{custom}"),
            );
            b.set_level(80);
            b.set_incoming_category("Melee");
            for (i, amount) in [n, 0, 0, 0, 0].into_iter().enumerate() {
                b.set_incoming_damage(i, Some(amount));
            }
            let stats = b.calculate();
            assert!(stats.omitted.is_empty(), "{:?}", stats.omitted);
            emit(&b);
            if n == 150 {
                b.set_block_recovery_enabled(false);
                assert!(!b.block_recovery_enabled());
                emit(&b);
            }
        }
    }
}
fn recoup_cases() {
    let life = "1.5% of Physical Damage prevented from Hits in the past 6 seconds is Regenerated as Life per second";
    let shield = "2% of Physical Damage prevented from Hits Recently is Regenerated as Energy Shield per second";
    for (source, extra) in [
        (life, ""),
        (
            life,
            "25% increased Life Regeneration rate\n15% increased Life Recovery rate\n10% of Damage taken Recouped as Life",
        ),
        (
            life,
            "25% of Life Loss from Hits is prevented, then that much Life is lost over 4 seconds instead",
        ),
        (life, "Life Recovery from Regeneration is not applied"),
        (life, "Life Regeneration has no effect"),
        (
            shield,
            "+500 to maximum Energy Shield\n20% increased Energy Shield Recovery rate",
        ),
        (shield, life),
    ] {
        let mut b = configured(
            &Build::default(),
            "",
            format!("+2500 to Armour\n{source}\n{extra}").trim_end(),
        );
        b.set_level(80);
        b.set_incoming_damage(0, Some(450));
        let stats = b.calculate();
        assert!(stats.omitted.is_empty(), "{:?}", stats.omitted);
        assert_eq!(
            stats
                .defence
                .incoming
                .unwrap()
                .prevention
                .iter()
                .any(Option::is_some),
            extra != "Life Regeneration has no effect"
        );
        emit(&b);
    }
    let mut b = configured(
        &Build::default(),
        "",
        "20% of Damage taken Recouped as Life\nDamage taken Recouped as Life is also Recouped as Energy Shield",
    );
    b.set_level(80);
    let ring=b.add_item("Rarity: RARE\nParity Loop\nGold Ring\nImplicits: 0\n10% of Damage taken Recouped as Energy Shield").unwrap();
    b.equip(&ring, Some("Ring 1"));
    emit(&b);
    for custom in [
        "10% of Damage taken Recouped as Life",
        "10% of Damage taken Recouped as Life\nWhen taking Damage from Hits, 35% of Life Loss is prevented, then 70% of Life Loss prevented this way is lost over 4 seconds",
        "10% of Damage taken Recouped as Life\nDamage taken Recouped as Life is also Recouped as Energy Shield\n25% increased Life Recovery rate",
        "15% of Damage taken Recouped as Life, Mana and Energy Shield\nLife Recoup Effects instead occur over 4 seconds",
        "10% of Damage taken Recouped as Life\nDamage taken Recouped as Life is also Recouped as Energy Shield\n20% of Damage taken Recouped as Mana\n25% increased Life Recovery rate\n15% increased Mana Recovery rate\n30% increased Energy Shield Recovery rate",
        "10% of Physical Damage taken Recouped as Life\n15% of Elemental Damage taken Recouped as Energy Shield",
        "20% of Damage taken Recouped as Mana\nRecoup Effects instead occur over 4 seconds",
        "15% of Chaos Damage taken Recouped as Life\n20% of Fire Damage taken Recouped as Life",
        "10% of Damage taken Recouped as Energy Shield\n20% of Damage taken Recouped as Life\nDamage taken Recouped as Life is also Recouped as Energy Shield",
        "15% of Damage taken Recouped as Life\n25% of Life Loss from Hits is prevented, then that much Life is lost over 4 seconds instead",
    ] {
        for extra in [
            "",
            "+20% to Block Chance\n+2500 to Armour",
            "30% of Damage is taken from Mana before Life\n+1000 to maximum Energy Shield",
            "15% of Damage from Hits is taken from your Damageable Companion's Life before you",
        ] {
            let mut b = configured(
                &Build::default(),
                r#"<Input name="TotalCompanionLife" number="1500"/>"#,
                format!("+3200 to maximum Life\n{custom}\n{extra}").trim_end(),
            );
            b.set_level(80);
            for (i, n) in [450, 100, 120, 130, 90].into_iter().enumerate() {
                b.set_incoming_damage(i, Some(n));
            }
            let stats = b.calculate();
            assert!(stats.omitted.is_empty(), "{:?}", stats.omitted);
            assert!(stats.defence.incoming.unwrap().recoup.is_some());
            emit(&b);
        }
    }
}
fn guard_sample() -> Build {
    let mut b = configured(
        &Build::default(),
        "",
        "+3000 to maximum Life\n+800 to maximum Energy Shield\n15% of Damage taken Recouped as Life, Mana and Energy Shield\n25% of Life Loss from Hits is prevented, then that much Life is lost over 4 seconds instead\n+30% to Block Chance\nRecover 5% of maximum Life when you Block\n20% chance to Avoid Cold Damage from Hits",
    );
    b.set_level(85);
    b.set_guard_amount(1200);
    b
}
fn guard_cases() {
    emit(&guard_sample());
    for custom in [
        "Also grants 107 Guard\nAlso grants 174 Guard",
        "+2000 to maximum Energy Shield\nMaximum amount of Guard is based on maximum Energy Shield instead",
        "50% of Physical Damage taken as Fire\n+2000 to Armour",
        "35% of Damage is taken from Mana before Life\n+200 to Runic Ward",
        "Base Maximum Nightguard is 100\n+10 to Maximum Nightguard per Level\nYou have no Spirit",
        "Base Maximum Nightguard is 100\n+10 to Maximum Nightguard per Level\n30% increased maximum Nightguard",
    ] {
        let mut b = configured(&Build::default(), "", custom);
        b.set_level(50);
        for n in [0, 30, 950, 8000] {
            b.set_guard_amount(n);
            b.set_reserved_nightguard(n);
            assert_eq!(b.guard_amount(), n);
            assert_eq!(b.reserved_nightguard(), n);
            let stats = b.calculate();
            assert!(stats.omitted.is_empty(), "{:?}", stats.omitted);
            emit(&b);
        }
    }
}
fn delayed_cases() {
    for percent in [8, 25, 50, 75, 99, 100, 108] {
        for extra in [
            "",
            "+10% to Block Chance",
            "+1200 to maximum Energy Shield\n30% of Damage is taken from Mana before Life",
            "+500 to Runic Ward",
            "+3000 to maximum Mana\nMind Over Matter",
        ] {
            let mut b = configured(
                &Build::default(),
                "",
                format!(
                    "+4000 to maximum Life\n{percent}% of Life Loss from Hits is prevented, then that much Life is lost over 4 seconds instead\n+75% to all Elemental Resistances\n+75% to Chaos Resistance\n{extra}"
                ).trim_end(),
            );
            b.set_level(85);
            for (i, n) in [500, 500, 500, 500, 0].into_iter().enumerate() {
                b.set_incoming_damage(i, Some(n));
            }
            assert!(
                b.calculate().omitted.is_empty(),
                "{:?}",
                b.calculate().omitted
            );
            emit(&b);
        }
    }
}
fn mitigation_cases() {
    for custom in [
        "50% reduced damage taken\n50% less damage taken",
        "20% increased Damage taken from Hits\n30% reduced Damage over Time taken\n20% less Elemental Damage taken",
        "50% of Physical Damage taken as Fire",
        "50% of Physical Damage taken as Fire\n50% of Cold Damage taken as Fire",
        "50% of Physical Damage from Hits taken as Damage of a random Element",
        "20% of Elemental Damage taken as Chaos Damage",
        "30% of Fire Damage from Hits taken as Chaos Damage\n50% of Lightning Damage taken as Physical Damage",
        "20% of Armour also applies to Elemental Damage",
        "Armour applies to Fire, Cold and Lightning Damage taken from Hits instead of Physical Damage",
        "50% of Physical Damage taken as Fire Damage\n30% of Damage is taken from Mana before Life\n+500 to maximum Energy Shield",
        "20% less Attack Damage taken\n30% increased Spell Damage taken",
    ] {
        for (category, defences) in [
            ("Melee", ""),
            ("Average", "\n+3500 to Armour\n+45% to Fire Resistance"),
            (
                "Spell",
                "\n+2200 to Armour\n+30% to all Elemental Resistances\n+400 to maximum Energy Shield",
            ),
        ] {
            let mut b = configured(&Build::default(), "", &format!("{custom}{defences}"));
            b.set_level(85);
            b.set_incoming_category(category);
            assert!(
                b.calculate().omitted.is_empty(),
                "{:?}",
                b.calculate().omitted
            );
            emit(&b);
        }
    }
}

fn degen_cases() {
    for mods in [
        "50 Chaos Damage taken per second",
        "25% of Maximum Life taken as Chaos Damage per second\n+33 to maximum Life\n+20% to Chaos Resistance",
        "122 Physical Damage taken per second\n20% of Physical Damage taken as Fire Damage\n+50% to Fire Resistance",
        "50 Cold Damage per second\n40 Lightning Damage taken per second\n+500 to maximum Mana\n30% of Damage is taken from Mana before Life",
        "25 Fire Damage taken per second\n37 Chaos Damage taken per second\n+500 to maximum Energy Shield\nRegenerate 3% of Energy Shield per second",
        "100 Fire Damage taken per second\n+100 to maximum Runic Ward\nRegenerate 3% of Runic Ward per second",
    ] {
        let mut b = configured(&Build::default(), "", mods);
        b.set_level(85);
        let stats = b.calculate();
        assert!(
            stats.defence.build_dot.is_some(),
            "{mods} {:?}",
            stats.omitted
        );
        assert!(stats.defence.incoming_dot.is_none());
        emit(&b);
        b.set_incoming_category("DamageOverTime");
        for i in 0..5 {
            b.set_incoming_damage(i, Some(if i == 1 { 100 } else { 0 }));
        }
        assert!(b.calculate().defence.incoming_dot.is_some());
        emit(&b);
    }
    for mods in [
        "+100 to maximum Runic Ward",
        "+500 to maximum Mana\n30% of Damage is taken from Mana before Life",
        "+500 to maximum Energy Shield\nRegenerate 3% of Energy Shield per second",
        "+50% to Fire Resistance\n+20% to Chaos Resistance",
        "20% of Physical Damage taken as Fire Damage",
        "20% of Physical Damage from Hits taken as Fire Damage",
    ] {
        let mut b = configured(&Build::default(), "", mods);
        b.set_level(85);
        b.set_incoming_category("DamageOverTime");
        emit(&b);
        for damage in [[0, 100, 0, 0, 0], [150, 200, 70, 50, 40], [0; 5]] {
            for (i, value) in damage.into_iter().enumerate() {
                b.set_incoming_damage(i, Some(value));
            }
            let stats = b.calculate();
            assert!(stats.defence.incoming.is_none());
            assert_eq!(stats.defence.incoming_dot.is_some(), damage != [0; 5]);
            emit(&b);
        }
    }
    for chance in [10, 11, 80] {
        for mods in [
            "",
            "100% chance to Avoid being Ignited",
            "30% of Damage is taken from Mana before Life",
            "10% of Damage taken Recouped as Life",
        ] {
            let mut b = configured(
                &Build::default(),
                &format!(r#"<Input name="enemyCritChance" number="{chance}"/>"#),
                mods,
            );
            b.set_level(85);
            emit(&b);
        }
    }
}

fn incoming_cases() {
    use pob_core::EnemyHitInput::*;
    let base = energy_sample("MetaCastOnBlockPlayer", &["SparkPlayer"], 2);
    let mut mixed = configured(
        &base,
        "",
        "+550 to maximum Life\n+43% to Block Chance\n+123% to all Elemental Resistances\n+3400 to Armour\n32% additional Physical Damage Reduction",
    );
    mixed.set_enemy("Uber");
    mixed.set_incoming_category("Melee");
    let inputs = [
        TimeMs,
        CritChance,
        CritDamage,
        PhysicalOverwhelm,
        FirePen,
        ColdPen,
        LightningPen,
    ];
    for values in [
        Some([350, 40, 85, 15, 0, 30, 85]),
        Some([700, 0, 0, 0, 0, 0, 0]),
        None,
    ] {
        for (i, key) in inputs.into_iter().enumerate() {
            mixed.set_enemy_hit_override(key, values.map(|v| v[i]));
            assert_eq!(
                mixed.enemy_hit_override(key),
                values.map(|v| f64::from(v[i]))
            );
        }
        emit(&mixed);
    }
    for level in [1, 50, 85] {
        let mut b = Build::default();
        b.set_level(level);
        for enemy in ["None", "Boss", "Pinnacle", "Uber"] {
            b.set_enemy(enemy);
            emit(&b);
        }
    }
    for kind in Build::INCOMING_CATEGORIES {
        let config = r#"<Input name="enemySpeed" number="920"/><Input name="enemyCritChance" number="20"/><Input name="enemyCritDamage" number="80"/>"#;
        for mods in [
            "+4500 to maximum Life\n+1500 to Armour\n+400 to Evasion Rating\n+10% to Block Chance\n+40% to all Elemental Resistances",
            "+2000 to maximum Energy Shield\n+1000 to maximum Mana\n30% of Damage is taken from Mana before Life",
            "+600 to Runic Ward\n+150 to maximum Life",
        ] {
            let mut b = configured(&Build::default(), config, mods);
            b.set_level(85);
            b.set_incoming_category(kind);
            for (i, n) in [500, 250, 0, 0, 100].into_iter().enumerate() {
                b.set_incoming_damage(i, Some(n));
                assert_eq!(b.incoming_damage(i), Some(n));
            }
            emit(&b);
            b.set_incoming_damage(1, None);
            assert_eq!(b.incoming_damage(1), None);
        }
    }
}

fn ruthless_cases() {
    for (base, id) in [
        ("Forge Maul", "BoneshatterPlayer"),
        ("Wooden Club", "EarthquakePlayer"),
        ("Heavy Bow", "LightningArrowPlayer"),
        ("Gemini Crossbow", "GalvanicRoundsAmmoPlayer"),
        ("Razor Quarterstaff", "IceStrikePlayer"),
    ] {
        let mut b = attack(base, id, true);
        support(&mut b, "RuthlessSupportPlayer");
        b.include_in_full_dps(0, true);
        for mode in [true, false] {
            b.set_ruthless_max_hit(mode);
            assert_eq!(b.ruthless_max_hit(), mode);
            assert_eq!(b.calculate().linked_supports, Some(1), "{id}");
            emit(&b);
            if id == "BoneshatterPlayer" {
                let mut extra = b.clone();
                support(&mut extra, "SupportStunPlayerThree");
                emit(&extra);
            }
        }
    }
}
fn buildup_cases() {
    let mut mixed = attack("Wooden Club", "RollingSlamPlayer", true);
    unique_item(&mut mixed, "Bushwhack", "Boots");
    emit(&configured(&mixed, "", "Adds 100 to 200 Fire Damage"));
    for (id, supports) in [
        ("FrostboltPlayer", &["SupportFreezePlayer"][..]),
        ("SparkPlayer", &["SupportElectrocutePlayer"]),
        ("BoneCagePlayer", &["SupportPinPlayer"]),
        (
            "BoneshatterPlayer",
            &[
                "SupportPinPlayer",
                "SupportPinPlayerTwo",
                "SupportPinPlayerThree",
                "SupportBrinkPlayer",
                "SupportBrinkPlayerTwo",
                "SupportStunPlayer",
                "SupportStunPlayerTwo",
                "SupportStunPlayerThree",
            ],
        ),
        (
            "LightningArrowPlayer",
            &["SupportElectrocutePlayer", "SupportPinPlayerThree"],
        ),
    ] {
        let base = match id {
            "BoneshatterPlayer" => attack("Forge Maul", id, false),
            "LightningArrowPlayer" => attack("Heavy Bow", id, false),
            _ => {
                let mut b = Build::default();
                b.set_level(85);
                support_or_skill(&mut b, id, None);
                b
            }
        };
        for link in supports {
            let mut b = base.clone();
            support(&mut b, link);
            assert!(b.calculate().damage_summary().is_some(), "{id} {link}");
            emit(&b);
            emit(&configured(
                &b,
                r#"<Input name="enemyIsBoss" string="Boss" />"#,
                "Adds 5 to 18 Lightning Damage to Attacks\n35% increased Freeze Buildup\n26% increased Stun Buildup\n15% increased Electrocute Buildup\n22% increased Pin Buildup",
            ));
        }
    }
}

fn linked_cases() {
    for (id, links) in [
        (
            "FireballPlayer",
            &[
                "SupportFirePenetrationPlayerTwo",
                "SupportEfficiencyPlayer",
                "SupportEfficiencyPlayerTwo",
                "SupportIgniteDurationPlayer",
                "SupportIgniteDurationPlayerTwo",
                "SupportIgnitePlayer",
                "SupportIgnitePlayerTwo",
                "SupportIgnitePlayerThree",
                "SupportDeadlyIgnitesPlayer",
                "SupportDeadlyIgnitesPlayerTwo",
                "SupportDeadlyIgnitesPlayerThree",
                "SupportProjectileDecelerationPlayer",
                "SupportProjectileDecelerationPlayerTwo",
            ][..],
        ),
        (
            "SparkPlayer",
            &["SupportShockPlayer", "SupportLastingShockPlayer"][..],
        ),
        (
            "FrostboltPlayer",
            &["SupportElementalPenetrationPlayer"][..],
        ),
        (
            "LightningArrowPlayer",
            &[
                "SupportElementalArmamentPlayer",
                "SupportElementalArmamentPlayerTwo",
            ][..],
        ),
        (
            "ExplosiveGrenadePlayer",
            &[
                "SupportCooldownRecoveryPlayer",
                "SupportCooldownRecoveryPlayerTwo",
                "SupportPayloadPlayer",
                "SupportShortFusePlayer",
                "SupportShortFusePlayerTwo",
            ][..],
        ),
        (
            "PoisonBurstArrowPlayer",
            &["SupportEscalatingPoisonPlayer"][..],
        ),
        (
            "ContagionPlayer",
            &[
                "SupportAcrimonyPlayer",
                "SupportSwiftAfflictionPlayer",
                "SupportSwiftAfflictionPlayerTwo",
            ][..],
        ),
    ] {
        let base = match id {
            "LightningArrowPlayer" | "PoisonBurstArrowPlayer" => attack("Heavy Bow", id, false),
            "ExplosiveGrenadePlayer" => attack("Makeshift Crossbow", id, false),
            _ => {
                let mut b = Build::default();
                b.set_level(85);
                support_or_skill(&mut b, id, None);
                b
            }
        };
        for link in links {
            let mut b = base.clone();
            support(&mut b, link);
            assert!(b.calculate().damage_summary().is_some(), "{id} {link}");
            emit(&b);
            emit(&configured(
                &b,
                r#"<Input name="enemyIsBoss" string="Pinnacle" />"#,
                "36% increased Mana Cost Efficiency\n40% increased Cooldown Recovery Rate\n25% increased Duration of Ailments on Enemies",
            ));
        }
    }
}

fn support_cases() {
    let spell = |id: &str| {
        let mut b = Build::default();
        b.set_level(85);
        b.add_gem(game().gems.iter().find(|g| g.skill == id).unwrap(), None)
            .unwrap();
        b
    };
    for base in [
        spell("SparkPlayer"),
        attack("Heavy Bow", "LightningArrowPlayer", true),
    ] {
        for id in [
            "SupportAddedFireDamagePlayer",
            "SupportAddedColdDamagePlayer",
            "SupportAddedLightningDamagePlayer",
            "SupportAddedChaosDamagePlayer",
            "SupportBrutalityPlayer",
            "SupportBrutalityPlayerTwo",
            "SupportBrutalityPlayerThree",
            "SupportBloodMagicPlayer",
            "SupportPinpointCriticalPlayer",
            "SupportElementalPenetrationPlayer",
            "SupportLightningMasteryPlayer",
            "SupportChainPlayer",
            "SupportChainPlayerTwo",
            "SupportChainPlayerThree",
            "SupportPiercePlayer",
            "SupportPiercePlayerTwo",
            "SupportPiercePlayerThree",
            "SupportForkPlayer",
            "SupportRicochetPlayer",
            "SupportRicochetPlayerTwo",
            "SupportProjectileAccelerationPlayer",
        ] {
            let mut b = base.clone();
            support(&mut b, id);
            let s = b.calculate();
            assert!(s.spell.is_some() || s.attack.is_some(), "incompatible {id}");
            emit(&b);
        }
    }
    for (mut b, id) in [
        (spell("FireballPlayer"), "SupportLightningMasteryPlayer"),
        (spell("SparkPlayer"), "SupportLightningMasteryPlayer"),
        (spell("FireballPlayer"), "SupportFireMasteryPlayer"),
        (spell("IceNovaPlayer"), "SupportColdMasteryPlayer"),
        (spell("BoneCagePlayer"), "SupportPhysicalMasteryPlayer"),
        (spell("EssenceDrainPlayer"), "SupportChaosMasteryPlayer"),
        (spell("FireballPlayer"), "SupportConcentratedAreaPlayer"),
        (spell("IceNovaPlayer"), "SupportConcentratedAreaPlayer"),
        (spell("IceNovaPlayer"), "SupportMagnifiedAreaPlayer"),
        (spell("IceNovaPlayer"), "SupportMagnifiedAreaPlayerTwo"),
        (spell("SparkPlayer"), "SupportWildshardsPlayer"),
        (spell("SparkPlayer"), "SupportWildshardsPlayerTwo"),
        (spell("BoneCagePlayer"), "SupportHeftPlayer"),
        (
            attack("Forge Maul", "BoneshatterPlayer", true),
            "SupportHeftPlayer",
        ),
        (
            attack("Heavy Bow", "LightningArrowPlayer", true),
            "SupportRapidAttacksPlayerThree",
        ),
        (
            attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
            "SupportBloodMagicPlayer",
        ),
        (
            attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
            "SupportLightningMasteryPlayer",
        ),
        (
            attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
            "SupportAddedColdDamagePlayer",
        ),
    ] {
        support(&mut b, id);
        emit(&b);
    }
    // Older or edited builds can store quality on the support itself.
    for (mut b, id) in [
        (spell("SparkPlayer"), "SupportRapidCastingPlayer"),
        (
            attack("Heavy Bow", "LightningArrowPlayer", true),
            "SupportRapidAttacksPlayerThree",
        ),
        (crossbow_sample(), "SupportAddedColdDamagePlayer"),
        (
            minion_sample("RaiseZombiePlayer", 18, 0),
            "SupportMinionMeleeSplashPlayerTwo",
        ),
    ] {
        support(&mut b, id);
        b.include_in_full_dps(0, true);
        let expected = stat_fields(&b, b.calculate());
        let j = b.skills()[0].gems.len() - 1;
        let mut gem = b.skills()[0].gems[j].clone();
        gem.quality = 20;
        b.update_gem(0, j, &gem);
        let saved = Build::import(&b.code()).unwrap();
        assert_eq!(saved.skills()[0].gems[j].quality, 20);
        assert!(
            expected == stat_fields(&saved, saved.calculate()),
            "unexpected quality effect from {id}"
        );
        emit(&saved);
    }
}

fn cost_cases() {
    for mut b in [
        attack("Wooden Club", "RollingSlamPlayer", true),
        attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
    ] {
        b.set_level(85);
        unique_item(&mut b, "Mind of the Council", "Helmet");
        unique_item(&mut b, "Bursting Decay", "Ring 1");
        emit(&b);
        emit(&configured(
            &b,
            "",
            "+1001 to maximum Life\n+243 to maximum Mana\n15% increased maximum Mana\nAttacks have added Chaos damage equal to 3% of maximum Life\n15% increased Mana Cost Efficiency",
        ));
    }
    let mut b = Build::default();
    b.add_gem(
        game()
            .gems
            .iter()
            .find(|g| g.skill == "BallLightningPlayer")
            .unwrap(),
        None,
    )
    .unwrap();
    let mut gem = b.skills()[0].gems[0].clone();
    gem.level = 1;
    b.update_gem(0, 0, &gem);
    for base in [
        b,
        attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", false),
        attack("Heavy Bow", "LightningArrowPlayer", false),
        minion_sample("RaiseZombiePlayer", 18, 0),
        minion_sample("SummonSkeletalWarriorsPlayer", 18, 0),
    ] {
        for change in [
            "Skills gain a Base Life Cost equal to Base Mana Cost",
            "Skills Cost Life instead of 15% of Mana Cost",
            "Skill Mana Costs Converted to Life Costs",
            "Skills Cost Life instead of Mana",
        ] {
            for flat in [
                "+4 to Total Mana Cost",
                "Non-Channelling Skills have -7 to Total Mana Cost",
                "17% increased Mana Cost Efficiency\n12% increased Life Cost of Skills",
            ] {
                emit(&configured(&base, "", &format!("{change}\n{flat}")));
            }
        }
    }
}

fn level_cases() {
    for id in [
        "SparkPlayer",
        "FireballPlayer",
        "BoneCagePlayer",
        "EssenceDrainPlayer",
    ] {
        let mut b = Build::default();
        b.add_gem(game().gems.iter().find(|g| g.skill == id).unwrap(), None)
            .unwrap();
        for custom in [
            "+2 to Level of all Spell Skills\n+3 to Level of all Lightning Spell Skills",
            "+2 to Level of all Elemental Skills\n+1 to Level of all Projectile Skills",
            "+1 to Level of all Skills with an Intelligence requirement\n+2 to Level of all Chaos Skills",
            "+1 to Level of all Skills\n+1 to Level of all Physical Spell Skills",
            "-2 to Level of all Skills",
        ] {
            emit(&configured(&b, "", custom));
        }
    }
    for (weapon, id) in [
        ("Heavy Bow", "LightningArrowPlayer"),
        ("Forge Maul", "BoneshatterPlayer"),
        ("Gemini Crossbow", "GalvanicRoundsAmmoPlayer"),
        ("Makeshift Crossbow", "ExplosiveGrenadePlayer"),
    ] {
        let b = attack(weapon, id, false);
        for custom in [
            "+2 to Level of all Attack Skills",
            "+1 to Level of all Melee Skills\n+2 to Level of all Projectile Skills",
            "+2 to Level of all Skills",
        ] {
            emit(&configured(&b, "", custom));
        }
    }
}

fn quality_cases() {
    let mut wind = weapon_action_sample("GaleStrikePlayer", true);
    let mut gem = wind.skills()[0].gems[0].clone();
    gem.quality = 20;
    wind.update_gem(0, 0, &gem);
    for distance in [10, 15, 27, 40, 70] {
        wind.set_enemy_distance(distance);
        assert!(wind.calculate().attack.is_some());
        emit(&wind);
    }
    let mut solar = stage_sample("SolarOrbPlayer", 1, 20);
    for condition in ["EnemyBurning", "EnemyIgnited"] {
        solar.set_condition(condition, true);
        assert!(solar.calculate().spell.is_some());
        emit(&solar);
        solar.set_condition(condition, false);
    }
    let mut blast = weapon_action_sample("MoltenBlastPlayer", true);
    for element in [
        "EnemyFireExposure",
        "EnemyLightningExposure",
        "EnemyColdExposure",
    ] {
        blast.set_condition(element, true);
    }
    for quality in [0, 1, 20] {
        let mut g = blast.skills()[0].gems[0].clone();
        g.quality = quality;
        blast.update_gem(0, 0, &g);
        assert!(blast.calculate().attack.is_some());
        emit(&blast);
    }
    for (weapon, id) in [
        ("Roaring Talisman", "MoltenCrashPlayer"),
        ("Shortsword", "SandblastPlayer"),
        ("", "HisFoulEmergencePlayer"),
        ("", "ReapPlayer"),
        ("", "TriggeredSandDiskBloodGroundPlayer"),
        ("", "ArohonguiBloodMoonPlayer"),
        ("", "BoneCagePlayer"),
        ("", "ContagionPlayer"),
        ("", "DetonateLivingPlayer"),
        ("", "EntanglePlayer"),
        ("", "ExsanguinatePlayer"),
        ("", "GeyserPlayer"),
        ("", "GrimPillarsPlayer"),
        ("", "HisWinnowingFlamePlayer"),
        ("", "IncineratePlayer"),
        ("", "LightningWarpPlayer"),
        ("", "PowerSiphonPlayer"),
        ("", "ProfaneRitualPlayer"),
        ("", "ShardOfWinterPlayer"),
        ("", "SnapPlayer"),
        ("", "SoulExtractionPlayer"),
        ("Forge Maul", "ArmourBreakerPlayer"),
        ("Heavy Bow", "BlazingVortexPlayer"),
        ("Hardwood Spear", "CullTheWeakPlayer"),
        ("Hardwood Spear", "DisengagePlayer"),
        ("Forge Maul", "EarthquakePlayer"),
        ("Hardwood Spear", "FangsOfFrostPlayer"),
        ("Heavy Bow", "FreezingSalvoPlayer"),
        ("Razor Quarterstaff", "FrozenLocusPlayer"),
        ("Heavy Bow", "IceShotPlayer"),
        ("Heavy Bow", "LightningRodPlayer"),
        ("Heavy Bow", "PoisonBurstArrowPlayer"),
        ("Heavy Bow", "RainOfArrowsPlayer"),
        ("Hardwood Spear", "RapidAssaultPlayer"),
        ("Razor Quarterstaff", "SiphoningStrikePlayer"),
        ("Hardwood Spear", "SpearOfSolarisPlayer"),
        ("Hardwood Spear", "SpearfieldPlayer"),
        ("Hardwood Spear", "StormLancePlayer"),
        ("Heavy Bow", "StormcallerArrowPlayer"),
        ("Razor Quarterstaff", "TempestFlurryPlayer"),
        ("Hardwood Spear", "ThunderousLeapPlayer"),
        ("Heavy Bow", "ToxicGrowthPlayer"),
        ("Hardwood Spear", "TwisterPlayer"),
        ("Razor Quarterstaff", "WhirlingAssaultPlayer"),
        ("Hardwood Spear", "WindSerpentsFuryPlayer"),
        ("", "SparkPlayer"),
        ("", "FireballPlayer"),
        ("", "FrostWallPlayer"),
        ("", "LightningConduitPlayer"),
        ("", "LivingBombPlayer"),
        ("", "ArcPlayer"),
        ("Heavy Bow", "LightningArrowPlayer"),
        ("Heavy Bow", "ShockchainArrowPlayer"),
        ("Heavy Bow", "ElectrocutingArrowPlayer"),
        ("Forge Maul", "BoneshatterPlayer"),
        ("Razor Quarterstaff", "FlickerStrikePlayer"),
        ("Razor Quarterstaff", "IceStrikePlayer"),
        ("Razor Quarterstaff", "GlacialCascadePlayer"),
        ("Razor Quarterstaff", "WaveOfFrostPlayer"),
        ("Hardwood Spear", "PrimalStrikesPlayer"),
        ("Hardwood Spear", "ExplosiveSpearPlayer"),
        ("Makeshift Crossbow", "ExplosiveGrenadePlayer"),
        ("Makeshift Crossbow", "OilGrenadePlayer"),
        ("Gemini Crossbow", "FlashGrenadePlayer"),
        ("Gemini Crossbow", "ToxicGrenadePlayer"),
        ("Gemini Crossbow", "ClusterGrenadePlayer"),
        ("Gemini Crossbow", "ShockGrenadePlayer"),
        ("Gemini Crossbow", "ExplosiveShotAmmoPlayer"),
    ] {
        let mut b = if weapon.is_empty() {
            let mut b = Build::default();
            b.add_gem(game().gems.iter().find(|g| g.skill == id).unwrap(), None)
                .unwrap();
            b
        } else {
            attack(weapon, id, true)
        };
        let mut gem = b.skills()[0].gems[0].clone();
        for quality in [7, 20] {
            gem.quality = quality;
            b.update_gem(0, 0, &gem);
            let s = b.calculate();
            assert!(
                s.attack.is_some() || s.spell.is_some(),
                "unsupported quality for {id}"
            );
            emit(&b);
        }
    }
}

fn ailment_cases() {
    for mut b in [
        stage_sample("BoneCagePlayer", 1, 0),
        attack("Wooden Club", "RollingSlamPlayer", true),
    ] {
        b.set_level(85);
        add_decay_gem(&mut b, "PlagueBearerPlayer", 20, None);
        let mut gem = b.skills()[1].gems[0].clone();
        gem.quality = 20;
        b.update_gem(1, 0, &gem);
        b.select_skill(0);
        b.include_in_full_dps(0, true);
        let mut b = configured(
            &b,
            "",
            "100% chance to Poison on Hit\n100% chance to inflict Bleeding on Hit\nTargets can be affected by +2 of your Poisons at the same time",
        );
        b.plan = ascendancy("Gemling Legionnaire");
        emit(&b);
        b.plan.toggle(14429, 1).unwrap();
        for count in [0, 1, 2, 3] {
            b.set_enemy_ailment_stacks("Poison", count);
            emit(&b);
            emit(&configured(&b, "", "25% increased Buff Effect"));
        }
        b.set_enemy_ailment_stacks("Poison", 0);
        b.set_condition("EnemyPoisoned", true);
        emit(&b);
        add_decay_gem(&mut b, "SupportDiallasDesirePlayer", 1, Some(1));
        b.select_skill(0);
        emit(&b);
        b.set_group_enabled(1, false);
        emit(&b);
    }
    for (b, kind) in [
        (stage_sample("BoneCagePlayer", 1, 0), "Spells"),
        (
            attack("Wooden Club", "MeleeMaceMacePlayer", true),
            "Attacks",
        ),
    ] {
        let source = configured(
            &b,
            "",
            &format!(
                "Adds 3 to 5 Fire Damage to {kind}\nAdds 7 to 11 Cold Damage to {kind}\nAdds 8 to 13 Lightning Damage to {kind}\nAdds 9 to 17 Chaos Damage to {kind}\n100% chance to Poison on Hit\n100% chance to inflict Bleeding on Hit"
            ),
        );
        for extra in [
            "Cold Damage also Contributes to Bleeding Magnitude\nFire Damage can Poison",
            "Elemental Damage also Contributes to Bleeding Magnitude\nYour Cold Damage can Poison",
            "Chaos Damage also Contributes to Bleeding Magnitude\nLightning Damage can Poison",
            "All Damage can Ignite\nAll Damage can Bleed\nAll Damage can Poison",
        ] {
            emit(&configured(&source, "", extra));
        }
    }
    let critical = "50% chance to Cause Poison on Critical Hit\n50% chance to inflict Bleeding on Critical Hit\n38% chance to inflict Bleeding on Critical Hit with Spells\n35% increased Magnitude of Poison you inflict with Critical Hits\n30% increased Magnitude of Bleeding you inflict with Critical Hits\n15% increased Magnitude of Damaging Ailments you inflict with Critical Hits";
    for b in [
        stage_sample("BoneCagePlayer", 1, 0),
        attack("Wooden Club", "RollingSlamPlayer", true),
    ] {
        for bonus in [
            "+22% to Critical Hit Chance",
            "Never deal Critical Hits",
            "Critical Hits Poison the enemy",
        ] {
            emit(&configured(
                &b,
                "",
                &format!(
                    "{critical}\n20% chance to Poison on Hit\n30% chance to inflict Bleeding on Hit\n{bonus}"
                ),
            ));
        }
    }
    for base in [
        stage_sample("SparkPlayer", 1, 0),
        attack("Wooden Club", "MeleeMaceMacePlayer", true),
    ] {
        for id in ["SupportKnockbackPlayer", "SupportArmsLengthPlayer"] {
            let mut b = base.clone();
            support(&mut b, id);
            emit(&b);
            for extra in [
                "",
                "\n25% increased Knockback Distance",
                "\nKnockback direction is reversed",
            ] {
                emit(&configured(
                    &b,
                    "",
                    &format!("Knocks Enemies Back on Hit{extra}"),
                ));
            }
        }
    }
    let mut dual = attack("Wooden Club", "MeleeMaceMacePlayer", true);
    dual.include_in_full_dps(0, true);
    // Check the two hands independently. The weapons have different
    // local bonuses, so copying the main hand would change the totals.
    let mixed = configured(
        &dual,
        "",
        "Adds 7 to 11 Cold Damage to Attacks\nAdds 8 to 13 Lightning Damage to Attacks\nAdds 9 to 17 Chaos Damage to Attacks\n100% chance to Poison on Hit\nBifurcates Critical Hits",
    );
    emit(&mixed);
    let all = configured(
        &mixed,
        "",
        "All Damage from Hits Contributes to Poison Magnitude\nYour Cold Damage can Ignite\nYour Lightning Damage can Ignite\nYour Chaos Damage can Ignite",
    );
    emit(&all);
    for extra in [
        "",
        "\nTargets can be affected by +2 of your Poisons at the same time",
    ] {
        let b = configured(
            &dual,
            "",
            &format!("70% chance to Poison on Hit\n30% chance to inflict Bleeding{extra}"),
        );
        assert!(b.calculate().attack.unwrap().off.is_some());
        emit(&b);
    }
    for b in [
        stage_sample("SparkPlayer", 1, 0),
        attack("Forge Maul", "BoneshatterPlayer", true),
    ] {
        for reduction in [75, 100] {
            let b = configured(
                &b,
                "",
                &format!(
                    "{reduction}% reduced Enemy Stun Threshold\n20% increased Stun Duration\nStuns from Critical Hits have 50% increased Duration\n25% chance to double Stun Duration"
                ),
            );
            emit(&b);
        }
    }
    for id in ["SparkPlayer", "FrostboltPlayer"] {
        let base = stage_sample(id, 1, 0);
        let b = configured(
            &base,
            r#"<Input name="enemyLevel" number="1"/>"#,
            "10% increased Duration of Ignite, Shock and Chill on Enemies\n10% increased Duration of Elemental Ailments on Enemies\nYou deal no Damage over Time",
        );
        emit(&b);
    }
    for id in ["SparkPlayer", "FireballPlayer", "FirestormPlayer"] {
        let mut b = Build::default();
        b.set_level(85);
        b.add_gem(game().gems.iter().find(|g| g.skill == id).unwrap(), None)
            .unwrap();
        for (inputs, custom) in [
            (r#"<Input name="enemyLightningResist" number="0"/>"#, ""),
            (r#"<Input name="enemyLightningResist" number="50"/>"#, ""),
            ("", "Never deal Critical Hits"),
            ("", "Never deal Critical Hits\n100% more Cast Speed"),
            (r#"<Input name="ailmentMode" string="CRIT"/>"#, ""),
            (
                "",
                "100% increased Flammability Magnitude\n50% increased chance to Shock\n10% increased Ignite Duration",
            ),
            (
                r#"<Input name="enemyLevel" number="1"/>"#,
                "Adds 20 to 40 Lightning Damage to Spells",
            ),
        ] {
            emit(&configured(&b, inputs, custom));
        }
    }
}

fn scaling_cases() {
    let mut hazard = attack("Gemini Crossbow", "ExplosiveGrenadePlayer", true);
    for triggered in [0, 2, 3, 5, 10] {
        hazard.set_skill_counter("multiplierHazardsTriggeredPast8s", triggered);
        emit(&configured(
            &hazard,
            "",
            "Regenerate 10 Life per second\nRegenerate 100 Mana per second\n10% increased Damage for each Hazard triggered in the last 8 seconds, up to 50%\n10% increased Life Regeneration rate per Hazard Triggered in the past 8 seconds, up to 30%\n10% increased Mana Regeneration rate per Hazard Triggered in the past 8 seconds, up to 30%",
        ));
    }
    let mut minions = attack("Heavy Bow", "LightningArrowPlayer", false);
    let presence = "Regenerate 10 Life per second\nRegenerate 10 Mana per second\n5% increased Attack Damage for each Minion in your Presence, up to a maximum of 80%\n5% increased Life and Mana Regeneration Rate for each Minion in your Presence, up to a maximum of 40%";
    emit(&configured(&minions, "", presence));
    add_decay_gem(&mut minions, "SummonSkeletalWarriorsPlayer", 20, None);
    minions.set_group_count(1, 3);
    minions.select_skill(0);
    for n in [None, Some(8), Some(12), Some(18)] {
        minions.set_minions_in_presence(n);
        emit(&configured(&minions, "", presence));
    }

    let mut mixed = attack("Wooden Club", "BoneshatterPlayer", true);
    mixed.set_level(85);
    let gains = "+1 to Evasion Rating per 1 Item Armour on Equipped Gloves\n+1 to Evasion Rating per 1 Item Energy Shield on Equipped Helmet\n+1 to Maximum Energy Shield per 12 Item Evasion on Equipped Body Armour\n+1 to Maximum Energy Shield per 8 Item Armour on Equipped Helmet\n+2 to Armour per 1 Item Energy Shield on Equipped Boots\n+1 to Spirit for every 20 Evasion Rating on Equipped Body Armour\n+1 to Spirit for every 8 Item Energy Shield on Equipped Body Armour\n4% increased Attack Damage per 75 Item Armour and Evasion on Equipped Shield";
    emit(&configured(&mixed, "", gains));
    for (slot, base, stats) in [
        (
            "Helmet",
            "Felt Cap",
            "+79 to Armour\n+23 to maximum Energy Shield",
        ),
        ("Gloves", "Stocky Mitts", "+62 to Armour"),
        ("Boots", "Rough Greaves", "+31 to maximum Energy Shield"),
        (
            "Body Armour",
            "Steel Plate",
            "+239 to Evasion Rating\n+95 to maximum Energy Shield",
        ),
        (
            "Weapon 2",
            "Splintered Tower Shield",
            "+46 to Armour\n+69 to Evasion Rating",
        ),
    ] {
        let item = mixed
            .add_item(&format!(
                "Rarity: RARE\nMixed Test\n{base}\nImplicits: 0\n{stats}"
            ))
            .unwrap();
        mixed.equip(&item, Some(slot));
        emit(&configured(&mixed, "", gains));
    }
    emit(&configured(
        &mixed,
        "",
        &format!(
            "{gains}\nIron Reflexes\n120% increased Armour\n50% increased maximum Energy Shield\n+430 to Evasion Rating"
        ),
    ));

    for gain in [
        "Gain additional Stun Threshold equal to 30% of Item Armour on Equipped Armour Items",
        "Gain additional maximum Life equal to 23% of the Item Energy Shield on Equipped Body Armour",
        "Gain Energy Shield from Equipped Body Armour as extra maximum Life",
    ] {
        emit(&configured(
            &mixed,
            "",
            &format!(
                "{gain}\n80% increased Armour\n100% increased maximum Energy Shield\n+470 to maximum Energy Shield"
            ),
        ));
    }
    let mut hybrid = attack("Forge Maul", "BoneshatterPlayer", true);
    hybrid.set_level(82);
    let bonus = "2% increased Damage per 5 of your lowest Attribute\n1% increased Attack Damage per 200 of the lowest of Armour and Evasion Rating\nGain Stun Threshold equal to the lowest of Evasion and Armour on your Helmet\nGain Ailment Threshold equal to the lowest of Evasion and Armour on your Boots";
    emit(&configured(&hybrid, "", bonus));
    for (slot, base, armour, evasion) in [
        ("Helmet", "Felt Cap", 135, 74),
        ("Boots", "Rough Greaves", 33, 183),
    ] {
        let raw = format!(
            "Rarity: RARE\nHybrid Test\n{base}\nImplicits: 0\n+{armour} to Armour\n+{evasion} to Evasion Rating"
        );
        let item = hybrid.add_item(&raw).unwrap();
        hybrid.equip(&item, Some(slot));
    }
    for extra in [
        "+202 to Armour\n+2300 to Evasion Rating\n+54 to Strength\n+19 to Dexterity\n+53 to Intelligence",
        "+1900 to Armour\n+560 to Evasion Rating\n+12 to Strength\n+113 to Dexterity\n+47 to Intelligence\n100% increased Armour\n80% increased Evasion Rating",
        "Iron Reflexes\n+1900 to Armour\n+560 to Evasion Rating",
    ] {
        emit(&configured(&hybrid, "", &format!("{bonus}\n{extra}")));
    }
    emit(&configured(
        &stage_sample("BoneCagePlayer", 1, 0),
        "",
        &format!("{bonus}\n+1200 to Armour\n+800 to Evasion Rating\n+43 to all Attributes"),
    ));
    for skill in ["LeapSlamPlayer", "BoneshatterPlayer"] {
        emit(&configured(
            &attack("Forge Maul", skill, true),
            "",
            "Movement Skills Cost no Mana\n15% increased Attack Speed with Movement Skills\n20% increased Damage with Movement Skills",
        ));
    }
    // Restrictions follow the action's skill types, even with added
    // damage of another element or a different action selected.
    let lightning = "5% increased Attack and Cast Speed with Lightning Skills\n4% increased Cast Speed with Lightning Skills\n16% increased Critical Hit Chance with Lightning Skills\n+17% to Critical Damage Bonus with Lightning Skills";
    for b in [
        stage_sample("ArcPlayer", 1, 0),
        attack("Heavy Bow", "LightningArrowPlayer", false),
        stage_sample("FireballPlayer", 1, 0),
    ] {
        emit(&configured(
            &b,
            "",
            &format!("{lightning}\nAdds 1 to 30 Lightning Damage"),
        ));
    }
    for (id, mods) in [
        (
            "CometPlayer",
            "16% increased Critical Hit Chance with Cold Skills\n+17% to Critical Damage Bonus with Cold Skills",
        ),
        (
            "FireballPlayer",
            "16% increased Critical Hit Chance with Fire Skills\n+17% to Critical Damage Bonus with Fire Skills",
        ),
        (
            "EssenceDrainPlayer",
            "14% increased Critical Hit Chance with Chaos Skills\n4% increased Cast Speed with Chaos Skills",
        ),
    ] {
        emit(&configured(&stage_sample(id, 1, 0), "", mods));
    }
    let b = attack("Makeshift Crossbow", "ExplosiveShotAmmoPlayer", false);
    for dex in [4, 5, 24, 25, 224, 225, 400] {
        emit(&configured(
            &b,
            "",
            &format!(
                "+{dex} to Dexterity\n+105 to Strength\n+51 to Intelligence\n+1 Life per 4 Dexterity\n+1 Mana per 4 Strength\n+4 Accuracy Rating per 2 Intelligence\n1% increased Attack Speed per 20 Dexterity, up to a maximum of 12%"
            ),
        ));
    }
    let custom = "+1 to Maximum Power Charges\n+1 to Minimum Frenzy Charges\n+500 to Armour per Endurance Charge\n+4% to Chaos Resistance per Endurance Charge\n20% increased Armour if you've consumed an Endurance Charge in the past 8 seconds\n15% increased Damage if you've consumed a Frenzy Charge in the past 8 seconds\n20% increased Critical Damage Bonus if you've consumed a Power Charge in the past 8 seconds\n1% increased Movement Speed per Frenzy Charge\n10% increased Endurance Charge Duration";
    for min in [0, 3, 4] {
        let mut build = configured(
            &b,
            "",
            &format!("{custom}\n+{min} to Minimum Endurance Charges"),
        );
        emit(&build);
        for count in [None, Some(1), Some(2)] {
            for i in 0..3 {
                build.set_charges(i, true, count);
            }
            emit(&build);
        }
    }
}

fn damage_cases() {
    for id in [
        "BoneCagePlayer",
        "CoilingBoltsPlayer",
        "CometPlayer",
        "EmberFusilladePlayer",
        "EssenceDrainPlayer",
        "FirestormPlayer",
        "FrostBombPlayer",
        "FrostDartsPlayer",
        "FrostWallPlayer",
        "HexblastPlayer",
        "LightningConduitPlayer",
        "LightningWarpPlayer",
        "LivingBombPlayer",
        "OrbOfStormsPlayer",
        "SnapPlayer",
        "SolarOrbPlayer",
        "UnearthPlayer",
        "CrushingEarthPlayer",
        "EntanglePlayer",
        "ThrashingVinesPlayer",
        "ThunderstormPlayer",
        "VolcanoPlayer",
    ] {
        let mut b = Build::default();
        b.add_gem(game().gems.iter().find(|g| g.skill == id).unwrap(), None)
            .unwrap();
        assert!(b.calculate().spell.is_some(), "{id}");
        emit(&b);
        let mut gem = b.skills()[0].gems[0].clone();
        gem.level = 1;
        b.update_gem(0, 0, &gem);
        b.set_level(65);
        emit(&configured(
            &b,
            r#"<Input name="enemyIsBoss" string="Boss"/>"#,
            "20% increased Spell Damage\n25% increased Cast Speed\n20% increased Cooldown Recovery Rate\n15% increased Area Damage\n40% increased Critical Hit Chance for Spells",
        ));
    }
    let mut fireball = Build::default();
    fireball
        .add_gem(
            game()
                .gems
                .iter()
                .find(|g| g.skill == "FireballPlayer")
                .unwrap(),
            None,
        )
        .unwrap();
    for custom in [
        "Adds 2 to 23 Physical Damage to Spells\n25% of Physical Damage Converted to Cold Damage",
        "Adds 103 to 204 Physical Damage to Spells\n40% of Physical Damage Converted to Lightning Damage\n40% of Physical Damage Converted to Cold Damage\n40% of Physical Damage Converted to Fire Damage",
        "60% of Fire Damage Converted to Cold Damage\nGain 10% of Damage as Extra Chaos Damage\n15% increased Cold Damage",
        "Adds 5 to 10 Chaos Damage to Spells\nAdds 9 to 31 Lightning Damage to Spells\nGain 10% of Damage as Extra Cold Damage with Spells",
    ] {
        emit(&configured(&fireball, "", custom));
    }
    for custom in [
        "50% of Physical Damage Converted to Fire Damage\n100% of Lightning Damage Converted to Cold Damage\nGain 10% of Physical Damage as Extra Fire Damage",
        "Adds 5 to 40 Lightning Damage to Attacks\nAttacks Gain 10% of Damage as Extra Fire Damage\n30% increased Fire Damage",
    ] {
        emit(&configured(
            &attack("Heavy Bow", "LightningArrowPlayer", false),
            "",
            custom,
        ));
    }
}
fn es_costs() {
    let mut cases = vec![
        attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
        attack("Warmonger Bow", "LightningArrowPlayer", true),
        attack("Razor Quarterstaff", "IceStrikePlayer", false),
    ];
    for (skill, part) in [
        ("BallLightningPlayer", 1),
        ("FireballPlayer", 1),
        ("IncineratePlayer", 1),
        ("FlameWallPlayer", 1),
        ("EssenceDrainPlayer", 1),
        ("EssenceDrainPlayer", 2),
        ("ContagionPlayer", 1),
        ("ManaTempestPlayer", 1),
    ] {
        let mut b = Build::default();
        b.set_level(85);
        add_decay_gem(&mut b, skill, 20, None);
        if part > 1 {
            b.set_skill_part(0, part);
        }
        cases.push(b);
    }
    for b in cases {
        for change in [
            "",
            "50% increased Mana Cost Efficiency\n+4 to Total Mana Cost",
            "25% increased Cost Efficiency\n25% increased Energy Shield Cost Efficiency",
            "Skills Cost Life instead of 35% of Mana Cost",
            "Skills Cost Life instead of Mana",
        ] {
            emit(&configured(
                &b,
                "",
                format!(
                    "Skills gain a base Energy Shield Cost equal to 65% of base Mana Cost\n{change}"
                )
                .trim(),
            ));
        }
        let id = &b.skills()[0].gems[0].skill;
        let gem = game()
            .gems
            .iter()
            .find(|g| g.skill == "SupportDerangePlayer")
            .unwrap();
        if game().supports_hit(gem, Some(id)) {
            let mut linked = b.clone();
            support(&mut linked, "SupportDerangePlayer");
            for change in [
                "",
                "50% increased Mana Cost Efficiency",
                "35% increased Energy Shield Cost Efficiency",
                "Skills Cost Life instead of Mana",
            ] {
                emit(&configured(&linked, "", change));
            }
        }
    }
}
fn effect_links() {
    for base in [
        attack("Warmonger Bow", "LightningArrowPlayer", true),
        attack("Forge Maul", "LeapSlamPlayer", false),
        attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", false),
    ] {
        for link in [
            "SupportOpenWoundPlayer",
            "SupportOpenWoundPlayerTwo",
            "SupportHeightenedAccuracyPlayer",
            "SupportHeightenedAccuracyPlayerTwo",
        ] {
            let mut b = configured(
                &base,
                "",
                "100% chance to inflict Bleeding\n25% increased Accuracy Rating",
            );
            support(&mut b, link);
            b.include_in_full_dps(0, true);
            for distance in [1., 25., 100.5] {
                b.set_enemy_distance(distance);
                b.set_condition("EnemyFullLife", distance > 10.);
                b.set_condition("EnemyBleeding", distance < 10.);
                emit(&b);
            }
        }
    }
    for link in ["SupportOverchargeTwoPlayer", "SupportOverchargePlayer"] {
        let mut spark = Build::default();
        spark.set_level(85);
        add_decay_gem(&mut spark, "SparkPlayer", 20, None);
        for mut b in [spark, attack("Warmonger Bow", "LightningArrowPlayer", true)] {
            support(&mut b, link);
            for n in [0, 1, 20, 70] {
                b.set_enemy_shock(n);
                emit(&b);
            }
        }
    }
    for skill in ["FrostboltPlayer", "CometPlayer"] {
        let mut b = Build::default();
        b.set_level(85);
        add_decay_gem(&mut b, skill, 20, None);
        support(&mut b, "SupportLastingFrostPlayer");
        add_decay_gem(&mut b, "MetaCastOnElementalAilmentPlayer", 20, None);
        add_decay_gem(&mut b, "SparkPlayer", 20, Some(1));
        b.select_skill(1);
        b.set_meta_spell(1, 2);
        b.set_monster_power(20.);
        for level in [1, 50, 80] {
            emit(&configured(
                &b,
                &format!(r#"<Input name="enemyLevel" number="{level}"/>"#),
                "300% increased Freeze Buildup",
            ));
        }
    }
}
fn conditional_recovery_and_damage_cases() {
    let mut recovery = attack_sample();
    recovery.plan.toggle(40213, 1).unwrap();
    for mode in ["MIN", "MAX", "AVERAGE"] {
        recovery.set_resource_gain_mode(mode);
        assert_eq!(
            Build::import(&recovery.xml()).unwrap().resource_gain_mode(),
            mode
        );
        emit(&recovery);
    }
    let mut shot = attack("Heavy Bow", "LightningArrowPlayer", true);
    support(&mut shot, "SupportCommiseratePlayer");
    let shot = configured(
        &shot,
        "",
        "Adds 15 to 120 Cold Damage to Attacks\n60% chance to Poison on Hit\n40% chance to inflict Bleeding",
    );
    for base in [shot, {
        let mut spell = stage_sample("FrostboltPlayer", 1, 0);
        support(&mut spell, "SupportCommiseratePlayer");
        spell
    }] {
        for condition in [
            "Bleeding", "Ignited", "Poisoned", "Chilled", "Shocked", "Frozen",
        ] {
            let mut b = base.clone();
            b.set_condition(condition, true);
            emit(&b);
            if condition == "Chilled" {
                b.set_skill_counter("conditionChilledEffect", 20);
                for extra in [
                    "50% reduced Slowing Potency of Debuffs on You",
                    "The Effect of Chill on you is reversed",
                ] {
                    emit(&configured(&b, "", extra));
                }
                b.set_enemy_chill(30);
                emit(&b);
            } else if condition == "Shocked" {
                b.set_enemy_shock(20);
                emit(&b);
            }
        }
    }
    let mut spell = Build::default();
    add_decay_gem(&mut spell, "BoneCagePlayer", 20, None);
    for base in [attack("Forge Maul", "LeapSlamPlayer", true), spell] {
        for link in [
            "SupportTacatisIrePlayer",
            "SupportEnergyShieldOnShockKillPlayer",
        ] {
            let mut b = configured(
                &base,
                "",
                "+513 to maximum Energy Shield\nGain 5 Rage on Melee Hit\n100% chance to Poison on Hit",
            );
            b.set_level(85);
            support(&mut b, link);
            for (shock, rage) in [(0, 0), (20, 0), (0, 15), (20, 30)] {
                b.set_enemy_shock(shock);
                b.set_rage(rage);
                let stats = b.calculate();
                assert_eq!(stats.linked_supports, Some(1), "{link} {:?}", stats.omitted);
                emit(&b);
            }
        }
    }
    for skill in ["ContagionPlayer", "EssenceDrainPlayer"] {
        let mut b = Build::default();
        add_decay_gem(&mut b, skill, 20, None);
        support(&mut b, "SupportIntenseAgonyPlayer");
        for dot in [false, true] {
            if skill == "EssenceDrainPlayer" {
                b.set_dot_part(0, dot);
            } else if dot {
                continue;
            }
            for full in [false, true] {
                b.set_condition("EnemyFullLife", full);
                let stats = b.calculate();
                assert_eq!(
                    stats.linked_supports,
                    Some(1),
                    "{skill} {:?}",
                    stats.omitted
                );
                emit(&b);
            }
        }
    }
    for skill in ["BoneshatterPlayer", "LeapSlamPlayer"] {
        let mut b = attack("Forge Maul", skill, true);
        support(&mut b, "SupportUnerringPowerPlayer");
        for empowered in [false, true] {
            b.set_condition("Empowered", empowered);
            let stats = b.calculate();
            assert_eq!(
                stats.linked_supports,
                Some(1),
                "{skill} {:?}",
                stats.omitted
            );
            emit(&b);
        }
    }
}
fn crystal_cases() {
    for (level, quality) in [(1, 0), (20, 0), (20, 20)] {
        let mut zenith = Build::default();
        zenith.set_level(85);
        add_decay_gem(&mut zenith, "MidnightStarPlayer", level, None);
        let mut gem = zenith.skills()[0].gems[0].clone();
        gem.quality = quality;
        zenith.update_gem(0, 0, &gem);
        zenith.include_in_full_dps(0, true);
        for part in [1, 2] {
            zenith.set_skill_part(0, part);
            let stats = zenith.calculate();
            assert_eq!(
                stats.spell.as_ref().expect("Midnight Zenith").average_hit > 0.,
                part == 2
            );
            emit(&zenith);
            emit(&configured(
                &zenith,
                "",
                "40% increased Ice Crystal Life\n30% increased Cold Damage\n25% increased Area of Effect\n35% increased Skill Effect Duration",
            ));
        }
    }
    for level in [1, 20] {
        let mut wall = Build::default();
        add_decay_gem(&mut wall, "FrostWallPlayer", level, None);
        let mut gem = wall.skills()[0].gems[0].clone();
        gem.quality = 20;
        wall.update_gem(0, 0, &gem);
        for (mut b, part) in [
            (wall, 1),
            (attack("Gemini Crossbow", "GlacialBoltAmmoPlayer", true), 1),
            (attack("Gemini Crossbow", "GlacialBoltAmmoPlayer", true), 2),
            (attack("Razor Quarterstaff", "FrozenLocusPlayer", true), 1),
        ] {
            let mut gem = b.skills()[0].gems[0].clone();
            gem.level = level;
            b.update_gem(0, 0, &gem);
            b.set_skill_part(0, part);
            for link in ["SupportGlacierPlayer", "SupportIciclePlayer"] {
                let mut linked = b.clone();
                support(&mut linked, link);
                let stats = linked.calculate();
                assert!(
                    stats.ice_crystal_life.is_some(),
                    "{link} {:?}",
                    stats.omitted
                );
                emit(&linked);
                emit(&configured(&linked, "", "40% increased Ice Crystal Life"));
            }
        }
    }
}

fn lineage_cases() {
    for (skill, link) in [
        ("CometPlayer", "SupportTulsAvalanche"),
        ("BoneCagePlayer", "SupportTulsAvalanche"),
        ("SparkPlayer", "SupportEshsProwess"),
        ("ArcPlayer", "SupportEshsProwess"),
        ("FrostBombPlayer", "SupportUhtredsConstellation"),
        ("FrostWallPlayer", "SupportUhtredsConstellation"),
        ("BallLightningPlayer", "SupportRunicExtractionPlayer"),
        ("FireballPlayer", "SupportRunicExtractionPlayer"),
    ] {
        for level in [1, 20] {
            let mut b = Build::default();
            add_decay_gem(&mut b, skill, level, None);
            support(&mut b, link);
            let stats = b.calculate();
            assert_eq!(
                stats.linked_supports,
                Some(1),
                "{skill} + {link} {:?}",
                stats.omitted
            );
            emit(&b);
            b.set_wait_for_max_seals(true);
            emit(&configured(
                &b,
                "",
                "100% increased Runic Ward Cost Efficiency\n20% increased Cooldown Recovery Rate",
            ));
        }
    }
    let mut spark = Build::default();
    add_decay_gem(&mut spark, "SparkPlayer", 20, None);
    for mut b in [spark, attack("Forge Maul", "LeapSlamPlayer", true)] {
        support(&mut b, "SupportPrototypeSeventeenPlayer");
        for n in [0, 4, 5, 9, 10, 30] {
            b.set_rage(n);
            let test = configured(
                &b,
                "",
                "Gain 5 Rage on Melee Hit\n20% increased Rage Effect",
            );
            let stats = test.calculate();
            assert!(stats.rage.is_some() && stats.linked_supports == Some(1));
            emit(&test);
        }
    }
}

fn ward_cases() {
    let mut base = Build::default();
    add_decay_gem(&mut base, "LeylinesPlayer", 1, None);
    base.set_condition("OnLeyline", true);
    emit(&base);
    for mut b in [
        stage_sample("FireballPlayer", 1, 0),
        attack("Wrapped Quarterstaff", "MeleeQuarterstaffPlayer", false),
    ] {
        add_decay_gem(&mut b, "LeylinesPlayer", 20, None);
        let mut b = configured(&b, "", "+500 to maximum Runic Ward");
        emit(&b);
        b.set_condition("OnLeyline", true);
        assert!(
            b.calculate()
                .omitted
                .iter()
                .any(|(source, _)| source == "Leylines")
        );
        emit(&b);
        let mut gem = b.skills()[1].gems[0].clone();
        gem.quality = 20;
        b.update_gem(1, 0, &gem);
        emit(&configured(&b, "", "25% increased Buff Effect"));
        b.set_group_enabled(1, false);
        emit(&b);
    }
    for id in ["SupportRunicInfusionPlayer", "SupportOlrothsHubrisPlayer"] {
        for (pool, efficiency) in [(100, 0), (101, 0), (219, 100), (800, 35)] {
            let mut b = attack("Forge Maul", "LeapSlamPlayer", false);
            b.set_level(85);
            support(&mut b, id);
            emit(&configured(
                &b,
                "",
                &format!(
                    "+{pool} to maximum Runic Ward\n{efficiency}% increased Runic Ward Cost Efficiency"
                ),
            ));
        }
    }
    for id in ["BallLightningPlayer", "FireballPlayer", "BitterDeadPlayer"] {
        for level in [1, 20] {
            let mut b = Build::default();
            add_decay_gem(&mut b, id, level, None);
            if id == "BitterDeadPlayer" {
                b.set_skill_part(0, 2);
            }
            support(&mut b, "SupportScouringFlamePlayer");
            emit(&b);
            emit(&configured(
                &b,
                "",
                "100% increased Runic Ward Cost Efficiency",
            ));
        }
    }
}
fn full_sample() -> Build {
    let mut b = Build::default();
    b.set_level(85);
    for (i, id) in [
        "FireballPlayer",
        "FireboltPlayer",
        "SparkPlayer",
        "PowerSiphonPlayer",
    ]
    .into_iter()
    .enumerate()
    {
        support_or_skill(&mut b, id, None);
        b.include_in_full_dps(i, true);
    }
    b.set_group_count(0, 3);
    b.select_skill(0);
    b
}
fn full_cases() {
    let mut spells = full_sample();
    emit(&spells);
    for i in (1..=3).rev() {
        spells.include_in_full_dps(i, false);
        emit(&spells);
    }
    spells.set_skill_part(0, 2);
    emit(&spells);
    let mut b = attack("Heavy Bow", "LightningArrowPlayer", true);
    let id = b.add_item("Rarity: NORMAL\nGemini Crossbow").unwrap();
    b.equip(&id, Some("Weapon 1 Swap"));
    support_or_skill(&mut b, "GalvanicRoundsAmmoPlayer", None);
    b.include_in_full_dps(0, true);
    b.include_in_full_dps(1, true);
    b.set_group_count(1, 2);
    let swap = b.xml();
    let (first, rest) = swap.split_once("</Skill>").unwrap();
    let swapped = format!(
        "{first}</Skill>{}",
        rest.replacen(r#"set1="true""#, r#"set1="false""#, 1)
    );
    let mut both = Build::import(&swapped).unwrap();
    both.select_skill(0);
    emit(&both);
    both.select_skill(1);
    emit(&both);
    both.set_loading(1, true);
    emit(&both);
    for id in [
        "SummonSkeletalWarriorsPlayer",
        "SummonSkeletalSnipersPlayer",
        "SummonSkeletalFrostMagesPlayer",
        "SummonSkeletalArsonistsPlayer",
    ] {
        let mut b = minion_sample(id, 20, 20);
        b.include_in_full_dps(0, true);
        emit(&b);
        support_or_skill(&mut b, "BoneCagePlayer", None);
        b.include_in_full_dps(1, true);
        b.set_summon_count(0, 5);
        b.select_skill(0);
        emit(&b);
    }
    let mut b = decay_build("EssenceDrainPlayer", 20);
    b.include_in_full_dps(0, true);
    b.set_group_count(0, 2);
    emit(&b);
    add_decay_gem(&mut b, "ContagionPlayer", 20, None);
    b.include_in_full_dps(1, true);
    b.select_skill(0);
    emit(&b);
    let mut b = Build::default();
    b.set_level(85);
    for (i, id) in ["BoneCagePlayer", "BonestormPlayer"]
        .into_iter()
        .enumerate()
    {
        support_or_skill(&mut b, id, None);
        for link in ["SupportPoisonPlayer", "SupportBleedPlayer"] {
            support_or_skill(&mut b, link, Some(i));
        }
        b.include_in_full_dps(i, true);
        b.set_group_count(i, 3);
    }
    b.select_skill(0);
    emit(&b);
}
fn extra_spell_cases() {
    spell_actions([
        "ChayulasGraspPlayer",
        "CorpseCloudPlayer",
        "ChayulaCloneBodySwapPlayer",
        "FrostflameNovaPlayer",
        "FungalTerrainPlayer",
        "HeartOfIcePlayer",
        "VolatileDeadPlayer",
    ]);
}
fn spell_actions<'a>(actions: impl IntoIterator<Item = &'a str>) {
    for id in actions {
        let mut b = Build::default();
        b.set_level(85);
        support_or_skill(&mut b, id, None);
        let mut parts = game().skill_parts(id).collect::<Vec<_>>();
        if parts.is_empty() {
            parts.push((1, "Primary"));
        }
        for (part, label) in parts {
            b.set_skill_part(0, part);
            for (level, quality) in [(1, 0), (20, 0), (20, 20)] {
                let mut g = b.skills()[0].gems[0].clone();
                g.level = level;
                g.quality = quality;
                b.update_gem(0, 0, &g);
                let probe = if quality > 0 {
                    configured(
                        &b,
                        "",
                        "31% increased Spell Damage\n24% increased Cast Speed\nAdds 5 to 10 Cold Damage to Spells",
                    )
                } else {
                    b.clone()
                };
                assert!(
                    probe.calculate().spell.is_some(),
                    "{id} {part} {label} {level}/{quality}"
                );
                emit(&probe);
            }
        }
    }
}
fn spell_part_cases() {
    let mut burst = stage_sample("BonestormPlayer", 7, 20);
    burst.set_skill_part(0, 2);
    emit(&burst);
    for id in [
        "BitterDeadPlayer",
        "DetonateLivingPlayer",
        "SkyfallPlayer",
        "GrimPillarsPlayer",
    ] {
        let mut b = Build::default();
        support_or_skill(&mut b, id, None);
        if id == "BitterDeadPlayer" {
            b.set_skill_part(0, 2);
        }
        emit(&configured(
            &b,
            "",
            "100% increased Runic Ward Cost Efficiency\n15% reduced Cost of Skills",
        ));
    }
    for gem in game().hit_gems(false) {
        let id = gem.skill.as_str();
        let mut parts: Vec<_> = game()
            .skill_parts(id)
            .filter(|(p, _)| *p > 1)
            .map(|(p, _)| p)
            .collect();
        if matches!(
            id,
            "FlameWallPlayer"
                | "IncineratePlayer"
                | "CandlemakersIncineratePlayer"
                | "BlazingGlarePlayer"
                | "BunkerbusterPlayer"
                | "DetonateLivingPlayer"
                | "ExsanguinatePlayer"
                | "GeyserPlayer"
                | "GrimPillarsPlayer"
                | "HisFoulEmergencePlayer"
                | "HisWinnowingFlamePlayer"
                | "MomentOfVulnerabilityPlayer"
                | "ScatteringCalamityPlayer"
                | "SkyfallPlayer"
                | "UniqueBreachLightningBoltPlayer"
                | "UniqueDuskVigilTriggeredBlazingClusterPlayer"
                | "UniqueEarthboundTriggeredSparkPlayer"
        ) {
            parts.push(1)
        }
        for part in parts {
            let mut b = Build::default();
            b.set_level(85);
            b.add_gem(gem, None).unwrap();
            if part != 1 {
                b.set_skill_part(0, part);
            }
            let mut g = b.skills()[0].gems[0].clone();
            for level in [1, 20, 40] {
                g.level = level;
                b.update_gem(0, 0, &g);
                let c = if level == 20 {
                    configured(
                        &b,
                        "",
                        "31% increased Spell Damage\n24% increased Cast Speed\n40% increased Critical Hit Chance for Spells\n15% increased Area Damage\nAdds 5 to 10 Cold Damage to Spells\n20% increased Cooldown Recovery Rate",
                    )
                } else {
                    b.clone()
                };
                assert!(c.calculate().spell.is_some(), "{id} {part} {level}");
                emit(&c);
            }
        }
    }
}
fn weapon_action_sample(id: &str, rolled: bool) -> Build {
    let weapons = game().attack_weapons(id).unwrap();
    let base = [
        ("Trap", "Basket Trap"),
        ("Talisman", "Roaring Talisman"),
        ("Crossbow", "Gemini Crossbow"),
        ("Bow", "Heavy Bow"),
        ("Two Hand Mace", "Forge Maul"),
        ("Staff", "Razor Quarterstaff"),
        ("Spear", "Hardwood Spear"),
        ("One Hand Sword", "Shortsword"),
        ("Two Hand Sword", "Montante"),
        ("Dagger", "Glass Shank"),
        ("Shield", ""),
        ("Unarmed", ""),
    ]
    .into_iter()
    .find(|(weapon, _)| weapons.iter().any(|w| w == weapon))
    .or_else(|| weapons.is_empty().then_some(("Any", "Hardwood Spear")))
    .unwrap_or_else(|| panic!("choose a test weapon for {id}"))
    .1;
    if weapons.iter().any(|kind| kind == "Unarmed") && base.is_empty() {
        let mut b = Build::default();
        support_or_skill(&mut b, id, None);
        b
    } else if base.is_empty() {
        let mut b = shield_sample();
        support_or_skill(&mut b, id, None);
        b
    } else {
        attack(base, id, rolled)
    }
}

fn advanced_quality_cases() {
    quality_hit_cases(true);
}
fn quality_hit_cases(advanced: bool) {
    let mut plan = ascendancy("Gemling Legionnaire");
    plan.toggle(14429, 1).unwrap();
    let mut tested = std::collections::BTreeSet::new();
    for is_attack in [true, false] {
        for gem in game().hit_gems(is_attack).filter(|g| {
            if advanced {
                game().supports_advanced_quality(&g.skill)
            } else {
                game().quality_without_rule(&g.skill)
            }
        }) {
            let id = gem.skill.as_str();
            let mut b = if id.starts_with("HeraldOf") {
                attack("Heavy Bow", id, true)
            } else if is_attack {
                weapon_action_sample(id, true)
            } else if id == "WolfArcticHowlPlayer" {
                attack("Roaring Talisman", id, false)
            } else {
                stage_sample(id, 1, 0)
            };
            if advanced {
                b.plan = plan.clone();
            } else {
                b.include_in_full_dps(0, true);
            }
            b.set_level(85);
            let mut g = b.skills()[0].gems[0].clone();
            g.level = 18;
            g.quality = 20;
            b.update_gem(0, 0, &g);
            let result = b.calculate();
            assert!(
                result.attack.is_some()
                    || result.spell.is_some()
                    || result.totem.is_some()
                    || result.utility.is_some(),
                "unsupported quality for {id}"
            );
            if !advanced {
                assert!(
                    result
                        .omitted
                        .iter()
                        .any(|(_, line)| line.contains("standard quality effect")),
                    "{id}"
                );
            }
            tested.insert(id);
            emit(&b);
            if advanced {
                match id {
                    "CometPlayer"
                    | "EscapeShotPlayer"
                    | "FrostflameNovaPlayer"
                    | "SkyfallPlayer" => {
                        b.set_condition("EnemyFrozen", true);
                        emit(&b);
                    }
                    "DetonateDeadPlayer" | "WolfCrossSlashPlayer" => {
                        emit(&configured(
                            &b,
                            "",
                            "40% of Physical Damage Converted to Lightning Damage\n40% of Physical Damage Converted to Cold Damage\n40% of Physical Damage Converted to Fire Damage",
                        ));
                    }
                    "HeraldOfAshPlayer"
                    | "HeraldOfBloodPlayer"
                    | "HeraldOfThunderPlayer"
                    | "HeraldOfIcePlayer"
                    | "WaveOfFrostPlayer"
                    | "ElectrocutingArrowPlayer" => {
                        if id.starts_with("HeraldOf") {
                            b.set_skill_part(0, 2);
                            emit(&b);
                        }
                        if id == "WaveOfFrostPlayer" {
                            b.set_condition("EnemyFrozen", true);
                            emit(&b);
                        }
                        let spell = match id {
                            "HeraldOfAshPlayer" => "FireballPlayer",
                            "HeraldOfBloodPlayer" => "BonestormPlayer",
                            "HeraldOfIcePlayer" => "FrostboltPlayer",
                            _ => "SparkPlayer",
                        };
                        add_decay_gem(&mut b, spell, 18, None);
                        let n = b.skills().len() - 1;
                        b.select_skill(n);
                        emit(&b);
                        let mut scaled = configured(
                            &b,
                            "",
                            "17% increased Buff Effect\n23% increased Effect of Buffs on you",
                        );
                        scaled.include_in_full_dps(n, true);
                        emit(&scaled);
                        let mut gear = b.clone();
                        let ring=gear.add_item("Rarity: RARE\nParity Loop\nGold Ring\nImplicits: 0\n17% increased Effect of Buffs on you").unwrap();
                        gear.equip(&ring, Some("Ring 1"));
                        emit(&gear);
                        if id == "ElectrocutingArrowPlayer" {
                            let mut normal = b.clone();
                            normal.plan = Plan::new(2).unwrap();
                            emit(&normal);
                            g.quality = 0;
                            normal.update_gem(0, 0, &g);
                            emit(&normal);
                        }
                        b.set_group_enabled(0, false);
                        emit(&b);
                    }
                    "ArcPlayer" => {
                        b.set_condition("ArcLightningInfused", true);
                        b.set_skill_counter("skillChainCount", 1);
                        emit(&b);
                    }
                    "EarthquakePlayer" => {
                        for part in [1, 2] {
                            b.set_skill_part(0, part);
                            emit(&configured(
                                &b,
                                "",
                                "100% chance to inflict Bleeding on Hit",
                            ));
                        }
                    }
                    "FlameblastPlayer" => {
                        for stages in [4, 12] {
                            g.stages = Some(stages);
                            b.update_gem(0, 0, &g);
                            emit(&b);
                        }
                    }
                    "UnearthPlayer" => {
                        assert!(result.minion.is_some() && result.spell.is_some());
                        b.include_in_full_dps(0, true);
                        b.set_group_count(0, 3);
                        emit(&configured(
                            &b,
                            "",
                            "Minions have 25% increased Attack Speed",
                        ));
                    }
                    "FreezingSalvoPlayer" => assert_eq!(result.native_seals, Some(14.)),
                    "GaleStrikePlayer" | "PoisonBurstArrowPlayer" => {
                        assert!(result.can_armour_break)
                    }
                    "FrostDartsPlayer" => {
                        support(&mut b, "SupportForkPlayer");
                        b.set_skill_counter("skillForkCount", 2);
                        let fork = b.calculate().projectiles.unwrap();
                        assert_eq!(fork.forks, Some(2.));
                        assert_eq!(fork.forked, 2.);
                        emit(&b);
                    }
                    "KillingPalmPlayer" => emit(&configured(&b, "", "+137 to maximum Life")),
                    "SandblastPlayer" => {
                        b.set_skill_part(0, 2);
                        emit(&b);
                    }
                    "LightningSpearPlayer" | "SpiralVolleyPlayer" => {
                        assert!(result.charge_variants.is_empty());
                        for n in [1, 3] {
                            b.set_charges(1, true, Some(n));
                            let charged = b.calculate();
                            assert_eq!(
                                charged.charge_variants.len(),
                                if id == "LightningSpearPlayer" { 1 } else { 7 }
                            );
                            emit(&b);
                        }
                        emit(&configured(
                            &b,
                            "",
                            "Benefits from consuming Frenzy Charges for your Skills have 50% chance to be doubled",
                        ));
                        if id == "LightningSpearPlayer" {
                            b.set_skill_part(0, 2);
                            assert!(b.calculate().charge_variants.is_empty());
                            emit(&b);
                            b.set_skill_part(0, 1);
                        }
                        g.quality = 0;
                        b.update_gem(0, 0, &g);
                        emit(&b);
                    }
                    "PerfectStrikePlayer" | "VaultingImpactPlayer" => {
                        b.set_condition("EnemyHeavyStunned", true);
                        emit(&b);
                    }
                    "ArmourPiercingBoltsAmmoPlayer" | "RapidShotAmmoPlayer" => {
                        b.set_loading(0, true);
                        assert!(b.calculate().loading.is_some());
                        emit(&b);
                    }
                    _ => {}
                }
            }
        }
    }
    assert_eq!(
        tested.len(),
        if advanced { 181 } else { 31 },
        "review the quality catalogs"
    );
}

fn attack_part_cases() {
    for gem in game().hit_gems(true) {
        let id = gem.skill.as_str();
        for (part, _) in game().attack_parts(id).skip(1) {
            for level in [1, 20, 40] {
                let mut b = weapon_action_sample(id, level != 1);
                let mut g = b.skills()[0].gems[0].clone();
                g.level = level;
                b.update_gem(0, 0, &g);
                b.set_skill_part(0, part);
                assert_eq!(b.skills()[0].part, Some(part));
                expect_weapon_action(&b, id, part);
                emit(&b);
            }
        }
    }
}
fn minion_sample(id: &str, level: u32, quality: i32) -> Build {
    let mut b = Build::default();
    b.set_level(85);
    support_or_skill(&mut b, id, None);
    let mut g = b.skills()[0].gems[0].clone();
    g.level = level;
    g.quality = quality;
    b.update_gem(0, 0, &g);
    b.set_summon_count(0, 3);
    if id == "ManifestWeaponPlayer" {
        let weapon = b.add_item("Rarity: NORMAL\nForge Maul").unwrap();
        b.equip(&weapon, Some("Weapon 1"));
    }
    b
}
fn ally_cases() {
    let companion =
        "15% of Damage from Hits is taken from your Damageable Companion's Life before you";
    for (kind, text) in [
        ("Companion", companion),
        (
            "Spectre",
            "5% of Damage from Hits is taken from your Spectres' Life before you",
        ),
        (
            "Totem",
            "10% of Damage from Hits is taken from your nearest Totem's Life before you",
        ),
        (
            "Companion",
            "10% of Damage from Deflected Hits is taken from Damageable Companion's Life before you\n+10000 to Deflection Rating",
        ),
        (
            "Companion",
            "5% of Damage from Hits is taken from your Damageable Companion's Life before you\n15% of Damage from Hits is taken from your Damageable Companion's Life before you",
        ),
    ] {
        for pool in [0, 100, 1000, 100000] {
            let mut b = Build::default();
            b.set_level(80);
            let mut b = configured(
                &b,
                &format!(r#"<Input name="Total{kind}Life" number="{pool}"/>"#),
                &format!(
                    "+900 to maximum Life\n+300 to maximum Energy Shield\n{txt}",
                    txt = text
                ),
            );
            if kind == "Totem" {
                b.set_condition("HaveTotem", true);
            }
            assert!(
                b.calculate().defence.allies.iter().any(|&(_, n)| n > 0.),
                "{kind} {text}"
            );
            emit(&b);
        }
    }
    for id in [
        "RhoaMountPlayer",
        "SummonAzmerianWolfPlayer",
        "WolfPackPlayer",
        "WildProtectorPlayer",
        "HyenaCacklePlayer",
    ] {
        let b = minion_sample(id, 20, 20);
        let b = configured(
            &b,
            "",
            &format!("{companion}\nMinions have 30% increased maximum Life"),
        );
        emit(&b);
        let mut other = b.clone();
        add_decay_gem(&mut other, "FireballPlayer", 15, None);
        other.select_skill(1);
        emit(&other);
    }
}
fn monster_curse_cases() {
    for id in ["SummonSpectrePlayer", "SummonBeastPlayer"] {
        for enemy in ["None", "Pinnacle"] {
            let mut b = minion_sample(id, 20, 0);
            b.set_enemy(enemy);
            assert!(b.set_monster(
                0,
                "Metadata/Monsters/PitifulFabrications/Canopy/PitifulFabrication02"
            ));
            add_decay_gem(&mut b, "EssenceDrainPlayer", 20, None);
            b.select_skill(1);
            b.include_in_full_dps(1, true);
            for curse in [None, Some("DespairPlayer"), Some("EnfeeblePlayer")] {
                let mut copy = b.clone();
                if let Some(key) = curse {
                    add_decay_gem(&mut copy, key, 12, None);
                }
                emit(&copy);
                emit(&configured(&copy, "", "You can apply an additional Curse"));
                emit(&configured(
                    &copy,
                    "",
                    "Curses you inflict ignore Curse limit",
                ));
            }
        }
    }
}
fn monster_spell_cases() {
    for (key, name, supported) in game().monsters() {
        if !matches!(
            name,
            "Faridun Plaguebringer"
                | "It That Controls"
                | "Blackblooded Elite"
                | "Pale Angel"
                | "Cannon Transcendent"
                | "Ribrattle"
                | "Vaal Embalmed Bearer"
                | "Doryani's Elite"
                | "Undertaker"
        ) {
            continue;
        }
        assert!(supported, "{key}");
        for id in ["SummonSpectrePlayer", "SummonBeastPlayer"] {
            for (level, quality) in [(1, 0), (20, 0), (20, 20), (40, 20)] {
                let mut b = minion_sample(id, level, quality);
                assert!(b.set_monster(0, key));
                b.include_in_full_dps(0, true);
                b.set_group_count(0, 2);
                emit(&b);
            }
        }
    }
}
fn guard_monster(id: &str) -> Build {
    let mut b = minion_sample(id, 20, 0);
    assert!(b.set_monster(
        0,
        "Metadata/Monsters/VaalMonsters/Living/VaalGuardMortarLiving"
    ));
    assert!(b.set_monster_action(0, 2));
    b.include_in_full_dps(0, true);
    b
}
fn instability_cases() {
    for id in [
        "SummonSkeletalSnipersPlayer",
        "SummonSkeletalWarriorsPlayer",
        "SummonSkeletalArsonistsPlayer",
        "SummonSkeletalBrutesPlayer",
        "SummonSkeletalStormMagesPlayer",
        "SummonSkeletalReaversPlayer",
    ] {
        for (level, quality) in [(1, 0), (20, 20)] {
            for link in [
                None,
                Some("SupportMeatShieldPlayer"),
                Some("SupportMinionMasteryPlayer"),
            ] {
                let mut b = minion_sample(id, level, quality);
                let n = game().minion_actions(id).last().unwrap().0 + 1;
                assert!(!b.set_minion_action(0, n, 1));
                support(&mut b, "SupportMinionInstabilityPlayer");
                if let Some(link) = link {
                    support(&mut b, link);
                }
                b.include_in_full_dps(0, true);
                assert!(b.set_minion_action(0, n, 1), "{id}");
                let stats = b.calculate();
                assert_eq!(stats.minion.unwrap().skill, "Minion Instability");
                emit(&b);
                if link.is_none() {
                    if id == "SummonSkeletalSnipersPlayer" {
                        assert!(b.set_minion_action(0, 2, 3));
                        assert!(b.set_minion_action(0, n, 1));
                        let mut removed = b.clone();
                        removed.remove_gem(0, 1);
                        assert_eq!(removed.minion_action(0), Some((2, 3)));
                        emit(&removed);
                        let mut gem = b.skills()[0].gems[1].clone();
                        gem.enabled = false;
                        b.update_gem(0, 1, &gem);
                        assert_eq!(b.minion_action(0), Some((2, 3)));
                        emit(&b);
                        gem.enabled = true;
                        b.update_gem(0, 1, &gem);
                        assert_eq!(b.minion_action(0), Some((2, 3)));
                    }
                    assert!(b.set_minion_action(0, 1, 1));
                    emit(&b);
                }
            }
        }
    }
    for name in ["Lightless Abomination", "Serpent Shaman"] {
        let mut b = creature(name);
        let n = b.monster_choices(0).count() + 1;
        support(&mut b, "SupportMinionInstabilityPlayer");
        assert!(b.set_monster_action(0, n));
        assert_eq!(b.calculate().minion.unwrap().skill, "Minion Instability");
        emit(&b);
    }
}
fn minion_link_cases() {
    for id in [
        "SummonSkeletalWarriorsPlayer",
        "SummonSkeletalFrostMagesPlayer",
    ] {
        let mut b = minion_sample(id, 20, 0);
        add_decay_gem(&mut b, "FireballPlayer", 20, None);
        for i in 0..2 {
            b.include_in_full_dps(i, true);
        }
        let b = configured(
            &b,
            "",
            "Minions created Recently have 15% increased Attack and Cast Speed\nMinions have 30% chance to deal Double Damage while they are on Full Life\nMinions deal 25% increased Damage while on Full Life\nMinions deal 40% increased Damage while on Full Energy Shield",
        );
        for condition in [
            "FullLife",
            "FullEnergyShield",
            "MinionsFullLife",
            "MinionsFullEnergyShield",
            "MinionsCreatedRecently",
        ] {
            let mut sample = b.clone();
            sample.set_condition(condition, true);
            emit(&sample);
        }
        let mut all = b;
        for condition in [
            "MinionsFullLife",
            "MinionsFullEnergyShield",
            "MinionsCreatedRecently",
        ] {
            all.set_condition(condition, true);
        }
        all.select_skill(1);
        emit(&all);
        let mut transfer = configured(
            &all,
            "",
            "Increases and Reductions to Minion Damage also affect you",
        );
        emit(&transfer);
        transfer.set_condition("FullLife", true);
        transfer.set_condition("FullEnergyShield", true);
        transfer.set_condition("MinionsFullLife", false);
        transfer.set_condition("MinionsFullEnergyShield", false);
        emit(&transfer);
    }
    let mut aura = minion_sample("SummonSkeletalWarriorsPlayer", 20, 0);
    add_decay_gem(&mut aura, "BoneCagePlayer", 20, None);
    for i in 0..2 {
        aura.include_in_full_dps(i, true);
    }
    let shared = "All Damage from you and Allies in your Presence contributes to Flammability and Ignite Magnitudes";
    for mods in [shared.to_owned(),format!("{shared}\nYour Aura Buffs do not affect Allies"),"All Damage from you and Allies in your Presence contributes to Ignite Chance and Magnitude".to_owned()] {
        for i in 0..2 {
            aura.select_skill(i);
            emit(&configured(&aura,"",&mods));
        }
    }
    for (name, slot) in [
        ("Carrion Call", "Weapon 2"),
        ("Guiding Palm", "Weapon 1"),
        ("Sine Aequo", "Gloves"),
        ("Ungil's Harmony", "Amulet"),
        ("Maligaro's Virtuosity", "Gloves"),
        ("Vis Mortis", "Body Armour"),
    ] {
        let mut b = minion_sample("SummonSkeletalWarriorsPlayer", 20, 0);
        unique_item(&mut b, name, slot);
        emit(&b);
        match name {
            "Carrion Call" => emit(&configured(
                &b,
                "",
                "+200% to Fire Resistance\n+35% to Chaos Resistance\nMinions have +15% to all Elemental Resistances",
            )),
            "Guiding Palm" => {
                emit(&configured(&b, "", "Your Aura Buffs do not affect Allies"));
                for id in ["SummonSpectrePlayer", "SummonBeastPlayer"] {
                    let mut monster = guard_monster(id);
                    unique_item(&mut monster, name, slot);
                    emit(&monster);
                }
            }
            "Vis Mortis" => {
                b.set_condition("MinionUnholyMight", true);
                emit(&b);
            }
            _ => (),
        }
    }
    for id in [
        "SummonSkeletalSnipersPlayer",
        "SummonSkeletalFrostMagesPlayer",
    ] {
        let b = minion_sample(id, 20, 20);
        emit(&configured(
            &b,
            "",
            "Minions gain 13% of their maximum Life as Extra maximum Energy Shield\nMinions gain 25% of their maximum Life as Extra maximum Energy Shield\nMinions have 30% increased maximum Life\nMinions have 50% increased maximum Energy Shield",
        ));
    }
    let mut burning = minion_sample("SummonSkeletalArsonistsPlayer", 20, 0);
    burning = configured(
        &burning,
        "",
        "Minions have 30% increased maximum Life\nMinions Regenerate 1.5% of maximum Life per second\nMinions have +20% to Fire Resistance",
    );
    let before = burning.calculate().minion.unwrap();
    assert!(before.life_regen > 0. && before.fire_degen == 0.);
    emit(&burning);
    support(&mut burning, "SupportInfernalLegionPlayerTwo");
    let after = burning.calculate().minion.unwrap();
    assert_eq!(after.resistances[0], 75.);
    assert!(after.net_life_regen() < 0.);
    assert_eq!(after.life_regen, before.life_regen);
    emit(&burning);
    let mut muster = minion_sample("SummonSkeletalBrutesPlayer", 20, 0);
    support(&mut muster, "SupportMusterPlayer");
    muster.include_in_full_dps(0, true);
    emit(&muster);
    for (group, id) in ["SummonSkeletalBrutesPlayer", "SummonSkeletalReaversPlayer"]
        .into_iter()
        .enumerate()
    {
        support_or_skill(&mut muster, id, None);
        muster.set_summon_count(group + 1, 2);
        muster.select_skill(0);
        emit(&muster);
    }
    let mut gem = muster.skills()[2].gems[0].clone();
    gem.enabled = false;
    muster.update_gem(2, 0, &gem);
    emit(&muster);
    for id in [
        "SummonSkeletalSnipersPlayer",
        "SummonSkeletalArsonistsPlayer",
        "SummonSkeletalBrutesPlayer",
        "SummonSkeletalFrostMagesPlayer",
        "SummonSkeletalReaversPlayer",
        "SummonSkeletalStormMagesPlayer",
    ] {
        for link in [
            "SupportBiddingPlayerThree",
            "SupportCommandment",
            "SupportBrutusBrainPlayer",
            "SupportCrazedMinionsPlayer",
            "SupportCrazedMinionsTwoPlayer",
            "SupportTecrodsRevengePlayer",
            "SupportDeathmarchPlayer",
            "SupportKurgalsLeashPlayer",
            "SupportLastGaspPlayer",
            "SupportInfernalLegionPlayer",
            "SupportInfernalLegionPlayerTwo",
            "SupportInfernalLegionPlayerThree",
        ] {
            let mut b = minion_sample(id, 20, 20);
            support(&mut b, link);
            b.include_in_full_dps(0, true);
            for (action, part, _) in game().minion_actions(id) {
                if action > 1
                    && !matches!(
                        link,
                        "SupportBiddingPlayerThree"
                            | "SupportCommandment"
                            | "SupportBrutusBrainPlayer"
                    )
                {
                    continue;
                }
                assert!(b.set_minion_action(0, action, part));
                assert!(b.calculate().minion.is_some(), "{id}/{link}");
                emit(&b);
            }
        }
    }
    let mut b = creature("Lightless Abomination");
    support(&mut b, "SupportRomirasRequitalPlayer");
    assert!(b.calculate().minion.is_some());
    emit(&b);
    add_decay_gem(&mut b, "FireballPlayer", 15, None);
    b.select_skill(1);
    emit(&b);
}
fn command_cases() {
    for id in [
        "SummonSkeletalSnipersPlayer",
        "SummonSkeletalFrostMagesPlayer",
        "SummonSkeletalBrutesPlayer",
        "SummonSkeletalStormMagesPlayer",
        "SummonSkeletalArsonistsPlayer",
        "SummonSkeletalReaversPlayer",
    ] {
        for link in ["SupportBiddingPlayer", "SupportBiddingPlayerTwo"] {
            let mut b = minion_sample(id, 20, 20);
            support(&mut b, link);
            b.include_in_full_dps(0, true);
            for (action, part, _) in game().minion_actions(id) {
                assert!(b.set_minion_action(0, action, part));
                assert!(b.calculate().minion.is_some(), "{id} {link}");
                emit(&b);
                if link == "SupportBiddingPlayerTwo" {
                    emit(&configured(
                        &b,
                        "",
                        "Minions deal 40% increased Damage if you've Hit Recently",
                    ));
                } else {
                    emit(&configured(
                        &b,
                        "",
                        "Minions deal 20% increased Damage with Command Skills\nMinions have 25% increased Skill Speed with Command Skills\nMinions have 20% increased Cooldown Recovery Rate for Command Skills",
                    ));
                }
            }
        }
    }
}
fn invocation_sample() -> Build {
    let mut b = Build::default();
    b.set_level(85);
    add_decay_gem(&mut b, "SparkPlayer", 20, None);
    add_decay_gem(&mut b, "MetaElementalInvocationPlayer", 20, None);
    for spell in ["CometPlayer", "CometPlayer", "SparkPlayer"] {
        add_decay_gem(&mut b, spell, 20, Some(1));
    }
    b.select_skill(1);
    b.set_meta_spell(1, 2);
    b.include_in_full_dps(1, true);
    b
}
fn capacity_cases() {
    let mut parent = invocation_sample();
    parent.set_meta_spell(1, 1);
    let stats = parent.calculate();
    assert!(stats.effective_cooldown.is_some() && stats.energy_trigger.is_none());
    emit(&parent);
    for action in 2..=4 {
        let mut b = invocation_sample();
        b.set_meta_spell(1, action);
        for quality in [0, 20] {
            let mut gem = b.skills()[1].gems[0].clone();
            gem.quality = quality;
            b.update_gem(1, 0, &gem);
            for custom in [
                "",
                "Invocated skills have 30% increased Maximum Energy",
                "Invocated Spells have 60% chance to consume half as much Energy\n50% chance for Trigger Skills to refund half of Energy spent\nInvocated skills have 30% increased Maximum Energy",
            ] {
                emit(&configured(&b, "", custom));
            }
        }
        add_decay_gem(&mut b, "SupportEnergyCapacitorPlayer", 1, Some(1));
        b.set_meta_spell(1, action);
        b.set_monster_power(1000.);
        emit(&configured(
            &b,
            r#"<Input name="enemyLevel" number="1"/>"#,
            "800% increased Cast Speed",
        ));
    }
}

fn action_speed_cases() {
    for b in [
        spell_sample(),
        attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
        attack("Makeshift Crossbow", "ExplosiveGrenadePlayer", true),
        attack("Razor Quarterstaff", "MeleeQuarterstaffPlayer", true),
        attack("Wooden Club", "ShockwaveTotemPlayer", true),
        energy_sample("MetaCastOnDodgePlayer", &["SparkPlayer"], 2),
    ] {
        for custom in [
            "25% faster Dodge Roll\n10% increased Action Speed",
            "21% reduced Action Speed\n15% increased Movement Speed",
            "38% increased Action Speed\n50% increased Attack Speed",
        ] {
            emit(&configured(&b, "", custom));
        }
    }
    let mut pathfinder = ascendancy("Pathfinder");
    pathfinder.toggle(24868, 1).unwrap();
    for mut b in [
        spell_sample(),
        attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
        energy_sample("MetaCastOnDodgePlayer", &["SparkPlayer"], 2),
    ] {
        b.plan = pathfinder.clone();
        let mixed = "25% increased Action Speed\n20% reduced Action Speed";
        emit(&configured(&b, "", mixed));
        b.set_condition("Chilled", true);
        b.set_condition("Frozen", true);
        emit(&configured(&b, "", mixed));
        emit(&configured(
            &b,
            "",
            &format!("{mixed}\nThe Effect of Chill on you is reversed"),
        ));
        b.plan.toggle(24868, 1).unwrap();
        emit(&configured(&b, "", mixed));
    }
    for source in [
        "FlameWallPlayer",
        "IncineratePlayer",
        "SparkPlayer",
        "FrostboltPlayer",
    ] {
        for id in [
            "MetaCastOnElementalAilmentPlayer",
            "MetaCastOnCritPlayer",
            "MetaElementalInvocationPlayer",
        ] {
            let mut b = Build::default();
            b.set_level(85);
            add_decay_gem(&mut b, source, 20, None);
            add_decay_gem(&mut b, id, 20, None);
            add_decay_gem(&mut b, "CometPlayer", 20, Some(1));
            b.select_skill(1);
            b.set_meta_spell(1, 2);
            b.include_in_full_dps(1, true);
            b.set_monster_power(45.);
            emit(&b);
            emit(&configured(&b, "", "12% increased Action Speed"));
            let swapped = b.xml().replacen(r#"set1="true""#, r#"set1="false""#, 1);
            assert_ne!(b.xml(), swapped);
            emit(&Build::import(&swapped).unwrap());
            add_decay_gem(&mut b, "FireballPlayer", 20, None);
            b.select_skill(1);
            emit(&b);
        }
    }
}

fn ailment_energy_cases() {
    for id in [
        "MetaCastOnElementalAilmentPlayer",
        "MetaElementalInvocationPlayer",
    ] {
        for source in [
            "SparkPlayer",
            "FireballPlayer",
            "FrostboltPlayer",
            "CometPlayer",
            "LightningArrowPlayer",
        ] {
            let mut b = if source == "LightningArrowPlayer" {
                attack("Heavy Bow", source, true)
            } else {
                let mut b = Build::default();
                b.set_level(85);
                add_decay_gem(&mut b, source, 20, None);
                b
            };
            add_decay_gem(&mut b, id, 20, None);
            add_decay_gem(&mut b, "CometPlayer", 20, Some(1));
            b.select_skill(1);
            b.set_meta_spell(1, 2);
            b.include_in_full_dps(1, true);
            if source == "SparkPlayer" {
                let damage = "Invocated Spells deal 15% increased Damage\nInvocated Spells deal 21% more Damage";
                emit(&configured(&b, "", damage));
                let mut caster = b.clone();
                caster.select_skill(0);
                emit(&configured(&caster, "", damage));
            }
            for power in [1., 20., 200.] {
                b.set_monster_power(power);
                emit(&b);
                emit(&configured(
                    &b,
                    r#"<Input name="enemyLevel" number="1"/>"#,
                    "300% increased Freeze Duration",
                ));
                emit(&configured(
                    &b,
                    "",
                    "Gain 100% of Damage as Extra Lightning Damage\nGain 50% of Damage as Extra Fire Damage\nGain 40% of Damage as Extra Cold Damage",
                ));
                emit(&configured(
                    &b,
                    "",
                    "Invocated Spells have 40% chance to consume half as much Energy\n25% chance for Trigger Skills to refund half of Energy spent",
                ));
            }
            if id == "MetaElementalInvocationPlayer" {
                add_decay_gem(&mut b, "SupportEnergyCapacitorPlayer", 1, Some(1));
                b.select_skill(1);
                emit(&b);
            }
        }
    }
}

fn hit_energy_cases() {
    for id in [
        "MetaCastOnCritPlayer",
        "MetaCastFireSpellOnHitPlayer",
        "MetaCastLightningSpellOnHitPlayer",
    ] {
        let spell = match id {
            "MetaCastFireSpellOnHitPlayer" => "FireballPlayer",
            "MetaCastLightningSpellOnHitPlayer" => "SparkPlayer",
            _ => "CometPlayer",
        };
        for (base, source) in [
            ("", "SparkPlayer"),
            ("Razor Quarterstaff", "MeleeQuarterstaffPlayer"),
            ("Forge Maul", "BoneshatterPlayer"),
            ("Heavy Bow", "LightningArrowPlayer"),
        ] {
            if id != "MetaCastOnCritPlayer" && (base.is_empty() || base == "Heavy Bow") {
                continue;
            }
            let mut b = if base.is_empty() {
                let mut b = Build::default();
                b.set_level(85);
                add_decay_gem(&mut b, source, 20, None);
                b
            } else {
                attack(base, source, true)
            };
            add_decay_gem(&mut b, id, 20, None);
            add_decay_gem(&mut b, spell, 20, Some(1));
            b.select_skill(1);
            b.set_meta_spell(1, 2);
            b.include_in_full_dps(1, true);
            for power in [1., 20., 200.] {
                b.set_monster_power(power);
                emit(&b);
                emit(&configured(
                    &b,
                    r#"<Input name="enemyLevel" number="1"/>"#,
                    "30% increased Critical Hit Chance",
                ));
                emit(&configured(&b, "", "Meta Skills gain 40% increased Energy"));
            }
            if source == "SparkPlayer" || source == "MeleeQuarterstaffPlayer" {
                let mut b = b.clone();
                b.set_monster_power(20.);
                for lucky in [
                    "Your Damage with Critical Hits is Lucky",
                    "Your Damage with Hits is Lucky",
                ] {
                    let mut powered = configured(&b, "", lucky);
                    emit(&powered);
                    powered.select_skill(0);
                    emit(&powered);
                }
            }
            if id == "MetaCastOnCritPlayer" && (base.is_empty() || base == "Heavy Bow") {
                let mut crit = b.clone();
                crit.set_monster_power(20.);
                crit.plan = ascendancy("Gemling Legionnaire");
                for advanced in [false, true] {
                    if advanced {
                        crit.plan.toggle(14429, 1).unwrap();
                    }
                    let mut gem = crit.skills()[1].gems[0].clone();
                    gem.quality = 20;
                    crit.update_gem(1, 0, &gem);
                    for main in [0, 1] {
                        crit.select_skill(main);
                        emit(&crit);
                        if advanced {
                            emit(&configured(&crit, "", "25% increased Buff Effect"));
                        }
                    }
                }
                crit.select_skill(0);
                crit.set_group_enabled(1, false);
                emit(&crit);
            }
            if id == "MetaCastOnCritPlayer" && base.is_empty() {
                let mut boosted =
                    configured(&b, "", "Triggered Spells deal 33% increased Spell Damage");
                emit(&boosted);
                boosted.select_skill(0);
                emit(&boosted);
            }
            if id == "MetaCastOnCritPlayer" {
                add_decay_gem(&mut b, "FireballPlayer", 20, None);
                b.select_skill(1);
                emit(&b);
            }
        }
    }
}
fn energy_sample(id: &str, spells: &[&str], selected: usize) -> Build {
    let mut b = Build::default();
    b.set_level(85);
    add_decay_gem(&mut b, id, 20, None);
    for spell in spells {
        add_decay_gem(&mut b, spell, 20, Some(0));
    }
    b.set_meta_spell(0, selected);
    assert_eq!(b.skills()[0].meta_action, Some(selected));
    b.include_in_full_dps(0, true);
    b
}
fn area_cases() {
    let boon = stage_sample("AlchemistsBoonPlayer", 1, 0);
    let scaled = configured(&boon, "", "44% increased Area of Effect");
    assert_eq!(scaled.calculate().area.unwrap().radii[0], Some(72.));
    emit(&scaled);
    for link in ["SupportSpellEchoPlayer", "SupportZarokhsRefrainPlayer"] {
        let mut b = stage_sample("CometPlayer", 1, 0);
        support(&mut b, link);
        for mode in ["NONE", "AVERAGE", "FINAL", "FINAL_DPS"] {
            emit(&configured(
                &b,
                &format!(r#"<Input name="repeatMode" string="{mode}"/>"#),
                "",
            ));
        }
    }
    for (weapon, skill, parts) in [
        ("Heavy Bow", "SnipePlayer", 3),
        ("Forge Maul", "SuperchargedSlamPlayer", 2),
    ] {
        let mut b = attack(weapon, skill, true);
        for part in 1..=parts {
            b.set_skill_part(0, part);
            for (quality, stages) in [(0, 1), (20, 3)] {
                let mut gem = b.skills()[0].gems[0].clone();
                gem.quality = quality;
                if skill == "SuperchargedSlamPlayer" {
                    gem.stages = Some(stages);
                }
                b.update_gem(0, 0, &gem);
                emit(&b);
            }
        }
    }
    for mut b in [
        attack("Wooden Club", "RollingSlamPlayer", true),
        attack("Forge Maul", "SunderPlayer", true),
        attack("Gemini Crossbow", "ExplosiveGrenadePlayer", true),
        stage_sample("IceNovaPlayer", 1, 0),
        stage_sample("BallLightningPlayer", 1, 0),
        stage_sample("DespairPlayer", 1, 0),
        stage_sample("TornadoPlayer", 1, 0),
    ] {
        b.set_level(85);
        let mut gem = b.skills()[0].gems[0].clone();
        for (level, quality) in [(1, 0), (20, 0), (20, 20)] {
            gem.level = level;
            gem.quality = quality;
            b.update_gem(0, 0, &gem);
            assert!(b.calculate().area.is_some(), "{} {level}", gem.skill);
            for line in [
                "",
                "49% increased Area of Effect",
                "50% increased Area of Effect for Attacks",
                "37% increased Area of Effect\n15% less Area of Effect",
                "18% reduced Area of Effect\n23% more Area of Effect",
                "120% reduced Area of Effect",
            ] {
                emit(&configured(&b, "", line));
            }
        }
        for link in [
            "SupportMagnifiedAreaPlayerTwo",
            "SupportConcentratedAreaPlayer",
        ] {
            let mut test = b.clone();
            support(&mut test, link);
            assert!(test.calculate().area.is_some(), "{} + {link}", gem.skill);
            emit(&test);
            emit(&configured(&test, "", "53% increased Area of Effect"));
        }
    }
}
fn movement_cases() {
    let mut shield = Build::default();
    let id = shield
        .add_item("Rarity: NORMAL\nSplintered Tower Shield")
        .unwrap();
    shield.equip(&id, Some("Weapon 2"));
    add_decay_gem(&mut shield, "ResonatingShieldPlayer", 20, None);
    let mut spell = Build::default();
    add_decay_gem(&mut spell, "IceNovaPlayer", 20, None);
    let mut utility = Build::default();
    add_decay_gem(&mut utility, "DespairPlayer", 20, None);
    for mut b in [
        shield,
        spell,
        utility,
        attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
        attack("Wooden Club", "SeismicCryPlayer", true),
    ] {
        b.set_level(85);
        let id = &b.skills()[0].gems[0].skill;
        assert!(b.calculate().skill_movement.is_some(), "{id}");
        for line in [
            "",
            "25% reduced Movement Speed Penalty while Blocking",
            "No Movement Speed Penalty while Shield is raised",
            "25% reduced Movement Speed Penalty while Readied",
            "25% reduced Movement Speed Penalty from using Skills while moving\n20% less Movement Speed Penalty from using Skills while moving",
            "110% reduced Movement Speed Penalty from using Skills while moving",
        ] {
            let mut test = if line.is_empty() {
                b.clone()
            } else {
                configured(&b, "", line)
            };
            emit(&test);
            test.set_condition("Readied", true);
            emit(&configured(&test, "", "27% increased Movement Speed"));
        }
        for link in ["SupportDeliberationPlayer", "SupportMobilityPlayer"] {
            let mut linked = b.clone();
            support(&mut linked, link);
            assert!(linked.calculate().skill_movement.is_some(), "{id} + {link}");
            emit(&linked);
            emit(&configured(
                &linked,
                "",
                "Green: 40% less Movement Speed Penalty from using Skills while Moving",
            ));
        }
    }
}
fn support_color_cases() {
    let mut b = Build::default();
    b.set_level(85);
    add_decay_gem(&mut b, "BallLightningPlayer", 1, None);
    b.include_in_full_dps(0, true);
    let bonuses = "Skills Cost Life instead of Mana\nBlue: Skills have 30% less cost\nRed: Hits against you have no Critical Damage Bonus";
    let mut limits = "+160% to all Elemental Resistances".to_string();
    for id in [36728, 32976, 32151] {
        for s in &b.plan.effect(game().node(id).unwrap()).stats {
            limits.push('\n');
            limits.push_str(&s.replace('\n', " "));
        }
    }
    for n in 0..=10 {
        if n > 0 {
            add_decay_gem(&mut b, "FireballPlayer", 1, None);
            for id in [
                "SupportIgnitePlayer",
                "SupportShockPlayer",
                "SupportRapidCastingPlayer",
            ] {
                add_decay_gem(&mut b, id, 1, Some(n));
            }
        }
        b.select_skill(0);
        if [0, 1, 2, 3, 4, 5, 6, 9, 10].contains(&n) {
            emit(&configured(&b, "", &limits));
            emit(&configured(&b, "", bonuses));
        }
    }
    for i in [1, 2, 3] {
        let mut g = b.skills()[1].gems[i].clone();
        g.enabled = false;
        b.update_gem(1, i, &g);
        emit(&configured(&b, "", &limits));
    }
}
fn barrier_cases() {
    for mut b in [
        stage_sample("FireballPlayer", 1, 0),
        attack("Heavy Bow", "LightningArrowPlayer", false),
        stage_sample("SummonSkeletalSnipersPlayer", 1, 0),
    ] {
        add_decay_gem(&mut b, "FireballPlayer", 20, None);
        b.include_in_full_dps(0, true);
        b.include_in_full_dps(1, true);
        b.select_skill(0);
        for custom in [
            "+2% to Quality of all Skills",
            "+5% to Quality of all Skills\n+8% to Quality of all Skills",
        ] {
            let case = configured(&b, "", custom);
            let before = case.xml();
            emit(&case);
            assert_eq!(case.xml(), before);
        }
    }
    let mut b = attack("Razor Quarterstaff", "MeleeQuarterstaffPlayer", false);
    b.set_level(85);
    b.include_in_full_dps(0, true);
    add_decay_gem(&mut b, "VirtuousBarrierPlayer", 20, None);
    b.select_skill(0);
    b = configured(
        &b,
        "",
        "+1000 to Armour\n+500 to Evasion Rating\n+200 to maximum Energy Shield\nRegenerate 10 Life per second",
    );
    emit(&b);
    for id in [
        "FallingThunderPlayer",
        "FireballPlayer",
        "BoneshatterPlayer",
        "SparkPlayer",
    ] {
        add_decay_gem(&mut b, id, 20, None);
        b.select_skill(0);
        emit(&b);
    }
    support_or_skill(&mut b, "SupportRapidCastingPlayer", Some(3));
    b.include_in_full_dps(3, true);
    b.select_skill(0);
    for q in [0, 7, 8, 20] {
        let mut gem = b.skills()[1].gems[0].clone();
        gem.quality = q;
        b.update_gem(1, 0, &gem);
        emit(&b);
        emit(&configured(
            &b,
            "",
            "17% increased Buff Effect\n23% increased Effect of Buffs on you",
        ));
    }
    b.set_group_weapon_sets(3, [false, true, false]);
    emit(&b);
    for index in [3, 1] {
        let mut gem = b.skills()[index].gems[0].clone();
        gem.enabled = false;
        b.update_gem(index, 0, &gem);
        emit(&b);
    }
    let class = game()
        .classes
        .iter()
        .find(|c| c.name == "Mercenary")
        .unwrap();
    let mut b = stage_sample("FireballPlayer", 1, 0);
    b.plan = Plan::new(class.id).unwrap();
    b.plan
        .select_ascendancy(
            class
                .ascendancies
                .iter()
                .position(|a| a.name == "Gemling Legionnaire")
                .unwrap()
                + 1,
        )
        .unwrap();
    b.plan.toggle(11641, 1).unwrap();
    b.include_in_full_dps(0, true);
    emit(&configured(&b, "", "+1000 to Armour"));
}
fn integrated_efficiency_cases() {
    support_color_cases();
    let class = game()
        .classes
        .iter()
        .find(|c| c.name == "Mercenary")
        .unwrap();
    let asc = class
        .ascendancies
        .iter()
        .position(|a| a.name == "Gemling Legionnaire")
        .unwrap()
        + 1;
    for (weapon, skill) in [
        ("Razor Quarterstaff", "MeleeQuarterstaffPlayer"),
        ("Gemini Crossbow", "GalvanicRoundsAmmoPlayer"),
        ("Wooden Club", "SeismicCryPlayer"),
        ("Wooden Club", "SparkPlayer"),
    ] {
        let mut b = attack(weapon, skill, true);
        b.plan = Plan::new(class.id).unwrap();
        b.plan.select_ascendancy(asc).unwrap();
        b.set_level(90);
        b.include_in_full_dps(0, true);
        add_decay_gem(&mut b, "FireballPlayer", 20, None);
        add_decay_gem(&mut b, "SupportRapidCastingPlayer", 1, Some(1));
        b.include_in_full_dps(1, true);
        b.select_skill(0);
        for link in [
            "SupportAddedFireDamagePlayer",
            "SupportShockPlayer",
            "SupportAddedColdDamagePlayer",
            "SupportIgnitePlayer",
        ] {
            support(&mut b, link);
            let mut tree = b.clone();
            tree.plan.toggle(57819, 1).unwrap();
            let stats = tree.calculate();
            assert!(
                stats.attack.is_some() || stats.spell.is_some(),
                "{skill} + {link}"
            );
            emit(&tree);
            tree.select_skill(1);
            emit(&tree);
        }
        for line in [
            "Skills deal 99% increased Damage per Connected Red Support Gem",
            "Skills have 99% increased Critical Hit Chance per Connected Blue Support Gem",
            "Skills have 99% increased Skill Speed per Connected Green Support Gem",
        ] {
            emit(&configured(&b, "", line));
        }
        b.plan.toggle(57819, 1).unwrap();
        for index in 1..=4 {
            let mut link = b.skills()[0].gems[index].clone();
            link.enabled = false;
            b.update_gem(0, index, &link);
            emit(&b);
        }
    }
}
fn curse_energy_cases() {
    for (curse, skill) in [
        ("TemporalChainsPlayer", "SparkPlayer"),
        ("DespairPlayer", "ContagionPlayer"),
        ("EnfeeblePlayer", "FireballPlayer"),
        ("ElementalWeaknessPlayer", "FireballPlayer"),
        ("VulnerabilityPlayer", "BonestormPlayer"),
    ] {
        let parent = "MetaCastCurseOnBlockPlayer";
        assert!(game().meta_accepts(parent, curse));
        assert!(!game().meta_accepts(parent, "SparkPlayer"));
        let base = energy_sample(parent, &[curse], 2);
        assert!(base.calculate().utility.is_some());
        emit(&base);
        let mut b = configured(&base, "", "+42% to Block Chance\n+410 to Evasion Rating");
        for category in Build::INCOMING_CATEGORIES {
            b.set_incoming_category(category);
            let stats = b.calculate();
            assert!(stats.energy_trigger.is_some());
            assert_eq!(stats.curses.len(), 1);
            emit(&b);
        }
        emit(&configured(
            &b,
            "",
            "Meta Skills gain 45% increased Energy\n25% chance for Trigger skills to refund half of Energy Spent",
        ));
        add_decay_gem(&mut b, skill, 20, None);
        b.select_skill(1);
        b.include_in_full_dps(1, true);
        emit(&b);
        emit(&configured(&b, "", "79% increased Curse Magnitudes"));
        let mut disabled = b.skills()[0].gems[1].clone();
        disabled.enabled = false;
        b.update_gem(0, 1, &disabled);
        assert!(b.calculate().curses.is_empty());
        emit(&b);
    }
    for parent in [
        "MetaCastCurseOnBlockPlayer",
        "MetaCastOnBlockPlayer",
        "MetaCastOnDodgePlayer",
        "MetaCastOnCritPlayer",
        "MetaCastOnCharmUsePlayer",
    ] {
        if !game().meta_accepts(parent, "DespairPlayer") {
            continue;
        }
        let other = if game().meta_accepts(parent, "SparkPlayer") {
            "SparkPlayer"
        } else {
            "EnfeeblePlayer"
        };
        let mut b = configured(
            &energy_sample(parent, &["DespairPlayer", other], 2),
            "",
            "+41% to Block Chance",
        );
        b.set_charm_charges_per_second(17.);
        for action in [2, 3] {
            b.set_meta_spell(0, action);
            emit(&b);
        }
    }
}
fn energy_cases() {
    // Action 1 is the trigger itself, including when awarded by a passive.
    // Selecting it must retain the socketed spell's Full DPS contribution.
    for (id, spell) in [
        ("MetaCastFireSpellOnHitPlayer", "FireballPlayer"),
        ("MetaCastLightningSpellOnHitPlayer", "SparkPlayer"),
        ("MetaCastCurseOnBlockPlayer", "DespairPlayer"),
        ("MetaCastOnBlockPlayer", "SparkPlayer"),
        ("MetaCastOnCharmUsePlayer", "SparkPlayer"),
    ] {
        let empty = energy_sample(id, &[], 1);
        let stats = empty.calculate();
        assert_eq!(stats.gem_level(), Some(20), "{id}");
        assert!(
            stats.utility.is_some() && stats.energy_trigger.is_none(),
            "{id}"
        );
        emit(&empty);
        let mut b = energy_sample(id, &[spell], 1);
        let parent = b.calculate();
        assert!(
            parent.utility.is_some() && parent.energy_trigger.is_none(),
            "{id}"
        );
        emit(&b);
        b.set_meta_spell(0, 2);
        let child = b.calculate();
        assert_eq!(b.skills()[0].meta_action, Some(2), "{id}");
        assert_eq!(parent.full_dps, child.full_dps, "{id}");
        emit(&b);
    }
    for id in [
        "MetaCastOnDodgePlayer",
        "MetaCastOnCharmUsePlayer",
        "MetaCastOnBlockPlayer",
    ] {
        for (spells, index) in [
            (&["SparkPlayer"][..], 2),
            (&["CometPlayer", "SparkPlayer"][..], 2),
            (&["CometPlayer", "SparkPlayer"][..], 3),
        ] {
            let mut b = energy_sample(id, spells, index);
            let mut gem = b.skills()[0].gems[0].clone();
            for (level, quality) in [(1, 0), (11, 13), (20, 20), (20, 0)] {
                gem.level = level;
                gem.quality = quality;
                b.update_gem(0, 0, &gem);
                emit(&b);
            }
            if id == "MetaCastOnCharmUsePlayer" {
                b.set_charm_charges_per_second(13.4);
            }
            if id == "MetaCastOnBlockPlayer" {
                b = configured(
                    &b,
                    "",
                    if index == 3 {
                        "+43% to Block Chance\n+1450 to Evasion Rating\n+20% Block Chance against Projectiles\nEvasion Rating is doubled against Projectile Attacks\n25% chance to Dodge Attack Hits\n10% chance to Dodge Spells"
                    } else {
                        "+43% to Block Chance\n+1450 to Evasion Rating\n+20% Block Chance against Projectiles"
                    },
                );
                for kind in Build::INCOMING_CATEGORIES {
                    b.set_incoming_category(kind);
                    emit(&b);
                }
            }
            for line in [
                "",
                "Meta Skills gain 45% increased Energy",
                "Meta Skills gain 30% more Energy",
                "25% chance for Trigger skills to refund half of Energy Spent",
                "Trigger skills refund half of Energy spent",
            ] {
                emit(&configured(&b, "", line));
            }
            for link in [
                "SupportBoundlessEnergyPlayer",
                "SupportBoundlessEnergyPlayerTwo",
                "SupportEnergyRetentionPlayer",
            ] {
                let mut linked = b.clone();
                support(&mut linked, link);
                emit(&linked);
            }
        }
    }
    let b = energy_sample("MetaCastOnDodgePlayer", &["SparkPlayer"], 2);
    for (condition, line) in [
        (
            "FullMana",
            "Meta Skills gain 25% increased Energy while on Full Mana",
        ),
        (
            "CritRecently",
            "Meta Skills gain 25% increased Energy if you've dealt a Critical Hit Recently",
        ),
    ] {
        let mut conditional = configured(&b, "", line);
        for active in [false, true] {
            conditional.set_condition(condition, active);
            emit(&conditional);
        }
    }
    // Continuous rolling applies only to trigger distance. The mana
    // cost still reads the player's configured recent action.
    for recent in [false, true] {
        let mut roll = b.clone();
        roll.set_condition("DodgeRolledRecently", recent);
        for distance in [
            "-1 metre to Dodge Roll distance if you've Dodge Rolled Recently",
            "+1 metre to Dodge Roll distance if you've Dodge Rolled Recently\n+2 metres to Dodge Roll distance if you haven't Dodge Rolled Recently",
        ] {
            emit(&configured(
                &roll,
                "",
                &format!(
                    "{distance}\n25% increased Mana Cost Efficiency if you haven't Dodge Rolled Recently"
                ),
            ));
        }
    }
    for change in [
        "+0.1 metres to Dodge Roll distance\n+0.3 metres to Dodge Roll distance",
        "25% faster Dodge Roll",
        "Cannot Dodge Roll or Sprint",
        "44% increased Movement Speed",
        "+1 metre to Dodge Roll distance if you've Dodge Rolled Recently",
        "100% increased Cast Speed",
    ] {
        emit(&configured(&b, "", change));
    }
}
fn sceptre_sample(name: &str, aura: &str, level: u8) -> Build {
    let mut b = Build::default();
    b.set_level(level);
    add_decay_gem(&mut b, "SparkPlayer", 1, None);
    let raw = format!(
        "Rarity: RARE\nAura Test\n{name}\nQuality: 20\nImplicits: 1\nGrants Skill: Level 19 {aura}\n+13 to Spirit\n25% increased Spirit"
    );
    let item = b.add_item(&raw).unwrap();
    b.equip(&item, Some("Weapon 2"));
    b
}
fn sceptre_cases() {
    for (name, aura) in [
        ("Stoic Sceptre", "Discipline"),
        ("Shrine Sceptre", "Purity of Fire"),
        ("Shrine Sceptre", "Purity of Ice"),
        ("Shrine Sceptre", "Purity of Lightning"),
    ] {
        for level in [1, 40, 85, 94] {
            let b = sceptre_sample(name, aura, level);
            for mods in [
                "",
                "+150 to Strength\n+150 to Intelligence",
                "+80 to Intelligence\n+30 to Strength\n+15 to Spirit",
            ] {
                emit(&configured(&b, "", mods));
            }
        }
    }
}
fn banner_cases() {
    let mut spark = stage_sample("SparkPlayer", 1, 0);
    spark.set_enemy("None");
    add_decay_gem(&mut spark, "WarBannerReservationPlayer", 20, None);
    let spark = configured(&spark, "", "+30000 to Armour\n+10000 to Evasion Rating");
    for (id, chance) in [
        ("SupportRefractionPlayer", 11.),
        ("SupportRefractionPlayerTwo", 14.),
    ] {
        let mut b = spark.clone();
        support_or_skill(&mut b, id, Some(1));
        assert_eq!(b.calculate().defence.deflect_chance, chance);
        emit(&b);
        b.set_condition("BannerPlanted", true);
        emit(&configured(
            &b,
            r#"<Input name="bannerValour" number="100" />"#,
            "50% increased Buff Effect",
        ));
        b.select_skill(1);
        assert!(b.calculate().utility.is_some());
        emit(&b);
        b.select_skill(0);
        b.set_group_weapon_sets(1, [false, true, false]);
        assert_eq!(b.calculate().spirit_reservation.reserved, 0);
        emit(&b);
        support_or_skill(&mut b, "SupportRefractionPlayerThree", Some(1));
        let other = b.calculate();
        assert_eq!(other.defence.deflect_chance, 0.);
        assert_eq!(other.exposure, [60.; 3]);
        emit(&b);
        let mut last = b.skills()[1].gems[2].clone();
        last.enabled = false;
        b.update_gem(1, 2, &last);
        assert_eq!(b.calculate().defence.deflect_chance, chance);
        emit(&b);
    }
    let mut both = spark;
    support_or_skill(&mut both, "SupportRefractionPlayerTwo", Some(1));
    add_decay_gem(&mut both, "DreadBannerReservationPlayer", 20, None);
    support_or_skill(&mut both, "SupportRefractionPlayer", Some(2));
    assert_eq!(both.calculate().defence.deflect_chance, 14.);
    emit(&both);
    for id in [
        "WarBannerReservationPlayer",
        "DefianceBannerReservationPlayer",
        "DreadBannerReservationPlayer",
    ] {
        let mut b = attack("Wrapped Quarterstaff", "MeleeQuarterstaffPlayer", false);
        b.set_level(85);
        add_decay_gem(&mut b, id, 20, None);
        let mut b = configured(&b, "", "+2000 to Armour\n+2000 to Evasion Rating");
        let off = b.calculate();
        emit(&b);
        b.set_condition("BannerPlanted", true);
        let on = b.calculate();
        match id {
            "WarBannerReservationPlayer" => {
                assert!(on.attack.as_ref().unwrap().dps > off.attack.unwrap().dps)
            }
            "DefianceBannerReservationPlayer" => {
                assert!(on.armour > off.armour && on.evasion > off.evasion)
            }
            _ => assert_eq!(off.flasks, on.flasks),
        }
        emit(&b);
        let mut boosted = configured(
            &b,
            "",
            "25% increased Aura Effect\n27% increased Skill Effect Duration",
        );
        emit(&boosted);
        // Magnitudes multiply the aura-effect factor even with the
        // attack selected. Check the banner action as well.
        let mut magnified = configured(
            &b,
            "",
            "25% increased Aura Effect\nAura Skills have 25% increased Magnitudes",
        );
        emit(&magnified);
        magnified.select_skill(1);
        emit(&magnified);
        // The Coming Calamity adds to AuraEffect only for banners.
        let mut scoped = configured(
            &b,
            "",
            "25% increased Aura Effect\nBanner Skills have 16% increased Aura Magnitudes",
        );
        emit(&scoped);
        scoped.select_skill(1);
        emit(&scoped);
        if id == "DefianceBannerReservationPlayer" {
            let mut other = sceptre_sample("Stoic Sceptre", "Discipline", 85);
            add_decay_gem(&mut other, id, 20, None);
            let mut both = configured(
                &other,
                "",
                "+2000 to Armour\nBanner Skills have 16% increased Aura Magnitudes",
            );
            let shield = other.calculate().energy_shield;
            assert!(shield > 0);
            for planted in [false, true] {
                both.set_condition("BannerPlanted", planted);
                assert_eq!(both.calculate().energy_shield, shield);
                emit(&both);
            }
        }
        boosted.select_skill(1);
        assert!(
            boosted
                .calculate()
                .utility
                .is_some_and(|a| a.duration.is_some())
        );
        emit(&boosted);
        let mut banner = boosted.skills()[1].gems[0].clone();
        banner.quality = 20;
        boosted.update_gem(1, 0, &banner);
        emit(&boosted);
    }
    for mut b in [
        stage_sample("SparkPlayer", 1, 0),
        minion_sample("SummonSkeletalWarriorsPlayer", 20, 0),
        minion_sample("SummonSkeletalFrostMagesPlayer", 20, 0),
    ] {
        add_decay_gem(&mut b, "WarBannerReservationPlayer", 20, None);
        b.set_condition("BannerPlanted", true);
        emit(&b);
    }
}
fn aura_cases() {
    let mut gemling = ascendancy("Gemling Legionnaire");
    gemling.toggle(14429, 1).unwrap();
    for mut base in [
        stage_sample("FireballPlayer", 1, 0),
        attack("Heavy Bow", "LightningArrowPlayer", false),
    ] {
        base.set_level(85);
        add_decay_gem(&mut base, "ChargeRegulationPlayer", 20, None);
        let mut gem = base.skills()[1].gems[0].clone();
        gem.quality = 20;
        base.update_gem(1, 0, &gem);
        let mut b = configured(
            &base,
            "",
            "+500 to Armour\n+800 to Evasion Rating\n+400 to maximum Energy Shield",
        );
        for counts in [[0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1], [2, 3, 1]] {
            for (i, count) in counts.into_iter().enumerate() {
                b.set_charges(i, count > 0, Some(count));
            }
            emit(&b);
        }
        emit(&configured(&b, "", "25% increased Buff Effect"));
        b.plan = gemling.clone();
        emit(&b);
        b.set_group_weapon_sets(1, [false, true, false]);
        emit(&b);
        b.set_group_enabled(1, false);
        emit(&b);
    }
    for id in ["TimeOfNeedPlayer", "ManaRemnantsPlayer"] {
        let mut b = stage_sample("SparkPlayer", 1, 0);
        add_decay_gem(&mut b, id, 20, None);
        let mut gem = b.skills()[1].gems[0].clone();
        gem.quality = 20;
        b.update_gem(1, 0, &gem);
        let mut b = configured(
            &b,
            "",
            "Regenerate 10 Life per second\nRegenerate 100 Mana per second",
        );
        emit(&b);
        b.plan = gemling.clone();
        emit(&b);
        emit(&configured(&b, "", "25% increased Buff Effect"));
        b.set_group_weapon_sets(1, [false, true, false]);
        emit(&b);
        b.set_group_enabled(1, false);
        emit(&b);
    }

    for mut base in [
        stage_sample("FireballPlayer", 1, 0),
        attack("Heavy Bow", "LightningArrowPlayer", false),
        minion_sample("SummonSkeletalFrostMagesPlayer", 20, 0),
    ] {
        base.set_level(85);
        add_decay_gem(&mut base, "TrinityPlayer", 20, None);
        let mut gem = base.skills()[1].gems[0].clone();
        gem.quality = 20;
        base.update_gem(1, 0, &gem);
        for count in [0, 29, 30, 249, 250, 300, 350] {
            let b = configured(
                &base,
                &format!(r#"<Input name="configResonanceCount" number="{count}"/>"#),
                "",
            );
            emit(&b);
            if count == 300 {
                let mut disabled = b.clone();
                disabled.set_group_enabled(1, false);
                emit(&disabled);
                let mut swapped = b.clone();
                swapped.set_group_weapon_sets(1, [false, true, false]);
                emit(&swapped);
                emit(&configured(
                    &base,
                    r#"<Input name="configResonanceCount" number="300"/>"#,
                    "25% increased Buff Effect",
                ));
            }
        }
    }
    let mut advanced = attack("Heavy Bow", "LightningArrowPlayer", false);
    advanced.set_level(85);
    advanced.plan = ascendancy("Gemling Legionnaire");
    advanced.plan.toggle(14429, 1).unwrap();
    add_decay_gem(&mut advanced, "TrinityPlayer", 10, None);
    let mut gem = advanced.skills()[1].gems[0].clone();
    gem.quality = 20;
    advanced.update_gem(1, 0, &gem);
    let mut advanced = configured(
        &advanced,
        r#"<Input name="configResonanceCount" number="250"/>"#,
        "",
    );
    for element in ["AVERAGE", "FIRE", "LIGHTNING"] {
        advanced.set_random_element(element);
        emit(&advanced);
    }

    let mut reversed = stage_sample("SparkPlayer", 1, 0);
    add_linked_group(
        &mut reversed,
        "PurityOfFirePlayer",
        "SupportVitalityPlayerTwo",
        true,
    );
    emit(&reversed);
    banner_cases();
    for (id, line) in [
        (
            "PurityOfFirePlayer",
            "25% increased Aura Effect\nAuras from your Skills have 20% increased effect on you\n10% increased effect of Auras on you",
        ),
        (
            "DisciplinePlayer",
            "Auras from your Skills have 30% increased effect on you",
        ),
        ("HolyflameLinkPlayer", "20% increased Buff Effect"),
        ("SnipersMarkPlayer", "40% increased effect of your Marks"),
    ] {
        let mut b = minion_sample("SummonSkeletalWarriorsPlayer", 20, 0);
        add_decay_gem(&mut b, id, 20, None);
        b.select_skill(1);
        let mut b = configured(&b, "", line);
        let s = b.calculate();
        assert!(
            s.aura_effect
                .or(s.link_effect)
                .or(s.mark_effect)
                .is_some_and(|m| m > 1.),
            "{id}"
        );
        emit(&b);
        b.select_skill(0);
        emit(&b);
        let mut magnified = configured(&b, "", "Aura Skills have 25% increased Magnitudes");
        emit(&magnified);
        magnified.select_skill(1);
        emit(&magnified);
    }
    for id in [
        "ImpurityPlayer",
        "PurityOfFirePlayer",
        "PurityOfIcePlayer",
        "PurityOfLightningPlayer",
        "DisciplinePlayer",
    ] {
        for (level, q) in [(1, 0), (11, 13), (20, 20)] {
            let mut b = Build::default();
            b.set_level(85);
            add_decay_gem(&mut b, "SparkPlayer", 20, None);
            add_decay_gem(&mut b, id, level, None);
            b.select_skill(0);
            let mut gem = b.skills()[1].gems[0].clone();
            gem.quality = q;
            b.update_gem(1, 0, &gem);
            b.select_skill(1);
            let selected = b.calculate();
            assert_eq!(selected.gem_level(), Some(level as usize), "{id}");
            assert_eq!(selected.utility.unwrap().speed, 0.);
            emit(&b);
            b.select_skill(0);
            emit(&b);
            emit(&configured(
                &b,
                "",
                "+100 to maximum Energy Shield\n80% increased maximum Energy Shield\n30% increased maximum Mana\n+90% to all Elemental Resistances",
            ));
            emit(&configured(
                &b,
                "",
                "Eldritch Battery\n+100 to maximum Energy Shield\n30% increased maximum Mana",
            ));
            support_or_skill(&mut b, "SupportVitalityPlayerTwo", Some(1));
            emit(&b);
            gem.enabled = false;
            b.update_gem(1, 0, &gem);
            emit(&b);
        }
        let mut b = minion_sample("SummonSkeletalWarriorsPlayer", 20, 0);
        add_decay_gem(&mut b, id, 20, None);
        b.select_skill(0);
        emit(&b);
        let mut b = Build::default();
        b.set_level(85);
        add_decay_gem(&mut b, "SparkPlayer", 20, None);
        add_decay_gem(&mut b, id, 5, None);
        add_decay_gem(&mut b, id, 20, None);
        b.select_skill(0);
        emit(&b);
        let swapped = b.xml().replacen(r#"set1="true""#, r#"set1="false""#, 1);
        let mut shifted = b.clone();
        support_or_skill(&mut shifted, "SupportVitalityPlayerTwo", Some(2));
        let xml = shifted
            .xml()
            .replacen(r#"set1="true""#, r#"set1="false""#, 1);
        emit(&Build::import(&xml).unwrap());
        emit(&Build::import(&swapped).unwrap());
    }
}
fn ailment_source_cases() {
    for (base, id, link) in [
        ("", "FrostboltPlayer", "SupportTulsStillnessPlayer"),
        ("", "FireballPlayer", "SupportXophsPyrePlayer"),
        ("", "SparkPlayer", "SupportEshsRadiancePlayer"),
        ("Heavy Bow", "IceShotPlayer", "SupportTulsStillnessPlayer"),
        (
            "Forge Maul",
            "BoneshatterPlayer",
            "SupportUulNetolsEmbracePlayer",
        ),
        (
            "Heavy Bow",
            "LightningArrowPlayer",
            "SupportXophsPyrePlayer",
        ),
    ] {
        let mut b = if base.is_empty() {
            let mut b = Build::default();
            b.set_level(85);
            add_decay_gem(&mut b, id, 20, None);
            b
        } else {
            attack(base, id, true)
        };
        support(&mut b, link);
        b.include_in_full_dps(0, true);
        for config in [
            "",
            r#"<Input name="enemyChaosResist" number="70"/>"#,
            r#"<Input name="enemyChaosResist" number="-35"/>"#,
        ] {
            for modifier in [
                "",
                "All Damage can Freeze",
                "Chaos Damage can Ignite, Chill and Shock",
                "Your Elemental Damage can Shock",
                "Your Fire Damage can Shock but not Ignite",
                "Your Cold Damage can Ignite but not Freeze or Chill",
                "Your Lightning Damage can Freeze but not Shock",
                "Your Physical Damage can Shock\nPhysical Damage from Hits contributes to Chill Magnitude and Freeze Buildup",
                "Your Cold Damage can Ignite\nYour Lightning Damage can Ignite",
            ] {
                emit(&configured(&b, config, modifier));
            }
        }
        support(&mut b, "SupportElementalFocusPlayer");
        emit(&b);
    }
}
fn recent_cases() {
    for (link, condition) in [
        ("SupportPursuitPlayer", "HitProjectileRecently"),
        ("SupportPursuitPlayerTwo", "HitProjectileRecently"),
        ("SupportPursuitPlayerThree", "HitProjectileRecently"),
        ("SupportRetreatPlayer", "HitMeleeRecently"),
        ("SupportRetreatPlayerTwo", "HitMeleeRecently"),
        ("SupportRetreatPlayerThree", "HitMeleeRecently"),
        ("SupportClashPlayer", "EnemyHigherLifePercent"),
        ("SupportMomentumPlayer", "Moved2m"),
    ] {
        let mut b = attack("Shortsword", "ChargedSlashPlayer", true);
        support(&mut b, link);
        for part in 1..=3 {
            b.set_skill_part(0, part);
            for on in [false, true] {
                b.set_condition(condition, on);
                let stats = b.calculate();
                assert!(stats.attack.is_some(), "{link} {part}");
                for (line, eligible) in [
                    ("23% increased Melee Damage", part != 3),
                    ("11% increased Area Damage", part != 3),
                    ("13% increased Projectile Damage", part == 3),
                ] {
                    assert_eq!(
                        stats.applied.iter().any(|(_, text)| text == line),
                        eligible,
                        "{line} part {part}"
                    );
                    assert_eq!(
                        stats.inactive.iter().any(|(_, text)| text == line),
                        !eligible,
                        "{line} part {part}"
                    );
                    assert!(!stats.omitted.iter().any(|(_, text)| text == line));
                }
                emit(&b);
            }
        }
    }
    let mut spell = Build::default();
    spell.set_level(85);
    add_decay_gem(&mut spell, "SparkPlayer", 20, None);
    for mut b in [
        spell.clone(),
        attack("Heavy Bow", "LightningArrowPlayer", true),
    ] {
        support(&mut b, "SupportTempestuousTempoPlayer");
        b.include_in_full_dps(0, true);
        for mask in 0..8 {
            for (i, key) in ["RecentLightningSkill", "RecentColdSkill", "RecentFireSkill"]
                .into_iter()
                .enumerate()
            {
                b.set_condition(key, mask & (1 << i) != 0);
            }
            emit(&b);
        }
    }
    support(&mut spell, "SupportRapidCastingPlayerThree");
    for n in [0, 1, 3, 5, 10, 20] {
        spell.set_skill_counter("multiplierNonInstantSpellCastRecently", n);
        emit(&spell);
    }
    for (base, id, link) in [
        (
            "Forge Maul",
            "VolcanicFissurePlayer",
            "SupportUpheavalPlayer",
        ),
        (
            "Forge Maul",
            "VolcanicFissurePlayer",
            "SupportUpheavalPlayerTwo",
        ),
        (
            "Forge Maul",
            "VolcanicFissurePlayer",
            "SupportKaomsMadnessPlayer",
        ),
        ("Forge Maul", "BoneshatterPlayer", "SupportOverextendPlayer"),
        (
            "Gemini Crossbow",
            "ExplosiveGrenadePlayer",
            "SupportAtzirisImpatiencePlayer",
        ),
        (
            "Basket Trap",
            "ShrapnelTrapThrowPlayer",
            "SupportDelayedReactionPlayer",
        ),
    ] {
        for rolled in [false, true] {
            let mut b = attack(base, id, rolled);
            support(&mut b, link);
            b.include_in_full_dps(0, true);
            assert!(b.calculate().attack.is_some(), "{id} {link}");
            emit(&b);
        }
    }
}

fn duration_cases() {
    for id in [
        "ContagionPlayer",
        "EssenceDrainPlayer",
        "SoulrendPlayer",
        "ProfaneRitualPlayer",
        "SoulExtractionPlayer",
        "TornadoPlayer",
    ] {
        let mut b = decay_build(id, 20);
        support(&mut b, "SupportSwiftAfflictionPlayerThree");
        assert!(b.calculate().spell.is_some(), "{id}");
        for line in [
            "",
            "55% reduced Skill Effect Duration",
            "70% reduced Skill Effect Duration",
            "45% increased Skill Effect Duration",
        ] {
            emit(&configured(&b, "", line));
        }
    }
    for (weapon, id) in [
        ("Forge Maul", "EarthquakePlayer"),
        ("Heavy Bow", "ToxicGrowthPlayer"),
        ("Makeshift Crossbow", "ToxicGrenadePlayer"),
        ("Hardwood Spear", "ExplosiveSpearPlayer"),
    ] {
        let mut b = attack(weapon, id, true);
        support(&mut b, "SupportSwiftAfflictionPlayerThree");
        for (part, _) in game().skill_parts(id) {
            b.set_skill_part(0, part);
            assert!(b.calculate().attack.is_some(), "{id} {part}");
            emit(&b);
            emit(&configured(&b, "", "40% increased Skill Effect Duration"));
        }
    }
    for id in ["LeapSlamPlayer", "BoneshatterPlayer"] {
        let mut b = configured(
            &attack("Forge Maul", id, true),
            "",
            "100% chance to inflict Bleeding",
        );
        b.include_in_full_dps(0, true);
        emit(&b);
        support(&mut b, "SupportBloodCoatingPlayer");
        assert!(b.calculate().attack.is_some());
        emit(&b);
    }
}
fn lucky_cases() {
    for mut b in [
        attack("Forge Maul", "LeapSlamPlayer", true),
        attack("Heavy Bow", "LightningArrowPlayer", true),
        stage_sample("SparkPlayer", 1, 0),
        stage_sample("FireballPlayer", 1, 0),
    ] {
        b.include_in_full_dps(0, true);
        for line in [
            "Your Damage with Hits is Lucky",
            "100% chance for Damage with Hits to be Lucky",
            "100% chance for Damage with Hits to be Lucky\nLeech 5% of Physical Damage as Life\nLeech 3% of Lightning Damage as Mana",
            "Your Damage with Critical Hits is Lucky",
            "Physical Damage with Hits is Lucky",
            "Lightning Damage with Non-Critical Hits is Lucky",
            "20% chance for Damage with Hits to be Lucky",
            "25% chance for Lightning Damage with Hits to be Lucky",
            "80% chance for Damage with Hits to be Lucky\n60% chance for Lightning Damage with Hits to be Lucky",
            "Your Damage with Hits is Lucky\nLeech 5% of Physical Damage as Life\nLeech 3% of Lightning Damage as Mana",
        ] {
            emit(&configured(&b, "", line));
        }
        for (line, condition) in [
            (
                "Damage with Hits is Lucky against Heavy Stunned Enemies",
                "EnemyHeavyStunned",
            ),
            (
                "Damage with Hits is Lucky against Enemies that are on Low Life",
                "EnemyLowLife",
            ),
        ] {
            let mut c = configured(&b, "", line);
            emit(&c);
            c.set_condition(condition, true);
            emit(&c);
        }
        if b.calculate().attack.is_some() {
            for link in ["SupportDefyPlayer", "SupportDefyPlayerTwo"] {
                let mut c = b.clone();
                support(&mut c, link);
                emit(&c);
                c.set_condition("Surrounded", true);
                emit(&c);
            }
        }
    }
}
fn grant_part_cases() {
    for (mut b, link, count) in [
        (
            attack("Wooden Club", "BoneshatterPlayer", true),
            "SupportBladeEruptionPlayer",
            2,
        ),
        (
            attack("Heavy Bow", "PerfectSquallPlayer", true),
            "SupportCatalysingElementsPlayer",
            4,
        ),
        (
            decay_build("EyeOfWinterPlayer", 20),
            "SupportCatalysingElementsPlayer",
            4,
        ),
        (
            attack("Wooden Club", "BoneshatterPlayer", true),
            "SupportShockingRiftPlayer",
            2,
        ),
        (
            decay_build("SparkPlayer", 20),
            "SupportShockingRiftPlayer",
            2,
        ),
    ] {
        support_or_skill(&mut b, link, Some(0));
        b.include_in_full_dps(0, true);
        b.set_skill_part(0, 2);
        let primary = b.skills()[0].part;
        for part in 1..=count {
            b.set_support_action(0, 2);
            b.set_skill_part(0, part);
            let saved = Build::import(&b.xml()).unwrap();
            assert_eq!(saved.skills()[0].part, Some(part), "{link}");
            emit(&saved);
            b.set_support_action(0, 1);
            assert_eq!(b.skills()[0].part, primary);
            emit(&b);
        }
    }
}
fn paired_grant_cases() {
    for (spell, weapon, base, link) in [
        (
            "EntanglePlayer",
            "VineArrowPlayer",
            "Heavy Bow",
            "SupportExplosiveGrowthPlayer",
        ),
        (
            "EntanglePlayer",
            "VineArrowPlayer",
            "Heavy Bow",
            "SupportExplosiveGrowthPlayerTwo",
        ),
        (
            "EyeOfWinterPlayer",
            "PerfectSquallPlayer",
            "Heavy Bow",
            "SupportCatalysingElementsPlayer",
        ),
        (
            "ProfaneRitualPlayer",
            "BoneshatterPlayer",
            "Wooden Club",
            "SupportEmpoweredSparksPlayer",
        ),
        (
            "ProfaneRitualPlayer",
            "BoneshatterPlayer",
            "Wooden Club",
            "SupportEmpoweredSparksPlayerTwo",
        ),
        (
            "SparkPlayer",
            "BoneshatterPlayer",
            "Wooden Club",
            "SupportBoneSpirePlayer",
        ),
        (
            "SparkPlayer",
            "BoneshatterPlayer",
            "Wooden Club",
            "SupportDeadlyCurrentPlayer",
        ),
        (
            "SparkPlayer",
            "BoneshatterPlayer",
            "Wooden Club",
            "SupportStaticShocksPlayer",
        ),
        (
            "SparkPlayer",
            "BoneshatterPlayer",
            "Wooden Club",
            "SupportShockingRiftPlayer",
        ),
    ] {
        for mut b in [decay_build(spell, 20), attack(base, weapon, true)] {
            support_or_skill(&mut b, link, Some(0));
            b.include_in_full_dps(0, true);
            for action in [1, 2] {
                b.set_support_action(0, action);
                assert_eq!(b.support_actions(0).expect(link).0, action);
                emit(&b);
                emit(&configured(
                    &b,
                    "",
                    "30% increased Cast Speed\n50% increased Spell Damage\n28% increased Cooldown Recovery Rate\n40% increased Projectile Damage",
                ));
            }
        }
    }
}
fn gale_cases() {
    let mut b = decay_build("TornadoPlayer", 20);
    support_or_skill(&mut b, "SupportLundarasGalePlayer", Some(0));
    b.include_in_full_dps(0, true);
    for chained in [false, true] {
        if chained {
            support_or_skill(&mut b, "SupportFanTheFlamesPlayerTwo", Some(0));
        }
        for action in 1..=if chained { 3 } else { 2 } {
            b.set_support_action(0, action);
            assert_eq!(b.support_actions(0).unwrap().0, action);
            emit(&b);
            let mut c = configured(
                &b,
                "",
                "35% increased Cast Speed\n66% increased Spell Damage\n42% increased Cooldown Recovery Rate\n40% increased Projectile Damage",
            );
            c.set_condition("EnemyIgnited", true);
            emit(&c);
        }
    }
}
fn extra_weapon_cases() {
    for base in ["Wooden Club", "Forge Maul"] {
        let mut b = attack(base, "InfernalCryPlayer", true);
        b.include_in_full_dps(0, true);
        for action in 1..=2 {
            b.set_support_action(0, action);
            assert_eq!(b.support_actions(0).unwrap().0, action);
            emit(&b);
        }
    }
    for (base, skill, link) in [
        (
            "Wooden Club",
            "BoneshatterPlayer",
            "SupportSevirasWrathPlayer",
        ),
        (
            "Wooden Club",
            "BoneshatterPlayer",
            "SupportLunarBombardmentPlayer",
        ),
        (
            "Wooden Club",
            "RollingSlamPlayer",
            "SupportFistOfKalguurPlayer",
        ),
        (
            "Wooden Club",
            "LeapSlamPlayer",
            "SupportStompingGroundPlayer",
        ),
        (
            "Wooden Club",
            "InfernalCryPlayer",
            "SupportInfernalEmpowermentPlayer",
        ),
        (
            "Glass Shank",
            "ShroudPlayer",
            "SupportExplosiveRetreatPlayer",
        ),
        ("Glass Shank", "ShroudPlayer", "SupportVolatileShadesPlayer"),
    ] {
        for rolled in [false, true] {
            let mut b = attack(base, skill, rolled);
            support_or_skill(&mut b, link, Some(0));
            b.include_in_full_dps(0, true);
            for action in 1..=if skill == "InfernalCryPlayer" { 3 } else { 2 } {
                b.set_support_action(0, action);
                assert_eq!(b.support_actions(0).expect(link).0, action, "{link}");
                if action >= 2 {
                    assert!(b.calculate().attack.is_some(), "{link}");
                }
                emit(&b);
                emit(&configured(
                    &b,
                    "",
                    "+100 to Strength\n60% increased Damage\n30% increased Cooldown Recovery Rate\n25% increased Attack Speed",
                ));
            }
        }
    }
}
fn granted_weapon_cases() {
    for (base, skill, link) in [
        (
            "Wooden Club",
            "BoneshatterPlayer",
            "SupportArmourExplosionPlayer",
        ),
        (
            "Wooden Club",
            "BoneshatterPlayer",
            "SupportArmourImplosionPlayer",
        ),
        (
            "Wooden Club",
            "BoneshatterPlayer",
            "SupportBladeEruptionPlayer",
        ),
        (
            "Hardwood Spear",
            "SpearThrowPlayer",
            "SupportCaltropsPlayer",
        ),
        ("Wooden Club", "BoneshatterPlayer", "SupportDismemberPlayer"),
        (
            "Wooden Club",
            "BoneshatterPlayer",
            "SupportDismemberPlayerTwo",
        ),
        ("Wooden Club", "BoneshatterPlayer", "SupportGougePlayer"),
        (
            "Wooden Club",
            "BoneshatterPlayer",
            "SupportGroundingRodPlayer",
        ),
        (
            "Wooden Club",
            "BoneshatterPlayer",
            "SupportImpalingBladePlayer",
        ),
        (
            "Wooden Club",
            "BoneshatterPlayer",
            "SupportImpalingBladePlayerTwo",
        ),
        (
            "Wooden Club",
            "BoneshatterPlayer",
            "SupportImpalingBladePlayerThree",
        ),
        ("Heavy Bow", "VineArrowPlayer", "SupportPoisonSporesPlayer"),
        (
            "Wooden Club",
            "BoneshatterPlayer",
            "SupportRuneforgedBladesPlayer",
        ),
    ] {
        for rolled in [false, true] {
            let mut b = attack(base, skill, rolled);
            support_or_skill(&mut b, link, Some(0));
            b.include_in_full_dps(0, true);
            for action in [1, 2] {
                b.set_support_action(0, action);
                assert_eq!(b.support_actions(0).expect(link).0, action);
                emit(&b);
            }
        }
    }
}
fn weapon_trigger_cases() {
    for (skill, link) in [
        ("RollingSlamPlayer", "SupportBrambleslamPlayer"),
        ("LeapSlamPlayer", "SupportCraterPlayer"),
        ("BoneshatterPlayer", "SupportVolcanicEruptionPlayer"),
    ] {
        for rolled in [false, true] {
            let mut b = attack("Wooden Club", skill, rolled);
            support_or_skill(&mut b, link, Some(0));
            b.include_in_full_dps(0, true);
            for action in [1, 2] {
                b.set_support_action(0, action);
                assert_eq!(b.support_actions(0).expect(link).0, action);
                emit(&b);
                let mut c = configured(
                    &b,
                    "",
                    "80% increased Attack Speed\n40% increased Cooldown Recovery Rate\n60% increased Fire Damage",
                );
                c.set_condition("EnemyIgnited", true);
                emit(&c);
            }
        }
    }
}
fn meta_grant_cases() {
    let (meta, curse, link) = (
        "MetaCastOnCritPlayer",
        "DespairPlayer",
        "SupportDoedresUndoingPlayer",
    );
    for order in [
        [meta, curse, link],
        [curse, meta, link],
        [link, meta, curse],
    ] {
        let mut b = Build::default();
        b.set_level(85);
        for (i, id) in order.into_iter().enumerate() {
            add_decay_gem(
                &mut b,
                id,
                if id == meta {
                    10
                } else if id == curse {
                    20
                } else {
                    1
                },
                (i > 0).then_some(0),
            );
        }
        b.include_in_full_dps(0, true);
        for mastery in [false, true] {
            if mastery {
                support_or_skill(&mut b, "SupportChaosMasteryPlayer", Some(0));
            }
            for (i, id) in order.into_iter().enumerate() {
                if id == meta {
                    continue;
                }
                assert!(b.meta_choices(0).iter().any(|&(n, name, on)| n == i + 1
                    && on
                    && name
                        == if id == link {
                            "Dark Consequences"
                        } else {
                            "Despair"
                        }));
                b.set_meta_spell(0, i + 1);
                let build = if mastery {
                    configured(&b, "", "+2 to Level of all Chaos Skills")
                } else {
                    b.clone()
                };
                if id == link {
                    assert_eq!(
                        build.calculate().spell.unwrap().level,
                        if mastery { 23 } else { 20 }
                    );
                }
                emit(&build);
            }
        }
    }
}
fn inherited_level_cases() {
    for (skill, link) in [
        ("DespairPlayer", "SupportDoedresUndoingPlayer"),
        ("ElementalWeaknessPlayer", "SupportDoedresUndoingPlayer"),
        ("FireballPlayer", "SupportDoedresUndoingPlayer"),
        ("DespairPlayer", "ViciousHexSupportPlayer"),
        ("DespairPlayer", "SupportDecayingHexPlayer"),
    ] {
        let mut b = decay_build(skill, 20);
        support_or_skill(&mut b, link, Some(0));
        b.include_in_full_dps(0, true);
        for mastery in [false, true] {
            if mastery {
                if skill != "DespairPlayer" {
                    continue;
                }
                support_or_skill(&mut b, "SupportChaosMasteryPlayer", Some(0));
            }
            for action in [1, 2] {
                b.set_support_action(0, action);
                assert_eq!(b.support_actions(0).expect(link).0, action);
                emit(&b);
                let boosted = configured(
                    &b,
                    "",
                    "+2 to Level of all Chaos Skills\n50% increased Cast Speed\nAdds 8 to 11 Fire Damage to Spells",
                );
                emit(&boosted);
                if skill == "DespairPlayer" && mastery && action == 2 {
                    assert_eq!(boosted.calculate().spell.unwrap().level, 23);
                }
            }
        }
    }
}
fn on_use_cases() {
    for (skill, link) in [
        ("SeismicCryPlayer", "SupportCorruptingCryPlayer"),
        ("SeismicCryPlayer", "SupportCorruptingCryPlayerTwo"),
        ("SeismicCryPlayer", "SupportCorruptingCryPlayerThree"),
        ("DespairPlayer", "ViciousHexSupportPlayer"),
        ("DespairPlayer", "SupportImpendingDoomTwoPlayer"),
        ("DespairPlayer", "SupportDecayingHexPlayer"),
    ] {
        for level in [1, 20] {
            let mut b = Build::default();
            b.set_level(85);
            add_decay_gem(&mut b, skill, level, None);
            support_or_skill(&mut b, link, Some(0));
            b.include_in_full_dps(0, true);
            for action in [1, 2] {
                b.set_support_action(0, action);
                assert_eq!(b.support_actions(0).expect(link).0, action);
                emit(&b);
                if link == "SupportDecayingHexPlayer" && action == 1 {
                    let mut disabled = b.clone();
                    let mut gem = disabled.skills()[0].gems[1].clone();
                    gem.global_effect.as_mut().unwrap().1 = false;
                    disabled.update_gem(0, 1, &gem);
                    assert!(disabled.support_actions(0).is_none());
                    emit(&disabled);
                }
                if level == 20 {
                    let xml = b.xml();
                    let i = xml.find("<Gem ").unwrap();
                    let j = i + 1 + xml[i + 1..].find("<Gem ").unwrap();
                    let k = j + xml[j..].find("/>").unwrap() + 2;
                    let reversed = Build::import(&format!(
                        "{}{}{}{}",
                        &xml[..i],
                        &xml[j..k],
                        &xml[i..j],
                        &xml[k..]
                    ))
                    .unwrap();
                    assert_eq!(reversed.support_actions(0).unwrap().1[1], "Main skill");
                    emit(&reversed);
                }
                if level == 20 {
                    emit(&configured(
                        &b,
                        "",
                        "35% increased Cast Speed\n25% increased Cooldown Recovery Rate\n50% increased Skill Effect Duration\n40% increased Area of Effect",
                    ));
                }
            }
        }
    }
}
fn lightning_bolt_cases() {
    let mut meta = energy_sample("MetaCastOnCritPlayer", &["SparkPlayer"], 2);
    support_or_skill(&mut meta, "SupportLivingLightningPlayer", Some(0));
    let choices = meta.meta_choices(0);
    assert_eq!(choices.first(), Some(&(1, "Cast on Critical", true)));
    assert_eq!(choices.len(), 6); // Parent, Spark and four granted actions.
    let stats = meta.calculate();
    assert!(stats.omitted.iter().any(|(name, _)| name == "Living Bolt"));
    assert_eq!(stats.full_dps.unwrap().unavailable, [0]);
    let mut gem = meta.skills()[0].gems[2].clone();
    gem.enabled = false;
    meta.update_gem(0, 2, &gem);
    let stats = meta.calculate();
    assert!(stats.full_dps.unwrap().unavailable.is_empty());
    assert!(!stats.omitted.iter().any(|(name, _)| name == "Living Bolt"));
    emit(&meta);
    for link in [
        "SupportLivingLightningPlayer",
        "SupportLivingLightningPlayerTwo",
    ] {
        for mut b in [
            stage_sample("SparkPlayer", 1, 0),
            attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
            attack("Wooden Club", "BoneshatterPlayer", true),
        ] {
            support(&mut b, link);
            let n = b.support_actions(0).unwrap().1.len();
            assert_eq!(
                n,
                if b.skills()[0].loading.is_some() {
                    6
                } else {
                    5
                }
            );
            for action in 1..=n {
                b.set_support_action(0, action);
                let stats = b.calculate();
                assert!(
                    stats
                        .omitted
                        .iter()
                        .any(|(label, _)| label == "Living Bolt")
                );
                if action == n - 2 || action == n - 1 {
                    assert!(stats.spell.is_none() && stats.attack.is_none());
                } else {
                    emit(&b);
                }
            }
            b.include_in_full_dps(0, true);
            b.set_support_action(0, 1);
            let partial = b.calculate().full_dps.unwrap();
            assert_eq!(partial.unavailable, [0]);
            assert!(partial.total.is_finite() && partial.total > 0.);
            b.remove_gem(0, 1);
            let stats = b.calculate();
            assert!(stats.full_dps.unwrap().unavailable.is_empty());
            assert!(
                !stats
                    .omitted
                    .iter()
                    .any(|(label, _)| label == "Living Bolt")
            );
        }
    }
}
fn triggered_utility_cases() {
    let mut runes = attack("Forge Maul", "LeapSlamPlayer", true);
    runes.include_in_full_dps(0, true);
    support(&mut runes, "SupportConcussiveRunesPlayer");
    assert!(
        runes
            .calculate()
            .omitted
            .iter()
            .any(|(_, reason)| reason.contains("Runic Shockwave"))
    );
    emit(&runes);
    for (skill, link, base) in [
        ("FireballPlayer", "SupportFlamePillarPlayer", ""),
        ("SparkPlayer", "SupportBurstingPlaguePlayer", ""),
        ("SnipersMarkPlayer", "SupportChargedMarkPlayer", ""),
        (
            "BoneshatterPlayer",
            "SupportHaemocrystalsPlayer",
            "Wooden Club",
        ),
        ("SparkPlayer", "SupportReprievePlayer", ""),
        ("FireballPlayer", "SupportSoleraisSpitePlayer", ""),
        ("SparkPlayer", "SupportTrickstersShardPlayer", ""),
        ("BonestormPlayer", "SupportOverchannelPlayer", ""),
        ("SparkPlayer", "SupportKnockbackWavePlayer", ""),
        (
            "LeapSlamPlayer",
            "SupportXibaquasRendingPlayer",
            "Wooden Club",
        ),
    ] {
        let mut b = if base.is_empty() {
            stage_sample(skill, 1, 0)
        } else {
            attack(base, skill, true)
        };
        support(&mut b, link);
        b.include_in_full_dps(0, true);
        for action in 1..=2 {
            b.set_support_action(0, action);
            assert_eq!(b.support_actions(0).expect(link).0, action, "{link}");
            if action == 2 {
                assert!(b.calculate().spell.is_some(), "{link}");
            }
            emit(&b);
            emit(&configured(
                &b,
                "",
                "50% increased Area of Effect\n25% increased Skill Effect Duration\nAdds 10 to 20 Fire Damage to Spells\n50% chance to inflict Bleeding on Hit\n25% increased Cooldown Recovery Rate",
            ));
        }
    }
}
fn stone_cases() {
    for (link, limit) in [
        ("SupportSkitteringStonePlayer", 8),
        ("SupportSkitteringStonePlayerTwo", 12),
        ("", 12),
    ] {
        let mut b = if link.is_empty() {
            stage_sample("TriggeredSkitteringStoneOnSlamPlayer", 1, 0)
        } else {
            let mut b = attack("Wooden Club", "EarthshatterPlayer", true);
            support(&mut b, link);
            emit(&b);
            b.set_support_action(0, 2);
            b
        };
        assert_eq!(b.calculate().stone_limit, Some(limit));
        emit(&b);
        emit(&configured(
            &b,
            "",
            "50% increased Skill Effect Duration\n25% increased Cooldown Recovery Rate",
        ));
        b.include_in_full_dps(0, true);
        assert_eq!(b.calculate().full_dps.unwrap().unavailable, [0]);
    }
}
fn multi_damage_cases() {
    for mut b in [
        decay_build("FireballPlayer", 20),
        attack("Forge Maul", "LeapSlamPlayer", true),
        attack("Heavy Bow", "LightningArrowPlayer", false),
    ] {
        b.include_in_full_dps(0, true);
        for bonus in [
            "50% chance to deal Double Damage",
            "120% chance to deal Triple Damage",
            "Your Critical Hits have a 60% chance to deal Double Damage",
            "50% chance to deal Double Damage\n25% chance to deal Triple Damage\n40% chance to Poison on Hit\n50% chance to inflict Bleeding",
            "120% chance to deal Double Damage\n25% chance to deal Triple Damage",
            "100% chance to deal Double Damage\n100% chance to deal Triple Damage",
        ] {
            emit(&configured(&b, "", bonus));
        }
    }
}
fn thorns_cases() {
    let mut thorns = attack("Wooden Club", "BoneshatterPlayer", true);
    support(&mut thorns, "SupportBarbsPlayer");
    thorns.set_support_action(0, 2);
    let mut plating = thorns.clone();
    plating.set_level(85);
    add_decay_gem(&mut plating, "ScavengedPlatingPlayer", 20, None);
    let mut gem = plating.skills()[1].gems[0].clone();
    gem.quality = 20;
    plating.update_gem(1, 0, &gem);
    for n in [0, 1, 7, 10, 15] {
        let mut b = configured(
            &plating,
            &format!(r#"<Input name="scavengedPlatingStacks" number="{n}"/>"#),
            "+500 to Armour\n11 to 19 Physical Thorns damage",
        );
        emit(&b);
        if n == 15 {
            emit(&configured(&b, "", "25% increased Buff Effect"));
            b.plan = ascendancy("Gemling Legionnaire");
            b.plan.toggle(14429, 1).unwrap();
            emit(&b);
            b.set_support_action(0, 1);
            emit(&b);
            b.set_group_enabled(1, false);
            emit(&b);
            let mut barbs = b.skills()[0].gems[1].clone();
            barbs.enabled = false;
            b.update_gem(0, 1, &barbs);
            emit(&b);
            b.remove_gem(0, 1);
            emit(&b);
        }
    }
    let bonuses = "+100 to Spirit\n11 to 19 Physical Thorns damage\nBody Armour grants 100% increased Thorns damage\nBody Armour grants 15% increased maximum Life\nBody Armour grants 20% increased Strength\nBody Armour grants 30% increased Spirit\nBody Armour grants regenerate 3% of maximum Life per second";
    let mitigation = "Body Armour grants +75% to Fire Resistance\nBody Armour grants +100% of Armour also applies to Chaos Damage\nBody Armour grants +50% of Armour also applies to Elemental Damage\nBody Armour grants 25% of Physical Damage from Hits taken as Fire Damage\nBody Armour grants Hits against you have 100% reduced Critical Damage Bonus\nBody Armour grants Unaffected by Damaging Ailments";
    for rarity in ["", "NORMAL", "MAGIC"] {
        let mut b = thorns.clone();
        if !rarity.is_empty() {
            let armour = b
                .add_item(&format!("Rarity: {rarity}\nSteel Plate"))
                .unwrap();
            b.equip(&armour, Some("Body Armour"));
        }
        emit(&configured(&b, "", bonuses));
        emit(&configured(&b, "", mitigation));
    }
    let mut barrier = attack("Wooden Club", "BoneshatterPlayer", true);
    support(&mut barrier, "SupportBarbsPlayer");
    barrier.set_support_action(0, 2);
    add_decay_gem(&mut barrier, "FlameblastPlayer", 20, None);
    support_or_skill(&mut barrier, "SupportCracklingBarrierPlayer", Some(1));
    barrier.select_skill(0);
    for bonus in ["", "+121 to maximum Mana"] {
        let mut b = configured(&barrier, "", bonus);
        emit(&b);
        b.set_condition("Channelling", true);
        emit(&b);
        b.set_condition("Channelling", false);
        b.set_skill_counter("multiplierChannelling", 2);
        emit(&b);
        let mut gem = b.skills()[1].gems[1].clone();
        gem.enabled = false;
        b.update_gem(1, 1, &gem);
        emit(&b);
    }
    barrier.select_skill(1);
    emit(&barrier);

    for (link, morrigan) in [
        ("SupportQuillburstPlayer", false),
        ("SupportQuillburstPlayer", true),
        ("SupportBarbsPlayer", false),
        ("SupportBarbsPlayerTwo", false),
        ("SupportBarbsPlayerThree", false),
    ] {
        let mut base = attack("Wooden Club", "BoneshatterPlayer", true);
        support(&mut base, link);
        if morrigan {
            support(&mut base, "SupportMorrigansInsight");
        }
        base.include_in_full_dps(0, true);
        for bonus in [
            "",
            "11 to 19 Physical Thorns damage",
            "Gain Physical Thorns damage equal to 8% - 12% of maximum Life",
            "+113 to maximum Life\nGain Physical Thorns damage equal to 10% of maximum Life",
            "12 to 24 Cold Thorns damage\n50% increased Thorns damage",
            "13 to 23 Physical Thorns damage\n40% increased Area Damage\n50% increased Attack Damage",
            "+25% to Thorns Critical Hit Chance\n18 to 28 Physical Thorns damage",
        ] {
            let mut b = configured(&base, "", bonus);
            emit(&b);
            b.set_support_action(0, 2);
            let hit = b.calculate().spell.expect(link);
            assert_eq!(hit.dps > 0., morrigan || !bonus.is_empty());
            emit(&b);
        }
    }
}
fn morrigan_cases() {
    for mut b in [
        decay_build("SparkPlayer", 20),
        attack("Razor Quarterstaff", "IceStrikePlayer", true),
    ] {
        support(&mut b, "SupportMorrigansInsight");
        b.include_in_full_dps(0, true);
        for enabled in [true, false] {
            let mut gem = b.skills()[0].gems[1].clone();
            gem.global_effect.as_mut().unwrap().1 = enabled;
            b.update_gem(0, 1, &gem);
            assert_eq!(b.support_actions(0).is_some(), enabled);
            for frozen in [false, true] {
                b.set_condition("EnemyFrozen", frozen);
                b.set_support_action(0, 1);
                emit(&b);
                if enabled {
                    b.set_support_action(0, 2);
                    assert!(b.calculate().spell.is_some());
                    emit(&b);
                }
            }
        }
    }
}
fn blood_nova_cases() {
    for lvl in [1, 20, 40] {
        let mut b = attack("Wooden Club", "BoneshatterPlayer", true);
        let mut gem = b.skills()[0].gems[0].clone();
        gem.level = lvl;
        b.update_gem(0, 0, &gem);
        support(&mut b, "SupportBloodNovaPlayer");
        b.include_in_full_dps(0, true);
        for part in 1..=2 {
            b.set_support_action(0, 2);
            b.set_skill_part(0, part);
            assert_eq!(b.skills()[0].part, Some(part));
            let hit = b.calculate().spell.expect("Blood Nova");
            assert_eq!(hit.summary.periodic.is_some(), part == 2);
            emit(&b);
            emit(&configured(
                &b,
                "",
                "Adds 10 to 20 Physical Damage to Attacks\n50% increased Attack Damage\n35% increased Area Damage\n25% increased Damage over Time\n20% increased Skill Effect Duration",
            ));
            b.set_support_action(0, 1);
            emit(&b);
        }
    }
}
fn inscription_cases() {
    let mut base = Build::default();
    base.set_level(85);
    add_decay_gem(&mut base, "DespairPlayer", 20, None);
    support(&mut base, "SupportBurningRunesPlayer");
    base.include_in_full_dps(0, true);
    for bonus in [
        "",
        "+101 to maximum Mana",
        "+103 to maximum Mana",
        "100% increased Damage\n20% increased Cast Speed\n+100% to Critical Hit Chance",
        "25% increased Ignite Duration\n20% increased Magnitude of Ailments you inflict",
    ] {
        let mut b = configured(&base, "", bonus);
        b.set_current_mana_percent(25);
        emit(&b);
        b.set_support_action(0, 2);
        let hit = b.calculate().spell.expect("Burning Inscription");
        assert_eq!(hit.average_hit, 0.);
        assert!(hit.ailments.burning.dps > 0.);
        emit(&b);
    }
}
fn persistent_damage_cases() {
    for id in [
        "FlamewalkerPlayer",
        "RadiancePlayer",
        "HarbingerOfMadnessPlayer",
        "TriggeredSandDiskBloodGroundPlayer",
    ] {
        for level in [1, 20] {
            let mut b = Build::default();
            b.set_level(85);
            add_decay_gem(&mut b, id, level, None);
            b.include_in_full_dps(0, true);
            if id == "HarbingerOfMadnessPlayer" {
                let mut normal = b.clone();
                normal.set_enemy("None");
                emit(&normal);
            }
            for mods in [
                "",
                "50% increased Spell Damage",
                "40% increased Area Damage",
                "30% increased Damage over Time",
                "20% increased Physical Damage\n25% increased Fire Damage",
            ] {
                emit(&configured(&b, "", mods));
            }
        }
    }
}
fn herald_cases() {
    for id in [
        "HeraldOfAshPlayer",
        "HeraldOfBloodPlayer",
        "HeraldOfChayulaPlayer",
        "HeraldOfIcePlayer",
        "HeraldOfThunderPlayer",
    ] {
        let mut b = attack("Heavy Bow", id, true);
        b.set_level(85);
        support(&mut b, "SupportDeadlyHeraldsPlayer");
        b.include_in_full_dps(0, true);
        for part in [1, 2] {
            b.set_skill_part(0, part);
            emit(&b);
        }
    }
    for herald in [
        "HeraldOfAshPlayer",
        "HeraldOfBloodPlayer",
        "HeraldOfChayulaPlayer",
        "HeraldOfIcePlayer",
        "HeraldOfThunderPlayer",
    ] {
        let weapon = matches!(herald, "HeraldOfThunderPlayer" | "HeraldOfIcePlayer");
        let unequipped = stage_sample(herald, 1, 0).calculate();
        assert!(unequipped.attack.is_none() && unequipped.spell.is_none());
        for (level, q) in [(1, 0), (20, 0), (20, 20)] {
            let mut b = attack("Heavy Bow", herald, true);
            b.set_level(85);
            let mut g = b.skills()[0].gems[0].clone();
            g.level = level;
            g.quality = q;
            b.update_gem(0, 0, &g);
            b.include_in_full_dps(0, true);
            if herald == "HeraldOfBloodPlayer" && q == 20 {
                let id = b.items()[0].id.clone();
                b.equip(&id, None);
                let disabled = b.calculate();
                assert!(disabled.disabled_reservation.is_some());
                assert_eq!(disabled.gem_level(), Some(1));
                assert_eq!(disabled.gem_quality, Some(0.));
                assert!(disabled.spell.is_none() && disabled.attack.is_none());
                assert_eq!(disabled.full_dps.unwrap().total, 0.);
                emit(&b);
                let mut mixed = b.clone();
                support_or_skill(&mut mixed, "SparkPlayer", None);
                mixed.include_in_full_dps(1, true);
                assert!(mixed.calculate().full_dps.unwrap().total > 0.);
                emit(&mixed);
                b.equip(&id, Some("Weapon 1"));
                assert_eq!(b.calculate().gem_level(), Some(20));
            }
            for part in [1, 2] {
                b.set_skill_part(0, part);
                let stats = b.calculate();
                assert_eq!(
                    (stats.attack.is_some(), stats.spell.is_some()),
                    (weapon, !weapon),
                    "{herald} {level} {q} {part} {:?}",
                    stats.omitted
                );
                emit(&b);
                emit(&configured(
                    &b,
                    "",
                    "50% increased Area of Effect for Attacks\nAdds 4 to 8 Chaos Damage to Attacks\n30% increased Attack Speed",
                ));
            }
        }
    }
}
fn secondary_hit_cases() {
    herald_cases();
    persistent_damage_cases();
    for (id, link) in [
        ("SeismicCryPlayer", "SupportBattershoutPlayer"),
        ("DespairPlayer", "SupportWastingHexPlayer"),
        ("FrostWallPlayer", "SupportCreepingChillPlayer"),
    ] {
        for lvl in [1, 20, 40] {
            let mut b = Build::default();
            b.set_level(85);
            add_decay_gem(&mut b, id, lvl, None);
            support(&mut b, link);
            b.include_in_full_dps(0, true);
            for action in 1..=2 {
                b.set_support_action(0, action);
                assert_eq!(b.support_actions(0).expect(link).0, action);
                if action == 2 {
                    let hit = b.calculate().spell.expect(id);
                    assert!(hit.dps > 0. || hit.dot.is_some_and(|d| d.dps > 0.), "{id}");
                }
                emit(&b);
                emit(&configured(
                    &b,
                    "",
                    "50% increased Spell Damage\n25% increased Damage over Time\n25% increased Skill Effect Duration\n40% increased Damage",
                ));
            }
        }
    }
}
fn granted_hit_cases() {
    for (id, link, weapon) in [
        ("BonestormPlayer", "SupportDeadlyResolvePlayer", ""),
        ("FireballPlayer", "SupportElementalDischargePlayer", ""),
        ("DespairPlayer", "SupportHayoxisBindingPlayer", ""),
        ("CorpseCloudPlayer", "SupportCloudOfVipersPlayer", ""),
        ("FrostWallPlayer", "SupportSplinteringIcePlayer", ""),
        ("GasArrowPlayer", "SupportCloudOfVipersPlayer", "Heavy Bow"),
        (
            "FrozenLocusPlayer",
            "SupportSplinteringIcePlayer",
            "Wrapped Quarterstaff",
        ),
    ] {
        let mut b = if weapon.is_empty() {
            stage_sample(id, 1, 0)
        } else {
            attack(weapon, id, true)
        };
        support_or_skill(&mut b, link, Some(0));
        b.include_in_full_dps(0, true);
        for action in 1..=2 {
            b.set_support_action(0, action);
            assert_eq!(b.support_actions(0).expect(link).0, action, "{id}");
            emit(&b);
            emit(&configured(
                &b,
                "",
                "+5000 to Armour\n60% increased Damage\n25% increased Attack Speed\n40% increased Cast Speed",
            ));
            if link == "SupportElementalDischargePlayer" {
                for bits in 1..=7 {
                    for (i, cond) in ["IgniteConsumed", "FreezeConsumed", "ShockConsumed"]
                        .iter()
                        .enumerate()
                    {
                        b.set_condition(cond, bits & (1 << i) != 0);
                    }
                    emit(&b);
                }
                for cond in ["IgniteConsumed", "FreezeConsumed", "ShockConsumed"] {
                    b.set_condition(cond, false);
                }
            }
        }
    }
}
fn flare_cases() {
    for link in [
        "SupportManaFlarePlayer",
        "SupportManaFlareTwoPlayer",
        "SupportFanTheFlamesPlayer",
        "SupportFanTheFlamesPlayerTwo",
    ] {
        for mut b in [
            stage_sample("SparkPlayer", 1, 0),
            attack("Wrapped Quarterstaff", "GaleStrikePlayer", true),
        ] {
            if link.contains("FanTheFlames") && b.items().is_empty() {
                continue;
            }
            support_or_skill(&mut b, link, Some(0));
            b.include_in_full_dps(0, true);
            b.set_support_action(0, 2);
            assert_eq!(b.support_actions(0).unwrap().0, 2);
            emit(&b);
            b.set_condition("EnemyIgnited", true);
            for n in [0, 50, 100] {
                b.set_current_mana_percent(n);
                emit(&configured(
                    &b,
                    "",
                    "20% increased maximum Mana\n150% increased Critical Hit Chance\n65% increased Attack Speed\n60% increased Cast Speed\n15% increased Cooldown Recovery Rate",
                ));
            }
            b.set_support_action(0, 1);
            emit(&b);
        }
    }
    let mut b = attack("Wrapped Quarterstaff", "GaleStrikePlayer", true);
    for link in [
        "SupportFanTheFlamesPlayer",
        "SupportManaFlarePlayer",
        "SupportBoneShrapnelPlayer",
    ] {
        support_or_skill(&mut b, link, Some(0));
    }
    b.set_condition("EnemyIgnited", true);
    b.include_in_full_dps(0, true);
    for action in 1..=4 {
        b.set_support_action(0, action);
        emit(&b);
    }
}
fn explosion_cases() {
    for (link, cond) in [
        ("SupportBoneShrapnelPlayer", "EnemyPinned"),
        ("SupportFrozenSpitePlayer", "EnemyFrozen"),
        ("SupportFieryDeathPlayer", "EnemyIgnited"),
        ("SupportEonyrsThunderPlayer", "EnemyElectrocuted"),
    ] {
        for mut b in [
            stage_sample("FireballPlayer", 1, 0),
            attack("Heavy Bow", "LightningArrowPlayer", false),
        ] {
            support_or_skill(&mut b, link, Some(0));
            b.include_in_full_dps(0, true);
            for active in [false, true] {
                b.set_condition(cond, active);
                b.set_corpse_life(active.then_some(10000));
                for action in [1, 2] {
                    b.set_support_action(0, action);
                    assert_eq!(b.support_actions(0).unwrap().0, action);
                    emit(&b);
                    if active && action == 2 {
                        emit(&configured(
                            &b,
                            "",
                            "40% increased Cast Speed\n50% increased Spell Damage\nAdds 10 to 20 Fire Damage to Spells",
                        ));
                    }
                }
            }
        }
    }
}
fn critical_weakness_cases() {
    let base = stage_sample("SparkPlayer", 1, 0);
    for line in [
        "Enemies in your Presence gain Critical Weakness every second",
        "Every second, inflicts Critical Weakness on enemies in your Presence for 1 second",
        "Every second, inflicts Critical Weakness on enemies in your Presence for 17 seconds",
        "Applies Critical Weakness to enemies every 1.5 seconds",
        "Inflicts Critical Weakness on Hit",
        "Apply 3 Critical Weakness to Enemies when Consuming a Mark on them",
    ] {
        let b = configured(&base, "", line);
        assert!(b.calculate().applies_critical_weakness);
        emit(&b);
    }
    let mut fire = stage_sample("FireballPlayer", 1, 0);
    let malice = fire
        .add_item("Rarity: NORMAL\nOmen Sceptre\nImplicits: 1\nGrants Skill: Level 15 Malice")
        .unwrap();
    fire.equip(&malice, Some("Weapon 2"));
    for mut b in [
        fire,
        attack("Heavy Bow", "LightningArrowPlayer", false),
        minion_sample("SummonSkeletalStormMagesPlayer", 20, 0),
    ] {
        b.include_in_full_dps(0, true);
        for stacks in [Some(0), Some(1), Some(10), None] {
            b.set_critical_weakness(stacks);
            emit(&configured(&b, "", "200% increased Critical Hit Chance"));
        }
        for count in [
            "",
            r#"<Input name="enemyCriticalWeaknessStacks" number="20"/>"#,
        ] {
            let inputs =
                format!(r#"<Input name="conditionEnemyCriticalWeakness" boolean="true"/>{count}"#);
            emit(&configured(
                &b,
                &inputs,
                "1300% increased Critical Hit Chance",
            ));
        }
    }
}
fn critical_roll_cases() {
    let storm = storm_sample("SparkPlayer", 1);
    for effect in [
        "Bifurcates Critical Hits",
        "Your Critical Hit Chance is Lucky",
        "Inevitable Critical Hits",
    ] {
        emit(&configured(
            &storm,
            "",
            &format!("Trigger Elemental Storm on Critical Hit with Spells\n{effect}"),
        ));
    }
    let mut spell = Build::default();
    spell.set_level(85);
    add_decay_gem(&mut spell, "SparkPlayer", 20, None);
    for mut b in [
        attack("Razor Quarterstaff", "MeleeQuarterstaffPlayer", true),
        attack("Heavy Bow", "LightningArrowPlayer", false),
        attack("Wooden Club", "MeleeMaceMacePlayer", true),
        spell,
    ] {
        b.include_in_full_dps(0, true);
        for effect in [
            "Your Critical Hit Chance is Lucky",
            "Bifurcates Critical Hits",
            "Inevitable Critical Hits",
            "Inevitable Critical Hits\nBifurcates Critical Hits",
            "Your Critical Hit Chance is Lucky\nBifurcates Critical Hits\nInevitable Critical Hits",
        ] {
            for change in [
                "",
                "300% increased Critical Hit Chance",
                "100% reduced Critical Hit Chance",
                "1500% increased Critical Hit Chance",
            ] {
                emit(&configured(
                    &b,
                    "",
                    format!("{effect}\n{change}").trim_end(),
                ));
            }
        }
        for link in [
            "SupportGarukhansResolvePlayer",
            "SupportExcisePlayer",
            "SupportInevitableCriticalsPlayer",
            "SupportInevitableCriticalsPlayerTwo",
        ] {
            let mut b = b.clone();
            if link == "SupportGarukhansResolvePlayer" && b.calculate().spell.is_some() {
                continue;
            }
            support(&mut b, link);
            if link.contains("Inevitable") {
                emit(&b);
                for t in [0, 1, 4, 5, 6, 10, 11, 20] {
                    b.set_skill_counter("SecondsSinceInevitableCrit", t);
                    emit(&b);
                }
            } else {
                for change in [
                    "",
                    "Inevitable Critical Hits",
                    "Your Critical Hit Chance is Lucky",
                    "1500% increased Critical Hit Chance",
                ] {
                    emit(&configured(&b, "", change));
                }
            }
        }
    }
}
fn life_damage_cases() {
    let life_bonus = "12% increased Spell Damage with Spells that cost Life\n46% more Spell Damage with Spells that cost Life";
    for mut b in [
        stage_sample("FireballPlayer", 20, 0),
        stage_sample("FlameblastPlayer", 20, 0),
        decay_build("ContagionPlayer", 20),
        attack("Heavy Bow", "LightningArrowPlayer", true),
    ] {
        b.include_in_full_dps(0, true);
        for cost in [
            "",
            "Skills Cost Life instead of Mana",
            "Skill Mana Costs Converted to Life Costs",
            "15% of Spell Mana Cost Converted to Life Cost",
        ] {
            emit(&configured(
                &b,
                "",
                format!("{life_bonus}\n{cost}").trim_end(),
            ));
        }
    }
    let mut spell = Build::default();
    spell.set_level(85);
    add_decay_gem(&mut spell, "SparkPlayer", 20, None);
    for mut b in [
        attack("Forge Maul", "BoneshatterPlayer", true),
        attack("Heavy Bow", "LightningArrowPlayer", true),
        attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
        spell,
    ] {
        b.include_in_full_dps(0, true);
        let added = "Attacks gain added Physical damage equal to 15% of their Life Cost";
        emit(&configured(
            &b,
            "",
            &format!("Skill Mana Costs Converted to Life Costs\n{added}"),
        ));
        support(&mut b, "SupportAtaluiBloodlettingPlayer");
        let base = b
            .calculate()
            .attack
            .map(|a| a.costs.life)
            .unwrap_or_else(|| b.calculate().spell.unwrap().costs.life);
        emit(&b);
        for life in [19, 20, 21, 39, 40, 399, 400, 420] {
            if life > base {
                let change = format!("+{} to Total Mana Cost", life - base);
                let fixture = configured(&b, "", &change);
                emit(&fixture);
                emit(&configured(&fixture, "", added));
            }
        }
    }
}
fn curse_delay_cases() {
    for skill in [
        "DespairPlayer",
        "EnfeeblePlayer",
        "VulnerabilityPlayer",
        "TemporalChainsPlayer",
        "ElementalWeaknessPlayer",
    ] {
        for quality in [0, 20] {
            let b = stage_sample(skill, 1, quality);
            for line in [
                "",
                "15% faster Curse Activation",
                "20% increased Curse Duration\n20% increased Area of Effect of Curses\nCurse Skills have 15% increased Cast Speed",
                "Double Activation Delay of Curses",
                "Curses have no Activation Delay",
            ] {
                let test = configured(&b, "", line);
                assert!(test.calculate().curse.is_some(), "{skill}");
                emit(&test);
            }
            for link in [
                "SupportRitualisticCursePlayer",
                "SupportCurseEffectPlayer",
                "SupportFocusedCursePlayer",
            ] {
                let mut linked = b.clone();
                support(&mut linked, link);
                assert!(linked.calculate().curse.is_some(), "{skill} + {link}");
                emit(&linked);
                emit(&configured(
                    &linked,
                    "",
                    "20% faster Curse Activation\n30% increased Curse Magnitudes",
                ));
            }
        }
    }
}
fn support_type_cases() {
    for (id, base, grant, dependent) in [
        (
            "ArcPlayer",
            "",
            "SupportArcaneSurgePlayer",
            "ProlongedDurationSupportPlayer",
        ),
        (
            "LightningArrowPlayer",
            "Heavy Bow",
            "SupportPracticalMagicPlayer",
            "CompressedDurationSupportPlayer",
        ),
        (
            "ArcPlayer",
            "",
            "SupportWildfirePlayer",
            "SupportMagnifiedAreaPlayer",
        ),
    ] {
        let second = game().gems.iter().find(|g| g.skill == dependent).unwrap();
        assert!(
            !game().supports_hit(second, Some(id)),
            "{id} should require {grant} for {dependent}"
        );
        for links in [[grant, dependent], [dependent, grant]] {
            let mut b = if base.is_empty() {
                stage_sample(id, 1, 0)
            } else {
                attack(base, id, true)
            };
            for link in links {
                support(&mut b, link);
            }
            assert_eq!(
                b.calculate().linked_supports,
                Some(2),
                "{id} {grant} {dependent}"
            );
            emit(&b);
        }
    }
}
fn link_cost_cases() {
    // One compatible main skill per link. Also require the reference to
    // attach it, including when its cost multiplier is exactly one.
    let mut seen = std::collections::HashSet::new();
    for gem in &game().gems {
        if !game().link_only_support(&gem.skill) || !seen.insert(&gem.skill) {
            continue;
        }
        let (base, id) = [
            ("Heavy Bow", "LightningArrowPlayer"),
            ("Forge Maul", "BoneshatterPlayer"),
            ("", "SparkPlayer"),
            ("", "FireballPlayer"),
            ("Forge Maul", "LeapSlamPlayer"),
            ("Makeshift Crossbow", "ExplosiveGrenadePlayer"),
            ("Clay Trap", "FireTrapThrowPlayer"),
            ("Gemini Crossbow", "GalvanicRoundsAmmoPlayer"),
            ("Forge Maul", "EarthquakePlayer"),
            ("", "DespairPlayer"),
            ("", "FrostBombPlayer"),
            ("Razor Quarterstaff", "FlickerStrikePlayer"),
            ("Razor Quarterstaff", "IceStrikePlayer"),
            ("", "AncestralCryPlayer"),
            ("", "HeartOfIcePlayer"),
            ("", "IceNovaPlayer"),
            ("Montante", "BladePlungePlayer"),
            ("", "BloodstalkerPlayer"),
            ("Gemini Crossbow", "ArtilleryBallistaPlayer"),
            ("", "UnearthPlayer"),
            ("", "AssassinsMarkPlayer"),
            ("Roaring Talisman", "StormhuntPlayer"),
            ("Shortsword", "ChannelledBloodiedBladePlayer"),
            ("Glass Shank", "BladeVortexPlayer"),
            ("Shield", "NightfallSoaringMidnightPlayer"),
            ("Montante", "FangsOfAgnarDividePlayer"),
            ("Roaring Talisman", "BearFuryOfTheMountainPlayer"),
            ("Glass Shank", "ParryDaggerPlayer"),
            ("Razor Quarterstaff", "TempestBellPlayer"),
            ("", "InfernalCryPlayer"),
            ("Forge Maul", "MountedChargePlayer"),
            ("", "PainOfferingPlayer"),
            ("", "TameBeastPlayer"),
            ("", "BeetleSwarmPlayer"),
            ("", "MirrorOfRefractionPlayer"),
            ("", "MetaSpellslingerPlayer"),
            ("", "DemonMagusPlayer"),
            ("", "SquireCompanionPlayer"),
            ("", "SoulCrystalPlayer"),
            ("", "SummonMistRavenPlayer"),
            ("", "SpiritVesselPlayer"),
            ("", "WerewolfPackPlayer"),
            ("", "LightlessStalkerPlayer"),
            ("", "ChayulaClonePlayer"),
            ("", "CulturalBannerEzomytePlayer"),
        ]
        .into_iter()
        .find(|(_, id)| game().supports_hit(gem, Some(id)))
        .unwrap_or_else(|| panic!("choose a support fixture for {}", gem.skill));
        let mut b = match base {
            "" => stage_sample(id, 1, 0),
            "Shield" => {
                let mut b = shield_sample();
                support_or_skill(&mut b, id, None);
                b
            }
            _ => attack(base, id, true),
        };
        support(&mut b, &gem.skill);
        if id == "FireTrapThrowPlayer" {
            // The trigger can reject a link that accepts the throw.
            emit(&b);
            b.set_skill_part(0, 2);
        }
        let stats = b.calculate();
        assert_eq!(
            stats.linked_supports,
            Some(1),
            "{id} {} {:?}",
            gem.skill,
            stats.omitted
        );
        assert!(
            stats.omitted.iter().any(|(name, _)| *name == gem.name),
            "{}",
            gem.name
        );
        emit(&b);
    }
    assert!(!seen.is_empty());
    for (base, id) in [
        ("Heavy Bow", "LightningArrowPlayer"),
        ("Gemini Crossbow", "GalvanicRoundsAmmoPlayer"),
        ("Heavy Bow", "IceShotPlayer"),
    ] {
        let mut b = attack(base, id, true);
        support(&mut b, "SupportHyrrisDrawPlayer");
        assert!(b.calculate().attack.is_some(), "{id}");
        emit(&b);
    }
}
fn fuse_cases() {
    for (base, id) in [
        ("Makeshift Crossbow", "ExplosiveGrenadePlayer"),
        ("Makeshift Crossbow", "ClusterGrenadePlayer"),
        ("Makeshift Crossbow", "FlashGrenadePlayer"),
        ("Forge Maul", "EarthquakePlayer"),
        ("Hardwood Spear", "ExplosiveSpearPlayer"),
        ("Heavy Bow", "ToxicGrowthPlayer"),
        ("", "FrostBombPlayer"),
    ] {
        let b = if base.is_empty() {
            stage_sample(id, 1, 0)
        } else {
            attack(base, id, true)
        };
        for part in 1..=game().skill_parts(id).count().max(1) {
            let mut b = b.clone();
            b.set_skill_part(0, part);
            for link in [
                "",
                "SupportShortFusePlayer",
                "SupportShortFusePlayerTwo",
                "SupportLongFusePlayer",
                "SupportLongFusePlayerTwo",
                "SupportPlannedFusePlayer",
            ] {
                if link == "SupportPlannedFusePlayer" && !id.ends_with("GrenadePlayer") {
                    continue;
                }
                let mut b = b.clone();
                if !link.is_empty() {
                    support(&mut b, link);
                }
                let stats = b.calculate();
                assert!(stats.detonation_time.is_some(), "{id} {link} {part}");
                emit(&b);
                emit(&configured(
                    &b,
                    "",
                    "15% reduced Grenade Detonation Time\n22% increased Detonation Time",
                ));
            }
        }
    }
}
fn temper_cases() {
    for base in ["Wooden Club", "Forge Maul", "Hardwood Spear"] {
        for (level, quality) in [(1, 0), (20, 0), (20, 20)] {
            let mut b = attack(base, "TemperWeaponPlayer", level == 20);
            assert_eq!(game().stage_limit("TemperWeaponPlayer"), Some(4));
            let mut gem = b.skills()[0].gems[0].clone();
            gem.level = level;
            gem.quality = quality;
            gem.stages = Some(if quality > 0 {
                4
            } else if level == 20 {
                2
            } else {
                1
            });
            b.update_gem(0, 0, &gem);
            b.include_in_full_dps(0, true);
            for part in [1, 2] {
                b.set_skill_part(0, part);
                let s = b.calculate();
                assert!(if part == 1 {
                    s.utility.is_some()
                } else {
                    s.attack.is_some()
                });
                emit(&b);
                emit(&configured(
                    &b,
                    "",
                    "22% increased Attack Speed\n40% increased Cast Speed\n15% increased Cooldown Recovery Rate",
                ));
            }
        }
    }
}
fn linked_effect_cases() {
    for (base, id, link) in [
        ("Heavy Bow", "IceShotPlayer", "SupportFreezeforkPlayer"),
        (
            "Heavy Bow",
            "LightningArrowPlayer",
            "SupportStormchainPlayer",
        ),
        ("Heavy Bow", "IceShotPlayer", "SupportSevirasMalicePlayer"),
        ("", "SparkPlayer", "SupportStormchainPlayer"),
        ("", "FrostboltPlayer", "SupportFreezeforkPlayer"),
        ("", "FireballPlayer", "SupportFlamepiercePlayer"),
        ("", "EssenceDrainPlayer", "SupportChaoticFreezePlayer"),
    ] {
        let mut b = if base.is_empty() {
            stage_sample(id, 1, 0)
        } else {
            attack(base, id, true)
        };
        support(&mut b, link);
        assert_eq!(b.calculate().linked_supports, Some(1), "{id} {link}");
        emit(&b);
        emit(&configured(
            &b,
            "",
            "All Damage can Freeze\nYour Elemental Damage can Shock",
        ));
        if link == "SupportChaoticFreezePlayer" {
            add_decay_gem(&mut b, "WeaponGrantedChaosboltPlayer", 20, None);
            b.select_skill(1);
            emit(&b);
        }
    }
    for id in ["PainOfferingPlayer", "SoulOfferingPlayer"] {
        for link in [
            "SupportDanseMacabrePlayer",
            "SupportSacrificalOfferingPlayer",
            "SupportKulemaksDominionPlayer",
        ] {
            let mut b = stage_sample(id, 1, 0);
            support(&mut b, link);
            emit(&b);
            for mut target in [
                stage_sample("FireballPlayer", 1, 0),
                minion_sample("RaiseZombiePlayer", 20, 0),
            ] {
                add_decay_gem(&mut target, id, 20, None);
                support_or_skill(&mut target, link, Some(1));
                target.select_skill(0);
                emit(&target);
                emit(&configured(
                    &target,
                    r#"<Input name="unwillingOfferingPower" number="20"/>"#,
                    "Your Offerings affect you instead of your Minions\nOfferings created by Culling Enemies have 1% increased Effect per Power of Culled Enemy",
                ));
            }
        }
    }
}
fn unique_item(b: &mut Build, name: &str, slot: &str) {
    let raw = game()
        .uniques
        .iter()
        .find(|s| s.lines().next() == Some(name))
        .unwrap();
    let id = b.add_item(&format!("Rarity: UNIQUE\n{raw}")).unwrap();
    b.equip(&id, Some(slot));
}
fn flask_charge_cases() {
    let mut chalice = attack("Wrapped Quarterstaff", "MeleeQuarterstaffPlayer", false);
    chalice.set_level(85);
    unique_item(&mut chalice, "Uhtred's Chalice", "Flask 2");
    let mut chalice = configured(
        &chalice,
        "",
        "+500 to maximum Runic Ward\n10% increased Attack Speed while missing Runic Ward\n20% increased Damage while on Low Runic Ward",
    );
    chalice.set_slot_active("Flask 2", true);
    emit(&chalice);
    for state in ["MissingRunicWard", "LowRunicWard", "NoRunicWard"] {
        let mut sample = chalice.clone();
        sample.set_condition(state, true);
        assert!(sample.condition(state));
        emit(&sample);
        if state == "NoRunicWard" {
            emit(&configured(
                &sample,
                "",
                "Flasks applied to you have 40% increased Effect",
            ));
            sample.set_slot_active("Flask 2", false);
            emit(&sample);
        }
    }
    let mut custom = configured(
        &stage_sample("FireballPlayer", 1, 0),
        "",
        "Lose 5% Life per second while you have no Runic Ward during Effect",
    );
    custom.set_condition("NoRunicWard", true);
    emit(&custom);
    custom.set_condition("UsingFlask", true);
    emit(&custom);
    // Config can force a passive condition without applying the item's recovery.
    for mut b in [
        attack("Wrapped Quarterstaff", "MeleeQuarterstaffPlayer", false),
        stage_sample("FireballPlayer", 1, 0),
    ] {
        let item = b.add_item("Rarity: NORMAL\nUltimate Life Flask").unwrap();
        b.equip(&item, Some("Flask 1"));
        b.set_slot_active("Flask 1", false);
        let lines = "20% increased Attack Damage while you have no Life Flask uses left\n10% increased Attack Speed if you've used a Flask in the past 8 seconds\n20% increased Damage if you've used a Life Flask in the past 8 seconds\n10% increased Cast Speed if you've used a Mana Flask in the past 8 seconds\n15% increased Damage while you have an active Charm";
        for key in [
            "UsingFlask",
            "UsingLifeFlask",
            "UsingManaFlask",
            "NoLifeFlaskUsesLeft",
            "UsingCharm",
        ] {
            let mut sample = configured(&b, "", lines);
            sample.set_condition(key, true);
            assert!(sample.condition(key));
            emit(&sample);
        }
        b.set_slot_active("Flask 1", true);
        emit(&configured(&b, "", lines));
    }
    for link in [
        "SupportAmbrosiaPlayer",
        "SupportAmbrosiaPlayerTwo",
        "SupportConcoctPlayer",
        "SupportConcoctPlayerTwo",
        "SupportUhtredsRitePlayer",
    ] {
        for mut b in [
            stage_sample("FrostBombPlayer", 1, 0),
            attack("Hardwood Spear", "DisengagePlayer", true),
        ] {
            support(&mut b, link);
            let mut b = configured(
                &b,
                "",
                "100% chance to inflict Bleeding\nAdds 5 to 25 Physical Damage to Spells",
            );
            assert_eq!(b.calculate().linked_supports, Some(1), "{link}");
            emit(&b);
            for (slot, resource) in [("Flask 1", "Life"), ("Flask 2", "Mana")] {
                let id = b
                    .add_item(&format!(
                        "Rarity: MAGIC\nUltimate {resource} Flask\n27% increased maximum Charges"
                    ))
                    .unwrap();
                b.equip(&id, Some(slot));
            }
            for (life, mana) in [(false, false), (true, false), (false, true), (true, true)] {
                b.set_slot_active("Flask 1", life);
                b.set_slot_active("Flask 2", mana);
                emit(&b);
            }
        }
    }
    let b = stage_sample("FireballPlayer", 1, 0);
    for line in [
        "Flasks gain 0.33 charges per Second\nLife Flasks gain 0.13 charges per Second\nMana Flasks gain 0.2 Charges per Second",
        "Flasks gain a charge every 3 seconds\nLife Flasks gain 2 Charges every 4 seconds\nMana Flasks gain 3 Charges every 4 seconds\nUtility Flasks gain 5 Charges every 7 seconds",
        "While a Unique Enemy is in your Presence, Flasks gain a Charge every 2 seconds",
        "While a Pinnacle Atlas Boss is in your Presence, Flasks gain a Charge every 4 seconds",
        "Flasks gain 2 Charges per second if you've Hit a Unique Enemy Recently",
        "Flasks applied to you have 8% increased Effect\nCharms applied to you have 10% increased Effect",
    ] {
        for enemy in ["None", "Boss", "Pinnacle", "Uber"] {
            let mut c = configured(&b, "", line);
            c.set_enemy(enemy);
            emit(&c);
            if line.ends_with("Recently") {
                c.set_condition("HitRecently", true);
                emit(&c);
            }
        }
    }
}

fn consumable_cases() {
    flask_charge_cases();
    let sample = || stage_sample("SparkPlayer", 1, 0);
    let equip = |b: &mut Build, slot: &str, raw: &str| {
        let id = b.add_item(raw).unwrap();
        b.equip(&id, Some(slot));
        b.set_slot_active(slot, true);
    };
    for mut b in [sample(), attack("Heavy Bow", "LightningArrowPlayer", false)] {
        add_decay_gem(&mut b, "AlchemistsBoonPlayer", 20, None);
        b.select_skill(0);
        b.plan = ascendancy("Gemling Legionnaire");
        let mut gem = b.skills()[1].gems[0].clone();
        gem.quality = 20;
        b.update_gem(1, 0, &gem);
        equip(&mut b, "Flask 1", "Rarity: NORMAL\nUltimate Life Flask");
        equip(&mut b, "Flask 2", "Rarity: NORMAL\nUltimate Mana Flask");
        emit(&b);
        b.plan.toggle(14429, 1).unwrap();
        for (life, mana) in [(false, false), (true, false), (false, true), (true, true)] {
            b.set_slot_active("Flask 1", life);
            b.set_slot_active("Flask 2", mana);
            emit(&b);
        }
        emit(&configured(&b, "", "25% increased Buff Effect"));
        b.set_group_enabled(1, false);
        emit(&b);
    }
    let belt = "Rarity: RARE\nTest Belt\nRawhide Belt\nImplicits: 1\nHas 2 Charm Slot";
    let mut active = sample();
    equip(&mut active, "Charm 1", "Rarity: NORMAL\nRuby Charm");
    equip(
        &mut active,
        "Flask 1",
        "Rarity: NORMAL\nUltimate Life Flask",
    );
    let conditional = "15% increased Damage while you have an active Charm\n6% increased Movement Speed while you have an active Charm\n60% increased Life and Mana Recovery from Flasks while you have an active Charm";
    emit(&configured(&active, "", conditional));
    equip(&mut active, "Belt", belt);
    emit(&configured(&active, "", conditional));
    active.set_slot_active("Charm 1", false);
    emit(&configured(&active, "", conditional));
    let bonuses = "10% increased Flask and Charm Charges gained\n15% increased Life Flask Charges gained\n25% increased Mana Flask Charges gained\n13% reduced Flask Charges used\n10% reduced Flask Charges used from Mana Flasks\n10% reduced Charm Charges used\n18% increased Charm Effect Duration\n20% increased Flask Effect Duration\nFlasks gain 2 Charges per Second\nCharms gain 0.5 charges per second";
    for (enabled, grant) in [
        (true, ""),
        (false, "Gain Alchemist's Genius when you use a Flask"),
        (true, "Gain Alchemist's Genius when you use a Flask"),
        (
            true,
            "25% chance to gain Alchemist's Genius when you use a Flask\n37% increased effect of Buffs on you",
        ),
    ] {
        let mut b = configured(&active, "", format!("{bonuses}\n{grant}").trim_end());
        b.set_condition("AlchemistsGenius", enabled);
        emit(&b);
    }
    let mut b = sample();
    equip(&mut b, "Belt", belt);
    for (slot, base) in [
        ("Charm 3", "Sapphire Charm"),
        ("Charm 1", "Ruby Charm"),
        ("Charm 2", "Ruby Charm"),
    ] {
        equip(&mut b, slot, &format!("Rarity: NORMAL\n{base}"));
    }
    emit(&b);
    b.set_slot_active("Charm 2", false);
    emit(&b);
    emit(&configured(
        &b,
        "",
        "Charms applied to you have 10% increased Effect",
    ));
    emit(&configured(&b, "", "Cannot use Charms"));
    let xml=b.xml().replace("</Items>",r#"<ItemSet id="2"><Slot name="Belt" itemId="1"/><Slot name="Charm 1" itemId="3" active="false"/></ItemSet></Items>"#).replace(r#"activeItemSet="1""#,r#"activeItemSet="2""#);
    emit(&Build::import(&xml).unwrap());
    let mut b = sample();
    equip(
        &mut b,
        "Flask 1",
        "Rarity: MAGIC\nUltimate Life Flask\nQuality: +17%\n125% increased Amount Recovered\n38% reduced Recovery rate\n22% of Recovery applied Instantly",
    );
    equip(
        &mut b,
        "Flask 2",
        "Rarity: MAGIC\nUltimate Mana Flask\nQuality: +20%\nEffect is not removed when Unreserved Mana is Filled\n25% increased Duration",
    );
    let life = "Life Flask Effects are not removed when Unreserved Life is Filled";
    for low in [false, true] {
        for effect in ["", "Flasks applied to you have 25% increased Effect"] {
            let mut active = sample();
            active.set_condition("LowLife", low);
            equip(
                &mut active,
                "Flask 1",
                "Rarity: MAGIC\nUltimate Life Flask\n56% more Recovery if used while on Low Life",
            );
            equip(
                &mut active,
                "Flask 2",
                "Rarity: NORMAL\nUltimate Mana Flask",
            );
            let mods = format!(
                "{life}\nMana Flask Effects are not removed when Unreserved Mana is Filled\n15% Life Recovery from Flasks also applies to Runic Ward\n+100 to maximum Runic Ward\n{effect}"
            );
            emit(&configured(&active, "", mods.trim_end()));
        }
    }
    for (first, second) in [("Flask 1", "Flask 2"), ("Flask 2", "Flask 1")] {
        let mut active = sample();
        active.set_condition("LowMana", true);
        equip(
            &mut active,
            first,
            "Rarity: MAGIC\nUltimate Mana Flask\n56% more Recovery if used while on Low Mana",
        );
        equip(&mut active, second, "Rarity: NORMAL\nUltimate Life Flask");
        emit(&configured(&active, "", life));
    }
    for (low_life, low_mana) in [(true, false), (false, true), (false, false)] {
        let mut active = b.clone();
        active.set_condition("LowLife", low_life);
        active.set_condition("LowMana", low_mana);
        active.set_slot_active("Flask 2", false);
        let conditional = "Life Flasks used while on Low Life apply Recovery Instantly\nMana Flasks used while on Low Mana apply Recovery Instantly";
        emit(&configured(&active, "", conditional));
        equip(
            &mut active,
            "Belt",
            &format!("{belt}\n20% of Flask Recovery applied Instantly"),
        );
        emit(&configured(
            &active,
            "",
            "Flasks applied to you have 25% increased Effect",
        ));
    }
    for transfer in [
        "Life Recovery from Flasks also applies to Energy Shield",
        "Life Recovery from Flasks applies to Energy Shield instead",
    ] {
        let mut active = b.clone();
        for on in [true, false] {
            active.set_slot_active("Flask 1", on);
            emit(&configured(
                &active,
                "",
                &format!("{life}\n+500 to maximum Energy Shield\n{transfer}"),
            ));
        }
    }
    for (on_belt, on_flask) in [(false, false), (true, false), (false, true)] {
        let mut recovery = sample();
        let instant = "\n20% of Flask Recovery applied Instantly";
        equip(
            &mut recovery,
            "Flask 1",
            &format!(
                "Rarity: MAGIC\nUltimate Life Flask{}",
                if on_flask { instant } else { "" }
            ),
        );
        equip(
            &mut recovery,
            "Belt",
            &format!("{belt}{}", if on_belt { instant } else { "" }),
        );
        emit(&configured(
            &recovery,
            "",
            &format!(
                "{life}\n15% Life Recovery from Flasks also applies to Runic Ward\n+100 to maximum Runic Ward"
            ),
        ));
    }
    emit(&b);
    emit(&configured(&b, "", life));
    for extra in [
        "20% increased Life and Mana Recovery from Flasks\n25% increased Flask Life Recovery rate\n100% more Mana Recovery from Flasks\n50% less Mana Recovery Rate",
        "Life Recovery from Flasks also applies to Energy Shield\n+300 to maximum Energy Shield\n15% Life Recovery from Flasks also applies to Runic Ward\n+100 to maximum Runic Ward\n17% increased Life Recovery rate",
        "Flasks applied to you have 8% increased Effect\n+50% to Chaos Resistance during any Flask Effect",
        "Life Flasks applied to you grant Guard for 4 seconds equal to 8% of the Life Recovery they apply\nUsing a Mana Flask grants Guard equal to 100% of Flask's recovery amount for 4 seconds\n20% increased Flask Effect Duration\nAlso grants 50 Guard",
    ] {
        emit(&configured(&b, "", &format!("{life}\n{extra}")));
    }
    b.set_slot_active("Flask 1", false);
    b.set_slot_active("Flask 2", false);
    emit(&configured(
        &b,
        "",
        &format!("{life}\n+50% to Chaos Resistance during any Flask Effect"),
    ));
    for raw in &game().uniques {
        let mut b = sample();
        let item = pob_core::Item {
            id: String::new(),
            raw: format!("Rarity: UNIQUE\n{raw}"),
            jewel_socket: None,
            slot: None,
        };
        let slot = match item.base_type() {
            Some(("Charm", _)) => {
                equip(&mut b, "Belt", belt);
                "Charm 1"
            }
            Some(("Flask", "Life")) => "Flask 1",
            Some(("Flask", "Mana")) => "Flask 2",
            _ => continue,
        };
        equip(&mut b, slot, &item.raw);
        emit(&configured(
            &b,
            "",
            "+1500 to Armour\n+100 to maximum Runic Ward",
        ));
    }
}

// A representative equipped build per catalogue entry catches unrelated
// changes to metadata, base selection and modifier parsing. Specific skill
// interactions and alternate variants are covered in focused cases below.
fn catalogue_cases() {
    for raw in &game().uniques {
        let name = raw.lines().next().unwrap();
        let item = pob_core::Item {
            id: String::new(),
            raw: format!("Rarity: UNIQUE\n{raw}"),
            jewel_socket: None,
            slot: None,
        };
        let (kind, subtype) = item
            .base_type()
            .unwrap_or_else(|| panic!("Unknown base for {name}"));
        let slot = match kind {
            "Ring" => "Ring 1",
            "Flask" if subtype == "Life" => "Flask 1",
            "Flask" => "Flask 2",
            "Charm" => "Charm 1",
            "Shield" | "Focus" | "Quiver" => "Weapon 2",
            "Wand" | "Staff" | "Sceptre" | "Spear" | "One Hand Mace" | "Two Hand Mace"
            | "Crossbow" | "Bow" | "Talisman" => "Weapon 1",
            "Belt" | "Helmet" | "Body Armour" | "Gloves" | "Boots" | "Amulet" | "Jewel" => kind,
            _ => panic!("Choose a compatible slot for {name} ({kind})"),
        };
        let mut b = match kind {
            "Bow" | "Quiver" => attack("Heavy Bow", "LightningArrowPlayer", true),
            "Crossbow" if raw.contains("Cannot load or fire Ammunition") => {
                attack("Gemini Crossbow", "ExplosiveGrenadePlayer", true)
            }
            "Crossbow" => attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
            "Spear" => attack("Hardwood Spear", "PrimalStrikesPlayer", true),
            "Talisman" => attack("Roaring Talisman", "BearMaulPlayer", true),
            "Staff" if subtype == "Warstaff" => {
                attack("Razor Quarterstaff", "IceStrikePlayer", true)
            }
            "One Hand Mace" | "Two Hand Mace" => attack("Wooden Club", "RollingSlamPlayer", true),
            _ => stage_sample("SparkPlayer", 1, 0),
        };
        let id = b.add_item(&item.raw).unwrap();
        if slot == "Jewel" {
            b.plan.toggle(60735, 2).unwrap();
            b.socket_jewel(&id, Some(60735)).unwrap();
            // The headless tree renderer lacks the artwork for some jewel
            // circles. The Notes tab leaves the same allocated tree active.
            emit_xml(
                &b,
                &b.xml().replace(r#"viewMode="TREE""#, r#"viewMode="NOTES""#),
            );
        } else {
            b.equip(&id, Some(slot));
            emit(&b);
        }
    }
}
fn variant_weapon_cases() {
    for skill in ["GalvanicRoundsAmmoPlayer", "RollingSlamPlayer"] {
        let base = if skill == "RollingSlamPlayer" {
            "Wooden Club"
        } else {
            "Gemini Crossbow"
        };
        let mut b = attack(base, skill, true);
        unique_item(&mut b, "Ryslatha's Coil", "Belt");
        emit(&configured(
            &b,
            "",
            "20% chance to Poison on Hit\nCauses Bleeding on Hit",
        ));
    }
    for name in [
        "Voll's Protector",
        "The Surrender",
        "Hand of Wisdom and Action",
        "Seeing Stars",
        "Redemption",
    ] {
        let (base, skill, slot) = match name {
            "Redemption" => ("Gemini Crossbow", "ExplosiveGrenadePlayer", "Weapon 1"),
            "Seeing Stars" => ("Wooden Club", "RollingSlamPlayer", "Weapon 1"),
            "Hand of Wisdom and Action" => ("Heavy Bow", "LightningArrowPlayer", "Gloves"),
            "The Surrender" => ("Wooden Club", "RollingSlamPlayer", "Weapon 2"),
            _ => ("Heavy Bow", "IceShotPlayer", "Body Armour"),
        };
        let mut b = attack(base, skill, true);
        unique_item(&mut b, name, slot);
        emit(&b);
        emit(&configured(
            &b,
            "",
            "+183 to Dexterity\n+193 to Intelligence\n22% increased Cooldown Recovery Rate",
        ));
    }
}
fn weapon_effect_cases() {
    for name in [
        "The Burden of Shadows",
        "Sanguine Diviner",
        "The Whispering Ice",
    ] {
        for skill in ["SparkPlayer", "FireballPlayer", "FlameblastPlayer"] {
            let mut b = stage_sample(skill, 1, 0);
            unique_item(&mut b, name, "Weapon 1");
            emit(&b);
            b.set_enemy("None");
            emit(&configured(
                &b,
                "",
                "25% increased Cost of Skills\n+4 to Total Mana Cost",
            ));
        }
    }
    for name in ["Brutus' Lead Sprinkler", "Serle's Grit"] {
        let mut b = attack("Wooden Club", "RollingSlamPlayer", true);
        unique_item(&mut b, name, "Weapon 1");
        emit(&b);
        for n in [22, 23, 150] {
            emit(&configured(&b, "", &format!("+{n} to Strength")));
        }
    }
    for name in ["Hysseg's Claw", "Fury of the King"] {
        for skill in ["BearMaulPlayer", "WolfShredPlayer"] {
            let mut b = attack("Roaring Talisman", skill, true);
            unique_item(&mut b, name, "Weapon 1");
            emit(&b);
            b.set_enemy_distance(45);
            emit(&configured(
                &b,
                r#"<Input name="multiplierSummonedMinion" number="3"/>"#,
                "+140 to Strength\n+120 to Dexterity",
            ));
        }
    }
}
fn weapon_hit_cases() {
    for (name, base, skill) in [
        ("Brynhand's Mark", "Wooden Club", "RollingSlamPlayer"),
        ("Chainsting", "Hardwood Spear", "PrimalStrikesPlayer"),
        ("Frostbreath", "Wooden Club", "RollingSlamPlayer"),
        ("Marohi Erqi", "Wooden Club", "RollingSlamPlayer"),
        ("Quecholli", "Wooden Club", "RollingSlamPlayer"),
        ("Shyaba", "Wooden Club", "RollingSlamPlayer"),
        ("Skysliver", "Hardwood Spear", "PrimalStrikesPlayer"),
        (
            "Splinter of Lorrata",
            "Hardwood Spear",
            "PrimalStrikesPlayer",
        ),
        ("The Sentry", "Razor Quarterstaff", "IceStrikePlayer"),
        ("Trephina", "Wooden Club", "RollingSlamPlayer"),
        ("Twisted Empyrean", "Wooden Club", "RollingSlamPlayer"),
        ("Tidebreaker", "Wooden Club", "RollingSlamPlayer"),
    ] {
        let mut b = attack(base, skill, true);
        unique_item(&mut b, name, "Weapon 1");
        emit(&b);
        b.set_condition("EnemyHeavyStunned", true);
        emit(&configured(
            &b,
            "",
            "+904 to maximum Mana\nAdds 5 to 20 Physical Damage to Attacks",
        ));
    }
    let mut b = attack("Wooden Club", "MeleeMaceMacePlayer", false);
    unique_item(&mut b, "Brynhand's Mark", "Weapon 1");
    unique_item(&mut b, "Frostbreath", "Weapon 2");
    emit(&b);
    b.set_condition("EnemyCrushed", true);
    emit(&b);
}
fn legacy_item_cases() {
    let raw = game()
        .uniques
        .iter()
        .find(|s| s.starts_with("Mageblood\n"))
        .unwrap();
    for ids in [
        [1, 2, 3, 4],
        [5, 6, 7, 8],
        [9, 10, 11, 12],
        [13, 14, 1, 1],
        [9, 9, 9, 9],
        [6, 6, 7, 7],
        [2, 2, 6, 11],
        [9, 10, 14, 9],
    ] {
        let mut item = format!("Rarity: UNIQUE\n{raw}");
        for (i, field) in [
            "Variant",
            "Alt Variant",
            "Alt Variant Two",
            "Alt Variant Three",
        ]
        .iter()
        .enumerate()
        {
            item = item.replace(
                &format!("Selected {field}: {}", i + 1),
                &format!("Selected {field}: {}", ids[i]),
            );
        }
        let mut b = stage_sample("SparkPlayer", 1, 0);
        let id = b.add_item(&item).unwrap();
        b.equip(&id, Some("Belt"));
        emit(&b);
        emit(&configured(
            &b,
            "",
            "+260 to Armour\n+155 to Evasion Rating\n+100% to all Elemental Resistances",
        ));
    }
    let mut b = stage_sample("SparkPlayer", 1, 0);
    unique_item(&mut b, "The Black Doubt", "Body Armour");
    for full in [false, true] {
        b.set_condition("FullLife", full);
        emit(&b);
        emit(&configured(
            &b,
            "",
            "+119 to maximum Mana\n50% increased Life Recovery Rate\nRegenerate 10 Life per second",
        ));
        emit(&configured(
            &b,
            "",
            "Zealot's Oath\nRegenerate 10 Life per second",
        ));
    }
}
fn projectile_item_cases() {
    for skill in ["SparkPlayer", "FrostboltPlayer", "ArcPlayer"] {
        for slot in ["Ring 1", "Ring 2"] {
            let mut b = stage_sample(skill, 1, 0);
            unique_item(&mut b, "Snakepit", slot);
            emit(&b);
            support(&mut b, "SupportForkPlayer");
            b.set_skill_counter("skillForkCount", 1);
            b.set_skill_counter("skillChainCount", 1);
            emit(&b);
        }
    }
    for name in ["Slivertongue", "Periphery"] {
        for skill in ["LightningArrowPlayer", "IceShotPlayer"] {
            let mut b = attack("Heavy Bow", skill, true);
            unique_item(&mut b, name, "Weapon 1");
            emit(&b);
            b.set_skill_counter("skillForkCount", 1);
            b.set_skill_counter("skillPierceCount", 1);
            emit(&b);
            unique_item(&mut b, "Snakepit", "Ring 1");
            emit(&b);
        }
    }
    for mut b in [
        stage_sample("SparkPlayer", 1, 0),
        attack("Heavy Bow", "LightningArrowPlayer", true),
    ] {
        unique_item(&mut b, "Hateforge", "Gloves");
        emit(&b);
        b.set_rage(15);
        emit(&b);
    }
}
fn block_item_cases() {
    // Renly's Training replaces the base for the player, preserving the item's own block.
    for mut b in [stage_sample("FireballPlayer", 1, 0), shield_sample()] {
        b.plan = ascendancy("Warbringer");
        emit(&b);
        b.plan.toggle(23005, 1).unwrap();
        emit(&b);
        for added in [5, 40] {
            emit(&configured(
                &b,
                r#"<Input name="enemyDamageType" string="SpellProjectile"/>"#,
                &format!(
                    "{added}% chance to Block\n40% increased Block chance\nRecover 5% of Life when you Block\n1% increased Damage per 1% Chance to Block"
                ),
            ));
        }
    }
    let mut focus = stage_sample("FireballPlayer", 1, 0);
    unique_item(&mut focus, "Threaded Light", "Weapon 2");
    for spirit in [0, 19, 20, 39, 40] {
        emit(&configured(
            &focus,
            "",
            &format!("+{spirit} to Spirit\n2% increased Cast Speed per 20 Spirit"),
        ));
    }
    let mut bow = attack("Heavy Bow", "LightningArrowPlayer", false);
    let id = bow.add_item("Rarity: RARE\nTest\nHeavy Bow\nQuality: 20\nImplicits: 0\nHits with this weapon have 2 to 4 Added Physical Damage per 10 Spirit\n1% increased Attack Speed per 20 Spirit").unwrap();
    bow.equip(&id, Some("Weapon 1"));
    for spirit in [0, 9, 10, 20] {
        emit(&configured(&bow, "", &format!("+{spirit} to Spirit")));
    }
    for b in [stage_sample("FrostboltPlayer", 1, 0), bow] {
        for block in [0, 19, 20, 90] {
            emit(&configured(
                &b,
                "",
                &format!(
                    "{block}% chance to Block\n1% increased Damage per 1% Chance to Block\n1% increased Cold Damage per 1% Chance to Block Attack Damage\n8% increased Spell Damage per 5% Chance to Block Attack Damage\n+1% to Critical Damage Bonus per 1% Chance to Block Attack Damage"
                ),
            ));
        }
    }
    for name in ["Chernobog's Pillar", "Rondel de Ezo"] {
        for skill in ["SparkPlayer", "FireballPlayer"] {
            let mut b = stage_sample(skill, 1, 0);
            unique_item(&mut b, name, "Weapon 2");
            emit(&b);
            emit(&configured(
                &b,
                "",
                "10% chance to Block\n50% increased Block chance",
            ));
            b.set_enemy("None");
            emit(&b);
        }
    }
    for skill in ["LightningArrowPlayer", "IceShotPlayer"] {
        let mut b = attack("Heavy Bow", skill, true);
        unique_item(&mut b, "Ironbound", "Weapon 1");
        emit(&b);
        emit(&configured(&b, "", "+1500 to Armour\n10% chance to Block"));
        let item = b
            .add_item("Rarity: RARE\nArmour Chest\nChampion Cuirass\nQuality: 18\nImplicits: 0")
            .unwrap();
        b.equip(&item, Some("Body Armour"));
        emit(&b);
        emit(&configured(
            &b,
            "",
            "10% chance to Block\n75% increased Armour",
        ));
    }
}
fn mitigation_item_cases() {
    let mut b = stage_sample("SparkPlayer", 1, 0);
    let armour = "+2000 to Armour\n+150 to maximum Energy Shield";
    for enabled in [false, true] {
        b.set_condition("HaveEnergyShield", enabled);
        b.set_condition("LowEnergyShield", !enabled);
        for line in [
            "Defend with 120% of Armour while not on Low Energy Shield",
            "Defend with 175% of Armour while you have Energy Shield",
            "Defend with 175% of Armour while you have Energy Shield\nDefend with 200% of Armour while you have Energy Shield",
        ] {
            emit(&configured(&b, "", &format!("{armour}\n{line}")));
        }
    }
    for mode in ["MIN", "AVERAGE", "MAX"] {
        b.set_armour_calculation_mode(mode);
        for line in [
            "10% chance to Defend with 200% of Armour",
            "10% chance to Defend with 200% of Armour\nDefend with 175% of Armour while you have Energy Shield",
            "37% chance to Defend with 180% of Armour",
            "100% chance to Defend with double Armour",
        ] {
            let build = configured(&b, "", &format!("{armour}\n{line}"));
            assert_eq!(build.armour_calculation_mode(), mode);
            emit(&build);
        }
    }
    for name in ["Silks of Veneration", "The Mutable Star"] {
        let mut b = stage_sample("SparkPlayer", 1, 0);
        unique_item(&mut b, name, "Body Armour");
        emit(&b);
        for current in [0, 35, 100, 150] {
            b.set_current_shield_percent(current);
            emit(&b);
            emit(&configured(
                &b,
                "",
                "+350 to maximum Energy Shield\n+700 to Armour\n+30% of Armour also applies to Lightning Damage",
            ));
        }
    }
    for name in ["Goregirdle", "Skin of the Loyal"] {
        let mut b = stage_sample("SparkPlayer", 1, 0);
        unique_item(
            &mut b,
            name,
            if name == "Goregirdle" {
                "Belt"
            } else {
                "Body Armour"
            },
        );
        emit(&b);
        for bonus in [
            "",
            "+135% to Fire Resistance\n+90% to Cold Resistance\n+38% to Lightning Resistance\n+17% to Chaos Resistance",
            "78% additional Physical Damage Reduction",
        ] {
            emit(&configured(
                &b,
                "",
                format!(
                    "+1200 to Armour\n+400 to Evasion Rating\n+150 to maximum Energy Shield\n{bonus}"
                ).trim_end(),
            ));
        }
    }
}
fn presence_item_cases() {
    let mut fire = stage_sample("FireballPlayer", 1, 0);
    unique_item(&mut fire, "Xoph's Blood", "Amulet");
    for distance in [40, 41] {
        fire.set_enemy_distance(distance);
        emit(&fire);
        emit(&configured(
            &fire,
            "",
            "Enemies in your Presence have -12% to all Elemental Resistances\nEnemies in your Presence have +20% to Lightning Resistance\nEnemies in your Presence have -10% to Cold Resistance\nEnemies in your Presence have -17% to Chaos Resistance\nAdds 10 to 20 Cold Damage\nAdds 15 to 35 Lightning Damage\nAdds 8 to 45 Chaos Damage",
        ));
    }
    let penalties = "Enemies in your Presence have 75% reduced Life Regeneration rate\nTargets Cursed by you have 50% reduced Life Regeneration Rate\nTargets Cursed by you have at least 15% of Life Reserved";
    let mut caster = configured(&stage_sample("SparkPlayer", 1, 0), "", penalties);
    for (distance, rate) in [(40, -75.), (41, 0.)] {
        caster.set_enemy_distance(distance);
        assert_eq!(caster.calculate().enemy_regeneration[0], rate);
        emit(&caster);
    }
    for gems in [
        vec!["DespairPlayer"],
        vec!["SnipersMarkPlayer"],
        vec!["DespairPlayer", "SnipersMarkPlayer"],
    ] {
        let mut b = caster.clone();
        for gem in gems {
            add_decay_gem(&mut b, gem, 20, None);
        }
        b.select_skill(0);
        for (distance, rate) in [(40, -125.), (41, -50.)] {
            b.set_enemy_distance(distance);
            assert_eq!(b.calculate().enemy_regeneration[0], rate);
            emit(&b);
        }
    }
    let mut dual = attack("Wooden Club", "MeleeMaceMacePlayer", true);
    add_decay_gem(&mut dual, "DespairPlayer", 20, None);
    dual.select_skill(0);
    emit(&configured(
        &dual,
        "",
        "Targets Cursed by you have 50% reduced Mana Regeneration Rate\nEnemies in your Presence have 40% reduced Energy Shield Regeneration Rate",
    ));

    let mut b = minion_sample("SummonSkeletalSnipersPlayer", 20, 0);
    support(&mut b, "SupportInfernalLegionPlayer");
    let before = b.calculate();
    let ally = "Allies in your Presence Regenerate 95.7 Life per second\nAllies in your Presence deal 40% increased Damage";
    let enhanced = configured(&b, "", ally);
    let stats = enhanced.calculate();
    assert_eq!(stats.life_regen, before.life_regen);
    let minion = stats.minion.unwrap();
    assert_eq!(minion.life_regen, 95.7);
    assert!(minion.dps > before.minion.unwrap().dps);
    emit(&enhanced);
    let blocked = configured(&enhanced, "", "Your Aura Buffs do not affect Allies");
    assert_eq!(blocked.calculate().minion.unwrap().life_regen, 0.);
    emit(&blocked);
    let mut player = attack("Forge Maul", "LeapSlamPlayer", true);
    player.include_in_full_dps(0, true);
    let check = configured(
        &player,
        "",
        &format!("{ally}\nIncreases and Reductions to Minion Damage also affect you"),
    );
    assert_eq!(
        check.calculate().full_dps.unwrap().total,
        player.calculate().full_dps.unwrap().total
    );
    emit(&check);
    let mut doubled = stage_sample("SparkPlayer", 1, 0);
    unique_item(&mut doubled, "Alpha's Howl", "Helmet");
    for line in [
        "Enemies in your Presence are Blinded",
        "Enemies in your Presence are Blinded\nPresence Radius is doubled",
    ] {
        let mut b = configured(&doubled, "", line);
        for distance in [80, 81] {
            b.set_enemy_distance(distance);
            let stats = b.calculate();
            assert_eq!(stats.presence_radius_metres, 8.);
            assert_eq!(stats.blind_effect.is_some(), distance == 80);
            emit(&b);
        }
    }
    let mut bow = attack("Heavy Bow", "LightningArrowPlayer", true);
    support(&mut bow, "SupportDefyPlayer");
    for enemies in [3, 4] {
        let mut b = configured(
            &bow,
            "",
            &format!(
                "10% increased Movement Speed while Surrounded\nRequire {enemies} fewer enemies to be Surrounded\n25% increased Surrounded Area of Effect\n20% increased Presence Area of Effect"
            ),
        );
        for distance in [33, 34] {
            b.set_enemy_distance(distance);
            let s = b.calculate();
            assert_eq!(s.surrounded, enemies == 4 && distance == 33);
            emit(&b);
        }
    }
    for name in ["Sandstorm Visage", "Vestige of Darkness"] {
        let mut b = attack("Heavy Bow", "LightningArrowPlayer", false);
        b.set_level(85);
        support(&mut b, "SupportBlindsidePlayer");
        unique_item(&mut b, name, "Helmet");
        for distance in [40, 41] {
            b.set_enemy_distance(distance);
            assert_eq!(b.calculate().blind_effect.is_some(), distance == 40);
            emit(&b);
        }
        b.set_condition("EnemyBlinded", true);
        emit(&b);
    }
    for (name, slot) in [
        ("Perfidy", "Body Armour"),
        ("Blood Price", "Helmet"),
        ("Doryani's Prototype", "Body Armour"),
        ("The Coming Calamity", "Body Armour"),
        ("Evergrasping Ring", "Ring 1"),
    ] {
        let mut b = stage_sample("SparkPlayer", 1, 0);
        unique_item(&mut b, name, slot);
        for distance in [20, 40, 41, 49] {
            b.set_enemy_distance(distance);
            emit(&b);
        }
        b.set_enemy_distance(20);
        emit(&configured(
            &b,
            r#"<Input name="enemyPhysicalDamage" number="1800"/>"#,
            "+130% to Lightning Resistance\nCulling Strike",
        ));
    }
    let mut b = stage_sample("FireballPlayer", 1, 0);
    b.set_condition("EnemyIntimidated", true);
    emit(&b);
    unique_item(&mut b, "Perfidy", "Body Armour");
    emit(&b);
    let mut b = minion_sample("SummonSkeletalReaversPlayer", 20, 0);
    unique_item(&mut b, "Evergrasping Ring", "Ring 1");
    emit(&b);
    let mut b = stage_sample("SparkPlayer", 1, 0);
    unique_item(&mut b, "Hyrri's Ire", "Body Armour");
    emit(&b);
    b.set_condition("BeenHitRecently", true);
    emit(&b);
    unique_item(&mut b, "Gamblesprint", "Boots");
    emit(&b);
    for speed in [0, 10, 40] {
        b.set_gamblesprint_speed(speed);
        emit(&b);
    }
}
fn granted_reservation_cases() {
    for skill in ["SparkPlayer", "FireballPlayer", "FlameblastPlayer"] {
        let mut b = stage_sample(skill, 1, 0);
        support_or_skill(&mut b, "ArchmagePlayer", None);
        for level in [1, 20] {
            let mut gem = b.skills()[1].gems[0].clone();
            gem.level = level;
            b.update_gem(1, 0, &gem);
            emit(&b);
            emit(&configured(
                &b,
                "",
                "+497 to maximum Mana\n25% increased Cost of Skills",
            ));
        }
    }
    for (distance, area) in [
        (40, ""),
        (41, ""),
        (41, "20% increased Presence Area of Effect"),
    ] {
        let mut b = stage_sample("SparkPlayer", 1, 0);
        unique_item(&mut b, "The Coming Calamity", "Body Armour");
        b.set_enemy_distance(distance);
        emit(&configured(&b, "", area));
    }
    for name in ["The Coming Calamity", "Cospri's Will"] {
        let mut b = stage_sample("SparkPlayer", 1, 0);
        unique_item(&mut b, name, "Body Armour");
        emit(&b);
        emit(&configured(
            &b,
            "",
            "+80 to Spirit\n20% increased Reservation Efficiency of Skills",
        ));
    }
    for (base, name) in [
        ("Absent Amulet", "Archmage"),
        ("Lament Amulet", "Arctic Armour"),
        ("Portent Amulet", "Wolf Pack"),
        ("Gold Amulet", "Arctic Armour"),
    ] {
        let mut b = stage_sample("SparkPlayer", 1, 0);
        let id = b
            .add_item(&format!(
                "Rarity: RARE\nTest Grant\n{base}\nImplicits: 0\nGrants Skill: Level 20 {name}"
            ))
            .unwrap();
        b.equip(&id, Some("Amulet"));
        emit(&b);
        if name == "Archmage" {
            for links in [
                "",
                r#"<Gem skillId="SupportAtzirisCommunionPlayer" nameSpec="Atziri's Communion" level="1" quality="0" enabled="true" />"#,
            ] {
                let xml=b.xml().replace("</SkillSet>",&format!(r#"<Skill slot="Amulet" enabled="true"><Gem skillId="SupportClarityPlayer" nameSpec="Clarity I" level="1" quality="0" enabled="true" />{links}</Skill></SkillSet>"#));
                emit(&Build::import(&xml).unwrap());
            }
        }
    }
}
fn resource_spell_cases() {
    for skill in [
        "SparkPlayer",
        "FireballPlayer",
        "UnearthPlayer",
        "FlameblastPlayer",
    ] {
        for name in ["Rathpith Globe", "Threaded Light"] {
            let mut b = stage_sample(skill, 1, 0);
            unique_item(&mut b, name, "Weapon 2");
            emit(&b);
            let mut scaled = configured(
                &b,
                "",
                "+109 to Spirit\n+595 to maximum Life\n18% increased maximum Life\n25% increased Cost of Skills",
            );
            emit(&scaled);
            if skill == "SparkPlayer" || skill == "FireballPlayer" {
                support_or_skill(
                    &mut scaled,
                    if skill == "SparkPlayer" {
                        "SupportStormchainPlayer"
                    } else {
                        "SupportFlamepiercePlayer"
                    },
                    Some(0),
                );
                emit(&scaled);
            }
        }
    }
    let b = stage_sample("UnearthPlayer", 1, 0);
    emit(&configured(
        &b,
        "",
        "+5000 to maximum Life\n100% chance to inflict Bleeding on Hit\nNon-Channelling Spells have 3% increased Magnitude of Ailments per 100 maximum Life",
    ));
}
fn ailment_item_cases() {
    for name in ["Blistering Bond", "Blackflame"] {
        let mut b = attack("Wooden Club", "RollingSlamPlayer", true);
        unique_item(&mut b, name, "Ring 1");
        for config in [
            "",
            r#"<Input name="enemyFireResist" number="15"/><Input name="enemyChaosResist" number="65"/>"#,
        ] {
            emit(&configured(
                &b,
                config,
                "Adds 100 to 200 Fire Damage\nCauses Bleeding on Hit",
            ));
        }
        if name == "Blistering Bond" {
            emit(&configured(
                &b,
                "",
                "75% of Damage Converted to Fire Damage\nDeal no Non-Fire Damage\nCauses Bleeding on Hit",
            ));
        }
    }
    for b in [
        stage_sample("SparkPlayer", 1, 0),
        stage_sample("FireballPlayer", 1, 0),
        stage_sample("FrostboltPlayer", 1, 0),
        attack("Heavy Bow", "LightningArrowPlayer", true),
    ] {
        for (name, slot) in [
            ("Plaguefinger", "Gloves"),
            ("The Three Dragons", "Helmet"),
            ("The Prisoner's Manacles", "Gloves"),
            ("Sine Aequo", "Gloves"),
            ("Nightscale", "Gloves"),
            ("Beyond Reach", "Weapon 2"),
        ] {
            if name == "Beyond Reach" && b.calculate().attack.is_none() {
                continue;
            }
            let mut test = b.clone();
            unique_item(&mut test, name, slot);
            emit(&test);
            if name == "Nightscale" {
                test.set_condition("CritRecently", true);
                emit(&test);
            } else {
                emit(&configured(
                    &test,
                    "",
                    "Gain 16% of Damage as Extra Cold Damage\nGain 24% of Damage as Extra Fire Damage\nGain 23% of Damage as Extra Chaos Damage\n45% increased Freeze Buildup",
                ));
            }
        }
    }
}
fn critical_item_cases() {
    for mut b in [
        stage_sample("SparkPlayer", 1, 0),
        attack("Heavy Bow", "LightningArrowPlayer", true),
        stage_sample("FireballPlayer", 1, 0),
    ] {
        b.include_in_full_dps(0, true);
        for (name, slot) in [
            ("Northpaw", "Gloves"),
            ("Beacon of Azis", "Amulet"),
            ("Choir of the Storm", "Amulet"),
            ("Maligaro's Virtuosity", "Gloves"),
            ("Ungil's Harmony", "Amulet"),
            ("Atsak's Sight", "Helmet"),
        ] {
            let mut test = b.clone();
            unique_item(&mut test, name, slot);
            emit(&test);
            emit(&configured(
                &test,
                "",
                "+18% to Critical Hit Chance\n+50% to Critical Damage Bonus\n25% increased Critical Damage Bonus\nGain 18% of Damage as Extra Chaos Damage",
            ));
        }
        for mods in [
            "Your Critical Damage Bonus is 250%\nBifurcates Critical Hits",
            "Your Critical Damage Bonus is 250%\nInevitable Critical Hits",
            "Critical Hits ignore non-negative Enemy Monster Elemental Resistances",
        ] {
            emit(&configured(&b, "", mods));
        }
    }
}
fn unique_defence_cases() {
    for (name, slot) in [
        ("Calgyra's Arc", "Weapon 2"),
        ("Irongrasp", "Body Armour"),
        ("Veil of the Night", "Helmet"),
        ("Decree of Acuity", "Helmet"),
        ("The Auspex", "Body Armour"),
        ("Ashrend", "Body Armour"),
        ("Astramentis", "Amulet"),
        ("Legionstride", "Boots"),
        ("Fairgraves' Curse", "Weapon 1"),
    ] {
        let mut b = if name == "Calgyra's Arc" {
            stage_sample("SparkPlayer", 1, 0)
        } else {
            attack("Heavy Bow", "LightningArrowPlayer", true)
        };
        unique_item(&mut b, name, slot);
        emit(&b);
        if matches!(
            name,
            "Ashrend" | "Astramentis" | "Legionstride" | "Fairgraves' Curse"
        ) {
            for category in Build::INCOMING_CATEGORIES {
                let mut varied = configured(&b, "", "+1234 to Armour\n20% reduced Damage taken");
                varied.set_incoming_category(category);
                emit(&varied);
            }
        }
    }
    for mods in [
        "You are Blind",
        "You are Blind\nCannot be Blinded",
        "Iron Will\n+47 to Strength",
        "You have no Elemental Resistances\n+30% to all Elemental Resistances",
    ] {
        let b = stage_sample("SparkPlayer", 1, 0);
        emit(&configured(
            &b,
            "",
            &format!("+600 to Evasion Rating\n{mods}"),
        ));
    }
    for base in ["Ruby", "Emerald", "Sapphire"] {
        let mut b = stage_sample("SparkPlayer", 1, 0);
        for (socket, kind) in [(60735, base), (31683, "Sapphire")] {
            let raw = game()
                .uniques
                .iter()
                .find(|s| s.starts_with(&format!("Grand Spectrum\n{kind}\n")))
                .unwrap();
            let id = b.add_item(&format!("Rarity: UNIQUE\n{raw}")).unwrap();
            b.plan.toggle(socket, 2).unwrap();
            b.socket_jewel(&id, Some(socket)).unwrap();
            emit(&b);
        }
        b.plan.toggle(31683, 2).unwrap();
        emit(&b);
    }
}
fn matching_bases() {
    for property in [
        "",
        "Base Type Id: Metadata/Items/Armours/Shields/FourShieldDex11",
        "Base Type Id: Metadata/Items/Armours/Shields/FourShieldDex3Endgame",
        "Requires Level 65, 91 Dex",
        "LevelReq: 65",
        "Requires Level 54, 77 Dex",
        "Base Type Id: Metadata/Items/Armours/Shields/FourShieldDex11\nRequires Level 65, 91 Dex",
    ] {
        let mut b = stage_sample("SparkPlayer", 1, 0);
        let id=b.add_item(&format!("Rarity: RARE\nMatched Shield\nOrnate Buckler\n{property}\nImplicits: 1\nGrants Skill: Parry\n80% increased Evasion Rating")).unwrap();
        b.equip(&id, Some("Weapon 2"));
        emit(&b);
    }
    for property in [
        "",
        "Base Type Id: Metadata/Items/Weapons/OneHandWeapons/OneHandMaces/FourOneHandMace14Verisium1",
        "Base Type Id: Metadata/Items/Weapons/OneHandWeapons/OneHandMaces/FourOneHandMace14Verisium2",
        "Physical Damage: 106-178 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 2.01 (augmented)",
        "Physical Damage: 176-293 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.67 (augmented)",
    ] {
        let mut b = attack("Wooden Club", "MeleeMaceMacePlayer", false);
        let id=b.add_item(&format!("Rarity: RARE\nGrim Smasher\nRuneforged Kalguuran Forgehammer\n{property}\nImplicits: 1\nHas 3 Sockets\n15% increased Attack Speed\n80% increased Physical Damage")).unwrap();
        b.equip(&id, Some("Weapon 1"));
        emit(&b);
    }
}
fn resource_item_cases() {
    for (name, slot) in [
        ("Atziri's Disdain", "Helmet"),
        ("Geofri's Sanctuary", "Body Armour"),
        ("Ghostwrithe", "Body Armour"),
        ("Mask of the Stitched Demon", "Helmet"),
        ("Gloamgown", "Body Armour"),
        ("Greymake", "Helmet"),
        ("Enfolding Dawn", "Body Armour"),
        ("The Everlasting Gaze", "Amulet"),
        ("Arvil's Wheel", "Weapon 2"),
        ("Aurseize", "Gloves"),
    ] {
        let mut b = stage_sample("SparkPlayer", 1, 0);
        let raw = game()
            .uniques
            .iter()
            .find(|s| s.lines().next() == Some(name))
            .unwrap();
        let id = b.add_item(&format!("Rarity: UNIQUE\n{raw}")).unwrap();
        b.equip(&id, Some(slot));
        emit(&b);
        emit(&configured(
            &b,
            "",
            "+21 to Strength\n+17 to Intelligence\n+63 to maximum Energy Shield\n23% increased maximum Energy Shield\n17% increased maximum Life\n15% increased maximum Mana\nRecover 3% of maximum Life on Kill",
        ));
        emit(&configured(&b, "", "Converts all Energy Shield to Mana"));
    }
    for mods in [
        "Gain no inherent bonuses from Attributes",
        "Gain no inherent bonuses from Dexterity",
        "Gain no inherent bonus from Strength",
        "Inherent bonuses gained from Attributes are doubled",
        "Dexterity's Accuracy bonus instead grants +9 to Accuracy Rating per Dexterity",
        "Gain 40% of Maximum Mana as Armour",
        "Gain 23% of Evasion Rating as extra Armour",
        "35% of Maximum Life Converted to Energy Shield\nGain 13% of maximum Life as Extra maximum Energy Shield",
        "Gain 13% of maximum Mana as Extra maximum Energy Shield\n20% of maximum Mana Converted to Energy Shield",
    ] {
        let b = attack("Heavy Bow", "LightningArrowPlayer", true);
        emit(&configured(
            &b,
            "",
            &format!("+15 to all Attributes\n+276 to Evasion Rating\n{mods}"),
        ));
    }
}
fn focus_cases() {
    let mut b = stage_sample("FireballPlayer", 1, 0);
    let class = game()
        .classes
        .iter()
        .find(|c| c.name == "Sorceress")
        .unwrap();
    b.plan = Plan::new(class.id).unwrap();
    b.plan
        .select_ascendancy(
            class
                .ascendancies
                .iter()
                .position(|a| a.name == "Disciple of Varashta")
                .unwrap()
                + 1,
        )
        .unwrap();
    let focus=b.add_item("Rarity: RARE\nTest Focus\nTwig Focus\nQuality: 20\nImplicits: 0\n+93 to maximum Energy Shield\n41% increased Energy Shield\n+11 to Intelligence\n+11 to Intelligence\n+15% to Cold Resistance\n15% increased Spell Damage\n15% increased Spell Damage\n19% increased Cast Speed\nAdds 3 to 17 Fire Damage to Spells").unwrap();
    b.equip(&focus, Some("Weapon 2"));
    let wand = b
        .add_item("Rarity: RARE\nTest Wand\nAttuned Wand\nImplicits: 0\n37% increased Spell Damage")
        .unwrap();
    let staff = b
        .add_item(
            "Rarity: RARE\nTest Staff\nVoltaic Staff\nImplicits: 0\n37% increased Spell Damage",
        )
        .unwrap();
    b.equip(&wand, Some("Weapon 1"));
    emit(&b);
    b.plan.toggle(20701, 1).unwrap();
    emit(&b);
    b.equip(&staff, Some("Weapon 1"));
    emit(&b);
    b.set_item_weapon_set(2);
    emit(&b);
}

fn quiver_cases() {
    let mut b = attack("Crude Bow", "LightningArrowPlayer", false);
    let quiver = b.add_item("Rarity: RARE\nTest\nBroadhead Quiver\nImplicits: 0\nAdds 3 to 19 Cold Damage to Attacks\nAdds 5 to 14 Physical Damage\n+17 to Dexterity\n+17 to Dexterity\n+95 to Accuracy Rating\n+21% to Critical Damage Bonus\n13% increased Attack Speed\n15% increased Rarity of Items found\n+27 to maximum Life").unwrap();
    b.equip(&quiver, Some("Weapon 2"));
    emit(&b);
    emit(&configured(
        &b,
        "",
        "35% increased bonuses gained from Equipped Quiver",
    ));
    unique_item(&mut b, "Widowhail", "Weapon 1");
    emit(&b);
    let other = b
        .add_item("Rarity: NORMAL\nHeavy Bow\nImplicits: 0")
        .unwrap();
    b.equip(&other, Some("Weapon 1 Swap"));
    b.set_item_weapon_set(2);
    emit(&b);
    b.equip(&quiver, Some("Weapon 2 Swap"));
    emit(&configured(
        &b,
        "",
        "35% increased bonuses gained from Equipped Quiver",
    ));
    b.set_item_weapon_set(1);
    emit(&b);
    let mut spell = stage_sample("FireballPlayer", 1, 0);
    unique_item(&mut spell, "Widowhail", "Weapon 1");
    let id=spell.add_item("Rarity: RARE\nTest\nFire Quiver\nImplicits: 0\nAdds 4 to 18 Fire Damage to Attacks\nAdds 3 to 14 Cold Damage\n+23% to Fire Resistance\n+20% to Critical Damage Bonus").unwrap();
    spell.equip(&id, Some("Weapon 2"));
    emit(&spell);
}

fn jewellery_cases() {
    let mut b = stage_sample("FireballPlayer", 1, 0);
    let a=b.add_item("Rarity: RARE\nTest\nRuby Ring\nImplicits: 0\n16% increased Rarity of Items found\n16% increased Rarity of Items found\n16% increased Rarity of Items found\n+12% to Chaos Resistance\n+26% to Chaos Resistance").unwrap();
    let other=b.add_item("Rarity: RARE\nTest\nSapphire Ring\nImplicits: 0\n+15 to Intelligence\n+12 to maximum Life\n12% increased Spell Damage\n14% increased Spell Damage").unwrap();
    let amulet=b.add_item("Rarity: RARE\nTest\nGold Amulet\nImplicits: 0\n+12% to Fire Resistance\n+26% to Fire Resistance\n16% increased Rarity of Items found").unwrap();
    b.equip(&amulet, Some("Amulet"));
    for (left, right) in [(&a, &other), (&other, &a)] {
        b.equip(left, Some("Ring 1"));
        b.equip(right, Some("Ring 2"));
        for mods in [
            "30% increased bonuses gained from left Equipped Ring",
            "80% increased bonuses gained from right Equipped Ring",
            "80% increased bonuses gained from Equipped Rings",
            "30% increased bonuses gained from Equipped Rings and Amulets\n50% increased bonuses gained from left Equipped Ring",
        ] {
            emit(&configured(&b, "", mods));
        }
    }
}

fn ascendancy(name: &str) -> Plan {
    let (class, index) = game()
        .classes
        .iter()
        .find_map(|c| {
            c.ascendancies
                .iter()
                .position(|a| a.name == name)
                .map(|i| (c.id, i + 1))
        })
        .unwrap();
    let mut plan = Plan::new(class).unwrap();
    plan.select_ascendancy(index).unwrap();
    plan
}

fn ascendancy_notable_cases() {
    // Keep gear and the main spell fixed across paths. Supply each pool
    // and defence so conversions and threshold modifiers have a base.
    let mut spell = Build::default();
    spell.set_level(85);
    add_decay_gem(&mut spell, "FireballPlayer", 18, None);
    ascendancy_paths(&spell);
}

fn ascendancy_attack_cases() {
    ascendancy_paths(&attack("Forge Maul", "RollingSlamPlayer", true));
    ascendancy_paths(&crossbow_sample());
}
fn ascendancy_minion_cases() {
    ascendancy_paths(&minion_sample("SummonSkeletalWarriorsPlayer", 18, 0));
}

fn passive_loadout(base: &Build) -> Build {
    configured(
        base,
        "",
        "+114 to maximum Life\n+121 to maximum Mana\n+242 to maximum Energy Shield\n+620 to Armour\n+410 to Evasion Rating\n+45% to all Elemental Resistances\n+33% to Chaos Resistance\n+110 to Spirit",
    )
}

fn unlock_passive(plan: &mut Plan, node: &pob_core::Node) -> Option<()> {
    for &id in &node.prerequisites {
        if plan.contains(id) {
            continue;
        }
        unlock_passive(plan, game().node(id)?)?;
        plan.toggle(id, 1).ok()?;
    }
    Some(())
}

fn passive_path_cases() {
    // Compare actual allocations from the nearest starting point, including
    // every intermediate passive. Shared starts need only one representative.
    let mut starts = std::collections::BTreeSet::new();
    let mut roots = Vec::new();
    for class in &game().classes {
        if !starts.insert(class.start) {
            continue;
        }
        let build = match class.name.as_str() {
            "Witch" => stage_sample("FireballPlayer", 1, 0),
            "Ranger" => attack_sample(),
            "Duelist" => crossbow_sample(),
            "Shadow" => attack("Razor Quarterstaff", "IceStrikePlayer", true),
            "Warrior" => attack("Forge Maul", "RollingSlamPlayer", true),
            "Druid" => minion_sample("SummonSkeletalWarriorsPlayer", 18, 0),
            name => panic!("choose a representative skill for {name}"),
        };
        let mut b = passive_loadout(&build);
        b.plan = Plan::new(class.id).unwrap();
        roots.push(b);
    }
    let mut count = 0;
    for n in &game().nodes {
        if n.ascendancy.is_some()
            || !matches!(n.kind, pob_core::Kind::Notable | pob_core::Kind::Keystone)
        {
            continue;
        }
        let Some((plan, base)) = roots
            .iter()
            .filter_map(|b| {
                let mut plan = b.plan.clone();
                if n.prerequisites.contains(&5571) {
                    let oracle = ascendancy("Oracle");
                    if plan.class().id != oracle.class().id {
                        return None;
                    }
                    plan = oracle;
                }
                if !n.prerequisites.is_empty() {
                    assert!(plan.preview(n.id).is_none());
                }
                unlock_passive(&mut plan, n)?;
                plan.toggle(n.id, 1).ok()?;
                Some((plan, b))
            })
            .min_by_key(|(plan, _)| plan.points())
        else {
            continue;
        };
        let mut b = base.clone();
        if let Some(&first) = n.prerequisites.first() {
            let mut refund = plan.clone();
            refund.toggle(first, 1).unwrap();
            assert!(!refund.contains(n.id), "{} must lose {}", n.id, first);
            assert!(refund.preview(n.id).is_none());
        }
        b.plan = plan;
        assert!(b.plan.contains(n.id));
        emit(&b);
        count += 1;
    }
    assert_eq!(count, 1081, "review the reachable passive tree");
}

fn ascendancy_paths(base: &Build) {
    let base = passive_loadout(base);
    for node in &game().nodes {
        let Some(name) = node.ascendancy.as_deref() else {
            continue;
        };
        if node.kind != pob_core::Kind::Notable {
            continue;
        }
        let mut b = base.clone();
        b.plan = ascendancy(name);
        unlock_passive(&mut b.plan, node).unwrap();
        if let Some((parent, effect)) = node.requires_variant {
            let Some(effect) = effect else {
                assert!(b.plan.preview(node.id).is_none());
                continue;
            };
            b.plan.toggle(parent, 1).unwrap();
            b.plan.choose_variant(parent, effect).unwrap();
        }
        b.plan
            .toggle(node.id, 1)
            .unwrap_or_else(|e| panic!("{name} {} {e}", node.id));
        b.sync_tree_skills();
        b.select_skill(0);
        if b.plan.contains(9988) {
            let stats = b.calculate();
            assert!(stats.smith_notables.is_some());
            assert!(
                stats
                    .applied
                    .iter()
                    .any(|(_, line)| line.contains("Connected Notable"))
            );
        }
        emit(&b);
        for (effect, _) in node.variants.iter().skip(1) {
            b.plan.choose_variant(node.id, *effect).unwrap();
            b.sync_tree_skills();
            emit(&b);
        }
    }
}

fn tree_grant_cases() {
    // Allocate the real path. Some ascendancies add a second skill on
    // the way to the target, so select by source rather than group order.
    let mut granted = std::collections::BTreeSet::new();
    for node in &game().nodes {
        let Some(name) = node.ascendancy.as_deref() else {
            continue;
        };
        let mut b = Build::default();
        b.plan = ascendancy(name);
        if !b
            .plan
            .effect(node)
            .stats
            .iter()
            .any(|s| s.starts_with("Grants Skill: "))
        {
            continue;
        }
        b.plan.toggle(node.id, 1).unwrap();
        b.set_level(85);
        let Some(i) = b.skills().iter().position(|s| s.tree_node == Some(node.id)) else {
            // Some displayed grant lines have no ExtraSkill in ModCache.
            continue;
        };
        let weapon = b
            .add_item("Rarity: NORMAL\nForge Maul\nImplicits: 0")
            .unwrap();
        b.equip(&weapon, Some("Weapon 1"));
        b.select_skill(i);
        granted.insert(b.skills()[i].gems[0].skill.clone());
        emit(&b);
        if node.id == 38601 {
            let mut disabled = b.clone();
            add_decay_gem(&mut disabled, "FireballPlayer", 15, None);
            disabled.select_skill(disabled.skills().len() - 1);
            for enabled in [true, false, true] {
                disabled.set_group_enabled(i, enabled);
                assert_eq!(disabled.calculate().defence.elemental_aegis > 0., enabled);
                emit(&disabled);
            }
            for expanded in [false, true] {
                if expanded {
                    b.plan.toggle(6935, 1).unwrap();
                    b.sync_tree_skills();
                }
                for custom in [
                    "+300 to Armour\n+151 to Evasion Rating",
                    "+40000 to Armour",
                    "+812 to Armour\n50% of Physical Damage taken as Fire\n10% of Damage taken Recouped as Life",
                    "+531 to Evasion Rating\n+20% to Quality of all Skills",
                ] {
                    let mut ward = configured(&b, "", custom);
                    ward.set_guard_amount(75);
                    emit(&ward);
                }
            }
        }
        if node.id == 34567 {
            for custom in [
                "+57% to Chaos Resistance",
                "-30% to Chaos Resistance",
                "Chaos Resistance is doubled",
            ] {
                emit(&configured(&b, "", custom));
            }
        }
    }
    assert_eq!(granted.len(), 56, "review the passive skill catalog");
    // Changing Warband keeps the granting node, but swaps the granted
    // skill. Returning to the original choice must restore its support.
    let mut war = Build::default();
    war.plan = ascendancy("Master at Arms");
    war.set_level(85);
    let weapon = war
        .add_item("Rarity: NORMAL\nForge Maul\nImplicits: 0")
        .unwrap();
    war.equip(&weapon, Some("Weapon 1"));
    war.plan.toggle(635, 1).unwrap();
    let mut previous = None;
    for (choice, child, skill) in [
        (19007, 52449, "RedbladeForgePlayer"),
        (19993, 40578, "MutewindTempestPlayer"),
        (20051, 2349, "BrinerotConduitPlayer"),
        (19007, 52449, "RedbladeForgePlayer"),
    ] {
        war.plan.choose_variant(635, choice).unwrap();
        if let Some(old) = previous {
            assert!(!war.plan.contains(old));
            assert!(war.plan.preview(old).is_none());
        }
        war.plan.toggle(child, 1).unwrap();
        war.sync_tree_skills();
        let i = war
            .skills()
            .iter()
            .position(|s| s.tree_node == Some(635))
            .unwrap();
        assert_eq!(war.skills()[i].gems[0].skill, skill);
        war.select_skill(i);
        if previous.is_none() {
            add_decay_gem(&mut war, "SupportMeleePhysicalDamagePlayer", 1, Some(i));
        }
        assert_eq!(
            war.skills()[i].gems.len(),
            if choice == 19007 { 2 } else { 1 }
        );
        if choice == 19007 {
            assert_eq!(
                war.skills()[i].gems[1].skill,
                "SupportMeleePhysicalDamagePlayer"
            );
        }
        let xml = war.xml();
        let legacy = xml.replace(
            &format!(r#"<VariantOverride effectId="{choice}" nodeId="635" />"#),
            "",
        );
        assert_ne!(legacy, xml);
        assert_eq!(
            Build::import(&legacy).unwrap().plan.variant(635),
            Some(choice)
        );
        emit(&war);
        war = Build::import(&xml).unwrap();
        previous = Some(child);
    }
    for mut lich in [
        spell_sample(),
        minion_sample("SummonSkeletalWarriorsPlayer", 18, 0),
    ] {
        lich.plan = ascendancy("Lich");
        lich.plan.toggle(2877, 1).unwrap();
        let mut lich = configured(&lich, "", "+355 to maximum Mana");
        let buff = if lich.calculate().minion.is_some() {
            "MinionUnholyMight"
        } else {
            "UnholyMight"
        };
        for (low, other) in [(false, false), (true, false), (true, true), (false, true)] {
            lich.set_condition("LowMana", low);
            lich.set_condition(buff, other);
            emit(&lich);
        }
        lich.set_condition(buff, false);
        emit(&configured(
            &lich,
            "",
            "Your Aura Buffs do not affect Allies",
        ));
    }
    // A source-less group at the natural level is adopted on import.
    // Save the original XML as the oracle input so Lua migrates it too.
    let mut old = Build::default();
    old.plan = ascendancy("Chronomancer");
    old.plan.toggle(3605, 1).unwrap();
    old.set_level(85);
    let index = old
        .skills()
        .iter()
        .position(|s| s.tree_node == Some(3605))
        .unwrap();
    old.select_skill(index);
    add_decay_gem(&mut old, "SupportRapidCastingPlayer", 1, Some(index));
    let xml = old.xml().replace(" source=\"Tree:3605\"", "");
    let adopted = Build::import(&xml).unwrap();
    assert_eq!(adopted.skills(), old.skills());
    emit_xml(&adopted, &xml);
    for (class, node, skill) in [
        ("Gemling Legionnaire", 11641, "VirtuousBarrierPlayer"),
        ("Blood Mage", 26282, "ExsanguinatePlayer"),
        ("Chronomancer", 3605, "TimeSnapPlayer"),
        ("Chronomancer", 26638, "TemporalRiftPlayer"),
        ("Stormweaver", 12882, "ElementalStormPlayer"),
    ] {
        let mut b = Build::default();
        b.plan = ascendancy(class);
        b.plan.toggle(node, 1).unwrap();
        b.sync_tree_skills();
        let lookup = |b: &Build| {
            b.skills()
                .iter()
                .position(|s| s.tree_node.is_some() && s.gems[0].skill == skill)
        };
        let i = lookup(&b).unwrap_or_else(|| panic!("missing {skill}"));
        b.select_skill(i);
        if matches!(skill, "ExsanguinatePlayer" | "ElementalStormPlayer") {
            b.include_in_full_dps(i, true);
        }
        if skill == "ExsanguinatePlayer" {
            add_decay_gem(&mut b, "SupportRapidCastingPlayer", 1, Some(i));
        }
        for level in [1, 3, 40, 85] {
            b.set_level(level);
            if level <= 3 {
                assert_eq!(b.skills()[i].gems[0].level, if level == 1 { 1 } else { 2 });
            }
            emit(&b);
        }
        if skill == "ExsanguinatePlayer" {
            add_decay_gem(&mut b, "FireballPlayer", 14, None);
            b.select_skill(b.skills().len() - 1);
            b.plan.toggle(node, 1).unwrap();
            let mut b = Build::import(&b.xml()).unwrap();
            assert!(lookup(&b).is_none());
            assert_eq!(b.skills()[b.main_skill()].gems[0].skill, "FireballPlayer");
            emit(&b);
            b.plan.toggle(node, 1).unwrap();
            b.sync_tree_skills();
            let i = lookup(&b).unwrap();
            assert_eq!(b.skills()[i].gems[1].skill, "SupportRapidCastingPlayer");
            assert!(b.skills()[i].full_dps);
            b.select_skill(i);
            emit(&b);
        }
    }
}

fn augment_passive_cases() {
    // Same socket, different recipients. Use a damaging spell to expose
    // local caster bonuses and a crossbow for attack-only modifiers.
    for (base, slot, rune) in [
        ("Rusted Cuirass", "Body Armour", "Amanamu's Gaze"),
        ("Wrapped Sandals", "Boots", "Amanamu's Gaze"),
        ("Rusted Cuirass", "Body Armour", "Carved Majesty"),
        (
            "Vaal Gloves",
            "Gloves",
            "Courtesan Mannan's Rune of Cruelty",
        ),
        ("Attuned Wand", "Weapon 1", "Vision Rune"),
        ("Attuned Wand", "Weapon 1", "Idol of the Sycophant"),
        ("Wrapped Sandals", "Boots", "Kurgal's Gaze"),
        ("Vaal Gloves", "Gloves", "Legacy of Candlemaker"),
        (
            "Vaal Tower Shield",
            "Weapon 2",
            "Legacy of Chernobog's Pillar",
        ),
        ("Attuned Wand", "Weapon 1", "Legacy of Runeseeker's Call"),
        ("Rusted Cuirass", "Body Armour", "Rune of the Blossom"),
        ("Attuned Wand", "Weapon 1", "Saqawal's Rune of the Sky"),
        ("Gemini Crossbow", "Weapon 1", "Soul Core of Topotante"),
        ("Attuned Wand", "Weapon 1", "Thane Girt's Rune of Wildness"),
        ("Rusted Cuirass", "Body Armour", "Warding Rune of Heart"),
        ("Attuned Wand", "Weapon 1", "Warding Rune of Hollowing"),
        (
            "Rusted Cuirass",
            "Body Armour",
            "Warding Rune of Reinforcement",
        ),
    ] {
        let mut b = if base == "Gemini Crossbow" {
            attack(base, "GalvanicRoundsAmmoPlayer", false)
        } else {
            stage_sample("FireballPlayer", 1, 0)
        };
        b.plan = ascendancy("Shaman");
        b.plan.toggle(42253, 1).unwrap();
        let id = b
            .add_item(&format!(
                "Rarity: RARE\nTest\n{base}\nQuality: 20\nSockets: S\nRune: {rune}\nImplicits: 0"
            ))
            .unwrap();
        b.equip(&id, Some(slot));
        emit(&b);
        match rune {
            "Kurgal's Gaze" => {
                b.set_condition("DodgeRolledRecently", true);
                emit(&b);
            }
            "Amanamu's Gaze" => emit(&configured(&b, "", "+650 to Spirit")),
            "Idol of the Sycophant" => {
                for element in ["FIRE", "LIGHTNING", "COLD"] {
                    b.set_random_element(element);
                    assert_eq!(Build::import(&b.code()).unwrap().random_element(), element);
                    emit(&b);
                }
            }
            _ => {}
        }
    }
    for text in [
        // Game clipboard text only records combined values. The fewest
        // matching runes determine per-socket and Bonded bonuses.
        "Sockets: S S S\n--------\n+105 to maximum Life (rune)\n--------\n+30 to maximum Mana per Socket filled",
        "Sockets: S S\n--------\n+18 to Strength (rune)\n--------\n100% increased effect of Socketed Runes\n+30 to maximum Mana per Socket filled",
        "Sockets: S S S\nRune: Fox Idol\nRune: Hawk Idol\nRune: Lesser Body Rune\nImplicits: 0",
        "Sockets: S\nRune: Lesser Body Rune\nImplicits: 1\n{disabled}{enchant}{rune}Bonded: +20 to maximum Life\n200% increased effect of Socketed Runes",
    ] {
        let mut b = stage_sample("FireballPlayer", 1, 0);
        b.plan = ascendancy("Shaman");
        let id = b
            .add_item(&format!("Rarity: RARE\nTest Body\nRusted Cuirass\n{text}"))
            .unwrap();
        b.equip(&id, Some("Body Armour"));
        emit(&b);
        b.plan.toggle(42253, 1).unwrap();
        emit(&b);
    }
    let mut b = attack("Marauding Mace", "MeleeMaceMacePlayer", false);
    b.plan = ascendancy("Shaman");
    let id = b.add_item("Rarity: RARE\nTest Mace\nMarauding Mace\nSockets: S\nRune: Legacy of Brynhand's Mark\nImplicits: 0").unwrap();
    b.equip(&id, Some("Weapon 1"));
    emit(&b);
    b.plan.toggle(42253, 1).unwrap();
    emit(&b);

    for skill in ["SummonAzmerianWolfPlayer", "SummonSkeletalWarriorsPlayer"] {
        let mut b = minion_sample(skill, 20, 0);
        b.plan = ascendancy("Spirit Walker");
        b.plan.toggle(56489, 1).unwrap();
        let gloves = b.add_item("Rarity: RARE\nTest Gloves\nVaal Gloves\nSockets: S S\nRune: Idol of Sirrius\nRune: Idol of Sirrius\nImplicits: 0").unwrap();
        let staff = b.add_item("Rarity: RARE\nTest Staff\nAegis Quarterstaff\nSockets: S S S\nRune: Iron Rune\nRune: Soul Core of Ticaba\nRune: None\nImplicits: 0").unwrap();
        b.equip(&gloves, Some("Gloves"));
        b.equip(&staff, Some("Weapon 1 Swap"));
        for set in [1, 2] {
            b.set_item_weapon_set(set);
            emit(&b);
        }
    }
}

fn item_scaling_cases() {
    let mut pair = stage_sample("BoneCagePlayer", 1, 0);
    for (slot, bonus) in [
        (
            "Ring 1",
            "+10% to Fire and Cold Resistances per Equipped Item with a Lightning Resistance Modifier",
        ),
        (
            "Ring 2",
            "+8% to Cold and Lightning Resistances per Equipped Item with a Fire Resistance Modifier",
        ),
    ] {
        let item = pair
            .add_item(&format!(
                "Rarity: RARE\nPair\nGold Ring\nImplicits: 0\n{bonus}"
            ))
            .unwrap();
        pair.equip(&item, Some(slot));
        emit(&pair);
    }

    let mut counted = stage_sample("BoneCagePlayer", 1, 0);
    for (slot, raw) in [
        (
            "Ring 1",
            "Rarity: RARE\nSparks\nTopaz Ring\nImplicits: 1\n+20% to Lightning Resistance\n+30% to Lightning Resistance",
        ),
        (
            "Amulet",
            "Rarity: RARE\nStorm\nJade Amulet\nImplicits: 0\n+10% to all Elemental Resistances",
        ),
        (
            "Body Armour",
            "Rarity: RARE\nChaos\nRusted Cuirass\nImplicits: 0\n+13% to Chaos Resistance",
        ),
        (
            "Ring 2",
            "Rarity: RARE\nFire Cold\nGold Ring\nImplicits: 0\n+7% to Fire and Cold Resistances per Equipped Item with a Lightning Resistance Modifier",
        ),
        (
            "Weapon 1 Swap",
            "Rarity: MAGIC\nAttuned Wand\nImplicits: 0\n+17% to Lightning Resistance",
        ),
    ] {
        let id = counted.add_item(raw).unwrap();
        counted.equip(&id, Some(slot));
    }
    emit(&counted);
    counted.set_item_weapon_set(2);
    emit(&counted);
    let boots=counted.add_item("Rarity: RARE\nTest\nRough Greaves\nSockets: S\nImplicits: 0\n+14% to Lightning Resistance (rune)").unwrap();
    counted.equip(&boots, Some("Boots"));
    emit(&counted);
    let by_rarity = "2% increased Intelligence for each Unique Item Equipped\n23% increased Damage for each Magic Item Equipped\n90% increased Rarity of Items found with a Normal Item Equipped\n13% increased Quantity of Items found with a Magic Item Equipped";
    let mut tiers = stage_sample("BoneCagePlayer", 1, 0);
    unique_item(&mut tiers, "Maligaro's Virtuosity", "Gloves");
    for (slot, raw) in [
        ("Ring 1", "Rarity: MAGIC\nRuby Ring\n+80 to Intelligence"),
        ("Ring 2", "Rarity: MAGIC\nTopaz Ring\n+30 to Intelligence"),
        ("Body Armour", "Rarity: NORMAL\nRusted Cuirass"),
    ] {
        let id = tiers.add_item(raw).unwrap();
        tiers.equip(&id, Some(slot));
        emit(&configured(&tiers, "", by_rarity));
    }
    let bonuses = "+1% to all Resistances for each Corrupted Item Equipped\n1% increased Maximum Life for each Corrupted Item Equipped\n10% increased Maximum Life if no Equipped Items are Corrupted\nRegenerate 35 Mana per second if all Equipped Items are Corrupted\nRegenerate 400 Life per second if no Equipped Items are Corrupted";
    for (one, two) in [(false, false), (true, false), (true, true)] {
        let mut b = stage_sample("FireballPlayer", 1, 0);
        for (slot, corrupted) in [("Ring 1", one), ("Ring 2", two)] {
            let raw = format!(
                "Rarity: RARE\nTest\nGold Ring\nImplicits: 0\n+36 to maximum Life{}",
                if corrupted { "\nCorrupted" } else { "" }
            );
            let id = b.add_item(&raw).unwrap();
            b.equip(&id, Some(slot));
        }
        emit(&configured(&b, "", bonuses));
    }
    let mut talisman = minion_sample("SummonSkeletalWarriorsPlayer", 20, 0);
    add_decay_gem(&mut talisman, "SparkPlayer", 20, None);
    let amulet=talisman.add_item("Rarity: RARE\nTest Talisman\nGold Amulet\nImplicits: 0\n+73 to maximum Life\n+21% to Fire Resistance\n15% increased Damage\n13% increased Attack Speed\nMinions deal 25% increased Damage").unwrap();
    talisman.equip(&amulet, Some("Amulet"));
    for allocated in [false, true] {
        if allocated {
            talisman.plan.toggle(39935, 2).unwrap();
        }
        for group in 0..2 {
            talisman.select_skill(group);
            emit(&talisman);
            emit(&configured(
                &talisman,
                "",
                "30% increased bonuses gained from Equipped Rings and Amulets",
            ));
        }
    }
    let mut bow = attack("Heavy Bow", "LightningArrowPlayer", true);
    let wand=bow.add_item("Rarity: RARE\nTest Wand\nDueling Wand\nImplicits: 0\n+41 to maximum Life\n+41 to maximum Life\n+15 to Intelligence\n+37% to Fire Resistance\n+93 to maximum Energy Shield\n15% increased Attack Speed\nAdds 3 to 17 Fire Damage to Attacks").unwrap();
    bow.equip(&wand, Some("Weapon 2"));
    emit(&bow);
    bow.plan.toggle(55208, 2).unwrap();
    emit(&bow);
    let swap = bow
        .add_item("Rarity: RARE\nSwap Bow\nHeavy Bow\nImplicits: 0")
        .unwrap();
    bow.equip(&swap, Some("Weapon 1 Swap"));
    bow.set_item_weapon_set(2);
    emit(&bow);
    let mut spell = stage_sample("SparkPlayer", 1, 0);
    let main=spell.add_item("Rarity: RARE\nTest Wand\nDueling Wand\nImplicits: 0\n+41 to maximum Life\n+13 to Intelligence\n15% increased Spell Damage\nAdds 13 to 29 Fire Damage to Spells").unwrap();
    spell.equip(&main, Some("Weapon 1"));
    spell.plan.toggle(55208, 2).unwrap();
    emit(&spell);
    jewellery_cases();
    quiver_cases();
    focus_cases();
    augment_passive_cases();
    // Rebuild the socket stats even when an import has no display lines,
    // or when the cached lines describe a different socket selection.
    for (base, slot, sockets) in [
        (
            "Fine Belt",
            "Belt",
            "Sockets: S S\n--------\n28% increased Armour, Evasion and Energy Shield (rune)\n12% increased Skill Effect Duration (rune)\n12% increased Cooldown Recovery Rate (rune)\n--------\nThis item gains bonuses from Socketed Items as though it was a Helmet\n61% increased effect of Socketed Augment Items\n+40 to maximum Life per Socket filled",
        ),
        (
            "Sacrificial Regalia",
            "Body Armour",
            "Sockets: S S S S S S\n--------\nHits against you have 100% reduced Critical Damage Bonus (rune)\n--------\nThis item gains bonuses from Socketed Soul Cores as though it was also a Shield\n+30 to maximum Mana per Socket filled",
        ),
        (
            "Gemini Crossbow",
            "Weapon 1",
            "Sockets: S S S\n--------\nAdds 14 to 22 Fire Damage (rune)\n--------\n+40 to maximum Life per Socket filled",
        ),
        (
            "Gemini Crossbow",
            "Weapon 1",
            "Sockets: S S\nRune: Iron Rune\nRune: Desert Rune\nImplicits: 0",
        ),
        (
            "Gemini Crossbow",
            "Weapon 1",
            "Sockets: S S\nRune: Desert Rune\nRune: Desert Rune\nImplicits: 1\n{enchant}{rune}Adds 1 to 2 Fire Damage\n75% increased effect of Socketed Augment Items",
        ),
        (
            "Vaal Gloves",
            "Gloves",
            "Sockets: S S\nRune: Robust Rune\nRune: None\nImplicits: 1\n{enchant}{rune}+9 to Strength\n100% increased effect of Socketed Runes\n+40 to maximum Life per Socket filled",
        ),
        (
            "Vaal Gloves",
            "Gloves",
            "Sockets: S S\nRune: Idol of Sirrius\nRune: Idol of Sirrius\nImplicits: 0\n+10% to all Elemental Resistances per Socket filled",
        ),
        (
            "Sacrificial Regalia",
            "Body Armour",
            "Sockets: S S S S S S\nRune: Soul Core of Ticaba\nImplicits: 0\nThis item gains bonuses from Socketed Soul Cores as though it was also a Shield",
        ),
        (
            "Sacrificial Regalia",
            "Body Armour",
            "Sockets: S S\nRune: Soul Core of Ticaba\nRune: Robust Rune\nImplicits: 0\n15% increased effect of Socketed Soul Cores\nHits against you have 15% reduced Critical Damage Bonus per Socket filled",
        ),
    ] {
        let mut b = attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", false);
        let id = b
            .add_item(&format!(
                "Rarity: RARE\nAugmented\n{base}\nQuality: 20\n{sockets}"
            ))
            .unwrap();
        b.equip(&id, Some(slot));
        emit(&configured(
            &b,
            r#"<Input name="enemyCritChance" number="100"/><Input name="enemyCritDamage" number="50"/>"#,
            "",
        ));
    }
    let mut loot = stage_sample("FireballPlayer", 1, 0);
    let id=loot.add_item("Rarity: RARE\nTest\nRuby Ring\nImplicits: 0\n16% increased Rarity of Items found\n9% increased Item Quantity").unwrap();
    loot.equip(&id, Some("Ring 1"));
    for mods in [
        "",
        "20% more Rarity of Items found\n5% reduced Quantity of Items dropped",
        "21% increased Quantity of Items dropped by slain Normal Enemies\n42% increased Rarity of Items dropped by slain Magic Enemies",
    ] {
        emit(&configured(&loot, "", mods));
    }

    for (i,mods) in [
        "Catalyst: Flesh\nCatalystQuality: 13\nImplicits: 0\n{range:0.25}{tags:life}+(20-40) to maximum Life\n{tags:mana}+21 to maximum Mana",
        "Catalyst: Adaptive\nCatalystQuality: 20\nImplicits: 0\n{tags:attribute}+19 to Strength\n{tags:attribute}{unscalable}+18 to Intelligence",
        "Catalyst: Xoph's\nCatalystQuality: 20\nImplicits: 0\n{tags:fire,resistance}+31% to Fire Resistance\n{tags:cold,resistance}+32% to Cold Resistance",
        "Implicits: 1\n{range:0.5}(100-160)% increased Chaos Damage\n{range:0.5}70% increased implicit Modifier magnitudes",
        "Implicits: 1\n+40 to maximum Life\n{range:0.5}20% increased explicit Modifier magnitudes\n+13 to maximum Mana\n{unscalable}+31 to maximum Energy Shield",
        "Implicits: 0\n{range:0.5}30% increased explicit Lightning Modifier magnitudes\n{tags:lightning,damage}25% increased Lightning Damage\n{tags:cold,damage}15% increased Cold Damage",
        "Implicits: 0\n{range:0.5}20% reduced explicit Modifier magnitudes\n{range:0.75}+(10-27) to maximum Life",
        "Implicits: 0\n{corruptedRange:1.15}{range:0.7}+(20-38) to maximum Life\n{corruptedRange:0.9}{range:1}+(10-23)% to Cold Resistance",
        "Implicits: 0\n+34(20-40) to maximum Life\n+15(15) to maximum Mana\n+13(5-10)% to Fire Resistance",
        "Implicits: 0\nAdds 3(1-5) to 19(8-20) Lightning Damage to Spells",
        "Quality (Attribute Modifiers): +20% (augmented)\nImplicits: 0\n--------\n{ Suffix Modifier \"of the Fox\" (Tier: 1) — Attribute }\n+18(16-20) to Dexterity",
        "Version: Legacy\nVersion: Current\nImplicits: 0\n{version:1}{range:0.5}100% increased explicit modifier magnitudes\n{version:2}{range:0.5}200% increased explicit modifier magnitudes\n{tags:life}+(10-10) to maximum Life",
    ].iter().enumerate(){
        let mut b=stage_sample(if i==3{"ContagionPlayer"}else{"SparkPlayer"},1,0);
        let id=b.add_item(&format!("Rarity: RARE\nTest Magnitudes\nGold Ring\n{mods}")).unwrap();
        b.equip(&id,Some("Ring 1"));
        emit(&b);
        if mods.contains("— Attribute"){
            let saved=b.xml().replace(" - Attribute"," — Attribute");
            emit(&Build::import(&saved).unwrap());
        }
    }
}
fn item_base_cases() {
    for mut b in [
        attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", false),
        attack("Heavy Bow", "LightningArrowPlayer", true),
        stage_sample("SparkPlayer", 1, 0),
    ] {
        let id=b.add_item("Rarity: MAGIC\nVivid Gold Ring of the Archer\nImplicits: 0\nBow Attacks fire 2 additional Arrows\n25% increased Arrow Speed\nArrows Pierce an additional Target").unwrap();
        b.equip(&id, Some("Ring 1"));
        emit(&b);
    }
    for base in [
        "Sturdy Torment Jacket of the Fox",
        "Sturdy Runemastered Torment Jacket of the Fox",
        "Superior Mail Coat",
        "Reckoner Jacket",
    ] {
        let mut b = stage_sample("SparkPlayer", 1, 0);
        let id = b
            .add_item(&format!(
                "Rarity: MAGIC\n{base}\nQuality: 20\nImplicits: 0\n+15 to maximum Life"
            ))
            .unwrap();
        b.equip(&id, Some("Body Armour"));
        emit(&b);
    }
    let mut b = attack("Heavy Bow", "LightningArrowPlayer", true);
    let id=b.add_item("Rarity: MAGIC\nVicious Heavy Bow of the Fox\nImplicits: 0\n40% increased Physical Damage\n+10 to Dexterity").unwrap();
    b.equip(&id, Some("Weapon 1"));
    emit(&b);
    let id = b
        .add_item("Rarity: Magic\nVivid Sapphire of the Scholar\nImplicits: 0\n+10 to Intelligence")
        .unwrap();
    b.plan.toggle(60735, 2).unwrap();
    b.socket_jewel(&id, Some(60735)).unwrap();
    emit(&b);
    for version in [1, 2, 99] {
        for choice in [
            "",
            "Selected Variant Group: 1=3\nSelected Variant Group: 2=3",
            "Selected Variant Group: 1=1\nSelected Variant Group: 2=4",
        ] {
            let mut b = stage_sample("SparkPlayer", 1, 0);
            let id=b.add_item(&format!("Rarity: UNIQUE\nTest Pools\nGold Ring\nVersion: Legacy\nVersion: Current\nSelected Version: {version}\nVariant: Life\nVariant: Energy Shield\nVariant: Mana\nVariant: Armour\n{choice}\nImplicits: 0\n{{version:1}}{{variant:1}}{{group:1,2}}{{tags:life}}+10 to maximum Life\n{{version:2}}{{variant:2}}{{group:1,2}}+20 to maximum Energy Shield\n{{variant:3}}{{group:1,2}}+30 to maximum Mana\n{{variant:4}}{{group:1,2}}+40 to Armour")).unwrap();
            b.equip(&id, Some("Ring 1"));
            emit(&b);
        }
        let mut b = stage_sample("SparkPlayer", 1, 0);
        let id=b.add_item(&format!("Rarity: UNIQUE\nTest Armour\nVersion: Legacy\nVersion: Current\nSelected Version: {version}\n{{version:1}}Wrapped Sandals\n{{version:2}}Rawhide Boots\nImplicits: 0\n+10 to maximum Life")).unwrap();
        b.equip(&id, Some("Boots"));
        emit(&b);
    }
}

fn item_roll_cases() {
    for pos in ["0", "0.25", "0.5", "0.75", "1"] {
        let mut b = attack("Heavy Bow", "LightningArrowPlayer", true);
        for (slot, raw) in [
            (
                "Ring 1",
                "Rarity: RARE\nTest Ring\nGold Ring\nImplicits: 0\n{range:R}{tags:life}+(12-19) to maximum Life\n{range:R}+(15-30)% to Fire Resistance\n{fractured}+(10-15) to Dexterity\n{disabled}+50 to Strength",
            ),
            (
                "Weapon 1",
                "Rarity: RARE\nTest Bow\nHeavy Bow\nQuality: 20\nImplicits: 0\n{range:R}Adds (4-9) to (16-23) Physical Damage\n{range:R}+(1.1-2.5)% to Critical Hit Chance\n{range:R}(50-90)% increased Physical Damage\n{range:R}(8-13)% increased Attack Speed",
            ),
            (
                "Helmet",
                "Rarity: RARE\nTest Helmet\nFelt Cap\nImplicits: 0\n{range:R}+(50-40) to Evasion Rating\n{range:R}+(-20--10)% to Cold Resistance",
            ),
        ] {
            let id = b
                .add_item(&raw.replace("range:R", &format!("range:{pos}")))
                .unwrap();
            b.equip(&id, Some(slot));
            emit(&b);
        }
    }
    for (name, slot) in [
        ("Goldrim", "Helmet"),
        ("Wanderlust", "Boots"),
        ("Blackheart", "Ring 1"),
        ("Death's Harp", "Weapon 1"),
        ("Idol of Uldurn", "Amulet"),
    ] {
        let raw = game()
            .uniques
            .iter()
            .find(|s| s.lines().next() == Some(name))
            .unwrap();
        for version in ["", "Selected Variant: 1\nSelected Version: 1\n"] {
            if !version.is_empty() && !raw.contains("Variant: ") && !raw.contains("Version: ") {
                continue;
            }
            let mut b = attack("Heavy Bow", "LightningArrowPlayer", true);
            let raw = raw.replacen("Implicits: ", &format!("{version}Implicits: "), 1);
            let id = b.add_item(&format!("Rarity: UNIQUE\n{raw}")).unwrap();
            b.equip(&id, Some(slot));
            emit(&b);
        }
    }
    for selection in [
        "",
        "Selected Variant: 1",
        "Selected Variant: 1\nHas Alt Variant: true\nSelected Alt Variant: 1",
        "Selected Variant: 1\nHas Alt Variant: true\nSelected Alt Variant: 1\nAllow Duplicate Variants: true",
        "Selected Variant: 1\nHas Alt Variant: true\nSelected Alt Variant: 2",
    ] {
        let mut b = stage_sample("SparkPlayer", 1, 0);
        let id=b.add_item(&format!("Rarity: UNIQUE\nTest Variants\nGold Ring\nVariant: Life\nVariant: Energy\n{selection}\nImplicits: 0\n{{variant:1}}+25 to maximum Life\n{{variant:2}}+20 to maximum Energy Shield\n{{variant:1,2}}+10 to Intelligence")).unwrap();
        b.equip(&id, Some("Ring 1"));
        emit(&b);
    }
}
fn jewel_cases() {
    for (socket, extra) in [(60735, None), (344, Some(15782)), (31683, Some(55208))] {
        let mut b = attack("Wooden Club", "RollingSlamPlayer", true);
        b.set_level(85);
        b.plan.toggle(socket, 2).unwrap();
        if let Some(id) = extra
            && !b.plan.contains(id)
        {
            b.plan.toggle(id, 2).unwrap();
        }
        let raw = game()
            .uniques
            .iter()
            .find(|u| u.starts_with("Undying Hate\n"))
            .unwrap();
        let id = b.add_item(&format!("Rarity: UNIQUE\n{raw}")).unwrap();
        for selected in [Some(socket), None] {
            b.socket_jewel(&id, selected).unwrap();
            let b = configured(&b, "", "Causes Bleeding on Hit");
            emit_xml(
                &b,
                &b.xml().replace(r#"viewMode="TREE""#, r#"viewMode="NOTES""#),
            );
        }
    }
    let mut b = stage_sample("SparkPlayer", 1, 0);
    b.include_in_full_dps(0, true);
    let mind=b.add_item("Rarity: RARE\nTest Mind\nSapphire\nImplicits: 0\n+10 to Intelligence\n12% increased Spell Damage").unwrap();
    let life=b.add_item("Rarity: RARE\nTest Heart\nRuby\nImplicits: 0\n+15 to maximum Life\n+7% to Fire Resistance").unwrap();
    for node in [60735, 31683] {
        b.plan.toggle(node, 2).unwrap();
        b.socket_jewel(&mind, Some(node)).unwrap();
        let restored = Build::import(&b.code()).unwrap();
        assert_eq!(b.items(), restored.items());
        emit(&restored);
        b.socket_jewel(&life, Some(node)).unwrap();
        emit(&b);
        b.plan.toggle(node, 2).unwrap();
        emit(&b);
        b.plan.toggle(node, 2).unwrap();
        emit(&b);
        b.socket_jewel(&life, None).unwrap();
        emit(&b);
    }
    b.socket_jewel(&life, Some(60735)).unwrap();
    b.socket_jewel(&mind, Some(31683)).unwrap();
    emit(&b);
}
fn debuff_set_cases() {
    for (parent, skill) in [
        (None, "ElementalWeaknessPlayer"),
        (Some("BlasphemyPlayer"), "ElementalWeaknessPlayer"),
        (Some("MetaCastOnCritPlayer"), "ElementalWeaknessPlayer"),
        (None, "SnipersMarkPlayer"),
        (None, "FreezingMarkPlayer"),
        (None, "VoltaicMarkPlayer"),
    ] {
        let mut b = stage_sample("FireballPlayer", 1, 0);
        if let Some(id) = parent {
            add_decay_gem(&mut b, id, 20, None);
        }
        add_decay_gem(&mut b, skill, 20, parent.map(|_| 1));
        b.include_in_full_dps(0, true);
        for (main, other) in [(1, 1), (1, 2), (2, 1), (2, 0)] {
            b.set_group_weapon_sets(0, [main == 1, main == 2, false]);
            b.set_group_weapon_sets(1, [other != 2, other != 1, false]);
            let s = b.calculate();
            assert_eq!(s.curses.len() + s.marks.len(), 1);
            emit(&b);
            if main != other {
                let mut c = b.clone();
                let id=c.add_item("Rarity: RARE\nTest\nAttuned Wand\nImplicits: 0\n+20% to Quality of all Skills").unwrap();
                c.equip(&id, Some("Weapon 1 Swap"));
                emit(&c);
            }
            if main != other && skill == "ElementalWeaknessPlayer" {
                let mut c = b.clone();
                c.plan.toggle_in(37991, 1, other.max(1)).unwrap();
                emit(&c);
            }
        }
    }
}
fn passive_set_cases() {
    for (class, id) in [
        ("Witchhunter", 8272),
        ("Blood Mage", 8415),
        ("Oracle", 11335),
    ] {
        let mut b = stage_sample("FireballPlayer", 1, 0);
        b.plan = ascendancy(class);
        b.plan.toggle(id, 1).unwrap();
        emit(&b);
        b.plan.toggle(id, 1).unwrap();
        emit(&b);
    }
    let mut path = stage_sample("FireballPlayer", 1, 0);
    path.plan.toggle(32507, 1).unwrap();
    emit(&path);
    emit(&configured(
        &path,
        "",
        "Grants 4 Passive Skill Points\n6 Passive Skill Points become Weapon Set Skill Points\n+2 Weapon Set Passive Skill Points",
    ));
    let mut b = stage_sample("SparkPlayer", 1, 0);
    add_decay_gem(&mut b, "FireballPlayer", 20, None);
    b.set_group_weapon_sets(0, [true, false, false]);
    b.set_group_weapon_sets(1, [false, true, false]);
    for index in 0..=1 {
        b.include_in_full_dps(index, true);
    }
    let mut quality = b.clone();
    let id = quality
        .add_item("Rarity: RARE\nTest\nAttuned Wand\nImplicits: 0\n+20% to Quality of all Skills")
        .unwrap();
    for slot in ["Weapon 1", "Weapon 1 Swap"] {
        quality.equip(&id, Some(slot));
        for index in 0..=1 {
            quality.select_skill(index);
            emit(&quality);
        }
    }
    for (id, attribute, set) in [(35234, 1, 1), (1140, 3, 2), (15507, 2, 2)] {
        b.plan.toggle_in(id, attribute, set).unwrap();
        for i in 0..=1 {
            b.select_skill(i);
            assert_eq!(b.weapon_set() as usize, i + 1);
            let restored = Build::import(&b.code()).unwrap();
            assert_eq!(restored.plan, b.plan);
            assert_eq!(restored.calculate(), b.calculate());
            emit(&b);
        }
    }
    b.plan.toggle(13828, 1).unwrap();
    b.select_skill(1);
    emit(&b);
    let mut b = stage_sample("SparkPlayer", 1, 0);
    b.plan.toggle_in(56651, 1, 1).unwrap();
    b.plan.toggle_in(13828, 1, 2).unwrap();
    for set in [1, 2] {
        b.set_item_weapon_set(set);
        emit(&b);
    }
    let mut b = configured(&b, "", "Gain an additional Weapon Set");
    b.plan.toggle_in(1140, 1, 2).unwrap();
    b.set_item_weapon_set(3);
    emit(&b);
}
fn stale_part_cases() {
    for (base, id, part) in [
        ("Gemini Crossbow", "ExplosiveShotAmmoPlayer", 2),
        ("Heavy Bow", "ToxicDomainPlayer", 1),
    ] {
        let mut b = attack(base, id, true);
        b.set_skill_part(0, part);
        b.include_in_full_dps(0, true);
        let xml = b
            .xml()
            .replace(&format!("index=\"{part}\" />"), "index=\"99\" />");
        assert_ne!(xml, b.xml());
        let repaired = Build::import(&xml).unwrap();
        assert_eq!(repaired.skills()[0].part, Some(1));
        emit_xml(&repaired, &xml);
    }
    let mut b = minion_sample("SummonSkeletalSnipersPlayer", 20, 0);
    assert!(b.set_minion_action(0, 2, 3));
    for stale in [1, 2] {
        let xml = b
            .xml()
            .replacen(r#"statSetIndex="3""#, r#"statSetIndex="4""#, stale);
        let repaired = Build::import(&xml).unwrap();
        assert_eq!(repaired.minion_action(0), Some((2, 1)));
        emit_xml(&repaired, &xml);
    }
}
fn offering_cases() {
    const REDIRECT: &str = "Your Offerings affect you instead of your Minions\nOfferings created by Culling Enemies have 1% increased Effect per Power of Culled Enemy";
    let mut reversed = stage_sample("FireballPlayer", 1, 0);
    add_linked_group(
        &mut reversed,
        "PainOfferingPlayer",
        "SupportDanseMacabrePlayer",
        true,
    );
    emit(&configured(&reversed, "", REDIRECT));
    for id in [
        "PainOfferingPlayer",
        "BoneOfferingPlayer",
        "SoulOfferingPlayer",
    ] {
        for (level, quality) in [(1, 0), (20, 0), (20, 20)] {
            let b = minion_sample(id, level, quality);
            assert!(b.calculate().utility.is_some(), "{id}");
            emit(&b);
        }
    }
    for mut b in [
        stage_sample("FireballPlayer", 1, 0),
        attack("Heavy Bow", "LightningArrowPlayer", true),
        minion_sample("RaiseZombiePlayer", 20, 0),
        minion_sample("SummonSkeletalWarriorsPlayer", 20, 0),
    ] {
        for id in ["PainOfferingPlayer", "SoulOfferingPlayer"] {
            add_decay_gem(&mut b, id, 20, None);
            b.select_skill(0);
            emit(&b);
            for power in [0, 10, 20, 37] {
                let mut c = configured(&b, "", REDIRECT);
                c.set_skill_counter("unwillingOfferingPower", power);
                emit(&c);
            }
        }
    }
}
fn granted_spell_cases() {
    for line in ["Grants Skill: Spear Throw", "grants skill: spear throw"] {
        let mut b = Build::default();
        b.set_level(85);
        let item=b.add_item(&format!("Rarity: RARE\nGrant\nHardwood Spear\nImplicits: 1\n{line}\nGrants Skill: Level 5 Fireball")).unwrap();
        b.equip(&item, Some("Weapon 1"));
        let b = Build::import(&b.code()).unwrap();
        assert_eq!(b.skills().len(), 1);
        let gem = &b.skills()[0].gems[0];
        assert_eq!((gem.skill.as_str(), gem.level), ("FireballPlayer", 5));
        let stats = b.calculate();
        assert!(stats.spell.is_some());
        assert!(
            stats
                .inactive
                .iter()
                .any(|(_, name)| name.eq_ignore_ascii_case(line)),
            "{:?}",
            stats.omitted
        );
        emit(&b);
    }
    for (name, skill) in [
        ("Fireball", "FireballPlayer"),
        ("Spark", "SparkPlayer"),
        ("Firebolt", "FireboltPlayer"),
        ("Icestorm", "IcestormPlayer"),
        ("Lightning Bolt", "LightningBoltPlayer"),
        ("Bone Blast", "BoneBlastPlayer"),
        ("Ember Fusillade", "EmberFusilladePlayer"),
    ] {
        let mut b = Build::default();
        b.set_level(85);
        let item=b.add_item(&format!("Rarity: RARE\nGrant\nRazor Quarterstaff\nImplicits: 0\nGrants Skill: Level 11 {name}\n+2 to Level of all Spell Skills")).unwrap();
        b.equip(&item, Some("Weapon 1"));
        assert_eq!(b.skills().len(), 1, "{name}");
        assert_eq!(b.skills()[0].gems[0].skill, skill);
        let original = b.skills();
        let mut edit = original[0].gems[0].clone();
        edit.quality = 20;
        edit.level = 1;
        b.update_gem(0, 0, &edit);
        b.remove_gem(0, 0);
        b.set_group_weapon_sets(0, [false, true, false]);
        assert_eq!(b.skills(), original);
        b.select_skill(0);
        assert!(b.calculate().spell.is_some(), "{name}");
        emit(&b);
        support(&mut b, "SupportRapidCastingPlayer");
        b.include_in_full_dps(0, true);
        let before = b.calculate();
        emit(&b);
        b.equip(&item, None);
        assert!(b.skills().is_empty());
        let mut b = Build::import(&b.code()).unwrap();
        b.equip(&item, Some("Weapon 1 Swap"));
        b.select_skill(0);
        assert_eq!(b.skills().len(), 1);
        assert_eq!(b.skills()[0].gems.len(), 1);
        assert!(!b.skills()[0].full_dps);
        emit(&b);
        b.equip(&item, Some("Weapon 1"));
        assert!(b.skills()[0].full_dps);
        assert_eq!(b.skills()[0].gems.len(), 2);
        assert_eq!(b.calculate().spell, before.spell);
        assert!(!b.xml().contains("removedSource"));
        b.equip(&item, Some("Weapon 1 Swap"));
        support(&mut b, "SupportRapidCastingPlayer");
        b.include_in_full_dps(0, true);
        b.select_skill(0);
        emit(&configured(&b, "", "+240 to Intelligence"));
        b.set_level(10);
        emit(&configured(&b, "", "+240 to Intelligence"));
    }
    for (level, q) in [(1, 0), (20, 0), (20, 20)] {
        let mut blitz = Build::default();
        blitz.set_level(85);
        add_decay_gem(&mut blitz, "BlackPowderBlitzReservationPlayer", level, None);
        let mut gem = blitz.skills()[0].gems[0].clone();
        gem.quality = q;
        blitz.update_gem(0, 0, &gem);
        blitz.include_in_full_dps(0, true);
        for part in [1, 2] {
            blitz.set_skill_part(0, part);
            let stats = blitz.calculate();
            assert_eq!(
                stats.spell.is_some(),
                part == 1,
                "{part} {:?}",
                stats.omitted
            );
            assert_eq!(stats.utility.is_some(), part == 2);
            emit(&blitz);
            emit(&configured(
                &blitz,
                "",
                "35% increased Cast Speed\n50% increased Cooldown Recovery Rate\n30% increased Area Damage\n25% increased Fire Damage\n40% increased Area of Effect",
            ));
        }
    }
    for id in [
        "ChargedflameReservationPlayer",
        "FrostflameReservationPlayer",
        "CulturalBannerKalguurPlayer",
        "CulturalBannerVaalPlayer",
        "ArcticTombPlayer",
        "GalvanicFieldBuffPlayer",
        "UniqueAtziriHeraldPlayer",
    ] {
        for (level, quality) in [(1, 0), (20, 0), (20, 20)] {
            let mut b = Build::default();
            support_or_skill(&mut b, id, None);
            let mut g = b.skills()[0].gems[0].clone();
            g.level = level;
            g.quality = quality;
            b.update_gem(0, 0, &g);
            b.include_in_full_dps(0, true);
            let n = if id == "CulturalBannerKalguurPlayer" {
                3
            } else {
                2
            };
            assert_eq!(game().skill_parts(id).count(), n, "{id}");
            for part in 1..=n {
                b.set_skill_part(0, part);
                assert_eq!(b.skills()[0].part, Some(part));
                let stats = b.calculate();
                if part == 1 && game().supports_utility(id) {
                    assert!(stats.utility.is_some(), "{id} {level}/{quality}");
                } else {
                    assert!(stats.spell.is_some(), "{id} {part} {level}/{quality}");
                }
                emit(&b);
            }
        }
    }
}
fn linked_weapon_cases() {
    attack_actions([
        ("Unarmed", "DestructiveLinkSkeletonBombadierMinion"),
        ("Heavy Bow", "DestructiveLinkSkeletonBombadierMinion"),
        ("Forge Maul", "DestructiveLinkSkeletonBombadierMinion"),
        ("Unarmed", "GelidPalmPlayer"),
        ("Unarmed", "CracklingPalmPlayer"),
        ("Forge Maul", "ShadowIllusionPlayer"),
        ("Forge Maul", "VoidIllusionPlayer"),
        ("Forge Maul", "HonourboundBladeEmpowermentPlayer"),
        ("Forge Maul", "CulturalBannerKaruiPlayer"),
        ("Forge Maul", "CulturalBannerMarakethPlayer"),
        ("Heavy Bow", "ToxicDomainPlayer"),
        ("Forge Maul", "MountedChargePlayer"),
    ]);
}
fn ascendancy_weapon_cases() {
    for base in ["Wooden Club", "Forge Maul", "Hardwood Spear"] {
        attack_actions([
            (base, "BrinerotConduitPlayer"),
            (base, "MutewindTempestPlayer"),
            (base, "RedbladeForgePlayer"),
            (base, "MetaHollowFormPlayer"),
        ]);
    }
}
fn companion_modifier_cases() {
    for b in [
        minion_sample("RhoaMountPlayer", 20, 0),
        minion_sample("SummonAzmerianWolfPlayer", 20, 0),
        minion_sample("WolfPackPlayer", 20, 0),
        minion_sample("SummonInfernalHoundPlayer", 20, 0),
        minion_sample("SummonSkeletalWarriorsPlayer", 20, 0),
        loyalty_sample(),
        creature("Serpent Shaman"),
    ] {
        for line in [
            "Companions deal 12% increased Damage",
            "Companions have 25% increased maximum Life",
            "Companions deal 12% increased Damage\nMinions deal 20% increased Damage\nCompanions have 25% increased maximum Life",
        ] {
            emit(&configured(&b, "", line));
            let mut other = b.clone();
            add_decay_gem(&mut other, "FireballPlayer", 15, None);
            other.select_skill(1);
            emit(&configured(&other, "", line));
        }
    }
    for b in [
        attack("Forge Maul", "LeapSlamPlayer", true),
        attack("Heavy Bow", "LightningArrowPlayer", true),
        stage_sample("SparkPlayer", 1, 0),
    ] {
        for effect in [
            "",
            "Increases and Reductions to Companion Damage also apply to you",
            "Increases and Reductions to Minion Damage also affect you",
            "Increases and Reductions to Minion Damage also affect you at 150% of their value",
            "Increases and Reductions to Minion Attack Speed also affect you",
        ] {
            for bonus in [
                "Minions deal 20% increased Damage",
                "Companions deal 12% increased Damage",
                "Minions have 13% increased Attack Speed",
                "Minions have 17% increased Attack and Cast Speed",
            ] {
                emit(&configured(&b, "", format!("{effect}\n{bonus}").trim()));
            }
        }
    }
}
fn form_modifier_cases() {
    let mut empowered = attack("Forge Maul", "SunderPlayer", true);
    add_decay_gem(&mut empowered, "InfernalCryPlayer", 20, None);
    empowered.select_skill(0);
    let mut cry = Build::default();
    cry.set_level(85);
    add_decay_gem(&mut cry, "SeismicCryPlayer", 20, None);
    let mut howl = attack("Roaring Talisman", "", false);
    add_decay_gem(&mut howl, "WolfArcticHowlPlayer", 20, None);
    for b in [
        attack("Roaring Talisman", "BearMaulPlayer", true),
        attack("Roaring Talisman", "WolfShredPlayer", true),
        attack("Roaring Talisman", "WingBlastPlayer", true),
        attack("Forge Maul", "SunderPlayer", true),
        empowered,
        howl,
        cry,
    ] {
        for line in [
            "12% increased Damage while Shapeshifted",
            "30% increased Physical Damage while Shapeshifted",
            "20% increased Mana Regeneration Rate while Shapeshifted",
            "15% increased Warcry Cooldown Recovery Rate",
            "30% increased Damage with Warcries",
            "15% increased Warcry Cooldown Recovery Rate\n20% increased Skill Effect Duration\n30% increased Warcry Speed",
        ] {
            emit(&configured(&b, "", line));
        }
    }
}
fn weapon_flag_cases() {
    for (base, id) in [
        ("Wooden Club", "RollingSlamPlayer"),
        ("Forge Maul", "RollingSlamPlayer"),
        ("Heavy Bow", "LightningArrowPlayer"),
        ("Gemini Crossbow", "GalvanicRoundsAmmoPlayer"),
        ("Razor Quarterstaff", "FallingThunderPlayer"),
        ("Shortsword", "MeleeSwordSwordPlayer"),
    ] {
        let mut b = attack(base, id, true);
        b.include_in_full_dps(0, true);
        let original = b.calculate().attack.unwrap();
        for line in [
            "25% increased Damage with One Handed Weapons",
            "25% increased Damage with Two Handed Weapons",
            "13% increased Physical Damage with Ranged Weapons",
            "8% increased Attack Speed with One Handed Weapons",
        ] {
            let test = configured(&b, "", line);
            let hit = test.calculate().attack.unwrap();
            if base == "Wooden Club" || base == "Forge Maul" {
                let matched = if base == "Wooden Club" {
                    line.contains("One Handed")
                } else {
                    line.contains("Two Handed")
                };
                assert_eq!(hit.dps > original.dps, matched, "{base} {line}");
            }
            emit(&test);
        }
    }
}
fn grenade_weapon_cases() {
    for base in [None, Some("Withered Wand")] {
        let mut b = Build::default();
        b.set_level(85);
        add_decay_gem(&mut b, "ExplosiveGrenadePlayer", 20, None);
        if let Some(base) = base {
            let id = b.add_item(&format!("Rarity: NORMAL\n{base}")).unwrap();
            b.equip(&id, Some("Weapon 1"));
        }
        let test = configured(&b, "", "Trarthan Ingenuity");
        assert!(test.calculate().attack.is_none(), "{base:?}");
        assert!(
            Build::import(&test.code())
                .unwrap()
                .calculate()
                .attack
                .is_none()
        );
    }
    for skill in [
        "ExplosiveGrenadePlayer",
        "FlashGrenadePlayer",
        "ClusterGrenadePlayer",
        "OilGrenadePlayer",
        "ShockGrenadePlayer",
        "ToxicGrenadePlayer",
        "SulphiteGrenadePlayer",
    ] {
        for base in [
            "Wooden Club",
            "Forge Maul",
            "Heavy Bow",
            "Makeshift Crossbow",
        ] {
            let b = attack(base, skill, true);
            assert_eq!(b.calculate().attack.is_some(), base == "Makeshift Crossbow");
            for policy in [
                "Trarthan Ingenuity",
                "You can use Grenade Skills with any Main Hand Martial Weapon",
            ] {
                let mut test = configured(&b, "", policy);
                test.include_in_full_dps(0, true);
                let s = test.calculate();
                assert!(s.attack.is_some(), "{skill} + {base} {:?}", s.omitted);
                emit(&test);
                if base == "Wooden Club" {
                    let off=test.add_item("Rarity: RARE\nOther Hand\nWooden Club\nImplicits: 0\nAdds 100 to 200 Physical Damage").unwrap();
                    test.equip(&off, Some("Weapon 2"));
                    assert!(test.calculate().attack.unwrap().off.is_none());
                    emit(&test);
                }
            }
        }
    }
}
fn attack_link_cases() {
    for id in [
        "GalvanicRoundsAmmoPlayer",
        "ExplosiveShotAmmoPlayer",
        "FragmentationRoundsAmmoPlayer",
    ] {
        let mut b = attack("Gemini Crossbow", id, true);
        support(&mut b, "SupportCombatReloadPlayer");
        assert!(
            b.calculate().attack.is_some(),
            "{id} {:?}",
            b.calculate().omitted
        );
        for load in [false, true] {
            b.set_loading(0, load);
            emit(&b);
            emit(&configured(&b, "", "30% increased Reload Speed"));
        }
    }
    for (base, id, link) in [
        ("Forge Maul", "SunderPlayer", "SupportOverreachPlayer"),
        ("Wooden Club", "RollingSlamPlayer", "SupportOverreachPlayer"),
        ("Forge Maul", "LeapSlamPlayer", "SupportExpansePlayer"),
        ("Heavy Bow", "SnipePlayer", "SupportTasaliosRhythmPlayer"),
        (
            "Forge Maul",
            "PerfectStrikePlayer",
            "SupportTasaliosRhythmPlayer",
        ),
    ] {
        let mut b = attack(base, id, true);
        support(&mut b, link);
        assert!(
            b.calculate().attack.is_some(),
            "{id} + {link} {:?}",
            b.calculate().omitted
        );
        for n in [0., 19.9, 20., 20.1, 60.] {
            b.set_enemy_distance(n);
            emit(&b);
        }
    }
}
fn seal_cases() {
    for (base, id) in [
        ("Heavy Bow", "LightningArrowPlayer"),
        ("Heavy Bow", "IceShotPlayer"),
        ("Gemini Crossbow", "GalvanicRoundsAmmoPlayer"),
    ] {
        for rolled in [false, true] {
            let mut b = attack(base, id, rolled);
            support(&mut b, "SupportSalvoPlayer");
            for wait in [false, true] {
                b.set_wait_for_max_seals(wait);
                assert!(b.calculate().seals.is_some(), "{id}");
                emit(&b);
            }
        }
    }
    for (link, skills) in [
        ("SupportExpandPlayer", ["IceNovaPlayer", "CometPlayer"]),
        ("SupportUnleashPlayer", ["SparkPlayer", "CometPlayer"]),
        ("SupportZarokhsRevoltPlayer", ["ArcPlayer", "CometPlayer"]),
    ] {
        for skill in skills {
            let mut b = stage_sample(skill, 1, 0);
            support(&mut b, link);
            b.include_in_full_dps(0, true);
            for line in [
                "",
                "35% increased Cast Speed",
                "25% reduced Cast Speed",
                "20% increased Area of Effect",
            ] {
                let mut test = configured(&b, "", line);
                for wait in [false, true] {
                    test.set_wait_for_max_seals(wait);
                    let s = test.calculate();
                    assert!(s.seals.is_some(), "{skill}+{link} {:?}", s.omitted);
                    emit(&test);
                }
            }
        }
    }
}
fn projectile_cases() {
    let mut arc = stage_sample("ArcPlayer", 20, 20);
    arc.include_in_full_dps(0, true);
    for blocked in [false, true] {
        if blocked {
            support(&mut arc, "SupportInfusionInhibitionPlayer");
        }
        for infused in [false, true] {
            arc.set_condition("ArcLightningInfused", infused);
            emit(&arc);
        }
    }
    let mut arrow = attack("Heavy Bow", "LightningArrowPlayer", true);
    let quiver=arrow.add_item("Rarity: UNIQUE\nDrillneck\nPenetrating Quiver\nImplicits: 0\n100% chance to Pierce an Enemy\nProjectiles Pierce an additional Target\nProjectiles deal 50% increased Damage with Hits for each time they have Pierced\nProjectiles have 50% increased Critical Hit chance for each time they have Pierced").unwrap();
    arrow.equip(&quiver, Some("Weapon 2"));
    for n in [0, 1, 2, 5] {
        arrow.set_skill_counter("skillPierceCount", n);
        let s = arrow.calculate();
        assert_eq!(
            s.projectiles.unwrap().pierced,
            f64::from(n.min(2)),
            "{:?}",
            s.omitted
        );
        emit(&arrow);
    }
    for mut b in [
        attack("Heavy Bow", "IceShotPlayer", true),
        attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
        stage_sample("SparkPlayer", 1, 0),
        stage_sample("ArcPlayer", 1, 0),
        stage_sample("FrostboltPlayer", 1, 0),
    ] {
        b.include_in_full_dps(0, true);
        for (link, key) in [
            ("SupportChainPlayer", "skillChainCount"),
            ("SupportChainPlayerTwo", "skillChainCount"),
            ("SupportChainPlayerThree", "skillChainCount"),
            ("SupportPietysMercyPlayer", "skillChainCount"),
            ("SupportForkPlayer", "skillForkCount"),
            ("SupportPiercePlayer", "skillPierceCount"),
            ("SupportPiercePlayerTwo", "skillPierceCount"),
            ("SupportPiercePlayerThree", "skillPierceCount"),
        ] {
            let mut test = b.clone();
            support(&mut test, link);
            if test.calculate().projectiles.is_none() {
                continue;
            }
            for count in [0, 1, 3] {
                test.set_skill_counter(key, count);
                emit(&test);
            }
        }
        for line in [
            "Skills fire an additional Projectile",
            "+45% Surpassing chance to fire an additional Projectile",
            "Skills Chain +2 times",
            "50% chance to Pierce an Enemy",
            "Projectiles Fork",
        ] {
            let mut test = configured(&b, "", line);
            for name in ["skillPierceCount", "skillChainCount", "skillForkCount"] {
                test.set_skill_counter(name, 2);
            }
            emit(&test);
        }
    }
}
fn projectile_speed_cases() {
    for (base, id) in [
        ("Heavy Bow", "LightningArrowPlayer"),
        ("Gemini Crossbow", "GalvanicRoundsAmmoPlayer"),
        ("", "SparkPlayer"),
    ] {
        let b = if base.is_empty() {
            let mut b = Build::default();
            b.set_level(85);
            add_decay_gem(&mut b, id, 20, None);
            b
        } else {
            attack(base, id, true)
        };
        for link in [
            "SupportProjectileAccelerationPlayer",
            "SupportProjectileAccelerationPlayerTwo",
            "SupportProjectileAccelerationPlayerThree",
            "SupportEshsRadiancePlayer",
            "SupportExtractionPlayer",
        ] {
            let mut b = b.clone();
            if link == "SupportExtractionPlayer" && !base.is_empty() {
                continue;
            }
            support(&mut b, link);
            b.include_in_full_dps(0, true);
            for (inputs, custom) in [
                ("", ""),
                (
                    r#"<Input name="enemyChaosResist" number="25"/>"#,
                    "30% increased Projectile Speed",
                ),
                (
                    r#"<Input name="enemyChaosResist" number="-40"/>"#,
                    "10% reduced Projectile Speed",
                ),
            ] {
                emit(&configured(&b, inputs, custom));
            }
            if link == "SupportProjectileAccelerationPlayerThree" {
                emit(&configured(
                    &b,
                    "",
                    "30% increased Projectile Speed\n25% less Projectile Speed",
                ));
            }
        }
    }
}
fn combo_cases() {
    let chakra = "Skills deal 8% increased Damage per Combo consumed, up to 40%";
    for id in ["TempestBellPlayer", "MeleeQuarterstaffPlayer"] {
        let mut b = attack("Razor Quarterstaff", id, true);
        b.include_in_full_dps(0, true);
        for n in [0, 3, 5, 10] {
            b.set_skill_counter("multiplierCombo", n);
            emit(&configured(&b, "", chakra));
        }
    }
    for (base, id, link, field) in [
        (
            "Forge Maul",
            "LeapSlamPlayer",
            "SupportVruunsInevitability",
            "multiplierCombo",
        ),
        (
            "Razor Quarterstaff",
            "MeleeQuarterstaffPlayer",
            "SupportCulminationPlayer",
            "multiplierCombo",
        ),
        (
            "Razor Quarterstaff",
            "MeleeQuarterstaffPlayer",
            "SupportCulminationPlayerTwo",
            "multiplierCombo",
        ),
        (
            "Shortsword",
            "BonespearFieldPlayer",
            "SupportCulminationPlayerTwo",
            "multiplierCombo",
        ),
        (
            "Gemini Crossbow",
            "ExplosiveGrenadePlayer",
            "SupportAdhesiveGrenadesPlayer",
            "adhesiveGrenadesStationary",
        ),
        (
            "Gemini Crossbow",
            "ExplosiveGrenadePlayer",
            "SupportAdhesiveGrenadesPlayerTwo",
            "adhesiveGrenadesStationary",
        ),
        (
            "Heavy Bow",
            "LightningArrowPlayer",
            "SupportDauntlessPlayer",
            "conditionStationary",
        ),
        (
            "",
            "FlameblastPlayer",
            "SupportBurgeonPlayer",
            "multiplierChannelling",
        ),
        (
            "Forge Maul",
            "SuperchargedSlamPlayer",
            "SupportBurgeonPlayerTwo",
            "multiplierChannelling",
        ),
        (
            "Heavy Bow",
            "PoisonBurstArrowPlayer",
            "SupportArakaalisLustPlayer",
            "poison",
        ),
        ("", "SparkPlayer", "SupportArakaalisLustPlayer", "poison"),
        (
            "Heavy Bow",
            "LightningArrowPlayer",
            "SupportBlindsidePlayer",
            "blind",
        ),
        ("", "FireballPlayer", "SupportBlindsidePlayer", "blind"),
        (
            "Heavy Bow",
            "LightningArrowPlayer",
            "SupportChargeInhibitionPlayer",
            "charge",
        ),
        (
            "",
            "FireballPlayer",
            "SupportChargeInhibitionPlayer",
            "charge",
        ),
        (
            "Gemini Crossbow",
            "GalvanicRoundsAmmoPlayer",
            "SupportAutoReloadPlayer",
            "",
        ),
        (
            "Forge Maul",
            "LeapSlamPlayer",
            "SupportAftershockChancePlayer",
            "",
        ),
        (
            "Forge Maul",
            "LeapSlamPlayer",
            "SupportAftershockChancePlayerTwo",
            "",
        ),
        (
            "Basket Trap",
            "ShrapnelTrapThrowPlayer",
            "SupportRearmPlayer",
            "",
        ),
        (
            "Basket Trap",
            "ShrapnelTrapThrowPlayer",
            "SupportRearmPlayerTwo",
            "",
        ),
    ] {
        let mut b = if base.is_empty() {
            {
                let mut b = Build::default();
                b.set_level(85);
                add_decay_gem(&mut b, id, 20, None);
                b
            }
        } else {
            attack(base, id, true)
        };
        support(&mut b, link);
        b.include_in_full_dps(0, true);
        let ns: &[u32] = match field {
            "" | "blind" => &[0, 1],
            "charge" => &[0, 1, 2, 3],
            "multiplierCombo" => &[0, 1, 9, 10, 11, 50],
            _ => &[0, 1, 2, 4, 5, 10],
        };
        for &n in ns {
            match field {
                "blind" => b.set_condition("EnemyBlinded", n != 0),
                "charge" => {
                    for i in 0..3 {
                        b.set_charges(i, n == i as u32 + 1, None);
                    }
                }
                "poison" => b.set_enemy_ailment_stacks("Poison", n),
                "" => b.set_level(if n == 0 { 1 } else { 85 }),
                _ => b.set_skill_counter(field, n),
            }
            let st = b.calculate();
            assert!(st.attack.is_some() || st.spell.is_some(), "{id} {link}");
            emit(&b);
        }
    }
}
fn condition_link_cases() {
    let recovery = "40% increased Cooldown Recovery Rate";
    for mut b in [
        stage_sample("FireballPlayer", 20, 0),
        attack("Forge Maul", "RollingSlamPlayer", true),
    ] {
        for support_enabled in [false, true] {
            if support_enabled {
                support(&mut b, "SupportHourglassPlayer");
            }
            let build = configured(&b, "", recovery);
            let stats = build.calculate();
            let expected = if support_enabled {
                &stats.applied
            } else {
                &stats.inactive
            };
            assert!(
                expected.iter().any(|(_, line)| line == recovery),
                "{:?}",
                stats.omitted
            );
            emit(&build);
        }
    }
    for hourglass in [false, true] {
        let mut storm = stage_sample("ThunderstormPlayer", 20, 0);
        support(&mut storm, "SupportMorganasTempestPlayer");
        if hourglass {
            support(&mut storm, "SupportHourglassPlayer");
        }
        emit(&storm);
    }
    conditional_recovery_and_damage_cases();
    for (base, skill, links, condition) in [
        (
            "",
            "FireballPlayer",
            &["SupportVoranasSiege"][..],
            "EnemyIsolated",
        ),
        (
            "Forge Maul",
            "LeapSlamPlayer",
            &["SupportVoranasSiege"][..],
            "EnemyIsolated",
        ),
        (
            "Forge Maul",
            "LeapSlamPlayer",
            &[
                "SupportAdmixturePlayer",
                "SupportPoisonPlayerThree",
                "SupportBleedPlayerFour",
                "SupportBloodlustPlayer",
            ][..],
            "EnemyBleeding",
        ),
        (
            "Forge Maul",
            "LeapSlamPlayer",
            &["SupportAdmixturePlayer"][..],
            "EnemyPoisoned",
        ),
        (
            "Forge Maul",
            "ArmourBreakerPlayer",
            &["SupportExploitWeaknessPlayer"][..],
            "EnemyArmourBroken",
        ),
        (
            "Heavy Bow",
            "LightningArrowPlayer",
            &[
                "SupportChargedShotsPlayer",
                "SupportChargedShotsPlayerTwo",
                "SupportElementalArmamentPlayerThree",
            ][..],
            "EnemyIgnited",
        ),
        (
            "",
            "FireballPlayer",
            &["SupportFrostfirePlayer"][..],
            "EnemyFrozen",
        ),
        (
            "",
            "FireballPlayer",
            &["SupportZenithPlayer", "SupportZenithPlayerTwo"][..],
            "FullMana",
        ),
    ] {
        for link in links {
            let mut b = if base.is_empty() {
                let mut b = Build::default();
                b.set_level(85);
                add_decay_gem(&mut b, skill, 20, None);
                b
            } else {
                attack(base, skill, false)
            };
            support(&mut b, link);
            b.include_in_full_dps(0, true);
            assert!(
                b.calculate().attack.is_some() || b.calculate().spell.is_some(),
                "{skill} {link}"
            );
            for active in [false, true] {
                b.set_condition(condition, active);
                emit(&b);
                emit(&configured(
                    &b,
                    "",
                    "50% chance to Poison on Hit\n50% chance to inflict Bleeding",
                ));
            }
        }
    }
}
fn pact_cases() {
    for link in ["SupportMinionPactPlayer", "SupportMinionPactPlayerTwo"] {
        let mut dot = Build::default();
        dot.set_level(85);
        add_decay_gem(&mut dot, "ContagionPlayer", 20, None);
        support_or_skill(&mut dot, link, Some(0));
        dot.include_in_full_dps(0, true);
        for count in [None, Some(1)] {
            dot.set_minions_in_presence(count);
            emit(&dot);
        }
        for attack_skill in [false, true] {
            let mut b = if attack_skill {
                attack("Heavy Bow", "LightningArrowPlayer", true)
            } else {
                let mut b = Build::default();
                b.set_level(85);
                support_or_skill(&mut b, "FireballPlayer", None);
                b
            };
            support_or_skill(&mut b, link, Some(0));
            b.include_in_full_dps(0, true);
            assert!(b.calculate().attack.is_some() || b.calculate().spell.is_some());
            for count in [None, Some(1), Some(4), Some(0)] {
                b.set_minions_in_presence(count);
                emit(&b);
            }
            b.set_minions_in_presence(None);
            for minion in [
                "SummonSkeletalSnipersPlayer",
                "RaiseZombiePlayer",
                "HyenaCacklePlayer",
                "UnearthPlayer",
            ] {
                let mut other = b.clone();
                add_decay_gem(&mut other, minion, 20, None);
                emit(&other);
                other.set_minions_in_presence(Some(0));
                emit(&other);
            }
        }
    }
    for id in [
        "SummonSkeletalBrutesPlayer",
        "SummonSkeletalWarriorsPlayer",
        "RaiseZombiePlayer",
        "WildProtectorPlayer",
    ] {
        for link in [
            "SupportElementalArmyPlayer",
            "SupportMinionMeleeSplashPlayer",
            "SupportMinionMeleeSplashPlayerTwo",
        ] {
            let mut b = minion_sample(id, 20, 20);
            support_or_skill(&mut b, link, Some(0));
            assert!(b.calculate().minion.is_some(), "{id} {link}");
            b.include_in_full_dps(0, true);
            emit(&b);
        }
    }
}
fn subjugation_cases() {
    let mut b = stage_sample("SparkPlayer", 1, 0);
    b.set_enemy("None");
    add_decay_gem(&mut b, "WarBannerReservationPlayer", 20, None);
    support_or_skill(&mut b, "SupportRefractionPlayerThree", Some(1));
    for (armour, expected) in [(999, 0.), (30000, 60.), (39999, 78.), (45000, 80.)] {
        let mut b = configured(&b, "", &format!("+{armour} to Armour"));
        assert_eq!(b.calculate().exposure, [0.; 3]);
        emit(&b);
        b.set_condition("BannerPlanted", true);
        assert_eq!(b.calculate().exposure, [expected; 3]);
        emit(&b);
        b.set_enemy("Boss");
        assert_eq!(b.calculate().exposure, [expected / 2.; 3]);
        emit(&b);
        b.select_skill(1);
        assert!(b.calculate().utility.is_some());
        emit(&b);
    }
}
fn exposure_cases() {
    subjugation_cases();
    let mut warcry = Build::default();
    warcry.set_level(85);
    support_or_skill(&mut warcry, "SparkPlayer", None);
    support_or_skill(&mut warcry, "SeismicCryPlayer", None);
    support_or_skill(&mut warcry, "SupportExposingCryPlayer", Some(1));
    warcry.set_condition("EnemyLightningExposure", true);
    emit(&warcry);
    support_or_skill(&mut warcry, "SupportPotentExposurePlayer", Some(1));
    emit(&warcry);
    for (skill, element, link) in [
        (
            "FireballPlayer",
            "EnemyFireExposure",
            "SupportFireExposurePlayer",
        ),
        (
            "SparkPlayer",
            "EnemyLightningExposure",
            "SupportLightningExposurePlayer",
        ),
        (
            "FrostboltPlayer",
            "EnemyColdExposure",
            "SupportColdExposurePlayer",
        ),
    ] {
        let mut b = Build::default();
        b.set_level(85);
        support_or_skill(&mut b, skill, None);
        b.include_in_full_dps(0, true);
        b.set_condition(element, true);
        emit(&b);
        support_or_skill(&mut b, link, Some(0));
        for enemy in ["None", "Pinnacle"] {
            let mut copy = b.clone();
            copy.set_enemy(enemy);
            emit(&copy);
            emit(&configured(&copy, "", "25% increased Exposure Effect"));
            let mut other = copy.clone();
            support_or_skill(&mut other, "SparkPlayer", None);
            support_or_skill(&mut other, "SupportPotentExposurePlayer", Some(1));
            emit(&other);
            support_or_skill(&mut copy, "SupportPotentExposurePlayer", Some(0));
            emit(&copy);
            copy.set_condition(element, false);
            emit(&copy);
            support_or_skill(&mut copy, "FrostBombPlayer", None);
            emit(&copy);
            support_or_skill(&mut copy, "SupportPotentExposurePlayer", Some(1));
            copy.set_condition(element, true);
            emit(&copy);
            emit(&configured(
                &copy,
                "",
                "Cold Exposure you inflict lowers Total Cold Resistance by an extra 25%",
            ));
        }
    }
    for mut b in [
        attack("Hardwood Spear", "PrimalStrikesPlayer", true),
        attack("Makeshift Crossbow", "OilGrenadePlayer", true),
        guard_monster("SummonSpectrePlayer"),
    ] {
        add_decay_gem(&mut b, "FireballPlayer", 20, None);
        b.select_skill(1);
        emit(&b);
        add_decay_gem(&mut b, "FrostBombPlayer", 20, None);
        emit(&b);
    }
}
fn oil_cases() {
    for id in ["SummonSpectrePlayer", "SummonBeastPlayer"] {
        for enemy in ["None", "Pinnacle", "Uber"] {
            let mut b = guard_monster(id);
            b.set_enemy(enemy);
            emit(&b);
            add_decay_gem(&mut b, "FireballPlayer", 20, None);
            b.select_skill(1);
            b.include_in_full_dps(1, true);
            emit(&b);
            assert!(b.set_monster_action(0, 1));
            emit(&b);
        }
    }
}
fn sniper_sample() -> Build {
    let mut b = minion_sample("SummonSkeletalSnipersPlayer", 20, 20);
    assert!(b.set_minion_action(0, 2, 3));
    b.include_in_full_dps(0, true);
    b
}
fn summon_action_cases() {
    let mut seen = std::collections::HashSet::new();
    for gem in &game().gems {
        if !seen.insert(&gem.skill) {
            continue;
        }
        for (action, part, _) in game().minion_actions(&gem.skill) {
            if action == 1 && part == 1 && !gem.skill.contains("Cleric") {
                continue;
            }
            for (level, quality) in [(1, 0), (20, 0), (20, 20), (40, 20)] {
                let mut b = minion_sample(&gem.skill, level, quality);
                assert!(b.set_minion_action(0, action, part));
                assert_eq!(b.minion_action(0), Some((action, part)));
                assert!(
                    b.calculate().minion.is_some(),
                    "{} {action} {part}",
                    gem.skill
                );
                b.include_in_full_dps(0, true);
                emit(&b);
            }
        }
    }
}
fn monster_action_cases() {
    for (i, (key, _, _)) in game().monsters().enumerate() {
        for (action, name, available) in game().monster_actions(key).skip(1) {
            let id = if (i + action) % 2 == 0 {
                "SummonSpectrePlayer"
            } else {
                "SummonBeastPlayer"
            };
            let mut b = minion_sample(id, 20, 0);
            assert!(b.set_monster(0, key));
            assert!(b.set_monster_action(0, action));
            assert_eq!(b.monster_action(0), Some(action));
            assert_eq!(b.calculate().minion.is_some(), available, "{key} {name}");
            assert!(available, "unreviewed action {key} {name}");
            b.include_in_full_dps(0, true);
            emit(&b);
        }
    }
}
fn monster_cases() {
    for (i, (key, name, supported)) in game().monsters().enumerate() {
        let id = if i % 2 == 0 {
            "SummonSpectrePlayer"
        } else {
            "SummonBeastPlayer"
        };
        let mut b = minion_sample(id, 20, 0);
        assert!(b.set_monster(0, key));
        assert_eq!(b.selected_monster(0), Some(key));
        assert_eq!(b.calculate().minion.is_some(), supported, "{name} {key}");
        emit(&b);
    }
}
fn creature(name: &str) -> Build {
    let mut b = minion_sample("SummonBeastPlayer", 20, 20);
    let id = game().monsters().find(|(_, n, _)| *n == name).unwrap().0;
    assert!(b.set_monster(0, id));
    b
}
fn loyalty_sample() -> Build {
    let mut b = creature("Lightless Abomination");
    support_or_skill(&mut b, "SupportLoyaltyPlayer", Some(0));
    b
}
fn spectre_cases() {
    for mut b in [creature("Serpent Shaman"), loyalty_sample()] {
        for enemy in ["None", "Pinnacle"] {
            b.set_enemy(enemy);
            emit(&b);
            let mut other = b.clone();
            add_decay_gem(&mut other, "FireballPlayer", 15, None);
            other.select_skill(1);
            emit(&other);
        }
    }
    let mut b = loyalty_sample();
    assert!(b.calculate().minion.is_some());
    b.set_ally_life(2, Some(10));
    emit(&b);
    b.set_ally_life(2, None);
    let mut g = b.skills()[0].gems[1].clone();
    g.enabled = false;
    b.update_gem(0, 1, &g);
    emit(&b);
    for (id, text) in [
        (
            "SummonBeastPlayer",
            "15% of Damage from Hits is taken from your Damageable Companion's Life before you",
        ),
        (
            "SummonSpectrePlayer",
            "5% of Damage from Hits is taken from your Spectres' Life before you",
        ),
    ] {
        for name in ["Lightless Abomination", "Lightless Moray"] {
            let key = game().monsters().find(|(_, n, _)| *n == name).unwrap().0;
            for (level, q) in [(1, 0), (20, 0), (20, 20), (40, 0)] {
                let mut b = minion_sample(id, level, q);
                assert!(b.set_monster(0, key));
                let b = configured(&b, "", text);
                assert!(b.calculate().minion.is_some(), "{name}");
                emit(&b);
                if level == 20 && q == 0 {
                    let faster = configured(&b, "", "25% increased Cast Speed");
                    let before = b.calculate();
                    let after = faster.calculate();
                    assert!(after.action_time().unwrap() < before.action_time().unwrap());
                    assert_eq!(after.minion.unwrap().speed, before.minion.unwrap().speed);
                    emit(&faster);
                }
            }
        }
    }
}
fn kinship_cases() {
    for b in [
        creature("Lightless Moray"),
        minion_sample("RhoaMountPlayer", 20, 20),
        minion_sample("WildProtectorPlayer", 20, 20),
        minion_sample("WolfPackPlayer", 20, 20),
        minion_sample("SummonSkeletalWarriorsPlayer", 20, 20),
    ] {
        for extra in [
            "Trusted Kinship",
            "25% increased Reservation Efficiency of Companion Skills",
            "20% less Reservation Efficiency of non-Companion Skills",
            "Trusted Kinship\n10% increased Reservation Efficiency",
        ] {
            for mixed in [false, true] {
                let mut mixed_build = b.clone();
                if mixed {
                    add_decay_gem(&mut mixed_build, "EternalRagePlayer", 20, None);
                }
                mixed_build.select_skill(0);
                let fixture = configured(&mixed_build, "", &format!("+370 to Spirit\n{extra}"));
                assert_eq!(
                    fixture.calculate().spirit_reservation.reserved > 0,
                    mixed || b.skills()[0].gems[0].skill != "WildProtectorPlayer"
                );
                emit(&fixture);
            }
        }
    }
}
fn special_summon_cases() {
    let mut spirits = minion_sample("AncestralSpiritsPlayer", 20, 20);
    spirits.include_in_full_dps(0, true);
    let types = spirits.summon_types(0).collect::<Vec<_>>();
    assert_eq!(types.len(), 4);
    for (key, _) in types {
        assert!(spirits.set_summon_type(0, key));
        assert_eq!(spirits.selected_summon(0), Some(key));
        assert_eq!(spirits.minion_action(0), Some((1, 1)));
        for (index, part, _) in spirits.minion_choices(0).collect::<Vec<_>>() {
            assert!(spirits.set_minion_action(0, index, part));
            emit(&spirits);
            emit(&configured(
                &spirits,
                "",
                "+37 to Strength\n+33 to Dexterity",
            ));
        }
    }
    for id in [
        "AncestralSpiritsPlayer",
        "SummonWaterDjinnPlayer",
        "SummonSandDjinnPlayer",
        "SummonFireDjinnPlayer",
        "WardboundMinionsPlayer",
        "SummonSpiralingConspiracyPlayer",
        "AzmerianSwarmPlayer",
        "SupportingFirePlayer",
        "CorpseBeetlesPlayer",
    ] {
        for (level, q) in [(1, 0), (20, 0), (20, 20), (40, 20)] {
            let mut b = minion_sample(id, level, q);
            b.include_in_full_dps(0, true);
            assert!(b.calculate().minion.is_some(), "{id}");
            emit(&b);
            if id == "CorpseBeetlesPlayer" {
                emit(&configured(&b, "", "25% increased Cooldown Recovery Rate"));
            }
            if id == "AzmerianSwarmPlayer" {
                assert!(b.calculate().skill_durations[0].is_some());
                emit(&configured(&b, "", "27% increased Skill Effect Duration"));
            }
            if matches!(
                id,
                "SupportingFirePlayer" | "AzmerianSwarmPlayer" | "AncestralSpiritsPlayer"
            ) {
                emit(&configured(&b, "", "+37 to Strength\n+33 to Dexterity"));
            }
        }
    }
}
fn granted_minion_cases() {
    // A summon without a reservation or utility action must also resolve
    // the level of a custom item grant before calculating minion damage.
    let mut zombie = stage_sample("SparkPlayer", 1, 0);
    let item = zombie
        .add_item(
            "Rarity: RARE\nTest\nStoic Sceptre\nImplicits: 0\nGrants Skill: Level 20 Raise Zombie",
        )
        .unwrap();
    zombie.equip(&item, Some("Weapon 2"));
    zombie.select_skill(1);
    assert_eq!(zombie.calculate().minion.unwrap().gem_level, 1);
    emit(&zombie);
    let mut zombie = configured(&zombie, "", "+200 to Intelligence");
    assert_eq!(zombie.calculate().minion.unwrap().gem_level, 19);
    emit(&zombie);
    zombie.set_level(90);
    assert_eq!(zombie.calculate().minion.unwrap().gem_level, 20);
    emit(&zombie);
    for (name, id) in [
        ("Hysseg's Claw", "HyenaCacklePlayer"),
        ("Sylvan's Effigy", "SummonAzmerianWolfPlayer"),
        ("The Dark Defiler", "SummonSkeletalWarriorsPlayer"),
    ] {
        let mut b = stage_sample("SparkPlayer", 1, 0);
        unique_item(&mut b, name, "Weapon 1");
        assert_eq!(b.skills()[1].gems[0].skill, id);
        b.select_skill(1);
        b.include_in_full_dps(1, true);
        for level in [1, 95] {
            b.set_level(level);
            let m = b.calculate().minion.unwrap();
            if level == 1 {
                assert_eq!(m.gem_level, 1);
            }
            emit(&b);
        }
        let mut b = configured(&b, "", "+200 to Intelligence");
        emit(&b);
        support_or_skill(&mut b, "SupportFeedingFrenzyPlayerTwo", Some(1));
        emit(&b);
    }
    let mut b = stage_sample("SparkPlayer", 1, 0);
    b.set_level(95);
    let sceptre=b.add_item("Rarity: NORMAL\nRattling Sceptre\nImplicits: 1\nGrants Skill: Level 20 Skeletal Warrior Minion").unwrap();
    b.equip(&sceptre, Some("Weapon 2"));
    b.select_skill(1);
    assert_eq!(b.calculate().minion.unwrap().gem_level, 1);
    emit(&b);
    let b = configured(&b, "", "+200 to Intelligence");
    assert_eq!(b.calculate().minion.unwrap().gem_level, 20);
    emit(&b);
}
fn companion_cases() {
    for id in [
        "SummonAzmerianWolfPlayer",
        "RhoaMountPlayer",
        "WolfPackPlayer",
    ] {
        let mut b = minion_sample(id, 20, 0);
        support(&mut b, "SupportTangMazusThuriblePlayer");
        b.include_in_full_dps(0, true);
        emit(&b);
        emit(&configured(
            &b,
            "",
            "+1003 to Evasion Rating\n+555 to Deflection Rating\n30% increased Evasion Rating",
        ));
    }
    granted_minion_cases();
    let b = attack("Heavy Bow", "LightningArrowPlayer", false);
    let mut b = configured(
        &b,
        "",
        "40% increased Damage while your Companion is in your Presence\n11% increased Attack Speed while your Companion is in your Presence\n20% increased Armour, Evasion and Energy Shield while your Companion is in your Presence\n20% increased Life Recovery Rate while your Companion is in your Presence\nRegenerate 10 Life per second",
    );
    let base = b.calculate().attack.unwrap().dps;
    emit(&b);
    for id in ["SummonSkeletalWarriorsPlayer", "SummonAzmerianWolfPlayer"] {
        add_decay_gem(&mut b, id, 20, None);
        b.select_skill(0);
        assert_eq!(
            b.calculate().attack.unwrap().dps > base,
            id == "SummonAzmerianWolfPlayer"
        );
        emit(&b);
    }
    b.set_condition("CompanionInPresence", false);
    assert!(
        !Build::import(&b.code())
            .unwrap()
            .condition("CompanionInPresence")
    );
    assert_eq!(b.calculate().attack.unwrap().dps, base);
    emit(&b);
    b.set_condition("CompanionInPresence", true);
    b.set_group_weapon_sets(2, [false, true, false]);
    assert!(b.calculate().attack.unwrap().dps > base);
    emit(&b);
    b.set_group_weapon_sets(2, [true, true, true]);
    let mut wolf = b.skills()[2].gems[0].clone();
    wolf.enabled = false;
    b.update_gem(2, 0, &wolf);
    assert_eq!(b.calculate().attack.unwrap().dps, base);
    emit(&b);
    let mut wolf = minion_sample("SummonAzmerianWolfPlayer", 20, 0);
    support(&mut wolf, "SupportViridisLeadPlayer");
    wolf.include_in_full_dps(0, true);
    assert!(wolf.calculate().minion.is_some());
    emit(&wolf);
    for id in [
        "RaiseZombiePlayer",
        "RhoaMountPlayer",
        "SummonAzmerianWolfPlayer",
        "HyenaCacklePlayer",
        "SummonInfernalHoundPlayer",
        "WolfPackPlayer",
        "WildProtectorPlayer",
    ] {
        for (level, q) in [(1, 0), (20, 0), (20, 20), (40, 0)] {
            let b = minion_sample(id, level, q);
            let stats = b.calculate();
            assert!(stats.minion.is_some(), "{id} {level}");
            assert_eq!(
                stats.skill_durations[0].is_some(),
                id == "RaiseZombiePlayer"
            );
            emit(&b);
            if id == "RaiseZombiePlayer" {
                assert!(stats.skill_movement.is_some());
                emit(&configured(
                    &b,
                    "",
                    "27% increased Skill Effect Duration\n20% increased Cast Speed",
                ));
            }
        }
    }
}
fn minion_cases() {
    for kind in [
        "Warriors",
        "Snipers",
        "Reavers",
        "Brutes",
        "Arsonists",
        "StormMages",
        "FrostMages",
    ] {
        let id = format!("SummonSkeletal{kind}Player");
        for (level, q) in [(1, 0), (12, 20), (20, 0), (20, 20), (40, 0)] {
            let b = minion_sample(&id, level, q);
            assert!(b.calculate().minion.is_some(), "{id}");
            emit(&b);
        }
        for links in [
            &[
                "SupportHulkingMinionsPlayer",
                "SupportFeedingFrenzyPlayerTwo",
            ][..],
            &["SupportMinionMasteryPlayer", "SupportMeatShieldPlayer"],
            &["SupportMeatShieldPlayerTwo"],
            &["SupportFeedingFrenzyPlayer"],
        ] {
            let mut b = minion_sample(&id, 10, 20);
            for link in links {
                support(&mut b, link);
            }
            assert!(b.calculate().minion.is_some(), "{links:?}");
            emit(&b);
        }
        let b = minion_sample(&id, 17, 20);
        emit(&configured(
            &b,
            r#"<Input name="enemyArmour" number="985"/><Input name="enemyBlockChance" number="17"/>"#,
            "Minions gain 25% of Physical Damage as Extra Chaos Damage",
        ));
        let mut uber = b.clone();
        uber.set_enemy("Uber");
        emit(&uber);
        for custom in [
            "Minions deal 37% increased Damage\nMinions have 13% increased maximum Life\nMinions have 20% increased Attack and Cast Speed\nMinions have 15% increased Critical Hit Chance\nMinions have 15% increased Critical Damage Bonus",
            "100% increased Damage\n25% increased Attack Speed\n50% increased Cast Speed\n70% increased maximum Life",
            "+2 to Level of all Minion Skills\nMinions have 13% increased Attack Speed",
        ] {
            emit(&configured(&b, "", custom));
        }
    }
}
fn stage_sample(id: &str, stages: u32, quality: i32) -> Build {
    let mut b = Build::default();
    b.set_level(85);
    support_or_skill(&mut b, id, None);
    let mut g = b.skills()[0].gems[0].clone();
    g.stages = Some(stages);
    g.quality = quality;
    b.update_gem(0, 0, &g);
    b
}
fn stage_cases() {
    let mut b = weapon_action_sample("WhirlingSlashPlayer", true);
    b.set_skill_part(0, 2);
    b.include_in_full_dps(0, true);
    add_decay_gem(&mut b, "SolarOrbPlayer", 20, None);
    b.include_in_full_dps(1, true);
    for buffs in [
        [true, false, false],
        [false, true, false],
        [false, false, true],
        [true; 3],
        [false; 3],
    ] {
        b.set_whirlwind_buffs(buffs);
        for skill in [0, 1] {
            b.select_skill(skill);
            let saved = Build::import(&b.xml()).unwrap();
            assert_eq!(saved.whirlwind_buffs(), buffs);
            emit(&saved);
            assert!(!saved.condition("EnemyIgnited"));
            assert_eq!(saved.enemy_shock(), 0);
            assert_eq!(saved.enemy_chill(), 0);
        }
    }
    for (id, limit) in [("WhirlingSlashPlayer", 3), ("WhirlwindLancePlayer", 4)] {
        let mut storm = weapon_action_sample(id, true);
        storm.plan = ascendancy("Gemling Legionnaire");
        storm.plan.toggle(14429, 1).unwrap();
        storm.set_whirlwind_buffs([true; 3]);
        storm.set_whirlwind_stages(limit);
        let mut gem = storm.skills()[0].gems[0].clone();
        gem.quality = 20;
        storm.update_gem(0, 0, &gem);
        for part in [1, 2] {
            storm.set_skill_part(0, part);
            assert!(storm.calculate().attack.is_some());
            emit(&storm);
        }
        let mut b = weapon_action_sample(id, true);
        let mut g = b.skills()[0].gems[0].clone();
        g.level = 20;
        for quality in [0, 20] {
            g.quality = quality;
            b.update_gem(0, 0, &g);
            for part in [1, 2] {
                b.set_skill_part(0, part);
                for n in [1, 2, 3, 4] {
                    b.set_whirlwind_stages(n);
                    let saved = Build::import(&b.xml()).unwrap();
                    assert_eq!(saved.whirlwind_stages(), n);
                    let result = saved.calculate();
                    assert!(result.attack.is_some());
                    assert_eq!(result.whirlwind_limit, (part == 2).then_some(limit));
                    emit(&saved);
                }
            }
        }
    }
    for (b, channel, grenade) in [
        (stage_sample("FlameblastPlayer", 5, 20), true, false),
        (stage_sample("BonestormPlayer", 5, 0), true, false),
        (stage_sample("SparkPlayer", 1, 0), false, false),
        (stage_sample("InfernalCryPlayer", 1, 0), false, false),
        (
            attack("Wooden Club", "ShockwaveTotemPlayer", true),
            false,
            false,
        ),
        (
            attack("Makeshift Crossbow", "ExplosiveGrenadePlayer", true),
            false,
            true,
        ),
        (
            attack("Makeshift Crossbow", "ExplosiveShotAmmoPlayer", true),
            false,
            false,
        ),
    ] {
        let mods = "10% increased Skill Speed\nChannelling Skills deal 25% increased Damage\n3% increased Skill Speed with Channelling Skills\n12% increased Grenade Damage\n30% increased Grenade Area of Effect\n30% increased Cooldown Recovery Rate for Grenade Skills\nGrenade Skills have +1 Cooldown Use\nGrenades have 20% chance to activate a second time\nGrenade Skills Fire an additional Projectile\n25% increased Skill Effect Duration for Grenade Skills";
        let b = configured(&b, "", mods);
        emit(&b);
        let stats = b.calculate();
        for (line, active) in mods.lines().zip(
            [true, channel, channel]
                .into_iter()
                .chain(std::iter::repeat(grenade)),
        ) {
            let log = if active {
                &stats.applied
            } else {
                &stats.inactive
            };
            assert!(
                log.iter().any(|(_, text)| text == line),
                "{line} active={active} for {}",
                b.skills()[0].gems[0].name
            );
        }
    }

    for id in ["BonestormPlayer", "FlameblastPlayer"] {
        for (stages, quality) in [(1, 0), (2, 0), (5, 0), (7, 20), (20, 20)] {
            let b = stage_sample(id, stages, quality);
            let b = configured(
                &b,
                "",
                "20% increased Cast Speed\nLeech 10% of Fire Damage as Life\nLeech 15% of Physical Damage as Mana\nGain 5 Energy Shield per Enemy Hit",
            );
            assert!(b.calculate().spell.as_ref().unwrap().channel_time.is_some());
            emit(&b);
        }
    }
    for n in [111, 30000] {
        let mut b = Build::default();
        support_or_skill(&mut b, "DetonateDeadPlayer", None);
        b.set_corpse_life(Some(n));
        emit(&b);
    }
}
fn spell_hit_cases() {
    for id in [
        "BoneBlastPlayer",
        "BonestormPlayer",
        "WeaponGrantedChaosboltPlayer",
        "DetonateDeadPlayer",
        "FireboltPlayer",
        "FlameblastPlayer",
        "FreezingShardsPlayer",
        "IcestormPlayer",
        "LightningBoltPlayer",
        "PowerSiphonPlayer",
        "ReapPlayer",
        "ArohonguiBloodMoonPlayer",
        "ShardOfWinterPlayer",
        "VileDisruptionPlayer",
    ] {
        let mut b = Build::default();
        b.set_level(85);
        support_or_skill(&mut b, id, None);
        let mut gem = b.skills()[0].gems[0].clone();
        for level in [1, 20, 40] {
            gem.level = level;
            b.update_gem(0, 0, &gem);
            let loaded = if level == 20 {
                configured(
                    &b,
                    "",
                    "31% increased Spell Damage\n24% increased Cast Speed\n40% increased Critical Hit Chance for Spells\n15% increased Area Damage\nAdds 5 to 10 Cold Damage to Spells\n20% increased Cooldown Recovery Rate",
                )
            } else {
                b.clone()
            };
            assert!(loaded.calculate().spell.is_some(), "{id}");
            emit(&loaded);
        }
    }
}

fn spell_cases() {
    let gem = |id: &str| game().gems.iter().find(|g| g.skill == id).unwrap();
    for id in [
        "SparkPlayer",
        "FireballPlayer",
        "FrostboltPlayer",
        "ArcPlayer",
        "IceNovaPlayer",
        "BallLightningPlayer",
        "EyeOfWinterPlayer",
    ] {
        let mut b = Build::default();
        b.add_gem(gem(id), None).unwrap();
        let mut instance = b.skills()[0].gems[0].clone();
        for level in [1, 10, 20, 30, 40] {
            instance.level = level;
            b.update_gem(0, 0, &instance);
            emit(&b);
        }
        instance.level = 20;
        b.update_gem(0, 0, &instance);
        for delta in [-1, 1] {
            let xml = b.xml().replace(
                "<Gem ",
                &format!(r#"<Gem corrupted="true" corruptLevel="{delta}" "#),
            );
            let corrupted = Build::import(&xml).unwrap();
            assert_ne!(corrupted.calculate().spell, b.calculate().spell);
            emit(&corrupted);
        }
        let modified = configured(
            &b,
            r#"<Input name="enemyIsBoss" string="Boss"/>"#,
            "51% increased Spell Damage\n24% increased Cast Speed\n43% increased Critical Hit Chance for Spells\n+26% to Critical Damage Bonus\n17% increased Projectile Damage\n11% increased Area Damage\n31% increased Elemental Damage\n15% more Spell Damage\n22% increased Cold Damage",
        );
        emit(&modified);
        for support in ["SupportRapidCastingPlayer", "SupportRapidCastingPlayerTwo"] {
            let mut supported = modified.clone();
            supported.add_gem(gem(support), Some(0)).unwrap();
            emit(&supported);
        }
        let mut stacked = configured(
            &b,
            "",
            "17% increased Mana Cost Efficiency\n23% increased Cost Efficiency\n15% increased Mana Cost of Skills\n12% increased Critical Damage Bonus",
        );
        for support in [
            "SupportConsideredCastingPlayer",
            "SupportIncreasedCriticalDamagePlayer",
            "SupportElementalFocusPlayer",
            "SupportRapidCastingPlayerTwo",
        ] {
            stacked.add_gem(gem(support), Some(0)).unwrap();
        }
        emit(&stacked);
        let mut never_crit = b.clone();
        never_crit
            .add_gem(gem("SupportControlledDestructionPlayer"), Some(0))
            .unwrap();
        emit(&never_crit);
        emit(&configured(
            &b,
            r#"<Input name="enemyIsBoss" string="Uber"/>"#,
            "Damage Penetrates 17% Elemental Resistances\nDamage Penetrates 52% Fire Resistance\nHits have 50% chance to treat Enemy Monster Elemental Resistance values as inverted",
        ));
        emit(&configured(
            &b,
            r#"<Input name="enemyIsBoss" string="None"/><Input name="enemyFireResist" number="-25"/>"#,
            "Damage Penetrates 19% Elemental Resistances",
        ));
    }
}
fn attack(base: &str, skill: &str, rolled: bool) -> Build {
    let mut b = Build::default();
    let affixes = if rolled {
        "\nAdds 7 to 19 Physical Damage\n83% increased Physical Damage\nAdds 3 to 27 Lightning Damage\n+225 to Accuracy Rating\n13% increased Attack Speed\n+2.1% to Critical Hit Chance\n+28% to Critical Damage Bonus"
    } else {
        ""
    };
    let id = b
        .add_item(&format!(
            "Rarity: RARE\nParity Weapon\n{base}\nQuality: 20\nImplicits: 0{affixes}"
        ))
        .unwrap();
    b.equip(&id, Some("Weapon 1"));
    if matches!(
        skill,
        "MeleeSwordSwordPlayer"
            | "ParrySwordPlayer"
            | "ParryDaggerPlayer"
            | "MeleeDaggerDaggerPlayer"
            | "GladiatorsProwessPlayer"
    ) {
        let off = if skill == "ParryDaggerPlayer" {
            "Parrying Dagger"
        } else if base == "Glass Shank" {
            "Simple Dagger"
        } else {
            "Shortsword"
        };
        let second = b
            .add_item(&format!(
                "Rarity: RARE\nOffhand\n{off}\nQuality: 20\nImplicits: 0\n+333 to Accuracy Rating"
            ))
            .unwrap();
        b.equip(&second, Some("Weapon 2"));
    }
    if skill == "MeleeMaceMacePlayer" {
        let second=b.add_item("Rarity: RARE\nSecond\nSmithing Hammer\nQuality: 20\nImplicits: 0\n+333 to Accuracy Rating").unwrap();
        b.equip(&second, Some("Weapon 2"));
    }
    if matches!(skill, "MeleeSpearOffHandPlayer" | "MeleeSwordShieldPlayer") {
        let shield = b
            .add_item("Rarity: RARE\nOffhand\nSplintered Tower Shield\nQuality: 20\nImplicits: 0")
            .unwrap();
        b.equip(&shield, Some("Weapon 2"));
    }
    if !skill.is_empty() {
        let gem = game().gems.iter().find(|g| g.skill == skill).unwrap();
        b.add_gem(gem, None).unwrap();
    }
    if rolled {
        b.set_level(85);
        b = configured(
            &b,
            "",
            "36% increased Attack Damage\n+15% to Critical Damage Bonus\n22% increased Attack Speed\n50% increased Critical Hit Chance\n23% increased Melee Damage\n13% increased Projectile Damage\n11% increased Area Damage\n12% increased Elemental Damage with Attacks\n17% increased Physical Damage\nAdds 6 to 17 Fire Damage to Attacks",
        );
    }
    b
}

fn attack_sample() -> Build {
    let mut b = attack("Heavy Bow", "LightningArrowPlayer", true);
    let gem = game()
        .gems
        .iter()
        .find(|g| g.skill == "SupportRapidAttacksPlayerTwo")
        .unwrap();
    b.add_gem(gem, Some(0)).unwrap();
    b
}

fn support(b: &mut Build, id: &str) {
    b.add_gem(game().gems.iter().find(|g| g.skill == id).unwrap(), Some(0))
        .unwrap();
}

fn crossbow_sample() -> Build {
    let mut b = attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true);
    support(&mut b, "SupportDoubleBarrelPlayerTwo");
    support(&mut b, "SupportAmmoConservationPlayerThree");
    support(&mut b, "SupportNimbleReloadPlayer");
    b
}

fn accuracy_cases() {
    for id in ["FireballPlayer", "SparkPlayer"] {
        let mut cast = stage_sample(id, 1, 0);
        cast.include_in_full_dps(0, true);
        for block in [0., 25., 100.] {
            cast.set_enemy_block_chance(block);
            emit(&configured(
                &cast,
                "",
                "Gain 2 Energy Shield per Enemy Hit with Spells",
            ));
        }
    }
    for mut b in [
        attack("Heavy Bow", "LightningArrowPlayer", true),
        stage_sample("FireballPlayer", 1, 0),
        minion_sample("SummonSkeletalWarriorsPlayer", 17, 20),
        minion_sample("SummonSkeletalStormMagesPlayer", 17, 20),
    ] {
        b.set_enemy_block_chance(37.);
        emit(&b);
        emit(&configured(&b, "", "Monsters cannot Block your Attacks"));
    }
    let mut b = attack("Forge Maul", "SunderPlayer", true);
    b.set_level(85);
    b.include_in_full_dps(0, true);
    let mut g = b.skills()[0].gems[0].clone();
    for q in [0, 13, 20] {
        g.quality = q;
        b.update_gem(0, 0, &g);
        for n in [20., 35., 90., 1005.] {
            b.set_enemy_distance(n);
            assert!(b.calculate().attack.is_some());
            emit(&b);
            emit(&configured(
                &b,
                "",
                "You have no Accuracy Penalty at Distance",
            ));
        }
    }
}
fn distance_cases() {
    for mut base in [
        stage_sample("SparkPlayer", 1, 0),
        attack("Roaring Talisman", "BearMaulPlayer", true),
    ] {
        base.set_rage(30);
        let mut b = configured(
            &base,
            "",
            "12% increased Damage while a Buried Blade is in your Presence\n35% increased Damage while at least 5 Buried Blades are in your Presence\n35% increased Lightning Damage while at least 5 Buried Blades are in your Presence\n2% increased Magnitude of Shock you inflict per Buried Blade in your Presence\n2% increased Rage effect per Buried Blade in your Presence",
        );
        for count in [0, 1, 4, 5] {
            b.set_skill_counter("multiplierBuriedBladesInPresence", count);
            emit(&b);
        }
    }

    let base = attack("Heavy Bow", "LightningArrowPlayer", true);
    let mut b = configured(
        &base,
        "",
        "Projectiles deal 15% increased Damage with Hits against Enemies within 2m\nProjectiles have 22% increased Critical Damage Bonus against Enemies within 2m\nProjectiles deal 25% increased Damage with Hits against Enemies further than 6m\nProjectiles have 22% increased Critical Hit Chance against Enemies further than 6m\nProjectiles have 25% increased Critical Damage Bonus against Enemies further than 6m",
    );
    for distance in [20., 20.1, 59.9, 60.] {
        b.set_enemy_distance(distance);
        emit(&b);
    }
    let mut slam = attack("Wooden Club", "RollingSlamPlayer", false);
    slam.plan.toggle(65193, 1).unwrap();
    let mut slam = configured(
        &slam,
        "",
        "15% increased Melee Damage with Hits on targets within 2 metres\n30% increased Stun Buildup against enemies within 2 metres",
    );
    for (distance, n) in [(20, 4), (21, 4), (20, 0)] {
        slam.set_skill_counter("multiplierNearbyEnemies", n);
        slam.set_enemy_distance(distance);
        emit(&slam);
    }

    let gem = |id: &str| game().gems.iter().find(|g| g.skill == id).unwrap();
    for link in [
        "SupportCloseCombatPlayer",
        "SupportCloseCombatPlayerTwo",
        "SupportFarCombatPlayer",
        "SupportFarCombatPlayerTwo",
    ] {
        let mut b = attack("Heavy Bow", "LightningArrowPlayer", true);
        support(&mut b, link);
        for units in [5., 10., 20., 27.5, 35., 52.5, 70., 100.] {
            b.set_enemy_distance(units);
            assert!(b.calculate().attack.is_some(), "{link}");
            emit(&b);
        }
    }
    for id in ["LightningArrowPlayer", "StormWavePlayer"] {
        let base = attack(
            if id == "LightningArrowPlayer" {
                "Heavy Bow"
            } else {
                "Razor Quarterstaff"
            },
            id,
            false,
        );
        let mut b = configured(
            &base,
            "",
            "Arrows gain Critical Damage Bonus as they travel farther, up to 50% increased Critical Damage Bonus after 7 metres\nProjectiles deal 0% more Hit damage to targets in the first 3.5 metres of their movement, scaling up with distance travelled to reach 20% after 7 metres",
        );
        for units in [35., 52.5, 70.] {
            b.set_enemy_distance(units);
            emit(&b);
        }
    }
    for link in [
        "SupportMultishotPlayer",
        "SupportMultishotPlayerTwo",
        "SupportNovaProjectilesPlayer",
        "SupportNovaProjectilesTwoPlayer",
    ] {
        let mut fire = Build::default();
        add_decay_gem(&mut fire, "FireballPlayer", 20, None);
        for mut b in [
            fire,
            attack("Heavy Bow", "LightningArrowPlayer", true),
            attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true),
        ] {
            let id = b.skills()[0].gems[0].skill.clone();
            if !game().supports_hit(gem(link), Some(&id)) {
                continue;
            }
            support(&mut b, link);
            assert!(b.calculate().damage_summary().is_some(), "{link} {id}");
            emit(&b);
        }
    }
}
fn conditional_level_cases() {
    for mut b in [
        stage_sample("FireballPlayer", 12, 13),
        stage_sample("SparkPlayer", 20, 20),
        attack("Heavy Bow", "LightningArrowPlayer", true),
        attack("Heavy Bow", "HeraldOfIcePlayer", true),
        minion_sample("SummonSkeletalFrostMagesPlayer", 20, 0),
        stage_sample("ArcticArmourPlayer", 20, 0),
    ] {
        support(&mut b, "SupportDiallasDesirePlayer");
        emit(&b);
        emit(&configured(
            &b,
            "",
            "25% increased Cost Efficiency\n20% increased Reservation Efficiency",
        ));
    }
    for (parent, skill, base) in [
        ("SummonMetaTotemSpellTotemPlayer", "SparkPlayer", ""),
        (
            "AncestralWarriorTotemPlayer",
            "EarthquakePlayer",
            "Wooden Club",
        ),
        (
            "MetaMortarCannonPlayer",
            "ExplosiveGrenadePlayer",
            "Makeshift Crossbow",
        ),
    ] {
        for action in [1, 2] {
            let mut b = if base.is_empty() {
                Build::default()
            } else {
                attack(base, "", false)
            };
            b.set_level(85);
            add_decay_gem(&mut b, parent, 12, None);
            add_decay_gem(&mut b, skill, 20, Some(0));
            b.set_meta_spell(0, action);
            b.include_in_full_dps(0, true);
            for custom in [
                "+3 to Level of all Skills",
                "+3 to Level of all Spell Skills",
                "+3 to Level of all Totem Skills",
            ] {
                emit(&configured(&b, "", custom));
            }
            let corrupted = b.xml().replacen(
                "<Gem enabled",
                r#"<Gem corrupted="true" corruptLevel="3" enabled"#,
                1,
            );
            emit(&Build::import(&corrupted).unwrap());
            support(&mut b, "SupportUhtredExodusPlayer");
            emit(&b);
        }
    }
    for (parent, id, extras) in [
        (
            "",
            "ApocalypsePlayer",
            ["SupportFireMasteryPlayer", "SupportSpellEchoPlayer"],
        ),
        (
            "",
            "FireballPlayer",
            ["SupportFireMasteryPlayer", "SupportRapidCastingPlayer"],
        ),
        (
            "MetaCastOnCritPlayer",
            "ArcPlayer",
            [
                "SupportTempestuousTempoPlayer",
                "SupportLightningMasteryPlayer",
            ],
        ),
        (
            "SummonMetaTotemSpellTotemPlayer",
            "SparkPlayer",
            ["SupportUrgentTotemsPlayerThree", "SupportHardyTotemsPlayer"],
        ),
        (
            "",
            "SummonSkeletalArsonistsPlayer",
            ["SupportMinionMasteryPlayer", "SupportFeedingFrenzyPlayer"],
        ),
        (
            "",
            "DespairPlayer",
            ["SupportChaosMasteryPlayer", "SupportDoedresUndoingPlayer"],
        ),
        (
            "",
            "ArmourBreakerPlayer",
            ["SupportPhysicalMasteryPlayer", "SupportRapidAttacksPlayer"],
        ),
    ] {
        for support_id in [
            "SupportUhtredExodusPlayer",
            "SupportUhtredOmenPlayer",
            "SupportUhtredAuguryPlayer",
        ] {
            let mut b = if id == "ArmourBreakerPlayer" {
                attack("Wooden Club", "", false)
            } else {
                Build::default()
            };
            b.set_level(85);
            if !parent.is_empty() {
                add_decay_gem(&mut b, parent, 20, None);
            }
            add_decay_gem(&mut b, id, 20, (!parent.is_empty()).then_some(0));
            if !parent.is_empty() {
                b.set_meta_spell(0, 2);
            }
            support(&mut b, support_id);
            emit(&b);
            for extra in extras {
                support(&mut b, extra);
                emit(&b);
            }
            if id == "DespairPlayer" {
                b.set_support_action(0, 2);
                emit(&b);
            }
            if id == "FireballPlayer" {
                let mut last = b.skills()[0].gems[3].clone();
                last.enabled = false;
                b.update_gem(0, 3, &last);
                emit(&b);
            }
        }
    }
}
fn fragment_spell_cases() {
    for id in ["ArohonguiBloodMoonPlayer", "ShardOfWinterPlayer"] {
        for level in [1, 20] {
            let mut b = Build::default();
            b.set_level(85);
            add_decay_gem(&mut b, id, level, None);
            b.include_in_full_dps(0, true);
            for part in [1, 2] {
                b.set_skill_part(0, part);
                assert_eq!(b.skills()[0].part, Some(part));
                emit(&b);
                emit(&configured(
                    &b,
                    "",
                    "50% increased Cast Speed\n+2 to Level of all Cold Skills\n+65% to Critical Damage Bonus",
                ));
            }
        }
    }
}
fn totem_socket_cases() {
    for (parent, weapon) in [
        ("SummonMetaTotemSpellTotemPlayer", ""),
        ("AncestralWarriorTotemPlayer", "Wooden Club"),
        ("MetaMortarCannonPlayer", "Makeshift Crossbow"),
    ] {
        for gem in &game().gems {
            let id = gem.skill.as_str();
            if !game().meta_accepts(parent, id) {
                continue;
            }
            if parent == "AncestralWarriorTotemPlayer"
                && game().attack_weapons(id).is_some_and(|weapons| {
                    !weapons.is_empty() && !weapons.iter().any(|kind| kind == "One Hand Mace")
                })
            {
                continue;
            }
            let mut b = if weapon.is_empty() {
                Build::default()
            } else {
                attack(weapon, "", false)
            };
            b.set_level(85);
            add_decay_gem(&mut b, parent, 20, None);
            add_decay_gem(&mut b, id, 20, Some(0));
            b.include_in_full_dps(0, true);
            b.set_meta_spell(0, 2);
            assert!(b.calculate().totem.is_some(), "{parent}/{id}");
            emit(&b);
            if b.meta_choices(0).len() == 3 {
                b.set_meta_spell(0, 3);
                assert_eq!(b.skills()[0].part, Some(2));
                assert!(b.calculate().totem.is_none());
                emit(&b);
                b.set_skill_part(0, 1);
                assert_eq!(b.skills()[0].meta_action, Some(2));
            }
        }
    }
}
fn mirage_cases() {
    let parent = "MetaMirageDeadeyePlayer";
    for (level, q) in [(1, 0), (20, 0), (20, 20)] {
        for (weapon, skill) in [
            ("Heavy Bow", "LightningArrowPlayer"),
            ("Heavy Bow", "IceShotPlayer"),
            ("Makeshift Crossbow", "ExplosiveGrenadePlayer"),
        ] {
            let mut b = attack(weapon, "", true);
            b.set_level(85);
            add_decay_gem(&mut b, parent, level, None);
            let mut gem = b.skills()[0].gems[0].clone();
            gem.quality = q;
            b.update_gem(0, 0, &gem);
            b.include_in_full_dps(0, true);
            for action in [1, 2] {
                b.set_meta_spell(0, action);
                assert!(b.calculate().utility.is_some(), "{action}");
                emit(&b);
            }
            assert!(game().meta_accepts(parent, skill), "{skill}");
            add_decay_gem(&mut b, skill, 20, Some(0));
            for action in [1, 2, 3] {
                b.set_meta_spell(0, action);
                assert_eq!(b.skills()[0].meta_action, Some(action));
                let stats = b.calculate();
                assert_eq!(stats.attack.is_some(), action == 3, "{skill} {action}");
                let log = if action == 3 {
                    &stats.applied
                } else {
                    &stats.inactive
                };
                assert!(
                    log.iter()
                        .any(|(_, line)| line == "36% increased Attack Damage"),
                    "{skill} {action}"
                );
                emit(&b);
                emit(&configured(
                    &b,
                    "",
                    "50% increased Skill Effect Duration\n30% increased Projectile Damage",
                ));
            }
        }
    }
}
const TOTEM_PRESENCE: &str = "+1 to maximum number of Summoned Totems\n+200 to Evasion Rating\n+300 Armour per Summoned Totem\n10% increased Armour and Evasion Rating per Summoned Totem in your Presence\n10% increased Attack Damage per Summoned Totem in your Presence\nAttacks used by Totems have 5% increased Attack Speed per Summoned Totem\nSpells Cast by Totems have 5% increased Cast Speed per Summoned Totem";
fn meta_totem_cases() {
    for (parent, skill) in [
        ("SummonMetaTotemSpellTotemPlayer", "GrimPillarsPlayer"),
        ("SummonMetaTotemSpellTotemPlayer", "SparkPlayer"),
        ("SummonMetaTotemSpellTotemPlayer", "FireballPlayer"),
        ("AncestralWarriorTotemPlayer", "EarthquakePlayer"),
        ("MetaMortarCannonPlayer", "ExplosiveGrenadePlayer"),
    ] {
        for level in [8, 14, 20] {
            let mut b = match parent {
                "AncestralWarriorTotemPlayer" => attack("Wooden Club", "", false),
                "MetaMortarCannonPlayer" => attack("Makeshift Crossbow", "", false),
                _ => Build::default(),
            };
            b.set_level(85);
            add_decay_gem(&mut b, parent, level, None);
            if level == 20 {
                let mut gem = b.skills()[0].gems[0].clone();
                gem.quality = 20;
                b.update_gem(0, 0, &gem);
            }
            add_decay_gem(&mut b, skill, 20, Some(0));
            b.include_in_full_dps(0, true);
            for action in [1, 2] {
                b.set_meta_spell(0, 3 - action);
                assert_eq!(b.skills()[0].meta_action, Some(3 - action));
                b.set_meta_spell(0, action);
                assert_eq!(b.skills()[0].meta_action, Some(action));
                let s = b.calculate();
                assert_eq!(
                    s.totem.as_ref().map(|t| t.placement.is_some()),
                    Some(action == 1),
                    "{parent}/{skill}/{action}"
                );
                assert!(
                    s.full_dps
                        .is_some_and(|f| f.unavailable.is_empty() && f.total > 0.),
                    "{parent}/{skill}/{action}"
                );
                emit(&b);
                if level == 20 {
                    emit(&configured(&b, "", TOTEM_PRESENCE));
                    for link in [
                        "SupportHardyTotemsPlayer",
                        "SupportUrgentTotemsPlayerThree",
                        "SupportSpellEchoPlayer",
                    ] {
                        let mut linked = b.clone();
                        support(&mut linked, link);
                        assert!(linked.calculate().totem.is_some());
                        emit(&linked);
                    }
                    let mut counted = b.clone();
                    counted.set_group_count(0, 2);
                    emit(&configured(
                        &counted,
                        "",
                        "Totems reserve 75 spirit each\n100% increased Spirit Reservation Efficiency",
                    ));
                    if skill == "SparkPlayer" {
                        let mut trigger = b.clone();
                        add_decay_gem(&mut trigger, "MetaCastOnCritPlayer", 20, None);
                        add_decay_gem(&mut trigger, "CometPlayer", 20, Some(1));
                        trigger.select_skill(1);
                        trigger.set_meta_spell(1, 2);
                        emit(&trigger);
                    }
                }
                let mut boosted = b.clone();
                boosted.plan.toggle(45202, 1).unwrap();
                emit(&configured(
                    &boosted,
                    "",
                    "+1 to maximum number of Summoned Totems\n50% increased Cast Speed\n10% increased Attack Speed\n25% increased Totem Placement Speed\n30% increased Totem Life",
                ));
            }
        }
    }
}
fn totem_sample() -> Build {
    let mut b = attack("Wooden Club", "ShockwaveTotemPlayer", true);
    b.set_skill_part(0, 2);
    b.set_summoned_totems(Some(2));
    b
}
fn effigy_sample() -> Build {
    let mut b = Build::default();
    b.set_level(85);
    add_decay_gem(&mut b, "DarkEffigyPlayer", 20, None);
    b.set_skill_part(0, 2);
    add_decay_gem(&mut b, "ContagionPlayer", 20, None);
    b.include_in_full_dps(0, true);
    b
}
fn effigy_cases() {
    let mut b = effigy_sample();
    emit(&b);
    add_decay_gem(&mut b, "ContagionPlayer", 20, None);
    emit(&b);
    for id in [
        "EssenceDrainPlayer",
        "SoulrendPlayer",
        "ProfaneRitualPlayer",
    ] {
        add_decay_gem(&mut b, id, 20, None);
        emit(&b);
    }
    b.set_condition("EnemyPoisoned", true);
    emit(&b);
    b.set_dot_part(3, true);
    emit(&b);
    let mut g = b.skills()[2].gems[0].clone();
    g.enabled = false;
    b.update_gem(2, 0, &g);
    emit(&b);
    for id in [
        "DarkEffigyPlayer",
        "FlameEffigyPlayer",
        "IzarosPrototypePlayer",
    ] {
        for lv in [1, 20, 40] {
            let mut b = Build::default();
            b.set_level(85);
            add_decay_gem(&mut b, id, lv, None);
            for part in [1, 2] {
                b.set_skill_part(0, part);
                assert_eq!(b.skills()[0].part, Some(part));
                assert!(b.calculate().totem.is_some());
                emit(&b);
                if lv == 20 {
                    let mut full = b.clone();
                    full.include_in_full_dps(0, true);
                    emit(&full);
                    emit(&configured(
                        &b,
                        "",
                        "40% increased Cooldown Recovery Rate\n35% increased Cast Speed",
                    ));
                    if id == "DarkEffigyPlayer" && part == 1 {
                        let off = Build::import(
                            &full
                                .xml()
                                .replace("enableGlobal2=\"true\"", "enableGlobal2=\"false\""),
                        )
                        .unwrap();
                        emit(&off);
                    }
                    let mut quality = b.clone();
                    let mut g = quality.skills()[0].gems[0].clone();
                    g.quality = 20;
                    quality.update_gem(0, 0, &g);
                    emit(&quality);
                    for link in ["SupportHardyTotemsPlayer", "SupportUrgentTotemsPlayerThree"] {
                        let mut linked = b.clone();
                        support(&mut linked, link);
                        emit(&linked);
                    }
                }
            }
        }
    }
}
fn totem_resist_cases() {
    for b in [
        minion_sample("SummonSkeletalWarriorsPlayer", 18, 0),
        stage_sample("SparkPlayer", 1, 0),
        totem_sample(),
    ] {
        let build = configured(
            &b,
            "",
            "+200 to maximum Energy Shield\nRecover 3% of maximum Life on Kill\nRecover 4% of maximum Mana on Kill\nRecover 2% of Energy Shield on Kill",
        );
        let stats = build.calculate();
        if stats.minion.is_some() {
            assert!(stats.non_hit_on_kill.unwrap()[0] > 0.);
        }
        emit(&build);
    }
    let spell = stage_sample("SparkPlayer", 1, 0);
    emit(&configured(
        &spell,
        "",
        "Totems gain +60% to all Elemental Resistances",
    ));

    for mut b in [
        totem_sample(),
        attack("Makeshift Crossbow", "ArtilleryBallistaPlayer", false),
        effigy_sample(),
    ] {
        for link in [
            "SupportReinforcedTotemsPlayer",
            "SupportReinforcedTotemsPlayerTwo",
        ] {
            let mut linked = b.clone();
            support(&mut linked, link);
            for part in [1, 2] {
                linked.set_skill_part(0, part);
                assert!(linked.calculate().totem.is_some());
                emit(&linked);
                emit(&configured(
                    &linked,
                    "",
                    "Totems gain +60% to all Elemental Resistances\nTotems gain +10% to all Maximum Elemental Resistances",
                ));
            }
        }
        b.set_skill_part(0, 2);
        emit(&configured(
            &b,
            "",
            "Recover 3% of maximum Life on Kill\nRecover 4% of maximum Mana on Kill",
        ));
    }
    for mut b in [
        stage_sample("SparkPlayer", 1, 0),
        attack("Wooden Club", "BoneshatterPlayer", true),
        totem_sample(),
    ] {
        support(&mut b, "SupportLifeOnCullPlayer");
        assert!(b.calculate().recovery().is_some());
        emit(&b);
        emit(&configured(&b, "", "Recover 3% of maximum Life on Kill"));
    }
}
fn totem_support_cases() {
    for (id, base) in [
        ("ArtilleryBallistaPlayer", "Makeshift Crossbow"),
        ("SiegeBallistaPlayer", "Gemini Crossbow"),
        ("ShockwaveTotemPlayer", "Wooden Club"),
    ] {
        for link in [
            "SupportHardyTotemsPlayer",
            "SupportHardyTotemsPlayerTwo",
            "SupportHardyTotemsPlayerThree",
            "SupportEscalatingTotemsPlayer",
            "SupportUrgentTotemsPlayer",
            "SupportUrgentTotemsPlayerTwo",
            "SupportUrgentTotemsPlayerThree",
        ] {
            let mut b = attack(base, id, true);
            support(&mut b, link);
            for (part, _) in game().attack_parts(id) {
                b.set_skill_part(0, part);
                assert!(b.calculate().totem.is_some(), "{id} {link} {part}");
                emit(&b);
            }
        }
    }
}
fn bond_cases() {
    for mut b in [
        attack("Wooden Club", "ShockwaveTotemPlayer", false),
        attack("Gemini Crossbow", "SiegeBallistaPlayer", false),
        attack("Makeshift Crossbow", "ArtilleryBallistaPlayer", false),
        effigy_sample(),
    ] {
        b.set_level(85);
        b.include_in_full_dps(0, true);
        b.set_group_count(0, 2);
        for part in [1, 2] {
            b.set_skill_part(0, part);
            for extra in [
                "Ancestral Bond",
                "Ancestral Bond\n+1 to maximum number of Summoned Totems",
                "Ancestral Bond\n+1 to Ballista Totem Limit\n20% increased Reservation Efficiency",
                "Totems reserve 75 Spirit each",
                "Your Totem Limit is doubled\nYour Totem Limit is doubled",
            ] {
                let b = configured(&b, "", &format!("+300 to Spirit\n{extra}"));
                assert!(b.calculate().totem.is_some());
                emit(&b);
            }
        }
    }
}
fn totem_cases() {
    for mut b in [
        totem_sample(),
        attack("Gemini Crossbow", "SiegeBallistaPlayer", true),
        effigy_sample(),
    ] {
        for part in [1, 2] {
            b.set_skill_part(0, part);
            for count in [None, Some(3)] {
                b.set_summoned_totems(count);
                emit(&configured(&b, "", TOTEM_PRESENCE));
            }
        }
    }
    let mut other = attack("Wooden Club", "BoneshatterPlayer", false);
    other.set_summoned_totems(Some(2));
    emit(&configured(&other, "", TOTEM_PRESENCE));
    add_decay_gem(&mut other, "ShockwaveTotemPlayer", 20, None);
    other.select_skill(0);
    emit(&configured(&other, "", TOTEM_PRESENCE));
    other.set_summoned_totems(None);
    emit(&configured(&other, "", TOTEM_PRESENCE));
    emit(&other);
    other.set_summoned_totems(Some(2));
    emit(&other);

    let mut b = totem_sample();
    b.include_in_full_dps(0, true);
    b.set_group_count(0, 2);
    emit(&b);
    b.set_summoned_totems(None);
    emit(&b);
    b.set_skill_part(0, 1);
    emit(&b);
    for (id, base) in [
        ("ArtilleryBallistaPlayer", "Makeshift Crossbow"),
        ("SiegeBallistaPlayer", "Gemini Crossbow"),
        ("ShockwaveTotemPlayer", "Wooden Club"),
    ] {
        for level in [1, 20, 40] {
            let mut b = attack(base, id, level == 20);
            let mut g = b.skills()[0].gems[0].clone();
            g.level = level;
            b.update_gem(0, 0, &g);
            for (part, _) in game().attack_parts(id) {
                b.set_skill_part(0, part);
                if level == 20 {
                    let mut quality = b.clone();
                    let mut g = quality.skills()[0].gems[0].clone();
                    g.quality = 20;
                    quality.update_gem(0, 0, &g);
                    assert!(quality.calculate().totem.is_some(), "{id} {part} quality");
                    emit(&configured(
                        &b,
                        "",
                        "Attacks used by Ballistas have 10% increased Attack Speed\n50% increased Ballista Immobilisation buildup",
                    ));
                    emit(&configured(
                        &b,
                        "",
                        "10% increased Skill Speed\n17% increased Attack Speed\n23% increased Cast Speed\n30% increased Totem Placement Speed",
                    ));
                    emit(&quality);
                }
                if level == 40 {
                    let boosted = configured(
                        &b,
                        r#"<Input name="TotemsSummoned" number="3"/>"#,
                        "30% increased Totem Life\n20% increased Totem Placement speed\n20% increased Totem Duration\n30% increased Totem Damage\n+1 to maximum number of Summoned Totems\n20% increased Totem Attack Speed\n3% of damage dealt by your Totems is Leeched to you as Life\n+4 Life gained for each Enemy hit by Attacks\nAdds 150 to 500 Fire Damage to Attacks",
                    );
                    emit(&boosted);
                }
                assert!(b.calculate().totem.is_some(), "{id} {part}");
                emit(&b);
            }
        }
    }
}
fn trap_cases() {
    for mut b in [
        attack("Clay Trap", "FireTrapThrowPlayer", true),
        attack("Clay Trap", "ShrapnelTrapThrowPlayer", true),
        attack("Gemini Crossbow", "ExplosiveGrenadePlayer", true),
    ] {
        b.include_in_full_dps(0, true);
        emit(&configured(
            &b,
            "",
            "20% increased Cooldown Recovery Rate for throwing Traps",
        ));
    }
    for (base, id) in [
        ("Clay Trap", "FireTrapThrowPlayer"),
        ("Heavy Bow", "ToxicGrowthPlayer"),
        ("Heavy Bow", "DetonatingArrowPlayer"),
        ("Heavy Bow", "HeraldOfIcePlayer"),
    ] {
        let mut b = attack(base, id, true);
        for (part, _) in game().attack_parts(id) {
            b.set_skill_part(0, part);
            emit(&configured(
                &b,
                "",
                "20% increased Hazard Damage\n10% increased Hazard Area of Effect\n30% increased Hazard Duration\nDetonator skills have 40% increased Area of Effect\nDetonator skills have 80% reduced damage\n20% increased Damage with Plant Skills\nHerald Skills deal 50% increased Damage",
            ));
        }
    }
    for id in [
        "FireTrapThrowPlayer",
        "FreezingTrapThrowPlayer",
        "ConcussiveTrapThrowPlayer",
    ] {
        let mut b = attack("Clay Trap", id, true);
        b.include_in_full_dps(0, true);
        b.set_group_count(0, 2);
        for (part, _) in game().attack_parts(id) {
            b.set_skill_part(0, part);
            emit(&b);
        }
    }
    for rolled in [true, false] {
        let b = attack("Basket Trap", "", rolled);
        assert!(b.calculate().attack.is_some());
        emit(&b);
    }
    for id in [
        "FireTrapThrowPlayer",
        "FreezingTrapThrowPlayer",
        "ClusterTrapThrowPlayer",
        "NullTrapThrowPlayer",
    ] {
        let mut b = Build::default();
        add_decay_gem(&mut b, id, 20, None);
        for (part, _) in game().attack_parts(id) {
            b.set_skill_part(0, part);
            assert_eq!(b.skills()[0].part, Some(part));
            emit(&b);
        }
    }
    for base in ["Basket Trap", "Clay Trap"] {
        for gem in game()
            .hit_gems(true)
            .filter(|g| g.skill.ends_with("TrapThrowPlayer"))
        {
            let mut b = attack(base, &gem.skill, base == "Clay Trap");
            let mut g = b.skills()[0].gems[0].clone();
            g.level = if base == "Clay Trap" { 20 } else { 1 };
            b.update_gem(0, 0, &g);
            for part in 1..=game().attack_parts(&gem.skill).count().max(1) {
                b.set_skill_part(0, part);
                assert!(b.calculate().attack.is_some(), "{} {part}", gem.skill);
                emit(&b);
                if base == "Clay Trap" && gem.skill != "ClusterTrapThrowPlayer" {
                    let mut quality = b.clone();
                    g.quality = 20;
                    quality.update_gem(0, 0, &g);
                    assert!(
                        quality.calculate().attack.is_some(),
                        "{} {part} quality",
                        gem.skill
                    );
                    emit(&quality);
                }
            }
        }
    }
}
fn form_cases() {
    for rolled in [false, true] {
        let b = attack("Roaring Talisman", "", rolled);
        assert!(b.calculate().attack.is_some());
        emit(&b);
    }
    for gem in game().hit_gems(true) {
        let id = &gem.skill;
        if id == "ShockwaveTotemPlayer" {
            continue;
        }
        if !game()
            .attack_weapons(id)
            .unwrap()
            .iter()
            .any(|k| k == "Talisman")
        {
            continue;
        }
        for (level, quality) in [(1, 0), (20, 0), (40, 0), (20, 20)] {
            let mut b = attack(
                if level == 1 {
                    "Changeling Talisman"
                } else {
                    "Roaring Talisman"
                },
                id,
                level != 1,
            );
            let mut g = b.skills()[0].gems[0].clone();
            g.level = level;
            g.quality = quality;
            b.update_gem(0, 0, &g);
            let n = game().skill_parts(id).count().max(1);
            for part in 1..=n {
                if id == "RainOfBladesPlayer" && part == 1 {
                    continue;
                }
                if n > 1 {
                    b.set_skill_part(0, part);
                }
                expect_weapon_action(&b, id, part);
                emit(&b);
            }
        }
    }
}
fn release_cases() {
    for (quality, expected) in [(19, 4), (20, 5), (40, 6)] {
        let id = "DetonatingArrowPlayer";
        let mut b = attack("Heavy Bow", id, true);
        let mut gem = b.skills()[0].gems[0].clone();
        gem.level = 20;
        gem.quality = quality;
        gem.stages = Some(7);
        b.update_gem(0, 0, &gem);
        let mut saved = Build::import(&b.xml()).unwrap();
        assert_eq!(saved.skills()[0].gems[0].stages, Some(expected));
        for (part, _) in game().attack_parts(id) {
            saved.set_skill_part(0, part);
            assert!(saved.calculate().attack.is_some());
            emit(&saved);
        }
    }
    for (id, weapon) in [
        ("DetonatingArrowPlayer", "Heavy Bow"),
        ("SnipePlayer", "Heavy Bow"),
        ("PerfectSquallPlayer", "Heavy Bow"),
        ("PerfectDrawPlayer", "Shortsword"),
        ("GatheringStormPlayer", "Razor Quarterstaff"),
        ("SuperchargedSlamPlayer", "Forge Maul"),
        ("PerfectStrikePlayer", "Forge Maul"),
    ] {
        for (level, stages) in [(1, 1), (20, 2), (40, 4)] {
            let mut b = attack(weapon, id, level > 1);
            let mut g = b.skills()[0].gems[0].clone();
            g.level = level;
            g.stages = game().stage_limit(id).map(|n| n.min(stages));
            b.update_gem(0, 0, &g);
            for (part, _) in game().attack_parts(id) {
                b.set_skill_part(0, part);
                assert!(b.calculate().attack.is_some(), "{id} {level} {part}");
                emit(&b);
            }
        }
    }
}
fn multi_grant_cases() {
    for (base, id, link) in [
        (
            "Gemini Crossbow",
            "GalvanicRoundsAmmoPlayer",
            "SupportManaFlarePlayer",
        ),
        (
            "Makeshift Crossbow",
            "ExplosiveShotAmmoPlayer",
            "SupportBoneShrapnelPlayer",
        ),
        (
            "Gemini Crossbow",
            "ExplosiveShotAmmoPlayer",
            "SupportArmourExplosionPlayer",
        ),
        (
            "Glass Shank",
            "DuplicityPlayer",
            "SupportExplosiveRetreatPlayer",
        ),
        (
            "Glass Shank",
            "DuplicityPlayer",
            "SupportVolatileShadesPlayer",
        ),
    ] {
        let mut b = attack(base, id, true);
        b.include_in_full_dps(0, true);
        support(&mut b, link);
        b.set_condition("EnemyPinned", true);
        b.set_corpse_life(Some(10000));
        let n = b.support_actions(0).expect(id).1.len();
        assert!(n >= 3, "{id}");
        for i in 1..=n {
            b.set_support_action(0, i);
            assert_eq!(b.support_actions(0).unwrap().0, i);
            let stats = b.calculate();
            assert!(
                stats.attack.is_some()
                    || stats.spell.is_some()
                    || stats.loading.is_some()
                    || stats.utility.is_some(),
                "{id} {i}: {:?}",
                stats.omitted
            );
            emit(&b);
        }
        if id.ends_with("AmmoPlayer") {
            b.set_loading(0, true);
            assert!(b.calculate().loading.is_some());
            b.remove_gem(0, 1);
            assert!(b.calculate().loading.is_some());
            emit(&b);
        }
    }
}
fn extra_crossbow_cases() {
    let mut skills = attack("Gemini Crossbow", "GalvanicRoundsAmmoPlayer", true);
    let types = "25% increased Damage with Crossbows for each type of Ammunition fired in the past 10 seconds\nGain 4% of Damage as Extra Fire Damage for every different Grenade fired in the past 8 seconds";
    emit(&configured(&skills, "", types));
    skills.set_skill_counter("multiplierDifferentAmmoFired", 8);
    skills.set_skill_counter("multiplierDifferentGrenadeFired", 8);
    emit(&configured(&skills, "", types));
    for id in [
        "ExplosiveShotAmmoPlayer",
        "ExplosiveShotAmmoPlayer",
        "ExplosiveGrenadePlayer",
        "FlashGrenadePlayer",
    ] {
        add_decay_gem(&mut skills, id, 20, None);
        skills.select_skill(0);
        emit(&configured(&skills, "", types));
    }
    for group in [1, 2, 3] {
        let mut gem = skills.skills()[group].gems[0].clone();
        gem.enabled = false;
        skills.update_gem(group, 0, &gem);
        emit(&configured(&skills, "", types));
    }
    skills.set_group_weapon_sets(4, [false, true, false]);
    emit(&configured(&skills, "", types));

    for id in [
        "GravenStakesAmmoPlayer",
        "CrossbowRequiemAmmoPlayer",
        "MeleeGrenadeLauncherPlayer",
        "KineticOverloadPlayer",
    ] {
        for level in [1, 20, 40] {
            let mut b = attack(
                if level == 1 {
                    "Makeshift Crossbow"
                } else {
                    "Gemini Crossbow"
                },
                id,
                level != 1,
            );
            let mut g = b.skills()[0].gems[0].clone();
            g.level = level;
            b.update_gem(0, 0, &g);
            let hit = b
                .calculate()
                .attack
                .unwrap_or_else(|| panic!("{id} {level}"));
            assert_eq!(hit.crossbow.is_some(), id.ends_with("AmmoPlayer"));
            if id == "CrossbowRequiemAmmoPlayer" {
                assert_eq!(hit.crossbow.as_ref().unwrap().bolts, 0.);
                assert_eq!(hit.dps, 0.);
            }
            emit(&b);
            if hit.crossbow.is_some() {
                b.set_loading(0, true);
                assert_eq!(b.calculate().loading.unwrap().dps, 0.);
                emit(&b);
            }
        }
    }
}
fn crossbow_cases() {
    extra_crossbow_cases();
    let compare = |b: &Build| {
        assert!(b.calculate().attack.unwrap().crossbow.is_some());
        emit(b);
    };
    compare(&attack("Makeshift Crossbow", "", false));
    compare(&attack("Blackfire Crossbow", "", true));
    let mut sample = crossbow_sample();
    compare(&sample);
    sample.set_loading(0, true);
    emit(&sample);
    for id in [
        "MeleeCrossbowPlayer",
        "ExplosiveShotAmmoPlayer",
        "ArmourPiercingBoltsAmmoPlayer",
        "FragmentationRoundsAmmoPlayer",
        "GalvanicRoundsAmmoPlayer",
        "GlacialBoltAmmoPlayer",
        "HailstormRoundsAmmoPlayer",
        "HighVelocityRoundsAmmoPlayer",
        "IceShardsAmmoPlayer",
        "IncendiaryShotAmmoPlayer",
        "PermafrostBoltsAmmoPlayer",
        "PlasmaBlastAmmoPlayer",
        "RapidShotAmmoPlayer",
        "ShockburstShardsAmmoPlayer",
        "SiegeCascadeAmmoPlayer",
        "StormblastBoltsAmmoPlayer",
    ] {
        let mut low = attack("Makeshift Crossbow", id, false);
        let mut gem = low.skills()[0].gems[0].clone();
        gem.level = 1;
        low.update_gem(0, 0, &gem);
        compare(&low);
        let mut b = attack("Gemini Crossbow", id, true);
        compare(&b);
        b.set_loading(0, true);
        assert!(b.calculate().loading.is_some());
        emit(&b);
    }
    for (id, breakpoint) in [
        ("GalvanicRoundsAmmoPlayer", 5),
        ("GlacialBoltAmmoPlayer", 10),
        ("HailstormRoundsAmmoPlayer", 4),
    ] {
        let mut b = attack("Varnished Crossbow", id, false);
        let mut gem = b.skills()[0].gems[0].clone();
        for quality in [breakpoint - 1, breakpoint, 20] {
            gem.quality = quality;
            b.update_gem(0, 0, &gem);
            compare(&b);
        }
    }
    for id in [
        "SupportDoubleBarrelPlayer",
        "SupportDoubleBarrelPlayerTwo",
        "SupportDoubleBarrelPlayerThree",
        "SupportAmmoConservationPlayer",
        "SupportAmmoConservationPlayerTwo",
        "SupportAmmoConservationPlayerThree",
        "SupportNimbleReloadPlayer",
        "SupportStreamlinedRoundsPlayer",
        "SupportRapidAttacksPlayerTwo",
    ] {
        let mut b = attack("Sturdy Crossbow", "ExplosiveShotAmmoPlayer", true);
        support(&mut b, id);
        compare(&b);
    }
    for custom in [
        "Loads 2 additional bolts\n13% increased Crossbow Reload speed\n22% increased Attack Speed",
        "30% chance when you Reload a Crossbow to be immediate\nBolts fired by Crossbow Attacks have 15% chance to not expend Ammunition",
        "115% chance when you Reload a Crossbow to be immediate",
        "Bolts fired by Crossbow Attacks have 100% chance to not expend Ammunition",
        "300% increased Attack Speed",
    ] {
        let b = attack("Makeshift Crossbow", "IceShardsAmmoPlayer", false);
        compare(&configured(&b, "", custom));
    }
    let b = attack("Tense Crossbow", "ExplosiveShotAmmoPlayer", false);
    let xml = b.xml().replace(
        "Implicits: 0",
        "Implicits: 0\nLoads an additional bolt\n13% increased Attack Speed\n20% increased Reload speed",
    );
    compare(&Build::import(&xml).unwrap());
}

fn attack_cases() {
    let compare = |b: &Build| {
        assert!(
            b.calculate().attack.is_some(),
            "missing attack {:?}",
            b.skills()
        );
        emit(b);
    };
    compare(&attack_sample());
    compare(&Build::default());
    for id in [
        "ArmourBreakerPlayer",
        "EarthquakePlayer",
        "BoneshatterPlayer",
    ] {
        let mut b = attack("Wooden Club", id, true);
        let off=b.add_item("Rarity: RARE\nSecond\nSmithing Hammer\nQuality: 20\nImplicits: 0\n+333 to Accuracy Rating").unwrap();
        b.equip(&off, Some("Weapon 2"));
        compare(&b);
    }
    for (weapon, ids) in [
        (
            "Heavy Bow",
            &[
                "MeleeBowPlayer",
                "LightningArrowPlayer",
                "IceShotPlayer",
                "LightningRodPlayer",
                "StormcallerArrowPlayer",
                "GasArrowPlayer",
                "PoisonBurstArrowPlayer",
            ][..],
        ),
        (
            "Wooden Club",
            &[
                "Melee1HMacePlayer",
                "MeleeMaceMacePlayer",
                "ArmourBreakerPlayer",
            ],
        ),
        (
            "Forge Maul",
            &["Melee2HMacePlayer", "BoneshatterPlayer", "EarthquakePlayer"],
        ),
        (
            "Razor Quarterstaff",
            &[
                "MeleeQuarterstaffPlayer",
                "IceStrikePlayer",
                "FallingThunderPlayer",
                "StormWavePlayer",
            ],
        ),
        (
            "Hardwood Spear",
            &[
                "MeleeSpearPlayer",
                "MeleeSpearOffHandPlayer",
                "SpearThrowPlayer",
            ],
        ),
    ] {
        for id in ids {
            compare(&attack(weapon, id, false));
            compare(&attack(weapon, id, true));
        }
    }
    for enemy in ["None", "Boss", "Pinnacle", "Uber"] {
        let mut b = attack("Crude Bow", "LightningArrowPlayer", false);
        b.set_level(50);
        b.set_enemy(enemy);
        let mut gem = b.skills()[0].gems[0].clone();
        gem.level = 10;
        b.update_gem(0, 0, &gem);
        compare(&b);
    }
    let mut b = attack("Heavy Bow", "IceShotPlayer", false);
    for id in [
        "SupportRapidAttacksPlayer",
        "SupportIncreasedCriticalDamagePlayer",
        "SupportElementalFocusPlayer",
    ] {
        b.add_gem(game().gems.iter().find(|g| g.skill == id).unwrap(), Some(0))
            .unwrap();
    }
    compare(&configured(
        &b,
        r#"<Input name="enemyEvasion" number="502"/><Input name="enemyArmour" number="985"/><Input name="enemyDistance" number="55"/><Input name="enemyBlockChance" number="17"/>"#,
        "+213 to Accuracy Rating\n25% increased Accuracy Rating\nDamage Penetrates 14% Cold Resistance\nAdds 4 to 17 Chaos Damage to Attacks",
    ));
    let mut distant = attack_sample();
    distant.set_enemy_distance(90);
    compare(&distant);
    compare(&attack("Heavy Bow", "", true));
    emit(&attack("Razor Quarterstaff", "SparkPlayer", true));
}

fn emit(b: &Build) {
    emit_xml(b, &b.xml());
}
fn emit_xml(b: &Build, xml: &str) {
    if std::env::var_os("POB_PARITY_LIMITATIONS").is_some() {
        // Count a given diagnostic once per fixture, even if several
        // passives or items have the same unhandled line.
        let mut labels = b
            .calculate()
            .omitted
            .into_iter()
            .map(|(_, line)| line.replace(['\t', '\n', '\r'], " "))
            .collect::<Vec<_>>();
        labels.sort_unstable();
        labels.dedup();
        println!("BUILD\t{}", labels.join("\t"));
        return;
    }
    println!(
        "{}\t{}\t{}",
        b.plan.class().name,
        stats(b),
        xml.replace('\n', "\x1e")
    );
}
fn verify() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut checked = 0;
    for row in std::io::stdin().lines() {
        let line = row.unwrap();
        let Some(line) = line.strip_prefix("SAVED\t") else {
            continue;
        };
        let (expected, data) = line.split_once('\t').unwrap();
        let xml = String::from_utf8(STANDARD.decode(data).unwrap()).unwrap();
        let b = Build::import(&xml).unwrap();
        assert_eq!(expected, stats(&b), "PoB XML import");
        let restored = Build::import(&b.code()).unwrap();
        assert_eq!(restored.plan, b.plan);
        assert_eq!(restored.skills(), b.skills());
        for index in 0..b.skills().len() {
            assert_eq!(restored.minion_action(index), b.minion_action(index));
            assert_eq!(restored.monster_action(index), b.monster_action(index));
            assert_eq!(restored.selected_monster(index), b.selected_monster(index));
        }
        assert_eq!(restored.items(), b.items());
        assert_eq!(restored.notes, b.notes);
        assert_eq!(expected, stats(&restored));
        checked += 1;
    }
    assert_eq!(
        checked,
        std::env::args().nth(2).unwrap().parse::<usize>().unwrap()
    );
    println!("{checked} PoB exports imported and round-tripped in Rust");
}
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--build") => {
            let mut paths = std::env::args_os().skip(2).peekable();
            assert!(
                paths.peek().is_some(),
                "--build requires at least one build XML or code file"
            );
            for path in paths {
                let input = std::fs::read_to_string(&path)
                    .unwrap_or_else(|error| panic!("{path:?} {error}"));
                let b =
                    Build::import(input.trim()).unwrap_or_else(|error| panic!("{path:?} {error}"));
                emit(&b);
            }
            return;
        }
        Some("--blade-sample") => {
            return println!(
                "{}",
                attack("Shortsword", "MeleeSwordSwordPlayer", true).xml()
            );
        }
        Some("--totem-sample") => return println!("{}", totem_sample().xml()),
        Some("--accuracy") => return accuracy_cases(),
        Some("--distance") => return distance_cases(),
        Some("--effigy-sample") => return println!("{}", effigy_sample().xml()),
        Some("--effigies") => return effigy_cases(),
        Some("--totem-supports") => return totem_support_cases(),
        Some("--bond") => return bond_cases(),
        Some("--totems") => return totem_cases(),
        Some("--traps") => return trap_cases(),
        Some("--forms") => return form_cases(),
        Some("--release-attacks") => return release_cases(),
        Some("--extra-crossbows") => return extra_crossbow_cases(),
        Some("--wasting") => return wasting_cases(),
        Some("--blind") => return blind_cases(),
        Some("--debuffs") => return debuff_cases(),
        Some("--self-defences") => return self_defence_cases(),
        Some("--avoidance") => return avoidance_cases(),
        Some("--block-recovery") => return block_recovery_cases(),
        Some("--recoup") => return recoup_cases(),
        Some("--guard-sample") => return println!("{}", guard_sample().xml()),
        Some("--guard") => return guard_cases(),
        Some("--delayed") => return delayed_cases(),
        Some("--mitigation") => return mitigation_cases(),
        Some("--linked") => return linked_cases(),
        Some("--mark-sample") => {
            let mut b = Build::default();
            b.set_level(85);
            add_decay_gem(&mut b, "SnipersMarkPlayer", 20, None);
            add_decay_gem(&mut b, "SparkPlayer", 20, None);
            return println!("{}", b.xml());
        }
        Some("--infernal-sample") => return println!("{}", infernal_sample().xml()),
        Some("--demon") => return demon_cases(),
        Some("--tornado") => return tornado_cases(),
        Some("--grant-parts") => return grant_part_cases(),
        Some("--paired-grants") => return paired_grant_cases(),
        Some("--gale") => return gale_cases(),
        Some("--multi-grants") => return multi_grant_cases(),
        Some("--extra-weapons") => return extra_weapon_cases(),
        Some("--granted-weapons") => return granted_weapon_cases(),
        Some("--weapon-triggers") => return weapon_trigger_cases(),
        Some("--meta-grants") => return meta_grant_cases(),
        Some("--inherited-levels") => return inherited_level_cases(),
        Some("--on-use") => return on_use_cases(),
        Some("--living-bolt") => return lightning_bolt_cases(),
        Some("--triggered-utility") => return triggered_utility_cases(),
        Some("--persistent-damage") => return persistent_damage_cases(),
        Some("--heralds") => return herald_cases(),
        Some("--secondary-hits") => return secondary_hit_cases(),
        Some("--granted-hits") => return granted_hit_cases(),
        Some("--flares") => return flare_cases(),
        Some("--explosions") => return explosion_cases(),
        Some("--critical-weakness") => return critical_weakness_cases(),
        Some("--persistent-cooldowns") => return persistent_cooldown_cases(),
        Some("--persistent-timing") => return persistent_timing_cases(),
        Some("--runic-tempering") => return runic_tempering_cases(),
        Some("--granted-timing") => return granted_timing_cases(),
        Some("--utility-timing") => return utility_timing_cases(),
        Some("--parry") => return parry_cases(),
        Some("--stones") => return stone_cases(),
        Some("--multi-damage") => return multi_damage_cases(),
        Some("--thorns") => return thorns_cases(),
        Some("--morrigan") => return morrigan_cases(),
        Some("--blood-nova") => return blood_nova_cases(),
        Some("--inscription") => return inscription_cases(),
        Some("--secondary-weapons") => return secondary_weapon_cases(),
        Some("--crescendo") => return crescendo_cases(),
        Some("--empowered") => return empowered_cases(),
        Some("--ancestral") => return ancestral_cases(),
        Some("--infernal") => return infernal_cases(),
        Some("--revival") => return revival_cases(),
        Some("--squire") => return squire_cases(),
        Some("--manifest") => return manifest_cases(),
        Some("--minion-rage") => return minion_rage_cases(),
        Some("--combat-buffs") => return combat_buff_cases(),
        Some("--wall") => return wall_cases(),
        Some("--weapon-buffs") => return weapon_buffs(),
        Some("--power-buffs") => return power_buffs(),
        Some("--barrage") => return barrage_cases(),
        Some("--linked-buffs") => return linked_buff_cases(),
        Some("--flicker-sample") => {
            println!("{}", flicker_sample().xml());
            return;
        }
        Some("--flicker") => return flicker_cases(),
        Some("--consumed") => return consumed_charge_cases(),
        Some("--weapon-links") => return weapon_link_cases(),
        Some("--armour-break") => return armour_break_cases(),
        Some("--block-links") => return block_link_cases(),
        Some("--broken") => return broken_cases(),
        Some("--targets") => return target_cases(),
        Some("--concoctions") => return concoction_cases(),
        Some("--timing") => return timing_cases(),
        Some("--hit-links") => return hit_link_cases(),
        Some("--blackflame") => return blackflame_cases(),
        Some("--bleeding") => return bleeding_cases(),
        Some("--eternal-rage") => return eternal_rage_cases(),
        Some("--rage") => return rage_cases(),
        Some("--extra-links") => return extra_link_cases(),
        Some("--tree-paths") => return passive_path_cases(),
        Some("--ascendancy-attacks") => return ascendancy_attack_cases(),
        Some("--ascendancy-minions") => return ascendancy_minion_cases(),
        Some("--ascendancy-notables") => return ascendancy_notable_cases(),
        Some("--tree-grants") => return tree_grant_cases(),
        Some("--warcries") => return warcry_cases(),
        Some("--utility") => return utility_cases(),
        Some("--marks") => return mark_cases(),
        Some("--curse-limits") => return curse_limit_cases(),
        Some("--curses") => return curse_cases(),
        Some("--degen") => return degen_cases(),
        Some("--incoming") => return incoming_cases(),
        Some("--totem-resists") => return totem_resist_cases(),
        Some("--ruthless") => return ruthless_cases(),
        Some("--buildup") => return buildup_cases(),
        Some("--rain") => return rain_cases(),
        Some("--rain-sample") => {
            return println!(
                "{}",
                rain_sample("Heavy Bow", "LightningArrowPlayer", true).xml()
            );
        }
        Some("--non-weapon") => return non_weapon_cases(),
        Some("--storms") => return storm_cases(),
        Some("--storm-sample") => {
            return println!(
                "{}",
                configured(
                    &storm_sample("SparkPlayer", 3),
                    "",
                    "Trigger Elemental Storm on Critical Hit with Spells"
                )
                .xml()
            );
        }
        Some("--equipped-triggers") => return equipped_trigger_cases(),
        Some("--trigger-chains") => return trigger_chain_cases(),
        Some("--item-triggers") => return item_trigger_cases(),
        Some("--trigger-sources") => return trigger_source_cases(),
        Some("--triggered") => return triggered_cases(),
        Some("--extra-spells") => return extra_spell_cases(),
        Some("--granted-attacks") => return granted_attack_cases(),
        Some("--blades") => return blade_cases(),
        Some("--es-costs") => return es_costs(),
        Some("--effect-links") => return effect_links(),
        Some("--crystals") => return crystal_cases(),
        Some("--lineage") => return lineage_cases(),
        Some("--ward-costs") => return ward_cases(),
        Some("--full-dps") => return full_cases(),
        Some("--full-sample") => return println!("{}", full_sample().xml()),
        Some("--spell-parts") => return spell_part_cases(),
        Some("--attack-parts") => return attack_part_cases(),
        Some("--part-sample") => {
            let mut b = attack("Gemini Crossbow", "ExplosiveShotAmmoPlayer", true);
            b.set_skill_part(0, 2);
            return println!("{}", b.xml());
        }
        Some("--allies") => return ally_cases(),
        Some("--monster-curses") => return monster_curse_cases(),
        Some("--monster-spells") => return monster_spell_cases(),
        Some("--instability") => return instability_cases(),
        Some("--minion-links") => return minion_link_cases(),
        Some("--commands") => return command_cases(),
        Some("--sceptre-sample") => {
            print!(
                "{}",
                sceptre_sample("Stoic Sceptre", "Discipline", 85).xml()
            );
            return;
        }
        Some("--capacity") => return capacity_cases(),
        Some("--invocation-sample") => {
            println!("{}", invocation_sample().xml());
            return;
        }
        Some("--action-speed") => return action_speed_cases(),
        Some("--ailment-energy") => return ailment_energy_cases(),
        Some("--hit-energy") => return hit_energy_cases(),
        Some("--area") => return area_cases(),
        Some("--movement") => return movement_cases(),
        Some("--heavy-armour") => return heavy_armour_cases(),
        Some("--requirements") => return requirement_cases(),
        Some("--sparse") => return sparse_reservation_cases(),
        Some("--shared-remnants") => return shared_remnant_cases(),
        Some("--remnant-hits") => return remnant_hit_cases(),
        Some("--remnants") => return remnant_cases(),
        Some("--barrier") => return barrier_cases(),
        Some("--integrated") => return integrated_efficiency_cases(),
        Some("--curse-energy") => return curse_energy_cases(),
        Some("--energy") => return energy_cases(),
        Some("--energy-sample") => {
            print!(
                "{}",
                energy_sample("MetaCastOnDodgePlayer", &["CometPlayer", "SparkPlayer"], 3).xml()
            );
            return;
        }
        Some("--sceptres") => return sceptre_cases(),
        Some("--banners") => return banner_cases(),
        Some("--auras") => return aura_cases(),
        Some("--ailment-sources") => return ailment_source_cases(),
        Some("--recent") => return recent_cases(),
        Some("--durations") => return duration_cases(),
        Some("--lucky") => return lucky_cases(),
        Some("--critical-rolls") => return critical_roll_cases(),
        Some("--life-damage") => return life_damage_cases(),
        Some("--curse-delay") => return curse_delay_cases(),
        Some("--support-types") => return support_type_cases(),
        Some("--link-costs") => return link_cost_cases(),
        Some("--fuses") => return fuse_cases(),
        Some("--flask-charges") => return flask_charge_cases(),
        Some("--consumables") => return consumable_cases(),
        Some("--catalogue") => return catalogue_cases(),
        Some("--variant-weapons") => return variant_weapon_cases(),
        Some("--weapon-effects") => return weapon_effect_cases(),
        Some("--weapon-hits") => return weapon_hit_cases(),
        Some("--legacy-items") => return legacy_item_cases(),
        Some("--projectile-items") => return projectile_item_cases(),
        Some("--block-items") => return block_item_cases(),
        Some("--mitigation-items") => return mitigation_item_cases(),
        Some("--presence-items") => return presence_item_cases(),
        Some("--granted-reservation") => return granted_reservation_cases(),
        Some("--resource-spells") => return resource_spell_cases(),
        Some("--ailment-items") => return ailment_item_cases(),
        Some("--critical-items") => return critical_item_cases(),
        Some("--unique-defences") => return unique_defence_cases(),
        Some("--matching-bases") => return matching_bases(),
        Some("--resource-items") => return resource_item_cases(),
        Some("--item-scaling") => return item_scaling_cases(),
        Some("--item-bases") => return item_base_cases(),
        Some("--item-rolls") => return item_roll_cases(),
        Some("--jewels") => return jewel_cases(),
        Some("--conditional-levels") => return conditional_level_cases(),
        Some("--fragments") => return fragment_spell_cases(),
        Some("--totem-sockets") => return totem_socket_cases(),
        Some("--mirage") => return mirage_cases(),
        Some("--meta-totems") => return meta_totem_cases(),
        Some("--debuff-sets") => return debuff_set_cases(),
        Some("--passive-sets") => return passive_set_cases(),
        Some("--stale-parts") => return stale_part_cases(),
        Some("--linked-effects") => return linked_effect_cases(),
        Some("--offerings") => return offering_cases(),
        Some("--granted-spells") => return granted_spell_cases(),
        Some("--linked-weapons") => return linked_weapon_cases(),
        Some("--temper") => return temper_cases(),
        Some("--ascendancy-weapons") => return ascendancy_weapon_cases(),
        Some("--companion-mods") => return companion_modifier_cases(),
        Some("--form-mods") => return form_modifier_cases(),
        Some("--weapon-flags") => return weapon_flag_cases(),
        Some("--grenade-weapons") => return grenade_weapon_cases(),
        Some("--attack-links") => return attack_link_cases(),
        Some("--seals") => return seal_cases(),
        Some("--projectiles") => return projectile_cases(),
        Some("--projectile-speed") => return projectile_speed_cases(),
        Some("--combo") => return combo_cases(),
        Some("--conditional-links") => return condition_link_cases(),
        Some("--pact") => return pact_cases(),
        Some("--subjugation") => return subjugation_cases(),
        Some("--exposure") => return exposure_cases(),
        Some("--oil") => return oil_cases(),
        Some("--monster-action-sample") => {
            return println!("{}", guard_monster("SummonSpectrePlayer").xml());
        }
        Some("--sniper-sample") => return println!("{}", sniper_sample().xml()),
        Some("--summon-actions") => return summon_action_cases(),
        Some("--monster-actions") => return monster_action_cases(),
        Some("--monsters") => return monster_cases(),
        Some("--spectre-sample") => return println!("{}", loyalty_sample().xml()),
        Some("--spectres") => return spectre_cases(),
        Some("--kinship") => return kinship_cases(),
        Some("--special-summons") => return special_summon_cases(),
        Some("--granted-minions") => return granted_minion_cases(),
        Some("--companions") => return companion_cases(),
        Some("--minions") => return minion_cases(),
        Some("--minion-sample") => {
            return println!(
                "{}",
                minion_sample("SummonSkeletalFrostMagesPlayer", 20, 20).xml()
            );
        }
        Some("--stages") => return stage_cases(),
        Some("--stage-sample") => {
            return println!("{}", stage_sample("BonestormPlayer", 7, 20).xml());
        }
        Some("--spell-hits") => return spell_hit_cases(),
        Some("--conditions") => return condition_cases(),
        Some("--bypass") => return bypass_cases(),
        Some("--keystones") => return keystone_cases(),
        Some("--regen") => return regeneration_cases(),
        Some("--leech") => return leech_cases(),
        Some("--leech-sample") => return println!("{}", leech_sample().xml()),
        Some("--verify") => return verify(),
        Some("--spell-sample") => return println!("{}", spell_sample().xml()),
        Some("--sample") => return println!("{}", common::large_tree().xml()),
        Some("--attack-sample") => return println!("{}", attack_sample().xml()),
        Some("--crossbow-sample") => return println!("{}", crossbow_sample().xml()),
        Some("--reservation-sample") => return println!("{}", reservation_sample().xml()),
        Some("--reservations") => return reservation_cases(),
        Some("--cull") => return cull_cases(),
        Some("--weapons") => return weapon_cases(),
        Some("--damage") => return damage_cases(),
        Some("--crossbows") => return crossbow_cases(),
        Some("--shield-sample") => return println!("{}", shield_sample().xml()),
        Some("--decay-sample") => return println!("{}", decay_sample().xml()),
        Some("--decay") => return decay_cases(),
        Some("--dots") => return dot_cases(),
        Some("--supports") => return support_cases(),
        Some("--costs") => return cost_cases(),
        Some("--levels") => return level_cases(),
        Some("--display-quality") => return quality_hit_cases(false),
        Some("--advanced-quality") => return advanced_quality_cases(),
        Some("--quality") => return quality_cases(),
        Some("--ailments") => return ailment_cases(),
        Some("--scaling") => return scaling_cases(),
        Some("--defence") => {
            return {
                defence_cases();
                gear_cases();
            };
        }
        None | Some("--attacks") => {}
        Some(flag) => panic!("unknown parity option {flag}"),
    }
    defence_cases();
    reservation_cases();
    condition_cases();
    bypass_cases();
    keystone_cases();
    regeneration_cases();
    leech_cases();
    cull_cases();
    accuracy_cases();
    distance_cases();
    effigy_cases();
    totem_support_cases();
    bond_cases();
    totem_cases();
    trap_cases();
    form_cases();
    release_cases();
    wasting_cases();
    blind_cases();
    debuff_cases();
    self_defence_cases();
    avoidance_cases();
    block_recovery_cases();
    recoup_cases();
    guard_cases();
    delayed_cases();
    mitigation_cases();
    linked_cases();
    demon_cases();
    tornado_cases();
    grant_part_cases();
    paired_grant_cases();
    gale_cases();
    multi_grant_cases();
    extra_weapon_cases();
    granted_weapon_cases();
    weapon_trigger_cases();
    meta_grant_cases();
    inherited_level_cases();
    on_use_cases();
    lightning_bolt_cases();
    triggered_utility_cases();
    secondary_hit_cases();
    granted_hit_cases();
    flare_cases();
    explosion_cases();
    critical_weakness_cases();
    granted_timing_cases();
    utility_timing_cases();
    parry_cases();
    stone_cases();
    multi_damage_cases();
    thorns_cases();
    morrigan_cases();
    blood_nova_cases();
    inscription_cases();
    secondary_weapon_cases();
    crescendo_cases();
    empowered_cases();
    ancestral_cases();
    infernal_cases();
    combat_buff_cases();
    wall_cases();
    weapon_buffs();
    power_buffs();
    barrage_cases();
    linked_buff_cases();
    flicker_cases();
    consumed_charge_cases();
    weapon_link_cases();
    armour_break_cases();
    broken_cases();
    target_cases();
    concoction_cases();
    timing_cases();
    hit_link_cases();
    blackflame_cases();
    bleeding_cases();
    squire_cases();
    manifest_cases();
    minion_rage_cases();
    revival_cases();
    eternal_rage_cases();
    rage_cases();
    extra_link_cases();
    passive_path_cases();
    ascendancy_notable_cases();
    ascendancy_attack_cases();
    ascendancy_minion_cases();
    tree_grant_cases();
    warcry_cases();
    utility_cases();
    mark_cases();
    curse_limit_cases();
    curse_cases();
    incoming_cases();
    degen_cases();
    totem_resist_cases();
    ruthless_cases();
    buildup_cases();
    rain_cases();
    non_weapon_cases();
    storm_cases();
    equipped_trigger_cases();
    trigger_chain_cases();
    item_trigger_cases();
    trigger_source_cases();
    triggered_cases();
    extra_spell_cases();
    granted_attack_cases();
    blade_cases();
    weapon_cases();
    crossbow_cases();

    attack_cases();
    if std::env::args().nth(1).as_deref() == Some("--attacks") {
        return;
    }
    damage_cases();
    scaling_cases();
    ailment_cases();
    quality_cases();
    quality_hit_cases(false);
    advanced_quality_cases();
    level_cases();
    cost_cases();
    support_cases();
    decay_cases();
    dot_cases();
    emit(&spell_sample());
    gear_cases();
    es_costs();
    effect_links();
    ward_cases();
    lineage_cases();
    crystal_cases();
    full_cases();
    spell_part_cases();
    attack_part_cases();
    ally_cases();
    monster_curse_cases();
    monster_spell_cases();
    instability_cases();
    minion_link_cases();
    command_cases();
    capacity_cases();
    action_speed_cases();
    ailment_energy_cases();
    hit_energy_cases();
    area_cases();
    movement_cases();
    remnant_cases();
    barrier_cases();
    integrated_efficiency_cases();
    curse_energy_cases();
    energy_cases();
    sceptre_cases();
    aura_cases();
    ailment_source_cases();
    recent_cases();
    duration_cases();
    lucky_cases();
    critical_roll_cases();
    life_damage_cases();
    curse_delay_cases();
    support_type_cases();
    link_cost_cases();
    fuse_cases();
    consumable_cases();
    catalogue_cases();
    variant_weapon_cases();
    weapon_effect_cases();
    weapon_hit_cases();
    legacy_item_cases();
    projectile_item_cases();
    block_item_cases();
    mitigation_item_cases();
    presence_item_cases();
    granted_reservation_cases();
    resource_spell_cases();
    ailment_item_cases();
    critical_item_cases();
    unique_defence_cases();
    matching_bases();
    resource_item_cases();
    item_scaling_cases();
    item_base_cases();
    item_roll_cases();
    jewel_cases();
    conditional_level_cases();
    fragment_spell_cases();
    totem_socket_cases();
    mirage_cases();
    meta_totem_cases();
    debuff_set_cases();
    passive_set_cases();
    stale_part_cases();
    linked_effect_cases();
    offering_cases();
    granted_spell_cases();
    linked_weapon_cases();
    temper_cases();
    ascendancy_weapon_cases();
    companion_modifier_cases();
    form_modifier_cases();
    weapon_flag_cases();
    grenade_weapon_cases();
    attack_link_cases();
    seal_cases();
    projectile_cases();
    projectile_speed_cases();
    combo_cases();
    condition_link_cases();
    pact_cases();
    exposure_cases();
    oil_cases();
    summon_action_cases();
    monster_action_cases();
    monster_cases();
    spectre_cases();
    kinship_cases();
    special_summon_cases();
    companion_cases();
    minion_cases();
    stage_cases();
    spell_hit_cases();
    spell_cases();
    emit(&common::large_tree());
    for class in &game().classes {
        let mut b = Build::default();
        b.plan = Plan::new(class.id).unwrap();
        for level in [1, 50, 100] {
            b.set_level(level);
            emit(&b)
        }
        for a in 1..=class.ascendancies.len() {
            b.plan.select_ascendancy(a).unwrap();
            emit(&b)
        }
    }
    let mut b = Build::default();
    b.set_level(87);
    b.set_penalty(-20);
    for q in &game().quests {
        b.set_quest(q, false);
    }
    b.plan.toggle(1140, 1).unwrap();
    let id=b.add_item("Rarity: RARE\nParity Loop\nGold Ring\nImplicits: 0\n+100 to maximum Life\n+5 to Strength").unwrap();
    b.equip(&id, Some("Ring 1"));
    b.add_gem(
        game().gems.iter().find(|g| g.variant == "Spark").unwrap(),
        None,
    )
    .unwrap();
    b.notes = "Ranger & Spark".into();
    emit(&b);
    for attribute in [2, 3] {
        b.plan.toggle(1140, 1).unwrap();
        b.plan.toggle(1140, attribute).unwrap();
        emit(&b);
    }
    b.equip(&id, None);
    b.set_penalty(-60);
    emit(&b);
}
