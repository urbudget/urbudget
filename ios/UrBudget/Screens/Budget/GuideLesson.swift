import SwiftUI

/// Where How budgeting works was opened, which is what its last button does next.
enum GuideLessonEnding: Hashable, Identifiable {
    /// The first screen: Create my budget.
    case create
    /// A budget's tip: Show me around.
    case tour
    /// Help: Done.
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

/// How budgeting works: the method in five cards, one at a time, each with the same small budget
/// drawn on it in the budget's money (or the device's, before there's a budget). Next and Back,
/// a swipe, and Close at any point. The last card's button is the next thing to do from where it
/// was opened; `finish` runs once the sheet has closed for it.
struct GuideLesson: View {
    var ending: GuideLessonEnding
    /// Cents as money, in the budget's format.
    var amount: (Int64) -> String
    var finish: () -> Void = {}
    @Environment(\.dismiss) private var dismiss
    @Environment(\.layoutDirection) private var direction
    @State private var cards: [GuideCard] = []
    @State private var step = 0
    @State private var forward = true
    @State private var finishing = false

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                ZStack {
                    if cards.indices.contains(step) {
                        GuideCardPage(card: cards[step], step: step, total: cards.count, amount: amount)
                            .id(step)
                            .transition(.asymmetric(insertion: .move(edge: forward ? .trailing : .leading).combined(with: .opacity),
                                                    removal: .move(edge: forward ? .leading : .trailing).combined(with: .opacity)))
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .clipped()
                .contentShape(Rectangle())
                .gesture(swipe)
                footer
            }
            .background(Color.groupedBackground)
            .navigationTitle("How budgeting works")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } }
            }
        }
        .task { if cards.isEmpty { cards = await Task.detached(priority: .userInitiated) { Guide.lesson() }.value } }
        .onDisappear { if finishing { finish() } }
    }

    private var last: Bool { step >= cards.count - 1 }

    private var footer: some View {
        VStack(spacing: 14) {
            // The cards as dots, the one shown filled; "1 of 5" says it for VoiceOver.
            HStack(spacing: 7) {
                ForEach(cards.indices, id: \.self) { index in
                    Capsule().fill(index == step ? Color.urAccent : Color.urTertiary)
                        .frame(width: index == step ? 18 : 7, height: 7)
                }
            }
            .animation(.snappy, value: step)
            .accessibilityHidden(true)
            HStack(spacing: 12) {
                if step > 0 {
                    Button { go(step - 1) } label: { Text("Back").fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 30) }
                        .buttonStyle(.bordered)
                }
                Button {
                    if last { close() } else { go(step + 1) }
                } label: {
                    Text(last ? ending.label : String(localized: "Next")).fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 30)
                }
                .buttonStyle(.borderedProminent)
                .keyboardShortcut(.defaultAction)
            }
            .buttonBorderShape(.capsule)
            .controlSize(.large)
            .disabled(cards.isEmpty)
        }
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
        guard cards.indices.contains(next) else { return }
        forward = next > step
        withAnimation(.snappy(duration: 0.3)) { step = next }
    }

    private func close() {
        finishing = ending != .done
        dismiss()
    }
}

/// One card: which of the five, its title and sentences, and the example drawn under them.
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
                GuideExample(rows: card.rows, total: card.total, amount: amount)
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

/// A card's small budget: each line's name and amount (what it was before, where it changed),
/// and the line that sums them up under a rule.
private struct GuideExample: View {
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
                Text(amount(before)).monospacedDigit().foregroundStyle(before < 0 ? Color.urNegative : Color.secondary)
                // Points the way the line reads, mirrored right to left.
                Image(systemName: "arrow.forward").font(.footnote.weight(.bold)).foregroundStyle(Color.secondary)
                    .accessibilityHidden(true)
            }
            Text(amount(row.amount)).monospacedDigit().fontWeight(bold || row.tone != nil ? .semibold : .regular)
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
