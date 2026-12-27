//! Names for nations and cities. Each nation has a culture, and everything it
//! founds is named from that culture's word parts.

use crate::content::{Names, Rgb};
use crate::game::*;
use crate::noise::Rng;
use serde::{Deserialize, Serialize};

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

impl Game {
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
    fn parts_join_cleanly() {
        assert_eq!(join("Nova", "ara"), "Novara");
        assert_eq!(join("Hal", "land"), "Haland");
        assert_eq!(join("Ask", "vik"), "Askvik");
    }
}
