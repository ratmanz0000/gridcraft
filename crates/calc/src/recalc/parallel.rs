//! Evaluate wide levels of scalar arithmetic without sharing mutable pass state.
//! Unresolved dependencies, cycles and anything outside the scalar subset are
//! handled by PassHost in the original order, including volatile RNG draws.

use super::{CellRef, Evaluator, Expr, HashMap, Host, Key, Value, Workbook};
use gridcraft_formula::{BinOp, RefKind, Reference, SheetSel, UnOp};
use std::sync::Arc;
use std::thread;

type Expressions = HashMap<Key, Arc<Expr>>;
const MIN_LEVEL: usize = 4_096;
const MAX_BATCH: usize = 131_072;
const MAX_LEVELS: usize = 4;

/// Limit the shape check as well as the evaluator. Flat operator chains can have
/// thousands of nodes on their left spine and stay on the ordinary iterative path.
fn arithmetic(expr: &Expr, depth: u8) -> bool {
    if depth == 0 {
        return false;
    }
    match expr {
        Expr::Number(_) | Expr::Ref(Reference { sheet: SheetSel::Current, kind: RefKind::Cell(_) }) => true,
        Expr::Paren(x) | Expr::Unary(UnOp::Plus | UnOp::Neg | UnOp::Percent, x) => arithmetic(x, depth - 1),
        Expr::Binary(BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Pow, a, b) => arithmetic(a, depth - 1) && arithmetic(b, depth - 1),
        _ => false,
    }
}

struct Reader<'a> {
    wb: &'a Workbook,
    dirty: &'a Expressions,
    settled: &'a HashMap<Key, Value>,
    blocked: bool,
}

impl Host for Reader<'_> {
    fn workbook(&self) -> &Workbook {
        self.wb
    }

    fn cell_value(&mut self, sheet: usize, cell: CellRef) -> Value {
        let key = (sheet, cell);
        let value = if self.dirty.contains_key(&key) {
            // Never consult a saved value for a dirty cell, even in a cycle.
            self.settled.get(&key)
        } else {
            // A populated numeric cell cannot be overwritten by a subsequent spill.
            // A blank or spill child, on the other hand, may change in this pass.
            self.wb.sheet(sheet).and_then(|sh| sh.cell(cell)).map(|c| &c.value)
        };
        if let Some(Value::Number(x)) = value {
            return Value::Number(*x);
        }
        self.blocked = true;
        Value::Empty
    }

    fn now_serial(&self) -> f64 {
        0.0
    }

    fn random(&mut self) -> f64 {
        self.blocked = true;
        0.0
    }

    fn stack_exhausted(&mut self) {
        self.blocked = true;
    }
}

struct Job<'a> {
    key: Key,
    expr: &'a Expr,
    result: Option<f64>,
}

// A copied arithmetic formula needs only two dense columns of operands.
// Accept simple same-row references and numeric literals. Everything else
// keeps the normal evaluator, including coercions, errors and spill reads.
#[derive(Clone, Copy, PartialEq)]
enum Input {
    Column(u32),
    Literal(u64),
}

impl Input {
    fn of(expr: &Expr, row: u32) -> Option<Self> {
        match expr {
            Expr::Number(n) => Some(Self::Literal(n.to_bits())),
            Expr::Ref(Reference { sheet: SheetSel::Current, kind: RefKind::Cell(a) }) if a.row == row => Some(Self::Column(a.col)),
            _ => None,
        }
    }

    fn number(self, reader: &mut Reader<'_>, key: Key) -> Option<f64> {
        match self {
            Self::Literal(bits) => Some(f64::from_bits(bits)),
            Self::Column(col) => match reader.cell_value(key.0, CellRef::new(key.1.row, col)) {
                Value::Number(n) => Some(n),
                _ => None,
            },
        }
    }
}

fn family(job: &Job<'_>) -> Option<(BinOp, Input, Input)> {
    let Expr::Binary(op @ (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div), a, b) = job.expr else { return None };
    Some((*op, Input::of(a, job.key.1.row)?, Input::of(b, job.key.1.row)?))
}

const MIN_RUN: usize = 32;

// Input is row-major. Only reorder the private jobs, never the dirty queue.
// Stable grouping keeps rows ascending, including after a dependency barrier.
fn group_columns(jobs: &mut [Job<'_>]) {
    for sheet in jobs.chunk_by_mut(|a, b| a.key.0 == b.key.0) {
        if sheet.len() < MIN_RUN || sheet.is_sorted_by_key(|job| job.key.1.col) {
            continue;
        }
        let first = sheet[0].key.1.row;
        if sheet.last().is_some_and(|job| job.key.1.row >= first + MIN_RUN as u32 - 1) {
            sheet.sort_by_key(|job| job.key.1.col);
        }
    }
}

fn evaluate_chunk(reader: &mut Reader<'_>, mut jobs: &mut [Job<'_>]) {
    const MAX_RUN: usize = 4096;
    let mut left = Vec::new();
    let mut right = Vec::new();
    while let Some(first) = jobs.first() {
        let mut len = 1;
        let shape = family(first);
        if shape.is_some() {
            for next in jobs.iter().take(MAX_RUN).skip(1) {
                if next.key.0 != first.key.0
                    || next.key.1.col != first.key.1.col
                    || next.key.1.row != first.key.1.row + len as u32
                    || family(next) != shape
                {
                    break;
                }
                len += 1;
            }
        }
        let (run, rest) = jobs.split_at_mut(len);
        jobs = rest;
        if len >= MIN_RUN
            && let Some((op, a, b)) = shape
        {
            left.clear();
            right.clear();
            reader.blocked = false;
            for job in run.iter() {
                let (Some(x), Some(y)) = (a.number(reader, job.key), b.number(reader, job.key)) else { break };
                left.push(x);
                right.push(y);
            }
            if left.len() == len && !reader.blocked {
                for ((job, &x), &y) in run.iter_mut().zip(&left).zip(&right) {
                    let value = match op {
                        BinOp::Add => gridcraft_core::arith::snap_add(x, y),
                        BinOp::Sub => gridcraft_core::arith::snap_add(x, -y),
                        BinOp::Mul => x * y,
                        BinOp::Div if y != 0.0 => x / y,
                        _ => continue,
                    };
                    if let Value::Number(n) = Value::number(value) {
                        job.result = Some(n);
                    }
                }
                continue;
            }
        }
        for job in run {
            reader.blocked = false;
            let mut ev = Evaluator::new(reader, job.key.0, job.key.1);
            if let Value::Number(n) = ev.value_root(job.expr)
                && !reader.blocked
            {
                job.result = Some(n);
            }
        }
    }
}

fn level(wb: &Workbook, exprs: &Expressions, settled: &HashMap<Key, Value>, jobs: &mut [Job<'_>], threads: usize) -> bool {
    let chunk_size = jobs.len().div_ceil(threads);
    thread::scope(|scope| {
        let mut workers = Vec::new();
        let mut complete = true;
        for chunk in jobs.chunks_mut(chunk_size) {
            let worker = thread::Builder::new().name("gridcraft-arithmetic".into()).stack_size(2 * 1024 * 1024).spawn_scoped(scope, move || {
                let mut reader = Reader { wb, dirty: exprs, settled, blocked: false };
                evaluate_chunk(&mut reader, chunk);
            });
            match worker {
                Ok(handle) => workers.push(handle),
                Err(_) => {
                    complete = false;
                    break;
                }
            }
        }
        // Join every started worker, including after a failed spawn. Never publish
        // a partial level if a worker failed.
        for handle in workers {
            complete &= handle.join().is_ok();
        }
        complete
    })
}

pub(super) fn precalculate(wb: &Workbook, dirty: &[Key], exprs: &Expressions, results: &mut HashMap<Key, Value>, cancelled: &dyn Fn() -> bool) {
    if exprs.len() < MIN_LEVEL {
        return;
    }
    let threads = thread::available_parallelism().map_or(1, |n| n.get().min(4));
    if threads < 2 {
        return;
    }
    for batch in dirty.chunks(MAX_BATCH) {
        if cancelled() {
            return;
        }
        let mut jobs = Vec::new();
        for &key in batch {
            let Some(expr) = exprs.get(&key) else { continue };
            if arithmetic(expr, 24) && wb.sheet(key.0).and_then(|s| s.cell(key.1)).and_then(|c| c.formula.as_ref()).is_some_and(|f| f.array.is_none())
            {
                jobs.push(Job { key, expr, result: None });
            }
        }
        if jobs.len() >= MIN_LEVEL {
            group_columns(&mut jobs);
        }
        for _ in 0..MAX_LEVELS {
            let before = jobs.len();
            if before < MIN_LEVEL || !level(wb, exprs, results, &mut jobs, threads) {
                break;
            }
            // Visibility changes only at this barrier; the order workers finish in
            // cannot affect any read or the insertion order of the results.
            jobs.retain(|job| {
                if let Some(x) = job.result {
                    results.insert(job.key, Value::Number(x));
                    false
                } else {
                    true
                }
            });
            if jobs.len() == before {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CellRef, Expressions, HashMap, Job, Value, Workbook, arithmetic, level};
    use gridcraft_model::Cell;
    use std::sync::Arc;

    #[test]
    fn interleaved_columns_form_dense_runs_without_crossing_sheets() -> Result<(), String> {
        let expr = gridcraft_formula::parse("1+2").map_err(|e| e.to_string())?;
        let mut jobs = Vec::new();
        for sheet in 0..2 {
            for row in 0..1024 {
                for col in 0..4 {
                    jobs.push(Job { key: (sheet, CellRef::new(row, col)), expr: &expr, result: None });
                }
            }
        }
        let pairs = |jobs: &[Job<'_>]| {
            jobs.windows(2)
                .filter(|pair| {
                    let (a, b) = (pair[0].key, pair[1].key);
                    a.0 == b.0 && a.1.col == b.1.col && a.1.row + 1 == b.1.row
                })
                .count()
        };
        assert_eq!(pairs(&jobs), 0);
        super::group_columns(&mut jobs);
        assert_eq!(pairs(&jobs), 8 * 1023);
        assert!(jobs.is_sorted_by_key(|j| (j.key.0, j.key.1.col, j.key.1.row)));
        Ok(())
    }

    #[test]
    fn copied_arithmetic_keeps_scalar_rounding_and_defers_zero_divisors() -> Result<(), String> {
        let mut wb = Workbook::new();
        let sh = wb.sheet_mut(0).ok_or("no sheet")?;
        let mut exprs = Expressions::default();
        let mut keys = Vec::new();
        for row in 0..128 {
            sh.set_cell(CellRef::new(row, 0), Cell::value(Value::Number(1.0)));
            sh.set_cell(CellRef::new(row, 1), Cell::value(Value::Number(if row == 20 { 0.0 } else { 1.0 + f64::EPSILON })));
            let key = (0, CellRef::new(row, 2));
            let n = row + 1;
            let op = if row < 64 { "/" } else { "-" };
            let expr = gridcraft_formula::parse(&format!("A{n}{op}B{n}")).map_err(|e| e.to_string())?;
            exprs.insert(key, Arc::new(expr));
            keys.push(key);
        }
        let mut jobs: Vec<_> = keys.iter().filter_map(|key| exprs.get(key).map(|expr| Job { key: *key, expr, result: None })).collect();
        assert!(level(&wb, &exprs, &HashMap::default(), &mut jobs, 2));
        assert_eq!(jobs[20].result, None);
        assert_eq!(jobs[32].result, Some(1.0 / (1.0 + f64::EPSILON)));
        assert_eq!(jobs[80].result, Some(0.0));
        Ok(())
    }

    #[test]
    fn workers_do_not_read_pending_cached_values_or_cycles() -> Result<(), String> {
        let mut wb = Workbook::new();
        let sh = wb.sheet_mut(0).ok_or("missing sheet")?;
        sh.set_cell(CellRef::new(0, 0), Cell::value(Value::Number(3.0)));
        sh.set_cell(CellRef::new(0, 1), Cell::value(Value::Number(99.0)));
        let mut exprs = Expressions::default();
        for (col, text) in [(1, "A1*2"), (2, "B1+1"), (3, "D1+1")] {
            let expr = gridcraft_formula::parse(text).map_err(|e| e.to_string())?;
            assert!(arithmetic(&expr, 24));
            exprs.insert((0, CellRef::new(0, col)), Arc::new(expr));
        }
        for text in ["RAND()", "SEQUENCE(2)", "A1:A2", "INDIRECT(\"A1\")"] {
            assert!(!arithmetic(&gridcraft_formula::parse(text).map_err(|e| e.to_string())?, 24));
        }
        for workers in [1, 2, 4] {
            let mut results = HashMap::default();
            for _ in 0..2 {
                let mut jobs: Vec<_> = exprs.iter().map(|(&key, expr)| Job { key, expr, result: None }).collect();
                assert!(level(&wb, &exprs, &results, &mut jobs, workers));
                if results.is_empty() {
                    assert_eq!(jobs.iter().filter(|job| job.result.is_some()).count(), 1);
                }
                for job in jobs {
                    if let Some(x) = job.result {
                        results.insert(job.key, Value::Number(x));
                    }
                }
            }
            assert_eq!(results.get(&(0, CellRef::new(0, 1))), Some(&Value::Number(6.0)));
            assert_eq!(results.get(&(0, CellRef::new(0, 2))), Some(&Value::Number(7.0)));
            assert!(!results.contains_key(&(0, CellRef::new(0, 3))));
        }
        Ok(())
    }
}
