//! Names for nations and cities. Each nation has a culture, and everything it
//! founds is named from that culture's word parts.

use crate::content::{Names, Rgb};
use crate::game::*;
use crate::noise::Rng;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Word parts that sound like they belong together.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Culture {
    pub name: String,
    /// What names begin with.
    pub roots: Vec<String>,
    /// Ends the name of a country.
    pub land: Vec<String>,
    /// Ends the name of a city, and of a city by the sea.
    pub city: Vec<String>,
    pub coast: Vec<String>,
    /// How the country is titled, with {} for its name.
    pub titles: Vec<String>,
    /// How a city is named after an older one near it.
    pub daughters: Vec<String>,
    /// What units are called, by the word the patterns use for it.
    #[serde(default)]
    pub words: BTreeMap<String, Vec<String>>,
}

/// Who a nation is before the game starts.
#[derive(Clone, Debug)]
pub struct Identity {
    pub name: String,
    pub culture: String,
    /// The capital is named after the same root as the country.
    pub root: String,
    pub color: Rgb,
    /// Index in the difficulty levels.
    pub level: usize,
}

/// Puts two word parts together without doubled vowels or triple letters.
fn join(a: &str, b: &str) -> String {
    let vowel = |c: char| "aeiou".contains(c.to_ascii_lowercase());
    let (last, first) = (a.chars().last(), b.chars().next());
    match (last, first) {
        (Some(l), Some(f)) if l == f || (vowel(l) && vowel(f)) => {
            let cut = a.len() - l.len_utf8();
            format!("{}{b}", &a[..cut])
        }
        _ => format!("{a}{b}"),
    }
}

fn pick<'a>(rng: &mut Rng, list: &'a [String]) -> &'a str {
    list.get(rng.below(list.len())).map_or("", |s| s)
}

/// The full name of a country of this culture.
pub fn suggest(c: &Culture, seed: u64) -> String {
    country(c, &mut Rng::new(seed)).0
}

/// A country's full name and its root.
fn country(c: &Culture, rng: &mut Rng) -> (String, String) {
    let root = pick(rng, &c.roots).to_owned();
    let plain = join(&root, pick(rng, &c.land));
    (pick(rng, &c.titles).replace("{}", &plain), root)
}

impl Names {
    /// The rivals of a world. The same seed always gives the same ones, and
    /// asking for more keeps those that were there.
    pub fn rivals(&self, seed: u64, count: usize) -> Vec<Identity> {
        let mut rng = Rng::new(seed ^ 0x4a11);
        let mut ids: Vec<&String> = self.cultures.keys().collect();
        for i in (1..ids.len()).rev() {
            ids.swap(i, rng.below(i + 1));
        }
        let mut out: Vec<Identity> = Vec::new();
        for (i, &color) in self.colors.iter().take(count).enumerate() {
            // Every culture is used once before any comes back.
            let culture = ids[i % ids.len()];
            let mut made = country(&self.cultures[culture], &mut rng);
            for _ in 0..20 {
                if out.iter().all(|o| o.root != made.1) {
                    break;
                }
                made = country(&self.cultures[culture], &mut rng);
            }
            out.push(Identity {
                name: made.0,
                culture: culture.clone(),
                root: made.1,
                color,
                level: 1,
            });
        }
        out
    }
}

/// The first letters of a nation's name and "National Ship", as its ships carry them.
fn navy(nation: &str) -> String {
    let small = |w: &&str| w.chars().next().is_some_and(char::is_uppercase);
    let first = nation.split([' ', '-']).filter(small);
    first.filter_map(|w| w.chars().next()).collect::<String>() + "NS"
}

/// "II", "III" and so on, for what is named after something lost or taken.
fn numeral(mut n: u32) -> String {
    let mut out = String::new();
    for (by, text) in [(10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while n >= by {
            out += text;
            n -= by;
        }
    }
    out
}

impl Game {
    /// A name for a new unit that says whose it is and where it is from.
    pub(crate) fn unit_name(&mut self, owner: u8, home: u32, kind: usize, plain: &str) -> String {
        let k = &self.content.units[kind];
        let class = k.class as usize;
        let raised = &mut self.nations[owner as usize].raised;
        raised.resize(raised.len().max(class + 1), 0);
        raised[class] += 1;
        let count = raised[class];
        let names = &self.content.names;
        let patterns = match k.called.is_empty() {
            true => names.units.get(&k.class).map_or(&[][..], |p| p),
            false => &k.called,
        };
        let numbered = format!("{plain} {count}");
        let nation = &self.nations[owner as usize];
        let city = self.cities.get(home as usize);
        let city = city.map_or(nation.name.as_str(), |c| c.name.as_str());
        let culture = names.cultures.get(&nation.culture);
        let culture = culture.or(names.cultures.values().next());
        let none = BTreeMap::new();
        let words = culture.map_or(&none, |c| &c.words);
        // Troops and squadrons keep to the word of their city. Ships go through
        // the list, each nation from another place in it.
        let sum = |s: &str| s.bytes().fold(7usize, |a, b| a * 31 % 9973 + b as usize);
        let fill = |pattern: &str, turn: usize| {
            let own = pattern.contains("{city}");
            let mut out = String::new();
            for (i, part) in pattern.split(['{', '}']).enumerate() {
                match (i % 2, part) {
                    (0, text) => out += text,
                    (_, "nth") => out += &crate::division::ordinal(count),
                    (_, "n") => out += &count.to_string(),
                    (_, "city") => out += city,
                    (_, "navy") => out += &navy(&nation.name),
                    (_, "kind") => out += plain,
                    (_, word) => {
                        let list = words.get(word).filter(|l| !l.is_empty())?;
                        let at = match own {
                            true => sum(city) + turn,
                            false => sum(&nation.name) + count as usize + turn,
                        };
                        out += &list[at % list.len()];
                    }
                }
            }
            Some(out)
        };
        let taken = |name: &String| self.units.iter().any(|u| u.name == *name);
        for turn in 0..20 {
            for p in patterns {
                if let Some(name) = fill(p, turn).filter(|n| !taken(n)) {
                    return name;
                }
            }
        }
        // Every name is in use, so this is the second of that name.
        let first = patterns.first().and_then(|p| fill(p, 0));
        let Some(first) = first else { return numbered };
        let more = (2..200).map(|n| format!("{first} {}", numeral(n)));
        { more }.find(|n| !taken(n)).unwrap_or(numbered)
    }

    pub(crate) fn rename_unit(&mut self, nation: u8, id: u32, name: &str) -> Done {
        let name = crate::division::short_name(name)?;
        let i = self.own_unit(nation, id)?;
        self.units[i].name = name;
        Ok(())
    }

    pub(crate) fn city_name(&mut self, nation: u8, cell: u32) -> String {
        let n = &self.nations[nation as usize];
        let names = &self.content.names;
        let Some(c) = (names.cultures.get(&n.culture)).or(names.cultures.values().next()) else {
            return "City".into();
        };
        let grid = &self.world.grid;
        let mine = self.cities.iter().filter(|x| x.owner == nation);
        let near = mine.min_by(|a, b| grid.dist(a.cell, cell).total_cmp(&grid.dist(b.cell, cell)));
        let coast = self.world.is_coast(cell);
        let mut name = String::new();
        for _ in 0..60 {
            let rng = &mut self.rng;
            let ends = if coast && rng.f32() < 0.6 {
                &c.coast
            } else {
                &c.city
            };
            name = match near {
                None => join(&n.root, pick(rng, ends)),
                // Names like "New Halstad" stay rare and never pile up.
                Some(old) if !old.name.contains(' ') && rng.f32() < 0.12 => {
                    pick(rng, &c.daughters).replace("{}", &old.name)
                }
                Some(_) => join(pick(rng, &c.roots), pick(rng, ends)),
            };
            if self.cities.iter().all(|x| x.name != name) {
                break;
            }
        }
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navies_and_numbers() {
        assert_eq!(navy("Republic of Castaria"), "RCNS");
        assert_eq!(navy("Novo-Tver Union"), "NTUNS");
        assert_eq!([2, 4, 19].map(numeral), ["II", "IV", "XIX"]);
    }

    #[test]
    fn parts_join_cleanly() {
        assert_eq!(join("Nova", "ara"), "Novara");
        assert_eq!(join("Hal", "land"), "Haland");
        assert_eq!(join("Ask", "vik"), "Askvik");
    }
}
