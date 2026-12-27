//! What each nation can see: sight, radar, sonar, listening and satellites.
//!
//! Radar reaches far but gives its owner away to anyone listening. Jamming cuts
//! radar and guidance around the jammer, and is just as loud.

use crate::combat::Target;
use crate::content::Domain;
use crate::game::*;
use crate::units::*;
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// What a nation knows about a foreign unit.
#[derive(Clone, Serialize, Deserialize)]
pub struct Contact {
    pub unit: u32,
    pub owner: u8,
    /// Known once it has been identified.
    pub kind: Option<usize>,
    pub domain: Domain,
    pub pos: Vec3,
    pub cell: u32,
    /// The step it was last seen. Older contacts show where it was.
    pub seen: u64,
    /// How far off `pos` may be, in km.
    pub error: f32,
}

/// How well something is seen: distance over reach, so under 1 is seen.
const SURE: f32 = 0.6;

impl Game {
    /// Whether a unit's radar or jammer is on.
    pub fn emits(&self, u: &Unit) -> bool {
        if u.based.is_some() || u.aboard.is_some() || !self.kind_of(u).emits() {
            return false;
        }
        match u.plan.radar {
            Radar::On => true,
            Radar::Off => false,
            Radar::Auto => {
                let hunted = u.tier >= 2
                    && self.missiles.iter().any(|m| {
                        m.target == Target::Unit(u.id)
                            && self.arms[m.weapon].guidance == crate::content::Guidance::AntiRadar
                    });
                u.plan.movement != Movement::Covered && !hunted
            }
        }
    }

    /// What is left of a nation's radar and guidance near `at`, 1 if nobody
    /// jams there.
    pub fn clear_air(&self, nation: u8, at: Vec3) -> f32 {
        let mut n = 0;
        for &(owner, pos, km) in &self.jammers {
            if owner != nation && self.at_war(owner, nation) && self.km_between(pos, at) < km {
                n += 1;
            }
        }
        let left = 1.0 - self.content.rules.war.jam_strength as f32;
        match n {
            0 => 1.0,
            1 => left,
            _ => left * left.max(0.6),
        }
    }

    pub(crate) fn list_jammers(&mut self) {
        let mut all = Vec::new();
        for u in &self.units {
            let km = self.kind_of(u).jam_km;
            if km > 0.0 && self.emits(u) {
                all.push((u.owner, u.pos, km));
            }
        }
        self.jammers = all;
    }

    /// How hard a unit is to make out where it is, 1 for in the open.
    fn cover(&self, u: &Unit) -> f32 {
        let seen = self.trim(u).seen;
        if self.kind_of(u).domain != Domain::Land {
            let hide = u.plan.movement == Movement::Covered;
            return if hide { 0.8 * seen } else { seen };
        }
        let t = self.world.terrain[u.cell as usize] as usize;
        let rough = self.content.terrain.get(t).map_or(1.0, |t| t.road);
        let mut c = if rough >= 1.35 { 0.75 } else { 1.0 };
        if u.plan.movement == Movement::Covered {
            c *= 0.7;
        }
        c * seen * (1.0 - 0.3 * u.dug as f32)
    }

    /// Updates every nation's contacts.
    pub(crate) fn sense(&mut self) {
        let emits: Vec<bool> = self.units.iter().map(|u| self.emits(u)).collect();
        let hidden = |u: &Unit| u.based.is_some() || u.aboard.is_some();
        let near = self.world.cell_km * 1.6;
        let keen = |u: &Unit| self.trim(u).sense;
        // What the weather leaves of eyes, radar and a look from orbit.
        let clear: Vec<[f32; 3]> = (self.units.iter())
            .map(|u| match self.sky_at(u.pos) {
                Some((s, depth)) if self.kind_of(u).domain != Domain::Orbit => {
                    let k = &self.content.skies[s.kind];
                    [k.sight, k.radar, k.orbit].map(|x| 1.0 + (x - 1.0) * depth)
                }
                _ => [1.0; 3],
            })
            .collect();
        // The square of each sensor's best possible reach, in map units, rules
        // out most pairs cheaply. A chord is never longer than its arc.
        let unit = self.world.grid.spacing / self.world.cell_km;
        let limit: Vec<f32> = self
            .units
            .iter()
            .map(|u| {
                let k = self.kind_of(u);
                let radar = k.radar_air_km.max(k.radar_sea_km).max(k.radar_land_km);
                let most = k.sight_km.max(radar).max(k.sonar_km) * 2.0 * keen(u);
                let r = most.max(k.esm_km).max(near) * if hidden(u) { 0.0 } else { unit };
                r * r
            })
            .collect();
        // Only what the inner loop needs for nearly every pair, close together.
        let eyes: Vec<(Vec3, f32, usize, usize)> = (self.units.iter().zip(&limit).enumerate())
            .filter(|(_, (_, l))| **l > 0.0)
            .map(|(s, (u, l))| (u.pos, *l, u.owner as usize, s))
            .collect();
        // Enemies watch each other all the time. Everyone else, except the
        // person playing, gets a new look every hour.
        let hourly = self.step.is_multiple_of(STEPS_PER_HOUR);
        let n = self.nations.len();
        let watch: Vec<bool> = (0..n * n)
            .map(|i| {
                let (me, them) = ((i / n) as u8, (i % n) as u8);
                me != them && (hourly || me == PLAYER || self.at_war(me, them))
            })
            .collect();
        // Cities and some structures keep watch too.
        let mut lookouts: Vec<(Vec3, u8, f32)> = Vec::new();
        for c in &self.cities {
            lookouts.push((c.pos, c.owner, near.max(120.0)));
            for b in &c.buildings {
                let km = self.content.buildings[b.kind].sight_km;
                if km > 0.0 && b.size > 0 {
                    lookouts.push((b.pos, c.owner, km.max(near)));
                }
            }
        }
        let mut found: Vec<Vec<Contact>> = vec![Vec::new(); self.nations.len()];
        for (t, target) in self.units.iter().enumerate() {
            let tk = self.kind_of(target);
            if hidden(target) || tk.domain == Domain::Orbit {
                continue;
            }
            let shape = tk.signature * self.cover(target);
            // Best look at it so far, for each nation.
            let mut best = vec![f32::MAX; self.nations.len()];
            let mut heard = vec![false; self.nations.len()];
            for &(from, limit, me, s) in &eyes {
                if !watch[me * n + target.owner as usize]
                    || from.distance_squared(target.pos) > limit
                    || best[me] < SURE * 0.5
                {
                    continue;
                }
                let sensor = &self.units[s];
                let sk = self.kind_of(sensor);
                let far = self.km_between(sensor.pos, target.pos);
                let sharp = keen(sensor);
                let mut look = |reach: f32| {
                    if reach > 0.0 {
                        best[me] = best[me].min(far / reach);
                    }
                };
                if sk.domain == Domain::Orbit {
                    if matches!(tk.domain, Domain::Land | Domain::Sea) {
                        look(sk.sight_km * self.cover(target) * clear[t][2]);
                    }
                } else if tk.domain == Domain::Sub {
                    look(
                        sk.sonar_km
                            * sharp
                            * shape
                            * if target.path.is_empty() { 0.7 } else { 1.0 },
                    );
                } else {
                    // Neighbours always notice each other.
                    look((sk.sight_km * shape * clear[t][0].min(clear[s][0])).max(near));
                    if emits[s] {
                        let reach = sharp
                            * match tk.domain {
                                Domain::Air => sk.radar_air_km,
                                Domain::Sea => sk.radar_sea_km,
                                _ => sk.radar_land_km,
                            };
                        if far < reach * shape.max(1.0) {
                            let sky = clear[t][1].min(clear[s][1]);
                            let clear = self
                                .clear_air(sensor.owner, target.pos)
                                .min(self.clear_air(sensor.owner, sensor.pos));
                            look(reach * shape * clear * sky);
                        }
                    }
                }
                if emits[t] && far < sk.esm_km {
                    heard[me] = true;
                }
            }
            for (at, owner, km) in &lookouts {
                let (at, owner) = (*at, *owner);
                if tk.domain != Domain::Sub
                    && watch[owner as usize * n + target.owner as usize]
                    && at.distance_squared(target.pos) < (*km * 2.0 * unit).powi(2)
                {
                    let reach = *km * shape.max(0.6) * clear[t][0];
                    let b = &mut best[owner as usize];
                    *b = b.min(self.km_between(at, target.pos) / reach);
                }
            }
            for (n, list) in found.iter_mut().enumerate() {
                // Spies report every unit of that nation.
                let agency = &self.nations[n].agency;
                if n != target.owner as usize && agency.network(target.owner).reveal > 0.0 {
                    best[n] = 0.0;
                }
                if best[n] < 1.0 {
                    list.push(Contact {
                        unit: target.id,
                        owner: target.owner,
                        kind: (best[n] < SURE).then_some(target.kind),
                        domain: tk.domain,
                        pos: target.pos,
                        cell: target.cell,
                        seen: self.step,
                        error: 0.0,
                    });
                } else if heard[n] {
                    // Listening gives a rough place. It stays put between steps.
                    let spots = self.world.grid.within(target.cell, 1);
                    let day = self.step / 72;
                    let pick = target
                        .id
                        .wrapping_mul(2_654_435_761)
                        .wrapping_add(day as u32);
                    let cell = spots[(pick >> 7) as usize % spots.len()];
                    list.push(Contact {
                        unit: target.id,
                        owner: target.owner,
                        kind: None,
                        domain: tk.domain,
                        pos: self.world.grid.pos[cell as usize],
                        cell,
                        seen: self.step,
                        error: self.world.cell_km * 1.5,
                    });
                }
            }
        }
        let forget = self.content.rules.war.lost_after_hours * STEPS_PER_HOUR;
        for (n, now) in found.into_iter().enumerate() {
            let mut news = None;
            let old = std::mem::take(&mut self.contacts[n]);
            let mut all = now;
            for c in &mut all {
                match old
                    .binary_search_by_key(&c.unit, |o| o.unit)
                    .ok()
                    .map(|i| &old[i])
                {
                    // Once identified, always known.
                    Some(o) => c.kind = c.kind.or(o.kind),
                    None if self.wars.iter().any(|w| w.between(n as u8, c.owner)) => {
                        news = Some((c.cell, c.kind, c.owner));
                    }
                    None => {}
                }
            }
            let fresh = all.len();
            for o in old {
                let limit = if o.domain == Domain::Air { 7 } else { forget };
                // `now` is in the order of the units, so it is sorted.
                let known = all[..fresh].binary_search_by_key(&o.unit, |c| c.unit);
                if self.step - o.seen < limit && known.is_err() {
                    all.push(o);
                }
            }
            all.sort_by_key(|c| c.unit);
            self.contacts[n] = all;
            if let Some((cell, kind, owner)) = news {
                // One line for a whole fleet, not one for every ship in it.
                let recent = |e: &&Event| self.tick < e.tick + 24;
                if self
                    .events
                    .iter()
                    .rev()
                    .take_while(recent)
                    .any(|e| e.nation == n as u8 && e.text.contains(" spotted, "))
                {
                    continue;
                }
                let what = kind.map_or("Unidentified contact", |k| &self.content.units[k].name);
                let text = format!("{what} spotted, {}", self.nations[owner as usize].name);
                self.tell(n as u8, Tone::Info, cell, text);
            }
        }
    }

    /// Which cells a nation can watch right now, for the fog on the map.
    pub fn sight(&self, nation: u8) -> Vec<bool> {
        let grid = &self.world.grid;
        let mut out = vec![false; self.owner.len()];
        for c in 0..self.owner.len() {
            if self.owner[c] == nation {
                out[c] = true;
                for n in grid.near(c as u32) {
                    out[n as usize] = true;
                }
            }
        }
        let mut open = |cell: u32, km: f32| {
            let steps = (km / self.world.cell_km).ceil().clamp(1.0, 40.0) as u32;
            let at = grid.pos[cell as usize];
            for c in grid.within(cell, steps) {
                if self.km_between(at, grid.pos[c as usize]) <= km.max(self.world.cell_km * 1.2) {
                    out[c as usize] = true;
                }
            }
        };
        for c in self.cities.iter().filter(|c| c.owner == nation) {
            open(c.cell, 200.0);
        }
        for u in self.units.iter().filter(|u| u.owner == nation) {
            if u.based.is_some() || u.aboard.is_some() {
                continue;
            }
            let k = self.kind_of(u);
            let (eyes, waves) = match (self.sky_at(u.pos), k.domain) {
                (Some((s, depth)), d) if d != Domain::Orbit => {
                    let k = &self.content.skies[s.kind];
                    (1.0 + (k.sight - 1.0) * depth, 1.0 + (k.radar - 1.0) * depth)
                }
                _ => (1.0, 1.0),
            };
            let mut km = k.sight_km * eyes;
            if self.emits(u) {
                let clear = self.clear_air(nation, u.pos);
                km = km.max(k.radar_sea_km.max(k.radar_land_km) * clear * waves);
            }
            if km > 0.0 {
                open(u.cell, km);
            }
        }
        out
    }
}
