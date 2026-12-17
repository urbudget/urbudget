import SwiftUI

private enum CardPaymentRoute: Hashable { case from }

/// Paying a credit card, as the desktop's payment form does: what's set aside in its payment
/// category, the whole balance, or another amount on the keypad, from the cash account that paid it
/// last. It's a transfer, so it isn't spending: it uses up what's set aside and lowers what's owed.
struct CardPaymentSheet: View {
    @Environment(BudgetStore.self) private var store
    private let accountId: String

    init(accountId: String) { self.accountId = accountId }

    var body: some View {
        // The form is made with what it opens on, so its first frame already has the card's
        // figures and the amount it offers, and the keypad when there's none to offer. Set as it
        // appeared, the sheet rose on other figures and then changed, and the keypad slid in over it.
        CardPaymentForm(accountId: accountId, opening: PlanningCardMath.opening(store.budget ?? [:], summary: store.summary ?? [:], cardId: accountId))
    }
}

/// The card payment's form. It starts on `PlanningCardMath.opening`'s values, and they're its own
/// from then on.
private struct CardPaymentForm: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    private let accountId: String

    init(accountId: String, opening: PlanningCardMath.Opening) {
        self.accountId = accountId
        _owed = State(initialValue: opening.owed)
        _aside = State(initialValue: opening.aside)
        _from = State(initialValue: opening.from)
        _choice = State(initialValue: opening.choice)
        // With nothing set aside and nothing owed it opens on the keypad, which rises with the sheet.
        _keypad = State(initialValue: opening.choice == "other")
    }

    // Fixed when the sheet opens, so the choices don't move while it's open.
    @State private var owed: Int64
    @State private var aside: Int64
    @State private var paymentId = UUID().uuidString.lowercased()
    @State private var from: String
    /// Whether the account that paid this card last has been looked for.
    @State private var sourceSought = false
    @State private var choice: String
    @State private var pad = PadState(nil)
    @State private var keypad: Bool
    @State private var date = Dates.today
    @State private var memo = ""
    @State private var error: String?
    @State private var saving = false
    @State private var route: [CardPaymentRoute] = []
    /// What the payment depends on as the form shows it (accounts.rs `payment_revision`), read as it
    /// opens and whenever the source changes, and again after a refusal: sent with the payment so
    /// a card, source or payment category changed since is refused rather than paid.
    @State private var revision: String?
    @State private var revisionRead = 0

    private var card: JSON? { store.budget?.row("accounts", id: accountId) }
    private var category: JSON? { store.budget?.rows("categories").first { $0.text("paymentAccountId") == accountId } }
    /// Only an open cash account in the budget pays a card, and only an open card in the budget with
    /// its payment category takes one (AccountTypes, accounts.rs).
    private var sources: [JSON] { card.map { AccountTypes.paymentSources(store.budget ?? [:], card: $0) } ?? [] }
    /// An account being added from here, when none can pay the card.
    @State private var adding: AccountFormRequest?
    private var amount: Int64 {
        switch choice {
        case "aside": return aside
        case "balance": return owed
        default: return pad.cents ?? 0
        }
    }

    var body: some View {
        NavigationStack(path: $route) {
            Group {
                if let card { form(card) } else { ContentUnavailableView("This account was deleted", systemImage: "creditcard") }
            }
            .navigationDestination(for: CardPaymentRoute.self) { _ in sourcePicker }
        }
        .sheetDetents([.large])
        .interactiveDismissDisabled(saving)
        .retainingEditorDraft("cardPayment", values: ["accountId": .string(accountId), "from": .string(from), "choice": .string(choice), "amountExpression": .string(pad.text), "date": .string(date), "memo": .string(memo)])
        .task {
            // The account that paid this card last is looked for among every transaction, so off
            // the main thread. The form opens on the usual account meanwhile, and keeps an
            // account chosen before the answer comes.
            guard !sourceSought, let budget = store.budget else { return }
            sourceSought = true
            let usual = from
            let cardId = accountId
            let sources = sources
            let balances = store.planningBalances
            let last = await Task.detached(priority: .userInitiated) {
                PlanningCardMath.defaultSource(budget, cardId: cardId, sources: sources, balances: balances)
            }.value
            if from == usual { from = last }
        }
        .task(id: "\(from)|\(revisionRead)") {
            revision = nil
            guard !from.isEmpty else { return }
            let read = try? await store.query("cardPaymentPreview", ["cardId": .string(accountId), "fromId": .string(from)])
            if let value = read?.text("revision"), !value.isEmpty { revision = value }
        }
    }

    private func form(_ card: JSON) -> some View {
        let currency = store.currency
        let source = sources.first { $0.text("id") == from }
        return CompactForm {
            Section {
                HStack(alignment: .top) {
                    Figure(label: String(localized: "Owed on the card"), value: money(owed, currency), color: owed > 0 ? .urNegative : .primary)
                    Spacer()
                    Figure(label: String(localized: "Set aside to pay it"), value: category == nil ? "—" : money(aside, currency),
                           color: category != nil && aside >= owed && owed > 0 ? .urPositive : .primary, alignment: .trailing)
                }
                .accessibilityElement(children: .combine)
                if category != nil && owed > aside {
                    Text(amounts: String(localized: "\(money(owed - aside, currency)) of the balance isn't set aside yet.")).font(.footnote).foregroundStyle(Color.urWarning)
                }
            }
            Section("Amount") {
                if let category {
                    let name = category.text("name")
                    option("aside", String(localized: "What's set aside"), String(localized: "In the \(name) payment category"), aside, currency)
                }
                option("balance", String(localized: "The whole balance"), String(localized: "Pays the card off"), owed, currency)
                Button {
                    choice = "other"
                    keypad = true
                    pad.fresh = true
                } label: {
                    HStack(spacing: 12) {
                        mark(choice == "other")
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Another amount").foregroundStyle(Color.primary)
                            Text(amounts: otherAmount(currency))
                                .font(.footnote).monospacedDigit().foregroundStyle(choice == "other" ? Color.urAccent : .secondary)
                        }
                        Spacer()
                    }
                }
                .listRowBackground(keypad ? Color.urAccent.opacity(0.12) : Color.cardBackground)
                .accessibilityAddTraits(choice == "other" ? .isSelected : [])
            }
            Section {
                if sources.isEmpty {
                    Notice(text: String(localized: "Add a cash account in your budget to pay the card from."), tone: "info",
                           action: String(localized: "Add account")) { adding = AccountFormRequest(type: "checking") }
                } else {
                    NavigationLink(value: CardPaymentRoute.from) {
                        PlanningPickerRow(icon: "building.columns", label: String(localized: "From"), value: source?.text("name"),
                                          placeholder: String(localized: "Choose account"))
                    }
                }
                DayField(iso: $date) {
                    Label("Date", systemImage: "calendar")
                }
                TextField("Memo (optional)", text: $memo)
            } footer: {
                footer(card, source)
            }
            if let error { FormErrorView(message: error) }
        }
        .navigationTitle("Pay \(card.text("name"))")
        .inlineTitle()
        .sheet(item: $adding) { AccountForm(request: $0) }
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            ToolbarItem(placement: .confirmationAction) {
                SlowSpinner(busy: saving) {
                    Button("Pay", action: pay).fontWeight(.semibold).disabled(amount <= 0 || sources.isEmpty || keypad && pad.cents == nil)
                }
            }
        }
        .safeAreaInset(edge: .bottom) {
            if keypad {
                AmountKeypad(pad: pad) { keypad = false }
            } else if amount > 0 && !sources.isEmpty {
                Button(action: pay) {
                    Label("Pay \(money(amount, currency))", systemImage: "creditcard")
                        .font(.headline)
                        .frame(maxWidth: .infinity, minHeight: 50)
                }
                .accessibilityLabel(Text("Pay \(spokenMoney(amount, currency))"))
                .buttonStyle(.borderedProminent)
                .buttonBorderShape(.capsule)
                .padding(.horizontal)
                .padding(.top, 8)
                .padding(.bottom, 8)
                // The page's own ground behind it, so what scrolls under isn't read through its edges.
                .background(Color.groupedBackground)
                .lockedWhileSaving(saving)
            }
        }
    }

    /// Another amount's line: the sum or amount on the keypad once chosen, else how to enter one.
    private func otherAmount(_ currency: String) -> String {
        guard choice == "other" else { return String(localized: "Type it on the keypad") }
        // Hidden amounts (AmountPrivacy): a figure it opened with is masked; what's typed shows.
        if pad.isSum { return AppLanguage.leftToRight(pad.display) }
        return AmountPrivacy.shared.hidden && pad.fresh && (pad.cents ?? 0) != 0 ? AmountPrivacy.mask : Money.exact(pad.cents ?? 0, currency: currency)
    }

    /// What the payment is recorded as, and when it waits for its date.
    private func footer(_ card: JSON, _ source: JSON?) -> Text {
        let from = source?.text("name") ?? String(localized: "the account you choose")
        let to = card.text("name")
        if date > Dates.today {
            return Text("Recorded as a transfer from \(from) to \(to), so it isn't spending: it uses up what's set aside and lowers what the card owes. Dated ahead, it waits in Scheduled until then.")
        }
        return Text("Recorded as a transfer from \(from) to \(to), so it isn't spending: it uses up what's set aside and lowers what the card owes.")
    }

    private func option(_ id: String, _ title: String, _ detail: String, _ figure: Int64, _ currency: String) -> some View {
        Button {
            choice = id
            keypad = false
        } label: {
            HStack(spacing: 12) {
                mark(choice == id)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).foregroundStyle(Color.primary)
                    Text(detail).font(.footnote).foregroundStyle(Color.secondary)
                }
                Spacer()
                Text(amounts: money(figure, currency)).monospacedDigit().lineLimit(1).layoutPriority(1).fontWeight(.semibold).foregroundStyle(Color.primary)
            }
        }
        .accessibilityAddTraits(choice == id ? .isSelected : [])
    }

    private func mark(_ on: Bool) -> some View {
        Image(systemName: on ? "checkmark.circle.fill" : "circle")
            .font(.title3)
            .foregroundStyle(on ? Color.urAccent : .secondary)
            .accessibilityHidden(true)
    }

    private var sourcePicker: some View {
        let currency = store.currency
        let balances = store.planningBalances
        return AppList(sources, id: \.idText) { account in
            let id = account.text("id")
            Button {
                from = id
                route = []
            } label: {
                HStack(spacing: 12) {
                    AccountIcon(account: account, balance: balances[id] ?? 0)
                    Text(account.text("name")).foregroundStyle(Color.primary)
                    Spacer()
                    Text(amounts: money(balances[id] ?? 0, currency)).monospacedDigit().lineLimit(1).layoutPriority(1)
                        .foregroundStyle((balances[id] ?? 0) < 0 ? Color.urNegative : .primary)
                    if id == from { Image(systemName: "checkmark").foregroundStyle(Color.urAccent).fontWeight(.semibold) }
                }
            }
        }
        .groupedList()
        .navigationTitle("Pay from")
        .inlineTitle()
    }

    private func pay() {
        attempt($error) {
            guard let card else { throw AppError(String(localized: "This account was deleted.")) }
            guard sources.contains(where: { $0.text("id") == from }) else { throw AppError(String(localized: "Choose the account the payment comes from.")) }
            guard choice != "other" || pad.cents != nil else { throw AppError(String(localized: "Finish the sum first.")) }
            let value = amount
            guard value > 0 else { throw AppError(String(localized: "Enter an amount to pay.")) }
            guard Dates.day(date) != nil else { throw AppError(String(localized: "Choose a date.")) }
            // A transfer with no category line, checked and recorded in the engine (accounts.rs card_payment):
            // not income, it uses up what's set aside. An account that can't pay it is refused, never swapped.
            var payment: JSON = [
                "id": .string(paymentId), "cardId": .string(accountId), "fromId": .string(from), "amount": .int(value),
                "date": .string(date), "memo": .string(memo), "status": "uncleared", "through": .string(Dates.today),
            ]
            if let revision { payment["revision"] = .string(revision) }
            let name = card.text("name")
            let currency = store.currency
            let ahead = date > Dates.today
            let when = date
            saving = true
            Task {
                defer { saving = false }
                do {
                    try await store.planningCommand("cardPayment", payment)
                    let paid = money(value, currency)
                    store.showToast(ahead ? String(localized: "Scheduled \(paid) to \(name) for \(Money.date(when)).")
                                    : String(localized: "Paid \(paid) to \(name)."), undo: true)
                    dismiss()
                } catch {
                    self.error = BudgetStore.readable(error)
                    // The same payment id stays, so a retry saves one payment, not two; what it
                    // depends on is read again for that retry.
                    revisionRead += 1
                }
            }
        }
    }
}
