import Foundation

/// A payee as the engine lists them (`payees`, payee_list.rs): how often and when it was last used,
/// its saved default category, and the category its latest one-line transaction used. A category
/// is "__rta" for Unassigned and empty for spending left without one.
struct PayeeInfo: Identifiable, Equatable, Sendable {
    var name: String
    var count: Int
    var last: String
    var lastUsed: String?
    var defaultCategory: String?
    var id: String { name }

    /// The engine's `payees` rows, most used first, then the names found only in split lines,
    /// schedules and rules.
    static func list(_ read: JSON) -> [PayeeInfo] {
        read.rows("payees").map { row in
            PayeeInfo(name: row.text("name"), count: Int(row.long("count")), last: row.text("last"),
                      lastUsed: row["lastUsed"].isNull ? nil : row.text("lastUsed"),
                      defaultCategory: row["defaultCategory"].isNull ? nil : row.text("defaultCategory"))
        }
    }
}

/// The budget's payees for the payee pickers, read from the engine once for each snapshot of the
/// open budget and kept while it stands, so every form opened on it lists them at once.
@MainActor enum PayeeList {
    private static let name = "payees.list"

    static func load(_ store: BudgetStore, keep pages: PageKeep = .shared) async throws -> [PayeeInfo] {
        let (owner, version) = (store.pageOwner, store.version)
        if let kept = pages.kept(name, scope: "", owner: owner, as: [PayeeInfo].self), kept.version == AnyHashable(version) { return kept.value }
        let list = PayeeInfo.list(try await store.query("payees"))
        if owner == store.pageOwner && version == store.version { pages.keep(name, scope: "", version: version, owner: owner, list) }
        return list
    }
}

/// The category a form fills in for a payee, and what the form did with it (B01, B04). The engine
/// works every suggestion out once per budget revision (`payeeChoices`, payee_choice.rs); the
/// transaction and schedule forms only look a payee up in it. A form keeps its category with where
/// it came from, so a suggestion nobody touched follows the payee (and clears when the new payee
/// has none) while a choice made on purpose stays: one picked, Unassigned picked, the record's own,
/// a split's lines, a widget's. Every step is checked against shared/fixtures/payee-choices.json,
/// as the desktop's and Android's are.
enum PayeeChoices {
    /// The account context the engine has suggestions for; off the budget and in a transfer there are none.
    static let budgetContext = "budget"

    /// A payee as the engine groups them (`workflows::normalize_payee`): letters and digits in lower
    /// case, anything else one space between words.
    static func normalize(_ text: String) -> String {
        var out = ""
        for scalar in text.unicodeScalars {
            let properties = scalar.properties
            let number = [.decimalNumber, .letterNumber, .otherNumber].contains(properties.generalCategory)
            if properties.isAlphabetic || number {
                out += properties.lowercaseMapping
            } else if !out.isEmpty && !out.hasSuffix(" ") {
                out += " "
            }
        }
        while out.hasSuffix(" ") { out.removeLast() }
        return out
    }

    /// The account's context: a transfer, off the budget (the engine's `accountView` says whether
    /// its money is in the budget), or the budget's.
    static func context(_ accounts: AccountsRead?, account: String, transfer: String) -> String {
        if !transfer.isEmpty { return "transfer" }
        if accounts?.account(account)?.onBudget == false { return "offBudget" }
        return budgetContext
    }

    static func key(_ context: String, _ direction: String, _ payee: String) -> String { "\(context)|\(direction)|\(normalize(payee))" }

    /// The engine's answer for one budget revision.
    struct Projection: Equatable {
        var json: JSON
        func find(_ key: String) -> JSON? {
            let parts = key.split(separator: "|", maxSplits: 2, omittingEmptySubsequences: false).map(String.init)
            guard parts.count == 3 else { return nil }
            let found = json["contexts"][parts[0]][parts[1]][parts[2]]
            return found.isObject ? found : nil
        }
    }

    /// The form's category ("" for none, Unassigned) and where it came from: none, suggested,
    /// manual, existing, split or preset.
    struct Choice: Equatable {
        var category = ""
        var provenance = "none"
        var subcategory: String?
        var key: String?
        var pending: String?
        var settled = false
        var childUnavailable = false

        var follows: Bool { provenance == "none" || provenance == "suggested" }

        /// What a checkpoint or a carried draft keeps.
        var draft: JSON {
            var d: JSON = ["categoryId": .string(category), "provenance": .string(provenance)]
            if let subcategory { d["subcategoryId"] = .string(subcategory) }
            if let key { d["key"] = .string(key) }
            return d
        }
    }

    private static func resolve(_ choices: Projection, _ key: String) -> Choice {
        guard let found = choices.find(key) else { return Choice(key: key) }
        let child = found.text("subcategoryId")
        return Choice(category: found.text("categoryId"), provenance: "suggested", subcategory: child.isEmpty ? nil : child, key: key,
                      settled: found.flag("settled"), childUnavailable: found.flag("childUnavailable"))
    }

    /// A payee committed (chosen, or about to be saved): an untouched suggestion follows it, or
    /// clears when it has none. Until the engine answers, the lookup waits.
    static func committed(_ c: Choice, _ key: String, _ choices: Projection?) -> Choice {
        guard c.follows else { var kept = c; kept.pending = nil; return kept }
        guard let choices else { var waiting = c; waiting.pending = key; return waiting }
        return resolve(choices, key)
    }

    /// The engine's answer settles the lookup still waiting, and nothing else: not one since
    /// replaced, nor after a choice made by hand.
    static func answered(_ c: Choice, _ key: String, _ choices: Projection) -> Choice {
        c.follows && c.pending == key ? resolve(choices, key) : c
    }

    /// The payee's text changed: what was being looked up no longer applies.
    static func typed(_ c: Choice) -> Choice { var kept = c; kept.pending = nil; return kept }

    /// Chosen by hand, even the category already showing: kept from then on. A clear is a choice too.
    static func picked(_ category: String, subcategory: String? = nil) -> Choice { Choice(category: category, provenance: "manual", subcategory: subcategory) }

    /// Brief 03b's save-time hint: the engine reads it once, keeps a payee rule from filling the category, and never stores it.
    static let keepCategory = "keepCategory"

    /// Whether a new single-line entry's category was cleared on purpose, so it's saved with ``keepCategory``: a rule may still rename the payee.
    static func clearedOnPurpose(_ c: Choice, isNew: Bool) -> Bool { isNew && c.provenance == "manual" && c.category.isEmpty }

    /// The direction, the account or a transfer changed: an untouched suggestion is looked up again
    /// for the payee committed last.
    static func reevaluated(_ c: Choice, _ key: String, _ choices: Projection?) -> Choice {
        guard c.follows, c.key != nil || c.pending != nil else { return c }
        return committed(c, key, choices)
    }

    /// Before saving, an untouched suggestion must answer the payee as it is now; without the
    /// engine's answer it can't, and isn't saved.
    static func saving(_ c: Choice, _ key: String, _ choices: Projection?) -> Choice {
        if !c.follows || (c.key == key && c.pending == nil) { return typed(c) }
        if let choices { return resolve(choices, key) }
        return Choice(key: key)
    }

    static func reset() -> Choice { Choice() }

    /// What a form opens with: a new record's preset (a widget's category), a saved record's own
    /// category (even none), or its split.
    /// What the form opens with: a new transaction's preset, a saved one's own category (even none)
    /// with its subcategory as it is (`ownChild`, even one that no longer holds, until changed), or its split.
    static func opening(isNew: Bool, splits: Int, own: String, preset: String = "", ownChild: String? = nil) -> Choice {
        if isNew { return preset.isEmpty ? Choice() : Choice(category: preset, provenance: "preset") }
        let child = ownChild.flatMap { $0.isEmpty ? nil : $0 }
        return splits > 1 ? Choice(provenance: "split") : Choice(category: own, provenance: "existing", subcategory: child)
    }

    /// One category again, after a split is taken back to one line: that line's, as chosen, with its subcategory.
    static func collapsed(isNew: Bool, _ category: String, subcategory: String? = nil) -> Choice {
        let child = subcategory.flatMap { $0.isEmpty ? nil : $0 }
        if !isNew { return Choice(category: category, provenance: "existing", subcategory: child) }
        return category.isEmpty ? Choice() : Choice(category: category, provenance: "manual", subcategory: child)
    }

    /// A kept draft. One from before choices had a source is taken as chosen on purpose when it has
    /// a category; an untouched suggestion is checked again once the engine answers.
    static func restored(_ d: JSON?) -> Choice {
        let category = d?.text("categoryId") ?? ""
        let provenance = d?.text("provenance") ?? ""
        let key = d?.text("key") ?? ""
        let child = d?.text("subcategoryId") ?? ""
        let manual = category.isEmpty ? Choice() : Choice(category: category, provenance: "manual")
        if provenance.isEmpty { return manual }
        if provenance == "suggested" && !key.isEmpty {
            return Choice(category: category, provenance: provenance, subcategory: child.isEmpty ? nil : child, key: key, pending: key)
        }
        if provenance == "none" || provenance == "suggested" { return manual }
        return Choice(category: category, provenance: provenance, subcategory: child.isEmpty ? nil : child)
    }
}

/// A split line's identity when lines are rewritten (A16): the fields that belong to one saved line
/// only, which a new line never copies and a line taken away takes with it.
enum SplitIdentity {
    /// A saved line's own fields with the category chosen; another parent drops the old one's detail.
    /// The saved line's subcategory while `category` is still its own, else none.
    static func child(_ original: JSON?, category: String) -> String? {
        let now = category.isEmpty || category == Unassigned ? "" : category
        guard let original, original.text("categoryId") == now else { return nil }
        let id = original.text("subcategoryId")
        return id.isEmpty ? nil : id
    }

    /// `line` with `subcategory` as its subcategory, or none.
    static func withChild(_ line: JSON, _ subcategory: String?) -> JSON {
        var line = line
        if let subcategory, !subcategory.isEmpty { line["subcategoryId"] = .string(subcategory) } else { line.remove("subcategoryId") }
        return line
    }

    static func kept(_ original: JSON?, category: String) -> JSON {
        var line = original ?? [:]
        if !line.isObject { line = [:] }
        let now = category.isEmpty || category == Unassigned ? "" : category
        if line.has("subcategoryId") && line.text("categoryId") != now { line.remove("subcategoryId") }
        return line
    }

    /// The one line left when a split goes back to one category: the saved line it is (none for a
    /// new line), with its memo.
    static func surviving(original: JSON, memo: String) -> JSON? {
        if original.object.isEmpty && memo.isEmpty { return nil }
        var line = original.isObject ? original : [:]
        if !memo.isEmpty || line.has("memo") { line["memo"] = .string(memo) }
        return line
    }
}

extension PayeeChoices {
    /// The engine's suggestions for the budget on screen, or nil when it couldn't answer or the
    /// budget moved on while it worked (the caller's task, keyed by the store's version, asks again).
    @MainActor static func fetch(_ store: BudgetStore) async -> Projection? {
        guard store.budget != nil, let answer = try? await store.query("payeeChoices"), !Task.isCancelled else { return nil }
        return Projection(json: answer)
    }
}
