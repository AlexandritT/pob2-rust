use pob_core::{Build, Kind, game};

pub fn large_tree() -> Build {
    let mut b = Build::default();
    b.set_level(90);
    for n in &game().nodes {
        if n.kind == Kind::Notable && n.ascendancy.is_none() && !b.plan.contains(n.id) {
            let mut plan = b.plan.clone();
            if plan.toggle(n.id, 2).is_ok() && plan.points().0 <= 110 {
                b.plan = plan;
            }
            if b.plan.points().0 >= 100 {
                break;
            }
        }
    }
    b
}
