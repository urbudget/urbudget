import SwiftUI

/// What the inline search-and-filter bar's chips say (Request 57): a chip names its filter while
/// nothing is chosen, and what's chosen once something is, so the bar reads as the filters in force.
enum RegisterFilterWords {
    struct Chip: Equatable {
        var title: String
        var active: Bool
    }

    /// Dates: the preset by its rule ("Last month"), never by dates that happen to match one.
    static func dates(preset: String, from: String, through: String, presets: [(id: String, label: String)]) -> Chip {
        if let named = presets.first(where: { $0.id == preset }) { return Chip(title: named.label, active: true) }
        if from.isEmpty && through.isEmpty { return Chip(title: String(localized: "Dates"), active: false) }
        return Chip(title: Self.range(from, through), active: true)
    }

    static func status(_ status: String) -> Chip {
        switch status {
        case "approval": return Chip(title: String(localized: "Needs approval"), active: true)
        case "uncleared": return Chip(title: String(localized: "Uncleared"), active: true)
        case "cleared": return Chip(title: String(localized: "Cleared"), active: true)
        case "reconciled": return Chip(title: String(localized: "Reconciled"), active: true)
        case "notReconciled": return Chip(title: String(localized: "Not reconciled"), active: true)
        default: return Chip(title: String(localized: "Status"), active: false)
        }
    }

    static func flag(_ flag: String, choices: [(id: String, name: String)]) -> Chip {
        switch flag {
        case "": return Chip(title: String(localized: "Flag"), active: false)
        case "__any": return Chip(title: String(localized: "Flagged"), active: true)
        case "__none": return Chip(title: String(localized: "Not flagged"), active: true)
        default: return Chip(title: choices.first { $0.id == flag }?.name ?? flagColorName(flag), active: true)
        }
    }

    /// Category: the one chosen here; the register's own category (a category's register) isn't a filter.
    static func category(_ category: String, own: String, name: (String) -> String) -> Chip {
        if category.isEmpty || category == own { return Chip(title: String(localized: "Category"), active: false) }
        if category == NeedsCategory { return Chip(title: String(localized: "Needs a category"), active: true) }
        return Chip(title: name(category), active: true)
    }

    /// The rest (amounts and the order) under More, marked when any of them is in force.
    static func more(minimum: String, maximum: String, order: String) -> Chip {
        Chip(title: String(localized: "More"), active: !minimum.isEmpty || !maximum.isEmpty || order != "newest")
    }

    /// A custom range in the budget's date format, as the reports and the rest of the app write
    /// dates ("12/01/2026 – 12/31/2026"): the register's filter line says the same.
    static func range(_ from: String, _ through: String) -> String {
        switch (from.isEmpty, through.isEmpty) {
        case (false, false): return "\(Money.date(from)) – \(Money.date(through))"
        case (false, true): return String(localized: "From \(Money.date(from))")
        default: return String(localized: "Through \(Money.date(through))")
        }
    }
}

/// A chip's face: its words and a chevron, tinted while its filter is on. The capsule is drawn
/// small; the tap reaches the full 44 points.
struct RegisterFilterChipLabel: View {
    var chip: RegisterFilterWords.Chip
    var symbol = "chevron.down"

    var body: some View {
        HStack(spacing: 4) {
            Text(chip.title).lineLimit(1)
            Image(systemName: symbol).font(.caption2.weight(.semibold)).accessibilityHidden(true)
        }
        .font(.subheadline.weight(chip.active ? .semibold : .regular))
        .foregroundStyle(chip.active ? Color.urAccent : Color.primary)
        .padding(.horizontal, 12)
        .frame(minHeight: 34)
        .background(chip.active ? Color.urAccent.opacity(0.16) : Color.secondary.opacity(0.12), in: Capsule())
        .frame(minHeight: 44)
        .contentShape(Rectangle())
        .accessibilityAddTraits(chip.active ? .isSelected : [])
    }
}

/// The register's own search field in the bar: what's typed filters this register only.
struct RegisterSearchField: View {
    @Binding var text: String
    var focused: FocusState<Bool>.Binding

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundStyle(Color.secondary).accessibilityHidden(true)
            TextField("Payee, category, memo, amount", text: $text)
                .focused(focused)
                .submitLabel(.search)
                .autocorrectionDisabled()
                .textInputAutocapitalization(.never)
                .onSubmit { focused.wrappedValue = false }
                .accessibilityLabel("Search these transactions")
            if !text.isEmpty {
                Button { text = "" } label: {
                    Image(systemName: "xmark.circle.fill").foregroundStyle(Color.secondary)
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Clear search")
            }
        }
        .padding(.leading, 12)
        .frame(minHeight: 44)
        .background(Color.secondary.opacity(0.14), in: Capsule())
    }
}
