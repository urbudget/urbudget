package app.urbudget.nativeapp

import androidx.compose.runtime.Immutable
import org.json.JSONArray
import org.json.JSONObject
import java.math.BigDecimal
import java.math.RoundingMode
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.YearMonth
import java.time.format.DateTimeFormatter
import java.time.format.TextStyle
import java.util.Locale
import java.util.TreeMap
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow

/*
 * The reports' figures, ported from the desktop's React reports (the desktop reports in desktop/src/reports,
 * PhoneReports.tsx, charts/scale.ts). The shared engine (crates/urbudget-core/src/reports.rs)
 * does the accounting; this file shapes its JSON into immutable models with every label and
 * amount already formatted, so lists and charts only lay out and draw.
 */

/** Chart colours: 0 to 7 are the report series (series-1..8 in reports.css); the rest are roles. */
object ReportColors {
    const val OTHER = -1
    const val INK = -2
    const val POSITIVE = -3
    const val NEGATIVE = -4
    /** The same two, lighter: what's planned beside what happened (a category's plan). */
    const val PLANNED_POSITIVE = -5
    const val PLANNED_NEGATIVE = -6
    /** A category's spending with no subcategory: a grey of its own, as Other's can be beside it. */
    const val PLAIN = -7
    const val DIVERGING_POSITIVE = 0
    const val DIVERGING_NEGATIVE = 7
    /** A line over columns (net worth, net flow, the surplus): a series colour of its own, never the grid's ink. */
    const val LINE = 6
}

/**
 * The report-only bucket for spending without a category, as the engine names it: its category and
 * its group alike, a key of its own beside any group a person names; [ReportBudget.groupLabel] says
 * it in the interface's language.
 */
const val UNCATEGORIZED_BUCKET = "__uncategorized"

// ---------- Text ----------
// Month and day names follow the interface's language (Money.pattern); the words come from Words.

/** "2026-10" as "October 2026", or "Oct 2026" when short. */
fun reportMonthName(month: String, short: Boolean = false): String =
    runCatching { Money.monthYear(YearMonth.parse(month), short) }.getOrDefault(month)

/** "2026-10" (or a day in it) as "Oct", the month's name on its own. */
fun monthAbbrev(month: String): String = runCatching { Money.monthName(YearMonth.parse(month.take(7)), short = true) }.getOrDefault(month)

fun shiftMonth(month: String, delta: Long): String = runCatching { YearMonth.parse(month).plusMonths(delta).toString() }.getOrDefault(month)
fun firstDay(month: String) = "$month-01"
fun lastDay(month: String): String = runCatching { YearMonth.parse(month).atEndOfMonth().toString() }.getOrDefault("$month-28")

/** JavaScript's weekday numbering (0 is Sunday), which the desktop's calendar uses. */
fun jsWeekday(date: LocalDate): Int = date.dayOfWeek.value % 7
fun weekdayName(day: Int, short: Boolean = false): String = Money.weekday(DayOfWeek.of(if (day % 7 == 0) 7 else day % 7), short)

/** The first day of the week where the phone is set, in JavaScript's numbering. */
fun localeWeekStart(locale: Locale = Locale.getDefault()): Int = java.time.temporal.WeekFields.of(locale).firstDayOfWeek.value % 7

/** JavaScript's `toFixed`: half away from zero on the exact value, the sign kept for small negatives. */
fun fixed(value: Double, digits: Int): String {
    if (value.isNaN()) return "NaN"
    val text = BigDecimal(abs(value)).setScale(digits, RoundingMode.HALF_UP).toPlainString()
    return if (value < 0) "-$text" else text
}

/** A number as JavaScript prints it in a template string: 12 not 12.0. */
fun jsNumber(value: Double): String = when {
    value == floor(value) && abs(value) < 1e15 -> (value + 0.0).toLong().toString()
    else -> value.toString()
}

/** "12.5%" of a positive total, else a dash. */
fun share(n: Long, total: Long): String = if (total > 0) Money.ltr("${fixed(n.toDouble() / total * 100, 1)}%") else "—"
fun daysText(v: Long?): String = if (v == null) "—" else Words.count(R.plurals.report_days, v)
/** A percentage with its sign either way, as trends and changes show it. */
private fun signedPercent(value: Double, digits: Int): String = Money.ltr("${if (value >= 0) "+" else ""}${fixed(value, digits)}%")

/** Axis label for an amount in cents: 0, 950, 1.5K, 12K, 1.2M. */
fun compactMoney(cents: Double, decimal: String = Money.decimalMark(), extra: Int = 0): String {
    // Hidden amounts (AmountPrivacy): an axis says nothing either; the chart itself is concealed.
    if (AmountPrivacy.hidden) return AmountPrivacy.MASK
    val v = cents / 100 + 0.0
    val size = abs(v)
    fun part(n: Double, digits: Int) = fixed(n, digits).replace(Regex("\\.0+$"), "").replace(".", decimal)
    // K and M stay as they are in Arabic too: they are part of how the budget writes numbers.
    return Money.ltr(when {
        size >= 1e6 -> "${part(v / 1e6, (if (size >= 1e7) 0 else 1) + extra)}M"
        size >= 1e3 -> "${part(v / 1e3, (if (size >= 1e4) 0 else 1) + extra)}K"
        else -> part(v, extra)
    })
}

/**
 * [cents] as [compactMoney] writes it, with as many more decimals as it takes (up to two) to differ
 * from [was]: a target changed by 200.00 reads 21.8K beside 22K, not 22K twice.
 */
fun compactApart(cents: Long, was: Long): String {
    for (extra in 0..2) {
        val text = compactMoney(cents.toDouble(), extra = extra)
        if (text != compactMoney(was.toDouble(), extra = extra)) return text
    }
    return compactMoney(cents.toDouble())
}

// ---------- Scales ----------

/** Round tick values (in the data's units) covering [min, max], always including 0. */
fun niceTicks(min: Double, max: Double, count: Int = 5): List<Double> {
    val lo = min(0.0, min)
    val hi = max(0.0, max)
    if (lo == hi || lo.isNaN() || hi.isNaN()) return listOf(0.0, 1.0)
    val raw = (hi - lo) / count
    val power = 10.0.pow(floor(log10(raw)))
    val step = listOf(1.0, 2.0, 2.5, 5.0, 10.0).map { it * power }.firstOrNull { raw <= it } ?: (10 * power)
    val ticks = ArrayList<Double>()
    var v = floor(lo / step) * step
    while (v <= hi + step / 2 && ticks.size < 64) {
        ticks.add(if (abs(v) < 1e12) Math.round(v * 1e6) / 1e6 else v)
        v += step
    }
    if (ticks.last() < hi) ticks.add(ticks.last() + step)
    return ticks
}

/** Five steps of magnitude: each positive value gets 1 to 5 by its quintile among the others. */
class HeatScale internal constructor(private val cuts: LongArray?) {
    fun level(value: Long): Int = if (value <= 0 || cuts == null) 0 else 1 + cuts.count { value > it }
}

fun heatLevels(values: Collection<Long>): HeatScale {
    val sorted = values.filter { it > 0 }.sorted()
    if (sorted.isEmpty()) return HeatScale(null)
    fun at(q: Double) = sorted[min(sorted.size - 1, floor(q * sorted.size).toInt())]
    return HeatScale(longArrayOf(at(0.2), at(0.4), at(0.6), at(0.8)))
}

/** A tile placed by [squarify]. */
data class TileBox<T>(val item: T, val x: Double, val y: Double, val w: Double, val h: Double)

/** Squarified treemap: areas in proportion to values, rows kept as square as possible. Largest first. */
fun <T> squarify(items: List<T>, value: (T) -> Double, width: Double, height: Double): List<TileBox<T>> {
    val total = items.sumOf(value)
    if (total <= 0 || width <= 0 || height <= 0) return emptyList()
    val scale = width * height / total
    val out = ArrayList<TileBox<T>>(items.size)
    var rx = 0.0; var ry = 0.0; var rw = width; var rh = height
    fun area(item: T) = value(item) * scale
    fun worst(row: List<T>, side: Double): Double {
        val s = row.sumOf { area(it) }
        val most = row.maxOf { area(it) }
        val least = row.minOf { area(it) }
        return max(side * side * most / (s * s), s * s / (side * side * least))
    }
    fun place(row: List<T>) {
        val s = row.sumOf { area(it) }
        if (rw >= rh) {
            val w = s / rh
            var y = ry
            for (item in row) { val h = area(item) / w; out.add(TileBox(item, rx, y, w, h)); y += h }
            rx += w; rw -= w
        } else {
            val h = s / rw
            var x = rx
            for (item in row) { val w = area(item) / h; out.add(TileBox(item, x, ry, w, h)); x += w }
            ry += h; rh -= h
        }
    }
    var row = ArrayList<T>()
    for (item in items) {
        val side = min(rw, rh)
        if (row.isEmpty() || worst(row + item, side) <= worst(row, side)) row.add(item)
        else { place(row); row = arrayListOf(item) }
    }
    if (row.isNotEmpty()) place(row)
    return out
}

// ---------- The engine's report ----------

@Immutable
data class ReportMonth(
    val month: String, val income: Long, val spending: Long, val netIncome: Long, val assets: Long, val debt: Long, val netWorth: Long,
    val inflow: Long, val outflow: Long, val categories: Map<String, Long>, val incomeSources: Map<String, Long>, val accounts: Map<String, Long>,
    /** What markets did to net worth this month: the investment accounts' market changes added up. */
    val market: Long = 0,
    /** Money moved into investment accounts this month less what came back, left out of spending and income. */
    val invested: Long = 0,
    /** Spending by group, "Needs a category" under [UNCATEGORIZED_BUCKET]; categories without a group left out. */
    val groups: Map<String, Long> = emptyMap(),
    /** `inflow − outflow`, and the running totals of it and of the surplus from the range's first month. */
    val netFlow: Long = 0, val runningNetFlow: Long = 0, val runningNetIncome: Long = 0,
    /** The surplus as thousandths of a percent of income (25000 is 25%); null without income. */
    val surplusRate: Long? = null,
    /** Net worth's change from the month before (from the opening for the first), and the part markets didn't make. */
    val netWorthChange: Long = 0, val otherChange: Long = 0,
)

/** [average] is [amount] over [count], rounded half up. */
@Immutable
data class PayeeSpend(val name: String, val amount: Long, val count: Long, val category: String? = null, val average: Long = 0)

/** An account over the range: its balance just before it, at its end, the change, and its lowest and highest month ends. [idle]: closed and empty throughout. */
@Immutable data class AccountRange(val accountId: String, val start: Long, val end: Long, val change: Long, val low: Long, val high: Long, val idle: Boolean = false)

/**
 * The later half of the months against the earlier, as monthly averages; [change] in thousandths of a
 * percent, null when the earlier is nothing. [direction]: the engine's "up", "down" or "same" (more
 * spent lately, less, or the same).
 */
@Immutable data class SpendingTrend(val months: Int, val recent: Long, val earlier: Long, val change: Long?, val direction: String = "")

/** A row of the last month against the average before it: the difference (positive, more was spent) and the average. */
@Immutable data class MonthChange(val change: Long, val average: Long)

/** The month compared, how many months the average is over, and the rows that changed, by group and by category. */
@Immutable data class MonthChanges(val month: String, val months: Int, val groups: Map<String, MonthChange>, val categories: Map<String, MonthChange>)

/**
 * The calendar over the range's days through today: their count, spending a day, days with none, the biggest day, and each weekday's average, Sunday first.
 * [biggestDays] are the days the most was spent, most first, the first always the biggest day; [from] and [to] are the first and last day the calendar draws.
 */
@Immutable data class CalendarFigures(val days: Int = 0, val average: Long? = null, val noSpendDays: Int = 0, val biggestDay: String? = null, val biggestAmount: Long = 0,
                                      val weekdays: List<Long> = List(7) { 0L }, val biggestDays: List<Pair<String, Long>> = emptyList(),
                                      val from: String? = null, val to: String? = null)

/** Averages a month over the range's months, as the engine rounds them: by group, category and income source, and each group's a day. */
@Immutable data class ReportAverages(val groups: Map<String, Long> = emptyMap(), val categories: Map<String, Long> = emptyMap(),
                                     val incomeSources: Map<String, Long> = emptyMap(), val groupsPerDay: Map<String, Long> = emptyMap())

/**
 * The figures each report shows beside its totals, worked out once by the engine (reports/figures.rs)
 * so every app shows the same. Rates are thousandths of a percent; averages are rounded half up.
 */
@Immutable
data class ReportFigures(
    val groups: Map<String, Long> = emptyMap(),
    val netIncome: Long = 0, val surplusRate: Long? = null, val surplusMonths: Int = 0, val bestMonth: String? = null,
    val inflow: Long = 0, val outflow: Long = 0, val netFlow: Long = 0, val flowMonths: Int = 0,
    val openingNetWorth: Long = 0, val netWorthChange: Long = 0, val market: Long = 0,
    val accountsRange: List<AccountRange> = emptyList(), val biggestMover: String? = null,
    val incomeReceived: Long = 0, val incomeTakenOut: Long = 0, val biggestSource: String? = null, val incomeMonths: Int = 0,
    val spendingPerMonth: Long = 0, val spendingPerDay: Long? = null,
    /** How many months every average a month is over: the range's, from the budget's first transaction through this month. */
    val averageMonths: Int = 0,
    /** Income, the surplus, the net flow, money in and money out a month, over the same months as [spendingPerMonth]. */
    val incomePerMonth: Long = 0, val surplusPerMonth: Long = 0, val netFlowPerMonth: Long = 0, val inflowPerMonth: Long = 0, val outflowPerMonth: Long = 0,
    val averages: ReportAverages = ReportAverages(),
    /** The month the most was spent, and the least among those already over. */
    val highestMonth: String? = null, val lowestMonth: String? = null,
    /** Net worth's change as a share of the opening, and what markets made as a share of the change: thousandths of a percent, none where they say nothing. */
    val netWorthChangeRate: Long? = null, val marketShare: Long? = null,
    val categoriesWithSpending: Int = 0, val biggestCategory: String? = null, val groupsWithSpending: Int = 0, val biggestGroup: String? = null,
    val payeeSpending: Long = 0, val payeeRefunds: Long = 0, val topFivePayees: Long = 0, val averagePerTransaction: Long? = null,
    val trend: SpendingTrend? = null, val calendar: CalendarFigures = CalendarFigures(), val changes: MonthChanges? = null,
    val cashAgeChange: Long? = null, val cashAgeHighest: Long? = null, val cashAgeLowest: Long? = null,
    /** "nothing", "about", "spendingMore" or "spendingLess". */
    val incomeLead: String = "nothing",
    /** Each category that has subcategories, by its id: what they spent over the range. */
    val subcategories: Map<String, ReportSubcategories> = emptyMap(),
)

/**
 * A category's spending over the range by subcategory (figures.rs `Subcategories`): a row per child
 * with any, most first, then No subcategory. They add up to the category's spending. [other] is the
 * children past the seventh together, as the folds put groups; null when nothing is folded.
 */
@Immutable
data class ReportSubcategories(val rows: List<Row> = emptyList(), val averagePerDay: Long? = null, val other: FoldOther? = null) {
    /**
     * A child ([id]), or No subcategory (null). [slot] is its colour, 0 to 6, null when it's folded
     * into Other and for No subcategory; [months] are in the report's own order; [change] is the
     * last month against the average before it, null when nothing changed.
     */
    @Immutable
    data class Row(val id: String?, val name: String, val archived: Boolean, val slot: Int?, val amount: Long, val months: List<Long>, val average: Long = 0,
                   val change: MonthChange? = null) {
        /** Its key in the charts and lists, and which of the category's lines it opens ([SubcategoryChoice]). */
        val key: String get() = id ?: SubcategoryChoice.PLAIN
        val color: Int get() = if (id == null) ReportColors.PLAIN else slot ?: ReportColors.OTHER
    }
    /** The children with activity in the range (not No subcategory). */
    val children: List<Row> get() = rows.filter { it.id != null }
}

private fun parseSubcategories(json: JSONObject?): Map<String, ReportSubcategories> = json?.let { o ->
    o.keys().asSequence().associateWith { id ->
        val category = o.getJSONObject(id)
        ReportSubcategories(
            category.list("rows").map { row ->
                ReportSubcategories.Row(subcategoryId(row), subcategoryName(row), row.optBoolean("archived"), if (row.isNull("slot")) null else row.optInt("slot"),
                    row.optLong("amount"), row.longs("months"), row.optLong("average"), row.optJSONObject("change")?.let { MonthChange(it.optLong("change"), it.optLong("average")) })
            },
            category.long("averagePerDay"),
            category.optJSONObject("other")?.let { other ->
                FoldOther(other.optJSONArray("keys")?.let { k -> List(k.length()) { k.optString(it) } }.orEmpty().toSet(), other.optLong("amount"), other.longs("months"), other.optLong("average"))
            })
    }
}.orEmpty()

@Immutable
data class ReportData(
    val months: List<ReportMonth>,
    val categories: Map<String, Long>,
    val incomeSources: Map<String, Long>,
    /** Spending by payee, most first. */
    val payees: List<PayeeSpend>,
    val days: Map<String, Long>,
    val income: Long,
    val spending: Long,
    /** Distinct transactions with spending in the range (refunds included). */
    val transactionCount: Long,
    val ageOfMoney: Long?,
    /** Each account's balance just before the range starts. */
    val openingAccounts: Map<String, Long>,
    val ageOfMoneyByMonth: Map<String, Long?>,
    /** Money moved into investment accounts over the range less what came back, left out of spending and income. */
    val invested: Long = 0,
    /** What each investment account owed its broker just before the range starts. */
    val openingMargin: Map<String, Long> = emptyMap(),
    val figures: ReportFigures = ReportFigures(),
    /** The engine's top seven and "Other" (`folds`): spending groups and income sources. */
    val folds: ReportFolds = ReportFolds(),
)

/** One part of a fold: its colour slot (0–6), or null when it's folded into Other; its amount over the range and each month's. */
@Immutable data class FoldPart(val key: String, val slot: Int?, val amount: Long, val months: List<Long>, val average: Long = 0)

/** What a fold puts in Other: which parts, and their amounts added up as the engine adds them. */
@Immutable data class FoldOther(val keys: Set<String>, val amount: Long, val months: List<Long>, val average: Long = 0)

/** The engine's top seven and the rest folded into Other (reports `folds`), for a ring, its list and its columns. */
@Immutable data class Fold(val parts: List<FoldPart> = emptyList(), val other: FoldOther? = null) {
    private val slots: Map<String, Int?> = parts.associate { it.key to it.slot }
    /** A part's colour: its own slot, else Other's. */
    fun color(key: String): Int = slots[key] ?: ReportColors.OTHER
}

/** The engine's folds: spending groups (every colour by group) and income sources. */
@Immutable data class ReportFolds(val groups: Fold = Fold(), val incomeSources: Fold = Fold())

private fun parseFold(json: JSONObject?): Fold {
    if (json == null) return Fold()
    val parts = json.list("parts").map { p -> FoldPart(p.str("key"), if (p.isNull("slot") || !p.has("slot")) null else p.optInt("slot"), p.optLong("amount"), p.longs("months"), p.optLong("average")) }
    val other = json.optJSONObject("other")?.let { o ->
        FoldOther(o.optJSONArray("keys")?.let { a -> (0 until a.length()).mapTo(LinkedHashSet()) { a.optString(it) } }.orEmpty(), o.optLong("amount"), o.longs("months"), o.optLong("average"))
    }
    return Fold(parts, other)
}

/** The engine's folds in a report reply. */
fun parseFolds(json: JSONObject?): ReportFolds = ReportFolds(parseFold(json?.optJSONObject("groups")), parseFold(json?.optJSONObject("incomeSources")))

private fun JSONObject.str(key: String) = if (isNull(key)) "" else optString(key, "")
private fun JSONObject.list(key: String): List<JSONObject> = optJSONArray(key)?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } }.orEmpty()
private fun JSONObject.long(key: String): Long? = if (!has(key) || isNull(key)) null else optLong(key)
private fun JSONObject.text(key: String): String? = str(key).ifEmpty { null }
private fun JSONObject?.changes(): Map<String, MonthChange> = this?.let { o ->
    o.keys().asSequence().sorted().associateWith { k -> o.optJSONObject(k).let { MonthChange(it?.optLong("change") ?: 0, it?.optLong("average") ?: 0) } }
}.orEmpty()

/** A JSON object of amounts in key order, as the engine's BTreeMap writes it. */
private fun JSONObject?.amounts(): Map<String, Long> {
    if (this == null) return emptyMap()
    val out = TreeMap<String, Long>()
    val keys = keys()
    while (keys.hasNext()) { val key = keys.next(); out[key] = optLong(key) }
    return out
}

fun parseReport(json: JSONObject): ReportData {
    val months = json.list("months").map { m ->
        ReportMonth(m.str("month"), m.optLong("income"), m.optLong("spending"), m.optLong("netIncome"), m.optLong("assets"), m.optLong("debt"),
            m.optLong("netWorth"), m.optLong("inflow"), m.optLong("outflow"), m.optJSONObject("categories").amounts(),
            m.optJSONObject("incomeSources").amounts(), m.optJSONObject("accounts").amounts(), m.optLong("market"), m.optLong("invested"),
            m.optJSONObject("groups").amounts(), m.optLong("netFlow"), m.optLong("runningNetFlow"),
            m.optLong("runningNetIncome"), m.long("surplusRate"), m.optLong("netWorthChange"), m.optLong("otherChange"))
    }
    val payees = json.optJSONObject("payees")?.let { o ->
        val names = TreeMap<String, JSONObject>()
        val keys = o.keys()
        while (keys.hasNext()) { val key = keys.next(); o.optJSONObject(key)?.let { names[key] = it } }
        names.map { (name, p) -> PayeeSpend(name, p.optLong("amount"), p.optLong("count"), p.str("category").ifEmpty { null }, p.optLong("average")) }.sortedByDescending { it.amount }
    }.orEmpty()
    val ages = TreeMap<String, Long?>()
    json.optJSONObject("ageOfMoneyByMonth")?.let { o -> val keys = o.keys(); while (keys.hasNext()) { val k = keys.next(); ages[k] = if (o.isNull(k)) null else o.optLong(k) } }
    return ReportData(months, json.optJSONObject("categories").amounts(), json.optJSONObject("incomeSources").amounts(), payees,
        json.optJSONObject("days").amounts(), json.optLong("income"), json.optLong("spending"),
        json.optLong("transactionCount"),
        if (json.isNull("ageOfMoney")) null else json.optLong("ageOfMoney"),
        json.optJSONObject("openingAccounts").amounts(), ages, json.optLong("invested"), json.optJSONObject("openingMargin").amounts(), parseFigures(json),
        parseFolds(json.optJSONObject("folds")))
}

/** The engine's figures beside a report's totals (reports/figures.rs `Figures`, flattened into the report). */
internal fun parseFigures(json: JSONObject): ReportFigures {
    val calendar = json.optJSONObject("calendar") ?: JSONObject()
    val biggestDay = calendar.optJSONObject("biggestDay")
    val cashAge = json.optJSONObject("cashAge") ?: JSONObject()
    val averages = json.optJSONObject("averages") ?: JSONObject()
    return ReportFigures(
        groups = json.optJSONObject("groups").amounts(),
        netIncome = json.optLong("netIncome"), surplusRate = json.long("surplusRate"), surplusMonths = json.optInt("surplusMonths"), bestMonth = json.text("bestMonth"),
        inflow = json.optLong("inflow"), outflow = json.optLong("outflow"), netFlow = json.optLong("netFlow"), flowMonths = json.optInt("flowMonths"),
        openingNetWorth = json.optLong("openingNetWorth"), netWorthChange = json.optLong("netWorthChange"), market = json.optLong("market"),
        accountsRange = json.list("accountsRange").map { a ->
            AccountRange(a.str("accountId"), a.optLong("start"), a.optLong("end"), a.optLong("change"), a.optLong("low"), a.optLong("high"), a.optBoolean("idle"))
        },
        biggestMover = json.text("biggestMover"),
        incomeReceived = json.optLong("incomeReceived"), incomeTakenOut = json.optLong("incomeTakenOut"),
        // A source's key is its payee, and the payee may be blank: the engine's null is none.
        biggestSource = if (json.has("biggestSource") && !json.isNull("biggestSource")) json.optString("biggestSource") else null,
        incomeMonths = json.optInt("incomeMonths"),
        averageMonths = json.optInt("averageMonths"), spendingPerMonth = json.optLong("spendingPerMonth"), spendingPerDay = json.long("spendingPerDay"),
        incomePerMonth = json.optLong("incomePerMonth"), surplusPerMonth = json.optLong("surplusPerMonth"), netFlowPerMonth = json.optLong("netFlowPerMonth"),
        inflowPerMonth = json.optLong("inflowPerMonth"), outflowPerMonth = json.optLong("outflowPerMonth"),
        averages = ReportAverages(averages.optJSONObject("groups").amounts(), averages.optJSONObject("categories").amounts(),
            averages.optJSONObject("incomeSources").amounts(), averages.optJSONObject("groupsPerDay").amounts()),
        highestMonth = json.text("highestMonth"), lowestMonth = json.text("lowestMonth"),
        netWorthChangeRate = json.long("netWorthChangeRate"), marketShare = json.long("marketShare"),
        categoriesWithSpending = json.optInt("categoriesWithSpending"), biggestCategory = json.text("biggestCategory"),
        groupsWithSpending = json.optInt("groupsWithSpending"), biggestGroup = json.text("biggestGroup"),
        payeeSpending = json.optLong("payeeSpending"), payeeRefunds = json.optLong("payeeRefunds"), topFivePayees = json.optLong("topFivePayees"),
        averagePerTransaction = json.long("averagePerTransaction"),
        trend = json.optJSONObject("trend")?.let { SpendingTrend(it.optInt("months"), it.optLong("recent"), it.optLong("earlier"), it.long("change"), it.str("direction")) },
        calendar = CalendarFigures(calendar.optInt("days"), calendar.long("average"), calendar.optInt("noSpendDays"), biggestDay?.text("date"), biggestDay?.optLong("amount") ?: 0,
            calendar.optJSONArray("weekdays")?.let { w -> List(7) { w.optLong(it) } } ?: List(7) { 0L },
            calendar.list("biggestDays").map { it.str("date") to it.optLong("amount") }, calendar.text("from"), calendar.text("to")),
        changes = json.optJSONObject("changes")?.let { c ->
            MonthChanges(c.str("month"), c.optInt("months"), c.optJSONObject("groups").changes(), c.optJSONObject("categories").changes())
        },
        cashAgeChange = cashAge.long("change"), cashAgeHighest = cashAge.long("highest"), cashAgeLowest = cashAge.long("lowest"),
        incomeLead = json.str("incomeLead").ifEmpty { "nothing" },
        subcategories = parseSubcategories(json.optJSONObject("subcategories")),
    )
}

/**
 * The line under Spending's and Income's filter when money moved into or out of investment
 * accounts over the range: it counts as neither spending nor income, and this says how much was
 * left out. None for the other reports, or when nothing moved.
 */
fun investedNote(view: String, invested: Long, currency: String): String? {
    if (invested == 0L || reportOfView(view)?.id !in setOf("spending", "income")) return null
    return Words[if (invested > 0) R.string.report_invested_in else R.string.report_invested_out, Money.format(abs(invested), currency)]
}

// ---------- The budget, as reports read it ----------

/** Where an investment account goes whole when nothing says what it holds, with the holdings no source gave a kind for. */
private const val OTHER_INVESTMENTS = "Other investments"
/** The kinds of holding with a balance sheet section of their own, by the engine's names for them. */
private val KindSections = listOf("Stocks", "Funds", "Bonds", "Options", "Futures", "Currencies", "Crypto", "Commodities", "CFDs")

/** A balance sheet section's name in the interface's language, by the engine's key for it. */
fun sectionLabel(section: String): String = when (section) {
    "cash" -> Words[R.string.section_cash_bank]
    "brokerCash" -> Words[R.string.section_broker_cash]
    "accruedIncome" -> Words[R.string.section_accrued_income]
    in KindSections -> HoldingsPage.kindName(section)
    OTHER_INVESTMENTS -> Words[R.string.section_other_investments]
    "property" -> Words[R.string.section_property]
    "vehicles" -> Words[R.string.section_vehicles]
    "termDeposits" -> Words[R.string.account_type_term_deposit]
    "receivables" -> Words[R.string.section_receivables]
    "otherAssets" -> Words[R.string.section_other_assets]
    "creditCards" -> Words[R.string.section_credit_cards]
    "linesOfCredit" -> Words[R.string.section_lines_of_credit]
    "mortgages" -> Words[R.string.section_mortgages]
    "loans" -> Words[R.string.section_loans]
    "otherDebts" -> Words[R.string.section_other_debts]
    "inCredit" -> Words[R.string.section_in_credit]
    "overdrawn" -> Words[R.string.section_overdrawn]
    else -> section
}

@Immutable
data class ReportAccount(val id: String, val name: String, val archived: Boolean, val inNetWorth: Boolean)

@Immutable
data class ReportCategory(val id: String, val name: String, val group: String, val payment: Boolean)

/** Cards only format figures returned by the engine. Opening the overview never needs
 * account filters, group labels or the first transaction date of a detailed report. */
@Immutable
open class ReportMoney(val currency: String) {
    fun money(cents: Long): String = Money.format(cents, currency)
    fun money(cents: Double): String = Money.format(Math.round(cents), currency)
    fun signed(cents: Long) = Money.signed(cents, currency)
}

internal fun reportMoney(budget: JSONObject) = ReportMoney(budget.str("currency"))

/** The additional context for a detailed report, including the bounds for its date picker. */
@Immutable
class ReportBudget(
    currency: String,
    val accounts: List<ReportAccount>,
    /** The budget's own categories, in their saved order (no report-only bucket). */
    val categories: List<ReportCategory>,
    /** Group and name of every category, the "Needs a category" bucket included. */
    val groupOf: Map<String, String>,
    val nameOf: Map<String, String>,
    /** Groups that can hold spending, in budget order, "Needs a category" last. */
    val spendingGroups: List<String>,
    val earliestMonth: String,
    /** The accounts something fills with holdings. */
    val holdings: Set<String> = emptySet(),
    /** Each transfer schedule's two accounts (its own, the other), by schedule id: a scheduled transfer's name. */
    val scheduleTransfers: Map<String, Pair<String, String>> = emptyMap(),
) : ReportMoney(currency) {
    val accountsById: Map<String, ReportAccount> = accounts.associateBy { it.id }
    /** The spending-without-a-category group's name, in the language these reports were built in. */
    val needsCategory: String = Words[R.string.category_needed]
    /** A group as reports show it: the person's own name, or the spending that still needs a category. */
    fun groupLabel(group: String) = if (group == UNCATEGORIZED_BUCKET) needsCategory else group
    fun accountName(id: String?): String = accountsById[id]?.name.orEmpty()
    /** The currency over a money axis, unless amounts are shown without one. */
    val axisUnit: String? = Money.exact(0, currency).takeIf { text -> text.any { !it.isDigit() && it !in ".,' - " } }?.let { currency }
}

/** Groups in the budget's order, then in the order their first category appears. */
fun groupNames(categories: List<ReportCategory>, groupOrder: List<String>): List<String> {
    val rank = HashMap<String, Int>()
    groupOrder.forEachIndexed { i, g -> rank[g] = i }
    val names = LinkedHashSet<String>()
    categories.forEach { names.add(it.group) }
    return names.withIndex().sortedWith(compareBy({ rank[it.value] ?: Int.MAX_VALUE }, { it.index })).map { it.value }
}

fun parseReportBudget(budget: JSONObject, today: LocalDate): ReportBudget {
    val accounts = budget.list("accounts").map { a -> ReportAccount(a.str("id"), a.str("name"), a.optBoolean("archived"), a.optBoolean("netWorth", true)) }
    val categories = budget.list("categories").map { c -> ReportCategory(c.str("id"), c.str("name"), c.str("group"), c.str("paymentAccountId").isNotBlank()) }
    val order = budget.optJSONArray("groupOrder")?.let { a -> (0 until a.length()).map { a.optString(it) } }.orEmpty()
    val groupOf = LinkedHashMap<String, String>()
    val nameOf = LinkedHashMap<String, String>()
    categories.forEach { groupOf[it.id] = it.group; nameOf[it.id] = it.name }
    groupOf[UNCATEGORIZED_BUCKET] = UNCATEGORIZED_BUCKET
    nameOf[UNCATEGORIZED_BUCKET] = Words[R.string.category_needed]
    val spending = LinkedHashSet<String>()
    groupNames(categories, order).filter { g -> categories.any { it.group == g && !it.payment } }.forEach { spending.add(it) }
    spending.add(UNCATEGORIZED_BUCKET)
    var earliest = today.toString()
    budget.optJSONArray("transactions")?.let { a ->
        for (i in 0 until a.length()) { val date = a.optJSONObject(i)?.str("date").orEmpty(); if (date.isNotEmpty() && date < earliest) earliest = date }
    }
    val transfers = budget.list("schedules").mapNotNull { s ->
        val t = s.optJSONObject("transaction") ?: return@mapNotNull null
        t.str("transferAccountId").takeIf { it.isNotBlank() }?.let { s.str("id") to (t.str("accountId") to it) }
    }.toMap()
    return ReportBudget(budget.str("currency"), accounts, categories, groupOf, nameOf, spending.toList(), earliest.take(7), holdingAccountIds(budget) + budget.list("accounts").filter { it.str("accountType") == "termDeposit" }.map { it.str("id") }, transfers)
}


/** The budget's accounts that something fills with holdings (its `investments` entries). */
fun holdingAccountIds(budget: JSONObject): Set<String> {
    val filled = budget.list("investments").mapTo(HashSet()) { it.str("accountId") }
    return budget.list("accounts").map { it.str("id") }.filterTo(LinkedHashSet()) { it.isNotEmpty() && it in filled }
}

// ---------- The reports ----------

/**
 * One of the reports, over the views it switches between: the reports there were before, by
 * their ids, the one it opens on first. A report with one view has no switch.
 */
@Immutable data class ReportPlace(val id: String, val views: List<String>)

/** The report about the accounts with holdings: there only once an account has some. */
const val INVESTMENTS_REPORT = "investments"

val ReportPlaces = listOf(
    ReportPlace("spending", listOf("categories", "payees", "trends", "calendar")),
    ReportPlace("income", listOf("incomeExpense", "income", "cashflow")),
    ReportPlace("networth", listOf("networth", "balances")),
    ReportPlace("balance", listOf("balance")),
    ReportPlace(INVESTMENTS_REPORT, listOf("performance", "allocation", "investIncome")),
    ReportPlace(SAVINGS_REPORT, listOf(SAVINGS_REPORT, LIQUIDITY_VIEW)),
    ReportPlace("forecast", listOf("forecast", "age")),
)

/** The report a view belongs to. */
fun reportOfView(view: String): ReportPlace? = ReportPlaces.firstOrNull { view in it.views }

/**
 * Where an id opens, as a report and its view. A view's id is one of the reports there were, as a
 * place saved before or a link still names it: it opens its report at that view ("income" was the
 * income sources, and still means them). A report's own id opens it at its first view.
 */
fun reportPlace(id: String): Pair<String, String>? =
    reportOfView(id)?.let { it.id to id } ?: ReportPlaces.firstOrNull { it.id == id }?.let { it.id to it.views.first() }

/** The view each report was last on ("spending=payees|income=cashflow"), with [view] as its report's. */
fun rememberView(saved: String, view: String): String {
    val report = reportOfView(view) ?: return saved
    return (lastViews(saved) + (report.id to view)).entries.joinToString("|") { "${it.key}=${it.value}" }
}
private fun lastViews(saved: String): Map<String, String> =
    saved.split('|').mapNotNull { part -> part.split('=').takeIf { it.size == 2 }?.let { it[0] to it[1] } }.toMap()

/** The view a report opens on: the one it was last on, else its first. */
fun viewToOpen(report: String, saved: String): String? {
    val place = ReportPlaces.firstOrNull { it.id == report } ?: return null
    return lastViews(saved)[report]?.takeIf { it in place.views } ?: place.views.first()
}

private val CategoryViews = setOf("categories", "payees", "trends", "calendar", "incomeExpense", "cashflow")
/** Whether a view splits spending by category, so the Categories filter applies to it. */
fun categoriesApply(view: String): Boolean = view in CategoryViews
/** Whether a view covers a range of months: the forecast and liquidity look ahead from today, and the allocation is today's holdings. */
fun rangeApplies(view: String): Boolean = view != "forecast" && view != "allocation" && view != LIQUIDITY_VIEW

/**
 * The filter's one line, saying what is in force: the range (for a view that has one), the
 * accounts, and the categories only where they are narrowed ("Last 12 months · All accounts · 3 categories").
 */
fun filterLine(range: String?, accounts: String, categories: String?): String = Money.joined(listOfNotNull(range, accounts, categories))

/** The rows a list shows before the rest fold away behind "Show all". */
const val FOLD_ROWS = 6
/** The fewest rows a fold hides: "Show all 7" over one hidden row is more to read than the row. */
const val FOLD_HIDES = 3
/** Whether a list is long enough to fold: nine rows or more, so the fold hides at least three. */
fun folds(count: Int): Boolean = count >= FOLD_ROWS + FOLD_HIDES
/** A list's rows as shown: the first six of a long one until it is opened out. */
fun <T> foldRows(rows: List<T>, open: Boolean): List<T> = if (open || !folds(rows.size)) rows else rows.take(FOLD_ROWS)

// ---------- Ranges and filters ----------

/**
 * How a report's range was chosen: a period stepped through with the arrows (one month, a calendar
 * quarter or year, a run of months ending this month), all dates or a custom range. The register's
 * date presets are the engine's (`date_presets`, [DatePresets]).
 */
enum class RangePreset { Last3, Last6, Last12, All, Custom, Month, Quarter, Year }

/** Inclusive months ("YYYY-MM"); an empty end means unbounded. */
@Immutable
data class MonthRange(val preset: RangePreset, val from: String, val to: String)

/** All dates: from the first month with anything in it ([earliest], a day or a month) to this month. */
fun allDates(today: YearMonth, earliest: String): MonthRange = MonthRange(RangePreset.All, earliest.take(7), today.toString())

/**
 * A custom range's To once [from] is picked (Request 65): moved up to [from] when it was before it,
 * so the fields never show From after To. The To field's sheet starts at From ([customToLimits]).
 */
fun customTo(from: String, to: String): String = if (from.isNotEmpty() && to.isNotEmpty() && to < from) from else to

/** What a custom range's To field offers: From's month or later. */
fun customToLimits(from: String): MonthLimits = MonthLimits(earliest = MonthLimits.parse(from))

/** A custom range, its ends swapped when they come the wrong way round. */
fun customRange(from: String, to: String): MonthRange =
    if (from.isNotEmpty() && to.isNotEmpty() && from > to) MonthRange(RangePreset.Custom, to, from) else MonthRange(RangePreset.Custom, from, to)

/**
 * The last twelve months when the budget shows this month, else the twelve ending at the budget's
 * month. With [single], the budget's month alone: the views that answer "where did this month go"
 * open on it.
 */
fun defaultRange(month: String, today: YearMonth, single: Boolean = false): MonthRange = when {
    single -> period(PeriodKind.Month, month, today.toString())
    month == today.toString() -> period(PeriodKind.Months(12), month, month)
    else -> MonthRange(RangePreset.Custom, shiftMonth(month, -11), month)
}

// ---------- Periods ----------

/**
 * What a range is, for stepping it and naming it: one month, a calendar quarter or year, some
 * other run of months (which slides a month at a time), or everything.
 */
sealed interface PeriodKind {
    data object Month : PeriodKind
    data object Quarter : PeriodKind
    data object Year : PeriodKind
    data class Months(val count: Int) : PeriodKind
    data object All : PeriodKind
}

/** A month as a count of months, so months add and compare as numbers. */
fun monthIndex(month: String): Int = (month.take(4).toIntOrNull() ?: 2026) * 12 + (month.drop(5).take(2).toIntOrNull() ?: 1) - 1
fun monthAt(index: Int): String = "%04d-%02d".format(java.util.Locale.ROOT, index / 12, index % 12 + 1)

/** What a range is: as it was chosen, or for a custom one, a single month or a run of months. */
fun periodKind(range: MonthRange): PeriodKind {
    if (range.from.isEmpty() || range.to.isEmpty()) return PeriodKind.All
    val count = monthIndex(range.to) - monthIndex(range.from) + 1
    return when (range.preset) {
        RangePreset.All -> PeriodKind.All
        RangePreset.Month -> PeriodKind.Month
        RangePreset.Quarter -> PeriodKind.Quarter
        RangePreset.Year -> PeriodKind.Year
        RangePreset.Last3, RangePreset.Last6, RangePreset.Last12, RangePreset.Custom -> if (count == 1) PeriodKind.Month else PeriodKind.Months(max(1, count))
    }
}

/**
 * The period of a kind that holds a month: the month, its calendar quarter or its calendar year,
 * or the run of months ending with it. A quarter or year still under way ends at this month, so
 * its averages count only months that have begun.
 */
fun period(kind: PeriodKind, month: String, today: String): MonthRange {
    val at = monthIndex(month)
    val now = monthIndex(today)
    fun calendar(preset: RangePreset, length: Int): MonthRange {
        val start = at - at % length
        val end = start + length - 1
        return MonthRange(preset, monthAt(start), monthAt(if (start <= now) min(end, now) else end))
    }
    return when (kind) {
        PeriodKind.Month -> MonthRange(RangePreset.Month, month, month)
        PeriodKind.Quarter -> calendar(RangePreset.Quarter, 3)
        PeriodKind.Year -> calendar(RangePreset.Year, 12)
        is PeriodKind.Months -> {
            val preset = if (at != now) RangePreset.Custom else when (kind.count) { 12 -> RangePreset.Last12; 6 -> RangePreset.Last6; 3 -> RangePreset.Last3; else -> RangePreset.Custom }
            MonthRange(preset, monthAt(at - max(1, kind.count) + 1), month)
        }
        PeriodKind.All -> MonthRange(RangePreset.All, "", today)
    }
}

/**
 * The period before or after ([delta] of -1 or 1): the next month, quarter or year, or a run of
 * months moved by one. Null where there is none: past this month, before the first month with
 * anything in it, or for all dates.
 */
fun stepPeriod(range: MonthRange, delta: Int, today: String, earliest: String): MonthRange? {
    val from = monthIndex(range.from)
    val kind = periodKind(range)
    val next = when (kind) {
        PeriodKind.All -> return null
        PeriodKind.Month -> period(PeriodKind.Month, monthAt(from + delta), today)
        PeriodKind.Quarter -> period(PeriodKind.Quarter, monthAt(from - from % 3 + 3 * delta), today)
        PeriodKind.Year -> period(PeriodKind.Year, monthAt(from - from % 12 + 12 * delta), today)
        is PeriodKind.Months -> period(kind, monthAt(monthIndex(range.to) + delta), today)
    }
    // A calendar period under way is cut at this month; a run of months may not reach past it.
    if (delta > 0 && (next.from > today || (kind != PeriodKind.Quarter && kind != PeriodKind.Year && next.to > today))) return null
    if (delta < 0 && earliest.isNotEmpty() && next.to < earliest.take(7)) return null
    return next
}

/** The month a new period is built around: the end of the one in force, never past this month. */
fun periodAnchor(range: MonthRange, today: String): String = if (range.to.isEmpty() || range.to > today) today else range.to

/**
 * Where a month chosen by the period's name goes: the quarter or year that holds it while the
 * report is by quarters or years, as many months ending with it for a run of months (never past
 * this month), and otherwise the month alone.
 */
fun periodAt(range: MonthRange, month: String, today: String): MonthRange = when (val kind = periodKind(range)) {
    PeriodKind.Quarter, PeriodKind.Year -> period(kind, month, today)
    is PeriodKind.Months -> period(kind, if (month > today) today else month, today)
    else -> period(PeriodKind.Month, month, today)
}

/** A period by name: "October 2026", "Q4 2026", "2026", "Dec 2025 – Nov 2026" or "All dates". */
fun periodLabel(range: MonthRange): String = when (periodKind(range)) {
    PeriodKind.All -> Words[R.string.range_all_dates]
    PeriodKind.Month -> reportMonthName(range.from)
    PeriodKind.Quarter -> Words[R.string.period_quarter_of, ((monthIndex(range.from) % 12) / 3 + 1).toString(), range.from.take(4)]
    PeriodKind.Year -> range.from.take(4)
    is PeriodKind.Months -> Words[R.string.date_range, reportMonthName(range.from, short = true), reportMonthName(range.to, short = true)]
}

/** The views with the strip of months over them: the ones that say where a period's spending went. */
fun showsStrip(view: String): Boolean = view == "categories" || view == "payees" || view == "calendar"

/**
 * The twelve months the strip shows for a report's months. They are pages of twelve counted back
 * from this month, so stepping through the months of one page leaves the strip where it is and only
 * crossing into the page before turns it. A period across two pages ends the strip with it, and one
 * longer than twelve months shows its last twelve.
 */
fun stripWindow(from: String, to: String, today: String): Pair<String, String> {
    val now = monthIndex(today)
    val start = monthIndex(from)
    val last = min(monthIndex(to), now)
    if (last - start + 1 > 12) return monthAt(last - 11) to monthAt(last)
    val end = now - 12 * ((now - last) / 12)
    return if (start >= end - 11) monthAt(end - 11) to monthAt(end) else monthAt(last - 11) to monthAt(last)
}

/**
 * Twelve months of spending as small columns over a report, the months it covers marked: a tap on
 * a column goes to that month.
 */
@Immutable
data class StripModel(
    /** The months, oldest first, as "YYYY-MM". */
    val months: List<String>, val labels: List<String>, val values: List<Long>,
    /** Each column read out: "October 2026, 5,532.07". */
    val texts: List<String>,
    /** The columns the report covers; null when it covers none of them. */
    val selected: IntRange?,
    /** Every column is named, or every second one counted back from the last, where the names are long. */
    val labelStep: Int = 1,
    /** How a single month compares with the one before it. */
    val note: String? = null,
) {
    /** Whether a column is named, at [step] columns to a name: more than [labelStep] where large text leaves less room, and then counted from the month shown. */
    fun labelled(index: Int, step: Int = labelStep): Boolean =
        ((if (step > labelStep) selected?.last ?: months.lastIndex else months.lastIndex) - index) % max(1, step) == 0
}

/**
 * The strip over a report: each month's spending (or, while a [group] or [category] is open, its
 * own), the report's own months marked, and for a single month how it compares with the one before.
 */
fun stripModel(months: List<ReportMonth>, ctx: ReportBudget, from: String, to: String, today: String, group: String? = null, category: String? = null): StripModel {
    val keys = months.map { it.month }
    val values = months.map { if (category != null) it.categories[category] ?: 0L else if (group != null) it.groups[group] ?: 0L else it.spending }
    val labels = keys.map(::monthAbbrev)
    val inside = keys.indices.filter { keys[it] in from..to }
    val at = keys.indexOf(from)
    val note = if (from == to && at > 0 && (values[at] != 0L || values[at - 1] != 0L)) {
        val change = values[at] - values[at - 1]
        val amount = ctx.money(abs(change))
        val before = reportMonthName(keys[at - 1])
        val partial = from == today
        when {
            change == 0L -> Words[R.string.period_same_as, before]
            change > 0 -> Words[if (partial) R.string.period_more_than_so_far else R.string.period_more_than, amount, before]
            else -> Words[if (partial) R.string.period_less_than_so_far else R.string.period_less_than, amount, before]
        }
    } else null
    return StripModel(keys, labels, values, keys.indices.map { "${reportMonthName(keys[it])}, ${ctx.money(values[it])}" },
        if (inside.isEmpty()) null else inside.first()..inside.last(), if ((labels.maxOfOrNull { it.length } ?: 0) <= 3) 1 else 2, note)
}

@Immutable data class FilterItem(val id: String, val label: String)
@Immutable data class FilterGroup(val name: String, val items: List<FilterItem>)

/** An empty selection means all; a selection of only unknown ids (the empty id) means none. */
fun filterIsOn(selected: Set<String>, id: String) = selected.isEmpty() || id in selected

fun filterSummary(groups: List<FilterGroup>, selected: Set<String>, allLabel: String, noun: String): String =
    filterSummary(groups, selected, allLabel) { "$it $noun" }

/** All, none, the one chosen, or how many ([count] words the number). */
fun filterSummary(groups: List<FilterGroup>, selected: Set<String>, allLabel: String, count: (Int) -> String): String {
    if (selected.isEmpty()) return allLabel
    val chosen = groups.flatMap { it.items }.filter { it.id in selected }
    return when (chosen.size) { 0 -> Words[R.string.filter_none]; 1 -> chosen[0].label; else -> count(chosen.size) }
}

fun filterToggle(groups: List<FilterGroup>, selected: Set<String>, ids: List<String>, on: Boolean): Set<String> {
    val all = groups.flatMap { it.items }.map { it.id }
    val next = LinkedHashSet(if (selected.isNotEmpty()) all.filter { it in selected } else all)
    ids.forEach { if (on) next.add(it) else next.remove(it) }
    return when { next.size == all.size -> emptySet(); next.isEmpty() -> setOf(""); else -> next }
}

/**
 * The accounts filter: budget, tracking and closed accounts, as the engine groups them ([groupOf]:
 * `accountView`'s `reportGroup`; only budget accounts for the forecast, only accounts with holdings
 * for the investment reports). None until the engine's view is read.
 */
fun accountFilterGroups(ctx: ReportBudget, groupOf: (String) -> String?, budgetOnly: Boolean, holdingsOnly: Boolean = false): List<FilterGroup> {
    val accounts = if (holdingsOnly) ctx.accounts.filter { it.id in ctx.holdings } else ctx.accounts
    return listOf("budget" to R.string.report_accounts_budget, "tracking" to R.string.report_accounts_tracking, "closed" to R.string.report_accounts_closed)
        .filter { !budgetOnly || it.first == "budget" }
        .map { (group, name) -> FilterGroup(Words[name], accounts.filter { groupOf(it.id) == group }.map { FilterItem(it.id, it.name) }) }
        .filter { it.items.isNotEmpty() }
}

/** The categories filter: categories that can hold spending, by group, "Needs a category" last. */
fun categoryFilterGroups(ctx: ReportBudget): List<FilterGroup> = ctx.spendingGroups.map { g ->
    val items = ctx.categories.filter { it.group == g && !it.payment }.map { FilterItem(it.id, it.name) }
    FilterGroup(ctx.groupLabel(g), if (g == UNCATEGORIZED_BUCKET) items + FilterItem(UNCATEGORIZED_BUCKET, ctx.needsCategory) else items)
}

// ---------- Chart models ----------

enum class Tone { None, Positive, Negative }

@Immutable data class Tile(val label: String, val value: String, val note: String? = null, val tone: Tone = Tone.None)
/** An x-axis label: "Oct", or "Oct 26" when the year changes; [year] is 0 for labels that aren't months. */
@Immutable data class XTick(val short: String, val long: String, val year: Int)
/** One line of a chart's readout, the phone's stand-in for the desktop's hover tooltip. */
@Immutable data class Readout(val label: String, val value: String, val color: Int?, val line: Boolean = false, val dashed: Boolean = false)
@Immutable data class LegendItem(val label: String, val color: Int, val line: Boolean = false, val dashed: Boolean = false)
@Immutable data class ColumnSeries(val key: String, val label: String, val color: Int, val values: List<Double>)
@Immutable data class LineOverlay(val label: String, val color: Int, val values: List<Double?>)

@Immutable
data class ColumnModel(
    val label: String, val keys: List<String>, val series: List<ColumnSeries>, val grouped: Boolean, val line: LineOverlay?,
    val average: Double?, val averageText: String?, val ticks: List<Double>, val tickLabels: List<String>, val unit: String?,
    val xTicks: List<XTick?>, val titles: List<String>, val readouts: List<List<Readout>>,
    /** The month still under way (drawn lighter, never opened on), or -1. */
    val partial: Int = -1,
    /** How the axis writes a value, to relabel it when series are hidden. */
    val axis: ((Double) -> String)? = null,
    /** The column to open on where the latest says nothing: a week opens on its busiest day. */
    val opensOn: Int? = null,
) {
    /** Nothing to draw: every column is zero. */
    val empty: Boolean get() = series.all { s -> s.values.all { it == 0.0 } }
    /** The column a chart opens on: the latest, unless it's the month still under way. */
    val opening: Int get() = opensOn ?: if (partial == keys.lastIndex && keys.size > 1) keys.lastIndex - 1 else keys.lastIndex
}

@Immutable data class LineSeries(val key: String, val label: String, val color: Int, val values: List<Double?>, val dashed: Boolean = false)

@Immutable
data class LinesModel(
    val label: String, val keys: List<String>, val series: List<LineSeries>, val wash: Boolean, val ticks: List<Double>, val tickLabels: List<String>,
    val unit: String?, val xTicks: List<XTick?>, val titles: List<String>, val readouts: List<List<Readout>>, val endLabels: List<String?>,
    /** The month still under way (its stretch of line dashed), or -1. */
    val partial: Int = -1,
    val axis: ((Double) -> String)? = null,
    /** What changed from one day to a later one, as two fingers on the chart compare them; none where a chart doesn't. */
    val span: ((Int, Int) -> List<Readout>)? = null,
) {
    val opening: Int get() = if (partial == keys.lastIndex && keys.size > 1) keys.lastIndex - 1 else keys.lastIndex

    /** The figure to write at each line's end. Lines that end at the same point with the same figure share the first one's. */
    val endFigures: List<String?> get() {
        val lasts = series.map { line -> line.values.indexOfLast { it != null } }
        return series.indices.map { k ->
            endLabels.getOrNull(k)?.takeIf { text -> (0 until k).none { lasts[it] == lasts[k] && endLabels.getOrNull(it) == text } }
        }
    }
}

fun monthXTick(month: String): XTick? = runCatching { val m = YearMonth.parse(month); XTick(Money.monthName(m, short = true), Money.monthYear(m, short = true), m.year) }.getOrNull()
fun monthTitle(month: String): String = reportMonthName(month)
/** A title for the month still under way: "November 2026 so far". */
fun soFar(title: String): String = Words[R.string.report_month_so_far, title]
/** Which of [keys] is this month, still under way, or -1. */
fun partialIndex(keys: List<String>, current: String?): Int = if (current == null) -1 else keys.indexOf(current)
fun plainTick(text: String) = XTick(text, text, 0)

fun columnModel(
    label: String, keys: List<String>, series: List<ColumnSeries>, format: (Double) -> String, axis: (Double) -> String, unit: String?,
    grouped: Boolean = false, line: LineOverlay? = null, average: Pair<String, Double>? = null,
    xTick: (String, Int) -> XTick? = { k, _ -> monthXTick(k) }, title: (String) -> String = ::monthTitle,
    current: String? = YearMonth.now().toString(), opensOn: Int? = null,
): ColumnModel {
    fun at(s: ColumnSeries, i: Int) = s.values.getOrElse(i) { 0.0 }
    val ticks = columnTicks(keys.size, series, grouped, line, average?.second)
    val partial = partialIndex(keys, current)
    val readouts = keys.indices.map { i ->
        buildList {
            val drawn = series.filter { at(it, i) != 0.0 }
            drawn.forEach { add(Readout(it.label, format(at(it, i)), it.color)) }
            val total = series.sumOf { at(it, i) }
            val overlay = line?.values?.getOrNull(i)
            // A line that is the stack's total (net worth) is its total already, and so is a part on its own.
            if (drawn.size != 1 && series.size > 1 && !grouped && (overlay == null || kotlin.math.abs(overlay - total) >= 0.005)) add(Readout(Words[R.string.report_total], format(total), null))
            overlay?.let { add(Readout(line.label, format(it), line.color, line = true)) }
        }
    }
    return ColumnModel(label, keys, series, grouped, line, average?.second, average?.let { Words[R.string.report_average_line, it.first, format(it.second)] }, ticks,
        axisLabels(ticks, axis), unit, keys.mapIndexed { i, k -> xTick(k, i) }, keys.mapIndexed { i, k -> if (i == partial) soFar(title(k)) else title(k) }, readouts,
        partial, axis, opensOn)
}

/** An axis's words, without a second "0" above the line where there's nothing to draw. */
private fun axisLabels(ticks: List<Double>, axis: (Double) -> String): List<String> {
    val zero = axis(0.0)
    return ticks.map { if (it != 0.0 && zero != AmountPrivacy.MASK && axis(it) == zero) "" else axis(it) }
}

/** A column chart's scale: its stacks (or tallest bars, grouped) and line, with zero. */
private fun columnTicks(count: Int, series: List<ColumnSeries>, grouped: Boolean, line: LineOverlay?, average: Double?): List<Double> {
    fun at(s: ColumnSeries, i: Int) = s.values.getOrElse(i) { 0.0 }
    val ups = (0 until count).map { i -> if (grouped) max(0.0, series.maxOfOrNull { at(it, i) } ?: 0.0) else series.sumOf { max(0.0, at(it, i)) } }
    val downs = (0 until count).map { i -> if (grouped) min(0.0, series.minOfOrNull { at(it, i) } ?: 0.0) else series.sumOf { min(0.0, at(it, i)) } }
    val lineValues = line?.values?.filterNotNull().orEmpty()
    return niceTicks(minOf(0.0, downs.minOrNull() ?: 0.0, lineValues.minOrNull() ?: 0.0),
        maxOf(0.0, ups.maxOrNull() ?: 0.0, lineValues.maxOrNull() ?: 0.0, average ?: 0.0))
}

/**
 * The chart with the series named in [hidden] taken out (by their legend label), rescaled to what's
 * left. The total and the average are about every series, so they go too. Hiding everything hides nothing.
 */
fun ColumnModel.without(hidden: Set<String>): ColumnModel {
    if (hidden.isEmpty()) return this
    val kept = series.filter { it.label !in hidden }
    val overlay = line?.takeIf { it.label !in hidden }
    if (kept.isEmpty() && overlay == null) return this
    val ticks = columnTicks(keys.size, kept, grouped, overlay, null)
    return copy(series = kept, line = overlay, average = null, averageText = null,
        ticks = if (axis != null) ticks else this.ticks, tickLabels = axis?.let { ticks.map(it) } ?: tickLabels,
        readouts = readouts.map { row -> row.filter { it.label !in hidden && it.color != null } })
}

fun LinesModel.without(hidden: Set<String>): LinesModel {
    if (hidden.isEmpty()) return this
    val kept = series.indices.filter { series[it].label !in hidden }
    if (kept.isEmpty()) return this
    val known = kept.flatMap { series[it].values.filterNotNull() }
    val ticks = niceTicks(minOf(0.0, known.minOrNull() ?: 0.0), maxOf(1.0, known.maxOrNull() ?: 1.0))
    return copy(series = kept.map { series[it] }, ticks = if (axis != null) ticks else this.ticks, tickLabels = axis?.let { ticks.map(it) } ?: tickLabels,
        readouts = readouts.map { row -> row.filter { it.label !in hidden } }, endLabels = kept.map { endLabels.getOrNull(it) })
}

fun linesModel(
    label: String, keys: List<String>, series: List<LineSeries>, format: (Double) -> String, axis: (Double) -> String, unit: String?,
    xTick: (String, Int) -> XTick? = { k, _ -> monthXTick(k) }, title: (String) -> String = ::monthTitle, wash: Boolean = series.size == 1,
    current: String? = YearMonth.now().toString(),
): LinesModel {
    val partial = partialIndex(keys, current)
    val known = series.flatMap { s -> s.values.filterNotNull() }
    val ticks = niceTicks(minOf(0.0, known.minOrNull() ?: 0.0), maxOf(1.0, known.maxOrNull() ?: 1.0))
    val readouts = keys.indices.map { i ->
        series.mapNotNull { s -> s.values.getOrNull(i)?.let { Readout(s.label, format(it), s.color, line = true, dashed = s.dashed) } }
    }
    val ends = series.map { s -> if (series.size <= 4) s.values.lastOrNull { it != null }?.let(format) else null }
    return LinesModel(label, keys, series, wash, ticks, axisLabels(ticks, axis), unit, keys.mapIndexed { i, k -> xTick(k, i) },
        keys.mapIndexed { i, k -> if (i == partial) soFar(title(k)) else title(k) }, readouts, ends, partial, axis)
}

@Immutable data class MiniSeries(val label: String, val color: Int, val values: List<Long>)

@Immutable
data class MiniBarsModel(
    val labels: List<String>, val series: List<MiniSeries>,
    /** Each month's title, and each series' figure that month written out (a card's headline follows a finger with it). */
    val titles: List<String> = emptyList(), val texts: List<List<String>> = emptyList(),
    /** Each series' figure in short, for the labels on the highest and latest columns. */
    val short: List<List<String>> = emptyList(), val partial: Int = -1,
) {
    val top: Long = max(0L, series.flatMap { it.values }.maxOrNull() ?: 0L)
    val bottom: Long = min(0L, series.flatMap { it.values }.minOrNull() ?: 0L)
}

/** A slice of a ring; [tint] mixes its colour toward white or black (a category is a tint of its group's colour, [categoryTint]). */
@Immutable data class SliceModel(val key: String, val label: String, val value: Long, val color: Int, val valueText: String = "", val share: String = "", val tint: Float = 0f)
/** A ranked bar: its name, figure and share; [note] is a line under the name (a currency's own amount, or a category's group); [tint] as a slice's. */
@Immutable
data class BarRowModel(val key: String, val label: String, val valueText: String, val detail: String?, val color: Int?, val fraction: Float, val drill: Boolean = false,
                       val note: String? = null, val tint: Float = 0f)
@Immutable data class DivRowModel(val key: String, val label: String, val valueText: String, val detail: String, val fraction: Float, val color: Int)
@Immutable data class TreemapItem(
    val key: String, val label: String, val value: Long, val valueText: String, val detail: String, val more: String, val level: Int,
    /** The colour of the group most of it went to, as the donut and the month chart colour it. */
    val color: Int = ReportColors.OTHER,
)

/**
 * What a report figure's transactions are: a category, payee, day or income source over a range. A
 * category's open on [choice] of its lines ([SubcategoryChoice]); its sheet can choose others.
 */
@Immutable data class DrillTarget(val title: String, val dimension: String, val key: String, val from: String? = null, val to: String? = null,
                                  val choice: String = SubcategoryChoice.ALL)

/** How a row of a report's list reads; a Note is a sentence of small print between the rows, More the "Show all" of the rows folded above it. */
enum class RowStyle { Plain, Section, Group, Child, Total, Net, Muted, Note, More }

/** A row of a report's list: a month, an account, a source. */
@Immutable
data class FigureRow(
    val key: String, val title: String, val value: String = "", val subtitle: String? = null, val tone: Tone = Tone.None,
    val style: RowStyle = RowStyle.Plain, val drill: DrillTarget? = null, val expand: String? = null,
    /** The fold the row is hidden behind until it's opened out; a More row's [expand] names the fold it opens. */
    val fold: String? = null, val security: String? = null, val positionAccount: String? = null,
    /** What the row's list is put in order by ([orderedRows]): its balance, and how much that changed; none for a row that keeps its place. */
    val amount: Long? = null, val change: Long? = null,
)

/** The orders a report's list can be put in: as the report lists it, by value or change (largest first), or by name. */
object RowOrder {
    const val LISTED = "listed"
    const val VALUE = "value"
    const val CHANGE = "change"
    const val GAIN = "gain"
    const val RATE = "rate"
    const val NAME = "name"
}

/**
 * A report's rows in [order]. Rows that stand alone (headings, totals, notes, the start of a month)
 * stay where they are, and each run of rows between them is put in order: a group (an asset class,
 * an account) takes its own rows with it, and they're put in the same order under it, its "Show all"
 * still last, its first six showing and the rest folded again. By value or change the largest comes
 * first; a row without the figure goes after those with it, in its listed place; by name, as the
 * language sorts them.
 */
fun orderedRows(rows: List<FigureRow>, order: String, names: Comparator<String> = nameOrder()): List<FigureRow> {
    if (order == RowOrder.LISTED || order !in setOf(RowOrder.VALUE, RowOrder.CHANGE, RowOrder.NAME)) return rows
    val by: Comparator<FigureRow> = when (order) {
        RowOrder.NAME -> Comparator { a, b -> names.compare(sortName(a.title), sortName(b.title)) }
        else -> compareBy<FigureRow, Long?>(nullsLast(reverseOrder())) { if (order == RowOrder.CHANGE) it.change else it.amount }
    }
    // A group with its own rows, or a row of its own: what's put in order.
    class Unit(val head: FigureRow, val own: MutableList<FigureRow> = mutableListOf(), val after: MutableList<FigureRow> = mutableListOf())
    fun sortedOwn(unit: Unit): List<FigureRow> {
        val fold = unit.own.firstNotNullOfOrNull { it.fold }
        val sorted = unit.own.sortedWith(by)
        return sorted.mapIndexed { i, r -> if (fold == null) r else r.copy(fold = if (i >= FOLD_ROWS) fold else null) } + unit.after
    }
    val out = ArrayList<FigureRow>(rows.size)
    val run = mutableListOf<Unit>()
    fun flush() { run.sortedWith { a, b -> by.compare(a.head, b.head) }.forEach { u -> out.add(u.head); out.addAll(sortedOwn(u)) }; run.clear() }
    for (r in rows) {
        val group = run.lastOrNull()?.takeIf { it.head.style == RowStyle.Group }
        when {
            group != null && r.style == RowStyle.Child -> group.own.add(r)
            group != null && r.style == RowStyle.More -> group.after.add(r)
            r.style == RowStyle.Group || (r.style == RowStyle.Plain && r.amount != null) -> run.add(Unit(r))
            else -> { flush(); out.add(r) }
        }
    }
    flush()
    return out
}

/** A name as it's put in order: without the marks that keep it apart from right-to-left text around it. */
private fun sortName(name: String): String = name.filterNot { it in "\u2066\u2067\u2068\u2069\u200E\u200F" }

/** Names in the order the app's language sorts them. */
fun nameOrder(): Comparator<String> = java.text.Collator.getInstance(Locale.getDefault()).apply { strength = java.text.Collator.SECONDARY }.let { c -> Comparator { a, b -> c.compare(a, b) } }

/**
 * Holdings or accounts in [order]: by value, gain or return, largest first (one without a return
 * after those with one), or by name; [RowOrder.LISTED] as the report lists them.
 */
fun orderedHoldings(rows: List<HoldingRowModel>, order: String, names: Comparator<String> = nameOrder()): List<HoldingRowModel> = when (order) {
    RowOrder.VALUE -> rows.sortedByDescending { it.amount }
    RowOrder.GAIN -> rows.sortedByDescending { it.sign }
    RowOrder.RATE -> rows.sortedWith(compareBy(nullsLast(reverseOrder())) { it.rateValue })
    RowOrder.NAME -> rows.sortedWith { a, b -> names.compare(sortName(a.name), sortName(b.name)) }
    else -> rows
}

/** A list's rows as shown: those folded away only once their fold is open. */
fun shownRows(rows: List<FigureRow>, open: (String) -> Boolean): List<FigureRow> = rows.filter { row -> row.fold?.let(open) ?: true }

// ---------- Report views ----------

/** A report's body, ready to lay out. */
sealed interface ReportView { val id: String }

@Immutable
data class ChangesView(val title: String, val aside: String, val rows: List<DivRowModel>, val legend: List<LegendItem>)

@Immutable
data class CategoryView(
    val group: String?, val tiles: List<Tile>, val slices: List<SliceModel>, val centerValue: String, val centerLabel: String,
    val rows: List<BarRowModel>, val help: String, val changes: ChangesView?,
    /** Every category on one ring, in place of the groups. */
    val flat: Boolean = false,
    /** The category opened on its subcategories, which the rows and slices then are. */
    val category: String? = null,
    /** The categories among the rows that open on their subcategories; the others open their transactions. */
    val deeper: Set<String> = emptySet(),
    /** The group an open category was opened from, as it's named; null from the list of every category. */
    val groupLabel: String? = null,
    /** An open category's months by subcategory, over a range of several. */
    val months: SubcategoryMonths? = null,
) : ReportView { override val id get() = "categories" }

/**
 * An open category's spending month by month, stacked by subcategory; [picked] is what each month
 * was spent on, each row opening its transactions that month.
 */
@Immutable data class SubcategoryMonths(val chart: ColumnModel, val legend: List<LegendItem>, val picked: Map<String, List<FigureRow>>)

@Immutable data class PayeeRow(val key: String, val name: String, val label: String, val amountText: String, val detail: String)

@Immutable
data class PayeeView(
    val tiles: List<Tile>, val title: String, val aside: String, val map: List<TreemapItem>, val help: String, val more: String?, val rows: List<PayeeRow>,
    /** The groups the tiles are coloured by. */
    val legend: List<LegendItem> = emptyList(),
) : ReportView { override val id get() = "payees" }

/**
 * What a month's spending was made of, as its row under the chart draws it: [parts] in the chart's
 * colours along a bar [fraction] of the longest month's, [spoken] what the bar says, and [figures]
 * the parts written out, for the month picked.
 */
@Immutable data class SpendingSplit(val parts: List<Pair<Int, Float>>, val fraction: Float, val spoken: String, val figures: List<Readout>)

@Immutable
data class OverTimeView(val byGroup: Boolean, val tiles: List<Tile>, val chart: ColumnModel, val legend: List<LegendItem>, val rows: List<FigureRow>,
    /** A pinned month's categories, largest first, each opening its transactions that month (as the desktop's Over time). */
    val monthCategories: Map<String, List<FigureRow>> = emptyMap(),
    /** Each row's bar, by the row's key: the months', and their average's. */
    val splits: Map<String, SpendingSplit> = emptyMap()) : ReportView { override val id get() = "trends" }

@Immutable data class HeatMonth(val index: Int, val text: String)

@Immutable
data class HeatModel(
    val days: List<String>, val levels: List<Int>, val lead: Int, val months: List<HeatMonth>,
    val titles: List<String>, val amounts: List<String>, val spent: List<Boolean>,
)

@Immutable
data class CalendarView(val tiles: List<Tile>, val heat: HeatModel?, val weekdays: ColumnModel, val biggest: List<FigureRow>) : ReportView { override val id get() = "calendar" }

@Immutable
data class IncomeExpenseView(
    val tiles: List<Tile>, val help: String, val chart: ColumnModel, val legend: List<LegendItem>, val rate: LinesModel, val cumulative: LinesModel,
    val table: List<FigureRow>, val children: Map<String, List<FigureRow>>, val months: List<FigureRow>,
) : ReportView { override val id get() = "incomeExpense" }

@Immutable
data class IncomeView(
    val tiles: List<Tile>, val slices: List<SliceModel>, val centerValue: String, val bars: List<BarRowModel>, val chartHelp: String?,
    val monthly: ColumnModel?, val legend: List<LegendItem>, val sources: List<FigureRow>, val sourcesHelp: String?,
) : ReportView { override val id get() = "income" }

@Immutable
data class CashFlowView(val tiles: List<Tile>, val chart: ColumnModel, val legend: List<LegendItem>, val running: LinesModel, val months: List<FigureRow>, val help: String) :
    ReportView { override val id get() = "cashflow" }

@Immutable
data class NetWorthView(
    val tiles: List<Tile>, val chart: ColumnModel, val legend: List<LegendItem>, val change: ColumnModel, val changeLegend: List<LegendItem>,
    val dates: String, val accounts: List<FigureRow>,
    val monthRows: Map<String, List<FigureRow>> = emptyMap(), val performance: PerformanceView? = null,
) : ReportView { override val id get() = "networth" }

@Immutable data class SheetBar(val zero: Float, val end: Float) {
    /** Unsigned bars start at the reading edge. A signed scale always runs from low to high. */
    fun forLayout(rtl: Boolean) = if (rtl && zero == 0f) SheetBar(1f, 1f - end) else this
}

/** A single scale within one side and grouping. Zero moves to the edge for a one-sided list. */
internal fun sheetBars(amounts: Map<String, Long>): Map<String, SheetBar> {
    val low = minOf(0L, amounts.values.minOrNull() ?: 0L).toDouble()
    val high = maxOf(0L, amounts.values.maxOrNull() ?: 0L).toDouble()
    val span = maxOf(1.0, high - low)
    return amounts.mapValues { (_, amount) -> SheetBar((abs(low) / span).toFloat(), ((amount - low) / span).toFloat()) }
}

@Immutable
data class BalanceSheetView(
    /** Net worth with its change in the period, then the total assets and liabilities, the liabilities' share of the assets as their note. */
    val tiles: List<Tile>, val dates: String, val statement: List<FigureRow>, val help: String,
    val securities: Map<String, SecurityInfo> = emptyMap(), val performance: PerformanceView? = null,
    /** How the tracked investments changed: their start, money put in, gain and value, with [changeTotal] their change and [changeNote] what the figures can't say. */
    val change: List<FigureRow> = emptyList(), val bars: Map<String, SheetBar> = emptyMap(), val byAccount: List<FigureRow> = emptyList(),
    val changeTotal: String = "", val changeNote: String? = null,
    val cash: SheetCash = SheetCash("", emptyList(), null),
    /** Brief 06: the rows that are a loan's own line (its key, "a:" and its ID), which open its register and its loan actions, as the desktop's do. */
    val loans: Map<String, String> = emptyMap(),
) : ReportView { override val id get() = "balance" }

/** The Balance sheet's cash: on hand in all, what of it is in the budget, at brokers and elsewhere, and how long the budget's would last. */
@Immutable data class SheetCash(val total: String, val rows: List<FigureRow>, val note: String?)

/**
 * How many months of the budget's spending its cash covers, as a footnote: a tenth of a month under
 * ten, whole months up to ten years, and only "more than 10 years" past that. Nothing where the engine
 * has nothing to say.
 */
fun cashCoverage(covered: Coverage?): String? = when {
    covered == null -> null
    covered.moreThanTenYears -> Words[R.string.report_cash_covers_years]
    covered.tenths < 100 && covered.tenths % 10 != 0L -> Words[R.string.report_cash_covers_part, fixed(covered.tenths / 10.0, 1)]
    covered.months == 0L -> null
    else -> Words.count(R.plurals.report_cash_covers, covered.months)
}

@Immutable data class AccountChip(val id: String, val name: String, val slot: Int?, val enabled: Boolean)

@Immutable
data class BalancesView(
    val tiles: List<Tile>, val chips: List<AccountChip>, val chosen: Map<String, Int>, val chart: LinesModel?, val legend: List<LegendItem>, val rows: List<FigureRow>,
) : ReportView { override val id get() = "balances" }

@Immutable
data class AgeView(val tiles: List<Tile>, val chart: LinesModel, val rows: List<FigureRow>) : ReportView { override val id get() = "age" }

/** What a report needs besides the engine's figures: its range, accounts and today. */
@Immutable
data class ReportScope(val from: String, val to: String, val accounts: Set<String>, val someCategories: Boolean, val today: LocalDate, val weekStart: Int)

private val moneyAxis: (Double) -> String = { compactMoney(it) }

/** The categories of the engine's totals in one group, or in any group ([group] null): the screen's choice of them. */
fun categoriesIn(categories: Map<String, Long>, ctx: ReportBudget, group: String?): Map<String, Long> =
    categories.filterKeys { id -> ctx.groupOf[id]?.takeIf { it.isNotEmpty() }?.let { group == null || it == group } == true }

private fun barRows(rows: List<Triple<String, String, Long>>, colors: (String) -> Int?, total: Long?, ctx: ReportBudget, drill: Boolean): List<BarRowModel> {
    val most = max(1L, rows.maxOfOrNull { it.third } ?: 1L)
    return rows.map { (key, label, value) ->
        BarRowModel(key, label, ctx.money(value), total?.let { share(value, it) }, colors(key), (max(0L, value).toDouble() / most).toFloat(), drill)
    }
}

/**
 * A category's tint of its group's colour on the ring of every category: 0 is the colour itself,
 * above it mixed toward white, below toward black. Down the group's order they alternate lighter
 * and darker, spread evenly over the group, so neighbours never look alike, every one is drawn
 * solid, and a category keeps its tint from one period to the next.
 */
fun categoryTint(place: Int, count: Int): Float {
    if (place <= 0 || count <= 1) return 0f
    val step = (place + 1) / 2
    return if (place % 2 == 1) LIGHTEST * step / (count / 2) else -DARKEST * step / ((count - 1) / 2)
}
/** How far the lightest and darkest of a group's categories go toward white and black. */
private const val LIGHTEST = 0.4f
private const val DARKEST = 0.3f

/** A group's categories in the budget's order, then any the report has that the budget doesn't list (such as spending with no category). */
private fun groupOrder(ctx: ReportBudget, group: String, reported: Collection<String>): List<String> = LinkedHashSet<String>().apply {
    ctx.categories.filter { it.group == group && !it.payment }.forEach { add(it.id) }
    reported.filter { ctx.groupOf[it] == group }.forEach { add(it) }
}.toList()

/**
 * Where spending went, every category on one ring: the groups in the budget's order, each group's
 * categories in theirs and in tints of the group's colour, so the ring still reads by group and a
 * category keeps its place and its tint from one period to the next. The list under it ranks the
 * categories, each with its group.
 */
fun flatCategoryView(data: ReportData, ctx: ReportBudget, today: LocalDate): CategoryView {
    val totals = categoriesIn(data.categories, ctx, null)
    data class Row(val key: String, val label: String, val group: String, val value: Long, val color: Int, val tint: Float)
    val ringed = ctx.spendingGroups.flatMap { group ->
        val order = groupOrder(ctx, group, totals.keys)
        order.mapIndexedNotNull { place, id ->
            totals[id]?.takeIf { it != 0L }?.let { value -> Row(id, ctx.nameOf[id] ?: id, ctx.groupLabel(group), value, data.folds.groups.color(group), categoryTint(place, order.size)) }
        }
    }
    val rows = ringed.sortedByDescending { it.value }
    // The engine's spending over the range, as the desktop and iPhone show it.
    val total = data.spending
    val positiveTotal = rows.filter { it.value > 0 }.sumOf { it.value }
    val most = max(1L, rows.maxOfOrNull { it.value } ?: 1L)
    val f = data.figures
    val top = f.biggestCategory?.let { id -> rows.firstOrNull { it.key == id } }
    val tiles = listOf(
        Tile(Words[R.string.report_spending], ctx.money(total), spanNote(data)),
        averageTile(data, ctx),
        Tile(Words[R.string.report_biggest_category], top?.label ?: "—", top?.let { "${ctx.money(it.value)} · ${share(it.value, total)}" }),
        Tile(Words[R.string.report_categories_with_spending], Money.count(f.categoriesWithSpending.toLong())),
    )
    val deeper = opening(rows.map { it.key }, f)
    return CategoryView(null, tiles,
        ringed.filter { it.value > 0 }.map { SliceModel(it.key, it.label, it.value, it.color, ctx.money(it.value), share(it.value, positiveTotal), it.tint) },
        ctx.money(total), Words[R.string.report_spent],
        rows.map { BarRowModel(it.key, it.label, ctx.money(it.value), share(it.value, total), it.color, (max(0L, it.value).toDouble() / most).toFloat(), drill = true,
            note = Money.joined(listOfNotNull(it.group, subcategoryCount(it.key, f))), tint = it.tint) },
        categoriesHelp(deeper), changesView(data, ctx, null, YearMonth.from(today).toString(), flat = true), flat = true, deeper = deeper)
}

/** How many months the total is over; one month says nothing, its name being over the report. */
private fun spanNote(data: ReportData): String? = if (data.months.size == 1) null else Words.count(R.plurals.report_over_months, max(1, data.months.size).toLong())

/** How many months an average a month is over, said only when that isn't all the report shows. */
private fun averageNote(data: ReportData): String? = data.figures.averageMonths.takeIf { it in 1 until data.months.size }?.let { Words.count(R.plurals.report_over_months, it.toLong()) }

/** "1,200.00 a month", and over how many when that isn't all the report shows. */
private fun aMonth(amount: String, data: ReportData): String = Money.joined(listOfNotNull(Words[R.string.report_a_month, amount], averageNote(data)))

/**
 * Beside the total: a longer period's monthly average, or one month's average a day (this month's, over
 * the days so far), as the engine works them out, for all spending or for one [group].
 */
private fun averageTile(data: ReportData, ctx: ReportBudget, group: String? = null): Tile {
    val f = data.figures
    return if (data.months.size == 1) Tile(Words[R.string.report_average_a_day],
        (if (group == null) f.spendingPerDay else f.calendar.days.takeIf { it > 0 }?.let { f.averages.groupsPerDay[group] ?: 0L })?.let(ctx::money) ?: "—")
    else Tile(Words[R.string.report_monthly_average], ctx.money(if (group == null) f.spendingPerMonth else f.averages.groups[group] ?: 0L), averageNote(data))
}

/** Where spending went, by group or by category within one group, with the last month against the average. */
fun categoryView(data: ReportData, ctx: ReportBudget, group: String?, today: LocalDate): CategoryView {
    val order = if (group != null) groupOrder(ctx, group, data.categories.keys) else emptyList()
    fun catColor(id: String) = order.indexOf(id).let { if (it in 0..6) it else ReportColors.OTHER }
    val f = data.figures
    // Every group is the engine's, folded by it into seven and Other; the categories of one open group are the screen's choice of its totals.
    val fold = data.folds.groups
    data class Row(val key: String, val label: String, val value: Long, val color: Int)
    val rows = (if (group != null) categoriesIn(data.categories, ctx, group).map { (key, value) -> Row(key, ctx.nameOf[key] ?: key, value, catColor(key)) }
        else fold.parts.map { Row(it.key, ctx.groupLabel(it.key), it.amount, fold.color(it.key)) })
        .filter { it.value != 0L }.sortedByDescending { it.value }
    // The engine's figures: all spending, or the open group's own.
    val total = if (group != null) f.groups[group] ?: 0L else data.spending
    val positiveTotal = rows.filter { it.value > 0 }.sumOf { it.value }
    // The ring keeps the budget's order, so each slice stays in its place from one period to the next; the list ranks them.
    fun slice(key: String, label: String, value: Long, color: Int) = SliceModel(key, label, value, color, ctx.money(value), share(value, positiveTotal))
    val slices = if (group != null) {
        val other = rows.filter { it.color == ReportColors.OTHER && it.value > 0 }
        rows.filter { it.color != ReportColors.OTHER && it.value > 0 }.sortedBy { order.indexOf(it.key) }.map { slice(it.key, it.label, it.value, it.color) } +
            (if (other.isNotEmpty()) listOf(slice("__other", Words[R.string.report_other], other.sumOf { it.value }, ReportColors.OTHER)) else emptyList())
    } else fold.parts.filter { it.slot != null && it.amount > 0 }.map { slice(it.key, ctx.groupLabel(it.key), it.amount, fold.color(it.key)) } +
        listOfNotNull(fold.other?.takeIf { it.amount > 0 }?.let { slice("__other", Words[R.string.report_other], it.amount, ReportColors.OTHER) })
    val top = if (group != null) rows.firstOrNull() else f.biggestGroup?.let { g -> rows.firstOrNull { it.key == g } }
    val tiles = listOf(
        Tile(if (group != null) Words[R.string.report_spent_in, ctx.groupLabel(group)] else Words[R.string.report_spending], ctx.money(total),
            if (group != null) Words[R.string.report_of_all_spending, share(total, data.spending)] else spanNote(data)),
        averageTile(data, ctx, group),
        Tile(Words[if (group != null) R.string.report_biggest_category else R.string.report_biggest_group], top?.label ?: "—", top?.let { "${ctx.money(it.value)} · ${share(it.value, total)}" }),
        Tile(Words[if (group != null) R.string.report_categories_with_spending else R.string.report_groups_with_spending],
            Money.count((if (group != null) rows.count { it.value > 0 } else f.groupsWithSpending).toLong())),
    )
    val colors = rows.associate { it.key to it.color }
    val deeper = if (group != null) opening(rows.map { it.key }, f) else emptySet()
    return CategoryView(group, tiles, slices, ctx.money(total), group?.let(ctx::groupLabel) ?: Words[R.string.report_spent],
        barRows(rows.map { Triple(it.key, it.label, it.value) }, { colors[it] }, total, ctx, drill = true)
            .map { if (group != null) it.copy(note = subcategoryCount(it.key, f)) else it },
        categoriesHelp(deeper.takeIf { group != null }), changesView(data, ctx, group, YearMonth.from(today).toString()), deeper = deeper)
}

/**
 * The categories that open on their subcategories: some of their spending in the range is under one.
 * Any other opens its transactions.
 */
fun opening(categories: List<String>, f: ReportFigures): Set<String> = categories.filter { f.subcategories[it]?.children?.isNotEmpty() == true }.toSet()

/** How many subcategories a category's spending is under ("3 subcategories"); null with none. */
private fun subcategoryCount(category: String, f: ReportFigures): String? =
    f.subcategories[category]?.children?.size?.takeIf { it > 0 }?.let { Words.count(R.plurals.subcategory_count, it.toLong()) }

/** What a row of the list opens, [deeper] being the categories with subcategories (null for groups), and how refunds count. */
private fun categoriesHelp(deeper: Set<String>?): String = Words[when {
    deeper == null -> R.string.report_categories_help_all
    deeper.isEmpty() -> R.string.report_categories_help_group
    else -> R.string.report_categories_help_detail
}] + " " + Words[R.string.report_categories_help_refunds]

/**
 * A category opened: where its spending went by subcategory, as a group shows its categories. The
 * rows, their months, averages and change are the report's own ([ReportSubcategories]).
 */
fun subcategoryView(data: ReportData, ctx: ReportBudget, category: String, group: String?, today: LocalDate): CategoryView {
    val f = data.figures
    val name = ctx.nameOf[category] ?: category
    val figures = f.subcategories[category] ?: ReportSubcategories()
    val total = data.categories[category] ?: 0L
    val children = figures.children
    val plain = figures.rows.firstOrNull { it.id == null }
    // The ring keeps the category's own order, so a slice stays in its place from one period to the
    // next: the coloured ones, Other, and No subcategory last. The list ranks them.
    val coloured = children.filter { it.slot != null }.sortedBy { it.slot }
    val parts = coloured.map { Triple(it.key, it.name, it.amount) to it.color } +
        listOfNotNull(figures.other?.let { Triple("__other", Words[R.string.report_other], it.amount) to ReportColors.OTHER }, plain?.let { Triple(it.key, it.name, it.amount) to it.color })
    val positive = parts.filter { it.first.third > 0 }
    val positiveTotal = positive.sumOf { it.first.third }
    val slices = positive.map { (part, color) -> SliceModel(part.first, part.second, part.third, color, ctx.money(part.third), share(part.third, positiveTotal)) }
    val top = children.firstOrNull { it.amount > 0 }
    val tiles = listOf(
        Tile(Words[R.string.report_spent_in, name], ctx.money(total), Words[R.string.report_of_all_spending, share(total, data.spending)]),
        if (data.months.size == 1) Tile(Words[R.string.report_average_a_day], figures.averagePerDay?.let(ctx::money) ?: "—")
        else Tile(Words[R.string.report_monthly_average], ctx.money(f.averages.categories[category] ?: 0L), averageNote(data)),
        Tile(Words[R.string.report_biggest_subcategory], top?.name ?: "—", top?.let { "${ctx.money(it.amount)} · ${share(it.amount, total)}" }),
        Tile(Words[R.string.report_subcategories_with_spending], Money.count(children.count { it.amount > 0 }.toLong())),
    )
    val rows = barRows(figures.rows.map { Triple(it.key, it.name, it.amount) }, { key -> figures.rows.first { it.key == key }.color }, total, ctx, drill = true)
        .zip(figures.rows) { bar, row -> if (row.archived) bar.copy(note = Words[R.string.reports_subcategory_archived]) else bar }
    return CategoryView(group, tiles, slices, ctx.money(total), name, rows,
        Words[R.string.report_subcategories_help] + " " + Words[R.string.report_subcategories_help_refunds],
        f.changes?.let { c -> changesOf(c, figures.rows.mapNotNull { row -> row.change?.let { Triple(row.key, row.name, it) } }, ctx, YearMonth.from(today).toString()) },
        category = category, groupLabel = group?.let(ctx::groupLabel), months = if (data.months.size > 1 && figures.rows.isNotEmpty()) subcategoryMonths(data, ctx, category, name, figures, coloured) else null)
}

private fun subcategoryMonths(data: ReportData, ctx: ReportBudget, category: String, name: String, figures: ReportSubcategories,
                              coloured: List<ReportSubcategories.Row>): SubcategoryMonths {
    fun values(months: List<Long>) = data.months.indices.map { (months.getOrNull(it) ?: 0L).toDouble() }
    // As the ring orders them, so a colour is in the same place on both.
    val series = (coloured.map { ColumnSeries(it.key, it.name, it.color, values(it.months)) } +
        listOfNotNull(figures.other?.let { ColumnSeries("__other", Words[R.string.report_other], ReportColors.OTHER, values(it.months)) },
            figures.rows.firstOrNull { it.id == null }?.let { ColumnSeries(it.key, it.name, it.color, values(it.months)) }))
        .filter { s -> s.values.any { it != 0.0 } }
    val chart = columnModel(Words[R.string.report_chart_spending_by_month], data.months.map { it.month }, series, { ctx.money(it) }, moneyAxis, ctx.axisUnit,
        average = Words[R.string.report_average] to (data.figures.averages.categories[category] ?: 0L).toDouble())
    val picked = data.months.withIndex().associate { (i, month) ->
        val spent = figures.rows.map { it to (it.months.getOrNull(i) ?: 0L) }.filter { it.second != 0L }.sortedByDescending { it.second }
        // No shares once a refund makes the month's figures signed, as Over time's.
        val signed = spent.any { it.second < 0 }
        val total = month.categories[category] ?: 0L
        month.month to spent.map { (row, value) ->
            FigureRow(row.key, row.name, ctx.money(value), if (signed) null else share(value, total), if (value < 0) Tone.Positive else Tone.None,
                drill = DrillTarget(name, "category", category, firstDay(month.month), lastDay(month.month), row.key))
        }
    }
    return SubcategoryMonths(chart, series.map { LegendItem(it.label, it.color) }, picked)
}

/**
 * The engine's last month against the average of the months before it (`changes`): by group, by
 * category across every group ([flat]), or the categories of one open [group]. None with fewer than
 * two months to compare.
 */
fun changesView(data: ReportData, ctx: ReportBudget, group: String?, todayMonth: String, flat: Boolean = false): ChangesView? {
    val changes = data.figures.changes ?: return null
    val byCategory = group != null || flat
    val picked = if (byCategory) changes.categories.filterKeys { group == null || ctx.groupOf[it] == group } else changes.groups
    return changesOf(changes, picked.map { (key, c) -> Triple(key, if (byCategory) ctx.nameOf[key] ?: key else ctx.groupLabel(key), c) }, ctx, todayMonth)
}

/** The ten rows (key, name and change) that changed the most: groups, categories or a category's subcategories. */
private fun changesOf(changes: MonthChanges, picked: List<Triple<String, String, MonthChange>>, ctx: ReportBudget, todayMonth: String): ChangesView {
    data class Row(val key: String, val label: String, val value: Long, val detail: String)
    val rows = picked.map { (key, label, c) -> Row(key, label, c.change, Words[R.string.report_avg, ctx.money(c.average)]) }.sortedByDescending { abs(it.value) }.take(10)
    val most = max(1L, rows.maxOfOrNull { abs(it.value) } ?: 1L)
    val partial = changes.month == todayMonth
    return ChangesView(
        Words[if (partial) R.string.report_changes_title_partial else R.string.report_changes_title, reportMonthName(changes.month)],
        Words.count(R.plurals.report_changes_aside, changes.months.toLong()),
        rows.map { DivRowModel(it.key, it.label, ctx.signed(it.value), it.detail, (it.value.toDouble() / most).toFloat(),
            if (it.value > 0) ReportColors.DIVERGING_NEGATIVE else ReportColors.DIVERGING_POSITIVE) },
        listOf(LegendItem(Words[R.string.report_spent_less], ReportColors.DIVERGING_POSITIVE), LegendItem(Words[R.string.report_spent_more], ReportColors.DIVERGING_NEGATIVE)),
    )
}

/**
 * The payees big enough to read as tiles (at least 1.5% of the set, 8 to 14 of them) and the
 * rest, which share one "others" line. A single leftover payee keeps its own tile.
 */
fun <T> foldPayees(list: List<T>, amount: (T) -> Long): Pair<List<T>, List<T>> {
    val total = list.sumOf(amount).toDouble()
    var n = 0
    while (n < list.size && n < 14 && (n < 8 || amount(list[n]) / total >= 0.015)) n++
    return if (list.size - n <= 1) list to emptyList() else list.take(n) to list.drop(n)
}

fun payeeView(data: ReportData, ctx: ReportBudget): PayeeView {
    val all = data.payees
    val f = data.figures
    val positiveTotal = f.payeeSpending
    val refunds = f.payeeRefunds
    val total = positiveTotal - refunds
    val count = data.transactionCount
    val positive = all.filter { it.amount > 0 }
    val top = positive.firstOrNull()
    val (big, rest) = foldPayees(positive) { it.amount }
    val restTotal = rest.sumOf { it.amount }
    fun average(p: PayeeSpend) = ctx.money(p.average)
    val levels = heatLevels(big.map { it.amount })
    val noPayee = Words[R.string.payee_none]
    fun groupOf(p: PayeeSpend) = p.category?.let { ctx.groupOf[it] }?.takeIf { it.isNotEmpty() }
    val groups = big.mapNotNull(::groupOf).toSet()
    val tiles = listOf(
        Tile(Words[R.string.report_spending], ctx.money(total), Words.count(R.plurals.report_at_payees, all.size.toLong())),
        Tile(Words[R.string.report_top_payee], top?.let { it.name.ifEmpty { noPayee } } ?: "—", top?.let { Words[R.string.report_amount_share_shown, ctx.money(it.amount), share(it.amount, positiveTotal)] }),
        Tile(Words[R.string.report_average_per_transaction], f.averagePerTransaction?.let(ctx::money) ?: "—", Words.count(R.plurals.report_transactions_count, count)),
        Tile(Words[R.string.report_top_5_payees], share(f.topFivePayees, positiveTotal), Words[R.string.report_of_spending_shown]),
    )
    return PayeeView(
        tiles,
        if (rest.isNotEmpty()) Words.count(R.plurals.report_top_payees, big.size.toLong()) else Words[R.string.report_where_money_goes],
        if (rest.isNotEmpty()) Words[R.string.report_payees_aside_share, share(positiveTotal - restTotal, positiveTotal)] else Words[R.string.report_payees_aside],
        big.map { p ->
            TreemapItem(p.name, p.name.ifEmpty { noPayee }, p.amount, ctx.money(p.amount), Words[R.string.report_share_of_spending_shown, share(p.amount, positiveTotal)],
                Words.count(R.plurals.report_payee_tile_more, p.count, average(p)), levels.level(p.amount), groupOf(p)?.let(data.folds.groups::color) ?: ReportColors.OTHER)
        },
        Words[R.string.report_payees_help] + (if (refunds > 0) " " + Words[R.string.report_payees_help_refunds, ctx.money(refunds)] else ""),
        if (rest.isNotEmpty()) Words.count(R.plurals.report_more_payees, rest.size.toLong(), ctx.money(restTotal)) else null,
        all.map { p ->
            PayeeRow(p.name, p.name, p.name.ifEmpty { noPayee }, ctx.money(p.amount), Words.count(R.plurals.report_payee_row_detail, p.count, share(p.amount, total), average(p)))
        },
        ctx.spendingGroups.filter { it in groups }.map { LegendItem(ctx.groupLabel(it), data.folds.groups.color(it)) },
    )
}

/** The trend tile: the engine's later half of the months against the earlier half (none with fewer than two months). */
fun trendTile(trend: SpendingTrend?): Tile {
    val change = trend?.change
    return Tile(Words[R.string.report_trend],
        if (change != null) signedPercent(change / 1000.0, 0) else "—",
        if (trend != null) Words.count(R.plurals.report_trend_note, trend.months.toLong()) else Words[R.string.report_trend_needs_two],
        if (change != null) (if (trend.direction == "up") Tone.Negative else Tone.Positive) else Tone.None)
}

fun overTimeView(data: ReportData, ctx: ReportBudget, byGroup: Boolean): OverTimeView {
    val keys = data.months.map { it.month }
    val f = data.figures
    // The engine's seven groups and Other, each with its months and its monthly average.
    val fold = data.folds.groups
    val averages = HashMap<String, Long>()
    val series = fold.parts.filter { it.slot != null }.map { part ->
        averages[part.key] = part.average
        ColumnSeries(part.key, ctx.groupLabel(part.key), fold.color(part.key), part.months.map { it.toDouble() })
    } + listOfNotNull(fold.other?.let { other ->
        averages["__other"] = other.average
        ColumnSeries("__other", Words[R.string.report_other], ReportColors.OTHER, other.months.map { it.toDouble() })
    })
    val shown = series.filter { s -> s.values.any { it != 0.0 } }
    val totals = data.months.map { it.spending }
    val average = f.spendingPerMonth
    val byMonth = data.months.associateBy { it.month }
    val highest = f.highestMonth?.let(byMonth::get)
    val lowest = f.lowestMonth?.let(byMonth::get)
    val fmt: (Double) -> String = { ctx.money(it) }
    val chart = columnModel(Words[if (byGroup) R.string.report_chart_spending_by_group else R.string.report_chart_spending_by_month], keys,
        if (byGroup) shown else listOf(ColumnSeries("total", Words[R.string.report_spending], 0, totals.map { it.toDouble() })), fmt, moneyAxis, ctx.axisUnit,
        average = Words[R.string.report_average] to average.toDouble())
    val rows = data.months.map { FigureRow(it.month, reportMonthName(it.month, short = true), ctx.money(it.spending)) } +
        FigureRow("__average", Words[R.string.report_average], ctx.money(average), averageNote(data), style = RowStyle.Total)
    // Each month as a bar in the chart's colours, as long as its spending beside the longest month's:
    // the groups' figures in words made a paragraph of every row.
    fun parts(value: (ColumnSeries) -> Double) = chart.series.map { it to value(it) }.filter { it.second != 0.0 }
    val rowParts = data.months.mapIndexed { i, m -> m.month to parts { it.values[i] } } +
        ("__average" to parts { (averages[it.key] ?: average).toDouble() })
    fun length(parts: List<Pair<ColumnSeries, Double>>) = parts.sumOf { max(0.0, it.second) }
    val longest = rowParts.maxOf { length(it.second) }
    val splits = rowParts.filter { length(it.second) > 0 }.associate { (key, parts) ->
        key to SpendingSplit(parts.filter { it.second > 0 }.map { (s, v) -> s.color to v.toFloat() }, (length(parts) / longest).toFloat(),
            if (byGroup) parts.joinToString(" · ") { (s, v) -> "${Money.own(s.label)} ${ctx.money(v)}" } else "",
            if (byGroup) parts.map { (s, v) -> Readout(s.label, ctx.money(v), s.color) } else emptyList())
    }
    val monthCategories = data.months.associate { m -> m.month to overTimeMonthCategories(m, ctx) }
    return OverTimeView(byGroup, listOf(
        Tile(Words[R.string.report_monthly_average], ctx.money(average)),
        Tile(Words[R.string.report_highest_month], highest?.let { ctx.money(it.spending) } ?: "—", highest?.let { reportMonthName(it.month) }),
        Tile(Words[R.string.report_lowest_month], lowest?.let { ctx.money(it.spending) } ?: "—", lowest?.let { reportMonthName(it.month) }),
        trendTile(data.figures.trend),
    ), chart, if (byGroup) shown.map { LegendItem(it.label, it.color) } else emptyList(), rows, monthCategories, splits)
}

/**
 * A month's categories on Over time, as the desktop pins them: largest first, its group beside it, its
 * share of the month's spending (none once a refund makes the month's figures signed), each opening its
 * transactions in that month alone.
 */
fun overTimeMonthCategories(m: ReportMonth, ctx: ReportBudget): List<FigureRow> {
    val picked = m.categories.entries.filter { it.value != 0L }.sortedByDescending { it.value }
    val signed = picked.any { it.value < 0 }
    return picked.map { (id, value) ->
        val name = ctx.nameOf[id] ?: id
        val group = ctx.groupOf[id]?.takeIf { id != UNCATEGORIZED_BUCKET }?.let(ctx::groupLabel)?.ifEmpty { null }
        FigureRow(id, name, ctx.money(value), Money.joined(listOfNotNull(group, if (signed) null else share(value, m.spending))).ifEmpty { null },
            if (value < 0) Tone.Positive else Tone.None, drill = DrillTarget(name, "category", id, firstDay(m.month), lastDay(m.month)), amount = value)
    }
}

/** The months ("YYYY-MM") a category drill opened for its own dates reads (Over time's pinned month); null for the report's. */
fun drillMonths(target: DrillTarget): Pair<String, String>? =
    if (target.dimension == "category" && target.from != null && target.to != null) target.from.take(7) to target.to.take(7) else null

/** The calendar's squares: every day from the engine's first to its last ([CalendarFigures.from], [CalendarFigures.to]). */
fun calendarDays(from: String?, to: String?): List<String> {
    val start = from?.let { runCatching { LocalDate.parse(it) }.getOrNull() } ?: return emptyList()
    val end = to?.let { runCatching { LocalDate.parse(it) }.getOrNull() } ?: return emptyList()
    val out = ArrayList<String>()
    var d = start
    while (!d.isAfter(end)) { out.add(d.toString()); d = d.plusDays(1) }
    return out
}

fun calendarView(data: ReportData, ctx: ReportBudget, scope: ReportScope): CalendarView {
    val values = data.days
    val c = data.figures.calendar
    val days = calendarDays(c.from, c.to)
    // The engine's weekdays are Sunday first; the chart starts the week where the person's does.
    val weekdays = (0 until 7).map { (it + scope.weekStart) % 7 }
    val byWeekday = weekdays.map { c.weekdays.getOrElse(it) { 0L } }
    val top = byWeekday.indexOf(byWeekday.maxOrNull() ?: 0L)
    val spent = c.biggestDay != null
    fun dayTitle(d: String) = Words[R.string.report_day_title, weekdayName(jsWeekday(LocalDate.parse(d))), Money.date(d)]
    val tiles = listOf(
        Tile(Words[R.string.report_average_a_day], c.average?.let(ctx::money) ?: "—"),
        Tile(Words[R.string.report_no_spend_days], c.noSpendDays.toString(), Words.count(R.plurals.report_of_days, c.days.toLong(), share(c.noSpendDays.toLong(), c.days.toLong()))),
        Tile(Words[R.string.report_biggest_day], c.biggestDay?.let { ctx.money(c.biggestAmount) } ?: "—", c.biggestDay?.let { Money.date(it) }),
        Tile(Words[R.string.report_busiest_weekday], if (spent) weekdayName(weekdays[top]) else "—", if (spent) Words[R.string.report_on_average, ctx.money(byWeekday[top])] else null),
    )
    val heat = if (days.isEmpty()) null else {
        val scale = heatLevels(days.map { values[it] ?: 0L })
        val first = LocalDate.parse(days.first())
        val lead = (jsWeekday(first) - scope.weekStart + 7) % 7
        HeatModel(days, days.map { scale.level(values[it] ?: 0L) }, lead,
            days.mapIndexedNotNull { i, d -> if (d.endsWith("-01") || i == 0) HeatMonth(i, monthAbbrev(d)) else null },
            days.map(::dayTitle), days.map { ctx.money(values[it] ?: 0L) }, days.map { (values[it] ?: 0L) > 0 })
    }
    val weekdayChart = columnModel(Words[R.string.report_chart_weekdays], weekdays.map { it.toString() },
        listOf(ColumnSeries("avg", Words[R.string.report_average], 0, byWeekday.map { it.toDouble() })), { ctx.money(it) }, moneyAxis, ctx.axisUnit,
        xTick = { k, _ -> plainTick(weekdayName(k.toInt(), short = true)) }, title = { weekdayName(it.toInt()) }, opensOn = top.takeIf { spent })
    return CalendarView(tiles, heat, weekdayChart, c.biggestDays.map { (d, amount) ->
        FigureRow(d, Money.date(d), ctx.money(amount), weekdayName(jsWeekday(LocalDate.parse(d)), short = true),
            drill = DrillTarget(dayTitle(d), "day", d, d, d))
    })
}

/** Income against spending, the surplus and its rate, month by month. */
fun incomeExpenseView(data: ReportData, ctx: ReportBudget, someCategories: Boolean): IncomeExpenseView {
    val keys = data.months.map { it.month }
    val f = data.figures
    val net = data.months.map { it.netIncome }
    val kept = f.netIncome
    // The engine's rates are thousandths of a percent; the chart reads them to a tenth.
    val rates = data.months.map { m -> m.surplusRate?.let { Math.round(it / 100.0) / 10.0 } }
    val cumulative = data.months.map { it.runningNetIncome }
    val rateText = f.surplusRate?.let { Money.ltr("${fixed(it / 1000.0, 1)}%") } ?: "—"
    val fmt: (Double) -> String = { ctx.money(it) }
    val percent: (Double) -> String = { Money.ltr("${jsNumber(it)}%") }
    val income = Words[R.string.report_income]
    val spending = Words[R.string.report_spending]
    val surplus = Words[R.string.report_budget_surplus]
    val surplusRate = Words[R.string.report_budget_surplus_rate]
    val tiles = listOf(
        Tile(income, ctx.money(data.income), aMonth(ctx.money(f.incomePerMonth), data)),
        Tile(spending, ctx.money(data.spending), aMonth(ctx.money(f.spendingPerMonth), data)),
        Tile(surplus, ctx.money(kept), aMonth(ctx.signed(f.surplusPerMonth), data), toned(kept)),
        Tile(surplusRate, rateText, Words[R.string.report_surplus_share_of_income]),
        Tile(Words[R.string.report_positive_surplus_months], Words[R.string.report_x_of_y, "${f.surplusMonths}", "${data.months.size}"], f.bestMonth?.let { Words[R.string.report_best_month, reportMonthName(it)] }),
    )
    val help = Words[R.string.report_surplus_help] + (if (someCategories) " " + Words[R.string.report_surplus_help_categories] else "")
    val chart = columnModel(Words[R.string.report_chart_income_spending], keys, listOf(
        ColumnSeries("income", income, 0, data.months.map { it.income.toDouble() }),
        ColumnSeries("spending", spending, 1, data.months.map { it.spending.toDouble() }),
    ), fmt, moneyAxis, ctx.axisUnit, grouped = true, line = LineOverlay(surplus, ReportColors.LINE, net.map { it.toDouble() }))
    val legend = listOf(LegendItem(income, 0), LegendItem(spending, 1), LegendItem(surplus, ReportColors.LINE, line = true))
    val rate = linesModel(Words[R.string.report_chart_surplus_rate], keys, listOf(LineSeries("rate", surplusRate, 0, rates)), percent, percent, null)
    val cumulativeChart = linesModel(Words[R.string.report_chart_surplus_cumulative], keys,
        listOf(LineSeries("surplus", Words[R.string.report_cumulative_surplus], 2, cumulative.map { it.toDouble() })), fmt, moneyAxis, ctx.axisUnit)
    // Each row's average a month is the engine's.
    fun totalRow(key: String, title: String, values: List<Long>, average: Long?, style: RowStyle, expand: String? = null, tone: Boolean = false): FigureRow {
        val sum = values.sum()
        return FigureRow(key, title, ctx.money(sum), Words[R.string.report_avg_a_month, ctx.money(average ?: 0L)], if (tone && sum < 0) Tone.Negative else Tone.None, style, expand = expand)
    }
    val sources = data.incomeSources.entries.sortedByDescending { it.value }
    val groupRows = ctx.spendingGroups.map { g ->
        val ids = data.categories.keys.filter { ctx.groupOf[it] == g }
        Triple(g, data.months.map { m -> m.groups[g] ?: 0L },
            ids.map { id -> id to data.months.map { it.categories[id] ?: 0L } }.sortedByDescending { it.second.sum() })
    }.filter { (_, values, _) -> values.any { it != 0L } }
    val table = buildList {
        add(FigureRow("__income", income, style = RowStyle.Section))
        sources.forEach { (payee, _) -> add(totalRow("in:$payee", payee.ifEmpty { Words[R.string.payee_none] }, data.months.map { it.incomeSources[payee] ?: 0L },
            f.averages.incomeSources[payee], RowStyle.Plain)) }
        add(totalRow("__totalIncome", Words[R.string.report_total_income], data.months.map { it.income }, f.incomePerMonth, RowStyle.Total, tone = true))
        add(FigureRow("__spending", spending, style = RowStyle.Section))
        groupRows.forEach { (g, values, _) -> add(totalRow("g:$g", ctx.groupLabel(g), values, f.averages.groups[g], RowStyle.Group, expand = g)) }
        add(totalRow("__totalSpending", Words[R.string.report_total_spending], data.months.map { it.spending }, f.spendingPerMonth, RowStyle.Total, tone = true))
        add(totalRow("__surplus", surplus, net, f.surplusPerMonth, RowStyle.Net, tone = true))
        add(FigureRow("__rate", surplusRate, rateText, style = RowStyle.Net, tone = if ((f.surplusRate ?: 0L) < 0) Tone.Negative else Tone.None))
    }
    val children = groupRows.associate { (g, _, categories) ->
        g to categories.map { (id, values) -> totalRow("c:$id", ctx.nameOf[id] ?: id, values, f.averages.categories[id], RowStyle.Child) }
    }
    val months = data.months.mapIndexed { i, m ->
        FigureRow(m.month, reportMonthName(m.month, short = true), ctx.money(m.netIncome),
            Words[R.string.report_income_month_detail, ctx.money(m.income), ctx.money(m.spending), rates[i]?.let { Money.ltr("${jsNumber(it)}%") } ?: "—"],
            if (m.netIncome < 0) Tone.Negative else Tone.None)
    }
    return IncomeExpenseView(tiles, help, chart, legend, rate, cumulativeChart, table, children, months)
}

/** Where income comes from: sources ranked, as a whole and month by month. */
fun incomeView(data: ReportData, ctx: ReportBudget): IncomeView {
    val f = data.figures
    val noPayee = Words[R.string.payee_none]
    val all = data.incomeSources.entries.map { Triple(it.key, it.key.ifEmpty { noPayee }, it.value) }
    val positive = all.filter { it.third > 0 }.sortedByDescending { it.third }
    val negative = all.filter { it.third < 0 }.sortedBy { it.third }
    val total = f.incomeReceived
    // The engine's sources above zero, largest first, the first seven coloured and the rest folded into Other.
    val fold = data.folds.incomeSources
    val coloured = fold.parts.map { p -> SliceModel(p.key, p.key.ifEmpty { noPayee }, p.amount, fold.color(p.key), ctx.money(p.amount), share(p.amount, total)) }
    val other = fold.other?.let { o -> SliceModel("__other", Words[R.string.report_other_sources], o.amount, ReportColors.OTHER, ctx.money(o.amount), share(o.amount, total)) }
    val folded = coloured.filter { it.color != ReportColors.OTHER } + listOfNotNull(other)
    val series = fold.parts.filter { it.slot != null }.map { p -> ColumnSeries(p.key, p.key.ifEmpty { noPayee }, fold.color(p.key), p.months.map { it.toDouble() }) } +
        listOfNotNull(fold.other?.let { o -> ColumnSeries("__other", Words[R.string.report_other_sources], ReportColors.OTHER, o.months.map { it.toDouble() }) })
    val top = f.biggestSource?.let { key -> positive.firstOrNull { it.first == key } }
    val tiles = listOf(
        Tile(Words[R.string.report_income], ctx.money(data.income),
            if (f.incomeTakenOut > 0) Words[R.string.report_after_taken_out, ctx.money(f.incomeTakenOut)] else Words.count(R.plurals.report_from_sources, positive.size.toLong())),
        Tile(Words[R.string.report_monthly_average], ctx.money(f.incomePerMonth), averageNote(data)),
        Tile(Words[R.string.report_largest_source], top?.second ?: "—", top?.let { "${ctx.money(it.third)} · ${share(it.third, total)}" }),
        Tile(Words[R.string.report_months_with_income], Words[R.string.report_x_of_y, "${f.incomeMonths}", "${data.months.size}"]),
    )
    val most = max(1L, coloured.maxOfOrNull { it.value } ?: 1L)
    val bars = coloured.map { BarRowModel(it.key, it.label, ctx.money(it.value), share(it.value, total), it.color, (it.value.toDouble() / most).toFloat()) }
    val monthly = if (positive.isNotEmpty()) columnModel(Words[R.string.report_chart_income_by_source], data.months.map { it.month }, series, { ctx.money(it) }, moneyAxis, ctx.axisUnit) else null
    val sources = (positive + negative).map { (key, label, value) ->
        FigureRow("s:$key", label, ctx.money(value),
            Words[R.string.report_source_detail, ctx.money(f.averages.incomeSources[key] ?: 0L), if (value > 0) share(value, total) else "—", "${data.months.count { (it.incomeSources[key] ?: 0L) != 0L }}"],
            if (value < 0) Tone.Negative else Tone.None, drill = DrillTarget(label, "income", key))
    }
    return IncomeView(tiles, folded, ctx.money(total), bars,
        if (negative.isNotEmpty()) Words[R.string.report_income_chart_help] else null,
        monthly, series.map { LegendItem(it.label, it.color) }, sources,
        if (negative.isNotEmpty()) Words[R.string.report_income_sources_help] else null)
}

/** Flows across the budget-account boundary, from recorded account movements. Income counts whatever the categories, as in [incomeExpenseView]. */
fun cashFlowView(data: ReportData, ctx: ReportBudget, someCategories: Boolean = false): CashFlowView {
    val keys = data.months.map { it.month }
    val f = data.figures
    val inflow = data.months.map { it.inflow }
    val outflow = data.months.map { it.outflow }
    val net = data.months.map { it.netFlow }
    val cumulative = data.months.map { it.runningNetFlow }
    val totalIn = f.inflow
    val totalOut = f.outflow
    val fmt: (Double) -> String = { ctx.money(it) }
    val moneyIn = Words[R.string.report_cash_in]
    val moneyOut = Words[R.string.report_cash_out]
    val netFlow = Words[R.string.report_net_flow]
    val chart = columnModel(Words[R.string.report_chart_cash_flow], keys, listOf(
        ColumnSeries("in", moneyIn, 0, inflow.map { it.toDouble() }),
        ColumnSeries("out", moneyOut, 1, outflow.map { -it.toDouble() }),
    ), fmt, moneyAxis, ctx.axisUnit, line = LineOverlay(netFlow, ReportColors.LINE, net.map { it.toDouble() }))
    val months = keys.mapIndexed { i, m ->
        FigureRow(m, reportMonthName(m, short = true), ctx.money(net[i]),
            Words[R.string.report_cash_flow_month_detail, ctx.money(inflow[i]), ctx.money(outflow[i]), ctx.money(cumulative[i])], if (net[i] < 0) Tone.Negative else Tone.None)
    } + FigureRow("__average", Words[R.string.report_average], ctx.money(f.netFlowPerMonth),
        Money.joined(listOfNotNull(Words[R.string.report_cash_flow_average_detail, ctx.money(f.inflowPerMonth), ctx.money(f.outflowPerMonth)], averageNote(data))), style = RowStyle.Total)
    return CashFlowView(listOf(
        Tile(moneyIn, ctx.money(totalIn), aMonth(ctx.money(f.inflowPerMonth), data)),
        Tile(moneyOut, ctx.money(totalOut), aMonth(ctx.money(f.outflowPerMonth), data)),
        Tile(netFlow, ctx.money(f.netFlow), tone = toned(f.netFlow)),
        Tile(Words[R.string.report_months_in_black], Words[R.string.report_x_of_y, "${f.flowMonths}", "${keys.size}"]),
    ), chart, listOf(LegendItem(moneyIn, 0), LegendItem(moneyOut, 1), LegendItem(netFlow, ReportColors.LINE, line = true)),
        linesModel(Words[R.string.report_chart_net_flow_cumulative], keys, listOf(LineSeries("running", Words[R.string.report_running_total], 2, cumulative.map { it.toDouble() })), fmt, moneyAxis, ctx.axisUnit),
        months, Words[R.string.reports_cash_flow_help] + (if (someCategories) " " + Words[R.string.report_surplus_help_categories] else ""))
}

private fun chosen(accounts: Set<String>, id: String) = accounts.isEmpty() || id in accounts

fun netWorthView(data: ReportData, ctx: ReportBudget, accounts: Set<String>, portfolio: Portfolio? = null, today: LocalDate = LocalDate.now()): NetWorthView {
    val keys = data.months.map { it.month }
    val first = data.months.first()
    val last = data.months.last()
    val shownAccounts = ctx.accounts.filter { chosen(accounts, it.id) }
    val f = data.figures
    val opening = f.openingNetWorth
    val change = f.netWorthChange
    val monthly = data.months.map { it.netWorthChange }
    val ranges = f.accountsRange.associateBy { it.accountId }
    val fmt: (Double) -> String = { ctx.money(it) }
    val startDate = Money.date(firstDay(first.month))
    val endDate = Money.date(lastDay(last.month))
    val netWorth = Words[R.string.net_worth]
    val assets = Words[R.string.report_assets]
    val debts = Words[R.string.report_debts]
    val grew = Words[R.string.report_grew]
    val shrank = Words[R.string.report_shrank]
    val rows = shownAccounts.map { a ->
        val range = ranges[a.id]
        val start = range?.start ?: 0L
        val end = range?.end ?: 0L
        val moved = range?.change ?: 0L
        // Each account's change, signed and coloured as a pinned month's rows are.
        FigureRow(a.id, accountTitle(a, outsideNetWorth = true), ctx.signed(moved),
            Words[R.string.change_from_to, ctx.money(start), ctx.money(end)], toned(moved), amount = end, change = moved)
    } + FigureRow("__networth", netWorth, ctx.signed(change), Words[R.string.change_from_to, ctx.money(opening), ctx.money(last.netWorth)], style = RowStyle.Total)
    // With investments, each month's change is what markets did and everything else (saving, debt paid down).
    val split = data.months.any { it.market != 0L }
    val markets = f.market
    val marketsName = Words[R.string.report_from_markets]
    val restName = Words[R.string.report_everything_else]
    val signedMoney: (Double) -> String = { ctx.signed(Math.round(it)) }
    val monthRows = data.months.mapIndexed { i, month ->
        val previous = data.months.getOrNull(i - 1)?.accounts ?: data.openingAccounts
        val changeRows = listOf(
            FigureRow("__opening", Words[R.string.report_start], ctx.money(month.netWorth - monthly[i])),
            FigureRow("__markets", marketsName, ctx.signed(month.market)),
            FigureRow("__rest", restName, ctx.signed(month.otherChange)),
            FigureRow("__networth", Words[R.string.report_end], ctx.money(month.netWorth), style = RowStyle.Total),
        )
        month.month to changeRows + shownAccounts.map { a ->
            val start = previous[a.id] ?: 0L
            val end = month.accounts[a.id] ?: 0L
            FigureRow(a.id, accountTitle(a, outsideNetWorth = true), ctx.signed(end - start),
                Words[R.string.change_from_to, ctx.money(start), ctx.money(end)], toned(end - start), amount = end, change = end - start)
        }
    }.toMap()
    return NetWorthView(listOfNotNull(
        Tile(netWorth, ctx.money(last.netWorth), Words[R.string.report_end_of, reportMonthName(last.month)]),
        Tile(Words[R.string.report_change], ctx.signed(change),
            f.netWorthChangeRate?.let { Words[R.string.report_since_began_percent, reportMonthName(first.month), signedPercent(it / 1000.0, 1)] }
                ?: Words[R.string.report_since_began, reportMonthName(first.month)],
            toned(change)),
        Tile(assets, ctx.money(last.assets)),
        // What's owed as a share of what's owned, in the Balance sheet's words.
        Tile(debts, ctx.money(last.debt), if (last.assets > 0) Words[R.string.report_of_assets, share(last.debt, last.assets)] else null),
        // The engine's share only where markets and the change went the same way: "-40% of the change" says nothing, nor does "0%".
        if (split) Tile(Words[R.string.report_from_markets], ctx.signed(markets),
            f.marketShare?.let { Words[R.string.report_share_of_change, Money.ltr("${fixed(it / 1000.0, 1)}%")] },
            if (markets < 0) Tone.Negative else Tone.Positive) else null,
    ), columnModel(Words[R.string.report_chart_net_worth], keys, listOf(
        ColumnSeries("assets", assets, 0, data.months.map { it.assets.toDouble() }),
        ColumnSeries("debts", debts, 1, data.months.map { -it.debt.toDouble() }),
    ), fmt, moneyAxis, ctx.axisUnit, line = LineOverlay(netWorth, ReportColors.LINE, data.months.map { it.netWorth.toDouble() })),
        listOf(LegendItem(assets, 0), LegendItem(debts, 1), LegendItem(netWorth, ReportColors.LINE, line = true)),
        if (split) columnModel(Words[R.string.report_chart_net_worth_change], keys, listOf(
            ColumnSeries("markets", marketsName, MARKETS_COLOR, data.months.map { it.market.toDouble() }),
            ColumnSeries("rest", restName, 0, data.months.map { it.otherChange.toDouble() }),
        ), signedMoney, moneyAxis, ctx.axisUnit)
        else columnModel(Words[R.string.report_chart_net_worth_change], keys, listOf(
            ColumnSeries("up", grew, ReportColors.DIVERGING_POSITIVE, monthly.map { max(0L, it).toDouble() }),
            ColumnSeries("down", shrank, ReportColors.DIVERGING_NEGATIVE, monthly.map { min(0L, it).toDouble() }),
        ), fmt, moneyAxis, ctx.axisUnit),
        if (split) listOf(LegendItem(marketsName, MARKETS_COLOR), LegendItem(restName, 0))
        else listOf(LegendItem(grew, ReportColors.DIVERGING_POSITIVE), LegendItem(shrank, ReportColors.DIVERGING_NEGATIVE)),
        Words[R.string.report_balances_on, startDate, endDate], rows, monthRows, portfolio?.let { performanceView(it, ctx, today) })
}

/** Markets' series beside "Everything else" in blue: amber, a pair that reads apart without relying on red and green. */
private const val MARKETS_COLOR = 3

/** An account's name in a report row, marked when it's closed (and, where it matters, left out of net worth). */
private fun accountTitle(account: ReportAccount, outsideNetWorth: Boolean = false): String {
    var title = account.name
    if (account.archived) title = Words[R.string.report_account_closed, title]
    if (outsideNetWorth && !account.inNetWorth) title = Words[R.string.report_account_not_in_net_worth, title]
    return title
}

/** The debts with loan details (mortgages and loans tracked outside the budget): the sections a loan's type puts it in. */
private val LoanSections = setOf("mortgages", "loans", "otherDebts")

/**
 * A line of the engine's Balance sheet (`balanceSheet`): an account whole, or one [part] of an
 * investment account ("kind", "cash", "accrued", "rest" or "margin"), keyed by the account's ID with
 * the part after it. Debts are what's owed, positive. No [start] where what the account held then isn't kept.
 */
@Immutable data class SheetLine(val key: String, val accountId: String, val section: String, val part: String, val asOf: String, val start: Long?, val end: Long)

/** A section's lines added up; no [start] where a line's isn't known. */
@Immutable data class SectionTotal(val section: String, val start: Long?, val end: Long)

@Immutable data class SheetSpan(val start: Long, val end: Long)

/** How long the budget's cash lasts at its spending, as the engine rounds it: in tenths of a month, in whole months, and whether it's more than ten years. */
@Immutable data class Coverage(val tenths: Long, val months: Long, val moreThanTenYears: Boolean)

/** The cash on hand: in all, the budget's own, at brokers and elsewhere, whether broker cash has a row, and how long the budget's lasts. */
@Immutable data class CashOnHand(val liquid: Long, val budget: Long, val broker: Long, val other: Long, val showBroker: Boolean, val covered: Coverage?)

/**
 * How the accounts with holdings changed, in the portfolio's figures: the accounts first valued in
 * the range (ID and day), and how far their own balances' change is from what was put in and the gain.
 */
@Immutable data class InvestmentChange(val start: Long, val put: Long, val gain: Long, val end: Long, val firstTracked: List<Pair<String, String>>,
    val balances: Long, val difference: Long)

/**
 * The engine's Balance sheet: the lines on each side and apart from net worth, the sections with a
 * line, the totals (from the accounts' balances, so splitting one never moves them), the accounts it
 * couldn't split or start, the cash, the investments' change, and the holdings listed in place of a
 * section's lines (`held`), from the [portfolio] it read.
 */
@Immutable
data class BalanceSheetData(
    val from: String, val to: String, val assets: List<SheetLine>, val debts: List<SheetLine>, val apart: List<SheetLine>,
    val assetSections: List<SectionTotal>, val debtSections: List<SectionTotal>, val totalAssets: SheetSpan, val totalDebts: SheetSpan, val netWorth: SheetSpan,
    val startUnknown: List<String>, val unsplit: List<String>, val stocksAndFunds: Long?, val crossed: Boolean,
    val cash: CashOnHand, val investments: InvestmentChange?, val held: Map<String, List<String>>, val portfolio: Portfolio?,
    /** Each account owned: what it held just before the range, with what it owed its broker then (the engine's `byAccount` start). */
    val accountStarts: Map<String, Long> = emptyMap(),
)

fun parseBalanceSheet(json: JSONObject): BalanceSheetData {
    fun lines(key: String) = json.list(key).map { SheetLine(it.str("key"), it.str("accountId"), it.str("section"), it.str("part"), it.str("asOf"), it.long("start"), it.optLong("end")) }
    val sections = json.optJSONObject("sections") ?: JSONObject()
    fun totals(key: String) = sections.list(key).map { SectionTotal(it.str("section"), it.long("start"), it.optLong("end")) }
    val totals = json.optJSONObject("totals") ?: JSONObject()
    fun span(key: String) = totals.optJSONObject(key).let { SheetSpan(it?.optLong("start") ?: 0, it?.optLong("end") ?: 0) }
    val cash = json.optJSONObject("cash") ?: JSONObject()
    val held = json.optJSONObject("held") ?: JSONObject()
    return BalanceSheetData(json.str("from"), json.str("to"), lines("assets"), lines("debts"), lines("apart"), totals("assets"), totals("debts"),
        span("assets"), span("debts"), span("netWorth"), json.strings("startUnknown"), json.strings("unsplit"), json.long("stocksAndFunds"), json.optBoolean("crossed"),
        CashOnHand(cash.optLong("liquid"), cash.optLong("budget"), cash.optLong("broker"), cash.optLong("other"), cash.optBoolean("showBroker"),
            cash.optJSONObject("covered")?.let { Coverage(it.optLong("tenths"), it.optLong("months"), it.optBoolean("moreThanTenYears")) }),
        json.optJSONObject("investments")?.let { i ->
            InvestmentChange(i.optLong("start"), i.optLong("put"), i.optLong("gain"), i.optLong("end"), i.list("firstTracked").map { it.str("accountId") to it.str("joined") },
                i.optLong("balances"), i.optLong("difference"))
        },
        held.keys().asSequence().associateWith { held.strings(it) }, json.optJSONObject("portfolio")?.let(::parsePortfolio),
        json.list("byAccount").associate { it.str("accountId") to it.optLong("start") })
}

/** The Balance sheet from the engine's [sheet]. */
fun balanceSheetView(sheet: BalanceSheetData, ctx: ReportBudget, today: LocalDate = LocalDate.now()): BalanceSheetView {
    val portfolio = sheet.portfolio
    val totalAssets = sheet.totalAssets.end
    val totalDebts = sheet.totalDebts.end
    fun titleOf(id: String) = ctx.accountsById[id]?.let { accountTitle(it) } ?: ctx.accountName(id)
    // A line whose start isn't known says only its share of what's owned, or of what's owed.
    fun subtitle(start: Long?, end: Long, of: Long?, owed: Boolean = false): String {
        if (start == null && of != null) return Words[if (owed) R.string.report_of_liabilities else R.string.report_of_assets, share(end, of)]
        val from = start?.let { ctx.money(it) } ?: "—"
        val change = start?.let { ctx.money(end - it) } ?: "—"
        return if (of != null) Words[R.string.report_sheet_subtitle_share, from, change, share(end, of)] else Words[R.string.report_sheet_subtitle, from, change]
    }
    // A part's name: the account's, or what of it the part is. What's left over is the move since the prices' day,
    // unless nothing at the end says what's in the account at all.
    val bare = sheet.assets.groupBy { it.accountId }.filterValues { parts -> parts.all { it.part == "rest" || it.end == 0L } }.keys
    fun lineTitle(l: SheetLine): String {
        val name = titleOf(l.accountId)
        return when (l.part) {
            "cash" -> Words[R.string.report_cash_at, Money.own(name)]
            "accrued" -> Words[R.string.report_accrued_at, Money.own(name)]
            "margin" -> Words[R.string.report_margin_at, Money.own(name)]
            "rest" -> if (l.accountId in bare) name else Money.joined(listOf(name, Words[R.string.report_since_prices, Money.date(l.asOf)]))
            else -> name
        }
    }
    // Ending this month, what's held is today's: each investment section the engine says can lists the holdings themselves, merged across the accounts.
    val current = portfolio != null && sheet.to == YearMonth.from(today).toString()
    val holdingsIn: Map<String, List<MergedHolding>> = if (!current) emptyMap() else {
        val byKey = portfolio.holdings.associateBy { it.key }
        sheet.held.mapValues { (_, keys) -> keys.mapNotNull(byKey::get) }
    }
    val several = (portfolio?.accounts?.size ?: 0) >= 2
    fun holdingRow(section: String, i: Int, h: MergedHolding, fold: String?): FigureRow {
        val title = h.name.ifEmpty { h.symbol }
        // The section already says a holding of no known kind is among Other investments.
        val what = if (h.group in KindSections) h.instrument.ifEmpty { h.one }.ifEmpty { null }?.let(HoldingsPage::instrumentName) else null
        val line = Money.joined(listOfNotNull(what, HoldingsPage.shownSymbol(h.symbol, title)?.let { Money.ltr(it) },
            HoldingsPage.ownAmount(h.amount, h.currency, ctx.currency), if (several) accountNames(h.accounts, ctx).ifEmpty { null } else null))
        return FigureRow("held:$section:$i:${h.key}", title, ctx.money(h.value), line.ifEmpty { null }, style = RowStyle.Child, fold = fold, security = h.key,
            amount = h.value)
    }
    // Cash at a broker in more than the budget's currency says how much of each it is.
    val cashOf = if (!current) emptyMap() else portfolio.accounts.associate { it.accountId to it.cash }
    fun partSubtitle(l: SheetLine, of: Long, owed: Boolean): String {
        val cash = if (l.part == "cash" || l.part == "margin") cashOf[l.accountId].orEmpty() else emptyList()
        val currencies = if (cash.none { !it.currency.trim().equals(ctx.currency, ignoreCase = true) }) null
            else Money.joined(cash.mapNotNull { c -> c.amount?.let { HoldingsPage.amountIn(it, c.currency) } }).ifEmpty { null }
        return listOfNotNull(currencies, subtitle(l.start, l.end, of, owed)).joinToString("\n")
    }
    val notes = buildList {
        // With what each was worth then: the totals have it, and no line by type does.
        if (sheet.startUnknown.isNotEmpty()) add(Words[R.string.report_sheet_start_unknown, sheet.startUnknown.joinToString(Words[R.string.list_separator]) { id ->
            Money.own(ctx.accountName(id)) + (sheet.accountStarts[id]?.let { " (${ctx.money(it)})" } ?: "")
        }])
        if (sheet.unsplit.isNotEmpty()) add(Words[R.string.report_sheet_unsplit, accountNames(sheet.unsplit, ctx)])
        // Where a source started or stopped telling funds from stocks, their starts aren't shown apart: what they did together is.
        sheet.stocksAndFunds?.takeIf { it != 0L }?.let { change ->
            add(Words[if (change > 0) R.string.stocks_and_funds_together_rose_amount else R.string.stocks_and_funds_together_fell_amount, ctx.money(abs(change))])
        }
    }
    val netWorth = Words[R.string.net_worth]
    val net = sheet.netWorth
    val statement = buildList {
        fun part(key: String, title: String, sections: List<SectionTotal>, lines: List<SheetLine>, totalLabel: String, total: SheetSpan, notes: List<String> = emptyList()) {
            add(FigureRow("h:$key", title, style = RowStyle.Section))
            val owed = key == "Liabilities"
            sections.forEach { s ->
                add(FigureRow("s:$key:${s.section}", sectionLabel(s.section), ctx.money(s.end), subtitle(s.start, s.end, total.end, owed), style = RowStyle.Group,
                    amount = s.end, change = s.start?.let { s.end - it }))
                // The holdings stand in for the accounts' lines of their kind; nine or more fold to six.
                val holdings = holdingsIn[s.section]
                if (holdings != null) {
                    val fold = "sheet:${s.section}".takeIf { folds(holdings.size) }
                    holdings.forEachIndexed { i, h -> add(holdingRow(s.section, i, h, if (fold != null && i >= FOLD_ROWS) fold else null)) }
                    if (fold != null) add(FigureRow("more:${s.section}", Words[R.string.show_all_count, Money.count(holdings.size.toLong())], style = RowStyle.More, expand = fold))
                }
                lines.filter { it.section == s.section && (holdings == null || it.part != "kind") }.forEach { l ->
                    add(FigureRow("a:${l.key}", lineTitle(l), ctx.money(l.end), partSubtitle(l, total.end, owed), style = RowStyle.Child, amount = l.end, change = l.start?.let { l.end - it }))
                }
            }
            if (lines.isEmpty()) add(FigureRow("n:$key", Words[R.string.filter_none], style = RowStyle.Muted))
            add(FigureRow("t:$key", totalLabel, ctx.money(total.end), subtitle(total.start, total.end, null), style = RowStyle.Total))
            notes.forEachIndexed { i, text -> add(FigureRow("note:$key:$i", text, style = RowStyle.Note)) }
        }
        part("Assets", Words[R.string.report_assets], sheet.assetSections, sheet.assets, Words[R.string.report_total_assets], sheet.totalAssets, notes)
        part("Liabilities", Words[R.string.report_debts], sheet.debtSections, sheet.debts, Words[R.string.report_total_liabilities], sheet.totalDebts)
        add(FigureRow("__net", netWorth, ctx.money(net.end), subtitle(net.start, net.end, null), if (net.end < 0) Tone.Negative else Tone.None, RowStyle.Net))
        if (sheet.apart.isNotEmpty()) {
            add(FigureRow("h:apart", Words[R.string.report_not_counted], style = RowStyle.Section))
            // Under their own heading, not a group's: rows of their own, not a group's.
            sheet.apart.forEach { l ->
                add(FigureRow("x:${l.accountId}", "${Money.own(ctx.accountName(l.accountId))} · ${sectionLabel(l.section).lowercase(Locale.ROOT)}", ctx.money(l.end),
                    subtitle(l.start, l.end, null), amount = l.end, change = l.start?.let { l.end - it }))
            }
        }
    }
    // The cash on hand, part by part: cash at a broker only where there are investments to hold it, the rest only where there's some.
    val c = sheet.cash
    val cash = SheetCash(ctx.money(c.liquid), listOfNotNull(
        FigureRow("cash:budget", Words[R.string.inspect_budget_cash], ctx.money(c.budget)),
        if (c.showBroker) FigureRow("cash:broker", Words[R.string.inspect_broker_cash], ctx.money(c.broker)) else null,
        if (c.other != 0L) FigureRow("cash:other", Words[R.string.report_other_cash], ctx.money(c.other)) else null,
    ), cashCoverage(c.covered))
    val change = sheet.investments
    // Start, money put in and the gain, adding up to the value as a statement's total does, in the Performance report's words.
    val changeRows = change?.let { t ->
        listOf(FigureRow("start", Words[R.string.report_start], ctx.money(t.start)), FigureRow("put", Words[R.string.ibkr_money_put_in], ctx.signed(t.put)),
            FigureRow("gain", Words[R.string.ibkr_gain], ctx.signed(t.gain), tone = toned(t.gain)),
            FigureRow("end", Words[R.string.report_end], ctx.money(t.end), style = RowStyle.Total))
    }.orEmpty()
    // What the figures don't say by themselves, in one footnote: accounts first valued during the period (their value
    // then counts as money put in), and where the accounts' balances moved by other than the investments' figures.
    val changeNote = change?.let { t ->
        listOfNotNull(
            if (t.firstTracked.isEmpty()) null else Words[R.string.report_change_first_tracked,
                // Each "name (date)" kept on one line.
                t.firstTracked.joinToString(Words[R.string.list_separator]) { (id, day) -> Words[R.string.report_account_on_date, Money.own(ctx.accountName(id)), Money.date(day)].replace(' ', '\u00A0') }],
            if (t.difference != 0L) Words[R.string.report_change_ledger, ctx.signed(t.balances), ctx.signed(t.difference)] else null,
        ).joinToString(" ").ifEmpty { null }
    }
    // By account: each account owned with its parts under it, cash first, then its kinds of holding, income to come and what's left.
    val owned = sheet.assets.groupBy { it.accountId }
    fun rank(l: SheetLine) = when (l.part) {
        "cash" -> 0
        "kind" -> 1 + KindSections.indexOf(l.section).let { if (it < 0) KindSections.size else it }
        "accrued" -> KindSections.size + 2
        "rest" -> KindSections.size + 3
        else -> -1
    }
    val byAccount = buildList {
        add(statement.first())
        val positions = holdingsIn.flatMap { (section, holdings) -> holdings.flatMap { h ->
            h.positions.map { position -> (position.accountId to section) to (h to position) }
        } }.groupBy({ it.first }, { it.second })
        for ((id, parts) in owned) {
            val end = parts.sumOf { it.end }
            val start = sheet.accountStarts[id]
            add(FigureRow("group:$id", titleOf(id), ctx.money(end), subtitle(start, end, totalAssets), style = RowStyle.Group, amount = end, change = start?.let { end - it }))
            val children = parts.sortedBy(::rank).flatMap { piece ->
                val matches = if (piece.part == "kind") positions[id to piece.section].orEmpty() else emptyList()
                if (matches.isEmpty()) listOf(FigureRow("a:${piece.key}", sectionLabel(piece.section), ctx.money(piece.end),
                    partSubtitle(piece, totalAssets, false), style = RowStyle.Child, amount = piece.end, change = piece.start?.let { piece.end - it }))
                else matches.mapIndexed { i, (h, position) ->
                    FigureRow("position:$id:$i:" + h.key, h.name.ifEmpty { h.symbol }, ctx.money(position.value), h.symbol, style = RowStyle.Child,
                        security = h.key, positionAccount = id, amount = position.value)
                }
            }
            val fold = "account:$id"
            children.forEachIndexed { i, child -> add(if (folds(children.size) && i >= FOLD_ROWS) child.copy(fold = fold) else child) }
            if (folds(children.size)) add(FigureRow("more:$id", Words[R.string.show_all_count, Money.count(children.size.toLong())], style = RowStyle.More, expand = fold))
        }
        addAll(statement.dropWhile { it.style != RowStyle.Total })
    }
    val bars = sheetBars(sheet.assetSections.associate { "s:Assets:${it.section}" to it.end }) +
        sheetBars(sheet.debtSections.associate { "s:Liabilities:${it.section}" to it.end }) +
        sheetBars(owned.mapKeys { (id, _) -> "group:$id" }.mapValues { (_, parts) -> parts.sumOf { it.end } })
    return BalanceSheetView(listOf(
        Tile(netWorth, ctx.money(net.end), Words[R.string.report_in_this_period, ctx.signed(net.end - net.start)], if (net.end < 0) Tone.Negative else Tone.None),
        Tile(Words[R.string.report_total_assets], ctx.money(totalAssets)),
        // What's owed as a share of what's owned (the debt-to-assets ratio), where anything is owned.
        Tile(Words[R.string.report_total_liabilities], ctx.money(totalDebts), if (totalAssets > 0) Words[R.string.report_of_assets, share(totalDebts, totalAssets)] else null),
    ),
        Words[R.string.report_balances_on, Money.date(firstDay(sheet.from)), Money.date(lastDay(sheet.to))], statement,
        Words[R.string.report_sheet_help, reportMonthName(sheet.from), reportMonthName(sheet.to)] + (if (sheet.crossed) " " + Words[R.string.report_sheet_help_sides] else ""),
        if (current) securityDetails(portfolio, ctx, totalAssets) else emptyMap(), portfolio?.let { performanceView(it, ctx, today) },
        changeRows, bars, byAccount, change?.let { ctx.signed(it.end - it.start) }.orEmpty(), changeNote, cash,
        sheet.debts.filter { it.part == "whole" && it.section in LoanSections }.associate { "a:${it.key}" to it.accountId })
}

/** Accounts that can be charted: the report's, in the budget's order, closed ones only if they held money (the engine's `idle`). */
fun balanceAccounts(data: ReportData, ctx: ReportBudget): List<ReportAccount> =
    data.figures.accountsRange.filter { !it.idle }.mapNotNull { ctx.accountsById[it.accountId] }

/** The five largest balances, each with its own colour slot. */
fun defaultChartAccounts(data: ReportData, eligible: List<ReportAccount>): Map<String, Int> {
    val ends = data.figures.accountsRange.associate { it.accountId to it.end }
    val biggest = eligible.sortedByDescending { abs(ends[it.id] ?: 0L) }.take(5).map { it.id }.toSet()
    return eligible.filter { it.id in biggest }.mapIndexed { i, a -> a.id to i }.toMap()
}

/** Adds an account to the chart in the first free colour slot (of eight), or takes it off. */
fun toggleChartAccount(chosen: Map<String, Int>, eligible: List<ReportAccount>, id: String): Map<String, Int> {
    if (id in chosen) return chosen - id
    val used = eligible.filter { it.id in chosen }.mapNotNull { chosen[it.id] }.toSet()
    val slot = (0..7).firstOrNull { it !in used } ?: return chosen
    return chosen + (id to slot)
}

fun balancesView(data: ReportData, ctx: ReportBudget, picked: Map<String, Int>?): BalancesView {
    val keys = data.months.map { it.month }
    val last = data.months.last()
    val eligible = balanceAccounts(data, ctx)
    val chosen = picked ?: defaultChartAccounts(data, eligible)
    val shown = eligible.filter { it.id in chosen }
    fun values(id: String) = data.months.map { it.accounts[id] ?: 0L }
    val ranges = data.figures.accountsRange.associateBy { it.accountId }
    val stats = eligible.mapNotNull { a -> ranges[a.id]?.let { a to it } }
    val mover = data.figures.biggestMover?.let { id -> stats.firstOrNull { it.first.id == id } }
    val fmt: (Double) -> String = { ctx.money(it) }
    val chart = if (shown.isEmpty()) null else linesModel(Words[R.string.report_chart_balances], keys,
        shown.map { a -> LineSeries(a.id, a.name, chosen[a.id] ?: 0, values(a.id).map { it.toDouble() }) }, fmt, moneyAxis, ctx.axisUnit)
    return BalancesView(listOf(
        Tile(Words[R.string.report_on_the_chart], Words[R.string.report_x_of_y, "${shown.size}", "${eligible.size}"], Words[R.string.report_up_to_8]),
        Tile(Words[R.string.report_their_balance_now], ctx.money(shown.sumOf { last.accounts[it.id] ?: 0L })),
        Tile(Words[R.string.report_biggest_change], mover?.first?.name ?: "—", mover?.let { Words[R.string.report_change_since_began, ctx.signed(it.second.change), reportMonthName(keys.first())] }),
    ), eligible.map { a -> AccountChip(a.id, a.name, chosen[a.id].takeIf { a.id in chosen }, a.id in chosen || shown.size < 8) }, chosen, chart,
        shown.map { LegendItem(it.name, chosen[it.id] ?: 0, line = true) },
        stats.map { (account, s) ->
            FigureRow(account.id, accountTitle(account), ctx.money(s.end),
                Words[R.string.report_balance_stats, ctx.money(s.start), ctx.money(s.change), ctx.money(s.low), ctx.money(s.high)],
                if (s.change < 0) Tone.Negative else Tone.None)
        })
}

fun ageView(data: ReportData): AgeView {
    val keys = data.months.map { it.month }
    val values = keys.map { data.ageOfMoneyByMonth[it] }
    val f = data.figures
    val delta = f.cashAgeChange
    val cashAge = Words[R.string.report_cash_age]
    return AgeView(listOf(
        Tile(cashAge, daysText(data.ageOfMoney)),
        Tile(Words[R.string.report_change], if (delta != null) Words.count(R.plurals.report_days_change, abs(delta), Money.ltr("${if (delta >= 0) "+" else ""}$delta")) else "—",
            if (delta != null) Words[R.string.report_over_these_months] else null,
            if (delta != null) (if (delta >= 0) Tone.Positive else Tone.Negative) else Tone.None),
        Tile(Words[R.string.report_highest], f.cashAgeHighest?.let(::daysText) ?: "—"),
        Tile(Words[R.string.report_lowest], f.cashAgeLowest?.let(::daysText) ?: "—"),
    ), linesModel(Words[R.string.report_chart_cash_age], keys, listOf(LineSeries("line", cashAge, 0, values.map { it?.toDouble() })),
        { Words.count(R.plurals.report_days_value, Math.round(it)) }, { Words[R.string.report_days_axis, jsNumber(it)] }, null),
        keys.mapIndexed { i, m ->
            val prior = values.getOrNull(i - 1)
            val delta = if (prior != null) values[i]?.minus(prior) else null
            FigureRow(m, reportMonthName(m, short = true), values[i]?.toString() ?: "—",
                delta?.let { Words[R.string.report_age_change, Money.ltr("${if (it > 0) "+" else ""}$it")] })
        })
}

// ---------- Investments ----------
// The engine's `investmentsReport` (investment_stats.rs `portfolio`): every account with holdings
// together, over the report's range. Nothing is worked out again here; the figures are only laid out.

/** The whole portfolio over the range. A rate that can't be known is null; [yearly] is there for ranges over a year. */
@Immutable
data class PortfolioTotal(
    val start: Long, val end: Long, val put: Long, val gain: Long, val rate: Double?, val yearly: Double?, val days: Long,
    /** Gains taken by selling in the range, where a statement lists its trades; none where no account's does. */
    val realised: Long? = null,
)

/**
 * A month of the range: the accounts' value at its end, what markets did and what was put in, and each account's value;
 * [putIn] is the money put in by its end (the value before the range and every month's [put] so far), [cumulativeGain] the gain so far.
 */
@Immutable data class PortfolioMonth(val month: String, val value: Long, val gain: Long, val put: Long, val byAccount: Map<String, Long>, val realised: Long? = null,
    val rate: Double? = null, val split: Map<String, MonthSplit> = emptyMap(), val putIn: Long = 0, val cumulativeGain: Long = 0)

@Immutable data class MonthSplit(val start: Long, val put: Long, val gain: Long)
/** What one account holds of a holding: [rate] its gain over what it cost, [share] its value's share of the positive whole (0 at or below zero), as the engine works them out. */
@Immutable data class PositionInfo(val accountId: String, val date: String, val value: Long, val currency: String, val amount: String?, val cost: Long?, val gain: Long?,
    val rate: Double? = null, val share: Double = 0.0)
@Immutable data class PayoutInfo(val accountId: String, val month: String, val dividends: Long, val tax: Long)

@Immutable
data class PortfolioAccount(
    val accountId: String, val source: String, val asOf: String, val joined: String,
    val start: Long, val end: Long, val put: Long, val gain: Long, val rate: Double?, val estimatedDays: Int, val missing: List<String>,
    /** Valued only when it's updated (every source but Interactive Brokers), so a gain lands in the month of the next update. */
    val sparse: Boolean,
    val realised: Long? = null,
    /** Today's cash by currency. */
    val cash: List<CashAmount> = emptyList(),
)

/**
 * A part of a whole: its net [value], its pieces above zero added up ([positive]) and their [share] of all the pieces above zero;
 * [amount] is a currency's own amount, where every part of it is known; [parentShare] a type's share of its own kind ([parent]).
 */
@Immutable data class SharePart(val key: String, val value: Long, val share: Double, val amount: String? = null, val parent: String? = null, val positive: Long = 0,
    val parentShare: Double? = null)

/** An account's cash in one currency: its own amount, and its value in the budget's. */
@Immutable data class CashAmount(val currency: String, val amount: String?, val value: Long)

/** Today's holdings across the accounts, whatever the range. */
@Immutable
data class Component(val accountId: String, val kind: String, val instrument: String, val currency: String, val value: Long)

/** An account's ledger balance beside its statement's value; [difference] is what the ledger has beyond the statement and the transfers [moved] since. */
@Immutable data class Reconciliation(val accountId: String, val asOf: String, val statement: Long, val ledger: Long, val moved: Long, val difference: Long = 0)

@Immutable
data class Allocation(
    val asOf: String, val total: Long, val count: Int, val cash: Long, val cost: Long?, val unrealised: Long?, val unrealisedRate: Double?,
    val largestShare: Double?, val topFiveShare: Double?, val byAccount: List<SharePart>, val byCurrency: List<SharePart>,
    val components: List<Component> = emptyList(), val byInstrument: List<SharePart> = emptyList(), val net: Long = 0, val balance: Long = 0, val positiveTotal: Long = 0,
    val balanceOn: String = "", val reconcile: List<Reconciliation> = emptyList(),
    /** By kind as the reports show it: holdings no source said the kind of together as "Other investments", largest first. */
    val kinds: List<SharePart> = emptyList(),
    /** Cash's pieces above zero as a share of [positiveTotal]; none when nothing is above zero. [difference] is [balance] less [net]. */
    val cashShare: Double? = null, val difference: Long = 0,
)

/** One holding, merged across the accounts that hold it. */
@Immutable
data class MergedHolding(
    val key: String, val symbol: String, val name: String, val group: String, val one: String, val currency: String, val value: Long,
    val cost: Long?, val gain: Long?, val rate: Double?, val share: Double?, val accounts: List<String>,
    /** What it is ("ETF", "Put option"), and what it's worth in its own currency; empty and none until the next sync names them. */
    val instrument: String = "", val amount: String? = null, val positions: List<PositionInfo> = emptyList(),
)

/** A month's income and costs; [commissions] on trades only where a statement lists its trades by month. */
@Immutable data class IncomeMonth(val month: String, val dividends: Long, val interest: Long, val tax: Long, val fees: Long, val other: Long, val commissions: Long? = null)
/** What one holding paid in a month, across the accounts that had it. */
@Immutable data class HoldingMonth(val month: String, val dividends: Long, val tax: Long, val yield: Double?)
/**
 * The dividends one holding paid in the range and the tax withheld from them; [value] is what it's worth today, where still held.
 * [byMonth] is its payments added up month by month, in month order.
 */
@Immutable data class HoldingIncome(val key: String, val symbol: String, val name: String, val dividends: Long, val tax: Long, val value: Long?, val yield: Double?,
    val payments: List<PayoutInfo> = emptyList(), val byMonth: List<HoldingMonth> = emptyList())
@Immutable data class Commission(val accountId: String, val from: String, val to: String, val amount: Long)
/**
 * One account's income and costs over the range, as the totals have them. [commissions] are its
 * trades' in the range: by month where its statement lists them, else the statement's one figure, else none.
 * [earned] is dividends and interest; [costs] tax, fees and the commissions its months list (a statement's
 * one figure is left out, as in the totals); [net] all of it with other.
 */
@Immutable
data class AccountIncome(val accountId: String, val dividends: Long, val interest: Long, val tax: Long, val fees: Long, val other: Long, val commissions: Long? = null,
    val untied: Long = 0, val incomeReported: Boolean = true, val earned: Long = 0, val costs: Long = 0, val net: Long = 0)

/** What the accounts earned and were charged: received is positive, paid is negative. */
@Immutable
data class PortfolioIncome(
    val months: List<IncomeMonth>, val dividends: Long, val interest: Long, val tax: Long, val fees: Long, val other: Long, val yield: Double?,
    val commissions: List<Commission>, val reporting: List<String>, val silent: List<String>,
    /** The totals by account: one row for each account that reports income, adding up to them. */
    val byAccount: List<AccountIncome> = emptyList(),
    /** Dividends by holding, largest first, where a statement names the holding that paid. */
    val byHolding: List<HoldingIncome> = emptyList(),
    /**
     * Dividends and interest; tax, fees and [commissionsByMonth] (a statement's one figure, [commissions], has its own
     * dates and is left out); and all of it with other. [commissionsByMonth] is none where no month lists any.
     */
    val earned: Long = 0, val costs: Long = 0, val net: Long = 0, val commissionsByMonth: Long? = null,
)

@Immutable
data class Portfolio(
    val from: String, val to: String, val total: PortfolioTotal, val months: List<PortfolioMonth>, val accounts: List<PortfolioAccount>,
    val allocation: Allocation, val holdings: List<MergedHolding>, val income: PortfolioIncome,
    /** Open investment accounts nothing fills: they have a balance, and no known gain. */
    val unfilled: List<String>,
    val depositValues: Map<String, Long> = emptyMap(),
    val depositGain: Long? = null,
    /** The certificates' own report, for the accounts asked about that hold any ([depositsPart]). */
    val deposits: JSONObject? = null,
)

private fun JSONObject.amount(key: String): Long? = if (isNull(key)) null else optLong(key)
private fun JSONObject.fraction(key: String): Double? = if (isNull(key)) null else optDouble(key).takeIf { !it.isNaN() }
/** A decimal the engine writes as text ("61476.00"), or none. */
private fun JSONObject.decimal(key: String): String? = if (isNull(key)) null else optString(key).trim().ifEmpty { null }
private fun JSONObject.strings(key: String): List<String> = optJSONArray(key)?.let { a -> (0 until a.length()).map { a.optString(it) } }.orEmpty()

fun parsePortfolio(json: JSONObject): Portfolio {
    fun shares(o: JSONObject, key: String) = o.list(key).map {
        SharePart(it.str("key"), it.optLong("value"), it.fraction("share") ?: 0.0, it.decimal("amount"), it.str("parent").ifEmpty { null }, it.optLong("positive"),
            it.fraction("parentShare"))
    }
    val total = json.optJSONObject("total") ?: JSONObject()
    val allocation = json.optJSONObject("allocation") ?: JSONObject()
    val income = json.optJSONObject("income") ?: JSONObject()
    return Portfolio(
        json.str("from"), json.str("to"),
        PortfolioTotal(total.optLong("start"), total.optLong("end"), total.optLong("put"), total.optLong("gain"), total.fraction("rate"), total.fraction("yearly"), total.optLong("days"), total.amount("realised")),
        json.list("months").map { PortfolioMonth(it.str("month"), it.optLong("value"), it.optLong("gain"), it.optLong("put"), it.optJSONObject("byAccount").amounts(), it.amount("realised"),
            it.fraction("rate"), it.optJSONObject("split")?.let { split ->
                split.keys().asSequence().mapNotNull { id -> split.optJSONObject(id)?.let { r ->
                    id to MonthSplit(r.optLong("start"), r.optLong("put"), r.optLong("gain"))
                } }.toMap()
            }.orEmpty(), it.optLong("putIn"), it.optLong("cumulativeGain")) },
        json.list("accounts").map { a ->
            PortfolioAccount(a.str("accountId"), a.str("source"), a.str("asOf"), a.str("joined"), a.optLong("start"), a.optLong("end"), a.optLong("put"),
                a.optLong("gain"), a.fraction("rate"), a.optInt("estimatedDays"), a.strings("missing"), a.optBoolean("sparse"), a.amount("realised"),
                a.list("cash").map { CashAmount(it.str("currency"), it.decimal("amount"), it.optLong("value")) })
        },
        Allocation(allocation.str("asOf"), allocation.optLong("total"), allocation.optInt("count"), allocation.optLong("cash"),
            allocation.amount("cost"), allocation.amount("unrealised"), allocation.fraction("unrealisedRate"), allocation.fraction("largestShare"), allocation.fraction("topFiveShare"),
            shares(allocation, "byAccount"), shares(allocation, "byCurrency"),
            allocation.list("components").map { c -> Component(c.str("accountId"), c.str("kind"), c.str("instrument"), c.str("currency"), c.optLong("value")) },
            shares(allocation, "byInstrument"),
            allocation.optLong("net"), allocation.optLong("balance"), allocation.optLong("positiveTotal"), allocation.str("balanceOn"),
            allocation.list("reconcile").map { r -> Reconciliation(r.str("accountId"), r.str("asOf"), r.optLong("statement"), r.optLong("ledger"), r.optLong("moved"), r.optLong("difference")) },
            shares(allocation, "kinds"), allocation.fraction("cashShare"), allocation.optLong("difference")),
        json.list("holdings").map { h ->
            MergedHolding(h.str("key"), h.str("symbol"), h.str("name"), h.str("group"), h.str("one"), h.str("currency"), h.optLong("value"),
                h.amount("cost"), h.amount("gain"), h.fraction("rate"), h.fraction("share"), h.strings("accounts"), h.str("instrument").trim(), h.decimal("amount"),
                h.list("byAccount").map { r -> PositionInfo(r.str("accountId"), r.str("asOf"), r.optLong("value"), r.str("currency"),
                    r.decimal("amount"), r.amount("cost"), r.amount("gain"), r.fraction("rate"), r.fraction("share") ?: 0.0) })
        },
        PortfolioIncome(income.list("months").map { IncomeMonth(it.str("month"), it.optLong("dividends"), it.optLong("interest"), it.optLong("tax"), it.optLong("fees"), it.optLong("other"), it.amount("commissions")) },
            income.optLong("dividends"), income.optLong("interest"), income.optLong("tax"), income.optLong("fees"), income.optLong("other"), income.fraction("yield"),
            income.list("commissions").map { Commission(it.str("accountId"), it.str("from"), it.str("to"), it.optLong("amount")) },
            income.strings("reporting"), income.strings("silent"),
            income.list("byAccount").map { AccountIncome(it.str("accountId"), it.optLong("dividends"), it.optLong("interest"), it.optLong("tax"), it.optLong("fees"), it.optLong("other"),
                it.amount("commissions"), it.optLong("untied"), it.optBoolean("incomeReported", true), it.optLong("earned"), it.optLong("costs"), it.optLong("net")) },
            income.list("byHolding").map { HoldingIncome(it.str("key"), it.str("symbol"), it.str("name"), it.optLong("dividends"), it.optLong("tax"), it.amount("value"), it.fraction("yield"),
                it.list("payments").map { r -> PayoutInfo(r.str("accountId"), r.str("month"), r.optLong("dividends"), r.optLong("tax")) },
                it.list("byMonth").map { r -> HoldingMonth(r.str("month"), r.optLong("dividends"), r.optLong("tax"), r.fraction("yield")) }) },
            income.optLong("earned"), income.optLong("costs"), income.optLong("net"), income.amount("commissionsByMonth")),
        json.strings("unfilled"),
        json.optJSONObject("termDeposits")?.list("months")?.associate { it.str("month") to it.optLong("balance") }.orEmpty(),
        json.optJSONObject("termDeposits")?.optJSONObject("totals")?.optLong("gain"),
        json.optJSONObject("termDeposits"),
    )
}

/**
 * One holding, or one account, as a row: a tile in its colour with a few letters, its name over a
 * line of its own, its value over its gain and return, and a bar of its share. [open] is the
 * account whose Holdings page the row opens.
 */
@Immutable
data class HoldingRowModel(
    val key: String, val name: String, val line: String?, val value: String, val gain: String?, val rate: String?, val sign: Long,
    val share: String?, val bar: Float, val color: Int, val mark: String?, val open: String? = null, val detail: SecurityInfo? = null,
    /**
     * The part of a ring the row is in, by what the ring is drawn by ("kind", "type", "currency"),
     * under the same keys as the ring's slices, so picking a slice finds its rows.
     */
    val groups: Map<String, String> = emptyMap(),
    /** Its value and return as numbers, for putting a list in order ([orderedHoldings]); its gain is [sign]. */
    val amount: Long = 0, val rateValue: Double? = null,
)

/** The rows a part of a ring stands for, by what the ring is drawn by ([HoldingRowModel.groups]); every row while none is picked. */
fun List<HoldingRowModel>.inPart(by: String, part: String?): List<HoldingRowModel> = if (part == null) this else filter { it.groups[by] == part }

/**
 * The holdings a part of the Allocation ring stands for; all of them while none is picked. By
 * account, each holding the account has, at what the account holds of it.
 */
fun AllocationView.holdingsIn(part: String?): List<HoldingRowModel> = when {
    part == null -> holdings
    by == "account" -> accountHoldings[part].orEmpty()
    else -> holdings.inPart(by, part)
}

/** A note under a report. [setUp] offers the way to keep an account up to date: its id, or empty for the Investments page. */
@Immutable data class ReportNote(val key: String, val text: String, val setUp: String? = null)

@Immutable
data class PerformanceView(
    val tiles: List<Tile>, val value: ColumnModel, val valueLegend: List<LegendItem>, val gains: ColumnModel?, val accounts: List<HoldingRowModel>, val notes: List<ReportNote>,
    val monthRows: Map<String, List<HoldingRowModel>> = emptyMap(), val cumulative: LinesModel? = null, val returns: LinesModel? = null,
    /** The certificates among the report's accounts, which its own figures leave out. */
    val deposits: DepositsPart? = null,
) : ReportView { override val id get() = "performance" }

@Immutable
data class AllocationView(
    val tiles: List<Tile>, val asOf: String, val by: String, val slices: List<SliceModel>, val centerValue: String, val centerLabel: String, val bars: List<BarRowModel>,
    val holdingsAside: String, val onCost: String?, val holdings: List<HoldingRowModel>, val prices: List<FigureRow>, val notes: List<ReportNote>,
    val securities: Map<String, SecurityInfo> = emptyMap(),
    val accountHoldings: Map<String, List<HoldingRowModel>> = emptyMap(),
    val hasType: Boolean = false,
    val ofParent: Map<String, String> = emptyMap(),
    val deposits: DepositsPart? = null,
) : ReportView { override val id get() = "allocation" }

@Immutable
data class InvestIncomeView(
    val tiles: List<Tile>, val chart: ColumnModel?, val legend: List<LegendItem>, val dates: String, val lines: List<FigureRow>, val notes: List<ReportNote>,
    /** Each account's part of the totals, when more than one reports income: its row, then its commissions. */
    val accounts: List<FigureRow> = emptyList(),
    /** The dividends each holding paid, largest first, with the tax withheld from them. */
    val holdings: List<FigureRow> = emptyList(),
    val securities: Map<String, SecurityInfo> = emptyMap(),
    val monthRows: Map<String, List<FigureRow>> = emptyMap(),
    val deposits: DepositsPart? = null,
) : ReportView { override val id get() = "investIncome" }

/**
 * A holding's details page: its name, [what] it is ("AAPL · Stock"), its [value] and the day its
 * price is from ([asOf]), its tile's letters and colour as its row has them, its [facts] (each a
 * figure with its name and a note), what each account holds of it, and the dividends it paid.
 */
@Immutable
data class SecurityInfo(
    val title: String, val kind: String, val type: String, val currency: String, val facts: List<FigureRow>,
    val positions: List<FigureRow>, val payments: List<FigureRow>,
    val what: String = "", val value: String = "", val asOf: String? = null, val mark: String? = null, val color: Int = 0,
    /** A line under its value: what it's worth in its own currency, or its share of the account. */
    val note: String? = null,
    val factsByAccount: Map<String, List<FigureRow>> = emptyMap(),
    val datesByAccount: Map<String, String> = emptyMap(),
)

/**
 * A holding's figures as its page lists them: its gain over what it cost, with that as a return,
 * and its share of the whole, [shareLabel] saying which whole.
 */
internal fun holdingFacts(gain: Long?, cost: Long?, rate: Double?, shareLabel: String?, share: String?, money: (Long) -> String, signed: (Long) -> String): List<FigureRow> = buildList {
    val onCost = if (rate != null && cost != null) Words[R.string.ibkr_rate_on_cost, percentText(rate, true), money(cost)] else cost?.let { Words[R.string.holdings_cost_label] + " " + money(it) }
    if (gain != null) add(FigureRow("gain", Words[R.string.report_unrealised_gain], signed(gain), onCost, toned(gain)))
    else if (rate != null || cost != null) add(FigureRow("rate", Words[R.string.report_return_on_cost], rate?.let { percentText(it, true) } ?: "—", onCost,
        rate?.let { toned(Math.round(it * 1e6)) } ?: Tone.None))
    // Its share of the whole, with the whole it's a share of under it.
    if (shareLabel != null && share != null) add(FigureRow("share", Words[R.string.holdings_weight], share, shareLabel))
}

private fun securityDetails(p: Portfolio, ctx: ReportBudget, assets: Long? = null, color: (MergedHolding) -> Int = { 0 }): Map<String, SecurityInfo> {
    val basis = assets ?: p.allocation.positiveTotal
    val paid = p.income.byHolding.associateBy { it.key }
    return p.holdings.associate { h ->
        val label = Words[if (assets != null) R.string.report_total_assets else R.string.inspect_positive_balances] + " " + ctx.money(basis)
        fun figures(value: Long, cost: Long?, gain: Long?, rate: Double?): List<FigureRow> {
            val weight = if (basis > 0 && value > 0) share(value, basis) else null
            val rows = holdingFacts(gain.takeIf { cost != null }, cost, rate.takeIf { cost != null }, label, weight, ctx::money, ctx::signed)
            return if (cost != null) rows else rows + FigureRow("coverage", Words[R.string.holdings_cost_label], "—", Words[R.string.report_cost_incomplete])
        }
        val facts = figures(h.value, h.cost, h.gain, h.rate)
        val ownFacts = h.positions.associate { r -> r.accountId to figures(r.value, r.cost, r.gain, r.rate) }
        val dates = h.positions.filter { it.date.isNotEmpty() }.associate { it.accountId to it.date }
        val days = dates.values.ifEmpty { p.accounts.filter { it.accountId in h.accounts }.map { it.asOf } }.filter { it.isNotEmpty() }
        val price = days.minOrNull()?.let { first ->
            val last = days.maxOrNull()
            if (first != last && last != null) Words[R.string.ibkr_from_to, Money.date(first), Money.date(last)]
            else Words[R.string.ibkr_prices_from_date, Money.date(first)]
        }
        // An account's row names the day its price is from only where the accounts' days differ: the card above says it once otherwise.
        val mixed = dates.values.distinct().size > 1
        val positions = h.positions.map { r ->
            val line = Money.joined(listOfNotNull(r.date.takeIf { mixed && it.isNotEmpty() }?.let { Words[R.string.ibkr_prices_from_date, Money.date(it)] },
                HoldingsPage.ownAmount(r.amount, r.currency, ctx.currency),
                r.cost?.let { Words[R.string.holdings_cost_label] + " " + ctx.money(it) }, r.gain?.takeIf { r.cost != null }?.let { Words[R.string.ibkr_gain] + " " + ctx.signed(it) }))
            FigureRow(r.accountId, ctx.accountName(r.accountId), ctx.money(r.value), line)
        }
        val payments = paid[h.key]?.payments.orEmpty().map { r ->
            FigureRow(r.accountId + ":" + r.month, Money.joined(listOf(ctx.accountName(r.accountId), reportMonthName(r.month))), ctx.money(r.dividends),
                if (r.tax != 0L) Words[R.string.ibkr_tax_withheld] + " " + ctx.signed(r.tax) else null)
        }
        val title = h.name.ifEmpty { h.symbol }
        h.key to SecurityInfo(title, h.group, h.instrument, h.currency, facts, positions, payments,
            what = Money.joined(listOfNotNull(HoldingsPage.shownSymbol(h.symbol, title)?.let { Money.ltr(it) }, h.instrument.ifEmpty { h.one }.ifBlank { null }?.let(HoldingsPage::instrumentName))),
            value = ctx.money(h.value), asOf = price, factsByAccount = ownFacts,
            datesByAccount = dates.mapValues { Words[R.string.ibkr_prices_from_date, Money.date(it.value)] },
            mark = HoldingsPage.mark(h.symbol, h.name), color = color(h),
            note = Money.joined(listOfNotNull(
                if (h.positions.isEmpty() && h.accounts.size > 1) accountNames(h.accounts, ctx) else null,
                HoldingsPage.ownAmount(h.amount, h.currency, ctx.currency)
            )).ifEmpty { null })
    }
}

private fun toned(amount: Long) = if (amount > 0) Tone.Positive else if (amount < 0) Tone.Negative else Tone.None

/** A share or a return as the Holdings page writes it, left to right in an Arabic line too ("<1%" has no letter to say so). */
private fun percentText(share: Double, signed: Boolean = false): String =
    HoldingsPage.percent(share, signed).let { Money.ltr(if (it.startsWith("<")) "‎$it" else it) }

private fun accountNames(ids: List<String>, ctx: ReportBudget): String = ids.joinToString(Words[R.string.list_separator]) { Money.own(ctx.accountName(it)) }

/** Each part's colour by its place in the list, largest first: eight colours, then the grey of "Other". */
private fun partColor(index: Int) = if (index in 0..7) index else ReportColors.OTHER

/**
 * How the investments did over the range: their value month by month under the money put in, each
 * month's gain, and each account's own figures. Nothing when no account with holdings is chosen.
 */
fun performanceView(p: Portfolio, ctx: ReportBudget, today: LocalDate): PerformanceView? {
    if (p.accounts.isEmpty() || p.months.isEmpty()) return null
    val keys = p.months.map { it.month }
    val fmt: (Double) -> String = { ctx.money(it) }
    // The six largest accounts keep a colour each, in the budget's order; the rest share "Other".
    val largest = p.accounts.sortedByDescending { it.end }.take(6).mapTo(HashSet()) { it.accountId }
    val shown = p.accounts.filter { it.accountId in largest }
    val colors = shown.mapIndexed { i, a -> a.accountId to i }.toMap()
    val others = p.accounts.filter { it.accountId !in largest }
    val series = shown.map { a -> ColumnSeries(a.accountId, ctx.accountName(a.accountId), colors[a.accountId] ?: 0, p.months.map { (it.byAccount[a.accountId] ?: 0L).toDouble() }) } +
        (if (others.isEmpty()) emptyList() else listOf(ColumnSeries("__other", Words[R.string.report_other], ReportColors.OTHER,
            p.months.map { m -> others.sumOf { m.byAccount[it.accountId] ?: 0L }.toDouble() })))
    // What was there to begin with plus what was added since: the gap up to the columns is the gain.
    val putIn = Words[R.string.ibkr_money_put_in]
    val line = LineOverlay(putIn, ReportColors.LINE, p.months.map { it.putIn.toDouble() })
    val value = columnModel(Words[R.string.ibkr_value], keys, series, fmt, moneyAxis, ctx.axisUnit, line = line)
    val gains = if (p.months.size < 2) null else columnModel(Words[R.string.reports_gain_each_month], keys, listOf(
        ColumnSeries("gain", Words[R.string.ibkr_gain], ReportColors.POSITIVE, p.months.map { max(0L, it.gain).toDouble() }),
        ColumnSeries("loss", Words[R.string.ibkr_loss], ReportColors.NEGATIVE, p.months.map { min(0L, it.gain).toDouble() }),
        // A month is a gain or a loss, never both: their total would only say it twice.
    ), { ctx.signed(Math.round(it)) }, moneyAxis, ctx.axisUnit).let { model -> model.copy(readouts = model.readouts.map { row -> row.filter { it.color != null } }) }
    val current = p.to >= YearMonth.from(today).toString()
    val stale = p.accounts.filter { current && Investments.stale(it.asOf, today) }
    val tiles = listOf(
        if (current) Tile(Words[R.string.report_value_now], ctx.money(p.total.end), p.allocation.asOf.takeIf { it.isNotEmpty() }?.let { Words[R.string.ibkr_prices_from_date, Money.date(it)] })
        else Tile(Words[R.string.report_ending_value], ctx.money(p.total.end), Words[R.string.report_end_of, reportMonthName(p.to)]),
        // Where a statement lists its trades, the gain's note says how much of it was taken by selling.
        Tile(Words[R.string.ibkr_gain], ctx.signed(p.total.gain),
            p.total.realised?.let { Words[R.string.report_realised, ctx.signed(it)] } ?: Words.count(R.plurals.report_over_months, p.months.size.toLong()), toned(p.total.gain)),
        Tile(Words[R.string.report_total_return], p.total.rate?.let { percentText(it, true) } ?: "—", p.total.yearly?.let { Words[R.string.report_rate_a_year, percentText(it, true)] },
            p.total.rate?.let { toned(Math.round(it * 1e6)) } ?: Tone.None),
        Tile(putIn, ctx.signed(p.total.put)),
    )
    val rows = p.accounts.map { a ->
        val name = ctx.accountName(a.accountId)
        HoldingRowModel(a.accountId, name,
            // Each part kept whole, so a narrow row breaks its line between them, never inside a figure.
            unbrokenParts(listOfNotNull(Investments.sourceName(a.source), "${Words[R.string.report_start]} ${ctx.money(a.start)}", "$putIn ${ctx.signed(a.put)}",
                if (a in stale) Words[R.string.ibkr_prices_from_date, Money.date(a.asOf)] else null)),
            ctx.money(a.end), ctx.signed(a.gain), a.rate?.let { percentText(it, true) }, a.gain, null, 0f, colors[a.accountId] ?: ReportColors.OTHER,
            HoldingsPage.initials(name), open = a.accountId, amount = a.end, rateValue = a.rate)
    }
    val lacking = p.accounts.flatMap { it.missing }.distinct().mapNotNull(HoldingsPage::lackName)
    val estimated = p.accounts.sumOf { it.estimatedDays }
    val sparse = p.accounts.filter { it.sparse }.map { it.accountId }
    val notes = listOfNotNull(
        if (lacking.isNotEmpty()) ReportNote("lacking", (listOf(Words[R.string.ibkr_lacking]) + lacking.map { "• $it" }).joinToString("\n")) else null,
        if (estimated > 0) ReportNote("estimated", Words.count(R.plurals.ibkr_estimated_days, estimated.toLong())) else null,
        if (stale.isNotEmpty()) ReportNote("stale", Words[R.string.ibkr_stale]) else null,
        if (sparse.isNotEmpty()) ReportNote("sparse", Words[R.string.report_sparse_note, accountNames(sparse, ctx)]) else null,
        if (p.unfilled.isNotEmpty()) ReportNote("unfilled", Words[R.string.report_unfilled_note, accountNames(p.unfilled, ctx)], setUp = p.unfilled.singleOrNull().orEmpty()) else null,
    )
    val monthly = p.months.filter { it.split.isNotEmpty() }.associate { month ->
        month.month to rows.mapNotNull { row ->
            val split = month.split[row.key] ?: return@mapNotNull null
            val end = month.byAccount[row.key] ?: return@mapNotNull null
            row.copy(line = unbrokenParts(listOf(Words[R.string.report_start] + " " + ctx.money(split.start), putIn + " " + ctx.signed(split.put))),
                value = ctx.money(end), gain = ctx.signed(split.gain), rate = null, sign = split.gain, amount = end, rateValue = null)
        }
    }
    val gain = Words[R.string.ibkr_gain]
    val rate = Words[R.string.ibkr_return]
    val pct: (Double) -> String = { percentText(it / 100.0, true) }
    val cumulative = linesModel(gain, keys, listOf(LineSeries("gain", gain, 0, p.months.map { it.cumulativeGain.toDouble() })), fmt, moneyAxis, ctx.axisUnit)
    val returns = if (p.months.any { it.rate != null }) linesModel(rate, keys, listOf(LineSeries("rate", rate, 1, p.months.map { it.rate?.times(100) })), pct, pct, null) else null
    return PerformanceView(tiles, value, series.map { LegendItem(it.label, it.color) } + LegendItem(putIn, ReportColors.LINE, line = true), gains, rows, notes, monthly, cumulative, returns)
}

/**
 * What the investments are in today, across the accounts: a ring by kind, account or currency
 * ([by]), and the holdings merged across accounts, largest first. Nothing when nothing is held.
 */
fun allocationView(p: Portfolio, ctx: ReportBudget, by: String, today: LocalDate): AllocationView? {
    val all = p.allocation
    if (by == "type" && all.byInstrument.isEmpty()) return allocationView(p, ctx, "kind", today)
    if (p.accounts.isEmpty() || (all.total == 0L && p.holdings.isEmpty() && all.components.none { it.value != 0L })) return null
    // What no source gave a kind for is "Other investments" here, as on the Balance sheet and in the engine's kinds.
    fun kindOf(key: String) = if (key == "Holdings" || key == "Other holdings") OTHER_INVESTMENTS else key
    // The kinds in the ring's order, cash and income still to be paid among them: each holding wears its kind's colour.
    val kindOrder = all.kinds.map { it.key }
    // Each part's net amount is on its row; the ring and the shares count its pieces above zero.
    val (parts, label) = when (by) {
        "type" -> all.byInstrument to { key: String -> HoldingsPage.instrumentName(key) }
        "account" -> all.byAccount to { key: String -> ctx.accountName(key) }
        "currency" -> all.byCurrency to { key: String -> Money.ltr(key) }
        else -> all.kinds to { key: String -> if (key == OTHER_INVESTMENTS) sectionLabel(key) else HoldingsPage.kindName(key) }
    }
    val slices = parts.mapIndexedNotNull { i, part ->
        if (part.positive > 0) SliceModel(part.key, label(part.key), part.positive, partColor(i), ctx.money(part.positive), percentText(max(0.0, part.share))) else null
    }
    val most = parts.maxOfOrNull { it.share } ?: 0.0
    val bars = parts.mapIndexed { i, part ->
        // The amount is signed. Bar length and percentage both reflect the positive pieces.
        val fraction = if (most > 0) (max(0.0, part.share) / most).toFloat() else 0f
        BarRowModel(part.key, label(part.key), ctx.money(part.value), if (part.share > 0) percentText(part.share) else "—", partColor(i), fraction,
            // A currency other than the budget's says how much of it there is.
            note = if (by == "currency") HoldingsPage.ownAmount(part.amount, part.key, ctx.currency) else null)
    }
    val first = all.largestShare?.let { p.holdings.firstOrNull { it.value > 0 } }
    val tiles = listOf(
        Tile(Words[R.string.ibkr_holdings_title], Money.count(all.count.toLong()), ctx.money(all.net)),
        Tile(Words[R.string.ibkr_largest_holding], all.largestShare?.let { percentText(it) } ?: "—", first?.let { Money.own(it.name) }),
        Tile(Words[R.string.report_top_five_holdings], all.topFiveShare?.let { percentText(it) } ?: "—"),
        Tile(Words[R.string.ibkr_cash], all.cashShare?.let { percentText(it) } ?: "—", ctx.money(all.cash)),
    )
    val several = p.accounts.size > 1
    val largest = max(1L, p.holdings.maxOfOrNull { it.value } ?: 1L)
    val holdings = p.holdings.mapIndexed { i, h ->
        val symbol = HoldingsPage.shownSymbol(h.symbol, h.name)
        // What it is, its symbol and what it's worth in its own currency, then which accounts hold it.
        val what = if (kindOf(h.group) == OTHER_INVESTMENTS) sectionLabel(OTHER_INVESTMENTS) else h.instrument.ifEmpty { h.one }.ifEmpty { null }?.let(HoldingsPage::instrumentName)
        HoldingRowModel("$i:${h.key}", h.name,
            Money.joined(listOfNotNull(what, symbol?.let { Money.ltr(it) }, HoldingsPage.ownAmount(h.amount, h.currency, ctx.currency),
                if (several) accountNames(h.accounts, ctx).ifEmpty { null } else null)).ifEmpty { null },
            // A holding below zero (an option sold) is listed, and is no share of the whole.
            ctx.money(h.value), h.gain?.let { ctx.signed(it) }, h.rate?.let { percentText(it, true) }, h.gain ?: 0L, if (h.value > 0) h.share?.let { percentText(it) } else null,
            if (h.value > 0) (h.value.toFloat() / largest).coerceIn(0.02f, 1f) else 0f, partColor(kindOrder.indexOf(kindOf(h.group)).let { if (it < 0) 8 else it }),
            HoldingsPage.mark(h.symbol, h.name),
            // Keyed as the ring's slices are: a kind no source named is Other investments, and a holding of no named type is its kind.
            groups = mapOf("kind" to kindOf(h.group), "type" to h.instrument.ifEmpty { h.group }, "currency" to h.currency), amount = h.value, rateValue = h.rate)
    }
    // Build each account's visible figures and its numeric sort keys from the same position.
    val maxima = p.holdings.flatMap { it.positions }.groupBy { it.accountId }.mapValues { (_, rows) -> maxOf(1L, rows.maxOf { it.value }) }
    val accountHoldings = if (by != "account") emptyMap() else p.holdings.flatMapIndexed { i, h ->
        // Older reports name the accounts but only give a combined value. Keep the account
        // names on that row and never infer how much of it belongs to a particular account.
        if (h.positions.isEmpty()) return@flatMapIndexed h.accounts.distinct().map { it to holdings[i] }
        h.positions.map { r ->
            val line = Money.joined(listOfNotNull(Money.date(r.date), HoldingsPage.ownAmount(r.amount, r.currency, ctx.currency),
                r.cost?.let { Words[R.string.holdings_cost_label] + " " + ctx.money(it) }))
            r.accountId to holdings[i].copy(line = line, value = ctx.money(r.value), amount = r.value,
                gain = r.gain?.let(ctx::signed), sign = r.gain ?: 0L, rate = r.rate?.let { percentText(it, true) }, rateValue = r.rate,
                share = if (r.share > 0) Money.ltr("${fixed(r.share * 100, 1)}%") else null,
                bar = if (r.share > 0) (r.value.toFloat() / maxima.getValue(r.accountId)).coerceIn(0.02f, 1f) else 0f)
        }
    }.groupBy({ it.first }, { it.second })
    val onCost = all.unrealised?.let { gain ->
        Money.joined(listOfNotNull("${Words[R.string.report_unrealised_gain]} ${ctx.signed(gain)}",
            all.unrealisedRate?.let { "${Words[R.string.report_return_on_cost]} ${percentText(it, true)}" }))
    }
    // Each account's prices have their own day; the report is dated by the oldest.
    val stale = p.accounts.filter { Investments.stale(it.asOf, today) }
    val prices = if (p.accounts.map { it.asOf }.distinct().size < 2) emptyList() else p.accounts.map { a ->
        FigureRow(a.accountId, ctx.accountName(a.accountId), Money.date(a.asOf), if (a in stale) Words[R.string.ibkr_stale] else null)
    }
    val ofParent = if (by != "type") emptyMap() else all.byInstrument.mapNotNull { part ->
        val parent = part.parent ?: return@mapNotNull null
        val within = part.parentShare ?: return@mapNotNull null
        part.key to Words[R.string.report_share_of_group, percentText(within), HoldingsPage.kindName(parent)]
    }.toMap()
    return AllocationView(tiles, Words[R.string.ibkr_prices_from_date, Money.date(all.asOf)], by, slices, ctx.money(all.net), Words[R.string.inspect_net_at_statement_dates], bars,
        Words.count(R.plurals.ibkr_holdings, p.holdings.size.toLong()), onCost, holdings, prices,
        buildList {
            if (all.net != all.positiveTotal) {
                add(ReportNote("positive", Words[R.string.inspect_positive_balances] + " " + ctx.money(all.positiveTotal)))
                all.components.filter { it.value < 0 }.forEachIndexed { i, c ->
                    add(ReportNote("negative:$i", Money.joined(listOf(ctx.accountName(c.accountId), HoldingsPage.instrumentName(c.instrument), c.currency, ctx.signed(c.value)))))
                }
            }
            if (stale.isNotEmpty() && prices.isEmpty()) add(ReportNote("stale", Words[R.string.ibkr_stale]))
            if (all.difference != 0L || all.reconcile.any { it.statement != it.ledger }) {
                add(ReportNote("ledger", Money.joined(listOfNotNull(Words[R.string.inspect_account_balance] + " " + ctx.money(all.balance),
                    all.balanceOn.takeIf { it.isNotEmpty() }?.let(Money::date), Words[R.string.inspect_difference] + " " + ctx.signed(all.difference)))))
                for (r in all.reconcile.filter { it.ledger != it.statement }) {
                    add(ReportNote("ledger:" + r.accountId, Money.joined(listOfNotNull(ctx.accountName(r.accountId), Money.date(r.asOf),
                        Words[R.string.change_from_to, ctx.money(r.statement), ctx.money(r.ledger)],
                        if (r.moved != 0L) Words[R.string.transfer_label] + " " + ctx.signed(r.moved) else null,
                        if (r.difference != 0L) Words[R.string.inspect_difference] + " " + ctx.signed(r.difference) else null))))
                }
            }
        }, securityDetails(p, ctx) { h -> partColor(kindOrder.indexOf(kindOf(h.group)).let { if (it < 0) 8 else it }) }, accountHoldings, all.byInstrument.isNotEmpty(), ofParent)
}

/**
 * What the investments earned and cost over the range: dividends and interest against tax, fees
 * and commissions, month by month. Accounts whose source reports none of it are named.
 */
fun investIncomeView(p: Portfolio, ctx: ReportBudget): InvestIncomeView? {
    if (p.accounts.isEmpty()) return null
    val paid = p.income
    val silent = if (paid.silent.isEmpty()) emptyList() else listOf(ReportNote("silent", Words[R.string.report_silent_note, accountNames(paid.silent, ctx)]))
    val dates = if (p.from == p.to) reportMonthName(p.from, short = true) else Words[R.string.date_range, reportMonthName(p.from, short = true), reportMonthName(p.to, short = true)]
    if (paid.reporting.isEmpty() && paid.commissions.isEmpty() && paid.commissionsByMonth == null) return InvestIncomeView(emptyList(), null, emptyList(), dates, emptyList(), silent)
    // Commissions come by month where a statement lists its trades; a statement's one figure has its own dates, which needn't be the range's,
    // so it is said beside the totals rather than in them.
    val tiles = listOf(
        Tile(Words[R.string.ibkr_dividends_interest], ctx.signed(paid.earned), tone = toned(paid.earned)),
        Tile(Words[R.string.ibkr_fees_tax_commissions], ctx.signed(paid.costs), tone = if (paid.costs < 0) Tone.Negative else Tone.None),
        Tile(Words[R.string.report_net], ctx.signed(paid.net), tone = toned(paid.net)),
        Tile(Words[R.string.report_yield], paid.yield?.let { Money.ltr(HoldingsPage.percent(it, true).removePrefix("+")) } ?: "—", Words[R.string.report_yield_note]),
    )
    // What arrived goes up and what was paid goes down, each kind in a colour of its own.
    data class Kind(val name: String, val color: Int, val of: (IncomeMonth) -> Long)
    val kinds = listOf(
        Kind(Words[R.string.ibkr_dividends], 0) { it.dividends }, Kind(Words[R.string.ibkr_interest], 2) { it.interest },
        Kind(Words[R.string.ibkr_tax_withheld], 1) { it.tax }, Kind(Words[R.string.ibkr_fees], 3) { it.fees }, Kind(Words[R.string.ibkr_commissions], 4) { it.commissions ?: 0L },
        Kind(Words[R.string.ibkr_one_other], ReportColors.OTHER) { it.other },
    )
    val series = kinds.mapIndexed { i, kind -> ColumnSeries("k$i", kind.name, kind.color, paid.months.map { kind.of(it).toDouble() }) }.filter { s -> s.values.any { it != 0.0 } }
    val chart = if (series.isEmpty()) null else columnModel(Words[R.string.ibkr_income_costs], paid.months.map { it.month }, series, { ctx.signed(Math.round(it)) }, moneyAxis, ctx.axisUnit)
    val several = paid.reporting.size > 1 || paid.byAccount.size > 1
    // A statement gives its commissions as one figure, over its own dates.
    fun commissionRow(key: String, c: Commission, account: Boolean, style: RowStyle = RowStyle.Plain) = FigureRow(key, Words[R.string.ibkr_commissions], ctx.signed(c.amount),
        Money.joined(listOfNotNull(if (account) ctx.accountName(c.accountId).ifEmpty { null } else null, Words[R.string.ibkr_from_to, Money.date(c.from), Money.date(c.to)])),
        toned(c.amount), style)
    val charged = paid.commissions.filter { it.amount != 0L }
    // With more than one account reporting, each has a row of its own under the totals, its commissions with it.
    val split = paid.byAccount.isNotEmpty() && (several || paid.byAccount.any { !it.incomeReported || it.untied != 0L })
    // Each account's row is its own net, so the rows add up to the report's; its statement's commissions are a dated line under it.
    val accounts = if (!split) emptyList() else paid.byAccount.flatMap { a ->
        val own = charged.filter { it.accountId == a.accountId }
        listOf(FigureRow("a:${a.accountId}", ctx.accountName(a.accountId), ctx.signed(a.net),
            if (!a.incomeReported) Words[R.string.report_costs_only] else Money.joined(listOf("${Words[R.string.ibkr_dividends_interest]} ${ctx.signed(a.earned)}", "${Words[R.string.ibkr_fees_tax_commissions]} ${ctx.signed(a.costs)}")),
            toned(a.net))) + listOfNotNull(a.untied.takeIf { it != 0L }?.let {
                FigureRow("untied:" + a.accountId, Words[R.string.inspect_unattributed_dividends], ctx.money(it), style = RowStyle.Child)
            }) + own.mapIndexed { i, c -> commissionRow("c:${a.accountId}:$i", c, account = false, style = RowStyle.Child) }
    }
    val lines = listOf(
        Triple("dividends", Words[R.string.ibkr_dividends], paid.dividends), Triple("interest", Words[R.string.ibkr_interest], paid.interest),
        Triple("tax", Words[R.string.ibkr_tax_withheld], paid.tax), Triple("fees", Words[R.string.ibkr_fees], paid.fees), Triple("other", Words[R.string.ibkr_one_other], paid.other),
    ).filter { it.third != 0L }.map { (key, name, amount) ->
        FigureRow(key, name, ctx.signed(amount), if (key == "fees") Words[R.string.ibkr_fees_note] else null, toned(amount))
    } + listOfNotNull(paid.commissionsByMonth?.takeIf { it != 0L }?.let { FigureRow("commissions", Words[R.string.ibkr_commissions], ctx.signed(it), tone = toned(it)) }) +
        FigureRow("__net", Words[R.string.report_net], ctx.signed(paid.net), tone = toned(paid.net), style = RowStyle.Total) +
        (if (!split) charged.mapIndexed { i, c -> commissionRow("statement:$i", c, account = true) } else emptyList())
    val holdings = paid.byHolding.mapIndexed { i, h ->
        FigureRow("$i:${h.key}", h.name.ifEmpty { h.symbol }, ctx.signed(h.dividends),
            Money.joined(listOfNotNull(h.symbol.takeIf { it.isNotEmpty() && it != h.name }?.let { Money.ltr(it) },
                if (p.holdings.none { it.key == h.key }) h.byMonth.joinToString(Words[R.string.list_separator]) { reportMonthName(it.month) }.ifEmpty { null } else null,
                if (h.tax != 0L) "${Words[R.string.ibkr_tax_withheld]} ${ctx.signed(h.tax)}" else null)).ifEmpty { null }, toned(h.dividends))
    }
    val monthly = paid.months.associate { month ->
        month.month to kinds.mapIndexedNotNull { i, k ->
            val value = k.of(month)
            if (value == 0L) null else FigureRow("kind:$i", k.name, ctx.signed(value), tone = toned(value))
        }
    }
    return InvestIncomeView(tiles, chart, series.map { LegendItem(it.label, it.color) }, dates, lines, silent, accounts, holdings, securityDetails(p, ctx), monthly)
}

/** Builds an investment report's body from the portfolio, with the certificates' part where the accounts hold some: alone, where they hold nothing else. */
fun investmentsView(id: String, p: Portfolio, ctx: ReportBudget, scope: ReportScope, options: ReportOptions): ReportView? {
    val deposits = p.deposits?.let { depositsPart(it, id, ctx) }
    return when (id) {
        "performance" -> performanceView(p, ctx, scope.today)?.copy(deposits = deposits)
        "allocation" -> allocationView(p, ctx, options.by, scope.today)?.copy(deposits = deposits)
        "investIncome" -> investIncomeView(p, ctx)?.copy(deposits = deposits)
        else -> null
    } ?: deposits?.let { DepositsOnlyView(id, it) }
}

/** Builds a report's body. Forecast has its own data and builder, and so do the investment reports ([investmentsView]). */
fun reportView(id: String, data: ReportData, ctx: ReportBudget, scope: ReportScope, options: ReportOptions, portfolio: Portfolio? = null, sheet: BalanceSheetData? = null): ReportView? {
    if (data.months.isEmpty()) return null
    return when (id) {
        "categories" -> if (options.category != null) subcategoryView(data, ctx, options.category, options.group, scope.today)
            else if (options.flat && options.group == null) flatCategoryView(data, ctx, scope.today) else categoryView(data, ctx, options.group, scope.today)
        "payees" -> payeeView(data, ctx)
        "trends" -> overTimeView(data, ctx, options.byGroup)
        "calendar" -> calendarView(data, ctx, scope)
        "incomeExpense" -> incomeExpenseView(data, ctx, scope.someCategories)
        "income" -> incomeView(data, ctx)
        "cashflow" -> cashFlowView(data, ctx, scope.someCategories)
        "networth" -> netWorthView(data, ctx, scope.accounts, portfolio, scope.today)
        "balance" -> sheet?.let { balanceSheetView(it, ctx, scope.today) }
        "balances" -> balancesView(data, ctx, options.chartAccounts)
        "age" -> ageView(data)
        else -> null
    }
}

/** A report's own choices: the group or category drilled into, by group or total, the accounts on the chart, what the allocation's ring is by. */
@Immutable
data class ReportOptions(val group: String? = null, val byGroup: Boolean = true, val chartAccounts: Map<String, Int>? = null, val by: String = "kind",
                         /** Every category on one ring, on the Category view. */
                         val flat: Boolean = false,
                         /** The category opened on its subcategories. */
                         val category: String? = null)

// ---------- Overview (the cards Reports opens on) ----------

/** A part of a bar split by what it's made of: its name, its figure, its colour and its weight in the bar. */
@Immutable data class SpendRow(val key: String, val label: String, val valueText: String, val color: Int, val weight: Long)

/**
 * A report's card on the overview: one headline figure with a short note, over a small chart of
 * months ([bars]) or one bar split in two ([split]). [report] is the report the card opens.
 */
@Immutable
data class OverviewCard(val report: String, val figure: String, val tone: Tone, val note: String, val bars: MiniBarsModel? = null, val split: List<SpendRow> = emptyList())

/** The overview's cards, in the reports' order: Investments only with holdings, Savings & Deposits only with an account for either, the forecast only when it could be read. */
@Immutable data class OverviewModel(val cards: List<OverviewCard>)

/** The Investments card: what they're worth now, their gain over the months shown, and their value each month. */
fun investmentsCard(p: Portfolio, ctx: ReportMoney): OverviewCard? {
    if ((p.accounts.isEmpty() && p.depositGain == null) || p.months.isEmpty()) return null
    val keys = p.months.map { it.month }
    val partial = partialIndex(keys, YearMonth.now().toString())
    val values = p.months.map { it.value + (p.depositValues[it.month] ?: 0L) }
    return OverviewCard(INVESTMENTS_REPORT, ctx.money(p.total.end + (p.depositValues[p.to] ?: 0L)), Tone.None,
        p.depositGain?.let { Words[R.string.account_type_term_deposit] + " · " + Words[R.string.ibkr_gain] + " " + ctx.signed(it) } ?: Money.joined(listOfNotNull("${Words[R.string.ibkr_gain]} ${ctx.signed(p.total.gain)}", p.total.rate?.let { percentText(it, true) })),
        MiniBarsModel(keys.map(::monthAbbrev), listOf(MiniSeries(Words[R.string.ibkr_value], 0, values)),
            keys.mapIndexed { i, m -> if (i == partial) soFar(reportMonthName(m)) else reportMonthName(m) },
            listOf(values.map { ctx.money(it) }), listOf(values.map { compactMoney(it.toDouble()) }), partial))
}

/**
 * The Forecast card, from the forecast the report reads: the lowest the budget accounts' balance
 * gets in the months ahead and when, over the balance at the end of each of those months.
 */
fun forecastCard(data: ForecastSummary, ctx: ReportMoney, today: LocalDate): OverviewCard? {
    if (data.balances.isEmpty()) return null
    val low = data.lowest
    val lowest = low?.balance ?: data.opening
    val ends = data.monthEnds
    val values = ends.map { it.balance }
    return OverviewCard("forecast", ctx.money(lowest), if (lowest < 0) Tone.Negative else Tone.None,
        Money.joined(listOf(Words[R.string.report_lowest_ahead], if (low == null || low.date == today.toString()) Words[R.string.report_today_lower] else Money.date(low.date))),
        MiniBarsModel(ends.map { monthAbbrev(it.date) }, listOf(MiniSeries(Words[R.string.report_forecast], 0, values)), ends.map { Money.date(it.date) },
            listOf(values.map { ctx.money(it) }), listOf(values.map { compactMoney(it.toDouble()) })))
}

/** The income card's sentence, from how the engine says income and spending compare (`incomeLead`). */
fun incomeLead(lead: String): String = Words[when (lead) {
    "about" -> R.string.report_lead_about
    "spendingMore" -> R.string.report_lead_more
    "spendingLess" -> R.string.report_lead_less
    else -> R.string.report_lead_nothing
}]

/**
 * The overview, over the months of [data] (six, ending at the budget's month): a card for each
 * report with its headline figure, a short note and a small chart.
 */
/**
 * [Money.joined] with each part kept whole, so a narrow line breaks after a separator, never inside a
 * figure: no-break spaces, and a word joiner after a sign ("+$4,000.00" would otherwise break after the "+").
 */
internal fun unbrokenParts(parts: List<String>) =
    parts.joinToString("\u00A0· ") { Money.own(it.replace(' ', '\u00A0').replace(SIGN_BEFORE_FIGURE, "$1\u2060")) }

private val SIGN_BEFORE_FIGURE = Regex("([+\\-\u2212])(?=[^\\s\u00A0\u2060])")

fun overviewModel(data: ReportData, ctx: ReportMoney, portfolio: Portfolio? = null, forecast: ForecastSummary? = null, today: LocalDate = LocalDate.now(),
                  savings: JSONObject? = null): OverviewModel? {
    val months = data.months
    val last = months.lastOrNull() ?: return null
    val labels = months.map { monthAbbrev(it.month) }
    val partial = partialIndex(months.map { it.month }, YearMonth.now().toString())
    val titles = months.mapIndexed { i, m -> if (i == partial) soFar(reportMonthName(m.month)) else reportMonthName(m.month) }
    fun money(values: List<Long>) = values.map { ctx.money(it) }
    fun bars(name: String, values: List<Long>) =
        MiniBarsModel(labels, listOf(MiniSeries(name, 0, values)), titles, listOf(money(values)), listOf(values.map { compactMoney(it.toDouble()) }), partial)
    val spending = months.map { it.spending }
    val f = data.figures
    val kept = f.netIncome
    val change = f.netWorthChange
    return OverviewModel(listOfNotNull(
        OverviewCard("spending", ctx.money(last.spending), Tone.None,
            Money.joined(listOf(reportMonthName(last.month), "${Words[R.string.report_monthly_average]} ${ctx.money(f.spendingPerMonth)}")),
            bars(Words[R.string.report_spending], spending)),
        OverviewCard("income", ctx.signed(kept), if (kept < 0) Tone.Negative else Tone.None, incomeLead(f.incomeLead),
            MiniBarsModel(labels, listOf(MiniSeries(Words[R.string.report_income], 0, months.map { it.income }), MiniSeries(Words[R.string.report_spending], 1, spending)),
                titles, listOf(money(months.map { it.income }), money(spending)), emptyList(), partial)),
        OverviewCard("networth", ctx.money(last.netWorth), if (last.netWorth < 0) Tone.Negative else Tone.None, Words[R.string.report_in_this_period, ctx.signed(change)],
            bars(Words[R.string.net_worth], months.map { it.netWorth })),
        // What is owned, with what is owed beside it in one bar.
        OverviewCard("balance", ctx.money(last.assets), Tone.None,
            Money.joined(listOf(Words[R.string.report_total_assets], "${Words[R.string.report_total_liabilities]} ${ctx.money(last.debt)}")),
            split = listOfNotNull(if (last.assets > 0) SpendRow("assets", Words[R.string.report_assets], ctx.money(last.assets), 0, last.assets) else null,
                if (last.debt > 0) SpendRow("debts", Words[R.string.report_debts], ctx.money(last.debt), 1, last.debt) else null)),
        portfolio?.let { investmentsCard(it, ctx) },
        savings?.let { savingsCard(it, ctx) },
        forecast?.let { forecastCard(it, ctx, today) },
    ))
}

// ---------- Forecast ----------

@Immutable
/**
 * [invested]: money moved to or from an investment account, which Reports doesn't count as spending.
 * [spending]: what Reports count of it as spending (refunds negative), its parts in a category and those that need one.
 * [needsCategory]: money out with no category, not taken from Unassigned on purpose.
 */
data class ForecastEvent(val date: String, val amount: Long, val payee: String, val accountId: String, val peerId: String?, val categoryId: String?, val scheduleId: String?,
    val invested: Boolean = false, val spending: Long = 0, val needsCategory: Boolean = false,
    /** Already due and not entered (B02): its original due date (the earliest of [count]), counted on the first future day. */
    val dueDate: String? = null, val count: Int = 1,
    /** What a certificate or a savings account should pay: nothing is entered or scheduled for it. */
    val expected: Boolean = false)

/**
 * A bill from a target on its due date (with its [categoryId]), income on payday, or ([kind] "loan")
 * what a loan's plan asks beyond its entered and scheduled payments (funding.rs). [dueDate] is the
 * original due date when [date] isn't it.
 */
@Immutable data class PlannedEvent(val date: String, val amount: Long, val categoryId: String?, val kind: String = "bill",
    val loanAccountId: String? = null, val dueDate: String? = null, val count: Int = 1)

/**
 * Unentered money already due (B02): a schedule's occurrences or a loan's installments, grouped, with
 * the original [dueDate] (earliest) and [latest]; [date] is the first future day it's counted on,
 * null when it isn't (income until entered, or a forecast ending today). Today's balance is the actual one.
 */
@Immutable data class ForecastDue(val kind: String, val scheduleId: String?, val loanAccountId: String?, val payee: String, val accountId: String,
    val categoryId: String?, val amount: Long, val dueDate: String, val latest: String, val count: Int, val date: String?)

/**
 * What the forecast assumes beyond the known transactions (the engine's ahead.rs): [everyday]
 * spending a month spread over each day, what it would be untyped ([suggested]) and where that
 * comes from, the income it adds and on what [payday], and the bills and income it plans.
 * [change] is what all this adds to the known balance by the end of each day from today.
 */
@Immutable
data class ForecastAhead(
    val everyday: Long = 0, val suggested: Long = 0, val everydaySource: String = "none", val everydayTyped: Boolean = false,
    val historyMonths: Int = 0, val historySpending: Long = 0, val covered: Long = 0,
    val income: Long = 0, val incomeMonthly: Long = 0, val incomeSource: String = "none", val payday: Int? = null,
    val wholeBudget: Boolean = false, val planned: List<PlannedEvent> = emptyList(), val change: List<Long> = emptyList(),
)

/** A day of the forecast and the accounts' balance at its end. */
@Immutable data class ForecastPoint(val date: String, val balance: Long)

/** A line of Coming up: a known transaction ([event]) or a bill or income from the plan ([planned]), with the [balance] after it and every line before. */
@Immutable data class ForecastItem(val date: String, val amount: Long, val event: ForecastEvent?, val planned: PlannedEvent?, val balance: Long = 0)

/** The subset used by the overview. Keep this independent of the month being viewed
 * and of the display settings. The same figures feed all the month cards for one day. */
interface ForecastSummary {
    val balances: Map<String, Long>
    val opening: Long
    val lowest: ForecastPoint?
    val monthEnds: List<ForecastPoint>
}

private class OverviewForecast(json: JSONObject) : ForecastSummary {
    override val balances = json.optJSONObject("balances").amounts()
    override val opening = json.optLong("opening")
    override val lowest = json.optJSONObject("lowest")?.point()
    override val monthEnds = json.list("monthEnds").map { it.point() }
}

internal fun parseForecastSummary(json: JSONObject): ForecastSummary = OverviewForecast(json)

/**
 * What the engine's forecast says for the accounts asked for (reports/figures.rs `ForecastFigures`):
 * their balance at the end of today ([opening]), the known money in and out after it, the known
 * balance ([known]) and the forecast's ([line]) at the end of each day from today, the line's lowest
 * day and last balance, its month ends, and Coming up with its running balance.
 */
@Immutable data class ForecastData(override val balances: Map<String, Long>, val events: List<ForecastEvent>, val ahead: ForecastAhead = ForecastAhead(),
    val dueNow: List<ForecastDue> = emptyList(), val incomplete: Boolean = false,
    val accountCount: Int = 0, override val opening: Long = 0, val knownIn: Long = 0, val knownOut: Long = 0, val known: List<Long> = emptyList(), val line: List<Long> = emptyList(),
    override val lowest: ForecastPoint? = null, val end: Long = 0, override val monthEnds: List<ForecastPoint> = emptyList(), val comingUp: List<ForecastItem> = emptyList(),
    /** What came in and went out on each day through today, when asked from an earlier day (forecast_past.rs). */
    val pastDays: List<ForecastPastDay> = emptyList(),
    /** Accounts whose money was to go into one that's closed since, so it isn't in the forecast. */
    val closedPayouts: List<ClosedPayout> = emptyList()) : ForecastSummary

/** An account ([name]) that pays into [destination], which is closed. */
@Immutable data class ClosedPayout(val name: String, val destination: String)

/** A day's money in and out through today, between the budget's accounts and the world (forecast_past.rs `PastDay`). */
@Immutable data class ForecastPastDay(val date: String, val moneyIn: Long, val moneyOut: Long)

private fun JSONObject.longs(key: String): List<Long> = optJSONArray(key)?.let { a -> List(a.length()) { a.optLong(it) } }.orEmpty()
private fun JSONObject.point(): ForecastPoint = ForecastPoint(str("date"), optLong("balance"))

fun parseForecast(json: JSONObject): ForecastData {
    val events = json.list("events").map { e ->
        ForecastEvent(e.str("date"), e.optLong("amount"), e.str("payee"), e.str("accountId"), e.str("peerId").ifEmpty { null },
            e.str("categoryId").ifEmpty { null }, e.str("scheduleId").ifEmpty { null }, e.optBoolean("invested"), e.optLong("spending"),
            e.optBoolean("needsCategory"), e.str("dueDate").ifEmpty { null }, e.optInt("count", 1).coerceAtLeast(1), e.optBoolean("expected"))
    }
    val ahead = json.optJSONObject("ahead")?.let { a ->
        ForecastAhead(a.optLong("everyday"), a.optLong("suggested"), a.str("everydaySource").ifEmpty { "none" }, a.optBoolean("everydayTyped"),
            a.optInt("historyMonths"), a.optLong("historySpending"), a.optLong("covered"),
            a.optLong("income"), a.optLong("incomeMonthly"), a.str("incomeSource").ifEmpty { "none" },
            if (a.isNull("payday")) null else a.optInt("payday").takeIf { it in 1..31 }, a.optBoolean("wholeBudget"),
            a.list("planned").map { PlannedEvent(it.str("date"), it.optLong("amount"), it.str("categoryId").ifEmpty { null }, it.str("kind").ifEmpty { "bill" },
                it.str("loanAccountId").ifEmpty { null }, it.str("dueDate").ifEmpty { null }, it.optInt("count", 1).coerceAtLeast(1)) },
            a.longs("change"))
    } ?: ForecastAhead()
    val summary = parseForecastSummary(json)
    return ForecastData(
        summary.balances, events, ahead,
        json.list("dueNow").map { d ->
            ForecastDue(d.str("kind"), d.str("scheduleId").ifEmpty { null }, d.str("loanAccountId").ifEmpty { null }, d.str("payee"), d.str("accountId"),
                d.str("categoryId").ifEmpty { null }, d.optLong("amount"), d.str("dueDate"), d.str("latest"), d.optInt("count", 1).coerceAtLeast(1),
                d.str("date").ifEmpty { null })
        },
        json.optBoolean("incomplete"),
        json.optInt("accountCount"), summary.opening, json.optLong("knownIn"), json.optLong("knownOut"), json.longs("known"), json.longs("line"),
        summary.lowest, json.optLong("end"), summary.monthEnds,
        // Each line names its event or planned bill by its place in those lists.
        json.list("comingUp").map { c ->
            ForecastItem(c.str("date"), c.optLong("amount"), c.long("event")?.let { events.getOrNull(it.toInt()) },
                c.long("planned")?.let { ahead.planned.getOrNull(it.toInt()) }, c.optLong("balance"))
        },
        json.list("pastDays").map { ForecastPastDay(it.str("date"), it.optLong("moneyIn"), it.optLong("moneyOut")) },
        json.list("closedPayouts").map { ClosedPayout(it.str("name"), it.str("destination")) },
    )
}

/** Where everyday spending comes from, in a sentence. */
fun everydayHelp(a: ForecastAhead, money: (Long) -> String): String = when {
    a.everydayTyped -> Words[R.string.report_forecast_typed]
    a.everydaySource == "targets" -> Words[R.string.report_forecast_from_targets]
    a.everydaySource == "both" -> Words.count(R.plurals.report_forecast_from_both, a.historyMonths.toLong(), money(a.historySpending))
    a.everydaySource == "history" -> Words.count(R.plurals.report_forecast_from_history, a.historyMonths.toLong(), money(a.historySpending), money(a.covered), money(a.suggested))
    // Some accounts only: nothing to type there, as the note under it says.
    !a.wholeBudget -> ""
    else -> Words[R.string.report_forecast_from_nothing]
}

/** Where the income comes from, and when it arrives. */
fun incomeHelp(a: ForecastAhead): String {
    val from = when (a.incomeSource) {
        "expected" -> Words[R.string.report_income_expected]
        "history" -> Words.count(R.plurals.report_income_history, a.historyMonths.toLong())
        else -> if (a.wholeBudget) Words[R.string.report_income_none] else ""
    }
    return when {
        a.incomeMonthly > 0 && a.income == 0L -> Words[R.string.report_income_scheduled]
        a.income == 0L -> from
        else -> from + " " + (a.payday?.let { Words[R.string.report_income_arrives, CategoryStatuses.ordinal(it)] } ?: Words[R.string.report_income_spread])
    }
}

@Immutable data class ForecastRow(val key: String, val title: String, val detail: String, val amount: String, val amountPositive: Boolean, val balance: String, val balanceNegative: Boolean,
    /** "due 17 Dec" or "3 due since 10 Oct" for money already due, else null. */
    val due: String? = null,
    /** A planned loan payment's loan: the row opens its payoff plan (brief 06). */
    val loanAccountId: String? = null)

/** A line of Due now (B02): the payee or loan, its due date(s), the amount, and where (or whether) the line counts it. */
@Immutable data class ForecastDueRow(val key: String, val title: String, val due: String, val amount: String, val amountPositive: Boolean, val counted: String)

/** "due 17 Dec", or "3 due since 10 Oct" for several. */
fun dueLabel(date: String, count: Int): String =
    if (count > 1) Words.count(R.plurals.forecast_due_since, count.toLong(), Money.date(date)) else Words[R.string.forecast_due_on, Money.date(date)]

@Immutable
data class ForecastView(
    val tiles: List<Tile>, val chart: LinesModel, val legend: List<LegendItem>, val everyday: Long, val everydayText: String, val suggestion: String?,
    val help: String, val count: String, val rows: List<ForecastRow>,
    /** The income it assumes a month (before what's scheduled is taken off), what that is, and when it comes. */
    val income: Long = 0, val incomeText: String = "", val incomeHelp: String = "", val payday: Int? = null,
    /** Expected income and targets count only when the forecast is of every open budget account. */
    val wholeBudget: Boolean = true, val footnote: String = "",
    /** The budget's expected income when that's what it goes by; null when it goes by what came in. */
    val expected: Long? = null,
    /** What is due now and not entered, for the chosen accounts (B02). */
    val dueNow: List<ForecastDueRow> = emptyList(),
    /** Said with what's due: a planned loan couldn't be projected, so its payments are left out. */
    val incomplete: String? = null,
    /** Said with what's coming up: money that was to go into a closed account, so it's left out, a sentence each. */
    val missing: List<String> = emptyList(),
)

/** The forecast's page from the engine's figures for the accounts the read asked for, from [start] (today). */
fun forecastView(data: ForecastData, ctx: ReportBudget, months: Int, start: LocalDate): ForecastView {
    val a = data.ahead
    val monthly = a.everyday
    // The line is a balance a day from today: its days, for the chart's axis.
    val days = List(data.line.size) { start.plusDays(it.toLong()).toString() }
    val low = data.lowest
    val lowest = low?.balance ?: data.opening
    val categoryName = ctx.categories.associate { it.id to it.name }
    val fmt: (Double) -> String = { ctx.money(it) }
    val forecast = Words[R.string.report_forecast]
    val knownOnly = Words[R.string.report_known_only]
    val chart = linesModel(Words.count(R.plurals.report_chart_forecast, months.toLong()), days, listOf(
        LineSeries("forecast", forecast, 0, data.line.map { it.toDouble() }),
        LineSeries("known", knownOnly, 1, data.known.map { it.toDouble() }, dashed = true),
    ), fmt, { compactMoney(it) }, ctx.axisUnit,
        xTick = { d, i -> if (i == 0) plainTick(Words[R.string.report_today]) else if (d.endsWith("-01")) plainTick(monthAbbrev(d)) else null }, title = { Money.date(it) })
    // A scheduled transfer with no payee is named as the register names it, "Transfer: Auto Loan", in
    // Coming up and Due now alike: the engine names the other side only when it's in the budget (A6-F51).
    fun transferName(scheduleId: String?, accountId: String): String? = scheduleId?.let { ctx.scheduleTransfers[it] }?.let { (own, other) ->
        Words[R.string.transfer_to_account, ctx.accountName(if (other == accountId) own else other)]
    }
    val rows = data.comingUp.mapIndexed { i, item ->
        val e = item.event
        val p = item.planned
        val (title, other) = if (e != null) {
            val payee = e.payee.ifEmpty { transferName(e.scheduleId, e.accountId) ?: Words[R.string.payee_none] }
            (if (e.expected) Words[R.string.report_expected_suffix, payee] else if (e.scheduleId == null) Words[R.string.report_entered_suffix, payee] else payee) to
                listOf(ctx.accountName(e.accountId), if (e.peerId != null) Words[R.string.transfer_to_account, ctx.accountName(e.peerId)]
                    else if (e.categoryId != null) categoryName[e.categoryId].orEmpty() else if (e.needsCategory) ctx.needsCategory else Words[R.string.category_unassigned])
        } else if (p?.kind == "loan") {
            Words[R.string.report_planned_loan_suffix, ctx.accountName(p.loanAccountId)] to listOfNotNull(p.categoryId?.let { categoryName[it] })
        } else if (p?.categoryId != null) {
            Words[R.string.report_target_suffix, categoryName[p.categoryId].orEmpty()] to listOf(Words[R.string.report_from_target])
        } else {
            Words[R.string.report_expected_suffix, Words[R.string.report_income]] to listOf(Words[R.string.category_unassigned])
        }
        ForecastRow("$i:${item.date}:${e?.scheduleId ?: p?.categoryId ?: "income"}:${e?.accountId.orEmpty()}", title,
            Money.joined((listOf(Money.date(item.date)) + other).filter { it.isNotEmpty() }),
            ctx.money(item.amount), item.amount >= 0, ctx.money(item.balance), item.balance < 0,
            (e?.dueDate ?: p?.dueDate)?.let { dueLabel(it, e?.count ?: p?.count ?: 1) }, p?.takeIf { it.kind == "loan" }?.loanAccountId)
    }
    // Due now, as the engine scoped it to the accounts asked for (either side of a transfer).
    val dueNow = data.dueNow.map { d ->
        ForecastDueRow("${d.kind}:${d.scheduleId ?: d.loanAccountId}:${d.accountId}:${d.dueDate}", d.payee.ifEmpty {
                if (d.kind == "loan") ctx.accountName(d.loanAccountId) else transferName(d.scheduleId, d.accountId) ?: categoryName[d.categoryId].orEmpty() }
            .ifEmpty { Words[R.string.payee_none] }, dueLabel(d.dueDate, d.count), ctx.money(d.amount), d.amount >= 0,
            when { d.date != null -> Words[R.string.forecast_counted_on, Money.date(d.date)]; d.amount > 0 -> Words[R.string.forecast_not_counted_income]; else -> Words[R.string.forecast_not_counted_today] })
    }
    val end = data.end
    return ForecastView(listOf(
        Tile(Words[R.string.report_today], ctx.money(data.opening), Words.count(R.plurals.report_in_budget_accounts, data.accountCount.toLong())),
        Tile(Words[R.string.report_lowest_point], ctx.money(lowest), if (low == null || low.date == start.toString()) Words[R.string.report_today_lower] else Money.date(low.date),
            if (lowest < 0) Tone.Negative else Tone.None),
        Tile(Words.count(R.plurals.report_in_months, months.toLong()), ctx.money(end), Words[R.string.report_from_today, ctx.signed(end - data.opening)], if (end < 0) Tone.Negative else Tone.None),
        Tile(Words[R.string.report_known_money_in], ctx.money(data.knownIn), Words[R.string.report_scheduled_or_entered]),
        Tile(Words[R.string.report_known_money_out], ctx.money(data.knownOut), Words[R.string.report_scheduled_or_entered]),
    ), chart, listOf(LegendItem(forecast, 0, line = true), LegendItem(knownOnly, 1, line = true, dashed = true)),
        monthly, ctx.money(monthly), if (a.everydayTyped && monthly != a.suggested) Words[R.string.report_use_suggested, ctx.money(a.suggested)] else null,
        everydayHelp(a) { ctx.money(it) },
        Words.count(R.plurals.report_transactions_plural, data.comingUp.size.toLong()), rows,
        a.incomeMonthly, ctx.money(a.incomeMonthly), incomeHelp(a), a.payday, a.wholeBudget,
        Words[if (a.planned.isEmpty()) R.string.reports_known_balances else R.string.reports_planned_balances],
        expected = a.incomeMonthly.takeIf { a.incomeSource == "expected" }, dueNow = dueNow,
        incomplete = if (data.incomplete) Words[R.string.forecast_loan_incomplete] else null,
        missing = data.closedPayouts.map { Words[R.string.forecast_closed_payout, Money.own(it.name), Money.own(it.destination)] })
}

// ---------- The transactions behind a figure ----------

@Immutable data class DrillLine(val key: String, val transactionId: String, val payee: String, val detail: String, val amount: String, val positive: Boolean)

@Immutable
data class DrillModel(
    val range: String, val figureLabel: String, val figure: String, val count: String, val average: String, val lines: List<DrillLine>,
    /** The saved records the lines open, from the snapshot the figures came from. */
    val records: Map<String, JSONObject>,
)

private data class DrillEntry(val transaction: JSONObject, val index: Int, val date: String, val payee: String, val account: String, val category: String, val amount: Long)

private fun drillRange(from: String, to: String, accounts: Set<String>): String {
    val range = if (from == to) Money.date(from) else Words[R.string.date_range, Money.date(from), Money.date(to)]
    return if (accounts.isNotEmpty()) Words[R.string.report_chosen_accounts_suffix, range] else range
}

/**
 * The engine's drill-down (`reportDrill`): its lines, newest first as the register lists them, what they
 * add up to, how many transactions and the average a transaction. Spending is positive there, so its lines show as the register shows them
 * (negative); in the `income` [dimension] money received is positive and shows so. A line with a
 * subcategory (the line's `subcategoryId`) shows its path, "Food › Coffee".
 */
fun drillFrom(answer: JSONObject, dimension: String, budget: JSONObject, ctx: ReportBudget, from: String, to: String, accounts: Set<String>): DrillModel {
    val income = dimension == "income"
    val items = answer.list("items")
    val children = SubcategoryIndex.of(budget)
    val wanted = items.map { it.str("transactionId") }.toSet()
    val records = HashMap<String, JSONObject>()
    budget.optJSONArray("transactions")?.let { a ->
        for (i in 0 until a.length()) { val t = a.optJSONObject(i) ?: continue; val id = t.str("id"); if (id in wanted) records[id] = t }
    }
    val entries = items.mapIndexedNotNull { i, part ->
        val t = records[part.str("transactionId")] ?: return@mapIndexedNotNull null
        val account = part.str("accountId")
        val transferPeer = t.str("transferAccountId").takeIf { it.isNotEmpty() }?.let { peer -> if (account == t.str("accountId")) peer else t.str("accountId") }
        val categoryId = part.str("categoryId")
        val category = if (categoryId == UNCATEGORIZED_BUCKET) ctx.needsCategory else ctx.nameOf[categoryId] ?: Words[R.string.category_unassigned]
        val child = part.str("subcategoryId").takeIf { it.isNotEmpty() }?.let(children::get)?.takeIf { it.categoryId == categoryId }
        DrillEntry(t, i, part.str("date"), if (transferPeer != null) Words[R.string.transfer_to_account, ctx.accountName(transferPeer)] else part.str("payee").ifEmpty { Words[R.string.payee_none] },
            ctx.accountName(account), child?.let { subcategoryPath(category, children.displayName(it)) } ?: category, if (income) part.optLong("amount") else -part.optLong("amount"))
    }
    val shown = LinkedHashMap<String, JSONObject>()
    entries.forEach { shown[it.transaction.str("id")] = it.transaction }
    return DrillModel(drillRange(from, to, accounts), Words[if (income) R.string.report_received else R.string.report_spent], ctx.money(answer.optLong("total")),
        answer.optLong("transactionCount").toString(), answer.long("average")?.let(ctx::money) ?: "—",
        entries.map { e ->
            DrillLine("${e.transaction.str("id")}:${e.index}", e.transaction.str("id"), e.payee,
                Money.joined(listOf(Money.date(e.date), e.account, e.category).filter { it.isNotEmpty() }), ctx.money(e.amount), e.amount > 0)
        }, shown)
}

// ---------- A category's spending by subcategory (spending::breakdown) ----------

/**
 * Which of a category's lines a drill shows: all of them, the ones with no subcategory ([PLAIN]), or
 * one child's, by its id. The register and saved views say it the same way (RegisterIndex.Filter).
 */
object SubcategoryChoice {
    const val ALL = ""
    const val PLAIN = "__plain"
    /** The engine's selector for [choice] (none for all). */
    fun selector(choice: String): JSONObject? = when (choice) {
        ALL -> null
        PLAIN -> JSONObject().put("mode", "none")
        else -> JSONObject().put("mode", "id").put("id", choice)
    }
    /** [choice] while it still holds for [parent]: a child gone or moved to another category falls back to all of it. */
    fun current(budget: JSONObject, parent: String, choice: String): String =
        if (choice == ALL || choice == PLAIN || SubcategoryIndex.of(budget).children(parent).any { it.id == choice }) choice else ALL
    /** Whether [parent]'s drill has rows by subcategory: it can have them and has some (archived ones count). */
    fun has(budget: JSONObject, parent: String): Boolean = SubcategoryIndex.of(budget).let { it.canHaveChildren(parent) && it.children(parent).isNotEmpty() }
}

/** An engine row's child, or null for No subcategory. */
private fun subcategoryId(row: JSONObject): String? = row.str("subcategoryId").takeIf { it.isNotEmpty() && !row.isNull("subcategoryId") }

/** A row's name as every read of the engine's rows says it: the child's, numbered when another has the same one, or No subcategory. */
private fun subcategoryName(row: JSONObject): String {
    if (subcategoryId(row) == null) return Words[R.string.reports_no_subcategory]
    val ordinal = row.optInt("ordinal", 0)
    return if (ordinal > 1) Words[R.string.subcategory_numbered, row.str("name"), Money.count(ordinal.toLong())] else row.str("name")
}

/** A row of a category's breakdown: a child, or its spending with none ([id] null). */
@Immutable data class SubcategoryRow(val id: String?, val name: String, val archived: Boolean, val amount: String)

/** A category's breakdown over its transactions: the whole category's spending, and a row per child, then its spending with none. */
@Immutable data class CategoryBreakdown(val total: String, val rows: List<SubcategoryRow>)

/** A `subcategoryBreakdown` answer, its rows as the engine orders them (plain last). */
fun categoryBreakdown(json: JSONObject, ctx: ReportBudget): CategoryBreakdown = CategoryBreakdown(ctx.money(json.optLong("total")), json.list("rows").map { row ->
    SubcategoryRow(subcategoryId(row), subcategoryName(row), row.optBoolean("archived"), ctx.money(row.optLong("amount")))
})

/**
 * An ordinary category's Spending by subcategory beside its budget month's Activity (Request 35, plan
 * section 4.2): the engine's `subcategoryActivity` for that month, every eligible account and no
 * report's exclusions. [total] is Spending (positive spent, refunds negative); [excluded] is the Activity it
 * leaves out (money moved to or from investments), signed as Activity is, zero when there's none;
 * [own] is the category's own row (its Activity less what the subcategories spent). Never a child's available, assigned or progress: those are the category's alone.
 */
@Immutable data class ActivitySpending(val total: Long, val rows: List<Row>, val excluded: Long, val own: Long) {
    /** A child's spending, or the category's own ([choice] [SubcategoryChoice.PLAIN]), as the register filters it. */
    @Immutable data class Row(val choice: String, val name: String, val archived: Boolean, val amount: Long)
}

/**
 * The engine's `subcategoryActivity` for a budget month: every category with subcategories, by its
 * id, its Activity beside its Spending, over every account.
 */
fun activitySpending(answer: JSONObject): Map<String, ActivitySpending> = answer.optJSONObject("categories")?.let { o ->
    o.keys().asSequence().associateWith { id ->
        val category = o.getJSONObject(id)
        ActivitySpending(category.optLong("total"), category.list("rows").map { row ->
            ActivitySpending.Row(subcategoryId(row) ?: SubcategoryChoice.PLAIN, subcategoryName(row), row.optBoolean("archived"), row.optLong("amount"))
        }, category.optLong("excluded"), category.optLong("own"))
    }
}.orEmpty()

/** The request a category drill's breakdown and its export are made from: the report's months, accounts and categories. */
fun subcategoryRequest(from: String, to: String, accounts: List<String>, categories: List<String>, parent: String, choice: String = SubcategoryChoice.ALL): JSONObject =
    JSONObject().put("from", from).put("to", to).put("accountIds", JSONArray(accounts)).put("categoryIds", JSONArray(categories)).put("parentCategoryId", parent)
        .apply { SubcategoryChoice.selector(choice)?.let { put("subcategory", it) } }
