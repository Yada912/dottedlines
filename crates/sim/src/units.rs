//! Units: raising, training, grouping, orders and movement.
//!
//! The war runs in steps of ten minutes. Each step goes: move, sense
//! (`sense.rs`), fight (`combat.rs`). Units only act on what their nation can
//! see, which is its list of contacts.

use crate::content::{Class, Domain, Mode, RoadLevel, Role, Trim, UnitKind};
use crate::game::*;
use crate::path;
use crate::sense::Contact;
use glam::Vec3;
use serde::{Deserialize, Serialize};

pub const STEPS_PER_HOUR: u64 = 6;
/// Steps in a day.
const DAY: f64 = 144.0;

#[derive(Clone, Serialize, Deserialize)]
pub struct Unit {
    pub id: u32,
    pub kind: usize,
    /// Index in its nation's designs.
    pub design: usize,
    /// Index in the game's models: the kind with the parts it has now.
    pub model: usize,
    /// Days until it has the parts of its design; 0 when nothing is happening.
    pub refit: f64,
    pub owner: u8,
    pub name: String,
    pub hp: f64,
    pub tier: u8,
    /// Experience since it reached its tier.
    pub xp: f64,
    /// Days of training left before the next tier.
    pub training: f64,
    pub group: Option<u32>,
    pub pos: Vec3,
    /// Where it was a step ago, to draw smooth movement.
    pub was: Vec3,
    pub cell: u32,
    /// The city that supports it, or [`NONE`].
    pub home: u32,
    pub order: Order,
    /// The exact place the order is about.
    pub spot: Vec3,
    /// Where it returns after acting on its own.
    pub post: u32,
    pub(crate) post_at: Vec3,
    /// Acting on its own judgement instead of an order.
    pub on_own: bool,
    /// The patrol or escort it goes back to after a fight.
    pub(crate) duty: Option<(Order, Vec3)>,
    /// On its way to a tanker, or behind one.
    pub thirsty: bool,
    /// Cells to steer for in straight lines, the last one first.
    pub path: Vec<u32>,
    /// The exact point where the path ends.
    pub(crate) end: Vec3,
    /// Aircraft on the ground, or on a carrier.
    pub based: Option<Host>,
    /// Where aircraft go back to while it is within reach.
    pub base: Option<Host>,
    /// The ship carrying this land unit.
    pub aboard: Option<u32>,
    /// The ship it was made with. It needs no room at a base on land.
    pub mother: Option<u32>,
    /// Aircraft: km it can still fly. Satellites: days left.
    pub fuel: f64,
    /// Shots left for each of the kind's weapons.
    pub ammo: Vec<f32>,
    /// The step at which each weapon can fire again.
    pub(crate) ready: Vec<u64>,
    /// How well it is dug in, 0 to 1.
    pub dug: f64,
    /// Steps of disorder after a landing.
    pub(crate) shaken: u32,
    pub plan: Behaviour,
    /// The area of operations it was given to. Otherwise that of its base.
    pub area: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Host {
    City(u32),
    /// An outpost with room for aircraft, by its building's id.
    Site(u32),
    Unit(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    Hold,
    Move(u32),
    /// Chase and fight a unit for as long as it can be found.
    Attack(u32),
    /// Fire at a place.
    Strike(u32),
    /// Aircraft circle there and return to refuel. Others go back and forth.
    Patrol(u32),
    /// Land units get onto a ship.
    Board(u32),
    /// A ship puts its land units ashore.
    Land(u32),
    /// Aircraft land here, and move their home here.
    Base(Host),
    /// Back to a base for repairs and ammunition.
    Return,
    /// Stay with one of its own units and fight what comes near.
    Escort(u32),
    /// Tankers wait at a refuelling point, by its id.
    Refuel(u32),
    /// A warship looks after the merchants on a sea route, by its id.
    Convoy(u32),
}

/// Standing orders. Units follow them without being told.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Behaviour {
    pub fire: Fire,
    pub movement: Movement,
    pub radar: Radar,
    pub throttle: Throttle,
    pub height: Height,
    pub mission: Mission,
    /// The nation to fight first.
    pub against: Option<u8>,
    /// What it shoots first when there is a choice.
    pub priority: Option<Class>,
    /// At or below this share of its hp it does `when_low`.
    pub low: f64,
    pub when_low: WhenLow,
    /// Practises while it has nothing else to do.
    pub exercise: bool,
    /// Goes to meet enemies by itself, as far as its training allows.
    pub initiative: bool,
    /// Aircraft: how far around its place a patrol looks after.
    pub zone_km: f32,
    /// Flights with the same patrol take turns, so that some are always there.
    pub turns: bool,
    /// Asks for tankers to fly further and stay longer.
    pub tank: bool,
}

impl Default for Behaviour {
    fn default() -> Self {
        Self {
            fire: Fire::Free,
            movement: Movement::Direct,
            radar: Radar::Auto,
            throttle: Throttle::Cruise,
            height: Height::Normal,
            mission: Mission::StandBy,
            against: None,
            priority: None,
            low: 0.35,
            when_low: WhenLow::FallBack,
            exercise: true,
            initiative: true,
            zone_km: 150.0,
            turns: false,
            tank: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fire {
    Free,
    /// Only at enemies that are close enough to hurt it.
    Defend,
    Hold,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Movement {
    Direct,
    /// Slower through rough ground and around known enemies, but harder to see.
    Covered,
    /// Zigzags: slower and harder to hit.
    Evasive,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Radar {
    /// On, except when hiding or, from the third tier, when hunted by an
    /// anti-radar missile.
    Auto,
    On,
    Off,
}
/// What idle units look for by themselves in a war.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mission {
    /// Wait for orders, and meet enemies that come close.
    StandBy,
    /// Go for enemy cities.
    Attack,
    /// Throw enemies off its own nation's land and out of its waters.
    Defend,
    /// Seek out enemy units, far away too.
    Hunt,
    /// Look after the key places of the province it is based in.
    Guard,
    /// The high command decides.
    Command,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Throttle {
    Slow,
    Cruise,
    Full,
}
/// Aircraft fly low, normal or high. Submarines run deep (low) or shallow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Height {
    Low,
    Normal,
    High,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WhenLow {
    FightOn,
    FallBack,
    DigIn,
}

/// A unit being raised.
#[derive(Clone, Serialize, Deserialize)]
pub struct Job {
    pub city: u32,
    pub kind: usize,
    pub design: usize,
    /// The division it is raised for.
    pub division: Option<u32>,
    pub cell: u32,
    pub pos: Vec3,
    pub done: f64,
    /// It comes with what it usually carries.
    pub full: bool,
}

impl Game {
    pub fn unit(&self, id: u32) -> Option<&Unit> {
        self.unit_index(id).map(|i| &self.units[i])
    }

    /// Ids only grow, so the list stays sorted.
    pub(crate) fn unit_index(&self, id: u32) -> Option<usize> {
        self.units.binary_search_by_key(&id, |u| u.id).ok()
    }

    pub fn kind_of(&self, u: &Unit) -> &UnitKind {
        &self.models[u.model].stats
    }

    /// What its speed and height settings do to it now.
    pub fn trim(&self, u: &Unit) -> Trim {
        let rules = &self.content.rules.war;
        let mut all = Trim::default();
        let domain = self.kind_of(u).domain;
        // Standing still, the engine setting makes no difference.
        if domain == Domain::Air || !u.path.is_empty() {
            match u.plan.throttle {
                Throttle::Slow => all = all.and(&rules.slow),
                Throttle::Cruise => {}
                Throttle::Full => all = all.and(&rules.full),
            }
        }
        match (domain, u.plan.height) {
            (Domain::Air, Height::Low) => all.and(&rules.low_flight),
            (Domain::Air, Height::High) => all.and(&rules.high_flight),
            (Domain::Sub, Height::Low) => all.and(&rules.deep),
            _ => all,
        }
    }

    pub(crate) fn own_unit(&self, nation: u8, id: u32) -> Result<usize, String> {
        self.unit_index(id)
            .filter(|&i| self.units[i].owner == nation)
            .ok_or_else(|| "That is not your unit".into())
    }

    /// Distance over the ground.
    pub fn km_between(&self, a: Vec3, b: Vec3) -> f32 {
        let grid = &self.world.grid;
        let cells = if grid.is_globe() {
            2.0 * libm::asinf((a.distance(b) * 0.5).min(1.0)) / grid.spacing
        } else {
            a.distance(b)
        };
        cells * self.world.cell_km
    }

    /// The point `km` from `a` on the straight way to `b`.
    pub(crate) fn toward(&self, a: Vec3, b: Vec3, km: f32) -> Vec3 {
        let all = self.km_between(a, b);
        if all <= km || all < 0.01 {
            return b;
        }
        let t = km / all;
        if !self.world.grid.is_globe() {
            return a + (b - a) * t;
        }
        let angle = 2.0 * libm::asinf((a.distance(b) * 0.5).min(1.0));
        let s = libm::sinf(angle);
        if angle < 1e-3 {
            return a.lerp(b, t).normalize();
        }
        if s < 1e-4 {
            // Opposite sides of the globe: any way is as good.
            return (a + (b - a) * t + a.any_orthonormal_vector() * 0.1).normalize();
        }
        (a * (libm::sinf((1.0 - t) * angle) / s) + b * (libm::sinf(t * angle) / s)).normalize()
    }

    /// How many units a city's building supports, and how many it has.
    pub fn support(&self, city: u32, building: usize) -> (u32, u32) {
        let c = &self.cities[city as usize];
        let kinds = &self.content.buildings;
        // Outposts of the city make room as well.
        let room = |b: &Building| match b.kind == building {
            true => b.size as u32 * kinds[building].supports,
            _ if kinds[b.kind].serves.contains(&building) => b.size as u32 * kinds[b.kind].supports,
            _ => 0,
        };
        let room = c.buildings.iter().map(room).sum();
        let from = |kind: usize| self.content.units[kind].from == building;
        // What came with a ship lives on the ship.
        let own = |u: &&Unit| u.home == city && u.mother.is_none() && from(u.kind);
        let has = self.units.iter().filter(own);
        let coming = self.jobs.iter().filter(|j| j.city == city && from(j.kind));
        (room, (has.count() + coming.count()) as u32)
    }

    /// Units that don't move are placed on a cell; others appear at their base.
    pub fn can_raise(&self, nation: u8, city: u32, kind: usize, cell: Option<u32>) -> Done {
        let designs = &self.science(nation).designs;
        let design = designs.get(kind).filter(|d| !d.gone);
        let kind = design.ok_or("No such unit")?.kind;
        let k = &self.content.units[kind];
        self.need_tech(nation, k.tech)?;
        let c = self.cities.get(city as usize);
        let c = c
            .filter(|c| c.owner == nation)
            .ok_or("That is not your city")?;
        let base = &self.content.buildings[k.from];
        if c.building(k.from).is_none_or(|b| b.size == 0) {
            return Err(format!(
                "{} needs {}",
                c.name,
                crate::economy::a(&base.name.to_lowercase())
            ));
        }
        if k.icebreaker {
            self.near_ice(city)?;
        }
        let (room, used) = self.support(city, k.from);
        if used >= room {
            return Err(format!(
                "{}'s {} can't support more. Raise its size",
                c.name,
                base.name.to_lowercase()
            ));
        }
        if let Some(cell) = cell {
            self.valid(cell)?;
            if self.owner[cell as usize] != nation || self.world.is_water(cell) {
                return Err("Choose a place on your own land".into());
            }
        }
        Ok(())
    }

    pub(crate) fn raise(
        &mut self,
        nation: u8,
        city: u32,
        kind: usize,
        cell: Option<u32>,
        at: Option<Vec3>,
        full: bool,
    ) -> Done {
        self.can_raise(nation, city, kind, cell)?;
        let design = kind;
        let k = self.standard(nation, design);
        let kind = self.science(nation).designs[design].kind;
        let c = &self.cities[city as usize];
        let base = c.building(k.from).map_or(c.cell, |b| b.cell);
        let placed = cell.filter(|_| k.speed_kmh == 0.0);
        let cell = placed.unwrap_or(base);
        let pos = self.spot_in(cell, at.filter(|_| placed.is_some()))?;
        let cost = k.cost;
        let job = Job {
            city,
            kind,
            design,
            division: None,
            cell,
            pos,
            done: 0.0,
            full,
        };
        let cost = cost + self.wing_cost(nation, &job);
        self.pay(nation, cost)?;
        self.nations[nation as usize].this_month.military -= cost;
        self.jobs.push(job);
        Ok(())
    }

    /// What a new unit of this kind usually carries, as far as the nation can
    /// make it: designs and how many of each.
    pub fn wing(&self, nation: u8, kind: usize) -> Vec<(usize, u32)> {
        let science = self.science(nation);
        let all = self.content.units[kind].wing.iter().copied();
        all.filter(|w| science.has(self.content.units[w.0].tech))
            .collect()
    }

    pub fn wing_price(&self, nation: u8, kind: usize) -> f64 {
        let one = |&(d, n): &(usize, u32)| self.standard(nation, d).cost * n as f64;
        self.wing(nation, kind).iter().map(one).sum()
    }

    pub(crate) fn wing_cost(&self, nation: u8, job: &Job) -> f64 {
        if job.full {
            self.wing_price(nation, job.kind)
        } else {
            0.0
        }
    }

    /// How many units a base raises at the same time.
    pub fn lines(&self, b: &Building) -> u32 {
        self.content.rules.war.lines + b.facilities as u32
    }

    /// Runs once a day: raises, trains, pays for and resupplies units.
    pub(crate) fn run_military(&mut self) {
        let mut ready = Vec::new();
        let mut busy: Vec<(u32, usize, u32)> = Vec::new();
        let drill = self.cities.iter();
        let drill = drill.map(|c| 1.0 + self.focus_gain(c, |f| f.units));
        let drill: Vec<f64> = drill.collect();
        for (i, j) in self.jobs.iter_mut().enumerate() {
            let c = &self.cities[j.city as usize];
            let science = &self.nations[c.owner as usize].science;
            let model = science.designs.get(j.design).map_or(0, |d| d.model);
            let k = &self.models[model].stats;
            let Some(b) = c.building(k.from) else {
                continue;
            };
            if b.broken > 0.0 {
                continue;
            }
            // Better facilities raise more units at a time.
            let line = busy.iter().position(|l| l.0 == j.city && l.1 == k.from);
            let line = line.unwrap_or_else(|| {
                busy.push((j.city, k.from, 0));
                busy.len() - 1
            });
            if busy[line].2 >= self.content.rules.war.lines + b.facilities as u32 {
                continue;
            }
            busy[line].2 += 1;
            j.done +=
                drill[j.city as usize] * c.work_speed() * (1.0 + 0.2 * (b.facilities as f64 - 1.0));
            if j.done >= k.build_days {
                ready.push(i);
            }
        }
        for i in ready.into_iter().rev() {
            let job = self.jobs.remove(i);
            self.spawn(job);
        }
        for i in 0..self.units.len() {
            let u = &self.units[i];
            let k = &self.models[u.model].stats;
            let mut cost = self.unit_upkeep(u) / DAYS_PER_YEAR;
            let (_, skill) = self.at_base(u);
            // Exercises near a base, on the side of everything else.
            let practice = self
                .exercise(u)
                .filter(|_| skill > 0.0 && self.exercises(u));
            let (price, learned) = practice.unwrap_or_default();
            cost += price;
            let rules = &self.content.rules.war;
            let hurt = u.hp < k.hp;
            let fix = if skill > 0.0 && hurt && k.repair_cost > 0.0 {
                let broke = self.nations[u.owner as usize].money < 0.0;
                let pace = if broke { rules.repair_broke } else { 1.0 };
                let share = (1.0 - u.hp / k.hp).min(skill * pace / rules.repair_days);
                cost += share * k.repair_cost * rules.repair_price;
                share * k.hp
            } else {
                0.0
            };
            let owner = u.owner as usize;
            let (tiers, days) = (
                rules.tiers.len() as u8,
                rules.satellite_years * DAYS_PER_YEAR,
            );
            let old = k.domain == Domain::Orbit && days > 0.0 && u.fuel <= 1.0;
            let u = &mut self.units[i];
            u.hp += fix;
            u.xp += learned;
            if k.domain == Domain::Orbit {
                u.fuel -= 1.0;
                if old {
                    u.hp = 0.0;
                }
            }
            let mut news = None;
            if u.training > 0.0 && (skill > 0.0 || k.domain == Domain::Orbit) {
                u.training -= skill;
                if u.training <= 0.0 {
                    u.training = 0.0;
                    u.xp = 0.0;
                    u.tier = (u.tier + 1).min(tiers - 1);
                    let tier = &rules.tiers[u.tier as usize].name;
                    news = Some(format!("{} is now {}", u.name, tier.to_lowercase()));
                }
            }
            let (cell, name) = (u.cell, u.name.clone());
            let n = &mut self.nations[owner];
            n.money -= cost;
            n.this_month.military -= cost;
            if let Some(text) = news {
                self.tell(owner as u8, Tone::Good, cell, text);
            }
            if old {
                let text = format!("{name} reached the end of its life");
                self.tell(owner as u8, Tone::Info, cell, text);
            }
        }
        self.bury();
    }

    fn spawn(&mut self, job: Job) {
        let owner = self.cities[job.city as usize].owner;
        let id = self.add_design(owner, job.city, job.design, job.cell);
        let name = self.units[self.units.len() - 1].name.clone();
        self.units.last_mut().expect("just added").group = job.division;
        if self.content.units[job.kind].domain == Domain::Land {
            let u = self.units.last_mut().expect("just added");
            (u.pos, u.was, u.spot) = (job.pos, job.pos, job.pos);
            (u.post_at, u.end) = (job.pos, job.pos);
        }
        if self.nations[owner as usize].policy.staff {
            self.units.last_mut().expect("just added").plan.mission = Mission::Command;
        } else if self.guards_here(job.city) {
            self.units.last_mut().expect("just added").plan.mission = Mission::Guard;
        }
        if self.nations[owner as usize].ai {
            let crew = self.level(owner).crew;
            self.units.last_mut().expect("just added").tier = crew;
        }
        let what = &self.nations[owner as usize].science.designs[job.design].name;
        let text = format!("{what} ready: {name}");
        self.tell(owner, Tone::Good, job.cell, text);
        if job.full {
            for (design, count) in self.wing(owner, job.kind) {
                for _ in 0..count {
                    self.add_design(owner, job.city, design, job.cell);
                    let crew = self.level(owner).crew;
                    let ai = self.nations[owner as usize].ai;
                    let u = self.units.last_mut().expect("just added");
                    u.mother = Some(id);
                    u.tier = if ai { crew } else { 0 };
                    match u.based {
                        Some(_) => (u.based, u.base) = (Some(Host::Unit(id)), Some(Host::Unit(id))),
                        None => u.aboard = Some(id),
                    }
                }
            }
        }
    }

    /// Puts a finished unit on the map, for scenarios and tests.
    pub fn add_unit(&mut self, owner: u8, home: u32, kind: usize, cell: u32) -> u32 {
        self.add_design(owner, home, kind, cell)
    }

    fn add_design(&mut self, owner: u8, home: u32, design: usize, cell: u32) -> u32 {
        let d = &self.nations[owner as usize].science.designs[design];
        let (kind, model, plain) = (d.kind, d.model, d.name.clone());
        let name = self.unit_name(owner, home, kind, &plain);
        let id = self.new_id();
        let k = &self.models[model].stats;
        let pos = self.place_at(cell);
        let flies = k.domain == Domain::Air;
        let years = self.content.rules.war.satellite_years;
        self.units.push(Unit {
            id,
            kind,
            design,
            model,
            refit: 0.0,
            owner,
            name,
            hp: k.hp,
            tier: 0,
            xp: 0.0,
            training: 0.0,
            group: None,
            pos,
            was: pos,
            cell,
            home,
            order: Order::Hold,
            spot: pos,
            post: cell,
            post_at: pos,
            on_own: false,
            duty: None,
            thirsty: false,
            path: Vec::new(),
            end: pos,
            based: flies.then_some(Host::City(home)),
            base: flies.then_some(Host::City(home)),
            aboard: None,
            mother: None,
            fuel: if k.domain == Domain::Orbit {
                years * DAYS_PER_YEAR
            } else {
                k.range_km
            },
            ammo: k
                .weapons
                .iter()
                .map(|&w| self.arms[w].magazine as f32)
                .collect(),
            ready: vec![0; k.weapons.len()],
            dug: 0.0,
            shaken: 0,
            plan: Behaviour::default(),
            area: None,
        });
        id
    }

    /// How fast a unit is refilled and repaired where it is. 0 is not at all.
    fn at_base(&self, u: &Unit) -> (f64, f64) {
        let k = &self.models[u.model].stats;
        let level = |b: &Building| 1.0 + 0.3 * (b.facilities as f64 - 1.0);
        let skill = |c: &City| {
            let level = c.building(k.from).map_or(1, |b| b.facilities);
            1.0 + 0.3 * (level as f64 - 1.0)
        };
        match (k.domain, u.based) {
            (Domain::Orbit, _) => (1.0, 1.0),
            (Domain::Air, Some(Host::City(c))) => {
                let s = skill(&self.cities[c as usize]);
                (s, s)
            }
            (Domain::Air, Some(Host::Site(b))) => {
                let s = self.building_by_id(b).map_or(0.0, level);
                (s, s * 0.7)
            }
            (Domain::Air, Some(Host::Unit(_))) => (0.7, 0.7),
            (Domain::Air, None) => (0.0, 0.0),
            _ if u.aboard.is_some() => (0.5, 0.5),
            _ => {
                let reach = self.content.rules.war.base_km.max(self.world.cell_km * 1.5);
                let city = self
                    .cities
                    .iter()
                    .filter(|c| c.owner == u.owner)
                    .filter(|c| {
                        let near = |at: Vec3| self.km_between(at, u.pos) < reach;
                        if k.domain == Domain::Land {
                            near(c.pos)
                        } else {
                            c.docks(&self.content).any(|b| near(b.pos))
                        }
                    })
                    .map(skill)
                    .fold(0.0, f64::max);
                let mut care = (city, city);
                let reach = self.outpost_reach();
                let mine = self.cities.iter().filter(|c| c.owner == u.owner);
                for b in mine.flat_map(|c| &c.buildings).filter(|b| b.size > 0) {
                    let kind = &self.content.buildings[b.kind];
                    let serves = kind.serves.contains(&k.from);
                    if (serves || kind.supplies.contains(&k.from))
                        && self.km_between(b.pos, u.pos) < reach
                    {
                        care.0 = care.0.max(level(b));
                        care.1 = care.1.max(if serves { level(b) * 0.8 } else { 0.0 });
                    }
                }
                care
            }
        }
    }

    pub fn is_supplied(&self, u: &Unit) -> bool {
        self.at_base(u).0 > 0.0
    }

    pub fn outpost_reach(&self) -> f32 {
        let km = self.content.rules.outposts.reach_km;
        km.max(self.world.cell_km * 1.5)
    }

    /// The price and days of the next training tier.
    pub fn drill_cost(&self, u: &Unit) -> Option<(f64, f64)> {
        let next = self.content.rules.war.tiers.get(u.tier as usize + 1)?;
        Some((next.cost * self.kind_of(u).cost, next.days))
    }

    pub(crate) fn drill(&mut self, nation: u8, ids: &[u32]) -> Done {
        let mut all = Vec::new();
        let mut cost = 0.0;
        for &id in ids {
            let i = self.own_unit(nation, id)?;
            let u = &self.units[i];
            if u.training <= 0.0
                && self.experience(u) >= 1.0
                && let Some((price, days)) = self.drill_cost(u)
            {
                cost += price;
                all.push((i, days));
            }
        }
        if all.is_empty() {
            return Err("They need more experience first".into());
        }
        self.pay(nation, cost)?;
        self.nations[nation as usize].this_month.military -= cost;
        for (i, days) in all {
            self.units[i].training = days;
        }
        Ok(())
    }

    pub(crate) fn group(&mut self, nation: u8, ids: &[u32], on: bool) -> Done {
        let all = ids.iter().map(|&id| self.own_unit(nation, id));
        let all = all.collect::<Result<Vec<_>, _>>()?;
        let group = on.then(|| self.new_id());
        for i in all {
            self.units[i].group = group;
        }
        Ok(())
    }

    pub(crate) fn behave(&mut self, nation: u8, ids: &[u32], plan: Behaviour) -> Done {
        for &id in ids {
            let i = self.own_unit(nation, id)?;
            let low = if plan.low.is_finite() { plan.low } else { 0.0 };
            let zone = if plan.zone_km.is_finite() {
                plan.zone_km
            } else {
                0.0
            };
            self.units[i].plan = Behaviour {
                low: low.clamp(0.0, 0.95),
                zone_km: zone.clamp(0.0, 1500.0),
                ..plan
            };
        }
        Ok(())
    }

    pub(crate) fn disband(&mut self, nation: u8, ids: &[u32]) -> Done {
        for &id in ids {
            let i = self.own_unit(nation, id)?;
            self.units[i].hp = 0.0;
        }
        self.bury();
        Ok(())
    }

    /// Gives an order to several units. Succeeds if any of them can do it.
    /// `at` is the exact place inside the order's cell.
    pub(crate) fn order(
        &mut self,
        nation: u8,
        ids: &[u32],
        order: Order,
        at: Option<Vec3>,
    ) -> Done {
        let mut done = Err("Select a unit first".to_owned());
        let at = match order {
            Order::Move(c) | Order::Strike(c) | Order::Patrol(c) | Order::Land(c) => {
                self.valid(c)?;
                self.spot_in(c, at)?
            }
            _ => Vec3::ZERO,
        };
        let mut placed = 0;
        for &id in ids {
            let i = self.own_unit(nation, id)?;
            let r = self.order_one(i, order, at, placed);
            if r.is_ok() {
                placed += 1;
                let u = &mut self.units[i];
                u.on_own = false;
                u.duty = None;
                u.thirsty = false;
                u.dug = if order == Order::Hold { u.dug } else { 0.0 };
                (u.post, u.post_at) = match order {
                    Order::Move(_) | Order::Land(_) => {
                        (u.path.first().copied().unwrap_or(u.cell), u.end)
                    }
                    _ => (u.cell, u.pos),
                };
            }
            if done.is_err() {
                done = r;
            }
        }
        done
    }

    /// `place` is the unit's place in the formation, counted from 0.
    fn order_one(&mut self, i: usize, order: Order, at: Vec3, place: usize) -> Done {
        let u = &self.units[i];
        let k = self.kind_of(u).clone();
        let id = u.id;
        if k.domain == Domain::Orbit {
            return Err("Satellites follow their orbit".into());
        }
        if u.aboard.is_some() {
            return Err(format!(
                "{} is aboard a ship. Order the ship to land it",
                u.name
            ));
        }
        let still = k.speed_kmh == 0.0;
        match order {
            Order::Hold => {
                let air = u.based.is_none() && k.domain == Domain::Air;
                self.units[i].spot = u.pos;
                self.units[i].order = if air { Order::Return } else { Order::Hold };
                self.units[i].path.clear();
                return Ok(());
            }
            Order::Strike(cell) => {
                self.can_strike(&self.units[i], cell)?;
            }
            Order::Attack(target) => {
                let seen = self.contacts[u.owner as usize]
                    .iter()
                    .find(|c| c.unit == target);
                let seen = seen.ok_or("Nobody knows where that is")?;
                if !self.at_war(u.owner, seen.owner) {
                    let n = &self.nations[seen.owner as usize].name;
                    return Err(format!("You are not at war with {n}"));
                }
            }
            Order::Base(host) => {
                if k.domain != Domain::Air {
                    return Err("Only aircraft use airbases".into());
                }
                self.can_host(u.owner, &k, host, id)?;
            }
            Order::Board(ship) => {
                let s = self.own_unit(u.owner, ship)?;
                let lift = self.kind_of(&self.units[s]).lift;
                let used = self.units.iter().filter(|x| {
                    x.aboard == Some(ship) || (x.id != id && x.order == Order::Board(ship))
                });
                if k.domain != Domain::Land || still || lift == 0 {
                    return Err("Only land units can board a transport".into());
                }
                if used.count() >= lift {
                    return Err(format!("{} is full", self.units[s].name));
                }
            }
            Order::Escort(t) => self.can_escort(i, t, &k)?,
            Order::Convoy(l) => self.can_convoy(u, l)?,
            Order::Refuel(p) => {
                let mine = self.refuel_point(p).is_some_and(|p| p.owner == u.owner);
                if !mine || k.tanker <= 0.0 {
                    return Err("Only tankers can wait there".into());
                }
            }
            Order::Land(_) if !self.units.iter().any(|x| x.aboard == Some(id)) => {
                return Err("Nobody is aboard to land".into());
            }
            _ => {}
        }
        if still && !matches!(order, Order::Strike(_)) {
            return Err(format!("{} can't move", u.name));
        }
        let goal = match order {
            Order::Move(c) | Order::Patrol(c) => Some(c),
            Order::Land(c) => Some(self.beach(u, c)?),
            Order::Board(ship) => {
                let s = self.own_unit(u.owner, ship)?;
                let at = self.units[s].cell;
                let near = self.world.grid.within(at, 1);
                let shore = near.into_iter().find(|&c| !self.world.is_water(c));
                Some(shore.ok_or("Bring the ship to a coast first")?)
            }
            _ => None,
        };
        let mut spot = at;
        if let Some(goal) = goal.filter(|_| k.domain != Domain::Air) {
            let mut to = (goal, self.world.grid.pos[goal as usize]);
            if matches!(order, Order::Move(_) | Order::Patrol(_)) {
                self.can_stand(&self.units[i], goal)?;
                // A group stands around the place instead of on one point.
                let p = self.formation(at, place);
                let cell = self.world.grid.nearest(p, goal);
                to = match self.pace(&self.units[i], cell) {
                    Some(_) => (cell, p),
                    None => (goal, at),
                };
                spot = to.1;
            }
            let way = self.way(&self.units[i], to.0)?;
            self.follow(i, way, to.1);
        } else {
            self.units[i].path.clear();
            if matches!(order, Order::Move(_) | Order::Patrol(_)) {
                spot = self.formation(at, place);
            }
        }
        let u = &mut self.units[i];
        u.order = order;
        u.spot = spot;
        Ok(())
    }

    /// Checks a place inside a cell, or gives the cell's middle.
    pub(crate) fn spot_in(&self, cell: u32, at: Option<Vec3>) -> Result<Vec3, String> {
        let grid = &self.world.grid;
        let Some(p) = at else {
            return Ok(self.place_at(cell));
        };
        let p = if grid.is_globe() {
            p.normalize_or_zero()
        } else {
            p
        };
        if p.is_finite() && grid.nearest(p, cell) == cell {
            Ok(p)
        } else {
            Err("That place is off the map".into())
        }
    }

    /// Where things stand in a cell: at the city or structure there, or in the
    /// middle.
    pub fn place_at(&self, cell: u32) -> Vec3 {
        let city = self.cities.iter().find(|c| c.cell == cell);
        let all = || self.cities.iter().flat_map(|c| &c.buildings);
        city.map(|c| c.pos)
            .or_else(|| all().find(|b| b.cell == cell).map(|b| b.pos))
            .unwrap_or(self.world.grid.pos[cell as usize])
    }

    /// The n-th place of a group standing around a point.
    pub(crate) fn formation(&self, at: Vec3, n: usize) -> Vec3 {
        if n == 0 {
            return at;
        }
        let grid = &self.world.grid;
        let (east, north) = if grid.is_globe() {
            let east = Vec3::Y.cross(at).try_normalize().unwrap_or(Vec3::X);
            (east, at.cross(east))
        } else {
            (Vec3::X, Vec3::Y)
        };
        // Rings of 6, 12, 18 and so on.
        let (mut ring, mut k) = (1, n - 1);
        while k >= ring * 6 {
            k -= ring * 6;
            ring += 1;
        }
        let turn = k as f32 / (ring * 6) as f32 * std::f32::consts::TAU;
        let far = ring as f32 * grid.spacing * 0.4;
        let p = at + (east * libm::cosf(turn) + north * libm::sinf(turn)) * far;
        if grid.is_globe() { p.normalize() } else { p }
    }

    fn can_stand(&self, u: &Unit, goal: u32) -> Done {
        match self.pace(u, goal) {
            Some(_) => Ok(()),
            None => Err(match self.kind_of(u).domain {
                Domain::Land if self.world.is_water(goal) => {
                    "Land units need a ship to cross water".into()
                }
                Domain::Land => {
                    let n = &self.nations[self.owner[goal as usize] as usize].name;
                    format!("{n} is at peace with you and won't let troops in")
                }
                _ if self.is_frozen(goal) => {
                    "The sea is frozen there. An icebreaker can open it".into()
                }
                _ => "Ships can't go there".into(),
            }),
        }
    }

    /// Water next to a coast where a ship can put troops ashore.
    fn beach(&self, u: &Unit, cell: u32) -> Result<u32, String> {
        if self.world.is_water(cell) || !self.world.is_coast(cell) {
            return Err("Troops land on a coast".into());
        }
        let o = self.owner[cell as usize];
        if o != NOBODY && !self.may_enter(u.owner, o) {
            let n = &self.nations[o as usize].name;
            return Err(format!("You are not at war with {n}"));
        }
        let near = self.world.grid.near(cell);
        let mut sea: Vec<u32> = near.filter(|&c| self.world.is_water(c)).collect();
        // The side that belongs to the biggest sea.
        sea.sort_by_key(|&c| {
            let r = self.world.region[c as usize] as usize;
            (std::cmp::Reverse(self.world.region_size[r]), c)
        });
        sea.first()
            .copied()
            .ok_or_else(|| "No way in from the sea".into())
    }

    /// Hours multiplier for entering a cell, or `None` if the unit can't.
    pub fn pace(&self, u: &Unit, c: u32) -> Option<f64> {
        let water = self.world.is_water(c);
        match self.kind_of(u).domain {
            Domain::Land => {
                let o = self.owner[c as usize];
                if water || (o != NOBODY && !self.may_enter(u.owner, o)) {
                    return None;
                }
                if let Some(r) = self.road_at(c) {
                    return Some(r.pace);
                }
                let t = &self.content.terrain[self.world.terrain[c as usize] as usize];
                Some(1.0 + (t.road - 1.0).max(0.0) * self.content.rules.war.march_off_road)
            }
            Domain::Sea | Domain::Sub => {
                let port = |city: &City| {
                    let friend = !self.at_war(city.owner, u.owner);
                    friend && city.docks(&self.content).any(|d| d.cell == c)
                };
                if water {
                    self.ice_pace(u, c)
                } else {
                    self.cities.iter().any(port).then_some(1.0)
                }
            }
            _ => Some(1.0),
        }
    }

    /// The best finished road on a cell.
    pub fn road_at(&self, c: u32) -> Option<&RoadLevel> {
        let n = *self.road_map.get(c as usize)?;
        self.content
            .rules
            .road
            .levels
            .get((n as usize).checked_sub(1)?)
    }

    /// Marks the cells that finished roads run through.
    pub(crate) fn refresh_roads(&mut self) {
        self.road_map = vec![0; self.owner.len()];
        let lanes = self.lanes.iter().filter(|l| l.mode == Mode::Road);
        let lanes = lanes.map(|l| (&l.path, l.built, l.level));
        let tracks = self.tracks.iter().map(|t| (&t.path, t.built, t.level));
        for (path, built, level) in lanes.chain(tracks) {
            if built >= 1.0 {
                for &c in path {
                    let r = &mut self.road_map[c as usize];
                    *r = (*r).max(level + 1);
                }
            }
        }
    }

    pub(crate) fn way(&self, u: &Unit, goal: u32) -> Result<Vec<u32>, String> {
        let grid = &self.world.grid;
        // Known enemies to go around.
        let mut danger = Vec::new();
        if u.plan.movement == Movement::Covered {
            let reach = (150.0 / self.world.cell_km).clamp(1.0, 6.0) as u32;
            for c in &self.contacts[u.owner as usize] {
                if self.at_war(c.owner, u.owner) {
                    danger.extend(grid.within(c.cell, reach));
                }
            }
            danger.sort_unstable();
            danger.dedup();
        }
        let cost = |c: u32| {
            let mut pace = self.pace(u, c)?;
            if danger.binary_search(&c).is_ok() {
                pace += 4.0;
            }
            Some((pace * 100.0) as u32)
        };
        // Regions rule out hopeless searches over the whole map.
        let apart = !self.world.is_water(u.cell)
            && !self.world.is_water(goal)
            && self.world.region[u.cell as usize] != self.world.region[goal as usize]
            && self.kind_of(u).domain == Domain::Land;
        let found = (!apart)
            .then(|| path::find(grid, u.cell, goal, cost))
            .flatten();
        found.ok_or_else(|| {
            if self.kind_of(u).domain == Domain::Land {
                "There is no way there by land. Board a transport ship".into()
            } else {
                let icy = |c: &u32| self.is_frozen(*c);
                match grid.within(goal, 6).iter().any(icy) {
                    true => "Sea ice closes the way there. An icebreaker can open it".into(),
                    false => "There is no way there by sea".into(),
                }
            }
        })
    }

    pub(crate) fn can_host(&self, nation: u8, k: &UnitKind, host: Host, guest: u32) -> Done {
        let count = |h: Host| {
            let mut n = 0;
            for u in &self.units {
                let bound = u.based == Some(h) || u.order == Order::Base(h);
                n += (u.id != guest && bound) as usize;
            }
            n
        };
        match host {
            Host::City(c) => {
                let c = self.cities.get(c as usize).filter(|c| c.owner == nation);
                let c = c.ok_or("That is not your city")?;
                let base = c.building(k.from).filter(|b| b.size > 0);
                let kind = &self.content.buildings[k.from].name;
                let base = base.ok_or_else(|| {
                    let what = crate::economy::a(&kind.to_lowercase());
                    format!("{} needs {what} in {}", k.name, c.name)
                })?;
                let room = base.size as usize * self.content.buildings[k.from].supports as usize;
                if count(host) >= room * 2 {
                    return Err(format!("{}'s {} is full", c.name, kind.to_lowercase()));
                }
            }
            Host::Site(id) => {
                let (c, slot) = self.find_building(id).ok_or("It is gone")?;
                let c = &self.cities[c as usize];
                let b = &c.buildings[slot];
                let kind = &self.content.buildings[b.kind];
                if c.owner != nation || b.size == 0 || !kind.serves.contains(&k.from) {
                    return Err(format!("{} can't land there", k.name));
                }
                if count(host) >= b.size as usize * kind.supports as usize * 2 {
                    return Err(format!("The {} is full", kind.name.to_lowercase()));
                }
            }
            Host::Unit(id) => {
                let s = &self.units[self.own_unit(nation, id)?];
                if !k.carrier_capable {
                    return Err(format!("{} can't use a carrier", k.name));
                }
                if self.kind_of(s).pad && k.class != Class::Helicopter {
                    return Err(format!("Only helicopters can land on {}", s.name));
                }
                if count(host) >= self.kind_of(s).hangar {
                    return Err(format!("{} has no room", s.name));
                }
            }
        }
        Ok(())
    }

    pub fn host_pos(&self, h: Host) -> Option<Vec3> {
        match h {
            Host::City(c) => {
                let c = &self.cities[c as usize];
                let field = |b: &&Building| {
                    let from = |k: &UnitKind| k.domain == Domain::Air && k.from == b.kind;
                    self.content.units.iter().any(from)
                };
                Some(c.buildings.iter().find(field).map_or(c.pos, |b| b.pos))
            }
            Host::Site(id) => self.building_by_id(id).map(|b| b.pos),
            Host::Unit(id) => self.unit(id).map(|u| u.pos),
        }
    }

    /// A base is gone or lost: its aircraft take off and look for another.
    pub(crate) fn leave_host(&mut self, h: Host) {
        for u in self.units.iter_mut().filter(|u| u.based == Some(h)) {
            u.based = None;
            u.order = Order::Return;
        }
    }

    /// The closest place an aircraft can land.
    pub(crate) fn nearest_host(&self, u: &Unit) -> Option<Host> {
        let k = self.kind_of(u);
        // Its own base, unless that is gone or too far.
        if let Some(b) = u.base
            && self.can_host(u.owner, k, b, u.id).is_ok()
            && let Some(p) = self.host_pos(b)
            && (self.km_between(p, u.pos) as f64) < u.fuel.max(1.0)
        {
            return Some(b);
        }
        let cities = (0..self.cities.len() as u32).map(Host::City);
        let ships = self.units.iter().filter(|s| self.kind_of(s).hangar > 0);
        let all = self.cities.iter().filter(|c| c.owner == u.owner);
        let sites = all.flat_map(|c| &c.buildings);
        let sites = sites.filter(|b| self.content.buildings[b.kind].serves.contains(&k.from));
        cities
            .chain(sites.map(|b| Host::Site(b.id)))
            .chain(ships.map(|s| Host::Unit(s.id)))
            .filter(|&h| self.can_host(u.owner, k, h, u.id).is_ok())
            .filter_map(|h| Some((h, self.km_between(self.host_pos(h)?, u.pos))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|h| h.0)
    }

    /// Everything moves for ten minutes.
    pub(crate) fn move_units(&mut self) {
        for i in 0..self.units.len() {
            self.units[i].was = self.units[i].pos;
            let domain = self.kind_of(&self.units[i]).domain;
            if self.units[i].aboard.is_some() {
                continue;
            }
            match domain {
                Domain::Orbit => self.orbit(i),
                Domain::Air => self.fly(i),
                _ => self.march(i),
            }
        }
        // Passengers and parked aircraft go where their host goes.
        for i in 0..self.units.len() {
            let u = &self.units[i];
            let host = u.aboard.map(Host::Unit).or(u.based);
            if let Some(h) = host {
                match self.host_pos(h) {
                    Some(p) => {
                        self.units[i].pos = p;
                        self.units[i].cell = self.world.grid.nearest(p, self.units[i].cell);
                    }
                    // It went down with its ship.
                    None => self.units[i].hp = 0.0,
                }
            }
        }
    }

    fn orbit(&mut self, i: usize) {
        let turn = self.step as f64 / (self.content.rules.war.orbit_hours * STEPS_PER_HOUR as f64);
        let id = self.units[i].id as f64;
        let angle = ((turn + id * 0.37).fract() * std::f64::consts::TAU) as f32;
        let pos = match self.world.grid.shape {
            crate::Shape::Globe { .. } => {
                // The world turns under a steep orbit, so it sees everywhere.
                let spin =
                    ((self.step as f64 / DAY + id * 0.21).fract() * std::f64::consts::TAU) as f32;
                let tilt = 1.36f32;
                let p = Vec3::new(
                    libm::cosf(angle),
                    libm::sinf(angle) * libm::sinf(tilt),
                    libm::sinf(angle) * libm::cosf(tilt),
                );
                let (s, c) = (libm::sinf(spin), libm::cosf(spin));
                Vec3::new(p.x * c + p.z * s, p.y, p.z * c - p.x * s).normalize()
            }
            crate::Shape::Flat { width, height } => {
                // Sweeps up and down while drifting across.
                let drift = ((turn / 7.3 + id * 0.21).fract() * width as f64) as f32;
                let up = (libm::sinf(angle) * 0.5 + 0.5) * height as f32 * 0.86;
                Vec3::new(drift, up, 0.0)
            }
        };
        let u = &mut self.units[i];
        u.pos = pos;
        u.cell = self.world.grid.nearest(pos, u.cell);
    }

    fn march(&mut self, i: usize) {
        if let Order::Attack(t) = self.units[i].order
            && self.step.is_multiple_of(3)
        {
            self.chase(i, t);
        }
        if let Order::Strike(cell) = self.units[i].order
            && self.step.is_multiple_of(6)
        {
            self.close_in(i, cell);
        }
        if let Order::Escort(t) = self.units[i].order {
            if self.go_along(i, t) {
                return;
            }
            if (self.step + i as u64).is_multiple_of(6) {
                self.keep_up(i, t);
            }
        }
        if let Order::Convoy(l) = self.units[i].order
            && (self.step + i as u64).is_multiple_of(STEPS_PER_HOUR)
        {
            self.guard_lane(i, l);
        }
        if self.units[i].path.is_empty() {
            self.settle(i);
            return;
        }
        self.units[i].dug = 0.0;
        let u = &self.units[i];
        let land = self.kind_of(u).domain == Domain::Land;
        let mode = match u.plan.movement {
            Movement::Direct => 1.0,
            Movement::Covered => 0.7,
            Movement::Evasive => 0.8,
        };
        let cell_km = self.world.cell_km;
        // Km it could go on easy ground in this step.
        // Submarines don't notice the weather.
        let slowed = match self.kind_of(u).domain {
            Domain::Land => self.sky_effect(u.pos, |k| k.march),
            Domain::Sea => self.sky_effect(u.pos, |k| k.sail),
            _ => 1.0,
        };
        let mut left = self.group_speed(u) * mode * slowed as f64 / STEPS_PER_HOUR as f64;
        while left > 0.0 {
            let u = &self.units[i];
            let Some(&next) = u.path.last() else { break };
            let aim = if u.path.len() == 1 {
                u.end
            } else {
                self.world.grid.pos[next as usize]
            };
            let front = self.toward(u.pos, aim, cell_km * 0.5);
            let ahead = self.world.grid.nearest(front, u.cell);
            // A line may clip a corner the unit can't enter. The next turn
            // decides whether the way is still open.
            let Some(pace) = self.pace(u, ahead).or_else(|| self.pace(u, next)) else {
                // The way closed, for example because of a peace.
                let u = &mut self.units[i];
                u.path.clear();
                u.order = Order::Hold;
                return;
            };
            // A visible enemy bars the way on land.
            let bars = |c: &Contact| {
                let gap = self.km_between(c.pos, front);
                c.seen == self.step.saturating_sub(1)
                    && c.domain == Domain::Land
                    && gap < cell_km * 0.6
                    && gap < self.km_between(c.pos, u.pos)
                    && self.at_war(c.owner, u.owner)
            };
            if land && self.contacts[u.owner as usize].iter().any(bars) {
                return;
            }
            let gap = self.km_between(u.pos, aim) as f64 * pace;
            let there = gap <= left;
            let pos = if there {
                aim
            } else {
                self.toward(u.pos, aim, (left / pace) as f32)
            };
            left -= gap.max(1e-3);
            let cell = self.world.grid.nearest(pos, u.cell);
            let fits = self.pace(u, cell).is_some();
            let u = &mut self.units[i];
            u.pos = pos;
            if fits {
                u.cell = cell;
            }
            if there {
                u.path.pop();
            }
        }
    }

    /// Groups keep together by moving at the pace of the slowest.
    fn group_speed(&self, u: &Unit) -> f64 {
        let speed = |x: &Unit| self.models[x.model].stats.speed_kmh * self.trim(x).speed;
        let mut own = speed(u);
        if u.on_own {
            return own;
        }
        // Nobody leaves an escort behind.
        for x in self.units.iter().filter(|x| self.goes_along(x, u)) {
            own = own.min(speed(x));
        }
        let Some(g) = u.group else { return own };
        self.units
            .iter()
            .filter(|x| x.group == Some(g) && x.order == u.order && !x.path.is_empty())
            .map(speed)
            .filter(|&s| s > 0.0)
            .fold(own, f64::min)
    }

    /// Reached the end of its way.
    fn settle(&mut self, i: usize) {
        let u = &self.units[i];
        let (id, order, cell) = (u.id, u.order, u.cell);
        match order {
            Order::Move(_) | Order::Return => self.units[i].order = Order::Hold,
            Order::Patrol(goal) => {
                // Back and forth between the post and the goal.
                let u = &self.units[i];
                let there = self.km_between(u.pos, u.spot) < 1.0;
                let (back, at) = if there {
                    (u.post, u.post_at)
                } else {
                    (self.world.grid.nearest(u.spot, goal), u.spot)
                };
                match self.way(u, back) {
                    Ok(p) if self.km_between(u.pos, at) > 1.0 => self.follow(i, p, at),
                    _ => self.units[i].order = Order::Hold,
                }
            }
            Order::Board(ship) => {
                let near = self.unit(ship).map(|s| self.world.grid.dist(s.cell, cell));
                match near {
                    Some(d) if d < 1.6 => {
                        let u = &mut self.units[i];
                        u.aboard = Some(ship);
                        u.order = Order::Hold;
                    }
                    Some(_) => {} // The ship is still coming.
                    None => self.units[i].order = Order::Hold,
                }
            }
            Order::Land(shore) => {
                let owner = self.units[i].owner;
                let spot = self.units[i].spot;
                let mut n = 0;
                for t in 0..self.units.len() {
                    if self.units[t].aboard != Some(id) {
                        continue;
                    }
                    let mut pos = self.formation(spot, n);
                    let mut to = self.world.grid.nearest(pos, shore);
                    if self.pace(&self.units[t], to).is_none() {
                        (to, pos) = (shore, spot);
                    }
                    n += 1;
                    let u = &mut self.units[t];
                    u.aboard = None;
                    (u.cell, u.post) = (to, to);
                    (u.pos, u.was, u.post_at, u.spot) = (pos, pos, pos, pos);
                    // Ordinary troops need a day to get organised.
                    let ready = self.models[u.model].stats.amphibious;
                    u.shaken = if ready { 0 } else { DAY as u32 };
                }
                self.units[i].order = Order::Hold;
                self.units[i].post = cell;
                self.units[i].post_at = self.units[i].pos;
                let what = if n == 1 { "unit is" } else { "units are" };
                self.tell(owner, Tone::Good, shore, format!("{n} {what} ashore"));
            }
            _ => {}
        }
        let land = self.kind_of(&self.units[i]).domain == Domain::Land;
        let u = &mut self.units[i];
        if land && u.order == Order::Hold {
            u.dug = (u.dug + 1.0 / DAY).min(1.0);
        }
    }

    /// Follows a contact until it is in range.
    fn chase(&mut self, i: usize, target: u32) {
        let u = &self.units[i];
        let owner = u.owner;
        let seen = self.contacts[owner as usize]
            .iter()
            .find(|c| c.unit == target && self.at_war(owner, c.owner));
        let Some((cell, pos, domain)) = seen.map(|c| (c.cell, c.pos, c.domain)) else {
            self.stand_down(i);
            return;
        };
        let reach = self.reach(u, domain);
        if reach <= 0.0 {
            self.stand_down(i);
        } else if self.km_between(u.pos, pos) < reach * 0.9 {
            self.units[i].path.clear();
        } else if self.units[i]
            .path
            .first()
            .is_none_or(|&c| self.world.grid.dist(c, cell) > 1.6)
        {
            // Aim next to it if it stands where this unit can't go.
            let spots = self.world.grid.within(cell, 2);
            let spot = spots
                .into_iter()
                .find(|&c| c != cell && self.pace(&self.units[i], c).is_some());
            match spot.map(|s| self.way(&self.units[i], s)) {
                Some(Ok(p)) => self.follow_to(i, p),
                _ => self.stand_down(i),
            }
        }
    }

    /// Takes a way to the middle of its last cell.
    fn follow_to(&mut self, i: usize, way: Vec<u32>) {
        let end = way.last().map_or(self.units[i].pos, |&c| self.place_at(c));
        self.follow(i, way, end);
    }

    /// Takes a way that ends at an exact point. Cells only guide it: over open
    /// ground the unit goes in straight lines.
    pub(crate) fn follow(&mut self, i: usize, way: Vec<u32>, end: Vec3) {
        let u = &self.units[i];
        let grid = &self.world.grid;
        let last = way.len() - 1;
        let at = |k: usize| {
            if k == last {
                end
            } else {
                grid.pos[way[k] as usize]
            }
        };
        let mut path = Vec::new();
        let (mut from, mut from_cell) = (u.pos, u.cell);
        let mut worst = 0.0f64;
        for k in 1..last {
            let pace = |c: u32| self.pace(u, c).unwrap_or(f64::MAX);
            worst = worst.max(pace(way[k]));
            let most = worst.max(pace(way[k + 1]));
            let clear = u.plan.movement != Movement::Covered && {
                let (a, b) = (from, at(k + 1));
                let steps = (a.distance(b) / grid.spacing * 2.5) as usize + 1;
                let mut c = from_cell;
                steps < 60
                    && (1..steps).all(|s| {
                        let p = a.lerp(b, s as f32 / steps as f32);
                        c = grid.nearest(if grid.is_globe() { p.normalize() } else { p }, c);
                        pace(c) <= most
                    })
            };
            if !clear {
                path.push(way[k]);
                (from, from_cell, worst) = (at(k), way[k], 0.0);
            }
        }
        path.push(way[last]);
        path.reverse();
        let u = &mut self.units[i];
        u.path = path;
        u.end = end;
    }

    /// Gets near enough to fire at a place.
    fn close_in(&mut self, i: usize, cell: u32) {
        let u = &self.units[i];
        let k = &self.models[u.model].stats;
        let reach = k
            .weapons
            .iter()
            .zip(&u.ammo)
            .map(|(&w, &a)| (&self.arms[w], a))
            .filter(|(w, a)| w.targets.contains(&Domain::Land) && (w.magazine == 0 || *a >= 1.0))
            .map(|(w, _)| self.weapon_reach(w))
            .fold(0.0, f32::max);
        if reach == 0.0 {
            self.units[i].order = Order::Hold;
        } else if self.km_between(u.pos, u.spot) < reach * 0.95 {
            self.units[i].path.clear();
        } else if u.path.is_empty() && k.speed_kmh > 0.0 {
            let spots = self.world.grid.within(cell, 2);
            let spot = spots.into_iter().find(|&c| self.pace(u, c).is_some());
            match spot.map(|s| self.way(u, s)) {
                Some(Ok(p)) if p.len() > 1 => self.follow_to(i, p),
                _ => self.units[i].order = Order::Hold,
            }
        }
    }

    /// Ends a chase: back to the post if it left on its own.
    pub(crate) fn stand_down(&mut self, i: usize) {
        let (post, at) = (self.units[i].post, self.units[i].post_at);
        let own = std::mem::take(&mut self.units[i].on_own);
        self.units[i].order = Order::Hold;
        self.units[i].path.clear();
        if self.back_to_duty(i) {
            return;
        }
        if self.kind_of(&self.units[i]).domain == Domain::Air {
            self.units[i].order = Order::Return;
        } else if own
            && post != self.units[i].cell
            && let Ok(p) = self.way(&self.units[i], post)
        {
            self.units[i].order = Order::Move(post);
            self.units[i].spot = at;
            self.follow(i, p, at);
        }
    }

    /// Refills fuel and magazines at a base. Runs every hour.
    pub(crate) fn resupply(&mut self) {
        for i in 0..self.units.len() {
            let u = &self.units[i];
            if u.ammo.is_empty() && u.based.is_none() {
                continue;
            }
            let k = &self.models[u.model].stats;
            let dry = |(&w, &a): (&usize, &f32)| a < self.arms[w].magazine as f32;
            let low = u.fuel < k.range_km && u.based.is_some();
            if !low && !k.weapons.iter().zip(&u.ammo).any(dry) {
                continue;
            }
            let (skill, _) = self.at_base(u);
            if skill <= 0.0 {
                continue;
            }
            // Aircraft turn around in hours, ships and batteries in days.
            let flies = k.domain == Domain::Air;
            let days = self.content.rules.war.resupply_days;
            let share = skill / (24.0 * if flies { days * 0.1 } else { days });
            let (model, full) = (u.model, k.range_km);
            let u = &mut self.units[i];
            for (a, &w) in u.ammo.iter_mut().zip(&self.models[model].stats.weapons) {
                let most = self.arms[w].magazine as f32;
                *a = (*a + (most as f64 * share).max(0.02) as f32).min(most);
            }
            if u.based.is_some() {
                u.fuel = (u.fuel + full * share).min(full);
            }
        }
    }

    /// Units decide what to do by themselves. Runs every half hour.
    pub(crate) fn use_judgement(&mut self) {
        self.plan_refuelling();
        for i in 0..self.units.len() {
            let u = &self.units[i];
            let k = &self.models[u.model].stats;
            if u.aboard.is_some() || k.domain == Domain::Orbit || k.speed_kmh == 0.0 {
                continue;
            }
            let in_war = self.wars.iter().any(|w| w.a == u.owner || w.b == u.owner);
            if u.hp <= k.hp * u.plan.low && k.domain != Domain::Air {
                match u.plan.when_low {
                    WhenLow::FightOn => {}
                    WhenLow::DigIn if k.domain == Domain::Land => {
                        if !matches!(u.order, Order::Hold | Order::Move(_)) {
                            self.units[i].order = Order::Hold;
                            self.units[i].path.clear();
                        }
                        continue;
                    }
                    _ => {
                        if !matches!(u.order, Order::Return | Order::Move(_)) {
                            self.fall_back(i);
                        }
                        continue;
                    }
                }
            }
            let free = matches!(
                u.order,
                Order::Hold | Order::Patrol(_) | Order::Escort(_) | Order::Convoy(_)
            ) && !u.on_own;
            if !in_war || !free || !u.plan.initiative || u.plan.fire != Fire::Free {
                continue;
            }
            // Someone has to stay with the launchers and transports.
            if matches!(
                k.class,
                Class::Transport | Class::Carrier | Class::MissileSite
            ) {
                continue;
            }
            let crew = self.crew(u);
            let mut reach = crew.initiative_km.max(self.world.cell_km * 1.6);
            if k.domain == Domain::Air {
                reach = (reach * 3.0).min(k.range_km as f32 * 0.4);
            }
            if u.plan.mission == Mission::Hunt {
                let far = k.range_km as f32 * 0.45;
                reach = if far > 0.0 { far } else { reach * 6.0 };
            }
            // On duty in the air it looks after its zone, and nothing else.
            let duty = match u.order {
                Order::Patrol(_) if k.domain == Domain::Air => Some(u.spot),
                Order::Escort(_) | Order::Convoy(_) => self.goal_of(u),
                _ => None,
            };
            if let (Order::Escort(_), None) = (u.order, duty) {
                continue;
            }
            if duty.is_some() && (u.based.is_some() || u.thirsty) {
                continue;
            }
            let zone = self.zone_km(u) * 1.2;
            if duty.is_some() {
                reach = zone * 2.0;
            }
            let mut best: Option<(f32, u32)> = None;
            for c in &self.contacts[u.owner as usize] {
                if duty.is_some_and(|d| self.km_between(d, c.pos) > zone) {
                    continue;
                }
                if !self.at_war(u.owner, c.owner)
                    || self.step - c.seen > 12
                    || self.reach(u, c.domain) <= 0.0
                {
                    continue;
                }
                // Nothing on the ground or at sea can run down an aircraft.
                if c.domain == Domain::Air && k.domain != Domain::Air {
                    continue;
                }
                // Recruits fly into air defences that better crews stay out of.
                if k.domain == Domain::Air && u.tier > 0 && self.is_guarded(u.owner, c.pos) {
                    continue;
                }
                let mut far = self.km_between(u.pos, c.pos);
                // Troops go much further to throw an enemy off their own land.
                if k.domain == Domain::Land && self.owner[c.cell as usize] == u.owner {
                    far *= 0.35;
                }
                if u.plan.mission == Mission::Defend {
                    if !self.is_home(u.owner, c.cell) {
                        continue;
                    }
                    far *= 0.5;
                }
                if far > reach {
                    continue;
                }
                let class = c.kind.map(|k| self.content.units[k].class);
                let wanted = u.plan.priority.is_some() && class == u.plan.priority;
                // One hunter per target is enough for aircraft, three on land.
                let enough = if k.domain == Domain::Air { 1 } else { 3 };
                let hunts = |x: &&Unit| x.owner == u.owner && x.order == Order::Attack(c.unit);
                let mut chased = self.units.iter().filter(hunts).take(enough).count() == enough;
                // A group goes for one target together.
                let mate = |x: &Unit| u.group.is_some() && x.group == u.group;
                let joint = self.units.iter().filter(hunts).any(mate);
                chased &= !joint;
                let mut score = far;
                for (yes, by) in [
                    (wanted, 0.3),
                    (u.plan.against == Some(c.owner), 0.3),
                    (joint, 0.3),
                    (chased, 3.0),
                ] {
                    score *= if yes { by } else { 1.0 };
                }
                if best.is_none_or(|b| score < b.0) {
                    best = Some((score, c.unit));
                }
            }
            if let Some((_, target)) = best {
                let u = &mut self.units[i];
                u.duty = duty.map(|_| (u.order, u.spot));
                u.order = Order::Attack(target);
                u.on_own = true;
            }
        }
    }

    /// On a nation's own land, or within two cells of it.
    fn is_home(&self, nation: u8, cell: u32) -> bool {
        let near = self.world.grid.within(cell, 2);
        near.iter().any(|&c| self.owner[c as usize] == nation)
    }

    /// Whether enemies that shoot down aircraft are known to be near a place.
    fn is_guarded(&self, nation: u8, pos: Vec3) -> bool {
        self.contacts[nation as usize].iter().any(|c| {
            let guns = match c.kind {
                // Something with its radar on is best left alone.
                None => c.domain != Domain::Air,
                Some(k) => matches!(
                    self.content.units[k].class,
                    Class::AirDefence | Class::Warship | Class::Carrier
                ),
            };
            guns && self.at_war(nation, c.owner) && self.km_between(c.pos, pos) < 200.0
        })
    }

    pub(crate) fn fall_back(&mut self, i: usize) {
        let u = &self.units[i];
        let land = self.kind_of(u).domain == Domain::Land;
        let goal = self
            .cities
            .iter()
            .filter(|c| c.owner == u.owner)
            .filter_map(|c| {
                if land {
                    Some(c.cell)
                } else {
                    c.docks(&self.content).next().map(|b| b.cell)
                }
            })
            .min_by(|&a, &b| {
                let grid = &self.world.grid;
                grid.dist(a, u.cell).total_cmp(&grid.dist(b, u.cell))
            });
        let way = goal.and_then(|g| self.way(u, g).ok());
        match way {
            Some(p) if p.len() > 1 => {
                self.follow_to(i, p);
                self.units[i].order = Order::Return;
            }
            _ => {
                self.units[i].order = Order::Hold;
                self.units[i].path.clear();
            }
        }
        let at = goal.map(|g| self.place_at(g));
        let u = &mut self.units[i];
        u.on_own = false;
        u.post = goal.unwrap_or(u.cell);
        u.post_at = at.unwrap_or(u.pos);
    }

    /// Removes destroyed units.
    pub(crate) fn bury(&mut self) {
        if self.units.iter().all(|u| u.hp > 0.0) {
            return;
        }
        let gone: Vec<u32> = self
            .units
            .iter()
            .filter(|u| u.hp <= 0.0)
            .map(|u| u.id)
            .collect();
        self.units
            .retain(|u| u.hp > 0.0 && u.aboard.is_none_or(|a| !gone.contains(&a)));
        for list in &mut self.contacts {
            list.retain(|c| !gone.contains(&c.unit));
        }
        let lost: Vec<usize> = (0..self.units.len())
            .filter(|&i| matches!(self.units[i].based, Some(Host::Unit(s)) if gone.contains(&s)))
            .collect();
        for i in lost {
            // Half the aircraft were in the air when their carrier went down.
            self.units[i].based = None;
            self.units[i].order = Order::Return;
            self.units[i].hp *= 0.5;
        }
    }

    /// The turning points of the route a unit has left, from where it is.
    pub fn route_of(&self, u: &Unit) -> Vec<Vec3> {
        let mut p = vec![u.pos];
        let turns = u.path.iter().skip(1).rev();
        p.extend(turns.map(|&c| self.world.grid.pos[c as usize]));
        if !u.path.is_empty() {
            p.push(u.end);
        }
        p
    }

    /// A city's port cell counts as its base for ships.
    pub fn military_bases(&self, nation: u8) -> Vec<(u32, usize)> {
        let mut all = Vec::new();
        for (i, c) in self.cities.iter().enumerate() {
            for b in &c.buildings {
                let k = &self.content.buildings[b.kind];
                if c.owner == nation && b.size > 0 && k.role == Role::Military {
                    all.push((i as u32, b.kind));
                }
            }
        }
        let port = self.content.building(Role::Port);
        all.sort_by_key(|b| (b.0, b.1 == port, b.1));
        all
    }
}
