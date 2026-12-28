//! Capitals, offices and what provinces put first.

use dl_sim::game::PLAYER;
use dl_sim::market::total;
use dl_sim::policy::INDUSTRY;
use dl_sim::province::Plan;
use dl_sim::worldgen::MapSpec;
use dl_sim::{Command, Content, Game, Shape, World};
use std::path::Path;

/// Nations with one city each and money.
fn setup(rivals: usize) -> Game {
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
    let mut g = Game::new(content, world, 3, rivals);
    g.content.skies.clear();
    g.skies.clear();
    let cell = g.suggest_start().unwrap();
    g.apply(PLAYER, Command::Start { cell }).unwrap();
    let found = Command::FoundCity { cell, at: None };
    g.apply(PLAYER, found).unwrap();
    g.nations[0].money = 10_000.0;
    g
}

fn days(g: &mut Game, n: u32) {
    for _ in 0..n * 24 {
        g.step();
    }
}

/// A second city, and its number.
fn second(g: &mut Game) -> u32 {
    let near = g.world.grid.within(g.cities[0].cell, 6);
    let cell = near
        .into_iter()
        .rev()
        .find(|&c| g.can_found(PLAYER, c).is_ok())
        .unwrap();
    let found = Command::FoundCity { cell, at: None };
    g.apply(PLAYER, found).unwrap();
    g.cities.len() as u32 - 1
}

fn kind(g: &Game, id: &str) -> usize {
    let all = &g.content.buildings;
    all.iter().position(|k| k.id == id).unwrap()
}

#[test]
fn the_capital_can_move() {
    let mut g = setup(0);
    assert_eq!(g.nations[0].capital, 0);
    let city = second(&mut g);
    let rule = |g: &Game, c: u32| total(&g.rule_parts(c));
    let (a, b) = (rule(&g, 0), rule(&g, city));
    assert!(a > b, "{a} and {b}");
    g.nations[0].money = 50_000.0;
    g.apply(PLAYER, Command::MoveCapital { city }).unwrap();
    assert!(g.apply(PLAYER, Command::MoveCapital { city }).is_err());
    assert_eq!(g.nations[0].capital, 0);
    days(&mut g, 62);
    assert_eq!(g.nations[0].capital, city);
    assert!(rule(&g, city) > rule(&g, 0));
}

#[test]
fn offices_help_their_province_and_ministries_everyone() {
    let mut g = setup(0);
    let city = second(&mut g);
    g.nations[0].money = 50_000.0;
    let build = |city: u32, kind: usize| Command::Build {
        city,
        kind,
        cell: None,
        at: None,
    };
    let (office, ministry) = (kind(&g, "office"), kind(&g, "ministry"));
    assert!(g.apply(PLAYER, build(city, ministry)).is_err());
    let rule = |g: &Game, c: u32| total(&g.rule_parts(c));
    let first = rule(&g, city);
    g.apply(PLAYER, build(0, ministry)).unwrap();
    days(&mut g, 90);
    let with_ministry = rule(&g, city);
    assert!(with_ministry > first);
    g.apply(PLAYER, build(city, office)).unwrap();
    let before = rule(&g, 0);
    days(&mut g, 60);
    assert!(rule(&g, city) > with_ministry);
    let shared = g.cities[0].seat == g.cities[city as usize].seat;
    assert!(shared || (rule(&g, 0) - before).abs() < 0.05);
}

#[test]
fn a_focus_bends_the_national_priorities() {
    let mut g = setup(0);
    let even = g.province_shares(0);
    assert!(even.iter().all(|s| (s - 0.25).abs() < 1e-9));
    let focus = g.content.rules.focus.iter().position(|f| f.mines > 0.0);
    let mut bend = |lean: f64| {
        let plan = Plan {
            focus,
            lean,
            chosen: true,
            ..g.cities[0].plan
        };
        g.apply(PLAYER, Command::SetPlan { city: 0, plan }).unwrap();
        g.province_shares(0)[INDUSTRY]
    };
    let (none, half, full) = (bend(0.0), bend(0.5), bend(1.0));
    assert!((none - 0.25).abs() < 1e-9 && none < half && half < full);
    assert!(g.focus_gain(&g.cities[0], |f| f.mines) > 0.1);
}
