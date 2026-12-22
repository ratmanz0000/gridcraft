//! Character picker. Interaction references: public documentation at
//! https://help.libreoffice.org/latest/en-US/text/shared/01/04100000.html
//! and https://support.microsoft.com/en-us/word/insert-a-symbol-in-word.
use crate::{SheetApp, i18n::Language, theme};
use egui::{Button, FontFamily, FontId, Key, Ui, vec2};

const GROUPS: &[(&str, &str)] = &[
    ("Common symbols", "€₽$£¥©®™№§°±×÷≠≤≥∞µπΣΩ•…—«»←→↑↓✓★½¼¾‰²³∅√≈∑¶"),
    ("Spacing and hyphens", "\u{a0}\u{202f}\u{2009}\u{2007}\u{2002}\u{2003}\u{200b}\u{ad}‐‑‒–—−"),
    ("Punctuation", "«»‹›„“”‘’‚–—…•·†‡§¶№‰′″©®™"),
    ("Currencies", "₽€$£¥¢₴₸₾₹₩₪₺₿¤"),
    ("Math symbols", "±∓×÷−≠≈≡≤≥∞√∑∏∫∂∆∇∈∉∩∪⊂⊃∀∃∅°‰∠⊥∥∝≅⊕⊗"),
    ("Fractions", "¼½¾⅓⅔⅛⅜⅝⅞¹²³⁴⁵⁶⁷⁸⁹⁰₁₂₃₄₅₆₇₈₉₀"),
    ("Arrows", "←↑→↓↔↕↖↗↘↙⇐⇑⇒⇓⇔↵"),
    ("Greek", "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩαβγδεζηθικλμνξοπρςστυφχψω"),
    ("Geometric shapes", "■□▲△▼▽◆◇○●◊★☆✓✔✗✘☐☑☒"),
    ("Latin letters", "ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖØÙÚÛÜÝÞßàáâãäåæçèéêëìíîïðñòóôõöøùúûüýþÿŒœŠšŽž"),
    ("Cyrillic", "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдеёжзийклмнопрстуфхцчшщъыьэюяІіЇїЄєҐґЎў"),
];
const ALL: usize = GROUPS.len();
const FAVORITES: usize = ALL + 1;
const RECENT: usize = ALL + 2;
fn group_name(i: usize) -> &'static str {
    match i {
        ALL => "All font characters",
        FAVORITES => "Favorites",
        RECENT => "Recently used",
        _ => GROUPS[i].0,
    }
}

fn name(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{a0}' => "Nonbreaking space",
        '\u{202f}' => "Narrow nonbreaking space",
        '\u{2009}' => "Thin space",
        '\u{2007}' => "Figure space",
        '\u{2002}' => "En space",
        '\u{2003}' => "Em space",
        '\u{200b}' => "Zero width space",
        '\u{ad}' => "Soft hyphen",
        '‐' => "Hyphen",
        '‑' => "Nonbreaking hyphen",
        '‒' => "Figure dash",
        '–' => "En dash",
        '—' => "Em dash",
        '−' => "Minus sign",
        '₽' => "Ruble",
        '€' => "Euro",
        '$' => "Dollar",
        '£' => "Pound sterling",
        '¥' => "Yen",
        '¢' => "Cent",
        '₴' => "Hryvnia",
        '₸' => "Tenge",
        '©' => "Copyright",
        '®' => "Registered trademark",
        '™' => "Trademark",
        '№' => "Numero sign",
        '§' => "Section sign",
        '°' => "Degree sign",
        '±' => "Plus or minus",
        '×' => "Multiplication",
        '÷' => "Division",
        '≠' => "Not equal",
        '≈' => "Approximately equal",
        '≤' => "Less than or equal",
        '≥' => "Greater than or equal",
        '∞' => "Infinity",
        'µ' => "Micro sign",
        'π' => "Pi",
        'Σ' => "Sigma",
        'Ω' => "Omega",
        '•' => "Bullet",
        '…' => "Ellipsis",
        '«' => "Opening quotation mark",
        '»' => "Closing quotation mark",
        '←' => "Left arrow",
        '→' => "Right arrow",
        '↑' => "Up arrow",
        '↓' => "Down arrow",
        '✓' | '✔' => "Check mark",
        '★' | '☆' => "Star",
        '½' => "One half",
        '¼' => "One quarter",
        '¾' => "Three quarters",
        '‰' => "Per mille",
        '²' => "Superscript two",
        '³' => "Superscript three",
        '∅' => "Empty set",
        '√' => "Square root",
        'α' => "Alpha",
        'β' => "Beta",
        'γ' => "Gamma",
        'δ' | 'Δ' | '∆' => "Delta",
        '∑' => "Summation",
        '∫' => "Integral",
        '¶' => "Paragraph mark",
        '☑' => "Checked box",
        '✗' | '✘' => "Cross mark",
        _ => return None,
    })
}

fn code(q: &str) -> Option<char> {
    let hex = q.strip_prefix("U+").or_else(|| q.strip_prefix("u+")).or_else(|| (q.len() >= 4).then_some(q))?;
    if hex.len() > 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    char::from_u32(u32::from_str_radix(hex, 16).ok()?).filter(|c| !c.is_control())
}

fn search(q: &str, lang: Language) -> Vec<char> {
    let q = q.trim();
    if let Some(c) = code(q) {
        return vec![c];
    }
    if q.chars().count() == 1 {
        return q.chars().filter(|c| !c.is_control()).collect();
    }
    let key = q.to_lowercase().replace('ё', "е");
    let matches = |s: &str| s.to_lowercase().contains(&key) || lang.tr(s).to_lowercase().replace('ё', "е").contains(&key);
    let mut out = Vec::new();
    for &(group, chars) in GROUPS {
        let whole = matches(group);
        for c in chars.chars() {
            if (whole || name(c).is_some_and(matches)) && !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out
}

#[derive(Default, Clone)]
struct Picker {
    group: usize,
    query: String,
    selected: usize,
    recent: String,
    cell_font: bool,
    error: String,
    characters: Option<(FontFamily, std::sync::Arc<[char]>)>,
}

fn glyph(ui: &mut Ui, c: char, font: &FontId) -> String {
    if c.is_whitespace() || matches!(c, '\u{200b}' | '\u{ad}') {
        return "·".into();
    }
    if ui.ctx().fonts_mut(|f| f.has_glyph(font, c)) { c.to_string() } else { format!("{:04X}", c as u32) }
}

pub(super) fn show(app: &mut SheetApp, ui: &mut Ui, opening: bool) {
    let id = egui::Id::unique("symbol-picker-v2");
    let mut state = ui.ctx().data_mut(|d| d.get_temp::<Picker>(id)).unwrap_or_default();
    let lang = app.ui.language;
    let screen = ui.ctx().content_rect();
    let width = (screen.width() - 32.).clamp(232., 454.);
    ui.set_width(width);
    if opening {
        state.characters = None;
        state.query.clear();
        state.error.clear();
        state.selected = 0;
    }
    let old = (state.group, state.cell_font);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(lang.tr("Special characters")).font(theme::ui_bold(15.)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button(lang.tr("Close")).clicked() {
                ui.close();
            }
        });
    });
    let field = ui.add(
        egui::TextEdit::singleline(&mut state.query).desired_width(width - 8.).hint_text(lang.tr("Search symbols or enter U+20BD")).char_limit(64),
    );
    if opening {
        field.request_focus();
    }
    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    let cell = super::super::controls::active_style(app).font;
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("category").width((width * 0.54).min(220.)).truncate().selected_text(lang.tr(group_name(state.group))).show_ui(
            ui,
            |ui| {
                for i in [0, ALL, FAVORITES, RECENT].into_iter().chain(1..ALL) {
                    if ui.selectable_value(&mut state.group, i, lang.tr(group_name(i))).clicked() {
                        state.query.clear();
                        state.selected = 0;
                    }
                }
            },
        );
        egui::ComboBox::from_id_salt("face")
            .width(width * 0.40)
            .truncate()
            .selected_text(if state.cell_font { cell.name.as_str() } else { lang.tr("Interface font") })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut state.cell_font, false, lang.tr("Interface font"));
                ui.selectable_value(&mut state.cell_font, true, format!("{} · {}", lang.tr("Cell font"), cell.name));
            });
    });
    let changed = field.changed() || old != (state.group, state.cell_font) || opening;
    if changed {
        state.selected = 0;
        state.error.clear();
    }
    let family = if state.cell_font { theme::cell_family(&cell.name, cell.bold, cell.italic) } else { FontFamily::Name(theme::UI.into()) };
    let font = FontId::new(18., family.clone());
    let q = state.query.trim();
    let items: std::sync::Arc<[char]> = if !q.is_empty() {
        search(q, lang).into()
    } else {
        match state.group {
            ALL => {
                if state.characters.as_ref().is_some_and(|(face, _)| *face != family) {
                    state.characters = None;
                }
                state
                    .characters
                    .get_or_insert_with(|| {
                        let chars = ui.ctx().fonts_mut(|f| f.characters(&family).keys().copied().filter(|c| !c.is_control()).collect());
                        (family.clone(), chars)
                    })
                    .1
                    .clone()
            }
            FAVORITES => app.ui.favorite_symbols.chars().collect(),
            RECENT => state.recent.chars().collect(),
            n => GROUPS[n].1.chars().collect(),
        }
    };
    let cols = ((width - 16.) / 39.).floor() as usize;
    let side = (width - 16.) / cols as f32 - 3.;
    let height = (screen.height() - 330.).clamp(74., 144.);
    let rows = items.len().div_ceil(cols);
    state.selected = state.selected.min(items.len().saturating_sub(1));
    let mut submit = enter;
    let mut move_focus = false;
    let grid_id = ui.scope_id().with("glyph-grid");
    if field.has_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::ArrowDown)) {
        move_focus = true;
    }
    let focused = ui.memory(|m| m.focused());
    if focused == Some(grid_id.with(state.selected)) {
        for (key, delta) in [(Key::ArrowLeft, -1), (Key::ArrowRight, 1), (Key::ArrowUp, -(cols as isize)), (Key::ArrowDown, cols as isize)] {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                state.selected = state.selected.saturating_add_signed(delta).min(items.len().saturating_sub(1));
                move_focus = true;
            }
        }
        submit |= ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
    }
    let mut scroll = egui::ScrollArea::vertical().id_salt("characters").auto_shrink([false, false]).max_height(height);
    if changed {
        scroll = scroll.vertical_scroll_offset(0.);
    }
    if move_focus {
        scroll = scroll.vertical_scroll_offset(((state.selected / cols) as f32 * 36. - height / 2.).max(0.));
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(3., 3.);
        scroll.show_rows(ui, 33., rows.max(1), |ui, range| {
            if items.is_empty() {
                ui.label(lang.tr(if q.is_empty() { "No saved symbols" } else { "No matches or invalid Unicode code" }));
                return;
            }
            for row in range {
                ui.horizontal(|ui| {
                    for index in row * cols..((row + 1) * cols).min(items.len()) {
                        let c = items[index];
                        let (rect, _) = ui.allocate_exact_size(vec2(side, 33.), egui::Sense::hover());
                        let r = ui.interact(rect, grid_id.with(index), egui::Sense::click());
                        if move_focus && index == state.selected {
                            r.request_focus();
                        }
                        if r.clicked() || r.gained_focus() {
                            state.selected = index;
                        }
                        submit |= r.double_clicked();
                        let selected = index == state.selected;
                        let visual = ui.style().interact_selectable(&r, selected);
                        let fill = if selected || r.hovered() { visual.weak_bg_fill } else { ui.visuals().faint_bg_color };
                        ui.painter().rect(rect, 4., fill, visual.bg_stroke, egui::StrokeKind::Inside);
                        let label = glyph(ui, c, &font);
                        let size = if label.len() > 3 && label.is_ascii() { theme::ui_font(9.) } else { font.clone() };
                        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, &label, size, visual.text_color());
                        if selected || r.has_focus() {
                            ui.painter().rect_stroke(rect, 4., egui::Stroke::new(1.5, theme::Tokens::get(ui.ctx()).accent), egui::StrokeKind::Inside);
                        }
                        let desc = format!("{}  U+{:04X}", lang.tr(name(c).unwrap_or("Symbol")), c as u32);
                        r.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::Role::Button,
                                true,
                                selected,
                                if c.is_whitespace() { desc.clone() } else { c.to_string() },
                            )
                        });
                        r.on_hover_text(desc);
                    }
                });
            }
        });
    });
    ui.separator();
    let current = items.get(state.selected).copied();
    if let Some(c) = current {
        ui.horizontal(|ui| {
            let label = glyph(ui, c, &font);
            let preview = if label.is_ascii() && label.len() > 1 { theme::ui_font(12.) } else { FontId::new(30., family) };
            // The adjacent name and code describe the sample to screen readers.
            let (rect, _) = ui.allocate_exact_size(vec2(60., 46.), egui::Sense::hover());
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, preview, theme::Tokens::get(ui.ctx()).text);
            ui.vertical(|ui| {
                let title = name(c).or_else(|| GROUPS.iter().find(|(_, chars)| chars.contains(c)).map(|p| p.0)).unwrap_or("Symbol");
                ui.label(lang.tr(title));
                ui.weak(format!("U+{:04X}  ·  {}", c as u32, c as u32));
            });
        });
    }
    ui.horizontal_wrapped(|ui| {
        let t = theme::Tokens::get(ui.ctx());
        let favorite = current.is_some_and(|c| app.ui.favorite_symbols.contains(c));
        let favorite_button = Button::new(lang.tr(if favorite { "Remove favorite" } else { "Add favorite" })).min_size(vec2(121., 29.)).frame(true);
        if ui.add_enabled(current.is_some(), favorite_button).clicked()
            && let Some(c) = current
        {
            if favorite {
                app.ui.favorite_symbols.retain(|x| x != c);
            } else {
                app.ui.favorite_symbols.push(c);
            }
        }
        let copy = Button::new((crate::icons::button_icon(crate::icons::Icon::Copy, 15.), lang.tr("Copy"))).min_size(vec2(124., 29.)).frame(true);
        if ui.add_enabled(current.is_some(), copy).clicked()
            && let Some(c) = current
        {
            ui.ctx().copy_text(c.to_string());
        }
        let insert = Button::new(egui::RichText::new(lang.tr("Insert symbol")).color(t.on_accent))
            .fill(t.accent)
            .min_size(vec2((width - 265.).max(128.), 29.))
            .corner_radius(4.);
        submit |= ui.add_enabled(current.is_some(), insert).clicked();
    });
    if submit && let Some(c) = current {
        match app.run("insert.symbol", serde_json::json!({"char":c.to_string()})) {
            Ok(_) => {
                state.recent.retain(|x| x != c);
                state.recent.insert(0, c);
                state.recent = state.recent.chars().take(24).collect();
                ui.close();
            }
            Err(e) => state.error = e,
        }
    }
    if !state.error.is_empty() {
        ui.label(&state.error);
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, state));
}
