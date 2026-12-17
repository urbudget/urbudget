/// Exact display for the app, settings previews and the widget extension.
/// Budgets always store hundredths, including for currencies normally written in whole units.
enum CurrencyText {
    // Keep in sync with investment_stats::NO_DECIMALS in the engine.
    static let wholeCurrencies: Set<String> = [
        "BIF", "CLP", "DJF", "GNF", "ISK", "JPY", "KMF", "KRW",
        "PYG", "RWF", "UGX", "VND", "VUV", "XAF", "XOF", "XPF",
    ]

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
