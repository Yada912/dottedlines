//! Divisions: presets of units that are raised, shown and sent as one.

use crate::game::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What a division is made of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    /// Designs and how many of each.
    pub units: Vec<(usize, u32)>,
}

impl Preset {
    /// The design it has most of, which stands for the whole.
    pub fn face(&self) -> Option<usize> {
        let most = self.units.iter().map(|u| u.1).max()?;
        self.units.iter().find(|u| u.1 == most).map(|u| u.0)
    }
}

/// Units with this id as their group belong to it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Division {
    pub id: u32,
    pub owner: u8,
    pub name: String,
}

pub(crate) fn ordinal(n: u32) -> String {
    let end = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "1st",
        (2, _) => "2nd",
        (3, _) => "3rd",
        _ => "th",
    };
    match end {
        "th" => format!("{n}th"),
        _ => format!(
            "{}{}",
            if n > 9 {
                (n / 10).to_string()
            } else {
                String::new()
            },
            end
        ),
    }
}

impl Game {
    pub fn division(&self, id: u32) -> Option<&Division> {
        self.divisions.iter().find(|d| d.id == id)
    }

    /// The price of a preset with its discount, the days it takes in a base of
    /// this size, and the building it comes from.
    pub fn preset_cost(
        &self,
        nation: u8,
        preset: &Preset,
        lines: u32,
    ) -> (f64, f64, Option<usize>) {
        let rules = &self.content.rules.division;
        let (mut cost, mut days, mut longest) = (0.0, 0.0, 0.0f64);
        for &(design, count) in &preset.units {
            let k = self.standard(nation, design);
            cost += k.cost * count as f64;
            days += k.build_days * count as f64;
            longest = longest.max(k.build_days);
        }
        let from = preset.units.first();
        let from = from.map(|u| self.standard(nation, u.0).from);
        (
            cost * (1.0 - rules.discount),
            longest.max(days / lines.max(1) as f64),
            from,
        )
    }

    pub fn can_raise_division(&self, nation: u8, city: u32, preset: usize) -> Done {
        let p = self.nations[nation as usize].presets.get(preset);
        let p = p.ok_or("No such division")?;
        for &(design, _) in &p.units {
            self.can_raise(nation, city, design, None)?;
        }
        let (_, _, from) = self.preset_cost(nation, p, 1);
        let from = from.ok_or("It has no units")?;
        let (room, used) = self.support(city, from);
        let count: u32 = p.units.iter().map(|u| u.1).sum();
        if used + count > room {
            return Err(format!(
                "It needs room for {count} and {} are free. Raise the size of the {}",
                room.saturating_sub(used),
                self.content.buildings[from].name.to_lowercase()
            ));
        }
        Ok(())
    }

    pub(crate) fn raise_division(&mut self, nation: u8, city: u32, preset: usize) -> Done {
        self.can_raise_division(nation, city, preset)?;
        let p = self.nations[nation as usize].presets[preset].clone();
        let (cost, _, _) = self.preset_cost(nation, &p, 1);
        if self.nations[nation as usize].money < cost {
            return self.pay(nation, cost);
        }
        let id = self.new_division(nation, city, &p.name);
        let cut = self.content.rules.division.discount;
        for &(design, count) in &p.units {
            for _ in 0..count {
                self.raise(nation, city, design, None, None, false)?;
                let back = self.standard(nation, design).cost * cut;
                let n = &mut self.nations[nation as usize];
                n.money += back;
                n.this_month.military += back;
                let job = self.jobs.last_mut().expect("just added");
                job.division = Some(id);
            }
        }
        Ok(())
    }

    /// Counts divisions of a kind, and names them after a city.
    fn new_division(&mut self, nation: u8, city: u32, kind: &str) -> u32 {
        let same = |d: &&Division| d.owner == nation && d.name.ends_with(kind);
        let taken: Vec<String> = self
            .divisions
            .iter()
            .filter(same)
            .map(|d| d.name.clone())
            .collect();
        let first = |n: u32| format!("{} ", ordinal(n));
        let free = |&n: &u32| !taken.iter().any(|t| t.starts_with(&first(n)));
        let n = (1..).find(free).unwrap_or(1);
        let city = self.cities.get(city as usize).map_or("", |c| &c.name);
        let name = format!("{}{city} {kind}", first(n));
        let id = self.new_id();
        self.divisions.push(Division {
            id,
            owner: nation,
            name,
        });
        id
    }

    /// Makes one division of units that are already there.
    pub(crate) fn form_division(&mut self, nation: u8, ids: &[u32]) -> Done {
        let mut all = Vec::new();
        for &id in ids {
            all.push(self.own_unit(nation, id)?);
        }
        if all.len() < 2 {
            return Err("A division needs two units or more".into());
        }
        let first = self.kind_of(&self.units[all[0]]).domain;
        if all
            .iter()
            .any(|&i| self.kind_of(&self.units[i]).domain != first)
        {
            return Err(
                "Its units have to be of one kind: all on land, at sea or in the air".into(),
            );
        }
        use crate::content::Domain;
        let name = match first {
            Domain::Land => "Division",
            Domain::Air => "Air Wing",
            _ => "Flotilla",
        };
        let home = self.units[all[0]].home;
        let id = self.new_division(nation, home, name);
        for i in all {
            self.units[i].group = Some(id);
        }
        self.forget_divisions();
        Ok(())
    }

    /// Drops divisions that have nobody left.
    pub(crate) fn forget_divisions(&mut self) {
        let (units, jobs) = (&self.units, &self.jobs);
        self.divisions.retain(|d| {
            let id = Some(d.id);
            units.iter().any(|u| u.group == id) || jobs.iter().any(|j| j.division == id)
        });
    }

    pub(crate) fn name_division(&mut self, nation: u8, id: u32, name: &str) -> Done {
        let name = short_name(name)?;
        let d = self.divisions.iter_mut();
        let d = { d }.find(|d| d.id == id && d.owner == nation);
        d.ok_or("No such division")?.name = name;
        Ok(())
    }

    /// Changes a preset, or adds one when there is none at `at`.
    pub(crate) fn save_preset(&mut self, nation: u8, at: usize, mut preset: Preset) -> Done {
        preset.name = short_name(&preset.name)?;
        preset.units.retain(|u| u.1 > 0);
        let most = self.content.rules.division.units;
        if preset.units.iter().map(|u| u.1).sum::<u32>() > most {
            return Err(format!("A division has at most {most} units"));
        }
        let designs = &self.science(nation).designs;
        let mut from = None;
        for &(design, _) in &preset.units {
            let d = designs.get(design).ok_or("No such unit")?;
            let k = &self.content.units[d.kind];
            if *from.get_or_insert(k.from) != k.from {
                return Err("All of its units have to come from the same building".into());
            }
        }
        if from.is_none() {
            return Err("Add a unit first".into());
        }
        let all = &mut self.nations[nation as usize].presets;
        let full = all.len() >= 30;
        match all.get_mut(at) {
            Some(p) => *p = preset,
            None if full => return Err("There are enough of them already".into()),
            None => all.push(preset),
        }
        Ok(())
    }

    pub(crate) fn drop_preset(&mut self, nation: u8, at: usize) -> Done {
        let all = &mut self.nations[nation as usize].presets;
        if at >= all.len() {
            return Err("No such division".into());
        }
        all.remove(at);
        Ok(())
    }

    /// Changes a design of the player's own, or adds one when there is none at
    /// `at`. Units that have it get the new parts like any others.
    pub(crate) fn save_design(
        &mut self,
        nation: u8,
        at: usize,
        name: &str,
        kind: usize,
        picks: BTreeMap<String, Option<usize>>,
    ) -> Done {
        let name = short_name(name)?;
        let k = self.content.units.get(kind).ok_or("No such unit")?;
        self.need_tech(nation, k.tech)?;
        if at < self.content.units.len() {
            return Err("The standard design always has the newest parts".into());
        }
        let s = &mut self.nations[nation as usize].science;
        let full = s.designs.len() >= self.content.units.len() + 60;
        match s.designs.get_mut(at) {
            Some(d) if d.kind == kind => (d.name, d.picks) = (name, picks),
            Some(_) => return Err("Its kind of unit can't change".into()),
            None if full => {
                return Err("There are enough of them already".into());
            }
            None => s.designs.push(crate::tech::Design {
                name,
                kind,
                picks,
                model: 0,
                gone: false,
            }),
        }
        self.refresh_designs(nation);
        Ok(())
    }

    pub(crate) fn drop_design(&mut self, nation: u8, at: usize) -> Done {
        if at < self.content.units.len() {
            return Err("The standard design stays".into());
        }
        let n = &mut self.nations[nation as usize];
        n.science.designs.get_mut(at).ok_or("No such design")?.gone = true;
        for p in &mut n.presets {
            p.units.retain(|u| u.0 != at);
        }
        n.presets.retain(|p| !p.units.is_empty());
        Ok(())
    }
}

pub(crate) fn short_name(name: &str) -> Result<String, String> {
    let name: String = name.trim().chars().take(28).collect();
    if name.is_empty() {
        return Err("It needs a name".into());
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::ordinal;

    #[test]
    fn numbers_read_well() {
        let all = [1, 2, 3, 4, 11, 12, 13, 21, 112, 122].map(ordinal);
        let want = [
            "1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "112th", "122nd",
        ];
        assert_eq!(all, want);
    }
}
