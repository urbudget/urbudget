import Foundation

/// The category an imported purchase gets, and why, as a review shows it (filing.rs, the desktop's
/// BankCategories.tsx, Android's Filing.kt). The engine finds what the same payee got before; this
/// only reads its answer beside what was chosen here and the payee's rule.
struct Filing: Equatable {
    /// Where the category on screen comes from.
    enum Origin { case chosen, rule, history, none }

    /// What the same payee's purchases got before (filing.rs `Suggestion`).
    struct Suggestion: Equatable {
        var category: String
        var child: String?
        /// Sure enough to use unless it's changed; otherwise it's offered, for a tap to take.
        var automatic: Bool
        var matches: Int
        var total: Int
        var price: Bool
        var account: Bool

        init?(_ json: JSON) {
            guard !json.text("categoryId").isEmpty else { return nil }
            category = json.text("categoryId")
            child = json.text("subcategoryId").isEmpty ? nil : json.text("subcategoryId")
            automatic = json.flag("automatic")
            matches = Int(json.long("matches"))
            total = Int(json.long("total"))
            price = json.flag("price")
            account = json.flag("account")
        }

        /// "Same as the last 6 times", "3 of the last 5 times · Similar amount".
        var reason: String {
            var parts = [total == 1 ? String(localized: "Same as last time")
                : matches == total ? String(localized: "Same as the last \(total) times", locale: .app)
                : String(localized: "\(matches.formatted(.number.locale(.app))) of the last \(total) times", locale: .app)]
            if price { parts.append(String(localized: "Similar amount")) }
            if account { parts.append(String(localized: "Same account")) }
            return ImportsText.line(parts)
        }

        var pick: JSON { Filing.pick(category, child) }
    }

    var origin: Origin
    var category = ""
    var child: String?
    /// Why it's that category; nil once it was chosen here.
    var reason: String?
    /// What past purchases suggest, while something else, or nothing, is chosen.
    var offer: Suggestion?

    /// `source`: the row, with the category its payee's rule gives; `pick`: the choice made here
    /// (its `categoryId` null when left without one); `suggests`: Suggest categories is on.
    init(source: JSON, suggestion: JSON, pick: JSON?, suggests: Bool) {
        let past = suggests ? Suggestion(suggestion) : nil
        if let pick {
            category = pick.text("categoryId")
            child = pick.text("subcategoryId").isEmpty ? nil : pick.text("subcategoryId")
            origin = category.isEmpty ? .none : .chosen
            offer = category.isEmpty ? past : nil
        } else if !source.text("categoryId").isEmpty {
            origin = .rule
            category = source.text("categoryId")
            child = source.text("subcategoryId").isEmpty ? nil : source.text("subcategoryId")
            reason = String(localized: "From your payee rule")
        } else if let past, past.automatic {
            origin = .history
            category = past.category
            child = past.child
            reason = past.reason
        } else {
            origin = .none
            offer = past
        }
    }

    /// A choice made here, as a review keeps it and the engine checks it.
    static func pick(_ category: String, _ child: String? = nil) -> JSON {
        ["source": "manual", "categoryId": category.isEmpty ? .null : .string(category), "subcategoryId": .text(orNull: child)]
    }

    /// The preference both reviews share, kept on this device: "rules" once suggestions are off.
    static let preference = "bankCategoryMode"
    static func suggests(_ mode: String) -> Bool { mode != "rules" }

    /// The edits that give each purchase its category, one for each category chosen.
    static func edits(_ chosen: [(id: String, filing: Filing)]) -> [JSON] {
        var order: [String] = [], ids: [String: [JSON]] = [:], sample: [String: Filing] = [:]
        for (id, filing) in chosen where !filing.category.isEmpty {
            let key = filing.category + "\u{0}" + (filing.child ?? "")
            if sample[key] == nil { order.append(key); sample[key] = filing }
            ids[key, default: []].append(.string(id))
        }
        return order.map { key in
            ["type": "bulk", "operation": "category", "onlyUncategorized": true, "ids": .array(ids[key] ?? []),
             "value": .string(sample[key]!.category), "subcategoryId": .text(orNull: sample[key]!.child)]
        }
    }
}
