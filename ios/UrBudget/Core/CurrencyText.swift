/// Exact display for the app, settings previews and the widget extension.
/// Budgets always store hundredths, including for currencies normally written in whole units.
enum CurrencyText {
    // Keep in sync with investment_stats::NO_DECIMALS in the engine.
    static let wholeCurrencies: Set<String> = [
        "BIF", "CLP", "DJF", "GNF", "ISK", "JPY", "KMF", "KRW",
        "PYG", "RWF", "UGX", "VND", "VUV", "XAF", "XOF", "XPF",
    ]

    /// A digit, double zero or backspace on either keypad. The buffer always holds
    /// hundredths. An existing fractional operand (a calculation or an older draft)
    /// keeps its original precision. A key must fit in full.
    static func keypadAmount(_ amount: Int64, key: String, currency: String, widget: Bool = false) -> Int64? {
        let unit: Int64 = wholeCurrencies.contains(currency) && amount % 100 == 0 ? 100 : 1
        let digits = amount / unit
        if key == "⌫" { return digits / 10 * unit }
        guard key == "00" || (key.count == 1 && ("0"..."9").contains(key)), let digit = Int64(key) else { return nil }
        let shift: Int64 = key == "00" ? 100 : 10
        let limit: Int64 = widget ? 1_000_000_000 : 1_000_000_000_000 / unit
        guard digits.magnitude < limit / shift else { return nil }
        return (digits * shift + (amount < 0 ? -digit : digit)) * unit
    }

    /// The space between an amount and its code or symbol ("107.06 SAR"), and a space used to
    /// group thousands ("1 234,56"): a no-break space, so a line never breaks inside an amount.
    static let space = "\u{00A0}"

    /// An amount as written for a file or the clipboard: ordinary spaces and no word joiner.
    static func plain(_ text: String) -> String {
        text.replacingOccurrences(of: "\u{2060}", with: "").replacingOccurrences(of: space, with: " ")
    }

    static func format(_ amount: Int64, currency: String, decimal: String, group: String,
                       placement: String = "none", symbol: String = "") -> String {
        let whole = String(amount.magnitude / 100)
        let count = whole.count
        let group = group == " " ? space : group
        var number = ""
        for (index, digit) in whole.enumerated() {
            if index > 0 && (count - index) % 3 == 0 { number += group }
            number.append(digit)
        }
        // Never hide a fraction from an import, split or calculation.
        let part = amount.magnitude % 100
        if part != 0 || !wholeCurrencies.contains(currency) {
            number += decimal + (part < 10 ? "0" : "") + String(part)
        }
        let sign = amount < 0 ? "-" : ""
        switch placement {
        // A word joiner keeps the sign with a symbol in front ("-$1,883.00"): a line may break after
        // a hyphen-minus that a letter or symbol follows, but not before a digit.
        case "before": return sign + (sign.isEmpty || symbol.isEmpty ? "" : "\u{2060}") + symbol + (symbol == currency ? space : "") + number
        case "after": return sign + number + space + symbol
        default: return sign + number
        }
    }
}
