//! Whole-game checks that run against the real data files.

use dl_sim::content::{Role, installed_mods, switch_mod};
use dl_sim::game::{NOBODY, PLAYER, Place};
use dl_sim::province::{Growth, Plan};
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
    g.apply(
        PLAYER,
        Command::FoundCity {
            cell: spots[0],
            at: None,
        },
    )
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
            at: None,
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
        if g.apply(
            PLAYER,
            Command::FoundCity {
                cell: target,
                at: None,
            },
        )
        .is_ok()
        {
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
    // As far away as it can be, so that it gets land of its own.
    let cell = (0..g.owner.len() as u32)
        .filter(|&c| g.can_found(PLAYER, c).is_ok())
        .max_by_key(|&c| (g.world.grid.dist(home, c) * 10.0) as u32)
        .unwrap();
    g.apply(PLAYER, Command::FoundCity { cell, at: None })
        .unwrap();
    let b = g.cities.len() as u32 - 1;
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
        g.apply(
            PLAYER,
            Command::FoundCity {
                cell: u32::MAX,
                at: None
            }
        )
        .is_err()
    );
}

/// A copy of the game's data with one of the sample mods switched on.
fn with_mod(name: &str) -> Content {
    let dir = std::env::temp_dir().join(format!("dottedlines-{name}-{}", std::process::id()));
    for folder in ["data".to_owned(), format!("mods/{name}")] {
        std::fs::create_dir_all(dir.join(&folder)).unwrap();
        for f in std::fs::read_dir(root().join(&folder)).unwrap().flatten() {
            if f.path().is_file() {
                std::fs::copy(f.path(), dir.join(&folder).join(f.file_name())).unwrap();
            }
        }
    }
    let found = installed_mods(&dir);
    assert!(found.len() == 1 && !found[0].enabled && !found[0].description.is_empty());
    switch_mod(&found[0].folder, true).unwrap();
    assert_eq!(installed_mods(&dir)[0].name, found[0].name);
    let content = Content::load(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    content.unwrap()
}

#[test]
fn the_trade_mod_changes_ships() {
    let plain = Content::load(&root()).unwrap();
    let modded = with_mod("swift-seas");
    assert!(modded.vehicles[0].speed_kmh > plain.vehicles[0].speed_kmh);
    assert_eq!(modded.vehicles[0].capacity, plain.vehicles[0].capacity);
    assert_eq!(modded.goods.len(), plain.goods.len() + 1);
}

#[test]
fn the_war_mod_adds_units_that_work() {
    let content = with_mod("coastal-war");
    let unit = |id: &str| content.units.iter().find(|u| u.id == id).unwrap();
    assert!(unit("quiet_submarine").signature < unit("submarine").signature);
    assert_eq!(unit("quiet_submarine").weapons, unit("submarine").weapons);
    let battery = unit("coastal_battery");
    assert_eq!(content.buildings[battery.from].id, "coast_guard");
    let world = World::generate(&spec(Shape::Globe { size: 64 }, 7), &content);
    let mut g = Game::new(content, world, 7, 1);
    g.start_skirmish().unwrap();
    let count = |g: &Game, id: &str| {
        let mine = g.units.iter().filter(|u| u.owner == 0);
        mine.filter(|u| g.kind_of(u).id == id).count()
    };
    assert_eq!((count(&g, "coastal_battery"), count(&g, "silo")), (2, 0));
    for _ in 0..24 * 5 {
        g.step();
    }
}

fn kind(g: &Game, id: &str) -> usize {
    g.content.buildings.iter().position(|b| b.id == id).unwrap()
}

#[test]
fn small_islands_hold_cities_and_bases() {
    let mut g = game(5, 0);
    let w = &g.world;
    let small = (0..w.region.len() as u32)
        .filter(|&c| !w.is_water(c) && w.region_size[w.region[c as usize] as usize] <= 3)
        .collect::<Vec<_>>();
    assert!(small.len() > 10, "only {} island cells", small.len());

    // A forward base claims an island nobody owns.
    g.nations[0].money = 1e6;
    let city = found(&mut g);
    let fob = kind(&g, "fob");
    let near = |c: &&u32| g.building_site(PLAYER, city, fob, Some(**c)).is_ok();
    let island = *small.iter().find(near).expect("an island in reach");
    let build = Command::Build {
        city,
        kind: fob,
        cell: Some(island),
        at: None,
    };
    g.apply(PLAYER, build).unwrap();
    days(&mut g, 40);
    assert_eq!(g.owner[island as usize], PLAYER);
    g.apply(
        PLAYER,
        Command::FoundCity {
            cell: island,
            at: None,
        },
    )
    .unwrap();
}

#[test]
fn mines_and_rigs_work_their_deposits() {
    let mut g = game(3, 0);
    g.nations[0].money = 1e6;
    let city = found(&mut g);
    let rig = kind(&g, "oil_rig");
    let offshore = g.content.techs.iter().position(|t| t.id == "offshore");
    let locked = g.building_site(PLAYER, city, rig, None).unwrap_err();
    assert_eq!(locked, "It needs offshore drilling first");
    g.learn(PLAYER, offshore.unwrap());
    let w = &g.world;
    let wet = |c: &u32| w.deposit[*c as usize] != 255 && w.is_water(*c);
    let all = 0..g.owner.len() as u32;
    let fits = |c: &u32| g.building_site(PLAYER, city, rig, Some(*c)).is_ok();
    let spot = all.clone().filter(wet).find(fits).expect("oil at sea");
    let good = w.deposit[spot as usize] as usize;
    let dry = all
        .clone()
        .find(|c| w.is_water(*c) && w.deposit[*c as usize] == 255);
    assert!(g.building_site(PLAYER, city, rig, dry).is_err(), "no oil");
    days(&mut g, 2);
    let before = g.cities[0].made[good];
    g.add_building(city, rig, spot, 2, 1);
    days(&mut g, 1);
    assert!(g.cities[0].made[good] > before + 3.0);
    let twice = g.building_site(PLAYER, city, rig, Some(spot));
    assert!(twice.is_err(), "one rig on a deposit");
}

#[test]
fn roads_reach_anywhere_and_grow_into_railways() {
    let mut g = game(3, 0);
    g.nations[0].money = 1e6;
    g.nations[0].auto_roads = false;
    let city = found(&mut g);
    let from = g.cities[city as usize].cell;
    let far = |c: &u32| g.world.grid.dist(from, *c);
    let own = (0..g.owner.len() as u32).filter(|&c| g.owner[c as usize] == PLAYER);
    let to = own
        .filter(|&c| g.plan_road(PLAYER, from, c, 0).is_ok())
        .max_by(|a, b| far(a).total_cmp(&far(b)))
        .unwrap();
    let road = Command::BuildRoad {
        from,
        to,
        ends: [None; 2],
        level: 0,
    };
    g.apply(PLAYER, road.clone()).unwrap();
    assert!(g.apply(PLAYER, road).is_err(), "it is there already");
    assert!(g.road_at(to).is_none(), "not finished yet");
    days(&mut g, 40);
    assert_eq!(g.road_at(to).unwrap().pace, 0.7);
    let id = g.tracks[0].id;
    // Straight to the best one.
    g.apply(PLAYER, Command::UpgradeRoad { id, to: 2 }).unwrap();
    days(&mut g, 60);
    assert_eq!(g.road_at(to).unwrap().name, "Railway");
    assert!(g.apply(PLAYER, Command::UpgradeRoad { id, to: 1 }).is_err());
    g.apply(PLAYER, Command::RemoveRoad { id }).unwrap();
    assert!(g.road_at(to).is_none());
}

#[test]
fn a_province_runs_itself_within_its_budget() {
    let mut g = game(3, 0);
    g.nations[0].money = 1e6;
    let city = found(&mut g);
    let plan = Plan {
        harvest: true,
        expand: true,
        cells: 90,
        upgrade: Growth::Need,
        budget: 3000.0,
        ..Plan::default()
    };
    let before = g.nations[0].cells;
    g.apply(PLAYER, Command::SetPlan { city, plan }).unwrap();
    days(&mut g, 29);
    assert!(g.cities[city as usize].spent > 0.0);
    assert!(g.cities[city as usize].spent <= 3001.0);
    days(&mut g, 400);
    assert!(g.nations[0].cells > before);
    let c = &g.cities[city as usize];
    let digs = |b: &&dl_sim::game::Building| g.content.buildings[b.kind].harvest > 0.0;
    assert!(c.buildings.iter().any(|b| digs(&b)), "{}", c.doing);
    // On land a mine gets its road, and gives more for it.
    let mine = c.buildings.iter().filter(digs);
    let mut mine = mine.filter(|b| b.size > 0 && !g.world.is_water(b.cell));
    if let Some(m) = mine.next() {
        assert!(g.road_at(m.cell).is_some());
    }
    assert!(g.nations[0].cells <= 100);
}

#[test]
fn two_cities_can_share_a_province() {
    let mut g = game(3, 0);
    g.nations[0].money = 1e6;
    let first = found(&mut g);
    let near = |g: &Game, c: u32| g.km_between(g.cities[0].pos, g.world.grid.pos[c as usize]);
    for target in g.world.grid.within(g.cities[0].cell, 9) {
        let budget = 2000.0;
        let _ = g.apply(PLAYER, Command::Expand { target, budget });
        days(&mut g, 1);
    }
    days(&mut g, 30);
    let cell = (0..g.owner.len() as u32)
        .filter(|&c| g.can_found(PLAYER, c).is_ok())
        .min_by(|&a, &b| near(&g, a).total_cmp(&near(&g, b)))
        .unwrap();
    g.apply(PLAYER, Command::FoundCity { cell, at: None })
        .unwrap();
    assert_eq!(g.province_cities(first), [0, 1]);
    // Split from its seat, the other one keeps its own.
    let city = first;
    g.apply(PLAYER, Command::SplitProvince { city }).unwrap();
    assert_eq!((g.cities[0].seat, g.cities[1].seat), (0, 1));
    assert!(g.apply(PLAYER, Command::SplitProvince { city }).is_err());
    let with = 1;
    g.apply(PLAYER, Command::ShareProvince { city, with })
        .unwrap();
    assert_eq!(g.province_cities(1), [1, 0]);
}

/// Borders drawn over a city bring it into the province, up to the limit.
#[test]
fn drawn_borders_take_cities_along() {
    let mut g = game(8, 5);
    g.nations[0].money = 1e7;
    let first = found(&mut g);
    for target in g.world.grid.within(g.cities[0].cell, 9) {
        let budget = 2000.0;
        let _ = g.apply(PLAYER, Command::Expand { target, budget });
        days(&mut g, 1);
    }
    days(&mut g, 60);
    let most = g.content.rules.province.cities as usize;
    while g.cities.iter().filter(|c| c.owner == PLAYER).count() < most + 2 {
        neighbour(&mut g);
    }
    let mine: Vec<u32> = (0..g.cities.len() as u32)
        .filter(|&c| g.cities[c as usize].owner == PLAYER)
        .collect();
    for &city in &mine {
        assert!(g.province_cities(g.cities[city as usize].seat).len() <= most);
        let _ = g.apply(PLAYER, Command::SplitProvince { city });
        let c = &g.cities[city as usize];
        assert_eq!(
            g.province[c.cell as usize], city,
            "it stands on its own land"
        );
    }
    let paint = |g: &mut Game, c: u32| {
        let cells = vec![g.cities[c as usize].cell];
        g.apply(PLAYER, Command::Paint { city: first, cells })
    };
    for &c in &mine[1..most] {
        paint(&mut g, c).unwrap();
        assert_eq!(g.cities[c as usize].seat, first);
    }
    assert!(paint(&mut g, mine[most]).is_err());
    assert_ne!(g.cities[mine[most] as usize].seat, first);
    assert_eq!(g.province_cities(first).len(), most);
}

/// A second city as close to the first as the rules allow.
fn neighbour(g: &mut Game) -> u32 {
    let home = g.cities[0].cell;
    let grid = &g.world.grid;
    let cell = (0..g.owner.len() as u32)
        .filter(|&c| g.can_found(PLAYER, c).is_ok())
        .min_by(|&a, &b| grid.dist(home, a).total_cmp(&grid.dist(home, b)))
        .unwrap();
    g.apply(PLAYER, Command::FoundCity { cell, at: None })
        .unwrap();
    g.cities.len() as u32 - 1
}

#[test]
fn big_neighbours_become_one_city() {
    let mut g = game(3, 2);
    g.nations[0].money = 1e6;
    let first = found(&mut g);
    build_port(&mut g, first);
    let next = neighbour(&mut g);
    let far = g
        .world
        .grid
        .dist(g.cities[0].cell, g.cities[next as usize].cell);
    assert!(far < 1.6, "{far} cells apart");
    let merge = Command::Merge {
        city: first,
        into: next,
    };
    assert!(g.apply(PLAYER, merge.clone()).is_err(), "still villages");
    days(&mut g, 40);
    // Rivals may have founded cities since, so they are found by their names.
    let id = |g: &Game, name: &str| g.cities.iter().position(|c| c.name == name);
    let names: Vec<String> = g.cities.iter().map(|c| c.name.clone()).collect();
    for c in [first, next] {
        g.cities[c as usize].buildings[0].size = 4;
        g.cities[c as usize].buildings[0].work.clear();
    }
    let people = g.cities[0].population + g.cities[next as usize].population;
    g.apply(PLAYER, merge).unwrap();
    assert_eq!(g.cities.len(), names.len() - 1);
    assert_eq!(id(&g, &names[0]), None);
    let one = id(&g, &names[next as usize]).unwrap();
    let c = &g.cities[one];
    assert!((c.population - people).abs() < 1e-6);
    assert_eq!(c.buildings[0].size, 8);
    assert!(c.port(&g.content).is_some(), "the port came along");
    for (i, c) in g.cities.iter().enumerate() {
        assert_eq!(g.province[c.cell as usize], i as u32);
        assert!((c.seat as usize) < g.cities.len());
    }
    assert!(g.lanes.iter().all(|l| l.a != l.b));
    days(&mut g, 60);
}

#[test]
fn ports_stand_where_water_meets_land() {
    let mut g = game(3, 5);
    g.nations[0].money = 1e6;
    let first = found(&mut g);
    build_port(&mut g, first);
    days(&mut g, 400);
    let grid = &g.world.grid;
    let mut seen = 0;
    for c in &g.cities {
        for b in c
            .buildings
            .iter()
            .filter(|b| g.content.buildings[b.kind].water > 0)
        {
            seen += 1;
            let sea = g.world.sea_at(b.cell).expect("on a coast");
            assert!(g.world.region_size[sea as usize] >= g.content.buildings[b.kind].water);
            // Close to the edge between its cell and a wet one.
            let near = |&n: &u32| {
                let gap = b.pos.distance(grid.pos[n as usize]) / grid.spacing;
                g.world.is_water(n) && gap < 0.98
            };
            assert!(grid.near(b.cell).any(|n| near(&n)), "{} is inland", c.name);
        }
    }
    assert!(seen > 2, "only {seen} harbours");
}

#[test]
fn provinces_turn_roads_into_highways() {
    let mut g = game(3, 0);
    g.nations[0].money = 1e6;
    let first = found(&mut g);
    neighbour(&mut g);
    g.nations[0].auto_roads = true;
    days(&mut g, 60);
    assert_eq!(g.lanes[0].level, 0);
    g.nations[0].auto_roads = false;
    g.cities[0].buildings[0].size = 5;
    g.cities[1].buildings[0].size = 5;
    let plan = dl_sim::province::Plan {
        upgrade: dl_sim::province::Growth::Need,
        budget: 50_000.0,
        ..g.cities[0].plan
    };
    let city = first;
    g.apply(PLAYER, Command::SetPlan { city, plan }).unwrap();
    days(&mut g, 200);
    assert_eq!(g.lanes[0].level, 2, "{}", g.cities[0].doing);
}
