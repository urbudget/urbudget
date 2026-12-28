import SwiftUI

/// What a sharing request sends: the scope the person saw when they chose it, and the one thing
/// they typed that it needs. Never attach an invitation to an unrelated operation.
func householdRequest(_ request: JSON, account: String, recipient: String = "", code: String = "") -> JSON {
    var params = request
    params["forEmail"] = .string(account)
    switch request.text("action") {
    case "invite": params["email"] = .string(recipient.trimmingCharacters(in: .whitespacesAndNewlines))
    case "preview", "decline", "accept": params["invitation"] = .string(code.trimmingCharacters(in: .whitespacesAndNewlines))
    default: break
    }
    return params
}

/// Something sharing can do now, in the engine's words (sharing/panel.rs). Without a question it
/// is done at once; with one it is asked about first, `detail` saying what follows from it.
struct SharingAction: Equatable {
    let label: String
    let detail: String
    let question: String
    let destructive: Bool
    let request: JSON

    init(_ value: JSON) {
        label = value.text("label")
        detail = value.text("detail")
        question = value.text("confirm")
        destructive = value.flag("destructive")
        request = value["request"]
    }

    var name: String { request.text("action") }
    var role: String { request.text("role") }

    var symbol: String {
        switch name {
        case "leave": return "rectangle.portrait.and.arrow.right"
        case "remove": return "person.badge.minus"
        case "offer": return "key"
        case "consent": return "checkmark.circle"
        case "cancel": return "xmark.circle"
        case "restore": return "arrow.uturn.backward"
        default: return "person.2"
        }
    }
}

/// Someone in a shared budget, or invited to it.
struct SharedPerson: Identifiable, Equatable {
    let id: String
    let role: String
    /// The role in words, and what it lets them do.
    let info: String
    let about: String
    /// "Invited", "Joining": they aren't in yet.
    let tag: String
    let note: String
    let actions: [SharingAction]

    init(_ value: JSON) {
        id = value.text("title")
        role = value.text("role")
        info = value.text("info")
        about = value.text("about")
        tag = value.text("tag")
        note = value.text("note")
        actions = value["actions"].array.map(SharingAction.init)
    }

    var changeRole: SharingAction? { actions.first { $0.name == "role" } }
    var show: SharingAction? { actions.first { $0.name == "code" } }
    /// The rest, behind the ⋯ button.
    var others: [SharingAction] { actions.filter { !["role", "code"].contains($0.name) } }
}

/// A budget that is shared, or that could be.
struct SharedBudget: Identifiable, Equatable {
    let id: String
    /// Its entry in the budget library, once it's on this device.
    let entry: String
    let title: String
    let shared: Bool
    let mine: Bool
    let summary: String
    let info: String
    let about: String
    let note: String
    let actions: [SharingAction]
    let people: [SharedPerson]
    let needsPlan: Bool

    init(_ value: JSON) {
        needsPlan = value.flag("needsPlan")
        entry = value.text("id")
        id = value.text("uid").isEmpty ? entry : value.text("uid")
        title = value.text("title")
        shared = value.flag("shared")
        mine = value.text("role") == "owner"
        info = value.text("info")
        summary = [value.text("info"), value.text("summary")].filter { !$0.isEmpty }.joined(separator: " · ")
        about = value.text("about")
        note = value.text("note")
        actions = value["actions"].array.map(SharingAction.init)
        people = value["people"].array.map(SharedPerson.init)
    }

    /// One per role someone can be invited with; none while nobody can be.
    var invites: [SharingAction] { actions.filter { $0.name == "invite" } }
    var share: SharingAction? { actions.first { $0.name == "promote" } }
    var others: [SharingAction] { actions.filter { !["invite", "promote"].contains($0.name) } }
}

/// An invitation to pass on. It holds a secret, so it is only ever in a sheet's state.
struct SharingInvitation: Equatable {
    let person: String
    let message: String
    let notice: String
    let qr: QRModules?

    init?(_ reply: JSON) {
        guard !reply.text("invitation").isEmpty else { return nil }
        person = reply.text("person")
        message = reply.text("message")
        notice = reply.text("notice")
        qr = QRModules(reply["qr"])
    }
}

/// Budgets shared with other people: who is in each, inviting them, and joining someone else's.
struct SharedBudgetsView: View {
    @Environment(BudgetStore.self) private var store
    @Environment(SyncCoordinator.self) private var sync
    @Environment(\.dismiss) private var dismiss

    @State private var panel = Loaded<JSON>()
    @State private var reads = 0
    @State private var busy = false
    @State private var slowBusy = false
    @State private var error: String?
    @State private var asking: Question?
    @State private var sheet: Opened?
    /// They've just joined a budget, which may still be on its way here.
    @State private var joined: Bool

    private let focus: String
    init(joined: Bool = false, focus: String = "") { self.focus = focus; _joined = State(initialValue: joined) }

    /// A question under way, and what a yes does.
    private struct Question {
        var action: SharingAction
        var run: () -> Void
    }
    private enum Opened: Identifiable {
        case invite(SharedBudget), show(SharingInvitation), join
        var id: String {
            switch self {
            case .invite(let budget): return "invite \(budget.id)"
            case .show(let invitation): return "show \(invitation.person)"
            case .join: return "join"
            }
        }
    }

    private var account: String { sync.status?.text("email") ?? "" }
    private var rows: [SharedBudget] { panel.value?["rows"].array.map(SharedBudget.init) ?? [] }

    var body: some View {
        let rows = rows.sorted { !focus.isEmpty && $0.entry == focus && $1.entry != focus }
        let shared = rows.filter(\.shared), shareable = rows.filter { !$0.shared }
        CompactForm {
            if let error { FormErrorView(message: error) }
            if joined && shared.contains(where: { !$0.mine && $0.entry.isEmpty }) {
                Notice(text: String(localized: "You've joined. The budget opens here once its owner's device has synced."), tone: "info", icon: "person.2.fill")
                    .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            }
            if shared.isEmpty {
                Section {
                    Text("Budget together with people you trust. Shared budgets stay end-to-end encrypted, and only the owner needs a Sync plan.")
                        .font(.subheadline).foregroundStyle(Color.secondary)
                        .listRowBackground(Color.clear)
                }
            }
            if let notice = panel.value?.text("notice"), !notice.isEmpty {
                Notice(text: notice, tone: "info").listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            }
            if let failed = panel.error {
                Section {
                    FormErrorView(message: failed)
                    Button("Try again") { reads += 1 }
                }
            }
            ForEach(shared) { budget in budgetSection(budget) }
            if let value = panel.value {
                Section {
                    if !shareable.isEmpty { shareMenu(shareable) }
                    if !value.text("join").isEmpty {
                        Button { error = nil; sheet = .join } label: { Label("Join a budget", systemImage: "envelope.open") }
                    }
                }
            }
        }
        .disabled(slowBusy)
        .allowsHitTesting(!busy)
        .navigationTitle("Shared budgets")
        .inlineTitle()
        .pageProgress(updating: busy && slowBusy || panel.slow && panel.value != nil, starting: panel.slow && panel.waiting)
        .whenSlow(busy, $slowBusy)
        // Read again after each sync pass: what others did (joined, left) shows without asking.
        .loadPage("sync.shared", scope: account, version: "\(sync.unlocked)|\(reads)|\(sync.lastReport?.text("at") ?? "")",
                  refresh: .everyVisit, into: $panel) { [account] in
            guard !account.isEmpty else { throw CancellationError() }
            return try await store.service("sync_household", ["forEmail": .string(account)])
        }
        .refreshable { _ = try? await sync.syncNow(); reads += 1 }
        // An alert, not a confirmation dialog: what follows from a yes is a sentence or two.
        .alert(asking?.action.question ?? "", isPresented: Binding(get: { asking != nil }, set: { if !$0 { asking = nil } }), presenting: asking) { question in
            Button(question.action.label, role: question.action.destructive ? .destructive : nil) { question.run() }
            Button("Cancel", role: .cancel) {}
        } message: { question in
            Text(verbatim: question.action.detail)
        }
        .sheet(item: $sheet) { opened in
            switch opened {
            case .invite(let budget): InviteSheet(budget: budget, account: account) { Task { await settle() } }
            case .show(let invitation): InviteSheet(account: account, invitation: invitation)
            case .join: JoinBudgetSheet(account: account) { answered(held: $0) }
            }
        }
        // Another account, or none: nothing asked before counts.
        .onChange(of: account) { asking = nil; sheet = nil }
    }

    // MARK: Rows

    @ViewBuilder private func budgetSection(_ budget: SharedBudget) -> some View {
        Section {
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: budget.title).fontWeight(.semibold)
                Text(verbatim: budget.summary).font(.footnote).foregroundStyle(Color.secondary)
                if !budget.about.isEmpty { Text(verbatim: budget.about).font(.footnote).foregroundStyle(Color.secondary) }
                if !budget.note.isEmpty { Text(verbatim: budget.note).font(.footnote).foregroundStyle(Color.urWarning).fixedSize(horizontal: false, vertical: true) }
                if budget.needsPlan { NavigationLink("View Sync plans") { AccountSyncView() } }
            }
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
            if budget.mine && !budget.people.isEmpty {
                PersonRow(name: account, detail: Text("You") + Text(verbatim: " · \(budget.info)"))
                ForEach(budget.people) { person in
                    PersonRow(person: person, start: start)
                }
            }
            if !budget.invites.isEmpty {
                Button { error = nil; sheet = .invite(budget) } label: { Label("Invite someone", systemImage: "person.badge.plus") }
            }
            if !budget.mine && !budget.entry.isEmpty && budget.entry != sync.shared.open(store.identity)?.id {
                Button { open(budget) } label: { Label("Open", systemImage: "folder") }
            }
            ForEach(budget.others, id: \.name) { action in
                Button(role: action.destructive ? .destructive : nil) { start(action) } label: {
                    Label { Text(verbatim: action.label) } icon: { Image(systemName: action.symbol) }
                        .foregroundStyle(action.destructive ? Color.urNegative : Color.urAccent)
                }
            }
        }
    }

    private func shareMenu(_ budgets: [SharedBudget]) -> some View {
        Menu {
            ForEach(budgets) { budget in
                Button {
                    if let action = budget.share { ask(action) { share(budget, action) } }
                } label: {
                    Text(verbatim: budget.title)
                    if budget.share == nil { Text(verbatim: budget.note) }
                }
                .disabled(budget.share == nil)
            }
        } label: {
            Label("Share a budget", systemImage: "plus")
        }
    }

    // MARK: What's done

    /// Does it, or asks first when it has a question.
    private func start(_ action: SharingAction) { ask(action) { act(action) } }

    private func ask(_ action: SharingAction, then run: @escaping () -> Void) {
        error = nil
        if action.question.isEmpty { run() } else { asking = Question(action: action, run: run) }
    }

    private func act(_ action: SharingAction) {
        run {
            let reply = try await send(action)
            if let invitation = SharingInvitation(reply) { sheet = .show(invitation) } else { await settle() }
        }
    }

    /// Shares a budget, then opens the invite form: nobody shares one to stop there.
    private func share(_ budget: SharedBudget, _ action: SharingAction) {
        run {
            _ = try await send(action)
            // The first pass makes it a shared budget; another may be needed before it takes people.
            for _ in 0..<3 {
                await settle()
                if let ready = rows.first(where: { $0.id == budget.id }), !ready.invites.isEmpty {
                    sheet = .invite(ready)
                    return
                }
            }
        }
    }

    private func open(_ budget: SharedBudget) {
        run {
            let id = budget.entry
            try await store.perform { repository in ((), try await repository.open(id: id)) }
            store.showToast(String(localized: "Opened \(budget.title)"))
            AppActions.shared.openedBudget = UUID()
        }
    }

    private func answered(held: Bool) {
        // Sync is set up on the page before this one, which says so and finishes joining.
        if held { dismiss() } else {
            joined = true
            Task { await settle() }
        }
    }

    private func send(_ action: SharingAction) async throws -> JSON {
        try await store.service("sync_membership", householdRequest(action.request, account: account))
    }

    /// After a change: sync carries it to everyone, then who is in is read again.
    private func settle() async {
        let asked = account
        if sync.unlocked { _ = try? await sync.syncNow() }
        guard asked == account, let fresh = try? await store.service("sync_household", ["forEmail": .string(asked)]), asked == account else { return }
        withAnimation(.snappy) { panel.put(fresh) }
    }

    private func run(_ work: @escaping @MainActor () async throws -> Void) {
        guard !busy else { return }
        busy = true
        error = nil
        Task {
            defer { busy = false }
            do { try await work() } catch is CancellationError {} catch { self.error = error.localizedDescription }
        }
    }
}

/// Someone in a shared budget: their address, what they may do (a tap changes it), and ⋯ for the rest.
private struct PersonRow: View {
    var name: String
    var detail: Text?
    var person: SharedPerson?
    var start: (SharingAction) -> Void = { _ in }
    @ScaledMetric(relativeTo: .body) private var mark = PersonMark.side
    @Environment(\.dynamicTypeSize) private var typeSize

    init(name: String, detail: Text) {
        self.name = name
        self.detail = detail
    }

    init(person: SharedPerson, start: @escaping (SharingAction) -> Void) {
        self.name = person.id
        self.person = person
        self.start = start
    }

    var body: some View {
        HStack(spacing: 12) {
            PersonMark(name: name)
            VStack(alignment: .leading, spacing: 2) {
                // At the largest text sizes an address wraps, after its @ where it can.
                Text(verbatim: typeSize.isAccessibilitySize ? name.replacing("@", with: "@\u{200B}") : name)
                    .lineLimit(typeSize.isAccessibilitySize ? 3 : 1).truncationMode(.middle)
                    .accessibilityLabel(Text(verbatim: name))
                if let detail { detail.font(.footnote).foregroundStyle(Color.secondary) }
                if let person { standing(person) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if let person, !person.others.isEmpty {
                Menu {
                    ForEach(person.others, id: \.name) { action in
                        Button(role: action.destructive ? .destructive : nil) { start(action) } label: {
                            Label { Text(verbatim: action.label) } icon: { Image(systemName: action.symbol) }
                        }
                    }
                } label: {
                    Image(systemName: "ellipsis").frame(width: 44, height: 44).contentShape(Rectangle())
                }
                .padding(.trailing, -10)
                .accessibilityLabel(Text("More for \(name)"))
            }
        }
        .buttonStyle(.borderless)
        // The line between people starts where their words do.
        .alignmentGuide(.listRowSeparatorLeading) { _ in mark + 12 }
    }

    @ViewBuilder private func standing(_ person: SharedPerson) -> some View {
        if let change = person.changeRole {
            Menu {
                ForEach(["viewer", "editor"], id: \.self) { role in
                    let now = role == person.role
                    Toggle(isOn: Binding(get: { now }, set: { if $0 && !now { start(change) } })) {
                        Text(verbatim: now ? person.info : change.label)
                        Text(verbatim: now ? person.about : change.detail)
                    }
                }
            } label: {
                HStack(spacing: 4) {
                    Text(verbatim: person.info)
                    Image(systemName: "chevron.up.chevron.down").imageScale(.small)
                }
                .font(.footnote.weight(.semibold))
                // A thumb's room, without the row growing by it.
                .padding(.vertical, 12).padding(.trailing, 24)
                .contentShape(Rectangle())
                .padding(.vertical, -12)
            }
            .accessibilityLabel(Text("\(name): \(person.info). Change role"))
        } else {
            Text(verbatim: [person.tag, person.info].filter { !$0.isEmpty }.joined(separator: " · ")).font(.footnote).foregroundStyle(Color.secondary)
        }
        if !person.note.isEmpty { Text(verbatim: person.note).font(.footnote).foregroundStyle(Color.secondary) }
        if let show = person.show {
            Button { start(show) } label: { Text(verbatim: show.label).font(.footnote.weight(.semibold)) }
                .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
                .padding(.top, 4)
        }
    }
}

/// The first letter of someone's address, in a circle.
private struct PersonMark: View {
    static let side = 34.0
    var name: String
    @ScaledMetric(relativeTo: .body) private var size = side

    var body: some View {
        Text(verbatim: name.first.map { String($0).uppercased() } ?? "")
            .font(.subheadline.weight(.semibold))
            .foregroundStyle(Color.urAccent)
            .frame(width: size, height: size)
            .background(Color.urAccent.opacity(0.14), in: Circle())
            .accessibilityHidden(true)
    }
}

/// Inviting someone to a budget: who, and what they may do. Then the invitation to send them,
/// which is also where one made earlier is shown again.
private struct InviteSheet: View {
    var budget: SharedBudget?
    var account: String
    @State var invitation: SharingInvitation?
    /// An invitation was made, so the list behind has someone new.
    var invited: () -> Void
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var email = ""
    @State private var role = "viewer"
    @State private var saving = false
    @State private var error: String?
    @State private var copied = false
    @FocusState private var typing: Bool
    @State private var edits = FormEdits()

    init(budget: SharedBudget? = nil, account: String, invitation: SharingInvitation? = nil, invited: @escaping () -> Void = {}) {
        self.budget = budget
        self.account = account
        self._invitation = State(initialValue: invitation)
        self.invited = invited
    }

    var body: some View {
        NavigationStack {
            CompactForm {
                if let invitation { made(invitation) } else if let budget { form(budget) }
            }
            .navigationTitle(title)
            .inlineTitle()
            .toolbar {
                if invitation == nil {
                    ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits, saving: saving) { dismiss() } }
                } else {
                    ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() }.fontWeight(.semibold) }
                }
            }
            .sensoryFeedback(.success, trigger: copied) { _, now in now }
        }
        // Once it's made, the invitation is only there to send.
        .notingEdits(edits, invitation == nil ? ["email": .string(email), "role": .string(role)] : ["email": "", "role": "viewer"])
        .asksBeforeDiscarding(edits, saving: saving)
        .animation(.snappy, value: invitation)
    }

    private var title: Text {
        if let invitation { return Text("Invitation for \(invitation.person)") }
        return Text("Invite to “\(budget?.title ?? "")”")
    }

    @ViewBuilder private func form(_ budget: SharedBudget) -> some View {
        if let error { FormErrorView(message: error) }
        Section {
            TextField("Their email", text: $email)
                .emailKeyboard()
                .autocorrectionDisabled()
                .focused($typing)
                .submitLabel(.done)
                .onAppear { typing = true }
        } footer: {
            Text("The one they sign in to UrBudget with. The invitation works only for them.")
        }
        Section("What they can do") {
            ForEach(budget.invites, id: \.role) { choice in
                Button { role = choice.role } label: {
                    HStack(spacing: 12) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(verbatim: choice.label).foregroundStyle(Color.primary)
                            Text(verbatim: choice.detail).font(.footnote).foregroundStyle(Color.secondary)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        Image(systemName: role == choice.role ? "checkmark.circle.fill" : "circle")
                            .font(.title3)
                            .foregroundStyle(role == choice.role ? Color.urAccent : Color.secondary)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(role == choice.role ? .isSelected : [])
            }
        }
        .lockedWhileSaving(saving)
        Section {
            Button { create(budget) } label: {
                SlowSpinner(busy: saving, tint: .white) { Text("Create invitation").fontWeight(.semibold) }.frame(maxWidth: .infinity)
            }
            .primaryAction()
            .disabled(!email.contains("@"))
        }
    }

    @ViewBuilder private func made(_ invitation: SharingInvitation) -> some View {
        Section {
            Text(verbatim: invitation.notice).font(.subheadline)
                .listRowBackground(Color.clear).listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 4, leading: 16, bottom: 14, trailing: 16))
            ShareLink(item: invitation.message) {
                Label("Send invitation", systemImage: "square.and.arrow.up")
                    .fontWeight(.semibold).foregroundStyle(Color.white).frame(maxWidth: .infinity)
            }
            .primaryAction()
        }
        Section {
            Button {
                UIPasteboard.general.setItems([["public.utf8-plain-text": invitation.message]],
                    options: [.localOnly: true, .expirationDate: Date().addingTimeInterval(300)])
                copied = true
            } label: {
                if copied { Label("Copied", systemImage: "checkmark") } else { Label("Copy invitation", systemImage: "doc.on.doc") }
            }
        }
        if let qr = invitation.qr {
            Section {
                VStack(spacing: 12) {
                    QRCodeImage(modules: qr, label: Text("QR code of the invitation"), width: 280)
                    Text("Together now? They can scan this in UrBudget on their phone, under Join a budget.")
                        .font(.footnote).foregroundStyle(Color.secondary)
                        .multilineTextAlignment(.center)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 8)
            }
        }
    }

    private func create(_ budget: SharedBudget) {
        guard !saving, let action = budget.invites.first(where: { $0.role == role }) else { return }
        saving = true
        error = nil
        Task {
            defer { saving = false }
            do {
                invitation = SharingInvitation(try await store.service("sync_membership", householdRequest(action.request, account: account, recipient: email)))
                typing = false
                invited()
            } catch {
                self.error = error.localizedDescription
            }
        }
    }
}

/// Joining a budget someone shares: their invitation, pasted, scanned or opened from its link,
/// then whose it is and what it lets them do, then the answer.
struct JoinBudgetSheet: View {
    var account: String
    /// They joined; or, `true`, joining waits until sync is set up here (`SyncCoordinator.heldInvitation`).
    var joined: (Bool) -> Void
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(BudgetStore.self) private var store
    @Environment(SyncCoordinator.self) private var sync
    @Environment(\.dismiss) private var dismiss
    @State private var code: String
    @State private var preview: JSON?
    @State private var declining: SharingAction?
    @State private var scanning = false
    @State private var scanned: String?
    @State private var busy = false
    @State private var error: String?

    init(account: String, invitation: String = "", joined: @escaping (Bool) -> Void) {
        self.account = account
        self.joined = joined
        self._code = State(initialValue: invitation)
    }

    private var actions: [SharingAction] { preview?["actions"].array.map(SharingAction.init) ?? [] }

    var body: some View {
        NavigationStack {
            CompactForm {
                if let error { FormErrorView(message: error) }
                if let preview { answer(preview) } else { entry }
            }
            .lockedWhileSaving(busy)
            .navigationTitle("Join a budget")
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
        }
        .interactiveDismissDisabled(busy)
        .animation(.snappy, value: preview)
        // Opened from its link: it's read straight away.
        .task { if !code.isEmpty && preview == nil { review() } }
        .sheet(isPresented: $scanning, onDismiss: {
            if let scanned { code = scanned; review() }
            scanned = nil
        }) {
            CodeScannerSheet(invitation: true) { scanned = $0 }
        }
        .alert(declining?.question ?? "", isPresented: Binding(get: { declining != nil }, set: { if !$0 { declining = nil } }), presenting: declining) { action in
            Button(action.label, role: .destructive) { send(action) }
            Button("Cancel", role: .cancel) {}
        } message: { action in
            Text(verbatim: action.detail)
        }
    }

    private var pasteButton: some View {
        PasteButton(payloadType: String.self) { pasted in
            Task { @MainActor in
                guard let text = pasted.first else { return }
                code = text
                review()
            }
        }
        .buttonBorderShape(.capsule)
    }

    private var scanButton: some View {
        Button { error = nil; scanning = true } label: { Label("Scan a code", systemImage: "qrcode.viewfinder") }
            .buttonStyle(.borderless)
    }

    @ViewBuilder private var entry: some View {
        Section {
            TextField("Invitation", text: $code, prompt: Text("Paste the invitation you were sent"), axis: .vertical)
                .lineLimit(3...6)
                .plainTextEntry()
                .onChange(of: code) { error = nil }
            // Side by side, or a line each at the text sizes where the two don't fit one.
            if typeSize.isAccessibilitySize {
                pasteButton
                scanButton
            } else {
                HStack { pasteButton; Spacer(); scanButton }
            }
        } footer: {
            Text("The whole message is fine. You'll see who it's from before you join.")
        }
        Section {
            Button(action: review) {
                SlowSpinner(busy: busy, tint: .white) { Text("Continue").fontWeight(.semibold) }.frame(maxWidth: .infinity)
            }
            .primaryAction()
            .disabled(code.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }
    }

    @ViewBuilder private func answer(_ preview: JSON) -> some View {
        Section {
            HStack(alignment: .top, spacing: 12) {
                PersonMark(name: preview.text("title"))
                VStack(alignment: .leading, spacing: 6) {
                    Text("\(preview.text("title")) invited you").font(.headline)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: preview.text("info")).fontWeight(.semibold)
                        Text(verbatim: preview.text("about")).foregroundStyle(Color.secondary).lineLimit(nil).fixedSize(horizontal: false, vertical: true)
                    }
                    .font(.subheadline)
                }
            }
            .padding(.vertical, 4)
        } footer: {
            Text(verbatim: preview.text("note")).lineLimit(nil).fixedSize(horizontal: false, vertical: true)
        }
        Section {
            ForEach(actions, id: \.name) { action in
                if action.name == "accept" {
                    Button { send(action) } label: {
                        SlowSpinner(busy: busy, tint: .white) { Text(verbatim: action.label).fontWeight(.semibold) }.frame(maxWidth: .infinity)
                    }
                    .primaryAction()
                } else {
                    Button(role: .destructive) { declining = action } label: { Text(verbatim: action.label).frame(maxWidth: .infinity) }
                        .listRowBackground(Color.clear)
                        .foregroundStyle(Color.urNegative)
                }
            }
        }
    }

    private func review() {
        run { reply in preview = reply["preview"] } request: { ["action": "preview"] }
    }

    private func send(_ action: SharingAction) {
        run { reply in
            let held = action.name == "accept" && reply.flag("needsSync")
            if held { sync.heldInvitation = HeldInvitation(account: account, code: code) }
            dismiss()
            if action.name == "accept" { joined(held) }
        } request: { action.request }
    }

    private func run(_ done: @escaping (JSON) -> Void, request: () -> JSON) {
        guard !busy else { return }
        busy = true
        error = nil
        let params = householdRequest(request(), account: account, code: code)
        Task {
            defer { busy = false }
            do { done(try await store.service("sync_membership", params)) }
            catch {
                // An invitation may have been withdrawn since preview. Keep
                // the input for retry, but require a fresh preview to answer.
                preview = nil
                self.error = error.localizedDescription
            }
        }
    }
}

/// In a budget someone shares for viewing only: why an edit would be refused, where the eye starts.
struct ViewOnlyChip: View {
    @State private var explaining = false

    var body: some View {
        Button { explaining = true } label: {
            Label("View only", systemImage: "eye")
                .font(.subheadline.weight(.semibold))
        }
        .buttonStyle(.bordered)
        .buttonBorderShape(.capsule)
        .tint(Color.urWarning)
        .frame(maxWidth: .infinity)
        .alert("View only", isPresented: $explaining) {
            Button("OK", role: .cancel) {}
        } message: {
            Text("You can view this budget, but not change it. Its owner can make you an editor.")
        }
    }
}
