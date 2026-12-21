//! A copied expression with only same-row inputs and fixed lookup ranges.
//! Keep one sample per column for the duration of a single sheet rebuild.
use super::{Area, HashMap, Key};
use gridcraft_formula::{BinOp, Expr, RefKind, SheetSel, adjust::shift_relative, print};
use gridcraft_model::Formula;

#[derive(Default)]
pub(super) struct Templates {
    columns: HashMap<u32, Option<Template>>,
}

struct Template {
    // Byte offsets of the variable row numbers in the canonical row-1 text.
    first: String,
    slots: Vec<usize>,
    areas: Vec<Area>,
}

impl Templates {
    pub(super) fn lookup(&self, k: Key, f: &Formula) -> Option<(Vec<Area>, bool)> {
        if f.expr.is_some() || f.dynamic || f.array.is_some() {
            return None;
        }
        let t = self.columns.get(&k.1.col)?.as_ref()?;
        if !t.matches(&f.text, k.1.row) {
            return None;
        }
        let mut areas = t.areas.clone();
        for a in &mut areas {
            if a.sheet == k.0 {
                a.range.start.row = k.1.row;
                a.range.end.row = k.1.row;
            }
        }
        Some((areas, false))
    }

    pub(super) fn observe(&mut self, k: Key, f: &Formula, areas: &[Area]) {
        // Cap both memory and the extra parsing cost on irregular sheets.
        if f.expr.is_some() || f.dynamic || f.array.is_some() || f.text.len() > 512 || self.columns.len() >= 256 {
            return;
        }
        self.columns.entry(k.1.col).or_insert_with(|| {
            if !f.text.starts_with("IF(") && !f.text.starts_with("VLOOKUP(") {
                return None;
            }
            f.with_expr(|e| Template::compile(k, e, areas)).flatten().filter(|t| t.matches(&f.text, k.1.row))
        });
    }
}

impl Template {
    fn compile(k: Key, e: &Expr, areas: &[Area]) -> Option<Self> {
        let row = k.1.row;
        let mut valid = true;
        e.walk(&mut |node| {
            valid &= match node {
                Expr::Number(_) | Expr::Text(_) | Expr::Bool(_) | Expr::Paren(_) => true,
                Expr::Call(name, _) => matches!(name.as_str(), "IF" | "VLOOKUP"),
                Expr::Binary(op, _, _) => !matches!(op, BinOp::Range | BinOp::Union | BinOp::Intersect),
                Expr::Ref(r) => match (&r.sheet, &r.kind) {
                    (SheetSel::Current, RefKind::Cell(a)) => a.row == row && !a.row_abs,
                    (SheetSel::Named(_), RefKind::Cell(a)) => a.row_abs,
                    (SheetSel::Named(_), RefKind::Range(a, b)) => a.row_abs && b.row_abs,
                    _ => false,
                },
                _ => false,
            }
        });
        // A named reference may point back to this very sheet. Never move it.
        if !valid || areas.iter().any(|a| a.sheet == k.0 && (!a.range.is_single() || a.range.start.row != row)) {
            return None;
        }
        let mut same_sheet = false;
        e.walk(&mut |node| {
            if let Expr::Ref(r) = node
                && matches!(r.sheet, SheetSel::Named(_))
                && areas.iter().any(|a| a.sheet == k.0 && a.range == r.range())
            {
                same_sheet = true;
            }
        });
        if same_sheet {
            return None;
        }
        // Derive placeholder positions from the formula printer, never from
        // digit runs in strings, sheet names, external IDs or numeric constants.
        let first = print(&shift_relative(e.clone(), -i64::from(row), 0));
        let second = print(&shift_relative(e.clone(), 1 - i64::from(row), 0));
        if first.len() != second.len() {
            return None;
        }
        let mut slots = Vec::new();
        for (i, (a, b)) in first.bytes().zip(second.bytes()).enumerate() {
            if a != b {
                if (a, b) != (b'1', b'2') {
                    return None;
                }
                slots.push(i);
            }
        }
        if slots.is_empty() {
            return None;
        }
        Some(Self { first, slots, areas: areas.to_vec() })
    }

    fn matches(&self, text: &str, row: u32) -> bool {
        let Some(number) = row.checked_add(1) else { return false };
        let mut rest = text.as_bytes();
        let mut start = 0;
        for &slot in &self.slots {
            let Some(next) = rest.strip_prefix(&self.first.as_bytes()[start..slot]) else { return false };
            rest = next;
            if rest.first() == Some(&b'0') {
                return false;
            }
            let mut value = 0u32;
            while let Some(&digit) = rest.first().filter(|d| d.is_ascii_digit()) {
                value = value.saturating_mul(10).saturating_add(u32::from(digit - b'0'));
                if value > number {
                    return false;
                }
                rest = &rest[1..];
            }
            if value != number {
                return false;
            }
            start = slot + 1;
        }
        rest == &self.first.as_bytes()[start..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::precedents;
    use gridcraft_core::{CellRef, RangeRef};
    use gridcraft_model::Workbook;

    #[test]
    fn copied_dependencies_follow_only_row_operands() {
        let wb = Workbook::new();
        let mut cache = Templates::default();
        let at = |row| (0, CellRef::new(row, 5));
        let sample = Formula { text: "IF(A9>9,B9*A9,0)".into(), expr: None, array: None, dynamic: false };
        let areas = precedents(&wb, 0, &sample.expr().unwrap()).0;
        cache.observe(at(8), &sample, &areas);
        let mut next = sample.clone();
        next.text = "IF(A10>9,B10*A10,0)".into();
        let expected = precedents(&wb, 0, &next.expr().unwrap());
        assert_eq!(cache.lookup(at(9), &next), Some(expected));
        for text in ["IF(A10>10,B10*A10,0)", "IF(A10>9,B9*A10,0)", "IF(A10>9,C10*A10,0)"] {
            next.text = text.into();
            assert!(cache.lookup(at(9), &next).is_none());
        }
        next.text = "IF(A10>9,Sheet1!$A$10,0)".into();
        assert!(Template::compile(at(9), &next.expr().unwrap(), &[Area { sheet: 0, range: RangeRef::cell(CellRef::new(9, 0)) }]).is_none());
    }
}
