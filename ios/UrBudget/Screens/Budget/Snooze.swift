import SwiftUI

// Snoozing a target for a month (crates/urbudget-core/src/snooze.rs, the desktop's Snooze.tsx): it
// asks for nothing that month, then goes on as it was. One action and one look wherever a month's
// target is shown: a category's sheet and its row's menu save it at once, with Undo; the Budget
// calendar and a category's plan keep it among the changes not applied yet.
enum Snooze {
    /// The engine's action: snoozes a category's target for a month (this one or a later one), or ends that.
    static func action(category: String, month: String, on: Bool) -> JSON {
        ["type": "snoozeTarget", "categoryId": .string(category), "month": .string(month), "snoozed": .bool(on)]
    }

    /// What a month's row offers: false to snooze it, true to end its snooze, nil for neither (no
    /// target, one that hasn't started, a card's, or a month gone by).
    static func isOn(_ row: JSON?) -> Bool? {
        switch row?.text("snooze") {
        case "on": true
        case "can": false
        default: nil
        }
    }

    /// The button's words on a month's row: a linked loan's is its plan's extra payment.
    static func label(_ row: JSON?, short: Bool = false) -> String {
        if isOn(row) == true { return String(localized: "End snooze") }
        if EffectiveTarget.of(row) != nil { return String(localized: "Snooze extra payment") }
        return short ? String(localized: "Snooze") : String(localized: "Snooze this month")
    }

    /// The symbol that goes with them.
    static func symbol(on: Bool) -> String { on ? "sun.max" : "moon.zzz" }

    /// "Snoozed until January 2027": the month the target asks again.
    static func words(until: String, loan: Bool) -> String {
        let month = Dates.monthLabel(until)
        return loan ? String(localized: "Extra payment snoozed until \(month)") : String(localized: "Snoozed until \(month)")
    }

    /// What a snoozed month still asks for: what's scheduled (`bills`: it's still short) and a
    /// loan's minimum payment aren't snoozed with the target.
    static func detail(loan: Bool, bills: Bool) -> LocalizedStringKey {
        loan ? "Only the minimum payment is asked for until then."
            : bills ? "Only what's scheduled still needs money." : "The target asks for nothing until then."
    }

    /// Snoozes the month shown, or ends its snooze, at once, with Undo.
    @MainActor static func toggle(_ store: BudgetStore, category: JSON, row: JSON?) {
        guard let on = isOn(row) else { return }
        let name = category.text("name"), month = Dates.monthLabel(store.month)
        let said = on ? String(localized: "\(name) is no longer snoozed for \(month).")
            : EffectiveTarget.of(row) != nil ? String(localized: "The extra payment for \(name) is snoozed for \(month).")
            : String(localized: "\(name) is snoozed for \(month).")
        store.workflow(action(category: category.text("id"), month: store.month, on: !on)) { store.showToast(said, undo: true) }
    }
}

/// That a month is snoozed and until when, with the way out of it beside it, or under it where
/// there isn't the room.
struct SnoozeNote<Actions: View>: View {
    var until: String
    var loan = false
    /// It is still short for what's scheduled.
    var bills = false
    @ViewBuilder var actions: Actions

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) { mark; words.fixedSize(horizontal: false, vertical: true).frame(minWidth: 170, maxWidth: .infinity, alignment: .leading); actions.fixedSize() }
            VStack(alignment: .leading, spacing: 10) { HStack(spacing: 12) { mark; words; Spacer(minLength: 0) }; actions }
        }
        .accessibilityElement(children: .contain)
    }

    private var mark: some View {
        Image(systemName: "moon.zzz.fill").font(.subheadline.weight(.semibold)).foregroundStyle(Color.urSnooze)
            .frame(width: 34, height: 34).background(Color.urSnooze.opacity(0.16), in: Circle())
            .accessibilityHidden(true)
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(Snooze.words(until: until, loan: loan)).font(.subheadline.weight(.semibold))
            Text(Snooze.detail(loan: loan, bills: bills))
                .font(.footnote).foregroundStyle(Color.secondary)
        }
        .accessibilityElement(children: .combine)
    }
}

/// That a category's month is snoozed and until when, under its Available.
struct SnoozedPill: View {
    var until: String
    var loan = false
    /// It is still short for what's scheduled.
    var bills = false

    var body: some View {
        VStack(spacing: 6) {
            HStack(spacing: 6) { Image(systemName: "moon.zzz.fill"); Text(Snooze.words(until: until, loan: loan)) }
                .font(.subheadline.weight(.semibold)).foregroundStyle(Color.urSnooze)
                .padding(.horizontal, 12).padding(.vertical, 6)
                .background(Color.urSnooze.opacity(0.14), in: RoundedRectangle(cornerRadius: 17, style: .continuous))
            Text(Snooze.detail(loan: loan, bills: bills))
                .font(.footnote).foregroundStyle(Color.secondary)
        }
        .multilineTextAlignment(.center)
        .fixedSize(horizontal: false, vertical: true)
        .accessibilityElement(children: .combine)
    }
}

/// A target's buttons, side by side and alike, or one over the other where their words need the
/// width: what edits it, and the month's Snooze.
struct TargetButtons: View {
    var edit: (label: String, symbol: String, action: () -> Void)
    /// None in a month that can't be snoozed.
    var snooze: (label: String, on: Bool, action: () -> Void)?

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 10) { buttons }
            VStack(spacing: 8) { buttons }
        }
        .buttonStyle(.bordered)
        .buttonBorderShape(.capsule)
        .font(.subheadline.weight(.semibold))
    }

    @ViewBuilder private var buttons: some View {
        Button(action: edit.action) { words(edit.label, edit.symbol) }.tint(.urAccent)
        if let snooze { SnoozeButton(label: snooze.label, on: snooze.on, wide: true, action: snooze.action) }
    }

    private func words(_ label: String, _ symbol: String) -> some View {
        TargetButtonWords(label: label, symbol: symbol, ink: .urAccent, wide: true)
    }
}

/// Snooze, or End snooze while it's on, in the snooze's own colour.
struct SnoozeButton: View {
    var label: String
    var on: Bool
    var wide = false
    var action: () -> Void

    var body: some View {
        Button(action: action) {
            TargetButtonWords(label: label, symbol: Snooze.symbol(on: on), ink: .urSnooze, wide: wide)
        }
        .tint(.urSnooze)
        .buttonStyle(.bordered)
        .buttonBorderShape(.capsule)
        .font(.subheadline.weight(.semibold))
    }
}

/// A button's symbol and words, in its own colour. Not a Label: a list draws one in a button as its
/// symbol alone, or sets the two as far apart as its rows' are.
private struct TargetButtonWords: View {
    var label: String
    var symbol: String
    var ink: Color
    var wide: Bool

    var body: some View {
        HStack(spacing: 6) { Image(systemName: symbol).accessibilityHidden(true); Text(label) }.foregroundStyle(ink)
            .lineLimit(1).fixedSize().frame(maxWidth: wide ? .infinity : nil).padding(.vertical, 2)
    }
}
