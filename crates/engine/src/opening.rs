//! One background calculation per session bounds memory when several books open.
use super::{Calc, DocState, EngineError, Result, Session, Workbook};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{Builder, JoinHandle};

#[derive(Default)]
pub(super) struct Queue {
    loading: Option<(String, JoinHandle<Result<Prepared>>)>,
    pub(super) ready: Option<(String, Prepared)>,
    pub(super) interactive: bool,
    running: Option<Job>,
    paused: std::collections::HashSet<u64>,
    failed: std::collections::HashMap<u64, u64>,
}

pub(super) struct Prepared {
    pub wb: Workbook,
    pub warnings: Vec<String>,
    pub calc: Calc,
}

impl Session {
    pub fn importing_workbook(&self) -> bool {
        self.opening.loading.is_some()
    }

    /// File access has already passed the caller's path and size checks. Only
    /// owned bytes cross the thread boundary, never a session or file handle.
    pub(super) fn start_import(&mut self, path: String, bytes: Vec<u8>) -> Result<()> {
        let name = path.clone();
        let region = self.region();
        let directory = crate::io::source_dir(&path);
        let source = crate::io::source_path(&path);
        let _ = gridcraft_model::PIVOT_INDEXER.set(crate::pivot::index_cells);
        let handle = Builder::new()
            .name("xlsx-import".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let (mut wb, warnings) = crate::io::open_bytes(&name, &bytes)?;
                drop(bytes);
                wb.region = region;
                wb.source_dir = directory;
                wb.source_path = source;
                let mut calc = Calc::new();
                wb.opening_recalc = large_formula_book(&wb);
                if wb.opening_recalc {
                    calc.rebuild(&wb);
                } else if wb.write_reservation.is_none() {
                    calc.recalc_all(&mut wb);
                }
                Ok(Prepared { wb, warnings, calc })
            })
            .map_err(|e| EngineError::Other(e.to_string()))?;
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
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let handle = Builder::new()
            .name("workbook-recalc".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || Calc::recalc_snapshot((*input).clone(), flag))
            .map_err(|e| EngineError::Other(e.to_string()))?;
        Ok(Self { uid: d.uid, revision: d.revision, source, cancel, handle })
    }
}

pub(super) fn large_formula_book(wb: &Workbook) -> bool {
    if wb.calc.mode == gridcraft_model::CalcMode::Manual {
        return false;
    }
    let mut count = 0;
    for sheet in &wb.sheets {
        for (_, cell) in sheet.cells.iter() {
            if let Some(formula) = &cell.formula {
                count += 1;
                // Spill followers are reconstructed during calculation. A partial
                // cache would show blanks as if they were actual results.
                if cell.value.is_empty() || formula.dynamic || formula.array.is_some() {
                    return false;
                }
            }
        }
    }
    count >= 10_000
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
        let Some((wb, calc)) = job.handle.join().map_err(|_| {
            self.opening.failed.insert(job.uid, job.revision);
            EngineError::Other("Workbook recalculation failed. Save to retry.".into())
        })?
        else {
            return Ok(());
        };
        self.opening.failed.remove(&job.uid);
        let d = &mut self.docs[i];
        let clean = !d.is_dirty();
        d.wb = Arc::new(wb);
        if clean {
            d.saved = d.wb.clone();
        }
        d.calc = calc;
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
