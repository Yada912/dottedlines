//! The high command: areas of operation, and what units left to it do. Ships
//! escort merchants and patrol sea routes, aircraft watch over them, troops
//! guard key places, and in a war those that may attack set off.

use crate::content::{Class, Domain, Mode};
use crate::game::*;
use crate::grid::NONE;
use crate::plans::{By, Planned};
use crate::units::{Mission, Order, STEPS_PER_HOUR, Unit};
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// See `[staff]` in `data/rules.toml`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaffRules {
    pub near_km: f32,
    pub fade: f32,
    pub seen: f32,
    pub sunk: f32,
    pub enemy: f32,
    pub risky: f32,
    pub guards: usize,
    pub home: f64,
    pub cover: f64,
    pub cover_km: f32,
    pub area_km: f32,
    pub moves: usize,
}

/// The parts of the forces, in the order their numbers are kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Branch {
    Army,
    Navy,
    Air,
}

impl Branch {
    pub const ALL: [Branch; 3] = [Branch::Army, Branch::Navy, Branch::Air];

    pub fn of(domain: Domain) -> Branch {
        match domain {
            Domain::Land => Branch::Army,
            Domain::Sea | Domain::Sub => Branch::Navy,
            _ => Branch::Air,
        }
    }
}

/// How a branch behaves in an area.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
pub enum Stance {
    /// Guards and patrols in peace. In a war a part of it attacks.
    #[default]
    Auto,
    Guard,
    Patrol,
    Attack,
}

impl Stance {
    pub const ALL: [Stance; 4] = [Stance::Auto, Stance::Guard, Stance::Patrol, Stance::Attack];
}

/// An area of operations: some provinces, and the forces that look after them.
/// The first one of a nation holds everything that is in no other.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Area {
    pub id: u32,
    pub name: String,
    /// How many units each branch should have here. Without a number it grows as
    /// the budget allows.
    pub want: [Option<u32>; 3],
    pub stance: [Stance; 3],
    /// Ships guard merchants on routes that start here.
    pub escorts: bool,
    /// New units go to areas with a higher number first.
    pub first: bool,
}

impl Area {
    pub fn new(id: u32, name: &str) -> Area {
        Area {
            id,
            name: name.into(),
            want: [None; 3],
            stance: [Stance::Auto; 3],
            escorts: true,
            first: false,
        }
    }
}

/// The most areas a nation can have.
pub const MOST_AREAS: usize = 8;

impl Game {
    // Areas.

    /// The area a city's province is in.
    pub fn area_of_city(&self, city: u32) -> u32 {
        let Some(c) = self.cities.get(city as usize) else {
            return 0;
        };
        let area = self.cities[c.seat as usize].plan.area;
        let all = &self.nations[c.owner as usize].areas;
        if all.iter().any(|a| a.id == area) {
            area
        } else {
            0
        }
    }

    /// The area a unit belongs to: the one it was given to, or that of its base.
    pub fn area_of(&self, u: &Unit) -> u32 {
        let all = &self.nations[u.owner as usize].areas;
        match u.area {
            Some(a) if all.iter().any(|x| x.id == a) => a,
            _ => self.area_of_city(u.home),
        }
    }

    /// The seats of the provinces in an area.
    pub fn area_seats(&self, nation: u8, area: u32) -> Vec<u32> {
        (0..self.cities.len() as u32)
            .filter(|&s| {
                let c = &self.cities[s as usize];
                c.owner == nation && c.seat == s && self.area_of_city(s) == area
            })
            .collect()
    }

    /// Units of each branch in an area, without satellites.
    pub fn area_forces(&self, nation: u8, area: u32) -> [u32; 3] {
        let mut n = [0; 3];
        for u in self.units.iter().filter(|u| u.owner == nation) {
            let domain = self.kind_of(u).domain;
            if domain != Domain::Orbit && self.area_of(u) == area {
                n[Branch::of(domain) as usize] += 1;
            }
        }
        // What is being raised counts too.
        for j in &self.jobs {
            let c = &self.cities[j.city as usize];
            let domain = self.content.units[j.kind].domain;
            if c.owner == nation && domain != Domain::Orbit && self.area_of_city(j.city) == area {
                n[Branch::of(domain) as usize] += 1;
            }
        }
        n
    }

    /// The same with what the government has planned.
    pub fn area_coming(&self, nation: u8, area: u32) -> [u32; 3] {
        let mut n = self.area_forces(nation, area);
        for p in &self.nations[nation as usize].queue {
            if let Command::Raise { city, kind, .. } = p.command
                && self.area_of_city(city) == area
            {
                n[Branch::of(self.content.units[kind].domain) as usize] += 1;
            }
        }
        n
    }

    /// Drops planned units, so that new wishes count at once.
    fn rethink_units(&mut self, nation: u8) {
        let n = &mut self.nations[nation as usize];
        let ours = |p: &Planned| {
            matches!(p.by, By::Government(_)) && matches!(p.command, Command::Raise { .. })
        };
        let back: f64 = n.queue.iter().filter(|p| ours(p)).map(|p| p.saved).sum();
        n.queue.retain(|p| !ours(p));
        n.money += back;
    }

    /// Changes an area, or makes a new one when its id is not known yet.
    pub(crate) fn set_area(&mut self, nation: u8, area: Area) -> Done {
        let name = area.name.trim();
        if name.is_empty() || name.chars().count() > 24 {
            return Err("A name has 1 to 24 letters".into());
        }
        let area = Area {
            name: name.into(),
            ..area
        };
        let all = &self.nations[nation as usize].areas;
        if let Some(i) = all.iter().position(|a| a.id == area.id) {
            let other = all[i].want != area.want;
            self.nations[nation as usize].areas[i] = area;
            if other {
                self.rethink_units(nation);
            }
            return Ok(());
        }
        if all.len() >= MOST_AREAS {
            return Err(format!("You can have {MOST_AREAS} areas at most"));
        }
        let id = self.new_id();
        let n = &mut self.nations[nation as usize];
        n.areas.push(Area { id, ..area });
        n.auto_areas = false;
        Ok(())
    }

    pub(crate) fn drop_area(&mut self, nation: u8, id: u32) -> Done {
        if id == 0 {
            return Err("The home area always stays".into());
        }
        let n = &mut self.nations[nation as usize];
        n.areas.retain(|a| a.id != id);
        n.auto_areas = false;
        for u in self.units.iter_mut().filter(|u| u.owner == nation) {
            u.area = u.area.filter(|&a| a != id);
        }
        Ok(())
    }

    /// Puts a province into an area.
    pub(crate) fn assign_province(&mut self, nation: u8, city: u32, area: u32) -> Done {
        let seat = self.own_city(nation, city)?.seat;
        let n = &mut self.nations[nation as usize];
        if !n.areas.iter().any(|a| a.id == area) {
            return Err("No such area".into());
        }
        n.auto_areas = false;
        self.cities[seat as usize].plan.area = area;
        self.rethink_units(nation);
        Ok(())
    }

    /// Gives units to an area, or back to that of their base. They serve under
    /// the high command from then on.
    pub(crate) fn assign_units(&mut self, nation: u8, ids: &[u32], area: Option<u32>) -> Done {
        let all = &self.nations[nation as usize].areas;
        if area.is_some_and(|a| !all.iter().any(|x| x.id == a)) {
            return Err("No such area".into());
        }
        for &id in ids {
            let i = self.own_unit(nation, id)?;
            self.units[i].area = area;
            self.units[i].plan.mission = Mission::Command;
        }
        Ok(())
    }

    /// Sorts provinces into areas by where they lie, seen from the capital.
    pub(crate) fn sort_areas(&mut self, nation: u8) -> Done {
        let n = &self.nations[nation as usize];
        let home = self.cities.get(n.capital as usize);
        let home = home.ok_or("Found a city first")?.cell;
        let grid = &self.world.grid;
        let (u, v) = grid.uv(home);
        let near = self.content.rules.staff.area_km;
        let mut put = Vec::new();
        for s in 0..self.cities.len() as u32 {
            let c = &self.cities[s as usize];
            if c.owner != nation || c.seat != s {
                continue;
            }
            let (x, y) = grid.uv(c.cell);
            let mut dx = x - u;
            if grid.is_globe() && dx.abs() > 0.5 {
                dx -= dx.signum();
            }
            // Degrees of longitude get shorter towards the poles.
            let lat = (0.5 - v) * std::f32::consts::PI;
            let wide = if grid.is_globe() {
                2.0 * libm::cosf(lat)
            } else {
                1.0
            };
            let (dx, dy) = (dx * wide, v - y);
            let name = match (dx.abs() > dy.abs(), dx > 0.0, dy > 0.0) {
                _ if self.world.km(home, c.cell) < near => None,
                (true, true, _) => Some("Area East"),
                (true, false, _) => Some("Area West"),
                (false, _, true) => Some("Area North"),
                (false, _, false) => Some("Area South"),
            };
            put.push((s, name));
        }
        for (seat, name) in put {
            let id = match name {
                None => 0,
                Some(name) => {
                    let all = &self.nations[nation as usize].areas;
                    match all.iter().find(|a| a.name == name).map(|a| a.id) {
                        Some(id) => id,
                        None if all.len() >= MOST_AREAS => 0,
                        None => {
                            let id = self.new_id();
                            let area = Area::new(id, name);
                            self.nations[nation as usize].areas.push(area);
                            id
                        }
                    }
                }
            };
            self.cities[seat as usize].plan.area = id;
        }
        self.nations[nation as usize].auto_areas = true;
        Ok(())
    }

    // Danger at sea.

    /// The lane's cells that are looked at. A route is long, and its neighbours
    /// tell the same story.
    fn samples(l: &Lane) -> impl Iterator<Item = u32> + '_ {
        let step = (l.path.len() / 12).max(1);
        l.path.iter().copied().skip(step / 2).step_by(step)
    }

    /// Runs once a day: routes get safer with time, and dangerous where enemies
    /// have been seen or have a port.
    pub(crate) fn watch_lanes(&mut self) {
        let r = self.content.rules.staff;
        for l in &mut self.lanes {
            l.danger *= r.fade;
            if l.danger < 0.02 {
                l.danger = 0.0;
            }
        }
        if self.wars.is_empty() {
            return;
        }
        let today = self.step.saturating_sub(24 * STEPS_PER_HOUR);
        for i in 0..self.lanes.len() {
            let l = &self.lanes[i];
            if l.mode != Mode::Sea || !l.open {
                continue;
            }
            let mut owners = vec![
                self.cities[l.a as usize].owner,
                self.cities[l.b as usize].owner,
            ];
            owners.dedup();
            let spots: Vec<Vec3> = Self::samples(l)
                .map(|c| self.world.grid.pos[c as usize])
                .collect();
            let close = |p: Vec3| spots.iter().any(|&s| self.km_between(s, p) < r.near_km);
            let (mut seen, mut port) = (0, false);
            for &me in &owners {
                let armed = |d: Domain| matches!(d, Domain::Sea | Domain::Sub | Domain::Air);
                seen += self.contacts[me as usize]
                    .iter()
                    .filter(|c| c.seen > today && armed(c.domain) && self.at_war(me, c.owner))
                    .filter(|c| close(c.pos))
                    .count();
                port |= self
                    .cities
                    .iter()
                    .filter(|c| self.at_war(me, c.owner) && c.port(&self.content).is_some())
                    .any(|c| close(c.pos));
            }
            let l = &mut self.lanes[i];
            l.danger += r.seen * seen.min(4) as f32;
            if port {
                l.danger = l.danger.max(r.enemy);
            }
            l.danger = l.danger.min(3.0);
        }
    }

    /// A merchant was sunk here: its route is dangerous now.
    pub(crate) fn mark_danger(&mut self, path: &[u32]) {
        let ends = [path.first(), path.last()];
        let by = self.content.rules.staff.sunk;
        for l in self.lanes.iter_mut().filter(|l| l.mode == Mode::Sea) {
            let own = [l.path.first(), l.path.last()];
            if own == ends || [own[1], own[0]] == ends {
                l.danger = (l.danger + by).min(3.0);
            }
        }
    }

    pub fn is_risky(&self, l: &Lane) -> bool {
        l.danger >= self.content.rules.staff.risky
    }

    /// Ships on a route now, and where they are.
    pub fn merchants(&self, l: &Lane) -> Vec<(u32, Vec3)> {
        let ends = [l.path[0], l.path[l.path.len() - 1]];
        let on_way = |v: &Vehicle| match &v.place {
            Place::Moving { path, at, .. } => {
                let own = [path[0], path[path.len() - 1]];
                let same = own == ends || [own[1], own[0]] == ends;
                let c = path[(*at as usize).min(path.len() - 1)];
                same.then(|| (v.id, self.world.grid.pos[c as usize]))
            }
            Place::Docked { .. } => None,
        };
        self.vehicles.iter().filter_map(on_way).collect()
    }

    /// Warships that look after a route.
    pub fn guards_of(&self, lane: u32) -> impl Iterator<Item = &Unit> {
        self.units.iter().filter(move |u| match (u.order, u.duty) {
            (Order::Convoy(l), _) | (_, Some((Order::Convoy(l), _))) => l == lane,
            _ => false,
        })
    }

    /// Whether a warship of a nation is close enough to cover a merchant.
    pub(crate) fn is_covered(&self, owner: u8, pos: Vec3) -> bool {
        let r = &self.content.rules.staff;
        self.units.iter().any(|u| {
            u.owner == owner
                && self.kind_of(u).domain == Domain::Sea
                && self.kind_of(u).class == Class::Warship
                && self.km_between(u.pos, pos) < r.cover_km
        })
    }

    /// What a ship on a route stays with: a merchant, or nothing right now.
    pub(crate) fn charge_at_sea(&self, u: &Unit, lane: u32) -> Option<Vec3> {
        let l = self.lane(lane)?;
        let all = self.merchants(l);
        let place = self.guards_of(lane).filter(|x| x.id < u.id).count();
        Some(all.get(place % all.len().max(1))?.1)
    }

    /// Stays with a merchant, or goes up and down the route.
    pub(crate) fn guard_lane(&mut self, i: usize, lane: u32) {
        let u = &self.units[i];
        let Some(l) = self.lane(lane).filter(|l| l.open && l.path.len() > 3) else {
            self.units[i].order = Order::Hold;
            self.units[i].path.clear();
            return;
        };
        let grid = &self.world.grid;
        let goal = match self.charge_at_sea(u, lane) {
            Some(at) => {
                let far = self.km_between(u.pos, at) / self.world.cell_km;
                // Finding a long way takes time, and the merchant sails on anyway.
                let wait = far > 6.0 && !u.path.is_empty() && !self.step.is_multiple_of(36);
                if far < 1.2 || wait {
                    return;
                }
                grid.nearest(self.formation(at, 1 + u.id as usize % 5), u.cell)
            }
            None if !u.path.is_empty() => return,
            None => {
                let ends = [l.path[1], l.path[l.path.len() - 2]];
                let far = |c: &u32| grid.dist(*c, u.cell);
                ends.into_iter()
                    .max_by(|a, b| far(a).total_cmp(&far(b)))
                    .unwrap()
            }
        };
        let goal = if self.pace(u, goal).is_some() {
            goal
        } else {
            let near = |c: &u32| grid.dist(*c, goal);
            let inside = l.path[1..l.path.len() - 1].iter().copied();
            inside
                .min_by(|a, b| near(a).total_cmp(&near(b)))
                .unwrap_or(goal)
        };
        if goal == u.cell {
            return;
        }
        match self.way(u, goal) {
            Ok(way) => {
                let spot = self.world.grid.pos[goal as usize];
                self.follow(i, way, spot);
            }
            Err(_) => self.units[i].order = Order::Hold,
        }
    }

    // Command.

    /// Whether the high command decides over a unit.
    pub fn is_commanded(&self, u: &Unit) -> bool {
        let n = &self.nations[u.owner as usize];
        n.ai || (n.policy.staff && u.plan.mission == Mission::Command)
    }

    /// Runs every hour, for each nation a few times a day.
    pub(crate) fn run_staff(&mut self) {
        let hour = self.step / STEPS_PER_HOUR;
        for me in 0..self.nations.len() as u8 {
            let n = &self.nations[me as usize];
            let runs = n.started && !n.fallen && (n.ai || n.policy.staff);
            if !runs || !(hour + me as u64).is_multiple_of(6) {
                continue;
            }
            if n.auto_areas && !n.ai && self.day().is_multiple_of(10) && hour % 24 < 6 {
                let seats = self.cities.iter().enumerate();
                let seats = seats.filter(|(i, c)| c.owner == me && c.seat == *i as u32);
                if seats.count() > 2 {
                    let _ = self.sort_areas(me);
                }
            }
            let mine = |u: &Unit| u.owner == me && self.is_commanded(u);
            if !self.units.iter().any(mine) {
                continue;
            }
            let areas = self.nations[me as usize].areas.clone();
            for area in &areas {
                self.guard_routes(me, area);
                self.watch_skies(me, area);
                if !self.nations[me as usize].ai {
                    self.guard_area(me, area);
                    self.press_on(me, area);
                }
            }
        }
    }

    /// Units of an area that the command may use now, of one branch.
    fn pool(&self, me: u8, area: &Area, branch: Branch) -> Vec<usize> {
        (0..self.units.len())
            .filter(|&i| {
                let u = &self.units[i];
                let k = self.kind_of(u);
                u.owner == me
                    && self.is_commanded(u)
                    && Branch::of(k.domain) == branch
                    && k.domain != Domain::Orbit
                    && k.speed_kmh > 0.0
                    && u.aboard.is_none()
                    && u.training <= 0.0
                    && u.hp > k.hp * u.plan.low.max(0.4)
                    && self.area_of(u) == area.id
            })
            .collect()
    }

    /// Routes of an area by how much they need guards, with the number of ships
    /// each should get.
    fn routes(&self, me: u8, area: &Area) -> Vec<(f64, u32, usize)> {
        let r = &self.content.rules.staff;
        let here = |c: u32| self.cities[c as usize].owner == me && self.area_of_city(c) == area.id;
        let mut all: Vec<(f64, u32, usize)> = self
            .lanes
            .iter()
            .filter(|l| l.mode == Mode::Sea && l.open && l.path.len() > 4)
            .filter(|l| here(l.a) || here(l.b))
            .map(|l| {
                let traffic = self.merchants(l).len();
                let risky = self.is_risky(l);
                // Who sails there already goes on when a day is quiet.
                let kept = self.guards_of(l.id).any(|u| u.owner == me);
                let traffic = traffic + 2 * kept as usize;
                let score = l.danger as f64 * 10.0 + traffic as f64;
                let want = match risky {
                    true => r.guards.min(1 + traffic),
                    false => (traffic > 0) as usize,
                };
                (score, l.id, want)
            })
            .filter(|l| l.2 > 0)
            .collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        all
    }

    /// Spreads the warships of an area over its sea routes, the dangerous ones
    /// first.
    fn guard_routes(&mut self, me: u8, area: &Area) {
        let stance = area.stance[Branch::Navy as usize];
        let war = !self.enemies(me).is_empty();
        let mut ships = self.pool(me, area, Branch::Navy);
        ships.retain(|&i| self.kind_of(&self.units[i]).class == Class::Warship);
        if ships.is_empty() {
            return;
        }
        let r = self.content.rules.staff;
        let mut routes = self.routes(me, area);
        // The first ships always stay near their ports.
        let home = match stance {
            Stance::Patrol => 0,
            _ => (ships.len() as f64 * r.home).ceil() as usize,
        };
        let risky = |g: &Game, id: u32| g.lane(id).is_some_and(|l| g.is_risky(l));
        match stance {
            _ if !area.escorts => routes.clear(),
            Stance::Guard | Stance::Attack => routes.retain(|x| risky(self, x.1)),
            // In a war nobody sails around for show.
            Stance::Auto if war => routes.retain(|x| risky(self, x.1)),
            _ => {}
        }
        // A single ship still goes where merchants are being sunk.
        let danger = routes.first().is_some_and(|x| risky(self, x.1));
        let mut most = ships.len().saturating_sub(home).max(danger as usize);
        for r in &mut routes {
            r.2 = r.2.min(most);
            most -= r.2;
        }
        let mut open: Vec<(u32, usize)> = routes.iter().map(|r| (r.1, r.2)).collect();
        let mut free = Vec::new();
        for i in ships {
            match self.units[i].order {
                Order::Convoy(l) => match open.iter_mut().find(|o| o.0 == l && o.1 > 0) {
                    Some(o) => o.1 -= 1,
                    None => {
                        self.units[i].order = Order::Hold;
                        self.units[i].path.clear();
                        free.push(i);
                    }
                },
                Order::Hold if !self.units[i].on_own => free.push(i),
                _ => {}
            }
        }
        let mut moves = r.moves;
        for (lane, count) in open {
            for _ in 0..count {
                if moves == 0 || free.is_empty() {
                    return;
                }
                moves -= 1;
                let Some(l) = self.lane(lane) else { break };
                let mid = self.world.grid.pos[l.path[l.path.len() / 2] as usize];
                let water = self.world.region[l.path[l.path.len() / 2] as usize];
                let far = |i: &usize| self.km_between(self.units[*i].pos, mid);
                let same = |i: &&usize| {
                    let c = self.units[**i].cell;
                    self.world.region[c as usize] == water || !self.world.is_water(c)
                };
                let near = free.iter().filter(same);
                let near = near.min_by(|a, b| far(a).total_cmp(&far(b))).copied();
                let Some(i) = near else { break };
                free.retain(|&x| x != i);
                let id = self.units[i].id;
                let (name, risky) = (self.units[i].name.clone(), risky(self, lane));
                if self.order(me, &[id], Order::Convoy(lane), None).is_ok() && risky {
                    self.log(me, format!("{name} escorts ships on a dangerous route"));
                }
            }
        }
    }

    /// Aircraft patrol over dangerous sea routes, and over cities close to an
    /// enemy.
    fn watch_skies(&mut self, me: u8, area: &Area) {
        let stance = area.stance[Branch::Air as usize];
        let war = !self.enemies(me).is_empty();
        let planes = self.pool(me, area, Branch::Air);
        if planes.is_empty() {
            return;
        }
        let mut posts: Vec<u32> = Vec::new();
        if area.escorts {
            for (_, id, _) in self.routes(me, area) {
                let l = self.lane(id).expect("just listed");
                if self.is_risky(l) {
                    posts.push(l.path[l.path.len() / 2]);
                }
            }
        }
        if stance == Stance::Patrol || (stance == Stance::Auto && war) {
            posts.extend(
                self.area_seats(me, area.id)
                    .iter()
                    .map(|&s| self.cities[s as usize].cell),
            );
        }
        let ai = self.nations[me as usize].ai;
        let mut moves = self.content.rules.staff.moves;
        let mut idle = Vec::new();
        for i in planes {
            let u = &self.units[i];
            let k = self.kind_of(u);
            let looks = !k.weapons.is_empty() || k.radar_sea_km > 0.0 || k.radar_air_km > 0.0;
            if k.tanker > 0.0 || !looks {
                continue;
            }
            match u.order {
                Order::Patrol(c) => match posts.iter().position(|&p| p == c) {
                    Some(p) => {
                        posts.swap_remove(p);
                    }
                    None if !ai => {
                        let id = u.id;
                        let _ = self.order(me, &[id], Order::Return, None);
                    }
                    None => {}
                },
                Order::Hold if u.based.is_some() => idle.push(i),
                _ => {}
            }
        }
        for post in posts {
            if moves == 0 {
                return;
            }
            let at = self.world.grid.pos[post as usize];
            let far = |i: &usize| self.km_between(self.units[*i].pos, at);
            let fits = |i: &&usize| far(i) as f64 * 3.0 < self.kind_of(&self.units[**i]).range_km;
            let best = idle.iter().filter(fits);
            let best = best.min_by(|a, b| far(a).total_cmp(&far(b))).copied();
            let Some(i) = best else { continue };
            idle.retain(|&x| x != i);
            moves -= 1;
            let id = self.units[i].id;
            let _ = self.order(me, &[id], Order::Patrol(post), None);
        }
    }

    /// Troops and ships that stay at home stand at the key places of an area.
    fn guard_area(&mut self, me: u8, area: &Area) {
        let seats = self.area_seats(me, area.id);
        if seats.is_empty() {
            return;
        }
        let mut troops = self.pool(me, area, Branch::Army);
        let mut ships = self.pool(me, area, Branch::Navy);
        if !self.enemies(me).is_empty() {
            troops.retain(|&i| !self.goes(&self.units[i], area));
            ships.retain(|&i| !self.goes(&self.units[i], area));
        }
        ships.retain(|&i| !matches!(self.units[i].order, Order::Convoy(_)));
        if troops.is_empty() && ships.is_empty() {
            return;
        }
        let watch = area.stance[Branch::Army as usize] == Stance::Patrol;
        let (mut posts, mut sea) = (Vec::new(), Vec::new());
        for &s in &seats {
            let mut d = self.defence_of(s);
            sea.extend(self.sea_posts(&self.posts(s, &d)));
            if watch {
                d.posts[3] = true;
            }
            posts.extend(self.posts(s, &d));
        }
        // In a war the places closest to the enemy come first.
        let foes = self.goals(&self.enemies(me));
        if !foes.is_empty() {
            let grid = &self.world.grid;
            let near = |c: &u32| {
                let far = foes.iter().map(|f| grid.dist(*c, f.0));
                far.fold(f32::MAX, f32::min)
            };
            posts.sort_by(|a, b| near(a).total_cmp(&near(b)));
        }
        self.spread(&troops, &posts, false);
        self.spread(&ships, &sea, true);
    }

    /// Whether a unit left to itself attacks in a war, instead of staying home.
    /// Always the same ones, so that nobody turns back halfway.
    fn goes(&self, u: &Unit, area: &Area) -> bool {
        let branch = Branch::of(self.kind_of(u).domain);
        let share = match area.stance[branch as usize] {
            Stance::Auto => self.purpose(u.owner).map_or(0.6, |a| a.attack),
            Stance::Attack => 1.0,
            _ => 0.0,
        };
        // Ships and aircraft are of little use at home.
        let share = match branch {
            Branch::Army => share,
            _ if share > 0.0 => 1.0,
            _ => 0.0,
        };
        ((u.id * 37 % 100) as f64) < share * 100.0
    }

    /// In a war, the part of the forces that may attack goes for enemy cities.
    fn press_on(&mut self, me: u8, area: &Area) {
        let goals = self.goals(&self.enemies(me));
        if goals.is_empty() {
            return;
        }
        let mut moves = self.content.rules.staff.moves;
        for branch in Branch::ALL {
            for i in self.pool(me, area, branch) {
                let u = &self.units[i];
                let ready = u.order == Order::Hold && !u.on_own;
                if !ready || moves == 0 || !self.goes(u, area) {
                    continue;
                }
                if let Some(order) = self.advance(u, &goals) {
                    let id = u.id;
                    moves -= 1;
                    let _ = self.order(me, &[id], order, None);
                }
            }
        }
    }

    /// What the high command lacks most: an area and a branch with fewer units
    /// than it should have, or ships while routes are in danger.
    pub(crate) fn shortage(&self, me: u8) -> Option<(u32, Branch)> {
        let n = &self.nations[me as usize];
        let mut best: Option<(f64, u32, Branch)> = None;
        for a in &n.areas {
            if self.area_seats(me, a.id).is_empty() {
                continue;
            }
            let have = self.area_coming(me, a.id);
            for b in Branch::ALL {
                let Some(want) = a.want[b as usize] else {
                    continue;
                };
                let lack = want.saturating_sub(have[b as usize]) as f64;
                let score = lack / want.max(1) as f64 + a.first as u8 as f64;
                if lack > 0.0 && best.is_none_or(|x| score > x.0) {
                    best = Some((score, a.id, b));
                }
            }
        }
        if best.is_none() && n.policy.staff {
            for a in n.areas.iter().filter(|a| a.escorts && a.want[1].is_none()) {
                let risky = self.lanes.iter().any(|l| {
                    let here = |c: u32| {
                        self.cities[c as usize].owner == me && self.area_of_city(c) == a.id
                    };
                    l.mode == Mode::Sea
                        && l.open
                        && self.is_risky(l)
                        && (here(l.a) || here(l.b))
                        && self.guards_of(l.id).all(|u| u.owner != me)
                });
                if risky {
                    return Some((a.id, Branch::Navy));
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    /// Whether an area takes more units of a branch.
    pub(crate) fn has_place(&self, me: u8, area: u32, branch: Branch) -> bool {
        let a = self.nations[me as usize]
            .areas
            .iter()
            .find(|a| a.id == area);
        let want = a.and_then(|a| a.want[branch as usize]);
        want.is_none_or(|w| self.area_coming(me, area)[branch as usize] < w)
    }

    /// Everything that waits at its base goes back under the high command.
    pub(crate) fn hand_over_units(&mut self, nation: u8) {
        for u in self.units.iter_mut().filter(|u| u.owner == nation) {
            if matches!(u.plan.mission, Mission::StandBy | Mission::Guard) {
                u.plan.mission = Mission::Command;
            }
        }
    }

    /// The high command lets go of all units.
    pub(crate) fn release_units(&mut self, nation: u8) {
        for u in self.units.iter_mut().filter(|u| u.owner == nation) {
            if u.plan.mission != Mission::Command {
                continue;
            }
            u.plan.mission = Mission::StandBy;
            if matches!(u.order, Order::Convoy(_)) {
                u.order = Order::Hold;
                u.path.clear();
            }
        }
    }

    /// The middle of what a unit on a sea route looks after.
    pub(crate) fn convoy_goal(&self, u: &Unit, lane: u32) -> Option<Vec3> {
        let l = self.lane(lane)?;
        let at = self.charge_at_sea(u, lane);
        let own = || {
            let grid = &self.world.grid;
            let far = |c: &u32| grid.dist(*c, u.cell);
            let near = l.path.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
            grid.pos[*near.unwrap_or(&l.path[0]) as usize]
        };
        Some(at.unwrap_or_else(own))
    }

    pub(crate) fn can_convoy(&self, u: &Unit, lane: u32) -> Done {
        let l = self.lane(lane).ok_or("That route is gone")?;
        let k = self.kind_of(u);
        if l.mode != Mode::Sea || k.domain != Domain::Sea || k.weapons.is_empty() {
            return Err("Only warships can look after a sea route".into());
        }
        let mine = |c: u32| self.cities[c as usize].owner == u.owner;
        if !(mine(l.a) || mine(l.b)) {
            return Err("That is not your route".into());
        }
        Ok(())
    }
}

/// The areas a nation starts with.
pub(crate) fn first_areas() -> Vec<Area> {
    vec![Area::new(0, "Home")]
}

/// Used by commands from the window for an area that has no id yet.
pub const NEW_AREA: u32 = NONE;
