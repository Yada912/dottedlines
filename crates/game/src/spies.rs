//! The screen for spies: networks in other nations, operations and the agency.

use crate::bar::CHOSEN;
use crate::hud::right;
use crate::play::Play;
use crate::style::*;
use dl_sim::game::{Command, PLAYER};
use dl_sim::spies::{Aim, At, Mark};
use egui::{
    Area, Button, Color32, ComboBox, Context, FontId, Id, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, Vec2, vec2,
};

#[derive(Default)]
pub struct Desk {
    pub open: bool,
    nation: Option<u8>,
    /// What the next operation is aimed at.
    pub mark: Mark,
}

/// How a level of trust is called.
pub fn feeling(trust: f64) -> (&'static str, Color32) {
    match trust {
        t if t <= -45.0 => ("Hostile", BAD),
        t if t <= -15.0 => ("Suspicious", WARN),
        t if t < 15.0 => ("Neutral", DIM),
        t if t < 45.0 => ("Friendly", GOOD),
        _ => ("Close", GOOD),
    }
}

const FUNDING: [&str; 4] = ["None", "Low", "Medium", "High"];

impl Play {
    pub fn open_desk(&mut self, open: bool) {
        self.desk.open = open;
        if open {
            self.lab.open = false;
            self.embassy.open = false;
        }
    }

    pub fn show_desk(&mut self, nation: u8) {
        self.open_desk(true);
        self.desk.nation = Some(nation);
        self.desk.mark = Mark::default();
    }

    pub fn desk(&mut self, ctx: &Context) {
        let screen = ctx.content_rect();
        let area = Rect::from_min_max(screen.min + vec2(12.0, 70.0), screen.max - vec2(12.0, 12.0));
        let inside = area.size() - vec2(30.0, 24.0);
        let nations = &self.game.nations;
        let there = |n: &u8| {
            let n = nations.get(*n as usize);
            n.is_some_and(|n| n.started && !n.fallen)
        };
        let others: Vec<u8> = (1..nations.len() as u8).filter(there).collect();
        if self.desk.nation.is_none_or(|n| !others.contains(&n)) {
            self.desk.nation = others.first().copied();
            self.desk.mark = Mark::default();
        }
        Area::new(Id::unique("desk"))
            .fixed_pos(area.min)
            .show(ctx, |ui| {
                frame().fill(PANEL).show(ui, |ui| {
                    ui.set_min_size(inside);
                    ui.set_max_size(inside);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Spies").font(FontId::new(17.0, bold())));
                        right(ui, |ui| {
                            if ui.button("Close").on_hover_text("I or Esc").clicked() {
                                self.desk.open = false;
                            }
                        });
                    });
                    ui.separator();
                    let height = ui.available_height();
                    let middle = inside.x - 230.0 - 290.0 - 86.0;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        column(ui, "nations", vec2(230.0, height), |ui| {
                            self.spied_on(ui, &others);
                        });
                        ui.separator();
                        column(ui, "operations", vec2(middle, height), |ui| {
                            if let Some(on) = self.desk.nation {
                                self.network(ui, on);
                                self.operations(ui, on);
                            } else {
                                let text = "There is no other nation yet.";
                                ui.label(RichText::new(text).color(DIM));
                            }
                        });
                        ui.separator();
                        column(ui, "agency", vec2(290.0, height), |ui| {
                            self.agency_facts(ui);
                            self.under_way(ui);
                        });
                    });
                });
            });
    }

    fn spied_on(&mut self, ui: &mut Ui, others: &[u8]) {
        section(ui, "Nations");
        for &on in others {
            let n = &self.game.nations[on as usize];
            let depth = self.game.agency(PLAYER).network(on).depth;
            let chosen = self.desk.nation == Some(on);
            let size = vec2(ui.available_width(), 46.0);
            let (rect, r) = ui.allocate_exact_size(size, Sense::click());
            let fill = match (chosen, r.hovered()) {
                (true, _) => CHOSEN,
                (_, true) => RAISED,
                _ => PANEL,
            };
            let edge = Stroke::new(1.0, if chosen { ACCENT } else { EDGE });
            let p = ui.painter();
            p.rect(rect, 2.0, fill, edge, StrokeKind::Inside);
            let dot = Rect::from_min_size(rect.min + vec2(9.0, 10.0), Vec2::splat(9.0));
            p.rect_filled(dot, 1.0, rgb(n.color));
            let at = rect.min + vec2(25.0, 6.0);
            line(ui, at, size.x - 32.0, &n.name, 13.0, TEXT);
            let (word, color) = match self.game.at_war(PLAYER, on) {
                true => ("At war", BAD),
                false => feeling(self.game.trust(on, PLAYER)),
            };
            line(ui, at + vec2(0.0, 18.0), 80.0, word, 11.0, color);
            if depth > 0.0 {
                let low = rect.min + vec2(110.0, 31.0);
                let bar = Rect::from_min_size(low, vec2(size.x - 120.0, 4.0));
                let mut full = bar;
                full.set_width(bar.width() * depth as f32);
                ui.painter().rect_filled(bar, 1.0, BACK);
                ui.painter().rect_filled(full, 1.0, ACCENT);
            }
            if r.clicked() {
                self.desk.nation = Some(on);
                self.desk.mark = Mark::default();
            }
            ui.add_space(2.0);
        }
    }

    fn network(&mut self, ui: &mut Ui, on: u8) {
        let n = self.game.nations[on as usize].clone();
        let net = self.game.agency(PLAYER).network(on);
        ui.horizontal(|ui| {
            title(ui, &n.name);
            right(ui, |ui| {
                if ui.button("Show on the map").clicked() {
                    self.desk.open = false;
                    let cell = self.game.seat(on);
                    self.go_to(cell, 10.0);
                }
            });
        });
        let trust = self.game.trust(on, PLAYER);
        let (word, color) = feeling(trust);
        let text = RichText::new(format!("{word}, {trust:+.0}")).color(color);
        row(ui, "What they think of you", text)
            .on_hover_text("Trade raises it. Caught spies and wars lower it, and it heals slowly");
        let hint = "Deeper networks allow more operations and make them safer";
        meter(ui, "Network", net.depth, ACCENT, hint);
        let each = self.game.content.rules.spies.network_cost;
        ui.horizontal(|ui| {
            label(ui, 82.0, "Money");
            for (i, name) in FUNDING.iter().enumerate() {
                let hint = match i {
                    0 => "The network falls apart slowly".into(),
                    3 => format!("{} a month", money(each * 3.0)),
                    i => format!(
                        "{} a month, for a network up to {}%",
                        money(each * i as f64),
                        if i == 1 { 45 } else { 75 }
                    ),
                };
                let on_now = net.funding as usize == i;
                if ui
                    .selectable_label(on_now, *name)
                    .on_hover_text(hint)
                    .clicked()
                {
                    self.send(Command::FundNetwork {
                        nation: on,
                        funding: i as u8,
                    });
                }
            }
        });
        if net.reveal > 0.0 {
            let text = format!("You see all their units for {:.0} more days", net.reveal);
            ui.label(RichText::new(text).color(GOOD));
        }
    }

    /// Chooses the city and the structure for operations that need one.
    fn aim_at(&mut self, ui: &mut Ui, on: u8) {
        let cities: Vec<(u32, String, f64)> = (0..self.game.cities.len() as u32)
            .map(|i| (i, &self.game.cities[i as usize]))
            .filter(|(_, c)| c.owner == on)
            .map(|(i, c)| (i, c.name.clone(), c.population))
            .collect();
        let valid = |c: &u32| cities.iter().any(|x| x.0 == *c);
        if self.desk.mark.city.filter(valid).is_none() {
            let big = cities.iter().max_by(|a, b| a.2.total_cmp(&b.2));
            self.desk.mark = Mark {
                city: big.map(|c| c.0),
                tech: self.desk.mark.tech,
                structure: None,
            };
        }
        let Some(city) = self.desk.mark.city else {
            return;
        };
        let content = &self.game.content;
        let c = &self.game.cities[city as usize];
        // The settlement itself can't be broken.
        let structures: Vec<(u32, String)> = (c.buildings.iter())
            .filter(|b| b.size > 0 && content.buildings[b.kind].housing <= 0.0)
            .map(|b| (b.id, content.buildings[b.kind].name.clone()))
            .collect();
        let known = |id: &u32| structures.iter().any(|s| s.0 == *id);
        if self.desk.mark.structure.filter(known).is_none() {
            self.desk.mark.structure = structures.first().map(|s| s.0);
        }
        let techs = self.game.stealable(PLAYER, on);
        self.desk.mark.tech = self.desk.mark.tech.filter(|t| techs.contains(t));
        let tech_name = |t: usize| content.techs[t].name.clone();
        section(ui, "Targets");
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("City").color(DIM));
            let name = c.name.clone();
            ComboBox::from_id_salt("spy city")
                .selected_text(name)
                .width(140.0)
                .show_ui(ui, |ui| {
                    for (i, name, _) in &cities {
                        ui.selectable_value(&mut self.desk.mark.city, Some(*i), name);
                    }
                });
            ui.label(RichText::new("Structure").color(DIM));
            let at = structures
                .iter()
                .find(|s| Some(s.0) == self.desk.mark.structure);
            ComboBox::from_id_salt("spy structure")
                .selected_text(at.map_or("None", |s| s.1.as_str()))
                .width(130.0)
                .show_ui(ui, |ui| {
                    for (id, name) in &structures {
                        ui.selectable_value(&mut self.desk.mark.structure, Some(*id), name);
                    }
                });
            ui.label(RichText::new("Technology").color(DIM));
            let text = match self.desk.mark.tech {
                Some(t) => tech_name(t),
                None if techs.is_empty() => "Nothing new".into(),
                None => "The newest".into(),
            };
            ComboBox::from_id_salt("spy tech")
                .selected_text(text)
                .width(170.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.desk.mark.tech, None, "The newest");
                    for t in techs {
                        ui.selectable_value(&mut self.desk.mark.tech, Some(t), tech_name(t));
                    }
                });
        });
    }

    /// The part of the chosen target that an operation needs.
    fn mark_for(&self, kind: usize) -> Mark {
        let (all, k) = (self.desk.mark, &self.game.content.operations[kind]);
        Mark {
            city: all.city.filter(|_| k.at == At::City),
            structure: all.structure.filter(|_| k.at == At::Structure),
            tech: all.tech.filter(|_| k.tech),
        }
    }

    fn operations(&mut self, ui: &mut Ui, on: u8) {
        self.aim_at(ui, on);
        for (group, name) in [(Aim::Steal, "Espionage"), (Aim::Sabotage, "Sabotage")] {
            section(ui, name);
            let kinds: Vec<usize> = (0..self.game.content.operations.len())
                .filter(|&k| self.game.content.operations[k].group == group)
                .collect();
            let gap = 8.0;
            // The button in a card takes a gap of its own.
            let wide = (ui.available_width() - gap * 3.0) / 2.0;
            for pair in kinds.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for &kind in pair {
                        self.operation_card(ui, on, kind, wide);
                    }
                });
                ui.add_space(3.0);
            }
        }
    }

    fn operation_card(&mut self, ui: &mut Ui, on: u8, kind: usize, wide: f32) {
        let k = self.game.content.operations[kind].clone();
        let mark = self.mark_for(kind);
        let why = self.game.can_operate(PLAYER, kind, on, mark).err();
        let (chance, caught) = self.game.odds(PLAYER, kind, on, mark);
        let (rect, _) = ui.allocate_exact_size(vec2(wide, 92.0), Sense::hover());
        let p = ui.painter();
        p.rect(rect, 2.0, BACK, Stroke::new(1.0, EDGE), StrokeKind::Inside);
        let at = rect.min + vec2(10.0, 7.0);
        let color = if why.is_none() { TEXT } else { DIM };
        let room = wide - 20.0;
        line(ui, at, room, &k.name, 13.5, color);
        line(ui, at + vec2(0.0, 19.0), room, &k.about, 11.0, DIM);
        let facts = format!("{}, {:.0} days", money(k.cost), k.days);
        line(ui, at + vec2(0.0, 38.0), 120.0, &facts, 11.5, TEXT);
        let text = format!("{:.0}% success", chance * 100.0);
        let good = if chance >= 0.5 { GOOD } else { WARN };
        line(ui, at + vec2(130.0, 38.0), 90.0, &text, 11.5, good);
        let text = format!("{:.0}% caught", caught * 100.0);
        let bad = if caught >= 0.3 { BAD } else { WARN };
        line(ui, at + vec2(225.0, 38.0), room - 225.0, &text, 11.5, bad);
        let low = Rect::from_min_size(at + vec2(0.0, 56.0), vec2(64.0, 22.0));
        let b = Button::new(RichText::new("Start").size(12.0));
        let r = ui.add_enabled_ui(why.is_none(), |ui| ui.put(low, b)).inner;
        if let Some(why) = &why {
            let at = low.right_top() + vec2(10.0, 4.0);
            line(ui, at, room - 76.0, why, 11.0, WARN);
        } else if !self.game.at_war(PLAYER, on) {
            let after = self.game.trust(on, PLAYER) - k.anger;
            let text = match after <= self.game.content.rules.spies.war_below {
                true => "If caught, they may go to war".to_string(),
                false => format!("If caught, their trust falls by {:.0}", k.anger),
            };
            line(
                ui,
                low.right_top() + vec2(10.0, 4.0),
                room - 76.0,
                &text,
                11.0,
                DIM,
            );
        }
        if r.clicked() {
            self.send(Command::Operate {
                kind,
                nation: on,
                mark,
            });
        }
    }

    fn agency_facts(&mut self, ui: &mut Ui) {
        section(ui, "Your agency");
        let most = self.game.content.rules.spies.levels;
        let a = self.game.agency(PLAYER).clone();
        let have = self.game.nations[PLAYER as usize].money;
        for (guard, name, level, about) in [
            (
                false,
                "Agency",
                a.skill,
                "Better chances abroad, and more at once",
            ),
            (
                true,
                "Guard",
                a.guard,
                "Stops and catches spies from other nations",
            ),
        ] {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                label(ui, 60.0, name);
                for i in 0..most {
                    let (r, _) = ui.allocate_exact_size(vec2(16.0, 8.0), Sense::hover());
                    let color = if i < level { ACCENT } else { RAISED };
                    ui.painter().rect_filled(r, 1.0, color);
                }
                right(ui, |ui| {
                    match (a.training, self.game.agency_cost(PLAYER, guard)) {
                        (Some((g, done)), Some((_, days))) if g == guard => {
                            let text = format!("{:.0} days", (days - done).max(1.0));
                            ui.label(RichText::new(text).color(WARN));
                        }
                        (busy, Some((cost, days))) => {
                            let ok = busy.is_none() && have >= cost;
                            let b = Button::new(format!("Train {}", money(cost)));
                            let hint = format!("Takes {days:.0} days, one at a time");
                            let r = ui.add_enabled(ok, b).on_hover_text(&hint);
                            if r.on_disabled_hover_text(hint).clicked() {
                                self.send(Command::TrainAgency { guard });
                            }
                        }
                        (_, None) => {
                            ui.label(RichText::new("Full").color(DIM));
                        }
                    }
                });
            });
            ui.label(RichText::new(about).small().color(DIM));
            ui.add_space(4.0);
        }
        let month = self.game.nations[PLAYER as usize].this_month.spies;
        row(ui, "Spent this month", money(-month));
    }

    fn under_way(&mut self, ui: &mut Ui) {
        let a = self.game.agency(PLAYER).clone();
        let room = self.game.operations_at_once(PLAYER);
        section(ui, &format!("Under way, {} of {room}", a.operations.len()));
        if a.operations.is_empty() {
            let text = match a.networks.iter().any(|n| n.depth > 0.0) {
                true => "Nothing. Start an operation in the middle.",
                false => "Pay for a network first. Operations open up as it gets deeper.",
            };
            ui.label(RichText::new(text).color(DIM));
        }
        for o in &a.operations {
            let k = self.game.content.operations[o.kind].clone();
            ui.horizontal(|ui| {
                ui.label(&k.name);
                right(ui, |ui| {
                    let x = Button::new(RichText::new("x").size(10.0)).frame(false);
                    if ui.add(x).on_hover_text("Call it off").clicked() {
                        self.send(Command::CallOff { id: o.id });
                    }
                    let text = format!("{:.0} days", (k.days - o.done).max(1.0));
                    ui.label(RichText::new(text).small().color(DIM));
                });
            });
            let place = match (o.mark.city, o.mark.structure) {
                (Some(c), _) => self.game.cities.get(c as usize).map(|c| c.name.clone()),
                (_, Some(id)) => self.game.cities.iter().find_map(|c| {
                    let b = c.buildings.iter().find(|b| b.id == id)?;
                    let kind = &self.game.content.buildings[b.kind].name;
                    Some(format!("{kind} of {}", c.name))
                }),
                _ => None,
            };
            let place = place.unwrap_or(self.game.nations[o.against as usize].name.clone());
            ui.label(RichText::new(place).small().color(DIM));
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
            let mut full = r;
            full.set_width(r.width() * (o.done / k.days) as f32);
            ui.painter().rect_filled(r, 0.0, BACK);
            ui.painter().rect_filled(full, 0.0, WARN);
            ui.add_space(4.0);
        }
    }
}

/// A column that scrolls by itself.
pub fn column(ui: &mut Ui, id: &str, size: Vec2, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui(size, |ui| {
        ui.vertical(|ui| {
            ui.set_width(size.x);
            ScrollArea::vertical()
                .id_salt(id)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(size.x - 12.0);
                    ui.spacing_mut().item_spacing.x = 8.0;
                    add(ui);
                });
        });
    });
}
