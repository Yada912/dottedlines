//! Charts of the climate that replace the colours of the map, and the small
//! panel under the top bar that switches between them.

use crate::play::Play;
use crate::style::*;
use egui::{Align2, Color32, Context, FontId, Sense, Stroke, StrokeKind, pos2, vec2};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Chart {
    #[default]
    Ground,
    Warmth,
    Rain,
    Ice,
}

type Scale = &'static [(f32, [u8; 3])];

/// Degrees C.
const WARMTH: Scale = &[
    (-40.0, [120, 92, 168]),
    (-20.0, [66, 92, 176]),
    (-5.0, [72, 150, 196]),
    (5.0, [96, 172, 150]),
    (15.0, [160, 184, 96]),
    (25.0, [214, 160, 66]),
    (35.0, [196, 78, 52]),
];

/// Centimetres a year.
const RAIN: Scale = &[
    (0.0, [176, 138, 84]),
    (50.0, [168, 162, 100]),
    (100.0, [98, 150, 110]),
    (200.0, [52, 124, 158]),
    (255.0, [62, 78, 158]),
];

const OPEN: [u8; 3] = [24, 46, 62];
const WINTER: [u8; 3] = [70, 112, 142];
const CHANNEL: [u8; 3] = [208, 164, 84];
const FROZEN: [u8; 3] = [196, 216, 226];
const LAND: [u8; 3] = [58, 62, 60];

fn pick(scale: Scale, x: f32) -> [u8; 3] {
    let i = scale.partition_point(|s| s.0 < x);
    if i == 0 || i == scale.len() {
        return scale[i.min(scale.len() - 1)].1;
    }
    let (a, b) = (scale[i - 1], scale[i]);
    let t = (x - a.0) / (b.0 - a.0);
    std::array::from_fn(|k| (a.1[k] as f32 + (b.1[k] as f32 - a.1[k] as f32) * t) as u8)
}

impl Play {
    /// The colour of every cell on the chart that is shown.
    pub fn chart_colors(&self) -> Vec<[u8; 3]> {
        let g = &self.game;
        let of = |c: u32| match self.chart {
            Chart::Warmth => pick(WARMTH, g.temperature(c)),
            Chart::Rain => pick(RAIN, g.world.rain[c as usize] as f32),
            _ if !g.world.is_water(c) => LAND,
            _ if g.is_frozen(c) => FROZEN,
            _ if g.has_channel(c) => CHANNEL,
            _ if g.freezes(c) => WINTER,
            _ => OPEN,
        };
        match self.chart {
            Chart::Ground => crate::map_gl::terrain_colors(&g.world, &g.content),
            _ => (0..g.owner.len() as u32).map(of).collect(),
        }
    }

    /// The choices under the Weather button, and what the colours mean.
    pub fn weather_panel(&mut self, ctx: &Context) {
        if !self.weather_open {
            return;
        }
        panel(ctx, "weather", Align2::CENTER_TOP, vec2(0.0, 68.0), |ui| {
            // The same width for every chart, so that the buttons stay in place.
            ui.set_width(705.0);
            ui.horizontal(|ui| {
                ui.toggle_value(&mut self.clouds, "Clouds")
                    .on_hover_text("Show clouds and storms on the map");
                ui.toggle_value(&mut self.night, "Night")
                    .on_hover_text("Show day and night on the map");
                ui.separator();
                for (chart, name, hint) in [
                    (Chart::Ground, "Terrain", "The land as it looks"),
                    (Chart::Warmth, "Temperature", "How warm it is today"),
                    (Chart::Rain, "Rain", "How much rain falls in a year"),
                    (
                        Chart::Ice,
                        "Sea ice",
                        "Where ice closes the sea to ships today, and where it will in winter",
                    ),
                ] {
                    ui.selectable_value(&mut self.chart, chart, name)
                        .on_hover_text(hint);
                }
                match self.chart {
                    Chart::Ground => {}
                    Chart::Warmth => ramp(ui, WARMTH, &[-40.0, -20.0, 0.0, 20.0], "°C"),
                    Chart::Rain => ramp(ui, RAIN, &[0.0, 100.0, 200.0], " cm"),
                    Chart::Ice => {
                        ui.separator();
                        for (color, name) in [
                            (FROZEN, "Closed"),
                            (CHANNEL, "Kept open"),
                            (WINTER, "Freezes in winter"),
                        ] {
                            let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                            ui.painter().rect_filled(r, 1.0, rgb(color));
                            ui.label(egui::RichText::new(name).small().color(DIM));
                        }
                    }
                }
            });
        });
    }
}

/// A bar with the colours of a scale and some of its numbers.
fn ramp(ui: &mut egui::Ui, scale: Scale, marks: &[f32], unit: &str) {
    ui.separator();
    let (r, _) = ui.allocate_exact_size(vec2(210.0, 22.0), Sense::hover());
    let (low, high) = (scale[0].0, scale[scale.len() - 1].0);
    let p = ui.painter();
    let bar = egui::Rect::from_min_size(r.min, vec2(r.width(), 8.0));
    let steps = 42;
    let wide = bar.width() / steps as f32;
    for i in 0..steps {
        let t = (i as f32 + 0.5) / steps as f32;
        let at = pos2(bar.left() + i as f32 * wide, bar.top());
        let piece = egui::Rect::from_min_size(at, vec2(wide + 0.5, 8.0));
        p.rect_filled(piece, 0.0, rgb(pick(scale, low + (high - low) * t)));
    }
    p.rect_stroke(
        bar,
        0.0,
        Stroke::new(1.0, Color32::BLACK),
        StrokeKind::Outside,
    );
    for &m in marks {
        let x = bar.left() + bar.width() * (m - low) / (high - low);
        let side = match m == low {
            true => Align2::LEFT_TOP,
            false => Align2::CENTER_TOP,
        };
        let text = format!("{m:.0}{unit}");
        p.text(
            pos2(x, bar.bottom() + 2.0),
            side,
            text,
            FontId::proportional(10.0),
            DIM,
        );
    }
}
