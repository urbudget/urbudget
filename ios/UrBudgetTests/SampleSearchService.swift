import Foundation
@testable import UrBudget

/// A stand-in for the engine's search, for tests only: the app always searches through the
/// engine (`EngineSearchService`). It follows contract version 2 exactly — sessions,
/// request numbers, context keys, language epochs, groups of three, an answer, choices and
/// Related — over a budget handed to it, with plain substring matching, so the session's
/// binding, staleness and failure handling can be driven by hand. It is not the engine: no
/// phrase catalog, ranking or attention reads, and nothing it gives is evidence for an S-check.
final class SampleSearchService: SearchService, @unchecked Sendable {
    private let lock = NSLock()
    private var sessions: [String: SearchContextWire] = [:]
    private var budget: JSON?
    private var counter = 0
    /// Every request seen, for tests.
    private(set) var requests: [SearchRequestWire] = []
    /// Makes the next query fail with this error text (tests).
    var failNext: String?
    var failNextOpen: String?
    /// The client sources each open carried, and each `search_sources` sent, for tests.
    private(set) var opens: [SearchClientSources?] = []
    private(set) var sent: [SearchClientSources] = []
    /// Bumped by each `search_sources`, so the context key changes as the engine's would.
    private var sourcesEpoch = 0

    init(budget: JSON? = nil) { self.budget = budget }

    /// The budget searched (the host hands over the open one).
    func use(_ budget: JSON?) { lock.withLock { self.budget = budget } }

    static func key(_ context: SearchContextWire) -> String {
        let parts = [context.budget?.id ?? "-", context.budget?.token ?? "-", context.language, context.privacy.hideAmounts ? "h" : "v",
                     context.calculation.viewMonth, context.calculation.asOfDate, context.access.rawValue]
        return parts.joined(separator: "|")
    }

    private func key(_ context: SearchContextWire) -> String { Self.key(context) + "|s\(sourcesEpoch)" }

    func open(context: SearchContextWire, sources: SearchClientSources?, expectedToken: String?) throws -> SearchOpened {
        try lock.withLock {
            if let error = failNextOpen { failNextOpen = nil; throw AppError(error) }
            if let expectedToken, let token = context.budget?.token, token != expectedToken { throw AppError("token", code: "SEARCH_STALE_CONTEXT") }
            counter += 1
            let session = "s\(counter)"
            sessions[session] = context
            opens.append(sources)
            return SearchOpened(session: session, contextKey: key(context), languageEpoch: 1, budget: context.access.privateRows ? .complete : .unavailable)
        }
    }

    func refresh(session: String, context: SearchContextWire, expectedToken: String?) throws -> SearchOpened {
        try lock.withLock {
            guard let old = sessions[session] else { throw AppError("\(session)", code: "SEARCH_NO_SESSION") }
            sessions[session] = context
            return SearchOpened(session: session, contextKey: key(context), languageEpoch: old.language == context.language ? 1 : 2,
                                budget: context.access.privateRows ? .complete : .unavailable)
        }
    }

    func sources(session: String, sources: SearchClientSources) throws -> String {
        try lock.withLock {
            guard let context = sessions[session] else { throw AppError("\(session)", code: "SEARCH_NO_SESSION") }
            sent.append(sources)
            sourcesEpoch += 1
            return key(context)
        }
    }

    func resolve(session: String, context: SearchContextWire, destination: SearchDestinationWire) throws -> SearchResolved {
        try lock.withLock {
            guard sessions[session] != nil else { throw AppError("\(session)", code: "SEARCH_NO_SESSION") }
            var valid = true
            if let id = destination.args.transactionId {
                valid = budget?.rows("transactions").contains { $0.text("id") == id } ?? false
            }
            return SearchResolved(valid: valid, destination: destination, reason: valid ? nil : "missing")
        }
    }

    func close(session: String) throws { lock.withLock { _ = sessions.removeValue(forKey: session) } }

    func query(context: SearchContextWire, request: SearchRequestWire) throws -> SearchPageWire {
        let (stored, held, failure, contextKey) = lock.withLock { () -> (SearchContextWire?, JSON?, String?, String) in
            requests.append(request)
            let failure = failNext
            failNext = nil
            return (sessions[request.session], self.budget, failure, key(context))
        }
        if let failure { throw AppError(failure) }
        guard let stored else { throw AppError("\(request.session)", code: "SEARCH_NO_SESSION") }
        guard Self.key(stored) == Self.key(context) else { throw AppError("context", code: "SEARCH_STALE_CONTEXT") }
        let epoch = 1
        var page = SearchPageWire(contract: SearchContract.version, session: request.session, request: request.request,
                                  contextKey: contextKey, languageEpoch: epoch, groups: [],
                                  sources: [SearchSourceStatus(source: .budget, state: context.access.privateRows ? .complete : .unavailable)])
        let words = Self.fold(request.text.trimmingCharacters(in: .whitespaces))
        guard !words.isEmpty || request.link != nil else { return page }
        let privateRows = context.access.privateRows && held != nil
        let budget = held ?? JSON.object([:])
        let month = context.calculation.viewMonth

        var groups: [SearchGroup] = []
        func add(_ kind: SearchGroupKind, _ hits: [SearchHit], seeAll: SearchDestinationWire? = nil) {
            guard !hits.isEmpty, request.scope == .all || request.scope == kind.scope else { return }
            let limit = request.group == kind ? 50 : (request.scope == .all ? SearchContract.allGroupRows : 50)
            groups.append(SearchGroup(kind: kind, hits: Array(hits.prefix(limit)), total: hits.count, more: hits.count > limit,
                                      state: .complete, seeAll: seeAll))
        }

        var best: SearchHit?
        if privateRows {
            let categories = budget.rows("categories")
            let transactions = budget.rows("transactions")
            // A spending question: "groceries spending", "spent on groceries".
            let asksSpending = words.contains("spen")
            let stripped = words.replacingOccurrences(of: "spending", with: "").replacingOccurrences(of: "spent on", with: "")
                .replacingOccurrences(of: "spent", with: "").trimmingCharacters(in: .whitespaces)
            let matchedCategories = categories.filter { !stripped.isEmpty && Self.fold($0.text("name")).contains(stripped) }
            if asksSpending, let category = matchedCategories.first {
                let id = category.text("id")
                var spent: Int64 = 0
                var found: Set<String> = []
                for t in transactions where t.text("date").hasPrefix(month) {
                    for line in t.rows("splits") where line.text("categoryId") == id && line.long("amount") < 0 {
                        spent -= line.long("amount")
                        found.insert(t.text("id"))
                    }
                }
                let ids = found.sorted()
                let period = SearchPeriod(from: month + "-01", to: Self.lastDay(month), rule: "thisMonth", wholeMonths: true)
                let answer = SearchAnswer(intent: .spending, subject: SearchSubject(kind: "category", categoryId: id), period: period,
                                          asOf: context.calculation.asOfDate,
                                          figures: [SearchFigure(role: "spent", amount: spent), SearchFigure(role: "count", count: ids.count)],
                                          summary: "spentAcross", transactions: ids)
                var args = SearchDestinationArgs()
                args.transactionIds = ids
                best = SearchHit(key: "answer:spending:\(id)", kind: .answer, reason: .intent, title: category.text("name"), answer: answer,
                                 destination: SearchDestinationWire(key: "transactions.query", args: args),
                                 related: [SearchRelated(role: "howItAddsUp", destination: SearchDestinationWire(key: "budget.explain",
                                           args: SearchDestinationArgs(categoryId: id, month: month)))])
                page.interpretation = SearchInterpretation(intent: .spending, subject: answer.subject, period: period)
            }

            // Payees: one row per spelling.
            var payees: [String: Int] = [:]
            for t in transactions where Self.fold(t.text("payee")).contains(words) { payees[t.text("payee"), default: 0] += 1 }
            let payeeHits = payees.keys.sorted().map { name in
                SearchHit(key: "payee:\(name)", kind: SearchHitKind(rawValue: "payee") ?? .unknown, reason: Self.fold(name).hasPrefix(words) ? .prefix : .words,
                          title: name, fields: SearchHitFields(count: payees[name]),
                          destination: SearchDestinationWire(key: "payees.history", args: SearchDestinationArgs(payee: name)),
                          related: [SearchRelated(role: "spendingThisMonth",
                                                  link: SearchQueryLink(intent: .spending, subject: SearchSubject(kind: "payee", payee: name))),
                                    SearchRelated(role: "payeeRules", destination: SearchDestinationWire(key: "payees.rules"))])
            }
            if best == nil, payeeHits.count > 1 {
                best = SearchHit(key: "choices:payee:\(words)", kind: SearchHitKind(rawValue: "choices") ?? .unknown, reason: .prefix,
                                 title: request.text, choices: payeeHits)
            }
            add(.payees, payeeHits)

            // Transactions: payee, memo and line memos; a memo match says so.
            var txHits: [SearchHit] = []
            for t in transactions.sorted(by: { $0.text("date") > $1.text("date") }) {
                let lineMemos = t.rows("splits").map { $0.text("memo") + " " + $0["transferSource"].text("memo") }
                let memoHit = Self.fold(t.text("memo")).contains(words) || lineMemos.contains { Self.fold($0).contains(words) }
                let payeeHit = Self.fold(t.text("payee")).contains(words)
                guard memoHit || payeeHit else { continue }
                var fields = SearchHitFields(date: t.text("date"), accountId: t.text("accountId"), amount: t.long("amount"),
                                             matched: payeeHit ? .payee : .memo)
                if !payeeHit && !context.privacy.hideAmounts { fields.excerpt = t.text("memo").isEmpty ? lineMemos.first : t.text("memo") }
                txHits.append(SearchHit(key: "transaction:\(t.text("id"))", kind: SearchHitKind(rawValue: "transaction") ?? .unknown,
                                        reason: .words, title: t.text("payee"), fields: fields,
                                        destination: SearchDestinationWire(key: "transactions.focus",
                                                                           args: SearchDestinationArgs(accountId: t.text("accountId"), transactionId: t.text("id")))))
            }
            var seeAll = SearchDestinationArgs()
            seeAll.transactionIds = txHits.compactMap { $0.destination?.args.transactionId }
            add(.transactions, txHits, seeAll: SearchDestinationWire(key: "transactions.query", args: seeAll))

            add(.categories, categories.filter { Self.fold($0.text("name")).contains(stripped.isEmpty ? words : stripped) }.map { c in
                SearchHit(key: "category:\(c.text("id"))", kind: SearchHitKind(rawValue: "category") ?? .unknown, reason: .words, title: c.text("name"),
                          fields: SearchHitFields(categoryId: c.text("id"), path: [c.text("group"), c.text("name")].filter { !$0.isEmpty }),
                          destination: SearchDestinationWire(key: "budget.category", args: SearchDestinationArgs(categoryId: c.text("id"), month: month)),
                          related: [SearchRelated(role: "activity", destination: SearchDestinationWire(key: "budget.categoryActivity",
                                                  args: SearchDestinationArgs(categoryId: c.text("id"), from: month + "-01", to: Self.lastDay(month)))),
                                    SearchRelated(role: "spendingThisMonth", link: SearchQueryLink(intent: .spending,
                                                  subject: SearchSubject(kind: "category", categoryId: c.text("id"))))])
            })
            add(.accounts, budget.rows("accounts").filter { Self.fold($0.text("name")).contains(words) }.map { a in
                SearchHit(key: "account:\(a.text("id"))", kind: SearchHitKind(rawValue: "account") ?? .unknown, reason: .words, title: a.text("name"),
                          fields: SearchHitFields(accountId: a.text("id")),
                          destination: SearchDestinationWire(key: "accounts.register", args: SearchDestinationArgs(accountId: a.text("id"))))
            })
        }

        // Go to: this app's handler titles.
        let goTo = context.handlers.filter { ($0.title.map(Self.fold) ?? "").contains(words) }.prefix(20).map { info in
            SearchHit(key: "goTo:\(info.key)", kind: SearchHitKind(rawValue: "page") ?? .unknown, reason: .words, title: info.title ?? info.key,
                      destination: SearchDestinationWire(key: info.key))
        }.filter { hit in
            // Records need ids from a row: never offered as a bare place.
            !["budget.category", "budget.categoryActivity", "budget.explain", "budget.target", "accounts.register", "transactions.focus",
              "transactions.query", "payees.history", "schedules.template", "schedules.occurrence", "loans.details", "investments.holding",
              "transactions.savedView", "learn.item"].contains(hit.destination?.key ?? "")
        }
        add(.goTo, Array(goTo))

        page.groups = groups
        page.best = best ?? groups.first?.hits.first
        if best == nil, let first = page.best, let index = page.groups.firstIndex(where: { $0.hits.first?.key == first.key }) {
            // The top row is shown once: as the best match.
            page.groups[index].hits.removeFirst()
            if page.groups[index].hits.isEmpty && !page.groups[index].more { page.groups.remove(at: index) }
        }
        return page
    }

    static func fold(_ text: String) -> String {
        text.folding(options: [.caseInsensitive, .diacriticInsensitive, .widthInsensitive], locale: nil)
    }

    static func lastDay(_ month: String) -> String {
        guard let first = Dates.day(month + "-01"),
              let range = Calendar(identifier: .gregorian).range(of: .day, in: .month, for: first) else { return month + "-28" }
        return month + String(format: "-%02d", range.count)
    }
}
