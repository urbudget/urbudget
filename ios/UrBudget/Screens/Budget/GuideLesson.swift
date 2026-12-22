import SwiftUI

/// Where the minute lesson was opened, which is what its last button does next.
enum GuideLessonEnding: Hashable, Identifiable {
    /// The first screen: Create my budget.
    case create
    /// A budget's tip: Show me around.
    case tour
    /// Help, Learn, a tip or a page's help: Done, with Try it or Show me around beside it where
    /// the lesson has one.
    case done

    var id: Self { self }

    var label: String {
        switch self {
        case .create: return String(localized: "Create my budget")
        case .tour: return String(localized: "Show me around")
        case .done: return String(localized: "Done")
        }
    }
}

/// A lesson asked for: which one, and from where.
struct GuideLessonRequest: Identifiable, Hashable {
    var lesson: String
    var ending: GuideLessonEnding = .done
    /// Whether its last step offers the practice task: not from Your first month, whose
    /// milestones are done in this budget, not in practice.
    var practice = true
    var id: String { "\(lesson):\(ending):\(practice)" }
}

/// A lesson of Learn, one step at a time: its cards, each with a small budget drawn in the
/// budget's money (or the device's, before there's a budget), then its question. Next and Back, a
/// swipe, and Close at any point. A lesson is done once its last step is shown. The last step's
/// button is the next thing to do from where it was opened (the minute lesson's, from the first
/// screen or the welcome tip, as before); from Learn it's Done, with Try it or Show me around
/// above it where the lesson has a practice task or a page to tour. `finish` runs once the sheet
/// has closed for the minute lesson's ending.
struct GuideLesson: View {
    var lesson = "minute"
    var ending: GuideLessonEnding
    /// Try it is offered where the lesson has a practice task.
    var practice = true
    /// Cents as money, in the budget's format.
    var amount: (Int64) -> String
    var finish: () -> Void = {}
    @Environment(\.dismiss) private var dismiss
    @Environment(\.layoutDirection) private var direction
    @Environment(BudgetStore.self) private var store
    @State private var info: GuideLessonInfo?
    @State private var step = 0
    @State private var forward = true
    @State private var finishing = false
    /// What to do once the sheet has gone: start a practice task, or tour a page.
    @State private var after: After?
    /// The answer chosen on the question, if any.
    @State private var answer: Int?

    private enum After { case task(String), tour(String) }

    private var cards: [GuideCard] { info?.cards ?? [] }
    private var count: Int { cards.count + (info?.question == nil ? 0 : 1) }
    private var last: Bool { step >= count - 1 }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                ZStack {
                    if cards.indices.contains(step) {
                        GuideCardPage(card: cards[step], step: step, total: count, amount: amount)
                            .id(step)
                            .transition(slide)
                    } else if let question = info?.question, step == cards.count {
                        GuideQuestionPage(question: question, step: step, total: count, answer: $answer)
                            .id(step)
                            .transition(slide)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .clipped()
                .contentShape(Rectangle())
                .gesture(swipe)
                footer
            }
            .background(Color.groupedBackground)
            .navigationTitle(ending == .done ? info?.title ?? "" : String(localized: "How budgeting works"))
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } }
            }
        }
        .task { if info == nil { info = await Self.load(lesson) } }
        // The last step shown, the lesson counts as done on this device (Learn's tick).
        .onChange(of: last && info != nil, initial: true) { _, shown in if shown { Guide.mark(lesson, in: Guide.lessonsKey) } }
        .onDisappear {
            if finishing { finish() }
            switch after {
            case .task(let task): GuidePractice.shared.open(store, task: task)
            case .tour(let page): GuideTour.shared.ask(page)
            case nil: break
            }
        }
    }

    /// The lesson from Learn, or the minute lesson's five cards on their own when Learn can't say.
    private static func load(_ id: String) async -> GuideLessonInfo? {
        await Task.detached(priority: .userInitiated) {
            if let lesson = Guide.learn()?.lesson(id) { return lesson }
            guard id == "minute" else { return nil }
            return GuideLessonInfo(id: id, title: String(localized: "How budgeting works"), summary: "", cards: Guide.lesson())
        }.value
    }

    private var slide: AnyTransition {
        .asymmetric(insertion: .move(edge: forward ? .trailing : .leading).combined(with: .opacity),
                    removal: .move(edge: forward ? .leading : .trailing).combined(with: .opacity))
    }

    /// From Learn, the last step offers the lesson's practice task or its page's tour.
    private var extra: (label: String, then: After)? {
        guard ending == .done, last, let info else { return nil }
        if practice, let task = info.task { return (String(localized: "Try it"), .task(task)) }
        if let page = info.tour { return (String(localized: "Show me around"), .tour(page)) }
        return nil
    }

    private var footer: some View {
        VStack(spacing: 14) {
            // The steps as dots, the one shown filled; "1 of 5" says it for VoiceOver.
            HStack(spacing: 7) {
                ForEach(0..<count, id: \.self) { index in
                    Capsule().fill(index == step ? Color.urAccent : Color.urTertiary)
                        .frame(width: index == step ? 18 : 7, height: 7)
                }
            }
            .animation(.snappy, value: step)
            .accessibilityHidden(true)
            if let extra {
                Button {
                    after = extra.then
                    dismiss()
                } label: {
                    Text(extra.label).fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 30)
                }
                .buttonStyle(.bordered)
                .transition(.opacity)
            }
            HStack(spacing: 12) {
                if step > 0 {
                    Button { go(step - 1) } label: { Text("Back").fontWeight(.semibold).lineLimit(1).frame(maxWidth: .infinity, minHeight: 30) }
                        .buttonStyle(.bordered)
                }
                Button {
                    if last { close() } else { go(step + 1) }
                } label: {
                    // One line, as Back beside it: "Create my budget" shrinks a little rather than wrap.
                    Text(last ? ending.label : String(localized: "Next")).fontWeight(.semibold).lineLimit(1).minimumScaleFactor(0.75)
                        .frame(maxWidth: .infinity, minHeight: 30)
                }
                .buttonStyle(.borderedProminent)
                .keyboardShortcut(.defaultAction)
            }
            .disabled(count == 0)
        }
        .buttonBorderShape(.capsule)
        .controlSize(.large)
        .animation(.snappy(duration: 0.25), value: extra?.label)
        .padding(.horizontal, 20)
        .padding(.top, 12)
        .padding(.bottom, 16)
        .frame(maxWidth: 560)
    }

    /// A swipe toward the start goes on, toward the end goes back (mirrored right to left).
    private var swipe: some Gesture {
        DragGesture(minimumDistance: 24).onEnded { drag in
            let along = drag.translation.width * (direction == .rightToLeft ? -1 : 1)
            guard abs(drag.translation.width) > abs(drag.translation.height) * 1.5, abs(along) > 50 else { return }
            if along < 0, !last { go(step + 1) } else if along > 0, step > 0 { go(step - 1) }
        }
    }

    private func go(_ next: Int) {
        guard (0..<count).contains(next) else { return }
        forward = next > step
        withAnimation(.snappy(duration: 0.3)) { step = next }
    }

    private func close() {
        finishing = ending != .done
        dismiss()
    }
}

/// One card: how far along the lesson it is, its title and sentences, and the example drawn under them.
private struct GuideCardPage: View {
    var card: GuideCard
    var step: Int
    var total: Int
    var amount: (Int64) -> String
    @AccessibilityFocusState private var focused: Bool

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                VStack(alignment: .leading, spacing: 8) {
                    Text("\(step + 1) of \(total)")
                        .font(.footnote.weight(.semibold)).foregroundStyle(Color.urAccent)
                    Text(card.title).font(.title2.bold()).fixedSize(horizontal: false, vertical: true)
                        .accessibilityAddTraits(.isHeader)
                        .accessibilityFocused($focused)
                    Text(card.text).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
                }
                if !card.rows.isEmpty || card.total != nil {
                    GuideExample(rows: card.rows, total: card.total, amount: amount)
                }
            }
            .padding(.horizontal, 20)
            .padding(.top, 20)
            .padding(.bottom, 12)
            .frame(maxWidth: 560, alignment: .leading)
            .frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize)
        // VoiceOver starts each card at its title.
        .onAppear { focused = true }
    }
}

/// The lesson's question: three answers to choose from. Choosing one says whether it's right and
/// why, and marks the right one; nothing is scored or kept.
private struct GuideQuestionPage: View {
    var question: GuideQuestion
    var step: Int
    var total: Int
    @Binding var answer: Int?
    @AccessibilityFocusState private var focused: Bool

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                VStack(alignment: .leading, spacing: 8) {
                    HStack(spacing: 6) {
                        Text("\(step + 1) of \(total)")
                        Text(verbatim: "·").accessibilityHidden(true)
                        Text("Check yourself")
                    }
                    .font(.footnote.weight(.semibold)).foregroundStyle(Color.urAccent)
                    Text(question.text).font(.title3.bold()).fixedSize(horizontal: false, vertical: true)
                        .accessibilityAddTraits(.isHeader)
                        .accessibilityFocused($focused)
                }
                VStack(spacing: 10) {
                    ForEach(Array(question.answers.enumerated()), id: \.offset) { index, text in
                        choice(index, text)
                    }
                }
                if let answer {
                    let right = answer == question.right
                    VStack(alignment: .leading, spacing: 6) {
                        Label(right ? String(localized: "That's right") : String(localized: "Not quite"),
                              systemImage: right ? "checkmark.circle.fill" : "info.circle.fill")
                            .font(.headline)
                            .foregroundStyle(right ? Color.urPositive : Color.urWarning)
                        Text(question.why).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                    .accessibilityElement(children: .combine)
                    .transition(.opacity.combined(with: .move(edge: .top)))
                }
            }
            .padding(.horizontal, 20)
            .padding(.top, 20)
            .padding(.bottom, 12)
            .frame(maxWidth: 560, alignment: .leading)
            .frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize)
        .onAppear { focused = true }
    }

    private func choice(_ index: Int, _ text: String) -> some View {
        let chosen = answer == index
        let right = index == question.right
        // Once answered, the right one is green and a wrong choice red.
        let tone: Color? = answer == nil ? nil : right ? .urPositive : chosen ? .urNegative : nil
        return Button {
            // One answer, then the right one is shown; the answers stay readable rather than dimmed.
            guard answer == nil else { return }
            withAnimation(.snappy) { answer = index }
        } label: {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(text).foregroundStyle(Color.primary).multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                if let tone {
                    Image(systemName: right ? "checkmark.circle.fill" : "xmark.circle.fill").foregroundStyle(tone)
                        .accessibilityHidden(true)
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 14)
            .background(Color.cardBackground, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay {
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .strokeBorder(tone ?? (chosen ? Color.urAccent : Color.clear), lineWidth: 2)
            }
            .contentShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
        }
        .buttonStyle(.plain)
        .accessibilityValue(answer == nil ? "" : right ? String(localized: "That's right") : chosen ? String(localized: "Not quite") : "")
    }
}

/// A card's small budget: each line's name and amount (what it was before, where it changed),
/// and the line that sums them up under a rule.
struct GuideExample: View {
    var rows: [GuideRow]
    var total: GuideRow?
    var amount: (Int64) -> String

    var body: some View {
        VStack(spacing: 0) {
            ForEach(Array(rows.enumerated()), id: \.offset) { index, row in
                if index > 0 { Divider().overlay(Color.rowSeparator).padding(.leading, 16) }
                line(row, bold: false)
            }
            if let total {
                Rectangle().fill(Color.primary.opacity(0.7)).frame(height: 1.5).padding(.horizontal, 16)
                line(total, bold: true)
            }
        }
        .padding(.vertical, 4)
        .background(Color.cardBackground, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
    }

    private func line(_ row: GuideRow, bold: Bool) -> some View {
        HStack(spacing: 8) {
            Text(row.label).font(bold ? .body.weight(.semibold) : .body).lineLimit(2)
            Spacer(minLength: 8)
            if let before = row.before {
                // `amounts:`: VoiceOver reads "Amount hidden", not the mask's bullets.
                Text(amounts: amount(before)).monospacedDigit().foregroundStyle(before < 0 ? Color.urNegative : Color.secondary)
                // Points the way the line reads, mirrored right to left.
                Image(systemName: "arrow.forward").font(.footnote.weight(.bold)).foregroundStyle(Color.secondary)
                    .accessibilityHidden(true)
            }
            Text(amounts: amount(row.amount)).monospacedDigit().fontWeight(bold || row.tone != nil ? .semibold : .regular)
                .foregroundStyle(color(row.tone))
        }
        .lineLimit(1)
        .minimumScaleFactor(0.8)
        .padding(.horizontal, 16)
        .padding(.vertical, 11)
        .accessibilityElement(children: .combine)
    }

    private func color(_ tone: String?) -> Color {
        switch tone {
        case "positive": return .urPositive
        case "negative": return .urNegative
        case "attention": return .urWarning
        default: return .primary
        }
    }
}
