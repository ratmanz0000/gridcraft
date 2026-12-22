// Keyboard focus policy adapted from storytold/gridcraft PR #4869.
use super::{Dialog, theme};
use egui::{Key, Modifiers, Role};
const KEEP_TAB: egui::EventFilter = egui::EventFilter { tab: true, horizontal_arrows: false, vertical_arrows: false, escape: false };

const TABS: [(&str, &str); 6] = [
    ("Number", "Number"),
    ("Alignment", "Alignment"),
    ("Font", "Font"),
    ("Border", "Border"),
    ("Fill", "Format Cells|Fill"),
    ("Protection", "Protection"),
];

pub(super) fn tabs(ui: &mut egui::Ui, d: &mut Dialog, lang: crate::i18n::Language) -> bool {
    let current = TABS.iter().position(|(tab, _)| *tab == d.tab).unwrap_or(0);
    let focused = ui.memory(|m| m.focused());
    let row = ui.horizontal_wrapped(|ui| {
        ui.ctx().accesskit_node_builder(ui.scope_id(), |node| node.set_role(Role::TabList));
        TABS.map(|(tab, key)| {
            // The selected tab is the single Tab stop for the strip. Other tabs remain clickable.
            let label = lang.tr(key);
            let selected = d.tab == tab;
            let sense = if selected { egui::Sense::click() } else { egui::Sense::CLICK };
            let r = ui.add(egui::Button::selectable(selected, label).sense(sense));
            r.widget_info(|| egui::WidgetInfo::labeled(Role::Tab, ui.is_enabled(), label));
            ui.ctx().accesskit_node_builder(r.id, |node| {
                node.clear_toggled();
                node.set_selected(selected);
            });
            if r.has_focus() {
                let color = theme::Tokens::get(ui.ctx()).popup_focus_ring();
                ui.painter().rect_stroke(r.rect, 3.0, egui::Stroke::new(1.5, color), egui::StrokeKind::Inside);
            }
            r
        })
    });
    let responses = row.inner;
    let tab_focused = focused == Some(responses[current].id);
    let step = ui.input_mut(|i| {
        if i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab) || (tab_focused && i.consume_key(Modifiers::NONE, Key::ArrowLeft)) {
            TABS.len() - 1
        } else if i.consume_key(Modifiers::CTRL, Key::Tab) || (tab_focused && i.consume_key(Modifiers::NONE, Key::ArrowRight)) {
            1
        } else {
            0
        }
    });
    let clicked = responses.iter().position(|r| r.clicked());
    if step != 0 || clicked.is_some() || (!d.focus_initialized && ui.is_visible()) {
        let next = clicked.unwrap_or((current + step) % TABS.len());
        d.tab = TABS[next].0.into();
        d.focus_initialized = true;
        ui.memory_mut(|m| {
            m.move_focus(egui::FocusDirection::None);
            m.request_focus_with_filter(responses[next].id, KEEP_TAB);
        });
        ui.ctx().request_repaint();
    }
    tab_focused
}

pub(super) fn tab_through_controls(ui: &egui::Ui) {
    let layer = ui.layer_id();
    let backwards =
        ui.input_mut(
            |i| {
                if i.consume_key(Modifiers::SHIFT, Key::Tab) { Some(true) } else { i.consume_key(Modifiers::NONE, Key::Tab).then_some(false) }
            },
        );
    let moved = ui.memory_mut(|m| {
        let focused = m.focused();
        if let Some(backwards) = backwards {
            let stops: Vec<_> = m.focus_candidates().iter().filter(|stop| stop.layer == layer).collect();
            let next = match (stops.iter().position(|stop| Some(stop.id) == focused), backwards) {
                (Some(index), true) => index.checked_sub(1).and_then(|index| stops.get(index)).or(stops.last()),
                (Some(index), false) => stops.get(index + 1).or(stops.first()),
                (None, true) => stops.last(),
                (None, false) => stops.first(),
            };
            if let Some(&next) = next {
                // Keep caret keys available from the first pass, before the text edit sets its filter.
                let filter = egui::EventFilter { horizontal_arrows: next.text, vertical_arrows: next.text, ..KEEP_TAB };
                let id = next.id;
                m.move_focus(egui::FocusDirection::None);
                m.request_focus_with_filter(id, filter);
                return true;
            }
        }
        if let Some(id) = focused
            && m.focus_candidates().iter().any(|stop| stop.layer == layer && stop.id == id)
        {
            // Keep Tab in egui input so the framework's window-wide traversal does not
            // pick a stop outside this window. Preserve arrow and Escape handling in fields.
            let filter = m.focus_lock_filter().unwrap_or_default();
            if !filter.tab {
                m.request_focus_with_filter(id, egui::EventFilter { tab: true, ..filter });
            }
        }
        false
    });
    if moved {
        ui.ctx().request_repaint();
    }
}
