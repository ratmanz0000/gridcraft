//! Interactive import benchmark for the locally generated Extreme30 and Array900 fixtures.
use gridcraft_engine::{Session, cell, core::Value};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};
fn drain(s: &mut Session) {
    let start = Instant::now();
    while s.poll_open_recalc().unwrap() {
        assert!(start.elapsed() < Duration::from_secs(300), "background calculation did not finish");
        sleep(Duration::from_millis(1));
    }
    assert!(!s.doc().unwrap().wb.opening_recalc);
}

fn load(path: &str, insert: Option<bool>) -> Session {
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
    if let Some(early) = insert {
        if early {
            assert!(s.poll_open_recalc().unwrap(), "no pending calculation for early insert");
        } else {
            drain(&mut s);
        }
        let before = graph.elapsed();
        let prior = s.doc().unwrap().calc.last_recalc_cells;
        let start = Instant::now();
        let result = s.execute("home.insertSheet", serde_json::json!({})).unwrap();
        let elapsed = start.elapsed();
        let queued = s.doc().unwrap().wb.opening_recalc;
        assert_eq!(result["index"], 1);
        let after = Instant::now();
        drain(&mut s);
        println!(
            "{path} early={early} ready_ms={ready} pending={pending} before_ms={} insert_us={} queued={queued} after_ms={} prior={prior} last={}",
            before.as_millis(),
            elapsed.as_micros(),
            after.elapsed().as_millis(),
            s.doc().unwrap().calc.last_recalc_cells
        );
        assert_eq!(s.doc().unwrap().wb.sheets.len(), 31);
        return s;
    }
    drain(&mut s);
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
fn verify(s: &Session, inserted: bool) {
    let d = s.doc().unwrap();
    let sh = &d.wb.sheets[0];
    assert_eq!(d.wb.sheets.len(), 30 + usize::from(inserted));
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
    {
        let mut count = 0;
        for (i, sh) in d.wb.sheets.iter().skip(usize::from(inserted)).enumerate().skip(1) {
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
    let mut insert = None;
    for path in std::env::args().skip(1) {
        match path.as_str() {
            "--early" => {
                insert = Some(true);
                continue;
            }
            "--late" => {
                insert = Some(false);
                continue;
            }
            _ => {}
        }
        let session = load(&path, insert);
        verify(&session, insert.is_some());
        println!("verified");
    }
}
