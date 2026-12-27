//! Everything a mod can change, loaded from TOML files.
//!
//! Files in `data/` come first. Each enabled folder in `mods/` can then repeat
//! any of the same files: entries with a known id are changed field by field,
//! and entries with a new id are added.

use crate::maps::MapFile;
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
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BuildingKind {
    pub id: String,
    pub name: String,
    pub role: Role,
    pub cost: f64,
    pub upkeep_per_year: f64,
    pub build_days: f64,
    pub max_level: u8,
    pub housing: f64,
    pub storage: f64,
    pub vehicle: Option<usize>,
    pub vehicles_per_size: u32,
    pub facilities_comfort: f64,
    /// Goods per day and size level.
    pub inputs: Vec<(usize, f64)>,
    pub outputs: Vec<(usize, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Sea,
    Road,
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
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rules {
    pub start_money: f64,
    pub start_radius: u32,
    pub hours_per_second: [f64; 4],
    pub land: LandRules,
    pub city: CityRules,
    pub trade: TradeRules,
    pub road: RoadRules,
    pub ai: AiRules,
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
    pub cost_growth: f64,
    pub start_population: f64,
    pub growth_per_month: f64,
    pub cells_per_1000: f64,
    pub tax_base: f64,
    pub security_cost: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TradeRules {
    pub min_profit: f64,
    pub tariff: f64,
    pub cost_per_1000km: f64,
    pub foreign_partners: usize,
    pub own_partners: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoadRules {
    pub cost_per_cell: f64,
    pub days_per_cell: f64,
    pub max_cells: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiRules {
    pub think_days: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Names {
    #[serde(deserialize_with = "de_color")]
    pub player_color: Rgb,
    pub nations: Vec<NationName>,
    pub city_start: Vec<String>,
    pub city_mid: Vec<String>,
    pub city_end: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NationName {
    pub name: String,
    #[serde(deserialize_with = "de_color")]
    pub color: Rgb,
}

/// Colours are `"#RRGGBB"` in the data files and three bytes in a save.
fn de_color<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Rgb, D::Error> {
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
    vehicles_per_size: u32,
    #[serde(default)]
    facilities_comfort: f64,
    #[serde(default)]
    inputs: BTreeMap<String, f64>,
    #[serde(default)]
    outputs: BTreeMap<String, f64>,
}

const FILES: [&str; 6] = [
    "goods",
    "terrain",
    "buildings",
    "vehicles",
    "rules",
    "names",
];

impl Content {
    /// Loads `root/data` and every enabled mod in `root/mods`.
    pub fn load(root: &Path) -> Result<Self, String> {
        let mut folders = vec![root.join("data")];
        let mut mods = Vec::new();
        for dir in list(&root.join("mods")) {
            let about = dir.join("mod.toml");
            if !about.is_file() {
                continue;
            }
            let about = read(&about)?;
            if about.get("enabled").and_then(Value::as_bool) != Some(false) {
                let name = about.get("name").and_then(Value::as_str);
                let folder = dir.file_name().unwrap_or_default().to_string_lossy();
                mods.push(name.unwrap_or(&folder).to_owned());
                folders.push(dir);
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
        let mut content = Self::build(merged)?;
        content.maps = maps;
        content.mods = mods;
        Ok(content)
    }

    fn build(mut merged: BTreeMap<&str, Table>) -> Result<Self, String> {
        let mut take = |file: &str| merged.remove(file).unwrap_or_default();
        let raw_goods: Vec<(String, RawGood)> = entries("goods", take("goods"))?;
        let mut raw_terrain: Vec<(String, RawTerrain)> = entries("terrain", take("terrain"))?;
        raw_terrain.sort_by_key(|(_, t)| -t.priority);
        let raw_buildings: Vec<(String, RawBuilding)> = entries("buildings", take("buildings"))?;
        let mut vehicles = Vec::new();
        for (id, v) in entries::<VehicleKind>("vehicles", take("vehicles"))? {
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

        let mut buildings = Vec::new();
        for (id, b) in &raw_buildings {
            let vehicle = match &b.vehicle {
                None => None,
                Some(v) => Some(vehicles.iter().position(|x| x.id == *v).ok_or_else(|| {
                    format!("buildings.toml: there is no vehicle called \"{v}\"")
                })?),
            };
            buildings.push(BuildingKind {
                id: id.clone(),
                name: b.name.clone(),
                role: b.role,
                cost: b.cost,
                upkeep_per_year: b.upkeep_per_year,
                build_days: b.build_days,
                max_level: b.max_level.max(1),
                housing: b.housing,
                storage: b.storage,
                vehicle,
                vehicles_per_size: b.vehicles_per_size,
                facilities_comfort: b.facilities_comfort,
                inputs: amounts("buildings", &b.inputs)?,
                outputs: amounts("buildings", &b.outputs)?,
            });
        }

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
        if names.nations.is_empty() || names.city_start.is_empty() || names.city_end.is_empty() {
            return Err("names.toml: every list of names needs at least one entry".into());
        }
        Ok(Self {
            goods,
            terrain,
            buildings,
            vehicles,
            rules: parse("rules", Value::Table(take("rules")))?,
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
