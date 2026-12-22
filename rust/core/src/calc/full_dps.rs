// Mirrors Calcs.mergeFullDPSPass for the supported sources. Each enabled
// group uses its own weapon set. A group count multiplies hits, while only
// the strongest contribution of each damaging ailment survives across groups.
use super::*;
use crate::document::{attr, skill_count};

#[derive(Debug, Default, PartialEq)]
pub struct FullDps {
    pub hits: f64,
    pub dot: f64,
    pub culling: f64,
    pub total: f64,
    /// Zero-based socket groups whose contribution is unknown.
    pub unavailable: Vec<usize>,
}

pub(super) fn calculate(b: &Build, main: &Stats) -> Option<FullDps> {
    let mut full = None;
    let mut alternate = None;
    let mut best = [0_f64; 3];
    let mut cull = 0_f64;
    for (index, group) in b.socket_groups().enumerate() {
        if attr(group, "includeInFullDPS") != "true" {
            continue;
        }
        // An included but disabled group contributes zero, even when it
        // is the only group selected for Full DPS.
        let total = full.get_or_insert_with(FullDps::default);
        if attr(group, "enabled") == "false" {
            continue;
        }
        let Some(gem) = game()
            .skills
            .source_gem(group)
            .or_else(|| group.get_child("Gem"))
        else {
            continue;
        };
        if attr(gem, "enabled") == "false" {
            continue;
        }
        let count = f64::from(skill_count(group, gem));
        if count == 0. || game().has_command_fallback(attr(gem, "skillId")) {
            continue;
        }
        // Avoid cloning the shared XML unless a different active skill is
        // needed. Selecting Load in the sidebar doesn't remove the firing
        // effect of an included ammunition group from PoB's full calculation.
        let id = attr(gem, "skillId");
        let granted = game().skills.support_actions(group);
        let loading = granted.is_empty()
            && attr(group, "mainActiveSkill") == "2"
            && game().skills.has_ammo(id);
        // Each granted effect contributes its selected stat set. Changing the
        // displayed action must not lose a sibling hit or add all its variants.
        let meta_group = game().is_meta(id);
        let linked = game().skills.action_binding(id, 1).is_some();
        let selected = linked
            .then(|| crate::document::attack_part(group, gem, id))
            .flatten();
        let actions = offence::active_parts(gem)
            .filter(|_| granted.is_empty())
            .map(Some);
        let socketed: Vec<_> = meta::actions(group)
            .into_iter()
            .filter(|a| a.enabled && !std::ptr::eq(a.source, gem))
            .map(|a| a.number)
            .collect();
        let default = (granted.is_empty()
            && !meta_group
            && (!linked || game().skill_parts(id).next().is_none()))
        .then_some(None);
        if meta_group && socketed.is_empty() {
            // Disabled sockets are known to deal no damage. Preserve the
            // warning if an enabled link could be an unsupported action.
            if crate::document::children(group, "Gem").skip(1).any(|g| {
                attr(g, "enabled") != "false" && !game().is_energy_support(attr(g, "skillId"))
            }) {
                total.unavailable.push(index);
            }
            continue;
        }
        let support_actions = granted
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                !(**a == GroupAction::Native(2)
                    && (game().skills.has_ammo(id)
                        || id == "DarkEffigyPlayer" && attr(gem, "enableGlobal2") != "true"))
            })
            .map(|(i, _)| Some(i + 1));
        for action in actions
            .chain(default)
            .chain(socketed.into_iter().map(Some))
            .chain(support_actions)
        {
            let selected = if meta_group || !granted.is_empty() {
                attr(group, "mainActiveSkill").parse().ok()
            } else {
                selected
            };
            let other;
            let stats = if index == b.main_skill()
                && !loading
                && (action.is_none() || action == selected)
            {
                main
            } else {
                let build = alternate.get_or_insert_with(|| b.clone());
                build.select_skill(index);
                if loading {
                    build.set_loading(index, false)
                }
                if let Some(part) = action {
                    if !granted.is_empty() {
                        build.set_support_action(index, part);
                    } else if meta_group {
                        build.set_meta_spell(index, part)
                    } else {
                        build.set_skill_part(index, part);
                    }
                }
                other = build.calculate_selected();
                &other
            };
            // A reservation can still cost Spirit while its weapon is
            // unusable. A summon still needs its own damage calculation,
            // especially Manifest Weapon, which copies the missing weapon.
            if stats.disabled_reservation.is_some() && game().minion_actions(id).next().is_none() {
                continue;
            }
            if let Some(roll) = &stats.non_hit_roll {
                cull = cull.max(roll.cull_percent);
            }
            if stats.stone_limit.is_some() && total.unavailable.last() != Some(&index) {
                total.unavailable.push(index);
            }
            let rates = if let Some(attack) = &stats.attack {
                total.hits += attack.dps * count;
                // Calcs.lua harvests PoisonDPS, IgniteDPS and BleedDPS.
                // The selected skill's TotalPoisonDPS can differ for two weapons.
                let main = &attack.main.ailments;
                let off = attack.off.as_ref().map(|h| &h.ailments);
                [
                    main.poisoning
                        .combined_dps(off.map(|o| &o.poisoning))
                        .unwrap_or_default(),
                    main.burning
                        .combined_dps(off.map(|o| &o.burning))
                        .unwrap_or_default(),
                    main.bleeding
                        .combined_dps(off.map(|o| &o.bleeding))
                        .unwrap_or_default(),
                ]
            } else if let Some(spell) = &stats.spell {
                total.hits += spell.dps * count;
                if let Some(dot) = &spell.dot {
                    total.dot += dot.dps;
                }
                let mut rates = spell.ailments.rates(None);
                if let Some(minion) = &stats.minion {
                    total.hits += minion.dps * count;
                    for (rate, other) in rates.iter_mut().zip(minion.ailments.rates(None)) {
                        *rate = rate.max(other);
                    }
                }
                rates
            } else if let Some(minion) = &stats.minion {
                total.hits += minion.dps * count;
                total.dot += minion.periodic_dps();
                minion.ailments.rates(None)
            } else {
                if stats.totem.is_none()
                    && !((linked || meta_group || !granted.is_empty() || game().has_curse(id))
                        && stats.utility.is_some())
                    && total.unavailable.last() != Some(&index)
                {
                    total.unavailable.push(index);
                }
                continue;
            };
            for (target, rate) in best.iter_mut().zip(rates) {
                *target = target.max(rate);
            }
            if let Some(summary) = stats.damage_summary() {
                if let Some(dot) = summary.periodic {
                    total.dot += dot.instance_dps();
                }
                cull = cull.max(summary.cull_percent);
            }
        }
    }
    let mut result = full?;
    result.dot = (result.dot + best.into_iter().sum::<f64>()).min(ailments::DOT_CAP);
    let subtotal = result.hits + result.dot;
    result.culling = subtotal * ((100. / (100. - cull)).max(1.) - 1.);
    result.total = subtotal + result.culling;
    Some(result)
}
