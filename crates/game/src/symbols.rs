//! Drawing units, contacts, missiles and shots on the map.

use crate::play::{Play, Select, Tool};
use crate::style::*;
use dl_sim::combat::ShotKind;
use dl_sim::content::{Class, Domain, Icon};
use dl_sim::game::PLAYER;
use dl_sim::sense::Contact;
use dl_sim::units::{Order, Unit};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, vec2};
use glam::Vec3;

pub const JAM: Color32 = Color32::from_rgb(188, 128, 232);

/// How a unit stands towards the player, which decides its frame.
#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Own,
    Enemy,
    Neutral,
}

/// Something on screen that a click can pick.
pub struct Marker {
    pub at: Pos2,
    pub own: bool,
    pub ids: Vec<u32>,
}

/// A shot or explosion being shown.
pub struct Effect {
    pub from: Vec3,
    pub to: Vec3,
    pub kind: ShotKind,
    pub own: bool,
    pub since: f64,
}

/// The frame says whose it is, the picture inside says what it is.
pub fn symbol(p: &Painter, at: Pos2, r: f32, class: Option<Class>, side: Side, color: Color32) {
    let fill = color.lerp_to_gamma(BACK, 0.62);
    let edge = match side {
        Side::Enemy => BAD.lerp_to_gamma(color, 0.2),
        _ => color.lerp_to_gamma(Color32::WHITE, 0.3),
    };
    let line = Stroke::new((r * 0.13).clamp(1.0, 1.8), edge);
    match side {
        Side::Own => {
            let body = Rect::from_center_size(at, vec2(r * 2.5, r * 1.75));
            p.rect_filled(body.expand(1.5), 2.0, BACK);
            p.rect(body, 2.0, fill, line, StrokeKind::Middle);
        }
        Side::Enemy => {
            let d = r * 1.42;
            let points = vec![
                at - vec2(0.0, d),
                at + vec2(d, 0.0),
                at + vec2(0.0, d),
                at - vec2(d, 0.0),
            ];
            p.add(Shape::convex_polygon(points, fill, line));
        }
        Side::Neutral => {
            p.circle(at, r * 1.15, fill, line);
        }
    }
    icon(
        p,
        at,
        r * if side == Side::Own { 0.82 } else { 0.62 },
        class,
        TEXT,
    );
}

pub fn icon(p: &Painter, c: Pos2, r: f32, class: Option<Class>, color: Color32) {
    let s = Stroke::new((r * 0.2).clamp(1.0, 2.0), color);
    let at = |x: f32, y: f32| c + vec2(x, y) * r;
    let line = |points: &[(f32, f32)]| {
        p.line(points.iter().map(|&(x, y)| at(x, y)).collect(), s);
    };
    let solid = |points: &[(f32, f32)]| {
        let points = points.iter().map(|&(x, y)| at(x, y)).collect();
        p.add(Shape::convex_polygon(points, color, Stroke::NONE));
    };
    let hull = || solid(&[(-1.1, 0.0), (1.2, 0.0), (0.75, 0.55), (-0.85, 0.55)]);
    let plane = |span: f32| {
        solid(&[
            (1.05, 0.0),
            (0.7, -0.17),
            (-0.95, -0.12),
            (-0.95, 0.12),
            (0.7, 0.17),
        ]);
        solid(&[(0.3, 0.0), (-0.25, -span), (-0.5, -span), (-0.15, 0.0)]);
        solid(&[(0.3, 0.0), (-0.15, 0.0), (-0.5, span), (-0.25, span)]);
        solid(&[(-0.65, 0.0), (-0.95, -0.42), (-1.08, -0.42), (-0.95, 0.42)]);
    };
    match class {
        None => {
            let font = FontId::new(r * 1.7, bold());
            p.text(c, Align2::CENTER_CENTER, "?", font, WARN);
        }
        Some(Class::Infantry) => {
            line(&[(-1.0, -0.65), (1.0, 0.65)]);
            line(&[(-1.0, 0.65), (1.0, -0.65)]);
        }
        Some(Class::Armour) => {
            let ring: Vec<Pos2> = (0..=20)
                .map(|i| i as f32 / 20.0 * std::f32::consts::TAU)
                .map(|a| at(a.cos(), a.sin() * 0.55))
                .collect();
            p.line(ring, s);
        }
        Some(Class::Artillery) => {
            p.circle_filled(c, r * 0.4, color);
        }
        Some(Class::AirDefence) => {
            let dome: Vec<Pos2> = (0..=12)
                .map(|i| std::f32::consts::PI * (1.0 + i as f32 / 12.0))
                .map(|a| at(a.cos() * 0.95, a.sin() * 1.0 + 0.6))
                .collect();
            p.line(dome, s);
            line(&[(-0.95, 0.6), (0.95, 0.6)]);
        }
        Some(Class::Electronic) => {
            line(&[(0.35, -0.8), (-0.4, 0.1), (0.4, -0.05), (-0.35, 0.8)]);
        }
        Some(Class::Radar) => {
            // A dish on a mast, looking up.
            let dish: Vec<Pos2> = (0..=10)
                .map(|i| 0.35 + i as f32 / 10.0 * std::f32::consts::PI)
                .map(|a| at(a.cos() * 0.85 + 0.1, a.sin() * 0.85 - 0.45))
                .collect();
            p.line(dish, s);
            line(&[(-0.1, 0.35), (-0.1, 0.9)]);
            line(&[(0.0, -0.35), (0.6, -0.85)]);
        }
        Some(Class::MissileSite) => {
            line(&[(0.0, 0.8), (0.0, -0.75)]);
            line(&[(-0.38, -0.25), (0.0, -0.8), (0.38, -0.25)]);
            line(&[(-0.6, 0.8), (0.6, 0.8)]);
        }
        Some(Class::Warship) => {
            hull();
            solid(&[(-0.45, 0.0), (-0.3, -0.45), (0.25, -0.45), (0.35, 0.0)]);
            line(&[(-0.02, -0.45), (-0.02, -0.85)]);
        }
        Some(Class::Carrier) => {
            solid(&[(-1.2, -0.1), (1.3, -0.1), (0.8, 0.5), (-0.95, 0.5)]);
            solid(&[(0.15, -0.1), (0.15, -0.6), (0.5, -0.6), (0.5, -0.1)]);
        }
        Some(Class::Transport) => {
            hull();
            solid(&[(-0.8, 0.0), (-0.8, -0.5), (0.3, -0.5), (0.3, 0.0)]);
        }
        Some(Class::Submarine) => {
            solid(&[
                (-1.15, 0.2),
                (-0.85, -0.05),
                (0.85, -0.05),
                (1.15, 0.2),
                (0.85, 0.45),
                (-0.85, 0.45),
            ]);
            solid(&[(-0.15, -0.05), (-0.1, -0.5), (0.25, -0.5), (0.3, -0.05)]);
        }
        Some(Class::Fighter) => plane(0.72),
        Some(Class::Bomber) => plane(1.0),
        Some(Class::Helicopter) => {
            solid(&[
                (0.75, 0.1),
                (0.4, -0.25),
                (-0.3, -0.2),
                (-0.3, 0.45),
                (0.45, 0.45),
            ]);
            line(&[(-0.3, 0.05), (-1.1, -0.05)]);
            line(&[(-1.1, -0.35), (-1.1, 0.25)]);
            line(&[(-0.8, -0.62), (1.0, -0.62)]);
            line(&[(0.1, -0.62), (0.1, -0.2)]);
        }
        Some(Class::Support) => {
            plane(0.9);
            p.circle(c, r * 0.36, color, Stroke::new(1.0, BACK));
        }
        Some(Class::Tanker) => {
            // Hoses trail behind its wings.
            plane(0.9);
            line(&[(-1.15, -0.75), (0.0, -0.75)]);
            line(&[(-1.15, 0.75), (0.0, 0.75)]);
        }
        Some(Class::Satellite) => {
            solid(&[(-0.28, -0.34), (0.28, -0.34), (0.28, 0.34), (-0.28, 0.34)]);
            for x in [-0.8, 0.8] {
                let panel = Rect::from_center_size(at(x, 0.0), vec2(r * 0.62, r * 0.44));
                p.rect_stroke(panel, 0.0, s, StrokeKind::Middle);
            }
        }
    }
}

impl Play {
    pub fn side_of(&self, owner: u8) -> Side {
        if owner == PLAYER {
            Side::Own
        } else if self.game.at_war(PLAYER, owner) {
            Side::Enemy
        } else {
            Side::Neutral
        }
    }

    fn blend(&self, a: Vec3, b: Vec3) -> Vec3 {
        let p = a.lerp(b, self.partial_step.clamp(0.0, 1.0) as f32);
        if self.game.world.grid.is_globe() {
            p.normalize_or(b)
        } else if a.distance(b) > 30.0 {
            b // A satellite jumping back to the other edge.
        } else {
            p
        }
    }

    pub fn unit_pos(&self, u: &Unit) -> Vec3 {
        self.blend(u.was, u.pos)
    }

    pub fn in_view(&self, p: Vec3) -> Option<Pos2> {
        let p = self.camera.project(p)?;
        self.camera.rect.expand(30.0).contains(p).then_some(p)
    }

    /// A circle on the ground, `km` around a place.
    pub fn ring(&self, p: &Painter, at: Vec3, km: f32, stroke: Stroke, dashed: bool) {
        let grid = &self.game.world.grid;
        let r = km / self.game.world.cell_km * grid.spacing;
        let (x, y) = if grid.is_globe() {
            let x = at.any_orthonormal_vector();
            (x, at.cross(x))
        } else {
            (Vec3::X, Vec3::Y)
        };
        let mut part: Vec<Pos2> = Vec::new();
        let flush = |part: &mut Vec<Pos2>| {
            if part.len() > 1 {
                if dashed {
                    p.extend(Shape::dashed_line(part, stroke, 5.0, 4.0));
                } else {
                    p.line(std::mem::take(part), stroke);
                }
            }
            part.clear();
        };
        for i in 0..=72 {
            let a = i as f32 / 72.0 * std::f32::consts::TAU;
            let out = x * a.cos() + y * a.sin();
            let q = if grid.is_globe() {
                (at * r.min(3.1).cos() + out * r.min(3.1).sin()).normalize()
            } else {
                at + out * r
            };
            let q = self.camera.project(q);
            let jump = |q: Pos2| {
                part.last()
                    .is_some_and(|l| l.distance(q) > self.camera.rect.width() / 3.0)
            };
            match q {
                Some(q) if !jump(q) => part.push(q),
                Some(q) => {
                    flush(&mut part);
                    part.push(q);
                }
                None => flush(&mut part),
            }
        }
        flush(&mut part);
    }

    /// The straight way between two places, as aircraft and missiles go.
    pub fn trail(&self, p: &Painter, a: Vec3, b: Vec3, stroke: Stroke, dashed: bool) {
        let globe = self.game.world.grid.is_globe();
        let points: Vec<Pos2> = (0..=16)
            .filter_map(|i| {
                let q = a.lerp(b, i as f32 / 16.0);
                self.camera
                    .project(if globe { q.normalize_or(b) } else { q })
            })
            .collect();
        let wide = self.camera.rect.width() / 2.0;
        if points.len() < 2 || points.windows(2).any(|w| w[0].distance(w[1]) > wide) {
            return;
        }
        if dashed {
            p.extend(Shape::dashed_line(&points, stroke, 5.0, 4.0));
        } else {
            p.line(points, stroke);
        }
    }

    pub fn draw_forces(&mut self, p: &Painter) {
        self.markers.clear();
        self.draw_coverage(p);
        self.draw_orders(p);
        self.draw_points(p);
        let size = self.camera.cell_size();
        let r = (size * 0.42).clamp(5.5, 10.0);

        // Units of a kind that would overlap share one symbol with a number.
        struct Pile {
            at: Pos2,
            owner: u8,
            class: Option<Class>,
            domain: Domain,
            ids: Vec<u32>,
            hp: f64,
            tier: u8,
            old: bool,
            loud: bool,
            moving: Option<Vec2>,
            division: Option<u32>,
        }
        let middle = self.division_marks();
        let mut piles: Vec<Pile> = Vec::new();
        let mut put = |new: Pile| {
            let near = |q: &&mut Pile| {
                if q.division.is_some() || new.division.is_some() {
                    return q.division == new.division;
                }
                q.owner == new.owner
                    && q.domain == new.domain
                    && q.old == new.old
                    && (q.class == new.class || r < 7.0)
                    && q.at.distance(new.at) < r * 1.7
            };
            match piles.iter_mut().find(near) {
                Some(q) => {
                    q.hp = q.hp.min(new.hp);
                    q.tier = q.tier.max(new.tier);
                    q.loud |= new.loud;
                    q.ids.extend(new.ids);
                }
                None => piles.push(new),
            }
        };
        for u in self.game.units.iter().filter(|u| u.owner == PLAYER) {
            if u.based.is_some() || u.aboard.is_some() {
                continue;
            }
            let here = self.unit_pos(u);
            let middle = self.within(&middle, u);
            let Some(at) = self.in_view(middle.map_or(here, |m| m.1)) else {
                continue;
            };
            let k = self.game.kind_of(u);
            let moving = (u.was != u.pos)
                .then(|| self.camera.project(here + (u.pos - u.was)))
                .flatten()
                .map(|q| (q - at).normalized());
            put(Pile {
                at,
                owner: PLAYER,
                class: Some(k.class),
                domain: k.domain,
                ids: vec![u.id],
                hp: u.hp / k.hp,
                tier: u.tier,
                old: false,
                loud: self.game.emits(u),
                moving,
                division: middle.map(|m| m.0),
            });
        }
        for c in &self.game.contacts[PLAYER as usize] {
            let live = self.game.step - c.seen < 7;
            let pos = match self.game.unit(c.unit) {
                Some(u) if live && c.error == 0.0 && c.seen == self.game.step => self.unit_pos(u),
                _ => c.pos,
            };
            let Some(at) = self.in_view(pos) else {
                continue;
            };
            if c.error > 0.0 {
                let ring = Stroke::new(1.0, WARN.gamma_multiply(0.6));
                self.ring(p, pos, c.error, ring, true);
            }
            put(Pile {
                at,
                owner: c.owner,
                class: c.kind.map(|k| self.game.content.units[k].class),
                domain: c.domain,
                ids: vec![c.unit],
                hp: 1.0,
                tier: 0,
                old: !live,
                loud: false,
                moving: None,
                division: None,
            });
        }
        // Resting units step aside for the structures next to them.
        for q in piles.iter_mut().filter(|q| q.moving.is_none()) {
            let hides = |c: &&(Pos2, f32, u32, usize)| {
                let d = q.at - c.0;
                q.domain != Domain::Air && d.x.abs() < r * 1.4 + c.1 && d.y.abs() < r + c.1
            };
            if let Some(c) = self.chips.iter().find(hides) {
                let side = if q.at.y < c.0.y { -1.0 } else { 1.0 };
                q.at.y = c.0.y + side * (r + c.1 + 2.0);
            }
        }
        // Different units on one cell stand side by side.
        for i in 1..piles.len() {
            for _ in 0..6 {
                let at = piles[i].at;
                let hit = piles[..i].iter().any(|q| {
                    let d = q.at - at;
                    d.x.abs() < r * 2.6 && d.y.abs() < r * 1.7
                });
                if !hit {
                    break;
                }
                piles[i].at.y -= r * 2.05;
            }
        }
        let picked_all = self.selected == Some(Select::Units);
        for q in &piles {
            let own = q.owner == PLAYER;
            let picked = if own {
                picked_all && q.ids.iter().any(|id| self.picked.contains(id))
            } else {
                matches!(self.selected, Some(Select::Contact(c)) if q.ids.contains(&c))
            };
            let mut color = rgb(self.game.nations[q.owner as usize].color);
            if q.old {
                color = color.gamma_multiply(0.45);
            }
            if let Some(d) = q.moving {
                let from = q.at + d * r * 1.5;
                let s = Stroke::new(1.4, color.lerp_to_gamma(Color32::WHITE, 0.4));
                p.line_segment([from, q.at + d * r * 2.4], s);
            }
            if picked {
                let ring = Rect::from_center_size(q.at, vec2(r * 3.4, r * 2.8));
                corners(p, ring, Stroke::new(1.6, Color32::WHITE));
            }
            if q.division.is_some() {
                // A second frame behind it, and the two crosses of a division.
                let back = Rect::from_center_size(q.at + vec2(3.0, -3.0), vec2(r * 2.5, r * 1.9));
                let s = Stroke::new(1.2, color);
                p.rect(back, 1.5, BACK, s, StrokeKind::Middle);
                for x in [-3.5f32, 3.5] {
                    let c = q.at + vec2(x + 3.0, -r * 0.95 - 8.0);
                    let s = Stroke::new(1.3, TEXT);
                    p.line_segment([c - vec2(2.4, 2.4), c + vec2(2.4, 2.4)], s);
                    p.line_segment([c + vec2(-2.4, 2.4), c + vec2(2.4, -2.4)], s);
                }
            }
            let class = match q.division {
                Some(_) => self.main_class(&q.ids),
                None => q.class,
            };
            symbol(p, q.at, r, class, self.side_of(q.owner), color);
            if q.loud && r > 6.5 {
                for k in [0.55f32, 0.9] {
                    let c = q.at + vec2(r * 1.3, -r * 0.95);
                    let arc = (0..=6).map(|i| -1.5 + i as f32 * 0.25);
                    let arc = arc.map(|a| c + vec2(a.cos(), a.sin()) * r * k).collect();
                    p.line(arc, Stroke::new(1.0, ACCENT.gamma_multiply(0.8)));
                }
            }
            if own && q.hp < 0.995 {
                let bar = Rect::from_min_size(q.at + vec2(-r * 1.25, r * 1.1), vec2(r * 2.5, 2.5));
                p.rect_filled(bar.expand(1.0), 0.0, BACK);
                let mut full = bar;
                full.set_width(bar.width() * q.hp as f32);
                let color = if q.hp < 0.35 {
                    BAD
                } else if q.hp < 0.7 {
                    WARN
                } else {
                    GOOD
                };
                p.rect_filled(full, 0.0, color);
            }
            if own && r > 7.5 && q.division.is_none() {
                for t in 0..q.tier {
                    let c = q.at + vec2(-r * 1.05 + t as f32 * 4.5, -r * 1.2);
                    let v = vec![c + vec2(-2.0, 1.5), c + vec2(0.0, -1.5), c + vec2(2.0, 1.5)];
                    p.line(v, Stroke::new(1.3, WARN));
                }
            }
            if q.ids.len() > 1 {
                let at = q.at + vec2(r * 1.35, r * 0.85);
                p.circle_filled(at, 6.0, BACK);
                let font = FontId::new(10.0, bold());
                p.text(at, Align2::CENTER_CENTER, q.ids.len(), font, TEXT);
            }
        }
        self.markers = piles
            .into_iter()
            .map(|q| Marker {
                at: q.at,
                own: q.owner == PLAYER,
                ids: q.ids,
            })
            .collect();
        self.draw_missiles(p);
        self.draw_effects(p);
        if let Some((a, b)) = self.lasso {
            let r = Rect::from_two_pos(a, b);
            p.rect(
                r,
                0.0,
                ACCENT.gamma_multiply(0.12),
                Stroke::new(1.0, ACCENT),
                StrokeKind::Middle,
            );
        }
    }

    /// Radar and jamming circles: for the selection, or for everything.
    fn draw_coverage(&self, p: &Painter) {
        let shown = self.selected == Some(Select::Units);
        for u in self.game.units.iter().filter(|u| u.owner == PLAYER) {
            let picked = shown && self.picked.contains(&u.id);
            if u.based.is_some() || u.aboard.is_some() || !(picked || self.coverage) {
                continue;
            }
            let k = self.game.kind_of(u);
            let at = self.unit_pos(u);
            let faint = if picked { 0.8 } else { 0.35 };
            if self.game.emits(u) {
                let radar = k.radar_air_km.max(k.radar_sea_km).max(k.radar_land_km);
                if radar > 0.0 {
                    let clear = self.game.clear_air(PLAYER, at);
                    let color = if clear < 1.0 { JAM } else { ACCENT };
                    let s = Stroke::new(1.0, color.gamma_multiply(faint));
                    self.ring(p, at, radar * clear, s, true);
                }
                if k.jam_km > 0.0 {
                    let s = Stroke::new(1.4, JAM.gamma_multiply(faint));
                    self.ring(p, at, k.jam_km, s, false);
                }
            }
            if k.domain == Domain::Orbit && picked {
                let km = k.sight_km.max(k.esm_km);
                self.ring(
                    p,
                    at,
                    km,
                    Stroke::new(1.0, ACCENT.gamma_multiply(faint)),
                    true,
                );
            }
            // One unit's weapons; more would be a tangle.
            if picked && self.picked.len() == 1 {
                let mut seen: Vec<f32> = Vec::new();
                for &w in &k.weapons {
                    let w = &self.game.arms[w];
                    if w.range_km >= self.game.world.cell_km && !seen.contains(&w.range_km) {
                        seen.push(w.range_km);
                        let s = Stroke::new(1.0, BAD.gamma_multiply(0.55));
                        self.ring(p, at, w.range_km, s, false);
                    }
                }
            }
        }
        // Enemy jammers that were heard and identified.
        for c in &self.game.contacts[PLAYER as usize] {
            let km = c.kind.map_or(0.0, |k| self.game.content.units[k].jam_km);
            if km > 0.0 && self.side_of(c.owner) == Side::Enemy {
                self.ring(
                    p,
                    c.pos,
                    km,
                    Stroke::new(1.2, JAM.gamma_multiply(0.5)),
                    false,
                );
            }
        }
    }

    /// Places where tankers wait: a drop in a ring.
    fn draw_points(&mut self, p: &Painter) {
        for i in 0..self.game.points.len() {
            let r = self.game.points[i].clone();
            if r.owner != PLAYER {
                continue;
            }
            let Some(at) = self.in_view(r.pos) else {
                continue;
            };
            let picked = self.selected == Some(Select::Point(r.id));
            let color = if r.short { WARN } else { ACCENT };
            if picked {
                let km = self.game.content.rules.war.tanker_km;
                let s = Stroke::new(1.0, color.gamma_multiply(0.6));
                self.ring(p, r.pos, km, s, true);
                p.circle_stroke(at, 13.5, Stroke::new(1.5, Color32::WHITE));
            }
            let edge = if r.guest.is_some() { 1.0 } else { 1.6 };
            p.circle(
                at,
                10.0,
                BACK.gamma_multiply(0.85),
                Stroke::new(edge, color),
            );
            let drop = |x: f32, y: f32| at + vec2(x, y);
            let tip = vec![drop(0.0, -6.0), drop(3.4, 0.6), drop(-3.4, 0.6)];
            p.add(Shape::convex_polygon(tip, color, Stroke::NONE));
            p.circle_filled(drop(0.0, 1.6), 3.6, color);
            self.targets.push((at, 12.0, Select::Point(r.id)));
        }
    }

    /// What most of these units are, and infantry or armour before others.
    fn main_class(&self, ids: &[u32]) -> Option<Class> {
        let all: Vec<Class> = ids
            .iter()
            .filter_map(|&id| self.game.unit(id))
            .map(|u| self.game.kind_of(u).class)
            .collect();
        let weight = |c: &Class| {
            let line = matches!(c, Class::Infantry | Class::Armour) as usize;
            all.iter().filter(|x| *x == c).count() * 2 + line
        };
        all.iter().copied().max_by_key(weight)
    }

    /// Where each division is as a whole. Units of it that keep together are
    /// one marker there.
    fn division_marks(&self) -> Vec<(u32, Vec3, f32)> {
        let mut middle: Vec<(u32, Vec3, f32)> = Vec::new();
        for u in self.game.units.iter().filter(|u| u.owner == PLAYER) {
            let inside = u.based.is_some() || u.aboard.is_some();
            let Some(id) = u.group.filter(|_| !inside) else {
                continue;
            };
            if self.game.division(id).is_none() {
                continue;
            }
            let at = self.unit_pos(u);
            match middle.iter_mut().find(|m| m.0 == id) {
                Some(m) => (m.1, m.2) = (m.1 + at, m.2 + 1.0),
                None => middle.push((id, at, 1.0)),
            }
        }
        for m in &mut middle {
            m.1 /= m.2;
        }
        middle
    }

    /// The marker this unit is part of, if its division is around it.
    fn within<'a>(&self, all: &'a [(u32, Vec3, f32)], u: &Unit) -> Option<&'a (u32, Vec3, f32)> {
        let near = self.game.world.grid.spacing * 2.5;
        let m = all.iter().find(|m| Some(m.0) == u.group)?;
        (m.1.distance(self.unit_pos(u)) < near).then_some(m)
    }

    fn draw_orders(&self, p: &Painter) {
        if self.selected != Some(Select::Units) {
            return;
        }
        let per_km = self.game.world.grid.spacing / self.game.world.cell_km;
        let mut zones: Vec<(Vec3, f32)> = Vec::new();
        let divisions = self.division_marks();
        let mut drawn: Vec<u32> = Vec::new();
        for u in self.picked.iter().filter_map(|&id| self.game.unit(id)) {
            let mut here = self.unit_pos(u);
            // One way for the whole division.
            if u.order != Order::Hold
                && let Some(d) = self.within(&divisions, u)
            {
                if drawn.contains(&d.0) {
                    continue;
                }
                drawn.push(d.0);
                here = d.1;
            }
            let (goal, color) = match u.order {
                Order::Move(_) | Order::Land(_) => (Some(u.spot), ACCENT),
                Order::Patrol(_) => (Some(u.spot), GOOD),
                Order::Escort(_) => (self.game.goal_of(u), GOOD),
                Order::Refuel(_) => (self.game.goal_of(u), ACCENT),
                Order::Strike(_) => (Some(u.spot), BAD),
                Order::Attack(id) => {
                    let find = |c: &&Contact| c.unit == id;
                    let c = self.game.contacts[PLAYER as usize].iter().find(find);
                    (c.map(|c| c.pos), BAD)
                }
                _ => (None, ACCENT),
            };
            let s = Stroke::new(1.4, color.gamma_multiply(0.8));
            // The zone it looks after, once for flights that share it.
            let flies = self.game.kind_of(u).domain == Domain::Air;
            if flies && matches!(u.order, Order::Patrol(_)) && self.game.kind_of(u).tanker <= 0.0 {
                let km = u.plan.zone_km;
                let near = |z: &(Vec3, f32)| {
                    z.1 == km && z.0.distance(u.spot) < km.max(60.0) * 0.6 * per_km
                };
                if !zones.iter().any(near) {
                    let zone = Stroke::new(1.0, GOOD.gamma_multiply(0.55));
                    self.ring(p, u.spot, km, zone, true);
                    zones.push((u.spot, km));
                }
            }
            let mut route = self.game.route_of(u);
            route[0] = here;
            if route.len() > 1 {
                for w in route.windows(2) {
                    self.trail(p, w[0], w[1], s, true);
                }
            } else if let Some(goal) = goal {
                self.trail(p, here, goal, s, true);
            }
            if let Some(q) = goal.and_then(|g| self.in_view(g)) {
                p.circle_stroke(q, 5.0, s);
                p.circle_filled(q, 1.8, color);
            }
        }
        let tool = match self.tool {
            Tool::Strike | Tool::Attack => Some(BAD),
            Tool::Patrol | Tool::Escort => Some(GOOD),
            Tool::Refuel => Some(ACCENT),
            _ => None,
        };
        if let Some(color) = tool
            && let Some(at) = self.hover_at
            && let Some(u) = self.picked.first().and_then(|&id| self.game.unit(id))
        {
            let s = Stroke::new(1.2, color);
            let flies = self.game.kind_of(u).domain == Domain::Air;
            if self.tool == Tool::Patrol && flies {
                self.ring(p, at, u.plan.zone_km, s, true);
            }
            if self.tool == Tool::Refuel {
                let km = self.game.content.rules.war.tanker_km;
                self.ring(p, at, km, s, true);
            }
            self.trail(p, self.unit_pos(u), at, s, true);
        }
    }

    fn draw_missiles(&self, p: &Painter) {
        for m in &self.game.missiles {
            let own = m.owner == PLAYER;
            if !own && !m.tracked.contains(&PLAYER) {
                continue;
            }
            let w = &self.game.arms[m.weapon];
            let here = self.blend(m.was, m.pos);
            let color = if own {
                Color32::from_rgb(240, 240, 220)
            } else {
                BAD
            };
            let s = Stroke::new(
                if w.ballistic { 1.8 } else { 1.2 },
                color.gamma_multiply(0.45),
            );
            self.trail(p, m.from, here, s, false);
            if !own || w.strategic {
                let s = Stroke::new(1.0, color.gamma_multiply(0.35));
                self.trail(p, here, m.goal, s, true);
            }
            let (Some(at), Some(to)) = (self.in_view(here), self.camera.project(m.goal)) else {
                continue;
            };
            let d = if (to - at).length() > 0.5 {
                (to - at).normalized()
            } else {
                Vec2::RIGHT
            };
            let r = if w.ballistic { 6.0 } else { 4.5 };
            let side = d.rot90() * r * 0.45;
            let body = vec![
                at + d * r,
                at - d * r + side,
                at - d * r * 0.6,
                at - d * r - side,
            ];
            p.add(Shape::convex_polygon(body, color, Stroke::new(1.0, BACK)));
        }
    }

    fn draw_effects(&mut self, p: &Painter) {
        let now = p.ctx().input(|i| i.time);
        let life = |k: ShotKind| match k {
            ShotKind::Blast(km) if km > 100.0 => 3.0,
            ShotKind::Blast(_) | ShotKind::Intercept => 0.9,
            _ => 0.35,
        };
        self.effects.retain(|e| now - e.since < life(e.kind));
        for e in &self.effects {
            let t = ((now - e.since) / life(e.kind)) as f32;
            let color = if e.own {
                Color32::from_rgb(255, 236, 170)
            } else {
                BAD
            };
            if !matches!(e.kind, ShotKind::Blast(_)) {
                let s = Stroke::new(1.4, color.gamma_multiply(1.0 - t));
                self.trail(p, e.from, e.to, s, e.kind == ShotKind::Miss);
            }
            let Some(at) = self.in_view(e.to) else {
                continue;
            };
            match e.kind {
                ShotKind::Hit => {
                    p.circle_filled(at, 3.5 * (1.0 - t), WARN);
                }
                ShotKind::Intercept => {
                    let s = Stroke::new(1.6, GOOD.gamma_multiply(1.0 - t));
                    p.circle_stroke(at, 3.0 + 9.0 * t, s);
                    for a in 0..6 {
                        let d = Vec2::angled(a as f32 * 1.047);
                        p.line_segment([at + d * (3.0 + 6.0 * t), at + d * (5.0 + 9.0 * t)], s);
                    }
                }
                ShotKind::Blast(km) => {
                    let size = self.camera.cell_size() / self.game.world.cell_km;
                    let r = (km * size).max(9.0) * (0.3 + 0.7 * t.sqrt());
                    p.circle_filled(at, r, WARN.gamma_multiply(0.35 * (1.0 - t)));
                    p.circle_stroke(at, r, Stroke::new(2.0, WARN.gamma_multiply(1.0 - t)));
                    p.circle_filled(
                        at,
                        r * 0.4 * (1.0 - t),
                        Color32::WHITE.gamma_multiply(1.0 - t),
                    );
                }
                ShotKind::Miss => {}
            }
        }
    }
}

/// A structure's icon from `icons.toml`.
pub fn structure(p: &Painter, c: Pos2, r: f32, art: &Icon, color: Color32) {
    let at = |q: &[f32; 2]| c + vec2(q[0], q[1]) * r;
    for f in &art.fills {
        let points = f.iter().map(at).collect();
        p.add(Shape::convex_polygon(points, color, Stroke::NONE));
    }
    let s = Stroke::new((r * 0.2).clamp(1.0, 2.2), color);
    for l in &art.lines {
        p.line(l.iter().map(at).collect(), s);
    }
}

pub fn corners(p: &Painter, r: Rect, s: Stroke) {
    let l = r.width() * 0.22;
    for (c, x, y) in [
        (r.left_top(), 1.0, 1.0),
        (r.right_top(), -1.0, 1.0),
        (r.left_bottom(), 1.0, -1.0),
        (r.right_bottom(), -1.0, -1.0),
    ] {
        p.line(vec![c + vec2(l * x, 0.0), c, c + vec2(0.0, l * y)], s);
    }
}
