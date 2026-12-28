//! What would help: guesses at what a change does to a city, and tips for each
//! source of income. The words are in `data/tips.toml`.

use crate::content::{Need, Role};
use crate::diplomacy::Effect;
use crate::firms::Asset;
use crate::game::*;
use crate::market::total;
use crate::province::Step;
use serde::{Deserialize, Serialize};

/// A line of `data/tips.toml`: a source of income, or a tip for one.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub about: String,
    /// The source a tip belongs to.
    #[serde(default)]
    pub source: Option<String>,
}

/// Something worth doing now.
#[derive(Clone, Debug)]
pub struct Tip {
    /// Ids in `content.notes`.
    pub note: String,
    pub source: String,
    pub title: String,
    pub text: String,
    /// A guess at what it brings each month.
    pub gain: f64,
    /// What to do about it, and its price.
    pub step: Option<(Command, f64)>,
    pub cell: u32,
}

/// How a city does once things have settled.
#[derive(Clone, Copy, Debug, Default)]
pub struct Outlook {
    /// A month, with the state's costs for the city taken off.
    pub income: f64,
    /// Share by which it grows in a month.
    pub growth: f64,
    pub work: f64,
    pub wealth: f64,
    pub mood: f64,
    pub crime: f64,
    /// 0 to 1.
    pub ruled: f64,
}

impl Outlook {
    /// What gets better or worse, as text with whether it is good.
    pub fn against(&self, old: &Self) -> Vec<(String, bool)> {
        let mut out = Vec::new();
        let money = self.income - old.income;
        if money.abs() >= 1.0 {
            let sign = if money > 0.0 { "+" } else { "-" };
            out.push((format!("{sign}${:.0} a month", money.abs()), money > 0.0));
        }
        for (name, new, old, good) in [
            ("work", self.work, old.work, true),
            ("wealth", self.wealth, old.wealth, true),
            ("happiness", self.mood, old.mood, true),
            ("crime", self.crime, old.crime, false),
            ("government", self.ruled, old.ruled, true),
        ] {
            let by = (new - old) * 100.0;
            if by.abs() >= 0.5 {
                out.push((format!("{name} {by:+.0}%"), (by > 0.0) == good));
            }
        }
        let by = (self.growth - old.growth) * 1200.0;
        if by.abs() >= 0.1 {
            out.push((format!("growth {by:+.1}% a year"), by > 0.0));
        }
        out
    }
}

impl Game {
    /// What a city comes to if it stays like this. Its causes feed each other,
    /// so this walks there in a few steps.
    pub fn outlook(&self, c: &City) -> Outlook {
        let mut c = c.clone();
        for _ in 0..12 {
            c.power = total(&self.power_parts(&c)).clamp(0.2, 2.0);
            c.crime = total(&self.crime_parts(&c)).clamp(0.0, 1.0);
            c.happiness = total(&self.mood_parts(&c)).clamp(0.0, 1.0);
        }
        let guards = c.population * self.content.rules.city.security_cost * c.security;
        let mut works = 0.0;
        for b in c.buildings.iter().filter(|b| b.firm.is_none()) {
            works += self.guess_sales(&c, b) + self.custom(&c, b) - self.upkeep(b);
        }
        Outlook {
            income: (self.tax_income(&c) + works - guards) * 30.0,
            growth: self.growth(&c),
            work: self.employment(&c),
            wealth: c.power,
            mood: c.happiness,
            crime: c.crime,
            ruled: c.ruled,
        }
    }

    /// What a factory would sell a day with the goods that are left over.
    fn guess_sales(&self, c: &City, b: &Building) -> f64 {
        let k = &self.content.buildings[b.kind];
        if k.outputs.is_empty() || b.size == 0 {
            return 0.0;
        }
        let lines = b.size as f64;
        // Three months of what lies there, and what comes in.
        let fed = |&(g, rate): &(usize, f64)| (c.stock[g] / 90.0 + c.made[g]) / (rate * lines);
        let run = k.inputs.iter().map(fed).fold(1.0, f64::min) * lines;
        let made = k.outputs.iter().map(|&(g, r)| (g, r * run));
        let used = k.inputs.iter().map(|&(g, r)| (g, -r * run));
        self.sales(c, b, &made.chain(used).collect::<Vec<_>>())
    }

    /// The city with one more level on a building, or a new building.
    pub fn with_building(&self, city: u32, kind: usize, up: Upgrade) -> City {
        let mut c = self.cities[city as usize].clone();
        let at = c.buildings.iter().position(|b| b.kind == kind);
        let new = at.is_none();
        match (at, up) {
            (Some(i), Upgrade::Size) => c.buildings[i].size += 1,
            (Some(i), Upgrade::Facilities) => c.buildings[i].facilities += 1,
            (None, _) => {
                let mut b = c.buildings[0].clone();
                (b.id, b.kind, b.size, b.facilities) = (u32::MAX, kind, 1, 1);
                (b.firm, b.leased, b.broken) = (None, false, 0.0);
                b.work.clear();
                c.buildings.push(b);
            }
        }
        let r = &self.content.rules;
        match self.content.buildings[kind].role {
            // Goods and guests come with it. How many depends on the rest of the
            // world, so these are careful guesses.
            Role::Port => {
                let more = if new { 0.35 } else { 0.1 };
                c.turnover += more * c.population * r.market.trade_per_1000;
            }
            Role::Airport => {
                let more = if new { 0.4 } else { 0.15 };
                c.visitors += more * c.population * r.market.travel;
            }
            Role::Government if new => {
                let most = match self.content.buildings[kind].nationwide {
                    true => r.govern.ministry,
                    false => r.govern.office,
                };
                c.ruled = (c.ruled + most / (1.0 + r.govern.levels)).min(1.0);
            }
            _ => {}
        }
        c
    }

    /// What building or raising something does to its city.
    pub fn effects(&self, city: u32, kind: usize, up: Upgrade) -> Vec<(String, bool)> {
        let new = self.outlook(&self.with_building(city, kind, up));
        new.against(&self.outlook(&self.cities[city as usize]))
    }

    /// What a nation could do now, best first, one of each kind.
    pub fn tips(&self, me: u8) -> Vec<Tip> {
        let mut all: Vec<Tip> = Vec::new();
        let mut add = |tip: Option<Tip>| {
            let Some(tip) = tip else { return };
            match all.iter_mut().find(|t| t.note == tip.note) {
                Some(old) if old.gain < tip.gain => *old = tip,
                Some(_) => {}
                None => all.push(tip),
            }
        };
        for i in 0..self.cities.len() as u32 {
            if self.cities[i as usize].owner == me {
                self.city_tips(me, i, &mut add);
            }
        }
        self.firm_tips(me, &mut add);
        self.wide_tips(me, &mut add);
        add(self.deal_tip(me));
        let l = &self.nations[me as usize].last_month;
        let income = l.running() - l.military;
        if -l.military > 0.5 * income.max(1.0) && l.military < -50.0 {
            let share = match -l.military / income.max(1.0) {
                s if s < 1.0 => format!("{:.0}% of", s * 100.0),
                _ => "more than".to_owned(),
            };
            let cell = self.capital(me);
            add(self.tip("army", cell, 0.0, None, &[("{n}", &share)]));
        }
        all.sort_by(|a, b| b.gain.total_cmp(&a.gain).then(a.note.cmp(&b.note)));
        all
    }

    /// Fills in the words of a tip. A mod may have taken it out.
    pub(crate) fn tip(
        &self,
        id: &str,
        cell: u32,
        gain: f64,
        step: Option<(Command, f64)>,
        words: &[(&str, &str)],
    ) -> Option<Tip> {
        let note = self.content.notes.iter().find(|n| n.id == id)?;
        let fill = |text: &str| {
            let put = |t: String, w: &(&str, &str)| t.replace(w.0, w.1);
            words.iter().fold(text.to_owned(), put)
        };
        Some(Tip {
            note: note.id.clone(),
            source: note.source.clone()?,
            title: fill(&note.name),
            text: fill(&note.about),
            gain,
            step,
            cell,
        })
    }

    fn city_tips(&self, me: u8, city: u32, add: &mut impl FnMut(Option<Tip>)) {
        let r = &self.content.rules;
        let c = &self.cities[city as usize];
        let now = self.outlook(c);
        let name = c.name.as_str();
        let gain = |c: &City| self.outlook(c).income - now.income;
        let plain = |s: Step| (s.0, s.1);
        let of = |s: &Step| match s.0 {
            Command::Build { kind, .. } => Some(kind),
            _ => None,
        };
        let new = |id: &str, step: Option<Step>, n: &str| {
            let step = step?;
            let more = gain(&self.with_building(city, of(&step)?, Upgrade::Size));
            self.tip(
                id,
                c.cell,
                more,
                Some(plain(step)),
                &[("{city}", name), ("{n}", n)],
            )
        };

        let idle = 1.0 - self.employment(c);
        if idle > 0.15 && c.population > 12.0 {
            let n = format!("{:.0}", idle * 100.0);
            add(new("work", self.wants_industry(city), &n));
        }
        add(new("port", self.wants_port(city), ""));
        let fares = self.travellers(c) * 0.4 * r.market.fare * 30.0;
        add(new("airport", self.wants_airport(city), "").map(|t| Tip {
            // Most of them fly about 1,000 km.
            gain: t.gain + fares,
            ..t
        }));
        if c.seat == city {
            let n = format!("{:.0}", c.ruled * 100.0);
            add(new("office", self.wants_office(city), &n));
        }

        // A good that people want and don't get.
        let short = |need: Need| {
            let goods = self.content.goods.iter().enumerate();
            goods
                .filter(|(g, x)| x.need == need && c.stock[*g] < 1.0 && x.demand > 0.0)
                .max_by(|a, b| (a.1.demand * a.1.price).total_cmp(&(b.1.demand * b.1.price)))
                .map(|g| g.0)
        };
        if c.population > 12.0 {
            for (id, met, below, need) in [
                ("comfort", c.comfort_met, 0.6, Need::Comfort),
                ("food", c.food_met, 0.9, Need::Food),
            ] {
                let Some(g) = short(need).filter(|_| met < below) else {
                    continue;
                };
                let mut fed = c.clone();
                match need {
                    Need::Food => fed.food_met = 1.0,
                    _ => fed.comfort_met = (met + 0.3).min(1.0),
                }
                let kinds = &self.content.buildings;
                let makes = |k: &usize| kinds[*k].outputs.iter().any(|o| o.0 == g);
                let step = (0..kinds.len())
                    .filter(makes)
                    .find(|&k| c.building(k).is_none())
                    .map(|k| plain(self.new_building(city, k)));
                let good = self.content.goods[g].name.to_lowercase();
                let n = format!("{:.0}", met * 100.0);
                let words = [("{city}", name), ("{good}", good.as_str()), ("{n}", &n)];
                add(self.tip(id, c.cell, gain(&fed), step, &words));
            }
        }

        let full = r.province.full * c.storage(&self.content);
        let heap = (0..c.stock.len()).find(|&g| c.stock[g] > full);
        let port = |b: &Building| self.content.buildings[b.kind].role == Role::Port;
        if let Some(g) = heap
            && let Some(slot) = c.buildings.iter().position(port)
            && c.buildings[slot].size > 0
            && c.buildings[slot].work.is_empty()
            && c.buildings[slot].size < c.buildings[0].size
        {
            let b = &c.buildings[slot];
            let (cost, _) = self.upgrade_cost(b.kind, b.size + 1, Upgrade::Size);
            let more = gain(&self.with_building(city, b.kind, Upgrade::Size));
            let up = Command::Upgrade {
                city,
                slot,
                upgrade: Upgrade::Size,
            };
            let good = self.content.goods[g].name.to_lowercase();
            let words = [("{city}", name), ("{good}", good.as_str())];
            add(self.tip("full_port", c.cell, more, Some((up, cost)), &words));
        }

        if c.population > 40.0
            && c.linked < 0.4
            && let Some(step) = self.next_road(c.seat)
        {
            let mut linked = c.clone();
            linked.linked = (c.linked + 0.2).min(1.0);
            let words = [("{city}", name), ("{road}", step.2.as_str())];
            let more = gain(&linked);
            let step = Some((step.0.clone(), step.1));
            add(self.tip("roads", c.cell, more, step, &words));
        }

        // By itself a city already looks for its best tax and security.
        if !c.auto {
            let try_with = |change: &dyn Fn(&mut City)| {
                let mut other = c.clone();
                change(&mut other);
                self.outlook(&other)
            };
            let best = (1..=12)
                .map(|i| i as f64 * 0.05)
                .map(|t| (t, try_with(&|c| c.tax = t)))
                // People have to stay content, or the city shrinks.
                .filter(|o| o.1.mood > 0.5 || o.1.mood > now.mood + 0.05)
                .max_by(|a, b| a.1.income.total_cmp(&b.1.income));
            if let Some((t, o)) = best
                && (o.income - now.income > 0.03 * now.income.abs() || now.mood < 0.4)
            {
                let n = format!("{:.0}", t * 100.0);
                let words = [("{city}", name), ("{n}", &n)];
                let step = Some((Command::SetTax { city, tax: t }, 0.0));
                add(self.tip("tax", c.cell, o.income - now.income, step, &words));
            }
            if c.crime > 0.2 && c.security < 0.9 {
                let to = (c.security + 0.2).min(1.0);
                let o = try_with(&|c| c.security = to);
                let n = format!("{:.0}", to * 100.0);
                let words = [("{city}", name), ("{n}", &n)];
                let guard = Command::SetSecurity { city, security: to };
                let more = o.income - now.income;
                add(self.tip("crime", c.cell, more, Some((guard, 0.0)), &words));
            }
        }

        if let Some(step) = self.pick_deposit(me, city)
            && let Command::Build {
                cell: Some(at),
                kind,
                ..
            } = step.0
        {
            let good = self.world.deposit[at as usize] as usize;
            let g = &self.content.goods[good];
            let amount = g.deposit.as_ref().map_or(0.0, |d| d.amount);
            let dug = amount * self.content.buildings[kind].harvest;
            let month = dug * self.price(c, good) * r.firms.state_sale * 30.0;
            let name_of = g.name.to_lowercase();
            let words = [("{city}", name), ("{good}", name_of.as_str())];
            add(self.tip("deposit", at, month, Some(plain(step)), &words));
        }
        for b in &c.buildings {
            let k = &self.content.buildings[b.kind];
            let works = !k.outputs.is_empty() || k.harvest > 0.0;
            let asset = Asset::Building(b.id);
            if works
                && b.firm.is_none()
                && b.size > 0
                && let Ok((firm, price)) = self.find_buyer(me, asset, false)
            {
                let firm = self.firm(firm).map_or("", |f| f.name.as_str());
                let (what, n) = (k.name.to_lowercase(), format!("{price:.0}"));
                let words = [
                    ("{city}", name),
                    ("{firm}", firm),
                    ("{what}", what.as_str()),
                    ("{n}", &n),
                ];
                let lease = false;
                let sell = Command::Privatise { asset, lease };
                // What it saves in upkeep.
                let month = self.upkeep(b) * 30.0;
                add(self.tip("sell", b.cell, month, Some((sell, 0.0)), &words));
            }
        }
    }

    fn firm_tips(&self, me: u8, add: &mut impl FnMut(Option<Tip>)) {
        let n = &self.nations[me as usize];
        let cell = self.capital(me);
        let mine = |c: &&(usize, &City)| c.1.owner == me;
        let cities: Vec<(usize, &City)> = self.cities.iter().enumerate().collect();
        let first = cities
            .iter()
            .filter(mine)
            .max_by(|a, b| a.1.population.total_cmp(&b.1.population));
        let Some(&(city, c)) = first else { return };
        let trades = &self.content.trades;
        let has = |t: usize| self.firms.iter().any(|f| f.nation == me && f.trade == t);
        let wish = |t: &usize| self.trade_wish(me, *t);
        let missing = (0..trades.len())
            .filter(|&t| !has(t) && wish(&t) > 0.0)
            .max_by(|a, b| wish(a).total_cmp(&wish(b)));
        if let Some(trade) = missing
            && c.population > 40.0
            && let Ok(price) = self.charter_price(me, trade)
        {
            let what = trades[trade].name.to_lowercase();
            let city = city as u32;
            let step = Some((Command::Charter { trade, city }, price));
            let words = [("{trade}", what.as_str()), ("{city}", c.name.as_str())];
            add(self.tip("charter", c.cell, 0.0, step, &words));
        }
        if !self.firms.iter().any(|f| f.nation == me) {
            return;
        }
        let eager = self.eagerness(me);
        if eager < 0.5 && n.firm_tax > 0.2 {
            let tax = ((n.firm_tax - 0.1) * 20.0).round() / 20.0;
            let step = Some((Command::SetFirmTax { tax }, 0.0));
            let (e, t) = (
                format!("{:.0}", eager * 100.0),
                format!("{:.0}", tax * 100.0),
            );
            add(self.tip("firm_tax", cell, 0.0, step, &[("{n}", &e), ("{tax}", &t)]));
        }
        let s = &n.support;
        let idle = s.grants.iter().all(|&g| g <= 0.0) || s.budget <= 0.0;
        if idle && !s.auto && n.last_month.running() > 0.0 {
            let share = s.budget.max(self.content.rules.support.budget);
            let auto = true;
            let step = Some((Command::SupportBudget { share, auto }, 0.0));
            add(self.tip("grants", cell, 0.0, step, &[]));
        }
    }

    /// The richest nation that would sign a trade deal.
    fn deal_tip(&self, me: u8) -> Option<Tip> {
        let acts = &self.content.rules.diplomacy.acts;
        let act = acts.iter().position(|a| a.effect == Effect::TradeDeal)?;
        let people = |n: u8| -> f64 {
            let own = self.cities.iter().filter(|c| c.owner == n);
            own.map(|c| c.population * c.power).sum()
        };
        let nation = (0..self.nations.len() as u8)
            .filter(|&n| self.can_act(me, n, act).is_ok())
            .filter(|&n| self.would_agree(me, n, &acts[act]).is_ok())
            .max_by(|&a, &b| people(a).total_cmp(&people(b)))?;
        // Half of the tariffs would go.
        let side = self.side(me, nation).map_or(0.0, |s| s.last.profit);
        let name = self.nations[nation as usize].name.as_str();
        let step = Some((Command::Diplomacy { nation, act }, acts[act].cost));
        let gain = side.max(0.0) * 0.1;
        self.tip(
            "deal",
            self.capital(nation),
            gain,
            step,
            &[("{nation}", name)],
        )
    }
}
