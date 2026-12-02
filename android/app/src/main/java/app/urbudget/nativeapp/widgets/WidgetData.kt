package app.urbudget.nativeapp.widgets

import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.time.YearMonth

/**
 * What the home-screen widgets draw: the file the app writes for them (WidgetRefresher), read
 * back. The engine worked out the figures (crates/urbudget-core/src/widgets.rs); this only picks
 * what each widget shows, recomputes the days left and a day's share for the day it's drawn, and
 * writes amounts the way the budget does. No Android here, so it's tested on the JVM.
 */
internal data class WidgetCategory(
    val id: String, val name: String, val group: String, val hidden: Boolean, val payment: Boolean,
    val assigned: Long, val activity: Long, val available: Long, val status: String, val needed: Long,
    val progress: Int?, val spent: Long, val spentWeek: Long, val purchases: Int, val runsOut: String?,
) {
    /** Shown in pickers and automatic choices: not hidden, and not a card's payment. */
    val everyday: Boolean get() = !hidden && !payment
}

internal data class WidgetBill(
    val scheduleId: String, val date: String, val payee: String, val amount: Long,
    val categoryId: String?, val categoryName: String?, val status: String, val short: Long,
)

internal data class WidgetPayee(val payee: String, val accountId: String, val categoryId: String?, val categoryName: String?, val amount: Long, val count: Int)

/** Something that needs the person; see widgets.rs for which fields each kind has. */
internal data class WidgetNudge(
    val kind: String, val categoryId: String? = null, val name: String? = null, val amount: Long? = null,
    val date: String? = null, val count: Int? = null, val payee: String? = null, val scheduleId: String? = null,
    val payees: List<String> = emptyList(), val pace: Long? = null, val daily: Long? = null, val coverable: Boolean = false,
    /** The phone's own kinds: bank texts in review, and the assistant's waiting cards and note. */
    val text: String? = null, val threadId: String? = null, val out: Int = 0, val inward: Int = 0,
)

/** The budget's way of writing amounts and dates, as Money.configure reads them from the budget. */
internal data class WidgetFormat(val decimal: String = ".", val group: String = ",", val placement: String = "after",
                                 val symbol: String = "SAR", val currency: String = "SAR", val dateFormat: String = "iso") {
    fun json(): JSONObject = JSONObject().put("decimal", decimal).put("group", group).put("placement", placement)
        .put("symbol", symbol).put("currency", currency).put("dateFormat", dateFormat)

    /** Cents as the budget writes them: no floating point, and no abs(Long.MIN_VALUE). */
    fun money(cents: Long, plus: Boolean = false): String {
        val digits = cents.toString().removePrefix("-").padStart(3, '0')
        val whole = digits.dropLast(2)
        val grouped = buildString {
            whole.forEachIndexed { index, digit ->
                if (index > 0 && (whole.length - index) % 3 == 0) append(group)
                append(digit)
            }
        }
        val number = "$grouped$decimal${digits.takeLast(2)}"
        val sign = if (cents < 0) "−" else if (plus && cents > 0) "+" else ""
        return when (placement) {
            "before" -> "$sign$symbol${if (symbol == currency) " " else ""}$number"
            "none" -> "$sign$number"
            else -> "$sign$number $symbol"
        }
    }

    /** Whole units only, for the tightest places (a ring's middle): "$96", "1,240 SAR". */
    fun whole(cents: Long): String {
        val full = money(cents)
        val cut = full.indexOf(decimal, full.indexOfFirst { it.isDigit() })
        return if (cut < 0) full else full.substring(0, cut) + full.substring(cut + 3)
    }

    companion object {
        fun from(json: JSONObject?): WidgetFormat {
            json ?: return WidgetFormat()
            val currency = json.optString("currency", "SAR")
            return WidgetFormat(json.optString("decimal", "."), json.optString("group", ","), json.optString("placement", "after"),
                json.optString("symbol", currency), currency, json.optString("dateFormat", "iso"))
        }

        /** The format the budget's own settings give (as Money.configure), with [symbolOf] naming its currency's sign. */
        fun ofBudget(budget: JSONObject, symbolOf: (String) -> String): WidgetFormat {
            val currency = budget.optString("currency", "SAR")
            val symbol = symbolOf(currency)
            val saved = budget.optJSONObject("numberFormat")
            return WidgetFormat(
                saved?.optString("decimal")?.takeIf { it in setOf(".", ",") } ?: ".",
                saved?.optString("group")?.takeIf { it in setOf(",", ".", " ", "'", "") && saved.has("group") } ?: ",",
                saved?.optString("symbol")?.takeIf { it in setOf("before", "after", "none") } ?: if (symbol == currency) "after" else "before",
                symbol, currency, budget.optString("dateFormat", "iso"))
        }
    }
}

/** The Widgets settings (Settings › Widgets), as the file carries them for the widgets to follow. */
internal data class WidgetSettings(
    val overspent: Boolean = true, val bills: Boolean = true, val needsCategory: Boolean = true,
    val runningOut: Boolean = true, val newMonth: Boolean = true, val bankTexts: Boolean = true,
    val askAboutNudges: Boolean = false, val weeklyNote: Boolean = false, val waiting: Boolean = false,
    val noAmounts: Boolean = false, val wallpaper: Boolean = false,
) {
    fun json(): JSONObject = JSONObject().put("overspent", overspent).put("bills", bills).put("needsCategory", needsCategory)
        .put("runningOut", runningOut).put("newMonth", newMonth).put("bankTexts", bankTexts).put("askAboutNudges", askAboutNudges)
        .put("weeklyNote", weeklyNote).put("waiting", waiting).put("noAmounts", noAmounts).put("colours", if (wallpaper) "wallpaper" else "urbudget")

    companion object {
        fun from(json: JSONObject?): WidgetSettings {
            json ?: return WidgetSettings()
            val d = WidgetSettings()
            return WidgetSettings(json.optBoolean("overspent", d.overspent), json.optBoolean("bills", d.bills), json.optBoolean("needsCategory", d.needsCategory),
                json.optBoolean("runningOut", d.runningOut), json.optBoolean("newMonth", d.newMonth), json.optBoolean("bankTexts", d.bankTexts),
                json.optBoolean("askAboutNudges", d.askAboutNudges), json.optBoolean("weeklyNote", d.weeklyNote), json.optBoolean("waiting", d.waiting),
                json.optBoolean("noAmounts", d.noAmounts), json.optString("colours") == "wallpaper")
        }
    }
}

/** The assistant as the widgets know it: connected or not, its waiting cards, and this week's note. */
internal data class WidgetAssistant(val connected: Boolean = false, val waiting: Int = 0, val waitingThread: String? = null,
                                    val waitingTitles: List<String> = emptyList(), val note: String? = null, val noteThread: String? = null,
                                    val noteAt: String? = null)

/**
 * Bank texts read and waiting in Bank messages' review: how many, and how many take money and bring
 * it in; and whether the budget reads texts as they arrive at all.
 */
internal data class WidgetBankTexts(val waiting: Int = 0, val out: Int = 0, val inward: Int = 0, val reading: Boolean = false)

/** How Envelopes chooses its rows: the ones that need attention first, ones pinned, or one group. */
internal data class EnvelopeChoice(val mode: String = ATTENTION, val pinned: List<String> = emptyList(), val group: String = "") {
    companion object {
        const val ATTENTION = "attention"
        const val PINNED = "pinned"
        const val GROUP = "group"
    }
}

internal class WidgetData(
    val month: String, val daysInMonth: Int, val name: String, val currency: String,
    val readyToAssign: Long, val needsCategory: Int, val assigned: Long, val activity: Long, val available: Long,
    val spendingAssigned: Long, val spendingSpent: Long, val spendingDays: List<Long>,
    val categories: List<WidgetCategory>, val upcoming: List<WidgetBill>, val payees: List<WidgetPayee>,
    private val engineNudges: List<WidgetNudge>,
    val format: WidgetFormat, val settings: WidgetSettings, val assistant: WidgetAssistant, val bankTexts: WidgetBankTexts,
    val writtenAt: Long, val language: String,
) {
    /** The snapshot is of another month than [today]'s: its figures would be last month's. */
    fun stale(today: LocalDate): Boolean = month != YearMonth.from(today).toString()

    /** Days left in the month, [today] included. */
    fun daysLeft(today: LocalDate): Int = today.lengthOfMonth() - today.dayOfMonth + 1

    /** [category]'s Available shared over the days left, rounded down; only when there's some. */
    fun daily(category: WidgetCategory, today: LocalDate): Long? =
        category.available.takeIf { it > 0 && !category.payment }?.let { it / daysLeft(today) }

    fun category(id: String?): WidgetCategory? = id?.let { wanted -> categories.firstOrNull { it.id == wanted } }

    /** Groups in the budget's order, of categories a widget can show. */
    val groups: List<String> get() = categories.filter { it.everyday }.map { it.group }.distinct()

    /**
     * Left to spend's category: the one chosen, while it's still there and shown; else the one spent
     * from most this week, then this month, then the first with money assigned.
     */
    fun leftToSpend(chosen: String?): WidgetCategory? {
        category(chosen)?.takeIf { !it.hidden }?.let { return it }
        val shown = categories.filter { it.everyday }
        // One with money left first: a bill paid this week (Rent, spent to nothing) has nothing left to spend.
        val left = shown.filter { it.available > 0 }
        return left.filter { it.spentWeek > 0 }.maxWithOrNull(compareBy<WidgetCategory> { it.spentWeek }.thenBy { it.spent })
            ?: left.filter { it.spent > 0 }.maxByOrNull { it.spent }
            ?: left.firstOrNull { it.assigned > 0 } ?: left.firstOrNull() ?: shown.firstOrNull()
    }

    /**
     * Envelopes' rows, at most [count]: pinned ones in their order, one group's, or (by default) the
     * ones that need attention first (overspent, then underfunded, then those spent from lately with
     * money left, and last the ones spent to nothing or never given any).
     */
    fun envelopes(choice: EnvelopeChoice, count: Int): List<WidgetCategory> {
        val shown = categories.filter { it.everyday }
        val rows = when (choice.mode) {
            EnvelopeChoice.PINNED -> choice.pinned.mapNotNull { id -> shown.firstOrNull { it.id == id } }.ifEmpty { attention(shown) }
            EnvelopeChoice.GROUP -> shown.filter { it.group == choice.group }.ifEmpty { attention(shown) }
            else -> attention(shown)
        }
        return rows.take(count)
    }

    private fun attention(shown: List<WidgetCategory>): List<WidgetCategory> {
        fun rank(c: WidgetCategory) = when (c.status) { "negative", "credit" -> 0; "underfunded" -> 1; "positive" -> 2; else -> 3 }
        return shown.sortedWith(compareBy<WidgetCategory> { rank(it) }
            .thenBy { if (rank(it) == 0) it.available else 0L }
            .thenByDescending { if (rank(it) == 1) it.needed else 0L }
            .thenByDescending { it.spentWeek }
            .thenByDescending { it.spent }
            .thenByDescending { it.assigned })
    }

    /**
     * The nudges to show, most pressing first: the engine's, as the settings allow, with the
     * phone's own put in: bank texts after transactions without a category, then the assistant's
     * waiting cards and its note, each only when switched on.
     */
    fun nudges(): List<WidgetNudge> {
        val allowed = engineNudges.filter {
            when (it.kind) {
                "overAssigned", "overspent" -> settings.overspent
                "billShort" -> settings.bills
                "needsCategory" -> settings.needsCategory
                "runningOut" -> settings.runningOut
                "newMonth" -> settings.newMonth
                else -> false
            }
        }.toMutableList()
        if (settings.bankTexts && bankTexts.waiting > 0) {
            val after = allowed.indexOfLast { it.kind in setOf("overAssigned", "overspent", "billShort", "needsCategory") } + 1
            allowed.add(after, WidgetNudge("bankTexts", count = bankTexts.waiting, out = bankTexts.out, inward = bankTexts.inward))
        }
        if (assistant.connected && settings.waiting && assistant.waiting > 0)
            allowed += WidgetNudge("assistantWaiting", count = assistant.waiting, threadId = assistant.waitingThread, payees = assistant.waitingTitles)
        if (assistant.connected && settings.weeklyNote && !assistant.note.isNullOrBlank())
            allowed += WidgetNudge("weeklyNote", text = assistant.note, threadId = assistant.noteThread, date = assistant.noteAt)
        return allowed
    }

    /** Whether a nudge may offer Ask beside its fix: the switch is on, the assistant connected, and it's a kind worth asking about. */
    fun askable(nudge: WidgetNudge): Boolean =
        assistant.connected && settings.askAboutNudges && nudge.kind in setOf("overspent", "billShort", "runningOut", "overAssigned")

    /** The running total of spending by day (to today) and the month's assigned, for Month's chart. */
    fun pace(): Pair<List<Long>, Long> = spendingDays to spendingAssigned

    companion object {
        /** The file the app wrote, or null when there's none or it can't be read; `empty` for a phone with no budget yet. */
        fun parse(text: String?): WidgetData? = runCatching { text?.let { parse(JSONObject(it)) } }.getOrNull()

        fun parse(json: JSONObject): WidgetData? {
            if (json.optBoolean("empty")) return null
            val spending = json.optJSONObject("spending") ?: JSONObject()
            val assistant = json.optJSONObject("assistant") ?: JSONObject()
            val note = assistant.optJSONObject("note")
            val waiting = assistant.optJSONObject("waiting")
            val bank = json.optJSONObject("bankTexts") ?: JSONObject()
            return WidgetData(
                month = json.getString("month"), daysInMonth = json.optInt("daysInMonth", 30), name = json.optString("name"),
                currency = json.optString("currency", "SAR"), readyToAssign = json.optLong("readyToAssign"), needsCategory = json.optInt("needsCategory"),
                assigned = json.optLong("assigned"), activity = json.optLong("activity"), available = json.optLong("available"),
                spendingAssigned = spending.optLong("assigned"), spendingSpent = spending.optLong("spent"),
                spendingDays = spending.optJSONArray("days").longs(),
                categories = json.optJSONArray("categories").objects().map {
                    WidgetCategory(it.optString("id"), it.optString("name"), it.optString("group"), it.optBoolean("hidden"), it.optBoolean("payment"),
                        it.optLong("assigned"), it.optLong("activity"), it.optLong("available"), it.optString("status", "zero"), it.optLong("needed"),
                        if (it.has("progress") && !it.isNull("progress")) it.optInt("progress") else null, it.optLong("spent"), it.optLong("spentWeek"),
                        it.optInt("purchases"), it.textOrNull("runsOut"))
                },
                upcoming = json.optJSONArray("upcoming").objects().map {
                    WidgetBill(it.optString("scheduleId"), it.optString("date"), it.optString("payee"), it.optLong("amount"),
                        it.textOrNull("categoryId"), it.textOrNull("categoryName"), it.optString("status"), it.optLong("short"))
                },
                payees = json.optJSONArray("payees").objects().map {
                    WidgetPayee(it.optString("payee"), it.optString("accountId"), it.textOrNull("categoryId"), it.textOrNull("categoryName"), it.optLong("amount"), it.optInt("count"))
                },
                engineNudges = json.optJSONArray("nudges").objects().map {
                    WidgetNudge(it.optString("kind"), it.textOrNull("categoryId"), it.textOrNull("name"), it.longOrNull("amount"), it.textOrNull("date"),
                        it.intOrNull("count"), it.textOrNull("payee"), it.textOrNull("scheduleId"), it.optJSONArray("payees").strings(),
                        it.longOrNull("pace"), it.longOrNull("daily"), it.optBoolean("coverable"))
                },
                format = WidgetFormat.from(json.optJSONObject("format")),
                settings = WidgetSettings.from(json.optJSONObject("prefs")),
                assistant = WidgetAssistant(assistant.optBoolean("connected"), waiting?.optInt("count") ?: 0, waiting?.textOrNull("threadId"),
                    waiting?.optJSONArray("titles").strings(), note?.textOrNull("text"), note?.textOrNull("threadId"), note?.textOrNull("writtenAt")),
                bankTexts = WidgetBankTexts(bank.optInt("waiting"), bank.optInt("out"), bank.optInt("in"), bank.optBoolean("reading")),
                writtenAt = json.optLong("writtenAt"), language = json.optString("language", "en"),
            )
        }
    }
}

internal fun JSONArray?.objects(): List<JSONObject> = this?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } }.orEmpty()
private fun JSONArray?.longs(): List<Long> = this?.let { a -> (0 until a.length()).map { a.optLong(it) } }.orEmpty()
private fun JSONArray?.strings(): List<String> = this?.let { a -> (0 until a.length()).mapNotNull { a.optString(it).takeIf(String::isNotEmpty) } }.orEmpty()
private fun JSONObject.textOrNull(key: String): String? = if (!has(key) || isNull(key)) null else optString(key).takeIf { it.isNotEmpty() }
private fun JSONObject.longOrNull(key: String): Long? = if (!has(key) || isNull(key)) null else optLong(key)
private fun JSONObject.intOrNull(key: String): Int? = if (!has(key) || isNull(key)) null else optInt(key)
