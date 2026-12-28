//! Everything drawn on top of the ground: routes, vehicles, cities and signs.

use crate::charts::Chart;
use crate::map_gl::{MapGl, Paint, Skies, Sun};
use crate::play::{Play, Select, Tool};
use crate::style::*;
use crate::symbols::{Marker, corners, icon, structure};
use crate::view::{Camera, Projection};
use dl_sim::content::{Domain, Mode, Role};
use dl_sim::game::{Building, Command, Lane, PLAYER, Place, Vehicle};
use dl_sim::units::{Host, Unit};
use dl_sim::{Grid, NONE};
use eframe::egui_glow::CallbackFn;
use egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, Vec2, vec2,
};
use glam::Vec3;
use std::sync::Arc;

/// Draws the world itself.
pub fn ground(ui: &Ui, map: &Arc<MapGl>, cam: &Camera, paint: Paint) {
    if cam.is_globe() {
        let (c, r) = (cam.rect.center(), cam.globe_radius());
        for i in 0..9 {
            let glow = Color32::from_rgb(70, 150, 190).gamma_multiply(0.03);
            ui.painter()
                .circle_filled(c, r + 1.0 + i as f32 * 1.6, glow);
        }
    }
    let (map, view, cell) = (map.clone(), cam.uniforms(), cam.cell);
    let draw = CallbackFn::new(move |info, painter| {
        let pixels = info.pixels_per_point;
        map.paint(painter.gl(), &view, cell, pixels, &paint);
    });
    ui.painter().add(egui::PaintCallback {
        rect: cam.rect,
        callback: Arc::new(draw),
    });
    if cam.is_globe() {
        ui.painter().circle_stroke(
            cam.rect.center(),
            cam.globe_radius(),
            Stroke::new(2.0, Color32::from_rgb(56, 96, 118)),
        );
    }
}

/// A point on a path with the corners of the cell grid smoothed away. The path
/// starts and ends at exact points.
fn smooth(grid: &Grid, path: &[u32], ends: [Vec3; 2], i: usize) -> Vec3 {
    if i == 0 {
        return ends[0];
    }
    if i == path.len() - 1 {
        return ends[1];
    }
    let r = 3.min(i).min(path.len() - 1 - i);
    let sum: Vec3 = path[i - r..=i + r]
        .iter()
        .map(|&c| grid.pos[c as usize])
        .sum();
    let p = sum / (2 * r + 1) as f32;
    if grid.is_globe() { p.normalize() } else { p }
}

fn along(grid: &Grid, path: &[u32], ends: [Vec3; 2], at: f64) -> Vec3 {
    let last = path.len() - 1;
    let i = (at as usize).min(last);
    let t = (at - i as f64).clamp(0.0, 1.0) as f32;
    smooth(grid, path, ends, i).lerp(smooth(grid, path, ends, (i + 1).min(last)), t)
}

/// A route on screen, in the pieces that are in view.
pub fn route_lines(
    cam: &Camera,
    grid: &Grid,
    path: &[u32],
    ends: [Vec3; 2],
) -> Vec<Vec<(Pos2, usize)>> {
    let mut lines = vec![Vec::new()];
    for i in 0..path.len() {
        let p = cam.project(smooth(grid, path, ends, i));
        let last = lines.last_mut().expect("never empty");
        match p {
            // A long jump is the seam of the unrolled map.
            Some(p)
                if last
                    .last()
                    .is_none_or(|q: &(Pos2, usize)| q.0.distance(p) < cam.rect.width() / 2.0) =>
            {
                last.push((p, i));
            }
            Some(p) => lines.push(vec![(p, i)]),
            None => lines.push(Vec::new()),
        }
    }
    lines.retain(|l| l.len() > 1);
    lines
}

/// Planned things shown beside a city.
const MOST_SIGNS: usize = 6;

impl Play {
    /// Draws the overlay and notes where everything clickable is.
    pub fn draw_overlay(&mut self, painter: &Painter) {
        self.targets.clear();
        self.snaps.clear();
        self.lane_lines.clear();
        let size = self.camera.cell_size();
        self.draw_deposits(painter, size);
        self.name_storms(painter);
        if let Some(p) = self.suggested.and_then(|c| self.on_screen(c)) {
            let t = (painter.ctx().input(|i| i.time) * 0.8).fract() as f32;
            let ring = Stroke::new(2.0, WARN.gamma_multiply(1.0 - t));
            painter.circle_stroke(p, 6.0 + 22.0 * t, ring);
            painter.circle(p, 5.0, WARN, Stroke::new(1.5, BACK));
        }
        self.draw_lanes(painter);
        self.draw_vehicles(painter, size);
        self.draw_cities(painter, size);
        self.draw_forces(painter);
        self.draw_plans(painter, size);
        self.draw_ghost(painter, size);
        self.draw_payments(painter);
    }

    /// The weather for the map shader. What is close to the view comes first.
    pub fn skies(&self, time: f64) -> Skies {
        let world = &self.game.world;
        let mut out = Skies {
            time: (time % 3600.0) as f32,
            ..Skies::default()
        };
        if !self.clouds {
            return out;
        }
        for s in &self.game.skies {
            let k = &self.game.content.skies[s.kind];
            let at = s.pos / world.grid.spacing;
            out.at.push([at.x, at.y, at.z, s.km / world.cell_km]);
            let [r, g, b] = k.color.map(|c| c as f32 / 255.0);
            let look = k.look as usize as f32 + s.force().min(0.99);
            out.look.push([r, g, b, look]);
        }
        out
    }

    /// Day and night. When days fly past, the night gets fainter, so the map
    /// doesn't flicker.
    pub fn daylight(&self) -> Sun {
        if !self.night || self.chart != Chart::Ground {
            return Sun::default();
        }
        let (lon, lat) = self.game.sun(self.partial_tick);
        let grid = &self.game.world.grid;
        let mut flat = [1.0, 1.0, 0.0, 0.0];
        if !grid.is_globe() {
            let last = grid.len() as u32 - 1;
            let (a, b) = (grid.pos[0], grid.pos[last as usize]);
            let (p, q) = (self.game.place_of(0), self.game.place_of(last));
            let (x, y) = ((q.0 - p.0) / (b.x - a.x), (q.1 - p.1) / (b.y - a.y));
            flat = [x, y, p.0 - a.x * x, p.1 - a.y * y];
        }
        Sun {
            dark: (14.0 / self.rate()).min(1.0) as f32,
            at: [lon, lat],
            flat,
        }
    }

    /// Warm light around cities where it is dark.
    fn city_lights(&self, p: &Painter, at: Pos2, r: f32, cell: u32, dark: f32) {
        let high = self.game.sunlight(cell, self.partial_tick);
        let night = (0.5 - high / 0.3).clamp(0.0, 1.0) * dark;
        if night <= 0.05 {
            return;
        }
        for (far, light) in [(3.4, 10.0), (2.4, 18.0), (1.6, 34.0)] {
            let glow = Color32::from_rgba_unmultiplied(255, 196, 110, (light * night) as u8);
            p.circle_filled(at, r * far, glow);
        }
    }

    /// Names the weather that is worth going around.
    fn name_storms(&self, p: &Painter) {
        if !self.clouds {
            return;
        }
        let size = self.camera.cell_size() / self.game.world.cell_km;
        for s in &self.game.skies {
            let k = &self.game.content.skies[s.kind];
            if !k.warn || s.force() < 0.3 || s.km * size < 34.0 {
                continue;
            }
            if let Some(at) = self.in_view(s.pos) {
                let at = at + vec2(0.0, s.km * size * 0.42);
                let font = FontId::new(11.0, bold());
                let color = rgb(k.color);
                let text = self.game.sky_title(s).to_uppercase();
                for d in [vec2(1.0, 1.0), vec2(-1.0, 1.0)] {
                    p.text(at + d, Align2::CENTER_CENTER, &text, font.clone(), BACK);
                }
                p.text(at, Align2::CENTER_CENTER, text, font, color);
            }
        }
    }

    fn draw_deposits(&self, painter: &Painter, size: f32) {
        let dig =
            matches!(self.tool, Tool::Build(k) if self.game.content.buildings[k].harvest > 0.0);
        let show = matches!(self.tool, Tool::City | Tool::Expand | Tool::Land);
        let least = match (dig, show) {
            (true, _) => 3.0,
            (_, true) => 6.0,
            _ => 13.0,
        };
        if size < least {
            return;
        }
        let r = (size * 0.17).clamp(2.2, 5.0) * if dig { 1.4 } else { 1.0 };
        for &(cell, good) in &self.deposits {
            let Some(p) = self.on_screen(cell) else {
                continue;
            };
            let color = rgb(self.game.content.goods[good as usize].color);
            let points = vec![
                p + vec2(0.0, -r),
                p + vec2(r, 0.0),
                p + vec2(0.0, r),
                p + vec2(-r, 0.0),
            ];
            let edge = Stroke::new(0.8, BACK);
            painter.add(Shape::convex_polygon(points, color, edge));
        }
    }

    fn on_screen(&self, cell: u32) -> Option<Pos2> {
        self.camera
            .project(self.game.world.grid.pos[cell as usize])
            .filter(|p| self.camera.rect.expand(20.0).contains(*p))
    }

    fn draw_lanes(&mut self, painter: &Painter) {
        self.draw_tracks(painter, self.camera.cell_size());
        let g = &self.game;
        let grid = &g.world.grid;
        let mine = |c: u32| g.cities[c as usize].owner == PLAYER;
        let picked = |l: &Lane| match self.selected {
            Some(Select::Lane(id)) => id == l.id,
            Some(Select::City(c)) => l.a == c || l.b == c,
            _ => false,
        };
        let size = self.camera.cell_size();
        for l in &g.lanes {
            let (strong, own) = (picked(l), mine(l.a) || mine(l.b));
            let road = l.mode == Mode::Road;
            let air = l.mode == Mode::Air;
            if !(own || strong || (road && size > 9.0)) {
                continue;
            }
            let color = match (road, strong) {
                (_, true) => WARN,
                (true, _) => Color32::from_rgb(196, 184, 150).gamma_multiply(0.75),
                _ if air => Color32::WHITE.gamma_multiply(0.10),
                _ if g.is_risky(l) => BAD.gamma_multiply(0.7),
                (false, _) => ACCENT.gamma_multiply(0.24),
            };
            let color = if l.open {
                color
            } else {
                BAD.gamma_multiply(0.5)
            };
            let width = if strong { 1.8 } else { 1.2 };
            for line in route_lines(&self.camera, grid, &l.path, self.ends(&l.path)) {
                let points: Vec<Pos2> = line.iter().map(|p| p.0).collect();
                let stroke = Stroke::new(width, color);
                if l.built < 1.0 {
                    // The finished part is solid.
                    let end = (l.built * l.path.len() as f64) as usize;
                    let split = line.partition_point(|p| p.1 <= end).max(1);
                    if split > 1 {
                        painter.line(points[..split].to_vec(), stroke);
                    }
                    painter.extend(Shape::dashed_line(&points[split - 1..], stroke, 3.0, 5.0));
                } else if air {
                    painter.extend(Shape::dashed_line(&points, stroke, 2.0, 6.0));
                } else if road {
                    road_line(painter, points, l.level, color, strong, size);
                } else {
                    painter.extend(Shape::dashed_line(&points, stroke, 5.0, 4.0));
                }
                if own {
                    self.lane_lines.push((l.id, line));
                }
            }
        }
        if let Some(Select::Lane(id)) = self.selected
            && let Some(l) = self.game.lane(id)
        {
            let via = self.moving_via.as_ref().map_or(&l.via, |m| &m.via);
            let handles: Vec<Pos2> = via.iter().filter_map(|&v| self.on_screen(v)).collect();
            for p in &handles {
                painter.circle(*p, 6.0, PANEL, Stroke::new(2.0, WARN));
            }
        }
    }

    fn position(&self, v: &Vehicle) -> Option<(Vec3, Vec3)> {
        let Place::Moving { path, at, .. } = &v.place else {
            return None;
        };
        let grid = &self.game.world.grid;
        let step = self.game.vehicle_speed(v) / self.game.world.cell_km as f64;
        let at = at + step * self.partial_tick.min(1.0);
        let ends = self.ends(path);
        Some((
            along(grid, path, ends, at),
            along(grid, path, ends, at + 0.7),
        ))
    }

    pub fn vehicle_position(&self, v: &Vehicle) -> Option<Vec3> {
        self.position(v).map(|p| p.0)
    }

    fn draw_vehicles(&mut self, painter: &Painter, size: f32) {
        let scale = (size / 16.0).clamp(0.55, 1.25);
        let mut targets = Vec::new();
        for v in &self.game.vehicles {
            let kind = &self.game.content.vehicles[v.kind];
            let road = kind.mode == Mode::Road;
            let picked = self.selected == Some(Select::Vehicle(v.id));
            if road && size < 7.0 && !picked {
                continue;
            }
            let Some((here, next)) = self.position(v) else {
                continue;
            };
            // Foreign ships disappear in the fog.
            if v.owner != PLAYER
                && let Place::Moving { path, at, .. } = &v.place
                && !self.seen[path[(*at as usize).min(path.len() - 1)] as usize]
            {
                continue;
            }
            let Some(p) = self.camera.project(here) else {
                continue;
            };
            if !self.camera.rect.expand(20.0).contains(p) {
                continue;
            }
            let ahead = self.camera.project(next).map_or(Vec2::RIGHT, |q| q - p);
            let dir = if ahead.length() > 0.01 {
                ahead.normalized()
            } else {
                Vec2::RIGHT
            };
            let color = rgb(self.game.nations[v.owner as usize].color);
            let light = color.lerp_to_gamma(Color32::WHITE, 0.45);
            if kind.mode == Mode::Air {
                let r = 5.5 + (kind.capacity as f32 / 70.0).sqrt();
                airliner(painter, p, dir, r * scale, light);
            } else if road {
                let r = 2.4 * scale;
                painter.circle(p, r, light, Stroke::new(1.0, BACK));
            } else {
                let r = 7.5 * (kind.capacity.max(24.0) as f32 / 24.0).powf(0.28);
                ship(painter, p, dir, r * scale, light, v.settlers.is_some());
                // A harbour icebreaker goes ahead of ships in the ice.
                if let Place::Moving { path, at, .. } = &v.place
                    && self
                        .game
                        .has_channel(path[(*at as usize).min(path.len() - 1)])
                    && size > 8.0
                {
                    let front = p + dir * (r + 9.0) * scale;
                    ship(painter, front, dir, 5.5 * scale, WARN, false);
                }
                if let Some(c) = &v.cargo
                    && size > 8.0
                {
                    let good = rgb(self.game.content.goods[c.good].color);
                    painter.circle(p, 2.4 * scale, good, Stroke::new(1.0, BACK));
                }
            }
            if picked {
                painter.circle_stroke(p, 13.0, Stroke::new(1.5, WARN));
            }
            targets.push((p, 8.0, Select::Vehicle(v.id)));
        }
        self.targets.extend(targets);
    }

    fn draw_cities(&mut self, painter: &Painter, size: f32) {
        let mut signs: Vec<Rect> = Vec::new();
        let mut order: Vec<usize> = (0..self.game.cities.len()).collect();
        // The player's cities and then the largest get their names first.
        order.sort_by(|&a, &b| {
            let key = |i: usize| {
                let c = &self.game.cities[i];
                (c.owner != PLAYER, -c.population)
            };
            key(a)
                .partial_cmp(&key(b))
                .expect("populations are numbers")
        });
        self.chips.clear();
        self.coming.clear();
        let dark = self.daylight().dark;
        for i in order {
            let stacked = self.draw_structures(painter, i, size);
            let stacked = stacked + self.draw_coming(painter, i, size, stacked);
            let c = &self.game.cities[i];
            let color = rgb(self.game.nations[c.owner as usize].color);
            let light = color.lerp_to_gamma(Color32::WHITE, 0.35);
            let picked = self.selected == Some(Select::City(i as u32));
            let Some(p) = self.in_view(c.pos) else {
                continue;
            };
            let level = c.buildings[0].size as f32;
            let rank = self.game.city_rank(c);
            if c.owner == PLAYER {
                self.snaps.push((p, c.cell, c.pos));
            }
            let r = city_radius(level, size);
            self.city_lights(painter, p, r, c.cell, dark);
            let body = Rect::from_center_size(p, Vec2::splat(r * 2.0));
            settlement(painter, body, rank, color, light);
            if c.buildings.iter().any(|b| !b.work.is_empty()) && size > 9.0 {
                let ring = Stroke::new(1.0, WARN);
                painter.rect_stroke(body.expand(3.5), 0.0, ring, StrokeKind::Middle);
            }
            if picked {
                let ring = Stroke::new(1.5, Color32::WHITE);
                painter.rect_stroke(body.expand(6.0), 0.0, ring, StrokeKind::Middle);
            }
            self.targets.push((p, r + 5.0, Select::City(i as u32)));
            if size < 4.0 && !picked && c.owner != PLAYER {
                continue;
            }
            let font = FontId::proportional(if size > 14.0 { 13.0 } else { 11.0 });
            let seat = self.game.nations[c.owner as usize].capital == i as u32;
            let name = match seat {
                true => format!("★ {}", c.name),
                false => c.name.clone(),
            };
            let text = painter.layout_no_wrap(name, font, TEXT);
            // Beside the city, on the side where the fewest units are in the way.
            let gap = r + 6.0;
            let spots = [
                (vec2(gap, 0.0), Align2::LEFT_CENTER),
                (vec2(-gap, 0.0), Align2::RIGHT_CENTER),
                (vec2(0.0, -gap), Align2::CENTER_BOTTOM),
                (vec2(0.0, gap + stacked), Align2::CENTER_TOP),
            ];
            let rects = spots.map(|(o, a)| a.anchor_size(p + o, text.size()));
            let crowd = |r: &Rect| {
                let r = r.expand2(vec2(14.0, 9.0));
                let still = |m: &&Marker| {
                    // Passing aircraft would make the names jump about.
                    let u = m.ids.first().and_then(|&id| self.game.unit(id));
                    u.is_none_or(|u| self.game.kind_of(u).domain != Domain::Air)
                };
                let near = self.markers.iter().filter(|m| r.contains(m.at));
                near.filter(still).count()
            };
            let rect = rects.into_iter().min_by_key(crowd).unwrap_or(rects[0]);
            if !picked && signs.iter().any(|s| s.intersects(rect)) {
                continue;
            }
            signs.push(rect.expand(3.0));
            painter.rect_filled(rect.expand2(vec2(4.0, 1.0)), 2.0, BACK.gamma_multiply(0.62));
            painter.galley(rect.min, text, TEXT);
        }
    }

    /// A chip for every structure, side by side where they stand close together.
    /// Returns the height of the row under the city.
    fn draw_structures(&mut self, painter: &Painter, i: usize, size: f32) -> f32 {
        let c = &self.game.cities[i];
        let own = c.owner == PLAYER;
        let color = rgb(self.game.nations[c.owner as usize].color);
        let light = color.lerp_to_gamma(Color32::WHITE, 0.45);
        let outpost = |b: &Building| self.game.content.buildings[b.kind].role == Role::Outpost;
        let seen = |b: &Building| own || !self.fog || self.seen[b.cell as usize];
        if size < 8.5 {
            // From afar only outposts show, as dots.
            for b in c.buildings.iter().filter(|b| outpost(b) && seen(b)) {
                if let Some(p) = self.in_view(b.pos).filter(|_| size > 3.0) {
                    painter.circle(p, 2.4, light, Stroke::new(1.0, BACK));
                }
            }
            return 0.0;
        }
        let r = (size * 0.3).clamp(6.0, 9.5);
        let wide = r * 2.0 + 2.0;
        let mut under = 0.0;
        let home = self.in_view(c.pos);
        // Rows of chips: where they are, and the buildings in them.
        let mut rows: Vec<(Pos2, bool, Vec<usize>)> = Vec::new();
        for (slot, b) in c.buildings.iter().enumerate().skip(1) {
            if outpost(b) && !seen(b) {
                continue;
            }
            let Some(at) = self.in_view(b.pos) else {
                continue;
            };
            // Harbours always show where they touch the water.
            let dock = self.game.content.buildings[b.kind].water > 0;
            let near = if dock { r * 0.9 } else { r * 1.8 };
            let town = home.is_some_and(|h| h.distance(at) < near);
            let row = rows.iter_mut().find(|q| match (q.1, town) {
                (true, true) => true,
                (false, false) => q.0.distance(at) < wide,
                _ => false,
            });
            match row {
                Some(q) => q.2.push(slot),
                None => rows.push((at, town, vec![slot])),
            }
        }
        for (mut at, town, slots) in rows {
            if town {
                let level = c.buildings[0].size as f32;
                at = home.unwrap_or(at);
                at.y += city_radius(level, size) + r + 5.0;
                under = r * 2.0 + 4.0;
            }
            at.x -= wide * (slots.len() as f32 - 1.0) / 2.0;
            for slot in slots {
                let b = &self.game.cities[i].buildings[slot];
                let k = &self.game.content.buildings[b.kind];
                let body = Rect::from_center_size(at, Vec2::splat(r * 2.0));
                let open = b.size > 0;
                let edge = match (b.work.is_empty(), open) {
                    _ if b.broken > 0.0 => BAD,
                    (false, _) => WARN,
                    (true, _) => light.gamma_multiply(0.7),
                };
                let s = Stroke::new(1.0, edge);
                painter.rect(body, 2.0, BACK.gamma_multiply(0.88), s, StrokeKind::Inside);
                if self.selected == Some(Select::Site(b.id)) {
                    let ring = Stroke::new(1.5, Color32::WHITE);
                    painter.rect_stroke(body.expand(2.5), 2.0, ring, StrokeKind::Middle);
                }
                let color = match open {
                    _ if b.broken > 0.0 => BAD,
                    true => light,
                    false => DIM,
                };
                structure(painter, at, r * 0.62, &k.icon, color);
                if own {
                    // How many units wait inside.
                    let n = self.waiting(i as u32, b);
                    if n > 0 {
                        let q = body.right_top() + vec2(-1.0, 1.0);
                        painter.circle_filled(q, 5.5, ACCENT);
                        let font = FontId::new(9.0, bold());
                        painter.text(q, Align2::CENTER_CENTER, n, font, BACK);
                    }
                    self.chips.push((at, r, i as u32, slot));
                    self.snaps.push((at, b.cell, b.pos));
                }
                at.x += wide;
            }
        }
        under
    }

    /// Under the buildings of a city: what is planned there, dashed, and units
    /// being raised. Returns the height of the row.
    fn draw_coming(&mut self, painter: &Painter, i: usize, size: f32, above: f32) -> f32 {
        let g = &self.game;
        let c = &g.cities[i];
        if c.owner != PLAYER || size < 8.5 || !self.show_plans {
            return 0.0;
        }
        let Some(home) = self.in_view(c.pos) else {
            return 0.0;
        };
        enum Sign<'a> {
            Building(&'a dl_sim::content::Icon),
            Unit(dl_sim::content::Class),
        }
        // What it is, how far it is, whether it has begun, and words for it.
        let mut all: Vec<(Sign, f32, bool, String)> = Vec::new();
        for j in g.jobs.iter().filter(|j| j.city == i as u32) {
            let k = g.standard(PLAYER, j.design);
            let done = (j.done / k.build_days.max(0.1)).clamp(0.0, 1.0) as f32;
            let text = format!("{}, {:.0}% ready", k.name, done * 100.0);
            all.push((Sign::Unit(k.class), done, true, text));
        }
        for p in &g.nations[PLAYER as usize].queue {
            let saved = (p.saved / p.cost.max(1.0)).clamp(0.0, 1.0) as f32;
            let text = format!("Planned: {}, {:.0}% paid", p.text, saved * 100.0);
            let sign = match p.command {
                Command::Build { city, kind, .. } if city == i as u32 => {
                    // Those away from the city show where they will stand.
                    if p.cell.is_some_and(|x| x != c.cell) {
                        continue;
                    }
                    Sign::Building(&g.content.buildings[kind].icon)
                }
                Command::Upgrade { city, slot, .. } if city == i as u32 => {
                    let Some(b) = c.buildings.get(slot) else {
                        continue;
                    };
                    Sign::Building(&g.content.buildings[b.kind].icon)
                }
                Command::Raise {
                    city,
                    kind,
                    cell: None,
                    ..
                } if city == i as u32 => Sign::Unit(g.standard(PLAYER, kind).class),
                _ => continue,
            };
            all.push((sign, saved, false, text));
        }
        if all.is_empty() {
            return 0.0;
        }
        let more = all.len().saturating_sub(MOST_SIGNS);
        all.truncate(MOST_SIGNS);
        let r = (size * 0.24).clamp(5.5, 8.0);
        let wide = r * 2.0 + 3.0;
        let level = c.buildings[0].size as f32;
        let mut at = home;
        at.y += city_radius(level, size) + above + r + 6.0;
        at.x -= wide * (all.len() as f32 - 1.0) / 2.0;
        let mut shown = Vec::new();
        for (sign, done, begun, text) in all {
            let body = Rect::from_center_size(at, Vec2::splat(r * 2.0));
            painter.rect_filled(body, 2.0, BACK.gamma_multiply(0.8));
            let color = if begun { ACCENT } else { WARN };
            let edge = Stroke::new(1.0, color);
            if begun {
                painter.rect_stroke(body, 2.0, edge, StrokeKind::Inside);
            } else {
                let [a, b, c, d] = [
                    body.left_top(),
                    body.right_top(),
                    body.right_bottom(),
                    body.left_bottom(),
                ];
                painter.extend(Shape::dashed_line(&[a, b, c, d, a], edge, 3.0, 2.0));
            }
            // How much of it is done or paid.
            let low = body.left_bottom() - vec2(0.0, 2.0);
            let bar = Rect::from_min_size(low, vec2(body.width() * done, 2.0));
            painter.rect_filled(bar, 0.0, color);
            let ink = TEXT.gamma_multiply(if begun { 1.0 } else { 0.75 });
            match sign {
                Sign::Building(sign) => structure(painter, at, r * 0.6, sign, ink),
                Sign::Unit(class) => icon(painter, at, r * 0.6, Some(class), ink),
            }
            shown.push((at, r, text));
            at.x += wide;
        }
        if more > 0 {
            let font = FontId::proportional(10.0);
            let at = at - vec2(r * 0.6, 0.0);
            painter.text(at, Align2::LEFT_CENTER, format!("+{more}"), font, WARN);
        }
        self.coming.extend(shown);
        r * 2.0 + 5.0
    }

    /// The exact ends of a route: the structures it links.
    fn ends(&self, path: &[u32]) -> [Vec3; 2] {
        let end = |c: u32, next: u32| match self.game.world.is_water(next) {
            true => self.game.berth(c),
            false => self.game.place_at(c),
        };
        let last = path.len() - 1;
        [
            end(path[0], path[1.min(last)]),
            end(path[last], path[last.saturating_sub(1)]),
        ]
    }

    /// Roads that don't link two cities.
    fn draw_tracks(&mut self, painter: &Painter, size: f32) {
        let grid = &self.game.world.grid;
        for t in &self.game.tracks {
            let strong = self.selected == Some(Select::Track(t.id));
            if t.owner != PLAYER && size < 9.0 {
                continue;
            }
            let color = if strong { WARN } else { ROAD };
            for line in route_lines(&self.camera, grid, &t.path, t.ends) {
                let points: Vec<Pos2> = line.iter().map(|p| p.0).collect();
                if t.built < 1.0 {
                    let s = Stroke::new(1.3, color);
                    painter.extend(Shape::dashed_line(&points, s, 3.0, 5.0));
                } else {
                    road_line(painter, points, t.level, color, strong, size);
                }
                if t.owner == PLAYER {
                    self.lane_lines.push((t.id, line));
                }
            }
        }
    }

    /// What is about to be placed, under the pointer.
    /// Beside the pointer while borders are drawn: the cities they take in, or
    /// why they can't.
    fn border_note(&self, p: &Painter, at: Pos2, city: u32) {
        let g = &self.game;
        let taken = g.taken_in(city, &self.painting);
        if taken.is_empty() {
            return;
        }
        let have = g.province_cities(g.cities[city as usize].seat).len() + taken.len();
        let most = g.content.rules.province.cities;
        let names: Vec<&str> = taken
            .iter()
            .map(|&c| g.cities[c as usize].name.as_str())
            .collect();
        let ok = g.can_paint(city, &self.painting).is_ok();
        let mut text = format!("Takes in {}", names.join(", "));
        text += &match ok {
            true => format!("\n{have} of {most} cities"),
            false => format!("\n{have} cities, but {most} is the most. This won't work"),
        };
        let color = if ok { GOOD } else { BAD };
        let text = p.layout(text, FontId::proportional(12.5), color, 320.0);
        let body = Rect::from_min_size(at + vec2(18.0, 14.0), text.size()).expand(6.0);
        p.rect(body, 2.0, BACK, Stroke::new(1.0, color), StrokeKind::Inside);
        p.galley(body.min + vec2(6.0, 6.0), text, color);
        for &c in &taken {
            if let Some(q) = self.on_screen(g.cities[c as usize].cell) {
                p.circle_stroke(q, 15.0, Stroke::new(2.0, color));
            }
        }
    }

    fn draw_ghost(&self, painter: &Painter, size: f32) {
        let Some((cell, at, on)) = self.aim() else {
            return;
        };
        let Some(p) = self.in_view(at) else { return };
        if let Tool::Province(city) = self.tool {
            self.border_note(painter, p, city);
            return;
        }
        let r = (size * 0.3).clamp(8.0, 11.0);
        let body = Rect::from_center_size(p, Vec2::splat(r * 2.0));
        let frame = |ok: bool| {
            let color = if ok { GOOD } else { BAD };
            let s = Stroke::new(1.5, color);
            painter.rect(body, 2.0, BACK.gamma_multiply(0.8), s, StrokeKind::Inside);
            if on {
                corners(painter, body.expand(5.0), Stroke::new(1.5, color));
            }
        };
        match self.tool {
            Tool::Build(kind) => {
                let site = self.build_at(kind);
                frame(site.is_ok());
                let k = &self.game.content.buildings[kind];
                structure(painter, p, r * 0.62, &k.icon, Color32::WHITE);
                if k.role == Role::Outpost
                    && let Ok((_, _, city)) = site
                {
                    let c = &self.game.cities[city as usize];
                    let s = Stroke::new(1.0, GOOD.gamma_multiply(0.6));
                    self.trail(painter, c.pos, at, s, true);
                }
            }
            Tool::City => {
                let ok = self.game.can_found(PLAYER, cell).is_ok();
                let color = if ok { GOOD } else { BAD };
                painter.circle(p, 5.0, Color32::WHITE, Stroke::new(2.0, color));
            }
            Tool::Defend(kind) | Tool::Place { kind, .. } => {
                let ok = match self.tool {
                    Tool::Place { city, .. } => {
                        let can = self.game.can_raise(PLAYER, city, kind, Some(cell));
                        can.is_ok()
                    }
                    _ => self.defender(kind, cell).is_ok(),
                };
                frame(ok);
                let k = &self.game.content.units[kind];
                icon(painter, p, r * 0.6, Some(k.class), Color32::WHITE);
                // How far it reaches from here.
                let reach = |&w: &usize| self.game.arms[w].range_km;
                let km = k.weapons.iter().map(reach).fold(k.radar_air_km, f32::max);
                self.ring(painter, at, km, Stroke::new(1.2, ACCENT), true);
            }
            Tool::Road(level) => {
                painter.circle(p, 4.0, ROAD, Stroke::new(1.5, BACK));
                let Some((_, start)) = self.road_from else {
                    return;
                };
                if let Some(q) = self.in_view(start) {
                    painter.circle(q, 4.0, ROAD, Stroke::new(1.5, Color32::WHITE));
                }
                if let Some((_, Ok((path, _)))) = &self.road_plan {
                    let grid = &self.game.world.grid;
                    for line in route_lines(&self.camera, grid, path, [start, at]) {
                        let points: Vec<Pos2> = line.iter().map(|p| p.0).collect();
                        road_line(painter, points, level, GOOD, true, size);
                    }
                }
            }
            _ => {}
        }
    }

    /// What will be where. Of other nations only the place shows, on land that
    /// has been seen.
    fn draw_plans(&self, painter: &Painter, size: f32) {
        if !self.show_plans {
            return;
        }
        let r = (size * 0.3).clamp(7.0, 10.0);
        let dashes = |p: Pos2, r: f32, color: Color32| {
            let ring: Vec<Pos2> = (0..=24)
                .map(|i| p + r * Vec2::angled(i as f32 * std::f32::consts::TAU / 24.0))
                .collect();
            painter.circle_filled(p, r, BACK.gamma_multiply(0.75));
            let s = Stroke::new(1.4, color);
            painter.extend(Shape::dashed_line(&ring, s, 4.0, 3.0));
        };
        for (i, n) in self.game.nations.iter().enumerate() {
            for p in &n.queue {
                let Some(cell) = p.cell else { continue };
                if i != PLAYER as usize {
                    let seen = self.seen[cell as usize];
                    let held = self.game.reserved(PLAYER, cell) == Some(i as u8);
                    if seen
                        && held
                        && size > 5.0
                        && let Some(at) = self.on_screen(cell)
                    {
                        dashes(at, r * 0.6, rgb(n.color));
                    }
                    continue;
                }
                let color = if p.stuck.is_empty() { WARN } else { BAD };
                if p.path.len() > 1 {
                    let grid = &self.game.world.grid;
                    let s = Stroke::new(1.8, color.gamma_multiply(0.8));
                    for line in route_lines(&self.camera, grid, &p.path, self.ends(&p.path)) {
                        let points: Vec<Pos2> = line.iter().map(|p| p.0).collect();
                        painter.extend(Shape::dashed_line(&points, s, 5.0, 5.0));
                    }
                    continue;
                }
                let Some(at) = self.on_screen(cell) else {
                    continue;
                };
                match p.command {
                    Command::Expand { .. } => {
                        dashes(at, r, color);
                        let flag = [
                            vec2(-0.3, 0.55),
                            vec2(-0.3, -0.6),
                            vec2(0.5, -0.3),
                            vec2(-0.3, 0.0),
                        ];
                        let flag = flag.map(|v| at + v * r).to_vec();
                        painter.line(flag, Stroke::new(1.4, Color32::WHITE));
                    }
                    Command::FoundCity { .. } => {
                        dashes(at, r, color);
                        painter.circle_filled(at, r * 0.35, Color32::WHITE);
                    }
                    Command::Build { kind, .. } => {
                        // Buildings in a city show in its own plan.
                        if self.game.cities.iter().any(|c| c.cell == cell) {
                            continue;
                        }
                        dashes(at, r, color);
                        let icon = &self.game.content.buildings[kind].icon;
                        structure(painter, at, r * 0.55, icon, Color32::WHITE);
                    }
                    Command::Raise {
                        kind,
                        cell: Some(_),
                        ..
                    } => {
                        dashes(at, r, color);
                        let class = self.game.standard(PLAYER, kind).class;
                        icon(painter, at, r * 0.55, Some(class), Color32::WHITE);
                    }
                    _ => {}
                }
            }
        }
    }

    /// Aircraft on the ground at one of the player's bases. Everything else is
    /// on the map itself.
    fn waiting(&self, city: u32, b: &Building) -> usize {
        let here = |u: &&Unit| {
            u.owner == PLAYER
                && (u.based == Some(Host::Site(b.id))
                    || u.based == Some(Host::City(city)) && self.game.kind_of(u).from == b.kind)
        };
        self.game.units.iter().filter(here).count()
    }

    fn draw_payments(&mut self, painter: &Painter) {
        let now = painter.ctx().input(|i| i.time);
        self.floats.retain(|f| now - f.2 < 1.8);
        let mut used: Vec<Pos2> = Vec::new();
        for (cell, amount, since) in &self.floats {
            let Some(p) = self.on_screen(*cell) else {
                continue;
            };
            let t = ((now - since) / 1.8) as f32;
            let mut at = p - vec2(0.0, 16.0 + 26.0 * t);
            while used.iter().any(|u| u.distance(at) < 13.0) {
                at.y -= 14.0;
            }
            used.push(at);
            let color = if *amount >= 0.0 { GOOD } else { BAD };
            let fade = (1.0 - t).sqrt();
            let text = if *amount >= 0.0 {
                format!("+{}", money(*amount))
            } else {
                money(*amount)
            };
            let font = FontId::new(13.0, bold());
            for (offset, color) in [(1.0, BACK), (0.0, color)] {
                painter.text(
                    at + Vec2::splat(offset),
                    Align2::CENTER_CENTER,
                    &text,
                    font.clone(),
                    color.gamma_multiply(fade),
                );
            }
        }
    }

    /// The scale bar's length in points and its distance in kilometres.
    pub fn scale_bar(&self) -> (f32, f32) {
        let per_point = self.game.world.cell_km / self.camera.cell_size();
        let km = 120.0 * per_point;
        let unit = 10f32.powf(km.log10().floor());
        let nice = [5.0, 2.0, 1.0]
            .into_iter()
            .map(|n| n * unit)
            .find(|n| *n <= km)
            .unwrap_or(unit);
        (nice / per_point, nice)
    }

    /// Latitude and longitude, or the position on a flat map.
    pub fn place_name(&self, cell: u32) -> String {
        let p = self.game.world.grid.pos[cell as usize];
        if self.camera.projection == Projection::Plane {
            let km = self.game.world.cell_km;
            return format!("{:.0} km E, {:.0} km N", p.x * km, p.y * km);
        }
        let (lon, lat) = dl_sim::grid::lon_lat(p);
        let (lon, lat) = (lon.to_degrees(), lat.to_degrees());
        format!(
            "{:.1}°{} {:.1}°{}",
            lat.abs(),
            if lat >= 0.0 { "N" } else { "S" },
            lon.abs(),
            if lon >= 0.0 { "E" } else { "W" }
        )
    }

    pub fn owner_of_province(&self, cell: u32) -> Option<&str> {
        let p = self.game.province[cell as usize];
        (p != NONE).then(|| self.game.cities[p as usize].name.as_str())
    }
}

fn ship(painter: &Painter, p: Pos2, dir: Vec2, r: f32, color: Color32, settlers: bool) {
    let side = dir.rot90();
    let hull = vec![
        p + dir * r,
        p + dir * r * 0.25 + side * r * 0.42,
        p - dir * r * 0.9 + side * r * 0.36,
        p - dir * r * 0.9 - side * r * 0.36,
        p + dir * r * 0.25 - side * r * 0.42,
    ];
    painter.add(Shape::convex_polygon(hull, color, Stroke::new(1.0, BACK)));
    if settlers {
        painter.circle_stroke(p, r + 3.0, Stroke::new(1.0, color));
    }
}

fn airliner(painter: &Painter, p: Pos2, dir: Vec2, r: f32, color: Color32) {
    let side = dir.rot90();
    let edge = Stroke::new(1.0, BACK);
    for s in [-1.0, 1.0] {
        let wing = vec![
            p + dir * r * 0.25,
            p - dir * r * 0.35 + side * s * r * 0.9,
            p - dir * r * 0.2,
        ];
        painter.add(Shape::convex_polygon(wing, color, edge));
        let tail = [p - dir * r * 0.7, p - dir * r * 0.95 + side * s * r * 0.35];
        painter.line_segment(tail, Stroke::new(1.5, color));
    }
    painter.line_segment([p + dir * r, p - dir * r * 0.9], Stroke::new(2.0, color));
}

const ROAD: Color32 = Color32::from_rgb(214, 202, 166);

/// A road is a line, a highway a wide one, and a railway has sleepers.
pub fn road_line(
    p: &Painter,
    points: Vec<Pos2>,
    level: u8,
    color: Color32,
    strong: bool,
    size: f32,
) {
    let wide = if strong { 0.8 } else { 0.0 };
    if size < 6.0 || level == 0 {
        p.line(points, Stroke::new(1.2 + wide + level as f32 * 0.3, color));
        return;
    }
    if level == 1 {
        p.line(points.clone(), Stroke::new(3.6 + wide, color));
        p.line(points, Stroke::new(1.4, BACK));
        return;
    }
    // Every few points along the line, whatever its corners.
    let mut left = 4.0;
    for w in points.windows(2) {
        let (gap, d) = (w[0].distance(w[1]), (w[1] - w[0]).normalized());
        while left < gap {
            let c = w[0] + d * left;
            let side = d.rot90() * 3.2;
            p.line_segment([c - side, c + side], Stroke::new(1.1, color));
            left += 7.0;
        }
        left -= gap;
    }
    p.line(points, Stroke::new(1.6 + wide, color));
}

/// A village is a dot, a town a square, and larger places get walls and suburbs.
fn settlement(p: &Painter, body: Rect, rank: usize, color: Color32, light: Color32) {
    let (c, r) = (body.center(), body.width() / 2.0);
    let dark = color.gamma_multiply(0.55);
    if rank == 0 {
        p.circle(c, r, light, Stroke::new(1.6, BACK));
        p.circle_filled(c, r * 0.4, dark);
        return;
    }
    if rank >= 3 {
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let b = Rect::from_center_size(c + vec2(x, y) * r * 1.15, Vec2::splat(r * 0.8));
            p.rect(b, 0.0, light, Stroke::new(1.2, BACK), StrokeKind::Outside);
        }
    }
    p.rect_filled(body.expand(1.6), 0.0, BACK);
    p.rect_filled(body, 0.0, light);
    if rank == 1 {
        p.rect_filled(body.shrink(r * 0.55), 0.0, dark);
    } else {
        p.rect_filled(body.shrink(r * 0.25), 0.0, dark);
        p.rect_filled(body.shrink(r * 0.55), 0.0, light);
    }
}

fn city_radius(level: f32, size: f32) -> f32 {
    ((2.8 + level) * (size / 14.0).clamp(0.6, 1.35)).clamp(2.6, 13.0)
}
