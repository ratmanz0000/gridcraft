//! Page Setup opens on the active sheet's saved margins, so OK without edits keeps them (issue #524).

use gridcraft_engine::Session;
use gridcraft_ui_egui::SheetApp;
use serde_json::{Value, json};

fn margins(app: &SheetApp) -> [f32; 6] {
    app.session.active().and_then(|d| d.wb.active()).map(|s| s.print.margins).unwrap_or_default()
}

/// Applies six custom page margins and asserts the engine stored them.
fn app_with_custom_margins() -> SheetApp {
    let mut session = Session::new();
    session.new_workbook();
    let mut app = crate::common::app(session);
    app.run("pageLayout.margins", json!({"left": 2.0, "right": 2.5, "top": 3.0, "bottom": 0.25, "header": 0.1, "footer": 0.2})).unwrap();
    assert_eq!(margins(&app), [2.0, 2.5, 3.0, 0.25, 0.1, 0.2]);
    app
}

#[test]
fn page_setup_accepts_decimal_comma_millimetres_without_rewriting_other_margins() {
    use egui_kittest::kittest::Queryable as _;

    let mut h = crate::common::harness_with(crate::common::builder().with_size(egui::vec2(1100., 800.)), app_with_custom_margins(), 4);
    h.state_mut().open_dialog("pageSetup", json!({}));
    h.run_steps(4);
    assert!(h.query_all_by_label("Left margin (mm):").next().is_some());
    h.input_mut().events.push(egui::Event::Text("12,7".into()));
    h.run_steps(2);
    h.get_by_label("   OK   ").click();
    h.run_steps(3);
    assert_eq!(margins(h.state()), [0.5, 2.5, 3.0, 0.25, 0.1, 0.2]);
}

#[test]
fn page_setup_ok_without_edits_keeps_custom_margins() {
    // A legacy Sheet tab hint must not change the saved margins either.
    for params in [json!({}), json!({"tab": "Sheet"})] {
        let mut app = app_with_custom_margins();
        app.open_dialog("pageSetup", params);
        let d = app.dialog.take().unwrap();
        let shown = json!({"left": 2.0, "right": 2.5, "top": 3.0, "bottom": 0.25, "header": 0.1, "footer": 0.2,
            "orientation": "portrait", "pageOrder": "downThenOver"});
        assert_eq!(Value::Object(d.values.clone()), shown);
        app.run(d.command.unwrap(), Value::Object(d.values)).unwrap();
        assert_eq!(margins(&app), [2.0, 2.5, 3.0, 0.25, 0.1, 0.2]);
    }
}

#[test]
fn page_setup_one_edited_field_keeps_the_other_margins() {
    let mut app = app_with_custom_margins();
    app.open_dialog("pageSetup", json!({}));
    let mut d = app.dialog.take().unwrap();
    d.values.insert("left".into(), json!(1.5));
    app.run(d.command.unwrap(), Value::Object(d.values)).unwrap();
    assert_eq!(margins(&app), [1.5, 2.5, 3.0, 0.25, 0.1, 0.2]);
}
