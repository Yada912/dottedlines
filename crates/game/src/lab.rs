//! The technology screen: the tree, the player's unit designs and divisions.

use crate::hud::right;
use crate::play::Play;
use crate::style::*;
use crate::symbols::icon;
use dl_sim::content::{Domain, Role, UnitKind};
use dl_sim::division::Preset;
use dl_sim::game::{Command, DAYS_PER_YEAR, PLAYER};
use dl_sim::tech::{First, Tech, stat};
use egui::{
    Align2, Area, Button, Color32, Context, FontId, Id, Rect, RichText, ScrollArea, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    Tree,
    Designs,
    Divisions,
}

/// A design being worked on. `at` is past the last one for a new design.
#[derive(Clone, PartialEq)]
struct Draft {
    at: usize,
    kind: usize,
    name: String,
    picks: BTreeMap<String, Option<usize>>,
}

#[derive(Default)]
pub struct Lab {
    pub open: bool,
    page: Page,
    tech: Option<usize>,
    draft: Option<Draft>,
    preset: Option<(usize, Preset)>,
    /// The building a new division comes from.
    from: Option<usize>,
    /// The view has been put on the present once.
    placed: bool,
}

/// Width of a year and a node, and the height of a lane.
const YEAR: f32 = 66.0;
const NODE: Vec2 = Vec2::new(158.0, 40.0);
const LANE: f32 = 50.0;
const HEAD: f32 = 26.0;
const NAMES: f32 = 78.0;
const FIRST_YEAR: u32 = 0;

/// What a number of a technology is called, and whether more is better.
fn stat_name(stat: &str) -> (&'static str, bool) {
    match stat {
        "hp" => ("Strength", true),
        "speed" => ("Speed", true),
        "range" => ("Reach", true),
        "sight" => ("Sight", true),
        "radar" => ("Radar", true),
        "sonar" => ("Sonar", true),
        "esm" => ("Listening", true),
        "jam" => ("Jamming", true),
        "signature" => ("Visibility", false),
        "damage" => ("Damage", true),
        "hit" => ("Accuracy", true),
        "reload" => ("Reload time", false),
        "magazine" => ("Shots carried", true),
        "flight" => ("Missile speed", true),
        "build" => ("Building speed", true),
        "factories" => ("Factory output", true),
        "mines" => ("Mine output", true),
        "farms" => ("Harvests", true),
        "transport" => ("Transport speed", true),
        "research" => ("Research speed", true),
        _ => ("Other", true),
    }
}

/// `air_missile` becomes "Air missile".
fn spoken(id: &str) -> String {
    let text = id.replace('_', " ");
    let mut c = text.chars();
    c.next().map_or(String::new(), |f| {
        f.to_uppercase().collect::<String>() + c.as_str()
    })
}

fn change(by: f64, more: bool) -> RichText {
    let good = (by > 1.0) == more;
    let color = if good { GOOD } else { BAD };
    RichText::new(format!("{:+.0}%", (by - 1.0) * 100.0)).color(color)
}

fn count_button(ui: &mut Ui, text: &str, ok: bool) -> bool {
    let b = Button::new(text).min_size(vec2(24.0, 22.0));
    ui.add_enabled(ok, b).clicked()
}

impl Play {
    pub fn open_lab(&mut self, open: bool) {
        self.lab.open = open;
        if open {
            self.desk.open = false;
            self.embassy.open = false;
            self.lab.draft = None;
            self.lab.preset = None;
        }
    }

    /// Opens the tree with one technology selected.
    pub fn show_tech(&mut self, tech: usize) {
        self.open_lab(true);
        self.lab.page = Page::Tree;
        self.lab.tech = Some(tech);
    }

    pub fn lab(&mut self, ctx: &Context) {
        let screen = ctx.content_rect();
        let area = Rect::from_min_max(screen.min + vec2(12.0, 70.0), screen.max - vec2(12.0, 12.0));
        let inside = area.size() - vec2(30.0, 24.0);
        Area::new(Id::unique("lab"))
            .fixed_pos(area.min)
            .show(ctx, |ui| {
                frame().fill(PANEL).show(ui, |ui| {
                    ui.set_min_size(inside);
                    ui.set_max_size(inside);
                    ui.horizontal(|ui| {
                        for (page, name) in [
                            (Page::Tree, "Technology"),
                            (Page::Designs, "Unit designs"),
                            (Page::Divisions, "Divisions"),
                        ] {
                            let on = self.lab.page == page;
                            let text = RichText::new(name).font(FontId::new(14.0, bold()));
                            if ui.selectable_label(on, text).clicked() {
                                self.lab.page = page;
                            }
                        }
                        right(ui, |ui| {
                            if ui.button("Close").on_hover_text("L or Esc").clicked() {
                                self.lab.open = false;
                            }
                        });
                    });
                    ui.separator();
                    match self.lab.page {
                        Page::Tree => self.tree(ui),
                        Page::Designs => self.designs(ui),
                        Page::Divisions => self.divisions(ui),
                    }
                });
            });
    }

    // The tree.

    /// The lane of each technology, and the lanes of each branch.
    fn lanes(&self) -> (Vec<usize>, Vec<(usize, usize)>) {
        let techs = &self.game.content.techs;
        let mut lane = vec![0; techs.len()];
        let mut rows = Vec::new();
        let mut first = 0;
        for branch in 0..self.game.content.branches.len() {
            let mut mine: Vec<usize> = (0..techs.len())
                .filter(|&t| techs[t].branch == branch)
                .collect();
            mine.sort_by_key(|&t| (techs[t].year, t));
            let mut ends: Vec<f32> = Vec::new();
            for t in mine {
                let x = techs[t].year as f32 * YEAR;
                // Close to what it builds on, where there is room.
                let near = techs[t].needs.iter().rev();
                let near = near
                    .filter(|&&n| techs[n].branch == branch)
                    .map(|&n| lane[n] - first)
                    .find(|&l| ends[l] <= x);
                let free = near.or_else(|| ends.iter().position(|&e| e <= x));
                let l = free.unwrap_or_else(|| {
                    ends.push(0.0);
                    ends.len() - 1
                });
                ends[l] = x + NODE.x + 18.0;
                lane[t] = first + l;
            }
            rows.push((first, ends.len().max(1)));
            first += ends.len().max(1);
        }
        (lane, rows)
    }

    fn tree(&mut self, ui: &mut Ui) {
        let size = ui.available_size();
        let side = 300.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.allocate_ui(vec2(size.x - side - 24.0, size.y), |ui| self.tree_map(ui));
            ui.separator();
            ui.allocate_ui(vec2(side, size.y), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(side);
                    ScrollArea::vertical()
                        .id_salt("tech side")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(side - 14.0);
                            self.tech_facts(ui);
                            self.research_queue(ui);
                            self.rollout(ui);
                        });
                });
            });
        });
    }

    fn tree_map(&mut self, ui: &mut Ui) {
        let (lane, rows) = self.lanes();
        let content = &self.game.content;
        let techs = &content.techs;
        let last = techs.iter().map(|t| t.year).max().unwrap_or(FIRST_YEAR);
        let years = last.saturating_sub(FIRST_YEAR) as f32;
        let all = rows.iter().map(|r| r.1).sum::<usize>() as f32;
        let size = vec2(
            NAMES + years * YEAR + NODE.x + 30.0,
            HEAD + all * LANE + 10.0,
        );
        let now = self.game.day() as f64 / DAYS_PER_YEAR;
        let now = self.game.start_year as f64 + now;
        let now_x = NAMES + (now - FIRST_YEAR as f64) as f32 * YEAR;
        let science = self.game.science(PLAYER);
        let way = self.lab.tech.map(|t| self.game.way_to(PLAYER, t));
        let way = way.unwrap_or_default();
        let mut area = ScrollArea::both()
            .id_salt("tree")
            .scroll_source(egui::scroll_area::ScrollSource::ALL)
            .auto_shrink([false, false]);
        if !self.lab.placed {
            area = area.horizontal_scroll_offset((now_x - NAMES - 60.0).max(0.0));
        }
        let (mut chosen, mut queue) = (None, None);
        area.show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let view = ui.clip_rect();
            let p = ui.painter();
            let o = rect.min;
            for (i, &(first, count)) in rows.iter().enumerate() {
                let top = o.y + HEAD + first as f32 * LANE;
                let band = Rect::from_min_max(
                    pos2(o.x, top),
                    pos2(rect.right(), top + count as f32 * LANE),
                );
                if i % 2 == 0 {
                    p.rect_filled(band, 0.0, Color32::from_white_alpha(5));
                }
            }
            for y in 0..=years as u32 {
                let x = o.x + NAMES + y as f32 * YEAR;
                let five = (FIRST_YEAR + y).is_multiple_of(5);
                let edge = EDGE.gamma_multiply(if five { 0.7 } else { 0.25 });
                p.line_segment(
                    [pos2(x, o.y + HEAD), pos2(x, rect.bottom())],
                    Stroke::new(1.0, edge),
                );
            }
            let x = o.x + now_x;
            let today = Stroke::new(1.5, WARN.gamma_multiply(0.7));
            p.line_segment([pos2(x, o.y + HEAD), pos2(x, rect.bottom())], today);

            let place = |t: usize| {
                let x = NAMES + (techs[t].year - FIRST_YEAR) as f32 * YEAR;
                let y = HEAD + lane[t] as f32 * LANE + (LANE - NODE.y) / 2.0;
                Rect::from_min_size(o + vec2(x + 4.0, y), NODE)
            };
            // Lines first, so that boxes cover them.
            for pass in [false, true] {
                for (t, tech) in techs.iter().enumerate() {
                    for &n in &tech.needs {
                        let lit = way.contains(&t) || (self.lab.tech == Some(t));
                        if lit != pass {
                            continue;
                        }
                        let (a, b) = (place(n).right_center(), place(t).left_center());
                        let color = match (lit, science.known[n]) {
                            (true, _) => ACCENT,
                            (_, true) => ACCENT.gamma_multiply(0.45),
                            _ => EDGE,
                        };
                        let s = Stroke::new(if lit { 2.0 } else { 1.2 }, color);
                        let bend = ((b.x - a.x).abs() * 0.5).clamp(14.0, 60.0);
                        let c = [a, a + vec2(bend, 0.0), b - vec2(bend, 0.0), b];
                        p.add(egui::epaint::CubicBezierShape::from_points_stroke(
                            c,
                            false,
                            Color32::TRANSPARENT,
                            s,
                        ));
                    }
                }
            }
            for (t, tech) in techs.iter().enumerate() {
                let r = place(t);
                if !r.intersects(view) {
                    continue;
                }
                let hit = ui.interact(r, Id::unique(("tech", t)), Sense::click());
                let known = science.known[t];
                let ready = tech.needs.iter().all(|&n| science.known[n]);
                let at = science.projects.iter().position(|x| x.tech == t);
                let picked = self.lab.tech == Some(t);
                let fill = match (known, at, ready) {
                    (true, ..) => Color32::from_rgb(24, 62, 84),
                    (_, Some(_), _) => Color32::from_rgb(38, 46, 40),
                    (_, _, true) => RAISED,
                    _ => BACK,
                };
                let edge = match (picked, hit.hovered(), at) {
                    (true, ..) => Stroke::new(2.0, Color32::WHITE),
                    (_, true, _) => Stroke::new(1.0, ACCENT),
                    (_, _, Some(_)) => Stroke::new(1.0, WARN),
                    _ if way.contains(&t) => Stroke::new(1.5, ACCENT),
                    _ => Stroke::new(
                        1.0,
                        if known {
                            ACCENT.gamma_multiply(0.6)
                        } else {
                            EDGE
                        },
                    ),
                };
                p.rect(r, 3.0, fill, edge, StrokeKind::Inside);
                let color = if known || ready || at.is_some() {
                    TEXT
                } else {
                    DIM
                };
                line_in(ui, r, &tech.name, color);
                let (cost, _) = self.game.tech_cost(PLAYER, t);
                let low = match at {
                    _ if known => format!("{}  known", tech.year),
                    Some(i) => {
                        let done = science.projects[i].done;
                        if done > 0.0 {
                            format!("{:.0}% done", done * 100.0)
                        } else {
                            format!("number {} in the queue", i + 1)
                        }
                    }
                    None => format!("{}  {}", tech.year, money(cost)),
                };
                let color = if at.is_some() { WARN } else { DIM };
                line(
                    ui,
                    r.min + vec2(9.0, 21.0),
                    NODE.x - 16.0,
                    &low,
                    10.5,
                    color,
                );
                if let Some(i) = at {
                    let full = Rect::from_min_size(
                        r.left_bottom() - vec2(-1.0, 4.0),
                        vec2((NODE.x - 2.0) * science.projects[i].done as f32, 3.0),
                    );
                    p.rect_filled(full, 0.0, WARN);
                }
                if hit.clicked() {
                    chosen = Some(t);
                }
                if hit.double_clicked() && !known && at.is_none() {
                    queue = Some(t);
                }
                hit.on_hover_text(&tech.about);
            }
            // The years and branches stay in sight.
            let top = Rect::from_min_size(view.min, vec2(view.width(), HEAD));
            p.rect_filled(top, 0.0, PANEL);
            for y in (0..=years as u32).filter(|y| (FIRST_YEAR + y).is_multiple_of(5)) {
                let left = o.x + NAMES + y as f32 * YEAR;
                if (left + 18.0 - x).abs() < 34.0 {
                    continue;
                }
                let x = left;
                let font = FontId::new(12.0, bold());
                let at = pos2(x + 4.0, top.center().y);
                p.text(at, Align2::LEFT_CENTER, FIRST_YEAR + y, font, DIM);
            }
            let font = FontId::new(11.0, bold());
            p.text(
                pos2(x.max(top.left() + NAMES + 18.0), top.center().y),
                Align2::CENTER_CENTER,
                self.game.year(),
                font,
                WARN,
            );
            let names = Rect::from_min_size(view.min, vec2(NAMES - 6.0, view.height()));
            p.rect_filled(names, 0.0, PANEL);
            for (i, &(first, count)) in rows.iter().enumerate() {
                let y = o.y + HEAD + (first as f32 + count as f32 / 2.0) * LANE;
                if y < view.top() + HEAD {
                    continue;
                }
                let at = pos2(view.left() + 6.0, y);
                let font = FontId::new(12.5, bold());
                let name = &content.branches[i].name;
                p.text(at, Align2::LEFT_CENTER, name, font, ACCENT);
            }
        });
        self.lab.placed = true;
        if let Some(t) = chosen {
            self.lab.tech = Some(t);
        }
        if let Some(tech) = queue {
            self.send(Command::Research { tech, now: false });
        }
    }

    fn tech_facts(&mut self, ui: &mut Ui) {
        let Some(t) = self.lab.tech else {
            title(ui, "Choose a technology");
            let text = "Click one to see what it does. Double-click puts it in the queue, with \
                        all it needs. Drag to move around.";
            ui.label(RichText::new(text).color(DIM));
            return;
        };
        let tech = self.game.content.techs[t].clone();
        let science = self.game.science(PLAYER);
        let known = science.known[t];
        let at = science.projects.iter().position(|p| p.tech == t);
        title(ui, &tech.name);
        ui.label(RichText::new(&tech.about).color(DIM));
        self.tech_effects(ui, &tech);
        if known {
            let text = RichText::new("You know this").color(GOOD);
            ui.add_space(4.0);
            ui.label(text);
            return;
        }
        section(ui, "Research");
        let (cost, days) = self.game.tech_cost(PLAYER, t);
        row(ui, "Price", money(cost));
        row(ui, "Time", format!("{days:.0} days"));
        let year = self.game.year();
        if tech.year > year {
            let more = (tech.year - year) as f64 * self.game.content.rules.tech.early;
            let text = format!("+{:.0}% for being early", more * 100.0);
            row(ui, "Usual in", format!("{}", tech.year));
            row(ui, "", RichText::new(text).color(WARN));
        }
        let mut go = None;
        for &n in &tech.needs {
            let have = science.known[n];
            let name = &self.game.content.techs[n].name;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Needs").color(DIM));
                let color = if have { GOOD } else { WARN };
                if ui.link(RichText::new(name).color(color)).clicked() {
                    go = Some(n);
                }
            });
        }
        let way = self.game.way_to(PLAYER, t);
        if way.len() > 1 {
            let all: f64 = way.iter().map(|&w| self.game.tech_cost(PLAYER, w).0).sum();
            row(
                ui,
                &format!("With the {} before it", way.len() - 1),
                money(all),
            );
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if at != Some(0) && ui.button("Research now").clicked() {
                self.send(Command::Research { tech: t, now: true });
            }
            if at.is_none() && ui.button("Add to the queue").clicked() {
                self.send(Command::Research {
                    tech: t,
                    now: false,
                });
            }
            if at.is_some() && ui.button("Stop").clicked() {
                self.send(Command::DropResearch { tech: t });
            }
        });
        if go.is_some() {
            self.lab.tech = go;
        }
    }

    /// What a technology brings, in words and numbers.
    fn tech_effects(&self, ui: &mut Ui, tech: &Tech) {
        let content = &self.game.content;
        let id = content.techs.iter().position(|t| t.id == tech.id);
        let mut brings: Vec<String> = Vec::new();
        let units = content.units.iter().filter(|u| u.tech == id);
        brings.extend(units.map(|u| u.name.clone()));
        let sites = content.buildings.iter().filter(|b| b.tech == id);
        brings.extend(sites.map(|b| b.name.clone()));
        let arms = content.weapons.iter().filter(|w| w.tech == tech.id);
        brings.extend(arms.map(|w| w.name.clone()));
        if !brings.is_empty() {
            section(ui, "Makes possible");
            brings.iter().for_each(|b| {
                ui.label(b);
            });
        }
        if !(tech.unit.is_empty() && tech.arms.is_empty() && tech.nation.is_empty()) {
            section(ui, "Changes");
        }
        for (name, by) in tech.unit.iter().chain(&tech.nation) {
            let (text, more) = stat_name(name);
            row(ui, text, change(*by, more));
        }
        let which = match tech.weapons.as_slice() {
            [one] => format!(", {}", content.weapons[*one].name.to_lowercase()),
            _ => " of weapons".into(),
        };
        for (name, by) in &tech.arms {
            let (text, more) = stat_name(name);
            row(ui, &format!("{text}{which}"), change(*by, more));
        }
        if tech.slot.is_empty() {
            return;
        }
        if tech.price > 0.0 {
            row(ui, "Price of the unit", change(1.0 + tech.price, false));
        }
        let fits = |k: &&UnitKind| {
            let i = content.units.iter().position(|u| u.id == k.id);
            id.zip(i).is_some_and(|(t, i)| content.fits[i].contains(&t))
        };
        let names: Vec<&str> = content
            .units
            .iter()
            .filter(fits)
            .map(|k| k.name.as_str())
            .collect();
        if !names.is_empty() {
            section(ui, "Carried by");
            let more = names.len().saturating_sub(6);
            let mut text = names[..names.len().min(6)].join(", ");
            if more > 0 {
                text += &format!(" and {more} more");
            }
            ui.label(RichText::new(text).color(DIM))
                .on_hover_text(names.join("\n"));
        }
        if tech.module {
            let text = "It has a drawback, so only your own designs use it";
            ui.label(RichText::new(text).color(WARN));
        }
    }

    fn research_queue(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.separator();
        let science = self.game.science(PLAYER).clone();
        let teams = self.game.content.rules.tech.teams;
        section(ui, "Queue");
        if science.projects.is_empty() {
            ui.label(RichText::new("Nobody is working on anything").color(DIM));
        }
        let mut drop = None;
        let mut working = 0;
        for (i, p) in science.projects.iter().enumerate() {
            let t = &self.game.content.techs[p.tech];
            let ready = t.needs.iter().all(|&n| science.known[n]);
            let busy = ready && working < teams;
            working += busy as usize;
            ui.horizontal(|ui| {
                let color = if busy { TEXT } else { DIM };
                if ui.link(RichText::new(&t.name).color(color)).clicked() {
                    self.lab.tech = Some(p.tech);
                }
                right(ui, |ui| {
                    let x = Button::new(RichText::new("x").size(10.0)).frame(false);
                    if ui.add(x).on_hover_text("Stop").clicked() {
                        drop = Some(p.tech);
                    }
                    let days = self.game.tech_cost(PLAYER, p.tech).1 * (1.0 - p.done);
                    let text = if busy && self.game.waits_for_money(PLAYER, i) {
                        "waits for money".into()
                    } else if busy {
                        format!("{days:.0} days")
                    } else {
                        "waiting".into()
                    };
                    ui.label(RichText::new(text).small().color(DIM));
                });
            });
            if busy {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
                ui.painter().rect_filled(r, 0.0, BACK);
                let mut full = r;
                full.set_width(r.width() * p.done as f32);
                ui.painter().rect_filled(full, 0.0, WARN);
            }
        }
        if let Some(tech) = drop {
            self.send(Command::DropResearch { tech });
        }
        let mut auto = science.auto;
        let hint = format!(
            "Your {teams} research teams pick what is usual at the time, when the treasury \
             allows it"
        );
        if ui
            .checkbox(&mut auto, "Choose research by itself")
            .on_hover_text(hint)
            .changed()
        {
            self.send(Command::SetScience {
                auto,
                refit: science.refit,
                first: science.first,
            });
        }
    }

    /// How new parts reach the units that are already there.
    fn rollout(&mut self, ui: &mut Ui) {
        let science = self.game.science(PLAYER);
        let (auto, was, mut first) = (science.auto, science.refit, science.first);
        section(ui, "New equipment");
        let (have, all) = self.game.fitted(PLAYER);
        if all > 0 {
            row(ui, "Up to date", format!("{have} of {all} units"));
        }
        let mut refit = was;
        ui.checkbox(&mut refit, "Give units new parts by themselves")
            .on_hover_text(
                "Units near a base or supplies get them a few at a time. New units always have \
                 them",
            );
        let before = first;
        ui.horizontal(|ui| {
            ui.label(RichText::new("First").color(DIM));
            for (what, name, hint) in [
                (First::Home, "Home", "Units close to your biggest city"),
                (First::Front, "Front", "Units close to the enemy"),
                (First::Best, "Best crews", "The best trained units"),
            ] {
                ui.selectable_value(&mut first, what, name)
                    .on_hover_text(hint);
            }
        });
        if refit != was || first != before {
            self.send(Command::SetScience { auto, refit, first });
        }
    }

    // Designs.

    fn designs(&mut self, ui: &mut Ui) {
        let height = ui.available_height();
        let kinds = self.game.content.units.len();
        if self.lab.draft.is_none() {
            self.lab.draft = self.draft_of(0);
        }
        let Some(mut draft) = self.lab.draft.clone() else {
            return;
        };
        let science = self.game.science(PLAYER).clone();
        let mut open = None;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            ui.allocate_ui(vec2(250.0, height), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(250.0);
                    ScrollArea::vertical()
                        .id_salt("designs")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (name, domains) in [
                                ("Land", &[Domain::Land][..]),
                                ("Sea", &[Domain::Sea, Domain::Sub][..]),
                                ("Air", &[Domain::Air][..]),
                                ("Space", &[Domain::Orbit][..]),
                            ] {
                                section(ui, name);
                                for (i, k) in self.game.content.units.iter().enumerate() {
                                    if !domains.contains(&k.domain) || !science.has(k.tech) {
                                        continue;
                                    }
                                    let on = draft.at == i;
                                    if entry(ui, k, &k.name, on, false) {
                                        open = Some(i);
                                    }
                                    let own = science.designs.iter().enumerate().skip(kinds);
                                    for (at, d) in own.filter(|d| d.1.kind == i && !d.1.gone) {
                                        if entry(ui, k, &d.name, draft.at == at, true) {
                                            open = Some(at);
                                        }
                                    }
                                }
                            }
                        });
                });
            });
            ui.separator();
            let wide = (ui.available_width() - 330.0).max(300.0);
            ui.allocate_ui(vec2(wide, height), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(wide);
                    ScrollArea::vertical()
                        .id_salt("slots")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.slots(ui, &mut draft));
                });
            });
            ui.separator();
            ui.allocate_ui(vec2(290.0, height), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(290.0);
                    ScrollArea::vertical()
                        .id_salt("numbers")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(276.0);
                            self.compare(ui, &draft);
                        });
                });
            });
        });
        // Buttons in the middle may have closed or replaced it.
        if self.lab.draft.is_some() {
            self.lab.draft = Some(draft);
        }
        if let Some(at) = open {
            self.lab.draft = self.draft_of(at);
        }
    }

    fn draft_of(&self, at: usize) -> Option<Draft> {
        let d = self.game.science(PLAYER).designs.get(at)?;
        Some(Draft {
            at,
            kind: d.kind,
            name: d.name.clone(),
            picks: d.picks.clone(),
        })
    }

    fn slots(&mut self, ui: &mut Ui, draft: &mut Draft) {
        let kinds = self.game.content.units.len();
        let standard = draft.at < kinds;
        let count = self.game.science(PLAYER).designs.len();
        let k = self.game.content.units[draft.kind].clone();
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(34.0, 26.0), Sense::hover());
            icon(ui.painter(), r.center(), 12.0, Some(k.class), TEXT);
            if standard {
                title(ui, &draft.name);
                right(ui, |ui| {
                    if primary(ui, "New variant", vec2(120.0, 28.0)).clicked() {
                        draft.at = count;
                        draft.name = format!("{} B", k.name.chars().take(26).collect::<String>());
                    }
                });
            } else {
                ui.add(
                    egui::TextEdit::singleline(&mut draft.name)
                        .desired_width(240.0)
                        .char_limit(28),
                );
                ui.label(RichText::new(format!("variant of {}", k.name)).color(DIM));
            }
        });
        ui.add_space(4.0);
        let text = if standard {
            "This is the standard design. It always gets the newest parts you know. Make a \
             variant to choose for yourself: cheaper, faster or harder to find."
        } else {
            "Choose what goes into each place. \"Newest\" follows your research."
        };
        ui.label(RichText::new(text).color(DIM));
        ui.add_space(4.0);
        let slots: Vec<(String, Vec<usize>)> = self
            .game
            .slots(PLAYER, draft.kind)
            .into_iter()
            .filter(|s| !s.0.is_empty())
            .map(|s| (s.0.to_owned(), s.1))
            .collect();
        if slots.is_empty() {
            let text = "You know no parts for it yet. Research brings them.";
            ui.label(RichText::new(text).color(WARN));
        }
        let parts = self.game.parts_for(PLAYER, draft.kind, &draft.picks);
        for (slot, list) in slots {
            let techs = &self.game.content.techs;
            let mut now = draft.picks.get(&slot).copied();
            section(ui, &spoken(&slot));
            ui.horizontal_wrapped(|ui| {
                if standard {
                    let part = list.iter().find(|t| parts.contains(t));
                    let name = part.map_or("Plain", |&t| techs[t].name.as_str());
                    ui.label(name);
                    return;
                }
                let new = list.iter().rev().find(|&&t| !techs[t].module);
                if let Some(&t) = new {
                    let text = format!("Newest: {}", techs[t].name);
                    ui.selectable_value(&mut now, None, text);
                }
                let plain = if new.is_none() {
                    now.flatten().is_none()
                } else {
                    now == Some(None)
                };
                if ui.selectable_label(plain, "Plain").clicked() {
                    now = Some(None);
                }
                for &t in &list {
                    let on = now == Some(Some(t));
                    let r = ui.selectable_label(on, &techs[t].name);
                    let r = r.on_hover_ui(|ui| {
                        ui.set_max_width(260.0);
                        title(ui, &techs[t].name);
                        self.tech_effects(ui, &techs[t]);
                    });
                    if r.clicked() {
                        now = Some(Some(t));
                    }
                }
            });
            match now {
                Some(pick) => draft.picks.insert(slot, pick),
                None => draft.picks.remove(&slot),
            };
        }
        if standard {
            return;
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let new = draft.at >= count;
            let text = if new {
                "Add this design"
            } else {
                "Save changes"
            };
            let saved = self.draft_of(draft.at);
            let ok = saved.as_ref() != Some(draft);
            ui.add_enabled_ui(ok, |ui| {
                if primary(ui, text, vec2(150.0, 30.0)).clicked()
                    && self.send(Command::SaveDesign {
                        at: draft.at,
                        name: draft.name.clone(),
                        kind: draft.kind,
                        picks: draft.picks.clone(),
                    })
                {
                    self.say(
                        "You can raise it at your bases now",
                        dl_sim::game::Tone::Good,
                    );
                }
            });
            let text = if new { "Cancel" } else { "Retire" };
            let hint = "Units you have keep it, but no more are raised";
            let b = ui.button(text);
            let b = if new { b } else { b.on_hover_text(hint) };
            if b.clicked() {
                if !new {
                    self.send(Command::DropDesign { at: draft.at });
                }
                if let Some(d) = self.draft_of(draft.kind) {
                    *draft = d;
                }
            }
        });
    }

    /// The numbers of a design beside the plain unit.
    fn compare(&self, ui: &mut Ui, draft: &Draft) {
        let plain = &self.game.content.units[draft.kind];
        let parts = self.game.parts_for(PLAYER, draft.kind, &draft.picks);
        let (k, arms) = self.game.assemble(draft.kind, &parts);
        title(ui, "Numbers");
        let line = |ui: &mut Ui, name: &str, was: f64, is: f64, unit: &str, more: bool| {
            let color = match (is / was.max(1e-9) - 1.0) * if more { 1.0 } else { -1.0 } {
                d if d > 0.005 => GOOD,
                d if d < -0.005 => BAD,
                _ => TEXT,
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(name).color(DIM));
                right(ui, |ui| {
                    let text = match unit {
                        "$" => money(is),
                        _ if is < 10.0 => format!("{is:.2}{unit}"),
                        _ => format!("{is:.0}{unit}"),
                    };
                    ui.label(RichText::new(text).monospace().color(color));
                    if color != TEXT {
                        let text = format!("{:+.0}%", (is / was - 1.0) * 100.0);
                        ui.label(RichText::new(text).small().color(DIM));
                    }
                });
            });
        };
        line(ui, "Price", plain.cost, k.cost, "$", false);
        line(
            ui,
            "Per year",
            plain.upkeep_per_year,
            k.upkeep_per_year,
            "$",
            false,
        );
        line(
            ui,
            "Full repair",
            plain.repair_cost,
            k.repair_cost,
            "$",
            false,
        );
        for (stat_id, unit) in [
            ("hp", ""),
            ("speed", " km/h"),
            ("range", " km"),
            ("sight", " km"),
            ("radar", " km"),
            ("sonar", " km"),
            ("esm", " km"),
            ("jam", " km"),
            ("signature", ""),
        ] {
            let (was, is) = (stat(plain, stat_id), stat(&k, stat_id));
            if was > 0.0 {
                let (name, more) = stat_name(stat_id);
                line(ui, name, was, is, unit, more);
            }
        }
        for w in &arms {
            section(ui, &w.name);
            let Some(base) = self.game.content.weapons.iter().find(|b| b.id == w.id) else {
                continue;
            };
            line(
                ui,
                "Reach",
                base.range_km as f64,
                w.range_km as f64,
                " km",
                true,
            );
            line(ui, "Damage", base.damage, w.damage, "", true);
            line(ui, "Accuracy", base.hit * 100.0, w.hit * 100.0, "%", true);
            line(ui, "Reload", base.reload_hours, w.reload_hours, " h", false);
            if w.magazine > 0 {
                line(
                    ui,
                    "Shots",
                    base.magazine as f64,
                    w.magazine as f64,
                    "",
                    true,
                );
            }
        }
        ui.add_space(6.0);
        let text = "Compared with the plain unit of year 0";
        ui.label(RichText::new(text).small().color(DIM));
    }

    // Divisions.

    fn divisions(&mut self, ui: &mut Ui) {
        let height = ui.available_height();
        let presets = self.game.nations[PLAYER as usize].presets.clone();
        if self.lab.preset.is_none() {
            self.lab.preset = presets.first().map(|p| (0, p.clone()));
        }
        let mut draft = self.lab.preset.clone();
        let mut open = None;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            ui.allocate_ui(vec2(250.0, height), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(250.0);
                    ScrollArea::vertical()
                        .id_salt("presets")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            section(ui, "Presets");
                            for (i, p) in presets.iter().enumerate() {
                                let on = draft.as_ref().is_some_and(|d| d.0 == i);
                                let k = p.face();
                                let k = k.map(|d| self.game.standard(PLAYER, d).clone());
                                if let Some(k) = k
                                    && entry(ui, &k, &p.name, on, false)
                                {
                                    open = Some((i, p.clone()));
                                }
                            }
                            ui.add_space(4.0);
                            if ui.button("New division").clicked() {
                                let new = Preset {
                                    name: "New Division".into(),
                                    units: Vec::new(),
                                };
                                open = Some((presets.len(), new));
                            }
                            self.divisions_out_there(ui);
                        });
                });
            });
            ui.separator();
            if let Some(d) = &mut draft {
                self.preset_page(ui, d, height, presets.get(d.0));
            }
        });
        if self.lab.preset.is_some() {
            self.lab.preset = draft;
        }
        if open.is_some() {
            self.lab.preset = open;
        }
    }

    fn divisions_out_there(&mut self, ui: &mut Ui) {
        section(ui, "In service");
        let mut show = None;
        let mine = self.game.divisions.iter().filter(|d| d.owner == PLAYER);
        let mut none = true;
        for d in mine {
            none = false;
            let units = self.game.units.iter().filter(|u| u.group == Some(d.id));
            let ids: Vec<u32> = units.map(|u| u.id).collect();
            let coming = self.game.jobs.iter().filter(|j| j.division == Some(d.id));
            let coming = coming.count();
            ui.horizontal(|ui| {
                if ui.link(RichText::new(&d.name).color(TEXT)).clicked() && !ids.is_empty() {
                    show = Some(ids.clone());
                }
                right(ui, |ui| {
                    let text = match coming {
                        0 => format!("{} units", ids.len()),
                        n => format!("{} of {}", ids.len(), ids.len() + n),
                    };
                    ui.label(RichText::new(text).small().color(DIM));
                });
            });
        }
        if none {
            let text = "None yet. Raise one at a base, or select units and make them a division.";
            ui.label(RichText::new(text).color(DIM));
        }
        if let Some(ids) = show {
            self.pick_units(&ids, false);
            self.lab.open = false;
            if let Some(u) = self.game.unit(ids[0]) {
                let at = u.pos;
                self.camera.look_at(at);
            }
        }
    }

    fn preset_page(
        &mut self,
        ui: &mut Ui,
        (at, preset): &mut (usize, Preset),
        height: f32,
        saved: Option<&Preset>,
    ) {
        let most = self.game.content.rules.division.units;
        let total: u32 = preset.units.iter().map(|u| u.1).sum();
        let from = preset.units.first();
        let from = from.map(|u| self.game.standard(PLAYER, u.0).from);
        if from.is_some() {
            self.lab.from = from;
        }
        let from = from.or(self.lab.from);
        let bases: Vec<(usize, String)> = (0..self.game.content.buildings.len())
            .map(|b| (b, &self.game.content.buildings[b]))
            .filter(|b| b.1.role == Role::Military)
            .map(|b| (b.0, b.1.name.clone()))
            .collect();
        let from = from.or(bases.first().map(|b| b.0)).unwrap_or(0);
        let wide = (ui.available_width() - 300.0).max(300.0);
        ui.allocate_ui(vec2(wide, height), |ui| {
            ui.vertical(|ui| {
                ui.set_width(wide);
                ui.add(
                    egui::TextEdit::singleline(&mut preset.name)
                        .desired_width(280.0)
                        .char_limit(28),
                );
                section(ui, &format!("Units, {total} of at most {most}"));
                if preset.units.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Raised at").color(DIM));
                        for (b, name) in &bases {
                            if ui.selectable_label(from == *b, name).clicked() {
                                self.lab.from = Some(*b);
                            }
                        }
                    });
                    let text = "Add units from the list below";
                    ui.label(RichText::new(text).color(DIM));
                }
                for (design, count) in &mut preset.units {
                    let k = self.game.standard(PLAYER, *design).clone();
                    let known = self.game.science(PLAYER).has(k.tech);
                    ui.horizontal(|ui| {
                        if count_button(ui, "-", true) {
                            *count -= 1;
                        }
                        let text = RichText::new(format!("{count}")).monospace().size(14.0);
                        ui.add_sized(vec2(22.0, 22.0), egui::Label::new(text));
                        if count_button(ui, "+", total < most) {
                            *count += 1;
                        }
                        let (r, _) = ui.allocate_exact_size(vec2(28.0, 22.0), Sense::hover());
                        icon(ui.painter(), r.center(), 9.0, Some(k.class), TEXT);
                        ui.label(self.game.design_name(PLAYER, *design));
                        ui.label(RichText::new(money(k.cost)).small().color(DIM));
                        if let Some(t) = k.tech.filter(|_| !known) {
                            let name = &self.game.content.techs[t].name;
                            let text = format!("needs {}", name.to_lowercase());
                            ui.label(RichText::new(text).small().color(WARN));
                        }
                    });
                }
                preset.units.retain(|u| u.1 > 0);
                section(ui, "Add");
                let science = self.game.science(PLAYER);
                let designs = science.designs.iter().enumerate();
                ui.horizontal_wrapped(|ui| {
                    for (i, d) in designs.filter(|d| !d.1.gone) {
                        let k = &self.game.content.units[d.kind];
                        let moves = k.speed_kmh > 0.0;
                        let here = preset.units.iter().any(|u| u.0 == i);
                        if k.from != from || !moves || here || !science.has(k.tech) {
                            continue;
                        }
                        let b = ui.add_enabled(total < most, Button::new(&d.name));
                        if b.on_hover_ui(|ui| self.kind_facts(ui, k)).clicked() {
                            preset.units.push((i, 1));
                        }
                    }
                });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let ok = saved != Some(preset) && !preset.units.is_empty();
                    let text = if saved.is_some() {
                        "Save changes"
                    } else {
                        "Add this division"
                    };
                    ui.add_enabled_ui(ok, |ui| {
                        if primary(ui, text, vec2(150.0, 30.0)).clicked() {
                            self.send(Command::SavePreset {
                                at: *at,
                                preset: preset.clone(),
                            });
                        }
                    });
                    if let Some(saved) = saved {
                        if ok && ui.button("Undo").clicked() {
                            *preset = saved.clone();
                        }
                        if ui.button("Delete").clicked() {
                            self.send(Command::DropPreset { at: *at });
                            self.lab.preset = None;
                        }
                    }
                });
            });
        });
        ui.separator();
        ui.allocate_ui(vec2(250.0, height), |ui| {
            ui.vertical(|ui| {
                ui.set_width(250.0);
                title(ui, "As a whole");
                let (cost, _, _) = self.game.preset_cost(PLAYER, preset, 1);
                let sum = |f: &dyn Fn(&UnitKind) -> f64| -> f64 {
                    let units = preset.units.iter();
                    units
                        .map(|u| f(self.game.standard(PLAYER, u.0)) * u.1 as f64)
                        .sum()
                };
                row(ui, "Price", money(cost));
                let cut = self.game.content.rules.division.discount * 100.0;
                let text = RichText::new(format!("{cut:.0}% less")).color(GOOD);
                row(ui, "Than one by one", text);
                row(ui, "Per year", money(sum(&|k| k.upkeep_per_year)));
                row(ui, "Strength", format!("{:.0}", sum(&|k| k.hp)));
                let kinds = preset.units.iter();
                let slow = kinds.map(|u| self.game.standard(PLAYER, u.0).speed_kmh);
                let slow = slow.fold(f64::MAX, f64::min);
                if slow < f64::MAX {
                    row(ui, "Moves at", format!("{slow:.0} km/h"));
                }
                let base = &self.game.content.buildings[from];
                row(ui, "Raised at", base.name.clone());
                section(ui, "Time");
                for level in [1u32, 2, 4] {
                    let lines = self.game.content.rules.war.lines + level;
                    let days = self.game.preset_cost(PLAYER, preset, lines).1;
                    let name = format!("Facilities {level}");
                    row(ui, &name, format!("{days:.0} days"));
                }
                ui.add_space(6.0);
                let text = "A division is one marker on the map and moves as one. Its units \
                            still fight for themselves, and you can split it at any time.";
                ui.label(RichText::new(text).color(DIM));
            });
        });
    }
}

/// The name of a technology in its box.
fn line_in(ui: &Ui, r: Rect, text: &str, color: Color32) {
    line(ui, r.min + vec2(9.0, 5.0), NODE.x - 14.0, text, 12.5, color);
}

/// A line to choose from a list. Variants stand a bit to the right.
fn entry(ui: &mut Ui, k: &UnitKind, name: &str, on: bool, variant: bool) -> bool {
    let size = vec2(ui.available_width() - 12.0, 24.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let style = ui.style().interact_selectable(&r, on);
    if on || r.hovered() {
        ui.painter().rect_filled(rect, 2.0, style.bg_fill);
    }
    let x = if variant { 20.0 } else { 0.0 };
    let c = rect.left_center() + vec2(16.0 + x, 0.0);
    let color = if on { Color32::WHITE } else { TEXT };
    icon(ui.painter(), c, 8.0, Some(k.class), color);
    let at = rect.left_top() + vec2(34.0 + x, 4.0);
    line(ui, at, rect.width() - 40.0 - x, name, 13.0, color);
    if variant {
        let a = rect.left_top() + vec2(9.0, 0.0);
        let bend = vec![a, a + vec2(0.0, 12.0), a + vec2(9.0, 12.0)];
        ui.painter().add(Shape::line(bend, Stroke::new(1.0, EDGE)));
    }
    r.clicked()
}
