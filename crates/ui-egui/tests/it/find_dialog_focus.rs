//! Opening Find and Replace puts the cursor in "Find what", so the user can type at once.

use egui::{Event, Key, Modifiers};
use gridcraft_ui_egui::SheetApp;
use serde_json::json;

type Harness = egui_kittest::Harness<'static, SheetApp>;

/// Ctrl on Windows and Linux sets both `ctrl` and `command`.
const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

fn harness() -> Harness {
    crate::support::blank_harness(6)
}

fn type_after_shortcut(k: Key) -> Option<serde_json::Value> {
    let mut h = harness();
    h.input_mut().events.push(Event::Key { key: k, physical_key: Some(k), pressed: true, repeat: false, modifiers: CTRL });
    h.input_mut().events.push(Event::Key { key: k, physical_key: Some(k), pressed: false, repeat: false, modifiers: CTRL });
    h.run_steps(6);
    h.input_mut().events.push(Event::Text("abc".into()));
    h.run_steps(6);
    let d = h.state().dialog.as_ref().expect("find dialog is open");
    assert_eq!(d.name, "find");
    d.values.get("what").cloned()
}

#[test]
fn russian_find_matches_values_and_keeps_the_fields_aligned_when_switching_tabs() {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    let mut h = harness();
    h.state_mut().run("app.language.set", json!({"language":"ru"})).unwrap();
    h.state_mut().run("cell.set", json!({"cell":"B2","input":"=40+2"})).unwrap();
    h.state_mut().open_dialog("find", json!({}));
    h.run_steps(5);
    h.input_mut().events.push(Event::Text("42".into()));
    h.run_steps(3);
    h.get_by_label("Значения").click();
    h.run_steps(3);
    h.get_by_label("Найти все").click();
    h.run_steps(3);
    assert_eq!(h.state().dialog.as_ref().unwrap().result.as_ref().unwrap()["results"][0]["cell"], "B2");
    h.get_by_label("Замена").click();
    h.run_steps(4);
    let first = h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Что искать:").rect();
    let second = h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Заменить на:").rect();
    assert!((first.left() - second.left()).abs() < 1. && (first.right() - second.right()).abs() < 1.);
    assert!(h.state().dialog.as_ref().unwrap().result.is_none());
    h.get_by_label("Закрыть").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
}

#[test]
fn enter_and_shift_enter_navigate_without_losing_the_selected_range() {
    let mut h = harness();
    h.state_mut().run("range.setValues", json!({"range":"A1:A3","values":[["a"],["a"],["a"]]})).unwrap();
    h.state_mut().run("selection.set", json!({"range":"A1:A3"})).unwrap();
    h.state_mut().open_dialog("find", json!({}));
    h.run_steps(4);
    h.input_mut().events.push(Event::Text("a".into()));
    h.run_steps(2);
    for (modifiers, expected) in [(Modifiers::NONE, "A2"), (Modifiers::SHIFT, "A1"), (Modifiers::SHIFT, "A3")] {
        h.input_mut().events.push(Event::ModifiersChanged(modifiers));
        for pressed in [true, false] {
            h.input_mut().events.push(Event::Key { key: Key::Enter, physical_key: Some(Key::Enter), pressed, repeat: false, modifiers });
        }
        h.run_steps(3);
        let selection = &h.state().session.doc().unwrap().selection;
        assert_eq!(selection.active.a1(), expected);
        assert_eq!(selection.a1(), "A1:A3");
    }
}

#[test]
fn typing_right_after_ctrl_f_fills_find_what() {
    assert_eq!(type_after_shortcut(Key::F), Some(json!("abc")));
}

#[test]
fn typing_right_after_ctrl_h_fills_find_what() {
    assert_eq!(type_after_shortcut(Key::H), Some(json!("abc")));
}

/// With a range selected, Find All in the dialog lists only the matches inside it, as in Excel
/// (#3224); with one cell selected it searches the whole sheet.
#[test]
fn find_all_with_a_range_selected_searches_only_the_range() {
    use egui_kittest::kittest::Queryable;
    for (range, expected) in [("B1:B3", 2), ("C5", 4)] {
        let mut h = harness();
        let app = h.state_mut();
        app.session.execute("range.setValues", json!({"range": "A1:B3", "values": [["pear", "pear"], ["fig", "fig"], ["pear", "pear"]]})).unwrap();
        app.session.execute("selection.set", json!({"range": range})).unwrap();
        h.run_steps(2);
        h.input_mut().events.push(Event::Key { key: Key::F, physical_key: Some(Key::F), pressed: true, repeat: false, modifiers: CTRL });
        h.input_mut().events.push(Event::Key { key: Key::F, physical_key: Some(Key::F), pressed: false, repeat: false, modifiers: CTRL });
        h.run_steps(6);
        h.input_mut().events.push(Event::Text("pear".into()));
        h.run_steps(4);
        h.get_by_label("Find All").click();
        h.run_steps(4);
        let d = h.state().dialog.as_ref().expect("find dialog is open");
        let count = d.result.as_ref().map(|r| r["count"].clone());
        assert_eq!(count, Some(json!(expected)), "{range} selected");
    }
}
