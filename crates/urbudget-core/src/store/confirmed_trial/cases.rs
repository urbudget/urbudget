use super::*;
use crate::sync_storage::RemoteIdentity;
use crate::test_support::{purchase, sample};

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
    let old = Store::open(&path)?;
    let versions_before = versions(&old.connection)?;
    let original_tables = tables(&old.connection)?;
    migrate(&path, true)?;
    assert!(Store::open(&path).is_err());
    for table in tables(&old.connection)? {
        let guards:i64=old.connection.query_row("SELECT count(*) FROM sqlite_schema WHERE type='trigger' AND tbl_name=?1 AND name GLOB 'trial_guard_*'",[&table],|r|r.get(0))?;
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
    assert!(Store::sync_probe(&path).is_err());
    let first = snapshot(&path)?.1.unwrap().generation;
    for i in 1..=32 {
        receive(&path, &body(i + 1), |_| {})?;
        apply(&mut b, memo(i + 1))?;
        let (actual, head) = snapshot(&path)?;
        assert_eq!(b, actual);
        if i == 1 {
            // A raw binding read on an already open old handle still sees
            // the checkpoint. This is why conversion requires quiescence
            // and an adapter for every reader, even with the SQL fences.
            assert_ne!(
                old.sync_binding()?.unwrap().remote_version,
                b.remote_version
            );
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
        "append" | "compact" => receive(&path, &body(90), cut)?,
        _ => return Err("unknown operation".into()),
    }
    Err("missed interruption".into())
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
            let child = std::process::Command::new(std::env::current_exe()?)
                .current_dir(dir.path())
                .args([
                    "--ignored",
                    "--exact",
                    "store::confirmed_trial::cases::crash_child",
                    "--test-threads=1",
                ])
                .env(MODE, format!("{op}:{phase}"))
                .output()?;
            assert_eq!(child.status.code(), Some(73), "{op}/{phase} {child:?}");
            let committed = *phase == "committed";
            // A rollback journal may need a writable recovery connection
            // before a read-only handle is allowed to take a snapshot.
            assert_eq!(
                connect(&path)?
                    .query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))?,
                "ok"
            );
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
        "DROP TRIGGER trial_guard_transactions_UPDATE",
        "UPDATE sync_binding_v2 SET data=json_set(data,'$.identity.incarnation','different')",
        "INSERT INTO sync_catchup VALUES(1,'99')",
        "UPDATE metadata SET revision=revision+1",
    ] {
        let (_dir, path, _) = fixture()?;
        migrate(&path, true)?;
        for n in [2, 3] {
            receive(&path, &body(n), |_| {})?;
        }
        let c = connect(&path)?;
        c.execute_batch(sql)?;
        let version = || c.pragma_query_value(None, "data_version", |r| r.get::<_, i64>(0));
        let v = version()?;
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
    assert_eq!(
        failure
            .downcast_ref::<rusqlite::Error>()
            .and_then(|e| e.sqlite_error_code()),
        Some(rusqlite::ErrorCode::DiskFull)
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
    for rows in [500, 5_000, 50_000] {
        let (_dir, path, b) = fixture_rows(rows)?;
        let other = path.with_file_name("reference.db");
        connect(&path)?.backup("main", &other, None)?;
        let mut live = Store::open(&other)?;
        live.saved_light()?;
        let started = Instant::now();
        migrate(&path, true)?;
        let conversion = started.elapsed();
        let mut trial = connect(&path)?;
        start_wal(&trial)?;
        start_wal(&live.connection)?;
        let mut warm = Duration::ZERO;
        let mut cold = Duration::ZERO;
        for i in 2..=9 {
            let version = (i + 1).to_string();
            let page = memo(i);
            let bytes = body(i);
            let start = Instant::now();
            let cursor = live
                .register_parent(&b.identity, &version, None)?
                .ok_or("No live cursor")?;
            assert!(live.receive_register(&cursor, &version, vec![page])?);
            warm += start.elapsed();
            let start = Instant::now();
            receive_on(&mut trial, &bytes, |_| {})?;
            cold += start.elapsed();
            assert_eq!(live.sync_binding()?.unwrap(), snapshot(&path)?.0);
        }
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
        eprintln!("history rows={rows} steps=8 up_ms={} live_us={} trial_us={} live_wal={live_bytes} trial_wal={trial_bytes} compact_wal={compaction} down_ms={}",conversion.as_millis(),warm.as_micros(),cold.as_micros(),downgrade.as_millis());
    }
    Ok(())
}
