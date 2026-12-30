use super::*;
use crate::runtime::Runtime;
use std::time::Duration;
use urbudget_core::test_support::{purchase, sample};

fn enabled() -> State {
    let mut s = State {
        platform: std::env::consts::OS.into(),
        channel: "direct".into(),
        version: VERSION.into(),
        collect_until: Utc::now().timestamp() + 900,
        ..State::default()
    };
    for k in [PRODUCT, HEALTH] {
        s.permission(k, true).unwrap();
    }
    s
}
#[test]
fn controls_are_independent_and_opt_out_fences_a_delayed_save() {
    for product in [false, true] {
        for health in [false, true] {
            let mut s = State::default();
            assert!(!s.enabled() && s.identity.is_none() && !s.asked);
            s.version = VERSION.into();
            s.collect_until = Utc::now().timestamp() + 3600;
            s.permission(PRODUCT, product).unwrap();
            s.permission(HEALTH, health).unwrap();
            s.count("manual", today()).unwrap();
            s.count("syncOk", today()).unwrap();
            assert_eq!(s.queue.len(), product as usize + health as usize);
            assert_eq!(s.identity.is_some(), product);
            assert!(s.count("not-a-metric", today()).is_err());
            let old = s.generation;
            s.permission(PRODUCT, false).unwrap();
            assert!(s.queue.iter().all(|b| b.stream == HEALTH));
            if product {
                assert_ne!(old, s.generation)
            }
            assert_eq!(s.diagnostics, health);
            s.permission("off", false).unwrap();
            assert!(s.queue.is_empty() && !s.enabled());
        }
    }
}
#[test]
fn no_budget_metadata_or_ids_in_view_independent_daily_diagnostics_and_rotation() {
    let mut s = enabled();
    for day in [today() - chrono::Days::new(1), today()] {
        for n in ["manual", "saveFailed"] {
            s.count(n, day).unwrap();
        }
    }
    assert_eq!(s.queue.len(), 4);
    assert_eq!(s.queue[0].owner, s.queue[2].owner);
    assert_ne!(s.queue[1].owner, s.queue[3].owner);
    let old = s.queue[0].owner.clone();
    let view = s.view().to_string();
    for (id, cred) in &s.credentials {
        assert!(!view.contains(id) && !view.contains(&cred.secret));
    }
    s.permission("reset", false).unwrap();
    assert!(s.credentials.values().all(|c| c.deleting));
    s.count("manual", today()).unwrap();
    assert_ne!(s.queue[0].owner, old);
    s.permission("delete", false).unwrap();
    assert!(s.view()["pendingDeletion"] == true && s.queue.is_empty() && !s.enabled());
}
#[test]
fn corrupt_or_future_reporting_store_does_not_block_saving_or_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = Runtime::new(dir.path()).unwrap();
    let initial = runtime.load().unwrap();
    let base = runtime
        .call(
            "save_budget",
            json!({"budget":sample(),"expectedToken":initial["token"]}),
        )
        .unwrap();
    change(&runtime.reporting.path, |s| {
        *s = enabled();
        Ok(())
    })
    .unwrap();
    runtime
        .call("reporting", json!({"action":"tick","channel":"direct"}))
        .unwrap();
    Connection::open(&runtime.reporting.path)
        .unwrap()
        .execute("UPDATE local_reports SET version=42", [])
        .unwrap();
    assert!(runtime.call("reporting", json!({})).is_err());
    let saved=runtime.call("edit_budget",json!({"steps":[{"method":"saveTransaction","params":{"transaction":purchase()}}],"expectedToken":base["token"]})).unwrap();
    assert_ne!(base["token"], saved["token"]);
    drop(runtime);
    let again = Runtime::new(dir.path()).unwrap();
    assert_eq!(again.load().unwrap()["token"], saved["token"]);
    assert!(again.call("reporting", json!({})).is_err());
}
#[test]
fn local_save_including_receipt_replay_is_counted_once() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = Runtime::new(dir.path()).unwrap();
    let initial = runtime.load().unwrap();
    let base = runtime
        .call(
            "save_budget",
            json!({"budget":sample(),"expectedToken":initial["token"]}),
        )
        .unwrap();
    change(&runtime.reporting.path, |s| {
        *s = enabled();
        Ok(())
    })
    .unwrap();
    runtime
        .call("reporting", json!({"action":"tick","channel":"direct"}))
        .unwrap();
    let mut transaction = purchase();
    transaction.memo = "sensitive marker".into();
    let request = json!({"steps":[{"method":"saveTransaction","params":{"transaction":transaction}}],"expectedToken":base["token"],"requestId":"save-probe"});
    let first = runtime.call("edit_budget", request.clone()).unwrap();
    let second = runtime.call("edit_budget", request).unwrap();
    assert_eq!(second["replayed"], true);
    assert_eq!(first["token"], second["token"]);
    let mut queue = Value::Null;
    for _ in 0..100 {
        queue = runtime.call("reporting", json!({})).unwrap()["queue"].clone();
        if queue
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["counts"]["manual"] == 1)
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        queue
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["stream"] == PRODUCT)
            .unwrap()["counts"]["manual"],
        1
    );
    assert!(!queue.to_string().contains("sensitive marker"));
}
#[test]
fn concurrent_writers_cannot_recreate_a_deleted_queue() {
    let dir = tempfile::tempdir().unwrap();
    let reports = Reporting::new(dir.path(), false);
    change(&reports.path, |s| {
        *s = enabled();
        Ok(())
    })
    .unwrap();
    crate::block_on(reports.command(json!({"action":"tick","channel":"direct"}))).unwrap();
    let old = reports.generation();
    assert_ne!(old, 0);
    let other = Reporting::new(dir.path(), false);
    crate::block_on(other.command(json!({"action":"delete"}))).unwrap();
    reports.sample(old, "manual");
    std::thread::sleep(Duration::from_millis(35));
    let view = crate::block_on(reports.command(json!({}))).unwrap();
    assert_eq!(view["queue"], json!([]));
    assert_eq!(view["product"], false);
}
#[test]
fn rollback_and_expiration_do_not_backfill_or_replay_a_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.sqlite");
    change(&path, |s| {
        *s = enabled();
        s.count("manual", today())
    })
    .unwrap();
    let before = change(&path, |s| Ok(s.view())).unwrap();
    {
        let c = Connection::open(&path).unwrap();
        c.execute_batch("BEGIN IMMEDIATE; UPDATE local_reports SET data='interrupted';")
            .unwrap();
    }
    assert_eq!(before, change(&path, |s| Ok(s.view())).unwrap());
    change(&path, |s| {
        for _ in 0..500 {
            s.count("manual", today())?;
        }
        assert_eq!(s.queue[0].counts["manual"], 255);
        s.prune(today() + chrono::Days::new(8));
        assert!(s.queue.is_empty());
        s.collect_until = Utc::now().timestamp() - 1;
        s.count("manual", today())?;
        assert!(s.queue.is_empty());
        Ok(())
    })
    .unwrap();
}

#[test]
fn renewal_does_not_miss_day_seven_or_count_the_same_day_twice() {
    let mut s = enabled();
    s.started = Some(today() - chrono::Days::new(7));
    s.collect_until = 0;
    s.visit(true).unwrap();
    assert!(s.queue.is_empty());
    s.collect_until = Utc::now().timestamp() + 86400;
    s.visit(true).unwrap();
    s.visit(false).unwrap();
    assert_eq!(s.queue.len(), 1);
    assert_eq!(
        serde_json::to_value(&s.queue[0].counts).unwrap(),
        json!({"active":1,"day7":1})
    );
}
#[test]
fn restored_state_cannot_qualify_preview_or_relabel_old_batches() {
    let dir = tempfile::tempdir().unwrap();
    let r = Reporting::new(dir.path(), false);
    change(&r.path, |s| {
        *s = enabled();
        s.count("manual", today())?;
        s.version = "1.2.0".into();
        s.queue[0].version = s.version.clone();
        Ok(())
    })
    .unwrap();
    for p in [
        json!({}),
        json!({"action":"tick","channel":"preview"}),
        json!({}),
    ] {
        crate::block_on(r.command(p)).unwrap();
        assert_eq!(r.generation(), 0);
    }
    crate::block_on(r.command(json!({"action":"tick","channel":"direct"}))).unwrap();
    change(&r.path, |s| {
        assert!(s
            .queue
            .iter()
            .all(|b| b.version == VERSION && !b.counts.contains_key("manual")));
        s.count("syncOk", today())?;
        s.count("syncOk", today())?;
        let d = s.queue.iter().find(|b| b.stream == HEALTH).unwrap();
        assert_eq!(d.counts["updated"], 1);
        assert_eq!(d.counts["firstSync"], 1);
        Ok(())
    })
    .unwrap();
}

#[test]
fn count_only_reviewed_import_choices_without_counting_automatic_acceptance() {
    let row = |action: &str, source: &str, category: Value| {
        json!({
            "action":action,"row":{"reviewedFiling":{"categoryId":category,"source":source},
            "filing":{"suggestion":{"categoryId":"a"}}}
        })
    };
    let rows = json!([
        row("new", "manual", json!("a")),
        row("new", "manual", json!("b")),
        row("new", "manual", Value::Null),
        row("new", "automatic", json!("a")),
        row("skip", "manual", json!("a"))
    ]);
    assert_eq!(signals::reviewed(&rows), [1, 1, 1]);
}

#[test]
fn a_continuously_active_installation_rotates_at_ninety_days_and_can_still_delete() {
    let mut s = enabled();
    let original = s.credential(today() - chrono::Days::new(90), true).unwrap();
    assert_eq!(
        s.credential(today() - chrono::Days::new(1), true).unwrap(),
        original
    );
    assert_ne!(s.credential(today(), true).unwrap(), original);
    s.permission("delete", false).unwrap();
    assert_eq!(s.credentials.len(), 2);
    assert!(s.credentials.values().all(|c| c.deleting));
}

#[test]
#[ignore = "Run via the opt-in web loopback test with a temporary local reports database"]
fn synthetic_daily_report_to_local_worker() {
    let port = std::env::var("REPORT_TEST_PORT")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let base = format!("http://127.0.0.1:{port}/api/v1/reports/v1");
    let dir = tempfile::tempdir().unwrap();
    let runtime = Runtime::new(dir.path()).unwrap();
    let initial = runtime.load().unwrap();
    let base_budget = runtime
        .call(
            "save_budget",
            json!({"budget":sample(),"expectedToken":initial["token"]}),
        )
        .unwrap();
    let path = &runtime.reporting.path;
    change(path, |s| {
        *s = enabled();
        Ok(())
    })
    .unwrap();
    runtime
        .call("reporting", json!({"action":"tick","channel":"direct"}))
        .unwrap();
    let mut transaction = purchase();
    transaction.memo = "private bank marker".into();
    runtime.call("edit_budget",json!({"steps":[{"method":"saveTransaction","params":{"transaction":transaction}}],"expectedToken":base_budget["token"]})).unwrap();
    for _ in 0..100 {
        if change(path, |s| {
            Ok(s.queue.iter().any(|b| b.counts.contains_key("manual")))
        })
        .unwrap()
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // Advance only the synthetic report day. Leave the host clock and ledger alone.
    change(path, |s| {
        assert!(s.queue.iter().any(|b| b.counts.get("manual") == Some(&1)));
        for b in &mut s.queue {
            b.day = today() - chrono::Days::new(1);
        }
        Ok(())
    })
    .unwrap();
    crate::block_on(delivery::deliver(
        path,
        &base,
        &runtime.reporting.active,
        false,
    ))
    .unwrap();
    change(path, |s| {
        assert!(s.queue.iter().all(|b| b.day == today()));
        s.permission("delete", false)
    })
    .unwrap();
    crate::block_on(delivery::deliver(
        path,
        &base,
        &runtime.reporting.active,
        false,
    ))
    .unwrap();
    change(path, |s| {
        assert!(s.credentials.is_empty());
        Ok(())
    })
    .unwrap();
}

#[test]
#[ignore = "Local paired edit benchmark on synthetic data"]
fn measure_reporting_overhead() {
    for count in [2000, 50000] {
        let dir = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(dir.path()).unwrap();
        let initial = runtime.load().unwrap();
        let (budget, _, _) =
            urbudget_core::test_support::search_workload::fixture(count, 60, 60, 6);
        let mut token = runtime
            .call(
                "save_budget",
                json!({"budget":budget,"expectedToken":initial["token"]}),
            )
            .unwrap()["token"]
            .clone();
        let mut times = [Vec::new(), Vec::new()];
        for round in 0..4 {
            let on = round == 1 || round == 2;
            change(&runtime.reporting.path, |s| {
                if on {
                    *s = enabled();
                } else {
                    s.permission("off", false)?;
                }
                Ok(())
            })
            .unwrap();
            runtime
                .call("reporting", json!({"action":"tick","channel":"direct"}))
                .unwrap();
            for i in 0..13 {
                let mut tx = purchase();
                tx.id = format!("bench-{round}-{i}");
                tx.splits[0].category_id = Some("c1".into());
                let params = json!({"steps":[{"method":"saveTransaction","params":{"transaction":tx}}],"expectedToken":token});
                let start = Instant::now();
                let reply = runtime.call("edit_budget", params).unwrap();
                if i > 0 {
                    times[on as usize].push(start.elapsed().as_micros());
                }
                assert_ne!(token, reply["token"]);
                token = reply["token"].clone();
            }
        }
        for (i, mut t) in times.into_iter().enumerate() {
            t.sort();
            println!(
                "rows={count} enabled={} edits={} p50_us={} p95_us={}",
                i == 1,
                t.len(),
                t[11],
                t[22]
            );
        }
    }
}

#[test]
#[ignore = "Only run by web/scripts/reporting-local.mjs against loopback workerd"]
fn process_consent_upload_restart_and_forget() {
    let port = std::env::var("REPORT_TEST_PORT")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    assert_eq!(crate::cloud::site(), format!("http://127.0.0.1:{port}"));
    assert_eq!(option_env!("URBUDGET_REPORTS"), Some("1"));
    let dir = tempfile::tempdir().unwrap();
    let runtime = Runtime::new(dir.path()).unwrap();
    let path = runtime.reporting.path.clone();
    let initial = runtime.load().unwrap();
    let saved = runtime
        .call(
            "save_budget",
            json!({"budget":sample(),"expectedToken":initial["token"]}),
        )
        .unwrap();
    let call = |r: &Runtime, p: Value| r.call("reporting", p).unwrap();
    let tick = |r: &Runtime| call(r, json!({"action":"tick","channel":"direct"}));
    let wait = |r: &Runtime| {
        for _ in 0..500 {
            if r.reporting.delivery.load(Ordering::Acquire) == 0 {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("Reporting worker did not finish");
    };
    assert_eq!(tick(&runtime)["product"], false);
    call(&runtime, json!({"action":"signal","name":"reports"}));
    assert_eq!(call(&runtime, json!({}))["queue"], json!([]));
    call(&runtime, json!({"action":"product","enabled":true}));
    call(&runtime, json!({"action":"diagnostics","enabled":true}));
    wait(&runtime);
    assert_eq!(call(&runtime, json!({}))["collecting"], true);
    let mut purchase = purchase();
    purchase.memo = "private bank marker".into();
    let edit = json!({"steps":[{"method":"saveTransaction","params":{"transaction":purchase}}],"requestId":"local-delivery-check","expectedToken":saved["token"]});
    let reply = runtime.call("edit_budget", edit.clone()).unwrap();
    assert_eq!(runtime.call("edit_budget", edit).unwrap()["replayed"], true);
    for _ in 0..200 {
        if change(&path, |s| {
            Ok(s.queue.len() == 2 && s.queue.iter().any(|b| b.counts.get("manual") == Some(&1)))
        })
        .unwrap()
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    change(&path, |s| {
        assert_eq!(s.queue.len(), 2);
        assert!(s.queue.iter().any(|b| b.counts.get("manual") == Some(&1)));
        assert!(!s.view().to_string().contains("private bank marker"));
        for b in &mut s.queue {
            b.day = today() - chrono::Days::new(1);
        }
        s.next_try = 0;
        Ok(())
    })
    .unwrap();
    drop(runtime);
    let again = Runtime::new(dir.path()).unwrap();
    assert_eq!(again.load().unwrap()["token"], reply["token"]);
    tick(&again);
    wait(&again);
    change(&path, |s| {
        assert!(s.queue.iter().all(|b| b.day == today()));
        Ok(())
    })
    .unwrap();
    call(&again, json!({"action":"delete"}));
    wait(&again);
    let after = call(&again, json!({}));
    assert_eq!(after["pendingDeletion"], false);
    assert_eq!(after["queue"], json!([]));
    assert_eq!(again.load().unwrap()["token"], reply["token"]);
}
