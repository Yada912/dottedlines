//! Help for companies, and tips that say what would help.

use dl_sim::content::Role;
use dl_sim::firms::{Books, Firm};
use dl_sim::game::{PLAYER, Upgrade};
use dl_sim::support::Fund;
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
    g.cities[0].buildings[0].size = 4;
    g
}

fn trade(g: &Game, id: &str) -> usize {
    g.content.trades.iter().position(|t| t.id == id).unwrap()
}

fn firm(g: &mut Game, id: &str, money: f64) -> u32 {
    let trade = trade(g, id);
    let id = 900_000 + g.firms.len() as u32;
    g.firms.push(Firm {
        id,
        name: format!("Test {id}"),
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

/// Days until a company with little money has its first building.
fn first_building(grant: f64) -> u32 {
    let mut g = setup();
    let id = firm(&mut g, "aviation", 0.0);
    let t = trade(&g, "aviation");
    let port = g.content.building(Role::Airport);
    let price = g.upgrade_cost(port, 1, Upgrade::Size).0 * g.content.rules.firms.price;
    g.firms[0].money = price * 0.7;
    g.cities[0].population = 400.0;
    g.nations[0].last_month.taxes = 1e6;
    if grant > 0.0 {
        let relief = 0.0;
        g.apply(
            PLAYER,
            Command::SetSupport {
                trade: t,
                grant,
                relief,
            },
        )
        .unwrap();
    }
    for day in 0..29 {
        days(&mut g, 1);
        if g.firm_buildings(id).next().is_some() {
            assert!(g.nations[0].this_month.support < 0.0, "the state pays too");
            return day;
        }
    }
    u32::MAX
}

#[test]
fn grants_let_companies_build_what_they_could_not_pay() {
    assert_eq!(first_building(0.0), u32::MAX);
    assert!(first_building(0.4) < 29);
}

#[test]
fn a_loan_comes_back_and_a_stake_pays() {
    let mut g = setup();
    let a = firm(&mut g, "shipping", 5000.0);
    let b = firm(&mut g, "shipping", 5000.0);
    let fund = |firm, amount, how| Command::FundFirm { firm, amount, how };
    g.apply(PLAYER, fund(a, 1000.0, Fund::Loan)).unwrap();
    assert!(g.apply(PLAYER, fund(a, 1000.0, Fund::Loan)).is_err());
    g.apply(PLAYER, fund(b, 2000.0, Fund::Stake)).unwrap();
    assert!(g.apply(PLAYER, fund(b, 90_000.0, Fund::Stake)).is_err());
    let owed = g.firm(a).unwrap().owes;
    assert!(owed > 1000.0);
    let stake = g.firm(b).unwrap().stake;
    assert!((0.2..0.4).contains(&stake), "{stake}");
    g.firms[1].this_month.income = 1000.0;
    g.nations[0].firm_tax = 0.0;
    g.nations[0].this_month.firms = 0.0;
    days(&mut g, 31);
    assert!(g.firm(a).unwrap().owes < owed);
    let got = g.nations[0].last_month.firms + g.nations[0].this_month.firms;
    assert!(got > 1000.0 * stake * 0.9, "{got}");
}

#[test]
fn a_company_can_be_ordered() {
    let mut g = setup();
    let trade = trade(&g, "mining");
    let before = g.nations[0].money;
    g.apply(PLAYER, Command::Charter { trade, city: 0 })
        .unwrap();
    assert_eq!(g.firms.len(), 1);
    assert!(g.nations[0].money < before);
}

#[test]
fn tips_can_be_followed() {
    let mut g = setup();
    let id = firm(&mut g, "industry", 100.0);
    days(&mut g, 40);
    g.cities[0].auto = false;
    g.cities[0].tax = 0.6;
    let tips = g.tips(PLAYER);
    let ids: Vec<&str> = tips.iter().map(|t| t.note.as_str()).collect();
    for want in ["work", "tax", "grants", "charter"] {
        assert!(ids.contains(&want), "{want} is not in {ids:?}");
    }
    for t in &tips {
        assert!(!t.text.contains('{') && !t.title.contains('{'), "{t:?}");
        let source = g.content.notes.iter().find(|n| n.id == t.source);
        assert!(source.is_some_and(|n| n.source.is_none()), "{t:?}");
        let mut copy = Game::from_bytes(&g.to_bytes().unwrap()).unwrap();
        copy.nations[0].money = 1e6;
        if let Some((step, _)) = &t.step {
            copy.apply(PLAYER, step.clone()).unwrap();
        }
    }
    assert!(g.firm(id).is_some());
}

#[test]
fn forecasts_match_what_happens() {
    let mut g = setup();
    g.cities[0].auto = false;
    let factory = g.content.building(Role::Industry);
    let plan = g.outlook(&g.with_building(0, factory, Upgrade::Size));
    let now = g.outlook(&g.cities[0]);
    assert!(plan.work > now.work && plan.wealth > now.wealth);
    // The city as it is gets close to what was foretold for it.
    g.nations[0].policy.on = false;
    let people = g.cities[0].population;
    for _ in 0..200 {
        days(&mut g, 1);
        g.cities[0].population = people;
    }
    let o = g.outlook(&g.cities[0]);
    let c = &g.cities[0];
    assert!((o.mood - c.happiness).abs() < 0.03);
    assert!((o.wealth - c.power).abs() < 0.05);
    assert!((o.crime - c.crime).abs() < 0.03);
}
