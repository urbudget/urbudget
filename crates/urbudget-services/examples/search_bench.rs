//! Search sessions on the shared search workload (Search UrBudget, Request 57, check S15), through
//! `Runtime::dispatch` as the phones call it: cold open, warm typing, app and Learn typing, the
//! answer questions, cancellation, refresh after an edit, queries during a save, and memory.
//!
//!     cargo run --release -p urbudget-services --example search_bench -- crates/target/search-workload/workload.json [out.json]
//!
//! The workload comes from the matcher's `search_workload` example (synthetic, 50,611
//! transactions). Run it under `/usr/bin/time -l` for the process's peak resident memory; the
//! checkpoints below are `ps`'s resident size at each step. One warm-up pass and three timed
//! passes for typing; p50 and p95 over all timed keystrokes, reply JSON included.
use serde_json::{json, Value};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

/// Counts the bytes the process holds and the most it held since the last reset: what search
/// itself allocates, apart from the allocator's retained pages that `ps` reports.
struct Counting;
static HELD: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            let now = HELD.fetch_add(l.size(), AtomicOrdering::Relaxed) + l.size();
            PEAK.fetch_max(now, AtomicOrdering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        HELD.fetch_sub(l.size(), AtomicOrdering::Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, new) };
        if !q.is_null() {
            if new >= l.size() {
                let now = HELD.fetch_add(new - l.size(), AtomicOrdering::Relaxed) + new - l.size();
                PEAK.fetch_max(now, AtomicOrdering::Relaxed);
            } else {
                HELD.fetch_sub(l.size() - new, AtomicOrdering::Relaxed);
            }
        }
        q
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn held_mb() -> f64 {
    (HELD.load(AtomicOrdering::Relaxed) as f64 / 1_048_576.0 * 10.0).round() / 10.0
}
/// The most held since the last call, then starts counting again from what is held now.
fn peak_mb() -> f64 {
    let peak = PEAK.swap(HELD.load(AtomicOrdering::Relaxed), AtomicOrdering::Relaxed);
    (peak as f64 / 1_048_576.0 * 10.0).round() / 10.0
}
use std::time::{Duration, Instant};
use urbudget_services::runtime::Runtime;
use urbudget_services::search::contract::{SourceState, CONTRACT_VERSION};

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 10_000.0).round() / 10.0
}

// CPU time, which a loaded machine inflates far less than wall time: this thread's (a query runs
// on the calling thread) and the process's (the index builds on a worker thread).
#[cfg(target_os = "macos")]
extern "C" {
    fn clock_gettime_nsec_np(clock: u32) -> u64;
}
#[cfg(target_os = "macos")]
fn cpu_ms(clock: u32) -> f64 {
    unsafe { clock_gettime_nsec_np(clock) as f64 / 1_000_000.0 }
}
#[cfg(not(target_os = "macos"))]
fn cpu_ms(_: u32) -> f64 {
    0.0
}
const PROCESS: u32 = 12;
const THREAD: u32 = 16;
fn round(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn rss_mb() -> f64 {
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output().unwrap();
    let kb: f64 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap_or(0.0);
    (kb / 1024.0 * 10.0).round() / 10.0
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((p * sorted.len() as f64).ceil() as usize).max(1) - 1]
}

fn stats(mut v: Vec<f64>) -> Value {
    v.sort_by(f64::total_cmp);
    json!({"n": v.len(), "p50": percentile(&v, 0.5), "p95": percentile(&v, 0.95), "max": v.last().copied().unwrap_or(0.0)})
}

struct Bench {
    runtime: Runtime,
    next: u64,
    /// The last query's CPU time on the calling thread.
    cpu: f64,
}

impl Bench {
    fn call(&self, method: &str, p: Value) -> Result<Value, String> {
        urbudget_services::block_on(self.runtime.dispatch(method, p))
    }
    /// One query, reply JSON included, as a client receives it.
    fn query(&mut self, ctx: &Value, session: &str, text: &str) -> (f64, Value) {
        self.next += 1;
        let started = Instant::now();
        let cpu = cpu_ms(THREAD);
        let page = self.call("search_query", json!({"context": ctx, "request": {"session": session, "request": self.next, "text": text}})).unwrap();
        let _ = serde_json::to_string(&page).unwrap();
        self.cpu = round(cpu_ms(THREAD) - cpu);
        (ms(started.elapsed()), page)
    }
    fn typing(&mut self, ctx: &Value, session: &str, keystrokes: &[String]) -> (Vec<f64>, Vec<f64>, usize) {
        let (mut samples, mut cpu) = (vec![], vec![]);
        let mut largest = 0;
        for pass in 0..4 {
            for keys in keystrokes {
                let (t, page) = self.query(ctx, session, keys);
                largest = largest.max(page.to_string().len());
                if pass > 0 {
                    samples.push(t);
                    cpu.push(self.cpu);
                }
            }
        }
        (samples, cpu, largest)
    }
    fn wait(&self, session: &str) -> SourceState {
        self.runtime.search.wait(session, Duration::from_secs(60)).unwrap()
    }
}

fn context(id: &str, token: &Value, access: &str, today: &str) -> Value {
    let mut c = json!({"scene": "bench", "access": access, "platform": "ios", "language": "en",
        "calculation": {"viewMonth": &today[..7], "asOfMonth": &today[..7], "asOfDate": today}});
    if access == "open" {
        c["budget"] = json!({"id": id, "token": token});
    }
    c
}

fn keys(phrases: &[&str]) -> Vec<String> {
    phrases.iter().flat_map(|p| {
        let chars: Vec<char> = p.chars().collect();
        (1..=chars.len()).map(move |n| chars[..n].iter().collect::<String>())
    }).collect()
}

fn main() {
    let bench_started = Instant::now();
    let load_at_start = String::from_utf8_lossy(&std::process::Command::new("uptime").output().unwrap().stdout).trim().to_owned();
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("the workload's path");
    let mut checkpoints = vec![("start", rss_mb())];
    let document: Value = serde_json::from_slice(&std::fs::read(path).expect("read the workload")).expect("JSON");
    let today = document["today"].as_str().unwrap().to_owned();
    let keystrokes: Vec<String> = document["keystrokes"].as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_owned()).collect();
    let budget = document["budget"].clone();
    let transactions = budget["transactions"].as_array().unwrap().len();
    drop(document);

    let folder = tempfile::tempdir().unwrap();
    let mut b = Bench { runtime: Runtime::new(folder.path()).unwrap(), next: 0, cpu: 0.0 };
    let started = Instant::now();
    b.call("save_budget", json!({"budget": budget, "expectedToken": "", "ackOnly": true})).unwrap();
    let save_ms = ms(started.elapsed());
    drop(budget);
    let id = b.runtime.db.store().unwrap().id().to_owned();
    let token = b.call("native_budget_status", json!({})).unwrap()["token"].clone();
    checkpoints.push(("budget saved, runtime open", rss_mb()));

    // Cold: open, app and Learn while the budget index builds, then the first budget result.
    let ctx = context(&id, &token, "open", &today);
    let before_search = held_mb();
    let _ = peak_mb();
    let mut cold = vec![];
    for run in 0..4 {
        let t0 = Instant::now();
        let cpu0 = cpu_ms(PROCESS);
        let opened = b.call("search_open", json!({"contract": CONTRACT_VERSION, "context": ctx, "expectedToken": token})).unwrap();
        let open_ms = ms(t0.elapsed());
        let session = opened["session"].as_str().unwrap().to_owned();
        let (_, early) = b.query(&ctx, &session, "reports");
        let first_app_ms = ms(t0.elapsed());
        let budget_state = early["sources"].as_array().unwrap().iter().find(|s| s["source"] == "budget").map(|s| s["state"].clone());
        assert_eq!(b.wait(&session), SourceState::Complete);
        let ready_ms = ms(t0.elapsed());
        let ready_cpu = round(cpu_ms(PROCESS) - cpu0);
        let (_, page) = b.query(&ctx, &session, "Market Maple");
        let first_budget_ms = ms(t0.elapsed());
        let first_budget_cpu = round(cpu_ms(PROCESS) - cpu0);
        let budget_hits = page["groups"].as_array().unwrap().iter().filter(|g| g["kind"] == "transactions" || g["kind"] == "payees").map(|g| g["hits"].as_array().unwrap().len()).sum::<usize>();
        assert!(page["best"].is_object() || budget_hits > 0, "a budget result: {}", &page.to_string()[..page.to_string().len().min(3000)]);
        cold.push(json!({"run": run, "openMs": open_ms, "firstAppMs": first_app_ms, "budgetStateAtFirstApp": budget_state,
            "indexReadyMs": ready_ms, "firstBudgetResultMs": first_budget_ms, "processCpuToIndexReadyMs": ready_cpu, "processCpuToFirstBudgetResultMs": first_budget_cpu}));
        if run < 3 {
            b.call("search_close", json!({"session": session})).unwrap();
        }
    }
    checkpoints.push(("session open, index built", rss_mb()));
    let memory_open = json!({"heldBeforeSearchMb": before_search, "heldWithSessionMb": held_mb(), "peakDuringColdOpensMb": peak_mb()});
    let session = b.runtime.search.wait("bench-4", Duration::from_secs(1)).map(|_| "bench-4".to_owned()).unwrap();

    eprintln!("cold done at {:.1} s", bench_started.elapsed().as_secs_f64());
    // Warm typing on the budget: the workload's keystrokes.
    let (budget_typing, budget_typing_cpu, largest) = b.typing(&ctx, &session, &keystrokes);

    eprintln!("typing done at {:.1} s", bench_started.elapsed().as_secs_f64());
    // Answers: the recognized questions, read from the same Rust reads as their destinations.
    let questions = ["What needs attention?", "What bills are due this week?", "Which bills are short?", "What do I owe this month?",
        "How much did I spend last month?", "How much did I spend on groceries this month?", "How much is available in groceries?"];
    let (mut answers, mut answers_cpu) = (vec![], vec![]);
    let mut per_question_cpu: std::collections::BTreeMap<&str, Vec<f64>> = Default::default();
    let mut answered = serde_json::Map::new();
    let mut per_question: std::collections::BTreeMap<&str, Vec<f64>> = Default::default();
    for pass in 0..4 {
        for q in questions {
            let (t, page) = b.query(&ctx, &session, q);
            per_question.entry(q).or_default().push(t);
            per_question_cpu.entry(q).or_default().push(b.cpu);
            if pass == 0 {
                eprintln!("  {t:>9.1} ms  {q}");
            }
            if pass > 0 {
                answers.push(t);
                answers_cpu.push(b.cpu);
            } else {
                let best = &page["best"];
                answered.insert(q.into(), json!({"kind": best["kind"], "summary": best["answer"]["summary"], "intent": page["interpretation"]["intent"]}));
            }
        }
        eprintln!("answers pass {pass} at {:.1} s", bench_started.elapsed().as_secs_f64());
    }
    let per_question: serde_json::Map<String, Value> = per_question.into_iter().map(|(q, v)| (q.to_owned(), json!(v))).collect();
    let per_question_cpu: serde_json::Map<String, Value> = per_question_cpu.into_iter().map(|(q, v)| (q.to_owned(), json!(v))).collect();
    let _ = peak_mb();

    eprintln!("answers done at {:.1} s", bench_started.elapsed().as_secs_f64());
    // App and Learn: a context with no budget, typing help and page names.
    let app_ctx = context(&id, &token, "noBudget", &today);
    let app = b.call("search_open", json!({"contract": CONTRACT_VERSION, "context": app_ctx})).unwrap();
    let app_session = app["session"].as_str().unwrap().to_owned();
    let app_keys = keys(&["reports", "settings", "how do targets work", "import a bank file", "sync", "credit card payment", "loan"]);
    let (app_typing, app_typing_cpu, _) = b.typing(&app_ctx, &app_session, &app_keys);
    let (_, sample) = b.query(&app_ctx, &app_session, "reports");
    let app_rows = sample["groups"].as_array().unwrap().iter().map(|g| g["hits"].as_array().unwrap().len()).sum::<usize>() + usize::from(sample["best"].is_object());
    // The open session was the same scene: open it again for what follows.
    let reopened = b.call("search_open", json!({"contract": CONTRACT_VERSION, "context": ctx, "expectedToken": token})).unwrap();
    let session = reopened["session"].as_str().unwrap().to_owned();
    b.wait(&session);

    eprintln!("app done at {:.1} s", bench_started.elapsed().as_secs_f64());
    // Cancellation: a broad query, then a newer one at once.
    let mut cancel = vec![];
    let mut superseded = 0;
    for _ in 0..20 {
        let (first, second) = (b.next + 1, b.next + 2);
        b.next += 2;
        let runtime = &b.runtime;
        let (older, newer) = std::thread::scope(|s| {
            let ctx1 = ctx.clone();
            let session1 = session.clone();
            let slow = s.spawn(move || {
                let t = Instant::now();
                let page = urbudget_services::block_on(runtime.dispatch("search_query", json!({"context": ctx1, "request": {"session": session1, "request": first, "text": "e"}})));
                (t.elapsed(), page)
            });
            std::thread::sleep(Duration::from_micros(500));
            let issued = Instant::now();
            let page = urbudget_services::block_on(runtime.dispatch("search_query", json!({"context": ctx, "request": {"session": session, "request": second, "text": "zephyr"}}))).unwrap();
            let newer_ms = ms(issued.elapsed());
            let (older_elapsed, older_page) = slow.join().unwrap();
            assert!(page["superseded"] != true, "the newest request is never superseded");
            ((older_elapsed, older_page), newer_ms)
        });
        if older.1.as_ref().is_ok_and(|p| p["superseded"] == true) {
            superseded += 1;
        }
        cancel.push((ms(older.0), newer));
    }

    eprintln!("cancellation done at {:.1} s", bench_started.elapsed().as_secs_f64());
    // Refresh after an edit: a patch on the prepared token (phones), then a new copy (desktop).
    let saved: Value = serde_json::from_value(b.call("saved_budget", json!({})).unwrap()["budget"].clone()).unwrap();
    let mut edited = saved["transactions"][1234].clone();
    edited["memo"] = json!("bench edit quokka");
    let patch = json!({"schemaVersion": saved["schemaVersion"], "transactions": {"upsert": [edited], "delete": []}});
    let started = Instant::now();
    b.call("native_apply_patch", json!({"patch": patch, "expectedToken": token})).unwrap();
    let edit_save_ms = ms(started.elapsed());
    let token2 = b.call("native_budget_status", json!({})).unwrap()["token"].clone();
    let ctx2 = context(&id, &token2, "open", &today);
    let started = Instant::now();
    b.call("search_refresh", json!({"session": session, "context": ctx2, "patch": patch, "baseToken": token})).unwrap();
    b.wait(&session);
    let patch_refresh_ms = ms(started.elapsed());
    let (_, page) = b.query(&ctx2, &session, "quokka");
    let found_edit = page.to_string().contains("bench edit quokka");
    let mut edited2 = saved["transactions"][2345].clone();
    edited2["memo"] = json!("bench edit wombat");
    let patch2 = json!({"schemaVersion": saved["schemaVersion"], "transactions": {"upsert": [edited2], "delete": []}});
    b.call("native_apply_patch", json!({"patch": patch2, "expectedToken": token2})).unwrap();
    let token2b = b.call("native_budget_status", json!({})).unwrap()["token"].clone();
    let ctx2b = context(&id, &token2b, "open", &today);
    let started = Instant::now();
    let refreshed = b.call("search_refresh", json!({"session": session, "context": ctx2b, "expectedToken": token2b})).unwrap();
    let copy_state_at_return = refreshed["budget"].clone();
    b.wait(&session);
    let copy_refresh_ms = ms(started.elapsed());
    let (_, page) = b.query(&ctx2b, &session, "wombat");
    let found_copy_edit = page.to_string().contains("bench edit wombat");

    eprintln!("refresh done at {:.1} s", bench_started.elapsed().as_secs_f64());
    // Queries while a save commits on another thread: neither waits for the other.
    let quiet: Vec<f64> = (0..3).map(|_| {
        let t = Instant::now();
        b.call("native_apply_patch", json!({"patch": {"schemaVersion": saved["schemaVersion"]}})).unwrap();
        ms(t.elapsed())
    }).collect();
    let token3 = b.call("native_budget_status", json!({})).unwrap()["token"].clone();
    let ctx3 = context(&id, &token3, "open", &today);
    b.call("search_refresh", json!({"session": session, "context": ctx3})).unwrap();
    b.wait(&session);
    let stop = std::sync::atomic::AtomicBool::new(false);
    let start_n = b.next + 1;
    let (during, saves) = std::thread::scope(|s| {
        let runtime = &b.runtime;
        let (stop, ctx3, session, keystrokes) = (&stop, &ctx3, &session, &keystrokes);
        let typing = s.spawn(move || {
            let mut samples = vec![];
            let mut n = start_n;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                for keys in keystrokes.iter().take(12) {
                    let t = Instant::now();
                    let page = urbudget_services::block_on(runtime.dispatch("search_query", json!({"context": ctx3, "request": {"session": session, "request": n, "text": keys}})));
                    page.expect("a query during a save");
                    samples.push(ms(t.elapsed()));
                    n += 1;
                }
            }
            (samples, n)
        });
        let saves: Vec<f64> = (0..3).map(|_| {
            let t = Instant::now();
            urbudget_services::block_on(runtime.dispatch("native_apply_patch", json!({"patch": {"schemaVersion": saved["schemaVersion"]}}))).unwrap();
            ms(t.elapsed())
        }).collect();
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let (samples, n) = typing.join().unwrap();
        ((samples, n), saves)
    });
    b.next = during.1;
    checkpoints.push(("after refreshes and saves", rss_mb()));
    let held_before_close = held_mb();
    b.call("search_close", json!({"session": session})).unwrap();
    b.call("search_close", json!({"session": app_session})).unwrap();
    checkpoints.push(("sessions closed", rss_mb()));
    let held_after_close = held_mb();

    let cancel_older: Vec<f64> = cancel.iter().map(|c| c.0).collect();
    let cancel_newer: Vec<f64> = cancel.iter().map(|c| c.1).collect();
    let result = json!({
        "client": "services",
        "environment": "host (macOS), release, Runtime::dispatch, reply JSON included; wall and CPU times in ms",
        "loadAtStart": load_at_start,
        "transactions": transactions,
        "keystrokes": keystrokes.len(),
        "saveWorkloadMs": save_ms,
        "cold": cold,
        "budgetTyping": stats(budget_typing),
        "budgetTypingThreadCpuMs": stats(budget_typing_cpu),
        "largestReplyBytes": largest,
        "answers": stats(answers),
        "answersThreadCpuMs": stats(answers_cpu),
        "answersByQuestionMs": per_question,
        "answersByQuestionThreadCpuMs": per_question_cpu,
        "answered": answered,
        "appAndLearnTyping": stats(app_typing),
        "appAndLearnTypingThreadCpuMs": stats(app_typing_cpu),
        "appAndLearnRowsForReports": app_rows,
        "cancellation": {"runs": cancel.len(), "olderSuperseded": superseded, "olderReturnedMs": stats(cancel_older), "newerMs": stats(cancel_newer)},
        "refresh": {"editSaveMs": edit_save_ms, "patchOnPreparedTokenMs": patch_refresh_ms, "editFound": found_edit, "newCopyDiffMs": copy_refresh_ms, "newCopyStateAtReturn": copy_state_at_return, "newCopyEditFound": found_copy_edit},
        "concurrentSave": {"savesAloneMs": quiet, "savesWhileTypingMs": saves, "queriesDuringSaves": stats(during.0)},
        "memory": memory_open,
        "heldBeforeCloseMb": held_before_close,
        "heldAfterCloseMb": held_after_close,
        "load": String::from_utf8_lossy(&std::process::Command::new("uptime").output().unwrap().stdout).trim().to_owned(),
        "rssMb": checkpoints.iter().map(|(k, v)| json!({"at": k, "mb": v})).collect::<Vec<_>>(),
    });
    println!("search-bench {}", serde_json::to_string_pretty(&result).unwrap());
    if let Some(out) = args.get(2).filter(|o| !o.is_empty()) {
        std::fs::write(out, serde_json::to_vec_pretty(&result).unwrap()).unwrap();
    }
}
