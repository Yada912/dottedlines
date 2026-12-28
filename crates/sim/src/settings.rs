//! Custom rules: numbers of the data that players change when they start a game.
//! See `data/settings.toml`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use toml::{Table, Value};

/// The settings that differ from the usual rules, by id.
pub type Choices = BTreeMap<String, f64>;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Settings {
    pub all: Vec<Setting>,
    pub presets: Vec<Preset>,
    /// What this game was started with.
    pub chosen: Choices,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub name: String,
    pub about: String,
    pub values: Choices,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    #[serde(default)]
    pub id: String,
    pub group: String,
    pub name: String,
    pub about: String,
    #[serde(default)]
    pub scale: Vec<String>,
    #[serde(default)]
    pub divide: Vec<String>,
    #[serde(default)]
    pub set: String,
    #[serde(default = "quarter")]
    pub min: f64,
    #[serde(default = "four")]
    pub max: f64,
    #[serde(default)]
    pub step: f64,
    /// The rules need whole numbers here.
    #[serde(default)]
    pub whole: bool,
    #[serde(default)]
    pub unit: String,
    /// The value without a choice.
    #[serde(default)]
    pub usual: f64,
}

fn quarter() -> f64 {
    0.25
}
fn four() -> f64 {
    4.0
}

impl Setting {
    /// Whether it multiplies numbers instead of replacing one.
    pub fn is_factor(&self) -> bool {
        self.set.is_empty()
    }
}

/// Reads the settings and changes the other files as chosen. Choices that no
/// setting knows, from a mod that is off, are left out.
pub(crate) fn apply(
    files: &mut BTreeMap<&str, Table>,
    choices: &Choices,
) -> Result<Settings, String> {
    let mut table = files.remove("settings").unwrap_or_default();
    let fail = |e: toml::de::Error| format!("settings.toml: {}", e.to_string().trim());
    let presets = table.remove("presets").unwrap_or(Value::Array(Vec::new()));
    let mut out = Settings {
        presets: presets.try_into().map_err(fail)?,
        ..Settings::default()
    };
    for (id, v) in table {
        let mut s: Setting = v.try_into().map_err(|e: toml::de::Error| {
            format!("settings.toml, [{id}]: {}", e.to_string().trim())
        })?;
        s.id = id;
        let chosen = choices.get(&s.id).copied().filter(|v| v.is_finite());
        s.usual = 1.0;
        let paths = s.scale.iter().map(|p| (p, false));
        let paths = paths.chain(s.divide.iter().map(|p| (p, true)));
        for (path, divide) in paths {
            let by = chosen.unwrap_or(1.0).clamp(s.min, s.max);
            let by = if divide { 1.0 / by } else { by };
            change(files, &s.id, path, s.whole, &mut |v| v * by)?;
        }
        if !s.is_factor() {
            let mut old = 0.0;
            let new = chosen.map(|v| v.clamp(s.min, s.max));
            change(files, &s.id, &s.set, s.whole, &mut |v| {
                old = v;
                new.unwrap_or(v)
            })?;
            s.usual = old;
        }
        if let Some(v) = chosen.filter(|v| (v - s.usual).abs() > 1e-9) {
            out.chosen.insert(s.id.clone(), v.clamp(s.min, s.max));
        }
        out.all.push(s);
    }
    // In the order of the file as far as groups go; the names sort within them.
    let known = |id: &String| out.all.iter().any(|s| s.id == *id);
    for p in &out.presets {
        if let Some(id) = p.values.keys().find(|id| !known(id)) {
            return Err(format!(
                "settings.toml: {} changes \"{id}\", which isn't there",
                p.name
            ));
        }
    }
    Ok(out)
}

/// Changes every number that a path like `units.*.cost` leads to.
fn change(
    files: &mut BTreeMap<&str, Table>,
    id: &str,
    path: &str,
    whole: bool,
    by: &mut dyn FnMut(f64) -> f64,
) -> Result<(), String> {
    let missing = || format!("settings.toml, [{id}]: \"{path}\" leads to no number");
    let (file, rest) = path.split_once('.').ok_or_else(missing)?;
    let table = files.get_mut(file).ok_or_else(missing)?;
    let keys: Vec<&str> = rest.split('.').collect();
    match walk_table(table, &keys, whole, by) {
        0 => Err(missing()),
        _ => Ok(()),
    }
}

fn walk_table(t: &mut Table, keys: &[&str], whole: bool, by: &mut dyn FnMut(f64) -> f64) -> u32 {
    match keys {
        ["*", rest @ ..] => t.iter_mut().map(|(_, v)| walk(v, rest, whole, by)).sum(),
        [key, rest @ ..] => t.get_mut(*key).map_or(0, |v| walk(v, rest, whole, by)),
        [] => 0,
    }
}

fn walk(v: &mut Value, keys: &[&str], whole: bool, by: &mut dyn FnMut(f64) -> f64) -> u32 {
    let old = match (&mut *v, keys) {
        (Value::Float(x), []) => *x,
        (Value::Integer(x), []) => *x as f64,
        (Value::Table(t), keys) => return walk_table(t, keys, whole, by),
        (Value::Array(all), ["*", rest @ ..]) => {
            return all.iter_mut().map(|v| walk(v, rest, whole, by)).sum();
        }
        // An entry of a list goes by its id, or by what it is on.
        (Value::Array(all), [key, rest @ ..]) => {
            let is = |v: &Value| {
                ["id", "on"]
                    .iter()
                    .any(|f| v.get(f).and_then(Value::as_str) == Some(key))
            };
            return match all.iter_mut().find(|v| is(v)) {
                Some(v) => walk(v, rest, whole, by),
                None => 0,
            };
        }
        _ => return 0,
    };
    let new = by(old);
    // Nothing disappears by rounding.
    let least = if old > 0.0 && new > 0.0 { 1 } else { i64::MIN };
    *v = match whole {
        true => Value::Integer((new.round() as i64).max(least)),
        false => Value::Float(new),
    };
    1
}

/// Reads the choices a player made last time.
pub fn read_choices(path: &Path) -> Choices {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    toml::from_str(&text).unwrap_or_default()
}

pub fn write_choices(path: &Path, choices: &Choices) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(fail)?;
    }
    let lines: String = choices
        .iter()
        .map(|(id, v)| format!("{id} = {v:?}\n"))
        .collect();
    std::fs::write(path, lines).map_err(fail)
}
