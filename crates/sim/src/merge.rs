//! Two big neighbours growing together into one city.

use crate::content::{Mode, Role};
use crate::game::*;
use crate::grid::NONE;
use crate::units::{Host, Order};

impl Game {
    /// Whether two cities are big enough and close enough to become one.
    pub fn can_merge(&self, city: u32, into: u32) -> Done {
        let (Some(a), Some(b)) = (
            self.cities.get(city as usize),
            self.cities.get(into as usize),
        ) else {
            return Err("No such city".into());
        };
        if city == into || a.owner != b.owner {
            return Err("Both cities must be yours".into());
        }
        let r = &self.content.rules.city;
        if self.world.grid.dist(a.cell, b.cell) > r.merge_distance + 0.3 {
            return Err(format!("{} is too far from {}", a.name, b.name));
        }
        for c in [a, b] {
            if c.buildings[0].size < r.merge_size {
                let name = &self.content.buildings[c.buildings[0].kind].name;
                return Err(format!(
                    "{} needs a {} of size {}",
                    c.name,
                    name.to_lowercase(),
                    r.merge_size
                ));
            }
            if c.buildings.iter().any(|b| !b.work.is_empty()) {
                return Err(format!("Wait for the work in {} to finish", c.name));
            }
        }
        Ok(())
    }

    /// The neighbours a city could take in now, the closest first.
    pub fn merge_partners(&self, city: u32) -> Vec<u32> {
        let far = |c: &u32| {
            let cell = self.cities[*c as usize].cell;
            self.world.grid.dist(self.cities[city as usize].cell, cell)
        };
        let mut all: Vec<u32> = (0..self.cities.len() as u32)
            .filter(|&c| self.can_merge(c, city).is_ok())
            .collect();
        all.sort_by(|a, b| far(a).total_cmp(&far(b)));
        all
    }

    pub(crate) fn merge_cities(&mut self, nation: u8, city: u32, into: u32) -> Done {
        self.own_city(nation, city)?;
        self.can_merge(city, into)?;
        self.leave_province(city);
        self.join_routes(city, into);
        let gone = self.cities[city as usize].clone();
        let c = &mut self.cities[into as usize];
        let (p, q) = (c.population, gone.population);
        let mix = |a: f64, b: f64| (a * p + b * q) / (p + q).max(1.0);
        c.happiness = mix(c.happiness, gone.happiness);
        c.crime = mix(c.crime, gone.crime);
        c.damage = mix(c.damage, gone.damage);
        c.power = mix(c.power, gone.power);
        c.population = p + q;
        c.turnover += gone.turnover;
        c.visitors += gone.visitors;
        c.waiting += gone.waiting;
        for g in 0..c.stock.len() {
            c.stock[g] += gone.stock[g];
            c.incoming[g] += gone.incoming[g];
            c.target[g] += gone.target[g];
        }
        let (name, cell) = (c.name.clone(), c.cell);
        for b in gone.buildings {
            let k = &self.content.buildings[b.kind];
            let c = &mut self.cities[into as usize];
            let same = c.buildings.iter_mut().find(|x| x.kind == b.kind);
            match same {
                // Two of a kind become one as big as both.
                Some(x) if k.role != Role::Outpost => {
                    x.size = (x.size + b.size).min(k.max_level.max(x.size));
                    x.facilities = x.facilities.max(b.facilities);
                    x.broken = x.broken.max(b.broken);
                    if x.firm != b.firm {
                        (x.firm, x.leased) = (None, false);
                    }
                }
                _ => c.buildings.push(b),
            }
        }
        for p in self.province.iter_mut().filter(|p| **p == city) {
            *p = into;
        }
        self.forget_city(city, into);
        self.moved_cities.push((city, into));
        self.nations[nation as usize].borders_stale = true;
        self.refresh_borders();
        self.refresh_roads();
        let text = format!("{} and {name} have become one city", gone.name);
        self.tell(nation, Tone::Good, cell, text);
        Ok(())
    }

    /// Hands a city's routes to the one it joins.
    fn join_routes(&mut self, city: u32, into: u32) {
        let port = |g: &Game, c: u32| g.cities[c as usize].port(&g.content).is_some();
        let both = port(self, city) && port(self, into);
        let owner = self.cities[city as usize].owner;
        let mut keep = Vec::new();
        for mut l in std::mem::take(&mut self.lanes) {
            if l.a != city && l.b != city {
                keep.push(l);
                continue;
            }
            let other = if l.a == city { l.b } else { l.a };
            let twice =
                |x: &Lane| x.mode == l.mode && [(x.a, x.b), (x.b, x.a)].contains(&(into, other));
            if l.mode != Mode::Road {
                // One port or airport stays, and it has routes of its own.
                let both = both && l.mode == Mode::Sea;
                if !both && other != into && !keep.iter().any(twice) {
                    if l.a == city {
                        l.a = into;
                    } else {
                        l.b = into;
                    }
                    keep.push(l);
                }
                continue;
            }
            // The road itself stays, for units and for trucks.
            let way = self.road_way(
                owner,
                &[
                    self.cities[into as usize].cell,
                    self.cities[other as usize].cell,
                ],
            );
            if other != into
                && !keep.iter().any(twice)
                && let Some(path) = way
            {
                keep.push(Lane {
                    a: into,
                    b: other,
                    path,
                    via: Vec::new(),
                    ..l.clone()
                });
            }
            let ends = [l.path[0], l.path[l.path.len() - 1]].map(|c| self.place_at(c));
            let id = self.new_id();
            self.tracks.push(Track {
                id,
                owner,
                path: l.path,
                ends,
                built: l.built,
                level: l.level,
                rise: l.rise,
            });
        }
        self.lanes = keep;
    }

    /// Takes a city off the list. Everything that names a city by its number
    /// follows, and what named this one now names the other.
    fn forget_city(&mut self, city: u32, into: u32) {
        let to = |c: &mut u32| {
            if *c != NONE {
                *c = renumber(*c, city, into);
            }
        };
        let host = |h: &mut Host| {
            if let Host::City(c) = h {
                to(c);
            }
        };
        self.cities.remove(city as usize);
        self.renumber_plans(city, into);
        self.province.iter_mut().for_each(to);
        for c in &mut self.cities {
            to(&mut c.seat);
        }
        for l in &mut self.lanes {
            to(&mut l.a);
            to(&mut l.b);
        }
        for v in &mut self.vehicles {
            to(&mut v.home);
            match &mut v.place {
                Place::Docked { city, .. } => to(city),
                Place::Moving { to: goal, .. } => to(goal),
            }
        }
        for u in &mut self.units {
            to(&mut u.home);
            let hosts = [&mut u.based, &mut u.base];
            hosts.into_iter().flatten().for_each(host);
            let duty = u.duty.as_mut().map(|d| &mut d.0);
            for o in [Some(&mut u.order), duty].into_iter().flatten() {
                if let Order::Base(h) = o {
                    host(h);
                }
            }
        }
        for j in &mut self.jobs {
            to(&mut j.city);
        }
        for n in &mut self.nations {
            to(&mut n.capital);
            n.moving.iter_mut().for_each(|m| to(&mut m.0));
            for o in &mut n.agency.operations {
                o.mark.city.iter_mut().for_each(to);
            }
        }
    }

    /// Nations that run by themselves let their big neighbours grow together.
    pub(crate) fn merge_neighbours(&mut self) {
        let pair = (0..self.cities.len() as u32)
            .filter(|&c| {
                let n = &self.nations[self.cities[c as usize].owner as usize];
                n.ai || n.policy.autopilot()
            })
            .find_map(|c| {
                let people = |c: u32| self.cities[c as usize].population;
                let all = self.merge_partners(c);
                Some((all.into_iter().find(|&x| people(x) <= people(c))?, c))
            });
        if let Some((city, into)) = pair {
            let owner = self.cities[city as usize].owner;
            let _ = self.apply(owner, Command::Merge { city, into });
        }
    }
}

/// The number a city has after `gone` became part of `into`.
pub fn renumber(c: u32, gone: u32, into: u32) -> u32 {
    let c = if c == gone { into } else { c };
    if c > gone { c - 1 } else { c }
}
