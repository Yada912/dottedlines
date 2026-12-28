//! What a government does for companies: grants for the trades it wants more
//! of, tax breaks, money for one company, and new companies on order.

use crate::firms::{Books, Firm};
use crate::game::*;
use crate::market::Parts;
use serde::{Deserialize, Serialize};

/// See `[support]` in `data/rules.toml`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupportRules {
    pub grant: f64,
    pub budget: f64,
    pub most_budget: f64,
    pub eager: f64,
    pub founders: f64,
    pub auto_grant: f64,
    pub auto_trades: usize,
    pub charter: f64,
    pub interest: f64,
    pub months: f64,
    pub stake: f64,
    pub gift_trust: f64,
}

/// What a government has promised to companies.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Support {
    /// For each trade, the share of the price of new things the state pays.
    pub grants: Vec<f64>,
    /// And the share of their tax they needn't pay.
    pub relief: Vec<f64>,
    /// The share of a month's income that grants may take.
    pub budget: f64,
    /// Picks the trades for grants by itself.
    pub auto: bool,
    /// Paid as grants this month.
    pub spent: f64,
}

/// How money goes to one company.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fund {
    Gift,
    /// Comes back month by month, with interest.
    Loan,
    /// Buys a part of all later profit.
    Stake,
}

impl Game {
    /// What grants may still cost this month.
    pub fn grant_room(&self, nation: u8) -> f64 {
        let n = &self.nations[nation as usize];
        let l = &n.last_month;
        let income = l.taxes + l.trade.max(0.0) + l.flights + l.works.max(0.0) + l.firms;
        (n.support.budget * income - n.support.spent)
            .min(n.money)
            .max(0.0)
    }

    pub fn grant(&self, nation: u8, trade: usize) -> f64 {
        let all = &self.nations[nation as usize].support.grants;
        all.get(trade).copied().unwrap_or(0.0)
    }

    /// The state's part of a price a company of this trade has to pay.
    pub(crate) fn aid(&self, nation: u8, trade: usize, cost: f64) -> f64 {
        (cost * self.grant(nation, trade)).min(self.grant_room(nation))
    }

    pub(crate) fn pay_aid(&mut self, nation: u8, aid: f64) {
        let n = &mut self.nations[nation as usize];
        n.money -= aid;
        n.support.spent += aid;
        n.this_month.support -= aid;
    }

    /// How ready the companies of one trade are to build.
    pub fn eager_in(&self, nation: u8, trade: usize) -> Parts {
        let mut parts = self.eager_parts(nation);
        let r = &self.content.rules;
        let s = &self.nations[nation as usize].support;
        let relief = s.relief.get(trade).copied().unwrap_or(0.0);
        let tax = self.nations[nation as usize].firm_tax;
        parts.push((
            "Grants for the trade",
            r.support.eager * self.grant(nation, trade),
        ));
        parts.push(("Tax break for the trade", r.firms.eager_tax * tax * relief));
        parts
    }

    pub(crate) fn set_support(&mut self, me: u8, trade: usize, grant: f64, relief: f64) -> Done {
        let count = self.content.trades.len();
        if trade >= count {
            return Err("No such trade".into());
        }
        let most = self.content.rules.support.grant;
        let s = &mut self.nations[me as usize].support;
        s.grants.resize(count, 0.0);
        s.relief.resize(count, 0.0);
        let grant = grant.clamp(0.0, most);
        // Choosing a grant by hand ends the choice by itself.
        s.auto &= s.grants[trade] == grant;
        s.grants[trade] = grant;
        s.relief[trade] = relief.clamp(0.0, 1.0);
        Ok(())
    }

    pub(crate) fn support_budget(&mut self, me: u8, share: f64, auto: bool) -> Done {
        let most = self.content.rules.support.most_budget;
        let s = &mut self.nations[me as usize].support;
        s.budget = share.clamp(0.0, most);
        s.auto = auto;
        if auto {
            self.pick_grants(me);
        }
        Ok(())
    }

    /// The part of its profit the state would get for this much money.
    pub fn stake_for(&self, firm: &Firm, amount: f64) -> f64 {
        amount / (self.firm_worth(firm.id).max(0.0) + amount).max(1.0)
    }

    pub(crate) fn fund_firm(&mut self, me: u8, id: u32, amount: f64, how: Fund) -> Done {
        let f = self.firm(id).filter(|f| f.nation == me);
        let f = f.ok_or("No such company")?.clone();
        if !(amount > 0.0 && amount.is_finite()) {
            return Err("How much?".into());
        }
        let r = self.content.rules.support;
        let stake = self.stake_for(&f, amount);
        if how == Fund::Stake && f.stake + stake > r.stake {
            return Err(format!(
                "The state can't hold more than {:.0}% of a company",
                r.stake * 100.0
            ));
        }
        if how == Fund::Loan && f.owes > 0.0 {
            return Err("It still pays back another loan".into());
        }
        let worth = self.firm_worth(id).max(500.0);
        self.pay(me, amount)?;
        let n = &mut self.nations[me as usize];
        n.this_month.support -= amount;
        if how == Fund::Gift {
            let more = r.gift_trust * (amount / worth).min(1.0);
            n.firm_trust = (n.firm_trust + more).min(1.0);
        }
        let f = self.firms.iter_mut().find(|f| f.id == id).unwrap();
        f.money += amount;
        match how {
            Fund::Gift => {}
            Fund::Loan => {
                f.owes = amount * (1.0 + r.interest * r.months / 12.0);
                f.instalment = f.owes / r.months;
            }
            Fund::Stake => f.stake += stake,
        }
        Ok(())
    }

    /// What the state pays to have a company started, or why it can't.
    pub fn charter_price(&self, me: u8, trade: usize) -> Result<f64, String> {
        let t = self.content.trades.get(trade).ok_or("No such trade")?;
        let have = self.firms.iter().filter(|f| f.nation == me).count();
        let most = self.content.rules.firms.most;
        if have >= most {
            return Err(format!("A nation has room for {most} companies"));
        }
        Ok(t.money * self.content.rules.support.charter)
    }

    pub(crate) fn charter(&mut self, me: u8, trade: usize, city: u32) -> Done {
        self.own_city(me, city)?;
        let price = self.charter_price(me, trade)?;
        self.pay(me, price)?;
        self.nations[me as usize].this_month.support -= price;
        self.open_firm(me, trade, city as usize);
        Ok(())
    }

    /// A company with a name of its own opens in a city.
    pub(crate) fn open_firm(&mut self, nation: u8, trade: usize, city: usize) {
        let t = &self.content.trades[trade];
        let start = self.rng.below(t.names.len());
        let t = &self.content.trades[trade];
        let (at, cell) = (&self.cities[city].name, self.cities[city].cell);
        let names = (0..t.names.len()).map(|i| &t.names[(start + i) % t.names.len()]);
        let mut names = names.map(|n| n.replace("{city}", at));
        let free = |n: &String| self.firms.iter().all(|f| f.name != *n);
        let name = names.find(free).unwrap_or_else(|| {
            // Every name is taken here, so this one gets a number.
            let first = t.names[start].replace("{city}", at);
            (2..)
                .map(|i| format!("{first} {i}"))
                .find(free)
                .expect("numbers don't run out")
        });
        let (money, what) = (t.money, t.name.to_lowercase());
        let id = self.new_id();
        let text = format!("{name}, a new company in {what}, opened its doors");
        self.firms.push(Firm {
            id,
            name,
            nation,
            trade,
            money,
            founded: self.day(),
            this_month: Books::default(),
            last_month: Books::default(),
            doing: "Looking for a first chance".into(),
            owes: 0.0,
            instalment: 0.0,
            stake: 0.0,
        });
        self.tell(nation, Tone::Info, cell, text);
    }

    /// Runs with the monthly books of companies: loans, the state's part of
    /// profits, and grants for the month to come.
    pub(crate) fn run_support(&mut self) {
        for f in &mut self.firms {
            let n = &mut self.nations[f.nation as usize];
            let left = f.last_month.profit() - f.last_month.tax;
            let part = left.max(0.0) * f.stake;
            // Nobody is driven out of business by its loan.
            let back = f.instalment.min(f.owes).min((f.money - part).max(0.0));
            f.owes -= back;
            f.money -= part + back;
            n.money += part + back;
            n.this_month.firms += part + back;
            if f.owes < 0.5 {
                (f.owes, f.instalment) = (0.0, 0.0);
            }
        }
        for me in 0..self.nations.len() as u8 {
            let s = &mut self.nations[me as usize].support;
            s.spent = 0.0;
            if s.auto {
                self.pick_grants(me);
            }
        }
    }

    /// Grants go to the trades the nation has least of.
    fn pick_grants(&mut self, me: u8) {
        let r = self.content.rules.support;
        let count = self.content.trades.len();
        let l = &self.nations[me as usize].last_month;
        let mut grants = vec![0.0; count];
        if l.running() - l.support > 0.0 {
            let mut order: Vec<(f64, usize)> = (0..count)
                .map(|t| (self.trade_wish(me, t), t))
                .filter(|w| w.0 > 0.0)
                .collect();
            order.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
            for (_, t) in order.into_iter().take(r.auto_trades) {
                grants[t] = r.auto_grant;
            }
        }
        self.nations[me as usize].support.grants = grants;
    }

    /// How much a nation misses a trade: its usual share against what stands.
    pub(crate) fn trade_wish(&self, me: u8, trade: usize) -> f64 {
        let t = &self.content.trades[trade];
        let mine = || self.cities.iter().filter(|c| c.owner == me);
        // Ships are no use without a place for them.
        if let Some(base) = t.ships
            && !mine().any(|c| c.building(base).is_some())
        {
            return 0.0;
        }
        let runs = |b: &&Building| t.builds.contains(&b.kind) && b.firm.is_some();
        let built = mine().flat_map(|c| &c.buildings).filter(runs).count();
        let same = |f: &&Firm| f.nation == me && f.trade == trade;
        let ships = self.firms.iter().filter(same);
        let ships: usize = ships.map(|f| self.firm_vehicles(f.id).count()).sum();
        t.weight / (1.0 + built as f64 + ships as f64 * 0.5)
    }
}
