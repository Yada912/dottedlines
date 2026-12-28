//! How well a nation runs its provinces: its capital, its offices, and what a
//! province puts first.

use crate::content::Role;
use crate::game::*;
use crate::grid::NONE;
use crate::market::{Parts, total};
use crate::policy::{AREAS, INDUSTRY, SAFETY};
use crate::province::{Plan, Step};
use serde::{Deserialize, Serialize};

/// See `[govern]` in `data/rules.toml`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GovernRules {
    pub usual: f64,
    pub capital: f64,
    pub near: f64,
    pub far_km: f64,
    pub linked: f64,
    pub office: f64,
    pub ministry: f64,
    pub levels: f64,
    pub growth: f64,
    pub tax: f64,
    pub crime: f64,
    pub work: f64,
    pub move_cost: f64,
    pub move_days: u32,
    pub fall: f64,
    pub people: f64,
}

/// What a province can put first. See `[[focus]]` in `data/rules.toml`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Focus {
    pub name: String,
    pub about: String,
    /// Times the national priorities, in their order.
    pub weights: [f64; AREAS],
    /// What it adds or takes, as a share.
    #[serde(default)]
    pub mines: f64,
    #[serde(default)]
    pub factories: f64,
    #[serde(default)]
    pub growth: f64,
    #[serde(default)]
    pub wealth: f64,
    #[serde(default)]
    pub units: f64,
}

impl Game {
    /// The plan of the province a city is in. The city may be out of its place
    /// while it is being worked on.
    fn plan_of(&self, c: &City) -> Plan {
        match self.cities.get(c.seat as usize) {
            Some(s) if s.owner != NOBODY => s.plan,
            _ => c.plan,
        }
    }

    /// A number of a city's focus, by how much the province follows it.
    pub fn focus_gain(&self, c: &City, of: impl Fn(&Focus) -> f64) -> f64 {
        let plan = self.plan_of(c);
        let focus = plan.focus.and_then(|f| self.content.rules.focus.get(f));
        focus.map_or(0.0, |f| of(f) * plan.lean)
    }

    /// The national priorities as this province sees them, as shares.
    pub fn province_shares(&self, seat: u32) -> [f64; AREAS] {
        let c = &self.cities[seat as usize];
        let policy = &self.nations[c.owner as usize].policy;
        let mine: [f64; AREAS] = std::array::from_fn(|a| {
            policy.share(a) * (1.0 + self.focus_gain(c, |f| f.weights[a] - 1.0))
        });
        let all = mine.iter().sum::<f64>().max(1e-9);
        mine.map(|m| m / all)
    }

    /// How much more an area matters here than in the nation.
    pub(crate) fn focus_push(&self, seat: u32, area: usize) -> f64 {
        let c = &self.cities[seat as usize];
        (1.0 + self.focus_gain(c, |f| f.weights[area] - 1.0)).max(0.05)
    }

    /// Offices of a nation, or of one province: levels that count.
    fn offices(&self, nation: u8, all: bool, seat: Option<u32>) -> f64 {
        let mut sum = 0.0;
        for c in self.cities.iter().filter(|c| c.owner == nation) {
            if seat.is_some_and(|s| c.seat != s) {
                continue;
            }
            for b in c.buildings.iter().filter(|b| b.broken <= 0.0) {
                let k = &self.content.buildings[b.kind];
                if k.role == Role::Government && k.nationwide == all {
                    sum += b.size as f64 * (1.0 + 0.15 * (b.facilities as f64 - 1.0));
                }
            }
        }
        sum
    }

    /// What makes a city well governed, from 0 to 1.
    pub fn rule_parts(&self, city: u32) -> Parts {
        let r = &self.content.rules.govern;
        let c = &self.cities[city as usize];
        let seat = self.nations[c.owner as usize].capital;
        let mut parts = vec![("Usual", r.usual)];
        if let Some(home) = self.cities.get(seat as usize) {
            if seat == city {
                parts.push(("It is the capital", r.capital));
            } else {
                let km = self.km_between(c.pos, home.pos) as f64;
                parts.push(("Near the capital", r.near * libm::exp(-km / r.far_km)));
            }
        }
        parts.push(("Roads and rails", r.linked * c.linked));
        // Every further level adds less.
        let less = |levels: f64| levels / (levels + r.levels);
        let here = self.offices(c.owner, false, Some(c.seat));
        let nation = self.offices(c.owner, true, None);
        parts.push(("Offices of its province", r.office * less(here)));
        parts.push(("Ministries in the capital", r.ministry * less(nation)));
        parts
    }

    /// Runs once a day.
    pub(crate) fn run_rule(&mut self) {
        for i in 0..self.nations.len() {
            let me = i as u8;
            let n = &mut self.nations[i];
            if let Some((to, days)) = n.moving {
                n.moving = Some((to, days.saturating_sub(1)));
                if days <= 1 {
                    n.moving = None;
                    n.capital = to;
                    let c = &self.cities[to as usize];
                    let (cell, text) = (c.cell, format!("{} is the capital now", c.name));
                    self.tell(me, Tone::Good, cell, text);
                }
            }
            let own = |c: u32| self.cities.get(c as usize).is_some_and(|c| c.owner == me);
            let n = &self.nations[i];
            let (kept, going) = (own(n.capital), n.moving.is_some_and(|m| own(m.0)));
            if !going {
                self.nations[i].moving = None;
            }
            if !kept {
                self.nations[i].capital = self.largest_city(me).unwrap_or(NONE);
            }
        }
        for c in 0..self.cities.len() {
            let want = total(&self.rule_parts(c as u32)).clamp(0.0, 1.0);
            let c = &mut self.cities[c];
            // Officials need weeks to settle in.
            c.ruled += (want - c.ruled) * 0.05;
        }
        if self.day().is_multiple_of(30) {
            self.choose_focuses();
        }
    }

    fn largest_city(&self, nation: u8) -> Option<u32> {
        let mut own: Vec<u32> = (0..self.cities.len() as u32)
            .filter(|&c| self.cities[c as usize].owner == nation)
            .collect();
        let people = |c: u32| self.cities[c as usize].population;
        own.sort_by(|&a, &b| people(b).total_cmp(&people(a)).then(a.cmp(&b)));
        own.first().copied()
    }

    /// What moving the capital costs.
    pub fn capital_cost(&self, nation: u8) -> f64 {
        let cities = self.cities.iter().filter(|c| c.owner == nation).count();
        self.content.rules.govern.move_cost * (1.0 + 0.2 * cities as f64)
    }

    pub(crate) fn move_capital(&mut self, nation: u8, city: u32) -> Done {
        self.own_city(nation, city)?;
        let n = &self.nations[nation as usize];
        if n.capital == city {
            return Err("It is the capital already".into());
        }
        if n.moving.is_some() {
            return Err("The capital is on the move already".into());
        }
        let cost = self.capital_cost(nation);
        self.pay(nation, cost)?;
        let n = &mut self.nations[nation as usize];
        n.this_month.building -= cost;
        n.moving = Some((city, self.content.rules.govern.move_days));
        Ok(())
    }

    /// After a city changed hands. Losing the capital shakes the whole nation.
    pub(crate) fn lose_capital(&mut self, city: u32, from: u8) {
        if self.nations[from as usize].capital != city {
            return;
        }
        let next = self.largest_city(from);
        let n = &mut self.nations[from as usize];
        (n.capital, n.moving) = (next.unwrap_or(NONE), None);
        let Some(next) = next else { return };
        let fall = self.content.rules.govern.fall;
        for c in self.cities.iter_mut().filter(|c| c.owner == from) {
            c.ruled *= 0.3;
            c.happiness *= 1.0 - fall;
        }
        let c = &self.cities[next as usize];
        let text = format!("The capital has fallen. {} takes its place", c.name);
        let cell = c.cell;
        self.tell(from, Tone::Bad, cell, text);
    }

    /// An office where a province is badly run, or a ministry for the capital.
    pub(crate) fn wants_office(&self, seat: u32) -> Option<Step> {
        let r = &self.content.rules.govern;
        let c = &self.cities[seat as usize];
        let kinds = &self.content.buildings;
        let is_capital = self.nations[c.owner as usize].capital == seat;
        let people: f64 = self
            .province_cities(seat)
            .iter()
            .map(|&c| self.cities[c as usize].population)
            .sum();
        let nation = self.cities.iter().filter(|x| x.owner == c.owner).count();
        (0..kinds.len())
            .filter(|&k| kinds[k].role == Role::Government)
            .filter(|&k| c.building(k).is_none())
            .find(|&k| match kinds[k].nationwide {
                // Worth it once there is a nation to run.
                true => is_capital && nation >= 4 && people > r.people,
                false => people > r.people && c.ruled < 0.7,
            })
            .map(|k| self.new_building(seat, k))
    }

    /// Provinces that were not given a focus by hand get what suits them.
    fn choose_focuses(&mut self) {
        for seat in 0..self.cities.len() as u32 {
            let c = &self.cities[seat as usize];
            let n = &self.nations[c.owner as usize];
            let left = c.plan.chosen || c.plan.by_hand || c.plan.active();
            if c.seat != seat || left || !(n.ai || n.policy.on) {
                continue;
            }
            let focus = self.best_focus(seat);
            let plan = &mut self.cities[seat as usize].plan;
            (plan.focus, plan.lean) = (focus, 0.5);
        }
    }

    /// What would suit a province: mines where there is much to dig, factories
    /// where there are some, and so on.
    pub fn best_focus(&self, seat: u32) -> Option<usize> {
        let cities = self.province_cities(seat);
        let digs = (0..self.owner.len() as u32)
            .filter(|&c| self.world.deposit[c as usize] != 255 && self.seat_of(c) == Some(seat))
            .count();
        let owner = self.cities[seat as usize].owner;
        let sizes = |role: Role| -> f64 {
            let of = cities
                .iter()
                .flat_map(|&c| &self.cities[c as usize].buildings);
            of.filter(|b| self.content.buildings[b.kind].role == role)
                .map(|b| b.size as f64)
                .sum()
        };
        let war = self.wars.iter().any(|w| w.a == owner || w.b == owner);
        let room: f64 = cities
            .iter()
            .map(|&c| &self.cities[c as usize])
            .map(|c| 1.0 - c.population / c.housing(&self.content).max(1.0))
            .sum();
        // How much each thing a focus is good at would bring here.
        let mut best = None;
        for (i, f) in self.content.rules.focus.iter().enumerate() {
            let score = f.mines * digs as f64 * 0.8
                + f.factories * sizes(Role::Industry) * 1.6
                + f.wealth * (sizes(Role::Port) + sizes(Role::Airport)) * 4.0
                + f.growth * room * 3.0
                + f.units * sizes(Role::Military) * if war { 1.2 } else { 0.2 }
                + 0.1 * (f.weights[INDUSTRY] + f.weights[SAFETY] - 2.0) * digs.min(1) as f64;
            if score > 0.3 && best.is_none_or(|b: (f64, usize)| score > b.0) {
                best = Some((score, i));
            }
        }
        best.map(|b| b.1)
    }
}
