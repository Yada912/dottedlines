//! Weather: systems that form where the climate allows, drift with the wind and
//! change what units, trade and farms can do under them.

use crate::game::*;
use crate::worldgen::wind;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

/// Where a kind of weather can form.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum On {
    Land,
    Sea,
    #[default]
    Both,
}

/// How it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    Cloud,
    Swirl,
    Haze,
    Snow,
}

/// See the header of `data/weather.toml`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkyKind {
    pub name: String,
    #[serde(default)]
    pub on: On,
    pub temp: [f32; 2],
    pub rain: [f32; 2],
    pub share: f32,
    pub size: f32,
    pub days: [f32; 2],
    pub speed: f32,
    /// How strongly it turns away from the equator.
    #[serde(default)]
    pub poleward: f32,
    pub look: Look,
    #[serde(deserialize_with = "crate::content::de_color")]
    pub color: crate::content::Rgb,
    #[serde(default)]
    pub warn: bool,
    /// What it is called as it gets stronger, with {} for its own name.
    #[serde(default)]
    pub classes: Vec<String>,
    #[serde(default = "one")]
    pub sight: f32,
    #[serde(default = "one")]
    pub radar: f32,
    #[serde(default = "one")]
    pub orbit: f32,
    #[serde(default = "one")]
    pub aim: f32,
    #[serde(default = "one")]
    pub march: f32,
    #[serde(default = "one")]
    pub sail: f32,
    #[serde(default = "one")]
    pub fly: f32,
    #[serde(default = "one")]
    pub farms: f32,
    #[serde(default)]
    pub harm: f32,
    #[serde(default)]
    pub grounds: bool,
}
fn one() -> f32 {
    1.0
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeatherRules {
    pub cover: f32,
    pub most: usize,
    pub km: [f32; 2],
    pub season: f32,
}

/// One weather system.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sky {
    pub id: u32,
    /// Index in `content.skies`.
    pub kind: usize,
    pub pos: Vec3,
    pub cell: u32,
    pub km: f32,
    /// Hours it has lived and will live.
    pub age: f32,
    pub life: f32,
    /// How far its way bends off the wind, in radians.
    pub bend: f32,
    /// Its own name, for the kinds that have classes.
    pub name: String,
    /// How strong it gets at its height, 0 to 1.
    pub peak: f32,
    /// Cities that have been told.
    told: Vec<u32>,
}

impl Sky {
    /// 0 to 1: it builds up over the first hours and fades over the last ones.
    pub fn force(&self) -> f32 {
        let up = self.age / (self.life * 0.2).min(18.0);
        let down = (self.life - self.age) / (self.life * 0.3).min(30.0);
        up.min(down).clamp(0.0, 1.0)
    }
    /// How strong it is now, 0 to 1.
    pub fn power(&self) -> f32 {
        self.peak * self.force()
    }
}

impl Game {
    /// Degrees C on a cell at this time of the year.
    pub fn temperature(&self, cell: u32) -> f32 {
        self.temperature_on(cell, self.day() as f32 + self.tick as f32 % 24.0 / 24.0)
    }

    fn temperature_on(&self, cell: u32, day: f32) -> f32 {
        let w = &self.world;
        let mean = w.temp[cell as usize] as f32;
        let lat = w.lat(cell);
        // Warmest in late July in the north, and in late January in the south.
        let time = libm::cosf((day - 205.0) / 365.0 * TAU);
        let sea = if w.is_water(cell) { 0.35 } else { 1.0 };
        mean + self.content.rules.weather.season * (lat / 60.0).clamp(-1.3, 1.3) * time * sea
    }

    /// Longitude and latitude of a cell in radians. Flat worlds stretch their
    /// own piece of it.
    pub fn place_of(&self, cell: u32) -> (f32, f32) {
        let w = &self.world;
        let lat = w.lat(cell).to_radians();
        let turn = w.grid.uv(cell).0 - 0.5;
        let wide = match w.grid.shape {
            crate::grid::Shape::Globe { .. } => TAU,
            crate::grid::Shape::Flat { width, .. } => {
                let [south, north] = w.lat_range;
                let middle = libm::cosf(((south + north) / 2.0).to_radians());
                (width as f32 * w.cell_km / (6371.0 * middle.max(0.2))).min(TAU)
            }
        };
        (turn * wide, lat)
    }

    /// Where the sun stands overhead: longitude and latitude in radians. `ahead`
    /// is the part of an hour that has passed since the last tick.
    pub fn sun(&self, ahead: f64) -> (f32, f32) {
        let hour = (self.tick % HOURS_PER_DAY) as f64 + ahead;
        let day = self.day() as f32;
        let tilt = 23.4f32.to_radians() * libm::cosf((day - 172.0) / 365.0 * TAU);
        (((12.0 - hour) / 24.0) as f32 * TAU, tilt)
    }

    /// How high the sun is on a cell: 1 overhead, 0 on the horizon.
    pub fn sunlight(&self, cell: u32, ahead: f64) -> f32 {
        let ((lon, lat), (east, north)) = (self.place_of(cell), self.sun(ahead));
        libm::sinf(lat) * libm::sinf(north)
            + libm::cosf(lat) * libm::cosf(north) * libm::cosf(lon - east)
    }

    /// The local time on a cell, in hours.
    pub fn local_hour(&self, cell: u32) -> f32 {
        let hour = (self.tick % HOURS_PER_DAY) as f32;
        (hour + self.place_of(cell).0 / TAU * 24.0).rem_euclid(24.0)
    }

    /// How thick the ice on a sea cell is, 0 to 1. It follows the cold by some
    /// weeks, so it is thickest at the end of winter.
    pub(crate) fn ice_on(&self, cell: u32, day: u64) -> f32 {
        let t = self.temperature_on(cell, day as f32 - 35.0);
        ((-2.0 - t) / 5.0).clamp(0.0, 1.0)
    }

    /// How much snow or ice lies on a cell, 0 to 1.
    pub fn snow(&self, cell: u32) -> f32 {
        if self.world.is_water(cell) {
            let open = if self.has_channel(cell) { 0.3 } else { 1.0 };
            return self.ice_on(cell, self.day()) * open;
        }
        let t = self.temperature(cell);
        let wet = self.world.rain[cell as usize] as f32 / 100.0;
        ((1.0 - t) / 6.0).clamp(0.0, 1.0) * (wet * 4.0).clamp(0.15, 1.0)
    }

    /// How deep a place is in a system, 0 to 1.
    pub fn depth(&self, s: &Sky, at: Vec3) -> f32 {
        let far = self.km_between(s.pos, at) / s.km;
        // The outer third is only its edge.
        ((1.0 - far) * 3.0).clamp(0.0, 1.0) * s.force()
    }

    /// The strongest weather at a place, and how deep in it that is.
    pub fn sky_at(&self, at: Vec3) -> Option<(&Sky, f32)> {
        let mut best: Option<(&Sky, f32)> = None;
        // A chord is never longer than its arc, so this rules out most of
        // them without working out the arc.
        let unit = self.world.grid.spacing / self.world.cell_km;
        for s in &self.skies {
            let reach = s.km * unit;
            if s.pos.distance_squared(at) > reach * reach {
                continue;
            }
            let depth = self.depth(s, at);
            if depth > best.map_or(0.05, |b| b.1) {
                best = Some((s, depth));
            }
        }
        best
    }

    /// One effect of the weather at a place, 1 in fair weather.
    pub fn sky_effect(&self, at: Vec3, of: impl Fn(&SkyKind) -> f32) -> f32 {
        match self.sky_at(at) {
            Some((s, depth)) => 1.0 + (of(&self.content.skies[s.kind]) - 1.0) * depth,
            None => 1.0,
        }
    }

    /// The weather that keeps aircraft on the ground here.
    pub fn grounded_by(&self, at: Vec3) -> Option<&SkyKind> {
        let (s, depth) = self.sky_at(at)?;
        let k = &self.content.skies[s.kind];
        (k.grounds && depth > 0.5).then_some(k)
    }

    /// What a system is called: its class and name, or just its kind.
    pub fn sky_title(&self, s: &Sky) -> String {
        let k = &self.content.skies[s.kind];
        let n = k.classes.len();
        let class = ((s.power() * n as f32) as usize).min(n.saturating_sub(1));
        match k.classes.get(class) {
            Some(c) => c.replace("{}", &s.name),
            None => k.name.clone(),
        }
    }

    fn suits(&self, kind: usize, cell: u32) -> bool {
        let k = &self.content.skies[kind];
        let water = self.world.is_water(cell);
        let rain = self.world.rain[cell as usize] as f32 / 100.0;
        let temp = self.temperature(cell);
        (k.on == On::Both || (k.on == On::Sea) == water)
            && (k.temp[0]..=k.temp[1]).contains(&temp)
            && (k.rain[0]..=k.rain[1]).contains(&rain)
    }

    /// How many systems the world has room for, and their usual radius in km.
    fn sky_room(&self) -> (usize, f32) {
        let rules = &self.content.rules.weather;
        let cell = self.world.cell_km;
        let area = self.owner.len() as f32 * cell * cell * 0.866 * rules.cover;
        let of = |km: f32| area / (km * km * PI);
        let n = (of(rules.km[0]) as usize).clamp(2, rules.most);
        let km = libm::sqrtf(area / (n as f32 * PI)).clamp(rules.km[0], rules.km[1]);
        (n, km)
    }

    /// Weather that is already there when a game begins.
    pub(crate) fn first_weather(&mut self) {
        let (n, _) = self.sky_room();
        for _ in 0..n {
            self.new_sky();
        }
        for i in 0..self.skies.len() {
            self.skies[i].age = self.skies[i].life * self.rng.range(0.1, 0.8);
        }
    }

    fn new_sky(&mut self) {
        let (_, km) = self.sky_room();
        for _ in 0..12 {
            let cell = self.rng.below(self.owner.len()) as u32;
            let wet = self.world.rain[cell as usize] as f32 / 100.0;
            // Dry places keep a clear sky most of the time.
            let weights: Vec<f32> = (0..self.content.skies.len())
                .map(|k| match self.suits(k, cell) {
                    true => self.content.skies[k].share * (0.25 + wet).min(1.2),
                    false => 0.0,
                })
                .collect();
            let mut roll = self.rng.f32() * 1.6;
            let Some(kind) = weights.iter().position(|w| {
                roll -= w;
                roll < 0.0
            }) else {
                continue;
            };
            // Two systems don't share a place.
            let here = self.world.grid.pos[cell as usize];
            let taken = |s: &Sky| self.km_between(s.pos, here) < (s.km + km) * 0.7;
            if self.skies.iter().any(taken) {
                continue;
            }
            let k = &self.content.skies[kind];
            let (size, days) = (k.size, k.days);
            let named = !k.classes.is_empty() && !self.content.names.storms.is_empty();
            let mut name = String::new();
            if named {
                let all = &self.content.names.storms;
                name = all[self.storms as usize % all.len()].clone();
                self.storms += 1;
            }
            let id = self.new_id();
            let sky = Sky {
                name,
                peak: self.rng.f32(),
                id,
                kind,
                pos: here,
                cell,
                km: km * size * self.rng.range(0.75, 1.25),
                age: 0.0,
                life: self.rng.range(days[0], days[1]) * 24.0,
                bend: self.rng.range(-0.6, 0.6),
                told: Vec::new(),
            };
            self.skies.push(sky);
            return;
        }
    }

    /// An hour of weather.
    pub(crate) fn run_weather(&mut self) {
        if self.content.skies.is_empty() {
            return;
        }
        let (room, _) = self.sky_room();
        if self.tick.is_multiple_of(6) {
            let missing = room.saturating_sub(self.skies.len());
            for _ in 0..missing.div_ceil(4) {
                self.new_sky();
            }
        }
        let check = self.tick.is_multiple_of(6);
        for i in 0..self.skies.len() {
            let s = &self.skies[i];
            let k = &self.content.skies[s.kind];
            let grid = &self.world.grid;
            let up = if grid.is_globe() { s.pos } else { Vec3::Z };
            let lat = self.world.lat(s.cell);
            let north = if grid.is_globe() {
                (Vec3::Y - s.pos * s.pos.y).normalize_or_zero()
            } else {
                Vec3::Y
            };
            let away = north * k.poleward * lat.signum();
            let way = Quat::from_axis_angle(up, s.bend) * (wind(grid, s.pos, lat) + away);
            let step = way.normalize_or_zero() * k.speed * grid.spacing / self.world.cell_km;
            let pos = s.pos + step;
            let pos = if grid.is_globe() {
                pos.normalize()
            } else {
                pos
            };
            let cell = grid.nearest(pos, s.cell);
            // Off the edge of a flat map, or in a climate it can't live in.
            let lost = grid.pos[cell as usize].distance(pos) > grid.spacing * 2.0
                || (check && !self.suits(s.kind, cell));
            let s = &mut self.skies[i];
            s.pos = pos;
            s.cell = cell;
            s.age += 1.0;
            if lost {
                s.life = (s.life - if check { 14.0 } else { 3.0 }).max(s.age);
            }
        }
        self.skies.retain(|s| s.age < s.life);
        if self.tick.is_multiple_of(HOURS_PER_DAY) {
            self.storm_damage();
        }
    }

    fn storm_damage(&mut self) {
        for i in 0..self.skies.len() {
            let k = &self.content.skies[self.skies[i].kind];
            if !k.warn {
                continue;
            }
            let s = &self.skies[i];
            // An average one does what the data says.
            let force = match k.classes.is_empty() {
                true => 1.0,
                false => 0.4 + 1.6 * s.power() as f64,
            };
            let (harm, name) = (k.harm as f64 * force, self.sky_title(s));
            for c in 0..self.cities.len() {
                let depth = self.depth(&self.skies[i], self.cities[c].pos);
                if depth < 0.3 {
                    continue;
                }
                let city = &mut self.cities[c];
                let added = harm * depth as f64;
                city.damage = (city.damage + added).min(city.damage.max(0.6));
                let (id, owner, cell) = (c as u32, city.owner, city.cell);
                if !self.skies[i].told.contains(&id) {
                    self.skies[i].told.push(id);
                    let text = format!("{name} over {}", self.cities[c].name);
                    self.tell(owner, Tone::Info, cell, text);
                }
            }
        }
    }
}
