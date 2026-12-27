//! The camera. It turns cell positions into screen positions and back, for the
//! globe and for flat maps.

use dl_sim::Grid;
use dl_sim::grid::{from_lon_lat, lon_lat};
use egui::{Pos2, Rect, Vec2, pos2, vec2};
use glam::{Vec3, vec3};
use std::f32::consts::{PI, TAU};

/// Half the vertical field of view of the globe camera, as a tangent.
const HALF_FOV: f32 = 0.38;
/// Points on screen between two cells at the closest zoom.
const CLOSEST: f32 = 460.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Projection {
    /// A world that is a globe, seen from space.
    Globe,
    /// A world that is a globe, unrolled.
    Unrolled,
    /// A world that is flat to begin with.
    Plane,
}

#[derive(Clone)]
pub struct Camera {
    pub projection: Projection,
    /// Longitude and latitude in radians, or a position on the plane.
    pub center: Vec2,
    /// Points on screen per radian or per plane unit, at the centre.
    pub zoom: f32,
    pub zoom_goal: f32,
    /// Where the map keeps still while zooming.
    anchor: Pos2,
    pub rect: Rect,
    /// Size of one cell in map units.
    pub cell: f32,
    /// Low and high corner of a flat map.
    bounds: Rect,
}

impl Camera {
    pub fn new(grid: &Grid) -> Self {
        let mut bounds = Rect::NOTHING;
        if !grid.is_globe() {
            for p in &grid.pos {
                bounds.extend_with(pos2(p.x, p.y));
            }
        }
        Self {
            projection: if grid.is_globe() {
                Projection::Globe
            } else {
                Projection::Plane
            },
            center: if grid.is_globe() {
                vec2(0.0, 0.3)
            } else {
                bounds.center().to_vec2()
            },
            zoom: 1.0,
            zoom_goal: 1.0,
            anchor: Pos2::ZERO,
            rect: Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0)),
            cell: grid.spacing,
            bounds,
        }
    }

    pub fn is_globe(&self) -> bool {
        self.projection == Projection::Globe
    }

    pub fn toggle(&mut self) {
        self.projection = match self.projection {
            Projection::Globe => Projection::Unrolled,
            Projection::Unrolled => Projection::Globe,
            Projection::Plane => Projection::Plane,
        };
    }

    fn focal(&self) -> f32 {
        self.rect.height() / 2.0 / HALF_FOV
    }
    /// Distance from the middle of the globe to the camera.
    fn distance(&self) -> f32 {
        1.0 + self.focal() / self.zoom
    }
    /// East, north and up at the centre of the view.
    fn axes(&self) -> [Vec3; 3] {
        let up = from_lon_lat(self.center.x, self.center.y);
        let east = vec3(self.center.x.cos(), 0.0, -self.center.x.sin());
        [east, up.cross(east), up]
    }

    /// The zoom that shows the whole world, and the closest one.
    pub fn zoom_limits(&self) -> (f32, f32) {
        let far = match self.projection {
            Projection::Globe => self.focal() / 3.4,
            // Fills the window, so there is never anything beyond the poles.
            Projection::Unrolled => (self.rect.width() / TAU).max(self.rect.height() / PI),
            Projection::Plane => (self.rect.width() / self.bounds.width())
                .min(self.rect.height() / self.bounds.height()),
        };
        (far, (CLOSEST / self.cell).max(far))
    }

    /// Applies limits and smooth zooming. Call once per frame.
    pub fn update(&mut self, rect: Rect, dt: f32) {
        // The window may have changed since the anchor was set.
        self.anchor += rect.center() - self.rect.center();
        self.rect = rect;
        let (far, near) = self.zoom_limits();
        self.zoom_goal = self.zoom_goal.clamp(far, near);
        let keep = self.unproject(self.anchor);
        let step = 1.0 - (-dt * 14.0).exp();
        self.zoom *= (self.zoom_goal / self.zoom).powf(step);
        self.zoom = self.zoom.clamp(far, near);
        if let (Some(a), Some(b)) = (keep, self.unproject(self.anchor)) {
            let mut shift = self.to_map(a) - self.to_map(b);
            if self.projection != Projection::Plane {
                shift.x = wrap(shift.x);
            }
            self.center += shift;
        }
        self.clamp();
    }

    fn clamp(&mut self) {
        if self.projection == Projection::Plane {
            let half = self.rect.size() / 2.0 / self.zoom;
            let fit = |c: f32, lo: f32, hi: f32, half: f32| {
                if hi - lo <= 2.0 * half {
                    (lo + hi) / 2.0
                } else {
                    c.clamp(lo + half, hi - half)
                }
            };
            let b = self.bounds;
            // A margin keeps the edge clear of the panels.
            let m = 180.0 / self.zoom;
            self.center.x = fit(self.center.x, b.min.x - m, b.max.x + m, half.x);
            self.center.y = fit(self.center.y, b.min.y - m, b.max.y + m, half.y);
        } else {
            self.center.x = wrap(self.center.x);
            let most = match self.projection {
                Projection::Unrolled => PI / 2.0 - self.rect.height() / 2.0 / self.zoom,
                _ => 1.45,
            };
            let most = most.max(0.0);
            self.center.y = self.center.y.clamp(-most, most);
        }
    }

    pub fn zoom_by(&mut self, factor: f32, at: Pos2) {
        self.zoom_goal *= factor;
        self.anchor = at;
    }

    pub fn drag(&mut self, delta: Vec2) {
        let stretch = if self.is_globe() {
            1.0 / self.center.y.cos().max(0.2)
        } else {
            1.0
        };
        self.center.x -= delta.x / self.zoom * stretch;
        self.center.y += delta.y / self.zoom;
        self.clamp();
    }

    pub fn look_at(&mut self, p: Vec3) {
        self.center = self.to_map(p);
        self.anchor = self.rect.center();
        self.clamp();
    }

    /// Zooms so that a cell is about `points` wide.
    pub fn zoom_to_cells(&mut self, points: f32) {
        self.zoom_goal = points / self.cell;
        self.anchor = self.rect.center();
    }

    /// The size of a cell on screen, in points.
    pub fn cell_size(&self) -> f32 {
        self.zoom * self.cell
    }

    fn to_map(&self, p: Vec3) -> Vec2 {
        if self.projection == Projection::Plane {
            vec2(p.x, p.y)
        } else {
            let (lon, lat) = lon_lat(p.normalize());
            vec2(lon, lat)
        }
    }

    /// Where a map position is on screen, unless it is behind the globe.
    pub fn project(&self, p: Vec3) -> Option<Pos2> {
        let c = self.rect.center();
        if self.is_globe() {
            let [east, north, up] = self.axes();
            let (d, z) = (self.distance(), p.dot(up));
            if z < 1.0 / d {
                return None;
            }
            let s = self.focal() / (d - z);
            return Some(c + vec2(p.dot(east), -p.dot(north)) * s);
        }
        let mut m = self.to_map(p) - self.center;
        if self.projection == Projection::Unrolled {
            m.x = wrap(m.x);
        }
        Some(c + vec2(m.x, -m.y) * self.zoom)
    }

    /// The map position under a screen position.
    pub fn unproject(&self, s: Pos2) -> Option<Vec3> {
        let o = s - self.rect.center();
        match self.projection {
            Projection::Globe => {
                let [east, north, up] = self.axes();
                let (d, f) = (self.distance(), self.focal());
                let ray = (east * o.x - north * o.y - up * f).normalize();
                let eye = up * d;
                let b = eye.dot(ray);
                let h = b * b - (d * d - 1.0);
                (h >= 0.0).then(|| eye + ray * (-b - h.sqrt()))
            }
            Projection::Unrolled => {
                let lon = self.center.x + o.x / self.zoom;
                let lat = self.center.y - o.y / self.zoom;
                (lat.abs() <= PI / 2.0).then(|| from_lon_lat(lon, lat))
            }
            Projection::Plane => {
                let p = pos2(
                    self.center.x + o.x / self.zoom,
                    self.center.y - o.y / self.zoom,
                );
                let inside = self.bounds.expand(0.6).contains(p);
                inside.then(|| vec3(p.x, p.y, 0.0))
            }
        }
    }

    /// The outline of the globe on screen.
    pub fn globe_radius(&self) -> f32 {
        let d = self.distance();
        self.focal() / (d * d - 1.0).sqrt()
    }

    pub fn uniforms(&self) -> Uniforms {
        Uniforms {
            projection: self.projection,
            axes: self.axes(),
            distance: self.distance(),
            // Clip space runs from -1 to 1 across the view.
            focal: vec2(self.focal(), self.focal()) / (self.rect.size() / 2.0),
            center: self.center,
            scale: vec2(self.zoom, self.zoom) / (self.rect.size() / 2.0),
            cell_size: self.cell_size(),
        }
    }
}

/// What the map shader needs to know about the camera.
#[derive(Clone, Copy)]
pub struct Uniforms {
    pub projection: Projection,
    pub axes: [Vec3; 3],
    pub distance: f32,
    pub focal: Vec2,
    pub center: Vec2,
    pub scale: Vec2,
    pub cell_size: f32,
}

/// Brings an angle into `-PI..PI`.
pub fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

#[cfg(test)]
mod tests {
    use super::*;
    use dl_sim::Shape;

    #[test]
    fn projecting_and_unprojecting_agree() {
        let globe = Grid::new(Shape::Globe { size: 10 });
        let flat = Grid::new(Shape::Flat {
            width: 40,
            height: 30,
        });
        for (grid, projection) in [
            (&globe, Projection::Globe),
            (&globe, Projection::Unrolled),
            (&flat, Projection::Plane),
        ] {
            let mut cam = Camera::new(grid);
            cam.projection = projection;
            cam.zoom_goal = 0.0;
            cam.zoom = 0.0001;
            for _ in 0..200 {
                cam.update(cam.rect, 0.1);
            }
            let mut seen = 0;
            for (i, p) in grid.pos.iter().enumerate() {
                let Some(s) = cam.project(*p) else { continue };
                let Some(q) = cam.unproject(s) else { continue };
                assert_eq!(grid.nearest(q, 0), i as u32, "{projection:?}");
                seen += 1;
            }
            assert!(seen > grid.len() / 4, "{projection:?} saw {seen}");
        }
    }
}
