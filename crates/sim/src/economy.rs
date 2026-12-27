//! What cities make, use, build and pay.

use crate::content::{Need, Role};
use crate::game::*;

impl Game {
    /// What a unit of a good is worth in a city that holds `stock` of it. Empty
    /// shelves raise the base price by half and full ones cut it by almost half.
    pub fn price_at(&self, city: &City, good: usize, stock: f64) -> f64 {
        let r = stock.max(0.0) / city.target[good].max(1.0);
        self.content.goods[good].price * (0.55 + 0.95 / (1.0 + r * r))
    }
    pub fn price(&self, city: &City, good: usize) -> f64 {
        self.price_at(city, good, city.stock[good])
    }

    pub(crate) fn run_cities(&mut self) {
        for i in 0..self.cities.len() {
            let mut city = std::mem::replace(&mut self.cities[i], placeholder());
            self.run_city(&mut city);
            self.cities[i] = city;
        }
        for v in &self.vehicles {
            let cost = self.content.vehicles[v.kind].upkeep_per_year / DAYS_PER_YEAR;
            let n = &mut self.nations[v.owner as usize];
            n.money -= cost;
            n.this_month.upkeep -= cost;
        }
        let per_cell = self.content.rules.land.upkeep_per_year / DAYS_PER_YEAR;
        for n in &mut self.nations {
            let cost = n.cells as f64 * per_cell;
            n.money -= cost;
            n.this_month.upkeep -= cost;
        }
    }

    fn run_city(&mut self, c: &mut City) {
        let (content, rules) = (&self.content, &self.content.rules.city);
        let storage = c.storage(content);
        c.made.fill(0.0);
        c.used.fill(0.0);

        // The land feeds the city. Small towns can't work all of it.
        let worked = (c.population * rules.cells_per_1000 / c.cells.max(1) as f64).min(1.0);
        let effort = 0.6 + 0.4 * c.happiness;
        for (made, y) in c.made.iter_mut().zip(&c.yields) {
            *made = y * worked * effort;
        }
        for (stock, made) in c.stock.iter_mut().zip(&c.made) {
            *stock += made;
        }

        // Factories run as far as their inputs last.
        let mut wants = vec![0.0; content.goods.len()];
        for b in &c.buildings {
            let kind = &content.buildings[b.kind];
            if kind.outputs.is_empty() || b.size == 0 {
                continue;
            }
            let lines = b.size as f64;
            // Better facilities make more from the same inputs.
            let skill = 1.0 + 0.15 * (b.facilities as f64 - 1.0);
            let mut run = 1.0f64;
            for &(g, rate) in &kind.inputs {
                wants[g] += rate * lines;
                run = run.min(c.stock[g] / (rate * lines));
            }
            for &(g, rate) in &kind.inputs {
                c.stock[g] -= rate * lines * run;
                c.used[g] += rate * lines * run;
            }
            for &(g, rate) in &kind.outputs {
                c.stock[g] += rate * lines * run * skill;
                c.made[g] += rate * lines * run * skill;
            }
        }

        // People use goods.
        let (mut food, mut foods, mut comfort, mut comforts) = (0.0, 0.0, 0.0, 0.0);
        for (g, good) in content.goods.iter().enumerate() {
            let want = good.demand * c.population;
            let got = want.min(c.stock[g]);
            c.stock[g] = (c.stock[g] - got).min(storage);
            c.used[g] += got;
            c.target[g] = 12.0 + want * 25.0 + wants[g] * 20.0;
            let met = if want > 0.0 { got / want } else { 1.0 };
            // Counting by value makes the dear goods matter most.
            let weight = good.demand * good.price;
            match good.need {
                Need::Food => (food, foods) = (food + met * weight, foods + weight),
                Need::Comfort => (comfort, comforts) = (comfort + met * weight, comforts + weight),
                Need::None => {}
            }
        }
        let met = |got: f64, of: f64| if of > 0.0 { got / of } else { 1.0 };
        c.food_met += (met(food, foods) - c.food_met) * 0.15;
        c.comfort_met += (met(comfort, comforts) - c.comfort_met) * 0.15;

        let ease: f64 = c
            .buildings
            .iter()
            .map(|b| content.buildings[b.kind].facilities_comfort * b.facilities as f64)
            .sum();
        let crowd = c.population / (c.population + 400.0);
        let crime = 0.10 + 0.5 * crowd + 0.3 * (0.6 - c.happiness) - 0.45 * c.security;
        c.crime += (crime.clamp(0.0, 1.0) - c.crime) * 0.04;
        let mood =
            0.48 + 0.22 * c.food_met + 0.24 * c.comfort_met + ease - 1.1 * c.tax - 0.5 * c.crime;
        c.happiness += (mood.clamp(0.0, 1.0) - c.happiness) * 0.04;

        let room = 1.0 - c.population / c.housing(content).max(1.0);
        let growth = if c.food_met < 0.75 {
            -0.05 * (1.0 - c.food_met)
        } else {
            let fed = (c.food_met - 0.75) * 4.0;
            let mood = ((c.happiness - 0.3) * 2.5).clamp(-1.0, 1.0);
            rules.growth_per_month * mood * fed * room.max(-0.3)
        };
        c.population = (c.population * (1.0 + growth / 30.0)).max(1.0);

        if c.auto {
            c.tax += if c.happiness > 0.62 { 0.001 } else { -0.001 };
            c.tax = c.tax.clamp(0.06, 0.45);
            c.security += if c.crime > 0.08 { 0.004 } else { -0.004 };
            c.security = c.security.clamp(0.05, 0.9);
        }

        let wealth = 0.8 + 0.8 * c.comfort_met;
        let taxes = c.population * rules.tax_base * wealth * c.tax * (1.0 - 0.5 * c.crime);
        let guards = c.population * rules.security_cost * c.security;
        let upkeep: f64 = c
            .buildings
            .iter()
            .map(|b| {
                let levels = b.size as f64 + 0.5 * (b.facilities as f64 - 1.0).max(0.0);
                content.buildings[b.kind].upkeep_per_year * levels / DAYS_PER_YEAR
            })
            .sum();
        let n = &mut self.nations[c.owner as usize];
        n.money += taxes - guards - upkeep;
        n.this_month.taxes += taxes;
        n.this_month.security -= guards;
        n.this_month.upkeep -= upkeep;
    }

    /// Price and days to raise a building to `level`.
    pub fn upgrade_cost(&self, kind: usize, level: u8, upgrade: Upgrade) -> (f64, f64) {
        let k = &self.content.buildings[kind];
        let l = level as f64;
        let share = match upgrade {
            Upgrade::Size => 1.0,
            Upgrade::Facilities => 0.6,
        };
        (
            k.cost * share * l * l.sqrt(),
            k.build_days * share * l.sqrt(),
        )
    }

    pub(crate) fn build(&mut self, nation: u8, city: u32, kind: usize, cell: Option<u32>) -> Done {
        self.own_city(nation, city)?;
        let Some(k) = self.content.buildings.get(kind) else {
            return Err("No such building".into());
        };
        let c = &self.cities[city as usize];
        if c.building(kind).is_some() {
            return Err(format!(
                "{} already has a {}",
                c.name,
                k.name.to_lowercase()
            ));
        }
        let cell = match (k.role, cell) {
            (Role::Port, None) => self
                .best_harbour(city)
                .ok_or_else(|| format!("{}'s province has no coast", c.name))?,
            (Role::Port, Some(cell)) => {
                self.valid(cell)?;
                if self.province[cell as usize] != city || !self.world.is_coast(cell) {
                    return Err("A port needs a coast in this city's province".into());
                }
                let holds = |x: &City| x.buildings.iter().any(|b| b.cell == cell);
                if cell != c.cell && self.cities.iter().any(holds) {
                    return Err("Another port is already here".into());
                }
                cell
            }
            _ => c.cell,
        };
        let (cost, days) = self.upgrade_cost(kind, 1, Upgrade::Size);
        self.pay(nation, cost)?;
        self.nations[nation as usize].this_month.building -= cost;
        self.cities[city as usize].buildings.push(Building {
            kind,
            cell,
            size: 0,
            facilities: 1,
            work: Some(Work {
                upgrade: Upgrade::Size,
                days,
                done: 0.0,
            }),
        });
        Ok(())
    }

    /// The coast cell nearest to the city, on the biggest sea it can reach.
    pub fn best_harbour(&self, city: u32) -> Option<u32> {
        let c = &self.cities[city as usize];
        let score = |cell: u32| {
            let sea = self.world.region_size[self.world.sea_at(cell)? as usize];
            let far = self.world.grid.dist(c.cell, cell);
            Some((cell, far + if sea < 150 { 25.0 } else { 0.0 }))
        };
        let used = |x: u32| {
            self.cities
                .iter()
                .flat_map(|c| &c.buildings)
                .any(|b| b.cell == x)
        };
        (0..self.province.len() as u32)
            .filter(|&x| self.province[x as usize] == city && self.world.is_coast(x))
            .filter(|&x| x == c.cell || !used(x))
            .filter_map(score)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|s| s.0)
    }

    pub(crate) fn upgrade(&mut self, nation: u8, city: u32, slot: usize, up: Upgrade) -> Done {
        self.own_city(nation, city)?;
        let Some(b) = self.cities[city as usize].buildings.get(slot) else {
            return Err("No such building".into());
        };
        let kind = &self.content.buildings[b.kind];
        if b.work.is_some() {
            return Err(format!(
                "The {} is being worked on",
                kind.name.to_lowercase()
            ));
        }
        let level = match up {
            Upgrade::Size => b.size,
            Upgrade::Facilities => b.facilities,
        } + 1;
        if level > kind.max_level {
            return Err("Already at the highest level".into());
        }
        let (cost, days) = self.upgrade_cost(b.kind, level, up);
        self.pay(nation, cost)?;
        self.nations[nation as usize].this_month.building -= cost;
        self.cities[city as usize].buildings[slot].work = Some(Work {
            upgrade: up,
            days,
            done: 0.0,
        });
        Ok(())
    }

    pub(crate) fn advance_building(&mut self) {
        let mut finished = Vec::new();
        for (i, c) in self.cities.iter_mut().enumerate() {
            for b in &mut c.buildings {
                let Some(w) = &mut b.work else { continue };
                w.done += 1.0;
                if w.done < w.days {
                    continue;
                }
                match w.upgrade {
                    Upgrade::Size => b.size += 1,
                    Upgrade::Facilities => b.facilities += 1,
                }
                finished.push((i as u32, b.kind, b.size, w.upgrade, b.cell));
                b.work = None;
            }
        }
        for (city, kind, size, up, cell) in finished {
            let k = &self.content.buildings[kind];
            let (role, name) = (k.role, &k.name);
            let c = &self.cities[city as usize];
            let text = match (up, size) {
                (Upgrade::Size, 1) => format!("{} opened in {}", name, c.name),
                (Upgrade::Size, s) => format!("{} in {} grew to size {s}", name, c.name),
                (Upgrade::Facilities, _) => format!("{} in {} has better facilities", name, c.name),
            };
            let owner = c.owner;
            self.tell(owner, Tone::Good, cell, text);
            if up == Upgrade::Size {
                if role == Role::Port && size == 1 {
                    self.open_sea_lanes(city);
                }
                self.supply_vehicles(city);
            }
        }
    }
}

/// Stands in for a city while it is being worked on.
fn placeholder() -> City {
    City {
        name: String::new(),
        owner: NOBODY,
        cell: 0,
        population: 0.0,
        tax: 0.0,
        security: 0.0,
        happiness: 0.0,
        crime: 0.0,
        food_met: 0.0,
        comfort_met: 0.0,
        auto: false,
        buildings: Vec::new(),
        stock: Vec::new(),
        incoming: Vec::new(),
        target: Vec::new(),
        made: Vec::new(),
        used: Vec::new(),
        yields: Vec::new(),
        cells: 0,
    }
}
