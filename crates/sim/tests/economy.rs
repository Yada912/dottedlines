//! Ports, roads, flights, buying power and what war does to trade.

use dl_sim::content::{Mode, Role};
use dl_sim::game::{City, PLAYER, Place};
use dl_sim::worldgen::MapSpec;
use dl_sim::{Command, Content, Game, Shape, World};
use std::path::Path;

/// Two nations side by side with a city each, on one stretch of land.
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
    let mut g = Game::new(content, world, 3, 1);
    g.content.skies.clear();
    g.skies.clear();
    let coast: Vec<u32> = (0..g.owner.len() as u32)
        .filter(|&c| g.world.is_coast(c) && g.can_start(c).is_ok() && g.world.lat(c).abs() < 45.0)
        .collect();
    let pairs = coast
        .iter()
        .flat_map(|&a| coast.iter().map(move |&b| (a, b)));
    let w = &g.world;
    let (a, b) = { pairs }
        .find(|&(a, b)| {
            w.region[a as usize] == w.region[b as usize]
                && (7.0..9.0).contains(&w.grid.dist(a, b))
                && w.sea_at(a) == w.sea_at(b)
                && w.region_size[w.sea_at(a).unwrap() as usize] > 500
        })
        .unwrap();
    for (nation, cell) in [(0u8, a), (1, b)] {
        g.nations[nation as usize].money = 1e7;
        g.nations[0].ai = true;
        g.apply(nation, Command::Start { cell }).unwrap();
        g.nations[0].ai = false;
        g.nations[nation as usize].auto_roads = false;
        g.apply(nation, Command::FoundCity { cell, at: None })
            .unwrap();
    }
    // Everything between the two belongs to the nearer one.
    for c in 0..g.owner.len() as u32 {
        let d = [a, b].map(|x| g.world.grid.dist(x, c));
        if !g.world.is_water(c) && d[0].min(d[1]) < 40.0 {
            g.owner[c as usize] = (d[1] < d[0]) as u8;
        }
    }
    g.nations[1].ai = false;
    g
}

fn build(g: &mut Game, city: usize, role: Role, size: u8) {
    let kind = g.content.buildings.iter().position(|k| k.role == role);
    let kind = kind.unwrap();
    // Built the usual way, so that routes and vehicles come with it.
    let nation = g.cities[city].owner;
    let command = Command::Build {
        city: city as u32,
        kind,
        cell: None,
        at: None,
    };
    g.apply(nation, command).unwrap();
    let has = |c: &City| c.building(kind).map_or(0, |b| b.size);
    for level in 1..=size {
        while has(&g.cities[city]) < level {
            for b in &mut g.cities[city].buildings {
                for w in &mut b.work {
                    w.done = w.days;
                }
            }
            day(g);
        }
        if level < size {
            let slot = g.cities[city].buildings.iter().position(|b| b.kind == kind);
            let command = Command::Upgrade {
                city: city as u32,
                slot: slot.unwrap(),
                upgrade: dl_sim::game::Upgrade::Size,
            };
            g.apply(nation, command).unwrap();
        }
    }
}

fn day(g: &mut Game) {
    for _ in 0..24 {
        g.step();
    }
}

#[test]
fn bigger_ports_get_bigger_ships_that_need_big_ports() {
    let mut g = setup();
    build(&mut g, 0, Role::Port, 3);
    build(&mut g, 1, Role::Port, 1);
    let id = |g: &Game, id: &str| g.content.vehicles.iter().position(|v| v.id == id).unwrap();
    let bulk = id(&g, "bulk_carrier");
    let count = |g: &Game, home: u32| {
        let of = |v: &&dl_sim::game::Vehicle| v.kind == bulk && v.home == home;
        g.vehicles.iter().filter(of).count()
    };
    assert_eq!((count(&g, 0), count(&g, 1)), (2, 0));
    for _ in 0..60 {
        day(&mut g);
        for v in g.vehicles.iter().filter(|v| v.kind == bulk) {
            assert!(!matches!(v.place, Place::Moving { to: 1, .. }), "too big");
        }
    }
    let small = g.vehicles.iter().filter(|v| v.home == 0 && v.kind != bulk);
    assert!(small.map(|v| v.earned).sum::<f64>() > 0.0);
}

#[test]
fn war_cuts_trade_deeper_with_time_and_losses() {
    let mut g = setup();
    assert_eq!(g.war_cut(0, 1), 0.0);
    g.apply(PLAYER, Command::DeclareWar { nation: 1 }).unwrap();
    let first = g.war_cut(0, 1);
    assert!((first - 0.5).abs() < 0.01);
    for _ in 0..90 {
        day(&mut g);
    }
    let later = g.war_cut(0, 1);
    g.wars[0].lost = 20;
    let bloody = g.war_cut(0, 1);
    assert!(first < later && later < bloody && bloody < 1.0);
}

#[test]
fn airliners_carry_people_who_spend_money() {
    let mut g = setup();
    // Far enough apart for a flight, and big enough to fill it.
    for c in &mut g.cities {
        c.population = 200.0;
        c.buildings[0].size = 6;
    }
    build(&mut g, 0, Role::Airport, 1);
    build(&mut g, 1, Role::Airport, 1);
    assert!(g.lanes.iter().any(|l| l.mode == Mode::Air));
    let mut most = 0.0f64;
    for _ in 0..40 {
        day(&mut g);
        most = most.max(g.nations[0].this_month.flights);
    }
    assert!(most > 0.0, "flights should earn money");
    assert!(g.cities.iter().all(|c| c.visitors > 0.0));
    // War closes the skies between the two.
    g.apply(PLAYER, Command::DeclareWar { nation: 1 }).unwrap();
    for _ in 0..5 {
        day(&mut g);
    }
    let up = |v: &&dl_sim::game::Vehicle| {
        g.content.vehicles[v.kind].mode == Mode::Air && matches!(v.place, Place::Moving { .. })
    };
    assert_eq!(g.vehicles.iter().filter(up).count(), 0);
}

#[test]
fn a_road_across_the_border_carries_trade() {
    let mut g = setup();
    let [from, to] = [0, 1].map(|c: usize| g.cities[c].cell);
    let road = Command::BuildRoad {
        from,
        to,
        ends: [None; 2],
        level: 0,
    };
    g.apply(PLAYER, road).unwrap();
    let lane = g.lanes.iter().find(|l| l.mode == Mode::Road).unwrap();
    assert_eq!((lane.a, lane.b), (0, 1));
    g.cities[0].stock[1] = 200.0;
    g.cities[1].stock[1] = 0.0;
    let mut paid = 0.0f64;
    for _ in 0..90 {
        day(&mut g);
        paid = paid.max(g.nations[1].this_month.tariffs);
    }
    assert!(paid > 0.0, "the other nation should collect tariffs");
}

#[test]
fn work_and_low_taxes_let_people_buy_more() {
    let g = setup();
    let mut c = g.cities[0].clone();
    c.population = 150.0;
    let power = |c: &City| dl_sim::market::total(&g.power_parts(c));
    let idle = power(&c);
    let factory = g
        .content
        .buildings
        .iter()
        .position(|k| k.role == Role::Industry);
    let mut b = c.buildings[0].clone();
    b.kind = factory.unwrap();
    b.size = 4;
    c.buildings.push(b);
    let busy = power(&c);
    c.tax = 0.5;
    assert!(busy > idle + 0.05 && power(&c) < busy - 0.1);
}

#[test]
fn size_and_facilities_are_improved_at_the_same_time() {
    use dl_sim::game::Upgrade;
    let mut g = setup();
    build(&mut g, 0, Role::Port, 1);
    let slot = |g: &Game| {
        let port = |b: &dl_sim::game::Building| g.content.buildings[b.kind].role == Role::Port;
        g.cities[0].buildings.iter().position(port).unwrap()
    };
    let slot = slot(&g);
    g.nations[0].money = 1e6;
    let up = |upgrade| Command::Upgrade {
        city: 0,
        slot,
        upgrade,
    };
    g.apply(0, up(Upgrade::Size)).unwrap();
    g.apply(0, up(Upgrade::Facilities)).unwrap();
    assert!(g.apply(0, up(Upgrade::Size)).is_err());
    let b = &g.cities[0].buildings[slot];
    assert_eq!(b.work.len(), 2);
    let days = b.work.iter().map(|w| w.days).fold(0.0, f64::max) as u32;
    for _ in 0..days + 2 {
        day(&mut g);
    }
    let b = &g.cities[0].buildings[slot];
    assert_eq!((b.size, b.facilities), (2, 2));
}

#[test]
fn a_web_of_roads_beats_a_single_line() {
    let mut g = setup();
    let roads = |g: &Game| {
        g.lanes
            .iter()
            .filter(|l| l.mode == dl_sim::content::Mode::Road)
            .count()
    };
    let ours = |g: &Game| g.cities.iter().filter(|c| c.owner == 0).count();
    // Fill the land with cities, and let the nation join them.
    for c in 0..g.owner.len() as u32 {
        g.nations[0].money = 1e6;
        if ours(&g) < 7 && g.owner[c as usize] == 0 && !g.world.is_water(c) {
            let city = Command::FoundCity { cell: c, at: None };
            let _ = g.apply(0, city);
        }
    }
    let n = ours(&g);
    assert!(n >= 4, "{n} cities");
    let auto = Command::AutoRoads { on: true };
    g.apply(0, auto).unwrap();
    for _ in 0..500 {
        g.nations[0].money = 1e6;
        for c in &mut g.cities {
            c.population = 60.0;
        }
        day(&mut g);
    }
    assert!(roads(&g) >= n, "{} roads for {n} cities", roads(&g));
    let on_loop = g.cities.iter().filter(|c| c.looped).count();
    assert!(on_loop >= 3, "{on_loop} cities on a loop");
    let best = g.cities.iter().map(|c| c.linked).fold(0.0, f64::max);
    assert!(best > 0.4, "{best}");
}
