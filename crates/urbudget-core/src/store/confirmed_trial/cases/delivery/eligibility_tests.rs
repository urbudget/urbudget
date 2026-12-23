use super::*;

fn command(field: &str, value: &str) -> Value {
    if field == "status" {
        json!({"method":"workflow","params":{"action":{"type":"bulk","operation":"status","ids":["tx"],"accountId":"card","value":value}}})
    } else {
        json!({"method":"saveTransaction","params":{"transaction":{"id":"tx",field:value},"removeFields":[]}})
    }
}

pub(super) fn change(s: &mut Store, field: &str, value: &str) -> Check<(Edit, Summary)> {
    s.saved_light()?;
    Ok(s.edit_steps(
        &s.status()?.token,
        serde_json::from_value(json!([command(field, value)]))?,
        "2026-10",
        Some("2026-10"),
        None,
    )?)
}

#[test]
fn ordinary_payee_and_status_are_exact() -> Check<()> {
    for (field, values) in [
        ("payee", ["Café", "Café", "Shop"]),
        ("status", ["uncleared", "cleared", "uncleared"]),
    ] {
        let (dir, mut d, mut b) = Device::new(3)?;
        for (i, value) in values.into_iter().enumerate() {
            let (_, summary) = change(&mut d.store, field, value)?;
            let next = expected(&mut d.store, &b)?;
            assert_eq!(
                json!(summary),
                json!(edit_totals(&next.base, "2026-10", Some("2026-10"), None)?)
            );
            let actions = d.store.ordered_publication()?;
            let full = Store::resolve_upload(&b, actions, true)?;
            if b.base.schema_version != next.base.schema_version {
                // A schema upgrade must go through the complete publisher.
                assert!(d.store.plan_posting()?.is_none());
                d.deliver(&b, false, &next.remote_version)?;
                assert_eq!(snapshot(&d.path)?.0, next);
                b = next;
                continue;
            }
            let draft = d
                .store
                .plan_posting()?
                .ok_or_else(|| format!("not eligible: {field} {i}"))?;
            assert_eq!(full.page(), Some(draft.page()));
            let req = d.freeze(&b, true)?;
            if i == 1 {
                d = Device::open(dir.path(), &d.id)?;
            }
            assert_eq!(d.store.pending_upload()?.unwrap().candidate, next.base);
            let slot = d.reserve(&req)?;
            let r = reply(&slot, Some(&next.remote_version));
            d.record(&slot, &r)?;
            d.store
                .settle_history(&d.lib, "test", Some(&next.remote_version), &r)?;
            d.finish(&slot)?;
            assert_eq!(snapshot(&d.path)?.0, next);
            b = next;
        }
        migrate(&d.path, false)?;
        assert_eq!(Store::open(&d.path)?.sync_binding()?.unwrap(), b);
    }
    Ok(())
}

use sync::journal::history::visibility::{trial::Authority, Permission};

pub(super) fn open_gate(root: &Path) {
    crate::gate::install(
        root,
        std::sync::Arc::new(|a| {
            if a == "test" {
                crate::gate::Answer::Open
            } else {
                crate::gate::Answer::SignIn
            }
        }),
    );
}

pub(super) fn shared(
    n: usize,
    role: &str,
) -> Check<(tempfile::TempDir, Device, Binding, Authority)> {
    let (root, mut d, mut b) = Device::new(n)?;
    open_gate(root.path());
    // Unrelated private fields grow with the register, even though
    // the touched row and its visible references are held fixed.
    for (i, row) in b
        .base
        .transactions
        .iter_mut()
        .enumerate()
        .skip(1)
        .step_by(4)
    {
        row.extra
            .insert("importedPayee".into(), json!(format!("private-bank-{i}")));
    }
    let row = &mut b.base.transactions[0];
    row.extra
        .insert("importedPayee".into(), json!("private-original"));
    row.extra.insert("futurePublic".into(), json!("learned"));
    row.extra
        .insert("futureLocal".into(), json!("private-unknown"));
    b.base
        .extra
        .insert("smsImportedMessageIds".into(), json!(["private-import"]));
    b.base
        .extra
        .insert("assistantNotes".into(), json!({"home":"private-note"}));
    b.base
        .extra
        .insert("simplefin".into(), json!({"banks":["private-link"]}));
    b.base.extra.insert("bankImportMatches".into(), json!({}));
    b.writers.confirmed.insert(
        "transactions/tx/importedPayee".into(),
        "private-writer".into(),
    );
    b.writers.confirmed.insert(
        "transactions/tx/futurePublic".into(),
        "learned-writer".into(),
    );
    b.remote_version = "3".into();
    let status = d
        .store
        .receive_actions(&b.base, &d.store.status()?.token, &b, &[], false)?;
    b.acknowledged_local_revision = status.revision;
    let mut own = sync::OwnRecord {
        stamp: 5,
        ..Default::default()
    };
    own.view.learned.insert("futurePublic".into());
    own.known = own.view.personal(&b.base);
    d.store.set_own_record(&own)?;
    d.store.set_resource_access("test", "member", 8, role)?;
    let authority = approval(&b, role);
    assert_eq!(d.store.sync_binding()?.as_ref(), Some(&b));
    Ok((root, d, b, authority))
}

pub(super) fn approval(b: &Binding, role: &str) -> Authority {
    let observed = Permission {
        uid: "resource-a".into(),
        grant: "member".into(),
        role: role.into(),
        write_revision: 8,
        epoch: 4,
        roster: 6,
        personal: 5,
        owner_key_id: "trusted-owner".into(),
        member_key_id: if role == "owner" {
            "trusted-owner"
        } else {
            "trusted-editor"
        }
        .into(),
    };
    Authority {
        identity: b.identity.clone(),
        version: b.remote_version.clone(),
        verified: Some(observed.clone()),
        observed,
        rotating: false,
        paused: false,
    }
}

fn draft(d: &mut Device, b: &Binding, a: &Authority) -> Check<UploadIntent<Posting>> {
    let posting = d.store.plan_for(Some(a))?.ok_or("missing shared memo")?;
    let mut req = d.request(
        b,
        d.store.status()?.revision,
        &json!([posting.action()]),
        posting,
        true,
    )?;
    req.manifest["resource"] = a.observed.resource();
    let c = &mut req.manifest["payload"]["context"];
    c["accountId"] = json!("resource");
    c["budgetId"] = json!(a.observed.uid);
    c["keyGeneration"] = json!(a.observed.epoch.to_string());
    Ok(req)
}
pub(super) fn reserve(d: &mut Device, r: &Request, a: &Authority) -> Check<DeliverySlot> {
    let proof = d.store.witness_for(r, Some(a))?;
    Ok(d.lib.reserve_history(&d.id, r, proof)?)
}
pub(super) fn freeze(d: &mut Device, b: &Binding, a: &Authority) -> Check<Request> {
    let intent = draft(d, b, a)?;
    Ok(d.store
        .freeze_for(intent, &d.store.status()?.token, Some(a))?)
}

#[test]
fn editor_and_owner_match_both_audiences_across_restart() -> Check<()> {
    for role in ["owner", "editor"] {
        let (dir, mut d, mut b, mut auth) = shared(8, role)?;
        let own = d.store.own_record()?;
        for (i, memo) in ["changed", "changed", "another"].into_iter().enumerate() {
            queue_memos(&mut d.store, &[memo])?;
            let next = expected(&mut d.store, &b)?;
            let reference =
                Store::resolve_shared(&b, d.store.ordered_publication()?, true, &own.view)?;
            assert_eq!(reference.budget(), &next.base);
            assert_eq!(reference.writers(), &next.writers.confirmed);
            let draft = draft(&mut d, &b, &auth)?;
            assert_eq!(reference.page(), Some(draft.candidate.page()));
            let (received, owners) = Store::install_page(
                own.view.shared(&b.base).into_owned(),
                draft.candidate.page().clone(),
                own.view.shared_writers(&b.writers.confirmed),
            )?;
            assert_eq!(reference.wire(), (&received, &owners));
            let visible = serde_json::to_string(&(&received, &owners, draft.candidate.page()))?;
            assert!(!visible.contains("private-"));
            assert!(visible.contains("learned-writer"));
            let req = d
                .store
                .freeze_for(draft, &d.store.status()?.token, Some(&auth))?;
            if i == 1 {
                d = Device::open(dir.path(), &d.id)?;
            }
            assert!(d.reserve(&req).is_err());
            let slot = reserve(&mut d, &req, &auth)?;
            let r = reply(&slot, Some(&next.remote_version));
            d.record(&slot, &r)?;
            if i == 2 {
                d = Device::open(dir.path(), &d.id)?;
            }
            d.store
                .settle_history(&d.lib, "test", Some(&next.remote_version), &r)?;
            d.finish(&slot)?;
            assert_eq!(d.store.sync_binding()?.unwrap(), next);
            assert_eq!(d.store.own_record()?, own);
            assert_eq!(d.store.saved_light()?.0, &next.base);
            assert!(!d.store.sync_dirty()?);
            b = next;
            auth.version = b.remote_version.clone();
        }
        assert!(migrate(&d.path, false).is_err());
    }
    Ok(())
}

#[test]
fn change_of_authority_stops_a_new_send_even_after_restart() -> Check<()> {
    let (root, mut d, b, auth) = shared(2, "editor")?;
    queue_memos(&mut d.store, &["unsent"])?;
    let make_changes: [fn(&mut Authority); 14] = [
        |a| a.verified = None,
        |a| a.rotating = true,
        |a| a.paused = true,
        |a| a.observed.role = "viewer".into(),
        |a| a.observed.write_revision += 1,
        |a| a.observed.grant.push('x'),
        |a| a.observed.epoch += 1,
        |a| a.observed.personal += 1,
        |a| a.observed.owner_key_id.push('x'),
        |a| a.observed.member_key_id.push('x'),
        |a| a.observed.roster += 1,
        |a| a.observed.uid.push('x'),
        |a| a.identity.account_id.push('x'),
        |a| a.version = "5".into(),
    ];
    for mutate in make_changes {
        let mut bad = auth.clone();
        mutate(&mut bad);
        assert!(d.store.plan_for(Some(&bad)).is_err());
        let good = draft(&mut d, &b, &auth)?;
        assert!(d
            .store
            .freeze_for(good, &d.store.status()?.token, Some(&bad))
            .is_err());
        assert!(d.store.pending_request()?.is_none());
    }
    for key in ["epoch", "grant", "roster", "writeRevision", "uid"] {
        let mut req = draft(&mut d, &b, &auth)?;
        req.manifest["resource"][key] = json!("another");
        assert!(d
            .store
            .freeze_for(req, &d.store.status()?.token, Some(&auth))
            .is_err());
    }
    let req = freeze(&mut d, &b, &auth)?;
    d = Device::open(root.path(), &d.id)?;
    for mutate in make_changes {
        let mut bad = auth.clone();
        mutate(&mut bad);
        assert!(reserve(&mut d, &req, &bad).is_err());
    }
    let mut next = auth.clone();
    next.observed.epoch += 1;
    next.verified = Some(next.observed.clone());
    assert!(reserve(&mut d, &req, &next).is_err());
    assert!(d.lib.pending_delivery("test")?.is_none());
    assert_eq!(d.lib.account_state("test")?["nextSequence"], "1");
    let slot = reserve(&mut d, &req, &auth)?;
    let mut stale = auth.clone();
    stale.rotating = true;
    assert!(reserve(&mut d, &req, &stale).is_err());
    assert_eq!(d.lib.pending_delivery("test")?, Some(slot.clone()));
    // Probe and settle the old receipt without authorizing a fresh send.
    queue_memos(&mut d.store, &["later"])?;
    d.store.set_resource_access("test", "member", 9, "viewer")?;
    assert!(reserve(&mut d, &req, &auth).is_err());
    let r = reply(&slot, Some("4"));
    d.record(&slot, &r)?;
    d = Device::open(root.path(), &d.id)?;
    d.store.settle_history(&d.lib, "test", Some("4"), &r)?;
    d.finish(&slot)?;
    assert_eq!(
        d.store.sync_binding()?.unwrap().base.transactions[0].memo,
        "unsent"
    );
    assert_eq!(d.store.saved_light()?.0.transactions[0].memo, "later");
    assert!(d.store.sync_dirty()?);
    assert!(d.store.plan_for(Some(&auth)).is_err());
    Ok(())
}

#[test]
fn identical_stamps_cannot_hide_unsettled_or_reclassified_fields() -> Check<()> {
    for learned in [false, true] {
        for phase in ["before", "planned", "sealed"] {
            let (root, mut d, b, auth) = shared(2, "owner")?;
            let mut own = d.store.own_record()?;
            if learned {
                own.view.learned.insert("futureLocal".into());
            } else {
                own.known.remove("b/assistantNotes");
            }
            if phase == "before" {
                d.store.set_own_record(&own)?;
                queue_memos(&mut d.store, &["keep"])?;
                assert!(d.store.plan_for(Some(&auth))?.is_none());
            } else {
                queue_memos(&mut d.store, &["keep"])?;
                if phase == "planned" {
                    let pending = draft(&mut d, &b, &auth)?;
                    d.store.set_own_record(&own)?;
                    assert!(d
                        .store
                        .freeze_for(pending, &d.store.status()?.token, Some(&auth))
                        .is_err());
                } else {
                    let req = freeze(&mut d, &b, &auth)?;
                    let proof = d.store.witness_for(&req, Some(&auth))?;
                    d.store.set_own_record(&own)?;
                    assert!(d.lib.reserve_history(&d.id, &req, proof).is_err());
                    d = Device::open(root.path(), &d.id)?;
                    assert!(reserve(&mut d, &req, &auth).is_err());
                    assert_eq!(d.store.pending_request()?, Some(req));
                }
            }
            assert!(d.lib.pending_delivery("test")?.is_none());
            assert!(d.store.sync_dirty()?);
        }
    }
    Ok(())
}

#[test]
fn shared_payee_uses_checked_full_publication() -> Check<()> {
    let (_dir, mut d, b, a) = shared(1, "editor")?;
    change(&mut d.store, "payee", "New vendor")?;
    assert!(d.store.plan_for(Some(&a))?.is_none());
    let next = expected(&mut d.store, &b)?;
    let own = d.store.own_record()?;
    let req = complete(&mut d, &b, &a)?;
    let slot = reserve(&mut d, &req, &a)?;
    let r = reply(&slot, Some("4"));
    d.record(&slot, &r)?;
    d.store.settle_history(&d.lib, "test", Some("4"), &r)?;
    d.finish(&slot)?;
    assert_eq!(d.store.sync_binding()?.unwrap(), next);
    assert_eq!(d.store.own_record()?, own);
    Ok(())
}

pub(super) fn complete(d: &mut Device, b: &Binding, a: &Authority) -> Check<Request> {
    let status = d.store.status()?;
    let own = d.store.own_record()?;
    let actions = d.store.ordered_publication()?;
    let publication = Store::resolve_shared(b, actions.clone(), false, &own.view)?;
    let mut req = d.request(b, status.revision, &actions, publication, false)?;
    req.manifest["resource"] = a.observed.resource();
    let c = &mut req.manifest["payload"]["context"];
    c["accountId"] = json!("resource");
    c["budgetId"] = json!(a.observed.uid);
    c["keyGeneration"] = json!(a.observed.epoch.to_string());
    let req = delivery::freeze_complete(&mut d.store, req, &status.token, Some(a))?.into_request();
    Ok(req)
}

fn send(d: &mut Device, b: &Binding, auth: Option<&Authority>, v: &str) -> Check<()> {
    if let Some(a) = auth {
        let req = freeze(d, b, a)?;
        let slot = reserve(d, &req, a)?;
        let receipt = reply(&slot, Some(v));
        d.record(&slot, &receipt)?;
        d.store.settle_history(&d.lib, "test", Some(v), &receipt)?;
        d.finish(&slot)
    } else {
        d.deliver(b, true, v)
    }
}

#[test]
#[ignore = "run with history-allocations, one process"]
fn posting_cost() -> Check<()> {
    for kind in ["payee", "status", "owner", "editor"] {
        let mut first = None;
        for n in [500, 5000, 50000] {
            let (_root, mut d, mut b, mut grant) = if matches!(kind, "owner" | "editor") {
                let (root, d, b, a) = shared(n, kind)?;
                (root, d, b, Some(a))
            } else {
                let (root, d, b) = Device::new(n)?;
                (root, d, b, None)
            };
            let field = if grant.is_some() { "memo" } else { kind };
            if field == "status" {
                change(&mut d.store, field, "uncleared")?;
                d.deliver(&b, false, "3")?;
                b = d.store.sync_binding()?.unwrap();
            }
            let dense = std::env::var_os("URBUDGET_QA_DENSE_WRITERS").is_some();
            if dense {
                for row in b.base.transactions.iter().skip(1) {
                    b.writers.confirmed.insert(
                        format!("transactions/{}/memo", row.id),
                        format!("prior-{}", row.id),
                    );
                }
                b.remote_version = (sync::decimal(&b.remote_version)? + 1).to_string();
                let status =
                    d.store
                        .receive_actions(&b.base, &d.store.status()?.token, &b, &[], false)?;
                b.acknowledged_local_revision = status.revision;
                assert_eq!(d.store.sync_binding()?.as_ref(), Some(&b));
                if let Some(a) = grant.as_mut() {
                    a.version = b.remote_version.clone();
                }
            }
            let mut v = sync::decimal(&b.remote_version)? + 1;
            sync_metrics::start(allocated);
            change(
                &mut d.store,
                field,
                if field == "status" {
                    "cleared"
                } else {
                    "prime"
                },
            )?;
            send(&mut d, &b, grant.as_ref(), &v.to_string())?;
            let cold = sync_metrics::finish();
            b = d.store.sync_binding()?.unwrap();
            if let Some(a) = grant.as_mut() {
                a.version = b.remote_version.clone();
            }
            let mut save = 0;
            let mut delivery = 0;
            let mut reference = 0;
            let mut time = 0;
            for i in 0..6 {
                v += 1;
                let text = if field == "status" {
                    ["uncleared", "cleared"][i % 2]
                } else {
                    ["one", "two"][i % 2]
                };
                let before = allocated();
                change(&mut d.store, field, text)?;
                save += allocated() - before;
                if i == 0 {
                    let actions = d.store.ordered_publication()?;
                    let initial = allocated();
                    let reference_plan = if grant.is_some() {
                        let own = d.store.own_record()?;
                        assert_eq!(
                            crate::audience::settle(
                                &own.view,
                                &own.known,
                                &b.base,
                                d.store.saved_light()?.0
                            ),
                            own.known
                        );
                        Store::resolve_shared(&b, actions, true, &own.view)?
                    } else {
                        Store::resolve_upload(&b, actions, true)?
                    };
                    assert!(reference_plan.page().is_some());
                    reference = allocated() - initial;
                    sync_metrics::start(allocated);
                }
                let now = std::time::Instant::now();
                let before = allocated();
                send(&mut d, &b, grant.as_ref(), &v.to_string())?;
                delivery += allocated() - before;
                time += now.elapsed().as_micros();
                b.remote_version = v.to_string();
                if let Some(a) = grant.as_mut() {
                    a.version = b.remote_version.clone();
                }
            }
            let report = sync_metrics::finish();
            let (save, delivery) = (save / 6, delivery / 6);
            let metric = |key: &str| report.get(key).map_or(0, |m| m.allocations / 6);
            eprintln!("POST {kind} n={n} dense={dense} save={save} deliver={delivery} us={} full_resolve={reference} cold_own={} warm_own={} settle={} filter={} join={} cold_reads={}",
                time/6,cold.get("personal_read_bytes").map_or(0,|m|m.units),metric("personal_read"),metric("personal_settle"),metric("audience_filter"),metric("audience_join"),
                report.get("confirmed_cold_read").map_or(0,|m|m.units));
            if cfg!(unix) {
                let (s, d) = *first.get_or_insert((save, delivery));
                assert!(save <= s + 65536 && delivery <= d + 65536);
                assert!(!report.contains_key("confirmed_cold_read"));
                assert!(!report.contains_key("personal_read"));
                assert!(!report.contains_key("parent_replace"));
                if n == 50000 && cfg!(feature = "history-allocations") {
                    assert!(delivery < reference);
                }
            }
            let actual = d.store.sync_binding()?.unwrap();
            assert_eq!(actual.remote_version, b.remote_version);
            assert_eq!(d.store.saved_light()?.0, &actual.base);
        }
    }
    Ok(())
}

#[test]
fn locked_after_planning_cannot_reserve_or_repeat_a_send() -> Check<()> {
    for role in ["owner", "editor"] {
        let (root, mut d, b, auth) = shared(2, role)?;
        queue_memos(&mut d.store, &["survives"])?;
        let req = freeze(&mut d, &b, &auth)?;
        for reserved in [false, true] {
            let slot = d.lib.pending_delivery("test")?;
            assert_eq!(slot.is_some(), reserved);
            let witness = d.store.witness_for(&req, Some(&auth))?;
            crate::gate::install(
                root.path(),
                std::sync::Arc::new(|_| crate::gate::Answer::Unlock),
            );
            assert!(d.lib.reserve_history(&d.id, &req, witness).is_err());
            if role == "editor" && reserved {
                assert!(resume(root.path(), &d.id, "shared").is_err());
                assert!(!root.path().join("remote.db").exists());
            }
            assert_eq!(d.lib.pending_delivery("test")?, slot);
            open_gate(root.path());
            d = Device::open(root.path(), &d.id)?;
            assert_eq!(d.store.pending_request()?.as_ref(), Some(&req));
            let replay = reserve(&mut d, &req, &auth)?;
            if let Some(slot) = slot {
                assert_eq!(slot, replay);
            }
        }
        assert_eq!(d.store.saved_light()?.0.transactions[0].memo, "survives");
    }
    Ok(())
}

#[test]
fn shared_checkpoint_preserves_private_values_and_continues_after_reopen() -> Check<()> {
    let (root, mut d, mut b, mut auth) = shared(8, "owner")?;
    let own = d.store.own_record()?;
    for i in 0..=confirmed::MAX_STEPS + 1 {
        queue_memos(&mut d.store, &[&format!("step {i}")])?;
        let next = expected(&mut d.store, &b)?;
        let v = &next.remote_version;
        if i == confirmed::MAX_STEPS {
            assert!(d.store.plan_for(Some(&auth))?.is_none());
            let req = complete(&mut d, &b, &auth)?;
            let slot = reserve(&mut d, &req, &auth)?;
            let receipt = reply(&slot, Some(v));
            d.record(&slot, &receipt)?;
            d = Device::open(root.path(), &d.id)?;
            d.store.settle_history(&d.lib, "test", Some(v), &receipt)?;
            d.finish(&slot)?;
            d = Device::open(root.path(), &d.id)?;
        } else {
            send(&mut d, &b, Some(&auth), v)?;
        }
        // The conversion preflight correctly refuses shared files. Check
        // this history directly in a read transaction instead.
        let (actual, proof) = confirmed::snapshot(&d.store.connection, confirmed::read)?;
        assert_eq!(proof.head.steps, (i + 1) % (confirmed::MAX_STEPS + 1));
        assert_eq!(actual, next);
        assert_eq!(d.store.own_record()?, own);
        b = next;
        auth.version = b.remote_version.clone();
    }
    Ok(())
}

#[test]
fn a_multi_step_edit_to_a_single_row_requires_full_replay() -> Check<()> {
    let (_dir, mut d, b) = Device::new(1)?;
    d.store.saved_light()?;
    d.store.edit_steps(
        &d.store.status()?.token,
        serde_json::from_value(json!([command("payee", "first"), command("payee", "last")]))?,
        "2026-10",
        Some("2026-10"),
        None,
    )?;
    assert!(d.store.plan_posting()?.is_none());
    let next = expected(&mut d.store, &b)?;
    d.deliver(&b, false, &next.remote_version)?;
    assert_eq!(snapshot(&d.path)?.0, next);
    Ok(())
}

#[test]
fn undo_after_reopen_replays_the_confirmed_decision_in_full() -> Check<()> {
    for field in ["memo", "payee", "status"] {
        let (dir, mut d, mut b, grant) = if field == "memo" {
            let (dir, d, b, a) = shared(4, "editor")?;
            (dir, d, b, Some(a))
        } else {
            let (dir, d, b) = Device::new(4)?;
            (dir, d, b, None)
        };
        if field == "status" {
            change(&mut d.store, field, "uncleared")?;
            d.deliver(&b, false, "3")?;
            b = d.store.sync_binding()?.unwrap();
        }
        let own = d.store.own_record()?;
        let value = if field == "status" {
            "cleared"
        } else {
            "new text"
        };
        let (edit, _) = change(&mut d.store, field, value)?;
        let accepted = expected(&mut d.store, &b)?;
        send(&mut d, &b, grant.as_ref(), &accepted.remote_version)?;
        d = Device::open(dir.path(), &d.id)?;
        assert_eq!(d.store.sync_binding()?.as_ref(), Some(&accepted));
        d.store.history_step(
            &d.store.status()?.token,
            edit.inverse,
            edit.status.revision,
            false,
        )?;
        let restored = expected(&mut d.store, &accepted)?;
        assert_eq!(restored.base, b.base);
        let v = &restored.remote_version;
        if let Some(mut a) = grant {
            a.version = accepted.remote_version.clone();
            assert!(d.store.plan_for(Some(&a))?.is_none());
            let req = complete(&mut d, &accepted, &a)?;
            let slot = reserve(&mut d, &req, &a)?;
            let receipt = reply(&slot, Some(v));
            d.record(&slot, &receipt)?;
            d.store.settle_history(&d.lib, "test", Some(v), &receipt)?;
            d.finish(&slot)?;
        } else {
            assert!(d.store.plan_posting()?.is_none());
            d.deliver(&accepted, false, v)?;
        }
        assert_eq!(d.store.sync_binding()?.unwrap(), restored);
        assert_eq!(d.store.own_record()?, own);
        assert!(!d.store.sync_dirty()?);
    }
    Ok(())
}
