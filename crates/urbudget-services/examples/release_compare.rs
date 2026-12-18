//! The engine's side of S05 and S15 against the December build without Search (Request 57,
//! docs/plans/2026-12-17-search-review/reports/checks-engine.md). The same file runs on both
//! builds, through `Runtime::dispatch` as the phones call it, on the shared search workload:
//!
//! - **Both builds**: the budget saved and open; twelve one-transaction edits saved
//!   (`native_apply_patch`); the heap held with the budget open.
//! - **With Search** (found by `register_prepare` answering): the register's index and a search
//!   session open together; register typing (`register_query`) and search typing
//!   (`search_query`) on the workload's 52 keystrokes, with the bytes allocated per keystroke;
//!   twelve edits with both open, each followed by what a client does next (the register prepares
//!   again, the session refreshes with the patch); twelve more saved while another thread types
//!   into both; the heap held with both open and the most held at any point.
//!
//!     cargo run --release -p urbudget-services --example release_compare -- <workload.json> <label> [out.json]
//!
//! Run it under `/usr/bin/time -l` for the peak resident size; the result also has the peak
//! physical footprint. Times are wall, this thread's CPU, the process's CPU and the process's
//! retired instructions. Synthetic data only; the budget lives in a temporary folder.
use serde_json::{json, Value};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use urbudget_services::runtime::Runtime;

/// Counts the bytes held, the most held since the last reset, and every byte allocated.
struct Counting;
static HELD: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static ALLOCATED: AtomicUsize = AtomicUsize::new(0);
fn grew(by: usize) {
    let now = HELD.fetch_add(by, Ordering::Relaxed) + by;
    PEAK.fetch_max(now, Ordering::Relaxed);
    ALLOCATED.fetch_add(by, Ordering::Relaxed);
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            grew(l.size());
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        HELD.fetch_sub(l.size(), Ordering::Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, new) };
        if !q.is_null() {
            if new >= l.size() {
                grew(new - l.size());
            } else {
                HELD.fetch_sub(l.size() - new, Ordering::Relaxed);
            }
        }
        q
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn mb(bytes: usize) -> f64 {
    (bytes as f64 / 1_048_576.0 * 10.0).round() / 10.0
}
fn held() -> usize {
    HELD.load(Ordering::Relaxed)
}
/// The most held since the last call; counting starts again from what is held now.
fn peak() -> usize {
    PEAK.swap(held(), Ordering::Relaxed)
}
fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 10_000.0).round() / 10.0
}
#[cfg(target_os = "macos")]
extern "C" {
    fn clock_gettime_nsec_np(clock: u32) -> u64;
}
/// This thread's CPU time, which a loaded machine inflates far less than wall time.
#[cfg(target_os = "macos")]
fn cpu() -> f64 {
    unsafe { clock_gettime_nsec_np(16) as f64 / 1_000_000.0 }
}
/// The whole process's CPU time: with nothing else running in it, what one step costs.
#[cfg(target_os = "macos")]
fn pcpu() -> f64 {
    unsafe { clock_gettime_nsec_np(12) as f64 / 1_000_000.0 }
}
/// The process's `rusage_info_v4` (`<sys/resource.h>`), for the instructions it has retired and
/// its physical footprint: instructions don't change with the machine's load or the kind of core
/// a thread lands on, where CPU time does.
#[cfg(target_os = "macos")]
#[repr(C)]
struct RusageInfoV4 {
    uuid: [u8; 16],
    times: [u64; 5],
    wired_size: u64,
    resident_size: u64,
    phys_footprint: u64,
    rest: [u64; 20],
    lifetime_max_phys_footprint: u64,
    instructions: u64,
    cycles: u64,
    tail: [u64; 4],
}
#[cfg(target_os = "macos")]
extern "C" {
    fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut RusageInfoV4) -> i32;
}
#[cfg(target_os = "macos")]
fn usage() -> RusageInfoV4 {
    const _: () = assert!(std::mem::size_of::<RusageInfoV4>() == 296);
    let mut info: RusageInfoV4 = unsafe { std::mem::zeroed() };
    assert_eq!(unsafe { proc_pid_rusage(std::process::id() as i32, 4, &mut info) }, 0);
    info
}
/// Millions of instructions the whole process has retired.
#[cfg(target_os = "macos")]
fn minstr() -> f64 {
    usage().instructions as f64 / 1e6
}
#[cfg(target_os = "macos")]
extern "C" {
    fn syscall(number: i32, ...) -> i32;
}
/// Millions of instructions this thread has retired: `thread_selfcounts` (`SYS_thread_selfcounts`,
/// 186, type 1 gives instructions then cycles). A save's own count while another thread types.
#[cfg(target_os = "macos")]
fn tinstr() -> f64 {
    let mut counts = [0u64; 2];
    let r = unsafe { syscall(186, 1i32, counts.as_mut_ptr(), std::mem::size_of_val(&counts)) };
    if r == 0 { counts[0] as f64 / 1e6 } else { f64::NAN }
}
#[cfg(target_os = "macos")]
fn footprint() -> (usize, usize) {
    let u = usage();
    (u.phys_footprint as usize, u.lifetime_max_phys_footprint as usize)
}
#[cfg(not(target_os = "macos"))]
fn cpu() -> f64 {
    0.0
}
#[cfg(not(target_os = "macos"))]
fn pcpu() -> f64 {
    0.0
}
#[cfg(not(target_os = "macos"))]
fn minstr() -> f64 {
    0.0
}
#[cfg(not(target_os = "macos"))]
fn tinstr() -> f64 {
    0.0
}
#[cfg(not(target_os = "macos"))]
fn footprint() -> (usize, usize) {
    (0, 0)
}
/// Wall, this thread's CPU and the process's CPU, in ms, and the process's and this thread's
/// instructions in millions, of one step.
struct Took {
    wall: f64,
    thread: f64,
    process: f64,
    instructions: f64,
    thread_instructions: f64,
}
fn timed<T>(f: impl FnOnce() -> T) -> (T, Took) {
    let (t0, c0, p0, i0, j0) = (Instant::now(), cpu(), pcpu(), minstr(), tinstr());
    let out = f();
    (out, Took { wall: ms(t0.elapsed()), thread: cpu() - c0, process: pcpu() - p0, instructions: minstr() - i0, thread_instructions: tinstr() - j0 })
}
fn series(v: &[Took]) -> Value {
    json!({"wallMs": stats(v.iter().map(|t| t.wall).collect()), "threadCpuMs": stats(v.iter().map(|t| t.thread).collect()),
        "processCpuMs": stats(v.iter().map(|t| t.process).collect()), "processMInstructions": stats(v.iter().map(|t| t.instructions).collect()),
        "threadMInstructions": stats(v.iter().map(|t| t.thread_instructions).collect())})
}
fn one(t: &Took) -> Value {
    let r = |x: f64| (x * 10.0).round() / 10.0;
    json!({"wallMs": r(t.wall), "threadCpuMs": r(t.thread), "processCpuMs": r(t.process), "processMInstructions": r(t.instructions), "threadMInstructions": r(t.thread_instructions)})
}
fn stats(mut v: Vec<f64>) -> Value {
    v.sort_by(f64::total_cmp);
    let at = |p: f64| v[((p * v.len() as f64).ceil() as usize).max(1) - 1];
    let round = |x: f64| (x * 10.0).round() / 10.0;
    json!({"n": v.len(), "p50": round(at(0.5)), "p95": round(at(0.95)), "max": round(*v.last().unwrap())})
}
fn load() -> String {
    String::from_utf8_lossy(&std::process::Command::new("sysctl").args(["-n", "vm.loadavg"]).output().unwrap().stdout).trim().to_owned()
}

struct Bench {
    runtime: Runtime,
    token: Value,
    /// The saved schema version and the few transactions the edits change (by their place in the
    /// saved list), kept apart so the bench holds no copy of the ledger itself.
    schema: Value,
    rows: std::collections::HashMap<usize, Value>,
    transactions: usize,
    edits: usize,
}
impl Bench {
    fn call(&self, method: &str, p: Value) -> Result<Value, String> {
        urbudget_services::block_on(self.runtime.dispatch(method, p))
    }
    /// One transaction's memo edited and saved, as a phone saves it. The patch and the time.
    fn edit(&mut self) -> (Value, Value, Took) {
        self.edits += 1;
        let mut t = self.rows[&(self.edits * 997 % 50_000)].clone();
        t["memo"] = json!(format!("release compare edit {}", self.edits));
        let patch = json!({"schemaVersion": self.schema, "transactions": {"upsert": [t], "delete": []}});
        let base = self.token.clone();
        let (reply, took) = timed(|| self.call("native_apply_patch", json!({"patch": patch, "expectedToken": base})).unwrap());
        self.token = reply.get("token").cloned().unwrap_or_else(|| self.call("native_budget_status", json!({})).unwrap()["token"].clone());
        (patch, base, took)
    }
}

/// Asks until the session's budget source is complete: the index is built (the December build
/// has no `Runtime::search`, so this goes through `dispatch` alone).
fn wait(b: &Bench, ctx: &Value, session: &str, n: &mut u64) {
    let started = Instant::now();
    loop {
        *n += 1;
        let page = b.call("search_query", json!({"context": ctx, "request": {"session": session, "request": *n, "text": "zzzq"}})).unwrap();
        let state = page["sources"].as_array().and_then(|s| s.iter().find(|s| s["source"] == "budget")).map(|s| s["state"].clone());
        if state == Some(json!("complete")) {
            return;
        }
        assert!(started.elapsed() < Duration::from_secs(120), "the index never finished: {state:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (path, label) = (args.get(1).expect("the workload's path"), args.get(2).cloned().unwrap_or_default());
    let load_at_start = load();
    let document: Value = serde_json::from_slice(&std::fs::read(path).expect("read the workload")).expect("JSON");
    let today = document["today"].as_str().unwrap().to_owned();
    let keystrokes: Vec<String> = document["keystrokes"].as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_owned()).collect();
    let budget = document["budget"].clone();
    drop(document);
    // What one copy of the ledger takes, as the engine holds it: a per-keystroke clone would
    // allocate at least this much on every key.
    let before = held();
    let copy: urbudget_core::domain::Budget = serde_json::from_value(budget.clone()).unwrap();
    let ledger_copy = held() - before;
    drop(copy);

    let folder = tempfile::tempdir().unwrap();
    let runtime = Runtime::new(folder.path()).unwrap();
    let ((), open) = timed(|| {
        urbudget_services::block_on(runtime.dispatch("save_budget", json!({"budget": budget, "expectedToken": "", "ackOnly": true}))).unwrap();
    });
    drop(budget);
    let (schema, rows, transactions) = {
        let saved = urbudget_services::block_on(runtime.dispatch("saved_budget", json!({}))).unwrap();
        let list = saved["budget"]["transactions"].as_array().unwrap();
        let places = (1..=24).map(|e| e * 997 % 50_000).chain((0..12).map(|k| (k + 100) * 991 % 50_000));
        (saved["budget"]["schemaVersion"].clone(), places.map(|i| (i, list[i].clone())).collect(), list.len())
    };
    let token = urbudget_services::block_on(runtime.dispatch("native_budget_status", json!({}))).unwrap()["token"].clone();
    let mut b = Bench { runtime, token, schema, rows, transactions, edits: 0 };
    let id = b.runtime.db.store().unwrap().id().to_owned();
    let held_open = held();
    let footprint_open = footprint().0;
    let _ = peak();

    // Edits saved with nothing else open.
    let alone: Vec<Took> = (0..12).map(|_| b.edit().2).collect();
    let peak_alone = peak();

    let mut result = json!({
        "label": label,
        "environment": "host (macOS), release, Runtime::dispatch with reply JSON; process CPU is the whole process, thread CPU the calling thread",
        "loadAtStart": load_at_start,
        "transactions": b.transactions,
        "ledgerCopyMb": mb(ledger_copy),
        "open": one(&open),
        "heldWithBudgetOpenMb": mb(held_open),
        "footprintWithBudgetOpenMb": mb(footprint_open),
        "savesAlone": series(&alone),
        "peakDuringSavesAloneMb": mb(peak_alone),
    });

    // Register and search open together: the register's index first, as a cold prepare.
    let before = held();
    let (prepared, prepare) = timed(|| b.call("register_prepare", json!({"expectedToken": b.token})));
    if let Ok(prepared) = prepared {
        let ctx = |token: &Value| json!({"scene": "compare", "access": "open", "platform": "ios", "language": "en",
            "budget": {"id": id, "token": token},
            "calculation": {"viewMonth": &today[..7], "asOfMonth": &today[..7], "asOfDate": today}});
        let mut handle = prepared["handle"].as_str().unwrap().to_owned();
        // What the engine keeps, not the reply's id list the client takes.
        drop(prepared);
        let held_register = held() - before;
        let mut n = 0u64;
        let (session, search_ready) = timed(|| {
            let opened = b.call("search_open", json!({"contract": 2, "context": ctx(&b.token), "expectedToken": b.token})).unwrap();
            let session = opened["session"].as_str().unwrap().to_owned();
            wait(&b, &ctx(&b.token), &session, &mut n);
            session
        });
        let held_both = held();
        let footprint_both = footprint().0;
        let held_search = held_both - before - held_register;
        let peak_opening = peak();

        // Typing into each, one warm-up pass and three timed.
        let typing = |b: &Bench, what: &str, handle: &str, token: &Value, n: &mut u64| {
            let (mut wall, mut thread, mut bytes, mut instructions) = (vec![], vec![], vec![], vec![]);
            let held_before = held();
            let _ = peak();
            for pass in 0..4 {
                for keys in &keystrokes {
                    *n += 1;
                    let (a0, c0, i0, t0) = (ALLOCATED.load(Ordering::Relaxed), cpu(), minstr(), Instant::now());
                    let reply = if what == "register" {
                        b.call("register_query", json!({"handle": handle, "query": {"text": keys, "terms": []}, "account": "", "today": today}))
                    } else {
                        b.call("search_query", json!({"context": ctx(token), "request": {"session": session, "request": *n, "text": keys}}))
                    }.unwrap();
                    let _ = serde_json::to_string(&reply).unwrap();
                    if pass > 0 {
                        wall.push(ms(t0.elapsed()));
                        thread.push(cpu() - c0);
                        instructions.push(minstr() - i0);
                        bytes.push((ALLOCATED.load(Ordering::Relaxed) - a0) as f64 / 1024.0);
                    }
                }
            }
            json!({"ms": stats(wall), "threadCpuMs": stats(thread), "processMInstructions": stats(instructions), "allocatedKbPerKeystroke": stats(bytes),
                "peakAboveBeforeMb": mb(peak().saturating_sub(held_before))})
        };
        let token = b.token.clone();
        let register_typing = typing(&b, "register", &handle, &token, &mut n);
        let search_typing = typing(&b, "search", &handle, &token, &mut n);

        // Edits with both open: the save, then the register prepares again and the session takes the patch.
        let (mut saves, mut prepares, mut refreshes) = (vec![], vec![], vec![]);
        for _ in 0..12 {
            let (patch, base, took) = b.edit();
            saves.push(took);
            let (next, t) = timed(|| b.call("register_prepare", json!({"expectedToken": b.token})).unwrap());
            prepares.push(t);
            b.call("register_release", json!({"handle": handle})).unwrap();
            handle = next["handle"].as_str().unwrap().to_owned();
            let ((), t) = timed(|| {
                b.call("search_refresh", json!({"session": session, "context": ctx(&b.token), "patch": patch, "baseToken": base})).unwrap();
                wait(&b, &ctx(&b.token), &session, &mut n);
            });
            refreshes.push(t);
        }
        let peak_edits = peak();

        // Saves while another thread types into the register and search.
        let stop = AtomicBool::new(false);
        let (during, concurrent) = std::thread::scope(|s| {
            let (stop, b_ref, handle, keystrokes, today, session) = (&stop, &b, &handle, &keystrokes, &today, &session);
            let token = b.token.clone();
            let typist = s.spawn(move || {
                let (mut samples, mut n) = (vec![], 1_000_000u64);
                while !stop.load(Ordering::Relaxed) {
                    for keys in keystrokes.iter().take(18) {
                        n += 1;
                        let t = Instant::now();
                        let _ = b_ref.call("register_query", json!({"handle": handle, "query": {"text": keys, "terms": []}, "account": "", "today": today})).unwrap();
                        let _ = b_ref.call("search_query", json!({"context": ctx(&token), "request": {"session": session, "request": n, "text": keys}})).unwrap();
                        samples.push(ms(t.elapsed()));
                    }
                }
                samples
            });
            // `edit` needs the bench mutably; the typist only reads the runtime, so save through it directly.
            let mut saves = vec![];
            let mut token = b_ref.token.clone();
            for k in 0..12 {
                let mut t = b_ref.rows[&((k + 100) * 991 % 50_000)].clone();
                t["memo"] = json!(format!("release compare concurrent {k}"));
                let patch = json!({"schemaVersion": b_ref.schema, "transactions": {"upsert": [t], "delete": []}});
                let (reply, took) = timed(|| b_ref.call("native_apply_patch", json!({"patch": patch, "expectedToken": token})).unwrap());
                saves.push(took);
                token = reply.get("token").cloned().unwrap_or_else(|| b_ref.call("native_budget_status", json!({})).unwrap()["token"].clone());
            }
            stop.store(true, Ordering::Relaxed);
            (typist.join().unwrap(), saves)
        });
        let peak_concurrent = peak();
        result["search"] = json!({
            "registerPrepare": one(&prepare),
            "searchOpenUntilIndexed": one(&search_ready),
            "heldRegisterIndexMb": mb(held_register),
            "heldSearchSessionMb": mb(held_search),
            "heldWithBudgetRegisterAndSearchOpenMb": mb(held_both),
            "footprintWithBudgetRegisterAndSearchOpenMb": mb(footprint_both),
            "peakOpeningBothMb": mb(peak_opening),
            "registerTyping": register_typing,
            "searchTyping": search_typing,
            "savesWithBothOpen": series(&saves),
            "registerPrepareAfterEdit": series(&prepares),
            "searchRefreshAfterEdit": series(&refreshes),
            "peakDuringEditsMb": mb(peak_edits),
            "savesWhileTyping (process CPU includes the typist)": series(&concurrent),
            "typingDuringSavesMs (register_query + search_query)": stats(during),
            "peakDuringConcurrentSavesMb": mb(peak_concurrent),
        });
    } else {
        result["search"] = json!({"absent": prepared.unwrap_err()});
    }
    result["loadAtEnd"] = json!(load());
    result["peakFootprintMb"] = json!(mb(footprint().1));
    println!("release-compare {}", serde_json::to_string_pretty(&result).unwrap());
    if let Some(out) = args.get(3).filter(|o| !o.is_empty()) {
        std::fs::write(out, serde_json::to_vec_pretty(&result).unwrap()).unwrap();
    }
}
