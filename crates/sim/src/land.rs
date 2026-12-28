//! Claiming land, founding cities and drawing provinces.

use crate::content::Role;
use crate::game::*;
use crate::grid::NONE;
use crate::path;
use crate::province::Plan;
use glam::Vec3;

/// What an expansion would do.
pub struct ExpandPlan {
    /// Cells in the order they would be claimed.
    pub cells: Vec<u32>,
    pub cost: f64,
    /// The sea route from the port, when the target is overseas.
    pub by_sea: Option<Vec<u32>>,
}

impl Game {
    pub fn can_start(&self, cell: u32) -> Done {
        self.valid(cell)?;
        if self.world.is_water(cell) {
            return Err("Land on solid ground".into());
        }
        if self.content.terrain[self.world.terrain[cell as usize] as usize].claim >= 2.5 {
            return Err("Too harsh to settle".into());
        }
        let grid = &self.world.grid;
        let near = grid.within(cell, self.content.rules.start_radius + 2);
        if near.iter().any(|&c| self.owner[c as usize] != NOBODY) {
            return Err("Too close to another nation".into());
        }
        if self.world.region_size[self.world.region[cell as usize] as usize] < 12 {
            return Err("This island is too small".into());
        }
        Ok(())
    }

    pub(crate) fn start(&mut self, nation: u8, cell: u32) -> Done {
        if self.nations[nation as usize].started {
            return Err("You have already landed".into());
        }
        self.can_start(cell)?;
        let radius = self.content.rules.start_radius;
        let region = self.world.region[cell as usize];
        for c in self.world.grid.within(cell, radius) {
            if self.world.region[c as usize] == region && self.owner[c as usize] == NOBODY {
                self.take_cell(nation, c);
            }
        }
        self.nations[nation as usize].started = true;
        if !self.nations[nation as usize].ai {
            self.place_rivals();
        }
        Ok(())
    }

    pub(crate) fn take_cell(&mut self, nation: u8, cell: u32) {
        self.owner[cell as usize] = nation;
        let n = &mut self.nations[nation as usize];
        n.cells += 1;
        n.borders_stale = true;
        self.land_version += 1;
    }

    pub fn claim_cost(&self, nation: u8, cell: u32) -> f64 {
        let r = &self.content.rules.land;
        let terrain = &self.content.terrain[self.world.terrain[cell as usize] as usize];
        let owned = self.nations[nation as usize].cells as f64;
        r.claim_cost * terrain.claim * (1.0 + r.claim_growth * owned)
    }

    /// Works out which cells `budget` would claim on the way to `target` and
    /// around it. The interface uses this to show the result beforehand.
    pub fn plan_expansion(
        &self,
        nation: u8,
        target: u32,
        budget: f64,
    ) -> Result<ExpandPlan, String> {
        self.valid(target)?;
        if self.world.is_water(target) {
            return Err("Only land can be claimed".into());
        }
        match self.owner[target as usize] {
            NOBODY => {}
            o if o == nation => return Err("This is already yours".into()),
            o => {
                return Err(format!("This belongs to {}", self.nations[o as usize].name));
            }
        }
        let mine = |c: u32| self.owner[c as usize] == nation;
        let grid = &self.world.grid;
        let mut hit = NONE;
        let reach = path::explore(
            grid,
            &[target],
            |c| self.free_step(nation, c),
            |c| {
                if mine(c) {
                    hit = c;
                }
                mine(c)
            },
        );
        if hit != NONE {
            let mut way = reach.path(hit).unwrap_or_default();
            way.reverse(); // From the border to the target.
            let start: Vec<u32> = way.into_iter().filter(|&c| !mine(c)).collect();
            let (cells, cost) = self.grow(nation, start, budget)?;
            return Ok(ExpandPlan {
                cells,
                cost,
                by_sea: None,
            });
        }

        let kind = self
            .settler_kind()
            .ok_or("There is no way to reach this land")?;
        let landing = reach
            .order
            .iter()
            .copied()
            .find(|&c| self.world.is_coast(c))
            .ok_or("There is no way to reach this land")?;
        let sea = self
            .sea_way_from_port(nation, landing)
            .ok_or("Another landmass. You need a port on the same sea")?;
        let way = reach.path(landing).unwrap_or_default();
        let fare = self.content.vehicles[kind].cost;
        let start: Vec<u32> = way.into_iter().rev().collect();
        let (cells, cost) = self.grow(nation, start, budget - fare)?;
        Ok(ExpandPlan {
            cells,
            cost: cost + fare,
            by_sea: Some(sea),
        })
    }

    fn free_step(&self, nation: u8, c: u32) -> Option<u32> {
        if self.world.is_water(c) {
            return None;
        }
        let o = self.owner[c as usize];
        if o != NOBODY && o != nation {
            return None;
        }
        let t = &self.content.terrain[self.world.terrain[c as usize] as usize];
        Some((t.claim * 100.0) as u32)
    }

    /// Claims `start` in order and then the land around its last cell.
    fn grow(&self, nation: u8, start: Vec<u32>, budget: f64) -> Result<(Vec<u32>, f64), String> {
        let grid = &self.world.grid;
        let least = start.iter().map(|&c| self.claim_cost(nation, c)).sum();
        if budget.is_nan() || budget < least {
            return Err(format!("Reaching this takes ${least:.0}"));
        }
        let (mut cells, mut cost) = (start.clone(), least);
        let taken: std::collections::HashSet<u32> = start.iter().copied().collect();
        let target = *start.last().ok_or("Nothing to claim")?;
        let kept = self.reserved_cells(nation);
        let step = |c: u32| {
            self.free_step(nation, c)
                .filter(|_| self.owner[c as usize] == NOBODY && !kept.contains(&c))
                // Uneven growth looks like exploration instead of a circle.
                .map(|s| s + (c.wrapping_mul(2_654_435_761) >> 25))
        };
        path::explore(grid, &[target], step, |c| {
            if taken.contains(&c) {
                return false;
            }
            let price = self.claim_cost(nation, c);
            if cost + price > budget {
                return true;
            }
            cost += price;
            cells.push(c);
            false
        });
        Ok((cells, cost))
    }

    pub(crate) fn expand(&mut self, nation: u8, target: u32, budget: f64) -> Done {
        let plan = self.plan_expansion(nation, target, budget)?;
        self.pay(nation, plan.cost)?;
        self.nations[nation as usize].this_month.expansion -= plan.cost;
        if let (Some(path), Some(kind)) = (plan.by_sea, self.settler_kind()) {
            let id = self.new_id();
            let budget = plan.cost - self.content.vehicles[kind].cost;
            self.vehicles.push(Vehicle {
                id,
                kind,
                owner: nation,
                home: NONE,
                place: Place::Moving {
                    path,
                    at: 0.0,
                    to: NONE,
                },
                cargo: None,
                settlers: Some(Settlers {
                    landing: plan.cells[0],
                    target,
                    budget,
                }),
                people: 0.0,
                fares: 0.0,
                earned: 0.0,
                firm: None,
                leased: false,
                extra: false,
            });
            return Ok(());
        }
        let mut cells = plan.cells;
        cells.reverse();
        self.fronts.push(Front {
            nation,
            cells,
            budget: plan.cost,
            landing: false,
        });
        Ok(())
    }

    /// Settlers reached their shore.
    pub(crate) fn land_settlers(&mut self, nation: u8, s: Settlers) {
        let way = path::find(&self.world.grid, s.landing, s.target, |c| {
            self.free_step(nation, c)
        });
        let free = self.owner[s.landing as usize] == NOBODY;
        let plan = way
            .filter(|_| free && self.owner[s.target as usize] == NOBODY)
            .and_then(|w| self.grow(nation, w, s.budget).ok());
        let Some((mut cells, _)) = plan else {
            self.refund(nation, s.budget);
            let text = "Settlers found their land taken and turned back".to_owned();
            self.tell(nation, Tone::Bad, s.landing, text);
            return;
        };
        cells.reverse();
        self.fronts.push(Front {
            nation,
            cells,
            budget: s.budget,
            landing: true,
        });
        let text = "Settlers have landed on a new shore".to_owned();
        self.tell(nation, Tone::Good, s.landing, text);
    }

    fn refund(&mut self, nation: u8, amount: f64) {
        let n = &mut self.nations[nation as usize];
        n.money += amount;
        n.this_month.expansion += amount;
    }

    pub(crate) fn advance_fronts(&mut self) {
        let rate = self.content.rules.land.claims_per_day as u64;
        let claims = self.tick * rate / 24 - (self.tick - 1) * rate / 24;
        let mut fronts = std::mem::take(&mut self.fronts);
        for f in &mut fronts {
            let mut left = claims;
            while left > 0
                && let Some(cell) = f.cells.pop()
            {
                let linked = f.landing
                    || self
                        .world
                        .grid
                        .near(cell)
                        .any(|n| self.owner[n as usize] == f.nation);
                if self.owner[cell as usize] != NOBODY || !linked {
                    continue;
                }
                let price = self.claim_cost(f.nation, cell);
                if price > f.budget {
                    f.cells.clear();
                    break;
                }
                f.landing = false;
                f.budget -= price;
                left -= 1;
                self.take_cell(f.nation, cell);
            }
        }
        for f in fronts {
            if f.cells.is_empty() {
                self.refund(f.nation, f.budget);
            } else {
                self.fronts.push(f);
            }
        }
    }

    pub fn city_cost(&self, nation: u8) -> f64 {
        let own = self.cities.iter().filter(|c| c.owner == nation).count();
        let center = &self.content.buildings[self.content.building(Role::Center)];
        center.cost * (1.0 + self.content.rules.city.cost_growth * own as f64)
    }

    pub fn can_found(&self, nation: u8, cell: u32) -> Done {
        self.valid(cell)?;
        if self.owner[cell as usize] != nation {
            return Err("Cities need land you own".into());
        }
        let terrain = &self.content.terrain[self.world.terrain[cell as usize] as usize];
        if terrain.claim >= 2.5 {
            return Err(format!("{} can't hold a city", terrain.name));
        }
        let least = self.content.rules.city.min_distance as f32;
        let close = |c: &&City| self.world.grid.dist(c.cell, cell) < least - 0.3;
        if let Some(c) = self.cities.iter().find(close) {
            return Err(format!("Too close to {}", c.name));
        }
        Ok(())
    }

    pub(crate) fn found_city(&mut self, nation: u8, cell: u32, at: Option<Vec3>) -> Done {
        self.can_found(nation, cell)?;
        let pos = self.spot_in(cell, at)?;
        let id = self.new_id();
        let cost = self.city_cost(nation);
        self.pay(nation, cost)?;
        self.nations[nation as usize].this_month.building -= cost;
        let goods = self.content.goods.len();
        let name = self.city_name(nation, cell);
        let text = format!("{name} founded");
        self.cities.push(City {
            name,
            owner: nation,
            cell,
            pos,
            population: self.content.rules.city.start_population,
            tax: 0.18,
            security: 0.3,
            happiness: 0.6,
            crime: 0.1,
            local: 1.0,
            dues: Vec::new(),
            damage: 0.0,
            support: 0.0,
            linked: 0.0,
            looped: false,
            ruled: 0.3,
            food_met: 1.0,
            comfort_met: 0.0,
            power: 0.9,
            turnover: 0.0,
            visitors: 0.0,
            waiting: 0.0,
            auto: true,
            buildings: vec![Building {
                id,
                kind: self.content.building(Role::Center),
                cell,
                pos,
                size: 1,
                facilities: 1,
                broken: 0.0,
                firm: None,
                leased: false,
                work: Vec::new(),
            }],
            stock: self
                .content
                .goods
                .iter()
                .map(|g| g.demand * 300.0)
                .collect(),
            incoming: vec![0.0; goods],
            target: vec![20.0; goods],
            made: vec![0.0; goods],
            used: vec![0.0; goods],
            yields: vec![0.0; goods],
            cells: 0,
            icy: false,
            seat: self.cities.len() as u32,
            plan: Plan {
                budget: self.content.rules.province.budget,
                cells: self.content.rules.province.cells,
                ..Default::default()
            },
            spent: 0.0,
            doing: String::new(),
            given: 0.0,
        });
        let seat = &mut self.nations[nation as usize].capital;
        if *seat == NONE {
            *seat = self.cities.len() as u32 - 1;
        }
        let id = self.cities.len() as u32 - 1;
        // A new neighbour settles in the province it was founded in.
        let host = self.province[cell as usize];
        if !self.nations[nation as usize].ai && self.can_share(id, host).is_ok() {
            self.cities[id as usize].seat = self.cities[host as usize].seat;
        }
        self.free_land_around(id);
        self.supply_vehicles(id);
        self.nations[nation as usize].borders_stale = true;
        self.refresh_borders();
        self.tell(nation, Tone::Good, cell, text);
        Ok(())
    }

    /// Lets a new city have the land around it that was painted for another, so
    /// that it does not stand inside a province it is no part of.
    fn free_land_around(&mut self, city: u32) {
        let grid = &self.world.grid;
        let (cell, owner) = (
            self.cities[city as usize].cell,
            self.cities[city as usize].owner,
        );
        for c in grid.within(cell, 6) {
            let i = c as usize;
            if self.owner[i] != owner || !self.painted[i] {
                continue;
            }
            let other = self.cities.get(self.province[i] as usize).map(|x| x.cell);
            if other.is_none_or(|x| grid.dist(cell, c) <= grid.dist(x, c)) {
                self.painted[i] = false;
            }
        }
    }

    /// Cities of other provinces that come along when these cells are painted into
    /// the province of `city`: those painted over, and those left with no other
    /// neighbours.
    pub fn taken_in(&self, city: u32, cells: &[u32]) -> Vec<u32> {
        let seat = self.cities[city as usize].seat;
        let owner = self.cities[city as usize].owner;
        let ours = |c: u32| cells.contains(&c) || self.seat_of(c) == Some(seat);
        let near = |c: u32| self.world.grid.near(c).filter(|&n| n != NONE);
        let inside = |c: &City| {
            let land = |n: &u32| self.owner[*n as usize] == owner;
            cells.contains(&c.cell)
                || near(c.cell).any(|n| cells.contains(&n)) && near(c.cell).filter(land).all(ours)
        };
        (0..self.cities.len() as u32)
            .filter(|&i| {
                let c = &self.cities[i as usize];
                c.owner == owner && c.seat != seat && inside(c)
            })
            .collect()
    }

    /// Whether these cells can go to a province, with the cities on them.
    pub fn can_paint(&self, city: u32, cells: &[u32]) -> Done {
        let all = self.taken_in(city, cells);
        let have = self.province_cities(self.cities[city as usize].seat).len();
        let most = self.content.rules.province.cities as usize;
        if all.is_empty() || have + all.len() <= most {
            return Ok(());
        }
        let names: Vec<&str> = all
            .iter()
            .map(|&c| self.cities[c as usize].name.as_str())
            .collect();
        Err(format!(
            "These borders take in {}. That makes {} cities, and a province holds {most} at most",
            names.join(" and "),
            have + all.len()
        ))
    }

    pub(crate) fn paint(&mut self, nation: u8, city: u32, cells: &[u32]) -> Done {
        self.own_city(nation, city)?;
        for &c in cells {
            self.valid(c)?;
        }
        self.can_paint(city, cells)?;
        let joined = self.taken_in(city, cells);
        for &c in &joined {
            self.leave_province(c);
        }
        let seat = self.cities[city as usize].seat;
        for &c in &joined {
            self.cities[c as usize].seat = seat;
        }
        for &c in cells {
            // Cities that come along go on working their own land.
            let theirs = joined.contains(&self.province[c as usize]);
            let holds_city = self.cities.iter().any(|x| x.cell == c);
            if self.owner[c as usize] == nation && !holds_city && !theirs {
                self.painted[c as usize] = true;
                self.province[c as usize] = city;
            }
        }
        self.nations[nation as usize].borders_stale = true;
        self.refresh_borders();
        Ok(())
    }

    pub(crate) fn reset_province(&mut self, nation: u8, city: u32) -> Done {
        self.own_city(nation, city)?;
        for c in 0..self.province.len() {
            if self.province[c] == city {
                self.painted[c] = false;
            }
        }
        self.nations[nation as usize].borders_stale = true;
        self.refresh_borders();
        Ok(())
    }

    /// Gives every unpainted cell to the nearest city of its nation by land, and
    /// adds up what each province yields.
    pub(crate) fn refresh_borders(&mut self) {
        for nation in 0..self.nations.len() {
            if !std::mem::take(&mut self.nations[nation].borders_stale) {
                continue;
            }
            let nation = nation as u8;
            let seats: Vec<(u32, u32)> = (0..self.cities.len() as u32)
                .map(|i| (i, self.cities[i as usize].cell))
                .filter(|&(i, _)| self.cities[i as usize].owner == nation)
                .collect();
            let from: Vec<u32> = seats.iter().map(|s| s.1).collect();
            let grid = &self.world.grid;
            let reach = path::explore(
                grid,
                &from,
                |c| (self.owner[c as usize] == nation).then_some(100),
                |_| false,
            );
            let mut nearest = vec![NONE; if seats.is_empty() { 0 } else { grid.len() }];
            for &c in &reach.order {
                let back = reach.back[c as usize];
                nearest[c as usize] = if back == NONE {
                    seats.iter().find(|s| s.1 == c).map_or(NONE, |s| s.0)
                } else {
                    nearest[back as usize]
                };
            }
            for c in 0..grid.len() as u32 {
                let i = c as usize;
                if self.owner[i] != nation || (self.painted[i] && self.province[i] != NONE) {
                    continue;
                }
                self.province[i] = match nearest.get(i) {
                    Some(&p) if p != NONE => p,
                    // Islands belong to a city across the water if one is close.
                    _ => seats
                        .iter()
                        .map(|s| (s.0, grid.dist(c, s.1)))
                        .filter(|s| s.1 < 12.0)
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .map_or(NONE, |s| s.0),
                };
            }
            for (i, _) in &seats {
                let city = &mut self.cities[*i as usize];
                city.cells = 0;
                city.yields.fill(0.0);
            }
            for c in 0..self.owner.len() {
                if self.owner[c] != nation || self.province[c] == NONE {
                    continue;
                }
                let city = &mut self.cities[self.province[c] as usize];
                city.cells += 1;
                let terrain = &self.content.terrain[self.world.terrain[c] as usize];
                for (sum, y) in city.yields.iter_mut().zip(&terrain.yields) {
                    *sum += y;
                }
                let d = self.world.deposit[c] as usize;
                if let Some(dep) = self.content.goods.get(d).and_then(|g| g.deposit.as_ref()) {
                    city.yields[d] += dep.amount;
                }
            }
            self.land_version += 1;
        }
    }
}
