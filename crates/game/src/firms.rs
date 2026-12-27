//! The Companies tab: company tax, who runs what, and deals with them.

use crate::hud::{causes, right};
use crate::play::{Play, Select};
use crate::style::*;
use dl_sim::firms::Asset;
use dl_sim::game::{Command, PLAYER};
use egui::{Button, RichText, Sense, Slider, Ui, vec2};

/// Something the state could sell or lease.
struct Offer {
    asset: Asset,
    name: String,
    at: String,
}

impl Play {
    pub fn companies(&mut self, ui: &mut Ui) {
        self.company_tax(ui);
        section(ui, "Companies");
        let mut all: Vec<(u32, f64)> = self
            .game
            .firms
            .iter()
            .filter(|f| f.nation == PLAYER)
            .map(|f| (f.id, self.game.firm_worth(f.id)))
            .collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        if all.is_empty() {
            let text = "None yet. People found them on their own once your cities have \
                        grown, if tax is low and they trust you.";
            ui.label(RichText::new(text).small().color(DIM));
        }
        for (id, worth) in all {
            let f = self.game.firm(id).unwrap();
            let trade = &self.game.content.trades[f.trade];
            let (name, doing) = (f.name.clone(), f.doing.clone());
            let hint = format!("{}\nWorth {}", trade.about, money(worth));
            let kind = trade.name.clone();
            let earns = f.last_month.profit();
            ui.horizontal(|ui| {
                if ui.link(RichText::new(name)).on_hover_text(hint).clicked() {
                    self.selected = Some(Select::Firm(id));
                }
                right(ui, |ui| {
                    ui.label(gain(earns).monospace())
                        .on_hover_text("Profit last month, before tax")
                });
            });
            ui.label(RichText::new(format!("{kind}. {doing}")).small().color(DIM));
            ui.add_space(3.0);
        }
        self.state_assets(ui);
    }

    fn company_tax(&mut self, ui: &mut Ui) {
        section(ui, "Company tax");
        let n = &self.game.nations[PLAYER as usize];
        let (mut tax, trust, last) = (n.firm_tax, n.firm_trust, n.last_month.firms);
        let most = self.game.content.rules.firms.most_tax;
        ui.horizontal(|ui| {
            label(ui, 82.0, "Tax on profit");
            ui.spacing_mut().slider_width = 118.0;
            let show = |v: f64, _: std::ops::RangeInclusive<usize>| format!("{:.0}%", v * 100.0);
            let slider = Slider::new(&mut tax, 0.0..=most)
                .custom_formatter(show)
                .custom_parser(|s| Some(s.trim_end_matches('%').parse::<f64>().ok()? / 100.0));
            if ui.add(slider).changed() {
                self.send(Command::SetFirmTax { tax });
            }
        });
        let eager = self.game.eagerness(PLAYER);
        let color = |v: f64| health(v as f32);
        let why = causes(
            "How ready companies are to build, buy and start anew",
            &self.game.eager_parts(PLAYER),
        );
        meter(ui, "Expansion", eager, color(eager), &why);
        let why = "Falls when you take things without paying, and comes back slowly. \
                   Companies that don't trust you stop building";
        meter(ui, "Trust", trust, color(trust), why);
        row(ui, "Tax and rent last month", gain(last));
        let (days, money) = self.game.lab_help(PLAYER);
        if days > 0.0 {
            row(ui, "Research speed", format!("+{:.0}%", days * 100.0))
                .on_hover_text("From research centres, the state's and private ones");
            if money > 0.0 {
                row(
                    ui,
                    "Research paid by them",
                    format!("{:.0}%", money * 100.0),
                );
            }
        }
    }

    /// What the state owns that companies could run.
    fn state_assets(&mut self, ui: &mut Ui) {
        let content = &self.game.content;
        let mut offers = Vec::new();
        for (i, c) in self.game.cities.iter().enumerate() {
            if c.owner != PLAYER {
                continue;
            }
            for b in c
                .buildings
                .iter()
                .filter(|b| b.firm.is_none() && b.size > 0)
            {
                let kind = &content.buildings[b.kind];
                if content.trades.iter().any(|t| t.builds.contains(&b.kind)) {
                    offers.push(Offer {
                        asset: Asset::Building(b.id),
                        name: kind.name.clone(),
                        at: c.name.clone(),
                    });
                }
                if content.trades.iter().any(|t| t.ships == Some(b.kind)) {
                    let fits = |v: usize| kind.vehicle == Some(v) || kind.bigger.contains(&v);
                    let all = &self.game.vehicles;
                    let have = all
                        .iter()
                        .filter(|v| v.home == i as u32 && v.firm.is_none() && fits(v.kind));
                    let have = have.count();
                    if have > 0 {
                        let what = kind.vehicle.map_or("ship", |v| &content.vehicles[v].name);
                        let end = if have == 1 { "" } else { "s" };
                        offers.push(Offer {
                            asset: Asset::Ships(i as u32, b.kind),
                            name: format!("{have} {}{end}", what.to_lowercase()),
                            at: c.name.clone(),
                        });
                    }
                }
            }
        }
        section(ui, "Run by the state");
        if offers.is_empty() {
            let text = "No mines, factories, ships or laboratories of your own.";
            ui.label(RichText::new(text).small().color(DIM));
            return;
        }
        let text = "Companies make more of these and enlarge them on their own. \
                    A lease stays yours and brings rent.";
        ui.label(RichText::new(text).small().color(DIM));
        for o in offers {
            ui.horizontal(|ui| {
                label(ui, 162.0, &format!("{}, {}", o.name, o.at));
                right(ui, |ui| self.offer_buttons(ui, o.asset));
            });
        }
    }

    /// Sell and lease, in a layout from the right.
    fn offer_buttons(&mut self, ui: &mut Ui, asset: Asset) {
        ui.spacing_mut().item_spacing.x = 3.0;
        for (lease, text) in [(false, "Sell"), (true, "Lease")] {
            let buyer = self.game.find_buyer(PLAYER, asset, lease);
            let hint = match &buyer {
                Ok((firm, price)) => {
                    let name = self.game.firm(*firm).map_or("", |f| &f.name);
                    match lease {
                        true => format!("{name} would pay {} a year", money(*price)),
                        false => format!("{name} would pay {}", money(*price)),
                    }
                }
                Err(why) => why.clone(),
            };
            let b = ui.add_enabled(buyer.is_ok(), Button::new(text).small());
            if b.on_hover_text(&hint)
                .on_disabled_hover_text(&hint)
                .clicked()
            {
                self.send(Command::Privatise { asset, lease });
            }
        }
    }

    /// Buy back or take, or end a lease.
    fn take_buttons(&mut self, ui: &mut Ui, asset: Asset) {
        let Ok(price) = self.game.buy_price(PLAYER, asset) else {
            return;
        };
        ui.spacing_mut().item_spacing.x = 3.0;
        if price <= 0.0 {
            let b = ui.add(Button::new("End lease").small());
            if b.on_hover_text("It is yours. Costs nothing").clicked() {
                self.send(Command::TakeBack { asset, pay: true });
            }
            return;
        }
        let rich = self.game.nations[PLAYER as usize].money >= price;
        let b = ui.add_enabled(rich, Button::new("Buy").small());
        let hint = format!("For {}. Companies keep their trust", money(price));
        if b.on_hover_text(&hint)
            .on_disabled_hover_text(&hint)
            .clicked()
        {
            self.send(Command::TakeBack { asset, pay: true });
        }
        let b = ui.add(Button::new(RichText::new("Seize").color(BAD)).small());
        let hint = "Take it without paying. All companies trust you less and build less for months";
        if b.on_hover_text(hint).clicked() {
            self.send(Command::TakeBack { asset, pay: false });
        }
    }

    /// Who runs a building, with what can be done about it.
    pub fn owner_line(&mut self, ui: &mut Ui, id: u32) {
        let Some(b) = self.game.building_by_id(id) else {
            return;
        };
        let (kind, size, leased) = (b.kind, b.size, b.leased);
        let asset = Asset::Building(id);
        if let Some(f) = b.firm.and_then(|f| self.game.firm(f)) {
            let (firm, name) = (f.id, f.name.clone());
            ui.horizontal(|ui| {
                let text = RichText::new(name).small();
                let hint = match leased {
                    true => "Leases it from the state",
                    false => "Owns it",
                };
                if ui.link(text).on_hover_text(hint).clicked() {
                    self.selected = Some(Select::Firm(firm));
                }
                right(ui, |ui| self.take_buttons(ui, asset));
            });
        } else if size > 0 {
            let all = &self.game.content.trades;
            if all.iter().any(|t| t.builds.contains(&kind)) {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Run by the state").small().color(DIM));
                    right(ui, |ui| self.offer_buttons(ui, asset));
                });
            }
        }
    }

    /// One company.
    pub fn company(&mut self, ui: &mut Ui, id: u32) {
        let Some(f) = self.game.firm(id).filter(|f| f.nation == PLAYER).cloned() else {
            self.selected = None;
            return;
        };
        let trade = self.game.content.trades[f.trade].clone();
        title(ui, &f.name);
        ui.label(RichText::new(format!("{}.", trade.about)).color(DIM));
        ui.add_space(4.0);
        row(ui, "Money", money(f.money));
        row(ui, "Worth", money(self.game.firm_worth(id)))
            .on_hover_text("Its money and all it owns");
        let start = self.game.start_year;
        row(ui, "Founded", crate::hud::date(start, f.founded));
        section(ui, "Now");
        ui.label(RichText::new(format!("{}.", f.doing)).small());
        section(ui, "Last month");
        let l = f.last_month;
        row(ui, "Income", gain(l.income));
        row(ui, "Costs", gain(-l.costs));
        row(ui, "Tax to you", gain(-l.tax));
        row(ui, "Put into growth", money(l.invested));

        section(ui, "Buildings");
        let all: Vec<(u32, u32, String)> = self
            .game
            .firm_buildings(id)
            .map(|(city, b)| {
                let kind = &self.game.content.buildings[b.kind].name;
                let at = &self.game.cities[city as usize].name;
                let size = match b.size {
                    0 => "being built".to_owned(),
                    s => format!("size {s}"),
                };
                (b.id, b.cell, format!("{kind}, {at}, {size}"))
            })
            .collect();
        if all.is_empty() {
            ui.label(RichText::new("None").small().color(DIM));
        }
        for (b, cell, text) in all {
            ui.horizontal(|ui| {
                let (rect, r) = ui.allocate_exact_size(vec2(176.0, 18.0), Sense::click());
                let color = if r.hovered() { ACCENT } else { TEXT };
                line(ui, rect.min, rect.width(), &text, 13.0, color);
                let r = r.on_hover_text(format!("{text}\nClick to see it on the map"));
                if r.clicked() {
                    self.go_to(cell, 14.0);
                }
                right(ui, |ui| self.take_buttons(ui, Asset::Building(b)));
            });
        }
        let fleet = self.game.firm_vehicles(id).count();
        if fleet > 0 {
            section(ui, "Fleet");
            for (k, kind) in self.game.content.vehicles.iter().enumerate() {
                let n = self.game.firm_vehicles(id).filter(|v| v.kind == k).count();
                if n > 0 {
                    row(ui, &kind.name, n.to_string());
                }
            }
            ui.horizontal(|ui| {
                ui.set_min_height(20.0);
                ui.label(RichText::new("The whole fleet").color(DIM));
                right(ui, |ui| self.take_buttons(ui, Asset::Fleet(id)));
            });
        }
        ui.add_space(6.0);
        if ui
            .add(Button::new("All companies").min_size(vec2(110.0, 24.0)))
            .clicked()
        {
            self.selected = None;
            self.tab = crate::forces::Tab::Companies;
        }
    }
}
