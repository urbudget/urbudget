import SwiftUI

/// Available as a solid pill: green, amber, red or grey.
struct AvailablePill: View {
    var text: String
    var status: String
    /// The figure's size: 14 in the budget's column, where SF's digits run wider than Android's.
    var size: CGFloat = 15
    var indicator: String? = nil
    var progress: Int? = nil
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    @ViewBuilder private var mark: some View {
        switch indicator ?? (status == "credit" ? "credit" : "none") {
        case "progress":
            ZStack {
                Circle().strokeBorder(lineWidth: 1.4)
                Circle().trim(from: 0, to: CGFloat(progress ?? 0) / 100)
                    .stroke(style: StrokeStyle(lineWidth: 4.4, lineCap: .butt))
                    .frame(width: 4.4, height: 4.4)
                    .rotationEffect(.degrees(-90))
                    // More saved moves the mark round; first drawn, it is simply there.
                    .animation(reduceMotion ? nil : .smooth(duration: 0.25), value: progress)
            }.frame(width: 14, height: 14)
        case "met": Image(systemName: "checkmark.circle")
        case "scheduled": Image(systemName: "calendar")
        case "snoozed": Image(systemName: "moon.zzz.fill")
        case "cash": Image(systemName: "exclamationmark.circle")
        case "payment": Image(systemName: "creditcard")
        case "credit":
            HStack(spacing: 1) {
                Image(systemName: "creditcard")
                Image(systemName: "exclamationmark")
            }.font(.system(size: 9, weight: .bold))
        default: EmptyView()
        }
    }

    var body: some View {
        let colors = StatusColors(status)
        HStack(spacing: 4) {
            mark.font(.system(size: 13, weight: .semibold)).accessibilityHidden(true)
            Text(amounts: text).font(.sized(size, weight: .bold)).monospacedDigit().lineLimit(1)
        }
        .foregroundStyle(colors.content)
        .padding(.horizontal, 10)
        .frame(minHeight: 30)
        .background(colors.fill, in: Capsule())
        .fixedSize()
    }
}

/// A target's thin bar: amber while short, a lighter green once funded, red when overspent.
struct TargetBar: View {
    var progress: Int
    var status: String
    var optionalBalance = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var fill: Color {
        if status == "negative" { return .urNegative }
        if optionalBalance && (status == "positive" || status == "zero") { return .secondary }
        if status == "positive" || status == "zero" { return .urPositive.opacity(0.55) }
        return .urWarning
    }

    var body: some View {
        Capsule().fill(Color.primary.opacity(0.08))
            .frame(height: 4)
            .overlay(alignment: .leading) {
                // From the leading edge, as a system progress bar fills: from the right in Arabic.
                GeometryReader { proxy in
                    Capsule().fill(fill).frame(width: proxy.size.width * CGFloat(min(100, max(0, progress))) / 100)
                        .animation(reduceMotion ? nil : .smooth(duration: 0.25), value: progress)
                }
            }
            .accessibilityLabel("Target \(progress)% funded")
    }
}

/// Uncleared is a dashed ring, cleared a green disc with a tick, reconciled a lock.
struct ClearedMark: View {
    var status: String

    var body: some View {
        Group {
            switch status {
            case "cleared":
                Image(systemName: "checkmark.circle.fill").font(.system(size: 21)).foregroundStyle(Color.urPositive)
                    .accessibilityLabel("Cleared")
            case "reconciled":
                Image(systemName: "lock.circle.fill").font(.system(size: 21)).foregroundStyle(Color.urPositive.opacity(0.75))
                    .accessibilityLabel("Reconciled")
            default:
                Circle().strokeBorder(Color.secondary, style: StrokeStyle(lineWidth: 1.4, dash: [2.6, 2.6]))
                    .frame(width: 19, height: 19)
                    .accessibilityLabel("Uncleared")
            }
        }
        .frame(width: 28, height: 28)
    }
}

struct FlagDot: View {
    var color: String
    var size: CGFloat = 10
    var body: some View { Circle().fill(Color.flag(color)).frame(width: size, height: size) }
}

/// A category under a transaction: a grey chip, yellow while it still needs a category, green
/// for money that came back (a reimbursement).
struct TagChip: View {
    var text: String
    var attention = false
    var positive = false

    var body: some View {
        Text(amounts: text)
            .font(.subheadline.weight(.semibold))
            .lineLimit(1)
            .foregroundStyle(attention ? Color.urOnAttention : positive ? Color.urPositive : .primary)
            .padding(.horizontal, 8)
            .frame(minHeight: 24)
            .background(attention ? Color.urAttention : positive ? Color.urPositive.opacity(0.14) : Color.urZero,
                        in: RoundedRectangle(cornerRadius: 7, style: .continuous))
    }
}

/// A notice: amber for attention, red for a problem, blue for information, green for good news.
struct Notice: View {
    var text: String
    var tone = "attention"
    var icon = "info.circle.fill"
    var action: String?
    /// A second, quieter action before the main one.
    var secondary: Secondary?
    var onAction: (() -> Void)?
    @Environment(\.dynamicTypeSize) private var typeSize

    struct Secondary {
        var label: String
        var symbol: String?
        var action: () -> Void
    }

    private var ink: Color {
        switch tone {
        case "negative": return .urNegative
        case "positive": return .urPositive
        case "info": return .urAccent
        default: return .urWarning
        }
    }

    /// The longest action, in characters, that sits beside the text ("Review", "Set up"); a longer
    /// one goes under it, as on Android, so the words keep the card's width.
    private static let besideLength = 16

    var body: some View {
        // What it says and its main action on one line; a long action, any action at accessibility
        // sizes, and a second action, have lines under them, so the words keep their room.
        let below = (action?.count ?? 0) > Self.besideLength || typeSize.isAccessibilitySize
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: below ? .top : .center, spacing: 10) {
                Image(systemName: icon).foregroundStyle(ink).font(.body.weight(.semibold))
                Text(amounts: text).font(.subheadline.weight(secondary == nil ? .regular : .semibold)).foregroundStyle(Color.primary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                if !below, let action, let onAction {
                    Button(action, action: onAction).font(.subheadline.weight(.bold)).foregroundStyle(ink).buttonStyle(.borderless)
                }
            }
            if below, let action, let onAction {
                Button(action, action: onAction).font(.subheadline.weight(.bold)).foregroundStyle(ink).buttonStyle(.borderless)
                    .padding(.leading, 30)
            }
            if let secondary {
                Button(action: secondary.action) {
                    HStack(spacing: 6) {
                        if let symbol = secondary.symbol { Image(systemName: symbol) }
                        Text(secondary.label)
                    }
                    .font(.subheadline.weight(.semibold)).foregroundStyle(Color.urAccent)
                }
                .buttonStyle(.borderless)
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .background(ink.opacity(0.12), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
    }
}

struct FormErrorView: View {
    var message: String?
    var body: some View {
        if let message {
            Label(message, systemImage: "exclamationmark.circle.fill")
                .font(.footnote)
                .foregroundStyle(Color.urNegative)
        }
    }
}

/// A label over a figure, for summary strips.
struct Figure: View {
    var label: String
    var value: String
    var color: Color = .primary
    var alignment: HorizontalAlignment = .leading

    var body: some View {
        VStack(alignment: alignment, spacing: 2) {
            Text(label).font(.footnote).foregroundStyle(Color.secondary)
            Text(amounts: value).figure(17, weight: .semibold).foregroundStyle(color).lineLimit(1).minimumScaleFactor(0.7)
        }
    }
}

/// A row of a form or detail list: a title with a value at the end.
struct ValueRow: View {
    var title: String
    var value: String
    var subtitle: String?
    var color: Color = .primary
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let names = VStack(alignment: .leading, spacing: 2) {
            Text(title)
            if let subtitle { Text(amounts: subtitle).font(.footnote).foregroundStyle(Color.secondary) }
        }
        // At accessibility sizes the figure goes under the title, as the budget rows stack, so the
        // title keeps the row's width and isn't broken mid-word ("Fr/o/m Ju/ly").
        if typeSize.isAccessibilitySize {
            VStack(alignment: .leading, spacing: 4) {
                names
                if !value.isEmpty {
                    HStack {
                        Spacer(minLength: 0)
                        Text(amounts: value).monospacedDigit().foregroundStyle(color)
                            .multilineTextAlignment(.trailing).fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
        } else {
            HStack {
                names
                Spacer(minLength: 12)
                // A figure is never broken over two lines; its title gives way.
                Text(amounts: value).monospacedDigit().foregroundStyle(color).lineLimit(1).layoutPriority(1)
            }
        }
    }
}

/// An empty list's message, with what to do next.
struct EmptyState: View {
    var title: String
    var detail: String
    var symbol = "dollarsign.circle"
    var action: String?
    var onAction: (() -> Void)?

    var body: some View {
        ContentUnavailableView {
            Label(title, systemImage: symbol)
        } description: {
            Text(detail)
        } actions: {
            if let action, let onAction { Button(action, action: onAction).buttonStyle(.borderedProminent) }
        }
    }
}

/// A form's text field for money, in the budget's format: its label at the start and the amount at
/// the end, as Settings lays out a value, so the label stays when the field has an amount in it.
/// `labeled: false` is the bare field, for a split line's amount.
struct AmountField: View {
    var title: String
    @Binding var text: String
    var labeled = true
    /// What the empty field shows: "0.00" in the budget's format unless given.
    var prompt: String? = nil

    var body: some View {
        if labeled {
            // A row of its own rather than LabeledContent, whose row keeps one line's height: a long
            // label ("Expected monthly income (USD)") wraps on a small phone and the row grows, never "…".
            HStack(spacing: 12) {
                Text(title)
                    .fixedSize(horizontal: false, vertical: true)
                    .layoutPriority(1)
                    .accessibilityHidden(true)
                Spacer(minLength: 0)
                // Room for the amount, at least a few digits' worth; the label keeps the rest of the row.
                // Hidden amounts (AmountPrivacy): a figure it opens with shows as the mask until tapped.
                TextField(title, text: $text, prompt: Self.hint(prompt ?? Money.editable(0)))
                    // A field with a hint of its own is read as the hint alone.
                    .accessibilityLabel(Text(verbatim: title))
                    .decimalKeyboard().monospacedDigit().multilineTextAlignment(Self.endAlignment)
                    .privateAmount(text, title: title, alignment: Self.edge(Self.endAlignment))
                    .amountHint(prompt ?? Money.editable(0), over: text)
                    .amountDirection()
                    .frame(minWidth: 96, maxWidth: 150)
            }
        } else {
            // Split lines draw it in a box (`.filled`), which it keeps while masked.
            TextField(title, text: $text).decimalKeyboard().monospacedDigit()
                .multilineTextAlignment(Self.startAlignment)
                .privateAmount(text, title: title, alignment: Self.edge(Self.startAlignment), bordered: true)
                .amountDirection()
        }
    }

    /// The empty field's hint; in Arabic it's `amountHint`'s to draw.
    static func hint(_ amount: String) -> Text { Text(verbatim: AppLanguage.isRightToLeft ? "" : amount) }

    static func edge(_ alignment: TextAlignment) -> Alignment { alignment == .leading ? .leading : .trailing }

    // A typed amount reads left to right in every language ("-12.50", never "12.50-"), so in Arabic
    // the field is laid out left to right and its alignment swapped to stay at the row's end or start.
    static var endAlignment: TextAlignment { AppLanguage.isRightToLeft ? .leading : .trailing }
    private static var startAlignment: TextAlignment { AppLanguage.isRightToLeft ? .trailing : .leading }
}

/// A split line's amount and memo: a box in the fields' colour, a step in from the card
/// (`insetBackground`: grey on white in light, navy on navy in dark, as Android's fields).
/// `.roundedBorder` drew iOS's own black in dark, a hole in the form's navy card.
struct FilledFieldStyle: TextFieldStyle {
    /// Where the text sits inside the box, which a masked amount's mask matches (`privateAmount`).
    static let inset: CGFloat = 7

    func _body(configuration: TextField<Self._Label>) -> some View {
        configuration
            .padding(.horizontal, Self.inset)
            .padding(.vertical, 7)
            .background(Color.insetBackground, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
    }
}

extension TextFieldStyle where Self == FilledFieldStyle {
    static var filled: FilledFieldStyle { FilledFieldStyle() }
}

extension View {
    /// Amounts and sums are typed left to right, also in right-to-left languages.
    func amountDirection() -> some View { environment(\.layoutDirection, .leftToRight) }

    /// An empty amount field's hint in Arabic, where the amount will be: iOS puts a field's own
    /// prompt at the language's side whatever the field's alignment, in the middle of the row.
    func amountHint(_ hint: String, over text: String) -> some View {
        overlay(alignment: .leading) {
            if AppLanguage.isRightToLeft, text.isEmpty {
                Text(verbatim: hint).monospacedDigit().foregroundStyle(Color(.placeholderText)).allowsHitTesting(false).accessibilityHidden(true)
            }
        }
    }
}

/// A month as a form row (Request 65): written as the budget writes dates (`Money.month`:
/// "01/2027", "2027-01" or "Jan 2027") in a pill, as a day's field is (`DayField`). A tap anywhere
/// on it opens the month grid on its month, offering only the months `limits` allows. Its own
/// button style keeps the tap to the row: a list makes a whole row of the default style's one, so
/// a rate typed beside it opened the grid.
struct MonthRow: View {
    var title: String
    @Binding var month: String
    var limits = MonthLimits()
    @State private var picking = false

    var body: some View {
        Button { picking = true } label: {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 8) {
                    Text(title).foregroundStyle(Color.primary)
                    Spacer(minLength: 8)
                    pill
                }
                VStack(alignment: .leading, spacing: 6) {
                    Text(title).foregroundStyle(Color.primary)
                    pill
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(title))
        .accessibilityValue(Text(Dates.isMonth(month) ? Dates.monthLabel(month) : ""))
        .sheet(isPresented: $picking) { MonthPickerSheet(month: month, limits: limits) { month = $0; picking = false } }
    }

    private var pill: some View {
        Text(Money.month(month))
            .monospacedDigit()
            .foregroundStyle(picking ? Color.urAccent : Color.primary)
            .padding(.horizontal, 11)
            .padding(.vertical, 6)
            .background(Color(.tertiarySystemFill), in: Capsule())
    }
}

/// A date as a form row, in local time as the budget's day.
struct DayPicker: View {
    var title: String
    @Binding var iso: String
    /// The first day that can be chosen, if any.
    var earliest: String? = nil

    var body: some View {
        DayField(iso: $iso, earliest: earliest) { Text(title) }
    }
}

/// A form row's day, written as the budget writes dates ("02/12/2026"), as Android's date field
/// shows it, in a pill like the system's; a tap opens the calendar. The system's own pill would write
/// it in the phone's format instead, beside rows in the budget's.
struct DayField<Title: View>: View {
    @Binding var iso: String
    /// The first and last days that can be chosen, if any.
    var earliest: String?
    var latest: String?
    @ViewBuilder var title: Title
    @State private var open = false

    var body: some View {
        LabeledContent {
            Button {
                // An empty day takes the one its calendar opens on and shows chosen (today, or the
                // nearest day allowed): a tap on the day already chosen changes nothing, so today
                // could never be picked otherwise. Another day is a tap away, as it always was.
                if iso.isEmpty { iso = Dates.pickerStart(iso, earliest: earliest, latest: latest) }
                open = true
            } label: {
                // A day not chosen yet says so, where the pill would be blank.
                Text(iso.isEmpty ? String(localized: "Choose") : Money.date(iso))
                    .monospacedDigit()
                    .foregroundStyle(open ? Color.urAccent : iso.isEmpty ? Color.secondary : Color.primary)
                    .padding(.horizontal, 11)
                    .padding(.vertical, 6)
                    .background(Color(.tertiarySystemFill), in: Capsule())
            }
            .buttonStyle(.plain)
            .popover(isPresented: $open) { calendar }
        } label: {
            title
        }
    }

    private var calendar: some View {
        let lower = earliest.map(Dates.pickerDate) ?? .distantPast
        let upper = latest.map(Dates.pickerDate) ?? .distantFuture
        // Choosing a day is the answer: the calendar closes, as the system's does on a phone. A day
        // is shown at its local midnight (`pickerStart`), as a tap gives one, never the moment the
        // calendar opened.
        let start = Dates.pickerStart(iso, earliest: earliest, latest: latest)
        return DatePicker(selection: Binding(get: { Dates.pickerDate(start) }, set: { iso = Dates.fromPicker($0); open = false }),
                          in: lower...upper, displayedComponents: .date) { EmptyView() }
            .datePickerStyle(.graphical)
            .labelsHidden()
            .frame(width: 320)
            .padding(8)
            .presentationCompactAdaptation(.popover)
    }
}

/// Runs `action` with the error shown in place of a crash or a silent failure.
func attempt(_ message: Binding<String?>, _ action: () throws -> Void) {
    do {
        try action()
        message.wrappedValue = nil
    } catch {
        message.wrappedValue = error.localizedDescription
    }
}

/// Runs a change that saves, with `saving` set meanwhile; a sheet closes in `action` once it's saved,
/// and stays open with the error if it isn't.
@MainActor func attempt(_ message: Binding<String?>, saving: Binding<Bool>, _ action: @escaping @MainActor () async throws -> Void) {
    guard !saving.wrappedValue else { return }
    saving.wrappedValue = true
    message.wrappedValue = nil
    Task { @MainActor in
        do {
            try await action()
        } catch {
            message.wrappedValue = error.localizedDescription
        }
        saving.wrappedValue = false
    }
}

/// A sheet's Save button, a spinner while it saves (once the save has lasted a moment).
struct SaveButton: View {
    var title = String(localized: "Save")
    var saving: Bool
    var action: () -> Void

    var body: some View {
        SlowSpinner(busy: saving) { Button(title, action: action).fontWeight(.semibold) }
    }
}

// MARK: - Work that takes a moment

extension View {
    /// Sets `slow` once `busy` has lasted a moment, and clears it as soon as `busy` ends. Most
    /// saves are done before then, so a screen looks busy (a spinner, greyed out) only for work
    /// that takes long enough to notice, and a quick save doesn't flash it on its way to closing.
    func whenSlow(_ busy: Bool, _ slow: Binding<Bool>, after delay: Duration = .milliseconds(300)) -> some View {
        task(id: busy) {
            guard busy else { slow.wrappedValue = false; return }
            try? await Task.sleep(for: delay)
            if !Task.isCancelled { slow.wrappedValue = true }
        }
    }

    /// Holds a form still while it saves: it takes no taps from the start, and greys only once the
    /// save has lasted a moment, so a quick one doesn't flash the whole form grey before it closes.
    func lockedWhileSaving(_ saving: Bool) -> some View { modifier(SavingLock(saving: saving)) }
}

private struct SavingLock: ViewModifier {
    var saving: Bool
    @State private var slow = false

    func body(content: Content) -> some View {
        content
            .allowsHitTesting(!saving)
            .disabled(saving && slow)
            .whenSlow(saving, $slow)
    }
}

/// A control (Save, Pay, a filled button's words) that gives way to a spinner while `busy`, once
/// that has lasted a moment. It keeps its room meanwhile, unseen, so nothing beside it moves, and
/// it takes no taps until the work is done.
struct SlowSpinner<Content: View>: View {
    var busy: Bool
    /// The spinner's colour: white on a filled button.
    var tint: Color?
    @ViewBuilder var content: Content
    @State private var slow = false

    init(busy: Bool, tint: Color? = nil, @ViewBuilder content: () -> Content) {
        self.busy = busy
        self.tint = tint
        self.content = content()
    }

    var body: some View {
        let shown = busy && slow
        content
            .opacity(shown ? 0 : 1)
            .overlay { if shown { ProgressView().tint(tint) } }
            .allowsHitTesting(!busy)
            .animation(.easeInOut(duration: 0.15), value: shown)
            .whenSlow(busy, $slow)
    }
}

/// A plain list's section header as a band across the screen, edge to edge with a hairline above
/// and below, as Android draws a group in the budget and a day in the register. It's solid, so
/// rows passing under it while it's pinned don't show through.
private struct ListBand: ViewModifier {
    var minHeight: CGFloat

    func body(content: Content) -> some View {
        content
            .textCase(nil)
            .padding(.horizontal, 16)
            .padding(.vertical, 6)
            .frame(maxWidth: .infinity, minHeight: minHeight, alignment: .leading)
            .background(Color.urBand)
            .overlay(alignment: .top) { Hairline() }
            .overlay(alignment: .bottom) { Hairline() }
            .listRowInsets(EdgeInsets())
    }
}

/// A line one pixel thick across its container (a `Divider` in an overlay stands upright).
struct Hairline: View {
    @Environment(\.displayScale) private var scale

    var body: some View {
        Rectangle().fill(Color.urHairline).frame(maxWidth: .infinity).frame(height: 1 / max(scale, 1))
    }
}

extension View {
    func listBand(minHeight: CGFloat = 40) -> some View { modifier(ListBand(minHeight: minHeight)) }
}

/// The app's list: the app's page behind it and its cards under the rows (Android's navy in
/// dark, where iOS has black and charcoal). A row that sets its own `listRowBackground` keeps it:
/// what a row says of itself wins over this, said around all of them.
struct AppList<Content: View>: View {
    /// Rows picked by their ids, for a list whose tap and hold are its own
    /// (`contextMenu(forSelectionType:menu:primaryAction:)`); none by default.
    var selection: Binding<Set<String>>? = nil
    @ViewBuilder var content: Content

    var body: some View {
        List(selection: selection) { content.appRows() }.appGround()
    }
}

extension AppList {
    /// A row for each of `data`, as `List(_:id:rowContent:)` has it.
    init<Data: RandomAccessCollection, ID: Hashable, Row: View>(_ data: Data, id: KeyPath<Data.Element, ID>,
                                                                 @ViewBuilder rowContent: @escaping (Data.Element) -> Row)
    where Content == ForEach<Data, ID, Row> {
        content = ForEach(data, id: id, content: rowContent)
    }
}

/// A form set as closely as the app's lists (`groupedList`): sections a little apart, the first
/// just under the bar, and room after the last so it clears the tabs floating at the foot.
/// Its page and cards are the app's, as `AppList`'s are.
struct CompactForm<Content: View>: View {
    @ViewBuilder var content: Content

    var body: some View {
        Form { content.appRows() }
            #if os(iOS)
            .listSectionSpacing(.compact)
            .contentMargins(.top, 8, for: .scrollContent)
            .contentMargins(.bottom, 20, for: .scrollContent)
            .clearOfSideBar()
            #endif
            .scrollIndicators(.hidden)
            .appGround()
    }
}

private extension View {
    /// Every row of a list on the app's card, with lines between them to match.
    func appRows() -> some View {
        listRowBackground(Color.cardBackground).listRowSeparatorTint(Color.rowSeparator).labelStyle(RowLabelStyle())
    }
}

/// Labels in the app's lists. A list keeps a column for every label's icon, so its rows' words
/// line up; in a button or a card's title that column is only a wide gap after a small icon, so
/// there the icon sits close to its words, as outside a list.
private struct RowLabelStyle: LabelStyle {
    @Environment(\.font) private var font
    @Environment(\.multilineTextAlignment) private var alignment

    func makeBody(configuration: Configuration) -> some View {
        // A row's own label is plain text at its start. A bordered button centers its label, and a
        // title or a small button says its font.
        if font == nil, alignment == .leading {
            Label(configuration)
        } else {
            HStack(spacing: 6) {
                configuration.icon.accessibilityHidden(true)
                configuration.title
            }
        }
    }
}

/// A sheet's one main action as a filled button across the page, on the page rather than in a
/// card, as Android's forms end (Move, Assign money).
private struct PrimaryAction: ViewModifier {
    func body(content: Content) -> some View {
        content
            .buttonStyle(.borderedProminent)
            .buttonBorderShape(.capsule)
            .controlSize(.large)
            .listRowBackground(Color.clear)
            .listRowInsets(EdgeInsets())
            .listRowSeparator(.hidden)
    }
}

extension View {
    func primaryAction() -> some View { modifier(PrimaryAction()) }
}
