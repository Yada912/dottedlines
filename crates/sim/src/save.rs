//! Saving and loading.

use crate::game::Game;
use std::io::Read;
use std::path::Path;

/// The number goes up whenever the format changes.
const HEADER: &[u8] = b"DOTTEDLINES 17\n";

impl Game {
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let body = postcard::to_stdvec(self).map_err(|e| e.to_string())?;
        Ok([HEADER, &body].concat())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let Some(body) = bytes.strip_prefix(HEADER) else {
            return Err(if bytes.starts_with(b"DOTTEDLINES") {
                "This save is from a different version of the game".into()
            } else {
                "This is not a dottedlines save".into()
            });
        };
        let mut game: Game =
            postcard::from_bytes(body).map_err(|e| format!("The save is damaged: {e}"))?;
        game.land_version = 1;
        game.refresh_roads();
        game.refresh_ice();
        Ok(game)
    }

    /// Whether a save was made by this version, without reading all of it.
    pub fn can_load(path: &Path) -> bool {
        let mut start = [0; HEADER.len()];
        let read = std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut start));
        read.is_ok() && start == HEADER
    }

    /// Writes to a second file first, so a crash can't ruin the old save.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let err = |e: std::io::Error| format!("Could not save: {e}");
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(err)?;
        }
        let part = path.with_extension("part");
        std::fs::write(&part, self.to_bytes()?).map_err(err)?;
        std::fs::rename(&part, path).map_err(err)
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("Could not load: {e}"))?;
        Self::from_bytes(&bytes)
    }
}
