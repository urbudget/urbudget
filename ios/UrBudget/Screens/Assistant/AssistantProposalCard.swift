import SwiftUI

/// What a proposal card's buttons do.
struct AssistantProposalActions {
    var apply: () -> Void
    var undo: () -> Void
    /// Sets the card aside; a thing the assistant made is removed the same way.
    var discard: () -> Void
    /// Puts a discarded, removed or replaced card back.
    var restore: () -> Void
    var refine: () -> Void
    /// Asks the assistant to prepare again a card that couldn't be applied.
    var askAgain: () -> Void
    /// Goes to what the card names: its transactions, or the Budget tab on its month.
    var show: () -> Void
    /// Sends one of a question's answers as the person's message.
    var answer: (String) -> Void
    var reviewImport: () -> Void
    var saveImport: () -> Void
    var report: () -> Void
    /// `true` opens the spreadsheet, `false` exports it.
    var spreadsheet: (Bool) -> Void
    /// Fixes for a bank file being imported go to that import, when the assistant is open over it.
    var applyFix: (() -> Void)? = nil
    /// The person's choices on the card (`ProposalChoices`), all of them: kept at once, and
    /// sent to the service a moment later.
    var revise: ((JSON) -> Void)? = nil
    /// Opens a row's editor, to give it another category or amount.
    var change: ((JSON) -> Void)? = nil
}

/// A card the assistant made, drawn as the service's view of it says: a change shown in full
/// before anything is applied (what changes, by how much, and what each balance becomes), a
/// thing it made (a report, a spreadsheet, a converted file, figures), or a question with
/// answers to tap. Its buttons are the actions the service offers, in its order, the first as
/// the main one. While a change waits, each part of it can be left out (its check) or given
/// another category or amount (its pencil), which shows at once, and Apply makes what's left.
/// A card that's done with folds to a line that opens.
struct AssistantProposalCard: View {
    var proposal: JSON
    var currency: String
    /// An action of this card is running: its buttons and checks wait. Other cards carry on.
    var busy: Bool
    /// The action running on this card ("apply", "report", "import", "open"…): the button that
    /// asked for it spins.
    var working: String? = nil
    /// The person's choices on this card that the service doesn't have yet, shown at once.
    var choices: JSON? = nil
    /// This card's change is the one the budget's Undo would take back.
    var canUndo: Bool
    /// A message can be sent now: a question's answers and Ask for a new version send one.
    var canSend = true
    /// Names the category the person gave a row (nil: Ready to Assign), until the card says it.
    var categoryName: (String?) -> String = { _ in "" }
    var actions: AssistantProposalActions
    /// The page of rows this card shows, and whether it's opened once finished: kept with the
    /// conversation, so the card is as it was left when it scrolls away and back.
    var cards: AssistantCards
    /// A finished card was opened (true) or folded again: the conversation stops following its
    /// end, so the card is read where it stands.
    var onOpen: ((Bool) -> Void)? = nil
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    /// Hidden amounts (AmountPrivacy): the card, title and all, is kept off the screen until its
    /// eye shows it to review; under that reveal its figures are written exactly.
    @State private var amounts = AmountReveal()
    @Environment(\.amountsRevealed) private var revealedAbove

    private static let pageSize = 20

    /// `money()`, following this card's reveal.
    private func money(_ cents: Int64, _ currency: String) -> String {
        amounts.revealed || revealedAbove ? Money.exact(cents, currency: currency) : Money.format(cents, currency: currency)
    }

    private var id: String { proposal.text("id") }
    /// A finished card's rows are open to read.
    private var opened: Bool { cards.opened(id) }

    /// The person's choices as they stand: those not sent yet, else the ones the card was made with.
    private var chosen: JSON { choices ?? proposal["choices"] }

    /// The card's rows as they stand: the service's, with the choices it doesn't have yet laid
    /// over them.
    private var rows: [JSON] {
        let all = proposal["card"].rows("rows")
        guard let choices else { return all }
        return ProposalChoices.shown(all, pending: choices, sent: proposal["choices"], category: categoryName)
    }

    /// Its parts can be left out or changed: it waits for this app to apply it, and its rows
    /// have keys.
    private func choosing(_ offered: [AssistantCardAction]) -> Bool {
        actions.revise != nil && AssistantCard.known(proposal) && proposal.text("status") == "proposed"
            && (offered.contains(.apply) || offered.contains(.applyToImport))
            && proposal["card"].rows("rows").contains { !$0.text("key").isEmpty }
    }

    var body: some View {
        MaskedBlock(reveal: amounts, label: "Card hidden while amounts are hidden", show: "Show card") { card }
    }

    @ViewBuilder private var card: some View {
        let done = AssistantCard.finished(proposal)
        let shape = RoundedRectangle(cornerRadius: 18, style: .continuous)
        // A card that's done with turns into its folded line where it is: the card eases to its
        // new height while what it was fades out over what it has become, as on the desktop.
        ZStack(alignment: .top) {
            if done {
                finished.transition(turn)
            } else {
                waiting.transition(turn)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .modifier(AssistantEasedHeight(animation: reduceMotion ? nil : .easeInOut(duration: 0.24)))
        // As on Android: the panel's grey, with no edge but the red one a card that deletes has while it waits.
        .background(Color.insetBackground, in: shape)
        .overlay(shape.strokeBorder(proposal.text("kind") == "delete" && !done ? Color.urNegative : .clear))
        .clipShape(shape)
        .animation(reduceMotion ? .easeOut(duration: 0.15) : .easeInOut(duration: 0.24), value: done)
    }

    /// Deleting is drawn in the app's destructive colour.
    private var accent: Color { proposal.text("kind") == "delete" ? .urNegative : .urAccent }

    /// How the card's two looks take each other's place: what it was takes no room at once and
    /// fades out over what it is now, which fades in a beat later.
    private var turn: AnyTransition {
        .asymmetric(insertion: .opacity.animation(.easeOut(duration: 0.2).delay(reduceMotion ? 0 : 0.08)),
                    removal: .modifier(active: AssistantCardGhost(gone: true), identity: AssistantCardGhost(gone: false))
                        .animation(.easeOut(duration: 0.15)))
    }

    /// A card that's done with, folded: its title with the line to itself (three lines of it at
    /// most), and under it, quieter, what became of it and the actions it still offers. The
    /// chevron opens its rows to read, as they were.
    private var finished: some View {
        let status = proposal.text("status")
        let card = proposal["card"]
        let title = AssistantCard.finishedTitle(proposal)
        let line = AssistantCard.lineActions(proposal, canUndo: canUndo)
        let inside = AssistantCard.openedActions(proposal)
        let opened = self.opened
        return VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: Self.finishedSymbol(proposal))
                    .foregroundStyle(status == "applied" ? Color.urPositive : Color.secondary)
                VStack(alignment: .leading, spacing: 4) {
                    Button {
                        withAnimation(.easeOut(duration: 0.2)) { cards.open(id, !opened) }
                        onOpen?(!opened)
                    } label: {
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text(title)
                                .font(.subheadline.weight(.semibold))
                                .foregroundStyle(Color.primary)
                                .lineLimit(opened ? nil : 3)
                                .multilineTextAlignment(.leading)
                                .fixedSize(horizontal: false, vertical: true)
                            Spacer(minLength: 8)
                            // Points the way text reads while folded (mirrored right to left), down when open.
                            Image(systemName: "chevron.right")
                                .font(.footnote.weight(.bold))
                                .rotationEffect(.degrees(opened ? 90 : 0))
                                .flipsForRightToLeftLayoutDirection(true)
                                .foregroundStyle(Color.secondary)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityHint(opened ? Text("Collapse \(title)") : Text("Expand \(title)"))
                    stateLine(AssistantCard.finishedState(proposal), line)
                }
            }
            if opened {
                details(card, rows: card.rows("rows"), choosing: false)
                notes(card)
                if !inside.isEmpty {
                    VStack(alignment: .leading, spacing: 8) {
                        ForEach(inside, id: \.self) { action in
                            button(action, rows: card.rows("rows"), choosing: false)
                        }
                    }
                    .font(.subheadline.weight(.semibold))
                    .buttonStyle(.borderless)
                }
            } else if let said = AssistantCard.foldedMessage(proposal) {
                // Folded, only what still matters shows without opening it: an import that took
                // only some of its fixes. News of a card that's done with is past.
                strip(said)
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// Under a finished card's title: where the card stands at the line's start, and at its end
    /// the buttons for what can still be done about it. When the two don't fit side by side the
    /// buttons go under the state, and one under another when they don't fit a line themselves.
    @ViewBuilder
    private func stateLine(_ state: String?, _ line: [AssistantCardAction]) -> some View {
        if state != nil || !line.isEmpty {
            ViewThatFits(in: .horizontal) {
                // With no state beside them the buttons start the line; with one, they end it.
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    if let state {
                        stateText(state)
                        Spacer(minLength: 8)
                    }
                    HStack(spacing: 20) { lineButtons(line) }
                    if state == nil { Spacer(minLength: 0) }
                }
                VStack(alignment: .leading, spacing: 8) {
                    if let state { stateText(state) }
                    HStack(spacing: 20) { lineButtons(line) }
                }
                VStack(alignment: .leading, spacing: 8) {
                    if let state { stateText(state) }
                    lineButtons(line)
                }
            }
            .font(.subheadline.weight(.semibold))
            .buttonStyle(.borderless)
        }
    }

    private func stateText(_ state: String) -> some View {
        Text(state).font(.footnote).foregroundStyle(Color.secondary).lineLimit(1)
    }

    @ViewBuilder
    private func lineButtons(_ line: [AssistantCardAction]) -> some View {
        ForEach(line, id: \.self) { action in
            button(action, rows: [], choosing: false)
        }
    }

    /// A card that waits on the person: to apply it, answer it, or open what it made.
    private var waiting: some View {
        let card = proposal["card"]
        let kind = proposal.text("kind")
        let offered = AssistantCard.actions(proposal)
        let rows = self.rows
        let choosing = self.choosing(offered)
        let accent = self.accent
        return VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline) {
                Label(card.text("kicker").isEmpty ? String(localized: "Proposal") : card.text("kicker"), systemImage: Self.symbol(kind))
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(accent)
                    .textCase(.uppercase)
                Spacer(minLength: 8)
                // A thing the assistant made has no state to badge.
                if proposal.text("status") == "failed" && !proposal.flag("made") { badge("Could not apply", .urNegative) }
                if offered.contains(.remove) { menu }
            }
            Text(proposal.text("title")).font(.headline).fixedSize(horizontal: false, vertical: true)
            if offered.contains(.answer) {
                answers(rows)
            } else {
                details(card, rows: rows, choosing: choosing)
            }
            notes(card)
            if !AssistantCard.known(proposal) {
                Text("Update UrBudget to use this card.").font(.footnote).foregroundStyle(Color.secondary)
            }
            buttons(rows, choosing: choosing)
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// What the card is of: its figures, its rows a page at a time with its total, and its check.
    @ViewBuilder
    private func details(_ card: JSON, rows: [JSON], choosing: Bool) -> some View {
        let pages = max(1, (rows.count + Self.pageSize - 1) / Self.pageSize)
        let current = min(max(0, cards.page(id)), pages - 1)
        // Where any row has a pencil, every row keeps its room, so the amounts stay in one column.
        let pencils = actions.change != nil && AssistantCard.pencilRoom(rows, choosing: choosing)
        let shown = Array(rows[min(rows.count, current * Self.pageSize)..<min(rows.count, (current + 1) * Self.pageSize)])
        // A figures card draws a bar on each row: its share of the card's largest amount.
        let shares = proposal.text("kind") == "figures" ? AssistantCard.barShares(rows) : []
        let stats = card.rows("stats")
        if !stats.isEmpty {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 130), spacing: 12, alignment: .topLeading)], alignment: .leading, spacing: 10) {
                ForEach(Array(stats.enumerated()), id: \.offset) { _, stat in
                    Figure(label: stat.text("label"),
                           value: stat["amount"].isNull ? stat.text("text") : money(stat.long("amount"), currency))
                        .accessibilityElement(children: .combine)
                }
            }
        }
        if choosing { selection(rows) }
        if !shown.isEmpty || card["total"].isObject {
            VStack(spacing: 0) {
                ForEach(Array(shown.enumerated()), id: \.offset) { index, row in
                    if index > 0 { Divider().padding(.leading, 12) }
                    rowView(row, total: false, choosing: choosing, share: Self.share(shares, current * Self.pageSize + index), pencilRoom: pencils)
                }
                if card["total"].isObject {
                    // The total stands apart from what it adds up, under a hairline, its amount under theirs.
                    Divider()
                    rowView(card["total"], total: true, pencilRoom: pencils)
                }
            }
            .background(Color.insetBackground, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        }
        if pages > 1 {
            AssistantPager(page: current, pages: pages, previous: String(localized: "Previous rows"), next: String(localized: "Next rows")) {
                cards.show(page: $0, of: id)
            }
        }
        if card.long("more") > 0 {
            Text("\(card.long("more")) more rows").font(.caption).foregroundStyle(Color.secondary)
        }
        let check = card["check"]
        if !check.array.isEmpty {
            let passed = check[0].bool
            Label {
                Text(passed ? check[1].string : String(localized: "Check: \(check[1].string)"))
            } icon: {
                Image(systemName: passed ? "checkmark.seal.fill" : "exclamationmark.triangle.fill")
            }
            .font(.footnote)
            .foregroundStyle(passed ? Color.urPositive : Color.urNegative)
        }
    }

    /// A row's share of the card's largest amount; nil for a card that draws no bars.
    private static func share(_ shares: [Double], _ place: Int) -> Double? {
        shares.indices.contains(place) ? shares[place] : nil
    }

    /// What the card says under its rows: the warning that's part of what it proposes, its
    /// note, and what it has to say about itself. That last is said nowhere else.
    @ViewBuilder
    private func notes(_ card: JSON) -> some View {
        if !card.text("warning").isEmpty {
            Notice(text: card.text("warning"), tone: "attention", icon: "exclamationmark.triangle.fill")
        }
        if !card.text("note").isEmpty {
            Text(card.text("note")).font(.footnote).foregroundStyle(Color.secondary)
        }
        if let said = AssistantCard.message(proposal) { strip(said) }
    }

    /// What the card has to say about itself, as a strip in its tone: quiet when it was only
    /// brought up to date, the app's warning for something to check, and its error when the
    /// card can't be applied.
    @ViewBuilder
    private func strip(_ message: (tone: String, text: String)) -> some View {
        switch message.tone {
        case "error":
            Notice(text: message.text, tone: "negative", icon: "exclamationmark.octagon.fill")
        case "warn":
            Notice(text: message.text, tone: "attention", icon: "exclamationmark.triangle.fill")
        default:
            Label(message.text, systemImage: "info.circle")
                .font(.footnote)
                .foregroundStyle(Color.secondary)
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color.insetBackground, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        }
    }

    /// A question's answers, each a button across the card that sends it as the person's message.
    private func answers(_ rows: [JSON]) -> some View {
        VStack(spacing: 8) {
            ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                Button {
                    actions.answer(row.text("label"))
                } label: {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(row.text("label")).font(.subheadline.weight(.semibold))
                        if !row.text("detail").isEmpty {
                            Text(row.text("detail")).font(.footnote).foregroundStyle(Color.secondary)
                        }
                    }
                    .multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.vertical, 4)
                }
                .buttonStyle(.bordered)
                .disabled(busy || !canSend)
            }
        }
    }

    /// Shortcuts on a card with more than five rows to choose from: all of them, none, or only
    /// the ones marked to check.
    @ViewBuilder
    private func selection(_ rows: [JSON]) -> some View {
        if let revise = actions.revise, rows.filter({ !$0.text("key").isEmpty }).count > 5 {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 20) { selectionButtons(rows, revise) }
                VStack(alignment: .leading, spacing: 8) { selectionButtons(rows, revise) }
            }
            .font(.footnote.weight(.semibold))
            .buttonStyle(.borderless)
            .disabled(busy)
        }
    }

    @ViewBuilder
    private func selectionButtons(_ rows: [JSON], _ revise: @escaping (JSON) -> Void) -> some View {
        let chosen = self.chosen
        Button("Select all") { revise(ProposalChoices.select(chosen, rows: rows) { _ in true }) }
        Button("Select none") { revise(ProposalChoices.select(chosen, rows: rows) { _ in false }) }
        if rows.contains(where: { !$0.text("key").isEmpty && $0.text("tone") == "warn" }) {
            Button("Only the ones to check") { revise(ProposalChoices.select(chosen, rows: rows) { $0.text("tone") == "warn" }) }
        }
    }

    /// The card's menu: Remove, for a thing the assistant made.
    private var menu: some View {
        Menu {
            Button("Remove", systemImage: "trash", role: .destructive, action: actions.discard)
        } label: {
            Image(systemName: "ellipsis")
                .font(.footnote.weight(.bold))
                .foregroundStyle(Color.secondary)
                .frame(width: 36, height: 28)
                .contentShape(Rectangle())
        }
        .disabled(busy)
        .accessibilityLabel("More actions")
    }

    /// A row. While the card waits (`choosing`), its check leaves it out or puts it back, and its
    /// pencil gives it another category or amount: both show at once, from the choices as they
    /// stand. A row left out stays, dimmed and struck through; an amount the person gave shows
    /// in the accent colour. `share` is a figures row's bar. With `pencilRoom`, a row without a
    /// pencil keeps the room of one, so every amount on the card ends in the same column.
    private func rowView(_ row: JSON, total: Bool, choosing: Bool = false, share: Double? = nil, pencilRoom: Bool = false) -> some View {
        let key = row.text("key")
        let label = row.text("label")
        let skipped = row.flag("skipped")
        let edit = row["edit"]
        let pickable = choosing && !key.isEmpty
        let editable = pickable && !skipped && (edit.flag("category") || edit.flag("amount")) && actions.change != nil
        // The check and the pencil are 44 points across, so the text beside them needs no margin of its own.
        return HStack(spacing: 0) {
            if pickable {
                Button {
                    actions.revise?(ProposalChoices.toggle(chosen, key: key, skipped: skipped))
                } label: {
                    Image(systemName: skipped ? "circle" : "checkmark.circle.fill")
                        .font(.title3)
                        .foregroundStyle(skipped ? Color.secondary : Color.urAccent)
                        .frame(minWidth: 44, minHeight: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.borderless)
                .disabled(busy)
                .accessibilityLabel("Apply: \(label)")
                .accessibilityAddTraits(skipped ? [] : .isSelected)
            }
            rowText(row, total: total, leading: (pickable ? 0 : 12) + (row.flag("indent") ? 16 : 0),
                    trailing: editable ? 0 : pencilRoom ? 44 : 12, share: share)
            if editable {
                Button { actions.change?(row) } label: {
                    // Quieter than the amount it stands beside.
                    Image(systemName: "pencil")
                        .foregroundStyle(Color.secondary)
                        .frame(minWidth: 44, minHeight: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.borderless)
                .disabled(busy)
                .accessibilityLabel("Change \(label)")
            }
        }
        .opacity(skipped ? 0.5 : 1)
    }

    private func rowText(_ row: JSON, total: Bool, leading: CGFloat, trailing: CGFloat, share: Double?) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(row.text("label"))
                        .font(total ? .subheadline.weight(.semibold) : .subheadline)
                        .strikethrough(row.flag("skipped"))
                        .fixedSize(horizontal: false, vertical: true)
                    if !row.text("detail").isEmpty {
                        Text(row.text("detail")).font(.footnote).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                    // The category the person just gave it, until the card names it itself.
                    if !row.text("given").isEmpty {
                        Text(row.text("given")).font(.footnote.weight(.semibold)).foregroundStyle(Color.urAccent).fixedSize(horizontal: false, vertical: true)
                    }
                    if row.has("before") || row.has("after") {
                        let after = row.long("after")
                        change(row.long("before"), after)
                            .font(.footnote)
                            .monospacedDigit()
                            .foregroundStyle(Color.secondary)
                            .accessibilityLabel("From \(spokenMoney(row.long("before"), currency)) to \(spokenMoney(after, currency))")
                    }
                    if !row.text("badge").isEmpty {
                        let tone: Color = row.text("tone") == "warn" ? .urWarning : .urAccent
                        Text(row.text("badge"))
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(tone)
                            .padding(.horizontal, 7)
                            .padding(.vertical, 2)
                            .background(tone.opacity(0.12), in: Capsule())
                    }
                }
                Spacer(minLength: 8)
                if row.has("amount") {
                    Text(amounts: money(row.long("amount"), currency))
                        .font(total ? .subheadline.weight(.bold) : .subheadline.weight(.semibold))
                        .monospacedDigit()
                        .lineLimit(1)
                        .minimumScaleFactor(0.75)
                        .foregroundStyle(row.flag("edited") ? Color.urAccent : Color.primary)
                        .accessibilityValue(row.flag("edited") ? Text("Changed by you") : Text(verbatim: ""))
                }
            }
            if let share { bar(share) }
        }
        .padding(.leading, leading)
        .padding(.trailing, trailing)
        .padding(.vertical, 9)
        .accessibilityElement(children: .combine)
    }

    /// A figures row's bar, as long as the row's share of the card's largest amount. It runs
    /// left to right in every language, as the app's other bars and charts do.
    private func bar(_ share: Double) -> some View {
        Capsule().fill(Color.primary.opacity(0.08))
            .frame(height: 4)
            .overlay(alignment: .leading) {
                GeometryReader { proxy in
                    Capsule().fill(Color.urAccent).frame(width: proxy.size.width * CGFloat(min(1, max(0, share))))
                }
            }
            .environment(\.layoutDirection, .leftToRight)
            .accessibilityHidden(true)
    }

    /// "20.00 → 5.00", kept left to right as one piece in Arabic so the arrow still reads from before to after.
    private func change(_ before: Int64, _ after: Int64) -> Text {
        let open = AppLanguage.isRightToLeft ? "\u{2066}" : ""
        let close = AppLanguage.isRightToLeft ? "\u{2069}" : ""
        let ink: Color = after < 0 ? .urNegative : .primary
        let amounts: Text = Text(amounts: money(before, currency)) + Text(" → ") + Text(amounts: money(after, currency)).foregroundStyle(ink)
        return Text(verbatim: open) + amounts + Text(verbatim: close)
    }

    /// The card's buttons, as the service offers them: the first as the main one, the others
    /// under it in the service's order, side by side where they fit.
    @ViewBuilder
    private func buttons(_ rows: [JSON], choosing: Bool) -> some View {
        let main = AssistantCard.main(proposal)
        let offered = AssistantCard.buttons(proposal, canUndo: canUndo)
        let others = offered.filter { $0 != main }
        if !offered.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                if let main, offered.contains(main) { button(main, rows: rows, choosing: choosing) }
                if !others.isEmpty {
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: 20) {
                            ForEach(others, id: \.self) { action in
                                button(action, rows: rows, choosing: choosing)
                            }
                        }
                        VStack(alignment: .leading, spacing: 8) {
                            ForEach(others, id: \.self) { action in
                                button(action, rows: rows, choosing: choosing)
                            }
                        }
                    }
                }
            }
            .font(.subheadline.weight(.semibold))
            .buttonStyle(.borderless)
        }
    }

    /// One action the card offers, drawn as its button. What a card is for (applying it,
    /// opening what it made, asking for it again) is a wide button; the rest are quiet ones.
    @ViewBuilder
    private func button(_ action: AssistantCardAction, rows: [JSON], choosing: Bool) -> some View {
        switch action {
        case .apply:
            applyButton(rows, choosing: choosing)
        case .applyToImport:
            importButton(rows, choosing: choosing)
        case .preview:
            primary("Read report · Print / PDF", "doc.text.magnifyingglass", actions.report, spins: "report")
        case .open:
            primary("Open spreadsheet", "tablecells", { actions.spreadsheet(true) }, spins: "open")
        case .reviewImport:
            primary("Review \(proposal.long("rows")) import rows", "tray.and.arrow.down", actions.reviewImport, spins: "import")
        case .askAgain:
            primary("Ask for a new version", "arrow.clockwise", actions.askAgain, enabled: canSend, spins: "")
        case .excel:
            Button("Export report tables to Excel", systemImage: "tablecells") { actions.spreadsheet(false) }.disabled(busy)
        case .save:
            Button("Export Excel file", systemImage: "square.and.arrow.up") { actions.spreadsheet(false) }.disabled(busy)
        case .saveCsv:
            Button("Export converted CSV", systemImage: "square.and.arrow.up", action: actions.saveImport).disabled(busy)
        case .askChanges:
            Button("Ask for changes", systemImage: "text.bubble", action: actions.refine).disabled(busy)
        case .useOriginal:
            // Back to the card as the assistant made it, once the person has changed it.
            Button("Use the assistant's version", systemImage: "arrow.uturn.backward") { actions.revise?(ProposalChoices.original) }.disabled(busy)
        case .discard:
            Button("Discard", role: .destructive, action: actions.discard).disabled(busy)
        case .restore:
            Button("Restore", systemImage: "arrow.uturn.backward", action: actions.restore).disabled(busy)
        case .undo:
            Button("Undo", systemImage: "arrow.uturn.backward", action: actions.undo).disabled(busy)
        case .show:
            if proposal.text("kind") == "show" {
                // Going there is all a pointer's card is for.
                primary("Show in the app", "arrow.up.forward.app", actions.show, spins: "")
            } else if AssistantCard.showsPage(proposal) {
                Button("Show in the app", systemImage: "arrow.up.forward.app", action: actions.show).disabled(busy)
            } else {
                Button("Show in the budget", systemImage: "eye", action: actions.show).disabled(busy)
            }
        case .remove, .answer:
            // Remove is in the card's menu, and a question's answers are its rows.
            EmptyView()
        }
    }

    /// Apply, saying how much of the card it makes while some of its rows are left out
    /// ("Apply 2 of 3"). A delete card's button deletes, and says how many transactions.
    @ViewBuilder
    private func applyButton(_ rows: [JSON], choosing: Bool) -> some View {
        let partial = ProposalChoices.partial(rows, choosing: choosing)
        // Every row is left out: nothing to apply.
        let nothing = partial?.chosen == 0
        if proposal.text("kind") == "delete" {
            let count = AssistantCard.deleting(rows, more: Int(proposal["card"].long("more")))
            primary("Delete \(count) transactions", "trash", actions.apply, enabled: !nothing, destructive: true)
        } else {
            // One button whatever it says, so its words change in place.
            let title: LocalizedStringKey = if let partial { "Apply \(partial.chosen) of \(partial.total)" } else { "Apply reviewed changes" }
            primary(title, "checkmark", actions.apply, enabled: !nothing)
        }
    }

    /// Apply for an import's fixes. The import the assistant is open over applies them, each
    /// only to a line that hasn't changed; anywhere else the card says where to go.
    @ViewBuilder
    private func importButton(_ rows: [JSON], choosing: Bool) -> some View {
        if let applyFix = actions.applyFix {
            let partial = ProposalChoices.partial(rows, choosing: choosing)
            let title: LocalizedStringKey = if let partial { "Apply \(partial.chosen) of \(partial.total) to the import" } else { "Apply to the import" }
            primary(title, "checkmark", applyFix, enabled: partial.map { $0.chosen > 0 } ?? true)
            Text("Each applies only to a line that hasn't changed.").font(.footnote).foregroundStyle(Color.secondary)
        } else {
            Text("Open the import these fixes are for, and apply them from there.").font(.footnote).foregroundStyle(Color.secondary)
        }
    }

    /// A wide button. It spins while its own action (`spins`) runs on this card, and waits, as
    /// the card's other buttons do, while any action of this card runs.
    private func primary(_ title: LocalizedStringKey, _ symbol: String, _ action: @escaping () -> Void, enabled: Bool = true, spins: String = "apply",
                         destructive: Bool = false) -> some View {
        Button(role: destructive ? .destructive : nil, action: action) {
            HStack(spacing: 8) {
                SlowSpinner(busy: working == spins, tint: .white) { Image(systemName: symbol) }
                // "Apply 2 of 3" as rows are left out and put back: the words change in place.
                Text(title)
                    .contentTransition(reduceMotion ? .opacity : .numericText())
                    .animation(.snappy(duration: 0.25), value: title)
            }
            .font(.subheadline.weight(.semibold))
            .frame(maxWidth: .infinity)
            .padding(.vertical, 4)
        }
        .buttonStyle(.borderedProminent)
        .tint(destructive ? Color.urNegative : nil)
        .disabled(busy || working != nil || !enabled)
    }

    private func badge(_ text: LocalizedStringKey, _ color: Color) -> some View {
        Text(text)
            .font(.caption.weight(.semibold))
            .foregroundStyle(color)
            .padding(.horizontal, 8)
            .padding(.vertical, 3)
            .background(color.opacity(0.12), in: Capsule())
    }

    private static func symbol(_ kind: String) -> String {
        switch kind {
        case "report": return "doc.text"
        case "import": return "tray.and.arrow.down"
        case "spreadsheet": return "tablecells"
        case "fix": return "wrench.and.screwdriver"
        case "transactions": return "list.bullet.rectangle"
        case "payees": return "person.text.rectangle"
        case "notes": return "note.text"
        case "categories": return "tag"
        case "schedules": return "calendar.badge.clock"
        case "delete": return "trash"
        case "figures": return "chart.bar"
        case "accounts": return "building.columns"
        case "show": return "arrow.up.forward.app"
        case "question": return "questionmark.circle"
        default: return "arrow.left.arrow.right"
        }
    }

    /// The mark on a finished card's line, by what became of it.
    private static func finishedSymbol(_ proposal: JSON) -> String {
        if proposal.text("kind") == "question" { return "questionmark.circle" }
        switch proposal.text("status") {
        case "applied": return "checkmark.circle.fill"
        case "undone": return "arrow.uturn.backward.circle"
        case "replaced": return "arrow.triangle.2.circlepath"
        default: return "xmark.circle"
        }
    }
}

/// Eases a view to its new height by laying it out at each height on the way, so what's under
/// it, and the length of the conversation, move with it: a card folding at the end of the
/// conversation brings what's above it down as it goes, where laid out at once the whole
/// conversation jumped and the card shrank over what came after it. Nil animation: at once.
private struct AssistantEasedHeight: ViewModifier {
    var animation: Animation?
    @State private var height: CGFloat?

    func body(content: Content) -> some View {
        content
            .fixedSize(horizontal: false, vertical: true)
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { natural in
                guard let shown = height, abs(shown - natural) > 0.5, let animation else {
                    height = natural
                    return
                }
                withAnimation(animation) { height = natural }
            }
            .modifier(AssistantHeightFrame(height: height ?? 0, fixed: height != nil))
    }
}

/// The frame `AssistantEasedHeight` lays its view out in, a height at a time as it animates.
private struct AssistantHeightFrame: ViewModifier, Animatable {
    var height: CGFloat
    var fixed: Bool

    var animatableData: CGFloat {
        get { height }
        set { height = newValue }
    }

    func body(content: Content) -> some View {
        content.frame(height: fixed ? height : nil, alignment: .top)
    }
}

/// What a proposal card was, as it turns into what it is now (`AssistantProposalCard.turn`): it
/// keeps its own height but takes no room, so the card eases to its new one under it.
private struct AssistantCardGhost: ViewModifier {
    var gone: Bool

    func body(content: Content) -> some View {
        content
            .fixedSize(horizontal: false, vertical: true)
            .frame(height: gone ? 0 : nil, alignment: .top)
            .opacity(gone ? 0 : 1)
    }
}

/// A card row to change: the proposal it's on, and the row.
struct AssistantRowChange {
    var proposal: JSON
    var row: JSON
}

/// A card row's category and/or amount, as its `edit` allows (the desktop's RowEditor). The
/// category starts at the row's (none is Unassigned, Ready to Assign), the amount at the row's
/// signed amount; one typed without a sign keeps the row's. Saving with nothing changed just closes.
struct AssistantRowEditor: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var row: JSON
    var onSave: (JSON) -> Void
    @State private var category: String
    @State private var amount: String
    @State private var error: String?
    @State private var route: [Route] = []
    @State private var edits = FormEdits()

    private enum Route: Hashable { case category }

    init(row: JSON, onSave: @escaping (JSON) -> Void) {
        self.row = row
        self.onSave = onSave
        let had = row["edit"].text("categoryId")
        _category = State(initialValue: had.isEmpty ? Unassigned : had)
        _amount = State(initialValue: row["amount"].isNull ? "" : Money.editable(row.long("amount")))
    }

    var body: some View {
        let edit = row["edit"]
        let label = row.text("label")
        NavigationStack(path: $route) {
            CompactForm {
                Section {
                    if edit.flag("category") {
                        NavigationLink(value: Route.category) {
                            PlanningPickerRow(icon: "tag", label: String(localized: "Category"), value: planningCategoryName(store.budget, category),
                                              placeholder: String(localized: "Choose a category"))
                        }
                    }
                    if edit.flag("amount") {
                        TextField("Amount", text: $amount)
                            .decimalKeyboard()
                            .accessibilityLabel("Amount for \(label)")
                            // Hidden amounts (AmountPrivacy): the row's figure shows once the field is tapped, as every amount field's does.
                            .privateAmount(amount, title: String(localized: "Amount for \(label)"), alignment: .leading)
                            .onChange(of: amount) { _, _ in error = nil }
                    }
                } footer: {
                    if !row.text("detail").isEmpty { Text(row.text("detail")) }
                }
                if let error { FormErrorView(message: error) }
            }
            .navigationTitle("Change \(label)")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) { Button("Save", action: save).fontWeight(.semibold) }
            }
            .navigationDestination(for: Route.self) { _ in
                CategoryPicker(title: String(localized: "Category for \(label)"), selected: category, includeUnassigned: true, includePayment: false) { picked in
                    category = picked
                    route = []
                }
            }
        }
        .asksBeforeDiscarding(edits)
        .retainingEditorDraft("assistantRow", values: ["row": row, "category": .string(category), "amount": .string(amount)], edits: edits)
    }

    private func save() {
        do {
            if let change = try ProposalChoices.edit(row, category: category == Unassigned ? nil : category, amount: amount) { onSave(change) }
            dismiss()
        } catch {
            self.error = error.localizedDescription
        }
    }
}
