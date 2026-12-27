//! Routes, and the vehicles that carry goods along them.

use crate::content::{Mode, Role};
use crate::game::*;
use crate::grid::NONE;
use crate::path;

impl Game {
    /// Water costs more next to land, so ships keep a little off the coast.
    fn sea_step(&self, c: u32) -> Option<u32> {
        if !self.world.is_water(c) {
            return None;
        }
        let shore = self.world.grid.near(c).any(|n| !self.world.is_water(n));
        Some(if shore { 135 } else { 100 })
    }

    fn harbour(&self, city: u32) -> Option<u32> {
        self.cities[city as usize]
            .port(&self.content)
            .map(|b| b.cell)
    }

    /// A sea route from one of the nation's ports to a coast cell.
    pub(crate) fn sea_way_from_port(&self, nation: u8, landing: u32) -> Option<Vec<u32>> {
        let ports: Vec<u32> = (0..self.cities.len() as u32)
            .filter(|&c| self.cities[c as usize].owner == nation)
            .filter_map(|c| self.harbour(c))
            .collect();
        if ports.is_empty() {
            return None;
        }
        let mut hit = NONE;
        let step = |c: u32| {
            if ports.contains(&c) {
                Some(100)
            } else {
                self.sea_step(c)
            }
        };
        let reach = path::explore(&self.world.grid, &[landing], step, |c| {
            // Two neighbouring coast cells are not a sea route.
            if ports.contains(&c) {
                hit = c;
            }
            hit != NONE
        });
        if hit == NONE {
            return None;
        }
        let mut way = reach.path(hit)?;
        way.reverse();
        Some(way)
    }

    /// Links a new port to the nation's own ports and the nearest foreign ones.
    pub(crate) fn open_sea_lanes(&mut self, city: u32) {
        let Some(from) = self.harbour(city) else {
            return;
        };
        let owner = self.cities[city as usize].owner;
        let ports: Vec<(u32, u32)> = (0..self.cities.len() as u32)
            .filter(|&c| c != city)
            .filter_map(|c| Some((c, self.harbour(c)?)))
            .collect();
        let step = |c: u32| {
            if ports.iter().any(|p| p.1 == c) {
                Some(100)
            } else {
                self.sea_step(c)
            }
        };
        // Ports are on land, and ships must not cut through them.
        let reach = path::explore(&self.world.grid, &[from], step, |_| false);
        let mut found: Vec<(u32, u32, u32)> = ports
            .iter()
            .filter(|p| reach.cost[p.1 as usize] != u32::MAX)
            .map(|p| (reach.cost[p.1 as usize], p.0, p.1))
            .collect();
        found.sort();
        let trade = &self.content.rules.trade;
        let (mut own, mut foreign) = (trade.own_partners, trade.foreign_partners);
        for (_, other, cell) in found {
            let left = if self.cities[other as usize].owner == owner {
                &mut own
            } else {
                &mut foreign
            };
            if *left == 0 {
                continue;
            }
            let Some(path) = reach.path(cell) else {
                continue;
            };
            if path.len() < 3 {
                continue;
            }
            let inside = &path[1..path.len() - 1];
            if inside.iter().any(|&c| !self.world.is_water(c)) {
                continue;
            }
            *left -= 1;
            let id = self.new_id();
            self.lanes.push(Lane {
                id,
                mode: Mode::Sea,
                a: city,
                b: other,
                path,
                via: Vec::new(),
                open: true,
                built: 1.0,
            });
        }
    }

    fn road_cost(&self, path: &[u32], have: &std::collections::HashSet<u32>) -> f64 {
        path.iter()
            .filter(|c| !have.contains(c))
            .map(|&c| {
                let t = self.world.terrain[c as usize] as usize;
                self.content.terrain[t].road * self.content.rules.road.cost_per_cell
            })
            .sum()
    }

    fn road_cells(&self, nation: u8) -> std::collections::HashSet<u32> {
        self.lanes
            .iter()
            .filter(|l| l.mode == Mode::Road && self.cities[l.a as usize].owner == nation)
            .flat_map(|l| l.path.iter().copied())
            .collect()
    }

    fn road_way(&self, nation: u8, stops: &[u32]) -> Option<Vec<u32>> {
        let have = self.road_cells(nation);
        let step = |c: u32| {
            if self.owner[c as usize] != nation {
                return None;
            }
            let t = self.world.terrain[c as usize] as usize;
            let cost = (self.content.terrain[t].road * 100.0) as u32;
            // Following an existing road is nearly free.
            Some(if have.contains(&c) { 25 } else { cost })
        };
        self.join(stops, step)
    }

    fn join(&self, stops: &[u32], step: impl Fn(u32) -> Option<u32>) -> Option<Vec<u32>> {
        let mut path = vec![*stops.first()?];
        for w in stops.windows(2) {
            let leg = path::find(&self.world.grid, w[0], w[1], &step)?;
            path.extend(&leg[1..]);
        }
        Some(path)
    }

    /// Joins cities that no road reaches yet, one road at a time per nation.
    pub(crate) fn connect_roads(&mut self) {
        let days = self.content.rules.road.days_per_cell;
        for l in &mut self.lanes {
            if l.built < 1.0 {
                l.built = (l.built + 5.0 / (days * l.path.len() as f64)).min(1.0);
            }
        }
        for nation in 0..self.nations.len() as u8 {
            let n = &self.nations[nation as usize];
            let mine: Vec<u32> = (0..self.cities.len() as u32)
                .filter(|&c| self.cities[c as usize].owner == nation)
                .collect();
            if !n.auto_roads || mine.len() < 2 {
                continue;
            }
            // Which cities can already reach each other.
            let mut group: Vec<u32> = (0..self.cities.len() as u32).collect();
            for l in self.lanes.iter().filter(|l| l.mode == Mode::Road) {
                let (a, b) = (group[l.a as usize], group[l.b as usize]);
                group.iter_mut().filter(|g| **g == b).for_each(|g| *g = a);
            }
            let max = self.content.rules.road.max_cells;
            let mut pairs = Vec::new();
            for (i, &a) in mine.iter().enumerate() {
                for &b in &mine[i + 1..] {
                    let (x, y) = (self.cities[a as usize].cell, self.cities[b as usize].cell);
                    let far = self.world.grid.dist(x, y);
                    let joined = group[a as usize] == group[b as usize];
                    if !joined && far < max as f32 {
                        pairs.push((far, a, b, x, y));
                    }
                }
            }
            pairs.sort_by(|p, q| p.0.total_cmp(&q.0));
            let budget = n.money * 0.5;
            for (_, a, b, x, y) in pairs.into_iter().take(3) {
                let Some(path) = self.road_way(nation, &[x, y]) else {
                    continue;
                };
                let cost = self.road_cost(&path, &self.road_cells(nation));
                if path.len() > max || cost > budget || self.pay(nation, cost).is_err() {
                    continue;
                }
                self.nations[nation as usize].this_month.building -= cost;
                let id = self.new_id();
                self.lanes.push(Lane {
                    id,
                    mode: Mode::Road,
                    a,
                    b,
                    path,
                    via: Vec::new(),
                    open: true,
                    built: 0.0,
                });
                let (from, to) = (&self.cities[a as usize].name, &self.cities[b as usize].name);
                let text = format!("Building a road from {from} to {to}");
                self.tell(nation, Tone::Info, x, text);
                break;
            }
        }
    }

    /// Moves a route so that it passes through `via`, in order.
    pub(crate) fn route_via(&mut self, nation: u8, lane: u32, via: Vec<u32>) -> Done {
        let i = self.own_lane(nation, lane)?;
        let l = &self.lanes[i];
        if via.len() > 12 {
            return Err("A route can have up to 12 waypoints".into());
        }
        for &v in &via {
            self.valid(v)?;
        }
        let ends = [l.path[0], l.path[l.path.len() - 1]];
        let mut stops = vec![ends[0]];
        stops.extend(&via);
        stops.push(ends[1]);
        stops.dedup();
        let old = &l.path;
        match l.mode {
            Mode::Sea => {
                if via.iter().any(|&v| !self.world.is_water(v)) {
                    return Err("Ships need waypoints at sea".into());
                }
                let path = self
                    .join(&stops, |c| self.sea_step(c))
                    .ok_or("Ships can't get there")?;
                self.lanes[i].path = path;
            }
            Mode::Road => {
                if via.iter().any(|&v| self.owner[v as usize] != nation) {
                    return Err("Roads must stay on your land".into());
                }
                let path = self
                    .road_way(nation, &stops)
                    .ok_or("A road can't get there")?;
                let cost = self.road_cost(&path, &self.road_cells(nation));
                let new = path.iter().filter(|c| !old.contains(c)).count();
                let built = l.built.min(1.0 - new as f64 / path.len() as f64);
                self.pay(nation, cost)?;
                self.nations[nation as usize].this_month.building -= cost;
                self.lanes[i].path = path;
                self.lanes[i].built = built;
            }
        }
        self.lanes[i].via = via;
        Ok(())
    }

    /// Tops up a city's vehicles to what its buildings support.
    pub(crate) fn supply_vehicles(&mut self, city: u32) {
        let c = &self.cities[city as usize];
        let owner = c.owner;
        let mut missing = Vec::new();
        for b in &c.buildings {
            let k = &self.content.buildings[b.kind];
            let Some(kind) = k.vehicle else { continue };
            let has = |v: &&Vehicle| v.home == city && v.kind == kind;
            let have = self.vehicles.iter().filter(has).count() as u32;
            let want = k.vehicles_per_size * b.size as u32;
            missing.extend((have..want).map(|_| kind));
        }
        for kind in missing {
            let id = self.new_id();
            self.vehicles.push(Vehicle {
                id,
                kind,
                owner,
                home: city,
                place: Place::Docked {
                    city,
                    until: self.tick,
                },
                cargo: None,
                settlers: None,
                earned: 0.0,
            });
        }
    }

    pub(crate) fn move_vehicles(&mut self) {
        let mut landed = Vec::new();
        for i in 0..self.vehicles.len() {
            let kind = &self.content.vehicles[self.vehicles[i].kind];
            let step = kind.speed_kmh / self.world.cell_km as f64;
            match &mut self.vehicles[i].place {
                Place::Docked { city, until } => {
                    if self.tick >= *until {
                        let city = *city;
                        self.dispatch(i, city);
                    }
                }
                Place::Moving { path, at, to } => {
                    *at += step;
                    if *at >= path.len() as f64 - 1.0 {
                        let to = *to;
                        if to == NONE {
                            landed.push(self.vehicles[i].id);
                        } else {
                            self.arrive(i, to);
                        }
                    }
                }
            }
        }
        for id in landed {
            if let Some(i) = self.vehicles.iter().position(|v| v.id == id) {
                let v = self.vehicles.remove(i);
                if let Some(s) = v.settlers {
                    self.land_settlers(v.owner, s);
                }
            }
        }
    }

    /// Hours to turn a vehicle around, which better facilities shorten.
    fn turnaround(&self, city: u32, kind: usize) -> u64 {
        let k = &self.content.vehicles[kind];
        let role = match k.mode {
            Mode::Sea => Role::Port,
            Mode::Road => Role::Center,
        };
        let b = self.cities[city as usize].building(self.content.building(role));
        let level = b.map_or(1, |b| b.facilities) as f64;
        (k.load_days * 24.0 / (1.0 + 0.35 * (level - 1.0))) as u64
    }

    fn arrive(&mut self, i: usize, to: u32) {
        let (owner, kind) = (self.vehicles[i].owner, self.vehicles[i].kind);
        if let Some(cargo) = self.vehicles[i].cargo.take() {
            let city = &self.cities[to as usize];
            let g = cargo.good;
            // Crime takes a small share between ship and market.
            let amount = cargo.amount * (1.0 - 0.15 * city.crime);
            let price = self.price_at(city, g, city.stock[g] + amount / 2.0);
            let sale = amount * price;
            let (host, cell) = (city.owner, city.cell);
            let city = &mut self.cities[to as usize];
            city.stock[g] += amount;
            city.incoming[g] = (city.incoming[g] - cargo.amount).max(0.0);
            let mut profit = sale - cargo.paid;
            if host != owner {
                let tariff = sale * self.content.rules.trade.tariff;
                profit -= tariff;
                let n = &mut self.nations[host as usize];
                n.money += tariff;
                n.this_month.tariffs += tariff;
            }
            let n = &mut self.nations[owner as usize];
            n.money += profit;
            n.this_month.trade += profit;
            self.vehicles[i].earned += profit;
            self.payments.push(Payment {
                nation: owner,
                cell,
                amount: profit,
            });
        }
        let until = self.tick + self.turnaround(to, kind);
        self.vehicles[i].place = Place::Docked { city: to, until };
    }

    /// The most profitable load from one city to another, with its profit.
    /// `spoken_for` is how much of each stock others are on their way to fetch.
    fn best_load(
        &self,
        from: u32,
        to: u32,
        owner: u8,
        room: f64,
        spoken_for: f64,
    ) -> Option<(Cargo, f64)> {
        let (a, b) = (&self.cities[from as usize], &self.cities[to as usize]);
        let mut best: Option<(Cargo, f64)> = None;
        for g in 0..self.content.goods.len() {
            // People keep some of what they need themselves.
            let keep = if self.content.goods[g].demand > 0.0 {
                a.target[g] * 0.4
            } else {
                0.0
            };
            let amount = (a.stock[g] - keep - spoken_for).min(room);
            if amount < room * 0.15 {
                continue;
            }
            let buy = self.price_at(a, g, a.stock[g] - amount / 2.0);
            let there = b.stock[g] + b.incoming[g] + amount / 2.0;
            if there > b.storage(&self.content) {
                continue;
            }
            let mut sell = self.price_at(b, g, there);
            if b.owner != owner {
                sell *= 1.0 - self.content.rules.trade.tariff;
            }
            let profit = (sell - buy) * amount;
            if best.as_ref().is_none_or(|b| profit > b.1) {
                let paid = buy * amount;
                best = Some((
                    Cargo {
                        good: g,
                        amount,
                        paid,
                    },
                    profit,
                ));
            }
        }
        best
    }

    /// Picks the trip that earns the most per day, counting the way back.
    fn dispatch(&mut self, i: usize, city: u32) {
        let v = &self.vehicles[i];
        let kind = &self.content.vehicles[v.kind];
        let trade = &self.content.rules.trade;
        let mut fetching = vec![0.0; self.cities.len()];
        for other in &self.vehicles {
            if let (Place::Moving { to, .. }, None, None) =
                (&other.place, &other.cargo, &other.settlers)
            {
                fetching[*to as usize] += self.content.vehicles[other.kind].capacity;
            }
        }
        let mut best: Option<(f64, usize, u32, Option<Cargo>)> = None;
        let mut way_home = None;
        for (l, lane) in self.lanes.iter().enumerate() {
            if lane.mode != kind.mode || !lane.usable() || !self.lane_safe(lane, v.owner) {
                continue;
            }
            let Some(to) = lane.other(city) else { continue };
            if to == v.home {
                way_home = Some((l, to));
            }
            let km = lane.path.len() as f64 * self.world.cell_km as f64;
            let days = km / kind.speed_kmh / 24.0 + 2.0 * kind.load_days;
            let running = trade.cost_per_1000km * km / 1000.0;
            let out = self.best_load(city, to, v.owner, kind.capacity, 0.0);
            let others = fetching[to as usize];
            let back = self
                .best_load(to, city, v.owner, kind.capacity, others)
                .map_or(0.0, |b| b.1 - running);
            let (cargo, out) = match out {
                Some((c, p)) if p - running > trade.min_profit => (Some(c), p - running),
                _ => (None, -running),
            };
            // A trip home counts for more, so vehicles don't drift away.
            let home = if to == v.home { 1.3 } else { 1.0 };
            let worth = (out.max(0.0) + 0.45 * back.max(0.0)) * home / days;
            let good = cargo.is_some() || back > 3.0 * trade.min_profit;
            if good && best.as_ref().is_none_or(|b| worth > b.0) {
                best = Some((worth, l, to, cargo));
            }
        }
        let choice = match best {
            Some((_, l, to, cargo)) => Some((l, to, cargo)),
            None if city != v.home => way_home.map(|(l, to)| (l, to, None)),
            None => None,
        };
        let Some((l, to, cargo)) = choice else {
            // Look again tomorrow.
            let until = self.tick + 24;
            self.vehicles[i].place = Place::Docked { city, until };
            return;
        };
        let lane = &self.lanes[l];
        let mut path = lane.path.clone();
        if lane.a != city {
            path.reverse();
        }
        let km = path.len() as f64 * self.world.cell_km as f64;
        let mut cargo = cargo;
        if let Some(c) = &mut cargo {
            self.cities[city as usize].stock[c.good] -= c.amount;
            self.cities[to as usize].incoming[c.good] += c.amount;
            c.paid += trade.cost_per_1000km * km / 1000.0;
        }
        self.vehicles[i].cargo = cargo;
        self.vehicles[i].place = Place::Moving { path, at: 0.0, to };
    }
}
