//! Aircraft: sorties, patrol zones, escorts and refuelling in the air.

use crate::content::{Domain, UnitKind};
use crate::game::*;
use crate::units::*;
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// A place where tankers wait for aircraft that need fuel.
#[derive(Clone, Serialize, Deserialize)]
pub struct RefuelPoint {
    pub id: u32,
    pub owner: u8,
    pub cell: u32,
    pub pos: Vec3,
    /// Made for this unit's sortie, and gone after it. None if a player put
    /// it there.
    pub guest: Option<u32>,
    /// No tanker can come.
    pub short: bool,
}

/// How close an escort stays.
const ESCORT_KM: f32 = 15.0;

impl Game {
    /// The point around which a unit does what it was ordered to.
    pub fn goal_of(&self, u: &Unit) -> Option<Vec3> {
        match u.order {
            Order::Move(_) | Order::Patrol(_) | Order::Strike(_) => Some(u.spot),
            Order::Attack(t) => self.contacts[u.owner as usize]
                .iter()
                .find(|c| c.unit == t && self.at_war(c.owner, u.owner))
                .map(|c| c.pos),
            Order::Escort(t) => {
                let t = self.unit(t)?;
                (t.based.is_none() && t.aboard.is_none()).then_some(t.pos)
            }
            Order::Refuel(p) => self.refuel_point(p).map(|p| p.pos),
            Order::Convoy(l) => self.convoy_goal(u, l),
            Order::Base(h) => self.host_pos(h),
            _ => None,
        }
    }

    pub fn refuel_point(&self, id: u32) -> Option<&RefuelPoint> {
        self.points.iter().find(|p| p.id == id)
    }

    /// Radius of the area a unit looks after.
    pub fn zone_km(&self, u: &Unit) -> f32 {
        match u.order {
            Order::Escort(_) | Order::Convoy(_) => self.content.rules.war.escort_km,
            _ => u.plan.zone_km,
        }
    }

    pub(crate) fn place_refuel(&mut self, nation: u8, cell: u32, at: Option<Vec3>) -> Done {
        self.valid(cell)?;
        let pos = self.spot_in(cell, at)?;
        let tanker = |u: &Unit| u.owner == nation && self.kind_of(u).tanker > 0.0;
        if !self.units.iter().any(tanker) {
            return Err("You have no tankers. Raise one at an airbase".into());
        }
        self.add_point(nation, cell, pos, None);
        self.send_tankers();
        Ok(())
    }

    pub(crate) fn remove_refuel(&mut self, nation: u8, id: u32) -> Done {
        let mine = |p: &RefuelPoint| p.id == id && p.owner == nation;
        let i = self.points.iter().position(mine);
        self.points
            .remove(i.ok_or("That is not your refuelling point")?);
        Ok(())
    }

    fn add_point(&mut self, owner: u8, cell: u32, pos: Vec3, guest: Option<u32>) {
        let id = self.new_id();
        self.points.push(RefuelPoint {
            id,
            owner,
            cell,
            pos,
            guest,
            short: false,
        });
    }

    /// Where a sortie wants its tanker, if it asked for one.
    fn wants_point(&self, u: &Unit) -> Option<Vec3> {
        let k = self.kind_of(u);
        let sortie = matches!(
            u.order,
            Order::Patrol(_) | Order::Strike(_) | Order::Attack(_) | Order::Escort(_)
        );
        // Computer nations always use the tankers they have.
        let wish = u.plan.tank || self.nations[u.owner as usize].ai;
        if !wish || !sortie || k.domain != Domain::Air || k.tanker > 0.0 {
            return None;
        }
        let base = self.host_pos(u.base?)?;
        let goal = self.goal_of(u)?;
        let far = self.km_between(base, goal);
        // Part of the way there, so the tanker stays behind the front.
        let share = match u.order {
            Order::Patrol(_) | Order::Escort(_) => 0.75,
            _ => 0.6,
        };
        if far <= 150.0 {
            return None;
        }
        // Not over enemy land: closer to home until it is safe.
        let safe = |p: &Vec3| {
            let cell = self.world.grid.nearest(*p, u.cell);
            let owner = self.owner[cell as usize];
            owner == NOBODY || !self.at_war(u.owner, owner)
        };
        let shares = (0..4).map(|i| share - i as f32 * 0.15);
        let mut spots = shares.map(|s| self.toward(base, goal, far * s));
        spots.find(safe)
    }

    /// Makes points for sorties that want one, and sends tankers to all points.
    pub(crate) fn plan_refuelling(&mut self) {
        let near = self.content.rules.war.tanker_km;
        let mut points = std::mem::take(&mut self.points);
        points.retain(|p| {
            let wish = |id| self.unit(id).and_then(|u| self.wants_point(u));
            let kept = |id| wish(id).is_some_and(|w| self.km_between(w, p.pos) < near * 1.5);
            !self.nations[p.owner as usize].fallen && p.guest.is_none_or(kept)
        });
        self.points = points;
        for i in 0..self.units.len() {
            let u = &self.units[i];
            let Some(at) = self.wants_point(u) else {
                continue;
            };
            let (owner, id, cell) = (u.owner, u.id, u.cell);
            let served = |p: &RefuelPoint| p.owner == owner && self.km_between(p.pos, at) < near;
            let tanker = |x: &Unit| x.owner == owner && self.kind_of(x).tanker > 0.0;
            if !self.points.iter().any(served) && self.units.iter().any(tanker) {
                let cell = self.world.grid.nearest(at, cell);
                self.add_point(owner, cell, at, Some(id));
            }
        }
        self.send_tankers();
    }

    /// Keeps one tanker at every point, and a second one to take over.
    fn send_tankers(&mut self) {
        for p in 0..self.points.len() {
            let (id, owner, pos) = {
                let p = &self.points[p];
                (p.id, p.owner, p.pos)
            };
            let serves = |u: &&Unit| u.order == Order::Refuel(id);
            let count = self.units.iter().filter(serves).count();
            let fresh = |u: &Unit| u.fuel > 0.4 * self.kind_of(u).range_km;
            if count >= 2 || self.units.iter().filter(serves).any(fresh) {
                self.points[p].short = false;
                continue;
            }
            let free = |u: &&Unit| {
                let k = self.kind_of(u);
                u.owner == owner
                    && k.tanker > 0.0
                    && u.order == Order::Hold
                    && u.based.is_some()
                    && self.km_between(u.pos, pos) as f64 * 2.5 < k.range_km
            };
            let far = |u: &Unit| self.km_between(u.pos, pos);
            let next = self
                .units
                .iter()
                .filter(free)
                .min_by(|a, b| far(a).total_cmp(&far(b)))
                .and_then(|u| self.unit_index(u.id));
            if let Some(i) = next {
                self.units[i].order = Order::Refuel(id);
                self.units[i].spot = pos;
            }
            self.points[p].short = next.is_none() && count == 0;
        }
    }

    /// The closest tanker with fuel to give, its distance and what it can give.
    fn tanker_for(&self, u: &Unit) -> Option<(usize, f32, f64)> {
        let ask = self.content.rules.war.tanker_km;
        let mut best: Option<(usize, f32, f64)> = None;
        for (i, t) in self.units.iter().enumerate() {
            let k = self.kind_of(t);
            if k.tanker <= 0.0
                || t.owner != u.owner
                || t.based.is_some()
                || !matches!(t.order, Order::Refuel(_) | Order::Patrol(_))
            {
                continue;
            }
            // It is not there yet.
            if self
                .goal_of(t)
                .is_none_or(|g| self.km_between(g, t.pos) > 200.0)
            {
                continue;
            }
            let give = (t.fuel - 0.15 * k.range_km) * k.tanker;
            let far = self.km_between(u.pos, t.pos);
            // Without the order to refuel, only when it is close by.
            let asks = u.plan.tank || far < ask * 0.6;
            if give > 0.0 && asks && u.fuel > far as f64 * 1.1 && best.is_none_or(|b| far < b.1) {
                best = Some((i, far, give));
            }
        }
        best
    }

    /// Whether a flight on the ground should wait for others to come back.
    fn waits_turn(&self, u: &Unit) -> bool {
        let share = match u.order {
            Order::Refuel(_) => 1,
            Order::Patrol(_) if u.plan.turns => 2,
            _ => return false,
        };
        let same = |x: &&Unit| match (x.order, u.order) {
            (Order::Patrol(_), Order::Patrol(_)) => {
                self.km_between(x.spot, u.spot) < u.plan.zone_km.max(50.0)
            }
            (a, b) => a == b,
        };
        let mates = || {
            self.units
                .iter()
                .filter(|x| x.owner == u.owner && x.kind == u.kind)
                .filter(same)
        };
        let up = |x: &&Unit| x.based.is_none() && x.fuel > 0.4 * self.kind_of(x).range_km;
        let there = mates().filter(up).count();
        let wanted = match share {
            1 => 1,
            _ => mates().count().div_ceil(2),
        };
        // Taking off one after another keeps them from coming back together.
        let new = |x: &&Unit| x.based.is_none() && x.fuel > 0.7 * self.kind_of(x).range_km;
        there >= wanted || mates().filter(new).count() >= usize::div_ceil(wanted, 2)
    }

    /// Back to the patrol or escort it left to fight. False without one.
    pub(crate) fn back_to_duty(&mut self, i: usize) -> bool {
        let u = &mut self.units[i];
        let Some((order, spot)) = u.duty.take() else {
            return false;
        };
        (u.order, u.spot, u.on_own) = (order, spot, false);
        u.path.clear();
        true
    }

    pub(crate) fn fly(&mut self, i: usize) {
        if let Some(at) = self.units[i].based {
            if !self.may_take_off(i, at) {
                return;
            }
            self.units[i].based = None;
        }
        let u = &self.units[i];
        let k = self.kind_of(u);
        // Its own idea led too far away, or to nothing.
        if let Some((order, spot)) = u.duty {
            let charge = match order {
                Order::Escort(t) => self.unit(t).map(|t| t.pos),
                _ => None,
            };
            let spot = charge.unwrap_or(spot);
            let zone = u.plan.zone_km.max(100.0) * 2.0;
            let lost = self
                .goal_of(u)
                .is_none_or(|g| self.km_between(g, spot) > zone);
            if lost {
                self.back_to_duty(i);
                return;
            }
        }
        let goal = self.goal_of(u);
        let trim = self.trim(u);
        let step = (k.speed_kmh * trim.speed / STEPS_PER_HOUR as f64) as f32;
        let step = step * self.sky_effect(u.pos, |k| k.fly);
        let burn = step as f64 * trim.fuel;
        let home = self.nearest_host(u);
        let home_km = home
            .and_then(|h| self.host_pos(h))
            .map_or(0.0, |p| self.km_between(p, u.pos));
        let empty = !k.weapons.is_empty()
            && k.weapons
                .iter()
                .zip(&u.ammo)
                .all(|(&w, &a)| self.arms[w].magazine > 0 && a < 1.0);
        let fighting = matches!(u.order, Order::Attack(_) | Order::Strike(_));
        let hurt = u.hp <= k.hp * u.plan.low && u.plan.when_low != WhenLow::FightOn;
        let rebase = matches!(u.order, Order::Base(_));
        let done = goal.is_none() || hurt || (empty && fighting) || u.order == Order::Hold;

        let thirst = k.tanker <= 0.0 && !rebase && !done && u.fuel < 0.75 * k.range_km;
        let tanker = if thirst || u.thirsty {
            self.tanker_for(u)
        } else {
            None
        };
        if let Some((t, far, give)) = tanker {
            // Those close by top up early. Others turn when they must.
            let close = far < self.content.rules.war.tanker_km * 0.6;
            let must = u.fuel < (far * 1.3 + step) as f64 + 0.1 * k.range_km;
            if !done && (u.thirsty || close || must) {
                self.drink(i, t, give, step, burn);
                return;
            }
        }
        self.units[i].thirsty = false;

        let u = &self.units[i];
        // A tanker on the way back counts like a base.
        let back_km = tanker.map_or(home_km, |t| home_km.min(t.1));
        let bingo = u.fuel < back_km as f64 * 1.15 * trim.fuel + burn;
        if !rebase && (done || bingo) {
            self.end_sortie(i, home, step, burn, empty || bingo);
            return;
        }
        let Some(goal) = goal else { return };
        if let Order::Base(h) = u.order {
            self.go_home(i, h, step);
            return;
        }
        // Beside another aircraft it flies in formation.
        if let Order::Escort(t) = u.order
            && let Some(t) = self.unit(t)
            && self.kind_of(t).domain == Domain::Air
            && t.based.is_none()
        {
            let spot = self.escort_spot(u, t);
            let far = self.km_between(u.pos, spot).min(step);
            let pos = self.toward(u.pos, spot, far);
            // Keeping pace with something slow takes little fuel.
            let easy = self.content.rules.war.loiter;
            self.fly_to(i, pos, burn * easy.max((far / step) as f64));
            return;
        }
        // How close it goes, and how wide it circles there.
        let (stop, wide) = match u.order {
            Order::Attack(_) | Order::Strike(_) => {
                let domain = if let Order::Attack(t) = u.order {
                    let c = self.contacts[u.owner as usize].iter().find(|c| c.unit == t);
                    c.map_or(Domain::Land, |c| c.domain)
                } else {
                    Domain::Land
                };
                let r = self.reach(u, domain).max(self.strike_reach(u) as f32);
                if r <= 0.0 {
                    self.units[i].order = Order::Return;
                    return;
                }
                (r * 0.85, 0.0)
            }
            Order::Patrol(_) => (0.0, u.plan.zone_km * 0.6),
            Order::Escort(_) => (0.0, ESCORT_KM),
            _ => (0.0, 0.0),
        };
        let near = self.km_between(u.pos, goal);
        // Tankers and escorts stay close, whatever their speed is.
        let slack = step * if wide > step { 0.3 } else { 0.6 };
        let circles = near <= wide + slack && stop == 0.0;
        let burn = burn
            * if circles {
                self.content.rules.war.loiter
            } else {
                1.0
            };
        let pos = if near > stop.max(wide + slack) {
            self.toward(u.pos, goal, step.min((near - stop.max(wide)).max(1.0)))
        } else {
            let wide = if wide > 0.0 {
                wide
            } else {
                near.max(step * 0.45)
            };
            let p = self.around(u.pos, goal, wide);
            self.toward(u.pos, p, step)
        };
        self.fly_to(i, pos, burn);
    }

    /// The next point on a circle around `goal`.
    fn around(&self, pos: Vec3, goal: Vec3, km: f32) -> Vec3 {
        let grid = &self.world.grid;
        let up = if grid.is_globe() { pos } else { Vec3::Z };
        let out = (pos - goal)
            .try_normalize()
            .unwrap_or(up.any_orthonormal_vector());
        let side = up.cross(out).normalize_or_zero();
        let unit = grid.spacing / self.world.cell_km;
        let p = goal + (out * 0.75 + side * 0.66) * km * unit;
        if grid.is_globe() { p.normalize() } else { p }
    }

    fn fly_to(&mut self, i: usize, pos: Vec3, burn: f64) {
        let cell = self.world.grid.nearest(pos, self.units[i].cell);
        let u = &mut self.units[i];
        u.pos = pos;
        u.cell = cell;
        u.fuel -= burn;
    }

    /// Goes to a tanker and fills up behind it.
    fn drink(&mut self, i: usize, t: usize, give: f64, step: f32, burn: f64) {
        self.units[i].thirsty = true;
        let to = self.units[t].pos;
        let far = self.km_between(self.units[i].pos, to);
        let pos = self.toward(self.units[i].pos, to, step);
        self.fly_to(i, pos, burn);
        if far > step {
            return;
        }
        let full = self.kind_of(&self.units[i]).range_km;
        let ratio = self.kind_of(&self.units[t]).tanker;
        let room = full - self.units[i].fuel;
        // Three steps, half an hour, for a full tank.
        let flow = room.min(give).min(full / 3.0);
        self.units[t].fuel -= flow / ratio;
        let u = &mut self.units[i];
        u.fuel += flow;
        u.thirsty = u.fuel < 0.97 * full;
    }

    /// On the ground: whether there is something to do and it is ready.
    fn may_take_off(&mut self, i: usize, at: Host) -> bool {
        let u = &self.units[i];
        let k = self.kind_of(u);
        let ready = |(&w, &a): (&usize, &f32)| a >= self.arms[w].magazine as f32 * 0.9;
        let full = k.weapons.iter().zip(&u.ammo).all(ready);
        let goal = self.goal_of(u).filter(|_| u.order != Order::Base(at));
        let Some(goal) = goal else {
            // Its charge has landed too, so it waits for the next flight.
            let waits = matches!(u.order, Order::Escort(t) if self.unit(t).is_some());
            if u.order != Order::Hold && !waits {
                self.units[i].order = Order::Hold;
                self.units[i].on_own = false;
                self.units[i].duty = None;
            }
            return false;
        };
        let broken = match at {
            Host::City(c) => self.cities[c as usize]
                .building(k.from)
                .is_some_and(|b| b.broken > 0.0),
            Host::Site(id) => self.building_by_id(id).is_some_and(|b| b.broken > 0.0),
            Host::Unit(_) => false,
        };
        if broken || self.grounded_by(u.pos).is_some() {
            return false;
        }
        let moving = matches!(u.order, Order::Base(_));
        let far = self.km_between(u.pos, goal) as f64;
        let out = if moving { far } else { far * 2.1 };
        if out * self.trim(u).fuel > k.range_km + self.strike_reach(u) * 2.0 {
            // A tanker on the way makes up for it, up to a point.
            let point = self.wants_point(u).filter(|_| far < k.range_km * 0.9);
            let near = self.content.rules.war.tanker_km;
            let help = point.and_then(|at| {
                let mine = |p: &&RefuelPoint| p.owner == u.owner;
                let mut all = self.points.iter().filter(mine);
                all.find(|p| self.km_between(p.pos, at) < near * 1.5)
            });
            // Points are planned every half hour, so a new order waits a bit.
            let (owner, cell) = (u.owner, u.cell);
            let tanker = |x: &Unit| x.owner == owner && self.kind_of(x).tanker > 0.0;
            let hope =
                point.is_some() && help.is_none_or(|p| !p.short) && self.units.iter().any(tanker);
            if !hope {
                let text = format!("{} can't fly that far", u.name);
                self.units[i].order = Order::Hold;
                self.tell(owner, Tone::Bad, cell, text);
                return false;
            }
            let there = |x: &Unit| {
                help.is_some_and(|p| x.order == Order::Refuel(p.id))
                    && x.based.is_none()
                    && help.is_some_and(|p| self.km_between(p.pos, x.pos) < 200.0)
            };
            if !self.units.iter().any(there) {
                return false;
            }
        }
        let fit = u.hp > k.hp * u.plan.low.min(0.8);
        if u.fuel < k.range_km * 0.98 || !((full && fit) || moving) {
            return false; // Still being readied.
        }
        !self.waits_turn(u)
    }

    fn end_sortie(&mut self, i: usize, home: Option<Host>, step: f32, burn: f64, unfinished: bool) {
        self.back_to_duty(i);
        let Some(h) = home else {
            self.units[i].fuel -= burn;
            if self.units[i].fuel <= 0.0 {
                let (o, c) = (self.units[i].owner, self.units[i].cell);
                let text = format!("{} had nowhere to land", self.units[i].name);
                self.units[i].hp = 0.0;
                self.tell(o, Tone::Bad, c, text);
            }
            return;
        };
        // Patrols and unfinished strikes go out again after refuelling.
        let again = match self.units[i].order {
            Order::Patrol(_) => true,
            Order::Escort(t) => self.unit(t).is_some(),
            Order::Refuel(p) => self.refuel_point(p).is_some(),
            Order::Strike(_) => unfinished,
            _ => false,
        };
        if !again {
            self.units[i].order = Order::Return;
        }
        self.go_home(i, h, step);
    }

    fn go_home(&mut self, i: usize, h: Host, step: f32) {
        let Some(goal) = self.host_pos(h) else {
            self.units[i].order = Order::Return;
            return;
        };
        let near = self.km_between(self.units[i].pos, goal);
        let pos = self.toward(self.units[i].pos, goal, step);
        self.fly_to(i, pos, step as f64);
        if near <= step {
            let u = &mut self.units[i];
            u.based = Some(h);
            (u.post, u.post_at) = (u.cell, pos);
            u.on_own = false;
            if u.order == Order::Base(h) {
                u.base = Some(h);
            }
            if let (Order::Base(_), Host::City(c)) = (u.order, h) {
                u.home = c;
            }
            if matches!(u.order, Order::Return | Order::Base(_) | Order::Attack(_)) {
                u.order = Order::Hold;
            }
        }
    }

    /// The place of an escort next to its charge.
    fn escort_spot(&self, u: &Unit, charge: &Unit) -> Vec3 {
        let before = |x: &&Unit| x.id < u.id && x.order == u.order;
        let n = self.units.iter().filter(before).count();
        self.formation(charge.pos, 1 + n)
    }

    /// Whether an escort on the ground or at sea has joined its charge, so that
    /// they move as one.
    pub(crate) fn goes_along(&self, u: &Unit, charge: &Unit) -> bool {
        u.order == Order::Escort(charge.id)
            && !matches!(self.kind_of(u).domain, Domain::Air | Domain::Orbit)
            && self.km_between(u.pos, charge.pos) < self.world.cell_km * 1.6
    }

    /// Moves an escort together with its charge, once it has caught up.
    pub(crate) fn go_along(&mut self, i: usize, charge: u32) -> bool {
        let u = &self.units[i];
        let Some(t) = self.unit(charge).filter(|t| self.goes_along(u, t)) else {
            return false;
        };
        let spot = self.escort_spot(u, t);
        let grid = &self.world.grid;
        // Where the place beside it is closed, it goes right behind.
        let open = |p: Vec3| self.pace(u, grid.nearest(p, t.cell)).is_some();
        let aim = if open(spot) { spot } else { t.pos };
        let k = self.kind_of(u);
        let step = k.speed_kmh * self.trim(u).speed / STEPS_PER_HOUR as f64;
        // A little faster than its charge, to take its place again after a turn.
        let step = step.max(self.km_between(t.pos, t.was) as f64) * 1.25;
        let gap = self.km_between(u.pos, aim);
        let pos = if (gap as f64) <= step {
            aim
        } else {
            self.toward(u.pos, aim, step as f32)
        };
        let cell = grid.nearest(pos, u.cell);
        let fits = self.pace(u, cell).is_some();
        let u = &mut self.units[i];
        u.path.clear();
        u.pos = pos;
        if fits {
            u.cell = cell;
        }
        if gap > 1.0 {
            u.dug = 0.0;
        }
        true
    }

    /// Units on the ground and at sea keep up with what they escort.
    pub(crate) fn keep_up(&mut self, i: usize, charge: u32) {
        let Some(t) = self.unit(charge) else {
            self.units[i].order = Order::Hold;
            self.units[i].path.clear();
            return;
        };
        let u = &self.units[i];
        let spot = self.formation(t.pos, 1 + u.id as usize % 6);
        if self.km_between(u.pos, spot) < self.world.cell_km * 0.7 {
            return;
        }
        let cell = self.world.grid.nearest(spot, t.cell);
        let (cell, spot) = match self.pace(u, cell) {
            Some(_) => (cell, spot),
            None => (t.cell, t.pos),
        };
        if let Ok(way) = self.way(u, cell) {
            self.follow(i, way, spot);
        }
    }

    pub(crate) fn can_escort(&self, i: usize, charge: u32, k: &UnitKind) -> Done {
        let t = self.own_unit(self.units[i].owner, charge)?;
        let to = self.kind_of(&self.units[t]);
        if t == i {
            return Err("It can't escort itself".into());
        }
        if self.units[t].order == Order::Escort(self.units[i].id) {
            return Err("They can't escort each other".into());
        }
        let land = |d: Domain| d == Domain::Land;
        let fits = match k.domain {
            Domain::Air => to.domain != Domain::Orbit,
            d => !matches!(to.domain, Domain::Air | Domain::Orbit) && land(d) == land(to.domain),
        };
        if fits {
            Ok(())
        } else {
            Err(format!("It can't keep up with {}", self.units[t].name))
        }
    }
}
