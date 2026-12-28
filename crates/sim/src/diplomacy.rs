//! What nations are to each other: trade between them, treaties, embargoes and
//! the steps that calm things down or stir them up.

use crate::autopilot::TREATIES;
use crate::game::*;
use crate::market::Parts;
use serde::{Deserialize, Serialize};

/// See `[diplomacy]` in `data/rules.toml`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiplomacyRules {
    pub deal_tariff: f64,
    pub deal_rest: f64,
    pub pact_rest: f64,
    pub alliance_rest: f64,
    pub embargo_rest: f64,
    pub break_trust: f64,
    pub no_cause: f64,
    pub cause_days: u64,
    pub offer_days: u64,
    pub bow: f64,
    pub tribute: f64,
    pub acts: Vec<Act>,
}

/// What a step does.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// Only words: trust goes up or down.
    Words,
    /// The price goes to the other nation.
    Gift,
    TradeDeal,
    Pact,
    Alliance,
    Embargo,
    LiftEmbargo,
    /// Sends their spies home.
    Expel,
    /// Pay, or give a reason for war.
    Ultimatum,
}

/// A step in diplomacy.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Act {
    pub name: String,
    pub about: String,
    pub effect: Effect,
    #[serde(default)]
    pub cost: f64,
    /// How much their trust changes.
    #[serde(default)]
    pub trust: f64,
    /// Days until it can be done again.
    pub days: u64,
    /// The trust they need to agree.
    #[serde(default)]
    pub needs: Option<f64>,
}

impl Act {
    /// Whether it makes things worse.
    pub fn harsh(&self) -> bool {
        self.trust < 0.0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum Treaty {
    Trade,
    Pact,
    Alliance,
}

impl Treaty {
    pub const ALL: [Treaty; 3] = [Treaty::Trade, Treaty::Pact, Treaty::Alliance];

    pub fn name(self) -> &'static str {
        match self {
            Treaty::Trade => "Trade deal",
            Treaty::Pact => "Pact not to attack",
            Treaty::Alliance => "Alliance",
        }
    }
}

/// What one nation got out of trade with another in a month.
#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize)]
pub struct Ledger {
    /// Worth of what its merchants sold there, and people paid to fly there.
    pub sales: f64,
    /// What the state's merchants earned by it, and what companies did.
    pub profit: f64,
    pub firms: f64,
    /// Tariffs it took from their merchants.
    pub tariffs: f64,
}

/// How one nation deals with another.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Side {
    pub now: Ledger,
    pub last: Ledger,
    pub embargo: bool,
    /// Until this day it has a reason for war that others accept.
    pub cause: u64,
    /// When it last took each step.
    done: Vec<(usize, u64)>,
    /// What changed their trust in it lately: day, words, by how much.
    pub notes: Vec<(u64, String, f64)>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Signed {
    pub a: u8,
    pub b: u8,
    pub kind: Treaty,
    pub since: u64,
}

/// A computer nation's proposal to a player.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Offer {
    pub from: u8,
    pub to: u8,
    pub act: usize,
    pub until: u64,
}

impl Game {
    /// How `me` deals with `them`.
    pub fn side(&self, me: u8, them: u8) -> Option<&Side> {
        self.sides
            .get(me as usize * self.nations.len() + them as usize)
    }

    fn side_mut(&mut self, me: u8, them: u8) -> &mut Side {
        let n = self.nations.len();
        self.sides.resize_with(n * n, Side::default);
        &mut self.sides[me as usize * n + them as usize]
    }

    /// Writes down what a delivery to another nation brought.
    pub(crate) fn book(&mut self, me: u8, them: u8, add: Ledger) {
        let l = &mut self.side_mut(me, them).now;
        l.sales += add.sales;
        l.profit += add.profit;
        l.firms += add.firms;
        l.tariffs += add.tariffs;
    }

    pub fn has_treaty(&self, a: u8, b: u8, kind: Treaty) -> bool {
        self.treaties(a, b).any(|t| t.kind == kind)
    }

    pub fn treaties(&self, a: u8, b: u8) -> impl Iterator<Item = &Signed> {
        let of = move |t: &&Signed| (t.a, t.b) == (a, b) || (t.a, t.b) == (b, a);
        self.signed.iter().filter(of)
    }

    pub fn embargo(&self, a: u8, b: u8) -> bool {
        let one = |a, b| self.side(a, b).is_some_and(|s| s.embargo);
        a != b && (one(a, b) || one(b, a))
    }

    /// The share of the trade between two nations that war or an embargo stops.
    pub fn trade_cut(&self, a: u8, b: u8) -> f64 {
        if self.embargo(a, b) {
            1.0
        } else {
            self.war_cut(a, b)
        }
    }

    /// The part of a sale that `host` takes from merchants of `from`.
    pub fn tariff(&self, host: u8, from: u8) -> f64 {
        let levy = self.levy_on(crate::taxes::Base::Visitors);
        let usual = levy.map_or(0.0, |i| self.levy_rate(host, i));
        match self.has_treaty(host, from, Treaty::Trade) {
            true => usual * self.content.rules.diplomacy.deal_tariff,
            false => usual,
        }
    }

    /// Whether troops may stand on another nation's land.
    pub(crate) fn may_enter(&self, me: u8, owner: u8) -> bool {
        me == owner || self.at_war(me, owner) || self.has_treaty(me, owner, Treaty::Alliance)
    }

    /// Where trust comes to rest when nothing happens, and why.
    pub fn rest_parts(&self, me: u8, them: u8) -> Parts {
        let r = &self.content.rules.diplomacy;
        let mut parts = Vec::new();
        for t in self.treaties(me, them) {
            parts.push(match t.kind {
                Treaty::Trade => ("Trade deal", r.deal_rest),
                Treaty::Pact => ("Pact not to attack", r.pact_rest),
                Treaty::Alliance => ("Alliance", r.alliance_rest),
            });
        }
        if self.embargo(me, them) {
            parts.push(("Embargo", r.embargo_rest));
        }
        // Tariffs far from what is usual are noticed.
        if let Some(i) = self.levy_on(crate::taxes::Base::Visitors) {
            let l = &self.content.rules.levy[i];
            let by = l.trust * (l.rate - self.levy_rate(them, i));
            if by.abs() >= 0.5 {
                parts.push(("Their tariffs", by));
            }
        }
        let shared = self.enemies(me);
        if self.enemies(them).iter().any(|e| shared.contains(e)) {
            parts.push(("A shared enemy", r.deal_rest));
        }
        parts
    }

    /// Changes trust and remembers why.
    pub(crate) fn note(&mut self, them: u8, me: u8, by: f64, text: &str) {
        self.change_trust(them, me, by);
        let day = self.day();
        let notes = &mut self.side_mut(me, them).notes;
        notes.insert(0, (day, text.to_owned(), by));
        notes.truncate(6);
    }

    /// Whether they would agree, and what stands in the way.
    pub fn would_agree(&self, me: u8, them: u8, act: &Act) -> Result<(), String> {
        let Some(needs) = act.needs else {
            return Ok(());
        };
        let trust = self.trust(them, me);
        // The weaker side likes to have a strong friend.
        let edge = self.strength(me) / self.strength(them);
        let needs = needs - 12.0 * libm::log(edge.clamp(0.4, 2.5));
        if trust >= needs {
            return Ok(());
        }
        Err(format!(
            "They would refuse. Their trust is {trust:+.0} and has to be {needs:+.0}"
        ))
    }

    /// Whether a step can be taken now.
    pub fn can_act(&self, me: u8, them: u8, act: usize) -> Done {
        let a = self.content.rules.diplomacy.acts.get(act);
        let a = a.ok_or("No such step")?;
        let there = self.nations.get(them as usize);
        if me == them || there.is_none_or(|n| !n.started || n.fallen) {
            return Err("There is nobody to talk to".into());
        }
        if self.at_war(me, them) {
            return Err("You are at war. Offer peace first".into());
        }
        let has = |k| self.has_treaty(me, them, k);
        let mine = self.side(me, them).is_some_and(|s| s.embargo);
        match a.effect {
            Effect::TradeDeal if has(Treaty::Trade) => return Err("You have one already".into()),
            Effect::Pact if has(Treaty::Pact) => return Err("You have one already".into()),
            Effect::Alliance if has(Treaty::Alliance) => {
                return Err("You are allies already".into());
            }
            Effect::Alliance if !has(Treaty::Pact) => {
                return Err("Sign a pact not to attack each other first".into());
            }
            Effect::TradeDeal if self.embargo(me, them) => {
                return Err("There is an embargo between you".into());
            }
            Effect::Embargo if mine => return Err("You have one already".into()),
            Effect::LiftEmbargo if !mine => return Err("You have none".into()),
            Effect::Ultimatum if has(Treaty::Pact) || has(Treaty::Alliance) => {
                return Err("End your treaties with them first".into());
            }
            _ => {}
        }
        let last = self
            .side(me, them)
            .and_then(|s| s.done.iter().find(|d| d.0 == act));
        if let Some(&(_, day)) = last
            && self.day() < day + a.days
        {
            let left = day + a.days - self.day();
            return Err(format!("You can do that again in {left} days"));
        }
        if self.nations[me as usize].money < a.cost {
            return Err(format!("It costs ${:.0}", a.cost));
        }
        Ok(())
    }

    pub(crate) fn act(&mut self, me: u8, them: u8, act: usize) -> Done {
        self.can_act(me, them, act)?;
        let a = self.content.rules.diplomacy.acts[act].clone();
        let r = &self.content.rules.diplomacy;
        let (days, bow, tribute, tense) = (r.cause_days, r.bow, r.tribute, r.break_trust);
        let day = self.day();
        // They asked for it themselves.
        let asked = |o: &Offer| (o.from, o.to, o.act) == (them, me, act);
        let asked = self.offers.iter().any(asked);
        let done = &mut self.side_mut(me, them).done;
        done.retain(|d| d.0 != act);
        done.push((act, day));
        let ai = self.nations[them as usize].ai;
        if a.needs.is_some() && !asked {
            if !ai {
                let until = day + self.content.rules.diplomacy.offer_days;
                let (from, to) = (me, them);
                self.offers.push(Offer {
                    from,
                    to,
                    act,
                    until,
                });
                let name = &self.nations[me as usize].name;
                let text = format!("{name} offers: {}", a.name.to_lowercase());
                self.tell(them, Tone::Info, self.seat(me), text);
                return Ok(());
            }
            self.would_agree(me, them, &a)?;
        }
        self.offers
            .retain(|o| (o.from, o.to, o.act) != (them, me, act));
        self.pay(me, a.cost)?;
        self.nations[me as usize].this_month.building -= a.cost;
        self.note(them, me, a.trust, &a.name);
        let names = [me, them].map(|n| self.nations[n as usize].name.clone());
        let (here, there) = (self.seat(me), self.seat(them));
        let sign = match a.effect {
            Effect::TradeDeal => Some(Treaty::Trade),
            Effect::Pact => Some(Treaty::Pact),
            Effect::Alliance => Some(Treaty::Alliance),
            _ => None,
        };
        let mut say = (a.name.clone(), a.name.to_lowercase());
        if let Some(kind) = sign {
            self.signed.push(Signed {
                a: me,
                b: them,
                kind,
                since: day,
            });
            self.note(me, them, a.trust, &a.name);
            say = (format!("{} signed", kind.name()), say.1);
        }
        match a.effect {
            Effect::Gift => self.nations[them as usize].money += a.cost,
            Effect::Embargo => {
                self.side_mut(me, them).embargo = true;
                self.signed.retain(|t| {
                    !(t.kind == Treaty::Trade && [(me, them), (them, me)].contains(&(t.a, t.b)))
                });
            }
            Effect::LiftEmbargo => self.side_mut(me, them).embargo = false,
            Effect::Expel => self.shrink_network(them, me, 0.35),
            Effect::Ultimatum => {
                let weak = self.strength(me) / self.strength(them) >= bow;
                let pays = weak && ai;
                if pays {
                    let sum = self.nations[them as usize].money.max(0.0) * tribute;
                    self.nations[them as usize].money -= sum;
                    self.nations[me as usize].money += sum;
                    say.0 = format!("They give in and pay ${sum:.0}");
                } else {
                    self.side_mut(me, them).cause = day + days;
                    self.change_trust(me, them, tense * 0.5);
                    say.0 = "They refuse. You have a reason for war now".into();
                }
            }
            _ => {}
        }
        let tone = if a.harsh() { Tone::Bad } else { Tone::Good };
        self.tell(me, tone, there, format!("{}: {}", names[1], say.0));
        self.tell(them, tone, here, format!("{}: {}", names[0], say.1));
        Ok(())
    }

    pub(crate) fn decline(&mut self, me: u8, from: u8) -> Done {
        let before = self.offers.len();
        self.offers.retain(|o| (o.from, o.to) != (from, me));
        if self.offers.len() == before {
            return Err("They have not offered anything".into());
        }
        self.note(from, me, -2.0, "Turned down an offer");
        Ok(())
    }

    pub(crate) fn end_treaty(&mut self, me: u8, with: u8, kind: Treaty) -> Done {
        if !self.has_treaty(me, with, kind) {
            return Err("There is no such treaty".into());
        }
        // An alliance stands on the pact.
        let falls = |k: Treaty| k == kind || (kind == Treaty::Pact && k == Treaty::Alliance);
        self.signed
            .retain(|t| !(falls(t.kind) && [(me, with), (with, me)].contains(&(t.a, t.b))));
        if !self.has_treaty(me, with, Treaty::Alliance) {
            self.send_home(me, with);
        }
        let by = self.content.rules.diplomacy.break_trust * 0.5;
        self.note(with, me, by, "Ended a treaty");
        let name = &self.nations[me as usize].name;
        let text = format!("{name} ended the {}", kind.name().to_lowercase());
        let cell = self.seat(me);
        self.tell(with, Tone::Bad, cell, text);
        Ok(())
    }

    /// What a declaration of war does to treaties and to everyone else.
    /// `called` is for allies who only come to help.
    pub(crate) fn war_shocks(&mut self, me: u8, on: u8, called: bool) {
        let r = &self.content.rules.diplomacy;
        let (broken, without) = (r.break_trust, r.no_cause);
        let betrayed = self.has_treaty(me, on, Treaty::Pact);
        self.signed
            .retain(|t| ![(me, on), (on, me)].contains(&(t.a, t.b)));
        self.offers
            .retain(|o| ![(me, on), (on, me)].contains(&(o.from, o.to)));
        let reason = called || self.side(me, on).is_some_and(|s| s.cause > self.day());
        for n in 0..self.nations.len() as u8 {
            if n == me || n == on || !self.nations[n as usize].started {
                continue;
            }
            if betrayed {
                self.note(n, me, broken, "Attacked in spite of a pact");
            } else if !reason && !self.at_war(n, on) {
                self.note(n, me, without, "Started a war without a reason");
            }
        }
    }

    /// Allies come to help the nation that was attacked.
    pub(crate) fn call_allies(&mut self, attacked: u8, by: u8) {
        for n in 0..self.nations.len() as u8 {
            let ally = self.has_treaty(n, attacked, Treaty::Alliance);
            let stuck = self.has_treaty(n, by, Treaty::Pact) || self.at_war(n, by);
            if !ally || n == by || stuck || self.nations[n as usize].fallen {
                continue;
            }
            if self.nations[n as usize].ai {
                let _ = self.join_war(n, by);
            } else {
                // They have every reason to join in.
                let until = self.day() + self.content.rules.diplomacy.cause_days;
                self.side_mut(n, by).cause = until;
                let names = [attacked, by].map(|n| self.nations[n as usize].name.clone());
                let text = format!("Your ally {} was attacked by {}", names[0], names[1]);
                let cell = self.seat(attacked);
                self.tell(n, Tone::Bad, cell, text);
            }
        }
    }

    /// A month is over: ledgers turn a page, and computer nations take a step.
    pub(crate) fn run_diplomacy(&mut self) {
        let day = self.day();
        let nations = &self.nations;
        self.offers.retain(|o| {
            let from = &nations[o.from as usize];
            o.until > day && !from.fallen
        });
        self.signed.retain(|t| {
            let gone = |n: u8| nations[n as usize].fallen;
            !gone(t.a) && !gone(t.b)
        });
        if !day.is_multiple_of(30) {
            return;
        }
        for s in &mut self.sides {
            s.last = std::mem::take(&mut s.now);
        }
        for me in 0..self.nations.len() as u8 {
            let n = &self.nations[me as usize];
            if self.runs(me, TREATIES) && n.started && !n.fallen {
                self.consider_steps(me);
            }
        }
    }

    /// One step of a computer nation towards one other.
    fn consider_steps(&mut self, me: u8) {
        let others = self.nations.len();
        let them = self.rng.below(others) as u8;
        let n = &self.nations[them as usize];
        if them == me || !n.started || n.fallen || self.at_war(me, them) {
            return;
        }
        let trust = self.trust(me, them);
        let edge = self.strength(them) / self.strength(me);
        let luck = self.rng.f32();
        let mine = self.side(me, them).is_some_and(|s| s.embargo);
        let want: &[Effect] = if mine && trust > -15.0 {
            &[Effect::LiftEmbargo]
        } else if trust > 12.0 {
            &[Effect::TradeDeal, Effect::Pact, Effect::Alliance]
        } else if trust < -20.0 && edge > 1.7 {
            // Better not to anger the strong.
            &[Effect::Gift, Effect::Words]
        } else if trust < -40.0 && edge < 0.6 && luck < 0.4 {
            &[Effect::Ultimatum]
        } else if trust < -30.0 && luck < 0.3 {
            &[Effect::Embargo, Effect::Expel]
        } else if trust.abs() < 12.0 && luck < 0.25 {
            &[Effect::Words, Effect::TradeDeal]
        } else {
            return;
        };
        let acts = &self.content.rules.diplomacy.acts;
        let fits = |i: usize| {
            let a = &acts[i];
            let rich = self.nations[me as usize].money > a.cost * 3.0;
            let wants = want.contains(&a.effect) && (a.effect != Effect::Words || !a.harsh());
            // It doesn't ask for what it would not give itself.
            let agrees = a.needs.is_none_or(|needs| trust >= needs);
            let hope = !self.nations[them as usize].ai || self.would_agree(me, them, a).is_ok();
            rich && wants && agrees && hope && self.can_act(me, them, i).is_ok()
        };
        if let Some(act) = (0..acts.len()).find(|&i| fits(i)) {
            let what = acts[act].name.to_lowercase();
            if self
                .apply(me, Command::Diplomacy { nation: them, act })
                .is_ok()
            {
                let name = &self.nations[them as usize].name;
                self.log(me, format!("Dealt with {name}: {what}"));
            }
        }
    }
}
