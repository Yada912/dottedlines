//! Provinces: which cities share one, and plans that run them.

use crate::content::{Mode, Role};
use crate::game::*;
use crate::grid::NONE;
use crate::plans::By;
use serde::{Deserialize, Serialize};

/// When a province enlarges its buildings by itself.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
pub enum Growth {
    #[default]
    Off,
    /// Only what has become too small.
    Need,
    /// Everything, up to this level.
    Level(u8),
}

/// What a province does without being asked.
#[derive(Clone, Copy, PartialEq, Default, Debug, Serialize, Deserialize)]
pub struct Plan {
    /// Mines, rigs and the roads to them.
    pub harvest: bool,
    pub expand: bool,
    /// How many cells it wants when it expands.
    pub cells: u32,
    pub upgrade: Growth,
    /// Money a month for all of it.
    pub budget: f64,
    /// The government leaves it alone.
    pub by_hand: bool,
    /// How much it matters to the government, against the others: -1 to 1.
    pub push: f64,
    /// What it puts first, how far it goes its own way in that, 0 to 1, and
    /// whether someone chose it.
    pub focus: Option<usize>,
    pub lean: f64,
    pub chosen: bool,
    /// Its own rules for defence, if it has some.
    pub defence: Option<crate::policy::Defence>,
    /// The area of operations it is in, by its id.
    pub area: u32,
}

impl Plan {
    pub fn active(&self) -> bool {
        self.harvest || self.expand || self.upgrade != Growth::Off
    }

    /// `push` as a factor, from a third to three times.
    pub fn push(&self) -> f64 {
        libm::pow(3.0, self.push.clamp(-1.0, 1.0))
    }
}

/// Something worth doing: the command, its price, and words for it.
pub(crate) type Step = (Command, f64, String);

impl Game {
    /// The city that heads the province a cell is in.
    pub fn seat_of(&self, cell: u32) -> Option<u32> {
        let city = self.cities.get(self.province[cell as usize] as usize)?;
        Some(city.seat)
    }

    /// The cities of a province, its seat first.
    pub fn province_cities(&self, seat: u32) -> Vec<u32> {
        let rest = (0..self.cities.len() as u32)
            .filter(|&c| c != seat && self.cities[c as usize].seat == seat);
        std::iter::once(seat).chain(rest).collect()
    }

    pub fn province_size(&self, seat: u32) -> u32 {
        let size = |c: u32| self.cities[c as usize].cells;
        self.province_cities(seat).into_iter().map(size).sum()
    }

    /// Whether a city may join the province of another.
    pub fn can_share(&self, city: u32, with: u32) -> Done {
        let r = &self.content.rules.province;
        let (Some(a), Some(b)) = (
            self.cities.get(city as usize),
            self.cities.get(with as usize),
        ) else {
            return Err("No such city".into());
        };
        if a.owner != b.owner {
            return Err("Both cities must be yours".into());
        }
        if a.seat == b.seat {
            return Err("They share a province already".into());
        }
        let km = self.km_between(a.pos, b.pos);
        if km > r.share_km {
            return Err(format!(
                "{km:.0} km apart, and {:.0} km is the limit",
                r.share_km
            ));
        }
        let count = self.province_cities(a.seat).len() + self.province_cities(b.seat).len();
        if count > r.cities as usize {
            return Err(format!("A province holds {} cities at most", r.cities));
        }
        Ok(())
    }

    pub(crate) fn share_province(&mut self, nation: u8, city: u32, with: u32) -> Done {
        self.own_city(nation, city)?;
        self.can_share(city, with)?;
        let to = self.cities[with as usize].seat;
        for c in self.province_cities(self.cities[city as usize].seat) {
            self.cities[c as usize].seat = to;
        }
        self.land_version += 1;
        Ok(())
    }

    pub(crate) fn split_province(&mut self, nation: u8, city: u32) -> Done {
        self.own_city(nation, city)?;
        if self.province_cities(self.cities[city as usize].seat).len() < 2 {
            return Err("There is only one city in this province".into());
        }
        self.leave_province(city);
        Ok(())
    }

    /// Makes a city the seat of its own province. The others stay together.
    pub(crate) fn leave_province(&mut self, city: u32) {
        let seat = self.cities[city as usize].seat;
        let rest = self.province_cities(seat);
        let mut rest = rest.into_iter().filter(|&c| c != city);
        let plan = self.cities[seat as usize].plan;
        if seat != city {
            let cells = self.cities[city as usize].cells;
            let c = &mut self.cities[city as usize];
            c.seat = city;
            c.plan = Plan {
                cells: cells.max(plan.cells / 2),
                ..plan
            };
        } else if let Some(next) = rest.next() {
            self.cities[next as usize].plan = plan;
            for c in std::iter::once(next).chain(rest) {
                self.cities[c as usize].seat = next;
            }
        }
        self.land_version += 1;
    }

    pub(crate) fn set_plan(&mut self, nation: u8, city: u32, plan: Plan) -> Done {
        let seat = self.own_city(nation, city)?.seat;
        let bad = [plan.budget, plan.push, plan.lean];
        if bad.iter().any(|v| !v.is_finite()) {
            return Err("That is not a number".into());
        }
        let c = &mut self.cities[seat as usize];
        c.plan = Plan {
            budget: plan.budget.max(0.0),
            lean: plan.lean.clamp(0.0, 1.0),
            ..plan
        };
        c.doing.clear();
        Ok(())
    }

    /// Money the province can still spend. What it did not use is saved up, for
    /// a few months.
    pub fn plan_purse(&self, seat: u32) -> f64 {
        let c = &self.cities[seat as usize];
        c.plan.budget - c.spent
    }

    pub(crate) fn run_provinces(&mut self) {
        let month = self.day().is_multiple_of(30);
        let saved = self.content.rules.province.save_months;
        for seat in 0..self.cities.len() as u32 {
            let c = &mut self.cities[seat as usize];
            if month {
                c.spent = (c.spent - c.plan.budget).max(-c.plan.budget * saved);
            }
            let n = &self.nations[c.owner as usize];
            if c.seat != seat || !c.plan.active() || n.fallen {
                continue;
            }
            // Not all on the same day.
            if (self.day() + seat as u64).is_multiple_of(2) {
                self.run_province(seat);
            }
        }
    }

    fn run_province(&mut self, seat: u32) {
        let c = &self.cities[seat as usize];
        let (nation, plan) = (c.owner, c.plan);
        let n = &self.nations[nation as usize];
        // A month of losses stays in the treasury.
        let spare = n.money + n.last_month.running().min(0.0);
        let purse = self.plan_purse(seat);
        let most = plan.budget * (1.0 + self.content.rules.province.save_months);
        let mut doing = String::new();
        // New land gets a share early each month. Otherwise saving for a building
        // would hold it up for long.
        let land_first = self.day() % 30 < 4;
        let order = if land_first { [2, 0, 1] } else { [0, 1, 2] };
        for part in order {
            let step = match part {
                0 if plan.harvest => self.next_harvest(nation, seat),
                1 => self.next_upgrade(nation, seat, plan),
                2 if plan.expand => {
                    let share = if land_first { 0.4 * plan.budget } else { purse };
                    self.next_claim(nation, seat, plan, purse.min(spare).min(share))
                }
                _ => None,
            };
            let Some((command, cost, text)) = step else {
                continue;
            };
            if cost > most {
                doing = format!("{text} costs ${cost:.0}, too much for this budget");
                continue;
            }
            if cost > purse {
                doing = format!("Saving ${cost:.0}: {}", lower(&text));
                break;
            }
            if cost > spare {
                doing = format!("The treasury can't pay ${cost:.0}: {}", lower(&text));
                break;
            }
            if self.has_plan(nation, &command) {
                continue;
            }
            let before = self.nations[nation as usize].money;
            if self.intend(nation, command, By::Province, cost) {
                let paid = before - self.nations[nation as usize].money;
                self.nations[nation as usize]
                    .queue
                    .last_mut()
                    .expect("just added")
                    .seat = Some(seat);
                self.cities[seat as usize].spent += paid;
                doing = text;
                break;
            }
        }
        if !doing.is_empty() {
            self.cities[seat as usize].doing = doing;
        } else if !self.province_busy(seat) {
            self.cities[seat as usize].doing = "Nothing to do right now".into();
        }
    }

    fn province_busy(&self, seat: u32) -> bool {
        let nation = self.cities[seat as usize].owner;
        self.fronts.iter().any(|f| f.nation == nation)
            || self
                .province_cities(seat)
                .iter()
                .flat_map(|&c| &self.cities[c as usize].buildings)
                .any(|b| !b.work.is_empty())
    }

    pub(crate) fn next_harvest(&self, nation: u8, seat: u32) -> Option<Step> {
        if let Some(road) = self.next_mine_road(nation, seat) {
            return Some(road);
        }
        let cities = self.province_cities(seat);
        // Without a port there is nobody to sell to.
        let plan = &self.cities[seat as usize].plan;
        if (plan.upgrade != Growth::Off || !plan.active())
            && let Some(port) = cities.iter().find_map(|&c| self.wants_port(c))
        {
            return Some(port);
        }
        // One new mine at a time.
        let digging = |b: &Building| b.size == 0 && self.content.buildings[b.kind].harvest > 0.0;
        let all = |&c: &u32| self.cities[c as usize].buildings.iter().any(digging);
        if cities.iter().any(all) {
            return None;
        }
        cities
            .into_iter()
            .find_map(|c| self.pick_deposit(nation, c))
    }

    /// A road to a mine that has none, or a better one to a mine that grew.
    pub(crate) fn next_mine_road(&self, nation: u8, seat: u32) -> Option<Step> {
        for city in self.province_cities(seat) {
            let c = &self.cities[city as usize];
            for b in &c.buildings {
                let k = &self.content.buildings[b.kind];
                if k.harvest <= 0.0 || b.size == 0 || self.world.is_water(b.cell) {
                    continue;
                }
                let name = &self.content.goods[self.world.deposit[b.cell as usize] as usize].name;
                let ends = |p: &[u32]| p.first() == Some(&b.cell) || p.last() == Some(&b.cell);
                let track = self.tracks.iter().find(|t| ends(&t.path));
                let have = self.road_at(b.cell).is_some();
                let Some(track) = track else {
                    let plan = self.plan_road(nation, c.cell, b.cell, 0);
                    if !have && let Ok((_, cost)) = plan {
                        let road = Command::BuildRoad {
                            from: c.cell,
                            to: b.cell,
                            ends: [Some(c.pos), Some(b.pos)],
                            level: 0,
                        };
                        let text = format!("Road to the {} mine", name.to_lowercase());
                        return Some((road, cost, text));
                    }
                    continue;
                };
                let wanted = b.size / 2;
                if track.built >= 1.0
                    && track.rise.is_none()
                    && track.level < wanted
                    && let Some((level, cost)) = self.road_upgrade(track.id)
                {
                    let levels = &self.content.rules.road.levels;
                    let text = format!(
                        "{} to the {} mine",
                        levels[level as usize].name,
                        name.to_lowercase()
                    );
                    return Some((
                        Command::UpgradeRoad {
                            id: track.id,
                            to: level,
                        },
                        cost,
                        text,
                    ));
                }
            }
        }
        None
    }

    /// A mine or rig on the deposit that pays best for how far it is. Goods that
    /// fill the city's storage are left in the ground.
    pub(crate) fn pick_deposit(&self, me: u8, city: u32) -> Option<Step> {
        let c = &self.cities[city as usize];
        let r = &self.content.rules.province;
        let full = r.full * c.storage(&self.content);
        let good = |x: u32| self.world.deposit[x as usize] as usize;
        let worth = |x: u32| {
            let g = &self.content.goods[good(x)];
            let amount = g.deposit.as_ref().map_or(0.0, |d| d.amount);
            let far = self.world.grid.dist(c.cell, x) as f64;
            self.price(c, good(x)) * amount / (r.stay_close + far)
        };
        let kinds = &self.content.buildings;
        let digs: Vec<usize> = (0..kinds.len())
            .filter(|&k| kinds[k].harvest > 0.0)
            .collect();
        let (cell, kind) = (0..self.owner.len() as u32)
            .filter(|&x| good(x) != 255 && c.stock[good(x)] < full)
            .filter(|&x| self.province[x as usize] == city || self.world.is_water(x))
            .filter_map(|x| {
                let fits = |&&k: &&usize| self.building_site(me, city, k, Some(x)).is_ok();
                Some((x, *digs.iter().find(fits)?))
            })
            .max_by(|a, b| worth(a.0).total_cmp(&worth(b.0)))?;
        let good = &self.content.goods[good(cell)].name;
        let build = Command::Build {
            city,
            kind,
            cell: Some(cell),
            at: None,
        };
        let (cost, _) = self.upgrade_cost(kind, 1, Upgrade::Size);
        let text = format!("{} for {}", kinds[kind].name, good.to_lowercase());
        Some((build, cost, text))
    }

    /// A port a city could use, on water close to it.
    pub(crate) fn wants_port(&self, city: u32) -> Option<Step> {
        let port = self.content.building(Role::Port);
        let k = &self.content.buildings[port];
        let c = &self.cities[city as usize];
        if c.building(port).is_some() {
            return None;
        }
        let h = self.best_harbour(city, k.water)?;
        (self.world.grid.dist(h, c.cell) < 9.0).then(|| self.new_building(city, port))
    }

    /// Industry goes where its inputs are, or where ships can bring them.
    pub(crate) fn wants_industry(&self, city: u32) -> Option<Step> {
        let c = &self.cities[city as usize];
        let kind = (0..self.content.buildings.len()).find(|&k| {
            let b = &self.content.buildings[k];
            b.role == Role::Industry
                && c.building(k).is_none()
                && (c.port(&self.content).is_some()
                    || b.inputs.iter().any(|&(g, r)| c.yields[g] > r * 0.6))
        })?;
        Some(self.new_building(city, kind))
    }

    pub(crate) fn new_building(&self, city: u32, kind: usize) -> Step {
        let build = Command::Build {
            city,
            kind,
            cell: None,
            at: None,
        };
        let (cost, _) = self.upgrade_cost(kind, 1, Upgrade::Size);
        let c = &self.cities[city as usize].name;
        let text = format!("{} in {c}", self.content.buildings[kind].name);
        (build, cost, text)
    }

    /// A better road between cities that have grown.
    pub(crate) fn next_road(&self, seat: u32) -> Option<Step> {
        let levels = &self.content.rules.road.levels;
        let ours = |c: u32| self.cities[c as usize].seat == seat;
        self.lanes
            .iter()
            .filter(|l| l.mode == Mode::Road && l.built >= 1.0 && l.rise.is_none())
            .filter(|l| ours(l.a) || ours(l.b))
            .filter_map(|l| {
                let (level, cost) = self.worth_upgrade(l)?;
                let name = &levels[level as usize].name;
                let [a, b] = [l.a, l.b].map(|c| &self.cities[c as usize].name);
                let text = format!("{name} from {a} to {b}");
                Some((
                    Command::UpgradeRoad {
                        id: l.id,
                        to: level,
                    },
                    cost,
                    text,
                ))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    fn next_upgrade(&self, nation: u8, seat: u32, plan: Plan) -> Option<Step> {
        if plan.upgrade == Growth::Off {
            return None;
        }
        debug_assert_eq!(self.cities[seat as usize].owner, nation);
        let cities = self.province_cities(seat);
        let missing = |&c: &u32| {
            let port = self.wants_port(c).or_else(|| self.wants_industry(c));
            let port = port.or_else(|| self.wants_airport(c));
            port.or_else(|| self.wants_lab(c))
        };
        let best = self.best_upgrade(seat, plan, |_| true);
        // Low levels are cheap, so they come before new buildings only once.
        match best {
            Some((level, step)) if level <= 2 => Some(step),
            best => cities
                .iter()
                .find_map(missing)
                .or_else(|| self.next_road(seat))
                .or(best.map(|b| b.1)),
        }
    }

    /// The upgrade to the lowest level among some of a province's buildings.
    pub(crate) fn best_upgrade(
        &self,
        seat: u32,
        plan: Plan,
        of: impl Fn(&crate::content::BuildingKind) -> bool,
    ) -> Option<(u8, Step)> {
        let mut best: Option<(u8, Step)> = None;
        for city in self.province_cities(seat) {
            let c = &self.cities[city as usize];
            for (slot, b) in c.buildings.iter().enumerate() {
                let k = &self.content.buildings[b.kind];
                if b.size == 0 || b.firm.is_some() || !of(k) {
                    continue;
                }
                let free = |up| b.doing(up).is_none();
                let upgrade = match plan.upgrade {
                    Growth::Off => None,
                    Growth::Need => self.need(city, b),
                    Growth::Level(l) if b.size < l.min(k.max_level) && free(Upgrade::Size) => {
                        Some(Upgrade::Size)
                    }
                    Growth::Level(l)
                        if b.facilities < l.min(k.max_level) && free(Upgrade::Facilities) =>
                    {
                        Some(Upgrade::Facilities)
                    }
                    Growth::Level(_) => None,
                };
                let Some(upgrade) = upgrade else { continue };
                let (level, verb) = match upgrade {
                    Upgrade::Size => (b.size + 1, "size"),
                    Upgrade::Facilities => (b.facilities + 1, "facilities"),
                };
                if level > k.max_level || best.as_ref().is_some_and(|x| x.0 <= level) {
                    continue;
                }
                let (cost, _) = self.upgrade_cost(b.kind, level, upgrade);
                let command = Command::Upgrade {
                    city,
                    slot,
                    upgrade,
                };
                let text = format!("{}'s {} to {verb} {level}", c.name, k.name.to_lowercase());
                best = Some((level, (command, cost, text)));
            }
        }
        best
    }

    /// Whether a building has become too small or too plain for its city.
    pub(crate) fn need(&self, city: u32, b: &Building) -> Option<Upgrade> {
        let r = &self.content.rules.province;
        let c = &self.cities[city as usize];
        let k = &self.content.buildings[b.kind];
        let dear = |g: usize| self.price(c, g) > r.dear * self.content.goods[g].price;
        let bigger = match k.role {
            Role::Center => c.population > r.crowded * c.housing(&self.content),
            Role::Port => {
                let full = r.full * c.storage(&self.content);
                b.size < c.buildings[0].size && c.stock.iter().any(|&s| s > full)
            }
            Role::Industry => {
                let fed = |&(g, rate): &(usize, f64)| c.stock[g] > 10.0 * rate * b.size as f64;
                k.outputs.iter().any(|&(g, _)| dear(g)) && k.inputs.iter().all(fed)
            }
            Role::Military => {
                let (room, used) = self.support(city, b.kind);
                used as f64 >= r.full * room as f64
            }
            Role::Outpost => {
                let good = self.world.deposit[b.cell as usize] as usize;
                k.harvest > 0.0 && dear(good)
            }
            Role::Research => b.size < c.buildings[0].size / 2,
            Role::Shops | Role::Bank => {
                b.size < c.buildings[0].size && c.population > k.customers * b.size as f64
            }
            Role::Government => c.ruled < 0.6 && b.size < c.buildings[0].size / 2,
            Role::Airport => {
                b.size < c.buildings[0].size && c.waiting > r.full * 12.0 * self.travellers(c)
            }
        };
        if bigger && b.size < k.max_level && b.doing(Upgrade::Size).is_none() {
            return Some(Upgrade::Size);
        }
        let plain = match k.role {
            Role::Center => c.happiness < r.unhappy,
            Role::Port | Role::Industry | Role::Airport | Role::Research => true,
            Role::Shops | Role::Bank => b.size > 1,
            Role::Government => c.ruled < 0.6,
            // Units wait in line there.
            Role::Military => {
                let line = self.jobs.iter().filter(|j| j.city == city);
                let here = line.filter(|j| self.content.units[j.kind].from == b.kind);
                here.count() as u32 > self.lines(b)
            }
            Role::Outpost => k.harvest > 0.0,
        };
        let free = b.doing(Upgrade::Facilities).is_none();
        (plain && free && b.facilities < b.size).then_some(Upgrade::Facilities)
    }

    /// Land next to the province that is worth the most to it.
    pub(crate) fn next_claim(&self, nation: u8, seat: u32, plan: Plan, purse: f64) -> Option<Step> {
        if self.province_size(seat) >= plan.cells || self.fronts.iter().any(|f| f.nation == nation)
        {
            return None;
        }
        let r = &self.content.rules.province;
        let grid = &self.world.grid;
        let home = self.cities[seat as usize].cell;
        let mut best: Option<(f64, u32)> = None;
        for c in 0..self.owner.len() as u32 {
            if !self.free_land(c)
                || !grid
                    .near(c)
                    .any(|n| n != NONE && self.seat_of(n) == Some(seat))
                || self.reserved(nation, c).is_some()
            {
                continue;
            }
            let score = self.site_score(c) + self.land_lean(nation, c)
                - r.stay_close * grid.dist(home, c) as f64;
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, c));
            }
        }
        let target = best?.1;
        let left = (plan.cells - self.province_size(seat)) as f64;
        let budget = (self.claim_cost(nation, target) * 1.2 * left).min(r.claim_step);
        // Too little for even one cell shows what it is saving for.
        let least = self.claim_cost(nation, target) * 1.01;
        let budget = budget.min(purse).max(least);
        let mut budget = budget;
        let mut plan = self.plan_expansion(nation, target, budget).ok()?;
        // Cheap land would take it past the size it wants.
        if plan.cells.len() as f64 > left {
            budget = (plan.cost * left / plan.cells.len() as f64).max(least);
            plan = self.plan_expansion(nation, target, budget).ok()?;
        }
        let text = match plan.cells.len() {
            1 => "Claiming a cell".to_owned(),
            n => format!("Claiming {n} cells"),
        };
        Some((Command::Expand { target, budget }, plan.cost, text))
    }
}

/// The text with a small first letter, for the middle of a sentence. Names of
/// cities keep theirs.
fn lower(text: &str) -> String {
    let first = text.split_whitespace().next().unwrap_or_default();
    if first.ends_with("'s") {
        return text.into();
    }
    let mut chars = text.chars();
    let head = chars.next().map(|c| c.to_ascii_lowercase());
    head.into_iter().chain(chars).collect()
}
