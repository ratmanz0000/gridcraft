//! Interactive import benchmark for the locally generated Extreme30 and Array900 fixtures.
use gridcraft_engine::{Session, cell, core::Value};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};
fn load(path: &str) -> Session {
    let mut s = Session::new();
    let arg = serde_json::json!({"path":path});
    let t = Instant::now();
    s.open_interactive(arg.clone()).unwrap();
    while s.importing_workbook() {
        if s.poll_import().unwrap().is_some() {
            s.open_interactive(arg.clone()).unwrap();
            break;
        }
        sleep(Duration::from_millis(1));
    }
    let ready = t.elapsed().as_millis();
    let pending = s.doc().unwrap().wb.opening_recalc;
    let graph = Instant::now();
    while s.poll_open_recalc().unwrap() {
        sleep(Duration::from_millis(1));
    }
    let d = s.doc().unwrap();
    println!(
        "{path} ready={ready}ms background={}ms pending={pending} evaluated={} ranges={}",
        graph.elapsed().as_millis(),
        d.calc.last_recalc_cells,
        d.wb.sheets[0].spill_ranges.len()
    );
    assert!(pending && !d.wb.opening_recalc);
    assert!(d.calc.last_recalc_cells < 500_000);
    s
}
fn verify(s: &Session) {
    let d = s.doc().unwrap();
    let sh = &d.wb.sheets[0];
    assert_eq!(d.wb.sheets.len(), 30);
    if !sh.spill_ranges.is_empty() {
        for i in 0..300u32 {
            let r = i * 3;
            for col in [7, 10] {
                assert_eq!(sh.value(cell(r, col)), Value::Number(f64::from(3 * r + 6)));
            }
            for j in 0..3 {
                assert_eq!(sh.value(cell(r + j, 8)), Value::Number(f64::from((r + j + 1) * 2)));
                assert_eq!(sh.value(cell(r + j, 9)), Value::Number(f64::from(r + j + 1)));
            }
        }
    }
    if d.wb.sheets.len() == 30 {
        let mut count = 0;
        for (i, sh) in d.wb.sheets.iter().enumerate().skip(1) {
            assert_eq!(sh.cond_formats.len(), 2);
            for (at, c) in sh.cells.iter() {
                if c.formula.is_some() {
                    count += 1;
                    let j = at.row as usize + 1;
                    let k = (j * 37 + (i + 1) * 113) % 10000 + 1;
                    let p = k % 700 + 10;
                    let q = k % 20 + 1;
                    let total = p * q;
                    let disc = if total > 5000 { q * 2 } else { 0 };
                    assert_eq!(c.value.as_f64(), Some([0, p, q, total, disc, total - disc][at.col as usize] as f64));
                }
            }
        }
        assert_eq!(count, 500000);
    }
}
fn main() {
    for path in std::env::args().skip(1) {
        let session = load(&path);
        verify(&session);
        println!("verified");
    }
}
