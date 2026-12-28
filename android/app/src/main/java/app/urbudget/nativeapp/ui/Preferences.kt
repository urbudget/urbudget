package app.urbudget.nativeapp.ui

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.NativePreferences

/**
 * The app preferences screens read, as state: changing one in Settings shows at once wherever it's
 * used. Without a store (previews, tests) they keep the desktop's defaults in memory.
 */
@Stable
internal class UiPreferences(private val store: NativePreferences?) {
    private var cleared by mutableStateOf(store?.newCleared ?: false)
    private var needed by mutableStateOf(store?.showNeeded ?: true)
    private var targetBars by mutableStateOf(store?.showTargetBars ?: true)
    private var upcoming by mutableStateOf(store?.showUpcoming ?: true)
    private var moreWays by mutableStateOf(store?.monthMoreWays ?: false)
    private var sums by mutableStateOf(store?.monthSums ?: false)
    private var start by mutableStateOf(store?.startPage ?: "budget")
    private var schedules by mutableStateOf(store?.automaticSchedules ?: true)
    private var brokerDaily by mutableStateOf(store?.ibkrDaily ?: true)
    private var brokerPromptHidden by mutableStateOf(store?.ibkrPromptHidden ?: false)
    private var brokerDailyAt = store?.ibkrDailyAt ?: ""
    private var typed by mutableStateOf(store?.typedValues ?: false)
    private var counted by mutableStateOf(store?.usageCounts ?: true)
    private var byCategory by mutableStateOf(store?.reportsByCategory ?: false)
    private var tips by mutableStateOf(store?.guideTips ?: true)
    private var seenTips by mutableStateOf(store?.guideSeen ?: emptySet())
    private var lessonsDone by mutableStateOf(store?.guideLessons ?: emptySet())
    private var tasksDone by mutableStateOf(store?.guideTasks ?: emptySet())
    private var reminder by mutableStateOf(store?.guideReminder ?: false)
    private var reminderAt by mutableStateOf(store?.guideReminderTime ?: app.urbudget.nativeapp.ReminderTime.STANDARD)
    private var formsToured by mutableStateOf(store?.guideForms ?: emptySet())
    private var practiceTaskPicked by mutableStateOf<String?>(null)

    val newCleared get() = cleared
    val showNeeded get() = needed
    val showTargetBars get() = targetBars
    val showUpcoming get() = upcoming
    val startPage get() = start
    val automaticSchedules get() = schedules
    /** Sync with Interactive Brokers once a day when the app opens. */
    val ibkrDaily get() = brokerDaily
    /** The day that sync was last tried ("2026-11-17"), or empty. */
    var ibkrDailyAt: String
        get() = brokerDailyAt
        set(value) { brokerDailyAt = value; store?.ibkrDailyAt = value }
    /** "Not now" was answered to the offer to set an investment account up. */
    val ibkrPromptHidden get() = brokerPromptHidden
    /** Advanced: typing an investment account's value is offered. */
    val typedValues get() = typed
    /** Count this copy as in use on urbudget.app, anonymously, once a day (UsageCounts). */
    val usageCounts get() = counted

    /** Reports' Category view shows every category on one ring, in place of the groups. */
    val reportsByCategory get() = byCategory
    fun setReportsByCategory(value: Boolean) { byCategory = value; store?.reportsByCategory = value }
    fun setNewCleared(value: Boolean) { cleared = value; store?.newCleared = value }
    fun setShowNeeded(value: Boolean) { needed = value; store?.showNeeded = value }
    fun setShowTargetBars(value: Boolean) { targetBars = value; store?.showTargetBars = value }
    fun setShowUpcoming(value: Boolean) { upcoming = value; store?.showUpcoming = value }
    /** Unassigned's sheet keeps its two folds as they were left, on this device (Request 68). */
    val monthMoreWays get() = moreWays
    val monthSums get() = sums
    fun setMonthMoreWays(value: Boolean) { moreWays = value; store?.monthMoreWays = value }
    fun setMonthSums(value: Boolean) { sums = value; store?.monthSums = value }
    fun setStartPage(value: String) { start = value; store?.startPage = value }
    fun setAutomaticSchedules(value: Boolean) { schedules = value; store?.automaticSchedules = value }
    fun setIbkrDaily(value: Boolean) { brokerDaily = value; store?.ibkrDaily = value }
    fun setIbkrPromptHidden(value: Boolean) { brokerPromptHidden = value; store?.ibkrPromptHidden = value }
    fun setTypedValues(value: Boolean) { typed = value; store?.typedValues = value }
    fun setUsageCounts(value: Boolean) { counted = value; store?.usageCounts = value }

    /** Hide amounts in the app (AmountPrivacy): this device's alone; its state is AmountPrivacy's own. */
    val hideAmounts get() = AmountPrivacy.hidden
    fun setHideAmounts(value: Boolean) { AmountPrivacy.setHidden(value) { store?.hideAmounts = it } }

    /** Tips for new budgets: a card on Budget at the moments that matter (docs/plans/learn-the-method.md). */
    val guideTips get() = tips
    /** The tips this device has shown and had closed, by id: each shows once. */
    val guideSeen get() = seenTips
    fun setGuideTips(value: Boolean) { tips = value; store?.guideTips = value }
    fun markGuideSeen(id: String) {
        if (id.isBlank() || id in seenTips) return
        seenTips = seenTips + id
        store?.guideSeen = seenTips
    }

    /** Learn's lessons done on this device: each gets its tick once its last step has been shown. */
    val guideLessons get() = lessonsDone
    fun markLessonDone(id: String) {
        if (id.isBlank() || id in lessonsDone) return
        lessonsDone = lessonsDone + id
        store?.guideLessons = lessonsDone
    }

    /** Practice's tasks the engine has said are done: kept done, whatever the practice budget says later. */
    val guideTasks get() = tasksDone
    fun markTasksDone(ids: Collection<String>) {
        val more = ids.filter { it.isNotBlank() } - tasksDone
        if (more.isEmpty()) return
        tasksDone = tasksDone + more
        store?.guideTasks = tasksDone
    }
    /** Start over forgets them, with the budget they were done in. */
    fun clearTasks() { tasksDone = emptySet(); store?.guideTasks = emptySet() }
    /** The task practice's bar shows when one was picked (Try it, or the list of tasks); for this run of the app. */
    var practiceTask: String?
        get() = practiceTaskPicked
        set(value) { practiceTaskPicked = value }
    /** The practice budget's library id and the budget to go back to: read when they're needed, so they aren't state. */
    var practiceBudget: String
        get() = store?.guidePractice.orEmpty()
        set(value) { store?.guidePractice = value }
    var practiceFrom: String
        get() = store?.guidePracticeFrom.orEmpty()
        set(value) { store?.guidePracticeFrom = value }

    /** A budget's first month, by its key (GuideMemory.budgetKey): read from the store the first time it's asked for. */
    private val journeys = HashMap<String, JourneyMemory>()
    fun journey(budget: String): JourneyMemory = journeys.getOrPut(budget) { JourneyMemory(budget, store) }

    /** Each budget's folded subcategory rows on the budget, by its key (GuideMemory.budgetKey): read from the store the first time it's asked for. */
    private val folds = HashMap<String, SubcategoryFolds>()
    fun subcategoryFolds(budget: String): SubcategoryFolds = folds.getOrPut(budget) { SubcategoryFolds(budget, store) }

    /** The weekly check-in's reminder (WeeklyReminder.kt): off unless turned on. */
    val guideReminder get() = reminder
    fun setGuideReminder(value: Boolean) { reminder = value; store?.guideReminder = value }
    /** When it comes, kept on this phone: Sunday at 18:00 until chosen. WeeklyReminder.choose keeps a new one. */
    val guideReminderTime get() = reminderAt
    fun showGuideReminderTime(value: app.urbudget.nativeapp.ReminderTime) { reminderAt = value }

    /** The bills' reminders (BillReminders.kt), chosen on the Scheduled page: off unless turned on. */
    var billReminder by mutableStateOf(store?.billReminder ?: app.urbudget.nativeapp.BillReminder())
        private set
    fun chooseBillReminder(context: android.content.Context, value: app.urbudget.nativeapp.BillReminder) {
        billReminder = value
        app.urbudget.nativeapp.BillReminders.choose(context, value)
    }

    /** The repeating payments each budget has hidden with "Not now", by its key (GuideMemory.budgetKey): read from the store the first time. */
    private val dismissed = mutableStateMapOf<String, Set<String>>()
    fun repeatingDismissed(budget: String): Set<String> = dismissed[budget] ?: store?.repeatingDismissed(budget).orEmpty()
    fun dismissRepeating(budget: String, key: String) {
        val value = repeatingDismissed(budget) + key
        dismissed[budget] = value
        store?.setRepeatingDismissed(budget, value)
    }

    /** The forms whose tour has started by itself on this device (formTourStarts): it's marked as it starts, and never does again. */
    val guideForms get() = formsToured
    fun markFormToured(form: String) {
        if (form.isBlank() || form in formsToured) return
        formsToured = formsToured + form
        store?.guideForms = formsToured
    }
}

internal val LocalPreferences = staticCompositionLocalOf { UiPreferences(null) }

/**
 * One budget's first month, kept on this device: its milestones done (they never come undone), the
 * ticks the app records for it ("accounts", "moved"), and whether its card is hidden for good.
 */
@Stable
internal class JourneyMemory(private val budget: String, private val store: NativePreferences?) {
    var milestones by mutableStateOf(store?.guideMilestones(budget) ?: emptySet())
        private set
    var ticks by mutableStateOf(store?.guideTicks(budget) ?: emptySet())
        private set
    var hidden by mutableStateOf(store?.guideJourneyHidden(budget) ?: false)
        private set

    fun keep(ids: Collection<String>) {
        val more = ids.filter { it.isNotBlank() } - milestones
        if (more.isEmpty()) return
        milestones = milestones + more
        store?.setGuideMilestones(budget, milestones)
    }
    fun tick(id: String) {
        if (id.isBlank() || id in ticks) return
        ticks = ticks + id
        store?.setGuideTicks(budget, ticks)
    }
    fun hide() { hidden = true; store?.setGuideJourneyHidden(budget, true) }
}

/**
 * Request 35: which of one budget's categories have their subcategory rows folded on the budget, kept
 * on this device only (NativePreferences), never in the budget file, so folding one never asks for
 * the newer format. Every category is open until it's folded. Read while composing, the list follows it.
 */
@Stable
internal class SubcategoryFolds(private val budget: String, private val store: NativePreferences?) {
    var closed by mutableStateOf(parse(store?.subcategoriesClosed(budget)))
        private set

    fun isOpen(category: String): Boolean = category !in closed
    fun setOpen(category: String, open: Boolean) {
        val next = if (open) closed - category else closed + category
        if (next == closed) return
        closed = next
        store?.setSubcategoriesClosed(budget, format(next))
    }
    fun toggle(category: String) = setOpen(category, !isOpen(category))

    companion object {
        /** The ids as kept: a JSON list, so any id survives (commas and all). Anything else reads as none folded. */
        fun parse(value: String?): Set<String> = runCatching {
            val list = org.json.JSONArray(value ?: return emptySet())
            (0 until list.length()).mapNotNull { list.optString(it).takeIf(String::isNotEmpty) }.toCollection(LinkedHashSet())
        }.getOrDefault(emptySet())
        fun format(ids: Set<String>): String = org.json.JSONArray(ids.filter { it.isNotEmpty() }.sorted()).toString()
    }
}
