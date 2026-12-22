//! Adapted from storytold/gridcraft#1928. Only explicit local operations can fan out.
use super::{CommandSpec, EngineError, Json, Result, Session};
use std::sync::Arc;

pub(super) fn repeatable(id: &str, p: &Json) -> bool {
    if p.get("sheet").is_some() || ["cell", "range", "to"].iter().any(|key| p.get(*key).and_then(Json::as_str).is_some_and(|a| a.contains('!'))) {
        return false;
    }
    matches!(
        id,
        "cell.set"
            | "range.setValues"
            | "range.fill"
            | "edit.autoFill"
            | "edit.fillDown"
            | "edit.fillLeft"
            | "edit.fillRight"
            | "edit.fillUp"
            | "edit.fillSeries"
            | "edit.clearAll"
            | "edit.clearContents"
            | "edit.clearFormats"
            | "edit.clearComments"
            | "edit.clearHyperlinks"
            | "edit.paste"
            | "edit.pasteSpecial"
            | "home.bold"
            | "home.italic"
            | "home.underline"
            | "home.doubleUnderline"
            | "home.fontSize"
            | "home.fontName"
            | "home.fontColor"
            | "home.fillColor"
            | "home.borders"
            | "home.drawBorder"
            | "home.formatCells"
            | "home.numberFormat"
            | "home.cellStyle"
            | "home.alignTop"
            | "home.alignBottom"
            | "home.alignMiddle"
            | "home.alignLeft"
            | "home.alignRight"
            | "home.alignCenter"
            | "home.wrapText"
            | "home.strikethrough"
            | "home.superscript"
            | "home.subscript"
            | "home.shrinkToFit"
            | "home.orientation"
            | "home.increaseIndent"
            | "home.decreaseIndent"
            | "home.increaseFontSize"
            | "home.decreaseFontSize"
            | "home.increaseDecimal"
            | "home.decreaseDecimal"
            | "home.percent"
            | "home.comma"
            | "home.accounting"
            | "home.mergeCells"
            | "home.mergeAcross"
            | "home.mergeCenter"
            | "home.unmergeCells"
            | "home.rowHeight"
            | "home.columnWidth"
            | "home.autofitRowHeight"
            | "home.autofitColumnWidth"
            | "home.hideRows"
            | "home.hideColumns"
            | "home.unhideRows"
            | "home.unhideColumns"
            | "home.insertRows"
            | "home.deleteRows"
            | "home.insertColumns"
            | "home.deleteColumns"
            | "home.insertCells"
            | "home.deleteCells"
    )
}

impl Session {
    pub(super) fn run_sheet_group(&mut self, spec: &CommandSpec, p: &Json) -> Result<Json> {
        let d = self.doc()?;
        let home = d.wb.active_sheet();
        let targets = d.grouped.clone();
        let selection = d.selection.clone();
        let requests = self.ui_requests.len();
        let paste = matches!(spec.id, "edit.paste" | "edit.pasteSpecial");
        if paste && self.clipboard.as_ref().is_some_and(|c| c.cut) {
            return Err(EngineError::Disabled(spec.id.into(), "Ungroup sheets before pasting cut cells.".into()));
        }
        let clipboard = paste.then(|| self.clipboard.clone());
        let result = self.grouped(spec.label, |s| {
            let first = (spec.run)(s, p)?;
            // Opening a dialog is not an edit.
            if s.ui_requests.len() != requests {
                return Ok(first);
            }
            let after = s.doc()?.selection.clone();
            for target in targets.into_iter().filter(|&i| i != home) {
                if let Some(c) = &clipboard {
                    s.clipboard = c.clone();
                }
                let d = s.doc_mut()?;
                Arc::make_mut(&mut d.wb).set_active_sheet(target);
                d.selection = selection.clone();
                if let Err(why) = (spec.enabled)(s) {
                    return Err(EngineError::Disabled(spec.id.into(), why));
                }
                (spec.run)(s, p)?;
                if s.ui_requests.len() != requests {
                    return Err(EngineError::Other("Ungroup sheets to confirm this operation.".into()));
                }
            }
            let d = s.doc_mut()?;
            d.wb.set_active_sheet(home);
            d.selection = after;
            Ok(first)
        });
        if result.is_err() {
            self.ui_requests.truncate(requests);
            if let Some(c) = clipboard {
                self.clipboard = c;
            }
        }
        result
    }
}
