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

fn level(wb: &Workbook, exprs: &Expressions, settled: &HashMap<Key, Value>, jobs: &mut [Job<'_>], threads: usize) -> bool {
    let chunk_size = jobs.len().div_ceil(threads);
    thread::scope(|scope| {
        let mut workers = Vec::new();
        let mut complete = true;
        for chunk in jobs.chunks_mut(chunk_size) {
            let worker = thread::Builder::new().name("gridcraft-arithmetic".into()).stack_size(2 * 1024 * 1024).spawn_scoped(scope, move || {
                let mut reader = Reader { wb, dirty: exprs, settled, blocked: false };
                for job in chunk {
                    reader.blocked = false;
                    let mut ev = Evaluator::new(&mut reader, job.key.0, job.key.1);
                    if let Value::Number(x) = ev.value_root(job.expr)
                        && !reader.blocked
                    {
                        job.result = Some(x);
                    }
                }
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

pub(super) fn precalculate(wb: &Workbook, dirty: &[Key], exprs: &Expressions, results: &mut HashMap<Key, Value>) {
    if exprs.len() < MIN_LEVEL {
        return;
    }
    let threads = thread::available_parallelism().map_or(1, |n| n.get().min(4));
    if threads < 2 {
        return;
    }
    for batch in dirty.chunks(MAX_BATCH) {
        let mut jobs = Vec::new();
        for &key in batch {
            let Some(expr) = exprs.get(&key) else { continue };
            if arithmetic(expr, 24) && wb.sheet(key.0).and_then(|s| s.cell(key.1)).and_then(|c| c.formula.as_ref()).is_some_and(|f| f.array.is_none())
            {
                jobs.push(Job { key, expr, result: None });
            }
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
