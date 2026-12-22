//! Ribbon-style widgets: icon buttons, large buttons, split buttons, colour palettes, and the
//! message box / toast overlays.

use egui::{Align2, Color32, Rect, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::SheetApp;
pub use crate::code_editor::{Lang, code_editor};
use crate::i18n;
use crate::icons::{self, Icon};
use crate::theme::{self, Cat, Tokens};

/// Translates a label or tooltip for the language of the frame being drawn (English if untranslated).
/// Ribbon chrome all flows through these widgets, so translating here localises it in one place.
fn tr<'a>(ui: &Ui, text: &'a str) -> &'a str {
    i18n::current(ui.ctx()).tr(text)
}

/// Keyboard shortcuts shown after a ribbon tooltip's command name: Excel for Mac's on macOS,
/// Excel for Windows' elsewhere (each one GridCraft binds). Only the name is translated.
const TOOLTIP_SHORTCUTS: &[(&str, &str, &str)] = &[
    ("Save", "⌘S", "Ctrl+S"),
    ("Undo", "⌘Z", "Ctrl+Z"),
    ("Redo", "⌘Y", "Ctrl+Y"),
    ("Paste", "⌘V", "Ctrl+V"),
    ("Cut", "⌘X", "Ctrl+X"),
    ("Copy", "⌘C", "Ctrl+C"),
    ("Bold", "⌘B", "Ctrl+B"),
    ("Italic", "⌘I", "Ctrl+I"),
    ("Underline", "⌘U", "Ctrl+U"),
    ("AutoSum", "⌘⇧T", "Alt+="),
    ("Table", "⌘T", "Ctrl+T"),
    ("Insert Link", "⌘K", "Ctrl+K"),
    ("Filter", "⌘⇧F", "Ctrl+Shift+L"),
    ("Flash Fill", "⌘E", "Ctrl+E"),
    // The Control key, written the way each platform names it. macOS's ⌃ is supplied by its
    // system fonts; elsewhere the Windows spelling avoids a glyph no bundled face has.
    ("Show Formulas", "⌃`", "Ctrl+`"),
];

/// The shortcut a ribbon tooltip shows after `tip`, for this platform (`mac`).
pub fn tooltip_shortcut(tip: &str, mac: bool) -> Option<&'static str> {
    TOOLTIP_SHORTCUTS.iter().find(|(name, _, _)| *name == tip).map(|(_, m, other)| if mac { *m } else { *other })
}

/// A ribbon tooltip: the translated command name, then its shortcut for this platform, as Excel
/// shows them ("Bold (Ctrl+B)" on Windows, "Bold (⌘B)" on macOS).
fn tip_text(ui: &Ui, tip: &str) -> String {
    // A name shared with a two-line ribbon label (Czech "Automatický\nsoučet") reads as one line.
    let name = tr(ui, tip).replace('\n', " ");
    let text = match tooltip_shortcut(tip, ui.ctx().os() == egui::os::OperatingSystem::Mac) {
        Some(keys) => format!("{name} ({keys})"),
        None => name,
    };
    // A tooltip must not paint a tofu box on a host whose faces lack one of its symbols.
    if text.chars().any(|c| theme::symbol_fallback(c).is_some()) { theme::available_text(ui, &text) } else { text }
}

/// A flat square icon button with hover highlight and tooltip.
pub fn icon_button(ui: &mut Ui, icon: Icon, color: Color32, tip: &str, size: egui::Vec2) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let t = Tokens::get(ui.ctx());
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, 4.0, t.pressed);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, t.hover);
    }
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(16.0, 16.0)), icon, color);
    resp.on_hover_text(tip_text(ui, tip))
}

/// A button for a character the interface inserts (the Symbol gallery). When the current font set
/// has no glyph for it, the code-drawn icon with the same meaning is painted instead of a tofu
/// box. Only the button's appearance changes: clicking still inserts the exact requested character.
pub fn glyph_button(ui: &mut Ui, ch: char, tip: &str) -> Response {
    let font = theme::ui_font(13.0);
    let has_glyph = ui.ctx().fonts_mut(|f| f.has_glyph(&font, ch));
    if !has_glyph && let Some(icon) = icons::fallback_for_symbol(ch) {
        return icon_button(ui, icon, Tokens::get(ui.ctx()).text, tip, vec2(24.0, 22.0));
    }
    // An unknown future character without a fallback icon still gets a readable label.
    let label = if has_glyph { ch.to_string() } else { format!("U+{:04X}", ch as u32) };
    ui.button(label).on_hover_text(tip_text(ui, tip))
}

/// A toggle-able small button (e.g. Bold) showing a checked state.
pub fn toggle_button(ui: &mut Ui, icon: Icon, on: bool, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 24.0), Sense::click());
    let t = Tokens::get(ui.ctx());
    if on {
        ui.painter().rect_filled(rect, 4.0, t.pressed);
        ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, t.separator), StrokeKind::Inside);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, t.hover);
    }
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(16.0, 16.0)), icon, t.text);
    resp.on_hover_text(tip_text(ui, tip))
}

/// Large ribbon button: 32px icon over a one- or two-line label.
pub fn big_button(ui: &mut Ui, icon: Icon, label: &str, tip: &str, dropdown: bool) -> Response {
    let t = Tokens::get(ui.ctx());
    let label = tr(ui, label);
    let (lines, w) = big_label(ui, label, dropdown);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 72.0), Sense::click());
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, 5.0, t.pressed);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 5.0, t.hover);
    }
    icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.center().x, rect.top() + 21.0), vec2(30.0, 30.0)), icon, t.text);
    paint_big_label(ui, rect, &lines, dropdown);
    let name = if label.is_empty() { tr(ui, tip) } else { label }.replace('\n', " ");
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &name));
    resp.on_hover_text(tip_text(ui, tip))
}

/// Large split button (Formulas › AutoSum): the icon runs the default action, the label and its
/// arrow open the menu. Returns the (main, arrow) responses; their accessible names are the label
/// and "<label> options".
pub fn big_split_button(ui: &mut Ui, icon: Icon, label: &str, tip: &str) -> (Response, Response) {
    let t = Tokens::get(ui.ctx());
    let label = tr(ui, label);
    let (lines, w) = big_label(ui, label, true);
    let (rect, _) = ui.allocate_exact_size(vec2(w, 72.0), Sense::hover());
    let split = rect.top() + 38.0;
    let main_rect = Rect::from_min_max(rect.min, pos2(rect.right(), split));
    let arrow_rect = Rect::from_min_max(pos2(rect.left(), split), rect.max);
    let main = ui.interact(main_rect, ui.scope_id().with((label, "big-split-main")), Sense::click());
    let arrow = ui.interact(arrow_rect, ui.scope_id().with((label, "big-split-arrow")), Sense::click());
    if main.hovered() || arrow.hovered() {
        ui.painter().rect_filled(rect, 5.0, t.hover);
        ui.painter().line_segment([pos2(rect.left() + 4.0, split), pos2(rect.right() - 4.0, split)], Stroke::new(1.0, t.separator));
    }
    for (part, rect) in [(&main, main_rect), (&arrow, arrow_rect)] {
        if part.is_pointer_button_down_on() {
            ui.painter().rect_filled(rect, 5.0, t.pressed);
        }
        if part.has_focus() {
            ui.painter().rect_stroke(rect.shrink(1.0), 4.0, Stroke::new(1.5, t.accent), StrokeKind::Inside);
        }
    }
    icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.center().x, rect.top() + 21.0), vec2(30.0, 30.0)), icon, t.text);
    paint_big_label(ui, rect, &lines, true);
    let name = label.replace('\n', " ");
    let enabled = ui.is_enabled();
    main.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &name));
    arrow.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, format!("{name} options")));
    let tip = tip_text(ui, tip);
    (main.on_hover_text(tip.clone()), arrow.on_hover_text(tip))
}

/// Size of the dropdown arrow beside a big button's last label line.
const BIG_ARROW: f32 = 10.0;

/// A big button's label lines, laid out, and the width the button needs for them.
fn big_label(ui: &Ui, label: &str, dropdown: bool) -> (Vec<std::sync::Arc<egui::Galley>>, f32) {
    let t = Tokens::get(ui.ctx());
    let font = theme::ui_font(11.5);
    let lines: Vec<_> = label.split('\n').map(|line| ui.painter().layout_no_wrap(line.to_string(), font.clone(), t.text)).collect();
    let arrow_space = if dropdown { 4.0 + BIG_ARROW } else { 0.0 };
    let text_w = lines.iter().enumerate().map(|(i, line)| line.size().x + if i + 1 == lines.len() { arrow_space } else { 0.0 }).fold(0.0, f32::max);
    (lines, (text_w + 12.0).max(44.0))
}

/// Paints a big button's label lines in `rect`, with the dropdown arrow beside the last one.
fn paint_big_label(ui: &Ui, rect: Rect, lines: &[std::sync::Arc<egui::Galley>], dropdown: bool) {
    let t = Tokens::get(ui.ctx());
    let arrow_space = if dropdown { 4.0 + BIG_ARROW } else { 0.0 };
    for (i, line) in lines.iter().enumerate() {
        let has_arrow = dropdown && i + 1 == lines.len();
        let line_w = line.size().x + if has_arrow { arrow_space } else { 0.0 };
        let left = rect.center().x - line_w / 2.0;
        let y = rect.top() + 46.0 + i as f32 * 13.0;
        ui.painter().galley(pos2(left, y - line.size().y / 2.0), line.clone(), t.text);
        if has_arrow {
            icons::paint(
                ui.painter(),
                Rect::from_center_size(pos2(left + line_w - BIG_ARROW / 2.0, y + 1.0), vec2(BIG_ARROW, BIG_ARROW)),
                Icon::Chevron,
                t.text_dim,
            );
        }
    }
}

/// Small ribbon button: 16px icon with optional label to the right.
pub fn small_button(ui: &mut Ui, icon: Icon, label: &str, tip: &str, dropdown: bool) -> Response {
    small_button_accent(ui, icon, None, label, tip, dropdown)
}

/// Small ribbon button whose icon takes an accent colour (see [`icons::paint_accent`]); `None`
/// draws it like [`small_button`]. A labelled button reports its label to accessibility.
pub fn small_button_accent(ui: &mut Ui, icon: Icon, accent: Option<Color32>, label: &str, tip: &str, dropdown: bool) -> Response {
    let t = Tokens::get(ui.ctx());
    let font = theme::ui_font(12.5);
    let label = tr(ui, label);
    let tw = if label.is_empty() { 0.0 } else { ui.painter().layout_no_wrap(label.to_string(), font.clone(), t.text).size().x + 6.0 };
    let w = 24.0 + tw + if dropdown { 12.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 23.0), Sense::click());
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, 4.0, t.pressed);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, t.hover);
    }
    icons::paint_accent(ui.painter(), Rect::from_center_size(pos2(rect.left() + 12.0, rect.center().y), vec2(16.0, 16.0)), icon, t.text, accent);
    if !label.is_empty() {
        ui.painter().text(pos2(rect.left() + 24.0, rect.center().y), Align2::LEFT_CENTER, label, font, t.text);
    }
    if dropdown {
        icons::paint(
            ui.painter(),
            Rect::from_center_size(pos2(rect.right() - 7.0, rect.center().y + 1.0), vec2(10.0, 10.0)),
            Icon::Chevron,
            t.text_dim,
        );
    }
    // The accessible name is the label, or the tooltip for an icon-only button.
    let name = if label.is_empty() { tr(ui, tip) } else { label };
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    resp.on_hover_text(tip_text(ui, tip))
}

/// Small labelled toggle button (Use Relative References): drawn pressed while `on`. Its
/// accessible role is a checkbox, selected while `on`.
pub fn small_toggle_button(ui: &mut Ui, icon: Icon, label: &str, tip: &str, on: bool) -> Response {
    let t = Tokens::get(ui.ctx());
    let font = theme::ui_font(12.5);
    let label = tr(ui, label);
    let tw = ui.painter().layout_no_wrap(label.to_string(), font.clone(), t.text).size().x + 6.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(24.0 + tw, 23.0), Sense::click());
    if on || resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, 4.0, t.pressed);
        ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, t.separator), StrokeKind::Inside);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, t.hover);
    }
    let color = if ui.is_enabled() { t.text } else { t.text_disabled };
    icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.left() + 12.0, rect.center().y), vec2(16.0, 16.0)), icon, color);
    ui.painter().text(pos2(rect.left() + 24.0, rect.center().y), Align2::LEFT_CENTER, label, font, color);
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, on, label));
    resp.on_hover_text(tip_text(ui, tip))
}

/// A split button: main part runs the default action, the arrow opens a menu.
/// Returns (main clicked, arrow response).
pub fn split_button(ui: &mut Ui, icon: Icon, accent: Option<Color32>, tip: &str) -> (bool, Response) {
    split_button_with_icon(ui, accent, tip, None, |painter, rect, color| icons::paint(painter, rect, icon, color))
}

/// A split button whose main icon is drawn by the caller.
/// Its interaction regions, tooltip and arrow are identical to `split_button`. `state` is what
/// the icon shows (already translated); it joins the main part's accessible name.
pub fn split_button_with_icon(
    ui: &mut Ui,
    accent: Option<Color32>,
    tip: &str,
    state: Option<&str>,
    paint_icon: impl FnOnce(&egui::Painter, Rect, Color32),
) -> (bool, Response) {
    let t = Tokens::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(38.0, 24.0), Sense::hover());
    let main = Rect::from_min_size(rect.min, vec2(25.0, 24.0));
    let arrow = Rect::from_min_max(pos2(main.right(), rect.top()), rect.max);
    let m = ui.interact(main, ui.scope_id().with((tip, "main")), Sense::click());
    let a = ui.interact(arrow, ui.scope_id().with((tip, "arrow")), Sense::click());
    if let Some(state) = state {
        let enabled = ui.is_enabled();
        let name = format!("{}: {state}", tr(ui, tip).replace('\n', " "));
        m.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &name));
    }
    if m.hovered() || a.hovered() {
        ui.painter().rect_filled(rect, 4.0, t.hover);
        ui.painter().line_segment([pos2(main.right(), rect.top() + 3.0), pos2(main.right(), rect.bottom() - 3.0)], Stroke::new(1.0, t.separator));
    }
    paint_icon(ui.painter(), Rect::from_center_size(main.center() - vec2(0.0, 2.0), vec2(16.0, 16.0)), t.text);
    if let Some(c) = accent {
        ui.painter().rect_filled(Rect::from_min_size(pos2(main.left() + 4.0, main.bottom() - 5.0), vec2(17.0, 3.0)), 0.0, c);
    }
    icons::paint(ui.painter(), Rect::from_center_size(arrow.center(), vec2(10.0, 10.0)), Icon::Chevron, t.text_dim);
    (m.on_hover_text(tip_text(ui, tip)).clicked(), a)
}

/// A small ribbon split button with a label (Error Checking): the icon and label run the default
/// action, the arrow at the right opens a menu. Returns (main response, arrow response).
pub fn small_split_button(ui: &mut Ui, icon: Icon, label: &str, tip: &str) -> (Response, Response) {
    let t = Tokens::get(ui.ctx());
    let font = theme::ui_font(12.5);
    let label = tr(ui, label);
    let tw = ui.painter().layout_no_wrap(label.to_string(), font.clone(), t.text).size().x + 6.0;
    let (rect, _) = ui.allocate_exact_size(vec2(24.0 + tw + 14.0, 23.0), Sense::hover());
    let main = Rect::from_min_size(rect.min, vec2(24.0 + tw, rect.height()));
    let arrow = Rect::from_min_max(pos2(main.right(), rect.top()), rect.max);
    let m = ui.interact(main, ui.scope_id().with((tip, "main")), Sense::click());
    let a = ui.interact(arrow, ui.scope_id().with((tip, "arrow")), Sense::click());
    let name = label.replace('\n', " ");
    let enabled = ui.is_enabled();
    m.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &name));
    a.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, format!("{name} options")));
    if m.hovered() || a.hovered() {
        ui.painter().rect_filled(rect, 4.0, t.hover);
        for (part, r) in [(&m, main), (&a, arrow)] {
            if part.is_pointer_button_down_on() {
                ui.painter().rect_filled(r, 4.0, t.pressed);
            }
        }
        ui.painter().line_segment([pos2(main.right(), rect.top() + 3.0), pos2(main.right(), rect.bottom() - 3.0)], Stroke::new(1.0, t.separator));
    }
    icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.left() + 12.0, rect.center().y), vec2(16.0, 16.0)), icon, t.text);
    ui.painter().text(pos2(rect.left() + 24.0, rect.center().y), Align2::LEFT_CENTER, label, font, t.text);
    icons::paint(ui.painter(), Rect::from_center_size(pos2(arrow.center().x, rect.center().y + 1.0), vec2(10.0, 10.0)), Icon::Chevron, t.text_dim);
    let tip = tip_text(ui, tip);
    (m.on_hover_text(tip.clone()), a.on_hover_text(tip))
}

/// A one-line text field for a value stored in the workbook, which callers reload every frame. The text being typed is
/// kept in egui memory until the field loses focus, then returned to commit (`None` when Escape cancels the edit).
pub fn committed_text(ui: &mut Ui, id: egui::Id, current: &str, width: Option<f32>) -> Option<String> {
    let width = width.unwrap_or(ui.spacing().text_edit_width);
    let draft = id.with("draft");
    let mut text = ui.data_mut(|d| d.get_temp::<String>(draft)).unwrap_or_else(|| current.to_string());
    let r = ui.add(egui::TextEdit::singleline(&mut text).id(id).desired_width(width));
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(draft));
        return (!crate::framework::escape_pressed(ui.ctx())).then_some(text);
    }
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(draft, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(draft));
    }
    None
}

/// How many custom colours the palette's Recent Colors row remembers.
pub const RECENT_COLORS: usize = 10;

/// `#RRGGBB` for a colour.
pub fn hex_of(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

/// A colour typed as `#RRGGBB`, `RRGGBB`, `#RGB` or `RGB` (any case, spaces around it ignored).
pub fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let t = text.trim();
    let t = t.strip_prefix('#').unwrap_or(t);
    let digits: Vec<u32> = t.chars().map(|c| c.to_digit(16)).collect::<Option<_>>()?;
    let byte = |hi: u32, lo: u32| u8::try_from(hi * 16 + lo).ok();
    match digits[..] {
        [r, g, b] => Some([byte(r, r)?, byte(g, g)?, byte(b, b)?]),
        [r1, r2, g1, g2, b1, b2] => Some([byte(r1, r2)?, byte(g1, g2)?, byte(b1, b2)?]),
        _ => None,
    }
}

/// Puts `hex` first in the recent colours, once, keeping at most [`RECENT_COLORS`].
pub fn remember_color(recent: &mut Vec<String>, hex: &str) {
    let hex = hex.to_ascii_uppercase();
    recent.retain(|h| *h != hex);
    recent.insert(0, hex);
    recent.truncate(RECENT_COLORS);
}

/// Returns the stable id for the recent-colors cache.
fn recent_colors_id() -> egui::Id {
    egui::Id::unique("gridcraft.recent_colors")
}

mod spectrum;

/// The More Colors… picker's state while it is open in a palette.
#[derive(Clone)]
struct MoreColors {
    standard: bool,
    original: Option<Color32>,
    hsva: egui::ecolor::Hsva,
    hex: String,
}

impl MoreColors {
    fn new(rgb: [u8; 3], original: Option<Color32>) -> Self {
        Self { standard: false, original, hsva: egui::ecolor::Hsva::from_srgb(rgb), hex: hex_of(rgb) }
    }
}

/// Our colour palette (theme row + tints + standard colours, then Recent Colors and More Colors…),
/// returns a picked hex colour, `Some("none")` for No Fill/Automatic. Arrow keys move a highlight
/// through the swatches and Enter applies; the key events are stripped so the grid behind the popup
/// does not also react (not while More Colors… is open, whose boxes take the keys).
pub fn color_palette(ui: &mut Ui, theme_colors: &[u32; 12], none_label: &str) -> Option<String> {
    palette(ui, theme_colors, none_label, true, None)
}

/// [`color_palette`] without More Colors…, for a menu that closes on any click inside it (a sub-menu
/// of a context menu), where the picker would vanish as soon as it is used. Recent Colors stays.
pub fn color_palette_fixed(ui: &mut Ui, theme_colors: &[u32; 12], none_label: &str) -> Option<String> {
    palette(ui, theme_colors, none_label, false, None)
}

pub fn palette_for(ui: &mut Ui, colors: &[u32; 12], label: &str, current: Option<Color32>) -> Option<String> {
    palette(ui, colors, label, true, current)
}

/// The palette has a fixed ten-column pitch. Its width is independent of the
/// surrounding menu, form and default Grid column width.
fn palette(ui: &mut Ui, theme_colors: &[u32; 12], none_label: &str, more_colors: bool, current: Option<Color32>) -> Option<String> {
    const COLS: usize = 10;
    const GRID: f32 = 238.;
    const GAP: f32 = 12.;
    const PICKER: f32 = GRID;
    let t = Tokens::get(ui.ctx());
    let lang = i18n::current(ui.ctx());
    let pal_id = ui.scope_id().with("__color_palette");
    let more_id = pal_id.with("more");
    let mut more: Option<MoreColors> = ui.data_mut(|d| d.get_temp(more_id)).unwrap_or(None);
    let mut recent: Vec<String> = ui.ctx().data(|d| d.get_temp(recent_colors_id())).unwrap_or_default();
    let mut picked = None;
    let popup = ui.stack().contained_in(egui::UiKind::Menu) || ui.stack().contained_in(egui::UiKind::Popup);
    // A popup can resize to the viewport, while an inline editor must stay
    // inside its column. In a narrow layout the picker replaces the swatches.
    let viewport = (ui.ctx().content_rect().width() - 40.).max(180.);
    let room = if popup { viewport } else { ui.available_width().min(viewport) };
    // Keep the swatches anchored when the editor opens, including near the
    // right edge of the window. Reserve space for the popup frame.
    let right_room = ui.ctx().content_rect().right() - ui.max_rect().left() - 16.;
    let wide = room.min(right_room) >= GRID + GAP + PICKER;
    let width = GRID.min(room.max(180.));
    // Escape dismisses the inline colour editor before the surrounding dialog.
    if more.is_some() && !popup && !egui::Popup::is_any_open(ui.ctx()) && crate::framework::consume_escape(ui.ctx()) {
        more = None;
    }
    let editing = more.is_some();
    if popup {
        ui.set_width(if wide && editing { GRID + GAP + PICKER } else { width });
    }
    let std_hex = ["#C00000", "#FF0000", "#FFC000", "#FFFF00", "#92D050", "#00B050", "#00B0F0", "#0070C0", "#002060", "#7030A0"];
    let contrast_id = egui::Id::unique("gridcraft.palette.contrast");
    let contrast = ui.data_mut(|d| d.get_temp::<bool>(contrast_id)).unwrap_or_default();
    let standard_row = if contrast { 1 } else { 6 };
    let row_count = standard_row + 1 + usize::from(!recent.is_empty());
    let recent_count = recent.len();
    let row_len = |r: usize| if r > standard_row { recent_count } else { COLS };
    let focus = ui.memory(|m| m.focused());
    let active = (0..row_count).find_map(|r| (0..row_len(r)).find(|&c| Some(pal_id.with((r, c))) == focus).map(|c| (r, c)));
    let mut target = None;
    if active.is_some() || (popup && !editing) {
        use egui::Key;
        let arrow = ui.input_mut(|i| {
            [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown].into_iter().find(|&k| i.consume_key(egui::Modifiers::NONE, k))
        });
        if let Some(key) = arrow {
            let (mut r, mut c) = active.unwrap_or_default();
            match key {
                Key::ArrowLeft => c = (c + row_len(r) - 1) % row_len(r),
                Key::ArrowRight => c = (c + 1) % row_len(r),
                Key::ArrowUp => r = r.saturating_sub(1),
                Key::ArrowDown if active.is_some() => r = (r + 1).min(row_count - 1),
                _ => {}
            }
            target = Some((r, c.min(row_len(r) - 1)));
        }
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.horizontal_top(|ui| {
            if !editing || wide {
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = vec2(2., 2.);
                    let step = ((width + 2.) / COLS as f32).floor();
                    let side = step - 2.;
                    if ui.button(lang.tr(none_label)).clicked() {
                        picked = Some("none".into());
                    }
                    let mut high = contrast;
                    if more_colors && ui.checkbox(&mut high, lang.tr("High-contrast only")).changed() {
                        ui.data_mut(|d| d.insert_temp(contrast_id, high));
                        ui.ctx().request_repaint();
                    }
                    for r in 0..row_count {
                        if let Some(key) = match r {
                            0 => Some("Theme Colors"),
                            i if i == standard_row => Some("Standard Colors"),
                            i if i > standard_row => Some("Recent Colors"),
                            _ => None,
                        } {
                            ui.add_space(3.);
                            ui.label(egui::RichText::new(lang.tr(key)).small());
                        }
                        // Allocate a single strip. Every row has identical coordinates and hit areas.
                        let (_, strip) = ui.allocate_space(vec2(width, side));
                        for c in 0..row_len(r) {
                            let rgb = if r < standard_row {
                                let base = theme_colors[c];
                                let tint = if r == 0 { 0. } else { spectrum::tints_for(base)[r - 1] };
                                gridcraft_engine::model::style::apply_tint([(base >> 16) as u8, (base >> 8) as u8, base as u8], tint)
                            } else {
                                parse_hex(if r == standard_row { std_hex[c] } else { &recent[c] }).unwrap_or_default()
                            };
                            let hex = hex_of(rgb);
                            let rect = Rect::from_min_size(strip.min + vec2(c as f32 * step, 0.), vec2(side, side));
                            let resp = ui.interact(rect, pal_id.with((r, c)), Sense::click());
                            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &hex));
                            let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
                            if target == Some((r, c)) {
                                ui.memory_mut(|m| m.request_focus_with_filter(resp.id, filter));
                                resp.scroll_to_me(None);
                            } else if resp.has_focus() {
                                ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, filter));
                            }
                            ui.painter().rect_filled(rect, 2., Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
                            ui.painter().rect_stroke(rect, 2., Stroke::new(1., t.separator), StrokeKind::Inside);
                            if resp.hovered() || resp.has_focus() {
                                ui.painter().rect_stroke(rect, 2., Stroke::new(1.5, t.cat(Cat::Orange)), StrokeKind::Outside);
                            }
                            if resp.on_hover_text(&hex).clicked() {
                                picked = Some(hex);
                                ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                            }
                        }
                    }
                    if more_colors {
                        ui.add_space(4.);
                        if ui.selectable_label(editing, lang.tr("More Colors…")).clicked() {
                            let start = current.map(|c| [c.r(), c.g(), c.b()]).or_else(|| recent.first().and_then(|h| parse_hex(h))).unwrap_or([0x44, 0x72, 0xC4]);
                            more = (!editing).then(|| MoreColors::new(start, current));
                            ui.ctx().request_repaint();
                        }
                    }
                });
            }
            if editing && let Some(m) = more.as_mut() {
                let done = ui
                    .vertical(|ui| {
                        let pane = if wide { PICKER } else { width };
                        ui.set_width(pane);
                        ui.spacing_mut().item_spacing = vec2(4., 4.);
                        ui.spacing_mut().slider_width = pane;
                        let mut done = false;
                        let mut accept_hex = false;
                        ui.horizontal_wrapped(|ui| {
                            ui.selectable_value(&mut m.standard, true, lang.tr("Standard"));
                            ui.selectable_value(&mut m.standard, false, lang.tr("Custom"));
                        });
                        if m.standard {
                            if let Some(rgb) = spectrum::standard(ui, pane, m.hsva.to_srgb()) {
                                m.hsva = egui::ecolor::Hsva::from_srgb(rgb);
                                m.hex = hex_of(rgb);
                            }
                        } else if egui::color_picker::color_picker_hsva_2d(ui, &mut m.hsva, egui::color_picker::Alpha::Opaque) {
                            m.hex = hex_of(m.hsva.to_srgb());
                        }
                        ui.horizontal_wrapped(|ui| {
                            let label = ui.label(lang.tr("Hex"));
                            let r = ui.add(egui::TextEdit::singleline(&mut m.hex).desired_width(65.0).char_limit(7)).labelled_by(label.id);
                            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                accept_hex = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) && parse_hex(&m.hex).is_some();
                            }
                            if r.changed()
                                && let Some(c) = parse_hex(&m.hex)
                            {
                                m.hsva = egui::ecolor::Hsva::from_srgb(c);
                            }
                            let c = m.hsva.to_srgb();
                            let (sw, _) = ui.allocate_exact_size(vec2(24.0, 18.0), Sense::hover());
                            ui.painter().rect_filled(sw, 1.0, Color32::from_rgb(c[0], c[1], c[2]));
                            ui.painter().rect_stroke(sw, 1.0, Stroke::new(1.0, Color32::from_gray(160)), StrokeKind::Inside);
                            ui.label(egui::RichText::new(lang.tr("Color|New")).small());
                        });
                        if let Some(original) = m.original {
                            ui.horizontal(|ui| {
                                let (rect, _) = ui.allocate_exact_size(vec2(24., 18.), Sense::hover());
                                ui.painter().rect_filled(rect, 1., original);
                                ui.small(format!("{} {}", lang.tr("Current color"), hex_of([original.r(), original.g(), original.b()])));
                            });
                        }
                        ui.horizontal(|ui| {
                            if ui.add_enabled(parse_hex(&m.hex).is_some(), egui::Button::new(format!("  {}  ", lang.tr("OK")))).clicked() || accept_hex {
                                let c = parse_hex(&m.hex).unwrap_or_else(|| m.hsva.to_srgb());
                                let hex = hex_of(c);
                                remember_color(&mut recent, &hex);
                                picked = Some(hex);
                                done = true;
                            }
                            if ui.button(lang.tr("Cancel")).clicked() {
                                done = true;
                            }
                        });

                        done
                    })
                    .inner;
                if done {
                    more = None;
                }
            }
        });
    });
    if picked.is_some() {
        more = None;
    }
    ui.ctx().data_mut(|d| d.insert_temp(recent_colors_id(), recent));
    ui.data_mut(|d| d.insert_temp(more_id, more));
    picked
}

/// Draws the modal warning/error message; OK, Enter or Esc clears it and restores editor focus when an edit exists.
pub fn message_box(app: &mut SheetApp, ctx: &egui::Context) {
    let Some((title, msg)) = app.message.clone() else { return };
    let title = app.ui.language.tr(&title).to_owned();
    let msg = app.ui.language.tr_error(&msg);
    // Dismissal keys belong to this message, not `Modal` or the dialog underneath; key-repeat and modified
    // Enter/Escape events are drained up front without dismissing the alert or closing the open dialog.
    let (enter, escape) = ctx.input_mut(|i| {
        let (mut enter, mut escape) = (false, false);
        i.events.retain(|e| match e {
            egui::Event::Key { key: egui::Key::Enter, pressed: true, repeat, modifiers, .. } => {
                if !*repeat && modifiers.is_none() {
                    enter = true;
                }
                false
            }
            egui::Event::Key { key: egui::Key::Escape, pressed: true, repeat, modifiers, .. } => {
                if !*repeat && modifiers.is_none() {
                    escape = true;
                }
                false
            }
            _ => true,
        });
        (enter, escape)
    });
    let mut close = enter || escape || crate::framework::take_window_cancel(ctx);
    egui::Modal::new(egui::Id::unique("message_box")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
            let t = Tokens::get(ui.ctx());
            ui.painter().circle_filled(r.center(), 16.0, t.warning);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, "!", theme::ui_bold(20.0), t.on_warning);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(title).strong());
                ui.add(egui::Label::new(msg).wrap());
            });
        });
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("  OK  ").clicked() {
                close = true;
            }
        });
    });
    if close {
        app.message = None;
        // Back to the entry the message was about (a validation alert, a formula error), so it can
        // be fixed from the keyboard without clicking the cell again.
        if let Some(ed) = &mut app.editor {
            ed.request_focus = true;
        }
    }
}

/// Shows a translated toast for 2.5 seconds and clears it after the deadline.
pub fn toast(app: &mut SheetApp, ctx: &egui::Context) {
    let Some((msg, at)) = app.toast.clone() else { return };
    if crate::now_ms() - at > 2500.0 {
        app.toast = None;
        return;
    }
    let msg = app.ui.language.tr_error(&msg);
    let Some(rect) = app.grid.rect else { return };
    egui::Area::new(egui::Id::unique("toast")).fixed_pos(pos2(rect.center().x - 160.0, rect.bottom() - 48.0)).order(egui::Order::Tooltip).show(
        ctx,
        |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width(320.0);
                let label = ui.label(msg);
                ui.ctx().accesskit_node_builder(label.id, |node| node.set_live(egui::accesskit::Live::Polite));
            });
        },
    );
    ctx.request_repaint_after(std::time::Duration::from_millis(200));
}

/// The info bar under the ribbon (Excel's message-bar slot). Shows an open-time notice with an
/// optional action button and a dismiss ✕. Returns nothing; dismissing clears `app.notice`.
pub fn notice_bar(app: &mut SheetApp, ui: &mut Ui) {
    let Some(notice) = app.notice.clone() else { return };
    let t = Tokens::get(ui.ctx());
    let (bg, border) = match notice.kind {
        crate::NoticeKind::Warning => (t.notice_warn_bg, t.notice_warn_border),
        crate::NoticeKind::Info => (t.notice_info_bg, t.notice_info_border),
    };
    let mut dismiss = false;
    let mut action: Option<(String, String)> = None;
    egui::Panel::top("notice_bar").frame(egui::Frame::NONE.fill(bg).inner_margin(egui::Margin::symmetric(12, 4))).show(ui, |ui| {
        // A long warning scrolls inside the bar rather than taking over the window.
        let max_text_height = (ui.ctx().viewport_rect().height() * 0.2).clamp(48.0, 120.0);
        // Bottom border as a 1px strip spanning the bar.
        let bar = ui.max_rect();
        ui.painter().rect_stroke(bar, 0.0, Stroke::new(1.0, border), StrokeKind::Inside);
        // Lay out the controls before wrapping the message so a long warning cannot push them offscreen.
        egui::containers::Sides::new().shrink_left().wrap().show(
            ui,
            |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                icons::paint(
                    ui.painter(),
                    r,
                    match notice.kind {
                        crate::NoticeKind::Warning => Icon::Lock,
                        crate::NoticeKind::Info => Icon::Note,
                    },
                    border,
                );
                ui.add_space(6.0);
                // `Sides` centres its children, so the scroll area sits in a top-down layout to shrink to its text.
                ui.vertical(|ui| {
                    egui::ScrollArea::vertical().max_height(max_text_height).min_scrolled_height(max_text_height).show(ui, |ui| {
                        ui.label(egui::RichText::new(&notice.text).font(theme::ui_font(12.5)).color(t.text));
                        if notice.details.len() > 1 || notice.details.first().is_some_and(|m| m != &notice.text) {
                            egui::CollapsingHeader::new(format!("{} ({})", app.ui.language.tr("Import details"), notice.details.len()))
                                .id_salt(("import", app.session.active_window()))
                                .show(ui, |ui| {
                                    for message in notice.details.iter() {
                                        ui.label(message.as_str());
                                    }
                                });
                        }
                    });
                });
            },
            |ui| {
                if icon_button(ui, Icon::Close, t.text_dim, app.ui.language.tr("Dismiss"), vec2(20.0, 20.0)).clicked() {
                    dismiss = true;
                }
                if let Some((label, dialog)) = &notice.action
                    && ui.button(egui::RichText::new(label).font(theme::ui_font(12.5))).clicked()
                {
                    action = Some((label.clone(), dialog.clone()));
                }
            },
        );
    });
    if let Some((_, dialog)) = action {
        app.open_dialog(&dialog, serde_json::json!({}));
    }
    if dismiss {
        app.notice = None;
    }
}

#[cfg(test)]
mod color_tests {
    use super::*;

    #[test]
    fn hex_is_read_in_the_forms_people_type() {
        assert_eq!(parse_hex("#1A2b3C"), Some([0x1A, 0x2B, 0x3C]));
        assert_eq!(parse_hex(" 1a2b3c "), Some([0x1A, 0x2B, 0x3C]));
        assert_eq!(parse_hex("#f80"), Some([0xFF, 0x88, 0x00]));
        for bad in ["", "#", "#12", "#1234", "#12345", "#1234567", "#12345G", "##123456", "é12345"] {
            assert_eq!(parse_hex(bad), None, "{bad:?}");
        }
        assert_eq!(hex_of([0, 10, 255]), "#000AFF");
    }

    #[test]
    fn recent_colours_keep_the_newest_first_once_each_and_at_most_ten() {
        let mut r = Vec::new();
        for i in 0..12u8 {
            remember_color(&mut r, &hex_of([i, 0, 0]));
        }
        assert_eq!(r.len(), RECENT_COLORS);
        assert_eq!(r[0], "#0B0000");
        remember_color(&mut r, "#050000");
        remember_color(&mut r, "#0b0000");
        assert_eq!(&r[..2], ["#0B0000", "#050000"]);
        assert_eq!(r.iter().filter(|h| *h == "#050000").count(), 1);
        assert_eq!(r.len(), RECENT_COLORS);
    }
}

#[cfg(test)]
mod glyph_button_tests {
    use super::*;

    #[test]
    /// The `✓` gallery button paints vector paths instead of the missing character.
    fn a_symbol_with_no_bundled_glyph_paints_a_code_icon() {
        // ✓ has no bundled egui face. The gallery button must paint Icon::Check (vector paths),
        // not the missing character, without weakening the font or accessibility policy.
        let ctx = egui::Context::default();
        ctx.set_fonts(egui::FontDefinitions::default());
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let response = glyph_button(ui, '✓', "Insert check mark");
            assert!(response.rect.width() > 0.0);
        });
        out.textures_delta.clear();
        assert!(!out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text.contains('✓'))));
        assert!(out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Path(_))), "the code-drawn check must paint vector paths");
    }
}

#[cfg(test)]
mod tooltip_shortcut_tests {
    use super::tooltip_shortcut;

    #[test]
    /// Windows/Linux tooltips use Ctrl/Alt shortcuts and macOS uses Command glyphs; a command without a shortcut reports none.
    fn tooltips_show_each_platforms_own_shortcut() {
        // #1191: Windows and Linux show Excel for Windows' shortcuts, never the Mac ⌘ ones.
        assert_eq!(tooltip_shortcut("Bold", false), Some("Ctrl+B"));
        assert_eq!(tooltip_shortcut("AutoSum", false), Some("Alt+="));
        assert_eq!(tooltip_shortcut("Filter", false), Some("Ctrl+Shift+L"));
        assert_eq!(tooltip_shortcut("Bold", true), Some("⌘B"));
        assert_eq!(tooltip_shortcut("Filter", true), Some("⌘⇧F"));
        // Search commands has no shortcut of its own (Ctrl+Shift+Space selects all).
        assert_eq!(tooltip_shortcut("Search commands", false), None);
        for (name, mac, other) in super::TOOLTIP_SHORTCUTS {
            assert!(!other.contains(['⌘', '⇧', '⌥']), "{name}: {other}");
            assert!(mac.starts_with('⌘') || mac.starts_with('⌃'), "{name}: {mac}");
        }
    }

    #[test]
    fn ribbon_tip_text_obeys_runtime_os() {
        use egui::os::OperatingSystem;

        for (os, expected) in [(OperatingSystem::Windows, "Flash Fill (Ctrl+E)"), (OperatingSystem::Mac, "Flash Fill (⌘E)")] {
            let ctx = egui::Context::default();
            ctx.set_os(os);

            let mut actual = String::new();

            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                actual = super::tip_text(ui, "Flash Fill");
            });
            output.textures_delta.clear();

            assert_eq!(actual, expected, "{os:?}");
        }
    }
}
