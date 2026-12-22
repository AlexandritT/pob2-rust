//! Local latency measurements. Supply a real build XML as the first argument.
mod common;
use pob_core::{Build, game};
use std::{hint::black_box, time::Instant};

fn measure<T>(name: &str, n: u32, mut f: impl FnMut() -> T) {
    let start = Instant::now();
    for _ in 0..n {
        black_box(f());
    }
    println!("{name} averaged {:?} over {n} runs", start.elapsed() / n);
}

fn main() {
    measure("Load game data", 1, game);
    let input = std::env::args_os().nth(1);
    let build = if let Some(file) = input {
        Build::import(&std::fs::read_to_string(file).unwrap()).unwrap()
    } else {
        common::large_tree()
    };
    let code = build.code();
    println!(
        "{} level {} with {} passive points",
        build.plan.class().name,
        build.level(),
        build.plan.points().0
    );
    measure("Import share code", 100, || Build::import(&code).unwrap());
    measure("Calculate supported stats", 1000, || build.calculate());
    measure("Search tree", 100, || {
        build.plan.search("projectile damage")
    });
    let ids = build.plan.search("damage");
    let mut index = 0;
    measure("Preview route", 500, || {
        index = (index + 17) % ids.len();
        build.plan.preview(ids[index])
    });
}
