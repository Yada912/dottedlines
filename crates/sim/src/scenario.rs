//! Ready-made situations, to try the war side without years of building.

use crate::content::Role;
use crate::game::*;
use crate::units::{Behaviour, Order, Radar};

impl Game {
    /// Starts the player and the first rival as armed neighbours at war, each
    /// with a few cities, bases and forces.
    pub fn start_skirmish(&mut self) -> Done {
        if self.nations.len() < 2 {
            return Err("A skirmish needs a rival".into());
        }
        let (a, b) = self
            .skirmish_sites()
            .ok_or("This world has no room for a skirmish")?;
        self.apply(1, Command::Start { cell: b })?;
        self.apply(PLAYER, Command::Start { cell: a })?;
        self.begin_in(self.content.rules.tech.skirmish_year);
        self.tech_price = self.content.rules.tech.skirmish_price;
        for (nation, seat) in [(PLAYER, a), (1, b)] {
            self.nations[nation as usize].money = 1e6;
            let region = self.world.region[seat as usize];
            for c in self.world.grid.within(seat, 9) {
                let closer = self.world.grid.dist(c, a) < self.world.grid.dist(c, b);
                if self.world.region[c as usize] == region
                    && self.owner[c as usize] == NOBODY
                    && closer == (nation == PLAYER)
                {
                    self.seize(c, nation);
                }
            }
            self.apply(
                nation,
                Command::FoundCity {
                    cell: seat,
                    at: None,
                },
            )?;
            for _ in 0..2 {
                if let Some(cell) = self.best_site(nation) {
                    self.apply(nation, Command::FoundCity { cell, at: None })?;
                }
            }
            self.equip(nation);
            if self.nations[nation as usize].policy.staff {
                self.hand_over_units(nation);
            }
            self.nations[nation as usize].money = 40_000.0;
            self.nations[nation as usize].this_month = Ledger::default();
        }
        self.refresh_borders();
        for city in 0..self.cities.len() as u32 {
            self.supply_vehicles(city);
            self.open_sea_lanes(city);
            self.open_air_routes(city);
        }
        // A few companies are there from the start.
        for nation in [PLAYER, 1, PLAYER, 1, PLAYER, 1] {
            self.found_firm(nation);
        }
        self.events.clear();
        self.apply(1, Command::DeclareWar { nation: PLAYER })
    }

    /// Two good coasts on one sea, near each other but not next to it.
    fn skirmish_sites(&mut self) -> Option<(u32, u32)> {
        let mut good: Vec<(f64, u32)> = Vec::new();
        for _ in 0..4000 {
            let c = self.rng.below(self.owner.len()) as u32;
            let sea = self
                .world
                .sea_at(c)
                .map(|s| self.world.region_size[s as usize]);
            if self.world.is_coast(c) && sea > Some(400) && self.can_start(c).is_ok() {
                good.push((self.site_score(c), c));
            }
        }
        let mut best: Option<(f64, u32, u32)> = None;
        for &(x, a) in &good {
            for &(y, b) in &good {
                let far = self.world.grid.dist(a, b);
                let by_land = self.world.region[a as usize] == self.world.region[b as usize];
                if !(13.0..19.0).contains(&far) || self.world.sea_at(a) != self.world.sea_at(b) {
                    continue;
                }
                let score = x.min(y) * if by_land { 1.6 } else { 1.0 };
                if best.is_none_or(|b| score > b.0) {
                    best = Some((score, a, b));
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    fn equip(&mut self, nation: u8) {
        let Some(city) = self.cities.iter().position(|c| c.owner == nation) else {
            return;
        };
        for i in 0..self.cities.len() {
            if self.cities[i].owner != nation {
                continue;
            }
            self.cities[i].population = if i == city { 300.0 } else { 90.0 };
            self.cities[i].buildings[0].size = if i == city { 7 } else { 3 };
            for kind in 0..self.content.buildings.len() {
                let role = self.content.buildings[kind].role;
                let main = matches!(role, Role::Military | Role::Airport) && i == city;
                if !(role == Role::Port || main) {
                    continue;
                }
                let cell = match self.content.buildings[kind].water {
                    0 => Some(self.cities[i].cell),
                    water => self.best_harbour(i as u32, water),
                };
                let Some(cell) = cell else { continue };
                // Room to raise a division straight away.
                let size = match role {
                    Role::Military => 6,
                    Role::Airport => 2,
                    _ if i == city => 4,
                    _ => 1,
                };
                self.add_building(i as u32, kind, cell, size, 2);
            }
        }
        let seat = self.cities[city].cell;
        let port = self.cities[city]
            .port(&self.content)
            .map_or(seat, |b| b.cell);
        let grid = &self.world.grid;
        let land: Vec<u32> = grid
            .within(seat, 5)
            .into_iter()
            .filter(|&c| self.owner[c as usize] == nation)
            .collect();
        let sea: Vec<u32> = grid
            .within(port, 5)
            .into_iter()
            .filter(|&c| {
                self.world
                    .sea_at(port)
                    .is_some_and(|s| self.world.region[c as usize] == s)
            })
            .collect();
        let (mut on_land, mut at_sea) = (1, 1);
        for (id, count) in self.content.rules.war.skirmish.clone() {
            let Some(kind) = self.content.units.iter().position(|u| u.id == id) else {
                continue;
            };
            for n in 0..count {
                use crate::content::Domain;
                let spot = |list: &[u32], next: &mut usize| {
                    *next += 2;
                    list.get(*next % list.len().max(1)).copied().unwrap_or(seat)
                };
                let cell = match self.content.units[kind].domain {
                    Domain::Land => spot(&land, &mut on_land),
                    Domain::Sea | Domain::Sub => spot(&sea, &mut at_sea),
                    _ => seat,
                };
                let unit = self.add_unit(nation, city as u32, kind, cell);
                let u = self.units.last_mut().expect("just added");
                u.tier = if n == 0 { 2 } else { 1 };
                if id == "submarine" {
                    u.plan = Behaviour {
                        radar: Radar::Off,
                        ..u.plan
                    };
                }
                if id == "radar_plane" {
                    let order = Order::Patrol(seat);
                    let units = vec![unit];
                    let _ = self.apply(
                        nation,
                        Command::Order {
                            units,
                            order,
                            at: None,
                        },
                    );
                }
            }
        }
    }
}
