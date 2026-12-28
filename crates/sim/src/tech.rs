//! Technology: research, the parts units carry, and bringing new parts to
//! units that are already out there.

use crate::content::{Content, Domain, UnitKind, Weapon};
use crate::game::*;
use crate::units::Order;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Branch {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tech {
    pub id: String,
    pub name: String,
    pub about: String,
    /// Index into the branches.
    pub branch: usize,
    pub year: u32,
    pub cost: f64,
    pub days: f64,
    /// Indices of other technologies.
    pub needs: Vec<usize>,
    /// The place it takes in a unit; empty if units don't carry it.
    pub slot: String,
    pub module: bool,
    pub on: Vec<String>,
    /// Indices into the weapons; empty is all of them.
    pub weapons: Vec<usize>,
    pub price: f64,
    pub unit: BTreeMap<String, f64>,
    pub arms: BTreeMap<String, f64>,
    pub nation: BTreeMap<String, f64>,
}

pub const UNIT_STATS: [&str; 9] = [
    "hp",
    "speed",
    "range",
    "sight",
    "radar",
    "sonar",
    "esm",
    "jam",
    "signature",
];
pub const ARM_STATS: [&str; 6] = ["damage", "hit", "range", "reload", "magazine", "flight"];
pub const NATION_STATS: [&str; 6] = [
    "build",
    "factories",
    "mines",
    "farms",
    "transport",
    "research",
];

/// A kind of unit with certain parts. Units with the same parts share one.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Model {
    pub kind: usize,
    /// Indices of technologies, in order.
    pub parts: Vec<usize>,
    /// What it can do with them. Its weapons are indices into `Game::arms`.
    pub stats: UnitKind,
}

/// What a nation builds. The first ones are the standard for each kind of unit
/// and always use the newest parts.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Design {
    pub name: String,
    pub kind: usize,
    /// Chosen parts by slot; `None` leaves a slot plain.
    pub picks: BTreeMap<String, Option<usize>>,
    pub model: usize,
    /// Not built any more. Units that have it keep it.
    pub gone: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Project {
    pub tech: usize,
    /// 0 to 1.
    pub done: f64,
    /// Nobody asked for it, so it waits when money is short.
    pub by_itself: bool,
}

/// Who gets new parts first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum First {
    /// Closest to the capital.
    #[default]
    Home,
    /// Closest to an enemy.
    Front,
    /// The best trained.
    Best,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Science {
    pub known: Vec<bool>,
    /// The first few are being worked on, the rest wait.
    pub projects: Vec<Project>,
    /// Picks the next project by itself.
    pub auto: bool,
    /// Refits units by itself.
    pub refit: bool,
    pub first: First,
    pub designs: Vec<Design>,
    /// Multipliers for the whole nation, in the order of [`NATION_STATS`].
    pub bonus: [f64; 6],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bonus {
    Build,
    Factories,
    Mines,
    Farms,
    Transport,
    Research,
}

impl Science {
    pub fn new(content: &Content) -> Self {
        Self {
            known: vec![false; content.techs.len()],
            projects: Vec::new(),
            auto: true,
            refit: true,
            first: First::Home,
            designs: Vec::new(),
            bonus: [1.0; 6],
        }
    }
    pub fn bonus(&self, what: Bonus) -> f64 {
        self.bonus[what as usize]
    }
    /// Whether something that needs `tech` can be had.
    pub fn has(&self, tech: Option<usize>) -> bool {
        tech.is_none_or(|t| self.known[t])
    }
}

impl Tech {
    /// Whether units of this kind can carry it, and get something out of it.
    pub fn fits(&self, k: &UnitKind, weapons: &[Weapon]) -> bool {
        if k.weapons.iter().any(|&w| weapons[w].tech == self.id) {
            return true;
        }
        if self.slot.is_empty() {
            return false;
        }
        let on = |x: &String| *x == k.id || *x == k.class.id() || *x == k.domain.id();
        if !self.on.is_empty() && !self.on.iter().any(on) {
            return false;
        }
        let mine = |w: &usize| self.weapons.is_empty() || self.weapons.contains(w);
        let arms = !self.arms.is_empty() && k.weapons.iter().any(mine);
        arms || self.unit.keys().any(|s| stat(k, s) > 0.0)
    }
}

/// One of [`UNIT_STATS`] of a kind.
pub fn stat(k: &UnitKind, name: &str) -> f64 {
    match name {
        "hp" => k.hp,
        "speed" => k.speed_kmh,
        "range" => k.range_km,
        "sight" => k.sight_km as f64,
        "radar" => (k.radar_air_km.max(k.radar_sea_km).max(k.radar_land_km)) as f64,
        "sonar" => k.sonar_km as f64,
        "esm" => k.esm_km as f64,
        "jam" => k.jam_km as f64,
        "signature" => k.signature as f64,
        _ => 0.0,
    }
}

fn improve(k: &mut UnitKind, name: &str, by: f64) {
    let f = by as f32;
    match name {
        "hp" => k.hp *= by,
        "speed" => k.speed_kmh *= by,
        "range" => k.range_km *= by,
        "sight" => k.sight_km *= f,
        "radar" => {
            k.radar_air_km *= f;
            k.radar_sea_km *= f;
            k.radar_land_km *= f;
        }
        "sonar" => k.sonar_km *= f,
        "esm" => k.esm_km *= f,
        "jam" => k.jam_km *= f,
        "signature" => k.signature *= f,
        _ => {}
    }
}

fn sharpen(w: &mut Weapon, name: &str, by: f64) {
    match name {
        "damage" => w.damage *= by,
        "hit" => w.hit = (w.hit * by).min(0.97),
        "range" => w.range_km *= by as f32,
        "reload" => w.reload_hours *= by,
        "magazine" => w.magazine = (w.magazine as f64 * by).round() as u16,
        "flight" => w.flight_kmh *= by,
        _ => {}
    }
}

impl Game {
    pub fn science(&self, nation: u8) -> &Science {
        &self.nations[nation as usize].science
    }

    pub fn year(&self) -> u32 {
        self.start_year + (self.day() / DAYS_PER_YEAR as u64) as u32
    }

    /// What a nation gets when it raises this design now. The first designs
    /// have the same numbers as the kinds of units.
    pub fn standard(&self, nation: u8, design: usize) -> &UnitKind {
        match self.science(nation).designs.get(design) {
            Some(d) => &self.models[d.model].stats,
            None => &self.content.units[design.min(self.content.units.len() - 1)],
        }
    }

    pub fn design_name(&self, nation: u8, design: usize) -> &str {
        let d = self.science(nation).designs.get(design);
        d.map_or("", |d| d.name.as_str())
    }

    /// Error text for something that needs a technology.
    pub(crate) fn need_tech(&self, nation: u8, tech: Option<usize>) -> Done {
        if self.science(nation).has(tech) {
            return Ok(());
        }
        let t = &self.content.techs[tech.unwrap_or(0)];
        Err(format!("It needs {} first", t.name.to_lowercase()))
    }

    /// Price and days of a project now. Being ahead of the time costs more.
    pub fn tech_cost(&self, nation: u8, tech: usize) -> (f64, f64) {
        let t = &self.content.techs[tech];
        let ahead = t.year.saturating_sub(self.year()) as f64;
        let more = 1.0 + ahead * self.content.rules.tech.early;
        let quick = self.science(nation).bonus(Bonus::Research);
        let (sooner, paid) = self.lab_help(nation);
        (
            t.cost * more * self.tech_price * (1.0 - paid),
            t.days * more / (quick + sooner),
        )
    }

    /// Everything unknown that `tech` needs, and itself, in order.
    pub fn way_to(&self, nation: u8, tech: usize) -> Vec<usize> {
        let mut way = Vec::new();
        self.add_way(nation, tech, &mut way);
        way
    }

    fn add_way(&self, nation: u8, tech: usize, way: &mut Vec<usize>) {
        if self.science(nation).known[tech] || way.contains(&tech) {
            return;
        }
        for &n in &self.content.techs[tech].needs {
            self.add_way(nation, n, way);
        }
        way.push(tech);
    }

    /// Puts a technology and what it needs in the queue; `now` puts them first.
    pub(crate) fn research(&mut self, nation: u8, tech: usize, now: bool) -> Done {
        if tech >= self.content.techs.len() {
            return Err("No such technology".into());
        }
        let way = self.way_to(nation, tech);
        if way.is_empty() {
            return Err("You know this already".into());
        }
        let s = &mut self.nations[nation as usize].science;
        let mut first = Vec::new();
        for t in way {
            let at = s.projects.iter().position(|p| p.tech == t);
            if let Some(i) = at {
                s.projects[i].by_itself = false;
            }
            match at {
                Some(i) if now => first.push(s.projects.remove(i)),
                Some(_) => {}
                None if now => first.push(Project {
                    tech: t,
                    done: 0.0,
                    by_itself: false,
                }),
                None => s.projects.push(Project {
                    tech: t,
                    done: 0.0,
                    by_itself: false,
                }),
            }
        }
        s.projects.splice(0..0, first);
        Ok(())
    }

    /// Takes a project out, with everything that waits for it.
    pub(crate) fn drop_research(&mut self, nation: u8, tech: usize) -> Done {
        let s = &self.nations[nation as usize].science;
        if !s.projects.iter().any(|p| p.tech == tech) {
            return Err("Nobody works on that".into());
        }
        let mut out = vec![tech];
        let mut i = 0;
        while i < out.len() {
            for p in &s.projects {
                let needs = &self.content.techs[p.tech].needs;
                if needs.contains(&out[i]) && !out.contains(&p.tech) {
                    out.push(p.tech);
                }
            }
            i += 1;
        }
        let s = &mut self.nations[nation as usize].science;
        s.projects.retain(|p| !out.contains(&p.tech));
        s.auto = false;
        Ok(())
    }

    /// Runs once a day.
    pub(crate) fn run_science(&mut self) {
        for i in 0..self.nations.len() {
            let n = &self.nations[i];
            if !n.started || n.fallen {
                continue;
            }
            let me = i as u8;
            self.pick_project(me);
            let mut teams = self.content.rules.tech.teams;
            let mut done = Vec::new();
            for p in 0..self.nations[i].science.projects.len() {
                let Project { tech, .. } = self.nations[i].science.projects[p];
                let waits = self.waits_for_money(me, p);
                let needs = &self.content.techs[tech].needs;
                let s = self.science(me);
                if teams == 0 || !needs.iter().all(|&n| s.known[n]) {
                    continue;
                }
                teams -= 1;
                let (cost, days) = self.tech_cost(me, tech);
                if waits {
                    continue;
                }
                let n = &mut self.nations[i];
                n.money -= cost / days;
                n.this_month.research -= cost / days;
                let p = &mut n.science.projects[p];
                p.done += 1.0 / days;
                if p.done >= 1.0 {
                    done.push(tech);
                }
            }
            for tech in done {
                self.learn(me, tech);
                let t = &self.content.techs[tech];
                let text = format!("Research finished: {}", t.name.to_lowercase());
                self.tell(me, Tone::Good, self.capital(me), text);
            }
        }
        if self.day().is_multiple_of(30) {
            self.forget_models();
        }
    }

    /// Whether the treasury is too low to go on with this project.
    pub fn waits_for_money(&self, nation: u8, project: usize) -> bool {
        let n = &self.nations[nation as usize];
        let p = &n.science.projects[project];
        let (cost, days) = self.tech_cost(nation, p.tech);
        let spare = match p.by_itself {
            true => cost * (1.0 - p.done) * self.content.rules.tech.spare,
            false => 0.0,
        };
        n.money < spare + cost / days
    }

    pub(crate) fn capital(&self, nation: u8) -> u32 {
        let mine = self.cities.iter().filter(|c| c.owner == nation);
        let big = mine.max_by(|a, b| a.population.total_cmp(&b.population));
        big.map_or(0, |c| c.cell)
    }

    /// Without a wish of its own, a nation studies what is of its time.
    fn pick_project(&mut self, me: u8) {
        let rules = &self.content.rules.tech;
        let s = self.science(me);
        let auto = s.auto || self.runs(me, crate::autopilot::RESEARCH);
        if !auto || s.projects.len() >= rules.teams {
            return;
        }
        let year = self.year();
        let left = |p: &Project| self.tech_cost(me, p.tech).0 * (1.0 - p.done);
        let running: f64 = s.projects.iter().map(left).sum();
        let n = &self.nations[me as usize];
        let mut money = n.money - running;
        if !n.ai && n.policy.autopilot() {
            // It spends its money as it comes in, so what counts is its income.
            money = money.max(rules.reserve * (5.0 * n.last_month.running() - running));
        }
        let mut best: Option<(u32, usize)> = None;
        for (i, t) in self.content.techs.iter().enumerate() {
            let ready = !s.known[i] && t.needs.iter().all(|&n| s.known[n]);
            if !ready
                || t.year > year + 1
                || s.projects.iter().any(|p| p.tech == i)
                || self.tech_cost(me, i).0 * rules.reserve > money
            {
                continue;
            }
            // Each nation has its own order.
            let mut taste = (i as u32 * 7 + me as u32 * 13) % 6;
            // What serves its aim comes a few years before the rest.
            let id = &self.content.branches[t.branch].id;
            if let Some(aim) = self.purpose(me).filter(|a| !a.study.is_empty())
                && !aim.study.contains(id)
            {
                taste += 4;
            }
            if best.is_none_or(|b| t.year + taste < b.0) {
                best = Some((t.year + taste, i));
            }
        }
        if let Some((_, tech)) = best {
            let s = &mut self.nations[me as usize].science;
            s.projects.push(Project {
                tech,
                done: 0.0,
                by_itself: true,
            });
            let name = &self.content.techs[tech].name;
            self.log(me, format!("Started research: {name}"));
        }
    }

    pub fn learn(&mut self, nation: u8, tech: usize) {
        let s = &mut self.nations[nation as usize].science;
        s.known[tech] = true;
        s.projects.retain(|p| p.tech != tech);
        for (name, by) in &self.content.techs[tech].nation {
            if let Some(i) = NATION_STATS.iter().position(|x| x == name) {
                s.bonus[i] *= by;
            }
        }
        self.refresh_designs(nation);
    }

    /// Gives every nation all that is usual in a year, and starts the clock there.
    pub fn begin_in(&mut self, year: u32) {
        self.start_year = year;
        for nation in 0..self.nations.len() {
            for t in 0..self.content.techs.len() {
                let s = &mut self.nations[nation].science;
                if self.content.techs[t].year <= year && !s.known[t] {
                    s.known[t] = true;
                    for (name, by) in &self.content.techs[t].nation {
                        if let Some(i) = NATION_STATS.iter().position(|x| x == name) {
                            s.bonus[i] *= by;
                        }
                    }
                }
            }
            self.refresh_designs(nation as u8);
        }
        for i in 0..self.units.len() {
            self.fit(i);
        }
    }

    /// Works out what each design is made of now.
    pub(crate) fn refresh_designs(&mut self, nation: u8) {
        let kinds = self.content.units.len();
        for kind in self.science(nation).designs.len()..kinds {
            let design = Design {
                name: self.content.units[kind].name.clone(),
                kind,
                picks: BTreeMap::new(),
                model: 0,
                gone: false,
            };
            let s = &mut self.nations[nation as usize].science;
            s.designs.push(design);
        }
        for d in 0..self.science(nation).designs.len() {
            let design = &self.science(nation).designs[d];
            let parts = self.parts_for(nation, design.kind, &design.picks);
            let model = self.model_with(design.kind, parts);
            self.nations[nation as usize].science.designs[d].model = model;
        }
    }

    /// Known parts a kind can carry in each slot, the plainest first. Weapons
    /// that come with a technology have a slot of their own without a name.
    pub fn slots(&self, nation: u8, kind: usize) -> BTreeMap<&str, Vec<usize>> {
        let known = &self.science(nation).known;
        let mut all: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for &t in &self.content.fits[kind] {
            if known[t] {
                let slot = self.content.techs[t].slot.as_str();
                all.entry(slot).or_default().push(t);
            }
        }
        for list in all.values_mut() {
            list.sort_by_key(|&t| (self.content.techs[t].year, t));
        }
        all
    }

    /// The parts of a design: its picks, and the newest known part elsewhere.
    pub fn parts_for(
        &self,
        nation: u8,
        kind: usize,
        picks: &BTreeMap<String, Option<usize>>,
    ) -> Vec<usize> {
        let mut parts = Vec::new();
        for (slot, list) in self.slots(nation, kind) {
            if slot.is_empty() {
                parts.extend(list);
                continue;
            }
            let newest = list.iter().rev();
            let newest = newest.copied().find(|&t| !self.content.techs[t].module);
            let pick = match picks.get(slot) {
                None => newest,
                Some(None) => None,
                Some(Some(t)) if list.contains(t) => Some(*t),
                Some(Some(_)) => newest,
            };
            parts.extend(pick);
        }
        parts.sort_unstable();
        parts
    }

    /// The stats of a kind with some parts, and the weapons that go with it.
    pub fn assemble(&self, kind: usize, parts: &[usize]) -> (UnitKind, Vec<Weapon>) {
        let mut k = self.content.units[kind].clone();
        let mut arms = Vec::new();
        let mut price = 1.0;
        for &p in parts {
            let t = &self.content.techs[p];
            price += t.price;
            for (name, by) in &t.unit {
                improve(&mut k, name, *by);
            }
        }
        let have = |w: &Weapon| {
            w.tech.is_empty() || parts.iter().any(|&p| self.content.techs[p].id == w.tech)
        };
        for &w in &self.content.units[kind].weapons {
            let mut arm = self.content.weapons[w].clone();
            if !have(&arm) {
                continue;
            }
            for &p in parts {
                let t = &self.content.techs[p];
                if t.weapons.is_empty() || t.weapons.contains(&w) {
                    for (name, by) in &t.arms {
                        sharpen(&mut arm, name, *by);
                    }
                }
            }
            arms.push(arm);
        }
        k.cost *= price;
        k.upkeep_per_year *= price;
        k.repair_cost *= price;
        (k, arms)
    }

    pub(crate) fn model_with(&mut self, kind: usize, parts: Vec<usize>) -> usize {
        let same = |m: &Model| m.kind == kind && m.parts == parts;
        if let Some(i) = self.models.iter().position(same) {
            return i;
        }
        let (mut stats, arms) = self.assemble(kind, &parts);
        stats.weapons = arms.into_iter().map(|w| self.weapon(w)).collect();
        self.models.push(Model { kind, parts, stats });
        self.models.len() - 1
    }

    fn weapon(&mut self, w: Weapon) -> usize {
        self.arms.iter().position(|x| *x == w).unwrap_or_else(|| {
            self.arms.push(w);
            self.arms.len() - 1
        })
    }

    /// Drops models that nothing uses any more.
    fn forget_models(&mut self) {
        let mut used = vec![false; self.models.len()];
        self.units.iter().for_each(|u| used[u.model] = true);
        for n in &self.nations {
            n.science.designs.iter().for_each(|d| used[d.model] = true);
        }
        if used.iter().filter(|u| !**u).count() < 200 {
            return;
        }
        let mut next = 0;
        let new: Vec<usize> = used
            .iter()
            .map(|&u| {
                next += u as usize;
                next.saturating_sub(1)
            })
            .collect();
        let mut keep = used.iter();
        self.models.retain(|_| *keep.next().expect("one each"));
        self.units.iter_mut().for_each(|u| u.model = new[u.model]);
        for d in self.nations.iter_mut().flat_map(|n| &mut n.science.designs) {
            d.model = new[d.model];
        }
    }

    /// Gives a unit the parts of its design at once.
    pub(crate) fn fit(&mut self, i: usize) {
        let u = &self.units[i];
        let Some(design) = self.science(u.owner).designs.get(u.design) else {
            return;
        };
        let model = design.model;
        if model == u.model {
            return;
        }
        let (old, new) = (&self.models[u.model].stats, &self.models[model].stats);
        let mut ammo = Vec::new();
        for &w in &new.weapons {
            let w = &self.arms[w];
            let was = old.weapons.iter().position(|&o| self.arms[o].id == w.id);
            let share = was.map_or(1.0, |i| {
                let most = self.arms[old.weapons[i]].magazine as f32;
                if most > 0.0 { u.ammo[i] / most } else { 1.0 }
            });
            ammo.push(w.magazine as f32 * share);
        }
        let (hp, range, orbit) = (
            new.hp / old.hp,
            new.range_km / old.range_km.max(1.0),
            new.domain == Domain::Orbit,
        );
        let step = self.step;
        let u = &mut self.units[i];
        u.hp *= hp;
        if !orbit && range > 0.0 {
            u.fuel *= range;
        }
        u.ready = vec![step; ammo.len()];
        u.ammo = ammo;
        u.model = model;
        u.refit = 0.0;
    }

    /// Price and days to bring a unit up to its design, if it is behind.
    pub fn refit_cost(&self, i: usize) -> Option<(f64, f64)> {
        let u = &self.units[i];
        let design = self.science(u.owner).designs.get(u.design)?;
        if design.model == u.model || self.kind_of(u).domain == Domain::Orbit {
            return None;
        }
        let (old, new) = (&self.models[u.model], &self.models[design.model]);
        let fresh = new.parts.iter().filter(|p| !old.parts.contains(p));
        let (mut share, mut count) = (0.0, 0.0);
        for &p in fresh {
            share += self.content.techs[p].price.max(0.01);
            count += 1.0;
        }
        let rules = &self.content.rules.tech;
        let base = self.content.units[u.kind].cost;
        let days = rules.refit_days * f64::max(count, 1.0);
        Some((base * share * rules.refit_cost, days))
    }

    /// Units on the ground near supplies get their new parts, some at a time.
    /// Runs once a day.
    pub(crate) fn run_refits(&mut self) {
        for i in 0..self.units.len() {
            if self.units[i].refit <= 0.0 || !self.is_supplied(&self.units[i]) {
                continue;
            }
            self.units[i].refit -= 1.0;
            if self.units[i].refit <= 0.0 {
                self.fit(i);
            }
        }
        for me in 0..self.nations.len() as u8 {
            if self.science(me).refit && !self.nations[me as usize].fallen {
                self.start_refits(me);
            }
        }
    }

    fn start_refits(&mut self, me: u8) {
        let rules = &self.content.rules.tech;
        let mine = self.units.iter().filter(|u| u.owner == me);
        let (mut all, mut busy) = (0, 0);
        for u in mine {
            all += 1;
            busy += (u.refit > 0.0) as usize;
        }
        let most = ((all as f64 * rules.refit_share) as usize).max(2);
        if busy >= most {
            return;
        }
        let first = self.science(me).first;
        let mut foes = Vec::new();
        for c in &self.cities {
            if self.at_war(me, c.owner) {
                foes.push(c.pos);
            }
        }
        let home = self.capital(me);
        let home = self.place_at(home);
        let mut wait: Vec<(f32, usize)> = Vec::new();
        for (i, u) in self.units.iter().enumerate() {
            let calm = !matches!(u.order, Order::Attack(_) | Order::Strike(_));
            if u.owner != me
                || u.refit > 0.0
                || !calm
                || self.refit_cost(i).is_none()
                || !self.is_supplied(u)
            {
                continue;
            }
            let near = |p: &glam::Vec3| self.km_between(*p, u.pos);
            let order = match first {
                First::Front if !foes.is_empty() => foes.iter().map(near).fold(f32::MAX, f32::min),
                First::Best => -(u.tier as f32) * 1e5 + near(&home),
                _ => near(&home),
            };
            wait.push((order, i));
        }
        wait.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (_, i) in wait.into_iter().take(most - busy) {
            let _ = self.start_refit(i);
        }
    }

    fn start_refit(&mut self, i: usize) -> Done {
        let (cost, days) = self.refit_cost(i).ok_or("It has everything it can have")?;
        let me = self.units[i].owner;
        self.pay(me, cost)?;
        self.nations[me as usize].this_month.military -= cost;
        self.units[i].refit = days;
        Ok(())
    }

    /// New parts for chosen units, before their turn.
    pub(crate) fn refit(&mut self, nation: u8, ids: &[u32]) -> Done {
        let mut last = Err("They have everything they can have".to_owned());
        for &id in ids {
            let i = self.own_unit(nation, id)?;
            if self.units[i].refit <= 0.0 && self.refit_cost(i).is_some() {
                last = self.start_refit(i);
                last.clone()?;
            }
        }
        last
    }

    /// How many of a nation's units have their newest parts, and how many it has.
    pub fn fitted(&self, nation: u8) -> (usize, usize) {
        let mut all = (0, 0);
        for (i, u) in self.units.iter().enumerate() {
            if u.owner == nation {
                all.0 += self.refit_cost(i).is_none() as usize;
                all.1 += 1;
            }
        }
        all
    }
}
