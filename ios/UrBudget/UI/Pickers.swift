import SwiftUI

/// One entry of the category picker, prepared once per budget so typing a search does no JSON work.
private struct PickerEntry: Identifiable {
    var id: String
    var name: String
    var group: String
    var available: Int64?
    var status: String
    /// Its subcategories a line may choose, when the picker offers them.
    var children: [PickerChild] = []
}

private struct PickerChild: Identifiable {
    var subcategory: Subcategory
    var name: String
    var path: String
    var search: String
    var id: String { subcategory.id }
}

/// A category list's subcategories, for a spending line: `selected` is the line's child as it is
/// (kept and shown, archived too, while its category stays chosen); `eligible` whether the line can
/// carry one. Choosing a child calls `pick` with its category; the category alone is the list's own
/// `onPick`, which clears the detail.
struct ChildOffer {
    var selected: String?
    var eligible: Bool
    var pick: (_ category: String, _ subcategory: String) -> Void
}

/// A subcategory chosen through `choose` and `PickedAfterSearch`, which carry one string.
private let childPrefix = "\u{0}sc:"

/// Choosing a category: search, then the groups with each category's Available pill, as YNAB's
/// picker shows them. Unassigned and Uncategorized come first when offered; hidden categories last.
struct CategoryPicker: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var typeSize
    var title: String
    var selected: String
    var includeUnassigned = false
    var includeUncategorized = false
    var includePayment = true
    /// Hidden categories, last in the list; a review's purchase can't take one.
    var includeHidden = true
    /// A category to leave out, such as the one being deleted.
    var excluding = ""
    /// Offers to create a category named as the search, when none matches it.
    var allowsCreate = false
    var onSplit: (() -> Void)?
    /// A spending line's subcategories, listed under each category once its own button opens them.
    var children: ChildOffer?
    var onPick: (String) -> Void
    @State private var search = ""
    /// The categories whose subcategories are listed.
    @State private var opened: Set<String>?
    @State private var searching = false
    @State private var creating: String?
    /// The category just created, chosen once its sheet has gone (choosing pops this picker, which
    /// mustn't happen while the sheet and the search field are still being put away).
    @State private var created: String?
    /// A choice made while searching, reported once the search has closed (see `PickedAfterSearch`).
    @State private var picked: String?

    private var groups: [(name: String, entries: [PickerEntry])] {
        guard let budget = store.budget else { return [] }
        var totals: [String: JSON] = [:]
        for row in store.summary?.rows("categories") ?? [] { totals[row.text("id")] = row }
        let query = search.trimmingCharacters(in: .whitespaces).lowercased()
        let index = children?.eligible == true ? store.subcategories : nil
        let own = heldChild
        return orderedGroups(budget) { (includePayment || $0.text("paymentAccountId").isEmpty) && (includeHidden || !$0.flag("hidden")) && $0.text("id") != excluding }.compactMap { group in
            let entries = group.categories.map { c -> PickerEntry in
                let id = c.text("id")
                // The line's own archived child stays listed while it's chosen; no other archived one is offered.
                let list = (index?.activeChildren(id) ?? []) + [own].compactMap { $0?.archived == true && $0?.categoryId == id ? $0 : nil }
                let kids = list.map { s in
                    PickerChild(subcategory: s, name: index!.displayName(s), path: index!.pathText(s), search: "\(s.name) \(c.text("name")) › \(s.name)".lowercased())
                }
                return PickerEntry(id: id, name: c.text("name"), group: group.name, available: totals[id]?.long("available"),
                                   status: CategoryStatus(summary: totals[id]).status, children: kids)
            }.filter { query.isEmpty || "\($0.name) \($0.group)".lowercased().contains(query) || $0.children.contains { $0.search.contains(query) } }
            return entries.isEmpty ? nil : (group.name, entries)
        }
    }

    /// The line's own child while it holds under the chosen category.
    private var heldChild: Subcategory? {
        guard let children, children.eligible, let id = children.selected, let s = store.subcategories.get(id), s.categoryId == selected else { return nil }
        return s
    }

    private func report(_ value: String) {
        if value.hasPrefix(childPrefix), let children {
            let id = String(value.dropFirst(childPrefix.count))
            if let s = store.subcategories.get(id) { children.pick(s.categoryId, id) }
        } else {
            onPick(value)
        }
    }

    var body: some View {
        let currency = store.currency
        // Worked out once for the list and for what follows it.
        let groups = groups
        // When any category opens its subcategories, every row keeps the chevron's room, so the
        // Available pills stay in one column.
        let slot = search.trimmingCharacters(in: .whitespaces).isEmpty && groups.contains { $0.entries.contains { !$0.children.isEmpty } }
        AppList {
            if search.isEmpty && (onSplit != nil || includeUnassigned || includeUncategorized) {
                Section {
                    if let onSplit {
                        Button { onSplit() } label: { Label("Split between categories", systemImage: "arrow.triangle.branch") }
                    }
                    if includeUnassigned {
                        row(id: Unassigned, name: String(localized: "Unassigned"), detail: String(localized: "Available to assign"),
                            available: store.summary?.long("readyToAssign"),
                            status: nil, currency: currency, slot: slot)
                    }
                    if includeUncategorized {
                        row(id: "", name: String(localized: "Uncategorized"), detail: nil, available: nil, status: nil, currency: currency, slot: slot)
                    }
                }
            }
            let query = search.trimmingCharacters(in: .whitespaces).lowercased()
            let held = heldChild
            let open = opened ?? Set([held?.categoryId].compactMap { $0 })
            ForEach(groups, id: \.name) { group in
                Section(groupDisplayName(group.name)) {
                    ForEach(group.entries) { entry in
                        if query.isEmpty || "\(entry.name) \(entry.group)".lowercased().contains(query) {
                            row(id: entry.id, name: entry.name, detail: nil, available: entry.available, status: entry.status, currency: currency,
                                chosen: entry.id == selected && held == nil, count: query.isEmpty ? entry.children.count : 0, open: open.contains(entry.id),
                                slot: slot) {
                                opened = open.symmetricDifference([entry.id])
                            }
                        }
                        // Under its category a child is named alone (VoiceOver hears its path); found by search, by its path,
                        // with its category's Available as the category's.
                        let listed = !query.isEmpty ? entry.children.filter { $0.search.contains(query) } : open.contains(entry.id) ? entry.children : []
                        ForEach(listed) { child in
                            childRow(child, in: entry, searching: !query.isEmpty, chosen: held?.id == child.id, currency: currency)
                        }
                    }
                }
            }
            let typed = search.trimmingCharacters(in: .whitespaces)
            let exact = groups.contains { $0.entries.contains { $0.name.caseInsensitiveCompare(typed) == .orderedSame } }
            if allowsCreate && !typed.isEmpty && !exact {
                Section {
                    Button {
                        searching = false
                        creating = typed
                    } label: { Label("Create “\(typed)”", systemImage: "plus.circle.fill") }
                }
            } else if groups.isEmpty && !search.isEmpty {
                ContentUnavailableView.search(text: search)
            }
        }
        .groupedList()
        // At the top of the list, as on Android, where iOS 26 would float it over the last rows.
        .searchable(text: $search, isPresented: $searching, placement: .navigationBarDrawer(displayMode: .always),
                    prompt: allowsCreate ? Text("Search or create a category") : Text("Search categories"))
        .modifier(PickedAfterSearch(searching: $searching, picked: $picked, report: report))
        .navigationTitle(title)
        .inlineTitle()
        .sheet(item: Binding(get: { creating.map { IdentifiedText(value: $0) } }, set: { creating = $0?.value }), onDismiss: {
            guard let id = created else { return }
            created = nil
            onPick(id)
        }) { item in
            NewCategoryForm(presetName: item.value, groups: store.budget.map { spendingGroupNames($0) } ?? []) { id in created = id }
        }
    }

    /// `slot`: the room of the subcategories' chevron kept on a row without one.
    private func row(id: String, name: String, detail: String?, available: Int64?, status: String?, currency: String,
                     chosen: Bool? = nil, count: Int = 0, open: Bool = false, slot: Bool = false, toggle: (() -> Void)? = nil) -> some View {
        let chosen = chosen ?? (id == selected)
        let names = VStack(alignment: .leading, spacing: 2) {
            Text(name).fontWeight(chosen ? .semibold : .regular).foregroundStyle(Color.primary)
            if let detail { Text(detail).font(.footnote).foregroundStyle(Color.secondary) }
        }
        let figures = HStack {
            if chosen { Image(systemName: "checkmark").foregroundStyle(Color.urAccent).fontWeight(.semibold).accessibilityHidden(true) }
            if let available {
                AvailablePill(text: money(available, currency), status: status ?? (available < 0 ? "negative" : available > 0 ? "positive" : "zero"))
            }
        }
        return HStack(spacing: 0) {
            Button {
                choose(id, searching: $searching, picked: $picked, report: report)
            } label: {
                Group {
                    // At accessibility sizes the pill goes under the name, as the budget rows
                    // stack, so the name keeps the row's width and isn't broken mid-word.
                    if typeSize.isAccessibilitySize {
                        VStack(alignment: .leading, spacing: 4) {
                            names
                            HStack {
                                Spacer(minLength: 0)
                                figures
                            }
                        }
                    } else {
                        HStack {
                            names
                            Spacer()
                            figures
                        }
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityValue(count > 0 ? Text("\(count) subcategories") : Text(""))
            .accessibilityAddTraits(chosen ? .isSelected : [])
            // Its subcategories open with their own button, so choosing the category itself stays one tap.
            if count > 0, let toggle {
                Button(action: toggle) {
                    Image(systemName: open ? "chevron.up" : "chevron.down")
                        .font(.footnote.weight(.semibold)).foregroundStyle(Color.secondary)
                        .frame(width: 44, height: 44).contentShape(Rectangle())
                }
                .buttonStyle(.borderless)
                .accessibilityLabel(open ? Text("Hide subcategories of \(name)") : Text("Show subcategories of \(name)"))
                .accessibilityIdentifier("subcategories-toggle")
            } else if slot {
                Color.clear.frame(width: 44, height: 1).accessibilityHidden(true)
            }
        }
    }

    private func childRow(_ child: PickerChild, in entry: PickerEntry, searching: Bool, chosen: Bool, currency: String) -> some View {
        let spoken = Self.childSpeech(path: child.path, archived: child.subcategory.archived, category: entry.name,
                                      available: searching ? entry.available : nil, currency: currency, chosen: chosen)
        return Button {
            choose(childPrefix + child.id, searching: $searching, picked: $picked, report: report)
        } label: {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(searching ? child.path : child.name).fontWeight(chosen ? .semibold : .regular).foregroundStyle(Color.primary)
                    if child.subcategory.archived { Text("Archived").font(.footnote).foregroundStyle(Color.secondary) }
                }
                .padding(.leading, searching ? 0 : 20)
                Spacer()
                if chosen { Image(systemName: "checkmark").foregroundStyle(Color.urAccent).fontWeight(.semibold) }
                if searching, let available = entry.available {
                    AvailablePill(text: money(available, currency), status: entry.status)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        // The button's own label stands for everything in it, so all of it is said here.
        .accessibilityLabel(Text(verbatim: spoken.label))
        .accessibilityValue(Text(verbatim: spoken.value))
        .accessibilityAddTraits(spoken.selected ? .isSelected : [])
    }

    /// What VoiceOver says for a subcategory row (plan section 10, as the desktop's option reads): its
    /// path; Archived; and when a search lists it with its category's Available, that the figure is
    /// the category's, with the figure ("Amount hidden" while amounts are hidden). The line's own
    /// child is selected.
    static func childSpeech(path: String, archived: Bool, category: String, available: Int64?, currency: String,
                            chosen: Bool) -> (label: String, value: String, selected: Bool) {
        var value: [String] = []
        if archived { value.append(String(localized: "Archived")) }
        if let available {
            value.append(String(localized: "Available in \(category)"))
            value.append(AmountText.spoken(available, currency))
        }
        return (path, value.joined(separator: ", "), chosen)
    }
}

/// Choosing an account, with each one's balance.
struct AccountPicker: View {
    @Environment(BudgetStore.self) private var store
    var selected: String
    /// The accounts it offers, of the open ones (and the one chosen).
    var include: (JSON) -> Bool = { _ in true }
    var onPick: (String) -> Void

    var body: some View {
        let currency = store.currency
        var balances: [String: Int64] = [:]
        for row in store.summary?.rows("accounts") ?? [] { balances[row.text("id")] = row.long("balance") }
        let accounts = (store.budget?.rows("accounts") ?? []).filter { (!$0.flag("archived") || $0.text("id") == selected) && include($0) }
        let read = AccountsKeep.shared.latest(store)
        return AppList(accounts, id: \.idText) { account in
            let id = account.text("id")
            // Its type's name, the engine's: an imported type counts, as on the desktop and Android.
            let type = read?.account(id)?.type ?? ""
            Button { onPick(id) } label: {
                HStack(spacing: 12) {
                    AccountIcon(account: account)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(account.text("name")).foregroundStyle(Color.primary)
                        Text(type.isEmpty ? " " : AccountTypes.label(type)).font(.footnote).foregroundStyle(Color.secondary)
                    }
                    Spacer()
                    Text(amounts: money(balances[id] ?? 0, currency)).monospacedDigit().lineLimit(1).layoutPriority(1)
                        .foregroundStyle((balances[id] ?? 0) < 0 ? Color.urNegative : .primary)
                    if id == selected { Image(systemName: "checkmark").foregroundStyle(Color.urAccent).fontWeight(.semibold) }
                }
            }
        }
        .groupedList()
        .navigationTitle("Account")
        .inlineTitle()
        .task(id: store.version) { await AccountsKeep.shared.load(store) }
    }
}

extension JSON {
    /// A record's id, for lists keyed by it.
    var idText: String { text("id") }
}

/// An account's type as a round icon, coloured by whether its money is in the budget. The type is
/// the engine's (`AccountsKeep`), read by the page the icon is on; until then, its kind's symbol.
struct AccountIcon: View {
    @Environment(BudgetStore.self) private var store
    var account: JSON

    var body: some View {
        let kind = account.text("kind")
        let outside = !AccountTypes.inNetWorth(account)
        let tint: Color = outside ? .secondary : kind == "cash" ? .urPositive : kind == "credit" ? .urAccent : .secondary
        Image(systemName: AccountTypes.symbol(type: AccountsKeep.shared.latest(store)?.account(account.text("id"))?.type ?? "", kind: kind))
            .font(.system(size: 15, weight: .semibold))
            .foregroundStyle(tint)
            .frame(width: 34, height: 34)
            .background(tint.opacity(0.14), in: Circle())
    }
}

/// Payees: type to search or name a new one; transfers to the other accounts come first, as YNAB lists them.
struct PayeePicker: View {
    @Environment(BudgetStore.self) private var store
    var payees: [PayeeInfo]
    var account: String
    var payee: String
    var transfer: String
    var onPayee: (String) -> Void
    var onTransfer: (String) -> Void
    /// Whether an account can be chosen, making it a transfer. Who paid something back can't be.
    var offersTransfers = true
    @State private var search = ""
    @State private var searching = false
    @State private var picked: String?
    @State private var pickedTransfer: String?

    var body: some View {
        let query = search.trimmingCharacters(in: .whitespaces)
        let names = payees.map(\.name).filter { query.isEmpty || $0.localizedCaseInsensitiveContains(query) }
        let transfers = !offersTransfers ? [] : (store.budget?.rows("accounts") ?? []).filter {
            !$0.flag("archived") && $0.text("id") != account && (query.isEmpty || $0.text("name").localizedCaseInsensitiveContains(query))
        }
        AppList {
            if !query.isEmpty && !names.contains(where: { $0.caseInsensitiveCompare(query) == .orderedSame }) {
                Button { choose(query, searching: $searching, picked: $picked, report: onPayee) } label: { Label("Add “\(query)”", systemImage: "plus.circle.fill") }
            }
            if !transfers.isEmpty {
                Section("Transfer to or from") {
                    ForEach(transfers, id: \.idText) { other in
                        Button { choose(other.text("id"), searching: $searching, picked: $pickedTransfer, report: onTransfer) } label: {
                            HStack {
                                Label(other.text("name"), systemImage: "arrow.left.arrow.right").foregroundStyle(Color.primary)
                                Spacer()
                                if transfer == other.text("id") { Image(systemName: "checkmark").foregroundStyle(Color.urAccent) }
                            }
                        }
                    }
                }
            }
            if !names.isEmpty {
                Section("Payees") {
                    ForEach(names, id: \.self) { name in
                        Button { choose(name, searching: $searching, picked: $picked, report: onPayee) } label: {
                            HStack {
                                Text(name).foregroundStyle(Color.primary)
                                Spacer()
                                if name == payee && transfer.isEmpty { Image(systemName: "checkmark").foregroundStyle(Color.urAccent) }
                            }
                        }
                    }
                }
            } else if query.isEmpty && transfers.isEmpty {
                ContentUnavailableView("No payees yet", systemImage: "storefront",
                                       description: Text("Type who you paid, or who paid you, to add them."))
                    .listRowBackground(Color.clear)
            }
        }
        .groupedList()
        .searchable(text: $search, isPresented: $searching, placement: .navigationBarDrawer(displayMode: .always), prompt: "Search or add a payee")
        .onSubmit(of: .search) {
            // Return picks the payee typed, or the one match.
            guard !query.isEmpty else { return }
            choose(names.first { $0.caseInsensitiveCompare(query) == .orderedSame } ?? query, searching: $searching, picked: $picked, report: onPayee)
        }
        .modifier(PickedAfterSearch(searching: $searching, picked: $picked, report: onPayee))
        .modifier(PickedAfterSearch(searching: $searching, picked: $pickedTransfer, report: onTransfer))
        // The list is shown first, as on Android: the accounts to transfer with and the payees
        // used most are a tap away, and the field above them is there to type in.
        .navigationTitle("Payee")
        .inlineTitle()
    }
}

/// The months of a year as a grid, as YNAB's month header opens them. It opens on the year of the
/// month it's given; a month field's limits (`MonthLimits`) leave only the months it can take to
/// choose, and the years with none out of reach.
struct MonthPickerSheet: View {
    var month: String
    var limits = MonthLimits()
    var onPick: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var year: Int

    init(month: String, limits: MonthLimits = MonthLimits(), onPick: @escaping (String) -> Void) {
        self.month = month
        self.limits = limits
        self.onPick = onPick
        _year = State(initialValue: limits.openingYear(month, current: Dates.currentMonth))
    }

    var body: some View {
        let now = Dates.currentMonth
        NavigationStack {
            VStack(spacing: 18) {
                HStack {
                    Button { year -= 1 } label: { Image(systemName: "chevron.backward") }.accessibilityLabel("Previous year")
                        .disabled(!limits.reaches(year - 1))
                    Text(String(year)).font(.title2.bold()).monospacedDigit().frame(maxWidth: .infinity)
                    Button { year += 1 } label: { Image(systemName: "chevron.forward") }.accessibilityLabel("Next year")
                        .disabled(!limits.reaches(year + 1))
                }
                .font(.title3)
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 10), count: 4), spacing: 10) {
                    ForEach(1...12, id: \.self) { number in
                        let value = Dates.month(year: year, number: number)
                        let chosen = value == month
                        let allowed = limits.allows(value)
                        Button { onPick(value) } label: {
                            Text(Dates.shortMonthName(value))
                                .font(.body.weight(.semibold))
                                .frame(maxWidth: .infinity, minHeight: 46)
                                .foregroundStyle(chosen ? Color.white : !allowed ? Color.secondary.opacity(0.5) : value == now ? Color.urAccent : .primary)
                                .background(chosen ? Color.urAccent.opacity(allowed ? 1 : 0.4) : value == now && allowed ? Color.urAccent.opacity(0.14) : Color.cardBackground,
                                            in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                        }
                        .buttonStyle(.plain)
                        .disabled(!allowed)
                        .accessibilityLabel(Text(Dates.monthLabel(value)))
                        .accessibilityAddTraits(chosen ? .isSelected : [])
                    }
                }
                if month != now && limits.allows(now) {
                    Button("Go to this month") { onPick(now) }
                }
                Spacer(minLength: 0)
            }
            .padding()
            .navigationTitle("Month")
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
        }
        .sheetDetents([.height(360)])
    }
}

/// Reports a choice made in a picker. While its search field is open, the search closes first and
/// the choice follows (`PickedAfterSearch`): a navigation stack ignores going back from a page
/// whose search is still open, so the picker would otherwise stay up after a choice.
@MainActor func choose(_ value: String, searching: Binding<Bool>, picked: Binding<String?>, report: (String) -> Void) {
    if searching.wrappedValue {
        picked.wrappedValue = value
        searching.wrappedValue = false
    } else {
        report(value)
    }
}

struct PickedAfterSearch: ViewModifier {
    @Binding var searching: Bool
    @Binding var picked: String?
    var report: (String) -> Void

    func body(content: Content) -> some View {
        content.onChange(of: searching) { _, open in
            guard !open, let value = picked else { return }
            picked = nil
            // Once the search's closing animation is over: going back during it leaves the page up.
            Task { @MainActor in
                try? await Task.sleep(for: .milliseconds(450))
                report(value)
            }
        }
    }
}
