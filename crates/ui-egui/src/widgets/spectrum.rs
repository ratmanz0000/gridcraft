//! Adapted from DrM7md's GridCraft PR #1988 for the inline Extreme picker.
use egui::{Color32, Pos2, Rect, Sense, Stroke, Ui, vec2};

const TINTS: [f64; 5] = [0.8, 0.6, 0.4, -0.25, -0.5];
pub(super) fn tints_for(base: u32) -> [f64; 5] {
    let (r, g, b) = (f64::from((base >> 16) as u8), f64::from((base >> 8) as u8), f64::from(base as u8));
    let lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255.0;
    if lum > 0.9 {
        [-0.05, -0.15, -0.25, -0.35, -0.5]
    } else if lum < 0.1 {
        [0.5, 0.35, 0.25, 0.15, 0.05]
    } else {
        TINTS
    }
}

fn honeycomb() -> Vec<(i32, i32)> {
    let n: i32 = 6;
    let mut out = Vec::new();
    for r in -n..=n {
        for q in -n..=n {
            if (q + r).abs() <= n {
                out.push((q, r));
            }
        }
    }
    out
}

/// The colour of a honeycomb cell: white at the centre, pure hues around the middle ring,
/// darker towards the rim.
fn honey_color(q: i32, r: i32) -> Color32 {
    let d = q.abs().max(r.abs()).max((q + r).abs()) as f32;
    if d == 0.0 {
        return Color32::WHITE;
    }
    let x = q as f32 + r as f32 / 2.0;
    let y = r as f32 * 0.866;
    // Clockwise from the top: blue, magenta, red, orange, yellow, green, cyan.
    let hue = (y.atan2(x).to_degrees() + 360.0 + 330.0) % 360.0 / 360.0;
    let (s, v) = if d <= 3.0 { (d / 3.0, 1.0) } else { (1.0, 1.0 - (d - 3.0) * 0.2) };
    egui::ecolor::Hsva::new(hue, s, v, 1.0).into()
}

fn hexagon(center: Pos2, size: f32) -> Vec<Pos2> {
    (0..6)
        .map(|i| {
            let a = (60.0 * i as f32 + 30.0).to_radians();
            center + vec2(a.cos(), a.sin()) * size
        })
        .collect()
}

pub(super) fn standard(ui: &mut Ui, width: f32, selected: [u8; 3]) -> Option<[u8; 3]> {
    let size = width / 23.;
    let (area, _) = ui.allocate_exact_size(vec2(width, size * 22.), Sense::hover());
    let center = area.min + vec2(width / 2., size * 10.);
    let mut picked = None;
    let mut index = 0;
    let mut swatch = |p: Pos2, c: Color32, s: f32| {
        let rgb = [c.r(), c.g(), c.b()];
        let label = super::hex_of(rgb);
        let resp = ui.interact(Rect::from_center_size(p, vec2(s * 1.7, s * 1.5)), ui.scope_id().with(("honey", index)), Sense::click());
        index += 1;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected == rgb, label.clone()));
        ui.painter().add(egui::Shape::convex_polygon(hexagon(p, s), c, Stroke::NONE));
        if selected == rgb || resp.hovered() || resp.has_focus() {
            for (scale, color) in [(0.94, Color32::BLACK), (0.76, Color32::WHITE)] {
                ui.painter().add(egui::Shape::closed_line(hexagon(p, s * scale), Stroke::new(1.4, color)));
            }
        }
        if resp.on_hover_text(label).clicked() {
            picked = Some(rgb);
        }
    };
    for (q, r) in honeycomb() {
        let p = center + vec2(size * 1.732 * (q as f32 + r as f32 / 2.), size * 1.5 * r as f32);
        swatch(p, honey_color(q, r), size);
    }
    for k in 0..15 {
        swatch(area.min + vec2((k as f32 + 0.5) * width / 15., size * 21.), Color32::from_gray(255 - (k * 255 / 14) as u8), width / 27.);
    }
    picked
}
#[cfg(test)]
mod tests {
    #[test]
    fn extreme_theme_colors_keep_distinct_shades() {
        for (base, ch) in [(0xffffff, 255u8), (0, 0)] {
            let mut shades = super::tints_for(base).map(|t| gridcraft_engine::model::style::apply_tint([ch; 3], t));
            shades.sort();
            assert!(shades.windows(2).all(|w| w[0] != w[1]));
            assert!(!shades.contains(&[ch; 3]));
        }
    }
}
