//! The Government tab of the bottom bar, and the defence of provinces.

use crate::bar::segments;
use crate::play::Play;
use crate::style::*;
use dl_sim::game::{Command, PLAYER};
use dl_sim::policy::{AREAS, Defence, Policy, Post, SAFETY};
use egui::{Color32, Rect, RichText, Sense, Slider, Ui, vec2};

const NAMES: [(&str, &str); AREAS] = [
    (
        "Economy",
        "Ports, airports, larger towns and better roads between cities",
    ),
    (
        "Industry",
        "Mines, rigs, factories and research centres. New land with deposits comes first",
    ),
    (
        "Land",
        "New villages and more land for the provinces you have",
    ),
    (
        "Military safety",
        "Bases and units. New land along foreign borders comes first",
    ),
];

/// What a new game starts with.
pub fn first_policy() -> Policy {
    Policy {
        on: true,
        defence: Defence::usual(),
        staff: true,
        ..Policy::default()
    }
}

fn small(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).small().color(DIM));
}

fn gap(ui: &mut Ui) {
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(6.0);
}

impl Play {
    /// Four priorities, what they lead to, and how free the government is.
    pub fn government_cards(&mut self, ui: &mut Ui) {
        let n = &self.game.nations[PLAYER as usize];
        let old = n.policy;
        let agenda = n.agenda.clone();
        let mut policy = old;
        let limit = self.game.army_limit(PLAYER);
        let army = self.game.army_share(PLAYER);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(176.0);
                let all = [
                    (true, "On", GOOD, "Builds and expands by your priorities"),
                    (false, "Off", DIM, "Only you decide"),
                ];
                if let Some(v) = segments(ui, "Runs the nation", Some(policy.on), &all) {
                    policy.on = v;
                }
                ui.checkbox(&mut policy.cities, "Founds villages")
                    .on_hover_text("Settles good places on your land by itself");
                ui.horizontal(|ui| {
                    small(ui, "Keeps");
                    let drag = egui::DragValue::new(&mut policy.reserve).speed(25.0);
                    ui.add(drag.range(0.0..=1e6).custom_formatter(|v, _| money(v)))
                        .on_hover_text("Money it leaves in the treasury for you");
                });
            });
            let spent: f64 = agenda.spent.iter().sum();
            for (area, (name, hint)) in NAMES.iter().enumerate() {
                gap(ui);
                ui.vertical(|ui| {
                    ui.set_width(178.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(*name).color(Color32::WHITE))
                            .on_hover_text(*hint);
                        crate::hud::right(ui, |ui| {
                            let share = policy.share(area) * 100.0;
                            ui.label(RichText::new(format!("{share:.0}%")).monospace())
                                .on_hover_text("Its share of what the government spends");
                        });
                    });
                    ui.spacing_mut().slider_width = 172.0;
                    let slider = Slider::new(&mut policy.weights[area], 0.0..=1.0);
                    ui.add(slider.show_value(false)).on_hover_text(*hint);
                    // What it got lately, against what it should get.
                    let (rect, r) = ui.allocate_exact_size(vec2(172.0, 5.0), Sense::hover());
                    ui.painter().rect_filled(rect, 1.0, BACK);
                    let got = agenda.spent[area] / spent.max(1.0);
                    let size = vec2(rect.width() * got as f32, rect.height());
                    let full = Rect::from_min_size(rect.min, size);
                    ui.painter().rect_filled(full, 1.0, ACCENT);
                    r.on_hover_text(format!(
                        "{} spent on it lately, {:.0}% of all",
                        money(agenda.spent[area]),
                        got * 100.0
                    ));
                    let (text, cost) = match &agenda.next[area] {
                        _ if !old.on => (String::new(), None),
                        _ if policy.weights[area] <= 0.0 => ("Gets nothing".into(), None),
                        Some((text, cost)) => (text.clone(), Some(*cost)),
                        None if area == SAFETY && army > limit => {
                            (format!("Forces cost {:.0}% of income", army * 100.0), None)
                        }
                        None => ("Nothing it needs now".into(), None),
                    };
                    let (rect, r) = ui.allocate_exact_size(vec2(172.0, 28.0), Sense::hover());
                    line(ui, rect.min, 172.0, &text, 11.5, TEXT);
                    if let Some(cost) = cost {
                        let at = rect.min + vec2(0.0, 14.0);
                        line(
                            ui,
                            at,
                            172.0,
                            &format!("Next, for {}", money(cost)),
                            11.0,
                            DIM,
                        );
                        r.on_hover_text(text);
                    } else if area == SAFETY && army > limit {
                        let at = rect.min + vec2(0.0, 14.0);
                        let text = format!("and may cost {:.0}%", limit * 100.0);
                        line(ui, at, 172.0, &text, 11.0, DIM);
                        r.on_hover_text("Raise this priority or your income to let them grow");
                    }
                });
            }
        });
        if policy != old {
            self.send(Command::SetPolicy { policy });
        }
    }

    /// In the side panel: what the government is up to.
    pub fn government_line(&mut self, ui: &mut Ui) {
        section(ui, "Government");
        let n = &self.game.nations[PLAYER as usize];
        let text = match (n.policy.on, n.agenda.doing.as_str()) {
            (false, _) => "Off. Turn it on in the bar below.",
            (_, "") => "Making plans",
            (_, text) => text,
        };
        ui.label(RichText::new(text).color(if n.policy.on { ACCENT } else { DIM }));
        ui.horizontal(|ui| {
            if ui.button("Set priorities").clicked() {
                self.bar = crate::bar::Bar::Government;
                self.rule = crate::bar::Rule::Priorities;
            }
            if ui
                .button("Taxes")
                .on_hover_text("Taxes of the whole nation")
                .clicked()
            {
                self.show_taxes();
            }
            let count = self.game.nations[PLAYER as usize].queue.len();
            if ui.button(format!("See {count} plans")).clicked() {
                self.open_plans();
            }
        });
    }

    /// Key places and standing reactions of a province.
    pub fn province_defence(&mut self, ui: &mut Ui, seat: u32) {
        let plan = self.game.cities[seat as usize].plan;
        let nation = self.game.nations[PLAYER as usize].policy;
        let mut own = plan.defence.is_some();
        let now = self.game.defence_of(seat);
        let mut d = now;
        let posts = self.game.posts(seat, &now).len();
        let here = |u: &&dl_sim::units::Unit| {
            let home = self.game.cities.get(u.home as usize);
            u.owner == PLAYER && home.is_some_and(|c| c.seat == seat)
        };
        let units = self.game.units.iter().filter(here).count();
        let guard = |u: &&dl_sim::units::Unit| u.plan.mission == dl_sim::units::Mission::Guard;
        let guards = self.game.units.iter().filter(here).filter(guard).count();
        let mut everywhere = false;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                let all = [
                    (false, "Same as all", DIM, "The rules of the whole nation"),
                    (true, "Its own", GOOD, "Rules only for this province"),
                ];
                if let Some(v) = segments(ui, "Rules", Some(own), &all) {
                    own = v;
                    d = if v { now } else { nation.defence };
                }
                if own {
                    let hint = "Every province without its own rules follows these";
                    everywhere = ui.button("Use for all").on_hover_text(hint).clicked();
                } else {
                    small(ui, "Changes here count everywhere");
                }
                let area = self.game.area_of_city(seat);
                let all = &self.game.nations[PLAYER as usize].areas;
                if let Some(a) = all.iter().find(|a| a.id == area) {
                    let hint = "The area of operation this province belongs to";
                    if ui
                        .link(format!("In {}", a.name))
                        .on_hover_text(hint)
                        .clicked()
                    {
                        self.show_area(area);
                    }
                }
            });
            gap(ui);
            ui.vertical(|ui| {
                small(ui, "Guards stand at");
                ui.horizontal(|ui| {
                    for (i, post) in Post::ALL.iter().enumerate() {
                        let (name, hint) = match post {
                            Post::Cities => ("Cities", "In the middle of each city"),
                            Post::Bases => ("Bases", "Ports, airports, bases and depots"),
                            Post::Mines => ("Mines", "Mines and rigs"),
                            Post::Borders => ("Borders", "Up to four places facing other nations"),
                        };
                        ui.checkbox(&mut d.posts[i], name).on_hover_text(hint);
                    }
                });
                small(
                    ui,
                    format!("{guards} of {units} units guard {posts} places"),
                );
                let hint = "Hands every unit based here to its defence. Units you give \
                            orders to are yours again";
                let b = ui.add_enabled(guards < units, egui::Button::new("All units here guard"));
                if b.on_hover_text(hint).clicked() {
                    self.send(Command::GuardProvince { city: seat });
                }
            });
            gap(ui);
            ui.vertical(|ui| {
                small(ui, "When an enemy comes near, send");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut d.air, "Aircraft");
                    ui.checkbox(&mut d.ships, "Ships");
                    ui.checkbox(&mut d.troops, "Troops");
                });
                ui.horizontal(|ui| {
                    small(ui, "Near is");
                    ui.spacing_mut().slider_width = 100.0;
                    let show = |v: f64, _: std::ops::RangeInclusive<usize>| match v {
                        v if v < 1.0 => "on its land".to_owned(),
                        v => format!("{v:.0} km"),
                    };
                    let slider = Slider::new(&mut d.reach_km, 0.0..=600.0).step_by(25.0);
                    ui.add(slider.custom_formatter(show))
                        .on_hover_text("Counted from its cities and buildings");
                });
                ui.checkbox(&mut d.help, "Other provinces send help");
            });
        });
        if everywhere {
            let policy = Policy {
                defence: d,
                ..nation
            };
            self.send(Command::SetPolicy { policy });
        } else if d != now && !own && plan.defence.is_none() {
            let policy = Policy {
                defence: d,
                ..nation
            };
            self.send(Command::SetPolicy { policy });
            return;
        }
        let defence = own.then_some(d);
        if defence != plan.defence {
            let plan = dl_sim::province::Plan { defence, ..plan };
            self.send(Command::SetPlan { city: seat, plan });
        }
    }
}
