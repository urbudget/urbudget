import SwiftUI
import WidgetKit

// The widgets as they draw, shared by the extension and the app (whose tests render them). Each
// takes a WidgetContext: the file the app wrote, the day, and Settings › Widgets.

/// The widget's size: WidgetKit's, or the one a test sets (`shownFamily`), since WidgetKit's
/// can't be set outside a widget.
@propertyWrapper
struct ShownFamily: DynamicProperty {
    @Environment(\.widgetFamily) private var system
    @Environment(\.shownFamily) private var forced
    var wrappedValue: WidgetFamily { forced ?? system }
}

private struct ShownFamilyKey: EnvironmentKey {
    static let defaultValue: WidgetFamily? = nil
}

extension EnvironmentValues {
    var shownFamily: WidgetFamily? {
        get { self[ShownFamilyKey.self] }
        set { self[ShownFamilyKey.self] = newValue }
    }
}

/// What every widget sits in: its background, the app's language and direction, and the state
/// shown before there's a budget or once its figures are of an earlier month.
struct WidgetFrame<Content: View>: View {
    var context: WidgetContext?
    var background: Color = .wgSurface
    @ViewBuilder var content: (WidgetContext) -> Content
    @ShownFamily private var family

    var body: some View {
        Group {
            if let context, context.snapshot != nil {
                content(context)
            } else {
                WidgetEmpty(context: context)
            }
        }
        .environment(\.layoutDirection, context?.rightToLeft == true ? .rightToLeft : .leftToRight)
        .environment(\.locale, context?.locale ?? .current)
        .containerBackground(for: .widget) { context?.snapshot != nil ? background : Color.wgSurface }
    }
}

/// No budget yet, or figures from an earlier month.
struct WidgetEmpty: View {
    var context: WidgetContext?
    /// Said instead: a widget that needs figures a newer app writes.
    var say: String?
    @ShownFamily private var family

    private var message: String {
        if let say { return say }
        guard let context else { return String(localized: "Open UrBudget to set up your budget.") }
        return context.stale ? context.t("Open UrBudget to update this month's figures.") : context.t("Open UrBudget to set up your budget.")
    }

    var body: some View {
        switch family {
        case .accessoryInline:
            Text(verbatim: "UrBudget")
        case .accessoryCircular:
            Image(systemName: "envelope.open").font(.title2).widgetAccentable()
        case .accessoryRectangular:
            VStack(alignment: .leading) {
                Text(verbatim: "UrBudget").font(.headline)
                Text(message).font(.caption).lineLimit(2)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        default:
            VStack(alignment: .leading, spacing: 8) {
                UrBudgetMark().frame(width: 28, height: 28)
                Spacer(minLength: 0)
                Text(message).font(.system(size: 14, weight: .semibold)).foregroundStyle(Color.wgText)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .widgetURL(WidgetLink.budget)
        }
    }
}

/// The app's icon, drawn: the U pocket with its coins.
struct UrBudgetMark: View {
    var body: some View {
        GeometryReader { geometry in
            let s = geometry.size.width / 1024
            ZStack {
                RoundedRectangle(cornerRadius: 212 * s, style: .continuous).fill(Color(red: 0x6D / 255, green: 0x4A / 255, blue: 0xE8 / 255))
                Path { p in
                    p.move(to: CGPoint(x: 267 * s, y: 330 * s))
                    p.addLine(to: CGPoint(x: 267 * s, y: 620 * s))
                    p.addArc(center: CGPoint(x: 377 * s, y: 620 * s), radius: 110 * s, startAngle: .degrees(180), endAngle: .degrees(90), clockwise: true)
                    p.addLine(to: CGPoint(x: 497 * s, y: 730 * s))
                    p.addArc(center: CGPoint(x: 497 * s, y: 620 * s), radius: 110 * s, startAngle: .degrees(90), endAngle: .degrees(0), clockwise: true)
                    p.addLine(to: CGPoint(x: 607 * s, y: 430 * s))
                    p.addQuadCurve(to: CGPoint(x: 757 * s, y: 302 * s), control: CGPoint(x: 607 * s, y: 300 * s))
                }
                .stroke(.white, style: StrokeStyle(lineWidth: 110 * s, lineCap: .round, lineJoin: .round))
                ForEach(Array([(349.0, 595.0), (363.0, 501.0), (341.0, 407.0)].enumerated()), id: \.offset) { _, origin in
                    Capsule().fill(Color(red: 0xFB / 255, green: 0xBF / 255, blue: 0x24 / 255))
                        .frame(width: 172 * s, height: 60 * s)
                        .position(x: (origin.0 + 86) * s, y: (origin.1 + 30) * s)
                }
            }
        }
        .aspectRatio(1, contentMode: .fit)
        .environment(\.layoutDirection, .leftToRight)
    }
}

// MARK: - Parts

/// A panel inside a widget (a nudge, a chip, a total): the band's grey in full colour; where the
/// system tints the widget, a faint wash, so the words on it keep their contrast.
struct WidgetPanel: ViewModifier {
    var radius: CGFloat
    var fill: Color = .wgBand
    @Environment(\.widgetRenderingMode) private var mode

    func body(content: Content) -> some View {
        content.background(mode == .fullColor ? fill : Color.primary.opacity(0.12), in: RoundedRectangle(cornerRadius: radius, style: .continuous))
    }
}

extension View {
    func widgetPanel(_ radius: CGFloat, fill: Color = .wgBand) -> some View { modifier(WidgetPanel(radius: radius, fill: fill)) }
}

struct WidgetCaption: View {
    var text: String
    var symbol: String?
    var brand = false

    var body: some View {
        HStack(spacing: 5) {
            if let symbol {
                Image(systemName: symbol).font(.system(size: 12, weight: .semibold)).foregroundStyle(brand ? Color.wgBrand : Color.wgMuted)
            }
            Text(text).font(.system(size: 13, weight: .semibold)).foregroundStyle(Color.wgMuted).lineLimit(1)
        }
    }
}

/// The Available pill: the status's colour, the amount in it; an outline where the system tints.
struct WidgetPill: View {
    var text: String
    var status: String
    var size: CGFloat = 13
    var minWidth: CGFloat = 62
    @Environment(\.widgetRenderingMode) private var mode

    var body: some View {
        let fill = Color.wgStatus(status)
        Text(text)
            .font(.system(size: size, weight: .semibold))
            .monospacedDigit()
            .lineLimit(1)
            .minimumScaleFactor(0.7)
            .foregroundStyle(mode == .fullColor ? (status == "zero" ? Color.wgMuted : Color.wgOnSolid) : Color.primary)
            .padding(.horizontal, 8)
            .padding(.vertical, 2)
            .frame(minWidth: minWidth, alignment: .trailing)
            .fixedSize()
            .background {
                if mode == .fullColor {
                    Capsule().fill(fill)
                } else {
                    Capsule().strokeBorder(Color.primary.opacity(status == "zero" ? 0.3 : 0.9), lineWidth: 1.2).widgetAccentable()
                }
            }
    }
}

struct WidgetBar: View {
    var fraction: Double
    var color: Color
    var height: CGFloat = 6

    var body: some View {
        GeometryReader { geometry in
            ZStack(alignment: .leading) {
                Capsule().fill(Color.wgZero)
                Capsule().fill(color).frame(width: max(0, min(1, fraction)) * geometry.size.width).widgetAccentable()
            }
        }
        .frame(height: height)
    }
}

/// The spent share of a category for its bar: spent of what it had, or full when overspent.
func spentFraction(_ c: WidgetSnapshot.Category) -> Double {
    if c.available < 0 { return 1 }
    let had = c.spent + c.available
    return had > 0 ? Double(c.spent) / Double(had) : 0
}

func statusInk(_ status: String) -> Color {
    switch status {
    case "positive": return .wgPositive
    case "negative": return .wgNegative
    case "underfunded", "credit": return .wgWarning
    default: return .wgMuted
    }
}

/// The words under a category's name: a day's share, overspent, or what it still needs.
private func categoryDetail(_ c: WidgetSnapshot.Category, _ context: WidgetContext) -> (String, Color) {
    if context.prefs.noAmounts {
        switch c.status {
        case "negative", "credit": return (context.t("Overspent"), .wgNegative)
        case "underfunded": return (context.t("Needs more"), .wgWarning)
        case "positive": return (context.t("On track"), .wgMuted)
        default: return (c.spent > 0 ? context.t("Fully spent") : context.t("Nothing assigned"), .wgMuted)
        }
    }
    switch c.status {
    case "negative": return (context.t("Overspent"), .wgNegative)
    case "credit": return (context.t("Card spending not set aside"), .wgWarning)
    case "underfunded": return (context.t("\(context.money(c.needed)) more needed"), .wgWarning)
    default:
        if let daily = context.daily(c) { return (context.t("\(context.money(daily)) a day"), .wgMuted) }
        return (c.spent > 0 ? context.t("Fully spent") : context.t("Nothing assigned"), .wgMuted)
    }
}

// MARK: - Left to spend

struct LeftToSpendView: View {
    var context: WidgetContext?
    var categoryId: String?
    @ShownFamily private var family

    var body: some View {
        WidgetFrame(context: context) { c in
            if let category = c.spendCategory(categoryId) {
                switch family {
                case .accessoryCircular: circular(category, c)
                case .accessoryRectangular: rectangular(category, c)
                default: small(category, c)
                }
            } else {
                Text(c.t("Add a category to your budget.")).font(.footnote).foregroundStyle(Color.wgMuted)
            }
        }
    }

    private func small(_ category: WidgetSnapshot.Category, _ c: WidgetContext) -> some View {
        let over = category.available < 0
        return VStack(alignment: .leading, spacing: 0) {
            WidgetCaption(text: category.name, symbol: nil)
            Text(c.money(category.available))
                .font(.system(size: 30, weight: .bold)).monospacedDigit()
                .foregroundStyle(statusInk(category.status))
                .lineLimit(1).minimumScaleFactor(0.5)
                .privacySensitive(c.prefs.hideWhileLocked)
                .widgetAccentable()
                .padding(.top, 8)
            // Nothing assigned (money carried over): "left of $0.00" said nothing.
            Text(over ? c.t("Overspent") : category.assigned > 0 ? c.t("left of \(c.money(category.assigned))") : c.t("Available"))
                .font(.system(size: 12.5)).foregroundStyle(Color.wgMuted).lineLimit(1).minimumScaleFactor(0.8)
                .privacySensitive(c.prefs.hideWhileLocked)
            WidgetBar(fraction: spentFraction(category), color: over ? .wgNegative : statusInk(category.status) == .wgMuted ? .wgAccent : statusInk(category.status))
                .padding(.top, 9)
            Spacer(minLength: 4)
            Group {
                if over {
                    Text(c.t("Tap to move money")).fontWeight(.semibold).foregroundStyle(Color.wgAccent)
                } else if let daily = c.daily(category) {
                    Text(c.t("\(c.money(daily)) a day") + " · " + c.t("\(c.daysLeft) days")).foregroundStyle(Color.wgText)
                } else {
                    Text(c.t("\(c.daysLeft) days left")).foregroundStyle(Color.wgMuted)
                }
            }
            .font(.system(size: 12.5)).lineLimit(1).minimumScaleFactor(0.75)
            .privacySensitive(c.prefs.hideWhileLocked)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .widgetURL(over ? WidgetLink.cover(category.id, amount: -category.available) : WidgetLink.category(category.id))
    }

    private func circular(_ category: WidgetSnapshot.Category, _ c: WidgetContext) -> some View {
        let had = max(1, category.spent + max(0, category.available))
        let left = Double(max(0, category.available)) / Double(had)
        return Gauge(value: left) {
            Text(category.name)
        } currentValueLabel: {
            Text(c.prefs.noAmounts ? "•" : WidgetMoney.compact(category.available, c.file.format))
                .privacySensitive(c.prefs.hideWhileLocked)
        }
        .gaugeStyle(.accessoryCircularCapacity)
        .widgetAccentable()
        .widgetURL(WidgetLink.category(category.id))
    }

    private func rectangular(_ category: WidgetSnapshot.Category, _ c: WidgetContext) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(category.name).font(.headline).lineLimit(1).widgetAccentable()
            Text(category.available < 0 ? c.t("\(c.money(-category.available)) over") : c.t("\(c.money(category.available)) left"))
                .font(.system(size: 15, weight: .semibold)).lineLimit(1).minimumScaleFactor(0.7)
                .privacySensitive(c.prefs.hideWhileLocked)
            if let daily = c.daily(category) {
                Text(c.t("\(c.money(daily)) a day")).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    .privacySensitive(c.prefs.hideWhileLocked)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .widgetURL(WidgetLink.category(category.id))
    }
}

// MARK: - Envelopes

enum EnvelopesShow: String, Codable, CaseIterable { case attention, pinned, group }

/// Which categories Envelopes shows, in order.
func envelopeRows(_ snapshot: WidgetSnapshot, show: EnvelopesShow, pinned: [String], group: String?) -> [WidgetSnapshot.Category] {
    switch show {
    case .pinned:
        let chosen = pinned.compactMap { snapshot.category($0) }
        if !chosen.isEmpty { return chosen }
    case .group:
        if let group { return snapshot.categories.filter { $0.group == group && !$0.hidden } }
    case .attention:
        break
    }
    let rank = { (c: WidgetSnapshot.Category) -> Int in
        // Fully spent or empty categories come after the ones still being spent from.
        switch c.status { case "negative": return 0; case "credit": return 1; case "underfunded": return 2; case "positive": return 3; default: return 4 }
    }
    return snapshot.ordinary.sorted {
        (rank($0), $0.status == "negative" ? $0.available : 0, -$0.spentWeek, -$0.spent, $0.name)
            < (rank($1), $1.status == "negative" ? $1.available : 0, -$1.spentWeek, -$1.spent, $1.name)
    }
}

struct EnvelopesView: View {
    var context: WidgetContext?
    var show: EnvelopesShow = .attention
    var pinned: [String] = []
    var group: String?
    @ShownFamily private var family

    var body: some View {
        WidgetFrame(context: context) { c in
            let snapshot = c.snapshot!
            let rows = envelopeRows(snapshot, show: show, pinned: pinned, group: group)
            let large = family == .systemLarge
            let nudge = large ? c.nudges.first : nil
            VStack(alignment: .leading, spacing: 0) {
                Link(destination: WidgetLink.budget) { header(snapshot, c) }
                if let nudge {
                    NudgeCard(nudge: nudge, context: c).padding(.top, 10)
                }
                if rows.isEmpty {
                    Spacer()
                    Text(c.t("No categories to show.")).font(.footnote).foregroundStyle(Color.wgMuted)
                    Spacer()
                } else if large {
                    // As many rows as there's room for, seven at most (five under a nudge). A large
                    // widget is 382 pt high on the widest phones and 324 on the narrowest, and a
                    // nudge's words can take a line or two: a fixed count ran into the margin, and
                    // off the foot, on most phones. The rows are what's left to stretch here, so
                    // they're offered all the height the header and the nudge leave.
                    let most = nudge == nil ? 7 : 5
                    ViewThatFits(in: .vertical) {
                        ForEach(Array(stride(from: most, through: 1, by: -1)), id: \.self) { count in
                            VStack(spacing: 7) {
                                ForEach(rows.prefix(count)) { row in largeRow(row, c) }
                            }
                        }
                    }
                    .padding(.top, 10)
                } else {
                    VStack(spacing: 6) {
                        ForEach(rows.prefix(4)) { row in mediumRow(row, c) }
                    }
                    .padding(.top, 9)
                    Spacer(minLength: 0)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
    }

    private func header(_ snapshot: WidgetSnapshot, _ c: WidgetContext) -> some View {
        HStack {
            WidgetCaption(text: show == .group ? (group ?? WidgetDates.monthName(snapshot.month, c.locale)) : WidgetDates.monthName(snapshot.month, c.locale), symbol: nil)
            Spacer()
            HStack(spacing: 4) {
                Text(c.t("Unassigned")).foregroundStyle(Color.wgMuted)
                Text(c.money(snapshot.readyToAssign)).fontWeight(.semibold)
                    .foregroundStyle(snapshot.readyToAssign < 0 ? Color.wgNegative : Color.wgPositive)
                    .privacySensitive(c.prefs.hideWhileLocked)
            }
            .font(.system(size: 12.5)).lineLimit(1).minimumScaleFactor(0.8)
        }
    }

    private func mediumRow(_ row: WidgetSnapshot.Category, _ c: WidgetContext) -> some View {
        Link(destination: WidgetLink.category(row.id)) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(row.name).font(.system(size: 13.5, weight: .medium)).foregroundStyle(Color.wgText).lineLimit(1)
                    WidgetBar(fraction: spentFraction(row), color: row.available < 0 ? .wgNegative : statusInk(row.status) == .wgMuted ? .wgAccent : statusInk(row.status), height: 3)
                }
                WidgetPill(text: c.prefs.noAmounts ? " " : c.money(row.available), status: row.status, size: 12.5, minWidth: 76)
                    .privacySensitive(c.prefs.hideWhileLocked)
            }
        }
    }

    private func largeRow(_ row: WidgetSnapshot.Category, _ c: WidgetContext) -> some View {
        let detail = categoryDetail(row, c)
        return Link(destination: WidgetLink.category(row.id)) {
            VStack(spacing: 4) {
                HStack(spacing: 10) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(row.name).font(.system(size: 14, weight: .medium)).foregroundStyle(Color.wgText).lineLimit(1)
                        Text(detail.0).font(.system(size: 11.5)).foregroundStyle(detail.1).lineLimit(1)
                            .privacySensitive(c.prefs.hideWhileLocked)
                    }
                    Spacer(minLength: 0)
                    WidgetPill(text: c.prefs.noAmounts ? " " : c.money(row.available), status: row.status, minWidth: 76)
                        .privacySensitive(c.prefs.hideWhileLocked)
                }
                WidgetBar(fraction: spentFraction(row), color: row.available < 0 ? .wgNegative : statusInk(row.status) == .wgMuted ? .wgAccent : statusInk(row.status), height: 3)
            }
        }
    }
}

/// A nudge on a medium or large widget: its icon, words, the fix and, when it's switched on, Ask.
struct NudgeCard: View {
    var nudge: WidgetNudge
    var context: WidgetContext
    var compact = false

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            NudgeIcon(nudge: nudge, size: 28)
            VStack(alignment: .leading, spacing: 2) {
                Text(nudge.title).font(.system(size: 13.5, weight: .semibold)).foregroundStyle(Color.wgText).lineLimit(1).minimumScaleFactor(0.8)
                if !nudge.detail.isEmpty {
                    Text(nudge.detail).font(.system(size: 12)).foregroundStyle(Color.wgMuted).lineLimit(compact ? 1 : 2)
                }
                HStack(spacing: 6) {
                    Link(destination: nudge.link) { WidgetButton(text: nudge.fix, style: nudge.assistant ? .ask : .solid) }
                    if let ask = nudge.ask {
                        Link(destination: ask) { WidgetButton(text: context.t("Ask"), style: .ask, sparkles: true) }
                    }
                }
                .padding(.top, 4)
            }
            Spacer(minLength: 0)
        }
        .padding(10)
        .widgetPanel(14)
    }
}

struct NudgeIcon: View {
    var nudge: WidgetNudge
    var size: CGFloat

    var body: some View {
        Image(systemName: nudge.symbol)
            .font(.system(size: size * 0.5, weight: .bold))
            .foregroundStyle(nudge.tone.ink)
            .frame(width: size, height: size)
            .background(nudge.tone.soft, in: Circle())
            .widgetAccentable()
    }
}

struct WidgetButton: View {
    enum Style { case solid, soft, ask }
    var text: String
    var style: Style = .solid
    var sparkles = false
    var full = false
    @Environment(\.widgetRenderingMode) private var mode

    var body: some View {
        HStack(spacing: 4) {
            if sparkles { Image(systemName: "sparkles").font(.system(size: 11, weight: .semibold)) }
            Text(text).lineLimit(1).minimumScaleFactor(0.75)
        }
        .font(.system(size: 12.5, weight: .semibold))
        .foregroundStyle(mode != .fullColor ? Color.primary : style == .solid ? Color.wgOnSolid : style == .ask ? Color.wgBrand : Color.wgAccent)
        .padding(.horizontal, 11)
        .padding(.vertical, 5)
        .frame(maxWidth: full ? .infinity : nil)
        .background {
            if mode != .fullColor {
                Capsule().fill(Color.primary.opacity(0.18))
            } else {
                Capsule().fill(style == .solid ? Color.wgAccent : style == .ask ? Color.wgBrandSoft : Color.wgAccentSoft)
            }
        }
        .widgetAccentable()
    }
}

// MARK: - Unassigned

struct UnassignedView: View {
    var context: WidgetContext?
    @ShownFamily private var family
    @Environment(\.widgetRenderingMode) private var mode
    @Environment(\.showsWidgetContainerBackground) private var backed

    var body: some View {
        let ready = context?.snapshot?.readyToAssign ?? 0
        // The green is the widget's background, which StandBy and an iPad's Lock Screen take
        // away. The ink that reads on green is near-black in the dark, so without the green
        // the words are drawn as they are when there's nothing to assign.
        let solid = ready > 0 && mode == .fullColor && backed
        WidgetFrame(context: context, background: ready > 0 ? .wgPositive : .wgSurface) { c in
            if family == .accessoryInline {
                Text(c.t("Unassigned \(c.money(ready))")).privacySensitive(c.prefs.hideWhileLocked)
            } else {
                let snapshot = c.snapshot!
                VStack(alignment: .leading, spacing: 0) {
                    Text(c.t("Unassigned")).font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(solid ? Color.wgOnSolid.opacity(0.9) : Color.wgMuted)
                    Text(c.money(ready))
                        .font(.system(size: 30, weight: .bold)).monospacedDigit()
                        .foregroundStyle(solid ? Color.wgOnSolid : ready < 0 ? Color.wgNegative : Color.wgText)
                        .lineLimit(1).minimumScaleFactor(0.5)
                        .privacySensitive(c.prefs.hideWhileLocked)
                        .widgetAccentable()
                        .padding(.top, 6)
                    Text(ready > 0 ? c.t("Tap to assign") : ready < 0 ? c.t("More is assigned than you have") : c.t("All of your money has a job"))
                        .font(.system(size: 12.5)).foregroundStyle(solid ? Color.wgOnSolid.opacity(0.85) : Color.wgMuted)
                        .lineLimit(2).fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 4)
                    if snapshot.needsCategory > 0 {
                        HStack(spacing: 4) {
                            Image(systemName: "tag.fill").font(.system(size: 10, weight: .bold))
                            Text(c.t("\(snapshot.needsCategory) need a category")).lineLimit(1).minimumScaleFactor(0.7)
                        }
                        .font(.system(size: 11.5, weight: .semibold))
                        .foregroundStyle(mode == .fullColor ? Color.wgOnAttention : Color.primary)
                        .padding(.horizontal, 8).padding(.vertical, 3)
                        .background(mode == .fullColor ? Color.wgAttention : Color.primary.opacity(0.18), in: Capsule())
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .widgetURL(snapshot.needsCategory > 0 && ready == 0 ? WidgetLink.uncategorized : WidgetLink.unassigned)
            }
        }
    }
}

// MARK: - Quick add

struct QuickAddView: View {
    var context: WidgetContext?
    @ShownFamily private var family
    @Environment(\.widgetRenderingMode) private var mode

    var body: some View {
        WidgetFrame(context: context) { c in
            let payees = c.snapshot?.payees ?? []
            if family == .systemMedium {
                VStack(alignment: .leading, spacing: 8) {
                    WidgetCaption(text: c.t("Add a transaction"), symbol: nil)
                    Grid(horizontalSpacing: 7, verticalSpacing: 7) {
                        GridRow {
                            Link(destination: WidgetLink.new()) { chip(c.t("+ New"), c.t("Any payee"), solid: true) }
                            payeeChip(payees[safe: 0], c)
                        }
                        GridRow {
                            payeeChip(payees[safe: 1], c)
                            payeeChip(payees[safe: 2], c)
                        }
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            } else {
                VStack(alignment: .leading, spacing: 0) {
                    WidgetCaption(text: "UrBudget", symbol: nil)
                    Image(systemName: "plus")
                        .font(.system(size: 22, weight: .bold))
                        .foregroundStyle(mode == .fullColor ? Color.wgOnSolid : Color.primary)
                        .frame(width: 46, height: 46)
                        .background(mode == .fullColor ? Color.wgAccent : Color.primary.opacity(0.2), in: Circle())
                        .widgetAccentable()
                        .padding(.top, 8)
                    Spacer(minLength: 4)
                    Text(c.t("New transaction")).font(.system(size: 15, weight: .bold)).foregroundStyle(Color.wgText)
                        .lineLimit(2).minimumScaleFactor(0.8)
                    if let last = payees.first {
                        Text(c.t("Often: \(last.payee)")).font(.system(size: 12)).foregroundStyle(Color.wgMuted).lineLimit(1)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .widgetURL(WidgetLink.new())
            }
        }
    }

    @ViewBuilder private func payeeChip(_ payee: WidgetSnapshot.Payee?, _ c: WidgetContext) -> some View {
        if let payee {
            Link(destination: WidgetLink.new(payee: payee.payee, category: payee.categoryId ?? "", account: payee.accountId)) {
                chip(payee.payee, payee.categoryName ?? c.t("No category"), solid: false)
            }
        } else {
            Color.clear.frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    private func chip(_ title: String, _ detail: String, solid: Bool) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(title).font(.system(size: 13, weight: .semibold)).lineLimit(1)
            Text(detail).font(.system(size: 11.5)).lineLimit(1).opacity(solid ? 0.85 : 1)
                .foregroundStyle(mode != .fullColor ? AnyShapeStyle(Color.secondary) : solid ? AnyShapeStyle(Color.wgOnSolid) : AnyShapeStyle(Color.wgMuted))
        }
        .foregroundStyle(solid && mode == .fullColor ? Color.wgOnSolid : mode == .fullColor ? Color.wgText : Color.primary)
        .padding(.horizontal, 10)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .widgetPanel(12, fill: solid ? .wgAccent : .wgBand)
        .widgetAccentable(solid)
    }
}

extension Array {
    subscript(safe index: Int) -> Element? { indices.contains(index) ? self[index] : nil }
}

// MARK: - Spending

/// Spent today and this month, with Add transaction. The small one is one tap: a new transaction.
/// On the medium one the figures open Reports and the button a new transaction.
struct SpendingView: View {
    var context: WidgetContext?
    @ShownFamily private var family

    var body: some View {
        WidgetFrame(context: context) { c in
            if family == .systemMedium {
                medium(c)
            } else {
                small(c)
            }
        }
    }

    private func small(_ c: WidgetContext) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            WidgetCaption(text: c.t("Spent today"), symbol: nil)
            SpendingAmount(text: c.money(c.spentToday), size: 30, hide: c.prefs.hideWhileLocked)
                .widgetAccentable()
                .padding(.top, 2)
            Text(c.t("Spent this month")).font(.system(size: 12, weight: .semibold)).foregroundStyle(Color.wgMuted)
                .lineLimit(1).minimumScaleFactor(0.8)
                .padding(.top, 4)
            SpendingAmount(text: c.money(c.spentThisMonth), size: 17, hide: c.prefs.hideWhileLocked)
            Spacer(minLength: 6)
            SpendingAddButton(text: c.t("Add transaction"))
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .widgetURL(WidgetLink.new())
    }

    private func medium(_ c: WidgetContext) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                WidgetCaption(text: c.t("Spending"), symbol: nil)
                Spacer()
                Text(WidgetDates.dayMonth(WidgetDates.iso(c.date), c.locale)).font(.system(size: 12.5)).foregroundStyle(Color.wgMuted)
            }
            HStack(spacing: 8) {
                panel(c.t("Spent today"), c.money(c.spentToday), c)
                panel(c.t("Spent this month"), c.money(c.spentThisMonth), c)
            }
            .padding(.top, 8)
            Spacer(minLength: 8)
            Link(destination: WidgetLink.new()) { SpendingAddButton(text: c.t("Add transaction")) }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .widgetURL(WidgetLink.reports)
    }

    private func panel(_ label: String, _ amount: String, _ c: WidgetContext) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(label).font(.system(size: 11.5, weight: .semibold)).foregroundStyle(Color.wgMuted).lineLimit(1).minimumScaleFactor(0.8)
            SpendingAmount(text: amount, size: 22, hide: c.prefs.hideWhileLocked).widgetAccentable()
        }
        .padding(.horizontal, 10).padding(.vertical, 8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .widgetPanel(12)
    }
}

struct SpendingAmount: View {
    var text: String
    var size: CGFloat
    var hide: Bool

    var body: some View {
        Text(text)
            .font(.system(size: size, weight: size > 20 ? .bold : .semibold)).monospacedDigit()
            .foregroundStyle(Color.wgText)
            .lineLimit(1).minimumScaleFactor(0.5)
            .privacySensitive(hide)
    }
}

/// The widget's one solid button, across its width: a plus and its words.
struct SpendingAddButton: View {
    var text: String
    /// Under a keypad, where it's the last thing pressed: as easy to hit as a key.
    var tall = false
    @Environment(\.widgetRenderingMode) private var mode

    var body: some View {
        Label(text, systemImage: "plus")
            .font(.system(size: 14, weight: .semibold))
            .lineLimit(1).minimumScaleFactor(0.8)
            .foregroundStyle(mode == .fullColor ? Color.wgOnSolid : Color.primary)
            .frame(maxWidth: .infinity)
            .padding(.vertical, tall ? 11 : 7)
            .background(mode == .fullColor ? Color.wgAccent : Color.primary.opacity(0.2), in: Capsule())
            .widgetAccentable()
    }
}

// MARK: - Coming up

struct ComingUpView: View {
    var context: WidgetContext?
    @ShownFamily private var family
    @Environment(\.widgetRenderingMode) private var mode

    var body: some View {
        WidgetFrame(context: context) { c in
            let bills = c.upcomingBills
            if family == .systemSmall || family == .accessoryRectangular {
                NextBillView(bill: bills.first, context: c)
            } else {
                list(bills, c)
            }
        }
    }

    private func list(_ bills: [WidgetSnapshot.Bill], _ c: WidgetContext) -> some View {
        let rows = family == .systemLarge ? 7 : 3
        let more = c.moreBills(shown: min(rows, bills.count))
        return VStack(alignment: .leading, spacing: 0) {
            // The heading goes to Scheduled, where the bills it has no room for are too.
            Link(destination: WidgetLink.scheduled) {
                HStack {
                    WidgetCaption(text: c.t("Coming up"), symbol: nil)
                    Spacer()
                    Text(more > 0 ? c.t("Next 14 days") + " · " + c.t("\(more) more") : c.t("Next 14 days"))
                        .font(.system(size: 12.5)).foregroundStyle(Color.wgMuted).lineLimit(1).minimumScaleFactor(0.8)
                }
            }
            if bills.isEmpty {
                Spacer()
                Text(c.t("Nothing scheduled in the next 14 days.")).font(.system(size: 13)).foregroundStyle(Color.wgMuted)
                Spacer()
            } else {
                VStack(spacing: family == .systemLarge ? (bills.count > 6 ? 9 : 12) : 6) {
                    ForEach(Array(bills.prefix(rows).enumerated()), id: \.offset) { _, bill in row(bill, c) }
                }
                .padding(.top, 8)
                Spacer(minLength: 0)
                if family == .systemLarge { footer(bills, c) }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    /// The fortnight added up, at the foot of the large one: with few bills its lower half was empty.
    private func footer(_ bills: [WidgetSnapshot.Bill], _ c: WidgetContext) -> some View {
        let short = bills.filter { $0.status == "short" }.reduce(Int64(0)) { $0 + $1.short }
        return VStack(spacing: 8) {
            Rectangle().fill(mode.track).frame(height: 1)
            HStack(spacing: 6) {
                Text(c.t("\(bills.count) bills") + " · " + c.money(bills.reduce(Int64(0)) { $0 + $1.amount }))
                    .foregroundStyle(Color.wgMuted)
                Spacer(minLength: 4)
                if short > 0 {
                    Text(c.t("\(c.money(short)) short")).fontWeight(.semibold).foregroundStyle(Color.wgWarning)
                }
            }
            .font(.system(size: 12.5)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.75)
            .privacySensitive(c.prefs.hideWhileLocked)
        }
    }

    private func row(_ bill: WidgetSnapshot.Bill, _ c: WidgetContext) -> some View {
        let link = bill.link
        return Link(destination: link) {
            HStack(spacing: 10) {
                // The day it was due, which a late bill keeps.
                VStack(spacing: 0) {
                    Text(WidgetDates.weekday(c.tileDay(bill), c.locale)).font(.system(size: 9.5, weight: .bold)).foregroundStyle(Color.wgNegative)
                    Text(WidgetDates.dayNumber(c.tileDay(bill))).font(.system(size: 16, weight: .semibold)).foregroundStyle(Color.wgText)
                }
                .frame(width: 34)
                .widgetAccentable()
                Text(bill.payee).font(.system(size: 13.5, weight: .medium)).foregroundStyle(Color.wgText).lineLimit(1)
                Spacer(minLength: 4)
                VStack(alignment: .trailing, spacing: 0) {
                    Text(c.money(bill.amount)).font(.system(size: 13.5, weight: .semibold)).monospacedDigit().foregroundStyle(Color.wgText)
                        .privacySensitive(c.prefs.hideWhileLocked)
                    status(bill, c).font(.system(size: 11, weight: .semibold)).lineLimit(1)
                }
            }
        }
    }

    @ViewBuilder private func status(_ bill: WidgetSnapshot.Bill, _ c: WidgetContext) -> some View {
        if c.overdue(bill) {
            Text(c.dueWords(bill)).foregroundStyle(Color.wgWarning)
        } else {
            standing(bill, c)
        }
    }

    @ViewBuilder private func standing(_ bill: WidgetSnapshot.Bill, _ c: WidgetContext) -> some View {
        switch bill.status {
        case "short": Text(c.t("\(c.money(bill.short)) short")).foregroundStyle(Color.wgWarning).privacySensitive(c.prefs.hideWhileLocked)
        case "funded": Text(c.t("Money set aside")).foregroundStyle(Color.wgPositive)
        case "later": Text(c.t("Next month")).foregroundStyle(Color.wgMuted)
        default: Text(bill.categoryName ?? c.t("Split")).foregroundStyle(Color.wgMuted)
        }
    }
}

// MARK: - Month

struct MonthView: View {
    var context: WidgetContext?

    var body: some View {
        WidgetFrame(context: context) { c in
            let snapshot = c.snapshot!
            VStack(alignment: .leading, spacing: 0) {
                HStack {
                    WidgetCaption(text: WidgetDates.monthName(snapshot.month, c.locale), symbol: nil)
                    Spacer()
                    Text(WidgetDates.dayMonth(WidgetDates.iso(c.date), c.locale)).font(.system(size: 12.5)).foregroundStyle(Color.wgMuted)
                }
                HStack(spacing: 8) {
                    total(c.t("Assigned"), c.money(snapshot.assigned), .wgText, c)
                    total(c.t("Spent"), c.money(-snapshot.activity), .wgText, c)
                    total(c.t("Available"), c.money(snapshot.available), snapshot.available < 0 ? .wgNegative : .wgPositive, c)
                }
                .padding(.top, 10)
                SpendingChart(spending: snapshot.spending, daysInMonth: snapshot.daysInMonth)
                    .frame(height: 118)
                    .padding(.top, 14)
                HStack {
                    Text(c.t("Spent \(c.money(snapshot.spending.spent)) of \(c.money(snapshot.spending.assigned))"))
                        .privacySensitive(c.prefs.hideWhileLocked)
                    Spacer()
                    Text(c.t("Even pace")).foregroundStyle(Color.wgMuted)
                }
                .font(.system(size: 11.5)).foregroundStyle(Color.wgText).lineLimit(1).minimumScaleFactor(0.8)
                .padding(.top, 4)
                Spacer(minLength: 8)
                let nudges = c.nudges.prefix(3)
                if nudges.isEmpty {
                    Label(c.t("All clear this month"), systemImage: "checkmark.circle.fill").font(.system(size: 12.5)).foregroundStyle(Color.wgPositive)
                } else {
                    VStack(alignment: .leading, spacing: 6) {
                        ForEach(Array(nudges)) { nudge in
                            Link(destination: nudge.link) {
                                HStack(spacing: 8) {
                                    Circle().fill(nudge.tone == .attention ? Color.wgAttention : nudge.tone.ink).frame(width: 8, height: 8).widgetAccentable()
                                    Text(nudge.short).font(.system(size: 12.5)).foregroundStyle(Color.wgText).lineLimit(1)
                                }
                            }
                        }
                    }
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .widgetURL(WidgetLink.budget)
        }
    }

    private func total(_ label: String, _ value: String, _ ink: Color, _ c: WidgetContext) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(label).font(.system(size: 11, weight: .semibold)).foregroundStyle(Color.wgMuted)
            Text(value).font(.system(size: 14, weight: .semibold)).monospacedDigit().foregroundStyle(ink).lineLimit(1).minimumScaleFactor(0.6)
                .privacySensitive(c.prefs.hideWhileLocked)
        }
        .padding(.horizontal, 9).padding(.vertical, 7)
        .frame(maxWidth: .infinity, alignment: .leading)
        .widgetPanel(11)
    }
}

/// Spending so far this month against an even pace to what's assigned. Charts run left to right
/// in Arabic too, as the app's do.
struct SpendingChart: View {
    var spending: WidgetSnapshot.Spending
    var daysInMonth: Int

    var body: some View {
        GeometryReader { geometry in
            let w = geometry.size.width, h = geometry.size.height
            let top = Double(max(spending.assigned, spending.days.last ?? 0, 1))
            let x = { (day: Int) in CGFloat(day) / CGFloat(max(1, daysInMonth)) * w }
            let y = { (value: Int64) in h - CGFloat(Double(value) / top) * (h - 6) }
            let points = [CGPoint(x: 0, y: h)] + spending.days.enumerated().map { CGPoint(x: x($0.offset + 1), y: y($0.element)) }
            ZStack {
                Path { p in p.move(to: CGPoint(x: 0, y: h)); p.addLine(to: CGPoint(x: w, y: h)) }
                    .stroke(Color.wgZero, lineWidth: 1)
                Path { p in p.move(to: CGPoint(x: 0, y: h)); p.addLine(to: CGPoint(x: w, y: y(spending.assigned))) }
                    .stroke(Color.wgMuted.opacity(0.8), style: StrokeStyle(lineWidth: 1.4, dash: [4, 4]))
                Path { p in
                    p.addLines(points)
                    p.addLine(to: CGPoint(x: points.last?.x ?? 0, y: h))
                    p.closeSubpath()
                }
                .fill(Color.wgAccent.opacity(0.16))
                Path { p in p.addLines(points) }
                    .stroke(Color.wgAccent, style: StrokeStyle(lineWidth: 2.2, lineCap: .round, lineJoin: .round))
                    .widgetAccentable()
                if let last = points.last {
                    Circle().fill(Color.wgAccent).frame(width: 8, height: 8)
                        .overlay(Circle().stroke(Color.wgSurface, lineWidth: 2))
                        .position(last)
                        .widgetAccentable()
                }
            }
        }
        .environment(\.layoutDirection, .leftToRight)
    }
}

// MARK: - Needs you

struct NeedsYouView: View {
    var context: WidgetContext?

    var body: some View {
        WidgetFrame(context: context) { c in
            VStack(alignment: .leading, spacing: 0) {
                if let nudge = c.nudges.first {
                    WidgetCaption(text: nudge.assistant ? c.t("Assistant") : c.t("Needs you"), symbol: nudge.assistant ? "sparkles" : nil, brand: nudge.assistant)
                    NudgeIcon(nudge: nudge, size: 34).padding(.top, 8)
                    Text(nudge.short).font(.system(size: 15, weight: .bold)).foregroundStyle(Color.wgText)
                        .lineLimit(3).minimumScaleFactor(0.8).padding(.top, 8)
                    Spacer(minLength: 4)
                    WidgetButton(text: nudge.fix, style: nudge.assistant ? .ask : .solid, sparkles: nudge.assistant, full: true)
                        .widgetURL(nudge.link)
                } else {
                    WidgetCaption(text: c.t("Needs you"), symbol: nil)
                    Image(systemName: "checkmark")
                        .font(.system(size: 17, weight: .bold)).foregroundStyle(Color.wgPositive)
                        .frame(width: 34, height: 34).background(Color.wgPositive.opacity(0.14), in: Circle())
                        .widgetAccentable()
                        .padding(.top, 8)
                    Text(c.t("All clear")).font(.system(size: 15, weight: .bold)).foregroundStyle(Color.wgText).padding(.top, 8)
                    Text(c.t("Nothing overspent, and bills due in the next \(c.prefs.billDays) days have what they need."))
                        .font(.system(size: 12)).foregroundStyle(Color.wgMuted).lineLimit(3).padding(.top, 2)
                    Spacer(minLength: 0)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .widgetURL(c.nudges.first?.link ?? WidgetLink.budget)
        }
    }
}

// MARK: - Assistant

/// The assistant's starter questions (AssistantView's suggestions).
func assistantQuestions(_ c: WidgetContext) -> [String] {
    [c.t("Where is my money going this month?"), c.t("Help me fix overspending")]
}

struct AskView: View {
    var context: WidgetContext?

    var body: some View {
        WidgetFrame(context: context) { c in
            VStack(alignment: .leading, spacing: 9) {
                WidgetCaption(text: c.t("Assistant"), symbol: "sparkles", brand: true)
                if c.file.assistant.connected {
                    HStack(spacing: 7) {
                        VStack(spacing: 7) {
                            ForEach(assistantQuestions(c), id: \.self) { question in
                                Link(destination: c.ask(question)) {
                                    Text(question).font(.system(size: 13, weight: .medium)).foregroundStyle(Color.wgText)
                                        .multilineTextAlignment(.leading)
                                        .lineLimit(2).minimumScaleFactor(0.85)
                                        .padding(.horizontal, 10)
                                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                                        .widgetPanel(12)
                                }
                            }
                        }
                        Link(destination: WidgetLink.assistant(receipt: true)) {
                            VStack(spacing: 4) {
                                Image(systemName: "camera").font(.system(size: 20, weight: .semibold))
                                Text(c.t("Read a receipt")).font(.system(size: 11.5, weight: .semibold)).multilineTextAlignment(.center).lineLimit(2)
                            }
                            .foregroundStyle(Color.wgBrand)
                            .frame(width: 76)
                            .frame(maxHeight: .infinity)
                            .widgetPanel(12, fill: .wgBrandSoft)
                            .widgetAccentable()
                        }
                    }
                } else {
                    Text(c.t("Connect an AI service to ask about your budget and read receipts."))
                        .font(.system(size: 13)).foregroundStyle(Color.wgMuted).lineLimit(3)
                    Spacer(minLength: 0)
                    Link(destination: WidgetLink.assistant()) { WidgetButton(text: c.t("Set up the assistant"), style: .ask, sparkles: true) }
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
    }
}

struct AssistantSmallView: View {
    var context: WidgetContext?

    var body: some View {
        WidgetFrame(context: context) { c in
            let assistant = c.file.assistant
            VStack(alignment: .leading, spacing: 0) {
                WidgetCaption(text: c.t("Assistant"), symbol: "sparkles", brand: true)
                if !assistant.connected {
                    Text(c.t("Ask about your budget, or have it read a receipt."))
                        .font(.system(size: 13, weight: .medium)).foregroundStyle(Color.wgText).lineLimit(4).padding(.top, 8)
                    Spacer(minLength: 4)
                    WidgetButton(text: c.t("Set up"), style: .ask, full: true)
                        .widgetURL(WidgetLink.assistant())
                } else if c.prefs.waiting, let waiting = assistant.waiting, waiting.count > 0 {
                    Text(c.t("\(waiting.count) changes")).font(.system(size: 24, weight: .bold)).foregroundStyle(Color.wgText)
                        .lineLimit(1).minimumScaleFactor(0.6).padding(.top, 10).widgetAccentable()
                    Text(c.t("waiting for you")).font(.system(size: 12.5)).foregroundStyle(Color.wgMuted)
                    if let first = waiting.titles.first {
                        Text(first).font(.system(size: 12)).foregroundStyle(Color.wgMuted).lineLimit(1).padding(.top, 2)
                    }
                    Spacer(minLength: 4)
                    WidgetButton(text: c.t("Review"), style: .ask, full: true)
                        .widgetURL(WidgetLink.assistant(thread: waiting.threadId))
                } else if c.prefs.weeklyNote, let note = assistant.note {
                    Text(note.text).font(.system(size: 12.5)).foregroundStyle(Color.wgText).lineLimit(5).minimumScaleFactor(0.85).padding(.top, 6)
                    Spacer(minLength: 2)
                    Text(c.t("Ask more ›")).font(.system(size: 12, weight: .semibold)).foregroundStyle(Color.wgBrand)
                        .widgetURL(WidgetLink.assistant(thread: note.threadId))
                } else {
                    Text(c.t("Where is my money going this month?")).font(.system(size: 14, weight: .semibold)).foregroundStyle(Color.wgText)
                        .lineLimit(4).padding(.top, 8)
                    Spacer(minLength: 4)
                    WidgetButton(text: c.t("Ask"), style: .ask, sparkles: true, full: true)
                        .widgetURL(c.ask(c.t("Where is my money going this month?")))
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
    }
}

/// The weekly note, medium: two sentences, marked as the assistant's.
struct WeeklyNoteView: View {
    var context: WidgetContext?

    var body: some View {
        WidgetFrame(context: context) { c in
            VStack(alignment: .leading, spacing: 0) {
                HStack {
                    WidgetCaption(text: c.t("This week"), symbol: "sparkles", brand: true)
                    Spacer()
                    if let note = c.file.assistant.note {
                        Text(WidgetDates.dayMonth(WidgetDates.iso(Date(timeIntervalSince1970: note.writtenAt)), c.locale))
                            .font(.system(size: 12.5)).foregroundStyle(Color.wgMuted)
                    }
                }
                if c.file.assistant.connected, c.prefs.weeklyNote, let note = c.file.assistant.note {
                    Text(note.text).font(.system(size: 14)).foregroundStyle(Color.wgText).lineLimit(4).minimumScaleFactor(0.85).padding(.top, 8)
                    Spacer(minLength: 4)
                    HStack {
                        Text(c.t("From your assistant")).foregroundStyle(Color.wgMuted)
                        Spacer()
                        Text(c.t("Ask more ›")).fontWeight(.semibold).foregroundStyle(Color.wgBrand)
                    }
                    .font(.system(size: 11.5))
                    .widgetURL(WidgetLink.assistant(thread: note.threadId))
                } else {
                    Text(c.file.assistant.connected ? c.t("Turn on the weekly note in Settings › Widgets, and the assistant writes two sentences about your week each Sunday evening.")
                                                    : c.t("Connect an AI service, then turn on the weekly note in Settings › Widgets."))
                        .font(.system(size: 13)).foregroundStyle(Color.wgMuted).lineLimit(4).padding(.top, 8)
                    Spacer(minLength: 0)
                    WidgetButton(text: c.t("Open settings"), style: .ask)
                        .widgetURL(WidgetLink.settings)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
    }
}

// MARK: - Shopping run

// The shopping run's Live Activity (UrBudgetWidgets.swift) draws its figures with these, here so
// the app's tests can render them. Each follows the run's state, which carries Settings ›
// Widgets' privacy switches (`ShoppingRuns.content`): a figure that's there is privacy-sensitive
// while "Hide amounts while locked" is on, and with "Show colours without amounts" there's none,
// only how the category stands, in its colour.

/// A run's words, from the app's catalog in the language the run was started in.
struct ShoppingRunWords {
    var language: String

    func callAsFunction(_ key: String.LocalizationValue) -> String {
        String(localized: key, bundle: WidgetL10n.bundle(language))
    }

    /// How the category stands, in place of its figures: the widgets' own words for it.
    func standing(_ standing: ShoppingRunAttributes.ContentState.Standing) -> String {
        switch standing {
        case .left: return self("On track")
        case .spent: return self("Fully spent")
        case .empty: return self("Nothing assigned")
        case .over: return self("Overspent")
        }
    }
}

extension ShoppingRunAttributes.ContentState {
    /// Green while there's money left, red once it's over, on the run's dark background.
    var ink: Color { over ? Color(red: 1, green: 0.5, blue: 0.47) : Color(red: 0.34, green: 0.78, blue: 0.5) }
}

/// The Lock Screen's and StandBy's figures: what's left, large, with what was assigned under it.
/// The amount never gives way: it shrinks before it's cut, and its words go under it.
struct ShoppingRunFigures: View {
    var state: ShoppingRunAttributes.ContentState
    var stale: Bool
    var words: ShoppingRunWords

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            switch state.headline {
            case .amount(let left):
                Text(left).font(.title.weight(.bold)).monospacedDigit()
                    .lineLimit(1).minimumScaleFactor(0.6)
                    .foregroundStyle(state.ink)
                    .privacySensitive(state.sensitive)
            case .standing(let standing):
                Text(words.standing(standing)).font(.title2.weight(.bold))
                    .lineLimit(1).minimumScaleFactor(0.6)
                    .foregroundStyle(state.ink)
            }
            switch state.caption(stale: stale) {
            case .leftOf(let assigned):
                Text(words("left of \(assigned)")).font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
                    .privacySensitive(state.sensitive)
            case .ended:
                Text(words("Ended")).font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
            case .none:
                EmptyView()
            }
        }
    }
}

/// The expanded Dynamic Island's trailing side: what's left, or how the category stands.
struct ShoppingRunIslandAmount: View {
    var state: ShoppingRunAttributes.ContentState
    var words: ShoppingRunWords

    var body: some View {
        switch state.headline {
        case .amount(let left):
            Text(left).font(.title3.weight(.bold)).monospacedDigit()
                .foregroundStyle(state.ink)
                .privacySensitive(state.sensitive)
        case .standing(let standing):
            Text(words.standing(standing)).font(.subheadline.weight(.semibold))
                .lineLimit(1).minimumScaleFactor(0.7)
                .foregroundStyle(state.ink)
        }
    }
}

/// The words beside the expanded Dynamic Island's buttons: what was assigned, when there are figures.
struct ShoppingRunIslandCaption: View {
    var state: ShoppingRunAttributes.ContentState
    var words: ShoppingRunWords

    var body: some View {
        switch state.caption(stale: false) {
        case .leftOf(let assigned):
            Text(words("left of \(assigned)")).font(.caption).foregroundStyle(.secondary)
                .privacySensitive(state.sensitive)
        case .ended, .none:
            EmptyView()
        }
    }
}

/// The compact Dynamic Island's trailing side: what's left, or, with no figures, the spent share
/// as a ring in the category's colour.
struct ShoppingRunCompact: View {
    var state: ShoppingRunAttributes.ContentState

    var body: some View {
        switch state.compact {
        case .amount(let left):
            Text(left).font(.caption.weight(.semibold)).monospacedDigit()
                .foregroundStyle(state.over ? .red : .green)
                .privacySensitive(state.sensitive)
        case .ring(let spent):
            ProgressView(value: spent).progressViewStyle(.circular)
                .tint(state.over ? .red : .green)
        }
    }
}
