//! Whole-game checks that run against the real data files.

use dl_sim::content::Role;
use dl_sim::game::{NOBODY, PLAYER, Place};
use dl_sim::worldgen::MapSpec;
use dl_sim::{Command, Content, Game, Shape, World};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn spec(shape: Shape, seed: u64) -> MapSpec {
    MapSpec {
        name: "Test".into(),
        shape,
        cell_km: 70.0,
        seed,
        land: 0.36,
        lon_range: [-180.0, 180.0],
        lat_range: match shape {
            Shape::Globe { .. } => [-90.0, 90.0],
            Shape::Flat { .. } => [-60.0, 60.0],
        },
        heights: None,
        straits: Vec::new(),
    }
}

fn game(seed: u64, rivals: usize) -> Game {
    let content = Content::load(&root()).unwrap();
    let world = World::generate(&spec(Shape::Globe { size: 32 }, seed), &content);
    let mut g = Game::new(content, world, seed, rivals);
    let cell = g.suggest_start().unwrap();
    g.apply(PLAYER, Command::Start { cell }).unwrap();
    g
}

fn days(g: &mut Game, n: u64) {
    for _ in 0..n * 24 {
        g.step();
    }
}

/// Founds a city on the first cell that allows it, coast first.
fn found(g: &mut Game) -> u32 {
    let cells = 0..g.owner.len() as u32;
    let mut spots: Vec<u32> = cells.filter(|&c| g.can_found(PLAYER, c).is_ok()).collect();
    spots.sort_by_key(|&c| !g.world.is_coast(c));
    g.apply(PLAYER, Command::FoundCity { cell: spots[0] })
        .unwrap();
    g.cities.len() as u32 - 1
}

fn build_port(g: &mut Game, city: u32) {
    let kind = g.content.building(Role::Port);
    g.apply(
        PLAYER,
        Command::Build {
            city,
            kind,
            cell: None,
        },
    )
    .unwrap();
}

#[test]
fn worlds_have_the_land_we_asked_for() {
    let content = Content::load(&root()).unwrap();
    let flat = Shape::Flat {
        width: 120,
        height: 80,
    };
    for shape in [Shape::Globe { size: 32 }, flat] {
        for seed in 0..4 {
            let w = World::generate(&spec(shape, seed), &content);
            let land = (0..w.grid.len() as u32).filter(|&c| !w.is_water(c));
            let share = land.count() as f32 / w.grid.len() as f32;
            assert!((0.33..0.42).contains(&share), "{shape:?} {seed}: {share}");
        }
    }
}

#[test]
fn every_map_file_loads_and_its_straits_are_open() {
    let content = Content::load(&root()).unwrap();
    for m in &content.maps {
        let w = World::generate(&m.spec(1).unwrap(), &content);
        assert!(w.grid.len() > 400, "{}", m.name);
        if m.name != "Earth" {
            continue;
        }
        let sea = |lon: f32, lat: f32| {
            let c = w.grid.at_uv(lon / 360.0 + 0.5, 0.5 - lat / 180.0);
            assert!(w.is_water(c), "{lon} {lat} should be sea");
            w.region[c as usize]
        };
        let atlantic = sea(-30.0, 30.0);
        assert_eq!(atlantic, sea(18.0, 35.0), "Mediterranean");
        assert_eq!(atlantic, sea(34.0, 43.0), "Black Sea");
        assert_eq!(atlantic, sea(38.0, 20.0), "Red Sea");
        assert_eq!(atlantic, sea(52.0, 27.0), "Persian Gulf");
        assert_eq!(atlantic, sea(19.0, 56.0), "Baltic");
    }
}

#[test]
fn the_same_commands_give_the_same_game() {
    let run = || {
        let mut g = game(3, 4);
        found(&mut g);
        days(&mut g, 200);
        g.to_bytes().unwrap()
    };
    assert!(run() == run());
}

#[test]
fn a_loaded_game_continues_exactly_like_the_original() {
    let mut a = game(4, 4);
    found(&mut a);
    days(&mut a, 150);
    let mut b = Game::from_bytes(&a.to_bytes().unwrap()).unwrap();
    days(&mut a, 60);
    days(&mut b, 60);
    assert!(a.to_bytes().unwrap() == b.to_bytes().unwrap());
    assert!(Game::from_bytes(b"something else").is_err());
}

#[test]
fn two_ports_trade_and_earn_money() {
    let mut g = game(5, 0);
    g.nations[0].money = 1e6;
    let first = found(&mut g);
    // Grow along the coast until there is room for another port.
    let second = loop {
        let home = g.cities[first as usize].cell;
        let free = g.world.grid.within(home, 60);
        let target = free
            .into_iter()
            .find(|&c| {
                g.owner[c as usize] == NOBODY
                    && g.world.is_coast(c)
                    && g.world.region[c as usize] == g.world.region[home as usize]
                    && g.world.grid.dist(home, c) > 7.0
            })
            .unwrap();
        let expand = Command::Expand {
            target,
            budget: 4000.0,
        };
        g.apply(PLAYER, expand).unwrap();
        days(&mut g, 60);
        if g.apply(PLAYER, Command::FoundCity { cell: target }).is_ok() {
            break g.cities.len() as u32 - 1;
        }
    };
    build_port(&mut g, first);
    build_port(&mut g, second);
    days(&mut g, 40);
    let lanes: Vec<_> = g.lanes.iter().filter(|l| l.via.is_empty()).collect();
    assert!(!lanes.is_empty());

    // One city has plenty of what the other lacks.
    g.cities[first as usize].stock[0] = 200.0;
    g.cities[second as usize].stock[0] = 0.0;
    let mut laden = false;
    for _ in 0..80 {
        days(&mut g, 1);
        laden |= g
            .vehicles
            .iter()
            .any(|v| v.cargo.is_some() && matches!(v.place, Place::Moving { .. }));
    }
    assert!(laden);
    assert!(g.payments.iter().any(|p| p.amount > 0.0));
    assert!(g.vehicles.iter().any(|v| v.earned > 0.0));
}

#[test]
fn expansion_claims_what_the_plan_promised() {
    let mut g = game(6, 0);
    let grid = &g.world.grid;
    let mine: Vec<u32> = (0..g.owner.len() as u32)
        .filter(|&c| g.owner[c as usize] == PLAYER)
        .collect();
    let free = |c: &u32| g.owner[*c as usize] == NOBODY && !g.world.is_water(*c);
    let target = grid.within(mine[0], 6).into_iter().rfind(free).unwrap();
    let plan = g.plan_expansion(PLAYER, target, 1000.0).unwrap();
    assert!(plan.cost <= 1000.0);
    assert!(plan.cells.contains(&target));
    let before = g.nations[0].cells;
    let expand = Command::Expand {
        target,
        budget: 1000.0,
    };
    g.apply(PLAYER, expand).unwrap();
    days(&mut g, 60);
    // Land gets dearer as the nation grows, so a few cells may be left out.
    let gained = g.nations[0].cells - before;
    assert!(g.owner[target as usize] == PLAYER);
    assert!(gained as usize <= plan.cells.len());
    assert!(gained as f32 > plan.cells.len() as f32 * 0.7);
}

#[test]
fn painted_cells_keep_their_province() {
    let mut g = game(7, 0);
    g.nations[0].money = 1e6;
    let a = found(&mut g);
    let home = g.cities[a as usize].cell;
    let target = (0..g.owner.len() as u32)
        .filter(|&c| g.owner[c as usize] == NOBODY && !g.world.is_water(c))
        .filter(|&c| g.world.region[c as usize] == g.world.region[home as usize])
        .min_by_key(|&c| (g.world.grid.dist(home, c) * 10.0) as u32)
        .unwrap();
    let expand = Command::Expand {
        target,
        budget: 2000.0,
    };
    g.apply(PLAYER, expand).unwrap();
    days(&mut g, 60);
    let b = found(&mut g);
    let cell = (0..g.owner.len() as u32)
        .find(|&c| g.province[c as usize] == b && c != g.cities[b as usize].cell)
        .unwrap();
    let paint = Command::Paint {
        city: a,
        cells: vec![cell],
    };
    g.apply(PLAYER, paint).unwrap();
    days(&mut g, 3);
    assert_eq!(g.province[cell as usize], a);
    g.apply(PLAYER, Command::ResetProvince { city: a }).unwrap();
    assert_eq!(g.province[cell as usize], b);
}

#[test]
fn a_route_can_be_moved_and_put_back() {
    let mut g = game(8, 5);
    g.nations[0].money = 1e6;
    let city = found(&mut g);
    build_port(&mut g, city);
    days(&mut g, 500);
    let lane = g
        .lanes
        .iter()
        .filter(|l| l.a == city || l.b == city)
        .find(|l| l.path.len() > 8 && g.world.is_water(l.path[4]))
        .expect("rivals have ports by now")
        .clone();
    let middle = lane.path[lane.path.len() / 2];
    let water = g.world.grid.within(middle, 3);
    let off = water
        .into_iter()
        .find(|c| {
            g.world.is_water(*c)
                && !lane.path.contains(c)
                && g.world.region[*c as usize] == g.world.region[lane.path[1] as usize]
        })
        .unwrap();
    let route = |via: Vec<u32>| Command::RouteVia { lane: lane.id, via };
    g.apply(PLAYER, route(vec![off])).unwrap();
    assert!(g.lane(lane.id).unwrap().path.contains(&off));
    let land = g.cities[city as usize].cell;
    assert!(g.apply(PLAYER, route(vec![land])).is_err());
    g.apply(PLAYER, route(vec![])).unwrap();
    let back = g.lane(lane.id).unwrap();
    assert_eq!(back.path.len(), lane.path.len());
}

#[test]
fn nations_can_only_order_their_own() {
    let mut g = game(9, 3);
    days(&mut g, 30);
    let theirs = g.cities.iter().position(|c| c.owner != PLAYER).unwrap() as u32;
    let tax = Command::SetTax {
        city: theirs,
        tax: 0.5,
    };
    assert!(g.apply(PLAYER, tax).is_err());
    assert!(
        g.apply(PLAYER, Command::FoundCity { cell: u32::MAX })
            .is_err()
    );
}

#[test]
fn the_sample_mod_changes_ships() {
    let dir = std::env::temp_dir().join(format!("dottedlines-mod-{}", std::process::id()));
    let copy = |from: &str, to: &str, swap: bool| {
        let to = dir.join(to);
        std::fs::create_dir_all(&to).unwrap();
        for f in std::fs::read_dir(root().join(from)).unwrap().flatten() {
            if f.path().is_file() {
                let mut text = std::fs::read_to_string(f.path()).unwrap();
                if swap {
                    text = text.replace("enabled = false", "enabled = true");
                }
                std::fs::write(to.join(f.file_name()), text).unwrap();
            }
        }
    };
    copy("data", "data", false);
    copy("mods/swift-seas", "mods/swift-seas", true);
    let plain = Content::load(&root()).unwrap();
    let modded = Content::load(&dir).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(modded.vehicles[0].speed_kmh > plain.vehicles[0].speed_kmh);
    assert_eq!(modded.vehicles[0].capacity, plain.vehicles[0].capacity);
    assert_eq!(modded.goods.len(), plain.goods.len() + 1);
}
