//! Dedicated profiling binary. Keep allocator hooks out of timing tests and apps.
//! The driver samples at quiet boundaries. Concurrent calls can span intervals.
#[path = "sync_qa.rs"]
#[allow(dead_code)]
mod device;
use serde_json::{json, Value};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct Meter;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static TOTAL: AtomicUsize = AtomicUsize::new(0);
#[global_allocator]
static ALLOC: Meter = Meter;

fn added(n: usize) {
    let live = LIVE.fetch_add(n, Relaxed) + n;
    PEAK.fetch_max(live, Relaxed);
    TOTAL.fetch_add(n, Relaxed);
}

// SAFETY: every request is forwarded to System using its original pointer,
// layout and size. Bookkeeping uses only atomics, never the allocator.
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            added(layout.size());
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            LIVE.fetch_sub(layout.size(), Relaxed);
            added(new_size);
        }
        p
    }
}

fn snapshot() -> Value {
    let live = LIVE.load(Relaxed);
    let peak = PEAK.swap(live, Relaxed);
    let total = TOTAL.swap(0, Relaxed);
    // SAFETY: SQLite's process-wide counters have no pointer arguments.
    let (sqlite, high) = unsafe {
        (
            rusqlite::ffi::sqlite3_memory_used(),
            rusqlite::ffi::sqlite3_memory_highwater(1),
        )
    };
    json!({"rustLive":live,"rustPeak":peak,"allocated":total,"sqliteLive":sqlite,"sqlitePeak":high})
}
fn main() {
    device::run(Some(snapshot))
}
