import SwiftUI
import Charts

/*
 * Swift Charts for the reports, after Android's canvas charts (ui/Charts.kt) and the desktop's SVG
 * ones: bars at most 24pt wide, 2pt lines with an end dot, hairline grids on round ticks that always
 * include zero, money-formatted axis labels. A tap picks a column or point and the readout above
 * the chart lists its figures, where the desktop shows a hover tooltip. Every label arrives
 * formatted in the model.
 */

/// The desktop's report palette (reports.css) in each appearance, and the roles charts use.
enum ReportPalette {
    private static let light: [UInt32] = [0x2A78D6, 0xEB6834, 0x1BAF7A, 0xEDA100, 0xE87BA4, 0x008300, 0x6250D6, 0xE34948]
    private static let dark: [UInt32] = [0x3987E5, 0xD95926, 0x199E70, 0xC98500, 0xD55181, 0x008300, 0x9085E9, 0xE66767]
    private static let surfaceLight: UInt32 = 0xFFFFFF
    private static let surfaceDark: UInt32 = 0x1C1C1E

    static let series: [Color] = zip(light, dark).map { Color(light: $0, dark: $1) }
    static let other = Color(light: 0xA3A8B0, dark: 0x5D636C)
    /// Spending with no subcategory: the other grey, clear of Other's on either background.
    static let plain = Color(light: 0x7C828C, dark: 0x8E949E)
    /// How strongly the month still under way is drawn.
    static let soFar = 0.45
    /// Heat levels 0 (nothing spent) to 5, Android's own scale: one blue, darker for more on
    /// light and brighter for more on dark, its steps far enough apart to tell at a glance.
    static let heat: [Color] = [Color.insetBackground] + zip([0x86B6EF, 0x5598E7, 0x2A78D6, 0x1C5CAB, 0x104281] as [UInt32],
                                                             [0x184F95, 0x256ABF, 0x3987E5, 0x6DA7EC, 0x9EC5F4] as [UInt32]).map { Color(light: $0, dark: $1) }
    /// A date's ink on a heat level: light on the deep steps, dark on the bright ones.
    static func heatInk(_ level: Int) -> Color {
        level == 0 ? .secondary : Color(light: level >= 3 ? 0xFFFFFF : 0x1D1D1F, dark: level >= 4 ? 0x0C0E18 : 0xFFFFFF)
    }
    /// Treemap tiles: levels 0 and 1 share the lightest.
    static let tiles: [Color] = [0.10, 0.10, 0.20, 0.30, 0.42, 0.56].map(mix)

    /// A series colour as a treemap tile wears it: mixed into the card, so its words stay readable.
    static func tile(_ code: Int) -> Color {
        guard (0...7).contains(code) else { return Color(light: blend(surfaceLight, 0xA3A8B0, 0.42), dark: blend(surfaceDark, 0x5D636C, 0.6)) }
        return Color(light: blend(surfaceLight, light[code], 0.34), dark: blend(surfaceDark, dark[code], 0.46))
    }

    static func color(_ code: Int?) -> Color {
        guard let code else { return .secondary }
        switch code {
        case 0...7: return series[code]
        case ReportColors.ink: return .primary
        case ReportColors.positive: return .urPositive
        case ReportColors.negative: return .urNegative
        case ReportColors.positiveAhead: return .urPositive.opacity(soFar)
        case ReportColors.negativeAhead: return .urNegative.opacity(soFar)
        case ReportColors.plain: return plain
        default: return other
        }
    }

    private static func mix(_ amount: Double) -> Color {
        Color(light: blend(surfaceLight, light[0], amount), dark: blend(surfaceDark, dark[0], amount))
    }

    /// A series colour mixed toward white (`tint` above 0) or black (below), solid either way: a
    /// category's tint of its group's colour.
    static func tinted(_ code: Int?, _ tint: Double) -> Color {
        guard tint != 0, let code, (0...7).contains(code) else { return color(code) }
        let target: UInt32 = tint > 0 ? 0xFFFFFF : 0x000000
        return Color(light: blend(light[code], target, abs(tint)), dark: blend(dark[code], target, abs(tint)))
    }

    private static func blend(_ a: UInt32, _ b: UInt32, _ t: Double) -> UInt32 {
        func channel(_ shift: UInt32) -> UInt32 {
            let x = Double((a >> shift) & 0xFF)
            let y = Double((b >> shift) & 0xFF)
            return UInt32((x + (y - x) * t).rounded()) << shift
        }
        return channel(16) | channel(8) | channel(0)
    }
}

/// Wraps its children onto as many lines as they need, for legends and chips.
struct ReportFlowLayout: Layout {
    var spacing: CGFloat = 14
    var lineSpacing: CGFloat = 6

    private func sizes(_ subviews: Subviews, width: CGFloat) -> [CGSize] {
        subviews.map { view in
            let ideal = view.sizeThatFits(.unspecified)
            return ideal.width > width ? view.sizeThatFits(ProposedViewSize(width: width, height: nil)) : ideal
        }
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? .infinity
        var x: CGFloat = 0, y: CGFloat = 0, line: CGFloat = 0, widest: CGFloat = 0
        for size in sizes(subviews, width: width) {
            if x > 0 && x + size.width > width {
                y += line + lineSpacing
                x = 0
                line = 0
            }
            x += size.width + spacing
            line = max(line, size.height)
            widest = max(widest, x - spacing)
        }
        return CGSize(width: proposal.width ?? widest, height: y + line)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x: CGFloat = 0, y: CGFloat = 0, line: CGFloat = 0
        for (view, size) in zip(subviews, sizes(subviews, width: bounds.width)) {
            if x > 0 && x + size.width > bounds.width {
                y += line + lineSpacing
                x = 0
                line = 0
            }
            view.place(at: CGPoint(x: bounds.minX + x, y: bounds.minY + y), proposal: ProposedViewSize(size))
            x += size.width + spacing
            line = max(line, size.height)
        }
    }
}

/// A swatch matching the mark: a square for bars, a short line for lines (dashed for dashed lines).
struct ReportLegendKey: View {
    var color: Color
    var line = false
    var dashed = false

    var body: some View {
        if line {
            Path { path in
                path.move(to: CGPoint(x: 1, y: 2))
                path.addLine(to: CGPoint(x: 15, y: 2))
            }
            .stroke(color, style: StrokeStyle(lineWidth: 2, lineCap: .round, dash: dashed ? [3, 3] : []))
            .frame(width: 16, height: 4)
        } else {
            RoundedRectangle(cornerRadius: 2, style: .continuous).fill(color).frame(width: 10, height: 10)
        }
    }
}

/// Which colour is which. With `onToggle`, each name hides and shows its series: a hidden one keeps
/// an empty key and is struck through.
struct ReportLegendView: View {
    var items: [ReportLegendItem]
    var hidden: Set<String> = []
    var onToggle: ((String) -> Void)? = nil
    /// Keys in the softer fill treemap tiles wear.
    var tiles = false

    var body: some View {
        if let onToggle {
            ReportFlowLayout(spacing: 4, lineSpacing: 2) {
                ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                    let off = hidden.contains(item.label)
                    Button { onToggle(item.label) } label: {
                        HStack(spacing: 6) {
                            if off {
                                RoundedRectangle(cornerRadius: 2, style: .continuous).stroke(Color.secondary.opacity(0.6), lineWidth: 1).frame(width: 10, height: 10)
                            } else {
                                ReportLegendKey(color: ReportPalette.color(item.color), line: item.line, dashed: item.dashed)
                            }
                            Text(item.label).font(.caption).foregroundStyle(off ? Color.secondary.opacity(0.7) : Color.secondary).strikethrough(off).lineLimit(1)
                        }
                        .padding(.horizontal, 8)
                        .frame(minHeight: 34)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(item.label)
                    .accessibilityValue(off ? Text("Hidden") : Text("Shown"))
                    .accessibilityHint("Hides or shows this in the chart")
                }
            }
            .padding(.horizontal, -8)
        } else {
            ReportFlowLayout(spacing: 16, lineSpacing: 4) {
                ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                    HStack(spacing: 6) {
                        ReportLegendKey(color: tiles ? ReportPalette.tile(item.color) : ReportPalette.color(item.color), line: item.line, dashed: item.dashed)
                        Text(item.label).font(.caption).foregroundStyle(Color.secondary).lineLimit(1)
                    }
                }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(spoken)
        }
    }

    /// A legend name hidden or shown; the last one showing stays.
    static func toggled(_ hidden: Set<String>, _ label: String, legend: [ReportLegendItem]) -> Set<String> {
        if hidden.contains(label) { return hidden.subtracting([label]) }
        if !legend.contains(where: { !hidden.contains($0.label) && $0.label != label }) { return hidden }
        return hidden.union([label])
    }

    private var spoken: String {
        let labels = items.map(\.label).joined(separator: ", ")
        return String(localized: "Legend: \(labels)")
    }
}

/// The figures of the chosen column or point, where the desktop shows its tooltip.
struct ReportReadoutView: View {
    var title: String
    var rows: [ReportReadout]

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(title).font(.caption).foregroundStyle(Color.secondary).lineLimit(1)
            ReportReadoutFlow(rows: rows)
        }
        .frame(maxWidth: .infinity, minHeight: 38, alignment: .topLeading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(title)
        .accessibilityValue(rows.isEmpty ? String(localized: "Nothing") : AmountPrivacy.spoken(rows.map { "\($0.label) \($0.value)" }.joined(separator: ", ")))
    }
}

/// Figures beside their names, as many to a line as fit: a chart's readout, or what a month was made of.
struct ReportReadoutFlow: View {
    var rows: [ReportReadout]

    var body: some View {
        ReportFlowLayout(spacing: 14, lineSpacing: 2) {
            if rows.isEmpty { Text("Nothing").font(.subheadline).foregroundStyle(Color.secondary) }
            ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                // Wider than the readout (large text, a long name), the name wraps under itself
                // rather than being cut; the figure keeps its line.
                HStack(alignment: .firstTextBaseline, spacing: 5) {
                    if let color = row.color { ReportLegendKey(color: ReportPalette.color(color), line: row.line, dashed: row.dashed) }
                    Text(amounts: row.value).font(.subheadline.weight(.semibold)).monospacedDigit().lineLimit(1).layoutPriority(1)
                    Text(row.label).font(.caption).foregroundStyle(Color.secondary).lineLimit(3)
                }
            }
        }
    }
}

/// What a month's figure was made of, as a bar in the chart's colours as long as the month beside
/// the longest one; `open`, its parts are written out under it. Hidden amounts (AmountPrivacy)
/// leave the bar out, whose length would compare the months.
struct ReportSplitBar: View {
    var split: ReportSpendingSplit
    var open: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            if !AmountPrivacy.shared.hidden {
                GeometryReader { geometry in
                    let gap: CGFloat = 1.5
                    let length = geometry.size.width * min(1, max(0.01, split.fraction))
                    let room = max(0, length - gap * CGFloat(split.parts.count - 1))
                    let total = split.parts.reduce(0) { $0 + $1.value }
                    HStack(spacing: gap) {
                        ForEach(split.parts.indices, id: \.self) { i in
                            Rectangle().fill(ReportPalette.color(split.parts[i].color)).frame(width: room * split.parts[i].value / total)
                        }
                    }
                    .clipShape(RoundedRectangle(cornerRadius: 3, style: .continuous))
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .frame(height: 8)
                .accessibilityElement()
                .accessibilityLabel(open ? "" : AmountPrivacy.spoken(split.spoken))
                .accessibilityHidden(open || split.spoken.isEmpty)
            }
            if open && !split.figures.isEmpty { ReportReadoutFlow(rows: split.figures) }
        }
        .padding(.top, 4)
    }
}

/// The picked point's figures in a small tag at the chart's top, for a chart with no readout over
/// it (a page whose own figures say the latest): on the side away from the point, so it stays in view.
struct ReportBubble: View {
    var title: String
    var rows: [ReportReadout]

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(.caption2).foregroundStyle(Color.secondary).lineLimit(1)
            ForEach(Array(rows.prefix(2).enumerated()), id: \.offset) { _, row in
                HStack(spacing: 5) {
                    if let color = row.color { ReportLegendKey(color: ReportPalette.color(color), line: row.line, dashed: row.dashed) }
                    Text(amounts: row.value).font(.caption.weight(.semibold)).monospacedDigit().lineLimit(1)
                }
            }
        }
        .padding(.horizontal, 9)
        .padding(.vertical, 6)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        .padding(6)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
        .transition(.opacity)
    }
}

/// The currency over a money axis, when amounts show one.
private struct ReportUnitLabel: ViewModifier {
    var unit: String?

    func body(content: Content) -> some View {
        if let unit {
            content.chartYAxisLabel(unit, position: .top, alignment: .trailing)
        } else {
            content
        }
    }
}

enum ReportAxis {
    /// X labels that never crowd, at an even step (every month, every 2nd, 3rd…) counted back from
    /// the last one, so the latest always shows. Each needs `spacing` points; the year shows in full
    /// on the first label and where it changes ("Dec 2025", "Feb", "Apr"). The step counts labels,
    /// not points: a chart by the day marks only each month's first day, and every other mark is
    /// every other month, however many days lie between.
    static func xLabels(_ ticks: [ReportXTick?], keys: [String], band: CGFloat, spacing: CGFloat) -> [String: String] {
        let marked = ticks.indices.filter { ticks[$0] != nil && $0 < keys.count }
        guard !marked.isEmpty else { return [:] }
        // The nearest two marks decide how many marks a label must skip to have its room.
        let gap = zip(marked, marked.dropFirst()).map { $1 - $0 }.min() ?? 1
        let step = max(1, Int((spacing / max(band * CGFloat(gap), 0.01)).rounded(.up)))
        var out: [String: String] = [:]
        var lastYear: Int?
        for (order, index) in marked.enumerated() {
            guard let tick = ticks[index], (marked.count - 1 - order) % step == 0 else { continue }
            out[keys[index]] = lastYear == nil || lastYear != tick.year ? tick.long : tick.short
            lastYear = tick.year
        }
        return out
    }

    static func tickLabel(_ value: Double?, ticks: [Double], labels: [String]) -> String {
        guard let value, let index = ticks.firstIndex(where: { abs($0 - value) <= 1e-9 * max(1, abs(value)) }), index < labels.count else { return "" }
        return labels[index]
    }

    /// The column under a tap, from where the chart's plot area is.
    static func index(at location: CGPoint, proxy: ChartProxy, geometry: GeometryProxy, count: Int) -> Int? {
        guard count > 0, let anchor = proxy.plotFrame else { return nil }
        let plot = geometry[anchor]
        guard plot.width > 0, location.x >= plot.minX, location.x <= plot.maxX else { return nil }
        return min(count - 1, max(0, Int(((location.x - plot.minX) / (plot.width / CGFloat(count))).rounded(.down))))
    }
}

private struct ReportBarPiece: Identifiable {
    var id: Int
    var key: String
    var series: String
    var label: String
    var start: Double
    var end: Double
    var color: Int
    var text: String
    var title: String
}

private struct ReportLinePoint: Identifiable {
    var id: Int
    var key: String
    var value: Double
    var series: String
    var color: Int
    var dashed: Bool
    var label: String
    var text: String
    var title: String
    /// A point drawn a second time, to start the dashed stretch into the month under way.
    var echo = false
    /// Its key's place, for a line chart's x axis (`ReportLinesChart`).
    var x = 0
}

/// Columns by month (or any keys): one series, stacked series (positives up, negatives down) or
/// grouped series side by side, with an optional overlay line and average rule.
/// With a `legend`, its names hide and show their series and the scale follows. The month still
/// under way is drawn lighter, and the chart opens on the last complete one.
struct ReportColumnChart: View {
    /// Every series; `model` is what's drawn, without the hidden ones.
    private var full: ReportColumnModel
    private var legend: [ReportLegendItem]?
    private var height: CGFloat
    /// Without it the figures over the chart are left out, for a page whose own figures say them:
    /// a picked column still says its figures in a bubble.
    private var readout: Bool
    @State private var localIndex: Int?
    /// The point a finger is on while it scrubs a chart with a shared pin: the chart and its
    /// figures follow it here alone, and the pin (and the report under it) changes once, on release.
    @State private var scrubbing: Int?
    private var pin: Binding<String?>?
    private var selected: Int? {
        if let scrubbing { return scrubbing }
        if let pin { return pin.wrappedValue.flatMap { full.keys.firstIndex(of: $0) } }
        return localIndex
    }
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var hidden: Set<String> = []
    @ScaledMetric(relativeTo: .caption2) private var labelSpacing: CGFloat = 52
    @Environment(\.layoutDirection) private var direction

    init(model: ReportColumnModel, legend: [ReportLegendItem]? = nil, height: CGFloat = 220, readout: Bool = true, pin: Binding<String?>? = nil) {
        self.pin = pin
        full = model
        self.legend = legend
        self.height = height
        self.readout = readout
    }

    private var model: ReportColumnModel { full.without(hidden) }

    var body: some View {
        // Hidden amounts (AmountPrivacy): a chart of amounts, its axis written in masks, is
        // concealed whole; its shape would still give the figures away.
        if full.tickLabels.contains(AmountPrivacy.mask) && AmountPrivacy.shared.hidden {
            ConcealedChart(height: height)
        } else {
            chart
        }
    }

    @ViewBuilder private var chart: some View {
        let model = model
        let count = model.keys.count
        let shown = selected.flatMap { $0 < count ? $0 : nil } ?? model.opening
        VStack(alignment: .leading, spacing: 8) {
            if readout, shown >= 0 && shown < model.readouts.count { ReportReadoutView(title: model.titles[shown], rows: model.readouts[shown]) }
            // Months run left to right in every language, so a tap's column is counted from the left.
            GeometryReader { geometry in plot(width: geometry.size.width) }
                .overlay(alignment: (selected ?? 0) < count / 2 ? .topTrailing : .topLeading) {
                    if !readout, let selected, selected < count, selected < model.readouts.count {
                        ReportBubble(title: model.titles[selected], rows: model.readouts[selected])
                    }
                }
                .environment(\.layoutDirection, .leftToRight)
                .frame(height: height)
            if let legend, !legend.isEmpty {
                ReportLegendView(items: legend, hidden: hidden, onToggle: legend.count > 1 ? { label in
                    withAnimation(.easeInOut(duration: 0.25)) { hidden = ReportLegendView.toggled(hidden, label, legend: legend) }
                } : nil)
            }
        }
        // New figures: a pinned point still among them stays, as a month the chart alone picked can't.
        .onChange(of: full.keys) { _, keys in
            scrubbing = nil
            localIndex = nil
            if let pin, let key = pin.wrappedValue, !keys.contains(key) { pin.wrappedValue = nil }
        }
        .onChange(of: legend?.map(\.label)) { hidden = [] }
        // A tap anywhere off the chart lets go of the picked month.
        .onTapAway { if pin == nil && localIndex != nil { localIndex = nil } }
    }

    /// A point picked or let go by a tap: the marker moves there in one short step.
    private func choose(_ index: Int?) {
        scrubbing = nil
        withAnimation(reduceMotion ? nil : .easeOut(duration: 0.15)) {
            if let pin { pin.wrappedValue = index.flatMap { full.keys.indices.contains($0) ? full.keys[$0] : nil } }
            else { localIndex = index }
        }
    }

    /// Preview the point immediately and keep the previous selection until release.
    private func scrub(to index: Int) {
        if index != scrubbing { scrubbing = index }
    }

    /// Always clear the preview. A cancelled gesture leaves the previous pin in place.
    private func release(_ completed: Bool) {
        defer { scrubbing = nil }
        guard completed, let index = scrubbing, full.keys.indices.contains(index) else { return }
        if let pin { pin.wrappedValue = full.keys[index] }
        else { localIndex = index }
    }

    private func value(_ series: ReportColumnSeries, _ index: Int) -> Double { index < series.values.count ? series.values[index] : 0 }

    private func pieces() -> [ReportBarPiece] {
        var out: [ReportBarPiece] = []
        for index in model.keys.indices {
            var top = 0.0
            var bottom = 0.0
            for (k, series) in model.series.enumerated() {
                let v = value(series, index)
                let text = k < model.texts.count && index < model.texts[k].count ? model.texts[k][index] : ""
                func piece(_ start: Double, _ end: Double) -> ReportBarPiece {
                    ReportBarPiece(id: out.count, key: model.keys[index], series: series.key, label: series.label, start: start, end: end,
                                   color: series.color, text: text, title: model.titles[index])
                }
                if model.grouped {
                    out.append(piece(0, v))
                } else if v > 0 {
                    out.append(piece(top, top + v))
                    top += v
                } else if v < 0 {
                    out.append(piece(bottom, bottom + v))
                    bottom += v
                }
            }
        }
        return out
    }

    private func linePoints(_ line: ReportLineOverlay) -> [ReportLinePoint] {
        var out: [ReportLinePoint] = []
        var segment = 0
        for (index, value) in line.values.enumerated() where index < model.keys.count {
            guard let value else {
                segment += 1
                continue
            }
            // The stretch into the month under way is dashed: it starts again from the month before.
            if index == model.partial, let before = out.last, before.series == "line-\(segment)" {
                segment += 1
                out.append(ReportLinePoint(id: out.count, key: before.key, value: before.value, series: "line-\(segment)", color: line.color, dashed: true,
                                           label: line.label, text: "", title: before.title, echo: true))
            }
            out.append(ReportLinePoint(id: out.count, key: model.keys[index], value: value, series: "line-\(segment)", color: line.color, dashed: line.dashed || index == model.partial,
                                       label: line.label, text: index < model.lineTexts.count ? model.lineTexts[index] ?? "" : "", title: model.titles[index]))
        }
        return out
    }

    private func plot(width: CGFloat) -> some View {
        let model = model
        let count = max(1, model.keys.count)
        let band = max(1, width - 52) / CGFloat(count)
        let underWay: String? = model.partial >= 0 && model.partial < model.keys.count ? model.keys[model.partial] : nil
        let barWidth = min(24, max(2, band * 0.62))
        let seriesCount = max(1, model.series.count)
        let groupWidth = min(band * 0.8, CGFloat(seriesCount) * 24 + CGFloat(seriesCount - 1) * 2)
        let each = max(2, (groupWidth - CGFloat(seriesCount - 1) * 2) / CGFloat(seriesCount))
        let labels = ReportAxis.xLabels(model.xTicks, keys: model.keys, band: band, spacing: labelSpacing)
        let bars = pieces()
        let points = model.line.map(linePoints) ?? []
        let low = model.ticks.first ?? 0
        let high = model.ticks.last ?? 1
        return Chart {
            if let selected, selected < model.keys.count {
                RectangleMark(x: .value("Month", model.keys[selected]), yStart: .value("Amount", low), yEnd: .value("Amount", high), width: .ratio(1))
                    .foregroundStyle(Color.primary.opacity(0.07))
                    .accessibilityHidden(true)
            }
            RuleMark(y: .value("Zero", 0.0))
                .foregroundStyle(Color.secondary.opacity(0.6))
                .lineStyle(StrokeStyle(lineWidth: 1))
                .accessibilityHidden(true)
            ForEach(bars) { bar in
                if model.grouped {
                    BarMark(x: .value("Month", bar.key), yStart: .value("Amount", bar.start), yEnd: .value("Amount", bar.end), width: .fixed(each))
                        .position(by: .value("Series", bar.series), axis: .horizontal, span: .fixed(groupWidth))
                        .foregroundStyle(ReportPalette.color(bar.color).opacity(bar.key == underWay ? ReportPalette.soFar : 1))
                        .cornerRadius(3)
                        .accessibilityLabel("\(bar.title), \(bar.label)")
                        .accessibilityValue(bar.text)
                } else {
                    BarMark(x: .value("Month", bar.key), yStart: .value("Amount", bar.start), yEnd: .value("Amount", bar.end), width: .fixed(barWidth))
                        .foregroundStyle(ReportPalette.color(bar.color).opacity(bar.key == underWay ? ReportPalette.soFar : 1))
                        .cornerRadius(3)
                        .accessibilityLabel(model.series.count > 1 ? "\(bar.title), \(bar.label)" : bar.title)
                        .accessibilityValue(bar.text)
                }
            }
            if let average = model.average {
                RuleMark(y: .value("Average", average))
                    .foregroundStyle(Color.secondary)
                    .lineStyle(StrokeStyle(lineWidth: 1, dash: [4, 3]))
                    .annotation(position: .top, alignment: .trailing, spacing: 2) {
                        Text(amounts: model.averageText ?? "").font(.caption2).monospacedDigit().foregroundStyle(Color.secondary)
                            .padding(.horizontal, 3)
                            .background(Color.cardBackground.opacity(0.85), in: RoundedRectangle(cornerRadius: 3))
                            .environment(\.layoutDirection, direction)
                    }
                    .accessibilityLabel(model.averageText ?? String(localized: "Average"))
            }
            ForEach(points) { point in
                LineMark(x: .value("Month", point.key), y: .value("Amount", point.value), series: .value("Line", point.series))
                    .foregroundStyle(ReportPalette.color(point.color))
                    .lineStyle(StrokeStyle(lineWidth: 2, lineCap: .round, lineJoin: .round, dash: point.dashed ? [3, 3] : []))
                    .accessibilityLabel("\(point.title), \(point.label)")
                    .accessibilityValue(point.text)
                    .accessibilityHidden(point.echo)
            }
            if let last = points.last {
                PointMark(x: .value("Month", last.key), y: .value("Amount", last.value))
                    .foregroundStyle(ReportPalette.color(last.color))
                    .symbolSize(40)
                    .accessibilityHidden(true)
            }
        }
        .chartXScale(domain: model.keys)
        .chartYScale(domain: low...high)
        .chartXAxis {
            AxisMarks(values: model.keys.filter { labels[$0] != nil }) { value in
                AxisValueLabel(labels[value.as(String.self) ?? ""] ?? "", collisionResolution: .disabled)
            }
        }
        .chartYAxis {
            AxisMarks(position: .trailing, values: model.ticks) { value in
                AxisGridLine()
                AxisValueLabel(ReportAxis.tickLabel(value.as(Double.self), ticks: model.ticks, labels: model.tickLabels))
            }
        }
        .modifier(ReportUnitLabel(unit: model.unit))
        .chartLegend(.hidden)
        .chartOverlay { proxy in
            GeometryReader { geometry in
                // A tap picks a month; dragging across reads each in turn; an up-and-down drag scrolls the page.
                ChartTouch(onTap: { location in
                    let index = ReportAxis.index(at: location, proxy: proxy, geometry: geometry, count: model.keys.count)
                    choose(index == nil || index == selected ? nil : index)
                }, onScrub: { location in
                    guard let index = ReportAxis.index(at: location, proxy: proxy, geometry: geometry, count: model.keys.count) else { return }
                    scrub(to: index)
                }, onScrubEnd: release)
                .sensoryFeedback(.selection, trigger: selected)
                .accessibilityHidden(true)
            }
        }
        .accessibilityLabel(model.label)
    }
}

/// Lines over months or days on one axis that includes zero; a single line gets a light wash.
/// With a `legend`, its names hide and show their lines and the scale follows. The stretch into the
/// month still under way is dashed, and the chart opens on the last complete one.
struct ReportLinesChart: View {
    /// Every line; `model` is what's drawn, without the hidden ones.
    private var full: ReportLinesModel
    private var legend: [ReportLegendItem]?
    private var height: CGFloat
    /// As ReportColumnChart's: without it, a picked point says its figures in a bubble.
    private var readout: Bool
    /// Beside a figure, which says the point picked: the line alone, with its first and last months
    /// named, and the pin follows a finger as it goes.
    private var small: Bool
    @State private var localIndex: Int?
    /// The point a finger is on while it scrubs a chart with a shared pin: the chart and its
    /// figures follow it here alone, and the pin (and the report under it) changes once, on release.
    @State private var scrubbing: Int?
    private var pin: Binding<String?>?
    private var selected: Int? {
        if let scrubbing { return scrubbing }
        if let pin { return pin.wrappedValue.flatMap { full.keys.firstIndex(of: $0) } }
        return localIndex
    }
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var hidden: Set<String> = []
    @ScaledMetric(relativeTo: .caption2) private var labelSpacing: CGFloat = 52
    /// VoiceOver reads a chart point by point: it's given every day.
    @Environment(\.accessibilityVoiceOverEnabled) private var voiceOver

    init(model: ReportLinesModel, legend: [ReportLegendItem]? = nil, height: CGFloat = 220, readout: Bool = true, pin: Binding<String?>? = nil, small: Bool = false) {
        self.pin = pin
        self.small = small
        full = model
        self.legend = legend
        self.height = height
        self.readout = readout
    }

    private var model: ReportLinesModel { full.without(hidden) }

    var body: some View {
        // Hidden amounts (AmountPrivacy): a chart of amounts, its axis written in masks, is
        // concealed whole; its shape would still give the figures away.
        if full.tickLabels.contains(AmountPrivacy.mask) && AmountPrivacy.shared.hidden {
            ConcealedChart(height: height)
        } else {
            chart
        }
    }

    @ViewBuilder private var chart: some View {
        let model = model
        let count = model.keys.count
        let shown = selected.flatMap { $0 < count ? $0 : nil } ?? model.opening
        VStack(alignment: .leading, spacing: 8) {
            if readout, shown >= 0 && shown < model.readouts.count { ReportReadoutView(title: model.titles[shown], rows: model.readouts[shown]) }
            // Time runs left to right in every language, so a tap's point is counted from the left.
            GeometryReader { geometry in plot(width: geometry.size.width) }
                .overlay(alignment: (selected ?? 0) < count / 2 ? .topTrailing : .topLeading) {
                    if !readout, !small, let selected, selected < count, selected < model.readouts.count {
                        ReportBubble(title: model.titles[selected], rows: model.readouts[selected])
                    }
                }
                .environment(\.layoutDirection, .leftToRight)
                .frame(height: height)
            if small {
                ReportChartEnds(first: model.keys.first.map(ReportMath.monthAbbrev), last: model.keys.last.map(ReportMath.monthAbbrev)).padding(.top, -6)
            }
            if let legend, !legend.isEmpty {
                ReportLegendView(items: legend, hidden: hidden, onToggle: legend.count > 1 ? { label in
                    withAnimation(.easeInOut(duration: 0.25)) { hidden = ReportLegendView.toggled(hidden, label, legend: legend) }
                } : nil)
            }
        }
        // New figures: a pinned point still among them stays, as a month the chart alone picked can't.
        .onChange(of: full.keys) { _, keys in
            scrubbing = nil
            localIndex = nil
            if let pin, let key = pin.wrappedValue, !keys.contains(key) { pin.wrappedValue = nil }
        }
        .onChange(of: legend?.map(\.label)) { hidden = [] }
        // A tap anywhere off the chart lets go of the picked month.
        .onTapAway { if pin == nil && localIndex != nil { localIndex = nil } }
    }

    /// A point picked or let go by a tap: the marker moves there in one short step.
    private func choose(_ index: Int?) {
        scrubbing = nil
        withAnimation(reduceMotion ? nil : .easeOut(duration: 0.15)) {
            if let pin { pin.wrappedValue = index.flatMap { full.keys.indices.contains($0) ? full.keys[$0] : nil } }
            else { localIndex = index }
        }
    }

    /// Preview the point immediately and keep the previous selection until release.
    private func scrub(to index: Int) {
        if index != scrubbing { scrubbing = index }
        if small, let pin, full.keys.indices.contains(index), pin.wrappedValue != full.keys[index] { pin.wrappedValue = full.keys[index] }
    }

    /// Always clear the preview. A cancelled gesture leaves the previous pin in place.
    private func release(_ completed: Bool) {
        defer { scrubbing = nil }
        guard completed, let index = scrubbing, full.keys.indices.contains(index) else { return }
        if let pin { pin.wrappedValue = full.keys[index] }
        else { localIndex = index }
    }

    private func points() -> [ReportLinePoint] {
        var out: [ReportLinePoint] = []
        for (k, series) in model.series.enumerated() {
            var segment = 0
            for (index, value) in series.values.enumerated() where index < model.keys.count {
                guard let value else {
                    segment += 1
                    continue
                }
                let text = k < model.texts.count && index < model.texts[k].count ? model.texts[k][index] ?? "" : ""
                // The stretch into the month under way is dashed: it starts again from the month before.
                if index == model.partial, !series.dashed, let before = out.last, before.series == "\(series.key)#\(segment)" {
                    segment += 1
                    out.append(ReportLinePoint(id: out.count, key: before.key, value: before.value, series: "\(series.key)#\(segment)", color: series.color,
                                               dashed: true, label: series.label, text: "", title: before.title, echo: true, x: before.x))
                }
                out.append(ReportLinePoint(id: out.count, key: model.keys[index], value: value, series: "\(series.key)#\(segment)", color: series.color,
                                           dashed: series.dashed || index == model.partial, label: series.label, text: text, title: model.titles[index], x: index))
            }
        }
        return thinned(out)
    }

    /// A day-by-day line drawn through its bends only (`ReportMath.bends`), to within a fraction
    /// of a point of every day: drawn the same, laid out in a fraction of the time. Monthly lines
    /// are few enough to keep every point, and VoiceOver is given every one.
    private func thinned(_ points: [ReportLinePoint]) -> [ReportLinePoint] {
        guard model.keys.count > 60, !voiceOver, let low = model.ticks.first, let high = model.ticks.last, high > low else { return points }
        let tolerance = (high - low) / 1000
        var out: [ReportLinePoint] = []
        out.reserveCapacity(points.count / 4)
        var start = 0
        while start < points.count {
            var end = start + 1
            // A stretch: one series' run of points, all solid or all dashed.
            while end < points.count, points[end].series == points[start].series, points[end].dashed == points[start].dashed { end += 1 }
            let stretch = points[start..<end]
            for index in ReportMath.bends(stretch.map(\.value), tolerance: tolerance) { out.append(stretch[start + index]) }
            start = end
        }
        return out
    }

    private func plot(width: CGFloat) -> some View {
        let model = model
        let count = max(1, model.keys.count)
        let band = max(1, width - 52) / CGFloat(count)
        let labels = small ? [:] : ReportAxis.xLabels(model.xTicks, keys: model.keys, band: band, spacing: labelSpacing)
        let all = points()
        let ends = model.series.indices.compactMap { k in all.last { $0.series.hasPrefix("\(model.series[k].key)#") } }
        let low = model.ticks.first ?? 0
        let high = model.ticks.last ?? 1
        let pointMarks = count <= 1
        // Read off the series, not the points drawn: a thinned line may have none on that day.
        let chosen: [ReportLinePoint] = selected.flatMap { index in
            index < model.keys.count ? model.series.enumerated().compactMap { k, series in
                guard index < series.values.count, let value = series.values[index] else { return nil }
                return ReportLinePoint(id: k, key: model.keys[index], value: value, series: series.key, color: series.color, dashed: false,
                                       label: series.label, text: "", title: model.titles[index], x: index)
            } : nil
        } ?? []
        return Chart {
            RuleMark(y: .value("Zero", 0.0))
                .foregroundStyle(Color.secondary.opacity(0.6))
                .lineStyle(StrokeStyle(lineWidth: 1))
                .accessibilityHidden(true)
            if model.wash {
                ForEach(all) { point in
                    AreaMark(x: .value("Day", point.x), yStart: .value("Base", 0.0), yEnd: .value("Amount", point.value), series: .value("Series", point.series))
                        .foregroundStyle(ReportPalette.color(point.color).opacity(0.12))
                        .accessibilityHidden(true)
                }
            }
            ForEach(all) { point in
                LineMark(x: .value("Day", point.x), y: .value("Amount", point.value), series: .value("Series", point.series))
                    .foregroundStyle(ReportPalette.color(point.color))
                    .lineStyle(StrokeStyle(lineWidth: 2, lineCap: .round, lineJoin: .round, dash: point.dashed ? [6, 4] : []))
                    .accessibilityLabel(model.series.count > 1 ? "\(point.title), \(point.label)" : point.title)
                    .accessibilityValue(point.text)
                    .accessibilityHidden(point.echo)
                if pointMarks {
                    PointMark(x: .value("Day", point.x), y: .value("Amount", point.value))
                        .foregroundStyle(ReportPalette.color(point.color))
                        .accessibilityHidden(true)
                }
            }
            if let selected, selected < model.keys.count {
                RuleMark(x: .value("Day", selected))
                    .foregroundStyle(Color.secondary)
                    .lineStyle(StrokeStyle(lineWidth: 1))
                    .accessibilityHidden(true)
            }
            ForEach(selected == nil ? ends : chosen) { point in
                PointMark(x: .value("Day", point.x), y: .value("Amount", point.value))
                    .foregroundStyle(ReportPalette.color(point.color))
                    .symbolSize(40)
                    .accessibilityHidden(true)
            }
        }
        // The keys' places, not the keys, each in the middle of its band as a category would be:
        // Charts looks each point's category up along the axis one by one, and a year of days
        // took over 250 ms of every tap on the forecast's pills.
        .chartXScale(domain: -0.5...(Double(count) - 0.5))
        .chartYScale(domain: low...high)
        .chartXAxis {
            AxisMarks(values: model.keys.indices.filter { labels[model.keys[$0]] != nil }) { value in
                AxisValueLabel(value.as(Int.self).flatMap { $0 < model.keys.count ? labels[model.keys[$0]] : nil } ?? "", collisionResolution: .disabled)
            }
        }
        .chartYAxis {
            AxisMarks(position: .trailing, values: small ? [] : model.ticks) { value in
                AxisGridLine()
                AxisValueLabel(ReportAxis.tickLabel(value.as(Double.self), ticks: model.ticks, labels: model.tickLabels))
            }
        }
        .modifier(ReportUnitLabel(unit: small ? nil : model.unit))
        .chartLegend(.hidden)
        .chartOverlay { proxy in
            GeometryReader { geometry in
                // A tap picks a month; dragging across reads each in turn; an up-and-down drag scrolls the page.
                ChartTouch(onTap: { location in
                    let index = ReportAxis.index(at: location, proxy: proxy, geometry: geometry, count: model.keys.count)
                    choose(index == nil || index == selected ? nil : index)
                }, onScrub: { location in
                    guard let index = ReportAxis.index(at: location, proxy: proxy, geometry: geometry, count: model.keys.count) else { return }
                    scrub(to: index)
                }, onScrubEnd: release)
                .sensoryFeedback(.selection, trigger: selected)
                .accessibilityHidden(true)
            }
        }
        .accessibilityLabel(model.label)
        .modifier(ReportSpokenStops(model: small ? model : nil))
    }

    /// The days a small line is read at: about a month apart from the first, and its last.
    static func stops(_ count: Int) -> [Int] {
        guard count > 1 else { return Array(0..<max(0, count)) }
        return Array(stride(from: 0, to: count - 1, by: max(1, (count + 5) / 6))) + [count - 1]
    }
}

/// A small line, for VoiceOver: a few days and their figures. Its points are too close together to
/// be read one by one, and Charts would sum them up in cents.
private struct ReportSpokenStops: ViewModifier {
    var model: ReportLinesModel?

    func body(content: Content) -> some View {
        if let model, let texts = model.texts.first {
            content.accessibilityChildren {
                HStack(spacing: 0) {
                    ForEach(ReportLinesChart.stops(min(texts.count, model.titles.count)), id: \.self) { index in
                        Rectangle().accessibilityLabel(model.titles[index]).accessibilityValue(texts[index] ?? "")
                    }
                }
            }
        } else {
            content
        }
    }
}

/// Parts of a whole as a ring, largest first, the total in the middle. A tap picks a slice: it
/// stands out, the others fade, and the middle says its amount and share. A second tap, or a tap
/// on the middle, opens it, where there's something to open.
struct ReportDonut: View {
    var slices: [ReportSlice]
    var centerValue: String
    var centerLabel: String
    var picked: String? = nil
    var onPick: ((String?) -> Void)? = nil
    var onOpen: ((String) -> Void)? = nil
    /// What opening a slice shows: "See transactions", "See categories".
    var openLabel: String = String(localized: "See transactions")
    /// The largest the ring grows: a report's own, or smaller beside a key of its parts.
    var largest: CGFloat = 280
    @ScaledMetric(relativeTo: .body) private var size: CGFloat = 200
    @Environment(\.reportFiguresFor) private var figuresFor

    var clearOnTapAway = true
    var fixedCenter = false
    var body: some View {
        let shown = slices.filter { $0.value > 0 }
        let side = min(size, largest)
        let total = shown.map(\.value).reportSum
        let chosen = shown.first { $0.key == picked }
        let opens = chosen.map { canOpen($0.key) } ?? false
        ZStack {
            if shown.isEmpty {
                Circle().stroke(Color.insetBackground, lineWidth: side * 0.19).padding(side * 0.095)
            } else {
                Chart(shown) { slice in
                    // A ring of many thin slices keeps narrower gaps, so the slices still show.
                    SectorMark(angle: .value("Amount", Double(slice.value)), innerRadius: .ratio(0.62),
                               outerRadius: .ratio(chosen == nil || slice.key == picked ? 1 : 0.95), angularInset: shown.count > 12 ? 0.5 : shown.count > 1 ? 1 : 0)
                        // A picked slice comes nearer its group's own colour, so even a light tint stands out from the faded rest.
                        .foregroundStyle(ReportPalette.tinted(slice.color, chosen != nil && slice.key == picked ? slice.tint / 2 : slice.tint)
                            .opacity(chosen == nil || slice.key == picked ? 1 : 0.35))
                        .cornerRadius(2)
                        .accessibilityLabel(slice.label)
                        .accessibilityValue("\(AmountPrivacy.spoken(slice.valueText)), \(ReportMath.share(slice.value, total))")
                }
                .chartLegend(.hidden)
                .chartOverlay { _ in
                    GeometryReader { geometry in
                        if onPick != nil {
                            Rectangle().fill(.clear).contentShape(Rectangle())
                                .onTapGesture { location in tapped(sliceKey(at: location, in: geometry.size, shown: shown), inMiddle: inMiddle(location, geometry.size)) }
                                .accessibilityHidden(true)
                        }
                    }
                }
                // Clockwise from the top in every language, as `sliceKey` reads a tap.
                .environment(\.layoutDirection, .leftToRight)
                .animation(.easeInOut(duration: 0.2), value: picked)
                // Another period, or other filters, turns the ring to its figures. The turn is the
                // ring's own: the page draws the new period plainly, and no row of the list moves.
                .animation(.smooth(duration: 0.45), value: figuresFor)
            }
            VStack(spacing: 1) {
                if let chosen, !fixedCenter {
                    Text(amounts: chosen.valueText).font(.headline).monospacedDigit().lineLimit(1).minimumScaleFactor(0.5)
                    Text("\(chosen.label) · \(ReportMath.share(chosen.value, total))").font(.caption).foregroundStyle(Color.secondary)
                        .lineLimit(2).multilineTextAlignment(.center).minimumScaleFactor(0.8)
                    if opens { Text(openLabel).font(.caption.weight(.semibold)).foregroundStyle(Color.urAccent).padding(.top, 2) }
                } else {
                    Text(amounts: centerValue).font(.headline).monospacedDigit().lineLimit(1).minimumScaleFactor(0.5)
                        .contentTransition(.numericText())
                        .animation(.smooth(duration: 0.45), value: figuresFor)
                    Text(centerLabel).font(.caption).foregroundStyle(Color.secondary).lineLimit(1)
                }
            }
            .frame(width: side * 0.54)
            .allowsHitTesting(false)
            .accessibilityElement(children: .combine)
        }
        .frame(width: side, height: side)
        .frame(maxWidth: .infinity)
        // As a list's row, its line runs from the row's edge like the rows under it, not from the total in its middle.
        .alignmentGuide(.listRowSeparatorLeading) { _ in 0 }
        .sensoryFeedback(.selection, trigger: picked)
        .accessibilityAction(named: Text(openLabel)) { if let chosen, opens { onOpen?(chosen.key) } }
        .onTapAway { if clearOnTapAway && picked != nil { onPick?(nil) } }
    }

    private func canOpen(_ key: String) -> Bool { onOpen != nil && key != "__other" }

    /// A slice picks it, the picked slice or the middle opens it, and anywhere else lets go.
    private func tapped(_ key: String?, inMiddle: Bool) {
        if let picked, key == picked || (key == nil && inMiddle) {
            if canOpen(picked) { onOpen?(picked) } else if key == nil { onPick?(nil) }
        } else {
            onPick?(key)
        }
    }

    private func inMiddle(_ location: CGPoint, _ size: CGSize) -> Bool {
        let dx = location.x - size.width / 2, dy = location.y - size.height / 2
        return (dx * dx + dy * dy).squareRoot() < min(size.width, size.height) / 2 * 0.6
    }

    private func sliceKey(at location: CGPoint, in size: CGSize, shown: [ReportSlice]) -> String? {
        let center = CGPoint(x: size.width / 2, y: size.height / 2)
        let outer = min(size.width, size.height) / 2
        let dx = location.x - center.x
        let dy = location.y - center.y
        let radius = (dx * dx + dy * dy).squareRoot()
        guard radius >= outer * 0.6, radius <= outer else { return nil }
        var degrees = atan2(dx, -dy) * 180 / .pi
        if degrees < 0 { degrees += 360 }
        let total = Double(shown.map(\.value).reportSum)
        guard total > 0 else { return nil }
        var start = 0.0
        for slice in shown {
            let end = start + Double(slice.value) / total * 360
            if degrees >= start && degrees < end { return slice.key }
            start = end
        }
        return nil
    }
}

/// A ranked bar under its name, amount and share.
struct ReportBarRowView: View {
    var row: ReportBarRow
    var defaultColor = 0
    /// With something picked on the chart: whether it's this row. The others fade.
    var picked: Bool? = nil

    /// As on the ring: the picked row's colour comes nearer its group's own.
    private var tint: Double { picked == true ? row.tint / 2 : row.tint }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            // The name beside its figures while it fits there on one line; else the name takes the
            // width, wrapping whole words, and the figures go under it at the end, whole (A6-F10, as
            // Android's legend): beside them at the largest text it shrank to a letter or two.
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 6) {
                    key
                    Text(row.label).lineLimit(1)
                    Spacer(minLength: 4)
                    figures
                }
                VStack(alignment: .leading, spacing: 2) {
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        key
                        Text(row.label).fixedSize(horizontal: false, vertical: true)
                    }
                    figures.frame(maxWidth: .infinity, alignment: .trailing)
                }
            }
            .font(.subheadline)
            if let note = row.note {
                Text(note).font(.footnote).monospacedDigit().foregroundStyle(Color.secondary).lineLimit(1)
            }
            GeometryReader { geometry in
                RoundedRectangle(cornerRadius: 3, style: .continuous)
                    .fill(ReportPalette.tinted(row.color ?? defaultColor, tint))
                    .frame(width: max(0, geometry.size.width * min(1, max(0, row.fraction))))
            }
            .frame(height: 8)
        }
        .padding(.vertical, 3)
        .opacity(picked == false ? 0.45 : 1)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(row.label)
        .accessibilityValue(AmountPrivacy.spoken([row.valueText, row.note, row.detail].compactMap { $0 }.joined(separator: ", ")))
        .accessibilityAddTraits(picked == true ? .isSelected : [])
    }

    @ViewBuilder private var key: some View {
        if let color = row.color { ReportLegendKey(color: ReportPalette.tinted(color, tint)) }
    }

    /// The amount and its share, each on one line and never cut.
    private var figures: some View {
        HStack(spacing: 6) {
            Text(amounts: row.valueText).fontWeight(.semibold).monospacedDigit().lineLimit(1).fixedSize()
            if let detail = row.detail {
                Text(detail).font(.footnote).foregroundStyle(Color.secondary).monospacedDigit().lineLimit(1).fixedSize()
                    .frame(minWidth: 40, alignment: .trailing)
            }
        }
    }
}

/// A change either side of a centre line: less towards the start (left, or right in Arabic), more towards the end.
struct ReportDivergingRowView: View {
    var row: ReportDivRow
    @Environment(\.layoutDirection) private var direction
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let color = ReportPalette.color(row.color)
        VStack(alignment: .leading, spacing: 6) {
            Group {
                if typeSize.isAccessibilitySize {
                    // Large text: the name, the change and the average each take their own line.
                    VStack(alignment: .leading, spacing: 2) {
                        Text(row.label)
                        change
                        average
                    }
                } else {
                    HStack(spacing: 8) {
                        Text(row.label).lineLimit(1)
                        Spacer(minLength: 8)
                        change.lineLimit(1)
                        average.lineLimit(1)
                    }
                }
            }
            .font(.subheadline)
            // Hidden amounts (AmountPrivacy): the bars' lengths compare the changes, so they're left out.
            if !AmountPrivacy.shared.hidden { bar(color) }
        }
        .padding(.vertical, 3)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(row.label)
        .accessibilityValue("\(AmountPrivacy.spoken(row.valueText)), \(AmountPrivacy.spoken(row.detail))")
    }

    private var change: Text { Text(amounts: row.valueText).fontWeight(.semibold).monospacedDigit() }
    private var average: Text { Text(amounts: row.detail).font(.footnote).foregroundStyle(Color.secondary).monospacedDigit() }

    /// Placed by offsets from the left edge, so it's laid out left to right and mirrored by hand in Arabic.
    private func bar(_ color: Color) -> some View {
        let drawsLeft = (row.fraction < 0) == (direction == .leftToRight)
        return GeometryReader { geometry in
            let half = (geometry.size.width - 1) / 2
            let length = half * CGFloat(min(1, abs(row.fraction)))
            ZStack(alignment: .topLeading) {
                Rectangle().fill(Color.secondary.opacity(0.5)).frame(width: 1, height: 12).offset(x: half)
                RoundedRectangle(cornerRadius: 3, style: .continuous).fill(color)
                    .frame(width: length, height: 12)
                    .offset(x: drawsLeft ? half - length : half + 1)
            }
        }
        .environment(\.layoutDirection, .leftToRight)
        .frame(height: 12)
    }
}

/// Days a month at a time, as a calendar: each day shaded in five steps by how much was spent, its
/// date in the corner. Swipe or use the arrows for other months; it opens on the latest. Days
/// outside the report's range are left plain.
struct ReportMonthCalendar: View {
    var model: ReportHeatModel
    var selected: Int
    var onDay: (Int) -> Void
    @State private var page: Int?

    var body: some View {
        let months = ReportMonthCalendar.months(model)
        let shown = min(max(0, page ?? months.count - 1), max(0, months.count - 1))
        let weekStart = ReportMonthCalendar.weekStart(model)
        // Where each day is among the report's days: looked up once for all the months, not once a month.
        var index: [String: Int] = [:]
        for (at, day) in model.days.enumerated() { index[day] = at }
        return VStack(spacing: 6) {
            HStack {
                step(-1, "chevron.backward", String(localized: "Previous month"), enabled: shown > 0, shown: shown)
                Text(months.indices.contains(shown) ? ReportMath.monthName(months[shown]) : "")
                    .font(.subheadline.weight(.semibold)).lineLimit(1).frame(maxWidth: .infinity)
                step(1, "chevron.forward", String(localized: "Next month"), enabled: shown < months.count - 1, shown: shown)
            }
            HStack(spacing: 4) {
                ForEach(0..<7, id: \.self) { k in
                    Text(ReportMath.weekdayName((k + weekStart) % 7, short: true)).font(.caption2).foregroundStyle(Color.secondary)
                        .lineLimit(1).minimumScaleFactor(0.7).frame(maxWidth: .infinity)
                }
            }
            .accessibilityHidden(true)
            // Months side by side, a page each, as Android's HorizontalPager has them: a sideways swipe
            // turns the month (towards the start of the line for the next, in either direction of
            // writing) and an up-and-down drag is left to the report, which scrolls.
            ScrollView(.horizontal) {
                HStack(alignment: .top, spacing: 0) {
                    ForEach(months.indices, id: \.self) { at in
                        grid(months[at], weekStart: weekStart, index: index).containerRelativeFrame(.horizontal)
                    }
                }
                .scrollTargetLayout()
            }
            .scrollTargetBehavior(.paging)
            .scrollIndicators(.hidden)
            .scrollPosition(id: $page)
        }
        .onAppear { if page == nil { page = months.count - 1 } }
        .onChange(of: model.days) { page = ReportMonthCalendar.months(model).count - 1 }
        .onChange(of: selected) { _, index in
            // A day picked from elsewhere (the Biggest days list) brings its month.
            guard model.days.indices.contains(index), let at = months.firstIndex(of: String(model.days[index].prefix(7))) else { return }
            if at != shown { page = at }
        }
    }

    private func step(_ by: Int, _ symbol: String, _ label: String, enabled: Bool, shown: Int) -> some View {
        Button { withAnimation(.easeInOut(duration: 0.2)) { page = shown + by } } label: {
            Image(systemName: symbol).font(.body.weight(.semibold)).frame(width: 44, height: 36).contentShape(Rectangle())
        }
        .buttonStyle(.borderless)
        .disabled(!enabled)
        .accessibilityLabel(label)
    }

    private func grid(_ month: String, weekStart: Int, index: [String: Int]) -> some View {
        let cells = ReportMonthCalendar.cells(month, weekStart: weekStart)
        let weeks = stride(from: 0, to: cells.count, by: 7).map { Array(cells[$0..<min($0 + 7, cells.count)]) }
        return VStack(spacing: 4) {
            ForEach(weeks.indices, id: \.self) { w in
                HStack(spacing: 4) {
                    ForEach(0..<7, id: \.self) { k in
                        let day: String? = k < weeks[w].count ? weeks[w][k] : nil
                        Group {
                            if let day { cell(day, at: index[day]) } else { Color.clear }
                        }
                        .frame(maxWidth: .infinity)
                        .aspectRatio(1.15, contentMode: .fit)
                    }
                }
            }
        }
    }

    @ViewBuilder private func cell(_ day: String, at index: Int?) -> some View {
        let level = index.map { min(5, max(0, model.levels[$0])) }
        let picked = index != nil && index == selected
        let shape = RoundedRectangle(cornerRadius: 8, style: .continuous)
        let date = String(Int(day.suffix(2)) ?? 0)
        let face = Text(date).font(.caption2.weight(picked ? .bold : .medium)).monospacedDigit()
            .foregroundStyle(level.map(ReportPalette.heatInk) ?? Color.secondary.opacity(0.55))
            .padding(.horizontal, 5).padding(.vertical, 3)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .background(level.map { ReportPalette.heat[$0] } ?? Color.clear, in: shape)
            .overlay { if level == 0 { shape.strokeBorder(Color.primary.opacity(0.12)) } }
            .overlay { if picked { shape.strokeBorder(Color.primary, lineWidth: 2) } }
        if let index {
            Button { onDay(index) } label: { face }
                .buttonStyle(.plain)
                .accessibilityLabel(model.titles[index])
                .accessibilityValue(model.spent[index] ? String(localized: "\(AmountPrivacy.spoken(model.amounts[index])) spent") : String(localized: "Nothing spent"))
                .accessibilityAddTraits(picked ? .isSelected : [])
        } else {
            face.accessibilityHidden(true)
        }
    }

    /// The months the report's days fall in, in order.
    static func months(_ model: ReportHeatModel) -> [String] {
        var out: [String] = []
        for day in model.days where out.last != String(day.prefix(7)) { out.append(String(day.prefix(7))) }
        return out
    }

    /// The week starts where the report's does: the first day's weekday less its place in the week.
    static func weekStart(_ model: ReportHeatModel) -> Int {
        guard let first = model.days.first else { return 0 }
        return ((ReportMath.jsWeekday(first) - model.lead) % 7 + 7) % 7
    }

    /// A month's days in calendar order, with a gap (nil) for each weekday before its first.
    static func cells(_ month: String, weekStart: Int) -> [String?] {
        let first = "\(month)-01"
        let (_, last) = Dates.monthBounds(month)
        let count = Int(last.suffix(2)) ?? 30
        let lead = ((ReportMath.jsWeekday(first) - weekStart) % 7 + 7) % 7
        return Array(repeating: nil, count: lead) + (1...max(1, count)).map { String(format: "%@-%02d", month, $0) }
    }
}

/// Touches on a chart as Android's take them (Charts.kt: detectTapGestures and
/// detectHorizontalDragGestures): a tap picks, a sideways drag reads across, and a drag that starts
/// up or down is left to the page, which scrolls. A SwiftUI DragGesture on a chart inside a scrolling
/// page takes every drag that starts on it, sideways or not, so the page couldn't be scrolled from a
/// chart. Positions are in the view's own space from its left edge; the charts lay out left to right.
struct ChartTouch: UIViewRepresentable {
    var onTap: (CGPoint) -> Void
    var onScrub: ((CGPoint) -> Void)? = nil
    /// The finger lifted (or the drag was taken over) after scrubbing.
    var onScrubEnd: ((Bool) -> Void)? = nil

    func makeUIView(context: Context) -> UIView {
        let view = UIView()
        view.backgroundColor = .clear
        let tap = UITapGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.tapped(_:)))
        view.addGestureRecognizer(tap)
        let pan = UIPanGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.panned(_:)))
        pan.delegate = context.coordinator
        view.addGestureRecognizer(pan)
        return view
    }

    func updateUIView(_ view: UIView, context: Context) { context.coordinator.parent = self }

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    final class Coordinator: NSObject, UIGestureRecognizerDelegate {
        var parent: ChartTouch
        init(_ parent: ChartTouch) { self.parent = parent }

        @objc func tapped(_ tap: UITapGestureRecognizer) { parent.onTap(tap.location(in: tap.view)) }

        @objc func panned(_ pan: UIPanGestureRecognizer) {
            switch pan.state {
            case .began, .changed: parent.onScrub?(pan.location(in: pan.view))
            case .ended: parent.onScrubEnd?(true)
            case .cancelled, .failed: parent.onScrubEnd?(false)
            default: break
            }
        }

        /// Only a drag that starts more sideways than up or down is the chart's.
        func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool {
            guard let pan = recognizer as? UIPanGestureRecognizer else { return true }
            guard parent.onScrub != nil else { return false }
            let velocity = pan.velocity(in: pan.view)
            return abs(velocity.x) > abs(velocity.y)
        }
    }
}

/// The heat calendar's key: an empty day, then less to more.
struct ReportHeatLegend: View {
    var body: some View {
        HStack(spacing: 3) {
            swatch(0)
            Text("No spending").font(.caption).foregroundStyle(Color.secondary).padding(.leading, 3)
            Spacer(minLength: 8)
            Text("Less").font(.caption).foregroundStyle(Color.secondary).padding(.trailing, 3)
            ForEach(1...5, id: \.self) { swatch($0) }
            Text(String(localized: "reports.legend.more", defaultValue: "More", comment: "End of a scale from less to more spending."))
                .font(.caption).foregroundStyle(Color.secondary).padding(.leading, 3)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Darker days had more spending")
    }

    private func swatch(_ level: Int) -> some View {
        RoundedRectangle(cornerRadius: 2).fill(ReportPalette.heat[level])
            .overlay(RoundedRectangle(cornerRadius: 2).strokeBorder(level == 0 ? Color.primary.opacity(0.12) : .clear))
            .frame(width: 11, height: 11)
    }
}

/// Tiles with areas in proportion to their values, each in its group's colour; labels where they
/// fit. A tap picks a tile (the others fade); a second tap opens it.
struct ReportTreemap: View {
    var items: [ReportTreemapItem]
    var picked: String? = nil
    var onPick: (ReportTreemapItem?) -> Void
    var onOpen: (ReportTreemapItem) -> Void
    var height: CGFloat = 280
    @Environment(\.layoutDirection) private var direction

    /// Tiles are placed by offsets from the left edge, so they're laid out left to right; in Arabic the
    /// largest starts at the right, mirrored by hand, and each tile's text keeps the app's direction.
    var body: some View {
        GeometryReader { geometry in
            let sorted = items.filter { $0.value > 0 }.reportSorted(descending: { $0.value })
            let boxes = ReportMath.squarify(sorted, value: { Double($0.value) }, width: geometry.size.width, height: geometry.size.height)
            ZStack(alignment: .topLeading) {
                // A tap between tiles lets go of the one picked.
                Color.clear.contentShape(Rectangle()).onTapGesture { onPick(nil) }.accessibilityHidden(true)
                ForEach(boxes.indices, id: \.self) { index in tile(boxes[index], width: geometry.size.width) }
            }
        }
        .environment(\.layoutDirection, .leftToRight)
        .frame(height: height)
        .sensoryFeedback(.selection, trigger: picked)
        .onTapAway { if picked != nil { onPick(nil) } }
    }

    private func tile(_ box: ReportTileBox<ReportTreemapItem>, width: CGFloat) -> some View {
        let item = box.item
        let w = max(0, box.w - 2)
        let h = max(0, box.h - 2)
        let x: Double = direction == .rightToLeft ? Double(width) - box.x - box.w : box.x
        let chosen = item.key == picked
        let faded = picked != nil && !chosen
        return Button { if chosen { onOpen(item) } else { onPick(item) } } label: {
            VStack(alignment: .leading, spacing: 2) {
                if w > 44 && h > 22 { Text(item.label).font(.caption.weight(.semibold)).lineLimit(1) }
                if w > 76 && h > 40 { Text(amounts: item.valueText).font(.caption).monospacedDigit().lineLimit(1) }
            }
            .opacity(faded ? 0.5 : 1)
            .padding(.horizontal, 7)
            .padding(.vertical, 5)
            .frame(width: w, height: h, alignment: .topLeading)
            .background(ReportPalette.tile(item.color).opacity(faded ? 0.35 : 1), in: RoundedRectangle(cornerRadius: 4, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 4, style: .continuous).strokeBorder(chosen ? Color.primary : Color.primary.opacity(0.1), lineWidth: chosen ? 2 : 1))
            .clipped()
            .foregroundStyle(Color.primary)
            .environment(\.layoutDirection, direction)
        }
        .buttonStyle(.plain)
        .offset(x: x + 1, y: box.y + 1)
        .accessibilityLabel(item.label)
        .accessibilityValue("\(AmountPrivacy.spoken(item.valueText)), \(AmountPrivacy.spoken(item.detail)), \(AmountPrivacy.spoken(item.more))")
        .accessibilityHint(chosen ? Text("Shows this payee's transactions") : Text("Picks this payee"))
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }
}

/// Small columns, one group a month, scaled to the largest value; negatives hang below the line in
/// red. The highest and latest columns say their figure (with the model's `short`). With `onSelect`,
/// a finger picks a month (tapping or dragging across) and the others fade.
struct ReportMiniBars: View {
    var model: ReportMiniBarsModel
    var selected: Int = -1
    /// Beside a figure: shorter, the figures on its columns left out and only its first and last
    /// months named, as each has little room.
    var small = false
    var onSelect: ((Int) -> Void)? = nil

    /// How tall a small chart is, before the months under it.
    static let smallHeight: CGFloat = 60

    var body: some View {
        // Hidden amounts (AmountPrivacy): every card's columns are amounts, so the chart is concealed
        // whole, labelled or not (Income's two series have no labels, and Swift Charts would still
        // read each month's total aloud); its shape would give the figures away.
        if AmountPrivacy.shared.hidden {
            ConcealedChart(height: Self.smallHeight)
        } else if small {
            VStack(spacing: 2) {
                chart
                ReportChartEnds(first: model.labels.first, last: model.labels.last)
            }
        } else {
            chart
        }
    }

    @ViewBuilder private var chart: some View {
        let ids = model.labels.indices.map(String.init)
        let labelled = small ? [] : ReportMiniBars.labelled(model)
        Chart {
            ForEach(model.series, id: \.label) { (series: ReportMiniSeries) in
                ForEach(Array(series.values.enumerated()), id: \.offset) { pair in
                    bar(series, index: pair.offset, value: pair.element, labelled: labelled)
                }
            }
            RuleMark(y: .value("Zero", 0.0)).foregroundStyle(Color.secondary.opacity(0.6)).lineStyle(StrokeStyle(lineWidth: 1)).accessibilityHidden(true)
            // With nothing to draw yet, room above zero all the same: the line stays at the foot.
            if model.series.allSatisfy({ $0.values.allSatisfy { $0 == 0 } }) {
                RuleMark(y: .value("Zero", 1.0)).foregroundStyle(.clear).accessibilityHidden(true)
            }
        }
        .chartXScale(domain: ids)
        .chartXAxis {
            AxisMarks(values: ids) { value in
                let index = Int(value.as(String.self) ?? "") ?? 0
                AxisValueLabel { Text(model.labels[index]).fontWeight(index == selected ? .bold : .regular).foregroundStyle(index == selected ? Color.primary : Color.secondary) }
            }
        }
        .chartXAxis(small ? .hidden : .automatic)
        .chartYAxis(.hidden)
        .chartLegend(.hidden)
        .chartOverlay { proxy in
            GeometryReader { geometry in
                if let onSelect {
                    // A tap picks a month; dragging across reads each in turn; an up-and-down drag scrolls the page.
                    ChartTouch(onTap: { location in
                        guard let index = ReportAxis.index(at: location, proxy: proxy, geometry: geometry, count: model.labels.count) else { return }
                        onSelect(index == selected ? -1 : index)
                    }, onScrub: { location in
                        guard let index = ReportAxis.index(at: location, proxy: proxy, geometry: geometry, count: model.labels.count) else { return }
                        if index != selected { onSelect(index) }
                    })
                    .accessibilityHidden(true)
                }
            }
        }
        // Months run left to right, as on the reports' other charts.
        .environment(\.layoutDirection, .leftToRight)
        .frame(height: small ? Self.smallHeight : labelled.isEmpty ? 130 : 146)
        .sensoryFeedback(.selection, trigger: selected)
        .accessibilityLabel(spoken)
        // A month at a time: columns side by side would be read by their place and total in cents.
        .accessibilityChildren {
            HStack(spacing: 0) {
                ForEach(model.labels.indices, id: \.self) { index in
                    Rectangle().accessibilityLabel(model.labels[index]).accessibilityValue(ReportMiniBars.spoken(model, index))
                }
            }
        }
    }

    /// A month's figures: "Income $5,200.00, Spending $3,420.00".
    static func spoken(_ model: ReportMiniBarsModel, _ index: Int) -> String {
        model.series.filter { $0.texts.indices.contains(index) }.map { "\($0.label) \($0.texts[index])" }.joined(separator: ", ")
    }

    /// The columns that say their figure: the highest and the latest, for a single series with short figures.
    static func labelled(_ model: ReportMiniBarsModel) -> Set<Int> {
        guard model.series.count == 1, let short = model.short.first, let values = model.series.first?.values, !values.isEmpty else { return [] }
        var out: Set<Int> = [values.count - 1]
        if let highest = values.indices.max(by: { values[$0] < values[$1] }) { out.insert(highest) }
        return out.filter { $0 < short.count && !short[$0].isEmpty }
    }

    /// "Income and Spending by month".
    private var spoken: String {
        let labels = model.series.map(\.label)
        if labels.count == 2 { return String(localized: "\(labels[0]) and \(labels[1]) by month") }
        let joined = AppLanguage.list(labels)
        return String(localized: "\(joined) by month")
    }

    /// One column. Its parts are worked out first: as one expression, Xcode 26 can't type-check it in time.
    private func bar(_ series: ReportMiniSeries, index: Int, value: Int64, labelled: Set<Int>) -> some ChartContent {
        let base: Color = value < 0 ? Color.urNegative : ReportPalette.color(series.color)
        // The month under way is lighter; with a month picked, the others fade.
        let strength: Double = selected >= 0 ? (index == selected ? 1 : 0.35) : (index == model.partial ? ReportPalette.soFar : 1)
        let width: MarkDimension = .ratio(model.series.count > 1 ? 0.8 : 0.55)
        let figure: String = labelled.contains(index) ? (model.short.first?[index] ?? "") : ""
        return BarMark(x: .value("Month", String(index)), y: .value("Amount", Double(value)), width: width)
            .position(by: .value("Series", series.label))
            .foregroundStyle(base.opacity(strength))
            .cornerRadius(3)
            .annotation(position: value < 0 ? .bottom : .top, spacing: 2) {
                if !figure.isEmpty { Text(figure).font(.caption2).monospacedDigit().foregroundStyle(Color.secondary).fixedSize() }
            }
    }
}

/// Twelve months of spending as small columns, the report's own months in colour and the rest
/// grey. A tap on a column goes to that month.
struct ReportMonthStrip: View {
    var model: ReportStripModel
    var onPick: (String) -> Void
    private let height: CGFloat = 44

    var body: some View {
        let top = max(1, model.values.max() ?? 1)
        // Hidden amounts (AmountPrivacy): the columns' heights would compare the months' spending, so
        // they're drawn alike; the strip still picks a month.
        let flat = AmountPrivacy.shared.hidden
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .bottom, spacing: 2) {
                ForEach(model.months.indices, id: \.self) { index in
                    let on = model.selected?.contains(index) ?? false
                    Button { onPick(model.months[index]) } label: {
                        VStack(spacing: 4) {
                            RoundedRectangle(cornerRadius: 3, style: .continuous)
                                .fill(on ? ReportPalette.color(0) : ReportPalette.other.opacity(0.5))
                                .frame(height: flat ? 6 : max(2, height * CGFloat(max(0, model.values[index])) / CGFloat(top)))
                                .frame(maxWidth: 22)
                                .frame(height: height, alignment: .bottom)
                            Text(model.labelled(index) ? model.labels[index] : " ")
                                .font(.caption2).fontWeight(on ? .semibold : .regular)
                                .foregroundStyle(on ? Color.primary : Color.secondary)
                                .lineLimit(1).fixedSize()
                        }
                        .frame(maxWidth: .infinity)
                        .contentShape(Rectangle())
                    }
                    .accessibilityLabel(index < model.texts.count ? model.texts[index] : "")
                    .accessibilityHint("Shows this month")
                    .accessibilityAddTraits(on ? .isSelected : [])
                }
            }
            .buttonStyle(.borderless)
            // Months run left to right, as on the reports' other charts.
            .environment(\.layoutDirection, .leftToRight)
            // Over a single month the comparison's line keeps its height when there's none (the strip's
            // first month), so stepping doesn't move the rows under it.
            if model.note != nil || model.selected.map({ $0.lowerBound == $0.upperBound }) == true {
                Text(amounts: model.note ?? " ").font(.footnote).monospacedDigit().foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
                    .contentTransition(.opacity)
            }
        }
        // A new period moves the columns and the marking to it rather than redrawing them.
        .animation(.smooth(duration: 0.4), value: model)
    }
}

/// One bar split into its parts, each in its own colour: what is owned beside what is owed, on the overview.
struct ReportSegmentBar: View {
    var rows: [ReportSpendRow]
    var height: CGFloat = 24

    var body: some View {
        GeometryReader { geometry in
            let weights = rows.map { max(1, Double($0.weight)) }
            let total = max(1, weights.reduce(0, +))
            let room = max(0, geometry.size.width - CGFloat(max(0, rows.count - 1)) * 2)
            HStack(spacing: 2) {
                ForEach(rows.indices, id: \.self) { index in
                    Rectangle().fill(ReportPalette.color(rows[index].color)).frame(width: room * CGFloat(weights[index] / total))
                }
            }
        }
        .frame(height: height)
        .clipShape(RoundedRectangle(cornerRadius: height < 24 ? 5 : 7, style: .continuous))
        .accessibilityHidden(true)
    }
}

/// The first and last months under a small chart. They run left to right, as its months do.
struct ReportChartEnds: View {
    var first: String?
    var last: String?

    var body: some View {
        HStack(spacing: 4) {
            Text(first ?? "")
            Spacer(minLength: 0)
            Text(last ?? "")
        }
        .font(.caption2)
        .foregroundStyle(Color.secondary)
        .lineLimit(1)
        .environment(\.layoutDirection, .leftToRight)
        .accessibilityHidden(true)
    }
}

/// A report's headline figure.
struct ReportTileCard: View {
    var tile: ReportTile
    @Environment(\.reportFiguresFor) private var figuresFor

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(tile.label).font(.caption).foregroundStyle(Color.secondary).lineLimit(2)
            Text(amounts: tile.value).font(.title3.weight(.semibold)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.7)
                .fixedSize(horizontal: false, vertical: true)
                // A new period's figure rolls in over the last one's.
                .contentTransition(.numericText())
                .foregroundStyle(tile.tone == .negative ? Color.urNegative : tile.tone == .positive ? Color.urPositive : Color.primary)
                // The roll is this figure's own, started by the period or the filters changing
                // under it. The page draws a new period plainly, so that the list's rows are
                // never moved in and out; nothing but the figure moves here.
                .animation(.smooth(duration: 0.45), value: figuresFor)
            if let note = tile.note {
                Text(note).font(.caption).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .padding(.horizontal, 12)
        .padding(.vertical, 12)
        .background(Color.cardBackground, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        .accessibilityElement(children: .combine)
    }
}

/// The headline figures, two to a row (one at the largest text sizes). An odd one out stands
/// across the page rather than beside a gap: the last, or with `lead` the first, over the others.
struct ReportTilesView: View {
    var tiles: [ReportTile]
    var lead = false
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let columns = typeSize.isAccessibilitySize ? 1 : 2
        let rows = ReportTilesView.rows(tiles, columns: columns, lead: lead)
        // Each row is as tall as its taller tile at the width it really has. (A grid sized its
        // rows before a note wrapped, and the figure above a two-line note was squeezed smaller.)
        VStack(spacing: 10) {
            ForEach(rows.indices, id: \.self) { index in
                HStack(alignment: .top, spacing: 10) {
                    ForEach(Array(rows[index].enumerated()), id: \.offset) { _, tile in ReportTileCard(tile: tile) }
                }
                .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    /// The tiles in rows of `columns`; one left over has a row of its own, first with `lead`, and
    /// two or more share the last.
    nonisolated static func rows<Tile>(_ tiles: [Tile], columns: Int, lead: Bool) -> [[Tile]] {
        guard columns > 1, tiles.count % columns == 1 else {
            return stride(from: 0, to: tiles.count, by: max(1, columns)).map { Array(tiles[$0..<min($0 + columns, tiles.count)]) }
        }
        let alone = lead ? 0 : tiles.count - 1
        let rest = tiles.enumerated().filter { $0.offset != alone }.map(\.element)
        let pairs = stride(from: 0, to: rest.count, by: columns).map { Array(rest[$0..<min($0 + columns, rest.count)]) }
        return lead ? [[tiles[alone]]] + pairs : pairs + [[tiles[alone]]]
    }
}

private enum FigureCell { case title, figure, detail }
private struct FigureCellKey: LayoutValueKey { static let defaultValue = FigureCell.detail }

/// A row's title and figure, with its detail under the title: beside the figure while that's one
/// line, else (or when it's `wide`) beneath both, the row's whole width, rather than wrapped into
/// the title's column.
private struct FigureOverDetail: Layout {
    var wide: Bool
    private static let gap: CGFloat = 2, apart: CGFloat = 10

    private struct Arrangement { var size: CGSize; var frames: [CGRect] }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        guard let width = proposal.width, width.isFinite else {
            let line = subviews.filter { $0[FigureCellKey.self] != .detail }.map { $0.sizeThatFits(.unspecified).width }
            return arrange(line.reduce(0, +) + Self.apart, subviews).size
        }
        return arrange(width, subviews).size
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for (view, frame) in zip(subviews, arrange(bounds.width, subviews).frames) {
            view.place(at: CGPoint(x: bounds.minX + frame.minX, y: bounds.minY + frame.minY), proposal: ProposedViewSize(width: frame.width, height: frame.height))
        }
    }

    private func arrange(_ width: CGFloat, _ subviews: Subviews) -> Arrangement {
        let cells = subviews.map { $0[FigureCellKey.self] }
        let figure = cells.firstIndex(of: .figure).map { subviews[$0].sizeThatFits(ProposedViewSize(width: width, height: nil)) } ?? .zero
        let room = max(0, width - figure.width - (figure.width > 0 ? Self.apart : 0))
        let title = cells.firstIndex(of: .title).map { subviews[$0].sizeThatFits(ProposedViewSize(width: room, height: nil)) } ?? .zero
        let details = cells.indices.filter { cells[$0] == .detail }
        let beside = !wide && details.allSatisfy { subviews[$0].sizeThatFits(.unspecified).width <= room }
        let first = beside ? title.height : max(title.height, figure.height)
        var frames = [CGRect](repeating: .zero, count: subviews.count)
        var y = first
        for i in details {
            let wide = beside ? room : width
            let size = subviews[i].sizeThatFits(ProposedViewSize(width: wide, height: nil))
            frames[i] = CGRect(x: 0, y: y + Self.gap, width: wide, height: size.height)
            y += size.height + Self.gap
        }
        let height = max(y, figure.height)
        let shift = (height - y) / 2
        for i in details { frames[i].origin.y += shift }
        if let i = cells.firstIndex(of: .title) { frames[i] = CGRect(x: 0, y: shift + (first - title.height) / 2, width: title.width, height: title.height) }
        if let i = cells.firstIndex(of: .figure) {
            frames[i] = CGRect(x: width - figure.width, y: beside ? (height - figure.height) / 2 : shift + (first - figure.height) / 2, width: figure.width, height: figure.height)
        }
        return Arrangement(size: CGSize(width: width, height: height), frames: frames)
    }
}

/// A row of a report's list: its title over a detail line, and its figure.
struct ReportFigureRowView: View {
    var row: ReportFigureRow
    /// A group's last row: the line that joins its rows to it stops short of the row's foot.
    var last = false
    /// What the figure was made of, drawn under it, and written out while `open`.
    var split: ReportSpendingSplit? = nil
    var open = false

    var body: some View {
        let strong = row.style == .total || row.style == .net || row.style == .group
        // A group's own rows (its categories, a section's accounts) sit in under it, a step smaller
        // and quieter, on a line that joins them to it.
        let child = row.style == .child
        let ink = child ? Color.primary.opacity(0.78) : Color.primary
        if row.style == .note || (row.style == .muted && row.value.isEmpty && row.subtitle == nil) {
            // A sentence under the figures, at its full length.
            Text(row.title).font(.footnote).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
        } else {
            FigureOverDetail(wide: split != nil) {
                Text(row.title).font(child ? .subheadline : .body).fontWeight(strong ? .semibold : .regular)
                    .foregroundStyle(row.style == .muted ? Color.secondary : ink).lineLimit(2)
                    .layoutValue(key: FigureCellKey.self, value: .title)
                if let subtitle = row.subtitle {
                    Text(amounts: ReportFigureRowView.signsKept(subtitle)).font(.footnote).monospacedDigit().foregroundStyle(Color.secondary).lineLimit(3)
                }
                if let split { ReportSplitBar(split: split, open: open) }
                if !row.value.isEmpty {
                    Text(amounts: row.value).font(child ? .subheadline : .body).fontWeight(strong ? .bold : child ? .regular : .medium).monospacedDigit().lineLimit(1)
                        .foregroundStyle(row.tone == .negative ? Color.urNegative : row.tone == .positive ? Color.urPositive : ink)
                        .layoutValue(key: FigureCellKey.self, value: .figure)
                }
            }
            .padding(.leading, child ? 20 : 0)
            .overlay(alignment: .topLeading) {
                if child { ReportGuide(last: last) }
            }
            .accessibilityElement(children: .combine)
        }
    }
}

extension ReportFigureRowView {
    /// A sign stays on the line of the amount after it: "Change -$15,650.00" wraps before the
    /// amount, never between its minus and its currency sign.
    nonisolated static func signsKept(_ text: String) -> String {
        text.replacingOccurrences(of: "-", with: "-\u{2060}").replacingOccurrences(of: "+", with: "+\u{2060}")
    }
}

/// The line down the side of a group's rows, through the space between them; at the group's last
/// row it stops short of the row's foot.
struct ReportGuide: View {
    var last: Bool

    var body: some View {
        GeometryReader { geometry in
            Capsule().fill(Color.urTertiary)
                .frame(width: 2, height: max(0, geometry.size.height + (last ? 14 : 48)))
                .offset(x: 5, y: -24)
        }
        .accessibilityHidden(true)
        .allowsHitTesting(false)
    }
}
