use super::*;
use crate::sync_storage::RemoteIdentity;
use crate::test_support::{purchase, sample};

#[cfg(feature = "history-allocations")]
#[path = "../../../tests/common/sync_alloc.rs"]
mod sync_alloc;

fn allocated() -> usize {
    #[cfg(feature = "history-allocations")]
    {
        sync_alloc::bytes()
    }
    #[cfg(not(feature = "history-allocations"))]
    {
        0
    }
}

fn memo(n: usize) -> Value {
    json!([{"id":format!("actor-{n}"),"groups":[{"writes":["transactions/tx/memo"],"structural":{},
        "accounts":{},"categories":{},"transactions":{"tx":{"memo":{"set":format!("text-{}",n/2)}}},"extras":{}}]}])
}

fn body(n: usize) -> Vec<u8> {
    serde_json::to_vec(&memo(n)).unwrap()
}

fn fixture() -> Check<(tempfile::TempDir, PathBuf, Binding)> {
    fixture_rows(1)
}

fn fixture_rows(rows: usize) -> Check<(tempfile::TempDir, PathBuf, Binding)> {
    let dir = tempfile::Builder::new()
        .prefix("urbudget-confirmed-trial-")
        .tempdir()?;
    let path = dir.path().join("trial.db");
    let mut s = Store::open(&path)?;
    let mut base = sample();
    base.transactions.push(purchase());
    base.transactions.extend((1..rows).map(|i| {
        let mut t = purchase();
        t.id = format!("item-{i}");
        t
    }));
    let status = s.save(&base, &s.status()?.token)?;
    let mut b = Binding {
        identity: RemoteIdentity {
            account_id: "test".into(),
            key_generation: "1".into(),
            catalog_epoch: "a".into(),
            budget_id: "b".into(),
            incarnation: "i".into(),
        },
        base,
        writers: Default::default(),
        acknowledged_local_revision: status.revision,
        remote_version: "1".into(),
    };
    s.bind_sync(&b)?;
    s.saved_light()?;
    let cursor = s.register_parent(&b.identity, "2", None)?.unwrap();
    assert!(s.receive_register(&cursor, "2", vec![memo(1)])?);
    apply(&mut b, memo(1))?;
    assert_eq!(s.sync_binding()?.unwrap(), b);
    Ok((dir, path, b))
}

fn migrate(path: &Path, up: bool) -> Check<()> {
    convert(path, up, &Library::default(), |_| {})
}

#[test]
fn suffix_replacement_and_downgrade_preserve_the_actual_tip() -> Check<()> {
    let (_d, path, mut b) = fixture()?;
    let mut old = Store::open(&path)?;
    let versions_before = versions(&old.connection)?;
    let original_tables = tables(&old.connection)?;
    migrate(&path, true)?;
    assert!(Store::open(&path).is_err());
    let preview = Store::read_only(&path, "", true)?;
    assert!(preview.update_required);
    assert_eq!(preview.budget.as_ref(), Some(&b.base));
    assert!(old.retire().is_err());
    assert!(old.detach_sync().is_err());
    assert!(old.bind_sync(&b).is_err());
    assert!(sync::expand_prepared_upload(&path).is_err());
    for table in tables(&old.connection)? {
        let guards: i64 = old.connection.query_row(
            "SELECT count(*) FROM sqlite_schema
             WHERE type='trigger' AND tbl_name=?1 AND name GLOB 'confirmed_guard_*'",
            [&table],
            |r| r.get(0),
        )?;
        assert_eq!(guards, 3);
    }
    for sql in [
        "UPDATE transactions SET position=position",
        "UPDATE sync_local_state SET dirty=1",
        "DELETE FROM sync_binding_v2",
        "INSERT INTO sync_authored VALUES(123,x'7b7d')",
        "DELETE FROM sync_confirmed_head",
    ] {
        assert!(old.connection.execute(sql, []).is_err(), "{sql}");
    }
    assert!(matches!(
        Store::sync_probe(&path)?,
        sync::SyncProbe::Clean(..)
    ));
    assert!(old
        .connection
        .prepare("SELECT data FROM sync_binding_v2")
        .is_err());
    let first = snapshot(&path)?.1.unwrap().generation;
    for i in 1..=32 {
        receive(&path, &body(i + 1), |_| {})?;
        apply(&mut b, memo(i + 1))?;
        let (actual, head) = snapshot(&path)?;
        assert_eq!(b, actual);
        if i == 1 {
            assert_eq!(old.sync_binding()?.unwrap(), b);
            assert!(old
                .connection
                .prepare("SELECT data FROM sync_binding_v2")
                .is_err());
            assert!(old
                .connection
                .execute("UPDATE metadata SET revision=revision+1", [])
                .is_err());
        }
        let h = head.unwrap();
        assert_eq!(h.steps, i % 32);
        assert_eq!(h.generation == first, i < 32);
    }
    drop(old);
    receive(&path, &body(34), |_| {})?;
    apply(&mut b, memo(34))?;
    migrate(&path, false)?;
    let s = Store::open(&path)?;
    assert_eq!(s.sync_binding()?.unwrap(), b);
    assert_eq!(versions_before, versions(&s.connection)?);
    assert_eq!(tables(&s.connection)?, original_tables);
    assert_eq!(snapshot(&path)?.0, b);
    Ok(())
}

#[test]
fn history_size_at_and_over_the_boundary() -> Check<()> {
    let (_d, path, _) = fixture()?;
    migrate(&path, true)?;
    let mut page = body(2);
    page.resize(MAX_BYTES, b' ');
    receive(&path, &page, |_| {})?;
    assert_eq!(snapshot(&path)?.1.unwrap().bytes, MAX_BYTES);
    page.push(b' ');
    assert!(receive(&path, &page, |_| {}).is_err());
    receive(&path, &body(3), |_| {})?;
    assert_eq!(snapshot(&path)?.1.unwrap().steps, 0);
    migrate(&path, false)
}

const MODE: &str = "URBUDGET_CONFIRMED_TRIAL_CHILD";

// Abrupt exit skips unwinding, connection close and SQLite rollback. The
// parent performs recovery on a new connection to the same disposable file.
#[test]
#[ignore = "launched in a disposable directory by the interruption matrix"]
fn crash_child() -> Check<()> {
    let mode = std::env::var(MODE)?;
    let (op, phase) = mode.split_once(':').ok_or("missing phase")?;
    let dir = std::env::current_dir()?;
    ensure(
        dir.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("urbudget-confirmed-trial-"),
    )?;
    let path = dir.join("trial.db");
    let cut = |at: &str| {
        if at == phase {
            std::process::exit(73);
        }
    };
    match op {
        "up" | "down" => convert(&path, op == "up", &Library::default(), cut)?,
        "local" => {
            confirm_prefix(&path, cut)?;
        }
        "append" | "compact" => receive(&path, &body(90), cut)?,
        _ => return Err("unknown operation".into()),
    }
    Err("missed interruption".into())
}

fn interrupt(dir: &Path, op: &str, phase: &str) -> Check<()> {
    let child = std::process::Command::new(std::env::current_exe()?)
        .current_dir(dir)
        .args([
            "--ignored",
            "--exact",
            "store::confirmed_trial::cases::crash_child",
            "--test-threads=1",
        ])
        .env(MODE, format!("{op}:{phase}"))
        .output()?;
    assert_eq!(child.status.code(), Some(73), "{op} {phase} {:?}", child);
    // Opening a writable recovery connection also recovers a hot journal.
    let db = connect(&dir.join("trial.db"))?;
    assert_eq!(
        db.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))?,
        "ok"
    );
    Ok(())
}

#[test]
fn reopen_and_retry_after_process_exit() -> Check<()> {
    for op in ["up", "down", "append", "compact"] {
        let converting = matches!(op, "up" | "down");
        let phases: &[&str] = match op {
            "up" | "down" => &["backup", "schema", "checkpoint", "fences", "committed"],
            "append" => &["rows", "history", "head", "committed"],
            _ => &["rows", "checkpoint", "history", "head", "committed"],
        };
        for phase in phases {
            let (dir, path, mut before) = fixture()?;
            if op != "up" {
                migrate(&path, true)?;
                let count = match op {
                    "compact" => MAX_STEPS,
                    "down" => 2,
                    _ => 0,
                };
                for i in 0..count {
                    receive(&path, &body(i + 2), |_| {})?;
                    apply(&mut before, memo(i + 2))?;
                }
            }
            let mut after = before.clone();
            if !converting {
                apply(&mut after, memo(90))?;
            }
            interrupt(dir.path(), op, phase)?;
            let committed = *phase == "committed";
            for _ in 0..2 {
                let (actual, head) = snapshot(&path)?;
                assert_eq!(
                    &actual,
                    if committed { &after } else { &before },
                    "{op}/{phase}"
                );
                assert_eq!(
                    head.is_some(),
                    if committed { op != "down" } else { op != "up" }
                );
                if let Some(h) = head {
                    assert_eq!(
                        h.steps,
                        match op {
                            "compact" if !committed => MAX_STEPS,
                            "append" if committed => 1,
                            "down" => 2,
                            _ => 0,
                        }
                    );
                }
            }
            if !committed {
                if converting {
                    migrate(&path, op == "up")?;
                } else {
                    receive(&path, &body(90), |_| {})?;
                }
            }
            assert_eq!(snapshot(&path)?.0, after);
            if op != "down" {
                migrate(&path, false)?;
            }
            assert_eq!(Store::open(&path)?.sync_binding()?.unwrap(), after);
        }
    }
    Ok(())
}

#[test]
fn damaged_histories_remain_intact_and_unwritable() -> Check<()> {
    for sql in [
        "PRAGMA user_version=5",

        "DELETE FROM sync_confirmed_head",
        "CREATE TABLE sync_binding_v2(id,data)",
        "UPDATE metadata SET revision=0",
        "PRAGMA user_version=7",
        "UPDATE sync_confirmed_head SET data=json_set(data,'$.format',2)",
        "UPDATE sync_confirmed_head SET data=json_set(data,'$.bytes',0)",
        "UPDATE sync_confirmed_head SET data=json_set(data,'$.revision',99)",
        "UPDATE sync_confirmed_head SET data=json_set(data,'$.tip','bad')",
        "UPDATE sync_confirmed_head SET data=json_set(data,'$.generation','changed')",
        "UPDATE sync_confirmed_step SET seq=3 WHERE seq=1",
        "UPDATE sync_confirmed_step SET parent='bad'",
        "UPDATE sync_confirmed_step SET body=x'00'",
        "UPDATE sync_confirmed_step SET checksum='bad'",
        "DELETE FROM sync_confirmed_step WHERE seq=2",
        "DROP TRIGGER confirmed_guard_transactions_UPDATE",
        "UPDATE sync_confirmed_checkpoint SET data=json_set(data,'$.identity.incarnation','different')",
        "INSERT INTO sync_catchup VALUES(1,'99')",
        "UPDATE metadata SET revision=revision+1",
    ] {
        let (_dir, path, _) = fixture()?;
        migrate(&path, true)?;
        for n in [2, 3] {
            receive(&path, &body(n), |_| {})?;
        }
        let c = connect(&path)?;
        // Simulate on-disk damage behind a verified guard. First prove
        // that ordinary SQL (even from writer 15) cannot amend history.
        if sql.contains("sync_confirmed_step") || sql.starts_with("UPDATE sync_confirmed_checkpoint") {
            assert!(c.execute_batch(sql).is_err(),"{sql}");
            let (table, verb) = if sql.starts_with("DELETE") {
                ("step", "DELETE")
            } else if sql.contains("step") {
                ("step", "UPDATE")
            } else {
                ("checkpoint", "UPDATE")
            };
            let trigger = format!("confirmed_guard_sync_confirmed_{table}_{verb}");
            let ddl: String = c.query_row(
                "SELECT sql FROM sqlite_schema WHERE name=?1", [&trigger], |r| r.get(0)
            )?;
            c.execute_batch(&format!("DROP TRIGGER {trigger}; {sql}; {ddl}"))?;
        } else {
            c.execute_batch(sql)?;
        }

        let version = || c.pragma_query_value(None, "data_version", |r| r.get::<_, i64>(0));
        let v = version()?;
        assert!(Store::open(&path).is_err(),"{sql}");
        assert!(sync::expand_prepared_upload(&path).is_err(),"{sql}");
        if sql!="UPDATE metadata SET revision=revision+1" {
            assert!(Store::read_only(&path,"",true).is_err(),"{sql}");
            assert!(sync::binding_header(&c).is_err(),"{sql}");
            assert!(sync::checkpoint_writers(&c).is_err(),"{sql}");
            assert!(sync::confirmed_counters(&path).is_err(),"{sql}");
        }
        assert!(snapshot(&path).is_err(), "{sql}");
        assert!(receive(&path, &body(4), |_| {}).is_err(), "{sql}");
        assert!(migrate(&path, false).is_err(), "{sql}");
        assert_eq!(v, version()?, "{sql}");
    }
    Ok(())
}

#[test]
fn incompatible_work_defers_conversion() -> Check<()> {
    for sql in [
        "UPDATE sync_local_state SET blocked=1",
        "UPDATE sync_local_state SET retired=1",
        "UPDATE sync_local_state SET dirty=1",
        "INSERT INTO sync_execution VALUES('op','digest',x'00')",
        "INSERT INTO sync_upload_v2 VALUES('op','{}','prepared',null)",
        "INSERT INTO sync_upload_v2 VALUES('op','{}','terminal','{}')",
        "UPDATE sync_binding_v2 SET data=data; INSERT INTO sync_authored VALUES(99,x'7b7d')",
        "INSERT INTO editor_checkpoints VALUES('d','e','{}')",
        "INSERT INTO resource_access VALUES(1,'a','g',1,'editor')",
        "INSERT INTO own_record VALUES(1,1,'{}',x'00')",
        "CREATE TABLE sync_confirmed_step(seq INTEGER)",
        "UPDATE sync_catchup SET through='99'",
        "UPDATE sync_binding_v2 SET data=data; INSERT INTO sync_catchup VALUES(1,'3')",
        "INSERT INTO sync_notices_v2 VALUES(1,'s','1','t','[]')",
    ] {
        let (_dir, path, _) = fixture()?;
        let c = connect(&path)?;
        c.execute_batch(sql)?;
        let version = || c.pragma_query_value(None, "data_version", |r| r.get::<_, i64>(0));
        let v = version()?;
        assert!(migrate(&path, true).is_err(), "{sql}");
        assert_eq!(v, version()?, "{sql}");
    }
    let (_dir, path, b) = fixture()?;
    for library in [
        Library {
            hold: true,
            ..Library::default()
        },
        Library {
            job: true,
            ..Library::default()
        },
        Library {
            pending: true,
            ..Library::default()
        },
    ] {
        assert!(convert(&path, true, &library, |_| {}).is_err());
    }
    std::fs::write(path.with_file_name("recovery.json"), b"draft")?;
    assert!(migrate(&path, true).is_err());
    assert_eq!(snapshot(&path)?.0, b);
    Ok(())
}

#[test]
fn stale_copy_contention_and_rollback() -> Check<()> {
    let (_dir, path, b) = fixture()?;
    let c = connect(&path)?;
    assert!(convert(&path, true, &Library::default(), |at| {
        if at == "backup" {
            c.execute_batch(
                "UPDATE sync_local_state SET blocked=1; UPDATE sync_local_state SET blocked=0;",
            )
            .unwrap();
        }
    })
    .is_err());
    assert_eq!(snapshot(&path)?.0, b);
    let changed = |at: &str| {
        if at == "backup" {
            c.execute("UPDATE sync_local_state SET blocked=1", [])
                .unwrap();
        }
    };
    assert!(convert(&path, true, &Library::default(), changed).is_err());
    c.execute("UPDATE sync_local_state SET blocked=0", [])?;
    migrate(&path, true)?;
    c.execute_batch("BEGIN IMMEDIATE")?;
    assert!(receive(&path, &body(2), |_| {}).is_err());
    assert!(migrate(&path, false).is_err());
    c.execute_batch("ROLLBACK")?;
    c.execute_batch("CREATE TRIGGER refuse_step BEFORE INSERT ON sync_confirmed_step BEGIN SELECT RAISE(ABORT,'write failed'); END")?;
    assert!(receive(&path, &body(2), |_| {}).is_err());
    assert_eq!(snapshot(&path)?.0, b);
    c.execute_batch("DROP TRIGGER refuse_step")?;
    let mut different = memo(2);
    different[0]["groups"][0]["writes"] = json!(["transactions/tx/payee"]);
    different[0]["groups"][0]["transactions"]["tx"] = json!({"payee":{"set":"change"}});
    assert!(receive(&path, &serde_json::to_vec(&different)?, |_| {}).is_err());
    assert_eq!(snapshot(&path)?.0, b);
    receive(&path, &body(2), |_| {})?;
    migrate(&path, false)
}

// Invoked only by the opt-in service fixture. Require a fresh unpredictable
// marker in both the path-scoped synthetic budget and the invoking process.
#[test]
#[ignore = "requires sync-v2-sharing.mjs disposable device"]
fn disposable_service_copy() -> Check<()> {
    let marker = std::env::var("SYNC_QA_TRIAL_MARKER")?;
    ensure(marker.len() == 32 && marker.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("target/sync-v2-instances")
        .canonicalize()?;
    let path = PathBuf::from(std::env::var("SYNC_QA_TRIAL_TARGET")?).canonicalize()?;
    let relative = path.strip_prefix(root)?;
    ensure(relative.iter().nth(1) == Some(std::ffi::OsStr::new("trial-sender")))?;
    if std::env::var("SYNC_QA_TRIAL_MODE")? == "delivery" {
        return delivery::compare_service(&path, &marker);
    }
    ensure(snapshot(&path)?.0.base.name == format!("Trial {marker}"))?;
    let op = std::env::var("SYNC_QA_TRIAL_MODE")?;
    ensure(op == "up" || op == "down")?;
    migrate(&path, op == "up")
}

#[test]
fn storage_full_during_large_append_does_not_leave_rows_ahead() -> Check<()> {
    let (_dir, path, b) = fixture()?;
    migrate(&path, true)?;
    let mut c = connect(&path)?;
    let pages = c.pragma_query_value(None, "page_count", |r| r.get::<_, u32>(0))?;
    let max = c.pragma_update_and_check(None, "max_page_count", pages, |r| r.get::<_, u32>(0))?;
    assert_eq!(pages, max);
    let mut page = body(2);
    page.resize(MAX_BYTES, b' ');
    let failure = receive_on(&mut c, &page, |_| {}).unwrap_err();
    // The shared storage adapter returns SQLite's message as a String.
    assert!(
        failure.to_string().contains("database or disk is full"),
        "{failure}"
    );
    drop(c);
    assert_eq!(snapshot(&path)?.0, b);
    receive(&path, &body(2), |_| {})?;
    migrate(&path, false)
}

// Compare the same confirmed changes through independent storage paths.
// Keep a WAL connection open and disable automatic checkpointing during
// each interval. File length measures logical WAL traffic, not flash I/O.
#[test]
#[ignore = "explicit local storage and replay cost measurement"]
fn replay_cost() -> Check<()> {
    use std::time::Instant;
    let start_wal = |c: &Connection| -> Check<()> {
        c.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; PRAGMA wal_checkpoint(TRUNCATE)",
        )?;
        Ok(())
    };
    let wal = |p: &Path| std::fs::metadata(p.with_extension("db-wal")).map(|m| m.len());
    let mut first = None;
    for rows in [500, 5_000, 50_000] {
        let (_dir, path, b) = fixture_rows(rows)?;
        let other = path.with_file_name("reference.db");
        connect(&path)?.backup("main", &other, None)?;
        let mut live = Store::open(&other)?;
        live.saved_light()?;
        let started = Instant::now();
        migrate(&path, true)?;
        let conversion = started.elapsed();
        let mut trial = sandbox(&path)?;
        trial.saved_light()?;
        start_wal(&trial.connection)?;
        start_wal(&live.connection)?;
        live.register_parent(&b.identity, "3", None)?.unwrap();
        let start = Instant::now();
        let bytes = allocated();
        trial.register_parent(&b.identity, "3", None)?.unwrap();
        let setup_bytes = allocated() - bytes;
        let setup = start.elapsed();
        let index_bytes = trial
            .cache
            .as_ref()
            .unwrap()
            .register
            .as_ref()
            .unwrap()
            .index_bytes();
        assert!(index_bytes >= rows * std::mem::size_of::<usize>());
        let mut live_time = Duration::ZERO;
        let mut warm = Duration::ZERO;
        let mut warm_bytes = 0;
        let mut peak = 0;
        for i in 2..=9 {
            let version = (i + 1).to_string();
            let page = memo(i);
            let trial_page = page.clone();
            let start = Instant::now();
            let cursor = live.register_parent(&b.identity, &version, None)?.unwrap();
            assert!(live.receive_register(&cursor, &version, vec![page])?);
            live_time += start.elapsed();
            crate::test_support::sync_metrics::start(allocated);
            let start = Instant::now();
            let bytes = allocated();
            let cursor = trial.register_parent(&b.identity, &version, None)?.unwrap();
            assert!(trial.receive_register(&cursor, &version, vec![trial_page])?);
            let delta = allocated() - bytes;
            warm += start.elapsed();
            peak = peak.max(delta);
            warm_bytes += delta;
            let report = crate::test_support::sync_metrics::finish();
            assert!(!report.contains_key("confirmed_cold_read"));
            let expected = live.sync_binding()?.unwrap();
            assert_eq!(expected, snapshot(&path)?.0);
            assert_eq!(expected, trial.sync_binding()?.unwrap());
        }
        assert!(warm_bytes <= *first.get_or_insert(warm_bytes) + 64 * 1024);
        let live_bytes = wal(&other)?;
        let trial_bytes = wal(&path)?;
        let tx = live
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        sync::suffix::compact(&tx)?;
        tx.commit()?;
        let compaction = wal(&other)? - live_bytes;
        let start = Instant::now();
        migrate(&path, false)?;
        let downgrade = start.elapsed();
        assert_eq!(live.sync_binding()?.unwrap(), snapshot(&path)?.0);
        eprintln!("history rows={rows} steps=8 up_ms={} setup_ms={} setup_alloc={setup_bytes} index={index_bytes} live_us={} trial_us={} warm_alloc={warm_bytes} max_step_alloc={peak} live_wal={live_bytes} trial_wal={trial_bytes} compact_wal={compaction} down_ms={}",conversion.as_millis(),setup.as_millis(),live_time.as_micros(),warm.as_micros(),downgrade.as_millis());
    }
    Ok(())
}

fn sandbox(path: &Path) -> Check<Store> {
    let store = Store::from_connection(connect(path)?, path, "");
    confirmed::snapshot(&store.connection, |c| confirmed::read(c).map(|_| ()))?;
    Ok(store)
}
fn upsert(id: &str, text: &str) -> Value {
    let mut row = purchase();
    row.id = id.into();
    row.memo = text.into();
    json!([{"id":format!("add-{id}-{text}"),"groups":[{"writes":[format!("transactions/{id}")],
        "structural":{"transactions":{"upsert":[row]}},"accounts":{},"categories":{},"transactions":{},"extras":{}}]}])
}

fn receive_batch(s: &mut Store, b: &mut Binding, pages: Vec<Value>) -> Check<()> {
    let version = (sync::decimal(&b.remote_version)? + pages.len() as u64).to_string();
    s.saved_light()?;
    let parent = s
        .register_parent(&b.identity, &version, None)?
        .ok_or("Missing warm parent")?;
    for page in &pages {
        (b.base, b.writers.confirmed) =
            Store::install_page(b.base.clone(), page.clone(), b.writers.confirmed.clone())?;
    }
    b.remote_version.clone_from(&version);
    b.acknowledged_local_revision += 1;
    assert!(s.receive_register(&parent, &version, pages)?);
    assert_eq!(s.sync_binding()?.as_ref(), Some(&*b));
    assert_eq!(s.saved_light()?.0, &b.base);
    assert!(s.matches_sync_binding(b)?);
    assert_eq!(
        sync::checkpoint_writers(&s.connection)?,
        b.writers.confirmed
    );
    assert_eq!(
        sync::binding_header(&s.connection)?,
        Some((
            b.identity.clone(),
            version.clone(),
            b.acknowledged_local_revision
        ))
    );
    assert!(
        matches!(Store::sync_probe(&s.path)?,sync::SyncProbe::Clean(id,v) if id==b.identity && v==version)
    );
    assert!(!s.sync_dirty()?);
    Ok(())
}

#[test]
fn batched_pages_preserve_positions_writers_and_count_pages_separately() -> Check<()> {
    let (_dir, path, mut b) = fixture()?;
    migrate(&path, true)?;
    let mut s = sandbox(&path)?;
    let initial = b.clone();
    receive_batch(
        &mut s,
        &mut b,
        vec![
            upsert("z", "first"),
            upsert("a", "next"),
            upsert("z", "last"),
        ],
    )?;
    receive_batch(&mut s, &mut b, vec![upsert("a", "two"), memo(2), memo(3)])?;
    assert!(!s.matches_sync_binding(&initial)?);
    assert_eq!(
        b.base
            .transactions
            .iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>(),
        ["tx", "z", "a"]
    );
    assert_eq!(b.writers.confirmed["transactions/tx/memo"], "actor-3");
    let first = snapshot(&path)?.1.unwrap();
    assert_eq!((first.steps, first.pages), (2, 6));
    drop(s);
    let mut s = sandbox(&path)?;
    receive_batch(&mut s, &mut b, (4..29).map(memo).collect())?;
    let full = snapshot(&path)?.1.unwrap();
    assert_eq!((full.steps, full.pages), (3, 31));
    assert_eq!(first.generation, full.generation);
    receive_batch(&mut s, &mut b, vec![memo(29)])?;
    let compact = snapshot(&path)?.1.unwrap();
    assert_eq!((compact.steps, compact.pages), (0, 0));
    assert_ne!(first.generation, compact.generation);
    receive_batch(&mut s, &mut b, vec![memo(30)])?;
    drop(s);
    migrate(&path, false)?;
    assert_eq!(Store::open(&path)?.sync_binding()?.unwrap(), b);
    Ok(())
}

#[test]
fn stale_cursor_and_failed_writes_do_not_advance_a_window() -> Check<()> {
    let (_dir, path, mut b) = fixture()?;
    migrate(&path, true)?;
    let mut s = sandbox(&path)?;
    s.saved_light()?;
    let cursor = s.register_parent(&b.identity, "3", None)?.unwrap();
    let foreign = connect(&path)?;
    foreign.execute_batch(
        "UPDATE sync_local_state SET blocked=1;UPDATE sync_local_state SET blocked=0;",
    )?;
    assert!(!s.receive_register(&cursor, "3", vec![memo(2)])?);
    assert_eq!(snapshot(&path)?.0, b);
    s.saved_light()?;
    let cursor = s.register_parent(&b.identity, "3", None)?.unwrap();
    s.connection.execute_batch(
        "UPDATE sync_local_state SET dirty=1;UPDATE sync_local_state SET dirty=0;",
    )?;
    assert!(!s.receive_register(&cursor, "3", vec![memo(2)])?);
    s.connection.execute_batch("CREATE TRIGGER stop_head BEFORE UPDATE ON sync_confirmed_head BEGIN SELECT RAISE(ABORT,'head failure'); END")?;
    let cursor = s.register_parent(&b.identity, "3", None)?.unwrap();
    assert!(s.receive_register(&cursor, "3", vec![memo(2)]).is_err());
    assert_eq!(s.saved_light()?.0, &b.base);
    assert_eq!(snapshot(&path)?.0, b);
    s.connection.execute_batch("DROP TRIGGER stop_head")?;
    receive_batch(&mut s, &mut b, vec![memo(2)])?;
    let stale = s.register_parent(&b.identity, "4", None)?.unwrap();
    migrate(&path, false)?;
    migrate(&path, true)?;
    assert!(!s.receive_register(&stale, "4", vec![memo(3)])?);
    receive_batch(&mut s, &mut b, vec![memo(3)])?;
    Ok(())
}

#[test]
fn gap_replacement_and_journal_pin_are_atomic() -> Check<()> {
    let (_dir, path, mut b) = fixture()?;
    migrate(&path, true)?;
    let mut s = sandbox(&path)?;
    receive_batch(&mut s, &mut b, vec![memo(2)])?;
    let mut c = connect(&path)?;
    c.execute(
        "INSERT INTO sync_upload_v2 VALUES('op','{}','prepared',NULL)",
        [],
    )?;
    {
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (_, p) = confirmed::read(&tx)?;
        assert!(writer::replace(&tx, &p, &b, None, &|_| {}).is_err());
    }
    c.execute("DELETE FROM sync_upload_v2", [])?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (_, p) = confirmed::read(&tx)?;
    b.writers.gap = Some(b.writers.confirmed.clone());
    writer::replace(&tx, &p, &b, Some("7"), &|_| {})?;
    tx.commit()?;
    assert!(s.sync_dirty()?);
    assert!(matches!(
        Store::sync_probe(&path)?,
        sync::SyncProbe::Changed
    ));
    assert!(migrate(&path, false).is_err());
    assert_eq!(s.sync_binding()?.unwrap(), b);
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (_, proof) = confirmed::read(&tx)?;
    b.writers.gap = None;
    b.remote_version = "6".into();
    assert!(writer::replace(&tx, &proof, &b, None, &|_| {}).is_err());
    b.remote_version = "7".into();
    writer::replace(&tx, &proof, &b, None, &|_| {})?;
    tx.commit()?;
    assert!(!s.sync_dirty()?);
    assert_eq!(snapshot(&path)?.0, b);
    migrate(&path, false)
}

// This exercises the storage transaction only. No delivery or receipt
// journal is synthesized. The first two saved actions form one version.
fn confirm_prefix(path: &Path, hook: impl Fn(&str)) -> Check<()> {
    let mut s = sandbox(path)?;
    let mut actions = s.ordered_publication()?;
    let actions = actions.as_array_mut().unwrap();
    assert!((2..=3).contains(&actions.len()));
    actions.truncate(2);
    let tx = s
        .connection
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (b, p) = confirmed::read(&tx)?;
    let cut = b.acknowledged_local_revision + 2;
    let publication = Store::resolve_upload(&b, Value::Array(std::mem::take(actions)), true)?;
    let effect = crate::ordered_edits::effects::RegisterPage::parse(
        vec![publication.page().unwrap().clone()],
        b.base.schema_version,
    )?
    .unwrap()
    .apply(
        &b.base,
        b.base.transactions.clone(),
        crate::ordered_edits::effects::verified_usage(&b.base)?,
        None,
    )?
    .unwrap();
    let plan = |version: &str, revision| {
        writer::prepare(
            &tx,
            &p,
            Source::Local,
            version,
            revision,
            &effect.patch,
            &effect.writers,
        )
    };
    let version = sync::decimal(&b.remote_version)? + 1;
    let next = version.to_string();
    let skipped = (version + 1).to_string();
    assert!(plan(&skipped, cut).is_err());
    assert!(plan(&next, p.head.revision).is_err());
    plan(&next, cut)?.commit(&tx, &hook)?;
    assert!(!p.current(&tx)?);
    assert!(
        tx.query_row("SELECT dirty FROM sync_local_state WHERE id=1", [], |r| {
            r.get::<_, bool>(0)
        })?
    );
    crate::ordered_edits::retire(&tx, cut)?;
    tx.execute(
        "UPDATE sync_local_state SET dirty=0 WHERE id=1 AND NOT EXISTS(SELECT 1 FROM sync_authored)
         AND (SELECT revision FROM metadata WHERE id=1)=?1",
        [cut],
    )?;
    hook("retire");
    let (next, _) = confirmed::read(&tx)?;
    assert_eq!(&next.base, publication.budget());
    assert_eq!(&next.writers.confirmed, publication.writers());
    tx.commit()?;
    hook("committed");
    Ok(())
}

fn queue_memos(s: &mut Store, notes: &[&str]) -> Check<()> {
    s.saved_light()?;
    for note in notes {
        let steps = json!([{"method":"saveTransaction","params":{"transaction":{"id":"tx","memo":note},"removeFields":[]}}]);
        s.edit_steps(
            &s.status()?.token,
            serde_json::from_value(steps)?,
            "2026-10",
            Some("2026-10"),
            None,
        )?;
    }
    Ok(())
}

#[test]
fn confirming_the_last_edit_at_rollover_retires_only_after_replacement() -> Check<()> {
    let (dir, path, mut b) = fixture()?;
    migrate(&path, true)?;
    let mut s = sandbox(&path)?;
    receive_batch(&mut s, &mut b, (2..MAX_STEPS + 2).map(memo).collect())?;
    let generation = snapshot(&path)?.1.unwrap().generation;
    queue_memos(&mut s, &["first", "second"])?;
    let saved = s.status()?;
    let actions = s.ordered_publication()?;
    drop(s);
    interrupt(dir.path(), "local", "checkpoint")?;
    let s = sandbox(&path)?;
    assert_eq!(s.sync_binding()?.unwrap(), b);
    assert_eq!(s.ordered_publication()?, actions);
    drop(s);
    confirm_prefix(&path, |_| {})?;
    let (next, h) = snapshot(&path)?;
    let h = h.unwrap();
    assert_ne!(h.generation, generation);
    assert_eq!((h.steps, h.pages, h.bytes), (0, 0, 0));
    assert_eq!(next.base.transactions[0].memo, "second");
    assert_eq!(next.acknowledged_local_revision, saved.revision);
    assert_eq!(
        sync::decimal(&next.remote_version)?,
        sync::decimal(&b.remote_version)? + 1
    );
    let s = sandbox(&path)?;
    assert!(!s.sync_dirty()?);
    assert!(!s.has_pending_edits()?);
    assert_eq!(s.status()?.revision, saved.revision);
    drop(s);
    migrate(&path, false)?;
    assert_eq!(Store::open(&path)?.sync_binding()?.unwrap(), next);
    Ok(())
}

#[test]
fn local_prefix_survives_interruption_without_overwriting_a_later_edit() -> Check<()> {
    for phase in ["history", "head", "retire", "committed"] {
        let (dir, path, b) = fixture()?;
        migrate(&path, true)?;
        let mut s = sandbox(&path)?;
        queue_memos(&mut s, &["first", "second", "newer"])?;
        let saved = s.status()?;
        let actions = s.ordered_publication()?;
        drop(s);
        interrupt(dir.path(), "local", phase)?;
        if phase != "committed" {
            let s = sandbox(&path)?;
            assert_eq!(s.sync_binding()?.unwrap(), b);
            assert_eq!(s.ordered_publication()?, actions);
            assert_eq!(s.status()?.revision, saved.revision);
            drop(s);
            confirm_prefix(&path, |_| {})?;
        }
        let mut s = sandbox(&path)?;
        let next = s.sync_binding()?.unwrap();
        assert_eq!(next.remote_version, "3");
        assert_eq!(next.acknowledged_local_revision, saved.revision - 1);
        assert_eq!(next.base.transactions[0].memo, "second");
        assert_eq!(s.status()?.revision, saved.revision);
        assert_eq!(s.saved_light()?.0.transactions[0].memo, "newer");
        assert_eq!(s.ordered_publication()?, json!([actions[2]]));
        assert!(s.sync_dirty()?);
        assert!(s.publication_hint(&b.identity, "3", None)?.is_none());
        assert!(migrate(&path, false).is_err());
    }
    Ok(())
}

#[test]
fn full_structural_replacement_and_backup_keep_independent_generations() -> Check<()> {
    let (dir, path, mut b) = fixture()?;
    migrate(&path, true)?;
    receive(&path, &body(2), |_| {})?;
    apply(&mut b, memo(2))?;
    let backup = dir.path().join("restore.db");
    let mut c = connect(&path)?;
    c.backup("main", &backup, None)?;
    let old = snapshot(&backup)?;
    let old_head = old.1.as_ref().unwrap();
    let before = b.base.clone();
    b.base.name = "Different name".into();
    b.remote_version = "4".into();
    b.acknowledged_local_revision += 1;
    for commit in [false, true] {
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (_, proof) = confirmed::read(&tx)?;
        write_changes(
            &tx,
            &before,
            &b.base,
            &crate::patch::Patch::diff(&before, &b.base),
            "{}",
        )?;
        // A plan from before the financial write has lost its proof.
        assert!(!proof.current(&tx)?);
        let (_, current) = confirmed::read(&tx)?;
        let mut wrong = b.clone();
        wrong.base.name = "Uncommitted".into();
        assert!(writer::replace(&tx, &current, &wrong, None, &|_| {}).is_err());
        assert!(current.current(&tx)?);
        let next = writer::replace(&tx, &current, &b, None, &|_| {})?;
        assert_ne!(next.head.generation, old_head.generation);
        assert_eq!(next.head.steps, 0);
        if commit {
            tx.commit()?;
        } else {
            tx.rollback()?;
            assert_eq!(snapshot(&path)?.0, old.0);
        }
    }
    assert_eq!(snapshot(&path)?.0, b);
    assert_eq!(snapshot(&backup)?, old);
    assert!(Store::open(&backup).is_err());
    for (file, expected) in [(&path, &b), (&backup, &old.0)] {
        migrate(file, false)?;
        let s = Store::open(file)?;
        assert_eq!(s.sync_binding()?.as_ref(), Some(expected));
        assert_eq!(s.status()?.revision, expected.acknowledged_local_revision);
    }
    Ok(())
}

#[test]
fn merge_backup_never_reuses_another_format_with_the_same_rows() -> Check<()> {
    let (_dir, path, b) = fixture()?;
    let first = Store::open(&path)?.backup_before_merge()?;
    migrate(&path, true)?;
    let second = sandbox(&path)?.backup_before_merge()?;
    assert_ne!(first, second);
    assert_eq!(snapshot(Path::new(&second))?.0, b);
    assert!(snapshot(Path::new(&second))?.1.is_some());
    migrate(&path, false)?;
    let last = Store::open(&path)?.backup_before_merge()?;
    assert_ne!(last, second);
    assert_eq!(snapshot(Path::new(&last))?, (b, None));
    Ok(())
}
mod delivery;
