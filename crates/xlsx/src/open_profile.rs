//! Optional anonymised import profile. Sheet 0 means workbook-wide work.
use std::io::{BufWriter, Write};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Profile(Option<Trace>);

struct Trace {
    log: BufWriter<std::fs::File>,
    start: Instant,
    last: Instant,
    sheet: usize,
}

impl Profile {
    pub(crate) fn start() -> Self {
        let trace = std::env::var_os("GRIDCRAFT_OPEN_TIMINGS").filter(|v| v == "1").and_then(|_| {
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
            let path = std::env::temp_dir().join(format!("gridcraft-xlsx-{}-{stamp}.log", std::process::id()));
            let log = BufWriter::new(std::fs::File::create_new(path).ok()?);
            let start = Instant::now();
            Some(Trace { log, start, last: start, sheet: 0 })
        });
        Self(trace)
    }

    pub(crate) fn sheet(&mut self, sheet: usize) {
        if let Some(t) = &mut self.0 {
            t.sheet = sheet;
            t.last = Instant::now();
        }
    }

    pub(crate) fn row_start(&self) -> Option<Instant> {
        self.0.as_ref().map(|_| Instant::now())
    }

    pub(crate) fn rows(&mut self, cells: u64, model: Duration) {
        if let Some(t) = &mut self.0 {
            let now = Instant::now();
            let xml = (now - t.last).saturating_sub(model);
            let _ = writeln!(t.log, "sheet={} cells={cells} stream_us={} model_us={}", t.sheet, xml.as_micros(), model.as_micros());
            t.last = now;
        }
    }

    pub(crate) fn mark(&mut self, phase: &'static str) {
        if let Some(t) = &mut self.0 {
            let now = Instant::now();
            let us = (now - t.last).as_micros();
            let total = (now - t.start).as_micros();
            let _ = writeln!(t.log, "sheet={} phase={phase} us={us} elapsed_us={total}", t.sheet);
            t.last = now;
        }
    }
}
