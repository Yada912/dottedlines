//! Units, detection, missiles, landings and conquest on the real data files.

use dl_sim::combat::ShotKind;
use dl_sim::content::Role;
use dl_sim::game::{NOBODY, PLAYER};
use dl_sim::policy::Defence;
use dl_sim::province::Plan;
use dl_sim::units::{Behaviour, Host, Mission, Movement, Order, Radar, Throttle, WhenLow};
use dl_sim::worldgen::MapSpec;
use dl_sim::{Command, Content, Game, Shape, World};
use std::path::Path;

/// Two nations with a city each. The rival never thinks for itself.
struct War {
    g: Game,
    home: u32,
    enemy: u32,
}

fn new_game(seed: u64) -> Game {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let content = Content::load(&root).unwrap();
    let spec = MapSpec {
        name: "Test".into(),
        shape: Shape::Globe { size: 32 },
        cell_km: 70.0,
        seed,
        land: 0.36,
        lon_range: [-180.0, 180.0],
        lat_range: [-90.0, 90.0],
        heights: None,
        straits: Vec::new(),
    };
    let world = World::generate(&spec, &content);
    let mut g = Game::new(content, world, seed, 1);
    // Always fair weather, which has tests of its own.
    g.content.skies.clear();
    g.skies.clear();
    g
}

/// Finds two coastal places on one landmass, `gap` cells apart.
fn setup(gap: f32) -> War {
    let mut g = new_game(3);
    g.nations[1].ai = false;
    let n = g.owner.len() as u32;
    let coast: Vec<u32> = (0..n)
        .filter(|&c| g.world.is_coast(c) && g.can_start(c).is_ok())
        .collect();
    let (a, b) = coast
        .iter()
        .flat_map(|&a| coast.iter().map(move |&b| (a, b)))
        .find(|&(a, b)| {
            let d = g.world.grid.dist(a, b);
            let w = &g.world;
            w.region[a as usize] == w.region[b as usize]
                && (gap..gap + 3.0).contains(&d)
                && w.sea_at(a) == w.sea_at(b)
                && w.region_size[w.sea_at(a).unwrap() as usize] > 500
        })
        .unwrap();
    for (nation, cell) in [(0u8, a), (1, b)] {
        // The rival is not placed automatically, so that the test chooses where.
        g.nations[nation as usize].money = 1e7;
        g.nations[0].ai = true;
        g.apply(nation, Command::Start { cell }).unwrap();
        g.nations[0].ai = false;
        g.apply(nation, Command::FoundCity { cell, at: None })
            .unwrap();
        let city = g.cities.len() - 1;
        for kind in 0..g.content.buildings.len() {
            let k = &g.content.buildings[kind];
            if k.role == Role::Military || k.role == Role::Port {
                g.add_building(city as u32, kind, cell, 4, 2);
            }
        }
    }
    War {
        g,
        home: a,
        enemy: b,
    }
}

impl War {
    fn put(&mut self, nation: u8, kind: &str, cell: u32) -> u32 {
        let kind = self.kind(kind);
        self.g.add_unit(nation, nation as u32, kind, cell)
    }
    fn kind(&self, id: &str) -> usize {
        self.g
            .content
            .units
            .iter()
            .position(|u| u.id == id)
            .unwrap()
    }
    fn order(&mut self, unit: u32, order: Order) {
        self.g
            .apply(
                PLAYER,
                Command::Order {
                    units: vec![unit],
                    order,
                    at: None,
                },
            )
            .unwrap();
    }
    fn plan(&mut self, nation: u8, unit: u32, plan: Behaviour) {
        self.g
            .apply(
                nation,
                Command::Behave {
                    units: vec![unit],
                    plan,
                },
            )
            .unwrap();
    }
    fn hours(&mut self, n: u32) {
        for _ in 0..n {
            self.g.step();
        }
    }
    fn fight(&mut self) {
        self.g
            .apply(PLAYER, Command::DeclareWar { nation: 1 })
            .unwrap();
    }
    fn land_near(&self, cell: u32, far: f32) -> u32 {
        let w = &self.g.world;
        let near = w.grid.within(cell, 14).into_iter();
        near.filter(|&c| !w.is_water(c) && w.region[c as usize] == w.region[cell as usize])
            .min_by_key(|&c| ((w.grid.dist(c, cell) - far).abs() * 100.0) as u32)
            .unwrap()
    }
}

#[test]
fn units_are_raised_trained_and_grouped() {
    let mut w = setup(9.0);
    let kind = w.kind("tanks");
    let before = w.g.nations[0].money;
    for _ in 0..2 {
        w.g.apply(
            PLAYER,
            Command::Raise {
                city: 0,
                kind,
                cell: None,
                at: None,
                full: false,
            },
        )
        .unwrap();
    }
    assert!(w.g.nations[0].money < before - 2000.0);
    w.hours(30 * 24);
    assert_eq!(w.g.units.len(), 2);
    let ids: Vec<u32> = w.g.units.iter().map(|u| u.id).collect();
    for tier in 1..=3 {
        for u in &mut w.g.units {
            u.xp = 0.0;
        }
        // Without experience money doesn't help.
        let early = w.g.apply(PLAYER, Command::Drill { units: ids.clone() });
        assert!(early.is_err());
        for u in &mut w.g.units {
            u.xp = 1e4;
        }
        w.g.apply(PLAYER, Command::Drill { units: ids.clone() })
            .unwrap();
        w.hours(70 * 24);
        assert!(w.g.units.iter().all(|u| u.tier == tier));
    }
    assert!(
        w.g.apply(PLAYER, Command::Drill { units: ids.clone() })
            .is_err()
    );
    w.g.apply(
        PLAYER,
        Command::Group {
            units: ids.clone(),
            on: true,
        },
    )
    .unwrap();
    assert!(w.g.units[0].group.is_some());
    assert_eq!(w.g.units[0].group, w.g.units[1].group);
    assert!(w.g.apply(1, Command::Disband { units: ids }).is_err());
}

#[test]
fn rough_ground_is_slower_and_peace_closes_borders() {
    let mut w = setup(9.0);
    let u = w.put(0, "tanks", w.home);
    let unit = w.g.unit(u).unwrap();
    let pace = |id: &str| {
        let t = w.g.content.terrain.iter().position(|t| t.id == id).unwrap();
        let c = (0..w.g.owner.len())
            .find(|&c| w.g.world.terrain[c] as usize == t && w.g.owner[c] == NOBODY);
        c.map(|c| w.g.pace(unit, c as u32).unwrap())
    };
    assert!(pace("mountain").unwrap() > 2.0 * pace("grassland").unwrap());
    let sea = (0..w.g.owner.len() as u32)
        .find(|&c| w.g.world.is_water(c))
        .unwrap();
    assert!(w.g.pace(unit, sea).is_none());
    let order = Order::Move(w.enemy);
    let go = Command::Order {
        units: vec![u],
        order,
        at: None,
    };
    assert!(w.g.apply(PLAYER, go.clone()).is_err());
    w.fight();
    w.g.apply(PLAYER, go).unwrap();
}

#[test]
fn fog_radar_listening_and_jamming() {
    let mut w = setup(9.0);
    let quiet = Behaviour {
        initiative: false,
        ..Behaviour::default()
    };
    // An aircraft about 210 km from a radar with a reach of 480 km.
    let radar = w.put(0, "radar_station", w.home);
    let spot = w.land_near(w.home, 5.0);
    let plane = w.put(1, "bomber", spot);
    let i = w.g.units.iter().position(|u| u.id == plane).unwrap();
    w.g.units[i].based = None;
    w.g.units[i].order = Order::Patrol(spot);
    w.plan(
        1,
        plane,
        Behaviour {
            radar: Radar::Off,
            ..quiet
        },
    );
    w.fight();
    let sees = |w: &War| {
        w.g.contacts[0]
            .iter()
            .any(|c| c.unit == plane && c.seen == w.g.step)
    };
    w.g.step_part();
    assert!(sees(&w), "radar sees the bomber");
    w.plan(
        0,
        radar,
        Behaviour {
            radar: Radar::Off,
            ..quiet
        },
    );
    w.g.step_part();
    assert!(!sees(&w), "without radar it is out of sight");
    assert!(
        w.g.contacts[0].iter().any(|c| c.unit == plane),
        "but not forgotten yet"
    );

    // The switched-on radar gives itself away to a distant listener.
    w.plan(
        0,
        radar,
        Behaviour {
            radar: Radar::On,
            ..quiet
        },
    );
    let far = w.land_near(w.home, 5.5);
    w.put(1, "jammer_company", far);
    w.g.step_part();
    let heard = w.g.contacts[1].iter().find(|c| c.unit == radar).unwrap();
    assert!(heard.error > 0.0 && heard.kind.is_none());

    let clear = w.g.clear_air(0, w.g.unit(plane).unwrap().pos);
    assert!(clear < 0.5, "the jammer blinds radar near it: {clear}");
}

#[test]
fn troops_board_a_ship_and_land() {
    let mut w = setup(9.0);
    let ship = w.put(0, "landing_ship", w.home);
    let troops = w.put(0, "marines", w.home);
    let army = w.put(0, "infantry", w.home);
    w.order(troops, Order::Board(ship));
    w.order(army, Order::Board(ship));
    w.hours(12);
    assert_eq!(w.g.unit(troops).unwrap().aboard, Some(ship));
    assert!(
        w.g.apply(
            PLAYER,
            Command::Order {
                units: vec![ship],
                order: Order::Land(w.enemy),
                at: None
            }
        )
        .is_err()
    );
    w.fight();
    let grid = &w.g.world.grid;
    let beach = grid.within(w.enemy, 4).into_iter().find(|&c| {
        w.g.world.is_coast(c) && w.g.world.sea_at(c) == w.g.world.sea_at(w.enemy) && c != w.enemy
    });
    let beach = beach.unwrap();
    w.order(ship, Order::Land(beach));
    w.hours(24 * 5);
    let t = w.g.unit(troops).unwrap();
    assert_eq!(t.aboard, None);
    assert!(w.g.world.grid.dist(t.cell, beach) < 5.0);
}

#[test]
fn missiles_fly_and_air_defence_stops_some() {
    let mut w = setup(9.0);
    w.fight();
    let (mut stopped, mut struck) = (0, 0);
    for guarded in [false, true] {
        if guarded {
            for _ in 0..4 {
                w.put(1, "air_defence", w.enemy);
            }
        }
        for _ in 0..5 {
            let site = w.put(0, "missile_battery", w.home);
            // Keep it from moving closer or being resupplied.
            for _ in 0..4 {
                let near = w.land_near(w.enemy, 7.0);
                let i = w.g.units.iter().position(|u| u.id == site).unwrap();
                (w.g.units[i].cell, w.g.units[i].pos) = (near, w.g.world.grid.pos[near as usize]);
                w.order(site, Order::Strike(w.enemy));
                for _ in 0..18 {
                    w.g.step_part();
                }
            }
            w.g.apply(PLAYER, Command::Disband { units: vec![site] })
                .unwrap();
        }
        let shots = std::mem::take(&mut w.g.shots);
        let count = |f: fn(&ShotKind) -> bool| shots.iter().filter(|s| f(&s.kind)).count();
        let blasts = count(|k| matches!(k, ShotKind::Blast(_)));
        if guarded {
            stopped = count(|k| *k == ShotKind::Intercept);
            assert!(blasts < struck);
        } else {
            struck = blasts;
        }
    }
    assert!(struck > 5, "{struck}");
    assert!(stopped > 3, "{stopped}");
}

#[test]
fn aircraft_strike_from_a_carrier_and_return() {
    let mut w = setup(9.0);
    let carrier = w.put(0, "carrier", w.home);
    let plane = w.put(0, "strike_fighter", w.home);
    let jet = w.put(0, "bomber", w.home);
    let host = Host::Unit(carrier);
    w.order(plane, Order::Base(host));
    assert!(
        w.g.apply(
            PLAYER,
            Command::Order {
                units: vec![jet],
                order: Order::Base(host),
                at: None
            }
        )
        .is_err()
    );
    w.hours(3);
    assert_eq!(w.g.unit(plane).unwrap().based, Some(host));
    w.fight();
    let people = w.g.cities[1].population;
    w.order(plane, Order::Strike(w.enemy));
    w.hours(10);
    assert!(w.g.cities[1].population < people);
    w.order(plane, Order::Hold);
    w.hours(10);
    assert_eq!(w.g.unit(plane).unwrap().based, Some(host));
    // Aircraft go down with their ship.
    w.g.apply(
        PLAYER,
        Command::Disband {
            units: vec![carrier],
        },
    )
    .unwrap();
    assert!(w.g.unit(plane).unwrap().based.is_none());
}

#[test]
fn submarines_hide_from_everything_but_sonar() {
    let mut w = setup(9.0);
    let sea = w.g.world.grid.within(w.home, 4);
    let sea: Vec<u32> = sea.into_iter().filter(|&c| w.g.world.is_water(c)).collect();
    let sub = w.put(1, "submarine", *sea.last().unwrap());
    let plan = Behaviour {
        initiative: false,
        ..Behaviour::default()
    };
    w.plan(1, sub, plan);
    w.put(0, "radar_station", w.home);
    w.g.step();
    assert!(w.g.contacts[0].is_empty());
    let at = w.g.unit(sub).unwrap().cell;
    w.put(0, "frigate", at);
    w.g.step();
    assert_eq!(w.g.contacts[0].len(), 1);
}

#[test]
fn weak_units_fall_back_or_dig_in() {
    let mut w = setup(9.0);
    let spot = w.land_near(w.home, 3.0);
    let mut ids = Vec::new();
    for when_low in [WhenLow::FallBack, WhenLow::DigIn] {
        let u = w.put(0, "tanks", spot);
        let i = w.g.units.len() - 1;
        w.g.units[i].hp *= 0.2;
        w.plan(
            0,
            u,
            Behaviour {
                when_low,
                movement: Movement::Covered,
                ..Behaviour::default()
            },
        );
        ids.push(u);
    }
    w.hours(24 * 4);
    assert_eq!(w.g.unit(ids[0]).unwrap().cell, w.home);
    let dug = w.g.unit(ids[1]).unwrap();
    assert!(dug.cell == spot && dug.dug > 0.9);
}

#[test]
fn an_army_takes_a_city_and_the_nation_falls() {
    let mut w = setup(9.0);
    w.fight();
    let army: Vec<u32> = (0..4).map(|_| w.put(0, "tanks", w.home)).collect();
    w.put(1, "infantry", w.enemy);
    let order = Order::Move(w.enemy);
    w.g.apply(
        PLAYER,
        Command::Order {
            units: army,
            order,
            at: None,
        },
    )
    .unwrap();
    for _ in 0..60 {
        w.hours(24);
        if w.g.nations[1].fallen {
            break;
        }
        let ids: Vec<u32> =
            w.g.units
                .iter()
                .filter(|u| u.owner == 0)
                .map(|u| u.id)
                .collect();
        let _ = w.g.apply(
            PLAYER,
            Command::Order {
                units: ids,
                order,
                at: None,
            },
        );
    }
    assert!(w.g.nations[1].fallen);
    assert_eq!(w.g.cities[1].owner, 0);
    assert!(w.g.owner.iter().all(|&o| o != 1));
    assert!(w.g.wars.is_empty());
    w.hours(24 * 40);
}

#[test]
fn wars_replay_and_save_exactly() {
    let mut w = setup(9.0);
    w.fight();
    for kind in [
        "tanks",
        "artillery",
        "fighter",
        "strike_fighter",
        "frigate",
        "air_defence",
        "recon_satellite",
    ] {
        w.put(0, kind, w.home);
        w.put(1, kind, w.enemy);
    }
    w.g.nations[1].ai = true;
    w.hours(100);
    let mut copy = Game::from_bytes(&w.g.to_bytes().unwrap()).unwrap();
    w.hours(24 * 20);
    for _ in 0..24 * 20 {
        copy.step();
    }
    assert!(w.g.to_bytes().unwrap() == copy.to_bytes().unwrap());
    assert!(w.g.nations[0].kills + w.g.nations[1].kills > 0);
}

#[test]
fn a_skirmish_starts_with_armies_at_war() {
    for seed in 1..4 {
        let mut g = new_game(seed);
        g.start_skirmish().unwrap();
        assert!(g.at_war(0, 1));
        let count = |o: u8| g.units.iter().filter(|u| u.owner == o).count();
        assert!(count(0) > 20 && count(0) == count(1));
        for _ in 0..24 * 10 {
            g.step();
        }
        assert!(g.nations[0].losses + g.nations[1].losses > 0);
    }
}

#[test]
fn ships_need_a_yard_on_open_water() {
    let w = setup(9.0);
    let g = &w.g;
    let kinds = &g.content.buildings;
    let yard = kinds.iter().position(|b| b.id == "naval_yard").unwrap();
    assert!(g.content.units.iter().any(|u| u.from == yard));
    // Its own coast will do, but not a place that asks for a bigger sea.
    assert!(g.best_harbour(0, kinds[yard].water).is_some());
    assert!(g.best_harbour(0, u32::MAX).is_none());
}

#[test]
fn factories_speed_up_work_and_attacks_slow_it() {
    let mut w = setup(9.0);
    // Only factories count here, not how well the city is governed.
    w.g.content.rules.govern.work = 0.0;
    w.hours(24);
    let plain = w.g.cities[0].work_speed();
    assert_eq!(plain, 1.0);
    let mut kinds = w.g.content.buildings.iter();
    let kind = kinds.position(|b| b.role == Role::Industry).unwrap();
    let cell = w.home;
    w.g.add_building(0, kind, cell, 3, 1);
    w.hours(24);
    let fast = w.g.cities[0].work_speed();
    assert!(fast > 1.3, "{fast}");
    w.g.cities[0].damage = 0.5;
    assert!(w.g.cities[0].work_speed() < fast * 0.6);
    w.hours(24 * 20);
    assert_eq!(w.g.cities[0].damage, 0.0, "it heals");
}

#[test]
fn units_on_the_attack_go_for_the_chosen_nation() {
    let mut w = setup(9.0);
    let tanks = w.put(0, "tanks", w.home);
    let plan = Behaviour {
        mission: Mission::Attack,
        against: Some(1),
        ..Behaviour::default()
    };
    w.plan(0, tanks, plan);
    w.hours(8);
    assert_eq!(
        w.g.unit(tanks).unwrap().order,
        Order::Hold,
        "not at war yet"
    );
    w.fight();
    w.hours(8);
    assert_eq!(w.g.unit(tanks).unwrap().order, Order::Move(w.enemy));
}

#[test]
fn slow_units_are_harder_to_see() {
    let mut w = setup(9.0);
    let tanks = w.put(0, "tanks", w.home);
    w.fight();
    let goal = w.enemy;
    w.order(tanks, Order::Move(goal));
    let slow = Behaviour {
        throttle: Throttle::Slow,
        ..Behaviour::default()
    };
    let cruise = w.g.trim(w.g.unit(tanks).unwrap());
    w.plan(0, tanks, slow);
    let trim = w.g.trim(w.g.unit(tanks).unwrap());
    assert!(trim.speed < cruise.speed && trim.seen < cruise.seen);
}

#[test]
fn units_stop_exactly_where_they_are_sent() {
    let mut w = setup(9.0);
    let ids: Vec<u32> = (0..3).map(|_| w.put(0, "tanks", w.home)).collect();
    let goal = w.land_near(w.home, 4.0);
    let grid = &w.g.world.grid;
    let next = grid.near(goal).next().unwrap();
    // A third of the way to the next cell, so off every middle.
    let spot = grid.pos[goal as usize].lerp(grid.pos[next as usize], 0.3);
    let spot = spot.normalize();
    let go = Command::Order {
        units: ids.clone(),
        order: Order::Move(goal),
        at: Some(spot),
    };
    w.g.apply(PLAYER, go).unwrap();
    w.hours(24 * 6);
    let at: Vec<_> = ids.iter().map(|&u| w.g.unit(u).unwrap().pos).collect();
    assert!(at[0].distance(spot) < 1e-5, "the first stands on the point");
    for (i, a) in at.iter().enumerate() {
        assert!(w.g.km_between(*a, spot) < w.g.world.cell_km);
        assert!(
            at[..i].iter().all(|b| b.distance(*a) > 1e-4),
            "side by side"
        );
        let u = w.g.unit(ids[i]).unwrap();
        assert_eq!(w.g.world.grid.nearest(*a, u.cell), u.cell);
    }
    // A point outside the cell is refused.
    let order = Order::Move(goal);
    let at = Some(-spot);
    let bad = Command::Order {
        units: ids,
        order,
        at,
    };
    assert!(w.g.apply(PLAYER, bad).is_err());
}

#[test]
fn a_patrol_goes_back_and_forth() {
    let mut w = setup(9.0);
    let u = w.put(0, "frigate", w.home);
    let sea = w.g.world.sea_at(w.home).unwrap();
    let ring = w.g.world.grid.within(w.home, 6);
    let goal = ring
        .into_iter()
        .rev()
        .find(|&c| w.g.world.region[c as usize] == sea && w.g.world.is_water(c))
        .unwrap();
    w.order(u, Order::Patrol(goal));
    let (mut there, mut back) = (0, 0);
    for _ in 0..24 * 12 {
        w.hours(1);
        let c = w.g.unit(u).unwrap().cell;
        there += (c == goal) as u32;
        back += (there > 0 && w.g.world.grid.dist(c, w.home) < 1.6) as u32;
    }
    assert!(there > 0 && back > 0, "{there} {back}");
    assert_eq!(w.g.unit(u).unwrap().order, Order::Patrol(goal));
}

#[test]
fn a_forward_base_repairs_and_a_depot_only_refills() {
    let mut w = setup(12.0);
    let far = w.land_near(w.home, 6.0);
    let far = if w.g.owner[far as usize] == 1 {
        w.home
    } else {
        far
    };
    let kind = |w: &War, id: &str| {
        let mut all = w.g.content.buildings.iter();
        all.position(|b| b.id == id).unwrap()
    };
    let (fob, depot, strip) = (kind(&w, "fob"), kind(&w, "depot"), kind(&w, "airstrip"));
    let u = w.put(0, "air_defence", far);
    let hurt = |w: &mut War| {
        let i = w.g.units.iter().position(|x| x.id == u).unwrap();
        w.g.units[i].hp *= 0.9;
        w.g.units[i].ammo.fill(0.0);
        w.g.units[i].hp
    };
    let lonely = !w.g.is_supplied(w.g.unit(u).unwrap());
    assert!(lonely, "the test needs a place far from any city");
    w.g.add_building(0, depot, far, 1, 1);
    let hp = hurt(&mut w);
    w.hours(48);
    let t = w.g.unit(u).unwrap();
    assert!(t.hp == hp && t.ammo.iter().any(|&a| a > 0.0));
    w.g.add_building(0, fob, far, 1, 1);
    w.hours(48);
    assert!(w.g.unit(u).unwrap().hp > hp);

    w.g.add_building(0, strip, far, 1, 1);
    let site = w.g.cities[0].buildings.last().unwrap().id;
    let jet = w.put(0, "fighter", w.home);
    w.order(jet, Order::Base(Host::Site(site)));
    w.hours(24);
    assert_eq!(w.g.unit(jet).unwrap().based, Some(Host::Site(site)));
    // Sold: the fighter finds its way back to the city.
    let sell = Command::Remove { building: site };
    w.g.apply(PLAYER, sell).unwrap();
    w.hours(24);
    assert_eq!(w.g.unit(jet).unwrap().based, Some(Host::City(0)));
}

/// A cell about so many km from another, anywhere.
fn cell_at(g: &Game, from: u32, km: f32) -> u32 {
    let pos = |c: u32| g.world.grid.pos[c as usize];
    let off = |c: u32| (g.km_between(pos(from), pos(c)) - km).abs();
    let all = 0..g.owner.len() as u32;
    all.min_by(|&a, &b| off(a).total_cmp(&off(b))).unwrap()
}

#[test]
fn patrols_in_turns_always_have_someone_there() {
    let mut w = setup(9.0);
    let goal = cell_at(&w.g, w.home, 500.0);
    let turns = Behaviour {
        turns: true,
        ..Behaviour::default()
    };
    let all: Vec<u32> = (0..4).map(|_| w.put(0, "fighter", w.home)).collect();
    for &u in &all {
        w.plan(PLAYER, u, turns);
        w.order(u, Order::Patrol(goal));
    }
    w.hours(6);
    let up = |w: &War| {
        let flies = |u: &&u32| w.g.unit(**u).unwrap().based.is_none();
        all.iter().filter(flies).count()
    };
    assert!((1..=3).contains(&up(&w)), "the others wait for their turn");
    let mut gaps = 0;
    for _ in 0..72 {
        w.hours(1);
        gaps += (up(&w) == 0) as u32;
    }
    assert!(gaps <= 2, "{gaps} hours without anyone");
}

#[test]
fn tankers_let_aircraft_fly_further() {
    let mut w = setup(9.0);
    let fighter = w.put(0, "fighter", w.home);
    let goal = cell_at(&w.g, w.home, 2000.0);
    w.order(fighter, Order::Patrol(goal));
    w.hours(2);
    assert_eq!(w.g.unit(fighter).unwrap().order, Order::Hold);
    // With a tanker, and the wish to use it, the same order works.
    let tanker = w.put(0, "tanker", w.home);
    let tank = Behaviour {
        tank: true,
        ..Behaviour::default()
    };
    w.plan(PLAYER, fighter, tank);
    w.order(fighter, Order::Patrol(goal));
    let far = w.g.world.grid.pos[goal as usize];
    let mut there = 0;
    for _ in 0..24 {
        w.hours(1);
        let u = w.g.unit(fighter).unwrap();
        there += (w.g.km_between(u.pos, far) < 500.0) as u32;
    }
    assert!(there >= 6, "on patrol for {there} hours");
    assert!(w.g.unit(tanker).unwrap().based.is_none());
    assert_eq!(w.g.points.len(), 1);
    // The point goes when the patrol does.
    w.order(fighter, Order::Return);
    w.hours(10);
    assert!(w.g.points.is_empty());
    assert!(w.g.unit(tanker).unwrap().based.is_some());
}

#[test]
fn a_refuelling_point_serves_whoever_comes_near() {
    let mut w = setup(9.0);
    let cell = cell_at(&w.g, w.home, 400.0);
    let place = Command::PlaceRefuel { cell, at: None };
    assert!(w.g.apply(PLAYER, place.clone()).is_err(), "no tankers yet");
    for _ in 0..2 {
        w.put(0, "tanker", w.home);
    }
    w.g.apply(PLAYER, place).unwrap();
    let fighter = w.put(0, "fighter", w.home);
    w.order(fighter, Order::Patrol(cell));
    w.hours(30);
    // It never had to go back for fuel.
    let u = w.g.unit(fighter).unwrap();
    assert!(u.based.is_none() && u.fuel > 1000.0);
    let id = w.g.points[0].id;
    w.g.apply(PLAYER, Command::RemoveRefuel { id }).unwrap();
    w.hours(20);
    let kind = w.kind("tanker");
    let tankers = |u: &&dl_sim::units::Unit| u.kind == kind;
    let mut tankers = w.g.units.iter().filter(tankers);
    assert!(tankers.all(|u| u.based.is_some() && u.order == Order::Hold));
}

#[test]
fn escorts_stay_close_and_meet_enemies() {
    let mut w = setup(12.0);
    let plane = w.put(0, "radar_plane", w.home);
    let fighter = w.put(0, "fighter", w.home);
    w.order(fighter, Order::Escort(plane));
    w.hours(3);
    assert!(w.g.unit(fighter).unwrap().based.is_some(), "it waits");
    let goal = cell_at(&w.g, w.home, 600.0);
    w.order(plane, Order::Patrol(goal));
    w.hours(3);
    let far = |w: &War| {
        let at = |u: u32| w.g.unit(u).unwrap().pos;
        w.g.km_between(at(plane), at(fighter))
    };
    assert!(far(&w) < 250.0, "{} km apart", far(&w));
    // An enemy that comes near is met, and then it goes back to its charge.
    w.fight();
    let foe = w.put(1, "bomber", w.enemy);
    let i = w.g.units.iter().position(|u| u.id == foe).unwrap();
    let (pos, cell) = {
        let p = w.g.unit(plane).unwrap();
        (p.pos, p.cell)
    };
    w.g.units[i].order = Order::Patrol(cell);
    w.g.units[i].spot = pos;
    let mut fought = false;
    for _ in 0..12 {
        w.hours(1);
        let order = w.g.unit(fighter).map(|u| u.order);
        fought |= order == Some(Order::Attack(foe)) || w.g.unit(foe).is_none_or(|u| u.hp < 110.0);
    }
    assert!(fought);
    assert!(w.g.unit(fighter).is_none_or(|u| u.order != Order::Hold));
    // Ships escort ships, but not aircraft.
    let ship = w.put(0, "frigate", w.home);
    let order = Order::Escort(plane);
    let units = vec![ship];
    let at = None;
    let bad = Command::Order { units, order, at };
    assert!(w.g.apply(PLAYER, bad).is_err());
}

#[test]
fn an_escort_moves_as_one_with_its_charge() {
    let mut w = setup(12.0);
    let slow = w.put(0, "artillery", w.home);
    let fast = w.put(0, "tanks", w.home);
    w.order(fast, Order::Escort(slow));
    w.hours(6);
    let goal = cell_at(&w.g, w.home, 500.0);
    w.order(slow, Order::Move(goal));
    for _ in 0..40 {
        w.hours(1);
        let at = |u: u32| w.g.unit(u).unwrap().pos;
        let far = w.g.km_between(at(slow), at(fast));
        assert!(far < w.g.world.cell_km * 0.75, "{far} km apart");
    }
    assert_eq!(w.g.unit(fast).unwrap().order, Order::Escort(slow));
}

#[test]
fn guards_take_the_key_places_until_ordered_away() {
    let mut w = setup(8.0);
    let (city, home) = (0, w.home);
    let units: Vec<u32> = (0..3).map(|_| w.put(0, "infantry", home)).collect();
    let mine = w.g.content.buildings.iter().position(|b| b.id == "mine");
    let at = (0..w.g.owner.len() as u32)
        .filter(|&c| w.g.seat_of(c) == Some(city) && !w.g.world.is_water(c))
        .find(|&c| {
            w.g.world.grid.dist(c, home) > 1.7
                && w.g.world.region[c as usize] == w.g.world.region[home as usize]
        })
        .unwrap();
    w.g.add_building(city, mine.unwrap(), at, 1, 1);
    let plan = Plan {
        defence: Some(Defence {
            posts: [true, false, true, false],
            ..Defence::default()
        }),
        ..w.g.cities[0].plan
    };
    w.g.apply(PLAYER, Command::SetPlan { city, plan }).unwrap();
    w.g.apply(PLAYER, Command::GuardProvince { city }).unwrap();
    w.hours(24 * 6);
    let near = |w: &War, u: u32, c: u32| w.g.world.grid.dist(w.g.unit(u).unwrap().cell, c) < 1.6;
    assert!(units.iter().any(|&u| near(&w, u, at)), "one at the mine");
    assert!(units.iter().any(|&u| near(&w, u, home)), "one at the city");
    // Orders end the guard duty.
    w.order(units[0], Order::Move(home));
    assert_eq!(w.g.unit(units[0]).unwrap().plan.mission, Mission::StandBy);
    assert_eq!(w.g.unit(units[1]).unwrap().plan.mission, Mission::Guard);
}

#[test]
fn a_province_sends_aircraft_when_enemies_come_near() {
    let mut chased = Vec::new();
    for air in [false, true] {
        let mut w = setup(8.0);
        w.fight();
        let jet = w.put(0, "strike_fighter", w.home);
        let mut calm = w.g.unit(jet).unwrap().plan;
        // Without the province it would stay on the ground.
        calm.initiative = false;
        w.plan(0, jet, calm);
        let near = w.land_near(w.home, 2.0);
        w.put(1, "tanks", near);
        w.put(0, "infantry", near);
        let plan = Plan {
            defence: Some(Defence {
                air,
                reach_km: 300.0,
                ..Defence::default()
            }),
            ..w.g.cities[0].plan
        };
        w.g.apply(PLAYER, Command::SetPlan { city: 0, plan })
            .unwrap();
        let mut went = false;
        for _ in 0..12 {
            w.hours(1);
            went |= matches!(w.g.unit(jet).map(|u| u.order), Some(Order::Attack(_)));
        }
        chased.push(went);
    }
    assert_eq!(chased, [false, true]);
}

#[test]
fn crews_learn_from_exercises_and_fights() {
    let mut w = setup(9.0);
    let (a, b) = (w.put(0, "tanks", w.home), w.put(0, "tanks", w.home));
    let mut idle = w.g.unit(b).unwrap().plan;
    idle.exercise = false;
    w.plan(0, b, idle);
    let first = w.g.crew(w.g.unit(a).unwrap());
    w.hours(24 * 30);
    let (one, two) = (w.g.unit(a).unwrap().clone(), w.g.unit(b).unwrap().clone());
    assert!(one.xp > 50.0 && two.xp == 0.0);
    // It gets better in small steps, but stays below the next level.
    let now = w.g.crew(&one);
    let next = w.g.content.rules.war.tiers[1].hit;
    assert!(now.hit > first.hit && now.hit < next);
    assert!(now.dodge < first.dodge);
    w.fight();
    let near = w.land_near(w.home, 1.0);
    let foe = w.put(1, "infantry", near);
    let before = w.g.unit(b).unwrap().xp;
    w.hours(48);
    let learned = |id: u32| w.g.unit(id).map_or(0.0, |u| u.xp);
    assert!(learned(a) + learned(b) > one.xp + before || w.g.unit(foe).is_none());
    assert!(learned(b) > 0.0, "fighting teaches too");
}

#[test]
fn a_carrier_comes_with_its_aircraft() {
    let mut w = setup(9.0);
    let ship = w.kind("carrier");
    let yard = w.g.content.units[ship].from;
    let known = &mut w.g.nations[0].science.known;
    known.iter_mut().for_each(|k| *k = true);
    let has = w.g.cities[0].buildings.iter().any(|b| b.kind == yard);
    assert!(has, "the test city has a naval yard");
    let raise = |full| Command::Raise {
        city: 0,
        kind: ship,
        cell: None,
        at: None,
        full,
    };
    w.g.nations[0].money = 1e6;
    let (_, before) = w.g.support(0, yard);
    w.g.apply(PLAYER, raise(false)).unwrap();
    let empty = 1e6 - w.g.nations[0].money;
    w.g.nations[0].money = 1e6;
    w.g.apply(PLAYER, raise(true)).unwrap();
    let full = 1e6 - w.g.nations[0].money;
    let wing = w.g.wing(PLAYER, ship);
    let count: u32 = wing.iter().map(|x| x.1).sum();
    assert!(count > 1 && full > empty + 1000.0);
    // Both are built at the same time.
    for j in &mut w.g.jobs {
        j.done = 1e4;
    }
    w.hours(25);
    assert!(w.g.jobs.is_empty());
    let born = w.g.units.iter().filter(|u| u.mother.is_some()).count();
    assert_eq!(born as u32, count);
    // They live on the ship and need no room on land.
    assert_eq!(w.g.support(0, yard).1, before + 2);
    let on = |u: &&dl_sim::units::Unit| matches!(u.based, Some(Host::Unit(_)));
    assert_eq!(w.g.units.iter().filter(on).count() as u32, count);
}
