//! Tips beyond a single city: bases, warships, technology, new cities and taxes.

use crate::advice::Tip;
use crate::content::{Class, Domain, Mode, Role};
use crate::game::*;
use crate::grid::NONE;
use crate::taxes::{Base, Load};
use crate::tech::NATION_STATS;
use crate::units::{Order, Unit};

impl Game {
    pub(crate) fn wide_tips(&self, me: u8, add: &mut impl FnMut(Option<Tip>)) {
        if self.cities.iter().any(|c| c.owner == me) {
            add(self.base_tip(me));
            add(self.escort_tip(me));
            add(self.study_tip(me));
            add(self.city_tip(me));
            add(self.bank_tip(me));
            self.tax_tips(me, add);
        }
    }

    /// The largest place that no base could help in time.
    fn base_tip(&self, me: u8) -> Option<Tip> {
        let far = self.content.rules.policy.guards_km;
        let bases = self.military_bases(me);
        let kinds = &self.content.buildings;
        let army = |b: usize| {
            let units = &self.content.units;
            units
                .iter()
                .any(|u| u.from == b && u.domain == Domain::Land)
        };
        let known = |b: usize| self.science(me).has(kinds[b].tech);
        let kind = (0..kinds.len())
            .filter(|&b| kinds[b].role == Role::Military && army(b) && known(b))
            .min_by(|&a, &b| kinds[a].cost.total_cmp(&kinds[b].cost))?;
        let open = |c: &&(usize, &City)| {
            let near = |b: &(u32, usize)| self.km_between(self.cities[b.0 as usize].pos, c.1.pos);
            c.1.owner == me && c.1.population > 20.0 && bases.iter().all(|b| near(b) > far)
        };
        let all: Vec<(usize, &City)> = self.cities.iter().enumerate().collect();
        let (city, c) = all
            .iter()
            .filter(open)
            .filter(|c| self.building_site(me, c.0 as u32, kind, None).is_ok())
            .max_by(|a, b| a.1.population.total_cmp(&b.1.population))?;
        let build = Command::Build {
            city: *city as u32,
            kind,
            cell: None,
            at: None,
        };
        let what = kinds[kind].name.to_lowercase();
        let words = [
            ("{city}", c.name.as_str()),
            ("{what}", what.as_str()),
            ("{n}", &format!("{far:.0}")),
        ];
        let step = Some((build, kinds[kind].cost));
        self.tip("base", c.cell, 0.0, step, &words)
    }

    /// A route where merchants are lost, and what would guard it.
    fn escort_tip(&self, me: u8) -> Option<Tip> {
        let mine = |c: u32| c != NONE && self.cities[c as usize].owner == me;
        let lane = self
            .lanes
            .iter()
            .filter(|l| l.mode == Mode::Sea && l.open && (mine(l.a) || mine(l.b)))
            .filter(|l| self.is_risky(l) && self.guards_of(l.id).next().is_none())
            .max_by(|a, b| a.danger.total_cmp(&b.danger))?;
        let [a, b] = [lane.a, lane.b].map(|c| self.cities[c as usize].name.as_str());
        let words = [("{a}", a), ("{b}", b)];
        let cell = lane.path[lane.path.len() / 2];
        let pos = self.world.grid.pos[cell as usize];
        let warship = |u: &&Unit| {
            let k = self.kind_of(u);
            u.owner == me && k.class == Class::Warship && k.domain == Domain::Sea
        };
        let near = self
            .units
            .iter()
            .filter(warship)
            .filter(|u| !matches!(u.order, Order::Convoy(_)) && self.can_convoy(u, lane.id).is_ok())
            .min_by(|a, b| {
                let far = |u: &Unit| self.km_between(u.pos, pos);
                far(a).total_cmp(&far(b))
            });
        if let Some(u) = near {
            let order = Command::Order {
                units: vec![u.id],
                order: Order::Convoy(lane.id),
                at: None,
            };
            return self.tip("escort", cell, 0.0, Some((order, 0.0)), &words);
        }
        // No ship yet: raise the cheapest one, or build a yard for it.
        let designs = &self.science(me).designs;
        let ship = (0..designs.len())
            .filter(|&d| {
                let k = self.standard(me, d);
                k.class == Class::Warship && k.domain == Domain::Sea
            })
            .min_by(|&a, &b| {
                let cost = |d| self.standard(me, d).cost;
                cost(a).total_cmp(&cost(b))
            })?;
        let k = self.standard(me, ship);
        let own = (0..self.cities.len() as u32).filter(|&c| mine(c));
        let raise = own.clone().find_map(|city| {
            self.can_raise(me, city, ship, None).ok()?;
            let raise = Command::Raise {
                city,
                kind: ship,
                cell: None,
                at: None,
                full: false,
            };
            Some((raise, k.cost))
        });
        let build = || {
            own.clone().find_map(|city| {
                self.building_site(me, city, k.from, None).ok()?;
                let build = Command::Build {
                    city,
                    kind: k.from,
                    cell: None,
                    at: None,
                };
                Some((build, self.content.buildings[k.from].cost))
            })
        };
        self.tip("warship", cell, 0.0, raise.or_else(build), &words)
    }

    /// The technology that brings the economy the most for its price.
    fn study_tip(&self, me: u8) -> Option<Tip> {
        let s = self.science(me);
        if s.projects.len() >= self.content.rules.tech.teams {
            return None;
        }
        let l = &self.nations[me as usize].last_month;
        // What each stat works on. Building and research bring no money at once.
        let worth = |stat: &str| match stat {
            "factories" => 0.5 * l.works + 0.3 * l.firms,
            "mines" => 0.5 * l.works + 0.3 * l.firms,
            "transport" => l.trade + 0.3 * l.firms,
            "farms" => 0.15 * l.taxes,
            _ => 0.02 * l.taxes,
        };
        let gain = |t: &crate::tech::Tech| -> f64 {
            let stats = t.nation.iter();
            stats.map(|(s, by)| worth(s).max(0.0) * (by - 1.0)).sum()
        };
        let year = self.year();
        let (i, more) = self
            .content
            .techs
            .iter()
            .enumerate()
            .filter(|(i, t)| !s.known[*i] && !t.nation.is_empty() && t.year <= year + 4)
            .filter(|(i, t)| {
                let ready = t.needs.iter().all(|&n| s.known[n]);
                ready && s.projects.iter().all(|p| p.tech != *i)
            })
            .map(|(i, t)| (i, gain(t)))
            .max_by(|a, b| {
                let of = |x: &(usize, f64)| x.1 / self.tech_cost(me, x.0).0.max(1.0);
                of(a).total_cmp(&of(b)).then(b.0.cmp(&a.0))
            })?;
        let t = &self.content.techs[i];
        let does: Vec<String> = NATION_STATS
            .iter()
            .filter_map(|s| {
                let by = (t.nation.get(*s)? - 1.0) * 100.0;
                Some(match *s {
                    "build" => format!("building {by:+.0}%"),
                    "transport" => format!("speed of vehicles {by:+.0}%"),
                    s => format!("{s} {by:+.0}%"),
                })
            })
            .collect();
        let words = [("{tech}", t.name.as_str()), ("{n}", &does.join(", "))];
        let step = Command::Research {
            tech: i,
            now: false,
        };
        let cost = self.tech_cost(me, i).0;
        self.tip("study", self.capital(me), more, Some((step, cost)), &words)
    }

    /// Land of its own that would carry another city.
    fn city_tip(&self, me: u8) -> Option<Tip> {
        let queue = &self.nations[me as usize].queue;
        let founds = |c: &Command| matches!(c, Command::FoundCity { .. });
        if queue.iter().any(|p| founds(&p.command)) {
            return None;
        }
        let cell = self.best_site(me)?;
        // About what a village pays once it has grown into a town.
        let c = City {
            population: 40.0,
            ..self.cities.iter().find(|c| c.owner == me)?.clone()
        };
        let gain = self.tax_income(&c) * 30.0;
        let found = Command::FoundCity { cell, at: None };
        let step = Some((found, self.city_cost(me)));
        self.tip("found", cell, gain, step, &[])
    }

    fn bank_tip(&self, me: u8) -> Option<Tip> {
        let kinds = &self.content.buildings;
        let bank = kinds.iter().position(|k| k.role == Role::Bank)?;
        let served = self.banking(me);
        let all = (0..self.cities.len() as u32).filter(|&c| self.cities[c as usize].owner == me);
        let city = all
            .filter(|&c| self.cities[c as usize].population > 0.6 * kinds[bank].customers)
            .filter(|&c| self.cities[c as usize].building(bank).is_none())
            .max_by(|&a, &b| {
                let of = |c: u32| self.cities[c as usize].population;
                of(a).total_cmp(&of(b))
            })?;
        if served > 0.5 {
            return None;
        }
        let build = Command::Build {
            city,
            kind: bank,
            cell: None,
            at: None,
        };
        let c = &self.cities[city as usize];
        let n = format!("{:.0}", served * 100.0);
        let words = [("{city}", c.name.as_str()), ("{n}", &n)];
        let step = Some((build, kinds[bank].cost));
        self.tip("bank", c.cell, 0.0, step, &words)
    }

    fn tax_tips(&self, me: u8, add: &mut impl FnMut(Option<Tip>)) {
        let first = self.tax_places(me).into_iter().next();
        if let Some(p) = first.filter(|p| p.load == Load::Heavy) {
            let c = &self.cities[p.city as usize];
            let local = p.local;
            let step = Command::SetLocalTax {
                city: p.city,
                local,
            };
            let n = format!("{:.0}", local * 100.0);
            let words = [("{city}", c.name.as_str()), ("{n}", &n)];
            add(self.tip("relief", c.cell, 0.0, Some((step, 0.0)), &words));
        }
        // Short of money with content people: a small sales tax is felt least.
        let short = self.nations[me as usize].last_month.running() < 0.0;
        if let Some(levy) = self.levy_on(Base::Goods).filter(|_| short) {
            let now = self.levy_rate(me, levy);
            let rate = now + 0.03;
            if rate <= self.content.rules.taxes.most_sales + 1e-9 {
                let (old, new) = (
                    self.tax_forecast(me, None),
                    self.tax_forecast(me, Some((levy, rate))),
                );
                if new.mood > self.content.rules.taxes.unhappy {
                    let n = format!("{:.0}", rate * 100.0);
                    let step = Some((Command::SetLevy { levy, rate }, 0.0));
                    let more = new.income - old.income;
                    let cell = self.capital(me);
                    add(self.tip("sales", cell, more, step, &[("{n}", &n)]));
                }
            }
        }
    }
}
