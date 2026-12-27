//! Everything drawn on top of the ground: routes, vehicles, cities and signs.

use crate::map_gl::MapGl;
use crate::play::{Play, Select, Tool};
use crate::style::*;
use crate::symbols::{Marker, structure};
use crate::view::{Camera, Projection};
use dl_sim::content::{Domain, Mode};
use dl_sim::game::{Lane, PLAYER, Place, Vehicle};
use dl_sim::units::{Host, Unit};
use dl_sim::{Grid, NONE};
use eframe::egui_glow::CallbackFn;
use egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, Vec2, vec2,
};
use glam::Vec3;
use std::sync::Arc;

/// Draws the world itself.
pub fn ground(ui: &Ui, map: &Arc<MapGl>, cam: &Camera, tint: f32, nations: Vec<f32>) {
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
        map.paint(painter.gl(), &view, cell, pixels, tint, &nations);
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

/// A point on a path with the corners of the cell grid smoothed away.
fn smooth(grid: &Grid, path: &[u32], i: usize) -> Vec3 {
    let r = 3.min(i).min(path.len() - 1 - i);
    let sum: Vec3 = path[i - r..=i + r]
        .iter()
        .map(|&c| grid.pos[c as usize])
        .sum();
    let p = sum / (2 * r + 1) as f32;
    if grid.is_globe() { p.normalize() } else { p }
}

fn along(grid: &Grid, path: &[u32], at: f64) -> Vec3 {
    let last = path.len() - 1;
    let i = (at as usize).min(last);
    let t = (at - i as f64).clamp(0.0, 1.0) as f32;
    smooth(grid, path, i).lerp(smooth(grid, path, (i + 1).min(last)), t)
}

/// A route on screen, in the pieces that are in view.
pub fn route_lines(cam: &Camera, grid: &Grid, path: &[u32]) -> Vec<Vec<(Pos2, usize)>> {
    let mut lines = vec![Vec::new()];
    for i in 0..path.len() {
        let p = cam.project(smooth(grid, path, i));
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

impl Play {
    /// Draws the overlay and notes where everything clickable is.
    pub fn draw_overlay(&mut self, painter: &Painter) {
        self.targets.clear();
        self.lane_lines.clear();
        let size = self.camera.cell_size();
        self.draw_deposits(painter, size);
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
        self.draw_payments(painter);
    }

    fn draw_deposits(&self, painter: &Painter, size: f32) {
        let show = matches!(self.tool, Tool::City | Tool::Expand | Tool::Land);
        if size < if show { 6.0 } else { 13.0 } {
            return;
        }
        let r = (size * 0.17).clamp(2.2, 5.0);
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
            if !(own || strong || (road && size > 9.0)) {
                continue;
            }
            let color = match (road, strong) {
                (_, true) => WARN,
                (true, _) => Color32::from_rgb(196, 184, 150).gamma_multiply(0.75),
                (false, _) => ACCENT.gamma_multiply(0.24),
            };
            let color = if l.open {
                color
            } else {
                BAD.gamma_multiply(0.5)
            };
            let width = if strong { 1.8 } else { 1.2 };
            for line in route_lines(&self.camera, grid, &l.path) {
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
                } else if road {
                    painter.line(points, stroke);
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
        let kind = &self.game.content.vehicles[v.kind];
        let step = kind.speed_kmh / self.game.world.cell_km as f64;
        let at = at + step * self.partial_tick.min(1.0);
        Some((along(grid, path, at), along(grid, path, at + 0.7)))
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
            if road {
                let r = 2.4 * scale;
                painter.circle(p, r, light, Stroke::new(1.0, BACK));
            } else {
                ship(painter, p, dir, 7.5 * scale, light, v.settlers.is_some());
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
        for i in order {
            let stacked = self.draw_structures(painter, i, size);
            let c = &self.game.cities[i];
            let color = rgb(self.game.nations[c.owner as usize].color);
            let light = color.lerp_to_gamma(Color32::WHITE, 0.35);
            let picked = self.selected == Some(Select::City(i as u32));
            let Some(p) = self.on_screen(c.cell) else {
                continue;
            };
            let level = c.buildings[0].size as f32;
            let r = city_radius(level, size);
            let body = Rect::from_center_size(p, Vec2::splat(r * 2.0));
            painter.rect_filled(body.expand(1.6), 0.0, BACK);
            painter.rect_filled(body, 0.0, light);
            if r > 4.5 {
                painter.rect_filled(body.shrink(r * 0.55), 0.0, color.gamma_multiply(0.55));
            }
            if c.buildings.iter().any(|b| b.work.is_some()) && size > 9.0 {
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
            let text = painter.layout_no_wrap(c.name.clone(), font, TEXT);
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

    /// A chip for every structure, side by side where they share a place. Returns
    /// the height of the row under the city.
    fn draw_structures(&mut self, painter: &Painter, i: usize, size: f32) -> f32 {
        if size < 8.5 {
            return 0.0;
        }
        let c = &self.game.cities[i];
        let own = c.owner == PLAYER;
        let color = rgb(self.game.nations[c.owner as usize].color);
        let light = color.lerp_to_gamma(Color32::WHITE, 0.45);
        let r = (size * 0.3).clamp(6.0, 9.5);
        let wide = r * 2.0 + 2.0;
        let mut under = 0.0;
        let mut cells: Vec<u32> = c.buildings.iter().skip(1).map(|b| b.cell).collect();
        cells.sort_unstable();
        cells.dedup();
        for cell in cells {
            let Some(mut at) = self.on_screen(cell) else {
                continue;
            };
            let here: Vec<_> = (c.buildings.iter().skip(1))
                .filter(|b| b.cell == cell)
                .collect();
            if cell == c.cell {
                let level = c.buildings[0].size as f32;
                at.y += city_radius(level, size) + r + 5.0;
                under = r * 2.0 + 4.0;
            }
            at.x -= wide * (here.len() as f32 - 1.0) / 2.0;
            for b in here {
                let k = &self.game.content.buildings[b.kind];
                let body = Rect::from_center_size(at, Vec2::splat(r * 2.0));
                let open = b.size > 0;
                let edge = match (&b.work, open) {
                    (Some(_), _) => WARN,
                    (None, _) => light.gamma_multiply(0.7),
                };
                let s = Stroke::new(1.0, edge);
                painter.rect(body, 2.0, BACK.gamma_multiply(0.88), s, StrokeKind::Inside);
                let color = if open { light } else { DIM };
                structure(painter, at, r * 0.62, &k.icon, color);
                if own {
                    // How many units wait inside.
                    let n = self.waiting(i as u32, b.kind);
                    if n > 0 {
                        let q = body.right_top() + vec2(-1.0, 1.0);
                        painter.circle_filled(q, 5.5, ACCENT);
                        let font = FontId::new(9.0, bold());
                        painter.text(q, Align2::CENTER_CENTER, n, font, BACK);
                    }
                    self.chips.push((at, r, i as u32, b.kind));
                }
                at.x += wide;
            }
        }
        under
    }

    /// Aircraft on the ground at one of the player's bases. Everything else is
    /// on the map itself.
    fn waiting(&self, city: u32, building: usize) -> usize {
        let here = |u: &&Unit| {
            u.owner == PLAYER
                && u.based == Some(Host::City(city))
                && self.game.kind_of(u).from == building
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

fn city_radius(level: f32, size: f32) -> f32 {
    ((3.0 + level * 0.8) * (size / 14.0).clamp(0.6, 1.25)).clamp(2.6, 11.0)
}
