//! The web of roads and rails: how well each city is connected, what that
//! brings it, and the extra roads that turn single lines into a web.

use crate::content::Mode;
use crate::game::*;
use crate::market::Parts;
use crate::path;
use serde::{Deserialize, Serialize};

/// See `[road.web]` in `data/rules.toml`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebRules {
    pub links: f64,
    pub loops: f64,
    pub growth: f64,
    pub work: f64,
    pub trucks: f64,
    pub eager: f64,
    pub detour: f64,
    pub reach_km: f32,
    pub most: usize,
}

impl Game {
    /// The finished roads and railways that leave a city: route and other end.
    pub fn links(&self, city: u32) -> impl Iterator<Item = (&Lane, u32)> {
        let road = |l: &&Lane| l.mode == Mode::Road && l.usable();
        let all = self.lanes.iter().filter(road);
        all.filter_map(move |l| Some((l, l.other(city)?)))
    }

    /// What connects a city, from 0 for nothing to 1 for a web of railways.
    pub fn link_parts(&self, city: u32) -> Parts {
        let web = &self.content.rules.road.web;
        let levels = &self.content.rules.road.levels;
        // Every further link adds a bit less.
        let full = |sum: f64| 1.0 - libm::exp(-sum / web.links);
        let worth = |better: bool| {
            let here = self.links(city).filter(|l| (l.0.level > 0) == better);
            here.map(|l| levels[l.0.level as usize].link).sum::<f64>()
        };
        let (good, plain) = (worth(true), worth(false));
        let most = 1.0 - web.loops;
        let another = self.cities[city as usize].looped;
        vec![
            ("Highways and railways", full(good) * most),
            ("Plain roads", (full(good + plain) - full(good)) * most),
            ("Another way round", another as u8 as f64 * web.loops),
        ]
    }

    /// Works out again how well every city is connected.
    pub(crate) fn refresh_web(&mut self) {
        let n = self.cities.len();
        let mut near: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
        for (i, l) in self.lanes.iter().enumerate() {
            if l.mode == Mode::Road && l.usable() {
                near[l.a as usize].push((l.b as usize, i));
                near[l.b as usize].push((l.a as usize, i));
            }
        }
        for (c, looped) in on_loops(&near).into_iter().enumerate() {
            self.cities[c].looped = looped;
        }
        for c in 0..n {
            let parts = self.link_parts(c as u32);
            let linked = parts.iter().map(|p| p.1).sum::<f64>().clamp(0.0, 1.0);
            let trucks = |v: f64| (v * self.content.rules.road.web.trucks).round();
            let more = trucks(linked) > trucks(self.cities[c].linked);
            self.cities[c].linked = linked;
            if more {
                self.supply_vehicles(c as u32);
            }
        }
    }

    /// Two of a nation's cities that are close, but far apart by road.
    pub(crate) fn missing_link(&self, nation: u8) -> Option<(u32, u32)> {
        let web = &self.content.rules.road.web;
        let mine: Vec<u32> = (0..self.cities.len() as u32)
            .filter(|&c| self.cities[c as usize].owner == nation)
            .collect();
        let n = mine.len();
        let slot = |c: u32| mine.binary_search(&c).ok();
        let mut far = vec![f64::MAX; n * n];
        let mut roads = vec![0; n];
        for i in 0..n {
            far[i * n + i] = 0.0;
        }
        for l in self.lanes.iter().filter(|l| l.mode == Mode::Road) {
            let Some((a, b)) = slot(l.a).zip(slot(l.b)) else {
                continue;
            };
            let km = l.path.len() as f64 * self.world.cell_km as f64;
            for (x, y) in [(a, b), (b, a)] {
                far[x * n + y] = far[x * n + y].min(km);
                roads[x] += 1;
            }
        }
        for k in 0..n {
            for i in 0..n {
                let to = far[i * n + k];
                if to == f64::MAX {
                    continue;
                }
                for j in 0..n {
                    let on = far[k * n + j];
                    if on < f64::MAX && to + on < far[i * n + j] {
                        far[i * n + j] = to + on;
                    }
                }
            }
        }
        let mut best: Option<(f64, u32, u32)> = None;
        for i in 0..n {
            for j in i + 1..n {
                let (a, b) = (
                    &self.cities[mine[i] as usize],
                    &self.cities[mine[j] as usize],
                );
                let room =
                    |c: &City, k: usize| roads[k] < web.most.min(1 + c.buildings[0].size as usize);
                let km = self.km_between(a.pos, b.pos);
                if km > web.reach_km || !room(a, i) || !room(b, j) {
                    continue;
                }
                let round = far[i * n + j] / (km as f64).max(self.world.cell_km as f64);
                // Cities without any road are joined elsewhere.
                if far[i * n + j] == f64::MAX || round < web.detour {
                    continue;
                }
                let worth = round * (a.population + b.population).sqrt();
                if best.is_none_or(|x| worth > x.0) {
                    best = Some((worth, mine[i], mine[j]));
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    /// The way for a road that adds to the web: it only follows older roads
    /// where they lead straight on.
    pub(crate) fn own_way(&self, nation: u8, from: u32, to: u32) -> Option<Vec<u32>> {
        let have = self.road_cells(nation);
        path::find(&self.world.grid, from, to, |c| {
            if self.owner[c as usize] != nation || self.world.is_water(c) {
                return None;
            }
            let t = self.world.terrain[c as usize] as usize;
            let cost = self.content.terrain[t].road * 100.0;
            Some(if have.contains_key(&c) {
                cost * 0.8
            } else {
                cost
            } as u32)
        })
    }
}

/// Which places lie on a loop: those with a link that can be cut without
/// cutting them off from its other end.
fn on_loops(near: &[Vec<(usize, usize)>]) -> Vec<bool> {
    let n = near.len();
    let (mut seen, mut low) = (vec![0usize; n], vec![0usize; n]);
    let mut looped = vec![false; n];
    let mut time = 0;
    for start in 0..n {
        if seen[start] > 0 {
            continue;
        }
        time += 1;
        (seen[start], low[start]) = (time, time);
        // Each step: the place, the link it was reached by, and what is next.
        let mut stack = vec![(start, usize::MAX, 0usize)];
        while let Some(&mut (at, by, ref mut next)) = stack.last_mut() {
            if let Some(&(to, link)) = near[at].get(*next) {
                *next += 1;
                if link == by {
                    continue;
                }
                if seen[to] > 0 {
                    low[at] = low[at].min(seen[to]);
                    continue;
                }
                time += 1;
                (seen[to], low[to]) = (time, time);
                stack.push((to, link, 0));
                continue;
            }
            stack.pop();
            let Some(&(before, _, _)) = stack.last() else {
                continue;
            };
            low[before] = low[before].min(low[at]);
            if low[at] <= seen[before] {
                (looped[at], looped[before]) = (true, true);
            }
        }
    }
    looped
}

#[cfg(test)]
mod tests {
    use super::on_loops;

    #[test]
    fn only_rings_count_as_loops() {
        // A ring of 0, 1 and 2, with 3 hanging on to it.
        let links = [(0, 1), (1, 2), (2, 0), (2, 3)];
        let mut near = vec![Vec::new(); 5];
        for (i, &(a, b)) in links.iter().enumerate() {
            near[a].push((b, i));
            near[b].push((a, i));
        }
        assert_eq!(on_loops(&near), [true, true, true, false, false]);
    }
}
