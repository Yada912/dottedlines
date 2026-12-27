//! The dottedlines simulation.
//!
//! This crate knows nothing about graphics or input. A [`Game`] only changes
//! through [`Game::apply`] (a player's or AI's [`Command`]) and [`Game::step`]
//! (one hour passes), and it uses its own random numbers. The same starting
//! state and the same commands therefore give the same game, which is what
//! lockstep multiplayer needs later on.

mod ai;
pub mod content;
mod economy;
pub mod game;
pub mod grid;
pub mod land;
pub mod maps;
mod noise;
pub mod path;
mod save;
mod trade;
pub mod worldgen;

pub use content::Content;
pub use game::{Command, Game};
pub use grid::{Grid, NONE, Shape};
pub use worldgen::World;
