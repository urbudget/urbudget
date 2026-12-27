import SwiftUI

/// Account & sync: sign in with an emailed code, and end-to-end encrypted sync of budgets
/// between this iPhone, desktop and Android. One screen, top to bottom, each part only while it
/// has something to say (docs/plans/2026-11-24-sync-device-approval.md, section 14): the account,
/// the plan, sync, the devices that sync, the budgets that need something, and More.
struct AccountSyncView: View {
    @Environment(BudgetStore.self) private var store
    @Environment(SyncCoordinator.self) private var sync
    @Environment(AppStoreSubscription.self) private var appStore
    @AppStorage(SyncCoordinator.automaticKey) private var automatic = true

    /// The subscription's details (`account_overview`), kept so the screen opens on them. Optional:
    /// a slow request mustn't hold up the local controls.
    @State private var plan = Loaded<JSON?>()
    @State private var planReads = 0
    private var overview: JSON? { plan.value ?? nil }
    /// Something the person asked for is under way: another tap waits for it.
    @State private var busy = false
    /// …and has taken a moment. Only then does the screen look busy (the spinner, its buttons
    /// greyed): most of what's asked here is done before that, and the screen would only flicker.
    @State private var slowBusy = false
    private var looksBusy: Bool { busy && slowBusy }
    @State private var error: String?
    @State private var notice: String?
    @State private var email = ""
    @State private var code = ""
    @State private var sent = false
    /// What the account's sync key is, as `sync_key_info` last answered: asked while sync is
    /// locked here, since that decides between turning sync on and unlocking it.
    @State private var key = Loaded<JSON?>()
    @State private var keyReads = 0
    private var keyInfo: JSON? { key.value ?? nil }
    private var keyInfoError: String? { key.value == nil ? key.error : nil }
    /// A code or passphrase typed to unlock sync, and what the engine said of the last one tried.
    @State private var typedSecret = ""
    @State private var showingTyped = false
    @State private var unlockError: String?
    @State private var scanning = false
    @State private var scanned: String?
    @State private var addingDevice = false
    /// A computer's code that arrived as a link, until the person says whether to add it.
    @State private var approvingLink: String?
    /// A recovery code this device holds that the person hasn't said they saved.
    @State private var recoveryCode: RecoveryCode?
    @State private var confirmingNewCode = false
    @State private var confirmingReset = false
    /// What few people need, and nobody often, is folded away until asked for.
    @State private var more = false
    /// The devices that sync with the account (`sync_devices`), this one first. The screen opens
    /// on the list as it was last read, rather than the list arriving under it a moment later; a
    /// device joining or going moves the rest along.
    @State private var listed = Loaded<[SyncDevice]>()
    private var devices: [SyncDevice] { listed.value ?? [] }
    /// Counts devices added from here, so the list is asked for again, and the times it was asked
    /// again for a new device's name.
    @State private var removingDevice: SyncDevice?
    @State private var devicesAdded = 0
    @State private var devicesAsked = 0
    /// An invitation to a shared budget that arrived as a link or was scanned here.
    @State private var joining: JoinLink?
    private struct JoinLink: Identifiable { let id = UUID(); var code: String }
    /// One accepted before sync was set up here, which finishes joining once it is.
    private var held: HeldInvitation? { sync.heldInvitation.flatMap { $0.account == signedIn ? $0 : nil } }
    private var household: Bool {
        overview?["sync"].flag("household") == true && overview?["user"].text("email") == signedIn
    }
    /// They've just joined a budget from here: Shared budgets follows, where it is and opens.
    @State private var joined = false
    /// The page open from this one.
    @State private var opened: Opened?
    private enum Opened: Hashable { case library, shared }
    @State private var confirmSignOut = false
    @State private var deletingAccount = false
    @State private var moving = false
    /// This page's mark among the Account & sync pages on screen (`SyncPages`): only the one in
    /// front takes a code the Camera scanned.
    @State private var mark = SyncPages.Mark()
    @FocusState private var typingCode: Bool

    private var status: JSON { sync.status ?? [:] }
    /// What the Budgets section lists: the budgets that need something, and how many simply sync.
    private var budgetsShown: [String] {
        SyncBudgets.needing(sync.lastReport).map { $0.idText + $0.text("state") }
            + [String(SyncBudgets.syncingCount(sync.lastReport))]
    }
    private var signedIn: String { status.text("email") }
    private var stage: SyncKey.Stage { SyncKey.stage(status, info: keyInfo) }

    var body: some View {
        CompactForm {
            if signedIn.isEmpty, let link = sync.scannedLink, SyncKey.isInvitation(link) {
                Notice(text: String(localized: "You're invited to a budget. Sign in with the email address the invitation was sent to."), tone: "info", icon: "person.2.fill")
                    .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            } else if signedIn.isEmpty {
                Section {
                    Text("Your budgets stay on this device. Sync is optional, and budgets are encrypted before they leave it.")
                        .font(.subheadline).foregroundStyle(Color.secondary)
                        .listRowBackground(Color.clear)
                }
            }
            if let notice { Notice(text: notice, tone: "info").listRowInsets(EdgeInsets()).listRowBackground(Color.clear) }
            if held != nil && !sync.unlocked {
                Notice(text: String(localized: "Turn on or unlock sync on this device, and you'll join right after."), tone: "info", icon: "person.2.fill")
                    .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            }
            if let error { FormErrorView(message: error) }
            if held?.failed == true && readyToJoin { Button("Finish joining") { finishJoining(asked: true) }.disabled(looksBusy) }
            accountSection
            if !signedIn.isEmpty {
                if household {
                    Section {
                        Button { opened = .shared } label: {
                            HStack(spacing: 8) {
                                Label {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text("Shared budgets").foregroundStyle(Color.primary)
                                        Text("Joining an invited budget is free. A plan is needed to sponsor a budget.").font(.footnote).foregroundStyle(Color.secondary)
                                    }
                                } icon: {
                                    Image(systemName: "person.2").foregroundStyle(Color.urAccent)
                                }
                                Spacer(minLength: 0)
                                Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.urTertiary).accessibilityHidden(true)
                            }
                            .contentShape(Rectangle())
                        }
                    }
                }
                SyncSubscriptionSection(overview: overview, reload: { planReads += 1 })
                syncSection
                if stage == .unlocked { devicesSection }
                budgetsSection
                moreSection
            } else {
                Section {
                    Button("Privacy & your choices", action: openPrivacy).disabled(looksBusy)
                }
            }
        }
        // A budget coming to need something after a sync, or the line counting those that sync,
        // makes room for itself.
        .animation(.snappy, value: budgetsShown)
        .sheet(item: $joining) { link in
            JoinBudgetSheet(account: signedIn, invitation: link.code) { held in
                if !held {
                    joined = true
                    Task { _ = try? await sync.syncNow() }
                }
                // Being in someone's budget lets sync be turned on without a plan.
                planReads += 1
                keyReads += 1
            }
        }
        .onChange(of: signedIn) {
            joining = nil
            joined = false
            if opened == .shared { opened = nil }
            if held == nil { sync.heldInvitation = nil }
        }
        .task(id: "\(held != nil)|\(readyToJoin)|\(busy)") { finishJoining() }
        // Not over a recovery code: that is saved first.
        .onChange(of: joined && recoveryCode == nil) { if joined && recoveryCode == nil { opened = .shared } }
        .onChange(of: opened) { if opened != .shared { joined = false } }
        // One destination for both: with two, the page open closed itself when the phone went light or dark.
        .navigationDestination(item: $opened) { page in
            switch page {
            case .library: LibraryView()
            case .shared: SharedBudgetsView(joined: joined)
            }
        }
        .navigationTitle("Account & sync")
        .inlineTitle()
        .pageProgress(updating: looksBusy)
        .whenSlow(busy, $slowBusy)
        .task {
            // Status follows sign-ins and sync attempts while the screen is open.
            while !Task.isCancelled {
                await sync.refreshStatus()
                try? await Task.sleep(for: .seconds(5))
            }
        }
        .task(id: signedIn) {
            guard !signedIn.isEmpty else { return }
            // An App Store purchase made while signed out or offline reaches the account now.
            await appStore.deliverUnfinished()
            planReads += 1
        }
        // A renewal, refund or approved purchase arrived while the screen is open.
        .onChange(of: appStore.deliveries) { planReads += 1 }
        .loadPage("sync.plan", scope: signedIn, version: planReads, refresh: .everyVisit, into: $plan) { [signedIn] in
            signedIn.isEmpty ? nil : try await store.service("account_overview")
        }
        .loadPage("sync.key", scope: signedIn, version: "\(sync.unlocked)|\(keyReads)", refresh: .everyVisit, into: $key) { [signedIn, unlocked = sync.unlocked] in
            signedIn.isEmpty || unlocked ? nil : try await store.service("sync_key_info")
        }
        // Asked again after each sync pass while the screen is open: a device added or cut off
        // from another one, and when each last synced. Not before the status is known: the list
        // kept from last time stays until it is.
        .loadPage("sync.devices", scope: signedIn,
                  version: "\(sync.unlocked)|\(sync.status != nil)|\(devicesAdded)|\(devicesAsked)|\(status["sync"]["last"].text("at"))",
                  refresh: .everyVisit, into: $listed) { [signedIn, unlocked = sync.unlocked, known = sync.status != nil] in
            guard known else { throw CancellationError() }
            guard !signedIn.isEmpty, unlocked else { return [] }
            return SyncDevice.list(try await store.service("sync_devices"))
        }
        // A device added a moment ago gives its name with its first sync: asked once more for it.
        .task(id: devicesAdded) {
            guard devicesAdded > 0, (try? await Task.sleep(for: .seconds(8))) != nil else { return }
            devicesAsked += 1
        }
        // A code the phone's own Camera opened the app with, for the page in front to take.
        // Signed out, it waits for the sign-in.
        .onAppear { SyncPages.shared.appeared(mark) }
        .onDisappear { SyncPages.shared.disappeared(mark) }
        .task(id: "\(sync.scannedLink ?? "")|\(signedIn)|\(sync.unlocked)|\(busy)|\(SyncPages.shared.front === mark)") { takeScannedLink() }
        // The key goes to whoever shows that code, so the person says yes first.
        .alert("Add this device?", isPresented: Binding(get: { approvingLink != nil }, set: { if !$0 { approvingLink = nil } }), presenting: approvingLink) { code in
            Button("Add device") { approveLink(code) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("Only approve a device you are holding. It will be able to read every budget in this account.")
        }
        // A code made here stays on this device until it's confirmed saved, so it's shown again
        // after the app was closed on it or an answer was lost.
        .task(id: SyncKey.recoveryUnsaved(status)) { await showUnsavedCode() }
        // What the screen last said ("Device added.") is about the state it was in: once sync
        // locks or unlocks here, it no longer holds.
        .onChange(of: sync.unlocked) { notice = nil }
        .sheet(item: $recoveryCode) { shown in
            RecoveryCodeSheet(code: shown.code) {
                _ = try await store.service("sync_recovery_saved")
                await sync.refreshStatus()
                recoveryCode = nil
            }
        }
        .sheet(isPresented: $addingDevice) { AddDeviceSheet { deviceAdded() } }
        .sheet(isPresented: $scanning, onDismiss: {
            if let scanned { if SyncKey.isInvitation(scanned) { joining = JoinLink(code: scanned) } else { unlock(scanned) } }
            scanned = nil
        }) {
            CodeScannerSheet { scanned = $0 }
        }
        .sheet(isPresented: $moving) {
            // Re-read on every status refresh: a stale saved key turns into a passphrase request.
            MoveSyncSheet(needsPassphrase: SyncMove.needsPassphrase(status)) { phrase in
                _ = try await store.service("sync_upgrade", SyncMove.parameters(status, passphrase: phrase))
                run { try await sync.syncNow() }
                notice = String(localized: "This account now uses the new sync.")
            }
        }
        .sheet(isPresented: $deletingAccount) { DeleteAccountSheet(email: signedIn, closesShared: !ownedShares.isEmpty, appStore: overview?["subscription"].text("provider") == "apple") { confirm in
            _ = try await store.service("account_delete", ["confirm": .string(confirm), "closeOwned": .text(orNull: ownedShares.isEmpty ? nil : ownedShares)])
            await sync.refreshStatus()
        } }
        .confirmationDialog("Sign out of UrBudget?", isPresented: $confirmSignOut, titleVisibility: .visible) {
            Button("Sign out", role: .destructive) { run { _ = try await store.service("account_sign_out") } }
        } message: {
            Text("Sync stops on this device and it forgets the sync key. Your budgets here stay as they are.")
                + (sync.shared.isEmpty ? Text(verbatim: "") : Text(verbatim: "\n\n") + Text("Shared budgets close here until you sign in again."))
        }
        .alert("Make a new recovery code?", isPresented: $confirmingNewCode) {
            Button("Make a new code") { makeRecoveryCode() }
            Button("Cancel", role: .cancel) {}
        } message: {
            if SyncKey.hasRecoveryCopy(status) {
                Text("The new code replaces the last one made this way. The code or passphrase sync was set up with keeps working. To retire it, reset sync.")
            } else {
                Text("The code or passphrase you already have keeps working. To retire it, reset sync.")
            }
        }
        // An alert, not a confirmation dialog: this explanation is several sentences, and a dialog
        // hangs them as a narrow popover off whichever row is nearest.
        .alert("Reset sync?", isPresented: $confirmingReset) {
            Button("Reset sync", role: .destructive) { reset() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text(resetMessage)
        }
    }

    // MARK: Sections

    @ViewBuilder private var accountSection: some View {
        Section {
            if signedIn.isEmpty {
                Text("Sign in with your email to sync your budgets. No password needed.")
                    .font(.subheadline).foregroundStyle(Color.secondary)
                TextField("Email address", text: $email)
                    .textContentType(.emailAddress)
                    .emailKeyboard()
                    .autocorrectionDisabled()
                    .onChange(of: email) { sent = false; code = "" }
                if sent {
                    TextField("Code from the email", text: $code)
                        .textContentType(.oneTimeCode)
                        .numberKeyboard()
                        .focused($typingCode)
                    Button {
                        run {
                            _ = try await store.service("account_verify", ["email": .string(email.trimmingCharacters(in: .whitespaces)),
                                                                           "code": .string(code.trimmingCharacters(in: .whitespaces))])
                            code = ""
                            await sync.syncAutomatically()
                        }
                    } label: { Text("Sign in").fontWeight(.semibold).frame(maxWidth: .infinity) }
                    .buttonStyle(.borderedProminent).buttonBorderShape(.capsule)
                    .listRowSeparator(.hidden)
                    .disabled(looksBusy || code.trimmingCharacters(in: .whitespaces).isEmpty)
                    Button("Send a new code", action: sendCode).disabled(looksBusy || !email.contains("@"))
                } else {
                    Button(action: sendCode) { Text("Send sign-in code").fontWeight(.semibold).frame(maxWidth: .infinity) }
                        .buttonStyle(.borderedProminent).buttonBorderShape(.capsule)
                        .listRowSeparator(.hidden)
                        .disabled(looksBusy || !email.contains("@"))
                }
            } else {
                // One row: the email, and signing out as a quiet action on it.
                Label {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(signedIn)
                        Button("Sign out on this device") { confirmSignOut = true }
                            .buttonStyle(.borderless)
                            .font(.footnote)
                            .disabled(looksBusy)
                    }
                } icon: {
                    Image(systemName: "person.crop.circle.fill").foregroundStyle(Color.urAccent).font(.title2)
                }
            }
        } header: {
            Text("Account")
        } footer: {
            // Before signing in, what sync costs.
            if signedIn.isEmpty {
                Text("UrBudget is free. Sync is an optional subscription. The App Store shows its price and handles payment.")
            }
        }
    }

    private func openPrivacy() {
        run { _ = try await store.service("account_open", ["next": "/privacy/app/"]) }
    }

    private func sendCode() {
        run {
            let reply = try await store.service("account_start", ["email": .string(email.trimmingCharacters(in: .whitespaces))])
            sent = true
            #if DEBUG
            // A development server (`wrangler dev`, with URBUDGET_API) says the code it would have
            // emailed: no mail is sent there. The real service never does.
            if !reply.text("devCode").isEmpty { code = reply.text("devCode") }
            #endif
            notice = String(localized: "Check your email for a sign-in code. It may land in your Junk folder.")
            typingCode = true
        }
    }

    /// The account still syncs on protocol 1, and urbudget.app now moves it to the new sync.
    @ViewBuilder private var moveRows: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text("A new sync is ready for this account").fontWeight(.semibold)
            Text("It finds every budget in your account on its own and recovers safely when an upload is interrupted. Your budgets and sync passphrase stay the same.")
                .font(.footnote).foregroundStyle(Color.secondary)
        }
        Button("Move to the new sync") { moving = true }
            .disabled(looksBusy)
    }

    @ViewBuilder private var syncSection: some View {
        Section {
            switch stage {
            case .unlocked:
                statusRow
            case .locked:
                lockedRows
            case .none:
                // Nothing to choose or type: the key is made here, and its recovery code comes back to show.
                Group {
                    if household {
                        Text("Budgets are encrypted before uploading. Only your devices, and the people you share a budget with, can open them.")
                    } else {
                        Text("Budgets are encrypted with a key only your devices hold. UrBudget can't read or recover them.")
                    }
                }.font(.subheadline).foregroundStyle(Color.secondary)
                Button(action: turnOn) {
                    Label("Turn on sync", systemImage: "key").labelStyle(.titleAndIcon).foregroundStyle(Color.white).fontWeight(.semibold).frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent).buttonBorderShape(.capsule)
                .listRowSeparator(.hidden)
                .disabled(looksBusy || SyncPlan.canSync(overview) == false)
            case .asking:
                if let keyInfoError {
                    FormErrorView(message: keyInfoError)
                    Button("Try again") { keyReads += 1 }
                } else if key.slow {
                    ProgressRow()
                }
            }
            if SyncMove.offered(status) { moveRows }
        } header: {
            Text("Sync")
        }
    }

    /// Sync is on: one line saying where it stands, with Sync now beside it.
    private var statusRow: some View {
        HStack(spacing: 12) {
            // "2 minutes ago" is kept current while the screen is open.
            TimelineView(.periodic(from: .now, by: 30)) { clock in
                Text(statusLine(now: clock.date))
                    .font(.subheadline)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            // A pass that's over in a moment (most are) leaves the button and the line as they were.
            Button {
                run { try await sync.syncNow() }
            } label: {
                Text("Sync now").fontWeight(.semibold)
                    .opacity(sync.showsSyncing ? 0 : 1)
                    .overlay { ProgressMark(busy: sync.showsSyncing, label: "Syncing…", after: .zero) }
            }
            .buttonStyle(.bordered).buttonBorderShape(.capsule)
            .fixedSize()
            .disabled(looksBusy || sync.showsSyncing)
        }
    }

    private func statusLine(now: Date) -> String {
        switch SyncLine.line(syncing: sync.showsSyncing, pending: sync.pending, report: sync.lastReport) {
        case .syncing:
            return String(localized: "Syncing…")
        case .needsYou(let count):
            return String(localized: "\(count) budgets need you. See Budgets below.", locale: .app)
        case .offline:
            return String(localized: "Sync is on, but this device is offline. Changes sync when it's back online.")
        case .failed(let message):
            return message.isEmpty ? String(localized: "The last sync didn't finish. Try Sync now.") : message
        case .waiting:
            let why = sync.lastReport?.text("message") ?? ""
            return why.isEmpty ? String(localized: "Sync is on. Changes are waiting to sync.") : why
        case .on(nil):
            return String(localized: "Sync is on.")
        case .on(let last?):
            if SyncKey.isJustNow(last, now: now) { return String(localized: "Sync is on. Last synced just now.") }
            let ago = SyncKey.ago(last, now: now)
            return String(localized: "Sync is on. Last synced \(ago).")
        }
    }

    // MARK: Devices

    @ViewBuilder private var devicesSection: some View {
        Section {
            ForEach(devices) { device in
                HStack {
                    Label {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(deviceTitle(device))
                            // Which device this is, what it runs, and when it last synced, on one line; a line of
                            // its own only for what holds sync up.
                            TimelineView(.periodic(from: .now, by: 30)) { clock in
                                let line = [device.current && !device.name.isEmpty ? Self.thisDevice : "", device.deviceInfo, deviceDetail(device, now: clock.date) ?? ""]
                                    .filter { !$0.isEmpty }.joined(separator: " · ")
                                if !line.isEmpty { Text(verbatim: line).font(.footnote).foregroundStyle(Color.secondary) }
                            }
                            if !device.current && !device.updateNote.isEmpty {
                                Text(device.updateNote).font(.footnote).foregroundStyle(Color.urWarning)
                            }
                            if !device.pendingNote.isEmpty {
                                Text(device.pendingNote).font(.footnote).foregroundStyle(Color.urWarning)
                            }
                        }
                    } icon: {
                        Image(systemName: device.current ? (Self.isPad ? "ipad" : "iphone") : "laptopcomputer.and.iphone")
                            .foregroundStyle(Color.secondary)
                    }
                    if !device.current {
                        Spacer()
                        Button("Remove", role: .destructive) { removingDevice = device }
                            .buttonStyle(.borderless)
                            .disabled(looksBusy || device.pending)
                    }
                }
            }
            Button { addingDevice = true } label: { Label("Add a device", systemImage: "plus") }
                .disabled(looksBusy)
        } header: {
            Text("Devices")
        } footer: {
            Text("To stop a device syncing, sign out on it. To cut off a device you no longer have, reset sync.")
        }
        .alert("Remove this device?", isPresented: Binding(get: { removingDevice != nil }, set: { if !$0 { removingDevice = nil } }), presenting: removingDevice) { device in
            Button("Remove", role: .destructive) {
                run {
                    _ = try await store.service("sync_remove_device", ["id": .string(device.id)])
                    devicesAdded += 1
                    _ = try await sync.syncNow()
                }
            }
            Button("Cancel", role: .cancel) {}
        } message: { device in
            Text(verbatim: [deviceTitle(device), device.deviceInfo].filter { !$0.isEmpty }.joined(separator: " · ")) + Text(verbatim: "\n\n") + Text("Only remove an old installation. This lets sync proceed without waiting for it to update. It keeps its local budgets and key. An updated app can register again.")
        }
    }

    private static var isPad: Bool { UIDevice.current.userInterfaceIdiom == .pad }
    private static var thisDevice: String { isPad ? String(localized: "This iPad") : String(localized: "This iPhone") }

    private func deviceTitle(_ device: SyncDevice) -> String {
        switch device.title {
        case .named(let name): return name
        case .thisDevice: return Self.thisDevice
        case .added(let date):
            let day = date.formatted(Date.FormatStyle().day().month(.wide).locale(.app))
            return String(localized: "A device added on \(day)")
        case .unnamed: return String(localized: "A device")
        }
    }

    private func deviceDetail(_ device: SyncDevice, now: Date) -> String? {
        switch device.detail(now: now) {
        case .contact(let note): return note
        case .syncedJustNow: return String(localized: "Last synced just now")
        case .lastSynced(let date):
            let ago = SyncKey.ago(date, now: now)
            return String(localized: "Last synced \(ago)")
        case .notYet: return nil
        }
    }

    private func deviceAdded() {
        notice = String(localized: "Device added.")
        devicesAdded += 1
    }

    // MARK: More

    @ViewBuilder private var moreSection: some View {
        Section {
            DisclosureGroup("More", isExpanded: $more) {
                Toggle(isOn: $automatic) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Sync automatically")
                        Text("After changes and every minute while the app is open").font(.footnote).foregroundStyle(Color.secondary)
                    }
                }
                if stage == .unlocked {
                    if SyncKey.canReplaceRecoveryCode(status) {
                        Button { confirmingNewCode = true } label: { Label("New recovery code", systemImage: "key") }
                            .disabled(looksBusy)
                    }
                    Button { run { _ = try await store.service("sync_lock") } } label: { Label("Lock sync on this device", systemImage: "lock") }
                        .disabled(looksBusy)
                    Button(role: .destructive) { confirmingReset = true } label: {
                        Label("Reset sync", systemImage: "arrow.counterclockwise").foregroundStyle(Color.urNegative)
                    }
                    .disabled(looksBusy)
                }
                SyncPlanRows(overview: overview, reload: { planReads += 1 })
                Button("Privacy & your choices", action: openPrivacy).disabled(looksBusy)
                Button("Delete account and cloud data", role: .destructive) { deletingAccount = true }
                    .disabled(looksBusy)
            }
        }
    }

    /// The account has a key this device doesn't hold: a code from a device that syncs, the
    /// recovery code or (where the account has one) the passphrase unlocks it, scanned or typed.
    @ViewBuilder private var lockedRows: some View {
        let passphrase = SyncKey.secret(status, info: keyInfo) != "code"
        let label: LocalizedStringKey = passphrase
            ? "Code from another device, your recovery code, or your sync passphrase"
            : "Code from another device, or your recovery code"
        // Another device reset sync: why this one asks to unlock when it used to sync.
        if SyncKey.resetElsewhere(status) {
            Text("Sync was reset on another device. Add this one again to keep syncing.")
                .font(.subheadline).listRowSeparator(.hidden)
        }
        Text("To unlock sync here, open Account & sync on a device that already syncs and choose Add a device. Then scan the code it shows.")
            .font(.subheadline).foregroundStyle(Color.secondary)
        Button { scanning = true } label: {
            Label("Scan a code", systemImage: "qrcode.viewfinder").labelStyle(.titleAndIcon).foregroundStyle(Color.white).fontWeight(.semibold).frame(maxWidth: .infinity)
        }
        .buttonStyle(.borderedProminent).buttonBorderShape(.capsule)
        .listRowSeparator(.hidden)
        .disabled(looksBusy)
        VStack(alignment: .leading, spacing: 6) {
            Text(label).font(.subheadline).foregroundStyle(Color.secondary)
            HStack(spacing: 12) {
                Group {
                    if passphrase && !showingTyped {
                        // A passphrase is hidden as it's typed, and the password manager can fill it in.
                        SecureField(label, text: $typedSecret, prompt: Text("Code or passphrase")).textContentType(.password)
                    } else if passphrase {
                        TextField(label, text: $typedSecret, prompt: Text("Code or passphrase"))
                    } else {
                        // A code reads left to right in Arabic too, from its first character.
                        TextField(label, text: $typedSecret, prompt: Text(verbatim: SyncKey.codeShape))
                            .environment(\.layoutDirection, .leftToRight)
                    }
                }
                // A code in even letters; a passphrase, and the Arabic that asks for one, as it's written.
                .font(passphrase ? .body : .body.monospaced())
                .plainTextEntry()
                .submitLabel(.go)
                .onSubmit { unlockTyped() }
                if passphrase {
                    Button { showingTyped.toggle() } label: { Image(systemName: showingTyped ? "eye.slash" : "eye") }
                        .buttonStyle(.borderless)
                        .accessibilityLabel(Text("Show what I type"))
                }
            }
            if let unlockError { FormErrorView(message: unlockError) }
        }
        Button("Unlock sync", action: unlockTyped)
            .disabled(looksBusy || typedSecret.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        Button("Can't unlock?") { confirmingReset = true }
            .font(.footnote)
            .disabled(looksBusy)
    }

    // MARK: Budgets

    /// Only the budgets that need something, each a name, one sentence and one action. The ones
    /// that are simply syncing are counted in a line that leads to the budget library.
    @ViewBuilder private var budgetsSection: some View {
        let needing = SyncBudgets.needing(sync.lastReport)
        let syncing = SyncBudgets.syncingCount(sync.lastReport)
        if !needing.isEmpty || syncing > 0 {
            Section("Budgets") {
                ForEach(needing, id: \.idText) { entry in
                    VStack(alignment: .leading, spacing: 6) {
                        Text(entry.text("name")).fontWeight(.semibold)
                        Text(sentence(entry)).font(.subheadline).foregroundStyle(Color.secondary)
                        ForEach(entry["notes"].array.map(\.string), id: \.self) { Text($0).font(.footnote).foregroundStyle(Color.secondary) }
                        if !entry.text("noticeToken").isEmpty {
                            Button("Dismiss") {
                                run {
                                    _ = try await store.service("sync_dismiss_notes", ["id": entry["id"], "token": entry["noticeToken"]])
                                    _ = try await sync.syncNow()
                                }
                            }.disabled(looksBusy)
                        }
                        budgetAction(entry)
                            .disabled(looksBusy)
                    }
                    .padding(.vertical, 4)
                }
                if syncing > 0 {
                    NavigationLink { LibraryView() } label: { Text("\(syncing) budgets are syncing") }
                }
            }
        }
    }

    @ViewBuilder private func budgetAction(_ entry: JSON) -> some View {
        switch SyncBudgets.action(entry) {
        // A budget kept only on this device: one tap adds it to the account.
        case .startSyncing:
            Button("Start syncing") {
                run {
                    _ = try await store.service("sync_enable", ["enabled": true, "ids": JSON([entry.text("id")])])
                    try await sync.syncNow()
                }
            }
            .buttonStyle(.bordered)
        // A copy kept after a reset is brought back in the library.
        case .library:
            Button("Budget library") { opened = .library }
                .buttonStyle(.bordered)
        case .none:
            EmptyView()
        }
    }

    private func sentence(_ entry: JSON) -> String {
        switch SyncBudgets.sentence(entry) {
        case .message(let message): return message
        case .keptCopy: return String(localized: "Kept on this device as a copy. Recover it as a new budget in the budget library.")
        case .deviceOnly: return String(localized: "Kept only on this device.")
        case .state(let state): return syncStateLabel(state)
        }
    }

    private func syncStateLabel(_ state: String) -> String {
        switch state {
        case "cloud_only": return String(localized: "In the cloud")
        case "local_only": return String(localized: "This device only")
        case "synced": return String(localized: "Synced")
        case "uploaded": return String(localized: "Uploaded")
        case "downloaded": return String(localized: "Downloaded")
        case "merged": return String(localized: "Merged")
        case "waiting": return String(localized: "Waiting")
        case "recovery": return String(localized: "Kept copy")
        case "locked": return String(localized: "Locked")
        case "update_app": return String(localized: "Update the app")
        case "error": return String(localized: "Error")
        case "queued": return String(localized: "Waiting to sync")
        case "trashed": return String(localized: "In Trash")
        case "purged": return String(localized: "Removed")
        case "signed_out": return String(localized: "Signed out")
        case "evicted": return String(localized: "Not downloaded")
        case "subscription_required": return String(localized: "Needs a sync plan")
        case "": return String(localized: "Unknown")
        // A state this version doesn't know is never shown by the engine's name for it.
        default: return String(localized: "Unknown")
        }
    }

    // MARK: The sync key

    private func showUnsavedCode() async {
        guard SyncKey.recoveryUnsaved(status), recoveryCode == nil else { return }
        guard let kept = try? await store.service("sync_recovery_unsaved"), let shown = RecoveryCode(kept) else { return }
        if recoveryCode == nil { recoveryCode = shown }
    }

    /// The account's first device: makes the key, and the recovery code that comes back is shown.
    private func turnOn() {
        run {
            do {
                recoveryCode = RecoveryCode(try await store.service("sync_setup")) ?? recoveryCode
            } catch {
                // Another device may have set sync up since this screen asked.
                keyReads += 1
                throw error
            }
            try await sync.syncNow()
        }
    }

    /// Does with a code the Camera scanned what this screen's own scanner would: unlocks this
    /// device with a code another device shows, or asks before approving a device that waits.
    private func takeScannedLink() {
        // Another Account & sync page in front of this one has it: taken here too, the code would
        // be tried under that page, where what comes of it can't be seen.
        guard SyncPages.shared.front === mark else { return }
        // While something else is running (the sign-in it waited for, still syncing) it goes on
        // waiting: taken now, its unlock would be turned away and the code lost.
        guard let link = sync.scannedLink, !signedIn.isEmpty, !busy else { return }
        sync.scannedLink = nil
        if SyncKey.isInvitation(link) {
            joining = JoinLink(code: link)
        } else if SyncKey.isRequest(link) {
            if sync.unlocked { approvingLink = link }
            else { store.error = String(localized: "Unlock sync on this device first, then scan the computer's code again.") }
        } else if sync.unlocked {
            store.error = String(localized: "This device already syncs. Scan that code with the device you're adding.")
        } else {
            unlock(link)
        }
    }

    // Joining can replace the empty library and dismiss this entire screen.
    // Wait for both the sheet and the durable acknowledgement before doing so.
    private var readyToJoin: Bool {
        sync.unlocked && recoveryCode == nil && !SyncKey.recoveryUnsaved(status)
    }

    /// Sync was set up for an invitation already accepted: that finishes joining. It tries once by
    /// itself, and again when asked.
    private func finishJoining(asked: Bool = false) {
        guard let held, readyToJoin, !busy, asked || !held.failed else { return }
        run {
            do {
                _ = try await store.service("sync_membership", householdRequest(["action": "accept"], account: held.account, code: held.code))
            } catch {
                sync.heldInvitation?.failed = true
                throw error
            }
            sync.heldInvitation = nil
            joined = true
            try await sync.syncNow()
        }
    }

    private func approveLink(_ code: String) {
        run {
            _ = try await store.service("sync_pair_approve", ["code": .string(code)])
            deviceAdded()
        }
    }

    private func unlockTyped() {
        guard !typedSecret.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        unlock(typedSecret)
    }

    /// Whatever was scanned or typed: the engine tells a device code, a recovery code and a
    /// passphrase apart. What it says of a wrong one shows under the box.
    private func unlock(_ secret: String) {
        run {
            do {
                _ = try await store.service("sync_unlock", ["secret": .string(secret)])
            } catch {
                unlockError = error.localizedDescription
                keyReads += 1
                return
            }
            typedSecret = ""
            // The next passphrase typed here is hidden again.
            showingTyped = false
            try await sync.syncNow()
        }
    }

    /// What a reset does: this device uploads the budgets it was syncing by itself, and every
    /// other device receives them and keeps its own copy to recover from the budget library. An
    /// account still on protocol 1 moves to the new sync with its new key (sync.rs `sync_reset`).
    private var ownedShares: String { overview?["sync"].text("ownedShares") ?? "" }
    private var resetMessage: String {
        var parts = [String(localized: "Sync gets a new key and a new recovery code, and the cloud copies made with the old key are deleted. This device uploads the budgets it was syncing again, and they keep syncing. Your other devices are unlocked with the new recovery code, or added from this device. Each of them then receives those budgets and keeps its own copy in the budget library, where Recover as a new budget brings back anything only that device had.")]
        parts.append(String(localized: "Recover unsent shared edits on your other devices first. After a reset, a local copy may need your previous passphrase or recovery code."))
        if !ownedShares.isEmpty { parts.append(String(localized: "This also closes every shared budget you own. Everyone loses access. Transfer ownership first to keep a budget shared.")) }
        // Asked from a device that can't unlock: there may be a way that deletes nothing.
        if !sync.unlocked {
            parts.append(String(localized: "If another device of yours still syncs, add this device from it instead. Nothing is deleted that way."))
        }
        return parts.joined(separator: "\n\n")
    }

    private func makeRecoveryCode() {
        run { recoveryCode = RecoveryCode(try await store.service("sync_recovery_create")) ?? recoveryCode }
    }

    private func reset() {
        run {
            recoveryCode = RecoveryCode(try await store.service("sync_reset", ownedShares.isEmpty ? [:] : ["closeOwned": .string(ownedShares)])) ?? recoveryCode
            typedSecret = ""
            try await sync.syncNow()
        }
    }

    /// Runs one account or sync action: one at a time, with its error shown on the screen.
    private func run(_ action: @escaping @MainActor () async throws -> Void) {
        guard !busy else { return }
        busy = true
        error = nil
        unlockError = nil
        notice = nil
        Task {
            defer { busy = false }
            do { try await action() } catch { self.error = error.localizedDescription }
            await sync.refreshStatus()
        }
    }
}

/// The Account & sync pages on screen, in the order they came up. More than one can be there at
/// once (More's page with the ⋯ menu's sheet over it), and a code the Camera opened the app with
/// has one owner among them: the page in front, which is the last to have come up. With none on
/// screen, the app brings one up for the code.
@MainActor @Observable
final class SyncPages {
    static let shared = SyncPages()

    /// A page's mark in the list, kept in the page's state: a page thrown away without having
    /// left the screen first takes its mark with it, so it can't be waited on for a code.
    final class Mark {}

    private struct Shown { weak var mark: Mark? }
    private var shown: [Shown] = []

    /// The page in front, or nil with none on screen.
    var front: Mark? { shown.last { $0.mark != nil }?.mark }

    func appeared(_ mark: Mark) {
        shown.removeAll { $0.mark == nil || $0.mark === mark }
        shown.append(Shown(mark: mark))
    }

    func disappeared(_ mark: Mark) {
        shown.removeAll { $0.mark == nil || $0.mark === mark }
    }
}

/// Moving an account that still syncs on protocol 1 to the new sync (sync.rs `sync_upgrade`).
enum SyncMove {
    /// The signed-in account still syncs on protocol 1, and urbudget.app will move it.
    static func offered(_ status: JSON) -> Bool {
        !status.text("email").isEmpty && status["sync"]["protocol"].int != 2 && status["sync"].flag("upgradeAvailable")
    }

    /// Moving asks for the passphrase only when this device has no saved key that opens the account.
    static func needsPassphrase(_ status: JSON) -> Bool {
        status["sync"].flag("upgradeNeedsPassphrase")
    }

    /// `sync_upgrade`'s parameters: the passphrase only when it's needed.
    static func parameters(_ status: JSON, passphrase: String) -> JSON {
        needsPassphrase(status) ? ["passphrase": .string(passphrase)] : [:]
    }
}

/// Moving is the person's choice: devices on older versions stop syncing until they're updated.
private struct MoveSyncSheet: View {
    var needsPassphrase: Bool
    var submit: (String) async throws -> Void
    @State private var phrase = ""

    var body: some View {
        FormSheet(title: String(localized: "Move to the new sync?"), confirm: String(localized: "Move"),
                  enabled: !needsPassphrase || phrase.count >= 8) {
            try await submit(phrase)
        } content: {
            Section {
                Text("After the move, every device that syncs with this account needs an up-to-date UrBudget (1.0.11 or later on a computer). Older versions are told to update UrBudget before they sync again; the budgets on them stay.")
                if needsPassphrase { SecureField("Sync passphrase", text: $phrase).textContentType(.password) }
            }
        }
        .sheetDetents([.medium, .large])
    }
}

/// Deleting the account needs its email typed, as on Android.
private struct DeleteAccountSheet: View {
    var email: String
    var closesShared: Bool
    /// Sync is an App Store subscription, which only its subscriber can cancel.
    var appStore: Bool
    var delete: (String) async throws -> Void
    @State private var confirmation = ""

    var body: some View {
        FormSheet(title: String(localized: "Delete account"), confirm: String(localized: "Delete"),
                  enabled: confirmation.trimmingCharacters(in: .whitespaces).caseInsensitiveCompare(email) == .orderedSame, destructive: true) {
            try await delete(confirmation)
        } content: {
            Section {
                if closesShared { Text("This also closes every shared budget you own. Everyone loses access. Transfer ownership first to keep a budget shared.") }
                TextField("Type \(email) to confirm", text: $confirmation).emailKeyboard().autocorrectionDisabled()
            } footer: {
                Text(appStore
                     ? "This deletes your account and cloud budgets. Budgets on your devices stay. Your App Store subscription keeps renewing until you cancel it in your Apple Account settings (Manage subscription, above). Purchase records may be kept as the privacy policy describes."
                     : "This deletes your account and cloud budgets and stops subscription renewals. Budgets on your devices stay. Purchase records may be kept as the privacy policy describes.")
            }
        }
        .sheetDetents([.medium])
    }
}
