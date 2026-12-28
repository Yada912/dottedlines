//! Everything a mod can change, loaded from TOML files.
//!
//! Files in `data/` come first. Each enabled folder in `mods/` can then repeat
//! any of the same files: entries with a known id are changed field by field,
//! and entries with a new id are added.

use crate::division::Preset;
use crate::firms::Trade;
use crate::maps::MapFile;
use crate::names::Culture;
use crate::settings::{self, Choices, Settings};
use crate::spies::{OpKind, SpyRules};
use crate::tech::{ARM_STATS, Branch, NATION_STATS, Tech, UNIT_STATS};
use crate::weather::{SkyKind, WeatherRules};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use toml::{Table, Value};

pub type Rgb = [u8; 3];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Good {
    pub id: String,
    pub name: String,
    pub price: f64,
    pub demand: f64,
    pub need: Need,
    pub color: Rgb,
    pub deposit: Option<Deposit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Need {
    Food,
    Comfort,
    None,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Deposit {
    /// Terrain indices.
    pub terrains: Vec<usize>,
    /// 0 is everywhere, 1 is nowhere.
    pub rarity: f32,
    pub amount: f64,
    /// The same for shallow sea near a coast. 1 is none.
    pub sea_rarity: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Terrain {
    pub id: String,
    pub name: String,
    pub temp: [f32; 2],
    pub rain: [f32; 2],
    pub height: [f32; 2],
    pub color: Rgb,
    /// Units per day of each good.
    pub yields: Vec<f64>,
    pub claim: f64,
    pub road: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Center,
    Port,
    Industry,
    /// Carries people, not goods.
    Airport,
    /// Speeds up research.
    Research,
    /// Sells to people in its city.
    Shops,
    /// Lends to companies.
    Bank,
    /// Helps to run its province, or the whole nation from the capital.
    Government,
    /// Raises and supports units.
    Military,
    /// Stands on its own away from a city: mines, rigs, depots, forward bases.
    Outpost,
}

/// Where a building may stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stands {
    /// Own land.
    #[default]
    Land,
    /// Own land or land nobody owns, which it then claims.
    Abroad,
    Sea,
}

/// A drawing made of lines and convex shapes, from -1 to 1.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Icon {
    pub fills: Vec<Vec<[f32; 2]>>,
    pub lines: Vec<Vec<[f32; 2]>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BuildingKind {
    /// The technology it needs.
    pub tech: Option<usize>,
    pub id: String,
    pub name: String,
    pub icon: Icon,
    /// The smallest body of water it needs, in cells. 0 for buildings inland.
    pub water: u32,
    pub role: Role,
    pub cost: f64,
    pub upkeep_per_year: f64,
    pub build_days: f64,
    pub max_level: u8,
    pub housing: f64,
    pub storage: f64,
    pub vehicle: Option<usize>,
    /// Larger vehicles it gets as it grows.
    pub bigger: Vec<usize>,
    pub vehicles_per_size: u32,
    /// Work for this many thousand people per size level.
    pub jobs: f64,
    /// What a company gets from customers, per day and size level.
    pub earns: f64,
    /// Thousand people each size level can serve. Zero if that doesn't matter.
    pub customers: f64,
    pub facilities_comfort: f64,
    /// Units per size level.
    pub supports: u32,
    pub stands: Stands,
    /// Times a deposit's yield it adds per size level. Needs a deposit.
    pub harvest: f64,
    /// Buildings it stands in for: their units use it for repairs and as a base.
    pub serves: Vec<usize>,
    /// Buildings whose units only refill here.
    pub supplies: Vec<usize>,
    pub sight_km: f32,
    /// A government building that helps every province, from the capital.
    pub nationwide: bool,
    pub about: String,
    /// Goods per day and size level.
    pub inputs: Vec<(usize, f64)>,
    pub outputs: Vec<(usize, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Sea,
    Road,
    /// Between airports, and only for people.
    Air,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VehicleRole {
    #[default]
    Cargo,
    Settler,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VehicleKind {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub mode: Mode,
    #[serde(default)]
    pub role: VehicleRole,
    pub capacity: f64,
    pub speed_kmh: f64,
    pub load_days: f64,
    pub upkeep_per_year: f64,
    #[serde(default)]
    pub cost: f64,
    /// The smallest port or airport that can take it.
    #[serde(default = "first")]
    pub berth: u8,
    /// What a company pays for one.
    #[serde(default)]
    pub price: f64,
    /// Times the usual cost of a km.
    #[serde(default = "whole")]
    pub running: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rules {
    pub tech: TechRules,
    pub weather: WeatherRules,
    pub ice: crate::ice::IceRules,
    pub spies: SpyRules,
    pub division: DivisionRules,
    pub start_money: f64,
    pub start_radius: u32,
    pub hours_per_second: [f64; 5],
    pub land: LandRules,
    pub city: CityRules,
    pub trade: TradeRules,
    pub market: crate::market::MarketRules,
    pub firms: crate::firms::FirmRules,
    pub taxes: crate::taxes::TaxRules,
    #[serde(default)]
    pub levy: Vec<crate::taxes::Levy>,
    pub support: crate::support::SupportRules,
    pub policy: crate::policy::PolicyRules,
    pub plans: crate::plans::PlanRules,
    pub govern: crate::govern::GovernRules,
    pub diplomacy: crate::diplomacy::DiplomacyRules,
    #[serde(default)]
    pub focus: Vec<crate::govern::Focus>,
    #[serde(default)]
    pub aim: Vec<crate::autopilot::Aim>,
    pub staff: crate::staff::StaffRules,
    pub road: RoadRules,
    pub ai: AiRules,
    pub war: WarRules,
    pub industry: Industry,
    pub outposts: Outposts,
    pub province: ProvinceRules,
    pub world: WorldRules,
}
/// How research and refitting go. rules.toml explains the numbers.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TechRules {
    pub start_year: u32,
    pub skirmish_year: u32,
    pub skirmish_price: f64,
    pub spare: f64,
    pub teams: usize,
    pub early: f64,
    pub reserve: f64,
    pub refit_cost: f64,
    pub refit_days: f64,
    pub refit_share: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DivisionRules {
    pub discount: f64,
    pub units: u32,
}
/// Sharing provinces, and when their plans act.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProvinceRules {
    pub cities: u32,
    pub share_km: f32,
    pub budget: f64,
    pub cells: u32,
    pub save_months: f64,
    pub claim_step: f64,
    pub stay_close: f64,
    pub crowded: f64,
    pub unhappy: f64,
    pub full: f64,
    pub dear: f64,
}
/// How far from their city structures may stand.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Outposts {
    pub sea_km: f32,
    pub abroad_km: f32,
    /// How close units must be to use one.
    pub reach_km: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorldRules {
    /// Small islands per 1000 cells of sea.
    pub islands: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LandRules {
    pub claim_cost: f64,
    pub claim_growth: f64,
    pub claims_per_day: u32,
    pub upkeep_per_year: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CityRules {
    pub min_distance: u32,
    /// Size of both centres, and cells between them, for two cities to become one.
    pub merge_size: u8,
    pub merge_distance: f32,
    pub cost_growth: f64,
    pub start_population: f64,
    pub growth_per_month: f64,
    pub cells_per_1000: f64,
    pub tax_base: f64,
    pub security_cost: f64,
    /// What a settlement is called from which size of its centre.
    pub ranks: Vec<Rank>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rank {
    pub name: String,
    pub size: u8,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TradeRules {
    pub min_profit: f64,
    pub cost_per_1000km: f64,
    pub foreign_partners: usize,
    pub own_partners: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoadRules {
    pub cost_per_cell: f64,
    pub days_per_cell: f64,
    pub max_cells: usize,
    /// Money a nation needs before it improves roads by itself, and the share
    /// of it one road may take.
    pub auto_money: f64,
    pub auto_share: f64,
    pub web: crate::network::WebRules,
    /// From a plain road up to a railway.
    pub levels: Vec<RoadLevel>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoadLevel {
    pub name: String,
    pub cost: f64,
    pub days: f64,
    /// Hours multiplier for units. Open ground is 1.
    pub pace: f64,
    /// Speed multiplier for trucks.
    pub speed: f64,
    /// How much more a mine at such a road gives, as a share.
    pub haul: f64,
    /// How much such a road counts for the web of a city.
    pub link: f64,
    /// Provinces build it between centres of this size.
    pub town: u8,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiRules {
    pub levels: Vec<Level>,
}

/// How hard a computer nation is to beat.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Level {
    pub name: String,
    pub about: String,
    pub think_days: u64,
    pub income: f64,
    pub start_money: f64,
    pub war: f32,
    pub war_edge: f64,
    pub crew: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WarRules {
    /// Units a base raises at once, on top of one for each facilities level.
    pub lines: u32,
    pub march_off_road: f64,
    pub resupply_days: f64,
    pub repair_days: f64,
    pub repair_price: f64,
    pub repair_broke: f64,
    pub base_km: f32,
    /// How far around a refuelling point aircraft are served.
    pub tanker_km: f32,
    /// Share of the normal fuel use while circling.
    pub loiter: f64,
    /// How far from its charge an escort meets enemies.
    pub escort_km: f32,
    pub jam_strength: f64,
    pub lost_after_hours: u64,
    pub satellite_years: f64,
    pub orbit_hours: f64,
    pub ai_first_war_year: u64,
    pub ai_war_chance: f32,
    pub damage_per_hit: f64,
    pub damage_heals: f64,
    pub slow: Trim,
    pub full: Trim,
    pub low_flight: Trim,
    pub high_flight: Trim,
    pub deep: Trim,
    pub tiers: Vec<Tier>,
    pub crews: crate::crew::CrewRules,
    /// What each side of a skirmish starts with: unit id and how many.
    pub skirmish: BTreeMap<String, usize>,
}
/// What a speed or height setting multiplies.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Trim {
    pub speed: f64,
    pub seen: f32,
    pub sense: f32,
    pub fuel: f64,
}
impl Default for Trim {
    fn default() -> Self {
        Self {
            speed: 1.0,
            seen: 1.0,
            sense: 1.0,
            fuel: 1.0,
        }
    }
}
impl Trim {
    pub fn and(&self, o: &Self) -> Self {
        Self {
            speed: self.speed * o.speed,
            seen: self.seen * o.seen,
            sense: self.sense * o.sense,
            fuel: self.fuel * o.fuel,
        }
    }
}
/// How factories speed up building and raising units.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Industry {
    pub most: f64,
    pub half: f64,
    pub linked: f64,
    pub near: f64,
    pub near_km: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tier {
    pub name: String,
    pub hit: f64,
    pub dodge: f64,
    pub initiative_km: f32,
    pub cost: f64,
    pub days: f64,
    /// Experience it takes to be trained for this level.
    pub xp: f64,
    /// Experience from a day of exercises on the way there.
    pub exercise: f64,
    /// Times the usual upkeep.
    pub upkeep: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    Land,
    Sea,
    Sub,
    Air,
    Orbit,
    /// Only as a weapon's target.
    Missile,
    Ballistic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Infantry,
    Armour,
    Artillery,
    AirDefence,
    Electronic,
    Radar,
    MissileSite,
    Warship,
    Carrier,
    Transport,
    Submarine,
    Fighter,
    Bomber,
    Helicopter,
    Support,
    Tanker,
    Satellite,
}

impl Domain {
    pub fn id(self) -> &'static str {
        match self {
            Domain::Land => "land",
            Domain::Sea => "sea",
            Domain::Sub => "sub",
            Domain::Air => "air",
            Domain::Orbit => "orbit",
            Domain::Missile => "missile",
            Domain::Ballistic => "ballistic",
        }
    }
}

impl Class {
    /// As written in the data files.
    pub fn id(self) -> &'static str {
        match self {
            Class::Infantry => "infantry",
            Class::Armour => "armour",
            Class::Artillery => "artillery",
            Class::AirDefence => "air_defence",
            Class::Electronic => "electronic",
            Class::Radar => "radar",
            Class::MissileSite => "missile_site",
            Class::Warship => "warship",
            Class::Carrier => "carrier",
            Class::Transport => "transport",
            Class::Submarine => "submarine",
            Class::Fighter => "fighter",
            Class::Bomber => "bomber",
            Class::Helicopter => "helicopter",
            Class::Support => "support",
            Class::Tanker => "tanker",
            Class::Satellite => "satellite",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Class::Infantry => "Infantry",
            Class::Armour => "Armour",
            Class::Artillery => "Artillery",
            Class::AirDefence => "Air defence",
            Class::Electronic => "Jamming",
            Class::Radar => "Radar",
            Class::MissileSite => "Missile sites",
            Class::Warship => "Warships",
            Class::Carrier => "Carriers",
            Class::Transport => "Transports",
            Class::Submarine => "Submarines",
            Class::Fighter => "Fighters",
            Class::Bomber => "Bombers",
            Class::Helicopter => "Helicopters",
            Class::Support => "Support aircraft",
            Class::Tanker => "Tankers",
            Class::Satellite => "Satellites",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Guidance {
    #[default]
    None,
    Radar,
    AntiRadar,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Weapon {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub targets: Vec<Domain>,
    pub range_km: f32,
    pub damage: f64,
    pub hit: f64,
    pub reload_hours: f64,
    /// 0 never runs out.
    #[serde(default)]
    pub magazine: u16,
    /// 0 hits at once; anything else flies there.
    #[serde(default)]
    pub flight_kmh: f64,
    #[serde(default)]
    pub guidance: Guidance,
    #[serde(default)]
    pub ballistic: bool,
    #[serde(default)]
    pub nuclear: bool,
    #[serde(default)]
    pub blast_km: f32,
    #[serde(default)]
    pub strategic: bool,
    /// Units carry it once their nation knows this technology.
    #[serde(default)]
    pub tech: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnitKind {
    pub id: String,
    pub name: String,
    pub domain: Domain,
    pub class: Class,
    /// Index into the buildings.
    pub from: usize,
    pub cost: f64,
    pub build_days: f64,
    pub upkeep_per_year: f64,
    pub repair_cost: f64,
    pub hp: f64,
    pub speed_kmh: f64,
    pub range_km: f64,
    /// Indices into the weapons.
    pub weapons: Vec<usize>,
    pub sight_km: f32,
    pub radar_air_km: f32,
    pub radar_sea_km: f32,
    pub radar_land_km: f32,
    pub sonar_km: f32,
    pub esm_km: f32,
    pub jam_km: f32,
    pub signature: f32,
    pub captures: bool,
    pub amphibious: bool,
    pub icebreaker: bool,
    pub lift: usize,
    pub hangar: usize,
    /// What it usually carries when it is new, as kinds of units.
    pub wing: Vec<(usize, u32)>,
    /// Km of flight it gives others for each km of its own fuel; 0 is no tanker.
    pub tanker: f64,
    /// Its hangar only takes helicopters.
    pub pad: bool,
    pub carrier_capable: bool,
    pub ai_weight: u32,
    /// Patterns for its names, if not those of its class.
    pub called: Vec<String>,
    /// The technology it needs.
    pub tech: Option<usize>,
}

impl UnitKind {
    pub fn has_radar(&self) -> bool {
        self.radar_air_km + self.radar_sea_km + self.radar_land_km > 0.0
    }
    pub fn emits(&self) -> bool {
        self.has_radar() || self.jam_km > 0.0
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Names {
    #[serde(deserialize_with = "de_color")]
    pub player_color: Rgb,
    #[serde(deserialize_with = "de_colors")]
    pub colors: Vec<Rgb>,
    pub cultures: BTreeMap<String, Culture>,
    /// Patterns for the names of units, for each class.
    pub units: BTreeMap<Class, Vec<String>>,
    /// Storms take these in turn.
    pub storms: Vec<String>,
}

#[derive(Deserialize)]
struct Color(#[serde(deserialize_with = "de_color")] Rgb);

fn de_colors<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Rgb>, D::Error> {
    if d.is_human_readable() {
        let all = Vec::<Color>::deserialize(d)?;
        Ok(all.into_iter().map(|c| c.0).collect())
    } else {
        Vec::<Rgb>::deserialize(d)
    }
}

/// Colours are `"#RRGGBB"` in the data files and three bytes in a save.
pub(crate) fn de_color<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Rgb, D::Error> {
    if d.is_human_readable() {
        let s = String::deserialize(d)?;
        parse_color(&s).map_err(serde::de::Error::custom)
    } else {
        Rgb::deserialize(d)
    }
}

fn parse_color(s: &str) -> Result<Rgb, String> {
    let bad = || format!("\"{s}\" is not a colour like \"#5AB4E5\"");
    let n = s.strip_prefix('#').filter(|h| h.len() == 6);
    let n = u32::from_str_radix(n.ok_or_else(bad)?, 16).map_err(|_| bad())?;
    Ok([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Content {
    pub goods: Vec<Good>,
    pub terrain: Vec<Terrain>,
    pub buildings: Vec<BuildingKind>,
    pub vehicles: Vec<VehicleKind>,
    pub trades: Vec<Trade>,
    /// Sources of income and tips.
    pub notes: Vec<crate::advice::Note>,
    /// What can be changed when a game starts, with what was chosen.
    pub settings: Settings,
    pub weapons: Vec<Weapon>,
    pub units: Vec<UnitKind>,
    pub branches: Vec<Branch>,
    pub techs: Vec<Tech>,
    /// The technologies each kind of unit can carry.
    pub fits: Vec<Vec<usize>>,
    pub skies: Vec<SkyKind>,
    /// What spies can do.
    pub operations: Vec<OpKind>,
    /// The divisions everybody starts with.
    pub presets: Vec<Preset>,
    pub rules: Rules,
    pub names: Names,
    /// Only for the new game screen, so saves leave them out.
    #[serde(skip)]
    pub maps: Vec<MapFile>,
    #[serde(skip)]
    pub mods: Vec<String>,
}

// The shapes below are what the files hold. Ids are still text here; loading
// turns them into indices and reports any that don't exist.

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGood {
    name: String,
    price: f64,
    #[serde(default)]
    demand: f64,
    need: Need,
    #[serde(deserialize_with = "de_color")]
    color: Rgb,
    deposit: Option<RawDeposit>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDeposit {
    terrains: Vec<String>,
    rarity: f32,
    #[serde(rename = "yield")]
    amount: f64,
    #[serde(default = "one")]
    sea_rarity: f32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTerrain {
    name: String,
    priority: i64,
    #[serde(default = "any")]
    temp: [f32; 2],
    #[serde(default = "any")]
    rain: [f32; 2],
    #[serde(default = "any")]
    height: [f32; 2],
    #[serde(deserialize_with = "de_color")]
    color: Rgb,
    #[serde(default)]
    yields: BTreeMap<String, f64>,
    claim: f64,
    road: f64,
}
fn any() -> [f32; 2] {
    [f32::MIN, f32::MAX]
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBuilding {
    name: String,
    icon: String,
    #[serde(default)]
    water: u32,
    role: Role,
    cost: f64,
    upkeep_per_year: f64,
    build_days: f64,
    max_level: u8,
    #[serde(default)]
    housing: f64,
    #[serde(default)]
    storage: f64,
    vehicle: Option<String>,
    #[serde(default)]
    bigger: Vec<String>,
    #[serde(default)]
    jobs: f64,
    #[serde(default)]
    earns: f64,
    #[serde(default)]
    customers: f64,
    #[serde(default)]
    vehicles_per_size: u32,
    #[serde(default)]
    facilities_comfort: f64,
    #[serde(default)]
    supports: u32,
    #[serde(default)]
    stands: Stands,
    #[serde(default)]
    nationwide: bool,
    #[serde(default)]
    harvest: f64,
    #[serde(default)]
    serves: Vec<String>,
    #[serde(default)]
    supplies: Vec<String>,
    #[serde(default)]
    sight_km: f32,
    #[serde(default)]
    about: String,
    #[serde(default)]
    tech: String,
    #[serde(default)]
    inputs: BTreeMap<String, f64>,
    #[serde(default)]
    outputs: BTreeMap<String, f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTrade {
    name: String,
    about: String,
    names: Vec<String>,
    #[serde(default)]
    builds: Vec<String>,
    ships: Option<String>,
    money: f64,
    weight: f64,
}

fn first() -> u8 {
    1
}
fn whole() -> f64 {
    1.0
}
fn one() -> f32 {
    1.0
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawUnit {
    name: String,
    domain: Domain,
    class: Class,
    from: String,
    cost: f64,
    build_days: f64,
    upkeep_per_year: f64,
    repair_cost: f64,
    hp: f64,
    speed_kmh: f64,
    #[serde(default)]
    range_km: f64,
    weapons: Vec<String>,
    #[serde(default)]
    sight_km: f32,
    #[serde(default)]
    radar_air_km: f32,
    #[serde(default)]
    radar_sea_km: f32,
    #[serde(default)]
    radar_land_km: f32,
    #[serde(default)]
    sonar_km: f32,
    #[serde(default)]
    esm_km: f32,
    #[serde(default)]
    jam_km: f32,
    #[serde(default = "one")]
    signature: f32,
    #[serde(default)]
    captures: bool,
    #[serde(default)]
    amphibious: bool,
    #[serde(default)]
    icebreaker: bool,
    #[serde(default)]
    lift: usize,
    #[serde(default)]
    hangar: usize,
    #[serde(default)]
    wing: BTreeMap<String, u32>,
    #[serde(default)]
    tanker: f64,
    #[serde(default)]
    carrier_capable: bool,
    #[serde(default)]
    pad: bool,
    #[serde(default)]
    tech: String,
    #[serde(default)]
    ai_weight: u32,
    #[serde(default)]
    called: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPreset {
    name: String,
    units: BTreeMap<String, u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTech {
    name: String,
    #[serde(default)]
    about: String,
    branch: String,
    year: u32,
    cost: f64,
    days: f64,
    #[serde(default)]
    needs: Vec<String>,
    #[serde(default)]
    slot: String,
    #[serde(default)]
    module: bool,
    #[serde(default)]
    on: Vec<String>,
    #[serde(default)]
    weapons: Vec<String>,
    #[serde(default)]
    price: f64,
    #[serde(default)]
    unit: BTreeMap<String, f64>,
    #[serde(default)]
    arms: BTreeMap<String, f64>,
    #[serde(default)]
    nation: BTreeMap<String, f64>,
}

const FILES: [&str; 16] = [
    "tips",
    "settings",
    "firms",
    "spies",
    "weather",
    "divisions",
    "tech",
    "icons",
    "weapons",
    "units",
    "goods",
    "terrain",
    "buildings",
    "vehicles",
    "rules",
    "names",
];

/// A folder in `mods`, whether it is on or not.
#[derive(Clone, Debug)]
pub struct ModInfo {
    pub folder: PathBuf,
    pub name: String,
    pub description: String,
    pub enabled: bool,
}

/// Every mod in `root/mods`, in the order they load.
pub fn installed_mods(root: &Path) -> Vec<ModInfo> {
    let mut all = Vec::new();
    for folder in list(&root.join("mods")) {
        let Ok(about) = read(&folder.join("mod.toml")) else {
            continue;
        };
        let text = |key: &str| about.get(key).and_then(Value::as_str).map(str::to_owned);
        let plain = folder.file_name().unwrap_or_default().to_string_lossy();
        all.push(ModInfo {
            name: text("name").unwrap_or_else(|| plain.into_owned()),
            description: text("description").unwrap_or_default(),
            enabled: about.get("enabled").and_then(Value::as_bool) != Some(false),
            folder,
        });
    }
    all
}

/// Turns a mod on or off in its own `mod.toml` and leaves the rest as it is.
pub fn switch_mod(folder: &Path, on: bool) -> Result<(), String> {
    let path = folder.join("mod.toml");
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    let old = std::fs::read_to_string(&path).map_err(fail)?;
    let line = format!("enabled = {on}");
    let is_switch = |l: &str| l.split('=').next().is_some_and(|k| k.trim() == "enabled");
    let mut new: Vec<&str> = old.lines().filter(|l| !is_switch(l)).collect();
    let at = old.lines().position(is_switch).unwrap_or(0);
    new.insert(at.min(new.len()), &line);
    std::fs::write(&path, new.join("\n") + "\n").map_err(fail)
}

impl Content {
    /// Loads `root/data` and every enabled mod in `root/mods`.
    pub fn load(root: &Path) -> Result<Self, String> {
        Self::load_with(root, &Choices::new())
    }

    /// The same, with the player's own rules on top.
    pub fn load_with(root: &Path, choices: &Choices) -> Result<Self, String> {
        let mut folders = vec![root.join("data")];
        let mut mods = Vec::new();
        for dir in list(&root.join("mods")) {
            let about = dir.join("mod.toml");
            if about.is_file() {
                read(&about)?;
            }
        }
        for m in installed_mods(root) {
            if m.enabled {
                mods.push(m.name);
                folders.push(m.folder);
            }
        }

        let mut merged: BTreeMap<&str, Table> = BTreeMap::new();
        let mut maps = Vec::new();
        for folder in &folders {
            for file in FILES {
                let path = folder.join(format!("{file}.toml"));
                if path.is_file() {
                    merge(merged.entry(file).or_default(), read(&path)?);
                }
            }
            for path in list(&folder.join("maps")) {
                if path.extension().is_some_and(|e| e == "toml") {
                    maps.push(MapFile::read(&path)?);
                }
            }
        }
        let settings = settings::apply(&mut merged, choices)?;
        let mut content = Self::build(merged)?;
        content.settings = settings;
        content.maps = maps;
        content.mods = mods;
        Ok(content)
    }

    fn build(mut merged: BTreeMap<&str, Table>) -> Result<Self, String> {
        let mut take = |file: &str| merged.remove(file).unwrap_or_default();
        let mut tree = take("tech");
        let branches = tree.remove("branches").unwrap_or(Value::Array(Vec::new()));
        let branches: Vec<Branch> = parse("tech", branches)?;
        let raw_techs: Vec<(String, RawTech)> = entries("tech", variants("tech", tree)?)?;
        let find_tech = |file: &str, id: &str| {
            let at = raw_techs.iter().position(|t| t.0 == id);
            match at {
                None if !id.is_empty() => Err(format!(
                    "{file}.toml: there is no technology called \"{id}\""
                )),
                at => Ok(at),
            }
        };
        let raw_goods: Vec<(String, RawGood)> =
            entries("goods", variants("goods", take("goods"))?)?;
        let mut raw_terrain: Vec<(String, RawTerrain)> =
            entries("terrain", variants("terrain", take("terrain"))?)?;
        raw_terrain.sort_by_key(|(_, t)| -t.priority);
        let raw_buildings: Vec<(String, RawBuilding)> =
            entries("buildings", variants("buildings", take("buildings"))?)?;
        let mut vehicles = Vec::new();
        for (id, v) in entries::<VehicleKind>("vehicles", variants("vehicles", take("vehicles"))?)?
        {
            vehicles.push(VehicleKind { id, ..v });
        }

        let good_ids: Vec<&str> = raw_goods.iter().map(|g| g.0.as_str()).collect();
        let find_good = |file: &str, id: &str| {
            let i = good_ids.iter().position(|g| *g == id);
            i.ok_or_else(|| format!("{file}.toml: there is no good called \"{id}\""))
        };
        let amounts = |file: &str, m: &BTreeMap<String, f64>| {
            m.iter()
                .map(|(id, v)| Ok((find_good(file, id)?, *v)))
                .collect::<Result<Vec<_>, String>>()
        };

        let mut terrain = Vec::new();
        for (id, t) in &raw_terrain {
            let mut yields = vec![0.0; raw_goods.len()];
            for (g, v) in amounts("terrain", &t.yields)? {
                yields[g] = v;
            }
            terrain.push(Terrain {
                id: id.clone(),
                name: t.name.clone(),
                temp: t.temp,
                rain: t.rain,
                height: t.height,
                color: t.color,
                yields,
                claim: t.claim,
                road: t.road,
            });
        }

        let mut goods = Vec::new();
        for (id, g) in &raw_goods {
            let mut deposit = None;
            if let Some(d) = &g.deposit {
                let mut terrains = Vec::new();
                for t in &d.terrains {
                    let i = terrain.iter().position(|x| x.id == *t);
                    terrains.push(i.ok_or_else(|| {
                        format!("goods.toml: there is no terrain called \"{t}\"")
                    })?);
                }
                deposit = Some(Deposit {
                    terrains,
                    rarity: d.rarity,
                    amount: d.amount,
                    sea_rarity: d.sea_rarity,
                });
            }
            goods.push(Good {
                id: id.clone(),
                name: g.name.clone(),
                price: g.price,
                demand: g.demand,
                need: g.need,
                color: g.color,
                deposit,
            });
        }

        let icons: BTreeMap<String, Icon> = parse("icons", Value::Table(take("icons")))?;
        let mut buildings = Vec::new();
        for (id, b) in &raw_buildings {
            let find_vehicle = |v: &String| {
                let at = vehicles.iter().position(|x| x.id == *v);
                at.ok_or_else(|| format!("buildings.toml: there is no vehicle called \"{v}\""))
            };
            let vehicle = b.vehicle.as_ref().map(find_vehicle).transpose()?;
            let bigger = b.bigger.iter().map(find_vehicle);
            let ids = |list: &[String]| {
                let find = |x: &String| {
                    let at = raw_buildings.iter().position(|r| r.0 == *x);
                    at.ok_or_else(|| {
                        format!("buildings.toml, [{id}]: there is no building called \"{x}\"")
                    })
                };
                list.iter().map(find).collect::<Result<Vec<_>, _>>()
            };
            buildings.push(BuildingKind {
                tech: find_tech("buildings", &b.tech)?,
                stands: b.stands,
                nationwide: b.nationwide,
                harvest: b.harvest,
                serves: ids(&b.serves)?,
                supplies: ids(&b.supplies)?,
                sight_km: b.sight_km,
                about: b.about.clone(),
                id: id.clone(),
                name: b.name.clone(),
                icon: icons.get(&b.icon).cloned().ok_or_else(|| {
                    format!("buildings.toml: there is no icon called \"{}\"", b.icon)
                })?,
                // A port without water makes no sense, whatever a mod says.
                water: b.water.max((b.role == Role::Port) as u32),
                role: b.role,
                cost: b.cost,
                upkeep_per_year: b.upkeep_per_year,
                build_days: b.build_days,
                max_level: b.max_level.max(1),
                housing: b.housing,
                storage: b.storage,
                vehicle,
                bigger: bigger.collect::<Result<_, _>>()?,
                jobs: b.jobs,
                earns: b.earns,
                customers: b.customers,
                vehicles_per_size: b.vehicles_per_size,
                facilities_comfort: b.facilities_comfort,
                supports: b.supports,
                inputs: amounts("buildings", &b.inputs)?,
                outputs: amounts("buildings", &b.outputs)?,
            });
        }

        let mut weapons = Vec::new();
        for (id, w) in entries::<Weapon>("weapons", variants("weapons", take("weapons"))?)? {
            weapons.push(Weapon { id, ..w });
        }
        let mut units: Vec<UnitKind> = Vec::new();
        let mut wings = Vec::new();
        for (id, u) in entries::<RawUnit>("units", variants("units", take("units"))?)? {
            let from = buildings.iter().position(|b| b.id == u.from);
            let from = from.ok_or_else(|| {
                format!(
                    "units.toml, [{id}]: there is no building called \"{}\"",
                    u.from
                )
            })?;
            let mut arms = Vec::new();
            for w in &u.weapons {
                let i = weapons.iter().position(|x| x.id == *w);
                arms.push(i.ok_or_else(|| {
                    format!("units.toml, [{id}]: there is no weapon called \"{w}\"")
                })?);
            }
            if matches!(u.domain, Domain::Missile | Domain::Ballistic) {
                return Err(format!(
                    "units.toml, [{id}]: this domain is only for weapons"
                ));
            }
            if u.hp.is_nan() || u.hp <= 0.0 || (u.domain == Domain::Air && u.speed_kmh <= 0.0) {
                return Err(format!(
                    "units.toml, [{id}]: hp and an aircraft's speed must be above 0"
                ));
            }
            wings.push(u.wing);
            units.push(UnitKind {
                id,
                name: u.name,
                domain: u.domain,
                class: u.class,
                from,
                cost: u.cost,
                build_days: u.build_days.max(1.0),
                upkeep_per_year: u.upkeep_per_year,
                repair_cost: u.repair_cost,
                hp: u.hp,
                speed_kmh: u.speed_kmh.max(0.0),
                range_km: u.range_km,
                weapons: arms,
                sight_km: u.sight_km,
                radar_air_km: u.radar_air_km,
                radar_sea_km: u.radar_sea_km,
                radar_land_km: u.radar_land_km,
                sonar_km: u.sonar_km,
                esm_km: u.esm_km,
                jam_km: u.jam_km,
                signature: u.signature,
                captures: u.captures,
                amphibious: u.amphibious,
                icebreaker: u.icebreaker,
                lift: u.lift,
                hangar: u.hangar,
                wing: Vec::new(),
                tanker: u.tanker,
                carrier_capable: u.carrier_capable,
                pad: u.pad,
                tech: find_tech("units", &u.tech)?,
                ai_weight: u.ai_weight,
                called: u.called,
            });
        }

        for (i, wing) in wings.iter().enumerate() {
            let (mut decks, mut holds) = (0, 0);
            for (name, &n) in wing {
                let k = units.iter().position(|k| k.id == *name);
                let id = &units[i].id;
                let k = k.ok_or_else(|| {
                    format!("units.toml, [{id}]: there is no unit called \"{name}\"")
                })?;
                match units[k].domain {
                    Domain::Air => decks += n as usize,
                    _ => holds += n as usize,
                }
                units[i].wing.push((k, n));
            }
            if decks > units[i].hangar || holds > units[i].lift {
                return Err(format!(
                    "units.toml, [{}]: its wing doesn't fit in it",
                    units[i].id
                ));
            }
        }

        let mut techs = Vec::new();
        for (id, t) in &raw_techs {
            let wrong = |what: &str, name: &str| {
                format!("tech.toml, [{id}]: there is no {what} called \"{name}\"")
            };
            let branch = branches.iter().position(|b| b.id == t.branch);
            let mut needs = Vec::new();
            for n in &t.needs {
                needs.extend(find_tech("tech", n)?);
            }
            let mut arms = Vec::new();
            for w in &t.weapons {
                let at = weapons.iter().position(|x: &Weapon| x.id == *w);
                arms.push(at.ok_or_else(|| wrong("weapon", w))?);
            }
            for (stats, list) in [
                (&t.unit, &UNIT_STATS[..]),
                (&t.arms, &ARM_STATS[..]),
                (&t.nation, &NATION_STATS[..]),
            ] {
                for (name, by) in stats {
                    if !list.contains(&name.as_str()) || *by <= 0.0 {
                        return Err(wrong("number above 0", name));
                    }
                }
            }
            techs.push(Tech {
                id: id.clone(),
                name: t.name.clone(),
                about: t.about.clone(),
                branch: branch.ok_or_else(|| wrong("branch", &t.branch))?,
                year: t.year,
                cost: t.cost,
                days: t.days.max(1.0),
                needs,
                slot: t.slot.clone(),
                module: t.module,
                on: t.on.clone(),
                weapons: arms,
                price: t.price,
                unit: t.unit.clone(),
                arms: t.arms.clone(),
                nation: t.nation.clone(),
            });
        }
        if let Some(t) = techs.iter().find(|t| in_circle(&techs, t)) {
            return Err(format!("tech.toml, [{}]: it needs itself", t.id));
        }
        let mut trades = Vec::new();
        for (id, t) in entries::<RawTrade>("firms", take("firms"))? {
            let find = |x: &String| {
                let at = buildings.iter().position(|b: &BuildingKind| b.id == *x);
                at.ok_or_else(|| format!("firms.toml, [{id}]: there is no building called \"{x}\""))
            };
            if t.names.is_empty() {
                return Err(format!("firms.toml, [{id}]: it needs some names"));
            }
            trades.push(Trade {
                builds: t.builds.iter().map(find).collect::<Result<_, _>>()?,
                ships: t.ships.as_ref().map(find).transpose()?,
                name: t.name,
                about: t.about,
                names: t.names,
                money: t.money,
                weight: t.weight,
                id,
            });
        }
        let mut notes = Vec::new();
        for (id, n) in entries::<crate::advice::Note>("tips", take("tips"))? {
            notes.push(crate::advice::Note { id, ..n });
        }
        let operations = entries::<OpKind>("spies", variants("spies", take("spies"))?)?;
        let operations = operations.into_iter().map(|o| o.1).collect();
        let skies = entries::<SkyKind>("weather", variants("weather", take("weather"))?)?;
        let skies = skies.into_iter().map(|s| s.1).collect();
        let mut presets = Vec::new();
        for (id, p) in entries::<RawPreset>("divisions", take("divisions"))? {
            let mut parts = Vec::new();
            for (unit, count) in &p.units {
                let at = units.iter().position(|k: &UnitKind| k.id == *unit);
                let at = at.ok_or_else(|| {
                    format!("divisions.toml, [{id}]: there is no unit called \"{unit}\"")
                })?;
                parts.push((at, *count));
            }
            if parts
                .iter()
                .any(|u| units[u.0].from != units[parts[0].0].from)
            {
                return Err(format!(
                    "divisions.toml, [{id}]: its units come from different buildings"
                ));
            }
            presets.push(Preset {
                name: p.name,
                units: parts,
            });
        }
        for w in &weapons {
            find_tech("weapons", &w.tech)?;
        }
        let fits = units.iter().map(|k| {
            let all = 0..techs.len();
            all.filter(|&t| techs[t].fits(k, &weapons)).collect()
        });
        let fits: Vec<Vec<usize>> = fits.collect();

        for (role, what) in [(Role::Center, "center"), (Role::Port, "port")] {
            if !buildings.iter().any(|b| b.role == role) {
                return Err(format!(
                    "buildings.toml: one building needs role = \"{what}\""
                ));
            }
        }
        if terrain.is_empty() || terrain.len() > 250 || goods.is_empty() || goods.len() > 250 {
            return Err("There must be 1 to 250 goods and 1 to 250 terrain types".into());
        }
        let names: Names = parse("names", Value::Table(take("names")))?;
        let full = |c: &Culture| {
            let lists = [
                &c.roots,
                &c.land,
                &c.city,
                &c.coast,
                &c.titles,
                &c.daughters,
            ];
            lists.iter().all(|l| !l.is_empty())
        };
        if names.colors.is_empty()
            || names.cultures.is_empty()
            || !names.cultures.values().all(full)
        {
            return Err("names.toml: every list of names needs at least one entry".into());
        }
        let rules: Rules = parse("rules", Value::Table(take("rules")))?;
        let tiers = rules.war.tiers.len();
        if rules.ai.levels.len() < 2 || rules.ai.levels.iter().any(|l| l.crew as usize >= tiers) {
            return Err(
                "rules.toml: ai needs two levels or more, with a crew from war.tiers".into(),
            );
        }
        if rules.war.tiers.is_empty() {
            return Err("rules.toml: war needs at least one tier".into());
        }
        for id in rules.war.skirmish.keys() {
            if !units.iter().any(|u| u.id == *id) {
                return Err(format!(
                    "rules.toml, [war.skirmish]: there is no unit called \"{id}\""
                ));
            }
        }
        Ok(Self {
            goods,
            terrain,
            buildings,
            vehicles,
            trades,
            notes,
            settings: Settings::default(),
            weapons,
            units,
            branches,
            techs,
            fits,
            presets,
            skies,
            operations,
            rules,
            names,
            maps: Vec::new(),
            mods: Vec::new(),
        })
    }

    /// The first building with this role.
    pub fn building(&self, role: Role) -> usize {
        self.buildings
            .iter()
            .position(|b| b.role == role)
            .expect("checked while loading")
    }
}

/// Whether a technology comes back to itself by what it needs.
fn in_circle(techs: &[Tech], t: &Tech) -> bool {
    let mut seen = vec![false; techs.len()];
    let mut open = t.needs.clone();
    while let Some(n) = open.pop() {
        if techs[n].id == t.id {
            return true;
        }
        if !std::mem::replace(&mut seen[n], true) {
            open.extend(&techs[n].needs);
        }
    }
    false
}

fn entries<T: serde::de::DeserializeOwned>(
    file: &str,
    table: Table,
) -> Result<Vec<(String, T)>, String> {
    table
        .into_iter()
        .map(|(id, v)| {
            let parsed = v.try_into();
            let parsed = parsed.map_err(|e| format!("{file}.toml, [{id}]: {}", clean(e)))?;
            Ok((id, parsed))
        })
        .collect()
}

/// Fills in entries that say `like = "other"` with the other's fields. A
/// variant can build on another variant.
fn variants(file: &str, table: Table) -> Result<Table, String> {
    let mut out = Table::new();
    for id in table.keys() {
        let mut chain = vec![id.as_str()];
        while let Some(base) = table[chain[chain.len() - 1]].get("like") {
            let base = base.as_str().unwrap_or_default();
            if !table.contains_key(base) || chain.contains(&base) {
                return Err(format!("{file}.toml, [{id}]: can't be like \"{base}\""));
            }
            chain.push(base);
        }
        let mut whole = Table::new();
        for part in chain.iter().rev() {
            if let Value::Table(t) = &table[*part] {
                merge(&mut whole, t.clone());
            }
        }
        whole.remove("like");
        out.insert(id.clone(), Value::Table(whole));
    }
    Ok(out)
}

fn parse<T: serde::de::DeserializeOwned>(file: &str, v: Value) -> Result<T, String> {
    v.try_into()
        .map_err(|e| format!("{file}.toml: {}", clean(e)))
}

fn clean(e: toml::de::Error) -> String {
    e.to_string().trim().to_owned()
}

/// Folder entries in name order, so mods always load in the same order.
fn list(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    all.sort();
    all
}

fn read(path: &Path) -> Result<Table, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    text.parse()
        .map_err(|e| format!("{}: {}", path.display(), clean(e)))
}

fn merge(into: &mut Table, from: Table) {
    for (key, value) in from {
        match (into.get_mut(&key), value) {
            (Some(Value::Table(old)), Value::Table(new)) => merge(old, new),
            (_, value) => {
                into.insert(key, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(s: &str) -> Table {
        s.parse().unwrap()
    }

    #[test]
    fn mods_change_single_fields_and_add_entries() {
        let mut base = table("[ship]\nspeed = 10\ncost = 5");
        merge(&mut base, table("[ship]\nspeed = 20\n[sub]\nspeed = 3"));
        assert_eq!(base["ship"]["speed"].as_integer(), Some(20));
        assert_eq!(base["ship"]["cost"].as_integer(), Some(5));
        assert_eq!(base["sub"]["speed"].as_integer(), Some(3));
    }

    #[test]
    fn colours_parse() {
        assert_eq!(parse_color("#5AB4E5"), Ok([0x5a, 0xb4, 0xe5]));
        assert!(parse_color("blue").is_err());
    }
}
