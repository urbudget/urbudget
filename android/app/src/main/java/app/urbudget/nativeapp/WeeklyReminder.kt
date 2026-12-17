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
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import java.time.Duration
import java.time.ZonedDateTime
import java.util.concurrent.TimeUnit

/**
 * The weekly check-in's reminder (docs/plans/learn-the-method-2.md, part 5): off unless it's turned on
 * in Learn, then a notification on the day and at the time chosen there (Sunday at 18:00 until then) on
 * this phone's clock, which opens the check-in. One job waits at a time (unique work [WORK]), for one
 * reminder it names; each one asks for the next, timed afresh from the clock (nextReminder), and a change
 * of the clocks, the time zone or the choice times it again ([plan]), so it stays at the time chosen.
 * Nothing about the budget is read or sent: the words are the same every week.
 */
class WeeklyReminder(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val context = applicationContext
        val prefs = NativePreferences(context)
        // Turned off since this was asked for: nothing, and no next one.
        if (!prefs.guideReminder) return Result.success()
        val now = ZonedDateTime.now()
        // A job from an earlier app names no reminder: it was asked for the one due now.
        val expected = inputData.getLong(OCCURRENCE, 0L).takeIf { it > 0 } ?: lastReminder(now, prefs.guideReminderTime).toInstant().toEpochMilli()
        // Shown once, for the reminder this job was for, and only while that's still the one due: a job
        // from before a change of the time, the clock or the zone shows nothing and just times the next.
        if (reminderDue(now, prefs.guideReminderTime, expected, prefs.guideReminderShown) && allowed(context)) {
            prefs.guideReminderShown = expected
            notify(context)
        }
        plan(context, replace = true)
        return Result.success()
    }

    /**
     * The clock or the time zone changed, or the phone started again: the job's wait was worked out on the
     * old clock (WorkManager counts time since start), so the reminder is timed again on the new one.
     */
    class Clock : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action in setOf(Intent.ACTION_TIME_CHANGED, Intent.ACTION_TIMEZONE_CHANGED, Intent.ACTION_BOOT_COMPLETED)) {
                ensure(context.applicationContext)
            }
        }
    }

    companion object {
        private const val WORK = "weekly-checkin"
        private const val CHANNEL = "weekly-checkin"
        private const val NOTIFICATION = 7101
        /** The reminder a job is for: its time, in epoch milliseconds. */
        private const val OCCURRENCE = "occurrence"
        /** The page a reminder opens (SmsWorker.PAGE): the check-in sheet over Budget, not a page of More. */
        const val PAGE = "Weekly check-in"

        /** Whether this phone lets UrBudget notify: always below Android 13, where nobody is asked. */
        fun allowed(context: Context): Boolean =
            Build.VERSION.SDK_INT < 33 || ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

        /**
         * Has the one job wait for the reminder due next ([reminderTarget]: a missed one later the same
         * evening, else the next). A job already waiting for that same reminder is kept, unless [replace];
         * one for another is replaced, so there's never a second. Off, nothing waits.
         */
        fun plan(context: Context, replace: Boolean = false) {
            val prefs = NativePreferences(context)
            if (!prefs.guideReminder) return cancel(context)
            val now = ZonedDateTime.now()
            val target = reminderTarget(now, prefs.guideReminderTime, prefs.guideReminderShown)
            val millis = target.toInstant().toEpochMilli()
            val same = !replace && prefs.guideReminderPlanned == millis
            prefs.guideReminderPlanned = millis
            val wait = Duration.between(now, target).toMillis().coerceAtLeast(0)
            // KEEP for the same reminder asks again only if the job is gone (data restored, say).
            WorkManager.getInstance(context).enqueueUniqueWork(WORK, if (same) ExistingWorkPolicy.KEEP else ExistingWorkPolicy.REPLACE,
                OneTimeWorkRequestBuilder<WeeklyReminder>().setInitialDelay(wait, TimeUnit.MILLISECONDS)
                    .setInputData(workDataOf(OCCURRENCE to millis)).build())
        }

        /**
         * Turned on, or a new day or time chosen: what's already past on the new choice counts as shown, so
         * nothing comes at once, and the next is timed afresh.
         */
        internal fun choose(context: Context, at: ReminderTime? = null) {
            val prefs = NativePreferences(context)
            if (at != null) prefs.guideReminderTime = at
            val last = lastReminder(ZonedDateTime.now(), prefs.guideReminderTime).toInstant().toEpochMilli()
            prefs.guideReminderShown = maxOf(prefs.guideReminderShown, last)
            plan(context, replace = true)
        }

        /** Turned off: nothing waits. The day and time stay, for when it's turned on again. */
        fun cancel(context: Context) {
            WorkManager.getInstance(context).cancelUniqueWork(WORK)
            NativePreferences(context).guideReminderPlanned = 0L
        }

        /**
         * As the app opens or comes back (after an update, a restore, or leave to notify given in Settings),
         * and when the clock, the zone or the phone restarts: a reminder that's on has the right one
         * waiting, and one that's off has none. Opening a reminder's notification asks for nothing new.
         */
        fun ensure(context: Context) {
            if (NativePreferences(context).guideReminder) plan(context) else WorkManager.getInstance(context).cancelUniqueWork(WORK)
        }

        private fun notify(context: Context) {
            // Checked here, not through allowed(): lint looks for the check beside notify().
            if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return
            val manager = context.getSystemService(NotificationManager::class.java)
            val title = context.getString(R.string.guide_checkin)
            if (Build.VERSION.SDK_INT >= 26) manager.createNotificationChannel(NotificationChannel(CHANNEL, title, NotificationManager.IMPORTANCE_DEFAULT)
                .apply { description = context.getString(R.string.guide_reminder) })
            val open = PendingIntent.getActivity(context, 1, Intent(context, MainActivity::class.java).putExtra(SmsWorker.PAGE, PAGE)
                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val text = context.getString(R.string.guide_reminder_text)
            val notification = NotificationCompat.Builder(context, CHANNEL).setSmallIcon(R.drawable.ic_notification_checkin)
                .setContentTitle(title).setContentText(text).setStyle(NotificationCompat.BigTextStyle().bigText(text))
                .setContentIntent(open).setAutoCancel(true).build()
            runCatching { NotificationManagerCompat.from(context).notify(NOTIFICATION, notification) }
        }

        /** Debug builds only: the reminder as it would come at its time, now, to see it and where it leads. */
        internal fun showNow(context: Context) = notify(context)
    }
}
