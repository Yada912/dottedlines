//! Weather belongs to the climate of the world, and matters.

use dl_sim::content::Role;
use dl_sim::game::PLAYER;
use dl_sim::units::Order;
use dl_sim::weather::{On, Sky};
use dl_sim::worldgen::MapSpec;
use dl_sim::{Command, Content, Game, Shape, World};
use std::path::Path;

fn game() -> Game {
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
    Game::new(content, world, 7, 1)
}

fn kind(g: &Game, name: &str) -> usize {
    let at = g.content.skies.iter().position(|s| s.name == name);
    at.unwrap_or_else(|| panic!("no {name}"))
}

#[test]
fn weather_forms_where_the_climate_fits() {
    let mut g = game();
    assert!(!g.skies.is_empty());
    let (mut wet, mut dry, mut n) = (0.0, 0.0, 0);
    let mut known: Vec<u32> = g.skies.iter().map(|s| s.id).collect();
    for _ in 0..200 * 24 {
        g.step();
        for s in &g.skies {
            if known.contains(&s.id) {
                continue;
            }
            known.push(s.id);
            let k = &g.content.skies[s.kind];
            let rain = g.world.rain[s.cell as usize] as f32 / 100.0;
            if k.on == On::Both {
                wet += rain;
                n += 1;
            } else if k.name == "Sandstorm" {
                dry += 1.0;
                assert!(rain < 0.35, "a sandstorm in a place with rain {rain}");
            }
        }
    }
    println!(
        "{n} mixed, rain {}, {dry} sandstorms, {} now",
        wet / n as f32,
        g.skies.len()
    );
    assert!(n > 50, "only {n} systems in 200 days");
    assert!(wet / n as f32 > 0.4);
    assert!(dry > 0.0);
}

#[test]
fn winter_brings_snow_and_changes_sides() {
    let mut g = game();
    let mean = |g: &Game, north: bool| {
        let land = (0..g.owner.len() as u32).filter(|&c| !g.world.is_water(c));
        let there = land.filter(|&c| {
            let lat = g.world.lat(c);
            lat.abs() > 40.0 && (lat > 0.0) == north
        });
        let all: Vec<f32> = there.map(|c| g.snow(c)).collect();
        all.iter().sum::<f32>() / all.len().max(1) as f32
    };
    let (north, south) = (mean(&g, true), mean(&g, false));
    g.tick += 182 * 24;
    assert!(mean(&g, true) < north, "less snow in the north in July");
    assert!(mean(&g, false) > south, "more snow in the south in July");
}

#[test]
fn a_storm_blinds_slows_and_grounds() {
    let mut g = game();
    let storm = kind(&g, "Hurricane");
    let mut sky: Sky = g.skies[0].clone();
    sky.kind = storm;
    sky.life = 200.0;
    sky.age = 100.0;
    let (at, away) = (sky.pos, -sky.pos);
    g.skies = vec![sky];
    assert!(g.sky_effect(at, |k| k.sight) < 0.4);
    assert!(g.sky_effect(at, |k| k.sail) < 0.5);
    assert!(g.grounded_by(at).is_some());
    assert_eq!(g.sky_effect(away, |k| k.sight), 1.0);
    assert!(g.grounded_by(away).is_none());
}

fn unit(g: &Game, id: &str) -> usize {
    g.content.units.iter().position(|u| u.id == id).unwrap()
}

/// Sends a ship and says whether there is a way.
fn sail(g: &mut Game, ship: u32, to: u32) -> Result<(), String> {
    let order = Command::Order {
        units: vec![ship],
        order: Order::Move(to),
        at: None,
    };
    g.apply(PLAYER, order)
}

#[test]
fn ice_stops_ships_until_an_icebreaker_opens_it() {
    let mut g = game();
    g.skies.clear();
    g.content.skies.clear();
    g.nations[0].money = 1e7;
    let grid = &g.world.grid;
    let cells = 0..g.owner.len() as u32;
    // Open water at the edge of the ice, and a place some way into it.
    let (open, ice) = cells
        .filter(|&c| g.world.is_water(c) && !g.is_frozen(c))
        .find_map(|c| {
            let near = grid.within(c, 4).into_iter().find(|&x| {
                g.is_frozen(x)
                    && grid.dist(c, x) > 3.0
                    && grid.within(x, 2).iter().all(|&y| g.is_frozen(y))
            });
            Some((c, near?))
        })
        .expect("a world with ice");
    g.nations[0].started = true;
    let kinds = [unit(&g, "frigate"), unit(&g, "icebreaker")];
    let [ship, breaker] = kinds.map(|k| g.add_unit(PLAYER, 0, k, open));
    let refused = sail(&mut g, ship, ice).unwrap_err();
    assert!(refused.contains("icebreaker"), "{refused}");
    sail(&mut g, breaker, ice).unwrap();
    for _ in 0..24 * 4 {
        g.step();
        if g.unit(breaker).unwrap().cell == ice {
            break;
        }
    }
    assert_eq!(g.unit(breaker).unwrap().cell, ice);
    assert!(g.has_channel(ice));
    sail(&mut g, ship, ice).unwrap();
}

#[test]
fn harbours_near_ice_keep_their_own_icebreakers() {
    let mut g = game();
    g.skies.clear();
    g.content.skies.clear();
    let grid = &g.world.grid;
    let coast: Vec<u32> = (0..g.owner.len() as u32)
        .filter(|&c| g.world.is_coast(c) && g.can_start(c).is_ok())
        .collect();
    let icy = |c: u32| grid.within(c, 2).iter().any(|&x| g.freezes(x));
    let cold = *coast.iter().find(|&&c| icy(c)).expect("a cold coast");
    let warm = |c: &&u32| g.world.lat(**c).abs() < 15.0;
    let warm = *coast.iter().find(warm).expect("a warm coast");
    g.nations[0].started = true;
    g.nations[0].money = 1e7;
    let port = g.content.building(Role::Port);
    let breaker = unit(&g, "icebreaker");
    let yard = g.content.units[breaker].from;
    for cell in [cold, warm] {
        g.owner[cell as usize] = PLAYER;
        g.apply(PLAYER, Command::FoundCity { cell, at: None })
            .unwrap();
        let city = g.cities.len() as u32 - 1;
        g.add_building(city, port, cell, 2, 1);
        g.add_building(city, yard, cell, 2, 1);
    }
    for _ in 0..48 {
        g.step();
    }
    assert!(g.has_breakers(0) && !g.has_breakers(1));
    let design = |g: &Game| {
        let mut all = g.science(PLAYER).designs.iter();
        all.position(|d| d.kind == breaker).unwrap()
    };
    let d = design(&g);
    let refused = g.can_raise(PLAYER, 1, d, None).unwrap_err();
    assert!(refused.contains("ice"), "{refused}");
    let near = g.can_raise(PLAYER, 0, d, None);
    assert!(near.is_ok(), "{near:?}");
}

#[test]
fn cyclones_turn_away_from_the_equator() {
    let mut g = game();
    let cyclone = kind(&g, "Hurricane");
    let mut first = std::collections::BTreeMap::new();
    let (mut away, mut toward) = (0, 0);
    for _ in 0..60 * 4 {
        for _ in 0..6 {
            g.step();
        }
        for s in g.skies.iter().filter(|s| s.kind == cyclone) {
            // The time it formed tells storms apart.
            let born = (g.tick as f32 - s.age) as i64;
            let lat = g.world.lat(s.cell).abs();
            let start = *first.entry((born, s.bend.to_bits())).or_insert(lat);
            if s.age > 48.0 {
                *(if lat > start { &mut away } else { &mut toward }) += 1;
            }
        }
    }
    assert!(
        away > 5 && away > toward * 5,
        "{away} away, {toward} toward"
    );
}

#[test]
fn storms_have_names_and_classes() {
    let mut g = game();
    let k = kind(&g, "Hurricane");
    for _ in 0..24 * 200 {
        g.step();
    }
    let named = g
        .skies
        .iter()
        .filter(|s| !g.content.skies[s.kind].classes.is_empty());
    let names: Vec<String> = named.map(|s| s.name.clone()).collect();
    assert!(g.storms > 3 && names.iter().all(|n| !n.is_empty()));
    let mut s = g.skies[0].clone();
    (s.kind, s.name) = (k, "Vela".into());
    (s.age, s.life, s.peak) = (60.0, 200.0, 1.0);
    assert_eq!(g.sky_title(&s), "Hurricane Vela, category 5");
    s.peak = 0.1;
    assert_eq!(g.sky_title(&s), "Tropical storm Vela");
}

#[test]
fn the_sun_goes_around_the_world() {
    let mut g = game();
    let n = g.owner.len() as u32;
    let lit = |g: &Game| (0..n).filter(|&c| g.sunlight(c, 0.0) > 0.0).count();
    let half = lit(&g) as f32 / n as f32;
    assert!((0.45..0.55).contains(&half), "{half}");
    let noon = (0..n).max_by(|&a, &b| g.sunlight(a, 0.0).total_cmp(&g.sunlight(b, 0.0)));
    let noon = noon.unwrap();
    assert!((g.local_hour(noon) - 12.0).abs() < 1.0);
    for _ in 0..12 {
        g.step();
    }
    assert!(g.sunlight(noon, 0.0) < 0.0);
}
