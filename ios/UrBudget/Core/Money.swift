import Foundation

/// Exact text conversion only; budget arithmetic belongs to Rust. The portable schema uses cents.
/// The budget's number and date preferences apply everywhere, so they're held here once.
enum Money {
    struct Format: Equatable, Sendable {
        var decimal = "."
        var group = ","
        var symbol = "after"
        var currency = "SAR"
    }

    private static let lock = NSLock()
    nonisolated(unsafe) private static var settings = Format()
    nonisolated(unsafe) private static var dateFormat = "iso"
    nonisolated(unsafe) private static var symbols: [String: String] = [:]
    private static let pinnedSymbols = ["SAR": "SAR"]

    private static let dates: [String: DateFormatter] = {
        var formatters: [String: DateFormatter] = [:]
        for (id, pattern) in ["dmy": "dd/MM/yyyy", "mdy": "MM/dd/yyyy", "dmmmy": "d MMM yyyy", "iso": "yyyy-MM-dd"] {
            let formatter = DateFormatter()
            formatter.locale = Locale(identifier: "en_US_POSIX")
            formatter.timeZone = TimeZone(identifier: "UTC")
            formatter.dateFormat = pattern
            formatters[id] = formatter
        }
        return formatters
    }()

    static var format: Format { lock.withLock { settings } }

    /// Reads the budget's number format, date format and currency symbol placement.
    static func configure(budget: JSON) {
        let saved = budget["numberFormat"]
        let currency = budget.text("currency", "SAR")
        let symbol = currencySymbol(currency)
        let decimal = saved.text("decimal")
        let group = saved.text("group", ",")
        let placement = saved.text("symbol")
        let next = Format(
            decimal: [".", ","].contains(decimal) ? decimal : ".",
            group: [",", ".", " ", "'", ""].contains(group) && saved.has("group") ? group : ",",
            symbol: ["before", "after", "none"].contains(placement) ? placement : (symbol == currency ? "after" : "before"),
            currency: currency)
        lock.withLock {
            settings = next
            dateFormat = budget.text("dateFormat", "iso")
        }
    }

    /// The currency's English symbol ("$", "€", "SAR"), as the desktop shows it.
    static func currencySymbol(_ currency: String) -> String {
        if let known = lock.withLock({ symbols[currency] }) { return known }
        // Newer systems give the riyal its new sign (U+20C1), which Android, desktop and many fonts
        // don't show yet. The code keeps a synced budget's amounts identical on every device.
        if let pinned = pinnedSymbols[currency] { return pinned }
        let formatter = NumberFormatter()
        formatter.locale = Locale(identifier: "en")
        formatter.numberStyle = .currency
        formatter.currencyCode = currency
        let symbol = formatter.currencySymbol.flatMap { $0.isEmpty ? nil : $0 } ?? currency
        lock.withLock { symbols[currency] = symbol }
        return symbol
    }

    /// Cents as text in the budget's format: no floating point, and no abs(Int64.min). In Arabic the
    /// amount is kept left to right as a whole, so its sign and symbol stay where the budget puts them.
    /// While amounts are hidden (AmountPrivacy), the mask; `exact` is the figure whatever the setting.
    static func format(_ amount: Int64, currency: String) -> String {
        AmountPrivacy.shared.hidden ? AmountPrivacy.mask : exact(amount, currency: currency)
    }

    /// `format` without the cents of a round amount ("$4,050"), for a sentence or the figure over a bar.
    static func trimmed(_ amount: Int64, currency: String) -> String { AppLanguage.leftToRight(trim(plain(amount, currency: currency), amount)) }

    /// `text`, whose lines don't break between a plus sign and its amount.
    static func unbroken(_ text: String) -> String { text.replacingOccurrences(of: "+", with: "+\u{2060}") }

    /// An amount to whole units with no symbol ("4,050"), for a bar's figure; the mask as `format`.
    static func units(_ amount: Int64, currency: String) -> String {
        let round = (amount + (amount < 0 ? -50 : 50)) / 100 * 100
        return AppLanguage.leftToRight(trim(bare(round, currency: currency), round))
    }

    private static func trim(_ text: String, _ amount: Int64) -> String {
        guard amount % 100 == 0, let cents = text.range(of: format.decimal + "00", options: .backwards) else { return text }
        return text.replacingCharacters(in: cents, with: "")
    }

    /// `format` without the direction marks, for text that's built on further (a sign added in front).
    static func plain(_ amount: Int64, currency: String) -> String {
        AmountPrivacy.shared.hidden ? AmountPrivacy.mask : plainExact(amount, currency: currency)
    }

    /// `format`'s figure even while amounts are hidden: for what's kept, searched, sent or typed.
    static func exact(_ amount: Int64, currency: String) -> String {
        AppLanguage.leftToRight(plainExact(amount, currency: currency))
    }

    /// `plain`'s figure even while amounts are hidden.
    static func plainExact(_ amount: Int64, currency: String) -> String {
        let style = format
        return CurrencyText.format(amount, currency: currency, decimal: style.decimal, group: style.group,
                                   placement: style.symbol, symbol: currencySymbol(currency))
    }

    /// `plain` without the currency, for a table with more columns of amounts than a phone has room for.
    static func bare(_ amount: Int64, currency: String) -> String {
        if AmountPrivacy.shared.hidden { return AmountPrivacy.mask }
        let style = format
        return CurrencyText.format(amount, currency: currency, decimal: style.decimal, group: style.group, placement: "none", symbol: "")
    }

    /// A gain with its "+" ("+12.00"), as `format` writes everything else; the mask has no sign.
    /// `trimmed`: without a round amount's cents, as `Money.trimmed`.
    static func plus(_ amount: Int64, currency: String, trimmed: Bool = false) -> String {
        if AmountPrivacy.shared.hidden { return AmountPrivacy.mask }
        let text = trimmed ? trim(plainExact(amount, currency: currency), amount) : plainExact(amount, currency: currency)
        return AppLanguage.leftToRight(amount > 0 ? "+" + text : text)
    }

    static func normalizedDigits(_ normalized: String) -> String {
        // Digits from other scripts (Arabic-Indic and others) count as their values.
        String(normalized.map { character -> Character in
            if let value = character.wholeNumberValue, character.isNumber, value < 10, !character.isASCII {
                return Character(String(value))
            }
            return character
        })
    }

    /// Text typed in a field ("1,200.50", "-12", "7") in cents, in the open budget's format or `style`.
    static func parse(_ text: String, style: Format = format) throws -> Int64 {
        var normalized = text.trimmingCharacters(in: .whitespaces)
            // A figure copied from the app groups thousands with a no-break space (CurrencyText.space).
            .replacingOccurrences(of: CurrencyText.space, with: " ")
            // and keeps a sign with a symbol after it by a word joiner.
            .replacingOccurrences(of: "\u{2060}", with: "")
            .replacingOccurrences(of: "\u{066B}", with: style.decimal)
            .replacingOccurrences(of: "\u{066C}", with: style.group)
        normalized = normalizedDigits(normalized)
        let separators = style.group.isEmpty || style.group == style.decimal ? "" : NSRegularExpression.escapedPattern(for: style.group)
        let grouped = separators.isEmpty ? "" : "|[0-9]{1,3}(?:\(separators)[0-9]{3})+"
        let pattern = "^[+-]?(?:[0-9]+\(grouped))(?:\(NSRegularExpression.escapedPattern(for: style.decimal))[0-9]{1,2})?$"
        guard normalized.range(of: pattern, options: .regularExpression) != nil else {
            throw AppError(String(localized: "Enter an amount with up to two decimal places. Decimal separator: \(style.decimal)"))
        }
        var plain = separators.isEmpty ? normalized : normalized.replacingOccurrences(of: style.group, with: "")
        plain = plain.replacingOccurrences(of: style.decimal, with: ".")
        let negative = plain.hasPrefix("-")
        plain = plain.trimmingCharacters(in: CharacterSet(charactersIn: "+-"))
        let parts = plain.split(separator: ".", omittingEmptySubsequences: false)
        let fraction = parts.count > 1 ? String(parts[1]).padding(toLength: 2, withPad: "0", startingAt: 0) : "00"
        guard let whole = Int64(parts[0]), whole <= 10_000_000_000, let cents = Int64(fraction) else {
            throw AppError(String(localized: "The amount is too large."))
        }
        let value = whole * 100 + cents
        return negative ? -value : value
    }

    /// Cents as a field's starting text, with the budget's decimal mark and no grouping.
    static func editable(_ amount: Int64, isRate: Bool = false) -> String {
        let style = format
        return CurrencyText.format(amount, currency: isRate ? "" : style.currency, decimal: style.decimal, group: "")
    }

    /// The budget's decimal mark, for the keypad's display.
    static func decimalMark() -> String { format.decimal }

    /// An ISO date in the budget's chosen format. In Arabic it's kept left to right: beside Arabic
    /// words, "2026-12-02" would otherwise come out as "02-12-2026".
    static func date(_ iso: String) -> String {
        let id = lock.withLock { dateFormat }
        guard let date = Dates.day(iso), let formatter = dates[id] ?? dates["iso"] else { return iso }
        return AppLanguage.leftToRight(formatter.string(from: date))
    }

    static var monthFirst: Bool { lock.withLock { dateFormat } == "mdy" }

    /// "Jan 2027", the month as `date` writes it in "21 Jan 2027".
    private static let namedMonth: DateFormatter = {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.timeZone = TimeZone(identifier: "UTC")
        formatter.dateFormat = "MMM yyyy"
        return formatter
    }()

    /// A month ("2027-01") in the budget's chosen date format, as a month field shows it (Request
    /// 65): "01/2027" where dates are written with digits day or month first, "2027-01" in ISO, and
    /// "Jan 2027" where they name the month. In Arabic it's kept left to right, as `date` keeps a day.
    static func month(_ month: String) -> String {
        guard Dates.isMonth(month) else { return month }
        let text: String
        switch lock.withLock({ dateFormat }) {
        case "dmy", "mdy": text = "\(month.dropFirst(5))/\(month.prefix(4))"
        case "dmmmy": text = Dates.day(month + "-01").map(namedMonth.string(from:)) ?? month
        default: text = month
        }
        return AppLanguage.leftToRight(text)
    }
}

/// Money as the budget writes it.
func money(_ amount: Int64, _ currency: String) -> String { Money.format(amount, currency: currency) }
