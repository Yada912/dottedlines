//! Plans that wait for their day or their money.

use dl_sim::content::Role;
use dl_sim::game::PLAYER;
use dl_sim::plans::{By, When};
use dl_sim::policy::Policy;
use dl_sim::worldgen::MapSpec;
use dl_sim::{Command, Content, Game, Shape, World};
use std::path::Path;

/// Nations with one city each and money.
fn setup(rivals: usize) -> Game {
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
    let mut g = Game::new(content, world, 3, rivals);
    g.content.skies.clear();
    g.skies.clear();
    let cell = g.suggest_start().unwrap();
    g.apply(PLAYER, Command::Start { cell }).unwrap();
    let found = Command::FoundCity { cell, at: None };
    g.apply(PLAYER, found).unwrap();
    g.nations[0].money = 10_000.0;
    g
}

fn days(g: &mut Game, n: u32) {
    for _ in 0..n * 24 {
        g.step();
    }
}

/// A bigger town center, planned.
fn plan_center(g: &mut Game, when: When) -> Result<(), String> {
    let command = Command::Upgrade {
        city: 0,
        slot: 0,
        upgrade: dl_sim::game::Upgrade::Size,
    };
    let command = Box::new(command);
    g.apply(PLAYER, Command::AddPlan { command, when })
}

#[test]
fn a_plan_waits_for_its_day_and_then_starts() {
    let mut g = setup(0);
    assert_eq!(
        g.content.buildings[g.cities[0].buildings[0].kind].role,
        Role::Center
    );
    plan_center(
        &mut g,
        When {
            day: 12,
            share: 1.0,
        },
    )
    .unwrap();
    days(&mut g, 8);
    let p = &g.nations[0].queue[0];
    assert!(
        p.saved > 0.0 && p.saved < p.cost,
        "{} of {}",
        p.saved,
        p.cost
    );
    assert!(g.cities[0].buildings[0].work.is_empty());
    days(&mut g, 6);
    assert!(g.nations[0].queue.is_empty());
    assert!(!g.cities[0].buildings[0].work.is_empty() || g.cities[0].buildings[0].size > 1);
}

#[test]
fn a_plan_waits_for_its_share_of_the_money() {
    let mut g = setup(0);
    g.nations[0].money = 40.0;
    plan_center(&mut g, When { day: 0, share: 0.5 }).unwrap();
    days(&mut g, 2);
    assert_eq!(g.nations[0].queue.len(), 1);
    g.nations[0].money = 100_000.0;
    days(&mut g, 2);
    assert!(g.nations[0].queue.is_empty());
}

#[test]
fn a_dropped_plan_gives_its_money_back() {
    let mut g = setup(0);
    plan_center(
        &mut g,
        When {
            day: 40,
            share: 1.0,
        },
    )
    .unwrap();
    days(&mut g, 10);
    let p = &g.nations[0].queue[0];
    let (id, saved, money) = (p.id, p.saved, g.nations[0].money);
    g.apply(PLAYER, Command::DropPlan { id }).unwrap();
    assert!((g.nations[0].money - money - saved).abs() < 1e-6 && saved > 0.0);
    // Some things can't wait.
    let command = Box::new(Command::DropPlan { id });
    let when = When::default();
    assert!(g.apply(PLAYER, Command::AddPlan { command, when }).is_err());
}

#[test]
fn others_keep_off_land_you_plan_to_use() {
    let mut g = setup(1);
    days(&mut g, 3);
    let home = g.cities[0].cell;
    let near = g.world.grid.within(home, 9);
    let free = |g: &Game, c: u32| {
        let budget = 1e6;
        g.plan_expansion(PLAYER, c, budget).is_ok()
    };
    let target = near.into_iter().rev().find(|&c| free(&g, c)).unwrap();
    let command = Command::Expand {
        target,
        budget: 1e6,
    };
    let when = When {
        day: 90,
        share: 1.0,
    };
    let command = Box::new(command);
    g.apply(PLAYER, Command::AddPlan { command, when }).unwrap();
    assert_eq!(g.reserved(1, target), Some(PLAYER));
    assert_eq!(g.reserved(PLAYER, target), None);
    let claim = Command::Expand {
        target,
        budget: 1e6,
    };
    assert!(g.apply(1, claim).unwrap_err().contains("has plans"));
    g.nations[0].queue[0].made = 0;
    g.content.rules.plans.hold = 1;
    assert_eq!(g.reserved(1, target), None);
}

#[test]
fn a_government_plans_ahead() {
    let mut g = setup(1);
    g.nations[0].money = 30_000.0;
    let policy = Policy {
        on: true,
        ..Policy::default()
    };
    g.apply(PLAYER, Command::SetPolicy { policy }).unwrap();
    days(&mut g, 3);
    let queue = &g.nations[0].queue;
    assert!(queue.len() > 1);
    assert!(queue.iter().all(|p| matches!(p.by, By::Government(_))));
    let policy = Policy::default();
    let money = g.nations[0].money + g.in_plans(PLAYER);
    g.apply(
        PLAYER,
        Command::SetPolicy {
            policy: Policy {
                on: false,
                ..policy
            },
        },
    )
    .unwrap();
    assert!(g.nations[0].queue.is_empty());
    assert!((g.nations[0].money - money).abs() < 1e-6);
    // Computers plan too.
    let planned = (0..60).any(|_| {
        days(&mut g, 1);
        !g.nations[1].queue.is_empty()
    });
    assert!(planned);
}
