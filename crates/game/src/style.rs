//! Colours, fonts and small widgets shared by every screen.

use egui::{
    Align2, Area, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Id, Margin, Response, RichText, Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2, vec2,
};
use std::sync::Arc;

pub const BACK: Color32 = Color32::from_rgb(6, 13, 20);
pub const PANEL: Color32 = Color32::from_rgb(11, 21, 30);
pub const RAISED: Color32 = Color32::from_rgb(21, 37, 50);
pub const EDGE: Color32 = Color32::from_rgb(38, 62, 78);
pub const TEXT: Color32 = Color32::from_rgb(205, 219, 226);
pub const DIM: Color32 = Color32::from_rgb(131, 155, 168);
pub const ACCENT: Color32 = Color32::from_rgb(90, 180, 229);
pub const GOOD: Color32 = Color32::from_rgb(134, 200, 142);
pub const WARN: Color32 = Color32::from_rgb(235, 184, 92);
pub const BAD: Color32 = Color32::from_rgb(232, 122, 105);

pub fn apply(ctx: &Context) {
    let mut fonts = FontDefinitions::empty();
    for (name, data) in [
        (
            "regular",
            &include_bytes!("../../../assets/fonts/B612-Regular.ttf")[..],
        ),
        (
            "bold",
            &include_bytes!("../../../assets/fonts/B612-Bold.ttf")[..],
        ),
        (
            "mono",
            &include_bytes!("../../../assets/fonts/B612Mono-Regular.ttf")[..],
        ),
    ] {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(data)));
    }
    for (family, name) in [
        (FontFamily::Proportional, "regular"),
        (FontFamily::Monospace, "mono"),
        (bold(), "bold"),
    ] {
        fonts.families.insert(family, vec![name.to_owned()]);
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        // A plain wheel moves the bottom bar sideways.
        s.always_scroll_the_only_direction = true;
        s.text_styles = [
            (TextStyle::Heading, FontId::new(17.0, bold())),
            (TextStyle::Body, FontId::proportional(13.0)),
            (TextStyle::Button, FontId::proportional(13.0)),
            (TextStyle::Monospace, FontId::monospace(12.5)),
            (TextStyle::Small, FontId::proportional(11.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.interact_size.y = 24.0;
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        v.override_text_color = None;
        v.panel_fill = BACK;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, EDGE);
        v.window_corner_radius = CornerRadius::same(3);
        v.menu_corner_radius = CornerRadius::same(3);
        v.extreme_bg_color = BACK;
        v.selection.bg_fill = Color32::from_rgb(33, 84, 114);
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.slider_trailing_fill = true;
        let w = &mut v.widgets;
        for (state, fill, edge, text) in [
            (&mut w.noninteractive, PANEL, EDGE, TEXT),
            (&mut w.inactive, RAISED, EDGE, TEXT),
            (
                &mut w.hovered,
                Color32::from_rgb(30, 54, 72),
                ACCENT,
                Color32::WHITE,
            ),
            (
                &mut w.active,
                Color32::from_rgb(38, 78, 104),
                ACCENT,
                Color32::WHITE,
            ),
            (
                &mut w.open,
                Color32::from_rgb(30, 54, 72),
                ACCENT,
                Color32::WHITE,
            ),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, edge);
            state.fg_stroke = Stroke::new(1.0, text);
            state.corner_radius = CornerRadius::same(2);
            state.expansion = 0.0;
        }
    });
}

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// A panel floating over the map.
pub fn panel<R>(
    ctx: &Context,
    id: &str,
    align: Align2,
    offset: Vec2,
    add: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    Area::new(Id::unique(id))
        .anchor(align, offset)
        .show(ctx, |ui| frame().show(ui, add).inner)
}

pub fn frame() -> Frame {
    Frame::new()
        .fill(PANEL.gamma_multiply(0.95))
        .stroke(Stroke::new(1.0, EDGE))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(12, 10))
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).heading().color(Color32::WHITE));
}

pub fn section(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(
        RichText::new(text)
            .font(FontId::new(12.0, bold()))
            .color(ACCENT),
    );
}

/// A label on the left and a value on the right.
pub fn row(ui: &mut Ui, label: &str, value: impl Into<RichText>) -> Response {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(DIM));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(value.into().monospace());
        });
    })
    .response
}

/// Text on one line, cut off where it would get too wide.
pub fn line(ui: &Ui, at: egui::Pos2, width: f32, text: &str, size: f32, color: Color32) {
    let mut job =
        egui::text::LayoutJob::simple_singleline(text.into(), FontId::proportional(size), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(at, galley, color);
}

/// A label that takes a fixed width, so that what follows lines up.
pub fn label(ui: &mut Ui, width: f32, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 18.0), Sense::hover());
    line(ui, rect.left_top() + vec2(0.0, 1.0), width, text, 13.0, DIM);
}

/// A level from 0 to 1.
pub fn meter(ui: &mut Ui, label: &str, value: f64, color: Color32, hint: &str) {
    ui.horizontal(|ui| {
        self::label(ui, 82.0, label);
        let width = ui.available_width() - 46.0;
        let (rect, _) = ui.allocate_exact_size(vec2(width, 7.0), Sense::hover());
        ui.painter().rect_filled(rect, 1.0, BACK);
        let mut full = rect;
        full.set_width(rect.width() * value.clamp(0.0, 1.0) as f32);
        ui.painter().rect_filled(full, 1.0, color);
        ui.painter()
            .rect_stroke(rect, 1.0, Stroke::new(1.0, EDGE), StrokeKind::Outside);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(format!("{:.0}%", value * 100.0)).monospace());
        });
    })
    .response
    .on_hover_text(hint);
}

/// The main action on a screen.
pub fn primary(ui: &mut Ui, text: &str, size: Vec2) -> Response {
    let label = RichText::new(text)
        .font(FontId::new(14.0, bold()))
        .color(Color32::from_rgb(5, 20, 30));
    ui.add_sized(size, egui::Button::new(label).fill(ACCENT))
}

/// The colour for how much of something is left, 0 to 1.
pub fn health(share: f32) -> Color32 {
    match share {
        s if s < 0.35 => BAD,
        s if s < 0.7 => WARN,
        _ => GOOD,
    }
}

pub fn money(v: f64) -> String {
    let (sign, a) = (if v < -0.5 { "-" } else { "" }, v.abs());
    match a {
        a if a < 9_999.5 => format!("{sign}${a:.0}"),
        a if a < 999_950.0 => format!("{sign}${:.1}k", a / 1e3),
        a => format!("{sign}${:.2}M", a / 1e6),
    }
}

pub fn gain(v: f64) -> RichText {
    let text = if v >= 0.5 {
        format!("+{}", money(v))
    } else {
        money(v)
    };
    RichText::new(text).color(match v {
        v if v.abs() < 0.5 => DIM,
        v if v > 0.0 => GOOD,
        _ => BAD,
    })
}

/// A population in thousands.
pub fn people(thousands: f64) -> String {
    if thousands < 999.5 {
        // An empty sum is -0.
        format!("{:.0}k", thousands.abs())
    } else {
        format!("{:.2}M", thousands / 1000.0)
    }
}

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}
