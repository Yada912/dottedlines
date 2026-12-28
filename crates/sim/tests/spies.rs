//! Networks, operations and what comes of being caught.

use dl_sim::game::PLAYER;
use dl_sim::spies::{Mark, Network};
use dl_sim::worldgen::MapSpec;
use dl_sim::{Command, Content, Game, Shape, World};
use std::path::Path;

/// The player and a rival with cities, forces and a long-standing peace.
fn setup() -> Game {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let content = Content::load(&root).unwrap();
    let spec = MapSpec {
        name: "Test".into(),
        shape: Shape::Globe { size: 40 },
        cell_km: 70.0,
        seed: 7,
        land: 0.36,
        lon_range: [-180.0, 180.0],
        lat_range: [-90.0, 90.0],
        heights: None,
        straits: Vec::new(),
    };
    let world = World::generate(&spec, &content);
    let mut g = Game::new(content, world, 7, 1);
    g.start_skirmish().unwrap();
    g.wars.clear();
    g.nations[0].money = 1e6;
    g
}

fn operation(g: &Game, name: &str) -> usize {
    let at = g.content.operations.iter().position(|o| o.name == name);
    at.unwrap_or_else(|| panic!("no {name}"))
}

/// A network at once, and operations that always go well.
fn sure(g: &mut Game) {
    g.apply(
        PLAYER,
        Command::FundNetwork {
            nation: 1,
            funding: 3,
        },
    )
    .unwrap();
    g.nations[0].agency.networks[1] = Network {
        depth: 1.0,
        funding: 3,
        reveal: 0.0,
    };
    for o in &mut g.content.operations {
        (o.chance, o.days, o.caught) = (100.0, 1.0, 0.0);
    }
}

/// Runs an operation until it is over. A sure one still fails now and then.
fn run(g: &mut Game, name: &str, mark: Mark, done: impl Fn(&Game) -> bool) {
    let kind = operation(g, name);
    for _ in 0..12 {
        let order = Command::Operate {
            kind,
            nation: 1,
            mark,
        };
        g.apply(PLAYER, order).unwrap();
        for _ in 0..48 {
            g.wars.clear();
            g.step();
            if done(g) {
                return;
            }
        }
    }
    panic!("{name} did nothing");
}

#[test]
fn networks_grow_with_money_and_fade_without() {
    let mut g = setup();
    let fund = |funding| Command::FundNetwork { nation: 1, funding };
    g.apply(PLAYER, fund(2)).unwrap();
    for _ in 0..60 * 24 {
        g.step();
        g.nations[0].money = 1e6;
    }
    let depth = g.agency(PLAYER).network(1).depth;
    assert!((0.4..=0.76).contains(&depth), "{depth}");
    g.apply(PLAYER, fund(0)).unwrap();
    for _ in 0..60 * 24 {
        g.step();
    }
    assert!(g.agency(PLAYER).network(1).depth < depth - 0.15);
    assert!(
        g.apply(
            PLAYER,
            Command::FundNetwork {
                nation: 0,
                funding: 1
            }
        )
        .is_err()
    );
}

#[test]
fn spies_steal_what_the_nation_can_use() {
    let mut g = setup();
    sure(&mut g);
    let kind = operation(&g, "Steal technology");
    let order = Command::Operate {
        kind,
        nation: 1,
        mark: Mark::default(),
    };
    assert!(g.apply(PLAYER, order).is_err(), "both know the same");
    let ready = |t: &usize| {
        let needs = &g.content.techs[*t].needs;
        !g.science(1).known[*t] && needs.iter().all(|&n| g.science(PLAYER).known[n])
    };
    let tech = (0..g.content.techs.len()).find(ready).unwrap();
    g.learn(1, tech);
    let mark = Mark {
        tech: Some(tech),
        ..Mark::default()
    };
    run(&mut g, "Steal technology", mark, |g| {
        g.science(PLAYER).known[tech]
    });
}

#[test]
fn sabotage_stops_a_structure_and_slows_a_city() {
    let mut g = setup();
    sure(&mut g);
    let c = g.cities.iter().position(|c| c.owner == 1).unwrap();
    let port = g.cities[c].port(&g.content).unwrap().id;
    let mark = Mark {
        structure: Some(port),
        ..Mark::default()
    };
    run(&mut g, "Break a structure", mark, |g| {
        g.building_by_id(port).unwrap().broken > 5.0
    });
    let before = g.cities[c].work_speed();
    let mark = Mark {
        city: Some(c as u32),
        ..Mark::default()
    };
    run(&mut g, "Damage the power grid", mark, |g| {
        g.cities[c].work_speed() < before * 0.8
    });
    // It wears off.
    for _ in 0..60 * 24 {
        g.wars.clear();
        g.step();
    }
    assert_eq!(g.building_by_id(port).unwrap().broken, 0.0);
    // Own cities are no target.
    let mine = g.cities.iter().position(|c| c.owner == PLAYER).unwrap();
    let mark = Mark {
        city: Some(mine as u32),
        ..Mark::default()
    };
    let kind = operation(&g, "Damage the power grid");
    assert!(g.can_operate(PLAYER, kind, 1, mark).is_err());
}

#[test]
fn being_caught_costs_trust_and_the_network() {
    let mut g = setup();
    sure(&mut g);
    for o in &mut g.content.operations {
        o.caught = 100.0;
    }
    let before = g.trust(1, PLAYER);
    let mark = Mark::default();
    run(&mut g, "Report on their forces", mark, |g| {
        g.trust(1, PLAYER) < before - 5.0
    });
    assert!(g.agency(PLAYER).network(1).depth < 0.6);
}

#[test]
fn a_report_shows_their_units() {
    let mut g = setup();
    sure(&mut g);
    let seen = |g: &Game| {
        g.contacts[0]
            .iter()
            .filter(|c| c.owner == 1 && c.kind.is_some())
            .count()
    };
    let out = |g: &Game| {
        let units = g
            .units
            .iter()
            .filter(|u| u.owner == 1 && u.based.is_none() && u.aboard.is_none());
        units
            .filter(|u| g.kind_of(u).domain != dl_sim::content::Domain::Orbit)
            .count()
    };
    assert!(seen(&g) < out(&g));
    run(&mut g, "Report on their forces", Mark::default(), |g| {
        seen(g) >= out(g)
    });
}
