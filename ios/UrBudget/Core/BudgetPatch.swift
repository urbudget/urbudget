import Foundation

/// Applies crates/urbudget-core/src/patch.rs's patches, the ones `edit_budget` replies with, to the
/// app's copy. Android's is BudgetPatch.kt. `JSON` is a value, so a patched budget shares every
/// record the patch didn't touch with the one before it.
enum BudgetPatch {
    private static let scalars = ["name", "currency"]
    private static let collections = ["accounts", "categories", "transactions"]

    /// `base` with `patch` applied. An empty patch gives `base` back.
    static func apply(_ patch: JSON, to base: JSON) -> JSON {
        guard case .object(let change) = patch, !change.isEmpty, case .object(var next) = base else { return base }
        // The schema is a floor (format.rs): a patch never lowers it.
        if let schema = change["schemaVersion"], schema.int > (next["schemaVersion"]?.int ?? 0) {
            next.updateValue(schema, forKey: "schemaVersion")
        }
        for key in scalars {
            if let value = change[key] { next.updateValue(value, forKey: key) }
        }
        for key in collections {
            if let rows = change[key], rows.isObject { next.updateValue(.array(collection(next[key]?.array ?? [], rows)), forKey: key) }
        }
        if let rows = change["assignments"], rows.isObject {
            next.updateValue(.array(assignments(next["assignments"]?.array ?? [], rows)), forKey: "assignments")
        }
        if let extras = change["extras"], extras.isObject {
            for key in extras["delete"].array { next.removeValue(forKey: key.string) }
            for (key, value) in extras["set"].object { next.updateValue(value, forKey: key) }
            // A list that only grows comes as its new rows, after the first `from` (edit_history.rs).
            for (key, tail) in extras["append"].object {
                next.updateValue(.array(Array((next[key]?.array ?? []).prefix(Int(clamping: tail["from"].int))) + tail["rows"].array), forKey: key)
            }
        }
        return .object(next)
    }

    private static func collection(_ base: [JSON], _ change: JSON) -> [JSON] {
        let gone = Set(change["delete"].array.map(\.string))
        let writes = change.rows("upsert")
        // One row is the common register edit. Avoid a dictionary of every id.
        if gone.isEmpty, writes.count == 1, change["order"].isNull {
            let id = writes[0].text("id")
            var rows = base.filter(\.isObject)
            if let at = rows.lastIndex(where: { $0.text("id") == id }) {
                rows[at] = writes[0]
            } else {
                rows.append(writes[0])
            }
            return rows
        }
        // Keep only the changed rows indexed. Repeated ids take their final
        // value, but append in the order of their first occurrence.
        var pending: [String: JSON] = [:]
        for row in writes { pending[row.text("id")] = row }
        var rows: [JSON] = []
        rows.reserveCapacity(base.count + writes.count)
        for row in base where row.isObject {
            let id = row.text("id")
            if !gone.contains(id) { rows.append(pending.removeValue(forKey: id) ?? row) }
        }
        for row in writes {
            if let added = pending.removeValue(forKey: row.text("id")) { rows.append(added) }
        }
        if case .array(let order) = change["order"] {
            var rank: [String: Int] = [:]
            for (at, id) in order.enumerated() { rank[id.string] = at }
            // Stable: ids the order doesn't name go last, as they lay.
            rows = rows.enumerated().sorted { a, b in
                let left = rank[a.element.text("id")] ?? Int.max, right = rank[b.element.text("id")] ?? Int.max
                return left == right ? a.offset < b.offset : left < right
            }.map(\.element)
        }
        return rows
    }

    private struct AssignmentKey: Hashable {
        var month: String
        var category: String
        init(_ row: JSON) { month = row.text("month"); category = row.text("categoryId") }
    }

    private static func assignments(_ base: [JSON], _ change: JSON) -> [JSON] {
        let gone = Set(change.rows("delete").map(AssignmentKey.init))
        var rows = base.filter { $0.isObject && !gone.contains(AssignmentKey($0)) }
        var index: [AssignmentKey: Int] = [:]
        for (at, row) in rows.enumerated() { index[AssignmentKey(row)] = at }
        for row in change.rows("upsert") {
            let key = AssignmentKey(row)
            if let at = index[key] { rows[at] = row } else { index[key] = rows.count; rows.append(row) }
        }
        return rows
    }
}
