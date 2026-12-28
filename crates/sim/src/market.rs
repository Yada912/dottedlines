//! What makes a city rich and content, how people travel, and what war does to
//! trade. Every sum here is a list of causes, so the game can show them.

use crate::content::{Mode, Role};
use crate::diplomacy::Ledger;
use crate::game::*;
use crate::grid::NONE;
use crate::path;
use serde::{Deserialize, Serialize};

/// See `[market]` in `data/rules.toml`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarketRules {
    pub workers: f64,
    pub land_jobs: f64,
    pub power: f64,
    pub power_work: f64,
    pub power_trade: f64,
    pub power_visitors: f64,
    pub power_roads: f64,
    pub power_tax: f64,
    pub power_firms: f64,
    pub power_crime: f64,
    pub trade_per_1000: f64,
    pub travel: f64,
    pub fare: f64,
    pub war_cut: f64,
    pub war_deepest: f64,
    pub war_months: f64,
    pub war_losses: f64,
    pub border_km: f32,
    pub border_roads: usize,
}

/// A cause and how much it adds or takes.
pub type Parts = Vec<(&'static str, f64)>;

pub fn total(parts: &Parts) -> f64 {
    parts.iter().map(|p| p.1).sum()
}

impl Game {
    /// Thousands of people a city has work for.
    pub fn jobs(&self, c: &City) -> f64 {
        let r = &self.content.rules;
        let fields = (c.population * r.city.cells_per_1000).min(c.cells as f64);
        let of = |b: &Building| self.content.buildings[b.kind].jobs * b.size as f64;
        fields * r.market.land_jobs + c.buildings.iter().map(of).sum::<f64>()
    }

    /// The share of those who want work that have it.
    pub fn employment(&self, c: &City) -> f64 {
        let seek = c.population * self.content.rules.market.workers;
        (self.jobs(c) / seek.max(0.1)).min(1.0)
    }

    /// What decides how much people can buy. 1 is usual.
    pub fn power_parts(&self, c: &City) -> Parts {
        let r = &self.content.rules.market;
        let trade = c.turnover / (c.population * r.trade_per_1000).max(1.0);
        let guests = c.visitors / (c.population * r.travel).max(0.1);
        vec![
            ("Usual", r.power),
            ("Work for people", r.power_work * self.employment(c)),
            ("Goods passing through", r.power_trade * trade.min(1.0)),
            ("Roads and rails", r.power_roads * c.linked),
            ("Visitors", r.power_visitors * guests.min(1.0)),
            ("Focus of the province", self.focus_gain(c, |f| f.wealth)),
            ("Companies", r.power_firms * self.private_work(c)),
            ("Tax on wages", -r.power_tax * c.tax),
            ("Other taxes", -self.dues_take(c, |l| l.wealth)),
            ("Crime", -r.power_crime * c.crime),
        ]
    }

    /// What decides how happy people are, from 0 to 1.
    pub fn mood_parts(&self, c: &City) -> Parts {
        let ease =
            |b: &Building| self.content.buildings[b.kind].facilities_comfort * b.facilities as f64;
        vec![
            ("Usual", 0.48),
            ("Food", 0.22 * c.food_met),
            ("Comforts", 0.24 * c.comfort_met),
            ("Facilities", c.buildings.iter().map(ease).sum()),
            ("Wealth", 0.12 * (c.power - 1.0)),
            ("People without work", -0.10 * (1.0 - self.employment(c))),
            ("Tax on wages", -1.1 * c.tax),
            ("Other taxes", -self.dues_take(c, |l| l.mood)),
            ("Crime", -0.5 * c.crime),
        ]
    }

    pub fn crime_parts(&self, c: &City) -> Parts {
        vec![
            ("Usual", 0.10),
            (
                "Size of the city",
                0.5 * c.population / (c.population + 400.0),
            ),
            ("Unhappy people", 0.3 * (0.6 - c.happiness)),
            ("People without work", 0.08 * (1.0 - self.employment(c))),
            ("Security", -0.45 * c.security),
            ("Well governed", -self.content.rules.govern.crime * c.ruled),
        ]
    }

    /// Lets buying power follow its causes, and people pack their bags.
    pub(crate) fn run_market(&self, c: &mut City) {
        let power = total(&self.power_parts(c)).clamp(0.2, 2.0);
        c.power += (power - c.power) * 0.03;
        // Averages of about a month.
        c.turnover *= 1.0 - 1.0 / 30.0;
        c.visitors *= 1.0 - 1.0 / 30.0;
        let daily = self.travellers(c);
        c.waiting = (c.waiting + daily).min(daily * 12.0);
    }

    /// People who want to fly somewhere, each day.
    pub fn travellers(&self, c: &City) -> f64 {
        c.population * self.content.rules.market.travel * c.power
    }

    /// The part of the trade between two nations that their war cuts off.
    pub fn war_cut(&self, a: u8, b: u8) -> f64 {
        let Some(w) = self.wars.iter().find(|w| w.between(a, b)) else {
            return 0.0;
        };
        let r = &self.content.rules.market;
        let time = (self.day() - w.since) as f64 / 30.0 / r.war_months;
        let deep = (0.5 * time.min(1.0) + w.lost as f64 / r.war_losses).min(1.0);
        r.war_cut + (r.war_deepest - r.war_cut) * deep
    }

    /// The share of its usual load a merchant can still carry on a route.
    pub(crate) fn lane_share(&self, lane: &Lane, owner: u8) -> f64 {
        if lane.a == NONE || lane.b == NONE {
            return 0.0;
        }
        let [a, b] = [lane.a, lane.b].map(|c| self.cities[c as usize].owner);
        let cut = self
            .trade_cut(a, b)
            .max(self.trade_cut(a, owner))
            .max(self.trade_cut(b, owner));
        match lane.mode {
            Mode::Air if cut > 0.0 => 0.0,
            _ => 1.0 - cut,
        }
    }

    fn airport(&self, city: u32) -> Option<&Building> {
        let c = &self.cities[city as usize];
        let is = |b: &&Building| b.size > 0 && self.content.buildings[b.kind].role == Role::Airport;
        c.buildings.iter().find(is)
    }

    /// Links a new airport to others: the big and the near ones first.
    pub(crate) fn open_air_routes(&mut self, city: u32) {
        let Some(from) = self.airport(city).map(|b| b.cell) else {
            return;
        };
        let owner = self.cities[city as usize].owner;
        let mut found: Vec<(f64, u32, u32)> = (0..self.cities.len() as u32)
            .filter(|&c| c != city)
            .filter_map(|c| {
                let cell = self.airport(c)?.cell;
                let far = self.world.grid.dist(from, cell) as f64;
                let people = self.cities[c as usize].population;
                // Nobody flies to the next town.
                (far >= 4.0).then_some((people / (far + 12.0), c, cell))
            })
            .collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let trade = &self.content.rules.trade;
        let (mut own, mut foreign) = (trade.own_partners, trade.foreign_partners);
        for (_, other, cell) in found {
            let left = match self.cities[other as usize].owner == owner {
                true => &mut own,
                false => &mut foreign,
            };
            if *left == 0 {
                continue;
            }
            *left -= 1;
            let path = self.straight(from, cell);
            self.add_lane(Mode::Air, city, other, path);
        }
    }

    fn add_lane(&mut self, mode: Mode, a: u32, b: u32, path: Vec<u32>) {
        let id = self.new_id();
        self.lanes.push(Lane {
            id,
            mode,
            a,
            b,
            path,
            via: Vec::new(),
            open: true,
            built: if mode == Mode::Road { 0.0 } else { 1.0 },
            level: 0,
            rise: None,
            danger: 0.0,
        });
    }

    /// The cells below a straight flight.
    fn straight(&self, from: u32, to: u32) -> Vec<u32> {
        let grid = &self.world.grid;
        let [p, q] = [from, to].map(|c| grid.pos[c as usize]);
        let steps = grid.dist(from, to).ceil().max(1.0) as u32;
        let mut path = vec![from];
        for i in 1..=steps {
            let mut at = p.lerp(q, i as f32 / steps as f32);
            if grid.is_globe() {
                at = at.normalize_or(p);
            }
            let next = grid.nearest(at, *path.last().unwrap());
            if path.last() != Some(&next) {
                path.push(next);
            }
        }
        if path.last() != Some(&to) {
            path.push(to);
        }
        path
    }

    /// Sends an airliner where it earns the most.
    pub(crate) fn fly_out(&mut self, i: usize, city: u32) {
        let v = &self.vehicles[i];
        let k = &self.content.vehicles[v.kind];
        let here = &self.cities[city as usize];
        let storm = self.sky_at(here.pos);
        let storm = storm.is_some_and(|(s, d)| self.content.skies[s.kind].grounds && d > 0.5);
        let r = &self.content.rules;
        let people = k.capacity.min(here.waiting);
        let mut best: Option<(f64, usize, u32)> = None;
        for (l, lane) in self.lanes.iter().enumerate() {
            if storm || lane.mode != Mode::Air || !lane.usable() {
                continue;
            }
            let Some(to) = lane.other(city) else { continue };
            if self.lane_share(lane, v.owner) <= 0.0 {
                continue;
            }
            let km = lane.path.len() as f64 * self.world.cell_km as f64;
            let days = km / k.speed_kmh / 24.0 + 2.0 * k.load_days;
            let back = k.capacity.min(self.cities[to as usize].waiting);
            let home = if to == v.home { 1.5 } else { 1.0 };
            let worth = (people + 0.5 * back) * km * home / days;
            let full = people >= 0.4 * k.capacity || (city != v.home && to == v.home);
            if full && best.is_none_or(|b| worth > b.0) {
                best = Some((worth, l, to));
            }
        }
        let Some((_, l, to)) = best else {
            let until = self.tick + 12;
            self.vehicles[i].place = Place::Docked { city, until };
            return;
        };
        let lane = &self.lanes[l];
        let mut path = lane.path.clone();
        if lane.a != city {
            path.reverse();
        }
        let thousand_km = path.len() as f64 * self.world.cell_km as f64 / 1000.0;
        let costs = r.trade.cost_per_1000km * k.running * thousand_km;
        self.vehicles[i].fares = people * r.market.fare * thousand_km - costs;
        self.vehicles[i].people = people;
        self.cities[city as usize].waiting -= people;
        self.vehicles[i].place = Place::Moving { path, at: 0.0, to };
    }

    /// People get off, and spend their money in the city.
    pub(crate) fn let_out(&mut self, i: usize, to: u32) {
        let v = &mut self.vehicles[i];
        let people = std::mem::take(&mut v.people);
        let mut fares = std::mem::take(&mut v.fares);
        let owner = v.owner;
        let c = &mut self.cities[to as usize];
        // Kept as an average per day.
        c.visitors += people / 30.0;
        let (host, cell) = (c.owner, c.cell);
        if host != owner && fares > 0.0 {
            let tariff = fares * self.tariff(host, owner);
            fares -= tariff;
            let n = &mut self.nations[host as usize];
            n.money += tariff;
            n.this_month.tariffs += tariff;
            let by = self.content.rules.spies.trade;
            self.change_trust(host, owner, by);
            self.change_trust(owner, host, by);
            let state = self.vehicles[i].firm.is_none() as u8 as f64;
            let mine = Ledger {
                sales: fares + tariff,
                profit: fares * state,
                firms: fares * (1.0 - state),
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
        self.earn(firm, owner, fares);
        self.vehicles[i].earned += fares;
        if firm.is_some() {
            return;
        }
        self.nations[owner as usize].this_month.flights += fares;
        self.payments.push(Payment {
            nation: owner,
            cell,
            amount: fares,
        });
    }

    /// The way of a road to a city in another nation, over the land of both.
    pub fn border_way(&self, nation: u8, from: u32, to: u32) -> Option<Vec<u32>> {
        let host = self.owner[to as usize];
        let have = self.road_cells(nation);
        path::find(&self.world.grid, from, to, |c| {
            let o = self.owner[c as usize];
            if (o != nation && o != host) || self.world.is_water(c) {
                return None;
            }
            let t = self.world.terrain[c as usize] as usize;
            let cost = (self.content.terrain[t].road * 100.0) as u32;
            Some(if have.contains_key(&c) { 25 } else { cost })
        })
    }

    /// Nations at peace link their towns across the border, so trucks can trade.
    pub(crate) fn link_neighbours(&mut self, nation: u8) {
        let r = &self.content.rules;
        let reach = r.market.border_km / self.world.cell_km;
        let n = &self.nations[nation as usize];
        if !n.auto_roads || n.fallen {
            return;
        }
        let owner = |c: u32| self.cities[c as usize].owner;
        let foreign = |l: &&Lane| l.mode == Mode::Road && owner(l.a) != owner(l.b);
        let mut best: Option<(f32, u32, u32)> = None;
        for a in (0..self.cities.len() as u32).filter(|&c| owner(c) == nation) {
            for b in 0..self.cities.len() as u32 {
                let them = owner(b);
                if them == nation
                    || self.at_war(nation, them)
                    || self.embargo(nation, them)
                    || self.trust(nation, them) < -20.0
                {
                    continue;
                }
                let [x, y] = [a, b].map(|c| self.cities[c as usize].cell);
                let far = self.world.grid.dist(x, y);
                let near = best.is_none_or(|b| far < b.0) && far < reach;
                if !near || self.world.region[x as usize] != self.world.region[y as usize] {
                    continue;
                }
                let pair = |l: &&Lane| {
                    let (p, q) = (owner(l.a), owner(l.b));
                    (p == nation && q == them) || (p == them && q == nation)
                };
                let same = |l: &&Lane| l.other(a) == Some(b);
                let all = || self.lanes.iter().filter(foreign);
                if all().filter(pair).count() < r.market.border_roads && !all().any(|l| same(&l)) {
                    best = Some((far, a, b));
                }
            }
        }
        let Some((_, a, b)) = best else { return };
        let [x, y] = [a, b].map(|c| self.cities[c as usize].cell);
        let Some(path) = self.border_way(nation, x, y) else {
            return;
        };
        let cost = self.road_cost(&path, 0, &self.road_cells(nation));
        if path.len() as f32 > reach * 1.6
            || cost > self.nations[nation as usize].money * 0.3
            || self.pay(nation, cost).is_err()
        {
            return;
        }
        self.nations[nation as usize].this_month.building -= cost;
        self.add_lane(Mode::Road, a, b, path);
        let [from, to] = [a, b].map(|c| self.cities[c as usize].name.clone());
        let text = format!("Building a trade road from {from} to {to}");
        self.tell(nation, Tone::Info, x, text);
    }

    /// An airport for a town that has enough travellers for one.
    pub(crate) fn wants_airport(&self, city: u32) -> Option<crate::province::Step> {
        let kinds = &self.content.buildings;
        let kind = kinds.iter().position(|k| k.role == Role::Airport)?;
        let c = &self.cities[city as usize];
        let plane = &self.content.vehicles[kinds[kind].vehicle?];
        let busy = self.travellers(c) * 7.0 > plane.capacity;
        (busy && c.building(kind).is_none()).then(|| self.new_building(city, kind))
    }
}
