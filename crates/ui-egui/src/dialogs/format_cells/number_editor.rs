//! Localized draft and canonical undo history adapted from GridCraft PR #5136.
use crate::i18n::Language;
#[derive(Clone, Debug, Default)]
pub(crate) struct NumberEditor {
    draft: Option<String>,
    cursor: Option<(usize, usize)>,
    history: Vec<(String, String)>,
    history_cursor: Option<usize>,
    language: Option<Language>,
}
impl NumberEditor {
    pub(super) fn edit(&mut self, ui: &mut egui::Ui, lang: Language, label: egui::Id, code: &mut String) -> bool {
        let locale = lang.format_locale();
        if self.language != Some(lang) || self.history_cursor.and_then(|i| self.history.get(i)).is_none_or(|(_, stored)| stored != code.as_str()) {
            *self = Self { language: Some(lang), history: vec![(locale.display(code), code.clone())], history_cursor: Some(0), ..Self::default() };
        }
        let previous_shown = self.draft.clone().unwrap_or_else(|| locale.display(code));
        let mut shown = previous_shown.clone();
        let (undo, redo) = ui.input(|input| {
            input.events.iter().fold((false, false), |(undo, redo), event| match event {
                egui::Event::Key { key: egui::Key::Z, pressed: true, modifiers, .. }
                    if modifiers.matches_logically(egui::Modifiers::SHIFT | egui::Modifiers::COMMAND) =>
                {
                    (undo, true)
                }
                egui::Event::Key { key: egui::Key::Z, pressed: true, modifiers, .. } if modifiers.matches_logically(egui::Modifiers::COMMAND) => {
                    (true, redo)
                }
                egui::Event::Key { key: egui::Key::Y, pressed: true, modifiers, .. } if modifiers.matches_logically(egui::Modifiers::COMMAND) => {
                    (undo, true)
                }
                _ => (undo, redo),
            })
        });
        let output = egui::TextEdit::singleline(&mut shown)
            .id(egui::Id::unique("gridcraft.format_cells.number_code"))
            .desired_width(ui.available_width())
            .show(ui);
        let changed = output.response.changed();
        let cursor = output.cursor_range.map(|range| (usize::from(range.secondary.index), usize::from(range.primary.index)));
        output.response.response.clone().labelled_by(label);
        if changed {
            let history_index = if undo {
                self.history_cursor.and_then(|current| self.history[..current].iter().rposition(|(draft, _)| draft == &shown))
            } else if redo {
                self.history_cursor.and_then(|current| {
                    self.history.get(current + 1..)?.iter().position(|(draft, _)| draft == &shown).map(|offset| current + offset + 1)
                })
            } else {
                None
            };
            if let Some(index) = history_index {
                *code = self.history[index].1.clone();
                self.history_cursor = Some(index);
            } else {
                if let Some(current) = self.history_cursor {
                    self.history.truncate(current + 1);
                }
                *code = locale.canonical_edit_from(&shown, code, &previous_shown, self.cursor);
                self.history.push((shown.clone(), code.clone()));
                self.history_cursor = Some(self.history.len() - 1);
                // Keep this alongside egui's 100-entry TextEdit undo stack.
                if self.history.len() > 100 {
                    self.history.remove(0);
                    self.history_cursor = self.history_cursor.map(|current| current.saturating_sub(1));
                }
            }
        }
        self.draft = Some(shown);

        self.cursor = cursor;
        changed
    }
}
