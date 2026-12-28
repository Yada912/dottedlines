//! The panels around the map.

use crate::forces::Tab;
use crate::menu::save_list;
use crate::play::{Exit, Play, Select, Tool};
use crate::style::*;
use dl_sim::NONE;
use dl_sim::content::Role;
use dl_sim::game::{Command, NOBODY, PLAYER, Place, Tone, Upgrade};
use dl_sim::units::Order;
use egui::{
    Align2, Color32, Context, FontId, Response, RichText, Sense, Shape, Stroke, Ui, Vec2, pos2,
    vec2,
};

pub const SIDE: f32 = 300.0;

fn tone(t: Tone) -> Color32 {
    match t {
        Tone::Info => TEXT,
        Tone::Good => GOOD,
        Tone::Bad => BAD,
    }
}

pub fn date(first: u32, day: u64) -> String {
    const MONTHS: [(&str, u64); 12] = [
        ("Jan", 31),
        ("Feb", 28),
        ("Mar", 31),
        ("Apr", 30),
        ("May", 31),
        ("Jun", 30),
        ("Jul", 31),
        ("Aug", 31),
        ("Sep", 30),
        ("Oct", 31),
        ("Nov", 30),
        ("Dec", 31),
    ];
    let (year, mut left) = (first as u64 + day / 365, day % 365);
    for (name, days) in MONTHS {
        if left < days {
            return format!("{:02} {name}, year {year}", left + 1);
        }
        left -= days;
    }
    unreachable!("the months add up to 365 days")
}

impl Play {
    pub fn hud(&mut self, ctx: &Context, map: &Response) {
        self.top_bar(ctx);
        if self.tool == Tool::Land {
            self.landing(ctx);
        } else if self.screen_open() {
            if self.lab.open {
                self.lab(ctx);
            } else if self.embassy.open {
                self.embassy(ctx);
            } else if self.office.open {
                self.office(ctx);
            } else if self.command.open {
                self.command_room(ctx);
            } else {
                self.desk(ctx);
            }
            self.show_notice(ctx);
            if self.menu_open {
                self.game_menu(ctx);
            }
            return;
        } else {
            self.side(ctx);
            self.guide(ctx);
            self.news(ctx);
            self.bottom_bar(ctx);
        }
        self.weather_panel(ctx);
        self.readout(ctx);
        self.pointer_hint(map);
        self.show_notice(ctx);
        if self.menu_open {
            self.game_menu(ctx);
        }
    }

    fn top_bar(&mut self, ctx: &Context) {
        let n = self.game.nations[PLAYER as usize].clone();
        let mine = |c: &&dl_sim::game::City| c.owner == PLAYER;
        let population: f64 = self
            .game
            .cities
            .iter()
            .filter(mine)
            .map(|c| c.population)
            .sum();
        panel(ctx, "top", Align2::CENTER_TOP, vec2(0.0, 10.0), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                if ui.button("Menu").clicked() {
                    self.open_menu();
                }
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(11.0), Sense::hover());
                ui.painter().rect_filled(dot, 1.0, rgb(n.color));
                ui.label(
                    RichText::new(&n.name)
                        .font(FontId::new(14.0, bold()))
                        .color(Color32::WHITE),
                );
                figure(
                    ui,
                    "Treasury",
                    RichText::new(money(n.money)).color(if n.money < 0.0 { BAD } else { TEXT }),
                );
                figure(ui, "Per month", gain(n.last_month.running()))
                    .on_hover_text("Last month's income and running costs, without new building");
                figure(ui, "People", RichText::new(people(population)));
                figure(ui, "Land", RichText::new(format!("{} cells", n.cells)));
                ui.separator();
                let whole = date(self.game.start_year, self.game.day());
                let (day, year) = whole.split_once(", year ").unwrap_or((&whole, ""));
                let hour = self.game.tick % 24;
                let text = RichText::new(format!("{day} {hour:02}:00"));
                let day = figure(ui, &format!("Year {year}"), text);
                if self.lagging {
                    day.on_hover_text("This computer can't run the game any faster");
                }
                self.speed_buttons(ui);
                ui.separator();
                if self.tool != Tool::Land {
                    let mut open = self.office.open;
                    let on = self.game.nations[PLAYER as usize].policy.autopilot();
                    let text = match on {
                        true => RichText::new("Autopilot").color(GOOD),
                        false => RichText::new("Nation"),
                    };
                    let hint = "Autopilot, focus of the nation and national taxes (Y)";
                    let r = ui.toggle_value(&mut open, text).on_hover_text(hint);
                    if r.clicked() {
                        self.open_office(open);
                    }
                    let mut open = self.command.open;
                    let hint = "Areas of operation, army, navy and air force (U)";
                    let r = ui.toggle_value(&mut open, "Military").on_hover_text(hint);
                    if r.clicked() {
                        self.open_command(open);
                    }
                    self.lab_button(ui);
                    let mut open = self.desk.open;
                    let hint = "Networks, espionage and sabotage (I)";
                    let r = ui.toggle_value(&mut open, "Spies").on_hover_text(hint);
                    if r.clicked() {
                        self.open_desk(open);
                    }
                    let mut open = self.embassy.open;
                    let text = match self.letters() {
                        true => RichText::new("Diplomacy •").color(WARN),
                        false => RichText::new("Diplomacy"),
                    };
                    let hint = "Trade, treaties and the state of other nations (O)";
                    let r = ui.toggle_value(&mut open, text).on_hover_text(hint);
                    if r.clicked() {
                        self.open_embassy(open);
                    }
                }
                ui.menu_button("Map", |ui| {
                    if self.game.world.grid.is_globe() {
                        let globe = self.camera.is_globe();
                        let text = if globe { "Flat map (M)" } else { "Globe (M)" };
                        if ui.button(text).clicked() {
                            self.camera.toggle();
                        }
                    }
                    ui.checkbox(&mut self.political, "Colours of nations (N)");
                    ui.checkbox(&mut self.coverage, "Reach of your radars (B)");
                    ui.checkbox(&mut self.night, "Day and night");
                    ui.checkbox(&mut self.show_plans, "Plans, and what is being raised");
                    let mut open = self.weather_open;
                    let hint = "Clouds, temperature, rain and sea ice (K)";
                    let r = ui.checkbox(&mut open, "Weather").on_hover_text(hint);
                    if r.clicked() {
                        self.toggle_weather();
                    }
                });
            });
        });
    }

    /// Opens the technology screen, with the progress of research under it.
    fn lab_button(&mut self, ui: &mut Ui) {
        let mut open = self.lab.open;
        let r = ui.toggle_value(&mut open, "Technology");
        let science = self.game.science(PLAYER);
        let first = science.projects.first().copied();
        if let Some(p) = first {
            let low = r.rect.left_bottom() + vec2(4.0, -4.0);
            let wide = (r.rect.width() - 8.0) * p.done as f32;
            let full = egui::Rect::from_min_size(low, vec2(wide, 2.0));
            ui.painter().rect_filled(full, 0.0, WARN);
        }
        let text = match first {
            Some(p) => {
                let name = &self.game.content.techs[p.tech].name;
                format!(
                    "Research, unit designs and divisions (L)\n{name}: {:.0}%",
                    p.done * 100.0
                )
            }
            None => "Research, unit designs and divisions (L)".into(),
        };
        if r.on_hover_text(text).changed() {
            self.open_lab(open);
        }
    }

    fn speed_buttons(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = 3.0;
        let started = self.game.nations[PLAYER as usize].started;
        for s in 0..=5usize {
            let width = 26.0 + 5.0 * s.saturating_sub(1) as f32;
            let sense = if started {
                Sense::click()
            } else {
                Sense::hover()
            };
            let (rect, r) = ui.allocate_exact_size(vec2(width.min(40.0), 24.0), sense);
            let on = self.speed == s && started;
            let style = ui.style().interact_selectable(&r, on);
            ui.painter().rect(
                rect,
                2.0,
                style.bg_fill,
                style.bg_stroke,
                egui::StrokeKind::Inside,
            );
            let color = if started { style.fg_stroke.color } else { EDGE };
            let c = rect.center();
            if s == 0 {
                for x in [-3.0, 3.0] {
                    let bar = egui::Rect::from_center_size(c + vec2(x, 0.0), vec2(2.6, 10.0));
                    ui.painter().rect_filled(bar, 0.0, color);
                }
            } else {
                for i in 0..s {
                    let x =
                        c.x + (i as f32 - (s as f32 - 1.0) / 2.0) * if s > 4 { 5.6 } else { 6.5 };
                    let tri = vec![
                        pos2(x - 2.8, c.y - 4.6),
                        pos2(x + 3.4, c.y),
                        pos2(x - 2.8, c.y + 4.6),
                    ];
                    ui.painter()
                        .add(Shape::convex_polygon(tri, color, Stroke::NONE));
                }
            }
            let hint = if s == 0 {
                "Pause (space)".into()
            } else {
                let hours = self.game.content.rules.hours_per_second[s - 1];
                let hours = hours / 2f64.powi(self.slow as i32);
                match hours < 1.0 {
                    true => format!("{:.0} minutes per second ({s})", hours * 60.0),
                    false => format!("{hours} hours per second ({s})"),
                }
            };
            if r.on_hover_text(hint).clicked() {
                self.set_speed(s);
            }
        }
        let name = |slow: u32| match slow {
            0 => "Full".to_owned(),
            n => format!("1/{}", 1 << n),
        };
        let text = RichText::new(name(self.slow)).color(if self.slow > 0 { WARN } else { TEXT });
        let b = egui::Button::new(text).min_size(vec2(38.0, 24.0));
        let r = egui::containers::menu::MenuButton::from_button(b).ui(ui, |ui| {
            for slow in 0..4 {
                let b = egui::Button::selectable(self.slow == slow, format!("{} time", name(slow)));
                if ui.add(b.min_size(vec2(90.0, 24.0))).clicked() {
                    self.slow = slow;
                    ui.close();
                }
            }
        });
        r.0.on_hover_text("Slow every speed down (minus and plus)");
    }

    fn landing(&mut self, ctx: &Context) {
        panel(ctx, "land", Align2::CENTER_BOTTOM, vec2(0.0, -24.0), |ui| {
            ui.set_width(430.0);
            title(ui, "Choose where to land");
            ui.label(
                RichText::new(
                    "Turn the map and click a spot. A fertile coast is a strong start: ports \
                     bring trade. Coloured diamonds mark deposits when you zoom in.",
                )
                .color(DIM),
            );
            ui.add_space(4.0);
            if ui.button("Show me a good spot").clicked()
                && let Some(cell) = self.game.suggest_start()
            {
                self.go_to(cell, 16.0);
                self.suggested = Some(cell);
            }
        });
    }

    fn side(&mut self, ctx: &Context) {
        let at = Align2::RIGHT_TOP;
        let height = ctx.content_rect().height() - 210.0;
        panel(ctx, "side", at, vec2(-12.0, 70.0), |ui| {
            ui.set_width(SIDE);
            egui::ScrollArea::vertical()
                .max_height(height)
                .min_scrolled_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    // Leaves room for the scroll bar.
                    ui.set_width(SIDE - 20.0);
                    match self.selected {
                        Some(Select::City(c)) => self.city(ui, c),
                        Some(Select::Province(p)) => self.province(ui, p),
                        Some(Select::Lane(l)) => self.route(ui, l),
                        Some(Select::Track(t)) => self.track(ui, t),
                        Some(Select::Site(b)) => self.site(ui, b),
                        Some(Select::Vehicle(v)) => self.vehicle(ui, v),
                        Some(Select::Units) => self.units_panel(ui),
                        Some(Select::Contact(c)) => self.contact(ui, c),
                        Some(Select::Point(p)) => self.point(ui, p),
                        Some(Select::Firm(f)) => self.company(ui, f),
                        None => {
                            self.tabs(ui);
                            match self.tab {
                                Tab::Economy => self.nation(ui),
                                Tab::Companies => self.companies(ui),
                                Tab::Forces => self.forces(ui),
                                Tab::World => self.world_tab(ui),
                            }
                        }
                    }
                });
        });
    }

    fn nation(&mut self, ui: &mut Ui) {
        self.government_line(ui);
        self.income(ui);

        section(ui, "Automation");
        let mut roads = self.game.nations[PLAYER as usize].auto_roads;
        if ui
            .checkbox(&mut roads, "Build roads between cities")
            .changed()
        {
            self.send(Command::AutoRoads { on: roads });
        }

        section(ui, "Your cities");
        let mut mine: Vec<u32> = (0..self.game.cities.len() as u32)
            .filter(|&c| self.game.cities[c as usize].owner == PLAYER)
            .collect();
        if mine.is_empty() {
            ui.label(RichText::new("None yet").color(DIM));
        }
        mine.sort_by(|&a, &b| {
            let of = |c: u32| self.game.cities[c as usize].population;
            of(b).total_cmp(&of(a))
        });
        for c in mine {
            let city = &self.game.cities[c as usize];
            let (name, cell) = (city.name.clone(), city.cell);
            let mood = mood_color(city.happiness);
            let size = people(city.population);
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 3.5, mood);
                if ui.link(RichText::new(name).color(TEXT)).clicked() {
                    self.selected = Some(Select::City(c));
                    self.go_to(cell, 14.0);
                }
                right(ui, |ui| ui.monospace(size));
            });
        }
    }

    /// Neighbours that can become part of this city.
    fn merge_buttons(&mut self, ui: &mut Ui, id: u32) {
        let g = &self.game;
        let r = &g.content.rules.city;
        let at = g.cities[id as usize].cell;
        let near = (0..g.cities.len() as u32).filter(|&c| {
            let x = &g.cities[c as usize];
            c != id && x.owner == PLAYER && g.world.grid.dist(x.cell, at) <= r.merge_distance + 0.3
        });
        let all: Vec<(u32, String, Result<(), String>)> = near
            .map(|c| (c, g.cities[c as usize].name.clone(), g.can_merge(c, id)))
            .collect();
        for (city, name, ok) in all {
            let b = egui::Button::new(format!("Take in {name}"));
            let hint = "The two become one city, with the people and buildings of both";
            let r = ui.add_enabled(ok.is_ok(), b).on_hover_text(hint);
            let r = r.on_disabled_hover_text(ok.err().unwrap_or_default());
            if r.clicked() {
                self.send(Command::Merge { city, into: id });
                return;
            }
        }
    }

    fn city(&mut self, ui: &mut Ui, id: u32) {
        let c = self.game.cities[id as usize].clone();
        let mine = c.owner == PLAYER;
        ui.horizontal(|ui| {
            if let Some((_, text)) = self.rename.as_mut().filter(|r| r.0 == id) {
                let r = ui.add(
                    egui::TextEdit::singleline(text)
                        .desired_width(170.0)
                        .char_limit(24),
                );
                r.request_focus();
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) || r.clicked_elsewhere() {
                    let name = std::mem::take(text);
                    self.rename = None;
                    self.send(Command::RenameCity { city: id, name });
                }
            } else {
                title(ui, &c.name);
                if mine {
                    right(ui, |ui| {
                        if ui.small_button("Rename").clicked() {
                            self.rename = Some((id, c.name.clone()));
                        }
                    });
                }
            }
        });
        let n = &self.game.nations[c.owner as usize];
        let ranks = &self.game.content.rules.city.ranks;
        let rank = self.game.city_rank(&c);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let what = format!("{} of", ranks[rank].name);
            let next = match ranks.get(rank + 1) {
                Some(r) => format!(
                    "Its centre makes it a {} at size {}",
                    r.name.to_lowercase(),
                    r.size
                ),
                None => "It can't get any grander".into(),
            };
            ui.label(what).on_hover_text(next);
            ui.label(RichText::new(&n.name).color(rgb(n.color)));
        });
        let room = c.housing(&self.game.content);
        row(
            ui,
            "People",
            format!("{} of {}", people(c.population), people(room)),
        )
        .on_hover_text("Raise the size of its centre to house more");
        row(ui, "Province", format!("{} cells", c.cells));
        if mine {
            self.capital_line(ui, id);
            self.merge_buttons(ui, id);
        }
        meter(
            ui,
            "Happiness",
            c.happiness,
            mood_color(c.happiness),
            &causes(
                "Happy cities grow and have less crime",
                &self.game.mood_parts(&c),
            ),
        );
        meter(
            ui,
            "Wealth",
            c.power,
            level_color(c.power / 1.3),
            &causes(
                "What people can pay. It raises taxes, happiness, travel and the demand for goods",
                &self.game.power_parts(&c),
            ),
        );
        meter(
            ui,
            "Work",
            self.game.employment(&c),
            level_color(self.game.employment(&c)),
            &format!(
                "{} of the {} who want work have it. Factories give the most work",
                people(
                    self.game
                        .jobs(&c)
                        .min(c.population * self.game.content.rules.market.workers)
                ),
                people(c.population * self.game.content.rules.market.workers)
            ),
        );
        meter(
            ui,
            "Food",
            c.food_met,
            level_color(c.food_met),
            "How much of the food people want they get",
        );
        meter(
            ui,
            "Comforts",
            c.comfort_met,
            level_color(c.comfort_met),
            "How much of the other goods people want they get. Comfort also raises tax income.",
        );
        meter(
            ui,
            "Crime",
            c.crime,
            level_color(1.0 - c.crime * 3.0),
            &causes(
                "Costs taxes, cargo and happiness",
                &self.game.crime_parts(&c),
            ),
        );

        if mine {
            self.rule_meter(ui, id);
            self.work_list(ui, &[id]);
            section(ui, "Policy");
            // Whole numbers, so that showing a value never counts as changing it.
            let percent = |v: f64| (v * 100.0).round() as i32;
            let (mut tax, mut guard) = (percent(c.tax), percent(c.security));
            ui.horizontal(|ui| {
                label(ui, 62.0, "Tax");
                let slider = egui::Slider::new(&mut tax, 0..=60).suffix("%");
                let r = ui.add(slider);
                let r = self.what_if(r, &c, "Tax", c.tax, |c, v| c.tax = v.min(0.6));
                if r.changed() {
                    self.send(Command::SetTax {
                        city: id,
                        tax: tax as f64 / 100.0,
                    });
                }
            });
            ui.horizontal(|ui| {
                label(ui, 62.0, "Security");
                let slider = egui::Slider::new(&mut guard, 0..=100).suffix("%");
                let r = ui.add(slider);
                let r = self.what_if(r, &c, "Security", c.security, |c, v| c.security = v);
                if r.changed() {
                    self.send(Command::SetSecurity {
                        city: id,
                        security: guard as f64 / 100.0,
                    });
                }
            });
            ui.horizontal(|ui| {
                label(ui, 62.0, "National");
                let text = format!("Pays {:.0}% of the national rates", c.local * 100.0);
                let hint = "Sales tax, property tax, and which cities get relief";
                if ui.link(text).on_hover_text(hint).clicked() {
                    self.show_taxes();
                }
            });
            let mut auto = c.auto;
            if ui
                .checkbox(&mut auto, "Adjust these automatically")
                .on_hover_text("Moving a slider turns this off")
                .changed()
            {
                self.send(Command::SetAuto { city: id, auto });
            }
        }
        self.buildings(ui, &c, mine);
        self.city_roads(ui, id, mine);

        section(ui, "Goods");
        egui::Grid::new("goods")
            .num_columns(4)
            .spacing(vec2(12.0, 3.0))
            .show(ui, |ui| {
                for head in ["", "Stock", "Per day", "Price"] {
                    ui.label(RichText::new(head).color(DIM).small());
                }
                ui.end_row();
                for (g, good) in self.game.content.goods.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                        ui.painter()
                            .circle_filled(dot.center(), 3.5, rgb(good.color));
                        ui.label(&good.name);
                    });
                    ui.monospace(format!("{:.0}", c.stock[g]));
                    let net = c.made[g] - c.used[g];
                    let color = if net < -0.05 {
                        BAD
                    } else if net > 0.05 {
                        GOOD
                    } else {
                        DIM
                    };
                    ui.monospace(RichText::new(format!("{net:+.1}")).color(color));
                    ui.monospace(format!("${:.0}", self.game.price(&c, g)));
                    ui.end_row();
                }
            });

        if mine {
            section(ui, "Province");
            let hint = "Its borders, and what it does by itself. Or click its land on the map";
            if ui.button("Open province").on_hover_text(hint).clicked() {
                self.selected = Some(Select::Province(c.seat));
            }
        }
    }

    fn buildings(&mut self, ui: &mut Ui, c: &dl_sim::game::City, mine: bool) {
        section(ui, "Buildings");
        for b in &c.buildings {
            let kind = self.game.content.buildings[b.kind].clone();
            ui.horizontal(|ui| {
                ui.label(RichText::new(&kind.name).color(Color32::WHITE));
                right(ui, |ui| {
                    if b.size > 0 {
                        ui.monospace(format!("{} / {}", b.size, b.facilities))
                            .on_hover_text("Size / facilities");
                    }
                });
            });
            if mine {
                self.owner_line(ui, b.id);
            }
            for w in &b.work {
                let text = match (b.size, w.upgrade) {
                    (0, _) => "Building",
                    (_, Upgrade::Size) => "Growing",
                    (_, Upgrade::Facilities) => "Improving",
                };
                let left = ((w.days - w.done) / c.work_speed().max(0.01)).max(1.0);
                ui.add(
                    egui::ProgressBar::new((w.done / w.days) as f32)
                        .desired_height(16.0)
                        .corner_radius(1.0)
                        .fill(Color32::from_rgb(122, 92, 40))
                        .text(
                            RichText::new(format!("{text}, {left:.0} days left"))
                                .small()
                                .color(TEXT),
                        ),
                );
            }
            ui.add_space(2.0);
        }
        if mine {
            let text = "Upgrade them and add more in the bar below.";
            ui.label(RichText::new(text).small().color(DIM));
        }
    }

    fn route(&mut self, ui: &mut Ui, id: u32) {
        let Some(l) = self.game.lane(id).cloned() else {
            self.selected = None;
            return;
        };
        title(ui, Play::mode_name(l.mode));
        for c in [l.a, l.b] {
            let city = &self.game.cities[c as usize];
            let (name, cell) = (city.name.clone(), city.cell);
            if ui.link(name).clicked() {
                self.selected = Some(Select::City(c));
                self.go_to(cell, 12.0);
            }
        }
        let km = l.path.len() as f64 * self.game.world.cell_km as f64;
        row(ui, "Length", format!("{km:.0} km"));
        if l.built < 1.0 {
            meter(ui, "Built", l.built, WARN, "Vehicles start once it is done");
        } else if l.mode == dl_sim::content::Mode::Road {
            self.road_upgrade(ui, id, l.level, l.rise);
        }
        let ends = |a: u32, b: u32| (a == l.a && b == l.b) || (a == l.b && b == l.a);
        let traffic = self
            .game
            .vehicles
            .iter()
            .filter(|v| match &v.place {
                Place::Moving { path, to, .. } => {
                    let far = [l.path[0], l.path[l.path.len() - 1]];
                    let from = if *to == l.a { l.b } else { l.a };
                    ends(from, *to) && far.contains(&path[0])
                }
                _ => false,
            })
            .count();
        row(ui, "On the way", format!("{traffic}"));
        self.route_guard(ui, id);
        if self.game.icebound(&l) {
            let text =
                "Closed by sea ice. It opens again when the ice melts, or behind an icebreaker";
            ui.label(RichText::new(text).color(WARN));
        } else if l.path.iter().any(|&c| self.game.has_channel(c)) {
            let text = "Harbour icebreakers keep this route open. Ships are slower in the ice";
            ui.label(RichText::new(text).color(DIM));
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Drag the line to move this route. Drag a waypoint to change it, or \
                 right-click one to remove it.",
            )
            .color(DIM),
        );
        ui.horizontal(|ui| {
            let ready = !l.via.is_empty();
            if ui
                .add_enabled(ready, egui::Button::new("Automatic route"))
                .clicked()
            {
                self.send(Command::RouteVia {
                    lane: id,
                    via: Vec::new(),
                });
            }
            let text = if l.open { "Close route" } else { "Open route" };
            if ui.button(text).clicked() {
                self.send(Command::OpenRoute {
                    lane: id,
                    open: !l.open,
                });
            }
        });
    }

    /// Every road that leaves a city, with a button for a better one.
    fn city_roads(&mut self, ui: &mut Ui, city: u32, mine: bool) {
        section(ui, "Roads and rails");
        let c = &self.game.cities[city as usize];
        let hint = causes(
            "Links to other cities bring trade, more trucks, wealth, faster growth and faster \
             building. Railways count most, and a second way round adds more",
            &self.game.link_parts(city),
        );
        meter(ui, "Connected", c.linked, level_color(c.linked), &hint);
        let road = |l: &&dl_sim::game::Lane| l.mode == dl_sim::content::Mode::Road;
        let all = self.game.lanes.iter().filter(road);
        let all = all.filter_map(|l| Some((l.id, l.other(city)?, l.level, l.built, l.rise)));
        let all: Vec<_> = all.collect();
        if all.is_empty() {
            let text = "None yet. Draw one with Roads and rails in the bar below.";
            ui.label(RichText::new(text).small().color(DIM));
        }
        let have = self.funds();
        for (id, other, level, built, rise) in all {
            let levels = &self.game.content.rules.road.levels;
            let name = levels[level as usize].name.clone();
            let next = self.game.road_upgrade(id);
            let better = next.map(|n| (n.0, n.1, levels[n.0 as usize].name.clone()));
            let to = self.game.cities[other as usize].name.clone();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let link = ui.link(&to).on_hover_text("Show this road");
                if link.clicked() {
                    self.selected = Some(Select::Lane(id));
                }
                ui.label(RichText::new(name).small().color(DIM));
                right(ui, |ui| match (built, rise, better) {
                    (b, _, _) if b < 1.0 => {
                        ui.label(RichText::new(format!("{:.0}% built", b * 100.0)).color(WARN));
                    }
                    (_, Some(r), _) => {
                        let better = &self.game.content.rules.road.levels[r.to as usize].name;
                        let text = format!("{better} {:.0}%", r.done * 100.0);
                        ui.label(RichText::new(text).color(WARN));
                    }
                    (_, _, Some((to, cost, better))) if mine => {
                        let b =
                            egui::Button::new(RichText::new(format!("{better} {}", money(cost))));
                        let hint = "Start work on the better road";
                        if ui
                            .add_enabled(have >= cost, b)
                            .on_hover_text(hint)
                            .clicked()
                        {
                            self.send(Command::UpgradeRoad { id, to });
                        }
                    }
                    _ => {}
                });
            });
        }
    }

    /// What kind of road it is, and the buttons for a better one.
    fn road_upgrade(&mut self, ui: &mut Ui, id: u32, level: u8, rise: Option<dl_sim::game::Rise>) {
        let levels = &self.game.content.rules.road.levels;
        let name = |l: usize| levels.get(l).map_or(String::new(), |l| l.name.clone());
        row(ui, "Kind", name(level as usize));
        if let Some(r) = rise {
            let hint = "The old road stays in use until it is done";
            meter(ui, &name(r.to as usize), r.done, WARN, hint);
            return;
        }
        let count = levels.len() as u8;
        let have = self.funds();
        for to in level + 1..count {
            let Some(cost) = self.game.road_upgrade_to(id, to) else {
                continue;
            };
            let better = self.game.content.rules.road.levels[to as usize]
                .name
                .clone();
            let text = format!("Upgrade to {} for {}", better.to_lowercase(), money(cost));
            let b = egui::Button::new(text).min_size(vec2(230.0, 24.0));
            if ui.add_enabled(have >= cost, b).clicked() {
                self.send(Command::UpgradeRoad { id, to });
            }
        }
    }

    fn track(&mut self, ui: &mut Ui, id: u32) {
        let Some(t) = self.game.tracks.iter().find(|t| t.id == id).cloned() else {
            self.selected = None;
            return;
        };
        let name = &self.game.content.rules.road.levels[t.level as usize].name;
        title(ui, name);
        let km = (t.path.len() - 1) as f64 * self.game.world.cell_km as f64;
        row(ui, "Length", format!("{km:.0} km"));
        if t.built < 1.0 {
            meter(ui, "Built", t.built, WARN, "Units use it once it is done");
        } else {
            self.road_upgrade(ui, id, t.level, t.rise);
        }
        ui.add_space(4.0);
        let text = "Units take it by themselves where it saves time. It carries no trade, since \
                    it doesn't link two cities.";
        ui.label(RichText::new(text).color(DIM));
        if ui.button("Remove").clicked() {
            self.send(Command::RemoveRoad { id });
            self.selected = None;
        }
    }

    /// An outpost: what it does, and for whom.
    fn province(&mut self, ui: &mut Ui, seat: u32) {
        let c = &self.game.cities[seat as usize];
        if c.owner != PLAYER {
            self.selected = None;
            return;
        }
        if c.seat != seat {
            // It joined another one.
            self.selected = Some(Select::Province(c.seat));
            return;
        }
        title(ui, &format!("{} province", c.name));
        if c.plan.active() {
            let text = match c.doing.as_str() {
                "" => "Making plans",
                text => text,
            };
            ui.label(RichText::new(text).color(ACCENT))
                .on_hover_text("What its plan is up to. Change it in the bar below");
        } else {
            let run = self.game.nations[PLAYER as usize].policy.on && !c.plan.by_hand;
            let text = match run {
                true => "Run by your government",
                false => "Waits for you. Let it run itself below.",
            };
            ui.label(RichText::new(text).color(DIM));
        }
        let cities = self.game.province_cities(seat);
        let sum = |f: &dyn Fn(&dl_sim::game::City) -> f64| -> f64 {
            let of = |&c: &u32| f(&self.game.cities[c as usize]);
            cities.iter().map(of).sum()
        };
        ui.add_space(4.0);
        row(
            ui,
            "Land",
            format!("{} cells", self.game.province_size(seat)),
        );
        row(ui, "People", people(sum(&|c| c.population)));
        let (used, all) = self.deposits(seat);
        row(ui, "Deposits worked", format!("{used} of {all}"));
        self.rule_meter(ui, seat);
        let plan = c.plan;
        if plan.active() {
            let spent = c.spent;
            let share = spent.max(0.0) / plan.budget.max(1.0);
            meter(ui, "Budget", share, ACCENT, "Spent this month by its plan");
        }

        self.work_list(ui, &cities);
        self.policy_lines(ui, seat);
        let c = &self.game.cities;
        let sum = |f: &dyn Fn(&dl_sim::game::City) -> f64| -> f64 {
            cities.iter().map(|&i| f(&c[i as usize])).sum()
        };
        let goods = &self.game.content.goods;
        if sum(&|c| c.made.iter().chain(&c.used).sum()) > 0.0 {
            section(ui, "Goods a day, made / used");
        }
        for (g, good) in goods.iter().enumerate() {
            let (made, used) = (sum(&|c| c.made[g]), sum(&|c| c.used[g]));
            if made < 0.05 && used < 0.05 {
                continue;
            }
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                ui.painter()
                    .circle_filled(dot.center(), 3.5, rgb(good.color));
                ui.label(&good.name);
                right(ui, |ui| {
                    ui.monospace(format!("{made:.1} / {used:.1}"));
                });
            });
        }

        section(ui, if cities.len() == 1 { "City" } else { "Cities" });
        for id in cities {
            let c = &self.game.cities[id as usize];
            let (name, size, mood) = (c.name.clone(), c.population, c.happiness);
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                ui.painter()
                    .circle_filled(dot.center(), 3.5, mood_color(mood));
                if ui.link(RichText::new(name).color(TEXT)).clicked() {
                    self.selected = Some(Select::City(id));
                }
                right(ui, |ui| ui.monospace(people(size)));
            });
        }
    }

    /// A refuelling point and the tankers that serve it.
    fn point(&mut self, ui: &mut Ui, id: u32) {
        use dl_sim::units::Order;
        let Some(p) = self.game.refuel_point(id).cloned() else {
            self.selected = None;
            return;
        };
        title(ui, "Refuelling point");
        let guest = p.guest.and_then(|g| self.game.unit(g));
        let text = match (guest, p.guest) {
            (Some(g), _) => format!("Made for {}, and gone when it is done", g.name),
            (None, Some(_)) => "No longer needed".into(),
            _ => "Tankers keep coming until you remove it".into(),
        };
        ui.label(RichText::new(text).color(DIM));
        let km = self.game.content.rules.war.tanker_km;
        row(ui, "Serves", format!("{km:.0} km around"));
        section(ui, "Tankers");
        let serves = |u: &&dl_sim::units::Unit| u.order == Order::Refuel(id);
        let all: Vec<_> = self.game.units.iter().filter(serves).cloned().collect();
        if all.is_empty() {
            let text = match p.short {
                true => "No free tanker is close enough. Raise one at an airbase.",
                false => "One is being chosen",
            };
            ui.label(RichText::new(text).color(if p.short { WARN } else { DIM }));
        }
        for u in all {
            let share = u.fuel / self.game.kind_of(&u).range_km;
            let state = if u.based.is_some() {
                "at base"
            } else {
                "flying"
            };
            if ui.link(RichText::new(&u.name).color(TEXT)).clicked() {
                self.pick_units(&[u.id], false);
            }
            let hint = "Fuel it has left, for itself and for others";
            meter(ui, state, share, level_color(share), hint);
        }
        ui.add_space(6.0);
        if p.guest.is_none() && ui.button("Remove").clicked() {
            self.send(Command::RemoveRefuel { id });
            self.selected = None;
        }
    }

    fn site(&mut self, ui: &mut Ui, id: u32) {
        let Some((city, slot)) = self.game.find_building(id) else {
            self.selected = None;
            return;
        };
        let c = &self.game.cities[city as usize];
        let b = c.buildings[slot].clone();
        let (keeper, owner) = (c.name.clone(), c.owner);
        if owner != PLAYER {
            self.selected = None;
            return;
        }
        let k = self.game.content.buildings[b.kind].clone();
        title(ui, &k.name);
        ui.label(RichText::new(format!("{}.", k.about)).color(DIM));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            label(ui, 92.0, "Run from");
            if ui.link(keeper).clicked() {
                self.selected = Some(Select::City(city));
            }
        });
        for w in &b.work {
            let text = match (b.size, w.upgrade) {
                (0, _) => "Building",
                (_, Upgrade::Size) => "Growing",
                (_, Upgrade::Facilities) => "Improving",
            };
            let left =
                (w.days - w.done).max(0.0) / self.game.cities[city as usize].work_speed().max(0.01);
            let hint = format!("{left:.0} days left");
            meter(ui, text, w.done / w.days, WARN, &hint);
        }
        if b.size == 0 {
            return;
        }
        row(
            ui,
            "Size / facilities",
            format!("{} / {}", b.size, b.facilities),
        );
        let deposit = self.game.world.deposit[b.cell as usize] as usize;
        if k.harvest > 0.0
            && let Some(g) = self.game.content.goods.get(deposit)
        {
            let day = self.game.output(&b);
            row(ui, &g.name, format!("{day:.1} a day"));
            if !self.game.world.is_water(b.cell) {
                let (text, hint) = match self.game.road_at(b.cell) {
                    Some(r) => (
                        format!("{} +{:.0}%", r.name, r.haul * 100.0),
                        "A better road carries off more",
                    ),
                    None => ("None".into(), "A road to its city makes it give more"),
                };
                row(ui, "Road", text).on_hover_text(hint);
            }
        }
        if !k.serves.is_empty() {
            row(
                ui,
                "Room for",
                format!("{} units", k.supports * b.size as u32),
            );
        }
        if !k.serves.is_empty() || !k.supplies.is_empty() {
            let km = self.game.outpost_reach();
            row(ui, "Reach", format!("{km:.0} km"));
        }
        let levels = b.size as f64 + 0.5 * (b.facilities as f64 - 1.0).max(0.0);
        row(ui, "Upkeep a year", money(k.upkeep_per_year * levels));
        self.owner_line(ui, id);
        ui.add_space(6.0);
        if b.size > 0 && b.firm.is_none() {
            let back = 0.4 * k.cost * b.size as f64;
            let text = format!("Remove, for {} back", money(back));
            if ui.button(text).clicked() {
                self.send(Command::Remove { building: id });
                self.selected = None;
            }
        }
    }

    fn vehicle(&mut self, ui: &mut Ui, id: u32) {
        let Some(v) = self.game.vehicles.iter().find(|v| v.id == id).cloned() else {
            self.selected = None;
            return;
        };
        let kind = self.game.content.vehicles[v.kind].clone();
        title(ui, &kind.name);
        let n = &self.game.nations[v.owner as usize];
        ui.label(RichText::new(&n.name).color(rgb(n.color)));
        let name = |c: u32| {
            if c == NONE {
                "New land".to_owned()
            } else {
                self.game.cities[c as usize].name.clone()
            }
        };
        match &v.place {
            Place::Docked { city, .. } => {
                row(ui, "In", name(*city));
            }
            Place::Moving { path, at, to } => {
                row(ui, "Heading to", name(*to));
                let km = (path.len() as f64 - 1.0 - at).max(0.0) * self.game.world.cell_km as f64;
                let days = km / kind.speed_kmh / 24.0;
                row(ui, "Arrives in", format!("{days:.1} days"));
            }
        }
        match (&v.cargo, &v.settlers) {
            (Some(c), _) => {
                let good = &self.game.content.goods[c.good].name;
                row(
                    ui,
                    "Carrying",
                    format!("{:.0} {}", c.amount, good.to_lowercase()),
                );
            }
            (_, Some(_)) => {
                row(ui, "Carrying", "Settlers");
            }
            _ if v.people > 0.0 => {
                row(ui, "Carrying", format!("{:.0} passengers", v.people));
            }
            _ => {
                row(ui, "Carrying", "Nothing");
            }
        }
        if v.home != NONE {
            row(ui, "Home", name(v.home));
            if let Some(f) = v.firm.and_then(|f| self.game.firm(f)) {
                let (id, name) = (f.id, f.name.clone());
                ui.horizontal(|ui| {
                    label(ui, 92.0, "Run by");
                    if ui.link(name).clicked() {
                        self.selected = Some(Select::Firm(id));
                    }
                });
            }
            row(ui, "Earned so far", gain(v.earned));
        }
        let air = kind.mode == dl_sim::content::Mode::Air;
        let unit = if air { "people" } else { "units" };
        row(ui, "Capacity", format!("{:.0} {unit}", kind.capacity));
        row(ui, "Speed", format!("{:.0} km/h", kind.speed_kmh));
        row(ui, "Upkeep per year", money(kind.upkeep_per_year));
        if ui.button("Go to it").clicked()
            && let Some(p) = self.vehicle_position(&v)
        {
            self.camera.look_at(p);
        }
    }

    /// First steps, until a ship has brought money home.
    fn guide(&mut self, ctx: &Context) {
        if !self.show_guide {
            return;
        }
        if self.war_guide {
            return self.guide_to_war(ctx);
        }
        let port = self.game.content.building(Role::Port);
        let mine: Vec<_> = self
            .game
            .cities
            .iter()
            .filter(|c| c.owner == PLAYER)
            .collect();
        let ports = mine.iter().filter(|c| c.building(port).is_some()).count();
        let radius = self.game.content.rules.start_radius;
        let start = 3 * radius * (radius + 1) + 1;
        let steps = [
            (!mine.is_empty(), "Found your first city (C)"),
            (ports > 0, "Build a port on its coast (P)"),
            (
                self.game.nations[PLAYER as usize].cells > start + 15,
                "Expand your land (E)",
            ),
            (ports > 1, "Found a second city with a port"),
            (self.delivered, "Earn money from a delivery"),
        ];
        if steps.iter().all(|s| s.0) {
            self.show_guide = false;
            self.say("Trade is running. The world is yours to build.", Tone::Good);
            return;
        }
        self.steps(ctx, "First steps", &steps);
    }

    /// The same for a skirmish, where the armies are there from the start.
    fn guide_to_war(&mut self, ctx: &Context) {
        let mut mine = self.game.units.iter().filter(|u| u.owner == PLAYER);
        let picked = self.picked.iter().filter_map(|&id| self.game.unit(id));
        let orders = { picked }.any(|u| !u.on_own && u.order != Order::Hold);
        self.learned[0] |= !self.picked.is_empty();
        self.learned[1] |= orders;
        self.learned[2] |= mine.any(|u| u.group.is_some());
        self.learned[3] |= self.game.nations[PLAYER as usize].kills > 0;
        let done = self.learned;
        if done.iter().all(|d| *d) {
            self.show_guide = false;
            return;
        }
        let steps = [
            (done[0], "Click a unit, or drag with Shift"),
            (done[1], "Right-click to send it"),
            (done[2], "Group several units (G)"),
            (done[3], "Destroy an enemy unit"),
        ];
        self.steps(ctx, "At war", &steps);
    }

    fn steps(&mut self, ctx: &Context, name: &str, steps: &[(bool, &str)]) {
        let at = Align2::LEFT_TOP;
        panel(ctx, "guide", at, vec2(12.0, 70.0), |ui| {
            ui.set_width(220.0);
            ui.horizontal(|ui| {
                section(ui, name);
                right(ui, |ui| {
                    if ui.small_button("Hide").clicked() {
                        self.show_guide = false;
                    }
                });
            });
            for &(done, text) in steps {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(11.0), Sense::hover());
                    let color = if done { GOOD } else { DIM };
                    let p = ui.painter();
                    p.rect_stroke(r, 1.0, Stroke::new(1.0, color), egui::StrokeKind::Inside);
                    if done {
                        p.rect_filled(r.shrink(3.0), 0.0, color);
                    }
                    ui.label(RichText::new(text).color(if done { DIM } else { TEXT }));
                });
            }
        });
    }

    fn news(&mut self, ctx: &Context) {
        let recent: Vec<_> = self
            .game
            .events
            .iter()
            .rev()
            .filter(|e| e.nation == PLAYER)
            .take(4)
            .cloned()
            .collect();
        if recent.is_empty() {
            return;
        }
        let at = Align2::LEFT_BOTTOM;
        panel(ctx, "news", at, vec2(12.0, -crate::bar::BAR), |ui| {
            ui.set_width(330.0);
            for e in recent.iter().rev() {
                ui.horizontal(|ui| {
                    let day = date(self.game.start_year, e.tick / 24);
                    ui.label(RichText::new(&day[..6]).monospace().color(DIM));
                    let text = RichText::new(&e.text).color(tone(e.tone));
                    if ui.link(text).clicked() {
                        self.go_to(e.cell, 12.0);
                    }
                });
            }
        });
    }

    /// Temperature and weather on a cell, with what matters most about it.
    fn sky_line(&self, cell: u32) -> String {
        let hour = self.game.local_hour(cell);
        let clock = format!("{:02}:{:02}", hour as u32, (hour.fract() * 60.0) as u32);
        let warm = self.game.temperature(cell);
        let ice = if self.game.is_frozen(cell) {
            ", frozen: needs an icebreaker"
        } else if self.game.has_channel(cell) {
            ", ice kept open"
        } else {
            ""
        };
        let at = self.game.world.grid.pos[cell as usize];
        let Some((s, depth)) = self.game.sky_at(at).filter(|s| s.1 > 0.25) else {
            return match ice {
                "" => format!("{clock}, {warm:.0} °C, fair"),
                _ => format!("{clock}, {warm:.0} °C{ice}"),
            };
        };
        let k = &self.game.content.skies[s.kind];
        let less = (1.0 - k.sight) * depth * 100.0;
        let mut text = format!("{clock}, {warm:.0} °C, {}", k.name.to_lowercase());
        if less >= 10.0 {
            text += &format!(", sight -{less:.0}%");
        }
        if k.grounds && depth > 0.5 {
            text += ", no take-off";
        }
        text + ice
    }

    /// What is under the pointer, and the scale of the map.
    fn readout(&mut self, ctx: &Context) {
        let at = Align2::RIGHT_BOTTOM;
        panel(ctx, "readout", at, vec2(-12.0, -12.0), |ui| {
            ui.set_width(SIDE);
            let (length, km) = self.scale_bar();
            ui.horizontal(|ui| {
                let size = vec2(length.min(SIDE - 90.0), 8.0);
                let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                let s = Stroke::new(1.0, DIM);
                ui.painter().hline(r.x_range(), r.bottom(), s);
                ui.painter().vline(r.left(), r.y_range(), s);
                ui.painter().vline(r.right(), r.y_range(), s);
                ui.label(RichText::new(format!("{km:.0} km")).monospace().color(DIM));
            });
            let Some(cell) = self.hover else {
                ui.label(RichText::new(" ").small());
                ui.label(RichText::new(" ").small());
                ui.label(RichText::new(" ").small());
                return;
            };
            let w = &self.game.world;
            let i = cell as usize;
            let mut what = if w.is_water(cell) {
                format!("Sea, {:.0} m deep", -w.height[i])
            } else {
                let t = &self.game.content.terrain[w.terrain[i] as usize];
                format!("{}, {:.0} m", t.name, w.height[i])
            };
            if let Some(g) = self.game.content.goods.get(w.deposit[i] as usize) {
                what += &format!(", {} deposit", g.name.to_lowercase());
            }
            ui.label(RichText::new(what).small());
            ui.label(RichText::new(self.sky_line(cell)).small());
            let mut place = self.place_name(cell);
            let owner = self.game.owner[i];
            if owner != NOBODY {
                place += &format!("   {}", self.game.nations[owner as usize].name);
                if let Some(p) = self.owner_of_province(cell) {
                    place += &format!(", {p}");
                }
            }
            ui.label(RichText::new(place).small().color(DIM));
        });
    }

    /// Says what a click would do.
    fn pointer_hint(&mut self, map: &Response) {
        let Some(cell) = self.hover.filter(|_| map.hovered() && !map.dragged()) else {
            return;
        };
        let lines: Vec<(String, Color32)> = match self.tool {
            Tool::Land => match self.game.can_start(cell) {
                Ok(()) => {
                    let mut text = self.site_text(cell);
                    text.insert(0, ("Land here".into(), Color32::WHITE));
                    text
                }
                Err(e) => vec![(e, WARN)],
            },
            Tool::City => match self.game.can_found(PLAYER, cell) {
                Ok(()) => {
                    let mut text = self.site_text(cell);
                    let cost = money(self.game.city_cost(PLAYER));
                    text.insert(0, (format!("Found a city for {cost}"), Color32::WHITE));
                    text
                }
                Err(e) => vec![(e, WARN)],
            },
            Tool::Expand => match self.plan.as_ref().map(|p| &p.1) {
                Some(Ok(plan)) => {
                    let mut text = vec![(
                        format!("Claim {} cells for {}", plan.cells.len(), money(plan.cost)),
                        Color32::WHITE,
                    )];
                    if let Some(path) = &plan.by_sea {
                        let km = path.len() as f32 * self.game.world.cell_km;
                        text.push((format!("Settlers sail {km:.0} km"), DIM));
                    }
                    text
                }
                Some(Err(e)) => vec![(e.clone(), WARN)],
                None => return,
            },
            Tool::Build(kind) => match self.build_at(kind) {
                Ok((_, text, _)) => vec![(text, Color32::WHITE)],
                Err(e) => vec![(e, WARN)],
            },
            Tool::Defend(kind) => match self.aim().map(|a| self.defender(kind, a.0)) {
                Some(Ok(c)) => {
                    let k = self.game.standard(PLAYER, kind);
                    let from = &self.game.cities[c as usize].name;
                    let text = format!("{} for {}, raised in {from}", k.name, money(k.cost));
                    vec![(text, Color32::WHITE)]
                }
                Some(Err(e)) => vec![(e, WARN)],
                None => return,
            },
            Tool::Road(_) => match (&self.road_plan, self.road_from) {
                (Some((_, Ok((path, cost)))), _) => {
                    let km = (path.len() - 1) as f32 * self.game.world.cell_km;
                    let text = format!("{km:.0} km for {}", money(*cost));
                    vec![(text, Color32::WHITE)]
                }
                (Some((_, Err(e))), _) => vec![(e.clone(), WARN)],
                (None, None) => vec![("Start the road here".into(), Color32::WHITE)],
                _ => return,
            },
            Tool::Select => {
                // Says what an icon on the map stands for.
                let p = self.hover_at.and_then(|a| self.camera.project(a));
                let on =
                    |c: &&(egui::Pos2, f32, u32, usize)| p.is_some_and(|p| c.0.distance(p) <= c.1);
                let Some(&(_, _, city, slot)) = self.chips.iter().find(on) else {
                    let on = |c: &&(egui::Pos2, f32, String)| {
                        p.is_some_and(|p| c.0.distance(p) <= c.1 + 1.0)
                    };
                    let Some((_, _, text)) = self.coming.iter().find(on) else {
                        return;
                    };
                    let text = text.clone();
                    map.clone().on_hover_ui_at_pointer(|ui| {
                        ui.label(RichText::new(text).color(Color32::WHITE));
                    });
                    return;
                };
                let c = &self.game.cities[city as usize];
                let b = &c.buildings[slot];
                let name = &self.game.content.buildings[b.kind].name;
                let state = match b.size {
                    0 => "Being built".into(),
                    s => format!("Size {s}, facilities {}", b.facilities),
                };
                vec![
                    (format!("{name}, {}", c.name), Color32::WHITE),
                    (state, DIM),
                ]
            }
            _ => return,
        };
        map.clone().on_hover_ui_at_pointer(|ui| {
            for (text, color) in lines {
                ui.label(RichText::new(text).color(color));
            }
        });
    }

    /// What the land around a possible city offers.
    fn site_text(&self, cell: u32) -> Vec<(String, Color32)> {
        let w = &self.game.world;
        let goods = &self.game.content.goods;
        let mut yields = vec![0.0; goods.len()];
        for c in w.grid.within(cell, 3) {
            if w.is_water(c) {
                continue;
            }
            let t = &self.game.content.terrain[w.terrain[c as usize] as usize];
            for (sum, y) in yields.iter_mut().zip(&t.yields) {
                *sum += y;
            }
            let d = w.deposit[c as usize] as usize;
            if let Some(dep) = goods.get(d).and_then(|g| g.deposit.as_ref()) {
                yields[d] += dep.amount;
            }
        }
        let coast = if w.is_coast(cell) {
            ("On the coast", GOOD)
        } else {
            ("Inland", DIM)
        };
        let mut out = vec![(coast.0.to_owned(), coast.1)];
        for (g, y) in yields.iter().enumerate() {
            if *y >= 0.5 {
                out.push((
                    format!("{} {y:.0} a day nearby", goods[g].name),
                    rgb(goods[g].color),
                ));
            }
        }
        out
    }

    fn show_notice(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        let Some((text, t, until)) = &mut self.notice else {
            return;
        };
        if *until == f64::MAX {
            *until = now + 4.0;
        }
        if now > *until {
            self.notice = None;
            return;
        }
        let at = Align2::CENTER_TOP;
        panel(ctx, "notice", at, vec2(0.0, 70.0), |ui| {
            ui.label(RichText::new(&*text).color(tone(*t)));
        });
    }

    fn game_menu(&mut self, ctx: &Context) {
        let modal = egui::Modal::new(egui::Id::unique("game menu")).frame(frame());
        let r = modal.show(ctx, |ui| {
            ui.set_width(300.0);
            title(ui, "Paused");
            let wide = vec2(ui.available_width(), 30.0);
            if primary(ui, "Continue", wide).clicked() {
                self.menu_open = false;
            }
            section(ui, "Save");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.save_name)
                        .desired_width(210.0)
                        .char_limit(40),
                );
                if ui.button("Save").clicked() {
                    let name = self.save_name.clone();
                    self.save(&name, true);
                }
            });
            if !self.saves.is_empty() {
                section(ui, "Load");
                let mut picked = None;
                egui::ScrollArea::vertical()
                    .max_height(170.0)
                    .show(ui, |ui| picked = save_list(ui, &self.saves));
                if let Some(path) = picked {
                    self.load(&path);
                }
            }
            if let Some(text) = crate::custom::summary(&self.game.content.settings) {
                let n = self.game.content.settings.chosen.len();
                section(ui, "Rules");
                let end = if n == 1 { "" } else { "s" };
                ui.label(format!("{n} custom rule{end}"))
                    .on_hover_text(text);
            }
            section(ui, "Controls");
            for (key, what) in [
                ("Drag, WASD", "Move the map"),
                ("Wheel", "Zoom"),
                ("Space, 1 to 5", "Pause, speed"),
                ("- and +", "Slower and full time"),
                ("Shift-drag", "Select units in a box"),
                ("Right-click", "Give units an order"),
                ("G, H, R", "Group, hold, radar"),
                ("Esc", "Cancel"),
                ("M, N, B", "Flat map, nation colours, radar"),
                ("F5, F9", "Quick save, quick load"),
            ] {
                row(ui, what, key);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Main menu").clicked() {
                    self.exit = Some(Exit::Menu);
                }
                if ui.button("Quit").clicked() {
                    self.exit = Some(Exit::Quit);
                }
                ui.label(
                    RichText::new("Save first to keep your game")
                        .color(DIM)
                        .small(),
                );
            });
        });
        if r.backdrop_response.clicked() {
            self.menu_open = false;
        }
    }
}

pub fn figure(ui: &mut Ui, label: &str, value: RichText) -> Response {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.label(RichText::new(label).small().color(DIM));
        ui.label(value.monospace());
    })
    .response
}

pub fn right<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
}

fn mood_color(v: f64) -> Color32 {
    match v {
        v if v < 0.35 => BAD,
        v if v < 0.5 => WARN,
        _ => GOOD,
    }
}

fn level_color(v: f64) -> Color32 {
    match v {
        v if v < 0.4 => BAD,
        v if v < 0.75 => WARN,
        _ => GOOD,
    }
}

/// What a number does, and a line for everything that makes it up.
pub fn causes(what: &str, parts: &dl_sim::market::Parts) -> String {
    let mut text = format!("{what}.\n");
    for (name, v) in parts.iter().filter(|p| p.1.abs() >= 0.005) {
        text += &format!("\n{:+.0}%  {name}", v * 100.0);
    }
    text
}

pub fn size_hint(k: &dl_sim::content::BuildingKind) -> String {
    match k.role {
        Role::Center => format!("Houses {} more people", people(k.housing)),
        Role::Port => format!(
            "Adds {} trading ships, larger ones as the port grows",
            k.vehicles_per_size
        ),
        Role::Airport => "Flies people between cities, larger airliners as it grows".into(),
        Role::Industry => "Adds a production line".into(),
        Role::Research => "Speeds up research further".into(),
        Role::Shops => format!("Serves {} more people, and gives work", people(k.customers)),
        Role::Bank => format!(
            "Serves {} more people. Companies build more readily",
            people(k.customers)
        ),
        Role::Government if k.nationwide => "Every province is governed better".into(),
        Role::Government => "Its province is governed better".into(),
        Role::Military => format!("Supports {} more units", k.supports),
        Role::Outpost => k.about.clone(),
    }
}

pub fn facilities_hint(k: &dl_sim::content::BuildingKind) -> String {
    match k.role {
        Role::Center => "Makes people happier and speeds up trucks".into(),
        Role::Port => "Loads and unloads ships faster, with a few more small ones".into(),
        Role::Airport => "Turns airliners around faster".into(),
        Role::Industry => "Makes more from the same inputs".into(),
        Role::Research => "Gets more out of each laboratory".into(),
        Role::Shops => "People there are happier".into(),
        Role::Bank => "Better counters and vaults".into(),
        Role::Government => "Gets more out of its officials".into(),
        Role::Military => "Raises more units at once, and trains and repairs them faster".into(),
        Role::Outpost if k.harvest > 0.0 => "Gets more out of the ground".into(),
        Role::Outpost => "Works on units faster".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_cover_the_year() {
        assert_eq!(date(0, 0), "01 Jan, year 0");
        assert_eq!(date(0, 364), "31 Dec, year 0");
        assert_eq!(date(0, 365 + 59), "01 Mar, year 1");
    }
}
