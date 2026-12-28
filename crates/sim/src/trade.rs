//! Routes, and the vehicles that carry goods along them.

use crate::content::{Mode, Role};
use crate::diplomacy::Ledger;
use crate::game::*;
use crate::grid::NONE;
use crate::path;
use glam::Vec3;
use std::collections::HashMap;

impl Game {
    /// Water costs more next to land, so ships keep a little off the coast.
    fn sea_step(&self, c: u32) -> Option<u32> {
        if !self.world.is_water(c) {
            return None;
        }
        let shore = self.world.grid.near(c).any(|n| !self.world.is_water(n));
        // Ice that comes every winter is worth a detour.
        let ice = if self.freezes(c) { 120 } else { 0 };
        Some(ice + if shore { 135 } else { 100 })
    }

    fn port_size(&self, city: u32) -> u8 {
        let port = self.cities[city as usize].port(&self.content);
        port.map_or(0, |b| b.size)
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
                level: 0,
                rise: None,
                danger: 0.0,
            });
        }
    }

    /// The price of a road of some level, less what already lies there.
    pub fn road_cost(&self, path: &[u32], level: u8, have: &HashMap<u32, u8>) -> f64 {
        let r = &self.content.rules.road;
        let of = |n: u8| r.levels[n as usize].cost;
        path.iter()
            .map(|c| {
                let share = match have.get(c) {
                    Some(&l) => (of(level) - of(l)).max(0.0),
                    None => of(level),
                };
                let t = self.world.terrain[*c as usize] as usize;
                self.content.terrain[t].road * r.cost_per_cell * share
            })
            .sum()
    }

    /// The best road of a nation's own on every cell that has one.
    pub fn road_cells(&self, nation: u8) -> HashMap<u32, u8> {
        let mut all = HashMap::new();
        let mine = |l: &&Lane| l.mode == Mode::Road && self.cities[l.a as usize].owner == nation;
        let lanes = self.lanes.iter().filter(mine).map(|l| (&l.path, l.level));
        let tracks = self.tracks.iter().filter(|t| t.owner == nation);
        for (path, level) in lanes.chain(tracks.map(|t| (&t.path, t.level))) {
            for &c in path {
                let l = all.entry(c).or_insert(level);
                *l = level.max(*l);
            }
        }
        all
    }

    pub fn road_way(&self, nation: u8, stops: &[u32]) -> Option<Vec<u32>> {
        let have = self.road_cells(nation);
        let step = |c: u32| {
            if self.owner[c as usize] != nation || self.world.is_water(c) {
                return None;
            }
            let t = self.world.terrain[c as usize] as usize;
            let cost = (self.content.terrain[t].road * 100.0) as u32;
            // Following an existing road is nearly free.
            Some(if have.contains_key(&c) { 25 } else { cost })
        };
        self.join(stops, step)
    }

    fn city_on(&self, nation: u8, cell: u32) -> Option<u32> {
        let here = |c: &City| c.cell == cell && c.owner == nation;
        self.cities.iter().position(here).map(|c| c as u32)
    }

    /// The way and price of a road, for the interface to show beforehand.
    pub fn plan_road(
        &self,
        nation: u8,
        from: u32,
        to: u32,
        level: u8,
    ) -> Result<(Vec<u32>, f64), String> {
        self.valid(from)?;
        self.valid(to)?;
        if level as usize >= self.content.rules.road.levels.len() {
            return Err("No such road".into());
        }
        if from == to {
            return Err("A road needs two ends".into());
        }
        if self.owner[from as usize] != nation {
            return Err("Roads must start on your land".into());
        }
        // A road may cross the border to a city of a nation at peace.
        let host = self.owner[to as usize];
        let abroad = host != nation;
        if abroad && !self.cities.iter().any(|c| c.cell == to && c.owner == host) {
            return Err("Roads must stay on your land, or lead to a city abroad".into());
        }
        if abroad && self.at_war(nation, host) {
            return Err("You are at war with them".into());
        }
        if abroad && self.city_on(nation, from).is_none() {
            return Err("A road to another nation starts in one of your cities".into());
        }
        let way = match abroad {
            true => self.border_way(nation, from, to),
            false => self.road_way(nation, &[from, to]),
        };
        let path = way.ok_or("A road can't get there over this land")?;
        let cost = self.road_cost(&path, level, &self.road_cells(nation));
        if cost <= 0.0 && self.lane_between(nation, from, to).is_none() {
            let linked = self.city_on(nation, from).zip(self.city_on(nation, to));
            if linked.is_none() {
                return Err("There is a road like that already".into());
            }
        }
        Ok((path, cost))
    }

    fn lane_between(&self, nation: u8, from: u32, to: u32) -> Option<usize> {
        let host = self.owner[to as usize];
        let (a, b) = self.city_on(nation, from).zip(self.city_on(host, to))?;
        self.lanes
            .iter()
            .position(|l| l.mode == Mode::Road && [(l.a, l.b), (l.b, l.a)].contains(&(a, b)))
    }

    pub(crate) fn build_road(
        &mut self,
        nation: u8,
        from: u32,
        to: u32,
        ends: [Option<Vec3>; 2],
        level: u8,
    ) -> Done {
        let (path, cost) = self.plan_road(nation, from, to, level)?;
        if let Some(l) = self.lane_between(nation, from, to) {
            let l = &self.lanes[l];
            if level <= l.level {
                return Err("These cities have a road like that already".into());
            }
            let id = l.id;
            return self.upgrade_road(nation, id, level);
        }
        let ends = [self.spot_in(from, ends[0])?, self.spot_in(to, ends[1])?];
        self.pay(nation, cost)?;
        self.nations[nation as usize].this_month.building -= cost;
        let id = self.new_id();
        let host = self.owner[to as usize];
        if let Some((a, b)) = self.city_on(nation, from).zip(self.city_on(host, to)) {
            self.lanes.push(Lane {
                id,
                mode: Mode::Road,
                a,
                b,
                path,
                via: Vec::new(),
                open: true,
                built: 0.0,
                level,
                rise: None,
                danger: 0.0,
            });
        } else {
            self.tracks.push(Track {
                id,
                owner: nation,
                path,
                ends,
                built: 0.0,
                level,
                rise: None,
            });
        }
        Ok(())
    }

    /// What a better level of a road costs, by the id of its route or track.
    pub fn road_upgrade_to(&self, id: u32, to: u8) -> Option<f64> {
        let (path, level) = self.road_of(id)?;
        if to <= level || to as usize >= self.content.rules.road.levels.len() {
            return None;
        }
        let have = path.iter().map(|&c| (c, level)).collect();
        Some(self.road_cost(path, to, &have))
    }

    /// The next level of a road and what it costs.
    pub fn road_upgrade(&self, id: u32) -> Option<(u8, f64)> {
        let next = self.road_of(id)?.1 + 1;
        Some((next, self.road_upgrade_to(id, next)?))
    }

    fn road_of(&self, id: u32) -> Option<(&Vec<u32>, u8)> {
        let lane = self.lane(id).filter(|l| l.mode == Mode::Road);
        match self.tracks.iter().find(|t| t.id == id) {
            Some(t) => Some((&t.path, t.level)),
            None => lane.map(|l| (&l.path, l.level)),
        }
    }

    /// The next level of a road, if the cities at its ends are big enough for it.
    pub(crate) fn worth_upgrade(&self, l: &Lane) -> Option<(u8, f64)> {
        let (level, cost) = self.road_upgrade(l.id)?;
        let size = |c: u32| self.cities[c as usize].buildings[0].size;
        let town = self.content.rules.road.levels[level as usize].town;
        (size(l.a).min(size(l.b)) >= town).then_some((level, cost))
    }

    pub(crate) fn upgrade_road(&mut self, nation: u8, id: u32, to: u8) -> Done {
        let track = self.tracks.iter().position(|t| t.id == id);
        let lane = match track {
            Some(t) if self.tracks[t].owner != nation => {
                return Err("That is not your road".into());
            }
            Some(_) => 0,
            None => self.own_lane(nation, id)?,
        };
        let cost = self
            .road_upgrade_to(id, to)
            .ok_or("It is as good as it gets")?;
        let (built, rise) = match track {
            Some(t) => (self.tracks[t].built, self.tracks[t].rise),
            None => (self.lanes[lane].built, self.lanes[lane].rise),
        };
        if built < 1.0 || rise.is_some() {
            return Err("It is being worked on".into());
        }
        self.pay(nation, cost)?;
        self.nations[nation as usize].this_month.building -= cost;
        let rise = Some(Rise { to, done: 0.0 });
        match track {
            Some(t) => self.tracks[t].rise = rise,
            None => self.lanes[lane].rise = rise,
        }
        Ok(())
    }

    pub(crate) fn remove_road(&mut self, nation: u8, id: u32) -> Done {
        let mine = |t: &Track| t.id == id && t.owner == nation;
        let i = self.tracks.iter().position(mine);
        self.tracks.remove(i.ok_or("That is not your road")?);
        self.refresh_roads();
        Ok(())
    }

    /// Five days of road work.
    fn work_on_roads(&mut self) {
        let r = &self.content.rules.road;
        let step = |built: &mut f64, level: &mut u8, rise: &mut Option<Rise>, cells: usize| {
            let pace = |l: u8| {
                let days = r.levels[l as usize].days * r.days_per_cell;
                5.0 / (days * cells as f64).max(0.1)
            };
            if *built < 1.0 {
                *built = (*built + pace(*level)).min(1.0);
            } else if let Some(r) = rise {
                r.done += pace(r.to);
                if r.done >= 1.0 {
                    *level = r.to;
                    *rise = None;
                }
            }
        };
        for l in self.lanes.iter_mut().filter(|l| l.mode == Mode::Road) {
            step(&mut l.built, &mut l.level, &mut l.rise, l.path.len());
        }
        for t in &mut self.tracks {
            step(&mut t.built, &mut t.level, &mut t.rise, t.path.len());
            // Land that changes hands takes its roads along.
            let o = self.owner[t.path[t.path.len() / 2] as usize];
            t.owner = if o == NOBODY { t.owner } else { o };
        }
        self.refresh_roads();
    }

    /// Computer nations improve the road their trucks use most.
    fn improve_roads(&mut self) {
        let (least, share) = {
            let r = &self.content.rules.road;
            (r.auto_money, r.auto_share)
        };
        for i in 0..self.nations.len() {
            let n = &self.nations[i];
            if !n.auto_roads || n.fallen || n.money < least {
                continue;
            }
            let limit = n.money * share;
            let busy = |l: &&Lane| l.rise.is_some() || l.built < 1.0;
            let mine =
                |l: &&Lane| l.mode == Mode::Road && self.cities[l.a as usize].owner == i as u8;
            let working = self.lanes.iter().filter(mine).filter(busy).count();
            // Bigger road nets are worked on in several places at once.
            if working > self.lanes.iter().filter(mine).count() / 10 {
                continue;
            }
            let people = |l: &Lane| {
                self.cities[l.a as usize].population + self.cities[l.b as usize].population
            };
            let pick = self
                .lanes
                .iter()
                .filter(mine)
                .filter(|l| !busy(l))
                .filter(|l| self.worth_upgrade(l).is_some_and(|u| u.1 < limit))
                .max_by(|a, b| people(a).total_cmp(&people(b)))
                .map(|l| (l.id, l.level + 1));
            if let Some((id, to)) = pick {
                let _ = self.apply(i as u8, Command::UpgradeRoad { id, to });
            }
        }
    }

    /// How fast a vehicle goes where it is, in km/h.
    pub fn vehicle_speed(&self, v: &Vehicle) -> f64 {
        let k = &self.content.vehicles[v.kind];
        let better = match &v.place {
            Place::Moving { path, at, .. } if k.mode == Mode::Road => {
                let c = path[(*at as usize).min(path.len() - 1)];
                self.road_at(c).map_or(1.0, |r| r.speed)
            }
            _ => 1.0,
        };
        let slowed = match &v.place {
            Place::Moving { path, at, .. } => {
                let c = path[(*at as usize).min(path.len() - 1)];
                self.sky_effect(self.world.grid.pos[c as usize], |s| match k.mode {
                    Mode::Road => s.march,
                    Mode::Sea => s.sail,
                    Mode::Air => s.fly,
                })
            }
            _ => 1.0,
        };
        let slowed = match &v.place {
            Place::Moving { path, at, .. }
                if self.frozen[path[(*at as usize).min(path.len() - 1)] as usize] =>
            {
                slowed * self.content.rules.ice.channel_speed
            }
            _ => slowed,
        };
        let science = self.science(v.owner);
        k.speed_kmh * better * slowed as f64 * science.bonus(crate::tech::Bonus::Transport)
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
        self.work_on_roads();
        if self.day().is_multiple_of(30) {
            self.improve_roads();
            for nation in 0..self.nations.len() as u8 {
                self.link_neighbours(nation);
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
            let budget = n.money * 0.5;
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
            let mut joined = false;
            for (_, a, b, x, y) in pairs.into_iter().take(3) {
                let Some(path) = self.road_way(nation, &[x, y]) else {
                    continue;
                };
                let cost = self.road_cost(&path, 0, &self.road_cells(nation));
                if path.len() > max || cost > budget || self.pay(nation, cost).is_err() {
                    continue;
                }
                self.add_road(nation, a, b, path, cost);
                joined = true;
                break;
            }
            if joined || !self.day().is_multiple_of(15) {
                continue;
            }
            // All of them are joined, so make a web of it.
            let Some((a, b)) = self.missing_link(nation) else {
                continue;
            };
            let [x, y] = [a, b].map(|c| self.cities[c as usize].cell);
            let Some(path) = self.own_way(nation, x, y) else {
                continue;
            };
            let cost = self.road_cost(&path, 0, &self.road_cells(nation));
            if path.len() <= max && cost < budget * 0.4 && self.pay(nation, cost).is_ok() {
                self.add_road(nation, a, b, path, cost);
            }
        }
        self.refresh_web();
    }

    /// Starts a road between two cities that has been paid for.
    fn add_road(&mut self, nation: u8, a: u32, b: u32, path: Vec<u32>, cost: f64) {
        self.nations[nation as usize].this_month.building -= cost;
        let id = self.new_id();
        let cell = path[0];
        self.lanes.push(Lane {
            id,
            mode: Mode::Road,
            a,
            b,
            path,
            via: Vec::new(),
            open: true,
            built: 0.0,
            level: 0,
            rise: None,
            danger: 0.0,
        });
        let (from, to) = (&self.cities[a as usize].name, &self.cities[b as usize].name);
        let text = format!("Building a road from {from} to {to}");
        self.tell(nation, Tone::Info, cell, text);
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
            Mode::Air => return Err("Aircraft fly the shortest way".into()),
            Mode::Road => {
                if self.cities[l.a as usize].owner != self.cities[l.b as usize].owner {
                    return Err("A road across a border can't be moved".into());
                }
                if via.iter().any(|&v| self.owner[v as usize] != nation) {
                    return Err("Roads must stay on your land".into());
                }
                let path = self
                    .road_way(nation, &stops)
                    .ok_or("A road can't get there")?;
                let cost = self.road_cost(&path, l.level, &self.road_cells(nation));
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
        // Well connected cities have work for more trucks.
        let truck = self
            .content
            .vehicles
            .iter()
            .position(|v| v.mode == Mode::Road);
        let mut more = (c.linked * self.content.rules.road.web.trucks).round() as usize;
        for b in &c.buildings {
            let k = &self.content.buildings[b.kind];
            let Some(small) = k.vehicle else { continue };
            let kinds = &self.content.vehicles;
            // Each size level brings the biggest that fits a port of that size,
            // and good facilities serve a few small ones more.
            let mut want = vec![small; b.facilities.saturating_sub(1) as usize];
            want.truncate(k.vehicles_per_size as usize * b.size as usize);
            for level in 1..=b.size {
                let fits = k.bigger.iter().filter(|&&v| kinds[v].berth <= level);
                let kind = *fits.max_by_key(|&&v| kinds[v].berth).unwrap_or(&small);
                want.extend((0..k.vehicles_per_size).map(|_| kind));
            }
            if Some(small) == truck {
                want.extend(vec![small; std::mem::take(&mut more)]);
            }
            let mine = self.vehicles.iter().filter(|v| v.home == city && !v.extra);
            for v in mine {
                if let Some(i) = want.iter().position(|&w| w == v.kind) {
                    want.swap_remove(i);
                }
            }
            missing.extend(want);
        }
        for kind in missing {
            let v = self.new_vehicle(kind, owner, city);
            self.vehicles.push(v);
        }
    }

    pub(crate) fn move_vehicles(&mut self) {
        let mut landed = Vec::new();
        for i in 0..self.vehicles.len() {
            let step = self.vehicle_speed(&self.vehicles[i]) / self.world.cell_km as f64;
            match &mut self.vehicles[i].place {
                Place::Docked { city, until } => {
                    let (city, until) = (*city, *until);
                    let port = self.cities[city as usize].port(&self.content);
                    let mode = self.content.vehicles[self.vehicles[i].kind].mode;
                    let shut = port.is_some_and(|p| p.broken > 0.0) && mode == Mode::Sea;
                    if self.tick >= until && !shut {
                        match mode {
                            Mode::Air => self.fly_out(i, city),
                            _ => self.dispatch(i, city),
                        }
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
            Mode::Air => Role::Airport,
        };
        let at = |b: &&Building| self.content.buildings[b.kind].role == role;
        let b = self.cities[city as usize].buildings.iter().find(at);
        let level = b.map_or(1, |b| b.facilities) as f64;
        (k.load_days * 24.0 / (1.0 + 0.35 * (level - 1.0))) as u64
    }

    fn arrive(&mut self, i: usize, to: u32) {
        let (owner, kind) = (self.vehicles[i].owner, self.vehicles[i].kind);
        if self.vehicles[i].people > 0.0 {
            self.let_out(i, to);
        }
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
            city.turnover += sale / 30.0;
            city.incoming[g] = (city.incoming[g] - cargo.amount).max(0.0);
            let mut profit = sale - cargo.paid;
            if host != owner {
                let tariff = sale * self.tariff(host, owner);
                profit -= tariff;
                let n = &mut self.nations[host as usize];
                n.money += tariff;
                n.this_month.tariffs += tariff;
                // Trade makes friends.
                let by = self.content.rules.spies.trade;
                self.change_trust(host, owner, by);
                self.change_trust(owner, host, by);
                let state = self.vehicles[i].firm.is_none() as u8 as f64;
                let mine = Ledger {
                    sales: sale,
                    profit: profit * state,
                    firms: profit * (1.0 - state),
                    tariffs: 0.0,
                };
                self.book(owner, host, mine);
                let tariffs = tariff;
                self.book(
                    host,
                    owner,
                    Ledger {
                        tariffs,
                        ..Ledger::default()
                    },
                );
            }
            let firm = self.vehicles[i].firm;
            self.earn(firm, owner, profit);
            if firm.is_none() {
                self.nations[owner as usize].this_month.trade += profit;
            }
            self.vehicles[i].earned += profit;
            if firm.is_none() {
                self.payments.push(Payment {
                    nation: owner,
                    cell,
                    amount: profit,
                });
            }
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
                sell *= 1.0 - self.tariff(b.owner, owner);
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
            // The ice is looked at last: it takes a walk along the whole route.
            if lane.mode != kind.mode || !lane.usable() {
                continue;
            }
            let Some(to) = lane.other(city) else { continue };
            if self.icebound(lane) {
                continue;
            }
            // War scares off many, but never all of the trade.
            let room = kind.capacity * self.lane_share(lane, v.owner);
            if room <= 0.0 || (kind.berth > 1 && self.port_size(to) < kind.berth) {
                continue;
            }
            if to == v.home {
                way_home = Some((l, to));
            }
            let km = lane.path.len() as f64 * self.world.cell_km as f64;
            let speed = match lane.mode {
                Mode::Road => self.content.rules.road.levels[lane.level as usize].speed,
                _ => 1.0,
            };
            // Good connections make it easy to find a load for the next leg.
            let eager = match lane.mode {
                Mode::Road => {
                    let both = self.cities[city as usize].linked + self.cities[to as usize].linked;
                    1.0 - self.content.rules.road.web.eager * both / 2.0
                }
                _ => 1.0,
            };
            let least = trade.min_profit * eager;
            let days = km / (kind.speed_kmh * speed) / 24.0 + 2.0 * kind.load_days;
            let running = trade.cost_per_1000km * kind.running * km / 1000.0;
            let out = self.best_load(city, to, v.owner, room, 0.0);
            let others = fetching[to as usize];
            let back = self
                .best_load(to, city, v.owner, room, others)
                .map_or(0.0, |b| b.1 - running);
            let (cargo, out) = match out {
                Some((c, p)) if p - running > least => (Some(c), p - running),
                _ => (None, -running),
            };
            // A trip home counts for more, so vehicles don't drift away.
            let home = if to == v.home { 1.3 } else { 1.0 };
            let worth = (out.max(0.0) + 0.45 * back.max(0.0)) * home / days;
            let good = cargo.is_some() || back > 3.0 * least;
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
            self.cities[city as usize].turnover += c.paid / 30.0;
            self.cities[to as usize].incoming[c.good] += c.amount;
            c.paid += trade.cost_per_1000km * kind.running * km / 1000.0;
        }
        self.vehicles[i].cargo = cargo;
        self.vehicles[i].place = Place::Moving { path, at: 0.0, to };
    }
}
