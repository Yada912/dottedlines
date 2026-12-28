//! The bar along the bottom: building, what is inside a base, and orders.

use crate::forces::Change;
use crate::hud::{SIDE, facilities_hint, right, size_hint};
use crate::overlay::road_line;
use crate::play::{Play, Select, Tool};
use crate::style::*;
use crate::symbols::{icon, structure};
use dl_sim::content::{Class, Domain, Role, Stands, UnitKind};
use dl_sim::game::{Command, PLAYER, Upgrade};
use dl_sim::province::Growth;
use dl_sim::units::{Behaviour, Fire, Height, Host, Order, Radar, Throttle, Unit};
use egui::{
    Align, Align2, Button, Color32, Context, FontId, Layout, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

/// What the bar shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bar {
    Build,
    /// Units at one building of the selected city.
    Base(usize),
    /// The selected outpost.
    Site(u32),
    /// The priorities the nation is run by.
    Government,
    /// The plan of the selected province.
    Province(u32),
    Orders,
}

/// Groups of things to build.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    City,
    Outposts,
    Defences,
    Roads,
}

/// The pages of the Government tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rule {
    Priorities,
    Plans,
}

/// The sides of a province.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Building,
    Focus,
    Defence,
    Borders,
}

const CARD: Vec2 = vec2(170.0, 44.0);
pub const ROOM: f32 = 106.0;
/// Height of the whole bar and its gaps, for the panels above it.
pub const BAR: f32 = 188.0;
pub const CHOSEN: Color32 = Color32::from_rgb(24, 66, 92);

/// The place units are inside of.
#[derive(Clone, Copy, PartialEq)]
enum Inside {
    City(u32, usize),
    Site(u32),
    Ship(u32),
}

/// A card to click. The chosen ones are filled, outlined and ticked.
fn card(ui: &mut Ui, size: Vec2, on: bool, ok: bool) -> (Rect, Response) {
    let sense = if ok { Sense::click() } else { Sense::hover() };
    let (rect, r) = ui.allocate_exact_size(size, sense);
    let (fill, edge) = match (on, r.hovered() && ok) {
        (true, _) => (CHOSEN, Stroke::new(1.5, ACCENT)),
        (_, true) => (Color32::from_rgb(30, 54, 72), Stroke::new(1.0, ACCENT)),
        _ if ok => (RAISED, Stroke::new(1.0, EDGE)),
        _ => (PANEL, Stroke::new(1.0, EDGE)),
    };
    ui.painter().rect(rect, 2.0, fill, edge, StrokeKind::Inside);
    (rect, r)
}

fn tick(ui: &Ui, rect: Rect) {
    let c = rect.right_top() + vec2(-9.0, 9.0);
    ui.painter().circle_filled(c, 5.5, ACCENT);
    let v = [vec2(-2.6, 0.0), vec2(-0.7, 2.0), vec2(2.8, -2.0)].map(|d| c + d);
    ui.painter().line(v.to_vec(), Stroke::new(1.6, BACK));
}

fn bar_line(ui: &Ui, rect: Rect, share: f32, color: Color32) {
    ui.painter().rect_filled(rect, 0.0, BACK);
    let mut full = rect;
    full.set_width(rect.width() * share.clamp(0.0, 1.0));
    ui.painter().rect_filled(full, 0.0, color);
}

/// A choice under a small heading. Returns a new choice.
pub fn segments<T: Copy + PartialEq>(
    ui: &mut Ui,
    name: &str,
    now: Option<T>,
    all: &[(T, &str, Color32, &str)],
) -> Option<T> {
    let mut new = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 3.0);
        ui.label(RichText::new(name).small().color(DIM));
        ui.horizontal(|ui| {
            for &(v, text, color, hint) in all {
                let on = now == Some(v);
                let text = RichText::new(text).color(if on { BACK } else { TEXT });
                let b = Button::new(text).fill(if on { color } else { RAISED });
                let b = b.min_size(vec2(44.0, 24.0));
                ui.spacing_mut().button_padding.x = 7.0;
                if ui.add(b).on_hover_text(hint).clicked() {
                    new = Some(v);
                }
            }
        });
    });
    new
}

/// A page of the bar, underlined while it is open.
fn page_link(ui: &mut Ui, name: &str, on: bool) -> bool {
    let text = RichText::new(name).color(if on { ACCENT } else { TEXT });
    let r = ui.add(Button::new(text).frame(false).min_size(vec2(0.0, 24.0)));
    if on {
        let y = r.rect.bottom() - 1.0;
        ui.painter()
            .hline(r.rect.x_range(), y, Stroke::new(1.5, ACCENT));
    }
    ui.add_space(6.0);
    r.clicked()
}

/// What the bar of a base lists to raise.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Kinds {
    #[default]
    All,
    Divisions,
    Of(Class),
}

impl Play {
    pub fn bottom_bar(&mut self, ctx: &Context) {
        self.picked
            .retain(|&id| self.game.unit(id).is_some_and(|u| u.owner == PLAYER));
        if self.selected == Some(Select::Units) && self.picked.is_empty() {
            self.selected = None;
        }
        let city = match self.selected {
            Some(Select::City(c)) if self.game.cities[c as usize].owner == PLAYER => Some(c),
            _ => None,
        };
        let mut tabs = vec![Bar::Build, Bar::Government];
        if let Some(c) = city {
            let all = self.game.military_bases(PLAYER);
            tabs.extend(all.iter().filter(|b| b.0 == c).map(|b| Bar::Base(b.1)));
        }
        if self.selected == Some(Select::Units) {
            tabs.push(Bar::Orders);
        }
        if let Some(Select::Site(id)) = self.selected {
            tabs.push(Bar::Site(id));
        }
        if let Some(Select::Province(p)) = self.selected {
            tabs.push(Bar::Province(p));
        }
        // A new selection opens what belongs to it.
        if self.bar_for != self.selected {
            self.bar_for = self.selected;
            if !(tabs.contains(&self.bar) && matches!(self.bar, Bar::Base(_))) {
                let own = tabs.get(2).copied();
                let stay = self.bar == Bar::Government;
                self.bar = own.unwrap_or(if stay { self.bar } else { Bar::Build });
            }
        }
        if !tabs.contains(&self.bar) {
            self.bar = tabs[0];
        }

        let width = ctx.content_rect().width() - SIDE - 26.0 - 12.0 * 3.0 - 26.0;
        let at = vec2(12.0, -12.0);
        panel(ctx, "bar", Align2::LEFT_BOTTOM, at, |ui| {
            ui.set_width(width.clamp(420.0, 1300.0));
            ui.horizontal(|ui| {
                ui.set_height(24.0);
                ui.spacing_mut().item_spacing.x = 4.0;
                for &t in &tabs {
                    self.bar_tab(ui, t, city);
                }
                ui.add_space(4.0);
                self.plan_switch(ui);
                ui.add_space(8.0);
                self.bar_note(ui, city);
            });
            ui.separator();
            egui::ScrollArea::horizontal()
                .id_salt((
                    "bar",
                    self.bar == Bar::Orders,
                    self.bar == Bar::Build,
                    self.page as u8,
                    self.side as u8,
                    self.rule as u8,
                ))
                .auto_shrink([false, false])
                .max_height(ROOM)
                .min_scrolled_height(ROOM)
                .show(ui, |ui| {
                    ui.set_height(ROOM);
                    match self.bar {
                        Bar::Build => self.build_cards(ui, city),
                        Bar::Base(b) => self.base_cards(ui, city.unwrap_or(0), b),
                        Bar::Site(id) => self.site_cards(ui, id),
                        Bar::Government => match self.rule {
                            Rule::Priorities => self.government_cards(ui),
                            Rule::Plans => self.plan_cards(ui),
                        },
                        Bar::Province(p) => match self.side {
                            Side::Building => self.province_cards(ui, p),
                            Side::Focus => self.focus_cards(ui, p),
                            Side::Defence => self.province_defence(ui, p),
                            Side::Borders => {
                                ui.vertical(|ui| self.border_buttons(ui, p));
                            }
                        },
                        Bar::Orders => self.order_cards(ui),
                    }
                });
        });
    }

    fn bar_tab(&mut self, ui: &mut Ui, tab: Bar, city: Option<u32>) {
        let text = match tab {
            Bar::Build => "Build".to_owned(),
            Bar::Orders if self.picked.len() == 1 => "Unit".to_owned(),
            Bar::Orders => {
                let first = self.picked.first().and_then(|&id| self.game.unit(id));
                let group = first.and_then(|u| u.group);
                let whole = |id: &u32| self.game.unit(*id).is_some_and(|u| u.group == group);
                let division = group.filter(|_| self.picked.iter().all(whole));
                match division.and_then(|g| self.game.division(g)) {
                    Some(d) => d.name.clone(),
                    None => format!("{} units", self.picked.len()),
                }
            }
            Bar::Government => "Government".to_owned(),
            Bar::Province(_) => "Province".to_owned(),
            Bar::Site(id) => {
                let b = self.game.building_by_id(id);
                b.map_or(String::new(), |b| {
                    self.game.content.buildings[b.kind].name.clone()
                })
            }
            Bar::Base(b) => {
                let (room, used) = self.game.support(city.unwrap_or(0), b);
                format!("{} {used}/{room}", self.game.content.buildings[b].name)
            }
        };
        let b = Button::selectable(self.bar == tab, text).frame_when_inactive(true);
        let r = ui.add(b.min_size(vec2(64.0, 24.0)));
        let r = match tab {
            Bar::Base(_) => r.on_hover_text(
                "Units it supports now, and at most. Raise its size to support more",
            ),
            _ => r,
        };
        if r.clicked() {
            self.bar = tab;
        }
    }

    /// Beside the tabs: what a click on the map does now, with its settings.
    fn bar_note(&mut self, ui: &mut Ui, city: Option<u32>) {
        let say = |ui: &mut Ui, text: &str| {
            ui.add(egui::Label::new(RichText::new(text).color(DIM)).truncate());
        };
        if self.bar == Bar::Build {
            for (page, name) in [
                (Page::City, "City"),
                (Page::Outposts, "Outposts"),
                (Page::Defences, "Defences"),
                (Page::Roads, "Roads and rails"),
            ] {
                let on = self.page == page;
                if page_link(ui, name, on) && !on {
                    self.page = page;
                    self.tool = Tool::Select;
                }
            }
            ui.add_space(8.0);
        }
        if self.bar == Bar::Government {
            let count = self.game.nations[PLAYER as usize].queue.len();
            let plans = format!("Plans {count}");
            for (rule, name) in [(Rule::Priorities, "Priorities"), (Rule::Plans, &plans)] {
                if page_link(ui, name, self.rule == rule) {
                    self.rule = rule;
                }
            }
            ui.add_space(8.0);
        }
        if let Bar::Province(_) = self.bar {
            for (side, name) in [
                (Side::Building, "Building"),
                (Side::Focus, "Focus"),
                (Side::Defence, "Defence"),
                (Side::Borders, "Borders"),
            ] {
                if page_link(ui, name, self.side == side) {
                    self.side = side;
                }
            }
            ui.add_space(8.0);
        }
        match self.tool {
            Tool::Expand => {
                say(ui, "Click free land. Spend up to");
                let slider = egui::Slider::new(&mut self.budget_share, 0.05..=1.0);
                ui.add(slider.show_value(false));
                ui.label(RichText::new(money(self.budget())).monospace());
            }
            Tool::Province(c) => {
                let name = self.game.cities[c as usize].name.clone();
                say(
                    ui,
                    &format!("Paint your land into {name}'s province. Cities on it come along"),
                );
                if ui.button("Automatic borders").clicked() {
                    self.send(Command::ResetProvince { city: c });
                }
                if ui.button("Done").clicked() {
                    self.tool = Tool::Select;
                }
            }
            Tool::Place { kind, .. } => {
                let name = self.game.content.units[kind].name.to_lowercase();
                say(ui, &format!("Click a place on your land for the {name}"));
            }
            Tool::Build(kind) => {
                let k = &self.game.content.buildings[kind];
                let name = &k.name;
                let place = match (k.role, k.stands, k.harvest > 0.0) {
                    (Role::Outpost, Stands::Sea, true) => "a diamond at sea",
                    (Role::Outpost, _, true) => "a diamond on your land",
                    (Role::Outpost, Stands::Sea, _) => "a place at sea",
                    (Role::Outpost, Stands::Abroad, _) => "your land or free land",
                    _ if k.water > 0 => "a coast in one of your provinces",
                    _ => "a place in one of your provinces",
                };
                say(ui, &format!("{name}: click {place}. Shift keeps placing"));
            }
            Tool::City => say(ui, "Click a place on your land for the new city"),
            Tool::Defend(kind) => {
                let name = &self.game.content.units[kind].name;
                say(
                    ui,
                    &format!("{name}: click a place on your land. Shift keeps placing"),
                );
            }
            Tool::Road(level) => {
                let name = &self.game.content.rules.road.levels[level as usize].name;
                let text = match self.road_from {
                    None => "click where it starts",
                    Some(_) => "click where it goes next, right-click to finish",
                };
                say(ui, &format!("{name}: {text}"));
            }
            Tool::Strike => say(ui, "Click a target on enemy land"),
            Tool::Patrol => {
                say(ui, "Click where to patrol");
                self.air_settings(ui);
            }
            Tool::Attack => say(ui, "Click an enemy, or a place on enemy land"),
            Tool::Escort => say(ui, "Click one of your units to protect"),
            Tool::Refuel => say(ui, "Click where tankers should wait for other aircraft"),
            _ => match (self.bar, city) {
                (Bar::Build, Some(c)) => {
                    self.speed_note(ui, c);
                }
                (Bar::Orders, _) => {
                    if !self.air_settings(ui) {
                        self.order_hint(ui);
                    }
                }
                (Bar::Base(_), Some(c)) => {
                    self.speed_note(ui, c);
                    say(ui, "   Click a unit to select it, Shift-click to add more");
                }
                _ => {}
            },
        }
    }

    fn speed_in(&self, city: u32) -> f64 {
        self.game.cities[city as usize].work_speed().max(0.01)
    }

    /// The same for units, which better facilities speed up too.
    fn raise_speed(&self, city: u32, base: usize) -> f64 {
        let b = self.game.cities[city as usize].building(base);
        let better = b.map_or(0.0, |b| b.facilities as f64 - 1.0);
        self.speed_in(city) * (1.0 + 0.2 * better)
    }

    /// How fast work goes here, and why.
    fn speed_note(&self, ui: &mut Ui, city: u32) {
        let c = &self.game.cities[city as usize];
        let speed = c.work_speed();
        let color = match speed {
            s if s < 0.995 => BAD,
            s if s > 1.005 => GOOD,
            _ => DIM,
        };
        // A long row of bases can leave little room.
        let text = match ui.available_width() {
            w if w > 130.0 => format!("Work speed {:.0}%", speed * 100.0),
            w if w > 48.0 => format!("{:.0}%", speed * 100.0),
            _ => return,
        };
        ui.label(RichText::new(text).color(color))
            .on_hover_ui(|ui| {
                ui.set_width(250.0);
                row(
                    ui,
                    "Factories and technology",
                    format!("+{:.0}%", c.support * 100.0),
                );
                row(ui, "Attack damage", format!("-{:.0}%", c.damage * 100.0));
                let text = "Factories help in their own city, in cities linked by road or sea, and \
                        a little in others nearby. Damage heals day by day.";
                ui.label(RichText::new(text).color(DIM));
            });
    }

    /// Refuelling and patrol zones, for selected aircraft. False without any.
    fn air_settings(&mut self, ui: &mut Ui) -> bool {
        let all = self.picked.iter().filter_map(|&i| self.game.unit(i));
        let flies = |u: &&Unit| {
            let k = self.game.kind_of(u);
            k.domain == Domain::Air && k.tanker <= 0.0
        };
        let units: Vec<Unit> = all.filter(flies).cloned().collect();
        let Some(first) = units.first() else {
            return false;
        };
        let mut change: Vec<Change> = Vec::new();
        let mut tank = units.iter().all(|u| u.plan.tank);
        ui.add_space(4.0);
        let mine = |u: &&Unit| u.owner == PLAYER && self.game.kind_of(u).tanker > 0.0;
        let tankers = self.game.units.iter().filter(mine).count();
        let hint = match tankers {
            0 => "Needs a tanker aircraft, which any airbase can raise".to_owned(),
            n => format!("Sends tankers along, so they fly further and stay longer. You have {n}"),
        };
        let box_ = ui.checkbox(&mut tank, "Air refuelling");
        if box_.on_hover_text(hint).changed() {
            change.push(Box::new(move |p| p.tank = tank));
        }
        ui.add_space(8.0);
        ui.label(RichText::new("Patrol zone").color(DIM));
        let mut km = first.plan.zone_km;
        let drag = egui::DragValue::new(&mut km).range(0.0..=1500.0).speed(5.0);
        let drag = ui.add(drag.max_decimals(0).suffix(" km"));
        let hint = "How far around the place they fly and meet enemies. Drag to change";
        if drag.on_hover_text(hint).changed() {
            change.push(Box::new(move |p| p.zone_km = km));
        }
        ui.add_space(8.0);
        let mut turns = units.iter().all(|u| u.plan.turns);
        let hint = "Half of the flights on a patrol wait at their base, so that someone is \
                    always there";
        let r = ui.checkbox(&mut turns, "Take turns");
        if r.on_hover_text(hint).changed() {
            change.push(Box::new(move |p| p.turns = turns));
        }
        self.change_plans(&units, &change);
        true
    }

    fn order_hint(&mut self, ui: &mut Ui) {
        let units: Vec<&Unit> = self
            .picked
            .iter()
            .filter_map(|&i| self.game.unit(i))
            .collect();
        let moves = units.iter().any(|u| self.game.kind_of(u).speed_kmh > 0.0);
        let ids = |u: &&Unit| self.game.units.iter().any(|x| x.aboard == Some(u.id));
        let text = if units.iter().any(|u| self.game.kind_of(u).tanker > 0.0) {
            "Right-click where it should wait to refuel others"
        } else if units.iter().any(ids) {
            "Right-click a coast to land the troops"
        } else if moves {
            "Right-click to move, attack or board"
        } else {
            "It stays where it is"
        };
        ui.label(RichText::new(text).color(DIM));
    }

    // Building.

    fn build_cards(&mut self, ui: &mut Ui, city: Option<u32>) {
        let have = self.funds();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            match self.page {
                Page::City => {}
                Page::Outposts => {
                    for kind in 0..self.game.content.buildings.len() {
                        if self.game.content.buildings[kind].role == Role::Outpost {
                            self.any_building(ui, kind, have);
                        }
                    }
                    return;
                }
                Page::Defences => return self.defence_cards(ui, have),
                Page::Roads => return self.road_cards(ui),
            }
            if city.is_none() {
                let cost = self.game.city_cost(PLAYER);
                for (tool, name, key, cost, hint) in [
                    (
                        Tool::Expand,
                        "Expand",
                        "E",
                        None,
                        "Claim free land, also overseas once you have a port",
                    ),
                    (
                        Tool::City,
                        "New village",
                        "C",
                        Some(cost),
                        "Found a village on your land. It grows into a town and a city",
                    ),
                ] {
                    let on = self.tool == tool;
                    let ok = on || cost.is_none_or(|c| c <= have);
                    let (rect, r) = card(ui, vec2(104.0, ROOM - 10.0), on, ok);
                    let color = if ok { TEXT } else { DIM };
                    if tool == Tool::City {
                        let center = self.game.content.building(Role::Center);
                        let art = &self.game.content.buildings[center].icon;
                        let c = rect.center_top() + vec2(0.0, 26.0);
                        structure(ui.painter(), c, 13.0, art, color);
                    } else {
                        let c = rect.center_top() + vec2(0.0, 26.0);
                        let s = Stroke::new(1.8, color);
                        for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                            ui.painter().arrow(c, vec2(x, y) * 14.0, s);
                        }
                    }
                    self.card_text(ui, rect, name, cost, have, key);
                    if r.on_hover_text(hint).clicked() {
                        self.tool = if on { Tool::Select } else { tool };
                    }
                }
            }
            for kind in 0..self.game.content.buildings.len() {
                if self.game.content.buildings[kind].role == Role::Outpost {
                    continue;
                }
                match city {
                    Some(c) => self.city_building(ui, c, kind, have),
                    None => self.any_building(ui, kind, have),
                }
            }
        });
    }

    fn card_text(&self, ui: &Ui, rect: Rect, name: &str, cost: Option<f64>, have: f64, key: &str) {
        let p = ui.painter();
        let at = rect.center_top() + vec2(0.0, 55.0);
        let font = FontId::proportional(12.5);
        p.text(at, Align2::CENTER_CENTER, name, font, TEXT);
        if let Some(c) = cost {
            let color = if c > have { BAD } else { DIM };
            let at = at + vec2(0.0, 18.0);
            let font = FontId::monospace(11.5);
            p.text(at, Align2::CENTER_CENTER, money(c), font, color);
        }
        if !key.is_empty() {
            let at = rect.right_top() + vec2(-7.0, 5.0);
            p.text(at, Align2::RIGHT_TOP, key, FontId::monospace(10.5), DIM);
        }
    }

    /// A structure to place anywhere: pick it here, then click a province.
    fn any_building(&mut self, ui: &mut Ui, kind: usize, have: f64) {
        let k = self.game.content.buildings[kind].clone();
        if k.role == Role::Center || !self.game.cities.iter().any(|c| c.owner == PLAYER) {
            return;
        }
        if let Some(t) = k.tech.filter(|_| !self.game.science(PLAYER).has(k.tech)) {
            let (rect, r) = card(ui, vec2(104.0, ROOM - 10.0), false, true);
            let c = rect.center_top() + vec2(0.0, 26.0);
            structure(ui.painter(), c, 13.0, &k.icon, EDGE);
            line(
                ui,
                rect.left_top() + vec2(8.0, 47.0),
                92.0,
                &k.name,
                12.0,
                DIM,
            );
            let needs = self.game.content.techs[t].name.clone();
            line(
                ui,
                rect.left_top() + vec2(8.0, 65.0),
                92.0,
                &needs,
                10.5,
                WARN,
            );
            let hint = format!("Needs {}. Click to see it", needs.to_lowercase());
            if r.on_hover_text(hint).clicked() {
                self.show_tech(t);
            }
            return;
        }
        let on = self.tool == Tool::Build(kind);
        let (cost, days) = self.game.upgrade_cost(kind, 1, Upgrade::Size);
        let ok = on || cost <= have;
        let (rect, r) = card(ui, vec2(104.0, ROOM - 10.0), on, ok);
        let c = rect.center_top() + vec2(0.0, 26.0);
        structure(ui.painter(), c, 13.0, &k.icon, if ok { TEXT } else { DIM });
        let key = if k.role == Role::Port { "P" } else { "" };
        self.card_text(ui, rect, &k.name, Some(cost), have, key);
        let hint = format!(
            "{}. Takes {days:.0} days. Placed on one of its kind it adds a size level, and on \
             other structures it joins them",
            size_hint(&k)
        );
        if r.on_hover_text(hint).clicked() {
            self.tool = if on { Tool::Select } else { Tool::Build(kind) };
        }
    }

    /// The same for one city: what it has, with upgrades, and what it can add.
    fn city_building(&mut self, ui: &mut Ui, city: u32, kind: usize, have: f64) {
        let k = self.game.content.buildings[kind].clone();
        let slots = &self.game.cities[city as usize].buildings;
        let mut own = false;
        let same: Vec<usize> = (0..slots.len())
            .filter(|&s| slots[s].kind == kind)
            .collect();
        for slot in same {
            own |= self.game.cities[city as usize].buildings[slot]
                .firm
                .is_none();
            self.structure_card(ui, city, slot, have);
        }
        if !own {
            // What makes no sense here, like a port without water, isn't offered.
            if self.game.building_site(PLAYER, city, kind, None).is_err() {
                return;
            }
            let (cost, days) = self.game.upgrade_cost(kind, 1, Upgrade::Size);
            let (rect, r) = card(ui, vec2(104.0, ROOM - 10.0), false, cost <= have);
            let c = rect.center_top() + vec2(0.0, 26.0);
            structure(ui.painter(), c, 13.0, &k.icon, DIM);
            self.card_text(ui, rect, &k.name, Some(cost), have, "");
            let plus = rect.right_top() + vec2(-9.0, 9.0);
            let s = Stroke::new(1.6, if cost <= have { GOOD } else { DIM });
            ui.painter()
                .line_segment([plus - vec2(4.0, 0.0), plus + vec2(4.0, 0.0)], s);
            ui.painter()
                .line_segment([plus - vec2(0.0, 4.0), plus + vec2(0.0, 4.0)], s);
            let days = days / self.speed_in(city);
            let mut hint = format!("Build it. {}. Takes {days:.0} days", size_hint(&k));
            if r.hovered() {
                hint += &self.effect_text(city, kind, Upgrade::Size);
            }
            if r.on_hover_text(hint).clicked() {
                self.build(city, kind);
            }
        }
    }

    /// One structure with its two upgrades, or the work on it.
    fn structure_card(&mut self, ui: &mut Ui, city: u32, slot: usize, have: f64) {
        let b = self.game.cities[city as usize].buildings[slot].clone();
        let kind = b.kind;
        let k = self.game.content.buildings[kind].clone();
        let size = vec2(168.0, ROOM - 10.0);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let edge = Stroke::new(1.0, EDGE);
        ui.painter().rect(
            rect,
            2.0,
            CHOSEN.gamma_multiply(0.55),
            edge,
            StrokeKind::Inside,
        );
        let c = rect.left_top() + vec2(20.0, 21.0);
        structure(ui.painter(), c, 10.0, &k.icon, TEXT);
        let at = rect.left_top() + vec2(38.0, 7.0);
        line(ui, at, size.x - 44.0, &k.name, 13.0, Color32::WHITE);
        let text = if b.size == 0 {
            "Not open yet".into()
        } else if b.broken > 0.0 {
            format!("Broken for {:.0} days", b.broken.ceil())
        } else {
            format!("Size {}, facilities {}", b.size, b.facilities)
        };
        let color = if b.broken > 0.0 { BAD } else { DIM };
        line(ui, at + vec2(0.0, 17.0), size.x - 44.0, &text, 11.0, color);
        let low = Rect::from_min_max(
            pos2(rect.left() + 7.0, rect.top() + 46.0),
            rect.right_bottom() - vec2(7.0, 6.0),
        );
        if let Some(w) = b.work.first().filter(|_| b.size == 0 || b.firm.is_some()) {
            let left = ((w.days - w.done) / self.speed_in(city)).max(1.0);
            let what = if b.size == 0 { "Building" } else { "Growing" };
            line(
                ui,
                low.min,
                low.width(),
                &format!("{what}, {left:.0} days left"),
                11.5,
                WARN,
            );
            let r = Rect::from_min_size(low.min + vec2(0.0, 20.0), vec2(low.width(), 6.0));
            bar_line(ui, r, (w.done / w.days) as f32, WARN);
            return;
        }
        if let Some(f) = b.firm.and_then(|f| self.game.firm(f)) {
            let (id, name) = (f.id, f.name.clone());
            let how = if b.leased { "Leased to" } else { "Owned by" };
            line(ui, low.min, low.width(), how, 11.0, DIM);
            let r = Rect::from_min_size(low.min + vec2(0.0, 16.0), vec2(low.width(), 16.0));
            let link = ui.interact(r, ui.scope_id().with(("firm", b.id)), Sense::click());
            line(ui, r.min, r.width(), &name, 12.0, ACCENT);
            if link.on_hover_text("Open this company").clicked() {
                self.selected = Some(Select::Firm(id));
            }
            return;
        }
        let layout = Layout::left_to_right(Align::Min);
        ui.scope_builder(egui::UiBuilder::new().max_rect(low).layout(layout), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding = vec2(4.0, 3.0);
            for (up, level, name, hint) in [
                (Upgrade::Size, b.size, "Size", size_hint(&k)),
                (
                    Upgrade::Facilities,
                    b.facilities,
                    "Facilities",
                    facilities_hint(&k),
                ),
            ] {
                if let Some(w) = b.doing(up) {
                    let (r, _) = ui.allocate_exact_size(vec2(75.0, 38.0), Sense::hover());
                    let left = ((w.days - w.done) / self.speed_in(city)).max(1.0);
                    line(
                        ui,
                        r.min,
                        75.0,
                        &format!("{name} {}", level + 1),
                        11.5,
                        WARN,
                    );
                    let at = r.min + vec2(0.0, 14.0);
                    line(ui, at, 75.0, &format!("{left:.0} days"), 11.0, DIM);
                    let bar = Rect::from_min_size(r.min + vec2(0.0, 31.0), vec2(71.0, 5.0));
                    bar_line(ui, bar, (w.done / w.days) as f32, WARN);
                    continue;
                }
                let full = level >= k.max_level;
                let (cost, days) = self.game.upgrade_cost(kind, level + 1, up);
                let text = if full {
                    format!("{name}\nfull")
                } else {
                    format!("{name} {}\n{}", level + 1, money(cost))
                };
                let b = Button::new(RichText::new(text).size(11.5)).min_size(vec2(75.0, 38.0));
                let r = ui.add_enabled(!full && have >= cost, b);
                let days = days / self.speed_in(city);
                let mut hint = format!("{hint}. Takes {days:.0} days");
                if (r.hovered() || r.contains_pointer()) && !full {
                    hint += &self.effect_text(city, kind, up);
                }
                let r = r.on_hover_text(&hint).on_disabled_hover_text(&hint);
                if r.clicked() {
                    self.upgrade(city, slot, up);
                }
            }
        });
        // The buttons moved the cursor back to this card's own edge.
        ui.add_space(6.0);
    }

    /// Defences that stand where they are put.
    fn defence_cards(&mut self, ui: &mut Ui, have: f64) {
        for kind in 0..self.game.content.units.len() {
            let k = self.game.content.units[kind].clone();
            if k.speed_kmh > 0.0
                || k.domain != Domain::Land
                || !self.game.science(PLAYER).has(k.tech)
            {
                continue;
            }
            let on = self.tool == Tool::Defend(kind);
            let ok = on || k.cost <= have;
            let (rect, r) = card(ui, vec2(118.0, ROOM - 10.0), on, ok);
            let c = rect.center_top() + vec2(0.0, 26.0);
            let color = if ok { TEXT } else { DIM };
            icon(ui.painter(), c, 12.0, Some(k.class), color);
            self.card_text(ui, rect, &k.name, Some(k.cost), have, "");
            let r = r.on_hover_ui(|ui| {
                ui.set_max_width(260.0);
                let base = self.game.content.buildings[k.from].name.to_lowercase();
                ui.label(format!("Raised by the nearest {base} with room"));
                self.kind_facts(ui, &k);
            });
            if r.clicked() {
                self.tool = if on { Tool::Select } else { Tool::Defend(kind) };
            }
        }
    }

    fn road_cards(&mut self, ui: &mut Ui) {
        for (i, l) in self
            .game
            .content
            .rules
            .road
            .levels
            .clone()
            .iter()
            .enumerate()
        {
            let tool = Tool::Road(i as u8);
            let on = self.tool == tool;
            let (rect, r) = card(ui, vec2(118.0, ROOM - 10.0), on, true);
            let c = rect.center_top() + vec2(0.0, 26.0);
            let line = vec![
                c + vec2(-30.0, 8.0),
                c + vec2(-6.0, 2.0),
                c + vec2(30.0, -8.0),
            ];
            road_line(ui.painter(), line, i as u8, TEXT, false, 14.0);
            self.card_text(ui, rect, &l.name, None, 0.0, "");
            let km = self.game.content.rules.road.cost_per_cell * l.cost;
            let km = km / self.game.world.cell_km as f64 * 100.0;
            let font = FontId::monospace(11.5);
            let at = rect.center_top() + vec2(0.0, 73.0);
            let text = format!("{} / 100 km", money(km));
            ui.painter()
                .text(at, Align2::CENTER_CENTER, text, font, DIM);
            let hint = format!(
                "Units go {:.1} times as fast as over open ground, trucks {:.1} times as fast \
                 as on a plain road. Rough ground costs more. Between two cities it carries \
                 trade as well",
                1.0 / l.pace,
                l.speed
            );
            if r.on_hover_text(hint).clicked() {
                self.tool = if on { Tool::Select } else { tool };
                self.road_from = None;
            }
        }
        ui.separator();
        // Everything of a lower level at once, the cheapest first.
        let levels = self.game.content.rules.road.levels.clone();
        let have = self.funds();
        for to in 1..levels.len() as u8 {
            let own = |c: u32| self.game.cities[c as usize].owner == PLAYER;
            let lanes = self.game.lanes.iter();
            let lanes = lanes
                .filter(|l| l.mode == dl_sim::content::Mode::Road && own(l.a) && l.rise.is_none());
            let old = lanes.filter(|l| l.level < to && l.built >= 1.0);
            let price = |l: &dl_sim::game::Lane| self.game.road_upgrade_to(l.id, to);
            let mut all: Vec<(f64, u32)> = old.filter_map(|l| Some((price(l)?, l.id))).collect();
            all.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut left = have;
            let some = all.iter().filter(|r| {
                left -= r.0;
                left >= 0.0
            });
            let some: Vec<u32> = some.map(|r| r.1).collect();
            let name = &levels[to as usize].name;
            let whole: f64 = all.iter().map(|r| r.0).sum();
            let (rect, r) = card(ui, vec2(142.0, ROOM - 10.0), false, !some.is_empty());
            let color = if some.is_empty() { DIM } else { Color32::WHITE };
            let font = FontId::proportional(13.0);
            let at = rect.center_top();
            let p = ui.painter();
            let lines = [
                ("Upgrade all to".to_owned(), 18.0, DIM),
                (name.to_lowercase(), 36.0, color),
                (format!("{} roads", all.len()), 56.0, DIM),
                (money(whole), 73.0, DIM),
            ];
            for (text, y, color) in lines {
                let at = at + vec2(0.0, y);
                p.text(at, Align2::CENTER_CENTER, text, font.clone(), color);
            }
            let hint = match (all.len(), some.len()) {
                (0, _) => "Every road between your cities is at least this good".to_owned(),
                (_, 0) => "There is not enough money for any of them yet".to_owned(),
                (a, n) if n < a => format!("Your money is enough for {n} of them"),
                _ => "Start work on all of them".to_owned(),
            };
            if r.on_hover_text(hint).clicked() {
                for id in some {
                    self.send(Command::UpgradeRoad { id, to });
                }
            }
        }
    }

    /// An outpost: its upgrades and the units that use it.
    fn site_cards(&mut self, ui: &mut Ui, id: u32) {
        let Some((city, slot)) = self.game.find_building(id) else {
            self.selected = None;
            return;
        };
        let have = self.funds();
        let inside = self.units_in(Inside::Site(id));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            self.structure_card(ui, city, slot, have);
            self.row_head(ui, "Here", inside.len(), |me| {
                let ids: Vec<u32> = inside.iter().map(|u| u.id).collect();
                me.pick_units(&ids, false);
            });
            for u in &inside {
                self.unit_card(ui, u);
            }
        });
    }

    // Units inside things.

    /// The units at one of a city's buildings, or in a ship.
    fn units_in(&self, place: Inside) -> Vec<Unit> {
        let inside = |u: &&Unit| match place {
            Inside::Ship(s) => u.aboard == Some(s) || u.based == Some(Host::Unit(s)),
            Inside::Site(id) => {
                let k = self.game.kind_of(u);
                match k.domain {
                    Domain::Air => u.based == Some(Host::Site(id)),
                    Domain::Orbit => false,
                    _ => self.game.building_by_id(id).is_some_and(|b| {
                        let reach = self.game.outpost_reach();
                        u.aboard.is_none()
                            && u.path.is_empty()
                            && self.game.km_between(b.pos, u.pos) < reach
                    }),
                }
            }
            Inside::City(c, b) => {
                let city = &self.game.cities[c as usize];
                let k = self.game.kind_of(u);
                let door = city.building(b).map(|b| b.cell);
                match k.domain {
                    Domain::Air => u.based == Some(Host::City(c)) && k.from == b,
                    Domain::Orbit => u.home == c && k.from == b,
                    _ => {
                        k.from == b
                            && u.aboard.is_none()
                            && u.path.is_empty()
                            && (Some(u.cell) == door || u.cell == city.cell)
                    }
                }
            }
        };
        let mine = self.game.units.iter().filter(|u| u.owner == PLAYER);
        mine.filter(inside).cloned().collect()
    }

    fn place_of(&self, u: &Unit) -> Option<Inside> {
        match (u.aboard, u.based) {
            (Some(s), _) | (_, Some(Host::Unit(s))) => Some(Inside::Ship(s)),
            (_, Some(Host::Site(b))) => Some(Inside::Site(b)),
            (_, Some(Host::City(c))) => Some(Inside::City(c, self.game.kind_of(u).from)),
            _ => None,
        }
    }

    /// Which kinds of units to list, once a base can raise many.
    fn raise_filter(&mut self, ui: &mut Ui, base: usize) -> Kinds {
        let science = self.game.science(PLAYER);
        let mut classes: Vec<Class> = Vec::new();
        let mut count = 0;
        for (i, d) in science.designs.iter().enumerate() {
            let k = self.game.standard(PLAYER, i);
            if k.from == base && !d.gone && science.has(k.tech) {
                count += 1;
                if !classes.contains(&k.class) {
                    classes.push(k.class);
                }
            }
        }
        let show = match self.raise_kinds {
            Kinds::Of(c) if !classes.contains(&c) => Kinds::All,
            show => show,
        };
        if count < 6 || classes.len() < 2 {
            return Kinds::All;
        }
        let text = |k: Kinds| match k {
            Kinds::All => "Everything",
            Kinds::Divisions => "Divisions",
            Kinds::Of(c) => c.name(),
        };
        let b = Button::selectable(show != Kinds::All, format!("Show\n{}", text(show)));
        let menu = egui::containers::menu::MenuButton::from_button(b.min_size(vec2(84.0, CARD.y)));
        let r = menu.ui(ui, |ui| {
            let all = [Kinds::All, Kinds::Divisions];
            for k in all.into_iter().chain(classes.into_iter().map(Kinds::Of)) {
                let b = Button::selectable(show == k, text(k));
                if ui.add(b.min_size(vec2(130.0, 24.0))).clicked() {
                    self.raise_kinds = k;
                    ui.close();
                }
            }
        });
        r.0.on_hover_text("Which kinds of units to list here");
        show
    }

    /// A unit to select. Filled and ticked means it is selected.
    fn unit_card(&mut self, ui: &mut Ui, u: &Unit) {
        let k = self.game.kind_of(u).clone();
        let on = self.selected == Some(Select::Units) && self.picked.contains(&u.id);
        let (rect, r) = card(ui, CARD, on, true);
        let c = rect.left_center() + vec2(18.0, 0.0);
        let color = if on { Color32::WHITE } else { TEXT };
        icon(ui.painter(), c, 9.0, Some(k.class), color);
        let at = rect.left_top() + vec2(35.0, 4.0);
        let width = rect.width() - 41.0 - if on { 12.0 } else { 0.0 };
        line(ui, at, width, &u.name, 12.0, color);
        let what = format!("{}, {}", k.name, self.doing(u));
        line(ui, at + vec2(0.0, 15.0), 126.0, &what, 10.5, DIM);
        let share = (u.hp / k.hp) as f32;
        let bar = Rect::from_min_size(at + vec2(0.0, 31.0), vec2(126.0, 3.0));
        bar_line(ui, bar, share, health(share));
        if on {
            tick(ui, rect);
        }
        let r = r.on_hover_ui(|ui| {
            ui.set_max_width(240.0);
            title(ui, &u.name);
            let tier = &self.game.content.rules.war.tiers[u.tier as usize].name;
            ui.label(format!("{}, {}", k.name, tier.to_lowercase()));
            let share = self.game.experience(u);
            if share > 0.0 {
                ui.label(format!(
                    "{:.0}% of the experience for the next level",
                    share * 100.0
                ));
            }
            let hint = if on {
                "Selected. Shift-click to leave it out"
            } else {
                "Click to select it, Shift-click to add it"
            };
            ui.label(RichText::new(hint).color(DIM));
        });
        if r.clicked() {
            let add = ui.input(|i| i.modifiers.shift);
            self.pick_units(&[u.id], add);
            self.bar = Bar::Orders;
            self.bar_for = self.selected;
        }
        if r.double_clicked() {
            let at = self.unit_pos(u);
            self.camera.look_at(at);
        }
    }

    /// Everything inside a place, in a frame with its name.
    fn tray(&mut self, ui: &mut Ui, place: Inside) {
        let inside = self.units_in(place);
        let (name, room) = match place {
            Inside::City(c, b) => {
                let name = &self.game.cities[c as usize].name;
                let base = &self.game.content.buildings[b].name;
                (format!("{base}, {name}"), None)
            }
            Inside::Site(id) => {
                let b = self.game.building_by_id(id);
                let name = b.map_or("", |b| &self.game.content.buildings[b.kind].name);
                (name.to_owned(), None)
            }
            Inside::Ship(s) => {
                let Some(ship) = self.game.unit(s).cloned() else {
                    return;
                };
                self.unit_card(ui, &ship);
                let k = self.game.kind_of(&ship);
                ("Aboard".into(), Some(k.lift + k.hangar))
            }
        };
        let edge = Stroke::new(1.0, EDGE);
        let frame = egui::Frame::new().stroke(edge).fill(BACK).corner_radius(2);
        frame.inner_margin(3).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
            ui.allocate_ui_with_layout(
                vec2(92.0, CARD.y),
                Layout::top_down(Align::Min),
                |ui| {
                    let count = room.map_or(format!(", {}", inside.len()), |r| {
                        format!(" {} of {r}", inside.len())
                    });
                    let head = RichText::new(format!("{name}{count}")).size(11.0).color(DIM);
                    if let Inside::City(c, b) = place {
                        let link = ui.link(head).on_hover_text("Open this base");
                        if link.clicked() {
                            self.open_base(c, b);
                        }
                    } else if let Inside::Site(id) = place {
                        if ui.link(head).on_hover_text("Open this outpost").clicked() {
                            self.selected = Some(Select::Site(id));
                        }
                    } else {
                        ui.label(head);
                    }
                    if inside.len() > 1 {
                        let b = Button::new(RichText::new("Select all").size(10.5));
                        if ui.add(b.min_size(vec2(0.0, 17.0)).small()).clicked() {
                            let ids: Vec<u32> = inside.iter().map(|u| u.id).collect();
                            self.pick_units(&ids, false);
                        }
                    }
                },
            );
            for u in &inside {
                self.unit_card(ui, u);
            }
            if inside.is_empty() {
                let hint = RichText::new("Nothing aboard. Right-click the ship with\nother units selected to send them in.");
                ui.label(hint.size(11.0).color(DIM));
            }
        });
    }

    pub fn open_base(&mut self, city: u32, building: usize) {
        self.selected = Some(Select::City(city));
        self.bar_for = self.selected;
        self.bar = Bar::Base(building);
        self.tool = Tool::Select;
    }

    fn base_cards(&mut self, ui: &mut Ui, city: u32, base: usize) {
        let inside = self.units_in(Inside::City(city, base));
        let away: Vec<u32> = self
            .game
            .units
            .iter()
            .filter(|u| u.home == city && self.game.kind_of(u).from == base)
            .map(|u| u.id)
            .filter(|id| !inside.iter().any(|u| u.id == *id))
            .collect();
        ui.spacing_mut().item_spacing.y = 5.0;
        ui.horizontal(|ui| {
            ui.set_height(CARD.y);
            ui.spacing_mut().item_spacing.x = 5.0;
            self.row_head(ui, "Here", inside.len(), |me| {
                let ids: Vec<u32> = inside.iter().map(|u| u.id).collect();
                me.pick_units(&ids, false);
            });
            for u in &inside {
                self.unit_card(ui, u);
            }
            let mut cancel = None;
            for (i, j) in self.game.jobs.iter().enumerate() {
                let k = self.game.standard(PLAYER, j.design);
                if j.city != city || k.from != base {
                    continue;
                }
                let (rect, _) = ui.allocate_exact_size(CARD, Sense::hover());
                let edge = Stroke::new(1.0, EDGE);
                ui.painter()
                    .rect(rect, 2.0, PANEL, edge, StrokeKind::Inside);
                let c = rect.left_center() + vec2(18.0, 0.0);
                icon(ui.painter(), c, 9.0, Some(k.class), DIM);
                let at = rect.left_top() + vec2(35.0, 4.0);
                line(
                    ui,
                    at,
                    110.0,
                    self.game.design_name(PLAYER, j.design),
                    12.0,
                    DIM,
                );
                let left = (k.build_days - j.done).max(0.0) / self.raise_speed(city, base);
                let text = if j.done == 0.0 {
                    "waiting".into()
                } else {
                    format!("ready in {left:.0} days")
                };
                line(ui, at + vec2(0.0, 15.0), 126.0, &text, 10.5, WARN);
                let bar = Rect::from_min_size(at + vec2(0.0, 31.0), vec2(126.0, 3.0));
                bar_line(ui, bar, (j.done / k.build_days) as f32, WARN);
                let x = Rect::from_min_size(rect.right_top() + vec2(-19.0, 2.0), vec2(17.0, 17.0));
                let b = Button::new(RichText::new("x").size(10.0)).frame(false);
                if ui.put(x, b).on_hover_text("Cancel").clicked() {
                    cancel = Some(i);
                }
            }
            if let Some(job) = cancel {
                self.send(Command::CancelRaise { job });
            }
            if !away.is_empty() {
                let text = RichText::new(format!("{} away", away.len())).size(12.0);
                let b = Button::new(text).min_size(vec2(66.0, CARD.y));
                let hint = "Select the units from this base that are somewhere else";
                if ui.add(b).on_hover_text(hint).clicked() {
                    self.pick_units(&away, false);
                }
            }
        });
        let have = self.funds();
        let (room, used) = self.game.support(city, base);
        let quick = self.raise_speed(city, base);
        ui.horizontal(|ui| {
            ui.set_height(CARD.y);
            ui.spacing_mut().item_spacing.x = 5.0;
            self.row_head(ui, "Raise", 0, |_| {});
            let science = self.game.science(PLAYER);
            let carries = science.designs.iter().any(|d| {
                let k = &self.game.content.units[d.kind];
                !d.gone && k.from == base && !k.wing.is_empty()
            });
            if carries {
                let b = Button::selectable(self.full, "With\nunits aboard");
                let hint = "Ships come with the aircraft or troops they usually carry, at \
                            their price. Switch off to raise them empty.";
                let r = ui.add(b.min_size(vec2(84.0, CARD.y)));
                if r.on_hover_text(hint).clicked() {
                    self.full = !self.full;
                }
            }
            let show = self.raise_filter(ui, base);
            if matches!(show, Kinds::All | Kinds::Divisions) {
                self.division_cards(ui, city, base, have, quick);
            }
            let mut locked = 0;
            for kind in 0..self.game.science(PLAYER).designs.len() {
                let k = self.game.standard(PLAYER, kind).clone();
                let science = self.game.science(PLAYER);
                if k.from != base || science.designs[kind].gone {
                    continue;
                }
                if !science.has(k.tech) {
                    locked += 1;
                    continue;
                }
                if show != Kinds::All && show != Kinds::Of(k.class) {
                    continue;
                }
                let name = science.designs[kind].name.clone();
                let wing = self.game.wing(PLAYER, science.designs[kind].kind);
                let full = self.full && !wing.is_empty();
                let more = match full {
                    true => self.game.wing_price(PLAYER, science.designs[kind].kind),
                    false => 0.0,
                };
                let cost = k.cost + more;
                let ok = have >= cost && used < room;
                let on = matches!(self.tool, Tool::Place { kind: x, .. } if x == kind);
                let (rect, r) = card(ui, CARD, on, ok);
                let color = if ok { TEXT } else { DIM };
                let c = rect.left_center() + vec2(18.0, 0.0);
                icon(ui.painter(), c, 9.0, Some(k.class), color);
                let at = rect.left_top() + vec2(35.0, 7.0);
                line(ui, at, 130.0, &name, 12.0, color);
                let color = if have < cost { BAD } else { DIM };
                let text = format!("{}, {:.0} days", money(cost), k.build_days / quick);
                line(ui, at + vec2(0.0, 16.0), 130.0, &text, 10.5, color);
                let r = r.on_hover_ui(|ui| {
                    if used >= room {
                        let text = "This base is full. Raise its size in the Build tab";
                        ui.label(RichText::new(text).color(WARN));
                    }
                    if !wing.is_empty() {
                        let list = wing
                            .iter()
                            .map(|&(d, n)| format!("{n} {}", self.game.design_name(PLAYER, d)));
                        let list: Vec<String> = list.collect();
                        let what = if full { "Comes with" } else { "Without its" };
                        ui.label(format!("{what} {}", list.join(", ")));
                    }
                    self.kind_facts(ui, &k);
                });
                if r.clicked() {
                    if k.speed_kmh == 0.0 && k.domain == Domain::Land {
                        self.tool = Tool::Place { city, kind };
                    } else {
                        self.send(Command::Raise {
                            city,
                            kind,
                            cell: None,
                            at: None,
                            full,
                        });
                    }
                }
            }
            if locked > 0 {
                let text = RichText::new(format!("{locked} more with\ntechnology")).size(11.0);
                let b = Button::new(text.color(DIM)).min_size(vec2(84.0, CARD.y));
                if ui
                    .add(b)
                    .on_hover_text("Open the technology tree")
                    .clicked()
                {
                    self.open_lab(true);
                }
            }
        });
    }

    /// Divisions this base can raise as a whole.
    fn division_cards(&mut self, ui: &mut Ui, city: u32, base: usize, have: f64, quick: f64) {
        let lines = self.game.cities[city as usize].building(base);
        let lines = lines.map_or(1, |b| self.game.lines(b));
        let presets = self.game.nations[PLAYER as usize].presets.clone();
        for (i, p) in presets.iter().enumerate() {
            let (cost, days, from) = self.game.preset_cost(PLAYER, p, lines);
            let science = self.game.science(PLAYER);
            let known = |u: &(usize, u32)| science.has(self.game.standard(PLAYER, u.0).tech);
            if from != Some(base) || !p.units.iter().all(known) {
                continue;
            }
            let why = self.game.can_raise_division(PLAYER, city, i).err();
            let ok = have >= cost && why.is_none();
            let (rect, r) = card(ui, CARD, false, ok);
            let color = if ok { TEXT } else { DIM };
            // Two frames behind each other: more than one unit.
            let c = rect.left_center() + vec2(18.0, 0.0);
            for d in [vec2(3.0, -3.0), vec2(-1.0, 1.0)] {
                let b = Rect::from_center_size(c + d, vec2(19.0, 13.0));
                let s = Stroke::new(1.2, color);
                ui.painter().rect(b, 1.0, RAISED, s, StrokeKind::Inside);
            }
            let class = p.face().map(|d| self.game.standard(PLAYER, d).class);
            icon(ui.painter(), c + vec2(-1.0, 1.0), 5.0, class, color);
            let at = rect.left_top() + vec2(35.0, 7.0);
            line(ui, at, 130.0, &p.name, 12.0, color);
            let color = if have < cost { BAD } else { DIM };
            let text = format!("{}, {:.0} days", money(cost), days / quick);
            line(ui, at + vec2(0.0, 16.0), 130.0, &text, 10.5, color);
            let r = r.on_hover_ui(|ui| {
                ui.set_max_width(260.0);
                title(ui, &p.name);
                for &(design, count) in &p.units {
                    let name = self.game.design_name(PLAYER, design);
                    ui.label(format!("{count} x {name}"));
                }
                if let Some(why) = why {
                    ui.label(RichText::new(why).color(WARN));
                }
                let text = "Change it under Technology, Divisions";
                ui.label(RichText::new(text).color(DIM));
            });
            if r.clicked() {
                self.send(Command::RaiseDivision { city, preset: i });
            }
        }
    }

    fn row_head(&mut self, ui: &mut Ui, name: &str, all: usize, pick: impl FnOnce(&mut Self)) {
        ui.allocate_ui_with_layout(vec2(58.0, CARD.y), Layout::top_down(Align::Min), |ui| {
            ui.set_width(58.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(name).size(12.0).color(ACCENT));
            if all > 1 {
                let b = Button::new(RichText::new("Select all").size(10.5));
                ui.spacing_mut().button_padding = vec2(3.0, 1.0);
                if ui.add(b.min_size(vec2(56.0, 18.0))).clicked() {
                    pick(self);
                }
            } else if all == 0 && name == "Here" {
                ui.label(RichText::new("No units").size(10.5).color(DIM));
            }
        });
    }

    // Orders.

    fn order_cards(&mut self, ui: &mut Ui) {
        let units: Vec<Unit> = self
            .picked
            .iter()
            .filter_map(|&id| self.game.unit(id).cloned())
            .collect();
        ui.spacing_mut().item_spacing.y = 5.0;
        ui.horizontal(|ui| {
            ui.set_height(CARD.y + 8.0);
            ui.spacing_mut().item_spacing.x = 5.0;
            // Whatever is inside something is shown there, beside the others.
            let mut shown: Vec<Inside> = Vec::new();
            for u in &units {
                let k = self.game.kind_of(u);
                let place = if k.lift + k.hangar > 0 {
                    Some(Inside::Ship(u.id))
                } else {
                    self.place_of(u)
                };
                match place {
                    Some(p) if shown.contains(&p) => {}
                    Some(p) => {
                        shown.push(p);
                        self.tray(ui, p);
                    }
                    None => self.unit_card(ui, u),
                }
            }
        });
        if self.confirm_disband {
            return self.disband_row(ui, &units);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            self.stance(ui, &units);
            self.order_buttons(ui, &units);
        });
    }

    /// Weapons, emissions, speed and height.
    fn stance(&mut self, ui: &mut Ui, all: &[Unit]) {
        let kinds: Vec<UnitKind> = all.iter().map(|u| self.game.kind_of(u).clone()).collect();
        if kinds.is_empty() || kinds.iter().all(|k| k.domain == Domain::Orbit) {
            return;
        }
        // A choice shows only when every selected unit has it.
        fn same<T: Copy + PartialEq>(all: &[Unit], f: fn(&Behaviour) -> T) -> Option<T> {
            let first = f(&all.first()?.plan);
            all.iter().all(|u| f(&u.plan) == first).then_some(first)
        }
        let mut change: Vec<Change> = Vec::new();
        if kinds.iter().any(|k| !k.weapons.is_empty())
            && let Some(v) = segments(
                ui,
                "Weapons (F)",
                same(all, |p| p.fire),
                &[
                    (Fire::Free, "Free", GOOD, "Fire at every enemy in range"),
                    (
                        Fire::Defend,
                        "Tight",
                        WARN,
                        "Fire only at enemies that can hurt it",
                    ),
                    (Fire::Hold, "Hold", BAD, "Never fire, not even at missiles"),
                ],
            )
        {
            change.push(Box::new(move |p| p.fire = v));
        }
        if kinds.iter().any(UnitKind::emits)
            && let Some(v) = segments(
                ui,
                "EMCON (R)",
                same(all, |p| p.radar),
                &[
                    (
                        Radar::Off,
                        "Silent",
                        GOOD,
                        "Radar and jammers off. Others can't hear it",
                    ),
                    (
                        Radar::Auto,
                        "Auto",
                        ACCENT,
                        "On, except in cover. Veterans also switch off when a radar-seeking \
                         missile comes",
                    ),
                    (
                        Radar::On,
                        "Active",
                        WARN,
                        "Radar and jammers on. Enemies can hear them far away",
                    ),
                ],
            )
        {
            change.push(Box::new(move |p| p.radar = v));
        }
        if kinds.iter().any(|k| k.speed_kmh > 0.0)
            && let Some(v) = segments(
                ui,
                "Speed",
                same(all, |p| p.throttle),
                &[
                    (
                        Throttle::Slow,
                        "Slow",
                        ACCENT,
                        "Harder to notice, and aircraft use less fuel",
                    ),
                    (Throttle::Cruise, "Cruise", ACCENT, "The normal speed"),
                    (
                        Throttle::Full,
                        "Full",
                        ACCENT,
                        "Faster, but easier to notice, and radar and sonar reach less far. \
                         Aircraft burn much more fuel",
                    ),
                ],
            )
        {
            change.push(Box::new(move |p| p.throttle = v));
        }
        let height: &[(Height, &str, Color32, &str)] =
            if kinds.iter().any(|k| k.domain == Domain::Air) {
                &[
                    (
                        Height::Low,
                        "Low",
                        ACCENT,
                        "Under the radar, but it sees less and burns more fuel",
                    ),
                    (Height::Normal, "Medium", ACCENT, "The normal height"),
                    (
                        Height::High,
                        "High",
                        ACCENT,
                        "Its radar reaches further and it saves fuel, but it is seen from afar",
                    ),
                ]
            } else if kinds.iter().any(|k| k.domain == Domain::Sub) {
                &[
                    (Height::Normal, "Shallow", ACCENT, "Faster, and hears more"),
                    (
                        Height::Low,
                        "Deep",
                        ACCENT,
                        "Much harder to find, but slower and with poorer sonar",
                    ),
                ]
            } else {
                &[]
            };
        if !height.is_empty() {
            let name = if height.len() == 3 { "Height" } else { "Depth" };
            if let Some(v) = segments(ui, name, same(all, |p| p.height), height) {
                change.push(Box::new(move |p| p.height = v));
            }
        }
        self.change_plans(all, &change);
    }

    fn order_buttons(&mut self, ui: &mut Ui, units: &[Unit]) {
        let kinds: Vec<UnitKind> = units.iter().map(|u| self.game.kind_of(u).clone()).collect();
        let moves = kinds.iter().any(|k| k.speed_kmh > 0.0);
        let grouped = units[0].group.is_some() && units.iter().all(|u| u.group == units[0].group);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            ui.spacing_mut().button_padding.x = 7.0;
            ui.label(RichText::new("Orders").small().color(DIM));
            ui.horizontal(|ui| {
                let tool = self.tool;
                let button = |ui: &mut Ui, on: bool, text: &str, hint: &str| {
                    let b = Button::selectable(on, text).frame_when_inactive(true);
                    let r = ui.add(b.min_size(vec2(48.0, 24.0)));
                    r.on_hover_text(hint).clicked()
                };
                // Only orders that these units can carry out.
                if moves {
                    let hint = "Keep watch around a place (V)";
                    if button(ui, tool == Tool::Patrol, "Patrol", hint) {
                        self.tool = Tool::Patrol;
                    }
                }
                if moves && kinds.iter().any(|k| !k.weapons.is_empty()) {
                    let hint = "Go after an enemy unit, or strike a place";
                    if button(ui, tool == Tool::Attack, "Attack", hint) {
                        self.tool = Tool::Attack;
                    }
                }
                if moves {
                    let hint = "Stay with one of your units and fight what comes near it";
                    if button(ui, tool == Tool::Escort, "Escort", hint) {
                        self.tool = Tool::Escort;
                    }
                }
                if kinds.iter().any(|k| k.tanker > 0.0) {
                    let hint = "Wait at a place and refuel your aircraft that come near";
                    if button(ui, tool == Tool::Refuel, "Refuel here", hint) {
                        self.tool = Tool::Refuel;
                    }
                }
                let air = kinds.iter().all(|k| k.domain == Domain::Air);
                if self.can_strike() && !air {
                    let hint = "Fire at a place, with strategic weapons too (T)";
                    if button(ui, tool == Tool::Strike, "Strike", hint) {
                        self.tool = Tool::Strike;
                    }
                }
                if moves {
                    if button(
                        ui,
                        false,
                        "Stop",
                        "Stop there. Aircraft go back to base (H)",
                    ) {
                        self.give(Order::Hold);
                    }
                    let hint = "Go to the nearest base for repairs and ammunition";
                    if button(ui, false, "Return", hint) {
                        self.give(Order::Return);
                    }
                }
                if grouped || units.len() > 1 {
                    let text = if grouped { "Ungroup" } else { "Group" };
                    if button(ui, false, text, "Move and select them together (G)") {
                        self.toggle_group();
                    }
                }
                if button(ui, false, "Disband", "Dismiss these units for good") {
                    self.confirm_disband = true;
                }
            });
        });
    }

    fn disband_row(&mut self, ui: &mut Ui, units: &[Unit]) {
        ui.horizontal(|ui| {
            let what = match units {
                [one] => one.name.clone(),
                many => format!("{} units", many.len()),
            };
            ui.label(format!("Disband {what} for good?"));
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

    /// What a province does by itself, and its borders.
    fn province_cards(&mut self, ui: &mut Ui, seat: u32) {
        let c = &self.game.cities[seat as usize];
        let (old, left) = (c.plan, self.game.plan_purse(seat));
        let mut plan = old;
        let small = |ui: &mut Ui, text: String| {
            ui.label(RichText::new(text).small().color(DIM));
        };
        let gap = |ui: &mut Ui| {
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);
        };
        const SWITCH: [(bool, &str, Color32, &str); 2] = [
            (false, "Off", DIM, "Only you decide"),
            (true, "On", GOOD, "Done for you, within the budget"),
        ];
        let policy = self.game.nations[PLAYER as usize].policy;
        let given = c.given;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                let who = match (plan.by_hand, plan.active()) {
                    (_, true) => 1,
                    (true, _) => 2,
                    _ => 0,
                };
                let all = [
                    (
                        0,
                        "Government",
                        GOOD,
                        "Your priorities decide what is built here",
                    ),
                    (
                        1,
                        "Own plan",
                        GOOD,
                        "Follows the rules you set here, within a budget",
                    ),
                    (2, "You", DIM, "Nothing happens unless you ask for it"),
                ];
                if let Some(v) = segments(ui, "Run by", Some(who), &all) {
                    plan.by_hand = v == 2;
                    let on = v == 1;
                    (plan.harvest, plan.upgrade) = match on {
                        true => (true, Growth::Need),
                        false => (false, Growth::Off),
                    };
                    plan.expand &= on;
                }
                if who == 0 {
                    ui.horizontal(|ui| {
                        small(ui, "Importance".into());
                        ui.spacing_mut().slider_width = 90.0;
                        let slider = egui::Slider::new(&mut plan.push, -1.0..=1.0);
                        ui.add(slider.show_value(false)).on_hover_text(
                            "How much of the money for provinces comes here, and how \
                             large it may grow",
                        );
                    });
                    let text = match policy.on {
                        true => format!("{} spent here lately", money(given)),
                        false => "The government is off".into(),
                    };
                    small(ui, text);
                }
            });
            if !plan.active() {
                return;
            }
            gap(ui);
            ui.vertical(|ui| {
                if let Some(v) = segments(ui, "Harvest deposits", Some(plan.harvest), &SWITCH) {
                    plan.harvest = v;
                }
                let (used, all) = self.deposits(seat);
                small(
                    ui,
                    match all {
                        0 => "No deposits on its land".into(),
                        _ => format!("{used} of {all} deposits worked"),
                    },
                );
                small(ui, "Builds mines, rigs and roads".into());
            });
            gap(ui);
            ui.vertical(|ui| {
                if let Some(v) = segments(ui, "Expand", Some(plan.expand), &SWITCH) {
                    plan.expand = v;
                    // A goal it has already reached would do nothing.
                    let now = self.game.province_size(seat);
                    if v && plan.cells <= now {
                        plan.cells = (now + 49) / 10 * 10;
                    }
                }
                ui.horizontal(|ui| {
                    small(ui, "Up to".into());
                    let cells = egui::DragValue::new(&mut plan.cells);
                    ui.add(cells.range(1..=2000).suffix(" cells"));
                });
                let now = self.game.province_size(seat);
                small(ui, format!("{now} cells now"));
            });
            gap(ui);
            ui.vertical(|ui| {
                let kind = match plan.upgrade {
                    Growth::Off => 0,
                    Growth::Need => 1,
                    Growth::Level(_) => 2,
                };
                let need = "Enlarges what has become too small: housing that fills up, busy \
                            ports and bases, goods that got dear";
                let all = [
                    (0, "Off", DIM, "Only you decide"),
                    (1, "When needed", GOOD, need),
                    (2, "To a level", GOOD, "Raises every building to this level"),
                ];
                if let Some(v) = segments(ui, "Upgrade buildings", Some(kind), &all) {
                    plan.upgrade = [Growth::Off, Growth::Need, Growth::Level(3)][v];
                }
                if let Growth::Level(l) = &mut plan.upgrade {
                    ui.horizontal(|ui| {
                        small(ui, "Size and facilities up to".into());
                        ui.add(egui::DragValue::new(l).range(1..=10));
                    });
                } else if plan.upgrade == Growth::Need {
                    small(ui, "Also adds a port and industry".into());
                }
            });
            gap(ui);
            ui.vertical(|ui| {
                small(ui, "Budget a month".into());
                let most = (self.game.nations[PLAYER as usize].money * 0.5).max(5000.0);
                let most = most.max(plan.budget);
                let slider = egui::Slider::new(&mut plan.budget, 0.0..=most);
                let slider = slider.step_by(50.0).custom_formatter(|v, _| money(v));
                ui.add(slider)
                    .on_hover_text("What it does not spend is saved up for a few months");
                small(ui, format!("{} left to spend", money(left.max(0.0))));
            });
        });
        if plan != old {
            self.send(Command::SetPlan { city: seat, plan });
        }
    }

    fn border_buttons(&mut self, ui: &mut Ui, seat: u32) {
        let cities = self.game.province_cities(seat);
        let name = |g: &dl_sim::Game, c: u32| g.cities[c as usize].name.clone();
        ui.horizontal(|ui| {
            for &c in &cities {
                let text = match cities.len() {
                    1 => "Redraw".to_owned(),
                    _ => format!("Redraw {}", name(&self.game, c)),
                };
                let hint = "Paint the land this city works by hand";
                if ui.button(text).on_hover_text(hint).clicked() {
                    self.tool = Tool::Province(c);
                }
            }
        });
        ui.horizontal(|ui| {
            for &city in cities.iter().skip(1) {
                let text = format!("Split off {}", name(&self.game, city));
                let hint = "Gives it a province of its own, with the land it works";
                if ui.button(text).on_hover_text(hint).clicked() {
                    self.send(Command::SplitProvince { city });
                }
            }
        });
        let mut near: Vec<u32> = (0..self.game.cities.len() as u32)
            .filter(|&c| self.game.can_share(c, seat).is_ok())
            .collect();
        let at = self.game.cities[seat as usize].pos;
        let far = |c: &u32| self.game.km_between(at, self.game.cities[*c as usize].pos);
        near.sort_by(|a, b| far(a).total_cmp(&far(b)));
        ui.horizontal(|ui| {
            for city in near.into_iter().take(2) {
                let text = format!("Join with {}", name(&self.game, city));
                let hint = "They then share one province and one plan";
                if ui.button(text).on_hover_text(hint).clicked() {
                    self.send(Command::ShareProvince { city, with: seat });
                }
            }
        });
    }

    /// Deposits a province has on its land: how many are worked, and all.
    pub fn deposits(&self, seat: u32) -> (usize, usize) {
        let g = &self.game;
        let here = |&c: &u32| g.world.deposit[c as usize] != 255 && g.seat_of(c) == Some(seat);
        let all = (0..g.owner.len() as u32).filter(here).count();
        let cities = g.province_cities(seat);
        let buildings = cities.iter().flat_map(|&c| &g.cities[c as usize].buildings);
        let dug = |b: &&dl_sim::game::Building| {
            b.size > 0 && g.content.buildings[b.kind].harvest > 0.0 && here(&b.cell)
        };
        (buildings.filter(dug).count(), all)
    }

    /// The bases in the side panel, which open here.
    pub fn base_list(&mut self, ui: &mut Ui) {
        section(ui, "Bases");
        let bases = self.game.military_bases(PLAYER);
        if bases.is_empty() {
            let text = "Build an army base, airbase or naval yard in one of your cities.";
            ui.label(RichText::new(text).color(DIM));
        }
        for (city, b) in bases {
            let (room, used) = self.game.support(city, b);
            let k = &self.game.content.buildings[b];
            let name = &self.game.cities[city as usize].name;
            let text = RichText::new(format!("{}, {name}", k.name)).color(TEXT);
            let mut open = false;
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(20.0, 18.0), Sense::hover());
                structure(ui.painter(), r.center(), 7.0, &k.icon, TEXT);
                let hint = "See its units and raise new ones in the bar below";
                open = ui.link(text).on_hover_text(hint).clicked();
                right(ui, |ui| {
                    let color = if used >= room { WARN } else { DIM };
                    let text = format!("{used}/{room}");
                    ui.label(RichText::new(text).monospace().color(color));
                });
            });
            if open {
                self.open_base(city, b);
                self.go_to(self.game.cities[city as usize].cell, 14.0);
            }
        }
        // Outposts that units can use.
        let mine = self.game.cities.iter().filter(|c| c.owner == PLAYER);
        let posts: Vec<_> = mine
            .flat_map(|c| c.buildings.iter().map(move |b| (b.clone(), c.name.clone())))
            .filter(|(b, _)| {
                let k = &self.game.content.buildings[b.kind];
                b.size > 0 && !(k.serves.is_empty() && k.supplies.is_empty())
            })
            .collect();
        for (b, city) in posts {
            let k = &self.game.content.buildings[b.kind];
            let text = RichText::new(format!("{}, {city}", k.name)).color(TEXT);
            let mut open = false;
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(20.0, 18.0), Sense::hover());
                structure(ui.painter(), r.center(), 7.0, &k.icon, TEXT);
                let hint = "Show it on the map and in the bar below";
                open = ui.link(text).on_hover_text(hint).clicked();
            });
            if open {
                self.selected = Some(Select::Site(b.id));
                self.go_to(b.cell, 14.0);
            }
        }
    }
}
