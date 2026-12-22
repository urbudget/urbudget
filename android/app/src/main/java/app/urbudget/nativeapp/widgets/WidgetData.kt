package app.urbudget.nativeapp.widgets

import app.urbudget.nativeapp.Money
import org.json.JSONArray
import org.json.JSONObject
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.YearMonth
import java.time.temporal.ChronoUnit
import java.time.temporal.TemporalAdjusters

/**
 * What the home-screen widgets draw: the file the app writes for them (WidgetRefresher), read
 * back. The engine worked out the figures (crates/urbudget-core/src/widgets.rs); this only picks
 * what each widget shows, recomputes the days left and a day's share for the day it's drawn, works
 * out the later widgets' sums as the plan gives them (docs/plans/2026-12-02-widgets.md §8.2, the
 * same on iPhone), and writes amounts the way the budget does. No Android here, so it's tested on
 * the JVM.
 */
internal data class WidgetCategory(
    val id: String, val name: String, val group: String, val hidden: Boolean, val payment: Boolean,
    val assigned: Long, val activity: Long, val available: Long, val status: String, val needed: Long,
    val progress: Int?, val spent: Long, val spentWeek: Long, val purchases: Int, val runsOut: String?,
    /** Spent from it today, less today's refunds. */
    val spentToday: Long = 0,
    /** The engine's mark for everyday spending: bought from often, with no bill or saving target of its own. */
    val everyday: Boolean = false,
    /** What its target asks for and what it has of that, like for like (0 with no target). */
    val targetRequired: Long = 0, val targetFunded: Long = 0,
    /** A linked loan goal's envelope: held for the loan's payments, so it has no share for the day (false in an earlier app's file). */
    val loan: Boolean = false,
) {
    /** Shown in pickers and automatic choices: not hidden, and not a card's payment. */
    val ordinary: Boolean get() = !hidden && !payment
    val hasTarget: Boolean get() = progress != null || targetRequired > 0
}

/**
 * A bill due in the next two weeks. [date] is the day it sorts by (a late one's is the day the file was
 * written); [dueDate] the day it was due, which only a later app's file has: one without it never says a
 * bill is overdue. [status] and [short] are as an earlier widget reads them; [fundingStatus] (funded,
 * short or unknown) and [shortfall] (none when unknown) are the engine's newer words for the same.
 * [loanAccountId] is the loan it pays; a loan plan's own payment has no schedule ([scheduleId] empty).
 */
internal data class WidgetBill(
    val scheduleId: String, val date: String, val payee: String, val amount: Long,
    val categoryId: String?, val categoryName: String?, val status: String, val short: Long,
    val dueDate: String? = null, val fundingStatus: String? = null, val shortfall: Long? = null,
    val loanAccountId: String? = null,
) {
    /** Where a tap on it goes: Assign for a short one, the loan's account for a loan plan's own payment (Scheduled doesn't list it), else Scheduled. */
    val link: AppLink get() = when {
        status == "short" && categoryId != null -> AppLink.Assign(categoryId, short)
        scheduleId.isEmpty() && loanAccountId != null -> AppLink.Account(loanAccountId)
        else -> AppLink.Scheduled
    }
}

/** An account that isn't archived, with the balance Accounts shows; [kind] is cash, credit or tracking. */
internal data class WidgetAccount(val id: String, val name: String, val kind: String, val onBudget: Boolean, val balance: Long)

/** One of the last transactions: [amount] as its account sees it, and the other account's name when it's a transfer; [subcategoryName] is its line's. */
internal data class WidgetRecent(val id: String, val date: String, val payee: String, val amount: Long, val accountId: String, val accountName: String,
                                 val categoryName: String?, val transferAccount: String?, val split: Boolean, val subcategoryName: String? = null)

/** The next money coming in: scheduled, or ([estimated]) worked out from the last paydays. */
internal data class WidgetIncome(val date: String, val payee: String, val amount: Long, val scheduleId: String?, val estimated: Boolean)

/** Something scheduled on a day of the next five weeks: a payment ([short] when its money isn't set aside) or money coming in. */
internal data class WidgetDue(val date: String, val payee: String, val amount: Long, val income: Boolean, val short: Boolean)

/**
 * A purchase made again and again for the same amount, to enter again in one tap. [subcategoryId] is the one
 * the payee's own rule or saved default gives under [categoryId], which a tap checks again before saving it.
 */
internal data class WidgetUsual(val payee: String, val amount: Long, val accountId: String, val categoryId: String, val categoryName: String, val count: Int,
                                val subcategoryId: String? = null, val subcategoryName: String? = null)

internal data class WidgetPayee(val payee: String, val accountId: String, val categoryId: String?, val categoryName: String?, val amount: Long, val count: Int)

/** Something that needs the person; see widgets.rs for which fields each kind has. */
internal data class WidgetNudge(
    val kind: String, val categoryId: String? = null, val name: String? = null, val amount: Long? = null,
    val date: String? = null, val count: Int? = null, val payee: String? = null, val scheduleId: String? = null,
    val payees: List<String> = emptyList(), val pace: Long? = null, val daily: Long? = null, val coverable: Boolean = false,
    /** The phone's own kinds: bank texts in review, and the assistant's waiting cards and note. */
    val text: String? = null, val threadId: String? = null, val out: Int = 0, val inward: Int = 0,
    /** A billShort's own due date, which [date] moves on from once it's late. */
    val dueDate: String? = null,
)

/** The budget's way of writing amounts and dates, as Money.configure reads them from the budget. */
internal data class WidgetFormat(val decimal: String = ".", val group: String = ",", val placement: String = "after",
                                 val symbol: String = "SAR", val currency: String = "SAR", val dateFormat: String = "iso") {
    fun json(): JSONObject = JSONObject().put("decimal", decimal).put("group", group).put("placement", placement)
        .put("symbol", symbol).put("currency", currency).put("dateFormat", dateFormat)

    /** Cents as the budget writes them: no floating point, and no abs(Long.MIN_VALUE). */
    fun money(cents: Long, plus: Boolean = false): String {
        val number = Money.unsigned(cents, currency, decimal, group)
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
    /** How near a short bill must be to warn: 3, 7 or 14 days ([BILL_DAYS]), a week until chosen. */
    val billDays: Int = 7,
) {
    fun json(): JSONObject = JSONObject().put("overspent", overspent).put("bills", bills).put("needsCategory", needsCategory)
        .put("runningOut", runningOut).put("newMonth", newMonth).put("bankTexts", bankTexts).put("askAboutNudges", askAboutNudges)
        .put("weeklyNote", weeklyNote).put("waiting", waiting).put("noAmounts", noAmounts).put("colours", if (wallpaper) "wallpaper" else "urbudget")
        .put("billDays", billDays)

    companion object {
        /** The warning windows offered, in days; the engine takes no other. */
        val BILL_DAYS = listOf(3, 7, 14)

        /** A kept window, or a week for one that's missing or not offered. */
        fun billDays(value: Int?): Int = value?.takeIf { it in BILL_DAYS } ?: 7

        fun from(json: JSONObject?): WidgetSettings {
            json ?: return WidgetSettings()
            val d = WidgetSettings()
            return WidgetSettings(json.optBoolean("overspent", d.overspent), json.optBoolean("bills", d.bills), json.optBoolean("needsCategory", d.needsCategory),
                json.optBoolean("runningOut", d.runningOut), json.optBoolean("newMonth", d.newMonth), json.optBoolean("bankTexts", d.bankTexts),
                json.optBoolean("askAboutNudges", d.askAboutNudges), json.optBoolean("weeklyNote", d.weeklyNote), json.optBoolean("waiting", d.waiting),
                json.optBoolean("noAmounts", d.noAmounts), json.optString("colours") == "wallpaper",
                billDays(if (json.has("billDays") && !json.isNull("billDays")) json.optInt("billDays", -1) else null))
        }
    }
}

/** The assistant as the widgets know it: connected or not, its waiting cards, and this week's note. */
internal data class WidgetAssistant(val connected: Boolean = false, val waiting: Int = 0, val waitingThread: String? = null,
                                    val waitingTitles: List<String> = emptyList(), val note: String? = null, val noteThread: String? = null,
                                    val noteAt: String? = null)

/**
 * Bank texts read and waiting in Bank messages' review: how many, and how many take money and bring
 * it in. [setUp] is Bank messages set up on this phone (senders chosen, with SMS access), [reading]
 * whether it also reads texts as they arrive, a choice inside that, and [unread] the texts that came
 * and aren't read yet. [known] is false when the phone couldn't tell, so the widget doesn't ask to
 * set up what may well be set up.
 */
internal data class WidgetBankTexts(val waiting: Int = 0, val out: Int = 0, val inward: Int = 0, val reading: Boolean = false,
                                    val setUp: Boolean = reading, val unread: Int = 0, val known: Boolean = true) {
    /** What a widget offers for them, the most pressing first. */
    val state: TextsState get() = when {
        waiting > 0 -> TextsState.REVIEW
        !known -> TextsState.UNKNOWN
        !setUp -> TextsState.SET_UP
        unread > 0 -> TextsState.NEW
        else -> TextsState.NONE
    }
}

/**
 * Bank texts as a widget shows them: read and waiting for review; come and not read yet; set up with
 * nothing waiting; not set up; or the phone couldn't tell, when it only opens Bank messages.
 */
internal enum class TextsState { REVIEW, NEW, NONE, SET_UP, UNKNOWN }

/** How Envelopes chooses its rows: the ones that need attention first, ones pinned, or one group. */
internal data class EnvelopeChoice(val mode: String = ATTENTION, val pinned: List<String> = emptyList(), val group: String = "") {
    companion object {
        const val ATTENTION = "attention"
        const val PINNED = "pinned"
        const val GROUP = "group"
    }
}

/** How Safe to spend chooses its categories: everyday spending (the engine's mark), ones chosen, or one group. */
internal data class SafeChoice(val mode: String = EVERYDAY, val categories: List<String> = emptyList(), val group: String = "") {
    companion object {
        const val EVERYDAY = "everyday"
        const val CHOSEN = "chosen"
        const val GROUP = "group"
    }
}

/** Safe to spend's figures for a day: today's [share] of the [pool], what's [left] of it, or how far [over]. */
internal data class SafeToSpend(val pool: Long, val spentToday: Long, val share: Long, val left: Long, val over: Long, val daysLeft: Int)

/** The days to the next income, and what everyday categories have a day until then. */
internal data class Payday(val income: WidgetIncome, val days: Int, val perDay: Long)

/** A day of the month on No-spend days. */
internal enum class DayMark { NONE, UNDER, OVER, TODAY, AHEAD }

/** The days before today with nothing spent, the run of them up to yesterday, every day of the month's mark, and the longest run among the days before today. */
internal data class NoSpend(val count: Int, val run: Int, val marks: List<DayMark>, val best: Int)

/** Spending against assigned, with where an even pace would be today. */
internal data class Pace(val assigned: Long, val spent: Long, val even: Long) {
    /** Above zero: under an even pace by this much; below: over it. */
    val under: Long get() = even - spent
}

/** A day of the bill calendar. */
internal data class CalendarDay(val date: LocalDate, val before: Boolean, val today: Boolean, val payment: Boolean, val short: Boolean, val income: Boolean)

/** The keypad widget's amount: digits that come in from the right as cents, as on the app's own keypad (1, 2, 5, 0 makes 12.50), nine at most. */
internal object KeypadText {
    const val MOST = 9
    const val DELETE = "delete"

    fun digits(text: String): String = text.filter { it in '0'..'9' }.trimStart('0').take(MOST)

    /** The text after a key: a digit, "00" or [DELETE]. Digits past the ninth are dropped. */
    fun press(key: String, text: String): String {
        val now = digits(text)
        if (key == DELETE) return now.dropLast(1)
        val added = digits(now + key.filter { it in '0'..'9' })
        return if (added.length >= now.length) added else now
    }

    fun cents(text: String): Long = digits(text).toLongOrNull() ?: 0L
}

internal class WidgetData(
    val month: String, val daysInMonth: Int, val name: String, val currency: String,
    val readyToAssign: Long, val needsCategory: Int, val assigned: Long, val activity: Long, val available: Long,
    val spendingAssigned: Long, val spendingSpent: Long, val spendingDays: List<Long>,
    val categories: List<WidgetCategory>, val upcoming: List<WidgetBill>, val payees: List<WidgetPayee>,
    private val engineNudges: List<WidgetNudge>,
    val format: WidgetFormat, val settings: WidgetSettings, val assistant: WidgetAssistant, val bankTexts: WidgetBankTexts,
    val writtenAt: Long, val language: String,
    /** The day the snapshot was worked out for. */
    val day: String = "",
    /** Whether the file has what the later widgets need (§8.1). One an earlier app wrote hasn't, until the app runs again. */
    val extended: Boolean = false,
    val accounts: List<WidgetAccount> = emptyList(), val cash: Long = 0, val netWorth: Long = 0, val runway: Int? = null,
    val recent: List<WidgetRecent> = emptyList(), val income: WidgetIncome? = null, val agenda: List<WidgetDue> = emptyList(),
    val usuals: List<WidgetUsual> = emptyList(), private val spendingToday: Long? = null, val spendingAverage: Long = 0,
    /**
     * The warning window the engine's bill nudges were worked out for (null in an earlier app's file: a
     * week's), and what Coming up and those nudges leave out, counted before their limits (0 there).
     */
    val billNudgeDays: Int? = null, private val moreBillsCounted: Int = 0, private val moreBillWarningsCounted: Int = 0,
    /** Envelopes' order, worked out by the engine (widgets.rs `attention_order`); null in an earlier app's file. */
    private val attentionOrder: List<String>? = null,
) {
    /** Whether the bill nudges were worked out for the window the settings choose. */
    val billWindowMatches: Boolean get() = (billNudgeDays ?: 7) == settings.billDays

    /** Short bills inside the window past the nudges shown: none with bill nudges off, or counted for another window. */
    val moreBillWarnings: Int get() = if (settings.bills && billWindowMatches) moreBillWarningsCounted.coerceAtLeast(0) else 0

    /**
     * How many days ahead the bill nudges looked: the window chosen, or until the app writes the file for it, the narrower
     * of that and the file's own (a week in an earlier app's). None with bill nudges switched off.
     */
    val billDaysChecked: Int? get() = if (settings.bills) minOf(settings.billDays, billNudgeDays ?: 7) else null

    /** Bills of the fortnight Coming up doesn't show on [today]: past the [shown] rows it has room for, and those the file counted past its eight. */
    fun moreBills(today: LocalDate, shown: Int): Int = (comingUp(today).size - shown).coerceAtLeast(0) + moreBillsCounted.coerceAtLeast(0)

    /**
     * Whether [bill] is overdue on [today]: by the day it was due, which only a later app's file says. An
     * earlier one's date may be the day it was written, which says nothing of when it was due.
     */
    fun overdue(bill: WidgetBill, today: LocalDate): Boolean {
        val due = bill.dueDate ?: return false
        return due < maxOf(day, today.toString())
    }

    /** The snapshot is of another month than [today]'s: its figures would be last month's. */
    fun stale(today: LocalDate): Boolean = month != YearMonth.from(today).toString()

    /** Days left in the month, [today] included. */
    fun daysLeft(today: LocalDate): Int = today.lengthOfMonth() - today.dayOfMonth + 1

    /** [category]'s Available shared over the days left, rounded down; only when there's some. */
    fun daily(category: WidgetCategory, today: LocalDate): Long? =
        category.available.takeIf { it > 0 && !category.payment && !category.loan }?.let { it / daysLeft(today) }

    fun category(id: String?): WidgetCategory? = id?.let { wanted -> categories.firstOrNull { it.id == wanted } }

    /** Groups in the budget's order, of categories a widget can show. */
    val groups: List<String> get() = categories.filter { it.ordinary }.map { it.group }.distinct()

    /**
     * Left to spend's category: the one chosen, while it's still there and shown; else the one spent
     * from most this week, then this month, then the first with money assigned. A loan's envelope,
     * held for its payments, is never picked for it.
     */
    fun leftToSpend(chosen: String?): WidgetCategory? {
        category(chosen)?.takeIf { !it.hidden }?.let { return it }
        val shown = categories.filter { it.ordinary && !it.loan }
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
        val shown = categories.filter { it.ordinary }
        val rows = when (choice.mode) {
            EnvelopeChoice.PINNED -> choice.pinned.mapNotNull { id -> shown.firstOrNull { it.id == id } }.ifEmpty { attention(shown) }
            EnvelopeChoice.GROUP -> shown.filter { it.group == choice.group }.ifEmpty { attention(shown) }
            else -> attention(shown)
        }
        return rows.take(count)
    }

    /** What needs attention first, in the engine's order; a file an earlier app wrote has none. */
    private fun attention(shown: List<WidgetCategory>): List<WidgetCategory> {
        val order = attentionOrder ?: return shown
        val byId = shown.associateBy { it.id }
        return order.mapNotNull { byId[it] }
    }

    /**
     * The nudges to show, most pressing first: the engine's, as the settings allow, with the
     * phone's own put in: bank texts after transactions without a category, then the assistant's
     * waiting cards and its note, each only when switched on.
     */
    fun nudges(): List<WidgetNudge> {
        // A narrower window than the file's: its bills inside it, until the app writes the file for it.
        val soon = runCatching { LocalDate.parse(day).plusDays(settings.billDays.toLong()).toString() }.getOrNull()
        val allowed = engineNudges.filter {
            when (it.kind) {
                "overAssigned", "overspent" -> settings.overspent
                "billShort" -> settings.bills && (billWindowMatches || (soon != null && (it.date ?: "") <= soon))
                "needsCategory" -> settings.needsCategory
                "runningOut" -> settings.runningOut
                "newMonth" -> settings.newMonth
                else -> false
            }
        }.toMutableList()
        // Short bills past the three, after the last of them: to Scheduled, where they all are.
        val lastBill = allowed.indexOfLast { it.kind == "billShort" }
        if (moreBillWarnings > 0 && lastBill >= 0) allowed.add(lastBill + 1, WidgetNudge("billShortMore", count = moreBillWarnings))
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

    // --- The later widgets' sums (§8.2), the same on both phones ---------------------------------

    /** Spent on [today]: nothing yet when the file is from an earlier day (after midnight, before the app has run). */
    fun spentToday(today: LocalDate): Long {
        if (day != today.toString()) return 0
        return spendingToday ?: maxOf(0L, (spendingDays.lastOrNull() ?: 0L) - (spendingDays.dropLast(1).lastOrNull() ?: 0L))
    }

    /**
     * Safe to spend's categories: the chosen ones, else the engine's everyday ones, else those bought from this month, else every
     * ordinary one. Besides the ones chosen by name, a loan's envelope never counts: its money is held for the loan.
     */
    fun safeCategories(choice: SafeChoice = SafeChoice()): List<WidgetCategory> {
        val shown = categories.filter { it.ordinary }
        val spendable = shown.filter { !it.loan }
        val chosen = when (choice.mode) {
            SafeChoice.CHOSEN -> choice.categories.mapNotNull { id -> shown.firstOrNull { it.id == id } }
            SafeChoice.GROUP -> spendable.filter { it.group == choice.group }
            else -> emptyList()
        }
        return chosen.ifEmpty { spendable.filter { it.everyday } }.ifEmpty { spendable.filter { it.purchases > 0 } }.ifEmpty { spendable }
    }

    /** What's left to spend today across [choice]'s categories: today's share of what they have, less what's been spent today. */
    fun safeToSpend(choice: SafeChoice, today: LocalDate): SafeToSpend {
        val among = safeCategories(choice)
        val pool = among.sumOf { maxOf(0L, it.available) }
        val spent = if (day == today.toString()) among.sumOf { it.spentToday } else 0L
        val days = daysLeft(today)
        val share = (pool + spent) / days
        return SafeToSpend(pool, spent, share, maxOf(0L, share - spent), maxOf(0L, spent - share), days)
    }

    /**
     * The days from [today] to the next income, and a day's money until then: the everyday pool over
     * those days (at least one), or over the days left in the month when the payday is after it.
     */
    fun payday(today: LocalDate): Payday? {
        val next = income ?: return null
        val date = runCatching { LocalDate.parse(next.date) }.getOrNull() ?: return null
        val days = maxOf(0L, ChronoUnit.DAYS.between(today, date)).toInt()
        val over = if (YearMonth.from(date) > YearMonth.from(today)) daysLeft(today) else maxOf(days, 1)
        return Payday(next, days, safeToSpend(SafeChoice(), today).pool / over)
    }

    /**
     * No-spend days: a day's spending is the running total's step that day (none known for a day
     * after the file's last). Counted: the days before [today] with none. Under an even day's share
     * (assigned over the days in the month) a day is [DayMark.UNDER], past it [DayMark.OVER].
     */
    fun noSpend(today: LocalDate): NoSpend {
        val share = spendingAssigned / maxOf(daysInMonth, 1)
        fun total(n: Int): Long = if (n <= 0) 0L else spendingDays.getOrNull(n - 1) ?: spendingDays.lastOrNull() ?: 0L
        val marks = (1..maxOf(daysInMonth, today.dayOfMonth)).map { n ->
            val spent = total(n) - total(n - 1)
            when {
                n > today.dayOfMonth -> DayMark.AHEAD
                n == today.dayOfMonth -> DayMark.TODAY
                spent <= 0 -> DayMark.NONE
                spent <= share -> DayMark.UNDER
                else -> DayMark.OVER
            }
        }
        val before = marks.take(today.dayOfMonth - 1)
        var best = 0
        var running = 0
        before.forEach { running = if (it == DayMark.NONE) running + 1 else 0; best = maxOf(best, running) }
        return NoSpend(before.count { it == DayMark.NONE }, before.takeLastWhile { it == DayMark.NONE }.size, marks, best)
    }

    /** Spending against assigned, and an even pace on [today]: assigned times the day of the month over the days in it. */
    fun paceOn(today: LocalDate): Pace = Pace(spendingAssigned, spendingSpent, spendingAssigned * today.dayOfMonth / maxOf(daysInMonth, 1))

    /** How full [category]'s target is, 0–100: the engine's figure, or what it has of what it asks for. */
    fun goalPercent(category: WidgetCategory): Int = (category.progress
        ?: if (category.targetRequired > 0) (category.targetFunded * 100 / category.targetRequired).toInt() else 0).coerceIn(0, 100)

    /** Goal's category: the one chosen, while it's there and shown; else the target nearest done that still needs money, else the first with a target. */
    fun goal(chosen: String?): WidgetCategory? {
        category(chosen)?.takeIf { !it.hidden }?.let { return it }
        val targets = categories.filter { it.ordinary && it.hasTarget }
        return targets.filter { it.needed > 0 }.maxByOrNull { goalPercent(it) } ?: targets.firstOrNull()
    }

    /**
     * What Coming up lists on [today], as iPhone's does: bills due that day or later, or still short of their money. A
     * later app's file keeps a late bill, with the day it was due, until it's entered; an earlier one's moved it to the
     * day it was written, so a past one there may have been entered since.
     */
    fun comingUp(today: LocalDate): List<WidgetBill> = upcoming.filter { it.date >= today.toString() || it.status == "short" || it.dueDate != null }

    /** Next bill's bill: the first Coming up lists. */
    fun nextBill(today: LocalDate): WidgetBill? = comingUp(today).firstOrNull()

    /** What's scheduled from [today] on, earliest first: the bill calendar's dots and the lines under it. */
    fun due(today: LocalDate): List<WidgetDue> = agenda.filter { it.date >= today.toString() }

    /** Accounts' one account: the one chosen, while it's there; else the first cash account of the budget's own. */
    fun account(chosen: String?): WidgetAccount? = chosen?.let { id -> accounts.firstOrNull { it.id == id } }
        ?: accounts.firstOrNull { it.kind == "cash" && it.onBudget } ?: accounts.firstOrNull { it.onBudget } ?: accounts.firstOrNull()

    /** The bill calendar: [weeks] rows of seven days from the week [today] is in, which starts on [firstDay]. */
    fun calendar(today: LocalDate, firstDay: DayOfWeek, weeks: Int = 5): List<List<CalendarDay>> {
        val start = today.with(TemporalAdjusters.previousOrSame(firstDay))
        val byDay = due(today).groupBy { it.date }
        return (0 until weeks).map { week ->
            (0 until 7).map { index ->
                val date = start.plusDays((week * 7 + index).toLong())
                val due = byDay[date.toString()].orEmpty()
                CalendarDay(date, date < today, date == today, due.any { !it.income }, due.any { !it.income && it.short }, due.any { it.income })
            }
        }
    }

    companion object {
        /** The file the app wrote, or null when there's none or it can't be read; `empty` for a phone with no budget yet. */
        fun parse(text: String?): WidgetData? = runCatching { text?.let { parse(JSONObject(it)) } }.getOrNull()

        fun parse(json: JSONObject): WidgetData? {
            if (json.optBoolean("empty")) return null
            val spending = json.optJSONObject("spending") ?: JSONObject()
            val assistant = json.optJSONObject("assistant") ?: JSONObject()
            val note = assistant.optJSONObject("note")
            val waiting = assistant.optJSONObject("waiting")
            val bank = json.optJSONObject("bankTexts")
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
                        it.optInt("purchases"), it.textOrNull("runsOut"), it.optLong("spentToday"), it.optBoolean("everyday"),
                        it.optLong("targetRequired"), it.optLong("targetFunded"), it.optBoolean("loan"))
                },
                upcoming = json.optJSONArray("upcoming").objects().map {
                    WidgetBill(it.optString("scheduleId"), it.optString("date"), it.optString("payee"), it.optLong("amount"),
                        it.textOrNull("categoryId"), it.textOrNull("categoryName"), it.optString("status"), it.optLong("short"),
                        it.textOrNull("dueDate"), it.textOrNull("fundingStatus"), it.longOrNull("shortfall"), it.textOrNull("loanAccountId"))
                },
                payees = json.optJSONArray("payees").objects().map {
                    WidgetPayee(it.optString("payee"), it.optString("accountId"), it.textOrNull("categoryId"), it.textOrNull("categoryName"), it.optLong("amount"), it.optInt("count"))
                },
                engineNudges = json.optJSONArray("nudges").objects().map {
                    WidgetNudge(it.optString("kind"), it.textOrNull("categoryId"), it.textOrNull("name"), it.longOrNull("amount"), it.textOrNull("date"),
                        it.intOrNull("count"), it.textOrNull("payee"), it.textOrNull("scheduleId"), it.optJSONArray("payees").strings(),
                        it.longOrNull("pace"), it.longOrNull("daily"), it.optBoolean("coverable"), dueDate = it.textOrNull("dueDate"))
                },
                format = WidgetFormat.from(json.optJSONObject("format")),
                settings = WidgetSettings.from(json.optJSONObject("prefs")),
                assistant = WidgetAssistant(assistant.optBoolean("connected"), waiting?.optInt("count") ?: 0, waiting?.textOrNull("threadId"),
                    waiting?.optJSONArray("titles").strings(), note?.textOrNull("text"), note?.textOrNull("threadId"), note?.textOrNull("writtenAt")),
                // A file from before "setUp" was written counted reading as set up.
                bankTexts = bank?.let {
                    WidgetBankTexts(it.optInt("waiting"), it.optInt("out"), it.optInt("in"), it.optBoolean("reading"),
                        it.optBoolean("setUp", it.optBoolean("reading")), it.optInt("unread"))
                } ?: WidgetBankTexts(known = false),
                writtenAt = json.optLong("writtenAt"), language = json.optString("language", "en"),
                day = json.optString("today"), extended = json.has("accounts") && json.has("agenda"),
                accounts = json.optJSONArray("accounts").objects().map {
                    WidgetAccount(it.optString("id"), it.optString("name"), it.optString("kind", "cash"), it.optBoolean("onBudget"), it.optLong("balance"))
                },
                cash = json.optLong("cash"), netWorth = json.optLong("netWorth"), runway = json.intOrNull("runway"),
                recent = json.optJSONArray("recent").objects().map {
                    WidgetRecent(it.optString("id"), it.optString("date"), it.optString("payee"), it.optLong("amount"), it.optString("accountId"),
                        it.optString("accountName"), it.textOrNull("categoryName"), it.textOrNull("transferAccount"), it.optBoolean("split"),
                        it.textOrNull("subcategoryName"))
                },
                income = json.optJSONObject("income")?.let {
                    WidgetIncome(it.optString("date"), it.optString("payee"), it.optLong("amount"), it.textOrNull("scheduleId"), it.optBoolean("estimated"))
                },
                agenda = json.optJSONArray("agenda").objects().map {
                    WidgetDue(it.optString("date"), it.optString("payee"), it.optLong("amount"), it.optBoolean("income"), it.optBoolean("short"))
                },
                usuals = json.optJSONArray("usuals").objects().map {
                    WidgetUsual(it.optString("payee"), it.optLong("amount"), it.optString("accountId"), it.optString("categoryId"), it.optString("categoryName"), it.optInt("count"),
                        it.textOrNull("subcategoryId"), it.textOrNull("subcategoryName"))
                }.filter { it.payee.isNotEmpty() && it.amount > 0 && it.accountId.isNotEmpty() && it.categoryId.isNotEmpty() },
                spendingToday = spending.longOrNull("today"), spendingAverage = spending.optLong("average"),
                billNudgeDays = json.intOrNull("billNudgeDays"), moreBillsCounted = json.optInt("moreBills"),
                moreBillWarningsCounted = json.optInt("moreBillWarnings"),
                attentionOrder = if (json.has("attention")) json.optJSONArray("attention").strings() else null,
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
