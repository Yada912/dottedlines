//! Switches between the menu and a running game.

use crate::menu::{Choice, Menu};
use crate::play::{Exit, Play};
use dl_sim::Content;
use eframe::Frame;
use std::path::PathBuf;

pub struct App {
    root: PathBuf,
    screen: Screen,
}

enum Screen {
    Loading,
    Menu(Box<Menu>),
    Play(Box<Play>),
    /// Something the game can't run without is missing or wrong.
    Broken(String),
}

impl App {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            screen: Screen::Loading,
        }
    }

    fn open_menu(&mut self) {
        self.screen = match Content::load(&self.root) {
            Ok(c) => Screen::Menu(Box::new(Menu::new(c, &self.root))),
            Err(e) => Screen::Broken(e),
        };
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut Frame) {
        let Some(gl) = frame.gl().cloned() else {
            ui.label("This game needs OpenGL.");
            return;
        };
        match &mut self.screen {
            Screen::Loading => self.open_menu(),
            Screen::Menu(menu) => match menu.show(ui, &gl) {
                None => {}
                Some(Choice::Quit) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                Some(Choice::Play(game)) => match Play::new(*game, &gl, &self.root) {
                    Ok(play) => {
                        menu.close(&gl);
                        self.screen = Screen::Play(Box::new(play));
                    }
                    Err(e) => self.screen = Screen::Broken(e),
                },
            },
            Screen::Play(play) => match play.show(ui, &gl) {
                None => {}
                Some(Exit::Menu) => {
                    play.close(&gl);
                    self.open_menu();
                }
                Some(Exit::Quit) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                Some(Exit::Load(game)) => match Play::new(*game, &gl, &self.root) {
                    Ok(new) => {
                        play.close(&gl);
                        **play = new;
                    }
                    Err(e) => self.screen = Screen::Broken(e),
                },
            },
            Screen::Broken(e) => {
                let mut retry = false;
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.add_space(80.0);
                    ui.vertical_centered(|ui| {
                        ui.heading("The game could not start");
                        ui.add_space(8.0);
                        ui.monospace(&*e);
                        ui.add_space(12.0);
                        retry = ui.button("Fix the file, then try again").clicked();
                    });
                });
                if retry {
                    self.open_menu();
                }
            }
        }
        ui.ctx().request_repaint();
    }
}
