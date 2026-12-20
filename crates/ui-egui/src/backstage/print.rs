use craft_ui::patterns::form_dialogs::{PreviewPane, PreviewZoom};
use gridcraft_engine::cf::CfCache;

use super::{
    Align2, Backstage, Icon, Json, Outcome, PrintScope, Rect, Sense, SheetApp, Stroke, StrokeKind, Tokens, Ui, dim, json, pos2, square_button, theme,
    vec2,
};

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

    if bs.print_scope == PrintScope::Selection
        && let Some(d) = app.session.active()
    {
        let selection = d.selection.a1();
        params["range"] = json!(selection);
    }
    if !bs.fit_axis.is_empty() {
        params["fitAxis"] = json!(bs.fit_axis);
    }
    let Some(doc) = app.session.active() else { return };
    let sheet = doc.wb.active_sheet();
    let settings = doc.wb.active().map(|sh| &sh.print);
    let base = settings.map_or([18., 18., 19., 19., 8., 8.], |st| st.margins.map(|x| (x * 25.4).clamp(0., 508.)));
    let center = settings.map_or([false; 2], |st| [st.center_h, st.center_v]);
    bs.print_options.params(&mut params);
    let key = (uid, revision, sheet, params.clone());
    if bs.preview.as_ref().is_none_or(|(k, _)| *k != key) {
        let preview = app.session.run("file.printPreview", params.clone()).unwrap_or(Json::Null);
        bs.preview = Some((key, preview));
    }
    let pages = bs.preview.as_ref().and_then(|(_, p)| p.get("pageList")).and_then(Json::as_array).map_or(&[][..], Vec::as_slice);
    ui.horizontal_top(|ui| {
        let width = (ui.available_width() * 0.45).clamp(260.0, 380.0);
        ui.allocate_ui_with_layout(vec2(width, ui.available_height()), egui::Layout::top_down(egui::Align::Min), |ui| {
            egui::ScrollArea::vertical().id_salt("print_settings").show(ui, |ui| {
                ui.set_width((width - 24.0).max(224.0));
                ui.spacing_mut().item_spacing.y = 7.0;
                if let Some(discover) = &app.services.printers {
                    crate::printing::show(&mut app.printing, ui, discover, |label| lang.tr(label).to_owned());
                }
                let can_print = app.services.print_native.is_none() || app.printing.ready();
                if ui.add_enabled_ui(can_print, |ui| square_button(ui, Icon::Print, lang.tr("Print"))).inner.clicked()
                    && app.commit_edit(0, 0, false, false)
                {
                    app.print_now(params.clone());
                    out.close = app.services.print_native.is_none();
                }
                if ui.button(lang.tr("Save as PDF…")).clicked() {
                    app.run_or_alert("file.exportPdf", params.clone());
                }
                ui.separator();
                ui.strong(lang.tr("Print What"));
                egui::ComboBox::from_id_salt("backstage_print_scope")
                    .width(ui.available_width())
                    .truncate()
                    .selected_text(lang.tr(bs.print_scope.label()))
                    .show_ui(ui, |ui| {
                        for scope in PrintScope::ALL {
                            if ui.selectable_label(bs.print_scope == scope, lang.tr(scope.label())).clicked() {
                                bs.print_scope = scope;
                                bs.preview_page = 0;
                            }
                        }
                    })
                    .response
                    .accessible_name(lang.tr("Print What"));
                ui.add_space(8.0);
                ui.strong(lang.tr("Scaling"));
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
                            if ui.selectable_value(&mut bs.fit_axis, axis, lang.tr(label)).changed() {
                                bs.preview_page = 0;
                            }
                        }
                    })
                    .response
                    .accessible_name(lang.tr("Scaling"));
                ui.add_space(8.0);
                ui.separator();
                bs.print_options.controls(ui, base, center);
                ui.separator();
                if ui.link(lang.tr("Page Setup…")).clicked() {
                    app.open_dialog("pageSetup", json!({}));
                }
            });
        });
        ui.add_space(24.0);
        ui.vertical(|ui| {
            if pages.is_empty() {
                dim(ui, lang.tr("Nothing to print."));
                return;
            }
            let last = pages.len().saturating_sub(1);
            bs.preview_page = bs.preview_page.min(last);
            let Some(page) = pages.get(bs.preview_page) else { return };
            // Paper proportions from the preview (points); hostile sizes fall back to Letter.
            let w = page.get("width").and_then(Json::as_f64).filter(|w| w.is_finite() && *w > 1.0).unwrap_or(612.0) as f32;
            let h = page.get("height").and_then(Json::as_f64).filter(|h| h.is_finite() && *h > 1.0).unwrap_or(792.0) as f32;
            // Use WordCraft's preview controls, painting spreadsheet cells at the chosen zoom.
            let well = vec2(ui.available_width().max(80.0), (ui.available_height() - 108.0).max(100.0));
            let view = &mut bs.preview_view;
            if view.fit {
                view.transform = PreviewPane::fit_view(vec2(w, h), well, &view.range);
            }
            let scale = view.transform.scale;
            egui::ScrollArea::both().id_salt("print_preview").max_height(well.y).auto_shrink([false, false]).show(ui, |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(w * scale, h * scale), Sense::hover());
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
                    .replace("{page}", &(bs.preview_page + 1).to_string())
                    .replace("{pages}", &pages.len().to_string());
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
    custom: bool,
}

const PRESETS: [(&str, [f32; 6]); 4] = [
    ("Normal", [18., 18., 19., 19., 8., 8.]),
    ("Narrow", [7., 7., 10., 10., 5., 5.]),
    ("Wide", [25., 25., 25., 25., 12., 12.]),
    ("No margins", [0.; 6]),
];

fn measure(ui: &mut Ui, label: &str, value: &mut f32, max: f32) -> bool {
    let lang = crate::i18n::current(ui.ctx());
    ui.horizontal(|ui| {
        let name = ui.label(lang.tr(label));
        let changed =
            ui.add_sized([80., 26.], egui::DragValue::new(value).speed(0.5).fixed_decimals(1).range(0.0..=max)).labelled_by(name.id).changed();
        ui.label(lang.tr("mm"));
        changed
    })
    .inner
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
        ui.strong(lang.tr("Margins"));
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
        let mut edited = false;
        for (i, label) in [(2, "From top"), (3, "From bottom"), (0, "Left"), (1, "Right")] {
            edited |= measure(ui, label, &mut mm[i], 508.);
        }
        ui.collapsing(lang.tr("Headers and footers"), |ui| {
            ui.label(lang.tr("Distance from edge"));
            for (i, label) in [(4, "Header"), (5, "Footer")] {
                let limit = mm[i - 2];
                edited |= measure(ui, label, &mut mm[i], limit);
            }
            ui.label(lang.tr("Height (0 = automatic)"));
            for (height, label) in self.heights.iter_mut().zip(["Header", "Footer"]) {
                edited |= measure(ui, label, height, 508.);
            }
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
            let color = if active || response.hovered() || grip.hovered() { t.accent } else { t.text };
            ui.painter().line_segment([a, b], Stroke::new(1., color));
            ui.painter().circle_filled(handle, 4., color);
            let name = crate::i18n::current(ui.ctx()).tr(label);
            response.on_hover_text(format!("{name}  {:.1}", mm[i]));
            grip.on_hover_text(format!("{name}  {:.1}", mm[i]));
            if active && let Some(pos) = ui.input(|input| input.pointer.interact_pos()) {
                let coord = if vertical { pos.x } else { pos.y };
                let raw = if from_end { span.max - coord } else { coord - span.min };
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
