//! An immutable checklist index. Row offsets are implicit in the dense code vector:
//! 0 = blank, 1 = excluded by other columns, 2.. = exact checklist identity.
use super::{AutoFilter, FilterCriterion, Sheet, Value, Workbook, values_include_blanks};
use std::collections::HashMap;
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicBool, Ordering},
};

#[derive(Hash, PartialEq, Eq)]
pub(super) enum Key {
    Number(u64),
    Text(Arc<str>),
    Bool(bool),
    Empty,
}

impl Key {
    pub(super) fn of(v: &Value) -> Option<Self> {
        match v {
            Value::Number(n) => Some(Self::Number(n.to_bits())),
            Value::Text(t) if t.len() <= 256 => Some(Self::Text(t.clone())),
            Value::Bool(b) => Some(Self::Bool(*b)),
            Value::Empty => Some(Self::Empty),
            _ => None,
        }
    }
}

struct Index {
    source: Weak<Workbook>,
    sheet: usize,
    col: u32,
    codes: Vec<u32>,
    ids: HashMap<String, u32>,
    integers: HashMap<u32, u32>,
    bytes: usize,
}

// Limit both the number of columns and their combined retained size.
const BUDGET: usize = 128 * 1024 * 1024;
static CACHE: Mutex<Vec<Arc<Index>>> = Mutex::new(Vec::new());

#[derive(Default)]
pub(super) struct Scan<'a> {
    cancel: Option<&'a AtomicBool>,
    index: Option<Index>,
    enabled: bool,
}
impl<'a> Scan<'a> {
    pub(super) fn new(wb: &Arc<Workbook>, sheet: usize, col: u32, af: &AutoFilter, cancel: Option<&'a AtomicBool>) -> Self {
        let supported = !af.criteria.iter().any(|(_, c)| matches!(c, FilterCriterion::Icon { .. }));
        Self {
            cancel,
            enabled: true,
            index: supported.then(|| Index {
                source: Arc::downgrade(wb),
                sheet,
                col,
                codes: Vec::new(),
                ids: HashMap::new(),
                integers: HashMap::new(),
                bytes: 0,
            }),
        }
    }
    pub(super) fn enabled(&self) -> bool {
        self.enabled
    }
    pub(super) fn cancelled(&self) -> bool {
        self.cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
    }
    pub(super) fn integer(&mut self, n: u32) {
        if let Some(idx) = self.index.as_mut() {
            let next = idx.next_code();
            idx.codes.push(*idx.integers.entry(n).or_insert(next));
            if idx.size() > BUDGET {
                self.index = None;
            }
        }
    }
    pub(super) fn discard(&mut self) {
        self.index = None;
    }
    pub(super) fn record(&mut self, id: Option<&str>, eligible: bool) {
        let Some(idx) = self.index.as_mut() else { return };
        let code = if !eligible {
            1
        } else if let Some(id) = id {
            // Mixed formula/constant and whitespace identities need the general matcher.
            if !id.starts_with("d:") {
                self.index = None;
                return;
            }
            if let Some(&code) = idx.ids.get(id) {
                code
            } else {
                let code = idx.next_code();
                idx.bytes += id.len();
                idx.ids.insert(id.to_owned(), code);
                code
            }
        } else {
            0
        };
        idx.codes.push(code);
        if idx.size() > BUDGET {
            self.index = None;
        }
    }
    pub(super) fn publish(self) {
        let Some(idx) = self.index else { return };
        let Ok(mut cache) = CACHE.lock() else { return };
        cache.retain(|old| old.source.strong_count() != 0 && !(old.source.ptr_eq(&idx.source) && old.sheet == idx.sheet && old.col == idx.col));
        while !cache.is_empty() && (cache.len() >= 3 || cache.iter().map(|x| x.size()).sum::<usize>() + idx.size() > BUDGET) {
            cache.remove(0);
        }
        cache.push(Arc::new(idx));
    }
}
impl Index {
    fn next_code(&self) -> u32 {
        (self.ids.len() + self.integers.len()) as u32 + 2
    }
    fn code(&self, id: &str) -> Option<u32> {
        if let Some(&code) = self.ids.get(id) {
            return Some(code);
        }
        let (raw, shown) = id.strip_prefix("d:n:")?.split_once(':')?;
        let n = raw.parse::<u32>().ok()?;
        if raw != shown || raw != n.to_string() {
            return None;
        }
        self.integers.get(&n).copied()
    }
    fn size(&self) -> usize {
        self.bytes + self.codes.capacity() * 4 + self.ids.capacity() * 40 + self.integers.capacity() * 12
    }
}

pub(super) struct Mask {
    hidden: Vec<u64>,
    len: usize,
}
impl Mask {
    pub(super) fn build(len: usize, mut hide: impl FnMut(usize) -> bool) -> Self {
        let mut hidden = vec![0u64; len.div_ceil(64)];
        for i in 0..len {
            if hide(i) {
                hidden[i / 64] |= 1u64 << (i % 64);
            }
        }
        Self { hidden, len }
    }

    pub(super) fn apply(self, sh: &mut Sheet, first: u32) {
        for i in 0..self.len {
            let row = first + i as u32;
            let hidden = self.hidden[i / 64] & (1u64 << (i % 64)) != 0;
            if hidden {
                sh.rows.entry(row).or_default().set_filter_hidden(true);
            } else if let Some(info) = sh.rows.get_mut(&row) {
                info.set_filter_hidden(false);
            }
        }
    }
}
pub(super) fn lookup(wb: &Arc<Workbook>, sheet: usize, col: u32, criterion: Option<&FilterCriterion>) -> Option<Mask> {
    let source = Arc::downgrade(wb);
    let idx = CACHE.lock().ok()?.iter().find(|x| x.sheet == sheet && x.col == col && x.source.ptr_eq(&source))?.clone();
    let af = wb.sheet(sheet)?.autofilter.as_ref()?;
    if idx.codes.len() != af.range.end.row.checked_sub(af.range.start.row)? as usize {
        return None;
    }
    let mut allowed = vec![criterion.is_none(); idx.next_code() as usize];
    allowed[1] = false;
    if let Some(crit) = criterion {
        let FilterCriterion::Values { values, identities, blanks } = crit else { return None };
        if identities.is_empty() && !values.is_empty() {
            return None;
        }
        allowed[0] = values_include_blanks(values, *blanks);
        for id in identities {
            allowed[idx.code(id)? as usize] = true;
        }
    }
    Some(Mask::build(idx.codes.len(), |i| !allowed[idx.codes[i] as usize]))
}
