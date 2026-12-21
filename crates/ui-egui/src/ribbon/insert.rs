use super::controls::{act, anchor_keytip, control_keytip, invoke, popup_command, sep};
use super::{
    Icon, Sense, SheetApp, Stroke, StrokeKind, Tokens, Ui, big_button, big_split_button, icons, json, small_button, small_toggle_button, vec2,
};

/// Draws the Insert tab: PivotTable, Table, Pictures, Shapes, Icons, charts, slicer, sparklines, form controls (button, slider, spin button), checkbox, links, comments, text box, header/footer and symbols.
pub(super) fn insert(app: &mut SheetApp, ui: &mut Ui, width: f32) {
    fn cluster(ui: &mut Ui, compact: bool, f: impl FnOnce(&mut Ui)) {
        if compact {
            ui.vertical(f);
        } else {
            f(ui);
        }
    }
    let compact = width < 2100.;
    let lang = app.ui.language;
    let tool = |ui: &mut Ui, icon: Icon, label: &str, tip: &str, dropdown: bool| {
        if !compact {
            return big_button(ui, icon, label, tip, dropdown);
        }
        let name = lang.tr(label).replace('\n', " ");
        let r = small_button(ui, icon, if width < 1500. { "" } else { &name }, tip, dropdown);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name.as_str()));
        r
    };
    cluster(ui, compact, |ui| {
        let __k = tool(ui, Icon::PivotTable, "PivotTable", "PivotTable", false);
        control_keytip(app, ui, &__k, "insert.pivotTable");
        if __k.clicked() {
            act(app, "insert.pivotTable", json!({}));
        }
        let __k = tool(ui, Icon::Table, "Table", "Table", false);
        control_keytip(app, ui, &__k, "insert.table");
        if __k.clicked() {
            act(app, "insert.table", json!({}));
        }
    });
    sep(ui);

    cluster(ui, compact, |ui| {
        let pic = tool(ui, Icon::Picture, "Pictures", "Insert a picture", true);
        anchor_keytip(app, ui, &pic, &["insert.picture"]);
        pic.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), lang.tr("Pictures")));
        egui::Popup::menu(&pic).show(|ui| {
            for (label, placement) in [("Place in Cell", "cell"), ("Place over Cells", "overCells")] {
                let icon = if placement == "cell" { Icon::Table } else { Icon::Picture };
                if ui.button((icons::button_icon(icon, 16.), lang.tr(label))).clicked() {
                    app.open_dialog("insertPicture", json!({"placement": placement}));
                    ui.close();
                }
            }
        });
        let shapes = tool(ui, Icon::Shapes, "Shapes", "Shapes", true);
        anchor_keytip(app, ui, &shapes, &["insert.shape"]);
        egui::Popup::menu(&shapes).show(|ui| {
            for (label, kind) in [
                ("Rectangle", "rectangle"),
                ("Rounded Rectangle", "roundedRectangle"),
                ("Oval", "ellipse"),
                ("Triangle", "triangle"),
                ("Shape|Line", "line"),
                ("Arrow", "arrow"),
                ("Text Box", "textBox"),
            ] {
                let preview = egui::Atom::paint(vec2(18., 18.), move |ui, args| {
                    let p = ui.painter();
                    let r = args.rect.shrink(2.);
                    let c = args.fallback_text_color;
                    let stroke = egui::Stroke::new(1.4, c);
                    match kind {
                        "ellipse" => {
                            p.add(egui::epaint::EllipseShape::stroke(r.center(), r.size() * vec2(0.5, 0.36), stroke));
                        }
                        "triangle" => {
                            p.add(egui::Shape::closed_line(vec![r.center_top(), r.left_bottom(), r.right_bottom()], stroke));
                        }
                        "line" => {
                            p.line_segment([r.left_bottom(), r.right_top()], stroke);
                        }
                        "arrow" => p.arrow(r.left_bottom(), r.right_top() - r.left_bottom(), stroke),
                        "textBox" => icons::paint(p, args.rect, Icon::TextBox, c),
                        _ => {
                            p.rect_stroke(r.shrink2(vec2(0., 2.)), if kind == "rectangle" { 0. } else { 4. }, stroke, egui::StrokeKind::Inside);
                        }
                    }
                });
                if ui.button((preview, lang.tr(label))).clicked() {
                    act(app, "insert.shape", json!({"kind": kind}));
                }
            }
        });
        let icn = tool(ui, Icon::Theme, "Icons", "Insert an icon", true);
        anchor_keytip(app, ui, &icn, &["insert.icons"]);
        egui::Popup::menu(&icn).show(|ui| {
            ui.set_width(260.0);
            egui::Grid::new("icon_lib").show(ui, |ui| {
                for (i, (name, icon)) in icons::LIBRARY.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(r, 4.0, Tokens::get(ui.ctx()).hover);
                    }
                    icons::paint(ui.painter(), r.shrink(6.0), *icon, Tokens::get(ui.ctx()).text);
                    let description = lang.tr(name);
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), description));
                    if resp.on_hover_text(description).clicked() {
                        act(app, "insert.icons", json!({"name": name}));
                        ui.close();
                    }
                    if (i + 1) % 6 == 0 {
                        ui.end_row();
                    }
                }
            });
        });
    });
    sep(ui);
    let __k = big_button(ui, Icon::Chart, "Recommended\nCharts", "Recommended Charts", false);
    control_keytip(app, ui, &__k, "insert.recommendedCharts");
    if __k.clicked() {
        // Menu-style: with no chart type, run_or_alert opens the Insert Chart dialog.
        act(app, "insert.recommendedCharts", json!({}));
    }
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            for (icon, tip, cid, subs) in [
                (
                    Icon::ChartBar,
                    "Column or Bar",
                    "insert.chart.column",
                    vec![
                        ("Clustered Column", "column", ""),
                        ("Stacked Column", "column", "stacked"),
                        ("100% Stacked Column", "column", "stacked100"),
                        ("Clustered Bar", "bar", ""),
                        ("Stacked Bar", "bar", "stacked"),
                        ("100% Stacked Bar", "bar", "stacked100"),
                    ],
                ),
                (
                    Icon::ChartLine,
                    "Line or Area",
                    "insert.chart.line",
                    vec![
                        ("Line", "line", ""),
                        ("Line with Markers", "line", "markers"),
                        ("Stacked Line", "line", "stacked"),
                        ("100% Stacked Line", "line", "stacked100"),
                        ("100% Stacked Line with Markers", "line", "stacked100Markers"),
                        ("Area", "area", ""),
                        ("Stacked Area", "area", "stacked"),
                        ("100% Stacked Area", "area", "stacked100"),
                    ],
                ),
                (Icon::ChartPie, "Pie or Doughnut", "insert.chart.pie", vec![("Pie", "pie", ""), ("Doughnut", "doughnut", "")]),
            ] {
                let r = small_button(ui, icon, "", tip, true);
                control_keytip(app, ui, &r, cid);
                let forced_c = invoke(app, cid);
                egui::Popup::menu(&r).open_memory(popup_command(forced_c, r.clicked())).show(|ui| {
                    for (label, k, s) in &subs {
                        if ui.button((icons::button_icon(icon, 16.), lang.tr(label))).clicked() {
                            act(app, "insert.chart", json!({"type": k, "subtype": s}));
                        }
                    }
                });
            }
        });
        ui.horizontal(|ui| {
            for (icon, tip, cid, subs) in [
                (
                    Icon::ChartScatter,
                    "Scatter or Bubble",
                    "insert.chart.scatter",
                    vec![("Scatter", "scatter", ""), ("Scatter with Lines", "scatter", "lines"), ("Bubble", "bubble", "")],
                ),
                (
                    Icon::Chart,
                    "Statistic",
                    "insert.chart.statistic",
                    vec![("Histogram", "histogram", ""), ("Pareto", "pareto", ""), ("Box & Whisker", "boxWhisker", "")],
                ),
                (
                    Icon::Theme,
                    "Hierarchy & more",
                    "insert.chart.hierarchy",
                    vec![
                        ("Treemap", "treemap", ""),
                        ("Sunburst", "sunburst", ""),
                        ("Waterfall", "waterfall", ""),
                        ("Funnel", "funnel", ""),
                        ("Radar", "radar", ""),
                        ("Stock", "stock", ""),
                        ("Combo", "combo", ""),
                    ],
                ),
            ] {
                let r = small_button(ui, icon, "", tip, true);
                control_keytip(app, ui, &r, cid);
                let forced_c = invoke(app, cid);
                egui::Popup::menu(&r).open_memory(popup_command(forced_c, r.clicked())).show(|ui| {
                    for (label, k, s) in &subs {
                        if ui.button((icons::button_icon(icon, 16.), lang.tr(label))).clicked() {
                            act(app, "insert.chart", json!({"type": k, "subtype": s}));
                        }
                    }
                });
            }
        });
    });
    sep(ui);
    cluster(ui, compact, |ui| {
        if tool(ui, Icon::Filter, "Slicer", "Insert a slicer to filter a table", false).clicked() {
            act(app, "insert.slicer", json!({}));
        }
        if !compact {
            sep(ui);
        }
        let sp = tool(ui, Icon::Sparkline, "Sparklines", "Sparklines", true);
        anchor_keytip(app, ui, &sp, &["dialog:sparkline"]);
        egui::Popup::menu(&sp).show(|ui| {
            for (label, kind) in [("Line", "line"), ("Column", "column"), ("Win/Loss", "winLoss")] {
                if ui.button((icons::button_icon(Icon::Sparkline, 16.), lang.tr(label))).clicked() {
                    app.open_dialog("sparkline", json!({"type": kind}));
                }
            }
        });
    });
    sep(ui);
    // Form controls: draw a button, slider or spin button on the sheet (a click places it at its
    // default size). Their key tips run the command at the active cell.
    use gridcraft_engine::model::ControlKind;
    let placing = app.grid.placing;
    ui.vertical(|ui| {
        for (icon, kind, label, tip, id) in [
            (Icon::Button, ControlKind::Button, "Button", "Draw a button that runs a macro or a command", "insert.button"),
            (Icon::Slider, ControlKind::Slider, "Slider", "Draw a slider that sets a whole number in a linked cell", "insert.slider"),
            (Icon::Spin, ControlKind::Spin, "Spin Button", "Draw a spin button that steps a whole number in a linked cell", "insert.spinButton"),
        ] {
            let on = placing == Some(kind);
            let r = small_toggle_button(ui, icon, if width < 1500. { "" } else { label }, tip, on);
            control_keytip(app, ui, &r, id);
            if r.clicked() {
                app.grid.placing = if placing == Some(kind) { None } else { Some(kind) };
                app.selected_object = None;
            }
        }
    });
    sep(ui);
    // Cell Controls.
    cluster(ui, compact, |ui| {
        if tool(ui, Icon::Checkbox, "Checkbox", "Insert checkboxes in the selected cells", false).clicked() {
            act(app, "insert.checkbox", json!({}));
        }
        if !compact {
            sep(ui);
        }
        let __k = tool(ui, Icon::Link, "Link", "Insert Link", false);
        control_keytip(app, ui, &__k, "dialog:insertLink");
        if __k.clicked() {
            app.open_dialog("insertLink", json!({}));
        }
        let __k = tool(ui, Icon::Comment, "Comment", "New Comment", false);
        control_keytip(app, ui, &__k, "dialog:comment");
        if __k.clicked() {
            app.open_dialog("comment", json!({"threaded": true}));
        }
    });
    sep(ui);
    cluster(ui, compact, |ui| {
        let __k = tool(ui, Icon::TextBox, "Text\nBox", "Text Box", false);
        control_keytip(app, ui, &__k, "insert.textBox");
        if __k.clicked() {
            act(app, "insert.textBox", json!({}));
        }
        // Two lines like its neighbours, so the Insert tab stays as wide as before; the translated label is split, the catalog key is one line.
        let label = app.ui.language.tr("Decorative Text").replacen(' ', "\n", 1);
        let wa = tool(ui, Icon::WordArt, &label, "Decorative Text", true);
        anchor_keytip(app, ui, &wa, &["insert.wordArt"]);
        // Menu invocation shows the style gallery; the command itself never opens a dialog.
        egui::Popup::menu(&wa).show(|ui| crate::wordart::gallery(app, ui));
        let __k = tool(ui, Icon::PageLayout, "Header &\nFooter", "Header & Footer", false);
        control_keytip(app, ui, &__k, "dialog:headerFooter");
        if __k.clicked() {
            // As in Excel: Page Layout view, editing the header in place (the dialog is under Page Setup).
            crate::paper_view::start_editing(app);
        }
        // Symbols: Equation, then Symbol.
    });
    sep(ui);
    let (eq, eq_menu) = big_split_button(ui, Icon::Equation, "Equation", "Insert an equation, or pick one from the gallery");
    control_keytip(app, ui, &eq, "dialog:equation");
    if eq.clicked() {
        app.open_dialog("equation", json!({}));
    }
    egui::Popup::menu(&eq_menu).show(|ui| {
        ui.set_width(300.0);
        if ui.add(egui::Button::new(app.ui.language.tr("Insert New Equation...")).frame(false).min_size(vec2(290.0, 24.0))).clicked() {
            app.open_dialog("equation", json!({}));
            ui.close();
        }
        ui.separator();
        if let Some(latex) = crate::equation::gallery(ui) {
            act(app, "insert.equation", json!({"latex": latex}));
            ui.close();
        }
    });
    let sym = big_button(ui, Icon::Symbol, "Symbol", "Symbol", true);
    control_keytip(app, ui, &sym, "insert.symbol");
    // Opened by its key tip too (Alt+I, S): the gallery picks the symbol, nothing is inserted before.
    let forced = invoke(app, "insert.symbol");
    egui::Popup::menu(&sym)
        .open_memory(popup_command(forced, sym.clicked()))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| symbols(app, ui));
}

fn symbols(app: &mut SheetApp, ui: &mut Ui) {
    const GROUPS: &[(&str, &str)] = &[
        ("Common symbols", "€£¥₽©®™±≠≤≥÷×∞µαβπΣΩ°•…→←↑↓✓★½¼"),
        ("Punctuation", "«»‹›„“”‘’‚–—…•·†‡§¶№‰′″©®™"),
        ("Currencies", "₽€$£¥¢₴₸₾₹₩₪₺₿¤"),
        ("Math symbols", "±∓×÷−≠≈≡≤≥∞√∑∏∫∂∆∇∈∉∩∪⊂⊃∀∃∅°‰"),
        ("Fractions", "¼½¾⅓⅔⅛⅜⅝⅞¹²³⁴⁵⁶⁷⁸⁹⁰₁₂₃₄₅₆₇₈₉₀"),
        ("Arrows", "←↑→↓↔↕↖↗↘↙⇐⇑⇒⇓⇔↵"),
        ("Greek", "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩαβγδεζηθικλμνξοπρςστυφχψω"),
        ("Geometric shapes", "■□▲△▼▽◆◇○●◊★☆✓✔✗✘☐☑☒"),
    ];
    let lang = app.ui.language;
    let id = egui::Id::unique("symbol-picker");
    let (mut group, mut code, mut recent) = ui.ctx().data_mut(|d| d.get_temp::<(usize, String, String)>(id)).unwrap_or_default();
    ui.set_width((ui.ctx().content_rect().width() - 32.).clamp(230., 380.));
    ui.horizontal_wrapped(|ui| {
        for (i, (name, _)) in GROUPS.iter().enumerate() {
            ui.selectable_value(&mut group, i, lang.tr(name));
        }
    });
    let mut pick = None;
    let mut gallery = |ui: &mut Ui, chars: &str| {
        ui.horizontal_wrapped(|ui| {
            for ch in chars.chars() {
                let tip = format!("{} · U+{:04X}", lang.tr("Insert"), ch as u32);
                if crate::widgets::glyph_button(ui, ch, &tip).clicked() {
                    pick = Some(ch);
                }
            }
        });
    };
    ui.separator();
    gallery(ui, GROUPS[group].1);
    if !recent.is_empty() {
        ui.separator();
        ui.label(lang.tr("Recently used"));
        gallery(ui, &recent);
    }
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        ui.label("Unicode");
        let r = ui.add(egui::TextEdit::singleline(&mut code).desired_width(90.).hint_text("U+20BD").char_limit(8));
        let value = code.trim().trim_start_matches("U+").trim_start_matches("u+");
        let ch = u32::from_str_radix(value, 16).ok().and_then(char::from_u32).filter(|c| !c.is_control());
        if ui.add_enabled(ch.is_some(), egui::Button::new(lang.tr("Insert"))).clicked()
            || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && ch.is_some())
        {
            pick = ch;
        }
        if ch.is_none() && !code.is_empty() {
            ui.label(lang.tr("Invalid code"));
        }
    });
    if let Some(ch) = pick {
        match app.run("insert.symbol", json!({"char":ch.to_string()})) {
            Ok(_) => {
                recent.retain(|c| c != ch);
                recent.insert(0, ch);
                recent = recent.chars().take(10).collect();
                code.clear();
                ui.close();
            }
            Err(e) => {
                ui.label(e.to_string());
            }
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, (group, code, recent)));
}

pub(super) fn draw(app: &mut SheetApp, ui: &mut Ui) {
    let tool = app.session.draw_tool.clone();
    let __k = big_button(ui, Icon::Shapes, "Select\nObjects", "Select and move ink and shapes", false);
    control_keytip(app, ui, &__k, "draw.lasso");
    if __k.clicked() {
        act(app, "draw.lasso", json!({}));
    }
    sep(ui);
    for (label, color) in [("Pen\nBlue", "#1F5FC9"), ("Pen\nBlack", "#000000"), ("Pen\nRed", "#D13B2F"), ("Highlighter", "#F2E33A")] {
        let on = tool == "pen" && app.session.draw_color.eq_ignore_ascii_case(color);
        let r = big_button(ui, Icon::Pen, label, "Draw with ink", false);
        if on {
            ui.painter().rect_stroke(r.rect, 5.0, Stroke::new(2.0, Tokens::get(ui.ctx()).accent), StrokeKind::Inside);
        }
        if r.clicked() {
            let width = if label == "Highlighter" { 12.0 } else { 2.0 };
            act(app, "draw.pen", json!({"on": !on, "color": color, "width": width}));
        }
    }
    let er = big_button(ui, Icon::Eraser, "Eraser", "Erase ink strokes", false);
    if tool == "eraser" {
        ui.painter().rect_stroke(er.rect, 5.0, Stroke::new(2.0, Tokens::get(ui.ctx()).accent), StrokeKind::Inside);
    }
    if er.clicked() {
        act(app, "draw.eraser", json!({}));
    }
    sep(ui);
    let __k = big_button(ui, Icon::Shapes, "Ink to\nShape", "Convert the last ink stroke to a shape", false);
    control_keytip(app, ui, &__k, "draw.inkToShape");
    if __k.clicked() {
        act(app, "draw.inkToShape", json!({}));
    }
}
