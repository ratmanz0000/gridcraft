//! A blank sheet cannot affect direct references to an existing sheet.
//! Keep the proof conservative: names, spans, unresolved local sheets,
//! volatile and indirect calls take the normal structural path.
use super::{Calc, Expr, Workbook, templates};
use gridcraft_formula::SheetSel;

pub(super) fn stable(wb: &Workbook, expr: &Expr) -> bool {
    let mut safe = true;
    expr.walk(&mut |node| {
        safe &= match node {
            Expr::Ref(r) => match &r.sheet {
                SheetSel::Current => true,
                // Brackets are illegal in local sheet names.
                SheetSel::Named(n) => n.contains('[') || wb.sheet_index(n).is_some(),
                SheetSel::Span(..) => false,
            },
            Expr::Call(name, _) => matches!(name.as_str(), "VLOOKUP" | "IF" | "SUM" | "SEQUENCE" | "AVERAGE" | "COUNT" | "MAX" | "MIN"),
            Expr::Name(_) | Expr::Invoke(..) | Expr::Struct(_) => false,
            _ => true,
        };
    });
    safe
}

impl Calc {
    /// Count indexed formulas, including Python result anchors.
    pub fn formula_count(&self) -> usize {
        self.graph.nodes.len()
    }

    /// Called only for a pure blank insertion. A middle insertion may keep
    /// results, but sheet-indexed keys must still be rebuilt before use.
    pub fn blank_insert_keeps_values(&self, old: &Workbook, new: &Workbook, at: usize) -> bool {
        if at > old.sheets.len() || new.sheets.len() != old.sheets.len() + 1 || old.calc.iterative {
            return false;
        }
        if !old.opening_recalc {
            return self.stable_sheet_count == Some(old.sheets.len());
        }
        // A pending import has no published graph yet. Check each distinct
        // copied structure once; template slots vary only in local row numbers.
        for (si, sheet) in old.sheets.iter().enumerate() {
            let mut copies = templates::Templates::default();
            for (at, cell) in sheet.cells.iter() {
                let Some(f) = cell.formula.as_deref() else { continue };
                if copies.lookup((si, at), f).is_some() {
                    continue;
                }
                if f.with_expr(|e| stable(old, e)) != Some(true) {
                    return false;
                }
                copies.observe((si, at), f, &[]);
            }
        }
        true
    }

    /// Appending preserves every key in the graph. The caller guarantees
    /// that the only workbook change is insertion of the empty sheet.
    pub fn try_insert_blank_sheet(&mut self, old: &Workbook, new: &mut Workbook, at: usize) -> bool {
        if old.opening_recalc || at != old.sheets.len() || !self.blank_insert_keeps_values(old, new, at) {
            return false;
        }
        self.stable_sheet_count = Some(new.sheets.len());
        self.last_recalc_cells = 0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gridcraft_core::{CellRef, Value};
    use gridcraft_model::{Cell, Formula, Sheet};
    use std::sync::Arc;

    fn sample(text: &str) -> (Workbook, Calc) {
        let mut wb = Workbook::new();
        let sheet = wb.sheet_mut(0).unwrap();
        sheet.set_value(CellRef::new(0, 0), Value::Number(3.));
        sheet.cells.set(CellRef::new(0, 1), Cell::formula(Formula::new(text)));
        let mut calc = Calc::new();
        calc.rebuild(&wb);
        (wb, calc)
    }

    #[test]
    fn append_preserves_dependencies_but_middle_needs_remap() {
        let (old, mut calc) = sample("A1*2");
        let mut new = old.clone();
        new.sheets.insert(0, Arc::new(Sheet::new("Second")));
        assert!(calc.blank_insert_keeps_values(&old, &new, 0));
        assert!(!calc.try_insert_blank_sheet(&old, &mut new, 0));
        new.sheets.swap(0, 1);
        assert!(calc.try_insert_blank_sheet(&old, &mut new, 1));
        new.sheet_mut(0).unwrap().set_value(CellRef::new(0, 0), Value::Number(7.));
        calc.cells_changed(&mut new, &[(0, CellRef::new(0, 0))]);
        assert_eq!(new.sheet(0).unwrap().value(CellRef::new(0, 1)), Value::Number(14.));
    }

    #[test]
    fn order_sensitive_formulas_require_structural_calculation() {
        for text in ["SHEETS()", "SHEET()", "SUM(Sheet1:Second!A1)", "Second!A1", "MyName", "INDIRECT(A1)"] {
            let (mut old, calc) = sample(text);
            let mut new = old.clone();
            new.sheets.push(Arc::new(Sheet::new("Second")));
            assert!(!calc.blank_insert_keeps_values(&old, &new, 1), "{text}");
            old.opening_recalc = true;
            assert!(!calc.blank_insert_keeps_values(&old, &new, 1), "{text}");
        }
    }
}
