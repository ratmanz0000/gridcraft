use super::{Calc, OpenCache, Workbook, prepare_open_calc};
use gridcraft_core::{CellRef, RangeRef, Value};
use gridcraft_model::{Cell, Formula};
use gridcraft_xlsx::Format;

fn stale_arrays() -> Workbook {
    let mut wb = Workbook::new();
    let sheet = wb.sheet_mut(0).unwrap();
    for index in 0..100 {
        let top = CellRef::new(index * 2, 0);
        let bottom = CellRef::new(index * 2 + 1, 0);
        let mut formula = Formula::new("SEQUENCE(2)");
        formula.dynamic = true;
        sheet.cells.set(top, Cell { value: Value::Number(99.), ..Cell::formula(formula) });
        sheet.spill_ranges.insert(top, RangeRef::new(top, bottom));
        if index != 0 {
            sheet.spill.insert(bottom, Value::Number(98.));
        }
    }
    wb
}

#[test]
fn forced_refresh_defers_arrays_and_replaces_even_complete_cached_results() {
    let mut wb = stale_arrays();
    let (calc, cached, repair) = prepare_open_calc(&mut wb, Format::Xlsx, OpenCache::Preview, |_| {});
    assert!(wb.opening_recalc);
    assert_eq!(calc.last_recalc_cells, 0);
    assert!(!cached && repair.is_empty());
    assert_eq!(wb.sheets[0].value(CellRef::new(3, 0)), Value::Number(98.));
    let (wb, _) = Calc::open_snapshot_with_changes(wb, Default::default(), cached, false, &repair).unwrap();
    assert!(!wb.opening_recalc);
    for row in [1, 3] {
        assert_eq!(wb.sheets[0].value(CellRef::new(row, 0)), Value::Number(2.));
    }
}

#[test]
fn invalid_array_cache_is_never_exposed_as_a_preview() {
    let mut wb = stale_arrays();
    let (_, cached, _) = prepare_open_calc(&mut wb, Format::Xlsx, OpenCache::Invalid, |_| {});
    assert!(!wb.opening_recalc && !cached);
    assert_eq!(wb.sheets[0].value(CellRef::new(3, 0)), Value::Number(2.));
}
