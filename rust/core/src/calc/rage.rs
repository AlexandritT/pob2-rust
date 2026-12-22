use super::*;
use crate::document::{attr, children};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rage {
    pub current: f64,
    pub maximum: f64,
    pub effect: f64,
    pub loss: f64,
    pub delay: f64,
    pub regeneration: f64,
    pub recovery: f64,
    pub recovery_percent: f64,
}

pub(super) fn player(b: &Build, mods: &Mods) -> Option<Rage> {
    // The on-hit support grants a global Rage buff and a separate minion
    // modifier. Even a minion link can activate an imported player count.
    let linked = || {
        let skills = &game().skills;
        b.active_groups().any(|group| {
            let mut gems = children(group, "Gem");
            let Some(active) = gems.next().filter(|g| attr(g, "enabled") != "false") else {
                return false;
            };
            let id = attr(active, "skillId");
            skills.attacks.get(id).is_some_and(|a| a.grants_rage)
                || gems.any(|g| {
                    let link = attr(g, "skillId");
                    attr(g, "enabled") != "false" && skills.grants_rage(link, id)
                })
        })
    };
    if mods.get("CanGainRage").flat == 0. && mods.get("RageRegen").flat <= 0. && !linked() {
        return None;
    }
    Some(calculate(b.rage(), mods))
}
pub(super) fn calculate(stacks: u32, mods: &Mods) -> Rage {
    let maximum = mods
        .get("MaximumRage")
        .value(game().defence.rage_max)
        .max(0.);
    let current = f64::from(stacks)
        .max(mods.get("MinimumRage").flat)
        .min(maximum);
    let effect = if mods.get("NoRageEffect").flat > 0. {
        0.
    } else {
        (current * mods.get("RageEffect").factor()).floor()
    };
    let delay = 2. + mods.get("InherentRageLossDelay").flat;
    let loss = if mods.get("InherentRageLossIsPrevented").flat > 0. {
        0.
    } else {
        10. * mods.get("InherentRageLoss").factor()
    };
    // CalcDefence uses current Rage as the pool, including for the
    // percentage display. Inherent loss is reported separately.
    let mut rate = mods.combined(&["RageRegen", "RageRecoveryRate"]);
    if mods.get("ManaRegenAppliesToRageRegen").flat > 0. {
        rate.inc += mods.get("ManaRegen").inc;
    }
    let regeneration = tenths(rate.value(current * mods.get("RageRegenPercent").flat / 100.));
    let loss_rate = mods
        .get("RageDegen")
        .value(current * mods.get("RageDegenPercent").flat / 100.)
        .max(0.);
    let recovery = regeneration - loss_rate;
    Rage {
        regeneration,
        recovery,
        recovery_percent: if current > 0. {
            tenths(recovery / current * 100.)
        } else {
            0.
        },
        current,
        maximum,
        effect,
        delay,
        loss,
    }
}

pub(super) fn apply_hit(b: &Build, rage: Option<Rage>, mods: &mut Mods, attack: bool, spell: bool) {
    let mut factor = 1.;
    if b.condition("EnemyFrozen") {
        let bonus = mods.get("HitDamageAgainstFrozen").inc;
        mods.0.entry("Damage").or_default().inc += bonus;
    }
    if b.condition("EnemyHeavyStunned") {
        factor *= mods.get("DamageAgainstHeavyStunned").more;
    }
    if let Some(rage) = rage {
        let faster = mods.get("PoisonFasterPerRage").flat;
        if faster != 0. {
            mods.0.entry("PoisonFaster").or_default().inc += faster * rage.current;
        }
        let critical = mods.get("CritPerFiveRage").flat;
        if critical != 0. {
            // PerStat counts complete groups, before increases to Rage effect.
            mods.0.entry("CritChance").or_default().inc += critical * (rage.current / 5.).floor();
        }
        if if mods.get("RageSpellDamage").flat > 0. {
            spell
        } else {
            attack
        } {
            // Rage is an actor modifier. CalcOffence applies the parent
            // multiplier after rounding skill-local Damage modifiers.
            mods.0.entry("ActorDamage").or_default().more *= 1. + rage.effect / 100.;
        }
        if rage.current < rage.maximum && attack {
            let bonus = mods.get("BelowMaxRageSpeed").flat;
            mods.0.entry("Speed").or_default().inc += bonus;
        }
        if rage.current >= mods.get("RageforgedThreshold").flat {
            factor *= 1. + mods.get("RageforgedDamage").flat / 100.;
        }
    }
    for (stat, cond) in [
        ("ChilledDamage", "EnemyChilled"),
        ("ConsumeFreezeDamage", "EnemyFrozen"),
        ("ExecuteEnemy", "EnemyLowLife"),
        ("ExecutePlayer", "LowLife"),
    ] {
        if let Some(value) = mods.0.get(stat)
            && (b.condition(cond) || (cond == "LowLife" && mods.get("ReservedLowLife").flat > 0.))
        {
            factor *= 1. + value.flat / 100.;
        }
    }
    if mods.get("MinionPresenceCount").flat >= 1. {
        factor *= 1. + mods.get("MinionPactDamage").flat / 100.;
    }
    if attack && b.condition("EnemyBurning") {
        mods.add_flat("DamageGainAsFire", mods.get("GainFireAgainstBurning").flat);
    }
    if factor != 1. {
        mods.0.entry("Damage").or_default().more *= factor;
    }
}
