//! The shape of a generated world: continents that broke apart, plates that
//! push against each other, and the islands that this makes.

use crate::grid::{Grid, NONE};
use crate::noise::{Rng, fbm, value};
use crate::worldgen::{MapSpec, Space, smooth};
use glam::{Vec3, vec3};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const FREE: usize = usize::MAX;

/// Grows areas outwards from their seeds until each has its share of cells.
/// `open` says whether an area may take a cell, and `price` how slowly.
fn grow(
    grid: &Grid,
    seeds: &[u32],
    mut left: Vec<usize>,
    open: impl Fn(usize, u32, &[usize]) -> bool,
    price: impl Fn(usize, u32) -> f32,
) -> Vec<usize> {
    let mut area = vec![FREE; grid.len()];
    let mut queue = BinaryHeap::new();
    for (i, &s) in seeds.iter().enumerate() {
        queue.push((Reverse(0u32), s, i));
    }
    while let Some((Reverse(d), c, i)) = queue.pop() {
        if area[c as usize] != FREE || left[i] == 0 || !open(i, c, &area) {
            continue;
        }
        area[c as usize] = i;
        left[i] -= 1;
        for m in grid.near(c) {
            if area[m as usize] == FREE {
                queue.push((Reverse(d + (price(i, m) * 1000.0) as u32), m, i));
            }
        }
    }
    area
}

/// Steps from the nearest of some cells, and which of them that is.
fn spread(grid: &Grid, from: impl Iterator<Item = usize>) -> (Vec<u32>, Vec<u32>) {
    let mut source = vec![NONE; grid.len()];
    let mut steps = vec![u32::MAX; grid.len()];
    let mut wave: Vec<u32> = from.map(|c| c as u32).collect();
    for &c in &wave {
        (source[c as usize], steps[c as usize]) = (c, 0);
    }
    let mut i = 0;
    while i < wave.len() {
        let c = wave[i];
        i += 1;
        for m in grid.near(c) {
            if source[m as usize] == NONE {
                source[m as usize] = source[c as usize];
                steps[m as usize] = steps[c as usize] + 1;
                wave.push(m);
            }
        }
    }
    (steps, source)
}

fn direction(rng: &mut Rng) -> Vec3 {
    let mut one = || rng.range(-1.0, 1.0);
    vec3(one(), one(), one()).normalize_or(Vec3::Y)
}

/// Continents of very different sizes. Most have an ocean around them, and some
/// touch, like Africa and Asia.
fn continents(grid: &Grid, space: &Space, seed: u64, rng: &mut Rng, share: f32) -> Vec<usize> {
    let n = grid.len();
    let count = 5 + rng.below(4);
    let mut seeds: Vec<u32> = Vec::new();
    for _ in 0..count {
        // The loneliest of a few places, so that they spread over the world.
        let far = |c: u32| {
            let gap = |&s: &u32| grid.dist(c, s);
            seeds.iter().map(gap).fold(f32::MAX, f32::min)
        };
        let tries: Vec<u32> = (0..6).map(|_| rng.below(n) as u32).collect();
        let best = tries.into_iter().max_by(|&a, &b| far(a).total_cmp(&far(b)));
        seeds.extend(best);
    }
    let weight = |i: usize| 1.0 / libm::powf(i as f32 + 1.0, 0.85);
    let sum: f32 = (0..count).map(weight).sum();
    let left = (0..count)
        .map(|i| (weight(i) / sum * share * n as f32) as usize)
        .collect();
    // Longer one way than the other.
    let long: Vec<(Vec3, f32)> = (0..count)
        .map(|_| (direction(rng), rng.range(0.0, 0.9)))
        .collect();
    let joined: Vec<usize> = (0..count)
        .map(|i| {
            let touch = i > 0 && rng.f32() < 0.4;
            if touch { rng.below(i) } else { i }
        })
        .collect();
    let gap = (0.09 / space.step).clamp(1.0, 6.0) as u32;
    grow(
        grid,
        &seeds,
        left,
        |i, c, area| {
            let friend = |a: usize| a == FREE || a == i || joined[a] == i || joined[i] == a;
            let near = grid.within(c, gap);
            near.iter().all(|&m| friend(area[m as usize]))
        },
        |i, c| {
            let p = space.at[c as usize];
            let rough = 1.0 + 0.8 * fbm(seed ^ 61, p * 2.6, 3) + 0.5 * value(seed ^ 62, p * 9.0);
            let (way, much) = long[i];
            let out = grid.pos[c as usize] - grid.pos[seeds[i] as usize];
            let along = out.normalize_or(way).dot(way).abs();
            rough.max(0.15) * (1.0 + much * (0.7 - along))
        },
    )
}

/// Which plate every cell is on, and how each plate moves.
fn drift(grid: &Grid, space: &Space, seed: u64, rng: &mut Rng) -> (Vec<usize>, Vec<Vec3>) {
    let n = grid.len();
    let count = 11 + rng.below(7);
    let seeds: Vec<u32> = (0..count).map(|_| rng.below(n) as u32).collect();
    // A few plates are huge and most are small, as on Earth.
    let speed: Vec<f32> = (0..count)
        .map(|_| {
            let r = rng.f32();
            0.5 + 1.7 * r * r * r
        })
        .collect();
    let axis = (0..count)
        .map(|_| direction(rng) * rng.range(0.4, 1.0))
        .collect();
    let plate = grow(
        grid,
        &seeds,
        vec![n; count],
        |_, _, _| true,
        |i, c| {
            let rough = 1.0 + 0.7 * fbm(seed ^ 3, space.at[c as usize] * 5.0, 2);
            rough.max(0.1) / speed[i]
        },
    );
    (plate, axis)
}

/// Heights in metres for a new world.
pub(crate) fn heights(grid: &Grid, space: &Space, spec: &MapSpec) -> Vec<f32> {
    let n = grid.len();
    let mut rng = Rng::new(spec.seed);
    let seed = rng.next();
    let crust = continents(grid, space, seed, &mut rng, (spec.land + 0.05).min(0.9));
    let (plate, axis) = drift(grid, space, seed, &mut rng);
    let solid = |c: usize| crust[c] != FREE;
    let moves = |c: usize| {
        let a = axis[plate[c]];
        if grid.is_globe() {
            a.cross(grid.pos[c])
        } else {
            vec3(a.x, a.y, 0.0)
        }
    };

    // How fast plates close in on each other along their borders. Below 0 they
    // drift apart.
    let mut push = vec![0.0f32; n];
    for c in 0..n {
        for m in grid.near(c as u32) {
            let m = m as usize;
            if plate[c] == plate[m] {
                continue;
            }
            let way = (grid.pos[m] - grid.pos[c]).normalize();
            let closing = (moves(c) - moves(m)).dot(way).clamp(-1.4, 1.4);
            if closing.abs() > push[c].abs() {
                push[c] = closing;
            }
        }
    }
    let (steps, source) = spread(grid, (0..n).filter(|&c| push[c] != 0.0));
    let (inland, _) = spread(grid, (0..n).filter(|&c| !solid(c)));
    let (offshore, _) = spread(grid, (0..n).filter(|&c| solid(c)));
    let far = |s: u32| s.min(9999) as f32 * space.step;
    // Bumps get narrower than a cell on small worlds without this.
    let wide = |w: f32| w.max(space.step * 1.3);
    let bump = |d: f32, at: f32, w: f32| {
        let x = (d - at) / wide(w);
        libm::expf(-x * x)
    };

    // Mountains, in metres before they are carved.
    let mut lift: Vec<f32> = (0..n)
        .map(|c| {
            let p = space.at[c];
            let (d, s) = (far(steps[c]), source[c]);
            let force = if s == NONE { 0.0 } else { push[s as usize] };
            if !solid(c) {
                return 0.0;
            }
            // Where two continents meet the crust folds up into a wide, high
            // belt. At an ocean it becomes a narrow range along the coast.
            let bend = 1.0 + 0.5 * fbm(seed ^ 5, p * 4.0, 2);
            let both = s != NONE && solid(s as usize);
            let made = match (force > 0.0, both) {
                (true, true) => 5200.0 * force * bump(d, 0.0, 0.10 * bend),
                (true, false) => 4300.0 * force * bump(d, 0.05, 0.075 * bend),
                // Rift valleys have high shoulders.
                (false, true) => -900.0 * force * bump(d, 0.05, 0.04),
                _ => 0.0,
            };
            // Coasts over a sinking ocean floor rise too, a little inland.
            let sinks = force > 0.35 && !both && d < 0.3;
            let range = if sinks {
                3300.0 * force * bump(far(inland[c]), 0.05, 0.05 * bend)
            } else {
                0.0
            };
            // Worn down ranges from long ago.
            let old = 1.0 - fbm(seed ^ 6, p * 1.6 + Vec3::splat(9.0), 3).abs() * 7.0;
            made.max(range) + 1500.0 * old.max(0.0) * (0.5 + 0.5 * value(seed ^ 7, p * 2.0))
        })
        .collect();
    smooth(grid, &mut lift, 1);

    // How much a place wants to be land.
    let mut base: Vec<f32> = (0..n)
        .map(|c| if solid(c) { 0.42 } else { -0.55 })
        .collect();
    let rounds = (0.05 / space.step) * (0.05 / space.step);
    smooth(grid, &mut base, rounds.clamp(1.0, 60.0) as u32);
    let zones = shallows(grid, &inland, &offshore, space, &mut rng);
    let raw: Vec<f32> = (0..n)
        .map(|c| {
            let p = space.at[c] + Vec3::splat(40.0);
            let warp = vec3(
                fbm(seed ^ 21, p * 2.1, 3),
                fbm(seed ^ 22, p * 2.1, 3),
                fbm(seed ^ 23, p * 2.1, 3),
            );
            let q = p + warp * 0.3;
            // Ice has cut the coasts of cold lands into fjords and islands.
            let cold = ((spec_lat(spec, grid, c).abs() - 50.0) / 15.0).clamp(0.0, 1.0);
            let fine = 0.24 + 0.14 * cold;
            // In shallow seas between lands, islands of every size.
            let zone = zones[c];
            let broken =
                0.75 * fbm(seed ^ 43, q * 8.5, 3) + 0.4 * value(seed ^ 44, q * 19.0) - 0.05;
            let solid_ground = base[c]
                + 0.62 * fbm(seed ^ 41, q * 2.6, 5)
                + fine * fbm(seed ^ 42, q * 10.0, 3)
                + (lift[c] / 9000.0).min(0.4);
            solid_ground * (1.0 - zone) + broken * zone
        })
        .collect();

    let mut sorted = raw.clone();
    sorted.sort_by(f32::total_cmp);
    let sea = sorted[(((1.0 - spec.land) * n as f32) as usize).min(n - 1)];
    let mut height: Vec<f32> = (0..n)
        .map(|c| {
            let p = space.at[c];
            let v = raw[c] - sea;
            if v > 0.0 {
                // Plains and hills, with ranges carved into ridges on top.
                let ridge = 1.0 - fbm(seed ^ 31, p * 13.0, 3).abs() * 2.2;
                let hills = 0.5 + 0.5 * fbm(seed ^ 32, p * 6.0, 3);
                let shore = (v / 0.10).min(1.0);
                12.0 + 700.0 * v.min(1.0)
                    + 650.0 * hills.max(0.0) * hills * shore
                    + lift[c] * (0.35 + 0.75 * ridge.max(0.0)) * (0.35 + 0.65 * shore)
            } else if offshore[c] < 9999 && far(offshore[c]) < wide(0.05) {
                // The shelf around a continent.
                -20.0 + 900.0 * v.max(-0.6)
            } else {
                // The floor sinks away from the ridges where it is made.
                let (d, s) = (far(steps[c]), source[c]);
                let force = if s == NONE { 0.0 } else { push[s as usize] };
                let young = if force < 0.0 {
                    2000.0 * bump(d, 0.0, 0.12)
                } else {
                    0.0
                };
                let trench = if force > 0.2 {
                    3200.0 * force * bump(d, 0.0, 0.02)
                } else {
                    0.0
                };
                (-900.0 + 5200.0 * v.max(-0.75) + young - trench).min(-150.0)
            }
        })
        .collect();
    arcs(grid, space, &plate, &push, &crust, &mut rng, &mut height);
    hot_spots(grid, space, &moves, &mut rng, &mut height);
    height
}

fn spec_lat(spec: &MapSpec, grid: &Grid, c: usize) -> f32 {
    let [south, north] = spec.lat_range;
    north + (south - north) * grid.uv(c as u32).1
}

/// Seas full of islands next to the continents, like those of south-east Asia.
/// 0 to 1 for every cell.
fn shallows(
    grid: &Grid,
    inland: &[u32],
    offshore: &[u32],
    space: &Space,
    rng: &mut Rng,
) -> Vec<f32> {
    let mut out = vec![0.0f32; grid.len()];
    let coast: Vec<usize> = (0..grid.len())
        .filter(|&c| offshore[c] == 1 && inland[c] == 0)
        .collect();
    if coast.is_empty() {
        return out;
    }
    for _ in 0..2 + rng.below(3) {
        let at = coast[rng.below(coast.len())];
        let wide = rng.range(0.15, 0.27);
        for c in 0..grid.len() {
            let far = space.at[c].distance(space.at[at]) / wide;
            let v = ((1.25 - far) * 2.5).clamp(0.0, 1.0) * 0.95;
            out[c] = out[c].max(v);
        }
    }
    out
}

/// Raises an island of about `radius` cells, a mountain in the sea.
fn island(grid: &Grid, height: &mut [f32], at: u32, radius: f32, top: f32) {
    for c in grid.within(at, radius as u32 + 1) {
        let far = grid.dist(at, c) / radius.max(0.6);
        let h = &mut height[c as usize];
        if far <= 1.0 {
            *h = h.max(top * (1.0 - 0.85 * far) + 15.0);
        } else {
            *h = h.max(-160.0);
        }
    }
}

/// Where one ocean floor sinks under another, a bow of volcanoes rises behind
/// the trench.
fn arcs(
    grid: &Grid,
    space: &Space,
    plate: &[usize],
    push: &[f32],
    crust: &[usize],
    rng: &mut Rng,
    height: &mut [f32],
) {
    let behind = (0.045 / space.step).max(1.0) as u32;
    let border = |c: usize| push[c] > 0.3 && crust[c] == FREE;
    let (steps, source) = spread(grid, (0..grid.len()).filter(|&c| border(c)));
    // Only the plate on top gets them, so an arc stays on one side.
    let on_top = |c: usize| {
        let s = source[c];
        s != NONE
            && plate[s as usize] == plate[c]
            && grid.near(s).any(|m| plate[m as usize] < plate[c])
    };
    let spots: Vec<usize> = (0..grid.len())
        .filter(|&c| steps[c] == behind && height[c] < -200.0 && on_top(c))
        .collect();
    let rng_seed = rng.next();
    let mut taken: Vec<u32> = Vec::new();
    for c in spots {
        // Some stretches stay under water.
        let gap = rng.range(1.5, 3.4);
        let dry = value(rng_seed, space.at[c] * 6.0) > -0.15;
        if !dry || taken.iter().any(|&t| grid.dist(t, c as u32) < gap) {
            continue;
        }
        taken.push(c as u32);
        // Now and then one grows as large as Honshu.
        let big = rng.f32();
        let radius = 0.4 + 2.0 * big * big * big * (0.03 / space.step).max(0.6);
        island(grid, height, c as u32, radius, rng.range(500.0, 2600.0));
    }
}

/// Plates slide over places where the deep earth is hot. Each leaves a trail of
/// islands that get smaller with age, like Hawaii.
fn hot_spots(
    grid: &Grid,
    space: &Space,
    moves: &impl Fn(usize) -> Vec3,
    rng: &mut Rng,
    height: &mut [f32],
) {
    let deep: Vec<u32> = (0..grid.len() as u32)
        .filter(|&c| height[c as usize] < -1500.0)
        .collect();
    if deep.is_empty() {
        return;
    }
    for _ in 0..5 + rng.below(5) {
        let mut at = deep[rng.below(deep.len())];
        let mut p = grid.pos[at as usize];
        let length = 3 + rng.below(6);
        let first = rng.range(0.7, 1.7);
        for i in 0..length {
            if height[at as usize] > -200.0 && i > 0 {
                break;
            }
            let age = i as f32 / length as f32;
            island(
                grid,
                height,
                at,
                first * (1.0 - age),
                2900.0 * (1.0 - age) + 40.0,
            );
            let far = rng.range(1.6, 2.6) + 0.012 / space.step;
            p += moves(at as usize).normalize_or(Vec3::X) * grid.spacing * far;
            p = if grid.is_globe() { p.normalize() } else { p };
            at = grid.nearest(p, at);
        }
    }
}

/// Scatters islands of one to a few cells over the open sea, in loose chains.
pub(crate) fn islands(grid: &Grid, spec: &MapSpec, per_1000: f32, height: &mut [f32]) {
    let mut rng = Rng::new(spec.seed ^ 0x15_1a9d);
    let sea = height.iter().filter(|h| **h <= 0.0).count();
    let mut left = (sea as f32 * per_1000 / 1000.0) as usize;
    let mut tries = left * 30;
    while left > 0 && tries > 0 {
        let mut at = rng.below(grid.len()) as u32;
        for _ in 0..1 + rng.below(5) {
            tries = tries.saturating_sub(1);
            // Room for ships on every side.
            let open = grid
                .within(at, 2)
                .iter()
                .all(|&c| height[c as usize] <= 0.0);
            if open && left > 0 {
                left -= 1;
                height[at as usize] = rng.range(20.0, 420.0);
                for n in grid.near(at).collect::<Vec<_>>() {
                    let h = &mut height[n as usize];
                    *h = if rng.f32() < 0.16 {
                        rng.range(10.0, 160.0)
                    } else {
                        h.max(-90.0)
                    };
                }
            }
            let ring = grid.within(at, 4);
            at = ring[rng.below(ring.len())];
        }
    }
}
