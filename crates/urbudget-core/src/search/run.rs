//! One query from input to page (plan section 4, "How matching works"; section 5, "One query
//! from input to destination"). Pure: it reads a prepared index, the Learn catalog and the
//! client's sources, and returns a page bound to its request. The session service decides which
//! index is current and when a request is superseded.
//!
//! **Ranking** (section 4): an explicit intent first, then exact titles and names, word prefixes
//! (the shorter name first), other text, and typo suggestions only as suggestions. "How do I"
//! favours Learn, "open" destinations, an amount transactions; for a payee prefix the payee
//! comes before its purchases. Remaining ties: the current page's account or category, then the
//! newer transaction, then the stable key. Exact results of other groups stay visible.
//!
//! **Transactions** are the matcher's (`search::matcher`, plan section 5 "Use one matcher"): the
//! text and chips become one [`ResolvedQuery`] on all accounts, as the register and **See all**
//! read them, so the group lists exactly the receipts and lines See all opens.
use super::answers::{self, Ask, Caches, Resolution};
use super::contract::*;
use super::index::BudgetIndex;
use super::intents;
use super::learn::{LearnIndex, LearnKind};
use super::normalize::{self, NumberFormat};
use super::query::{AmountScope, Dates, Kind, Literal, Needed, Query, ResolvedQuery, SubcategorySelector, Term};
use super::registry::{self, to};
use super::text;
use crate::domain::Transaction;
use std::collections::{BTreeMap, HashMap};

/// The open budget as this request sees it.
pub enum BudgetSource<'a> {
    Ready(&'a BudgetIndex, &'a Caches),
    Loading,
    Unavailable,
}

pub struct Sources<'a> {
    pub budget: BudgetSource<'a>,
    pub learn: &'a LearnIndex,
    pub saved_views: Option<&'a [SavedViewRef]>,
    pub attention: Option<&'a ClientAttentionState>,
}

/// What every reply carries back.
#[derive(Clone, Debug, Default)]
pub struct Binding {
    pub session: String,
    pub request: u64,
    pub context_key: String,
    pub language_epoch: u32,
}

const PAGE_SIZE: usize = 25;

fn tier(reason: MatchReason) -> i64 {
    match reason {
        MatchReason::Intent => 6,
        MatchReason::Filter => 5,
        MatchReason::Exact | MatchReason::Alias => 4,
        MatchReason::Prefix => 3,
        MatchReason::Words => 2,
    }
}

fn weight(kind: GroupKind) -> i64 {
    match kind {
        GroupKind::Categories | GroupKind::Accounts | GroupKind::Loans => 9,
        GroupKind::Payees | GroupKind::Bills | GroupKind::Holdings => 8,
        GroupKind::SavedViews => 7,
        GroupKind::GoTo => 6,
        GroupKind::Learn => 5,
        GroupKind::Attention => 4,
        GroupKind::Transactions => 3,
    }
}

/// How well a folded name matches the words.
fn name_match(folded: &str, q: &[String]) -> Option<MatchReason> {
    if q.is_empty() {
        return None;
    }
    if text::units(folded) == q {
        Some(MatchReason::Exact)
    } else if text::prefix_of(folded, q) {
        Some(MatchReason::Prefix)
    } else if text::contains_all(folded, q) {
        Some(MatchReason::Words)
    } else {
        None
    }
}

struct Ranked {
    group: GroupKind,
    hit: SearchHit,
    date: String,
}

struct Ranker<'a> {
    ctx: &'a SearchContext,
    learn_cue: bool,
    open_cue: bool,
    amount_cue: bool,
    out: Vec<Ranked>,
    /// Matches of a group ranked below every row it pushed: counted in its total, never built.
    unbuilt: HashMap<GroupKind, usize>,
}

impl Ranker<'_> {
    fn push(&mut self, group: GroupKind, mut hit: SearchHit, len: usize, date: &str) {
        let cue = match group {
            GroupKind::Learn => self.learn_cue,
            GroupKind::GoTo => self.open_cue,
            GroupKind::Transactions => self.amount_cue,
            _ => false,
        };
        let page = self.ctx.page.account_id.is_some() && hit.fields.account_id == self.ctx.page.account_id
            || self.ctx.page.category_id.is_some() && hit.fields.category_id == self.ctx.page.category_id;
        hit.score = tier(hit.reason) * 1_000_000_000 + i64::from(cue) * 100_000_000 + weight(group) * 1_000_000 + i64::from(page) * 100_000 + (99_999 - len.min(99_999) as i64);
        self.out.push(Ranked { group, hit, date: date.to_owned() });
    }
}

fn hit(key: String, kind: HitKind, reason: MatchReason, title: &str) -> SearchHit {
    SearchHit { key, kind, reason, title: title.to_owned(), fields: HitFields::default(), answer: None, choices: vec![], destination: None, related: vec![], score: 0 }
}

fn rel(role: &str, d: SearchDestination) -> Related {
    Related { role: role.into(), destination: Some(d), link: None, title: None }
}

fn learn_destination(kind: LearnKind, id: &str) -> SearchDestination {
    to("learn.item", DestinationArgs { learn_kind: Some(kind.code().into()), learn_id: Some(id.into()), ..Default::default() })
}

/// The search. `cancelled` is polled between sources and while scanning transactions: a
/// superseded request stops early and comes back marked `superseded`.
pub fn search(ctx: &SearchContext, req: &SearchRequest, src: &Sources, binding: &Binding, cancelled: &dyn Fn() -> bool) -> Result<SearchPage, String> {
    let lang = ctx.language();
    let folded = normalize::discovery(&req.text);
    let units = text::units(&folded);
    let private = ctx.access.private_rows();
    let budget = match (&src.budget, private) {
        (BudgetSource::Ready(ix, c), true) => Some((*ix, *c)),
        _ => None,
    };
    let mut page = SearchPage {
        contract: CONTRACT_VERSION,
        session: binding.session.clone(),
        request: binding.request,
        context_key: binding.context_key.clone(),
        language_epoch: binding.language_epoch,
        interpretation: Interpretation { catalog_version: intents::catalog(lang).version, filters: req.filters.clone(), ..Default::default() },
        best: None,
        groups: vec![],
        sources: sources(ctx, src, private),
        suggestions: vec![],
        next_cursor: None,
        superseded: false,
    };
    let (cursor_group, offset) = match &req.cursor {
        Some(c) => cursor_offset(c, binding, req)?,
        None => (None, 0),
    };

    // 1. What was asked: a selected link, or a recognized phrase.
    let recognized = match &req.link {
        Some(link) => Some((link.intent, None, link.period.clone(), link.subject.clone())),
        None => intents::recognize(&units, &ctx.calculation, lang).map(|r| (r.intent, r.subject, r.period, None)),
    };
    let literal: Vec<String> = match &recognized {
        Some((_, Some(words), _, _)) => words.clone(),
        Some((_, None, _, Some(subject))) => budget.map(|(ix, _)| text::units(&normalize::discovery(&answers::title(ix, subject)))).unwrap_or_default(),
        Some(_) => vec![],
        None => units.clone(),
    };
    page.interpretation.terms = literal.clone();
    let mut r = Ranker {
        ctx,
        learn_cue: intents::starts_with_cue(&units, |c| &c.learn_cues, lang),
        open_cue: intents::starts_with_cue(&units, |c| &c.open_cues, lang),
        amount_cue: false,
        out: vec![],
        unbuilt: HashMap::new(),
    };
    // The Transactions group's query: what was typed, as the register reads it, or the words of
    // a recognized question's subject.
    let tx_text = if recognized.is_none() { req.text.clone() } else { text::join(&literal) };
    let tx_query = match budget {
        Some((ix, _)) => Some(transaction_query(ctx, &number_format(ctx, ix), &tx_text, &req.filters)?),
        None => None,
    };
    r.amount_cue = tx_query.as_ref().is_some_and(|q| q.literals.iter().any(|l| l.amount.is_some()) || q.terms.iter().any(|t| matches!(t, Term::Amount { .. })));

    // 2. The answer, or the choice it needs.
    let mut best: Option<SearchHit> = None;
    if let Some((intent, words, period, subject)) = &recognized {
        page.interpretation.intent = Some(*intent);
        page.interpretation.period = period.clone();
        match intent {
            IntentKey::Define | IntentKey::HowTo | IntentKey::Open => {}
            _ => {
                if let Some((ix, caches)) = budget {
                    let ask = Ask { index: ix, ctx, caches, client: src.attention };
                    let resolution = match (subject, words) {
                        (Some(s), _) => Resolution::One(s.clone()),
                        (None, Some(w)) => answers::resolve(&ask, *intent, w),
                        (None, None) => match intent {
                            IntentKey::ExtraPayment | IntentKey::LoanPayoff => answers::resolve(&ask, *intent, &text::units("loan")),
                            _ => Resolution::None,
                        },
                    };
                    let needs_subject = !matches!(intent, IntentKey::Spending | IntentKey::Refunds | IntentKey::LoanOwed | IntentKey::BillsDue | IntentKey::ShortBills | IntentKey::Attention);
                    match resolution {
                        Resolution::One(s) => {
                            page.interpretation.subject = Some(s.clone());
                            best = answers::answer(&ask, *intent, Some(&s), period.clone())?;
                        }
                        Resolution::Many(list) => best = Some(answers::choices(&ask, *intent, &list, period.as_ref())),
                        Resolution::None if !needs_subject && words.is_none() => best = answers::answer(&ask, *intent, None, period.clone())?,
                        Resolution::None => {}
                    }
                }
            }
        }
    }
    if cancelled() {
        page.superseded = true;
        return Ok(page);
    }

    // 3. Literal matches in every source the scope covers.
    // The first page may have lifted the only hit in a different group.
    // Subsequent pages belong to the group named in that cursor.
    let wanted = |g: GroupKind| match (req.group.or(cursor_group), req.scope) {
        (Some(only), _) => only == g,
        (None, Scope::All) => true,
        (None, scope) => g.scope() == scope,
    };
    if wanted(GroupKind::GoTo) {
        destinations(&mut r, ctx, &literal, budget, src.attention);
        if let Some((ix, _)) = budget {
            category_places(&mut r, ix, ctx, &literal);
        }
    }
    if wanted(GroupKind::Learn) {
        learn(&mut r, src.learn, &literal, ctx, recognized.as_ref().map(|r| r.0));
    }
    if let Some((ix, caches)) = budget {
        records(&mut r, ix, caches, ctx, &literal, &wanted);
        if wanted(GroupKind::SavedViews) {
            for v in src.saved_views.unwrap_or_default() {
                if let Some(reason) = name_match(&normalize::discovery(&v.name), &literal) {
                    let mut h = hit(format!("savedView:{}", v.id), HitKind::SavedView, reason, &v.name);
                    h.fields.inactive = v.broken;
                    h.destination = Some(if v.broken {
                        to("transactions.savedViewRepair", DestinationArgs { saved_view_id: Some(v.id.clone()), ..Default::default() })
                    } else {
                        to("transactions.savedView", DestinationArgs { saved_view_id: Some(v.id.clone()), ..Default::default() })
                    });
                    let n = v.name.chars().count();
                    r.push(GroupKind::SavedViews, h, n, "");
                }
            }
        }
        if let Some(q) = tx_query.as_ref().filter(|q| wanted(GroupKind::Transactions) && !q.is_unrestricted()) {
            if !transactions(&mut r, ix, ctx, q, offset, cancelled) {
                page.superseded = true;
                return Ok(page);
            }
        }
    }
    if cancelled() {
        page.superseded = true;
        return Ok(page);
    }

    // 4. Suggestions: never applied without a choice.
    if recognized.is_none() && req.link.is_none() {
        page.suggestions = suggestions(ctx, budget.map(|b| b.0), src.learn, &req.text, &units, &r.out);
    }

    // 5. Order, best match and groups.
    r.out.sort_by(|a, b| b.hit.score.cmp(&a.hit.score).then_with(|| b.date.cmp(&a.date)).then_with(|| a.hit.key.cmp(&b.hit.key)));
    // The group a best match was lifted out of: it's still one of that group's matches.
    let mut lifted: Option<GroupKind> = None;
    if best.is_none() && req.group.is_none() && offset == 0 {
        // Define, How to and Open: the intent's own top match is the best one.
        if let Some((intent, ..)) = &recognized {
            let group = match intent {
                IntentKey::Define | IntentKey::HowTo => Some(GroupKind::Learn),
                IntentKey::Open => Some(GroupKind::GoTo),
                _ => None,
            };
            let kind_ok = |h: &SearchHit| *intent != IntentKey::Define || h.kind == HitKind::Term;
            if let Some(pos) = r.out.iter().position(|x| Some(x.group) == group && kind_ok(&x.hit) && x.hit.reason != MatchReason::Words) {
                let mut found = r.out.remove(pos);
                lifted = Some(found.group);
                found.hit.reason = MatchReason::Intent;
                if *intent == IntentKey::Define {
                    if let Some(c) = ctx.page.category_id.clone().filter(|_| budget.is_some()) {
                        found.hit.related.push(rel("explainCategory", to("budget.explain", DestinationArgs { category_id: Some(c), month: Some(ctx.calculation.view_month.clone()), ..Default::default() })));
                    }
                }
                best = Some(found.hit);
            }
        } else if let Some(first) = r.out.first() {
            if first.hit.reason != MatchReason::Words || r.out.len() == 1 {
                let first = r.out.remove(0);
                lifted = Some(first.group);
                best = Some(first.hit);
            }
        }
    }
    page.best = if offset == 0 { best } else { None };
    if let Some(only) = cursor_group { r.out.retain(|x| x.group == only); }
    let mut groups: BTreeMap<GroupKind, Vec<SearchHit>> = BTreeMap::new();
    let mut order: Vec<GroupKind> = vec![];
    for x in r.out {
        if !order.contains(&x.group) {
            order.push(x.group);
        }
        groups.entry(x.group).or_default().push(x.hit);
    }
    let single = req.group.is_some() || (req.scope != Scope::All && order.len() == 1);
    let rows = if single { req.page_size.map_or(PAGE_SIZE, |n| (n.min(MAX_PAGE_SIZE)) as usize).max(1) } else if req.scope == Scope::All { ALL_GROUP_ROWS } else { PAGE_SIZE };
    for kind in order {
        let list = groups.remove(&kind).unwrap_or_default();
        // The total counts every match, a best match lifted out of the group included (contract
        // section 3), so "Show all N" and "See all N" are what the expanded group and the register
        // list. A cursor's offset counts the same way: the lifted match first (it's lifted only on
        // a first page), so the next page starts after the last row shown, never on it.
        let best_here = usize::from(lifted == Some(kind));
        let total = best_here + list.len() + r.unbuilt.get(&kind).copied().unwrap_or(0);
        let start = if single { offset.min(total) } else { 0 };
        let shown: Vec<SearchHit> = list.into_iter().skip(start).take(rows).collect();
        let next = best_here + start + shown.len();
        let more = next < total;
        if single && more {
            page.next_cursor = Some(cursor(binding, req, kind, next));
        }
        let state = if kind.private() { page.sources.iter().find(|s| s.source == SourceKind::Budget).map_or(SourceState::Complete, |s| s.state) } else { SourceState::Complete };
        let see_all = (kind == GroupKind::Transactions).then(|| {
            let filters = budget.map_or_else(|| req.filters.clone(), |(ix, _)| see_all_filters(ix, &req.filters, &as_of_day(ctx)));
            to("transactions.query", DestinationArgs { text: Some(tx_text.clone()), filters, revision: budget.map(|b| b.0.identity.token.clone()), ..Default::default() })
        });
        page.groups.push(Group { kind, hits: shown, total: Some(total as u32), more, state, see_all });
    }
    Ok(page)
}

/// The day the context counts through: its as-of day, or its as-of month's last day.
fn as_of_day(ctx: &SearchContext) -> String {
    if ctx.calculation.has_day() {
        ctx.calculation.as_of_date.clone()
    } else {
        crate::calendar::last_day(&ctx.calculation.as_of_month).unwrap_or_else(|| ctx.calculation.as_of_date.clone())
    }
}

/// The budget's number format, with the context's decimal separator when it names another.
fn number_format(ctx: &SearchContext, ix: &BudgetIndex) -> NumberFormat {
    let mut format = *ix.register.format();
    match ctx.formatting.decimal.as_deref() {
        Some(",") if format.decimal != ',' => (format.decimal, format.group) = (',', Some('.')),
        Some(".") if format.decimal != '.' => (format.decimal, format.group) = ('.', Some(',')),
        _ => {}
    }
    format
}

/// The text and chips as the register reads them on all accounts (register contract section 2;
/// desktop `handoffFilters`): date chips intersect, a category chip's `plain` is No subcategory,
/// and Needs a category counts through the context's day, as the shared set does
/// (`attention::needs_category`).
fn transaction_query(ctx: &SearchContext, format: &NumberFormat, text: &str, filters: &[FilterChip]) -> Result<ResolvedQuery, String> {
    let today = as_of_day(ctx);
    let mut terms = vec![];
    let (mut from, mut to): (Option<String>, Option<String>) = (None, None);
    let through = |day: &str, to: &mut Option<String>| {
        if to.as_deref().is_none_or(|t| day < t) {
            *to = Some(day.to_owned());
        }
    };
    for chip in filters {
        match chip {
            FilterChip::DateRange { from: f, to: t } => {
                if from.as_deref().is_none_or(|old| f.as_str() > old) {
                    from = Some(f.clone());
                }
                through(t, &mut to);
            }
            FilterChip::Account { account_id } => terms.push(Term::Account { value: String::new(), id: Some(account_id.clone()) }),
            FilterChip::Category { category_id, subcategory_id, plain } => terms.push(Term::Category {
                value: String::new(),
                id: Some(category_id.clone()),
                subcategory: if *plain { Some(SubcategorySelector::None) } else { subcategory_id.clone().map(|id| SubcategorySelector::Id { id }) },
                detail: None,
            }),
            FilterChip::PayeeIs { payee } => terms.push(Term::Payee { value: payee.clone(), exact: true }),
            FilterChip::Inflow => terms.push(Term::Kind { value: Kind::Inflow, scope: AmountScope::Receipt }),
            FilterChip::Outflow => terms.push(Term::Kind { value: Kind::Outflow, scope: AmountScope::Receipt }),
            FilterChip::Split => terms.push(Term::Kind { value: Kind::Split, scope: AmountScope::Receipt }),
            FilterChip::Transfer => terms.push(Term::Kind { value: Kind::Transfer, scope: AmountScope::Receipt }),
            FilterChip::NeedsCategory => {
                terms.push(Term::Categorization { value: Needed::Needed });
                through(&today, &mut to);
            }
            FilterChip::Unapproved => terms.push(Term::Approval { value: Needed::Needed }),
            FilterChip::Flagged => terms.push(Term::Flag { value: "any".into() }),
        }
    }
    let dates = (from.is_some() || to.is_some()).then(|| Dates { preset: "custom".into(), from, to });
    ResolvedQuery::resolve(&Query { text: text.to_owned(), terms, dates }, "", &today, format)
}

/// See all's chips: the request's, with its dates as one range that also ends on the context's
/// day when Needs a category is among them, so the register opens exactly the group's receipts
/// (the register's own chip finds later entries too). Unchanged otherwise.
fn see_all_filters(ix: &BudgetIndex, filters: &[FilterChip], today: &str) -> Vec<FilterChip> {
    let ranges = filters.iter().filter(|f| matches!(f, FilterChip::DateRange { .. })).count();
    let needs = filters.contains(&FilterChip::NeedsCategory);
    if ranges < 2 && !needs {
        return filters.to_vec();
    }
    let mut from: Option<&str> = None;
    let mut to: Option<&str> = needs.then_some(today);
    for f in filters {
        if let FilterChip::DateRange { from: a, to: b } = f {
            from = Some(from.map_or(a.as_str(), |x| x.max(a.as_str())));
            to = Some(to.map_or(b.as_str(), |x| x.min(b.as_str())));
        }
    }
    let earliest = ix.budget.transactions.iter().map(|t| t.date.as_str()).min().unwrap_or(today);
    let range = FilterChip::DateRange { from: from.unwrap_or(earliest.min(today)).to_owned(), to: to.unwrap_or(today).to_owned() };
    let mut out: Vec<FilterChip> = filters.iter().filter(|f| !matches!(f, FilterChip::DateRange { .. })).cloned().collect();
    out.push(range);
    out
}

/// The Transactions group: the matcher's receipts and lines for `q`, ordered as the page ranks
/// them (the current page's account or category first, then newer, then the id). Only the rows a
/// page can show are built; the rest are counted. False when a newer request superseded this one.
fn transactions(r: &mut Ranker, ix: &BudgetIndex, ctx: &SearchContext, q: &ResolvedQuery, offset: usize, cancelled: &dyn Fn() -> bool) -> bool {
    if cancelled() {
        return false;
    }
    let found = crate::i18n::with_language(ctx.language(), || ix.register.query(q));
    if cancelled() {
        return false;
    }
    let on_page = |t: &Transaction| {
        ctx.page.account_id.as_deref() == Some(t.account_id.as_str())
            || ctx.page.category_id.is_some() && matches!(t.splits.as_slice(), [only] if only.category_id == ctx.page.category_id)
    };
    let mut order: Vec<(bool, &Transaction, usize)> = found.indices().map(|i| (on_page(ix.tx_at(i)), ix.tx_at(i), i)).collect();
    // The best match, then a cursor's offset and the largest page after it.
    let keep = (offset + MAX_PAGE_SIZE as usize + 1).min(order.len());
    let rank = |a: &(bool, &Transaction, usize), b: &(bool, &Transaction, usize)| b.0.cmp(&a.0).then_with(|| b.1.date.cmp(&a.1.date)).then_with(|| a.1.id.cmp(&b.1.id));
    if keep < order.len() {
        order.select_nth_unstable_by(keep, rank);
        order.truncate(keep);
    }
    order.sort_by(rank);
    r.unbuilt.insert(GroupKind::Transactions, found.count - order.len());
    let reason = if q.literals.is_empty() { MatchReason::Filter } else { MatchReason::Words };
    let lines_of = crate::subcategories::Lines::new(&ix.budget);
    let child = |t: &Transaction, s: &crate::domain::Split| ix.definitions.line_child(&lines_of, t, s).map(|d| d.id.clone());
    for (_, t, i) in order {
        // Lines: those the matcher names when only some matched; none when the whole receipt did.
        let lines: Vec<u32> = found.partial.binary_search_by_key(&(i as u32), |(n, _)| *n).map(|n| found.partial[n].1.clone()).unwrap_or_default();
        let mut h = hit(format!("transaction:{}", t.id), HitKind::Transaction, reason, &t.payee);
        h.fields.date = Some(t.date.clone());
        h.fields.account_id = Some(t.account_id.clone());
        h.fields.amount = Some(t.amount);
        if let [only] = t.splits.as_slice() {
            h.fields.category_id = only.category_id.clone();
            h.fields.subcategory_id = child(t, only);
        }
        let (field, memo) = matched_field(ix, t, &lines, &q.literals, &child);
        h.fields.matched = Some(field);
        h.fields.lines = lines
            .iter()
            .map(|&l| {
                let s = &t.splits[l as usize];
                LineRef { line_key: format!("{}:{l}", t.id), category_id: s.category_id.clone(), subcategory_id: child(t, s), amount: s.amount }
            })
            .collect();
        if let Some(memo) = memo.filter(|_| !ctx.privacy.hide_amounts) {
            h.fields.excerpt = Some(memo.chars().take(80).collect());
        }
        let status = serde_json::to_value(t.status).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
        h.fields.labels.insert("status".into(), status);
        if let Some(flag) = t.extra.get("flag").and_then(|v| v.as_str()).filter(|f| !f.is_empty()) {
            h.fields.labels.insert("flag".into(), flag.into());
        }
        if t.extra.get("approved").and_then(|v| v.as_bool()) == Some(false) {
            h.fields.labels.insert("approved".into(), "false".into());
        }
        h.destination = Some(to(
            "transactions.focus",
            DestinationArgs {
                transaction_id: Some(t.id.clone()),
                account_id: Some(t.account_id.clone()),
                line_keys: h.fields.lines.iter().map(|l| l.line_key.clone()).collect(),
                revision: Some(ix.identity.token.clone()),
                ..Default::default()
            },
        ));
        r.push(GroupKind::Transactions, h, 0, &t.date);
    }
    true
}

/// Which field a shown row matched by, for its label, and the memo it matched in: the first word
/// found, by the matcher's rules (folded text containing the word, or its amount), in a matched
/// line's own fields, then the receipt's. Membership is the matcher's; this only explains a row.
fn matched_field<'t>(ix: &BudgetIndex, t: &'t Transaction, lines: &[u32], literals: &[Literal], child_of: &dyn Fn(&Transaction, &crate::domain::Split) -> Option<String>) -> (MatchedField, Option<&'t str>) {
    let format = ix.register.format();
    let has = |text: &str, l: &Literal| !text.is_empty() && normalize::fold(text).contains(l.text.as_str());
    let amount = |cents: i64, l: &Literal| l.amount == Some(cents.abs()) || format.plain(cents).contains(l.text.as_str());
    let account = |id: &str, l: &Literal| ix.account(id).is_some_and(|a| has(&a.name, l));
    let all: Vec<u32> = (0..t.splits.len() as u32).collect();
    let lines = if lines.is_empty() { &all[..] } else { lines };
    for l in literals {
        for &n in lines {
            let s = &t.splits[n as usize];
            let own = |key: &str| s.extra.get(key).and_then(|v| v.as_str()).unwrap_or("");
            if has(own("payee"), l) {
                return (MatchedField::Payee, None);
            }
            if has(own("memo"), l) {
                return (MatchedField::Memo, Some(own("memo")));
            }
            // A leg's memo where it arrives (matched when the query names that account).
            let leg = s.extra.get("transferSource").and_then(|x| x.get("memo")).and_then(|v| v.as_str()).unwrap_or("");
            if has(leg, l) {
                return (MatchedField::Memo, Some(leg));
            }
            let category = s.category_id.as_deref().and_then(|c| ix.category(c)).is_some_and(|c| has(&c.name, l));
            let child = child_of(t, s).and_then(|d| ix.definitions.get(&d).map(|c| has(&c.name, l))).unwrap_or(false);
            if category || child {
                return (MatchedField::Category, None);
            }
            if crate::ledger::transfer(s).is_some_and(|a| account(a, l)) {
                return (MatchedField::Account, None);
            }
            if amount(s.amount, l) {
                return (MatchedField::Amount, None);
            }
        }
        if has(&t.payee, l) {
            return (MatchedField::Payee, None);
        }
        if has(&t.memo, l) {
            return (MatchedField::Memo, Some(&t.memo));
        }
        let arriving = t.extra.get("transferSource").and_then(|x| x.get("memo")).and_then(|v| v.as_str()).unwrap_or("");
        if has(arriving, l) {
            return (MatchedField::Memo, Some(arriving));
        }
        if account(&t.account_id, l) || t.transfer_account_id.as_deref().is_some_and(|a| account(a, l)) {
            return (MatchedField::Account, None);
        }
        if amount(t.amount, l) {
            return (MatchedField::Amount, None);
        }
        if t.date.contains(l.text.as_str()) {
            return (MatchedField::Date, None);
        }
    }
    (MatchedField::Text, None)
}

fn sources(ctx: &SearchContext, src: &Sources, private: bool) -> Vec<SourceStatus> {
    let budget = if !private {
        SourceState::Unavailable
    } else {
        match src.budget {
            BudgetSource::Ready(..) => SourceState::Complete,
            BudgetSource::Loading => SourceState::Loading,
            BudgetSource::Unavailable => SourceState::Unavailable,
        }
    };
    let client = |given: bool| if !private { SourceState::Unavailable } else if given { SourceState::Complete } else { SourceState::Unavailable };
    let _ = ctx;
    vec![
        SourceStatus { source: SourceKind::App, state: SourceState::Complete },
        SourceStatus { source: SourceKind::Learn, state: SourceState::Complete },
        SourceStatus { source: SourceKind::Budget, state: budget },
        SourceStatus { source: SourceKind::SavedViews, state: client(src.saved_views.is_some()) },
        SourceStatus { source: SourceKind::Attention, state: client(src.attention.is_some()) },
    ]
}

/// How `q` names `spec` on this client: its visible title or an alias, in the request's language
/// or English. The title the row shows and the client's handler come with it. None when it doesn't
/// match, or when the client sent handlers and none is this one's.
fn spec_match<'c>(ctx: &'c SearchContext, catalogs: &[&intents::Catalog], spec: &registry::Spec, q: &[String]) -> Option<(MatchReason, String, Option<&'c HandlerInfo>)> {
    let handler = ctx.handlers.iter().find(|h| h.key.as_str() == spec.id);
    if !ctx.handlers.is_empty() && handler.is_none() {
        return None;
    }
    // The client's own visible title; the registry's English one only for a client that didn't
    // send its handlers (tests, an older client).
    let title = handler.and_then(|h| h.title.clone()).unwrap_or_else(|| spec.title.to_owned());
    let mut reason = name_match(&normalize::discovery(&title), q);
    for c in catalogs {
        for (key, alias) in &c.aliases {
            if key != spec.id {
                continue;
            }
            let found = name_match(alias, q).map(|m| if m == MatchReason::Exact { MatchReason::Alias } else { m });
            if found.is_some_and(|f| reason.is_none_or(|old| tier(f) > tier(old))) {
                reason = found;
            }
        }
    }
    reason.map(|reason| (reason, title, handler))
}

/// App destinations this client opens, by visible title and aliases in the request's language.
fn destinations(r: &mut Ranker, ctx: &SearchContext, q: &[String], budget: Option<(&BudgetIndex, &Caches)>, client: Option<&ClientAttentionState>) {
    if q.is_empty() {
        return;
    }
    let catalogs = intents::catalogs(ctx.language());
    // Never one this platform opens only with an argument (registry::NEEDS_ON), and with no budget
    // open, never one that needs a budget (registry::WITHOUT_BUDGET).
    let no_budget = !ctx.access.private_rows();
    // The budget's own attention groups by name only where the attention answer lists them: a
    // group the read found complete and empty has nothing to open (contract section 4), as a
    // client's group with nothing to review is never offered. Read once, and only when one matches.
    let attention = std::cell::OnceCell::new();
    let empty = |id: &str| {
        let Some((ix, caches)) = budget else { return false };
        let read = attention.get_or_init(|| caches.attention(&ix.budget, &ctx.calculation, client, ctx.budget.as_ref().map(|b| b.id.as_str())).ok());
        read.as_ref()
            .and_then(|a| a.groups.iter().find(|g| g.handle.is_none() && g.destination == id))
            .is_some_and(|g| g.availability == Availability::Complete && g.count == Some(0))
    };
    for spec in registry::SPECS.iter().filter(|s| {
        s.listed() && s.offered(ctx.platform, |c| ctx.has(c)) && s.needs_on(ctx.platform).is_empty() && !(no_budget && s.needs_budget(ctx.platform))
    }) {
        let Some((reason, title, handler)) = spec_match(ctx, &catalogs, spec, q) else { continue };
        if spec.group == GroupKind::Attention && spec.kind == registry::Kind::Filter && empty(spec.id) {
            continue;
        }
        let mut h = hit(format!("destination:{}", spec.id), HitKind::Destination, reason, &title);
        if let Some(handler) = handler {
            h.fields.path = handler.breadcrumb.clone();
        }
        // Needs a category, Unapproved and Flagged are counted through the context's day (the
        // shared read's): the list opens exactly that.
        use crate::attention::destination::{FLAGGED, NEEDS_CATEGORY, UNAPPROVED};
        let args = if [NEEDS_CATEGORY, UNAPPROVED, FLAGGED].contains(&spec.id) { DestinationArgs { to: Some(as_of_day(ctx)), ..Default::default() } } else { DestinationArgs::default() };
        h.destination = Some(SearchDestination { key: DestinationKey::new(spec.id), args });
        r.push(GroupKind::GoTo, h, title.chars().count(), "");
    }
}

/// A place that is a category's on some platform ([`registry::Spec::on_a_category`]: movement
/// history, snoozing, forecast treatment), offered with the category a query names beside the
/// place's own words, in either order: "snooze rent", "rent forecast treatment", "groceries
/// movement history". Each is offered only for a category that has it ([`category_has`]), and
/// opens with that `categoryId` ([`category_place`]). The row is the place's (its client title),
/// placed under the category's path.
fn category_places(r: &mut Ranker, ix: &BudgetIndex, ctx: &SearchContext, q: &[String]) {
    if q.len() < 2 {
        return;
    }
    let specs: Vec<&registry::Spec> = registry::SPECS.iter().filter(|s| s.on_a_category() && s.listed() && s.offered(ctx.platform, |c| ctx.has(c))).collect();
    if specs.is_empty() {
        return;
    }
    let lang = ctx.language();
    let catalogs = intents::catalogs(lang);
    let own = intents::catalog(lang);
    let mut seen = std::collections::HashSet::new();
    for c in &ix.categories {
        let name = text::units(&c.folded);
        if name.is_empty() || name.len() >= q.len() {
            continue;
        }
        for at in 0..=q.len() - name.len() {
            if q[at..at + name.len()] != name[..] {
                continue;
            }
            let mut rest = intents::strip_fillers(&q[..at], own);
            rest.extend(intents::strip_fillers(&q[at + name.len()..], own));
            if rest.is_empty() {
                continue;
            }
            for spec in &specs {
                // By its name or the start of it, never by words scattered through it.
                let Some((reason, title, _)) = spec_match(ctx, &catalogs, spec, &rest).filter(|(m, ..)| *m != MatchReason::Words) else { continue };
                if !category_has(ix, ctx, spec.id, &c.id) || !seen.insert((spec.id, c.id.clone())) {
                    continue;
                }
                let mut h = hit(format!("destination:{}:{}", spec.id, c.id), HitKind::Destination, reason, &title);
                h.fields = answers::subject_fields(ix, &SubjectRef::Category { category_id: c.id.clone() });
                h.fields.ordinal = None;
                h.destination = Some(category_place(spec.id, &c.id, ctx));
                r.push(GroupKind::GoTo, h, title.chars().count() + c.name.chars().count(), "");
            }
        }
    }
}

/// Whether a category has this place: snoozing a target only where it has one this month (not a
/// card's payment category, whose target editor has no snooze), forecast treatment only for a
/// target the Forecast can recast or a choice saved on it (`forecast_treatment::shape`).
fn category_has(ix: &BudgetIndex, ctx: &SearchContext, key: &str, category_id: &str) -> bool {
    let Some(c) = ix.budget.categories.iter().find(|c| c.id == category_id) else { return false };
    let month = &ctx.calculation.as_of_month;
    match key {
        "budget.snooze" => c.payment_account().is_none() && crate::targets::for_month(c, month).target > 0,
        "budget.forecastTreatment" => crate::forecast_treatment::shape(&crate::targets::for_month(c, month)).is_some() || c.extra.contains_key(crate::forecast_treatment::KEY),
        _ => true,
    }
}

/// A category's place: movement history in the viewed month, snoozing in the current month (a
/// snooze is this month's), forecast treatment on the category's target.
fn category_place(key: &str, category_id: &str, ctx: &SearchContext) -> SearchDestination {
    let category_id = Some(category_id.to_owned());
    to(
        key,
        match key {
            "budget.moves" => DestinationArgs { category_id, month: Some(ctx.calculation.view_month.clone()), ..Default::default() },
            "budget.snooze" => DestinationArgs { category_id, month: Some(ctx.calculation.as_of_month.clone()), ..Default::default() },
            _ => DestinationArgs { category_id, ..Default::default() },
        },
    )
}

fn learn(r: &mut Ranker, l: &LearnIndex, q: &[String], ctx: &SearchContext, intent: Option<IntentKey>) {
    if q.is_empty() {
        return;
    }
    let mut lessons_shown = std::collections::HashSet::new();
    for e in &l.entries {
        let by_title = name_match(&e.folded_title, q);
        let by_text = (by_title.is_none() && text::contains_all(&e.folded_text, q)).then_some(MatchReason::Words);
        let Some(reason) = by_title.or(by_text) else { continue };
        // Define questions want terms; How to wants lessons, tasks and tours.
        if intent == Some(IntentKey::Define) && e.kind != LearnKind::Term && reason == MatchReason::Words {
            continue;
        }
        let kind = match e.kind {
            LearnKind::Lesson => HitKind::Lesson,
            LearnKind::Term => HitKind::Term,
            LearnKind::Tour => HitKind::Tour,
            LearnKind::Form => HitKind::FormTour,
            LearnKind::Task => HitKind::Task,
        };
        if e.kind == LearnKind::Lesson && !lessons_shown.insert(e.id) {
            continue;
        }
        let mut h = hit(format!("{}:{}", e.kind.code(), e.id), kind, reason, e.title);
        h.fields.matched = Some(if by_title.is_some() { MatchedField::Name } else { MatchedField::Text });
        if !e.excerpt.is_empty() {
            h.fields.excerpt = Some(e.excerpt.to_owned());
        }
        h.destination = Some(learn_destination(e.kind, e.id));
        if let Some(lesson) = e.lesson.filter(|_| matches!(e.kind, LearnKind::Term | LearnKind::Task)) {
            h.related.push(rel("lesson", learn_destination(LearnKind::Lesson, lesson)));
        }
        let _ = ctx;
        // Card text ranks below titles of the same tier.
        let len = e.title.chars().count() + if by_title.is_none() { 1000 } else { 0 };
        r.push(GroupKind::Learn, h, len, "");
    }
}

/// Names and notes of the open budget.
fn records(r: &mut Ranker, ix: &BudgetIndex, caches: &Caches, ctx: &SearchContext, q: &[String], wanted: &dyn Fn(GroupKind) -> bool) {
    if q.is_empty() {
        return;
    }
    let month = ctx.calculation.view_month.clone();
    let summary = caches.summary(&ix.budget, &month, &ctx.calculation).ok();
    let available = |id: &str| summary.as_ref().and_then(|s| s.categories.iter().find(|c| c.id == id)).map(|c| c.available);
    let ask = Ask { index: ix, ctx, caches, client: None };
    let loans = answers::loan_accounts(&ask);
    let view = caches.accounts(&ix.budget).ok();
    if wanted(GroupKind::Categories) {
        for c in &ix.categories {
            if let Some(reason) = name_match(&c.folded, q) {
                let s = SubjectRef::Category { category_id: c.id.clone() };
                let mut h = hit(format!("category:{}", c.id), HitKind::Category, reason, &c.name);
                h.fields = answers::subject_fields(ix, &s);
                h.fields.available = available(&c.id);
                h.fields.month = Some(month.clone());
                h.destination = answers::subject_destination(&ask, &s);
                let m = Some(month.clone());
                h.related = vec![
                    Related { role: "spendingThisMonth".into(), destination: None, link: Some(QueryLink { intent: IntentKey::Spending, subject: Some(s.clone()), period: intents::period_for("viewedMonth", &ctx.calculation) }), title: None },
                    rel("howItAddsUp", to("budget.explain", DestinationArgs { category_id: Some(c.id.clone()), month: m.clone(), ..Default::default() })),
                    rel("activity", to("budget.categoryActivity", DestinationArgs { category_id: Some(c.id.clone()), month: m.clone(), ..Default::default() })),
                ];
                if let Some(card) = &c.payment_account {
                    h.related.push(rel("cardPayment", to("accounts.cardPayment", DestinationArgs { account_id: Some(card.clone()), ..Default::default() })));
                } else {
                    h.related.push(rel("target", to("budget.target", DestinationArgs { category_id: Some(c.id.clone()), month: m, ..Default::default() })));
                }
                // Snoozing and forecast treatment, where the category has them: the desktop has
                // them only on a category (registry::NEEDS_ON).
                for (role, key) in [("snooze", "budget.snooze"), ("forecastTreatment", "budget.forecastTreatment")] {
                    if category_has(ix, ctx, key, &c.id) {
                        h.related.push(rel(role, category_place(key, &c.id, ctx)));
                    }
                }
                r.push(GroupKind::Categories, h, c.name.chars().count(), "");
            }
            if let Some(note) = c.note.as_deref().filter(|n| text::contains_all(n, q)) {
                let mut h = hit(format!("note:category:{}", c.id), HitKind::Note, MatchReason::Words, &c.name);
                h.fields.category_id = Some(c.id.clone());
                h.fields.matched = Some(MatchedField::Note);
                if !ctx.privacy.hide_amounts {
                    h.fields.excerpt = Some(note.chars().take(80).collect());
                }
                h.destination = Some(to("budget.categoryNote", DestinationArgs { category_id: Some(c.id.clone()), ..Default::default() }));
                r.push(GroupKind::Categories, h, 1000, "");
            }
        }
        for d in &ix.children {
            if let Some(reason) = name_match(&d.folded, q) {
                let s = SubjectRef::Subcategory { category_id: d.category_id.clone(), subcategory_id: d.id.clone() };
                let mut h = hit(format!("subcategory:{}", d.id), HitKind::Subcategory, reason, &d.name);
                h.fields = answers::subject_fields(ix, &s);
                // A child shows Available in its parent.
                h.fields.available = available(&d.category_id);
                h.fields.labels.insert("availableIn".into(), d.category_id.clone());
                h.fields.month = Some(month.clone());
                h.destination = answers::subject_destination(&ask, &s);
                h.related = vec![Related { role: "spendingThisMonth".into(), destination: None, link: Some(QueryLink { intent: IntentKey::Spending, subject: Some(s), period: intents::period_for("viewedMonth", &ctx.calculation) }), title: None }];
                r.push(GroupKind::Categories, h, d.name.chars().count(), "");
            }
        }
        for g in &ix.groups {
            if let Some(reason) = name_match(&g.folded, q) {
                let s = SubjectRef::Group { group: g.name.clone() };
                let mut h = hit(format!("group:{}", g.name), HitKind::Group, reason, &g.name);
                h.fields.path = vec![g.name.clone()];
                h.destination = answers::subject_destination(&ask, &s);
                r.push(GroupKind::Categories, h, g.name.chars().count(), "");
            }
        }
    }
    for a in &ix.accounts {
        let loan = loans.contains(&a.id);
        let group = if loan { GroupKind::Loans } else { GroupKind::Accounts };
        if !wanted(group) {
            continue;
        }
        if let Some(reason) = name_match(&a.folded, q) {
            let s = if loan { SubjectRef::Loan { account_id: a.id.clone() } } else { SubjectRef::Account { account_id: a.id.clone() } };
            let mut h = hit(format!("{}:{}", if loan { "loan" } else { "account" }, a.id), if loan { HitKind::Loan } else { HitKind::Account }, reason, &a.name);
            h.fields = answers::subject_fields(ix, &s);
            if let Some(v) = view.as_ref().and_then(|v| v.accounts.iter().find(|x| x.id == a.id)) {
                h.fields.amount = Some(v.balance);
                if let Some(section) = serde_json::to_value(v.section).ok().and_then(|v| v.as_str().map(str::to_owned)) {
                    h.fields.labels.insert("section".into(), section);
                }
            }
            h.destination = answers::subject_destination(&ask, &s);
            if a.kind == crate::domain::AccountKind::Credit {
                h.related.push(rel("cardPayment", to("accounts.cardPayment", DestinationArgs { account_id: Some(a.id.clone()), ..Default::default() })));
            }
            if loan {
                h.related.push(rel("scenario", to("loans.scenario", DestinationArgs { account_id: Some(a.id.clone()), ..Default::default() })));
                h.related.push(rel("recordPayment", to("loans.recordPayment", DestinationArgs { account_id: Some(a.id.clone()), ..Default::default() })));
            }
            h.related.push(rel("register", to("accounts.register", DestinationArgs { account_id: Some(a.id.clone()), ..Default::default() })));
            r.push(group, h, a.name.chars().count(), "");
        }
        if let Some(note) = a.note.as_deref().filter(|n| text::contains_all(n, q)) {
            let mut h = hit(format!("note:account:{}", a.id), HitKind::Note, MatchReason::Words, &a.name);
            h.fields.account_id = Some(a.id.clone());
            h.fields.matched = Some(MatchedField::Note);
            if !ctx.privacy.hide_amounts {
                h.fields.excerpt = Some(note.chars().take(80).collect());
            }
            h.destination = Some(to("accounts.note", DestinationArgs { account_id: Some(a.id.clone()), ..Default::default() }));
            r.push(GroupKind::Accounts, h, 1000, "");
        }
    }
    if wanted(GroupKind::Payees) {
        for p in &ix.payees {
            if let Some(reason) = name_match(&p.folded, q) {
                let mut h = hit(format!("payee:{}", p.name), HitKind::Payee, reason, &p.name);
                h.fields.count = Some(p.count);
                h.fields.date = (!p.last_date.is_empty()).then(|| p.last_date.clone());
                h.fields.matched = Some(MatchedField::Payee);
                h.destination = Some(to("payees.history", DestinationArgs { payee: Some(p.name.clone()), ..Default::default() }));
                h.related.push(rel("payeeRules", to("payees.rules", DestinationArgs { payee: Some(p.name.clone()), ..Default::default() })));
                r.push(GroupKind::Payees, h, p.name.chars().count(), "");
            }
        }
    }
    if wanted(GroupKind::Bills) {
        for s in &ix.schedules {
            let category = s.category_id.as_deref().and_then(|c| ix.category(c)).map(|c| c.folded.clone());
            let reason = name_match(&s.folded, q).or_else(|| category.and_then(|c| name_match(&c, q)).map(|_| MatchReason::Words));
            if let Some(reason) = reason {
                let subject = SubjectRef::Schedule { schedule_id: s.id.clone() };
                // One with no payee is named as the register and the Schedules page name it.
                let name = answers::schedule_name(ix, s, ctx);
                let mut h = hit(format!("schedule:{}", s.id), HitKind::Schedule, reason, &name);
                h.fields = answers::subject_fields(ix, &subject);
                h.fields.labels.insert("frequency".into(), s.frequency.clone());
                h.destination = answers::subject_destination(&ask, &subject);
                if let Some(next) = s.next_date.clone().filter(|_| !s.paused) {
                    h.related.push(rel("occurrence", to("schedules.occurrence", DestinationArgs { schedule_id: Some(s.id.clone()), due_date: Some(next), ..Default::default() })));
                }
                // A payee's history only for a schedule that names one.
                if !s.payee.is_empty() {
                    h.related.push(rel("payeeHistory", to("payees.history", DestinationArgs { payee: Some(s.payee.clone()), ..Default::default() })));
                }
                r.push(GroupKind::Bills, h, name.chars().count(), "");
            }
        }
    }
    if wanted(GroupKind::Holdings) {
        for hd in &ix.holdings {
            if let Some(reason) = name_match(&hd.folded, q) {
                let subject = SubjectRef::Holding { account_id: hd.account_id.clone(), symbol: hd.symbol.clone() };
                let mut h = hit(format!("holding:{}:{}", hd.account_id, hd.symbol), HitKind::Holding, reason, &hd.symbol);
                h.fields = answers::subject_fields(ix, &subject);
                h.fields.labels.insert("name".into(), hd.name.clone());
                h.destination = answers::subject_destination(&ask, &subject);
                r.push(GroupKind::Holdings, h, hd.symbol.chars().count(), "");
            }
        }
    }
}

/// Typo corrections, a period chip, a date choice and filter chips, each offered beside the
/// literal results. Corrections and chips come from the free words only: a field
/// (`account:Savings`), a bound, an amount or a quoted phrase stays exactly as typed, and a
/// correction changes one word of `typed` and keeps the rest.
fn suggestions(ctx: &SearchContext, ix: Option<&BudgetIndex>, l: &LearnIndex, typed: &str, units: &[String], found: &[Ranked]) -> Vec<Suggestion> {
    let mut out = vec![];
    let lang = ctx.language();
    if let Some((period, phrase, rest)) = intents::find_period(units, &ctx.calculation, lang) {
        if !rest.is_empty() {
            out.push(Suggestion::Period { period, phrase });
        }
    }
    let date_format = ctx.formatting.date_format.clone().or_else(|| ix.map(|i| i.date_format.clone())).unwrap_or_else(|| "iso".into());
    for u in units {
        if let Some(s) = date_choice(u, &date_format) {
            out.push(s);
        }
    }
    // The free words, where each sits in what was typed, and their runs between the rest.
    let format = ix.map_or_else(NumberFormat::default, |i| number_format(ctx, i));
    let mut free: Vec<(std::ops::Range<usize>, Vec<String>)> = vec![];
    let mut runs: Vec<Vec<String>> = vec![vec![]];
    for w in super::query::typed_words(typed, &format) {
        if w.free {
            let word_units = text::units(&normalize::discovery(&typed[w.range.clone()]));
            runs.last_mut().expect("a run").extend(word_units.iter().cloned());
            free.push((w.range, word_units));
        } else if runs.last().is_some_and(|r| !r.is_empty()) {
            runs.push(vec![]);
        }
    }
    // Typos: only when nothing matched by name, only for longer words, never amounts or ids.
    let strong = found.iter().any(|x| x.hit.reason != MatchReason::Words);
    if !strong {
        let mut names: Vec<&str> = vec![];
        if let Some(ix) = ix {
            names.extend(ix.payees.iter().map(|p| p.name.as_str()));
            names.extend(ix.categories.iter().map(|c| c.name.as_str()));
            names.extend(ix.accounts.iter().map(|a| a.name.as_str()));
        }
        names.extend(l.entries.iter().map(|e| e.title));
        for (range, word_units) in &free {
            let [u] = word_units.as_slice() else { continue };
            let limit = text::typo_limit(u);
            let typed_word = &typed[range.clone()];
            let arabic = typed_word.chars().any(|ch| ('\u{0600}'..='\u{06ff}').contains(&ch));
            if limit == 0 && !arabic { continue }
            // Compare original spelling before folding, so أ and إ never lose an article.
            let bare = arabic.then(|| text::without_article(typed_word));
            let mut best: Option<(usize, &str)> = None;
            for name in &names {
                for word in name.split_whitespace() {
                    let w = normalize::discovery(word);
                    if w != *u && bare.as_ref().is_some_and(|b| *b == text::without_article(word)) {
                        best = Some((0, word));
                        break;
                    }
                    if limit == 0 || w.chars().count() < 5 {
                        continue;
                    }
                    let d = text::distance(u, &w, limit);
                    if d > 0 && d <= limit && best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, word));
                    }
                }
            }
            if let Some((_, word)) = best {
                let text = format!("{}{word}{}", &typed[..range.start], &typed[range.end..]);
                out.push(Suggestion::Correction { text, replaces: u.clone() });
            }
        }
    }
    // Filter chips for exact names inside a longer query ("Groceries Checking"), within a run of
    // free words.
    if let Some(ix) = ix.filter(|_| units.len() >= 2) {
        for run in &runs {
            for from in 0..run.len() {
                for to in from + 1..=run.len() {
                    if to - from == units.len() {
                        continue;
                    }
                    let span = &run[from..to];
                    let phrase = text::join(span);
                    for c in ix.categories.iter().filter(|c| text::units(&c.folded) == span) {
                        out.push(Suggestion::Filter { chip: FilterChip::Category { category_id: c.id.clone(), subcategory_id: None, plain: false }, phrase: phrase.clone() });
                    }
                    for a in ix.accounts.iter().filter(|a| text::units(&a.folded) == span) {
                        out.push(Suggestion::Filter { chip: FilterChip::Account { account_id: a.id.clone() }, phrase: phrase.clone() });
                    }
                }
            }
        }
    }
    out
}

/// `03/04` read in the budget's date format: day and month never swapped, the year never
/// assumed.
fn date_choice(word: &str, format: &str) -> Option<Suggestion> {
    let parts: Vec<&str> = word.split(['/', '-', '.']).collect();
    if !(2..=3).contains(&parts.len()) || parts.iter().any(|p| p.is_empty() || p.len() > 4 || !p.chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    let n: Vec<u32> = parts.iter().map(|p| p.parse().unwrap_or(0)).collect();
    let (day, month, year) = match (format, n.len()) {
        ("iso", 3) if parts[0].len() == 4 => (n[2], n[1], Some(n[0] as i32)),
        ("iso", 2) | ("mdy", 2) => (n[1], n[0], None),
        ("mdy", 3) => (n[1], n[0], Some(n[2] as i32)),
        ("dmy" | "dmmmy", 2) => (n[0], n[1], None),
        ("dmy" | "dmmmy", 3) => (n[0], n[1], Some(n[2] as i32)),
        _ => return None,
    };
    if !(1..=12).contains(&month) || year.is_some_and(|y| !(1900..=2200).contains(&y)) {
        return None;
    }
    // The day as the month has it: 31/02 is no day, and 29/02 only in a leap year (any year, when
    // none was typed).
    if !(1..=crate::calendar::days_in_month(year.unwrap_or(2000), month)).contains(&day) {
        return None;
    }
    Some(Suggestion::Date { day, month, year, phrase: word.to_owned(), date_format: format.to_owned() })
}

fn fingerprint(req: &SearchRequest) -> String {
    use sha2::{Digest, Sha256};
    let text = serde_json::to_string(&(&req.text, &req.filters, &req.link, req.scope)).unwrap_or_default();
    Sha256::digest(text.as_bytes()).iter().take(6).map(|b| format!("{b:02x}")).collect()
}

fn cursor(b: &Binding, req: &SearchRequest, group: GroupKind, offset: usize) -> String {
    let g = serde_json::to_value(group).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
    format!("{}.{}.{}.{}.{offset}", b.session, b.context_key, fingerprint(req), g)
}

/// A cursor holds only with the same session, context and query.
fn cursor_offset(c: &str, b: &Binding, req: &SearchRequest) -> Result<(Option<GroupKind>, usize), String> {
    let parts: Vec<&str> = c.rsplitn(5, '.').collect();
    let stale = || format!("{} cursor", errors::STALE_REQUEST);
    if parts.len() != 5 {
        return Err(stale());
    }
    let (offset, group, print, context, session) = (parts[0], parts[1], parts[2], parts[3], parts[4]);
    let group: GroupKind = serde_json::from_value(serde_json::Value::String(group.to_owned())).map_err(|_| stale())?;
    let matches = req.group.map_or_else(|| req.scope != Scope::All && group.scope() == req.scope, |g| g == group);
    if session != b.session || context != b.context_key || print != fingerprint(req) || !matches {
        return Err(stale());
    }
    offset.parse::<usize>().ok().filter(|n| *n > 0 && n.checked_add(MAX_PAGE_SIZE as usize + 1).is_some())
        .map(|n| (Some(group), n)).ok_or_else(stale)
}
