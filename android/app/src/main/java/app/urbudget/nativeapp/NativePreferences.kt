package app.urbudget.nativeapp

import android.content.Context

class NativePreferences(context: Context) {
    private companion object {
        const val BILL_LEAD = "bills.reminder.lead"
        const val BILL_HOUR = "bills.reminder.hour"
        const val BILL_MINUTE = "bills.reminder.minute"
        const val BILL_PLANNED = "bills.reminder.planned"
        const val BILL_SEEN = "bills.reminder.seen"
        const val REPEATING_DISMISSED = "repeating.dismissed"
        const val SUBCATEGORIES_CLOSED = "budget.subcategoriesClosed"
        const val SETUP_DRAFT = "setup.draft"
        const val SETUP_MARK = "setup.mark"
    }
    private val preferences = context.getSharedPreferences("native-preferences", Context.MODE_PRIVATE)
    var automaticSync: Boolean
        get() = preferences.getBoolean("automaticSync", true)
        set(value) { preferences.edit().putBoolean("automaticSync", value).apply() }
    var automaticSchedules: Boolean
        get() = preferences.getBoolean("automaticSchedules", true)
        set(value) { preferences.edit().putBoolean("automaticSchedules", value).apply() }
    var theme: String
        get() = preferences.getString("theme", "system") ?: "system"
        set(value) { preferences.edit().putString("theme", value).apply() }
    /** The desktop's display preferences that mean something on a phone (SettingsPage.tsx). */
    var newCleared: Boolean
        get() = preferences.getBoolean("newCleared", false)
        set(value) { preferences.edit().putBoolean("newCleared", value).apply() }
    var showNeeded: Boolean
        get() = preferences.getBoolean("showNeeded", true)
        set(value) { preferences.edit().putBoolean("showNeeded", value).apply() }
    var showTargetBars: Boolean
        get() = preferences.getBoolean("showTargetBars", true)
        set(value) { preferences.edit().putBoolean("showTargetBars", value).apply() }
    var showUpcoming: Boolean
        get() = preferences.getBoolean("showUpcoming", true)
        set(value) { preferences.edit().putBoolean("showUpcoming", value).apply() }
    /** Unassigned's sheet: its More ways to assign and How Available adds up folds, open (Request 68). */
    var monthMoreWays: Boolean
        get() = preferences.getBoolean("monthMoreWays", false)
        set(value) { preferences.edit().putBoolean("monthMoreWays", value).apply() }
    var monthSums: Boolean
        get() = preferences.getBoolean("monthSums", false)
        set(value) { preferences.edit().putBoolean("monthSums", value).apply() }
    var startPage: String
        get() = preferences.getString("startPage", "budget") ?: "budget"
        set(value) { preferences.edit().putString("startPage", value).apply() }
    /** Sync with Interactive Brokers once a day when the app opens, and the day it last tried. */
    var ibkrDaily: Boolean
        get() = preferences.getBoolean("ibkrDaily", true)
        set(value) { preferences.edit().putBoolean("ibkrDaily", value).apply() }
    var ibkrDailyAt: String
        get() = preferences.getString("ibkrDailyAt", "") ?: ""
        set(value) { preferences.edit().putString("ibkrDailyAt", value).apply() }
    /** "Not now" was answered to the offer to set an investment account up. */
    var ibkrPromptHidden: Boolean
        get() = preferences.getBoolean("ibkrPromptHidden", false)
        set(value) { preferences.edit().putBoolean("ibkrPromptHidden", value).apply() }
    /** Advanced: an investment account's value can be typed in, for a broker with nothing to download. */
    var typedValues: Boolean
        get() = preferences.getBoolean("typedValues", false)
        set(value) { preferences.edit().putBoolean("typedValues", value).apply() }
    /** Reports' Category view shows every category on one ring, in place of the groups. */
    var reportsByCategory: Boolean
        get() = preferences.getBoolean("reportsByCategory", false)
        set(value) { preferences.edit().putBoolean("reportsByCategory", value).apply() }
    /** Hide amounts in the app (AmountPrivacy): this device's alone. */
    var hideAmounts: Boolean
        get() = preferences.getBoolean(AmountPrivacy.KEY, false)
        set(value) { preferences.edit().putBoolean(AmountPrivacy.KEY, value).apply() }
    /** Count this copy as in use on urbudget.app, anonymously, once a day (UsageCounts). */
    var usageCounts: Boolean
        get() = preferences.getBoolean("usageCounts", true)
        set(value) { preferences.edit().putBoolean("usageCounts", value).apply() }
    /** Tips for new budgets on Budget (GuideMemory): on unless "off". For this device, whatever budget is open. */
    var guideTips: Boolean
        get() = GuideMemory.tipsOn(preferences.getString(GuideMemory.TIPS, null))
        set(value) { preferences.edit().putString(GuideMemory.TIPS, GuideMemory.tipsValue(value)).apply() }
    /** The tips already shown and closed on this device, by id. */
    var guideSeen: Set<String>
        get() = GuideMemory.parseSeen(preferences.getString(GuideMemory.SEEN, null))
        set(value) { preferences.edit().putString(GuideMemory.SEEN, GuideMemory.formatSeen(value)).apply() }
    /** Learn's lessons this device has been through to their last step, by id. */
    var guideLessons: Set<String>
        get() = ids(GuideMemory.LESSONS)
        set(value) = setIds(GuideMemory.LESSONS, value)
    /** The practice budget's library id, and the budget practice was opened from (the one Leave practice goes back to). */
    var guidePractice: String
        get() = preferences.getString(GuideMemory.PRACTICE, "") ?: ""
        set(value) { preferences.edit().putString(GuideMemory.PRACTICE, value).apply() }
    var guidePracticeFrom: String
        get() = preferences.getString(GuideMemory.PRACTICE_FROM, "") ?: ""
        set(value) { preferences.edit().putString(GuideMemory.PRACTICE_FROM, value).apply() }
    /** Practice tasks the engine has said are done, kept done. */
    var guideTasks: Set<String>
        get() = ids(GuideMemory.TASKS)
        set(value) = setIds(GuideMemory.TASKS, value)
    /** The first month's milestones that have been done (they stay done), the ticks the app recorded, and whether the card is hidden for good. */
    /** Each budget's own, by its key (GuideMemory.budgetKey). */
    fun guideMilestones(budget: String): Set<String> = ids(GuideMemory.forBudget(GuideMemory.MILESTONES, budget))
    fun setGuideMilestones(budget: String, value: Set<String>) = setIds(GuideMemory.forBudget(GuideMemory.MILESTONES, budget), value)
    fun guideTicks(budget: String): Set<String> = ids(GuideMemory.forBudget(GuideMemory.TICKS, budget))
    fun setGuideTicks(budget: String, value: Set<String>) = setIds(GuideMemory.forBudget(GuideMemory.TICKS, budget), value)
    fun guideJourneyHidden(budget: String): Boolean = GuideMemory.chosen(preferences.getString(GuideMemory.forBudget(GuideMemory.JOURNEY_HIDDEN, budget), null))
    fun setGuideJourneyHidden(budget: String, value: Boolean) {
        preferences.edit().putString(GuideMemory.forBudget(GuideMemory.JOURNEY_HIDDEN, budget), GuideMemory.tipsValue(value)).apply()
    }
    /** The weekly check-in's reminder, on the day and at the time chosen on this phone: off unless turned on. */
    var guideReminder: Boolean
        get() = GuideMemory.chosen(preferences.getString(GuideMemory.REMINDER, null))
        set(value) { preferences.edit().putString(GuideMemory.REMINDER, GuideMemory.tipsValue(value)).apply() }
    /** Whether it was turned off here, rather than never chosen: setup's last step offers it on unless it was. */
    val guideReminderDeclined: Boolean get() = preferences.getString(GuideMemory.REMINDER, null)?.trim() == "off"
    /** When it comes: Sunday at 18:00 until chosen; kept when it's turned off, for when it's on again. */
    internal var guideReminderTime: ReminderTime
        get() = ReminderTime.of(number(GuideMemory.REMINDER_WEEKDAY), number(GuideMemory.REMINDER_HOUR), number(GuideMemory.REMINDER_MINUTE))
        set(value) {
            preferences.edit().putInt(GuideMemory.REMINDER_WEEKDAY, value.day.value).putInt(GuideMemory.REMINDER_HOUR, value.hour)
                .putInt(GuideMemory.REMINDER_MINUTE, value.minute).apply()
        }
    /** The reminder a job waits for, and the last one shown (epoch milliseconds; 0 for none). */
    var guideReminderPlanned: Long
        get() = preferences.getLong(GuideMemory.REMINDER_PLANNED, 0L)
        set(value) { preferences.edit().putLong(GuideMemory.REMINDER_PLANNED, value).apply() }
    var guideReminderShown: Long
        get() = preferences.getLong(GuideMemory.REMINDER_SHOWN, 0L)
        set(value) { preferences.edit().putLong(GuideMemory.REMINDER_SHOWN, value).apply() }

    /** The bills' reminders (BillReminders.kt), chosen on this phone: off unless turned on; the time is kept while they're off. */
    internal var billReminder: BillReminder
        get() = BillReminder.of(preferences.getString(BILL_LEAD, null), number(BILL_HOUR), number(BILL_MINUTE))
        set(value) { preferences.edit().putString(BILL_LEAD, value.lead.key).putInt(BILL_HOUR, value.hour).putInt(BILL_MINUTE, value.minute).apply() }
    /** The time a job waits for (epoch milliseconds; 0 for none), and the last day the bills were looked at for one (a date). */
    var billReminderPlanned: Long
        get() = preferences.getLong(BILL_PLANNED, 0L)
        set(value) { preferences.edit().putLong(BILL_PLANNED, value).apply() }
    var billReminderSeen: String
        get() = preferences.getString(BILL_SEEN, null).orEmpty()
        set(value) { preferences.edit().putString(BILL_SEEN, value).apply() }

    /** The repeating payments someone said "Not now" to on the Scheduled page (the engine's keys), by the budget's key. */
    fun repeatingDismissed(budget: String): Set<String> = preferences.getStringSet(GuideMemory.forBudget(REPEATING_DISMISSED, budget), null)?.toSet().orEmpty()
    fun setRepeatingDismissed(budget: String, value: Set<String>) { preferences.edit().putStringSet(GuideMemory.forBudget(REPEATING_DISMISSED, budget), value).apply() }

    /** The forms whose tour has started by itself on this device (FormTours' names): each does once. */
    var guideForms: Set<String>
        get() = ids(GuideMemory.FORMS)
        set(value) = setIds(GuideMemory.FORMS, value)

    /**
     * Request 35: the categories whose subcategory rows a budget has folded on the budget, on this
     * device only (ui/Preferences.kt's SubcategoryFolds reads it), by the budget's key. Never in the budget file.
     */
    fun subcategoriesClosed(budget: String): String? = preferences.getString(GuideMemory.forBudget(SUBCATEGORIES_CLOSED, budget), null)
    fun setSubcategoriesClosed(budget: String, value: String) {
        preferences.edit().putString(GuideMemory.forBudget(SUBCATEGORIES_CLOSED, budget), value).apply()
    }

    /** The setup walkthrough's answers before its budget is made ([SetupDraft]), and each budget's setup on this phone ([SetupMark]), by its key. */
    var setupDraft: String?
        get() = preferences.getString(SETUP_DRAFT, null)
        set(value) { preferences.edit().putString(SETUP_DRAFT, value).apply() }
    fun setupMark(budget: String): String? = preferences.getString(GuideMemory.forBudget(SETUP_MARK, budget), null)
    fun setSetupMark(budget: String, value: String) { preferences.edit().putString(GuideMemory.forBudget(SETUP_MARK, budget), value).apply() }

    private fun ids(key: String) = GuideMemory.parseIds(preferences.getString(key, null))
    private fun number(key: String): Int? = if (preferences.contains(key)) runCatching { preferences.getInt(key, 0) }.getOrNull() else null
    private fun setIds(key: String, value: Set<String>) { preferences.edit().putString(key, GuideMemory.formatIds(value)).apply() }
}
