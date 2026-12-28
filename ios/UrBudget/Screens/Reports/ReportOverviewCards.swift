import SwiftUI

/// The Overview's cards: one under another, or two across where the page has the width. Each is
/// small enough that a phone shows about four at a time.
struct ReportOverviewCards: View {
    var cards: [ReportOverviewCard]
    /// Two across: cards of their own in the page's rows, where one across is a section each.
    var paired: Bool
    /// Opens a report, by its id, at the view it was last on.
    var open: (String) -> Void

    /// Room enough for two cards, each as wide as a small phone's.
    static func pairs(_ width: CGFloat, accessibility: Bool) -> Bool { width >= 640 && !accessibility }

    var body: some View {
        if paired {
            Section {
                ForEach(Array(stride(from: 0, to: cards.count, by: 2)), id: \.self) { start in
                    HStack(alignment: .top, spacing: 14) {
                        ForEach(cards[start..<min(start + 2, cards.count)]) { card in
                            ReportOverviewCardView(card: card, first: card.id == cards.first?.id) { open(card.id) }
                                .padding(16)
                                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
                                .background(Color.cardBackground, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
                        }
                        // A last card on its own keeps to its column.
                        if start + 1 == cards.count { Color.clear.frame(maxWidth: .infinity, maxHeight: 0) }
                    }
                    // The two of a row end together.
                    .fixedSize(horizontal: false, vertical: true)
                    .listRowInsets(EdgeInsets(top: 0, leading: 0, bottom: 14, trailing: 0))
                    .listRowBackground(Color.clear)
                    .listRowSeparator(.hidden)
                }
            }
        } else {
            ForEach(cards) { card in
                Section { ReportOverviewCardView(card: card, first: card.id == cards.first?.id) { open(card.id) } }
            }
        }
    }
}

/// A report on the Overview: its name and question, which open it, then its figure and note with
/// a small chart beside them (under them at the accessibility text sizes). A month picked on the
/// chart takes the figure's place.
private struct ReportOverviewCardView: View {
    var card: ReportOverviewCard
    /// The first card's heading is the tour's "choose a report".
    var first: Bool
    var open: () -> Void
    /// The month, or the day, under a finger on the small chart, by its place.
    @State private var picked: Int?
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let stacked = typeSize.isAccessibilitySize
        VStack(alignment: .leading, spacing: stacked ? 12 : 8) {
            heading
            if stacked {
                VStack(alignment: .leading, spacing: 4) { headline }
                chart(small: false)
            } else {
                HStack(alignment: .top, spacing: 14) {
                    VStack(alignment: .leading, spacing: 2) { headline }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    chart(small: true).frame(maxWidth: 220)
                }
            }
        }
        // New figures start with nothing picked.
        .onChange(of: card) { picked = nil }
    }

    private var heading: some View {
        let report = ReportTopic.find(card.id)
        return Button(action: open) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                VStack(alignment: .leading, spacing: 1) {
                    Label(report.label, systemImage: report.icon).font(.headline).foregroundStyle(Color.urAccent)
                    Text(report.question).font(.footnote).foregroundStyle(Color.secondary).multilineTextAlignment(.leading)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.urTertiary).accessibilityHidden(true)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.borderless)
        .guideTarget(first ? GuideStop(page: "reports", id: "pick") : nil)
        .accessibilityHint("Opens the full report")
    }

    // MARK: The figure

    /// The card's figure and its note, or what the month or day picked came to.
    @ViewBuilder private var headline: some View {
        if let at = picked, let bars = card.bars, bars.labels.indices.contains(at) {
            if bars.series.count > 1 {
                pickedMonth(bars, at)
            } else if let series = bars.series.first, series.values.indices.contains(at), series.texts.indices.contains(at) {
                figure(series.texts[at], negative: series.values[at] < 0)
                caption(bars.titles, at)
            }
        } else if let at = picked, let line = card.line, line.readouts.indices.contains(at), let read = line.readouts[at].first {
            figure(read.value, negative: (line.series.first?.values[at] ?? 0) < 0)
            caption(line.titles, at)
        } else {
            figure(card.figure, negative: card.negative)
            if let note = card.note {
                Text(amounts: Money.unbroken(note)).font(.footnote)
                    .foregroundStyle(card.noteTone == .none ? Color.secondary : HoldingsPage.color(card.noteTone))
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func figure(_ text: String, negative: Bool) -> some View {
        Text(amounts: text).font(.title2.weight(.heavy)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.5)
            .foregroundStyle(negative ? Color.urNegative : Color.primary)
    }

    private func caption(_ titles: [String], _ index: Int) -> some View {
        Text(titles.indices.contains(index) ? titles[index] : "").font(.footnote).foregroundStyle(Color.secondary)
    }

    /// A month picked on a small chart of two series: its name, then each series' figure.
    @ViewBuilder private func pickedMonth(_ bars: ReportMiniBarsModel, _ index: Int) -> some View {
        caption(bars.titles, index)
        ForEach(bars.series, id: \.label) { series in
            let text = series.texts.indices.contains(index) ? series.texts[index] : ""
            HStack(spacing: 6) {
                ReportLegendKey(color: ReportPalette.color(series.color))
                Text(text).font(.headline).monospacedDigit().lineLimit(1).minimumScaleFactor(0.6)
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(series.label)
            .accessibilityValue(AmountPrivacy.spoken(text))
        }
    }

    // MARK: The chart

    /// Columns by month, one bar split into its parts, or a line ahead.
    @ViewBuilder private func chart(small: Bool) -> some View {
        VStack(alignment: .leading, spacing: small ? 6 : 8) {
            if let bars = card.bars {
                ReportMiniBars(model: bars, selected: picked ?? -1, small: small) { picked = $0 < 0 ? nil : $0 }
                    .onTapAway { if picked != nil { picked = nil } }
                // No key to a chart concealed while amounts are hidden, as on Android.
                if bars.series.count > 1 && !AmountPrivacy.shared.hidden {
                    ReportLegendView(items: bars.series.map { ReportLegendItem(label: $0.label, color: $0.color) })
                }
            } else if let parts = card.parts {
                ReportSegmentBar(rows: parts, height: small ? 16 : 24)
                    // Level with the figure beside it.
                    .padding(.top, small ? 6 : 0)
                // What each comes to is in the figure and its note beside it.
                ReportLegendView(items: parts.map { ReportLegendItem(label: small ? $0.label : "\($0.label) \($0.valueText)", color: $0.color) })
            } else if let line = card.line {
                if small {
                    ReportLinesChart(model: line, height: ReportMiniBars.smallHeight, readout: false, pin: day(line), small: true)
                        .onTapAway { if picked != nil { picked = nil } }
                } else {
                    ReportLinesChart(model: line, height: 130, readout: false)
                }
            }
        }
    }

    /// The day picked on the small line, by its key.
    private func day(_ line: ReportLinesModel) -> Binding<String?> {
        Binding { picked.flatMap { line.keys.indices.contains($0) ? line.keys[$0] : nil } } set: { key in
            picked = key.flatMap { line.keys.firstIndex(of: $0) }
        }
    }
}
