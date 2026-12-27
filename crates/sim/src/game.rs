//! The state of a game, the commands that change it, and the clock.

use crate::content::{BuildingKind, Content, Mode, Rgb, Role, VehicleRole};
use crate::grid::NONE;
use crate::noise::Rng;
use crate::worldgen::World;
use serde::{Deserialize, Serialize};

pub const HOURS_PER_DAY: u64 = 24;
pub const DAYS_PER_YEAR: f64 = 365.0;
/// The nation a person plays in a single-player game.
pub const PLAYER: u8 = 0;
pub const NOBODY: u8 = 255;

#[derive(Serialize, Deserialize)]
pub struct Game {
    pub content: Content,
    pub world: World,
    /// Hours since the start.
    pub tick: u64,
    pub(crate) rng: Rng,
    pub nations: Vec<Nation>,
    /// Who owns each cell, or [`NOBODY`].
    pub owner: Vec<u8>,
    /// Which city's province each cell is in, or [`NONE`].
    pub province: Vec<u32>,
    /// Cells a player painted by hand. Automatic borders leave them alone.
    pub painted: Vec<bool>,
    pub cities: Vec<City>,
    pub lanes: Vec<Lane>,
    pub vehicles: Vec<Vehicle>,
    pub fronts: Vec<Front>,
    pub events: Vec<Event>,
    pub(crate) next_id: u32,
    /// Goes up when `owner` or `province` changes, so the map can be redrawn.
    #[serde(skip)]
    pub land_version: u32,
    /// Payments since the interface last took them, to show on the map.
    #[serde(skip)]
    pub payments: Vec<Payment>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Nation {
    pub name: String,
    pub color: Rgb,
    pub ai: bool,
    pub started: bool,
    pub money: f64,
    pub cells: u32,
    pub this_month: Ledger,
    pub last_month: Ledger,
    /// Build roads between cities without being asked.
    pub auto_roads: bool,
    pub(crate) borders_stale: bool,
}

/// Where money came from and went, in a month.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub struct Ledger {
    pub taxes: f64,
    pub trade: f64,
    pub tariffs: f64,
    pub upkeep: f64,
    pub security: f64,
    pub building: f64,
    pub expansion: f64,
}

impl Ledger {
    /// The regular result, without one-off spending.
    pub fn running(&self) -> f64 {
        self.taxes + self.trade + self.tariffs + self.upkeep + self.security
    }
    pub fn total(&self) -> f64 {
        self.running() + self.building + self.expansion
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct City {
    pub name: String,
    pub owner: u8,
    pub cell: u32,
    /// Thousands of people.
    pub population: f64,
    /// All of these are 0 to 1.
    pub tax: f64,
    pub security: f64,
    pub happiness: f64,
    pub crime: f64,
    pub food_met: f64,
    pub comfort_met: f64,
    /// Tax and security look after themselves.
    pub auto: bool,
    /// The first is always the city centre.
    pub buildings: Vec<Building>,
    // One entry per good:
    pub stock: Vec<f64>,
    /// On the way here.
    pub incoming: Vec<f64>,
    /// The stock at which a good has about its base price.
    pub target: Vec<f64>,
    pub made: Vec<f64>,
    pub used: Vec<f64>,
    /// What the province yields per day when fully worked.
    pub yields: Vec<f64>,
    pub cells: u32,
}

impl City {
    pub fn building(&self, kind: usize) -> Option<&Building> {
        self.buildings.iter().find(|b| b.kind == kind)
    }
    /// The finished port, if there is one.
    pub fn port<'a>(&'a self, c: &Content) -> Option<&'a Building> {
        self.building(c.building(Role::Port)).filter(|b| b.size > 0)
    }
    fn sum(&self, c: &Content, f: impl Fn(&BuildingKind) -> f64) -> f64 {
        let of = |b: &Building| f(&c.buildings[b.kind]) * b.size as f64;
        self.buildings.iter().map(of).sum()
    }
    pub fn housing(&self, c: &Content) -> f64 {
        self.sum(c, |k| k.housing)
    }
    pub fn storage(&self, c: &Content) -> f64 {
        self.sum(c, |k| k.storage)
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Building {
    pub kind: usize,
    pub cell: u32,
    /// 0 until first built.
    pub size: u8,
    pub facilities: u8,
    pub work: Option<Work>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Work {
    pub upgrade: Upgrade,
    pub days: f64,
    pub done: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Upgrade {
    Size,
    Facilities,
}

/// A trade route between two cities, by sea or road.
#[derive(Clone, Serialize, Deserialize)]
pub struct Lane {
    pub id: u32,
    pub mode: Mode,
    pub a: u32,
    pub b: u32,
    pub path: Vec<u32>,
    /// Places the player wants the route to pass through.
    pub via: Vec<u32>,
    /// Vehicles only use open routes.
    pub open: bool,
    /// 0 to 1. Sea routes are always finished.
    pub built: f64,
}

impl Lane {
    pub fn usable(&self) -> bool {
        self.open && self.built >= 1.0
    }
    pub fn other(&self, city: u32) -> Option<u32> {
        if self.a == city {
            Some(self.b)
        } else if self.b == city {
            Some(self.a)
        } else {
            None
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Vehicle {
    pub id: u32,
    pub kind: usize,
    pub owner: u8,
    pub home: u32,
    pub place: Place,
    pub cargo: Option<Cargo>,
    pub settlers: Option<Settlers>,
    /// Lifetime trading profit.
    pub earned: f64,
}

#[derive(Clone, Serialize, Deserialize)]
pub enum Place {
    Docked {
        city: u32,
        until: u64,
    },
    Moving {
        path: Vec<u32>,
        /// Distance along the path, in cells.
        at: f64,
        to: u32,
    },
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Cargo {
    pub good: usize,
    pub amount: f64,
    pub paid: f64,
}

/// An expansion on its way overseas.
#[derive(Clone, Serialize, Deserialize)]
pub struct Settlers {
    pub landing: u32,
    pub target: u32,
    pub budget: f64,
}

/// An expansion in progress.
#[derive(Clone, Serialize, Deserialize)]
pub struct Front {
    pub nation: u8,
    /// Still to claim, last one first.
    pub cells: Vec<u32>,
    pub budget: f64,
    /// The first cell of a landing may be claimed without a border next to it.
    pub landing: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Event {
    pub tick: u64,
    pub nation: u8,
    pub tone: Tone,
    pub text: String,
    pub cell: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tone {
    Info,
    Good,
    Bad,
}

pub struct Payment {
    pub nation: u8,
    pub cell: u32,
    pub amount: f64,
}

/// Everything a player or an AI can do.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Command {
    Start {
        cell: u32,
    },
    Expand {
        target: u32,
        budget: f64,
    },
    FoundCity {
        cell: u32,
    },
    /// Without a cell, a good place is chosen.
    Build {
        city: u32,
        kind: usize,
        cell: Option<u32>,
    },
    Upgrade {
        city: u32,
        slot: usize,
        upgrade: Upgrade,
    },
    SetTax {
        city: u32,
        tax: f64,
    },
    SetSecurity {
        city: u32,
        security: f64,
    },
    SetAuto {
        city: u32,
        auto: bool,
    },
    RenameCity {
        city: u32,
        name: String,
    },
    /// Moves cells into a city's province.
    Paint {
        city: u32,
        cells: Vec<u32>,
    },
    /// Gives a province back its automatic borders.
    ResetProvince {
        city: u32,
    },
    RouteVia {
        lane: u32,
        via: Vec<u32>,
    },
    OpenRoute {
        lane: u32,
        open: bool,
    },
    AutoRoads {
        on: bool,
    },
}

pub type Done = Result<(), String>;

impl Game {
    /// A new game in which nobody has land yet. Nation 0 is the player.
    pub fn new(content: Content, world: World, seed: u64, rivals: usize) -> Self {
        let n = world.grid.len();
        let nation = |name: &str, color, ai| Nation {
            name: name.to_owned(),
            color,
            ai,
            started: false,
            money: content.rules.start_money,
            cells: 0,
            this_month: Ledger::default(),
            last_month: Ledger::default(),
            auto_roads: true,
            borders_stale: false,
        };
        let mut nations = vec![nation("Your nation", content.names.player_color, false)];
        for r in content.names.nations.iter().take(rivals.min(200)) {
            nations.push(nation(&r.name, r.color, true));
        }
        Self {
            world,
            tick: 0,
            rng: Rng::new(seed ^ 0xd077ed),
            nations,
            owner: vec![NOBODY; n],
            province: vec![NONE; n],
            painted: vec![false; n],
            cities: Vec::new(),
            lanes: Vec::new(),
            vehicles: Vec::new(),
            fronts: Vec::new(),
            events: Vec::new(),
            next_id: 1,
            land_version: 1,
            payments: Vec::new(),
            content,
        }
    }

    pub fn day(&self) -> u64 {
        self.tick / HOURS_PER_DAY
    }

    pub fn apply(&mut self, nation: u8, command: Command) -> Done {
        if nation as usize >= self.nations.len() {
            return Err("No such nation".into());
        }
        if !matches!(command, Command::Start { .. }) && !self.nations[nation as usize].started {
            return Err("Choose a landing site first".into());
        }
        match command {
            Command::Start { cell } => self.start(nation, cell),
            Command::Expand { target, budget } => self.expand(nation, target, budget),
            Command::FoundCity { cell } => self.found_city(nation, cell),
            Command::Build { city, kind, cell } => self.build(nation, city, kind, cell),
            Command::Upgrade {
                city,
                slot,
                upgrade,
            } => self.upgrade(nation, city, slot, upgrade),
            Command::SetTax { city, tax } => {
                let c = self.own_city(nation, city)?;
                c.tax = share(tax)?.min(0.6);
                c.auto = false;
                Ok(())
            }
            Command::SetSecurity { city, security } => {
                let c = self.own_city(nation, city)?;
                c.security = share(security)?;
                c.auto = false;
                Ok(())
            }
            Command::SetAuto { city, auto } => {
                self.own_city(nation, city)?.auto = auto;
                Ok(())
            }
            Command::RenameCity { city, name } => {
                let name: String = name.trim().chars().take(24).collect();
                if name.is_empty() {
                    return Err("A city needs a name".into());
                }
                self.own_city(nation, city)?.name = name;
                Ok(())
            }
            Command::Paint { city, cells } => self.paint(nation, city, &cells),
            Command::ResetProvince { city } => self.reset_province(nation, city),
            Command::RouteVia { lane, via } => self.route_via(nation, lane, via),
            Command::OpenRoute { lane, open } => {
                let i = self.own_lane(nation, lane)?;
                self.lanes[i].open = open;
                Ok(())
            }
            Command::AutoRoads { on } => {
                self.nations[nation as usize].auto_roads = on;
                Ok(())
            }
        }
    }

    /// One hour passes.
    pub fn step(&mut self) {
        self.tick += 1;
        self.advance_fronts();
        self.move_vehicles();
        if self.tick.is_multiple_of(HOURS_PER_DAY) {
            self.refresh_borders();
            self.advance_building();
            self.run_cities();
            self.think();
            if self.day().is_multiple_of(5) {
                self.connect_roads();
            }
            if self.day().is_multiple_of(30) {
                for n in &mut self.nations {
                    n.last_month = std::mem::take(&mut n.this_month);
                }
            }
        }
    }

    pub(crate) fn own_city(&mut self, nation: u8, city: u32) -> Result<&mut City, String> {
        self.cities
            .get_mut(city as usize)
            .filter(|c| c.owner == nation)
            .ok_or_else(|| "That is not your city".into())
    }

    pub fn lane(&self, id: u32) -> Option<&Lane> {
        self.lanes.iter().find(|l| l.id == id)
    }

    /// A route is yours if either end is.
    pub(crate) fn own_lane(&self, nation: u8, id: u32) -> Result<usize, String> {
        let mine = |c: u32| self.cities[c as usize].owner == nation;
        self.lanes
            .iter()
            .position(|l| l.id == id && (mine(l.a) || mine(l.b)))
            .ok_or_else(|| "That is not your route".into())
    }

    pub(crate) fn valid(&self, cell: u32) -> Done {
        if (cell as usize) < self.owner.len() {
            Ok(())
        } else {
            Err("That is off the map".into())
        }
    }

    /// Takes money for something new, or says that there isn't enough.
    pub(crate) fn pay(&mut self, nation: u8, cost: f64) -> Done {
        let n = &mut self.nations[nation as usize];
        if n.money < cost {
            return Err(format!("You need ${cost:.0} and have ${:.0}", n.money));
        }
        n.money -= cost;
        Ok(())
    }

    pub(crate) fn tell(&mut self, nation: u8, tone: Tone, cell: u32, text: String) {
        self.events.push(Event {
            tick: self.tick,
            nation,
            tone,
            text,
            cell,
        });
        if self.events.len() > 200 {
            self.events.drain(..50);
        }
    }

    pub(crate) fn new_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    /// The vehicle type that carries settlers, if the content has one.
    pub fn settler_kind(&self) -> Option<usize> {
        let v = &self.content.vehicles;
        v.iter()
            .position(|v| v.role == VehicleRole::Settler && v.mode == Mode::Sea)
    }
}

fn share(v: f64) -> Result<f64, String> {
    if v.is_finite() {
        Ok(v.clamp(0.0, 1.0))
    } else {
        Err("That is not a number".into())
    }
}
