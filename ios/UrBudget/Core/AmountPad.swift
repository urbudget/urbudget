import Foundation

/// Digits enter units for whole-unit currencies and hundredths otherwise.
/// An operator starts the next amount
/// (a second one replaces the first), ⌫ takes back the last digit or operator, and = works the sum
/// out. Text is canonical ("12.34 + 5.00"); the screen swaps in the budget's decimal mark.
enum AmountPad {
    static let operators = ["×", "÷", "+", "−"]
    private static func isOperator(_ token: String) -> Bool { operators.contains(token) }

    /// Cents as the keypad shows them: 1234 as "12.34".
    static func show(_ cents: Int64) -> String {
        let whole = cents.magnitude / 100
        let part = cents.magnitude % 100
        return (cents < 0 ? "-" : "") + "\(whole)." + (part < 10 ? "0" : "") + "\(part)"
    }

    /// An amount as typed ("12.50", "1,200", "7") in cents, or nil when it isn't one.
    static func cents(_ text: String) -> Int64? {
        let plain = text.replacingOccurrences(of: ",", with: "")
        guard plain.range(of: #"^-?\d*(\.\d{0,2})?$"#, options: .regularExpression) != nil else { return nil }
        let negative = plain.hasPrefix("-")
        let unsigned = negative ? String(plain.dropFirst()) : plain
        let parts = unsigned.split(separator: ".", omittingEmptySubsequences: false)
        let whole = String(parts.first ?? "")
        let fraction = parts.count > 1 ? String(parts[1]) : ""
        if whole.isEmpty && fraction.isEmpty { return nil }
        guard let units = Int64(whole.isEmpty ? "0" : whole), units < 1_000_000_000_000_000,
              let hundredths = Int64(fraction.padding(toLength: 2, withPad: "0", startingAt: 0)) else { return nil }
        let value = units * 100 + hundredths
        return negative ? -value : value
    }

    /// An amount or an operator. Made once: the keypad asks for a sum's parts several times a key.
    private static let token = try! NSRegularExpression(pattern: #"-?\d[\d,]*(?:\.\d*)?|\.\d+|[×÷+−]"#)

    static func tokens(_ text: String) -> [String] {
        let range = NSRange(text.startIndex..., in: text)
        return token.matches(in: text, range: range).compactMap { Range($0.range, in: text).map { String(text[$0]) } }
    }

    /// What the keypad shows, in cents: × and ÷ before + and −. Nil when it ends on an operator or divides by zero.
    static func value(_ text: String) -> Int64? {
        let list = tokens(text)
        guard let last = list.last, !isOperator(last) else { return nil }
        var values: [Int64] = []
        var ops: [String] = []
        for token in list {
            if isOperator(token) { ops.append(token); continue }
            guard let v = cents(token) else { return nil }
            if let op = ops.last, op == "×" || op == "÷" {
                ops.removeLast()
                guard let left = values.popLast() else { return nil }
                if op == "÷" && v == 0 { return nil }
                let result = op == "×"
                    ? rounded(Decimal(left) * Decimal(v) / 100)
                    : rounded(Decimal(left) * 100 / Decimal(v))
                guard let result else { return nil }
                values.append(result)
            } else {
                values.append(v)
            }
        }
        guard var total = values.first else { return nil }
        for index in 1..<max(1, values.count) {
            let (next, overflow) = ops[index - 1] == "−"
                ? total.subtractingReportingOverflow(values[index])
                : total.addingReportingOverflow(values[index])
            if overflow { return nil }
            total = next
        }
        return total
    }

    /// Half away from zero, as BigDecimal's HALF_UP does.
    private static func rounded(_ value: Decimal) -> Int64? {
        var input = value
        var output = Decimal()
        NSDecimalRound(&output, &input, 0, .plain)
        let number = NSDecimalNumber(decimal: output)
        guard number.compare(NSDecimalNumber(value: Int64.max)) != .orderedDescending,
              number.compare(NSDecimalNumber(value: Int64.min)) != .orderedAscending else { return nil }
        return number.int64Value
    }

    /// The keypad's text after a key: a digit, "00", an operator, "⌫" or "=".
    static func press(_ text: String, _ key: String, currency: String = "") -> String {
        var list = tokens(text)
        let last = list.last
        if isOperator(key) {
            guard let last else { return text }
            if isOperator(last) { list.removeLast() }
            return (list + [key]).joined(separator: " ")
        }
        if key == "=" { return value(text).map(show) ?? text }
        var current: Int64 = 0
        if let last, !isOperator(last) {
            guard let parsed = cents(last) else { return text }
            current = parsed
            list.removeLast()
        } else if key == "⌫" {
            return list.dropLast().joined(separator: " ")
        }
        guard let next = CurrencyText.keypadAmount(current, key: key, currency: currency) else { return text }
        if next != 0 || key != "⌫" { list.append(show(next)) }
        return list.joined(separator: " ")
    }

    /// Whether the text is a sum still to be worked out.
    static func isSum(_ text: String) -> Bool { tokens(text).contains(where: isOperator) }
}
