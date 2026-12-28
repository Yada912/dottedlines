//! Research, parts, refits, designs and divisions on the real data files.

use dl_sim::division::Preset;
use dl_sim::game::PLAYER;
use dl_sim::tech::{Bonus, First};
use dl_sim::worldgen::MapSpec;
use dl_sim::{Command, Content, Game, Shape, World};
use std::collections::BTreeMap;
use std::path::Path;

/// A nation with one city, an army base and a lot of money.
fn setup() -> (Game, u32) {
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
    g.nations[0].money = 1e7;
    let cell = g.suggest_start().unwrap();
    g.apply(PLAYER, Command::Start { cell }).unwrap();
    let cells = 0..g.owner.len() as u32;
    let cell = cells
        .clone()
        .find(|&c| g.can_found(PLAYER, c).is_ok())
        .unwrap();
    g.apply(PLAYER, Command::FoundCity { cell, at: None })
        .unwrap();
    let base = building(&g, "barracks");
    let c = g.cities[0].cell;
    g.add_building(0, base, c, 3, 1);
    let s = &mut g.nations[0].science;
    (s.auto, s.refit) = (false, false);
    (g, base as u32)
}

fn building(g: &Game, id: &str) -> usize {
    let all = &g.content.buildings;
    all.iter().position(|b| b.id == id).unwrap()
}
fn unit(g: &Game, id: &str) -> usize {
    g.content.units.iter().position(|b| b.id == id).unwrap()
}
fn tech(g: &Game, id: &str) -> usize {
    g.content.techs.iter().position(|b| b.id == id).unwrap()
}
fn days(g: &mut Game, n: u64) {
    (0..n * 24).for_each(|_| g.step());
}

#[test]
fn research_brings_what_it_needs_and_unlocks_units() {
    let (mut g, _) = setup();
    let (hunters, guns) = (tech(&g, "anti_tank"), tech(&g, "smoothbore"));
    let kind = unit(&g, "anti_tank");
    let why = g.can_raise(PLAYER, 0, kind, None).unwrap_err();
    assert_eq!(why, "It needs anti-tank missiles first");
    g.apply(
        PLAYER,
        Command::Research {
            tech: hunters,
            now: true,
        },
    )
    .unwrap();
    let queue: Vec<usize> = g.nations[0]
        .science
        .projects
        .iter()
        .map(|p| p.tech)
        .collect();
    assert_eq!(queue, [guns, hunters]);
    let before = g.nations[0].money;
    // Being ahead of the time costs more.
    assert!(g.tech_cost(PLAYER, hunters).0 > g.content.techs[hunters].cost);
    days(&mut g, 1300);
    assert!(g.nations[0].science.known[hunters]);
    assert!(g.nations[0].money < before);
    g.can_raise(PLAYER, 0, kind, None).unwrap();
    assert!(g.year() >= 3);
}

#[test]
fn new_parts_reach_new_units_first_and_old_ones_at_a_base() {
    let (mut g, _) = setup();
    let tanks = unit(&g, "tanks");
    let cell = g.cities[0].cell;
    let old = g.add_unit(PLAYER, 0, tanks, cell);
    let plain = g.kind_of(g.unit(old).unwrap()).clone();
    let (guns, armour) = (tech(&g, "smoothbore"), tech(&g, "composite_armour"));
    g.learn(PLAYER, guns);
    g.learn(PLAYER, armour);
    let new = g.add_unit(PLAYER, 0, tanks, cell);
    let better = g.kind_of(g.unit(new).unwrap()).clone();
    assert!(better.hp > plain.hp && better.cost > plain.cost);
    assert!(g.arms[better.weapons[0]].damage > g.arms[plain.weapons[0]].damage);
    assert_eq!(g.kind_of(g.unit(old).unwrap()).hp, plain.hp);
    assert_eq!(g.fitted(PLAYER), (1, 2));
    g.apply(
        PLAYER,
        Command::SetScience {
            auto: false,
            refit: true,
            first: First::Best,
        },
    )
    .unwrap();
    days(&mut g, 20);
    assert_eq!(g.fitted(PLAYER), (2, 2));
    let u = g.unit(old).unwrap();
    assert_eq!(u.model, g.unit(new).unwrap().model);
    assert!(u.hp > plain.hp);
}

#[test]
fn a_design_keeps_the_parts_that_were_chosen() {
    let (mut g, _) = setup();
    let fighter = unit(&g, "fighter");
    for id in ["turbofans", "drop_tanks", "countermeasures"] {
        let t = tech(&g, id);
        g.learn(PLAYER, t);
    }
    let standard = g.standard(PLAYER, fighter).clone();
    let picks = BTreeMap::from([
        ("stores".to_owned(), Some(tech(&g, "drop_tanks"))),
        ("defence".to_owned(), None),
    ]);
    let at = g.content.units.len();
    let save = Command::SaveDesign {
        at,
        name: "Long-range fighter".into(),
        kind: fighter,
        picks,
    };
    g.apply(PLAYER, save).unwrap();
    let long = g.standard(PLAYER, at);
    assert!(long.range_km > standard.range_km && long.speed_kmh < standard.speed_kmh);
    assert!(long.hp < standard.hp);
    let u = g.add_unit(PLAYER, 0, at, g.cities[0].cell);
    assert_eq!(g.unit(u).unwrap().design, at);
    // Its name tells where it is from.
    let from = g.cities[0].name.clone();
    assert!(g.unit(u).unwrap().name.starts_with(&format!("1st {from} ")));
    let ship = g.add_unit(PLAYER, 0, unit(&g, "destroyer"), g.cities[0].cell);
    let other = g.add_unit(PLAYER, 0, unit(&g, "destroyer"), g.cities[0].cell);
    let name = |id: u32| g.unit(id).unwrap().name.clone();
    assert!(name(ship) != name(other) && name(ship).contains("NS "));
    let name = "The Old Guard".to_owned();
    g.apply(PLAYER, Command::RenameUnit { unit: u, name })
        .unwrap();
    assert_eq!(g.unit(u).unwrap().name, "The Old Guard");
    g.apply(PLAYER, Command::DropDesign { at }).unwrap();
    assert!(g.can_raise(PLAYER, 0, at, None).is_err());
}

#[test]
fn a_division_is_raised_and_moves_as_one() {
    let (mut g, _) = setup();
    let (infantry, tanks) = (unit(&g, "infantry"), unit(&g, "tanks"));
    let preset = Preset {
        name: "Test Division".into(),
        units: vec![(infantry, 3), (tanks, 1)],
    };
    let at = g.nations[0].presets.len();
    g.apply(PLAYER, Command::SavePreset { at, preset }).unwrap();
    let mixed = Preset {
        name: "Mixed".into(),
        units: vec![(infantry, 1), (unit(&g, "fighter"), 1)],
    };
    let at_end = at + 1;
    let refused = g.apply(
        PLAYER,
        Command::SavePreset {
            at: at_end,
            preset: mixed,
        },
    );
    assert!(refused.is_err());
    let before = g.nations[0].money;
    g.apply(
        PLAYER,
        Command::RaiseDivision {
            city: 0,
            preset: at,
        },
    )
    .unwrap();
    let full: f64 = 3.0 * g.content.units[infantry].cost + g.content.units[tanks].cost;
    assert!((before - g.nations[0].money - full * 0.9).abs() < 1.0);
    days(&mut g, 60);
    assert_eq!(g.units.len(), 4);
    let id = g.units[0].group.unwrap();
    assert!(g.units.iter().all(|u| u.group == Some(id)));
    let name = format!("1st {} Test Division", g.cities[0].name);
    assert_eq!(g.division(id).unwrap().name, name);
    // Ungrouping splits it into companies.
    let units: Vec<u32> = g.units.iter().map(|u| u.id).collect();
    g.apply(PLAYER, Command::Group { units, on: false })
        .unwrap();
    days(&mut g, 1);
    assert!(g.divisions.is_empty());
}

#[test]
fn helicopters_use_small_decks_and_fighters_do_not() {
    let (mut g, _) = setup();
    use dl_sim::units::{Host, Order};
    let (cell, sea) = (g.cities[0].cell, 0);
    let ship = g.add_unit(PLAYER, 0, unit(&g, "frigate"), sea);
    let rotor = g.add_unit(PLAYER, 0, unit(&g, "naval_helicopter"), cell);
    let jet = g.add_unit(PLAYER, 0, unit(&g, "fighter"), cell);
    let refused = format!(
        "Only helicopters can land on {}",
        g.unit(ship).unwrap().name
    );
    let mut land_on = |id: u32| {
        let order = Order::Base(Host::Unit(ship));
        let units = vec![id];
        g.apply(
            PLAYER,
            Command::Order {
                units,
                order,
                at: None,
            },
        )
    };
    assert_eq!(land_on(jet).unwrap_err(), refused);
    land_on(rotor).unwrap();
}

#[test]
fn a_later_year_starts_with_what_is_usual_then() {
    let (mut g, _) = setup();
    g.begin_in(25);
    let s = g.science(PLAYER);
    assert!(s.known[tech(&g, "stealth")] && !s.known[tech(&g, "supercruise")]);
    assert!(s.bonus(Bonus::Research) > 1.0);
    assert_eq!(g.year(), 25);
    let strike = g.standard(PLAYER, unit(&g, "destroyer"));
    assert_eq!(strike.weapons.len(), 6);
}
