//! The screen of the forces: areas of operation, their branches, and the sea
//! routes they look after.

use crate::bar::{CHOSEN, segments};
use crate::hud::right;
use crate::play::{Play, Select};
use crate::spies::column;
use crate::style::*;
use crate::symbols::icon;
use dl_sim::content::{Class, Domain, Mode};
use dl_sim::game::{Command, PLAYER};
use dl_sim::staff::{self, Branch, Stance};
use dl_sim::units::Order;
use egui::{
    Color32, Context, FontId, Id, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, vec2,
};

#[derive(Default)]
pub struct CommandRoom {
    pub open: bool,
    /// The area on show, by id. The home area is 0.
    area: u32,
    /// Its name while it is being written.
    name: Option<String>,
}

const LEFT: f32 = 270.0;
const RIGHT: f32 = 360.0;

fn small(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).small().color(DIM));
}

fn branch_name(b: Branch) -> (&'static str, &'static str, Option<Class>) {
    match b {
        Branch::Army => ("Army", "units", Some(Class::Infantry)),
        Branch::Navy => ("Navy", "ships", Some(Class::Warship)),
        Branch::Air => ("Air force", "flights", Some(Class::Fighter)),
    }
}

/// How each branch behaves, in words that fit it.
fn stance_name(b: Branch, s: Stance) -> (&'static str, Color32, &'static str) {
    match (s, b) {
        (Stance::Auto, Branch::Army) => (
            "Auto",
            GOOD,
            "Guards key places. In a war, a part of it attacks weaker enemies",
        ),
        (Stance::Auto, Branch::Navy) => (
            "Auto",
            GOOD,
            "Escorts merchants on dangerous routes, patrols the others, and keeps some ships home",
        ),
        (Stance::Auto, Branch::Air) => (
            "Auto",
            GOOD,
            "Watches over cities and routes. In a war, a part of it strikes",
        ),
        (Stance::Guard, Branch::Army) => ("Guard", ACCENT, "Stays at key places, also in a war"),
        (Stance::Guard, Branch::Navy) => (
            "Guard",
            ACCENT,
            "Stays near its ports, and escorts merchants only on dangerous routes",
        ),
        (Stance::Guard, Branch::Air) => ("Guard", ACCENT, "Stays ready to meet what comes"),
        (Stance::Patrol, Branch::Army) => ("Patrol", ACCENT, "Moves along the borders"),
        (Stance::Patrol, Branch::Navy) => {
            ("Patrol", ACCENT, "Every ship sails along your sea routes")
        }
        (Stance::Patrol, Branch::Air) => ("Patrol", ACCENT, "Always has aircraft in the air"),
        (Stance::Attack, _) => (
            "Attack",
            BAD,
            "Goes after the enemy with all it has. In peace it guards",
        ),
    }
}

impl Play {
    pub fn open_command(&mut self, open: bool) {
        self.close_screens();
        self.command.open = open;
        self.command.name = None;
    }

    pub fn show_area(&mut self, area: u32) {
        self.open_command(true);
        self.command.area = area;
    }

    pub fn command_room(&mut self, ctx: &Context) {
        let screen = ctx.content_rect();
        let rect = Rect::from_min_max(screen.min + vec2(12.0, 70.0), screen.max - vec2(12.0, 12.0));
        let inside = rect.size() - vec2(30.0, 24.0);
        let areas = self.game.nations[PLAYER as usize].areas.clone();
        if !areas.iter().any(|a| a.id == self.command.area) {
            self.command.area = 0;
            self.command.name = None;
        }
        egui::Area::new(Id::unique("command"))
            .fixed_pos(rect.min)
            .show(ctx, |ui| {
                frame().fill(PANEL).show(ui, |ui| {
                    ui.set_min_size(inside);
                    ui.set_max_size(inside);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Military").font(FontId::new(17.0, bold())));
                        ui.add_space(12.0);
                        let old = self.game.nations[PLAYER as usize].policy;
                        let mut on = old.staff;
                        let hint = "Units left to the command patrol, escort and guard by the \
                                    rules here. Units you order yourself stay yours";
                        let r = ui.checkbox(&mut on, "The command leads the forces");
                        if r.on_hover_text(hint).changed() {
                            let policy = dl_sim::policy::Policy { staff: on, ..old };
                            self.send(Command::SetPolicy { policy });
                        }
                        right(ui, |ui| {
                            if ui.button("Close").on_hover_text("U or Esc").clicked() {
                                self.command.open = false;
                            }
                            let share = self.game.army_share(PLAYER) * 100.0;
                            let limit = self.game.army_limit(PLAYER) * 100.0;
                            let text = format!("Costs {share:.0}% of income, up to {limit:.0}%");
                            ui.label(RichText::new(text).color(DIM)).on_hover_text(
                                "The limit follows the priority of military safety. New units \
                                 wait when the forces cost more",
                            );
                        });
                    });
                    ui.separator();
                    let height = ui.available_height();
                    let middle = inside.x - LEFT - RIGHT - 58.0;
                    let area = areas.iter().find(|a| a.id == self.command.area);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        column(ui, "areas", vec2(LEFT, height), |ui| {
                            self.area_list(ui, &areas)
                        });
                        ui.separator();
                        let Some(area) = area else { return };
                        column(ui, "area", vec2(middle, height), |ui| {
                            self.area_page(ui, area)
                        });
                        ui.separator();
                        column(ui, "area land", vec2(RIGHT, height), |ui| {
                            self.area_land(ui, area);
                            self.area_routes(ui, area);
                        });
                    });
                });
            });
    }

    fn area_list(&mut self, ui: &mut Ui, areas: &[staff::Area]) {
        section(ui, "Areas of operation");
        for a in areas {
            self.area_card(ui, a);
        }
        ui.add_space(6.0);
        let sort = "Sorts your provinces into home, north, east, south and west of the capital";
        if ui.button("Sort by direction").on_hover_text(sort).clicked() {
            self.send(Command::SortAreas);
        }
        let room = areas.len() < staff::MOST_AREAS;
        let new = ui.add_enabled(room, egui::Button::new("New area"));
        if new
            .on_hover_text("An empty area. Give it provinces on the right")
            .clicked()
        {
            let mut n = areas.len();
            while areas.iter().any(|a| a.name == format!("Area {n}")) {
                n += 1;
            }
            let area = staff::Area::new(staff::NEW_AREA, &format!("Area {n}"));
            if self.send(Command::SetArea { area }) {
                let all = &self.game.nations[PLAYER as usize].areas;
                self.command.area = all.last().map_or(0, |a| a.id);
                self.command.name = None;
            }
        }
        ui.add_space(6.0);
        small(
            ui,
            "Every province belongs to one area. Its units defend it, and new ones go where the \
             most are missing.",
        );
    }

    fn area_card(&mut self, ui: &mut Ui, a: &staff::Area) {
        let chosen = self.command.area == a.id;
        let size = vec2(ui.available_width(), 56.0);
        let (rect, r) = ui.allocate_exact_size(size, Sense::click());
        let fill = match (chosen, r.hovered()) {
            (true, _) => CHOSEN,
            (_, true) => RAISED,
            _ => PANEL,
        };
        let edge = Stroke::new(1.0, if chosen { ACCENT } else { EDGE });
        ui.painter().rect(rect, 2.0, fill, edge, StrokeKind::Inside);
        let at = rect.min + vec2(11.0, 7.0);
        line(ui, at, size.x - 110.0, &a.name, 13.5, TEXT);
        let seats = self.game.area_seats(PLAYER, a.id).len();
        let text = match seats {
            1 => "1 province".to_owned(),
            n => format!("{n} provinces"),
        };
        let font = FontId::proportional(11.0);
        let top = rect.right_top() + vec2(-10.0, 9.0);
        ui.painter()
            .text(top, egui::Align2::RIGHT_TOP, text, font, DIM);
        let forces = self.game.area_forces(PLAYER, a.id);
        for (i, b) in Branch::ALL.into_iter().enumerate() {
            let at = rect.min + vec2(20.0 + i as f32 * 78.0, 40.0);
            let lack = a.want[i].is_some_and(|w| w > forces[i]);
            let color = if lack { WARN } else { DIM };
            icon(ui.painter(), at, 6.5, branch_name(b).2, color);
            let text = match a.want[i] {
                Some(w) => format!("{} of {w}", forces[i]),
                None => format!("{}", forces[i]),
            };
            line(ui, at + vec2(13.0, -7.0), 56.0, &text, 11.5, color);
        }
        if r.clicked() {
            self.command.area = a.id;
            self.command.name = None;
        }
    }

    fn area_page(&mut self, ui: &mut Ui, old: &staff::Area) {
        let mut a = old.clone();
        ui.horizontal(|ui| {
            let mut name = self.command.name.clone().unwrap_or_else(|| a.name.clone());
            let edit = egui::TextEdit::singleline(&mut name)
                .font(FontId::new(15.0, bold()))
                .char_limit(24)
                .desired_width(200.0);
            let r = ui.add(edit).on_hover_text("Its name");
            if r.changed() {
                self.command.name = Some(name.clone());
            }
            if r.lost_focus() && self.command.name.take().is_some() {
                a.name = name;
            }
            ui.checkbox(&mut a.first, "New units go here first");
            right(ui, |ui| {
                let hint = "Its provinces and units go back to the home area";
                if a.id != 0 && ui.button("Remove area").on_hover_text(hint).clicked() {
                    self.send(Command::DropArea { id: old.id });
                }
                if ui
                    .button("Show")
                    .on_hover_text("Go there on the map")
                    .clicked()
                {
                    let seat = self.game.area_seats(PLAYER, a.id).first().copied();
                    if let Some(s) = seat {
                        self.command.open = false;
                        let cell = self.game.cities[s as usize].cell;
                        self.go_to(cell, 7.0);
                    }
                }
            });
        });
        ui.add_space(4.0);
        for b in Branch::ALL {
            self.branch(ui, &mut a, b);
        }
        // An area that was just removed is gone.
        let there = |x: &staff::Area| x.id == old.id;
        if a != *old && self.game.nations[PLAYER as usize].areas.iter().any(there) {
            self.send(Command::SetArea { area: a });
        }
    }

    fn branch(&mut self, ui: &mut Ui, a: &mut staff::Area, b: Branch) {
        let i = b as usize;
        let (name, what, class) = branch_name(b);
        let g = &self.game;
        let here = |u: &&dl_sim::units::Unit| {
            let domain = g.kind_of(u).domain;
            u.owner == PLAYER
                && domain != Domain::Orbit
                && Branch::of(domain) == b
                && g.area_of(u) == a.id
        };
        let units: Vec<&dl_sim::units::Unit> = g.units.iter().filter(here).collect();
        let led = units.iter().filter(|u| g.is_commanded(u)).count();
        let all = g.area_forces(PLAYER, a.id)[i] as usize;
        let coming = g.area_coming(PLAYER, a.id)[i] as usize;
        let ids: Vec<u32> = units.iter().map(|u| u.id).collect();
        // Kinds of units with how many there are, and what they are doing.
        let mut kinds: Vec<(Option<Class>, String, u32)> = Vec::new();
        let mut doing: Vec<(&str, u32)> = Vec::new();
        for u in &units {
            let k = g.kind_of(u);
            match kinds.iter_mut().find(|x| x.1 == k.name) {
                Some(x) => x.2 += 1,
                None => kinds.push((Some(k.class), k.name.clone(), 1)),
            }
            let word = self.doing(u);
            match doing.iter_mut().find(|x| x.0 == word) {
                Some(x) => x.1 += 1,
                None => doing.push((word, 1)),
            }
        }
        kinds.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.cmp(&b.1)));
        doing.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));

        let doing: Vec<String> = doing.iter().map(|(w, n)| format!("{n} {w}")).collect();
        let count = units.len();

        egui::Frame::new()
            .fill(BACK)
            .stroke(Stroke::new(1.0, EDGE))
            .corner_radius(3.0)
            .inner_margin(egui::Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    icon(ui.painter(), rect.center(), 8.0, class, ACCENT);
                    ui.label(RichText::new(name).size(14.0).color(Color32::WHITE));
                    let mut text = format!("{} {what}", count);
                    if all > count {
                        text += &format!(", {} being raised", all - count);
                    }
                    if coming > all {
                        text += &format!(", {} planned", coming - all);
                    }
                    ui.label(RichText::new(text).color(DIM));
                    right(ui, |ui| {
                        let mine = count - led;
                        if mine > 0 {
                            let hint = "You gave them orders yourself. Hand them back and they \
                                        follow the rules here again";
                            let text = format!("Hand over {mine}");
                            if ui.button(text).on_hover_text(hint).clicked() {
                                self.hand_over = Some((ids.clone(), a.id));
                            }
                        }
                        if !ids.is_empty()
                            && ui
                                .button("Select")
                                .on_hover_text("Select them on the map")
                                .clicked()
                        {
                            self.command.open = false;
                            self.pick_units(&ids, false);
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        small(ui, "How many");
                        ui.horizontal(|ui| {
                            let mut fixed = a.want[i].is_some();
                            let hint = "Without a number they grow as money and the priority of \
                                        military safety allow";
                            if ui
                                .checkbox(&mut fixed, "Set a number")
                                .on_hover_text(hint)
                                .changed()
                            {
                                a.want[i] = fixed.then_some(coming as u32);
                            }
                            if let Some(want) = &mut a.want[i] {
                                let drag = egui::DragValue::new(want).speed(0.1).range(0..=200);
                                ui.add(drag)
                                    .on_hover_text("New ones are raised until it is met");
                            }
                        });
                    });
                    ui.add_space(18.0);
                    let all: Vec<_> = Stance::ALL
                        .into_iter()
                        .map(|s| {
                            let (name, color, hint) = stance_name(b, s);
                            (s, name, color, hint)
                        })
                        .collect();
                    if let Some(s) = segments(ui, "How they operate", Some(a.stance[i]), &all) {
                        a.stance[i] = s;
                    }
                });
                if b == Branch::Navy {
                    ui.checkbox(&mut a.escorts, "Escort merchants on routes from this area")
                        .on_hover_text(
                            "Dangerous routes come first. Ships stay with the merchants and meet \
                             what attacks them",
                        );
                }
                if !kinds.is_empty() {
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        for (class, name, n) in &kinds {
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(18.0, 14.0), Sense::hover());
                            icon(ui.painter(), rect.center(), 5.5, *class, DIM);
                            ui.label(RichText::new(format!("{n} {name}")).size(12.0));
                            ui.add_space(6.0);
                        }
                    });
                    small(ui, format!("Now: {}", doing.join(", ")));
                }
            });
        if let Some((units, area)) = self.hand_over.take() {
            let area = Some(area);
            self.send(Command::AssignUnits { units, area });
        }
        ui.add_space(4.0);
    }

    /// Which provinces are in the area. A click moves one in or out.
    fn area_land(&mut self, ui: &mut Ui, a: &staff::Area) {
        section(ui, "Provinces");
        let areas = self.game.nations[PLAYER as usize].areas.clone();
        let mut all: Vec<(u32, u32)> = (0..self.game.cities.len() as u32)
            .filter(|&s| {
                let c = &self.game.cities[s as usize];
                c.owner == PLAYER && c.seat == s
            })
            .map(|s| (s, self.game.area_of_city(s)))
            .collect();
        all.sort_by_key(|x| (x.1 != a.id, x.1));
        for (seat, now) in &all {
            let c = &self.game.cities[*seat as usize];
            let towns = self.game.cities.iter().filter(|x| x.seat == *seat).count();
            let mut here = *now == a.id;
            let name = c.name.clone();
            ui.horizontal(|ui| {
                // What is not in another area is at home.
                let fixed = here && a.id == 0;
                let r = ui.add_enabled(!fixed, egui::Checkbox::new(&mut here, name));
                if r.changed() {
                    let area = if here { a.id } else { 0 };
                    self.send(Command::AssignProvince { city: *seat, area });
                }
                right(ui, |ui| {
                    let text = match areas.iter().find(|x| x.id == *now) {
                        Some(x) if *now != a.id => format!("in {}", x.name),
                        _ if towns == 1 => "1 city".into(),
                        _ => format!("{towns} cities"),
                    };
                    small(ui, text);
                });
            });
        }
        if all.is_empty() {
            small(ui, "You have no provinces yet.");
        }
    }

    /// Sea routes from here: how safe they are, and who guards them.
    fn area_routes(&mut self, ui: &mut Ui, a: &staff::Area) {
        section(ui, "Sea routes");
        let g = &self.game;
        let here = |c: u32| {
            g.cities.get(c as usize).is_some_and(|x| x.owner == PLAYER) && g.area_of_city(c) == a.id
        };
        let all: Vec<(f32, usize, usize, u32, String)> = g
            .lanes
            .iter()
            .filter(|l| l.mode == Mode::Sea && l.open && (here(l.a) || here(l.b)))
            .map(|l| {
                let name = |c: u32| g.cities[c as usize].name.as_str();
                let text = format!("{} to {}", name(l.a), name(l.b));
                let ships = g.merchants(l).len();
                let own = |u: &&dl_sim::units::Unit| u.owner == PLAYER;
                let guards = g.guards_of(l.id).filter(own).count();
                (l.danger, guards, ships, l.id, text)
            })
            .collect();
        // Each side has its own line on the same way. One row is enough.
        let mut pairs: Vec<(f32, usize, usize, u32, String)> = Vec::new();
        for x in all {
            let back = x.4.split_once(" to ").map(|(a, b)| format!("{b} to {a}"));
            match pairs.iter_mut().find(|p| Some(&p.4) == back.as_ref()) {
                Some(p) => {
                    p.0 = p.0.max(x.0);
                    p.1 += x.1;
                    p.2 += x.2;
                }
                None => pairs.push(x),
            }
        }
        let mut all = pairs;
        all.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then(b.1.cmp(&a.1))
                .then(b.2.cmp(&a.2))
                .then(a.3.cmp(&b.3))
        });
        let risky = self.game.content.rules.staff.risky;
        for (danger, guards, ships, id, text) in all.iter().take(14) {
            let (word, color) = danger_word(*danger, risky);
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.0, color);
                let r = ui.link(RichText::new(text).size(12.5));
                if r.on_hover_text(word).clicked() {
                    self.command.open = false;
                    self.selected = Some(Select::Lane(*id));
                    if let Some(l) = self.game.lane(*id) {
                        self.go_to(l.path[l.path.len() / 2], 7.0);
                    }
                }
                right(ui, |ui| {
                    let many = |n: usize, what: &str| match n {
                        1 => format!("1 {what}"),
                        n => format!("{n} {what}s"),
                    };
                    let mut text = many(*ships, "merchant");
                    if *guards > 0 {
                        text += &format!(", {}", many(*guards, "guard"));
                    }
                    small(ui, text);
                });
            });
        }
        if all.is_empty() {
            small(ui, "No sea route starts here.");
        } else if all.len() > 14 {
            small(ui, format!("And {} quieter ones", all.len() - 14));
        }
    }

    /// In the panel of a sea route: its danger, and warships that look after it.
    pub fn route_guard(&mut self, ui: &mut Ui, lane: u32) {
        let Some(l) = self.game.lane(lane) else {
            return;
        };
        if l.mode != Mode::Sea {
            return;
        }
        let (word, color) = danger_word(l.danger, self.game.content.rules.staff.risky);
        let middle = self.game.world.grid.pos[l.path[l.path.len() / 2] as usize];
        section(ui, "Safety");
        row(ui, "Danger", RichText::new(word).color(color)).on_hover_text(
            "Enemies near the route and merchants that were attacked make it dangerous. It \
             fades with time",
        );
        let guards: Vec<u32> = self
            .game
            .guards_of(lane)
            .filter(|u| u.owner == PLAYER)
            .map(|u| u.id)
            .collect();
        row(ui, "Warships with it", format!("{}", guards.len()));
        let g = &self.game;
        let free = |u: &&dl_sim::units::Unit| {
            let k = g.kind_of(u);
            u.owner == PLAYER
                && k.class == Class::Warship
                && !matches!(u.order, Order::Convoy(_))
                && u.training <= 0.0
        };
        let far = |u: &dl_sim::units::Unit| g.km_between(u.pos, middle);
        let near = g.units.iter().filter(free);
        let near = near.min_by(|a, b| far(a).total_cmp(&far(b)));
        let near = near.map(|u| (u.id, far(u)));
        ui.horizontal(|ui| {
            let hint = match near {
                Some((_, km)) => {
                    format!("It is {km:.0} km away, and then stays with the merchants")
                }
                None => "You have no free warship".into(),
            };
            let b = ui.add_enabled(
                near.is_some(),
                egui::Button::new("Send the nearest warship"),
            );
            if b.on_hover_text(&hint)
                .on_disabled_hover_text(&hint)
                .clicked()
                && let Some((id, _)) = near
            {
                self.send(Command::Order {
                    units: vec![id],
                    order: Order::Convoy(lane),
                    at: None,
                });
            }
            if !guards.is_empty() && ui.button("Select them").clicked() {
                self.pick_units(&guards, false);
            }
        });
    }
}

pub fn danger_word(danger: f32, risky: f32) -> (&'static str, Color32) {
    match danger {
        d if d >= 2.0 * risky => ("Very dangerous", BAD),
        d if d >= risky => ("Dangerous", WARN),
        d if d > 0.3 * risky => ("Enemies were seen", TEXT),
        _ => ("Safe", GOOD),
    }
}
