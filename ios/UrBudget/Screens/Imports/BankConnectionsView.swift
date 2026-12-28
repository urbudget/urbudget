import SwiftUI

private let checkedAgain = String(localized: "Your budget changed, so these rows were checked again. Look them over, then import.")

/// Nothing to import: every row is already in the budget (BankSync.tsx's nothingNew).
private func nothingNew(_ review: JSON) -> Bool {
    review.text("error").isEmpty && review.rows("rows").allSatisfy { $0.flag("duplicate") }
}

/// One linked account's download, as the screen and its review show it.
private struct SyncEntry: Identifiable {
    var id: String { accountId }
    var accountId: String
    var review: JSON
    var name: String
    var bank: String
    var fresh: Int
    var quiet: Bool
    var error: String
    var bankBalance: String?
    var bankDate: String?
    var credit: Bool

    static func all(_ download: JSON, budget: JSON) -> [SyncEntry] {
        let currency = budget.text("currency")
        var accounts: [String: JSON] = [:]
        for account in budget.rows("accounts") { accounts[account.text("id")] = account }
        return download.rows("reviews").map { review in
            let id = review.text("accountId")
            let account = accounts[id]
            return SyncEntry(accountId: id, review: review, name: account?.text("name") ?? review.text("name"), bank: review.text("name"),
                             fresh: review.rows("rows").count { !$0.flag("duplicate") }, quiet: nothingNew(review), error: review.text("error"),
                             bankBalance: review["balance"].isNull ? nil : money(review.long("balance"), currency),
                             bankDate: review.text("balanceDate").isEmpty ? nil : Money.date(review.text("balanceDate")),
                             credit: account?.text("kind") == "credit")
        }
    }
}

private struct LinkRequest: Identifiable {
    var bank: JSON
    var id: String { bank.text("id") }
}

/// Bank connections through SimpleFIN Bridge (Android's BankConnectionsScreen, BankSync.tsx):
/// connect with a setup token, link each bank account to a budget account, then download activity
/// and review it one account at a time. Nothing is added until it's reviewed.
struct BankConnectionsView: View {
    @Environment(BudgetStore.self) private var store
    /// Opens on the connection as it was last read for this budget, while it's read again: the
    /// screen doesn't start on "Checking the connection…" and then rebuild itself each visit.
    @State private var connection = Loaded<JSON>()
    /// Counts the times the connection is asked to be read again (Try again).
    @State private var statusReads = 0
    private var status: JSON? { connection.value }
    /// Work under way has taken a moment: only then is there a spinner, and only then are the
    /// buttons greyed (a second tap waits for the work either way), so a quick check of the
    /// connection on opening doesn't flicker the whole screen.
    @State private var slow = false
    private var looksBusy: Bool { busy && slow }
    @State private var token = ""
    @State private var download: JSON?
    @State private var entries: [SyncEntry] = []
    /// The budget, and its revision, that the downloaded rows were checked against.
    @State private var reviewBudget: JSON = [:]
    @State private var reviewRevision = ""
    /// The revision the last download or check asked about, so a failed check isn't retried forever.
    @State private var attempted = ""
    @State private var busy = false
    @State private var importing = false
    /// The account an import is going into, and what it held before the import.
    @State private var held: (account: String, balance: String)?
    @State private var error: String?
    @State private var notice: String?
    @State private var linking: LinkRequest?
    @State private var unlinking: JSON?
    @State private var confirmDisconnect = false
    // A sync reviews one account at a time; skipped and imported ones are left for later.
    @State private var reviewing = false
    @State private var skipped: Set<String> = []
    @State private var imported: Set<String> = []
    @State private var first: String?
    /// Purchases still without a category, and their page (`NeedsCategoryView`).
    @State private var uncategorized = FilingCounts()
    @State private var filing = false

    init() {}

    private var connected: Bool { status?.flag("connected") ?? false }
    private var credentialStore: String { status?.text("store") ?? "" }
    private var bankAccounts: [JSON] { status?.rows("accounts") ?? [] }
    private var through: String { download?.text("through") ?? "" }

    /// Budget accounts by the SimpleFIN account each is linked to.
    private var linkedAccounts: [String: JSON] {
        var linked: [String: JSON] = [:]
        for account in store.budget?.rows("accounts") ?? [] {
            let id = account["simplefin"].text("id")
            if !id.isEmpty { linked[id] = account }
        }
        return linked
    }

    private var pending: [SyncEntry] {
        let open = entries.filter { !$0.quiet && $0.error.isEmpty && !skipped.contains($0.accountId) && !imported.contains($0.accountId) }
        return open.filter { $0.accountId == first } + open.filter { $0.accountId != first }
    }

    var body: some View {
        AppList {
            Section {
                Text("SimpleFIN Bridge · Nothing is added until you review it.")
                    .font(.subheadline).foregroundStyle(Color.secondary)
                    .listRowBackground(Color.clear)
            }
            if let notice {
                Notice(text: notice, tone: "info").listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            }
            if let error = error ?? connection.error { FormErrorView(message: error) }
            if status == nil {
                if connection.error != nil {
                    Button("Try again") { statusReads += 1 }
                } else if connection.slow {
                    ProgressRow("Checking the connection…")
                }
            } else if !connected {
                connectSection
            } else {
                connectionSection
                accountsSection
            }
            ForEach(messages, id: \.self) { message in
                Notice(text: message, icon: "exclamationmark.triangle.fill").listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            }
            if download != nil { downloadSection }
            if uncategorized.total > 0 && !store.viewOnly {
                Section {
                    Button { filing = true } label: {
                        BankActionRow(title: String(localized: "\(uncategorized.total) transactions need a category", locale: .app),
                                      detail: String(localized: "See what your past purchases suggest, and choose the rest"), symbol: "tag")
                    }
                }
            }
            if connected {
                Section {
                    Button("Disconnect this device", role: .destructive) { confirmDisconnect = true }.disabled(looksBusy)
                }
            }
        }
        .groupedList()
        .navigationTitle("Bank connections")
        .inlineTitle()
        .pageProgress(updating: status != nil && (looksBusy || connection.slow))
        .whenSlow(busy, $slow)
        .loadPage("bank.status", version: statusReads, refresh: .everyVisit, into: $connection) { try await store.service("simplefin_status") }
        .sheet(item: $linking) { request in
            BankLinkSheet(bank: request.bank, linked: linkedAccounts[request.bank.text("id")], accounts: store.budget?.rows("accounts") ?? []) {
                // A changed link changes what a download brings in.
                download = nil
                entries = []
                reviewing = false
            }
        }
        .sheet(isPresented: $reviewing) { reviewSheet }
        .filingCounts($uncategorized, wanted: !store.viewOnly)
        .needsCategorySheet($filing)
        .confirmationDialog("Disconnect SimpleFIN on this device?", isPresented: $confirmDisconnect, titleVisibility: .visible) {
            Button("Disconnect", role: .destructive) { disconnect() }
        } message: {
            Text("Account links and imported transactions stay in your budget. Remove the bank at SimpleFIN Bridge to stop its access.")
        }
        .confirmationDialog(unlinkTitle, isPresented: Binding(get: { unlinking != nil }, set: { if !$0 { unlinking = nil } }),
                            titleVisibility: .visible) {
            Button("Unlink", role: .destructive) {
                if let bank = unlinking { unlink(bank) }
                unlinking = nil
            }
        } message: {
            Text("Its budget account keeps the transactions already imported. Downloads stop bringing in this bank account.")
        }
        .onChange(of: store.revision) { _, now in
            // Sync, Undo or another screen changed the budget: check the downloaded rows again.
            guard download != nil, !busy, now != attempted else { return }
            recheck()
        }
    }

    private var unlinkTitle: Text {
        guard let unlinking else { return Text("Unlink this account?") }
        return Text("Unlink \(unlinking.text("name"))?")
    }

    private var messages: [String] {
        var seen: [String] = []
        for message in (status?["messages"].array ?? []) + (download?["messages"].array ?? []) where !message.string.isEmpty {
            if !seen.contains(message.string) { seen.append(message.string) }
        }
        return seen
    }

    // MARK: Sections

    private var connectSection: some View {
        let available = !(status?["store"].isNull ?? true)
        let keptIn = credentialStore.isEmpty ? String(localized: "this device's credential store") : credentialStore
        return Section {
            if !available {
                Notice(text: String(localized: "Bank sync needs a system credential store, which this device doesn't have."), tone: "negative")
                    .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            }
            SecureField("SimpleFIN setup token", text: $token)
                .autocorrectionDisabled()
            Button { connect() } label: { Label("Connect", systemImage: "link") }
                .disabled(!available || busy || token.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            Button { run { _ = try await store.service("simplefin_open") } } label: { Label("Get a setup token", systemImage: "safari") }
                .disabled(looksBusy)
        } header: {
            Text("Connect your bank")
        } footer: {
            Text("Make a setup token at SimpleFIN Bridge and paste it here. It works once. Your bank login stays with SimpleFIN. The connection is kept in \(keptIn), out of budget backups.")
        }
    }

    private var connectionSection: some View {
        let used = status?.long("requestsToday") ?? 0
        let limit = status?.long("dailyLimit") ?? 0
        let requests = String(localized: "\(used) of \(limit) requests used today", locale: .app)
        let linked = !linkedAccounts.isEmpty
        return Section {
            HStack(spacing: 12) {
                BankRowIcon(symbol: "link", tint: .urPositive)
                VStack(alignment: .leading, spacing: 2) {
                    Text("Connected")
                    Text(requests).font(.footnote).foregroundStyle(Color.secondary)
                }
            }
            Button { downloadActivity() } label: {
                BankActionRow(title: String(localized: "Download activity"),
                              detail: linked ? String(localized: "From every linked account, then review one account at a time") : String(localized: "Link a budget account first"),
                              symbol: "icloud.and.arrow.down")
            }
            .disabled(looksBusy || !linked)
            Button { run { show(try await store.service("simplefin_accounts")) } } label: {
                BankActionRow(title: String(localized: "Refresh accounts"), detail: String(localized: "Lists your bank accounts and balances again. Uses one request."),
                              symbol: "arrow.clockwise")
            }
            .disabled(looksBusy)
        } footer: {
            Text("Each download uses one request for every 45 days of history it brings in.")
        }
    }

    @ViewBuilder private var accountsSection: some View {
        let linked = linkedAccounts
        if bankAccounts.isEmpty {
            Section {
                Text("SimpleFIN hasn't listed your accounts yet.").foregroundStyle(Color.secondary)
                Button("List my accounts") { run { show(try await store.service("simplefin_accounts")) } }.disabled(looksBusy)
            } header: {
                Text("Bank accounts")
            }
        } else {
            Section {
                ForEach(bankAccounts, id: \.idText) { bank in
                    let account = linked[bank.text("id")]
                    Button { linking = LinkRequest(bank: bank) } label: { bankRow(bank, linked: account) }
                        .disabled(looksBusy)
                        .swipeActions(edge: .trailing) {
                            if account != nil {
                                Button("Unlink", role: .destructive) { unlinking = bank }
                            }
                        }
                        .contextMenu {
                            Button { linking = LinkRequest(bank: bank) } label: {
                                Label(account == nil ? "Link to a budget account" : "Change link", systemImage: "link")
                            }
                            if account != nil {
                                Button(role: .destructive) { unlinking = bank } label: { Label("Unlink", systemImage: "minus.circle") }
                            }
                        }
                }
            } header: {
                Text("Bank accounts")
            } footer: {
                Text("Tap one to link it to a budget account.")
            }
        }
    }

    private func bankRow(_ bank: JSON, linked: JSON?) -> some View {
        let subtitle = ImportsText.line([bank.text("org").isEmpty ? nil : bank.text("org"), linkText(linked)].compactMap { $0 })
        return HStack(spacing: 12) {
            BankRowIcon(symbol: "building.columns", tint: linked == nil ? .secondary : .urAccent)
            VStack(alignment: .leading, spacing: 2) {
                Text(bank.text("name")).foregroundStyle(Color.primary)
                Text(subtitle).font(.footnote).foregroundStyle(Color.secondary)
            }
            Spacer(minLength: 8)
            if !bank["balance"].isNull {
                Text(amounts: money(bank.long("balance"), bank.text("currency").isEmpty ? store.currency : bank.text("currency")))
                    .monospacedDigit().foregroundStyle(bank.long("balance") < 0 && !AmountPrivacy.shared.hidden ? Color.urNegative : .primary)
            }
        }
    }

    /// "Linked to Checking · Last sync 2026-10-01", or "Not linked".
    private func linkText(_ linked: JSON?) -> String {
        guard let linked else { return String(localized: "Not linked") }
        let name = linked.text("name")
        let lastSync = linked["simplefin"].text("lastSync")
        guard !lastSync.isEmpty else { return String(localized: "Linked to \(name) · Last sync never") }
        let date = Money.date(lastSync)
        return String(localized: "Linked to \(name) · Last sync \(date)")
    }

    private var downloadSection: some View {
        Section {
            ForEach(entries) { entry in
                let open = !entry.quiet && entry.error.isEmpty && !imported.contains(entry.accountId)
                if open {
                    Button {
                        skipped.remove(entry.accountId)
                        first = entry.accountId
                        notice = nil
                        reviewing = true
                    } label: { entryRow(entry, open: true) }
                    .disabled(looksBusy)
                } else {
                    entryRow(entry, open: false)
                }
            }
            if !pending.isEmpty && !reviewing {
                Button {
                    first = nil
                    reviewing = true
                } label: {
                    Text("Review \(pending.count) accounts")
                        .fontWeight(.semibold).frame(maxWidth: .infinity)
                }
                .disabled(looksBusy)
            }
        } header: {
            Text("Downloaded activity")
        } footer: {
            Text("Through \(Money.date(through)) · \(download?.long("requestsToday") ?? 0) of \(download?.long("dailyLimit") ?? 0) requests today")
        }
    }

    private func entryRow(_ entry: SyncEntry, open: Bool) -> some View {
        let tint: Color = !entry.error.isEmpty ? .urNegative : open ? .urAccent : .urPositive
        return HStack(spacing: 12) {
            BankRowIcon(symbol: !entry.error.isEmpty ? "exclamationmark.triangle" : open ? "checklist" : "checkmark", tint: tint)
            VStack(alignment: .leading, spacing: 2) {
                Text(entry.name).foregroundStyle(Color.primary)
                Text(entryDetail(entry)).font(.footnote).foregroundStyle(Color.secondary)
            }
            Spacer(minLength: 0)
            if open { Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.urTertiary) }
        }
    }

    /// Where a downloaded account is up to, and the bank's balance: "3 new to review · Bank balance 120.00 SAR on 2026-10-21".
    private func entryDetail(_ entry: SyncEntry) -> String {
        let state: String
        let fresh = entry.fresh
        if !entry.error.isEmpty { state = entry.error }
        else if imported.contains(entry.accountId) { state = String(localized: "Reviewed") }
        else if entry.quiet { state = String(localized: "Up to date") }
        else if skipped.contains(entry.accountId) { state = String(localized: "Skipped for now · \(fresh) new", locale: .app) }
        else { state = String(localized: "\(fresh) new to review", locale: .app) }
        guard let amount = entry.bankBalance else { return state }
        let balance: String
        if let date = entry.bankDate { balance = String(localized: "Bank balance \(amount) on \(date)") }
        else { balance = String(localized: "Bank balance \(amount)") }
        return ImportsText.line([state, balance])
    }

    @ViewBuilder private var reviewSheet: some View {
        NavigationStack {
            // A quick check of the rows again (the budget changed) leaves the review where it is.
            if let current = pending.first, !looksBusy || importing {
                BankSyncReview(entry: current, through: through, budget: reviewBudget, after: pending.count - 1,
                               ours: ourBalance(current.accountId), importing: importing, error: error, notice: notice,
                               onCancel: { reviewing = false },
                               onSkip: {
                                   skipped.insert(current.accountId)
                                   if first == current.accountId { first = nil }
                                   if pending.isEmpty { reviewing = false }
                               },
                               onImport: { choices, count in importAccount(current, choices: choices, count: count) })
                    .id("\(current.accountId):\(reviewRevision)")
            } else {
                Group {
                    if busy {
                        if slow {
                            ProgressRow("Checking matches…").frame(maxWidth: .infinity, maxHeight: .infinity)
                        }
                    } else {
                        EmptyState(title: String(localized: "Nothing left to review"),
                                   detail: error ?? String(localized: "Every downloaded account is reviewed or skipped."), symbol: "checkmark.circle")
                    }
                }
                .navigationTitle("Review bank activity")
                .inlineTitle()
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { reviewing = false } } }
            }
        }
        .interactiveDismissDisabled(busy)
    }

    private func ourBalance(_ id: String) -> String {
        if let held, held.account == id { return held.balance }
        let summary = store.summary?.rows("accounts").first { $0.text("id") == id }
        return money(summary?.long("balance") ?? store.budget?.row("accounts", id: id)?.long("openingBalance") ?? 0, store.currency)
    }

    // MARK: Actions

    /// Runs one connection action at a time, with its error on the screen. Afterwards, if the
    /// budget changed meanwhile (sync, Undo), the downloaded rows are checked again.
    private func run(importing: Bool = false, recheckAfter: Bool = true, _ work: @escaping @MainActor () async throws -> Void) {
        guard !busy else { return }
        busy = true
        self.importing = importing
        error = nil
        Task {
            do { try await work() } catch { self.error = error.localizedDescription }
            busy = false
            self.importing = false
            if recheckAfter, download != nil, store.revision != attempted { recheck() }
        }
    }

    private func recheck() {
        run(recheckAfter: false) {
            try await sync(refresh: false)
            notice = checkedAgain
            if pending.isEmpty { reviewing = false }
        }
    }

    /// The connection as an action brought it back, moving the screen to it.
    private func show(_ next: JSON) {
        withAnimation(.snappy) { connection.put(next) }
    }

    private func connect() {
        let pasted = token.trimmingCharacters(in: .whitespacesAndNewlines)
        token = ""
        run { show(try await store.service("simplefin_connect", ["token": .string(pasted)])) }
    }

    private func disconnect() {
        run {
            show(try await store.service("simplefin_disconnect"))
            BankReviewDraft.clear()
            download = nil
            entries = []
            reviewing = false
        }
    }

    private func unlink(_ bank: JSON) {
        let bankId = bank.text("id")
        download = nil
        entries = []
        store.workflow(["type": "unlinkBank", "bankId": .string(bankId)])
    }

    /// Downloads the activity of every linked account (one request per 45 days needed) and checks
    /// it against the budget. `refresh: false` checks the last download again, with no request.
    private func sync(refresh: Bool) async throws {
        let revision = store.revision
        let budget = store.budget ?? [:]
        attempted = revision
        let result = try await store.service("simplefin_sync", ["refresh": .bool(refresh), "expectedToken": .string(revision)])
        // The download also lists the accounts again, with today's request count. Read before the
        // rows are taken, so that nothing is waited for between them and the end of the work that
        // asked for them: a review is never up on new rows while its Import is still refused.
        let listed = try? await store.service("simplefin_status")
        guard store.revision == revision else {
            throw AppError(String(localized: "The budget changed while downloading. Refresh the bank review before importing."))
        }
        download = result
        reviewBudget = budget
        reviewRevision = revision
        entries = SyncEntry.all(result, budget: budget)
        if let listed { show(listed) }
    }

    private func downloadActivity() {
        skipped = []
        imported = []
        first = nil
        reviewing = false
        notice = nil
        run {
            do {
                try await sync(refresh: true)
            } catch {
                // The budget changed while the download ran (a sync from another device, a bill
                // falling due). What was downloaded is kept, so it's checked against the budget as
                // it is now: asked for again, it would use the day's requests a second time.
                guard store.revision != attempted else { throw error }
                try await sync(refresh: false)
            }
            // What a brokerage sends of its holdings goes in with the sync, with nothing to review; the
            // download is then checked again against the budget that has them. If that can't be saved
            // now, the bank's rows are still reviewed, and the next sync brings the holdings.
            if download?.rows("reviews").contains(where: { $0.long("holdings") > 0 }) == true,
               (try? await store.edit("simplefin_holdings")) != nil {
                try await sync(refresh: false)
            }
            guard let download else { return }
            let through = download.text("through")
            // Accounts with nothing new are recorded as checked through the download, one import each
            // with no rows; ones already marked are left alone, so a quiet sync adds no empty undo step.
            let quiet = download.rows("reviews").filter {
                nothingNew($0) && store.budget?.row("accounts", id: $0.text("accountId"))?["simplefin"].text("lastSync") != through
            }.map { $0.text("accountId") }
            if !quiet.isEmpty {
                for id in quiet {
                    try await store.edit("simplefin_import", ["account": .string(id), "through": .string(through), "choices": [],
                                                                       "expectedToken": .string(store.revision)])
                }
                try await sync(refresh: false)
            }
            if !pending.isEmpty {
                reviewing = true
            } else if entries.allSatisfy({ $0.error.isEmpty }) {
                notice = String(localized: "Nothing new to import.")
            }
        }
    }

    private func importAccount(_ entry: SyncEntry, choices: JSON, count: Int) {
        let through = through
        let revision = reviewRevision
        run(importing: true) {
            let before = store.budget ?? [:]
            // The account's review stays up until the import is done with, saying what the
            // account held before it and not the balance the import has just changed.
            held = (account: entry.accountId, balance: ourBalance(entry.accountId))
            defer { held = nil }
            // One that changes protected entries is reviewed first (F05); declined, nothing is saved.
            try await store.edit("simplefin_import", ["account": .string(entry.accountId), "through": .string(through), "choices": choices,
                                                               "expectedToken": .string(revision)])
            BankReviewDraft.remove(entry.review.text("draftKey"))
            let name = entry.name
            let date = Money.date(through)
            // The message offers the assistant for the ones that came in with no category.
            var offer: ToastAction?
            if count > 0 {
                let after = store.budget ?? [:]
                let fresh = await Task.detached(priority: .userInitiated) { AssistantStart.uncategorized(before: before, after: after) }.value
                offer = AssistantStart.offer(fresh)
            }
            store.showToast(count > 0 ? String(localized: "Imported \(count) transactions into \(name). They're waiting for your approval.", locale: .app)
                                      : String(localized: "\(name) is checked through \(date)."), undo: true, offer: offer)
            // The other accounts' rows are checked against the budget with this import in it. This
            // account's review stays up meanwhile, still importing, and gives way to the next
            // account's in the pass that brings the new rows. Shown any sooner, the next review
            // was built on rows about to be replaced, its Import doing nothing, then built again.
            do {
                try await sync(refresh: false)
            } catch {
                finish(entry.accountId)
                throw error
            }
            finish(entry.accountId)
            if pending.isEmpty { reviewing = false }
        }
    }

    /// An account that has been imported leaves the ones still to review.
    private func finish(_ account: String) {
        imported.insert(account)
        if first == account { first = nil }
    }
}

// MARK: Rows

private struct BankRowIcon: View {
    var symbol: String
    var tint: Color

    var body: some View {
        Image(systemName: symbol)
            .font(.system(size: 15, weight: .semibold))
            .foregroundStyle(tint)
            .frame(width: 34, height: 34)
            .background(tint.opacity(0.14), in: Circle())
            .accessibilityHidden(true)
    }
}

private struct BankActionRow: View {
    var title: String
    var detail: String
    var symbol: String

    var body: some View {
        HStack(spacing: 12) {
            BankRowIcon(symbol: symbol, tint: .urAccent)
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                Text(detail).font(.footnote).foregroundStyle(Color.secondary)
            }
        }
    }
}

// MARK: Linking

private enum LinkRoute: Hashable { case account }

/// Which budget account a SimpleFIN account fills, from which day, and whether its signs are
/// reversed. The account can be a new one, which starts at the balance the bank's own balance
/// and activity give it: seen first, and added together with its link.
private struct BankLinkSheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var bank: JSON
    var onChange: () -> Void
    @State private var account: String
    @State private var from: String
    @State private var flip: Bool
    @State private var error: String?
    @State private var confirmUnlink = false
    @State private var route: [LinkRoute] = []
    /// A new account is added for it, rather than one the budget has.
    @State private var creating = false
    @State private var type = "checking"
    /// The next download goes further back than the last one did.
    @State private var older = false
    @State private var preview: JSON?
    @State private var previewRevision = ""
    @State private var busy = false
    @State private var edits = FormEdits()

    /// `linked` is the budget account the bank account fills now, when one does: the form is on
    /// its link from the first frame. Filled in as the sheet appeared, it was drawn unlinked and
    /// then again with the link, while it rose. One that isn't linked opens on the account of the
    /// same name (`accounts`: the budget's), when there's just one.
    init(bank: JSON, linked: JSON?, accounts: [JSON], onChange: @escaping () -> Void) {
        self.bank = bank
        self.onChange = onChange
        let start = BankLinkStart(linked: linked, today: Dates.today, name: bank.text("name"), accounts: accounts)
        _account = State(initialValue: start.account)
        _from = State(initialValue: start.from)
        _flip = State(initialValue: start.flip)
    }

    private var bankId: String { bank.text("id") }
    private var existing: JSON? { store.budget?.rows("accounts").first { $0["simplefin"].text("id") == bankId } }
    /// Each 45 days of history is a request of its own.
    private var requests: Int { 1 + (1...8).filter { Dates.addDays(Dates.today, -45 * $0) >= from }.count }
    private var ready: Bool { creating ? preview.map { !$0["openingBalance"].isNull } ?? false : !account.isEmpty }

    var body: some View {
        let budget = store.budget ?? [:]
        let chosen = budget.row("accounts", id: account)
        let otherLink = chosen.map { $0["simplefin"].text("id") }.flatMap { $0.isEmpty || $0 == bankId ? nil : $0 }
        let lastSync = !creating && chosen?.text("id") == existing?.text("id") ? existing?["simplefin"].text("lastSync") ?? "" : ""
        let today = Dates.today
        NavigationStack(path: $route) {
            CompactForm {
                Section {
                    LabeledContent("Bank", value: bank.text("org").isEmpty ? "SimpleFIN" : bank.text("org"))
                    if !bank["balance"].isNull {
                        LabeledContent { Text(amounts: money(bank.long("balance"), bank.text("currency").isEmpty ? store.currency : bank.text("currency"))) } label: { Text("Balance") }
                    }
                }
                Section {
                    if existing == nil {
                        Picker("Budget account", selection: $creating.animation(.snappy)) {
                            Text("An account you have").tag(false)
                            Text("New account").tag(true)
                        }
                        .pickerStyle(.segmented).labelsHidden()
                    }
                    if creating {
                        Picker("Account type", selection: $type) {
                            Text("Checking").tag("checking")
                            Text("Savings").tag("savings")
                            Text("Credit card").tag("creditCard")
                        }
                    } else {
                        NavigationLink(value: LinkRoute.account) {
                            LabeledContent("Budget account", value: chosen?.text("name") ?? String(localized: "Choose"))
                        }
                    }
                } footer: {
                    if otherLink != nil && !creating { Text("\(chosen?.text("name") ?? "") is linked to another bank account now. Linking it here replaces that link.") }
                }
                Section {
                    if !lastSync.isEmpty { Toggle("Check older activity", isOn: $older.animation(.snappy)) }
                    if lastSync.isEmpty || older {
                        DayField(iso: $from, earliest: Dates.addDays(today, -365), latest: today) { Text("First import from") }
                    }
                    Toggle("Purchases arrive as money in", isOn: $flip)
                } footer: {
                    Text(footer(lastSync: lastSync))
                }
                if creating { previewSection }
                if existing != nil {
                    Section {
                        Button("Unlink account", role: .destructive) { confirmUnlink = true }
                    }
                }
                if let error { FormErrorView(message: error) }
            }
            .disabled(busy)
            // What was seen no longer holds once what it was asked with changes.
            .onChange(of: from) { preview = nil }
            .onChange(of: flip) { preview = nil }
            .onChange(of: store.revision) { preview = nil }
            .onChange(of: older) {
                guard let first = existing?["simplefin"].text("from"), Dates.day(first) != nil else { return }
                from = older ? max(Dates.addDays(first, -30), Dates.addDays(today, -365)) : first
            }
            .navigationTitle("Link \(bank.text("name"))")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits, saving: busy) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button(creating ? "Add account" : "Save") { save() }.fontWeight(.semibold).disabled(busy || !ready)
                }
            }
            .navigationDestination(for: LinkRoute.self) { _ in
                AccountPicker(selected: account) { id in
                    account = id
                    route.removeAll()
                }
            }
            .confirmationDialog("Unlink \(bank.text("name"))?", isPresented: $confirmUnlink, titleVisibility: .visible) {
                Button("Unlink", role: .destructive) { unlink() }
            } message: {
                Text("Its budget account keeps the transactions already imported. Downloads stop bringing in this bank account.")
            }
        }
        .notingEdits(edits, ["account": .string(account), "from": .string(from), "flip": .bool(flip), "creating": .bool(creating), "type": .string(type), "older": .bool(older)])
        .asksBeforeDiscarding(edits, saving: busy)
        // A new account needs the room: what it starts at is the last thing on the form.
        .sheetDetents(creating ? [.large] : [.medium, .large])
    }

    /// What the new account will start at, and its latest transaction, which shows whether the
    /// bank's signs are the right way round. Asked for, as each look uses requests.
    private var previewSection: some View {
        Section {
            if let preview {
                if preview["openingBalance"].isNull {
                    Label("Balance unavailable. Create the account manually or try again.", systemImage: "exclamationmark.triangle.fill")
                        .font(.subheadline).foregroundStyle(Color.urWarning)
                } else {
                    let opening = preview.long("openingBalance")
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Estimated opening balance").font(.footnote).foregroundStyle(Color.secondary)
                        Text(amounts: money(opening, store.currency)).font(.title2.weight(.bold)).monospacedDigit()
                            .foregroundStyle(opening < 0 && !AmountPrivacy.shared.hidden ? Color.urNegative : .primary)
                    }
                    .accessibilityElement(children: .combine)
                }
                if !preview["amount"].isNull {
                    LabeledContent {
                        Text(amounts: money(preview.long("amount"), store.currency)).monospacedDigit()
                    } label: {
                        Text("Latest: \(preview.text("example"))").lineLimit(2)
                    }
                }
            }
            if preview.map({ $0["openingBalance"].isNull }) ?? true {
                Button { loadPreview() } label: {
                    SlowSpinner(busy: busy) {
                        Label(preview == nil ? "Preview" : "Try again", systemImage: preview == nil ? "eye" : "arrow.clockwise")
                    }
                }
            }
        } footer: {
            if preview == nil {
                Text([String(localized: "See the opening balance before anything is added."), String(localized: "Uses \(requests) requests to SimpleFIN.", locale: .app)].joined(separator: " "))
            }
        }
    }

    private func footer(lastSync: String) -> String {
        if older { return String(localized: "The next sync goes back to this day. Transactions already in your budget are skipped.") }
        var parts = [String(localized: "Reverse the signs for a card whose purchases arrive as money in.")]
        if lastSync.isEmpty {
            parts.insert(String(localized: "Up to one year of history, downloaded in 45-day windows. Each window uses one request."), at: 0)
        } else {
            let date = Money.date(lastSync)
            parts.insert(String(localized: "Synced through \(date); the next download starts a week before that."), at: 0)
        }
        return parts.joined(separator: " ")
    }

    private func loadPreview() {
        busy = true
        error = nil
        let revision = store.revision, day = from, reversed = flip
        let input: JSON = ["id": .string(bankId), "from": .string(day), "flipSigns": .bool(reversed)]
        Task {
            defer { busy = false }
            do {
                let result = try await store.service("simplefin_preview", input)
                guard store.revision == revision, from == day, flip == reversed else { return }
                previewRevision = revision
                withAnimation(.snappy) { preview = result }
            } catch { self.error = error.localizedDescription }
        }
    }

    private func save() {
        attempt($error) {
            guard Dates.day(from) != nil, from <= Dates.today else { throw AppError(String(localized: "Choose today or an earlier date.")) }
            let currency = bank.text("currency")
            guard currency.isEmpty || currency == store.currency else { throw AppError(String(localized: "This bank account uses a different currency.")) }
            let id = creating ? UUID().uuidString : account
            let link: JSON = ["type": "setBankLink", "accountId": .string(id), "bankId": .string(bankId),
                              "name": .string(bank.text("name")), "org": .string(bank.text("org")),
                              "from": .string(from), "flipSigns": .bool(flip), "backfill": .bool(older && !creating), "requireUnlinked": .bool(creating)]
            var steps: [(String, JSON)] = []
            if creating {
                guard let preview, !preview["openingBalance"].isNull, previewRevision == store.revision else { return }
                let record: JSON = ["id": .string(id), "name": .string(bank.text("name")),
                                    "accountType": .string(type), "balance": preview["openingBalance"]]
                steps.append(("accountCreate", record))
            }
            // The same account staying linked keeps its last sync, so the next download continues
            // from there; another account linked to this bank account is unlinked.
            steps.append(("workflow", ["action": link]))
            busy = true
            Task {
                defer { busy = false }
                do {
                    try await store.committing(steps)
                    onChange()
                    dismiss()
                } catch { self.error = error.localizedDescription }
            }
        }
    }

    private func unlink() {
        store.workflow(["type": "unlinkBank", "bankId": .string(bankId)])
        onChange()
        dismiss()
    }
}

// MARK: Review

/// One account's downloaded rows (BankSync.tsx): what each does, the bank's balance beside
/// UrBudget's, and Skip this account to come back to it later.
private struct BankSyncReview: View {
    var entry: SyncEntry
    var through: String
    var budget: JSON
    var after: Int
    var ours: String
    var importing: Bool
    var error: String?
    var notice: String?
    var onCancel: () -> Void
    var onSkip: () -> Void
    var onImport: (JSON, Int) -> Void
    @State private var rows: [BankReviewRow]?
    @State private var summary: BankReviewSummary?
    @AppStorage(Filing.preference) private var filingMode = "smart"
    @State private var filingFor: FilingAsk?
    @State private var categoryPicks: [Int:JSON] = [:]
    @State private var decisions: [Int: String] = [:]
    @State private var restored = false
    @State private var problem: String?
    /// The matches have taken a moment to check: only then is there a spinner.
    @State private var slow = false

    var body: some View {
        let counts = rows.map { BankReview.counts($0, decisions) } ?? (importing: 0, undecided: 0)
        AppList {
            headerSection
            if restored {
                Notice(text: String(localized: "Your earlier choices are back."), tone: "info", icon: "arrow.uturn.backward")
                    .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            }
            if let notice {
                Notice(text: notice, tone: "info").listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            }
            if let message = error ?? problem { FormErrorView(message: message) }
            if let summary {
                if summary.allIn && entry.credit {
                    Notice(text: String(localized: "Every new row from this card came in as money in. If these are purchases, the bank sends signs the other way round: turn on “Purchases arrive as money in” for its link."),
                           icon: "arrow.up.arrow.down")
                        .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
                }
                BankReviewNotes(summary: summary, undecided: counts.undecided)
            }
            if let rows {
                if rows.isEmpty {
                    Section {
                        Text("No new transactions. Confirm to record the account as checked through \(Money.date(through)).").foregroundStyle(Color.secondary)
                    }
                } else {
                    if rows.contains(where: { $0.source.has("filing") }) { Section { SuggestCategoriesToggle().disabled(importing) } }
                    Section {
                        BankReviewRows(rows: rows, decisions: $decisions, enabled: !importing, filing: $categoryPicks, asking: $filingFor)
                    } header: {
                        BankReviewHeader(rows: rows, decisions: $decisions, undecided: counts.undecided, enabled: !importing)
                    } footer: {
                        Text(BankReview.matchingNote)
                    }
                }
            } else if problem == nil {
                if slow { ProgressRow("Checking matches…") }
            }
        }
        .groupedList()
        .filingPicker($filingFor) { ask, pick in if let index = Int(ask.id) { categoryPicks[index] = pick } }
        .navigationTitle("Review bank activity")
        .inlineTitle()
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel", action: onCancel).disabled(importing) }
            ToolbarItem(placement: .confirmationAction) {
                SlowSpinner(busy: importing) {
                    Button(counts.importing > 0 ? "Import \(counts.importing)" : "Mark checked") { submit(count: counts.importing) }
                        .fontWeight(.semibold)
                        .disabled(rows == nil || counts.undecided > 0 || !entry.error.isEmpty)
                }
            }
            ToolbarItem(placement: .bottomBarItems) {
                Button("Skip this account", action: onSkip).disabled(importing)
            }
        }
        .task { await prepare() }
        .onChange(of: decisions) { saveDraft() }
        .onChange(of: categoryPicks) { saveDraft() }
        .whenSlow(rows == nil && problem == nil, $slow)
    }

    private func saveDraft() {
        guard rows != nil, !importing else { return }
        BankReviewDraft.save(entry.review.text("draftKey"), decisions, categoryPicks)
    }

    private var headerSection: some View {
        let parts = [summary.map(BankReview.countsText), after > 0 ? String(localized: "\(after) more after this", locale: .app) : nil].compactMap { $0 }
        let details = parts.isEmpty ? String(localized: "Checking matches…") : ImportsText.line(parts)
        return Section {
            VStack(alignment: .leading, spacing: 2) {
                Text("\(entry.bank.isEmpty ? "SimpleFIN" : entry.bank) into \(entry.name)").font(.headline)
                Text(details).font(.footnote).foregroundStyle(Color.secondary)
            }
            HStack(alignment: .top) {
                Figure(label: bankLabel, value: entry.bankBalance ?? String(localized: "Not sent"))
                Spacer(minLength: 12)
                Figure(label: String(localized: "UrBudget, before this import"), value: ours, alignment: .trailing)
            }
        }
    }

    private var bankLabel: String {
        guard let date = entry.bankDate else { return String(localized: "At the bank") }
        return String(localized: "At the bank on \(date)")
    }

    private func prepare() async {
        let review = entry.review
        let budget = budget
        do {
            let prepared = try await Task.detached(priority: .userInitiated) {
                try BankReview.prepare(rows: review.rows("rows"), budget: budget, allowIdlessDuplicate: false, candidateSets: review["candidateSets"].array)
            }.value
            if let draft = BankReviewDraft.load(review.text("draftKey")) {
                for item in draft.rows("choices") {
                    let i = Int(item.long("index"))
                    guard prepared.indices.contains(i) else { continue }
                    if !item.text("action").isEmpty { decisions[i] = item.text("action") }
                    if item["pick"].isObject { categoryPicks[i] = item["pick"] }
                }
                restored = !decisions.isEmpty || !categoryPicks.isEmpty
            }
            rows = prepared
            summary = BankReview.summarize(prepared)
        } catch is CancellationError {
        } catch {
            problem = error.localizedDescription
        }
    }

    private func submit(count: Int) {
        guard let rows else { return }
        let mode = filingMode, picks = categoryPicks
        let selected = decisions
        Task {
            let choices = await Task.detached(priority: .userInitiated) { BankReview.choices(rows, selected, allowIdlessDuplicate: false, mode: mode, categories: picks) }.value
            onImport(choices, count)
        }
    }
}

// Only sparse row decisions and category IDs. No payees, balances, credentials or raw rows.
private enum BankReviewDraft {
    static let key = "simplefin.review.1"
    static let defaults = UserDefaults.standard
    static var now: Int64 { Int64(Date().timeIntervalSince1970) }
    static var recent: [JSON] {
        guard let data = defaults.data(forKey: key), let rows = try? JSON.parse(data) else { return [] }
        return rows.array.filter { now - $0.long("at") < 604800 }
    }
    static func load(_ id: String) -> JSON? { recent.first { $0.text("key") == id && id.count == 64 } }
    static func clear() { defaults.removeObject(forKey: key) }
    static func remove(_ id: String) {
        defaults.set(JSON.array(recent.filter { $0.text("key") != id }).data(), forKey: key)
    }
    static func save(_ id: String, _ decisions: [Int:String], _ picks: [Int:JSON]) {
        guard id.count == 64 else { return }
        let choices = Set(decisions.keys).union(picks.keys).map { i -> JSON in
            ["index": .int(Int64(i)), "action": .string(decisions[i] ?? ""), "pick": picks[i] ?? .null]
        }
        guard !choices.isEmpty else { remove(id); return }
        let item: JSON = ["key": .string(id), "at": .int(now), "choices": .array(choices)]
        defaults.set(JSON.array([item] + recent.filter { $0.text("key") != id }.prefix(7)).data(), forKey: key)
    }
}
