import Foundation

/// Payee rules are the bank names a payee goes by: a bank payee containing a rule's `match` is
/// the rule's payee. The rules run in the shared engine (workflows.rs), which also works out the
/// rule text to offer for some bank text (`payeeRuleSuggestion`, payee_rules/suggestion.rs).
enum BankNames {
    /// Bank text seen on a payee's transactions, with the rule text that would name it that payee.
    struct Seen: Hashable, Sendable {
        var raw: String
        var match: String
    }

    /// The bank texts a `payeeRuleSuggestion` read without `text` found on the payee's transactions.
    static func seen(_ read: JSON) -> [Seen] { read.rows("seen").map { Seen(raw: $0.text("text"), match: $0.text("match")) } }

    /// The bank text of a transaction from a bank file that was saved under a new payee, for a
    /// rule that would remember it (nil for a transfer, a transaction typed by hand, or an
    /// unchanged name).
    static func renamed(original: JSON?, payee: String, transfer: Bool) -> String? {
        guard let original, !transfer else { return nil }
        let raw = original.text("importedPayee")
        guard !raw.trimmingCharacters(in: .whitespaces).isEmpty, original.text("payee") != payee else { return nil }
        return raw
    }
}

extension BudgetStore {
    /// Offers to remember a renamed bank payee as a rule, when the engine finds rule text that
    /// would give `bankText` this payee from now on, then to rename earlier transactions with that
    /// bank text too, as the desktop's useLearnPayee does.
    func offerPayeeRule(payee: String, bankText: String) async {
        let name = payee.trimmingCharacters(in: .whitespaces)
        guard let read = try? await query("payeeRuleSuggestion", ["payee": .string(name), "text": .string(bankText)]), !read["match"].isNull else { return }
        let rule: JSON = ["id": .string(UUID().uuidString.lowercased()), "match": read["match"], "payee": .string(name), "categoryId": .null]
        let match = rule.text("match")
        showToast(String(localized: "Always use \(name) for bank payees with “\(match)”?"),
                  action: ToastAction(label: String(localized: "Add rule")) { self.addPayeeRule(rule) })
    }

    private func addPayeeRule(_ rule: JSON) {
        Task {
            do {
                // Saved through the engine, which checks the rule (payee_rules.rs, brief 03b).
                try await committingWorkflow(["type": "savePayeeRule", "rule": rule])
                let id = rule.text("id")
                // The engine's count, with the key Apply carries: a budget that moved on asks again.
                let found = try? await PayeeRulePreview.read(self, only: [id])
                if let found, found.count > 0 {
                    showToast(Self.applyRuleOffer(found.count),
                              action: ToastAction(label: String(localized: "Apply")) { self.reapplyPayeeRule(id, preview: found) })
                } else {
                    showToast(String(localized: "Rule added."), undo: true)
                }
            } catch {
                self.error = error.localizedDescription
            }
        }
    }

    private func reapplyPayeeRule(_ id: String, preview: PayeeRulePreview.Result) {
        workflow(["type": "reapplyPayeeRules", "ruleIds": JSON([id]), "confirmedPreviewKey": .string(preview.key)]) {
            self.showToast(Self.updatedText(preview.count), undo: true)
        }
    }

    /// "Rule added. Apply it to 3 earlier transactions too?", grouped from 1,000 as counts always were.
    private static func applyRuleOffer(_ count: Int) -> String {
        if count < 1000 { return String(localized: "Rule added. Apply it to \(count) earlier transactions too?", locale: .app) }
        let grouped = count.formatted(.number.locale(.app))
        return String(localized: "Rule added. Apply it to \(grouped) earlier transactions too?")
    }

    /// "Updated 3 transactions.", grouped from 1,000 as counts always were.
    private static func updatedText(_ count: Int) -> String {
        if count < 1000 { return String(localized: "Updated \(count) transactions.", locale: .app) }
        let grouped = count.formatted(.number.locale(.app))
        return String(localized: "Updated \(grouped) transactions.")
    }
}
