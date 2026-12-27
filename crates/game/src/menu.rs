//! The first screen: choose a world, see it turn, and start or load a game.

use crate::map_gl::{MAX_NATIONS, MapGl};
use crate::overlay;
use crate::style::*;
use crate::view::Camera;
use dl_sim::content::{ModInfo, installed_mods, switch_mod};
use dl_sim::game::PLAYER;
use dl_sim::worldgen::MapSpec;
use dl_sim::{Content, Game, Shape, World};
use eframe::glow;
use egui::{Align2, RichText, Ui, vec2};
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
    rivals: usize,
    preview: Option<Preview>,
    job: Option<Job>,
    failed: Option<Setup>,
    error: Option<String>,
    saves: Vec<Save>,
    started: bool,
    /// The world on show was made with other mods.
    stale: bool,
}

pub struct Save {
    pub path: PathBuf,
    pub name: String,
    pub age: String,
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
            name: "Your nation".into(),
            rivals: 5,
            preview: None,
            job: None,
            failed: None,
            error: None,
            saves: list_saves(root),
            started: false,
            stale: false,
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
            p.camera.zoom_goal = 0.0;
            if p.camera.is_globe() {
                p.camera.center.x += dt * 0.06;
            }
            p.camera.update(rect, dt);
            overlay::ground(ui, &p.map, &p.camera, 0.0, vec![0.0; MAX_NATIONS * 3]);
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
                    .max_height(118.0)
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
        choice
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
        ui.horizontal(|ui| {
            ui.label(RichText::new("Your nation").color(DIM));
            ui.add(egui::TextEdit::singleline(&mut self.name).char_limit(24));
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Rival nations").color(DIM));
            let most = self.content.names.nations.len().min(MAX_NATIONS - 1);
            ui.add(egui::Slider::new(&mut self.rivals, 0..=most));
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
        let Some(p) = self.preview.take() else { return };
        let rivals = if skirmish {
            self.rivals.max(1)
        } else {
            self.rivals
        };
        let seed = self.setup.seed ^ random_seed();
        let mut game = Game::new(self.content.clone(), p.world, seed, rivals);
        if !self.name.trim().is_empty() {
            game.nations[PLAYER as usize].name = self.name.trim().to_owned();
        }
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

/// Lists saves, and returns the one that was clicked.
pub fn save_list(ui: &mut Ui, saves: &[Save]) -> Option<PathBuf> {
    let mut picked = None;
    for s in saves {
        ui.horizontal(|ui| {
            if ui.button(&s.name).clicked() {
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
            Some((time, Save { path, name, age }))
        })
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    found.into_iter().map(|f| f.1).collect()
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
