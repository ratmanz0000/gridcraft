//! One background calculation per session bounds memory when several books open.
use super::{Calc, DocState, EngineError, Result, Session, Workbook};
use crate::io::OpenCache;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{Builder, JoinHandle};

#[cfg(test)]
mod preview_tests;

struct Progress {
    start: std::time::Instant,
    phase: std::sync::Mutex<&'static str>,
    log: Option<std::fs::File>,
}

impl Progress {
    fn new() -> Self {
        let log = std::env::var_os("GRIDCRAFT_OPEN_TIMINGS").filter(|v| v == "1").and_then(|_| {
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
            let path = std::env::temp_dir().join(format!("gridcraft-open-{}-{stamp}.log", std::process::id()));
            std::fs::File::create_new(path).ok()
        });
        Self { start: std::time::Instant::now(), phase: std::sync::Mutex::new("Reading worksheets…"), log }
    }

    fn set(&self, phase: &'static str) {
        if let Ok(mut label) = self.phase.lock() {
            *label = phase;
        }
        if let Some(mut log) = self.log.as_ref() {
            use std::io::Write;
            let _ = writeln!(log, "{} ms  {phase}", self.start.elapsed().as_millis());
        }
    }
}

#[derive(Default)]
pub(super) struct Queue {
    progress: Option<Arc<Progress>>,
    loading: Option<(String, JoinHandle<Result<Prepared>>)>,
    pub(super) ready: Option<(String, Prepared)>,
    pub(super) interactive: bool,
    running: Option<Job>,
    paused: std::collections::HashSet<u64>,
    failed: std::collections::HashMap<u64, u64>,
}

pub(super) struct Prepared {
    pub format: gridcraft_xlsx::Format,
    pub cached: bool,
    pub repair: Vec<gridcraft_calc::Key>,
    pub wb: Workbook,
    pub warnings: Vec<String>,
    pub calc: Calc,
}

impl Session {
    pub fn import_status(&self) -> Option<(&'static str, u64)> {
        let progress = self.opening.progress.as_ref()?;
        Some((*progress.phase.try_lock().ok()?, progress.start.elapsed().as_secs()))
    }

    pub fn importing_workbook(&self) -> bool {
        self.opening.loading.is_some()
    }

    /// File access has already passed the caller's path and size checks. Only
    /// owned bytes cross the thread boundary, never a session or file handle.
    pub(super) fn start_import(&mut self, path: String, bytes: Vec<u8>, format: gridcraft_xlsx::Format) -> Result<()> {
        let name = path.clone();
        let region = self.region();
        let directory = crate::io::source_dir(&path);
        let source = crate::io::source_path(&path);
        let progress = Arc::new(Progress::new());
        let status = progress.clone();
        let _ = gridcraft_model::PIVOT_INDEXER.set(crate::pivot::index_cells);
        let handle = Builder::new()
            .name("workbook-import".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                status.set("Reading worksheets…");
                let (mut wb, warnings, cache) = crate::io::staged_workbook(&name, &bytes, format, |phase| status.set(phase))?;
                status.set("Checking saved results…");
                if let Some(mut log) = status.log.as_ref() {
                    use std::io::Write;
                    let mut formulas = 0u64;
                    let mut missing = 0u64;
                    let mut arrays = 0u64;
                    for sheet in &wb.sheets {
                        for (_, cell) in sheet.cells.iter() {
                            if let Some(f) = &cell.formula {
                                formulas += 1;
                                missing += u64::from(cell.value.is_empty());
                                arrays += u64::from(f.dynamic || f.array.is_some());
                            }
                        }
                    }
                    let _ = writeln!(log, "format={format:?} sheets={} formulas={formulas} missing={missing} arrays={arrays} vba={} macros={} refresh={} iterative={} mode={:?}",
                        wb.sheets.len(), wb.vba_project.is_some(), wb.macros.len(), cache != OpenCache::Reuse, wb.calc.iterative, wb.calc.mode);
                }
                drop(bytes);
                wb.region = region;
                wb.source_dir = directory;
                wb.source_path = source;
                let (calc, cached, repair) = prepare_open_calc(&mut wb, format, cache, |phase| status.set(phase));
                status.set(if cached { "Opening with saved results…" } else if wb.opening_recalc { "Background recalculation required…" } else { "Preparing workbook view…" });
                Ok(Prepared { wb, warnings, calc, cached, repair, format })
            })
            .map_err(|e| EngineError::Other(e.to_string()))?;
        self.opening.progress = Some(progress);
        self.opening.loading = Some((path, handle));
        Ok(())
    }

    /// The UI dispatches file.open again so normal edit, window and password
    /// guards run at publication, even if the user changed workbooks meanwhile.
    pub fn poll_import(&mut self) -> Result<Option<String>> {
        if !self.opening.loading.as_ref().is_some_and(|(_, handle)| handle.is_finished()) {
            return Ok(None);
        }
        let Some((path, handle)) = self.opening.loading.take() else { return Ok(None) };
        self.opening.progress = None;
        let prepared = handle.join().map_err(|_| EngineError::Other("Workbook import failed.".into()))??;
        self.opening.ready = Some((path.clone(), prepared));
        Ok(Some(path))
    }

    pub fn discard_prepared_import(&mut self) {
        self.opening.ready = None;
    }
}

struct Job {
    uid: u64,
    revision: u64,
    source: Arc<Workbook>,
    cancel: Arc<AtomicBool>,
    handle: JoinHandle<Option<(Workbook, Calc)>>,
}

impl Job {
    fn matches(&self, d: &DocState) -> bool {
        self.uid == d.uid && self.revision == d.revision && Arc::ptr_eq(&self.source, &d.wb)
    }

    fn start(d: &DocState) -> Result<Self> {
        let source = d.wb.clone();
        let input = source.clone();
        // A changed snapshot must never inherit the original file's cache claim.
        let cached = d.open_cache.upgrade().is_some_and(|original| Arc::ptr_eq(&source, &original));
        let edits = d.open_edits.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let handle = Builder::new()
            .name("workbook-recalc".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                // Sample once on this worker. The platform reports the process's
                // current resident set PLUS available physical RAM, not free RAM.
                let compact = craft_platform::usage::sample().is_some_and(|m| m.available.saturating_sub(m.used) < 1024 * 1024 * 1024);
                Calc::open_snapshot_with_changes((*input).clone(), flag, cached, compact, &edits)
            })
            .map_err(|e| EngineError::Other(e.to_string()))?;
        Ok(Self { uid: d.uid, revision: d.revision, source, cancel, handle })
    }
}

pub(super) fn large_formula_book(wb: &Workbook) -> bool {
    cached_formulas(wb, 10_000, false).is_ok()
}

fn cached_formulas(wb: &Workbook, minimum: usize, allow_repair: bool) -> std::result::Result<(usize, Vec<gridcraft_calc::Key>), &'static str> {
    if wb.calc.mode == gridcraft_model::CalcMode::Manual {
        return Err("Preparing manual calculation…");
    }
    let mut count = 0;
    let mut array_count = 0;
    let mut repair = Vec::new();
    let mut budget = 16_000_000u64;
    for (si, sheet) in wb.sheets.iter().enumerate() {
        for (at, cell) in sheet.cells.iter() {
            let Some(f) = &cell.formula else { continue };
            count += 1;
            if !f.dynamic && f.array.is_none() {
                if cell.value.is_empty() {
                    if !allow_repair {
                        return Err("Calculating missing results…");
                    }
                    repair.push((si, at));
                }
                continue;
            }
            if !allow_repair || f.expr.is_none() || cell.value == gridcraft_core::Value::Error(gridcraft_core::CellError::Spill) {
                return Err("Calculating array formulas…");
            }
            array_count += 1;
            let range = f.array.or_else(|| sheet.spill_ranges.get(&at).copied()).ok_or("Calculating array formulas…")?;
            if range.start != at || (!range.is_single() && sheet.spill_ranges.get(&at) != Some(&range)) {
                return Err("Calculating array formulas…");
            }
            budget =
                budget.checked_sub(range.count() + sheet.merges.len() as u64 + sheet.tables.len() as u64).ok_or("Calculating array formulas…")?;
            if sheet.merges.iter().any(|m| m.intersects(&range)) || (!range.is_single() && sheet.tables.iter().any(|t| t.range.intersects(&range))) {
                return Err("Calculating array formulas…");
            }
            let mut missing = cell.value.is_empty();
            for c in range.iter().skip(1) {
                if sheet.cells.has(c) {
                    return Err("Calculating array formulas…");
                }
                missing |= sheet.spill.get(&c).is_none_or(|v| v.is_empty());
            }
            if missing {
                repair.push((si, at));
            }
        }
    }
    if count >= minimum || array_count >= 100 { Ok((count, repair)) } else { Err("Calculating workbook…") }
}

/// Carry incomplete cached formulas alongside edits so the worker repairs
/// their dependent closure after building the graph, even after a restart.
pub(super) fn prepare_open_calc(
    wb: &mut Workbook,
    format: gridcraft_xlsx::Format,
    cache: OpenCache,
    status: impl Fn(&'static str),
) -> (Calc, bool, Vec<gridcraft_calc::Key>) {
    let mut calc = Calc::new();
    let xlsx = format == gridcraft_xlsx::Format::Xlsx;
    let allow_arrays = xlsx && cache != OpenCache::Invalid && !wb.calc.iterative && wb.write_reservation.is_none();
    let eligibility = cached_formulas(wb, if xlsx { 10_000 } else { 1 }, allow_arrays);
    wb.opening_recalc = false;
    if format == gridcraft_xlsx::Format::Ods || wb.write_reservation.is_some() {
        return (calc, false, Vec::new());
    }
    match eligibility {
        // A valid preview can be displayed while a producer-requested full
        // calculation runs. Never give the worker a reusable cache token.
        Ok(_) if cache == OpenCache::Preview => {
            wb.opening_recalc = true;
            return (calc, false, Vec::new());
        }
        Ok((count, missing)) if count < 10_000 && !missing.is_empty() => {
            status("Calculating missing results…");
            calc.rebuild(wb);
            calc.cells_changed(wb, &missing);
        }
        Ok((_, missing)) => {
            wb.opening_recalc = true;
            return (calc, cache == OpenCache::Reuse && !wb.calc.iterative, missing);
        }
        Err(reason) => {
            status(reason);
            calc.recalc_all(wb);
        }
    }
    (calc, false, Vec::new())
}

impl Session {
    pub fn open_recalc_paused(&self, uid: u64) -> bool {
        self.opening.paused.contains(&uid)
    }

    /// Pause discards the worker's private copy. Resume starts from the latest edits.
    pub fn pause_open_recalc(&mut self, uid: u64, pause: bool) {
        if pause && self.docs.iter().any(|d| d.uid == uid && d.wb.opening_recalc) {
            self.opening.paused.insert(uid);
            if let Some(job) = self.opening.running.as_ref().filter(|j| j.uid == uid) {
                job.cancel.store(true, Ordering::Relaxed);
            }
        } else {
            self.opening.paused.remove(&uid);
        }
    }

    pub fn open_recalc_failed(&self, d: &DocState) -> bool {
        self.opening.failed.get(&d.uid) == Some(&d.revision)
    }

    fn publish_open(&mut self, job: Job) -> Result<()> {
        let Some(i) = self.document_index(job.uid) else { return Ok(()) };
        if job.cancel.load(Ordering::Relaxed) || !job.matches(&self.docs[i]) || self.in_group(job.uid) {
            return Ok(());
        }
        let Some((mut wb, calc)) = job.handle.join().map_err(|_| {
            self.opening.failed.insert(job.uid, job.revision);
            EngineError::Other("Workbook recalculation failed. Save to retry.".into())
        })?
        else {
            return Ok(());
        };
        self.opening.failed.remove(&job.uid);
        crate::cmd::controls::sync_linked_values(&mut wb);
        let d = &mut self.docs[i];
        let clean = !d.is_dirty();
        d.wb = Arc::new(wb);
        if clean {
            d.saved = d.wb.clone();
        }
        d.calc = calc;
        d.open_cache = std::sync::Weak::new();
        d.open_edits = Vec::new();
        d.revision = d.revision.saturating_add(1);
        Ok(())
    }

    /// Never wait for a running calculation on a normal frame. Edits and undo
    /// carry the pending flag, so discarded results automatically get replaced.
    pub fn poll_open_recalc(&mut self) -> Result<bool> {
        self.opening.paused.retain(|uid| self.docs.iter().any(|d| d.uid == *uid && d.wb.opening_recalc));
        if let Some(job) = &self.opening.running {
            if !self.docs.iter().any(|d| job.matches(d)) {
                job.cancel.store(true, Ordering::Relaxed);
            }
            if !job.handle.is_finished() {
                return Ok(true);
            }
        }
        if let Some(job) = self.opening.running.take() {
            self.publish_open(job)?;
        }
        if let Some(d) =
            self.docs.iter().find(|d| d.wb.opening_recalc && !self.open_recalc_paused(d.uid) && !self.in_group(d.uid) && !self.open_recalc_failed(d))
        {
            self.opening.running = Some(Job::start(d).inspect_err(|_| {
                self.opening.failed.insert(d.uid, d.revision);
            })?);
            return Ok(true);
        }
        Ok(false)
    }

    pub(super) fn finish_open_for_output(&mut self) -> Result<()> {
        let Some(d) = self.active().filter(|d| d.wb.opening_recalc) else { return Ok(()) };
        if self.in_group(d.uid) {
            return Err(EngineError::Other("Finish editing before saving calculated values.".into()));
        }
        let uid = d.uid;
        self.opening.paused.remove(&uid);
        if self.opening.running.as_ref().is_some_and(|job| !job.cancel.load(Ordering::Relaxed) && self.active().is_some_and(|d| job.matches(d)))
            && let Some(job) = self.opening.running.take()
        {
            return self.publish_open(job);
        }
        let job = Job::start(self.doc()?)?;
        self.publish_open(job)
    }
}
