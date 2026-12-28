import SwiftUI
import UniformTypeIdentifiers

/// The budgets on this device and the open one's backups, as Android's budget library: open, add,
/// fresh-start or delete a budget; back up, restore and prune backups; recover unsaved changes.
struct LibraryView: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(BudgetStore.self) private var store
    @Environment(SyncCoordinator.self) private var sync
    /// The library as last read, kept so the screen opens on it, and read again every few seconds
    /// while it's open and after each action.
    @State private var library = Loaded<LibraryState>()
    /// Counts the reads asked for: each one reads the library again.
    @State private var reads = 0
    @State private var drafts: [JSON] = []
    @State private var destination = ""
    @State private var priorCopy: JSON?
    @State private var previousSecret = ""
    @State private var focusedBudget = ""
    @State private var working = false
    @State private var creating = false
    @State private var sharing = false
    @State private var freshStarting = false
    @State private var deleting: JSON?
    @State private var purging: JSON?
    @State private var emptying = false
    @State private var restoring: LibraryBackup?
    /// The revision shown when Restore was chosen: a newer change stops the restore, as on Android.
    @State private var restoreToken = ""
    @State private var pruning = false
    @State private var discarding = false
    @State private var export: LibraryExport?
    @State private var exporting = false
    /// Asks before the file leaves while amounts are hidden (AmountPrivacy).
    @State private var realValues: RealValuesRequest?
    /// The library is busy and has been for a moment: only then does it say so, so a quick action doesn't flash it.
    @State private var slowBusy = false

    /// What the library holds: its budgets, the open one's backups and how many are kept, and
    /// `read_recovery`'s reply ({ budget, matches }) when a save didn't finish.
    private struct LibraryState {
        var budgets: [JSON] = []
        var canManage = false
        var backupError: String?
        var backups: [LibraryBackup] = []
        var keep = 0
        var recovery: JSON?
    }

    private struct LibraryRead: Hashable {
        var version: Int
        var reads: Int
    }

    private var budgets: [JSON] { library.value?.budgets ?? [] }
    private var backups: [LibraryBackup] { library.value?.backups ?? [] }
    private var keep: Int { library.value?.keep ?? 0 }
    private var recovery: JSON? { library.value?.recovery }
    private var loaded: Bool { library.value != nil }

    /// Changes what's shown, as an action's answer does, before the library is read again.
    private func change(_ edit: (inout LibraryState) -> Void) {
        var next = library.value ?? LibraryState()
        edit(&next)
        withAnimation(.snappy) { library.put(next) }
    }

    init() {}

    var body: some View {
        let busy = working || store.busy
        let name = store.budget?.text("name")
        let excess = LibraryBackup.excess(backups.count, keep: keep)
        let pruneTitle = String(localized: "Remove \(excess) older backups?", locale: .app)
        // One small function per section: Xcode 26's type checker gives up on the whole list at once.
        AppList {
            if !destination.isEmpty {
                Section("Saved work") {
                    Button("Open recovered copy") {
                        let id = destination
                        run { try await store.perform { repository in ((), try await repository.open(id: id)) } }
                    }
                }
            }
            if !drafts.isEmpty { draftsSection }
            budgetsSection(busy: busy)
            if budgets.contains(where: LibraryTrash.holds) { trashSection(busy: busy) }
            if library.value?.canManage == true {
                freshStartSection(busy: busy)
                if let recovery { recoverySection(recovery, busy: busy) }
                if let error = library.value?.backupError {
                    Section { FormErrorView(message: error) }
                } else {
                    backupSettingsSection(busy: busy)
                    backupsSection(busy: busy, name: name, excess: excess)
                }
            }
            if let loadError = library.error { Section { FormErrorView(message: loadError) } }
        }
        .groupedList()
        .navigationTitle("Budget library")
        .inlineTitle()
        .pageProgress(updating: busy && slowBusy || library.slow && loaded, starting: library.slow && library.waiting)
        .whenSlow(busy, $slowBusy)
        .loadPage("library", version: LibraryRead(version: store.version, reads: reads), refresh: .everyVisit, into: $library) { try await read() }
        .task {
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(3))
                if !Task.isCancelled && !working { reads += 1 }
            }
        }
        .refreshable { reads += 1 }
        .navigationDestination(isPresented: $sharing) { SharedBudgetsView(focus: focusedBudget) }
        .onChange(of: sync.status?.text("email")) { _, _ in
            drafts = []; destination = ""; priorCopy = nil; previousSecret = ""; sharing = false
        }
        .alert("Open recovered copy", isPresented: Binding(get: { priorCopy != nil }, set: { if !$0 { priorCopy = nil; previousSecret = "" } })) {
            SecureField("Previous sync passphrase or recovery code", text: $previousSecret)
            Button("Open") {
                if let priorCopy { libraryAction("recover", priorCopy, secret: previousSecret) }
                previousSecret = ""
            }.disabled(previousSecret.isEmpty)
            Button("Cancel", role: .cancel) { previousSecret = "" }
        }
        .sheet(isPresented: $creating) { NewBudgetForm(currency: store.budget?.text("currency")) }
        .sheet(isPresented: $freshStarting) {
            FreshStartForm(defaultName: String(localized: "\(name ?? "") · Fresh start")) { freshStart(name: $0, asOf: $1) }
        }
        .confirmationDialog(deleteTitle, isPresented: present($deleting), titleVisibility: .visible,
                            presenting: deleting) { entry in
            Button("Move to Trash", role: .destructive) { delete(entry) }
        } message: { _ in
            Text("Account budgets move to Trash on every device. Restore them from the library. Local-only budgets stay private.")
        }
        .confirmationDialog(purgeTitle, isPresented: present($purging), titleVisibility: .visible, presenting: purging) { entry in
            Button("Delete permanently", role: .destructive) { libraryAction("purge", entry) }
        } message: { _ in
            Text("It's deleted from this device with its backups and assistant chats. This can't be undone.")
        }
        .confirmationDialog("Empty Trash?", isPresented: $emptying, titleVisibility: .visible) {
            Button("Empty Trash", role: .destructive) { emptyTrash() }
        } message: {
            Text("\(budgets.count(where: LibraryTrash.emptied)) budgets are deleted from this device with their backups and assistant chats. This can't be undone.")
        }
        .confirmationDialog("Restore this backup?", isPresented: present($restoring), titleVisibility: .visible, presenting: restoring) { backup in
            Button("Restore", role: .destructive) { restore(backup) }
        } message: { backup in
            Text("This replaces the open budget with the backup from \(backup.title). The current budget is backed up before replacement. A newer change will stop this restore for review.")
        }
        .confirmationDialog(pruneTitle, isPresented: $pruning, titleVisibility: .visible) {
            Button("Remove backups", role: .destructive) { prune() }
        } message: {
            Text("Only the newest \(keep) are kept. Removed backups can't be recovered.")
        }
        .confirmationDialog("Keep the saved budget?", isPresented: $discarding, titleVisibility: .visible) {
            Button("Discard unsaved changes", role: .destructive) { discardRecovery() }
        } message: {
            Text("The changes that weren't saved are deleted. Export them first if you want to keep a copy.")
        }
        .realValuesConfirmation($realValues)
        .fileExporter(isPresented: $exporting, document: export?.file, contentType: export?.type ?? .json, defaultFilename: export?.name) { result in
            switch result {
            case .success: store.showToast(export?.done ?? String(localized: "Exported"))
            case .failure(let failure): store.error = failure.localizedDescription
            }
        }
    }

    /// "Delete Household?"
    private var deleteTitle: Text {
        if let name = deleting?.text("name") { return Text("Delete \(name)?") }
        return Text("Delete budget?")
    }

    /// "Delete Household permanently?"
    private var purgeTitle: Text {
        if let name = purging?.text("name") { return Text("Delete \(name) permanently?") }
        return Text("Delete permanently")
    }

    // MARK: Sections

    /// Edits a form was closed on before they were saved, to read and discard. (A section of its
    /// own, and its request a constant of its own: in the list's body the older Swift compiler
    /// that CI builds with gave up type-checking it.)
    private var draftsSection: some View {
        Section("Unfinished edits") {
            ForEach(Array(drafts.enumerated()), id: \.offset) { _, draft in
                let review = draft["review"]
                VStack(alignment: .leading, spacing: 3) {
                    if !AmountPrivacy.shared.hidden {
                        Text(verbatim: review.text("summary")).textSelection(.enabled)
                    }
                    Group {
                        if review.text("note").isEmpty {
                            Text("Review these saved fields and re-enter the changes you want to keep.")
                        } else { Text(verbatim: review.text("note")) }
                    }
                    .font(.footnote).foregroundStyle(Color.secondary)
                }
                if review.flag("canResume") && !AmountPrivacy.shared.hidden {
                    Button("Save purchase in private copy") { resume(draft) }.disabled(working)
                }
                Button("Discard these edits", role: .destructive) { discard(draft) }
            }
        }
    }

    private func review(_ entry: JSON) {
        let email = sync.status?.text("email")
        run {
            let saved = try await store.service("editor_recovery", ["budgetId": entry["id"]])
            guard email == sync.status?.text("email") else { return }
            drafts = saved.array
            destination = ""
            if drafts.isEmpty { store.showToast(String(localized: "No unfinished edits.")) }
        }
    }

    private func resume(_ draft: JSON) {
        let request: JSON = ["budgetId": draft["budgetId"], "id": draft["editorId"],
                             "epoch": draft["epoch"], "revision": draft["review"]["revision"]]
        run(String(localized: "Purchase saved in the private copy.")) {
            _ = try await store.service("editor_resume", request)
            drafts.removeAll { $0 == draft }
            store.reload()
        }
    }

    private func discard(_ draft: JSON) {
        let request: JSON = ["budgetId": draft["budgetId"], "id": draft["editorId"], "epoch": draft["epoch"]]
        run {
            _ = try await store.service("editor_discard", request)
            drafts.removeAll { $0 == draft }
        }
    }

    /// The open budgets, in a section for each kind once there's more than one kind: saved work to
    /// look at, the person's own (with New budget), and the ones shared with them.
    @ViewBuilder private func budgetsSection(busy: Bool) -> some View {
        let kept = budgets.filter { !LibraryTrash.holds($0) }
        let attention = kept.filter { $0.text("group") == "attention" }
        let guest = kept.filter { $0.text("group") == "guest" }
        let mine = kept.filter { !["attention", "guest"].contains($0.text("group")) }
        if !attention.isEmpty {
            Section { budgetRows(attention) } header: { Text(verbatim: attention[0].text("groupTitle")) }
        }
        Section {
            budgetRows(mine)
            if store.budget == nil {
                NavigationLink { AccountSyncView() } label: { Label("Account & sync", systemImage: "icloud") }
            }
            if guest.isEmpty { sharingRow }
            Button { creating = true } label: { Label("New budget", systemImage: "plus") }
                .disabled(busy)
        } header: {
            if let first = mine.first, !(attention.isEmpty && guest.isEmpty) { Text(verbatim: first.text("groupTitle")) } else { Text("Budgets") }
        } footer: {
            Text("Each has its own history, bank links, assistant chats and backups. Hold a budget for library actions. Swipe to move it to Trash.")
        }
        if !guest.isEmpty {
            Section { budgetRows(guest); sharingRow } header: { Text(verbatim: guest[0].text("groupTitle")) }
        }
    }

    private func budgetRows(_ rows: [JSON]) -> some View {
        ForEach(rows, id: \.idText) { (entry: JSON) in
            budgetRow(entry)
            if entry.flag("recoveryCopy") && entry.text("closed").isEmpty {
                Button { review(entry) } label: { Label("Review saved work", systemImage: "square.and.pencil") }
            }
        }
    }

    @ViewBuilder private var sharingRow: some View {
        if !sync.shared.isEmpty {
            Button { focusedBudget = store.openAccess?.id ?? ""; sharing = true } label: { Label("Shared budgets", systemImage: "person.2") }
        }
    }

    /// Budgets in Trash, apart from the others: restore one, or delete it for good.
    private func trashSection(busy: Bool) -> some View {
        let onDevice = budgets.count(where: LibraryTrash.emptied)
        return Section {
            if onDevice > 0 {
                Button(role: .destructive) { emptying = true } label: {
                    LibraryRowLabel(title: "Empty Trash", detail: "\(onDevice) budgets in Trash on this device", symbol: "trash.slash", tint: .urNegative)
                }
                .disabled(busy)
            }
            ForEach(budgets.filter(LibraryTrash.holds), id: \.idText) { (entry: JSON) in budgetRow(entry) }
        } header: {
            Text("Trash")
        } footer: {
            Text("Restore a budget, or delete it permanently.")
        }
    }

    private func freshStartSection(busy: Bool) -> some View {
        Section {
            Button { freshStarting = true } label: {
                LibraryRowLabel(title: "Make a fresh start", detail: "Carry balances, categories and targets into a new budget; this one stays in the library", symbol: "sparkles")
            }
            .disabled(busy || store.budget == nil)
        } header: {
            Text("Start a new plan")
        }
    }

    private func backupSettingsSection(busy: Bool) -> some View {
        let retention = Binding<Int>(get: { keep }, set: { setRetention($0) })
        return Section {
            Button { backUp() } label: {
                LibraryRowLabel(title: "Back up now", detail: "A complete copy to save or share", symbol: "externaldrive.badge.plus")
            }
            .disabled(busy || store.budget == nil)
            Picker("Backups to keep", selection: retention) {
                ForEach(LibrarySettings.retentionChoices, id: \.keep) { (choice: (keep: Int, label: String)) in
                    Text(choice.label).tag(choice.keep)
                }
            }
            .disabled(busy || !loaded || store.budget == nil)
        } header: {
            Text("Backups & recovery")
        } footer: {
            Text("Applies to each budget's automatic and manual backups. Older copies are removed when a new backup is made.")
        }
    }

    private func backupsSection(busy: Bool, name: String?, excess: Int) -> some View {
        let removeTitle = String(localized: "Remove \(excess) older backups", locale: .app)
        return Section {
            if loaded && backups.isEmpty {
                Text("No backups yet.").foregroundStyle(Color.secondary)
            }
            ForEach(backups) { (backup: LibraryBackup) in backupRow(backup, busy: busy) }
            if excess > 0 {
                Button(role: .destructive) { pruning = true } label: {
                    Label(removeTitle, systemImage: "trash")
                }
                .disabled(busy)
            }
        } header: {
            if let name { Text("Backups of \(name)") } else { Text("Backups of this budget") }
        } footer: {
            Text("Safety copies are made before a restore, an import or sync replaces this budget. Restoring one backs up the current budget first.")
        }
    }

    // MARK: Rows

    private func budgetRow(_ entry: JSON) -> some View {
        let trashed = ["trashed", "purged"].contains(entry.text("lifecycle"))
        let remote = ["remote", "evicted"].contains(entry.text("availability"))
        let recovery = entry.text("lifecycle") == "recovery"
        let readable = entry.text("closed").isEmpty
        let manageable = entry["access"].flag("canManage", true)
        let resuming = trashed && entry.text("status") == "waiting"
        let account = entry.text("scope") == "account"
        // Learn's practice budget: kept on this device, never offered to sync.
        let practice = GuidePractice.isPractice(entry: entry.text("id"))
        // Where it's kept, after its currency; one kept only here says so once signed in, when others may not be.
        let kept = libraryStatus(entry.text("status"))
        let place = !readable ? libraryStatus("locked")
            : recovery || practice || kept == libraryStatus("local_only") && (sync.status?.text("email") ?? "").isEmpty ? "" : kept
        // What needs a sentence. A copy kept after sync was reset or its account copy went away comes back
        // with a tap; a budget made by a newer UrBudget (Brief 01) stays closed here, and every other still opens.
        let note = entry.flag("updateRequired") && !trashed ? String(localized: "Update UrBudget on this device to open this budget. Your other budgets stay available.")
            : recovery && readable ? String(localized: "Tap to recover your saved work as a separate copy.")
            : practice ? String(localized: "Practice budget") + " · " + String(localized: "The practice budget isn't synced.") : ""
        return Button {
            if recovery && readable { libraryAction("recover", entry) }
            else if readable && !trashed { open(entry) }
        } label: {
            LibraryBudgetLabel(entry: entry, place: place, note: note)
        }
        .contextMenu {
            if !recovery && !remote && !entry.flag("missing") && entry["access"].flag("canWrite", true) {
                Button("Recover unfinished edits") { review(entry) }
            }
            if !trashed && !recovery {
                if readable && !entry.flag("updateRequired") {
                    Button { open(entry) } label: { Label("Open", systemImage: "folder") }
                }
                if readable && !entry["access"].text("roleLabel").isEmpty {
                    Button { focusedBudget = entry.text("id"); sharing = true } label: { Label("Manage sharing", systemImage: "person.2") }
                }
                if readable && account && !remote && !entry.flag("pending") {
                    Button { libraryAction("evict", entry) } label: { Label("Remove download", systemImage: "icloud") }
                }
                if !account && !practice && sync.status?["sync"]["protocol"].int == 2 {
                    Button("Add to account sync") {
                        run {
                            _ = try await store.service("sync_enable", ["enabled": true, "ids": [entry["id"]]])
                        }
                    }
                }
                if manageable {
                    Button(role: .destructive) { deleting = entry } label: { Label("Move to Trash", systemImage: "trash") }
                }
            } else if readable && manageable && entry.text("lifecycle") == "trashed" && !resuming {
                Button { libraryAction("restore", entry) } label: { Label("Restore", systemImage: "arrow.uturn.backward") }
            }
            if (recovery && readable) || (readable && manageable && trashed && !remote && !entry.flag("missing")) {
                Button { libraryAction("recover", entry) } label: { Label("Recover as a new budget", systemImage: "doc.on.doc") }
            }
            if LibraryTrash.onDeviceOnly(entry) {
                Button(role: .destructive) { purging = entry } label: { Label("Delete permanently", systemImage: "trash.slash") }
            }
        }
        .swipeActions {
            if manageable && !trashed && !recovery { Button(role: .destructive) { deleting = entry } label: { Label("Trash", systemImage: "trash") } }
            if LibraryTrash.onDeviceOnly(entry) { Button(role: .destructive) { purging = entry } label: { Label("Delete", systemImage: "trash.slash") } }
        }
        .swipeActions(edge: .leading) {
            if readable && manageable && entry.text("lifecycle") == "trashed" && !resuming {
                Button { libraryAction("restore", entry) } label: { Label("Restore", systemImage: "arrow.uturn.backward") }.tint(.urAccent)
            }
        }
    }

    private func libraryStatus(_ value: String) -> String {
        switch value {
        case "Saved on this device", "local_only": return String(localized: "Saved on device")
        case "In Trash": return String(localized: "Trash")
        case "Waiting", "queued", "waiting", "conflict", "Deletion waiting": return String(localized: "Waiting to sync")
        case "Available online", "Download removed": return String(localized: "Available to download")
        case "Synced", "synced", "uploaded", "downloaded", "merged": return String(localized: "Synced")
        case "Needs attention", "error", "recovery": return String(localized: "Sync needs you")
        case "locked", "paused", "signed_out": return String(localized: "Sync paused")
        default: return value
        }
    }

    private func libraryAction(_ action: String, _ entry: JSON, secret: String? = nil) {
        if action == "recover" && entry.flag("previousKey") && secret == nil { priorCopy = entry; return }
        let email = sync.status?.text("email")
        run {
            var params: JSON = ["id": entry["id"]]
            if let secret { params["previousSecret"] = .string(secret) }
            let result = try await store.service("library_" + action, params)
            if !result.text("recoveredId").isEmpty && email == sync.status?.text("email") {
                destination = result.text("recoveredId")
                let saved = try await store.service("editor_recovery", ["budgetId": result["recoveredId"]])
                if email == sync.status?.text("email") { drafts = saved.array }
            }
            // Gone for good: its saved views go too, for every profile (SavedViews).
            if action == "purge" { SavedViews.forget(.standard, budget: SavedViews.key(of: entry)) }
            store.reload()
            sync.syncSoon()
        }
    }

    private func backupRow(_ backup: LibraryBackup, busy: Bool) -> some View {
        HStack(spacing: 12) {
            Image(systemName: backup.portable ? "doc.text" : "clock.arrow.circlepath")
                .foregroundStyle(Color.secondary)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(backup.title)
                Text(backup.detail).font(.footnote).foregroundStyle(Color.secondary)
            }
            .accessibilityElement(children: .combine)
            Spacer(minLength: 8)
            Button("Restore") { confirmRestore(backup) }
                .fontWeight(.semibold)
                .buttonStyle(.borderless)
                .disabled(busy || store.revision.isEmpty)
                .accessibilityLabel("Restore the backup from \(backup.title)")
        }
        .contextMenu {
            Button { confirmRestore(backup) } label: { Label("Restore", systemImage: "arrow.counterclockwise") }
                .disabled(busy || store.revision.isEmpty)
            if backup.portable {
                // While amounts are hidden it asks first (AmountPrivacy): the backup has the real figures.
                if AmountPrivacy.shared.hidden {
                    Button {
                        RealValuesRequest.ask(.share, into: $realValues) { WebPresenter.share(URL(fileURLWithPath: backup.path)) }
                    } label: { Label("Share", systemImage: "square.and.arrow.up") }
                } else {
                    ShareLink(item: URL(fileURLWithPath: backup.path)) { Label("Share", systemImage: "square.and.arrow.up") }
                }
            }
        }
    }

    private func recoverySection(_ recovery: JSON, busy: Bool) -> some View {
        let matches = recovery["matches"].bool
        return Section {
            Notice(text: matches
                   ? String(localized: "Some changes weren't saved. Restore them to continue where you left off, or keep the saved budget.")
                   : String(localized: "Some changes weren't saved, and the budget has changed since. Export them to compare, or keep the saved budget."),
                   tone: "attention", icon: "exclamationmark.triangle.fill")
                .listRowInsets(EdgeInsets())
                .listRowBackground(Color.clear)
            if matches {
                Button { restoreRecovery() } label: { Label("Restore changes", systemImage: "arrow.uturn.backward.circle") }
                    .disabled(busy)
            }
            Button { exportRecovery(recovery) } label: { Label("Export them", systemImage: "square.and.arrow.up") }
                .disabled(busy)
            Button(role: .destructive) { discarding = true } label: { Label("Keep saved budget", systemImage: "xmark.circle") }
                .disabled(busy)
        } header: {
            Text("Unsaved changes")
        }
    }

    // MARK: Actions

    /// Everything is read first and shown together, rather than section by section as each answer
    /// arrives; a change after that (a budget added, a backup made) moves the rest along.
    private func read() async throws -> LibraryState {
        var state = LibraryState()
        state.budgets = try await store.listBudgets()
        SavedViews.forgetPurged(.standard, entries: state.budgets)
        guard store.budget != nil, LibraryAccess.canManageOpenBudget(state.budgets) else { return state }
        state.canManage = true
        do {
            state.backups = try await store.service("list_backups").array.filter(\.isObject).map(LibraryBackup.init)
            state.keep = Int(try await store.service("backup_retention").int)
        } catch is CancellationError {
            throw CancellationError()
        } catch let error as AppError where error.code == "OWNER_REQUIRED" {
            // A permission change between reads must not hide the rest of the catalog.
            state.canManage = false
            return state
        } catch {
            state.backupError = error.localizedDescription
        }
        if let value = try? await store.service("read_recovery"), value["budget"].isObject { state.recovery = value }
        return state
    }

    /// Runs one library action at a time, reporting failure in the app's alert, then reloads the lists.
    private func run(_ success: String? = nil, _ work: @escaping @MainActor () async throws -> Void) {
        guard !working else { return }
        working = true
        Task {
            do {
                try await work()
                if let success { store.showToast(success) }
            } catch {
                store.error = error.localizedDescription
            }
            working = false
            reads += 1
        }
    }

    private func open(_ entry: JSON) {
        guard !store.busy, !entry.flag("updateRequired"), !entry.flag("missing") || ["remote", "evicted"].contains(entry.text("availability")) else { return }
        let id = entry.text("id"), name = entry.text("name")
        run(String(localized: "Opened \(name)")) {
            try await store.perform { repository in ((), try await repository.open(id: id)) }
        }
    }

    /// Deletes for good every budget in Trash that lives only on this device.
    private func emptyTrash() {
        run {
            let trash = try await store.listBudgets().filter { ["trashed", "recovery"].contains($0.text("lifecycle")) }
            let result = try await store.service("library_empty_trash")
            let left = Set(try await store.listBudgets().filter { $0.text("lifecycle") != "purged" }.map { $0.text("id") })
            for entry in trash where !left.contains(entry.text("id")) { SavedViews.forget(.standard, budget: SavedViews.key(of: entry)) }
            store.reload()
            if let failed = result.rows("failed").first {
                throw AppError(failed.text("error"))
            }
            store.showToast(String(localized: "\(Int(result.long("deleted"))) budgets deleted", locale: .app))
        }
    }

    private func delete(_ entry: JSON) {
        let id = entry.text("id"), name = entry.text("name")
        run(String(localized: "Deleted \(name)")) {
            let left = try await store.deleteBudget(id: id)
            change { $0.budgets = left }
        }
    }

    /// The engine carries the open budget's accounts, categories and pending activity into a new one, which then opens.
    private func freshStart(name: String, asOf: String) {
        let params: JSON = ["name": .string(name.trimmingCharacters(in: .whitespaces)), "asOf": .string(asOf)]
        run(String(localized: "Fresh start created")) {
            try await store.perform { repository in
                let (id, _) = try await repository.saving("fresh_start", params)
                return ((), try await repository.open(id: id.string))
            }
            // Set up already, in the budget it came from.
            SetupMarks.shared.set(store.budgetKey, SetupMark(card: false))
        }
    }

    private func backUp() {
        run(String(localized: "Backup created")) { _ = try await store.service("backup_database") }
    }

    private func setRetention(_ value: Int) {
        let previous = keep
        change { $0.keep = value }
        run {
            do {
                _ = try await store.service("set_backup_retention", ["keep": .int(Int64(value))])
            } catch {
                change { $0.keep = previous }
                throw error
            }
        }
    }

    private func prune() {
        let count = keep
        run {
            let removed = try await store.service("prune_backups", ["keep": .int(Int64(count))]).int
            store.showToast(String(localized: "Removed \(removed) backups", locale: .app))
        }
    }

    private func confirmRestore(_ backup: LibraryBackup) {
        restoreToken = store.revision
        restoring = backup
    }

    /// Restores a backup file in the edit queue with the revision that was showing, so a newer change stops it.
    private func restore(_ backup: LibraryBackup) {
        let params: JSON = ["path": .string(backup.path), "expectedToken": .string(restoreToken)]
        run(String(localized: "Backup restored")) { _ = try await store.saving("restore_backup_file", params) }
    }

    /// Saves the unsaved changes as one edit, the way every other change is saved, so Undo takes
    /// them back (`restore_recovery`); the store works out the change and lets the file go. One
    /// that touches reconciled entries is reviewed first.
    private func restoreRecovery() {
        let store = store
        run {
            do {
                try await store.restoreRecovery()
                store.showToast(String(localized: "Unsaved changes restored"))
            } catch is ReviewDeclined {
                // Later at its review: nothing was saved, and the changes are still offered here.
            }
        }
    }

    private func discardRecovery() {
        run(String(localized: "Unsaved changes discarded")) {
            _ = try await store.service("discard_recovery")
            change { $0.recovery = nil }
        }
    }

    private func exportRecovery(_ recovery: JSON) {
        let budget = recovery["budget"]
        let data = (try? JSONSerialization.data(withJSONObject: budget.foundation, options: [.prettyPrinted, .sortedKeys])) ?? budget.data()
        export = LibraryExport(file: TextFile(data: data), type: .json, name: "UrBudget-unsaved-changes-\(Dates.today).json",
                               done: String(localized: "Unsaved changes exported"))
        RealValuesRequest.ask(.export, into: $realValues) { exporting = true }
    }

    private func present<Value>(_ value: Binding<Value?>) -> Binding<Bool> {
        Binding(get: { value.wrappedValue != nil }, set: { if !$0 { value.wrappedValue = nil } })
    }
}

/// A budget in the library: its initials and name, then on one line whose it is, its currency, when it
/// was last opened and where it's kept; a sentence under them when there's something to know.
private struct LibraryBudgetLabel: View {
    var entry: JSON
    var place = ""
    var note = ""
    @ScaledMetric(relativeTo: .body) private var badge: CGFloat = 40

    var body: some View {
        let current = entry.flag("current")
        let missing = entry.flag("missing")
        HStack(spacing: 12) {
            Text(initials(entry.text("name")))
                .font(.subheadline.weight(.bold))
                .foregroundStyle(current ? Color.white : Color.secondary)
                .frame(width: badge, height: badge)
                .background(current ? Color.urAccent : Color.urZero, in: RoundedRectangle(cornerRadius: badge / 4, style: .continuous))
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(entry.text("name")).foregroundStyle(Color.primary)
                Text(subtitle).font(.footnote).foregroundStyle(missing ? Color.urNegative : Color.secondary)
                if !note.isEmpty { Text(verbatim: note).font(.footnote).foregroundStyle(Color.secondary) }
            }
            Spacer(minLength: 8)
            if current {
                Text(String(localized: "state.open", defaultValue: "Open", comment: "Something that is open now (a state, not a button)."))
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(Color.urAccent)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 3)
                    .background(Color.urAccent.opacity(0.14), in: Capsule())
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }

    private var subtitle: String {
        let status: String
        if entry.flag("current") {
            status = String(localized: "Open now")
        } else if entry.flag("missing") {
            status = String(localized: "File missing")
        } else if let opened = LibraryDates.instant(entry.text("lastOpened")) {
            let when = opened.formatted(.relative(presentation: .named).locale(.app))
            status = String(localized: "Opened \(when)", comment: "When a budget was last opened, as in “Opened 2 hours ago”.")
        } else {
            status = String(localized: "On this device")
        }
        let whose = entry.text("closed").isEmpty ? entry["access"].text("roleLabel") : ""
        return [entry.text("copyLabel"), whose, entry.text("currency"), status, place].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    private func initials(_ name: String) -> String {
        let letters = name.filter { $0.isLetter || $0.isNumber }.prefix(2).uppercased()
        return letters.isEmpty ? "UB" : letters
    }
}

/// A row's title over a line about it, with an icon.
private struct LibraryRowLabel: View {
    var title: LocalizedStringKey
    var detail: LocalizedStringKey
    var symbol: String
    /// The title's colour, for a row that deletes.
    var tint: Color = .primary

    var body: some View {
        Label {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).foregroundStyle(tint)
                Text(detail).font(.footnote).foregroundStyle(Color.secondary)
            }
        } icon: {
            Image(systemName: symbol).foregroundStyle(tint == .primary ? Color.urAccent : tint)
        }
    }
}

private struct NewBudgetForm: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(BudgetStore.self) private var store
    @State private var name = String(localized: "My budget")
    @State private var currency: String
    @State private var sample = false
    @State private var localOnly = false
    @State private var template = BudgetTemplate.defaultID
    @State private var edits = FormEdits()

    /// `currency` is the open budget's, which a new budget starts on from the sheet's first
    /// frame; with no budget open, it's the device's.
    init(currency: String?) {
        _currency = State(initialValue: currency ?? Locale.current.currency?.identifier ?? "SAR")
    }

    var body: some View {
        FormSheet(title: String(localized: "New budget"), confirm: String(localized: "Create"),
                  enabled: LibrarySettings.validName(name) && LibraryCurrencies.valid(currency), edits: edits) {
            let options = (name, currency, sample, localOnly, template)
            try await store.perform { repository in
                ((), try await repository.create(name: options.0, currency: options.1, sample: options.2, localOnly: options.3, template: options.4))
            }
        } content: {
            Section {
                TextField("Budget name", text: $name).wordsCapitalized()
                LibraryCurrencyPicker(selection: $currency)
                Toggle("Start with sample money", isOn: $sample)
                // The sample brings its own categories.
                if !sample { TemplatePicker(selection: $template) }
                Toggle("Keep this budget only on this device", isOn: $localOnly)
            } footer: {
                Text("The new budget opens with its own accounts, categories and history. This one stays in the library.")
            }
        }
        .notingEdits(edits, ["name": .string(name), "currency": .string(currency), "sample": .bool(sample), "localOnly": .bool(localOnly), "template": .string(template)])
        .sheetDetents([.medium, .large])
    }
}

private struct FreshStartForm: View {
    var onCreate: (String, String) -> Void
    @State private var name: String
    @State private var asOf = Dates.today
    @State private var edits = FormEdits()

    /// The name starts on the one suggested, so the sheet's first frame has it.
    init(defaultName: String, onCreate: @escaping (String, String) -> Void) {
        self.onCreate = onCreate
        _name = State(initialValue: defaultName)
    }

    var body: some View {
        FormSheet(title: String(localized: "Make a fresh start"), confirm: String(localized: "Create"), enabled: LibrarySettings.validName(name), edits: edits) {
            onCreate(name, asOf)
        } content: {
            Section {
                TextField("New budget name", text: $name).wordsCapitalized()
                DayPicker(title: String(localized: "Start date"), iso: $asOf)
            } footer: {
                Text("The shared engine carries account balances, categories, targets and pending activity into a separate budget. Cleared transactions up to the start date become opening balances. Your original remains in this library.")
            }
        }
        .notingEdits(edits, ["name": .string(name), "asOf": .string(asOf)])
        .sheetDetents([.medium, .large])
    }
}
