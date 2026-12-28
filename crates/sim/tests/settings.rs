//! Custom rules on the real data files.

use dl_sim::Content;
use dl_sim::content::Role;
use dl_sim::settings::{Choices, read_choices, write_choices};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn with(all: &[(&str, f64)]) -> Content {
    let choices: Choices = all.iter().map(|(id, v)| ((*id).to_owned(), *v)).collect();
    Content::load_with(&root(), &choices).unwrap()
}

#[test]
fn settings_change_the_numbers_they_name() {
    let old = with(&[]);
    assert!(old.settings.chosen.is_empty() && old.settings.all.len() > 50);
    let new = with(&[
        ("mine_yield", 2.0),
        ("damage", 0.5),
        ("build_speed", 2.0),
        ("province_cities", 5.0),
        ("unknown", 3.0),
    ]);
    let mine = |c: &Content| {
        c.buildings
            .iter()
            .find(|b| b.harvest > 0.0)
            .unwrap()
            .harvest
    };
    assert_eq!(mine(&new), mine(&old) * 2.0);
    assert_eq!(new.weapons[0].damage, old.weapons[0].damage * 0.5);
    let center = |c: &Content| c.buildings[c.building(Role::Port)].build_days;
    assert_eq!(center(&new), center(&old) * 0.5);
    assert_eq!(new.rules.province.cities, 5);
    // Only what is different and known counts as chosen.
    assert_eq!(new.settings.chosen.len(), 4);
    assert!(with(&[("mine_yield", 1.0)]).settings.chosen.is_empty());
}

#[test]
fn every_setting_and_preset_loads_at_its_limits() {
    let all = with(&[]).settings;
    for end in [0, 1] {
        let pick = |s: &dl_sim::settings::Setting| [s.min, s.max][end];
        let values: Vec<(&str, f64)> = all.all.iter().map(|s| (s.id.as_str(), pick(s))).collect();
        with(&values);
    }
    for p in &all.presets {
        let c = Content::load_with(&root(), &p.values).unwrap();
        assert_eq!(c.settings.chosen, p.values, "{}", p.name);
    }
}

#[test]
fn choices_are_kept_for_the_next_game() {
    let path = std::env::temp_dir().join(format!("dl-rules-{}.toml", std::process::id()));
    let choices = Choices::from([("damage".to_owned(), 1.5), ("projects".to_owned(), 4.0)]);
    write_choices(&path, &choices).unwrap();
    assert_eq!(read_choices(&path), choices);
    std::fs::remove_file(&path).unwrap();
    assert!(read_choices(&path).is_empty());
}
