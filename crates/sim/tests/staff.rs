//! Nations that run themselves: the autopilot, areas of operations and what the
//! high command does with units.

use dl_sim::content::Mode;
use dl_sim::game::PLAYER;
use dl_sim::policy::Policy;
use dl_sim::staff::{Area, Branch, NEW_AREA, Stance};
use dl_sim::units::{Mission, Order};
use dl_sim::worldgen::MapSpec;
use dl_sim::{Command, Content, Game, Shape, World};
use std::path::Path;

fn new_game(rivals: usize) -> Game {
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
    g.nations[0].money = 60_000.0;
    g.apply(PLAYER, Command::Start { cell }).unwrap();
    g.apply(PLAYER, Command::FoundCity { cell, at: None })
        .unwrap();
    g
}

fn days(g: &mut Game, n: u32) {
    for _ in 0..n * 24 {
        g.step();
    }
}

fn set(g: &mut Game, policy: Policy) {
    g.apply(PLAYER, Command::SetPolicy { policy }).unwrap();
}

fn aim(g: &Game, name: &str) -> usize {
    let all = &g.content.rules.aim;
    all.iter().position(|a| a.name == name).unwrap()
}

/// Skips the building of ports: two of them, a route and a warship.
fn at_sea(g: &mut Game) -> (u32, u32) {
    days(g, 700);
    let mine = |g: &Game, c: u32| g.cities[c as usize].owner == PLAYER;
    let busy = |g: &Game| {
        let own = |l: &&dl_sim::game::Lane| {
            l.mode == Mode::Sea && l.path.len() > 6 && (mine(g, l.a) || mine(g, l.b))
        };
        let all = g.lanes.iter().filter(own);
        let l = all.max_by_key(|l| g.merchants(l).len()).map(|l| l.id);
        l.filter(|&l| !g.merchants(g.lane(l).unwrap()).is_empty())
    };
    let lane = (0..200)
        .find_map(|_| {
            days(g, 1);
            busy(g)
        })
        .expect("ships sail by now");
    let l = g.lane(lane).unwrap();
    let home = if mine(g, l.a) { l.a } else { l.b };
    let kind = g
        .content
        .units
        .iter()
        .position(|u| u.id == "corvette")
        .unwrap();
    let water = match home == l.a {
        true => l.path[1],
        false => l.path[l.path.len() - 2],
    };
    let ship = g.add_unit(PLAYER, home, kind, water);
    (lane, ship)
}

#[test]
fn the_autopilot_runs_everything_by_its_aim() {
    let mut g = new_game(2);
    let policy = Policy {
        aim: aim(&g, "Prosperity"),
        ..Policy::default().with_autopilot(true)
    };
    set(&mut g, policy);
    let p = g.nations[0].policy;
    assert!(p.autopilot());
    let weights = g.content.rules.aim[p.aim].weights;
    assert_eq!(p.weights, weights);
    let before = g.nations[0].cells;
    days(&mut g, 900);
    let n = &g.nations[0];
    assert!(n.cells > before + 20, "{} cells", n.cells);
    let cities = g.cities.iter().filter(|c| c.owner == PLAYER).count();
    assert!(cities > 1, "{cities} cities");
    assert!(!n.agenda.log.is_empty());
    assert!(n.science.projects.iter().any(|p| p.by_itself));
    // One slider moved by hand keeps the aim and the rest.
    let mut mine = n.policy;
    mine.weights[0] = 0.1;
    set(&mut g, mine);
    assert_eq!(g.nations[0].policy.weights[0], 0.1);
    assert!(g.nations[0].policy.autopilot());
}

#[test]
fn warships_look_after_merchants_by_themselves() {
    let mut g = new_game(3);
    set(&mut g, Policy::default().with_autopilot(true));
    let (lane, ship) = at_sea(&mut g);
    assert_eq!(g.unit(ship).unwrap().order, Order::Hold);
    // A dangerous route gets it, even if it is the only one.
    let l = g.lanes.iter_mut().find(|l| l.id == lane).unwrap();
    l.danger = 3.0;
    g.apply(
        PLAYER,
        Command::AssignUnits {
            units: vec![ship],
            area: None,
        },
    )
    .unwrap();
    days(&mut g, 1);
    let u = g.unit(ship).unwrap();
    assert_eq!(u.order, Order::Convoy(lane));
    let mut close = false;
    for _ in 0..40 {
        days(&mut g, 1);
        g.lanes.iter_mut().find(|l| l.id == lane).unwrap().danger = 3.0;
        let u = g.unit(ship).unwrap();
        let all = g.merchants(g.lane(lane).unwrap());
        close |= all.iter().any(|m| g.km_between(m.1, u.pos) < 200.0);
    }
    assert!(close, "it finds a merchant");
    // An order from the player takes it out of the command's hands.
    let cell = g.unit(ship).unwrap().cell;
    g.apply(
        PLAYER,
        Command::Order {
            units: vec![ship],
            order: Order::Hold,
            at: None,
        },
    )
    .unwrap();
    days(&mut g, 3);
    let u = g.unit(ship).unwrap();
    assert_eq!((u.plan.mission, u.cell), (Mission::StandBy, cell));
}

#[test]
fn areas_hold_provinces_and_as_many_units_as_wanted() {
    let mut g = new_game(0);
    set(&mut g, Policy::default().with_autopilot(true));
    days(&mut g, 1);
    let mut south = Area::new(NEW_AREA, "Area South");
    south.want = [Some(2), Some(0), Some(0)];
    south.stance[Branch::Army as usize] = Stance::Guard;
    g.apply(PLAYER, Command::SetArea { area: south }).unwrap();
    let id = g.nations[0].areas[1].id;
    let give = Command::AssignProvince { city: 0, area: id };
    g.apply(PLAYER, give).unwrap();
    assert_eq!(g.area_of_city(0), id);
    assert_eq!(g.area_seats(PLAYER, id), [0]);
    let mut p = g.nations[0].policy;
    p.weights = [0.1, 0.1, 0.0, 1.0];
    set(&mut g, p);
    g.nations[0].money = 200_000.0;
    days(&mut g, 700);
    let have = g.area_forces(PLAYER, id);
    assert_eq!(have, [2, 0, 0], "as many as wanted and no more");
    // Without the area its provinces fall back to the first one.
    g.apply(PLAYER, Command::DropArea { id }).unwrap();
    assert_eq!(g.area_of_city(0), 0);
    assert!(g.apply(PLAYER, Command::DropArea { id: 0 }).is_err());
}
