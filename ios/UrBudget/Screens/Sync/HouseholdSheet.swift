import SwiftUI

/// Preserve the scope the user reviewed. Never attach an invitation to an unrelated operation.
func householdRequest(_ request: JSON, account: String, recipient: String, code: String) -> JSON {
    var params = request
    params["forEmail"] = .string(account)
    switch request.text("action") {
    case "invite": params["email"] = .string(recipient.trimmingCharacters(in: .whitespacesAndNewlines))
    case "preview", "decline", "accept": params["invitation"] = .string(code.trimmingCharacters(in: .whitespacesAndNewlines))
    default: break
    }
    return params
}

struct HouseholdSheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(SyncCoordinator.self) private var sync
    @Environment(\.dismiss) private var dismiss
    let account: String
    let unlocked: Bool
    let initialCode: String
    let changed: (String, String?) -> Void

    @State private var panel: JSON = [:]
    @State private var preview: JSON?
    @State private var choice: JSON?
    @State private var title = ""
    @State private var recipient = ""
    @State private var code = ""
    @State private var issued: JSON?
    @State private var copied = false
    @State private var busy = false
    @State private var error: String?
    @State private var operation: Task<Void, Never>?

    var body: some View {
        NavigationStack {
            CompactForm {
                if let error { FormErrorView(message: error) }
                if let issued {
                    Section {
                        Text(issued.text("notice"))
                        Button {
                            UIPasteboard.general.setItems([["public.utf8-plain-text": issued.text("invitation")]],
                                options: [.localOnly: true, .expirationDate: Date().addingTimeInterval(300)])
                            copied = true
                        } label: {
                            if copied { Label("Copied", systemImage: "checkmark") }
                            else { Label("Copy", systemImage: "doc.on.doc") }
                        }
                    }
                } else if let choice {
                    confirmation(choice)
                } else if let preview {
                    Section { member(preview) }
                } else {
                    management
                }
            }
            .disabled(busy)
            .navigationTitle("Shared budgets")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    if choice != nil || preview != nil {
                        Button("Cancel") {
                            if choice != nil { choice = nil; recipient = "" }
                            else { preview = nil; code = ""; changed("", nil) }
                        }.disabled(busy)
                    } else {
                        Button("Done") {
                            if issued != nil { issued = nil }
                            else { changed("", nil); dismiss() }
                        }.disabled(busy)
                    }
                }
            }
            .pageProgress(updating: busy)
        }
        .interactiveDismissDisabled(busy || issued != nil)
        .onAppear { code = initialCode; run(syncNow: false) }
        .onDisappear { operation?.cancel() }
    }

    @ViewBuilder private var management: some View {
        Section {
            Text("Shared budgets are encrypted for their members. The owner pays for sync. Update all devices before editing. Older apps may stop syncing an edited budget.")
                .font(.subheadline).foregroundStyle(Color.secondary)
            if !panel.text("join").isEmpty {
                SecureField(panel.text("join"), text: $code).textInputAutocapitalization(.never).autocorrectionDisabled()
                Button("Review") { run(["action":"preview"]) }.disabled(code.isEmpty || code.utf8.count > 2048)
            }
            if !panel.text("notice").isEmpty { Text(panel.text("notice")) }
        }
        ForEach(Array(panel["rows"].array.enumerated()), id: \.offset) { _, row in
            Section {
                member(row)
                ForEach(Array(row["people"].array.enumerated()), id: \.offset) { _, person in
                    member(person, parent: row.text("title"))
                }
            }
        }
        Section {
            if unlocked { Button("Sync now") { run() } }
            else { Button("Try again") { run() } }
        }
    }

    @ViewBuilder private func member(_ row: JSON, parent: String? = nil) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(row.text("title")).fontWeight(.semibold)
            Text(row.text("info")).font(.footnote).foregroundStyle(Color.secondary)
        }
        ForEach(Array(row["actions"].array.enumerated()), id: \.offset) { _, action in
            Button(action.text("label")) {
                title = [parent, row.text("title")].compactMap { $0 }.joined(separator: " · ")
                choice = action
                error = nil
            }
        }
    }

    private func confirmation(_ action: JSON) -> some View {
        let inviting = action["request"].text("action") == "invite"
        return Section {
            Text(title).fontWeight(.semibold)
            if !action.text("detail").isEmpty { Text(action.text("detail")) }
            if inviting {
                TextField("Email address", text: $recipient).keyboardType(.emailAddress)
                    .textInputAutocapitalization(.never).autocorrectionDisabled()
            }
            Button(action.text("label")) { run(action["request"]) }
                .disabled(inviting && !recipient.contains("@"))
        }
    }

    private func run(_ request: JSON? = nil, syncNow: Bool = true) {
        guard !busy else { return }
        busy = true
        error = nil
        operation = Task {
            defer { busy = false }
            do {
                if let request {
                    let params = householdRequest(request, account: account, recipient: recipient, code: code)
                    let reply = try await store.service("sync_membership", params)
                    try Task.checkCancellation()
                    choice = nil
                    recipient = ""
                    if !reply["preview"].object.isEmpty { preview = reply["preview"]; return }
                    if reply.flag("needsSync") { changed(code, panel.text("setup")); dismiss(); return }
                    code = ""
                    preview = nil
                    changed("", nil)
                    if !reply.text("invitation").isEmpty { issued = reply; copied = false }
                }
                panel = [:]
                if unlocked && syncNow { _ = try await sync.syncNow() }
                try Task.checkCancellation()
                panel = try await store.service("sync_household", ["forEmail": .string(account)])
            } catch is CancellationError {
                return
            } catch {
                choice = nil
                self.error = error.localizedDescription
            }
        }
    }
}
