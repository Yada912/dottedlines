//! Plan mode, and the Plans page of the Government tab.

use crate::bar::{ROOM, Rule};
use crate::play::Play;
use crate::style::*;
use dl_sim::game::{Command, PLAYER, Tone};
use dl_sim::plans::{By, Planned, When};
use egui::{Button, Color32, DragValue, Rect, RichText, Sense, StrokeKind, Ui, vec2};

/// What the areas of the government are called on a plan.
const AREAS: [&str; 4] = ["Economy", "Industry", "Land", "Safety"];
const WIDTH: f32 = 206.0;

impl Play {
    /// Money for what is bought now. Plans can be made without it.
    pub fn funds(&self) -> f64 {
        match self.planning {
            true => f64::INFINITY,
            false => self.game.nations[PLAYER as usize].money,
        }
    }

    /// Wraps a command in a plan while planning, if it can wait.
    pub fn as_plan(&self, command: Command) -> Command {
        let waits = matches!(
            command,
            Command::Expand { .. }
                | Command::FoundCity { .. }
                | Command::Build { .. }
                | Command::BuildRoad { .. }
                | Command::UpgradeRoad { .. }
                | Command::Upgrade { .. }
                | Command::Raise { .. }
                | Command::RaiseDivision { .. }
                | Command::Drill { .. }
                | Command::Paint { .. }
                | Command::ResetProvince { .. }
                | Command::ShareProvince { .. }
                | Command::SplitProvince { .. }
        );
        if !(self.planning && waits) {
            return command;
        }
        Command::AddPlan {
            command: Box::new(command),
            when: When {
                day: self.game.day() + self.plan_days,
                share: self.plan_share,
            },
        }
    }

    pub fn toggle_planning(&mut self) {
        self.planning ^= true;
        let text = match self.planning {
            true => "Planning: what you order now goes to your plans",
            false => "Orders start at once again",
        };
        self.say(text, Tone::Info);
    }

    /// Beside the tabs: whether orders become plans, and when those start.
    pub fn plan_switch(&mut self, ui: &mut Ui) {
        let on = self.planning;
        let text = RichText::new("Plan").color(if on { BACK } else { TEXT });
        let b = Button::new(text).fill(if on { WARN } else { RAISED });
        let hint = "While this is on, what you order waits in your plans. Nobody else can take \
                    free land you plan to use (J)";
        if ui
            .add(b.min_size(vec2(52.0, 24.0)))
            .on_hover_text(hint)
            .clicked()
        {
            self.toggle_planning();
        }
        if !on {
            return;
        }
        ui.spacing_mut().item_spacing.x = 5.0;
        share_box(ui, &mut self.plan_share);
        let days = DragValue::new(&mut self.plan_days).range(0..=3650);
        ui.add(days.custom_formatter(|v, _| match v as u64 {
            0 => "any day".into(),
            1 => "in 1 day".into(),
            v => format!("in {v} days"),
        }))
        .on_hover_text("New plans start no earlier than this. Drag to change");
        ui.add_space(6.0);
    }

    /// Everything that is planned, in the order it gets money.
    pub fn plan_cards(&mut self, ui: &mut Ui) {
        let n = &self.game.nations[PLAYER as usize];
        let (queue, at_once) = (n.queue.clone(), n.at_once);
        let today = self.game.day();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.vertical(|ui| {
                ui.set_width(158.0);
                ui.spacing_mut().item_spacing.y = 5.0;
                row(ui, "Plans", queue.len().to_string());
                row(ui, "Money in them", money(self.game.in_plans(PLAYER)));
                ui.horizontal(|ui| {
                    label(ui, 100.0, "Save for");
                    let mut count = at_once;
                    let r = ui.add(DragValue::new(&mut count).range(1..=10).speed(0.05));
                    r.on_hover_text("How many of your plans collect money side by side");
                    if count != at_once {
                        self.send(Command::PlansAtOnce { count });
                    }
                    ui.label(RichText::new("at once").small().color(DIM));
                });
                if !self.planning && ui.button("Add plans").clicked() {
                    self.toggle_planning();
                    self.bar = crate::bar::Bar::Build;
                }
            });
            if queue.is_empty() {
                ui.add_space(12.0);
                let text = "Nothing is planned. Press Plan, then order buildings, land, roads, \
                            units or borders as usual.\nEach plan collects money and starts when \
                            you say. The government adds its own plans here.";
                ui.label(RichText::new(text).color(DIM));
            }
            let own: Vec<u32> = queue
                .iter()
                .filter(|p| p.by == By::Player)
                .map(|p| p.id)
                .collect();
            for (at, p) in queue.iter().enumerate() {
                let nth = own.iter().position(|&id| id == p.id);
                let saving = nth.is_some_and(|i| i < at_once as usize);
                self.plan_card(ui, at, p, saving, today);
            }
        });
    }

    fn plan_card(&mut self, ui: &mut Ui, at: usize, p: &Planned, saving: bool, today: u64) {
        let (rect, r) = ui.allocate_exact_size(vec2(WIDTH, ROOM - 8.0), Sense::click());
        let edge = egui::Stroke::new(1.0, if r.hovered() { ACCENT } else { EDGE });
        let paint = ui.painter();
        paint.rect(rect, 2.0, RAISED, edge, StrokeKind::Inside);
        let inner = rect.shrink2(vec2(8.0, 6.0));
        let w = inner.width();
        line(ui, inner.min, w, &p.text, 12.5, Color32::WHITE);
        let who = match p.by {
            By::Player => "You",
            By::Government(a) => AREAS[a],
            By::Province => "Province",
        };
        let state = if !p.stuck.is_empty() {
            (p.stuck.as_str(), BAD)
        } else if p.paused {
            ("On hold", WARN)
        } else if p.saved >= p.cost * p.when.share && p.when.day > today {
            ("Waits for its day", DIM)
        } else if p.by == By::Player && !saving && p.saved < p.cost {
            ("Waits for its turn", DIM)
        } else {
            ("Collecting", GOOD)
        };
        let text = format!("{who}: {}", state.0);
        line(ui, inner.min + vec2(0.0, 17.0), w, &text, 11.0, state.1);
        // What has been collected, with a mark where it starts.
        let bar = Rect::from_min_size(inner.min + vec2(0.0, 35.0), vec2(w, 5.0));
        let share = match p.cost > 0.0 {
            true => (p.saved / p.cost).clamp(0.0, 1.0) as f32,
            false => 1.0,
        };
        paint.rect_filled(bar, 1.0, BACK);
        let full = Rect::from_min_size(bar.min, vec2(w * share, 5.0));
        paint.rect_filled(full, 1.0, ACCENT);
        if p.when.share < 1.0 {
            let x = bar.left() + w * p.when.share as f32;
            paint.vline(x, bar.expand(2.0).y_range(), egui::Stroke::new(1.5, WARN));
        }
        let text = match p.cost > 0.0 {
            true => format!("{} of {}", money(p.saved), money(p.cost)),
            false => "Free".into(),
        };
        let below = inner.min + vec2(0.0, 43.0);
        line(ui, below, w * 0.55, &text, 11.0, TEXT);

        let tools = Rect::from_min_max(inner.min + vec2(0.0, 40.0), inner.max);
        let mut send = None;
        let mut when = p.when;
        let area = egui::UiBuilder::new()
            .max_rect(tools)
            .layout(egui::Layout::top_down(egui::Align::Min));
        // A child of its own, so the cards keep their distance.
        let ui = &mut ui.new_child(area);
        {
            ui.spacing_mut().interact_size.y = 18.0;
            ui.spacing_mut().item_spacing = vec2(3.0, 5.0);
            ui.spacing_mut().button_padding = vec2(5.0, 1.0);
            ui.style_mut().override_font_id = Some(egui::FontId::proportional(11.5));
            ui.horizontal(|ui| {
                crate::hud::right(ui, |ui| {
                    let mut days = when.day.saturating_sub(today);
                    let drag = DragValue::new(&mut days).range(0..=3650);
                    let r = ui.add(drag.custom_formatter(|v, _| match v as u64 {
                        0 => "any day".into(),
                        v => format!("in {v} d"),
                    }));
                    r.on_hover_text("It starts no earlier than this. Drag to change");
                    if days != p.when.day.saturating_sub(today) {
                        when.day = today + days;
                    }
                    share_box(ui, &mut when.share);
                });
            });
            ui.horizontal(|ui| {
                let hint = "Start it now. The treasury pays the rest";
                if ui.button("Now").on_hover_text(hint).clicked() {
                    send = Some(Command::StartPlan { id: p.id });
                }
                let hold = if p.paused { "Go on" } else { "Hold" };
                let hint = "On hold it neither collects money nor starts";
                if ui.button(hold).on_hover_text(hint).clicked() {
                    send = Some(Command::ChangePlan {
                        id: p.id,
                        when,
                        paused: !p.paused,
                    });
                }
                let hint = "Forget it. Its money goes back to the treasury";
                if ui.button("Drop").on_hover_text(hint).clicked() {
                    send = Some(Command::DropPlan { id: p.id });
                }
                crate::hud::right(ui, |ui| {
                    if ui.button(">").on_hover_text("Later").clicked() {
                        send = Some(Command::MovePlan {
                            id: p.id,
                            to: at + 1,
                        });
                    }
                    if ui.button("<").on_hover_text("Earlier").clicked() {
                        send = Some(Command::MovePlan {
                            id: p.id,
                            to: at.saturating_sub(1),
                        });
                    }
                });
            });
        }
        if when != p.when && send.is_none() {
            send = Some(Command::ChangePlan {
                id: p.id,
                when,
                paused: p.paused,
            });
        }
        if let Some(c) = send {
            self.send(c);
        }
        let more = match p.stuck.is_empty() {
            true => p.text.clone(),
            false => format!("{}\n{}", p.text, p.stuck),
        };
        if r.on_hover_text(more).clicked()
            && let Some(cell) = p.cell
        {
            self.go_to(cell, 14.0);
        }
    }

    pub fn open_plans(&mut self) {
        self.bar = crate::bar::Bar::Government;
        self.rule = Rule::Plans;
    }
}

/// The share of its price a plan collects before it starts.
fn share_box(ui: &mut Ui, share: &mut f64) {
    let mut percent = *share * 100.0;
    let drag = DragValue::new(&mut percent).range(0.0..=100.0);
    ui.add(drag.custom_formatter(|v, _| format!("{v:.0}%")))
        .on_hover_text(
            "It starts when this much of its price is collected. The treasury pays the rest",
        );
    let new = (percent.round() / 100.0).clamp(0.0, 1.0);
    if (new - *share).abs() > 0.004 {
        *share = new;
    }
}
