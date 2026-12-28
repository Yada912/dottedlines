//! What crews learn: experience from fights and exercises, the small steps it
//! brings, and the training that makes them a better class of unit.

use crate::content::{Domain, Tier};
use crate::game::*;
use crate::units::{Order, Unit};
use serde::{Deserialize, Serialize};

/// See `[war.crews]` in `data/rules.toml`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrewRules {
    pub steps: f64,
    pub gain: f64,
    pub hit: f64,
    pub taken: f64,
    pub kill: f64,
    pub exercise_cost: f64,
}

/// How good a crew is right now.
#[derive(Clone, Copy, Debug)]
pub struct Crew {
    pub hit: f64,
    pub dodge: f64,
    pub initiative_km: f32,
}

impl Game {
    fn tier_of(&self, u: &Unit) -> &Tier {
        let tiers = &self.content.rules.war.tiers;
        &tiers[(u.tier as usize).min(tiers.len() - 1)]
    }

    /// Experience as a share of what the next level asks for, 0 to 1.
    pub fn experience(&self, u: &Unit) -> f64 {
        match self.content.rules.war.tiers.get(u.tier as usize + 1) {
            Some(next) if next.xp > 0.0 => (u.xp / next.xp).min(1.0),
            Some(_) => 1.0,
            None => 0.0,
        }
    }

    /// The small steps a crew has made since its last training, and all there are.
    pub fn crew_steps(&self, u: &Unit) -> (u32, u32) {
        let all = self.content.rules.war.crews.steps;
        ((self.experience(u) * all) as u32, all as u32)
    }

    /// Experience brings part of the next level. Training brings the rest.
    pub fn crew(&self, u: &Unit) -> Crew {
        let r = &self.content.rules.war;
        let (now, next) = (self.tier_of(u), r.tiers.get(u.tier as usize + 1));
        let (step, all) = self.crew_steps(u);
        let part = r.crews.gain * step as f64 / all.max(1) as f64;
        let next = next.unwrap_or(now);
        let mix = |a: f64, b: f64| a + (b - a) * part;
        Crew {
            hit: mix(now.hit, next.hit),
            dodge: mix(now.dodge, next.dodge),
            initiative_km: mix(now.initiative_km as f64, next.initiative_km as f64) as f32,
        }
    }

    /// What a unit costs a year. Better crews are paid more.
    pub fn unit_upkeep(&self, u: &Unit) -> f64 {
        self.kind_of(u).upkeep_per_year * self.tier_of(u).upkeep
    }

    /// What a day of exercises costs a unit and how much it learns, if it could
    /// still learn from them.
    pub fn exercise(&self, u: &Unit) -> Option<(f64, f64)> {
        let next = self.content.rules.war.tiers.get(u.tier as usize + 1)?;
        let k = self.kind_of(u);
        let useful = u.xp < next.xp && k.domain != Domain::Orbit && u.training <= 0.0;
        let price = self.content.rules.war.crews.exercise_cost * k.cost;
        useful.then_some((price, next.exercise))
    }

    /// Whether it exercises today: it was told to, and has nothing else to do.
    pub fn exercises(&self, u: &Unit) -> bool {
        u.plan.exercise
            && u.order == Order::Hold
            && u.aboard.is_none()
            && self.nations[u.owner as usize].money > 0.0
            && self.exercise(u).is_some()
    }

    /// Both sides learn from a hit, most from strong enemies.
    pub(crate) fn gain_experience(&mut self, shooter: u32, hit: usize, harm: f64) {
        let r = self.content.rules.war.crews;
        let u = &self.units[hit];
        let k = self.kind_of(u);
        let share = (harm / k.hp).min(1.0);
        let (worth, dead) = (k.cost, u.hp <= 0.0);
        self.units[hit].xp += r.taken * share;
        let Some(i) = self.units.iter().position(|s| s.id == shooter) else {
            return;
        };
        let odds = (worth / self.kind_of(&self.units[i]).cost.max(1.0)).clamp(0.3, 2.5);
        let more = r.hit * share + if dead { r.kill } else { 0.0 };
        self.units[i].xp += more * odds;
    }
}
