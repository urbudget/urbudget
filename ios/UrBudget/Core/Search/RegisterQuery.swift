import Foundation

// The register's query and reads on the shared matcher (Search UrBudget, Request 57):
// docs/plans/2026-12-17-search-review/register-contract.md, sections 2 and 3. The matcher in Rust
// (`search::query`, `search::matcher`) decides which receipts and lines match; the register keeps
// its own rendering, order and account scope.

/// What the register's search field and filters hold (`search::query::Query`), and what a schema 2
/// saved view keeps as `query`. Terms it doesn't know (a newer client's) are kept as they came.
struct RegisterQuery: Hashable, Sendable {
    /// The search field as typed. The core reads words, "phrases", prefixes and amount bounds in it.
    var text = ""
    var terms: [RegisterTerm] = []
    var dates: RegisterDates?
    /// Fields of the query object this build doesn't know, kept for writing back.
    var unknown: [String: JSONText] = [:]

    var isEmpty: Bool { text.trimmingCharacters(in: .whitespaces).isEmpty && terms.isEmpty && (dates == nil || dates?.preset == "all") }

    /// The wire object, as the matcher and a saved view keep it.
    var json: JSON {
        var object: [String: JSON] = [:]
        for (key, value) in unknown { object[key] = value.json }
        object["text"] = .string(text)
        object["terms"] = .array(terms.map(\.json))
        if let dates { object["dates"] = dates.json }
        return .object(object)
    }

    init(text: String = "", terms: [RegisterTerm] = [], dates: RegisterDates? = nil) {
        self.text = text
        self.terms = terms
        self.dates = dates
    }

    /// Reads a stored or sent query; nil when it isn't an object with readable text and terms.
    init?(json: JSON) {
        guard json.isObject else { return nil }
        if json.has("text"), case .string(let text) = json["text"] { self.text = text } else if json.has("text") { return nil }
        if json.has("terms") {
            guard case .array(let list) = json["terms"] else { return nil }
            terms = list.map(RegisterTerm.init(json:))
        }
        if json.has("dates") {
            guard let dates = RegisterDates(json: json["dates"]) else { return nil }
            self.dates = dates
        }
        for (key, value) in json.object where !["text", "terms", "dates"].contains(key) { unknown[key] = JSONText(value) }
    }

    /// Whether a later build wrote it: the query, its dates, a term or a term's subcategory has a
    /// field this build doesn't know (`search::query` refuses those rather than read the query
    /// without them, which would list more). A saved view holding one is a newer version's: listed,
    /// kept as it is, and never sent to the matcher.
    var fromNewerBuild: Bool {
        !unknown.isEmpty || !(dates?.unknown.isEmpty ?? true) || terms.contains(where: \.fromNewerBuild)
    }
}

/// A JSON value kept as its text so it can be compared and hashed (the app's `JSON` is neither).
struct JSONText: Hashable, Sendable {
    let text: String
    init(_ json: JSON) { text = CanonicalJSON.string(json) }
    var json: JSON { (try? JSON.parse(text)) ?? .null }
}

/// `{preset, from?, to?}`: a preset worked out on the local day when the query runs, or fixed days.
struct RegisterDates: Hashable, Sendable {
    var preset: String
    var from: String?
    var to: String?
    var unknown: [String: JSONText] = [:]

    init(preset: String, from: String? = nil, to: String? = nil) {
        self.preset = preset
        self.from = from
        self.to = to
    }

    init?(json: JSON) {
        guard json.isObject, case .string(let preset) = json["preset"] else { return nil }
        self.preset = preset
        if case .string(let from) = json["from"] { self.from = from }
        if case .string(let to) = json["to"] { self.to = to }
        for (key, value) in json.object where !["preset", "from", "to"].contains(key) { unknown[key] = JSONText(value) }
    }

    var json: JSON {
        var object: [String: JSON] = [:]
        for (key, value) in unknown { object[key] = value.json }
        object["preset"] = .string(preset)
        if let from { object["from"] = .string(from) }
        if let to { object["to"] = .string(to) }
        return .object(object)
    }
}

/// One term, tagged by `field`. Terms on one field widen; different fields narrow.
enum RegisterTerm: Hashable, Sendable {
    case text(String)
    /// `exact`: the stored spelling; otherwise folded contains.
    case payee(String, exact: Bool)
    case memo(String)
    /// By id (`__rta` is Unassigned), with `subcategory` `none` (plain lines) or one child; absent for All.
    case category(value: String, id: String?, subcategory: Subcategory?, detail: String?)
    case account(value: String, id: String?)
    /// Integer hundredths by magnitude on the register's side. `>` and `<` are strict.
    case amount(op: String, value: Int64, scope: String?)
    case flag(String)
    case status(String)
    case approval
    case categorization
    case kind(String, scope: String?)
    /// A term this build doesn't know, kept as it came.
    case other(JSONText)

    enum Subcategory: Hashable, Sendable {
        case none
        case child(String)
    }

    /// Each field's keys in this build's wire form (`search::query::Term`), besides `field`.
    private static let keys: [String: Set<String>] = [
        "text": ["value"], "payee": ["value", "exact"], "memo": ["value"], "category": ["value", "id", "subcategory", "detail"],
        "account": ["value", "id"], "amount": ["op", "value", "scope"], "flag": ["value"], "status": ["value"],
        "approval": ["value"], "categorization": ["value"], "kind": ["value", "scope"],
    ]

    /// A term a later build wrote: a field this build doesn't have, or a key its field doesn't
    /// (a category's subcategory included). A term that only holds a value this build can't use
    /// isn't one: that view says it has a filter this version can't use.
    var fromNewerBuild: Bool {
        guard case .other(let raw) = self else { return false }
        let json = raw.json
        guard json.isObject, case .string(let field) = json["field"] else { return false }
        guard let known = Self.keys[field] else { return true }
        if !Set(json.object.keys).subtracting(known.union(["field"])).isEmpty { return true }
        let sub = json["subcategory"]
        return field == "category" && sub.isObject && !Set(sub.object.keys).subtracting(["mode", "id"]).isEmpty
    }

    init(json: JSON) {
        self.init(reading: json)
        // A term with anything this build doesn't write (a later build's field, a non-string
        // value) is kept as it came, at every level.
        if case .other = self { return }
        if JSONText(self.json) != JSONText(json) { self = .other(JSONText(json)) }
    }

    private init(reading json: JSON) {
        let value = json.text("value")
        switch json.text("field") {
        case "text": self = .text(value)
        case "payee": self = .payee(value, exact: json["exact"].bool)
        case "memo": self = .memo(value)
        case "category":
            var child: Subcategory?
            let sub = json["subcategory"]
            if sub.isObject {
                switch sub.text("mode") {
                case "none": child = Subcategory.none
                case "id" where !sub.text("id").isEmpty: child = .child(sub.text("id"))
                default: self = .other(JSONText(json)); return
                }
            }
            self = .category(value: value, id: json.has("id") ? json.text("id") : nil, subcategory: child,
                             detail: json.has("detail") ? json.text("detail") : nil)
        case "account": self = .account(value: value, id: json.has("id") ? json.text("id") : nil)
        case "amount":
            let op = json.text("op")
            guard ["=", ">", "<", ">=", "<="].contains(op), case .int(let cents) = json["value"] else { self = .other(JSONText(json)); return }
            self = .amount(op: op, value: cents, scope: json.has("scope") ? json.text("scope") : nil)
        case "flag": self = .flag(value)
        case "status": self = .status(value)
        case "approval" where value == "needed": self = .approval
        case "categorization" where value == "needed": self = .categorization
        case "kind": self = .kind(value, scope: json.has("scope") ? json.text("scope") : nil)
        default: self = .other(JSONText(json))
        }
    }

    var json: JSON {
        switch self {
        case .text(let value): return ["field": "text", "value": .string(value)]
        case .payee(let value, let exact):
            var object: JSON = ["field": "payee", "value": .string(value)]
            if exact { object["exact"] = true }
            return object
        case .memo(let value): return ["field": "memo", "value": .string(value)]
        case .category(let value, let id, let subcategory, let detail):
            var object: JSON = ["field": "category", "value": .string(value)]
            if let id { object["id"] = .string(id) }
            switch subcategory {
            case .none?: object["subcategory"] = ["mode": "none"]
            case .child(let child)?: object["subcategory"] = ["mode": "id", "id": .string(child)]
            case nil: break
            }
            if let detail { object["detail"] = .string(detail) }
            return object
        case .account(let value, let id):
            var object: JSON = ["field": "account", "value": .string(value)]
            if let id { object["id"] = .string(id) }
            return object
        case .amount(let op, let value, let scope):
            var object: JSON = ["field": "amount", "op": .string(op), "value": .int(value)]
            if let scope { object["scope"] = .string(scope) }
            return object
        case .flag(let value): return ["field": "flag", "value": .string(value)]
        case .status(let value): return ["field": "status", "value": .string(value)]
        case .approval: return ["field": "approval", "value": "needed"]
        case .categorization: return ["field": "categorization", "value": "needed"]
        case .kind(let value, let scope):
            var object: JSON = ["field": "kind", "value": .string(value)]
            if let scope { object["scope"] = .string(scope) }
            return object
        case .other(let raw): return raw.json
        }
    }

    /// Whether the phone register's own fields edit it (status, flag, category, dates, At least
    /// and At most). Anything else is shown as a chip and kept as it is.
    var editableHere: Bool {
        switch self {
        case .status, .flag, .approval, .categorization: return true
        case .category(_, let id, _, _): return id != nil
        case .amount(let op, _, let scope): return (op == ">=" || op == "<=") && (scope == nil || scope == "receipt")
        default: return false
        }
    }
}

// MARK: - Register reads

/// `register_prepare`: one index per budget revision.
struct RegisterPrepared: Sendable, Equatable {
    var handle: String
    var revision: String
    var count: Int
    /// Saved transaction ids in index order; every reply's bitset is over them.
    var ids: [String]
    var schedules: [String]

    init(handle: String, revision: String, count: Int, ids: [String], schedules: [String]) {
        self.handle = handle; self.revision = revision; self.count = count; self.ids = ids; self.schedules = schedules
    }

    init(json: JSON) {
        handle = json.text("handle")
        revision = json.text("revision")
        count = Int(json.long("count"))
        ids = json["ids"].array.map(\.string)
        schedules = json["schedules"].array.map(\.string)
    }
}

/// `register_query`: which receipts matched, and on which lines.
struct RegisterMatches: Sendable, Equatable {
    var handle: String
    /// Matching receipts.
    var count: Int
    /// Matched legs on split-leg sides.
    var receivingRows: Int
    /// Indexes into `RegisterPrepared.ids`.
    var members: Set<Int>
    /// Ordinals of the lines that matched, by index: only receipts that matched on some lines.
    var lines: [Int: [Int]]
    var scheduleMembers: Set<Int>
    var scheduleLines: [Int: [Int]]

    init(handle: String, count: Int, receivingRows: Int = 0, members: Set<Int>, lines: [Int: [Int]] = [:],
         scheduleMembers: Set<Int> = [], scheduleLines: [Int: [Int]] = [:]) {
        self.handle = handle; self.count = count; self.receivingRows = receivingRows; self.members = members
        self.lines = lines; self.scheduleMembers = scheduleMembers; self.scheduleLines = scheduleLines
    }

    init(json: JSON) {
        handle = json.text("handle")
        count = Int(json.long("count"))
        receivingRows = Int(json.long("receivingRows"))
        members = Self.bits(json.text("members"))
        lines = Self.lines(json["lines"])
        scheduleMembers = Self.bits(json.text("scheduleMembers"))
        scheduleLines = Self.lines(json["scheduleLines"])
    }

    /// A base64 bitset, least significant bit first in each byte: bit i is `ids[i]`.
    static func bits(_ base64: String) -> Set<Int> {
        guard let data = Data(base64Encoded: base64) else { return [] }
        var set: Set<Int> = []
        for (byteIndex, byte) in data.enumerated() where byte != 0 {
            for bit in 0..<8 where byte & (1 << bit) != 0 { set.insert(byteIndex * 8 + bit) }
        }
        return set
    }

    /// The bitset of `members` over `count` ids, as the matcher writes it.
    static func base64(_ members: Set<Int>, count: Int) -> String {
        var bytes = [UInt8](repeating: 0, count: (count + 7) / 8)
        for index in members where index < count { bytes[index / 8] |= 1 << (index % 8) }
        return Data(bytes).base64EncodedString()
    }

    private static func lines(_ json: JSON) -> [Int: [Int]] {
        var out: [Int: [Int]] = [:]
        for (key, value) in json.object { if let index = Int(key) { out[index] = value.array.map { Int($0.int) } } }
        return out
    }

    /// The matched receipts' ids, with their matched lines as `{id}:{ordinal}` keys.
    func resolved(_ prepared: RegisterPrepared) -> (ids: Set<String>, lineKeys: [String: [String]]) {
        var ids: Set<String> = []
        var keys: [String: [String]] = [:]
        for index in members where prepared.ids.indices.contains(index) {
            let id = prepared.ids[index]
            ids.insert(id)
            if let ordinals = lines[index] { keys[id] = ordinals.map { "\(id):\($0)" } }
        }
        return (ids, keys)
    }
}

/// The register's three reads through `urbudget_service` (all in the dispatcher's independent
/// branch). `register_prepare` reads `Store::working_copy(expectedToken)`.
protocol RegisterMatcherService: Sendable {
    func prepare(expectedToken: String) throws -> RegisterPrepared
    func query(handle: String, query: RegisterQuery, account: String, today: String) throws -> RegisterMatches
    func release(handle: String) throws
    /// Every index goes: the budget closed or changed hands.
    func releaseAll() throws
}

/// The engine's matcher. Its errors: `REGISTER_NO_INDEX:` (prepare again), `REGISTER_BAD_QUERY:`.
struct EngineRegisterMatcher: RegisterMatcherService {
    func prepare(expectedToken: String) throws -> RegisterPrepared {
        var params: JSON = [:]
        if !expectedToken.isEmpty { params["expectedToken"] = .string(expectedToken) }
        return RegisterPrepared(json: try NativeCore.service("register_prepare", params))
    }

    func query(handle: String, query: RegisterQuery, account: String, today: String) throws -> RegisterMatches {
        RegisterMatches(json: try NativeCore.service("register_query", ["handle": .string(handle), "query": query.json,
                                                                         "account": .string(account), "today": .string(today)]))
    }

    func release(handle: String) throws {
        _ = try NativeCore.service("register_release", ["handle": .string(handle)])
    }

    func releaseAll() throws {
        _ = try NativeCore.service("register_release", ["all": true])
    }
}

/// How the register's reads failed.
enum RegisterMatcherFailure: Equatable {
    /// `REGISTER_NO_INDEX:` the handle was released or evicted: prepare again.
    case noIndex
    /// `REGISTER_BAD_QUERY:` the query doesn't parse.
    case badQuery
    /// `CONFLICT:` the budget's revision moved on since the token the prepare named.
    case stale
    /// The engine this build links has no register reads yet.
    case unsupported
    case other

    init(_ error: Error) {
        let text = error.localizedDescription
        if text.hasPrefix("REGISTER_NO_INDEX:") { self = .noIndex }
        else if text.hasPrefix("REGISTER_BAD_QUERY:") { self = .badQuery }
        else if text.hasPrefix("CONFLICT:") { self = .stale }
        else if text.hasPrefix("Unknown native service command") { self = .unsupported }
        else { self = .other }
    }
}

// MARK: - Canonical bytes

/// Compact JSON with object keys sorted by code point at every level, slashes unescaped and
/// non-ASCII written as itself: the bytes the register contract fixes for saved views, the same
/// as the desktop's `JSON.stringify` of sorted objects and Android's sorted map.
enum CanonicalJSON {
    static func string(_ json: JSON) -> String {
        var out = ""
        write(json, into: &out)
        return out
    }

    static func data(_ json: JSON) -> Data { Data(string(json).utf8) }

    private static func write(_ json: JSON, into out: inout String) {
        switch json {
        case .null: out += "null"
        case .bool(let value): out += value ? "true" : "false"
        case .int(let value): out += String(value)
        case .double(let value):
            if value.isFinite, value == value.rounded(), abs(value) < 9e15 { out += String(Int64(value)) }
            else if let data = try? JSONSerialization.data(withJSONObject: value, options: [.fragmentsAllowed]) { out += String(decoding: data, as: UTF8.self) }
            else { out += "null" }
        case .string(let value): quote(value, into: &out)
        case .array(let list):
            out += "["
            for (index, item) in list.enumerated() {
                if index > 0 { out += "," }
                write(item, into: &out)
            }
            out += "]"
        case .object(let object):
            out += "{"
            for (index, key) in object.keys.sorted(by: codePointOrder).enumerated() {
                if index > 0 { out += "," }
                quote(key, into: &out)
                out += ":"
                write(object[key] ?? .null, into: &out)
            }
            out += "}"
        }
    }

    /// UTF-16 code unit order, as JavaScript's default sort compares keys.
    static func codePointOrder(_ a: String, _ b: String) -> Bool { a.utf16.lexicographicallyPrecedes(b.utf16) }

    private static func quote(_ text: String, into out: inout String) {
        out += "\""
        for scalar in text.unicodeScalars {
            switch scalar {
            case "\"": out += "\\\""
            case "\\": out += "\\\\"
            case "\n": out += "\\n"
            case "\r": out += "\\r"
            case "\t": out += "\\t"
            case "\u{08}": out += "\\b"
            case "\u{0C}": out += "\\f"
            default:
                if scalar.value < 0x20 { out += String(format: "\\u%04x", scalar.value) } else { out.unicodeScalars.append(scalar) }
            }
        }
        out += "\""
    }
}
