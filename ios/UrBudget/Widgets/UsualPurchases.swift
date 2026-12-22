import Foundation
import WidgetKit

extension BudgetStore {
    /// The app's one store. The app's screens hold it, and so does a widget's button that runs in
    /// the app's process, where there may be no window yet.
    static let live = BudgetStore()
}

/// The usual (docs/plans/2026-12-02-widgets.md, 8.4): the one widget that changes the budget. Its
/// buttons run here, in the app's own process, and save through the store as the editor does.
@MainActor
enum UsualPurchases {
    /// The same usual tapped again this soon after it was added is the first tap again, made before
    /// the widget could say "Added" (the app was still starting): not a second purchase.
    static let again: TimeInterval = 2

    /// The tap being carried out. The next waits for it, so two taps are never saved at once.
    private static var running: Task<Void, Never>?

    private static func inTurn(_ work: @escaping @MainActor () async -> Void) async {
        let earlier = running
        let task = Task { @MainActor in
            await earlier?.value
            await work()
        }
        running = task
        await task.value
    }

    /// Adds the purchase, dated today and uncleared, and tells the widget, which offers Undo. When
    /// it can't be saved (no budget open, its account or category gone), nothing is added and the
    /// widget offers the editor filled in instead.
    ///
    /// `subcategory` is the one the widget showed. It's saved only while the payee's own rule or
    /// saved default still gives exactly it under `category` (plan 3.6); changed, archived or gone
    /// since, the purchase is saved under the category alone, never under another subcategory.
    static func add(payee: String, amount: Int64, account: String, category: String, subcategory: String? = nil,
                    budgetKey: String? = nil, store supplied: BudgetStore? = nil) async {
        let store = supplied ?? .live
        await inTurn {
            if let last = WidgetPrefs.load().added, last.budgetKey == (budgetKey ?? store.budgetKey), last.failed != true, Date().timeIntervalSince1970 - last.at < again,
               last.payee == payee, last.amount == amount, last.accountId == account, last.categoryId == category { return }
            var added = UsualAdded(id: UUID().uuidString.lowercased(), payee: payee, amount: amount, at: 0, accountId: account, categoryId: category)
            do {
                try await open(store)
                guard (budgetKey ?? store.budgetKey) == store.budgetKey else { return }
                added.budgetKey = store.budgetKey
                guard amount > 0, let budget = store.budget, let found = budget.row("accounts", id: account), !found.flag("archived"),
                      let target = budget.row("categories", id: category), !target.flag("archived"), !target.flag("hidden") else {
                    throw AppError(String(localized: "Create or import a budget first."))
                }
                var line: JSON = ["categoryId": .string(category), "unassigned": false, "amount": .int(-amount)]
                if let child = await child(subcategory, payee: payee, account: account, category: category, store: store) {
                    line["subcategoryId"] = .string(child)
                }
                let record: JSON = ["id": .string(added.id), "date": .string(Dates.today), "accountId": .string(account),
                                    "payee": .string(payee), "memo": "", "amount": .int(-amount), "status": "uncleared",
                                    "approved": true, "flag": .null, "transferAccountId": .null, "transferStatus": .null,
                                    "splits": .array([line])]
                guard added.budgetKey == store.budgetKey else { return }
                try await store.saveTransaction(record)
            } catch {
                added.failed = true
            }
            // Undo is offered from when the widget can say so, not from the tap.
            added.at = Date().timeIntervalSince1970
            if let data = try? JSONEncoder().encode(added) { WidgetGroup.defaults.set(data, forKey: WidgetPrefs.Key.added) }
            await redraw(store)
        }
    }

    /// The subcategory to save: `intended` while the engine says the payee's configured pair still
    /// gives it (`widgetUsualChild`), else none. A read that fails saves none too.
    static func child(_ intended: String?, payee: String, account: String, category: String, store: BudgetStore) async -> String? {
        guard let intended, !intended.isEmpty else { return nil }
        let asked: JSON = ["payee": .string(payee), "categoryId": .string(category), "accountId": .string(account),
                           "subcategoryId": .string(intended)]
        let held = (try? await store.query("widgetUsualChild", asked))?["subcategoryId"].string ?? ""
        return held == intended ? held : nil
    }

    /// Removes the transaction a usual just added. If it can't, the widget goes on saying it was
    /// added, since it still is.
    static func undo(id: String, budgetKey: String? = nil, store supplied: BudgetStore? = nil) async {
        let store = supplied ?? .live
        await inTurn {
            do {
                try await open(store)
                guard store.budget != nil, (budgetKey ?? store.budgetKey) == store.budgetKey else { return }
                try await store.committingWorkflow(["type": "bulk", "operation": "delete", "ids": [.string(id)]])
                WidgetGroup.defaults.removeObject(forKey: WidgetPrefs.Key.added)
            } catch {
                return
            }
            await redraw(store)
        }
    }

    /// Started for a widget's button with no window yet: opens the budget as the app does at launch.
    private static func open(_ store: BudgetStore) async throws {
        guard store.budget == nil else { return }
        try await store.perform(showBusy: false) { ((), try await $0.start()) }
    }

    /// Only the app's own store feeds the widgets' file.
    private static func redraw(_ store: BudgetStore) async {
        guard store === BudgetStore.live else { return }
        await WidgetSync.refresh(store)
        WidgetCenter.shared.reloadTimelines(ofKind: "Usuals")
    }
}
