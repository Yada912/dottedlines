//! The cell grid under every map.
//!
//! A globe and a flat map are the same thing to the rest of the game: a list of
//! cells, each with a position and up to six neighbours. Only this file and the
//! camera care about the shape.

use glam::{Vec3, vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// "No cell", "no city" and so on.
pub const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    /// A subdivided icosahedron with `10 * size^2 + 2` cells on a unit sphere.
    Globe { size: u32 },
    /// Hexagonal rows on the plane `z = 0`, with cells one unit apart.
    Flat { width: u32, height: u32 },
}

pub struct Grid {
    pub shape: Shape,
    pub pos: Vec<Vec3>,
    /// Neighbours of each cell, padded with [`NONE`].
    pub near: Vec<[u32; 6]>,
    /// Triangles between cell centres, counter-clockwise from outside.
    pub tris: Vec<[u32; 3]>,
    /// Typical distance between neighbouring centres, in `pos` units.
    pub spacing: f32,
}

const ROW: f32 = 0.866_025_4;

impl Grid {
    pub fn new(shape: Shape) -> Self {
        let (pos, tris, spacing) = match shape {
            Shape::Globe { size } => {
                let (p, t) = globe(size.max(1));
                (p, t, 1.107 / size.max(1) as f32)
            }
            Shape::Flat { width, height } => {
                let (p, t) = flat(width.max(2), height.max(2));
                (p, t, 1.0)
            }
        };
        let mut near = vec![[NONE; 6]; pos.len()];
        for t in &tris {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                for (a, b) in [(a, b), (b, a)] {
                    let n = &mut near[a as usize];
                    if !n.contains(&b)
                        && let Some(slot) = n.iter_mut().find(|s| **s == NONE)
                    {
                        *slot = b;
                    }
                }
            }
        }
        Self {
            shape,
            pos,
            near,
            tris,
            spacing,
        }
    }

    pub fn len(&self) -> usize {
        self.pos.len()
    }
    pub fn is_empty(&self) -> bool {
        self.pos.is_empty()
    }
    pub fn is_globe(&self) -> bool {
        matches!(self.shape, Shape::Globe { .. })
    }

    pub fn near(&self, cell: u32) -> impl Iterator<Item = u32> + '_ {
        self.near[cell as usize]
            .iter()
            .copied()
            .take_while(|&n| n != NONE)
    }

    /// Straight-line distance in cells.
    pub fn dist(&self, a: u32, b: u32) -> f32 {
        let (a, b) = (self.pos[a as usize], self.pos[b as usize]);
        if self.is_globe() {
            // Chord to arc, without trigonometry that differs between machines.
            let half = (a.distance(b) * 0.5).min(1.0);
            2.0 * libm::asinf(half) / self.spacing
        } else {
            a.distance(b)
        }
    }

    /// The cell closest to `p`, walking downhill from `from`.
    pub fn nearest(&self, p: Vec3, from: u32) -> u32 {
        let mut best = from.min(self.len() as u32 - 1);
        let mut d = self.pos[best as usize].distance_squared(p);
        loop {
            let start = best;
            for n in self.near(start) {
                let e = self.pos[n as usize].distance_squared(p);
                if e < d {
                    (best, d) = (n, e);
                }
            }
            if best == start {
                return best;
            }
        }
    }

    /// Position in `0..1` across the map: east, then south.
    pub fn uv(&self, cell: u32) -> (f32, f32) {
        let p = self.pos[cell as usize];
        match self.shape {
            Shape::Globe { .. } => {
                let (lon, lat) = lon_lat(p);
                use std::f32::consts::PI;
                (lon / (2.0 * PI) + 0.5, 0.5 - lat / PI)
            }
            Shape::Flat { width, height } => (
                (p.x + 0.5) / (width as f32 + 0.5),
                1.0 - (p.y / ROW + 0.5) / height as f32,
            ),
        }
    }

    /// The reverse of [`Grid::uv`].
    pub fn at_uv(&self, u: f32, v: f32) -> u32 {
        let p = match self.shape {
            Shape::Globe { .. } => {
                use std::f32::consts::PI;
                from_lon_lat((u - 0.5) * 2.0 * PI, (0.5 - v) * PI)
            }
            Shape::Flat { width, height } => vec3(
                u * (width as f32 + 0.5) - 0.5,
                ((1.0 - v) * height as f32 - 0.5) * ROW,
                0.0,
            ),
        };
        self.nearest(p, 0)
    }

    /// Every cell within `steps` steps, nearest first.
    pub fn within(&self, cell: u32, steps: u32) -> Vec<u32> {
        let mut seen = std::collections::HashSet::from([cell]);
        let mut out = vec![cell];
        let mut start = 0;
        for _ in 0..steps {
            let end = out.len();
            for i in start..end {
                for n in self.near(out[i]) {
                    if seen.insert(n) {
                        out.push(n);
                    }
                }
            }
            start = end;
        }
        out
    }
}

/// Longitude and latitude in radians. North is `+y`.
pub fn lon_lat(p: Vec3) -> (f32, f32) {
    (libm::atan2f(p.x, p.z), libm::asinf(p.y.clamp(-1.0, 1.0)))
}

pub fn from_lon_lat(lon: f32, lat: f32) -> Vec3 {
    let c = libm::cosf(lat);
    vec3(c * libm::sinf(lon), libm::sinf(lat), c * libm::cosf(lon))
}

fn flat(w: u32, h: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut pos = Vec::with_capacity((w * h) as usize);
    let mut tris = Vec::new();
    for y in 0..h {
        for x in 0..w {
            pos.push(vec3(x as f32 + 0.5 * (y & 1) as f32, y as f32 * ROW, 0.0));
            if x + 1 < w && y + 1 < h {
                let (a, b) = (y * w + x, y * w + x + 1);
                let (c, d) = (a + w, b + w);
                if y & 1 == 0 {
                    tris.extend([[a, b, c], [b, d, c]]);
                } else {
                    tris.extend([[a, b, d], [a, d, c]]);
                }
            }
        }
    }
    (pos, tris)
}

fn globe(size: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let g = std::f32::consts::GOLDEN_RATIO;
    // Tilted so that no cell centre sits exactly on a pole.
    let tilt = |p: Vec3| {
        let p = p.normalize();
        let (s, c) = (0.198_669_33, 0.980_066_6);
        let q = vec3(p.x, p.y * c - p.z * s, p.y * s + p.z * c);
        vec3(q.x * c + q.y * s, q.y * c - q.x * s, q.z)
    };
    let mut pos: Vec<Vec3> = [
        (-1.0, g, 0.0),
        (1.0, g, 0.0),
        (-1.0, -g, 0.0),
        (1.0, -g, 0.0),
        (0.0, -1.0, g),
        (0.0, 1.0, g),
        (0.0, -1.0, -g),
        (0.0, 1.0, -g),
        (g, 0.0, -1.0),
        (g, 0.0, 1.0),
        (-g, 0.0, -1.0),
        (-g, 0.0, 1.0),
    ]
    .iter()
    .map(|&(x, y, z)| tilt(vec3(x, y, z)))
    .collect();
    #[rustfmt::skip]
    const FACES: [[u32; 3]; 20] = [
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    // Points along each shared edge, stored from the lower corner to the higher.
    let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
    let mut tris = Vec::with_capacity((20 * size * size) as usize);
    for [a, b, c] in FACES {
        for (p, q) in [(a, b), (b, c), (c, a)] {
            let key = (p.min(q), p.max(q));
            edges.entry(key).or_insert_with(|| {
                let first = pos.len() as u32;
                let (from, to) = (pos[key.0 as usize], pos[key.1 as usize]);
                for i in 1..size {
                    pos.push(from.lerp(to, i as f32 / size as f32).normalize());
                }
                first
            });
        }
        let on_edge = |p: u32, q: u32, i: u32| {
            if p < q {
                edges[&(p, q)] + i - 1
            } else {
                edges[&(q, p)] + size - i - 1
            }
        };
        let (pa, pb, pc) = (pos[a as usize], pos[b as usize], pos[c as usize]);
        // Row r runs from the a-b edge to the a-c edge.
        let mut rows: Vec<Vec<u32>> = Vec::with_capacity(size as usize + 1);
        for r in 0..=size {
            let mut row = Vec::with_capacity(r as usize + 1);
            for k in 0..=r {
                row.push(match (r, k) {
                    (0, _) => a,
                    (r, 0) if r == size => b,
                    (r, k) if r == size && k == size => c,
                    (r, 0) => on_edge(a, b, r),
                    (r, k) if k == r => on_edge(a, c, r),
                    (r, k) if r == size => on_edge(b, c, k),
                    _ => {
                        let s = size as f32;
                        let p = pa * (1.0 - r as f32 / s)
                            + pb * ((r - k) as f32 / s)
                            + pc * (k as f32 / s);
                        pos.push(p.normalize());
                        pos.len() as u32 - 1
                    }
                });
            }
            rows.push(row);
        }
        for r in 0..size as usize {
            for k in 0..=r {
                tris.push([rows[r][k], rows[r + 1][k], rows[r + 1][k + 1]]);
                if k < r {
                    tris.push([rows[r][k], rows[r + 1][k + 1], rows[r][k + 1]]);
                }
            }
        }
    }
    (pos, tris)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globe_is_closed_and_faces_out() {
        for size in [1, 2, 7] {
            let g = Grid::new(Shape::Globe { size });
            assert_eq!(g.len() as u32, 10 * size * size + 2);
            assert_eq!(g.tris.len() as u32, 20 * size * size);
            let fives = (0..g.len() as u32).filter(|&c| g.near(c).count() == 5);
            assert_eq!(fives.count(), 12);
            for t in &g.tris {
                let [a, b, c] = t.map(|i| g.pos[i as usize]);
                assert!((b - a).cross(c - a).dot(a) > 0.0);
            }
        }
    }

    #[test]
    fn uv_round_trips_on_both_shapes() {
        for shape in [
            Shape::Globe { size: 12 },
            Shape::Flat {
                width: 30,
                height: 17,
            },
        ] {
            let g = Grid::new(shape);
            for c in 0..g.len() as u32 {
                let (u, v) = g.uv(c);
                assert_eq!(g.at_uv(u, v), c, "{shape:?}");
            }
        }
    }
}
