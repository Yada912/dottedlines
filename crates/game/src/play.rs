//! A running game: time, tools and what a click does.

use crate::map_gl::{MAX_NATIONS, MapGl};
use crate::menu::{Save, list_saves};
use crate::overlay;
use crate::style::*;
use crate::view::Camera;
use dl_sim::Game;
use dl_sim::content::Mode;
use dl_sim::game::{Command, PLAYER, Tone, Upgrade};
use dl_sim::land::ExpandPlan;
use eframe::glow;
use egui::{Key, PointerButton, Pos2, Response, Sense, Ui, vec2};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    /// Choosing where the game begins.
    Land,
    Select,
    Expand,
    City,
    Port,
    /// Painting cells into this city's province.
    Province(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Select {
    City(u32),
    Lane(u32),
    Vehicle(u32),
}

pub enum Exit {
    Menu,
    Quit,
    Load(Box<Game>),
}

/// A route waypoint being dragged.
pub struct MovingVia {
    pub lane: u32,
    pub via: Vec<u32>,
    pub index: usize,
}

/// What the cached expansion plan was made for: cell, budget, land version.
type PlanKey = (u32, u64, u32);

pub struct Play {
    pub game: Game,
    root: PathBuf,
    map: Arc<MapGl>,
    pub camera: Camera,
    pub tool: Tool,
    pub selected: Option<Select>,
    /// 0 is paused, then the four speeds from the rules.
    pub speed: usize,
    last_speed: usize,
    /// How far the clock is into the next hour, 0 to 1.
    pub partial_tick: f64,
    /// The game can't keep up with the chosen speed on this computer.
    pub lagging: bool,
    pub hover: Option<u32>,
    pub budget_share: f32,
    pub plan: Option<(PlanKey, Result<ExpandPlan, String>)>,
    pub notice: Option<(String, Tone, f64)>,
    /// Payments drifting up from cities: cell, amount and start time.
    pub floats: Vec<(u32, f64, f64)>,
    pub delivered: bool,
    pub targets: Vec<(Pos2, f32, Select)>,
    pub lane_lines: Vec<(u32, Vec<(Pos2, usize)>)>,
    pub moving_via: Option<MovingVia>,
    painting: Vec<u32>,
    pub political: bool,
    /// A landing site to point out.
    pub suggested: Option<u32>,
    pub deposits: Vec<(u32, u8)>,
    /// The land version and number of marked cells last sent to the graphics card.
    uploaded: (u32, u64),
    pub menu_open: bool,
    pub saves: Vec<Save>,
    pub save_name: String,
    pub rename: Option<(u32, String)>,
    pub show_guide: bool,
    autosave_day: u64,
    pub exit: Option<Exit>,
}

impl Play {
    pub fn new(game: Game, gl: &glow::Context, root: &Path) -> Result<Self, String> {
        let map = MapGl::new(gl, &game.world, &game.content)?;
        let camera = Camera::new(&game.world.grid);
        let started = game.nations[PLAYER as usize].started;
        let deposits = game.world.deposit.iter().enumerate();
        let deposits = deposits.filter(|d| *d.1 != 255);
        let mut play = Self {
            deposits: deposits.map(|(c, g)| (c as u32, *g)).collect(),
            root: root.to_owned(),
            map: Arc::new(map),
            camera,
            tool: if started { Tool::Select } else { Tool::Land },
            selected: None,
            speed: 0,
            last_speed: 1,
            partial_tick: 0.0,
            lagging: false,
            hover: None,
            budget_share: 0.3,
            plan: None,
            notice: None,
            floats: Vec::new(),
            delivered: started && game.tick > 0,
            targets: Vec::new(),
            lane_lines: Vec::new(),
            moving_via: None,
            painting: Vec::new(),
            political: false,
            suggested: None,
            uploaded: (0, 0),
            menu_open: false,
            saves: Vec::new(),
            save_name: game.nations[PLAYER as usize].name.clone(),
            rename: None,
            show_guide: true,
            autosave_day: game.day(),
            exit: None,
            game,
        };
        if let Some(c) = play.game.cities.iter().find(|c| c.owner == PLAYER) {
            let at = c.cell;
            play.go_to(at, 14.0);
        }
        Ok(play)
    }

    pub fn close(&self, gl: &glow::Context) {
        self.map.destroy(gl);
    }

    pub fn go_to(&mut self, cell: u32, cell_points: f32) {
        self.camera.look_at(self.game.world.grid.pos[cell as usize]);
        if self.camera.cell_size() < cell_points {
            self.camera.zoom_to_cells(cell_points);
        }
    }

    pub fn show(&mut self, ui: &mut Ui, gl: &Arc<glow::Context>) -> Option<Exit> {
        let now = ui.input(|i| i.time);
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        self.run_clock(dt as f64);
        for p in self.game.payments.drain(..) {
            if p.nation == PLAYER {
                self.delivered |= p.amount > 0.0;
                self.floats.push((p.cell, p.amount, now));
            }
        }
        // Keep the map readable at high speed.
        let extra = self.floats.len().saturating_sub(24);
        self.floats.drain(..extra);

        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, BACK);
        let map = ui.interact(rect, ui.scope_id().with("map"), Sense::click_and_drag());
        self.camera.update(rect, dt);
        self.keys(ui, dt);
        self.pointer(ui, &map);
        self.upload(gl);

        let mut nations = vec![0.0; MAX_NATIONS * 3];
        for (i, n) in self.game.nations.iter().take(MAX_NATIONS).enumerate() {
            for (k, c) in n.color.iter().enumerate() {
                nations[i * 3 + k] = *c as f32 / 255.0;
            }
        }
        let tint = if self.political { 0.8 } else { 0.24 };
        overlay::ground(ui, &self.map, &self.camera, tint, nations);
        let painter = ui.painter_at(rect);
        self.draw_overlay(&painter);
        self.hud(ui.ctx(), &map);
        self.exit.take()
    }

    fn run_clock(&mut self, dt: f64) {
        if self.speed == 0 || self.menu_open || !self.game.nations[PLAYER as usize].started {
            return;
        }
        let rate = self.game.content.rules.hours_per_second[self.speed - 1];
        self.partial_tick += dt * rate;
        // Slow computers run slower instead of freezing.
        let deadline = Instant::now() + Duration::from_millis(14);
        while self.partial_tick >= 1.0 && Instant::now() < deadline {
            self.partial_tick -= 1.0;
            self.game.step();
        }
        self.lagging = self.partial_tick > 4.0;
        self.partial_tick = self.partial_tick.min(5.0);
        if self.game.day() >= self.autosave_day + 180 {
            self.autosave_day = self.game.day();
            self.save("Autosave", false);
        }
    }

    pub fn set_speed(&mut self, speed: usize) {
        if speed == 0 && self.speed > 0 {
            self.last_speed = self.speed;
        }
        self.speed = speed;
    }

    fn keys(&mut self, ui: &Ui, dt: f32) {
        let ctx = ui.ctx();
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let hit = |k: Key| ctx.input(|i| i.key_pressed(k));
        if hit(Key::Escape) {
            if self.menu_open {
                self.menu_open = false;
            } else if !matches!(self.tool, Tool::Select | Tool::Land) {
                self.tool = Tool::Select;
            } else if self.selected.is_some() {
                self.selected = None;
            } else {
                self.open_menu();
            }
        }
        if self.menu_open {
            return;
        }
        if hit(Key::Space) {
            let next = if self.speed == 0 { self.last_speed } else { 0 };
            self.set_speed(next);
        }
        let speeds = [Key::Num1, Key::Num2, Key::Num3, Key::Num4];
        for (i, k) in speeds.into_iter().enumerate() {
            if hit(k) {
                self.set_speed(i + 1);
            }
        }
        if self.tool != Tool::Land {
            for (k, tool) in [
                (Key::E, Tool::Expand),
                (Key::C, Tool::City),
                (Key::P, Tool::Port),
            ] {
                if hit(k) {
                    self.tool = if self.tool == tool {
                        Tool::Select
                    } else {
                        tool
                    };
                }
            }
        }
        if hit(Key::M) {
            self.camera.toggle();
        }
        if hit(Key::N) {
            self.political ^= true;
        }
        if hit(Key::F5) {
            self.save("Quicksave", true);
        }
        if hit(Key::F9) {
            self.load(&self.save_path("Quicksave"));
        }
        let mut pan = vec2(0.0, 0.0);
        ctx.input(|i| {
            for (keys, x, y) in [
                ([Key::A, Key::ArrowLeft], 1.0, 0.0),
                ([Key::D, Key::ArrowRight], -1.0, 0.0),
                ([Key::W, Key::ArrowUp], 0.0, 1.0),
                ([Key::S, Key::ArrowDown], 0.0, -1.0),
            ] {
                if keys.iter().any(|k| i.key_down(*k)) && !i.modifiers.command {
                    pan += vec2(x, y);
                }
            }
        });
        if pan != egui::Vec2::ZERO {
            self.camera.drag(pan * 700.0 * dt);
        }
    }

    fn pointer(&mut self, ui: &Ui, map: &Response) {
        let grid = &self.game.world.grid;
        let at = map.hover_pos().or(map.interact_pointer_pos());
        let under = at.and_then(|p| self.camera.unproject(p));
        self.hover = under.map(|p| grid.nearest(p, self.hover.unwrap_or(0)));

        if map.hovered()
            && let Some(at) = at
        {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let factor = (scroll * 0.0035).exp() * pinch;
            if factor != 1.0 {
                self.camera.zoom_by(factor, at);
            }
        }

        let left = PointerButton::Primary;
        if map.drag_started_by(left) {
            // Where the press began, before the drag was noticed.
            let from = ui.input(|i| i.pointer.press_origin());
            if let Some(from) = from {
                self.grab_route(from);
            }
        }
        if let Tool::Province(_) = self.tool
            && (map.dragged_by(left) || map.clicked())
        {
            if let Some(cell) = self.hover {
                for c in self.game.world.grid.within(cell, 1) {
                    let mine = self.game.owner[c as usize] == PLAYER;
                    if mine && !self.painting.contains(&c) {
                        self.painting.push(c);
                    }
                }
            }
        } else if let Some(m) = &mut self.moving_via {
            if let Some(cell) = self.hover {
                m.via[m.index] = cell;
            }
        } else if map.dragged() {
            self.camera.drag(map.drag_delta());
        }
        if map.drag_stopped() || map.clicked() {
            if let Some(m) = self.moving_via.take() {
                self.send(Command::RouteVia {
                    lane: m.lane,
                    via: m.via,
                });
            }
            if let Tool::Province(city) = self.tool
                && !self.painting.is_empty()
            {
                let cells = std::mem::take(&mut self.painting);
                self.send(Command::Paint { city, cells });
                return;
            }
        }
        if map.secondary_clicked() {
            if let Some(p) = at
                && self.drop_waypoint(p)
            {
                return;
            }
            match self.tool {
                Tool::Land => {}
                Tool::Select => self.selected = None,
                _ => self.tool = Tool::Select,
            }
        }
        if map.clicked()
            && let Some(p) = at
        {
            self.click(p);
        }
    }

    fn click(&mut self, p: Pos2) {
        match (self.tool, self.hover) {
            (Tool::Land, Some(cell)) => self.land(cell),
            (Tool::Expand, Some(target)) => {
                let budget = self.budget();
                self.send(Command::Expand { target, budget });
            }
            (Tool::City, Some(cell)) => {
                if self.send(Command::FoundCity { cell }) {
                    self.tool = Tool::Select;
                    self.selected = Some(Select::City(self.game.cities.len() as u32 - 1));
                }
            }
            (Tool::Port, Some(cell)) => {
                let port = self.game.content.building(dl_sim::content::Role::Port);
                let city = self.game.province[cell as usize];
                if (city as usize) >= self.game.cities.len()
                    || self.game.cities[city as usize].owner != PLAYER
                {
                    self.say("Click a coast inside one of your provinces", Tone::Bad);
                    return;
                }
                // Clicking the city itself lets the game choose the spot.
                let own_cell = self.game.cities[city as usize].cell == cell;
                let cell = (!own_cell).then_some(cell);
                if self.send(Command::Build {
                    city,
                    kind: port,
                    cell,
                }) {
                    self.tool = Tool::Select;
                    self.selected = Some(Select::City(city));
                }
            }
            _ => self.selected = self.pick(p),
        }
    }

    pub fn land(&mut self, cell: u32) {
        if self.send(Command::Start { cell }) {
            self.tool = Tool::Select;
            self.suggested = None;
            self.go_to(cell, 20.0);
            self.set_speed(1);
        }
    }

    fn pick(&self, p: Pos2) -> Option<Select> {
        let near = |t: &&(Pos2, f32, Select)| t.0.distance(p) <= t.1;
        let closest = self
            .targets
            .iter()
            .filter(near)
            .min_by(|a, b| a.0.distance(p).total_cmp(&b.0.distance(p)));
        if let Some(t) = closest {
            return Some(t.2);
        }
        self.lane_near(p).map(|(id, _)| Select::Lane(id))
    }

    /// The player's route under a screen position, and where along it.
    fn lane_near(&self, p: Pos2) -> Option<(u32, usize)> {
        let mut best = (6.0, None);
        for (id, line) in &self.lane_lines {
            for w in line.windows(2) {
                let (a, b) = (w[0].0, w[1].0);
                let ab = b - a;
                let t = ((p - a).dot(ab) / ab.length_sq().max(1e-3)).clamp(0.0, 1.0);
                let d = (a + ab * t).distance(p);
                if d < best.0 {
                    best = (d, Some((*id, w[0].1)));
                }
            }
        }
        best.1
    }

    /// Starts moving a waypoint, or bends the selected route to make a new one.
    fn grab_route(&mut self, from: Pos2) {
        let Some(Select::Lane(id)) = self.selected else {
            return;
        };
        if self.tool != Tool::Select {
            return;
        }
        let Some(lane) = self.game.lane(id) else {
            return;
        };
        let mut via = lane.via.clone();
        if let Some(index) = self.waypoint_at(&via, from) {
            self.moving_via = Some(MovingVia {
                lane: id,
                via,
                index,
            });
            return;
        }
        let on_line = |l: &&(u32, Vec<(Pos2, usize)>)| l.0 == id;
        let lines: Vec<_> = self.lane_lines.iter().filter(on_line).collect();
        let hit = lines
            .iter()
            .flat_map(|l| l.1.iter())
            .map(|(p, i)| (p.distance(from), *i))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let reach = 10.0 + self.camera.cell_size() / 2.0;
        if let Some((d, at)) = hit
            && d < reach
        {
            // Keep waypoints in the order the route visits them.
            let place = |c: &u32| lane.path.iter().position(|p| p == c).unwrap_or(0);
            let index = via.iter().filter(|v| place(v) < at).count();
            via.insert(index, lane.path[at]);
            self.moving_via = Some(MovingVia {
                lane: id,
                via,
                index,
            });
        }
    }

    fn waypoint_at(&self, via: &[u32], p: Pos2) -> Option<usize> {
        via.iter().position(|&v| {
            let at = self.camera.project(self.game.world.grid.pos[v as usize]);
            at.is_some_and(|q| q.distance(p) < 11.0)
        })
    }

    fn drop_waypoint(&mut self, p: Pos2) -> bool {
        let Some(Select::Lane(id)) = self.selected else {
            return false;
        };
        let Some(mut via) = self.game.lane(id).map(|l| l.via.clone()) else {
            return false;
        };
        let Some(i) = self.waypoint_at(&via, p) else {
            return false;
        };
        via.remove(i);
        self.send(Command::RouteVia { lane: id, via });
        true
    }

    /// Gives an order. Shows the reason if it can't be done.
    pub fn send(&mut self, command: Command) -> bool {
        match self.game.apply(PLAYER, command) {
            Ok(()) => true,
            Err(e) => {
                self.say(&e, Tone::Bad);
                false
            }
        }
    }

    pub fn say(&mut self, text: &str, tone: Tone) {
        self.notice = Some((text.to_owned(), tone, f64::MAX));
    }

    pub fn budget(&self) -> f64 {
        self.game.nations[PLAYER as usize].money.max(0.0) * self.budget_share as f64
    }

    /// The plan for expanding to the cell under the pointer.
    pub fn refresh_plan(&mut self) {
        let Some(cell) = self.hover.filter(|_| self.tool == Tool::Expand) else {
            self.plan = None;
            return;
        };
        // Rounding keeps small changes in money from redoing the work.
        let step = 25.0;
        let budget = (self.budget() / step).floor() * step;
        let key = (cell, budget as u64, self.game.land_version);
        if self.plan.as_ref().is_none_or(|p| p.0 != key) {
            let plan = self.game.plan_expansion(PLAYER, cell, budget);
            self.plan = Some((key, plan));
        }
    }

    /// Sends the land and the highlighted cells to the graphics card.
    fn upload(&mut self, gl: &glow::Context) {
        self.refresh_plan();
        let marked: &[u32] = match (&self.plan, self.painting.is_empty()) {
            (_, false) => &self.painting,
            (Some((_, Ok(plan))), _) => &plan.cells,
            _ => &[],
        };
        let mark = marked.iter().fold(marked.len() as u64, |h, c| {
            h.wrapping_mul(1_000_003).wrapping_add(*c as u64)
        });
        let now = (self.game.land_version, mark);
        if now != self.uploaded {
            self.uploaded = now;
            self.map
                .set_land(gl, &self.game.owner, &self.game.province, marked);
        }
    }

    pub fn open_menu(&mut self) {
        self.menu_open = true;
        self.saves = list_saves(&self.root);
    }

    fn save_path(&self, name: &str) -> PathBuf {
        let safe: String = name
            .trim()
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || " -_".contains(c) {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        let safe = if safe.trim().is_empty() {
            "Unnamed".into()
        } else {
            safe
        };
        self.root.join("saves").join(format!("{safe}.dls"))
    }

    pub fn save(&mut self, name: &str, tell: bool) {
        match self.game.save(&self.save_path(name)) {
            Ok(()) if tell => self.say(&format!("Saved as {name}"), Tone::Good),
            Ok(()) => {}
            Err(e) => self.say(&e, Tone::Bad),
        }
        self.saves = list_saves(&self.root);
    }

    pub fn load(&mut self, path: &Path) {
        match Game::load(path) {
            Ok(g) => self.exit = Some(Exit::Load(Box::new(g))),
            Err(e) => self.say(&e, Tone::Bad),
        }
    }

    pub fn build(&mut self, city: u32, kind: usize) {
        self.send(Command::Build {
            city,
            kind,
            cell: None,
        });
    }

    pub fn upgrade(&mut self, city: u32, slot: usize, upgrade: Upgrade) {
        self.send(Command::Upgrade {
            city,
            slot,
            upgrade,
        });
    }

    pub fn mode_name(mode: Mode) -> &'static str {
        match mode {
            Mode::Sea => "Sea route",
            Mode::Road => "Road",
        }
    }
}
