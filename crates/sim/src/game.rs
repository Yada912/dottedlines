//! The state of a game, the commands that change it, and the clock.

use crate::air::RefuelPoint;
use crate::combat::{Missile, Shot};
use crate::content::{BuildingKind, Content, Level, Mode, Rgb, Role, VehicleRole};
use crate::diplomacy::{Offer, Side, Signed, Treaty};
use crate::division::{Division, Preset};
use crate::firms::{Asset, Firm};
use crate::grid::NONE;
use crate::names::Identity;
use crate::noise::Rng;
use crate::plans::{Planned, When};
use crate::policy::{Agenda, Policy};
use crate::province::Plan;
use crate::sense::Contact;
use crate::spies::{Agency, Mark};
use crate::staff::Area;
use crate::support::{Fund, Support};
use crate::tech::{First, Model, Science};
use crate::units::{Behaviour, Job, Order, STEPS_PER_HOUR, Unit};
use crate::war::War;
use crate::weather::Sky;
use crate::worldgen::World;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const HOURS_PER_DAY: u64 = 24;
pub const DAYS_PER_YEAR: f64 = 365.0;
/// The nation a person plays in a single-player game.
pub const PLAYER: u8 = 0;
pub const NOBODY: u8 = 255;

#[derive(Serialize, Deserialize)]
pub struct Game {
    pub content: Content,
    pub world: World,
    /// The calendar year of the first day.
    pub start_year: u32,
    /// How many storms have had a name.
    pub storms: u32,
    /// Multiplies the price of research.
    pub tech_price: f64,
    /// Every kind of unit with the parts somebody uses.
    pub models: Vec<Model>,
    /// The weapons of the models. The first ones are the plain weapons.
    pub arms: Vec<crate::content::Weapon>,
    /// Hours since the start.
    pub tick: u64,
    /// Steps of ten minutes since the start.
    pub step: u64,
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
    /// Roads that don't link two cities.
    pub tracks: Vec<Track>,
    pub points: Vec<RefuelPoint>,
    pub vehicles: Vec<Vehicle>,
    pub firms: Vec<Firm>,
    pub fronts: Vec<Front>,
    pub events: Vec<Event>,
    /// Sorted by id.
    pub units: Vec<Unit>,
    pub jobs: Vec<Job>,
    pub divisions: Vec<Division>,
    pub missiles: Vec<Missile>,
    /// What each nation knows about foreign units.
    pub contacts: Vec<Vec<Contact>>,
    pub wars: Vec<War>,
    pub skies: Vec<Sky>,
    /// What each nation thinks of each other one, row by row.
    pub(crate) trust: Vec<f64>,
    /// How each one deals with each other one, the same way.
    pub(crate) sides: Vec<Side>,
    pub signed: Vec<Signed>,
    pub offers: Vec<Offer>,
    pub(crate) next_id: u32,
    /// Goes up when `owner` or `province` changes, so the map can be redrawn.
    #[serde(skip)]
    pub land_version: u32,
    /// Payments since the interface last took them, to show on the map.
    #[serde(skip)]
    pub payments: Vec<Payment>,
    /// Cities that joined another, for the interface to follow. See `renumber`.
    #[serde(skip)]
    pub moved_cities: Vec<(u32, u32)>,
    /// Shots and explosions since the interface last took them.
    #[serde(skip)]
    pub shots: Vec<Shot>,
    /// Every jammer that is on: owner, place and reach in km.
    #[serde(skip)]
    pub jammers: Vec<(u8, Vec3, f32)>,
    #[serde(skip)]
    pub(crate) road_map: Vec<u8>,
    /// Whether ice covers each cell today.
    #[serde(skip)]
    pub(crate) frozen: Vec<bool>,
    /// Ways through the ice, and the step at which they close again.
    pub channels: std::collections::BTreeMap<u32, u64>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Nation {
    pub name: String,
    pub color: Rgb,
    pub ai: bool,
    /// Index in the difficulty levels.
    pub level: usize,
    pub culture: String,
    pub root: String,
    pub science: Science,
    pub agency: Agency,
    pub presets: Vec<Preset>,
    pub started: bool,
    /// Lost its last city in a war.
    pub fallen: bool,
    /// Units raised so far of each class, for their names.
    pub(crate) raised: Vec<u32>,
    pub kills: u32,
    pub losses: u32,
    pub intercepted: u32,
    pub money: f64,
    pub cells: u32,
    pub this_month: Ledger,
    pub last_month: Ledger,
    /// Build roads between cities without being asked.
    pub auto_roads: bool,
    /// The share of their profit that companies pay.
    pub firm_tax: f64,
    /// The national rates, one per entry in `[[levy]]`.
    pub levies: Vec<f64>,
    /// All cities pay the same tax on wages, instead of finding their own.
    pub one_rate: bool,
    /// 0 to 1. Falls when the state takes what is theirs.
    pub firm_trust: f64,
    /// What the state does for companies.
    pub support: Support,
    pub policy: Policy,
    pub agenda: Agenda,
    /// Areas of operations, the home area first, and whether provinces are
    /// sorted into them by themselves.
    pub areas: Vec<Area>,
    pub auto_areas: bool,
    /// What it has decided on, in order, and how many of them collect money
    /// side by side.
    pub queue: Vec<Planned>,
    pub at_once: u32,
    /// The city it is run from, and where that moves to, with the days left.
    pub capital: u32,
    pub moving: Option<(u32, u32)>,
    pub(crate) borders_stale: bool,
}

/// Where money came from and went, in a month.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub struct Ledger {
    pub taxes: f64,
    pub trade: f64,
    /// What airliners earn.
    pub flights: f64,
    /// Sales of the state's own mines and factories.
    pub works: f64,
    /// Tax and rent from companies.
    pub firms: f64,
    pub tariffs: f64,
    pub upkeep: f64,
    pub security: f64,
    pub military: f64,
    pub research: f64,
    /// Networks, operations and training of spies.
    pub spies: f64,
    /// Grants, loans and gifts to companies.
    pub support: f64,
    pub building: f64,
    pub expansion: f64,
}

impl Ledger {
    /// The regular result, without one-off spending.
    pub fn running(&self) -> f64 {
        self.taxes
            + self.trade
            + self.flights
            + self.works
            + self.firms
            + self.tariffs
            + self.upkeep
            + self.security
            + self.military
            + self.research
            + self.spies
            + self.support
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
    /// The exact place inside the cell.
    pub pos: Vec3,
    /// Thousands of people.
    pub population: f64,
    /// All of these are 0 to 1.
    pub tax: f64,
    pub security: f64,
    pub happiness: f64,
    pub crime: f64,
    /// Share of its work that attacks have stopped. Heals day by day.
    pub damage: f64,
    /// What factories here and nearby add to its building speed.
    pub support: f64,
    /// How well roads and rails connect it, 0 to 1, and whether it lies on a
    /// loop of them.
    pub linked: f64,
    pub looped: bool,
    /// How well the nation governs it, 0 to 1.
    pub ruled: f64,
    pub food_met: f64,
    pub comfort_met: f64,
    /// What people here can buy, where 1 is usual.
    pub power: f64,
    /// Money in goods that comes and goes, and people who fly in, per day.
    pub turnover: f64,
    pub visitors: f64,
    /// Travellers at the airport.
    pub waiting: f64,
    /// Tax and security look after themselves.
    pub auto: bool,
    /// The share of the national rates people here pay, where 1 is all.
    pub local: f64,
    /// What they pay by it, one per entry in `[[levy]]`.
    pub dues: Vec<f64>,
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
    /// Its harbour is near sea ice, and has icebreakers.
    pub icy: bool,
    /// The city that heads the province this one is in, often itself.
    pub seat: u32,
    /// The next three only count for a seat.
    pub plan: Plan,
    /// This month, by the plan. Below zero for savings.
    pub spent: f64,
    /// What the plan is up to, in words.
    pub doing: String,
    /// What the government spent here lately.
    pub given: f64,
}

impl City {
    /// Days of work done in a day, on buildings and units.
    pub fn work_speed(&self) -> f64 {
        (1.0 + self.support) * (1.0 - self.damage)
    }
    pub fn building(&self, kind: usize) -> Option<&Building> {
        // The state's own comes before a company's of the same kind.
        let mut all = self.buildings.iter().filter(|b| b.kind == kind);
        let first = all.next();
        match first {
            Some(b) if b.firm.is_some() => all.find(|b| b.firm.is_none()).or(first),
            _ => first,
        }
    }
    /// The finished port, if there is one.
    pub fn port<'a>(&'a self, c: &Content) -> Option<&'a Building> {
        self.building(c.building(Role::Port)).filter(|b| b.size > 0)
    }
    /// Where its ships can tie up: every finished building on the water.
    pub fn docks<'a>(&'a self, c: &'a Content) -> impl Iterator<Item = &'a Building> + 'a {
        let wet = |b: &&Building| b.size > 0 && c.buildings[b.kind].water > 0;
        self.buildings.iter().filter(wet)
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
    pub id: u32,
    pub kind: usize,
    pub cell: u32,
    /// The exact place inside the cell.
    pub pos: Vec3,
    /// 0 until first built.
    pub size: u8,
    pub facilities: u8,
    /// What is being done to it: at most one job for size and one for facilities.
    pub work: Vec<Work>,
    /// Days it stands still after sabotage.
    pub broken: f64,
    /// The company that runs it, on lease from the state or as its own.
    pub firm: Option<u32>,
    pub leased: bool,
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

/// Work on a better road. The old one stays in use.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Rise {
    pub to: u8,
    /// 0 to 1.
    pub done: f64,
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
    /// Which of the road levels it is, counted from 0.
    pub level: u8,
    /// Progress on the next level, 0 to 1.
    pub rise: Option<Rise>,
    /// How dangerous enemies make a sea route. It fades with time.
    pub danger: f32,
}

/// A road to somewhere that is not a city.
#[derive(Clone, Serialize, Deserialize)]
pub struct Track {
    pub id: u32,
    pub owner: u8,
    pub path: Vec<u32>,
    /// The exact points where it starts and ends.
    pub ends: [Vec3; 2],
    pub built: f64,
    pub level: u8,
    pub rise: Option<Rise>,
}

impl Building {
    /// The work on its size or its facilities.
    pub fn doing(&self, up: Upgrade) -> Option<&Work> {
        self.work.iter().find(|w| w.upgrade == up)
    }
    pub fn level(&self, up: Upgrade) -> u8 {
        match up {
            Upgrade::Size => self.size,
            Upgrade::Facilities => self.facilities,
        }
    }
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
    /// Passengers, and what their tickets bring in on arrival.
    pub people: f64,
    pub fares: f64,
    /// Lifetime trading profit.
    pub earned: f64,
    /// As for buildings.
    pub firm: Option<u32>,
    pub leased: bool,
    /// Bought by a company, beyond what its base brings.
    pub extra: bool,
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
    /// Puts another command in the queue instead of doing it now.
    AddPlan {
        command: Box<Command>,
        when: When,
    },
    ChangePlan {
        id: u32,
        when: When,
        paused: bool,
    },
    /// Moves a plan to another place in the queue, counted from 0.
    MovePlan {
        id: u32,
        to: usize,
    },
    DropPlan {
        id: u32,
    },
    StartPlan {
        id: u32,
    },
    /// How many plans collect money side by side.
    PlansAtOnce {
        count: u32,
    },
    Start {
        cell: u32,
    },
    Expand {
        target: u32,
        budget: f64,
    },
    /// `at` is the exact place inside the cell. Without it, the middle.
    FoundCity {
        cell: u32,
        at: Option<Vec3>,
    },
    /// Without a cell, a good place is chosen.
    Build {
        city: u32,
        kind: usize,
        cell: Option<u32>,
        at: Option<Vec3>,
    },
    /// Sells an outpost for part of its price.
    Remove {
        building: u32,
    },
    /// Between two cities this is a trade route, else a track for units.
    BuildRoad {
        from: u32,
        to: u32,
        ends: [Option<Vec3>; 2],
        level: u8,
    },
    /// Raises a road, by the id of its route or track, to a better level.
    UpgradeRoad {
        id: u32,
        to: u8,
    },
    RemoveRoad {
        id: u32,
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
    /// A step from `[[diplomacy.acts]]`. An offer they made is accepted by
    /// the same step.
    Diplomacy {
        nation: u8,
        act: usize,
    },
    /// Turns down all they have offered.
    Decline {
        nation: u8,
    },
    EndTreaty {
        nation: u8,
        treaty: Treaty,
    },
    MoveCapital {
        city: u32,
    },
    RenameUnit {
        unit: u32,
        name: String,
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
    /// What a province does by itself. Any of its cities will do.
    SetPlan {
        city: u32,
        plan: Plan,
    },
    /// Joins the province of `city` to the one `with` is in.
    ShareProvince {
        city: u32,
        with: u32,
    },
    /// Gives a city a province of its own again.
    SplitProvince {
        city: u32,
    },
    /// Makes one city part of another next to it.
    Merge {
        city: u32,
        into: u32,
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
    /// How the government runs the nation.
    SetPolicy {
        policy: Policy,
    },
    /// Hands the units based in a province to its defence.
    GuardProvince {
        city: u32,
    },
    /// A national rate. Setting the one on wages gives all cities that rate.
    SetLevy {
        levy: usize,
        rate: f64,
    },
    /// Whether all cities pay the same tax on wages.
    SetOneRate {
        on: bool,
    },
    /// The share of the national rates a city pays.
    SetLocalTax {
        city: u32,
        local: f64,
    },
    SetFirmTax {
        tax: f64,
    },
    /// Help for a trade: the state's share of prices and of the tax it forgoes.
    SetSupport {
        trade: usize,
        grant: f64,
        relief: f64,
    },
    SupportBudget {
        share: f64,
        auto: bool,
    },
    FundFirm {
        firm: u32,
        amount: f64,
        how: Fund,
    },
    /// Pays for a new company in a city.
    Charter {
        trade: usize,
        city: u32,
    },
    /// Buys something from a company, or takes it without paying. Ends a lease.
    TakeBack {
        asset: Asset,
        pay: bool,
    },
    /// Sells or leases something to the company that can pay best.
    /// Changes an area of operations, or makes one if its id is new.
    SetArea {
        area: Area,
    },
    DropArea {
        id: u32,
    },
    /// Sorts all provinces into areas by where they lie.
    SortAreas,
    /// Puts the province of a city into an area.
    AssignProvince {
        city: u32,
        area: u32,
    },
    /// Gives units to an area, or to the one of their base, under the high
    /// command.
    AssignUnits {
        units: Vec<u32>,
        area: Option<u32>,
    },
    Privatise {
        asset: Asset,
        lease: bool,
    },
    /// Raises a unit. `kind` is one of the nation's designs; the first ones are
    /// the kinds of units. The cell only matters for units that can't move.
    Raise {
        city: u32,
        kind: usize,
        cell: Option<u32>,
        at: Option<Vec3>,
        /// With the aircraft or troops it usually carries, at their price.
        full: bool,
    },
    CancelRaise {
        job: usize,
    },
    Order {
        units: Vec<u32>,
        order: Order,
        /// The exact place inside the order's cell.
        at: Option<Vec3>,
    },
    Behave {
        units: Vec<u32>,
        plan: Behaviour,
    },
    /// Pays for the next training tier.
    Drill {
        units: Vec<u32>,
    },
    Group {
        units: Vec<u32>,
        on: bool,
    },
    /// A place where tankers wait for as long as it stands.
    PlaceRefuel {
        cell: u32,
        at: Option<Vec3>,
    },
    RemoveRefuel {
        id: u32,
    },
    /// Puts a technology in the queue, or first in it.
    Research {
        tech: usize,
        now: bool,
    },
    DropResearch {
        tech: usize,
    },
    /// What science and new parts do by themselves.
    SetScience {
        auto: bool,
        refit: bool,
        first: First,
    },
    /// Changes one of the nation's own designs, or adds one after the last.
    SaveDesign {
        at: usize,
        name: String,
        kind: usize,
        picks: BTreeMap<String, Option<usize>>,
    },
    DropDesign {
        at: usize,
    },
    SavePreset {
        at: usize,
        preset: Preset,
    },
    DropPreset {
        at: usize,
    },
    RaiseDivision {
        city: u32,
        preset: usize,
    },
    /// Makes one division of units that are already there.
    FormDivision {
        units: Vec<u32>,
    },
    /// Money for spies in another nation, 0 to 3.
    FundNetwork {
        nation: u8,
        funding: u8,
    },
    /// The next level of the agency, or of the guard against others.
    TrainAgency {
        guard: bool,
    },
    Operate {
        kind: usize,
        nation: u8,
        mark: Mark,
    },
    CallOff {
        id: u32,
    },
    NameDivision {
        id: u32,
        name: String,
    },
    /// New parts for these units, before their turn.
    Refit {
        units: Vec<u32>,
    },
    Disband {
        units: Vec<u32>,
    },
    DeclareWar {
        nation: u8,
    },
    /// Offers peace or accepts an offer.
    OfferPeace {
        nation: u8,
    },
}

pub type Done = Result<(), String>;

impl Game {
    /// A new game in which nobody has land yet. Nation 0 is the player.
    pub fn new(content: Content, world: World, seed: u64, rivals: usize) -> Self {
        let mut who = content.names.rivals(seed, rivals + 1);
        let mut player = who.remove(0);
        player.color = content.names.player_color;
        Self::with(content, world, seed, player, &who)
    }

    /// A new game with chosen nations.
    pub fn with(
        content: Content,
        world: World,
        seed: u64,
        player: Identity,
        rivals: &[Identity],
    ) -> Self {
        let n = world.grid.len();
        let nation = |who: &Identity, ai: bool| Nation {
            name: who.name.clone(),
            color: who.color,
            ai,
            level: who.level,
            culture: who.culture.clone(),
            root: who.root.clone(),
            science: Science::new(&content),
            agency: Agency::default(),
            presets: content.presets.clone(),
            started: false,
            fallen: false,
            raised: Vec::new(),
            kills: 0,
            losses: 0,
            intercepted: 0,
            money: content.rules.start_money
                * if ai {
                    content.rules.ai.levels[who.level].start_money
                } else {
                    1.0
                },
            cells: 0,
            this_month: Ledger::default(),
            last_month: Ledger::default(),
            auto_roads: true,
            firm_tax: {
                let mut all = content.rules.levy.iter();
                all.find(|l| l.on == crate::taxes::Base::Profit)
                    .map_or(0.0, |l| l.rate)
            },
            levies: content.rules.levy.iter().map(|l| l.rate).collect(),
            one_rate: false,
            support: Support {
                budget: content.rules.support.budget,
                auto: true,
                ..Default::default()
            },
            firm_trust: 1.0,
            policy: Policy::default(),
            agenda: Agenda::default(),
            areas: crate::staff::first_areas(),
            auto_areas: true,
            queue: Vec::new(),
            at_once: content.rules.plans.at_once,
            capital: NONE,
            moving: None,
            borders_stale: false,
        };
        let mut nations = vec![nation(&player, false)];
        nations.extend(rivals.iter().take(200).map(|r| nation(r, true)));
        let mut game = Self {
            start_year: content.rules.tech.start_year,
            storms: 0,
            tech_price: 1.0,
            models: Vec::new(),
            arms: content.weapons.clone(),
            contacts: vec![Vec::new(); nations.len()],
            units: Vec::new(),
            jobs: Vec::new(),
            divisions: Vec::new(),
            missiles: Vec::new(),
            wars: Vec::new(),
            shots: Vec::new(),
            jammers: Vec::new(),
            road_map: vec![0; n],
            frozen: vec![false; n],
            channels: Default::default(),
            step: 0,
            world,
            tick: 0,
            rng: Rng::new(seed ^ 0xd077ed),
            nations,
            owner: vec![NOBODY; n],
            province: vec![NONE; n],
            painted: vec![false; n],
            cities: Vec::new(),
            lanes: Vec::new(),
            tracks: Vec::new(),
            points: Vec::new(),
            skies: Vec::new(),
            trust: Vec::new(),
            sides: Vec::new(),
            signed: Vec::new(),
            offers: Vec::new(),
            vehicles: Vec::new(),
            firms: Vec::new(),
            fronts: Vec::new(),
            events: Vec::new(),
            next_id: 1,
            land_version: 1,
            payments: Vec::new(),
            moved_cities: Vec::new(),
            content,
        };
        (0..game.nations.len()).for_each(|n| game.refresh_designs(n as u8));
        game.refresh_ice();
        game.first_weather();
        game
    }

    /// The difficulty level a computer nation plays at.
    pub(crate) fn level(&self, nation: u8) -> &Level {
        &self.content.rules.ai.levels[self.nations[nation as usize].level]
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
        if self.nations[nation as usize].fallen {
            return Err("Your nation has fallen".into());
        }
        if let Command::Expand { target: cell, .. } | Command::FoundCity { cell, .. } = command
            && let Some(them) = self.reserved(nation, cell)
        {
            let name = &self.nations[them as usize].name;
            return Err(format!(
                "{name} has plans for that land. Choose another place"
            ));
        }
        match command {
            Command::AddPlan { command, when } => self.add_plan(nation, *command, when),
            Command::ChangePlan { id, when, paused } => self.change_plan(nation, id, when, paused),
            Command::MovePlan { id, to } => self.move_plan(nation, id, to),
            Command::DropPlan { id } => self.drop_plan(nation, id),
            Command::StartPlan { id } => self.start_plan(nation, id),
            Command::PlansAtOnce { count } => {
                self.nations[nation as usize].at_once = count.clamp(1, 10);
                Ok(())
            }
            Command::Start { cell } => self.start(nation, cell),
            Command::Expand { target, budget } => self.expand(nation, target, budget),
            Command::FoundCity { cell, at } => self.found_city(nation, cell, at),
            Command::Build {
                city,
                kind,
                cell,
                at,
            } => self.build(nation, city, kind, cell, at),
            Command::Remove { building } => self.remove(nation, building),
            Command::BuildRoad {
                from,
                to,
                ends,
                level,
            } => self.build_road(nation, from, to, ends, level),
            Command::UpgradeRoad { id, to } => self.upgrade_road(nation, id, to),
            Command::RemoveRoad { id } => self.remove_road(nation, id),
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
            Command::Diplomacy { nation: with, act } => self.act(nation, with, act),
            Command::Decline { nation: from } => self.decline(nation, from),
            Command::EndTreaty {
                nation: with,
                treaty,
            } => self.end_treaty(nation, with, treaty),
            Command::MoveCapital { city } => self.move_capital(nation, city),
            Command::RenameUnit { unit, name } => self.rename_unit(nation, unit, &name),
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
            Command::SetPlan { city, plan } => self.set_plan(nation, city, plan),
            Command::ShareProvince { city, with } => self.share_province(nation, city, with),
            Command::SplitProvince { city } => self.split_province(nation, city),
            Command::Merge { city, into } => self.merge_cities(nation, city, into),
            Command::RouteVia { lane, via } => self.route_via(nation, lane, via),
            Command::OpenRoute { lane, open } => {
                let i = self.own_lane(nation, lane)?;
                self.lanes[i].open = open;
                Ok(())
            }
            Command::SetPolicy { policy } => self.set_policy(nation, policy),
            Command::SetArea { area } => self.set_area(nation, area),
            Command::DropArea { id } => self.drop_area(nation, id),
            Command::SortAreas => self.sort_areas(nation),
            Command::AssignProvince { city, area } => self.assign_province(nation, city, area),
            Command::AssignUnits { units, area } => self.assign_units(nation, &units, area),
            Command::GuardProvince { city } => self.guard_province(nation, city),
            Command::SetLevy { levy, rate } => self.set_levy(nation, levy, rate),
            Command::SetOneRate { on } => {
                self.nations[nation as usize].one_rate = on;
                Ok(())
            }
            Command::SetLocalTax { city, local } => self.set_local(nation, city, local),
            Command::SetFirmTax { tax } => {
                let levy = self.levy_on(crate::taxes::Base::Profit);
                self.set_levy(nation, levy.ok_or("No such tax")?, tax)
            }
            Command::SetSupport {
                trade,
                grant,
                relief,
            } => self.set_support(nation, trade, grant, relief),
            Command::SupportBudget { share, auto } => self.support_budget(nation, share, auto),
            Command::FundFirm { firm, amount, how } => self.fund_firm(nation, firm, amount, how),
            Command::Charter { trade, city } => self.charter(nation, trade, city),
            Command::TakeBack { asset, pay } => self.take_back(nation, asset, pay),
            Command::Privatise { asset, lease } => self.privatise(nation, asset, lease),
            Command::AutoRoads { on } => {
                self.nations[nation as usize].auto_roads = on;
                Ok(())
            }
            Command::Raise {
                city,
                kind,
                cell,
                at,
                full,
            } => self.raise(nation, city, kind, cell, at, full),
            Command::CancelRaise { job } => {
                let city = self.jobs.get(job).ok_or("No such order")?.city;
                self.own_city(nation, city)?;
                let k = self.standard(nation, self.jobs[job].design);
                let price = k.cost + self.wing_cost(nation, &self.jobs[job]);
                // What has been spent on it so far is lost.
                let back = price * (1.0 - self.jobs[job].done / k.build_days).max(0.0);
                self.jobs.remove(job);
                let n = &mut self.nations[nation as usize];
                n.money += back;
                n.this_month.military += back;
                Ok(())
            }
            Command::Order { units, order, at } => {
                self.order(nation, &units, order, at)?;
                // Whoever gets orders is no guard any more, and the high command
                // leaves it alone.
                for u in self.units.iter_mut().filter(|u| units.contains(&u.id)) {
                    use crate::units::Mission;
                    if matches!(u.plan.mission, Mission::Guard | Mission::Command) {
                        u.plan.mission = Mission::StandBy;
                    }
                }
                Ok(())
            }
            Command::Behave { units, plan } => self.behave(nation, &units, plan),
            Command::Drill { units } => self.drill(nation, &units),
            Command::Group { units, on } => self.group(nation, &units, on),
            Command::PlaceRefuel { cell, at } => self.place_refuel(nation, cell, at),
            Command::RemoveRefuel { id } => self.remove_refuel(nation, id),
            Command::Research { tech, now } => self.research(nation, tech, now),
            Command::DropResearch { tech } => self.drop_research(nation, tech),
            Command::SetScience { auto, refit, first } => {
                let s = &mut self.nations[nation as usize].science;
                (s.auto, s.refit, s.first) = (auto, refit, first);
                Ok(())
            }
            Command::SaveDesign {
                at,
                name,
                kind,
                picks,
            } => self.save_design(nation, at, &name, kind, picks),
            Command::DropDesign { at } => self.drop_design(nation, at),
            Command::SavePreset { at, preset } => self.save_preset(nation, at, preset),
            Command::DropPreset { at } => self.drop_preset(nation, at),
            Command::RaiseDivision { city, preset } => self.raise_division(nation, city, preset),
            Command::FormDivision { units } => self.form_division(nation, &units),
            Command::NameDivision { id, name } => self.name_division(nation, id, &name),
            Command::FundNetwork {
                nation: on,
                funding,
            } => self.fund_network(nation, on, funding),
            Command::TrainAgency { guard } => self.train_agency(nation, guard),
            Command::Operate {
                kind,
                nation: on,
                mark,
            } => self.operate(nation, kind, on, mark),
            Command::CallOff { id } => self.call_off(nation, id),
            Command::Refit { units } => self.refit(nation, &units),
            Command::Disband { units } => self.disband(nation, &units),
            Command::DeclareWar { nation: on } => self.declare_war(nation, on),
            Command::OfferPeace { nation: to } => self.offer_peace(nation, to),
        }
    }

    /// One hour passes.
    pub fn step(&mut self) {
        for _ in 0..STEPS_PER_HOUR {
            self.step_part();
        }
    }

    /// Ten minutes pass. Units move and fight at this pace, and the economy
    /// runs every full hour.
    pub fn step_part(&mut self) {
        self.step += 1;
        self.war_step();
        if self.step.is_multiple_of(STEPS_PER_HOUR) {
            self.hour();
        }
    }

    fn war_step(&mut self) {
        if self.units.is_empty() && self.missiles.is_empty() {
            return;
        }
        self.list_jammers();
        for u in &mut self.units {
            u.shaken = u.shaken.saturating_sub(1);
        }
        self.move_units();
        self.fly_missiles();
        // In peace nobody shoots, so a look now and then is enough.
        if !self.wars.is_empty() {
            self.sense();
            self.fight();
        } else if self.step.is_multiple_of(STEPS_PER_HOUR) {
            self.sense();
        }
        self.bury();
        if self.step.is_multiple_of(3) {
            self.use_judgement();
        }
    }

    fn hour(&mut self) {
        self.tick += 1;
        self.run_weather();
        self.break_ice();
        self.resupply();
        self.run_defences();
        self.run_staff();
        if !self.wars.is_empty() {
            self.run_missions();
            self.capture();
            self.bury();
        }
        self.advance_fronts();
        self.move_vehicles();
        if self.tick.is_multiple_of(HOURS_PER_DAY) {
            self.refresh_ice();
            self.refresh_borders();
            self.advance_building();
            self.run_cities();
            self.run_firms();
            self.refresh_roads();
            self.refresh_harbour_ice();
            self.break_harbour_ice();
            self.run_military();
            self.run_science();
            self.run_refits();
            self.forget_divisions();
            self.think();
            self.run_provinces();
            self.run_rule();
            self.run_governments();
            self.run_plans();
            self.plan_wars();
            self.run_diplomacy();
            self.run_spies();
            self.plan_spies();
            self.run_autopilots();
            for me in 0..self.nations.len() as u8 {
                self.share_levies(me);
            }
            self.watch_lanes();
            if self.day().is_multiple_of(5) {
                self.connect_roads();
            }
            if self.day().is_multiple_of(30) {
                self.merge_neighbours();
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
        if self.events.len() > 400 {
            self.events.drain(..100);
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
