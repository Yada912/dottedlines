//! Espionage: networks in other nations, operations, and what nations think of
//! each other when they find out.

use crate::autopilot::SPYING;
use crate::content::Domain;
use crate::game::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum At {
    Nation,
    City,
    Structure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Aim {
    Steal,
    Sabotage,
}

/// See the header of `data/spies.toml`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpKind {
    pub name: String,
    pub about: String,
    pub group: Aim,
    pub at: At,
    pub depth: f64,
    pub cost: f64,
    pub days: f64,
    pub chance: f64,
    pub caught: f64,
    pub anger: f64,
    #[serde(default)]
    pub tech: bool,
    #[serde(default)]
    pub reveal: f64,
    #[serde(default)]
    pub breaks: f64,
    #[serde(default)]
    pub damage: f64,
    #[serde(default)]
    pub unrest: f64,
    #[serde(default)]
    pub setback: f64,
    #[serde(default)]
    pub units: f64,
    #[serde(default)]
    pub money: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpyRules {
    pub levels: u8,
    pub upgrade_cost: f64,
    pub upgrade_days: f64,
    pub network_cost: f64,
    pub network_days: f64,
    pub skill: f64,
    pub guard: f64,
    pub city_guard: f64,
    pub early_operations: usize,
    pub heal: f64,
    pub trade: f64,
    pub war_below: f64,
}

/// What a nation has in one other nation.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Network {
    /// 0 to 1.
    pub depth: f64,
    /// 0 to 3.
    pub funding: u8,
    /// Days for which all units of that nation are in view.
    pub reveal: f64,
}

/// Where an operation strikes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub city: Option<u32>,
    /// The id of a building.
    pub structure: Option<u32>,
    /// Without one, whatever the spies can get.
    pub tech: Option<usize>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Operation {
    pub id: u32,
    pub kind: usize,
    pub against: u8,
    pub mark: Mark,
    pub done: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Agency {
    pub skill: u8,
    pub guard: u8,
    /// Whether the guard is being trained, or the agency, and for how long.
    pub training: Option<(bool, f64)>,
    pub networks: Vec<Network>,
    pub operations: Vec<Operation>,
}

impl Agency {
    pub fn network(&self, nation: u8) -> Network {
        let n = self.networks.get(nation as usize).copied();
        n.unwrap_or_default()
    }
}

impl Game {
    pub fn agency(&self, nation: u8) -> &Agency {
        &self.nations[nation as usize].agency
    }

    /// What `me` thinks of `them`, from -100 to 100.
    pub fn trust(&self, me: u8, them: u8) -> f64 {
        let n = self.nations.len();
        self.trust
            .get(me as usize * n + them as usize)
            .copied()
            .unwrap_or(0.0)
    }

    pub(crate) fn change_trust(&mut self, me: u8, them: u8, by: f64) {
        let n = self.nations.len();
        self.trust.resize(n * n, 0.0);
        let t = &mut self.trust[me as usize * n + them as usize];
        *t = (*t + by).clamp(-100.0, 100.0);
    }

    /// Leaves a network of `me` in another nation with this share of its depth.
    pub(crate) fn shrink_network(&mut self, me: u8, on: u8, share: f64) {
        let all = &mut self.nations[me as usize].agency.networks;
        if let Some(n) = all.get_mut(on as usize) {
            n.depth *= share;
        }
    }

    fn can_spy_on(&self, me: u8, on: u8) -> Done {
        let n = self.nations.get(on as usize);
        if me == on || n.is_none_or(|n| !n.started || n.fallen) {
            return Err("There is nobody to spy on".into());
        }
        Ok(())
    }

    pub(crate) fn fund_network(&mut self, me: u8, on: u8, funding: u8) -> Done {
        self.can_spy_on(me, on)?;
        let n = self.nations.len();
        let a = &mut self.nations[me as usize].agency;
        a.networks.resize(n, Network::default());
        a.networks[on as usize].funding = funding.min(3);
        Ok(())
    }

    /// Price and days of the next level of the agency, or of the guard.
    pub fn agency_cost(&self, nation: u8, guard: bool) -> Option<(f64, f64)> {
        let (a, r) = (self.agency(nation), &self.content.rules.spies);
        let level = if guard { a.guard } else { a.skill } + 1;
        let l = level as f64;
        (level <= r.levels).then_some((r.upgrade_cost * l, r.upgrade_days * l.sqrt()))
    }

    pub(crate) fn train_agency(&mut self, nation: u8, guard: bool) -> Done {
        if self.agency(nation).training.is_some() {
            return Err("They are in training already".into());
        }
        let cost = self.agency_cost(nation, guard);
        let (cost, _) = cost.ok_or("They can't get any better")?;
        self.pay(nation, cost)?;
        let n = &mut self.nations[nation as usize];
        n.this_month.spies -= cost;
        n.agency.training = Some((guard, 0.0));
        Ok(())
    }

    /// Operations an agency can run at once.
    pub fn operations_at_once(&self, nation: u8) -> usize {
        self.content.rules.spies.early_operations + self.agency(nation).skill as usize / 2
    }

    /// Technologies `me` could steal from `on` and use.
    pub fn stealable(&self, me: u8, on: u8) -> Vec<usize> {
        let (mine, theirs) = (self.science(me), self.science(on));
        let techs = self.content.techs.iter().enumerate();
        techs
            .filter(|(i, t)| {
                theirs.known[*i] && !mine.known[*i] && t.needs.iter().all(|&n| mine.known[n])
            })
            .map(|t| t.0)
            .collect()
    }

    fn structure(&self, id: u32) -> Option<(usize, usize)> {
        self.cities.iter().enumerate().find_map(|(c, city)| {
            let b = city.buildings.iter().position(|b| b.id == id)?;
            Some((c, b))
        })
    }

    /// The chance of success and of being caught.
    pub fn odds(&self, me: u8, kind: usize, on: u8, mark: Mark) -> (f64, f64) {
        let r = &self.content.rules.spies;
        let k = &self.content.operations[kind];
        let skill = 1.0 + r.skill * self.agency(me).skill as f64;
        let mut guard = 1.0 + r.guard * self.agency(on).guard as f64;
        let city = mark.city.map(|c| c as usize);
        let city = city.or_else(|| Some(self.structure(mark.structure?)?.0));
        if let Some(c) = city.and_then(|c| self.cities.get(c)) {
            guard *= 1.0 + r.city_guard * c.security;
        }
        let depth = self.agency(me).network(on).depth;
        let chance = k.chance * (0.7 + 0.5 * depth) * skill / guard;
        let caught = k.caught * guard / skill;
        (chance.clamp(0.05, 0.95), caught.clamp(0.03, 0.9))
    }

    /// Whether an operation can start, with the reason if not.
    pub fn can_operate(&self, me: u8, kind: usize, on: u8, mark: Mark) -> Done {
        self.can_spy_on(me, on)?;
        let k = self.content.operations.get(kind);
        let k = k.ok_or("No such operation")?;
        let a = self.agency(me);
        if a.network(on).depth < k.depth {
            return Err(format!("Needs a network of {:.0}%", k.depth * 100.0));
        }
        if a.operations.len() >= self.operations_at_once(me) {
            return Err("All your spies are busy".into());
        }
        if a.operations
            .iter()
            .any(|o| o.kind == kind && o.against == on && o.mark == mark)
        {
            return Err("This is under way already".into());
        }
        let theirs = |c: usize| self.cities.get(c).is_some_and(|c| c.owner == on);
        match k.at {
            At::City if !mark.city.is_some_and(|c| theirs(c as usize)) => {
                return Err("Choose one of their cities".into());
            }
            At::Structure => {
                let at = mark.structure.and_then(|id| self.structure(id));
                if !at.is_some_and(|(c, _)| theirs(c)) {
                    return Err("Choose one of their structures".into());
                }
            }
            _ => {}
        }
        if k.tech {
            let all = self.stealable(me, on);
            if all.is_empty() || mark.tech.is_some_and(|t| !all.contains(&t)) {
                return Err("They know nothing you could use now".into());
            }
        }
        if self.nations[me as usize].money < k.cost {
            return Err(format!("You need ${:.0}", k.cost));
        }
        Ok(())
    }

    pub(crate) fn operate(&mut self, me: u8, kind: usize, on: u8, mark: Mark) -> Done {
        self.can_operate(me, kind, on, mark)?;
        let cost = self.content.operations[kind].cost;
        self.pay(me, cost)?;
        let id = self.new_id();
        let n = &mut self.nations[me as usize];
        n.this_month.spies -= cost;
        n.agency.operations.push(Operation {
            id,
            kind,
            against: on,
            mark,
            done: 0.0,
        });
        Ok(())
    }

    pub(crate) fn call_off(&mut self, me: u8, id: u32) -> Done {
        let all = &mut self.nations[me as usize].agency.operations;
        let at = all.iter().position(|o| o.id == id);
        all.remove(at.ok_or("It is over already")?);
        Ok(())
    }

    /// A day of spying.
    pub(crate) fn run_spies(&mut self) {
        let n = self.nations.len();
        let heal = self.content.rules.spies.heal;
        self.trust.resize(n * n, 0.0);
        for i in 0..n * n {
            let rest = self.rest_parts((i / n) as u8, (i % n) as u8);
            let off = self.trust[i] - crate::market::total(&rest);
            self.trust[i] -= off.clamp(-heal, heal);
        }
        for me in 0..n as u8 {
            if !self.nations[me as usize].started || self.nations[me as usize].fallen {
                continue;
            }
            self.train(me);
            self.grow_networks(me);
            let mut over = Vec::new();
            for o in &mut self.nations[me as usize].agency.operations {
                o.done += 1.0;
                if o.done >= self.content.operations[o.kind].days {
                    over.push(*o);
                }
            }
            for o in over {
                let all = &mut self.nations[me as usize].agency.operations;
                all.retain(|x| x.id != o.id);
                self.finish(me, o);
            }
        }
        for c in &mut self.cities {
            for b in &mut c.buildings {
                b.broken = (b.broken - 1.0).max(0.0);
            }
        }
    }

    fn train(&mut self, me: u8) {
        let Some((guard, done)) = self.agency(me).training else {
            return;
        };
        let days = self.agency_cost(me, guard).map_or(0.0, |c| c.1);
        let a = &mut self.nations[me as usize].agency;
        if done + 1.0 < days {
            a.training = Some((guard, done + 1.0));
            return;
        }
        a.training = None;
        let (what, level) = if guard {
            a.guard += 1;
            ("Your guard against spies", a.guard)
        } else {
            a.skill += 1;
            ("Your agency", a.skill)
        };
        let text = format!("{what} is now at level {level}");
        self.tell(me, Tone::Good, self.seat(me), text);
    }

    fn grow_networks(&mut self, me: u8) {
        let r = self.content.rules.spies;
        for on in 0..self.nations.len() as u8 {
            let net = self.agency(me).network(on);
            if net.funding == 0 && net.depth <= 0.0 && net.reveal <= 0.0 {
                continue;
            }
            let there = self.can_spy_on(me, on).is_ok();
            let guard = 1.0 + r.guard * self.agency(on).guard as f64;
            let skill = 1.0 + r.skill * self.agency(me).skill as f64;
            let nation = &mut self.nations[me as usize];
            let cost = r.network_cost * net.funding as f64 / 30.0;
            let paid = there && nation.money >= cost;
            if paid {
                nation.money -= cost;
                nation.this_month.spies -= cost;
            }
            // More money makes it deeper, and not only faster.
            let most = match net.funding {
                _ if !paid => 0.0,
                0 => 0.0,
                1 => 0.45,
                2 => 0.75,
                _ => 1.0,
            };
            let step = net.funding.max(1) as f64 / r.network_days;
            let Some(net) = nation.agency.networks.get_mut(on as usize) else {
                continue;
            };
            net.depth = if net.depth < most {
                (net.depth + step * skill / guard).min(most)
            } else {
                (net.depth - 0.004).max(most)
            };
            net.reveal = (net.reveal - 1.0).max(0.0);
            if !there {
                *net = Network::default();
            }
        }
    }

    fn finish(&mut self, me: u8, o: Operation) {
        let k = self.content.operations[o.kind].clone();
        let on = o.against;
        if self.can_spy_on(me, on).is_err() {
            return;
        }
        let (chance, caught) = self.odds(me, o.kind, on, o.mark);
        let won = (self.rng.f32() as f64) < chance;
        let caught = (self.rng.f32() as f64) < caught * if won { 0.75 } else { 1.25 };
        let place = |g: &Game| {
            let c = o.mark.city.map(|c| c as usize);
            let c = c.or_else(|| Some(g.structure(o.mark.structure?)?.0));
            let c = c.and_then(|c| g.cities.get(c));
            c.map_or(g.seat(on), |c| c.cell)
        };
        let cell = place(self);
        let result = if won { self.succeed(me, o, &k) } else { None };
        let them = self.nations[on as usize].name.clone();
        match result {
            Some((ours, theirs)) => {
                self.tell(me, Tone::Good, cell, ours);
                if let Some(text) = theirs {
                    self.tell(on, Tone::Bad, cell, text);
                }
            }
            None => {
                let text = format!("{} in {them} came to nothing", k.name);
                self.tell(me, Tone::Bad, cell, text);
            }
        }
        if caught {
            let name = self.nations[me as usize].name.clone();
            let text = format!("Your spies were caught in {them}");
            self.tell(me, Tone::Bad, cell, text);
            let text = format!("Spies from {name} were caught: {}", k.name.to_lowercase());
            self.tell(on, Tone::Bad, cell, text);
            self.change_trust(on, me, -k.anger);
            self.change_trust(me, on, -k.anger * 0.3);
            if let Some(net) = self.nations[me as usize]
                .agency
                .networks
                .get_mut(on as usize)
            {
                net.depth *= 0.45;
            }
            self.take_offence(on, me);
        }
    }

    /// Does what a successful operation does. Gives the news for both sides.
    fn succeed(&mut self, me: u8, o: Operation, k: &OpKind) -> Option<(String, Option<String>)> {
        let on = o.against;
        let more = 1.0 + self.content.rules.spies.skill * self.agency(me).skill as f64;
        let them = self.nations[on as usize].name.clone();
        let mut ours = format!("{} in {them} succeeded", k.name);
        let mut theirs = None;
        if k.tech {
            let all = self.stealable(me, on);
            let wish = o.mark.tech.filter(|t| all.contains(t));
            // The newest is worth the most.
            let newest = all
                .iter()
                .copied()
                .max_by_key(|&t| self.content.techs[t].year);
            let tech = wish.or(newest)?;
            self.learn(me, tech);
            let name = self.content.techs[tech].name.to_lowercase();
            ours = format!("Your spies brought home {name} from {them}");
        }
        if k.reveal > 0.0 {
            let net = self.nations[me as usize]
                .agency
                .networks
                .get_mut(on as usize)?;
            net.reveal = net.reveal.max(k.reveal * more);
        }
        if k.breaks > 0.0 {
            let (c, b) = self.structure(o.mark.structure?)?;
            let city = &mut self.cities[c];
            if city.owner != on {
                return None;
            }
            let b = &mut city.buildings[b];
            b.broken = b.broken.max(k.breaks * more);
            let what = self.content.buildings[b.kind].name.to_lowercase();
            ours = format!("The {what} of {} stands still", city.name);
            theirs = Some(format!(
                "Sabotage: the {what} of {} stands still",
                city.name
            ));
        }
        if let Some(c) = o.mark.city.map(|c| c as usize) {
            if self.cities.get(c)?.owner != on {
                return None;
            }
            let city = &mut self.cities[c];
            city.damage = (city.damage + k.damage * more).min(0.9);
            city.happiness = (city.happiness - k.unrest * more).max(0.0);
            city.crime = (city.crime + k.unrest * more).min(1.0);
            let name = city.name.clone();
            theirs = Some(match (k.damage > 0.0, k.unrest > 0.0) {
                (true, _) => format!("Sabotage in {name} slows all work there"),
                (_, true) => format!("Unrest in {name}"),
                _ => format!("Explosions at the bases of {name}"),
            });
            if k.units > 0.0 {
                let harm = (k.units * more).min(0.9);
                for i in 0..self.units.len() {
                    let u = &self.units[i];
                    let near =
                        self.km_between(u.pos, self.cities[c].pos) < self.world.cell_km * 0.8;
                    let parked = u.based.is_some() || self.kind_of(u).domain != Domain::Air;
                    if u.owner == on && near && parked && u.aboard.is_none() {
                        self.units[i].hp *= 1.0 - harm;
                    }
                }
            }
        }
        if k.setback > 0.0 {
            let share = (1.0 - k.setback * more).max(0.0);
            for p in &mut self.nations[on as usize].science.projects {
                p.done *= share;
            }
            theirs = Some("Sabotage in your laboratories set research back".into());
        }
        if k.money > 0.0 {
            let sum = self.nations[on as usize].money.max(0.0) * (k.money * more).min(0.5);
            self.nations[on as usize].money -= sum;
            self.nations[me as usize].money += sum;
            ours = format!("Your spies took ${sum:.0} from {them}");
            theirs = Some(format!("${sum:.0} is missing from the treasury"));
        }
        Some((ours, theirs))
    }

    /// Computer nations may go to war over it.
    fn take_offence(&mut self, me: u8, by: u8) {
        let limit = self.content.rules.spies.war_below;
        if !self.nations[me as usize].ai || self.at_war(me, by) || self.trust(me, by) > limit {
            return;
        }
        let edge = self.strength(me) / self.strength(by);
        if edge > self.level(me).war_edge * 0.75 && self.rng.f32() < 0.5 * self.level(me).war {
            let _ = self.apply(me, Command::DeclareWar { nation: by });
        }
    }

    /// Computer nations spy too, more so the harder they play.
    pub(crate) fn plan_spies(&mut self) {
        for me in 0..self.nations.len() as u8 {
            let n = &self.nations[me as usize];
            let turn = (self.day() + me as u64 * 3).is_multiple_of(15);
            if !turn || !self.runs(me, SPYING) || !n.started || n.fallen || self.day() < 300 {
                continue;
            }
            let (money, month) = (n.money, n.last_month.running());
            let eager = self.level(me).war;
            if money < 2500.0 || month < 0.0 {
                // Networks are the first thing to go.
                for net in &mut self.nations[me as usize].agency.networks {
                    net.funding = net.funding.min(if money < 500.0 { 0 } else { 1 });
                }
                continue;
            }
            // Enemies first, then those it likes least or can learn from.
            let mut best: Option<(f64, u8)> = None;
            for on in 0..self.nations.len() as u8 {
                if self.can_spy_on(me, on).is_err() {
                    continue;
                }
                let war = self.at_war(me, on) as u8 as f64 * 60.0;
                let lead = self.stealable(me, on).len() as f64 * 4.0;
                let score = war + lead - self.trust(me, on);
                if best.is_none_or(|b| score > b.0) {
                    best = Some((score, on));
                }
            }
            let Some((score, on)) = best else { continue };
            if score < 8.0 / eager.max(0.1) as f64 {
                continue;
            }
            let funding = if money > 12_000.0 { 3 } else { 2 };
            let _ = self.apply(
                me,
                Command::FundNetwork {
                    nation: on,
                    funding,
                },
            );
            if money > 9000.0 && self.agency(me).training.is_none() {
                let a = self.agency(me);
                let guard = a.guard < a.skill;
                let _ = self.apply(me, Command::TrainAgency { guard });
            }
            if self.rng.f32() < 0.3 * eager {
                self.pick_operation(me, on);
            }
        }
    }

    fn pick_operation(&mut self, me: u8, on: u8) {
        let war = self.at_war(me, on);
        let hostile = war || self.trust(me, on) < -20.0;
        let mut can = Vec::new();
        for (kind, k) in self.content.operations.iter().enumerate() {
            // Sabotage is for enemies.
            if (k.group == Aim::Sabotage && !hostile) || (k.reveal > 0.0 && !war) {
                continue;
            }
            if self.nations[me as usize].money < k.cost * 2.0 {
                continue;
            }
            let theirs = self.cities.iter().enumerate().filter(|c| c.1.owner == on);
            let big = theirs.max_by(|a, b| a.1.population.total_cmp(&b.1.population));
            let Some((c, city)) = big else { continue };
            let working = |b: &&Building| b.size > 0 && b.broken <= 0.0;
            let b = city
                .buildings
                .iter()
                .skip(1)
                .filter(working)
                .max_by_key(|b| b.size);
            let mark = match k.at {
                At::Nation => Mark::default(),
                At::City => Mark {
                    city: Some(c as u32),
                    ..Mark::default()
                },
                At::Structure => Mark {
                    structure: b.map(|b| b.id),
                    ..Mark::default()
                },
            };
            if self.can_operate(me, kind, on, mark).is_ok() {
                can.push((kind, mark));
            }
        }
        if can.is_empty() {
            return;
        }
        let (kind, mark) = can[self.rng.below(can.len())];
        let _ = self.apply(
            me,
            Command::Operate {
                kind,
                nation: on,
                mark,
            },
        );
    }
}
