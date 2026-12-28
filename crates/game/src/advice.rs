//! The money on the Economy tab with tips for each source, and what a change
//! would do, in hints all over the interface.

use crate::hud::right;
use crate::play::Play;
use crate::style::*;
use dl_sim::advice::Tip;
use dl_sim::game::{City, Command, PLAYER, Upgrade};
use dl_sim::plans::When;
use egui::{Button, FontId, Response, RichText, Sense, Ui, vec2};

/// Tips shown before the rest folds away.
const SHOWN: usize = 4;

impl Play {
    /// Tips are worked out once a day and after each order.
    fn fresh_tips(&mut self) {
        let day = self.game.day();
        if self.tips.as_ref().is_none_or(|t| t.0 != day) {
            self.tips = Some((day, self.game.tips(PLAYER)));
        }
    }

    /// Last month's money. A click on a line shows the tips for it.
    pub fn income(&mut self, ui: &mut Ui) {
        self.fresh_tips();
        let l = self.game.nations[PLAYER as usize].last_month;
        section(ui, "Last month");
        for (id, name, v) in [
            ("taxes", "Taxes", l.taxes),
            ("trade", "Trade", l.trade),
            ("flights", "Air travel", l.flights),
            ("works", "State mines and factories", l.works),
            ("firms", "Company tax and rent", l.firms),
            ("tariffs", "Tariffs from visitors", l.tariffs),
            ("upkeep", "Upkeep", l.upkeep),
            ("", "Security", l.security),
            ("military", "Military", l.military),
            ("", "Research", l.research),
            ("", "Spies", l.spies),
            ("", "Support for companies", l.support),
            ("", "New building", l.building),
            ("", "Expansion", l.expansion),
        ] {
            let tips = self.tips.as_ref().map_or(0, |t| {
                let mine = |t: &&Tip| !id.is_empty() && t.source == id;
                t.1.iter().filter(mine).count()
            });
            if v == 0.0 && tips == 0 {
                continue;
            }
            if id.is_empty() {
                row(ui, name, gain(v));
            } else {
                self.source_row(ui, id, name, v, tips);
            }
        }
        ui.separator();
        row(ui, "Total", gain(l.total()));
        self.tip_list(ui);
    }

    fn source_row(&mut self, ui: &mut Ui, id: &str, name: &str, v: f64, tips: usize) {
        let open = self.tip_source.as_deref() == Some(id);
        let size = vec2(ui.available_width(), 22.0);
        let (rect, r) = ui.allocate_exact_size(size, Sense::click());
        let color = match open || r.hovered() {
            true => ACCENT,
            false => DIM,
        };
        let p = ui.painter();
        let font = FontId::proportional(13.0);
        let at = rect.left_center();
        let text = p.text(at, egui::Align2::LEFT_CENTER, name, font, color);
        if tips > 0 {
            let at = text.right_center() + vec2(12.0, 0.0);
            p.circle_filled(at, 7.0, ACCENT.gamma_multiply(0.25));
            let font = FontId::proportional(10.5);
            p.text(at, egui::Align2::CENTER_CENTER, tips, font, ACCENT);
        }
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        right(&mut inner, |ui| ui.label(gain(v).monospace()));
        let note = self.game.content.notes.iter().find(|n| n.id == id);
        let mut hint = note.map_or(String::new(), |n| format!("{}.", n.about));
        if tips > 0 {
            hint += "\n\nClick to see only the tips for this";
        }
        if r.on_hover_text(hint).clicked() {
            self.tip_source = (!open).then(|| id.to_owned());
        }
    }

    fn tip_list(&mut self, ui: &mut Ui) {
        let Some((_, all)) = self.tips.clone() else {
            return;
        };
        let source = self.tip_source.clone();
        let notes = &self.game.content.notes;
        let name = |id: &String| {
            let note = notes.iter().find(|n| n.id == *id);
            note.map_or(String::new(), |n| n.name.to_lowercase())
        };
        let head = match &source {
            Some(id) => format!("What would help {}", name(id)),
            None => "What would help".to_owned(),
        };
        section(ui, &head);
        let fits = |t: &&Tip| source.as_ref().is_none_or(|s| t.source == *s);
        let tips: Vec<&Tip> = all.iter().filter(fits).collect();
        if tips.is_empty() {
            let text = "Nothing that stands out now.";
            ui.label(RichText::new(text).small().color(DIM));
        }
        let (first, rest) = tips.split_at(tips.len().min(SHOWN));
        for t in first {
            self.tip(ui, t);
        }
        if !rest.is_empty() {
            let more = format!("{} more", rest.len());
            egui::CollapsingHeader::new(RichText::new(more).small().color(DIM))
                .id_salt("more tips")
                .show_unindented(ui, |ui| {
                    for t in rest {
                        self.tip(ui, t);
                    }
                });
        }
    }

    fn tip(&mut self, ui: &mut Ui, tip: &Tip) {
        let frame = egui::Frame::new().fill(BACK).inner_margin(8.0);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            let title = ui.link(RichText::new(&tip.title).color(TEXT));
            if title.on_hover_text("Show it on the map").clicked() {
                self.go_to(tip.cell, 14.0);
            }
            ui.label(RichText::new(format!("{}.", tip.text)).small().color(DIM));
            if tip.gain < 1.0 && tip.step.is_none() {
                return;
            }
            ui.horizontal(|ui| {
                if tip.gain >= 1.0 {
                    let text = format!("+{} a month", money(tip.gain));
                    ui.label(RichText::new(text).small().color(GOOD))
                        .on_hover_text("A guess, once people have got used to it");
                }
                if let Some((step, cost)) = &tip.step {
                    right(ui, |ui| self.tip_buttons(ui, step, *cost));
                }
            });
        });
        ui.add_space(3.0);
    }

    fn tip_buttons(&mut self, ui: &mut Ui, step: &Command, cost: f64) {
        let have = self.game.nations[PLAYER as usize].money;
        let text = match cost > 0.0 {
            true => format!("Do it, {}", money(cost)),
            false => "Do it".to_owned(),
        };
        let mut done = false;
        let b = ui.add_enabled(cost <= have, Button::new(text).small());
        if b.on_disabled_hover_text("The treasury can't pay it now")
            .clicked()
        {
            done |= self.send(step.clone());
        }
        let builds = matches!(
            step,
            Command::Build { .. } | Command::Upgrade { .. } | Command::UpgradeRoad { .. }
        );
        if builds && !self.planning {
            let b = ui.add(Button::new("Plan").small());
            let hint = "Puts it with your plans, and starts once the money is there";
            if b.on_hover_text(hint).clicked() {
                let day = self.game.day();
                done |= self.send(Command::AddPlan {
                    command: Box::new(step.clone()),
                    when: When { day, share: 1.0 },
                });
            }
        }
        if done {
            self.tips = None;
        }
    }

    /// What building something would change in a city, as lines for a hint.
    pub fn effect_text(&self, city: u32, kind: usize, up: Upgrade) -> String {
        let all = self.game.effects(city, kind, up);
        if all.is_empty() {
            return String::new();
        }
        let all: Vec<String> = all.into_iter().map(|e| e.0).collect();
        let name = &self.game.cities[city as usize].name;
        format!("\n\nIn time, for {name}: {}", all.join(", "))
    }

    /// Adds what a bit more or less of something would bring to a slider.
    pub fn what_if(
        &self,
        r: Response,
        c: &City,
        name: &str,
        now: f64,
        set: impl Fn(&mut City, f64),
    ) -> Response {
        if !r.hovered() {
            return r;
        }
        let old = self.game.outlook(c);
        let mut text = format!(
            "If it stays like this, {} comes to {:.0}% happiness and {:.0}% crime",
            c.name,
            old.mood * 100.0,
            old.crime * 100.0
        );
        for by in [-0.05, 0.05] {
            let to = now + by;
            if !(0.0..=1.0).contains(&to) {
                continue;
            }
            let mut other = c.clone();
            set(&mut other, to);
            let all = self.game.outlook(&other).against(&old);
            let all: Vec<String> = all.into_iter().map(|e| e.0).collect();
            if !all.is_empty() {
                text += &format!("\n\n{name} {:.0}%: {}", to * 100.0, all.join(", "));
            }
        }
        r.on_hover_text(text)
    }
}
