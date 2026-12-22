//! Opt-in single-thread diagnostic counters. Static labels only. Nested
//! spans are inclusive. No user data, file names, SQL or payloads.
use std::{cell::RefCell, collections::BTreeMap, time::Instant};

#[derive(Default, Debug)]
pub struct Measurement {
    pub calls: usize,
    pub allocations: usize,
    pub micros: u128,
    pub units: usize,
}
pub type Report = BTreeMap<&'static str, Measurement>;
struct Session {
    bytes: fn() -> usize,
    report: Report,
}
thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

pub fn start(bytes: fn() -> usize) {
    SESSION.with(|s| {
        assert!(s
            .replace(Some(Session {
                bytes,
                report: Report::new()
            }))
            .is_none())
    });
}
pub fn finish() -> Report {
    SESSION.with(|s| s.take().expect("no active profile").report)
}

pub fn count(name: &'static str, units: usize) {
    SESSION.with_borrow_mut(|s| {
        if let Some(s) = s {
            let row = s.report.entry(name).or_default();
            row.calls += 1;
            row.units += units;
        }
    })
}

#[must_use]
pub struct Span(&'static str, Instant, usize);
pub fn span(name: &'static str) -> Option<Span> {
    SESSION.with_borrow(|s| s.as_ref().map(|s| Span(name, Instant::now(), (s.bytes)())))
}
impl Drop for Span {
    fn drop(&mut self) {
        let micros = self.1.elapsed().as_micros();
        SESSION.with_borrow_mut(|s| {
            if let Some(s) = s {
                let bytes = (s.bytes)().saturating_sub(self.2);
                let row = s.report.entry(self.0).or_default();
                row.calls += 1;
                row.allocations += bytes;
                row.micros += micros;
            }
        });
    }
}
