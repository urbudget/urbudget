package app.urbudget.nativeapp

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.annotation.StringRes
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.urbudget.nativeapp.ui.rows
import app.urbudget.nativeapp.ui.text
import app.urbudget.nativeapp.widgets.WidgetFormat
import app.urbudget.nativeapp.widgets.WidgetPrefs
import app.urbudget.nativeapp.widgets.localized
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.time.Duration
import java.time.LocalDate
import java.time.ZonedDateTime
import java.time.temporal.ChronoUnit
import java.util.concurrent.TimeUnit

/** How long before a bill is due its reminder comes; null [days] while they're off. Kept by [key]. */
internal enum class BillLead(val key: String, val days: Int?, @StringRes val label: Int) {
    OFF("off", null, R.string.bill_lead_off),
    DAY("0", 0, R.string.bill_lead_day),
    BEFORE("1", 1, R.string.bill_lead_before),
    THREE("3", 3, R.string.bill_lead_three);

    companion object { fun of(key: String?): BillLead = entries.firstOrNull { it.key == key } ?: OFF }
}

/** What's chosen on this phone (never synced): when a bill's reminder comes, and the time on its clock. Off, and 09:00, to start with. */
internal data class BillReminder(val lead: BillLead = BillLead.OFF, val hour: Int = 9, val minute: Int = 0) {
    val on: Boolean get() = lead != BillLead.OFF

    companion object {
        /** From what's kept: any part missing or out of range is the default's. */
        fun of(lead: String?, hour: Int?, minute: Int?) =
            BillReminder(BillLead.of(lead), hour?.takeIf { it in 0..23 } ?: 9, minute?.takeIf { it in 0..59 } ?: 0)
    }
}

/** [at]'s time on [date], as the weekly reminder counts a time the clocks skip or repeat ([reminderOn]). */
private fun billTime(date: LocalDate, at: BillReminder, now: ZonedDateTime): ZonedDateTime = reminderOn(date, ReminderTime(hour = at.hour, minute = at.minute), now.zone)

/**
 * When the budget is next asked for its bills: today at [at]'s time unless today was already looked at
 * ([seen], a date), even once that time is past (the phone was off, or asleep), else tomorrow.
 */
internal fun nextBillCheck(now: ZonedDateTime, at: BillReminder, seen: String): ZonedDateTime {
    val today = now.toLocalDate()
    return billTime(if (seen < today.toString()) today else today.plusDays(1), at, now)
}

/** The last day counted as looked at once [at] is chosen: today when its time is already past, so nothing comes at once. */
internal fun billsSeenOnChoosing(now: ZonedDateTime, at: BillReminder, seen: String): String {
    val today = now.toLocalDate()
    return if (billTime(today, at, now).isAfter(now)) seen else maxOf(seen, today.toString())
}

internal data class BillNotice(val title: String, val text: String)

/**
 * What [today]'s reminder says, from the engine's read (`billReminders`), or null on a day without one:
 * the bill by name with its amount and what its category still lacks, or how many there are, their names
 * and their total. With amounts [hidden] there are no figures in it, on the lock screen least of all.
 */
internal fun billNotice(read: JSONObject, today: String, hidden: Boolean, money: (Long) -> String): BillNotice? {
    val day = read.rows("days").firstOrNull { it.text("day") == today } ?: return null
    val bills = day.rows("bills")
    if (bills.isEmpty()) return null
    val due = day.text("due")
    val ahead = runCatching { ChronoUnit.DAYS.between(LocalDate.parse(today), LocalDate.parse(due)) }.getOrDefault(0L)
    bills.singleOrNull()?.let { bill ->
        val name = Money.own(bill.text("payee"))
        val title = when {
            ahead <= 0L -> Words[R.string.bill_due_today, name]
            ahead == 1L -> Words[R.string.bill_due_tomorrow, name]
            ahead == 3L -> Words[R.string.bill_due_three, name]
            else -> Words[R.string.widget_nudge_bill, name, Money.date(due)]
        }
        // Null when what's there for it isn't known: nothing is said about it then.
        val short = if (bill.isNull("short")) 0L else bill.optLong("short")
        val amount = Money.own(money(bill.optLong("amount")))
        return BillNotice(title, when {
            hidden -> if (short > 0) Words[R.string.bill_still_needs_money] else ""
            short > 0 -> Words[R.string.bill_still_needs, amount, Money.own(money(short))]
            else -> amount
        })
    }
    val count = bills.size.toLong()
    val title = when {
        ahead <= 0L -> Words.count(R.plurals.bills_due_today, count)
        ahead == 1L -> Words.count(R.plurals.bills_due_tomorrow, count)
        ahead == 3L -> Words.count(R.plurals.bills_due_three, count)
        else -> Words.count(R.plurals.search_answer_bills_due, count, Money.date(due))
    }
    val names = Words.list(bills.map { it.text("payee") }.filter(String::isNotBlank).distinct().map(Money::own))
    return BillNotice(title, if (hidden) names else Words[R.string.bills_in_all, names, Money.own(money(day.optLong("total")))])
}

/**
 * The bills' reminders: off unless chosen on the Scheduled page, then one notification a day at most, at
 * the time chosen there, on the days the open budget has a bill coming. One job waits at a time (unique
 * work [WORK]), for that time on the next day; the budget is read as it runs, so the notification is of
 * the budget open then, as it stands then, whatever was changed, synced or opened since, and in the
 * app's language and with its amounts hidden or not as they are then. The page it opens is Scheduled.
 */
class BillReminders(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val context = applicationContext
        val prefs = NativePreferences(context)
        val at = prefs.billReminder
        val lead = at.lead.days ?: return Result.success()
        val now = ZonedDateTime.now()
        // A job from before a change of the time, the clock or the zone comes early: it only times the next.
        if (!nextBillCheck(now, at, prefs.billReminderSeen).isAfter(now) && allowed(context)) {
            val today = now.toLocalDate().toString()
            val notice = try { withContext(Dispatchers.IO) { read(context, today, lead) } }
                catch (cancel: CancellationException) { throw cancel }
                // The budget can't be read just now: tried again shortly, then left until tomorrow.
                catch (_: Exception) { if (runAttemptCount < 2) return Result.retry() else null }
            prefs.billReminderSeen = today
            notice?.let { notify(context, it) }
        }
        plan(context, replace = true)
        return Result.success()
    }

    /** The clock or the time zone changed, or the phone started again: the job is timed again on the new one, as [WeeklyReminder.Clock]'s is. */
    class Clock : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action in setOf(Intent.ACTION_TIME_CHANGED, Intent.ACTION_TIMEZONE_CHANGED, Intent.ACTION_BOOT_COMPLETED)) {
                ensure(context.applicationContext)
            }
        }
    }

    companion object {
        private const val WORK = "bill-reminders"
        private const val CHANNEL = "bill-reminders"
        private const val NOTIFICATION = 7102
        /** The page a reminder opens (SmsWorker.PAGE). */
        private const val PAGE = "Scheduled"

        fun allowed(context: Context): Boolean = WeeklyReminder.allowed(context)

        /** Today's notice in the open budget, or null: none due, or it's the practice budget, whose bills are made up. */
        private fun read(context: Context, today: String, lead: Int): BillNotice? {
            // Started in the background, the process has no words yet: the app's own language's.
            if (Words.source == null) AppLanguage.apply(context, localized(context).configuration)
            NativeServices.initialize(context)
            val prefs = NativePreferences(context)
            val open = (NativeServices.call("native_budget_status") as JSONObject).optString("databasePath")
            if (open.isEmpty() || GuideMemory.budgetKey(open) == prefs.guidePractice) return null
            val read = NativeServices.call("query_budget", JSONObject().put("method", "billReminders")
                .put("params", JSONObject().put("today", today).put("lead", lead))) as JSONObject
            // As the budget writes amounts, kept when the app last showed it.
            val format = WidgetPrefs(context).format ?: WidgetFormat()
            return billNotice(read, today, prefs.hideAmounts) { format.money(it) }
        }

        /** Has the one job wait for the next time ([nextBillCheck]). One already waiting for that same time is kept, unless [replace]. Off, nothing waits. */
        private fun plan(context: Context, replace: Boolean = false) {
            val prefs = NativePreferences(context)
            val at = prefs.billReminder
            if (!at.on) return cancel(context)
            val now = ZonedDateTime.now()
            val target = nextBillCheck(now, at, prefs.billReminderSeen)
            val millis = target.toInstant().toEpochMilli()
            val same = !replace && prefs.billReminderPlanned == millis
            prefs.billReminderPlanned = millis
            WorkManager.getInstance(context).enqueueUniqueWork(WORK, if (same) ExistingWorkPolicy.KEEP else ExistingWorkPolicy.REPLACE,
                OneTimeWorkRequestBuilder<BillReminders>().setInitialDelay(Duration.between(now, target).toMillis().coerceAtLeast(0), TimeUnit.MILLISECONDS).build())
        }

        /** What's chosen on the Scheduled page: kept, and the next one timed afresh, or none left waiting. */
        internal fun choose(context: Context, at: BillReminder) {
            val prefs = NativePreferences(context)
            prefs.billReminder = at
            if (!at.on) return cancel(context)
            prefs.billReminderSeen = billsSeenOnChoosing(ZonedDateTime.now(), at, prefs.billReminderSeen)
            plan(context, replace = true)
        }

        private fun cancel(context: Context) {
            WorkManager.getInstance(context).cancelUniqueWork(WORK)
            NativePreferences(context).billReminderPlanned = 0L
            NotificationManagerCompat.from(context).cancel(NOTIFICATION)
        }

        /** As the app opens or comes back, and when the clock, the zone or the phone restarts: the right job waits, or none ([WeeklyReminder.ensure]). */
        fun ensure(context: Context) {
            if (NativePreferences(context).billReminder.on) plan(context) else WorkManager.getInstance(context).cancelUniqueWork(WORK)
        }

        /** Another budget opened: a notification still showing was of the last one's bills. */
        internal fun budgetChanged(context: Context) = NotificationManagerCompat.from(context).cancel(NOTIFICATION)

        private fun notify(context: Context, notice: BillNotice) {
            // Checked here, not through allowed(): lint looks for the check beside notify().
            if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return
            val manager = context.getSystemService(NotificationManager::class.java)
            if (Build.VERSION.SDK_INT >= 26) manager.createNotificationChannel(NotificationChannel(CHANNEL, Words[R.string.bill_reminders], NotificationManager.IMPORTANCE_DEFAULT))
            val open = PendingIntent.getActivity(context, 2, Intent(context, MainActivity::class.java).putExtra(SmsWorker.PAGE, PAGE)
                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val notification = NotificationCompat.Builder(context, CHANNEL).setSmallIcon(R.drawable.ic_notification_bill)
                .setContentTitle(notice.title).setContentText(notice.text.ifEmpty { null }).setStyle(NotificationCompat.BigTextStyle().bigText(notice.text))
                .setContentIntent(open).setAutoCancel(true).build()
            runCatching { NotificationManagerCompat.from(context).notify(NOTIFICATION, notification) }
        }

        /** Debug builds only: today's reminder as it would come at its time, now, to see it and where it leads. */
        internal suspend fun showNow(context: Context) = withContext(Dispatchers.IO) {
            read(context, LocalDate.now().toString(), NativePreferences(context).billReminder.lead.days ?: 1)?.let { notify(context, it) }
        }
    }
}
