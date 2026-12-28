//! The panels for units, bases, contacts, war and peace.

use crate::hud::{figure, right};
use crate::play::{Play, Select};
use crate::style::*;
use crate::symbols::{JAM, icon};
use dl_sim::NONE;
use dl_sim::content::{Class, Domain, Guidance, UnitKind};
use dl_sim::game::{Command, PLAYER, Tone};
use dl_sim::units::{Behaviour, Fire, Host, Mission, Movement, Order, Unit, WhenLow};
use egui::{Button, Color32, Rect, RichText, Sense, Ui, Vec2, vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Economy,
    Companies,
    Forces,
    World,
}

pub type Change = Box<dyn Fn(&mut Behaviour)>;

fn picture(ui: &mut Ui, class: Option<Class>, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(24.0, 18.0), Sense::hover());
    icon(ui.painter(), r.center(), 7.5, class, color);
}

/// Buttons in a row of which one is chosen. Returns a new choice.
fn choose<T: Copy + PartialEq>(
    ui: &mut Ui,
    name: &str,
    now: Option<T>,
    all: &[(T, &str, &str)],
) -> Option<T> {
    let mut new = None;
    ui.horizontal(|ui| {
        label(ui, 80.0, name);
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.spacing_mut().button_padding.x = 7.0;
        for &(v, text, hint) in all {
            let b = Button::selectable(now == Some(v), text);
            if ui.add(b).on_hover_text(hint).clicked() {
                new = Some(v);
            }
        }
    });
    new
}

impl Play {
    pub fn tabs(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.spacing_mut().button_padding.x = 6.0;
            for (tab, name) in [
                (Tab::Economy, "Economy"),
                (Tab::Companies, "Companies"),
                (Tab::Forces, "Forces"),
                (Tab::World, "World"),
            ] {
                let offers = self
                    .game
                    .wars
                    .iter()
                    .any(|w| w.other(PLAYER).is_some_and(|o| w.offer == Some(o)));
                let mark = if tab == Tab::World && offers {
                    " !"
                } else {
                    ""
                };
                let b = Button::selectable(self.tab == tab, format!("{name}{mark}"));
                if ui.add(b.min_size(vec2(56.0, 26.0))).clicked() {
                    self.tab = tab;
                }
            }
        });
        ui.add_space(4.0);
    }

    /// The player's bases, what they can raise, and every unit.
    pub fn forces(&mut self, ui: &mut Ui) {
        let n = &self.game.nations[PLAYER as usize];
        let mine = self.game.units.iter().filter(|u| u.owner == PLAYER);
        let upkeep: f64 = mine.clone().map(|u| self.game.unit_upkeep(u)).sum();
        let count = mine.count();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            figure(ui, "Units", RichText::new(count.to_string()));
            figure(ui, "Per month", gain(-upkeep / 12.0));
            figure(ui, "Destroyed", RichText::new(n.kills.to_string()));
            figure(ui, "Lost", RichText::new(n.losses.to_string()));
            figure(ui, "Shot down", RichText::new(n.intercepted.to_string()))
                .on_hover_text("Enemy missiles intercepted");
        });
        self.base_list(ui);

        section(ui, "Units");
        if count == 0 {
            ui.label(RichText::new("None yet. Raise some at a base above.").color(DIM));
        }
        for (domain, name) in [
            (Domain::Land, "Land"),
            (Domain::Sea, "Ships"),
            (Domain::Sub, "Submarines"),
            (Domain::Air, "Aircraft"),
            (Domain::Orbit, "Satellites"),
        ] {
            let mut list: Vec<Unit> = Vec::new();
            for u in &self.game.units {
                if u.owner == PLAYER && self.game.kind_of(u).domain == domain {
                    list.push(u.clone());
                }
            }
            if list.is_empty() {
                continue;
            }
            // Groups stay together in the list.
            list.sort_by_key(|u| (u.group.is_none(), u.group, u.kind, u.id));
            ui.label(RichText::new(name).small().color(DIM));
            let mut last = None;
            for u in list {
                // A gap where one group ends and the next begins.
                if last.is_some_and(|g| g != u.group) {
                    ui.add_space(5.0);
                }
                last = Some(u.group);
                self.unit_row(ui, &u);
            }
        }
    }

    fn unit_row(&mut self, ui: &mut Ui, u: &Unit) {
        let k = self.game.kind_of(u);
        let share = (u.hp / k.hp) as f32;
        let class = k.class;
        let on = self.selected == Some(Select::Units) && self.picked.contains(&u.id);
        let size = vec2(ui.available_width(), 31.0);
        let (rect, r) = ui.allocate_exact_size(size, Sense::click());
        let color = match on || r.hovered() {
            true => ACCENT,
            false => TEXT,
        };
        let at = rect.left_center() + vec2(9.0, 0.0);
        crate::symbols::icon(ui.painter(), at, 7.5, Some(class), color);
        let wide = rect.width() - 24.0 - 40.0;
        let kind = &self.game.nations[PLAYER as usize].science.designs[u.design].name;
        let at = rect.min + vec2(24.0, 0.0);
        line(ui, at, wide, &u.name, 13.0, color);
        let text = format!("{kind}, {}", self.doing(u));
        line(ui, at + vec2(0.0, 16.0), wide, &text, 10.5, DIM);
        let bar = Rect::from_min_size(rect.right_center() - vec2(34.0, 2.5), vec2(34.0, 5.0));
        ui.painter().rect_filled(bar, 0.0, BACK);
        let mut full = bar;
        full.set_width(bar.width() * share);
        ui.painter().rect_filled(full, 0.0, health(share));
        let tier = &self.game.content.rules.war.tiers[u.tier as usize].name;
        let hint = format!("{kind}, {}. Shift-click to add", tier.to_lowercase());
        if r.on_hover_text(hint).clicked() {
            let add = ui.input(|i| i.modifiers.shift);
            self.pick_units(&[u.id], add);
            if !add {
                let at = self.unit_pos(u);
                self.camera.look_at(at);
            }
        }
    }

    /// What a unit is up to, in a word or two.
    pub fn doing(&self, u: &Unit) -> &'static str {
        if u.training > 0.0 {
            return "training";
        }
        if u.aboard.is_some() {
            return "aboard";
        }
        let full = u.fuel >= self.game.kind_of(u).range_km * 0.98;
        match u.order {
            _ if self.game.kind_of(u).domain == Domain::Orbit => "in orbit",
            _ if u.thirsty && u.based.is_none() => "refuelling",
            Order::Hold if u.based.is_some() => {
                if full {
                    "ready"
                } else {
                    "refuelling"
                }
            }
            _ if u.based.is_some() && self.game.grounded_by(u.pos).is_some() => "waits for weather",
            _ if u.based.is_some() && full => "waiting",
            _ if u.based.is_some() => "getting ready",
            Order::Hold if u.dug >= 0.9 => "dug in",
            Order::Hold => "holding",
            Order::Move(_) => "moving",
            Order::Attack(_) => "attacking",
            Order::Strike(_) => "striking",
            Order::Patrol(_) => "patrolling",
            Order::Escort(_) => "escorting",
            Order::Convoy(_) => "with merchants",
            Order::Refuel(_) => "giving fuel",
            Order::Board(_) => "boarding",
            Order::Land(_) => "landing",
            Order::Base(_) | Order::Return => "returning",
        }
    }

    pub fn kind_facts(&self, ui: &mut Ui, k: &UnitKind) {
        ui.set_width(250.0);
        ui.label(RichText::new(&k.name).color(Color32::WHITE));
        row(ui, "Price", money(k.cost));
        row(ui, "Time", format!("{:.0} days", k.build_days));
        row(ui, "Per year", money(k.upkeep_per_year));
        row(ui, "Full repair", money(k.repair_cost));
        self.abilities(ui, k);
        for &w in &k.weapons {
            let w = &self.game.arms[w];
            row(ui, &w.name, format!("{:.0} km", w.range_km));
        }
    }

    fn abilities(&self, ui: &mut Ui, k: &UnitKind) {
        let mut facts: Vec<(&str, String)> = Vec::new();
        if k.speed_kmh > 0.0 {
            facts.push(("Speed", format!("{:.0} km/h", k.speed_kmh)));
        }
        for (name, km) in [
            ("Reach", k.range_km as f32),
            ("Air radar", k.radar_air_km),
            ("Sea radar", k.radar_sea_km),
            ("Ground radar", k.radar_land_km),
            ("Sonar", k.sonar_km),
            ("Listening", k.esm_km),
            ("Jamming", k.jam_km),
        ] {
            if km > 0.0 {
                facts.push((name, format!("{km:.0} km")));
            }
        }
        if k.lift > 0 {
            facts.push(("Carries", format!("{} land units", k.lift)));
        }
        if k.hangar > 0 {
            facts.push(("Hangar", format!("{} flights", k.hangar)));
        }
        if k.tanker > 0.0 {
            facts.push(("Refuels", "aircraft in the air".into()));
        }
        for (name, value) in facts {
            row(ui, name, value);
        }
    }

    /// The selected units.
    pub fn units_panel(&mut self, ui: &mut Ui) {
        self.picked
            .retain(|&id| self.game.unit(id).is_some_and(|u| u.owner == PLAYER));
        let all: Vec<Unit> = self
            .picked
            .iter()
            .filter_map(|&id| self.game.unit(id).cloned())
            .collect();
        let Some(first) = all.first() else {
            self.selected = None;
            return;
        };
        if ui.link("Back to forces").clicked() {
            self.selected = None;
            self.tab = Tab::Forces;
        }
        if all.len() == 1 {
            self.one_unit(ui, first);
        } else {
            self.group_facts(ui, &all);
        }
        if self.game.kind_of(first).domain != Domain::Orbit {
            self.training(ui, &all);
            self.mission(ui, &all);
        }
        if self.game.kind_of(first).domain != Domain::Orbit {
            self.behaviour(ui, &all);
        }
        if all.len() == 1 {
            self.equipment(ui, first);
        }
        self.new_parts(ui, &all);
    }

    /// How a group stands as a whole.
    fn group_facts(&mut self, ui: &mut Ui, all: &[Unit]) {
        self.division_of(ui, all);
        let mut classes: Vec<(Class, usize)> = Vec::new();
        let (mut hp, mut most, mut rounds, mut full) = (0.0, 0.0, 0.0, 0.0);
        for u in all {
            let k = self.game.kind_of(u);
            match classes.iter_mut().find(|c| c.0 == k.class) {
                Some(c) => c.1 += 1,
                None => classes.push((k.class, 1)),
            }
            hp += u.hp;
            most += k.hp;
            for (&w, &a) in k.weapons.iter().zip(&u.ammo) {
                // Every weapon counts the same, however many shots it carries.
                let size = self.game.arms[w].magazine as f64;
                if size > 0.0 {
                    rounds += a as f64 / size;
                    full += 1.0;
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (class, n) in classes {
                picture(ui, Some(class), TEXT);
                ui.label(RichText::new(format!("{n} ")).monospace())
                    .on_hover_text(class.name());
            }
        });
        let share = hp / most.max(1.0);
        meter(
            ui,
            "Condition",
            share,
            health(share as f32),
            "Of the whole group",
        );
        if full > 0.0 {
            let share = rounds / full;
            let hint = "Shots left. Magazines are filled at a base";
            meter(ui, "Ammunition", share, health(share as f32), hint);
        }
    }

    /// What the selected units do by themselves, and against whom.
    fn mission(&mut self, ui: &mut Ui, all: &[Unit]) {
        if !all.iter().any(|u| self.game.kind_of(u).speed_kmh > 0.0) {
            return;
        }
        section(ui, "Mission");
        let now = all[0].plan;
        let mut change: Vec<Change> = Vec::new();
        let shown = all.iter().all(|u| u.plan.mission == now.mission);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.spacing_mut().button_padding.x = 5.0;
            for (m, text, hint) in [
                (
                    Mission::Command,
                    "Command",
                    "Do what their area needs: patrol, escort, guard, or attack in a war (U)",
                ),
                (
                    Mission::StandBy,
                    "Stand by",
                    "Wait for orders, and meet enemies that come close",
                ),
                (
                    Mission::Attack,
                    "Attack",
                    "Go for the nearest enemy cities, one after the other",
                ),
                (
                    Mission::Defend,
                    "Defend",
                    "Throw enemies off your land and out of your waters",
                ),
                (
                    Mission::Hunt,
                    "Hunt",
                    "Seek out enemy units, far away too. Groups go for one target together",
                ),
                (
                    Mission::Guard,
                    "Guard",
                    "Look after the key places of their home province. Choose them in its Defence tab",
                ),
            ] {
                let b = Button::selectable(shown && now.mission == m, text);
                if ui.add(b).on_hover_text(hint).clicked() {
                    change.push(Box::new(move |p| p.mission = m));
                }
            }
        });
        let same = all.iter().all(|u| u.plan.against == now.against);
        let name = |n: u8| self.game.nations[n as usize].name.clone();
        ui.horizontal(|ui| {
            label(ui, 80.0, "Against");
            let text = match now.against {
                _ if !same => "Different ones".into(),
                Some(n) => name(n),
                None => "Every enemy".into(),
            };
            egui::ComboBox::from_id_salt("against")
                .selected_text(text)
                .width(170.0)
                .show_ui(ui, |ui| {
                    let mut list = vec![None];
                    let n = self.game.nations.len() as u8;
                    list.extend((0..n).map(Some).filter(|&n| {
                        let x = n.map(|n| &self.game.nations[n as usize]);
                        n != Some(PLAYER) && x.is_some_and(|x| x.started && !x.fallen)
                    }));
                    for a in list {
                        let text = a.map_or("Every enemy".into(), name);
                        let war = a.is_some_and(|a| self.game.at_war(PLAYER, a));
                        let color = if war { BAD } else { TEXT };
                        let text = RichText::new(text).color(color);
                        if ui
                            .selectable_label(same && now.against == a, text)
                            .clicked()
                        {
                            change.push(Box::new(move |p| p.against = a));
                        }
                    }
                });
        });
        let waits = match now.against {
            Some(a) if !self.game.at_war(PLAYER, a) => {
                Some(format!("You are not at war with {}.", name(a)))
            }
            None if self.game.enemies(PLAYER).is_empty() => {
                Some("They start when you are at war.".into())
            }
            _ => None,
        };
        if let Some(text) = waits
            && now.mission != Mission::StandBy
        {
            ui.label(RichText::new(text).small().color(WARN));
        }
        // The guns hold them back whatever the mission says.
        if now.mission != Mission::StandBy && all.iter().any(|u| u.plan.fire != Fire::Free) {
            let text = "Set weapons to Free, or they won't seek a fight.";
            ui.label(RichText::new(text).small().color(WARN));
        }
        self.change_plans(all, &change);
    }

    /// Its name, which can be changed, and what it is.
    fn unit_title(&mut self, ui: &mut Ui, u: &Unit) {
        if let Some((_, text)) = self.rename.as_mut().filter(|r| r.0 == u.id) {
            let edit = egui::TextEdit::singleline(text).desired_width(200.0);
            let r = ui.add(edit.char_limit(28));
            r.request_focus();
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) || r.clicked_elsewhere() {
                let name = std::mem::take(text);
                self.rename = None;
                self.send(Command::RenameUnit { unit: u.id, name });
            }
        } else {
            ui.horizontal(|ui| {
                title(ui, &u.name);
                right(ui, |ui| {
                    if ui.small_button("Rename").clicked() {
                        self.rename = Some((u.id, u.name.clone()));
                    }
                });
            });
        }
        let kind = &self.game.nations[PLAYER as usize].science.designs[u.design].name;
        ui.label(RichText::new(kind).color(DIM));
    }

    fn one_unit(&mut self, ui: &mut Ui, u: &Unit) {
        let k = self.game.kind_of(u).clone();
        self.unit_title(ui, u);
        let share = u.hp / k.hp;
        let color = if share < 0.35 {
            BAD
        } else if share < 0.7 {
            WARN
        } else {
            GOOD
        };
        meter(
            ui,
            "Condition",
            share,
            color,
            "Repaired near a base of its kind",
        );
        if k.domain == Domain::Air {
            let fuel = u.fuel / k.range_km.max(1.0);
            meter(
                ui,
                "Fuel",
                fuel,
                ACCENT,
                "Aircraft turn back in time by themselves",
            );
        }
        if k.domain == Domain::Land && u.dug > 0.0 {
            meter(
                ui,
                "Dug in",
                u.dug,
                GOOD,
                "Harder to see and hit while it stays put",
            );
        }
        let mut doing = self.doing(u).to_owned();
        if let Order::Escort(id) = u.order
            && u.based.is_none()
            && let Some(charge) = self.game.unit(id)
        {
            doing += &format!(" {}", charge.name);
        }
        let place = match (u.based, u.aboard) {
            (Some(Host::City(c)), _) => format!("{doing}, {}", self.game.cities[c as usize].name),
            (Some(Host::Site(_)), _) => format!("{doing} at an outpost"),
            (Some(Host::Unit(s)), _) | (_, Some(s)) => {
                let ship = self.game.unit(s).map_or("", |s| s.name.as_str());
                format!("{doing}, {ship}")
            }
            _ if u.on_own => format!("{doing} on its own"),
            _ => doing,
        };
        row(ui, "Status", place);
        if k.domain == Domain::Orbit {
            row(ui, "Life left", format!("{:.0} days", u.fuel));
        } else if u.home != NONE {
            row(
                ui,
                "Supported by",
                self.game.cities[u.home as usize].name.clone(),
            );
        }
    }

    /// What one unit is armed with, and what it can see and hear.
    fn equipment(&mut self, ui: &mut Ui, u: &Unit) {
        let k = self.game.kind_of(u).clone();
        if !k.weapons.is_empty() {
            section(ui, "Weapons");
        }
        for (i, &w) in k.weapons.iter().enumerate() {
            let w = &self.game.arms[w];
            let hint = format!(
                "{:.0}% to hit, {:.0} damage, every {:.1} hours",
                w.hit * 100.0,
                w.damage,
                w.reload_hours
            );
            ui.horizontal(|ui| {
                ui.label(&w.name).on_hover_text(hint);
                right(ui, |ui| {
                    label(ui, 62.0, &format!("{:.0} km", w.range_km));
                    if w.magazine > 0 {
                        let left = u.ammo[i] as u32;
                        let color = if left == 0 { BAD } else { TEXT };
                        let text = format!("{left}/{}", w.magazine);
                        ui.label(RichText::new(text).monospace().color(color));
                    }
                });
            });
        }
        if k.speed_kmh > 0.0 || k.has_radar() || k.emits() {
            section(ui, "Sensors and movement");
        }
        self.abilities(ui, &k);
        if k.emits() {
            let on = self.game.emits(u);
            let clear = self.game.clear_air(PLAYER, u.pos);
            let (text, color) = match (on, clear < 1.0) {
                (true, true) => ("jammed", JAM),
                (true, false) => ("on, enemies can hear it", WARN),
                (false, _) => ("silent", GOOD),
            };
            row(ui, "Emissions", RichText::new(text).color(color));
        }
    }

    /// The technology units carry, and getting them the newest.
    fn new_parts(&mut self, ui: &mut Ui, all: &[Unit]) {
        section(ui, "Parts");
        if let [u] = all {
            let parts = &self.game.models[u.model].parts;
            let names: Vec<&str> = parts
                .iter()
                .map(|&p| self.game.content.techs[p].name.as_str())
                .collect();
            let text = match names.is_empty() {
                true => "Nothing beyond the plain unit".into(),
                false => names.join(", "),
            };
            ui.label(RichText::new(text).color(DIM));
        }
        let (mut cost, mut days, mut behind, mut busy) = (0.0, 0.0f64, 0, 0.0f64);
        for u in all {
            busy = busy.max(u.refit);
            let i = self.game.units.iter().position(|x| x.id == u.id);
            if let Some((c, d)) = i.and_then(|i| self.game.refit_cost(i))
                && u.refit <= 0.0
            {
                cost += c;
                days = days.max(d);
                behind += 1;
            }
        }
        if busy > 0.0 {
            let text = RichText::new(format!("{busy:.0} days at a base")).color(WARN);
            row(ui, "New parts in", text);
        }
        if behind == 0 {
            if busy <= 0.0 {
                row(ui, "Equipment", RichText::new("up to date").color(GOOD));
            }
            return;
        }
        let have = self.game.nations[PLAYER as usize].money >= cost;
        let b = Button::new(format!("Fit new parts {}", money(cost)));
        let hint = format!("Takes {days:.0} days near a base or supplies");
        if ui.add_enabled(have, b).on_hover_text(hint).clicked() {
            self.send(Command::Refit {
                units: self.picked.clone(),
            });
        }
    }

    /// Its division, or a button to make one.
    fn division_of(&mut self, ui: &mut Ui, all: &[Unit]) {
        let group = all[0]
            .group
            .filter(|_| all.iter().all(|u| u.group == all[0].group));
        let division = group.and_then(|g| self.game.division(g).cloned());
        let Some(d) = division else {
            title(ui, &format!("{} units", all.len()));
            let first = self.game.kind_of(&all[0]).domain;
            if all.iter().all(|u| self.game.kind_of(u).domain == first) {
                let hint = "One marker on the map that moves as one. Ungroup splits it again";
                let b = ui.button("Make them a division");
                if b.on_hover_text(hint).clicked() {
                    self.send(Command::FormDivision {
                        units: self.picked.clone(),
                    });
                }
            }
            return;
        };
        if let Some((_, text)) = self.rename.as_mut().filter(|r| r.0 == d.id) {
            let edit = egui::TextEdit::singleline(text).desired_width(200.0);
            let r = ui.add(edit.char_limit(28));
            r.request_focus();
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) || r.clicked_elsewhere() {
                let name = std::mem::take(text);
                self.rename = None;
                self.send(Command::NameDivision { id: d.id, name });
            }
            return;
        }
        ui.horizontal(|ui| {
            title(ui, &d.name);
            right(ui, |ui| {
                if ui.small_button("Rename").clicked() {
                    self.rename = Some((d.id, d.name.clone()));
                }
            });
        });
        let whole = self.game.units.iter().filter(|u| u.group == Some(d.id));
        let whole = whole.count();
        ui.label(RichText::new(format!("{} of its {whole} units", all.len())).color(DIM));
    }

    fn training(&mut self, ui: &mut Ui, all: &[Unit]) {
        section(ui, "Training");
        let tiers = &self.game.content.rules.war.tiers;
        let low = all.iter().map(|u| u.tier).min().unwrap_or(0) as usize;
        let high = all.iter().map(|u| u.tier).max().unwrap_or(0) as usize;
        let names = if low == high {
            tiers[low].name.clone()
        } else {
            format!("{} to {}", tiers[low].name, tiers[high].name.to_lowercase())
        };
        row(ui, "Level", names).on_hover_text(
            "Better crews hit more, are harder to hit, act further on their own and pick \
             better targets",
        );
        self.experience_rows(ui, all);
        let busy = all.iter().map(|u| u.training).fold(0.0, f64::max);
        if busy > 0.0 {
            row(ui, "Next level in", format!("{busy:.0} days at a base"));
        }
        let ready = |u: &&Unit| u.training <= 0.0 && self.game.experience(u) >= 1.0;
        let costs = all
            .iter()
            .filter(ready)
            .filter_map(|u| self.game.drill_cost(u));
        let costs: Vec<f64> = costs.map(|c| c.0).collect();
        let cost: f64 = costs.iter().sum();
        if cost > 0.0 {
            let have = self.funds() >= cost;
            let some = match costs.len() {
                n if n == all.len() => String::new(),
                n => format!("{n} "),
            };
            let b = Button::new(format!("Train {some}to the next level {}", money(cost)));
            let hint = "Takes some days near a base. They become much better at once, and \
                        cost more a year";
            if ui.add_enabled(have, b).on_hover_text(hint).clicked() {
                self.send(Command::Drill {
                    units: self.picked.clone(),
                });
            }
        }
        if all.iter().any(|u| self.game.exercise(u).is_some()) {
            let mut on = all.iter().all(|u| u.plan.exercise);
            let price: f64 = all
                .iter()
                .filter_map(|u| self.game.exercise(u))
                .map(|e| e.0)
                .sum();
            let hint = format!(
                "Practise near a base while there is nothing else to do, for {} a month",
                money(price * 30.0)
            );
            if ui
                .checkbox(&mut on, "Exercise")
                .on_hover_text(hint)
                .changed()
            {
                let change: Change = Box::new(move |p| p.exercise = on);
                self.change_plans(all, &[change]);
            }
        }
    }

    /// Experience, and what it has brought so far.
    fn experience_rows(&self, ui: &mut Ui, all: &[Unit]) {
        let g = &self.game;
        let last = g.content.rules.war.tiers.len() - 1;
        let grow: Vec<&Unit> = all.iter().filter(|u| (u.tier as usize) < last).collect();
        if grow.is_empty() {
            return;
        }
        let share = grow.iter().map(|u| g.experience(u)).sum::<f64>() / grow.len() as f64;
        let mut hint = "From fights, and from exercises near a base. The next level needs \
                        100%."
            .to_owned();
        if let [u] = all {
            let (step, of) = g.crew_steps(u);
            let tiers = &g.content.rules.war.tiers;
            let (now, base) = (g.crew(u), &tiers[u.tier as usize]);
            let next = &tiers[u.tier as usize + 1];
            let more = |a: f64, b: f64| (a / b - 1.0) * 100.0;
            hint += &format!(
                "\n\nStep {step} of {of} so far:\n{:+.0}% hits\n{:+.0}% hits taken\n\n\
                 As {}, after training:\n{:+.0}% hits\n{:+.0}% hits taken\n{:+.0}% upkeep",
                more(now.hit, base.hit),
                more(now.dodge, base.dodge),
                next.name.to_lowercase(),
                more(next.hit, now.hit),
                more(next.dodge, now.dodge),
                more(next.upkeep, base.upkeep),
            );
        }
        let color = if share >= 1.0 { GOOD } else { ACCENT };
        meter(ui, "Experience", share, color, &hint);
    }

    fn behaviour(&mut self, ui: &mut Ui, all: &[Unit]) {
        section(ui, "Behaviour");
        // A choice shows only when every selected unit has it.
        let same =
            |f: &dyn Fn(&Behaviour) -> u32| all.windows(2).all(|w| f(&w[0].plan) == f(&w[1].plan));
        let now = all[0].plan;
        let mut change: Vec<Change> = Vec::new();
        let armed = all.iter().any(|u| !self.game.kind_of(u).weapons.is_empty());
        let moves = all.iter().any(|u| self.game.kind_of(u).speed_kmh > 0.0);
        let shown = same(&|p| p.movement as u32).then_some(now.movement);
        if moves
            && let Some(v) = choose(
                ui,
                "Movement",
                shown,
                &[
                    (Movement::Direct, "Direct", "The fastest way"),
                    (
                        Movement::Covered,
                        "Covered",
                        "Slower, around known enemies, radar off, harder to see",
                    ),
                    (Movement::Evasive, "Evasive", "Slower and harder to hit"),
                ],
            )
        {
            change.push(Box::new(move |p| p.movement = v));
        }
        let shown = same(&|p| p.when_low as u32).then_some(now.when_low);
        if moves
            && let Some(v) = choose(
                ui,
                "When weak",
                shown,
                &[
                    (
                        WhenLow::FallBack,
                        "Fall back",
                        "Returns to the nearest base for repairs",
                    ),
                    (WhenLow::DigIn, "Dig in", "Stops and digs in"),
                    (WhenLow::FightOn, "Fight on", "Carries on"),
                ],
            )
        {
            change.push(Box::new(move |p| p.when_low = v));
        }
        if moves && now.when_low != WhenLow::FightOn {
            ui.horizontal(|ui| {
                label(ui, 80.0, "Weak below");
                let mut low = (now.low * 100.0).round() as i32;
                if ui
                    .add(egui::Slider::new(&mut low, 5..=90).suffix("%"))
                    .changed()
                {
                    change.push(Box::new(move |p| p.low = low as f64 / 100.0));
                }
            });
        }
        if armed {
            ui.horizontal(|ui| {
                label(ui, 80.0, "Shoot first");
                let name = now.priority.map_or("Best target", Class::name);
                egui::ComboBox::from_id_salt("priority")
                    .selected_text(name)
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        let mut options = vec![None];
                        options.extend(
                            [
                                Class::Infantry,
                                Class::Armour,
                                Class::Artillery,
                                Class::AirDefence,
                                Class::Electronic,
                                Class::Radar,
                                Class::MissileSite,
                                Class::Warship,
                                Class::Carrier,
                                Class::Transport,
                                Class::Submarine,
                                Class::Fighter,
                                Class::Bomber,
                                Class::Support,
                                Class::Tanker,
                            ]
                            .map(Some),
                        );
                        for c in options {
                            let name = c.map_or("Best target", Class::name);
                            if ui.selectable_label(now.priority == c, name).clicked() {
                                change.push(Box::new(move |p| p.priority = c));
                            }
                        }
                    });
            });
        }
        let mut act = now.initiative;
        let tier = &self.game.content.rules.war.tiers[all[0].tier as usize];
        if moves
            && ui
                .checkbox(&mut act, "Act on their own")
                .on_hover_text(format!(
                    "Go to meet enemies without an order. {} crews go up to {:.0} km",
                    tier.name,
                    self.game.crew(&all[0]).initiative_km
                ))
                .changed()
        {
            change.push(Box::new(move |p| p.initiative = act));
        }
        self.change_plans(all, &change);
    }

    pub fn change_plans(&mut self, all: &[Unit], change: &[Change]) {
        if change.is_empty() {
            return;
        }
        for u in all {
            let mut plan = u.plan;
            change.iter().for_each(|c| c(&mut plan));
            self.send(Command::Behave {
                units: vec![u.id],
                plan,
            });
        }
    }

    /// Whether anything selected can hit a place on land.
    pub fn can_strike(&self) -> bool {
        let units = self.picked.iter().filter_map(|&id| self.game.unit(id));
        units
            .flat_map(|u| &self.game.kind_of(u).weapons)
            .map(|&w| &self.game.arms[w])
            .any(|w| w.targets.contains(&Domain::Land) && w.guidance != Guidance::AntiRadar)
    }

    /// What is known about a foreign unit.
    pub fn contact(&mut self, ui: &mut Ui, id: u32) {
        let known = self.game.contacts[PLAYER as usize]
            .iter()
            .find(|c| c.unit == id);
        let Some(c) = known.cloned() else {
            self.selected = None;
            return;
        };
        let n = &self.game.nations[c.owner as usize];
        let (name, color) = (n.name.clone(), rgb(n.color));
        let kind = c.kind.map(|k| self.game.content.units[k].clone());
        title(
            ui,
            kind.as_ref().map_or("Unidentified contact", |k| &k.name),
        );
        ui.label(RichText::new(name).color(color));
        let old = (self.game.step - c.seen) / 6;
        let seen = if old == 0 {
            "now".into()
        } else {
            format!("{old} hours ago")
        };
        row(ui, "Last seen", seen);
        if c.error > 0.0 {
            row(ui, "Position", format!("within {:.0} km", c.error));
            let hint = "You can hear its radar but not see it. Radar, aircraft or a satellite \
                        would show what it is.";
            ui.label(RichText::new(hint).color(DIM));
        }
        if let Some(k) = &kind {
            section(ui, "What it can do");
            self.abilities(ui, k);
            for &w in &k.weapons {
                let w = &self.game.arms[w];
                row(ui, &w.name, format!("{:.0} km", w.range_km));
            }
        } else {
            ui.label(RichText::new("Get closer to identify it.").color(DIM));
        }
        ui.add_space(4.0);
        if self.game.at_war(PLAYER, c.owner) {
            let hint = "Select your units and right-click it to attack.";
            ui.label(RichText::new(hint).color(DIM));
        } else {
            self.relations(ui, c.owner);
        }
    }

    /// War and peace with one nation.
    fn relations(&mut self, ui: &mut Ui, nation: u8) {
        if let Some(w) = self
            .game
            .wars
            .iter()
            .find(|w| w.between(PLAYER, nation))
            .cloned()
        {
            let days = self.game.day() - w.since;
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("At war for {days} days")).color(BAD));
                let cut = self.game.war_cut(PLAYER, nation) * 100.0;
                let text = RichText::new(format!("trade -{cut:.0}%")).color(WARN);
                let hint = "War cuts the trade between you, deeper with time and losses";
                ui.label(text).on_hover_text(hint);
                right(ui, |ui| {
                    let text = match w.offer {
                        Some(o) if o == nation => "Accept peace",
                        _ => "Offer peace",
                    };
                    if ui.small_button(text).clicked() && self.send(Command::OfferPeace { nation })
                    {
                        self.say("Peace", Tone::Good);
                    }
                });
            });
        } else if self.confirm_war == Some(nation) {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Halves trade with them").color(WARN));
                right(ui, |ui| {
                    if ui.small_button("Cancel").clicked() {
                        self.confirm_war = None;
                    }
                    if ui
                        .small_button(RichText::new("Declare war").color(BAD))
                        .clicked()
                    {
                        self.confirm_war = None;
                        self.send(Command::DeclareWar { nation });
                    }
                });
            });
        } else {
            ui.horizontal(|ui| {
                ui.label(RichText::new("At peace").color(DIM));
                right(ui, |ui| {
                    if ui.small_button("Declare war").clicked() {
                        self.confirm_war = Some(nation);
                    }
                });
            });
        }
    }

    /// Every nation and how it stands towards the player.
    pub fn world_tab(&mut self, ui: &mut Ui) {
        let mut order: Vec<usize> = (0..self.game.nations.len())
            .filter(|&n| self.game.nations[n].started)
            .collect();
        order.sort_by_key(|&n| std::cmp::Reverse(self.game.nations[n].cells));
        for i in order {
            let n = self.game.nations[i].clone();
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                ui.painter().rect_filled(dot, 1.0, rgb(n.color));
                let color = if n.fallen { DIM } else { Color32::WHITE };
                if ui.link(RichText::new(&n.name).color(color)).clicked() && !n.fallen {
                    let cell = self.game.seat(i as u8);
                    self.go_to(cell, 10.0);
                }
                right(ui, |ui| ui.monospace(format!("{} cells", n.cells)));
            });
            if n.fallen {
                ui.label(RichText::new("Fallen").color(DIM));
            } else if i != PLAYER as usize {
                self.relations(ui, i as u8);
                let trust = self.game.trust(i as u8, PLAYER);
                let (word, color) = crate::spies::feeling(trust);
                ui.horizontal(|ui| {
                    let text = format!("{word} towards you");
                    ui.label(RichText::new(text).small().color(color));
                    right(ui, |ui| {
                        if ui.small_button("Spies").clicked() {
                            self.show_desk(i as u8);
                        }
                        if ui.small_button("Diplomacy").clicked() {
                            self.show_embassy(i as u8);
                        }
                    });
                });
                let foes: Vec<&str> = self
                    .game
                    .enemies(i as u8)
                    .into_iter()
                    .filter(|&e| e != PLAYER)
                    .map(|e| self.game.nations[e as usize].name.as_str())
                    .collect();
                if !foes.is_empty() {
                    let text = format!("Fighting {}", foes.join(", "));
                    ui.label(RichText::new(text).small().color(WARN));
                }
            }
            ui.add_space(5.0);
        }
    }
}
