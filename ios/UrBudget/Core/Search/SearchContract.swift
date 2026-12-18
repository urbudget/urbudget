import Foundation

// Search UrBudget (Request 57): the engine's wire contract, version 2, as iOS sends and reads it.
// docs/plans/2026-12-17-search-review/contract.md is the prose; the Rust types in
// crates/urbudget-core/src/search/contract.rs are the source of truth. Every key is camelCase, as
// Rust's serde writes it: Rust leaves empty lists, false flags and absent options out, so every
// such field here has a default when it's missing.
//
// The engine never formats money and never routes by a label: amounts are integer hundredths the
// client formats and masks, and every result opens through a registered destination key.

enum SearchContract {
    /// `CONTRACT_VERSION`: sent with `search_open`; a mismatch is refused with `SEARCH_VERSION:`.
    static let version = 2
    /// Rows a group shows in All before it's expanded (`ALL_GROUP_ROWS`).
    static let allGroupRows = 3

    /// The untranslated error prefixes the search commands return (`contract::errors`).
    enum Failure: Equatable {
        /// `SEARCH_NO_SESSION:` open a new session.
        case noSession
        /// `SEARCH_STALE_REQUEST:` drop the reply.
        case staleRequest
        /// `SEARCH_STALE_CONTEXT:` the budget identity differs from the prepared one: refresh.
        case staleContext
        /// `SEARCH_VERSION:` the contract differs.
        case version
        /// `SEARCH_BAD_DESTINATION:` arguments don't fit the key's spec (a bug).
        case badDestination
        /// The engine this build links has no search commands yet ("Unknown native service command").
        case unsupported
        /// Anything else: a read failed.
        case other

        init(_ error: Error) {
            let text = error.localizedDescription
            if text.hasPrefix("SEARCH_NO_SESSION:") { self = .noSession }
            else if text.hasPrefix("SEARCH_STALE_REQUEST:") { self = .staleRequest }
            else if text.hasPrefix("SEARCH_STALE_CONTEXT:") { self = .staleContext }
            else if text.hasPrefix("SEARCH_VERSION:") { self = .version }
            else if text.hasPrefix("SEARCH_BAD_DESTINATION:") { self = .badDestination }
            else if text.hasPrefix("Unknown native service command") { self = .unsupported }
            else { self = .other }
        }
    }
}

// MARK: - Defaults for fields Rust leaves out

/// A list Rust leaves out while empty (`skip_serializing_if = "Vec::is_empty"`): read as empty
/// when missing, and left out again when empty.
@propertyWrapper
struct OrEmpty<Value: Codable & Hashable & EmptyDefault>: Codable, Hashable {
    var wrappedValue: Value
    init(wrappedValue: Value = Value()) { self.wrappedValue = wrappedValue }
    init(from decoder: Decoder) throws { wrappedValue = try decoder.singleValueContainer().decode(Value.self) }
    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(wrappedValue)
    }
}

/// A collection with an empty value: a list, a map.
protocol EmptyDefault {
    init()
    var isEmpty: Bool { get }
}
extension Array: EmptyDefault {}
extension Dictionary: EmptyDefault {}

/// A flag Rust leaves out while false (`skip_serializing_if = "std::ops::Not::not"`).
@propertyWrapper
struct OrFalse: Codable, Hashable {
    var wrappedValue: Bool
    init(wrappedValue: Bool = false) { self.wrappedValue = wrappedValue }
    init(from decoder: Decoder) throws { wrappedValue = try decoder.singleValueContainer().decode(Bool.self) }
    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(wrappedValue)
    }
}

/// A number with a serde default of 0.
@propertyWrapper
struct OrZero: Codable, Hashable {
    var wrappedValue: Int
    init(wrappedValue: Int = 0) { self.wrappedValue = wrappedValue }
    init(from decoder: Decoder) throws { wrappedValue = try decoder.singleValueContainer().decode(Int.self) }
    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(wrappedValue)
    }
}

extension KeyedDecodingContainer {
    func decode<Value>(_ type: OrEmpty<Value>.Type, forKey key: Key) throws -> OrEmpty<Value> {
        try decodeIfPresent(type, forKey: key) ?? OrEmpty()
    }
    func decode(_ type: OrFalse.Type, forKey key: Key) throws -> OrFalse { try decodeIfPresent(type, forKey: key) ?? OrFalse() }
    func decode(_ type: OrZero.Type, forKey key: Key) throws -> OrZero { try decodeIfPresent(type, forKey: key) ?? OrZero() }
}

extension KeyedEncodingContainer {
    mutating func encode<Value>(_ value: OrEmpty<Value>, forKey key: Key) throws {
        if !value.wrappedValue.isEmpty { try encode(value.wrappedValue, forKey: key) }
    }
    mutating func encode(_ value: OrFalse, forKey key: Key) throws {
        if value.wrappedValue { try encode(value.wrappedValue, forKey: key) }
    }
}

/// A string enum whose unknown values decode as `.unknown` rather than failing the page: a newer
/// engine can add a kind without an older client dropping everything.
protocol LenientEnum: RawRepresentable, Codable, Hashable, Sendable where RawValue == String {
    static var unknown: Self { get }
}
extension LenientEnum {
    init(from decoder: Decoder) throws {
        let raw = try decoder.singleValueContainer().decode(String.self)
        self = Self(rawValue: raw) ?? .unknown
    }
    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(rawValue)
    }
}

// MARK: - Request

enum SearchPlatform: String, Codable, Sendable { case desktop, ios, android }

enum SearchAccess: String, Codable, Sendable {
    case open, practice, updateRequired, noBudget
    /// Whether the budget's own records may be shown (`Access::private_rows`).
    var privateRows: Bool { self == .open || self == .practice }
}

struct SearchBudgetIdentity: Codable, Hashable, Sendable {
    /// The library's budget id.
    var id: String
    /// The committed save token.
    var token: String
    /// Desktop's draft counter; phones send 0.
    var draftGeneration = 0
}

struct SearchFormatting: Codable, Hashable, Sendable {
    var dateFormat: String?
    var decimal: String?
}

struct SearchPrivacy: Codable, Hashable, Sendable {
    var hideAmounts = false
}

struct SearchHandlerInfo: Codable, Hashable, Sendable {
    var key: String
    var title: String?
    @OrEmpty var breadcrumb: [String] = []
}

struct SearchCalculation: Codable, Hashable, Sendable {
    var viewMonth: String
    var asOfMonth: String
    var asOfDate: String
}

struct SearchPageContext: Codable, Hashable, Sendable {
    var page = ""
    var accountId: String?
    var categoryId: String?
}

/// Everything a search depends on besides the words (`SearchContext`).
struct SearchContextWire: Codable, Hashable, Sendable {
    var scene: String
    var profile = ""
    var budget: SearchBudgetIdentity?
    var access: SearchAccess
    var platform: SearchPlatform = .ios
    var capabilities: [String] = []
    var handlers: [SearchHandlerInfo] = []
    var language: String
    var attentionRevision: String?
    var formatting = SearchFormatting()
    var privacy = SearchPrivacy()
    var calculation: SearchCalculation
    var page = SearchPageContext()
}

enum SearchScope: String, Codable, CaseIterable, Sendable { case all, transactions, budget, goTo, learn }

enum SearchGroupKind: String, LenientEnum {
    case payees, transactions, savedViews, categories, accounts, bills, loans, holdings, attention, goTo, learn, unknown

    /// The scope that narrows to this group.
    var scope: SearchScope {
        switch self {
        case .payees, .transactions, .savedViews: return .transactions
        case .categories, .accounts, .bills, .loans, .holdings, .attention: return .budget
        case .goTo: return .goTo
        case .learn, .unknown: return .learn
        }
    }

    /// The group a row of `kind` is listed in (the engine's run.rs), for the rows the engine lists
    /// in one group only; nil for the rest.
    static func listing(_ kind: SearchHitKind) -> SearchGroupKind? {
        switch kind {
        case .transaction: .transactions
        case .payee: .payees
        case .savedView: .savedViews
        case .category, .subcategory, .group: .categories
        case .account: .accounts
        case .loan: .loans
        case .schedule: .bills
        case .holding: .holdings
        default: nil
        }
    }
}

extension SearchGroup {
    /// How many rows "Show all" and "See all" open: the group's `total`, and the best match when
    /// the engine took it from this group (its total then leaves it out, while the expanded group
    /// and the register view both list it).
    func opens(best: SearchHit?) -> Int? {
        total.map { $0 + (best.flatMap { SearchGroupKind.listing($0.kind) } == kind ? 1 : 0) }
    }
}

/// One filter chip (`FilterChip`, tagged by `kind`).
enum SearchChip: Codable, Hashable, Sendable {
    case dateRange(from: String, to: String)
    case account(accountId: String)
    case category(categoryId: String, subcategoryId: String?, plain: Bool)
    case payeeIs(payee: String)
    case inflow, outflow, split, transfer, needsCategory, unapproved, flagged
    /// A kind this build doesn't know, as its JSON text: kept so it goes back as it came.
    case other(String)

    private enum Key: String, CodingKey { case kind, from, to, accountId, categoryId, subcategoryId, plain, payee }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        switch try c.decode(String.self, forKey: .kind) {
        case "dateRange": self = .dateRange(from: try c.decode(String.self, forKey: .from), to: try c.decode(String.self, forKey: .to))
        case "account": self = .account(accountId: try c.decode(String.self, forKey: .accountId))
        case "category":
            self = .category(categoryId: try c.decode(String.self, forKey: .categoryId),
                             subcategoryId: try c.decodeIfPresent(String.self, forKey: .subcategoryId),
                             plain: try c.decodeIfPresent(Bool.self, forKey: .plain) ?? false)
        case "payeeIs": self = .payeeIs(payee: try c.decode(String.self, forKey: .payee))
        case "inflow": self = .inflow
        case "outflow": self = .outflow
        case "split": self = .split
        case "transfer": self = .transfer
        case "needsCategory": self = .needsCategory
        case "unapproved": self = .unapproved
        case "flagged": self = .flagged
        default: self = .other(try JSON(decoder: decoder).serialized())
        }
    }

    func encode(to encoder: Encoder) throws {
        if case .other(let text) = self { return try JSON.parse(text).encode(to: encoder) }
        var c = encoder.container(keyedBy: Key.self)
        switch self {
        case .dateRange(let from, let to):
            try c.encode("dateRange", forKey: .kind); try c.encode(from, forKey: .from); try c.encode(to, forKey: .to)
        case .account(let id): try c.encode("account", forKey: .kind); try c.encode(id, forKey: .accountId)
        case .category(let id, let child, let plain):
            try c.encode("category", forKey: .kind); try c.encode(id, forKey: .categoryId)
            try c.encodeIfPresent(child, forKey: .subcategoryId); try c.encode(plain, forKey: .plain)
        case .payeeIs(let payee): try c.encode("payeeIs", forKey: .kind); try c.encode(payee, forKey: .payee)
        case .inflow: try c.encode("inflow", forKey: .kind)
        case .outflow: try c.encode("outflow", forKey: .kind)
        case .split: try c.encode("split", forKey: .kind)
        case .transfer: try c.encode("transfer", forKey: .kind)
        case .needsCategory: try c.encode("needsCategory", forKey: .kind)
        case .unapproved: try c.encode("unapproved", forKey: .kind)
        case .flagged: try c.encode("flagged", forKey: .kind)
        case .other: break
        }
    }
}

enum SearchIntent: String, LenientEnum {
    case spending, available, explain, define, howTo, open, payeeCategory, refunds, cardPayment, billsDue, shortBills,
         billPaid, loanPayoff, loanOwed, extraPayment, holding, attention, balance, unknown
}

/// One resolved record (`SubjectRef`, tagged by `kind`).
struct SearchSubject: Codable, Hashable, Sendable {
    var kind: String
    var categoryId: String?
    var subcategoryId: String?
    var group: String?
    var accountId: String?
    var payee: String?
    var scheduleId: String?
    var symbol: String?
    var termId: String?
    var lessonId: String?
}

/// Inclusive local days; `wholeMonths` when a report can reproduce it.
struct SearchPeriod: Codable, Hashable, Sendable {
    var from: String
    var to: String
    var rule: String
    @OrFalse var wholeMonths = false
}

/// A follow-up that runs as a query ("Spending this month" under a category).
struct SearchQueryLink: Codable, Hashable, Sendable {
    var intent: SearchIntent
    var subject: SearchSubject?
    var period: SearchPeriod?
}

/// One keystroke's (or one choice's) search (`SearchRequest`).
struct SearchRequestWire: Codable, Hashable, Sendable {
    var session: String
    var request: UInt64
    var text = ""
    var link: SearchQueryLink?
    var scope: SearchScope = .all
    @OrEmpty var filters: [SearchChip] = []
    var pageSize: Int?
    var group: SearchGroupKind?
    var cursor: String?
}

/// A saved register view by name and id, for the Saved views group (`SavedViewRef`).
struct SearchSavedViewRef: Codable, Hashable, Sendable {
    var id: String
    var name: String
    var account = ""
    var broken = false
}

/// One of this app's own attention groups: a typed summary and an opaque handle (`ClientAttentionGroup`).
struct SearchClientAttentionGroup: Codable, Hashable, Sendable {
    var kind: String
    var availability: String
    var count: Int?
    var destination = ""
    var handle: String
}

struct SearchClientAttention: Codable, Hashable, Sendable {
    var profileId: String
    var budgetId: String
    var sourceRevision: String
    var asOf: String
    var groups: [SearchClientAttentionGroup]
}

struct SearchClientSources: Codable, Hashable, Sendable {
    var savedViews: [SearchSavedViewRef] = []
    var attention: SearchClientAttention?
}

// MARK: - Replies

enum SearchSourceState: String, LenientEnum {
    case loading, complete, partial, unavailable, unknown
}

enum SearchSourceKind: String, LenientEnum { case app, learn, budget, savedViews, attention, unknown }

struct SearchSourceStatus: Codable, Hashable, Sendable {
    var source: SearchSourceKind
    var state: SearchSourceState
}

/// `search_open` and `search_refresh`.
struct SearchOpened: Codable, Hashable, Sendable {
    var session: String
    var contextKey: String
    var languageEpoch: Int
    var budget: SearchSourceState
}

/// `search_resolve`: open only when `valid`.
struct SearchResolved: Codable, Hashable, Sendable {
    var valid: Bool
    var destination: SearchDestinationWire
    var reason: String?
}

enum SearchMatchReason: String, LenientEnum { case intent, filter, exact, prefix, words, alias, unknown }

enum SearchHitKind: String, LenientEnum {
    case answer, choices, transaction, payee, savedView, category, subcategory, group, account, schedule, loan, holding,
         moneyMove, note, attentionGroup, destination, lesson, term, tour, formTour, task, unknown
}

enum SearchMatchedField: String, LenientEnum { case name, payee, memo, category, account, amount, date, note, text, unknown }

/// A matched line of a saved transaction: `{savedId}:{ordinal}`, valid within one revision.
struct SearchLineRef: Codable, Hashable, Sendable {
    var lineKey: String
    var categoryId: String?
    var subcategoryId: String?
    /// Signed as stored on the visible account side.
    var amount: Int64
}

/// A row's display fields: ids and raw values only. The client formats, translates and masks.
struct SearchHitFields: Codable, Hashable, Sendable {
    var date: String?
    var accountId: String?
    var categoryId: String?
    var subcategoryId: String?
    @OrEmpty var path: [String] = []
    var ordinal: Int?
    var amount: Int64?
    var available: Int64?
    var month: String?
    var count: Int?
    @OrEmpty var lines: [SearchLineRef] = []
    var matched: SearchMatchedField?
    /// The matching text, only while amounts are visible.
    var excerpt: String?
    @OrFalse var inactive = false
    @OrEmpty var labels: [String: String] = [:]
}

/// The typed arguments a destination takes (`DestinationArgs`).
struct SearchDestinationArgs: Codable, Hashable, Sendable {
    var accountId: String?
    var categoryId: String?
    var subcategoryId: String?
    var group: String?
    var month: String?
    var from: String?
    var to: String?
    var transactionId: String?
    @OrEmpty var lineKeys: [String] = []
    /// Present means authoritative: `[]` is an empty view, never the whole register.
    var transactionIds: [String]?
    var payee: String?
    var scheduleId: String?
    var dueDate: String?
    var symbol: String?
    var savedViewId: String?
    var learnKind: String?
    var learnId: String?
    var anchor: String?
    var handle: String?
    @OrEmpty var filters: [SearchChip] = []
    var text: String?
    var revision: String?
}

/// A registered destination with typed arguments. Never a label, raw text or list position.
struct SearchDestinationWire: Codable, Hashable, Sendable {
    var key: String
    var args = SearchDestinationArgs()

    private enum Key: String, CodingKey { case key, args }
    init(key: String, args: SearchDestinationArgs = SearchDestinationArgs()) { self.key = key; self.args = args }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        key = try c.decode(String.self, forKey: .key)
        args = try c.decodeIfPresent(SearchDestinationArgs.self, forKey: .args) ?? SearchDestinationArgs()
    }
}

/// A link under a row: another destination, or a follow-up query.
struct SearchRelated: Codable, Hashable, Sendable {
    var role: String
    var destination: SearchDestinationWire?
    var link: SearchQueryLink?
    var title: String?
}

/// One figure of an answer: a role the client labels, with an amount in hundredths or a count.
struct SearchFigure: Codable, Hashable, Sendable {
    var role: String
    var amount: Int64?
    var count: Int?
    var date: String?
    var subject: SearchSubject?
    var detail: String?
}

/// A structured answer: figures from the same read as its destination, and a sentence id.
struct SearchAnswer: Codable, Hashable, Sendable {
    var intent: SearchIntent
    var subject: SearchSubject?
    var period: SearchPeriod?
    var asOf: String
    var figures: [SearchFigure]
    var summary: String
    @OrEmpty var transactions: [String] = []
    @OrEmpty var lines: [SearchLineRef] = []
    @OrFalse var partial = false
}

/// A row (`SearchHit`).
struct SearchHit: Codable, Hashable, Sendable, Identifiable {
    var key: String
    var kind: SearchHitKind
    var reason: SearchMatchReason
    var title: String
    var fields = SearchHitFields()
    var answer: SearchAnswer?
    @OrEmpty var choices: [SearchHit] = []
    var destination: SearchDestinationWire?
    @OrEmpty var related: [SearchRelated] = []

    var id: String { key }

    private enum Key: String, CodingKey { case key, kind, reason, title, fields, answer, choices, destination, related }
    init(key: String, kind: SearchHitKind, reason: SearchMatchReason, title: String, fields: SearchHitFields = SearchHitFields(),
         answer: SearchAnswer? = nil, choices: [SearchHit] = [], destination: SearchDestinationWire? = nil, related: [SearchRelated] = []) {
        self.key = key; self.kind = kind; self.reason = reason; self.title = title; self.fields = fields
        self.answer = answer; self.choices = choices; self.destination = destination; self.related = related
    }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        key = try c.decode(String.self, forKey: .key)
        kind = try c.decode(SearchHitKind.self, forKey: .kind)
        reason = try c.decode(SearchMatchReason.self, forKey: .reason)
        title = try c.decode(String.self, forKey: .title)
        fields = try c.decodeIfPresent(SearchHitFields.self, forKey: .fields) ?? SearchHitFields()
        answer = try c.decodeIfPresent(SearchAnswer.self, forKey: .answer)
        choices = try c.decodeIfPresent([SearchHit].self, forKey: .choices) ?? []
        destination = try c.decodeIfPresent(SearchDestinationWire.self, forKey: .destination)
        related = try c.decodeIfPresent([SearchRelated].self, forKey: .related) ?? []
    }
    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: Key.self)
        try c.encode(key, forKey: .key); try c.encode(kind, forKey: .kind); try c.encode(reason, forKey: .reason)
        try c.encode(title, forKey: .title); try c.encode(fields, forKey: .fields)
        try c.encodeIfPresent(answer, forKey: .answer)
        if !choices.isEmpty { try c.encode(choices, forKey: .choices) }
        try c.encodeIfPresent(destination, forKey: .destination)
        if !related.isEmpty { try c.encode(related, forKey: .related) }
    }
}

/// One group of rows.
struct SearchGroup: Codable, Hashable, Sendable, Identifiable {
    var kind: SearchGroupKind
    var hits: [SearchHit]
    var total: Int?
    var more: Bool
    var state: SearchSourceState
    /// "See all matching transactions": a temporary register view with the same scope.
    var seeAll: SearchDestinationWire?
    var id: SearchGroupKind { kind }
}

/// Never applied without a choice (`Suggestion`, tagged by `kind`).
enum SearchSuggestion: Codable, Hashable, Sendable {
    case correction(text: String, replaces: String)
    case period(SearchPeriod, phrase: String)
    case date(day: Int, month: Int, year: Int?, phrase: String, dateFormat: String)
    case filter(SearchChip, phrase: String)
    case other

    private enum Key: String, CodingKey { case kind, text, replaces, period, phrase, day, month, year, dateFormat, chip }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        switch try c.decode(String.self, forKey: .kind) {
        case "correction": self = .correction(text: try c.decode(String.self, forKey: .text), replaces: try c.decode(String.self, forKey: .replaces))
        case "period": self = .period(try c.decode(SearchPeriod.self, forKey: .period), phrase: try c.decode(String.self, forKey: .phrase))
        case "date":
            self = .date(day: try c.decode(Int.self, forKey: .day), month: try c.decode(Int.self, forKey: .month),
                         year: try c.decodeIfPresent(Int.self, forKey: .year), phrase: try c.decode(String.self, forKey: .phrase),
                         dateFormat: try c.decode(String.self, forKey: .dateFormat))
        case "filter": self = .filter(try c.decode(SearchChip.self, forKey: .chip), phrase: try c.decode(String.self, forKey: .phrase))
        default: self = .other
        }
    }

    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: Key.self)
        switch self {
        case .correction(let text, let replaces):
            try c.encode("correction", forKey: .kind); try c.encode(text, forKey: .text); try c.encode(replaces, forKey: .replaces)
        case .period(let period, let phrase):
            try c.encode("period", forKey: .kind); try c.encode(period, forKey: .period); try c.encode(phrase, forKey: .phrase)
        case .date(let day, let month, let year, let phrase, let format):
            try c.encode("date", forKey: .kind); try c.encode(day, forKey: .day); try c.encode(month, forKey: .month)
            try c.encodeIfPresent(year, forKey: .year); try c.encode(phrase, forKey: .phrase); try c.encode(format, forKey: .dateFormat)
        case .filter(let chip, let phrase):
            try c.encode("filter", forKey: .kind); try c.encode(chip, forKey: .chip); try c.encode(phrase, forKey: .phrase)
        case .other: try c.encode("other", forKey: .kind)
        }
    }
}

/// What the engine understood the words to be.
struct SearchInterpretation: Codable, Hashable, Sendable {
    var intent: SearchIntent?
    var subject: SearchSubject?
    var period: SearchPeriod?
    @OrEmpty var filters: [SearchChip] = []
    @OrEmpty var terms: [String] = []
    @OrZero var catalogVersion = 0
}

/// A page of results (`SearchPage`).
struct SearchPageWire: Codable, Hashable, Sendable {
    var contract: Int
    var session: String
    var request: UInt64
    var contextKey: String
    var languageEpoch: Int
    var interpretation = SearchInterpretation()
    var best: SearchHit?
    var groups: [SearchGroup]
    var sources: [SearchSourceStatus]
    @OrEmpty var suggestions: [SearchSuggestion] = []
    var nextCursor: String?
    @OrFalse var superseded = false

    /// The state of one source, `.complete` when the page doesn't list it.
    func state(of source: SearchSourceKind) -> SearchSourceState { sources.first { $0.source == source }?.state ?? .complete }

    /// The sources that should have answered in full and didn't. With no budget open the budget's
    /// own sources (its rows, saved views, attention) have nothing to search: they aren't missing,
    /// and there's nothing to try again.
    func unanswered(budgetOpen: Bool) -> [SearchSourceStatus] {
        sources.filter { $0.state != .complete && (budgetOpen || $0.source == .app || $0.source == .learn) }
    }
}

// MARK: - JSON <-> Codable

extension JSON {
    /// A Codable value as the app's JSON, for `NativeCore.service`.
    init<Value: Encodable>(encoding value: Value) throws {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        self = try JSON.parse(encoder.encode(value))
    }

    /// This JSON read as a Codable value.
    func decoded<Value: Decodable>(_ type: Value.Type) throws -> Value {
        try JSONDecoder().decode(type, from: data())
    }

    /// Reads any JSON value from a decoder (for kinds this build doesn't know).
    init(decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        if container.decodeNil() { self = .null }
        else if let value = try? container.decode(Bool.self) { self = .bool(value) }
        else if let value = try? container.decode(Int64.self) { self = .int(value) }
        else if let value = try? container.decode(Double.self) { self = .double(value) }
        else if let value = try? container.decode(String.self) { self = .string(value) }
        else if let value = try? container.decode([JSONValueBox].self) { self = .array(value.map(\.json)) }
        else if let value = try? container.decode([String: JSONValueBox].self) { self = .object(value.mapValues(\.json)) }
        else { self = .null }
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        switch self {
        case .null: try container.encodeNil()
        case .bool(let value): try container.encode(value)
        case .int(let value): try container.encode(value)
        case .double(let value): try container.encode(value)
        case .string(let value): try container.encode(value)
        case .array(let list): try container.encode(list.map(JSONValueBox.init))
        case .object(let object): try container.encode(object.mapValues(JSONValueBox.init))
        }
    }
}

/// Carries a JSON value through Codable containers.
struct JSONValueBox: Codable {
    var json: JSON
    init(_ json: JSON) { self.json = json }
    init(from decoder: Decoder) throws { json = try JSON(decoder: decoder) }
    func encode(to encoder: Encoder) throws { try json.encode(to: encoder) }
}
