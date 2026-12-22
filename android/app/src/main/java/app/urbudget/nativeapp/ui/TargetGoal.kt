package app.urbudget.nativeapp.ui

import org.json.JSONObject
import java.time.LocalDate
import java.time.YearMonth

/**
 * What the target editor's fields hold: the kind ([behaviour]: "set", "refill", "TB", "TBD", or an
 * imported "MF" or "DEBT"), how often it repeats ([cadence], and every so many: [interval]), a weekly
 * one's [weekday], a monthly one's day ([monthDay], "0" for the last), a dated one's [due] date, and the
 * month the category's own target [start]s in.
 */
internal data class TargetFields(val behaviour: String, val cadence: String, val interval: String, val weekday: String,
                                 val monthDay: String, val due: String, val start: String) {
    /** As the engine's form takes them (target_changes/form.rs `Fields`): an interval left blank is none, every one. */
    fun json(): JSONObject = JSONObject().put("behaviour", behaviour).put("cadence", cadence.toIntOrNull() ?: 1)
        .put("interval", interval.toIntOrNull()).put("weekday", weekday.toIntOrNull() ?: 0).put("monthDay", monthDay.toIntOrNull() ?: 0)
        .put("due", due).put("start", start)
}

/**
 * The target editor's form, from which the engine builds the goal it saves (target_changes/form.rs):
 * the [fields] now and as they [opened], the [amount], the [month] shown, a change's month ([from], null
 * for the category's own target), whether it's a [newChange], and the snooze switch ([snoozed], null
 * where the form has none). `setTarget`, `setTargetChange` and the `forecastTreatment` read take it.
 */
internal fun targetForm(fields: TargetFields, opened: TargetFields?, amount: Long, month: String, from: String?, newChange: Boolean, snoozed: Boolean?): JSONObject =
    JSONObject().put("fields", fields.json()).put("opened", opened?.json()).put("amount", amount).put("month", month)
        .put("from", from ?: JSONObject.NULL).put("newChange", newChange).put("snoozed", snoozed)

/**
 * Due once: a balance by a date ("TBD"), or a need due once by a date (cadence "0"). Such a target can't
 * be due before the month it starts: the engine refuses it.
 */
internal fun targetDueOnce(behaviour: String, cadence: String): Boolean =
    behaviour == "TBD" || ((behaviour == "set" || behaviour == "refill") && cadence == "0")

/**
 * The first day a target due once can be due when it starts in [start] (the category's own Starts, or a
 * change's From): the 1st of that month, as the iPhone's TargetTiming.earliestDue (Request 65). Null when
 * it isn't due once, or [start] isn't a month: the date picker is open then.
 */
internal fun earliestTargetDue(start: String, once: Boolean): String? =
    if (once && app.urbudget.nativeapp.TargetChanges.month(start) != null) "$start-01" else null

/**
 * [due] once the month the target starts in moves to [start] (the iPhone's TargetTiming.due): a target
 * due once that would then be due before it starts is due in that month instead, on the same day where
 * the month has one, else its last. Any other date stays as it is.
 */
internal fun targetDueFrom(due: String, start: String, once: Boolean): String {
    val month = app.urbudget.nativeapp.TargetChanges.month(start) ?: return due
    val day = runCatching { LocalDate.parse(due) }.getOrNull() ?: return due
    if (!once || YearMonth.from(day) >= month) return due
    return month.atDay(minOf(day.dayOfMonth, month.lengthOfMonth())).toString()
}

/**
 * A new change's [due] once its From moves from [old] to [new], as the iPhone's target editor has it: the
 * date it opened with (the 28th of its From) follows the month; any other moves only as [targetDueFrom] moves it.
 */
internal fun changeDueFrom(due: String, old: String, new: String, once: Boolean): String =
    if (due == "$old-28") "$new-28" else targetDueFrom(due, new, once)
