//! The panels for units, bases, contacts, war and peace.

use crate::hud::{figure, right};
use crate::play::{Play, Select, Tool};
use crate::style::*;
use crate::symbols::{JAM, icon};
use dl_sim::NONE;
use dl_sim::content::{Class, Domain, Guidance, UnitKind};
use dl_sim::game::{Command, PLAYER, Tone};
use dl_sim::units::{Behaviour, Fire, Host, Movement, Order, Radar, Unit, WhenLow};
use egui::collapsing_header::CollapsingState as State;
use egui::{Align2, Button, Color32, Context, RichText, Sense, Ui, Vec2, vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Economy,
    Forces,
    World,
}

type Change = Box<dyn Fn(&mut Behaviour)>;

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
        label(ui, 72.0, name);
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
            for (tab, name) in [
                (Tab::Economy, "Economy"),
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
                if ui.add(b.min_size(vec2(92.0, 26.0))).clicked() {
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
        let upkeep: f64 = mine
            .clone()
            .map(|u| self.game.kind_of(u).upkeep_per_year)
            .sum();
        let count = mine.count();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            figure(ui, "Units", RichText::new(count.to_string()));
            figure(ui, "Per month", gain(-upkeep / 12.0));
            figure(ui, "Destroyed", RichText::new(n.kills.to_string()));
            figure(ui, "Lost", RichText::new(n.losses.to_string()));
            figure(ui, "Shot down", RichText::new(n.intercepted.to_string()))
                .on_hover_text("Enemy missiles intercepted");
        });
        self.bases(ui);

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
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let on = self.selected == Some(Select::Units) && self.picked.contains(&u.id);
            picture(ui, Some(class), if on { ACCENT } else { TEXT });
            let text = RichText::new(&u.name).color(if on { ACCENT } else { TEXT });
            if ui.link(text).on_hover_text("Shift-click to add").clicked() {
                let add = ui.input(|i| i.modifiers.shift);
                self.pick_units(&[u.id], add);
                if !add {
                    let at = self.unit_pos(u);
                    self.camera.look_at(at);
                }
            }
            right(ui, |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(34.0, 5.0), Sense::hover());
                ui.painter().rect_filled(r, 0.0, BACK);
                let mut full = r;
                full.set_width(r.width() * share);
                let color = if share < 0.35 {
                    BAD
                } else if share < 0.7 {
                    WARN
                } else {
                    GOOD
                };
                ui.painter().rect_filled(full, 0.0, color);
                ui.label(RichText::new(self.doing(u)).small().color(DIM));
            });
        });
    }

    /// What a unit is up to, in a word or two.
    pub fn doing(&self, u: &Unit) -> &'static str {
        if u.training > 0.0 {
            return "training";
        }
        if u.aboard.is_some() {
            return "aboard";
        }
        match u.order {
            _ if self.game.kind_of(u).domain == Domain::Orbit => "in orbit",
            Order::Hold if u.based.is_some() => {
                let full = u.fuel >= self.game.kind_of(u).range_km * 0.98;
                if full { "ready" } else { "refuelling" }
            }
            Order::Hold if u.dug >= 0.9 => "dug in",
            Order::Hold => "holding",
            Order::Move(_) => "moving",
            Order::Attack(_) => "attacking",
            Order::Strike(_) => "striking",
            Order::Patrol(_) => "patrolling",
            Order::Board(_) => "boarding",
            Order::Land(_) => "landing",
            Order::Base(_) | Order::Return => "returning",
        }
    }

    fn bases(&mut self, ui: &mut Ui) {
        section(ui, "Bases");
        let bases = self.game.military_bases(PLAYER);
        let army = bases
            .iter()
            .any(|b| self.game.content.buildings[b.1].role == dl_sim::content::Role::Military);
        if !army {
            ui.label(
                RichText::new("Build an army base, airbase or space centre in one of your cities.")
                    .color(DIM),
            );
        }
        let money_now = self.game.nations[PLAYER as usize].money;
        for (city, building) in bases {
            let name = self.game.cities[city as usize].name.clone();
            let base = self.game.content.buildings[building].name.clone();
            let (room, used) = self.game.support(city, building);
            let head = format!("{base}, {name}");
            let id = ui.make_persistent_id(("base", city, building));
            let state = State::load_with_default_open(ui.ctx(), id, false);
            let mut flip = false;
            state
                .show_header(ui, |ui| {
                    // The name opens it as well as the arrow.
                    let text = RichText::new(head).color(Color32::WHITE);
                    let name = ui.add(egui::Label::new(text).sense(Sense::click()));
                    flip = name.clicked();
                    right(ui, |ui| {
                        let color = if used >= room { WARN } else { DIM };
                        ui.label(
                            RichText::new(format!("{used}/{room}"))
                                .monospace()
                                .color(color),
                        )
                        .on_hover_text(
                            "Units it supports. Raise its size in the city to support more",
                        );
                    });
                })
                .body(|ui| {
                    for kind in 0..self.game.content.units.len() {
                        let k = self.game.content.units[kind].clone();
                        if k.from != building {
                            continue;
                        }
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            picture(ui, Some(k.class), TEXT);
                            ui.label(&k.name).on_hover_ui(|ui| self.kind_facts(ui, &k));
                            right(ui, |ui| {
                                let ok = money_now >= k.cost && used < room;
                                let text = RichText::new(money(k.cost)).monospace();
                                let b = Button::new(text).min_size(vec2(62.0, 20.0));
                                let hint = if used >= room {
                                    "This base is full"
                                } else {
                                    "Not enough money"
                                };
                                let r = ui.add_enabled(ok, b).on_disabled_hover_text(hint);
                                if r.on_hover_ui(|ui| self.kind_facts(ui, &k)).clicked() {
                                    if k.speed_kmh == 0.0 && k.domain == Domain::Land {
                                        self.tool = Tool::Place { city, kind };
                                    } else {
                                        self.send(Command::Raise {
                                            city,
                                            kind,
                                            cell: None,
                                        });
                                    }
                                }
                            });
                        });
                    }
                });
            if flip {
                let mut s = State::load_with_default_open(ui.ctx(), id, false);
                s.toggle(ui);
                s.store(ui.ctx());
            }
            let mut cancel = None;
            for (i, j) in self.game.jobs.iter().enumerate() {
                let k = &self.game.content.units[j.kind];
                if j.city != city || k.from != building {
                    continue;
                }
                ui.horizontal(|ui| {
                    let left = (k.build_days - j.done).max(0.0);
                    let text = if j.done == 0.0 {
                        format!("{}, waiting", k.name)
                    } else {
                        format!("{}, {left:.0} days", k.name)
                    };
                    let bar = egui::ProgressBar::new((j.done / k.build_days) as f32)
                        .desired_height(16.0)
                        .desired_width(ui.available_width() - 30.0)
                        .corner_radius(1.0)
                        .fill(Color32::from_rgb(33, 84, 114))
                        .text(RichText::new(text).small().color(TEXT));
                    ui.add(bar);
                    if ui.small_button("X").on_hover_text("Cancel").clicked() {
                        cancel = Some(i);
                    }
                });
            }
            if let Some(job) = cancel {
                self.send(Command::CancelRaise { job });
            }
        }
    }

    fn kind_facts(&self, ui: &mut Ui, k: &UnitKind) {
        ui.set_width(250.0);
        ui.label(RichText::new(&k.name).color(Color32::WHITE));
        row(ui, "Price", money(k.cost));
        row(ui, "Time", format!("{:.0} days", k.build_days));
        row(ui, "Per year", money(k.upkeep_per_year));
        row(ui, "Full repair", money(k.repair_cost));
        self.abilities(ui, k);
        for &w in &k.weapons {
            let w = &self.game.content.weapons[w];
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
            title(ui, &format!("{} units", all.len()));
            // Keeps the behaviour settings below in view.
            egui::ScrollArea::vertical()
                .id_salt("picked")
                .auto_shrink([false, true])
                .max_height(222.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width() - 10.0);
                    for u in &all {
                        self.unit_row(ui, u);
                    }
                });
        }
        self.training(ui, &all);
        if self.game.kind_of(first).domain != Domain::Orbit {
            self.behaviour(ui, &all);
        }
    }

    fn one_unit(&mut self, ui: &mut Ui, u: &Unit) {
        let k = self.game.kind_of(u).clone();
        title(ui, &u.name);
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
        let doing = self.doing(u);
        let place = match (u.based, u.aboard) {
            (Some(Host::City(c)), _) => format!("{doing}, {}", self.game.cities[c as usize].name),
            (Some(Host::Unit(s)), _) | (_, Some(s)) => {
                let ship = self.game.unit(s).map_or("", |s| s.name.as_str());
                format!("{doing}, {ship}")
            }
            _ if u.on_own => format!("{doing} on its own"),
            _ => doing.to_owned(),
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
        let guests: Vec<Unit> = self
            .game
            .units
            .iter()
            .filter(|x| x.aboard == Some(u.id) || x.based == Some(Host::Unit(u.id)))
            .cloned()
            .collect();
        if k.lift + k.hangar > 0 {
            section(
                ui,
                &format!("Aboard, {} of {}", guests.len(), k.lift + k.hangar),
            );
            for g in &guests {
                self.unit_row(ui, g);
            }
            if guests.is_empty() {
                let hint = if k.lift > 0 {
                    "Select land units next to it and right-click the ship."
                } else {
                    "Select fighters and right-click the ship."
                };
                ui.label(RichText::new(hint).color(DIM));
            }
        }
        if !k.weapons.is_empty() {
            section(ui, "Weapons");
        }
        for (i, &w) in k.weapons.iter().enumerate() {
            let w = &self.game.content.weapons[w];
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
        let busy = all.iter().map(|u| u.training).fold(0.0, f64::max);
        if busy > 0.0 {
            row(ui, "Next level in", format!("{busy:.0} days at a base"));
        }
        let mut cost = 0.0;
        for u in all.iter().filter(|u| u.training <= 0.0) {
            cost += self.game.drill_cost(u).map_or(0.0, |c| c.0);
        }
        if cost > 0.0 {
            let have = self.game.nations[PLAYER as usize].money >= cost;
            let b = Button::new(format!("Train to the next level {}", money(cost)));
            if ui
                .add_enabled(have, b)
                .on_hover_text("They train while they are near a base")
                .clicked()
            {
                self.send(Command::Drill {
                    units: self.picked.clone(),
                });
            }
        }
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
        let shown = same(&|p| p.fire as u32).then_some(now.fire);
        if armed
            && let Some(v) = choose(
                ui,
                "Fire",
                shown,
                &[
                    (Fire::Free, "At will", "Shoots every enemy in range"),
                    (
                        Fire::Defend,
                        "Defend",
                        "Only shoots enemies that can hurt it",
                    ),
                    (Fire::Hold, "Hold", "Never shoots, not even at missiles"),
                ],
            )
        {
            change.push(Box::new(move |p| p.fire = v));
        }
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
        if all.iter().any(|u| self.game.kind_of(u).emits()) {
            let shown = same(&|p| p.radar as u32).then_some(now.radar);
            if let Some(v) = choose(
                ui,
                "Emissions",
                shown,
                &[
                    (
                        Radar::Auto,
                        "Auto",
                        "On, except in cover. Veterans also switch off when a radar-seeking \
                         missile comes",
                    ),
                    (
                        Radar::On,
                        "On",
                        "Radar and jammers always on. Enemies can hear them",
                    ),
                    (Radar::Off, "Silent", "Radar and jammers off"),
                ],
            ) {
                change.push(Box::new(move |p| p.radar = v));
            }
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
                label(ui, 72.0, "Weak below");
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
                label(ui, 72.0, "Shoot first");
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
                    tier.name, tier.initiative_km
                ))
                .changed()
        {
            change.push(Box::new(move |p| p.initiative = act));
        }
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

    /// The order buttons at the bottom of the screen.
    /// Whether anything selected can hit a place on land.
    pub fn can_strike(&self) -> bool {
        let units = self.picked.iter().filter_map(|&id| self.game.unit(id));
        units
            .flat_map(|u| &self.game.kind_of(u).weapons)
            .map(|&w| &self.game.content.weapons[w])
            .any(|w| w.targets.contains(&Domain::Land) && w.guidance != Guidance::AntiRadar)
    }

    pub fn command_bar(&mut self, ctx: &Context) {
        if self.selected != Some(Select::Units) || self.picked.is_empty() {
            return;
        }
        let units: Vec<Unit> = self
            .picked
            .iter()
            .filter_map(|&id| self.game.unit(id).cloned())
            .collect();
        let kinds: Vec<UnitKind> = units.iter().map(|u| self.game.kind_of(u).clone()).collect();
        if kinds.iter().all(|k| k.domain == Domain::Orbit) {
            return;
        }
        let moves = kinds.iter().any(|k| k.speed_kmh > 0.0);
        let strikes = self.can_strike();
        let carrying = units
            .iter()
            .any(|u| self.game.units.iter().any(|x| x.aboard == Some(u.id)));
        let grouped = units[0].group.is_some() && units.iter().all(|u| u.group == units[0].group);
        let hint = match self.tool {
            Tool::Strike => "Click a target on enemy land",
            Tool::Patrol => "Click where to patrol",
            _ if carrying => "Right-click a coast to land the troops",
            _ if moves => "Right-click to move, attack or board",
            _ => "It stays where it is",
        };
        panel(
            ctx,
            "orders",
            Align2::CENTER_BOTTOM,
            vec2(20.0, -12.0),
            |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(hint).small().color(DIM));
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let tool = self.tool;
                    let button = |ui: &mut Ui, on: bool, ok: bool, text: &str, hint: &str| {
                        let b = Button::selectable(on, text).frame_when_inactive(true);
                        ui.add_enabled(ok, b.min_size(vec2(62.0, 26.0)))
                            .on_hover_text(hint)
                            .clicked()
                    };
                    let patrol = "Keep watch between here and there (V)";
                    if button(ui, tool == Tool::Patrol, moves, "Patrol", patrol) {
                        self.tool = Tool::Patrol;
                    }
                    let strike = "Fire at a place, with strategic weapons too (T)";
                    if button(ui, tool == Tool::Strike, strikes, "Strike", strike) {
                        self.tool = Tool::Strike;
                    }
                    if button(ui, false, moves, "Hold", "Stop, or return to base (H)") {
                        self.give(Order::Hold);
                    }
                    let radar = kinds.iter().any(UnitKind::emits);
                    if button(
                        ui,
                        false,
                        radar,
                        "Radar",
                        "Switch radar and jammers on or off (R)",
                    ) {
                        self.switch_radar();
                    }
                    let text = if grouped { "Ungroup" } else { "Group" };
                    let many = grouped || units.len() > 1;
                    if button(ui, false, many, text, "Move and select them together (G)") {
                        self.toggle_group();
                    }
                    if button(ui, false, true, "Disband", "Dismiss these units for good") {
                        self.confirm_disband = true;
                    }
                });
                if self.confirm_disband {
                    ui.horizontal(|ui| {
                        let n = units.len();
                        let what = if n == 1 {
                            units[0].name.clone()
                        } else {
                            format!("{n} units")
                        };
                        ui.label(format!("Disband {what}?"));
                        if ui.button(RichText::new("Disband").color(BAD)).clicked() {
                            self.confirm_disband = false;
                            self.send(Command::Disband {
                                units: self.picked.clone(),
                            });
                        }
                        if ui.button("Keep").clicked() {
                            self.confirm_disband = false;
                        }
                    });
                }
            },
        );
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
                let w = &self.game.content.weapons[w];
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
                ui.label(RichText::new("Trade with them stops").color(WARN));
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
