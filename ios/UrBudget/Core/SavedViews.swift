import Foundation

/// Saved transaction views (F07, Request 51): the register's filters, kept on this device by name.
///
/// They're device preferences, never budget data: opening, saving or deleting one changes neither
/// the budget nor anything waiting to sync. Each budget (`BudgetStore.budgetKey`, its library id)
/// and signed-in profile has its own list, so a view never shows in another budget, a Fresh Start
/// or a copy (each has a new id), or another profile. Trash keeps them, as the budget keeps its id;
/// only permanent removal forgets them (`forget`, `forgetPurged`).
///
/// A view keeps the rule, never what it matched: a date preset is its key (the desktop's:
/// thisMonth, lastMonth, last3, last6, last12, ytd, lastYear, all, custom), worked out again on
/// opening, on coming back to the app and as the day turns; a custom range keeps its days.
/// Accounts and categories are kept by id. A missing account, category or subcategory, or a filter
/// this version can't read, asks for repair before the view lists more than it did (`problems`,
/// the engine's).
///
/// Search UrBudget (Request 57, register contract section 4): views are schema 2 (`query` and
/// `order {key, desc}`, canonical bytes), written back byte for byte until edited. A newer schema
/// is listed as a newer version's, with no repair; an older one (schema 1, written only by test
/// builds on 17 Dec 2026) is listed as one this build can't read. The list stays version 1.
enum SavedViews {
    static let version = 1
    /// The schema views are read and written in.
    static let schema = 2
    static let presets = ["thisMonth", "lastMonth", "last3", "last6", "last12", "ytd", "lastYear", "all", "custom"]
    private static let prefix = "savedViews:"

    /// Which list: the open budget's, for the signed-in profile.
    struct Scope: Hashable {
        var profile: String
        var budget: String
        var key: String { "\(SavedViews.prefix)\(profile):\(budget)" }
    }

    /// The register's filters, as a view keeps and gives them back. Amounts are in minor units.
    struct State: Hashable {
        var account = ""
        var search = ""
        var status = ""
        var flag = ""
        var category = ""
        var preset = "all"
        var from = ""
        var through = ""
        var minimum: Int64?
        var maximum: Int64?
        var order = "newest"
        /// Which of `category`'s lines (`SubcategoryChoice.key`): all of them, the plain ones, or one child's.
        var subcategory = ""
    }

    /// A view opened from another account's register, for that register to start on.
    struct Opening: Hashable {
        var id: String
        var state: State
    }

    struct View: Equatable, Identifiable {
        var id: String
        var name: String
        /// `schema`, or -1 for one this build can't read (another schema, or missing what schema 2 needs).
        var schema: Int
        var budget: String
        var account: String
        /// The register's query and order, as stored.
        var query = RegisterQuery()
        var sort = Sort(key: "date", desc: true)
        /// Top-level fields this build doesn't know, written back as found.
        var unknown: [String: JSONText] = [:]
        /// The view's bytes as found: written back unchanged until it's edited.
        var stored: String?
        /// A schema a newer UrBudget wrote: listed, never repaired here.
        var newer = false
        /// The order the phone sorts by: newest first for one it doesn't sort by.
        var order: String { SavedViews.order(of: sort) }

        /// Schema 2's `order`.
        struct Sort: Hashable {
            var key: String
            var desc: Bool
            /// Fields of `order` this build doesn't know, kept.
            var unknown: [String: JSONText] = [:]
        }
    }

    /// A query's chips as the phone's register fields (`fields(of:)`).
    struct Fields: Equatable {
        var dates: Dates
        /// A real category id (or the register's own choices); `subcategory` is the selector's slot.
        var category: Category?
        var predicates: Predicates

        struct Dates: Equatable {
            var preset: String
            var from: String?
            var to: String?
        }
        struct Category: Equatable {
            var id: String
            var subcategory: Subcategory?
        }
        /// Plain spending (`none`) or one child (`id`); left out for all of the category.
        struct Subcategory: Equatable {
            var mode: String
            var id: String?
        }
        struct Predicates: Equatable {
            var search: String
            var status: String
            var flag: String
            var minimum: Int64?
            var maximum: Int64?
        }
    }

    enum Problem: String { case account, category, subcategory, unreadable, newer }

    // MARK: Profiles and dates

    /// FNV-1a, 64 bits, as hex: the same as the desktop's and Android's, and no email in a key.
    static func fnv1a64(_ text: String) -> String {
        var hash: UInt64 = 0xcbf29ce484222325
        for byte in text.utf8 {
            hash ^= UInt64(byte)
            hash = hash &* 0x100000001b3
        }
        let hex = String(hash, radix: 16)
        return String(repeating: "0", count: 16 - hex.count) + hex
    }
    static func profileKey(_ email: String?) -> String {
        let normalized = (email ?? "").trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return normalized.isEmpty ? "local" : "p\(fnv1a64(normalized))"
    }
    /// The signed-in profile from the engine's sync status, or nil while it isn't known.
    static func profile(of status: JSON?) -> String? { status.map { profileKey($0.text("email")) } }

    static func relative(_ preset: String) -> Bool { presets.contains(preset) && preset != "custom" && preset != "all" }

    /// The days a preset covers on `today` ("YYYY-MM-DD"), as the engine works them out
    /// (`DatePresets`); empty for all dates, a custom range, or one the engine couldn't say.
    static func range(_ preset: String, today: String = Dates.today) -> (String, String) {
        DatePresets.range(preset, today: today).map { ($0.from, $0.to) } ?? ("", "")
    }

    // MARK: The list

    private static func raw(_ defaults: UserDefaults, _ scope: Scope) -> [String: Any]? {
        guard let data = defaults.data(forKey: scope.key) else { return nil }
        return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }
    /// Whether this version may write the list: one a newer version wrote is left as it is.
    static func writable(_ defaults: UserDefaults, _ scope: Scope) -> Bool {
        guard let stored = raw(defaults, scope) else { return true }
        return stored["version"] as? Int == version
    }
    static func load(_ defaults: UserDefaults, _ scope: Scope) -> [View] {
        guard let stored = raw(defaults, scope), stored["version"] as? Int == version, let views = stored["views"] as? [Any] else { return [] }
        // Each view's bytes as stored, to write back unchanged until it's edited.
        let texts = defaults.data(forKey: scope.key).flatMap { RawJSON.elements(of: "views", in: String(decoding: $0, as: UTF8.self)) }
        return views.enumerated().compactMap { index, item in
            guard let object = item as? [String: Any], let data = try? JSONSerialization.data(withJSONObject: object) else { return nil }
            let bytes = texts.flatMap { $0.count == views.count ? $0[index] : nil }
            let schema = object["schema"] as? Int
            if schema == 2, let json = try? JSON.parse(data), var view = schema2(json) {
                view.stored = bytes
                return view
            }
            // One this version can't read whole is still listed, to delete; a newer schema's says so.
            guard let id = object["id"] as? String, !id.isEmpty else { return nil }
            var unreadable = View(id: id, name: object["name"] as? String ?? "", schema: -1, budget: scope.budget, account: "")
            unreadable.newer = (schema ?? 0) > self.schema
            unreadable.stored = bytes
            return unreadable
        }
    }
    private static func write(_ defaults: UserDefaults, _ scope: Scope, _ views: [View]) {
        guard writable(defaults, scope) else { return }
        if views.isEmpty { defaults.removeObject(forKey: scope.key); return }
        // One this version couldn't read, and any view not edited since it was read, is written
        // back as it was found, byte for byte.
        var found: [String: String] = [:]
        if let data = defaults.data(forKey: scope.key), let stored = try? JSON.parse(data) {
            let texts = RawJSON.elements(of: "views", in: String(decoding: data, as: UTF8.self))
            for (index, object) in stored["views"].array.enumerated() where !object.text("id").isEmpty {
                found[object.text("id")] = texts.flatMap { $0.indices.contains(index) ? $0[index] : nil } ?? CanonicalJSON.string(object)
            }
        }
        let list: [String] = views.compactMap { view in
            if let stored = view.stored { return stored }
            return view.schema == schema ? CanonicalJSON.string(json(of: view)) : found[view.id]
        }
        // Each view in its exact bytes (register contract section 4), in the list's `{version, views}`.
        let text = "{\"version\":\(version),\"views\":[" + list.joined(separator: ",") + "]}"
        defaults.set(Data(text.utf8), forKey: scope.key)
    }

    /// A schema 2 view's object: top-level `account`, `query`, `order {key, desc}`, no `predicates`;
    /// fields this build doesn't know kept as found.
    static func json(of view: View) -> JSON {
        var object: [String: JSON] = [:]
        for (key, value) in view.unknown { object[key] = value.json }
        object["id"] = .string(view.id)
        object["name"] = .string(view.name)
        object["schema"] = .int(2)
        object["budget"] = .string(view.budget)
        object["account"] = .string(view.account)
        object["query"] = view.query.json
        var order: [String: JSON] = [:]
        for (key, value) in view.sort.unknown { order[key] = value.json }
        order["desc"] = .bool(view.sort.desc)
        order["key"] = .string(view.sort.key)
        object["order"] = .object(order)
        return .object(object)
    }

    /// Reads a schema 2 view; nil when its required fields aren't there.
    static func schema2(_ json: JSON) -> View? {
        guard json.isObject, !json.text("id").isEmpty, case .string(let account)? = json.has("account") ? json["account"] : nil,
              let query = RegisterQuery(json: json["query"]), json["order"].isObject else { return nil }
        var sort = View.Sort(key: json["order"].text("key"), desc: json["order"]["desc"].bool)
        for (key, value) in json["order"].object where key != "key" && key != "desc" { sort.unknown[key] = JSONText(value) }
        var view = View(id: json.text("id"), name: json.text("name"), schema: 2, budget: json.text("budget"), account: account, query: query, sort: sort)
        for (key, value) in json.object where !["id", "name", "schema", "budget", "account", "query", "order"].contains(key) {
            view.unknown[key] = JSONText(value)
        }
        return view
    }

    /// Phones sort newest, oldest, by amount or by payee; any other key opens newest first.
    static func sort(of order: String) -> View.Sort {
        switch order {
        case "oldest": return .init(key: "date", desc: false)
        case "amount": return .init(key: "amount", desc: false)
        case "payee": return .init(key: "payee", desc: false)
        default: return .init(key: "date", desc: true)
        }
    }

    static func order(of sort: View.Sort) -> String {
        switch (sort.key, sort.desc) {
        case ("date", false): return "oldest"
        case ("amount", false): return "amount"
        case ("payee", false): return "payee"
        default: return "newest"
        }
    }

    /// A state's filters as the shared query: the search field's words, then status, flag,
    /// category and the inclusive amount bounds of the phone's fields, and the dates' rule.
    static func query(of state: State) -> RegisterQuery {
        var terms: [RegisterTerm] = []
        switch state.status {
        case "": break
        case "approval": terms.append(.approval)
        case "notReconciled": terms.append(.status("unreconciled"))
        default: terms.append(.status(state.status))
        }
        switch state.flag {
        case "": break
        case "__any": terms.append(.flag("any"))
        case "__none": terms.append(.flag("none"))
        default: terms.append(.flag(state.flag))
        }
        if state.category == NeedsCategory {
            terms.append(.categorization)
        } else if !state.category.isEmpty {
            let child: RegisterTerm.Subcategory?
            switch SubcategoryChoice(key: state.category == Unassigned ? "" : state.subcategory) {
            case .all: child = nil
            case .plain: child = RegisterTerm.Subcategory.none
            case .child(let id): child = .child(id)
            }
            terms.append(.category(value: "", id: state.category, subcategory: child, detail: nil))
        }
        // The phone's At least and At most are inclusive, by size.
        if let minimum = state.minimum { terms.append(.amount(op: ">=", value: minimum.magnitude > Int64.max.magnitude ? 0 : Int64(minimum.magnitude), scope: nil)) }
        if let maximum = state.maximum { terms.append(.amount(op: "<=", value: Int64(maximum.magnitude), scope: nil)) }
        let preset = presets.contains(state.preset) ? state.preset : "all"
        let dates: RegisterDates? = preset == "all" ? nil
            : preset == "custom" ? RegisterDates(preset: preset, from: state.from.isEmpty ? nil : state.from, to: state.through.isEmpty ? nil : state.through)
            : RegisterDates(preset: preset)
        return RegisterQuery(text: state.search, terms: terms, dates: dates)
    }

    /// A view's chips as the phone's fields, when they're all ones it edits (one of each); nil for
    /// one this build can't read, or with more than that.
    static func fields(of view: View) -> Fields? {
        guard view.schema == schema else { return nil }
        let query = view.query
        var status = "", flag = ""
        var category: Fields.Category?
        var minimum: Int64?, maximum: Int64?
        for term in query.terms {
            switch term {
            case .status(let value) where status.isEmpty:
                guard ["uncleared", "cleared", "reconciled", "unreconciled"].contains(value) else { return nil }
                status = value == "unreconciled" ? "notReconciled" : value
            case .approval where status.isEmpty: status = "approval"
            case .flag(let value) where flag.isEmpty: flag = value == "any" ? "__any" : value == "none" ? "__none" : value
            case .categorization where category == nil: category = .init(id: NeedsCategory)
            case .category(_, let id?, let child, _) where category == nil:
                switch child {
                case nil: category = .init(id: id)
                case .none?: category = .init(id: id, subcategory: .init(mode: "none"))
                case .child(let childId)?: category = .init(id: id, subcategory: .init(mode: "id", id: childId))
                }
            case .amount(">=", let value, let scope) where minimum == nil && (scope == nil || scope == "receipt"): minimum = value
            case .amount("<=", let value, let scope) where maximum == nil && (scope == nil || scope == "receipt"): maximum = value
            default: return nil
            }
        }
        guard query.unknown.isEmpty else { return nil }
        let dates = query.dates.map { Fields.Dates(preset: $0.preset, from: $0.from, to: $0.to) } ?? Fields.Dates(preset: "all")
        return Fields(dates: dates, category: category, predicates: .init(search: query.text, status: status, flag: flag, minimum: minimum, maximum: maximum))
    }

    /// The view of `state`: a preset as its key, never as the days it covers now.
    static func view(_ scope: Scope, name: String, _ state: State, id: String = "v-\(UUID().uuidString.lowercased())") -> View {
        View(id: id, name: name.trimmingCharacters(in: .whitespacesAndNewlines), schema: schema, budget: scope.budget, account: state.account,
             query: query(of: state), sort: sort(of: state.order))
    }
    /// A saved selector as the register's choice; nil for one this version can't read.
    private static func choice(_ selector: Fields.Subcategory) -> SubcategoryChoice? {
        switch selector.mode {
        case "none": return selector.id == nil ? .plain : nil
        case "id":
            guard let id = selector.id, !id.trimmingCharacters(in: .whitespaces).isEmpty, id != SubcategoryChoice.plainKey else { return nil }
            return .child(id)
        default: return nil
        }
    }

    @discardableResult
    static func save(_ defaults: UserDefaults, _ scope: Scope, name: String, _ state: State) -> View {
        let made = view(scope, name: name, state)
        add(defaults, scope, made)
        return made
    }
    /// Adds a view at the end of the list, the others written back as they were.
    static func add(_ defaults: UserDefaults, _ scope: Scope, _ view: View) {
        write(defaults, scope, load(defaults, scope) + [view])
    }
    @discardableResult
    static func update(_ defaults: UserDefaults, _ scope: Scope, id: String, _ state: State) -> View? {
        var views = load(defaults, scope)
        guard let index = views.firstIndex(where: { $0.id == id }) else { return nil }
        let old = views[index]
        var made = view(scope, name: old.name, state, id: id)
        made.unknown = old.unknown
        if old.schema == schema {
            made.query.unknown = old.query.unknown
            let sort = old.sort
            // A key phones don't sort by is written back unchanged while the register sorts newest.
            if order(of: sort) == "newest", sort.key != "date" || !sort.desc, state.order == "newest" { made.sort = sort }
            // The same order keeps its fields this build doesn't know.
            if made.sort.key == sort.key, made.sort.desc == sort.desc { made.sort = sort }
        }
        views[index] = made
        write(defaults, scope, views)
        return views[index]
    }
    static func rename(_ defaults: UserDefaults, _ scope: Scope, id: String, to name: String) {
        write(defaults, scope, load(defaults, scope).map { view in
            // One this version can't read is left as it is.
            guard view.id == id, view.schema == schema else { return view }
            var renamed = view
            renamed.name = name.trimmingCharacters(in: .whitespacesAndNewlines)
            renamed.stored = nil
            return renamed
        })
    }
    /// Deletes one view; what it returns puts it back where it was.
    @discardableResult
    static func delete(_ defaults: UserDefaults, _ scope: Scope, id: String) -> () -> Void {
        let views = load(defaults, scope)
        write(defaults, scope, views.filter { $0.id != id })
        return {
            var now = load(defaults, scope)
            guard let index = views.firstIndex(where: { $0.id == id }), !now.contains(where: { $0.id == id }) else { return }
            now.insert(views[index], at: min(index, now.count))
            write(defaults, scope, now)
        }
    }
    /// Puts a repaired view in the place of the one it repairs.
    static func replace(_ defaults: UserDefaults, _ scope: Scope, with view: View) {
        write(defaults, scope, load(defaults, scope).map { $0.id == view.id ? view : $0 })
    }

    // MARK: Permanent removal

    private static func budget(ofKey key: String) -> String? {
        guard key.hasPrefix(prefix) else { return nil }
        let rest = key.dropFirst(prefix.count)
        guard let colon = rest.firstIndex(of: ":") else { return nil }
        return String(rest[rest.index(after: colon)...])
    }
    /// The key a library entry's views are kept under: its file's, as `BudgetStore.budgetKey` gives the open budget's.
    static func key(of entry: JSON) -> String {
        let path = entry.text("path")
        return path.isEmpty ? entry.text("id") : BudgetStore.key(forDatabase: path)
    }
    /// Forgets a budget's views for every profile: it was removed for good.
    static func forget(_ defaults: UserDefaults, budget: String) {
        for key in defaults.dictionaryRepresentation().keys where self.budget(ofKey: key) == budget { defaults.removeObject(forKey: key) }
    }
    /// Forgets the views of budgets the library lists as purged. Trash keeps them, to come back with the budget on Restore.
    static func forgetPurged(_ defaults: UserDefaults, entries: [JSON]) {
        for entry in entries where entry.text("lifecycle") == "purged" { forget(defaults, budget: key(of: entry)) }
    }

    // MARK: Opening

    /// The chips this register can show, one of each (`saved_view_problems`'s slots): a view with
    /// any other, or two for one slot, can't open here as saved.
    static let slots: JSON = [["status", "approval"], ["flag"], ["category", "categorization"], ["amount>="], ["amount<="]]

    /// What stops each view opening as saved in the open budget, by id: the engine's read of the
    /// views as stored (`saved_view_problems`, search/views.rs). Hidden categories, archived
    /// subcategories and closed accounts with history are all still there, so they're no problem.
    /// Every view is `unreadable` when the engine can't say, so none opens as more than it showed.
    static func problems(_ views: [View]) -> [String: [Problem]] {
        guard !views.isEmpty else { return [:] }
        let sent = views.map { view -> JSON in
            if let stored = view.stored, let json = try? JSON.parse(Data(stored.utf8)) { return json }
            return view.schema == schema ? json(of: view) : ["id": .string(view.id), "schema": .int(Int64(view.newer ? schema + 1 : 0))]
        }
        guard let read = try? NativeCore.service("saved_view_problems", ["views": .array(sent), "slots": slots]) else {
            return Dictionary(views.map { ($0.id, [Problem.unreadable]) }, uniquingKeysWith: { first, _ in first })
        }
        var found: [String: [Problem]] = [:]
        for entry in read.rows("views") { found[entry.text("id")] = entry["problems"].array.compactMap { Problem(rawValue: $0.string) } }
        return found
    }

    /// One view's problems (`problems(_:)`).
    static func problems(_ view: View) -> [Problem] { problems([view])[view.id] ?? [] }

    /// The view without the `problems` found: what opening it anyway lists.
    static func withoutProblems(_ view: View, _ problems: [Problem], in budget: JSON) -> View {
        var state = self.state(of: view)
        let accounts = Set(budget.rows("accounts").map { $0.text("id") })
        if !accounts.contains(state.account) { state.account = "" }
        let categories = Set(budget.rows("categories").map { $0.text("id") })
        let special = state.category == NeedsCategory || state.category == Unassigned
        // A category whose child doesn't fit goes with it, rather than list all of that category.
        let fits = !problems.contains(.subcategory) && fields(of: view)?.category?.subcategory.map { choice($0) != nil } ?? true
        if !special && (!categories.contains(state.category) || !fits) { state.category = "" }
        if state.category.isEmpty || special { state.subcategory = "" }
        return self.view(Scope(profile: "", budget: view.budget), name: view.name, state, id: view.id)
    }

    /// The register's filters a view opens on, on `today`: a preset worked out again, a custom range as saved.
    /// A view the phone can't read whole opens with its account and words alone.
    static func state(of view: View, today: String = Dates.today) -> State {
        guard let fields = fields(of: view) else { return State(account: view.account, search: view.query.text, order: view.order) }
        let preset = presets.contains(fields.dates.preset) ? fields.dates.preset : "all"
        let (from, through) = preset == "custom" ? (fields.dates.from ?? "", fields.dates.to ?? "") : range(preset, today: today)
        return State(account: view.account, search: fields.predicates.search, status: fields.predicates.status, flag: fields.predicates.flag,
                     category: fields.category?.id ?? "", preset: preset, from: from, through: through,
                     minimum: fields.predicates.minimum, maximum: fields.predicates.maximum, order: view.order,
                     subcategory: fields.category?.subcategory.flatMap(choice)?.key ?? "")
    }

    /// Whether the register shows what `view` says (to offer Update when it doesn't).
    static func shows(_ view: View, _ state: State) -> Bool {
        let made = self.view(Scope(profile: "", budget: view.budget), name: view.name, state, id: view.id)
        return self.state(of: made) == self.state(of: view) && made.account == view.account
    }
}

/// Finds the elements of a top-level array in JSON text as they're written, so a view can be
/// written back byte for byte (register contract section 4).
enum RawJSON {
    /// The text of each element of the top-level object's array `key`; nil when the text isn't
    /// shaped that way.
    static func elements(of key: String, in text: String) -> [String]? {
        let bytes = Array(text.utf8)
        var i = 0
        let space: Set<UInt8> = [0x20, 0x09, 0x0A, 0x0D]
        func skipSpace() { while i < bytes.count, space.contains(bytes[i]) { i += 1 } }
        func skipString() -> Bool {
            guard i < bytes.count, bytes[i] == 0x22 else { return false }
            i += 1
            while i < bytes.count {
                if bytes[i] == 0x5C { i += 2; continue }
                if bytes[i] == 0x22 { i += 1; return true }
                i += 1
            }
            return false
        }
        func skipValue() -> Bool {
            skipSpace()
            guard i < bytes.count else { return false }
            switch bytes[i] {
            case 0x22: return skipString()
            case 0x7B, 0x5B:
                var depth = 0
                while i < bytes.count {
                    let byte = bytes[i]
                    if byte == 0x22 { guard skipString() else { return false }; continue }
                    if byte == 0x7B || byte == 0x5B { depth += 1 }
                    if byte == 0x7D || byte == 0x5D {
                        depth -= 1
                        if depth == 0 { i += 1; return true }
                    }
                    i += 1
                }
                return false
            default:
                let end: Set<UInt8> = [0x2C, 0x7D, 0x5D, 0x20, 0x09, 0x0A, 0x0D]
                while i < bytes.count, !end.contains(bytes[i]) { i += 1 }
                return true
            }
        }
        skipSpace()
        guard i < bytes.count, bytes[i] == 0x7B else { return nil }
        i += 1
        while true {
            skipSpace()
            let start = i
            guard skipString() else { return nil }
            let name = String(decoding: bytes[(start + 1)..<(i - 1)], as: UTF8.self)
            skipSpace()
            guard i < bytes.count, bytes[i] == 0x3A else { return nil }
            i += 1
            skipSpace()
            if name == key {
                guard i < bytes.count, bytes[i] == 0x5B else { return nil }
                i += 1
                var out: [String] = []
                skipSpace()
                if i < bytes.count, bytes[i] == 0x5D { return out }
                while true {
                    skipSpace()
                    let from = i
                    guard skipValue() else { return nil }
                    out.append(String(decoding: bytes[from..<i], as: UTF8.self))
                    skipSpace()
                    guard i < bytes.count else { return nil }
                    if bytes[i] == 0x2C { i += 1; continue }
                    return bytes[i] == 0x5D ? out : nil
                }
            }
            guard skipValue() else { return nil }
            skipSpace()
            guard i < bytes.count, bytes[i] == 0x2C else { return nil }
            i += 1
        }
    }
}

/// The date presets' days and months on a day: the engine's `date_presets` (search/query.rs, the
/// register's `Dates::bounds`), for the register, its saved views and the reports alike. Rolling
/// months include this one, year to date runs to this month's end. The last day asked is kept.
enum DatePresets {
    struct Range: Equatable, Sendable {
        var from: String
        var to: String
        var fromMonth: String
        var toMonth: String
    }

    private final class Kept: @unchecked Sendable {
        let lock = NSLock()
        var day = ""
        var ranges: [String: Range] = [:]
    }
    private static let kept = Kept()

    /// Each preset's range on `today` (a day, or a month read as its first day); all dates and a
    /// custom range have none. Empty when the engine couldn't say.
    static func on(_ today: String) -> [String: Range] {
        let day = today.count == 7 ? today + "-01" : today
        kept.lock.lock()
        defer { kept.lock.unlock() }
        if kept.day == day { return kept.ranges }
        guard let read = try? NativeCore.service("date_presets", ["today": .string(day)]) else { return [:] }
        var ranges: [String: Range] = [:]
        for p in read.rows("presets") where !p["from"].isNull && !p["to"].isNull {
            ranges[p.text("preset")] = Range(from: p.text("from"), to: p.text("to"), fromMonth: p.text("fromMonth"), toMonth: p.text("toMonth"))
        }
        (kept.day, kept.ranges) = (day, ranges)
        return ranges
    }

    static func range(_ preset: String, today: String) -> Range? { on(today)[preset] }
}
