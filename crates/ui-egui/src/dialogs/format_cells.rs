mod navigation;
mod number_editor;
pub(super) use number_editor::NumberEditor;
mod options;
use super::{Dialog, SheetApp, json, theme};
use crate::i18n::Language;
use crate::icons::{Icon, button_icon};
use egui::{Button, Stroke, Ui, vec2};
use gridcraft_engine::model::{Alignment, BorderLine, BorderStyle, Borders, Color, HAlign, ReadingOrder, Theme, VAlign};

/// Draws the six-tab Format Cells editor (number, alignment, font, border, fill, protection); the Number tab shows a sample preview, and the style draft updates.
pub(super) fn format_cells(app: &mut SheetApp, ui: &mut egui::Ui, d: &mut Dialog, confirm: &mut bool, open: &mut bool) {
    // `d.tab` stays the English name (it is what `open_dialog` and tests pass); only the drawn
    // labels are translated. The Fill tab is keyed by context: the Alignment tab's "Fill" is a
    // different word in some languages.
    let lang = app.ui.language;
    let popup = egui::Popup::is_any_open(ui.ctx());
    let text_focus = ui.ctx().text_edit_focused();
    let tab_focus = navigation::tabs(ui, d, lang);
    ui.separator();
    let mut st: gridcraft_engine::model::Style = d.values.get("style").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    // Snapshot the canonical wire representation once, before any tab can edit it.
    if !d.values.contains_key("initialStyle")
        && let Ok(initial) = gridcraft_engine::cmd::format::format_cells_style_json(&st)
    {
        d.values.insert("initialStyle".into(), initial);
    }
    let sample = app.session.active().and_then(|doc| doc.wb.active().map(|s| s.value(doc.selection.active))).unwrap_or_default();
    let height = (ui.ctx().content_rect().height() - 180.).clamp(120., 440.);
    egui::ScrollArea::both().id_salt(("format_body", d.tab.clone())).max_height(height).auto_shrink([false, false]).show(ui, |ui| {
        ui.set_min_height(height);
        match d.tab.as_str() {
            "Number" => {
                let region = app.session.region();
                let russian = region.tag == "ru-RU";
                let short_date = if russian { region.short_date } else { "m/d/yyyy" };
                // Show the local spelling of the built-in date without rewriting
                // the workbook's format when the dialog is merely opened.
                let mut code = match st.num_fmt.as_str() {
                    "m/d/yyyy" => short_date,
                    "m/d/yyyy h:mm" if russian => region.datetime,
                    other => other,
                }
                .to_owned();
                let mut number_format_edited = false;
                ui.columns(2, |cols| {
                    cols[0].label(egui::RichText::new(lang.tr("Category:")).strong());
                    for name in [
                        "General",
                        "Number",
                        "Currency",
                        "Accounting",
                        "Short Date",
                        "Long Date",
                        "Time",
                        "Percentage",
                        "Fraction",
                        "Scientific",
                        "Text",
                    ] {
                        let c = if name == "Accounting" {
                            gridcraft_engine::cmd::format::preferred_accounting_format(&app.session.prefs)
                        } else if name == "Short Date" {
                            short_date.to_owned()
                        } else {
                            gridcraft_engine::cmd::format::format_code_for(name).to_string()
                        };
                        // Any accounting-style code counts as Accounting, as in the ribbon's Number Format
                        // box, so a cell formatted before the default currency changed stays highlighted.
                        let selected = code == c
                            || options::simple_number(&code).is_some_and(|(kind, _, _)| kind == name)
                            || (name == "Accounting"
                                && gridcraft_engine::display::number_format(&code).kind() == gridcraft_engine::numfmt::FormatKind::Accounting);
                        if cols[0].selectable_label(selected, lang.tr(name)).clicked() {
                            code = c;
                            number_format_edited = true;
                        }
                    }
                    number_format_edited |= options::precision(&mut cols[1], lang, &mut code);
                    cols[1].label(egui::RichText::new(lang.tr("Sample")).strong());
                    let preview = app.session.active().map(|doc| gridcraft_engine::display::format(&sample, &code, &doc.wb).text).unwrap_or_default();
                    cols[1].label(egui::RichText::new(preview).font(theme::ui_font(15.0)));
                    cols[1].add_space(8.0);
                    let label = cols[1].label(lang.tr("Type (custom format code):"));
                    number_format_edited |= d.number_editor.edit(&mut cols[1], lang, label.id, &mut code);
                    egui::ScrollArea::vertical().id_salt("format-presets").max_height(205.).show(&mut cols[1], |ui| {
                        for c in [
                            "0",
                            "0.00",
                            "#,##0",
                            "#,##0.00",
                            "#,##0;[Red]-#,##0",
                            "0%",
                            "0.00%",
                            "0.00E+00",
                            "# ?/?",
                            short_date,
                            "d-mmm-yy",
                            "mmmm d, yyyy",
                            "h:mm AM/PM",
                            "h:mm:ss",
                            "[h]:mm:ss",
                            "@",
                        ] {
                            if ui.selectable_label(code == c, lang.format_locale().display(c)).clicked() {
                                code = c.to_string();
                                number_format_edited = true;
                            }
                        }
                    });
                });
                if number_format_edited {
                    st.num_fmt = gridcraft_engine::model::NumFmt::new(&code);
                }
            }
            "Alignment" => {
                let text =
                    app.session.active().map(|doc| gridcraft_engine::display::format(&sample, st.num_fmt.as_str(), &doc.wb).text).unwrap_or_default();
                alignment(ui, lang, &mut st.align, &text, &sample);
                if let Some(doc) = app.session.active()
                    && let Some(sheet) = doc.wb.active()
                {
                    let range = doc.selection.current();
                    let current = sheet.merge_at(range.start).is_some_and(|m| m == range || range.is_single());
                    let mut merge = d.values.get("merge").and_then(serde_json::Value::as_bool).unwrap_or(current);
                    let enabled = doc.selection.ranges.len() == 1 && (current || !range.is_single()) && sheet.protection.is_none();
                    if ui.add_enabled(enabled, egui::Checkbox::new(&mut merge, lang.tr("Merge cells"))).changed() {
                        if merge == current {
                            d.values.remove("merge");
                        } else {
                            d.values.insert("merge".into(), json!(merge));
                        }
                    }
                }
            }
            "Font" => {
                use gridcraft_engine::model::{Underline, VertAlign};
                ui.horizontal_wrapped(|ui| {
                    ui.label(lang.tr("Font"));
                    egui::ComboBox::from_id_salt("cell_font_family")
                        .width(175.)
                        .truncate()
                        .selected_text(&st.font.name)
                        .show_ui(ui, |ui| {
                            for f in crate::fonts::families() {
                                ui.selectable_value(&mut st.font.name, f.clone(), f.clone());
                            }
                        })
                        .response
                        .accessible_name(lang.tr("Font"));
                    ui.label(lang.tr("Size"));
                    ui.add(egui::DragValue::new(&mut st.font.size).range(1.0..=409.0).speed(0.5)).accessible_name(lang.tr("Size"));
                    for (field, icon, name) in [
                        (&mut st.font.bold, Icon::Bold, "Bold"),
                        (&mut st.font.italic, Icon::Italic, "Italic"),
                        (&mut st.font.strike, Icon::Strike, "Strikethrough"),
                    ] {
                        if choice(ui, button_icon(icon, 20.), lang.tr(name), *field) {
                            *field = !*field;
                        }
                    }
                });
                ui.separator();
                let styles = [
                    (Underline::None, "None"),
                    (Underline::Single, "Single"),
                    (Underline::Double, "Double"),
                    (Underline::SingleAccounting, "Single Accounting"),
                    (Underline::DoubleAccounting, "Double Accounting"),
                ];
                ui.horizontal_wrapped(|ui| {
                    let current = styles.iter().find(|(u, _)| *u == st.font.underline).map_or("None", |(_, n)| *n);
                    ui.label(lang.tr("Underline"));
                    egui::ComboBox::from_id_salt("cell_underline")
                        .width(205.)
                        .truncate()
                        .selected_text(lang.tr(current))
                        .show_ui(ui, |ui| {
                            for (u, n) in styles {
                                let sample = egui::Atom::paint(vec2(32., 18.), move |ui, args| {
                                    let r = args.rect;
                                    let c = args.fallback_text_color;
                                    ui.painter().text(r.center() - vec2(0., 3.), egui::Align2::CENTER_CENTER, "Ab", theme::ui_font(11.), c);
                                    if u != Underline::None {
                                        let x = if matches!(u, Underline::SingleAccounting | Underline::DoubleAccounting) {
                                            r.x_range()
                                        } else {
                                            r.x_range().shrink(8.)
                                        };
                                        ui.painter().hline(x, r.bottom() - 3., Stroke::new(1., c));
                                        if matches!(u, Underline::Double | Underline::DoubleAccounting) {
                                            ui.painter().hline(x, r.bottom(), Stroke::new(1., c));
                                        }
                                    }
                                });
                                if ui.add(Button::selectable(st.font.underline == u, (sample, lang.tr(n)))).clicked() {
                                    st.font.underline = u;
                                }
                            }
                        })
                        .response
                        .accessible_name(lang.tr("Underline"));
                    for (v, n, example) in [
                        (VertAlign::Baseline, "Normal", "X2"),
                        (VertAlign::Superscript, "Superscript", "X²"),
                        (VertAlign::Subscript, "Subscript", "X₂"),
                    ] {
                        let r = ui
                            .add(Button::new(example).selected(st.font.vert == v).min_size(vec2(36., 30.)))
                            .on_hover_text(lang.tr(n))
                            .accessible_name(format!("{} · {}", example, lang.tr(n)));
                        if r.clicked() {
                            st.font.vert = v;
                        }
                    }
                });
                ui.separator();
                let theme = app.session.active().map(|doc| doc.wb.theme.clone()).unwrap_or_default();
                options::font_sample(ui, lang, &st, &theme);
                ui.strong(lang.tr("Color:"));

                let current = st.font.color.resolve(&theme).map(theme::color32);
                if let Some(c) = crate::widgets::palette_for(ui, &theme.colors, lang.tr("Automatic"), current) {
                    st.font.color = if c == "none" {
                        gridcraft_engine::model::Color::Auto
                    } else {
                        gridcraft_engine::model::Color::from_hex(&c).unwrap_or_default()
                    };
                }
            }
            "Border" => {
                let theme = app.session.active().map(|doc| doc.wb.theme.clone()).unwrap_or_default();
                let mut brush: BorderLine = d
                    .values
                    .get("borderBrush")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or(BorderLine { style: BorderStyle::Thin, color: Color::Auto });
                let mut paint_color = d.values.get("borderPaintColor").and_then(|v| v.as_bool()).unwrap_or(false);
                let mut preset = d.values.get("borderPreset").and_then(|v| v.as_str()).unwrap_or_default().to_owned();
                let shape = app.session.active().map_or((false, false), |doc| {
                    let selection = doc.selection.current();
                    (selection.height() > 1, selection.width() > 1)
                });
                borders(ui, lang, &mut st.borders, &mut brush, &mut paint_color, &theme, (&mut preset, shape));
                if preset.is_empty() {
                    d.values.remove("borderPreset");
                    d.values.remove("borderLine");
                } else {
                    d.values.insert("borderPreset".into(), json!(preset));
                    d.values.insert("borderLine".into(), json!(brush));
                }
                d.values.insert("borderPaintColor".into(), json!(paint_color));
                d.values.insert("borderBrush".into(), json!(brush));
            }
            "Fill" => {
                let theme = app.session.active().map(|doc| doc.wb.theme.clone()).unwrap_or_default();
                options::fill(ui, lang, &mut st.fill, &theme);
            }
            "Protection" => {
                let protected = app.session.active().and_then(|d| d.wb.active()).is_some_and(|s| s.is_protected());
                ui.strong(lang.tr(if protected { "Sheet protected" } else { "Sheet unprotected" }));
                ui.separator();
                ui.checkbox(&mut st.protection.locked, lang.tr("Locked"));
                ui.checkbox(&mut st.protection.hidden, lang.tr("Hidden"));
                ui.label(
                    egui::RichText::new(
                        lang.tr("Locking cells or hiding formulas has no effect until you protect the worksheet (Review › Protect Sheet)."),
                    )
                    .small(),
                );
            }
            _ => {}
        }
    });
    ui.separator();
    if let Ok(v) = gridcraft_engine::cmd::format::format_cells_style_json(&st) {
        d.values.insert("style".into(), v);
    }
    super::show::ok_cancel_row(ui, confirm, open, true, true, !popup && (tab_focus || text_focus));
    if *open && !*confirm && !popup && !egui::Popup::is_any_open(ui.ctx()) && ui.is_visible() {
        navigation::tab_through_controls(ui);
    }
    if *open
        && *confirm
        && let (Some(initial), Some(style)) = (d.values.get("initialStyle"), d.values.get("style"))
    {
        let mut patch = dialog_style_patch(initial, style);
        let mut params = json!({});
        if let Some(preset) = d.values.get("borderPreset") {
            params["borderPreset"] = preset.clone();
            if let Some(line) = d.values.get("borderLine") {
                params["borderLine"] = line.clone();
            }
            if let Some(serde_json::Value::Object(style)) = patch.as_mut() {
                style.remove("borders");
            }
        }
        if let Some(merge) = d.values.get("merge") {
            params["merge"] = merge.clone();
        }
        if patch.is_some() || params != json!({}) {
            params["style"] = patch.unwrap_or_else(|| json!({}));
            if let Err(error) = app.run("home.formatCells", params) {
                *confirm = false;
                app.message = Some((d.title.clone(), crate::clean_error(&error)));
            }
        }
    }
}

/// Unedited leaves belong to each destination cell, including the other borders and font effects.
fn dialog_style_patch(initial: &serde_json::Value, style: &serde_json::Value) -> Option<serde_json::Value> {
    use serde_json::Value;
    if initial == style {
        return None;
    }
    let (Some(before), Some(after)) = (initial.as_object(), style.as_object()) else {
        return Some(style.clone());
    };
    let mut patch = serde_json::Map::new();
    for (key, value) in after {
        if let Some(change) = dialog_style_patch(before.get(key).unwrap_or(&Value::Null), value) {
            patch.insert(key.clone(), change);
        }
    }
    // Choosing General can remove an imported built-in ID even when the code stays General.
    // A code-only patch instructs the engine to discard that ID.
    if before.get("xlsx_builtin_num_fmt") != after.get("xlsx_builtin_num_fmt")
        && let Some(code) = after.get("num_fmt")
    {
        patch.insert("num_fmt".into(), code.clone());
    }
    (!patch.is_empty()).then_some(Value::Object(patch))
}
fn choice(ui: &mut Ui, atom: egui::Atom<'static>, label: &str, selected: bool) -> bool {
    let r = ui.add(Button::new(atom).selected(selected).min_size(vec2(40., 36.))).on_hover_text(label);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, label));
    if selected {
        let t = theme::Tokens::get(ui.ctx());
        let y = r.rect.bottom() - 3.;
        ui.painter().hline(r.rect.x_range().shrink(7.), y, Stroke::new(2., t.accent));
    }
    r.clicked()
}

fn spread(vertical: bool, distributed: bool) -> egui::Atom<'static> {
    egui::Atom::paint(vec2(21., 21.), move |ui, args| {
        let r = args.rect.shrink(2.);
        let stroke = Stroke::new(1.5, args.fallback_text_color);
        for i in 0..4 {
            let y = r.top() + i as f32 * r.height() / 3.;
            let right = if vertical && i % 2 == 1 { r.right() - 5. } else { r.right() };
            if distributed {
                ui.painter().hline(r.left()..=r.center().x - 2., y, stroke);
                ui.painter().hline(r.center().x + 1. ..=right, y, stroke);
            } else {
                ui.painter().hline(r.left()..=right, y, stroke);
            }
        }
    })
}

fn alignment(ui: &mut Ui, lang: Language, a: &mut Alignment, text: &str, value: &gridcraft_engine::core::Value) {
    let h = [
        (HAlign::General, "General", Icon::Gridlines),
        (HAlign::Left, "Left", Icon::AlignLeft),
        (HAlign::Center, "Center", Icon::AlignCenter),
        (HAlign::Right, "Right", Icon::AlignRight),
        (HAlign::Fill, "Fill", Icon::TextColumns),
        (HAlign::Justify, "Justify", Icon::AlignLeft),
        (HAlign::CenterAcross, "Center Across Selection", Icon::Merge),
        (HAlign::Distributed, "Distributed", Icon::AlignLeft),
    ];
    let v = [
        (VAlign::Top, "Top", Icon::AlignTop),
        (VAlign::Center, "Center", Icon::AlignMiddle),
        (VAlign::Bottom, "Bottom", Icon::AlignBottom),
        (VAlign::Justify, "Justify", Icon::AlignTop),
        (VAlign::Distributed, "Distributed", Icon::AlignTop),
    ];
    let t = theme::Tokens::get(ui.ctx());
    for vertical in [false, true] {
        let (heading, value) = if vertical {
            ("Vertical", v.iter().find(|x| x.0 == a.v).map(|x| x.1))
        } else {
            ("Horizontal", h.iter().find(|x| x.0 == a.h).map(|x| x.1))
        };
        ui.horizontal_wrapped(|ui| {
            ui.strong(lang.tr(heading));
            ui.colored_label(t.accent, lang.tr(value.unwrap_or_default()));
        });
        ui.horizontal_wrapped(|ui| {
            if vertical {
                for (val, name, icon) in v {
                    let atom = match val {
                        VAlign::Justify | VAlign::Distributed => spread(true, val == VAlign::Distributed),
                        _ => button_icon(icon, 22.),
                    };
                    if choice(ui, atom, lang.tr(name), a.v == val) {
                        a.v = val;
                    }
                }
            } else {
                for (val, name, icon) in h {
                    let atom = match val {
                        HAlign::Justify | HAlign::Distributed => spread(false, val == HAlign::Distributed),
                        _ => button_icon(icon, 22.),
                    };
                    if choice(ui, atom, lang.tr(name), a.h == val) {
                        a.h = val;
                    }
                }
            }
        });
    }
    ui.separator();
    if ui.available_width() >= 500. {
        ui.horizontal_top(|ui| {
            let width = ui.available_width() * 0.56;
            ui.vertical(|ui| {
                ui.set_width(width);
                alignment_controls(ui, lang, a);
            });
            ui.vertical(|ui| alignment_sample(ui, lang, a, text, value));
        });
    } else {
        alignment_controls(ui, lang, a);
        alignment_sample(ui, lang, a, text, value);
    }
}

fn alignment_controls(ui: &mut Ui, lang: Language, a: &mut Alignment) {
    ui.strong(lang.tr("Reading direction"));
    ui.horizontal_wrapped(|ui| {
        for (order, name, icon) in [
            (ReadingOrder::Context, "Context", Icon::TextBox),
            (ReadingOrder::LeftToRight, "Left to right", Icon::IndentInc),
            (ReadingOrder::RightToLeft, "Right to left", Icon::IndentDec),
        ] {
            if ui
                .add(
                    Button::selectable(a.reading_order.unwrap_or_default() == order, (button_icon(icon, 17.), lang.tr(name))).min_size(vec2(0., 28.)),
                )
                .clicked()
            {
                a.reading_order = Some(order);
            }
        }
    });
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::DragValue::new(&mut a.indent).range(0..=15)).accessible_name(lang.tr("Indent"));
        ui.label(lang.tr("Indent"));
        let mut stacked = a.rotation == 255;
        if ui.checkbox(&mut stacked, lang.tr("Vertical text")).changed() {
            a.rotation = if stacked { 255 } else { 0 };
        }
    });
    ui.add_enabled_ui(a.rotation != 255, |ui| {
        ui.horizontal_wrapped(|ui| {
            options::dial(ui, lang, &mut a.rotation);
            let mut angle = if a.rotation == 255 { 0 } else { a.rotation };
            ui.vertical(|ui| {
                ui.label(lang.tr("Orientation (degrees)"));
                if ui.add(egui::Slider::new(&mut angle, -90..=90).suffix("°")).accessible_name(lang.tr("Orientation (degrees)")).changed() {
                    a.rotation = angle;
                }
            });
        });
    });
    ui.horizontal_wrapped(|ui| {
        for (field, name, icon) in [(&mut a.wrap, "Wrap text", Icon::Wrap), (&mut a.shrink, "Shrink to fit", Icon::Collapse)] {
            if ui.add(Button::selectable(*field, (button_icon(icon, 18.), lang.tr(name))).min_size(vec2(0., 30.))).clicked() {
                *field = !*field;
            }
        }
    });
}

fn alignment_sample(ui: &mut Ui, lang: Language, a: &Alignment, text: &str, value: &gridcraft_engine::core::Value) {
    use gridcraft_engine::core::Value;
    let t = theme::Tokens::get(ui.ctx());
    ui.strong(lang.tr("Preview"));
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 168.), egui::Sense::hover());
    let source = if text.trim().is_empty() { lang.tr("Sample text") } else { text };
    let mut text: String = source.chars().take(256).collect();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &text));
    ui.painter().rect_filled(rect, 4., t.grid_bg);
    ui.painter().rect_stroke(rect, 4., Stroke::new(1., t.input_border), egui::StrokeKind::Inside);
    let rect = rect.shrink(7.);
    let p = ui.painter_at(rect);
    let direction = crate::text_direction::cell_direction(a.reading_order, &text);
    let h = match (a.h, value) {
        (HAlign::General, Value::Number(_)) => HAlign::Right,
        (HAlign::General, Value::Bool(_) | Value::Error(_)) => HAlign::Center,
        (HAlign::General, _) if direction == egui::epaint::text::TextDirection::RightToLeft => HAlign::Right,
        _ => a.h,
    };
    let indent = f32::from(a.indent) * 9.;
    let room = (rect.width() - indent).max(12.);
    let stacked = a.rotation == 255;
    if stacked {
        text = text.chars().map(|c| c.to_string()).collect::<Vec<_>>().join("\n");
    } else if !a.wrap {
        text.retain(|c| c != '\n' && c != '\r');
    }
    let mut font = theme::ui_font(15.);
    let width = p.layout_no_wrap(text.clone(), font.clone(), t.cell_text).size().x.max(1.);
    if a.h == HAlign::Fill && !stacked {
        text = text.repeat((room / width).ceil().clamp(1., 32.) as usize);
    } else if a.shrink && !a.wrap && a.rotation == 0 && width > room {
        font.size = (font.size * room / width).max(5.);
    }
    let mut job = egui::text::LayoutJob::simple(text, font, t.cell_text, if a.wrap { room } else { f32::INFINITY });
    job.direction = direction;
    let galley = p.layout_job(job);
    if !stacked && a.rotation != 0 {
        let angle = -f32::from(a.rotation).to_radians();
        let pos = crate::grid::rotated_text_pos(rect, galley.size(), angle, h, a.v, 0., indent);
        p.add(egui::epaint::TextShape::new(pos, galley, t.cell_text).with_angle(angle));
    } else {
        let x = match h {
            HAlign::Right => rect.right() - galley.size().x - indent,
            HAlign::Center | HAlign::CenterAcross | HAlign::Distributed => rect.center().x - galley.size().x / 2.,
            _ => rect.left() + indent,
        };
        let y = crate::grid::cell_text_y(a.v, rect, galley.size().y, 1.);
        p.galley(egui::pos2(x, y), galley, t.cell_text);
    }
}

fn borders(
    ui: &mut Ui,
    lang: Language,
    b: &mut Borders,
    brush: &mut BorderLine,
    paint_color: &mut bool,
    theme: &Theme,
    (preset, shape): (&mut String, (bool, bool)),
) {
    let t = theme::Tokens::get(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        for (key, label) in [("none", "None"), ("outside", "Outline"), ("inside", "Inside Borders"), ("all", "All Borders")] {
            if !shape.0 && !shape.1 && matches!(key, "inside" | "all") {
                continue;
            }
            let icon = egui::Atom::paint(vec2(19., 19.), move |ui, args| {
                crate::border_preview::paint_preset_icon(ui.painter(), args.rect, key, args.fallback_text_color);
            });
            let selected = preset.as_str() == key;
            if ui.add(Button::selectable(selected, (icon, lang.tr(label))).min_size(vec2(85., 32.))).clicked() {
                *preset = if selected { String::new() } else { key.to_owned() };
            }
        }
        let swatch = brush.color.resolve(theme).map(theme::color32).unwrap_or(t.cell_text);
        let chip = egui::Atom::paint(vec2(20., 16.), move |ui, args| {
            ui.painter().rect_filled(args.rect, 2., swatch);
            ui.painter().rect_stroke(args.rect, 2., Stroke::new(1., args.fallback_text_color), egui::StrokeKind::Inside);
        });
        let picker = ui.add(Button::new((lang.tr("Color:"), chip, button_icon(Icon::Chevron, 12.))).min_size(vec2(0., 32.)));
        egui::Popup::menu(&picker).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            if let Some(c) = crate::widgets::palette_for(ui, &theme.colors, lang.tr("Automatic"), Some(swatch)) {
                *paint_color = true;
                brush.color = Color::from_hex(&c).unwrap_or(Color::Auto);
                ui.close();
            }
        });
    });
    ui.separator();
    ui.horizontal_top(|ui| {
        let w = ui.available_width();
        let left = (w * 0.33).clamp(145., 195.);
        ui.vertical(|ui| {
            ui.set_width(left);
            ui.strong(lang.tr("Line style"));
            for (style, label) in [
                (BorderStyle::Thin, "thin"),
                (BorderStyle::Medium, "medium"),
                (BorderStyle::Thick, "thick"),
                (BorderStyle::Dashed, "dashed"),
                (BorderStyle::Dotted, "dotted"),
                (BorderStyle::Double, "double"),
                (BorderStyle::Hair, "Hairline"),
                (BorderStyle::MediumDashed, "Medium dashed"),
                (BorderStyle::DashDot, "Dash dot"),
                (BorderStyle::MediumDashDot, "Medium dash dot"),
                (BorderStyle::DashDotDot, "Dash dot dot"),
                (BorderStyle::MediumDashDotDot, "Medium dash dot dot"),
                (BorderStyle::SlantDashDot, "Slanted dash dot"),
            ] {
                let line = egui::Atom::paint(vec2(48., 16.), move |ui, args| {
                    crate::grid::paint_border(ui.painter(), [args.rect.left_center(), args.rect.right_center()], style, args.fallback_text_color);
                });
                if ui
                    .add(Button::selectable(brush.style == style, (line, lang.tr(label))).min_size(vec2(left, 23.)).truncate())
                    .on_hover_text(lang.tr(label))
                    .clicked()
                {
                    brush.style = style;
                }
            }
        });
        let gap = ui.spacing().item_spacing.x;
        ui.vertical(|ui| {
            ui.set_width((w - left - gap).max(232.));
            ui.strong(lang.tr("Preview"));
            // A range preset is a separate draft, never a four-sided patch on every cell.
            let mut preview = *b;
            if preset.as_str() == "none" {
                preview = Borders::default();
            } else if matches!(preset.as_str(), "outside" | "all") {
                preview.left = *brush;
                preview.right = *brush;
                preview.top = *brush;
                preview.bottom = *brush;
            }
            let inside = matches!(preset.as_str(), "inside" | "all").then_some((*brush, shape));
            let mut target = crate::border_preview::sample(ui, &preview, theme, lang, inside);
            ui.horizontal_wrapped(|ui| {
                for (i, (name, line)) in [
                    ("Top", preview.top),
                    ("Bottom", preview.bottom),
                    ("Left", preview.left),
                    ("Right", preview.right),
                    ("Diagonal ↘", preview.diag_down),
                    ("Diagonal ↗", preview.diag_up),
                ]
                .into_iter()
                .enumerate()
                {
                    let muted = t.text_disabled;
                    let atom = egui::Atom::paint(vec2(20., 20.), move |ui, args| {
                        let rect = args.rect.shrink(2.);
                        ui.painter().rect_stroke(rect, 1., Stroke::new(1., muted), egui::StrokeKind::Inside);
                        ui.painter().line_segment(crate::border_preview::segments(rect)[i], Stroke::new(2.5, args.fallback_text_color));
                    });
                    if choice(ui, atom, lang.tr(name), !line.is_none()) {
                        target = Some(i);
                    }
                }
            });
            if let Some(i) = target {
                preset.clear();
                let slot = match i {
                    0 => &mut b.top,
                    1 => &mut b.bottom,
                    2 => &mut b.left,
                    3 => &mut b.right,
                    4 => &mut b.diag_down,
                    _ => &mut b.diag_up,
                };
                let next = BorderLine { style: brush.style, color: if *paint_color { brush.color } else { slot.color } };
                *slot = if *slot == next { BorderLine::default() } else { next };
            }
        });
    });
    ui.add_space(8.);
    ui.label(lang.tr("Choose a line, then click an edge or diagonal. Click again to remove it."));
}
