//! What cities make, use, build and pay.

use crate::content::{Need, Role, Stands};
use crate::game::*;
use crate::market::total;
use crate::taxes::Base;
use crate::tech::Bonus;
use crate::units::Host;
use glam::Vec3;
use std::collections::BTreeSet;

impl Game {
    /// What a unit of a good is worth in a city that holds `stock` of it. Empty
    /// shelves raise the base price by half and full ones cut it by almost half.
    pub fn price_at(&self, city: &City, good: usize, stock: f64) -> f64 {
        let r = stock.max(0.0) / city.target[good].max(1.0);
        self.content.goods[good].price * (0.55 + 0.95 / (1.0 + r * r))
    }
    pub fn price(&self, city: &City, good: usize) -> f64 {
        self.price_at(city, good, city.stock[good])
    }

    pub(crate) fn run_cities(&mut self) {
        for i in 0..self.cities.len() {
            let mut city = std::mem::replace(&mut self.cities[i], placeholder());
            self.run_city(&mut city);
            self.cities[i] = city;
        }
        for i in 0..self.vehicles.len() {
            let v = &self.vehicles[i];
            let cost = self.content.vehicles[v.kind].upkeep_per_year / DAYS_PER_YEAR;
            let (firm, owner) = (v.firm, v.owner);
            self.earn(firm, owner, -cost);
            if firm.is_none() {
                self.nations[owner as usize].this_month.upkeep -= cost;
            }
        }
        let per_cell = self.content.rules.land.upkeep_per_year / DAYS_PER_YEAR;
        for n in &mut self.nations {
            let cost = n.cells as f64 * per_cell;
            n.money -= cost;
            n.this_month.upkeep -= cost;
        }
    }

    fn run_city(&mut self, c: &mut City) {
        let (content, rules) = (&self.content, &self.content.rules.city);
        let rules_firms = &content.rules.firms;
        let storage = c.storage(content);
        // What each building's owner gets, or pays when below zero.
        let mut paid: Vec<(Option<u32>, f64)> = Vec::new();
        c.made.fill(0.0);
        c.used.fill(0.0);

        // The land feeds the city. Small towns can't work all of it.
        let worked = (c.population * rules.cells_per_1000 / c.cells.max(1) as f64).min(1.0);
        let science = self.science(c.owner);
        let effort = (0.6 + 0.4 * c.happiness) * science.bonus(Bonus::Farms);
        let sky = self.sky_effect(c.pos, |k| k.farms) as f64;
        for ((made, y), good) in c.made.iter_mut().zip(&c.yields).zip(&content.goods) {
            let sky = if good.need == Need::Food { sky } else { 1.0 };
            *made = y * worked * effort * sky;
        }
        for b in &c.buildings {
            let k = &content.buildings[b.kind];
            let good = self.world.deposit[b.cell as usize] as usize;
            if k.harvest > 0.0 && b.broken <= 0.0 && good < c.made.len() {
                let dug = self.output(b) * (1.0 + self.focus_gain(c, |f| f.mines));
                c.made[good] += dug;
                paid.push((b.firm, self.sales(c, b, &[(good, dug)])));
            }
        }
        for (stock, made) in c.stock.iter_mut().zip(&c.made) {
            *stock += made;
        }

        // Factories run as far as their inputs last.
        let mut wants = vec![0.0; content.goods.len()];
        let focus = 1.0 + self.focus_gain(c, |f| f.factories);
        for b in &c.buildings {
            let kind = &content.buildings[b.kind];
            if kind.outputs.is_empty() || b.size == 0 || b.broken > 0.0 {
                continue;
            }
            let lines = b.size as f64;
            // Better facilities make more from the same inputs.
            let skill = 1.0 + 0.15 * (b.facilities as f64 - 1.0);
            let own = if b.firm.is_some() {
                rules_firms.skill
            } else {
                1.0
            };
            let skill = skill * own * science.bonus(Bonus::Factories) * focus;
            let mut run = 1.0f64;
            for &(g, rate) in &kind.inputs {
                wants[g] += rate * lines;
                run = run.min(c.stock[g] / (rate * lines));
            }
            for &(g, rate) in &kind.inputs {
                c.stock[g] -= rate * lines * run;
                c.used[g] += rate * lines * run;
            }
            let rate = |r: &(usize, f64), by: f64| (r.0, r.1 * lines * run * by);
            let made = kind.outputs.iter().map(|r| rate(r, skill));
            let used = kind.inputs.iter().map(|r| rate(r, -1.0));
            let deal: Vec<(usize, f64)> = made.chain(used).collect();
            paid.push((b.firm, self.sales(c, b, &deal)));
            for &(g, rate) in &kind.outputs {
                c.stock[g] += rate * lines * run * skill;
                c.made[g] += rate * lines * run * skill;
            }
        }

        // People use goods.
        let (mut food, mut foods, mut comfort, mut comforts) = (0.0, 0.0, 0.0, 0.0);
        for (g, good) in content.goods.iter().enumerate() {
            // Food is always needed; the rest depends on what people can pay.
            let buys = match good.need {
                Need::Comfort => c.power,
                _ => 1.0,
            };
            let want = good.demand * c.population * buys;
            let got = want.min(c.stock[g]);
            c.stock[g] = (c.stock[g] - got).min(storage);
            c.used[g] += got;
            c.target[g] = 12.0 + want * 25.0 + wants[g] * 20.0;
            let met = if want > 0.0 { got / want } else { 1.0 };
            // Counting by value makes the dear goods matter most.
            let weight = good.demand * good.price;
            match good.need {
                Need::Food => (food, foods) = (food + met * weight, foods + weight),
                Need::Comfort => (comfort, comforts) = (comfort + met * weight, comforts + weight),
                Need::None => {}
            }
        }
        let met = |got: f64, of: f64| if of > 0.0 { got / of } else { 1.0 };
        c.food_met += (met(food, foods) - c.food_met) * 0.15;
        c.comfort_met += (met(comfort, comforts) - c.comfort_met) * 0.15;

        self.run_market(c);
        let crime = total(&self.crime_parts(c));
        c.crime += (crime.clamp(0.0, 1.0) - c.crime) * 0.04;
        let mood = total(&self.mood_parts(c));
        c.happiness += (mood.clamp(0.0, 1.0) - c.happiness) * 0.04;

        let growth = self.growth(c);
        c.population = (c.population * (1.0 + growth / 30.0)).max(1.0);

        if c.auto {
            let n = &self.nations[c.owner as usize];
            let rate = self.levy_on(Base::Wages).filter(|_| n.one_rate);
            if let Some(i) = rate {
                c.tax = (n.levies[i] * c.local).min(0.6);
            } else {
                let mood = self.purpose(c.owner).map_or(0.62, |a| a.mood);
                let mood = mood + 0.15 * (1.0 - c.local);
                c.tax += if c.happiness > mood { 0.001 } else { -0.001 };
                c.tax = c.tax.clamp(0.0, 0.45);
            }
            c.security += if c.crime > 0.08 { 0.004 } else { -0.004 };
            c.security = c.security.clamp(0.05, 0.9);
        }

        let taxes = self.tax_income(c);
        let guards = c.population * rules.security_cost * c.security;
        let mut upkeep = 0.0;
        for b in &c.buildings {
            let cost = self.upkeep(b);
            match b.firm {
                Some(_) => paid.push((b.firm, self.custom(c, b) - cost)),
                None => {
                    paid.push((None, self.custom(c, b)));
                    upkeep += cost;
                }
            }
        }
        let works: f64 = paid.iter().filter(|p| p.0.is_none()).map(|p| p.1).sum();
        let n = &mut self.nations[c.owner as usize];
        let taxes = if n.ai {
            taxes * content.rules.ai.levels[n.level].income
        } else {
            taxes
        };
        n.money += taxes + works - guards - upkeep;
        n.this_month.works += works;
        n.this_month.taxes += taxes;
        n.this_month.security -= guards;
        n.this_month.upkeep -= upkeep;
        for (firm, amount) in paid.into_iter().filter(|p| p.0.is_some()) {
            self.earn(firm, c.owner, amount);
        }
    }

    /// The share by which a city grows in a month.
    pub fn growth(&self, c: &City) -> f64 {
        let (content, rules) = (&self.content, &self.content.rules.city);
        let room = 1.0 - c.population / c.housing(content).max(1.0);
        if c.food_met < 0.75 {
            -0.05 * (1.0 - c.food_met)
        } else {
            let fed = (c.food_met - 0.75) * 4.0;
            let mood = ((c.happiness - 0.3) * 2.5).clamp(-1.0, 1.0);
            let roads = 1.0 + content.rules.road.web.growth * c.linked;
            let ruled = 1.0 + content.rules.govern.growth * c.ruled;
            let focus = 1.0 + self.focus_gain(c, |f| f.growth);
            let dues = 1.0 - self.dues_take(c, |l| l.growth).min(1.0);
            rules.growth_per_month * mood * fed * room.max(-0.3) * roads * ruled * focus * dues
        }
    }

    /// What people pay in a day.
    pub fn tax_income(&self, c: &City) -> f64 {
        let levies = self.content.rules.levy.iter().zip(&c.dues);
        let others = levies.filter(|l| *l.1 > 0.0);
        let others: f64 = others.map(|(l, r)| self.tax_base(c, l.on) * r).sum();
        self.tax_base(c, Base::Wages) * c.tax + others
    }

    /// What a building costs its owner each day.
    pub fn upkeep(&self, b: &Building) -> f64 {
        let levels = b.size as f64 + 0.5 * (b.facilities as f64 - 1.0).max(0.0);
        self.content.buildings[b.kind].upkeep_per_year * levels / DAYS_PER_YEAR
    }

    /// What a mine or rig digs up in a day. A road helps to carry it off.
    pub fn output(&self, b: &Building) -> f64 {
        let k = &self.content.buildings[b.kind];
        let good = self.world.deposit[b.cell as usize] as usize;
        let deposit = self
            .content
            .goods
            .get(good)
            .and_then(|g| g.deposit.as_ref());
        let skill = 1.0 + 0.15 * (b.facilities as f64 - 1.0);
        let road = 1.0 + self.road_at(b.cell).map_or(0.0, |r| r.haul);
        let owner = self.owner[b.cell as usize] as usize;
        let better = self
            .nations
            .get(owner)
            .map_or(1.0, |n| n.science.bonus(Bonus::Mines));
        let own = match b.firm {
            Some(_) => self.content.rules.firms.skill,
            None => 1.0,
        };
        let each = k.harvest * b.size as f64 * skill * road * better * own;
        deposit.map_or(0.0, |d| d.amount * each)
    }

    /// Price and days to raise a building to `level`.
    pub fn upgrade_cost(&self, kind: usize, level: u8, upgrade: Upgrade) -> (f64, f64) {
        let k = &self.content.buildings[kind];
        let l = level as f64;
        let share = match upgrade {
            Upgrade::Size => 1.0,
            Upgrade::Facilities => 0.6,
        };
        (
            k.cost * share * l * l.sqrt(),
            k.build_days * share * l.sqrt(),
        )
    }

    /// Whether a city may have this building, and on which cell it goes.
    /// Without a choice of `cell` the game picks the spot.
    pub fn building_site(
        &self,
        nation: u8,
        city: u32,
        kind: usize,
        cell: Option<u32>,
    ) -> Result<u32, String> {
        self.site_for(nation, city, kind, cell, false)
    }

    pub(crate) fn site_for(
        &self,
        nation: u8,
        city: u32,
        kind: usize,
        cell: Option<u32>,
        private: bool,
    ) -> Result<u32, String> {
        let c = self.cities.get(city as usize);
        let c = c
            .filter(|c| c.owner == nation)
            .ok_or("That is not your city")?;
        let k = self.content.buildings.get(kind).ok_or("No such building")?;
        self.need_tech(nation, k.tech)?;
        let name = k.name.to_lowercase();
        let one = capital(&a(&name));
        if k.role == Role::Outpost {
            return self.outpost_site(city, kind, cell.unwrap_or(c.cell));
        }
        if k.nationwide && self.nations[nation as usize].capital != city {
            return Err(format!("{one} only works in the capital"));
        }
        // A company may work beside the state, but only one of each.
        let both = matches!(
            k.role,
            Role::Industry | Role::Research | Role::Shops | Role::Bank
        );
        let same = |b: &Building| b.kind == kind && (!both || b.firm.is_some() == private);
        if c.buildings.iter().any(same) {
            return Err(format!("{} already has {}", c.name, a(&name)));
        }
        if k.water == 0 {
            let cell = cell.unwrap_or(c.cell);
            self.valid(cell)?;
            if !self.in_province(city, cell) || self.world.is_water(cell) {
                return Err(format!("{one} stands on land in this city's province"));
            }
            return Ok(cell);
        }
        let Some(cell) = cell else {
            return self
                .best_harbour(city, k.water)
                .ok_or_else(|| format!("{} has no open water for {}", c.name, a(&name)));
        };
        self.valid(cell)?;
        if !self.in_province(city, cell) || !self.world.is_coast(cell) {
            return Err(format!("{one} needs a coast in this city's province"));
        }
        if !self.is_harbour(city, cell, k.water) {
            return Err(format!("There is no room for {} here", a(&name)));
        }
        Ok(cell)
    }

    fn in_province(&self, city: u32, cell: u32) -> bool {
        self.seat_of(cell) == Some(self.cities[city as usize].seat)
    }

    /// Whether an outpost may stand on a cell.
    fn outpost_site(&self, city: u32, kind: usize, cell: u32) -> Result<u32, String> {
        self.valid(cell)?;
        let c = &self.cities[city as usize];
        let k = &self.content.buildings[kind];
        let name = k.name.to_lowercase();
        let one = capital(&a(&name));
        let o = self.owner[cell as usize];
        let far = self.km_between(c.pos, self.world.grid.pos[cell as usize]);
        let limit = |km: f32| {
            if far > km {
                Err(format!(
                    "{:.0} km from {}, and {km:.0} km is the limit",
                    far, c.name
                ))
            } else {
                Ok(())
            }
        };
        let wet = self.world.is_water(cell);
        match k.stands {
            Stands::Sea if !wet => return Err(format!("{one} stands at sea")),
            Stands::Sea => limit(self.content.rules.outposts.sea_km)?,
            _ if wet => return Err(format!("{one} stands on land")),
            Stands::Land if o != c.owner => {
                return Err(format!("{one} needs land you own"));
            }
            Stands::Abroad if o != c.owner && o != NOBODY => {
                let n = &self.nations[o as usize].name;
                return Err(format!("This belongs to {n}"));
            }
            Stands::Abroad if o == NOBODY => limit(self.content.rules.outposts.abroad_km)?,
            _ => {}
        }
        if k.harvest > 0.0 && self.world.deposit[cell as usize] == 255 {
            return Err(format!("{one} needs a deposit, marked by a diamond"));
        }
        let mut there = self.cities.iter().flat_map(|c| &c.buildings);
        let same = |b: &Building| {
            let other = &self.content.buildings[b.kind];
            b.cell == cell && (b.kind == kind || (k.harvest > 0.0 && other.harvest > 0.0))
        };
        if there.any(same) {
            return Err(format!("There is already {} here", a(&name)));
        }
        Ok(cell)
    }

    /// The city that looks after a place: the one whose province it is, or else
    /// the nation's nearest.
    pub fn keeper(&self, nation: u8, cell: u32) -> Option<u32> {
        let own = |c: &u32| {
            let city = self.cities.get(*c as usize);
            city.is_some_and(|c| c.owner == nation)
        };
        let p = self.province[cell as usize];
        Some(p).filter(own).or_else(|| {
            let pos = self.world.grid.pos[cell as usize];
            let far = |c: &u32| self.km_between(self.cities[*c as usize].pos, pos);
            (0..self.cities.len() as u32)
                .filter(own)
                .min_by(|a, b| far(a).total_cmp(&far(b)))
        })
    }

    /// An outpost by its id: its city and its place in the city's list.
    pub fn find_building(&self, id: u32) -> Option<(u32, usize)> {
        self.cities.iter().enumerate().find_map(|(i, c)| {
            let slot = c.buildings.iter().position(|b| b.id == id)?;
            Some((i as u32, slot))
        })
    }

    pub fn building_by_id(&self, id: u32) -> Option<&Building> {
        let (c, slot) = self.find_building(id)?;
        Some(&self.cities[c as usize].buildings[slot])
    }

    /// Puts up a finished building, for scenarios and tests.
    pub fn add_building(&mut self, city: u32, kind: usize, cell: u32, size: u8, facilities: u8) {
        let id = self.new_id();
        let pos = match self.content.buildings[kind].water {
            0 => self.place_at(cell),
            _ => self.quay(cell),
        };
        self.cities[city as usize].buildings.push(Building {
            id,
            kind,
            cell,
            pos,
            size,
            facilities,
            work: Vec::new(),
            broken: 0.0,
            firm: None,
            leased: false,
        });
    }

    pub(crate) fn remove(&mut self, nation: u8, building: u32) -> Done {
        let (city, slot) = self.find_building(building).ok_or("No such building")?;
        let c = self.own_city(nation, city)?;
        let b = c.buildings[slot].clone();
        let k = &self.content.buildings[b.kind];
        if k.role != Role::Outpost {
            return Err("Only structures outside a city can be removed".into());
        }
        if b.firm.is_some() {
            return Err("It belongs to a company. Buy it first".into());
        }
        let back = 0.4 * k.cost * b.size as f64;
        self.cities[city as usize].buildings.remove(slot);
        self.leave_host(Host::Site(building));
        let n = &mut self.nations[nation as usize];
        n.money += back;
        n.this_month.building += back;
        Ok(())
    }

    /// Gives an outpost to the nearest city of the nation that took its land.
    pub(crate) fn hand_over(&mut self, id: u32, to: u8) {
        let Some((city, slot)) = self.find_building(id) else {
            return;
        };
        let b = self.cities[city as usize].buildings.remove(slot);
        self.leave_host(Host::Site(id));
        if let Some(c) = self.keeper(to, b.cell) {
            self.cities[c as usize].buildings.push(b);
        }
    }

    pub fn city_rank(&self, city: &City) -> usize {
        let size = city.buildings.first().map_or(1, |b| b.size);
        let ranks = &self.content.rules.city.ranks;
        ranks.iter().rposition(|r| r.size <= size).unwrap_or(0)
    }

    pub(crate) fn build(
        &mut self,
        nation: u8,
        city: u32,
        kind: usize,
        cell: Option<u32>,
        at: Option<Vec3>,
    ) -> Done {
        let cell = self.building_site(nation, city, kind, cell)?;
        self.spot_in(cell, at)?;
        let (cost, _) = self.upgrade_cost(kind, 1, Upgrade::Size);
        self.pay(nation, cost)?;
        self.nations[nation as usize].this_month.building -= cost;
        self.lay_foundation(city, kind, cell, at).map(|_| ())
    }

    /// Starts work on a new building, whoever pays for it.
    pub(crate) fn lay_foundation(
        &mut self,
        city: u32,
        kind: usize,
        cell: u32,
        at: Option<Vec3>,
    ) -> Result<u32, String> {
        let pos = match self.content.buildings[kind].water {
            0 => self.spot_in(cell, at)?,
            _ => self.quay(cell),
        };
        let id = self.new_id();
        let (_, days) = self.upgrade_cost(kind, 1, Upgrade::Size);
        self.cities[city as usize].buildings.push(Building {
            id,
            kind,
            cell,
            pos,
            size: 0,
            broken: 0.0,
            firm: None,
            leased: false,
            facilities: 1,
            work: vec![Work {
                upgrade: Upgrade::Size,
                days,
                done: 0.0,
            }],
        });
        Ok(id)
    }

    /// Where a harbour stands in its cell: at the edge of its largest water.
    pub fn quay(&self, cell: u32) -> Vec3 {
        let grid = &self.world.grid;
        let here = grid.pos[cell as usize];
        let Some(sea) = self.world.sea_at(cell) else {
            return here;
        };
        let wet = |n: &u32| self.world.is_water(*n) && self.world.region[*n as usize] == sea;
        // Straight to the water nearest to the middle of it, since between two
        // separate waters there is land.
        let all: Vec<Vec3> = grid
            .near(cell)
            .filter(wet)
            .map(|n| grid.pos[n as usize])
            .collect();
        let middle = all.iter().sum::<Vec3>() / all.len() as f32;
        let far = |p: &&Vec3| p.distance(middle);
        let to = all.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
        let there = *to.unwrap_or(&here);
        let on = |t: f32| {
            let p = here.lerp(there, t);
            if grid.is_globe() { p.normalize() } else { p }
        };
        // Walks from the land towards the water until its feet get wet.
        let wet = |t: &f32| 1.0 - 2.0 * t + 0.75 * crate::noise::coast(on(*t) / grid.spacing) < 0.0;
        let edge = (4..42).map(|i| i as f32 * 0.02).find(wet).unwrap_or(0.5);
        on(edge - 0.05)
    }

    /// Where ships tie up in a cell, or else what stands there.
    pub fn berth(&self, cell: u32) -> Vec3 {
        let docks = |b: &&Building| b.cell == cell && self.content.buildings[b.kind].water > 0;
        let mut all = self.cities.iter().flat_map(|c| &c.buildings);
        all.find(docks)
            .map_or_else(|| self.place_at(cell), |b| b.pos)
    }

    /// A coast on enough water that no other city uses.
    fn is_harbour(&self, city: u32, cell: u32, water: u32) -> bool {
        // The cheap checks come first, since this runs over the whole map.
        if !self.in_province(city, cell) || self.world.is_water(cell) {
            return false;
        }
        let Some(sea) = self.world.sea_at(cell) else {
            return false;
        };
        self.world.region_size[sea as usize] >= water
            && !self
                .cities
                .iter()
                .enumerate()
                .any(|(i, c)| i as u32 != city && c.buildings.iter().any(|b| b.cell == cell))
    }

    /// The coast cell nearest to the city, on the biggest sea it can reach.
    pub fn best_harbour(&self, city: u32, water: u32) -> Option<u32> {
        let c = &self.cities[city as usize];
        let score = |cell: u32| {
            let sea = self.world.region_size[self.world.sea_at(cell)? as usize];
            let far = self.world.grid.dist(c.cell, cell);
            Some((cell, far + if sea < 150 { 25.0 } else { 0.0 }))
        };
        (0..self.province.len() as u32)
            .filter(|&x| self.is_harbour(city, x, water))
            .filter_map(score)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|s| s.0)
    }

    pub(crate) fn upgrade(&mut self, nation: u8, city: u32, slot: usize, up: Upgrade) -> Done {
        self.own_city(nation, city)?;
        let Some(b) = self.cities[city as usize].buildings.get(slot) else {
            return Err("No such building".into());
        };
        let kind = &self.content.buildings[b.kind];
        if b.firm.is_some() {
            return Err("The company that runs it decides that".into());
        }
        let name = kind.name.to_lowercase();
        if b.size == 0 {
            return Err(format!("The {name} is not finished yet"));
        }
        if b.doing(up).is_some() {
            return Err(match up {
                Upgrade::Size => format!("The {name} is already being enlarged"),
                Upgrade::Facilities => format!("The {name} is already being improved"),
            });
        }
        let level = b.level(up) + 1;
        if level > kind.max_level {
            return Err("Already at the highest level".into());
        }
        let (cost, days) = self.upgrade_cost(b.kind, level, up);
        self.pay(nation, cost)?;
        self.nations[nation as usize].this_month.building -= cost;
        self.cities[city as usize].buildings[slot].work.push(Work {
            upgrade: up,
            days,
            done: 0.0,
        });
        Ok(())
    }

    /// Factories speed up work in their own city, in cities that a road or sea
    /// route connects, and a little in others close by.
    fn support_industry(&mut self) {
        let rules = &self.content.rules.industry;
        let output: Vec<f64> = self
            .cities
            .iter()
            .map(|c| {
                let of = |b: &Building| {
                    let made =
                        self.content.buildings[b.kind].role == Role::Industry && b.broken <= 0.0;
                    made as u8 as f64 * b.size as f64 * (1.0 + 0.2 * (b.facilities as f64 - 1.0))
                };
                c.buildings.iter().map(of).sum::<f64>() * (1.0 - c.damage)
            })
            .collect();
        let usable = self.lanes.iter().filter(|l| l.usable());
        let linked: BTreeSet<(u32, u32)> = usable.flat_map(|l| [(l.a, l.b), (l.b, l.a)]).collect();
        let support: Vec<f64> = (0..self.cities.len())
            .map(|i| {
                let c = &self.cities[i];
                let mut sum = 0.0;
                for (j, x) in self.cities.iter().enumerate() {
                    if output[j] <= 0.0 || x.owner != c.owner {
                        continue;
                    }
                    sum += output[j]
                        * if i == j {
                            1.0
                        } else if linked.contains(&(i as u32, j as u32)) {
                            rules.linked
                        } else if self.km_between(c.pos, x.pos) < rules.near_km {
                            rules.near
                        } else {
                            0.0
                        };
                }
                rules.most * sum / (sum + rules.half)
            })
            .collect();
        let heals = self.content.rules.war.damage_heals;
        let web = self.content.rules.road.web;
        let govern = self.content.rules.govern;
        for (c, s) in self.cities.iter_mut().zip(support) {
            // Factories and technology together.
            let better = self.nations[c.owner as usize].science.bonus(Bonus::Build);
            // Material and crews get to well connected cities faster.
            let roads = 1.0 + web.work * c.linked;
            let ruled = 1.0 + govern.work * c.ruled;
            c.support = (1.0 + s) * better * roads * ruled - 1.0;
            c.damage = (c.damage - heals).max(0.0);
        }
    }

    pub(crate) fn advance_building(&mut self) {
        self.support_industry();
        let mut finished = Vec::new();
        for (i, c) in self.cities.iter_mut().enumerate() {
            let speed = c.work_speed();
            for b in &mut c.buildings {
                for w in &mut b.work {
                    w.done += speed;
                    if w.done < w.days {
                        continue;
                    }
                    match w.upgrade {
                        Upgrade::Size => b.size += 1,
                        Upgrade::Facilities => b.facilities += 1,
                    }
                    finished.push((i as u32, b.kind, b.size, w.upgrade, b.cell, b.id));
                }
                b.work.retain(|w| w.done < w.days);
            }
        }
        for (city, kind, size, up, cell, id) in finished {
            let owner = self.cities[city as usize].owner;
            let first = up == Upgrade::Size && size == 1;
            if first && self.content.buildings[kind].stands == Stands::Abroad {
                match self.owner[cell as usize] {
                    NOBODY => {
                        self.take_cell(owner, cell);
                        self.refresh_borders();
                    }
                    o if o != owner => {
                        // Someone else claimed the land in the meantime.
                        self.hand_over(id, o);
                        continue;
                    }
                    _ => {}
                }
            }
            let k = &self.content.buildings[kind];
            let (role, name) = (k.role, &k.name);
            let c = &self.cities[city as usize];
            let rank = &self.content.rules.city.ranks[self.city_rank(c)];
            let text = match (up, size) {
                (Upgrade::Size, s) if role == Role::Center && s == rank.size => {
                    format!("{} is now a {}", c.name, rank.name.to_lowercase())
                }
                (Upgrade::Size, 1) => format!("{} opened in {}", name, c.name),
                (Upgrade::Size, s) => format!("{} in {} grew to size {s}", name, c.name),
                (Upgrade::Facilities, _) => format!("{} in {} has better facilities", name, c.name),
            };
            self.tell(owner, Tone::Good, cell, text);
            if up == Upgrade::Size {
                if role == Role::Port && size == 1 {
                    self.open_sea_lanes(city);
                }
                if role == Role::Airport && size == 1 {
                    self.open_air_routes(city);
                }
            }
            self.supply_vehicles(city);
        }
    }
}

/// "a port", "an airbase".
pub fn a(name: &str) -> String {
    let vowel = name.starts_with(['a', 'e', 'i', 'o', 'u', 'A', 'E', 'I', 'O', 'U']);
    format!("{} {name}", if vowel { "an" } else { "a" })
}

pub(crate) fn capital(text: &str) -> String {
    let mut c = text.chars();
    c.next()
        .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// Stands in for a city while it is being worked on.
fn placeholder() -> City {
    City {
        name: String::new(),
        owner: NOBODY,
        cell: 0,
        pos: Vec3::ZERO,
        population: 0.0,
        tax: 0.0,
        security: 0.0,
        happiness: 0.0,
        crime: 0.0,
        damage: 0.0,
        support: 0.0,
        linked: 0.0,
        looped: false,
        ruled: 0.0,
        food_met: 0.0,
        comfort_met: 0.0,
        power: 0.9,
        turnover: 0.0,
        visitors: 0.0,
        waiting: 0.0,
        auto: false,
        local: 1.0,
        dues: Vec::new(),
        buildings: Vec::new(),
        stock: Vec::new(),
        incoming: Vec::new(),
        target: Vec::new(),
        made: Vec::new(),
        used: Vec::new(),
        yields: Vec::new(),
        cells: 0,
        icy: false,
        seat: 0,
        plan: Default::default(),
        spent: 0.0,
        doing: String::new(),
        given: 0.0,
    }
}
