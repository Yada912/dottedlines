//! Shooting, missiles, interception, and taking land.

use crate::content::{Class, Domain, Guidance, Mode, Role, Weapon};
use crate::game::*;
use crate::grid::NONE;
use crate::province::Plan;
use crate::units::*;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Unit(u32),
    Cell(u32),
}

/// A missile on its way.
#[derive(Clone, Serialize, Deserialize)]
pub struct Missile {
    pub id: u32,
    pub owner: u8,
    pub weapon: usize,
    pub from: Vec3,
    pub pos: Vec3,
    pub was: Vec3,
    pub goal: Vec3,
    pub target: Target,
    pub(crate) hit: f64,
    /// Nations whose radar follows it.
    pub tracked: Vec<u8>,
}

/// Something to draw. The interface takes these every frame.
pub struct Shot {
    pub from: Vec3,
    pub to: Vec3,
    pub owner: u8,
    pub kind: ShotKind,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ShotKind {
    Hit,
    Miss,
    /// A missile shot down.
    Intercept,
    /// An impact, with its size in km.
    Blast(f32),
}

impl Game {
    /// Weapons shorter than a cell still reach the next one.
    pub(crate) fn weapon_reach(&self, w: &Weapon) -> f32 {
        w.range_km.max(self.world.cell_km * 1.15)
    }

    /// The longest range against a kind of target, without strategic weapons.
    pub(crate) fn reach(&self, u: &Unit, domain: Domain) -> f32 {
        let k = self.kind_of(u);
        let arms = k.weapons.iter().zip(&u.ammo);
        arms.map(|(&w, &a)| (&self.arms[w], a))
            .filter(|(w, a)| {
                w.targets.contains(&domain) && !w.strategic && (w.magazine == 0 || *a >= 1.0)
            })
            .map(|(w, _)| self.weapon_reach(w))
            .fold(0.0, f32::max)
    }

    /// The longest range against a place on land, strategic weapons included.
    pub(crate) fn strike_reach(&self, u: &Unit) -> f64 {
        let k = self.kind_of(u);
        let arms = k.weapons.iter().zip(&u.ammo);
        arms.map(|(&w, &a)| (&self.arms[w], a))
            .filter(|(w, a)| {
                w.targets.contains(&Domain::Land)
                    && w.guidance != Guidance::AntiRadar
                    && (w.magazine == 0 || *a >= 1.0)
            })
            .map(|(w, _)| self.weapon_reach(w))
            .fold(0.0, f32::max) as f64
    }

    pub fn can_strike(&self, u: &Unit, cell: u32) -> Done {
        self.valid(cell)?;
        let k = self.kind_of(u);
        let arms = |f: &dyn Fn(&Weapon) -> bool| k.weapons.iter().any(|&w| f(&self.arms[w]));
        let ground =
            |w: &Weapon| w.targets.contains(&Domain::Land) && w.guidance != Guidance::AntiRadar;
        if !arms(&ground) {
            return Err(format!("{} can't fire at the ground", u.name));
        }
        if self.world.is_water(cell) {
            return Err("Choose a target on land".into());
        }
        match self.owner[cell as usize] {
            NOBODY => return Err("Nobody lives there".into()),
            o if o == u.owner => return Err("That is your own land".into()),
            o if !self.at_war(o, u.owner) => {
                let n = &self.nations[o as usize].name;
                return Err(format!("You are not at war with {n}"));
            }
            _ => {}
        }
        let far = self.km_between(u.pos, self.world.grid.pos[cell as usize]);
        let most = k.weapons.iter().map(|&w| &self.arms[w]);
        let most = most
            .filter(|w| ground(w))
            .map(|w| w.range_km)
            .fold(0.0, f32::max);
        if k.speed_kmh == 0.0 && far > most {
            return Err(format!("Out of range by {:.0} km", far - most));
        }
        Ok(())
    }

    fn armed(&self, u: &Unit, slot: usize) -> bool {
        let w = &self.arms[self.kind_of(u).weapons[slot]];
        u.ready[slot] <= self.step && (w.magazine == 0 || u.ammo[slot] >= 1.0)
    }

    fn spend(&mut self, i: usize, slot: usize) {
        let w = &self.arms[self.kind_of(&self.units[i]).weapons[slot]];
        let wait = (w.reload_hours * STEPS_PER_HOUR as f64).round().max(1.0) as u64;
        let limited = w.magazine > 0;
        let u = &mut self.units[i];
        u.ready[slot] = self.step + wait;
        if limited {
            u.ammo[slot] -= 1.0;
        }
    }

    fn show(&mut self, from: Vec3, to: Vec3, owner: u8, kind: ShotKind) {
        // Nobody collects these in a game without graphics.
        if self.shots.len() < 400 {
            self.shots.push(Shot {
                from,
                to,
                owner,
                kind,
            });
        }
    }

    /// Every unit that can fire does.
    pub(crate) fn fight(&mut self) {
        for i in 0..self.units.len() {
            let u = &self.units[i];
            if u.based.is_some() || u.aboard.is_some() || u.hp <= 0.0 {
                continue;
            }
            for slot in 0..u.ammo.len() {
                if !self.armed(&self.units[i], slot) {
                    continue;
                }
                let w = self.arms[self.kind_of(&self.units[i]).weapons[slot]].clone();
                if let Order::Strike(cell) = self.units[i].order
                    && w.targets.contains(&Domain::Land)
                    && w.guidance != Guidance::AntiRadar
                {
                    let goal = self.units[i].spot;
                    if self.km_between(self.units[i].pos, goal) <= self.weapon_reach(&w) {
                        self.shoot_place(i, slot, &w, cell);
                    }
                    continue;
                }
                if w.strategic || self.units[i].plan.fire == Fire::Hold {
                    continue;
                }
                if let Some(t) = self.choose_target(i, &w) {
                    self.shoot_unit(i, slot, &w, t);
                } else if w.targets.contains(&Domain::Sea)
                    && self.step.is_multiple_of(STEPS_PER_HOUR)
                {
                    self.raid(i, slot, &w);
                }
            }
        }
    }

    /// The best target in range that the nation can see. Better crews weigh
    /// how much harm they can do; recruits take the closest.
    fn choose_target(&self, i: usize, w: &Weapon) -> Option<u32> {
        let u = &self.units[i];
        let reach = self.weapon_reach(w);
        let mut best: Option<(f32, u32)> = None;
        for c in &self.contacts[u.owner as usize] {
            if c.seen + 1 < self.step
                || !w.targets.contains(&c.domain)
                || !self.at_war(u.owner, c.owner)
            {
                continue;
            }
            let far = self.km_between(u.pos, c.pos);
            if far > reach {
                continue;
            }
            // Only missiles that home on radars can use a rough bearing.
            let homing = w.guidance == Guidance::AntiRadar;
            let Some(t) = self.unit(c.unit) else { continue };
            if (homing && !self.emits(t)) || (!homing && c.error > 0.0) {
                continue;
            }
            if u.plan.fire == Fire::Defend {
                let danger = self.reach(t, self.kind_of(u).domain);
                if far > danger.max(self.world.cell_km * 1.2) {
                    continue;
                }
            }
            let class = c.kind.map(|k| self.content.units[k].class);
            let mut score = far / reach;
            if u.order == Order::Attack(c.unit) {
                score -= 10.0;
            }
            if u.plan.against == Some(c.owner) {
                score -= 2.5;
            }
            if class.is_some() && class == u.plan.priority {
                score -= 5.0;
            }
            if u.tier >= 1 {
                score += (t.hp / self.kind_of(t).hp) as f32;
            }
            if u.tier >= 2
                && matches!(
                    class,
                    Some(Class::AirDefence | Class::Electronic | Class::Radar)
                )
            {
                score -= 0.7;
            }
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, c.unit));
            }
        }
        best.map(|b| b.1)
    }

    /// The chance to hit, from skill, cover, movement and jamming.
    fn aim(&self, u: &Unit, w: &Weapon, t: &Unit) -> f64 {
        let mut p = w.hit * self.crew(u).hit * self.crew(t).dodge;
        if t.plan.movement == Movement::Evasive {
            p *= 0.75;
        }
        if self.kind_of(t).domain == Domain::Land {
            p *= 1.0 - 0.45 * t.dug;
            let ground = self.world.terrain[t.cell as usize] as usize;
            let rough = self.content.terrain.get(ground).map_or(1.0, |t| t.road);
            p *= if rough >= 1.35 { 0.8 } else { 1.0 };
        }
        if u.shaken > 0 {
            p *= 0.5;
        }
        if self.kind_of(t).domain != Domain::Sub {
            p *= self.sky_effect(t.pos, |k| k.aim) as f64;
        }
        if w.guidance == Guidance::Radar {
            p *= self
                .clear_air(u.owner, t.pos)
                .min(self.clear_air(u.owner, u.pos)) as f64;
        }
        p.min(0.97)
    }

    fn shoot_unit(&mut self, i: usize, slot: usize, w: &Weapon, target: u32) {
        let Some(t) = self.unit_index(target) else {
            return;
        };
        self.spend(i, slot);
        let (u, v) = (&self.units[i], &self.units[t]);
        let (from, to, owner, id) = (u.pos, v.pos, u.owner, u.id);
        let p = self.aim(u, w, v);
        if w.flight_kmh > 0.0 {
            let weapon = self.kind_of(u).weapons[slot];
            self.launch(owner, weapon, from, to, Target::Unit(target), p);
            return;
        }
        let hit = (self.rng.f32() as f64) < p;
        // A battered unit has less to shoot with.
        let force = 0.5 + 0.5 * self.units[i].hp / self.kind_of(&self.units[i]).hp;
        let harm = w.damage * force * (0.7 + 0.6 * self.rng.f32() as f64);
        self.show(
            from,
            to,
            owner,
            if hit { ShotKind::Hit } else { ShotKind::Miss },
        );
        if hit {
            self.hurt(t, harm, owner, id);
        }
    }

    fn launch(&mut self, owner: u8, weapon: usize, from: Vec3, goal: Vec3, to: Target, hit: f64) {
        let id = self.new_id();
        self.missiles.push(Missile {
            id,
            owner,
            weapon,
            from,
            pos: from,
            was: from,
            goal,
            target: to,
            hit,
            tracked: Vec::new(),
        });
    }

    fn shoot_place(&mut self, i: usize, slot: usize, w: &Weapon, cell: u32) {
        // The place may have changed hands since the order.
        if self.can_strike(&self.units[i], cell).is_err() {
            self.units[i].order = Order::Hold;
            return;
        }
        self.spend(i, slot);
        let u = &self.units[i];
        let (from, owner) = (u.pos, u.owner);
        let goal = u.spot;
        let p = (w.hit * self.crew(u).hit).min(0.97);
        let weapon = self.kind_of(u).weapons[slot];
        let victim = self.owner[cell as usize];
        if w.strategic && w.ballistic {
            // One launch for each order: these are not for spraying.
            self.units[i].order = Order::Hold;
            let text = format!(
                "{} launched by {}",
                w.name, self.nations[owner as usize].name
            );
            self.tell(victim, Tone::Bad, cell, text);
        }
        if w.flight_kmh > 0.0 {
            self.launch(owner, weapon, from, goal, Target::Cell(cell), p);
            return;
        }
        let hit = (self.rng.f32() as f64) < p;
        self.show(
            from,
            goal,
            owner,
            if hit { ShotKind::Hit } else { ShotKind::Miss },
        );
        if hit {
            self.impact(owner, cell, goal, w);
        }
    }

    /// Something explodes on the ground.
    fn impact(&mut self, by: u8, cell: u32, at: Vec3, w: &Weapon) {
        let wide = w.blast_km.max(self.world.cell_km * 0.6);
        let mut near: Vec<usize> = (0..self.units.len())
            .filter(|&i| {
                let u = &self.units[i];
                u.owner != by
                    && u.aboard.is_none()
                    && matches!(self.kind_of(u).domain, Domain::Land | Domain::Air)
                    && (self.kind_of(u).domain == Domain::Land || u.based.is_some())
                    && self.km_between(u.pos, at) <= wide
            })
            .collect();
        // A cell is large, so an ordinary warhead finds one unit at most.
        if !w.nuclear && near.len() > 1 {
            near = vec![near[self.rng.below(near.len())]];
        }
        // Aircraft parked at a base only suffer from some of the hits.
        for i in near {
            let shelter = if self.units[i].based.is_some() {
                0.25
            } else {
                1.0
            };
            let cover = 1.0 - 0.4 * self.units[i].dug;
            self.hurt(i, w.damage * shelter * cover, by, 0);
        }
        self.show(
            at,
            at,
            by,
            ShotKind::Blast(if w.nuclear { 160.0 } else { 26.0 }),
        );
        let holds = |c: &City| c.cell == cell || c.buildings.iter().any(|b| b.cell == cell);
        let Some(i) = self.cities.iter().position(holds) else {
            return;
        };
        let roll = self.rng.f32() as f64;
        let slot = self.rng.below(self.cities[i].buildings.len());
        let war = &self.content.rules.war;
        let c = &mut self.cities[i];
        let owner = c.owner;
        let text = if w.nuclear {
            c.population *= 0.45;
            c.happiness *= 0.3;
            c.damage = 0.95;
            for b in &mut c.buildings {
                b.size = b.size.div_ceil(2);
                b.facilities = b.facilities.div_ceil(2);
            }
            for s in &mut c.stock {
                *s *= 0.3;
            }
            format!("{} was hit by a nuclear weapon", c.name)
        } else {
            c.population *= 1.0 - w.damage * 0.0004;
            c.happiness = (c.happiness - w.damage * 0.0012).max(0.0);
            c.damage = (c.damage + w.damage * war.damage_per_hit).min(0.9);
            let b = &mut c.buildings[slot];
            // Bombing wears down facilities first and then size.
            if roll < w.damage * 0.004 {
                if b.facilities > 1 {
                    b.facilities -= 1;
                } else if b.size > 1 {
                    b.size -= 1;
                }
            }
            if !self.step.is_multiple_of(12) {
                return;
            }
            format!("{} is under fire", c.name)
        };
        self.tell(owner, Tone::Bad, cell, text);
    }

    fn hurt(&mut self, i: usize, harm: f64, by: u8, shooter: u32) {
        let u = &mut self.units[i];
        if u.hp <= 0.0 {
            return;
        }
        u.hp -= harm;
        self.gain_experience(shooter, i, harm);
        let u = &self.units[i];
        let (owner, cell, name, dead) = (u.owner, u.cell, u.name.clone(), u.hp <= 0.0);
        if dead {
            self.nations[by as usize].kills += 1;
            self.nations[owner as usize].losses += 1;
            for w in self.wars.iter_mut().filter(|w| w.between(by, owner)) {
                w.lost += 1;
            }
            let foe = self.nations[owner as usize].name.clone();
            let killer = self.unit(shooter).map(|s| s.name.clone());
            self.tell(owner, Tone::Bad, cell, format!("{name} was destroyed"));
            let text = match killer {
                Some(k) => format!("{k} destroyed {foe} {name}"),
                None => format!("{foe} {name} was destroyed"),
            };
            self.tell(by, Tone::Good, cell, text);
        }
    }

    /// Warships and aircraft sink enemy merchant ships that come near.
    fn raid(&mut self, i: usize, slot: usize, w: &Weapon) {
        let u = &self.units[i];
        if u.plan.fire != Fire::Free {
            return;
        }
        let k = self.kind_of(u);
        let radar = if self.emits(u) { k.radar_sea_km } else { 0.0 };
        let sees = k
            .sight_km
            .max(radar)
            .max(k.sonar_km)
            .max(self.world.cell_km * 1.2);
        let reach = self.weapon_reach(w).min(sees);
        let prey = self.vehicles.iter().position(|v| {
            self.content.vehicles[v.kind].mode == Mode::Sea
                && self.at_war(u.owner, v.owner)
                && match &v.place {
                    Place::Moving { path, at, .. } => {
                        let c = path[(*at as usize).min(path.len() - 1)];
                        self.km_between(self.world.grid.pos[c as usize], u.pos) < reach
                    }
                    Place::Docked { .. } => false,
                }
        });
        let Some(v) = prey else { return };
        let Place::Moving { path, at, to } = self.vehicles[v].place.clone() else {
            return;
        };
        let (from, owner) = (u.pos, u.owner);
        let cell = path[(at as usize).min(path.len() - 1)];
        let goal = self.world.grid.pos[cell as usize];
        let mut p = w.hit * self.crew(u).hit * 0.6;
        // Escorts lay smoke, jam and get in the way.
        if self.is_covered(self.vehicles[v].owner, goal) {
            p *= self.content.rules.staff.cover;
        }
        self.spend(i, slot);
        let hit = (self.rng.f32() as f64) < p;
        self.show(
            from,
            goal,
            owner,
            if hit { ShotKind::Hit } else { ShotKind::Miss },
        );
        if !hit {
            return;
        }
        self.mark_danger(&path);
        let ship = self.vehicles.remove(v);
        if let (Some(c), true) = (&ship.cargo, to != NONE) {
            let stock = &mut self.cities[to as usize].incoming[c.good];
            *stock = (*stock - c.amount).max(0.0);
            self.nations[ship.owner as usize].money -= c.paid;
            self.nations[ship.owner as usize].this_month.trade -= c.paid;
        }
        let name = self.content.vehicles[ship.kind].name.clone();
        self.tell(
            ship.owner,
            Tone::Bad,
            cell,
            format!("{name} sunk by {}", self.nations[owner as usize].name),
        );
        let of = &self.nations[ship.owner as usize].name;
        let text = format!("Sank a {} from {of}", name.to_lowercase());
        self.tell(owner, Tone::Good, cell, text);
    }

    /// Missiles fly on, and anyone who can tries to stop them.
    pub(crate) fn fly_missiles(&mut self) {
        let mut all = std::mem::take(&mut self.missiles);
        let mut left = Vec::new();
        for mut m in all.drain(..) {
            let w = self.arms[m.weapon].clone();
            let mut lost = false;
            if let Target::Unit(id) = m.target {
                match self.unit(id) {
                    Some(t) if t.based.is_none() && t.aboard.is_none() => {
                        // Switching off leaves an anti-radar missile guessing.
                        lost = w.guidance == Guidance::AntiRadar && !self.emits(t);
                        if !lost {
                            m.goal = t.pos;
                        }
                    }
                    _ => lost = true,
                }
            }
            let step = (w.flight_kmh / STEPS_PER_HOUR as f64) as f32;
            m.was = m.pos;
            let arrives = self.km_between(m.pos, m.goal) <= step;
            m.pos = self.toward(m.pos, m.goal, step);
            if self.intercept(&mut m, &w, arrives) {
                continue;
            }
            if !arrives {
                left.push(m);
                continue;
            }
            let hit = (self.rng.f32() as f64) < m.hit * if lost { 0.25 } else { 1.0 };
            match m.target {
                Target::Unit(id) => {
                    let t = self.unit_index(id).filter(|_| hit);
                    let kind = if t.is_some() {
                        ShotKind::Blast(30.0)
                    } else {
                        ShotKind::Miss
                    };
                    self.show(m.goal, m.goal, m.owner, kind);
                    if let Some(t) = t {
                        self.hurt(t, w.damage, m.owner, 0);
                    }
                }
                Target::Cell(cell) if hit => self.impact(m.owner, cell, m.goal, &w),
                Target::Cell(_) => self.show(m.goal, m.goal, m.owner, ShotKind::Miss),
            }
        }
        // Nothing launches while missiles fly, but keep it safe.
        left.append(&mut self.missiles);
        self.missiles = left;
    }

    fn intercept(&mut self, m: &mut Missile, w: &Weapon, arrives: bool) -> bool {
        // A ballistic missile is only low enough in its last moments.
        let kind = if w.ballistic {
            Domain::Ballistic
        } else {
            Domain::Missile
        };
        m.tracked.clear();
        let gap = |g: &Game, p: Vec3| {
            let end = g.km_between(p, m.pos);
            if w.ballistic {
                end
            } else {
                end.min(g.km_between(p, m.was))
            }
        };
        for u in &self.units {
            if u.owner != m.owner && !m.tracked.contains(&u.owner) && self.emits(u) {
                let k = self.kind_of(u);
                let clear = self.clear_air(u.owner, u.pos);
                let reach = k.radar_air_km * clear * if w.ballistic { 2.0 } else { 0.75 };
                if reach > 0.0 && gap(self, u.pos) < reach {
                    m.tracked.push(u.owner);
                }
            }
        }
        if w.ballistic && !arrives {
            return false;
        }
        for i in 0..self.units.len() {
            let u = &self.units[i];
            if u.based.is_some()
                || u.aboard.is_some()
                || u.hp <= 0.0
                || !self.at_war(u.owner, m.owner)
                || u.plan.fire == Fire::Hold
            {
                continue;
            }
            for slot in 0..u.ammo.len() {
                let d = &self.arms[self.kind_of(&self.units[i]).weapons[slot]];
                let u = &self.units[i];
                if !d.targets.contains(&kind) || !self.armed(u, slot) {
                    continue;
                }
                // Short-range guns only guard their own ship.
                let own = m.target == Target::Unit(u.id);
                let close = d.range_km < 10.0;
                let seen = m.tracked.contains(&u.owner) || own;
                if (close && !(own && arrives)) || !seen {
                    continue;
                }
                let far = gap(self, u.pos);
                if !close && far > d.range_km * if w.ballistic { 0.6 } else { 1.0 } {
                    continue;
                }
                let mut p = d.hit * self.crew(u).hit * if w.ballistic { 0.7 } else { 1.0 };
                if d.guidance == Guidance::Radar {
                    p *= self.clear_air(u.owner, u.pos) as f64;
                }
                let (from, owner) = (u.pos, u.owner);
                self.spend(i, slot);
                let hit = (self.rng.f32() as f64) < p;
                let kind = if hit {
                    ShotKind::Intercept
                } else {
                    ShotKind::Miss
                };
                self.show(from, m.pos, owner, kind);
                if hit {
                    self.nations[owner as usize].intercepted += 1;
                    if w.strategic {
                        let cell = self.world.grid.nearest(m.goal, self.units[i].cell);
                        let text = format!(
                            "{} shot down a {}",
                            self.units[i].name,
                            w.name.to_lowercase().trim_end_matches('s')
                        );
                        self.tell(owner, Tone::Good, cell, text);
                    }
                    return true;
                }
            }
        }
        false
    }

    /// Troops take the land they stand on, once nobody defends it.
    pub(crate) fn capture(&mut self) {
        for i in 0..self.units.len() {
            let u = &self.units[i];
            if u.aboard.is_some() || !self.kind_of(u).captures || u.hp <= 0.0 {
                continue;
            }
            let (me, cell) = (u.owner, u.cell);
            let mut cells = vec![cell];
            cells.extend(self.world.grid.near(cell));
            for c in cells {
                let o = self.owner[c as usize];
                if o == NOBODY || o == me || !self.at_war(o, me) || self.world.is_water(c) {
                    continue;
                }
                let held = self.units.iter().any(|x| {
                    x.owner == o
                        && x.cell == c
                        && x.aboard.is_none()
                        && self.kind_of(x).domain == Domain::Land
                });
                let city = self.cities.iter().position(|x| x.cell == c);
                // A city has to be entered.
                if held || (city.is_some() && c != cell) {
                    continue;
                }
                match city {
                    Some(city) => self.take_city(city as u32, me),
                    None => self.seize(c, me),
                }
            }
        }
    }

    /// A cell changes hands.
    pub(crate) fn seize(&mut self, c: u32, to: u8) {
        let i = c as usize;
        let from = std::mem::replace(&mut self.owner[i], to);
        if from != NOBODY {
            let n = &mut self.nations[from as usize];
            n.cells -= 1;
            n.borders_stale = true;
        }
        let near = self.cities.iter().filter(|x| x.owner != to);
        let outpost =
            |b: &&Building| b.cell == c && self.content.buildings[b.kind].role == Role::Outpost;
        let lost: Vec<u32> = near
            .flat_map(|x| &x.buildings)
            .filter(outpost)
            .map(|b| b.id)
            .collect();
        for id in lost {
            self.hand_over(id, to);
        }
        self.painted[i] = false;
        self.province[i] = NONE;
        let n = &mut self.nations[to as usize];
        n.cells += 1;
        n.borders_stale = true;
        self.land_version += 1;
    }

    pub(crate) fn take_city(&mut self, city: u32, to: u8) {
        self.leave_province(city);
        let c = &mut self.cities[city as usize];
        c.plan = Plan {
            budget: c.plan.budget,
            cells: c.plan.cells,
            ..Plan::default()
        };
        let from = std::mem::replace(&mut c.owner, to);
        c.happiness *= 0.5;
        c.population *= 0.9;
        c.auto = true;
        let (name, cell) = (c.name.clone(), c.cell);
        // Its province goes with it, except where troops still hold out.
        let holds: Vec<u32> = self
            .units
            .iter()
            .filter(|u| u.owner == from && self.kind_of(u).domain == Domain::Land)
            .map(|u| u.cell)
            .collect();
        for c in 0..self.owner.len() as u32 {
            let i = c as usize;
            if self.owner[i] == from
                && (self.province[i] == city || c == cell)
                && !holds.contains(&c)
            {
                self.seize(c, to);
            }
        }
        for v in self.vehicles.iter_mut().filter(|v| v.home == city) {
            v.owner = to;
        }
        self.lose_capital(city, from);
        self.drop_firms(city);
        self.jobs.retain(|j| j.city != city);
        let next = self.cities.iter().position(|c| c.owner == from);
        for u in &mut self.units {
            if u.home == city && u.owner == from {
                u.home = next.map_or(NONE, |n| n as u32);
            }
            if u.owner == from && u.based == Some(Host::City(city)) {
                u.based = None;
                u.order = Order::Return;
            }
        }
        // Outposts on land that did not fall stay with their nation.
        let c = &self.cities[city as usize];
        let (kept, gone): (Vec<&Building>, Vec<&Building>) = c
            .buildings
            .iter()
            .filter(|b| self.content.buildings[b.kind].role == Role::Outpost)
            .partition(|b| self.owner[b.cell as usize] == from);
        let kept: Vec<u32> = kept.iter().map(|b| b.id).collect();
        let gone: Vec<u32> = gone.iter().map(|b| b.id).collect();
        for id in kept {
            self.hand_over(id, from);
        }
        for id in gone {
            self.leave_host(Host::Site(id));
        }
        let (a, b) = (
            self.nations[from as usize].name.clone(),
            self.nations[to as usize].name.clone(),
        );
        self.tell(from, Tone::Bad, cell, format!("{b} took {name}"));
        self.tell(to, Tone::Good, cell, format!("{name} taken from {a}"));
        if next.is_none() {
            self.fall(from, to);
        }
    }
}
