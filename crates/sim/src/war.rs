//! War and peace, and how computer nations arm themselves and fight.

use crate::autopilot::TREATIES;
use crate::content::{Class, Domain, Guidance, Role, UnitKind};
use crate::diplomacy::Treaty;
use crate::game::*;
use crate::province::Step;
use crate::staff::Branch;
use crate::units::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct War {
    pub a: u8,
    pub b: u8,
    pub since: u64,
    /// Units that both sides have lost to each other.
    pub lost: u32,
    /// Who has asked for peace.
    pub offer: Option<u8>,
}

impl War {
    pub fn between(&self, x: u8, y: u8) -> bool {
        (self.a == x && self.b == y) || (self.a == y && self.b == x)
    }
    pub fn other(&self, me: u8) -> Option<u8> {
        if self.a == me {
            Some(self.b)
        } else {
            (self.b == me).then_some(self.a)
        }
    }
}

impl Game {
    pub fn at_war(&self, a: u8, b: u8) -> bool {
        a != b && self.wars.iter().any(|w| w.between(a, b))
    }

    pub fn enemies(&self, nation: u8) -> Vec<u8> {
        self.wars.iter().filter_map(|w| w.other(nation)).collect()
    }

    pub(crate) fn declare_war(&mut self, me: u8, on: u8) -> Done {
        self.start_war(me, on, false)?;
        self.call_allies(on, me);
        Ok(())
    }

    /// Joins a war to help an ally.
    pub(crate) fn join_war(&mut self, me: u8, on: u8) -> Done {
        self.start_war(me, on, true)
    }

    fn start_war(&mut self, me: u8, on: u8, called: bool) -> Done {
        let target = self.nations.get(on as usize);
        if me == on || target.is_none_or(|n| !n.started || n.fallen) {
            return Err("There is nobody to fight".into());
        }
        if self.at_war(me, on) {
            return Err("You are already at war".into());
        }
        self.war_shocks(me, on, called);
        self.wars.push(War {
            a: me,
            b: on,
            since: self.day(),
            lost: 0,
            offer: None,
        });
        self.change_trust(on, me, -60.0);
        self.change_trust(me, on, -20.0);
        let name = |n: u8| self.nations[n as usize].name.clone();
        let (from, to) = (name(me), name(on));
        let (here, there) = (self.seat(me), self.seat(on));
        self.tell(on, Tone::Bad, here, format!("{from} declared war on you"));
        self.tell(me, Tone::Bad, there, format!("You are at war with {to}"));
        if me != PLAYER && on != PLAYER {
            self.tell(
                PLAYER,
                Tone::Info,
                there,
                format!("{from} declared war on {to}"),
            );
        }
        Ok(())
    }

    /// Asks for peace, or accepts it if the other side asked first.
    pub(crate) fn offer_peace(&mut self, me: u8, to: u8) -> Done {
        let i = self.wars.iter().position(|w| w.between(me, to));
        let i = i.ok_or("You are not at war with them")?;
        let w = &self.wars[i];
        let days = self.day() - w.since;
        let other = &self.nations[to as usize];
        if w.offer == Some(to) || (other.ai && self.wants_peace(to, me, days)) {
            self.make_peace(i);
            return Ok(());
        }
        if other.ai {
            return Err(format!("{} wants to fight on", other.name));
        }
        self.wars[i].offer = Some(me);
        let name = self.nations[me as usize].name.clone();
        let cell = self.seat(me);
        self.tell(to, Tone::Info, cell, format!("{name} offers peace"));
        Ok(())
    }

    fn wants_peace(&self, me: u8, with: u8, days: u64) -> bool {
        let edge = self.strength(me) / self.strength(with);
        days > 45 && (edge < 1.4 || days > 400)
    }

    fn make_peace(&mut self, i: usize) {
        let w = self.wars.remove(i);
        for (me, other) in [(w.a, w.b), (w.b, w.a)] {
            let text = format!("Peace with {}", self.nations[other as usize].name);
            let cell = self.seat(other);
            self.tell(me, Tone::Good, cell, text);
        }
        self.send_home(w.a, w.b);
    }

    /// Troops of two nations leave each other's land.
    pub(crate) fn send_home(&mut self, a: u8, b: u8) {
        for i in 0..self.units.len() {
            // Troops on foreign land go home at once: nobody may stay.
            let u = &self.units[i];
            let o = self.owner[u.cell as usize];
            let land = self.kind_of(u).domain == Domain::Land && u.aboard.is_none();
            if land && [a, b].contains(&u.owner) && !self.may_enter(u.owner, o) && o != NOBODY {
                let home = self
                    .cities
                    .iter()
                    .find(|c| c.owner == u.owner)
                    .map(|c| c.cell);
                if let Some(cell) = home {
                    let pos = self.place_at(cell);
                    let u = &mut self.units[i];
                    (u.cell, u.post) = (cell, cell);
                    (u.pos, u.was, u.post_at) = (pos, pos, pos);
                }
                self.units[i].path.clear();
                self.units[i].order = Order::Hold;
            }
        }
    }

    /// The nation's first city, to point at in the news.
    pub fn seat(&self, nation: u8) -> u32 {
        let city = self.cities.iter().find(|c| c.owner == nation);
        city.map(|c| c.cell)
            .or_else(|| {
                self.owner
                    .iter()
                    .position(|&o| o == nation)
                    .map(|c| c as u32)
            })
            .unwrap_or(0)
    }

    /// A nation lost its last city.
    pub(crate) fn fall(&mut self, nation: u8, to: u8) {
        self.nations[nation as usize].fallen = true;
        for c in 0..self.owner.len() as u32 {
            if self.owner[c as usize] == nation {
                self.seize(c, to);
            }
        }
        for u in self.units.iter_mut().filter(|u| u.owner == nation) {
            u.hp = 0.0;
        }
        self.wars.retain(|w| w.a != nation && w.b != nation);
        self.vehicles.retain(|v| v.owner != nation);
        self.fronts.retain(|f| f.nation != nation);
        let text = format!("{} has fallen", self.nations[nation as usize].name);
        let cell = self.seat(to);
        self.tell(PLAYER, Tone::Info, cell, text);
    }

    /// Military strength, for deciding on war and peace.
    pub fn strength(&self, nation: u8) -> f64 {
        let mut s = 1500.0;
        for u in self.units.iter().filter(|u| u.owner == nation) {
            let k = self.kind_of(u);
            s += k.cost * (u.hp / k.hp) * (1.0 + 0.2 * u.tier as f64);
        }
        s
    }

    /// Computer nations look after their forces. Runs once a day.
    pub(crate) fn plan_wars(&mut self) {
        for i in 1..self.nations.len() {
            let n = &self.nations[i];
            if !n.ai || !n.started || n.fallen {
                continue;
            }
            let me = i as u8;
            if (self.day() + i as u64).is_multiple_of(4) {
                self.arm(me);
            }
            if (self.day() + i as u64).is_multiple_of(30) {
                self.consider_war(me);
            }
            if !self.enemies(me).is_empty() {
                self.campaign(me);
            }
        }
        for me in 0..self.nations.len() as u8 {
            let n = &self.nations[me as usize];
            let acts = !n.ai && n.started && !n.fallen && n.policy.runs[TREATIES];
            if acts && (self.day() + me as u64).is_multiple_of(30) {
                self.consider_war(me);
            }
            let n = &self.nations[me as usize];
            let alone = !n.ai && n.started && !n.fallen && n.policy.autopilot();
            if alone && (self.day() + me as u64).is_multiple_of(4) {
                self.arm(me);
            }
        }
        // A computer nation may play the first seat in a test game.
        if self.nations[0].ai && self.nations[0].started && !self.nations[0].fallen {
            self.arm(0);
            self.campaign(0);
        }
    }

    fn arm(&mut self, me: u8) {
        let day = self.day();
        let war = !self.enemies(me).is_empty();
        if day < 400 && !war {
            return;
        }
        let n = &self.nations[me as usize];
        let (money, l) = (n.money, n.last_month);
        let income = l.taxes + l.trade + l.tariffs;
        let units = self.units.iter().filter(|u| u.owner == me);
        let upkeep: f64 = units.map(|u| self.unit_upkeep(u) / 12.0).sum();
        if money < 1500.0 || upkeep > income * if war { 0.4 } else { 0.22 } {
            return;
        }
        if let Some((step, _, _)) = self.arm_step(me, money, 2.0) {
            let _ = self.apply(me, step);
        }
        if let Some((step, cost, _)) = self.train_step(me)
            && cost < money * 0.15
        {
            let _ = self.apply(me, step);
        }
    }

    /// What would make a nation safer. `margin` is how many times the price it
    /// wants to have. A government only pays from what it can spare.
    pub(crate) fn arm_step(&mut self, me: u8, money: f64, margin: f64) -> Option<Step> {
        if margin <= 1.0 && self.army_share(me) > self.army_limit(me) {
            return None;
        }
        if margin <= 1.0
            && let Some(train) = self.train_step(me)
        {
            return Some(train);
        }
        let mut mine: Vec<u32> = (0..self.cities.len() as u32)
            .filter(|&c| self.cities[c as usize].owner == me)
            .collect();
        mine.sort_by(|&a, &b| {
            let of = |c: u32| self.cities[c as usize].population;
            of(b).total_cmp(&of(a))
        });
        // One new base at a time, starting with the kind that costs least.
        let mut bases: Vec<usize> = (0..self.content.buildings.len())
            .filter(|&b| {
                let k = &self.content.buildings[b];
                k.role == Role::Military && self.science(me).has(k.tech)
            })
            .filter(|&b| {
                let units = &self.content.units;
                let can = |u: &UnitKind| u.ai_weight > 0 && self.science(me).has(u.tech);
                units.iter().any(|u| u.from == b && can(u))
            })
            .collect();
        bases.sort_by(|&a, &b| {
            let of = |b: usize| self.content.buildings[b].cost;
            of(a).total_cmp(&of(b))
        });
        // An area that should have ships needs a yard, and so on.
        let lack = self.shortage(me);
        if let Some((area, branch)) = lack
            && self.bases_to_fill(me, lack).is_empty()
        {
            let raises = |b: &usize| {
                let units = &self.content.units;
                units
                    .iter()
                    .any(|u| u.from == *b && u.ai_weight > 0 && Branch::of(u.domain) == branch)
            };
            let here = mine.iter().filter(|&&c| self.area_of_city(c) == area);
            let site = here.copied().find_map(|c| {
                let fits = |b: &&usize| self.building_site(me, c, **b, None).is_ok();
                Some((c, *bases.iter().filter(|b| raises(b)).find(fits)?))
            });
            if let Some((city, kind)) = site {
                let k = &self.content.buildings[kind];
                let text = format!("{} in {}", k.name, self.cities[city as usize].name);
                let build = Command::Build {
                    city,
                    kind,
                    cell: None,
                    at: None,
                };
                if k.cost * margin < money * 1.2 || margin <= 1.0 {
                    return Some((build, k.cost, text));
                }
            }
        }
        // The very first one is worth saving for.
        let any_base = margin <= 1.0 && self.military_bases(me).is_empty();
        for kind in bases {
            let have = mine
                .iter()
                .any(|&c| self.cities[c as usize].building(kind).is_some());
            if !have && (any_base || money > self.content.buildings[kind].cost * margin * 0.9) {
                // Its biggest city where that makes sense.
                let fits = |c: &&u32| self.building_site(me, **c, kind, None).is_ok();
                let Some(&city) = mine.iter().find(fits) else {
                    continue;
                };
                let build = Command::Build {
                    city,
                    kind,
                    cell: None,
                    at: None,
                };
                let cost = self.content.buildings[kind].cost;
                let name = &self.content.buildings[kind].name;
                let text = format!("{name} in {}", self.cities[city as usize].name);
                return Some((build, cost, text));
            }
        }
        let bases = self.bases_to_fill(me, lack);
        if bases.is_empty() {
            return None;
        }
        let (city, base) = bases[self.rng.below(bases.len())];
        let (room, used) = self.support(city, base);
        if used >= room {
            let slot = self.cities[city as usize]
                .buildings
                .iter()
                .position(|b| b.kind == base);
            let slot = slot?;
            let size = self.cities[city as usize].buildings[slot].size;
            let most = self.content.buildings[base]
                .max_level
                .min(4 + 4 / margin as u8);
            let (cost, _) = self.upgrade_cost(base, size + 1, Upgrade::Size);
            if size >= most || (margin > 1.0 && money < cost * margin) {
                return None;
            }
            let upgrade = Command::Upgrade {
                city,
                slot,
                upgrade: Upgrade::Size,
            };
            let name = self.content.buildings[base].name.to_lowercase();
            let c = &self.cities[city as usize].name;
            return Some((upgrade, cost, format!("{c}'s {name} to size {}", size + 1)));
        }
        let picks: Vec<usize> = (0..self.content.units.len())
            .filter(|&k| {
                let u = &self.content.units[k];
                let branch = Branch::of(u.domain);
                let wanted = lack.is_none_or(|l| l.1 == branch);
                wanted
                    && self.has_place(me, self.area_of_city(city), branch)
                    && u.from == base
                    && u.cost * margin < money * 1.2
                    && self.science(me).has(u.tech)
            })
            .flat_map(|k| std::iter::repeat_n(k, self.content.units[k].ai_weight as usize))
            .collect();
        if picks.is_empty() {
            return None;
        }
        let kind = picks[self.rng.below(picks.len())];
        let (cost, name) = (
            self.standard(me, kind).cost,
            &self.content.units[kind].name.to_lowercase(),
        );
        // With its aircraft, when there is money for them.
        let wing = self.wing_price(me, kind);
        let full = (cost + wing) * margin < money * 1.2;
        let cost = if full { cost + wing } else { cost };
        let text = format!(
            "{} in {}",
            crate::economy::capital(&crate::economy::a(name)),
            self.cities[city as usize].name
        );
        let raise = Command::Raise {
            city,
            kind,
            cell: None,
            at: None,
            full,
        };
        Some((raise, cost, text))
    }

    /// Bases that can raise units now, more often those its aim calls for. With
    /// something missing, only those that help.
    fn bases_to_fill(&self, me: u8, lack: Option<(u32, Branch)>) -> Vec<(u32, usize)> {
        let forces = self.purpose(me).map_or([1.0; 3], |a| a.forces);
        let mut out = Vec::new();
        for (city, base) in self.military_bases(me) {
            let area = self.area_of_city(city);
            let units = self.content.units.iter();
            let mut most: f64 = 0.0;
            for u in units.filter(|u| u.from == base && u.ai_weight > 0) {
                let b = Branch::of(u.domain);
                let fits = lack.is_none_or(|l| l == (area, b)) && self.has_place(me, area, b);
                if fits {
                    most = most.max(forces[b as usize]);
                }
            }
            let times = (most * 4.0).round() as usize;
            out.extend(std::iter::repeat_n((city, base), times));
        }
        out
    }

    /// Training for a unit that has the experience for it.
    fn train_step(&self, me: u8) -> Option<Step> {
        let ready = |u: &&Unit| {
            u.owner == me && u.training <= 0.0 && u.xp > 0.0 && self.experience(u) >= 1.0
        };
        let u = self.units.iter().find(ready)?;
        let (cost, _) = self.drill_cost(u)?;
        let next = &self.content.rules.war.tiers[u.tier as usize + 1].name;
        let text = format!("{} trains to {}", u.name, next.to_lowercase());
        let units = vec![u.id];
        Some((Command::Drill { units }, cost, text))
    }

    /// What the forces cost, as a share of income.
    pub fn army_share(&self, me: u8) -> f64 {
        let l = &self.nations[me as usize].last_month;
        let units = self.units.iter().filter(|u| u.owner == me);
        let upkeep: f64 = units.map(|u| self.unit_upkeep(u) / 12.0).sum();
        upkeep / (l.taxes + l.trade + l.tariffs + l.firms).max(500.0)
    }

    /// Whether a nation on autopilot has so few forces that others may try.
    pub(crate) fn is_weak(&self, me: u8) -> bool {
        let r = &self.content.rules.policy;
        let n = &self.nations[me as usize];
        if n.ai || !n.policy.autopilot() || self.day() < r.settle_days {
            return false;
        }
        let others = (0..self.nations.len() as u8).filter(|&o| {
            let x = &self.nations[o as usize];
            o != me && x.started && !x.fallen
        });
        let all: Vec<f64> = others.map(|o| self.strength(o)).collect();
        let usual = all.iter().sum::<f64>() / all.len().max(1) as f64;
        self.strength(me) < r.enough * usual
    }

    /// The most a government lets them cost.
    pub fn army_limit(&self, me: u8) -> f64 {
        let war = if self.enemies(me).is_empty() {
            1.0
        } else {
            2.0
        };
        let share = self.nations[me as usize]
            .policy
            .share(crate::policy::SAFETY);
        let least = if self.is_weak(me) { 0.3 } else { 0.0 };
        (self.content.rules.policy.army * share * war).max(least)
    }

    fn consider_war(&mut self, me: u8) {
        for them in self.enemies(me) {
            let since = self
                .wars
                .iter()
                .find(|w| w.between(me, them))
                .map_or(0, |w| w.since);
            if self.wants_peace(me, them, self.day() - since)
                && self.rng.f32() < 0.35
                && self.apply(me, Command::OfferPeace { nation: them }).is_ok()
            {
                let name = &self.nations[them as usize].name;
                self.log(me, format!("Offered peace to {name}"));
            }
        }
        let rules = &self.content.rules.war;
        // Only some aims lead a player's nation into wars.
        let eager = match self.nations[me as usize].ai {
            true => self.level(me).war,
            false => self.purpose(me).map_or(0.0, |a| a.war),
        };
        let (early, chance) = (rules.ai_first_war_year, rules.ai_war_chance * eager);
        if self.day() < early.saturating_sub(1) * 365 || !self.enemies(me).is_empty() {
            return;
        }
        if self.rng.f32() >= chance {
            return;
        }
        let ours = self.strength(me);
        let ships = |g: &Game| {
            g.units
                .iter()
                .filter(|u| u.owner == me)
                .filter(|u| g.kind_of(u).domain == Domain::Sea)
                .count()
        };
        let naval = ships(self) >= 2;
        let mut best: Option<(f64, u8)> = None;
        for them in 0..self.nations.len() as u8 {
            let n = &self.nations[them as usize];
            let neighbour = self.cities.iter().filter(|c| c.owner == me).any(|a| {
                self.cities.iter().filter(|c| c.owner == them).any(|b| {
                    let r = &self.world.region;
                    r[a.cell as usize] == r[b.cell as usize]
                })
            });
            let bound = self.has_treaty(me, them, Treaty::Pact);
            if them == me || !n.started || n.fallen || bound || !(neighbour || naval) {
                continue;
            }
            let edge = ours / self.strength(them);
            // It needs less of an edge over those it can't stand.
            let edge = edge * (1.0 - self.trust(me, them) * 0.004);
            if edge > self.level(me).war_edge && best.is_none_or(|b| edge > b.0) {
                best = Some((edge, them));
            }
        }
        if let Some((_, nation)) = best {
            let _ = self.apply(me, Command::DeclareWar { nation });
        }
    }

    /// Cities of these nations, with a dock where they have one.
    pub(crate) fn goals(&self, foes: &[u8]) -> Vec<(u32, Option<u32>)> {
        let theirs = self.cities.iter().filter(|c| foes.contains(&c.owner));
        theirs
            .map(|c| (c.cell, c.docks(&self.content).next().map(|b| b.cell)))
            .collect()
    }

    /// The order that takes a unit against the nearest of these cities.
    pub(crate) fn advance(&self, u: &Unit, cities: &[(u32, Option<u32>)]) -> Option<Order> {
        let k = self.kind_of(u);
        let near = |cells: Vec<u32>| {
            let grid = &self.world.grid;
            cells
                .into_iter()
                .min_by(|&a, &b| grid.dist(a, u.cell).total_cmp(&grid.dist(b, u.cell)))
        };
        let hits_ground = k.weapons.iter().any(|&w| {
            let w = &self.arms[w];
            w.targets.contains(&Domain::Land) && w.guidance != Guidance::AntiRadar
        });
        Some(match k.domain {
            Domain::Land => {
                let r = &self.world.region;
                let here = r[u.cell as usize];
                let there = cities
                    .iter()
                    .map(|c| c.0)
                    .filter(|&c| r[c as usize] == here);
                let goal = near(there.collect())?;
                if k.captures {
                    Order::Move(goal)
                } else if hits_ground {
                    Order::Strike(goal)
                } else {
                    return None;
                }
            }
            Domain::Sea | Domain::Sub => {
                let ports = cities.iter().filter_map(|c| c.1);
                let goal = near(ports.collect())?;
                let grid = &self.world.grid;
                let sea = grid.within(goal, 2);
                let sea = sea.into_iter().find(|&c| self.world.is_water(c))?;
                Order::Patrol(sea)
            }
            // Fighters guard the city closest to the enemy.
            Domain::Air if u.based.is_some() && k.class == Class::Fighter => {
                let own = self.cities.iter().filter(|c| c.owner == u.owner);
                let front = |c: &&City| {
                    let far = |x: &(u32, Option<u32>)| self.world.grid.dist(c.cell, x.0);
                    cities.iter().map(far).fold(f32::MAX, f32::min)
                };
                let city = own.min_by(|a, b| front(a).total_cmp(&front(b)))?;
                let far = self.km_between(u.pos, city.pos) as f64;
                if far * 3.0 > k.range_km {
                    return None;
                }
                Order::Patrol(city.cell)
            }
            Domain::Air if hits_ground && u.based.is_some() => {
                let goal = near(cities.iter().map(|c| c.0).collect())?;
                let far = self.world.km(goal, u.cell) as f64;
                if far * 2.1 > k.range_km {
                    return None;
                }
                Order::Strike(goal)
            }
            _ => return None,
        })
    }

    /// Sends idle units against the nearest enemy city.
    fn campaign(&mut self, me: u8) {
        let cities = self.goals(&self.enemies(me));
        if cities.is_empty() {
            return;
        }
        let mut orders = Vec::new();
        for u in self.units.iter().filter(|u| u.owner == me) {
            let k = self.kind_of(u);
            let idle = u.order == Order::Hold && u.aboard.is_none() && u.hp > k.hp * 0.6;
            // Every third unit stays to guard, and moves are spread over days.
            if !idle
                || k.speed_kmh == 0.0
                || !(self.day() + u.id as u64).is_multiple_of(3)
                || (k.domain == Domain::Land && u.id.is_multiple_of(3))
            {
                continue;
            }
            if let Some(order) = self.advance(u, &cities) {
                orders.push((u.id, order));
            }
        }
        // Finding ways over a big map takes time, so only a few go each day.
        for (id, order) in orders.into_iter().take(4) {
            let units = vec![id];
            let _ = self.apply(
                me,
                Command::Order {
                    units,
                    order,
                    at: None,
                },
            );
        }
    }

    /// Runs every hour: idle units with the mission to attack set off.
    pub(crate) fn run_missions(&mut self) {
        let hour = self.step / STEPS_PER_HOUR;
        let mut orders = Vec::new();
        for u in &self.units {
            let k = self.kind_of(u);
            if u.plan.mission != Mission::Attack
                || u.order != Order::Hold
                || u.aboard.is_some()
                || k.speed_kmh == 0.0
                || u.hp <= k.hp * u.plan.low.max(0.5)
                || !(hour + u.id as u64).is_multiple_of(6)
            {
                continue;
            }
            // Only its chosen nation, if it has one.
            let mut foes = self.enemies(u.owner);
            if let Some(a) = u.plan.against {
                foes.retain(|&f| f == a);
            }
            if let Some(order) = self.advance(u, &self.goals(&foes)) {
                orders.push((u.owner, u.id, order));
            }
        }
        for (owner, id, order) in orders {
            let units = vec![id];
            let _ = self.apply(
                owner,
                Command::Order {
                    units,
                    order,
                    at: None,
                },
            );
        }
    }
}
