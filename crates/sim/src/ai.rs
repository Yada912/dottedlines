//! Rival nations. They play through the same commands as a person.

use crate::game::*;
use crate::grid::NONE;
use crate::plans::{By, Planned};
use crate::policy::{ECONOMY, INDUSTRY, LAND, SAFETY};

impl Game {
    /// How good a place is for a city: its land, a coast and a river.
    pub fn site_score(&self, cell: u32) -> f64 {
        let w = &self.world;
        let mut score = 0.0;
        for c in w.grid.within(cell, 3) {
            if w.is_water(c) {
                continue;
            }
            let t = &self.content.terrain[w.terrain[c as usize] as usize];
            for (g, y) in t.yields.iter().enumerate() {
                score += y * self.content.goods[g].price;
            }
            if w.deposit[c as usize] != 255 {
                score += 8.0;
            }
        }
        let big_sea = w
            .sea_at(cell)
            .is_some_and(|s| w.region_size[s as usize] > 150);
        if big_sea {
            score += 160.0;
        }
        score + 12.0 * w.river[cell as usize] as f64
    }

    /// A good free landing site that keeps its distance from other nations.
    pub fn suggest_start(&mut self) -> Option<u32> {
        let taken: Vec<u32> = (0..self.owner.len() as u32)
            .filter(|&c| self.owner[c as usize] != NOBODY)
            .step_by(11)
            .collect();
        let far = libm::sqrtf(self.owner.len() as f32) / 6.0;
        let mut best = None;
        for _ in 0..260 {
            let c = self.rng.below(self.owner.len()) as u32;
            if self.world.is_water(c) || self.can_start(c).is_err() {
                continue;
            }
            // Slide to the nearest coast if there is one.
            let near = self.world.grid.within(c, 4);
            let c = near
                .into_iter()
                .find(|&n| self.world.is_coast(n) && self.can_start(n).is_ok())
                .unwrap_or(c);
            let gap = taken
                .iter()
                .map(|&t| self.world.grid.dist(c, t))
                .fold(f32::MAX, f32::min);
            let score = self.site_score(c) * (gap / far).min(1.0) as f64;
            if best.is_none_or(|b: (f64, u32)| score > b.0) {
                best = Some((score, c));
            }
        }
        best.map(|b| b.1)
    }

    pub(crate) fn place_rivals(&mut self) {
        for i in 1..self.nations.len() as u8 {
            if let Some(cell) = self.suggest_start() {
                // A full map just means fewer rivals.
                let _ = self.apply(i, Command::Start { cell });
            }
        }
    }

    pub(crate) fn think(&mut self) {
        for i in 0..self.nations.len() {
            let n = &self.nations[i];
            let mut every = self.level(i as u8).think_days.max(1);
            let alone = !n.ai && n.policy.autopilot();
            if alone {
                // The rest of the days belong to the forces.
                let grows = 1.0 - n.policy.share(SAFETY) * (self.day() > 400) as u8 as f64;
                if (self.day() * 7 % 10) as f64 >= grows * 10.0 {
                    continue;
                }
                every = 1;
                if self.is_weak(i as u8) {
                    continue;
                }
            }
            if (n.ai || alone)
                && n.started
                && !n.fallen
                && (self.day() + i as u64).is_multiple_of(every)
            {
                // Rich nations get more done.
                for _ in 0..4 {
                    self.think_for(i as u8);
                    if self.nations[i].money < 4000.0 {
                        break;
                    }
                }
            }
        }
    }

    fn think_for(&mut self, me: u8) {
        let money = self.nations[me as usize].money;
        let mine: Vec<u32> = (0..self.cities.len() as u32)
            .filter(|&c| self.cities[c as usize].owner == me)
            .collect();
        // Keep a month of running costs aside.
        let spare = money + self.nations[me as usize].last_month.running().min(0.0);

        let queue = &self.nations[me as usize].queue;
        let founds = |p: &Planned| matches!(p.command, Command::FoundCity { .. });
        let claims = |p: &Planned| matches!(p.command, Command::Expand { .. });
        let (founding, claiming) = (queue.iter().any(founds), queue.iter().any(claims));
        if !founding
            && money > self.city_cost(me) + if mine.is_empty() { 0.0 } else { 500.0 }
            && let Some(cell) = self.best_site(me)
        {
            let cost = self.city_cost(me);
            let found = Command::FoundCity { cell, at: None };
            self.intend(me, found, By::Government(LAND), cost);
            return;
        }
        for &c in &mine {
            if let Some((build, cost, _)) = self.wants_port(c)
                && spare > cost
                && !self.has_plan(me, &build)
            {
                self.intend(me, build, By::Government(ECONOMY), cost);
                return;
            }
        }
        let cells = self.nations[me as usize].cells as usize;
        let busy = self.fronts.iter().any(|f| f.nation == me)
            || self
                .vehicles
                .iter()
                .any(|v| v.owner == me && v.settlers.is_some());
        if !busy && !claiming && cells < 45 + mine.len() * 55 && spare > 500.0 {
            let budget = (spare * 0.4).min(1500.0);
            if let Some(target) = self.pick_target(me) {
                let claim = Command::Expand { target, budget };
                self.intend(me, claim, By::Government(LAND), budget);
                return;
            }
        }
        if mine.is_empty() {
            return;
        }
        let city = mine[self.rng.below(mine.len())];
        let c = &self.cities[city as usize];
        if let Some((build, cost, _)) = self
            .wants_industry(city)
            .or_else(|| self.wants_office(self.cities[city as usize].seat))
            .or_else(|| self.wants_airport(city))
            .or_else(|| self.wants_lab(city))
            && spare > cost + 300.0
            && !self.has_plan(me, &build)
        {
            self.intend(me, build, By::Government(INDUSTRY), cost);
            return;
        }
        if spare > 2500.0
            && let Some((work, cost, _)) = self
                .next_mine_road(me, city)
                .or_else(|| self.pick_deposit(me, city))
            && spare > cost
            && !self.has_plan(me, &work)
        {
            self.intend(me, work, By::Government(INDUSTRY), cost);
            return;
        }
        let slot = if c.population > 0.75 * c.housing(&self.content) {
            0
        } else {
            self.rng.below(c.buildings.len())
        };
        let b = &self.cities[city as usize].buildings[slot];
        let upgrade = if slot != 0 && b.facilities < b.size {
            Upgrade::Facilities
        } else {
            Upgrade::Size
        };
        let level = match upgrade {
            Upgrade::Size => b.size,
            Upgrade::Facilities => b.facilities,
        } + 1;
        if spare > self.upgrade_cost(b.kind, level, upgrade).0 + 300.0 {
            let _ = self.apply(
                me,
                Command::Upgrade {
                    city,
                    slot,
                    upgrade,
                },
            );
        }
    }

    pub(crate) fn best_site(&self, me: u8) -> Option<u32> {
        let mut best = None;
        for c in 0..self.owner.len() as u32 {
            if self.owner[c as usize] != me || self.can_found(me, c).is_err() {
                continue;
            }
            // Leave room for a province around every city.
            let near = self
                .cities
                .iter()
                .filter(|x| x.owner == me)
                .map(|x| self.world.grid.dist(x.cell, c))
                .fold(f32::MAX, f32::min);
            if near < 7.0 {
                continue;
            }
            let score = self.site_score(c);
            if best.is_none_or(|b: (f64, u32)| score > b.0) {
                best = Some((score, c));
            }
        }
        best.map(|b| b.1)
    }

    /// The best free land a few cells beyond the border, or overseas.
    fn pick_target(&mut self, me: u8) -> Option<u32> {
        let grid = &self.world.grid;
        let mut edge = Vec::new();
        for c in 0..self.owner.len() as u32 {
            if self.owner[c as usize] == me && grid.near(c).any(|n| self.free_land(n)) {
                edge.push(c);
            }
        }
        let mut best = None;
        for _ in 0..12 {
            let c = if edge.len() > 3 {
                let around = self.world.grid.within(edge[self.rng.below(edge.len())], 4);
                around[self.rng.below(around.len())]
            } else {
                self.rng.below(self.owner.len()) as u32
            };
            if !self.free_land(c) || self.reserved(me, c).is_some() {
                continue;
            }
            let score = self.site_score(c);
            if best.is_none_or(|b: (f64, u32)| score > b.0) {
                best = Some((score, c));
            }
        }
        best.map(|b| b.1)
    }

    pub(crate) fn free_land(&self, c: u32) -> bool {
        c != NONE && self.owner[c as usize] == NOBODY && !self.world.is_water(c)
    }
}
