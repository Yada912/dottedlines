//! The page of custom rules on the start screen.

use crate::style::*;
use dl_sim::settings::{Choices, Setting, Settings};
use egui::{Align2, Button, Color32, Context, RichText, Slider, Ui, vec2};

/// The groups in the order that suits a reader. Mods can add more.
const ORDER: [&str; 8] = [
    "Economy",
    "Trade",
    "Companies",
    "Cities and land",
    "Forces",
    "Combat",
    "Rivals",
    "Science and world",
];

fn groups(s: &Settings) -> Vec<String> {
    let mut all: Vec<String> = ORDER.iter().map(|g| (*g).to_owned()).collect();
    for x in &s.all {
        if !all.contains(&x.group) {
            all.push(x.group.clone());
        }
    }
    all.retain(|g| s.all.iter().any(|x| x.group == *g));
    all
}

/// A value the way players read it.
pub fn say(s: &Setting, v: f64) -> String {
    match s.unit.as_str() {
        _ if s.is_factor() => format!("x{v:.2}"),
        "%" => format!("{:.0}%", v * 100.0),
        "x" => format!("x{v:.2}"),
        "" => format!("{v:.0}"),
        unit => format!("{v:.0} {unit}"),
    }
}

/// The page. Returns false once it is closed.
pub fn page(ctx: &Context, s: &Settings, choices: &mut Choices, group: &mut String) -> bool {
    let mut open = true;
    let all = groups(s);
    if !all.contains(group) {
        *group = all.first().cloned().unwrap_or_default();
    }
    let room = ctx.content_rect();
    let wide = (room.width() - 36.0 - 370.0 - 60.0).clamp(480.0, 860.0);
    let at = vec2(36.0 + 370.0, 0.0);
    panel(ctx, "custom rules", Align2::LEFT_CENTER, at, |ui| {
        ui.set_width(wide);
        ui.horizontal(|ui| {
            title(ui, "Custom rules");
            crate::hud::right(ui, |ui| {
                if ui.button("Done").clicked() {
                    open = false;
                }
                let some = !choices.is_empty();
                let b = ui.add_enabled(some, Button::new("Reset all"));
                if b.clicked() {
                    choices.clear();
                }
            });
        });
        let text = "They count for you and your rivals alike, in the next game you start.";
        ui.label(RichText::new(text).small().color(DIM));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            label(ui, 60.0, "Presets");
            for p in &s.presets {
                let on = *choices == p.values;
                if ui
                    .add(Button::selectable(on, &p.name))
                    .on_hover_text(&p.about)
                    .clicked()
                {
                    *choices = p.values.clone();
                }
            }
        });
        ui.separator();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(168.0);
                for g in &all {
                    let changed = |x: &&Setting| x.group == *g && choices.contains_key(&x.id);
                    let n = s.all.iter().filter(changed).count();
                    let text = match n {
                        0 => g.clone(),
                        n => format!("{g} ({n})"),
                    };
                    let b = Button::selectable(group == g, text).min_size(vec2(160.0, 26.0));
                    if ui.add(b).clicked() {
                        *group = g.clone();
                    }
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                let high = (room.height() - 260.0).clamp(200.0, 420.0);
                egui::ScrollArea::vertical()
                    .id_salt(&*group)
                    .max_height(high)
                    .min_scrolled_height(high)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for x in s.all.iter().filter(|x| x.group == *group) {
                            one(ui, x, choices);
                        }
                    });
            });
        });
    });
    open
}

/// One setting: its name, a slider and a way back.
fn one(ui: &mut Ui, s: &Setting, choices: &mut Choices) {
    let changed = choices.contains_key(&s.id);
    let mut v = choices.get(&s.id).copied().unwrap_or(s.usual);
    ui.horizontal(|ui| {
        ui.allocate_ui(vec2(190.0, 34.0), |ui| {
            ui.vertical(|ui| {
                ui.set_width(190.0);
                ui.spacing_mut().item_spacing.y = 1.0;
                let color = if changed { ACCENT } else { Color32::WHITE };
                ui.label(RichText::new(&s.name).color(color));
                ui.label(RichText::new(&s.about).small().color(DIM));
            });
        });
        ui.spacing_mut().slider_width = (ui.available_width() - 160.0).clamp(80.0, 260.0);
        let step = match s.step {
            0.0 => 0.05,
            step => step,
        };
        let percent = s.unit == "%";
        let slider = Slider::new(&mut v, s.min..=s.max)
            .step_by(step)
            .logarithmic(s.is_factor())
            .custom_formatter(|v, _| say(s, v))
            .custom_parser(move |t| {
                let n: String = t
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                let n: f64 = n.parse().ok()?;
                Some(if percent { n / 100.0 } else { n })
            });
        if ui.add(slider).changed() {
            if (v - s.usual).abs() < step * 0.5 {
                choices.remove(&s.id);
            } else {
                choices.insert(s.id.clone(), v);
            }
        }
        if changed {
            let hint = format!("Back to {}", say(s, s.usual));
            if ui
                .add(Button::new("Reset").small())
                .on_hover_text(hint)
                .clicked()
            {
                choices.remove(&s.id);
            }
        }
    });
    ui.add_space(4.0);
}

/// The rules a running game was started with, for its menu.
pub fn summary(s: &Settings) -> Option<String> {
    let lines = s.all.iter().filter_map(|x| {
        let v = s.chosen.get(&x.id)?;
        Some(format!("{}: {}", x.name, say(x, *v)))
    });
    let lines: Vec<String> = lines.collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}
