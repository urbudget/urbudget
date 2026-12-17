import Foundation

// Subcategories, as crates/urbudget-core/src/subcategories.rs reads them (Request 35): optional
// detail under an ordinary category, kept in the budget's `subcategories` list, with a line's
// choice in its split's `subcategoryId`. Money stays the parent's. The engine checks every write;
// this reads. Unknown fields travel untouched: the budget stays JSON (BudgetPatch.swift).

/// One definition. `archived`: kept on past lines and schedules, not offered for new ones.
struct Subcategory: Equatable, Hashable, Sendable {
    var id: String
    var categoryId: String
    var name: String
    var archived: Bool
}

/// How a stored choice reads: none, a child of the line's category (archived or not), or one that
/// doesn't hold here, which counts as the parent's own spending and stays as it is.
enum SubcategoryResolution: Equatable, Sendable {
    enum Reason: String, Sendable { case unknown, ambiguous, otherParent, ineligible }
    case plain
    case valid(Subcategory)
    case unavailable(Reason)
}

/// Rust's `char::is_whitespace` (Unicode White_Space), by scalar: a space followed by a combining
/// mark is one Swift Character, but Rust splits at the space.
private func isWhiteSpace(_ scalar: Unicode.Scalar) -> Bool {
    switch scalar.value {
    case 0x09...0x0D, 0x20, 0x85, 0xA0, 0x1680, 0x2000...0x200A, 0x2028, 0x2029, 0x202F, 0x205F, 0x3000: return true
    default: return false
    }
}

/// How subcategory names compare within a category: white space runs as one space, trimmed,
/// lowercased (`subcategories::name_key`). Display keeps the name as typed.
func subcategoryNameKey(_ name: String) -> String {
    var words: [String] = []
    var word = String.UnicodeScalarView()
    for scalar in name.unicodeScalars {
        if isWhiteSpace(scalar) {
            if !word.isEmpty { words.append(String(word)); word = String.UnicodeScalarView() }
        } else {
            word.append(scalar)
        }
    }
    if !word.isEmpty { words.append(String(word)) }
    return words.joined(separator: " ").lowercased()
}

/// Rust's account types (investments.rs `ACCOUNT_TYPES`), for the type an account states.
private let statedTypes: Set<String> = [
    "checking", "savings", "cash", "creditCard", "lineOfCredit", "investment", "retirement", "property", "vehicle",
    "receivable", "otherAsset", "mortgage", "autoLoan", "studentLoan", "personalLoan", "medicalDebt", "otherDebt", "otherLiability",
]
private let investedTypes: Set<String> = ["investment", "retirement", "otherAsset"]

/// A field's text, or nil when it is missing, null or not text (Rust reads only strings).
private func stringAt(_ value: JSON, _ key: String) -> String? {
    if case .string(let text) = value[key] { return text }
    return nil
}

/// A budget's subcategories, indexed once per budget revision.
struct SubcategoryIndex: Sendable {
    /// Every definition, in saved order.
    let list: [Subcategory]
    private let counts: [String: Int]
    private let byId: [String: Subcategory]
    private let byParent: [String: [Subcategory]]
    private let categoryNames: [String: String]
    private let ordinary: Set<String>
    private let onBudget: [String: Bool]
    private let invested: Set<String>

    init(budget: JSON) {
        list = budget.rows("subcategories").compactMap { d in
            guard let id = stringAt(d, "id"), let categoryId = stringAt(d, "categoryId"), let name = stringAt(d, "name") else { return nil }
            return Subcategory(id: id, categoryId: categoryId, name: name, archived: d.flag("archived"))
        }
        var counts: [String: Int] = [:]
        for s in list { counts[s.id, default: 0] += 1 }
        self.counts = counts
        var byId: [String: Subcategory] = [:]
        var byParent: [String: [Subcategory]] = [:]
        for s in list {
            if counts[s.id] == 1 { byId[s.id] = s }
            byParent[s.categoryId, default: []].append(s)
        }
        self.byId = byId
        self.byParent = byParent
        var names: [String: String] = [:]
        var ordinary: Set<String> = []
        for c in budget.rows("categories") {
            guard let id = stringAt(c, "id") else { continue }
            let name = stringAt(c, "name") ?? ""
            names[id] = name
            let placeholder = id == "local-uncategorized" || name == "Uncategorized" || name == "Uncategorized Transactions"
            if stringAt(c, "paymentAccountId") == nil && !placeholder { ordinary.insert(id) }
        }
        categoryNames = names
        self.ordinary = ordinary
        var onBudget: [String: Bool] = [:]
        for a in budget.rows("accounts") {
            guard let id = stringAt(a, "id") else { continue }
            onBudget[id] = stringAt(a, "kind") != "tracking" && a.flag("onBudget", true)
        }
        self.onBudget = onBudget
        let valued = Set(budget.rows("investments").filter { !$0["values"].array.isEmpty }.compactMap { stringAt($0, "accountId") })
        invested = Set(budget.rows("accounts").compactMap { a -> String? in
            guard let id = stringAt(a, "id"), onBudget[id] == false else { return nil }
            let own = stringAt(a, "accountType").flatMap { statedTypes.contains($0) ? $0 : nil }
            let source = stringAt(a["source"], "type").flatMap { statedTypes.contains($0) ? $0 : nil }
            return valued.contains(id) || investedTypes.contains(own ?? source ?? "") ? id : nil
        })
    }

    /// The definition with this id, unless none or several have it.
    func get(_ id: String) -> Subcategory? { byId[id] }
    /// A category's children that can be picked by id, archived ones included, in saved order.
    func children(_ categoryId: String) -> [Subcategory] { (byParent[categoryId] ?? []).filter { counts[$0.id] == 1 } }
    /// Whether a category can have children: an existing, ordinary spending category.
    func canHaveChildren(_ categoryId: String?) -> Bool { categoryId.map(ordinary.contains) ?? false }

    /// Whether a line can carry detail: category-backed spending or refunds with a budget side. A
    /// transfer across the budget's edge counts on its budget side, unless the other is invested.
    func eligible(transaction: JSON, line: JSON) -> Bool {
        guard canHaveChildren(stringAt(line, "categoryId")), let account = stringAt(transaction, "accountId") else { return false }
        return carries(account: account, transfer: stringAt(line, "transferAccountId") ?? stringAt(transaction, "transferAccountId"))
    }

    /// Whether a line of an ordinary category in `account`, moving money to `transfer` if any, could
    /// carry detail: what an editor asks before offering subcategories.
    func carries(account: String, transfer: String?) -> Bool {
        guard let here = onBudget[account] else { return false }
        guard let peer = transfer, !peer.isEmpty else { return here }
        guard let there = onBudget[peer] else { return false }
        return there != here && !invested.contains(here ? peer : account)
    }

    /// The children a new choice may name: an ordinary category's active ones, in saved order.
    func activeChildren(_ categoryId: String?) -> [Subcategory] {
        guard let categoryId, canHaveChildren(categoryId) else { return [] }
        return children(categoryId).filter { !$0.archived }
    }

    /// A subcategory's name as lists show it: same-named children of one parent (offline additions)
    /// get their place in id order, "Coffee (2)", until one is renamed.
    func displayName(_ s: Subcategory) -> String {
        let key = subcategoryNameKey(s.name)
        let same = (byParent[s.categoryId] ?? []).filter { subcategoryNameKey($0.name) == key }.count
        return same > 1 ? String(localized: "\(s.name) (\(ordinal(s).formatted()))", comment: "Two subcategories of one category with the same name (added offline on two devices): its place among them, \"Coffee (2)\".") : s.name
    }

    /// "Food & Drinks › Coffee", each name isolated for right-to-left text.
    func pathText(_ s: Subcategory) -> String { subcategoryPath(categoryNames[s.categoryId] ?? "", displayName(s)) }

    /// What a line shows for its category: its path when it carries a child that holds (archived
    /// ones too: history keeps its label), else its category's name; nil with no category.
    func lineName(transaction: JSON, line: JSON) -> String? {
        guard let category = stringAt(line, "categoryId"), let parent = categoryNames[category] else { return nil }
        if case .valid(let s) = resolve(transaction: transaction, line: line) { return subcategoryPath(parent, displayName(s)) }
        return parent
    }

    /// Which lines a filter, a report or a saved view means under a category, as Rust's
    /// `subcategories::Selector` reads it (brief 08's filters use this).
    func matches(transaction: JSON, line: JSON, selector: SubcategorySelector) -> Bool {
        guard stringAt(line, "categoryId") == selector.categoryId else { return false }
        var child: String?
        if case .valid(let s) = resolve(transaction: transaction, line: line) { child = s.id }
        switch selector.detail {
        case .all: return true
        case .plain: return child == nil
        case .child: return child != nil && child == selector.subcategoryId
        }
    }

    /// The child a saved line keeps from an editor's choice (`line` as it will be saved, its
    /// `subcategoryId` the one chosen). A choice that holds is written; one the line can no longer
    /// carry goes, unless it's `saved`'s own left as it was (stale data stays until changed on
    /// purpose). A payee's suggestion (`activeOnly`) is written only while its child is active.
    func childToSave(transaction: JSON, line: JSON, saved: JSON?, activeOnly: Bool = false) -> String? {
        guard let child = stringAt(line, "subcategoryId"), !child.isEmpty else { return nil }
        if let saved, stringAt(saved, "categoryId") == stringAt(line, "categoryId"), stringAt(saved, "subcategoryId") == child { return child }
        guard case .valid(let s) = resolve(transaction: transaction, line: line) else { return nil }
        return activeOnly && s.archived ? nil : child
    }

    private func resolve(_ categoryId: String?, _ child: String?, canCarry: () -> Bool) -> SubcategoryResolution {
        guard let child else { return .plain }
        let count = counts[child] ?? 0
        if count == 0 { return .unavailable(.unknown) }
        if count > 1 { return .unavailable(.ambiguous) }
        guard let s = byId[child], s.categoryId == categoryId else { return .unavailable(.otherParent) }
        return canCarry() ? .valid(s) : .unavailable(.ineligible)
    }

    func resolve(transaction: JSON, line: JSON) -> SubcategoryResolution {
        resolve(stringAt(line, "categoryId"), stringAt(line, "subcategoryId")) { eligible(transaction: transaction, line: line) }
    }
    /// A saved payee's or payee rule's default.
    func resolveDefault(_ record: JSON) -> SubcategoryResolution {
        let category = stringAt(record, "categoryId")
        return resolve(category, stringAt(record, "subcategoryId")) { canHaveChildren(category) }
    }

    /// The parent's name and the child's, for display.
    func path(_ s: Subcategory) -> [String] { [categoryNames[s.categoryId] ?? "", s.name] }
    /// 1, or its place in id order among same-named children of its parent (offline additions).
    func ordinal(_ s: Subcategory) -> Int {
        let key = subcategoryNameKey(s.name)
        let same = (byParent[s.categoryId] ?? []).filter { subcategoryNameKey($0.name) == key }.map(\.id).sorted(by: byCodeUnits)
        return (same.firstIndex(of: s.id) ?? 0) + 1
    }
    /// The child of `categoryId` named `name` as names compare, the first by id, archived included.
    func named(_ categoryId: String, _ name: String) -> Subcategory? {
        let key = subcategoryNameKey(name)
        return (byParent[categoryId] ?? []).filter { subcategoryNameKey($0.name) == key }.min { byCodeUnits($0.id, $1.id) }
    }
}

/// Text isolated for right-to-left display: a name keeps its own direction inside a path.
func isolate(_ text: String) -> String { "\u{2068}\(text)\u{2069}" }

/// A path as the app shows it, "Food & Drinks › Coffee", each name isolated.
func subcategoryPath(_ category: String, _ subcategory: String) -> String {
    let parent = isolate(category), child = isolate(subcategory)
    return String(localized: "\(parent) › \(child)", comment: "A line's category with its subcategory: \"Food & Drinks › Coffee\". Each name arrives already isolated for right-to-left text.")
}

/// Which lines under a category a filter means: all, the category's own spending (a child that
/// doesn't hold counts as its own) or one child.
struct SubcategorySelector: Equatable, Sendable {
    enum Detail: String, Sendable { case all, plain, child }
    var categoryId: String
    var detail: Detail = .all
    var subcategoryId: String?
}

/// Rust orders ids by their bytes; for ids, UTF-8 byte order is Unicode scalar order.
private func byCodeUnits(_ a: String, _ b: String) -> Bool { a.unicodeScalars.lexicographicallyPrecedes(b.unicodeScalars) }
