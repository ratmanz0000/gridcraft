#[path = "../tests/common/mod.rs"]
mod common;
use common::Harness;
use egui::{Event, Key, Modifiers, Rect, os::OperatingSystem};
use egui_kittest::kittest::Queryable;
use gridcraft_engine::{Session, core::CellRef};
use gridcraft_ui_egui::grid::Geo;
use serde_json::json;
use std::time::{Duration, Instant};
fn press(h: &mut Harness, key: Key, modifiers: Modifiers) {
    let ev = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
    h.input_mut().events.extend([ev(true), ev(false)]);
    h.run_steps(2);
}

/// H, H opens the Fill Color palette.
fn open_fill_palette(h: &mut Harness) {
    for k in [Key::F10, Key::H, Key::H] {
        press(h, k, Modifiers::NONE);
    }
    h.run_steps(3);
}

fn type_hex(h: &mut Harness, hex: &str) {
    h.get_by_label("Hex").click();
    h.run_steps(2);
    press(h, Key::A, Modifiers::COMMAND);
    h.input_mut().events.push(Event::Text(hex.to_string()));
    h.run_steps(3);
}

fn cell_rect(h: &Harness, a1: &str) -> Rect {
    let app = h.state();
    let sheet = app.session.active().unwrap().wb.active().unwrap();
    Geo::new(sheet, app.grid.rect.unwrap(), app.view().scroll).cell_rect(sheet, CellRef::parse(a1).unwrap())
}

/// Where the outline was drawn in the last frame.
fn outline(h: &Harness) -> Rect {
    h.state().grid.glide.drawn()
}

fn gliding(h: &Harness) -> bool {
    h.state().grid.glide.is_gliding()
}

fn main() {
    let path = std::env::var("EXTREME_BOOK").unwrap();
    let mut s = Session::new();
    let arg = json!({"path": path});
    let start = Instant::now();
    s.open_interactive(arg.clone()).unwrap();
    while s.importing_workbook() {
        if s.poll_import().unwrap().is_some() {
            s.open_interactive(arg.clone()).unwrap();
            break;
        }
        assert!(start.elapsed().as_secs() < 180);
        std::thread::sleep(Duration::from_millis(1));
    }
    let ready = start.elapsed();
    while s.poll_open_recalc().unwrap() {
        assert!(start.elapsed().as_secs() < 300);
        std::thread::sleep(Duration::from_millis(1));
    }
    let settled = start.elapsed();
    let wb = &s.active().unwrap().wb;
    assert_eq!(wb.sheets.len(), 30);
    let formulas: usize = wb.sheets.iter().skip(1).map(|sh| sh.cells.iter().filter(|(_, c)| c.formula.is_some()).count()).sum();
    assert_eq!(formulas, 500000);
    println!("BOOK {path} ready={ready:?} settled={settled:?} sheets=30 formulas={formulas}");

    let mut h = common::os_harness(s, OperatingSystem::Windows);
    h.ctx.all_styles_mut(|s| s.animation_time = 0.1);
    h.step();
    let (b2, e8) = (cell_rect(&h, "B2"), cell_rect(&h, "E8"));
    let m = egui::Modifiers::NONE;
    h.input_mut().events.extend([
        egui::Event::PointerMoved(b2.center()),
        egui::Event::PointerButton { pos: b2.center(), button: egui::PointerButton::Primary, pressed: true, modifiers: m },
    ]);
    h.step();
    for k in 1..=6 {
        let p = b2.center() + (e8.center() - b2.center()) * (k as f32 / 6.0);
        h.input_mut().events.push(egui::Event::PointerMoved(p));
        h.run_steps(2);
        let sel = h.state().session.active().map(|d| d.selection.current()).unwrap();
        let shown = cell_rect(&h, &sel.start.a1()).union(cell_rect(&h, &sel.end.a1()));
        assert!(!gliding(&h), "no glide while the button is held");
        assert_eq!(outline(&h), shown, "the outline is on the dragged range {}", sel.a1());
    }
    h.input_mut().events.push(egui::Event::PointerButton { pos: e8.center(), button: egui::PointerButton::Primary, pressed: false, modifiers: m });
    h.step();
    assert_eq!(h.state().session.active().map(|d| d.selection.current().a1()).as_deref(), Some("B2:E8"));

    println!("PASS 1993 6 drag positions");
    for (modifiers, expected) in [(Modifiers::CTRL, vec![0, 2]), (Modifiers::SHIFT, vec![0, 1, 2])] {
        let label = h.state().session.doc().unwrap().wb.sheets[2].name.clone();
        let pos = h.get_by_role_and_label(egui::accesskit::Role::Button, &label).rect().center();
        for pressed in [true, false] {
            h.input_mut().events.push(Event::ModifiersChanged(modifiers));
            h.input_mut()
                .events
                .extend([Event::PointerMoved(pos), Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers }]);
            h.step();
        }
        h.input_mut().events.push(Event::ModifiersChanged(Modifiers::NONE));
        h.run_steps(2);
        assert_eq!(h.state().session.doc().unwrap().grouped, expected);
        h.state_mut().session.execute("sheet.ungroup", json!({})).unwrap();
        h.run_steps(2);
    }
    println!("PASS 1928 Ctrl and Shift tab clicks");
    let s = &mut h.state_mut().session;
    s.execute("selection.set", json!({"cell":"J2"})).unwrap();
    s.execute("sheet.group", json!({"sheets":[0,2,29]})).unwrap();
    s.execute("cell.set", json!({"cell":"J2","input":"shared"})).unwrap();
    let cell = CellRef::parse("J2").unwrap();
    for i in 0..30 {
        assert_eq!(!s.doc().unwrap().wb.sheets[i].value(cell).is_empty(), [0, 2, 29].contains(&i));
    }
    s.execute("edit.undo", json!({})).unwrap();
    assert!(s.doc().unwrap().wb.sheets.iter().all(|sh| sh.value(cell).is_empty()));
    s.execute("sheet.ungroup", json!({})).unwrap();
    println!("PASS 1928 edit + undo");
    let renderer = s.wrapped_height.clone().unwrap();
    let measured = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = measured.clone();
    s.wrapped_height = Some(std::sync::Arc::new(move |text, font, width| {
        let result = renderer(text, font, width);
        if result.is_some() && text.starts_with("Длинный") {
            count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        result
    }));
    s.execute("cell.set", json!({"cell":"J2","input":"Длинный текст для проверки переноса строк"})).unwrap();
    s.execute("home.wrapText", json!({"range":"J2"})).unwrap();
    s.execute("home.rowHeight", json!({"rows":"2:2","height":190})).unwrap();
    s.execute("home.autofitRowHeight", json!({"rows":"2:2"})).unwrap();
    assert!(measured.load(std::sync::atomic::Ordering::Relaxed) > 0);
    let height = s.doc().unwrap().wb.sheets[0].row_height(1);
    assert!(height > 25. && height != 190., "height={height}");
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(s.doc().unwrap().wb.sheets[0].row_height(1), 190.);
    println!("PASS 1927 height={height} undo=190");
    h.run_steps(4);
    open_fill_palette(&mut h);
    h.get_by_label("More Colors…").click();
    h.run_steps(3);
    type_hex(&mut h, "#1976D2");
    h.get_by_label("Standard").click();
    h.run_steps(3);
    h.get_by_label("  OK  ").click();
    h.run_steps(4);
    assert_eq!(h.state().grid.last_fill, "#1976D2");
    println!("PASS 1988 spectrum + hex");
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Catalog").click_secondary();
    h.run_steps(4);
    h.get_by_label("Move or Copy…");
    h.get_by_label("Duplicate").click();
    h.run_steps(5);
    assert_eq!(h.state().session.doc().unwrap().wb.sheets.len(), 31);
    h.state_mut().session.execute("edit.undo", json!({})).unwrap();
    let wb = &h.state().session.doc().unwrap().wb;
    assert_eq!(wb.sheets.len(), 30);
    assert_eq!(wb.sheets.iter().skip(1).map(|sh| sh.cells.iter().filter(|(_, c)| c.formula.is_some()).count()).sum::<usize>(), 500000);
    println!("PASS 1989 duplicate + undo; 30 sheets, 500000 formulas");
}
