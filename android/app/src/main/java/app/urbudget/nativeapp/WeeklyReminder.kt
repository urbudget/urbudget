package app.urbudget.nativeapp

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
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
import java.time.Duration
import java.time.ZonedDateTime
import java.util.concurrent.TimeUnit

/**
 * The weekly check-in's reminder (docs/plans/learn-the-method-2.md, part 5): off unless it's turned on
 * in Help, then a notification on Sundays at 18:00 on this phone's clock that opens the check-in. Each
 * one asks for the next, timed afresh from the clock (nextReminder), so it stays at six through a change
 * of the clocks. Nothing about the budget is read or sent: the words are the same every week.
 */
class WeeklyReminder(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val context = applicationContext
        // Turned off since this was asked for: nothing, and no next one.
        if (!NativePreferences(context).guideReminder) return Result.success()
        notify(context)
        schedule(context, replace = true)
        return Result.success()
    }

    companion object {
        private const val WORK = "weekly-checkin"
        private const val CHANNEL = "weekly-checkin"
        private const val NOTIFICATION = 7101
        /** The page a reminder opens (SmsWorker.PAGE): the check-in sheet over Budget, not a page of More. */
        const val PAGE = "Weekly check-in"

        /** Whether this phone lets UrBudget notify: always below Android 13, where nobody is asked. */
        fun allowed(context: Context): Boolean =
            Build.VERSION.SDK_INT < 33 || ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

        /** Asks for the next reminder; [replace] times it afresh, otherwise one already waiting is kept. */
        fun schedule(context: Context, replace: Boolean = false) {
            val now = ZonedDateTime.now()
            val wait = Duration.between(now, nextReminder(now)).toMillis().coerceAtLeast(0)
            WorkManager.getInstance(context).enqueueUniqueWork(WORK, if (replace) ExistingWorkPolicy.REPLACE else ExistingWorkPolicy.KEEP,
                OneTimeWorkRequestBuilder<WeeklyReminder>().setInitialDelay(wait, TimeUnit.MILLISECONDS).build())
        }

        fun cancel(context: Context) { WorkManager.getInstance(context).cancelUniqueWork(WORK) }

        /** As the app opens: a reminder that's on has its next one waiting (after an update, say, or a restore). */
        fun ensure(context: Context) { if (NativePreferences(context).guideReminder) schedule(context) }

        private fun notify(context: Context) {
            // Checked here, not through allowed(): lint looks for the check beside notify().
            if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return
            val manager = context.getSystemService(NotificationManager::class.java)
            val title = context.getString(R.string.guide_checkin)
            if (Build.VERSION.SDK_INT >= 26) manager.createNotificationChannel(NotificationChannel(CHANNEL, title, NotificationManager.IMPORTANCE_DEFAULT)
                .apply { description = context.getString(R.string.guide_reminder_detail) })
            val open = PendingIntent.getActivity(context, 1, Intent(context, MainActivity::class.java).putExtra(SmsWorker.PAGE, PAGE)
                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val text = context.getString(R.string.guide_reminder_text)
            val notification = NotificationCompat.Builder(context, CHANNEL).setSmallIcon(R.drawable.ic_notification_checkin)
                .setContentTitle(title).setContentText(text).setStyle(NotificationCompat.BigTextStyle().bigText(text))
                .setContentIntent(open).setAutoCancel(true).build()
            runCatching { NotificationManagerCompat.from(context).notify(NOTIFICATION, notification) }
        }

        /** Debug builds only: the reminder as it would come on Sunday, now, to see it and where it leads. */
        internal fun showNow(context: Context) = notify(context)
    }
}
