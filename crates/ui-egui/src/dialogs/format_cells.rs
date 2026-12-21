use super::show::ok_cancel_with_button_priority;
use super::{Dialog, SheetApp, json, theme};
use crate::i18n::Language;
use crate::icons::{Icon, button_icon};
use egui::{Button, Stroke, Ui, vec2};
use gridcraft_engine::model::{Alignment, BorderLine, BorderStyle, Borders, Color, HAlign, ReadingOrder, Theme, VAlign};

/// Draws the six-tab Format Cells editor (number, alignment, font, border, fill, protection); the Number tab shows a sample preview, and the style draft updates.
pub(super) fn format_cells(app: &mut SheetApp, ui: &mut egui::Ui, d: &mut Dialog, confirm: &mut bool) {
    // `d.tab` stays the English name (it is what `open_dialog` and tests pass); only the drawn
    // labels are translated. The Fill tab is keyed by context: the Alignment tab's "Fill" is a
    // different word in some languages.
    let lang = app.ui.language;
    ui.horizontal_wrapped(|ui| {
        for (tab, key) in [
            ("Number", "Number"),
            ("Alignment", "Alignment"),
            ("Font", "Font"),
            ("Border", "Border"),
            ("Fill", "Format Cells|Fill"),
            ("Protection", "Protection"),
        ] {
            if ui.selectable_label(d.tab == tab, lang.tr(key)).clicked() {
                d.tab = tab.to_string();
            }
        }
    });
    ui.separator();
    let mut st: gridcraft_engine::model::Style = d.values.get("style").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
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
                            || (name == "Accounting"
                                && gridcraft_engine::display::number_format(&code).kind() == gridcraft_engine::numfmt::FormatKind::Accounting);
                        if cols[0].selectable_label(selected, lang.tr(name)).clicked() {
                            code = c;
                            number_format_edited = true;
                        }
                    }
                    cols[1].label(egui::RichText::new(lang.tr("Sample")).strong());
                    let preview = app.session.active().map(|doc| gridcraft_engine::display::format(&sample, &code, &doc.wb).text).unwrap_or_default();
                    cols[1].label(egui::RichText::new(preview).font(theme::ui_font(15.0)));
                    cols[1].add_space(8.0);
                    let label = cols[1].label(lang.tr("Type (custom format code):"));
                    number_format_edited |= cols[1].text_edit_singleline(&mut code).labelled_by(label.id).changed();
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
                        if cols[1].small_button(c).clicked() {
                            code = c.to_string();
                            number_format_edited = true;
                        }
                    }
                });
                if number_format_edited {
                    st.num_fmt = gridcraft_engine::model::NumFmt::new(&code);
                }
            }
            "Alignment" => {
                let text =
                    app.session.active().map(|doc| gridcraft_engine::display::format(&sample, st.num_fmt.as_str(), &doc.wb).text).unwrap_or_default();
                alignment(ui, lang, &mut st.align, &text, &sample);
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
                    ui.add(egui::DragValue::new(&mut st.font.size).range(6.0..=72.0).speed(0.5)).accessible_name(lang.tr("Size"));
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
                ui.strong(lang.tr("Color:"));

                let colors = app.session.active().map(|doc| doc.wb.theme.colors).unwrap_or_default();
                if let Some(c) = crate::widgets::color_palette(ui, &colors, lang.tr("Automatic")) {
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
                borders(ui, lang, &mut st.borders, &mut brush, &mut paint_color, &theme);
                d.values.insert("borderPaintColor".into(), json!(paint_color));
                d.values.insert("borderBrush".into(), json!(brush));
            }
            "Fill" => {
                let colors = app.session.active().map(|doc| doc.wb.theme.colors).unwrap_or_default();
                ui.label(lang.tr("Background Color:"));
                if let Some(c) = crate::widgets::color_palette(ui, &colors, lang.tr("No Color")) {
                    st.fill = if c == "none" {
                        Default::default()
                    } else {
                        gridcraft_engine::model::Fill::solid(gridcraft_engine::model::Color::from_hex(&c).unwrap_or_default())
                    };
                }
            }
            "Protection" => {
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
    let mut open = true;
    ok_cancel_with_button_priority(ui, confirm, &mut open);
    if *confirm && let Some(style) = d.values.get("style").cloned() {
        app.run_or_alert("home.formatCells", json!({"style": dialog_style_patch(style)}));
    }
    if !open {
        app.dialog = None;
        *confirm = true; // closes
    }
}

fn dialog_style_patch(mut style: serde_json::Value) -> serde_json::Value {
    // These effects have no controls in this dialog. Keep each selected cell's values.
    if let Some(font) = style.get_mut("font").and_then(serde_json::Value::as_object_mut) {
        for effect in ["shadow", "condense", "extend"] {
            font.remove(effect);
        }
    }
    style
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
        let mut angle = if a.rotation == 255 { 0 } else { a.rotation };
        ui.label(lang.tr("Orientation (degrees)"));
        if ui.add(egui::Slider::new(&mut angle, -90..=90).suffix("°")).accessible_name(lang.tr("Orientation (degrees)")).changed() {
            a.rotation = angle;
        }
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

fn borders(ui: &mut Ui, lang: Language, b: &mut Borders, brush: &mut BorderLine, paint_color: &mut bool, theme: &Theme) {
    let t = theme::Tokens::get(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        if ui.add(Button::new((button_icon(Icon::BorderNone, 19.), lang.tr("None"))).min_size(vec2(95., 32.))).clicked() {
            *b = Borders::default();
        }
        if ui.add(Button::new((button_icon(Icon::BorderOutside, 19.), lang.tr("Outline"))).min_size(vec2(95., 32.))).clicked() {
            for line in [&mut b.left, &mut b.right, &mut b.top, &mut b.bottom] {
                line.style = brush.style;
                if *paint_color {
                    line.color = brush.color;
                }
            }
        }
        let swatch = brush.color.resolve(theme).map(theme::color32).unwrap_or(t.cell_text);
        let chip = egui::Atom::paint(vec2(20., 16.), move |ui, args| {
            ui.painter().rect_filled(args.rect, 2., swatch);
            ui.painter().rect_stroke(args.rect, 2., Stroke::new(1., args.fallback_text_color), egui::StrokeKind::Inside);
        });
        let picker = ui.add(Button::new((lang.tr("Color:"), chip, button_icon(Icon::Chevron, 12.))).min_size(vec2(0., 32.)));
        egui::Popup::menu(&picker).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            if let Some(c) = crate::widgets::color_palette(ui, &theme.colors, lang.tr("Automatic")) {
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
            ] {
                let line = egui::Atom::paint(vec2(48., 16.), move |ui, args| {
                    crate::grid::paint_border(ui.painter(), [args.rect.left_center(), args.rect.right_center()], style, args.fallback_text_color);
                });
                if ui.add(Button::selectable(brush.style == style, (line, lang.tr(label))).min_size(vec2(left, 32.))).clicked() {
                    brush.style = style;
                }
            }
        });
        let gap = ui.spacing().item_spacing.x;
        ui.vertical(|ui| {
            ui.set_width((w - left - gap).max(232.));
            ui.strong(lang.tr("Preview"));
            let mut target = crate::border_preview::sample(ui, b, theme, lang);
            ui.horizontal_wrapped(|ui| {
                for (i, (name, line)) in [
                    ("Top", b.top),
                    ("Bottom", b.bottom),
                    ("Left", b.left),
                    ("Right", b.right),
                    ("Diagonal ↘", b.diag_down),
                    ("Diagonal ↗", b.diag_up),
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
