import Foundation

/// Budget dates are ISO text ("2026-10-21", months "2026-10"), as the portable schema stores them.
/// Calendar arithmetic uses UTC so a day never shifts with daylight saving.
enum Dates {
    private static let utc: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC")!
        return calendar
    }()

    private static func formatter(_ format: String, utc: Bool = true) -> DateFormatter {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.calendar = Calendar(identifier: .gregorian)
        // The device's zone as it is now: one read once would keep "today" and the day pickers in
        // the zone the app was opened in, after a flight.
        formatter.timeZone = utc ? TimeZone(identifier: "UTC") : .autoupdatingCurrent
        formatter.dateFormat = format
        return formatter
    }

    /// Month and weekday names for people: English as written here, or in non-English languages
    /// the localized names and order on the Gregorian calendar with Western digits.
    private static func names(_ english: String, localized template: String) -> DateFormatter {
        guard AppLanguage.code != "en" else { return formatter(english) }
        let df = DateFormatter()
        df.locale = .app
        df.calendar = Calendar(identifier: .gregorian)
        df.timeZone = TimeZone(identifier: "UTC")
        df.setLocalizedDateFormatFromTemplate(template)
        // Some Arabic regions add the era ("م") after the year; a budget's dates don't need it,
        // and Android's don't carry it.
        df.dateFormat = df.dateFormat.replacingOccurrences(of: " G", with: "").replacingOccurrences(of: "G", with: "")
        return df
    }

    private static let isoDay = formatter("yyyy-MM-dd")
    private static let localDay = formatter("yyyy-MM-dd", utc: false)
    private static let monthYear = names("MMMM yyyy", localized: "MMMMy")
    private static let shortMonthYear = names("MMM yyyy", localized: "MMMy")
    private static let shortMonth = names("MMM", localized: "MMM")
    private static let monthName = names("MMMM", localized: "MMMM")
    private static let dayMonthFirst = names("EEEE, MMMM d, yyyy", localized: "EEEEdMMMMy")
    private static let dayFirst = names("EEEE, d MMMM yyyy", localized: "EEEEdMMMMy")
    private static let dayShort = names("d MMM yyyy", localized: "dMMMy")
    private static let dayMonth = names("d MMM", localized: "dMMM")

    /// Today on this device, as the budget's day.
    static var today: String { localDay.string(from: Date()) }
    static var currentMonth: String { String(today.prefix(7)) }

    /// A budget day as its moment, midnight UTC. Worked out from the digits: a date formatter
    /// takes far longer, and a screen asks for a month's or a day's date many times each time it's
    /// drawn. Years before 1600, where the formatter's calendar turns Julian, go the long way.
    static func day(_ iso: String) -> Date? {
        if let days = dayNumber(iso) { return Date(timeIntervalSince1970: Double(days) * 86_400) }
        guard iso.count == 10, let date = isoDay.date(from: iso), isoDay.string(from: date) == iso else { return nil }
        return date
    }

    static func iso(_ date: Date) -> String {
        let days = (date.timeIntervalSince1970 / 86_400).rounded(.down)
        // 1600-01-01 to 9999-12-31, in days since 1970.
        guard days >= -135_140, days <= 2_932_896 else { return isoDay.string(from: date) }
        let (year, month, day) = civil(Int(days))
        var text = [UInt8](repeating: UInt8(ascii: "-"), count: 10)
        func put(_ value: Int, at start: Int, digits: Int) {
            var rest = value
            for index in stride(from: start + digits - 1, through: start, by: -1) {
                text[index] = UInt8(ascii: "0") + UInt8(rest % 10)
                rest /= 10
            }
        }
        put(year, at: 0, digits: 4)
        put(month, at: 5, digits: 2)
        put(day, at: 8, digits: 2)
        return String(decoding: text, as: UTF8.self)
    }

    /// "2026-10-21" as days since 1970-01-01, or nil when it isn't a day written exactly so in
    /// the years 1600 to 9999.
    private static func dayNumber(_ iso: String) -> Int? {
        let text = iso.utf8
        guard text.count == 10 else { return nil }
        var parts = [0, 0, 0], part = 0
        for (index, byte) in text.enumerated() {
            if index == 4 || index == 7 {
                guard byte == UInt8(ascii: "-") else { return nil }
                part += 1
            } else {
                guard byte >= UInt8(ascii: "0"), byte <= UInt8(ascii: "9") else { return nil }
                parts[part] = parts[part] * 10 + Int(byte - UInt8(ascii: "0"))
            }
        }
        let year = parts[0], month = parts[1], day = parts[2]
        guard year >= 1600, (1...12).contains(month), day >= 1 else { return nil }
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
        let length = month == 2 ? (leap ? 29 : 28) : [4, 6, 9, 11].contains(month) ? 30 : 31
        guard day <= length else { return nil }
        // Days from a civil date, counting years from March so a leap day ends one.
        let y = month <= 2 ? year - 1 : year
        let era = y / 400, yearOfEra = y - era * 400
        let dayOfYear = (153 * (month > 2 ? month - 3 : month + 9) + 2) / 5 + day - 1
        let dayOfEra = yearOfEra * 365 + yearOfEra / 4 - yearOfEra / 100 + dayOfYear
        return era * 146_097 + dayOfEra - 719_468
    }

    /// The civil date of a day counted from 1970-01-01 (on or after 1600).
    private static func civil(_ days: Int) -> (year: Int, month: Int, day: Int) {
        let z = days + 719_468
        let era = z / 146_097, dayOfEra = z - era * 146_097
        let yearOfEra = (dayOfEra - dayOfEra / 1_460 + dayOfEra / 36_524 - dayOfEra / 146_096) / 365
        let dayOfYear = dayOfEra - (365 * yearOfEra + yearOfEra / 4 - yearOfEra / 100)
        let shifted = (5 * dayOfYear + 2) / 153
        let month = shifted < 10 ? shifted + 3 : shifted - 9
        return (yearOfEra + era * 400 + (month <= 2 ? 1 : 0), month, dayOfYear - (153 * shifted + 2) / 5 + 1)
    }

    /// A date picker works in local time; the budget day is the local calendar day it shows.
    static func pickerDate(_ iso: String) -> Date {
        localDay.date(from: iso) ?? Date()
    }

    static func fromPicker(_ date: Date) -> String { localDay.string(from: date) }

    /// The day a day's calendar starts on: its own, or for an empty one today, moved into the days
    /// it allows. As `pickerDate` it's that day's local midnight, as a tap on a day gives, never
    /// the time it was opened.
    static func pickerStart(_ iso: String, earliest: String? = nil, latest: String? = nil, today: String = Dates.today) -> String {
        guard iso.isEmpty else { return iso }
        var day = today
        if let earliest, !earliest.isEmpty, day < earliest { day = earliest }
        if let latest, !latest.isEmpty, day > latest { day = latest }
        return day
    }

    static func isMonth(_ month: String) -> Bool {
        month.count == 7 && day(month + "-01") != nil
    }

    static func addMonths(_ month: String, _ count: Int) -> String {
        guard let first = day(month + "-01"), let moved = utc.date(byAdding: .month, value: count, to: first) else { return month }
        return String(iso(moved).prefix(7))
    }

    static func addDays(_ iso: String, _ count: Int) -> String {
        guard let date = day(iso), let moved = utc.date(byAdding: .day, value: count, to: date) else { return iso }
        return self.iso(moved)
    }

    /// The first and last day of a month.
    static func monthBounds(_ month: String) -> (String, String) {
        guard let first = day(month + "-01"), let next = utc.date(byAdding: .month, value: 1, to: first),
              let last = utc.date(byAdding: .day, value: -1, to: next) else { return ("", "") }
        return (iso(first), iso(last))
    }

    static func year(_ month: String) -> Int { Int(month.prefix(4)) ?? 2026 }
    static func monthNumber(_ month: String) -> Int { Int(month.dropFirst(5).prefix(2)) ?? 1 }
    static func month(year: Int, number: Int) -> String { String(format: "%04d-%02d", year, number) }

    /// "October 2026".
    static func monthLabel(_ month: String) -> String {
        day(month + "-01").map(monthYear.string(from:)) ?? month
    }

    /// "Oct 2026", as the budget's month header shows it.
    static func shortMonthLabel(_ month: String) -> String {
        day(month + "-01").map(shortMonthYear.string(from:)) ?? month
    }

    /// "Oct".
    static func shortMonthName(_ month: String) -> String {
        day(month + "-01").map(shortMonth.string(from:)) ?? month
    }

    /// "October".
    static func monthName(_ month: String) -> String {
        day(month + "-01").map(monthName.string(from:)) ?? month
    }

    /// "Wednesday, October 21, 2026", or "Wednesday, 21 October 2026" when dates go day first.
    static func dayLabel(_ iso: String, monthFirst: Bool) -> String {
        guard let date = day(iso) else { return iso }
        return (monthFirst ? dayMonthFirst : dayFirst).string(from: date)
    }

    /// "21 Oct 2026".
    static func shortDay(_ iso: String) -> String {
        day(String(iso.prefix(10))).map(dayShort.string(from:)) ?? iso
    }

    /// "21 Oct", for moves and changes. A moment, which the engine writes in UTC, is the day it
    /// was on this device: a move made late in the evening is not tomorrow's.
    static func dayAndMonth(_ iso: String?) -> String? {
        guard let iso, let date = day(String(iso.prefix(10))) else { return nil }
        return dayMonth.string(from: deviceDay(ofMoment: iso, on: date) ?? date)
    }

    /// The device's day of a moment written in UTC ("2026-12-07T01:00:00…+00:00"), as that day's
    /// midnight UTC; nil for a bare day or a moment written any other way.
    private static func deviceDay(ofMoment iso: String, on day: Date) -> Date? {
        let text = Array(iso.utf8)
        guard text.count >= 20, text[10] == UInt8(ascii: "T"), iso.hasSuffix("Z") || iso.hasSuffix("+00:00") else { return nil }
        func two(_ at: Int) -> Int? {
            let tens = Int(text[at]) - 48, ones = Int(text[at + 1]) - 48
            return (0...9).contains(tens) && (0...9).contains(ones) ? tens * 10 + ones : nil
        }
        guard let hours = two(11), let minutes = two(14), let seconds = two(17) else { return nil }
        let moment = day.addingTimeInterval(TimeInterval(hours * 3600 + minutes * 60 + seconds))
        return Dates.day(localDay.string(from: moment))
    }

    /// "1st", "22nd" in English; other languages write the day's number directly.
    static func ordinal(_ n: Int) -> String {
        if AppLanguage.code != "en" { return String(n) }
        let suffix: String
        if (11...13).contains(n % 100) { suffix = "th" } else {
            switch n % 10 { case 1: suffix = "st"; case 2: suffix = "nd"; case 3: suffix = "rd"; default: suffix = "th" }
        }
        return "\(n)\(suffix)"
    }

    /// "2026-10-01" in a sentence: "October 1st" when dates go month first, else "1 October".
    static func deadline(_ iso: String, monthFirst: Bool) -> String {
        guard let date = day(iso) else { return iso }
        let name = monthName.string(from: date)
        let dayNumber = utc.component(.day, from: date)
        switch AppLanguage.code {
        case "ja", "zh-Hans", "zh-Hant": return "\(name)\(dayNumber)日"
        case "ko": return "\(name) \(dayNumber)일"
        case "de": return "\(dayNumber). \(name)"
        case "es", "pt-BR": return "\(dayNumber) de \(name)"
        case "ar", "fr", "it", "tr", "pl", "ru": return "\(dayNumber) \(name)"
        default: return monthFirst ? "\(name) \(ordinal(dayNumber))" : "\(dayNumber) \(name)"
        }
    }
}

/// The months a month field can take (Request 65): from `earliest` through `latest`, either open,
/// none of `taken`, and only months a budget can store. The month grid offers only these, so it
/// never picks one the save then refuses.
struct MonthLimits: Equatable {
    var earliest: String?
    var latest: String?
    /// Months another entry has already (a target's changes, a loan's other rate changes).
    var taken: Set<String> = []

    /// The years the grid goes to: four digits, as budgets write them.
    static let years = 1600...9999

    func allows(_ month: String) -> Bool {
        guard Dates.isMonth(month), Self.years.contains(Dates.year(month)) else { return false }
        if let earliest, Dates.isMonth(earliest), month < earliest { return false }
        if let latest, Dates.isMonth(latest), month > latest { return false }
        return !taken.contains(month)
    }

    /// Whether the grid goes to `year`: inside the years the first and last months allow.
    func reaches(_ year: Int) -> Bool {
        guard Self.years.contains(year) else { return false }
        if let earliest, Dates.isMonth(earliest), year < Dates.year(earliest) { return false }
        if let latest, Dates.isMonth(latest), year > Dates.year(latest) { return false }
        return true
    }

    /// The year the grid opens on: the field's month's, or with no month yet (or none of that
    /// year's allowed) the nearest year that has one, counting from this month's year.
    func openingYear(_ month: String, current: String) -> Int {
        let start = Dates.isMonth(month) ? Dates.year(month) : Dates.isMonth(current) ? Dates.year(current) : 2026
        func any(_ year: Int) -> Bool { (1...12).contains { allows(Dates.month(year: year, number: $0)) } }
        for distance in 0...200 {
            if any(start + distance) { return start + distance }
            if any(start - distance) { return start - distance }
        }
        return start
    }
}
