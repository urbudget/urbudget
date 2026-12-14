/// Exact display for the app, settings previews and the widget extension.
/// Budgets always store hundredths, including for currencies normally written in whole units.
enum CurrencyText {
    // Keep in sync with investment_stats::NO_DECIMALS in the engine.
    static let wholeCurrencies: Set<String> = [
        "BIF", "CLP", "DJF", "GNF", "ISK", "JPY", "KMF", "KRW",
        "PYG", "RWF", "UGX", "VND", "VUV", "XAF", "XOF", "XPF",
    ]

    static func format(_ amount: Int64, currency: String, decimal: String, group: String,
                       placement: String = "none", symbol: String = "") -> String {
        let whole = String(amount.magnitude / 100)
        let count = whole.count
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
        case "before": return sign + symbol + (symbol == currency ? " " : "") + number
        case "after": return sign + number + " " + symbol
        default: return sign + number
        }
    }
}
