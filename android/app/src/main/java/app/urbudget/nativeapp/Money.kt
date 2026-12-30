package app.urbudget.nativeapp

import java.math.BigDecimal
import java.math.RoundingMode
import java.text.NumberFormat
import java.util.Locale
import java.util.Currency
import java.util.concurrent.ConcurrentHashMap
import java.time.format.DateTimeFormatter
import org.json.JSONObject

/** Exact text conversion only; budget arithmetic belongs to Rust. The portable schema uses cents. */
object Money {
    @Volatile private var settings = Format()
    @Volatile private var dateFormat = "iso"
    /** The interface's language, for month and day names; digits stay Western whatever it is. */
    @Volatile private var language: Locale = Locale.ENGLISH
    /** The interface's language, for names that aren't formats (currency names). */
    val interfaceLocale: Locale get() = language
    /** Whether the interface reads right to left, so amounts and dates are kept as left-to-right runs inside it. */
    @Volatile var rightToLeft = false
        private set
    // Same currencies as investment_stats::NO_DECIMALS. Stored amounts remain in hundredths.
    private val wholeCurrencies = setOf("BIF", "CLP", "DJF", "GNF", "ISK", "JPY", "KMF", "KRW",
        "PYG", "RWF", "UGX", "VND", "VUV", "XAF", "XOF", "XPF")
    fun usesWholeUnits(currency: String) = currency in wholeCurrencies
    val currency: String get() = settings.currency

    /** Both keypads keep hundredths in storage. Edit an existing fractional operand
     * (a calculation or an older draft) without discarding its precision. */
    internal fun keypadAmount(amount: Long, key: String, currency: String, widget: Boolean = false): Long? {
        val unit = if (usesWholeUnits(currency) && amount % 100L == 0L) 100L else 1L
        val digits = amount / unit
        if (key == "⌫") return digits / 10 * unit
        if (key != "00" && (key.length != 1 || key[0] !in '0'..'9')) return null
        val shift = if (key == "00") 100L else 10L
        val limit = if (widget) 1_000_000_000L else 1_000_000_000_000L / unit
        if (digits <= -limit / shift || digits >= limit / shift) return null
        val digit = key.toLong()
        return (digits * shift + if (amount < 0) -digit else digit) * unit
    }

    data class Format(val decimal: String = ".", val group: String = ",", val symbol: String = "after", val currency: String = "SAR") {
        private val grouped = if (group.isNotEmpty() && group != decimal) "|[0-9]{1,3}(?:${Regex.escape(group)}[0-9]{3})+" else ""
        val input = Regex("[+-]?(?:[0-9]+$grouped)(?:${Regex.escape(decimal)}[0-9]{1,2})?")
    }
    private val symbols = ConcurrentHashMap<String, String>()
    /**
     * The budget's date formats. "15 Oct 2026" names its month in English in every app language, as
     * the iPhone and desktop write it: it's a setting of the budget's, not the interface's
     * (docs/LOCALIZATION.md), so a synced budget reads the same on each device.
     */
    private val dates = mapOf("dmy" to "dd/MM/yyyy", "mdy" to "MM/dd/yyyy", "dmmmy" to "d MMM yyyy", "iso" to "yyyy-MM-dd")
    /** A month in each date format: figures as its dates have them, or the month's short English name where they have names. */
    private val months = mapOf("dmy" to "MM/yyyy", "mdy" to "MM/yyyy", "dmmmy" to "MMM yyyy", "iso" to "yyyy-MM")
    private val formatters = ConcurrentHashMap<Pair<String, Locale>, DateTimeFormatter>()
    private val bidiMarks = Regex("[\u200E\u200F\u2066-\u2069]")
    fun configure(budget: JSONObject) {
        dateFormat = budget.optString("dateFormat", "iso")
        settings = formatOf(budget)
    }

    /** Shared with widgets. An explicit empty group disables grouping. */
    internal fun formatOf(budget: JSONObject, fallbackSymbol: String? = null): Format {
        val saved = budget.optJSONObject("numberFormat")
        val currency = budget.optString("currency", "SAR")
        return Format(saved?.optString("decimal")?.takeIf { it in setOf(".", ",") } ?: ".",
            (saved?.opt("group") as? String)?.takeIf { it in setOf(",", ".", " ", "'", "") } ?: ",",
            saved?.optString("symbol")?.takeIf { it in setOf("before", "after", "none") } ?: fallbackSymbol ?: defaultSymbol(currency), currency)
    }

    /**
     * The interface's language: month and day names follow it, while the budget's settings keep
     * deciding the order of a date and how amounts are written (docs/LOCALIZATION.md).
     */
    fun useInterface(locale: Locale, rightToLeft: Boolean) {
        language = locale
        this.rightToLeft = rightToLeft
    }

    /**
     * Text that must read left to right (an amount, a date, a signed figure or a sum), isolated as one
     * run when the interface is right to left. Already-isolated pieces inside it join that run.
     */
    fun ltr(text: String): String = if (rightToLeft && text.isNotEmpty()) "\u2066${text.replace("\u2066", "").replace("\u2069", "")}\u2069" else text

    /**
     * Text the person wrote (a name, a memo, an email), isolated in its own direction when the
     * interface is right to left, so "Car (2024)" never comes out as "(Car (2024". Display only.
     */
    fun own(text: String): String = if (rightToLeft && needsIsolating(text)) "$FSI$text$PDI" else text

    /**
     * Whether a right-to-left line needs [text] isolated: it starts left to right, or it is bare
     * figures ("2026-10-15") that an Arabic word before them would turn into "15-10-2026". Arabic
     * text, and lines already made of isolated pieces, read right as they are.
     */
    private fun needsIsolating(text: String): Boolean {
        var depth = 0
        var isolated = false
        for (c in text) {
            when (c) {
                '\u2066', '\u2067', '\u2068' -> { depth++; isolated = true; continue }
                '\u2069' -> { if (depth > 0) depth--; continue }
            }
            if (depth > 0) continue
            when (Character.getDirectionality(c)) {
                Character.DIRECTIONALITY_LEFT_TO_RIGHT -> return true
                Character.DIRECTIONALITY_RIGHT_TO_LEFT, Character.DIRECTIONALITY_RIGHT_TO_LEFT_ARABIC -> return false
            }
        }
        return text.isNotEmpty() && !isolated
    }

    /**
     * Short pieces joined by " · ", each isolated, so a right-to-left line reads them in order even
     * when neighbours are both Latin ("Checking · Groceries") or a name runs into a date.
     */
    fun joined(pieces: Iterable<String>): String = pieces.joinToString(" · ") { own(it) }
    /** Between an amount and its currency code or symbol: a no-break space. */
    const val CodeSpace = "\u00A0"
    private const val FSI = "\u2068"
    private const val PDI = "\u2069"

    /** A date pattern with the interface's month and day names and Western digits. */
    fun pattern(pattern: String): DateTimeFormatter = formatters.computeIfAbsent(pattern to language) { (p, locale) -> DateTimeFormatter.ofPattern(p, locale) }

    /** A day's name in the interface's language: "Monday", or "Mon" when short. */
    fun weekday(day: java.time.DayOfWeek, short: Boolean = false): String =
        day.getDisplayName(if (short) java.time.format.TextStyle.SHORT else java.time.format.TextStyle.FULL, language)

    private fun currencySymbol(currency: String) = symbols.computeIfAbsent(currency) { runCatching { Currency.getInstance(it).getSymbol(Locale.ENGLISH) }.getOrDefault(it) }
    /** Where a currency's symbol goes unless a budget says otherwise: before a sign ($1.00), after a code (1.00 SAR). */
    fun defaultSymbol(currency: String): String = if (currencySymbol(currency) == currency) "after" else "before"

    /** An amount as typed, in cents, read as the open budget writes amounts, or as [format] does. */
    fun parse(text: String, currency: String = "SAR", format: Format = settings): Long {
        val normalized = text.replace(bidiMarks, "").trim().replace("٫", format.decimal).replace("٬", format.group)
            .map { char -> if (char.isDigit()) Character.digit(char, 10).digitToChar() else char }.joinToString("")
        require(format.input.matches(normalized)) { Words[R.string.money_invalid_amount, format.decimal] }
        val ungrouped = if (format.group.isNotEmpty() && format.group != format.decimal) normalized.replace(format.group, "") else normalized
        val cents = try { BigDecimal(ungrouped.replace(format.decimal, ".")).movePointRight(2).longValueExact() }
            catch (_: ArithmeticException) { throw IllegalArgumentException(Words[R.string.money_too_large]) }
        require(cents in -1_000_000_000_000L..1_000_000_000_000L) { Words[R.string.money_too_large] }
        return cents
    }

    /** [amount] as the budget writes it; while amounts are hidden ([AmountPrivacy]), the mask. */
    fun format(amount: Long, currency: String = "SAR"): String = if (AmountPrivacy.hidden) AmountPrivacy.MASK else exact(amount, currency)

    /** [format]'s figure even while amounts are hidden: for what's kept, searched, sent or typed. */
    fun exact(amount: Long, currency: String = "SAR"): String = ltr(plain(amount, currency, plus = false))

    /** [amount] in [format] rather than the open budget's: see [starting]. */
    fun format(amount: Long, currency: String, format: Format): String = ltr(plain(amount, currency, plus = false, format))

    /**
     * How a new budget in [currency] will write amounts on this device, before there is one: the
     * device's separators (DeviceFormats.applyTo) and the symbol where [configure] puts it. The
     * first screen's lesson, so "$800.00" there is "$800.00" in the budget it makes.
     */
    fun starting(currency: String, locale: Locale = DeviceFormats.deviceLocale()): Format {
        val (decimal, group) = DeviceFormats.separators(locale)
        return Format(decimal, group, defaultSymbol(currency), currency)
    }

    /** An amount with its sign either way: "+12.00" for money in, "-12.00" for money out; [trimmed], as [Money.trimmed]. */
    fun signed(amount: Long, currency: String = "SAR", trimmed: Boolean = false): String =
        if (AmountPrivacy.hidden) AmountPrivacy.MASK else if (trimmed) ltr(trim(plain(amount, currency, plus = true), amount)) else exactSigned(amount, currency)

    /** [format] without the cents of a round amount ("$4,050"), for a sentence. */
    fun trimmed(amount: Long, currency: String): String = if (AmountPrivacy.hidden) AmountPrivacy.MASK else ltr(trim(plain(amount, currency, plus = false), amount))

    /** [text], whose lines don't break between a plus sign and its amount. */
    fun unbroken(text: String): String = text.replace("+", "+\u2060")

    /** An amount to whole units with no symbol ("4,050"), for the figure over a bar. */
    fun units(amount: Long): String = if (AmountPrivacy.hidden) AmountPrivacy.MASK else ltr(count(Math.floorDiv(kotlin.math.abs(amount) + 50, 100L).let { if (amount < 0) -it else it }))

    private fun trim(text: String, amount: Long): String {
        val cents = settings.decimal + "00"
        val at = if (amount % 100 == 0L) text.lastIndexOf(cents) else -1
        return if (at < 0) text else text.removeRange(at, at + cents.length)
    }

    /** [signed]'s figure even while amounts are hidden. */
    fun exactSigned(amount: Long, currency: String = "SAR"): String = ltr(plain(amount, currency, plus = true))

    /** A count grouped the way the budget writes amounts ("2,730", "2.730"), in Western digits. */
    fun count(n: Long): String = (if (n < 0) "-" else "") + group(n.toString().removePrefix("-"), settings.group)

    private fun group(whole: String, separator: String): String = buildString(whole.length + whole.length / 3) {
        whole.forEachIndexed { index, digit ->
            if (index > 0 && (whole.length - index) % 3 == 0) append(separator)
            append(digit)
        }
    }

    /** Shared with widgets and previews, which have their own copy of the budget's format. */
    internal fun unsigned(amount: Long, currency: String, decimal: String, separator: String): String {
        // Slice the integer's decimal text: no floating point and no abs(Long.MIN_VALUE).
        val digits = amount.toString().removePrefix("-").padStart(3, '0')
        val whole = group(digits.dropLast(2), separator)
        return if (amount % 100L == 0L && usesWholeUnits(currency)) whole else whole + decimal + digits.takeLast(2)
    }

    private fun plain(amount: Long, currency: String, plus: Boolean, format: Format = settings): String {
        val number = unsigned(amount, currency, format.decimal, format.group)
        val sign = if (amount < 0) "-" else if (plus && amount > 0) "+" else ""
        val symbol = currencySymbol(currency)
        // A no-break space between the figure and its code, so a line never breaks between them ("107.06 / SAR").
        return when (format.symbol) {
            "before" -> "$sign$symbol${if (symbol == currency) CodeSpace else ""}$number"
            "none" -> "$sign$number"
            else -> "$sign$number$CodeSpace$symbol"
        }
    }

    fun editable(amount: Long, isRate: Boolean = false, format: Format = settings): String {
        return (if (amount < 0) "-" else "") + unsigned(amount, if (isRate) "" else format.currency, format.decimal, "")
    }

    /** Render the keypad's canonical two-place tokens without changing the input or arithmetic. */
    fun expression(text: String): String {
        val format = settings
        val shown = if (usesWholeUnits(format.currency)) text.replace(".00", "") else text
        return shown.replace(".", format.decimal)
    }
    /** The budget's decimal mark, for the keypad's display. */
    fun decimalMark(): String = settings.decimal
    fun date(iso: String): String = runCatching {
        dated(java.time.LocalDate.parse(iso).format(budgetPattern(dates[dateFormat] ?: dates.getValue("iso"))))
    }.getOrDefault(iso)

    /** One of the budget's own date formats: its month names in English, whatever the interface's language. */
    private fun budgetPattern(pattern: String): DateTimeFormatter =
        formatters.computeIfAbsent(pattern to Locale.ENGLISH) { (p, locale) -> DateTimeFormatter.ofPattern(p, locale) }

    /**
     * A month ("2027-01") as the budget's date format writes its dates (Request 65): "2027-01" for
     * 2027-01-15, "01/2027" for 15/01/2027 or 01/15/2027, "Jan 2027" for 15 Jan 2027. What a month
     * field shows; headings and sentences keep the month's full name ([monthYear]).
     */
    fun month(month: String): String = runCatching {
        dated(java.time.YearMonth.parse(month).format(budgetPattern(months[dateFormat] ?: months.getValue("iso"))))
    }.getOrDefault(month)

    /**
     * Where a pattern for a skeleton ("MMMMy") comes from in a language: the phone's own (ICU's best
     * pattern, "LLLL y 'г'." in Russian, "y年M月" in Japanese); null where there's none, as in a test
     * on the PC, which sets its own.
     */
    @Volatile internal var skeletons: (Locale, String) -> String? = { locale, skeleton ->
        runCatching { android.text.format.DateFormat.getBestDateTimePattern(locale, skeleton) }.getOrNull()
    }
        set(value) { field = value; headings.clear() }
    private val headings = ConcurrentHashMap<Pair<String, Locale>, DateTimeFormatter>()

    /**
     * A month and its year as a heading says it, in the interface's language: in the language's own
     * order, with the month in the form it takes on its own and no era ("May 2026", "maj 2026",
     * "май 2026 г.", "2026年5月"; "May 2026" when [short]), in Western digits. English keeps "May 2026".
     */
    fun monthYear(month: java.time.YearMonth, short: Boolean = false): String = month.format(heading(if (short) "MMMy" else "MMMMy", if (short) "LLL yyyy" else "LLLL yyyy"))

    /** A month's name on its own, as a heading or a month grid's cell says it: "май", not the "мая" of "1 мая". */
    fun monthName(month: java.time.YearMonth, short: Boolean = false): String = month.format(pattern(if (short) "LLL" else "LLLL"))

    /** A day of a month near enough to need no year, in the interface's language: "15 Jun", "6月15日". */
    fun dayMonth(iso: String): String = runCatching { dated(java.time.LocalDate.parse(iso.take(10)).format(heading("MMMd", "d MMM"))) }.getOrDefault(iso)

    /** The phone's pattern for [skeleton] in the interface's language, less any era; [fallback] in English or where there's none. */
    private fun heading(skeleton: String, fallback: String): DateTimeFormatter = headings.computeIfAbsent(skeleton to language) { (s, locale) ->
        val best = if (locale.language == "en") null else skeletons(locale, s)?.replace(Regex(" ?G+"), "")?.trim()?.ifEmpty { null }
        best?.let { runCatching { DateTimeFormatter.ofPattern(it, locale) }.getOrNull() } ?: DateTimeFormatter.ofPattern(fallback, locale)
    }

    /**
     * A written date as one run: left to right when it's figures ("12/05/2026"), but in its own
     * direction when it holds an Arabic month ("1 ديسمبر 2026"), which a left-to-right run would read
     * year first.
     */
    fun dated(text: String): String =
        if (rightToLeft && text.any { Character.getDirectionality(it).let { d -> d == Character.DIRECTIONALITY_RIGHT_TO_LEFT || d == Character.DIRECTIONALITY_RIGHT_TO_LEFT_ARABIC } })
            "$FSI$text$PDI" else ltr(text)
}
