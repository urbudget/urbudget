//! Executable design for docs/plans/2026-12-21-ordered-edits.md.
//! Kept entirely in the test target. This is not a test of the shipping sync path.
#[path = "ordered_edits/facts.rs"]
mod facts;
#[path = "ordered_edits/replica.rs"]
mod replica;

use facts::{Edit::*, *};
use replica::*;
use urbudget_core::engine;

fn purchase(id: &str) -> Post {
    Post {
        source: leg("checking", &format!("{id}:0")),
        memo: String::new(),
        lines: vec![expense("a", -1000, "food")],
    }
}
fn purchases(ids: &[&str]) -> Facts {
    Facts {
        posts: ids
            .iter()
            .map(|id| (id.to_string(), purchase(id)))
            .collect(),
        ..Default::default()
    }
}
fn claim(bank_id: &str, id: &str) -> Edit {
    Assign(
        bank_id.into(),
        Claim {
            generation: format!("{id}:0"),
            account: "checking".into(),
            cents: -1000,
        },
    )
}
fn clear(id: &str, value: bool) -> Edit {
    Clear {
        generation: format!("{id}:0"),
        value,
    }
}
fn memo(id: &str, value: &str) -> Edit {
    Memo {
        post: id.into(),
        seen: String::new(),
        value: value.into(),
    }
}
fn amount(id: &str, value: i64) -> Edit {
    Amount(id.into(), "a".into(), value)
}
fn move_source(id: &str, account: &str, n: u32) -> Edit {
    Move {
        post: id.into(),
        split: None,
        account: account.into(),
        generation: format!("{id}:{n}"),
    }
}

fn balances(f: &Facts) -> [i64; 3] {
    let s = engine::calculate_at(&f.project(), "2026-10", "2026-10").unwrap();
    ["checking", "savings", "house"]
        .map(|id| s.accounts.iter().find(|a| a.id == id).unwrap().balance)
}

fn clients(s: &Server) -> [Client; 3] {
    ["A", "B", "C"].map(|name| Client::new(name, &s.head))
}

fn done(s: &mut Server, devices: &[Client; 3]) {
    let h = s.head.clone();
    for d in devices {
        d.sync(s);
        assert_eq!(d.current(), h.facts);
        assert!(d.outstanding().is_empty());
    }
    assert_eq!(s.head, h, "catch-up caused a publication");
    // No journal needed to initialize another client after missing every edit.
    assert_eq!(Client::new("fresh", &h).current(), h.facts);
}

#[test]
fn split_destination_and_amount_survive_in_both_orders() {
    for first in [0, 1] {
        let mut base = purchases(&["X"]);
        base.posts.get_mut("X").unwrap().lines = vec![
            expense("a", -600, "food"),
            Line {
                id: "b".into(),
                cents: -400,
                purpose: Purpose::Transfer(leg("savings", "b:0")),
            },
        ];
        let mut s = Server::new(base);
        let ds = clients(&s);
        ds[0].edit(vec![Move {
            post: "X".into(),
            split: Some("b".into()),
            account: "house".into(),
            generation: "b:1".into(),
        }]);
        ds[1].edit(vec![amount("X", -2600)]);
        ds[first].sync(&mut s);
        ds[1 - first].sync(&mut s);
        done(&mut s, &ds);
        assert_eq!(s.head.facts.posts["X"].total(), -3000);
        assert_eq!(balances(&s.head.facts), [497000, 500000, 500400]);
    }
}

#[test]
fn genesis_identifies_unkeyed_lines_before_insertion_and_reclassification() {
    for identical in [false, true] {
        for first in [0, 1] {
            let mut old = purchases(&["X"]);
            let left = expense("", -600, "food");
            let right = if identical {
                left.clone()
            } else {
                expense("", -400, "dining")
            };
            old.posts.get_mut("X").unwrap().lines = vec![left, right];
            let mut s = Server::new(old.clone());
            let ds = ["A", "B", "C"].map(|name| {
                let c = Client::new(
                    name,
                    &Head {
                        version: 0,
                        facts: old.clone(),
                    },
                );
                c.adopt(&s.head, false);
                c
            });
            let l = &ds[0].current().posts["X"].lines;
            assert_ne!(l[0].id, l[1].id);
            ds[0].edit(vec![Classify("X".into(), l[0].id.clone(), "coffee".into())]);
            ds[1].edit(vec![
                Amount("X".into(), l[1].id.clone(), -2300),
                Append("X".into(), expense("B-1", -100, "dining")),
            ]);
            ds[first].sync(&mut s);
            ds[1 - first].sync(&mut s);
            done(&mut s, &ds);
            let p = &s.head.facts.posts["X"];
            assert_eq!(p.lines[0], expense(&l[0].id, -600, "coffee"));
            assert_eq!(p.lines[1].id, l[1].id);
            assert_eq!(p.lines[1].cents, -2300);
            assert_eq!(p.lines[2], expense("B-1", -100, "dining"));
            assert_eq!(balances(&s.head.facts)[0], 497000);
        }
    }
}

#[test]
fn earlier_of_two_claims_can_change_owner_and_next_purchase_syncs() {
    for first in [0, 1] {
        let mut s = Server::new(purchases(&["X", "Y"]));
        let ds = clients(&s);
        ds[0].edit(vec![claim("first", "X")]);
        ds[0].edit(vec![claim("second", "X")]);
        ds[1].edit(vec![claim("first", "Y")]);
        ds[first].sync(&mut s);
        let last = &ds[1 - first];
        last.sync(&mut s);
        assert!(matches!(last.last_loss(), Some(Displaced::Claim(key,_)) if key=="first"));
        last.edit(vec![Create("next".into(), purchase("next"))]);
        last.sync(&mut s);
        done(&mut s, &ds);
        let f = &s.head.facts;
        assert_eq!(f.owners.len(), 2);
        assert_eq!(
            f.owners["first"].generation,
            if first == 0 { "Y:0" } else { "X:0" }
        );
        assert_eq!(f.owners["second"].generation, "X:0");
        assert_eq!(f.posts.len(), 3);
        assert_eq!(balances(f)[0], 497000);
    }
}

fn collision(race: bool) -> Facts {
    let mut s = Server::new(purchases(&["X", "Y"]));
    let ds = clients(&s);
    let [a, b, c] = &ds;
    a.edit(vec![claim("bank", "X")]);
    b.edit(vec![claim("bank", "Y")]);
    let original = b.outstanding();
    a.sync(&mut s);
    c.sync(&mut s);
    c.edit(vec![amount("Y", -9900)]);
    if race {
        b.receive(&s.head);
        let f = b.prepare().unwrap();
        assert_eq!(f.candidate.owners["bank"].generation, "Y:0");
        c.sync(&mut s);
        let rejected = s.commit(&f);
        assert!(!rejected.accepted);
        // Lost rejection, retry from the immutable file, then crash inside acknowledgement.
        assert_eq!(b.prepare(), Some(f.clone()));
        assert_eq!(s.commit(&f), rejected);
        assert!(b.acknowledge(&rejected, true));
        assert_eq!(b.prepare(), Some(f));
        assert!(b.acknowledge(&rejected, false));
        assert_eq!(b.outstanding(), original);
        assert_eq!(
            b.last_loss(),
            None,
            "provisional displacement was committed"
        );
    } else {
        c.sync(&mut s);
    }
    b.sync(&mut s);
    done(&mut s, &ds);
    assert_eq!(s.head.version, 3, "invalid claim triggered another upload");
    assert!(matches!(b.last_loss(),Some(Displaced::Claim(_,claim)) if claim.generation=="Y:0"));
    s.head.facts
}

#[test]
fn correction_before_read_and_during_upload_have_identical_financial_results() {
    let f = collision(false);
    assert_eq!(collision(true), f);
    assert_eq!(f.owners["bank"].generation, "X:0");
    assert!(f.cleared(&f.posts["X"].source));
    assert!(!f.cleared(&f.posts["Y"].source));
    assert_eq!(f.posts["Y"].total(), -9900);
    assert_eq!(balances(&f)[0], 489100);
}

#[test]
fn moving_account_forgets_only_the_old_leg_even_after_memo_and_move_back() {
    let mut s = Server::new(purchases(&["X", "Y", "Z"]));
    let ds = clients(&s);
    let [a, b, c] = &ds;
    for id in ["X", "Y", "Z"] {
        a.edit(vec![clear(id, true)]);
        if id != "X" {
            a.edit(vec![clear(id, false)]);
            a.edit(vec![clear(id, true)]);
        }
    }
    a.edit(vec![memo("Z", "note")]);
    a.sync(&mut s);
    b.sync(&mut s);
    assert!(s
        .head
        .facts
        .posts
        .values()
        .all(|p| s.head.facts.cleared(&p.source)));
    for id in ["X", "Y", "Z"] {
        b.edit(vec![move_source(id, "savings", 1)]);
    }
    b.sync(&mut s);
    assert!(s
        .head
        .facts
        .posts
        .values()
        .all(|p| !s.head.facts.cleared(&p.source)));
    assert_eq!(balances(&s.head.facts), [500000, 497000, 500000]);
    b.edit(vec![move_source("X", "checking", 2)]);
    b.sync(&mut s);
    c.edit(vec![clear("X", true), memo("Y", "unrelated")]);
    c.sync(&mut s);
    done(&mut s, &ds);
    assert!(s
        .head
        .facts
        .posts
        .values()
        .all(|p| !s.head.facts.cleared(&p.source)));
    assert_eq!(s.head.facts.posts["Y"].memo, "unrelated");
    assert_eq!(s.head.facts.posts["Z"].memo, "note");
}

#[test]
fn one_verified_backup_survives_interrupted_adoption_and_many_clean_downloads() {
    let old = Head {
        version: 0,
        facts: purchases(&["X"]),
    };
    let mut s = Server::new(old.facts.clone());
    let a = Client::new("A", &s.head);
    let b = Client::new("B", &old);
    assert_eq!(b.backup_count(), 0);
    a.edit(vec![claim("bank", "X")]);
    a.sync(&mut s);
    b.adopt(&s.head, true);
    assert_eq!(b.current(), old.facts);
    assert_eq!(b.read_backup(), old);
    b.adopt(&s.head, false);
    for i in 1..=64 {
        let seen = a.current().posts["X"].memo.clone();
        a.edit(vec![Memo {
            post: "X".into(),
            seen,
            value: i.to_string(),
        }]);
        a.sync(&mut s);
        b.sync(&mut s);
        assert_eq!(b.backup_count(), 1);
        assert!(b.outstanding().is_empty());
    }
    assert_eq!(b.current().posts["X"].memo, "64");
    assert_eq!(b.read_backup(), old);
}

#[test]
fn lost_acceptance_does_not_repeat_purchase_or_acknowledge_a_later_edit() {
    let mut s = Server::new(purchases(&["X"]));
    let ds = clients(&s);
    let [a, b, _] = &ds;
    a.append(vec![Create("aborted".into(), purchase("aborted"))], true);
    assert!(a.outstanding().is_empty());
    a.edit(vec![Create("A1".into(), purchase("A1"))]);
    let frozen = a.prepare().unwrap();
    assert!(!a.cancel_tail());
    let receipt = s.commit(&frozen);
    assert!(receipt.accepted);
    // Independent same-date and same-amount purchases must both count.
    b.edit(vec![Create("B1".into(), purchase("B1"))]);
    b.sync(&mut s);
    a.edit(vec![memo("A1", "later")]);
    let later = a.outstanding().last().unwrap().clone();
    assert_eq!(a.prepare(), Some(frozen.clone()));
    assert_eq!(s.commit(&frozen), receipt);
    assert!(a.acknowledge(&receipt, true));
    assert_eq!(a.outstanding().len(), 2);
    assert!(a.acknowledge(&receipt, false));
    assert_eq!(a.outstanding(), vec![later]);
    assert!(!a.acknowledge(&receipt, false));
    a.sync(&mut s);
    done(&mut s, &ds);
    assert_eq!(s.head.version, 4);
    assert_eq!(s.head.facts.posts.len(), 3);
    assert_eq!(s.head.facts.posts["A1"].memo, "later");
    assert_eq!(balances(&s.head.facts)[0], 497000);
}

#[test]
fn cancelled_local_edit_does_not_reassert_the_old_value_on_a_newer_head() {
    let mut s = Server::new(purchases(&["X"]));
    let ds = clients(&s);
    ds[0].edit(vec![memo("X", "local")]);
    ds[1].edit(vec![memo("X", "remote")]);
    ds[1].sync(&mut s);
    assert!(ds[0].cancel_tail());
    ds[0].sync(&mut s);
    done(&mut s, &ds);
    assert_eq!(s.head.facts.posts["X"].memo, "remote");
    assert_eq!(s.head.version, 2);
}

#[test]
fn explicit_clear_and_default_are_distinct_after_losing_a_match() {
    for manual in [None, Some(true), Some(false)] {
        let mut s = Server::new(purchases(&["X", "Y"]));
        let ds = clients(&s);
        if let Some(value) = manual {
            ds[0].edit(vec![clear("X", value)]);
        }
        ds[0].edit(vec![claim("row", "X")]);
        ds[1].edit(vec![claim("row", "Y")]);
        ds[0].sync(&mut s);
        assert_eq!(
            s.head.facts.cleared(&s.head.facts.posts["X"].source),
            manual.unwrap_or(true)
        );
        ds[1].sync(&mut s);
        done(&mut s, &ds);
        let x = &s.head.facts.posts["X"].source;
        assert_eq!(x.manual, manual);
        assert_eq!(s.head.facts.cleared(x), manual.unwrap_or(false));
    }
}

#[test]
fn all_publication_orders_and_early_preparations_obey_the_same_rules() {
    // Independent oracle: expected amount, category, posting count, manual
    // decision and text depend only on what was authored and accepted.
    // 6 orders x 8 choices of clients preparing early x 2 receipt schedules.
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        for early in 0..8 {
            for drop_response in [false, true] {
                let mut s = Server::new(purchases(&["X"]));
                let ds = clients(&s);
                let independent = [
                    amount("X", -3000),
                    Classify("X".into(), "a".into(), "coffee".into()),
                    clear("X", true),
                ];
                let words = ["one", "two", "three"];
                for (i, d) in ds.iter().enumerate() {
                    d.edit(vec![independent[i].clone(), memo("X", words[i])]);
                    if early & (1 << i) != 0 {
                        d.prepare().unwrap();
                    }
                }
                for (index, i) in order.into_iter().enumerate() {
                    let d = &ds[i];
                    if drop_response {
                        if early & (1 << i) == 0 {
                            d.receive(&s.head);
                        }
                        let f = d.prepare().unwrap();
                        let response = s.commit(&f);
                        assert_eq!(s.commit(&d.prepare().unwrap()), response);
                    }
                    d.sync(&mut s);
                    if index > 0 {
                        assert_eq!(
                            d.last_loss(),
                            Some(Displaced::Memo("X".into(), words[order[index - 1]].into()))
                        );
                    }
                }
                done(&mut s, &ds);
                let x = &s.head.facts.posts["X"];
                assert_eq!(x.memo, words[order[2]]);
                assert_eq!(x.source.manual, Some(true));
                assert_eq!(x.lines, vec![expense("a", -3000, "coffee")]);
                assert_eq!(s.head.version, 4);
                assert_eq!(balances(&s.head.facts)[0], 497000);
            }
        }
    }
}

// Narrow one-time importer for a pending category-only edit in an older
// unkeyed split. The legacy base must be exactly the snapshot that was keyed.
// An ambiguous match must never enter the ordinary reducer as a guessed ID.
fn import_legacy_category(id: &str, base: &Post, saved: &Post, keyed: &Post) -> Option<Edit> {
    let mut check = keyed.clone();
    for l in &mut check.lines {
        l.id.clear();
    }
    if &check != base
        || base.source != saved.source
        || base.memo != saved.memo
        || saved.lines.len() != base.lines.len()
    {
        return None;
    }
    let mut change = None;
    for (i, before) in base.lines.iter().enumerate() {
        let after = &saved.lines[i];
        if before == after {
            continue;
        }
        let Purpose::Category(category) = &after.purpose else {
            return None;
        };
        if change.is_some()
            || before.cents != after.cents
            || !after.id.is_empty()
            || !matches!(before.purpose, Purpose::Category(_))
            || base.lines.iter().filter(|l| *l == before).count() != 1
            || saved.lines.iter().filter(|l| *l == after).count() != 1
        {
            return None;
        }
        change = Some(Classify(
            id.into(),
            keyed.lines[i].id.clone(),
            category.clone(),
        ));
    }
    change
}

#[test]
fn an_older_offline_category_edit_crosses_cutover_once_and_preserves_a_new_split() {
    let mut base = purchases(&["X"]);
    base.posts.get_mut("X").unwrap().lines =
        vec![expense("", -600, "food"), expense("", -400, "dining")];
    let mut old = Head {
        version: 0,
        facts: base.clone(),
    };
    old.facts.posts.get_mut("X").unwrap().lines[0].purpose = Purpose::Category("coffee".into());
    let mut s = Server::new(base.clone());
    let genesis = s.head.clone();
    let legacy = Client::new("legacy", &old);
    let peer = Client::new("peer", &genesis);
    let second = genesis.facts.posts["X"].lines[1].id.clone();
    peer.edit(vec![
        Amount("X".into(), second, -2300),
        Append("X".into(), expense("new", -100, "dining")),
    ]);
    peer.sync(&mut s);
    let imported = import_legacy_category(
        "X",
        &base.posts["X"],
        &old.facts.posts["X"],
        &genesis.facts.posts["X"],
    )
    .unwrap();
    legacy.adopt_with_edits(&s.head, vec![imported.clone()], true);
    assert_eq!(legacy.read_backup(), old);
    assert!(legacy.outstanding().is_empty());
    legacy.adopt_with_edits(&s.head, vec![imported.clone()], false);
    legacy.adopt_with_edits(&s.head, vec![imported], false);
    assert_eq!(legacy.outstanding().len(), 1);
    assert_eq!(legacy.backup_count(), 1);
    legacy.sync(&mut s);
    peer.sync(&mut s);
    assert_eq!(legacy.current(), peer.current());
    assert_eq!(balances(&s.head.facts)[0], 497000);
    let lines = &s.head.facts.posts["X"].lines;
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0].purpose, Purpose::Category("coffee".into()));
    assert_eq!(s.head.version, 3);
}

#[test]
fn an_ambiguous_pre_cutover_line_or_wrong_ancestor_cannot_create_a_targeted_edit() {
    let mut b = purchases(&["X"]);
    b.posts.get_mut("X").unwrap().lines = vec![expense("", -600, "food"); 2];
    let s = Server::new(b.clone());
    let mut saved = b.posts["X"].clone();
    saved.lines[0].purpose = Purpose::Category("coffee".into());
    assert!(import_legacy_category("X", &b.posts["X"], &saved, &s.head.facts.posts["X"]).is_none());
    b.posts.get_mut("X").unwrap().lines[1].cents = -400;
    saved.lines[1].cents = -400;
    assert!(import_legacy_category("X", &b.posts["X"], &saved, &s.head.facts.posts["X"]).is_none());
}

#[test]
fn target_months_are_independent_and_removing_one_reveals_the_previous_target() {
    use urbudget_core::target_changes::for_month;
    let set = |from: &str, amount| Target {
        category: "food".into(),
        from: from.into(),
        amount,
    };
    for first in [0, 1] {
        let mut s = Server::new(purchases(&["X"]));
        let ds = clients(&s);
        ds[0].edit(vec![set("2026-11", Some(6000))]);
        ds[1].edit(vec![set("2026-12", Some(8000))]);
        ds[first].sync(&mut s);
        ds[1 - first].sync(&mut s);
        done(&mut s, &ds);
        let targets = |f: &Facts| {
            let b = f.project();
            let food = b.categories.iter().find(|c| c.id == "food").unwrap();
            ["2026-10", "2026-11", "2026-12", "2027-01"].map(|m| for_month(food, m).target)
        };
        assert_eq!(targets(&s.head.facts), [100, 6000, 8000, 8000]);
        ds[2].edit(vec![set("2026-12", None)]);
        ds[0].edit(vec![set("2026-11", Some(7000))]);
        ds[0].sync(&mut s);
        ds[2].sync(&mut s);
        done(&mut s, &ds);
        assert_eq!(targets(&s.head.facts), [100, 7000, 7000, 7000]);
    }
}

#[test]
fn stale_editor_sends_only_the_touched_field_even_if_the_form_displays_old_numbers() {
    let mut s = Server::new(purchases(&["X"]));
    let ds = clients(&s);
    let displayed = ds[0].current().project().transactions.remove(0);
    ds[1].edit(vec![amount("X", -3300), clear("X", true)]);
    ds[1].sync(&mut s);
    ds[0].sync(&mut s);
    // The only input from this editor is its touched field and the value it saw.
    ds[0].edit(vec![Memo {
        post: displayed.id.clone(),
        seen: displayed.memo.clone(),
        value: "coffee".into(),
    }]);
    ds[0].sync(&mut s);
    done(&mut s, &ds);
    let current = s.head.facts.project().transactions.remove(0);
    assert_eq!(displayed.amount, -1000);
    assert_eq!(current.amount, -3300);
    assert_eq!(current.memo, "coffee");
    assert_eq!(current.status, urbudget_core::domain::Cleared::Cleared);
}
