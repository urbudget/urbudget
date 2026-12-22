import Foundation

/// This app's own sources for search (Request 57): its saved views by name, and its attention
/// groups as the engine's `ClientAttentionState` (attention.rs): a kind, how sure it is, a count and
/// an opaque handle, never what's in them. The budget's own groups (overspent, bills, Needs a
/// category…) are the engine's; nothing the engine counts is counted here.
///
/// iPhone and iPad send two kinds:
/// - `savedViewRepair`: this budget's saved views that can't open as saved and that this build can
///   repair (a deleted account, category or subcategory); a newer schema or an unreadable one isn't
///   a repair.
/// - `syncReview`: this budget in the last sync's report in a state left for the person (the More
///   badge's states). Signed out, there's no group; signed in before a sync has reported, it's
///   `unavailable`, never an all-clear.
/// `importReview` isn't sent: downloaded bank activity waits for review only while Bank
/// connections is open, so between visits nothing is waiting.
enum SearchClientSourcesReader {
    static let syncHandle = "sync-review"
    static let savedViewsHandle = "saved-views-repair"
    /// The sync states that leave a budget for the person (`SyncCoordinator.conflicts`).
    static let syncReviewStates: Set<String> = ["error", "update_app", "recovery", "subscription_required"]

    /// - Parameters:
    ///   - profile: the saved views' profile, or nil while the signed-in profile isn't known (no views yet).
    ///   - budgetId: the open budget's identity, as the engine is told (`budgetKey`).
    ///   - problems: each view's (`SavedViews.problems`), by id.
    static func make(profile: String?, budgetId: String, sync: JSON?, views: [SavedViews.View], problems: [String: [SavedViews.Problem]],
                     asOf: Date = Date()) -> SearchClientSources {
        var groups: [SearchClientAttentionGroup] = []
        if profile == nil {
            groups.append(.init(kind: "savedViewRepair", availability: "unavailable", count: nil, destination: "savedViews.repair", handle: savedViewsHandle))
        } else {
            let repairs = views.count { repairable(problems[$0.id] ?? []) }
            groups.append(.init(kind: "savedViewRepair", availability: "complete", count: repairs, destination: "savedViews.repair", handle: savedViewsHandle))
        }
        if let sync, !sync.text("email").isEmpty {
            let report = sync["sync"]["last"]
            if report.isObject {
                let waiting = report.rows("budgets").count { $0.text("id") == budgetId && syncReviewStates.contains($0.text("state")) }
                groups.append(.init(kind: "syncReview", availability: "complete", count: waiting, destination: "sync.review", handle: syncHandle))
            } else {
                groups.append(.init(kind: "syncReview", availability: "unavailable", count: nil, destination: "sync.review", handle: syncHandle))
            }
        }
        let refs = views.map { view in
            SearchSavedViewRef(id: view.id, name: view.name, account: view.account, broken: !(problems[view.id] ?? []).isEmpty)
        }
        var attention = SearchClientAttention(profileId: profile ?? "local", budgetId: budgetId, sourceRevision: "", asOf: "", groups: groups)
        // The revision is of what was summarized, not of when: the same summary twice is the same revision.
        let summarized = revision(of: SearchClientSources(savedViews: refs, attention: attention))
        attention.sourceRevision = summarized
        attention.asOf = Self.instant(asOf)
        return SearchClientSources(savedViews: refs, attention: attention)
    }

    /// A problem this build repairs: a deleted account, category or subcategory, and nothing else.
    static func repairable(_ problems: [SavedViews.Problem]) -> Bool {
        !problems.isEmpty && problems.allSatisfy { [.account, .category, .subcategory].contains($0) }
    }

    /// What was summarized, as one short text: the same sources give the same revision.
    static func revision(of sources: SearchClientSources) -> String {
        var plain = sources
        plain.attention?.sourceRevision = ""
        plain.attention?.asOf = ""
        let json = (try? JSON(encoding: plain)) ?? .null
        return "ios:" + SavedViews.fnv1a64(CanonicalJSON.string(json))
    }

    /// Opening a group's destination: its handle still names members, checked against the sources
    /// as they are now (attention.rs: "the client revalidates its handle before opening").
    static func stillHas(_ handle: String, in sources: SearchClientSources?) -> Bool {
        guard let group = sources?.attention?.groups.first(where: { $0.handle == handle }) else { return false }
        return group.availability != "unavailable" && (group.count ?? 0) > 0
    }

    private static func instant(_ date: Date) -> String {
        let format = ISO8601DateFormatter()
        format.formatOptions = [.withInternetDateTime]
        return format.string(from: date)
    }
}
