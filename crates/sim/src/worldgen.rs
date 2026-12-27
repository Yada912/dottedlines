//! Building a world, either from moving plates or from a height image.
//!
//! Both kinds then get the same climate, rivers, terrain and deposits.

use crate::content::Content;
use crate::grid::{Grid, NONE, Shape};
use crate::noise::{fbm, value};
use glam::{Vec3, vec3};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::f32::consts::{PI, TAU};

pub const WATER: u8 = 255;
const EARTH_RADIUS_KM: f32 = 6371.0;

/// Everything needed to build a world.
#[derive(Clone, Debug)]
pub struct MapSpec {
    pub name: String,
    pub shape: Shape,
    pub cell_km: f32,
    pub seed: u64,
    /// Share of cells that are land. Not used with a height image.
    pub land: f32,
    pub lon_range: [f32; 2],
    pub lat_range: [f32; 2],
    pub heights: Option<Heights>,
    /// Lines of water to force open: `[lon, lat, lon, lat]`.
    pub straits: Vec<[f32; 4]>,
}

#[derive(Clone, Debug)]
pub struct Heights {
    pub width: usize,
    pub height: usize,
    pub meters: Vec<f32>,
}

/// A finished map. It never changes during a game.
#[derive(Serialize, Deserialize)]
#[serde(from = "WorldData")]
pub struct World {
    pub name: String,
    pub cell_km: f32,
    pub seed: u64,
    pub lat_range: [f32; 2],
    /// Metres above the sea.
    pub height: Vec<f32>,
    /// Index into the terrain list, or [`WATER`].
    pub terrain: Vec<u8>,
    /// Index into the goods list, or 255.
    pub deposit: Vec<u8>,
    /// Where each river cell flows to, or [`NONE`].
    pub river_to: Vec<u32>,
    /// River size, 0 to 4.
    pub river: Vec<u8>,
    /// Yearly mean in degrees C.
    pub temp: Vec<i8>,
    /// In hundredths, from 0 (driest) to about 150.
    pub rain: Vec<u8>,
    #[serde(serialize_with = "only_shape")]
    pub grid: Grid,
    /// Label of the sea or landmass a cell belongs to.
    #[serde(skip)]
    pub region: Vec<u32>,
    #[serde(skip)]
    pub region_size: Vec<u32>,
}

fn only_shape<S: serde::Serializer>(g: &Grid, s: S) -> Result<S::Ok, S::Error> {
    g.shape.serialize(s)
}

/// What a save holds. The grid is rebuilt from its shape.
#[derive(Deserialize)]
struct WorldData {
    name: String,
    cell_km: f32,
    seed: u64,
    lat_range: [f32; 2],
    height: Vec<f32>,
    terrain: Vec<u8>,
    deposit: Vec<u8>,
    river_to: Vec<u32>,
    river: Vec<u8>,
    temp: Vec<i8>,
    rain: Vec<u8>,
    shape: Shape,
}

impl From<WorldData> for World {
    fn from(d: WorldData) -> Self {
        let grid = Grid::new(d.shape);
        let (region, region_size) = regions(&grid, |c| d.terrain[c] == WATER);
        World {
            name: d.name,
            cell_km: d.cell_km,
            seed: d.seed,
            lat_range: d.lat_range,
            height: d.height,
            terrain: d.terrain,
            deposit: d.deposit,
            river_to: d.river_to,
            river: d.river,
            temp: d.temp,
            rain: d.rain,
            grid,
            region,
            region_size,
        }
    }
}

impl World {
    pub fn is_water(&self, cell: u32) -> bool {
        self.terrain[cell as usize] == WATER
    }
    /// Degrees north.
    pub fn lat(&self, cell: u32) -> f32 {
        let [south, north] = self.lat_range;
        north + (south - north) * self.grid.uv(cell).1
    }
    pub fn is_coast(&self, cell: u32) -> bool {
        !self.is_water(cell) && self.grid.near(cell).any(|n| self.is_water(n))
    }
    /// The largest sea that touches this land cell.
    pub fn sea_at(&self, cell: u32) -> Option<u32> {
        self.grid
            .near(cell)
            .filter(|&n| self.is_water(n))
            .map(|n| self.region[n as usize])
            .max_by_key(|&r| self.region_size[r as usize])
    }
    pub fn km(&self, a: u32, b: u32) -> f32 {
        self.grid.dist(a, b) * self.cell_km
    }

    pub fn generate(spec: &MapSpec, content: &Content) -> World {
        let grid = Grid::new(spec.shape);
        let space = Space::new(&grid, spec);
        let mut height = match &spec.heights {
            Some(h) => sample(&grid, h),
            None => crate::plates::heights(&grid, &space, spec),
        };
        for s in &spec.straits {
            carve(&grid, spec, *s, &mut height);
        }
        if spec.heights.is_none() {
            crate::plates::islands(&grid, spec, content.rules.world.islands, &mut height);
        }
        fill_lakes(&grid, &mut height);

        let water: Vec<bool> = height.iter().map(|h| *h <= 0.0).collect();
        let lat: Vec<f32> = (0..grid.len() as u32)
            .map(|c| {
                let [south, north] = spec.lat_range;
                north + (south - north) * grid.uv(c).1
            })
            .collect();
        let temp: Vec<f32> = (0..grid.len())
            .map(|c| {
                let warm = 28.0 - 52.0 * libm::powf(lat[c].abs() / 90.0, 1.7);
                let cool = 6.2 * height[c].max(0.0) / 1000.0;
                warm - cool + 3.0 * fbm(spec.seed ^ 11, space.at[c] * 3.0, 3)
            })
            .collect();
        let rain = rainfall(&grid, &space, spec.seed, &height, &water, &lat);
        let (river, river_to) = rivers(&grid, &space, &height, &water, &rain);

        let terrain: Vec<u8> = (0..grid.len())
            .map(|c| {
                if water[c] {
                    return WATER;
                }
                let fits = |r: [f32; 2], v: f32| r[0] <= v && v <= r[1];
                let found = content.terrain.iter().position(|t| {
                    fits(t.temp, temp[c]) && fits(t.rain, rain[c]) && fits(t.height, height[c])
                });
                found.unwrap_or(content.terrain.len() - 1) as u8
            })
            .collect();
        let deposit = deposits(&grid, spec.seed, content, &terrain, &height);
        let (region, region_size) = regions(&grid, |c| water[c]);
        World {
            name: spec.name.clone(),
            cell_km: spec.cell_km,
            seed: spec.seed,
            lat_range: spec.lat_range,
            height,
            terrain,
            deposit,
            river_to,
            river,
            temp: temp.iter().map(|t| t.clamp(-90.0, 90.0) as i8).collect(),
            rain: rain.iter().map(|r| (r * 100.0) as u8).collect(),
            grid,
            region,
            region_size,
        }
    }
}

/// Cell positions scaled so that noise and distances look the same on a globe,
/// on a flat map and at every map size.
pub(crate) struct Space {
    pub(crate) at: Vec<Vec3>,
    /// Distance between neighbours in this space.
    pub(crate) step: f32,
}

impl Space {
    fn new(grid: &Grid, spec: &MapSpec) -> Self {
        let scale = match spec.shape {
            Shape::Globe { .. } => 1.0,
            // A map made from an image has a real size. A generated one is
            // treated as a large piece of a planet.
            Shape::Flat { .. } if spec.heights.is_some() => spec.cell_km / EARTH_RADIUS_KM,
            Shape::Flat { width, height } => 2.8 / (width.max(height) as f32),
        };
        Self {
            at: grid.pos.iter().map(|p| *p * scale).collect(),
            step: grid.spacing * scale,
        }
    }
}

fn sample(grid: &Grid, h: &Heights) -> Vec<f32> {
    let (w, tall) = (h.width as f32, h.height as f32);
    (0..grid.len() as u32)
        .map(|c| {
            let (u, v) = grid.uv(c);
            let (du, dv) = match grid.shape {
                Shape::Globe { .. } => {
                    let shrink = libm::sinf(v * PI).max(0.05);
                    (grid.spacing / TAU / shrink, grid.spacing / PI)
                }
                Shape::Flat { width, height } => (1.0 / width as f32, 1.0 / height as f32),
            };
            let mut sum = 0.0;
            for i in 0..16 {
                let (ox, oy) = ((i % 4) as f32 / 4.0 - 0.375, (i / 4) as f32 / 4.0 - 0.375);
                let x = (u + ox * du) * w;
                let x = if grid.is_globe() {
                    x.rem_euclid(w)
                } else {
                    x.max(0.0)
                };
                let y = ((v + oy * dv) * tall).max(0.0);
                let (x, y) = (
                    (x as usize).min(h.width - 1),
                    (y as usize).min(h.height - 1),
                );
                sum += h.meters[y * h.width + x];
            }
            sum / 16.0
        })
        .collect()
}

fn carve(grid: &Grid, spec: &MapSpec, [lon0, lat0, lon1, lat1]: [f32; 4], height: &mut [f32]) {
    let ([west, east], [south, north]) = (spec.lon_range, spec.lat_range);
    let cell = |lon: f32, lat: f32| {
        grid.at_uv(
            (lon - west) / (east - west),
            (north - lat) / (north - south),
        )
    };
    let (mut at, end) = (cell(lon0, lat0), cell(lon1, lat1));
    loop {
        let h = &mut height[at as usize];
        *h = h.min(-60.0);
        if at == end {
            return;
        }
        let d = grid.dist(at, end);
        let next = grid
            .near(at)
            .map(|n| (n, grid.dist(n, end)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match next {
            Some((n, e)) if e < d => at = n,
            _ => return,
        }
    }
}

pub(crate) fn smooth(grid: &Grid, field: &mut Vec<f32>, rounds: u32) {
    for _ in 0..rounds {
        let next = (0..field.len())
            .map(|c| {
                let (mut sum, mut k) = (field[c] * 2.0, 2.0);
                for m in grid.near(c as u32) {
                    sum += field[m as usize];
                    k += 1.0;
                }
                sum / k
            })
            .collect();
        *field = next;
    }
}

/// Raises puddles above the sea, so every sea is worth sailing on.
fn fill_lakes(grid: &Grid, height: &mut [f32]) {
    let (region, size) = regions(grid, |c| height[c] <= 0.0);
    for c in 0..height.len() {
        if height[c] <= 0.0 && size[region[c] as usize] < 14 {
            height[c] = 5.0;
        }
    }
}

/// Labels connected areas of equal `kind` and counts their cells.
fn regions(grid: &Grid, kind: impl Fn(usize) -> bool) -> (Vec<u32>, Vec<u32>) {
    let mut label = vec![NONE; grid.len()];
    let mut size = Vec::new();
    let mut stack = Vec::new();
    for start in 0..grid.len() {
        if label[start] != NONE {
            continue;
        }
        let (id, what) = (size.len() as u32, kind(start));
        label[start] = id;
        stack.push(start as u32);
        let mut count = 0;
        while let Some(c) = stack.pop() {
            count += 1;
            for m in grid.near(c) {
                if label[m as usize] == NONE && kind(m as usize) == what {
                    label[m as usize] = id;
                    stack.push(m);
                }
            }
        }
        size.push(count);
    }
    (label, size)
}

/// Which way the wind blows: trade winds, westerlies and polar easterlies.
pub fn wind(grid: &Grid, p: Vec3, lat: f32) -> Vec3 {
    let (east, north) = if grid.is_globe() {
        let e = vec3(p.z, 0.0, -p.x).normalize_or(Vec3::X);
        (e, p.cross(e))
    } else {
        (Vec3::X, Vec3::Y)
    };
    let side = if lat >= 0.0 { 1.0 } else { -1.0 };
    match lat.abs() {
        l if l < 30.0 => -east - north * side * 0.35,
        l if l < 60.0 => east + north * side * 0.35,
        _ => -east - north * side * 0.2,
    }
}

/// Wind carries moisture from the sea, and drops it as it climbs and travels.
fn rainfall(
    grid: &Grid,
    space: &Space,
    seed: u64,
    height: &[f32],
    water: &[bool],
    lat: &[f32],
) -> Vec<f32> {
    // Wet tropics, dry belts near 25 degrees, wet middle latitudes, dry poles.
    let belt = |lat: f32| {
        const B: [(f32, f32); 8] = [
            (0.0, 1.25),
            (10.0, 1.1),
            (21.0, 0.5),
            (29.0, 0.42),
            (42.0, 0.85),
            (55.0, 1.0),
            (70.0, 0.65),
            (90.0, 0.35),
        ];
        let l = lat.abs();
        let i = B.iter().rposition(|b| b.0 <= l).unwrap_or(0).min(6);
        let t = (l - B[i].0) / (B[i + 1].0 - B[i].0);
        B[i].1 + (B[i + 1].1 - B[i].1) * t
    };
    let n = grid.len();
    // The two neighbours most directly upwind of each cell.
    let upwind: Vec<[usize; 2]> = (0..n)
        .map(|c| {
            let p = grid.pos[c];
            let wind = wind(grid, p, lat[c]);
            let mut near: Vec<(f32, usize)> = grid
                .near(c as u32)
                .map(|m| ((grid.pos[m as usize] - p).dot(wind), m as usize))
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            [near[0].1, near[1].1]
        })
        .collect();

    let mut wet: Vec<f32> = water.iter().map(|w| *w as u8 as f32).collect();
    let rounds = (1.2 / space.step).clamp(16.0, 160.0) as u32;
    let keep: Vec<f32> = (0..n)
        .map(|c| libm::expf(-space.step / (1.5 * belt(lat[c]))))
        .collect();
    let climb = |c: usize| {
        let before = upwind[c].map(|m| height[m].max(0.0));
        (height[c].max(0.0) - (before[0] + before[1]) / 2.0).max(0.0) / 1000.0
    };
    for _ in 0..rounds {
        wet = (0..n)
            .map(|c| {
                if water[c] {
                    return 1.0;
                }
                let arriving = 0.6 * wet[upwind[c][0]] + 0.4 * wet[upwind[c][1]];
                arriving * keep[c] * libm::expf(-0.55 * climb(c))
            })
            .collect();
    }
    let mut rain: Vec<f32> = (0..n)
        .map(|c| {
            let local = 1.0 + 0.45 * fbm(seed ^ 77, space.at[c] * 5.0, 3);
            (wet[c] * belt(lat[c]) * local * (1.0 + climb(c))).clamp(0.0, 1.5)
        })
        .collect();
    smooth(grid, &mut rain, 2);
    rain
}

/// Water runs downhill to the sea, and large flows become rivers.
fn rivers(
    grid: &Grid,
    space: &Space,
    height: &[f32],
    water: &[bool],
    rain: &[f32],
) -> (Vec<u8>, Vec<u32>) {
    let n = grid.len();
    let mut to = vec![NONE; n];
    let mut order = Vec::new();
    let mut queue = BinaryHeap::new();
    let mut seen = water.to_vec();
    for c in 0..n {
        if water[c] && grid.near(c as u32).any(|m| !water[m as usize]) {
            queue.push((Reverse(0i64), c as u32));
        }
    }
    // Filling from the coast inwards gives every cell a way out, even from pits.
    while let Some((Reverse(level), c)) = queue.pop() {
        order.push(c as usize);
        for m in grid.near(c) {
            if !seen[m as usize] {
                seen[m as usize] = true;
                to[m as usize] = c;
                let h = (height[m as usize] * 100.0) as i64;
                queue.push((Reverse(h.max(level + 1)), m));
            }
        }
    }
    let mut flow = rain.to_vec();
    for &c in order.iter().rev() {
        if to[c] != NONE {
            flow[to[c] as usize] += flow[c];
        }
    }
    let least = (0.0024 / (space.step * space.step)).clamp(8.0, 400.0);
    let mut size = vec![0u8; n];
    for c in 0..n {
        if !water[c] && flow[c] > least {
            size[c] = (1.0 + libm::log2f(flow[c] / least) * 0.8).min(4.0) as u8;
        } else {
            to[c] = NONE;
        }
    }
    (size, to)
}

/// How deep the sea may be for a deposit.
const SHELF: f32 = -900.0;

fn deposits(grid: &Grid, seed: u64, content: &Content, terrain: &[u8], height: &[f32]) -> Vec<u8> {
    let mut out = vec![255u8; grid.len()];
    for (g, good) in content.goods.iter().enumerate() {
        let Some(d) = &good.deposit else { continue };
        let mut spots: Vec<(f32, usize)> = (0..grid.len())
            .filter(|&c| terrain[c] != WATER && d.terrains.contains(&(terrain[c] as usize)))
            .map(|c| {
                let p = grid.pos[c] / grid.spacing / 3.5;
                (value(seed ^ (900 + g as u64), p), c)
            })
            .collect();
        spots.sort_by(|a, b| b.0.total_cmp(&a.0));
        let keep = ((1.0 - d.rarity.clamp(0.0, 1.0)) * spots.len() as f32) as usize;
        for &(_, c) in &spots[..keep] {
            out[c] = g as u8;
        }
        if d.sea_rarity < 1.0 {
            let mut spots: Vec<(f32, usize)> = (0..grid.len())
                .filter(|&c| terrain[c] == WATER && height[c] > SHELF)
                .map(|c| {
                    let p = grid.pos[c] / grid.spacing / 2.5;
                    (value(seed ^ (700 + g as u64), p), c)
                })
                .collect();
            spots.sort_by(|a, b| b.0.total_cmp(&a.0));
            let keep = ((1.0 - d.sea_rarity.max(0.0)) * spots.len() as f32) as usize;
            for &(_, c) in &spots[..keep] {
                out[c] = g as u8;
            }
        }
    }
    out
}
