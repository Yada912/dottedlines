//! A running game: time, tools and what a click does.

use crate::bar::{Bar, Page, Rule};
use crate::charts::Chart;
use crate::diplomacy::Embassy;
use crate::forces::Tab;
use crate::lab::Lab;
use crate::map_gl::{Land, MAX_NATIONS, MapGl, Paint};
use crate::menu::{Save, list_saves};
use crate::overlay;
use crate::spies::Desk;
use crate::style::*;
use crate::symbols::{Effect, Marker};
use crate::view::Camera;
use dl_sim::Game;
use dl_sim::content::{Class, Mode, Role, UnitKind};
use dl_sim::game::{Command, PLAYER, Tone, Upgrade};
use dl_sim::land::ExpandPlan;
use dl_sim::units::{Fire, Host, Order, Radar, STEPS_PER_HOUR};
use eframe::glow;
use egui::{Key, PointerButton, Pos2, Response, Sense, Ui, vec2};
use glam::Vec3;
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
    /// Choosing a province, or a coast in it, for a building.
    Build(usize),
    /// A defence that can't move, for the nearest base with room.
    Defend(usize),
    /// Drawing a road of this level, from `Play::road_from`.
    Road(u8),
    /// Painting cells into this city's province.
    Province(u32),
    /// Choosing where a unit that can't move goes.
    Place {
        city: u32,
        kind: usize,
    },
    /// Choosing a place for the selected units to fire at.
    Strike,
    Patrol,
    /// Choosing an enemy to go after, or a place to strike.
    Attack,
    /// Choosing one of the player's own units to protect.
    Escort,
    /// Choosing where tankers wait.
    Refuel,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Select {
    City(u32),
    /// A province, by its seat.
    Province(u32),
    Lane(u32),
    /// A road that links no two cities.
    Track(u32),
    /// An outpost, by its building's id.
    Site(u32),
    Vehicle(u32),
    /// A company, by its id.
    Firm(u32),
    /// The player's units in `Play::picked`.
    Units,
    /// A foreign unit.
    Contact(u32),
    /// A refuelling point.
    Point(u32),
}

type RoadKey = (u32, u32, u8, u32);
type RoadPlan = Result<(Vec<u32>, f64), String>;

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
    pub picked: Vec<u32>,
    pub tab: Tab,
    pub bar: Bar,
    pub side: crate::bar::Side,
    /// The selection the bar was opened for.
    pub bar_for: Option<Select>,
    /// Structures drawn on the map: place, reach, city and building.
    pub chips: Vec<(Pos2, f32, u32, usize)>,
    /// What is planned or raised beside cities, with words for it.
    pub coming: Vec<(Pos2, f32, String)>,
    pub show_plans: bool,
    /// Land that plans will claim, and what it was worked out from.
    ahead: (u64, Vec<u32>),
    /// 0 is paused, then the five speeds from the rules.
    pub speed: usize,
    last_speed: usize,
    /// How far the clock is into the next hour, 0 to 1.
    pub partial_tick: f64,
    /// How far it is into the next ten minutes.
    pub partial_step: f64,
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
    /// The player's cities and structures on screen, to place things on.
    pub snaps: Vec<(Pos2, u32, Vec3)>,
    /// The exact point under the pointer.
    pub hover_at: Option<Vec3>,
    /// Where the road being drawn starts.
    pub road_from: Option<(u32, Vec3)>,
    /// The road to the pointer, and what it was worked out for.
    pub road_plan: Option<(RoadKey, RoadPlan)>,
    pub page: Page,
    pub lane_lines: Vec<(u32, Vec<(Pos2, usize)>)>,
    pub moving_via: Option<MovingVia>,
    pub painting: Vec<u32>,
    pub political: bool,
    /// Show the radar reach of every unit.
    pub coverage: bool,
    /// Show the weather on the map.
    pub clouds: bool,
    /// Orders become plans, which start with this share of their price
    /// collected and after this many days.
    pub planning: bool,
    pub plan_share: f64,
    pub plan_days: u64,
    /// Show day and night on the map.
    pub night: bool,
    /// The open page of the Government tab.
    pub rule: Rule,
    /// Tips for the nation, and the day they were worked out.
    pub tips: Option<(u64, Vec<dl_sim::advice::Tip>)>,
    /// The source of income to show tips for.
    pub tip_source: Option<String>,
    /// The sum to give to a company.
    pub fund: f64,
    /// Slows every speed: halved this many times.
    pub slow: u32,
    /// The kinds of units a base lists.
    pub raise_kinds: crate::bar::Kinds,
    /// Raise ships with what they usually carry.
    pub full: bool,
    /// What the ground shows, and which chart was sent last on which day.
    pub chart: Chart,
    charted: (Chart, u64),
    pub weather_open: bool,
    pub fog: bool,
    /// Cells the player can watch now.
    pub seen: Vec<bool>,
    fog_age: (u64, f64),
    fog_version: u64,
    /// Snow on each cell, and when it was worked out.
    snow: (u64, Vec<u8>),
    pub markers: Vec<Marker>,
    pub effects: Vec<Effect>,
    /// A box being drawn to select units.
    pub lasso: Option<(Pos2, Pos2)>,
    pub confirm_disband: bool,
    pub confirm_war: Option<u8>,
    /// The step of the last shot at the player, to slow down for new fights.
    last_fight: u64,
    /// A landing site to point out.
    pub suggested: Option<u32>,
    pub deposits: Vec<(u32, u8)>,
    /// The land version and number of marked cells last sent to the graphics card.
    uploaded: (u32, u64, u64),
    pub menu_open: bool,
    pub lab: Lab,
    pub desk: Desk,
    pub embassy: Embassy,
    pub office: crate::nation::Office,
    pub command: crate::military::CommandRoom,
    /// Units to give to an area once the screen is drawn.
    pub hand_over: Option<(Vec<u32>, u32)>,
    pub saves: Vec<Save>,
    pub save_name: String,
    pub rename: Option<(u32, String)>,
    pub show_guide: bool,
    /// Teaches the war controls instead of the first city.
    pub war_guide: bool,
    pub learned: [bool; 4],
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
        let war_guide = game.tick == 0 && game.units.iter().any(|u| u.owner == PLAYER);
        let mut play = Self {
            deposits: deposits.map(|(c, g)| (c as u32, *g)).collect(),
            root: root.to_owned(),
            map: Arc::new(map),
            camera,
            tool: if started { Tool::Select } else { Tool::Land },
            selected: None,
            picked: Vec::new(),
            bar: Bar::Build,
            side: crate::bar::Side::Building,
            bar_for: None,
            chips: Vec::new(),
            coming: Vec::new(),
            show_plans: true,
            ahead: (0, Vec::new()),
            tab: if war_guide { Tab::Forces } else { Tab::Economy },
            speed: 0,
            last_speed: 1,
            partial_tick: 0.0,
            partial_step: 0.0,
            lagging: false,
            hover: None,
            budget_share: 0.3,
            plan: None,
            notice: None,
            floats: Vec::new(),
            delivered: started && game.tick > 0,
            targets: Vec::new(),
            snaps: Vec::new(),
            hover_at: None,
            road_from: None,
            road_plan: None,
            page: Page::City,
            lane_lines: Vec::new(),
            moving_via: None,
            painting: Vec::new(),
            political: false,
            coverage: false,
            clouds: true,
            planning: false,
            plan_share: 1.0,
            plan_days: 0,
            rule: Rule::Priorities,
            night: true,
            slow: 0,
            tips: None,
            raise_kinds: Default::default(),
            tip_source: None,
            fund: 1000.0,
            full: true,
            chart: Chart::Ground,
            charted: (Chart::Ground, 0),
            weather_open: false,
            fog: true,
            seen: vec![true; game.owner.len()],
            fog_age: (u64::MAX, 0.0),
            fog_version: 0,
            snow: (0, Vec::new()),
            markers: Vec::new(),
            effects: Vec::new(),
            lasso: None,
            confirm_disband: false,
            confirm_war: None,
            last_fight: 0,
            suggested: None,
            uploaded: (0, 0, 0),
            lab: Lab::default(),
            desk: Desk::default(),
            embassy: Embassy::default(),
            office: Default::default(),
            command: Default::default(),
            hand_over: None,
            menu_open: false,
            saves: Vec::new(),
            save_name: game.nations[PLAYER as usize].name.clone(),
            rename: None,
            show_guide: true,
            war_guide,
            learned: [false; 4],
            autosave_day: game.day(),
            exit: None,
            game,
        };
        if let Some(c) = play.game.cities.iter().find(|c| c.owner == PLAYER) {
            let at = c.cell;
            play.go_to(at, if war_guide { 34.0 } else { 14.0 });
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

    /// Cities have new numbers after two became one.
    fn follow_merge(&mut self, gone: u32, into: u32) {
        let to = |c: u32| dl_sim::merge::renumber(c, gone, into);
        self.selected = self.selected.map(|s| match s {
            Select::City(c) => Select::City(to(c)),
            // The province may have been split up, so its city is a safer choice.
            Select::Province(c) => Select::City(to(c)),
            s => s,
        });
        self.tool = match self.tool {
            Tool::Province(c) => Tool::Province(to(c)),
            Tool::Place { city, kind } => Tool::Place {
                city: to(city),
                kind,
            },
            t => t,
        };
        if matches!(self.bar, Bar::Base(_) | Bar::Province(_)) {
            self.bar = Bar::Build;
        }
        self.rename = None;
        self.desk.mark.city = self.desk.mark.city.map(to);
    }

    pub fn show(&mut self, ui: &mut Ui, gl: &Arc<glow::Context>) -> Option<Exit> {
        let now = ui.input(|i| i.time);
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        self.run_clock(dt as f64);
        for (gone, into) in std::mem::take(&mut self.game.moved_cities) {
            self.follow_merge(gone, into);
        }
        for p in self.game.payments.drain(..) {
            if p.nation == PLAYER {
                self.delivered |= p.amount > 0.0;
                self.floats.push((p.cell, p.amount, now));
            }
        }
        self.watch_fights(now);
        self.refresh_fog(now);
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
        let skies = self.skies(ui.input(|i| i.time));
        let paint = Paint {
            tint,
            chart: self.chart != Chart::Ground,
            nations,
            skies,
            sun: self.daylight(),
        };
        overlay::ground(ui, &self.map, &self.camera, paint);
        let painter = ui.painter_at(rect);
        self.draw_overlay(&painter);
        self.hud(ui.ctx(), &map);
        self.exit.take()
    }

    fn run_clock(&mut self, dt: f64) {
        if self.speed == 0 || self.menu_open || !self.game.nations[PLAYER as usize].started {
            return;
        }
        let rate = self.rate();
        self.partial_step += dt * rate * STEPS_PER_HOUR as f64;
        // Slow computers run slower instead of freezing.
        let deadline = Instant::now() + Duration::from_millis(14);
        while self.partial_step >= 1.0 && Instant::now() < deadline {
            self.partial_step -= 1.0;
            self.game.step_part();
        }
        self.lagging = self.partial_step > 24.0;
        self.partial_step = self.partial_step.min(30.0);
        let part = (self.game.step % STEPS_PER_HOUR) as f64 + self.partial_step.min(1.0);
        self.partial_tick = part / STEPS_PER_HOUR as f64;
        if self.game.day() >= self.autosave_day + 180 {
            self.autosave_day = self.game.day();
            self.save("Autosave", false);
        }
    }

    /// Turns shots into effects, and slows the clock when a fight starts.
    fn watch_fights(&mut self, now: f64) {
        for s in std::mem::take(&mut self.game.shots) {
            let own = s.owner == PLAYER;
            let grid = &self.game.world.grid;
            let near = |p| self.seen[grid.nearest(p, 0) as usize];
            // At full speed there are more shots than anyone can follow.
            if self.effects.len() > 80 || !(own || !self.fog || near(s.to)) {
                continue;
            }
            self.effects.push(Effect {
                from: s.from,
                to: s.to,
                kind: s.kind,
                own,
                since: now,
            });
            if !self.game.enemies(PLAYER).is_empty() {
                let quiet = self.game.step.saturating_sub(self.last_fight) > 10 * 144;
                if quiet && self.speed > 2 {
                    self.set_speed(2);
                    self.say("Fighting has started, so the clock slowed down", Tone::Info);
                }
                self.last_fight = self.game.step;
            }
        }
    }

    /// Works out what the player can see, a few times a second at most.
    fn refresh_fog(&mut self, now: f64) {
        let (step, since) = self.fog_age;
        if step == self.game.step || now - since < 0.25 {
            return;
        }
        self.fog_age = (self.game.step, now);
        let seen = if self.fog && self.game.nations[PLAYER as usize].started {
            self.game.sight(PLAYER)
        } else {
            vec![true; self.game.owner.len()]
        };
        if seen != self.seen {
            self.seen = seen;
            self.fog_version += 1;
        }
    }

    pub fn pick_units(&mut self, ids: &[u32], add: bool) {
        if !add || self.selected != Some(Select::Units) {
            self.picked.clear();
        }
        let known = !ids.is_empty() && ids.iter().all(|id| self.picked.contains(id));
        for &id in ids {
            if known {
                self.picked.retain(|&p| p != id);
            } else if !self.picked.contains(&id) {
                self.picked.push(id);
            }
        }
        self.confirm_disband = false;
        self.selected = (!self.picked.is_empty()).then_some(Select::Units);
    }

    /// Gives the selected units an order.
    pub fn give(&mut self, order: Order) -> bool {
        // Orders about a place go to the exact point under the pointer.
        let cell = match order {
            Order::Move(c) | Order::Patrol(c) | Order::Strike(c) | Order::Land(c) => Some(c),
            _ => None,
        };
        let at = self
            .hover_at
            .filter(|_| cell.is_some() && cell == self.hover);
        self.send(Command::Order {
            units: self.picked.clone(),
            order,
            at,
        })
    }

    pub fn switch_radar(&mut self) {
        let on = self.picked.iter().any(|&id| {
            let u = self.game.unit(id);
            u.is_some_and(|u| self.game.emits(u))
        });
        for id in self.picked.clone() {
            let Some(mut plan) = self.game.unit(id).map(|u| u.plan) else {
                continue;
            };
            plan.radar = if on { Radar::Off } else { Radar::On };
            self.send(Command::Behave {
                units: vec![id],
                plan,
            });
        }
    }

    /// Weapons free, tight, hold and free again.
    fn switch_fire(&mut self) {
        let units: Vec<_> = self
            .picked
            .iter()
            .filter_map(|&i| self.game.unit(i).cloned())
            .collect();
        let next = match units.first().map(|u| u.plan.fire) {
            Some(Fire::Free) => Fire::Defend,
            Some(Fire::Defend) => Fire::Hold,
            _ => Fire::Free,
        };
        self.change_plans(&units, &[Box::new(move |p| p.fire = next)]);
    }

    pub fn toggle_group(&mut self) {
        let group = |id: &u32| self.game.unit(*id).and_then(|u| u.group);
        let first = self.picked.first().and_then(group);
        let on = first.is_none() || self.picked.iter().any(|id| group(id) != first);
        if on && self.picked.len() < 2 {
            return;
        }
        self.send(Command::Group {
            units: self.picked.clone(),
            on,
        });
    }

    /// The first unit of the marker under a position, and if it is the player's.
    fn marker_at(&self, p: Pos2) -> Option<(u32, bool)> {
        let hit = self
            .markers
            .iter()
            .rev()
            .find(|m| m.at.distance(p) < 13.0)?;
        Some((hit.ids[0], hit.own))
    }

    /// An own unit under a position that is not selected itself.
    pub fn charge_at(&self, p: Pos2) -> Option<u32> {
        let hit = self
            .markers
            .iter()
            .rev()
            .find(|m| m.at.distance(p) < 13.0)?;
        let free = |id: &&u32| !self.picked.contains(id);
        hit.ids.iter().find(free).copied().filter(|_| hit.own)
    }

    fn is_tanker(&self, id: u32) -> bool {
        let u = self.game.unit(id);
        u.is_some_and(|u| self.game.kind_of(u).tanker > 0.0)
    }

    /// Makes a refuelling point. Selected tankers go there themselves.
    fn place_refuel(&mut self, cell: u32) -> bool {
        let at = self.hover_at.filter(|_| self.hover == Some(cell));
        if !self.send(Command::PlaceRefuel { cell, at }) {
            return false;
        }
        let mine = self.picked.iter().copied();
        let units: Vec<u32> = mine.filter(|&id| self.is_tanker(id)).collect();
        if let Some(id) = self.game.points.last().map(|p| p.id)
            && !units.is_empty()
        {
            self.send(Command::Order {
                units,
                order: Order::Refuel(id),
                at: None,
            });
        }
        true
    }

    /// A right-click with units selected: what is there decides the order.
    fn order_at(&mut self, p: Pos2) {
        let Some(cell) = self.hover else { return };
        let air = |id: &u32| {
            let u = self.game.unit(*id);
            u.is_some_and(|u| self.game.kind_of(u).domain == dl_sim::content::Domain::Air)
        };
        let flying = self.picked.iter().any(air);
        let rotor = |id: &u32| {
            let u = self.game.unit(*id);
            u.is_some_and(|u| self.game.kind_of(u).class == Class::Helicopter)
        };
        let rotors = self.picked.iter().all(rotor);
        let hit = self.markers.iter().rev().find(|m| m.at.distance(p) < 13.0);
        if let Some(m) = hit {
            let id = m.ids[0];
            if !m.own {
                self.give(Order::Attack(id));
                return;
            }
            // A ship that can take these units aboard.
            let ship = m.ids.iter().copied().find(|id| {
                let k = self.game.unit(*id).map(|u| self.game.kind_of(u));
                let deck = |k: &UnitKind| k.hangar > 0 && (!k.pad || rotors);
                k.is_some_and(|k| if flying { deck(k) } else { k.lift > 0 })
            });
            if let Some(ship) = ship.filter(|s| !self.picked.contains(s)) {
                let order = if flying {
                    Order::Base(Host::Unit(ship))
                } else {
                    Order::Board(ship)
                };
                self.give(order);
                return;
            }
            if flying && let Some(id) = self.charge_at(p) {
                self.give(Order::Escort(id));
                return;
            }
        }
        if self.picked.iter().all(|&id| self.is_tanker(id)) && self.airfield_at(p).is_none() {
            let point = self.targets.iter().find_map(|t| match t.2 {
                Select::Point(id) if t.0.distance(p) <= t.1 => Some(id),
                _ => None,
            });
            match point {
                Some(id) => self.give(Order::Refuel(id)),
                None => self.place_refuel(cell),
            };
            return;
        }
        if flying {
            let order = self.airfield_at(p).map_or(Order::Patrol(cell), Order::Base);
            self.give(order);
            return;
        }
        let carries = |id: &u32| self.game.units.iter().any(|x| x.aboard == Some(*id));
        if !self.game.world.is_water(cell) && self.picked.iter().any(carries) {
            self.give(Order::Land(cell));
            return;
        }
        self.give(Order::Move(cell));
    }

    /// The base for aircraft under a screen position.
    fn airfield_at(&self, p: Pos2) -> Option<Host> {
        let chip = self.chips.iter().find(|c| c.0.distance(p) <= c.1 + 2.0);
        if let Some(&(_, _, city, slot)) = chip {
            let b = &self.game.cities[city as usize].buildings[slot];
            let k = &self.game.content.buildings[b.kind];
            let from = |id: &u32| self.game.unit(*id).map(|u| self.game.kind_of(u).from);
            let from = self.picked.iter().find_map(from)?;
            return match k.serves.contains(&from) {
                true => Some(Host::Site(b.id)),
                false => (b.kind == from).then_some(Host::City(city)),
            };
        }
        self.targets.iter().find_map(|t| match t.2 {
            Select::City(c)
                if t.0.distance(p) <= t.1 && self.game.cities[c as usize].owner == PLAYER =>
            {
                Some(Host::City(c))
            }
            _ => None,
        })
    }

    /// The place under the pointer: on one of the player's own structures if one
    /// is close, or else the exact point.
    pub fn aim(&self) -> Option<(u32, Vec3, bool)> {
        let (cell, at) = (self.hover?, self.hover_at?);
        let p = self.camera.project(at)?;
        let near = |s: &&(Pos2, u32, Vec3)| s.0.distance(p) < 15.0;
        let on = self
            .snaps
            .iter()
            .filter(near)
            .min_by(|a, b| a.0.distance(p).total_cmp(&b.0.distance(p)));
        Some(on.map_or((cell, at, false), |s| (s.1, s.2, true)))
    }

    /// The city whose base would raise a defence at a place.
    pub fn defender(&self, kind: usize, cell: u32) -> Result<u32, String> {
        let mine = |c: &u32| self.game.cities[*c as usize].owner == PLAYER;
        let far = |c: &u32| {
            let at = self.game.cities[*c as usize].cell;
            self.game.world.grid.dist(at, cell)
        };
        let mut all: Vec<u32> = (0..self.game.cities.len() as u32).filter(mine).collect();
        all.sort_by(|a, b| far(a).total_cmp(&far(b)));
        let mut why = "Found a city first".to_owned();
        for (i, &c) in all.iter().enumerate() {
            match self.game.can_raise(PLAYER, c, kind, Some(cell)) {
                Ok(()) => return Ok(c),
                Err(e) if i == 0 => why = e,
                Err(_) => {}
            }
        }
        Err(why)
    }

    /// Works out the road to the pointer when it moves to another cell.
    fn plan_road(&mut self) {
        let (Tool::Road(level), Some((from, _))) = (self.tool, self.road_from) else {
            self.road_plan = None;
            if !matches!(self.tool, Tool::Road(_)) {
                self.road_from = None;
            }
            return;
        };
        let Some((to, _, _)) = self.aim() else {
            self.road_plan = None;
            return;
        };
        let key = (from, to, level, self.game.land_version);
        if self.road_plan.as_ref().is_none_or(|p| p.0 != key) {
            let plan = self.game.plan_road(PLAYER, from, to, level);
            self.road_plan = Some((key, plan));
        }
    }

    fn road_click(&mut self, level: u8) {
        let Some((cell, at, _)) = self.aim() else {
            return;
        };
        let Some((from, start)) = self.road_from else {
            if self.game.owner[cell as usize] == PLAYER {
                self.road_from = Some((cell, at));
            } else {
                self.say("Roads start on your own land", Tone::Bad);
            }
            return;
        };
        let road = Command::BuildRoad {
            from,
            to: cell,
            ends: [Some(start), Some(at)],
            level,
        };
        if self.send(road) {
            // Go on from here, so that a long road can take many clicks.
            self.road_from = Some((cell, at));
            self.road_plan = None;
        }
    }

    /// Game hours in a second at the speed that is set.
    pub fn rate(&self) -> f64 {
        let all = &self.game.content.rules.hours_per_second;
        let speed = if self.speed == 0 {
            self.last_speed
        } else {
            self.speed
        };
        all[speed.max(1) - 1] / 2f64.powi(self.slow as i32)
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
            } else if self.screen_open() {
                self.close_screens();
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
        if hit(Key::Minus) {
            self.slow = (self.slow + 1).min(3);
        }
        if hit(Key::Plus) || hit(Key::Equals) {
            self.slow = self.slow.saturating_sub(1);
        }
        let speeds = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5];
        for (i, k) in speeds.into_iter().enumerate() {
            if hit(k) {
                self.set_speed(i + 1);
            }
        }
        if self.tool != Tool::Land && hit(Key::L) {
            self.open_lab(!self.lab.open);
        }
        if self.tool != Tool::Land && hit(Key::I) {
            self.open_desk(!self.desk.open);
        }
        if self.tool != Tool::Land && hit(Key::O) {
            self.open_embassy(!self.embassy.open);
        }
        if self.tool != Tool::Land && hit(Key::Y) {
            self.open_office(!self.office.open);
        }
        if self.tool != Tool::Land && hit(Key::U) {
            self.open_command(!self.command.open);
        }
        if self.screen_open() {
            return;
        }
        if self.tool != Tool::Land {
            let port = self.game.content.building(Role::Port);
            for (k, tool) in [
                (Key::E, Tool::Expand),
                (Key::C, Tool::City),
                (Key::P, Tool::Build(port)),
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
        if self.selected == Some(Select::Units) && !self.picked.is_empty() {
            if hit(Key::H) {
                self.give(Order::Hold);
            }
            if hit(Key::G) {
                self.toggle_group();
            }
            if hit(Key::R) {
                self.switch_radar();
            }
            if hit(Key::F) {
                self.switch_fire();
            }
            if hit(Key::T) && self.can_strike() {
                self.tool = Tool::Strike;
            }
            if hit(Key::V)
                && (self.picked.iter()).any(|&id| {
                    let u = self.game.unit(id);
                    u.is_some_and(|u| self.game.kind_of(u).speed_kmh > 0.0)
                })
            {
                self.tool = Tool::Patrol;
            }
        }
        if hit(Key::B) {
            self.coverage ^= true;
        }
        if hit(Key::K) {
            self.toggle_weather();
        }
        if hit(Key::M) {
            self.camera.toggle();
        }
        if hit(Key::J) && self.tool != Tool::Land {
            self.toggle_planning();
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
        self.hover_at = under;
        self.plan_road();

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
                if ui.input(|i| i.modifiers.shift) && self.tool == Tool::Select {
                    self.lasso = Some((from, from));
                } else {
                    self.grab_route(from);
                }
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
        } else if let Some((_, end)) = &mut self.lasso {
            *end = at.unwrap_or(*end);
        } else if let Some(m) = &mut self.moving_via {
            if let Some(cell) = self.hover {
                m.via[m.index] = cell;
            }
        } else if map.dragged() {
            self.camera.drag(map.drag_delta());
        }
        if map.drag_stopped() || map.clicked() {
            if let Some((a, b)) = self.lasso.take() {
                let r = egui::Rect::from_two_pos(a, b);
                let inside = self.markers.iter().filter(|m| m.own && r.contains(m.at));
                let ids: Vec<u32> = inside.flat_map(|m| m.ids.clone()).collect();
                self.pick_units(&ids, false);
                return;
            }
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
                Tool::Select if self.selected == Some(Select::Units) => {
                    if let Some(p) = at {
                        self.order_at(p);
                    }
                }
                Tool::Select => self.selected = None,
                Tool::Road(_) if self.road_from.is_some() => self.road_from = None,
                _ => self.tool = Tool::Select,
            }
        }
        if map.clicked()
            && let Some(p) = at
        {
            let add = ui.input(|i| i.modifiers.shift);
            self.click(p, add);
        }
    }

    fn click(&mut self, p: Pos2, add: bool) {
        match (self.tool, self.hover) {
            (Tool::Land, Some(cell)) => self.land(cell),
            (Tool::Expand, Some(target)) => {
                let budget = self.budget();
                self.send(Command::Expand { target, budget });
            }
            (Tool::City, Some(cell)) => {
                if self.send(Command::FoundCity {
                    cell,
                    at: self.hover_at,
                }) {
                    self.tool = Tool::Select;
                    if !self.planning {
                        self.selected = Some(Select::City(self.game.cities.len() as u32 - 1));
                    }
                }
            }
            (Tool::Road(level), Some(_)) => self.road_click(level),
            (Tool::Build(kind), Some(_)) => match self.build_at(kind) {
                Ok((command, _, city)) => {
                    if self.send(command) {
                        // With Shift you go on placing the same thing.
                        if add {
                            return;
                        }
                        self.tool = Tool::Select;
                        self.selected = Some(Select::City(city));
                        self.bar_for = self.selected;
                        self.bar = Bar::Build;
                    }
                }
                Err(e) => self.say(&e, Tone::Bad),
            },
            (Tool::Strike, Some(cell)) => {
                if self.give(Order::Strike(cell)) {
                    self.tool = Tool::Select;
                }
            }
            (Tool::Attack, Some(cell)) => {
                let foe = self.marker_at(p).filter(|m| !m.1).map(|m| m.0);
                let order = foe.map_or(Order::Strike(cell), Order::Attack);
                if self.give(order) {
                    self.tool = Tool::Select;
                }
            }
            (Tool::Escort, Some(_)) => match self.charge_at(p) {
                Some(id) => {
                    if self.give(Order::Escort(id)) {
                        self.tool = Tool::Select;
                    }
                }
                None => self.say("Click one of your own units", Tone::Bad),
            },
            (Tool::Refuel, Some(cell)) => {
                if self.place_refuel(cell) {
                    self.tool = Tool::Select;
                }
            }
            (Tool::Patrol, Some(cell)) => {
                if self.give(Order::Patrol(cell)) {
                    self.tool = Tool::Select;
                }
            }
            (Tool::Place { .. } | Tool::Defend(_), Some(_)) => {
                let Some((cell, at, _)) = self.aim() else {
                    return;
                };
                let (city, kind) = match self.tool {
                    Tool::Place { city, kind } => (Ok(city), kind),
                    Tool::Defend(kind) => (self.defender(kind, cell), kind),
                    _ => return,
                };
                match city {
                    Ok(city) => {
                        let raise = Command::Raise {
                            city,
                            kind,
                            cell: Some(cell),
                            at: Some(at),
                            full: false,
                        };
                        if self.send(raise) && !add {
                            self.tool = Tool::Select;
                        }
                    }
                    Err(e) => self.say(&e, Tone::Bad),
                }
            }
            _ => self.pick(p, add),
        }
    }

    /// What building at the pointer would do: a new structure there, or one more
    /// size level for the one that is there. Also gives the city it belongs to.
    pub fn build_at(&self, kind: usize) -> Result<(Command, String, u32), String> {
        let (cell, at, on) = self.aim().ok_or("Point at the map")?;
        let k = &self.game.content.buildings[kind];
        let name = k.name.to_lowercase();
        let outpost = k.role == Role::Outpost;
        let city = if outpost {
            self.game.keeper(PLAYER, cell).ok_or("Found a city first")?
        } else {
            self.game.province[cell as usize]
        };
        let c = self.game.cities.get(city as usize);
        let c = c.filter(|c| c.owner == PLAYER);
        let c = c.ok_or("Choose a place in one of your provinces")?;
        let here = if outpost {
            let mine = |c: &&dl_sim::game::City| c.owner == PLAYER;
            let mut all = self
                .game
                .cities
                .iter()
                .filter(mine)
                .flat_map(|c| &c.buildings);
            let same = all.find(|b| b.kind == kind && b.cell == cell);
            same.and_then(|b| self.game.find_building(b.id))
        } else {
            let slot = c.buildings.iter().position(|b| b.kind == kind);
            slot.map(|s| (city, s))
        };
        if let Some((city, slot)) = here {
            let c = &self.game.cities[city as usize];
            let b = &c.buildings[slot];
            if b.size == 0 || b.doing(Upgrade::Size).is_some() {
                return Err(format!("{}'s {name} is already growing", c.name));
            }
            if b.size >= k.max_level {
                return Err(format!("{}'s {name} is as big as it gets", c.name));
            }
            let (cost, _) = self.game.upgrade_cost(kind, b.size + 1, Upgrade::Size);
            let text = format!(
                "Enlarge {}'s {name} to size {} for {}",
                c.name,
                b.size + 1,
                money(cost)
            );
            let upgrade = Upgrade::Size;
            let command = Command::Upgrade {
                city,
                slot,
                upgrade,
            };
            return Ok((command, text, city));
        }
        // On an inland city the game finds the nearest harbour by itself.
        let find = on && k.water > 0;
        let cell = (!find).then_some(cell);
        self.game.building_site(PLAYER, city, kind, cell)?;
        let (cost, _) = self.game.upgrade_cost(kind, 1, Upgrade::Size);
        let how = if on && !find { "Attach" } else { "Build" };
        let text = format!(
            "{how} {} for {}, run from {}",
            dl_sim::economy::a(&name),
            money(cost),
            c.name
        );
        let command = Command::Build {
            city,
            kind,
            cell,
            at: (!find).then_some(at),
        };
        Ok((command, text, city))
    }

    pub fn land(&mut self, cell: u32) {
        if self.send(Command::Start { cell }) {
            self.tool = Tool::Select;
            self.suggested = None;
            self.go_to(cell, 20.0);
            self.set_speed(1);
        }
    }

    /// Selects what is under a screen position: units first, then the rest.
    fn pick(&mut self, p: Pos2, add: bool) {
        let marker = self
            .markers
            .iter()
            .rev()
            .filter(|m| m.at.distance(p) < 13.0);
        let marker = marker.min_by(|a, b| a.at.distance(p).total_cmp(&b.at.distance(p)));
        if let Some(m) = marker {
            if !m.own {
                self.selected = Some(Select::Contact(m.ids[0]));
                return;
            }
            // The first click takes the whole group, the next one the unit.
            let ids = m.ids.clone();
            let group = self.game.unit(ids[0]).and_then(|u| u.group);
            let mut all = ids.clone();
            if let Some(g) = group.filter(|_| ids.iter().any(|i| !self.picked.contains(i))) {
                let same = self.game.units.iter().filter(|u| u.group == Some(g));
                all.extend(same.map(|u| u.id).filter(|id| !ids.contains(id)));
            }
            self.pick_units(&all, add);
            return;
        }
        let chip = self.chips.iter().find(|c| c.0.distance(p) <= c.1);
        if let Some(&(_, _, city, slot)) = chip {
            let b = &self.game.cities[city as usize].buildings[slot];
            let outpost = self.game.content.buildings[b.kind].role == Role::Outpost;
            if outpost {
                self.selected = Some(Select::Site(b.id));
            } else {
                self.open_base(city, b.kind);
            }
            return;
        }
        let near = |t: &&(Pos2, f32, Select)| t.0.distance(p) <= t.1;
        let closest = self
            .targets
            .iter()
            .filter(near)
            .min_by(|a, b| a.0.distance(p).total_cmp(&b.0.distance(p)));
        let line = || {
            self.lane_near(p).map(|(id, _)| match self.game.lane(id) {
                Some(_) => Select::Lane(id),
                None => Select::Track(id),
            })
        };
        // Open land selects its province, and a second click lets go of it.
        let province = || {
            let cell = self.hover?;
            let seat = self.game.seat_of(cell).map(Select::Province);
            let mine = self.game.owner[cell as usize] == PLAYER;
            seat.filter(|s| mine && self.selected != Some(*s))
        };
        self.selected = closest.map(|t| t.2).or_else(line).or_else(province);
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
        let command = self.as_plan(command);
        let planned = matches!(command, Command::AddPlan { .. });
        match self.game.apply(PLAYER, command) {
            Ok(()) => {
                let last = self.game.nations[PLAYER as usize].queue.last();
                if let Some(p) = last.filter(|_| planned) {
                    let text = format!("Planned: {}", p.text);
                    self.say(&text, Tone::Good);
                }
                true
            }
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
        let money = self.game.nations[PLAYER as usize].money.max(0.0);
        // A plan can cost more than there is now.
        let most = if self.planning {
            money.max(3000.0)
        } else {
            money
        };
        most * self.budget_share as f64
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
    /// Works out which land the player's plans will claim.
    fn look_ahead(&mut self) {
        let g = &self.game;
        let claims = g.nations[PLAYER as usize].queue.iter();
        let claims = claims.filter_map(|p| match p.command {
            Command::Expand { target, budget } if self.show_plans => Some((p.id, target, budget)),
            _ => None,
        });
        let claims: Vec<(u32, u32, f64)> = claims.collect();
        let key = claims.iter().fold(g.land_version as u64 + 1, |h, c| {
            h.wrapping_mul(1_000_003).wrapping_add(c.0 as u64 + 1)
        });
        if key == self.ahead.0 {
            return;
        }
        let mut land: Vec<u32> = Vec::new();
        for (_, target, budget) in claims {
            if let Ok(plan) = g.plan_expansion(PLAYER, target, budget) {
                land.extend(plan.cells);
            }
        }
        land.sort_unstable();
        land.dedup();
        self.ahead = (key, land);
    }

    fn upload(&mut self, gl: &glow::Context) {
        self.refresh_plan();
        self.look_ahead();
        let marked: &[u32] = match (&self.plan, self.painting.is_empty()) {
            (_, false) => &self.painting,
            (Some((_, Ok(plan))), _) => &plan.cells,
            _ => &self.ahead.1,
        };
        let mark = marked.iter().fold(marked.len() as u64, |h, c| {
            h.wrapping_mul(1_000_003).wrapping_add(*c as u64)
        });
        let chosen = match self.selected {
            Some(Select::Province(p)) => Some(p),
            _ => None,
        };
        let mark = mark.wrapping_add(chosen.map_or(0, |c| (c as u64 + 1) << 40));
        // Snow comes and goes slowly.
        let season = self.game.day() / 4;
        let mark = mark.wrapping_add(season.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let now = (self.game.land_version, mark, self.fog_version);
        if now != self.uploaded {
            self.uploaded = now;
            let cities = &self.game.cities;
            let seat = |p: &u32| cities.get(*p as usize).map_or(dl_sim::NONE, |c| c.seat);
            let seats: Vec<u32> = self.game.province.iter().map(seat).collect();
            if season != self.snow.0 || self.snow.1.is_empty() {
                let all = 0..self.game.owner.len() as u32;
                let snow = all.map(|c| (self.game.snow(c) * 31.0) as u8);
                self.snow = (season, snow.collect());
            }
            let land = Land {
                owner: &self.game.owner,
                province: &seats,
                marked,
                seen: &self.seen,
                chosen,
                snow: &self.snow.1,
            };
            self.map.set_land(gl, &land);
        }
        // The terrain never changes, the charts do every day.
        let day = match self.chart {
            Chart::Ground => 0,
            _ => self.game.day(),
        };
        if (self.chart, day) != self.charted {
            self.charted = (self.chart, day);
            self.map.set_ground(gl, &self.chart_colors());
        }
    }

    /// Closing the panel also puts the usual map back.
    pub fn toggle_weather(&mut self) {
        self.weather_open ^= true;
        if !self.weather_open {
            self.chart = Chart::Ground;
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
            at: None,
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
            Mode::Air => "Air route",
        }
    }
}
