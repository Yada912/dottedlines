//! Draws a generated world as a picture: `world <size> <seed> <file.ppm>`.

use dl_sim::worldgen::MapSpec;
use dl_sim::{Content, Grid, Shape, World};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize, d: u64| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(d);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let content = Content::load(&root)?;
    let shape = Shape::Globe {
        size: num(0, 48) as u32,
    };
    let spec = MapSpec {
        name: "Test".into(),
        shape,
        cell_km: 40_000.0 / std::f32::consts::TAU * Grid::new(shape).spacing,
        seed: num(1, 1),
        land: 0.32,
        lon_range: [-180.0, 180.0],
        lat_range: [-90.0, 90.0],
        heights: None,
        straits: Vec::new(),
    };
    let w = World::generate(&spec, &content);
    let (wide, tall) = (900usize, 450usize);
    let mut out = format!("P6 {wide} {tall} 255\n").into_bytes();
    for y in 0..tall {
        for x in 0..wide {
            let (u, v) = (x as f32 / wide as f32, y as f32 / tall as f32);
            let c = w.grid.at_uv(u, v) as usize;
            let h = w.height[c];
            let rgb = if w.river[c] > 1 {
                [70, 150, 220]
            } else if h <= 0.0 {
                let d = (-h / 6000.0).clamp(0.0, 1.0);
                [
                    30 - (20.0 * d) as u8,
                    80 - (50.0 * d) as u8,
                    130 - (70.0 * d) as u8,
                ]
            } else {
                let t = content.terrain[w.terrain[c] as usize].color;
                let k = 0.9 + h / 4500.0;
                t.map(|x| (x as f32 * k).min(255.0) as u8)
            };
            out.extend(rgb);
        }
    }
    let file = args.get(2).map_or("world.ppm", |s| s.as_str());
    std::fs::write(file, out)?;
    let land = w.height.iter().filter(|h| **h > 0.0).count();
    let high = w.height.iter().filter(|h| **h > 2300.0).count();
    println!("{} cells, {land} land, {high} mountains", w.height.len());
    Ok(())
}
