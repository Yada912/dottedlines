//! National taxes and what they do, and companies in rich nations.

use dl_sim::game::PLAYER;
use dl_sim::taxes::{Base, Load};
use dl_sim::worldgen::MapSpec;
use dl_sim::{Command, Content, Game, Shape, World};
use std::path::Path;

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
    g.content.rules.firms.first = 0.0;
    let cell = (0..g.owner.len() as u32)
        .filter(|&c| g.world.is_coast(c) && g.world.lat(c).abs() < 45.0)
        .find(|&c| g.can_start(c).is_ok())
        .unwrap();
    g.nations[0].money = 1e6;
    g.nations[0].auto_roads = false;
    g.nations[0].support.auto = false;
    g.apply(PLAYER, Command::Start { cell }).unwrap();
    g.apply(PLAYER, Command::FoundCity { cell, at: None })
        .unwrap();
    g.cities[0].population = 150.0;
    g
}

fn at(g: &Game, on: Base) -> usize {
    g.levy_on(on).unwrap()
}

fn days(g: &mut Game, days: u32) {
    for _ in 0..days * 24 {
        g.step();
    }
}

#[test]
fn a_sales_tax_brings_money_and_costs_mood() {
    let mut g = setup();
    days(&mut g, 1);
    // A town where all is well.
    let c = &mut g.cities[0];
    (c.population, c.comfort_met, c.linked) = (18.0, 0.9, 0.5);
    let (goods, before) = (at(&g, Base::Goods), g.outlook(&g.cities[0]));
    let said = g.tax_forecast(PLAYER, Some((goods, 0.2)));
    g.apply(
        PLAYER,
        Command::SetLevy {
            levy: goods,
            rate: 0.2,
        },
    )
    .unwrap();
    let after = g.outlook(&g.cities[0]);
    assert!(after.income > before.income);
    assert!(after.mood < before.mood && after.wealth < before.wealth);
    // The forecast was right.
    assert!((said.mood - after.mood).abs() < 1e-9);
    assert!((said.income - g.tax_forecast(PLAYER, None).income).abs() < 1e-6);
    // Nobody can go past the highest rate.
    g.apply(
        PLAYER,
        Command::SetLevy {
            levy: goods,
            rate: 9.0,
        },
    )
    .unwrap();
    assert_eq!(g.levy_rate(PLAYER, goods), g.content.rules.levy[goods].most);
}

#[test]
fn cities_follow_the_national_rate_by_their_share() {
    let mut g = setup();
    let wages = at(&g, Base::Wages);
    g.apply(
        PLAYER,
        Command::SetLevy {
            levy: wages,
            rate: 0.3,
        },
    )
    .unwrap();
    days(&mut g, 1);
    assert_eq!(g.cities[0].tax, 0.3);
    g.apply(
        PLAYER,
        Command::SetLocalTax {
            city: 0,
            local: 0.5,
        },
    )
    .unwrap();
    days(&mut g, 1);
    assert_eq!(g.cities[0].tax, 0.15);
    g.apply(PLAYER, Command::SetOneRate { on: false }).unwrap();
    days(&mut g, 2);
    assert_ne!(g.cities[0].tax, 0.15, "it looks for its own rate again");
}

#[test]
fn unhappy_places_ask_for_relief() {
    let mut g = setup();
    g.cities[0].tax = 0.3;
    assert_eq!(g.tax_places(PLAYER)[0].load, Load::Heavy);
    g.cities[0].tax = 0.02;
    g.cities[0].comfort_met = 1.0;
    let first = &g.tax_places(PLAYER)[0];
    assert_eq!(first.load, Load::Room);
    assert!(first.local > 1.0 && !first.change.is_empty());
}

#[test]
fn rich_nations_have_room_for_more_companies() {
    let mut g = setup();
    g.cities[0].population = 1500.0;
    g.cities[0].power = 0.8;
    let poor = g.firm_room(PLAYER);
    g.cities[0].power = 1.5;
    assert!(g.firm_room(PLAYER) > poor * 2);
}

#[test]
fn tips_ask_for_a_base_and_say_what_to_study() {
    let mut g = setup();
    g.nations[0].science.projects.clear();
    let tips = g.tips(PLAYER);
    for id in ["base", "study"] {
        let tip = tips.iter().find(|t| t.note == id);
        let step = tip.unwrap_or_else(|| panic!("{id}")).step.clone();
        g.apply(PLAYER, step.unwrap().0).unwrap();
    }
    let gone = |g: &Game, id: &str| g.tips(PLAYER).iter().all(|t| t.note != id);
    assert!(gone(&g, "base") || g.military_bases(PLAYER).is_empty());
}

#[test]
fn high_tariffs_annoy_others() {
    let mut g = setup();
    let rest = |g: &Game| dl_sim::market::total(&g.rest_parts(1, PLAYER));
    let visitors = at(&g, Base::Visitors);
    let before = rest(&g);
    g.apply(
        PLAYER,
        Command::SetLevy {
            levy: visitors,
            rate: 0.4,
        },
    )
    .unwrap();
    assert!(rest(&g) < before);
}
