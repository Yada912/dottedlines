//! Companies: how they grow, pay, and deal with the government.

use dl_sim::content::Role;
use dl_sim::firms::{Asset, Books, Firm};
use dl_sim::game::PLAYER;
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
    let mut g = Game::new(content, world, 3, 0);
    g.content.skies.clear();
    g.skies.clear();
    // No company founds itself, so that each test has only its own.
    g.content.rules.firms.first = 0.0;
    let cell = (0..g.owner.len() as u32)
        .filter(|&c| g.world.is_coast(c) && g.world.lat(c).abs() < 45.0)
        .find(|&c| g.can_start(c).is_ok())
        .unwrap();
    g.nations[0].money = 1e6;
    g.nations[0].auto_roads = false;
    g.apply(PLAYER, Command::Start { cell }).unwrap();
    g.apply(PLAYER, Command::FoundCity { cell, at: None })
        .unwrap();
    g.cities[0].population = 150.0;
    g.cities[0].buildings[0].size = 4;
    g
}

fn start(g: &mut Game, trade: &str, money: f64) -> u32 {
    let trade = g.content.trades.iter().position(|t| t.id == trade).unwrap();
    let id = 900_000 + g.firms.len() as u32;
    g.firms.push(Firm {
        id,
        name: format!("Test {trade}"),
        nation: PLAYER,
        trade,
        money,
        founded: 0,
        this_month: Books::default(),
        last_month: Books::default(),
        doing: String::new(),
        owes: 0.0,
        instalment: 0.0,
        stake: 0.0,
    });
    id
}

fn days(g: &mut Game, n: u32) {
    for _ in 0..n * 24 {
        g.step();
    }
}

fn add(g: &mut Game, role: Role) -> u32 {
    let kind = g.content.buildings.iter().position(|k| k.role == role);
    let cell = g.cities[0].cell;
    g.add_building(0, kind.unwrap(), cell, 2, 1);
    g.cities[0].buildings.last().unwrap().id
}

#[test]
fn companies_build_and_pay_tax() {
    let mut g = setup();
    let id = start(&mut g, "industry", 6000.0);
    let before = g.nations[0].money;
    g.cities[0].stock = vec![200.0; g.content.goods.len()];
    days(&mut g, 60);
    assert!(g.firm_buildings(id).count() > 0, "it should have built");
    // The state paid nothing for it.
    assert!(g.nations[0].this_month.building >= 0.0 && before > 0.0);
    let mut tax = 0.0f64;
    for _ in 0..90 {
        // Someone brings ore and timber, and takes the goods.
        g.cities[0].stock = vec![100.0; g.content.goods.len()];
        days(&mut g, 1);
        tax += g.firm(id).unwrap().last_month.tax;
    }
    assert!(tax > 0.0, "it should make a profit and pay tax");
}

#[test]
fn a_high_tax_and_lost_trust_stop_expansion() {
    let mut g = setup();
    let easy = g.eagerness(PLAYER);
    g.apply(PLAYER, Command::SetFirmTax { tax: 0.7 }).unwrap();
    let taxed = g.eagerness(PLAYER);
    assert!(taxed < easy * 0.5, "{easy} to {taxed}");
    g.apply(PLAYER, Command::SetFirmTax { tax: 0.25 }).unwrap();
    let firm = start(&mut g, "industry", 100.0);
    let factory = add(&mut g, Role::Industry);
    g.cities[0].buildings.last_mut().unwrap().firm = Some(firm);
    let take = Command::TakeBack {
        asset: Asset::Building(factory),
        pay: false,
    };
    g.apply(PLAYER, take).unwrap();
    assert!(g.building_by_id(factory).unwrap().firm.is_none());
    assert!(g.eagerness(PLAYER) < easy);
}

#[test]
fn the_state_sells_buys_and_leases() {
    let mut g = setup();
    let factory = Asset::Building(add(&mut g, Role::Industry));
    let sell = |lease| Command::Privatise {
        asset: factory,
        lease,
    };
    assert!(g.apply(PLAYER, sell(false)).is_err(), "nobody to buy it");
    let id = start(&mut g, "industry", 500.0);
    assert!(g.apply(PLAYER, sell(false)).is_err(), "it can't pay");
    g.apply(PLAYER, sell(true)).unwrap();
    days(&mut g, 5);
    assert!(g.nations[0].this_month.firms > 0.0, "a lease brings rent");
    let back = Command::TakeBack {
        asset: factory,
        pay: true,
    };
    // Ending a lease is free.
    let money = g.nations[0].money;
    g.apply(PLAYER, back.clone()).unwrap();
    assert_eq!(money, g.nations[0].money);
    g.firms[0].money = 50_000.0;
    g.apply(PLAYER, sell(false)).unwrap();
    assert!(g.nations[0].money > money);
    assert!(g.firm(id).unwrap().money < 50_000.0);
    let rich = g.nations[0].money;
    g.apply(PLAYER, back).unwrap();
    assert!(g.nations[0].money < rich);
    assert_eq!(g.nations[0].firm_trust, 1.0);
}

#[test]
fn laboratories_speed_up_research_and_private_ones_pay() {
    let mut g = setup();
    let (cost, time) = g.tech_cost(PLAYER, 0);
    let lab = add(&mut g, Role::Research);
    let (same, less) = g.tech_cost(PLAYER, 0);
    assert!(less < time && (same - cost).abs() < 1e-6);
    let firm = start(&mut g, "research", 1000.0);
    let (c, slot) = g.find_building(lab).unwrap();
    g.cities[c as usize].buildings[slot].firm = Some(firm);
    assert!(g.tech_cost(PLAYER, 0).0 < cost);
}

#[test]
fn a_bankrupt_company_leaves_its_buildings_to_the_state() {
    let mut g = setup();
    let factory = add(&mut g, Role::Industry);
    let id = start(&mut g, "industry", -5000.0);
    g.cities[0].buildings.last_mut().unwrap().firm = Some(id);
    days(&mut g, 2);
    assert!(g.firm(id).is_none());
    assert!(g.building_by_id(factory).unwrap().firm.is_none());
}
