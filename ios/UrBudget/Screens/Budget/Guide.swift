import SwiftUI

/// The optional guide for people new to envelope budgeting (docs/plans/learn-the-method.md): How
/// budgeting works in five cards, a tour of Budget, and one tip at a time on a new budget. What the
/// cards and tips say, and which tip a budget is at, are the engine's (guide.rs), as on desktop and
/// Android; this is what the app decides itself.
enum Guide {
    /// The tips seen on this device, their ids comma-separated.
    static let seenKey = "guide.seen"
    /// The switch in Settings: tips show unless it's "off".
    static let tipsKey = "guide.tips"

    /// The ids of the tips seen, in the order they were, from what's kept.
    static func seen(_ stored: String?) -> [String] {
        var ids: [String] = []
        for part in (stored ?? "").split(separator: ",") {
            let id = part.trimmingCharacters(in: .whitespaces)
            if !id.isEmpty && !ids.contains(id) { ids.append(id) }
        }
        return ids
    }

    /// What's kept once `id` has been seen too.
    static func marking(_ id: String, seen stored: String?) -> String {
        let ids = seen(stored)
        return (ids.contains(id) || id.isEmpty ? ids : ids + [id]).joined(separator: ",")
    }

    /// Whether tips show: on unless the switch says "off".
    static func tipsOn(_ stored: String?) -> Bool { stored != "off" }

    /// Whether Budget asks for a tip at all: only on today's month, with the switch on.
    static func asksForTip(month: String, currentMonth: String, tipsOn: Bool) -> Bool {
        tipsOn && month == currentMonth
    }

    /// Whether a tip shows beside the getting-started steps: those teach the rest by doing them,
    /// so only the welcome shows with them.
    static func shows(_ tip: String, checklist: Bool) -> Bool { !checklist || tip == "welcome" }

    /// A tip's sentence with the amount and month it leaves for the app filled in.
    static func filled(_ text: String, amount: String?, month: String?) -> String {
        var text = text
        if let amount { text = text.replacingOccurrences(of: "{amount}", with: amount) }
        if let month { text = text.replacingOccurrences(of: "{month}", with: month) }
        return text
    }

    /// The tour's stops whose controls are on screen, in the tour's order: most of the control
    /// inside `visible`. A stop whose control isn't there (no categories yet) is left out.
    static func keptStops(_ frames: [GuideStop: CGRect], visible: CGRect) -> [GuideStop] {
        GuideStop.allCases.filter { stop in
            guard let frame = frames[stop], frame.width >= 1, frame.height >= 1 else { return false }
            let shown = frame.intersection(visible)
            return !shown.isNull && shown.width * shown.height >= 0.6 * frame.width * frame.height
        }
    }

    /// The urbudget.app page a tip's guide button opens. The phones open only the pages made for
    /// them, without the site's navigation, checkout or account links (web/README.md); any other
    /// page opens the app's guide, which covers it.
    static func sitePath(_ path: String?) -> String {
        let made = [AppGuide.path, "/privacy/app/"]
        guard let path, made.contains(where: { path.hasPrefix($0) }) else { return AppGuide.path }
        return path
    }

    /// The engine's request for the tip a budget is at on `month`.
    static func tipParams(month: String, today: String, seen: [String]) -> JSON {
        ["month": .string(month), "today": .string(today), "seen": JSON(seen)]
    }

    /// The cards of the engine's `guideLesson` reply.
    static func cards(_ reply: JSON) -> [GuideCard] {
        reply.rows("cards").map { card in
            GuideCard(id: card.text("id"), title: card.text("title"), text: card.text("text"),
                      rows: card.rows("rows").map(GuideRow.init), total: card["total"].isObject ? GuideRow(card["total"]) : nil)
        }
    }

    /// The tip of the engine's `guideTip` reply; none for null.
    static func tip(_ reply: JSON) -> GuideTip? {
        guard reply.isObject, !reply.text("id").isEmpty else { return nil }
        func action(_ value: JSON) -> GuideTip.Action? {
            value.isObject ? GuideTip.Action(kind: value.text("kind"), label: value.text("label")) : nil
        }
        return GuideTip(id: reply.text("id"), title: reply.text("title"), text: reply.text("text"),
                        action: action(reply["action"]) ?? GuideTip.Action(kind: "done", label: String(localized: "Done")),
                        other: action(reply["other"]),
                        amount: reply.has("amount") && !reply["amount"].isNull ? reply.long("amount") : nil,
                        categoryId: reply.text("categoryId").isEmpty ? nil : reply.text("categoryId"),
                        path: reply.text("path").isEmpty ? nil : reply.text("path"))
    }

    /// The method in five cards, in the language in use; none if the engine can't say.
    static func lesson() -> [GuideCard] {
        (try? NativeCore.engine("guideLesson")).map(cards) ?? []
    }
}

/// One card of How budgeting works.
struct GuideCard: Identifiable, Equatable {
    var id: String
    var title: String
    var text: String
    var rows: [GuideRow]
    /// The line under the rows that sums them up.
    var total: GuideRow?
}

/// A line of a card's example, in cents: "before → amount" where it changed.
struct GuideRow: Equatable {
    var label: String
    var amount: Int64
    var before: Int64?
    /// "positive", "negative" or "attention"; nil for plain.
    var tone: String?

    init(label: String, amount: Int64, before: Int64? = nil, tone: String? = nil) {
        self.label = label
        self.amount = amount
        self.before = before
        self.tone = tone
    }

    init(_ json: JSON) {
        self.init(label: json.text("label"), amount: json.long("amount"),
                  before: json.has("before") && !json["before"].isNull ? json.long("before") : nil,
                  tone: json.text("tone").isEmpty ? nil : json.text("tone"))
    }
}

/// The one tip a new budget is at: what it says, its button, and what that's about.
struct GuideTip: Equatable {
    struct Action: Equatable {
        /// "lesson", "tour", "cover", "assign", "guide" or "done".
        var kind: String
        var label: String
    }

    var id: String
    var title: String
    /// With `{amount}` and `{month}` for the app to fill in.
    var text: String
    var action: Action
    /// A quieter second way on (the welcome's tour).
    var other: Action?
    var amount: Int64?
    var categoryId: String?
    var path: String?
}

/// The tour's stops on Budget, in order.
enum GuideStop: String, CaseIterable, Hashable, Sendable {
    case unassigned, assigned, available, add, month

    /// What the bubble says at the stop (the phones' words: "Tap").
    var text: String {
        switch self {
        case .unassigned: return String(localized: "Unassigned is money without a job yet. Tap it to give it one. When it says 0, all of your money has a job.")
        case .assigned: return String(localized: "Assigned is what you've put in this category this month. Tap it to change it.")
        case .available: return String(localized: "Available is what's left to spend. Green is fine; red means overspent: tap it to move money over.")
        case .add: return String(localized: "Add what you spend here. Each purchase comes out of its category.")
        case .month: return String(localized: "Each month starts with what was left in every category. Come back when money comes in.")
        }
    }
}

/// The tour of Budget: where its stops' controls are, and which stop it's at while it runs. Asked
/// for from a tip, the lesson or Help; the tabs go to Budget, which starts it once it's laid out,
/// and the tabs draw it over everything (`GuideTourLayer`).
@MainActor @Observable
final class GuideTour {
    static let shared = GuideTour()

    /// Where each stop's control is in the window, as Budget lays it out.
    private(set) var frames: [GuideStop: CGRect] = [:]
    /// Which view put each frame there, so one leaving doesn't take another's away.
    @ObservationIgnored private var owners: [GuideStop: UUID] = [:]
    /// The window less its bars and edges, where a control counts as on screen.
    var visible: CGRect = .zero
    /// The stops of the tour running; empty when none is.
    private(set) var stops: [GuideStop] = []
    private(set) var step = 0
    /// A tour asked for and not yet started: Budget starts it.
    private(set) var request: UUID?

    var current: GuideStop? { stops.indices.contains(step) ? stops[step] : nil }
    var running: Bool { current != nil }

    func ask() { request = UUID() }

    /// Starts at the first stop whose control is on screen; with none, there's no tour.
    func begin() {
        request = nil
        stops = Guide.keptStops(frames, visible: visible)
        step = 0
    }

    func next() {
        if step + 1 < stops.count { step += 1 } else { end() }
    }

    func end() {
        request = nil
        stops = []
        step = 0
    }

    func place(_ stop: GuideStop, _ frame: CGRect, owner: UUID) {
        owners[stop] = owner
        if frames[stop] != frame { frames[stop] = frame }
    }

    func remove(_ stop: GuideStop, owner: UUID) {
        guard owners[stop] == owner else { return }
        owners[stop] = nil
        frames[stop] = nil
    }
}

extension View {
    /// Marks this view as the control a stop of the tour points at, while `active`.
    func guideTarget(_ stop: GuideStop, _ active: Bool = true) -> some View {
        background { if active { GuideTargetMark(stop: stop) } }
    }
}

/// Reports where a stop's control is, in window coordinates, which hold across the list's cells
/// and the bar's items alike. It reports again whenever the control appears, not only when it
/// moves: Budget's controls leave the tour's map while another tab shows, and come back unmoved
/// (a tour started from Settings).
private struct GuideTargetMark: View {
    var stop: GuideStop
    @State private var owner = UUID()

    var body: some View {
        GeometryReader { proxy in
            let frame = proxy.frame(in: .global)
            Color.clear
                .onAppear { GuideTour.shared.place(stop, frame, owner: owner) }
                .onChange(of: frame) { _, frame in GuideTour.shared.place(stop, frame, owner: owner) }
                .onDisappear { GuideTour.shared.remove(stop, owner: owner) }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
