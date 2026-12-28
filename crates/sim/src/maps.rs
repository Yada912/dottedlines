//! Map presets: a small TOML file, with an optional greyscale height image.

use crate::grid::Shape;
use crate::worldgen::{Heights, MapSpec};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapFile {
    pub name: String,
    #[serde(default)]
    pub description: String,
    shape: ShapeName,
    /// Globe only.
    #[serde(default = "default_size")]
    size: u32,
    /// Flat only.
    #[serde(default = "default_width")]
    width: u32,
    #[serde(default = "default_height")]
    height: u32,
    #[serde(default = "default_cell_km")]
    cell_km: f32,
    heightmap: Option<PathBuf>,
    #[serde(default = "default_height_range")]
    height_range: [f32; 2],
    #[serde(default = "default_lon")]
    lon_range: [f32; 2],
    #[serde(default = "default_lat")]
    lat_range: [f32; 2],
    #[serde(default)]
    straits: Vec<[f32; 4]>,
    /// Share of the map that is land, when there is no height image.
    #[serde(default = "default_land")]
    land: f32,
    #[serde(default)]
    seed: Option<u64>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ShapeName {
    Globe,
    Flat,
}

fn default_size() -> u32 {
    64
}
fn default_width() -> u32 {
    200
}
fn default_height() -> u32 {
    120
}
fn default_cell_km() -> f32 {
    70.0
}
fn default_height_range() -> [f32; 2] {
    [-6000.0, 6000.0]
}
fn default_lon() -> [f32; 2] {
    [-180.0, 180.0]
}
fn default_lat() -> [f32; 2] {
    [-60.0, 60.0]
}
fn default_land() -> f32 {
    0.34
}

/// More cells than this would not fit the memory of an ordinary computer well.
const MAX_CELLS: u64 = 1_500_000;

impl MapFile {
    pub fn read(path: &Path) -> Result<Self, String> {
        let err = |e: String| format!("{}: {e}", path.display());
        let text = std::fs::read_to_string(path).map_err(|e| err(e.to_string()))?;
        let mut map: Self = toml::from_str(&text).map_err(|e| err(e.to_string()))?;
        if let Some(image) = &mut map.heightmap {
            *image = path.parent().unwrap_or(Path::new(".")).join(&*image);
        }
        let cells = match map.shape {
            ShapeName::Globe => 10 * map.size as u64 * map.size as u64,
            ShapeName::Flat => map.width as u64 * map.height as u64,
        };
        if !(400..=MAX_CELLS).contains(&cells) {
            return Err(err(format!(
                "the map has {cells} cells, but it needs 400 to {MAX_CELLS}"
            )));
        }
        if map.cell_km.is_nan() || map.cell_km <= 0.0 {
            return Err(err("cell_km must be more than 0".into()));
        }
        Ok(map)
    }

    pub fn is_globe(&self) -> bool {
        matches!(self.shape, ShapeName::Globe)
    }

    /// Reads the height image and fills in the rest.
    pub fn spec(&self, seed: u64) -> Result<MapSpec, String> {
        let heights = match &self.heightmap {
            None => None,
            Some(path) => Some(read_png(path, self.height_range)?),
        };
        Ok(MapSpec {
            name: self.name.clone(),
            shape: match self.shape {
                ShapeName::Globe => Shape::Globe { size: self.size },
                ShapeName::Flat => Shape::Flat {
                    width: self.width,
                    height: self.height,
                },
            },
            cell_km: self.cell_km,
            seed: self.seed.unwrap_or(seed),
            land: self.land,
            lon_range: self.lon_range,
            lat_range: if self.is_globe() {
                [-90.0, 90.0]
            } else {
                self.lat_range
            },
            heights,
            straits: self.straits.clone(),
        })
    }
}

fn read_png(path: &Path, [black, white]: [f32; 2]) -> Result<Heights, String> {
    let err = |e: String| format!("{}: {e}", path.display());
    let file = std::fs::File::open(path).map_err(|e| err(e.to_string()))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    // Palettes and low bit depths become plain 8 bit; 16 bit stays as it is.
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(|e| err(e.to_string()))?;
    let size = reader.output_buffer_size();
    let mut buf = vec![0; size.ok_or_else(|| err("the image is too large".into()))?];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| err(e.to_string()))?;
    let channels = info.color_type.samples();
    let meters = |v: f32| black + (white - black) * v;
    let data = if info.bit_depth == png::BitDepth::Sixteen {
        buf.chunks_exact(2 * channels)
            .map(|c| meters(u16::from_be_bytes([c[0], c[1]]) as f32 / 65535.0))
            .collect()
    } else {
        buf.chunks_exact(channels)
            .map(|c| meters(c[0] as f32 / 255.0))
            .collect()
    };
    Ok(Heights {
        width: info.width as usize,
        height: info.height as usize,
        meters: data,
    })
}
