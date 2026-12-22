//! Inventory data paths, not an estimate of numerical correctness. A definition
//! can cover just one stat set and may require a particular weapon or level.
use pob_core::game;
use std::collections::{BTreeMap, BTreeSet};

fn main() {
    let game = game();
    let list = std::env::args().nth(1);
    let mut counts = BTreeMap::<&str, [usize; 9]>::new();
    let mut seen = BTreeSet::new();
    let mut missing = Vec::new();
    for g in &game.gems {
        if g.skill.is_empty() || !seen.insert(&g.skill) {
            continue;
        }
        let row = counts.entry(&g.kind).or_default();
        row[0] += 1;
        let index = if game.has_command_fallback(&g.skill) {
            8
        } else if game.link_only_support(&g.skill) {
            7
        } else if game.supports_hit(g, None) || game.is_energy_support(&g.skill) {
            if g.kind == "Support" { 2 } else { 1 }
        } else if game.has_curse(&g.skill) || game.has_mark(&g.skill) {
            3
        } else if game.has_aura(&g.skill)
            || game.has_base_reservation(&g.skill)
            || game.supports_reservation(&g.skill, None)
        {
            4
        } else if game.supports_utility(&g.skill)
            || game.is_energy_trigger(&g.skill)
            || game.has_barrier(&g.skill)
            || game.has_remnant(&g.skill)
        {
            5
        } else {
            if list
                .as_deref()
                .is_some_and(|s| s == "all" || s.eq_ignore_ascii_case(&g.kind))
            {
                missing.push((&g.kind, &g.name, &g.skill));
            }
            6
        };
        row[index] += 1;
    }
    println!("Unique skill IDs by first matching calculation path");
    println!(
        "{:<16} {:>6} {:>8} {:>8} {:>7} {:>10} {:>8} {:>9} {:>8} {:>8}",
        "Kind",
        "Total",
        "Damage",
        "Linked",
        "Debuff",
        "Reserve",
        "Utility",
        "Link only",
        "Fallback",
        "Other"
    );
    for (
        kind,
        [
            total,
            damage,
            linked,
            curse,
            reserve,
            utility,
            other,
            link_only,
            fallback,
        ],
    ) in counts
    {
        println!(
            "{kind:<16} {total:6} {damage:8} {linked:8} {curse:7} {reserve:10} {utility:8} {link_only:9} {fallback:8} {other:8}"
        );
    }
    println!(
        "Link only counts links without mapped effects in PoB. These can still change skill types, costs and support colour counts."
    );
    println!(
        "Fallback counts commands with no stat set in PoB. They display the default attack and add no damage."
    );
    println!(
        "Other includes special effects and skills without a calculation. Pass a kind or 'all' to list them."
    );
    missing.sort_unstable();
    for (kind, name, id) in missing {
        println!("{kind}\t{name}\t{id}");
    }
}
