import Foundation

/// The words search shows, from this app's catalog (Request 57). The engine sends ids, roles and
/// raw figures; the sentences, group names and masking are the client's, so an answer is never
/// shown in another language or with an amount the setting hides. Counts are interpolated so the
/// catalog can give them plural variants (marked in the inventory).
enum SearchWords {
    /// A sentence as shown (amounts masked while hidden) and as VoiceOver reads it.
    struct Sentence: Equatable {
        var shown: String
        var spoken: String
    }

    // MARK: Answers

    /// The sentence ids this app words (`Answer.summary`); any other shows its subject and period.
    static let sentences: Set<String> = ["spentAcross", "availableIn", "availableInParent", "howItAddsUp", "balanceOf", "payeeChoice", "refunds",
                                         "cardPayment", "billsDue", "shortBills", "noShortBills", "shortBillsUnknown", "linkedEntry", "noLinkedEntry",
                                         "loanPayoff", "planlessLoan", "loanOwed", "extraPayment", "holdingValue", "attention", "nothingNeedsAttention"]

    /// An answer's sentence from its sentence id (`Answer.summary`) and figures.
    static func answer(_ answer: SearchAnswer, currency: String, budget: JSON?, masked: Bool) -> Sentence {
        func figure(_ role: String) -> SearchFigure? { answer.figures.first { $0.role == role } }
        func amount(_ role: String) -> (shown: String, spoken: String) {
            let cents = figure(role)?.amount ?? 0
            return masked ? (AmountPrivacy.mask, String(localized: "Amount hidden")) : (exactMoney(cents, currency), exactMoney(cents, currency))
        }
        func count(_ role: String) -> Int { figure(role)?.count ?? 0 }
        let subject = answer.subject.map { name(of: $0, budget: budget) } ?? ""
        let period = answer.period.map(Self.period) ?? ""

        func both(_ make: (String) -> String, _ value: (shown: String, spoken: String)) -> Sentence {
            Sentence(shown: make(value.shown), spoken: make(value.spoken))
        }

        switch answer.summary {
        case "spentAcross":
            let n = count("count")
            return both({ String(localized: "\($0) spent across \(n) transactions", locale: .app, comment: "Search answer: an amount and a count of transactions.") }, amount("spent"))
        case "availableIn", "availableInParent":
            return both({ String(localized: "\($0) available in \(subject)", comment: "Search answer: what's available in a category.") }, amount("available"))
        case "balanceOf":
            return both({ String(localized: "\(subject): \($0)", comment: "Search answer: an account's balance.") }, amount("balance"))
        case "howItAddsUp":
            let carried = amount("carried"), assigned = amount("assigned"), activity = amount("activity"), available = amount("available")
            return Sentence(shown: String(localized: "\(carried.shown) carried, \(assigned.shown) assigned, \(activity.shown) activity: \(available.shown) available",
                                          comment: "Search answer: how a category's available money adds up this month."),
                            spoken: String(localized: "\(carried.spoken) carried, \(assigned.spoken) assigned, \(activity.spoken) activity: \(available.spoken) available",
                                           comment: "Search answer: how a category's available money adds up this month."))
        case "cardPayment":
            let held = amount("available"), owed = amount("owed"), short = amount("short")
            return Sentence(shown: String(localized: "\(held.shown) set aside for \(owed.shown) owed, \(short.shown) short",
                                          comment: "Search answer: a card's payment: what's set aside, what's owed, and what's missing."),
                            spoken: String(localized: "\(held.spoken) set aside for \(owed.spoken) owed, \(short.spoken) short",
                                           comment: "Search answer: a card's payment: what's set aside, what's owed, and what's missing."))
        case "extraPayment":
            return both({ String(localized: "\(subject): \($0) left to pay", comment: "Search answer: a loan's balance, before an extra payment.") }, amount("balance"))
        case "payeeChoice":
            let names = answer.figures.compactMap { $0.subject }.filter { $0.kind != "payee" }.map { name(of: $0, budget: budget) }
            let list = AppLanguage.list(names)
            let line: String
            switch figure("source")?.detail ?? answer.figures.first(where: { $0.detail != nil })?.detail {
            case "savedDefault": line = String(localized: "\(subject) gets \(list) (its saved default).")
            case "history": line = String(localized: "\(subject)'s receipts were saved in \(list).")
            default: line = String(localized: "\(subject) has no category yet.")
            }
            return Sentence(shown: line, spoken: line)
        case "refunds":
            let n = answer.figures.filter { $0.amount != nil }.count
            let line = String(localized: "\(n) refunds in \(period)", locale: .app, comment: "Search answer: a count of refunds in a period.")
            return Sentence(shown: line, spoken: line)
        case "billsDue":
            let n = count("count")
            let line = String(localized: "\(n) bills due \(period)", locale: .app, comment: "Search answer: bills due in a period.")
            return Sentence(shown: line, spoken: line)
        case "shortBills":
            let n = count("count")
            let line = String(localized: "\(n) bills are short", locale: .app, comment: "Search answer: bills not yet covered.")
            return Sentence(shown: line, spoken: line)
        case "noShortBills":
            let line = String(localized: "No short bills \(period)")
            return Sentence(shown: line, spoken: line)
        case "shortBillsUnknown":
            // Not every bill could be checked: never an all-clear.
            let line = String(localized: "Some bills \(period) couldn't be checked", comment: "Search answer: the short-bills read was incomplete.")
            return Sentence(shown: line, spoken: line)
        case "linkedEntry":
            let day = figure("date")?.date.map(Dates.shortDay) ?? ""
            let line = String(localized: "\(subject) on \(day): linked entry")
            return Sentence(shown: line, spoken: line)
        case "noLinkedEntry":
            let line = String(localized: "No linked entry found")
            return Sentence(shown: line, spoken: line)
        case "loanPayoff":
            let month = figure("date")?.date.map { Dates.monthLabel(String($0.prefix(7))) } ?? ""
            let n = count("count")
            let line = String(localized: "Paid off in \(month), \(n) payments", locale: .app, comment: "Search answer: when a loan is paid off.")
            return Sentence(shown: line, spoken: line)
        case "planlessLoan":
            let line = String(localized: "No payoff plan: monthly requirement unavailable")
            return Sentence(shown: line, spoken: line)
        case "loanOwed":
            let required = amount("required"), arrears = amount("arrears"), extra = amount("extra")
            return Sentence(shown: String(localized: "\(required.shown) due this month, \(arrears.shown) overdue, \(extra.shown) optional extra"),
                            spoken: String(localized: "\(required.spoken) due this month, \(arrears.spoken) overdue, \(extra.spoken) optional extra"))
        case "holdingValue":
            let day = figure("date")?.date.map(Dates.shortDay) ?? ""
            return both({ String(localized: "\(subject): \($0) on \(day)", comment: "Search answer: a holding's value on its valuation day.") }, amount("value"))
        case "attention":
            let parts = answer.figures.map { figure -> String in
                guard let n = figure.count else { return attentionKind(figure.role) }
                return attentionCount(figure.role, n)
            }
            let line = parts.isEmpty ? String(localized: "Nothing needs attention") : parts.joined(separator: " · ")
            return Sentence(shown: line, spoken: line)
        case "nothingNeedsAttention":
            // The engine says so only from a complete read.
            let line = String(localized: "Nothing needs attention")
            return Sentence(shown: line, spoken: line)
        default:
            // A sentence this build doesn't know: the subject and period, never an English sentence from the engine.
            let line = [subject, period].filter { !$0.isEmpty }.joined(separator: " · ")
            return Sentence(shown: line, spoken: line)
        }
    }

    /// The link under an answer to the records behind it.
    static func evidence(_ answer: SearchAnswer) -> String {
        switch answer.summary {
        case "spentAcross", "refunds": return String(localized: "See these transactions")
        case "availableIn", "availableInParent": return String(localized: "How it adds up")
        case "billsDue", "shortBills", "noShortBills": return String(localized: "See the bills")
        case "loanPayoff", "planlessLoan", "loanOwed", "extraPayment": return String(localized: "Open the loan")
        case "howItAddsUp": return String(localized: "How it adds up")
        case "shortBillsUnknown": return String(localized: "See the bills")
        case "attention", "nothingNeedsAttention": return String(localized: "What needs attention")
        default: return String(localized: "Open")
        }
    }

    /// One part of the attention answer: a count and what it counts, each its own sentence so
    /// the words agree with the number ("1 needs a category", "2 need a category").
    static func attentionCount(_ role: String, _ n: Int) -> String {
        switch role {
        case "overspent": return String(localized: "\(n) overspent", locale: .app, comment: "Search answer, attention: how many categories are overspent.")
        case "underfunded": return String(localized: "\(n) underfunded", locale: .app, comment: "Search answer, attention: how many categories are underfunded.")
        case "overdueBills": return String(localized: "\(n) overdue bills", locale: .app, comment: "Search answer, attention: how many bills are overdue.")
        case "loanRepairs": return String(localized: "\(n) loans to review", locale: .app, comment: "Search answer, attention: how many loans need a look.")
        case "fundingReview": return String(localized: "\(n) bills to fund", locale: .app, comment: "Search answer, attention: how many bills still need money.")
        case "incompleteForecast": return String(localized: "\(n) forecast gaps", locale: .app, comment: "Search answer, attention: how many gaps the forecast shows.")
        case "needsCategory": return String(localized: "\(n) need a category", locale: .app, comment: "Search answer, attention: how many transactions need a category.")
        case "unapproved": return String(localized: "\(n) need approval", locale: .app, comment: "Search answer, attention: how many transactions need approval.")
        case "flagged": return String(localized: "\(n) flagged", locale: .app, comment: "Search answer, attention: how many transactions are flagged.")
        case "savedViewRepair": return String(localized: "\(n) saved views to repair", locale: .app, comment: "Search answer, attention: how many saved views need repair.")
        case "syncReview": return String(localized: "\(n) syncs to review", locale: .app, comment: "Search answer, attention: how many synced changes wait for review.")
        default: return String(localized: "\(n) to review", locale: .app, comment: "Search answer, attention: how many other things need a look.")
        }
    }

    /// What an attention group is, where it has no count.
    static func attentionKind(_ role: String) -> String {
        switch role {
        case "overspent": return String(localized: "overspent")
        case "underfunded": return String(localized: "underfunded")
        case "overdueBills": return String(localized: "overdue bills")
        case "loanRepairs": return String(localized: "loans to review")
        case "fundingReview": return String(localized: "bills to fund")
        case "incompleteForecast": return String(localized: "forecast gaps")
        case "needsCategory": return String(localized: "need a category")
        case "unapproved": return String(localized: "need approval")
        case "flagged": return String(localized: "flagged")
        case "savedViewRepair": return String(localized: "saved views to repair")
        case "syncReview": return String(localized: "syncs to review")
        default: return String(localized: "to review")
        }
    }


    // MARK: Periods, chips, suggestions

    /// A period's two endpoints, always both: "1 Dec 2026 – 31 Dec 2026".
    static func period(_ period: SearchPeriod) -> String {
        let from = Dates.shortDay(period.from), to = Dates.shortDay(period.to)
        return from == to ? from : String(localized: "\(from) – \(to)", comment: "A period from its first to its last day.")
    }

    static func chip(_ chip: SearchChip, budget: JSON?) -> String {
        switch chip {
        case .dateRange(let from, let to): return period(SearchPeriod(from: from, to: to, rule: ""))
        case .account(let id): return name(of: SearchSubject(kind: "account", accountId: id), budget: budget)
        case .category(let id, let child, _): return name(of: SearchSubject(kind: "category", categoryId: id, subcategoryId: child), budget: budget)
        case .payeeIs(let payee): return payee
        case .inflow: return String(localized: "Money in")
        case .outflow: return String(localized: "Money out")
        case .split: return String(localized: "Split transactions")
        case .transfer: return String(localized: "Transfers")
        case .needsCategory: return String(localized: "Needs a category")
        case .unapproved: return String(localized: "Needs approval")
        case .flagged: return String(localized: "Flagged")
        case .other: return String(localized: "Filter")
        }
    }

    /// A suggestion's words; nil for one with nothing to say (a filter on an account or category
    /// the budget doesn't name, which would read just "Only").
    static func suggestion(_ suggestion: SearchSuggestion, monthFirst: Bool, budget: JSON?) -> String? {
        switch suggestion {
        case .correction(let text, _): return String(localized: "Search for \(text)", comment: "A suggested spelling.")
        case .period(let period, _): return String(localized: "Only \(Self.period(period))", comment: "A suggested period filter.")
        case .filter(let chip, _):
            let name = Self.chip(chip, budget: budget)
            guard !name.isEmpty else { return nil }
            return String(localized: "Only \(name)", comment: "A suggested filter.")
        case .date(let day, let month, let year, _, _):
            guard let year else { return nil }
            let iso = String(format: "%04d-%02d-%02d", year, month, day)
            return String(localized: "On \(Dates.dayLabel(iso, monthFirst: monthFirst))", comment: "A suggested day.")
        case .other: return nil
        }
    }

    /// What was understood, with the period's endpoints.
    static func interpretation(_ interpretation: SearchInterpretation, budget: JSON?) -> String {
        var parts: [String] = []
        if let subject = interpretation.subject { parts.append(name(of: subject, budget: budget)) }
        if let period = interpretation.period { parts.append(Self.period(period)) }
        guard !parts.isEmpty else { return "" }
        return String(localized: "Showing \(parts.joined(separator: " · "))", comment: "What search understood the words to be.")
    }

    // MARK: Rows

    static func group(_ kind: SearchGroupKind) -> String {
        switch kind {
        case .payees: return String(localized: "Payees")
        case .transactions: return String(localized: "Transactions")
        case .savedViews: return String(localized: "Saved views")
        case .categories: return String(localized: "Categories")
        case .accounts: return String(localized: "Accounts")
        // As More and Go to name them.
        case .bills: return String(localized: "Scheduled")
        case .loans: return String(localized: "Loans")
        case .holdings: return String(localized: "Holdings")
        case .attention: return String(localized: "Needs attention")
        case .goTo: return String(localized: "search.scope.goTo", defaultValue: "Go to", comment: "Search scope: reports, settings and actions.")
        case .learn: return String(localized: "Learn")
        case .unknown: return String(localized: "Other")
        }
    }

    static func related(_ role: String) -> String { roleWords(role) ?? String(localized: "Open") }

    private static func roleWords(_ role: String) -> String? {
        switch role {
        case "spendingThisMonth": return String(localized: "Spending this month")
        case "howItAddsUp", "explainCategory": return String(localized: "How it adds up")
        case "activity": return String(localized: "Activity")
        case "target": return String(localized: "Target")
        case "definition": return String(localized: "What it means")
        case "lesson": return String(localized: "Lesson")
        case "payeeHistory": return String(localized: "Payee history")
        case "payeeRules": return String(localized: "Payee rules")
        case "cardPayment": return String(localized: "Card payment")
        case "scenario": return String(localized: "Try a one-off payment")
        case "recordPayment": return String(localized: "Record a loan payment")
        case "setUpPlan": return String(localized: "Set up a payoff plan")
        case "schedule": return String(localized: "Scheduled transaction")
        case "register": return String(localized: "Register")
        case "reimbursedBy": return String(localized: "Reimbursed by")
        case "reimburses": return String(localized: "Reimburses")
        case "available": return String(localized: "Available")
        case "answer": return String(localized: "Answer for this one")
        case "shortBills": return String(localized: "Short bills")
        default: return nil
        }
    }

    /// A Related link's words: its role's, or for a role without words of its own (an attention
    /// group, money moves, paying a card) the title this app gives its destination.
    static func related(_ related: SearchRelated) -> String {
        if let title = related.title { return title }
        if let words = roleWords(related.role) { return words }
        return related.destination.flatMap { SearchRoutes.handler($0.key)?.title } ?? String(localized: "Open")
    }

    static func kind(_ kind: SearchHitKind) -> String {
        switch kind.rawValue {
        case "transaction": return String(localized: "Transaction")
        case "payee": return String(localized: "Payee")
        case "savedView": return String(localized: "Saved view")
        case "category": return String(localized: "Category")
        case "subcategory": return String(localized: "Subcategory")
        case "group": return String(localized: "Group")
        case "account": return String(localized: "Account")
        case "schedule": return String(localized: "Scheduled transaction")
        case "loan": return String(localized: "Loan")
        case "holding": return String(localized: "Holding")
        case "answer": return String(localized: "Answer")
        default: return String(localized: "Open")
        }
    }

    static func symbol(_ kind: SearchHitKind) -> String {
        switch kind.rawValue {
        case "transaction": return "list.bullet.rectangle"
        case "payee": return "person.crop.circle"
        case "savedView": return "line.3.horizontal.decrease.circle"
        case "category", "subcategory", "group": return "folder"
        case "account": return "building.columns"
        case "schedule": return "calendar.badge.clock"
        case "loan": return "house"
        case "holding": return "chart.line.uptrend.xyaxis"
        case "attention": return "exclamationmark.circle"
        case "lesson", "term", "tour", "form", "task": return "graduationcap"
        default: return "arrow.forward.circle"
        }
    }

    /// A row's detail: date, account, the category path, and what matched. While amounts are
    /// hidden a memo never shows: the row says only "Matched memo".
    static func detail(_ hit: SearchHit, budget: JSON?, hidden: Bool) -> String {
        var parts: [String] = []
        if let date = hit.fields.date { parts.append(Dates.shortDay(date)) }
        if let account = hit.fields.accountId { parts.append(name(of: SearchSubject(kind: "account", accountId: account), budget: budget)) }
        // Where it sits, without its own name, which is the row's title. A place under a category
        // ("Snooze a target" for Rent) is under the whole of the category's path. As on desktop.
        let path = hit.kind.rawValue == "destination" && hit.fields.categoryId != nil ? hit.fields.path : Array(hit.fields.path.dropLast())
        if !path.isEmpty { parts.append(path.joined(separator: " › ")) }
        if hit.fields.matched == .memo {
            if hidden || hit.fields.excerpt == nil { parts.append(String(localized: "Matched memo")) }
            else if let excerpt = hit.fields.excerpt { parts.append(excerpt) }
        } else if let excerpt = hit.fields.excerpt, !hidden {
            parts.append(excerpt)
        }
        if let n = hit.fields.count, hit.fields.date == nil { parts.append(String(localized: "\(n) transactions", locale: .app)) }
        if hit.fields.inactive { parts.append(String(localized: "Inactive")) }
        return parts.joined(separator: " · ")
    }

    /// A subject's name read from the open budget by id, never a label from the engine.
    static func name(of subject: SearchSubject, budget: JSON?) -> String {
        switch subject.kind {
        case "account":
            return budget?.rows("accounts").first { $0.text("id") == subject.accountId }?.text("name") ?? ""
        case "category", "subcategory":
            guard let category = budget?.rows("categories").first(where: { $0.text("id") == subject.categoryId }) else { return "" }
            // The engine sends the resolved child (Request 57, S08); the budget keeps children apart from their parent.
            if let child = subject.subcategoryId,
               let sub = budget?.rows("subcategories").first(where: { $0.text("id") == child && $0.text("categoryId") == subject.categoryId }) {
                return subcategoryPath(category.text("name"), sub.text("name"))
            }
            return category.text("name")
        case "payee": return subject.payee ?? ""
        case "holding": return subject.symbol ?? ""
        case "month", "period": return ""
        default: return subject.payee ?? subject.symbol ?? ""
        }
    }
}
