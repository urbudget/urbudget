import SwiftUI

// What a phone's planner is made of (PlanAheadView.swift): the sentence, the year as bars, and a
// month's differences. What to say is the engine's (PlanOutlook); this puts it into words.

/// What a month, or all of them, comes to: a sentence, what's behind it, and what to do about it.
struct PlanSay: Equatable {
    enum Act: Equatable {
        case cover(PlanOutlook.Short)
        case income
    }

    var title: String
    var detail: String
    var act: Act?

    /// `month` nil: every month ahead.
    init(_ plan: Plan, month: String?, currency: String, name: (String) -> String) {
        let look = plan.outlook
        let at = month.flatMap { month in look.months.first { $0.month == month } }
        let verdict = month == nil ? look.verdict : at?.verdict ?? .nothing
        let last = look.months.last?.month ?? plan.current
        let when = Dates.monthName(month ?? look.month ?? last)
        let shorts = look.shorts.filter { month == nil || $0.month == month }
        func say(_ cents: Int64) -> String { Money.trimmed(cents, currency: currency) }
        title = String(localized: "Nothing is planned yet")
        detail = String(localized: "Give your categories targets to see the months ahead.")

        switch verdict {
        case .nothing: break
        case .short:
            guard let short = shorts.first else { break }
            title = month == nil ? String(localized: "\(name(short.category)) runs short in \(when)")
                : String(localized: "\(name(short.category)) is \(say(short.amount)) short")
            let why = short.bill.map { String(localized: "Its \(say($0.amount)) bill is due \(Dates.dayAndMonth($0.date) ?? $0.date).") }
                ?? String(localized: "In \(Dates.monthLabel(short.month)), Available would be \(say(short.amount)) short.")
            let fix = short.perMonth > 0 ? String(localized: "\(say(short.perMonth)) more a month covers it.") : String(localized: "Raise its target before then to cover it.")
            let more = shorts.count - 1
            detail = [why, fix, more > 0 ? String(localized: "\(more) more run short too.", locale: .app) : nil].compactMap { $0 }.joined(separator: " ")
            act = short.perMonth > 0 ? .cover(short) : nil
        case .runsOut where month == nil:
            title = String(localized: "Money runs out in \(when)")
            detail = String(localized: "By then, more is planned than you have and expect to earn.")
        case .runsOut, .over, .covered:
            let left = at?.left ?? 0
            if month == nil {
                title = String(localized: "You're covered through \(when)")
                detail = String(localized: "Your targets cover every bill ahead.")
            } else {
                title = left < 0 ? String(localized: "\(when) goes over by \(say(-left))") : String(localized: "\(when) leaves \(say(left))")
                detail = verdict == .runsOut ? String(localized: "There isn't enough left from earlier months.")
                    : verdict == .over ? String(localized: "Money left from earlier months covers it.") : Self.differs(at, currency, name)
            }
        case .noIncome:
            if month == nil {
                title = String(localized: "What do you expect to earn?")
                detail = String(localized: "Add your income to see what each month leaves.")
                act = .income
            } else {
                title = String(localized: "\(when) asks for \(say(at?.planned ?? 0))")
                detail = Self.differs(at, currency, name)
            }
        }
    }

    /// The first two things that differ in a month, those that begin in it before those that go on: "Rent $3,300, Income +$1,000".
    private static func differs(_ month: PlanOutlook.Month?, _ currency: String, _ name: (String) -> String) -> String {
        let all = month?.notes ?? []
        let notes = (all.filter { !$0.told } + all.filter(\.told)).prefix(2)
        return notes.isEmpty ? String(localized: "Nothing out of the ordinary.")
            : AppLanguage.list(notes.map { "\($0.named(name)) \($0.value(currency, trimmed: true))" })
    }
}

extension PlanOutlook.Note {
    func named(_ name: (String) -> String) -> String { category.map(name) ?? String(localized: "Income") }

    /// What it comes to that month: "$430.00 short", "+$300.00", "Snoozed".
    func value(_ currency: String, trimmed: Bool = false) -> String {
        let plain = trimmed ? Money.trimmed(amount, currency: currency) : money(amount, currency)
        return switch kind {
        case .short: String(localized: "\(plain) short")
        case .snoozed: String(localized: "Snoozed")
        case .onward, .due: plain
        case .once, .done: Money.plus(amount, currency: currency, trimmed: trimmed)
        }
    }

    /// The rest of it, under its name. `row`: in a month's own list, which shows the month's figure
    /// at the end, so what differs goes here with it.
    func detail(_ month: String, currency: String, row: Bool) -> String? {
        let span = through.map { Plan.span(month, $0) }
        let day = date.map { String(localized: "Due \(Dates.dayAndMonth($0) ?? $0)") }
        let parts: [String?] = switch kind {
        case .short: [row ? value(currency) : nil]
        case .snoozed: [row ? value(currency) : nil, span]
        case .onward: [row ? was.map { Money.plus(amount - $0, currency: currency) } : nil, String(localized: "From \(Dates.shortMonthLabel(month)) on")]
        case .due: [row ? value(currency) : nil, day, payee.isEmpty ? nil : payee]
        case .once: [row ? value(currency) : nil, span]
        case .done: [String(localized: "Nothing more to set aside")]
        }
        let said = parts.compactMap { $0 }
        return said.isEmpty ? nil : said.joined(separator: " · ")
    }

    var color: Color {
        switch kind {
        case .short: .urNegative
        case .snoozed: .urSnooze
        default: category == nil && (kind == .once ? amount : amount - (was ?? 0)) > 0 ? .urPositive : .primary
        }
    }
}

// MARK: - The bars

/// A month in a row of bars.
struct PlanBar: Equatable, Identifiable {
    /// Its month.
    var id: String
    var value: Int64
    var color: Color
    /// Its figure over it, where there's room for one.
    var label: String?
    /// A category runs short.
    var warns = false
    var asleep = false
    /// For VoiceOver, after the month.
    var words: String

    /// What's over it: whole units while they're short enough to stand over a narrow bar ("4,050"), else "22K".
    static func label(_ cents: Int64, _ currency: String) -> String {
        abs(cents) < 9_999_50 ? Money.units(cents, currency: currency) : ReportMath.compactMoney(Double(cents))
    }
}

/// Twelve months as bars from one line, below it where a month goes under. A tap picks a month, and
/// a finger slid along reads each in turn; an up-and-down drag is left to the page. In a head that folds
/// they get shorter with it, and lose their figures.
struct PlanBars: View {
    var bars: [PlanBar]
    /// The months picked.
    var lit: ClosedRange<Int>?
    /// The others step back while one is picked.
    var fades = false
    var height: CGFloat = PlanBars.usual
    /// `from` is where the finger came down; `done` once it's let go.
    var pick: (_ from: Int, _ to: Int, _ done: Bool) -> Void

    static let usual: CGFloat = 118

    @Environment(\.layoutDirection) private var direction
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    /// The figures' and the months' size where they have the room.
    @ScaledMetric(relativeTo: .caption2) private var size: CGFloat = 11
    @State private var width: CGFloat = 0
    /// Where the sliding finger came down, and the month it's over.
    @State private var slide: (from: Int, to: Int)?
    /// The bars grow from the line the first time they show.
    @State private var grown = false

    var body: some View {
        let column = bars.isEmpty ? 0 : width / CGFloat(bars.count)
        // Every figure, and every month, as large as the longest of them fits.
        let figure = fitted(bars.compactMap(\.label), column * 0.97)
        let names = names(column * 0.92), month = fitted(names, column * 0.92)
        let marks = bars.contains { $0.warns || $0.asleep }
        VStack(spacing: 2) {
            PlanBarColumns(bars: bars, lit: lit, fades: fades, height: height, column: column, figure: figure, grown: grown)
            HStack(spacing: 0) {
                ForEach(Array(bars.enumerated()), id: \.element.id) { index, bar in
                    let on = lit?.contains(index) == true
                    VStack(spacing: 1) {
                        Text(names.indices.contains(index) ? names[index] : "").font(.system(size: month, weight: on ? .bold : .medium)).foregroundStyle(on ? Color.urAccent : Color.secondary).fixedSize()
                        if marks {
                            Image(systemName: bar.warns ? "exclamationmark.circle.fill" : "moon.zzz.fill").font(.system(size: 10, weight: .bold))
                                .foregroundStyle(bar.warns ? Color.urNegative : Color.urSnooze).opacity(bar.warns || bar.asleep ? 1 : 0)
                        }
                    }
                    .frame(width: column)
                }
            }
        }
        .background(alignment: .topLeading) {
            // One light slides from month to month.
            RoundedRectangle(cornerRadius: 9, style: .continuous).fill(Color.urAccent.opacity(0.13))
                .frame(width: max(0, column * CGFloat(lit?.count ?? 1)))
                .offset(x: column * CGFloat(lit?.lowerBound ?? 0) * (direction == .rightToLeft ? -1 : 1))
                .opacity(lit == nil ? 0 : 1)
        }
        // The columns are as wide as measured: with no least width they still follow a window that narrows.
        .frame(minWidth: 0, maxWidth: .infinity, alignment: .leading)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        .animation(reduceMotion ? nil : .snappy(duration: 0.38), value: bars)
        .animation(reduceMotion ? nil : .snappy(duration: 0.38), value: grown)
        .animation(reduceMotion ? nil : .snappy(duration: 0.22), value: lit)
        .accessibilityHidden(true)
        .overlay {
            ChartTouch(onTap: { let i = index($0); pick(i, i, true) },
                       onScrub: { let i = index($0); let from = slide?.from ?? i; slide = (from, i); pick(from, i, false) },
                       onScrubEnd: { _ in if let slide { pick(slide.from, slide.to, true) }; slide = nil })
                .accessibilityHidden(true)
        }
        .overlay {
            // A button a month for VoiceOver, Voice Control and a keyboard.
            HStack(spacing: 0) {
                ForEach(Array(bars.enumerated()), id: \.element.id) { index, bar in
                    Color.clear.accessibilityElement()
                        .accessibilityLabel(Dates.monthLabel(bar.id)).accessibilityValue(bar.words)
                        .accessibilityAddTraits(lit?.contains(index) == true ? [.isButton, .isSelected] : .isButton)
                        .accessibilityAction { pick(index, index, true) }
                }
            }
            .allowsHitTesting(false)
        }
        .sensoryFeedback(.selection, trigger: lit)
        // After the months have their places, so they don't slide out to them.
        .onChange(of: width > 0) { _, _ in grown = true }
    }

    /// Under the bars: the months' short names, or their numbers where a language's are too long to read that small.
    private func names(_ column: CGFloat) -> [String] {
        let short = bars.map { Dates.shortMonthName($0.id) }
        guard column > 0, fitted(short, column) < min(size, 8.5) else { return short }
        return bars.map { Int($0.id.suffix(2)).map { $0.formatted(.number.locale(.app)) } ?? "" }
    }

    /// The size at which the longest of them is as wide as a column.
    private func fitted(_ texts: [String], _ column: CGFloat) -> CGFloat {
        let font = UIFont.systemFont(ofSize: size, weight: .semibold)
        let widest = texts.map { ($0 as NSString).size(withAttributes: [.font: font]).width }.max() ?? 0
        return widest > column && column > 0 ? size * column / widest : size
    }

    private func index(_ point: CGPoint) -> Int {
        let x = direction == .rightToLeft ? width - point.x : point.x
        return min(max(0, Int(x / max(1, width / CGFloat(max(1, bars.count))))), max(0, bars.count - 1))
    }
}

/// The bars themselves, with their figures: all of it that's drawn anew as the head they're in folds.
private struct PlanBarColumns: View {
    @Environment(\.foldingHead) private var folding
    var bars: [PlanBar]
    var lit: ClosedRange<Int>?
    var fades: Bool
    var height: CGFloat
    /// How wide one is, and how large the figures over them are.
    var column: CGFloat
    var figure: CGFloat
    var grown: Bool

    var body: some View {
        let hidden = AmountPrivacy.shared.hidden
        // Hidden, a bar says how its month stands by its colour alone: all are as tall.
        let values = bars.map { hidden ? 1 : Double($0.value) }
        let top = max(values.max() ?? 0, 0), bottom = min(values.min() ?? 0, 0), span = max(1, top - bottom)
        let folded = folding?.amount ?? 0
        let height = height - (height - FoldingHead.bars) * folded
        let line = figure * 1.35, room = (line + 3) * (1 - folded)
        let under = bottom < 0 ? room : 0
        let unit = (height - room - under) / span
        // With nothing in any month they stand at the foot, not under the figures' room at the top.
        let zero = top == bottom ? height : room + top * unit
        HStack(alignment: .top, spacing: 0) {
            ForEach(Array(bars.enumerated()), id: \.element.id) { index, bar in
                let size = grown ? max(4 - folded, abs(values[index]) * unit) : 0, below = values[index] < 0
                let on = lit?.contains(index) == true
                ZStack(alignment: .top) {
                    UnevenRoundedRectangle(cornerRadii: below ? .init(bottomLeading: 5, bottomTrailing: 5) : .init(topLeading: 5, topTrailing: 5), style: .continuous)
                        .fill(bar.color)
                        .frame(width: max(4, column * 0.62), height: size)
                        .offset(y: below ? zero : zero - size)
                    if !hidden, on || shows(index), let label = bar.label {
                        Text(label).font(.system(size: figure, weight: on ? .bold : .medium)).monospacedDigit().foregroundStyle(on ? Color.primary : Color.secondary)
                            // It moves with its bar; twelve that rolled as well would be drawn anew at every frame.
                            .contentTransition(.identity).fixedSize().frame(height: line)
                            .offset(y: below ? zero + size + 2 : zero - size - line - 2)
                            .opacity(max(0, 1 - folded * 2.4))
                            .transition(.opacity)
                    }
                }
                .frame(width: column, height: height, alignment: .top)
                .opacity(fades && lit != nil && !on ? 0.42 : 1)
            }
        }
        .overlay(alignment: .top) { if bottom < 0 { Hairline().offset(y: zero) } }
        .onChange(of: self.height, initial: true) { _, height in folding?.measured(.bars, height) }
    }

    /// A figure shows where it isn't the one before it again.
    private func shows(_ index: Int) -> Bool { index == 0 || bars[index].label != bars[index - 1].label }
}

// MARK: - Rows

/// A row that lights up for a moment when what it shows changes, so what a change did is seen.
struct LitWhenChanged<Value: Equatable>: ViewModifier {
    var value: Value
    var on: Bool
    @State private var lit = false
    @State private var fade: Task<Void, Never>?

    func body(content: Content) -> some View {
        content
            .listRowBackground(Color.cardBackground.overlay(Color.urAccent.opacity(on ? 0.14 : lit ? 0.18 : 0)).animation(.easeOut(duration: lit ? 0.15 : 0.7), value: lit)
                .animation(.easeOut(duration: 0.2), value: on))
            .onChange(of: value) { _, _ in
                lit = true
                fade?.cancel()
                fade = Task { try? await Task.sleep(for: .milliseconds(650)); if !Task.isCancelled { lit = false } }
            }
    }
}

/// A thing that's different, in the year's list: its month (on the month's first), its name and what it is.
struct PlanNoteRow: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dynamicTypeSize) private var typeSize
    var note: PlanOutlook.Note
    var month: String
    var first: Bool
    var name: String

    var body: some View {
        let currency = store.currency
        let value = HStack(spacing: 4) {
            if note.kind == .snoozed { Image(systemName: "moon.zzz.fill").font(.footnote).accessibilityHidden(true) }
            Text(amounts: note.value(currency)).monospacedDigit()
        }
        .font(.subheadline.weight(.semibold)).foregroundStyle(note.color)
        let words = VStack(alignment: .leading, spacing: 1) {
            Text(name).font(.subheadline.weight(.medium)).foregroundStyle(Color.primary)
            if let detail = note.detail(month, currency: currency, row: false) { Text(amounts: detail).font(.footnote).foregroundStyle(Color.secondary) }
        }
        Group {
            if typeSize.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 4) { if first { mark }; words; value }.frame(maxWidth: .infinity, alignment: .leading)
            } else {
                HStack(spacing: 10) {
                    mark.frame(width: 42, alignment: .leading).opacity(first ? 1 : 0)
                    words.lineLimit(2)
                    Spacer(minLength: 8)
                    value.lineLimit(1).layoutPriority(1)
                }
            }
        }
        .contentShape(Rectangle())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(Dates.monthLabel(month)), \(name)")
        .accessibilityValue(AmountPrivacy.spoken([note.value(currency), note.detail(month, currency: currency, row: false)].compactMap { $0 }.joined(separator: ", ")))
    }

    private var mark: some View { Text(Dates.shortMonthName(month)).font(.subheadline.weight(.semibold)).foregroundStyle(Color.urAccent).lineLimit(1).minimumScaleFactor(0.7) }
}

/// A few figures side by side, each a name over an amount; one that can be changed is a button.
struct PlanFigures: View {
    struct Figure: Identifiable {
        var id: String { label }
        var label: String
        var value: String
        var color: Color = .primary
        var change: (() -> Void)?
    }

    @Environment(\.dynamicTypeSize) private var typeSize
    var figures: [Figure]

    var body: some View {
        let layout = typeSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 12)) : AnyLayout(HStackLayout(alignment: .top, spacing: 10))
        layout {
            ForEach(figures) { figure in
                if let change = figure.change {
                    Button(action: change) { words(figure) }.buttonStyle(.borderless)
                } else {
                    words(figure)
                }
            }
        }
        .padding(.vertical, 4)
    }

    private func words(_ figure: Figure) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 4) {
                Text(figure.label).lineLimit(1).minimumScaleFactor(0.7)
                if figure.change != nil { Image(systemName: "pencil").imageScale(.small).accessibilityHidden(true) }
            }
            .font(.footnote.weight(figure.change == nil ? .regular : .semibold)).foregroundStyle(figure.change == nil ? Color.secondary : Color.urAccent)
            Text(amounts: figure.value).font(.title3.weight(.semibold)).monospacedDigit().foregroundStyle(figure.color)
                .lineLimit(1).minimumScaleFactor(0.55).contentTransition(.numericText())
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}

/// The accounts' balance through a month as a line, its lowest day marked. It draws itself in.
struct PlanBalanceLine: View {
    var days: PlanDays
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.layoutDirection) private var direction
    @State private var drawn = false

    var body: some View {
        let points = days.days.compactMap { day in day.balance.map { (day, Double($0)) } }
        // Down to nothing, unless it stays so far from it that the line would lie flat along the top.
        let most = points.map(\.1).max() ?? 0, fewest = points.map(\.1).min() ?? 0
        let high = max(most, 0), low = fewest > high / 2 ? fewest : min(fewest, 0)
        let least = points.firstIndex { $0.0.lowest } ?? points.indices.min { points[$0].1 < points[$1].1 }
        GeometryReader { box in
            let at: (Int) -> CGPoint = { i in
                let x = box.size.width * CGFloat(i) / CGFloat(max(1, points.count - 1))
                return CGPoint(x: direction == .rightToLeft ? box.size.width - x : x, y: 5 + (box.size.height - 10) * (high - points[i].1) / max(1, high - low))
            }
            let line = Path { path in for i in points.indices { i == 0 ? path.move(to: at(i)) : path.addLine(to: at(i)) } }
            if low < 0 {
                let y = 5 + (box.size.height - 10) * high / max(1, high - low)
                Path { $0.move(to: CGPoint(x: 0, y: y)); $0.addLine(to: CGPoint(x: box.size.width, y: y)) }.stroke(Color.urHairline, lineWidth: 1)
            }
            line.trim(from: 0, to: drawn ? 1 : 0).stroke(Color.urAccent, style: StrokeStyle(lineWidth: 2.5, lineCap: .round, lineJoin: .round))
            if let least {
                Circle().fill(points[least].1 < 0 ? Color.urNegative : Color.urWarning).frame(width: 9, height: 9)
                    .overlay(Circle().strokeBorder(Color.cardBackground, lineWidth: 1.5)).position(at(least)).opacity(drawn ? 1 : 0)
            }
        }
        // Paths are laid out left to right; the points above are mirrored themselves.
        .environment(\.layoutDirection, .leftToRight)
        .frame(height: 84)
        .animation(reduceMotion ? nil : .easeOut(duration: 0.7), value: drawn)
        .onAppear { drawn = true }
        .accessibilityHidden(true)
    }
}
