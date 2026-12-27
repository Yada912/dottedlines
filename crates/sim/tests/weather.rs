//! Weather belongs to the climate of the world, and matters.

use dl_sim::weather::{On, Sky};
use dl_sim::worldgen::MapSpec;
use dl_sim::{Content, Game, Shape, World};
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
    let storm = kind(&g, "Cyclone");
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
