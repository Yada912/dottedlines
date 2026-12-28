//! The government that runs a nation by its priorities.

use dl_sim::game::PLAYER;
use dl_sim::policy::{ECONOMY, INDUSTRY, LAND, Policy, SAFETY};
use dl_sim::province::Plan;
use dl_sim::worldgen::MapSpec;
use dl_sim::{Command, Content, Game, Shape, World};
use std::path::Path;

/// A nation with one city and money.
fn setup() -> Game {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let content = Content::load(&root).unwrap();
    let spec = MapSpec {
        name: "Test".into(),
        shape: Shape::Globe { size: 32 },
        cell_km: 70.0,
        seed: 3,
        land: 0.36,
        lon_range: [-180.0, 180.0],
        lat_range: [-90.0, 90.0],
        heights: None,
        straits: Vec::new(),
    };
    let world = World::generate(&spec, &content);
    let mut g = Game::new(content, world, 3, 0);
    g.content.skies.clear();
    g.skies.clear();
    let cell = g.suggest_start().unwrap();
    g.nations[0].money = 60_000.0;
    g.apply(PLAYER, Command::Start { cell }).unwrap();
    g.apply(PLAYER, Command::FoundCity { cell, at: None })
        .unwrap();
    g
}

/// A year and a half under a government with these priorities.
fn rule(weights: [f64; 4]) -> Game {
    let mut g = setup();
    let policy = Policy {
        on: true,
        weights,
        ..Policy::default()
    };
    g.apply(PLAYER, Command::SetPolicy { policy }).unwrap();
    for _ in 0..540 * 24 {
        g.step();
    }
    g
}

#[test]
fn priorities_decide_what_a_government_does() {
    let land = rule([0.2, 0.0, 1.0, 0.0]);
    let safe = rule([0.2, 0.0, 0.0, 1.0]);
    let (l, s) = (&land.nations[0], &safe.nations[0]);
    assert!(l.cells > s.cells * 2, "{} and {}", l.cells, s.cells);
    assert!(land.cities.len() > 1);
    let army = |g: &Game| g.units.iter().filter(|u| u.owner == PLAYER).count();
    assert!(army(&safe) > 0 && army(&land) == 0);
    // An area at zero gets nothing.
    assert_eq!(l.agenda.spent[INDUSTRY], 0.0);
    assert_eq!(l.agenda.spent[SAFETY], 0.0);
    assert!(l.agenda.spent[LAND] > 0.0 && l.agenda.spent[ECONOMY] > 0.0);
    let left = l.money;
    assert!(left > 0.0, "it keeps out of debt");
}

#[test]
fn a_province_in_your_hands_is_left_alone() {
    let mut g = setup();
    let plan = Plan {
        by_hand: true,
        ..g.cities[0].plan
    };
    g.apply(PLAYER, Command::SetPlan { city: 0, plan }).unwrap();
    let policy = Policy {
        on: true,
        weights: [1.0, 1.0, 0.0, 0.0],
        ..Policy::default()
    };
    g.apply(PLAYER, Command::SetPolicy { policy }).unwrap();
    for _ in 0..60 * 24 {
        g.step();
    }
    assert_eq!(g.nations[0].agenda.spent, [0.0; 4]);
    assert_eq!(
        g.cities[0]
            .buildings
            .iter()
            .filter(|b| b.firm.is_none())
            .count(),
        1
    );
}
