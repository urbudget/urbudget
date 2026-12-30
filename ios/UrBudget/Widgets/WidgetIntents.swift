import ActivityKit
import AppIntents
import Foundation

// Shared by the app and the widget extension: the categories, groups and accounts a widget can be
// set to show (read from the file the app writes for the widgets), the widgets' settings, the
// keypad's keys, The usual's buttons, the New transaction control's action, and a shopping run's
// Live Activity.

/// A category of the open budget, as a widget's settings offer it.
struct CategoryEntity: AppEntity, Identifiable {
    static var typeDisplayRepresentation = TypeDisplayRepresentation(name: LocalizedStringResource("Category"))
    static var defaultQuery = CategoryQuery()

    var id: String
    var name: String
    var group: String

    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: LocalizedStringResource(stringLiteral: name), subtitle: LocalizedStringResource(stringLiteral: group))
    }
}

struct CategoryQuery: EntityQuery {
    private var categories: [WidgetSnapshot.Category] { WidgetGroup.read()?.snapshot?.ordinary ?? [] }

    func entities(for identifiers: [CategoryEntity.ID]) async throws -> [CategoryEntity] {
        let known = Dictionary(categories.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        return identifiers.compactMap { known[$0] }.map { CategoryEntity(id: $0.id, name: $0.name, group: $0.group) }
    }

    func suggestedEntities() async throws -> [CategoryEntity] {
        categories.map { CategoryEntity(id: $0.id, name: $0.name, group: $0.group) }
    }
}

/// A category group, for Envelopes set to one group.
struct GroupEntity: AppEntity, Identifiable {
    static var typeDisplayRepresentation = TypeDisplayRepresentation(name: LocalizedStringResource("Group"))
    static var defaultQuery = GroupQuery()

    var id: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: LocalizedStringResource(stringLiteral: id)) }
}

struct GroupQuery: EntityQuery {
    private var groups: [String] {
        var seen: [String] = []
        for category in WidgetGroup.read()?.snapshot?.ordinary ?? [] where !seen.contains(category.group) { seen.append(category.group) }
        return seen
    }

    func entities(for identifiers: [GroupEntity.ID]) async throws -> [GroupEntity] {
        identifiers.filter(groups.contains).map(GroupEntity.init(id:))
    }

    func suggestedEntities() async throws -> [GroupEntity] { groups.map(GroupEntity.init(id:)) }
}

/// Left to spend's setting: a category, or the one bought from most this month.
struct LeftToSpendIntent: WidgetConfigurationIntent {
    static var title = LocalizedStringResource("Left to spend")
    static var description = IntentDescription(LocalizedStringResource("Choose the category to watch."))

    @Parameter(title: LocalizedStringResource("Category"),
               description: LocalizedStringResource("Leave empty for the category you buy from most this month."))
    var category: CategoryEntity?
}

enum EnvelopesShowOption: String, AppEnum {
    case attention, pinned, group

    static var typeDisplayRepresentation = TypeDisplayRepresentation(name: LocalizedStringResource("Show"))
    static var caseDisplayRepresentations: [EnvelopesShowOption: DisplayRepresentation] = [
        .attention: DisplayRepresentation(title: LocalizedStringResource("Needs attention first")),
        .pinned: DisplayRepresentation(title: LocalizedStringResource("Categories I choose")),
        .group: DisplayRepresentation(title: LocalizedStringResource("One group")),
    ]

    var show: EnvelopesShow { EnvelopesShow(rawValue: rawValue) ?? .attention }
}

/// Envelopes' settings: what needs attention first, chosen categories, or one group.
struct EnvelopesIntent: WidgetConfigurationIntent {
    static var title = LocalizedStringResource("Envelopes")
    static var description = IntentDescription(LocalizedStringResource("Choose which categories to show."))

    @Parameter(title: LocalizedStringResource("Show"), default: .attention)
    var show: EnvelopesShowOption

    @Parameter(title: LocalizedStringResource("Categories"), size: 6)
    var categories: [CategoryEntity]?

    @Parameter(title: LocalizedStringResource("Group"))
    var group: GroupEntity?

    static var parameterSummary: some ParameterSummary {
        When(\EnvelopesIntent.$show, .equalTo, .pinned) {
            Summary("\(\.$show) \(\.$categories)")
        } otherwise: {
            When(\EnvelopesIntent.$show, .equalTo, .group) {
                Summary("\(\.$show) \(\.$group)")
            } otherwise: {
                Summary("\(\.$show)")
            }
        }
    }
}

/// Goal's setting: a category, or the target nearest done.
struct GoalIntent: WidgetConfigurationIntent {
    static var title = LocalizedStringResource("Target")
    static var description = IntentDescription(LocalizedStringResource("Choose the category whose target to watch."))

    @Parameter(title: LocalizedStringResource("Category"),
               description: LocalizedStringResource("Leave empty for the target nearest done."))
    var category: CategoryEntity?
}

enum SafeShowOption: String, AppEnum {
    case everyday, pinned, group

    static var typeDisplayRepresentation = TypeDisplayRepresentation(name: LocalizedStringResource("Show"))
    static var caseDisplayRepresentations: [SafeShowOption: DisplayRepresentation] = [
        .everyday: DisplayRepresentation(title: LocalizedStringResource("Everyday spending")),
        .pinned: DisplayRepresentation(title: LocalizedStringResource("Categories I choose")),
        .group: DisplayRepresentation(title: LocalizedStringResource("One group")),
    ]

    var show: SafeShow { SafeShow(rawValue: rawValue) ?? .everyday }
}

/// Safe to spend's settings: the everyday categories, chosen ones, or one group.
struct SafeToSpendIntent: WidgetConfigurationIntent {
    static var title = LocalizedStringResource("Safe to spend")
    static var description = IntentDescription(LocalizedStringResource("Choose which categories count."))

    @Parameter(title: LocalizedStringResource("Show"), default: .everyday)
    var show: SafeShowOption

    @Parameter(title: LocalizedStringResource("Categories"))
    var categories: [CategoryEntity]?

    @Parameter(title: LocalizedStringResource("Group"))
    var group: GroupEntity?

    static var parameterSummary: some ParameterSummary {
        When(\SafeToSpendIntent.$show, .equalTo, .pinned) {
            Summary("\(\.$show) \(\.$categories)")
        } otherwise: {
            When(\SafeToSpendIntent.$show, .equalTo, .group) {
                Summary("\(\.$show) \(\.$group)")
            } otherwise: {
                Summary("\(\.$show)")
            }
        }
    }
}

/// An account of the open budget, as the Accounts widget's settings offer it.
struct AccountEntity: AppEntity, Identifiable {
    static var typeDisplayRepresentation = TypeDisplayRepresentation(name: LocalizedStringResource("Account"))
    static var defaultQuery = AccountQuery()

    var id: String
    var name: String

    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: LocalizedStringResource(stringLiteral: name)) }
}

struct AccountQuery: EntityQuery {
    private var accounts: [WidgetSnapshot.Account] { WidgetGroup.read()?.snapshot?.accounts ?? [] }

    func entities(for identifiers: [AccountEntity.ID]) async throws -> [AccountEntity] {
        let known = Dictionary(accounts.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        return identifiers.compactMap { known[$0] }.map { AccountEntity(id: $0.id, name: $0.name) }
    }

    func suggestedEntities() async throws -> [AccountEntity] {
        accounts.map { AccountEntity(id: $0.id, name: $0.name) }
    }
}

/// Accounts' setting: the account its small size shows.
struct AccountsIntent: WidgetConfigurationIntent {
    static var title = LocalizedStringResource("Accounts")
    static var description = IntentDescription(LocalizedStringResource("Choose the account the small widget shows."))

    @Parameter(title: LocalizedStringResource("Account"),
               description: LocalizedStringResource("Leave empty for your first cash account."))
    var account: AccountEntity?
}

/// A key of the keypad widget: adds to the amount it keeps in the widgets' settings, which the
/// widget then draws. Nothing reaches the budget until Add opens the editor.
struct KeypadKeyIntent: AppIntent {
    static var title = LocalizedStringResource("Keypad key")
    static var isDiscoverable = false

    @Parameter(title: LocalizedStringResource("Key"))
    var key: String

    init() {}

    @Parameter(title: LocalizedStringResource("Currency"))
    var currency: String?

    init(key: String, currency: String) {
        self.key = key
        self.currency = currency
    }

    func perform() async throws -> some IntentResult {
        let defaults = WidgetGroup.defaults
        let code = currency ?? WidgetGroup.read()?.format.currency ?? ""
        defaults.set(KeypadText.press(key, on: defaults.string(forKey: WidgetPrefs.Key.keypad) ?? "", currency: code),
                     forKey: WidgetPrefs.Key.keypad)
        return .result()
    }
}

/// A button of The usual: adds that purchase, dated today. A Live Activity intent runs in the
/// app's own process, so the transaction is saved by the app as the editor saves one, never by
/// the widget (the plan's 8.4).
struct AddUsualIntent: LiveActivityIntent {
    static var title = LocalizedStringResource("Add a usual purchase")
    static var isDiscoverable = false

    @Parameter(title: LocalizedStringResource("Payee"))
    var payee: String

    /// Cents.
    @Parameter(title: LocalizedStringResource("Amount"))
    var amount: Int

    @Parameter(title: LocalizedStringResource("Account"))
    var account: String

    @Parameter(title: LocalizedStringResource("Category"))
    var category: String

    /// The subcategory the widget showed under `category`, which the app checks again before
    /// saving it; none for the category alone.
    @Parameter(title: LocalizedStringResource("Subcategory"))
    var subcategory: String?

    init() {}

    @Parameter(title: LocalizedStringResource("Budget"))
    var budgetKey: String?

    init(_ usual: WidgetSnapshot.Usual, budgetKey: String?) {
        self.budgetKey = budgetKey
        payee = usual.payee
        amount = Int(usual.amount)
        account = usual.accountId
        category = usual.categoryId
        subcategory = usual.subcategoryId
    }

    @MainActor
    func perform() async throws -> some IntentResult {
        #if !WIDGET_EXTENSION
        // A widget drawn before the update has no budget key: the open budget, as then. Its
        // account and category must still be there for anything to be added.
        await UsualPurchases.add(payee: payee, amount: Int64(amount), account: account, category: category,
                                 subcategory: subcategory, budgetKey: budgetKey)
        #endif
        return .result()
    }
}

/// Undo on The usual: removes the transaction it just added, by its id.
struct UndoUsualIntent: LiveActivityIntent {
    static var title = LocalizedStringResource("Undo a usual purchase")
    static var isDiscoverable = false

    @Parameter(title: LocalizedStringResource("Transaction"))
    var id: String

    init() {}

    @Parameter(title: LocalizedStringResource("Budget"))
    var budgetKey: String?

    init(id: String, budgetKey: String?) { self.id = id; self.budgetKey = budgetKey }

    @MainActor
    func perform() async throws -> some IntentResult {
        #if !WIDGET_EXTENSION
        await UsualPurchases.undo(id: id, budgetKey: budgetKey)
        #endif
        return .result()
    }
}

/// The New transaction control (Control Center, the Lock Screen and the Action button): opens
/// the app on a new transaction.
struct NewTransactionControlIntent: AppIntent {
    static var title = LocalizedStringResource("New transaction")
    static var description = IntentDescription(LocalizedStringResource("Opens UrBudget on a new transaction."))
    static var openAppWhenRun = true
    static var isDiscoverable = false

    @MainActor
    func perform() async throws -> some IntentResult {
        #if !WIDGET_EXTENSION
        AppActions.shared.pending = .newTransaction
        #endif
        return .result()
    }
}

/// End on a shopping run's Live Activity: ends the run without opening the app. A Live Activity
/// intent runs in the app's process, where the activity was started.
struct EndShoppingRunIntent: LiveActivityIntent {
    static var title = LocalizedStringResource("End the shopping run")
    static var isDiscoverable = false

    func perform() async throws -> some IntentResult {
        for activity in Activity<ShoppingRunAttributes>.activities {
            await activity.end(nil, dismissalPolicy: .immediate)
        }
        return .result()
    }
}

/// A shopping run: what's left in a category while you shop, on the Lock Screen and in the
/// Dynamic Island. The app formats the amounts, so the extension needs no budget. It follows
/// Settings › Widgets' two privacy switches as the widgets do (`ShoppingRuns.content`).
struct ShoppingRunAttributes: ActivityAttributes {
    struct ContentState: Codable, Hashable {
        /// What's left, and what was assigned, as the app writes amounts. Neither with "Show
        /// colours without amounts": the run then carries no figure at all, so the system never
        /// holds one.
        var left: String?
        var assigned: String?
        /// The spent share, 0–1.
        var spent: Double
        var over: Bool
        /// "Hide amounts while locked": the figures are privacy-sensitive, which the system hides
        /// on the Lock Screen and in StandBy until the device is unlocked.
        var hideLocked = true
        /// How the category stands, said in place of the figures when there are none.
        var standing = Standing.left

        enum Standing: String, Codable, Hashable {
            /// Money left to spend.
            case left
            /// All of it spent, none over.
            case spent
            /// Nothing assigned, nothing spent.
            case empty
            /// Spent more than it had.
            case over
        }

        enum CodingKeys: String, CodingKey { case left, assigned, spent, over, hideLocked, standing }
    }

    var categoryId: String
    var categoryName: String
    var language: String
    var startedAt: Date
    var budgetKey: String? = nil

    /// How long a run lasts before it ends itself.
    static let length: TimeInterval = 2 * 3600
}

extension ShoppingRunAttributes.ContentState {
    /// A run an earlier app started has neither switch in its state: its figures stay hidden while
    /// the device is locked, as the setting's default has it.
    init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        left = try values.decodeIfPresent(String.self, forKey: .left)
        assigned = try values.decodeIfPresent(String.self, forKey: .assigned)
        spent = try values.decode(Double.self, forKey: .spent)
        over = try values.decode(Bool.self, forKey: .over)
        hideLocked = try values.decodeIfPresent(Bool.self, forKey: .hideLocked) ?? true
        standing = (try? values.decodeIfPresent(Standing.self, forKey: .standing)) ?? (over ? .over : .left)
    }

    // What each presentation shows, decided here once so the Lock Screen, StandBy and the Dynamic
    // Island follow the same rules (WidgetViews.swift draws them).

    /// Its figures are hidden while the device is locked: every view that shows one marks it
    /// privacy-sensitive.
    var sensitive: Bool { hideLocked && left != nil }

    /// The large line on the Lock Screen and in the expanded Dynamic Island: what's left, or how
    /// the category stands when the run shows no figures.
    enum Headline: Equatable {
        case amount(String)
        case standing(Standing)
    }

    var headline: Headline { left.map(Headline.amount) ?? .standing(standing) }

    /// The words under it: what was assigned, Ended once a run has outlived its stale date, or
    /// nothing without figures.
    enum Caption: Equatable {
        case leftOf(String)
        case ended
        case none
    }

    func caption(stale: Bool) -> Caption {
        if stale { return .ended }
        return assigned.map(Caption.leftOf) ?? .none
    }

    /// The compact Dynamic Island's trailing side: what's left, or the spent share as a ring.
    enum Compact: Equatable {
        case amount(String)
        case ring(Double)
    }

    var compact: Compact { left.map(Compact.amount) ?? .ring(min(1, max(0, spent))) }
}
