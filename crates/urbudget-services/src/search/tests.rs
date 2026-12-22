//! Search session lifecycle (Request 57, S15 parts that need no device): prepare once,
//! superseded and stale requests, selective refresh and rebuild, language epochs, access and
//! revalidation at selection.
use super::*;
use std::time::Duration;
use urbudget_core::calendar::CalculationContext;

const SAMPLE: &str = include_str!("../../../../shared/fixtures/search-sample.json");

fn sample() -> Budget {
    serde_json::from_str(SAMPLE).unwrap()
}

fn context(token: &str) -> SearchContext {
    SearchContext {
        scene: "main".into(),
        profile: String::new(),
        budget: Some(BudgetIdentity { id: "b1".into(), token: token.into(), draft_generation: 0 }),
        access: Access::Open,
        platform: Platform::Ios,
        capabilities: vec![],
        handlers: vec![],
        language: "en".into(),
        attention_revision: None,
        formatting: Formatting::default(),
        privacy: Privacy::default(),
        calculation: CalculationContext::new("2026-12", "2026-12-17").unwrap(),
        page: PageContext::default(),
    }
}

/// A budget nobody shared, which needs no leave.
fn own(b: Budget) -> Option<(Budget, Permit)> { Some((b, Permit::default())) }

fn request(session: &str, n: u64, text: &str) -> SearchRequest {
    SearchRequest { session: session.into(), request: n, text: text.into(), ..Default::default() }
}

fn ready(s: &Sessions, ctx: &SearchContext, b: Budget) -> String {
    let opened = s.open(ctx, ClientSources::default(), own(b)).unwrap();
    assert_eq!(s.wait(&opened.session, Duration::from_secs(10)).unwrap(), SourceState::Complete);
    opened.session
}

fn spent(page: &SearchPage) -> Option<i64> {
    page.best.as_ref()?.answer.as_ref()?.figures.iter().find(|f| f.role == "spent")?.amount
}

#[test]
fn register_and_search_share_only_identical_drafts_and_release_the_last_copy() {
    let s = Sessions::default();
    let mut b = sample();
    let id = ready(&s, &context("token"), b.clone());
    let read = |budget: &Budget| {
        let receipt = s.register.prepare(budget, "token", Permit::default());
        s.register.index(receipt["handle"].as_str().unwrap()).unwrap()
    };
    let shared = read(&b);
    let session = s.get(&id).unwrap();
    assert!(Arc::ptr_eq(&shared, &session.lock().index.as_ref().unwrap().register));
    b.transactions[0].memo = "another draft".into();
    assert!(!Arc::ptr_eq(&shared, &read(&b)));
    let weak = Arc::downgrade(&shared);
    drop(shared);
    s.close(&id);
    s.register.release(&serde_json::json!({"all":true}));
    assert!(weak.upgrade().is_none());
}

#[test]
fn app_and_learn_answer_before_the_budget_index_is_ready() {
    let s = Sessions::default();
    let ctx = context("t1");
    // No copy yet published: a session for a closed budget shows app and Learn only.
    let opened = s.open(&SearchContext { access: Access::UpdateRequired, ..ctx.clone() }, ClientSources::default(), None).unwrap();
    assert_eq!(opened.budget, SourceState::Unavailable);
    let page = s.query(&SearchContext { access: Access::UpdateRequired, ..ctx.clone() }, &request(&opened.session, 1, "reports")).unwrap();
    assert!(page.best.is_some() && page.groups.iter().all(|g| !g.kind.private()));
    assert_eq!(page.sources.iter().find(|x| x.source == SourceKind::Budget).unwrap().state, SourceState::Unavailable);
}

#[test]
fn a_query_is_bound_to_its_session_context_and_request_number() {
    let s = Sessions::default();
    let ctx = context("t1");
    let id = ready(&s, &ctx, sample());
    let page = s.query(&ctx, &request(&id, 5, "How much did I spend on groceries in December 2026?")).unwrap();
    assert_eq!((page.session.as_str(), page.request, page.context_key.clone(), page.language_epoch), (id.as_str(), 5, ctx.key(), 1));
    assert_eq!(spent(&page), Some(6420));
    // An older or repeated number is refused.
    assert!(s.query(&ctx, &request(&id, 5, "maple")).unwrap_err().starts_with(errors::STALE_REQUEST));
    assert!(s.query(&ctx, &request(&id, 4, "maple")).unwrap_err().starts_with(errors::STALE_REQUEST));
    // Another budget revision than the one prepared: refresh first.
    assert!(s.query(&context("t2"), &request(&id, 6, "maple")).unwrap_err().starts_with(errors::STALE_CONTEXT));
    // A closed session is gone.
    s.close(&id);
    assert!(s.query(&ctx, &request(&id, 7, "maple")).unwrap_err().starts_with(errors::NO_SESSION));
    // A cursor holds only for its own query.
    let id = ready(&s, &ctx, sample());
    let first = s.query(&ctx, &SearchRequest { group: Some(GroupKind::Transactions), page_size: Some(1), ..request(&id, 1, "maple") }).unwrap();
    let cursor = first.next_cursor.clone().unwrap();
    let next = s.query(&ctx, &SearchRequest { group: Some(GroupKind::Transactions), page_size: Some(1), cursor: Some(cursor.clone()), ..request(&id, 2, "maple") }).unwrap();
    assert_ne!(next.groups[0].hits[0].key, first.groups[0].hits[0].key);
    assert!(s.query(&ctx, &SearchRequest { group: Some(GroupKind::Transactions), cursor: Some(cursor), ..request(&id, 3, "market") }).unwrap_err().starts_with(errors::STALE_REQUEST));
}

#[test]
fn a_newer_request_supersedes_a_running_one() {
    let s = Arc::new(Sessions::default());
    let ctx = context("t1");
    let mut big = sample();
    let template = big.transactions[2].clone();
    for n in 0..60_000 {
        let mut t = template.clone();
        t.id = format!("bulk-{n}");
        big.transactions.push(t);
    }
    let id = ready(&s, &ctx, big);
    let (s2, ctx2, id2) = (s.clone(), ctx.clone(), id.clone());
    let slow = std::thread::spawn(move || s2.query(&ctx2, &request(&id2, 1, "apples")));
    // Issued while the first may still be scanning: the first either finished or comes back
    // superseded, never as the latest page.
    std::thread::sleep(Duration::from_millis(1));
    let latest = s.query(&ctx, &request(&id, 2, "soap")).unwrap();
    assert!(!latest.superseded);
    let first = slow.join().unwrap().unwrap();
    assert!(first.superseded || first.request == 1);
    // Whatever happened to it, the client shows only request 2.
    assert_eq!(latest.request, 2);
}

#[test]
fn a_build_that_panics_leaves_the_worker_free_for_the_next_refresh() {
    let s = Sessions::default();
    let id = ready(&s, &context("t1"), sample());
    let session = s.get(&id).unwrap();
    let generation = session.lock().generation;
    s.build(&session, generation, || panic!("an index that can't be built"));
    let start = std::time::Instant::now();
    while session.lock().building {
        assert!(start.elapsed() < Duration::from_secs(10), "the worker stayed marked as building");
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut after = sample();
    after.transactions[1].memo = "Weekend shop".into();
    s.refresh(&id, &context("t2"), None, None, || Ok(own(after.clone()))).unwrap();
    assert_eq!(s.wait(&id, Duration::from_secs(10)).unwrap(), SourceState::Complete);
}

#[test]
fn a_patch_relative_to_the_index_updates_it_and_a_gap_rebuilds_once() {
    let s = Sessions::default();
    let ctx = context("t1");
    let before = sample();
    let id = ready(&s, &ctx, before.clone());
    // An edit: one more grocery purchase, saved as t2.
    let mut after = before.clone();
    let mut t = after.transactions[1].clone();
    t.id = "new".into();
    t.memo = "Weekend shop".into();
    after.transactions.push(t);
    let patch = Patch::diff(&before, &after);
    let next = context("t2");
    let mut rebuilt = false;
    let opened = s.refresh(&id, &next, Some(patch), Some(("t1", 0)), || { rebuilt = true; Ok(own(after.clone())) }).unwrap();
    assert!(!rebuilt, "a patch on the prepared token never copies the budget again");
    assert_eq!(opened.context_key, next.key());
    assert_eq!(s.wait(&id, Duration::from_secs(10)).unwrap(), SourceState::Complete);
    let page = s.query(&next, &request(&id, 1, "weekend")).unwrap();
    assert!(page.best.iter().chain(page.groups.iter().flat_map(|g| g.hits.iter())).any(|h| h.key == "transaction:new"));
    assert_eq!(spent(&s.query(&next, &request(&id, 2, "How much did I spend on groceries in December 2026?")).unwrap()), Some(8420));
    // A patch against another token: one rebuild from a new copy.
    let mut rebuilt = 0;
    s.refresh(&id, &context("t3"), Some(Patch::default()), Some(("t1", 0)), || { rebuilt += 1; Ok(own(after.clone())) }).unwrap();
    assert_eq!(rebuilt, 1);
    assert_eq!(s.wait(&id, Duration::from_secs(10)).unwrap(), SourceState::Complete);
}

#[test]
fn a_language_change_starts_a_new_epoch_even_after_switching_back() {
    let s = Sessions::default();
    let ctx = context("t1");
    let id = ready(&s, &ctx, sample());
    let english = s.query(&ctx, &request(&id, 1, "reports")).unwrap();
    let arabic = s.query(&SearchContext { language: "ar".into(), ..ctx.clone() }, &request(&id, 2, "reports")).unwrap();
    let back = s.query(&ctx, &request(&id, 3, "reports")).unwrap();
    assert_eq!((english.language_epoch, arabic.language_epoch, back.language_epoch), (1, 2, 3));
}

#[test]
fn a_destination_is_revalidated_at_selection() {
    let s = Sessions::default();
    let ctx = context("t1");
    let id = ready(&s, &ctx, sample());
    let d = |key: &str, args: DestinationArgs| SearchDestination { key: DestinationKey::new(key), args };
    let ok = s.resolve(&id, &ctx, d("transactions.focus", DestinationArgs { transaction_id: Some("mixed".into()), line_keys: vec!["mixed:0".into()], revision: Some("t1".into()), ..Default::default() })).unwrap();
    assert!(ok.valid, "{ok:?}");
    let gone = s.resolve(&id, &ctx, d("transactions.focus", DestinationArgs { transaction_id: Some("deleted".into()), ..Default::default() })).unwrap();
    assert_eq!((gone.valid, gone.reason.as_deref()), (false, Some("missing")));
    let moved = s.resolve(&id, &ctx, d("transactions.focus", DestinationArgs { transaction_id: Some("mixed".into()), revision: Some("t0".into()), ..Default::default() })).unwrap();
    assert_eq!(moved.reason.as_deref(), Some("stale"));
    let no_access = s.resolve(&id, &SearchContext { access: Access::UpdateRequired, ..ctx.clone() }, d("accounts.register", DestinationArgs { account_id: Some("checking".into()), ..Default::default() })).unwrap();
    assert_eq!(no_access.reason.as_deref(), Some("access"));
    // Android has no keyboard shortcuts page.
    let android = s.resolve(&id, &SearchContext { platform: Platform::Android, ..ctx.clone() }, d("settings.shortcuts", DestinationArgs::default())).unwrap();
    assert_eq!(android.reason.as_deref(), Some("capability"));
    assert!(s.resolve(&id, &ctx, d("no.such.key", DestinationArgs::default())).unwrap_err().starts_with(errors::BAD_DESTINATION));
}

#[test]
fn a_malformed_attention_summary_is_refused_and_never_read_as_all_clear() {
    let s = Sessions::default();
    let ctx = context("t1");
    let id = ready(&s, &ctx, sample());
    let group = |kind: AttentionKind, count| ClientAttentionGroup { kind, availability: Availability::Complete, count: Some(count), destination: String::new(), handle: "h1".into() };
    let state = |groups| ClientAttentionState { profile_id: String::new(), budget_id: "b1".into(), source_revision: "r1".into(), as_of: "2026-12-17T09:00:00Z".into(), groups };
    // A budget kind sent by a client, the same kind twice, a handle too long: each refused.
    for bad in [
        state(vec![group(AttentionKind::Overspent, 0)]),
        state(vec![group(AttentionKind::SyncReview, 0), group(AttentionKind::SyncReview, 1)]),
        state(vec![ClientAttentionGroup { handle: "x".repeat(129), ..group(AttentionKind::ImportReview, 1) }]),
    ] {
        let sources = ClientSources { attention: Some(bad), ..Default::default() };
        assert!(s.set_sources(&id, sources.clone()).is_err());
        assert!(s.open(&ctx, sources, own(sample())).is_err());
    }
    // A valid one: its group is a row of the attention answer with the client's handle.
    s.set_sources(&id, ClientSources { attention: Some(state(vec![group(AttentionKind::SyncReview, 2)])), ..Default::default() }).unwrap();
    let page = s.query(&ctx, &request(&id, 1, "What needs attention?")).unwrap();
    let best = page.best.unwrap();
    let a = best.answer.as_ref().unwrap();
    assert!(a.figures.iter().any(|f| f.role == "syncReview" && f.count == Some(2)), "{:?}", a.figures);
    assert!(best.related.iter().any(|r| r.destination.as_ref().is_some_and(|d| d.key.0 == "sync.review" && d.args.handle.as_deref() == Some("h1"))));
    assert_ne!(a.summary, "nothingNeedsAttention");
}

/// Contract section 1: `search_sources` answers with the context key of the session's last open or
/// refresh, so a client keeps binding pages to it.
#[test]
fn new_sources_answer_with_the_sessions_context_key() {
    let s = Sessions::default();
    let ctx = context("t1");
    let session = ready(&s, &ctx, sample());
    assert_eq!(s.set_sources(&session, ClientSources::default()).unwrap().context_key, ctx.key());
    let later = context("t2");
    let refreshed = s.refresh(&session, &later, None, None, || Ok(own(sample()))).unwrap();
    assert_ne!(refreshed.context_key, ctx.key());
    assert_eq!(s.set_sources(&session, ClientSources::default()).unwrap().context_key, refreshed.context_key);
    assert!(s.set_sources("nobody", ClientSources::default()).unwrap_err().starts_with(errors::NO_SESSION));
}

/// S12 (engine part): replies never cross a budget switch or midnight. Another budget with the
/// same transaction ids and the same revision token is refused until the session is refreshed;
/// the next day is answered on the same index with the new day; and every page carries its
/// context key, so a slow reply bound to the old budget or day is told apart.
#[test]
fn s12_a_switched_budget_with_the_same_ids_or_a_new_day_needs_a_refresh() {
    let s = Sessions::default();
    let ctx = context("t1");
    let id = ready(&s, &ctx, sample());
    let first = s.query(&ctx, &request(&id, 1, "apples")).unwrap();
    assert!(first.best.iter().chain(first.groups.iter().flat_map(|g| g.hits.iter())).any(|h| h.key == "transaction:mixed"));
    // Another budget: identical ids, identical token, another identity.
    let other = SearchContext { budget: Some(BudgetIdentity { id: "b2".into(), token: "t1".into(), draft_generation: 0 }), ..ctx.clone() };
    assert!(s.query(&other, &request(&id, 2, "apples")).unwrap_err().starts_with(errors::STALE_CONTEXT));
    // Midnight: the same budget on the 18th needs no new index (the day is the request's), and the
    // page is bound to the new day's context, so the client tells it from a reply of the 17th.
    let tomorrow = SearchContext { calculation: CalculationContext::new("2026-12", "2026-12-18").unwrap(), ..ctx.clone() };
    let next_day = s.query(&tomorrow, &request(&id, 3, "What's due today?")).unwrap();
    assert_eq!(next_day.context_key, tomorrow.key());
    assert_ne!(next_day.context_key, first.context_key);
    let period = next_day.best.as_ref().and_then(|b| b.answer.as_ref()).and_then(|a| a.period.clone()).unwrap();
    assert_eq!((period.from.as_str(), period.to.as_str()), ("2026-12-18", "2026-12-18"));
    // Refreshed for the switched budget (its own rows, the same ids): pages carry its key.
    let mut theirs = sample();
    theirs.transactions.retain(|t| t.id != "mixed");
    let refreshed = s.refresh(&id, &other, None, None, || Ok(own(theirs.clone()))).unwrap();
    assert_eq!(s.wait(&id, Duration::from_secs(10)).unwrap(), SourceState::Complete);
    assert_eq!(refreshed.context_key, other.key());
    assert_ne!(other.key(), first.context_key);
    let page = s.query(&other, &request(&id, 4, "apples")).unwrap();
    assert_eq!(page.context_key, other.key());
    assert!(!page.best.iter().chain(page.groups.iter().flat_map(|g| g.hits.iter())).any(|h| h.key == "transaction:mixed"), "the other budget's rows only");
    // The first budget's context is now the stale one.
    assert!(s.query(&ctx, &request(&id, 5, "apples")).unwrap_err().starts_with(errors::STALE_CONTEXT));
}

/// S11 (engine part): a destination the desktop has only on a category (movement history,
/// snoozing, forecast treatment) is refused there at selection without one, and opens with one;
/// the phones open it either way.
#[test]
fn s11_a_destination_the_desktop_has_only_on_a_category_is_refused_bare() {
    let s = Sessions::default();
    let ctx = SearchContext { platform: Platform::Desktop, ..context("t1") };
    let id = ready(&s, &ctx, sample());
    let d = |args: DestinationArgs| SearchDestination { key: DestinationKey::new("budget.moves"), args };
    let bare = s.resolve(&id, &ctx, d(DestinationArgs::default())).unwrap();
    assert_eq!((bare.valid, bare.reason.as_deref()), (false, Some("capability")));
    let on = s.resolve(&id, &ctx, d(DestinationArgs { category_id: Some("food".into()), ..Default::default() })).unwrap();
    assert!(on.valid, "{on:?}");
    let phone = s.resolve(&id, &SearchContext { platform: Platform::Ios, ..ctx.clone() }, d(DestinationArgs::default())).unwrap();
    assert!(phone.valid, "{phone:?}");
}
