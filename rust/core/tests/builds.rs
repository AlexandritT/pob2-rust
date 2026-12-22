use pob_core::{Build, Change, Kind, Plan, game};

#[test]
fn all_class_and_ascendancy_roots_survive_share_codes() {
    for c in &game().classes {
        let mut b = Build::default();
        b.plan = Plan::new(c.id).unwrap();
        for id in 0..=c.ascendancies.len() {
            b.plan.select_ascendancy(id).unwrap();
            assert_eq!(b.plan.ascendancy_start().is_some(), id > 0);
            assert_eq!(b.plan.points(), (0, 0));
            let restored = Build::import(&b.code()).unwrap();
            assert_eq!(restored.plan, b.plan);
            assert_eq!(restored.calculate(), b.calculate());
        }
    }
}

#[test]
fn refund_removes_only_dependents_and_keeps_attribute_choice() {
    let mut b = Build::default();
    assert_eq!(
        b.plan.preview(1140),
        Some(Change::Allocate(vec![13828, 1140]))
    );
    b.plan.toggle(1140, 3).unwrap();
    b.plan.toggle(56651, 1).unwrap();
    let mut b = Build::import(&b.xml()).unwrap();
    assert_eq!(b.calculate().attributes, [7, 15, 12]);
    b.plan.toggle(13828, 1).unwrap();
    assert_eq!(b.plan.allocated().collect::<Vec<_>>(), vec![50459, 56651]);
    assert_eq!(b.calculate().attributes, [7, 15, 7]);
    assert!(b.plan.toggle(50459, 1).is_err());
    assert!(b.plan.toggle(23710, 1).is_err());

    b.plan.toggle_in(1140, 3, 2).unwrap();
    assert_eq!(b.calculate().attributes, [7, 15, 7]);
    b.set_item_weapon_set(2);
    let mut restored = Build::import(&b.code()).unwrap();
    assert_eq!(restored.calculate().attributes, [7, 15, 12]);
    assert_eq!(restored.plan.allocation_mode(1140), 2);
    assert_ne!(
        restored.plan.preview(15507),
        Some(Change::Allocate(vec![15507]))
    );
    assert_eq!(
        restored.plan.preview_in(15507, 2),
        Some(Change::Allocate(vec![15507]))
    );
    restored.plan.toggle(13828, 1).unwrap();
    assert_eq!(
        restored.plan.allocated().collect::<Vec<_>>(),
        vec![50459, 56651]
    );
    assert_eq!(restored.calculate().attributes, [7, 15, 7]);
    assert!(!restored.xml().contains("<WeaponSet2"));
    // Change the remaining shared node to a set-specific one. Its point
    // can be spent again in the second weapon set.
    restored.plan.toggle(56651, 1).unwrap();
    restored.plan.toggle_in(56651, 1, 1).unwrap();
    restored.plan.toggle_in(1140, 3, 2).unwrap();
    let before = Build::import(&restored.code())
        .unwrap()
        .calculate()
        .passives;
    assert_eq!(before.sets, [1, 2, 0]);
    assert_eq!(before.used, 2);
    assert_eq!(before.required_level(), 3);
    restored.plan.toggle(13828, 1).unwrap();
    let after = restored.calculate().passives;
    assert_eq!(after.sets, [1, 0, 0]);
    assert_eq!(after.used, 1);
    assert_eq!(after.required_level(), 2);
}

#[test]
fn loadouts_unknown_sections_and_gem_variants_survive_editing() {
    let mut b = Build::default();
    b.notes = "火 & Ice <test>\n第二行".into();
    let gem = game().gems.iter().find(|g| g.variant == "Spark").unwrap();
    b.add_gem(gem, None).unwrap();
    let input = b
        .xml()
        .replace(
            "</Tree>",
            r#"<Spec title="Keep" treeVersion="0_4" nodes="1,2"/></Tree>"#,
        )
        .replace("</Skills>", r#"<SkillSet id="7" title="Keep"/></Skills>"#)
        .replace(
            "</PathOfBuilding2>",
            r#"<Future data="keep"/></PathOfBuilding2>"#,
        );
    let mut imported = Build::import(&input).unwrap();
    imported.plan.toggle(1140, 2).unwrap();
    imported.set_level(88);
    let saved = imported.xml();
    for expected in [
        r#"data="keep""#,
        r#"treeVersion="0_4""#,
        r#"variantId="Spark""#,
        r#"id="7""#,
    ] {
        assert!(saved.contains(expected))
    }
    let restored = Build::import(&imported.code()).unwrap();
    assert_eq!(restored.notes, b.notes);
    assert_eq!(restored.skills(), b.skills());
    assert_eq!(restored.plan, imported.plan);
    assert_eq!(restored.level(), 88);
}

#[test]
fn reject_damaged_and_incompatible_inputs_without_silently_resetting_nodes() {
    let xml = Build::default().xml();
    for bad in [
        "invalid".into(),
        "<Wrong/>".into(),
        xml.replace("50459", "987654"),
        xml.replace("1_0", "0_4"),
        xml.replace("<Overrides>", r#"<WeaponSet1 nodes="1140"/><Overrides>"#),
        "<a>".repeat(100),
    ] {
        assert!(Build::import(&bad).is_err(), "{bad}");
    }
}

#[test]
fn quest_and_item_changes_recalculate_only_equipped_bonuses() {
    let mut b = Build::default();
    let stats = b.calculate();
    assert_eq!((stats.life, stats.mana, stats.spirit), (65, 50, 100));
    assert_eq!(stats.resistances, [-50, -50, -50, 0]);
    let ring=b.add_item("Rarity: RARE\nParity Loop\nGold Ring\nImplicits: 0\n+100 to maximum Life\n+5 to Strength").unwrap();
    assert_eq!(b.calculate(), stats);
    b.equip(&ring, Some("Ring 1"));
    b.set_penalty(-20);
    for q in &game().quests {
        b.set_quest(q, false)
    }
    let b = Build::import(&b.code()).unwrap();
    let s = b.calculate();
    assert_eq!((s.life, s.mana, s.spirit), (152, 48, 1));
    assert_eq!(s.resistances, [-20, -20, -20, 0]);
    assert_eq!(s.attributes, [12, 15, 7]);

    let mut b = b;
    let pair = b
        .add_item("Rarity: RARE\nTest\nGold Ring\nImplicits: 0\n+5 to Dexterity and Intelligence")
        .unwrap();
    b.equip(&pair, Some("Ring 2"));
    let both = b.calculate();
    assert_eq!(both.attributes, [12, 20, 12]);
    assert_eq!(both.omitted, s.omitted);
}

#[test]
fn detached_quest_choices_replace_legacy_rewards_and_survive_passive_edits() {
    let xml = Build::default()
        .xml()
        .replace("nodes=\"50459\"", "nodes=\"50459,7855,14354,17386\"")
        .replace(
            "<Overrides>",
            r#"<Overrides><VariantOverride nodeId="7855" effectId="28411"/>"#,
        );
    let mut b = Build::import(&xml).unwrap();
    assert_eq!(b.plan.variant(7855), Some(28411));
    assert_eq!(b.plan.points(), (0, 0));
    assert_eq!(b.calculate().attributes, [12, 15, 7]);
    assert_eq!(b.calculate().spirit, 30);
    assert_eq!(b.calculate().life, 72);
    b.plan.toggle(13828, 1).unwrap();
    b.plan.toggle(13828, 1).unwrap();
    b.plan.choose_variant(7855, 47471).unwrap();
    let mut restored = Build::import(&b.code()).unwrap();
    assert_eq!(restored.plan, b.plan);
    assert_eq!(restored.calculate().resistances, [-55, -60, -60, 0]);
    for id in [14354, 17386, 7855] {
        restored.plan.toggle(id, 1).unwrap();
    }
    let empty = Build::import(&restored.xml()).unwrap();
    assert_eq!(empty.calculate().spirit, 1);
    assert_eq!(
        empty.plan.preview(14354),
        Some(Change::Allocate(vec![14354]))
    );
    assert!(empty.plan.preview_in(14354, 1).is_none());
    assert!(Build::import(&xml.replace("28411", "999999")).is_err());
}

#[test]
fn shared_routes_can_cross_sockets_but_weapon_sets_cannot_buy_them() {
    let plan = Plan::new(2).unwrap();
    for node in &game().nodes {
        for &link in &node.links {
            assert!(game().node(link).unwrap().links.contains(&node.id))
        }
    }
    let mut checked = 0;
    for id in plan.search("damage").into_iter().step_by(25) {
        if let Some(Change::Allocate(path)) = plan.preview_in(id, 1) {
            assert!(
                path.iter()
                    .take(path.len() - 1)
                    .all(|&id| game().node(id).unwrap().kind != Kind::Socket)
            );
            checked += 1;
        }
    }
    assert!(checked > 10);
    // The Soul Meridian is linked through the socket next to Attack Speed.
    let mut b = Build::default();
    b.plan = Plan::new(10).unwrap();
    b.plan.toggle(32399, 2).unwrap();
    assert!(b.plan.preview_in(22613, 1).is_none());
    b.plan.toggle(22613, 2).unwrap();
    assert_eq!(b.plan.preview(52971), Some(Change::Allocate(vec![52971])));
    b.plan.toggle(52971, 2).unwrap();
    let mut restored = Build::import(&b.code()).unwrap();
    assert!(restored.plan.contains(52971));
    restored.plan.toggle(22613, 2).unwrap();
    assert!(!restored.plan.contains(52971));
    assert!(restored.plan.contains(32399));
}

fn equipped(raw: &str, slot: &str) -> Build {
    let mut b = Build::default();
    let item = b.add_item(raw).unwrap();
    b.equip(&item, Some(slot));
    b
}

#[test]
fn socket_replacement_refunds_and_reused_item_ids() {
    let mut b = Build::default();
    b.set_level(85);
    let raw = "Rarity: RARE\nTest Jewel\nRuby\nImplicits: 0\n+15 to maximum Life";
    let id = b.add_item(raw).unwrap();
    let node = 60735;
    assert!(b.socket_jewel(&id, Some(node)).is_err());
    b.plan.toggle(node, 2).unwrap();
    let base = b.calculate().life;
    // API jewel coordinates are zero-based indices into this tree's jewelSlots.
    let character = serde_json::json!({
        "name":"Socket", "class":"Ranger", "level":85,
        "passives":{"hashes": b.plan.allocated().collect::<Vec<_>>()},
        "jewels":[{"inventoryId":"PassiveJewels", "x":4, "frameType":2,
            "name":"Test Jewel", "typeLine":"Ruby", "explicitMods":["+15 to maximum Life"]}]
    });
    let imported = pob_core::CharacterImport::parse(&character.to_string()).unwrap();
    let after = Build::import(&imported.build.xml()).unwrap();
    assert_eq!(after.items()[0].jewel_socket, Some(node));
    assert_eq!(after.calculate().life, base + 15);
    b.socket_jewel(&id, Some(node)).unwrap();
    assert_eq!(b.calculate().life, base + 15);
    let stale = b.xml().replace(&format!("itemId=\"{id}\""), "itemId=\"2\"");
    let mut restored = Build::import(&stale).unwrap();
    let new = restored.add_item(raw).unwrap();
    assert_eq!(new, "2");
    assert_eq!(restored.calculate().life, base);
    let other = b.add_item(raw).unwrap();
    b.socket_jewel(&other, Some(node)).unwrap();
    assert_eq!(b.items()[0].jewel_socket, None);
    assert_eq!(b.calculate().life, base + 15);
    b.plan.toggle(node, 2).unwrap();
    let mut restored = Build::import(&b.code()).unwrap();
    assert_eq!(restored.items()[1].jewel_socket, Some(node));
    assert_eq!(restored.calculate().life, 1124);
    restored.plan.toggle(node, 2).unwrap();
    assert_eq!(restored.calculate().life, base + 15);
}

#[test]
fn pasted_and_saved_catalyst_tags_follow_their_respective_import_paths() {
    let b = equipped(
        "Item Class: Rings\nRarity: RARE\nTest Magnitudes\nGold Ring\nQuality (Attribute Modifiers): +20% (augmented)\nImplicits: 0\n--------\n{ Suffix Modifier \"of the Fox\" (Tier: 1) — Attribute }\n+18(16-20) to Dexterity",
        "Ring 1",
    );
    assert_eq!(b.calculate().attributes[1], 36);
    assert_eq!(Build::import(&b.code()).unwrap().calculate(), b.calculate());
    let saved = b.xml().replace(" - Attribute", " — Attribute");
    let raw = Build::import(&saved).unwrap();
    assert_eq!(raw.calculate().attributes[1], 33);
    assert!(raw.xml().contains(" — Attribute"));
}

#[test]
fn maximum_energy_shield_can_still_scale_regeneration_when_unusable() {
    let raw = game()
        .uniques
        .iter()
        .find(|s| s.starts_with("Mask of the Stitched Demon\n"))
        .unwrap();
    let mut b = equipped(&format!("Rarity: UNIQUE\n{raw}"), "Helmet");
    b.set_level(85);
    let stats = b.calculate();
    assert_eq!(
        (
            stats.energy_shield,
            stats.maximum_energy_shield,
            stats.life_regen
        ),
        (0, 130, 6.5)
    );
    assert_eq!(Build::import(&b.code()).unwrap().calculate(), stats);
}

#[test]
fn rolled_resistances_combine_before_caps_and_keep_chaos_separate() {
    let b = equipped(
        "Rarity: RARE\nParity Loop\nGold Ring\nImplicits: 0\n+137 to maximum Life\n+17% to Fire and Cold Resistances\n+161% to all Elemental Resistances\n+3% to Maximum Fire Resistance\n+22% to Maximum Cold Resistance\n+31% to Chaos Resistance",
        "Ring 1",
    );
    let s = b.calculate();
    assert_eq!(s.life, 209);
    assert_eq!(s.resistances, [78, 90, 75, 31]);
    assert_eq!(s.resist_totals, [128, 128, 111, 31]);
    assert_eq!(s.overcap, [50, 38, 36, 0]);
    assert_eq!(s.missing, [0, 0, 0, 44]);
}

#[test]
fn local_defences_round_before_global_increases_and_regeneration() {
    let mut b = equipped(
        "Rarity: RARE\nIron Crown\nRusted Greathelm\nQuality: 20\nImplicits: 0\n+13 to Armour\n33% increased Armour\n+15 to maximum Energy Shield",
        "Helmet",
    );
    let id = b.add_item("Rarity: RARE\nParity Loop\nGold Ring\nImplicits: 0\n34% increased Armour and Evasion\n+100 to Evasion Rating\n20% increased maximum Energy Shield\nRegenerate 2% of maximum Life per second\n20% increased Mana Regeneration Rate\n+50 to maximum Life while on Low Life").unwrap();
    b.equip(&id, Some("Ring 1"));
    let s = b.calculate();
    assert_eq!((s.armour, s.evasion, s.energy_shield), (90, 143, 22));
    assert_eq!(
        (s.life_regen, s.mana_regen, s.es_recharge),
        (1.3, 2.4, Some(2.8))
    );
    assert_eq!(s.life, 65);
    assert!(s.omitted.iter().any(|(_, l)| l.contains("Low Life")));
    assert_eq!(Build::import(&b.code()).unwrap().calculate(), s);
}

#[test]
fn allocated_and_granted_keystones_share_one_effect_after_import() {
    let mut b = Build::default();
    b.set_level(85);
    b.add_gem(
        game()
            .gems
            .iter()
            .find(|g| g.skill == "BoneCagePlayer")
            .unwrap(),
        None,
    )
    .unwrap();
    let id = game()
        .nodes
        .iter()
        .find(|n| n.kind == Kind::Keystone && b.plan.effect(n).name == "Eldritch Battery")
        .unwrap()
        .id;
    b.plan.toggle(id, 1).unwrap();
    let ring = b
        .add_item("Rarity: RARE\nBattery\nGold Ring\nImplicits: 0\n+300 to maximum Energy Shield")
        .unwrap();
    b.equip(&ring, Some("Ring 1"));
    let tree = b.calculate();
    assert_eq!(tree.energy_shield, 0);
    assert!(tree.mana >= 300);
    let other = b
        .add_item("Rarity: RARE\nDuplicate\nGold Ring\nImplicits: 0\nEldritch Battery")
        .unwrap();
    b.equip(&other, Some("Ring 2"));
    let both = Build::import(&b.code()).unwrap().calculate();
    assert_eq!(tree.mana, both.mana);
    assert_eq!(tree.costs(), both.costs());
    b.plan.toggle(id, 1).unwrap();
    let item = b.calculate();
    assert_eq!(item.energy_shield, 0);
    b.equip(&other, None);
    let neither = b.calculate();
    assert!(neither.energy_shield >= 300);
    assert!(item.mana > neither.mana);
    assert_eq!(
        item.costs().unwrap().mana,
        2 * neither.costs().unwrap().mana
    );
}

#[test]
fn regeneration_transfers_before_mana_loss_and_after_life_loss() {
    let b = equipped(
        "Rarity: RARE\nParity Loop\nGold Ring\nImplicits: 0\n+100 to maximum Runic Ward\nLose 5% of maximum Mana per second\nMana Recovery from Regeneration is also applied to Runic Ward\nRegenerate 5 Life per second\nLose 2 Life per second\nLife regeneration is applied to Energy Shield instead\nCannot recharge Energy Shield",
        "Ring 1",
    );
    let s = b.calculate();
    assert_eq!(s.regeneration[0].net, 0.);
    assert_eq!(s.regeneration[2].net, 3.);
    assert!(s.regeneration[1].net < 0.);
    assert!((s.regeneration[3].recovery - s.mana_regen).abs() < 0.051);
    assert!(s.defence.recharge_delay.is_none());
    assert_eq!(Build::import(&b.code()).unwrap().calculate(), s);
}

#[test]
fn spell_hit_uses_selected_group_and_only_supported_enabled_gems() {
    let mut b = Build::default();
    let gem = |id: &str| game().gems.iter().find(|g| g.skill == id).unwrap();
    b.add_gem(gem("SparkPlayer"), None).unwrap();
    let spark = b.calculate().spell.unwrap();
    let hidden = b
        .xml()
        .replace("SparkPlayer", "TriggeredBoneShrapnelPlayer");
    assert!(Build::import(&hidden).unwrap().calculate().spell.is_none());
    let mut explosions = b.clone();
    explosions
        .add_gem(gem("SupportBoneShrapnelPlayer"), Some(0))
        .unwrap();
    explosions
        .add_gem(gem("SupportFrozenSpitePlayer"), Some(0))
        .unwrap();
    explosions.set_support_action(0, 3);
    let selected = explosions.calculate().spell.unwrap();
    assert_eq!(selected.name, "Ice Fragments");
    explosions.remove_gem(0, 1);
    assert_eq!(explosions.calculate().spell.unwrap(), selected);
    let mut link = explosions.skills()[0].gems[1].clone();
    link.enabled = false;
    explosions.update_gem(0, 1, &link);
    assert_eq!(explosions.calculate().spell.unwrap(), spark);
    for (quality, enabled, level) in [(20, true, 20), (0, false, 20), (0, true, 999)] {
        let mut changed = b.clone();
        let mut gem = changed.skills()[0].gems[0].clone();
        gem.quality = quality;
        gem.enabled = enabled;
        gem.level = level;
        changed.update_gem(0, 0, &gem);
        if quality == 20 {
            // Spark quality changes projectile speed, not damage per hit.
            assert_eq!(changed.calculate().spell.as_ref(), Some(&spark));
        } else {
            assert!(changed.calculate().spell.is_none());
        }
    }
    let corrupted = b
        .xml()
        .replace("<Gem ", r#"<Gem corrupted="true" corruptLevel="1" "#);
    assert_ne!(
        Build::import(&corrupted)
            .unwrap()
            .calculate()
            .spell
            .unwrap()
            .max,
        spark.max
    );
    b.set_enemy("None");
    assert_eq!(b.calculate().spell.unwrap().max, 216.);
    b.set_enemy("Pinnacle");
    let saved = b.xml().replace(
        "skillId=\"SparkPlayer\"",
        "skillId=\"SparkPlayer\" statSetIndex=\"nil\"",
    );
    assert_eq!(
        Build::import(&saved).unwrap().calculate().spell.unwrap(),
        spark
    );
    assert_eq!((spark.min, spark.max, spark.mana_cost), (5.5, 108., 56));
    assert!((spark.dps - 88.367857142857).abs() < 1e-8);
    b.add_gem(gem("SupportRapidCastingPlayer"), Some(0))
        .unwrap();
    assert!((b.calculate().spell.unwrap().dps - spark.dps * 1.15).abs() < 1e-8);
    let mut support = b.skills()[0].gems[1].clone();
    support.enabled = false;
    b.update_gem(0, 1, &support);
    assert_eq!(b.calculate().spell.unwrap(), spark);
    b.add_gem(gem("SupportControlledDestructionPlayer"), Some(0))
        .unwrap();
    let no_crit = b.calculate().spell.unwrap();
    assert_eq!((no_crit.crit_chance, no_crit.crit_multiplier), (0., 0.));
    assert_eq!(no_crit.average_hit, (no_crit.min + no_crit.max) / 2.);
    b.remove_gem(0, 2);
    b.add_gem(gem("FireballPlayer"), None).unwrap();
    b.select_skill(1);
    assert_eq!(b.calculate().spell.unwrap().mana_cost, 104);
    let alternate = b.xml().replace(
        "skillId=\"FireballPlayer\"",
        "skillId=\"FireballPlayer\" statSetIndex=\"2\"",
    );
    let mut explosion = Build::import(&alternate).unwrap();
    assert_eq!(explosion.skills()[1].part, Some(2));
    assert!(
        explosion
            .calculate()
            .spell
            .unwrap()
            .name
            .contains("Explosion")
    );
    explosion.set_skill_part(1, 3);
    assert_eq!(
        Build::import(&explosion.code()).unwrap().skills()[1].part,
        Some(3)
    );
    let unknown = alternate.replace(r#"statSetIndex="2""#, r#"statSetIndex="99""#);
    assert!(Build::import(&unknown).unwrap().calculate().spell.is_none());
    b.add_gem(gem("ArcPlayer"), Some(1)).unwrap();
    assert!(b.calculate().spell.is_none());
    b.select_skill(0);
    assert_eq!(b.calculate().spell.unwrap(), spark);
}

#[test]
fn weapon_accuracy_confirms_crits_and_weapon_bonuses_stay_local() {
    let mut b = equipped(
        "Rarity: RARE\nParity Bow\nHeavy Bow\nQuality: 20\nImplicits: 0\n+50% to Critical Damage Bonus\nAdds 2 to 4 Fire Damage\nAdds 3 to 5 Fire Damage to Attacks",
        "Weapon 1",
    );
    let gem = |id: &str| game().gems.iter().find(|g| g.skill == id).unwrap();
    b.add_gem(gem("LightningArrowPlayer"), None).unwrap();
    let a = b.calculate().attack.unwrap();
    assert_eq!(
        (a.main.accuracy, a.main.hit_chance, a.main.crit_chance),
        (90, 25., 1.25)
    );
    assert_eq!(a.main.crit_multiplier, 2.5);
    assert_eq!(a.main.damage[0], [6.75, 11.25]);
    assert_eq!(a.main.damage[1], [6.5, 11.5]);
    assert_eq!(a.main.damage[3], [54., 90.]);
    assert_eq!(a.mana_cost, 40);
    b.set_enemy_distance(90);
    let far = Build::import(&b.code()).unwrap();
    assert_eq!(far.enemy_distance(), 90);
    let hit = far.calculate().attack.unwrap();
    assert_eq!(hit.main.hit_chance, 5.);
    assert!(hit.dps < a.dps);
    b.set_enemy_distance(20);
    b.add_gem(gem("SupportRapidAttacksPlayer"), Some(0))
        .unwrap();
    assert!((b.calculate().attack.unwrap().dps - a.dps * 1.15).abs() < 1e-8);
    b.add_gem(gem("SparkPlayer"), None).unwrap();
    b.select_skill(1);
    let spell = b.calculate();
    let spark = spell.spell.unwrap();
    assert_eq!(spark.crit_multiplier, 2.);
    assert_eq!(spark.damage[1], [0., 0.]);
    assert!(spell.attack.is_none());
    for line in [
        "+50% to Critical Damage Bonus",
        "Adds 2 to 4 Fire Damage",
        "Adds 3 to 5 Fire Damage to Attacks",
    ] {
        let bonus = ("Weapon 1".to_owned(), line.to_owned());
        assert!(spell.inactive.contains(&bonus), "{line}");
        assert!(!spell.omitted.contains(&bonus));
    }
    b.select_skill(0);
    let rapid = b.calculate().attack.unwrap();
    b.add_gem(gem("SupportNimbleReloadPlayer"), Some(0))
        .unwrap();
    // Reload cannot support a bow. Rapid Attacks and its cost still apply.
    let selected = b.calculate();
    assert_eq!(selected.linked_supports, Some(1));
    assert_eq!(selected.attack.as_ref(), Some(&rapid));
    b.remove_gem(0, 2);
    assert_eq!(b.calculate().attack, Some(rapid));
    b.equip("1", None);
    assert!(b.calculate().attack.is_none());
}

#[test]
fn alternating_mace_strikes_use_both_weapons_and_round_trip() {
    let mut b = equipped(
        "Rarity: RARE\nFirst\nWooden Club\nQuality: 20\nImplicits: 0",
        "Weapon 1",
    );
    let off=b.add_item("Rarity: RARE\nSecond\nSmithing Hammer\nQuality: 20\nImplicits: 0\n+333 to Accuracy Rating").unwrap();
    b.equip(&off, Some("Weapon 2"));
    b.set_level(50);
    let a = b.calculate().attack.unwrap();
    let other = a.off.as_ref().unwrap();
    assert_eq!((a.main.accuracy, other.accuracy), (384, 717));
    assert!((a.speed - 2. / (1. / 1.885 + 1. / 1.82)).abs() < 1e-8);
    assert!((a.dps - 12.832934).abs() < 1e-6);
    assert_eq!(
        Build::import(&b.code())
            .unwrap()
            .calculate()
            .attack
            .unwrap(),
        a
    );
    b.equip(&off, None);
    assert!(b.calculate().attack.unwrap().off.is_none());
}

#[test]
fn unarmed_damage_uses_class_bases_and_unavailable_weapons_do_not_fall_back() {
    let mut b = Build::default();
    assert_eq!(b.calculate().attack.unwrap().main.damage[0], [0.5, 1.25]);
    b.plan = Plan::new(6).unwrap();
    assert_eq!(b.calculate().attack.unwrap().main.damage[0], [0.5, 2.]);
    let id = b.add_item("Rarity: NORMAL\nAshen Staff").unwrap();
    b.equip(&id, Some("Weapon 1"));
    assert!(b.calculate().attack.is_none());
}

#[test]
fn crossbow_loading_is_a_saved_non_damaging_action() {
    let mut b = equipped("Rarity: NORMAL\nMakeshift Crossbow", "Weapon 1");
    let basic = b.calculate().attack.unwrap();
    assert_eq!(basic.crossbow.unwrap().bolts, 7.);
    let gem = |id: &str| game().gems.iter().find(|g| g.skill == id).unwrap();
    b.add_gem(gem("ExplosiveShotAmmoPlayer"), None).unwrap();
    let fired = b.calculate().attack.unwrap();
    assert_eq!(fired.name, "Explosive Shot");
    assert!(fired.dps > 0.);
    assert_eq!(fired.mana_cost, 0);
    assert!((fired.speed - 0.49122807017544).abs() < 1e-8);

    b.set_loading(0, true);
    let mut restored = Build::import(&b.code()).unwrap();
    assert_eq!(restored.skills()[0].loading, Some(true));
    let loading = restored.calculate();
    assert!(loading.attack.is_none());
    assert_eq!(loading.loading.unwrap().dps, 0.);
    restored.set_loading(0, false);
    assert_eq!(restored.calculate().attack.unwrap(), fired);

    let xml = restored.xml();
    let start = xml.find("<Gem ").unwrap();
    let end = start + xml[start..].find("/>").unwrap();
    let alternate = format!(
        r#"{}><StatSetIndex grantedEffect="ExplosiveShotPlayer" index="2" /></Gem>{}"#,
        &xml[..end],
        &xml[end + 2..]
    );
    let mut explosion = Build::import(&alternate).unwrap();
    assert_eq!(explosion.skills()[0].part, Some(2));
    let hit = explosion.calculate().attack.unwrap();
    assert_eq!(hit.crossbow, fired.crossbow);
    assert!(hit.main.damage[1][1] > fired.main.damage[1][1]);
    assert!(hit.main.damage[0][1] < fired.main.damage[0][1]);
    explosion.set_loading(0, true);
    assert_eq!(explosion.calculate().loading.unwrap().dps, 0.);
    explosion.set_loading(0, false);
    explosion.set_skill_part(0, 1);
    assert_eq!(
        Build::import(&explosion.code())
            .unwrap()
            .calculate()
            .attack
            .unwrap(),
        fired
    );
    let stale = alternate.replace(r#"index="2" />"#, r#"index="99" />"#);
    let repaired = Build::import(&stale).unwrap();
    assert_eq!(repaired.skills()[0].part, Some(1));
    assert_eq!(repaired.calculate().attack.unwrap(), fired);
    assert_eq!(
        repaired.xml(),
        Build::import(&alternate.replace(r#"index="2" />"#, r#"index="1" />"#))
            .unwrap()
            .xml()
    );
    b.add_gem(gem("ExplosiveGrenadePlayer"), None).unwrap();
    b.select_skill(1);
    assert_eq!(b.skills()[1].loading, None);
    let grenade = b.calculate().attack.unwrap();
    assert!(grenade.crossbow.is_none());
    assert_eq!((grenade.cooldown, grenade.speed), (Some(5.), 0.2));
    b.add_gem(gem("CrossbowRequiemAmmoPlayer"), None).unwrap();
    b.select_skill(2);
    let requiem = b.calculate().attack.unwrap();
    let cycle = requiem.crossbow.unwrap();
    assert_eq!(cycle.bolts, 0.);
    assert!(cycle.firing_rate > 0.);
    assert_eq!((requiem.speed, requiem.dps), (0., 0.));
    b.set_loading(2, true);
    assert_eq!(
        Build::import(&b.code())
            .unwrap()
            .calculate()
            .loading
            .unwrap()
            .dps,
        0.
    );
    b.add_gem(gem("ArtilleryBallistaPlayer"), None).unwrap();
    b.select_skill(3);
    assert!(b.calculate().attack.is_none());
}

#[test]
fn crossbow_reload_uses_local_rounding_and_expected_shots() {
    let mut b = equipped(
        "Rarity: RARE\nParity Weapon\nTense Crossbow\nImplicits: 0\n13% increased Attack Speed\n20% increased Reload speed\nLoads an additional bolt\n30% chance when you Reload a Crossbow to be immediate\nGain 15 Life per Enemy Hit with Attacks\nGain 40 Life per Enemy Hit with Spells",
        "Weapon 1",
    );
    let gem = |id: &str| game().gems.iter().find(|g| g.skill == id).unwrap();
    b.add_gem(gem("ExplosiveShotAmmoPlayer"), None).unwrap();
    b.add_gem(gem("SupportDoubleBarrelPlayerTwo"), Some(0))
        .unwrap();
    b.add_gem(gem("SupportAmmoConservationPlayerTwo"), Some(0))
        .unwrap();
    let hit = b.calculate().attack.unwrap();
    let x = hit.crossbow.unwrap();
    assert_eq!((x.bolts, x.effective_bolts), (3., Some(4.)));
    assert!((x.firing_rate - 1.81 * 0.7).abs() < 1e-8);
    assert!((x.reload_time - 0.64 / (0.7 * 0.8)).abs() < 1e-8);
    assert!((x.effective_reload_time - 0.8).abs() < 1e-8);
    assert!((hit.speed - 4. / (4. / x.firing_rate + 0.8)).abs() < 1e-8);
    assert_eq!(hit.main.speed, hit.speed);
    assert_eq!(hit.recovery[0].on_hit, 15.);
    assert!(
        (hit.recovery[0].gain(false) - 15. * hit.speed * hit.main.hit_chance / 100.).abs() < 1e-8
    );
    assert_eq!(hit.dps, hit.average_damage * hit.speed);
}

#[test]
fn conditional_ammo_conservation_and_gem_supports_survive_import() {
    let mut b = equipped(
        "Rarity: RARE\nReload\nGemini Crossbow\nImplicits: 0\nBolts fired by Crossbow Attacks have 100% chance to not expend Ammunition if you've Reloaded Recently",
        "Weapon 1",
    );
    let gem = |id: &str| game().gems.iter().find(|g| g.skill == id).unwrap();
    b.add_gem(gem("GalvanicRoundsAmmoPlayer"), None).unwrap();
    b.add_gem(gem("SupportLifeLeechPlayer"), Some(0)).unwrap();
    let first = b.calculate();
    assert!(
        first
            .inactive
            .iter()
            .any(|(_, s)| s.contains("Reloaded Recently"))
    );
    assert!(first.recovery().unwrap()[0].rate > 0.);
    b.set_condition("ReloadedRecently", true);
    let mut restored = Build::import(&b.code()).unwrap();
    let firing = restored.calculate();
    assert!(firing.attack.as_ref().unwrap().dps > first.attack.as_ref().unwrap().dps);
    assert_eq!(firing.costs().unwrap().mana_per_second, 0.);
    restored.set_condition("ReloadedRecently", false);
    assert_eq!(restored.calculate(), first);
    restored
        .add_gem(gem("SupportFreshClipPlayer"), Some(0))
        .unwrap();
    let clip = restored.calculate();
    assert!(clip.omitted.iter().any(|(name, _)| name == "Fresh Clip"));
    assert_eq!(clip.attack, first.attack);
}

#[test]
fn unlimited_ammo_has_no_reload_downtime_and_finite_dps() {
    let mut b = equipped(
        "Rarity: RARE\nParity Weapon\nMakeshift Crossbow\nImplicits: 0\nBolts fired by Crossbow Attacks have 75% chance to not expend Ammunition\nBolts fired by Crossbow Attacks have 100% chance to not expend Ammunition if you've Reloaded Recently",
        "Weapon 1",
    );
    let before = b.calculate();
    assert!(
        before
            .inactive
            .iter()
            .any(|(_, line)| line.ends_with("Reloaded Recently"))
    );
    assert_eq!(
        before.attack.unwrap().crossbow.unwrap().effective_bolts,
        Some(28.)
    );
    let support = game()
        .gems
        .iter()
        .find(|g| g.skill == "SupportAmmoConservationPlayerTwo")
        .unwrap();
    let ammo = game()
        .gems
        .iter()
        .find(|g| g.skill == "GalvanicRoundsAmmoPlayer")
        .unwrap();
    b.add_gem(ammo, None).unwrap();
    b.add_gem(support, Some(0)).unwrap();
    let hit = b.calculate().attack.unwrap();
    let x = hit.crossbow.unwrap();
    assert_eq!(x.effective_bolts, None);
    assert_eq!(hit.costs.mana_per_second, 0.);
    assert_eq!(hit.speed, x.firing_rate);
    assert!(hit.dps.is_finite() && hit.dps > 0.);
}

#[test]
fn shield_granted_attack_uses_local_block_and_separate_damage_pools() {
    let mut b = equipped(
        "Rarity: RARE\nParity Shield\nSplintered Tower Shield\nQuality: 20\nImplicits: 0\n+4% to Block chance",
        "Weapon 2",
    );
    b.set_level(85);
    let s = b.calculate();
    let hit = s.attack.unwrap();
    assert!(hit.shield_attack);
    assert_eq!(hit.level, 19);
    assert!((hit.dps - 13.6022727272727).abs() < 1e-8);
    let ring=b.add_item("Rarity: RARE\nParity Loop\nGold Ring\nImplicits: 0\n+500 to maximum Energy Shield\n+40% to Fire Resistance\n+1000 to Evasion Rating\n15% increased Movement Speed\n40% increased Block chance").unwrap();
    b.equip(&ring, Some("Ring 1"));
    let d = b.calculate().defence;
    assert_eq!((d.shield_block, d.block, d.spell_block), (30., 42., 42.));
    assert_eq!(d.movement, 1.116);
    assert_eq!(
        (d.max_hit[0], d.max_hit[1], d.max_hit[4]),
        (1626., 1476., 1374.)
    );
    assert_eq!((d.pools[0], d.pools[4]), (1624., 1374.));
}

#[test]
fn spell_conversion_preserves_extra_damage_and_mitigates_each_destination() {
    let mut b = equipped(
        "Rarity: RARE\nParity Loop\nGold Ring\nImplicits: 0\n60% of Fire Damage Converted to Cold Damage\nGain 10% of Damage as Extra Chaos Damage\n15% increased Cold Damage",
        "Ring 1",
    );
    b.add_gem(
        game()
            .gems
            .iter()
            .find(|g| g.skill == "FireballPlayer")
            .unwrap(),
        None,
    )
    .unwrap();
    let hit = b.calculate().spell.unwrap();
    assert_eq!(
        hit.damage,
        [[0., 0.], [53., 80.], [92., 137.5], [0., 0.], [27., 40.]]
    );
    assert!((hit.dps - 191.48541666666665).abs() < 1e-8);
}

#[test]
fn minimum_charges_prevent_consumption_after_import() {
    let mut b = equipped(
        "Rarity: RARE\nParity Loop\nGold Ring\nImplicits: 0\n+1 to Minimum Endurance Charges\n+500 to Armour per Endurance Charge\n20% increased Armour if you've consumed an Endurance Charge in the past 8 seconds",
        "Ring 1",
    );
    assert_eq!(b.calculate().armour, 500);
    for (count, expected) in [(Some(2), 1200), (None, 1800), (Some(1), 500)] {
        b.set_charges(2, true, count);
        b = Build::import(&b.code()).unwrap();
        assert_eq!(b.charge_setting(2), (true, count));
        assert_eq!(b.calculate().armour, expected);
    }
}

#[test]
fn marked_crit_scales_before_critical_weakness_after_import() {
    let mut b = equipped(
        "Rarity: RARE\nTest\nGold Amulet\nImplicits: 0\nInflicts Critical Weakness on Hit\n45% increased Critical Hit Chance against Marked Enemies",
        "Amulet",
    );
    b.set_level(85);
    for id in ["FireballPlayer", "SnipersMarkPlayer"] {
        b.add_gem(game().gems.iter().find(|g| g.skill == id).unwrap(), None)
            .unwrap();
    }
    b.set_critical_weakness(Some(3));
    for (enabled, chance) in [(true, 13.15), (false, 10.)] {
        b.set_group_enabled(1, enabled);
        let stats = Build::import(&b.code()).unwrap().calculate();
        assert!(stats.applies_critical_weakness);
        assert!((stats.spell.unwrap().crit_chance - chance).abs() < 1e-8);
    }
}

#[test]
fn fireball_ignite_uses_unmitigated_damage_and_respects_elemental_focus() {
    let mut b = Build::default();
    b.set_level(85);
    let gem = |id: &str| game().gems.iter().find(|g| g.skill == id).unwrap();
    b.add_gem(gem("FireballPlayer"), None).unwrap();
    let pinnacle = b.calculate().spell.unwrap();
    assert!((pinnacle.ailments.ignite.per_hit - 0.66528290067272).abs() < 1e-8);
    assert!((pinnacle.ailments.burning.dps - 0.99462413461059).abs() < 1e-8);
    b.set_enemy("Uber");
    let uber = b.calculate().spell.unwrap();
    assert_eq!(pinnacle.ailments.ignite, uber.ailments.ignite);
    assert!((uber.ailments.burning.dps - 0.29838724038318).abs() < 1e-8);
    b.add_gem(gem("SupportElementalFocusPlayer"), Some(0))
        .unwrap();
    let focus = b.calculate().spell.unwrap();
    assert_eq!(focus.ailments.burning.dps, 0.);
    assert!(focus.dps > uber.dps);
}

#[test]
fn equipped_gem_levels_match_all_keywords_without_rewriting_the_gem() {
    let mut b = equipped(
        "Rarity: RARE\nParity Loop\nGold Ring\nImplicits: 0\n+2 to Level of all Spell Skills\n+3 to Level of all Lightning Spell Skills",
        "Ring 1",
    );
    for id in ["SparkPlayer", "FireballPlayer"] {
        b.add_gem(game().gems.iter().find(|g| g.skill == id).unwrap(), None)
            .unwrap();
    }
    for (group, expected) in [(0, 25), (1, 22)] {
        b.select_skill(group);
        let got = b.calculate().spell.unwrap();
        assert_eq!(got.level, expected);
        assert_eq!(b.skills()[group].gems[0].level, 20);
        let mut control = Build::import(&b.code()).unwrap();
        control.equip(&control.items()[0].id, None);
        let mut gem = control.skills()[group].gems[0].clone();
        gem.level = expected as u32;
        control.update_gem(group, 0, &gem);
        assert_eq!(control.calculate().spell.unwrap(), got);
    }
}

#[test]
fn mana_to_life_conversion_moves_only_positive_flat_costs() {
    for (flat, life, mana) in [
        ("+4 to Total Mana Cost", 2, 11),
        ("Non-Channelling Skills have -7 to Total Mana Cost", 1, 1),
    ] {
        let mut b = equipped(
            &format!(
                "Rarity: RARE\nParity Loop\nGold Ring\nImplicits: 0\nSkills Cost Life instead of 15% of Mana Cost\n{flat}"
            ),
            "Ring 1",
        );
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
        let hit = b.calculate().spell.unwrap();
        assert_eq!((hit.costs.life, hit.costs.mana), (life, mana));
        assert_ne!(hit.speed, hit.hits_per_second);
        assert_eq!(hit.costs.mana_per_second, f64::from(mana) * hit.speed);
    }
}

#[test]
fn mastery_eligibility_matches_the_calculated_main_skill() {
    let gem = |id: &str| game().gems.iter().find(|g| g.skill == id).unwrap();
    let mastery = gem("SupportLightningMasteryPlayer");
    for (id, allowed) in [("SparkPlayer", true), ("FireballPlayer", false)] {
        let mut b = Build::default();
        b.add_gem(gem(id), None).unwrap();
        b.add_gem(mastery, Some(0)).unwrap();
        let active = b.skills()[0].gems[0].skill.clone();
        assert_eq!(game().supports_hit(mastery, Some(&active)), allowed);
        let result = b.calculate();
        assert_eq!(result.linked_supports, Some(usize::from(allowed)));
        assert_eq!(result.spell.unwrap().level, if allowed { 21 } else { 20 });
    }
}

#[test]
fn imported_anoint_and_wind_dancer_scale_body_evasion_without_spending_points() {
    let mut b = equipped(
        "Rarity: RARE\nTest\nCorsair Coat\nImplicits: 0\n+100 to Evasion Rating",
        "Body Armour",
    );
    let base = b.calculate().evasion;
    let amulet = b
        .add_item("Rarity: RARE\nTest\nGold Amulet\nImplicits: 1\n{enchant}Allocates Beastial Skin")
        .unwrap();
    b.equip(&amulet, Some("Amulet"));
    let anointed = b.calculate().evasion;
    assert!(anointed >= base + 100);
    let wind = game()
        .gems
        .iter()
        .find(|g| g.skill == "WindDancerPlayer")
        .unwrap();
    b.add_gem(wind, None).unwrap();
    b.set_skill_counter("windDancerStacks", 5);
    let mut loaded = Build::import(&b.code()).unwrap();
    assert_eq!(loaded.plan.points(), (0, 0));
    assert!(!loaded.plan.contains(59720));
    assert_eq!(
        loaded.calculate().evasion,
        (f64::from(anointed) * 1.3).round() as i32
    );
    loaded.set_group_enabled(0, false);
    assert_eq!(loaded.calculate().evasion, anointed);
    loaded.equip(&amulet, None);
    assert_eq!(loaded.calculate().evasion, base);
}

#[test]
fn poisonburst_uses_skill_duration_bow_damage_and_secondary_wither_after_import() {
    let mut b = equipped("Rarity: RARE\nTest\nHeavy Bow\nImplicits: 0", "Weapon 1");
    let gem = |id: &str| game().gems.iter().find(|g| g.skill == id).unwrap();
    b.add_gem(gem("PoisonBurstArrowPlayer"), None).unwrap();
    b.set_skill_part(0, 2);
    b.add_gem(gem("SupportSwiftAfflictionPlayerTwo"), Some(0))
        .unwrap();
    let poison = |b: &Build| b.calculate().attack.unwrap().main.ailments.poisoning;
    let base = poison(&b);
    // Both skill duration and damaging ailment duration are 10% less.
    assert!((base.duration - 4. * 0.9 * 0.9).abs() < 1e-9);
    let quiver = b.add_item("Rarity: RARE\nTest\nPrimed Quiver\nImplicits: 0\n{prefix}{range:0.25}(36-40)% increased Damage with Bow Skills").unwrap();
    b.equip(&quiver, Some("Weapon 2"));
    let boosted = poison(&b);
    assert!(boosted.unmitigated > base.unmitigated);
    b.add_gem(gem("ArchonOfChayulaPlayer"), None).unwrap();
    b.add_gem(gem("SupportWitheringTouchPlayer"), Some(1))
        .unwrap();
    b.set_group_weapon_sets(0, [true, false, false]);
    b.set_withered_stacks(10);
    let mut loaded = Build::import(&b.code()).unwrap();
    let withered = poison(&loaded);
    assert!((withered.dps - boosted.dps * 1.5).abs() < 1e-8);
    loaded.set_item_weapon_set(2);
    assert_eq!(loaded.weapon_set(), 1);
    assert_eq!(poison(&loaded), withered);
    loaded.set_group_enabled(1, false);
    assert_eq!(poison(&loaded), boosted);
}

#[test]
fn poison_rate_compatibility_preserves_stacks_and_recent_duration_cap() {
    let mut b = equipped(
        "Rarity: RARE\nTest\nWarbow\nQuality: 40\nImplicits: 4\n20% to Maximum Quality\n50% reduced Projectile Range\n{enchant}{rune}Poisons you inflict deal Damage 10% slower\n{enchant}{rune}Targets can be affected by +1 of your Poisons at the same time",
        "Weapon 1",
    );
    b.add_gem(
        game()
            .gems
            .iter()
            .find(|g| g.skill == "PoisonBurstArrowPlayer")
            .unwrap(),
        None,
    )
    .unwrap();
    b.set_skill_part(0, 2);
    let ring = b.add_item("Rarity: RARE\nTest\nGold Ring\nImplicits: 0\n10% increased Poison Duration for each Poison you have inflicted Recently, up to a maximum of 100%\n25% chance for Attacks to Maim on Hit against Poisoned Enemies").unwrap();
    b.equip(&ring, Some("Ring 1"));
    let base = b.calculate();
    assert!(base.omitted.is_empty(), "{:?}", base.omitted);
    assert_eq!(base.weapon_quality_limit, Some(40));
    let projectiles = base.projectiles.unwrap();
    assert_eq!((projectiles.range_multiplier, projectiles.count), (0.5, 1.));
    assert_eq!(base.maim_on_hit, 0.);
    let poison = |b: &Build| b.calculate().attack.unwrap().main.ailments.poisoning;
    assert!((poison(&b).duration - 4.4).abs() < 1e-9);
    b.set_condition("EnemyPoisoned", true);
    b.set_skill_counter("multiplierPoisonAppliedRecently", 1);
    assert_eq!(b.calculate().recent_poison_duration, 10.);
    b.set_skill_counter("multiplierPoisonAppliedRecently", 11);
    let slow = poison(&b);
    assert_eq!(b.calculate().maim_on_hit, 25.);
    assert!((slow.duration - 8.8).abs() < 1e-9);
    b.set_pob_poison_rate(true);
    let mut saved = Build::import(&b.code()).unwrap();
    assert!(saved.pob_poison_rate());
    assert!(
        saved
            .calculate()
            .inactive
            .iter()
            .any(|(_, line)| line == "Poisons you inflict deal Damage 10% slower")
    );
    let compat = poison(&saved);
    assert_eq!((slow.maximum, compat.maximum), (2., 2.));
    assert!((compat.duration - 8.).abs() < 1e-9);
    assert!((compat.unmitigated - slow.unmitigated).abs() < 1e-8);
    assert!(compat.dps > slow.dps);
    saved.set_pob_poison_rate(false);
    assert_eq!(poison(&saved), slow);

    let second = saved.add_item("Rarity: RARE\nTest\nGold Ring\nImplicits: 0\n10% increased Poison Duration for each Poison you have inflicted Recently, up to a maximum of 100%").unwrap();
    saved.equip(&second, Some("Ring 2"));
    saved.set_skill_counter("multiplierPoisonAppliedRecently", 6);
    assert_eq!(saved.calculate().recent_poison_duration, 100.);
    assert_eq!(poison(&saved), slow);
}

#[test]
fn exported_charm_slots_triggers_and_flask_rolls_remain_local() {
    let mut b = equipped(
        "Rarity: NORMAL\nLong Belt\nCharm Slots: 2\nImplicits: 1\nHas 2 Charm Slots\nFlasks gain 0.47 charges per Second",
        "Belt",
    );
    for (slot, text) in [
        (
            "Charm 1",
            "Staunching Charm\nImplicits: 1\nUsed when you start Bleeding\n29% increased maximum Charges",
        ),
        (
            "Charm 2",
            "Golden Charm\nImplicits: 1\nUsed when you kill a Rare or Unique enemy\nRecover 117 Life when Used\n29% Chance to gain a charge when you kill an enemy",
        ),
        (
            "Charm 3",
            "Thawing Charm\nImplicits: 1\nUsed when you become Frozen\n{tags:flask}{range:1}(20-25)% Chance to gain a charge when you kill an enemy\n{tags:charm}Energy Shield Recharge starts on use",
        ),
        (
            "Flask 1",
            "Transcendent Life Flask\nQuality: 10\nImplicits: 0\n69% increased Life Recovered\nRemoves 15% of Life Recovered from Mana when used",
        ),
        (
            "Flask 2",
            "Transcendent Mana Flask\nImplicits: 0\n44% increased Charges gained",
        ),
    ] {
        let id = b.add_item(&format!("Rarity: MAGIC\n{text}")).unwrap();
        b.equip(&id, Some(slot));
        b.set_slot_active(slot, true);
    }
    let mut saved = Build::import(&b.code()).unwrap();
    let s = saved.calculate();
    assert!(s.omitted.is_empty(), "{:?}", s.omitted);
    let f = s.flasks;
    assert_eq!((f.charm_limit, f.empty_charms), (2, 0));
    assert_eq!(f.charms.len(), 2);
    assert_eq!(f.charms[0].trigger, Some("Used when you start Bleeding"));
    assert_eq!((f.charms[0].capacity, f.charms[0].cost), (51.6, 30.));
    assert_eq!((f.charms[1].life, f.charms[1].gain_on_kill), (117., 29.));
    assert_eq!(f.local_gain, [0., 44.]);
    assert_eq!(f.charges_per_second[0], 0.47);
    assert!((f.charges_per_second[1] - 0.6768).abs() < 1e-9);
    assert!((f.mana_per_use[0] - 1561.56 * 0.15).abs() < 1e-9);
    assert_eq!(f.mana_per_use[1], 0.);
    saved.set_slot_active("Charm 1", false);
    let switched = saved.calculate();
    assert!(switched.omitted.is_empty(), "{:?}", switched.omitted);
    let charms = switched.flasks.charms;
    assert_eq!(charms[0].slot, "Charm 2");
    assert!(!charms[0].energy_shield_recharge);
    assert_eq!(charms[1].trigger, Some("Used when you become Frozen"));
    assert_eq!(charms[1].gain_on_kill, 25.);
    assert!(charms[1].energy_shield_recharge);
}

#[test]
fn jewel_bonuses_only_scale_the_matching_hazard_or_sand_disk() {
    for (weapon, skill) in [
        ("Hardwood Spear", "SpearfieldPlayer"),
        ("Shortsword", "SandDiskPlayer"),
    ] {
        let mut b = equipped(&format!("Rarity: NORMAL\n{weapon}"), "Weapon 1");
        b.add_gem(game().gems.iter().find(|g| g.skill == skill).unwrap(), None)
            .unwrap();
        b.plan.toggle(60735, 2).unwrap();
        let before = b.calculate();
        let id=b.add_item("Rarity: RARE\nTest\nEmerald\nImplicits: 0\nHazards have 5% Surpassing Chance to Rearm\nSand Disks have 5% increased Area of Effect").unwrap();
        b.socket_jewel(&id, Some(60735)).unwrap();
        let after = Build::import(&b.code()).unwrap().calculate();
        let damage = before.attack.unwrap();
        let actual = after.attack.unwrap();
        assert!(damage.dps > 0.);
        assert_eq!(damage.main.average_hit, actual.main.average_hit);
        if skill == "SpearfieldPlayer" {
            assert!(
                after
                    .inactive
                    .iter()
                    .any(|(_, line)| line.starts_with("Sand Disks have "))
            );
            assert_eq!(after.hazard_rearm_chance, 5.);
            assert!((damage.dps * 1.05 - actual.dps).abs() < 1e-8);
            assert_eq!(before.area, after.area);
        } else {
            assert!(
                after
                    .inactive
                    .iter()
                    .any(|(_, line)| line.starts_with("Hazards have "))
            );
            assert_eq!(after.hazard_rearm_chance, 0.);
            assert_eq!(damage.dps, actual.dps);
            assert!(
                (after.area.unwrap().multiplier - before.area.unwrap().multiplier - 0.05).abs()
                    < 1e-9
            );
        }
    }
}

#[test]
fn remnant_pickup_range_and_extra_drops_preserve_recovery_per_pickup() {
    let mut b = Build::default();
    b.add_gem(
        game()
            .gems
            .iter()
            .find(|g| g.skill == "ManaRemnantsPlayer")
            .unwrap(),
        None,
    )
    .unwrap();
    let before = b.calculate();
    assert!(before.remnant.as_ref().unwrap().mana.unwrap() > 0.);
    let ring = b
        .add_item(concat!(
            "Rarity: RARE\nTest\nGold Ring\nImplicits: 0\n",
            "Remnants can be collected from 20% further away\n",
            "Remnants can be collected from 50% further away\n",
            "10% chance to create an additional Remnant"
        ))
        .unwrap();
    b.equip(&ring, Some("Ring 1"));
    let after = Build::import(&b.code()).unwrap().calculate();
    assert_eq!(after.remnant_pickup_increase, 70.);
    assert_eq!(after.additional_remnant_chance, 10.);
    assert_eq!(after.remnant, before.remnant);
}

#[test]
fn poison_and_bleed_have_separate_chances_durations_and_damage() {
    let gem = |id: &str| game().gems.iter().find(|g| g.skill == id).unwrap();
    let mut b = Build::default();
    b.set_level(85);
    b.add_gem(gem("BoneCagePlayer"), None).unwrap();
    let direct = b.calculate().spell.unwrap().dps;
    b.add_gem(gem("SupportPoisonPlayer"), Some(0)).unwrap();
    b.add_gem(gem("SupportBleedPlayer"), Some(0)).unwrap();
    let hit = b.calculate().spell.unwrap();
    let a = hit.ailments;
    assert_eq!(hit.dps, direct);
    assert_eq!((a.poison.on_hit, a.bleed.on_hit), (40., 50.));
    assert_eq!((a.poisoning.duration, a.bleeding.duration), (4., 8.));
    assert!((a.poisoning.dps - 111.6095436864452).abs() < 1e-8);
    assert!((a.bleeding.dps - 215.580168375).abs() < 1e-8);
}

#[test]
fn switching_essence_drain_parts_preserves_decay_and_the_saved_selection() {
    let mut b = Build::default();
    let gem = game()
        .gems
        .iter()
        .find(|g| g.skill == "EssenceDrainPlayer")
        .unwrap();
    b.add_gem(gem, None).unwrap();
    let mut active = b.skills()[0].gems[0].clone();
    active.level = 20;
    b.update_gem(0, 0, &active);
    let projectile = b.calculate().spell.unwrap();
    assert!(projectile.dps > 0. && projectile.dot.is_none());
    b.set_dot_part(0, true);
    let mut restored = Build::import(&b.code()).unwrap();
    assert_eq!(restored.skills()[0].dot, Some(true));
    let debuff = restored.calculate().spell.unwrap();
    assert_eq!(debuff.dps, 0.);
    assert_eq!(debuff.decay, projectile.decay);
    assert_eq!(debuff.decay.unwrap().total, 227.4);
    assert_eq!(debuff.dot.unwrap().dps, 454.8);
    restored.set_dot_part(0, false);
    assert_eq!(
        Build::import(&restored.xml())
            .unwrap()
            .calculate()
            .spell
            .unwrap(),
        projectile
    );
}

#[test]
fn skeletal_warrior_allowance_and_spirit_deficit_survive_import() {
    let mut b = Build::default();
    let gem = game()
        .gems
        .iter()
        .find(|g| g.skill == "SummonSkeletalWarriorsPlayer")
        .unwrap();
    b.add_gem(gem, None).unwrap();
    let mut active = b.skills()[0].gems[0].clone();
    active.level = 20;
    b.update_gem(0, 0, &active);
    for (count, available) in [(1, 100), (2, 100), (3, 80), (8, -20)] {
        b.set_summon_count(0, count);
        let restored = Build::import(&b.code()).unwrap();
        assert_eq!(restored.skills()[0].summon_count, Some(count));
        let result = restored.calculate();
        let m = result.minion.unwrap();
        assert_eq!((m.level, m.life, m.block), (40, 2191, 30.));
        assert!(m.dps > 0.);
        let r = result.spirit_reservation;
        assert_eq!(r.available, available);
        assert_eq!(r.reserved, (100 - available).min(100));
    }
}

#[test]
fn channel_release_and_corpse_life_follow_saved_skill_settings() {
    let mut b = Build::default();
    b.set_level(1);
    b.set_enemy("None");
    let gem = |id: &str| game().gems.iter().find(|g| g.skill == id).unwrap();
    b.add_gem(gem("BonestormPlayer"), None).unwrap();
    let mut g = b.skills()[0].gems[0].clone();
    g.quality = 20;
    for n in [1, 7, 20, 99] {
        g.stages = Some(n);
        b.update_gem(0, 0, &g);
        let restored = Build::import(&b.code()).unwrap();
        let hit = restored.calculate().spell.unwrap();
        let stages = n.min(20);
        let duration = (f64::from(stages) / hit.speed).max(0.3);
        assert_eq!(hit.channel_time, Some(duration));
        assert!((hit.dps - hit.average_hit * f64::from(stages) / duration).abs() < 1e-8);
    }
    b.add_gem(gem("DetonateDeadPlayer"), None).unwrap();
    b.select_skill(1);
    b.set_corpse_life(Some(30000));
    let mut restored = Build::import(&b.xml()).unwrap();
    let hit = restored.calculate().spell.unwrap();
    assert_eq!(hit.corpse_life, Some(30000.));
    restored.set_corpse_life(None);
    assert!(restored.calculate().spell.unwrap().dps < hit.dps);
}

#[test]
fn full_dps_counts_hits_but_only_keeps_the_strongest_ignite() {
    let mut b = Build::default();
    b.set_level(85);
    let mut hits = 0.;
    let mut ignite = 0_f64;
    for (index, id) in ["FireballPlayer", "FireboltPlayer"].into_iter().enumerate() {
        b.add_gem(game().gems.iter().find(|g| g.skill == id).unwrap(), None)
            .unwrap();
        b.select_skill(index);
        let hit = b.calculate().spell.unwrap();
        let count = index as u32 + 2;
        b.include_in_full_dps(index, true);
        b.set_group_count(index, count);
        hits += hit.dps * f64::from(count);
        ignite = ignite.max(hit.ailments.burning.dps);
    }
    assert!(ignite > 0.);
    let mut b = Build::import(&b.code()).unwrap();
    for index in [0, 1] {
        b.select_skill(index);
        let full = b.calculate().full_dps.unwrap();
        assert_eq!(full.hits, hits);
        assert_eq!(full.dot, ignite);
        assert_eq!(full.total, hits + ignite);
        assert!(full.unavailable.is_empty());
    }
    b.add_gem(
        game()
            .gems
            .iter()
            .find(|g| g.skill == "ArcticArmourPlayer")
            .unwrap(),
        None,
    )
    .unwrap();
    b.include_in_full_dps(2, true);
    b.select_skill(2);
    let stats = b.calculate();
    let full = stats.full_dps.unwrap();
    assert!(full.unavailable.is_empty());
    assert_eq!(full.hits, hits + stats.spell.unwrap().dps);
    assert_eq!(full.dot, ignite);

    // Manifest Weapon needs a weapon to supply its damage range.
    b.add_gem(
        game()
            .gems
            .iter()
            .find(|g| g.skill == "ManifestWeaponPlayer")
            .unwrap(),
        None,
    )
    .unwrap();
    b.include_in_full_dps(3, true);
    assert_eq!(b.calculate().full_dps.unwrap().unavailable, [3]);
    for index in 0..4 {
        b.include_in_full_dps(index, false);
    }
    assert!(b.calculate().full_dps.is_none());
}

#[test]
fn multitrap_cost_belongs_to_the_throw_and_survives_switching_actions() {
    let mut b = equipped("Rarity: RARE\nTest\nClay Trap\nImplicits: 0", "Weapon 1");
    let gem = |id: &str| game().gems.iter().find(|g| g.skill == id).unwrap();
    b.add_gem(gem("FireTrapThrowPlayer"), None).unwrap();
    b.add_gem(gem("SupportMultiTrapPlayer"), Some(0)).unwrap();
    let hit = b.calculate();
    assert_eq!(hit.linked_supports, Some(0));
    assert_eq!(hit.costs().unwrap().mana, 0);
    b.set_skill_part(0, 2);
    let mut restored = Build::import(&b.code()).unwrap();
    let throw = restored.calculate();
    assert_eq!(throw.linked_supports, Some(1));
    assert_eq!(throw.costs().unwrap().mana, 76);
    assert!(throw.omitted.iter().any(|(name, _)| name == "Multitrap"));
    let mut support = restored.skills()[0].gems[1].clone();
    support.enabled = false;
    restored.update_gem(0, 1, &support);
    let plain = restored.calculate();
    assert_eq!(plain.costs().unwrap().mana, 51);
    assert_eq!(plain.linked_supports, Some(0));
}

#[test]
fn temper_weapon_caps_stages_before_applying_the_use_cooldown() {
    let mut b = equipped("Rarity: RARE\nTest\nForge Maul\nImplicits: 0", "Weapon 1");
    b.add_gem(
        game()
            .gems
            .iter()
            .find(|g| g.skill == "TemperWeaponPlayer")
            .unwrap(),
        None,
    )
    .unwrap();
    let mut gem = b.skills()[0].gems[0].clone();
    gem.stages = Some(8);
    gem.quality = 20;
    b.update_gem(0, 0, &gem);
    let mut restored = Build::import(&b.code()).unwrap();
    assert_eq!(restored.skills()[0].gems[0].stages, Some(4));
    let cast = restored.calculate().utility.unwrap();
    assert_eq!(cast.costs.mana_per_second, 0.);
    assert_eq!(cast.channel_time, Some(3.75));
    assert!(cast.channel_speed.unwrap() > cast.speed);
    assert_eq!(cast.speed, cast.cooldown.unwrap().recip());
    restored.set_skill_part(0, 2);
    assert!(restored.calculate().attack.unwrap().main.average_hit > 0.);
}

#[test]
fn stale_stat_sets_reset_only_the_missing_selection() {
    let gem = |id: &str| game().gems.iter().find(|g| g.skill == id).unwrap();
    let mut b = equipped("Rarity: RARE\nTest\nHeavy Bow\nImplicits: 0", "Weapon 1");
    b.add_gem(gem("ToxicDomainPlayer"), None).unwrap();
    b.set_skill_part(0, 1);
    b.include_in_full_dps(0, true);
    b.add_gem(gem("SummonSkeletalSnipersPlayer"), None).unwrap();
    assert!(b.set_minion_action(1, 2, 3));
    let xml = b
        .xml()
        .replace(
            r#"grantedEffect="ToxicDomainPlayer" index="1""#,
            r#"grantedEffect="ToxicDomainPlayer" index="2""#,
        )
        .replacen(r#"statSetIndex="3""#, r#"statSetIndex="4""#, 1);
    assert_ne!(xml, b.xml());
    let restored = Build::import(&xml).unwrap();
    assert_eq!(restored.skills()[0].part, Some(1));
    assert_eq!(restored.minion_action(1), Some((2, 1)));
    assert_eq!(restored.calculate().full_dps, b.calculate().full_dps);
    let expected = b
        .xml()
        .replacen(r#"statSetIndex="3""#, r#"statSetIndex="1""#, 1);
    assert_eq!(Build::import(&restored.code()).unwrap().xml(), expected);
}

#[test]
fn kalguuran_standard_keeps_the_rune_selection_when_viewing_the_buff() {
    let mut b = Build::default();
    b.add_gem(
        game()
            .gems
            .iter()
            .find(|g| g.skill == "CulturalBannerKalguurPlayer")
            .unwrap(),
        None,
    )
    .unwrap();
    b.include_in_full_dps(0, true);
    b.set_skill_part(0, 3);
    let hit = b.calculate().spell.unwrap();
    assert_eq!(hit.average_hit, 114.5);
    b.set_skill_part(0, 1);
    let mut restored = Build::import(&b.code()).unwrap();
    let stats = restored.calculate();
    assert!(stats.utility.is_some());
    assert_eq!(stats.full_dps.unwrap().total, hit.dps);
    restored.set_skill_part(0, 2);
    assert_eq!(restored.calculate().full_dps.unwrap().total, 0.);
}

#[test]
fn character_import_preserves_weapon_choices_rewards_gear_and_links() {
    let result = pob_core::CharacterImport::parse(include_str!("fixtures/character.json")).unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(result.name, "RiverArrow");
    let b = result.build;
    let mut restored = Build::import(&b.code()).unwrap();
    assert_eq!(restored.calculate(), b.calculate());
    assert_eq!(restored.level(), 71);
    assert_eq!(restored.plan.ascendancy().unwrap().name, "Deadeye");
    assert_eq!(restored.plan.allocation_mode(1140), 2);
    assert_eq!(
        restored.plan.effect(game().node(1140).unwrap()).name,
        "Intelligence"
    );
    // From ImportPassiveTreeAndJewels + ImportItemsAndSkills in the Lua planner.
    let stats = restored.calculate();
    assert_eq!((stats.life, stats.spirit, stats.ward), (937, 70, 63));
    let skills = restored.skills();
    let group = &skills[restored.main_skill()];
    assert_eq!(group.gems[0].name, "Lightning Arrow");
    assert_eq!((group.gems[0].level, group.gems[0].quality), (15, 12));
    assert_eq!(group.gems[1].name, "Multishot I");
    let items = restored.items();
    assert!(
        items
            .iter()
            .any(|i| i.slot.as_deref() == Some("Helmet") && i.raw.contains("Runic Ward: 180"))
    );
    let ring = items
        .iter()
        .find(|i| i.slot.as_deref() == Some("Ring 1"))
        .unwrap();
    let life = restored.calculate().life;
    restored.equip(&ring.id, None);
    assert_eq!(restored.calculate().life, life - 35);
}

#[test]
fn invalid_or_partial_characters_never_silently_become_a_default_build() {
    use pob_core::CharacterImport;
    let sample = include_str!("fixtures/character.json");
    for invalid in [
        "null",
        r#"{"character":{"name":"List entry","class":"Ranger","level":2}}"#,
        &sample.replace("Ranger1", "FutureClass"),
        &sample.replace("13828", "99999999"),
    ] {
        assert!(CharacterImport::parse(invalid).is_err());
    }
    let result = CharacterImport::parse(&sample.replace("Multishot I", "Unknown support")).unwrap();
    assert!(
        result
            .warnings
            .iter()
            .any(|w| w.contains("Unknown support"))
    );
    assert_eq!(
        result.build.skills()[result.build.main_skill()].gems.len(),
        1
    );
}
