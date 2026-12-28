//! Gradient-free value noise and a small random number generator.

use glam::Vec3;
use serde::{Deserialize, Serialize};

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

/// SplitMix64.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Rng(pub u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(mix(seed ^ 0x9e3779b97f4a7c15))
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        mix(self.0)
    }
    /// Uniform in `0.0..1.0`.
    pub fn f32(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn lattice(seed: u64, x: i32, y: i32, z: i32) -> f32 {
    let h = (x as u32 as u64)
        .wrapping_mul(0x8da6b343)
        .wrapping_add((y as u32 as u64).wrapping_mul(0xd8163841))
        .wrapping_add((z as u32 as u64).wrapping_mul(0xcb1ab31f));
    (mix(h ^ seed.wrapping_mul(0x9e3779b97f4a7c15)) >> 40) as f32 / (1u64 << 23) as f32 - 1.0
}

/// Smooth value noise in about `-1.0..1.0`.
pub fn value(seed: u64, p: Vec3) -> f32 {
    let f = p.floor();
    let t = p - f;
    let s = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (x, y, z) = (f.x as i32, f.y as i32, f.z as i32);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let edge = |dy, dz| {
        lerp(
            lattice(seed, x, y + dy, z + dz),
            lattice(seed, x + 1, y + dy, z + dz),
            s.x,
        )
    };
    lerp(
        lerp(edge(0, 0), edge(1, 0), s.y),
        lerp(edge(0, 1), edge(1, 1), s.y),
        s.z,
    )
}

/// Several octaves of [`value`], in about `-1.0..1.0`.
pub fn fbm(seed: u64, p: Vec3, octaves: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut q) = (0.0, 1.0, 0.0, p);
    for o in 0..octaves {
        sum += amp * value(seed.wrapping_add(o as u64 * 101), q);
        norm += amp;
        amp *= 0.5;
        // The offset keeps octaves from lining up on the lattice.
        q = q * 2.03 + Vec3::new(17.1, 31.7, 5.3);
    }
    sum / norm * 1.5
}

/// The same roughness that `map.frag` gives to coasts, so that harbours stand
/// where the water is drawn. `p` is in cells.
pub fn coast(p: Vec3) -> f32 {
    let hash = |p: Vec3| {
        let p = (p * Vec3::new(0.1031, 0.1030, 0.0973)).fract_gl();
        let p = p + p.dot(Vec3::new(p.y, p.x, p.z) + 33.33);
        ((p.x + p.y) * p.z).rem_euclid(1.0)
    };
    let noise = |p: Vec3| {
        let i = p.floor();
        let f = p - i;
        let f = f * f * (3.0 - 2.0 * f);
        let mut sum = 0.0;
        for k in 0..8 {
            let o = Vec3::new((k & 1) as f32, (k >> 1 & 1) as f32, (k >> 2) as f32);
            let w = o * f + (1.0 - o) * (1.0 - f);
            sum += hash(i + o) * w.x * w.y * w.z;
        }
        sum * 2.0 - 1.0
    };
    noise(p * 1.7) * 0.42 + noise(p * 4.3) * 0.2 + noise(p * 10.0) * 0.09 + noise(p * 23.0) * 0.045
}
