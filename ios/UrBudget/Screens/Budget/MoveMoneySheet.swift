import SwiftUI

private enum MoveEnd: Hashable { case from, to }

/// What covering an overspending of `overspent` takes from a source that has `has`: all of it when
/// the source has enough, otherwise everything the source has. With nothing to give (or no source
/// chosen yet) it's the whole overspending, so the amount still says what's needed.
func coverAmount(_ overspent: Int64, has: Int64?) -> Int64 {
    if let has, has > 0, has < overspent { return has }
    return overspent
}

/// The amount the Move money sheet opens with, for a category (or Unassigned) that has `start`:
/// `cover` when it's covering overspending; what's short when it's below zero; nothing (an empty
/// keypad) when assigning from Unassigned, since all of it rarely belongs in one category; otherwise
/// what the category has to move.
func moveStartAmount(fromUnassigned: Bool, start: Int64, cover: Int64?) -> Int64? {
    if let cover { return cover }
    if start < 0 { return -start }
    return fromUnassigned ? nil : start
}

/// How the Move money sheet opens for a request: its two ends, its amount and what it's called,
/// from the month's figures. Worked out before the sheet is made, so the sheet rises as it will
/// stay.
struct MoveStart: Equatable {
    /// What the sheet is called.
    enum Title: Equatable {
        case move, assign, cover

        var text: String {
            switch self {
            case .move: return String(localized: "Move money")
            case .assign: return String(localized: "Assign money")
            case .cover: return String(localized: "Fix overspending")
            }
        }
    }

    var from = ""
    var to = ""
    /// The amount on the keypad. With none, the keypad is up and waiting for one.
    var amount: Int64?
    /// The overspending the sheet covers, or 0 when it isn't covering one.
    var overspent: Int64 = 0
    var title = Title.move

    /// What a category (or Unassigned) has, in a month's figures.
    static func available(_ id: String, _ summary: JSON?) -> Int64 {
        if id == Unassigned { return summary?.long("readyToAssign") ?? 0 }
        return summary?.rows("categories").first { $0.text("id") == id }?.long("available") ?? 0
    }

    init(_ request: MoveRequest, summary: JSON?) {
        let start = Self.available(request.category, summary)
        let rta = summary?.long("readyToAssign") ?? 0
        from = request.from ?? (request.direction == "to" ? request.category : start < 0 && rta > 0 && request.category != Unassigned ? Unassigned : "")
        if request.direction == "from" { to = request.category }
        // Covering this category's overspending: the amount is what the source can give of it.
        overspent = start < 0 && request.direction != "to" && request.category != Unassigned ? -start : 0
        amount = request.amount ?? moveStartAmount(fromUnassigned: request.category == Unassigned, start: start,
                                                   cover: overspent > 0 ? coverAmount(overspent, has: from.isEmpty ? nil : Self.available(from, summary)) : nil)
        if (request.category == Unassigned && start >= 0) || (request.from == Unassigned && overspent == 0) { title = .assign }
        else if start < 0 && request.category != Unassigned { title = .cover }
    }
}

/// Moving money, as a sheet: from one category (or Unassigned) to another, the amount on the keypad.
/// Assigning from Unassigned opens with no amount (`moveStartAmount`) and the keypad up.
/// Covering overspending takes from Unassigned when it has money, and opens with as much of the
/// overspending as the source can give (`coverAmount`); choosing another source sets the amount
/// again, until one has been typed.
struct MoveMoneySheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var request: MoveRequest

    @State private var from: String
    @State private var to: String
    @State private var pad: PadState
    @State private var keypad: Bool
    @State private var route: [MoveEnd] = []
    @State private var error: String?
    @State private var title: String
    @State private var saving = false
    @State private var edits = FormEdits()
    /// The overspending this sheet covers, or 0 when it isn't covering one.
    @State private var overspent: Int64
    /// The amount the sheet last put in: while it's still there, a new source puts in its own.
    @State private var suggested: Int64?

    /// `summary`: the month's figures, as whoever presents the sheet has them. Its ends, amount,
    /// keypad and title are in place from the first frame (`MoveStart`). Set as it appeared, the
    /// sheet was built twice over: it rose as "Move money" with nothing chosen, then changed, its
    /// keypad sliding in on the way up.
    init(request: MoveRequest, summary: JSON?) {
        self.request = request
        let start = MoveStart(request, summary: summary)
        _from = State(initialValue: start.from)
        _to = State(initialValue: start.to)
        _pad = State(initialValue: PadState(start.amount))
        // With no amount to start from, the keypad is up and waiting for one.
        _keypad = State(initialValue: start.amount == nil)
        _title = State(initialValue: start.title.text)
        _overspent = State(initialValue: start.overspent)
        _suggested = State(initialValue: start.amount)
    }

    private func available(_ id: String) -> Int64 { MoveStart.available(id, store.summary) }

    private func name(_ id: String) -> String {
        if id == Unassigned { return String(localized: "Unassigned") }
        return store.budget?.row("categories", id: id)?.text("name") ?? String(localized: "Choose a category")
    }

    var body: some View {
        let currency = store.currency
        NavigationStack(path: $route) {
            CompactForm {
                Section {
                    Button {
                        keypad = true
                        pad.fresh = true
                    } label: {
                        PadAmount(pad: pad, currency: currency, color: keypad ? .urAccent : .primary)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 8)
                    }
                    .listRowBackground(keypad ? Color.urAccent.opacity(0.12) : Color.cardBackground)
                }
                Section {
                    NavigationLink(value: MoveEnd.from) { end(String(localized: "from.source", defaultValue: "From"), from, currency) }
                    Button {
                        (from, to) = (to, from)
                    } label: {
                        Label("Swap", systemImage: "arrow.up.arrow.down").font(.subheadline.weight(.semibold)).frame(maxWidth: .infinity)
                    }
                    .listRowInsets(EdgeInsets(top: 2, leading: 16, bottom: 2, trailing: 16))
                    // The lines above and below keep the rows' edge, not the button's words'.
                    .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
                    NavigationLink(value: MoveEnd.to) { end(String(localized: "move.to", defaultValue: "To"), to, currency) }
                }
                if let error { FormErrorView(message: error) }
                if !keypad {
                    Section {
                        Button(action: save) {
                            SlowSpinner(busy: saving, tint: .white) { Text(from == Unassigned ? "Assign" : "Move").fontWeight(.semibold) }
                                .frame(maxWidth: .infinity)
                        }
                        .primaryAction()
                        .lockedWhileSaving(saving)
                    }
                }
            }
            .navigationTitle(title)
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits, saving: saving) { dismiss() } } }
            .navigationDestination(for: MoveEnd.self) { end in
                // A card's payment category is a place money moves to and from, as its own sheet's
                // Move money starts one (workflows.rs moveMoney). Unassigned is offered while the
                // other end isn't it already (Android's sheet).
                CategoryPicker(title: end == .from ? String(localized: "Move from") : String(localized: "Move to"),
                               selected: end == .from ? from : to,
                               includeUnassigned: (end == .from ? to : from) != Unassigned) { id in
                    // A pick from the search reports a moment later; one that arrives after the
                    // picker has gone is nothing to act on (and there is no page left to close).
                    guard route.last == end else { return }
                    if end == .from { from = id } else { to = id }
                    route.removeLast()
                }
            }
            .safeAreaInset(edge: .bottom) {
                if keypad { AmountKeypad(pad: pad) { keypad = false }.transition(.move(edge: .bottom)) }
            }
            .animation(.snappy(duration: 0.25), value: keypad)
        }
        .asksBeforeDiscarding(edits, saving: saving)
        .sheetDetents([.large])
        // The amount is the draft's own to read: read here, every key would work the sheet out again.
        .retainingEditorDraft("moveMoney", values: ["from": .string(from), "to": .string(to), "month": .string(store.month)],
                              amount: "amountExpression", on: pad, edits: edits)
        .onChange(of: from) { _, source in
            guard overspent > 0, pad.cents == suggested else { return }
            let next = covered(source)
            if next != pad.cents {
                pad.set(next)
                suggested = next
            }
        }
    }

    /// What covering takes from `source`, as much of the overspending as it can give.
    private func covered(_ source: String) -> Int64 {
        coverAmount(overspent, has: source.isEmpty ? nil : available(source))
    }

    private func end(_ label: String, _ id: String, _ currency: String) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(label).font(.footnote).foregroundStyle(Color.secondary)
                Text(id.isEmpty ? String(localized: "Choose a category") : name(id)).fontWeight(.semibold)
                    .foregroundStyle(id.isEmpty ? Color.urAccent : .primary).lineLimit(1)
            }
            Spacer()
            if !id.isEmpty {
                let amount = available(id)
                AvailablePill(text: money(amount, currency), status: amount < 0 ? "negative" : amount > 0 ? "positive" : "zero")
            }
        }
    }

    private func save() {
        attempt($error, saving: $saving) {
            guard !from.isEmpty, !to.isEmpty else { throw AppError(String(localized: "Choose where the money comes from and where it goes.")) }
            guard from != to else { throw AppError(String(localized: "Choose two different places.")) }
            guard let amount = pad.cents else { throw AppError(String(localized: "Finish the sum first.")) }
            guard amount > 0 else { throw AppError(String(localized: "Enter an amount to move.")) }
            // Money moved from one category to another: the first month's "The plan bent". Kept
            // before the move lands, so Budget reads it with the move.
            // Practice has no first month to tick.
            var ticked: String?
            if from != Unassigned, to != Unassigned, !GuidePractice.isPractice(store.budget), let key = store.budgetKey {
                let ticks = Guide.ticksKey(key)
                if !Guide.seen(UserDefaults.standard.string(forKey: ticks)).contains("moved") {
                    Guide.mark("moved", in: ticks)
                    ticked = ticks
                }
            }
            do {
                try await store.committingWorkflow(["type": "moveMoney", "month": .string(store.month), "from": .string(from), "to": .string(to), "amount": .int(amount)])
            } catch {
                // The move wasn't made: a tick this was the first to make is taken back. (Had it
                // been saved after all, the engine counts it from the budget's own moves.)
                if let ticked { Guide.unmark("moved", in: ticked) }
                throw error
            }
            store.showToast(String(localized: "Moved \(money(amount, store.currency)) from \(name(from)) to \(name(to))."), undo: true)
            dismiss()
        }
    }
}
