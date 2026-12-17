package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import java.time.DayOfWeek
import java.time.Duration
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.temporal.TemporalAdjusters

/*
 * The guide for someone new to envelope budgeting (docs/plans/learn-the-method.md and
 * learn-the-method-2.md), all but the drawing: what's kept on the device, the engine's lessons, tips,
 * explanations, first month and check-in read from its JSON, its sentences with their amounts and
 * months filled in, which of a page's tour stops are on screen and where the bubble for one goes, a
 * form's tour (its stops, when it starts by itself, how far to scroll to each), practice's tasks and the
 * weekly reminder's time. The engine (guide*.rs) decides what's taught and when.
 */

/**
 * What the guide keeps on this device, never synced or sent (NativePreferences' keys): the tips
 * already seen and the switch, the lessons done, the practice budget and the one to go back to, the
 * practice tasks done, the first month's milestones, its ticks and whether it's hidden, the weekly
 * reminder, and the forms whose tour has started by itself. Lists are comma-separated ids.
 */
internal object GuideMemory {
    const val SEEN = "guide.seen"
    const val TIPS = "guide.tips"
    const val LESSONS = "guide.lessons"
    const val PRACTICE = "guide.practice"
    const val PRACTICE_FROM = "guide.practiceFrom"
    const val TASKS = "guide.tasks"
    /** Each of the first month's keys is per budget: it ends `.<budget key>` (budgetKey). */
    const val MILESTONES = "guide.milestones"
    const val TICKS = "guide.ticks"
    const val JOURNEY_HIDDEN = "guide.journeyHidden"
    const val REMINDER = "guide.reminder"
    /** The reminder's day (ISO: Monday 1 to Sunday 7), hour and minute on this phone; the one a job
     *  waits for (epoch milliseconds), and the last one shown, so a reminder is shown once. */
    const val REMINDER_WEEKDAY = "guide.reminder.weekday"
    const val REMINDER_HOUR = "guide.reminder.hour"
    const val REMINDER_MINUTE = "guide.reminder.minute"
    const val REMINDER_PLANNED = "guide.reminder.planned"
    const val REMINDER_SHOWN = "guide.reminder.shown"
    /** The forms (FormTours) whose tour has started by itself on this device: each does once. */
    const val FORMS = "guide.forms"
    /** How budgeting works, the minute lesson: done once its last card (its question) has shown, from anywhere. */
    const val MINUTE_LESSON = "minute"
    /** Said to guideTip with the tips seen once the minute lesson is done: its welcome then leads with the tour. */
    const val MINUTE_DONE = "minuteDone"

    fun parseSeen(value: String?): Set<String> = parseIds(value)
    fun formatSeen(ids: Set<String>): String = formatIds(ids)

    fun parseIds(value: String?): Set<String> =
        value.orEmpty().split(',').map(String::trim).filter(String::isNotEmpty).toCollection(LinkedHashSet())

    fun formatIds(ids: Set<String>): String = ids.map(String::trim).filter { it.isNotEmpty() && ',' !in it }.distinct().joinToString(",")

    /** On unless it says "off", so a device that never touched the switch has tips. */
    fun tipsOn(value: String?): Boolean = value?.trim() != "off"

    fun tipsValue(on: Boolean): String = if (on) "on" else "off"

    /** Off unless it says "on": the weekly reminder (and the first-month card's hiding) are chosen, never assumed. */
    fun chosen(value: String?): Boolean = value?.trim() == "on"

    /**
     * A budget's own key for its first month, from the open budget's identity (its database in the
     * library, ".../budgets/<library id>/budget.sqlite3"): its library id, the folder it's kept in, so
     * practice or a second budget never ticks another's milestones. A database named for itself rather
     * than kept in a folder of its own is known by its name. Anything but letters, digits, `-` and `_` is
     * left out; none at all is "budget".
     */
    fun budgetKey(identity: String?): String {
        val parts = identity.orEmpty().split('/').filter(String::isNotEmpty)
        val name = parts.lastOrNull().orEmpty().substringBefore('.')
        val key = if (name == "budget" && parts.size >= 2) parts[parts.size - 2] else name
        return key.filter { it.isLetterOrDigit() || it == '-' || it == '_' }.ifEmpty { "budget" }
    }

    /** One of the first month's keys for a budget: "guide.milestones.<budget key>". */
    fun forBudget(key: String, budget: String): String = "$key.$budget"
}

/**
 * What guideTip is told this device has seen: the tips closed or followed, and "minuteDone" once How
 * budgeting works has been finished here (its last card shown, on the first screen or anywhere else).
 */
internal fun tipSeen(seen: Set<String>, lessonsDone: Set<String>): List<String> =
    seen.toList() + listOfNotNull(GuideMemory.MINUTE_DONE.takeIf { GuideMemory.MINUTE_LESSON in lessonsDone && it !in seen })

/** The guide's cards at the top of Budget, of which one shows at a time (guideCard). */
internal enum class GuideCard { Practice, Tip, FirstMonth }

/**
 * Which guide card Budget shows at its top, if any: practice's bar in the practice budget (it has no tips
 * or first month), otherwise a tip when one is due ([tipDue]), otherwise the first month's card while
 * there is one. A tip closed or acted on makes way for the first month again.
 */
internal fun guideCard(practicing: Boolean, tipDue: Boolean, firstMonth: Boolean): GuideCard? = when {
    practicing -> GuideCard.Practice
    tipDue -> GuideCard.Tip
    firstMonth -> GuideCard.FirstMonth
    else -> null
}

/** A tip shows on Budget only in today's month, and only while the switch is on. */
internal fun tipsShown(month: String, thisMonth: String, on: Boolean): Boolean = on && month == thisMonth

/** A piece of a sentence once its markers are filled: its text, and whether it's an amount (drawn bold). */
internal data class PhrasePart(val text: String, val amount: Boolean)

private val marker = Regex("""\{(amount[23]?|month2?)\}""")

/**
 * A sentence of the engine's with its markers filled in (guide::Phrase): `{amount}`, `{amount2}` and
 * `{amount3}` with [amounts] in the app's money format, `{month}` and `{month2}` with [months]' names.
 * Amounts come out as parts of their own, for the app to draw in bold. A marker with nothing to fill
 * it is left as it is, rather than a blank in the sentence.
 */
internal fun fillPhrase(text: String, amounts: List<String>, months: List<String>): List<PhrasePart> {
    val parts = ArrayList<PhrasePart>()
    var at = 0
    fun plain(until: Int) {
        if (until <= at) return
        val piece = text.substring(at, until)
        // Next to a plain part already there (a marker left unfilled before it), it joins that one.
        if (parts.lastOrNull()?.amount == false) parts[parts.lastIndex] = PhrasePart(parts.last().text + piece, false) else parts += PhrasePart(piece, false)
    }
    marker.findAll(text).forEach { match ->
        val name = match.groupValues[1]
        val index = name.last().digitToIntOrNull()?.minus(1) ?: 0
        val amount = name.startsWith("amount")
        val fill = (if (amount) amounts else months).getOrNull(index) ?: return@forEach
        plain(match.range.first)
        parts += PhrasePart(fill, amount)
        at = match.range.last + 1
    }
    plain(text.length)
    return parts
}

/**
 * A tip's sentence with the engine's markers filled in: `{amount}` with the amount in the app's money
 * format, `{month}` with the month's name. A marker with nothing to fill it is left as it is.
 */
internal fun fillTip(text: String, amount: String?, month: String?): String =
    fillPhrase(text, listOfNotNull(amount), listOfNotNull(month)).joinToString("") { it.text }

/** A sentence from the engine with the amounts (cents) and months ("2026-10") its markers stand for. */
internal data class Phrase(val text: String, val amounts: List<Long> = emptyList(), val months: List<String> = emptyList())

/**
 * What a button of the guide does, and its words. The engine's kinds: "lesson" (the minute lesson),
 * "learn" (Learn at a lesson), "tour", "cover", "assign", "fund", "target", "categorize",
 * "reconcile", "add", "import", "addAccount", "tick", "guide" (the website) and "done".
 */
internal data class TipAction(val kind: String, val label: String)

/** The one tip a budget is at (guide::tip), as the engine sends it. [amount] is the first of [amounts]. */
internal data class GuideTip(val id: String, val title: String, val text: String, val action: TipAction, val other: TipAction?,
                             val amount: Long?, val categoryId: String?, val path: String?, val amounts: List<Long> = listOfNotNull(amount),
                             val months: List<String> = emptyList(), val accountId: String? = null, val lesson: String? = null)

private fun JSONObject.textOrNull(key: String): String? = if (has(key) && !isNull(key)) optString(key).takeIf { it.isNotEmpty() } else null
private fun JSONArray?.longs(): List<Long> = (0 until (this?.length() ?: 0)).map { this!!.optLong(it) }
private fun JSONArray?.texts(): List<String> = (0 until (this?.length() ?: 0)).mapNotNull { this!!.optString(it).takeIf(String::isNotEmpty) }
private fun JSONArray?.objects(): List<JSONObject> = (0 until (this?.length() ?: 0)).mapNotNull { this!!.optJSONObject(it) }

private fun tipAction(value: JSONObject?): TipAction? {
    val kind = value?.textOrNull("kind") ?: return null
    return TipAction(kind, value.textOrNull("label") ?: "")
}

/** A sentence and its fillings, as the engine sends a Phrase. */
internal fun parsePhrase(value: JSONObject?): Phrase? {
    val text = value?.textOrNull("text") ?: return null
    return Phrase(text, value.optJSONArray("amounts").longs(), value.optJSONArray("months").texts())
}

/** The engine's tip, or none: a reply without one (null, or `{"items": null}` as a query wraps it) is none. */
internal fun parseTip(value: JSONObject?): GuideTip? {
    val id = value?.textOrNull("id") ?: return null
    val action = tipAction(value.optJSONObject("action")) ?: return null
    val amount = if (value.has("amount") && !value.isNull("amount")) value.optLong("amount") else null
    // A first version's tip has only `amount`.
    val amounts = value.optJSONArray("amounts").longs().ifEmpty { listOfNotNull(amount) }
    return GuideTip(id, value.textOrNull("title") ?: "", value.textOrNull("text") ?: "", action, tipAction(value.optJSONObject("other")),
        amount ?: amounts.firstOrNull(), value.textOrNull("categoryId"), value.textOrNull("path"), amounts, value.optJSONArray("months").texts(),
        value.textOrNull("accountId"), value.textOrNull("lesson"))
}

/** A line of a card's example: an amount in cents, what it was before a change, and its tone ("positive", "negative", "attention"). */
internal data class LessonRow(val label: String, val amount: Long, val before: Long?, val tone: String?)

/** One card of a lesson (guide::lesson, and Learn's lessons). */
internal data class LessonCard(val id: String, val title: String, val text: String, val rows: List<LessonRow>, val total: LessonRow?)

private fun lessonRow(value: JSONObject?): LessonRow? {
    if (value == null) return null
    return LessonRow(value.textOrNull("label") ?: "", value.optLong("amount"),
        if (value.has("before") && !value.isNull("before")) value.optLong("before") else null, value.textOrNull("tone"))
}

private fun lessonCards(cards: JSONArray?): List<LessonCard> = (0 until (cards?.length() ?: 0)).mapNotNull { index ->
    val card = cards!!.optJSONObject(index) ?: return@mapNotNull null
    val rows = card.optJSONArray("rows")
    LessonCard(card.textOrNull("id") ?: "$index", card.textOrNull("title") ?: "", card.textOrNull("text") ?: "",
        (0 until (rows?.length() ?: 0)).mapNotNull { lessonRow(rows!!.optJSONObject(it)) }, lessonRow(card.optJSONObject("total")))
}

/** The lesson's cards from the engine's `{cards: [...]}`, in order. */
internal fun parseLesson(value: JSONObject?): List<LessonCard> = lessonCards(value?.optJSONArray("cards"))

/** A lesson's question: three answers, which one is right, and why (whatever is chosen, nothing is scored or kept). */
internal data class Question(val text: String, val answers: List<String>, val right: Int, val why: String)

/** A lesson of Learn: its cards, its question, the practice task its Try it starts and the page whose tour it offers. */
internal data class LearnLesson(val id: String, val title: String, val summary: String, val cards: List<LessonCard>, val question: Question?,
                                val task: String?, val tour: String?) {
    /** The steps of the player: each card, then the question. */
    val steps: Int get() = cards.size + if (question != null) 1 else 0
}

internal data class LearnTrack(val id: String, val title: String, val lessons: List<LearnLesson>)

/** A word of the glossary, in a line or two, with the lesson that explains it. */
internal data class Term(val id: String, val term: String, val text: String, val lesson: String?)

/** A practice task's words: what to do, and what to notice once it's done. */
internal data class TaskWords(val id: String, val title: String, val hint: String, val done: String)

/** A page's tour as the engine words it: its stops in order, each pointing at that page's own control. */
internal data class PageTour(val page: String, val title: String, val stops: List<TourStop>)

/**
 * All of Learn (guide::content::learn): the four tracks, the glossary, the pages' tours, practice's
 * tasks and the forms' tours (a [PageTour] each, its page the form: FormTours' names).
 */
internal data class Learn(val tracks: List<LearnTrack>, val glossary: List<Term>, val tours: List<PageTour>, val tasks: List<TaskWords>,
                          val forms: List<PageTour> = emptyList()) {
    val lessons: List<LearnLesson> get() = tracks.flatMap { it.lessons }
    fun lesson(id: String?): LearnLesson? = id?.let { wanted -> lessons.firstOrNull { it.id == wanted } }
    fun tour(page: String): PageTour? = tours.firstOrNull { it.page == page }
    fun form(name: String): PageTour? = forms.firstOrNull { it.page == name }
}

/** Learn as the engine sends it, or none when it couldn't say. */
internal fun parseLearn(value: JSONObject?): Learn? {
    val tracks = value?.optJSONArray("tracks").objects().map { track ->
        LearnTrack(track.textOrNull("id") ?: "", track.textOrNull("title") ?: "", track.optJSONArray("lessons").objects().map { lesson ->
            val question = lesson.optJSONObject("question")?.let { q ->
                val answers = q.optJSONArray("answers").texts()
                Question(q.textOrNull("text") ?: "", answers, q.optInt("right").coerceIn(0, (answers.size - 1).coerceAtLeast(0)), q.textOrNull("why") ?: "")
            }?.takeIf { it.answers.isNotEmpty() }
            LearnLesson(lesson.textOrNull("id") ?: "", lesson.textOrNull("title") ?: "", lesson.textOrNull("summary") ?: "",
                lessonCards(lesson.optJSONArray("cards")), question, lesson.textOrNull("task"), lesson.textOrNull("tour"))
        })
    }
    if (tracks.isEmpty()) return null
    val json: JSONObject = value!!
    val glossary = json.optJSONArray("glossary").objects().map { Term(it.textOrNull("id") ?: "", it.textOrNull("term") ?: "", it.textOrNull("text") ?: "", it.textOrNull("lesson")) }
    fun tours(key: String, target: (String, String) -> String) = json.optJSONArray(key).objects().map { tour ->
        val page = tour.textOrNull("page") ?: ""
        PageTour(page, tour.textOrNull("title") ?: "", tour.optJSONArray("stops").objects().mapNotNull { stop ->
            val id = stop.textOrNull("id") ?: return@mapNotNull null
            TourStop(id, target(page, id), stop.textOrNull("text"))
        })
    }
    val tasks = json.optJSONArray("tasks").objects().map { TaskWords(it.textOrNull("id") ?: "", it.textOrNull("title") ?: "", it.textOrNull("hint") ?: "", it.textOrNull("done") ?: "") }
    // An engine from before the forms' tours has none: the forms then have no ? and no tour.
    return Learn(tracks, glossary, tours("tours", ::pageTarget), tasks, tours("forms", ::formTarget))
}

/** A line of "How it adds up": its label and the amount, signed as it counts. */
internal data class ExplainLine(val label: String, val amount: Long)

/** How a number on Budget adds up (guide::explain): the lines, the total they make, what it means, what to do and the lesson. */
internal data class Explanation(val title: String, val lines: List<ExplainLine>, val total: ExplainLine, val says: List<Phrase>, val action: TipAction?,
                                val lesson: String?, val categoryId: String?)

internal fun parseExplanation(value: JSONObject?): Explanation? {
    val total = value?.optJSONObject("total") ?: return null
    return Explanation(value.textOrNull("title") ?: "", value.optJSONArray("lines").objects().map { ExplainLine(it.textOrNull("label") ?: "", it.optLong("amount")) },
        ExplainLine(total.textOrNull("label") ?: "", total.optLong("amount")), value.optJSONArray("says").objects().mapNotNull(::parsePhrase),
        tipAction(value.optJSONObject("action")), value.textOrNull("lesson"), value.textOrNull("categoryId"))
}

/** A milestone of the first month (guide::journey): done or not, its way on and a second one ("That's all of them"). */
internal data class Milestone(val id: String, val title: String, val text: String, val done: Boolean, val action: TipAction, val other: TipAction?, val lesson: String?)

internal data class Journey(val milestones: List<Milestone>, val summary: Phrase?) {
    /** How many are done, and the first that isn't. */
    val doneCount: Int get() = milestones.count { it.done }
    val next: Milestone? get() = milestones.firstOrNull { !it.done }

    /** With [kept] done as well: a milestone stays done once it has been, whatever the budget says now. */
    fun keeping(kept: Set<String>): Journey = copy(milestones = milestones.map { if (!it.done && it.id in kept) it.copy(done = true) else it })
}

/**
 * Whether the budget's record of money moves (its `moneyMoves`, as the engine keeps them) has money
 * moved from one category straight to another: a "move" that took from one and gave to another. The
 * first month's "The plan bent" counts it however it was done: the move sheet, a tip's or the check-in's
 * Cover it, or the assistant's proposal.
 */
internal fun movedBetweenCategories(moves: JSONArray?): Boolean = moves.objects().any { move ->
    val amounts = move.optJSONArray("changes").objects().map { it.optLong("amount") }
    move.optString("kind") == "move" && amounts.any { it > 0 } && amounts.any { it < 0 }
}

/**
 * What the first month's card tells the engine is done (guideJourney's `ticks`): what the app recorded
 * ("accounts", "moved") and the milestones this device keeps done once they were, in that order, once each.
 */
internal fun journeyTicks(ticks: Set<String>, kept: Set<String>): List<String> = (ticks + kept).filter(String::isNotBlank).distinct()

/** The first month's card, or none on a budget that isn't new (the engine's null, as a query wraps it). */
internal fun parseJourney(value: JSONObject?): Journey? {
    val milestones = value?.optJSONArray("milestones").objects().mapNotNull { m ->
        val id = m.textOrNull("id") ?: return@mapNotNull null
        Milestone(id, m.textOrNull("title") ?: "", m.textOrNull("text") ?: "", m.optBoolean("done"), tipAction(m.optJSONObject("action")) ?: TipAction("done", ""),
            tipAction(m.optJSONObject("other")), m.textOrNull("lesson"))
    }
    if (milestones.isEmpty()) return null
    return Journey(milestones, parsePhrase(value!!.optJSONObject("summary")))
}

/** A step of the weekly check-in (guide::checkin): done when there's nothing to do in it this week. */
internal data class CheckinStep(val id: String, val title: String, val detail: Phrase, val done: Boolean, val action: TipAction?, val other: TipAction?,
                                val accountId: String?, val categoryId: String?)

internal data class Checkin(val steps: List<CheckinStep>, val closing: Phrase)

internal fun parseCheckin(value: JSONObject?): Checkin? {
    val steps = value?.optJSONArray("steps").objects().map { s ->
        CheckinStep(s.textOrNull("id") ?: "", s.textOrNull("title") ?: "", parsePhrase(s.optJSONObject("detail")) ?: Phrase(""), s.optBoolean("done"),
            tipAction(s.optJSONObject("action")), tipAction(s.optJSONObject("other")), s.textOrNull("accountId"), s.textOrNull("categoryId"))
    }
    if (steps.isEmpty()) return null
    return Checkin(steps, parsePhrase(value!!.optJSONObject("closing")) ?: Phrase(""))
}

/** Which practice tasks the budget shows done (guide::practice::tasks), in order; a query wraps the list in `items`. */
internal fun parseTasks(value: JSONObject?): List<Pair<String, Boolean>> =
    value?.optJSONArray("items").objects().mapNotNull { t -> t.textOrNull("id")?.let { it to t.optBoolean("done") } }

/**
 * The practice task the bar shows: the one picked, while it's one of [order], else the first not done.
 * None once every task is done.
 */
internal fun practiceTask(order: List<String>, done: Set<String>, picked: String?): String? =
    picked?.takeIf { it in order } ?: order.firstOrNull { it !in done }

/** The task after [current] that isn't done yet, going round to the start; none when every one is done. */
internal fun nextTask(order: List<String>, done: Set<String>, current: String?): String? {
    val from = order.indexOf(current)
    return (1..order.size).map { order[(from + it).mod(order.size)] }.firstOrNull { it !in done && it != current }
}

/**
 * When the weekly check-in's reminder comes, kept on this phone (never synced): a day of the week and a
 * time on its clock. Sunday at 18:00 until one is chosen.
 */
internal data class ReminderTime(val day: DayOfWeek = DayOfWeek.SUNDAY, val hour: Int = 18, val minute: Int = 0) {
    companion object {
        val STANDARD = ReminderTime()

        /** From what's kept: an ISO weekday (Monday 1 to Sunday 7), an hour and a minute; any part missing or out of range is the default's. */
        fun of(weekday: Int?, hour: Int?, minute: Int?) = ReminderTime(
            weekday?.takeIf { it in 1..7 }?.let(DayOfWeek::of) ?: STANDARD.day,
            hour?.takeIf { it in 0..23 } ?: STANDARD.hour,
            minute?.takeIf { it in 0..59 } ?: STANDARD.minute,
        )
    }
}

/** How late a missed reminder may still come (the phone was off, or asleep, at the time): later the same evening, not the next day. */
internal val REMINDER_GRACE: Duration = Duration.ofHours(6)

/**
 * The reminder on [date] at [at]'s time on [zone]'s clock. A time the clocks skip that day is the first
 * time after the gap (02:30 when they go from 02:00 to 03:00 is 03:00); one they repeat is the first of
 * the two, so it comes once.
 */
internal fun reminderOn(date: LocalDate, at: ReminderTime, zone: ZoneId): ZonedDateTime {
    val local = date.atTime(at.hour, at.minute)
    val rules = zone.rules
    return if (rules.getValidOffsets(local).isEmpty()) ZonedDateTime.ofInstant(rules.getTransition(local).instant, zone)
    else ZonedDateTime.ofLocal(local, zone, rules.getValidOffsets(local).first())
}

/**
 * When the weekly check-in's reminder next comes: [at] (Sunday at 18:00 unless another was chosen) on this
 * phone's clock, the first one after [now]. On the clock, not after a fixed number of hours, so a change of
 * the clocks or of time zone keeps it at the time chosen.
 */
internal fun nextReminder(now: ZonedDateTime, at: ReminderTime = ReminderTime.STANDARD): ZonedDateTime {
    var date = now.toLocalDate().with(TemporalAdjusters.nextOrSame(at.day))
    while (true) {
        val next = reminderOn(date, at, now.zone)
        if (next.isAfter(now)) return next
        date = date.plusWeeks(1)
    }
}

/** The last reminder due at or before [now]. */
internal fun lastReminder(now: ZonedDateTime, at: ReminderTime): ZonedDateTime {
    var date = now.toLocalDate().with(TemporalAdjusters.previousOrSame(at.day))
    while (true) {
        val last = reminderOn(date, at, now.zone)
        if (!last.isAfter(now)) return last
        date = date.minusWeeks(1)
    }
}

/**
 * The reminder to wait for at [now], given the last one shown ([shown], epoch milliseconds): the last one
 * due when it was missed (not shown, and not more than [REMINDER_GRACE] ago), else the next.
 */
internal fun reminderTarget(now: ZonedDateTime, at: ReminderTime, shown: Long): ZonedDateTime {
    val last = lastReminder(now, at)
    val missed = last.toInstant().toEpochMilli() > shown && !Duration.between(last, now).minus(REMINDER_GRACE).isPositive
    return if (missed) last else nextReminder(now, at)
}

/**
 * Whether a job asked for the reminder at [expected] (epoch milliseconds) shows it at [now]: only when that
 * is the last one due on the clock and time chosen now (a job from before a change of either is obsolete),
 * it hasn't been shown ([shown]) and it isn't long past.
 */
internal fun reminderDue(now: ZonedDateTime, at: ReminderTime, expected: Long, shown: Long): Boolean {
    val last = lastReminder(now, at)
    val millis = last.toInstant().toEpochMilli()
    return expected == millis && millis > shown && !Duration.between(last, now).minus(REMINDER_GRACE).isPositive
}

/**
 * The transaction form's line under the category: money coming in with a category of its own is a
 * refund to it, not income for Unassigned. Not for a transfer or a split, which have their own words.
 */
internal fun refundLine(direction: String, categorized: Boolean, transfer: Boolean, split: Boolean): Boolean =
    direction == "in" && categorized && !transfer && !split

/**
 * The transaction form's line for a transfer that takes money out of the budget into a tracking account
 * (an investment, a loan): that's spending, so it needs a category. Seen from either account's side.
 */
internal fun leavesBudget(direction: String, accountTracking: Boolean, transferTracking: Boolean): Boolean =
    accountTracking != transferTracking && (if (accountTracking) direction == "in" else direction == "out")

/**
 * What each page's help offers besides its tour (the engine words the lessons and the glossary; the
 * app knows which belong with which of its pages): the lessons whose tour is that page come first.
 */
internal object PageHelp {
    const val BUDGET = "budget"
    const val TRANSACTIONS = "transactions"
    const val ACCOUNTS = "accounts"
    const val REPORTS = "reports"

    private val lessons = mapOf(
        BUDGET to listOf("minute", "numbers", "unassigned", "overspend", "bills", "targets"),
        TRANSACTIONS to listOf("adding", "importing", "income", "future", "repeating"),
        ACCOUNTS to listOf("accounts", "tracking", "starting", "reconcile", "cardDebt", "loans"),
        REPORTS to listOf("reports", "ahead"),
    )
    private val words = mapOf(
        BUDGET to listOf("unassigned", "assigned", "activity", "available", "carried", "overspent", "overspentCard", "payment", "target", "needed", "underfunded", "quickAssign", "hidden"),
        TRANSACTIONS to listOf("transfer", "income", "refund", "payee", "memo", "split", "cleared", "needsCategory", "scheduled"),
        ACCOUNTS to listOf("budgetAccount", "trackingAccount", "cleared", "reconciled", "adjustment", "transfer"),
        REPORTS to listOf("cashAge", "activity", "budgetAccount", "trackingAccount"),
    )

    fun lessons(page: String, learn: Learn): List<LearnLesson> {
        val all = learn.lessons
        val own = all.filter { it.tour == page }
        return (own + lessons[page].orEmpty().mapNotNull { id -> all.firstOrNull { it.id == id } }).distinctBy { it.id }
    }

    fun words(page: String, learn: Learn): List<Term> = words[page].orEmpty().mapNotNull { id -> learn.glossary.firstOrNull { it.id == id } }
}

/** A rectangle on the screen, in pixels from its top left (never mirrored for right to left). */
internal data class Area(val left: Float, val top: Float, val right: Float, val bottom: Float) {
    val width get() = right - left
    val height get() = bottom - top
    val isEmpty get() = right <= left || bottom <= top
    val centerX get() = (left + right) / 2

    /** Whether [other] is wholly inside this, give or take [slack] pixels of rounding. */
    fun holds(other: Area, slack: Float = 1f): Boolean =
        !other.isEmpty && other.left >= left - slack && other.top >= top - slack && other.right <= right + slack && other.bottom <= bottom + slack

    /** The part of this that's inside [other] too (empty when they don't meet). */
    fun within(other: Area): Area = Area(maxOf(left, other.left), maxOf(top, other.top), minOf(right, other.right), minOf(bottom, other.bottom))
}

/** A stop of a tour: which one, the target on the page it points at, and what it says when the engine words it (the other pages' tours). */
internal data class TourStop(val name: String, val target: String, val text: String? = null)

/** A page's tour target for one of the engine's stops: adding a transaction is the one add button, over Budget and Transactions alike. */
internal fun pageTarget(page: String, stop: String): String = if (stop == TourStops.ADD && page == PageHelp.TRANSACTIONS) TourStops.ADD else "$page:$stop"

/** Tour targets in a page's top bar: on screen however far the page under it has scrolled. */
internal val barTargets = setOf(pageTarget(PageHelp.TRANSACTIONS, "search"), pageTarget(PageHelp.ACCOUNTS, "add"))

/**
 * The stops of another page's tour that are on screen, in the engine's order: a control in the page's
 * bar anywhere in [window], anything else wholly below [top] (the bar's foot), not scrolled under the
 * bar's glass. A stop the page has no control for is left out.
 */
internal fun pageStops(stops: List<TourStop>, targets: Map<String, Area>, window: Area, top: Float): List<TourStop> =
    stops.filter { stop -> targets[stop.target]?.let { (if (stop.target in barTargets) window else window.copy(top = top)).holds(it) } == true }

/** The tour of the Budget page, in order: Unassigned, a category's Assigned and Available, adding a transaction, the month. */
internal object TourStops {
    const val UNASSIGNED = "unassigned"
    const val ASSIGNED = "assigned"
    const val AVAILABLE = "available"
    const val ADD = "add"
    const val MONTH = "month"
    /** The budget list's own place, which the list's stops have to be inside. */
    const val LIST = "list"

    fun assigned(category: String) = "$ASSIGNED:$category"
    fun available(category: String) = "$AVAILABLE:$category"
}

/**
 * The stops that are on screen, in order. Unassigned and a category's two figures are in the list,
 * so they count only wholly inside [list] (the list's room between the bar over it and the dock or
 * the add button under it); the category is the first of [rows] (in the page's order) whose figures
 * both are. Adding a transaction and the month are in the bars, and count when they're in [window].
 * A stop whose target isn't there (no categories yet, no account to add to) is left out.
 */
internal fun tourStops(targets: Map<String, Area>, rows: List<String>, list: Area?, window: Area): List<TourStop> {
    val add = targets[TourStops.ADD]?.takeIf { !it.isEmpty && window.holds(it) }
    // Nothing in the list counts behind the add button floating over its foot. Beside the list (in the rail
    // of a large screen, an unfolded Fold) it covers none of it, however high it stands.
    val over = add?.takeIf { list != null && it.top < list.bottom && it.bottom > list.top && it.left < list.right && it.right > list.left }
    val room = list?.let { area -> over?.let { area.copy(bottom = minOf(area.bottom, it.top)) } ?: area }
    fun inList(id: String) = room != null && targets[id]?.let(room::holds) == true
    val category = rows.firstOrNull { inList(TourStops.assigned(it)) && inList(TourStops.available(it)) }
    return buildList {
        if (inList(TourStops.UNASSIGNED)) add(TourStop(TourStops.UNASSIGNED, TourStops.UNASSIGNED))
        if (category != null) {
            add(TourStop(TourStops.ASSIGNED, TourStops.assigned(category)))
            add(TourStop(TourStops.AVAILABLE, TourStops.available(category)))
        }
        if (add != null) add(TourStop(TourStops.ADD, TourStops.ADD))
        if (targets[TourStops.MONTH]?.takeIf { !it.isEmpty && window.holds(it) } != null) add(TourStop(TourStops.MONTH, TourStops.MONTH))
    }
}

/** Where a stop's bubble goes: its top left, and whether it's under the target (else over it). */
internal data class BubblePlace(val x: Float, val y: Float, val below: Boolean)

/**
 * The bubble for [target], [width] by [height]: under it when it fits there, over it when it fits
 * there instead, else on the side with more room, kept inside [window] by [margin], [gap] from the
 * target; across, centred on the target as far as the window's edges let it.
 */
internal fun placeBubble(target: Area, width: Float, height: Float, window: Area, margin: Float, gap: Float): BubblePlace {
    val minX = window.left + margin
    val maxX = window.right - margin - width
    val x = if (maxX <= minX) (window.left + window.right - width) / 2 else (target.centerX - width / 2).coerceIn(minX, maxX)
    val under = window.bottom - margin - (target.bottom + gap)
    val over = target.top - gap - (window.top + margin)
    val below = height <= under || (height > over && under >= over)
    val y = if (below) target.bottom + gap else target.top - gap - height
    val top = window.top + margin
    val bottom = window.bottom - margin - height
    return BubblePlace(x, if (bottom <= top) top else y.coerceIn(top, bottom), below)
}

/**
 * The forms with a tour of their own (the engine's `forms`, Learn.form): adding or editing a
 * transaction, an account, and a category's target. Each stop's target is `<form>:<stop>` (formTarget).
 */
internal object FormTours {
    const val TRANSACTION = "transaction"
    const val ACCOUNT = "account"
    const val TARGET = "target"
    /** A form's part that scrolls, as much of it as shows: what each stop is scrolled into. */
    const val VIEW = "form:view"
    /** A bar floating over the top of [VIEW] (the transaction form's glass): nothing under it counts as shown. */
    const val BAR = "form:bar"
}

/**
 * A form's tour target for one of the engine's stops. Android makes a transaction a transfer in the
 * payee's list (its other accounts come first there), so the transfer stop is the payee's row.
 */
internal fun formTarget(form: String, stop: String): String =
    if (form == FormTours.TRANSACTION && stop == "transfer") "$form:payee" else "$form:$stop"

/**
 * A form's stops it shows now, in the order their fields stand on it, top to bottom; two on the same
 * field (the payee and the transfer) keep the engine's order. A stop whose field isn't on the form as
 * it is (net worth on an account that counts in the budget, the category of a split, a date the target
 * doesn't ask for) is left out. Laid out but scrolled out of sight is still on the form: the tour
 * scrolls to it.
 */
internal fun formStops(stops: List<TourStop>, targets: Map<String, Area>): List<TourStop> =
    stops.filter { targets[it.target]?.isEmpty == false }.sortedBy { targets.getValue(it.target).top }

/**
 * Whether a form's tour starts by itself as it opens: the first time on this device ([seen] has the
 * forms it already has), with the tips switch on, and only when the form was opened from the guide
 * (the first month's or the weekly check-in's Add a transaction or Add an account) or on the practice
 * budget. An ordinary open never starts it, so someone who has used the app for years sees nothing new
 * unasked; its ? starts it any time.
 */
internal fun formTourStarts(form: String, fromGuide: Boolean, practice: Boolean, tipsOn: Boolean, seen: Set<String>): Boolean =
    tipsOn && form !in seen && (fromGuide || practice)

/**
 * How far to scroll a form (pixels, down when positive) to show [target] in [view]: nothing while it
 * shows whole, [margin] clear of the view's edges; else its top a quarter of the way down the room the
 * view has around it, leaving the bubble room under it. Past the form's ends the scroll stops short by itself.
 */
internal fun revealBy(target: Area, view: Area, margin: Float): Float {
    if (target.top >= view.top + margin && target.bottom <= view.bottom - margin) return 0f
    val room = view.height - target.height
    return target.top - (view.top + maxOf(margin, room / 4))
}
