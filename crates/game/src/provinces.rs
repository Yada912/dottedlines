//! How a city or province is governed, what it works on and what it puts first.

use crate::bar::segments;
use crate::hud::{causes, right};
use crate::play::Play;
use crate::style::*;
use dl_sim::game::{Command, PLAYER, Upgrade};
use dl_sim::market::total;
use dl_sim::plans::{By, Planned};
use dl_sim::province::Plan;
use egui::{Color32, Rect, RichText, Sense, Slider, Stroke, Ui, vec2};

const AREAS: [&str; 4] = ["Economy", "Industry", "Land", "Military"];

/// A thing in work: what, how far, and the days left if they are known.
type Task = (String, f64, Option<f64>);

impl Play {
    /// How well a place is governed, why, and what that brings.
    pub fn rule_meter(&self, ui: &mut Ui, city: u32) {
        let r = &self.game.content.rules.govern;
        let c = &self.game.cities[city as usize];
        let parts = self.game.rule_parts(city);
        let goal = total(&parts).min(1.0);
        let brings = format!(
            "Well governed cities do better. Now it brings {:.0}% growth, {:.0}% taxes, \
             {:.0}% building speed and {:.0}% less crime. It moves towards {:.0}%",
            r.growth * c.ruled * 100.0,
            r.tax * c.ruled * 100.0,
            r.work * c.ruled * 100.0,
            r.crime * c.ruled * 100.0,
            goal * 100.0,
        );
        let color = if c.ruled < 0.35 { WARN } else { GOOD };
        meter(ui, "Governed", c.ruled, color, &causes(&brings, &parts));
    }

    /// Whether a city is the capital, or a button to make it so.
    pub fn capital_line(&mut self, ui: &mut Ui, city: u32) {
        let n = &self.game.nations[PLAYER as usize];
        if n.capital == city {
            ui.label(RichText::new("★ Capital").color(WARN))
                .on_hover_text("The nation is run from here. Ministries stand in the capital");
            return;
        }
        if let Some((to, days)) = n.moving {
            if to == city {
                let text = format!("Becomes the capital in {days} days");
                ui.label(RichText::new(text).color(WARN));
            }
            return;
        }
        let cost = self.game.capital_cost(PLAYER);
        let days = self.game.content.rules.govern.move_days;
        let text = format!("Make it the capital {}", money(cost));
        let hint = format!(
            "Takes {days} days. Places near the capital are governed better, and ministries \
             only work in it"
        );
        let can = n.money >= cost;
        if ui
            .add_enabled(can, egui::Button::new(text))
            .on_hover_text(hint)
            .clicked()
        {
            self.send(Command::MoveCapital { city });
        }
    }

    /// What is being built in some cities, all of it side by side.
    fn tasks(&self, cities: &[u32]) -> Vec<Task> {
        let g = &self.game;
        let mut all: Vec<Task> = Vec::new();
        for &c in cities {
            let city = &g.cities[c as usize];
            let speed = city.work_speed().max(0.01);
            for b in &city.buildings {
                let name = &g.content.buildings[b.kind].name;
                for w in &b.work {
                    let text = match w.upgrade {
                        Upgrade::Size if b.size == 0 => name.clone(),
                        Upgrade::Size => format!("{name}, size {}", b.size + 1),
                        Upgrade::Facilities => format!("{name}, facilities {}", b.facilities + 1),
                    };
                    let left = (w.days - w.done).max(0.0) / speed;
                    all.push((text, w.done / w.days, Some(left)));
                }
            }
            for j in g.jobs.iter().filter(|j| j.city == c) {
                let k = g.standard(PLAYER, j.design);
                all.push((k.name.clone(), j.done / k.build_days.max(0.1), None));
            }
        }
        let levels = &g.content.rules.road.levels;
        for l in &g.lanes {
            let Some(&here) = cities.iter().find(|&&c| c == l.a || c == l.b) else {
                continue;
            };
            let other = l
                .other(here)
                .map_or("", |c| g.cities[c as usize].name.as_str());
            if let Some(r) = &l.rise {
                let name = &levels[r.to as usize].name;
                all.push((format!("{name} to {other}"), r.done, None));
            } else if l.mode == dl_sim::content::Mode::Road && l.built < 1.0 {
                let name = &levels[l.level as usize].name;
                all.push((format!("{name} to {other}"), l.built, None));
            }
        }
        all
    }

    /// Whether a plan belongs to one of these cities.
    fn concerns(&self, p: &Planned, cities: &[u32]) -> bool {
        match p.command {
            Command::Build { city, .. }
            | Command::Upgrade { city, .. }
            | Command::Raise { city, .. }
            | Command::RaiseDivision { city, .. } => cities.contains(&city),
            _ => {
                let from = p.cell.and_then(|c| self.game.seat_of(c)).or(p.seat);
                from.is_some_and(|s| cities.contains(&s))
            }
        }
    }

    /// What is in work side by side, and what comes after it in a row.
    pub fn work_list(&mut self, ui: &mut Ui, cities: &[u32]) {
        section(ui, "Under way, side by side");
        let tasks = self.tasks(cities);
        if tasks.is_empty() {
            ui.label(RichText::new("Nothing is being built").small().color(DIM));
        }
        for (text, done, left) in tasks {
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 21.0), Sense::hover());
            line(ui, rect.min, rect.width() - 62.0, &text, 12.5, TEXT);
            let side = match left {
                Some(days) => format!("{:.0} days", days.max(1.0)),
                None => format!("{:.0}%", done * 100.0),
            };
            ui.painter().text(
                rect.right_top(),
                egui::Align2::RIGHT_TOP,
                side,
                egui::FontId::proportional(12.0),
                DIM,
            );
            let bar = Rect::from_min_size(rect.min + vec2(0.0, 17.0), vec2(rect.width(), 2.5));
            ui.painter().rect_filled(bar, 1.0, BACK);
            let full = vec2(bar.width() * done.clamp(0.0, 1.0) as f32, bar.height());
            let full = Rect::from_min_size(bar.min, full);
            ui.painter().rect_filled(full, 1.0, WARN);
        }
        section(ui, "Next, one after another");
        let queue = &self.game.nations[PLAYER as usize].queue;
        let next: Vec<Planned> = queue
            .iter()
            .filter(|p| self.concerns(p, cities))
            .cloned()
            .collect();
        if next.is_empty() {
            let text = "Nothing is planned. Press Plan in the bar below to add something.";
            ui.label(RichText::new(text).small().color(DIM));
        }
        for (i, p) in next.iter().take(6).enumerate() {
            let who = match p.by {
                By::Player => "you",
                By::Government(_) => "the government",
                By::Province => "the province",
            };
            let (rect, r) =
                ui.allocate_exact_size(vec2(ui.available_width(), 17.0), Sense::click());
            let color = if r.hovered() { ACCENT } else { TEXT };
            let text = format!("{}. {}", i + 1, p.text);
            line(ui, rect.min, rect.width() - 46.0, &text, 12.5, color);
            let share = match p.cost > 0.0 {
                true => (p.saved / p.cost * 100.0).min(100.0),
                false => 100.0,
            };
            ui.painter().text(
                rect.right_top(),
                egui::Align2::RIGHT_TOP,
                format!("{share:.0}%"),
                egui::FontId::proportional(12.0),
                DIM,
            );
            let mut hint = format!(
                "{}\nPlanned by {who}. {} of {} collected",
                p.text,
                money(p.saved),
                money(p.cost)
            );
            if !p.stuck.is_empty() {
                hint += &format!("\n{}", p.stuck);
            }
            if r.on_hover_text(hint).clicked() {
                self.open_plans();
            }
        }
        if next.len() > 6 {
            let text = format!("and {} more", next.len() - 6);
            if ui.link(RichText::new(text).small()).clicked() {
                self.open_plans();
            }
        }
    }

    /// The priorities here against those of the nation, as bars with a mark.
    pub fn share_bars(&self, ui: &mut Ui, seat: u32, width: f32) {
        let policy = &self.game.nations[PLAYER as usize].policy;
        let here = self.game.province_shares(seat);
        for (a, name) in AREAS.iter().enumerate() {
            let nation = policy.share(a);
            let (rect, r) = ui.allocate_exact_size(vec2(width, 16.0), Sense::hover());
            line(ui, rect.min, 58.0, name, 12.0, TEXT);
            let bar = Rect::from_min_max(
                rect.min + vec2(62.0, 5.0),
                rect.right_top() + vec2(-66.0, 11.0),
            );
            let p = ui.painter();
            p.rect_filled(bar, 1.0, BACK);
            let at = |v: f64| bar.width() * (v as f32 * 1.6).min(1.0);
            let full = Rect::from_min_size(bar.min, vec2(at(here[a]), bar.height()));
            p.rect_filled(full, 1.0, ACCENT);
            let x = bar.left() + at(nation);
            p.vline(
                x,
                bar.expand(2.5).y_range(),
                Stroke::new(1.5, Color32::WHITE),
            );
            let change = (here[a] - nation) * 100.0;
            let (text, color) = match change {
                c if c > 0.5 => (format!("{:.0}% +{c:.0}", here[a] * 100.0), GOOD),
                c if c < -0.5 => (format!("{:.0}% {c:.0}", here[a] * 100.0), WARN),
                _ => (format!("{:.0}%", here[a] * 100.0), DIM),
            };
            let font = egui::FontId::monospace(11.0);
            p.text(rect.right_top(), egui::Align2::RIGHT_TOP, text, font, color);
            r.on_hover_text(format!(
                "{:.0}% here, {:.0}% in the whole nation (the white mark)",
                here[a] * 100.0,
                nation * 100.0
            ));
        }
    }

    /// In the side panel: how far a province goes its own way.
    pub fn policy_lines(&mut self, ui: &mut Ui, seat: u32) {
        section(ui, "Policy, against the nation's");
        let plan = self.game.cities[seat as usize].plan;
        let focus = plan
            .focus
            .and_then(|f| self.game.content.rules.focus.get(f));
        let text = match focus {
            Some(f) => format!("{}, {:.0}% its own way", f.name, plan.lean * 100.0),
            None => "Follows the nation".into(),
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(text).color(if focus.is_some() { ACCENT } else { DIM }));
            right(ui, |ui| {
                if ui.small_button("Change").clicked() {
                    self.selected = Some(crate::play::Select::Province(seat));
                    self.bar = crate::bar::Bar::Province(seat);
                    self.bar_for = self.selected;
                    self.side = crate::bar::Side::Focus;
                }
            });
        });
        self.share_bars(ui, seat, ui.available_width());
        if plan.defence.is_some() {
            let text = "It has its own rules for defence";
            ui.label(RichText::new(text).small().color(DIM));
        }
    }

    /// In the bar: what a province puts first, and how far.
    pub fn focus_cards(&mut self, ui: &mut Ui, seat: u32) {
        let old = self.game.cities[seat as usize].plan;
        let mut plan = old;
        let all = self.game.content.rules.focus.clone();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(430.0);
                let mut choice = vec![(None, "Nation", GOOD, "Follows the national priorities")];
                let own = all.iter().enumerate();
                choice.extend(own.map(|(i, f)| (Some(i), f.name.as_str(), GOOD, f.about.as_str())));
                if let Some(v) = segments(ui, "What it puts first", Some(plan.focus), &choice) {
                    plan = Plan {
                        focus: v,
                        lean: if plan.lean > 0.0 { plan.lean } else { 0.5 },
                        chosen: true,
                        ..plan
                    };
                }
                let gains = plan.focus.and_then(|f| all.get(f)).map(|f| {
                    let of = [
                        (f.mines, "mines"),
                        (f.factories, "factories"),
                        (f.growth, "growth"),
                        (f.wealth, "wealth"),
                        (f.units, "raising units"),
                    ];
                    let some = of.iter().filter(|g| g.0 * plan.lean != 0.0);
                    let some = some.map(|g| format!("{:+.0}% {}", g.0 * plan.lean * 100.0, g.1));
                    some.collect::<Vec<_>>().join(", ")
                });
                let text = match gains {
                    Some(g) => g,
                    None => "Nothing gets better or worse here".into(),
                };
                ui.label(RichText::new(text).small().color(TEXT));
                let mut auto = !plan.chosen;
                let hint = "Each month the government picks what suits the province: mines where \
                            there is much to dig, factories where there are some";
                if ui
                    .checkbox(&mut auto, "Let the government choose")
                    .on_hover_text(hint)
                    .changed()
                {
                    plan.chosen = !auto;
                    if auto {
                        (plan.focus, plan.lean) = (self.game.best_focus(seat), 0.5);
                    }
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(170.0);
                ui.label(
                    RichText::new("How far it goes its own way")
                        .small()
                        .color(DIM),
                );
                ui.spacing_mut().slider_width = 118.0;
                let mut percent = (plan.lean * 100.0).round() as i32;
                let slider = Slider::new(&mut percent, 0..=100).suffix("%");
                let can = plan.focus.is_some();
                let hint = "At 0% it does what the nation does. At 100% its focus counts in full";
                if ui.add_enabled(can, slider).on_hover_text(hint).changed() {
                    plan.lean = percent as f64 / 100.0;
                    plan.chosen = true;
                }
                if !self.game.nations[PLAYER as usize].policy.on {
                    let text = "The government is off, so only the bonus counts";
                    ui.label(RichText::new(text).small().color(DIM));
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(270.0);
                let text = "Priorities here. The white mark is the nation";
                ui.label(RichText::new(text).small().color(DIM));
                self.share_bars(ui, seat, 262.0);
            });
        });
        if plan != old {
            self.send(Command::SetPlan { city: seat, plan });
        }
    }
}
