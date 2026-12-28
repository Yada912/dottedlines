//! The first screen: choose a world, see it turn, and start or load a game.

use crate::custom;
use crate::map_gl::{MAX_NATIONS, MapGl, Paint, Skies, Sun};
use crate::overlay;
use crate::style::*;
use crate::view::Camera;
use dl_sim::content::{ModInfo, installed_mods, switch_mod};
use dl_sim::names::{Identity, suggest};
use dl_sim::settings::{Choices, read_choices, write_choices};
use dl_sim::worldgen::MapSpec;
use dl_sim::{Content, Game, Shape, World};
use eframe::glow;
use egui::{Align2, RichText, Sense, Ui, vec2};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::SystemTime;

pub enum Choice {
    Play(Box<Game>),
    Quit,
}

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Globe,
    Flat,
    Preset(usize),
}

/// The settings that decide what the world looks like.
#[derive(Clone, PartialEq)]
struct Setup {
    source: Source,
    size: usize,
    land: f32,
    seed: u64,
}

struct Preview {
    setup: Setup,
    world: World,
    map: Arc<MapGl>,
    camera: Camera,
}

type Job = (Setup, Receiver<Result<World, String>>);

pub struct Menu {
    content: Content,
    root: PathBuf,
    mods: Vec<ModInfo>,
    setup: Setup,
    seed_text: String,
    name: String,
    /// Whether the player typed the name, so it isn't replaced.
    named: bool,
    culture: String,
    /// The difficulty of each rival.
    rivals: Vec<usize>,
    /// When the player last moved the map; it turns by itself after a while.
    touched: f64,
    preview: Option<Preview>,
    job: Option<Job>,
    failed: Option<Setup>,
    error: Option<String>,
    saves: Vec<Save>,
    started: bool,
    /// The world on show was made with other mods.
    stale: bool,
    /// Custom rules for the next game, and the open page of them.
    choices: Choices,
    custom: bool,
    group: String,
}

pub struct Save {
    pub path: PathBuf,
    pub name: String,
    pub age: String,
    /// False for a save from another version of the game.
    pub usable: bool,
}

const SIZES: [(&str, u32); 5] = [
    ("Small", 40),
    ("Medium", 64),
    ("Large", 96),
    ("Huge", 140),
    ("Giant", 200),
];

impl Menu {
    pub fn new(content: Content, root: &Path) -> Self {
        let seed = random_seed();
        Self {
            content,
            root: root.to_owned(),
            mods: installed_mods(root),
            setup: Setup {
                source: Source::Globe,
                size: 1,
                land: 0.36,
                seed,
            },
            seed_text: seed.to_string(),
            name: String::new(),
            named: false,
            culture: String::new(),
            rivals: vec![1; 5],
            touched: f64::MIN,
            preview: None,
            job: None,
            failed: None,
            error: None,
            saves: list_saves(root),
            started: false,
            stale: false,
            choices: read_choices(&rules_file(root)),
            custom: false,
            group: String::new(),
        }
    }

    pub fn close(&mut self, gl: &glow::Context) {
        if let Some(p) = self.preview.take() {
            p.map.destroy(gl);
        }
    }

    fn spec(&self) -> Result<MapSpec, String> {
        let s = &self.setup;
        let cells = SIZES[s.size].1;
        let shape = match s.source {
            Source::Preset(i) => return self.content.maps[i].spec(s.seed),
            Source::Globe => Shape::Globe { size: cells },
            // About as many cells as the globe of the same name.
            Source::Flat => Shape::Flat {
                width: cells * 4,
                height: cells * 5 / 2,
            },
        };
        Ok(MapSpec {
            name: format!("World {}", s.seed),
            shape,
            cell_km: 70.0,
            seed: s.seed,
            land: s.land,
            lon_range: [-180.0, 180.0],
            lat_range: if s.source == Source::Flat {
                [-62.0, 62.0]
            } else {
                [-90.0, 90.0]
            },
            heights: None,
            straits: Vec::new(),
        })
    }

    /// Builds the chosen world on another thread and swaps it in when ready.
    fn update_preview(&mut self, gl: &glow::Context) {
        if let Some((setup, done)) = &self.job {
            let Ok(result) = done.try_recv() else { return };
            let setup = setup.clone();
            self.job = None;
            let made = result.and_then(|w| MapGl::new(gl, &w, &self.content).map(|map| (w, map)));
            match made {
                Ok((world, map)) => {
                    let mut camera = Camera::new(&world.grid);
                    if let Some(old) = self.preview.take() {
                        if old.camera.is_globe() && camera.is_globe() {
                            camera.center = old.camera.center;
                        }
                        old.map.destroy(gl);
                    }
                    self.error = None;
                    self.stale = false;
                    self.preview = Some(Preview {
                        setup,
                        world,
                        map: Arc::new(map),
                        camera,
                    });
                }
                Err(e) => {
                    self.failed = Some(setup);
                    self.error = Some(e);
                }
            }
        }
        let shown = self.preview.as_ref().map(|p| &p.setup);
        if (shown == Some(&self.setup) && !self.stale) || self.failed.as_ref() == Some(&self.setup)
        {
            return;
        }
        match self.spec() {
            Ok(spec) => {
                let (send, receive) = channel();
                let content = self.content.clone();
                std::thread::spawn(move || {
                    // The menu may be gone by now, and then nobody needs it.
                    let _ = send.send(Ok(World::generate(&spec, &content)));
                });
                self.job = Some((self.setup.clone(), receive));
            }
            Err(e) => {
                self.failed = Some(self.setup.clone());
                self.error = Some(e);
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, gl: &Arc<glow::Context>) -> Option<Choice> {
        self.update_preview(gl);
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, BACK);
        if let Some(p) = &mut self.preview {
            let mut rect = full;
            rect.min.x += 400.0;
            let dt = ui.input(|i| i.stable_dt).min(0.1);
            let r = ui.interact(rect, ui.scope_id().with("world"), Sense::click_and_drag());
            let now = ui.input(|i| i.time);
            if r.dragged() {
                p.camera.drag(r.drag_delta());
                self.touched = now;
            }
            if r.hovered()
                && let Some(at) = r.hover_pos()
            {
                let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
                let factor = (scroll * 0.0035).exp() * pinch;
                if factor != 1.0 {
                    p.camera.zoom_by(factor, at);
                    self.touched = now;
                }
            }
            if r.double_clicked() {
                p.camera.zoom_goal = 0.0;
                self.touched = f64::MIN;
            }
            // Turns by itself until someone wants to look at a place.
            let whole = p.camera.zoom_goal <= p.camera.zoom_limits().0 * 1.02;
            if p.camera.is_globe() && whole && now - self.touched > 6.0 {
                p.camera.center.x += dt * 0.06;
            }
            p.camera.update(rect, dt);
            overlay::ground(
                ui,
                &p.map,
                &p.camera,
                Paint {
                    tint: 0.0,
                    chart: false,
                    nations: vec![0.0; MAX_NATIONS * 3],
                    skies: Skies::default(),
                    sun: Sun::default(),
                },
            );
            let on_map = r.hover_pos().and_then(|at| p.camera.unproject(at));
            let text = match on_map {
                Some(at) if !r.dragged() => {
                    describe(&p.world, &self.content, p.world.grid.nearest(at, 0))
                }
                _ => "Drag to turn, scroll to zoom, double-click to see it all".into(),
            };
            let at = rect.center_bottom() - vec2(0.0, 22.0);
            let font = egui::FontId::proportional(13.0);
            let text = ui.painter().layout_no_wrap(text, font, TEXT);
            let place = Align2::CENTER_CENTER.anchor_size(at, text.size());
            let back = place.expand2(vec2(9.0, 4.0));
            ui.painter()
                .rect_filled(back, 2.0, BACK.gamma_multiply(0.8));
            ui.painter().galley(place.min, text, TEXT);
        }

        let mut choice = None;
        let ctx = ui.ctx().clone();
        panel(&ctx, "menu", Align2::LEFT_CENTER, vec2(36.0, 0.0), |ui| {
            ui.set_width(330.0);
            ui.label(
                RichText::new("dottedlines")
                    .font(egui::FontId::new(30.0, bold()))
                    .color(egui::Color32::WHITE),
            );
            self.new_game(ui, &mut choice);
            self.mod_list(ui);
            if !self.saves.is_empty() {
                section(ui, "Load a game");
                let mut picked = None;
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 742.0).clamp(50.0, 118.0))
                    .show(ui, |ui| {
                        picked = save_list(ui, &self.saves);
                    });
                if let Some(path) = picked {
                    match Game::load(&path) {
                        Ok(g) => choice = Some(Choice::Play(Box::new(g))),
                        Err(e) => self.error = Some(e),
                    }
                }
            }
            if let Some(e) = &self.error {
                ui.label(RichText::new(e).color(BAD));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("Quit").clicked() {
                    choice = Some(Choice::Quit);
                }
            });
        });
        if self.custom {
            let s = &self.content.settings;
            self.custom = custom::page(&ctx, s, &mut self.choices, &mut self.group);
        }
        choice
    }

    /// The content with the player's custom rules, which are kept for next time.
    fn custom_content(&self) -> Result<Content, String> {
        write_choices(&rules_file(&self.root), &self.choices)?;
        match self.choices.is_empty() {
            true => Ok(self.content.clone()),
            false => Content::load_with(&self.root, &self.choices),
        }
    }

    /// Switches for the mods. The world is made again with the new rules.
    fn mod_list(&mut self, ui: &mut Ui) {
        if self.mods.is_empty() {
            return;
        }
        section(ui, "Mods");
        let mut switched = None;
        ui.horizontal_wrapped(|ui| {
            for (i, m) in self.mods.iter().enumerate() {
                let mut on = m.enabled;
                let r = ui.checkbox(&mut on, &m.name);
                if r.on_hover_text(&m.description).changed() {
                    switched = Some((i, on));
                }
            }
        });
        let Some((i, on)) = switched else { return };
        let folder = self.mods[i].folder.clone();
        let new = switch_mod(&folder, on).and_then(|()| Content::load(&self.root));
        match new {
            Ok(content) => {
                self.content = content;
                self.error = None;
                self.job = None;
                self.failed = None;
                if matches!(self.setup.source, Source::Preset(m) if m >= self.content.maps.len()) {
                    self.setup.source = Source::Globe;
                }
                self.stale = true;
            }
            Err(e) => {
                // Goes back to what worked, and says what is wrong.
                let undone = switch_mod(&folder, !on);
                self.error = Some(undone.err().unwrap_or(e));
            }
        }
        self.mods = installed_mods(&self.root);
    }

    /// The player's nation as it is set up now.
    fn player(&self) -> Identity {
        let names = &self.content.names;
        // Takes the root from the name when it is one of the culture's own.
        let roots = names.cultures.get(&self.culture).map(|c| &c.roots);
        let known = roots.and_then(|r| r.iter().find(|r| self.name.contains(r.as_str())));
        let typed = self.name.split_whitespace().last().unwrap_or("Capital");
        Identity {
            name: self.name.trim().to_owned(),
            culture: self.culture.clone(),
            root: known.map_or(typed, |r| r).to_owned(),
            color: names.player_color,
            level: 0,
        }
    }

    /// Who plays. Returns the rivals.
    fn players(&mut self, ui: &mut Ui) -> Vec<Identity> {
        let names = self.content.names.clone();
        let mut new_name = false;
        if !names.cultures.contains_key(&self.culture) {
            let all: Vec<&String> = names.cultures.keys().collect();
            self.culture = all[random_seed() as usize % all.len()].clone();
            new_name = true;
        }
        ui.horizontal(|ui| {
            label(ui, 84.0, "Your nation");
            let edit = egui::TextEdit::singleline(&mut self.name).char_limit(28);
            if ui.add(edit.desired_width(232.0)).changed() {
                self.named = true;
            }
        });
        ui.horizontal(|ui| {
            label(ui, 84.0, "Names like");
            egui::ComboBox::from_id_salt("culture")
                .selected_text(&names.cultures[&self.culture].name)
                .width(150.0)
                .show_ui(ui, |ui| {
                    for (id, c) in &names.cultures {
                        let sample = format!("{}  ({}{})", c.name, c.roots[0], c.city[0]);
                        let r = ui.selectable_value(&mut self.culture, id.clone(), sample);
                        new_name |= r.clicked() && !self.named;
                    }
                });
            if ui.button("New name").clicked() {
                new_name = true;
                self.named = false;
            }
        });
        if new_name {
            self.name = suggest(&names.cultures[&self.culture], random_seed());
        }

        ui.horizontal(|ui| {
            label(ui, 84.0, "Rivals");
            let mut count = self.rivals.len();
            let most = names.colors.len().min(MAX_NATIONS - 1);
            ui.add(egui::Slider::new(&mut count, 0..=most));
            let level = self.rivals.last().copied().unwrap_or(1);
            self.rivals.resize(count, level);
        });
        let levels = &self.content.rules.ai.levels;
        for l in &mut self.rivals {
            *l = (*l).min(levels.len() - 1);
        }
        let mut rivals = names.rivals(self.setup.seed, self.rivals.len());
        if self.rivals.is_empty() {
            return rivals;
        }
        ui.horizontal(|ui| {
            label(ui, 84.0, "Difficulty");
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.spacing_mut().button_padding.x = 7.0;
            for (i, l) in levels.iter().enumerate() {
                let all = self.rivals.iter().all(|r| *r == i);
                let b = egui::Button::selectable(all, &l.name);
                if ui.add(b).on_hover_text(&l.about).clicked() {
                    self.rivals.fill(i);
                }
            }
        });
        egui::CollapsingHeader::new("Set each rival").show(ui, |ui| {
            egui::ScrollArea::vertical()
                // Leaves room for the rest of the panel in a small window.
                .max_height((ui.ctx().content_rect().height() - 800.0).clamp(84.0, 320.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (i, r) in rivals.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                            ui.painter().rect_filled(dot, 0.0, rgb(r.color));
                            label(ui, 184.0, &r.name);
                            let now = &mut self.rivals[i];
                            egui::ComboBox::from_id_salt(("level", i))
                                .selected_text(&levels[*now].name)
                                .width(76.0)
                                .show_ui(ui, |ui| {
                                    for (l, level) in levels.iter().enumerate() {
                                        ui.selectable_value(now, l, &level.name)
                                            .on_hover_text(&level.about);
                                    }
                                });
                        });
                    }
                });
        });
        for (r, level) in rivals.iter_mut().zip(&self.rivals) {
            r.level = *level;
        }
        rivals
    }

    fn new_game(&mut self, ui: &mut Ui, choice: &mut Option<Choice>) {
        section(ui, "World");
        ui.horizontal_wrapped(|ui| {
            let s = &mut self.setup.source;
            ui.selectable_value(s, Source::Globe, "Generated globe");
            ui.selectable_value(s, Source::Flat, "Generated flat map");
            for (i, m) in self.content.maps.iter().enumerate() {
                ui.selectable_value(s, Source::Preset(i), &m.name)
                    .on_hover_text(&m.description);
            }
        });
        if !matches!(self.setup.source, Source::Preset(_)) {
            ui.horizontal(|ui| {
                for (i, (name, _)) in SIZES.iter().enumerate() {
                    ui.selectable_value(&mut self.setup.size, i, *name);
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Land").color(DIM));
                // Only rebuild the world once the slider is let go.
                let id = ui.scope_id().with("land");
                let mut land = ui.data(|d| d.get_temp(id)).unwrap_or(self.setup.land);
                let r = ui.add(
                    egui::Slider::new(&mut land, 0.15..=0.75)
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0)),
                );
                ui.data_mut(|d| d.insert_temp(id, land));
                if !r.dragged() {
                    self.setup.land = land;
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Seed").color(DIM));
                let edit = egui::TextEdit::singleline(&mut self.seed_text).desired_width(120.0);
                if ui.add(edit).lost_focus() {
                    self.setup.seed = parse_seed(&self.seed_text);
                }
                if ui.button("New world").clicked() {
                    self.setup.seed = random_seed();
                    self.seed_text = self.setup.seed.to_string();
                }
            });
        }
        section(ui, "Players");
        let rivals = self.players(ui);
        section(ui, "Rules");
        ui.horizontal(|ui| {
            let text = if self.custom { "Close" } else { "Customise" };
            let hint = "Mine yield, damage, building time, rivals and many more";
            if ui.button(text).on_hover_text(hint).clicked() {
                self.custom = !self.custom;
            }
            let text = match self.choices.len() {
                0 => "The usual rules".to_owned(),
                1 => "1 change".to_owned(),
                n => format!("{n} changes"),
            };
            ui.label(RichText::new(text).color(if self.choices.is_empty() { DIM } else { ACCENT }));
        });
        ui.add_space(8.0);
        let ready = self.preview.as_ref().is_some_and(|p| p.setup == self.setup)
            && !self.started
            && !self.stale;
        let text = if ready || self.error.is_some() {
            "Start"
        } else {
            "Building the world"
        };
        let size = vec2(ui.available_width(), 34.0);
        let start = ui
            .add_enabled_ui(ready, |ui| primary(ui, text, size).clicked())
            .inner;
        let wide = egui::Button::new("Skirmish").min_size(vec2(size.x, 28.0));
        let skirmish = ui
            .add_enabled(ready, wide)
            .on_hover_text("Start this world at war, with cities, bases and forces on both sides")
            .clicked();
        if !(start || skirmish) {
            return;
        }
        let content = match self.custom_content() {
            Ok(c) => c,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let Some(p) = self.preview.take() else { return };
        let mut rivals = rivals;
        if skirmish && rivals.is_empty() {
            rivals = self.content.names.rivals(self.setup.seed, 1);
        }
        let seed = self.setup.seed ^ random_seed();
        let player = self.player();
        let mut game = Game::with(content, p.world, seed, player, &rivals);
        game.nations[dl_sim::game::PLAYER as usize].policy = crate::government::first_policy();
        if skirmish && let Err(e) = game.start_skirmish() {
            // Show the world again and say what is wrong.
            self.error = Some(e);
            self.preview = None;
            return;
        }
        self.started = true;
        *choice = Some(Choice::Play(Box::new(game)));
    }
}

/// What a place is like, for whoever is choosing a world.
fn describe(world: &World, content: &Content, cell: u32) -> String {
    let c = cell as usize;
    let height = world.height[c];
    if world.is_water(cell) {
        return format!("Sea, {:.0} m deep", -height);
    }
    let mut text = format!(
        "{}, {height:.0} m",
        content.terrain[world.terrain[c] as usize].name
    );
    if let Some(good) = content.goods.get(world.deposit[c] as usize) {
        text += &format!(", {}", good.name.to_lowercase());
    }
    text
}

/// Lists saves, and returns the one that was clicked.
pub fn save_list(ui: &mut Ui, saves: &[Save]) -> Option<PathBuf> {
    let mut picked = None;
    for s in saves {
        ui.horizontal(|ui| {
            let b = ui.add_enabled(s.usable, egui::Button::new(&s.name));
            if b.on_disabled_hover_text("Saved by another version of the game")
                .clicked()
            {
                picked = Some(s.path.clone());
            }
            ui.label(RichText::new(&s.age).color(DIM).small());
        });
    }
    picked
}

pub fn list_saves(root: &Path) -> Vec<Save> {
    let mut found: Vec<(SystemTime, Save)> = std::fs::read_dir(root.join("saves"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "dls"))
        .filter_map(|e| {
            let time = e.metadata().ok()?.modified().ok()?;
            let minutes = time.elapsed().map_or(0, |d| d.as_secs() / 60);
            let age = match minutes {
                0 => "just now".into(),
                m if m < 60 => format!("{m} min ago"),
                m if m < 48 * 60 => format!("{} h ago", m / 60),
                m => format!("{} days ago", m / 1440),
            };
            let path = e.path();
            let name = path.file_stem()?.to_string_lossy().into_owned();
            let usable = Game::can_load(&path);
            Some((
                time,
                Save {
                    path,
                    name,
                    age,
                    usable,
                },
            ))
        })
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    found.into_iter().map(|f| f.1).collect()
}

/// Where the custom rules are kept between games.
fn rules_file(root: &Path) -> PathBuf {
    root.join("saves/custom_rules.toml")
}

fn random_seed() -> u64 {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let nanos = now.map_or(1, |d| d.as_nanos() as u64);
    // Short enough to read out to a friend.
    (nanos / 1000).wrapping_mul(2_654_435_761) % 1_000_000
}

/// A number is used as it is, and any other text becomes one.
fn parse_seed(text: &str) -> u64 {
    let text = text.trim();
    text.parse().unwrap_or_else(|_| {
        text.bytes()
            .fold(7u64, |h, b| h.wrapping_mul(131).wrapping_add(b as u64))
    })
}
