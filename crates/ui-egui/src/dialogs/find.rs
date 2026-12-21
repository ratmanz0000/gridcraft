use egui::Modifiers;
use gridcraft_engine::model::Visibility;

use super::show::ok_cancel_with_button_priority;
use super::{Dialog, Json, Key, SheetApp, json};

/// Draws the Find/Replace form with case, whole-cell and workbook options, requests field focus once, and runs find/replace with the current parameters.
pub(super) fn find(app: &mut SheetApp, ui: &mut egui::Ui, d: &mut Dialog, open: &mut bool) {
    // The dialog stays open over the sheet, so Undo and Redo reach the workbook (a Replace All
    // is undone without closing it first); inside a text box they edit the typed text instead.
    // A modal message blocks workbook shortcuts; otherwise use the grid's own shortcut table.
    if app.message.is_none() && !ui.ctx().text_edit_focused() {
        let pressed = ui.input_mut(|i| {
            [(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z), (Modifiers::COMMAND, Key::Z), (Modifiers::COMMAND, Key::Y)]
                .into_iter()
                .find(|&(m, key)| i.consume_key(m, key))
        });
        if let Some((m, key)) = pressed {
            crate::ribbon::shortcut(app, key, m);
        }
    }
    let lang = app.ui.language;
    let width = (ui.ctx().content_rect().width() - 56.).clamp(260., 510.);
    ui.set_width(width);
    let mut changed = false;
    ui.horizontal(|ui| {
        for tab in ["Find", "Replace"] {
            let label = match (lang, tab) {
                (crate::i18n::Language::Ru, "Find") => lang.tr("Find|Find"),
                (crate::i18n::Language::Ru, _) => lang.tr("Find|Replace"),
                _ => lang.tr(tab),
            };
            if ui.selectable_label(d.tab == tab, label).clicked() && d.tab != tab {
                d.tab = tab.into();
                d.values.remove("focused");
                changed = true;
            }
        }
    });
    ui.separator();
    let replacing = d.tab == "Replace";
    let mut what = d.values["what"].as_str().unwrap_or_default().to_owned();
    let mut with = d.values["with"].as_str().unwrap_or_default().to_owned();
    let mut case = d.values.get("matchCase").and_then(Json::as_bool).unwrap_or(false);
    let mut whole = d.values.get("wholeCell").and_then(Json::as_bool).unwrap_or(false);
    let mut columns = d.values.get("byColumns").and_then(Json::as_bool).unwrap_or(false);
    let mut values = d.values.get("lookIn").and_then(Json::as_str) == Some("values");
    let selected = app.session.active().is_some_and(|doc| {
        let sel = &doc.selection;
        !sel.is_single_cell() && !(sel.ranges.len() == 1 && doc.wb.active().and_then(|sh| sh.merge_at(sel.current().start)) == Some(sel.current()))
    });
    let mut scope = d.values.get("within").and_then(Json::as_str).unwrap_or("sheet").to_string();
    if !d.values.contains_key("focused") && selected && scope == "sheet" && !d.values.contains_key("scopeSet") {
        scope = "selection".into();
    }
    let mut enter = false;
    let mut shift = false;
    egui::Grid::new("find_fields").num_columns(2).spacing([12., 8.]).show(ui, |ui| {
        for (key, text) in [("Find what:", &mut what), ("Replace with:", &mut with)] {
            let enabled = key == "Find what:" || replacing;
            let label = ui.add_enabled(enabled, egui::Label::new(lang.tr(key)));
            let r = ui.add_enabled(enabled, egui::TextEdit::singleline(text).desired_width((width - 138.).max(100.))).labelled_by(label.id);
            if key == "Find what:" && !d.values.contains_key("focused") {
                r.request_focus();
                d.values.insert("focused".into(), json!(true));
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                enter = true;
                shift = ui.input(|i| i.modifiers.shift);
                r.request_focus();
            }
            changed |= r.changed();
            ui.end_row();
        }
        ui.label(lang.tr("Within:"));
        ui.horizontal_wrapped(|ui| {
            for (key, name) in [("sheet", "Find|Sheet"), ("workbook", "Workbook"), ("selection", "Find|Selection")] {
                if ui.selectable_value(&mut scope, key.to_string(), lang.tr(name)).changed() {
                    changed = true;
                    d.values.insert("scopeSet".into(), json!(true));
                }
            }
        });
        ui.end_row();
        ui.label(lang.tr("Search:"));
        ui.horizontal_wrapped(|ui| {
            changed |= ui.selectable_value(&mut columns, false, lang.tr("By Rows")).changed();
            changed |= ui.selectable_value(&mut columns, true, lang.tr("By Columns")).changed();
        });
        ui.end_row();
        ui.label(lang.tr("Look in:"));
        ui.horizontal_wrapped(|ui| {
            if replacing {
                ui.label(lang.tr("Cell contents and formulas"));
            } else {
                changed |= ui.selectable_value(&mut values, false, lang.tr("Formulas")).changed();
                changed |= ui.selectable_value(&mut values, true, lang.tr("Values")).changed();
            }
        });
        ui.end_row();
    });
    ui.horizontal_wrapped(|ui| {
        changed |= ui.checkbox(&mut case, lang.tr("Match case")).changed();
        changed |= ui.checkbox(&mut whole, lang.tr("Match entire cell contents")).changed();
    });
    if changed {
        d.result = None;
    }
    let look = if values { "values" } else { "formulas" };
    let mut base = json!({"what":what,"matchCase":case,"wholeCell":whole,"within":scope,"byColumns":columns,"lookIn":look});
    if let Some(obj) = base.as_object() {
        for (k, v) in obj {
            d.values.insert(k.clone(), v.clone());
        }
    }
    d.values.insert("with".into(), json!(with));
    if replacing {
        base["lookIn"] = json!("formulas");
    }
    ui.separator();
    let mut next = false;
    let mut previous = false;
    let mut find_all = false;
    let mut replace = None;
    ui.horizontal_wrapped(|ui| {
        find_all = ui.button(lang.tr("Find All")).clicked();
        previous = ui.button(lang.tr("Find Previous")).on_hover_text("Shift+Enter").clicked();
        next = ui.button(lang.tr("Find Next")).on_hover_text("Enter").clicked();
    });
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(replacing, egui::Button::new(lang.tr("Replace All"))).clicked() {
            replace = Some(true);
        }
        if ui.add_enabled(replacing, egui::Button::new(lang.tr("Replace"))).clicked() {
            replace = Some(false);
        }
        if ui.button(lang.tr("Close")).clicked() {
            *open = false;
        }
    });
    if enter {
        previous = shift;
        next = !shift;
    }
    let title = lang.tr("Find and Replace").to_owned();
    if what.is_empty() && (replace.is_some() || find_all || next || previous) {
        app.message = Some((title, lang.tr("Enter text to search for.").into()));
        return;
    }
    if let Some(all) = replace {
        d.result = None;
        let mut p = base.clone();
        p["with"] = json!(with);
        p["all"] = json!(all);
        match app.run("edit.replace", p) {
            Ok(r) => {
                if all || r["skipped"].as_u64().unwrap_or_default() > 0 {
                    let mut status = lang.tr("Cells replaced: {count}").replace("{count}", &r["replaced"].to_string());
                    if let Some(n) = r["skipped"].as_u64() {
                        status.push_str(&lang.tr(" · Skipped: {count}").replace("{count}", &n.to_string()));
                    }
                    app.toast = Some((status, crate::now_ms()));
                }
                next = !all;
            }
            Err(e) => {
                app.message = Some((title.clone(), crate::clean_error(&e)));
                return;
            }
        }
    }
    if next || previous || find_all {
        base["all"] = json!(find_all);
        base["previous"] = json!(previous);
        match app.run("edit.find", base) {
            Ok(r) if find_all => d.result = Some(r),
            Ok(_) => app.grid.ensure_visible = true,
            Err(e) => {
                d.result = None;
                if e.contains("We couldn't find what you were looking for:") {
                    if replace.is_none() {
                        app.toast = Some((lang.tr("No matches found.").into(), crate::now_ms()));
                    }
                } else {
                    app.message = Some((title, crate::clean_error(&e)));
                }
            }
        }
    }
    if let Some(list) = d.result.as_ref().and_then(|r| r["results"].as_array()) {
        ui.separator();
        ui.label(lang.tr("{count} cell(s) found").replace("{count}", &list.len().to_string()));
        let row = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical().max_height(180.).show_rows(ui, row, list.len(), |ui, rows| {
            for item in &list[rows] {
                let sheet = item["sheet"].as_str().unwrap_or_default();
                let label = format!("{}  {}  {}", sheet, item["cell"].as_str().unwrap_or_default(), item["value"].as_str().unwrap_or_default());
                if ui.add_sized([width - 20., row], egui::Button::selectable(false, label).truncate()).clicked() {
                    if scope == "workbook"
                        && let Err(e) = app.run("sheet.activate", json!({"sheet":sheet}))
                    {
                        app.message = Some((lang.tr("Find and Replace").into(), crate::clean_error(&e)));
                        continue;
                    }
                    let mut target = json!({"cell":item["cell"]});
                    if scope == "selection"
                        && let Some(doc) = app.session.active()
                    {
                        target = json!({"range":doc.selection.a1(),"active":item["cell"]});
                    }
                    app.run_or_alert("selection.set", target);
                    app.grid.ensure_visible = true;
                }
            }
        });
    }
}

/// What the Go To dialog lists: the named ranges of every sheet, then the references gone to
/// before, newest first.
pub(super) fn go_to_entries(app: &SheetApp) -> Vec<String> {
    app.session
        .active()
        .map(|doc| {
            let mut v = gridcraft_engine::cmd::edit::go_to_names(&doc.wb, doc.wb.active_sheet());
            v.extend(doc.go_to_recent.iter().cloned());
            v
        })
        .unwrap_or_default()
}

/// Lists visible worksheets in workbook order. Keep the button and its action tied to the open
/// workbook and sheet, even if an automation command moves a sheet while the dialog is open.
fn go_to_sheets(app: &SheetApp, ui: &mut egui::Ui, row_height: f32) -> Option<(u64, u64)> {
    let doc = app.session.active()?;
    let sheets: Vec<_> = doc.wb.sheets.iter().filter(|sheet| sheet.visibility == Visibility::Visible).collect();
    ui.label(app.ui.language.tr("Visible sheets"));
    let mut target = None;
    egui::ScrollArea::vertical().id_salt("go-to-sheets").max_height(100.0).show_rows(ui, row_height, sheets.len(), |ui, rows| {
        for sheet in sheets.get(rows).unwrap_or_default() {
            let id = (doc.uid, sheet.uid.get());
            let scope = egui::UiBuilder::new().scope_id(ui.scope_id().with(id));
            if ui.scope_builder(scope, |ui| ui.button(&sheet.name)).inner.clicked() {
                target = Some(id);
            }
        }
    });
    target
}

/// Draws the workbook's sheets and its virtualized name/reference list, with the existing reference
/// field and Go To Special route.
pub(super) fn go_to(app: &mut SheetApp, ui: &mut egui::Ui, d: &mut Dialog, confirm: &mut bool) {
    let lang = app.ui.language;
    let entries: Vec<String> =
        d.result.as_ref().and_then(Json::as_array).map(|a| a.iter().filter_map(Json::as_str).map(str::to_owned).collect()).unwrap_or_default();
    let current = d.values.get("reference").and_then(Json::as_str).unwrap_or("").to_string();
    // A workbook can hold thousands of names: only the rows in view are laid out.
    let row_height = ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y;
    if let Some((doc_id, sheet_id)) = go_to_sheets(app, ui, row_height) {
        // A sheet button owns Enter, even if committing the edit opens a validation alert.
        ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        if app.editor.as_ref().is_some_and(|edit| !edit.can_point()) && !app.commit_edit(0, 0, false, false) {
            return;
        }
        let sheet = app
            .session
            .active()
            .filter(|doc| doc.uid == doc_id)
            .and_then(|doc| doc.wb.sheets.iter().position(|sheet| sheet.uid.get() == sheet_id && sheet.visibility == Visibility::Visible));
        if let Some(sheet) = sheet {
            if let Err(error) = app.run("sheet.activate", json!({"sheet": sheet})) {
                app.message = Some((lang.tr("Go To").into(), crate::clean_error(&error)));
            } else {
                *confirm = true;
            }
        }
        return;
    }
    ui.label(lang.tr("Named ranges and recent references"));
    let mut refocus = false;
    egui::ScrollArea::vertical().id_salt("go-to-references").max_height(160.0).auto_shrink([false, true]).show_rows(
        ui,
        row_height,
        entries.len(),
        |ui, rows| {
            for n in entries.get(rows).unwrap_or_default() {
                let resp = ui.selectable_label(current == *n, n);
                if resp.clicked() || resp.double_clicked() {
                    d.values.insert("reference".into(), json!(n));
                    refocus = true;
                }
                if resp.double_clicked() {
                    *confirm = true;
                }
            }
        },
    );
    let mut r = d.values.get("reference").and_then(Json::as_str).unwrap_or("").to_string();
    ui.horizontal(|ui| {
        let label = ui.label(lang.tr("Reference:"));
        let response = ui.text_edit_singleline(&mut r).labelled_by(label.id);
        if refocus || !d.focus_initialized {
            d.focus_initialized = response.has_focus();
            response.request_focus();
        }
    });
    d.values.insert("reference".into(), json!(r.clone()));
    if ui.button("Special…").clicked() {
        app.open_dialog("goToSpecial", json!({}));
        return;
    }
    let mut open = true;
    ok_cancel_with_button_priority(ui, confirm, &mut open);
    if *confirm {
        app.run_or_alert("edit.goTo", json!({"reference": r, "record": true}));
        app.grid.ensure_visible = true;
    }
    if !open {
        *confirm = true;
    }
}
