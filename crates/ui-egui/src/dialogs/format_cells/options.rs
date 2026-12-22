use super::{Color, Language, Theme, Ui, theme, vec2};
use egui::{Color32, Stroke};
use gridcraft_engine::model::{Fill, PatternType, Style, Underline};

/// Only reconstruct a canonical numeric code. Preserve custom sections, literals,
/// dates, locales and accounting formats byte-for-byte in the custom editor.
pub(super) fn simple_number(code: &str) -> Option<(&'static str, usize, bool)> {
    let (kind, body) = if let Some(v) = code.strip_suffix('%') {
        ("Percentage", v)
    } else if let Some(v) = code.strip_suffix("E+00") {
        ("Scientific", v)
    } else {
        ("Number", code)
    };
    let group = body.starts_with("#,##");
    let rest = body.strip_prefix("#,##").unwrap_or(body).strip_prefix('0')?;
    let decimals = if rest.is_empty() {
        0
    } else {
        let digits = rest.strip_prefix('.')?;
        if digits.is_empty() || digits.len() > 30 || !digits.bytes().all(|b| b == b'0') {
            return None;
        }
        digits.len()
    };
    Some((kind, decimals, group))
}

pub(super) fn precision(ui: &mut Ui, lang: Language, code: &mut String) -> bool {
    let Some((kind, mut places, mut groups)) = simple_number(code) else { return false };
    let before = (places, groups);
    ui.horizontal_wrapped(|ui| {
        let label = ui.label(lang.tr("Decimal places"));
        ui.add(egui::DragValue::new(&mut places).range(0..=30)).labelled_by(label.id);
        if kind == "Number" {
            ui.checkbox(&mut groups, lang.tr("Group thousands"));
        }
    });
    if before == (places, groups) {
        return false;
    }
    *code = String::from(if groups { "#,##0" } else { "0" });
    if places > 0 {
        code.push('.');
        code.push_str(&"0".repeat(places));
    }
    match kind {
        "Percentage" => code.push('%'),
        "Scientific" => code.push_str("E+00"),
        _ => {}
    }
    true
}

pub(super) fn dial(ui: &mut Ui, lang: Language, angle: &mut i16) {
    let t = theme::Tokens::get(ui.ctx());
    let (rect, r) = ui.allocate_exact_size(vec2(84., 72.), egui::Sense::click_and_drag());
    let center = rect.left_center() + vec2(13., 0.);
    if ui.is_enabled()
        && (r.dragged() || r.clicked())
        && let Some(point) = r.interact_pointer_pos()
    {
        let delta = point - center;
        *angle = (-delta.y).atan2(delta.x.max(0.)).to_degrees().round().clamp(-90., 90.) as i16;
    }
    if r.has_focus() && ui.is_enabled() {
        for (key, step) in [(egui::Key::ArrowUp, 1), (egui::Key::ArrowDown, -1)] {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                *angle = (*angle + step).clamp(-90, 90);
            }
        }
    }
    let p = ui.painter();
    for i in -6..=6 {
        let v = egui::Vec2::angled((i as f32 * 15.).to_radians());
        p.line_segment([center + v * if i % 3 == 0 { 27. } else { 31. }, center + v * 34.], Stroke::new(1., t.text_dim));
    }
    let end = center + egui::Vec2::angled(-f32::from(*angle).to_radians()) * 27.;
    p.line_segment([center, end], Stroke::new(2., t.accent));
    p.circle_filled(end, 3., t.accent);
    if r.has_focus() {
        p.rect_stroke(rect, 3., Stroke::new(1., t.accent), egui::StrokeKind::Inside);
    }
    r.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*angle), lang.tr("Orientation (degrees)")));
}

pub(super) fn font_sample(ui: &mut Ui, lang: Language, st: &Style, theme: &Theme) {
    let f = &st.font;
    let font = egui::FontId::new((f.size * 4. / 3.).clamp(9., 36.), theme::cell_family(&f.name, f.bold, f.italic));
    let ink = f.color.resolve(theme).map(theme::color32).unwrap_or(Color32::BLACK);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width().clamp(145., 560.), 58.), egui::Sense::hover());
    let p = ui.painter_at(rect);
    let bg =
        if st.fill.pattern == PatternType::Solid { st.fill.fg.resolve(theme).map(theme::color32).unwrap_or(Color32::WHITE) } else { Color32::WHITE };
    p.rect_filled(rect, 3., bg);
    crate::grid::pattern::paint(&p, rect, &st.fill, theme);
    let text = p.text(rect.center(), egui::Align2::CENTER_CENTER, "Aa Bb 123", font, ink);
    let line = Stroke::new(1., ink);
    if f.strike {
        p.hline(text.x_range(), text.center().y, line);
    }
    if f.underline != Underline::None {
        let x =
            if matches!(f.underline, Underline::SingleAccounting | Underline::DoubleAccounting) { rect.x_range().shrink(6.) } else { text.x_range() };
        p.hline(x, text.bottom() - 2., line);
        if matches!(f.underline, Underline::Double | Underline::DoubleAccounting) {
            p.hline(x, text.bottom() + 1., line);
        }
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{} · {} {} pt", lang.tr("Sample"), f.name, f.size)));
}

pub(super) fn fill(ui: &mut Ui, lang: Language, fill: &mut Fill, theme: &Theme) {
    use PatternType::*;
    let choices = [
        (None, "No Color"),
        (Solid, "Solid"),
        (Gray0625, "6.25%"),
        (Gray125, "12.5%"),
        (Gray25, "25%"),
        (Gray50, "50%"),
        (Gray75, "75%"),
        (DarkHorizontal, "Dark horizontal"),
        (DarkVertical, "Dark vertical"),
        (DarkDown, "Dark down"),
        (DarkUp, "Dark up"),
        (DarkGrid, "Dark grid"),
        (DarkTrellis, "Dark trellis"),
        (LightHorizontal, "Light horizontal"),
        (LightVertical, "Light vertical"),
        (LightDown, "Light down"),
        (LightUp, "Light up"),
        (LightGrid, "Light grid"),
        (LightTrellis, "Light trellis"),
    ];
    let old = fill.pattern;
    let patterned = |p| !matches!(p, None | Solid);
    let background = if patterned(old) { fill.bg } else { fill.fg };
    ui.horizontal_wrapped(|ui| {
        let label = ui.label(lang.tr("Pattern style"));
        egui::ComboBox::from_id_salt("fill-pattern")
            .width(210.)
            .truncate()
            .selected_text(lang.tr(choices.iter().find(|(p, _)| *p == old).map_or("No Color", |(_, n)| *n)))
            .show_ui(ui, |ui| {
                for (pattern, title) in choices {
                    ui.selectable_value(&mut fill.pattern, pattern, lang.tr(title));
                }
            })
            .response
            .labelled_by(label.id);
        if old != fill.pattern {
            if fill.pattern == None {
                *fill = Fill::default();
            } else if fill.pattern == Solid {
                *fill = Fill::solid(if background == Color::Auto { Color::from_hex("#808080").unwrap_or_default() } else { background });
            } else if !patterned(old) {
                fill.bg = background;
                fill.fg = Color::Auto;
            }
        }
        if patterned(fill.pattern) {
            let pick = ui.button(lang.tr("Pattern color"));
            egui::Popup::menu(&pick).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                if let Some(c) = crate::widgets::palette_for(ui, &theme.colors, lang.tr("Automatic"), fill.fg.resolve(theme).map(theme::color32)) {
                    fill.fg = Color::from_hex(&c).unwrap_or_default();
                    ui.close();
                }
            });
        }
    });
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width().clamp(145., 560.), 56.), egui::Sense::hover());
    let color = if fill.pattern == Solid { fill.fg.resolve(theme).map(theme::color32).unwrap_or(Color32::WHITE) } else { Color32::WHITE };
    ui.painter().rect_filled(rect, 3., color);
    crate::grid::pattern::paint(ui.painter(), rect, fill, theme);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, lang.tr("Sample")));
    ui.label(lang.tr("Background Color:"));
    if let Some(c) = crate::widgets::palette_for(ui, &theme.colors, lang.tr("No Color"), if patterned(fill.pattern) { fill.bg.resolve(theme).map(theme::color32) } else if fill.pattern == Solid { Some(color) } else { Option::None }) {
        if patterned(fill.pattern) {
            fill.bg = Color::from_hex(&c).unwrap_or_default();
        } else {
            *fill = Color::from_hex(&c).map(Fill::solid).unwrap_or_default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numeric_controls_leave_complex_codes_to_custom_editor() {
        assert_eq!(simple_number("#,##0.000"), Some(("Number", 3, true)));
        assert_eq!(simple_number("0.00E+00"), Some(("Scientific", 2, false)));
        for code in ["0.00;[Red]-0.00", "dd.mm.yyyy", "0.##", "0.00% \"text\""] {
            assert!(simple_number(code).is_none());
        }
    }
}
