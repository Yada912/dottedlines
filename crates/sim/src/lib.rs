//! The dottedlines simulation.
//!
//! This crate knows nothing about graphics or input. A [`Game`] only changes
//! through [`Game::apply`] (a player's or AI's [`Command`]) and [`Game::step`]
//! (one hour passes), and it uses its own random numbers. The same starting
//! state and the same commands therefore give the same game, which is what
//! lockstep multiplayer needs later on.

pub mod advice;
mod ai;
pub mod air;
pub mod autopilot;
pub mod combat;
pub mod content;
pub mod crew;
pub mod diplomacy;
pub mod division;
pub mod economy;
pub mod firms;
pub mod game;
pub mod govern;
pub mod grid;
pub mod ice;
pub mod land;
pub mod maps;
pub mod market;
pub mod merge;
pub mod names;
pub mod network;
mod noise;
pub mod path;
pub mod plans;
mod plates;
pub mod policy;
pub mod province;
mod save;
mod scenario;
pub mod sense;
pub mod settings;
pub mod spies;
pub mod staff;
mod suggest;
pub mod support;
pub mod taxes;
pub mod tech;
mod trade;
pub mod units;
pub mod war;
pub mod weather;
pub mod worldgen;

pub use content::Content;
pub use game::{Command, Game};
pub use grid::{Grid, NONE, Shape};
pub use worldgen::World;
