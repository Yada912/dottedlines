//! Taxes of the whole nation, what they do, and where they weigh too much.

use crate::content::Role;
use crate::game::*;
use serde::{Deserialize, Serialize};

/// What a tax is taken from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Base {
    /// What people earn. The rate is `City.tax`.
    Wages,
    /// What people buy.
    Goods,
    /// Homes, and what companies have built.
    Property,
    /// Profit of companies. The rate is `Nation.firm_tax`.
    Profit,
    /// What foreign merchants sell.
    Visitors,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Levy {
    pub name: String,
    pub about: String,
    pub on: Base,
    pub rate: f64,
    pub most: f64,
    /// What a tax of 100% takes from each of these.
    #[serde(default)]
    pub mood: f64,
    #[serde(default)]
    pub wealth: f64,
    #[serde(default)]
    pub growth: f64,
    #[serde(default)]
    pub eager: f64,
    #[serde(default)]
    pub trade: f64,
    #[serde(default)]
    pub trust: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaxRules {
    pub goods: f64,
    pub homes: f64,
    pub most_local: f64,
    pub content: f64,
    pub unhappy: f64,
    pub step: f64,
    pub most_sales: f64,
}

/// What the nation comes to with a set of taxes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Forecast {
    /// All a month.
    pub income: f64,
    /// Averages over all people.
    pub mood: f64,
    pub wealth: f64,
    pub work: f64,
    pub crime: f64,
    /// A month.
    pub growth: f64,
    pub eager: f64,
}

impl Forecast {
    /// What gets better or worse, as text with whether it is good.
    pub fn against(&self, old: &Self) -> Vec<(String, bool)> {
        let of = |f: &Self| crate::advice::Outlook {
            income: f.income,
            growth: f.growth,
            work: f.work,
            wealth: f.wealth,
            mood: f.mood,
            crime: f.crime,
            ruled: 0.0,
        };
        let mut out = of(self).against(&of(old));
        let by = (self.eager - old.eager) * 100.0;
        if by.abs() >= 0.5 {
            out.push((format!("eager companies {by:+.0}%"), by > 0.0));
        }
        out
    }
}

/// How a place bears its taxes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Load {
    /// It could pay more and stay content.
    Room,
    Fine,
    /// People there are unhappy, and lower taxes would help.
    Heavy,
}

pub struct Place {
    pub city: u32,
    pub load: Load,
    /// A better share of the national rates, and what it brings.
    pub local: f64,
    pub change: Vec<(String, bool)>,
}

impl Game {
    pub fn levy_on(&self, on: Base) -> Option<usize> {
        self.content.rules.levy.iter().position(|l| l.on == on)
    }

    /// The national rate of a tax.
    pub fn levy_rate(&self, me: u8, levy: usize) -> f64 {
        let n = &self.nations[me as usize];
        match self.content.rules.levy[levy].on {
            Base::Profit => n.firm_tax,
            Base::Wages if !n.one_rate => {
                let mine = || self.cities.iter().filter(|c| c.owner == me);
                let people: f64 = mine().map(|c| c.population).sum();
                mine().map(|c| c.population * c.tax).sum::<f64>() / people.max(0.1)
            }
            _ => n.levies.get(levy).copied().unwrap_or(0.0),
        }
    }

    pub(crate) fn set_levy(&mut self, me: u8, levy: usize, rate: f64) -> Done {
        let l = self.content.rules.levy.get(levy).ok_or("No such tax")?;
        if !rate.is_finite() {
            return Err("Not a rate".into());
        }
        let (on, rate) = (l.on, rate.clamp(0.0, l.most));
        let n = &mut self.nations[me as usize];
        n.levies.resize(self.content.rules.levy.len(), 0.0);
        n.levies[levy] = rate;
        match on {
            Base::Profit => n.firm_tax = rate,
            Base::Wages => n.one_rate = true,
            _ => {}
        }
        self.share_levies(me);
        Ok(())
    }

    pub(crate) fn set_local(&mut self, me: u8, city: u32, local: f64) -> Done {
        let most = self.content.rules.taxes.most_local;
        let c = self.own_city(me, city)?;
        if !local.is_finite() {
            return Err("Not a share".into());
        }
        c.local = local.clamp(0.0, most);
        self.share_levies(me);
        Ok(())
    }

    /// Tells every city what its people pay.
    pub(crate) fn share_levies(&mut self, me: u8) {
        for i in 0..self.cities.len() {
            if self.cities[i].owner == me {
                self.cities[i].dues = self.dues(&self.cities[i]);
            }
        }
    }

    pub(crate) fn dues(&self, c: &City) -> Vec<f64> {
        let n = &self.nations[c.owner as usize];
        let levies = self.content.rules.levy.iter().enumerate();
        let of = |(i, l): (usize, &Levy)| match l.on {
            Base::Goods | Base::Property => {
                (n.levies.get(i).copied().unwrap_or(0.0) * c.local).min(l.most)
            }
            _ => 0.0,
        };
        levies.map(of).collect()
    }

    /// The sum over the taxes a city pays, besides the one on wages.
    pub(crate) fn dues_take(&self, c: &City, what: impl Fn(&Levy) -> f64) -> f64 {
        let levies = self.content.rules.levy.iter().zip(&c.dues);
        levies.map(|(l, rate)| what(l) * rate).sum()
    }

    /// What a tax is taken from in a city, per day.
    pub fn tax_base(&self, c: &City, on: Base) -> f64 {
        let r = &self.content.rules;
        let honest = (1.0 - 0.5 * c.crime) * (1.0 + r.govern.tax * c.ruled);
        honest
            * match on {
                Base::Wages => {
                    let wealth = 0.4 + 0.4 * c.comfort_met + 0.7 * c.power;
                    c.population * r.city.tax_base * wealth
                }
                Base::Goods => c.population * r.taxes.goods * c.power * (0.3 + 0.7 * c.comfort_met),
                Base::Property => {
                    let own = |b: &&Building| b.firm.is_some() && !b.leased;
                    let works = c.buildings.iter().filter(own);
                    let works: f64 = works.map(|b| self.building_value(b)).sum();
                    (c.population * r.taxes.homes * c.power + works) / DAYS_PER_YEAR
                }
                Base::Profit | Base::Visitors => 0.0,
            }
    }

    /// What a tax brings in a month as things are.
    pub fn levy_income(&self, me: u8, levy: usize) -> f64 {
        let on = self.content.rules.levy[levy].on;
        let n = &self.nations[me as usize];
        let mine = self.cities.iter().filter(|c| c.owner == me);
        match on {
            Base::Profit => {
                let mine = self.firms.iter().filter(|f| f.nation == me);
                mine.map(|f| f.last_month.tax).sum()
            }
            Base::Visitors => n.last_month.tariffs,
            Base::Wages => mine.map(|c| self.tax_base(c, on) * c.tax * 30.0).sum(),
            _ => mine
                .map(|c| self.tax_base(c, on) * c.dues[levy] * 30.0)
                .sum(),
        }
    }

    /// Where the nation would end up with other rates.
    pub fn tax_forecast(&self, me: u8, change: Option<(usize, f64)>) -> Forecast {
        let levies = &self.content.rules.levy;
        let mut f = Forecast {
            eager: self.eagerness(me),
            ..Default::default()
        };
        let (mut people, mut born) = (0.0, 0.0);
        for c in self.cities.iter().filter(|c| c.owner == me) {
            let mut c = c.clone();
            if let Some((i, rate)) = change {
                match levies[i].on {
                    Base::Wages => c.tax = (rate * c.local).min(levies[i].most),
                    Base::Goods | Base::Property => {
                        c.dues[i] = (rate * c.local).min(levies[i].most)
                    }
                    _ => {}
                }
            }
            let o = self.outlook(&c);
            f.income += o.income;
            f.mood += o.mood * c.population;
            f.wealth += o.wealth * c.population;
            f.work += o.work * c.population;
            f.crime += o.crime * c.population;
            born += o.growth * c.population;
            people += c.population;
        }
        for x in [&mut f.mood, &mut f.wealth, &mut f.work, &mut f.crime] {
            *x /= people.max(0.1);
        }
        f.growth = born / people.max(0.1);
        for (i, l) in levies.iter().enumerate() {
            let now = self.levy_rate(me, i);
            let rate = change.filter(|c| c.0 == i).map_or(now, |c| c.1);
            if matches!(l.on, Base::Profit | Base::Visitors) {
                // Fewer merchants come and companies earn less when it is high.
                let left = |r: f64| (1.0 - l.trade * r).max(0.0) * r;
                f.income += self.levy_income(me, i) * left(rate) / left(now).max(0.01);
            }
            f.eager -= l.eager * (rate - now);
        }
        f.eager = f.eager.clamp(0.0, 1.0);
        f
    }

    /// Every city with how it bears its taxes, those to change first.
    pub fn tax_places(&self, me: u8) -> Vec<Place> {
        let r = &self.content.rules.taxes;
        let mut all: Vec<(f64, Place)> = Vec::new();
        for (i, c) in self.cities.iter().enumerate() {
            if c.owner != me {
                continue;
            }
            let now = self.outlook(c);
            let with = |local: f64| {
                let mut c = c.clone();
                let by = local / c.local.max(0.05);
                c.tax = (c.tax * by).min(0.6);
                c.local = local;
                c.dues = self.dues(&c);
                self.outlook(&c)
            };
            let up = (c.local + r.step).min(r.most_local);
            let down = (c.local - r.step).max(0.0);
            let (more, less) = (with(up), with(down));
            let (load, local, to) = if now.mood < r.unhappy && less.mood > now.mood + 0.005 {
                (Load::Heavy, down, less)
            } else if more.mood > r.content && up > c.local && more.income > now.income + 1.0 {
                (Load::Room, up, more)
            } else {
                (Load::Fine, c.local, now)
            };
            let weight = match load {
                Load::Heavy => 1e9 + c.population,
                Load::Room => 1e3 + to.income - now.income,
                Load::Fine => 0.0,
            };
            let place = Place {
                city: i as u32,
                load,
                local,
                change: to.against(&now),
            };
            all.push((weight, place));
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.city.cmp(&b.1.city)));
        all.into_iter().map(|p| p.1).collect()
    }

    /// The government's own choice of rates, once a month.
    pub(crate) fn steer_levies(&mut self, me: u8) {
        let r = self.content.rules.taxes;
        let n = &self.nations[me as usize];
        let (short, eager, tax) = (n.last_month.running() < 0.0, self.eagerness(me), n.firm_tax);
        let rich = n.last_month.running() > 0.3 * n.last_month.taxes;
        if let Some(i) = self.levy_on(Base::Profit) {
            let to = match () {
                _ if eager < 0.5 && tax > 0.1 => tax - 0.05,
                _ if short && eager > 0.8 => tax + 0.05,
                _ => tax,
            };
            if to != tax && self.set_levy(me, i, to).is_ok() {
                self.log(me, format!("Set company tax to {:.0}%", to * 100.0));
            }
        }
        if let Some(i) = self.levy_on(Base::Goods) {
            let now = self.levy_rate(me, i);
            let to = match () {
                _ if short => (now + 0.02).min(r.most_sales),
                _ if rich => (now - 0.02).max(0.0),
                _ => now,
            };
            if to != now && self.set_levy(me, i, to).is_ok() {
                self.log(me, format!("Set sales tax to {:.0}%", to * 100.0));
            }
        }
    }

    /// Part of the work in the nation that companies give, 0 to 1.
    pub(crate) fn private_work(&self, c: &City) -> f64 {
        let own = c.buildings.iter().filter(|b| b.firm.is_some());
        let jobs = own.map(|b| self.content.buildings[b.kind].jobs * b.size as f64);
        let seek = c.population * self.content.rules.market.workers;
        (jobs.sum::<f64>() / seek.max(0.1)).min(1.0)
    }

    /// What customers bring to a building in a day.
    pub(crate) fn custom(&self, c: &City, b: &Building) -> f64 {
        let k = &self.content.buildings[b.kind];
        let r = &self.content.rules.firms;
        let size = b.size as f64;
        let busy = match k.customers > 0.0 {
            true => (c.population / (k.customers * size).max(0.1)).min(1.0),
            false => 1.0,
        };
        let skill = match b.firm {
            Some(_) => 1.0,
            None if k.customers > 0.0 => r.state_sale / r.sale,
            None => 0.0,
        };
        k.earns * size * c.power * busy * skill
    }

    /// How well banks lend to companies, 0 to 1.
    pub(crate) fn banking(&self, me: u8) -> f64 {
        let mine = || self.cities.iter().filter(|c| c.owner == me);
        let people: f64 = mine().map(|c| c.population).sum();
        let serves = |b: &Building| {
            let k = &self.content.buildings[b.kind];
            (k.role == Role::Bank) as u8 as f64 * k.customers * b.size as f64
        };
        let served: f64 = mine().flat_map(|c| &c.buildings).map(serves).sum();
        (served / people.max(1.0)).min(1.0)
    }
}
