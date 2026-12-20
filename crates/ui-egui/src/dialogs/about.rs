use super::Dialog;

/// Help ▸ About GridCraft: the app, its contributors and the AI models that helped. The credits
/// are compiled in (`crate::credits`, docs/contributors.md).
pub(super) fn about(ui: &mut egui::Ui, d: &mut Dialog) {
    ui.horizontal(|ui| {
        for tab in ["About", "Contributors", "Models"] {
            if ui.selectable_label(d.tab == tab, tab).clicked() {
                d.tab = tab.to_string();
            }
        }
    });
    ui.separator();
    match d.tab.as_str() {
        "Contributors" => crate::credits::contributors_ui(ui),
        "Models" => crate::credits::models_ui(ui),
        _ => {
            ui.heading(crate::channel::name());
            ui.label(format!("Version {}", crate::channel::version()));
            if let Some(commit) = crate::channel::commit() {
                ui.label(egui::RichText::new(format!("Built from {commit}")).small());
            }
            ui.add_space(4.0);
            ui.label("Independent experimental fork based on GridCraft by the ArtCraft team and contributors.");
            ui.hyperlink_to("GridCraft Extreme releases", crate::channel::EXTREME_RELEASES);
            ui.collapsing("Licenses and notices", |ui| {
                egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    ui.label(include_str!("../../../../LICENSE-MIT"));
                    ui.label(include_str!("../../../../NOTICE"));
                    ui.label(include_str!("../../../../ATTRIBUTION.md"));
                });
            });
        }
    }
}
