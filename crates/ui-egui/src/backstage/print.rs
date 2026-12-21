use crate::icons::{Icon, button_icon};
use craft_ui::patterns::form_dialogs::{PreviewPane, PreviewZoom};
use gridcraft_engine::cf::CfCache;

use super::{Align2, Backstage, Json, Outcome, PrintScope, Rect, Sense, SheetApp, Stroke, StrokeKind, Tokens, Ui, dim, json, pos2, theme, vec2};

/// Builds the print scope and fit-to-page parameters, caches `file.printPreview` per document revision/options, and draws page thumbnails with navigation plus the print settings and Print action.
pub(super) fn print(app: &mut SheetApp, ui: &mut Ui, bs: &mut Backstage, out: &mut Outcome) {
    let t = Tokens::get(ui.ctx());
    let lang = app.ui.language;
    let Some((uid, revision)) = app.session.active().map(|d| (d.uid, d.revision)) else {
        dim(ui, lang.tr("No workbook is open."));
        return;
    };
    let mut params = json!({"sheets": if bs.print_scope == PrintScope::EntireWorkbook { "all" } else { "active" }});
    // The selection is not part of the document revision, so it goes in the preview's key.

    let Some(doc) = app.session.active() else { return };
    let selection = doc.selection.a1();
    match bs.print_scope {
        PrintScope::Selection => params["range"] = json!(selection),
        PrintScope::CellRange => params["range"] = json!(bs.print_cells.trim()),
        _ => {}
    }
    if !bs.print_pages.trim().is_empty() {
        params["pageRange"] = json!(bs.print_pages.trim());
    }
    if !bs.fit_axis.is_empty() {
        params["fitAxis"] = json!(bs.fit_axis);
    }
    let sheet = doc.wb.active_sheet();
    let settings = doc.wb.active().map(|sh| &sh.print);
    let saved_area = settings.and_then(|st| st.print_area).map(|r| r.a1());
    let base = settings.map_or([18., 18., 19., 19., 8., 8.], |st| st.margins.map(|x| (x * 25.4).clamp(0., 508.)));
    let center = settings.map_or([false; 2], |st| [st.center_h, st.center_v]);
    bs.print_options.params(&mut params);
    let key = (uid, revision, sheet, params.clone());
    // Move guides immediately, paginate once the pointer is released.
    let dragging = std::mem::take(&mut bs.print_options.dragging) && ui.input(|i| i.pointer.primary_down());
    if bs.preview.as_ref().is_none_or(|(k, _)| *k != key && !(dragging && (k.0, k.1, k.2) == (uid, revision, sheet))) {
        let preview = if bs.print_scope == PrintScope::CellRange
            && bs.print_cells.split(',').any(|part| part.contains('!') || gridcraft_engine::core::RangeRef::parse(part.trim()).is_none())
        {
            // An empty custom range must never fall back to the whole sheet.
            json!({"error":"Enter cell ranges on the active sheet, for example A1:F30,D40:F60."})
        } else {
            match app.session.run("file.printPreview", params.clone()) {
                Ok(preview) => preview,
                Err(error) if error.contains("pageRange") => {
                    // Keep the document visible for reference. Never submit this fallback for printing.
                    let mut all = params.clone();
                    if let Some(obj) = all.as_object_mut() {
                        obj.remove("pageRange");
                    }
                    let mut preview = app.session.run("file.printPreview", all).unwrap_or_else(|_| json!({}));
                    preview["error"] = json!(if error.contains("exceeds page count") {
                        "Page outside the printable range."
                    } else {
                        "Check the page numbers. Example: 1–3; 5, 7."
                    });
                    preview
                }
                Err(error) => json!({"error": error}),
            }
        };
        bs.preview = Some((key, preview));
    }
    let pages = bs.preview.as_ref().and_then(|(_, p)| p.get("pageList")).and_then(Json::as_array).map_or(&[][..], Vec::as_slice);
    let preview = bs.preview.as_ref().map(|(_, p)| p);
    let total = preview.and_then(|p| p["totalPages"].as_u64()).unwrap_or(pages.len() as u64);
    let error = preview.and_then(|p| p["error"].as_str());
    let valid = !pages.is_empty() && error.is_none() && !dragging;
    let height = ui.available_height();
    ui.horizontal_top(|ui| {
        ui.set_height(height);
        let width = (ui.available_width() * 0.38).clamp(244.0, 350.0);
        ui.allocate_ui_with_layout(vec2(width, ui.available_height()), egui::Layout::top_down(egui::Align::Min), |ui| {
            let panel = (width - 18.).max(224.);
            let can_print = valid && (app.services.print_native.is_none() || app.printing.ready());
            ui.horizontal_wrapped(|ui| {
                let gap = ui.spacing().item_spacing.x;
                let half = (panel - gap) / 2.;
                let font = egui::TextStyle::Button.resolve(ui.style());
                let side = font.size.max(18.);
                let pdf = lang.tr("Save as PDF…");
                let label_width = ui.painter().layout_no_wrap(pdf.to_owned(), font, t.text).size().x;
                let pdf = if label_width + side + gap + 2. * ui.spacing().button_padding.x > half { "PDF…" } else { pdf };
                let width = half;
                let ink = t.on_accent;
                let glyph = egui::Atom::paint(vec2(side, side), move |ui, args| crate::icons::paint(ui.painter(), args.rect, Icon::Print, ink));
                let print = egui::Button::new((glyph, egui::RichText::new(lang.tr("Print")).strong().color(ink))).fill(t.accent).corner_radius(5.);
                if ui.add_enabled(can_print, print.min_size(vec2(width, 34.))).clicked() && app.commit_edit(0, 0, false, false) {
                    app.print_now(params.clone());
                    out.close = app.services.print_native.is_none();
                }
                if ui
                    .add_enabled(
                        valid,
                        egui::Button::new((button_icon(Icon::ExportPdf, side), pdf)).fill(t.hover).corner_radius(5.).min_size(vec2(width, 34.)),
                    )
                    .on_hover_text(lang.tr("Save as PDF…"))
                    .clicked()
                {
                    app.run_or_alert("file.exportPdf", params.clone());
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().id_salt("print_settings").show(ui, |ui| {
                ui.set_width(panel);
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.spacing_mut().interact_size.y = 27.;
                ui.spacing_mut().button_padding.y = 4.;
                ui.add_space(4.);
                ui.visuals_mut().widgets.inactive.weak_bg_fill = t.input_bg;
                ui.visuals_mut().widgets.inactive.bg_fill = t.input_bg;
                if let Some(discover) = &app.services.printers
                    && let Err(error) = crate::printing::show_printer(&mut app.printing, ui, discover, app.services.printer_preferences, |label| {
                        lang.tr(label).to_owned()
                    })
                {
                    app.alert(format!("{} {error}", lang.tr("Could not open printer settings.")));
                }
                if app.services.printers.is_some() {
                    ui.separator();
                }
                section(ui, Icon::Sheet, lang.tr("Print What"));
                let scope_label = |scope: PrintScope| {
                    let mut label = lang.tr(scope.label()).to_owned();
                    if scope == PrintScope::Selection {
                        label.push_str(" · ");
                        label.push_str(&selection);
                    }
                    label
                };
                egui::ComboBox::from_id_salt("backstage_print_scope")
                    .width(ui.available_width())
                    .truncate()
                    .selected_text(scope_label(bs.print_scope))
                    .show_ui(ui, |ui| {
                        for scope in PrintScope::ALL {
                            if ui.add(egui::Button::selectable(bs.print_scope == scope, scope_label(scope)).truncate()).clicked() {
                                if scope == PrintScope::CellRange && bs.print_cells.is_empty() {
                                    bs.print_cells.clone_from(saved_area.as_ref().unwrap_or(&selection));
                                }
                                bs.print_scope = scope;
                                bs.preview_page = 0;
                                ui.ctx().request_repaint();
                            }
                        }
                    })
                    .response
                    .accessible_name(lang.tr("Print What"));
                ui.columns(2, |columns| {
                    let cells = &mut columns[0];
                    let label = cells.label(lang.tr("Cells"));
                    let mut draft = match bs.print_scope {
                        PrintScope::Selection => selection.clone(),
                        PrintScope::CellRange => bs.print_cells.clone(),
                        PrintScope::ActiveSheets => saved_area.clone().unwrap_or_default(),
                        _ => String::new(),
                    };
                    if cells
                        .add(egui::TextEdit::singleline(&mut draft).hint_text("A1:F30,D40:F60").desired_width(f32::INFINITY))
                        .labelled_by(label.id)
                        .changed()
                    {
                        bs.print_cells = draft;
                        bs.print_scope = PrintScope::CellRange;
                        bs.preview_page = 0;
                        cells.ctx().request_repaint();
                    }
                    let numbers = &mut columns[1];
                    let label = numbers.label(lang.tr("Pages"));
                    if numbers
                        .add(egui::TextEdit::singleline(&mut bs.print_pages).hint_text(lang.tr("All pages · 1–3; 5, 7")).desired_width(f32::INFINITY))
                        .labelled_by(label.id)
                        .changed()
                    {
                        bs.preview_page = 0;
                        numbers.ctx().request_repaint();
                    }
                });
                if total > 0 {
                    ui.label(lang.tr_fill("Total pages: {count}", &[("count", &total.to_string())]));
                }
                if let Some(message) = error {
                    ui.colored_label(t.danger, lang.tr_error(message));
                } else if !bs.print_pages.trim().is_empty() {
                    ui.label(format!("{} · {}", lang.tr("Selected pages"), pages.len()));
                }
                ui.separator();
                if app.services.printers.is_some() {
                    crate::printing::show_options(&mut app.printing, ui, |label| lang.tr(label).to_owned());
                    ui.separator();
                }
                section(ui, Icon::Zoom, lang.tr("Scaling"));
                let modes = [
                    ("", "Use Page Setup"),
                    ("sheet", "Fit Sheet on One Page"),
                    ("columns", "Fit All Columns on One Page"),
                    ("rows", "Fit All Rows on One Page"),
                ];
                let selected = modes.iter().find(|m| m.0 == bs.fit_axis).map_or("Use Page Setup", |m| m.1);
                egui::ComboBox::from_id_salt("print_scaling")
                    .width(ui.available_width())
                    .truncate()
                    .selected_text(lang.tr(selected))
                    .show_ui(ui, |ui| {
                        for (axis, label) in modes {
                            let icon = match axis {
                                "sheet" => Icon::FitPage,
                                "columns" => Icon::FitColumns,
                                "rows" => Icon::FitRows,
                                _ => Icon::Settings,
                            };
                            let button = egui::Button::selectable(bs.fit_axis == axis, (button_icon(icon, 18.), lang.tr(label))).truncate();
                            if ui.add_sized([ui.available_width(), 28.], button).accessible_name(lang.tr(label)).on_hover_text(lang.tr(label)).clicked() {
                                bs.fit_axis = axis;
                                bs.preview_page = 0;
                            }
                        }
                    })
                    .response
                    .accessible_name(lang.tr("Scaling"));
                if ui.link(lang.tr("Page Setup…")).clicked() {
                    app.open_dialog("pageSetup", json!({}));
                }
                ui.separator();
                bs.print_options.controls(ui, base, center);
            });
        });
        ui.add_space(6.0);
        ui.vertical(|ui| {
            if pages.is_empty() {
                dim(ui, lang.tr("Nothing to print."));
                return;
            }
            let last = pages.len().saturating_sub(1);
            bs.preview_page = bs.preview_page.min(last);
            let well = vec2(ui.available_width().max(1.0), (height - 100.0).max(1.0));
            let viewport = Rect::from_min_size(ui.next_widget_position(), well);
            let over = ui.rect_contains_pointer(viewport);
            let keys = app.dialog.is_none() && !ui.ctx().egui_wants_keyboard_input() && !egui::Popup::is_any_open(ui.ctx());
            let mut pan = egui::Vec2::ZERO;
            let mut zoom = if over && app.dialog.is_none() { ui.input(|i| i.zoom_delta()) } else { 1. };
            let mut fit = false;
            if keys {
                ui.input_mut(|i| {
                    use egui::{Key, Modifiers};
                    if i.consume_key(Modifiers::COMMAND, Key::Plus) || i.consume_key(Modifiers::COMMAND, Key::Equals) {
                        zoom *= 1.2;
                    }
                    if i.consume_key(Modifiers::COMMAND, Key::Minus) {
                        zoom /= 1.2;
                    }
                    fit = i.consume_key(Modifiers::COMMAND, Key::Num0);
                    if i.modifiers.is_none() {
                        for (key, delta) in [
                            (Key::ArrowLeft, vec2(-48., 0.)),
                            (Key::ArrowRight, vec2(48., 0.)),
                            (Key::ArrowUp, vec2(0., -48.)),
                            (Key::ArrowDown, vec2(0., 48.)),
                        ] {
                            if i.consume_key(Modifiers::NONE, key) {
                                pan += delta;
                            }
                        }
                        if i.consume_key(Modifiers::NONE, Key::PageDown) {
                            bs.preview_page = (bs.preview_page + 1).min(last);
                        }
                        if i.consume_key(Modifiers::NONE, Key::PageUp) {
                            bs.preview_page = bs.preview_page.saturating_sub(1);
                        }
                        if i.consume_key(Modifiers::NONE, Key::Home) {
                            bs.preview_page = 0;
                        }
                        if i.consume_key(Modifiers::NONE, Key::End) {
                            bs.preview_page = last;
                        }
                    }
                });
            }
            let Some(page) = pages.get(bs.preview_page) else { return };
            // Paper proportions from the preview (points); hostile sizes fall back to Letter.
            let w = page.get("width").and_then(Json::as_f64).filter(|w| w.is_finite() && *w > 1.0).unwrap_or(612.0) as f32;
            let h = page.get("height").and_then(Json::as_f64).filter(|h| h.is_finite() && *h > 1.0).unwrap_or(792.0) as f32;
            // Use WordCraft's preview controls, painting spreadsheet cells at the chosen zoom.
            let paper = (uid, sheet, w, h);
            let changed = bs.preview_paper.replace(paper) != Some(paper);
            let view = &mut bs.preview_view;
            if changed || fit {
                view.fit = true;
            } else if zoom.is_finite() && zoom > 0. && zoom != 1. {
                view.fit = false;
                view.transform.scale = (view.transform.scale * zoom).clamp(*view.range.start(), *view.range.end());
            }
            if view.fit {
                let inside = (well - vec2(16., 16.)).max(vec2(1., 1.));
                view.transform = PreviewPane::fit_view(vec2(w, h), inside, &(f32::MIN_POSITIVE..=*view.range.end()));
            }
            let scale = view.transform.scale;
            let size = vec2(w * scale, h * scale);
            let extent = well.max(size + vec2(16., 16.));
            let mut area = egui::ScrollArea::both().id_salt("print_preview").max_width(well.x).max_height(well.y).auto_shrink([false, false])
                .scroll_source(egui::scroll_area::ScrollSource::ALL);
            if view.fit {
                area = area.scroll_offset(egui::Vec2::ZERO);
            } else if let Some((offset, previous, old_scale)) = bs.preview_scroll
                && (scale != old_scale || pan != egui::Vec2::ZERO)
            {
                // Each canvas centres the paper, even when only one axis overflows.
                let focus = if over && zoom != 1. {
                    ui.input(|i| i.pointer.hover_pos()).unwrap_or(viewport.center())
                } else {
                    viewport.center()
                } - viewport.min;
                let anchored = extent * 0.5 + (offset + focus - previous * 0.5) * (scale / old_scale) - focus;
                area = area.scroll_offset((anchored + pan).max(egui::Vec2::ZERO));
            }
            let scrolled = area.show(ui, |ui| {
                let (canvas, _) = ui.allocate_exact_size(extent, Sense::hover());
                let rect = Rect::from_center_size(canvas.center(), size);
                let p = ui.painter();
                p.rect_filled(rect.translate(vec2(2.0, 3.0)), 2.0, t.shadow);
                p.rect_filled(rect, 2.0, t.grid_bg);
                p.rect_stroke(rect, 2.0, Stroke::new(1.0, t.ribbon_border), StrokeKind::Inside);
                if let Some(d) = app.session.active() {
                    paint_page(p, rect, w, page, &d.wb, &t);
                    if !bs.print_options.hide_guides {
                        bs.print_options.guides(ui, rect, page, scale, &t);
                    }
                }
            });
            bs.preview_scroll = Some((scrolled.state.clamped_offset(), extent, scale));
            let sheet = page.get("sheet").and_then(Json::as_str).unwrap_or("");
            let range = page.get("range").and_then(Json::as_str).unwrap_or("");
            ui.add_space(4.0);
            dim(ui, &format!("{sheet} · {range}"));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(bs.preview_page > 0, egui::Button::new("◀")).on_hover_text(lang.tr("Previous page")).clicked() {
                    bs.preview_page = bs.preview_page.saturating_sub(1);
                }
                let text = lang
                    .tr("Page {page} of {pages}")
                    .replace("{page}", &page["page"].as_u64().unwrap_or(bs.preview_page as u64 + 1).to_string())
                    .replace("{pages}", &total.to_string());
                ui.label(text);
                if ui.add_enabled(bs.preview_page < last, egui::Button::new("▶")).on_hover_text(lang.tr("Next page")).clicked() {
                    bs.preview_page = (bs.preview_page + 1).min(last);
                }
            });
            ui.horizontal(|ui| {
                if let Some(next) = PreviewZoom::new(view).show(ui).view {
                    *view = next;
                }
                if ui.button(lang.tr("Fit Page")).clicked() {
                    view.fit = true;
                }
                ui.label("?").on_hover_text(lang.tr("Ctrl + wheel or Ctrl +/−: zoom. Drag or use arrows to pan. Ctrl+0: fit page. Page Up/Down: change page. Home/End: first/last page."));
            });
        });
    });
}

/// Most rows and columns one preview page draws (a page holds far fewer at any readable scale).
const PREVIEW_ROWS: u32 = 200;

const PREVIEW_COLS: u32 = 60;

/// Draws one printed page in miniature: the cells' displayed text at the page's print scale,
/// inside the sheet's margins. `paper_w` is the page width in points.
fn paint_page(p: &egui::Painter, rect: Rect, paper_w: f32, page: &Json, wb: &gridcraft_engine::model::Workbook, t: &Tokens) {
    let Some(range) = page.get("range").and_then(Json::as_str).and_then(gridcraft_engine::core::RangeRef::parse) else { return };
    let Some(sheet_index) = page.get("sheet").and_then(Json::as_str).and_then(|name| wb.sheet_index(name)) else { return };
    let Some(sh) = wb.sheet(sheet_index) else { return };
    let mut cf = CfCache::new();
    // Preview pixels per point, and per sheet pixel (sheet geometry is 96 dpi: 0.75 pt per pixel).
    let per_pt = rect.width() / paper_w;
    let print_scale =
        page.get("scale").and_then(Json::as_f64).filter(|s| s.is_finite() && *s > 0.0).map_or(1.0, |s| (s / 100.0) as f32).clamp(0.1, 4.0);
    let per_px = per_pt * 0.75 * print_scale;
    let margin =
        |i: usize, default: f32| page.get("marginsPt").and_then(|m| m.get(i)).and_then(Json::as_f64).map_or(default * 72.0, |v| v as f32) * per_pt;
    let body = Rect::from_min_max(
        pos2(rect.left() + margin(0, 0.7), rect.top() + margin(2, 0.75)),
        pos2(rect.right() - margin(1, 0.7), rect.bottom() - margin(3, 0.75)),
    );
    if !body.is_positive() {
        return;
    }
    let font = theme::ui_font((11.0 * per_pt * print_scale).clamp(3.0, 14.0));
    let last_row = range.end.row.min(range.start.row.saturating_add(PREVIEW_ROWS));
    let last_col = range.end.col.min(range.start.col.saturating_add(PREVIEW_COLS));
    let offset = |flag: &str, size: &str, extent: f32| {
        if page[flag].as_bool() == Some(true) { (extent - page[size].as_f64().unwrap_or_default() as f32 * per_pt).max(0.0) * 0.5 } else { 0.0 }
    };
    let start_x = body.left() + offset("centerH", "contentWidthPt", body.width());
    let mut y = body.top() + offset("centerV", "contentHeightPt", body.height());
    // Cell rectangles on the page, for the fill, gridline and border passes: the printed PDF
    // draws gridlines, then fills over them, then borders, with the text on top.
    let mut cells = Vec::new();
    let mut gy = y;
    for row in range.start.row..=last_row {
        let h = sh.row_height(row) * per_px;
        if h <= 0.0 {
            continue;
        }
        if gy >= body.bottom() {
            break;
        }
        let mut gx = start_x;
        for col in range.start.col..=last_col {
            let w = sh.col_width(col) * per_px;
            if w <= 0.0 {
                continue;
            }
            if gx >= body.right() {
                break;
            }
            cells.push((gridcraft_engine::core::CellRef::new(row, col), Rect::from_min_size(pos2(gx, gy), vec2(w, h))));
            gx += w;
        }
        gy += h;
    }
    let clipped = p.with_clip_rect(body);
    if sh.print.gridlines {
        let grey = Stroke::new((0.35 * per_pt * print_scale).clamp(0.5, 1.0), egui::Color32::from_gray(0xB0));
        for (_, r) in &cells {
            clipped.rect_stroke(*r, 0.0, grey, StrokeKind::Middle);
        }
    }
    for (cell, r) in &cells {
        crate::grid::preview_paint_cell_fill(&clipped, wb, sheet_index, sh, *cell, *r, &mut cf);
    }
    for cell in &cells {
        crate::grid::preview_paint_cell_borders(&clipped, wb, sheet_index, sh, *cell, per_px, &mut cf);
    }
    for row in range.start.row..=last_row {
        let h = sh.row_height(row) * per_px;
        if h <= 0.0 {
            continue;
        }
        if y >= body.bottom() {
            break;
        }
        let mut x = start_x;
        for col in range.start.col..=last_col {
            let w = sh.col_width(col) * per_px;
            if w <= 0.0 {
                continue;
            }
            if x >= body.right() {
                break;
            }
            let cell = gridcraft_engine::core::CellRef::new(row, col);
            let value = sh.value(cell);
            let text = gridcraft_engine::cmd::print::cell_print_text_override(wb, sh, cell, &value)
                .unwrap_or_else(|| gridcraft_engine::display::cell_text(wb, sh, cell));
            let checkbox = match &value {
                gridcraft_engine::core::Value::Bool(on) => Some(*on),
                gridcraft_engine::core::Value::Empty => Some(false),
                _ => None,
            };
            if let Some(on) = checkbox
                && !text.starts_with('=')
                && crate::grid::has_checkbox_format(wb, sheet_index, sh, cell, &mut cf)
            {
                let cell_rect = Rect::from_min_size(pos2(x, y), vec2(w, h));
                let size = (13.2 * per_px).min(w).min(h);
                crate::grid::paint_checkbox(&p.with_clip_rect(cell_rect.intersect(body)), cell_rect, size, on);
            } else if !text.is_empty() {
                let numeric = value.as_f64().is_some();
                // Text runs on over empty neighbours, as on the sheet; numbers stay in their cell.
                let mut span = w;
                if !numeric {
                    let mut next = col.saturating_add(1);
                    while next <= last_col && x + span < body.right() {
                        let neighbour = gridcraft_engine::core::CellRef::new(row, next);
                        let next_width = sh.col_width(next);
                        if !sh.value(neighbour).is_empty()
                            || (next_width > 0.0 && crate::grid::has_checkbox_format(wb, sheet_index, sh, neighbour, &mut cf))
                        {
                            break;
                        }
                        span += next_width * per_px;
                        next = next.saturating_add(1);
                    }
                }
                let clip = Rect::from_min_size(pos2(x, y), vec2(span, h)).intersect(body);
                let (anchor, at) =
                    if numeric { (Align2::RIGHT_CENTER, pos2(x + w - 1.0, y + h / 2.0)) } else { (Align2::LEFT_CENTER, pos2(x + 1.0, y + h / 2.0)) };
                let color = crate::grid::preview_text_color(wb, sheet_index, sh, cell, &mut cf).unwrap_or(t.cell_text);
                p.with_clip_rect(clip).text(at, anchor, text, font.clone(), color);
            }
            x += w;
        }
        y += h;
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Options {
    margins: Option<[f32; 6]>,
    heights: [f32; 2],
    center: [Option<bool>; 2],
    hide_guides: bool,
    dragging: bool,
    custom: bool,
}

const PRESETS: [(&str, [f32; 6]); 4] = [
    ("Normal", [18., 18., 19., 19., 8., 8.]),
    ("Narrow", [7., 7., 10., 10., 5., 5.]),
    ("Wide", [25., 25., 25., 25., 12., 12.]),
    ("No margins", [0.; 6]),
];

fn section(ui: &mut Ui, icon: Icon, label: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(17., 17.), Sense::hover());
        crate::icons::paint(ui.painter(), rect, icon, Tokens::get(ui.ctx()).accent);
        ui.strong(label);
    });
}

fn measures(ui: &mut Ui, labels: [&str; 2], values: &mut [f32], limits: [f32; 2]) -> bool {
    let lang = crate::i18n::current(ui.ctx());
    let mut changed = false;
    ui.columns(2, |columns| {
        for (i, col) in columns.iter_mut().enumerate() {
            let name = col.label(lang.tr(labels[i]));
            let input =
                egui::DragValue::new(&mut values[i]).speed(0.5).fixed_decimals(1).range(0.0..=limits[i]).suffix(format!(" {}", lang.tr("mm")));
            changed |= col.add_sized([col.available_width(), 26.], input).labelled_by(name.id).changed();
        }
    });
    changed
}

impl Options {
    fn params(&self, p: &mut Json) {
        if let Some(mm) = self.margins {
            p["marginsMm"] = json!(mm);
        }
        if self.heights != [0.; 2] {
            p["hfHeightMm"] = json!(self.heights);
        }
        for (key, choice) in ["centerH", "centerV"].into_iter().zip(self.center) {
            if let Some(on) = choice {
                p[key] = json!(on);
            }
        }
    }

    fn controls(&mut self, ui: &mut Ui, base: [f32; 6], center: [bool; 2]) {
        let lang = crate::i18n::current(ui.ctx());
        section(ui, Icon::Margins, lang.tr("Margins"));
        let mut mm = self.margins.unwrap_or(base);
        let selected = if self.custom {
            "Custom margins"
        } else if self.margins.is_none() {
            "Use Page Setup"
        } else {
            PRESETS.iter().find(|(_, v)| *v == mm).map_or("Custom margins", |v| v.0)
        };
        egui::ComboBox::from_id_salt("print_margin_presets")
            .width(ui.available_width())
            .truncate()
            .selected_text(lang.tr(selected))
            .show_ui(ui, |ui| {
                for (name, values) in PRESETS {
                    if ui.selectable_label(name == selected, lang.tr(name)).clicked() {
                        mm = values;
                        self.margins = Some(mm);
                        self.heights = [0.; 2];
                        self.custom = false;
                    }
                }
                if ui.selectable_label(self.custom, lang.tr("Custom margins")).clicked() {
                    self.custom = true;
                    self.margins = Some(mm);
                }
            })
            .response
            .accessible_name(lang.tr("Margins"));
        let mut edited = measures(ui, ["From top", "From bottom"], &mut mm[2..4], [508.; 2]);
        edited |= measures(ui, ["Left", "Right"], &mut mm[..2], [508.; 2]);
        ui.collapsing(lang.tr("Headers and footers"), |ui| {
            let limits = [mm[2], mm[3]];
            ui.strong(lang.tr("Distance from edge"));
            edited |= measures(ui, ["Header", "Footer"], &mut mm[4..], limits);
            ui.strong(lang.tr("Height (0 = automatic)"));
            edited |= measures(ui, ["Header", "Footer"], &mut self.heights, [508.; 2]);
        });
        if edited {
            for i in 0..2 {
                mm[i + 4] = mm[i + 4].min(mm[i + 2]);
                self.heights[i] = self.heights[i].min(508. - mm[i + 4]);
                mm[i + 2] = mm[i + 2].max(mm[i + 4] + self.heights[i]);
            }
            self.custom = true;
            self.margins = Some(mm);
        }
        let mut visible = !self.hide_guides;
        ui.checkbox(&mut visible, lang.tr("Show margins"));
        self.hide_guides = !visible;
        for (i, label) in ["Center horizontally", "Center vertically"].into_iter().enumerate() {
            let mut on = self.center[i].unwrap_or(center[i]);
            if ui.checkbox(&mut on, lang.tr(label)).changed() {
                self.center[i] = Some(on);
            }
        }
        if ui.link(lang.tr("Use sheet margins")).clicked() {
            *self = Self::default();
        }
    }

    fn guides(&mut self, ui: &mut Ui, rect: Rect, page: &Json, scale: f32, t: &Tokens) {
        let px = scale * 72. / 25.4;
        let mut mm: [f32; 6] = std::array::from_fn(|i| page["marginsPt"][i].as_f64().unwrap_or_default() as f32 * 25.4 / 72.);
        if let Some(current) = self.margins {
            mm = current;
        }
        for (i, label) in ["Left Margin", "Right Margin", "Top Margin", "Bottom Margin", "Header Margin", "Footer Margin"].into_iter().enumerate() {
            let vertical = i < 2;
            let from_end = i % 2 == 1;
            let span = if vertical { rect.x_range() } else { rect.y_range() };
            let at = if from_end { span.max - mm[i] * px } else { span.min + mm[i] * px };
            let (a, b) = if vertical { (pos2(at, rect.top()), pos2(at, rect.bottom())) } else { (pos2(rect.left(), at), pos2(rect.right(), at)) };
            // Separate handles even when both guides coincide at the paper edge.
            let handle = a
                + (b - a)
                    * if i >= 4 {
                        0.75
                    } else if vertical {
                        0.5
                    } else {
                        0.25
                    };
            let mut hit = Rect::from_two_pos(a, b).expand(4.).intersect(rect);
            if i >= 4 && (mm[i] - mm[i - 2]).abs() * px < 10.0 {
                hit.min.x = rect.center().x;
            }
            let id = ui.make_persistent_id(("print_margin", i));
            let cursor = if vertical { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical };
            let response = ui.interact(hit, id, Sense::drag()).on_hover_cursor(cursor);
            let grip =
                ui.interact(Rect::from_center_size(handle, vec2(24., 24.)).intersect(rect), id.with("grip"), Sense::drag()).on_hover_cursor(cursor);
            let active = response.dragged() || grip.dragged();
            let color = if active || response.hovered() || grip.hovered() { t.accent } else { t.page_break };
            if active {
                ui.painter().line_segment([a, b], Stroke::new(1.5, color));
            } else {
                ui.painter().extend(egui::Shape::dashed_line(&[a, b], Stroke::new(1., color), 5., 4.));
            }
            ui.painter().circle(handle, 4.5, t.grid_bg, Stroke::new(2., t.accent_dark));
            let name = crate::i18n::current(ui.ctx()).tr(label);
            response.on_hover_text(format!("{name}  {:.1}", mm[i]));
            grip.on_hover_text(format!("{name}  {:.1}", mm[i]));
            if active && let Some(pos) = ui.input(|input| input.pointer.interact_pos()) {
                let coord = if vertical { pos.x } else { pos.y };
                let raw = if from_end { span.max - coord } else { coord - span.min };
                self.dragging = true;
                adjust(&mut mm, self.heights, i, raw / px, span.span() / px);
                self.margins = Some(mm);
                self.custom = true;
                ui.ctx().request_repaint();
            }
        }
    }
}

fn adjust(mm: &mut [f32; 6], heights: [f32; 2], i: usize, distance: f32, extent: f32) {
    let (low, high) = match i {
        0..=1 => (0., extent - mm[i ^ 1] - 25.4),
        2..=3 => (mm[i + 2] + heights[i - 2], extent - mm[i ^ 1] - 25.4),
        4..=5 => (0., mm[i - 2] - heights[i - 4]),
        _ => return,
    };
    let high = high.clamp(0., 508.);
    mm[i] = ((distance * 2.).round() / 2.).clamp(low.min(high), high);
}

#[cfg(test)]
mod margin_tests {
    use super::*;
    #[test]
    fn drag_leaves_space_for_content_and_header() {
        let mut mm = PRESETS[0].1;
        adjust(&mut mm, [6., 0.], 2, 0., 297.);
        assert!(mm[2] >= mm[4] + 6.);
        adjust(&mut mm, [6., 0.], 4, 100., 297.);
        assert!(mm[4] + 6. <= mm[2]);
        adjust(&mut mm, [0.; 2], 1, 300., 210.);
        assert!(mm[0] + mm[1] < 210.);
    }
}
