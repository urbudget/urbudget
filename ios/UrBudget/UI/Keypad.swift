import SwiftUI

/// What the keypad holds. A seeded amount (an existing assignment, a balance to move) is replaced by
/// the first digit, as YNAB's keypad does, while an operator first keeps it: "+ 25" adds 25.
@Observable
final class PadState {
    var text: String
    var fresh: Bool

    init(_ cents: Int64?) {
        text = cents.map(AmountPad.show) ?? ""
        fresh = cents != nil
    }

    func press(_ key: String) {
        let digit = !key.isEmpty && key.allSatisfy(\.isNumber)
        text = fresh && digit ? AmountPad.press("", key) : AmountPad.press(text, key)
        fresh = false
    }

    func set(_ cents: Int64) {
        text = AmountPad.show(cents)
        fresh = true
    }

    /// Hidden amounts: the keypad came up to change the figure it opened with (`AmountKeypad`), so
    /// that figure shows, until amounts are hidden again (`AmountPrivacy.epoch`, as `AmountReveal`).
    private var revealedAt: Int?
    var revealed: Bool { AmountPrivacy.shared.hidden && revealedAt != nil && revealedAt == AmountPrivacy.shared.epoch }
    func reveal() { if AmountPrivacy.shared.hidden && !revealed { revealedAt = AmountPrivacy.shared.epoch } }

    /// The amount in cents, or nil while it's a sum that doesn't work out (ends on an operator).
    var cents: Int64? { text.isEmpty ? 0 : AmountPad.value(text) }
    var isSum: Bool { AmountPad.isSum(text) }
    /// The amount as VoiceOver reads it in an amount button's label: "Amount hidden" for the figure
    /// it opened with while amounts are hidden (`PadAmount` shows the mask), what's typed as it is.
    func spoken(_ currency: String) -> String {
        AmountPrivacy.shared.hidden && fresh && !revealed && (cents ?? 0) != 0 ? String(localized: "Amount hidden") : Money.exact(cents ?? 0, currency: currency)
    }

    /// Only the visible expression changes. The keypad still edits canonical hundredths.
    var display: String {
        let style = Money.format
        let shown = CurrencyText.wholeCurrencies.contains(style.currency) ? text.replacingOccurrences(of: ".00", with: "") : text
        return shown.replacingOccurrences(of: ".", with: style.decimal)
    }
}

/// The amount, large, as the keypad has it: the sum while it's being typed, else the money.
struct PadAmount: View {
    var pad: PadState
    var currency: String
    var color: Color = .primary
    var sign = ""
    /// Hidden amounts (AmountPrivacy): the figure it opened with shows once the keypad comes up to
    /// change it (`PadState.revealed`) or it's typed over. What's typed always shows. The amount
    /// is a button's label, so it has no tap of its own: in a list row that took the button's tap.

    var body: some View {
        let masked = AmountPrivacy.shared.hidden && pad.fresh && !pad.revealed && (pad.cents ?? 0) != 0
        let text = masked ? AmountPrivacy.mask
            : pad.text.isEmpty ? Money.plainExact(0, currency: currency) : pad.isSum ? pad.display : Money.plainExact(pad.cents ?? 0, currency: currency)
        // The sign and the sum stay left to right with the amount in Arabic.
        let signed = AppLanguage.leftToRight(!masked && !sign.isEmpty && !pad.isSum && (pad.cents ?? 0) != 0 ? sign + text : text)
        Text(signed)
            .accessibilityLabel(masked ? Text("Amount hidden") : Text(signed))
            .font(.system(size: pad.isSum ? 30 : 42, weight: .heavy))
            .monospacedDigit()
            .foregroundStyle(color)
            .lineLimit(1)
            .minimumScaleFactor(0.5)
            // Each key's figure just shows, as typing does: rolling digits are drawn frame by
            // frame on the main thread, and a key pressed meanwhile waited for them.
    }
}

/// The keypad for amounts, styled like the system keyboard (in navy in dark, with the app's pages):
/// digits, the four operators, =, ⌫ and Done.
struct AmountKeypad: View {
    var pad: PadState
    var doneLabel = String(localized: "Done")
    var onDone: () -> Void

    var body: some View {
        // Five equal columns; = and Done each take two.
        Grid(horizontalSpacing: 6, verticalSpacing: 6) {
            GridRow { key("7"); key("8"); key("9"); key("×", kind: .op); key("÷", kind: .op) }
            GridRow { key("4"); key("5"); key("6"); key("+", kind: .op); key("−", kind: .op) }
            GridRow { key("1"); key("2"); key("3"); key("=", kind: .op).gridCellColumns(2) }
            GridRow {
                key("00")
                key("0")
                key("⌫", kind: .op)
                Button {
                    if pad.isSum { pad.press("=") }
                    onDone()
                } label: {
                    Text(doneLabel).font(.headline).frame(maxWidth: .infinity).frame(height: 48)
                }
                .buttonStyle(KeyStyle(kind: .done))
                .keyboardShortcut(.return, modifiers: [])
                .gridCellColumns(2)
            }
        }
        // Digits keep the calculator's order (7 8 9 from the left) in right-to-left languages too.
        .environment(\.layoutDirection, .leftToRight)
        .padding(8)
        .fixedSize(horizontal: false, vertical: true)
        .background(Color(light: 0xD1D3D9, dark: 0x1D2133))
        .sensoryFeedback(.selection, trigger: pad.text)
        // Up to change the amount: the figure it opened with shows while amounts are hidden.
        .onAppear { pad.reveal() }
    }

    /// The hardware key that types each keypad key, as on a calculator.
    private static let typed: [String: KeyEquivalent] = [
        "+": "+", "−": "-", "×": "*", "÷": "/", "=": "=", "⌫": .delete,
    ]

    private func shortcut(_ key: String) -> KeyboardShortcut? {
        if let typed = Self.typed[key] { return KeyboardShortcut(typed, modifiers: []) }
        return key.count == 1 ? KeyboardShortcut(KeyEquivalent(key.first!), modifiers: []) : nil
    }

    private func key(_ key: String, kind: KeyStyle.Kind = .digit) -> some View {
        Button { pad.press(key) } label: {
            Group {
                if key == "⌫" { Image(systemName: "delete.left").font(.title3) }
                else { Text(key).font(.system(size: 25, weight: kind == .digit ? .regular : .medium)) }
            }
            .frame(maxWidth: .infinity)
            .frame(height: 48)
        }
        .buttonStyle(KeyStyle(kind: kind))
        .keyboardShortcut(shortcut(key))
        .accessibilityLabel(spoken(key))
    }

    /// What VoiceOver says for a key that isn't read well as it's printed.
    private func spoken(_ key: String) -> String {
        switch key {
        case "⌫": return String(localized: "Delete")
        case "−": return String(localized: "Minus")
        case "×": return String(localized: "Times")
        case "÷": return String(localized: "Divided by")
        case "00": return String(localized: "Double zero")
        default: return key
        }
    }
}

struct KeyStyle: ButtonStyle {
    enum Kind { case digit, op, done }
    var kind: Kind

    func makeBody(configuration: Configuration) -> some View {
        let fill: Color
        let ink: Color
        switch kind {
        case .digit: fill = Color(light: 0xFFFFFF, dark: 0x474D67); ink = .primary
        case .op: fill = Color(light: 0xABB0BA, dark: 0x30354B); ink = .primary
        case .done: fill = .urAccent; ink = .white
        }
        return configuration.label
            .foregroundStyle(ink)
            .background(fill.opacity(configuration.isPressed ? 0.6 : 1), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
            .shadow(color: .black.opacity(0.25), radius: 0, y: 1)
    }
}
