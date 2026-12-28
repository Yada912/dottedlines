//! Plans: things a nation has decided on but not started. Each one collects
//! money and waits for its day, so nobody wins by clicking faster.

use crate::game::*;
use crate::grid::NONE;
use crate::merge::renumber;
use serde::{Deserialize, Serialize};

/// See `[plans]` in `data/rules.toml`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanRules {
    pub notice: u64,
    pub hold: u64,
    pub pace: f64,
    pub at_once: u32,
    pub ahead: usize,
    pub most: usize,
}

/// When a plan starts.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct When {
    /// Not before this day of the game.
    pub day: u64,
    /// The share of its price that has to be collected first. The treasury pays
    /// the rest at the start.
    pub share: f64,
}

impl Default for When {
    fn default() -> When {
        When { day: 0, share: 1.0 }
    }
}

/// Who made a plan.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum By {
    Player,
    /// The government, for one of its areas.
    Government(usize),
    /// The own plan of a province.
    Province,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Planned {
    pub id: u32,
    pub command: Command,
    pub text: String,
    /// The price now, and what has been collected.
    pub cost: f64,
    pub saved: f64,
    /// Where it will be, and the way of a road.
    pub cell: Option<u32>,
    pub path: Vec<u32>,
    /// The city that heads the province it belongs to.
    pub seat: Option<u32>,
    pub by: By,
    pub made: u64,
    pub when: When,
    pub paused: bool,
    /// Why it couldn't start when it was due.
    pub stuck: String,
    /// The building it works on, since places in a list can shift.
    building: Option<u32>,
}

/// What a command would do, and where.
pub struct Sketch {
    pub text: String,
    pub cost: f64,
    pub cell: Option<u32>,
    pub path: Vec<u32>,
    pub city: Option<u32>,
}

/// Commands for the same thing have the same key.
fn key(c: &Command) -> (u8, u32, u32) {
    match c {
        Command::Expand { target, .. } => (0, *target, 0),
        Command::FoundCity { cell, .. } => (1, *cell, 0),
        Command::Build {
            city, kind, cell, ..
        } => match cell {
            Some(cell) => (2, *cell, *kind as u32),
            None => (3, *city, *kind as u32),
        },
        Command::BuildRoad { from, to, .. } => (4, *from.min(to), *from.max(to)),
        Command::UpgradeRoad { id, .. } => (5, *id, 0),
        Command::Upgrade {
            city,
            slot,
            upgrade,
        } => (6 + *upgrade as u8, *city, *slot as u32),
        Command::Raise { city, .. } => (8, *city, 0),
        Command::Drill { units } => (9, units.first().copied().unwrap_or(0), 0),
        _ => (10, 0, 0),
    }
}

impl Game {
    /// What a command costs and does, or why it can't be planned.
    pub fn sketch(&self, nation: u8, command: &Command) -> Result<Sketch, String> {
        let name = |c: u32| self.cities[c as usize].name.as_str();
        let own = |c: u32| {
            let c = self.cities.get(c as usize).filter(|c| c.owner == nation);
            c.map(|_| ()).ok_or("That is not your city")
        };
        let plain = |text: String, cost: f64, cell: Option<u32>, city: Option<u32>| Sketch {
            text,
            cost,
            cell,
            path: Vec::new(),
            city,
        };
        Ok(match *command {
            Command::Expand { target, budget } => {
                let p = self.plan_expansion(nation, target, budget)?;
                let text = format!("Claim {} cells", p.cells.len());
                plain(text, p.cost, Some(target), None)
            }
            Command::FoundCity { cell, .. } => {
                // Free land may still be claimed by another plan.
                let claim = |p: &Planned| matches!(p.command, Command::Expand { .. });
                let claims = self.nations[nation as usize].queue.iter().any(claim);
                if !claims || !self.free_land(cell) {
                    self.can_found(nation, cell)?;
                }
                plain(
                    "New village".into(),
                    self.city_cost(nation),
                    Some(cell),
                    None,
                )
            }
            Command::Build {
                city, kind, cell, ..
            } => {
                own(city)?;
                let k = self.content.buildings.get(kind).ok_or("No such building")?;
                let site = self.building_site(nation, city, kind, cell)?;
                let text = format!("{} in {}", k.name, name(city));
                plain(text, k.cost, Some(site), Some(city))
            }
            Command::BuildRoad {
                from, to, level, ..
            } => {
                let (path, cost) = self.plan_road(nation, from, to, level)?;
                let road = &self.content.rules.road.levels[level as usize].name;
                let at = |cell: u32| self.cities.iter().find(|c| c.cell == cell);
                let text = match (at(from), at(to)) {
                    (Some(a), Some(b)) => format!("{road} from {} to {}", a.name, b.name),
                    _ => road.clone(),
                };
                Sketch {
                    text,
                    cost,
                    cell: Some(path[path.len() / 2]),
                    path,
                    city: None,
                }
            }
            Command::UpgradeRoad { id, to } => {
                let cost = self
                    .road_upgrade_to(id, to)
                    .ok_or("It is as good as it gets")?;
                let road = &self.content.rules.road.levels[to as usize].name;
                let track = self.tracks.iter().find(|t| t.id == id).map(|t| &t.path);
                let lane = self.lane(id);
                let text = match lane {
                    Some(l) => format!("{road} from {} to {}", name(l.a), name(l.b)),
                    None => road.clone(),
                };
                let path = track
                    .or(lane.map(|l| &l.path))
                    .ok_or("No such road")?
                    .clone();
                Sketch {
                    text,
                    cost,
                    cell: Some(path[path.len() / 2]),
                    path,
                    city: lane.map(|l| l.a),
                }
            }
            Command::Upgrade {
                city,
                slot,
                upgrade,
            } => {
                own(city)?;
                let b = self.cities[city as usize].buildings.get(slot);
                let b = b.ok_or("No such building")?;
                let k = &self.content.buildings[b.kind];
                let level = b.level(upgrade) + 1 + b.doing(upgrade).is_some() as u8;
                if level > k.max_level {
                    return Err("Already at the highest level".into());
                }
                let what = match upgrade {
                    Upgrade::Size => "size",
                    Upgrade::Facilities => "facilities",
                };
                let text = format!(
                    "{}'s {} to {what} {level}",
                    name(city),
                    k.name.to_lowercase()
                );
                let (cost, _) = self.upgrade_cost(b.kind, level, upgrade);
                plain(text, cost, Some(b.cell), Some(city))
            }
            Command::Raise {
                city,
                kind,
                cell,
                full,
                ..
            } => {
                own(city)?;
                self.can_raise(nation, city, kind, cell)?;
                let d = &self.science(nation).designs[kind];
                let k = self.standard(nation, kind);
                let wing = full as u8 as f64 * self.wing_price(nation, d.kind);
                let base = self.cities[city as usize].building(k.from).map(|b| b.cell);
                let text = format!("{} in {}", d.name, name(city));
                plain(text, k.cost + wing, cell.or(base), Some(city))
            }
            Command::RaiseDivision { city, preset } => {
                own(city)?;
                self.can_raise_division(nation, city, preset)?;
                let p = &self.nations[nation as usize].presets[preset];
                let cost = self.preset_cost(nation, p, 1).0;
                let cell = self.cities[city as usize].cell;
                let text = format!("{} in {}", p.name, name(city));
                plain(text, cost, Some(cell), Some(city))
            }
            Command::Drill { ref units } => {
                let ready = units.iter().filter_map(|&u| self.unit(u));
                let ready = ready.filter(|u| u.owner == nation);
                let cost = ready
                    .clone()
                    .filter_map(|u| self.drill_cost(u))
                    .map(|c| c.0);
                let first = ready.clone().next().ok_or("Select a unit first")?;
                let text = format!("Training for {}", first.name);
                plain(text, cost.sum(), Some(first.cell), None)
            }
            Command::Paint { city, ref cells } => {
                own(city)?;
                let text = format!("{} cells for the province of {}", cells.len(), name(city));
                plain(text, 0.0, cells.first().copied(), Some(city))
            }
            Command::ResetProvince { city } => {
                own(city)?;
                let text = format!("Automatic borders for {}", name(city));
                plain(text, 0.0, Some(self.cities[city as usize].cell), Some(city))
            }
            Command::ShareProvince { city, with } => {
                own(city)?;
                own(with)?;
                let text = format!("{} joins the province of {}", name(city), name(with));
                plain(text, 0.0, Some(self.cities[city as usize].cell), Some(with))
            }
            Command::SplitProvince { city } => {
                own(city)?;
                let text = format!("A province of its own for {}", name(city));
                plain(text, 0.0, Some(self.cities[city as usize].cell), Some(city))
            }
            _ => return Err("That happens at once and can't be planned".into()),
        })
    }

    /// Puts a command in the queue of a nation. Returns the id of the plan.
    fn put_plan(
        &mut self,
        nation: u8,
        command: Command,
        when: When,
        by: By,
    ) -> Result<u32, String> {
        let s = self.sketch(nation, &command)?;
        let building = match command {
            Command::Upgrade { city, slot, .. } => {
                Some(self.cities[city as usize].buildings[slot].id)
            }
            _ => None,
        };
        let seat = s.city.map(|c| self.cities[c as usize].seat);
        let id = self.new_id();
        let made = self.day();
        self.nations[nation as usize].queue.push(Planned {
            id,
            command,
            text: s.text,
            cost: s.cost,
            saved: 0.0,
            cell: s.cell,
            path: s.path,
            seat,
            by,
            made,
            when,
            paused: false,
            stuck: String::new(),
            building,
        });
        Ok(id)
    }

    /// The player's own plan.
    pub(crate) fn add_plan(&mut self, nation: u8, command: Command, when: When) -> Done {
        if !when.share.is_finite() {
            return Err("That is not a number".into());
        }
        let n = &self.nations[nation as usize];
        if n.queue.iter().filter(|p| p.by == By::Player).count() >= self.content.rules.plans.most {
            return Err("There are too many plans already".into());
        }
        let share = when.share.clamp(0.0, 1.0);
        let when = When { share, ..when };
        self.put_plan(nation, command, when, By::Player)?;
        Ok(())
    }

    pub(crate) fn has_plan(&self, nation: u8, command: &Command) -> bool {
        let same = |p: &Planned| key(&p.command) == key(command);
        self.nations[nation as usize].queue.iter().any(same)
    }

    /// A plan of the government or a province with `paid` put aside for it. It
    /// starts after a few days of notice.
    pub(crate) fn intend(&mut self, nation: u8, command: Command, by: By, paid: f64) -> bool {
        if self.has_plan(nation, &command) {
            return false;
        }
        let day = self.day() + self.content.rules.plans.notice;
        let when = When { day, share: 1.0 };
        if self.put_plan(nation, command, when, by).is_err() {
            return false;
        }
        let n = &mut self.nations[nation as usize];
        let p = n.queue.last_mut().expect("just added");
        p.saved = paid.min(p.cost).max(0.0);
        n.money -= p.saved;
        true
    }

    fn plan_at(&self, nation: u8, id: u32) -> Result<usize, String> {
        let queue = &self.nations[nation as usize].queue;
        let at = queue.iter().position(|p| p.id == id);
        at.ok_or_else(|| "No such plan".into())
    }

    pub(crate) fn change_plan(&mut self, nation: u8, id: u32, when: When, paused: bool) -> Done {
        let i = self.plan_at(nation, id)?;
        if !when.share.is_finite() {
            return Err("That is not a number".into());
        }
        let p = &mut self.nations[nation as usize].queue[i];
        let share = when.share.clamp(0.0, 1.0);
        (p.when, p.paused) = (When { share, ..when }, paused);
        Ok(())
    }

    pub(crate) fn move_plan(&mut self, nation: u8, id: u32, to: usize) -> Done {
        let i = self.plan_at(nation, id)?;
        let queue = &mut self.nations[nation as usize].queue;
        let p = queue.remove(i);
        queue.insert(to.min(queue.len()), p);
        Ok(())
    }

    /// Forgets a plan and gives its money back.
    pub(crate) fn drop_plan(&mut self, nation: u8, id: u32) -> Done {
        let i = self.plan_at(nation, id)?;
        let n = &mut self.nations[nation as usize];
        let p = n.queue.remove(i);
        n.money += p.saved;
        Ok(())
    }

    /// Starts a plan with what has been saved and the treasury.
    pub(crate) fn start_plan(&mut self, nation: u8, id: u32) -> Done {
        let i = self.plan_at(nation, id)?;
        self.refresh_plan(nation, i)?;
        let p = &self.nations[nation as usize].queue[i];
        let mut command = p.command.clone();
        if let Command::Expand { budget, .. } = &mut command {
            *budget = budget.max(p.cost);
        }
        let n = &mut self.nations[nation as usize];
        let saved = std::mem::take(&mut n.queue[i].saved);
        n.money += saved;
        // Out of the queue first, so that it doesn't count itself.
        let p = n.queue.remove(i);
        let done = self.apply(nation, command);
        if done.is_err() {
            let n = &mut self.nations[nation as usize];
            n.money -= saved;
            n.queue.insert(i, Planned { saved, ..p });
        }
        done
    }

    /// Prices and levels change while a plan waits.
    fn refresh_plan(&mut self, nation: u8, i: usize) -> Done {
        let p = &self.nations[nation as usize].queue[i];
        let mut command = p.command.clone();
        if let (Command::Upgrade { city, slot, .. }, Some(id)) = (&mut command, p.building) {
            let at = self.find_building(id).ok_or("It isn't there any more")?;
            (*city, *slot) = at;
        }
        let s = self.sketch(nation, &command)?;
        let p = &mut self.nations[nation as usize].queue[i];
        (p.command, p.text, p.cost, p.path) = (command, s.text, s.cost, s.path);
        Ok(())
    }

    /// Money that waits in plans.
    pub fn in_plans(&self, nation: u8) -> f64 {
        let queue = &self.nations[nation as usize].queue;
        queue.iter().map(|p| p.saved).sum()
    }

    /// Runs once a day: collects money and starts what is due.
    pub(crate) fn run_plans(&mut self) {
        let today = self.day();
        let pace = self.content.rules.plans.pace;
        for me in 0..self.nations.len() as u8 {
            let count = self.nations[me as usize].queue.len();
            if count == 0 {
                continue;
            }
            let mut wrong = vec![None; count];
            for (i, w) in wrong.iter_mut().enumerate() {
                *w = self.refresh_plan(me, i).err();
            }
            let n = &mut self.nations[me as usize];
            let at_once = n.at_once.max(1);
            let share = n.money.max(0.0) * pace / at_once as f64;
            let mut going = 0;
            for (p, wrong) in n.queue.iter_mut().zip(wrong) {
                p.stuck = wrong.unwrap_or_default();
                let left = p.cost - p.saved;
                if left < 0.0 {
                    // It got cheaper.
                    n.money -= left;
                    p.saved = p.cost;
                }
                // The government fills its own plans.
                if p.by != By::Player || p.paused || left <= 0.0 || !p.stuck.is_empty() {
                    continue;
                }
                if going == at_once {
                    continue;
                }
                going += 1;
                let days = p.when.day.saturating_sub(today) as f64 + 1.0;
                // Small rests are paid at once.
                let some = (left / days).min(share.max(50.0)).min(n.money).max(0.0);
                p.saved += some;
                n.money -= some;
            }
            let due = |p: &&Planned| {
                let enough = p.saved >= p.cost * p.when.share - 0.01;
                !p.paused && p.stuck.is_empty() && today >= p.when.day && enough
            };
            let due: Vec<u32> = n.queue.iter().filter(due).map(|p| p.id).collect();
            for id in due {
                let before = self.nations[me as usize].queue.iter().find(|p| p.id == id);
                let Some(before) = before.cloned() else {
                    continue;
                };
                match self.start_plan(me, id) {
                    Ok(()) => {
                        if let By::Government(_) = before.by {
                            self.log(me, format!("Started: {}", before.text));
                        }
                        if before.by == By::Player {
                            let cell = before.cell.unwrap_or(NONE);
                            self.tell(me, Tone::Good, cell, format!("Started: {}", before.text));
                        }
                    }
                    Err(e) => {
                        if let Ok(i) = self.plan_at(me, id) {
                            self.nations[me as usize].queue[i].stuck = e;
                        }
                    }
                }
            }
            // Nobody but the player waits for a plan that can't happen.
            let hopeless = |p: &&Planned| p.by != By::Player && !p.stuck.is_empty();
            let queue = &self.nations[me as usize].queue;
            let gone: Vec<u32> = queue.iter().filter(hopeless).map(|p| p.id).collect();
            for id in gone {
                let _ = self.drop_plan(me, id);
            }
        }
    }

    /// The nation that has planned something on free land. Others keep off it
    /// for a while.
    pub fn reserved(&self, nation: u8, cell: u32) -> Option<u8> {
        if self.owner.get(cell as usize) != Some(&NOBODY) {
            return None;
        }
        let since = self.day().saturating_sub(self.content.rules.plans.hold);
        (0..self.nations.len() as u8)
            .filter(|&n| n != nation)
            .find(|&n| {
                let mut queue = self.nations[n as usize].queue.iter();
                let here = queue.any(|p| p.cell == Some(cell) && p.made >= since);
                here && !self.at_war(n, nation)
            })
    }

    /// All land that others have reserved from this nation.
    pub(crate) fn reserved_cells(&self, nation: u8) -> Vec<u32> {
        let all = self.nations.iter().flat_map(|n| &n.queue);
        let cells = all.filter_map(|p| p.cell);
        cells
            .filter(|&c| self.reserved(nation, c).is_some())
            .collect()
    }

    /// After two cities became one.
    pub(crate) fn renumber_plans(&mut self, gone: u32, into: u32) {
        let to = |c: &mut u32| *c = renumber(*c, gone, into);
        for p in self.nations.iter_mut().flat_map(|n| &mut n.queue) {
            p.seat.iter_mut().for_each(to);
            match &mut p.command {
                Command::Build { city, .. }
                | Command::Upgrade { city, .. }
                | Command::Raise { city, .. }
                | Command::RaiseDivision { city, .. }
                | Command::Paint { city, .. }
                | Command::ResetProvince { city }
                | Command::SplitProvince { city } => to(city),
                Command::ShareProvince { city, with } => {
                    to(city);
                    to(with);
                }
                _ => {}
            }
        }
    }
}
