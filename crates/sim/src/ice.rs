//! Sea ice: where it closes the way for ships, and the channels that
//! icebreakers keep open through it.

use crate::content::{Domain, Mode, Role};
use crate::game::*;
use crate::units::STEPS_PER_HOUR;
use serde::{Deserialize, Serialize};

/// See `[ice]` in `data/rules.toml`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IceRules {
    pub thick: f32,
    pub service_km: f32,
    pub channel_days: f64,
    pub channel_speed: f32,
    pub breaking: f64,
    pub stuck: f64,
}

impl Game {
    /// Works out today's ice. It only depends on the day, so it isn't saved.
    pub(crate) fn refresh_ice(&mut self) {
        let thick = self.content.rules.ice.thick;
        let ice = |c: u32| self.world.is_water(c) && self.ice_on(c, self.day()) > thick;
        self.frozen = (0..self.owner.len() as u32).map(ice).collect();
    }

    /// Whether ice closes a cell to ships that can't break it.
    pub fn is_frozen(&self, cell: u32) -> bool {
        self.frozen[cell as usize] && !self.has_channel(cell)
    }

    pub fn has_channel(&self, cell: u32) -> bool {
        self.channels.get(&cell).is_some_and(|&t| t > self.step)
    }

    /// Whether a sea freezes over in most winters.
    pub fn freezes(&self, cell: u32) -> bool {
        let north = self.world.lat(cell) >= 0.0;
        self.world.is_water(cell)
            && self.ice_on(cell, if north { 22 } else { 205 }) > self.content.rules.ice.thick
    }

    /// Whether a harbour is near enough to ice to keep icebreakers of its own.
    pub fn has_breakers(&self, city: u32) -> bool {
        self.cities[city as usize].icy
    }

    /// Notes which cities have such a harbour. The climate doesn't change, so
    /// this only follows new ports.
    pub(crate) fn refresh_harbour_ice(&mut self) {
        let reach = self.content.rules.ice.service_km / self.world.cell_km;
        let day = self.day() as usize;
        // Winters don't change, only the harbours do, so a look now and then will do.
        for i in (0..self.cities.len()).filter(|i| day < 10 || i % 10 == day % 10) {
            let c = &self.cities[i];
            let docks: Vec<u32> = c.docks(&self.content).map(|b| b.cell).collect();
            let icy = docks.iter().any(|&d| {
                let near = self.world.grid.within(d, reach.max(1.0) as u32);
                near.into_iter().any(|x| self.freezes(x))
            });
            self.cities[i].icy = icy;
        }
    }

    /// Harbour icebreakers clear the water around their port, and the routes
    /// that lead there.
    pub(crate) fn break_harbour_ice(&mut self) {
        let step = self.step;
        self.channels.retain(|_, t| *t > step);
        let r = self.content.rules.ice;
        let until = step + 3 * HOURS_PER_DAY * STEPS_PER_HOUR;
        let reach = r.service_km / self.world.cell_km;
        let mut open = Vec::new();
        for (i, c) in self.cities.iter().enumerate().filter(|(_, c)| c.icy) {
            for d in c.docks(&self.content).filter(|d| d.size > 0) {
                open.extend(self.world.grid.within(d.cell, 1));
                let ours = |l: &&Lane| l.mode == Mode::Sea && (l.a == i as u32 || l.b == i as u32);
                for l in self.lanes.iter().filter(ours) {
                    let near = |&&x: &&u32| self.world.grid.dist(x, d.cell) < reach;
                    open.extend(l.path.iter().filter(near));
                }
            }
        }
        for c in open.into_iter().filter(|&c| self.frozen[c as usize]) {
            self.channels.insert(c, until);
        }
    }

    /// Icebreakers at sea leave open water behind them.
    pub(crate) fn break_ice(&mut self) {
        let days = self.content.rules.ice.channel_days;
        let until = self.step + (days * (HOURS_PER_DAY * STEPS_PER_HOUR) as f64) as u64;
        for i in 0..self.units.len() {
            let u = &self.units[i];
            if self.kind_of(u).icebreaker {
                for c in self.world.grid.within(u.cell, 1) {
                    if self.frozen[c as usize] {
                        self.channels.insert(c, until);
                    }
                }
            }
        }
    }

    /// Whether ice blocks a route somewhere along the way.
    pub fn icebound(&self, lane: &Lane) -> bool {
        lane.mode == Mode::Sea && lane.path.iter().any(|&c| self.is_frozen(c))
    }

    /// How much longer a ship takes over frozen water, or none if it can't.
    pub(crate) fn ice_pace(&self, u: &crate::units::Unit, c: u32) -> Option<f64> {
        let k = self.kind_of(u);
        if !self.frozen[c as usize] || k.domain == Domain::Sub {
            return Some(1.0);
        }
        let r = &self.content.rules.ice;
        if k.icebreaker {
            Some(r.breaking)
        } else if self.has_channel(c) {
            Some(1.0 / r.channel_speed as f64)
        } else {
            // One that froze in creeps out slowly.
            self.is_frozen(u.cell).then_some(r.stuck)
        }
    }

    /// Whether units that need ice nearby can be raised in a city.
    pub(crate) fn near_ice(&self, city: u32) -> Done {
        let c = &self.cities[city as usize];
        let port = self.content.building(Role::Port);
        match c.icy {
            true => Ok(()),
            false => Err(format!(
                "Only harbours near sea ice build icebreakers. {}'s {} is too far from it",
                c.name,
                self.content.buildings[port].name.to_lowercase()
            )),
        }
    }
}
