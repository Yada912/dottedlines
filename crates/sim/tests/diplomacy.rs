//! Treaties, embargoes and what nations think of each other.

use dl_sim::diplomacy::{Effect, Treaty};
use dl_sim::game::PLAYER;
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

/// A step by what it does, and whether it is a friendly one.
fn step(g: &Game, effect: Effect, nation: u8) -> Command {
    let acts = &g.content.rules.diplomacy.acts;
    let act = acts.iter().position(|a| a.effect == effect).unwrap();
    Command::Diplomacy { nation, act }
}

/// Aid until they trust the player.
fn befriend(g: &mut Game, times: usize) {
    for _ in 0..times {
        g.nations[0].money = 1e6;
        g.apply(PLAYER, step(g, Effect::Gift, 1)).unwrap();
        days(g, 31);
    }
}

#[test]
fn trust_opens_treaties_one_after_another() {
    let mut g = setup(1);
    days(&mut g, 2);
    let alliance = step(&g, Effect::Alliance, 1);
    assert!(g.apply(PLAYER, alliance.clone()).is_err(), "no pact yet");
    assert!(g.apply(PLAYER, step(&g, Effect::Pact, 1)).is_err());
    let usual = g.tariff(1, PLAYER);
    befriend(&mut g, 5);
    assert!(g.trust(1, PLAYER) > 40.0, "{}", g.trust(1, PLAYER));
    g.apply(PLAYER, step(&g, Effect::TradeDeal, 1)).unwrap();
    assert!(g.tariff(1, PLAYER) < usual);
    g.apply(PLAYER, step(&g, Effect::Pact, 1)).unwrap();
    g.apply(PLAYER, alliance).unwrap();
    assert!(g.has_treaty(PLAYER, 1, Treaty::Alliance));
    // Without the pact the alliance falls too.
    let treaty = Treaty::Pact;
    g.apply(PLAYER, Command::EndTreaty { nation: 1, treaty })
        .unwrap();
    assert!(!g.has_treaty(PLAYER, 1, Treaty::Alliance));
    assert!(g.has_treaty(PLAYER, 1, Treaty::Trade));
}

#[test]
fn an_embargo_stops_trade_and_ends_the_deal() {
    let mut g = setup(1);
    days(&mut g, 2);
    befriend(&mut g, 2);
    g.apply(PLAYER, step(&g, Effect::TradeDeal, 1)).unwrap();
    assert_eq!(g.trade_cut(PLAYER, 1), 0.0);
    g.apply(PLAYER, step(&g, Effect::Embargo, 1)).unwrap();
    assert_eq!(g.trade_cut(1, PLAYER), 1.0);
    assert!(!g.has_treaty(PLAYER, 1, Treaty::Trade));
    days(&mut g, 11);
    g.apply(PLAYER, step(&g, Effect::LiftEmbargo, 1)).unwrap();
    assert_eq!(g.trade_cut(1, PLAYER), 0.0);
}

#[test]
fn the_world_minds_who_starts_a_war_and_allies_help() {
    let mut g = setup(3);
    days(&mut g, 2);
    // Makes 1 and 2 allies.
    for (a, b) in [(1, 2), (2, 1)] {
        let gift = step(&g, Effect::Gift, b);
        g.nations[a as usize].money = 1e6;
        for _ in 0..4 {
            g.apply(a, gift.clone()).unwrap();
            days(&mut g, 31);
            g.nations[a as usize].money = 1e6;
        }
    }
    let _ = g.apply(1, step(&g, Effect::Pact, 2));
    let _ = g.apply(1, step(&g, Effect::Alliance, 2));
    assert!(g.has_treaty(1, 2, Treaty::Alliance));
    let before = g.trust(3, PLAYER);
    g.apply(PLAYER, Command::DeclareWar { nation: 1 }).unwrap();
    assert!(g.at_war(PLAYER, 2), "the ally came to help");
    assert!(g.trust(3, PLAYER) < before);
}

#[test]
fn an_ultimatum_works_on_the_weak() {
    let mut g = setup(1);
    days(&mut g, 2);
    let ultimatum = step(&g, Effect::Ultimatum, 1);
    let mut strong = Game::from_bytes(&g.to_bytes().unwrap()).unwrap();
    g.apply(PLAYER, ultimatum.clone()).unwrap();
    assert!(g.side(PLAYER, 1).unwrap().cause > g.day());
    let kind = strong
        .content
        .units
        .iter()
        .position(|u| u.id == "tanks")
        .unwrap();
    let cell = strong.cities[0].cell;
    for _ in 0..12 {
        strong.add_unit(PLAYER, 0, kind, cell);
    }
    strong.nations[1].money = 1000.0;
    let had = strong.nations[0].money;
    strong.apply(PLAYER, ultimatum).unwrap();
    assert!(strong.nations[0].money > had);
}
