//! The government that runs a nation by its priorities, and what provinces do
//! to defend themselves.

use crate::autopilot::{JOBS, Note};
use crate::content::{Domain, Role};
use crate::game::*;
use crate::plans::{By, Planned};
use crate::province::{Growth, Plan, Step};
use crate::sense::Contact;
use crate::units::{Fire, Mission, Order, STEPS_PER_HOUR};
use serde::{Deserialize, Serialize};

/// What a government divides its money between.
pub const AREAS: usize = 4;
pub const ECONOMY: usize = 0;
pub const INDUSTRY: usize = 1;
pub const LAND: usize = 2;
pub const SAFETY: usize = 3;

/// See `[policy]` in `data/rules.toml`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyRules {
    pub fade: f64,
    pub patience: f64,
    pub pace: f64,
    pub quick: f64,
    pub rounds: usize,
    pub settle_days: u64,
    pub enough: f64,
    pub core: usize,
    pub cells: f64,
    pub claim: f64,
    pub army: f64,
    pub deposit: f64,
    pub border: f64,
    pub guards_km: f32,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Policy {
    pub on: bool,
    /// How much each area matters, 0 to 1, in the order above.
    pub weights: [f64; AREAS],
    /// Money it leaves alone.
    pub reserve: f64,
    /// Whether it founds cities.
    pub cities: bool,
    /// What provinces do for their defence, unless they have their own rules.
    pub defence: Defence,
    /// The high command leads units that have no orders from the player.
    pub staff: bool,
    /// What else runs by itself, see `autopilot.rs`.
    pub runs: [bool; JOBS],
    /// What it is all for, by its place in `[[aim]]`.
    pub aim: usize,
}

impl Default for Policy {
    fn default() -> Policy {
        Policy {
            on: false,
            weights: [0.5; AREAS],
            reserve: 1000.0,
            cities: true,
            defence: Defence::default(),
            staff: false,
            runs: [false; JOBS],
            aim: 0,
        }
    }
}

impl Policy {
    /// The share of its money that an area should get.
    pub fn share(&self, area: usize) -> f64 {
        self.weights[area] / self.weights.iter().sum::<f64>().max(1e-9)
    }
}

/// What a government has been doing.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Agenda {
    /// Money spent on each area lately. Older money counts less each month.
    pub spent: [f64; AREAS],
    /// Money it may use by now. Grows every day.
    pub purse: f64,
    /// What comes next in each area, and its price.
    pub next: [Option<(String, f64)>; AREAS],
    /// What it did or waits for, in words.
    pub doing: String,
    /// What was decided without the player lately, the newest last.
    pub log: Vec<Note>,
}

/// Places in a province that are worth guarding.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Post {
    Cities,
    Bases,
    Mines,
    Borders,
}

impl Post {
    pub const ALL: [Post; 4] = [Post::Cities, Post::Bases, Post::Mines, Post::Borders];
}

/// Standing orders for the units based in a province.
#[derive(Clone, Copy, PartialEq, Default, Debug, Serialize, Deserialize)]
pub struct Defence {
    /// Which places its guards stand at, in the order of [`Post::ALL`].
    pub posts: [bool; 4],
    /// What sets off when an enemy comes near.
    pub air: bool,
    pub ships: bool,
    pub troops: bool,
    /// How near: km from its land, or 0 for only on it.
    pub reach_km: f32,
    /// Bases in other provinces send help too.
    pub help: bool,
}

impl Defence {
    /// Guards at cities and bases, and everyone answers an attack.
    pub fn usual() -> Defence {
        Defence {
            posts: [true, true, false, false],
            air: true,
            ships: true,
            troops: true,
            reach_km: 150.0,
            help: true,
        }
    }

    pub fn reacts(&self) -> bool {
        self.air || self.ships || self.troops
    }
}

impl Game {
    pub(crate) fn set_policy(&mut self, nation: u8, policy: Policy) -> Done {
        if !policy.reserve.is_finite() || policy.weights.iter().any(|w| !w.is_finite()) {
            return Err("That is not a number".into());
        }
        let n = &mut self.nations[nation as usize];
        // Plans that no longer fit give their money back.
        let fits = |p: &Planned| match p.by {
            By::Government(area) => policy.on && policy.weights[area] > 0.0,
            _ => true,
        };
        let gone: f64 = n.queue.iter().filter(|p| !fits(p)).map(|p| p.saved).sum();
        n.money += gone;
        n.queue.retain(fits);
        if !policy.on {
            n.agenda.next = Default::default();
            n.agenda.doing.clear();
        }
        let old = n.policy;
        n.policy = Policy {
            weights: policy.weights.map(|w| w.clamp(0.0, 1.0)),
            reserve: policy.reserve.max(0.0),
            ..policy
        };
        self.take_over(nation, old);
        Ok(())
    }

    /// Runs once a day.
    pub(crate) fn run_governments(&mut self) {
        let month = self.day().is_multiple_of(30);
        for i in 0..self.nations.len() {
            let fade = self.content.rules.policy.fade;
            let n = &mut self.nations[i];
            if month {
                n.agenda.spent = n.agenda.spent.map(|s| s * fade);
            }
            if n.policy.on && n.started && !n.fallen {
                // A nation that is left alone has to keep up with the others.
                let rounds = if n.policy.autopilot() {
                    self.content.rules.policy.rounds
                } else {
                    1
                };
                for _ in 0..rounds {
                    self.govern(i as u8);
                }
            }
        }
        if month {
            let fade = self.content.rules.policy.fade;
            for c in &mut self.cities {
                c.given *= fade;
            }
        }
    }

    /// Provinces a government looks after, those that got least first.
    fn governed(&self, nation: u8, area: usize) -> Vec<u32> {
        let mut all: Vec<u32> = (0..self.cities.len() as u32)
            .filter(|&s| {
                let c = &self.cities[s as usize];
                c.owner == nation && c.seat == s && !c.plan.active() && !c.plan.by_hand
            })
            .collect();
        let due = |s: u32| {
            let c = &self.cities[s as usize];
            c.given / (c.plan.push().max(0.01) * self.focus_push(s, area))
        };
        all.sort_by(|&a, &b| due(a).total_cmp(&due(b)));
        all
    }

    /// Puts the government's purse into its plans, the one that waits longest
    /// first.
    fn fill_plans(&mut self, me: u8) {
        let n = &mut self.nations[me as usize];
        for p in &mut n.queue {
            let By::Government(area) = p.by else { continue };
            let some = (p.cost - p.saved).min(n.agenda.purse).min(n.money).max(0.0);
            if some <= 0.0 || p.paused {
                continue;
            }
            p.saved += some;
            n.money -= some;
            n.agenda.purse -= some;
            n.agenda.spent[area] += some;
            if let Some(s) = p.seat {
                self.cities[s as usize].given += some;
            }
        }
    }

    /// Spends on the area that is furthest behind its share.
    fn govern(&mut self, me: u8) {
        let n = &self.nations[me as usize];
        let mut policy = n.policy;
        // Under a high command, a war moves money to the forces.
        let war = policy.staff && !self.enemies(me).is_empty() || self.is_weak(me);
        if war {
            policy.weights[SAFETY] = 4.0 * policy.weights[SAFETY].max(0.8);
        }
        // Whoever starts with an army falls behind for good.
        if !war && policy.autopilot() && self.day() < self.content.rules.policy.settle_days {
            policy.weights[SAFETY] *= 0.1;
            policy.weights[LAND] = policy.weights[LAND].max(0.5) * 2.0;
        }
        // A young nation saves for its next city, which `think` founds.
        let r = &self.content.rules.policy;
        let cities = self.cities.iter().filter(|c| c.owner == me).count();
        if !war && policy.autopilot() && cities < r.core && self.day() < r.settle_days {
            return;
        }
        let n = &self.nations[me as usize];
        let free = n.money - policy.reserve + n.last_month.running().min(0.0);
        // A full treasury lasts a while instead of a few days.
        let quick = policy.autopilot();
        let r = &self.content.rules.policy;
        let pace = if quick { r.quick } else { r.pace } / 30.0;
        let spare = (n.agenda.purse + free.max(0.0) * pace).min(free.max(0.0));
        self.nations[me as usize].agenda.purse = spare;
        let n = &self.nations[me as usize];
        let income = n.last_month.taxes + n.last_month.trade + n.last_month.firms;
        self.fill_plans(me);
        let spare = self.nations[me as usize].agenda.purse;
        let agenda = &self.nations[me as usize].agenda;
        let due = |a: usize| agenda.spent[a] / policy.weights[a];
        let mut order: Vec<usize> = (0..AREAS).filter(|&a| policy.weights[a] > 0.0).collect();
        order.sort_by(|&a, &b| due(a).total_cmp(&due(b)));
        let ahead = self.content.rules.plans.ahead * if quick { 2 } else { 1 };
        // What it could have saved soon.
        let reach = spare.max(income * 0.5);
        for &area in &order {
            let queue = &self.nations[me as usize].queue;
            let own = |p: &&Planned| matches!(p.by, By::Government(_));
            let same = |p: &&Planned| p.by == By::Government(area);
            let most = (policy.share(area) * ahead as f64).ceil() as usize;
            if queue.iter().filter(own).count() >= ahead
                || queue.iter().filter(same).count() >= most
            {
                continue;
            }
            let free = |s: &Step| !self.has_plan(me, &s.0);
            let seats = self.governed(me, area);
            let step = match area {
                SAFETY => self.arm_step(me, reach, 1.0),
                LAND => self.land_step(me, &seats, reach).map(|s| s.0),
                _ => seats.iter().find_map(|&s| {
                    let step = match area {
                        ECONOMY => self.economy_step(s),
                        _ => self.industry_step(me, s),
                    };
                    step.filter(free)
                }),
            };
            let Some((command, cost, _)) = step else {
                continue;
            };
            // It saves for what is due, but not for years.
            let patience = self.content.rules.policy.patience;
            if cost < spare.max(0.0) + patience * income.max(500.0) {
                self.intend(me, command, By::Government(area), 0.0);
            }
        }
        self.fill_plans(me);
        let queue = &self.nations[me as usize].queue;
        let first = |area: usize| {
            let mut all = queue.iter().filter(|p| p.by == By::Government(area));
            all.next().map(|p| (p.text.clone(), p.cost))
        };
        let next = std::array::from_fn(first);
        let own = |p: &&Planned| matches!(p.by, By::Government(_));
        let doing = queue.iter().find(own).map(|p| match p.saved < p.cost {
            true => format!("Saving ${:.0} of ${:.0}: {}", p.saved, p.cost, p.text),
            false => format!("Starts soon: {}", p.text),
        });
        let agenda = &mut self.nations[me as usize].agenda;
        agenda.next = next;
        agenda.doing = doing.unwrap_or_else(|| "Nothing to do right now".into());
    }

    fn economy_step(&self, seat: u32) -> Option<Step> {
        let cities = self.province_cities(seat);
        let port = cities.iter().find_map(|&c| self.wants_port(c));
        let grow = [Role::Center, Role::Port, Role::Airport, Role::Government];
        port.or_else(|| self.wants_office(seat))
            .or_else(|| self.grow_step(seat, &grow))
            .or_else(|| cities.iter().find_map(|&c| self.wants_airport(c)))
            .or_else(|| self.next_road(seat))
    }

    fn industry_step(&self, me: u8, seat: u32) -> Option<Step> {
        let cities = self.province_cities(seat);
        self.next_harvest(me, seat)
            .or_else(|| cities.iter().find_map(|&c| self.wants_industry(c)))
            .or_else(|| self.grow_step(seat, &[Role::Industry, Role::Outpost, Role::Research]))
            .or_else(|| cities.iter().find_map(|&c| self.wants_lab(c)))
    }

    /// The cheapest upgrade that is needed among buildings of these roles.
    fn grow_step(&self, seat: u32, roles: &[Role]) -> Option<Step> {
        let plan = Plan {
            upgrade: Growth::Need,
            ..Plan::default()
        };
        self.best_upgrade(seat, plan, |k| roles.contains(&k.role))
            .map(|b| b.1)
    }

    /// A new city, or more land for the provinces it has.
    fn land_step(&self, me: u8, seats: &[u32], spare: f64) -> Option<(Step, Option<u32>)> {
        if self.nations[me as usize].policy.cities
            && let Some(cell) = self.best_site(me)
        {
            let on_way = |v: &Vehicle| v.owner == me && v.settlers.is_some();
            if !self.vehicles.iter().any(on_way) {
                let found = Command::FoundCity { cell, at: None };
                let step = (found, self.city_cost(me), "A new village".to_owned());
                return Some((step, None));
            }
        }
        seats.iter().find_map(|&seat| {
            let c = &self.cities[seat as usize];
            let r = &self.content.rules.policy;
            let want = r.cells * c.plan.push();
            let plan = Plan {
                cells: (want * self.province_cities(seat).len() as f64) as u32,
                ..Plan::default()
            };
            let step = self.next_claim(me, seat, plan, spare.max(r.claim))?;
            let text = format!("{} for {}", step.2, c.name);
            Some(((step.0, step.1, text), Some(seat)))
        })
    }

    /// How much a government wants a bit of land, beyond what grows on it.
    pub(crate) fn land_lean(&self, me: u8, cell: u32) -> f64 {
        let p = &self.nations[me as usize].policy;
        if !p.on {
            return 0.0;
        }
        let r = &self.content.rules.policy;
        let near = self.world.grid.within(cell, 2);
        let digs = near
            .iter()
            .filter(|&&c| self.world.deposit[c as usize] != 255);
        let foreign = |&&c: &&u32| {
            let o = self.owner[c as usize];
            o != NOBODY && o != me
        };
        let edge = near.iter().any(|c| foreign(&c));
        r.deposit * p.share(INDUSTRY) * digs.count() as f64
            + if edge {
                r.border * p.share(SAFETY)
            } else {
                0.0
            }
    }

    // Defence.

    /// The rules a province follows: its own, or its nation's.
    pub fn defence_of(&self, seat: u32) -> Defence {
        let c = &self.cities[seat as usize];
        let nation = &self.nations[c.owner as usize];
        c.plan.defence.unwrap_or(nation.policy.defence)
    }

    /// The places its guards look after, the most important first.
    pub fn posts(&self, seat: u32, d: &Defence) -> Vec<u32> {
        let cities = self.province_cities(seat);
        let mut all = Vec::new();
        let kinds = &self.content.buildings;
        for (post, _) in Post::ALL.iter().zip(d.posts).filter(|p| p.1) {
            for c in cities.iter().map(|&c| &self.cities[c as usize]) {
                let at = |yes: &dyn Fn(&crate::content::BuildingKind) -> bool| {
                    let some = c.buildings.iter().filter(|b| b.size > 0);
                    let some = some.filter(|b| yes(&kinds[b.kind])).map(|b| b.cell);
                    some.collect::<Vec<u32>>()
                };
                match post {
                    Post::Cities => all.push(c.cell),
                    Post::Bases => all.extend(at(&|k| {
                        matches!(k.role, Role::Port | Role::Airport | Role::Military)
                            || (k.role == Role::Outpost && k.harvest <= 0.0)
                    })),
                    Post::Mines => all.extend(at(&|k| k.harvest > 0.0)),
                    Post::Borders => {}
                }
            }
            if *post == Post::Borders {
                all.extend(self.border_posts(seat));
            }
        }
        let mut seen = Vec::new();
        all.retain(|&c| {
            let new = !seen.contains(&c) && !self.world.is_water(c);
            seen.push(c);
            new
        });
        all
    }

    /// Up to four places along the border with other nations, enemies first.
    fn border_posts(&self, seat: u32) -> Vec<u32> {
        let me = self.cities[seat as usize].owner;
        let mut edge: Vec<(bool, u32)> = Vec::new();
        for c in 0..self.owner.len() as u32 {
            if self.owner[c as usize] != me || self.seat_of(c) != Some(seat) {
                continue;
            }
            let mut foe = None;
            for n in self.world.grid.near(c).filter(|&n| n != crate::grid::NONE) {
                let o = self.owner[n as usize];
                if o != NOBODY && o != me {
                    foe = Some(foe.unwrap_or(false) || self.at_war(me, o));
                }
            }
            if let Some(war) = foe {
                edge.push((!war, c));
            }
        }
        edge.sort();
        let mut posts: Vec<u32> = Vec::new();
        for (_, c) in edge {
            let far = posts.iter().all(|&p| self.world.grid.dist(p, c) >= 4.0);
            if far && posts.len() < 4 {
                posts.push(c);
            }
        }
        posts
    }

    /// Units of a province that wait for something to do.
    fn is_free(&self, i: usize) -> bool {
        let u = &self.units[i];
        let k = self.kind_of(u);
        u.order == Order::Hold
            && !u.on_own
            && u.aboard.is_none()
            && u.training <= 0.0
            && k.speed_kmh > 0.0
            && u.hp > k.hp * u.plan.low.max(0.4)
    }

    /// Runs every hour.
    pub(crate) fn run_defences(&mut self) {
        let hour = self.step / STEPS_PER_HOUR;
        for seat in 0..self.cities.len() as u32 {
            let c = &self.cities[seat as usize];
            if c.seat != seat {
                continue;
            }
            let d = self.defence_of(seat);
            if d.reacts() && !self.contacts[c.owner as usize].is_empty() {
                self.react(seat, &d);
            }
            if d.posts.contains(&true) && (hour + seat as u64).is_multiple_of(6) {
                self.send_guards(seat, &d);
            }
        }
    }

    /// Spreads the guards of a province over its posts. Those that stand well
    /// stay where they are.
    fn send_guards(&mut self, seat: u32, d: &Defence) {
        let guards: Vec<usize> = (0..self.units.len())
            .filter(|&i| {
                let u = &self.units[i];
                let home = self.cities.get(u.home as usize);
                u.plan.mission == Mission::Guard
                    && home.is_some_and(|c| c.seat == seat && c.owner == u.owner)
            })
            .collect();
        if guards.is_empty() {
            return;
        }
        let posts = self.posts(seat, d);
        let land = |i: &usize| self.kind_of(&self.units[*i]).domain == Domain::Land;
        let (troops, rest): (Vec<usize>, Vec<usize>) = guards.into_iter().partition(land);
        let ships: Vec<usize> = rest
            .into_iter()
            .filter(|&i| {
                matches!(
                    self.kind_of(&self.units[i]).domain,
                    Domain::Sea | Domain::Sub
                )
            })
            .collect();
        let sea = self.sea_posts(&posts);
        self.spread(&troops, &posts, false);
        self.spread(&ships, &sea, true);
    }

    /// Water beside these places, for those that have some.
    pub(crate) fn sea_posts(&self, posts: &[u32]) -> Vec<u32> {
        let w = &self.world;
        let beside = |&p: &u32| {
            let near = w.grid.within(p, 2);
            near.into_iter()
                .find(|&c| w.is_water(c) && w.sea_at(p).is_some())
        };
        posts.iter().filter_map(beside).collect()
    }

    pub(crate) fn spread(&mut self, units: &[usize], posts: &[u32], patrol: bool) {
        if posts.is_empty() || units.is_empty() {
            return;
        }
        let quota = units.len().div_ceil(posts.len());
        let mut there = vec![0; posts.len()];
        let mut loose = Vec::new();
        for &i in units {
            let u = &self.units[i];
            let at = match u.order {
                Order::Move(c) | Order::Patrol(c) => c,
                _ => u.cell,
            };
            let near = |&p: &usize| self.world.grid.dist(posts[p], at) < 1.6;
            let post = (0..posts.len()).filter(near).find(|&p| there[p] < quota);
            match post {
                Some(p) => there[p] += 1,
                None if self.is_free(i) => loose.push(i),
                None => {}
            }
        }
        // Finding ways takes time, so only a few go at once.
        for i in loose.into_iter().take(3) {
            let p = (0..posts.len()).min_by_key(|&p| there[p]).unwrap();
            let order = if patrol {
                Order::Patrol(posts[p])
            } else {
                Order::Move(posts[p])
            };
            let (owner, id) = (self.units[i].owner, self.units[i].id);
            if self.order(owner, &[id], order, None).is_ok() {
                there[p] += 1;
            }
        }
    }

    /// Sends units against enemies near a province.
    fn react(&mut self, seat: u32, d: &Defence) {
        let me = self.cities[seat as usize].owner;
        let cities = self.province_cities(seat);
        let step = self.step;
        let targets: Vec<Contact> = self.contacts[me as usize]
            .iter()
            .filter(|c| self.at_war(me, c.owner) && step - c.seen <= 12)
            .filter(|c| {
                self.seat_of(c.cell) == Some(seat)
                    || cities
                        .iter()
                        .map(|&x| &self.cities[x as usize])
                        .flat_map(|x| {
                            std::iter::once(x.pos).chain(x.buildings.iter().map(|b| b.pos))
                        })
                        .any(|p| self.km_between(p, c.pos) <= d.reach_km)
            })
            .cloned()
            .collect();
        for foe in targets {
            let (target, domain) = (foe.unit, foe.domain);
            for (branch, on, most) in [
                (Domain::Air, d.air, 2),
                (Domain::Sea, d.ships, 2),
                (Domain::Land, d.troops, 3),
            ] {
                let chases = |u: &&crate::units::Unit| {
                    u.owner == me
                        && u.order == Order::Attack(target)
                        && same_branch(self.kind_of(u).domain, branch)
                };
                let have = self.units.iter().filter(chases).count();
                if !on || have >= most || (domain == Domain::Air && branch != Domain::Air) {
                    continue;
                }
                if let Some(i) = self.nearest_answer(me, seat, d, branch, &foe) {
                    let u = &mut self.units[i];
                    u.duty = None;
                    u.order = Order::Attack(target);
                    u.on_own = true;
                }
            }
        }
    }

    /// The nearest free unit that can deal with an enemy.
    fn nearest_answer(
        &self,
        me: u8,
        seat: u32,
        d: &Defence,
        branch: Domain,
        target: &Contact,
    ) -> Option<usize> {
        let pos = target.pos;
        let r = &self.world.region;
        let fits = |&i: &usize| {
            let u = &self.units[i];
            if u.owner != me || !self.is_free(i) || u.plan.fire != Fire::Free {
                return false;
            }
            let k = self.kind_of(u);
            let home = self.cities.get(u.home as usize).map(|c| c.seat);
            if !same_branch(k.domain, branch)
                || !(d.help || home == Some(seat))
                || self.reach(u, target.domain) <= 0.0
            {
                return false;
            }
            let far = self.km_between(u.pos, pos);
            match branch {
                Domain::Air => far < u.fuel as f32 * 0.4,
                Domain::Land => {
                    far < self.content.rules.policy.guards_km
                        && r[u.cell as usize] == r[target.cell as usize]
                }
                _ => far < self.content.rules.policy.guards_km * 2.0,
            }
        };
        let far = |&i: &usize| self.km_between(self.units[i].pos, pos);
        (0..self.units.len())
            .filter(fits)
            .min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    /// Hands all units based in a province to its defence.
    pub(crate) fn guard_province(&mut self, nation: u8, city: u32) -> Done {
        let seat = self.own_city(nation, city)?.seat;
        let cities = &self.cities;
        let ours = |u: &&mut crate::units::Unit| {
            u.owner == nation && cities.get(u.home as usize).is_some_and(|c| c.seat == seat)
        };
        for u in self.units.iter_mut().filter(ours) {
            u.plan.mission = Mission::Guard;
        }
        Ok(())
    }

    /// Whether new units of a city start out as guards.
    pub(crate) fn guards_here(&self, city: u32) -> bool {
        let seat = self.cities.get(city as usize).map(|c| c.seat);
        seat.is_some_and(|s| self.defence_of(s).posts.contains(&true))
    }
}

fn same_branch(domain: Domain, branch: Domain) -> bool {
    domain == branch || (domain == Domain::Sub && branch == Domain::Sea)
}
