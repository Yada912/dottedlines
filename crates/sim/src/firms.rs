//! Private companies: what they own, how they earn and grow, and how a
//! government taxes them, takes from them or sells to them.

use crate::content::{Mode, Role};
use crate::game::*;
use crate::market::{Parts, total};
use serde::{Deserialize, Serialize};

/// See `[firms]` in `data/rules.toml`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirmRules {
    pub sale: f64,
    pub state_sale: f64,
    pub floor: f64,
    pub thrive: f64,
    pub skill: f64,
    pub price: f64,
    pub days: f64,
    pub first: f64,
    pub people: f64,
    pub most: usize,
    pub reserve: f64,
    pub bankrupt: f64,
    pub ships: u32,
    pub buy: f64,
    pub sell: f64,
    pub rent: f64,
    pub seize: f64,
    pub forget: f64,
    pub eager: f64,
    pub eager_tax: f64,
    pub eager_trust: f64,
    pub eager_wealth: f64,
    pub eager_war: f64,
    pub eager_banks: f64,
    pub prosper: f64,
    pub founders: f64,
    pub lab_days: f64,
    pub lab_money: f64,
}

/// A trade from `data/firms.toml`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Trade {
    pub id: String,
    pub name: String,
    pub about: String,
    pub names: Vec<String>,
    pub builds: Vec<usize>,
    pub ships: Option<usize>,
    pub money: f64,
    pub weight: f64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Firm {
    pub id: u32,
    pub name: String,
    pub nation: u8,
    /// Index in `content.trades`.
    pub trade: usize,
    pub money: f64,
    pub founded: u64,
    pub this_month: Books,
    pub last_month: Books,
    /// The last thing it did or is saving for.
    pub doing: String,
    /// What it still has to pay back to the state, and how much each month.
    pub owes: f64,
    pub instalment: f64,
    /// The state's part of its profit, 0 to 1.
    pub stake: f64,
}

/// A company's month.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub struct Books {
    pub income: f64,
    pub costs: f64,
    pub tax: f64,
    pub invested: f64,
}

impl Books {
    pub fn profit(&self) -> f64 {
        self.income - self.costs
    }
}

/// Something that can change hands between a government and a company.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Asset {
    Building(u32),
    /// All vehicles a company owns.
    Fleet(u32),
    /// All vehicles of the state that are based in a city, of this kind of base.
    Ships(u32, usize),
}

impl Game {
    pub fn firm(&self, id: u32) -> Option<&Firm> {
        self.firms.iter().find(|f| f.id == id)
    }

    fn firm_mut(&mut self, id: u32) -> Option<&mut Firm> {
        self.firms.iter_mut().find(|f| f.id == id)
    }

    /// Money a company or, without one, the state gets for its work.
    pub(crate) fn earn(&mut self, firm: Option<u32>, nation: u8, amount: f64) {
        if let Some(f) = firm.and_then(|f| self.firm_mut(f)) {
            f.money += amount;
            if amount > 0.0 {
                f.this_month.income += amount;
            } else {
                f.this_month.costs -= amount;
            }
        } else {
            self.nations[nation as usize].money += amount;
        }
    }

    /// Daily sales of a mine, rig or factory in its own city.
    pub(crate) fn sales(&self, c: &City, b: &Building, made: &[(usize, f64)]) -> f64 {
        let r = &self.content.rules.firms;
        let room = c.storage(&self.content).max(1.0);
        let worth = |&(g, n): &(usize, f64)| {
            // Nobody buys what lies in heaps.
            n * self.price(c, g) * (1.0 - c.stock[g] / room).clamp(r.floor, 1.0)
        };
        let share = if b.firm.is_some() {
            r.sale
        } else {
            r.state_sale
        };
        made.iter().map(worth).sum::<f64>().max(0.0) * share
    }

    /// How ready companies are to put money into something new, 0 to 1.
    pub fn eager_parts(&self, nation: u8) -> Parts {
        let r = &self.content.rules.firms;
        let n = &self.nations[nation as usize];
        let mine = || self.cities.iter().filter(|c| c.owner == nation);
        let people: f64 = mine().map(|c| c.population).sum();
        let power = mine().map(|c| c.population * c.power).sum::<f64>() / people.max(1.0);
        let wars = self.enemies(nation).len().min(3) as f64;
        vec![
            ("Usual", r.eager),
            ("Company tax", -r.eager_tax * n.firm_tax),
            ("Lost trust", -r.eager_trust * (1.0 - n.firm_trust)),
            ("Wealth of the people", r.eager_wealth * (power - 1.0)),
            ("Banks", r.eager_banks * self.banking(nation)),
            ("Property tax", -self.property_burden(nation)),
            ("Wars", -r.eager_war * wars),
        ]
    }

    pub fn eagerness(&self, nation: u8) -> f64 {
        total(&self.eager_parts(nation)).clamp(0.0, 1.0)
    }

    pub fn building_value(&self, b: &Building) -> f64 {
        let sum =
            |up, to: u8| -> f64 { (1..=to).map(|l| self.upgrade_cost(b.kind, l, up).0).sum() };
        let worn = if b.broken > 0.0 { 0.7 } else { 1.0 };
        let more = (2..=b.facilities).map(|l| self.upgrade_cost(b.kind, l, Upgrade::Facilities).0);
        (sum(Upgrade::Size, b.size) + more.sum::<f64>()) * worn
    }

    pub fn vehicle_price(&self, kind: usize) -> f64 {
        self.content.vehicles[kind].price
    }

    /// The buildings a company runs, with their cities.
    pub fn firm_buildings(&self, id: u32) -> impl Iterator<Item = (u32, &Building)> {
        let all = self.cities.iter().enumerate();
        let all = all.flat_map(|(i, c)| c.buildings.iter().map(move |b| (i as u32, b)));
        all.filter(move |b| b.1.firm == Some(id))
    }

    pub fn firm_vehicles(&self, id: u32) -> impl Iterator<Item = &Vehicle> {
        self.vehicles.iter().filter(move |v| v.firm == Some(id))
    }

    /// Money and everything it owns. What it leases isn't its own.
    pub fn firm_worth(&self, id: u32) -> f64 {
        let own = self.firm_buildings(id).filter(|b| !b.1.leased);
        let ships = self.firm_vehicles(id).filter(|v| !v.leased);
        self.firm(id).map_or(0.0, |f| f.money - f.owes)
            + own.map(|b| self.building_value(b.1)).sum::<f64>()
            + ships.map(|v| self.vehicle_price(v.kind)).sum::<f64>()
    }

    /// Runs once a day.
    pub(crate) fn run_firms(&mut self) {
        let day = self.day();
        self.pay_rent();
        if day.is_multiple_of(30) {
            self.close_books();
            for nation in 0..self.nations.len() as u8 {
                // The larger and richer a nation, the more people try.
                let tries = 1.0 + self.wealth(nation).0 / self.content.rules.firms.founders;
                for _ in 0..tries as usize {
                    self.found_firm(nation);
                }
                if self.nations[nation as usize].ai {
                    self.sell_off(nation);
                }
            }
        }
        for i in 0..self.firms.len() {
            if (day + self.firms[i].id as u64).is_multiple_of(6) {
                self.firm_plans(i);
            }
        }
        self.end_firms();
        let heal = self.content.rules.firms.forget / 30.0;
        for n in &mut self.nations {
            n.firm_trust = (n.firm_trust + heal).min(1.0);
        }
    }

    fn pay_rent(&mut self) {
        let rent = self.content.rules.firms.rent / DAYS_PER_YEAR;
        let mut bills: Vec<(u32, f64)> = Vec::new();
        for b in self.cities.iter().flat_map(|c| &c.buildings) {
            if let Some(f) = b.firm.filter(|_| b.leased) {
                bills.push((f, self.building_value(b) * rent));
            }
        }
        for v in self.vehicles.iter().filter(|v| v.leased) {
            if let Some(f) = v.firm {
                bills.push((f, self.vehicle_price(v.kind) * rent));
            }
        }
        for (firm, rent) in bills {
            let Some(f) = self.firm_mut(firm) else {
                continue;
            };
            f.money -= rent;
            f.this_month.costs += rent;
            let n = f.nation as usize;
            self.nations[n].money += rent;
            self.nations[n].this_month.firms += rent;
        }
    }

    /// Companies pay tax on a month's profit.
    fn close_books(&mut self) {
        for f in &mut self.firms {
            let n = &mut self.nations[f.nation as usize];
            let relief = n.support.relief.get(f.trade).copied().unwrap_or(0.0);
            let tax = f.this_month.profit().max(0.0) * n.firm_tax * (1.0 - relief);
            f.money -= tax;
            f.this_month.tax = tax;
            n.money += tax;
            n.this_month.firms += tax;
            f.last_month = std::mem::take(&mut f.this_month);
        }
        self.run_support();
    }

    /// How many people a nation has, and what they can buy on average.
    pub fn wealth(&self, nation: u8) -> (f64, f64) {
        let mine = || self.cities.iter().filter(|c| c.owner == nation);
        let people: f64 = mine().map(|c| c.population).sum();
        let power = mine().map(|c| c.population * c.power).sum::<f64>();
        (people, power / people.max(1.0))
    }

    /// How many companies a nation can hold: more people and richer ones have
    /// room for more.
    pub fn firm_room(&self, nation: u8) -> usize {
        let r = &self.content.rules.firms;
        let (people, power) = self.wealth(nation);
        let rich = (1.0 + r.prosper * (power - 1.0)).max(0.3);
        ((people / r.people * rich) as usize + 1).min(r.most)
    }

    fn property_burden(&self, nation: u8) -> f64 {
        let Some(i) = self.levy_on(crate::taxes::Base::Property) else {
            return 0.0;
        };
        self.content.rules.levy[i].eager * self.levy_rate(nation, i)
    }

    /// People with money and trust start a company now and then.
    pub(crate) fn found_firm(&mut self, nation: u8) {
        let r = self.content.rules.firms;
        let mine: Vec<usize> = (0..self.cities.len())
            .filter(|&c| self.cities[c].owner == nation)
            .collect();
        let people: f64 = mine.iter().map(|&c| self.cities[c].population).sum();
        let have = self.firms.iter().filter(|f| f.nation == nation).count();
        let room = self.firm_room(nation);
        let chance = r.first * self.eagerness(nation);
        if people < 30.0 || have >= room || self.rng.f32() as f64 > chance {
            return;
        }
        // Trades that are missing come first.
        let weight = |t: usize| {
            let same = self
                .firms
                .iter()
                .filter(|f| f.nation == nation && f.trade == t);
            let help = 1.0 + self.content.rules.support.founders * self.grant(nation, t);
            self.content.trades[t].weight * help / (1.0 + 2.0 * same.count() as f64)
        };
        let all: Vec<f64> = (0..self.content.trades.len()).map(weight).collect();
        let mut pick = self.rng.f32() as f64 * all.iter().sum::<f64>();
        let Some(trade) = all.iter().position(|w| {
            pick -= w;
            pick <= 0.0
        }) else {
            return;
        };
        let city = *mine
            .iter()
            .max_by(|&&a, &&b| {
                let of = |c: usize| self.cities[c].population;
                of(a).total_cmp(&of(b))
            })
            .unwrap();
        let city = if self.rng.f32() < 0.5 {
            city
        } else {
            mine[self.rng.below(mine.len())]
        };
        self.open_firm(nation, trade, city);
    }

    /// Spends a company's money on the best thing it can find.
    fn firm_plans(&mut self, i: usize) {
        let f = &self.firms[i];
        let (id, nation, trade, money) = (f.id, f.nation, f.trade, f.money);
        let r = self.content.rules.firms;
        let purse = money - f.last_month.costs * r.reserve;
        if purse <= 0.0 || self.rng.f32() as f64 > total(&self.eager_in(nation, trade)) {
            return;
        }
        let t = self.content.trades[trade].clone();
        // The cheapest useful thing first, so that companies start small.
        let mut best: Option<(f64, Step)> = None;
        let mut offer = |cost: f64, step: Step| {
            if best.as_ref().is_none_or(|b| cost < b.0) {
                best = Some((cost, step));
            }
        };
        let books = f.last_month;
        let rich = books.profit() * 12.0 > r.thrive * (self.firm_worth(id) - money).max(500.0);
        let mut busy = false;
        for (city, b) in self.firm_buildings(id) {
            busy |= !b.work.is_empty();
            if b.work.is_empty()
                && !b.leased
                && b.size > 0
                && let Some(up) = self.need(city, b).or_else(|| self.grows(city, b, rich))
            {
                let level = match up {
                    Upgrade::Size => b.size,
                    Upgrade::Facilities => b.facilities,
                } + 1;
                offer(
                    self.upgrade_cost(b.kind, level, up).0 * r.price,
                    Step::Raise(b.id, up),
                );
            }
        }
        let mine: Vec<u32> = (0..self.cities.len() as u32)
            .filter(|&c| self.cities[c as usize].owner == nation)
            .collect();
        if !busy {
            for _ in 0..3.min(mine.len()) {
                let city = mine[self.rng.below(mine.len())];
                let plan = match t
                    .builds
                    .iter()
                    .any(|&k| self.content.buildings[k].harvest > 0.0)
                {
                    true => self.pick_deposit(nation, city),
                    false => t.builds.iter().find_map(|&k| self.private_spot(city, k)),
                };
                if let Some((
                    Command::Build {
                        city, kind, cell, ..
                    },
                    cost,
                    _,
                )) = plan
                    && t.builds.contains(&kind)
                    && self.site_for(nation, city, kind, cell, true).is_ok()
                {
                    offer(cost * r.price, Step::Open(city, kind, cell));
                }
            }
        }
        if let Some(base) = t.ships {
            for &city in &mine {
                if let Some(kind) = self.berth_free(city, base) {
                    offer(self.vehicle_price(kind), Step::Ship(city, kind));
                }
            }
        }
        let Some((cost, step)) = best else {
            self.firms[i].doing = "Nothing worth the money right now".into();
            return;
        };
        let what = self.step_name(&step);
        let aid = self.aid(nation, trade, cost);
        let cost = cost - aid;
        if cost > purse {
            self.firms[i].doing = format!("Saving ${cost:.0} for {what}");
            return;
        }
        self.pay_aid(nation, aid);
        let f = &mut self.firms[i];
        f.money -= cost;
        f.this_month.invested += cost;
        f.doing = match aid > 0.0 {
            true => format!("Paid ${cost:.0} for {what}, and the state ${aid:.0}"),
            false => format!("Paid ${cost:.0} for {what}"),
        };
        self.firm_does(id, nation, step);
    }

    /// A company that earns well makes its buildings larger without being asked.
    fn grows(&self, city: u32, b: &Building, rich: bool) -> Option<Upgrade> {
        let most = self.content.buildings[b.kind].max_level;
        let center = self.cities[city as usize].buildings[0].size;
        // Shops don't grow past their customers.
        let served = self.content.buildings[b.kind].customers * b.size as f64;
        let room = served < self.cities[city as usize].population;
        (rich && room && b.size < most.min(center)).then_some(Upgrade::Size)
    }

    /// Whether a company would open a building of this kind in a city.
    fn private_spot(&self, city: u32, kind: usize) -> Option<crate::province::Step> {
        let c = &self.cities[city as usize];
        let k = &self.content.buildings[kind];
        let good = match k.role {
            Role::Industry => {
                // Only where there is enough to work with.
                k.inputs.iter().all(|&(g, r)| c.stock[g] > 15.0 * r)
            }
            Role::Research => c.population > 25.0,
            Role::Shops | Role::Bank => c.population * c.power > 0.6 * k.customers,
            Role::Airport => {
                return self
                    .wants_airport(city)
                    .filter(|_| c.building(kind).is_none());
            }
            _ => false,
        };
        let taken = c
            .buildings
            .iter()
            .any(|b| b.kind == kind && b.firm.is_some());
        (good && !taken).then(|| self.new_building(city, kind))
    }

    /// Computer governments sell what companies can run better.
    fn sell_off(&mut self, nation: u8) {
        let mine = self.cities.iter().filter(|c| c.owner == nation);
        let all: Vec<u32> = mine
            .flat_map(|c| &c.buildings)
            .filter(|b| b.firm.is_none() && b.work.is_empty() && b.size > 0)
            .filter(|b| {
                self.content
                    .trades
                    .iter()
                    .any(|t| t.builds.contains(&b.kind))
            })
            .map(|b| b.id)
            .collect();
        if !all.is_empty() {
            let asset = Asset::Building(all[self.rng.below(all.len())]);
            let _ = self.privatise(nation, asset, false);
        }
    }

    fn step_name(&self, step: &Step) -> String {
        let city = |c: u32| &self.cities[c as usize].name;
        let kind = |k: usize| crate::economy::a(&self.content.buildings[k].name.to_lowercase());
        match step {
            Step::Open(c, k, _) => format!("{} near {}", kind(*k), city(*c)),
            Step::Ship(c, k) => {
                let name = self.content.vehicles[*k].name.to_lowercase();
                format!("{} in {}", crate::economy::a(&name), city(*c))
            }
            Step::Raise(b, up) => {
                let what = match up {
                    Upgrade::Size => "a larger",
                    Upgrade::Facilities => "a better",
                };
                let k = self.building_by_id(*b).map_or(0, |b| b.kind);
                format!("{what} {}", self.content.buildings[k].name.to_lowercase())
            }
        }
    }

    fn firm_does(&mut self, firm: u32, nation: u8, step: Step) {
        let days = self.content.rules.firms.days;
        match step {
            Step::Open(city, kind, cell) => {
                let Ok(cell) = self.site_for(nation, city, kind, cell, true) else {
                    return;
                };
                let id = self.lay_foundation(city, kind, cell, None);
                let Ok(id) = id else { return };
                let (c, slot) = self.find_building(id).unwrap();
                let b = &mut self.cities[c as usize].buildings[slot];
                b.firm = Some(firm);
                for w in &mut b.work {
                    w.days *= days;
                }
            }
            Step::Raise(id, upgrade) => {
                let Some((c, slot)) = self.find_building(id) else {
                    return;
                };
                let b = &self.cities[c as usize].buildings[slot];
                let level = match upgrade {
                    Upgrade::Size => b.size,
                    Upgrade::Facilities => b.facilities,
                } + 1;
                let (_, full) = self.upgrade_cost(b.kind, level, upgrade);
                self.cities[c as usize].buildings[slot].work.push(Work {
                    upgrade,
                    days: full * days,
                    done: 0.0,
                });
            }
            Step::Ship(city, kind) => {
                let v = self.new_vehicle(kind, nation, city);
                self.vehicles.push(Vehicle {
                    firm: Some(firm),
                    extra: true,
                    ..v
                });
            }
        }
    }

    /// The largest private vehicle a port or airport still has room for.
    fn berth_free(&self, city: u32, base: usize) -> Option<usize> {
        let c = &self.cities[city as usize];
        let b = c.building(base).filter(|b| b.size > 0)?;
        let k = &self.content.buildings[base];
        let small = k.vehicle?;
        let kinds = &self.content.vehicles;
        let family = |v: usize| v == small || k.bigger.contains(&v);
        let have = self.vehicles.iter();
        let have = have.filter(|v| v.extra && v.home == city && family(v.kind));
        if have.count() as u32 >= self.content.rules.firms.ships * b.size as u32 {
            return None;
        }
        // Without work for the ships that are there, nobody buys more.
        let idle = self.vehicles.iter().filter(|v| {
            v.home == city && family(v.kind) && matches!(v.place, Place::Docked { .. })
        });
        let all = self
            .vehicles
            .iter()
            .filter(|v| v.home == city && family(v.kind));
        if idle.count() * 2 > all.count() + 2 {
            return None;
        }
        let fits = k.bigger.iter().filter(|&&v| kinds[v].berth <= b.size);
        Some(*fits.max_by_key(|&&v| kinds[v].berth).unwrap_or(&small))
    }

    /// A laboratory for a city that is big enough for one.
    pub(crate) fn wants_lab(&self, city: u32) -> Option<crate::province::Step> {
        let kinds = &self.content.buildings;
        let kind = kinds.iter().position(|k| k.role == Role::Research)?;
        let c = &self.cities[city as usize];
        let fits = c.population > 45.0 && c.building(kind).is_none();
        fits.then(|| self.new_building(city, kind))
    }

    /// What laboratories do for a nation's research: time saved and the share of
    /// the price that companies pay.
    pub fn lab_help(&self, nation: u8) -> (f64, f64) {
        let r = &self.content.rules.firms;
        let (mut days, mut money) = (0.0, 0.0);
        for c in self.cities.iter().filter(|c| c.owner == nation) {
            for b in &c.buildings {
                if self.content.buildings[b.kind].role == Role::Research && b.broken <= 0.0 {
                    let work = b.size as f64 * (1.0 + 0.15 * (b.facilities as f64 - 1.0));
                    days += work;
                    money += if b.firm.is_some() { work } else { 0.0 };
                }
            }
        }
        // Each further one helps a little less.
        let less = |x: f64, by: f64| 1.0 - 1.0 / (1.0 + x * by);
        (days * r.lab_days, less(money, r.lab_money))
    }

    /// Closes companies that ran out of money or lost their nation.
    fn end_firms(&mut self) {
        let limit = self.content.rules.firms.bankrupt;
        let gone: Vec<(u32, u8, String, bool)> = self
            .firms
            .iter()
            .filter(|f| f.money < limit || self.nations[f.nation as usize].fallen)
            .map(|f| (f.id, f.nation, f.name.clone(), f.money < limit))
            .collect();
        for (id, nation, name, broke) in gone {
            for b in self.cities.iter_mut().flat_map(|c| &mut c.buildings) {
                if b.firm == Some(id) {
                    (b.firm, b.leased) = (None, false);
                }
            }
            // Its own ships are sold abroad. Leased ones come back.
            self.vehicles
                .retain(|v| v.firm != Some(id) || v.leased || !v.extra);
            for v in self.vehicles.iter_mut().filter(|v| v.firm == Some(id)) {
                (v.firm, v.leased) = (None, false);
            }
            self.firms.retain(|f| f.id != id);
            if broke {
                let cell = self.capital(nation);
                let text = format!("{name} is bankrupt. The state has taken over its buildings");
                self.tell(nation, Tone::Bad, cell, text);
            }
        }
    }

    /// A captured city's companies lose what they had there.
    pub(crate) fn drop_firms(&mut self, city: u32) {
        for b in &mut self.cities[city as usize].buildings {
            (b.firm, b.leased) = (None, false);
        }
        for v in self.vehicles.iter_mut().filter(|v| v.home == city) {
            (v.firm, v.leased) = (None, false);
        }
    }

    /// Who runs it now, what it is worth and whether it is on lease.
    fn deal(&self, nation: u8, asset: Asset) -> Result<(Option<u32>, f64, bool), String> {
        match asset {
            Asset::Building(id) => {
                let (c, slot) = self.find_building(id).ok_or("No such building")?;
                if self.cities[c as usize].owner != nation {
                    return Err("That is not in your nation".into());
                }
                let b = &self.cities[c as usize].buildings[slot];
                Ok((b.firm, self.building_value(b), b.leased))
            }
            Asset::Fleet(id) => {
                let f = self.firm(id).filter(|f| f.nation == nation);
                f.ok_or("No such company")?;
                let own = || self.firm_vehicles(id);
                if own().next().is_none() {
                    return Err("It has no fleet".into());
                }
                let price = own()
                    .filter(|v| !v.leased)
                    .map(|v| self.vehicle_price(v.kind));
                Ok((Some(id), price.sum(), own().all(|v| v.leased)))
            }
            Asset::Ships(city, base) => {
                let c = self.cities.get(city as usize);
                c.filter(|c| c.owner == nation)
                    .ok_or("That is not your city")?;
                let price = self
                    .state_ships(city, base)
                    .map(|v| self.vehicle_price(v.kind));
                let price: f64 = price.sum();
                match price > 0.0 {
                    true => Ok((None, price, false)),
                    false => Err("The state has none here".into()),
                }
            }
        }
    }

    fn state_ships(&self, city: u32, base: usize) -> impl Iterator<Item = &Vehicle> {
        let k = self.content.buildings.get(base);
        self.vehicles.iter().filter(move |v| {
            let fits = k.is_some_and(|k| k.vehicle == Some(v.kind) || k.bigger.contains(&v.kind));
            v.home == city && v.firm.is_none() && v.settlers.is_none() && fits
        })
    }

    /// What the state pays to buy something back, or 0 to end a lease.
    pub fn buy_price(&self, nation: u8, asset: Asset) -> Result<f64, String> {
        let (firm, worth, leased) = self.deal(nation, asset)?;
        firm.ok_or("It belongs to the state already")?;
        Ok(if leased {
            0.0
        } else {
            worth * self.content.rules.firms.buy
        })
    }

    /// Takes something from a company. Paying keeps the trust of the others.
    pub(crate) fn take_back(&mut self, nation: u8, asset: Asset, pay: bool) -> Done {
        let price = self.buy_price(nation, asset)?;
        let (firm, worth, leased) = self.deal(nation, asset)?;
        let firm = firm.ok_or("It belongs to the state already")?;
        if pay && !leased {
            self.pay(nation, price)?;
            self.nations[nation as usize].this_month.building -= price;
            if let Some(f) = self.firm_mut(firm) {
                f.money += price;
            }
        } else if !leased {
            let r = &self.content.rules.firms;
            let hurt = r.seize * (0.5 + worth / 4000.0).min(2.0);
            let n = &mut self.nations[nation as usize];
            n.firm_trust = (n.firm_trust - hurt).max(0.0);
        }
        self.assign(asset, None, false);
        Ok(())
    }

    /// Who would run it, and what the state gets: the price, or a year's rent.
    pub fn find_buyer(&self, nation: u8, asset: Asset, lease: bool) -> Result<(u32, f64), String> {
        let (firm, worth, _) = self.deal(nation, asset)?;
        if firm.is_some() {
            return Err("It is in private hands already".into());
        }
        let r = &self.content.rules.firms;
        let price = worth * if lease { r.rent } else { r.sell };
        let fits = |t: &Trade| match asset {
            Asset::Building(id) => {
                let kind = self.building_by_id(id).map(|b| b.kind);
                kind.is_some_and(|k| t.builds.contains(&k))
            }
            Asset::Ships(_, base) => t.ships == Some(base),
            Asset::Fleet(_) => false,
        };
        if !self.content.trades.iter().any(fits) {
            return Err("No company does this kind of work".into());
        }
        let able = |f: &&Firm| {
            f.nation == nation
                && fits(&self.content.trades[f.trade])
                && f.money > if lease { price / 6.0 } else { price }
        };
        let rich = self.firms.iter().filter(able);
        let rich = rich.max_by(|a, b| a.money.total_cmp(&b.money));
        let f = rich.ok_or_else(|| match lease {
            true => "No company wants it now".to_owned(),
            false => format!("No company can pay ${price:.0} now. Try a lease"),
        })?;
        Ok((f.id, price))
    }

    pub(crate) fn privatise(&mut self, nation: u8, asset: Asset, lease: bool) -> Done {
        let (firm, price) = self.find_buyer(nation, asset, lease)?;
        if !lease {
            if let Some(f) = self.firm_mut(firm) {
                f.money -= price;
                f.this_month.invested += price;
            }
            let n = &mut self.nations[nation as usize];
            n.money += price;
            n.this_month.building += price;
        }
        self.assign(asset, Some(firm), lease);
        Ok(())
    }

    fn assign(&mut self, asset: Asset, firm: Option<u32>, leased: bool) {
        match asset {
            Asset::Building(id) => {
                if let Some((c, slot)) = self.find_building(id) {
                    let b = &mut self.cities[c as usize].buildings[slot];
                    (b.firm, b.leased) = (firm, leased);
                }
            }
            Asset::Fleet(id) => {
                for v in self.vehicles.iter_mut().filter(|v| v.firm == Some(id)) {
                    (v.firm, v.leased) = (firm, leased);
                }
            }
            Asset::Ships(city, base) => {
                let ids: Vec<u32> = self.state_ships(city, base).map(|v| v.id).collect();
                for v in self.vehicles.iter_mut().filter(|v| ids.contains(&v.id)) {
                    (v.firm, v.leased) = (firm, leased);
                }
            }
        }
    }

    pub(crate) fn new_vehicle(&mut self, kind: usize, owner: u8, city: u32) -> Vehicle {
        debug_assert!(self.content.vehicles[kind].mode != Mode::Road || city != u32::MAX);
        Vehicle {
            id: self.new_id(),
            kind,
            owner,
            home: city,
            place: Place::Docked {
                city,
                until: self.tick,
            },
            cargo: None,
            settlers: None,
            people: 0.0,
            fares: 0.0,
            earned: 0.0,
            firm: None,
            leased: false,
            extra: false,
        }
    }
}

/// Something a company can spend money on.
enum Step {
    Open(u32, usize, Option<u32>),
    Raise(u32, Upgrade),
    Ship(u32, usize),
}
