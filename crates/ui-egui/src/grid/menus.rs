use super::editor::popup_dismissed;
use super::geo::Geo;
use super::tables::filter_table_range;
use super::{Drag, FillTag, RangeRef, Rect, Sense, Sheet, SheetApp, Stroke, Tokens, col_to_letters, json, pos2, vec2};
use gridcraft_engine::cmd::data::{FilterChoice, filter_search_matches};

type DateKey = (i32, u32, u32);

type Choices = (Vec<FilterChoice>, Option<Vec<FilterChoice>>);
type Book = gridcraft_engine::model::Workbook;
#[cfg(not(target_arch = "wasm32"))]
type Column = (usize, u32, crate::i18n::Language);

#[cfg(not(target_arch = "wasm32"))]
struct Preparing {
    key: Column,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    receiver: std::sync::mpsc::Receiver<Choices>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Preparing {
    fn drop(&mut self) {
        self.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Per-window cache. Weak ownership neither pins undo history nor permits stale
/// hits after an in-place edit: Arc::make_mut detaches outstanding weak pointers.
#[derive(Default)]
pub(crate) struct FilterCache {
    snapshot: std::sync::Weak<gridcraft_engine::model::Workbook>,
    entries: Vec<(usize, u32, crate::i18n::Language, Choices)>,
    #[cfg(not(target_arch = "wasm32"))]
    preparing: Option<Preparing>,
    #[cfg(not(target_arch = "wasm32"))]
    warmed: Option<(u64, usize)>,
}

impl FilterCache {
    fn cancel(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.preparing = None;
        }
    }

    fn get(&mut self, wb: &std::sync::Arc<Book>, sheet: usize, col: u32, lang: crate::i18n::Language) -> Option<Choices> {
        let snapshot = std::sync::Arc::downgrade(wb);
        if !self.snapshot.ptr_eq(&snapshot) {
            self.cancel();
            self.entries.clear();
            self.snapshot = snapshot;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.preparing.as_ref().is_some_and(|p| p.key != (sheet, col, lang)) {
            self.cancel();
        }
        if let Some((_, _, _, choices)) = self.entries.iter().find(|(s, c, l, _)| (*s, *c, *l) == (sheet, col, lang)) {
            return Some(choices.clone());
        }
        let compute = || gridcraft_engine::cmd::data::prepare_filter_menu_indexed(wb, sheet, col, |key| lang.tr(key), None);
        #[cfg(target_arch = "wasm32")]
        let choices = compute();
        #[cfg(not(target_arch = "wasm32"))]
        let choices = if let Some(job) = self.preparing.take() {
            match job.receiver.try_recv() {
                Ok(result) => result,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.preparing = Some(job);
                    return None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => compute(),
            }
        } else if wb.sheet(sheet).and_then(|s| s.autofilter.as_ref()).is_some_and(|af| af.range.height() > 4096) {
            let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let flag = cancel.clone();
            let source = wb.clone();
            let (tx, receiver) = std::sync::mpsc::channel();
            if std::thread::Builder::new()
                .name("filter-choices".into())
                .spawn(move || {
                    let values = gridcraft_engine::cmd::data::prepare_filter_menu_indexed(&source, sheet, col, |key| lang.tr(key), Some(&flag));
                    if !flag.load(std::sync::atomic::Ordering::Relaxed) {
                        let _ = tx.send(values);
                    }
                })
                .is_ok()
            {
                self.preparing = Some(Preparing { key: (sheet, col, lang), cancel, receiver });
                return None;
            }
            compute()
        } else {
            compute()
        };
        let size: usize = choices
            .0
            .iter()
            .chain(choices.1.iter().flatten())
            .map(|c| {
                std::mem::size_of::<FilterChoice>()
                    + c.label.len()
                    + c.identity.as_ref().map_or(0, String::len)
                    + c.value.as_ref().map_or(0, String::len)
            })
            .sum();
        if size <= 4 * 1024 * 1024 {
            if self.entries.len() >= 3 {
                self.entries.remove(0);
            }
            self.entries.push((sheet, col, lang, choices.clone()));
        }
        Some(choices)
    }
}
enum Entry {
    Value(usize),
    Group(DateKey, std::ops::Range<usize>, usize, usize),
}

#[test]
fn cached_choices_do_not_leak_popup_edits_or_survive_source_changes() {
    let mut s = gridcraft_engine::Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["Header"],["X"]]})).unwrap();
    s.execute("data.filter", json!({"range":"A1:A2"})).unwrap();
    let mut cache = FilterCache::default();
    let read =
        |cache: &mut FilterCache, s: &gridcraft_engine::Session| cache.get(&s.active().unwrap().wb, 0, 0, crate::i18n::Language::En).unwrap().0;
    let mut first = read(&mut cache, &s);
    first[0].checked = false;
    assert!(read(&mut cache, &s)[0].checked);
    s.execute("range.setValues", json!({"range":"A2","values":[["Y"]]})).unwrap();
    assert_eq!(read(&mut cache, &s)[0].label, "Y");
}

/// Indexes refer to the popup's immutable order, including duplicate display labels.
#[derive(Default)]
pub(crate) struct FilterList {
    conditions: bool,
    focus_last: bool,
    search_keys: Vec<Option<Box<str>>>,
    previous_query: String,
    pending_enter: bool,
    input_focus: Option<egui::Id>,
    any: bool,
    rules: Vec<(String, String)>,
    initial: Vec<bool>,
    rows: Vec<usize>,
    visible: Vec<Entry>,
    expanded: std::collections::BTreeSet<DateKey>,
    selected: usize,
    focused: Option<(egui::Id, usize)>,
    revision: u64,
    snapshot: std::sync::Weak<gridcraft_engine::model::Workbook>,
    full: Option<Vec<FilterChoice>>,
}

impl FilterList {
    fn search(&mut self, checks: &mut [FilterChoice], needle: &str) {
        let mut old_rows = std::mem::take(&mut self.rows);
        self.selected = 0;
        self.focused = None;
        let plain = !needle.is_empty() && !needle.contains(['*', '?']);
        let compact = if plain { needle.replace(char::is_whitespace, "") } else { String::new() };
        if plain && self.search_keys.len() != checks.len() {
            // Numeric and plain lowercase ASCII labels are already search keys.
            self.search_keys = checks
                .iter()
                .map(|c| {
                    if c.label.bytes().all(|b| b.is_ascii_graphic() && !b.is_ascii_uppercase()) {
                        None
                    } else {
                        let mut key = c.label.to_lowercase();
                        key.retain(|ch| !ch.is_whitespace());
                        Some(key.into_boxed_str())
                    }
                })
                .collect();
        }
        let narrow = plain && !self.previous_query.is_empty() && compact.starts_with(&self.previous_query) && self.search_keys.len() == checks.len();
        self.previous_query.clone_from(&compact);
        if narrow {
            old_rows.retain(|&i| {
                checks[i].checked = self.search_keys[i].as_deref().unwrap_or(&checks[i].label).contains(&compact);
                checks[i].checked
            });
            self.selected = old_rows.len();
            self.rows = old_rows;
        } else {
            old_rows.clear();
            self.rows = old_rows;
            for (i, (choice, &initial)) in checks.iter_mut().zip(&self.initial).enumerate() {
                choice.checked = if needle.is_empty() {
                    initial
                } else if plain {
                    self.search_keys[i].as_deref().unwrap_or(&choice.label).contains(&compact)
                } else {
                    filter_search_matches(&choice.label, needle)
                };
                if needle.is_empty() || choice.checked {
                    self.rows.push(i);
                    self.selected += usize::from(choice.checked);
                }
            }
        }
        self.expanded.clear();
        if needle.is_empty() && checks.iter().any(|c| c.date.is_some()) {
            self.rows.sort_by_key(|&i| (checks[i].date.is_none(), checks[i].date));
            self.rebuild_tree(checks);
        } else {
            // Only grouped dates need a second list. Flat lists project the
            // visible viewport directly from the matching row indexes.
            self.visible.clear();
        }
    }

    fn rebuild_tree(&mut self, checks: &[FilterChoice]) {
        self.visible.clear();
        self.focused = None;
        self.add_level(checks, 0..self.rows.len(), 0);
        self.refresh_groups(checks);
    }

    fn refresh_groups(&mut self, checks: &[FilterChoice]) {
        for entry in &mut self.visible {
            if let Entry::Group(_, range, _, n) = entry {
                *n = self.rows[range.clone()].iter().filter(|&&i| checks[i].checked).count();
            }
        }
    }

    fn add_level(&mut self, checks: &[FilterChoice], range: std::ops::Range<usize>, level: u8) {
        let key = |date: DateKey| match level {
            0 => (date.0, 0, 0),
            1 => (date.0, date.1, 0),
            _ => date,
        };
        let mut start = range.start;
        while start < range.end {
            let i = self.rows[start];
            let Some(date) = checks[i].date else {
                self.visible.push(Entry::Value(i));
                start += 1;
                continue;
            };
            let group = key(date);
            let mut end = start + 1;
            while end < range.end && checks[self.rows[end]].date.map(key) == Some(group) {
                end += 1;
            }
            if level == 2 && end == start + 1 {
                self.visible.push(Entry::Value(i));
            } else {
                let count = self.rows[start..end].iter().map(|&i| checks[i].count).sum();
                self.visible.push(Entry::Group(group, start..end, count, 0));
                if self.expanded.contains(&group) {
                    if level == 2 {
                        self.visible.extend(self.rows[start..end].iter().copied().map(Entry::Value));
                    } else {
                        self.add_level(checks, start..end, level + 1);
                    }
                }
            }
            start = end;
        }
    }

    fn show(&mut self, ui: &mut egui::Ui, checks: &mut [FilterChoice], reset_scroll: bool) {
        let height = ui.spacing().interact_size.y.max(ui.text_style_height(&egui::TextStyle::Button));
        let mut area = egui::ScrollArea::vertical().max_height(220.0).auto_shrink([false, true]);
        let len = if self.visible.is_empty() { self.rows.len() } else { self.visible.len() };
        let target = self.focused.take().and_then(|(id, index)| {
            if !ui.memory(|m| m.has_focus(id)) {
                return None;
            }
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    Some(index.saturating_add(1).min(len.saturating_sub(1)))
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    Some(index.saturating_sub(1))
                } else {
                    None
                }
            })
        });
        if reset_scroll {
            area = area.vertical_scroll_offset(0.0);
        } else if let Some(index) = target {
            area = area.vertical_scroll_offset(index.saturating_sub(4) as f32 * (height + ui.spacing().item_spacing.y));
        }
        let mut toggle = None;
        let mut date_changed = false;
        area.show_rows(ui, height, len, |ui, rows| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            for row in rows {
                let flat;
                let entry = if self.visible.is_empty() {
                    let Some(&index) = self.rows.get(row) else { continue };
                    flat = Entry::Value(index);
                    &flat
                } else {
                    let Some(entry) = self.visible.get(row) else { continue };
                    entry
                };
                let count = match entry {
                    Entry::Value(i) => checks[*i].count,
                    Entry::Group(_, _, n, _) => *n,
                };
                let response = ui
                    .horizontal(|ui| {
                        let count = count.to_string();
                        let width = ui
                            .painter()
                            .layout_no_wrap(count.clone(), egui::TextStyle::Small.resolve(ui.style()), Tokens::get(ui.ctx()).text_dim)
                            .size()
                            .x;
                        let available = (ui.available_width() - width - ui.spacing().item_spacing.x).max(1.);
                        let response = ui
                            .allocate_ui_with_layout(vec2(available, height), egui::Layout::left_to_right(egui::Align::Center), |ui| match entry {
                                Entry::Value(i) => {
                                    let choice = &mut checks[*i];
                                    if choice.date.is_some() {
                                        ui.add_space(24.);
                                    }
                                    let response = ui.checkbox(&mut choice.checked, choice.label.as_str()).on_hover_text(choice.label.as_str());
                                    if response.changed() {
                                        date_changed |= choice.date.is_some();
                                        self.selected =
                                            if choice.checked { self.selected.saturating_add(1) } else { self.selected.saturating_sub(1) };
                                    }
                                    response
                                }
                                Entry::Group(key, range, _, n) => {
                                    let (year, month, day) = *key;
                                    let title = if month == 0 {
                                        year.to_string()
                                    } else if day == 0 {
                                        ui.add_space(12.);
                                        format!("{month:02}.{year}")
                                    } else {
                                        ui.add_space(24.);
                                        format!("{day:02}.{month:02}.{year}")
                                    };
                                    let open = self.expanded.contains(key);
                                    if ui.small_button(if open { "−" } else { "+" }).on_hover_text(&title).clicked() {
                                        toggle = Some(*key);
                                    }
                                    let children = &self.rows[range.clone()];
                                    let n = *n;
                                    let mut checked = n == children.len();
                                    let partial = n > 0 && !checked;
                                    let response = ui.add(egui::Checkbox::new(&mut checked, title).indeterminate(partial));
                                    if response.changed() {
                                        date_changed = true;
                                        for &i in children {
                                            checks[i].checked = checked;
                                        }
                                        self.selected = self.selected.saturating_sub(n) + if checked { children.len() } else { 0 };
                                    }
                                    response
                                }
                            })
                            .inner;
                        ui.label(egui::RichText::new(count).small().color(Tokens::get(ui.ctx()).text_dim));
                        response
                    })
                    .inner;
                if target == Some(row) {
                    response.request_focus();
                }
                if response.has_focus() {
                    self.focused = Some((response.id, row));
                }
            }
        });
        if date_changed {
            self.refresh_groups(checks);
        }
        if let Some(key) = toggle {
            if !self.expanded.remove(&key) {
                self.expanded.insert(key);
            }
            self.rebuild_tree(checks);
            ui.ctx().request_repaint();
        }
    }
}

#[test]
fn narrowing_and_replacing_filter_queries_recompute_selection() {
    let mut checks = ["Москва", "М о ре", "Киев", "123", "1 2A"].map(|label| FilterChoice {
        label: label.to_owned(),
        date: None,
        count: 1,
        identity: None,
        value: None,
        checked: label == "Киев",
    });
    let mut list = FilterList { initial: checks.iter().map(|c| c.checked).collect(), ..Default::default() };
    for (query, expected) in [
        ("мо", vec![0, 1]),
        ("мос", vec![0]),
        ("мо", vec![0, 1]),
        ("*к*", vec![0, 2]),
        ("12", vec![3, 4]),
        ("123", vec![3]),
        ("12a", vec![4]),
        ("", vec![2]),
    ] {
        list.search(&mut checks, query);
        assert_eq!(list.selected, expected.len());
        assert_eq!(checks.iter().enumerate().filter_map(|(i, c)| c.checked.then_some(i)).collect::<Vec<_>>(), expected);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn pending_choices_are_discarded_when_workbook_changes() {
    let mut s = gridcraft_engine::Session::new();
    s.new_workbook();
    s.execute("range.setValues", json!({"range":"A1","values":[["Header"],["X"]]})).unwrap();
    s.execute("data.filter", json!({"range":"A1:A5001"})).unwrap();
    let mut cache = FilterCache::default();
    assert!(cache.get(&s.active().unwrap().wb, 0, 0, crate::i18n::Language::En).is_none());
    let flag = cache.preparing.as_ref().unwrap().cancel.clone();
    s.execute("range.setValues", json!({"range":"A2","values":[["Y"]]})).unwrap();
    let _ = cache.get(&s.active().unwrap().wb, 0, 0, crate::i18n::Language::En);
    assert!(flag.load(std::sync::atomic::Ordering::Relaxed));
}

#[test]
fn date_tree_preserves_checked_identities_and_counts_after_search() {
    let mut checks = [(2025, 2, 1), (2024, 1, 1), (2024, 1, 2)].map(|date| FilterChoice {
        label: format!("{}-{}-{}", date.0, date.1, date.2),
        date: Some(date),
        count: 2,
        identity: None,
        value: None,
        checked: date.2 == 1,
    });
    let mut list = FilterList { initial: checks.iter().map(|c| c.checked).collect(), ..Default::default() };
    list.search(&mut checks, "");
    assert!(matches!(list.visible.first(), Some(Entry::Group((2024, 0, 0), _, 4, 1))));
    list.expanded.extend([(2024, 0, 0), (2024, 1, 0)]);
    list.rebuild_tree(&checks);
    assert!(matches!(list.visible.get(2), Some(Entry::Value(1))));
    list.search(&mut checks, "2025*");
    assert_eq!(list.rows, vec![0]);
    list.search(&mut checks, "");
    assert!(checks[1].checked && !checks[2].checked);
}

/// Draws the filter-header popup: sort, search/select-all, apply/clear, a lazily installed table autofilter, new-open search focus and dismissal.
pub(super) fn filter_menu(app: &mut SheetApp, ui: &mut egui::Ui, geo: &Geo, was_open: bool) {
    let Some((col, row, at)) = app.grid.filter_menu else {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(doc) = app.session.active() {
            let sheet = doc.wb.active_sheet();
            let cache = &mut app.grid.filter_cache;
            if !cache.snapshot.ptr_eq(&std::sync::Arc::downgrade(&doc.wb)) || cache.warmed != Some((doc.uid, sheet)) {
                cache.cancel();
            }
            // Avoid speculative million-row scans and contention with opening recalculation.
            if cache.warmed != Some((doc.uid, sheet))
                && !doc.wb.opening_recalc
                && let Some(af) = doc.wb.sheet(sheet).and_then(|s| s.autofilter.as_ref())
                && (4097..=100001).contains(&af.range.height())
            {
                let col = doc.selection.active.col.clamp(af.range.start.col, af.range.end.col);
                cache.warmed = Some((doc.uid, sheet));
                let _ = cache.get(&doc.wb, sheet, col, crate::i18n::current(ui.ctx()));
            }
        }
        return;
    };
    let Some(d) = app.session.active() else { return };
    let si = d.wb.active_sheet();
    let Some(sh) = d.wb.sheet(si) else { return };
    let _ = geo;
    // Tables get an autofilter on demand.
    let table_range = filter_table_range(sh, col, row);
    if sh.autofilter.is_none()
        && let Some(r) = table_range
    {
        if let Err(error) = app.session.run("data.filter", json!({"range": r.a1(), "ensureTable": true})) {
            app.grid.filter_menu = None;
            app.alert(error.to_string());
            return;
        }
    }
    let Some(doc) = app.session.active() else { return };
    let revision = doc.revision;
    let wb = doc.wb.clone();
    let Some(sh) = wb.sheet(si) else { return };
    let mut pending_filter = None;
    // Enter is the menu's OK, as in Excel: taken before the search box (which would only drop its
    // focus) and the value checkboxes (which would toggle) see it. A focused button keeps it as its click.
    let focused = ui.ctx().memory(|m| m.focused());
    let in_field = focused.is_some() && focused == app.grid.filter_list.input_focus;
    let on_button = focused.is_some_and(|f| app.grid.filter_buttons.contains(&f));
    let mut enter =
        (in_field || (!on_button && !app.grid.filter_list.conditions)) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    let mut close = false;
    let area = egui::Area::new(egui::Id::unique("filter_menu")).fixed_pos(at + vec2(-180.0, 10.0)).order(egui::Order::Foreground);
    let response = area.show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_width(230.0);
            let lang = crate::i18n::current(ui.ctx());
            let tr = |key: &'static str| lang.tr(key);
            let ascending = ui.button(lang.tr("↑  Sort Ascending"));
            if ascending.clicked() {
                let _ = app.run("data.sortAscending", json!({"column": col_to_letters(col)}));
                close = true;
            }
            let descending = ui.button(lang.tr("↓  Sort Descending"));
            if descending.clicked() {
                let _ = app.run("data.sortDescending", json!({"column": col_to_letters(col)}));
                close = true;
            }
            ui.separator();
            let mut list = std::mem::take(&mut app.grid.filter_list);
            if list.rules.is_empty() {
                use gridcraft_engine::model::FilterCriterion;
                let current = sh
                    .autofilter
                    .as_ref()
                    .and_then(|af| af.criteria.iter().find(|(offset, _)| af.range.start.col.checked_add(*offset) == Some(col)).map(|(_, c)| c));
                match current {
                    Some(FilterCriterion::Custom { a, b, and }) => {
                        list.rules.extend(std::iter::once(a).chain(b.iter()).cloned());
                        list.any = !and;
                    }
                    Some(FilterCriterion::Conditions { rules, and }) => {
                        list.rules.clone_from(rules);
                        list.any = !and;
                    }
                    _ => {}
                }
                list.conditions = !list.rules.is_empty();
                while list.rules.len() < 2 {
                    list.rules.push(("=".into(), String::new()));
                }
            }
            ui.horizontal(|ui| {
                ui.selectable_value(&mut list.conditions, false, lang.tr("Values"));
                ui.selectable_value(&mut list.conditions, true, lang.tr("Conditions"));
            });
            if list.conditions {
                list.pending_enter = false;
                app.grid.filter_cache.cancel();
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut list.any, false, lang.tr("AND (all)"));
                    ui.selectable_value(&mut list.any, true, lang.tr("OR (any)"));
                });
                ui.small(lang.tr("Example: *text* matches part of a value"));
                let mut remove = None;
                let focus = std::mem::take(&mut list.focus_last).then(|| list.rules.len() - 1);
                let height = (ui.ctx().content_rect().height() - 280.).clamp(90., 280.);
                egui::ScrollArea::vertical().id_salt("condition_rows").max_height(height).show(ui, |ui| {
                    for (i, (op, value)) in list.rules.iter_mut().enumerate() {
                        ui.push_id(i, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.;
                                for (code, label) in [("=", "="), ("<>", "≠"), (">", ">"), (">=", "≥"), ("<", "<"), ("<=", "≤")] {
                                    if ui.selectable_label(op == code, label).clicked() {
                                        *op = code.into();
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                let label = format!("{} {}", lang.tr("Condition value"), i + 1);
                                let field = ui
                                    .add(egui::TextEdit::singleline(value).hint_text(label.as_str()).desired_width(ui.available_width() - 44.))
                                    .accessible_name(label);
                                if field.has_focus() {
                                    list.input_focus = Some(field.id);
                                }
                                enter |= field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if focus == Some(i) {
                                    field.request_focus();
                                    field.scroll_to_me(None);
                                }
                                if ui.button("×").accessible_name(lang.tr("Remove condition")).on_hover_text(lang.tr("Remove condition")).clicked() {
                                    remove = Some(i);
                                }
                            });
                        });
                    }
                });
                if let Some(i) = remove {
                    list.rules.remove(i);
                    if list.rules.is_empty() {
                        list.rules.push(("=".into(), String::new()));
                    }
                }
                if ui.button(lang.tr("+ Add condition")).clicked() {
                    list.rules.push(("=".into(), String::new()));
                    list.focus_last = true;
                }
                ui.separator();
                ui.horizontal(|ui| {
                    let clear = ui.button(lang.tr("Clear Filter"));
                    let valid = list.rules.iter().any(|(_, v)| !v.trim().is_empty());
                    let apply = ui.add_enabled(valid, egui::Button::new(lang.tr("Apply")));
                    app.grid.filter_buttons = vec![ascending.id, descending.id, clear.id, apply.id];
                    if clear.clicked() {
                        pending_filter = Some(json!({"column": col_to_letters(col), "clear":true}));
                        close = true;
                    } else if valid && (apply.clicked() || enter) {
                        let conditions: Vec<_> =
                            list.rules.iter().filter(|(_, v)| !v.trim().is_empty()).map(|(op, v)| json!({"op":op,"value":v})).collect();
                        pending_filter = Some(json!({"column":col_to_letters(col),"conditions":conditions,"and":!list.any}));
                        close = true;
                    }
                });
                app.grid.filter_list = list;
                return;
            }
            // A search narrows the list; Select All and Apply then only cover the matches.
            let mut search = app.grid.filter_search.clone();
            let field = ui.add(egui::TextEdit::singleline(&mut search).hint_text(lang.tr("Search")).desired_width(f32::INFINITY));
            list.input_focus = Some(field.id);
            enter |= field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if !was_open {
                field.request_focus();
            }
            let fresh = app.grid.filter_checks.is_none();
            let mut checks = if let Some(checks) = app.grid.filter_checks.take() {
                checks
            } else {
                if field.changed() || !list.snapshot.ptr_eq(&std::sync::Arc::downgrade(&wb)) {
                    list.pending_enter = false;
                }
                list.snapshot = std::sync::Arc::downgrade(&wb);
                let Some((choices, full)) = app.grid.filter_cache.get(&wb, si, col, lang) else {
                    list.pending_enter |= enter;
                    app.grid.filter_search = search;
                    app.grid.filter_list = list;
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(lang.tr("Preparing worksheet data…"));
                    });
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
                    return;
                };
                enter |= std::mem::take(&mut list.pending_enter);
                list.full = full;
                list.initial = choices.iter().map(|c| c.checked).collect();
                list.revision = revision;
                choices
            };
            let needle = search.trim().to_lowercase();
            let changed = fresh || search != app.grid.filter_search;
            if changed {
                list.search(&mut checks, &needle);
                if needle.is_empty() {
                    app.grid.filter_add = false;
                }
                app.grid.filter_search = search;
            }
            let can_add = !needle.is_empty()
                && sh
                    .autofilter
                    .as_ref()
                    .is_some_and(|af| af.criteria.iter().any(|(offset, _)| af.range.start.col.checked_add(*offset) == Some(col)));
            if can_add {
                ui.checkbox(&mut app.grid.filter_add, crate::i18n::current(ui.ctx()).tr("Add current selection to filter"));
            }
            let mut all = list.selected == list.rows.len();
            let label = if needle.is_empty() { "(Select All)" } else { "(Select All Search Results)" };
            if ui.checkbox(&mut all, lang.tr(label)).changed() {
                for &i in &list.rows {
                    if let Some(choice) = checks.get_mut(i) {
                        choice.checked = all;
                    }
                }
                list.selected = if all { list.rows.len() } else { 0 };
                list.refresh_groups(&checks);
            }
            if list.rows.is_empty() && !needle.is_empty() {
                ui.label(lang.tr("No matching values"));
            }
            list.show(ui, &mut checks, changed);
            ui.separator();
            ui.horizontal(|ui| {
                let clear = ui.button(crate::i18n::current(ui.ctx()).tr("Clear Filter"));
                if clear.clicked() {
                    pending_filter = Some(json!({"column": col_to_letters(col), "clear": true}));
                    close = true;
                }
                // Nothing checked would hide every row, so Enter (unlike a click on Apply) does nothing then.
                let apply = ui.button(lang.tr("Apply"));
                app.grid.filter_buttons = vec![ascending.id, descending.id, clear.id, apply.id];
                if apply.clicked() || (enter && list.selected > 0) {
                    let add = can_add && app.grid.filter_add;
                    // Without other criteria, the popup already contains the whole column.
                    // Reuse its identities instead of formatting and sorting every row again.
                    let unchanged = revision == list.revision && list.snapshot.ptr_eq(&std::sync::Arc::downgrade(&wb));
                    let complete = unchanged && list.full.is_none();
                    if complete {
                        if add {
                            for (choice, &initial) in checks.iter_mut().zip(&list.initial) {
                                choice.checked |= initial;
                            }
                        }
                    } else {
                        if add {
                            checks.retain(|c| c.checked);
                        }
                        checks = if unchanged && let Some(full) = list.full.take() {
                            gridcraft_engine::cmd::data::merge_filter_choices(full, &checks)
                        } else {
                            gridcraft_engine::cmd::data::filter_choices_selection_localized(&wb, si, col, &checks, tr)
                        };
                        if !add && !needle.is_empty() {
                            for c in &mut checks {
                                c.checked &= filter_search_matches(&c.label, &needle);
                            }
                        }
                    }
                    let active_checks: Vec<_> = checks.iter().map(|c| (c, c.checked)).collect();
                    pending_filter = Some(gridcraft_engine::cmd::data::filter_choices_params(&col_to_letters(col), &active_checks));
                    close = true;
                }
            });
            app.grid.filter_checks = Some(checks);
            app.grid.filter_list = list;
        });
    });
    if close || popup_dismissed(&response.response, was_open) {
        app.grid.filter_cache.cancel();
        app.grid.filter_checks = None;
        app.grid.filter_list = Default::default();
        app.grid.filter_search.clear();
        app.grid.filter_add = false;
        app.grid.filter_buttons.clear();
        app.grid.filter_menu = None;
    }
    drop(wb);
    if let Some(params) = pending_filter {
        app.run_or_alert("data.filterBy", params);
    }
}

fn context_action(ui: &mut egui::Ui, id: &str, label: &str, width: f32) -> egui::Response {
    use crate::icons::{Icon, button_icon};
    let icon = match id {
        "edit.cut" => Icon::Cut,
        "edit.copy" => Icon::Copy,
        "edit.copyMarkdown" => Icon::Table,
        "edit.paste" => Icon::Paste,
        "ui:pasteSpecial" => Icon::Brush,
        "ui:pasteData" => Icon::TextColumns,
        "ui:insertPaste" | "home.insertCopiedCells" => Icon::Duplicates,
        "ui:insertCells" => Icon::Insert,
        "ui:deleteCells" => Icon::Delete,
        "edit.clearContents" | "edit.clearHyperlinks" => Icon::Eraser,
        "ui:filterValue" => Icon::Filter,
        "data.sortAscending" => Icon::SortAsc,
        "data.sortDescending" => Icon::SortDesc,
        "pivot.showDetails" => Icon::PivotTable,
        "ui:newComment" => Icon::Comment,
        "ui:newNote" => Icon::Note,
        "ui:formatCells" => Icon::Format,
        "ui:pickList" => Icon::SheetList,
        "ui:defineName" => Icon::Name,
        "ui:insertLink" | "ui:openLink" => Icon::Link,
        "home.insertRows" | "home.deleteRows" => Icon::EditRow { insert: id == "home.insertRows" },
        "home.insertColumns" | "home.deleteColumns" => Icon::EditColumn { insert: id == "home.insertColumns" },
        "ui:rowHeight" | "home.autofitRowHeight" => Icon::RowHeight { auto: id == "home.autofitRowHeight" },
        "ui:columnWidth" | "home.autofitColumnWidth" => Icon::ColumnWidth { auto: id == "home.autofitColumnWidth" },
        "home.hideRows" | "home.unhideRows" => Icon::RowVisibility { show: id == "home.unhideRows" },
        "home.hideColumns" | "home.unhideColumns" => Icon::ColumnVisibility { show: id == "home.unhideColumns" },
        "data.group" => Icon::Group,
        _ => Icon::Gridlines,
    };
    let side = 16.;
    ui.add(egui::Button::new((button_icon(icon, side), label)).frame_when_inactive(false).min_size(vec2(width, side + 4.))).accessible_name(label)
}

/// Draws and dispatches the cell context menu, including Show Details when offered, clipboard and insert/format actions; closes on Esc or an outside press.
pub(super) fn context_menu(app: &mut SheetApp, ui: &mut egui::Ui) {
    let Some(at) = app.grid.context_menu else { return };
    let mut close = false;
    let resp = egui::Area::new(egui::Id::unique("cell_context")).fixed_pos(at).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_min_width(190.0);
            ui.spacing_mut().item_spacing.y = 1.;
            ui.spacing_mut().interact_size.y = 21.;
            let insert_copied = insert_copied_item(app);
            // On a cell with a link Excel offers to edit, open or remove it (#2120).
            let link =
                app.session.active().and_then(|d| d.wb.active().and_then(|sh| sh.hyperlinks.get(&d.selection.active)).map(|l| l.target.clone()));
            let mut items: Vec<(&str, &str)> = vec![
                ("Cut", "edit.cut"),
                ("Copy", "edit.copy"),
                ("Copy as Markdown Table", "edit.copyMarkdown"),
                ("Paste", "edit.paste"),
                ("Paste Special…", "ui:pasteSpecial"),
                ("Paste Data…", "ui:pasteData"),
                ("-", ""),
                ("Insert…", "ui:insertCells"),
                ("Delete…", "ui:deleteCells"),
                ("Clear Contents", "edit.clearContents"),
                ("-", ""),
                ("Filter by Selected Cell's Value", "ui:filterValue"),
                ("Sort A to Z", "data.sortAscending"),
                ("Sort Z to A", "data.sortDescending"),
                ("-", ""),
                ("New Comment", "ui:newComment"),
                ("New Note", "ui:newNote"),
                ("-", ""),
                ("Format Cells…", "ui:formatCells"),
                ("Pick From Drop-down List…", "ui:pickList"),
                ("Define Name…", "ui:defineName"),
                ("Link…", "ui:insertLink"),
            ];
            if let Some(item) = insert_copied
                && let Some(i) = items.iter().position(|(_, id)| *id == "ui:insertCells")
            {
                items.insert(i + 1, item);
            }
            if link.is_some()
                && let Some(i) = items.iter().position(|(_, id)| *id == "ui:insertLink")
            {
                items.splice(
                    i..=i,
                    [("Edit Hyperlink…", "ui:insertLink"), ("Open Hyperlink", "ui:openLink"), ("Remove Hyperlink", "edit.clearHyperlinks")],
                );
            }
            if show_details_offered(app)
                && let Some(i) = items.iter().position(|(_, id)| *id == "data.sortDescending")
            {
                items.insert(i + 1, ("-", ""));
                items.insert(i + 2, ("Show Details", "pivot.showDetails"));
            }
            let lang = crate::i18n::current(ui.ctx());
            for (label, id) in items {
                if label == "-" {
                    ui.separator();
                    continue;
                }
                if context_action(ui, id, lang.tr(label), 190.0).clicked() {
                    close = true;
                    match id {
                        "ui:pasteSpecial" => app.open_dialog("pasteSpecial", json!({})),
                        "ui:pasteData" => {
                            // Where Paste pastes: the selection's top-left cell.
                            let at = app.session.active().map(|d| d.selection.current().start.a1());
                            app.open_dialog("fromClipboard", json!({"at": at}));
                        }
                        "ui:insertPaste" => app.open_dialog("insertPaste", json!({})),
                        "ui:insertCells" => app.open_dialog("insertCells", json!({})),
                        "ui:deleteCells" => app.open_dialog("deleteCells", json!({})),
                        "ui:formatCells" => app.open_dialog("formatCells", json!({})),
                        "ui:newComment" => app.open_dialog("comment", json!({"threaded": true})),
                        "ui:newNote" => app.open_dialog("comment", json!({"threaded": false})),
                        "ui:defineName" => app.open_dialog("defineName", json!({})),
                        "ui:insertLink" => app.open_dialog("insertLink", json!({})),
                        "ui:openLink" => {
                            if let Some(target) = &link {
                                super::interact::follow_link(app, target);
                            }
                        }
                        "ui:pickList" => app.open_dialog("pickList", json!({})),
                        "ui:filterValue" => {
                            if let Some(d) = app.session.active() {
                                let a = d.selection.active;
                                let col = col_to_letters(a.col);
                                let params =
                                    d.wb.active()
                                        .map(|sh| gridcraft_engine::cmd::data::filter_by_cell_params(&d.wb, sh, a, &col))
                                        .unwrap_or_else(|| json!({"column": col, "values": [], "blanks": true}));
                                let has = d.wb.active().is_some_and(|sh| sh.autofilter.is_some());
                                if !has {
                                    let _ = app.run("data.filter", json!({}));
                                }
                                app.run_or_alert("data.filterBy", params);
                            }
                        }
                        "edit.copy" | "edit.cut" | "edit.copyMarkdown" => {
                            app.copy_to_clipboard(ui.ctx(), id);
                        }
                        "edit.paste" => app.paste_from_clipboard(),
                        other => app.run_or_alert(other, json!({})),
                    }
                }
            }
        });
    });
    // A quick right-click presses and releases in one frame, and the menu's corner snaps to the
    // nearest physical pixel, which can put the pointer just outside it: that press opened the
    // menu, so it doesn't count as a click elsewhere.
    let opened_now = app.grid.context_menu_frame == ui.ctx().cumulative_frame_nr();
    if close
        || crate::framework::escape_pressed(ui.ctx())
        || (!opened_now
            && ui.input(|i| i.pointer.any_pressed())
            && !resp.response.contains_pointer()
            && !resp.response.hovered()
            && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| !resp.response.rect.contains(p)))
    {
        app.grid.context_menu = None;
    }
}

/// Whether the cell menu offers Show Details (Excel's right-click › Show Details): the active cell
/// is a value, subtotal or grand total cell of a PivotTable, or a cell of a report that is out of
/// date, where running the command says so. Labels and headers of a current report don't offer it,
/// and no cell does while the PivotTable's Enable show details option is off.
fn show_details_offered(app: &mut SheetApp) -> bool {
    let Some(d) = app.session.active() else { return false };
    let (si, at) = (d.wb.active_sheet(), d.selection.active);
    let Some((pi, pt)) = d.wb.active().and_then(|sh| sh.pivots.iter().enumerate().find(|(_, pt)| pt.last_range.is_some_and(|r| r.contains(at))))
    else {
        return false;
    };
    if !pt.enable_show_details {
        return false;
    }
    let origin = pt.last_range.map(|r| r.start).unwrap_or_default();
    let cell = (at.row.saturating_sub(origin.row), at.col.saturating_sub(origin.col));
    let key = (d.uid, d.revision, si, pi);
    if let Some((k, cells)) = &app.grid.show_details_cells
        && *k == key
    {
        return cells.as_ref().is_none_or(|c| c.contains(&cell));
    }
    let cells = gridcraft_engine::pivot::detail_cells(&d.wb, pt, si).ok();
    let on = cells.as_ref().is_none_or(|c| c.contains(&cell));
    app.grid.show_details_cells = Some((key, cells));
    on
}

/// The ways to fill a dragged range, as the fill menu and the Auto Fill Options button list them.
const FILL_MODES: [(&str, &str); 4] =
    [("Copy Cells", "copy"), ("Fill Series", "extend"), ("Fill Formatting Only", "formats"), ("Fill Without Formatting", "values")];

/// The ways to fill from a date, which both menus add after [`FILL_MODES`] when the source starts
/// with one.
const DATE_FILL_MODES: [(&str, &str); 4] = [("Fill Days", "days"), ("Fill Weekdays", "weekdays"), ("Fill Months", "months"), ("Fill Years", "years")];

/// The fill modes the menus list for a fill from `src` on the active sheet.
fn fill_modes(app: &SheetApp, src: RangeRef) -> Vec<(&'static str, &'static str)> {
    let dates = app.session.active().is_some_and(|d| gridcraft_engine::fill::starts_with_date(&d.wb, d.wb.active_sheet(), src));
    FILL_MODES.into_iter().chain(DATE_FILL_MODES.into_iter().filter(|_| dates)).collect()
}

/// Linear Trend and Growth Trend, which the right-drag fill menu adds after the other fill modes
/// when they apply to a fill from `src` to `target` on the active sheet.
fn trend_fill_modes(app: &mut SheetApp, src: RangeRef, target: RangeRef) -> Vec<(&'static str, &'static str)> {
    let Some(d) = app.session.active() else { return Vec::new() };
    let key = (d.uid, d.revision, d.wb.active_sheet(), src, target);
    if let Some((k, modes)) = &app.grid.fill_menu_trends
        && *k == key
    {
        return modes.clone();
    }
    let (linear, growth) = gridcraft_engine::fill::trends_that_apply(&d.wb, d.wb.active_sheet(), src, target);
    let modes: Vec<(&'static str, &'static str)> = [("Linear Trend", "linearTrend", linear), ("Growth Trend", "growthTrend", growth)]
        .into_iter()
        .filter(|(_, _, applies)| *applies)
        .map(|(label, mode, _)| (label, mode))
        .collect();
    app.grid.fill_menu_trends = Some((key, modes.clone()));
    modes
}

/// Remembers the fill just made so the Auto Fill Options button can offer the other ways.
pub(super) fn set_fill_tag(app: &mut SheetApp, src: RangeRef, target: RangeRef) {
    app.grid.fill_tag =
        app.session.active().map(|d| FillTag { src, target, uid: d.uid, sheet: d.wb.active_sheet(), revision: d.revision, undo_len: d.undo.len() });
}

/// The Auto Fill Options button below the bottom-right corner of cells a left-drag of the fill
/// handle just filled. Its menu redoes that fill as Copy Cells, Fill Series, Fill Formatting Only
/// or Fill Without Formatting, and from a date also as Fill Days, Fill Weekdays, Fill Months or
/// Fill Years: it undoes the drag's fill, then runs `edit.autoFill` in that mode.
/// The button goes away as soon as anything else changes the workbook or the selection moves.
pub(super) fn fill_options_tag(app: &mut SheetApp, ui: &mut egui::Ui, geo: &Geo, sh: &Sheet) {
    let Some(tag) = app.grid.fill_tag.clone() else { return };
    let current = app.session.active().is_some_and(|d| {
        d.uid == tag.uid
            && d.wb.active_sheet() == tag.sheet
            && d.revision == tag.revision
            && d.undo.len() == tag.undo_len
            && d.selection.ranges.len() == 1
            && d.selection.ranges.first().is_some_and(|r| *r == tag.target)
    });
    if !current {
        app.grid.fill_tag = None;
        return;
    }
    if app.editor.is_some() || app.dialog.is_some() || app.grid.drag != Drag::None {
        return;
    }
    let size = vec2(18.0, 18.0);
    let corner = geo.range_rect(sh, tag.target).right_bottom();
    let button = geo.mirror_rect(Rect::from_min_size(corner + vec2(2.0, 2.0), size));
    // `button` is in screen space, so compare it with the mirrored cells area.
    if !geo.mirror_rect(geo.cells).contains_rect(button) {
        return;
    }
    let lang = crate::i18n::current(ui.ctx());
    let resp = ui.interact(button, egui::Id::unique("gridcraft.fill_options_tag"), Sense::click()).on_hover_text(lang.tr("Auto Fill Options"));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, lang.tr("Auto Fill Options")));
    let t = Tokens::get(ui.ctx());
    let p = ui.painter();
    p.rect_filled(button, 3.0, if resp.hovered() { t.hover } else { t.window });
    p.rect_stroke(button, 3.0, Stroke::new(1.0, t.separator), egui::StrokeKind::Inside);
    // Two small cells and a drop-down arrow.
    let c = button.center();
    p.rect_stroke(Rect::from_min_size(pos2(c.x - 6.0, c.y - 6.0), vec2(6.0, 6.0)), 0.0, Stroke::new(1.0, t.text), egui::StrokeKind::Inside);
    p.rect_stroke(Rect::from_min_size(pos2(c.x - 3.0, c.y - 3.0), vec2(6.0, 6.0)), 0.0, Stroke::new(1.0, t.text), egui::StrokeKind::Inside);
    p.add(egui::Shape::convex_polygon(
        vec![pos2(c.x + 1.0, c.y + 5.0), pos2(c.x + 7.0, c.y + 5.0), pos2(c.x + 4.0, c.y + 8.0)],
        t.text,
        Stroke::NONE,
    ));
    let mut chosen = None;
    let modes = fill_modes(app, tag.src);
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(190.0);
        for (label, mode) in modes {
            if ui.add(egui::Button::new(lang.tr(label)).frame(false).min_size(vec2(180.0, 20.0))).clicked() {
                chosen = Some(mode);
                ui.close();
            }
        }
    });
    if let Some(mode) = chosen {
        if let Err(e) = app.run("edit.undo", json!({})) {
            app.grid.fill_tag = None;
            app.message = Some(("GridCraft".into(), crate::clean_error(&e)));
            return;
        }
        match app.run("edit.autoFill", json!({"source": tag.src.a1(), "target": tag.target.a1(), "mode": mode})) {
            Ok(_) => set_fill_tag(app, tag.src, tag.target),
            Err(e) => {
                app.grid.fill_tag = None;
                app.message = Some(("GridCraft".into(), crate::clean_error(&e)));
            }
        }
    }
}

/// The menu a right-drag of the fill handle opens on release, as in Excel.
pub(super) fn fill_menu(app: &mut SheetApp, ui: &mut egui::Ui, was_open: bool) {
    let Some((src, target, at)) = app.grid.fill_menu else { return };
    let mut close = false;
    let mut items = fill_modes(app, src);
    items.extend(trend_fill_modes(app, src, target));
    items.extend([("-", ""), ("Series…", "ui:series")]);
    let response = egui::Area::new(egui::Id::unique("fill_menu")).fixed_pos(at).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_min_width(190.0);
            let lang = crate::i18n::current(ui.ctx());
            for (label, mode) in items {
                if label == "-" {
                    ui.separator();
                    continue;
                }
                if ui.add(egui::Button::new(lang.tr(label)).frame(false).min_size(vec2(180.0, 20.0))).clicked() {
                    close = true;
                    if mode == "ui:series" {
                        let _ = app.session.run("selection.set", json!({"range": target.union(&src).a1(), "active": src.start.a1()}));
                        let direction = if target.width() != src.width() { "rows" } else { "columns" };
                        app.open_dialog("series", json!({"direction": direction}));
                    } else if let Err(e) = app.run("edit.autoFill", json!({"source": src.a1(), "target": target.a1(), "mode": mode})) {
                        app.message = Some(("GridCraft".into(), crate::clean_error(&e)));
                    }
                }
            }
        });
    });
    if close || popup_dismissed(&response.response, was_open) {
        app.grid.fill_menu = None;
    }
}

/// The right-click menu of a chart, picture, shape, slicer or form control (Edit Text and Assign
/// Action for a button, and Format Control, before Delete).
pub(super) fn object_menu(app: &mut SheetApp, ui: &mut egui::Ui) {
    let Some((at, kind, id)) = app.grid.object_menu else { return };
    let mut close = false;
    let resp = egui::Area::new(egui::Id::unique("object_context")).fixed_pos(at).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_min_width(200.0);
            let mut items = vec![];
            if kind == "control" {
                if crate::control_ui::is_button(app, id) {
                    items.extend([("Edit Text", "ui:editText"), ("Assign Action…", "ui:assignAction")]);
                }
                items.extend([("Format Control…", "ui:formatControl"), ("-", "")]);
            }
            items.push(("Delete", "object.delete"));
            if kind == "chart" {
                items.extend([("-", ""), ("Select Data…", "ui:selectData"), ("Format Chart Area…", "ui:formatChart")]);
            }
            let lang = crate::i18n::current(ui.ctx());
            for (label, action) in items {
                if label == "-" {
                    ui.separator();
                    continue;
                }
                if ui.add(egui::Button::new(lang.tr(label)).frame(false).min_size(vec2(190.0, 20.0))).clicked() {
                    close = true;
                    match action {
                        "ui:selectData" => app.open_dialog("selectData", json!({"chart": id})),
                        "ui:formatChart" => app.grid.pane = Some("formatChart".into()),
                        "ui:editText" => app.open_dialog("formatControl", json!({"id": id, "textOnly": true})),
                        "ui:assignAction" => app.open_dialog("assignAction", json!({"id": id})),
                        "ui:formatControl" => app.open_dialog("formatControl", json!({"id": id})),
                        _ => {
                            app.run_or_alert("object.delete", json!({"kind": kind, "id": id}));
                            app.selected_object = None;
                        }
                    }
                }
            }
        });
    });
    if close
        || crate::framework::escape_pressed(ui.ctx())
        || (ui.input(|i| i.pointer.any_pressed())
            && !resp.response.contains_pointer()
            && !resp.response.hovered()
            && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| !resp.response.rect.contains(p)))
    {
        app.grid.object_menu = None;
    }
}

/// The warning button beside an active cell holding a number stored as text, as in Excel: its
/// menu names the problem and offers Convert to Number for the selection (#1994).
pub(super) fn error_check_tag(app: &mut SheetApp, ui: &mut egui::Ui, geo: &Geo, sh: &Sheet) {
    if app.editor.is_some() || app.dialog.is_some() || sh.show_formulas || app.grid.drag != Drag::None {
        return;
    }
    let Some(active) = app.session.active().map(|d| d.selection.active) else { return };
    if sh.cell(active).and_then(gridcraft_engine::cmd::formulas::number_stored_as_text).is_none() {
        return;
    }
    let cell = geo.cell_rect(sh, active);
    let size = vec2(18.0, 18.0);
    // Left of the cell, or right of it when that would cover the row headings.
    let left = if cell.left() - size.x - 2.0 >= geo.cells.left() { cell.left() - size.x - 2.0 } else { cell.right() + 2.0 };
    let tag = geo.mirror_rect(Rect::from_min_size(pos2(left, cell.top()), size));
    if !geo.cells.intersects(tag) {
        return;
    }
    let lang = crate::i18n::current(ui.ctx());
    let resp = ui.interact(tag, egui::Id::unique("gridcraft.error_check_tag"), Sense::click()).on_hover_text(lang.tr("Number Stored as Text"));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, lang.tr("Error checking options")));
    let t = Tokens::get(ui.ctx());
    let p = ui.painter();
    p.rect_filled(tag, 3.0, if resp.hovered() { t.hover } else { t.window });
    p.rect_stroke(tag, 3.0, Stroke::new(1.0, t.separator), egui::StrokeKind::Inside);
    // A warning sign: an amber diamond with an exclamation mark.
    let c = tag.center();
    let r = 6.0;
    p.add(egui::Shape::convex_polygon(
        vec![pos2(c.x, c.y - r), pos2(c.x + r, c.y), pos2(c.x, c.y + r), pos2(c.x - r, c.y)],
        t.warning_fill,
        Stroke::NONE,
    ));
    p.text(c, egui::Align2::CENTER_CENTER, "!", egui::FontId::proportional(10.0), t.warning_ink);
    egui::Popup::menu(&resp).show(|ui| {
        ui.label(egui::RichText::new(lang.tr("Number Stored as Text")).strong());
        ui.separator();
        if ui.button(lang.tr("Convert to Number")).clicked() {
            app.run_or_alert("formulas.convertToNumber", json!({}));
            ui.close();
        }
    });
}

/// Draws row/column header context menus with insert/delete, format, size, hide/unhide and group actions, plus Insert Copied Cells when available.
pub(super) fn header_menu(app: &mut SheetApp, ui: &mut egui::Ui, was_open: bool) {
    let Some((at, rows)) = app.grid.header_menu else { return };
    let mut close = false;
    let response = egui::Area::new(egui::Id::unique("header_menu")).fixed_pos(at).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_min_width(190.0);
            ui.spacing_mut().item_spacing.y = 1.;
            ui.spacing_mut().interact_size.y = 21.;
            let insert_copied = insert_copied_item(app);
            let mut items: Vec<(&str, &str)> = if rows {
                vec![
                    ("Cut", "edit.cut"),
                    ("Copy", "edit.copy"),
                    ("Paste", "edit.paste"),
                    ("Paste Special…", "ui:pasteSpecial"),
                    ("-", ""),
                    ("Header Menu|Insert", "home.insertRows"),
                    ("Delete", "home.deleteRows"),
                    ("Clear Contents", "edit.clearContents"),
                    ("-", ""),
                    ("Format Cells…", "ui:formatCells"),
                    ("Row Height…", "ui:rowHeight"),
                    ("AutoFit Row Height", "home.autofitRowHeight"),
                    ("Hide", "home.hideRows"),
                    ("Unhide", "home.unhideRows"),
                    ("Group", "data.group"),
                ]
            } else {
                vec![
                    ("Cut", "edit.cut"),
                    ("Copy", "edit.copy"),
                    ("Paste", "edit.paste"),
                    ("Paste Special…", "ui:pasteSpecial"),
                    ("-", ""),
                    ("Header Menu|Insert", "home.insertColumns"),
                    ("Delete", "home.deleteColumns"),
                    ("Clear Contents", "edit.clearContents"),
                    ("-", ""),
                    ("Format Cells…", "ui:formatCells"),
                    ("Column Width…", "ui:columnWidth"),
                    ("AutoFit Column Width", "home.autofitColumnWidth"),
                    ("Hide", "home.hideColumns"),
                    ("Unhide", "home.unhideColumns"),
                    ("Sort A to Z", "data.sortAscending"),
                    ("Group", "data.group"),
                ]
            };
            if let Some(item) = insert_copied {
                items.insert(6, item);
            }
            let lang = crate::i18n::current(ui.ctx());
            for (label, id) in items {
                if label == "-" {
                    ui.separator();
                    continue;
                }
                if context_action(ui, id, lang.tr(label), 180.0).clicked() {
                    close = true;
                    match id {
                        "ui:pasteSpecial" => app.open_dialog("pasteSpecial", json!({})),
                        "ui:insertPaste" => app.open_dialog("insertPaste", json!({})),
                        "ui:rowHeight" => app.open_dialog("rowHeight", json!({})),
                        "ui:formatCells" => app.open_dialog("formatCells", json!({})),
                        "ui:columnWidth" => app.open_dialog("columnWidth", json!({})),
                        "edit.copy" | "edit.cut" => {
                            app.copy_to_clipboard(ui.ctx(), id);
                        }
                        "edit.paste" => app.paste_from_clipboard(),
                        other => app.run_or_alert(other, json!({})),
                    }
                }
            }
        });
    });
    if close || popup_dismissed(&response.response, was_open) {
        app.grid.header_menu = None;
    }
}

/// The context-menu entry for Insert Copied Cells / Insert Cut Cells, when the clipboard holds a
/// copy or cut of this app: whole rows or columns insert at once, a block asks which way to shift
/// (Insert Paste). A cut block can only be pasted, so it gets no entry.
fn insert_copied_item(app: &SheetApp) -> Option<(&'static str, &'static str)> {
    let clip = app.session.clipboard.as_ref()?;
    let lines = clip.selected.is_full_rows() != clip.selected.is_full_cols();
    let cut = clip.cut && app.session.active().is_some_and(|d| d.uid == clip.doc_uid);
    match (cut, lines) {
        (true, true) => Some(("Insert Cut Cells", "home.insertCopiedCells")),
        (true, false) => None,
        (false, true) => Some(("Insert Copied Cells", "home.insertCopiedCells")),
        (false, false) => Some(("Insert Copied Cells…", "ui:insertPaste")),
    }
}

pub(super) fn is_checkbox(sh: &Sheet, app: &SheetApp) -> bool {
    let Some(d) = app.session.active() else { return false };
    d.wb.styles.get(sh.style_id(d.selection.active)).num_fmt.as_str() == "checkbox"
}
