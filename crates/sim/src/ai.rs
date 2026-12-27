//! Rival nations. They play through the same commands as a person.

use crate::content::Role;
use crate::game::*;
use crate::grid::NONE;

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
            let every = self.level(i as u8).think_days.max(1);
            if n.ai && n.started && !n.fallen && (self.day() + i as u64).is_multiple_of(every) {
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
        let port = self.content.building(Role::Port);
        // Keep a month of running costs aside.
        let spare = money + self.nations[me as usize].last_month.running().min(0.0);

        if money > self.city_cost(me) + if mine.is_empty() { 0.0 } else { 500.0 }
            && let Some(cell) = self.best_site(me)
        {
            let _ = self.apply(me, Command::FoundCity { cell, at: None });
            return;
        }
        for &c in &mine {
            if self.cities[c as usize].building(port).is_none()
                && spare > self.upgrade_cost(port, 1, Upgrade::Size).0
                && self
                    .best_harbour(c, self.content.buildings[port].water)
                    .is_some_and(|h| self.world.grid.dist(h, self.cities[c as usize].cell) < 9.0)
            {
                let build = Command::Build {
                    city: c,
                    kind: port,
                    cell: None,
                    at: None,
                };
                let _ = self.apply(me, build);
                return;
            }
        }
        let cells = self.nations[me as usize].cells as usize;
        let busy = self.fronts.iter().any(|f| f.nation == me)
            || self
                .vehicles
                .iter()
                .any(|v| v.owner == me && v.settlers.is_some());
        if !busy && cells < 45 + mine.len() * 55 && spare > 500.0 {
            let budget = (spare * 0.4).min(1500.0);
            if let Some(target) = self.pick_target(me) {
                let _ = self.apply(me, Command::Expand { target, budget });
                return;
            }
        }
        if mine.is_empty() {
            return;
        }
        let city = mine[self.rng.below(mine.len())];
        let c = &self.cities[city as usize];
        // Industry goes where its inputs are, or where ships can bring them.
        let industry = (0..self.content.buildings.len()).find(|&k| {
            let b = &self.content.buildings[k];
            b.role == Role::Industry
                && c.building(k).is_none()
                && (c.port(&self.content).is_some()
                    || b.inputs.iter().any(|&(g, r)| c.yields[g] > r * 0.6))
        });
        if let Some(kind) = industry
            && spare > self.content.buildings[kind].cost + 300.0
        {
            let build = Command::Build {
                city,
                kind,
                cell: None,
                at: None,
            };
            let _ = self.apply(me, build);
            return;
        }
        if spare > 2500.0
            && let Some(build) = self.pick_deposit(me, city)
        {
            let _ = self.apply(me, build);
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

    /// A mine or rig on the nearest deposit nobody works yet.
    fn pick_deposit(&self, me: u8, city: u32) -> Option<Command> {
        let c = &self.cities[city as usize];
        let far = |x: u32| self.world.grid.dist(c.cell, x);
        let kinds = &self.content.buildings;
        let kinds: Vec<usize> = (0..kinds.len())
            .filter(|&k| kinds[k].harvest > 0.0)
            .collect();
        let near = (0..self.owner.len() as u32)
            .filter(|&x| self.world.deposit[x as usize] != 255)
            .filter(|&x| self.province[x as usize] == city || self.world.is_water(x))
            .filter_map(|x| {
                let fits = |&&k: &&usize| self.building_site(me, city, k, Some(x)).is_ok();
                Some((x, *kinds.iter().find(fits)?))
            })
            .min_by(|a, b| far(a.0).total_cmp(&far(b.0)))?;
        Some(Command::Build {
            city,
            kind: near.1,
            cell: Some(near.0),
            at: None,
        })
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
            if !self.free_land(c) {
                continue;
            }
            let score = self.site_score(c);
            if best.is_none_or(|b: (f64, u32)| score > b.0) {
                best = Some((score, c));
            }
        }
        best.map(|b| b.1)
    }

    fn free_land(&self, c: u32) -> bool {
        c != NONE && self.owner[c as usize] == NOBODY && !self.world.is_water(c)
    }
}
