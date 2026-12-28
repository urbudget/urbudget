import AppIntents
import SwiftUI
import UIKit
import UserNotifications

/// Something asked of the app from outside it: the Home Screen quick action, or Siri, Spotlight,
/// the Action button and Shortcuts through the app's shortcut. The root view carries it out.
@MainActor @Observable
final class AppActions {
    enum Action: Equatable {
        case newTransaction
        /// A transaction to open as it is: a row of the Recent widget.
        case transaction(String)
    }

    static let shared = AppActions()
    static let newTransactionType = "app.urbudget.newTransaction"

    /// The action waiting for the app's screens, cleared once one takes it.
    var pending: Action?

    /// The weekly check-in, asked for by its reminder or by Help: the tabs go to Budget, which
    /// opens it and clears this.
    var checkin: UUID?

    /// A budget was just opened by name from a page over the tabs (Shared budgets): that page's
    /// sheet closes and the tabs go to Budget, so the person lands in it.
    var openedBudget: UUID?

    /// Where a card of the assistant asks the app to go as its sheet closes: the Transactions
    /// tab showing some transactions alone, or else the Budget tab on a month with the card's
    /// categories marked, or else a page of the app as the service names them (`page`), with the
    /// account whose transactions to open there. Each is its own, so asking for the same place
    /// again goes there again.
    struct Destination: Equatable {
        var id = UUID()
        var month = ""
        var transactions: [String] = []
        var categories: [String] = []
        var page = ""
        var account = ""

        /// Which part of the app it's in. A page this version doesn't know is Budget.
        enum Part: Equatable { case budget, plan, transactions, accounts, reports, more(String) }

        var part: Part {
            if !transactions.isEmpty { return .transactions }
            guard categories.isEmpty else { return .budget }
            if let more = AppActions.morePage(page) { return .more(more) }
            switch page {
            case "plan": return .plan
            case "transactions": return .transactions
            case "accounts": return .accounts
            case "reports": return .reports
            default: return .budget
            }
        }
    }

    /// Plan ahead, asked for by a card of the assistant: the tabs go to Budget, which opens it
    /// and clears this.
    var plan: UUID?

    /// The More page a page of the service's is here, by the key `MoreView` opens it with; nil
    /// for one that is a tab, or that this app doesn't have (Bank messages is Android's).
    nonisolated static func morePage(_ page: String) -> String? {
        switch page {
        case "scheduled": return "schedules"
        case "payees": return "payees"
        case "loans": return "loans"
        case "investments": return "brokers"
        case "bankConnections": return "banks"
        case "library": return "library"
        case "sync": return "sync"
        case "settings": return "settings"
        case "learn": return "learn"
        default: return nil
        }
    }

    /// A page for More to open, asked for by a card of the assistant. Each is its own, so asking
    /// for the page that's open goes back to it.
    struct MoreRequest: Equatable {
        var id = UUID()
        var page: String
    }
    var moreRequest: MoreRequest?

    /// The place waiting for the tabs to go to, cleared once they have.
    var destination: Destination?
    /// Categories for the Budget tab to mark and bring into view ("Show in the budget"), taken
    /// once: the tab clears it when it has.
    struct Marking: Equatable {
        var id = UUID()
        var categories: Set<String>
    }
    var marking: Marking?
    /// A request for the assistant from a message over the tabs (an import's "Categorize with
    /// the assistant"): the tabs open the assistant with it, and clear it when it closes.
    var asking: AssistantRequest?

    /// The assistant open beside the app on a wide window. Each opening is its own, so a new
    /// request starts in a panel made for it.
    struct Panel: Identifiable {
        let id = UUID()
        var request: AssistantRequest?
    }

    /// The More page open (by the key the assistant knows it by), for the assistant beside the
    /// app to be told where it is; nil on More's own list.
    var morePlace: String?

    /// The assistant beside the app, or nil while it's closed (or open as a sheet).
    var panel: Panel?
    /// Whether the window has room for the assistant beside the app, as the tabs measure it.
    var besideFits = false

    /// Opens the assistant beside the app where it fits, and says whether it did; where it
    /// doesn't, the screen that asked presents it as a sheet.
    func openBeside(_ request: AssistantRequest?) -> Bool {
        guard besideFits else { return false }
        panel = Panel(request: request)
        return true
    }

    /// What a new transaction opens with when a widget asked for it: a payee used often, with its
    /// category and account. Taken with `pending`.
    struct NewTransaction: Equatable {
        var payee = ""
        var category = ""
        var account = ""
        /// Cents typed on the keypad widget, for the editor to open with.
        var amount: Int64 = 0
    }
    var newTransaction = NewTransaction()

    /// A widget's link (`urbudget://open/…`), for the tabs to go to. Each is its own, so the same
    /// link tapped again goes there again.
    struct Link: Equatable {
        var id = UUID()
        var route: WidgetRoute
    }
    var link: Link?

    /// What Budget opens for a widget's link: a category, Cover overspending or Assign for one,
    /// or the Unassigned sheet. Budget clears it once it has.
    var budgetRequest: Link?

    /// What the assistant opens with for a link to it. A question is sent as it's tapped only
    /// when the link carries this install's key, as this app's own widgets' do (`WidgetLinkKey`).
    /// Any other app or a web page can open such a link too: its words then wait in the field,
    /// for the person to send or not.
    static func assistantRequest(ask: String, thread: String, receipt: Bool, key: String,
                                 defaults: UserDefaults = WidgetGroup.defaults) -> AssistantRequest {
        AssistantRequest(text: ask, send: !ask.isEmpty && WidgetLinkKey.matches(key, defaults), thread: thread, receipt: receipt)
    }

    /// Takes a widget's link; false for any other (a sync code's).
    @discardableResult
    func open(_ url: URL) -> Bool {
        guard let route = WidgetRoute(url) else { return false }
        if case .new(let payee, let category, let account, let amount) = route {
            newTransaction = NewTransaction(payee: payee, category: category, account: account, amount: amount)
            pending = .newTransaction
            // The keypad widget's amount has come with it: the widget starts again from nothing.
            if amount > 0 { KeypadAmount.clear() }
        } else if case .transaction(let id) = route {
            pending = .transaction(id)
        } else {
            link = Link(route: route)
        }
        return true
    }

    @discardableResult
    func handle(_ item: UIApplicationShortcutItem) -> Bool {
        guard item.type == Self.newTransactionType else { return false }
        newTransaction = NewTransaction()
        pending = .newTransaction
        return true
    }
}

/// "Add a transaction": opens UrBudget on a new transaction.
struct AddTransactionIntent: AppIntent {
    static var title: LocalizedStringResource = "Add a transaction"
    static var description = IntentDescription("Opens UrBudget on a new transaction.")
    static var openAppWhenRun = true

    @MainActor
    func perform() async throws -> some IntentResult {
        AppActions.shared.newTransaction = .init()
        AppActions.shared.pending = .newTransaction
        return .result()
    }
}

struct UrBudgetShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(intent: AddTransactionIntent(),
                    phrases: ["Add a transaction in \(.applicationName)", "New \(.applicationName) transaction"],
                    shortTitle: "Add transaction", systemImageName: "plus.circle")
    }
}

/// Hands the Home Screen quick action to `AppActions`, at launch and while the app runs.
final class AppDelegate: NSObject, UIApplicationDelegate {
    func application(_ application: UIApplication, didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        MainActor.assumeIsolated {
            SyncBackground.register()
            WidgetBackground.register()
        }
        // The weekly check-in's reminder opens the check-in and a bill's opens Scheduled, even when it starts the app.
        UNUserNotificationCenter.current().delegate = self
        return true
    }

    /// An iPhone stays upright; an unfolded Duo, and an iPad, turn with the hand (`FoldOrientation`).
    func application(_ application: UIApplication, supportedInterfaceOrientationsFor window: UIWindow?) -> UIInterfaceOrientationMask {
        MainActor.assumeIsolated { FoldOrientation.mask }
    }

    func application(_ application: UIApplication, configurationForConnecting session: UISceneSession,
                     options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        if let item = options.shortcutItem { MainActor.assumeIsolated { _ = AppActions.shared.handle(item) } }
        let configuration = UISceneConfiguration(name: nil, sessionRole: session.role)
        configuration.delegateClass = QuickActionSceneDelegate.self
        return configuration
    }
}

extension AppDelegate: UNUserNotificationCenterDelegate {
    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
                                            withCompletionHandler completionHandler: @escaping () -> Void) {
        if response.notification.request.identifier == GuideReminder.id {
            Task { @MainActor in AppActions.shared.checkin = UUID() }
        } else if response.notification.request.identifier.hasPrefix(BillReminders.prefix) {
            Task { @MainActor in AppActions.shared.destination = AppActions.Destination(page: "scheduled") }
        }
        completionHandler()
    }

    /// With the app open, the reminder still shows.
    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification,
                                            withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void) {
        completionHandler([.banner, .list, .sound])
    }
}

final class QuickActionSceneDelegate: NSObject, UIWindowSceneDelegate {
    func windowScene(_ windowScene: UIWindowScene, performActionFor shortcutItem: UIApplicationShortcutItem,
                     completionHandler: @escaping (Bool) -> Void) {
        completionHandler(MainActor.assumeIsolated { AppActions.shared.handle(shortcutItem) })
    }
}
