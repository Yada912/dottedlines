//! A nation that runs itself by an aim: what the player does not want to decide,
//! from research to treaties. Building is in `policy.rs`, the forces in
//! `staff.rs`.

use crate::game::*;
use crate::policy::{AREAS, Defence, Policy};
use serde::{Deserialize, Serialize};

/// Things a nation can decide by itself, besides building and its forces.
pub const JOBS: usize = 5;
pub const TAXES: usize = 0;
pub const RESEARCH: usize = 1;
pub const TREATIES: usize = 2;
pub const COMPANIES: usize = 3;
pub const SPYING: usize = 4;

/// What a nation is after. See `[[aim]]` in `data/rules.toml`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Aim {
    pub name: String,
    pub about: String,
    /// The priorities of the government.
    pub weights: [f64; AREAS],
    /// Happiness that taxes leave people with.
    pub mood: f64,
    /// How much it likes army, navy and air force, against 1.
    pub forces: [f64; 3],
    /// Branches of technology it studies first.
    #[serde(default)]
    pub study: Vec<String>,
    /// Share of the forces that attack in a war.
    pub attack: f64,
    /// How eager it is to start wars. Without it, it never does.
    #[serde(default)]
    pub war: f32,
}

/// Something that was done without the player.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Note {
    pub day: u64,
    pub text: String,
}

const KEPT: usize = 40;

impl Policy {
    /// Whether everything runs by itself.
    pub fn autopilot(&self) -> bool {
        self.on && self.staff && self.runs.iter().all(|&r| r)
    }

    /// The same with everything on, or only the government.
    pub fn with_autopilot(self, on: bool) -> Policy {
        Policy {
            on: self.on || on,
            staff: self.staff || on,
            runs: [on; JOBS],
            ..self
        }
    }
}

impl Game {
    /// Whether a nation decides about something by itself.
    pub fn runs(&self, me: u8, job: usize) -> bool {
        let n = &self.nations[me as usize];
        n.ai || n.policy.runs[job]
    }

    pub fn purpose(&self, me: u8) -> Option<&Aim> {
        let n = &self.nations[me as usize];
        self.content.rules.aim.get(n.policy.aim).filter(|_| !n.ai)
    }

    /// Writes down what was decided, for the player to read later.
    pub(crate) fn log(&mut self, me: u8, text: String) {
        let day = self.day();
        let n = &mut self.nations[me as usize];
        if n.ai {
            return;
        }
        let log = &mut n.agenda.log;
        if log.last().is_some_and(|l| l.text == text) {
            return;
        }
        log.push(Note { day, text });
        if log.len() > KEPT {
            log.remove(0);
        }
    }

    /// Follows a change of policy: a new aim sets the priorities, and what was
    /// switched on takes over everything there is.
    pub(crate) fn take_over(&mut self, me: u8, old: Policy) {
        let new = self.nations[me as usize].policy;
        if new.aim != old.aim
            && let Some(a) = self.content.rules.aim.get(new.aim)
        {
            self.nations[me as usize].policy.weights = a.weights;
        }
        // The command needs rules for the defence, if nobody has made any.
        if new.staff && !old.staff && new.defence == Defence::default() {
            self.nations[me as usize].policy.defence = Defence::usual();
        }
        match (old.staff, new.staff) {
            (false, true) => self.hand_over_units(me),
            (true, false) => self.release_units(me),
            (true, true) if new.autopilot() && !old.autopilot() => self.hand_over_units(me),
            _ => {}
        }
        let starts = |job: usize| new.runs[job] && !old.runs[job];
        if starts(TAXES) {
            for c in self.cities.iter_mut().filter(|c| c.owner == me) {
                c.auto = true;
            }
            self.nations[me as usize].one_rate = false;
        }
        let n = &mut self.nations[me as usize];
        if starts(RESEARCH) {
            (n.science.auto, n.science.refit) = (true, true);
        }
        if starts(COMPANIES) {
            n.support.auto = true;
        }
    }

    /// Runs once a day for nations of players.
    pub(crate) fn run_autopilots(&mut self) {
        for me in 0..self.nations.len() as u8 {
            let n = &self.nations[me as usize];
            if n.ai || !n.started || n.fallen {
                continue;
            }
            if self.runs(me, TAXES) && self.day() > 0 && self.day().is_multiple_of(30) {
                self.steer_levies(me);
            }
            if self.runs(me, TREATIES) {
                self.answer_offers(me);
            }
        }
    }

    /// Signs what it would sign with a computer nation too.
    fn answer_offers(&mut self, me: u8) {
        let to_me = |o: &&crate::diplomacy::Offer| o.to == me;
        let offers: Vec<(u8, usize)> = self
            .offers
            .iter()
            .filter(to_me)
            .map(|o| (o.from, o.act))
            .collect();
        for (from, act) in offers {
            let a = self.content.rules.diplomacy.acts[act].clone();
            let name = self.nations[from as usize].name.clone();
            let good = self.would_agree(from, me, &a).is_ok();
            let what = a.name.to_lowercase();
            if good
                && self
                    .apply(me, Command::Diplomacy { nation: from, act })
                    .is_ok()
            {
                self.log(me, format!("Agreed with {name}: {what}"));
            } else if !good && self.apply(me, Command::Decline { nation: from }).is_ok() {
                self.log(me, format!("Said no to {name}: {what}"));
            }
        }
    }
}
