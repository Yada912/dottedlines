//! The Companies tab: company tax, who runs what, and deals with them.

use crate::hud::{causes, right};
use crate::play::{Play, Select};
use crate::style::*;
use dl_sim::firms::Asset;
use dl_sim::game::{Command, PLAYER};
use dl_sim::support::Fund;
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
        self.support(ui);
        self.state_assets(ui);
    }

    fn company_tax(&mut self, ui: &mut Ui) {
        section(ui, "Company tax");
        let n = &self.game.nations[PLAYER as usize];
        let (mut tax, trust, last) = (n.firm_tax, n.firm_trust, n.last_month.firms);
        let levies = &self.game.content.rules.levy;
        let most = self
            .game
            .levy_on(dl_sim::taxes::Base::Profit)
            .map_or(0.0, |i| levies[i].most);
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
        self.fund_company(ui, &f);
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

impl Play {
    /// Grants and tax breaks for each trade, and companies on order.
    fn support(&mut self, ui: &mut Ui) {
        section(ui, "Support for trades");
        let rules = self.game.content.rules.support;
        let s = self.game.nations[PLAYER as usize].support.clone();
        let percent = |v: f64| (v * 100.0).round() as i32;
        let (mut budget, mut auto) = (percent(s.budget), s.auto);
        ui.horizontal(|ui| {
            label(ui, 82.0, "Grants up to");
            ui.spacing_mut().slider_width = 118.0;
            let slider = Slider::new(&mut budget, 0..=percent(rules.most_budget)).suffix("%");
            ui.add(slider)
                .on_hover_text("The most that grants may take of a month's income");
        });
        ui.checkbox(&mut auto, "Pick the trades by itself")
            .on_hover_text("Grants go to the trades you have least of, while you make a profit");
        if budget != percent(s.budget) || auto != s.auto {
            let share = budget as f64 / 100.0;
            self.send(Command::SupportBudget { share, auto });
        }
        let left = self.game.grant_room(PLAYER);
        let text = format!("{}, {} left", money(s.spent), money(left));
        row(ui, "Paid this month", text);
        ui.add_space(2.0);
        let capital = self.game.nations[PLAYER as usize].capital;
        ui.horizontal(|ui| {
            label(ui, 88.0, "");
            label(ui, 62.0, "Grant");
            label(ui, 66.0, "Tax break");
        });
        for t in 0..self.game.content.trades.len() {
            let trade = &self.game.content.trades[t];
            let (name, about) = (trade.name.clone(), trade.about.clone());
            let of = |all: &Vec<f64>| percent(all.get(t).copied().unwrap_or(0.0));
            let (mut grant, mut relief) = (of(&s.grants), of(&s.relief));
            let old = (grant, relief);
            ui.horizontal(|ui| {
                let (rect, r) = ui.allocate_exact_size(vec2(88.0, 26.0), Sense::hover());
                line(ui, rect.min + vec2(0.0, 4.0), 86.0, &name, 13.0, TEXT);
                if r.hovered() {
                    let parts = self.game.eager_in(PLAYER, t);
                    let why = causes("How ready its companies are to build", &parts);
                    r.on_hover_text(format!("{about}.\n\n{why}"));
                }
                let size = vec2(62.0, 26.0);
                let drag = egui::DragValue::new(&mut grant).suffix("%");
                ui.add_sized(size, drag.range(0..=percent(rules.grant)))
                    .on_hover_text("The part of everything they build that you pay");
                let drag = egui::DragValue::new(&mut relief).suffix("%");
                ui.add_sized(size, drag.range(0..=100))
                    .on_hover_text("The part of the company tax they keep");
                right(ui, |ui| {
                    let price = self.game.charter_price(PLAYER, t);
                    let have = self.game.nations[PLAYER as usize].money;
                    let hint = match &price {
                        Ok(p) => format!("Starts a new company in the capital for {}", money(*p)),
                        Err(why) => why.clone(),
                    };
                    let ok = price.is_ok_and(|p| p <= have);
                    let b = ui.add_enabled(ok, Button::new("New").small());
                    if b.on_hover_text(&hint)
                        .on_disabled_hover_text(&hint)
                        .clicked()
                    {
                        let city = capital;
                        self.send(Command::Charter { trade: t, city });
                    }
                });
            });
            if (grant, relief) != old {
                self.send(Command::SetSupport {
                    trade: t,
                    grant: grant as f64 / 100.0,
                    relief: relief as f64 / 100.0,
                });
            }
        }
    }

    /// Money for one company, as a gift, a loan or for a part of it.
    fn fund_company(&mut self, ui: &mut Ui, f: &dl_sim::firms::Firm) {
        let r = self.game.content.rules.support;
        if f.owes > 0.0 {
            let text = format!("{}, {} a month", money(f.owes), money(f.instalment));
            row(ui, "Owes you", text);
        }
        if f.stake > 0.0 {
            row(ui, "Your part", format!("{:.0}%", f.stake * 100.0))
                .on_hover_text("Of its profit after tax, paid each month");
        }
        section(ui, "Help it with money");
        let have = self.game.nations[PLAYER as usize].money.max(0.0);
        ui.horizontal(|ui| {
            let drag = egui::DragValue::new(&mut self.fund).speed(25.0);
            let drag = drag.range(100.0..=1e6).custom_formatter(|v, _| money(v));
            ui.add_sized(vec2(72.0, 22.0), drag);
            let amount = self.fund;
            let part = self.game.stake_for(f, amount);
            let years = r.months / 12.0;
            let back = amount * (1.0 + r.interest * years);
            for (how, text, ok, hint) in [
                (
                    Fund::Gift,
                    "Give",
                    true,
                    "A gift. All companies trust you a little more".to_owned(),
                ),
                (
                    Fund::Loan,
                    "Lend",
                    f.owes <= 0.0,
                    format!("It pays back {} over {years:.0} years", money(back)),
                ),
                (
                    Fund::Stake,
                    "Buy in",
                    f.stake + part <= r.stake,
                    format!(
                        "Buys {:.0}% of all it earns from now on. {:.0}% is the most",
                        part * 100.0,
                        r.stake * 100.0
                    ),
                ),
            ] {
                let b = ui.add_enabled(ok && amount <= have, Button::new(text));
                if b.on_hover_text(&hint)
                    .on_disabled_hover_text(&hint)
                    .clicked()
                {
                    let firm = f.id;
                    self.send(Command::FundFirm { firm, amount, how });
                }
            }
        });
    }
}
