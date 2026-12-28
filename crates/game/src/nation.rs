//! The screen of the whole nation: running by itself with an aim, and taxes.

use crate::bar::{CHOSEN, segments};
use crate::hud::right;
use crate::play::Play;
use crate::spies::column;
use crate::style::*;
use dl_sim::autopilot::JOBS;
use dl_sim::game::{Command, PLAYER};
use dl_sim::taxes::{Base, Forecast, Load, Place};
use egui::{
    Area, Color32, Context, FontId, Id, Rect, RichText, Sense, Slider, Stroke, StrokeKind, Ui, vec2,
};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Autopilot,
    Taxes,
}

#[derive(Default)]
pub struct Office {
    pub open: bool,
    pub page: Page,
    /// A rate that is being tried out: which tax, and how high.
    draft: Option<(usize, f64)>,
    /// Places with their taxes, and the tick they were looked at.
    places: Option<(u64, Vec<Place>)>,
}

/// The things in `Policy.runs`, in its order.
const JOB_NAMES: [(&str, &str); JOBS] = [
    (
        "Taxes",
        "Every city finds the rate its people can bear. Company and sales tax follow what the \
         nation needs",
    ),
    (
        "Research",
        "Studies what serves the focus first, and gives units new equipment",
    ),
    (
        "Treaties",
        "Signs offers that others can be trusted with, and declines the rest",
    ),
    ("Companies", "Gives grants to the trades that need them"),
    ("Spies", "Networks and training for spies, by your means"),
];

const LEFT: f32 = 300.0;
const RIGHT: f32 = 330.0;

fn small(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).small().color(DIM));
}

/// What gets better and worse, one below the other.
pub fn effects(ui: &mut Ui, all: &[(String, bool)]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        for (text, good) in all {
            ui.label(
                RichText::new(text)
                    .size(12.0)
                    .color(if *good { GOOD } else { BAD }),
            );
        }
        if all.is_empty() {
            small(ui, "Hardly any difference");
        }
    });
}

impl Play {
    /// Whether a screen covers the map.
    pub fn screen_open(&self) -> bool {
        self.lab.open
            || self.desk.open
            || self.embassy.open
            || self.office.open
            || self.command.open
    }

    pub fn close_screens(&mut self) {
        self.lab.open = false;
        self.desk.open = false;
        self.embassy.open = false;
        self.office.open = false;
        self.command.open = false;
    }

    pub fn open_office(&mut self, open: bool) {
        self.close_screens();
        self.office.open = open;
        self.office.draft = None;
        self.office.places = None;
    }

    pub fn show_taxes(&mut self) {
        self.open_office(true);
        self.office.page = Page::Taxes;
    }

    pub fn office(&mut self, ctx: &Context) {
        let screen = ctx.content_rect();
        let area = Rect::from_min_max(screen.min + vec2(12.0, 70.0), screen.max - vec2(12.0, 12.0));
        let inside = area.size() - vec2(30.0, 24.0);
        Area::new(Id::unique("office"))
            .fixed_pos(area.min)
            .show(ctx, |ui| {
                frame().fill(PANEL).show(ui, |ui| {
                    ui.set_min_size(inside);
                    ui.set_max_size(inside);
                    ui.horizontal(|ui| {
                        let name = self.game.nations[PLAYER as usize].name.clone();
                        ui.label(RichText::new(name).font(FontId::new(17.0, bold())));
                        ui.add_space(12.0);
                        for (page, text) in [
                            (Page::Autopilot, "Autopilot"),
                            (Page::Taxes, "National taxes"),
                        ] {
                            ui.selectable_value(&mut self.office.page, page, text);
                        }
                        right(ui, |ui| {
                            if ui.button("Close").on_hover_text("Y or Esc").clicked() {
                                self.office.open = false;
                            }
                        });
                    });
                    ui.separator();
                    let size = vec2(inside.x, ui.available_height());
                    match self.office.page {
                        Page::Autopilot => self.autopilot_page(ui, size),
                        Page::Taxes => self.tax_page(ui, size),
                    }
                });
            });
    }

    fn autopilot_page(&mut self, ui: &mut Ui, size: egui::Vec2) {
        let old = self.game.nations[PLAYER as usize].policy;
        let mut policy = old;
        let middle = size.x - LEFT - RIGHT - 58.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            column(ui, "autopilot", vec2(LEFT, size.y), |ui| {
                section(ui, "Autopilot");
                let on = policy.autopilot();
                let text = match on {
                    true => {
                        "The nation runs itself by your focus. Step in whenever you like: what you \
                             order yourself is left alone."
                    }
                    false => {
                        "Switch it on and the nation runs itself by the focus you pick: it builds, \
                              settles, raises units, studies and trades."
                    }
                };
                ui.label(RichText::new(text).color(DIM));
                ui.add_space(4.0);
                let text = if on { "Switch it off" } else { "Switch it on" };
                if primary(ui, text, vec2(ui.available_width(), 32.0)).clicked() {
                    policy = policy.with_autopilot(!on);
                }
                section(ui, "What it decides");
                ui.checkbox(&mut policy.on, "Building")
                    .on_hover_text("Buildings, roads, land and planned units, by the priorities");
                ui.checkbox(&mut policy.cities, "New villages")
                    .on_hover_text("Settles good places on your land");
                ui.checkbox(&mut policy.staff, "Forces")
                    .on_hover_text("Patrols, escorts and guards. In a war, some of them attack");
                for (i, (name, hint)) in JOB_NAMES.iter().enumerate() {
                    ui.checkbox(&mut policy.runs[i], *name).on_hover_text(*hint);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    small(ui, "Keeps for you");
                    let drag = egui::DragValue::new(&mut policy.reserve).speed(25.0);
                    ui.add(drag.range(0.0..=1e6).custom_formatter(|v, _| money(v)))
                        .on_hover_text("Money it leaves in the treasury");
                });
                section(ui, "Priorities");
                for (area, name) in ["Economy", "Industry", "Land", "Military safety"]
                    .iter()
                    .enumerate()
                {
                    ui.horizontal(|ui| {
                        label(ui, 104.0, name);
                        ui.spacing_mut().slider_width = 118.0;
                        let slider = Slider::new(&mut policy.weights[area], 0.0..=1.0);
                        ui.add(slider.show_value(false));
                        let share = policy.share(area) * 100.0;
                        ui.label(RichText::new(format!("{share:.0}%")).monospace());
                    });
                }
                small(ui, "Picking a focus sets these. Change them as you like.");
            });
            ui.separator();
            column(ui, "aims", vec2(middle, size.y), |ui| {
                section(ui, "Focus of the nation");
                let aims = self.game.content.rules.aim.clone();
                let wide = (ui.available_width() - 10.0) / 2.0;
                for (row, pair) in aims.chunks(2).enumerate() {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        for (i, aim) in pair.iter().enumerate() {
                            let i = row * 2 + i;
                            if self.aim_card(ui, wide, aim, old.aim == i) {
                                policy.aim = i;
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
            });
            ui.separator();
            column(ui, "decided", vec2(RIGHT, size.y), |ui| self.decided(ui));
        });
        if policy != old {
            self.send(Command::SetPolicy { policy });
        }
    }

    fn aim_card(
        &self,
        ui: &mut Ui,
        width: f32,
        aim: &dl_sim::autopilot::Aim,
        chosen: bool,
    ) -> bool {
        let (rect, r) = ui.allocate_exact_size(vec2(width, 92.0), Sense::click());
        let fill = match (chosen, r.hovered()) {
            (true, _) => CHOSEN,
            (_, true) => RAISED,
            _ => BACK,
        };
        let edge = Stroke::new(1.0, if chosen { ACCENT } else { EDGE });
        ui.painter().rect(rect, 3.0, fill, edge, StrokeKind::Inside);
        let inner = rect.shrink2(vec2(12.0, 9.0));
        let down = egui::Layout::top_down(egui::Align::Min);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(down));
        let ui = &mut ui;
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.label(RichText::new(&aim.name).size(14.0).color(Color32::WHITE));
        ui.label(RichText::new(&aim.about).size(12.0).color(DIM));
        // Its priorities as one bar.
        let y = inner.bottom() - 22.0;
        let sum: f64 = aim.weights.iter().sum();
        let mut x = inner.left();
        for (w, (name, color)) in aim.weights.iter().zip([
            ("Economy", GOOD),
            ("Industry", WARN),
            ("Land", ACCENT),
            ("Safety", BAD),
        ]) {
            let wide = inner.width() * (w / sum) as f32;
            let part = Rect::from_min_size(egui::pos2(x, y), vec2(wide - 2.0, 5.0));
            ui.painter()
                .rect_filled(part, 1.0, color.gamma_multiply(0.8));
            line(ui, part.min + vec2(0.0, 8.0), wide - 4.0, name, 10.5, DIM);
            x += wide;
        }
        r.clicked()
    }

    /// What was decided without the player, and what comes next.
    fn decided(&mut self, ui: &mut Ui) {
        let agenda = self.game.nations[PLAYER as usize].agenda.clone();
        section(ui, "Coming next");
        let next: Vec<&(String, f64)> = agenda.next.iter().flatten().collect();
        for (text, cost) in &next {
            ui.horizontal(|ui| {
                let width = ui.available_width() - 70.0;
                let (rect, r) = ui.allocate_exact_size(vec2(width, 16.0), Sense::hover());
                line(ui, rect.min, width, text, 12.5, TEXT);
                r.on_hover_text(text);
                right(ui, |ui| {
                    ui.label(RichText::new(money(*cost)).monospace().color(DIM))
                });
            });
        }
        if next.is_empty() {
            small(ui, "Nothing is waiting for money.");
        }
        let count = self.game.nations[PLAYER as usize].queue.len();
        if ui.button(format!("See {count} plans on the map")).clicked() {
            self.office.open = false;
            self.open_plans();
        }
        section(ui, "Decided lately");
        for note in agenda.log.iter().rev() {
            let day = crate::hud::date(self.game.start_year, note.day);
            let day = day.split(',').next().unwrap_or("").to_owned();
            ui.horizontal_top(|ui| {
                label(ui, 50.0, &day);
                ui.add(egui::Label::new(RichText::new(&note.text).size(12.5)).wrap());
            });
        }
        if agenda.log.is_empty() {
            small(
                ui,
                "What the nation decides by itself is written down here.",
            );
        }
    }

    fn tax_page(&mut self, ui: &mut Ui, size: egui::Vec2) {
        let right_side = 380.0;
        let left = 400.0;
        let middle = size.x - left - right_side - 58.0;
        let draft = self.office.draft;
        let now = self.game.tax_forecast(PLAYER, None);
        let new = draft.map(|d| self.game.tax_forecast(PLAYER, Some(d)));
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            column(ui, "levies", vec2(left, size.y), |ui| {
                section(ui, "Taxes of the nation");
                let levies = self.game.content.rules.levy.clone();
                for (i, l) in levies.iter().enumerate() {
                    self.levy(ui, i, l, &now);
                }
            });
            ui.separator();
            column(ui, "forecast", vec2(middle, size.y), |ui| {
                self.forecast(ui, &now, new.as_ref())
            });
            ui.separator();
            column(ui, "places", vec2(right_side, size.y), |ui| {
                self.tax_places(ui)
            });
        });
    }

    fn levy(&mut self, ui: &mut Ui, i: usize, l: &dl_sim::taxes::Levy, now: &Forecast) {
        let rate = self.game.levy_rate(PLAYER, i);
        let mut value = match self.office.draft {
            Some((j, v)) if j == i => v,
            _ => rate,
        } * 100.0;
        let step = if l.most <= 0.15 { 0.5 } else { 1.0 };
        value = (value / step).round() * step;
        let was = value;
        let income = self.game.levy_income(PLAYER, i);
        ui.horizontal(|ui| {
            ui.label(RichText::new(&l.name).size(14.0).color(Color32::WHITE))
                .on_hover_text(&l.about);
            right(ui, |ui| {
                ui.label(gain(income).monospace())
                    .on_hover_text("What it brings a month as things are")
            });
        });
        ui.label(RichText::new(&l.about).size(11.5).color(DIM));
        let one_rate = self.game.nations[PLAYER as usize].one_rate;
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = 220.0;
            let most = l.most * 100.0;
            let decimals = (step < 1.0) as usize;
            let slider = Slider::new(&mut value, 0.0..=most)
                .step_by(step)
                .fixed_decimals(decimals)
                .suffix("%");
            ui.add(slider);
            if (value - was).abs() > step / 2.0 {
                let v = value / 100.0;
                self.office.draft = ((v - rate).abs() * 100.0 > step / 2.0).then_some((i, v));
            }
        });
        if l.on == Base::Wages {
            let all = [
                (
                    false,
                    "Each city its own",
                    GOOD,
                    "Every city finds the rate its people can bear",
                ),
                (
                    true,
                    "One rate for all",
                    ACCENT,
                    "All cities pay the rate above, times their share on the right",
                ),
            ];
            if let Some(v) = segments(ui, "Who sets it", Some(one_rate), &all) {
                if v {
                    self.send(Command::SetLevy { levy: i, rate });
                } else {
                    self.send(Command::SetOneRate { on: false });
                }
                self.office.places = None;
            }
        }
        if let Some((_, v)) = self.office.draft.filter(|d| d.0 == i) {
            let new = self.game.tax_forecast(PLAYER, Some((i, v)));
            effects(ui, &new.against(now));
            ui.horizontal(|ui| {
                if primary(ui, "Set this rate", vec2(130.0, 26.0)).clicked() {
                    self.send(Command::SetLevy { levy: i, rate: v });
                    self.office.draft = None;
                    self.office.places = None;
                    let taxes = dl_sim::autopilot::TAXES;
                    let mut policy = self.game.nations[PLAYER as usize].policy;
                    // Otherwise it would be changed back next month.
                    if policy.runs[taxes] && l.on != Base::Visitors {
                        policy.runs[taxes] = false;
                        self.send(Command::SetPolicy { policy });
                    }
                }
                if ui.button("Leave it").clicked() {
                    self.office.draft = None;
                }
            });
        }
        ui.separator();
    }

    fn forecast(&mut self, ui: &mut Ui, now: &Forecast, new: Option<&Forecast>) {
        section(ui, "What it comes to");
        let text = match new {
            Some(_) => "Where the nation ends up with the new rate, against leaving things alone.",
            None => {
                "Where the nation is heading. Move a tax on the left to see what it would change."
            }
        };
        ui.label(RichText::new(text).color(DIM));
        ui.add_space(6.0);
        let n = new.unwrap_or(now);
        let line =
            |ui: &mut Ui, name: &str, hint: &str, old: String, new: String, good: Option<bool>| {
                ui.horizontal(|ui| {
                    label(ui, 176.0, name);
                    right(ui, |ui| {
                        let color = match good {
                            Some(true) => GOOD,
                            Some(false) => BAD,
                            None => TEXT,
                        };
                        ui.label(RichText::new(new).monospace().color(color));
                        if good.is_some() {
                            small(ui, format!("was {old}"));
                        }
                    });
                })
                .response
                .on_hover_text(hint);
            };
        let better = |a: f64, b: f64, least: f64| ((b - a).abs() >= least).then_some(b > a);
        let share = |v: f64| format!("{:.0}%", v * 100.0);
        line(
            ui,
            "Cities bring",
            "Taxes and state works, without the costs of the cities. A month",
            money(now.income),
            money(n.income),
            better(now.income, n.income, 1.0),
        );
        for (name, hint, a, b) in [
            (
                "Happiness",
                "Unhappy people leave, and turn to crime",
                now.mood,
                n.mood,
            ),
            (
                "Wealth",
                "What people can buy, against usual. Wealthy people pay more of every tax, and found companies",
                now.wealth,
                n.wealth,
            ),
            (
                "People with work",
                "More work makes people wealthy",
                now.work,
                n.work,
            ),
            (
                "Companies ready to build",
                "How often a company with money puts it into something new",
                now.eager,
                n.eager,
            ),
        ] {
            line(ui, name, hint, share(a), share(b), better(a, b, 0.005));
        }
        line(
            ui,
            "Crime",
            "Crime takes a part of taxes and trade",
            share(now.crime),
            share(n.crime),
            better(n.crime, now.crime, 0.005),
        );
        let year = |v: f64| format!("{:+.1}% a year", v * 1200.0);
        line(
            ui,
            "Growth",
            "How fast the cities grow",
            year(now.growth),
            year(n.growth),
            better(now.growth, n.growth, 1e-4),
        );
        section(ui, "Why");
        for (name, text) in [
            (
                "Rich people pay more",
                "Wealth comes from work, goods, roads, visitors and companies. A lower tax can bring more after a few years.",
            ),
            (
                "Companies grow the base",
                "They give work and shops, which makes people wealthier, which brings more companies.",
            ),
            (
                "Unhappy cities cost twice",
                "Crime takes a part of every tax, and people move away.",
            ),
        ] {
            ui.label(RichText::new(name).color(Color32::WHITE));
            ui.label(RichText::new(text).size(12.0).color(DIM));
            ui.add_space(3.0);
        }
        let (people, power) = self.game.wealth(PLAYER);
        let have = self
            .game
            .firms
            .iter()
            .filter(|f| f.nation == PLAYER)
            .count();
        let room = self.game.firm_room(PLAYER);
        section(ui, "Companies");
        row(ui, "You have", format!("{have}"));
        row(ui, "Room for", format!("{room}")).on_hover_text(format!(
            "{} people with {:.0}% of the usual wealth. Both make room for more",
            self::people(people),
            power * 100.0
        ));
    }

    fn tax_places(&mut self, ui: &mut Ui) {
        section(ui, "Where to change them");
        let text = "Each city pays a share of the national rates. Give relief where people are \
                    unhappy, and ask more where they can bear it.";
        ui.label(RichText::new(text).color(DIM));
        ui.add_space(4.0);
        let tick = self.game.tick;
        let fresh = |p: &(u64, Vec<Place>)| p.0 / 24 == tick / 24;
        if !self.office.places.as_ref().is_some_and(fresh) {
            self.office.places = Some((tick, self.game.tax_places(PLAYER)));
        }
        let Some((_, places)) = self.office.places.take() else {
            return;
        };
        let mut order = None;
        for p in &places {
            let Some(c) = self.game.cities.get(p.city as usize) else {
                continue;
            };
            let (word, color) = match p.load {
                Load::Heavy => ("Needs relief", BAD),
                Load::Room => ("Can pay more", GOOD),
                Load::Fine => ("About right", DIM),
            };
            let (cell, mut local) = (c.cell, (c.local * 100.0).round());
            let was = local;
            let (tax, mood) = (c.tax, c.happiness);
            let name = c.name.clone();
            ui.horizontal(|ui| {
                if ui.link(&name).on_hover_text("Show it on the map").clicked() {
                    self.office.open = false;
                    self.selected = Some(crate::play::Select::City(p.city));
                    self.go_to(cell, 12.0);
                }
                ui.label(RichText::new(word).size(11.5).color(color));
                right(ui, |ui| {
                    let most = self.game.content.rules.taxes.most_local * 100.0;
                    let drag = egui::DragValue::new(&mut local).speed(1.0).suffix("%");
                    ui.add(drag.range(0.0..=most))
                        .on_hover_text("Its share of the national rates");
                });
            });
            if local != was {
                order = Some((p.city, local / 100.0));
            }
            small(
                ui,
                format!(
                    "Pays {:.0}% on wages, happiness {:.0}%",
                    tax * 100.0,
                    mood * 100.0
                ),
            );
            if p.load != Load::Fine {
                ui.horizontal(|ui| {
                    let text = match p.load {
                        Load::Heavy => format!("Lower to {:.0}%", p.local * 100.0),
                        _ => format!("Raise to {:.0}%", p.local * 100.0),
                    };
                    if ui.button(text).clicked() {
                        order = Some((p.city, p.local));
                    }
                    ui.vertical(|ui| effects(ui, &p.change));
                });
            }
            ui.separator();
        }
        if places.is_empty() {
            small(ui, "You have no cities yet.");
        }
        match order {
            Some((city, local)) => {
                self.send(Command::SetLocalTax { city, local });
            }
            None => self.office.places = Some((tick, places)),
        }
    }
}
