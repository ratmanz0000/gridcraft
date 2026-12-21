//! Desktop spooler adapter. Discovery and submission never run on the UI thread.
use gridcraft_ui_egui::printing::{Destination, Discover, Duplex, Printer, Settings, Submit};

/// Returns a printer-discovery closure that enumerates `craft_print::printers()` on a named background thread and sends the mapped list through a channel.
pub fn discover() -> Discover {
    Box::new(|| {
        let (sender, receiver) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("print-discovery".into()).spawn(move || {
            let printers = craft_print::printers().into_iter().map(Printer::from).collect();
            let _ = sender.send(printers);
        });
        if let Err(error) = spawned {
            log::error!("could not start printer discovery: {error}");
        }
        receiver
    })
}

// Keep submission workers reachable until normal app shutdown; dropping a JoinHandle would
// let process exit kill PowerShell/CUPS before it hands the job to the spooler.
static JOBS: std::sync::Mutex<Vec<std::thread::JoinHandle<()>>> = std::sync::Mutex::new(Vec::new());

pub fn finish_pending_jobs() {
    let workers = std::mem::take(&mut *JOBS.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    for worker in workers {
        if worker.join().is_err() {
            log::error!("the print worker stopped unexpectedly during shutdown");
        }
    }
}

pub fn submit() -> Submit {
    Box::new(|bytes, settings: Settings| {
        let (sender, receiver) = std::sync::mpsc::channel();
        let worker = std::thread::Builder::new().name("print-submit".into()).spawn(move || {
            let job = craft_print::Job {
                printer: match settings.destination {
                    Destination::Printer(name) => Some(name),
                    _ => None,
                },
                copies: settings.copies.clamp(1, 999),
                collate: settings.collate,
                duplex: settings.duplex.and_then(|value| match value {
                    Duplex::LongEdge => Some(craft_print::Duplex::LongEdge),
                    Duplex::ShortEdge => Some(craft_print::Duplex::ShortEdge),
                    Duplex::Off => Some(craft_print::Duplex::Off),
                    _ => None,
                }),
                grayscale: settings.grayscale,
                scaling: craft_print::Scaling::ShrinkToFit,
                title: "GridCraft document".into(),
                ..Default::default()
            };
            let _ = sender.send(craft_print::submit(&bytes, &job).map_err(|error| error.to_string()));
        });
        if let Ok(worker) = worker {
            let mut jobs = JOBS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            jobs.retain(|job| !job.is_finished());
            jobs.push(worker);
        }
        receiver
    })
}

/// Windows per-user printing preferences. The driver owns the dialog.
#[cfg(windows)]
pub(super) fn preferences(queue: &str) -> std::io::Result<()> {
    use std::process::Command;
    if queue.trim().is_empty() || queue.starts_with(['/', '-']) || queue.contains('"') || queue.chars().any(char::is_control) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let root = crate::opener::windows_dir(std::env::var("SystemRoot").ok().as_deref(), std::env::var("windir").ok().as_deref());
    let system = std::path::Path::new(&root).join("System32");
    Command::new(system.join("rundll32.exe")).current_dir(&system).arg(system.join("printui.dll,PrintUIEntry")).args(["/e", "/n", queue]).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shutdown_waits_for_pending_submission_workers() {
        let (release, wait) = std::sync::mpsc::channel();
        let (completed, completion) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            wait.recv().unwrap();
            completed.send(()).unwrap();
        });
        JOBS.lock().unwrap().push(worker);
        let shutdown = std::thread::spawn(finish_pending_jobs);
        assert!(completion.try_recv().is_err(), "the print worker is still pending");
        release.send(()).unwrap();
        shutdown.join().unwrap();
        completion.recv().unwrap();
        assert!(JOBS.lock().unwrap().is_empty(), "workers were joined before shutdown returned");
    }
}
