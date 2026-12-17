import Foundation

/// The language the app runs in, as iOS resolved it from the person's preferred languages or from
/// the app's own language (Settings → UrBudget → Language). System is iOS's default. Changing it
/// there restarts the app, so it holds for the life of the process.
enum AppLanguage {
    static let supported: Set<String> = ["en", "ar", "es", "de", "fr", "pt-BR", "ja", "ko", "it", "tr", "pl", "ru", "zh-Hans", "zh-Hant"]

    /// Canonical language code, as the engine is told it.
    static let code: String = normalize(Bundle.main.preferredLocalizations.first ?? "en")

    static func normalize(_ tag: String) -> String {
        let parts = tag.lowercased().replacingOccurrences(of: "_", with: "-").split(separator: "-").map(String.init)
        switch parts.first ?? "" {
        case "ar": return "ar"
        case "es": return "es"
        case "de": return "de"
        case "fr": return "fr"
        case "pt": return "pt-BR"
        case "ja": return "ja"
        case "ko": return "ko"
        case "it": return "it"
        case "tr": return "tr"
        case "pl": return "pl"
        case "ru": return "ru"
        case "zh":
            return parts.dropFirst().contains(where: { ["hant", "tw", "hk", "mo"].contains($0) }) ? "zh-Hant" : "zh-Hans"
        default: return "en"
        }
    }

    static var isRightToLeft: Bool { code == "ar" }

    /// The language's name in its own language, as language lists show it whatever the app's language.
    static var name: String {
        switch code {
        case "ar": return "العربية"
        case "es": return "Español"
        case "de": return "Deutsch"
        case "fr": return "Français"
        case "pt-BR": return "Português (Brasil)"
        case "ja": return "日本語"
        case "ko": return "한국어"
        case "it": return "Italiano"
        case "tr": return "Türkçe"
        case "pl": return "Polski"
        case "ru": return "Русский"
        case "zh-Hans": return "简体中文"
        case "zh-Hant": return "繁體中文"
        default: return "English"
        }
    }

    /// Left-to-right text (an amount, a sum) kept whole inside right-to-left text, so "-1,234.56 SAR"
    /// never comes out as "1,234.56 SAR-". In LTR languages text is returned as it is.
    static func leftToRight(_ text: String) -> String {
        isRightToLeft && !text.isEmpty ? "\u{2066}" + text + "\u{2069}" : text
    }

    /// Names joined as a sentence lists them in the app's language: "Rent, Salary and Insurance",
    /// with "،" and "و" in Arabic. In Arabic each name is isolated, so a Latin one keeps its order.
    static func list(_ items: [String]) -> String {
        let parts = isRightToLeft ? items.map { "\u{2068}" + $0 + "\u{2069}" } : items
        return parts.formatted(.list(type: .and).locale(Locale(identifier: code)))
    }

    /// A figure before and after a change, "120.00 → 150.00". In Arabic it reads right to left
    /// like the delete review's mirrored arrow: the figure before on the right, "←", the one after.
    static func change(_ before: String, _ after: String) -> String {
        guard isRightToLeft else { return "\(before) → \(after)" }
        return "\u{2067}\u{2068}\(before)\u{2069} ← \u{2068}\(after)\u{2069}\u{2069}"
    }

    /// Tells the engine the language for the messages it writes (errors, sync and import status).
    /// Older engines don't know the request; the app carries on in English messages then.
    static func tellEngine() {
        _ = try? NativeCore.service("set_language", ["language": .string(code)])
    }
}

extension Locale {
    /// The app's language and the person's region, with Western digits (0–9) as budgets write them,
    /// for counts and other numbers inside the app's text.
    /// Its calendar is the Gregorian one budgets keep, even where the region's is another.
    static var app: Locale {
        var components = Locale.Components(locale: .current)
        components.numberingSystem = Locale.NumberingSystem("latn")
        components.calendar = .gregorian
        return Locale(components: components)
    }
}

extension Calendar {
    /// The calendar a budget's days are on, Gregorian, with the region's first weekday and the
    /// app's language: date pickers show the same day the rest of the app writes, never a Hijri one.
    static var app: Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.locale = .app
        calendar.timeZone = .current
        calendar.firstWeekday = Calendar.current.firstWeekday
        return calendar
    }
}
