//! The screen for other nations: trade with them, the state they are in, and
//! the steps that calm things down or put pressure on.

use crate::bar::CHOSEN;
use crate::hud::right;
use crate::play::Play;
use crate::spies::{column, feeling};
use crate::style::*;
use dl_sim::diplomacy::{Effect, Ledger, Treaty};
use dl_sim::game::{Command, PLAYER, Tone};
use dl_sim::market::total;
use egui::{
    Area, Button, Color32, Context, FontId, Id, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    Vec2, vec2,
};

#[derive(Default)]
pub struct Embassy {
    pub open: bool,
    nation: Option<u8>,
    /// Asked for a declaration of war once.
    sure: bool,
}

/// One number of a ledger.
type Of = fn(&Ledger) -> f64;

/// A small coloured word on a dark field.
fn tag(ui: &mut Ui, text: &str, color: Color32) {
    let text = RichText::new(text).size(11.5).color(color);
    egui::Frame::new()
        .fill(BACK)
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.6)))
        .corner_radius(2.0)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| ui.label(text));
}

impl Play {
    pub fn open_embassy(&mut self, open: bool) {
        self.embassy.open = open;
        self.embassy.sure = false;
        if open {
            (self.lab.open, self.desk.open) = (false, false);
        }
    }

    pub fn show_embassy(&mut self, nation: u8) {
        self.open_embassy(true);
        self.embassy.nation = Some(nation);
    }

    /// Whether someone waits for the player's answer.
    pub fn letters(&self) -> bool {
        let wars = self.game.wars.iter();
        let peace = |w: &dl_sim::war::War| w.offer.is_some_and(|o| w.other(o) == Some(PLAYER));
        self.game.offers.iter().any(|o| o.to == PLAYER) || wars.clone().any(peace)
    }

    pub fn embassy(&mut self, ctx: &Context) {
        let screen = ctx.content_rect();
        let area = Rect::from_min_max(screen.min + vec2(12.0, 70.0), screen.max - vec2(12.0, 12.0));
        let inside = area.size() - vec2(30.0, 24.0);
        let nations = &self.game.nations;
        let there = |n: &u8| nations[*n as usize].started && !nations[*n as usize].fallen;
        let others: Vec<u8> = (1..nations.len() as u8).filter(there).collect();
        if self.embassy.nation.is_none_or(|n| !others.contains(&n)) {
            self.embassy.nation = others.first().copied();
        }
        Area::new(Id::unique("embassy"))
            .fixed_pos(area.min)
            .show(ctx, |ui| {
                frame().fill(PANEL).show(ui, |ui| {
                    ui.set_min_size(inside);
                    ui.set_max_size(inside);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Diplomacy").font(FontId::new(17.0, bold())));
                        right(ui, |ui| {
                            if ui.button("Close").on_hover_text("O or Esc").clicked() {
                                self.embassy.open = false;
                            }
                        });
                    });
                    ui.separator();
                    let height = ui.available_height();
                    let middle = inside.x - 250.0 - 400.0 - 86.0;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        column(ui, "embassies", vec2(250.0, height), |ui| {
                            section(ui, "Nations");
                            for &n in &others {
                                self.nation_card(ui, n);
                            }
                        });
                        ui.separator();
                        let Some(on) = self.embassy.nation else {
                            let text = "There is no other nation yet.";
                            ui.label(RichText::new(text).color(DIM));
                            return;
                        };
                        column(ui, "relations", vec2(middle, height), |ui| {
                            self.standing(ui, on);
                            self.trade_books(ui, on);
                            self.nation_state(ui, on);
                        });
                        ui.separator();
                        column(ui, "steps", vec2(400.0, height), |ui| {
                            self.letters_from(ui, on);
                            self.steps_towards(ui, on);
                        });
                    });
                });
            });
    }

    /// What we are to each other, in a word.
    fn stand(&self, on: u8) -> (&'static str, Color32) {
        let g = &self.game;
        if g.at_war(PLAYER, on) {
            ("At war", BAD)
        } else if g.embargo(PLAYER, on) {
            ("Embargo", WARN)
        } else if g.has_treaty(PLAYER, on, Treaty::Alliance) {
            ("Ally", GOOD)
        } else {
            feeling(g.trust(on, PLAYER))
        }
    }

    fn nation_card(&mut self, ui: &mut Ui, on: u8) {
        let n = &self.game.nations[on as usize];
        let chosen = self.embassy.nation == Some(on);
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
        line(ui, at, size.x - 46.0, &n.name, 13.0, TEXT);
        let (word, color) = self.stand(on);
        line(ui, at + vec2(0.0, 18.0), 90.0, word, 11.0, color);
        let earned = self.earned(on);
        let text = format!("{} a month", money(earned));
        let color = if earned >= 0.0 { DIM } else { BAD };
        let at = rect.right_top() + vec2(-9.0, 25.0);
        let font = FontId::proportional(11.0);
        ui.painter()
            .text(at, egui::Align2::RIGHT_TOP, text, font, color);
        if self
            .game
            .offers
            .iter()
            .any(|o| (o.from, o.to) == (on, PLAYER))
        {
            let at = rect.right_top() + vec2(-14.0, 14.0);
            ui.painter().circle_filled(at, 4.0, WARN);
        }
        if r.clicked() {
            self.embassy.nation = Some(on);
            self.embassy.sure = false;
        }
    }

    /// What we got out of trade with a nation last month, or so far in the first.
    fn earned(&self, on: u8) -> f64 {
        let l = self.ledger(PLAYER, on);
        l.profit + l.tariffs
    }

    fn ledger(&self, me: u8, them: u8) -> Ledger {
        let first = self.game.day() < 30;
        let side = self.game.side(me, them);
        side.map_or(Ledger::default(), |s| if first { s.now } else { s.last })
    }

    fn standing(&mut self, ui: &mut Ui, on: u8) {
        let g = &self.game;
        let n = &g.nations[on as usize];
        let (name, color) = (n.name.clone(), rgb(n.color));
        let (theirs, ours) = (g.trust(on, PLAYER), g.trust(PLAYER, on));
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(11.0), Sense::hover());
            ui.painter().rect_filled(dot, 1.0, color);
            title(ui, &name);
            right(ui, |ui| {
                if ui.button("Show on map").clicked() {
                    self.embassy.open = false;
                    self.go_to(self.game.seat(on), 10.0);
                }
                if ui.button("Spies").clicked() {
                    self.embassy.open = false;
                    self.show_desk(on);
                }
            });
        });
        let g = &self.game;
        let (word, color) = self.stand(on);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            tag(ui, word, color);
            for t in g.treaties(PLAYER, on) {
                tag(ui, t.kind.name(), GOOD);
            }
            if g.side(PLAYER, on).is_some_and(|s| s.cause > g.day()) {
                tag(ui, "You have a reason for war", WARN);
            }
        });
        ui.add_space(4.0);
        let mut why =
            "What they think of you moves by itself towards the sum of these.\n".to_owned();
        let rest = g.rest_parts(on, PLAYER);
        for (name, v) in &rest {
            why += &format!("\n{v:+.0}  {name}");
        }
        why += &format!("\n{:+.0}  Where it comes to rest", total(&rest));
        for (what, v) in [
            ("Their trust in you", theirs),
            ("Your people's trust in them", ours),
        ] {
            let (rect, r) =
                ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
            line(ui, rect.min, 190.0, what, 13.0, DIM);
            let bar = Rect::from_min_max(
                rect.min + vec2(195.0, 7.0),
                rect.right_top() + vec2(-48.0, 14.0),
            );
            let p = ui.painter();
            p.rect_filled(bar, 1.0, BACK);
            let mid = bar.center().x;
            let end = mid + bar.width() * 0.5 * (v as f32 / 100.0);
            let part = Rect::from_x_y_ranges(mid.min(end)..=mid.max(end), bar.y_range());
            let color = if v < 0.0 { BAD } else { GOOD };
            p.rect_filled(part, 1.0, color);
            p.vline(mid, bar.expand(2.0).y_range(), Stroke::new(1.0, DIM));
            let font = FontId::monospace(12.5);
            let at = rect.right_top() + vec2(0.0, 2.0);
            p.text(at, egui::Align2::RIGHT_TOP, format!("{v:+.0}"), font, TEXT);
            r.on_hover_text(&why);
        }
        let notes = g
            .side(PLAYER, on)
            .map(|s| s.notes.clone())
            .unwrap_or_default();
        for (day, text, by) in notes.iter().take(4) {
            ui.horizontal(|ui| {
                let ago = match g.day() - day {
                    0 => "today".to_owned(),
                    1 => "yesterday".to_owned(),
                    d => format!("{d} days ago"),
                };
                ui.label(
                    RichText::new(format!("{by:+.0}"))
                        .monospace()
                        .color(match by {
                            b if *b < 0.0 => BAD,
                            _ => GOOD,
                        }),
                );
                ui.label(RichText::new(text).small());
                ui.label(RichText::new(ago).small().color(DIM));
            });
        }
    }

    fn trade_books(&mut self, ui: &mut Ui, on: u8) {
        let month = if self.game.day() < 30 {
            "this month"
        } else {
            "last month"
        };
        section(ui, &format!("Trade, {month}"));
        let (mine, theirs) = (self.ledger(PLAYER, on), self.ledger(on, PLAYER));
        egui::Grid::new("books")
            .num_columns(3)
            .spacing(vec2(26.0, 5.0))
            .show(ui, |ui| {
                for head in ["", "You", "Them"] {
                    ui.label(RichText::new(head).small().color(DIM));
                }
                ui.end_row();
                let rows: [(&str, &str, Of); 4] = [
                    (
                        "Sold there",
                        "Worth of goods brought in, and of flights",
                        |l| l.sales,
                    ),
                    ("State profit", "After buying, transport and tariffs", |l| {
                        l.profit
                    }),
                    ("Company profit", "What private companies earned", |l| {
                        l.firms
                    }),
                    ("Tariffs taken", "From the other side's merchants", |l| {
                        l.tariffs
                    }),
                ];
                for (name, hint, of) in rows {
                    ui.label(name).on_hover_text(hint);
                    for l in [&mine, &theirs] {
                        let v = of(l);
                        let color = if v < -0.5 { BAD } else { TEXT };
                        ui.label(RichText::new(money(v)).monospace().color(color));
                    }
                    ui.end_row();
                }
            });
        let g = &self.game;
        let cut = g.trade_cut(PLAYER, on) * 100.0;
        let (text, color) = if g.embargo(PLAYER, on) {
            ("An embargo stops all trade between you.".to_owned(), BAD)
        } else if cut > 0.0 {
            let text =
                format!("The war cuts {cut:.0}% of the trade between you, and more with time.");
            (text, BAD)
        } else if g.has_treaty(PLAYER, on, Treaty::Trade) {
            let t = g.tariff(on, PLAYER) * 100.0;
            (format!("Your deal keeps tariffs at {t:.0}%."), GOOD)
        } else {
            let t = g.tariff(on, PLAYER) * 100.0;
            (
                format!("Tariffs take {t:.0}% of every sale. A trade deal lowers them."),
                DIM,
            )
        };
        ui.label(RichText::new(text).small().color(color));
        let own = |c: u32| g.cities.get(c as usize).map(|c| c.owner);
        let between = |l: &&dl_sim::game::Lane| {
            let ends = (own(l.a), own(l.b));
            ends == (Some(PLAYER), Some(on)) || ends == (Some(on), Some(PLAYER))
        };
        let count = |mode| {
            g.lanes
                .iter()
                .filter(between)
                .filter(|l| l.mode == mode)
                .count()
        };
        use dl_sim::content::Mode;
        let (sea, road, air) = (count(Mode::Sea), count(Mode::Road), count(Mode::Air));
        let text = format!("Routes between you: {sea} by sea, {road} by road, {air} by air.");
        ui.label(RichText::new(text).small().color(DIM));
    }

    fn nation_state(&mut self, ui: &mut Ui, on: u8) {
        section(ui, "State of the nation");
        let g = &self.game;
        let n = &g.nations[on as usize];
        let cities = || g.cities.iter().filter(|c| c.owner == on);
        let count = cities().count();
        let people_there: f64 = cities().map(|c| c.population).sum();
        let mood =
            cities().map(|c| c.happiness * c.population).sum::<f64>() / people_there.max(0.1);
        let capital = g
            .cities
            .get(n.capital as usize)
            .map_or("", |c| c.name.as_str());
        row(ui, "Capital", capital);
        row(ui, "Land", format!("{} cells, {count} cities", n.cells));
        row(ui, "People", people(people_there));
        let word = match mood {
            m if m < 0.35 => ("Unrest", BAD),
            m if m < 0.5 => ("Uneasy", WARN),
            _ => ("Content", GOOD),
        };
        row(ui, "Mood", RichText::new(word.0).color(word.1));
        let edge = g.strength(on) / g.strength(PLAYER);
        let (text, color) = match edge {
            e if e < 0.55 => ("Much weaker than yours", GOOD),
            e if e < 0.85 => ("Weaker than yours", GOOD),
            e if e < 1.2 => ("About as strong as yours", WARN),
            e if e < 1.8 => ("Stronger than yours", BAD),
            _ => ("Much stronger than yours", BAD),
        };
        row(ui, "Forces", RichText::new(text).color(color));
        // Spies find out about money and science.
        let net = g.agency(PLAYER).network(on).depth;
        let text = match net > 0.3 {
            true => format!(
                "{}, {} a month",
                money(n.money),
                money(n.last_month.running())
            ),
            false => "Needs a network of 30%".into(),
        };
        row(ui, "Treasury", text);
        let known = |s: &dl_sim::tech::Science| s.known.iter().filter(|k| **k).count();
        let text = match net > 0.3 {
            true => {
                let (a, b) = (
                    known(&n.science),
                    known(&g.nations[PLAYER as usize].science),
                );
                format!("{a} technologies, you have {b}")
            }
            false => "Needs a network of 30%".into(),
        };
        row(ui, "Science", text);
        row(ui, "Your spies there", format!("{:.0}% deep", net * 100.0));
        let names = |all: Vec<u8>| {
            let all = all.iter().map(|&e| g.nations[e as usize].name.as_str());
            all.collect::<Vec<_>>().join(", ")
        };
        let others = 0..g.nations.len() as u8;
        let allies: Vec<u8> = others
            .filter(|&o| g.has_treaty(on, o, Treaty::Alliance))
            .collect();
        if !allies.is_empty() {
            ui.label(RichText::new(format!("Allied with {}", names(allies))).color(ACCENT));
        }
        let foes = g.enemies(on);
        if !foes.is_empty() {
            ui.label(RichText::new(format!("At war with {}", names(foes))).color(WARN));
        }
    }

    /// Offers that wait for an answer.
    fn letters_from(&mut self, ui: &mut Ui, on: u8) {
        let offers = self.game.offers.clone();
        for o in offers.iter().filter(|o| (o.from, o.to) == (on, PLAYER)) {
            let a = self.game.content.rules.diplomacy.acts[o.act].clone();
            section(ui, "They offer");
            ui.label(RichText::new(&a.name).color(Color32::WHITE));
            ui.label(RichText::new(&a.about).small().color(DIM));
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Accept").color(GOOD)).clicked() {
                    self.send(Command::Diplomacy {
                        nation: on,
                        act: o.act,
                    });
                }
                if ui.button("Turn down").clicked() {
                    self.send(Command::Decline { nation: on });
                }
                let left = o.until.saturating_sub(self.game.day());
                ui.label(
                    RichText::new(format!("{left} days to answer"))
                        .small()
                        .color(DIM),
                );
            });
        }
    }

    fn steps_towards(&mut self, ui: &mut Ui, on: u8) {
        let acts = self.game.content.rules.diplomacy.acts.clone();
        let war = self
            .game
            .wars
            .iter()
            .find(|w| w.between(PLAYER, on))
            .cloned();
        section(ui, "Calm things down");
        if let Some(w) = &war {
            let days = self.game.day() - w.since;
            let text = format!("At war for {days} days, {} units lost", w.lost);
            ui.label(RichText::new(text).color(WARN));
            let text = match w.offer {
                Some(o) if o == on => "Accept peace",
                _ => "Offer peace",
            };
            if primary(ui, text, vec2(150.0, 28.0)).clicked()
                && self.send(Command::OfferPeace { nation: on })
            {
                self.say("Peace", Tone::Good);
            }
            let text = "They listen after 45 days, unless they are clearly winning.";
            ui.label(RichText::new(text).small().color(DIM));
        } else {
            for (i, a) in acts.iter().enumerate().filter(|a| !a.1.harsh()) {
                // Only while there is one to lift.
                let embargo = self.game.side(PLAYER, on).is_some_and(|s| s.embargo);
                if a.effect == Effect::LiftEmbargo && !embargo {
                    continue;
                }
                self.act_card(ui, on, i, a);
            }
        }
        if war.is_some() {
            return;
        }
        ui.add_space(4.0);
        section(ui, "Put pressure on");
        for (i, a) in acts.iter().enumerate().filter(|a| a.1.harsh()) {
            self.act_card(ui, on, i, a);
        }
        let g = &self.game;
        let pact = g.has_treaty(PLAYER, on, Treaty::Pact);
        let reason = g.side(PLAYER, on).is_some_and(|s| s.cause > g.day());
        let text = match (pact, reason) {
            (true, _) => "It breaks your pact, and everyone will remember",
            (_, true) => "You have a reason, so others will accept it",
            _ => "Without a reason, all others trust you less. It halves your trade at once",
        };
        ui.horizontal(|ui| {
            if !self.embassy.sure {
                let b = Button::new(RichText::new("Declare war").color(BAD));
                if ui.add(b).on_hover_text(text).clicked() {
                    self.embassy.sure = true;
                }
                return;
            }
            let b = Button::new(RichText::new("Yes, to war").color(Color32::WHITE)).fill(BAD);
            if ui.add(b).clicked() {
                self.embassy.sure = false;
                self.send(Command::DeclareWar { nation: on });
            }
            if ui.button("No").clicked() {
                self.embassy.sure = false;
            }
        });
        ui.label(RichText::new(text).small().color(DIM));
        let signed: Vec<Treaty> = self.game.treaties(PLAYER, on).map(|t| t.kind).collect();
        if !signed.is_empty() {
            section(ui, "Treaties");
        }
        for treaty in signed {
            ui.horizontal(|ui| {
                ui.label(treaty.name());
                right(ui, |ui| {
                    let hint = "They will trust you less";
                    if ui.small_button("End").on_hover_text(hint).clicked() {
                        self.send(Command::EndTreaty { nation: on, treaty });
                    }
                });
            });
        }
    }

    /// One step: what it does, what it costs, and whether they would agree.
    fn act_card(&mut self, ui: &mut Ui, on: u8, act: usize, a: &dl_sim::diplomacy::Act) {
        let can = self.game.can_act(PLAYER, on, act);
        let agree = self.game.would_agree(PLAYER, on, a);
        let ok = can.is_ok() && agree.is_ok();
        let size = vec2(ui.available_width(), 45.0);
        let sense = if ok { Sense::click() } else { Sense::hover() };
        let (rect, r) = ui.allocate_exact_size(size, sense);
        let hot = ok && r.hovered();
        let edge = Stroke::new(1.0, if hot { ACCENT } else { EDGE });
        let fill = if ok { RAISED } else { PANEL };
        ui.painter().rect(rect, 2.0, fill, edge, StrokeKind::Inside);
        let at = rect.min + vec2(9.0, 5.0);
        let color = if ok { Color32::WHITE } else { DIM };
        line(ui, at, size.x - 130.0, &a.name, 13.0, color);
        let (text, color) = match (&can, &agree) {
            (Err(e), _) => (e.as_str(), DIM),
            (_, Err(e)) => (e.as_str(), WARN),
            _ => (a.about.as_str(), DIM),
        };
        line(ui, at + vec2(0.0, 19.0), size.x - 18.0, text, 11.0, color);
        let price = if a.cost > 0.0 {
            money(a.cost)
        } else {
            String::new()
        };
        let side = format!("{price}  trust {:+.0}", a.trust);
        let font = FontId::monospace(11.0);
        let at = rect.right_top() + vec2(-9.0, 7.0);
        let color = if a.harsh() { BAD } else { GOOD };
        ui.painter()
            .text(at, egui::Align2::RIGHT_TOP, side, font, color);
        let r = r.on_hover_text(format!("{}\n{text}", a.about));
        if r.clicked() {
            self.send(Command::Diplomacy { nation: on, act });
        }
    }
}
