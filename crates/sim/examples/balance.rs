//! Plays a game between AI nations without graphics and prints how it goes.
//! Use it to check the effect of changes to the data files:
//!
//!     cargo run --release -p dl-sim --example balance -- [years] [seed] [map name or -] [aim]

use dl_sim::game::{HOURS_PER_DAY, PLAYER, Place};
use dl_sim::worldgen::MapSpec;
use dl_sim::{Command, Content, Game, Shape, World};
use std::path::Path;
use std::time::Instant;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let years: u64 = args.first().and_then(|a| a.parse().ok()).unwrap_or(5);
    let seed: u64 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(1);
    let content = Content::load(Path::new("."))?;
    let map = args.get(2).filter(|m| *m != "-").map(|name| {
        let found = content.maps.iter().find(|m| m.name == *name);
        found.ok_or_else(|| format!("No map called {name}"))
    });
    let spec = match map {
        Some(m) => m?.spec(seed)?,
        None => MapSpec {
            name: "Test".into(),
            shape: Shape::Globe { size: 64 },
            cell_km: 70.0,
            seed,
            land: 0.34,
            lon_range: [-180.0, 180.0],
            lat_range: [-90.0, 90.0],
            heights: None,
            straits: Vec::new(),
        },
    };
    let clock = Instant::now();
    let world = World::generate(&spec, &content);
    println!("{} cells in {:.1?}", world.grid.len(), clock.elapsed());
    for (i, t) in content.terrain.iter().enumerate() {
        let n = world.terrain.iter().filter(|&&x| x as usize == i).count();
        println!("  {:18} {n}", t.name);
    }

    let mut game = Game::new(content, world, seed, 6);
    game.nations[PLAYER as usize].ai = true;
    let cell = game.suggest_start().ok_or("No place to start")?;
    game.nations[PLAYER as usize].ai = false;
    game.apply(PLAYER, Command::Start { cell })?;
    // With the name of an aim, the first nation is a player's on autopilot.
    match args.get(3) {
        Some(name) => {
            let aims = &game.content.rules.aim;
            let aim = aims.iter().position(|a| a.name == *name);
            let policy = dl_sim::policy::Policy {
                aim: aim.ok_or_else(|| format!("No aim called {name}"))?,
                ..Default::default()
            };
            let policy = policy.with_autopilot(true);
            game.apply(PLAYER, Command::SetPolicy { policy })?;
            // The first aim is the one every nation starts with.
            let weights = game.content.rules.aim[policy.aim].weights;
            game.nations[PLAYER as usize].policy.weights = weights;
        }
        None => game.nations[PLAYER as usize].ai = true,
    }

    let clock = Instant::now();
    for day in 1..=years * 365 {
        for _ in 0..HOURS_PER_DAY {
            game.step();
        }
        if day % 365 != 0 && day != 90 && day != 180 {
            continue;
        }
        println!("\nday {day}, {:.1?} so far", clock.elapsed());
        for (i, n) in game.nations.iter().enumerate() {
            let mine = |o: u8| o as usize == i;
            let cities: Vec<_> = game.cities.iter().filter(|c| mine(c.owner)).collect();
            let people: f64 = cities.iter().map(|c| c.population).sum();
            let mood: f64 =
                cities.iter().map(|c| c.happiness).sum::<f64>() / cities.len().max(1) as f64;
            let fleet: Vec<_> = game.vehicles.iter().filter(|v| mine(v.owner)).collect();
            let busy = fleet.iter().filter(|v| v.cargo.is_some()).count();
            let sailing = fleet
                .iter()
                .filter(|v| matches!(v.place, Place::Moving { .. }))
                .count();
            let l = n.last_month;
            println!(
                "{:18} ${:7.0} {:4} cells {:2} cities {people:5.0}k mood {mood:.2} fleet {:3} moving {sailing:3} laden {busy:3} | tax {:5.0} trade {:5.0} tariff {:4.0} upkeep {:5.0} guard {:4.0} army {:5.0} | {} units, {} killed, {} lost, {} known, {}/{} fitted, science {:4.0}, spies {:4.0} level {}/{}, liked {:.0}{}",
                n.name,
                n.money,
                n.cells,
                cities.len(),
                fleet.len(),
                l.taxes,
                l.trade,
                l.tariffs,
                l.upkeep,
                l.security,
                l.military,
                game.units.iter().filter(|u| mine(u.owner)).count(),
                n.kills,
                n.losses,
                n.science.known.iter().filter(|k| **k).count(),
                game.fitted(i as u8).0,
                game.fitted(i as u8).1,
                l.research,
                l.spies,
                n.agency.skill,
                n.agency.guard,
                (0..game.nations.len() as u8)
                    .map(|o| game.trust(o, i as u8))
                    .sum::<f64>(),
                if n.fallen { ", fallen" } else { "" },
            );
        }
        for f in &game.firms {
            let books = f.last_month;
            println!(
                "  {:<28} {} cash {:6.0} worth {:6.0} income {:5.0} costs {:5.0} tax {:4.0} | {}",
                f.name,
                f.nation,
                f.money,
                game.firm_worth(f.id),
                books.income,
                books.costs,
                books.tax,
                f.doing
            );
        }
        println!("{} models", game.models.len());
        let news = |w: &str| game.events.iter().filter(|e| e.text.contains(w)).count();
        println!(
            "news: {} caught, {} brought home, {} sabotage, {} storms",
            news("were caught"),
            news("brought home"),
            news("abotage"),
            news(" over ")
        );
        for w in &game.wars {
            let name = |n: u8| &game.nations[n as usize].name;
            println!(
                "{} at war with {} since day {}",
                name(w.a),
                name(w.b),
                w.since
            );
        }
    }
    for c in game.cities.iter().take(5) {
        println!(
            "\n{} {:.0}k tax {:.2} sec {:.2} crime {:.2} happy {:.2} food {:.2} comfort {:.2} cells {}",
            c.name,
            c.population,
            c.tax,
            c.security,
            c.crime,
            c.happiness,
            c.food_met,
            c.comfort_met,
            c.cells
        );
        for (g, good) in game.content.goods.iter().enumerate() {
            println!(
                "  {:20} stock {:6.1} target {:6.1} made {:5.2} used {:5.2} price {:5.1}",
                good.name,
                c.stock[g],
                c.target[g],
                c.made[g],
                c.used[g],
                game.price(c, g)
            );
        }
    }
    println!("save: {} KB", game.to_bytes()?.len() / 1024);
    Ok(())
}
