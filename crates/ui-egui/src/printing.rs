//! The print page’s responsive controls over craft-print’s `State` and their
//! localized feedback. The panel's own words come from the framework host.
pub use craft_print::ui::{Destination, Discover, Duplex, Feedback, Printer, Settings, State, Submit};

/// Draws the shared print controls and the feedback of the last discovery or job.
///
/// Keep long printer names and translated labels inside the settings column.
pub fn show_printer(
    state: &mut State,
    ui: &mut egui::Ui,
    discover: &Discover,
    preferences: Option<fn(&str) -> std::io::Result<()>>,
    translate: impl Fn(&str) -> String,
) -> std::io::Result<()> {
    use crate::icons::{Icon, button_icon};
    let mut result = Ok(());
    let t = crate::theme::Tokens::get(ui.ctx());
    if state.printers.is_empty() && state.message.is_none() && !state.discovering() {
        state.refresh(discover);
    }
    state.poll(ui.ctx());
    let names = craft_print::ui::shown_names(&state.printers);
    let current = state.printers.iter().position(|p| p.name == printer_name(&state.settings));
    let selected = current.and_then(|i| names.get(i)).cloned().unwrap_or_else(|| translate("Printer"));
    ui.add_enabled_ui(!state.busy(), |ui| {
        ui.strong(translate("Printer"));
        let width = ui.available_width();
        ui.horizontal(|ui| {
            let side = ui.spacing().interact_size.y.max(26.);
            let count = if preferences.is_some() { 2. } else { 1. };
            let queue_width = (width - count * (side + ui.spacing().item_spacing.x)).max(1.);
            let action = |icon| egui::Button::new(button_icon(icon, 16.)).min_size(egui::Vec2::splat(side));
            egui::ComboBox::from_id_salt("printer_queue")
                .width(queue_width)
                .truncate()
                .selected_text(&selected)
                .show_ui(ui, |ui| {
                    ui.set_max_width(width);
                    for (p, label) in state.printers.iter().zip(names) {
                        if ui
                            .add(egui::Button::selectable(p.name == printer_name(&state.settings), label).truncate())
                            .on_hover_text(&p.name)
                            .clicked()
                        {
                            state.settings.destination = Destination::Printer(p.name.clone());
                        }
                    }
                })
                .response
                .on_hover_text(selected)
                .accessible_name(translate("Printer"));
            if let Some(open) = preferences {
                let name = printer_name(&state.settings);
                let enabled = !state.discovering() && state.printers.iter().any(|p| p.name == name);
                let label = translate("Printer settings…");
                if ui.add_enabled(enabled, action(Icon::Settings).fill(t.accent_soft)).accessible_name(&label).on_hover_text(label).clicked() {
                    result = open(name);
                }
            }
            let label = translate("Refresh");
            if ui.add_enabled(!state.discovering(), action(Icon::Refresh)).accessible_name(&label).on_hover_text(label).clicked() {
                state.refresh(discover);
            }
        });
    });
    if let Some(message) = &state.message {
        ui.label(feedback(message, crate::i18n::current(ui.ctx()), translate));
    }
    result
}

pub fn show_options(state: &mut State, ui: &mut egui::Ui, translate: impl Fn(&str) -> String) {
    ui.add_enabled_ui(!state.busy(), |ui| {
        let width = ui.available_width();
        let note = state.printers.iter().find(|p| p.name == printer_name(&state.settings)).and_then(|p| p.own_dialog.as_ref());
        ui.add_enabled_ui(note.is_none(), |ui| {
            let settings = &mut state.settings;
            ui.horizontal(|ui| {
                ui.label(translate("Copies"));
                ui.add(egui::DragValue::new(&mut settings.copies).range(1..=999)).accessible_name(translate("Copies"));
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut settings.collate, translate("Collate"));
                ui.checkbox(&mut settings.grayscale, translate("Grayscale"));
            });
            let options = [
                (None, "Printer default"),
                (Some(Duplex::Off), "Single-sided"),
                (Some(Duplex::LongEdge), "Long edge"),
                (Some(Duplex::ShortEdge), "Short edge"),
            ];
            let label = options.iter().find(|(value, _)| *value == settings.duplex).map_or("Printer default", |(_, label)| *label);
            ui.label(translate("Two-sided"));
            egui::ComboBox::from_id_salt("printer_duplex")
                .width(width)
                .truncate()
                .selected_text(translate(label))
                .show_ui(ui, |ui| {
                    for (value, label) in options {
                        ui.selectable_value(&mut settings.duplex, value, translate(label));
                    }
                })
                .response
                .accessible_name(translate("Two-sided"));
        });
        if let Some(note) = note {
            ui.label(note);
        }
    });
}

/// The printer queue the settings name; empty for none.
fn printer_name(settings: &Settings) -> &str {
    match &settings.destination {
        Destination::Printer(name) => name,
        _ => "",
    }
}

/// Read print settings/status, or validate an explicit update before changing anything.
/// `refresh: true` starts discovery only; this command never submits a job or opens a dialog.
pub fn settings(state: &mut State, params: &serde_json::Value, discover: Option<&Discover>) -> Result<serde_json::Value, String> {
    use serde_json::{Value, json};
    let object = params.as_object().ok_or("print settings must be an object")?;
    if object.keys().any(|key| !["printer", "copies", "duplex", "grayscale", "refresh"].contains(&key.as_str())) {
        return Err("unknown print setting; use printer, copies, duplex, grayscale or refresh".into());
    }
    if state.busy() && !object.is_empty() {
        return Err("wait for the active print submission before changing settings".into());
    }
    let mut next = state.settings.clone();
    if let Some(value) = object.get("printer") {
        let printer = value.as_str().ok_or("printer must be a name from the discovered list")?;
        if !state.printers.iter().any(|available| available.name == printer) {
            return Err("printer must be a name from the discovered list".into());
        }
        next.destination = Destination::Printer(printer.to_owned());
    }
    if let Some(value) = object.get("copies") {
        let copies = value.as_u64().filter(|copies| (1..=999).contains(copies)).ok_or("copies must be an integer from 1 to 999")?;
        next.copies = copies as u32;
    }
    if let Some(value) = object.get("duplex") {
        next.duplex = match value.as_str() {
            Some("printerDefault") => None,
            Some("off") => Some(Duplex::Off),
            Some("longEdge") => Some(Duplex::LongEdge),
            Some("shortEdge") => Some(Duplex::ShortEdge),
            None if value.is_null() => None,
            _ => return Err("duplex must be printerDefault, off, longEdge or shortEdge".into()),
        };
    }
    if let Some(value) = object.get("grayscale") {
        next.grayscale = value.as_bool().ok_or("grayscale must be a boolean")?;
    }
    let refresh = object.get("refresh").map(|value| value.as_bool().ok_or("refresh must be a boolean")).transpose()?.unwrap_or(false);
    if refresh {
        let discover = discover.ok_or("native printer discovery is unavailable here")?;
        if !state.refresh(discover) {
            return Err("printer discovery or submission is already active".into());
        }
    }
    state.settings = next;
    let (status, detail) = match state.message.as_ref() {
        None => ("idle", ""),
        Some(Feedback::FindingPrinters) => ("findingPrinters", ""),
        Some(Feedback::NoPrinters) => ("noPrinters", ""),
        Some(Feedback::DiscoveryFailed) => ("discoveryFailed", ""),
        Some(Feedback::Submitting) => ("submitting", ""),
        Some(Feedback::Submitted(receipt)) => ("submitted", receipt.as_str()),
        Some(Feedback::Failed(error)) => ("failed", error.as_str()),
        Some(Feedback::WorkerStopped) => ("workerStopped", ""),
        Some(_) => ("unknown", ""),
    };
    Ok(json!({
        "printer": printer_name(&state.settings), "copies": state.settings.copies,
        "duplex": match state.settings.duplex { Some(Duplex::Off) => "off", Some(Duplex::LongEdge) => "longEdge", Some(Duplex::ShortEdge) => "shortEdge", _ => "printerDefault" },
        "grayscale": state.settings.grayscale,
        "printers": state.printers.iter().map(|printer| json!({"name": printer.name, "default": printer.default})).collect::<Vec<Value>>(),
        "busy": state.busy(), "discovering": state.discovering(), "ready": state.ready(), "status": status, "detail": detail,
    }))
}

pub fn feedback(message: &Feedback, language: crate::i18n::Language, translate: impl Fn(&str) -> String) -> String {
    match message {
        Feedback::FindingPrinters => translate("Finding printers…"),
        Feedback::NoPrinters => translate("No printers found. Configure a system printer or export a PDF."),
        Feedback::DiscoveryFailed => translate("Printer discovery failed."),
        Feedback::Submitting => translate("Submitting print job…"),
        Feedback::Submitted(receipt) if receipt.trim().is_empty() => translate("Print job submitted."),
        Feedback::Submitted(receipt) => translate("Print job submitted: {receipt}").replace("{receipt}", receipt),
        Feedback::Failed(error) => translate("Print failed: {error}").replace("{error}", &language.tr_error(error)),
        Feedback::WorkerStopped => translate("Print failed: the printing worker stopped."),
        _ => String::new(),
    }
}
