//! Release checks S01–S15, Rust column (Request 57, docs/plans/2026-12-17-app-wide-search.md,
//! section 7): the parts no earlier test covered. Each test names its check. Results and commands
//! are in docs/plans/2026-12-17-search-review/reports/checks-engine.md. Synthetic data only.
use super::contract::*;
use super::matcher::RegisterIndex;
use super::query::{AmountOp, Query, ResolvedQuery, Term};
use super::tests::{engine, sample, Env};
use crate::domain::Budget;
use serde_json::{json, Value};

const SAVED_VIEWS: &str = include_str!("../../../../shared/fixtures/saved-views-v2.json");

/// The receipts (ids) a register on `account` ("" for all) lists for `text` on 17 December 2026.
fn register(b: &Budget, account: &str, text: &str) -> Vec<String> {
    let index = RegisterIndex::prepare(b);
    let q = ResolvedQuery::resolve(&Query { text: text.into(), ..Default::default() }, account, "2026-12-17", index.format()).unwrap();
    let m = index.query(&q);
    m.indices().map(|i| index.ids()[i].clone()).collect()
}

/// Every key a page shows: the best match, its choices and every group's rows.
fn shown(page: &SearchPage) -> Vec<String> {
    let mut out = vec![];
    for hit in page.best.iter().chain(page.groups.iter().flat_map(|g| g.hits.iter())) {
        out.push(hit.key.clone());
        out.extend(hit.choices.iter().map(|c| c.key.clone()));
    }
    out
}

fn rows(csv: &str) -> Vec<Vec<String>> {
    csv::Reader::from_reader(csv.as_bytes()).records().map(|r| r.unwrap().iter().map(str::to_owned).collect()).collect()
}

/// S01: the register CSV exports whole receipts, and an explicit empty scope (zero matches)
/// exports no row at all, never the whole budget. A search for `apples` matches one line of
/// `mixed`; exporting that receipt still writes both of its lines, soap included, which is why
/// the clients label it a whole-receipt export.
#[test]
fn s01_export_is_whole_receipts_and_an_empty_scope_exports_nothing() {
    let b = sample();
    let index = RegisterIndex::prepare(&b);
    let q = ResolvedQuery::resolve(&Query { text: "apples".into(), ..Default::default() }, "", "2026-12-17", index.format()).unwrap();
    let m = index.query(&q);
    let hits = index.hits(&q, &m);
    assert_eq!(hits.iter().map(|h| (h.id.as_str(), h.lines.clone())).collect::<Vec<_>>(), vec![("mixed", vec!["mixed:0".to_owned()])]);
    let ids: Vec<&str> = hits.iter().map(|h| h.id.as_str()).collect();

    let export = |p: Value| rows(crate::commands::read(&b, "exportRegister", &p).unwrap().as_str().unwrap());
    let listed = export(json!({ "ids": ids }));
    let memos: Vec<&str> = listed.iter().map(|r| r[7].as_str()).collect();
    assert_eq!(memos, vec!["Split (1/2) apples", "Split (2/2) soap"], "the whole receipt: {listed:?}");
    // Zero matches: the header only.
    assert_eq!(export(json!({ "ids": [] })), Vec::<Vec<String>>::new());
    assert_eq!(export(json!({ "ids": [], "accountId": "checking" })), Vec::<Vec<String>>::new());
    // Only with no scope at all is it the whole register (Account rows of both sides of the legs).
    assert!(export(json!({})).len() > listed.len());
}

/// S01: a deleted receipt leaves the register and global search alike, and a refreshed index
/// answers as a fresh one.
#[test]
fn s01_a_deleted_receipt_is_gone_from_every_read() {
    let mut b = sample();
    assert_eq!(register(&b, "", "Maple"), vec!["other", "small", "mixed"]);
    b.transactions.retain(|t| t.id != "small");
    let fresh = RegisterIndex::prepare(&b);
    let refreshed = RegisterIndex::prepare(&sample()).refreshed(&b, &Default::default());
    for index in [&fresh, &refreshed] {
        let q = ResolvedQuery::resolve(&Query { text: "Maple".into(), ..Default::default() }, "", "2026-12-17", index.format()).unwrap();
        let m = index.query(&q);
        assert_eq!(m.indices().map(|i| index.ids()[i].as_str()).collect::<Vec<_>>(), vec!["other", "mixed"]);
    }
    let env = Env::new(b, "2026-12", "2026-12-17");
    let page = env.ask("بقالة");
    assert!(!shown(&page).contains(&"transaction:small".to_owned()), "{:?}", shown(&page));
}

/// S02: a movement into Savings is one receipt in every read: the Savings register lists it once
/// with two receiving rows, global search's account chip lists one row with both legs as its
/// lines, and a word or a state on one leg keeps to that leg.
#[test]
fn s02_a_transfer_is_one_receipt_with_its_legs_apart() {
    let b = sample();
    let index = RegisterIndex::prepare(&b);
    let run = |text: &str, terms: Vec<Term>| {
        let q = ResolvedQuery::resolve(&Query { text: text.into(), terms, dates: None }, "savings", "2026-12-17", index.format()).unwrap();
        let m = index.query(&q);
        (m.count, m.receiving_rows, index.hits(&q, &m).into_iter().map(|h| h.lines).collect::<Vec<_>>())
    };
    assert_eq!(run("", vec![]), (1, 2, vec![vec!["legs:0".to_owned(), "legs:1".to_owned()]]));
    assert_eq!(run("Reserve", vec![]), (1, 1, vec![vec!["legs:1".to_owned()]]));
    assert_eq!(run("Vault", vec![]), (1, 1, vec![vec!["legs:0".to_owned()]]));
    // The 50 is the side's total; each leg's amount finds only that leg.
    assert_eq!(run("50", vec![]).0, 1);
    assert_eq!(run("30", vec![]), (1, 1, vec![vec!["legs:1".to_owned()]]));
    // Clearing and flags stay with their own leg: blue is cleared, red is not.
    let flag = |v: &str| Term::Flag { value: v.into() };
    let status = |v: super::query::StatusValue| Term::Status { value: v };
    assert_eq!(run("", vec![flag("blue"), status(super::query::StatusValue::Uncleared)]).0, 0);
    assert_eq!(run("", vec![flag("red"), status(super::query::StatusValue::Uncleared)]), (1, 1, vec![vec!["legs:1".to_owned()]]));
    // Global search with the Savings chip: one row, both legs as its lines.
    let env = Env::new(b, "2026-12", "2026-12-17");
    let page = env.request(&SearchRequest {
        session: "s1".into(), request: 1, text: String::new(), scope: Scope::Transactions,
        filters: vec![FilterChip::Account { account_id: "savings".into() }], ..Default::default()
    });
    // One row in the whole page (the best match here, as it is the only one), never one per leg.
    let rows: Vec<&SearchHit> = page.best.iter().chain(page.groups.iter().flat_map(|g| g.hits.iter())).filter(|h| h.kind == HitKind::Transaction).collect();
    assert_eq!(rows.iter().map(|h| h.key.as_str()).collect::<Vec<_>>(), vec!["transaction:legs"]);
    let lines: Vec<&str> = rows[0].fields.lines.iter().map(|l| l.line_key.as_str()).collect();
    assert!(lines.is_empty() || lines == ["legs:0", "legs:1"], "both legs, or the whole receipt: {lines:?}");
    // Expanded as See all lists it: one receipt, total 1.
    let page = env.request(&SearchRequest {
        session: "s1".into(), request: 2, text: String::new(), scope: Scope::Transactions, group: Some(GroupKind::Transactions),
        filters: vec![FilterChip::Account { account_id: "savings".into() }], ..Default::default()
    });
    let group = page.groups.iter().find(|g| g.kind == GroupKind::Transactions).unwrap();
    assert_eq!((group.hits.iter().map(|h| h.key.as_str()).collect::<Vec<_>>(), group.total), (vec!["transaction:legs"], Some(1)));
}

/// S03: the shared saved views bytes, as the engine reads them. Each schema 2 view's `query`
/// is a `Query` that writes back as stored (no rewrite on read); strict bounds stay strict and
/// inclusive ones inclusive; a preset moves with the day and custom days stay; both account
/// forms (the view's own `account` and an account chip) are read. A view from a later build
/// whose query carries fields this version doesn't know is refused, never read with them
/// dropped: a client must list it as unreadable before asking (REGISTER_BAD_QUERY otherwise).
/// Schema 1 views, read as the fixture says, keep their inclusive bounds.
#[test]
fn s03_saved_views_read_as_written_with_their_bounds() {
    let doc: Value = serde_json::from_str(SAVED_VIEWS).unwrap();
    let b = sample();
    let index = RegisterIndex::prepare(&b);
    let mut read = 0;
    for case in doc["views"].as_array().unwrap() {
        let stored: Value = serde_json::from_str(case["bytes"].as_str().unwrap()).unwrap();
        let parsed = serde_json::from_value::<Query>(stored["query"].clone());
        if stored["id"] == "v4" {
            let error = parsed.expect_err("unknown fields are refused").to_string();
            assert!(error.contains("unknown field"), "{error}");
            let reads = super::register::RegisterReads::default();
            let handle = reads.prepare(&b, "t")["handle"].clone();
            let refused = reads.query(&json!({"handle": handle, "query": stored["query"], "account": "", "today": "2026-12-17"})).unwrap_err();
            assert!(refused.starts_with("REGISTER_BAD_QUERY:"), "{refused}");
            continue;
        }
        let q = parsed.unwrap_or_else(|e| panic!("{}: {e}", case["name"]));
        // Written back, it is the stored object, key for key and byte for byte.
        assert_eq!(serde_json::to_value(&q).unwrap(), stored["query"], "{}", case["name"]);
        let resolved = |today: &str| ResolvedQuery::resolve(&q, stored["account"].as_str().unwrap(), today, index.format()).unwrap();
        let (dec, jan) = (resolved("2026-12-17"), resolved("2027-01-05"));
        match stored["id"].as_str().unwrap() {
            "v1" => {
                assert_eq!((dec.from.as_deref(), dec.to.as_deref()), (Some("2026-11-01"), Some("2026-11-30")));
                assert_eq!((jan.from.as_deref(), jan.to.as_deref()), (Some("2026-12-01"), Some("2026-12-31")), "last month moves on");
                // Payee contains, as saved; the text's word as a literal.
                assert_eq!(register(&b, "", "apples").len(), 1);
            }
            "v2" => {
                assert_eq!((jan.from.as_deref(), jan.to.as_deref()), (Some("2026-11-01"), Some("2026-12-17")), "custom days stay");
                let bounds: Vec<(AmountOp, i64)> = dec.terms.iter().filter_map(|t| match t {
                    Term::Amount { op, value, scope: super::query::AmountScope::Receipt } => Some((*op, *value)),
                    _ => None,
                }).collect();
                assert_eq!(bounds, vec![(AmountOp::Gt, 5420), (AmountOp::Lte, 7240)], "strict and inclusive as saved");
                assert_eq!(dec.account, "checking", "the view's own account");
                assert!(dec.terms.contains(&Term::Account { value: "Savings".into(), id: Some("savings".into()) }), "an account chip");
                // Nothing matches all of it, and asking never fails.
                assert_eq!(index.query(&dec).count, 0);
            }
            "v3" => {
                assert_eq!((dec.from.as_deref(), dec.to.as_deref()), (None, None), "all dates");
                let words: Vec<&str> = dec.literals.iter().map(|l| l.text.as_str()).collect();
                assert_eq!(words, vec!["قهوه", "كبيره", "\\", "50/50", "cafe", "🍰"], "folded: ة as ه, é as e");
                assert!(dec.literals[1].phrase);
            }
            other => panic!("a view the test doesn't know: {other}"),
        }
        read += 1;
    }
    assert_eq!(read, 3);
    // An older schema is no query at all: the apps keep it as found and read none of it.
    assert_ne!(doc["older"]["stored"]["schema"], 2);
}

/// S10: a bare "Plan" offers billing, the loans' payoff plans and the plan export as separate
/// destinations, and never the export where the platform has none (Android).
#[test]
fn s10_a_bare_plan_offers_billing_payoff_and_export_apart() {
    let mut env = Env::new(engine(), "2026-12", "2026-12-17");
    env.ctx.capabilities = vec!["billing".into()];
    let desktop = shown(&env.ask("Plan"));
    for key in ["destination:account.billing", "destination:export.ynabPlan"] {
        assert!(desktop.contains(&key.to_owned()), "{key}: {desktop:?}");
    }
    assert!(desktop.iter().any(|k| k.starts_with("destination:loans.") || k.starts_with("loan:")), "a payoff plan: {desktop:?}");
    env.ctx.platform = Platform::Android;
    let android = shown(&env.ask("Plan"));
    assert!(android.contains(&"destination:account.billing".to_owned()), "{android:?}");
    assert!(!android.iter().any(|k| k.contains("ynab")), "{android:?}");
}

/// S10: one name shared by a payee, a category and a Learn lesson stays three results, each
/// with its own key and destination; nothing is merged.
#[test]
fn s10_a_name_shared_by_a_payee_a_category_and_a_lesson_stays_apart() {
    let mut b = engine();
    b.categories.push(crate::domain::Category { extra: Default::default(), id: "avail".into(), name: "Available".into(), group: "Everyday".into(), target: 0 });
    let mut t = b.transactions.iter().find(|t| t.transfer_account_id.is_none() && t.amount < 0).unwrap().clone();
    t.id = "avail-shop".into();
    t.payee = "Available".into();
    b.transactions.push(t);
    let env = Env::new(b, "2026-12", "2026-12-17");
    let page = env.ask("Available");
    let keys = shown(&page);
    for key in ["category:avail", "payee:Available", "term:available"] {
        assert!(keys.contains(&key.to_owned()), "{key}: {keys:?}");
    }
    let destinations: Vec<String> = page.best.iter().chain(page.groups.iter().flat_map(|g| g.hits.iter()))
        .filter(|h| ["category:avail", "payee:Available", "term:available"].contains(&h.key.as_str()))
        .map(|h| h.destination.as_ref().unwrap().key.as_str().to_owned()).collect();
    let mut distinct = destinations.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), 3, "{destinations:?}");
}

/// S13: the matcher folds every script the plan names and reads amounts in the budget's format,
/// end to end through the register's index: Arabic marks, tatweel and alef forms, `ألوان`
/// and `ألف` kept apart, Arabic-Indic and full-width digits, Turkish dotted and dotless i, ß,
/// full-width letters, mixed scripts in one query, and a dot-grouped VND budget's `25.000`.
#[test]
fn s13_every_script_and_number_form_reaches_the_same_receipt() {
    let mut b = sample();
    let template = b.transactions.iter().find(|t| t.id == "small").unwrap().clone();
    for (id, payee, memo, amount) in [
        ("tr", "İstanbul Çarşı", "", -1500),
        ("tr2", "Işık Market", "", -1600),
        ("de", "Großmarkt", "Straße 5", -1700),
        ("ar1", "ألوان للمفروشات", "", -1800),
        ("ar2", "قهوة ألف", "", -1900),
        ("ar3", "بـقـالـة الحي", "café", -2100),
        ("fw", "Ｆｕｌｌ Ｗｉｄｔｈ Ｍａｒｔ", "", -7240),
    ] {
        let mut t = template.clone();
        (t.id, t.payee, t.memo, t.amount) = (id.into(), payee.into(), memo.into(), amount);
        t.splits[0].amount = amount;
        b.transactions.push(t);
    }
    crate::domain::validate(&b).unwrap();
    let ids = |text: &str| register(&b, "", text);
    // Arabic: marks (small's memo is بَقَّالَة), tatweel, alef forms; the article is never removed.
    assert_eq!(ids("بقالة"), vec!["small", "ar3"]);
    assert_eq!(ids("بَقَّالَة"), vec!["small", "ar3"]);
    assert_eq!(ids("بقاله"), vec!["small", "ar3"], "ة and ه alike");
    assert_eq!(ids("ألوان"), vec!["ar1"]);
    assert_eq!(ids("الوان"), vec!["ar1"]);
    assert_eq!(ids("ألف"), vec!["ar2"], "ألف is not ألوان");
    // Amounts: Arabic-Indic and full-width forms of 72.40 are the same amount.
    for typed in ["72.40", "٧٢٫٤٠", "７２．４０", "72.4"] {
        assert_eq!(ids(typed), vec!["mixed", "fw"], "{typed}");
    }
    // Turkish i, ß, full-width letters, any case.
    for typed in ["istanbul", "İSTANBUL", "ISTANBUL", "çarşı", "carsi"] {
        assert_eq!(ids(typed), vec!["tr"], "{typed}");
    }
    for typed in ["isik", "IŞIK", "ışık"] {
        assert_eq!(ids(typed), vec!["tr2"], "{typed}");
    }
    for typed in ["grossmarkt", "GROSSMARKT", "strasse", "STRAẞE"] {
        assert_eq!(ids(typed), vec!["de"], "{typed}");
    }
    assert_eq!(ids("full mart"), vec!["fw"]);
    assert_eq!(ids("ＷＩＤＴＨ"), vec!["fw"]);
    // Two scripts in one query: both words, on one receipt.
    assert_eq!(ids("cafe بقالة"), vec!["ar3"]);
    assert_eq!(ids("café الحي"), vec!["ar3"]);
    // VND, dot-grouped: 25.000 is 25,000 whole units (2,500,000 hundredths).
    let mut vnd = b.clone();
    vnd.currency = "VND".into();
    vnd.extra.insert("numberFormat".into(), json!({"decimal": ",", "group": "."}));
    let rice = vnd.transactions.iter_mut().find(|t| t.id == "tr").unwrap();
    rice.amount = -2_500_000;
    rice.splits[0].amount = -2_500_000;
    crate::domain::validate(&vnd).unwrap();
    for typed in ["25.000", "25000", "=25.000", ">=25.000"] {
        assert_eq!(register(&vnd, "", typed), vec!["tr"], "{typed}");
    }
    assert_eq!(register(&vnd, "", ">25.000"), Vec::<String>::new(), "strict");
}

/// S13, Japanese (Android's device check): a payee's katakana and kanji words and a memo's each
/// find their receipt, alone or together, and half-width katakana as typed on some keyboards too.
#[test]
fn s13_japanese_words_find_their_receipt() {
    let mut b = sample();
    let template = b.transactions.iter().find(|t| t.id == "small").unwrap().clone();
    for (id, payee, memo, amount) in [("ja", "カフェ 東京", "ランチ", -7000), ("ja2", "スーパー 大阪", "", -8000)] {
        let mut t = template.clone();
        (t.id, t.payee, t.memo, t.amount) = (id.into(), payee.into(), memo.into(), amount);
        t.splits[0].amount = amount;
        b.transactions.push(t);
    }
    crate::domain::validate(&b).unwrap();
    let ids = |text: &str| register(&b, "", text);
    for typed in ["カフェ", "東京", "ランチ", "カフェ ランチ", "東京 カフェ", "ｶﾌｪ"] {
        assert_eq!(ids(typed), vec!["ja"], "{typed}");
    }
    assert_eq!(ids("大阪"), vec!["ja2"]);
    assert_eq!(ids("東京 大阪"), Vec::<String>::new(), "every word on one receipt");
}

/// S13 and the S05 count check: a typed word matches what a receipt's fields say, never the
/// currency the budget is kept in. December's iOS register put the formatted amount with its
/// code ("72.40 SAR") in every row's text, so `a`, `s`, `r` or `sar` matched every receipt; on
/// the 50,000-transaction workload that was 50,611 receipts for `a` where the fields hold 49,458.
#[test]
fn s13_a_word_never_matches_the_budgets_currency_code() {
    let b = sample();
    assert_eq!(b.currency, "SAR");
    assert_eq!(register(&b, "", "sar"), Vec::<String>::new());
    assert_eq!(register(&b, "", "SAR"), Vec::<String>::new());
    // `a` finds the receipts whose fields have an a: Maple's three by payee, the movement by the
    // Savings legs' account. The refund (Grove refund, Returned goods, Checking, Groceries, 10.00)
    // has none, so it isn't found, though the budget's currency is SAR.
    assert_eq!(register(&b, "", "a"), vec!["other", "small", "mixed", "legs"]);
    assert_eq!(register(&b, "", "Grove refund"), vec!["credit"]);
}

/// The S05 count check on a workload: what the matcher finds for an Arabic word is every receipt
/// whose payee, memo or a line's payee or memo has it, written with or without vowel marks
/// (counted here independently of the matcher), and more than the unmarked spelling alone.
#[test]
fn s13_the_workloads_arabic_word_finds_marked_and_plain_spellings() {
    let b = crate::test_support::search_workload::small();
    let bare = |s: &str| -> String { s.chars().filter(|c| !('\u{064B}'..='\u{065F}').contains(c) && *c != '\u{0670}' && *c != '\u{0640}').collect() };
    let has = |t: &crate::domain::Transaction, word: &str, f: &dyn Fn(&str) -> String| {
        let text = |v: Option<&Value>| v.and_then(Value::as_str).map(f).unwrap_or_default();
        f(&t.payee).contains(word) || f(&t.memo).contains(word)
            || t.splits.iter().any(|s| text(s.extra.get("payee")).contains(word) || text(s.extra.get("memo")).contains(word))
    };
    let marked: Vec<&str> = b.transactions.iter().filter(|t| has(t, "بقالة", &bare)).map(|t| t.id.as_str()).collect();
    let plain = b.transactions.iter().filter(|t| has(t, "بقالة", &|s: &str| s.to_owned())).count();
    let found = register(&b, "", "بقالة");
    assert_eq!(found, marked);
    assert!(found.len() > plain && plain > 0, "found {}, unmarked spelling only {plain}", found.len());
}

/// The receipts, their matched lines and the receiving rows a register on `account` lists for
/// `query` on 17 December 2026.
fn listed(b: &Budget, account: &str, query: Query) -> (Vec<(String, Vec<String>)>, usize) {
    let index = RegisterIndex::prepare(b);
    let q = ResolvedQuery::resolve(&query, account, "2026-12-17", index.format()).unwrap();
    let m = index.query(&q);
    (index.hits(&q, &m).into_iter().map(|h| (h.id, h.lines)).collect(), m.receiving_rows)
}

/// S02, from the desktop column: on All accounts, a query that names an account reads a receipt on
/// that account's side too, so `account:Savings Reserve` opens only the 30 leg and Vault only the
/// 20 leg, typed or as a chip, in the register and in global search. A word alone still doesn't
/// match a receiving leg's memo on All accounts (contract section 7, change 2).
#[test]
fn s02_an_account_named_on_all_accounts_reads_the_legs_where_they_arrive() {
    let b = sample();
    let text = |t: &str| listed(&b, "", Query { text: t.into(), ..Default::default() });
    let leg = |n: u32| (vec![("legs".to_owned(), vec![format!("legs:{n}")])], 0);
    assert_eq!(text("account:Savings Reserve"), leg(1));
    assert_eq!(text("account:Savings Vault"), leg(0));
    assert_eq!(text("acct:sav reserve"), leg(1), "a part of the name, any case");
    let chip = |t: &str| listed(&b, "", Query { text: t.into(), terms: vec![Term::Account { value: "Savings".into(), id: Some("savings".into()) }], dates: None });
    assert_eq!(chip("Reserve"), leg(1));
    assert_eq!(chip("Vault"), leg(0));
    // A leg's flag and clearing are its own there too: red is the uncleared 30, blue the cleared 20.
    assert_eq!(text("account:Savings is:red"), leg(1));
    assert_eq!(text("account:Savings is:blue is:uncleared"), (vec![], 0));
    // Unchanged: the account alone (the receipt, on its own side), a word alone, another account.
    assert_eq!(text("account:Savings"), (vec![("legs".to_owned(), vec!["legs:0".to_owned(), "legs:1".to_owned()])], 0));
    assert_eq!(text("Reserve"), (vec![], 0));
    assert_eq!(text("account:Checking Reserve"), (vec![], 0));
    // The Savings register itself, as before.
    assert_eq!(listed(&b, "savings", Query { text: "Reserve".into(), ..Default::default() }), (vec![("legs".to_owned(), vec!["legs:1".to_owned()])], 1));

    // Global search: typed, and with the Savings chip; the row says it matched the leg's memo.
    let env = Env::new(b, "2026-12", "2026-12-17");
    let row = |page: &SearchPage| -> Option<(Vec<String>, Option<MatchedField>, Option<String>)> {
        page.best.iter().chain(page.groups.iter().flat_map(|g| g.hits.iter())).find(|h| h.key == "transaction:legs").map(|h| {
            (h.fields.lines.iter().map(|l| l.line_key.clone()).collect(), h.fields.matched.clone(), h.fields.excerpt.clone())
        })
    };
    let reserve = Some((vec!["legs:1".to_owned()], Some(MatchedField::Memo), Some("Reserve".to_owned())));
    assert_eq!(row(&env.ask("account:Savings Reserve")), reserve);
    assert_eq!(row(&env.ask("account:Savings Vault")), Some((vec!["legs:0".to_owned()], Some(MatchedField::Memo), Some("Vault".to_owned()))));
    let chipped = env.request(&SearchRequest {
        session: "s1".into(), request: 1, text: "Reserve".into(), scope: Scope::Transactions,
        filters: vec![FilterChip::Account { account_id: "savings".into() }], ..Default::default()
    });
    assert_eq!(row(&chipped), reserve);
    assert_eq!(row(&env.ask("Reserve")), None, "All accounts without an account named");
}

/// S02, from the desktop column: "Did you mean" keeps a typed field as typed (`account:Savings`,
/// the account's exact name) and corrects only a free word; with nothing else to correct it
/// offers nothing, and it never offers the field's name back as a chip.
#[test]
fn s02_suggestions_keep_typed_fields_and_correct_only_free_words() {
    let env = Env::new(sample(), "2026-12", "2026-12-17");
    let corrections = |text: &str| -> Vec<String> {
        env.ask(text).suggestions.into_iter().filter_map(|s| match s {
            Suggestion::Correction { text, .. } => Some(text),
            _ => None,
        }).collect()
    };
    let chips = |text: &str| -> Vec<Suggestion> { env.ask(text).suggestions.into_iter().filter(|s| matches!(s, Suggestion::Filter { .. })).collect() };
    for text in ["account:Savings Vault", "account:Savings Reserve", "account:Savings Vualt", "acct:Savings vault"] {
        for c in corrections(text) {
            let field = text.split_whitespace().next().unwrap();
            assert!(c.starts_with(&format!("{field} ")), "{text}: {c}");
        }
        assert_eq!(chips(text), vec![], "{text}");
    }
    assert_eq!(corrections("account:Savings Vault"), Vec::<String>::new());
    // A free word is corrected in place; the field and the rest stay as typed.
    assert_eq!(corrections("Mapel"), vec!["Maple".to_owned()]);
    assert_eq!(corrections("account:Checking Mapel"), vec!["account:Checking Maple".to_owned()]);
    assert_eq!(corrections("payee:\"Maple Market\" Grocceries"), vec!["payee:\"Maple Market\" Groceries".to_owned()]);
    // A name inside free words is still offered as a chip.
    assert!(chips("groceries checking").iter().any(|s| matches!(s, Suggestion::Filter { chip: FilterChip::Account { account_id }, .. } if account_id == "checking")));
}

/// S11, from the desktop column: the desktop is never offered a place it has no control for.
/// Four have none at all and are the phones' only; movement history, snoozing and forecast
/// treatment exist on the desktop only on a category, so search offers them there only with one
/// (as How it adds up links movement history), never by name alone, and refuses them bare.
#[test]
fn s11_the_desktop_is_offered_only_what_it_can_land_on() {
    use super::registry::{self, get};
    for id in ["accounts.reconciledConfirm", "settings.flagNames", "investments.pending", "learn.milestones"] {
        assert_eq!(get(id).unwrap().platforms, &[Platform::Ios, Platform::Android], "{id}");
    }
    for id in ["budget.moves", "budget.snooze", "budget.forecastTreatment"] {
        let spec = get(id).unwrap();
        assert!(spec.on(Platform::Desktop), "{id}");
        assert_eq!(spec.needs_on(Platform::Desktop), &[registry::Arg::CategoryId], "{id}");
        assert!(spec.needs_on(Platform::Ios).is_empty() && spec.needs_on(Platform::Android).is_empty(), "{id}");
        let bare = SearchDestination { key: DestinationKey::new(id), args: DestinationArgs::default() };
        let on = SearchDestination { key: DestinationKey::new(id), args: DestinationArgs { category_id: Some("food".into()), ..Default::default() } };
        assert!(!spec.complete_on(Platform::Desktop, &bare) && spec.complete_on(Platform::Desktop, &on) && spec.complete_on(Platform::Ios, &bare), "{id}");
    }
    let exported = serde_json::to_value(registry::export()).unwrap();
    let entry = |id: &str| exported["destinations"].as_array().unwrap().iter().find(|d| d["id"] == id).unwrap().clone();
    assert_eq!(entry("budget.moves")["requiredOn"], json!({"desktop": ["categoryId"]}));
    assert!(entry("budget.month").get("requiredOn").is_none());

    let mut env = Env::new(engine(), "2026-12", "2026-12-17");
    let names = ["Movement history", "Snooze a target", "Forecast treatment", "Flag names", "First month", "Confirm changes to reconciled entries", "Pending investment activity"];
    let keys = ["destination:budget.moves", "destination:budget.snooze", "destination:budget.forecastTreatment", "destination:settings.flagNames",
        "destination:learn.milestones", "destination:accounts.reconciledConfirm", "destination:investments.pending"];
    for platform in [Platform::Desktop, Platform::Ios] {
        env.ctx.platform = platform;
        let mut offered = vec![];
        for name in names {
            offered.extend(shown(&env.ask(name)).into_iter().filter(|k| keys.contains(&k.as_str())));
        }
        if platform == Platform::Desktop {
            assert_eq!(offered, Vec::<String>::new());
        } else {
            for key in &keys[..6] {
                assert!(offered.contains(&key.to_string()), "{platform:?} {key}: {offered:?}");
            }
        }
    }
    // With a category, the desktop still gets movement history.
    env.ctx.platform = Platform::Desktop;
    let page = env.ask("How does groceries add up?");
    let moves: Vec<&SearchDestination> = page.best.iter().flat_map(|h| h.related.iter()).filter_map(|r| r.destination.as_ref()).filter(|d| d.key.as_str() == "budget.moves").collect();
    assert!(!moves.is_empty() && moves.iter().all(|d| d.args.category_id.is_some()), "{moves:?}");
}

// ---------------------------------------------------------------------------------------------
// Window follow-ups (reports/checks-desktop-window.md, "Window follow-ups"): the engine's part of
// the desktop window checks' defects.

/// Every hit a page shows, choices included.
fn hits(page: &SearchPage) -> Vec<&SearchHit> {
    let mut out = vec![];
    for hit in page.best.iter().chain(page.groups.iter().flat_map(|g| g.hits.iter())) {
        out.push(hit);
        out.extend(hit.choices.iter());
    }
    out
}

/// Window follow-up 1 (S11): snoozing and forecast treatment are reached on the desktop with a
/// category. A query naming both ("snooze rent", "rent forecast treatment", "groceries movement
/// history") offers the place with that `categoryId`, and a category's own row links them, each
/// only where the category has it: a snooze for a target this month, forecast treatment for a
/// target the Forecast can recast. The phones get the same; bare names stay the phones' only.
#[test]
fn window_snoozing_and_forecast_treatment_come_with_a_category() {
    use super::registry;
    let mut b = engine();
    // Rent has a plain monthly target; Groceries none; Visa is a card's payment category.
    b.categories.iter_mut().find(|c| c.id == "rent").unwrap().target = 150_000;
    let mut env = Env::new(b, "2026-12", "2026-12-17");
    let place = |env: &Env, text: &str, key: &str| -> Option<SearchDestination> {
        hits(&env.ask(text)).into_iter().filter_map(|h| h.destination.clone()).find(|d| d.key.as_str() == key)
    };
    for platform in [Platform::Desktop, Platform::Ios, Platform::Android] {
        env.ctx.platform = platform;
        for text in ["snooze rent", "Snooze my rent", "rent snooze target", "snooze target for Rent"] {
            let d = place(&env, text, "budget.snooze").unwrap_or_else(|| panic!("{platform:?} {text}: {:?}", shown(&env.ask(text))));
            // A snooze is this month's: it opens on the current month.
            assert_eq!((d.args.category_id.as_deref(), d.args.month.as_deref()), (Some("rent"), Some("2026-12")), "{text}");
            assert!(registry::check(&d).is_ok() && registry::get("budget.snooze").unwrap().complete_on(platform, &d));
        }
        for text in ["rent forecast treatment", "forecast treatment for rent", "Rent forecast"] {
            let d = place(&env, text, "budget.forecastTreatment").unwrap_or_else(|| panic!("{platform:?} {text}: {:?}", shown(&env.ask(text))));
            assert_eq!(d.args.category_id.as_deref(), Some("rent"), "{text}");
            assert!(registry::check(&d).is_ok() && registry::get("budget.forecastTreatment").unwrap().complete_on(platform, &d));
        }
        let moves = place(&env, "groceries movement history", "budget.moves").expect("movement history with a category");
        assert_eq!((moves.args.category_id.as_deref(), moves.args.month.as_deref()), (Some("food"), Some("2026-12")));
        // The best match is the place, under the category's path.
        let best = env.ask("snooze rent").best.unwrap();
        assert_eq!((best.key.as_str(), best.kind, best.title.as_str()), ("destination:budget.snooze:rent", HitKind::Destination, "Snooze a target"));
        assert_eq!((best.fields.category_id.as_deref(), best.fields.path.clone()), (Some("rent"), vec!["Bills".to_owned(), "Rent".to_owned()]));
        // Only where the category has it: Groceries has no target, a card payment no snooze.
        assert_eq!(place(&env, "snooze groceries", "budget.snooze"), None);
        assert_eq!(place(&env, "groceries forecast treatment", "budget.forecastTreatment"), None);
        assert_eq!(place(&env, "snooze visa", "budget.snooze"), None);
        // Words scattered through a name don't name it.
        assert_eq!(place(&env, "rent target", "budget.snooze"), None);
    }
    // The category's own row links them, with its id; Groceries' doesn't.
    env.ctx.platform = Platform::Desktop;
    let row = |text: &str, id: &str| env.ask(text).best.filter(|h| h.key == format!("category:{id}")).unwrap_or_else(|| panic!("{text}"));
    let rent = row("rent", "rent");
    let linked: Vec<(&str, &str, Option<&str>)> = rent.related.iter().filter_map(|r| r.destination.as_ref().map(|d| (r.role.as_str(), d.key.as_str(), d.args.category_id.as_deref()))).collect();
    assert!(linked.contains(&("snooze", "budget.snooze", Some("rent"))) && linked.contains(&("forecastTreatment", "budget.forecastTreatment", Some("rent"))), "{linked:?}");
    let groceries = row("groceries", "food");
    assert!(groceries.related.iter().all(|r| r.role != "snooze" && r.role != "forecastTreatment"), "{:?}", groceries.related);
    // Bare names are still never offered on the desktop (S11).
    for name in ["Snooze a target", "Forecast treatment", "Movement history"] {
        assert!(shown(&env.ask(name)).iter().all(|k| !k.starts_with("destination:budget.")), "{name}: {:?}", shown(&env.ask(name)));
    }
}

/// Window follow-up 2 (S11): the budget's own attention groups are offered by name only where the
/// attention answer lists them. One the read found complete and empty ("Forecast gaps" on a budget
/// with none) has nothing to open, so Go to leaves it out, as it never offers a client's group
/// with nothing to review; one with members is offered as before.
#[test]
fn window_an_empty_attention_group_isnt_offered_by_name() {
    use super::registry::{self, Kind};
    let env = Env::new(engine(), "2026-12", "2026-12-17");
    let read = env.caches.attention(&env.index.budget, &env.ctx.calculation, None, Some("budget-1")).unwrap();
    let mut offered = 0;
    let mut left_out = 0;
    for spec in registry::SPECS.iter().filter(|s| s.group == GroupKind::Attention && s.kind == Kind::Filter) {
        let group = read.groups.iter().find(|g| g.destination == spec.id).unwrap_or_else(|| panic!("{}", spec.id));
        let empty = group.availability == Availability::Complete && group.count == Some(0);
        let page = env.request(&SearchRequest { session: "s1".into(), request: 3, text: spec.title.into(), scope: Scope::GoTo, ..Default::default() });
        let found = shown(&page).contains(&format!("destination:{}", spec.id));
        assert_eq!(found, !empty, "{} ({:?}, {:?})", spec.id, group.availability, group.count);
        if empty { left_out += 1 } else { offered += 1 }
    }
    // The fixture has both kinds, Forecast gaps among the empty ones.
    assert!(offered > 0 && left_out > 0, "offered {offered}, left out {left_out}");
    let gaps = read.groups.iter().find(|g| g.destination == "reports.forecast").unwrap();
    assert_eq!((gaps.availability, gaps.count), (Availability::Complete, Some(0)));
    assert!(!shown(&env.ask("forecast gaps")).contains(&"destination:reports.forecast".to_owned()));
}

/// Window follow-up 3 (S11): a scheduled payment with no payee is named as the register and the
/// Schedules page name it: a transfer "Transfer: {account}" everywhere, any other "No payee" on the
/// desktop (its Scheduled list) and "Scheduled transaction" on the phones (their Schedules page),
/// in the request's language, from the engine's own catalog. It has no "Payee history" link,
/// and neither has its "Did I pay" answer; one with a payee keeps both.
#[test]
fn window_a_schedule_with_no_payee_is_named_and_offers_no_payee_history() {
    let mut b = engine();
    let schedule = |id: &str, transfer: Option<&str>| {
        let mut tx = json!({
            "id": format!("{id}-template"), "date": "2026-12-28", "accountId": "checking", "payee": "", "memo": "",
            "amount": -30000, "status": "uncleared", "splits": [{ "categoryId": "home", "amount": -30000 }],
        });
        if let Some(peer) = transfer {
            tx["transferAccountId"] = json!(peer);
        }
        json!({ "id": id, "nextDate": "2026-12-28", "anchorDate": "2026-01-28", "frequency": "monthly", "paused": false, "transaction": tx })
    };
    let list = b.extra.get_mut("schedules").and_then(Value::as_array_mut).unwrap();
    list.push(schedule("car-payment", Some("car")));
    list.push(schedule("unnamed", None));
    let mut env = Env::new(b, "2026-12", "2026-12-17");
    let bill = |env: &Env, id: &str| -> SearchHit {
        let key = format!("schedule:{id}");
        hits(&env.ask("household")).into_iter().find(|h| h.key == key).cloned().unwrap_or_else(|| panic!("{key}: {:?}", shown(&env.ask("household"))))
    };
    let payee_history = |h: &SearchHit| h.related.iter().any(|r| r.role == "payeeHistory" || r.destination.as_ref().is_some_and(|d| d.key.as_str() == "payees.history"));
    for (platform, unnamed) in [(Platform::Desktop, "No payee"), (Platform::Ios, "Scheduled transaction"), (Platform::Android, "Scheduled transaction")] {
        env.ctx.platform = platform;
        let car = bill(&env, "car-payment");
        assert_eq!(car.title, "Transfer: Car loan", "{platform:?}");
        assert!(!payee_history(&car), "{platform:?}: {:?}", car.related);
        let other = bill(&env, "unnamed");
        assert_eq!(other.title, unnamed, "{platform:?}");
        assert!(!payee_history(&other));
        // A named one keeps its payee and its history.
        let insurance = bill(&env, "insurance");
        assert!(insurance.title == "Insurance" && payee_history(&insurance));
    }
    // In the request's language.
    env.ctx.platform = Platform::Desktop;
    env.ctx.language = "ar".into();
    let car = bill(&env, "car-payment").title;
    assert!(car.starts_with("تحويل") && car.contains("Car loan"), "{car}");
    assert_eq!(bill(&env, "unnamed").title, crate::i18n::tr_in(crate::i18n::Language::Arabic, "No payee"));
    // "Did I pay" names it in its choices and its answer, and links no payee history.
    env.ctx.language = "en".into();
    let page = env.link(QueryLink { intent: IntentKey::BillPaid, subject: Some(SubjectRef::Schedule { schedule_id: "car-payment".into() }), period: None });
    let answer = page.best.unwrap();
    assert_eq!(answer.title, "Transfer: Car loan");
    assert!(!payee_history(&answer), "{:?}", answer.related);
    assert!(answer.related.iter().any(|r| r.role == "schedule"));
    let choices = env.ask("did i pay household").best.unwrap();
    let titles: Vec<&str> = choices.choices.iter().map(|c| c.title.as_str()).collect();
    assert!(titles.contains(&"Transfer: Car loan") && titles.contains(&"No payee") && !titles.contains(&""), "{titles:?}");
}

/// Window follow-up 4 (S04): Unapproved and Flagged are counted through the as-of day
/// (`attention.rs`), and their links now say so: the attention answer's carry the read's day as
/// `to`, Go to's the context's day, as Needs a category's do. The register's chip through that day
/// lists exactly what was counted; an entry dated after it, unapproved and flagged, isn't.
#[test]
fn window_unapproved_and_flagged_open_through_the_day_they_count() {
    use super::matcher::RegisterIndex;
    use super::query::{Dates, Needed, Query, ResolvedQuery, Term};
    let mut b = engine();
    let mut later = b.transactions.iter().find(|t| t.id == "t-unsorted").unwrap().clone();
    later.id = "t-later".into();
    later.date = "2026-12-20".into();
    later.extra.insert("flag".into(), json!("red"));
    b.transactions.push(later);
    let env = Env::new(b, "2026-12", "2026-12-17");
    let read = env.caches.attention(&env.index.budget, &env.ctx.calculation, None, Some("budget-1")).unwrap();
    let counted = |key: &str| -> Vec<String> {
        let group = read.groups.iter().find(|g| g.destination == key).unwrap();
        let mut ids: Vec<String> = group.members.iter().map(|m| match m {
            crate::attention::Member::Transaction { transaction_id, .. } => transaction_id.clone(),
            other => panic!("{other:?}"),
        }).collect();
        ids.sort();
        ids
    };
    assert_eq!(counted("transactions.unapproved"), vec!["t-unsorted".to_owned()]);
    assert_eq!(counted("transactions.flagged"), vec!["t-trip".to_owned()]);
    let register = RegisterIndex::prepare(&env.index.budget);
    let opens = |d: &SearchDestination| -> Vec<String> {
        super::registry::check(d).unwrap();
        let term = match d.key.as_str() {
            "transactions.unapproved" => Term::Approval { value: Needed::Needed },
            "transactions.flagged" => Term::Flag { value: "any".into() },
            other => panic!("{other}"),
        };
        let to = d.args.to.clone().unwrap_or_else(|| panic!("no `to`: {d:?}"));
        let query = Query { text: String::new(), terms: vec![term], dates: Some(Dates { preset: "custom".into(), from: None, to: Some(to) }) };
        let q = ResolvedQuery::resolve(&query, "", "2026-12-17", register.format()).unwrap();
        let mut ids: Vec<String> = register.query(&q).indices().map(|i| register.ids()[i].clone()).collect();
        ids.sort();
        ids
    };
    let answer = env.ask("What needs attention?").best.unwrap();
    for (role, key) in [("unapproved", "transactions.unapproved"), ("flagged", "transactions.flagged")] {
        // The attention answer's link.
        let link = answer.related.iter().find(|r| r.role == role).and_then(|r| r.destination.clone()).unwrap_or_else(|| panic!("{role}: {:?}", answer.related));
        assert_eq!((link.key.as_str(), link.args.to.as_deref()), (key, Some("2026-12-17")));
        assert_eq!(opens(&link), counted(key), "{role}");
        // Go to's, by name.
        let title = super::registry::get(key).unwrap().title;
        let page = env.request(&SearchRequest { session: "s1".into(), request: 4, text: title.into(), scope: Scope::GoTo, ..Default::default() });
        let go = hits(&page).into_iter().find(|h| h.key == format!("destination:{key}")).and_then(|h| h.destination.clone()).unwrap_or_else(|| panic!("{key}: {:?}", shown(&page)));
        assert_eq!(go.args.to.as_deref(), Some("2026-12-17"));
        assert_eq!(opens(&go), counted(key), "{key}");
    }
}
