import SwiftUI

// Brief 06 (Request 36; Request 41 for which accounts are loans): one quote for every loan
// screen. The register's loan card, the category's loan section, the loan editor's planner, the
// plan form, the payment sheet, the comparison and the payment-lines sheet all read the engine's
// loan reads (loan_reads.rs, loan_views.rs) for the same day, and save through its typed writes
// (loan_writes.rs) with brief 01's review (BudgetStore.committing). Nothing here works a figure
// out itself (loanQuote.ts, LoanPlanForm.tsx, LoanCompare.tsx and LoanReshape.tsx on the desktop).

/// The loan reads' sentences and the plan a form saves, as the desktop's loanQuote.ts.
enum LoanQuote {
    /// The loan's saved record (terms with its plan), if any.
    static func entry(_ budget: JSON?, _ accountId: String) -> JSON? {
        budget?.rows("loans").first { $0.text("accountId") == accountId }
    }

    /// The saved payoff plan, when the loan has one.
    static func plan(_ budget: JSON?, _ accountId: String) -> JSON? {
        entry(budget, accountId).flatMap { $0["payoffPlan"].isObject ? $0["payoffPlan"] : nil }
    }

    /// A loan read's parameters for today.
    static func ask(_ accountId: String, today: String = Dates.today, _ more: [String: JSON] = [:]) -> JSON {
        var params: [String: JSON] = ["accountId": .string(accountId), "asOfDate": .string(today)]
        for (key, value) in more { params[key] = value }
        return .object(params)
    }

    /// What every screen calls "Owed" (A6-F8): the quote's, which adds the estimated interest and
    /// fees of paid installments with no saved charge to the register's balance; that balance until
    /// the quote is in.
    static func owed(_ quote: JSON?, balance: Int64) -> Int64 {
        quote.map { $0.long("owed") } ?? max(0, -balance)
    }

    /// Why "Owed" is more than the register's balance: the estimate it includes, nil when there's none.
    static func owedIncludes(_ quote: JSON?, _ currency: String) -> String? {
        guard let estimated = quote?.long("estimatedCharges"), estimated > 0 else { return nil }
        let amount = money(estimated, currency)
        return String(localized: "Includes \(amount) of estimated interest and fees.")
    }

    /// What a previewed payment brings with it (its installments' interest and fees), nil when nothing.
    static func chargesAdded(_ payment: JSON, _ currency: String) -> String? {
        guard payment.long("charges") > 0 else { return nil }
        let amount = money(payment.long("charges"), currency)
        return String(localized: "Interest and fees added: \(amount)")
    }

    /// Why a loan has no estimate, as a sentence.
    static func unavailable(_ code: String) -> String {
        switch code {
        case "noLoan": return String(localized: "Add the loan's details to see when it's paid off.")
        case "noPlan": return String(localized: "This loan has no payoff plan.")
        case "needsRepair": return String(localized: "This loan's details need repair before anything is worked out from them.")
        case "newerVersion": return String(localized: "This loan was set up in a newer version of UrBudget. Update the app to see its plan.")
        case "invalidDate": return String(localized: "Check the loan's dates: one of them isn't valid.")
        case "notAmortizing": return String(localized: "This payment doesn't cover the interest, so the loan is never paid off.")
        case "infeasible": return String(localized: "No payment pays it off by that date.")
        case "paidOff": return String(localized: "Paid off.")
        default: return String(localized: "Some of this loan's history couldn't be read, so these figures may be off.")
        }
    }

    /// "Paid off" only for a confirmed payoff today; else the estimate's month, "—" when there's none.
    static func payoff(_ quote: JSON?) -> String {
        guard let quote else { return "—" }
        if quote.text("unavailable") == "paidOff" { return String(localized: "Paid off") }
        guard quote["estimate"].isObject else { return "—" }
        return Dates.shortMonthLabel(String(quote["estimate"].text("payoffDate").prefix(7)))
    }

    /// The interest still to pay, "—" without an estimate; nothing once it's paid off.
    static func interest(_ quote: JSON?, _ currency: String) -> String {
        guard let quote else { return "—" }
        if quote["estimate"].isObject { return money(quote["estimate"].long("remainingInterest"), currency) }
        return quote.text("unavailable") == "paidOff" ? money(0, currency) : "—"
    }

    /// The regular payment: the quote's, else the plan's, else the terms'.
    static func payment(_ quote: JSON?, terms: JSON?, plan: JSON?) -> Int64 {
        if let quote, quote["estimate"].isObject { return quote["estimate"].long("regularMonthly") }
        if let plan { return plan.long("acceptedMonthly") }
        return terms?.long("monthlyPayment") ?? 0
    }

    /// A charge that needs a look, in words.
    static func repair(_ r: JSON, _ currency: String) -> String {
        switch r.text("kind") {
        case "missingCharge":
            let date = Money.date(r.text("dueDate")), amount = money(r.long("estimate"), currency)
            return String(localized: "The \(date) payment came without its interest and fees: about \(amount).")
        case "chargeOverlap":
            let date = Money.date(r.text("dueDate"))
            return String(localized: "The \(date) installment has its charges recorded more than once.")
        case "unneededCharge":
            let date = Money.date(r.text("dueDate"))
            return String(localized: "An estimated charge for \(date) isn't needed any more.")
        default:
            let date = Money.date(r.text("scheduledDate"))
            return String(localized: "More than one payment covers the transfer due \(date).")
        }
    }

    /// A payment that needs a decision, in words.
    static func review(_ r: JSON) -> String {
        switch r.text("kind") {
        case "nextInstallment":
            let date = Money.date(r.text("dueDate"))
            return String(localized: "A payment may be for the next installment, due \(date). It counts as extra principal until you choose.")
        case "openOccurrence":
            let date = Money.date(r.text("scheduledDate"))
            return String(localized: "The transfer due \(date) hasn't been recorded yet.")
        case "unknownCharge":
            return String(localized: "A charge on this loan doesn't say which month it's for.")
        default:
            let date = Money.date(r.text("dueDate"))
            return String(localized: "A scheduled transfer for the installment due \(date) came after it, with more than it needed.")
        }
    }

    // The answers' words, one whole sentence for each charge part (Requests 35, 36): a part's name
    // placed into a sentence can't agree with it in languages with case and gender. Each picks the
    // sentence for a waiver's or a charge's `component`; "unclassified" is the other charges. The
    // same sentences are on desktop (loanQuote.ts) and Android (LoanPayoff.kt).

    /// A saved waiver: its amount and the installment's due date.
    static func waived(_ component: String, amount: String, date: String) -> String {
        switch component {
        case "interest": return String(localized: "Waived: \(amount) of interest for the installment due \(date).")
        case "fees": return String(localized: "Waived: \(amount) of fees for the installment due \(date).")
        case "escrow": return String(localized: "Waived: \(amount) of escrow for the installment due \(date).")
        case "installment": return String(localized: "Waived: \(amount) of the installment due \(date).")
        default: return String(localized: "Waived: \(amount) of other charges for the installment due \(date).")
        }
    }

    /// After a waiver is restored: the installment's due date.
    static func restored(_ component: String, date: String) -> String {
        switch component {
        case "interest": return String(localized: "Restored the interest for \(date).")
        case "fees": return String(localized: "Restored the fees for \(date).")
        case "escrow": return String(localized: "Restored the escrow for \(date).")
        case "installment": return String(localized: "Restored the installment due \(date).")
        default: return String(localized: "Restored the other charges for \(date).")
        }
    }

    /// The button that waives one part of a missing charge: its amount.
    static func waivePart(_ component: String, amount: String) -> String {
        switch component {
        case "interest": return String(localized: "Waive the interest (\(amount))")
        case "fees": return String(localized: "Waive the fees (\(amount))")
        case "escrow": return String(localized: "Waive the escrow (\(amount))")
        default: return String(localized: "Waive the other charges (\(amount))")
        }
    }

    /// After one part of a missing charge is waived: the installment's due date.
    static func waivedPart(_ component: String, date: String) -> String {
        switch component {
        case "interest": return String(localized: "Waived the interest for \(date).")
        case "fees": return String(localized: "Waived the fees for \(date).")
        case "escrow": return String(localized: "Waived the escrow for \(date).")
        default: return String(localized: "Waived the other charges for \(date).")
        }
    }

    /// One of the charges recorded twice for an installment, the estimate or the lender's: its amount and date.
    static func overlap(_ component: String, generated: Bool, amount: String, date: String) -> String {
        switch component {
        case "interest": return generated ? String(localized: "Estimated interest of \(amount) on \(date)") : String(localized: "Lender's interest of \(amount) on \(date)")
        case "fees": return generated ? String(localized: "Estimated fees of \(amount) on \(date)") : String(localized: "Lender's fees of \(amount) on \(date)")
        case "escrow": return generated ? String(localized: "Estimated escrow of \(amount) on \(date)") : String(localized: "Lender's escrow of \(amount) on \(date)")
        default: return generated ? String(localized: "Estimated other charges of \(amount) on \(date)") : String(localized: "Lender's other charges of \(amount) on \(date)")
        }
    }

    /// The estimate being removed: its amount and the installment's due date.
    static func estimate(_ component: String, amount: String, date: String) -> String {
        switch component {
        case "interest": return String(localized: "The estimated interest of \(amount) for the installment due \(date).")
        case "fees": return String(localized: "The estimated fees of \(amount) for the installment due \(date).")
        case "escrow": return String(localized: "The estimated escrow of \(amount) for the installment due \(date).")
        default: return String(localized: "The estimated other charges of \(amount) for the installment due \(date).")
        }
    }

    /// Why removing a paid installment's estimate waives its part.
    static func estimateWaives(_ component: String) -> String {
        switch component {
        case "interest": return String(localized: "That installment is paid, so removing its estimate waives the interest: the loan won't count it. Undo brings it back.")
        case "fees": return String(localized: "That installment is paid, so removing its estimate waives the fees: the loan won't count them. Undo brings them back.")
        case "escrow": return String(localized: "That installment is paid, so removing its estimate waives the escrow: the loan won't count it. Undo brings it back.")
        default: return String(localized: "That installment is paid, so removing its estimate waives the other charges: the loan won't count them. Undo brings them back.")
        }
    }

    /// After an estimate is removed and its part waived: the installment's due date.
    static func removedWaived(_ component: String, date: String) -> String {
        switch component {
        case "interest": return String(localized: "Removed the estimate and waived the interest for \(date).")
        case "fees": return String(localized: "Removed the estimate and waived the fees for \(date).")
        case "escrow": return String(localized: "Removed the estimate and waived the escrow for \(date).")
        default: return String(localized: "Removed the estimate and waived the other charges for \(date).")
        }
    }

    /// An answer's typed writes (loanRepairChoices' `Write`s) as commands for one change, each
    /// that asks for one with a fresh `adj-` ID (made once, when the person answers).
    static func commands(_ writes: [JSON], id: () -> String = { "adj-\(UUID().uuidString.lowercased())" }) -> [(String, JSON)] {
        writes.map { w in
            var params = w["params"]
            let key = w.text("needsId")
            if !key.isEmpty { params[key] = .string(id()) }
            return (w.text("method"), params)
        }
    }

    /// Whether the installment for a payment's month is already paid: the first open one is due
    /// in a later month (L03).
    static func early(nextDue: String, date: String) -> Bool {
        !date.isEmpty && nextDue.prefix(7) > date.prefix(7)
    }

    /// What a planned payment counts toward at entry (loanRecordPayment's `match`; L03): once the
    /// installment for its month is paid it's extra principal unless the person picks the next
    /// installment by its date; otherwise the next installment due ("") or extra principal.
    static func entryMatch(_ chosen: String, nextDue: String?, date: String) -> String {
        if let next = nextDue, early(nextDue: next, date: date) { return chosen == next ? next : "principal" }
        return chosen == "principal" ? "principal" : ""
    }

    /// Whether a row is a planned loan's generated estimate (loan_charges.rs contract IDs); the
    /// engine still decides what removing it takes (loanRepairChoices' `estimate`).
    static func isEstimate(_ budget: JSON?, _ t: JSON) -> Bool {
        t.text("id").hasPrefix("loan-charge:") && plan(budget, t.text("accountId")) != nil
    }

    /// The next installment's state: upcoming, part paid, paid, late or waived.
    static func installment(_ i: JSON, _ currency: String) -> String {
        let due = Money.date(i.text("dueDate"))
        let left = money(i.long("requiredRemaining"), currency)  // what of the minimum is still due, less any waiver
        switch i.text("status") {
        case "covered": return String(localized: "The installment due \(due) is paid.")
        case "skipped": return String(localized: "The installment due \(due) is waived.")
        default:
            if i.flag("overdue") { return String(localized: "Late: \(left) was due \(due).") }
            if i.long("creditedRequired") > 0 { return String(localized: "\(left) still to pay by \(due).") }
            return String(localized: "Next: \(left) due \(due).")
        }
    }

    /// What the plan has set aside and still needs (brief 07's funding), when it funds from its category.
    static func funding(_ quote: JSON, _ currency: String) -> String? {
        guard quote.has("funded"), quote.has("remaining"), !quote["funded"].isNull, !quote["remaining"].isNull else { return nil }
        let funded = money(quote.long("funded"), currency), remaining = money(quote.long("remaining"), currency)
        return String(localized: "\(funded) set aside · \(remaining) still needed")
    }

    /// One of brief 07's funding reservations for the loan, as a line.
    static func reservation(_ r: JSON, _ currency: String) -> String {
        let due = Money.date(r.text("dueDate")), amount = money(r.long("remaining"), currency)
        switch r.text("status") {
        case "funded": return String(localized: "\(due): \(amount) set aside")
        case "short":
            let short = money(r.has("shortfall") ? r.long("shortfall") : r.long("remaining") - r.long("reserved"), currency)
            return String(localized: "\(due): \(short) short of \(amount)")
        default: return String(localized: "\(due): \(amount), not known yet")
        }
    }

    /// Whether a reservation's line takes the warning colour: only when it says it's short, as on
    /// desktop and Android (A6-F44). A later transfer paying a late installment carries the
    /// installment's `overdue`, which its words ("…, not known yet") don't say.
    static func reservationWarns(_ r: JSON) -> Bool { r.text("status") == "short" }

    /// The reservations that are this loan's: its installments, and its linked transfer's.
    static func reservations(_ reply: JSON, accountId: String, plan: JSON?) -> [JSON] {
        reply.rows("items").filter { r in
            let key = r["key"]
            if key.text("kind") == "loan" { return key.text("loanAccountId") == accountId }
            let linked = plan?.text("linkedScheduleId") ?? ""
            return !linked.isEmpty && key.text("scheduleId") == linked
        }
    }

    /// The last day of the month after next: how far ahead the reservations are read.
    static func reservationsThrough(_ today: String) -> String {
        let month = Dates.addMonths(String(today.prefix(7)), 2)
        return Dates.monthBounds(month).1
    }

    /// The plan to save from the form's choices (loanQuote.ts's draftPlan): unknown keys of the
    /// saved plan are kept; the effective month never moves later than a saved one.
    static func draft(base: JSON?, firstDueDate: String, dueDay: Int64?, mode: String, acceptedMonthly: Int64, payoffBy: String?,
                      fund: Bool, source: String?, linkedScheduleId: String?, firstScheduleDate: String?) -> JSON {
        var plan = base?.object ?? [:]
        let day = Int64(firstDueDate.dropFirst(8).prefix(2)) ?? 1
        let month = String(firstDueDate.prefix(7))
        let saved = base?.text("effectiveMonth") ?? ""
        plan["version"] = 1
        plan["effectiveMonth"] = .string(!saved.isEmpty && saved <= month ? saved : month)
        plan["firstDueDate"] = .string(firstDueDate)
        plan["dueDay"] = .int(dueDay.map { $0 >= day ? $0 : day } ?? day)
        plan["mode"] = .string(mode)
        plan["acceptedMonthly"] = .int(acceptedMonthly)
        plan["fundFromCategory"] = .bool(fund)
        let optional: [(String, String?)] = [("payoffBy", mode == "deadline" ? payoffBy : nil), ("sourceAccountId", source),
                                             ("linkedScheduleId", linkedScheduleId), ("firstScheduleDate", firstScheduleDate)]
        for (key, value) in optional {
            if let value, !value.isEmpty { plan[key] = .string(value) } else { plan.removeValue(forKey: key) }
        }
        return .object(plan)
    }

    /// `loanSavePlan`'s parameters: the plan (or none, to remove it), the exact funding sets the
    /// setup read showed, and a new monthly transfer when one is added.
    static func saveParams(accountId: String, plan: JSON?, funding: [JSON], schedule: (id: String, firstDate: String)? = nil) -> JSON {
        var params: JSON = ["accountId": .string(accountId), "plan": plan ?? .null,
                            "funding": .array(funding.map { ["categoryId": $0["categoryId"], "loanAccountIds": $0["after"]] })]
        if let schedule { params["schedule"] = ["id": .string(schedule.id), "firstDate": .string(schedule.firstDate)] }
        return params
    }

    /// The planned loan a saved transaction pays, whole or as a split's one transfer line: the
    /// payments whose lines the payment-lines sheet can change.
    static func plannedLoanPaid(_ budget: JSON?, _ t: JSON) -> String? {
        func planned(_ id: String) -> String? { !id.isEmpty && plan(budget, id) != nil ? id : nil }
        let transfer = t.text("transferAccountId")
        if !transfer.isEmpty { return t.long("amount") < 0 && t.rows("splits").count <= 1 ? planned(transfer) : nil }
        let legs = t.rows("splits").filter { !$0.text("transferAccountId").isEmpty }
        return legs.count == 1 ? planned(legs[0].text("transferAccountId")) : nil
    }
}

// MARK: Needs a look

/// What needs a look on a loan, each with what fixes it (LoanHeader.tsx's LoanIssues): a payment
/// that came without its interest, an estimate no longer needed, a payment that may be for the
/// next installment, a transfer two payments cover, a late scheduled extra. The answers are the
/// engine's (loanRepairChoices): a missing charge waived part by part, the estimate a lender's
/// charge replaces removed, the payment that is the transfer chosen. Saved waivers show by their
/// installment with Restore. Every fix is a typed write with brief 01's review; several go as one
/// change; nothing is fixed by itself.
struct LoanIssuesSection: View {
    @Environment(BudgetStore.self) private var store
    var quote: JSON
    /// The engine's answers for the same day, once read; nil shows the fixes the quote alone gives.
    var choices: JSON?
    @State private var busy = false
    @State private var error: String?
    @State private var splitting: LoanReshapeRequest?

    var body: some View {
        let repairs = quote.rows("repairs"), reviews = quote.rows("reviews")
        let waivers = choices?.rows("waivers") ?? []
        let currency = store.currency
        let loan = quote.text("loanAccountId")
        if !waivers.isEmpty {
            Section {
                ForEach(waivers.map { ($0.text("id"), $0) }, id: \.0) { _, w in
                    let component = w.text("component"), date = Money.date(w.text("dueDate"))
                    HStack {
                        Text(amounts: LoanQuote.waived(component, amount: money(w.long("amount"), currency), date: date)).font(.subheadline)
                        Spacer(minLength: 8)
                        Button("Restore") { answer([w["restore"]], LoanQuote.restored(component, date: date)) }
                    }
                    .buttonStyle(.borderless)
                }
            } header: {
                Text("Waived")
            }
            .disabled(busy)
        }
        if !repairs.isEmpty || !reviews.isEmpty {
            Section {
                ForEach(Array(repairs.enumerated()), id: \.offset) { _, r in
                    VStack(alignment: .leading, spacing: 6) {
                        Text(amounts: LoanQuote.repair(r, currency)).font(.subheadline)
                        repairAnswers(r, loan: loan, currency: currency)
                    }
                    .buttonStyle(.borderless)
                }
                ForEach(Array(reviews.enumerated()), id: \.offset) { _, r in
                    VStack(alignment: .leading, spacing: 6) {
                        Text(LoanQuote.review(r)).font(.subheadline)
                        reviewAnswers(r, loan: loan, currency: currency)
                    }
                    .buttonStyle(.borderless)
                }
                FormErrorView(message: error)
            } header: {
                Text("Needs a look")
            }
            .disabled(busy)
            .sheet(item: $splitting) { LoanStatementSheet(request: $0) }
        } else if error != nil {
            Section { FormErrorView(message: error) }
        }
    }

    @ViewBuilder
    private func repairAnswers(_ r: JSON, loan: String, currency: String) -> some View {
        let due = r.text("dueDate")
        switch r.text("kind") {
        case "missingCharge":
            Button("Add estimate") {
                run("loanRepairCharge", ["loanAccountId": .string(loan), "dueDate": r["dueDate"], "action": "addEstimate"],
                    String(localized: "Added the estimated charges."))
            }
            if let m = choices?.rows("missing").first(where: { $0.text("dueDate") == due }) {
                let date = Money.date(due)
                ForEach(m.rows("components").map { ($0.text("component"), $0) }, id: \.0) { component, c in
                    Button(amounts: LoanQuote.waivePart(component, amount: money(c.long("amount"), currency))) {
                        answer(c.rows("waive"), LoanQuote.waivedPart(component, date: date))
                    }
                }
                if !m.rows("waiveAll").isEmpty {
                    Button("Waive all") { answer(m.rows("waiveAll"), String(localized: "Waived the charges for \(date).")) }
                }
            }
        case "unneededCharge":
            Button("Remove estimate") {
                run("loanRepairCharge", ["loanAccountId": .string(loan), "dueDate": r["dueDate"], "action": "delete",
                                         "transactionId": r["transactionId"]], String(localized: "Removed the estimate."))
            }
        case "chargeOverlap":
            if let o = choices?.rows("overlaps").first(where: { $0.text("dueDate") == due && $0.text("component") == r.text("component") }) {
                let component = o.text("component")
                ForEach(o.rows("charges").map { ($0.text("transactionId"), $0) }, id: \.0) { id, c in
                    let amount = money(c.long("amount"), currency), date = Money.date(c.text("date"))
                    VStack(alignment: .leading, spacing: 4) {
                        Text(amounts: LoanQuote.overlap(component, generated: c.text("source") == "generated", amount: amount, date: date))
                            .font(.footnote).foregroundStyle(Color.secondary)
                        if c["remove"].isObject {
                            Button("Remove estimate") { answer([c["remove"]], String(localized: "Removed the estimate.")) }
                        }
                        if c.flag("reassign") {
                            Button("Move to its installment…") { splitting = LoanReshapeRequest(transactionId: id, loanAccountId: loan) }
                        }
                    }
                }
            }
        case "competingCoverage":
            if let c = choices?.rows("coverage").first(where: { $0.text("scheduleId") == r.text("scheduleId") && $0.text("scheduledDate") == r.text("scheduledDate") }) {
                Text(amounts: String(localized: "Which payment is the \(money(c.long("amount"), currency)) transfer due \(Money.date(c.text("scheduledDate")))?"))
                    .font(.footnote).foregroundStyle(Color.secondary)
                ForEach(c.rows("payments").map { ($0.text("transactionId"), $0) }, id: \.0) { _, p in
                    let date = Money.date(p.text("date"))
                    HStack {
                        Text(amounts: String(localized: "\(money(p.long("amount"), currency)) on \(date)")).font(.footnote)
                        Spacer(minLength: 8)
                        Button("This is the transfer") {
                            answer([p["keep"]], String(localized: "The \(date) payment is the scheduled transfer; the other stays a payment."))
                        }
                    }
                }
            }
        default:
            EmptyView()
        }
    }

    @ViewBuilder
    private func reviewAnswers(_ r: JSON, loan: String, currency: String) -> some View {
        switch r.text("kind") {
        case "nextInstallment":
            let date = Money.date(r.text("dueDate"))
            Button("Count it toward the installment due \(date)") {
                run("loanRematch", ["transactionId": r["transactionId"], "loanAccountId": .string(loan), "match": r["dueDate"]],
                    String(localized: "Counted it toward the installment due \(date)."))
            }
            Button("Count as extra principal") {
                run("loanRematch", ["transactionId": r["transactionId"], "loanAccountId": .string(loan), "match": "principal"],
                    String(localized: "Counted it as extra principal."))
            }
        case "lateScheduledExtra":
            if let l = choices?.rows("lateExtras").first(where: { $0.text("transactionId") == r.text("transactionId") && $0.text("dueDate") == r.text("dueDate") }) {
                let amount = money(l.long("extra"), currency)
                Button(amounts: String(localized: "Keep \(amount) as extra principal")) { answer([l["principal"]], String(localized: "Kept the \(amount) as extra principal.")) }
                if l["next"].isObject {
                    let date = Money.date(l.text("nextDueDate"))
                    Button("Count it toward the installment due \(date)") {
                        answer([l["next"]], String(localized: "Counted the \(amount) toward the installment due \(date)."))
                    }
                }
            }
        case "unknownCharge":
            // 04's lender's row and 05's charge that says no month: the person chooses its
            // installment and splits it. The same sheet, from the same place, as an overlapping
            // charge's, so the same words.
            Button("Move to its installment…") {
                splitting = LoanReshapeRequest(transactionId: r.text("transactionId"), loanAccountId: loan)
            }
        case "openOccurrence":
            // A payment stood in for the plan's scheduled transfer, or the transfer went too. One
            // answer a line, as the other answers here (A6-F49).
            Button("Enter the transfer") {
                run("loanPostResidual", ["scheduleId": r["scheduleId"], "scheduledDate": r["scheduledDate"],
                                         "date": .string(Dates.today), "asOfDate": .string(Dates.today)],
                    String(localized: "Entered the scheduled transfer."))
            }
            Button("Skip it: a payment stood in for it") {
                run("applySchedules", ["through": r["scheduledDate"], "selected": r["scheduleId"], "skip": true],
                    String(localized: "Skipped the scheduled transfer due \(Money.date(r.text("scheduledDate")))."))
            }
            .multilineTextAlignment(.leading)
        default:
            EmptyView()
        }
    }

    private func run(_ method: String, _ params: JSON, _ done: String) {
        attempt($error, saving: $busy) {
            try await store.committing(method, params)
            store.showToast(done, undo: true)
        }
    }

    /// The engine's writes for one answer, as one change with one review and one Undo.
    private func answer(_ writes: [JSON], _ done: String) {
        let commands = LoanQuote.commands(writes)
        guard !commands.isEmpty else { return }
        attempt($error, saving: $busy) {
            try await store.committing(commands)
            store.showToast(done, undo: true)
        }
    }
}

/// A planned loan's estimated charge to remove, from its register.
struct LoanEstimateRequest: Identifiable, Hashable {
    var transactionId: String
    var loanAccountId: String
    var id: String { transactionId }

    /// The request for a saved transaction, when it is a planned loan's generated estimate.
    static func of(_ id: String, in budget: JSON?) -> LoanEstimateRequest? {
        guard let t = budget?.row("transactions", id: id), LoanQuote.isEstimate(budget, t) else { return nil }
        return LoanEstimateRequest(transactionId: id, loanAccountId: t.text("accountId"))
    }
}

/// Removing a planned loan's estimated charge (loan-records.md, "Deleting an estimate";
/// LoanReshape.tsx's LoanEstimateRemove): an estimate a paid installment still needs goes only with
/// its part waived in the same change; one another saved charge or a waiver already covers goes
/// as it is. Cancel leaves the debit as it was.
struct LoanEstimateSheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var request: LoanEstimateRequest
    /// After it's removed: an editor showing the row closes too.
    var removed: () -> Void = {}

    @State private var estimate: JSON?
    @State private var error: String?
    @State private var saving = false

    var body: some View {
        let currency = store.currency
        NavigationStack {
            CompactForm {
                if let e = estimate {
                    let component = e.text("component")
                    Section {
                        Text(amounts: LoanQuote.estimate(component, amount: money(e.long("amount"), currency), date: Money.date(e.text("dueDate"))))
                        Text(e.flag("required")
                             ? LoanQuote.estimateWaives(component)
                             : String(localized: "Another charge or a waiver already covers it, so it can go as it is."))
                            .foregroundStyle(Color.secondary)
                    }
                    Section {
                        Button(e.flag("required") ? String(localized: "Waive and remove") : String(localized: "Remove estimate"), role: .destructive, action: remove)
                            .frame(maxWidth: .infinity)
                    }
                } else if error == nil {
                    Section { ProgressRow() }
                }
                if let error { FormErrorView(message: error) }
            }
            .disabled(saving)
            .navigationTitle("Remove the estimate?")
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
        }
        .sheetDetents([.medium, .large])
        .interactiveDismissDisabled(saving)
        .task(id: store.version) {
            do {
                let read = try await store.query("loanRepairChoices", ["loanAccountId": .string(request.loanAccountId), "asOfDate": .string(Dates.today),
                                                                       "transactionId": .string(request.transactionId)])
                if !Task.isCancelled { estimate = read["estimate"].isObject ? read["estimate"] : nil; error = nil }
            } catch {
                if !Task.isCancelled && !saving { self.error = error.localizedDescription }
            }
        }
    }

    private func remove() {
        guard let e = estimate else { return }
        let done = e.flag("required")
            ? LoanQuote.removedWaived(e.text("component"), date: Money.date(e.text("dueDate")))
            : String(localized: "Removed the estimate.")
        attempt($error, saving: $saving) {
            try await store.committing(LoanQuote.commands([e["remove"]]))
            store.showToast(done, undo: true)
            dismiss()
            removed()
        }
    }
}

// MARK: Plan

/// What the planner's what-if starts a plan with.
struct LoanPlanSeed: Hashable {
    var mode: String?
    var acceptedMonthly: Int64?
    var payoffBy: String?
}

/// A loan's payoff plan (Request 36, plan 9.1–9.4; LoanPlanForm.tsx): the first due date, how much
/// to pay, whether the payment category sets the money aside, where it comes from and, as its own
/// choice, a monthly transfer. Each decision is the person's: the setup read suggests a date and
/// names every loan a shared category would fund; saving sends the exact sets it showed
/// (loanSavePlan) with brief 01's review.
struct LoanPlanForm: View {
    @Environment(BudgetStore.self) private var store
    let accountId: String
    var seed = LoanPlanSeed()
    /// After a save or removal: back to where it was opened from.
    var done: () -> Void

    @State private var setup: JSON?
    private struct PreviewKey: Equatable {
        let draft: JSON?
        let version: Int
        /// The day the preview is for: one read before midnight isn't what a save today does.
        let today: String
    }
    private var previewKey: PreviewKey { PreviewKey(draft: draft, version: store.version, today: Dates.today) }
    /// What the categories it changes were read for: Save waits for the draft's own.
    @State private var changesFor: PreviewKey?
    @State private var changes: JSON?
    /// What the preview (or its error) was read for. The last one stays on screen meanwhile.
    @State private var previewFor: PreviewKey?
    @State private var preview: JSON?
    @State private var previewError: String?
    /// The next preview has taken a moment: only then a spinner.
    @State private var slowPreview = false
    /// The setup's suggestions are in (a loan with no plan), or there's a saved plan to start from.
    @State private var ready = false
    @State private var firstDue = ""
    @State private var mode = "required"
    @State private var monthlyText = ""
    @State private var by = ""
    @State private var fund = true
    @State private var source = ""
    @State private var transfer = "none"
    @State private var transferDate = ""
    @State private var confirmed: [String: JSON] = [:]
    @State private var error: String?
    @State private var saving = false
    @State private var confirmRemove = false
    @State private var scheduleId = "loan-\(UUID().uuidString.lowercased())"

    /// `plan`: the loan's saved plan (`LoanQuote.plan`), if it has one. Its choices are the form's
    /// from the first frame, as LoanEditor's and CardPaymentSheet's are: Edit plan never opens on
    /// the defaults and then changes under the person. A loan with no plan starts from the
    /// what-if's seed, and the setup read fills in the rest (its suggested date and source).
    init(accountId: String, plan: JSON?, seed: LoanPlanSeed = LoanPlanSeed(), done: @escaping () -> Void) {
        self.accountId = accountId
        self.seed = seed
        self.done = done
        let mode: String
        var by: String
        if let plan {
            mode = seed.mode ?? plan.text("mode", "required")
            by = seed.payoffBy ?? plan.text("payoffBy")
            _ready = State(initialValue: true)
            _firstDue = State(initialValue: plan.text("firstDueDate"))
            _monthlyText = State(initialValue: Money.editable(seed.acceptedMonthly ?? plan.long("acceptedMonthly")))
            _fund = State(initialValue: plan.flag("fundFromCategory", true))
            _source = State(initialValue: plan.text("sourceAccountId"))
            _transfer = State(initialValue: plan.text("linkedScheduleId").isEmpty ? "none" : plan.text("linkedScheduleId"))
            _transferDate = State(initialValue: plan.text("firstScheduleDate"))
        } else {
            mode = seed.mode ?? "required"
            by = seed.payoffBy ?? ""
            if let monthly = seed.acceptedMonthly { _monthlyText = State(initialValue: Money.editable(monthly)) }
        }
        if mode == "deadline" && by.isEmpty { by = Self.suggestedPayoffBy }
        _mode = State(initialValue: mode)
        _by = State(initialValue: by)
    }

    /// "Pay off by" when that's chosen with no date yet, as the planner's Pay off by a date…: five
    /// years from today, never an empty date with Save off and no word why.
    private static var suggestedPayoffBy: String { Dates.addDays(Dates.today, 365 * 5) }

    private var saved: JSON? { LoanQuote.plan(store.budget, accountId) }
    private var name: String { store.budget?.row("accounts", id: accountId)?.text("name") ?? "" }
    private var required: Int64 { setup?.long("monthlyPayment") ?? LoanQuote.entry(store.budget, accountId)?.long("monthlyPayment") ?? 0 }
    private var monthly: Int64? {
        guard mode == "monthly" else { return required }
        guard let value = LoanMath.plannerAmount(monthlyText), value > 0 else { return nil }
        return value
    }
    private var suggestion: JSON? { setup.flatMap { $0["suggestion"].isObject ? $0["suggestion"] : nil } }
    /// The plan as chosen, or nil until it has a date and an amount.
    private var draft: JSON? {
        guard !firstDue.isEmpty, let monthly, mode != "deadline" || !by.isEmpty else { return nil }
        // The day of the month: the suggestion's or the saved plan's when the date is theirs (a 31st
        // shown as February 28 stays the 31st).
        let dueDay: Int64? = suggestion?.text("firstDueDate") == firstDue ? suggestion?.long("dueDay")
            : saved?.text("firstDueDate") == firstDue ? saved?.long("dueDay") : nil
        let linked = setup?.rows("schedules").first { $0.text("id") == transfer }
        return LoanQuote.draft(base: saved, firstDueDate: firstDue, dueDay: dueDay, mode: mode, acceptedMonthly: monthly,
                               payoffBy: mode == "deadline" ? by : nil, fund: fund && !noCategory, source: source.isEmpty ? nil : source,
                               linkedScheduleId: linked?.text("id"),
                               firstScheduleDate: transfer == "new" ? (transferDate.isEmpty ? nil : transferDate) : linked?.text("nextDate"))
    }
    /// The categories the plan changes, the last read's while the next is on its way, so their rows
    /// don't go and come back with each keystroke. Save takes them only once they're the draft's.
    private var funding: [JSON] { changes?.rows("funding") ?? [] }
    /// The preview on screen isn't the draft's yet.
    private var previewWaiting: Bool { previewKey.draft != nil && previewFor != previewKey }
    private var unconfirmed: [JSON] { funding.filter { confirmed[$0.text("categoryId")] != $0 } }
    /// A loan with no payment category has nowhere to set the money aside: the engine refuses such a
    /// plan (PlanCategory, "Invalid loan payoff details."), so the toggle isn't offered or sent.
    private var noCategory: Bool { setup != nil && !(setup?["category"].isObject ?? false) }
    private var lateTransfer: Bool { transfer == "new" && !transferDate.isEmpty && !firstDue.isEmpty && transferDate > firstDue }

    var body: some View {
        let currency = store.currency
        let draft = draft
        let category = setup.flatMap { $0["category"].isObject ? $0["category"] : nil }
        CompactForm {
            Section {
                DayField(iso: $firstDue) { Text("First due date") }
                if let suggestion, suggestion.flag("approximate"), suggestion.text("firstDueDate") == firstDue {
                    Text(suggestionNote(suggestion.text("basis"))).font(.footnote).foregroundStyle(Color.secondary)
                }
                Picker("Pay", selection: $mode) {
                    Text(amounts: String(localized: "The required payment (\(money(required, currency)))")).tag("required")
                    Text("More each month").tag("monthly")
                    Text("Enough to pay it off by a date").tag("deadline")
                }
                if mode == "monthly" {
                    LabeledContent("Each month") {
                        TextField(PrivateAmount.prompt(required), text: $monthlyText).decimalKeyboard().multilineTextAlignment(.trailing).monospacedDigit()
                            .privateAmount(monthlyText, title: String(localized: "Each month"))
                    }
                    if monthly == nil { FormErrorView(message: String(localized: "Enter amounts like 50 or 25.50.")) }
                }
                if mode == "deadline" {
                    // Not before today or the first due date: no payment could pay it off then.
                    DayField(iso: $by, earliest: max(Dates.today, firstDue)) { Text("Pay off by") }
                }
            } header: {
                // The page's title says set up or edit; the section is what's paid (A6-F90).
                Text("Payments")
            }
            // Nothing to set aside with no payment category and no category the plan changes.
            if !noCategory || !funding.isEmpty { Section {
                if !noCategory {
                    Toggle(isOn: $fund) {
                        if let category { Text("Set the money aside in \(category.text("name")) each month") }
                        else { Text("Set the money aside in its payment category each month") }
                    }
                }
                ForEach(funding.map { ($0.text("categoryId"), $0) }, id: \.0) { _, change in
                    VStack(alignment: .leading, spacing: 8) {
                        Text(amounts: fundingText(change, currency)).font(.subheadline)
                        Toggle(isOn: Binding(get: { confirmed[change.text("categoryId")] == change }, set: { on in
                            confirmed[change.text("categoryId")] = on ? change : nil
                        })) {
                            Text("Change \(change.text("categoryName"))")
                        }
                    }
                }
            } header: {
                Text("Setting money aside")
            } }
            Section {
                Picker("Pay from", selection: $source) {
                    Text("Choose each time").tag("")
                    ForEach((setup?.rows("sources") ?? []).map { ($0.text("accountId"), $0) }, id: \.0) { _, s in
                        Text(s.text("name")).tag(s.text("accountId"))
                    }
                }
                // The label above its choice, as on the desktop: a choice this long ("The $320.00
                // transfer on 12/05/2026") would otherwise drop under the label, indented.
                VStack(alignment: .leading, spacing: 2) {
                    Text("Monthly transfer")
                    Picker("Monthly transfer", selection: $transfer) {
                        Text("None: I'll record each payment").tag("none")
                        if !source.isEmpty { Text("Add a monthly transfer").tag("new") }
                        ForEach((setup?.rows("schedules") ?? []).filter { !$0.flag("linkedElsewhere") }, id: \.idText) { s in
                            let date = Money.date(s.text("nextDate").isEmpty ? s.text("anchorDate") : s.text("nextDate"))
                            Text(amounts: String(localized: "The \(money(s.long("amount"), currency)) transfer on \(date)")).tag(s.text("id"))
                        }
                    }
                    .labelsHidden()
                    .pickerStyle(.menu)
                }
                if transfer == "new" {
                    DayField(iso: $transferDate) { Text("First transfer") }
                }
                if lateTransfer {
                    Label("The first transfer is after the first due date: that installment would be late.", systemImage: "exclamationmark.triangle")
                        .font(.footnote).foregroundStyle(Color.urWarning)
                }
                if let linked = linkedSchedule {
                    Button(linked.flag("paused") ? "Resume transfers" : "Pause transfers") { pause(resume: linked.flag("paused")) }
                }
            } header: {
                Text("Paying it")
            } footer: {
                if let linked = linkedSchedule {
                    linked.flag("paused") ? Text("The linked transfer is paused.") : Text("The linked transfer is on.")
                }
            }
            if draft != nil {
                Section {
                    // The last preview stays while the next is read (what's typed changes it), with
                    // a mark at its end once that takes a while; the shared row only when there's none.
                    if let preview {
                        HStack(alignment: .top, spacing: 8) {
                            Text(amounts: previewText(preview, currency)).font(.subheadline)
                            Spacer(minLength: 0)
                            ProgressMark(busy: previewWaiting && slowPreview, label: "Calculating", after: .zero)
                        }
                    }
                    else if let previewError { FormErrorView(message: previewError) }
                    else if slowPreview { ProgressRow() }
                }
            }
            if saved != nil {
                Section {
                    Button("Remove plan", role: .destructive) { confirmRemove = true }.frame(maxWidth: .infinity)
                }
            }
            if let error { FormErrorView(message: error) }
        }
        .disabled(saving)
        .navigationTitle(saved == nil ? String(localized: "Set up payoff plan") : String(localized: "Edit plan"))
        .inlineTitle()
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                SlowSpinner(busy: saving) {
                    Button("Save plan", action: save).fontWeight(.semibold).disabled(draft == nil || changesFor != previewKey)
                }
            }
        }
        .confirmationDialog("Remove the payoff plan?", isPresented: $confirmRemove, titleVisibility: .visible) {
            Button("Remove plan", role: .destructive, action: remove)
        } message: {
            Text("Its loan details stay. You can undo this.")
        }
        .onChange(of: source) { _, value in
            if value.isEmpty && transfer == "new" { transfer = "none" }
        }
        .onChange(of: transfer) { _, value in
            if value == "new" && transferDate.isEmpty { transferDate = firstDue }
        }
        .onChange(of: mode) { _, value in
            if value == "deadline" && by.isEmpty { by = Self.suggestedPayoffBy }
        }
        .task(id: store.version) { await loadSetup() }
        .task(id: previewKey) { await loadChanges(previewKey) }
        .whenSlow(previewWaiting, $slowPreview)
    }

    private var linkedSchedule: JSON? {
        guard let id = saved?.text("linkedScheduleId"), !id.isEmpty else { return nil }
        return store.budget?.row("schedules", id: id)
    }

    private func suggestionNote(_ basis: String) -> String {
        switch basis {
        case "schedule": return String(localized: "Suggested from the monthly transfer into this loan. Check it against your statement.")
        case "lastPayment": return String(localized: "Suggested from the day of your last payment. Check it against your statement.")
        default: return String(localized: "Check the first due date against your statement.")
        }
    }

    private func fundingText(_ change: JSON, _ currency: String) -> String {
        let category = change.text("categoryName")
        let first: String
        if change["after"].array.isEmpty {
            first = String(localized: "\(category) stops setting money aside for this loan.")
        } else {
            let loans = AppLanguage.list(change.rows("members").map { $0.text("name") })
            first = String(localized: "\(category)'s target becomes the plan for: \(loans).")
        }
        if change.long("replacesTarget") > 0 {
            return first + " " + String(localized: "It replaces its \(money(change.long("replacesTarget"), currency)) monthly target.")
        }
        if !change.text("replacesGoal").isEmpty { return first + " " + String(localized: "It replaces its current target.") }
        return first
    }

    private func previewText(_ read: JSON, _ currency: String) -> String {
        let quote = read["quote"]
        if !quote.text("unavailable").isEmpty { return LoanQuote.unavailable(quote.text("unavailable")) }
        let e = quote["estimate"]
        guard e.isObject else { return "—" }
        let month = Dates.monthLabel(String(e.text("payoffDate").prefix(7)))
        let count = e.long("paymentsLeft"), last = money(e.long("lastAmount"), currency), interest = money(e.long("remainingInterest"), currency)
        let text = String(localized: "Paid off \(month): \(count) payments, the last \(last), with \(interest) of interest.", locale: .app)
        guard e.has("solvedMonthly") else { return text }
        return text + " " + String(localized: "That takes \(money(e.long("regularMonthly"), currency)) a month.")
    }

    // MARK: Engine

    private func loadSetup() async {
        do {
            let reply = try await store.query("loanPlanSetup", LoanQuote.ask(accountId))
            if Task.isCancelled { return }
            setup = reply
            guard !ready else { return }
            ready = true
            // A loan without a plan (a saved one's choices came with `init`): the suggestion's
            // date, the required payment and the first account to pay from, where nothing's chosen yet.
            if firstDue.isEmpty { firstDue = reply["suggestion"].text("firstDueDate") }
            if monthlyText.isEmpty { monthlyText = Money.editable(reply.long("monthlyPayment")) }
            if source.isEmpty { source = reply.rows("sources").first?.text("accountId") ?? "" }
        } catch {
            if !Task.isCancelled { self.error = error.localizedDescription }
        }
    }

    /// The categories the draft changes, and its preview, read together for what's chosen. What
    /// the last draft read stays on screen until these arrive (`changesFor` and `previewFor` say
    /// whose they are): a keystroke doesn't blank the preview or drop the Change rows.
    private func loadChanges(_ key: PreviewKey) async {
        guard let draft = key.draft else {
            changesFor = nil
            changes = nil
            previewFor = nil
            preview = nil
            previewError = nil
            return
        }
        do {
            try await Task.sleep(for: .milliseconds(150))
            let setup = try await store.query("loanPlanSetup", LoanQuote.ask(accountId, ["plan": draft]))
            guard !Task.isCancelled, key == previewKey else { return }
            changes = setup
            changesFor = key
            let read = try await store.query("loanSchedule", LoanQuote.ask(accountId, ["plan": draft]))
            if Task.isCancelled { return }
            preview = read
            previewError = nil
            previewFor = key
        } catch {
            if Task.isCancelled { return }
            preview = nil
            previewError = error.localizedDescription
            previewFor = key
        }
    }

    // MARK: Changes

    private func save() {
        guard changesFor == previewKey else { return }
        let draft = draft, funding = funding, unconfirmed = unconfirmed
        let schedule = transfer == "new" ? (id: scheduleId, firstDate: transferDate) : nil
        let accountId = accountId, name = name
        attempt($error, saving: $saving) {
            guard let draft else { throw AppError(String(localized: "Choose the first due date and the amount.")) }
            guard unconfirmed.isEmpty else { throw AppError(String(localized: "Review the categories this plan changes first.")) }
            if let schedule, schedule.firstDate.isEmpty { throw AppError(String(localized: "Choose the date of the first transfer.")) }
            try await store.committing("loanSavePlan", LoanQuote.saveParams(accountId: accountId, plan: draft, funding: funding, schedule: schedule))
            store.showToast(String(localized: "Saved the payoff plan for \(name)."), undo: true)
            done()
        }
    }

    /// Removing the plan releases its funding: the sets with this loan taken out.
    private func remove() {
        guard var released = saved else { return }
        released["fundFromCategory"] = false
        let accountId = accountId, name = name
        attempt($error, saving: $saving) {
            let setup = try await store.query("loanPlanSetup", LoanQuote.ask(accountId, ["plan": released]))
            try await store.committing("loanSavePlan", LoanQuote.saveParams(accountId: accountId, plan: nil, funding: setup.rows("funding")))
            store.showToast(String(localized: "Removed the payoff plan for \(name). Its loan details stay."), undo: true)
            done()
        }
    }

    private func pause(resume: Bool) {
        guard let id = saved?.text("linkedScheduleId"), !id.isEmpty else { return }
        let name = name
        attempt($error, saving: $saving) {
            if resume {
                try await store.committing("loanResume", ["scheduleId": .string(id), "asOfDate": .string(Dates.today)])
                store.showToast(String(localized: "Resumed the transfers to \(name)."), undo: true)
            } else {
                try await store.committing("loanPause", ["scheduleId": .string(id), "reason": "manual"])
                store.showToast(String(localized: "Paused the transfers to \(name)."), undo: true)
            }
        }
    }
}

// MARK: Comparison

/// Several debts paid from one monthly amount (Request 36, plan 9.8; LoanCompare.tsx): every
/// minimum first, then what's left to one debt at a time, in the strategy's order, fixed at the
/// start (loanCompare). It only reads: a debt's plan is changed in its plan, by the person.
struct LoanCompareView: View {
    @Environment(BudgetStore.self) private var store
    /// Opens a debt's plan, when the screen it's shown from can.
    var open: ((String) -> Void)?
    @State private var limitText = ""
    @State private var strategy = "highestRate"
    @State private var reply: JSON?
    @State private var error: String?

    private var limit: Int64? { LoanMath.plannerAmount(limitText) }

    var body: some View {
        let currency = store.currency
        let c = reply
        let byId = Dictionary((c?.rows("debts") ?? []).map { ($0.text("accountId"), $0) }, uniquingKeysWith: { a, _ in a })
        let ordered = (c?["order"].array ?? []).compactMap { byId[$0.string] }
        CompactForm {
            Section {
                // Its own row, whose label wraps rather than being cut ("Each month for all of…").
                AmountField(title: String(localized: "Each month for all of them"), text: $limitText,
                            prompt: c.map { PrivateAmount.prompt($0.long("required")) } ?? "")
                if limit == nil { FormErrorView(message: String(localized: "Enter amounts like 50 or 25.50.")) }
                Picker("Pay extra to", selection: $strategy) {
                    Text("Highest rate first").tag("highestRate")
                    Text("Smallest balance first").tag("smallestBalance")
                }
                .pickerStyle(.segmented)
            } footer: {
                if let c { Text(amounts: summary(c, currency)) }
            }
            if let c, !ordered.isEmpty {
                Section {
                    ForEach(ordered.map { ($0.text("accountId"), $0) }, id: \.0) { _, d in
                        VStack(alignment: .leading, spacing: 4) {
                            HStack(alignment: .firstTextBaseline) {
                                Text("\(d.long("rank") + 1). \(d.text("name"))").font(.subheadline.weight(.semibold))
                                Spacer(minLength: 8)
                                Text(d.text("payoffDate").isEmpty ? "—" : Dates.shortMonthLabel(String(d.text("payoffDate").prefix(7))))
                                    .monospacedDigit().lineLimit(1).layoutPriority(1)
                            }
                            let owed = money(d.long("owed"), currency), minimum = money(d.long("minimum"), currency)
                            let rate = LoanMath.rateText(d.long("rate"), decimal: Money.decimalMark()) + "%"
                            Text(amounts: String(localized: "Owed \(owed) · \(rate) · minimum \(minimum)")).font(.footnote).foregroundStyle(Color.secondary)
                            if c["total"].isObject {
                                Text(amounts: String(localized: "Interest \(money(d.long("interest"), currency))")).font(.footnote).foregroundStyle(Color.secondary)
                            }
                            if let open {
                                Button("Open its plan") { open(d.text("accountId")) }.buttonStyle(.borderless).font(.footnote)
                            }
                        }
                        .accessibilityElement(children: .combine)
                    }
                } header: {
                    Text("Order")
                }
            }
            if let c, c["total"].isObject {
                let total = c["total"]
                Section {
                    ValueRow(title: String(localized: "All paid off"),
                             value: total.text("payoffDate").isEmpty ? "—" : Dates.monthLabel(String(total.text("payoffDate").prefix(7))))
                    ValueRow(title: String(localized: "payoff.time", defaultValue: "Time",
                                           comment: "How long paying off the debts takes, a duration (\"2 years 3 months\"), between All paid off and Interest. Not a time of day."),
                             value: LoanMath.span(Int(total.long("months"))))
                    ValueRow(title: String(localized: "Interest"), value: money(total.long("interest"), currency))
                    if !c["interestSaved"].isNull {
                        ValueRow(title: String(localized: "Interest saved"), value: money(c.long("interestSaved"), currency),
                                 color: .urPositive)
                    }
                }
            }
            if let c, !c.rows("excluded").isEmpty {
                let names = AppLanguage.list(c.rows("excluded").map { "\($0.text("name")) (\(excluded($0.text("reason"))))" })
                Section { Text("Not included: \(names).").font(.footnote).foregroundStyle(Color.secondary) }
            }
            if let error { FormErrorView(message: error) }
            Section {} footer: {
                Text("Only a comparison: it changes no plan. Open a debt's plan to pay it that way. Until the 1st of next month, each debt gets only what's due, overdue payments included; the monthly amount starts then.")
            }
        }
        .navigationTitle("Compare debts")
        .inlineTitle()
        .task(id: "\(limit ?? -1)|\(strategy)|\(store.version)") { await load() }
    }

    private func load() async {
        guard let limit else { return }
        try? await Task.sleep(for: .milliseconds(150))
        if Task.isCancelled { return }
        do {
            var read = try await store.query("loanCompare", ["asOfDate": .string(Dates.today), "limit": .int(limit), "strategy": .string(strategy)])
            // Without an amount, the minimums together, as the field's prompt shows: it opens with
            // a comparison, not "Enter at least that".
            if Self.atMinimums(limitText), read.text("unavailable") == "short", read.long("required") > 0 {
                read = try await store.query("loanCompare", ["asOfDate": .string(Dates.today), "limit": .int(read.long("required")), "strategy": .string(strategy)])
            }
            if Task.isCancelled { return }
            reply = read
            error = nil
        } catch {
            if !Task.isCancelled { self.error = error.localizedDescription }
        }
    }

    /// The field left empty: compared at the minimums together.
    static func atMinimums(_ text: String) -> Bool { text.trimmingCharacters(in: .whitespaces).isEmpty }

    private func summary(_ c: JSON, _ currency: String) -> String {
        if Self.atMinimums(limitText) && c.text("unavailable").isEmpty && c.long("extra") == 0 {
            return String(localized: "Compared at the minimums together, \(money(c.long("required"), currency)) a month. When a debt is paid off, its payment moves to the next; enter more to see what paying extra does.")
        }
        switch c.text("unavailable") {
        case "short": return String(localized: "The minimums together are \(money(c.long("required"), currency)) a month. Enter at least that.")
        case "never": return String(localized: "At this amount a debt never goes down: its interest is more than it's paid.")
        case "tooLong": return String(localized: "Paying these off takes more than 100 years at this amount.")
        case "noDebts": return String(localized: "No debts with loan details to compare.")
        default:
            return String(localized: "\(money(c.long("extra"), currency)) a month above the minimums goes to one debt at a time; when one is paid off, its payment moves to the next.")
        }
    }

    private func excluded(_ reason: String) -> String {
        switch reason {
        case "noTerms": return String(localized: "No loan details yet")
        case "needsRepair": return String(localized: "Its details need repair")
        case "newerVersion": return String(localized: "Set up in a newer version")
        default: return String(localized: "Paid off")
        }
    }
}

// MARK: Payment lines

/// A planned loan payment whose lines to review, from its register.
struct LoanReshapeRequest: Identifiable, Hashable {
    var transactionId: String
    var loanAccountId: String
    var id: String { transactionId }
}

/// One cost line being typed on the payment-lines sheet.
private struct LoanCostLine: Identifiable, Hashable {
    var id = UUID()
    var component = "interest"
    var amount = ""
    var category = ""
}

/// The loan-payment review sheet (03a's proposal, L07; LoanReshape.tsx): the one place a planned
/// loan payment's lines change shape. A whole transfer gets its interest and fees as their own
/// lines, each with its charge type and the estimates it replaces; a split one is combined back
/// into one transfer, its costs kept as a charge on the loan. The engine previews the change with
/// the review's own loan section and what's owed before and after; saving is loanReshapePayment
/// with brief 01's review.
struct LoanReshapeSheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var request: LoanReshapeRequest

    @State private var setup: JSON?
    /// What the preview was read for: the answers and the budget as they were.
    @State private var previewFor: String?
    @State private var preview: JSON?
    @State private var lines = [LoanCostLine()]
    @State private var replaces: Set<String>?
    @State private var chargeId = "loan-statement-\(UUID().uuidString.lowercased())"
    @State private var edits = FormEdits()
    @State private var picking: UUID?
    @State private var error: String?
    @State private var previewError: String?
    @State private var saving = false

    private var base: [String: JSON] {
        ["loanAccountId": .string(request.loanAccountId), "transactionId": .string(request.transactionId), "asOfDate": .string(Dates.today)]
    }

    /// The typed cost lines, or nil when one doesn't read.
    private var costs: [JSON]? {
        var out: [JSON] = []
        for line in lines where !line.amount.trimmingCharacters(in: .whitespaces).isEmpty {
            guard let amount = try? Money.parse(line.amount), amount > 0 else { return nil }
            var cost: JSON = ["component": .string(line.component), "amount": .int(amount)]
            if !line.category.isEmpty { cost["categoryId"] = .string(line.category) }
            out.append(cost)
        }
        return out
    }

    private var chosen: Set<String> { replaces ?? Set(setup?.rows("estimates").map { $0.text("transactionId") } ?? []) }

    /// What the sheet answers: the costs and the estimates they replace, or the collapsed charge's ID.
    private var answers: [String: JSON]? {
        guard let setup else { return nil }
        if setup.text("shape") == "collapse" { return ["chargeId": .string(chargeId)] }
        guard let costs, !costs.isEmpty else { return nil }
        return ["costs": .array(costs), "replaces": JSON(chosen.sorted())]
    }

    var body: some View {
        let currency = store.currency
        NavigationStack {
            CompactForm {
                if let setup {
                    Section {
                        Text(amounts: String(localized: "A \(money(setup.long("gross"), currency)) payment for the installment due \(Money.date(setup.text("dueDate"))). It stays that amount and counts for that installment."))
                            .font(.subheadline)
                    }
                    if setup.text("shape") == "split" {
                        Section {
                            ForEach($lines) { $line in
                                VStack(alignment: .leading, spacing: 8) {
                                    // Removed with its own button, as a split line is (and by swiping).
                                    HStack(spacing: 8) {
                                        Picker("Charge type", selection: $line.component) {
                                            Text("Interest").tag("interest")
                                            Text("Fees").tag("fees")
                                            Text("Escrow").tag("escrow")
                                            Text("Other charges").tag("unclassified")
                                        }
                                        if lines.count > 1 {
                                            Button { lines.removeAll { $0.id == line.id } } label: {
                                                Image(systemName: "xmark.circle.fill").foregroundStyle(Color.urTertiary)
                                            }
                                            .buttonStyle(.borderless)
                                            .accessibilityLabel(Text("Remove line"))
                                        }
                                    }
                                    LabeledContent("Amount") {
                                        TextField(Money.editable(0), text: $line.amount).decimalKeyboard().multilineTextAlignment(.trailing).monospacedDigit()
                                            .privateAmount(line.amount, title: String(localized: "Amount"))
                                    }
                                    // A picker row as the others are: its chevron says it opens the categories.
                                    Button { picking = line.id } label: {
                                        HStack(spacing: 8) {
                                            PlanningPickerRow(icon: "tag", label: String(localized: "Category"), value: planningCategoryName(store.budget, line.category),
                                                              placeholder: String(localized: "The payment's category"))
                                            Spacer(minLength: 8)
                                            Image(systemName: "chevron.forward").font(.caption.weight(.bold)).foregroundStyle(Color.urTertiary)
                                                .accessibilityHidden(true)
                                        }
                                        .contentShape(Rectangle())
                                    }
                                    .buttonStyle(.plain)
                                }
                                .swipeActions {
                                    if lines.count > 1 {
                                        Button(role: .destructive) { lines.removeAll { $0.id == line.id } } label: { Label("Remove line", systemImage: "trash") }
                                    }
                                }
                            }
                            Button { lines.append(LoanCostLine(component: "fees")) } label: { Label("Add a line", systemImage: "plus") }
                            if costs == nil { FormErrorView(message: String(localized: "Enter amounts like 50 or 25.50.")) }
                        } header: {
                            Text("Interest and fees paid with it")
                        }
                        if !setup.rows("estimates").isEmpty {
                            Section {
                                ForEach(setup.rows("estimates").map { ($0.text("transactionId"), $0) }, id: \.0) { _, e in
                                    let id = e.text("transactionId")
                                    let amount = money(e.long("total"), currency)
                                    Toggle(isOn: Binding(get: { chosen.contains(id) }, set: { on in
                                        var next = chosen
                                        if on { next.insert(id) } else { next.remove(id) }
                                        replaces = next
                                    })) {
                                        Text(amounts: String(localized: "\(amount) estimated on \(Money.date(e.text("date")))"))
                                    }
                                }
                            } header: {
                                Text("Estimated charges these lines replace")
                            }
                        }
                    } else {
                        let lines = setup.rows("costLines")
                        let amount = money(setup.long("costTotal"), currency)
                        Section {
                            Text(amounts: String(localized: "Its \(lines.count) cost lines (\(amount)) become one charge on the loan, kept as the statement's record; the payment becomes one transfer.", locale: .app))
                                .font(.subheadline)
                        }
                    }
                    if let p = preview?["preview"], p.isObject {
                        let removed = p["section"]["transactions"].array.filter { $0["after"].isNull }.count
                        Section {
                            Text(amounts: String(localized: "Owed now: \(money(max(0, p.long("owedBefore")), currency)); after this change: \(money(max(0, p.long("owedAfter")), currency))"))
                            if removed > 0 { Text("\(removed) estimated charges are removed.") }
                        } header: {
                            Text("What changes")
                        }
                    }
                    if let previewError { FormErrorView(message: previewError) }
                } else if error == nil {
                    Section { ProgressRow() }
                }
                if let error { FormErrorView(message: error) }
            }
            .disabled(saving)
            .navigationTitle("Review payment lines")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits, saving: saving) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    SlowSpinner(busy: saving) {
                        Button("Save", action: save).fontWeight(.semibold).disabled(preview == nil || previewFor != previewKey)
                    }
                }
            }
            .navigationDestination(item: $picking) { id in
                CategoryPicker(title: String(localized: "Charge category"),
                               selected: lines.first { $0.id == id }?.category ?? "", includePayment: false) { picked in
                    if let index = lines.firstIndex(where: { $0.id == id }) { lines[index].category = picked }
                    picking = nil
                }
            }
        }
        .sheetDetents([.large])
        .notingEdits(edits, ["lines": .array(lines.map { ["component": .string($0.component), "amount": .string($0.amount), "category": .string($0.category)] }),
                             "replaces": replaces.map { JSON($0.sorted()) } ?? .null])
        .asksBeforeDiscarding(edits, saving: saving)
        .task(id: store.version) { await loadSetup() }
        .task(id: previewKey) { await loadPreview(previewKey) }
    }

    /// The answers and the budget's version: a change to either reads the preview again.
    private var previewKey: String { "\(store.version)|" + (answers.map { JSON.object($0).serialized() } ?? "") }

    private func loadSetup() async {
        do {
            let read = try await store.query("loanReshapeSetup", .object(base))
            if !Task.isCancelled { setup = read }
        } catch {
            if !Task.isCancelled { self.error = error.localizedDescription }
        }
    }

    private func loadPreview(_ key: String) async {
        guard let answers else { preview = nil; return }
        try? await Task.sleep(for: .milliseconds(150))
        if Task.isCancelled { return }
        var params = base
        for (key, value) in answers { params[key] = value }
        do {
            let read = try await store.query("loanReshapeSetup", .object(params))
            if Task.isCancelled { return }
            preview = read
            previewFor = key
            previewError = nil
        } catch {
            if Task.isCancelled { return }
            preview = nil
            previewError = error.localizedDescription
        }
    }

    private func save() {
        guard let setup, let answers else { return }
        var params: [String: JSON] = ["transactionId": .string(request.transactionId), "loanAccountId": .string(request.loanAccountId),
                                      "shape": setup["shape"]]
        for (key, value) in answers { params[key] = value }
        let done = setup.text("shape") == "split" ? String(localized: "Split the interest and fees out of the payment.")
            : String(localized: "Combined the payment's lines into one transfer.")
        attempt($error, saving: $saving) {
            try await store.committing("loanReshapePayment", .object(params))
            store.showToast(done, undo: true)
            dismiss()
        }
    }
}

// MARK: A lender's charge

/// A lender's charge on a planned loan that says no month (05's UnknownCharge review, 04's lender's
/// row with fees or escrow and no estimate to split from): the installment it belongs to, its
/// parts adding up to it, and the estimates it replaces, previewed by loanStatementSetup and
/// saved through loanRepairCharge's useStatement with brief 01's review (LoanReshape.tsx's LoanStatement).
struct LoanStatementSheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var request: LoanReshapeRequest

    @State private var due = ""
    @State private var setup: JSON?
    /// What the preview was read for: the answers and the budget as they were (as LoanReshapeSheet's).
    @State private var previewFor: String?
    @State private var preview: JSON?
    @State private var previewError: String?
    @State private var parts: [String: String] = ["interest": "", "fees": "", "escrow": "", "unclassified": ""]
    @State private var edits = FormEdits()
    @State private var replaces: Set<String>?
    @State private var error: String?
    @State private var saving = false

    private static let components: [(String, LocalizedStringKey)] = [("interest", "Interest"), ("fees", "Fees"), ("escrow", "Escrow"), ("unclassified", "Other charges")]

    private var base: [String: JSON] {
        var p: [String: JSON] = ["loanAccountId": .string(request.loanAccountId), "transactionId": .string(request.transactionId), "asOfDate": .string(Dates.today)]
        if !due.isEmpty { p["dueDate"] = .string(due) }
        return p
    }
    /// The typed parts, or nil when one doesn't read.
    private var values: [String: Int64]? {
        var out: [String: Int64] = [:]
        for (key, _) in Self.components {
            guard let value = LoanMath.plannerAmount(parts[key] ?? "") else { return nil }
            out[key] = value
        }
        return out
    }
    private var chosen: Set<String> { replaces ?? Set(setup?.rows("estimates").map { $0.text("transactionId") } ?? []) }
    private var answers: [String: JSON]? {
        guard let setup, let values, values.values.reduce(0, +) == setup.long("amount") else { return nil }
        var out = values.mapValues { JSON.int($0) }
        out["replaces"] = JSON(chosen.sorted())
        return out
    }
    /// The answers and the budget's version: a change to either reads the preview again.
    private var previewKey: String {
        "\(store.version)|" + (answers.map { JSON.object($0.merging(base) { a, _ in a }).serialized() } ?? "")
    }

    private static func title(_ component: String) -> String {
        switch component {
        case "interest": return String(localized: "Interest")
        case "fees": return String(localized: "Fees")
        case "escrow": return String(localized: "Escrow")
        default: return String(localized: "Other charges")
        }
    }

    var body: some View {
        let currency = store.currency
        NavigationStack {
            CompactForm {
                if let setup {
                    Section {
                        Text(amounts: String(localized: "A \(money(setup.long("amount"), currency)) charge on \(Money.date(setup.text("date"))). Choose the installment it belongs to and what it's made of."))
                            .font(.subheadline)
                        Picker("Installment", selection: Binding(get: { setup.text("dueDate") }, set: { due = $0; replaces = nil })) {
                            ForEach(setup["dueDates"].array.map(\.string), id: \.self) { Text("Due \(Money.date($0))").tag($0) }
                        }
                    }
                    Section {
                        ForEach(Self.components, id: \.0) { key, label in
                            LabeledContent(label) {
                                TextField(Money.editable(0), text: Binding(get: { parts[key] ?? "" }, set: { parts[key] = $0 }))
                                    .decimalKeyboard().multilineTextAlignment(.trailing).monospacedDigit()
                                    .privateAmount(parts[key] ?? "", title: Self.title(key))
                            }
                        }
                        if let values {
                            let total = values.values.reduce(0, +)
                            if total != setup.long("amount") {
                                Text(amounts: String(localized: "The parts add up to \(money(total, currency)) of the \(money(setup.long("amount"), currency)) charge.")).font(.footnote)
                            }
                        } else {
                            FormErrorView(message: String(localized: "Enter amounts like 50 or 25.50."))
                        }
                    }
                    if !setup.rows("estimates").isEmpty {
                        Section {
                            ForEach(setup.rows("estimates").map { ($0.text("transactionId"), $0) }, id: \.0) { id, e in
                                let amount = money(e.long("total"), currency)
                                Toggle(isOn: Binding(get: { chosen.contains(id) }, set: { on in
                                    var next = chosen
                                    if on { next.insert(id) } else { next.remove(id) }
                                    replaces = next
                                })) { Text(amounts: String(localized: "\(amount) estimated on \(Money.date(e.text("date")))")) }
                            }
                        } header: {
                            // The charge's parts, above: this sheet has no lines.
                            Text("Estimated charges these parts replace")
                        }
                    }
                    if let p = preview?["preview"], p.isObject {
                        Section {
                            Text(amounts: String(localized: "Owed now: \(money(max(0, p.long("owedBefore")), currency)); after this change: \(money(max(0, p.long("owedAfter")), currency))"))
                        } header: {
                            Text("What changes")
                        }
                    }
                    if let previewError { FormErrorView(message: previewError) }
                } else if error == nil {
                    Section { ProgressRow() }
                }
                if let error { FormErrorView(message: error) }
            }
            .disabled(saving)
            .navigationTitle("Split the lender's charge")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits, saving: saving) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    SlowSpinner(busy: saving) {
                        // Only on a preview of these answers and this budget: never an earlier one's.
                        Button("Save", action: save).fontWeight(.semibold).disabled(preview == nil || answers == nil || previewFor != previewKey)
                    }
                }
            }
        }
        .sheetDetents([.large])
        .notingEdits(edits, ["parts": .object(parts.mapValues(JSON.string)), "due": .string(due), "replaces": replaces.map { JSON($0.sorted()) } ?? .null])
        .asksBeforeDiscarding(edits, saving: saving)
        .task(id: "\(store.version):\(due)") {
            do {
                let read = try await store.query("loanStatementSetup", .object(base))
                if !Task.isCancelled { setup = read; error = nil }
            } catch {
                if !Task.isCancelled { self.error = error.localizedDescription }
            }
        }
        .task(id: previewKey) {
            let key = previewKey
            guard let answers else {
                preview = nil
                previewError = nil
                return
            }
            try? await Task.sleep(for: .milliseconds(150))
            if Task.isCancelled { return }
            do {
                let read = try await store.query("loanStatementSetup", .object(base.merging(answers) { _, b in b }))
                if Task.isCancelled { return }
                preview = read
                previewFor = key
                previewError = nil
            } catch {
                // Said, as the payment lines' preview says it: not a Save greyed with no reason.
                if Task.isCancelled { return }
                preview = nil
                previewError = error.localizedDescription
            }
        }
    }

    private func save() {
        guard let setup, let answers else { return }
        var params: [String: JSON] = ["loanAccountId": .string(request.loanAccountId), "dueDate": setup["dueDate"], "action": "useStatement",
                                      "transactionId": .string(request.transactionId)]
        for (key, value) in answers { params[key] = value }
        let done = String(localized: "Saved the lender's charge for the installment due \(Money.date(setup.text("dueDate"))).")
        attempt($error, saving: $saving) {
            try await store.committing("loanRepairCharge", .object(params))
            store.showToast(done, undo: true)
            dismiss()
        }
    }
}
