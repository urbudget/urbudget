package app.urbudget.nativeapp.widgets

import android.Manifest
import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.content.res.Resources
import android.graphics.drawable.Icon as PlatformIcon
import android.net.Uri
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.urbudget.nativeapp.AssistantSending
import app.urbudget.nativeapp.MainActivity
import app.urbudget.nativeapp.NativeServices
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.assistantScreen
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.time.DayOfWeek
import java.time.Duration
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZonedDateTime
import java.time.temporal.TemporalAdjusters
import java.util.Locale
import java.util.concurrent.TimeUnit

/** The app's resources in the language the widget file was written in (the app's own, which may not be the phone's). */
internal fun localized(context: Context): Resources {
    val language = WidgetData.parse(WidgetRefresher.read(context))?.language ?: context.getString(R.string.language_code)
    val locale = app.urbudget.nativeapp.AppLanguage.localeFor(language)
    return context.createConfigurationContext(Configuration(context.resources.configuration).apply { setLocale(locale) }).resources
}

/**
 * Just after midnight the widgets are written again, so a new day's share and days left (and a new
 * month's figures) don't wait for the app; the weekly note is asked for when it's due, and a
 * shopping run that has run its two hours ends.
 */
class WidgetWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result = withContext(Dispatchers.IO) {
        val context = applicationContext
        runCatching { WidgetRefresher.refreshNow(context) }
        runCatching { WeeklyNote.maybeAsk(context) }
        runCatching { ShoppingRun.refresh(context) }
        schedule(context)
        Result.success()
    }

    companion object {
        fun schedule(context: Context) {
            val now = ZonedDateTime.now()
            val next = now.toLocalDate().plusDays(1).atTime(0, 2).atZone(now.zone)
            WorkManager.getInstance(context).enqueueUniqueWork("widgets-midnight", ExistingWorkPolicy.REPLACE,
                OneTimeWorkRequestBuilder<WidgetWorker>().setInitialDelay(Duration.between(now, next).toMillis(), TimeUnit.MILLISECONDS).build())
        }
    }
}

/**
 * The assistant's weekly note for the widgets (docs/plans/2026-12-02-widgets.md §6): with its
 * switch on and the assistant connected, the first time the app runs after 6 pm on Sunday it sends
 * one message in a new conversation and keeps the reply. One request a week.
 */
internal object WeeklyNote {
    /** The latest Sunday 6 pm at or before [now]. */
    fun due(now: ZonedDateTime): ZonedDateTime {
        val sunday = now.toLocalDate().with(TemporalAdjusters.previousOrSame(DayOfWeek.SUNDAY)).atTime(LocalTime.of(18, 0)).atZone(now.zone)
        return if (sunday.isAfter(now)) sunday.minusWeeks(1) else sunday
    }

    /** Whether a note is due: none written since [due], and none asked for in the last hour. */
    fun wanted(now: ZonedDateTime, writtenAt: Long, askedAt: Long): Boolean {
        val dueAt = due(now).toInstant().toEpochMilli()
        val nowAt = now.toInstant().toEpochMilli()
        return writtenAt < dueAt && (askedAt < dueAt || nowAt - askedAt > 3_600_000L)
    }

    suspend fun maybeAsk(context: Context) = withContext(Dispatchers.IO) {
        val prefs = WidgetPrefs(context)
        if (!prefs.settings.weeklyNote) return@withContext
        val now = ZonedDateTime.now()
        if (!wanted(now, prefs.note?.optLong("at") ?: 0L, prefs.noteAskedAt)) return@withContext
        NativeServices.initialize(context)
        val status = NativeServices.call("assistant_status") as JSONObject
        if (!status.optBoolean("ready")) return@withContext
        prefs.noteAskedAt = System.currentTimeMillis()
        val prompt = localized(context).getString(R.string.widget_note_prompt)
        val thread = NativeServices.call("assistant_send", JSONObject().put("threadId", JSONObject.NULL).put("text", prompt).put("attachments", JSONArray())
            .put("screen", assistantScreen(AssistantSending(), LocalDate.now().toString(), false))) as String
        repeat(90) {
            delay(2_000)
            val view = NativeServices.call("assistant_thread", JSONObject().put("id", thread)) as JSONObject
            if (view.optBoolean("running")) return@repeat
            val entries = view.optJSONArray("entries") ?: JSONArray()
            val reply = (entries.length() - 1 downTo 0).map { entries.optJSONObject(it) }.firstOrNull { it?.optString("kind") == "assistant" }?.optString("text")
            if (!reply.isNullOrBlank()) {
                prefs.note = JSONObject().put("text", reply.trim().replace(Regex("\\s+"), " ").take(400)).put("threadId", thread)
                    .put("writtenAt", LocalDate.now().toString()).put("at", System.currentTimeMillis())
                WidgetRefresher.request(context, 0)
            }
            return@withContext
        }
    }
}

/**
 * The app icon's long-press shortcuts: New transaction and Bank messages always, and Read a
 * receipt while the assistant is connected. They're set at run time, so a test copy with its own
 * application id gets its own.
 */
internal object Shortcuts {
    fun update(context: Context) {
        val words = localized(context)
        val connected = WidgetData.parse(WidgetRefresher.read(context))?.assistant?.connected == true
        fun shortcut(id: String, label: Int, icon: Int, link: AppLink) = ShortcutInfoCompat.Builder(context, id)
            .setShortLabel(words.getString(label)).setIcon(IconCompat.createWithResource(context, icon))
            .setIntent(Intent(Intent.ACTION_VIEW, Uri.parse(link.uri()), context, MainActivity::class.java)).build()
        val list = buildList {
            add(shortcut("new", R.string.transaction_new, R.drawable.shortcut_new, AppLink.NewTransaction()))
            add(shortcut("banktexts", R.string.sms_title, R.drawable.shortcut_messages, AppLink.BankTexts))
            if (connected) add(shortcut("receipt", R.string.widget_read_receipt, R.drawable.shortcut_receipt, AppLink.Assistant(receipt = true)))
        }
        ShortcutManagerCompat.setDynamicShortcuts(context, list)
    }
}

/** New transaction from Quick Settings: two swipes and a tap from anywhere, after unlocking. */
class NewTransactionTile : TileService() {
    override fun onStartListening() {
        super.onStartListening()
        qsTile?.apply {
            state = Tile.STATE_INACTIVE
            label = localized(this@NewTransactionTile).getString(R.string.transaction_new)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) subtitle = getString(R.string.app_name)
            icon = PlatformIcon.createWithResource(this@NewTransactionTile, R.drawable.widget_ic_plus)
            updateTile()
        }
    }

    /** Before Android 14 the tile can only start an activity from an Intent: the one way there is. */
    @SuppressLint("StartActivityAndCollapseDeprecated")
    @Suppress("DEPRECATION")
    private fun startOlder(intent: Intent) = startActivityAndCollapse(intent)

    override fun onClick() {
        super.onClick()
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(AppLink.NewTransaction().uri()), this, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        val open = {
            if (Build.VERSION.SDK_INT >= 34) startActivityAndCollapse(PendingIntent.getActivity(this, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
            else startOlder(intent)
        }
        if (isLocked) unlockAndRun(open) else open()
    }
}

/**
 * A shopping run: what's left in one category while you shop, in an ongoing notification (a live
 * update on Android 16, with the amount in the status bar), with + Add for the editor on that
 * category and End. It follows the budget as purchases are recorded and ends after two hours.
 *
 * It follows Settings › Widgets' privacy as the widgets do ([shoppingRunContent]): its figures are
 * private, so the lock screen shows the public version, with none, whenever the phone hides
 * notifications' sensitive content there; and with "Show colours without amounts" it has no
 * figure at all.
 */
internal object ShoppingRun {
    private const val CHANNEL = "shopping-run"
    private const val NOTIFICATION = 7101
    private const val HOURS = 2L

    fun start(context: Context, category: String, budgetKey: String) {
        val now = System.currentTimeMillis()
        WidgetPrefs(context).shopping = JSONObject().put("category", category).put("budgetKey", budgetKey).put("started", now).put("ends", now + HOURS * 3_600_000L)
        // Shown once the widget file has the latest figures (the refresher shows a run every time it writes).
        WidgetRefresher.request(context, 0)
    }

    fun end(context: Context) {
        WidgetPrefs(context).shopping = null
        NotificationManagerCompat.from(context).cancel(NOTIFICATION)
    }

    /** The category a run is on, while one is. */
    fun category(context: Context): String? = WidgetPrefs(context).shopping?.takeIf { it.optLong("ends") > System.currentTimeMillis() }?.optString("category")

    /**
     * Shown again with the latest figures and Settings › Widgets as they are, or ended once its time
     * is up. The refresher calls this each time it writes the widget file, which a change to those
     * settings asks for, so a run follows a switch at once.
     */
    fun refresh(context: Context) {
        val run = WidgetPrefs(context).shopping ?: return
        if (run.optLong("ends") <= System.currentTimeMillis()) end(context) else show(context)
    }

    private fun show(context: Context) {
        val prefs = WidgetPrefs(context)
        val run = prefs.shopping ?: return
        val data = WidgetData.parse(WidgetRefresher.read(context)) ?: return end(context)
        val category = data.category(run.optString("category"))?.takeUnless { it.hidden } ?: return end(context)
        val words = WidgetWords(context, data.language, data.format)
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(NotificationChannel(CHANNEL, words[R.string.widget_shopping_channel], NotificationManager.IMPORTANCE_DEFAULT)
            .apply { description = words[R.string.widget_shopping_channel_detail]; setSound(null, null) })
        // The switch as it is now, not as the file last carried it.
        val content = shoppingRunContent(category, prefs.settings.noAmounts, { id, args -> words.get(id, *args) }, { words.money(it) }, { words.whole(it) })
        fun activity(link: AppLink, code: Int) = PendingIntent.getActivity(context, code,
            Intent(Intent.ACTION_VIEW, Uri.parse(link.uri()), context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val open = activity(AppLink.Category(category.id), 3)
        val add = activity(AppLink.NewTransaction(category = category.id), 1)
        val endIntent = PendingIntent.getBroadcast(context, 2, Intent(context, ShoppingRunReceiver::class.java), PendingIntent.FLAG_IMMUTABLE)
        val remaining = run.optLong("ends") - System.currentTimeMillis()
        // Each is built twice: as it is, private, and as the public version the lock screen shows in its
        // place while the phone hides sensitive content, with the bar and how the category stands, no figure.
        val notification: Notification = if (Build.VERSION.SDK_INT >= 36) {
            fun version(text: String, chip: String?) = Notification.Builder(context, CHANNEL).setSmallIcon(R.drawable.widget_ic_cart)
                .setContentTitle(content.title).setContentText(text)
                .setOngoing(true).setOnlyAlertOnce(true).setTimeoutAfter(remaining).setContentIntent(open)
                // The status bar's chip: Android shows chips only while the phone is unlocked. With no figure, its icon alone.
                .apply { if (chip != null) setShortCriticalText(chip) }
                .setStyle(Notification.ProgressStyle().setProgress(content.progress).setStyledByProgress(false)
                    .setProgressSegments(listOf(Notification.ProgressStyle.Segment(1000))))
                .addAction(Notification.Action.Builder(null, words[R.string.widget_shopping_add], add).build())
                .addAction(Notification.Action.Builder(null, words[R.string.widget_shopping_end], endIntent).build())
                .apply { extras.putBoolean("android.requestPromotedOngoing", true) }
            version(content.text, content.chip).setVisibility(Notification.VISIBILITY_PRIVATE)
                .setPublicVersion(version(content.publicText, null).build()).build()
        } else {
            fun version(text: String) = NotificationCompat.Builder(context, CHANNEL).setSmallIcon(R.drawable.widget_ic_cart)
                .setContentTitle(content.title).setContentText(text)
                .setOngoing(true).setOnlyAlertOnce(true).setTimeoutAfter(remaining).setContentIntent(open)
                .setProgress(1000, content.progress, false)
                .addAction(0, words[R.string.widget_shopping_add], add).addAction(0, words[R.string.widget_shopping_end], endIntent)
            version(content.text).setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
                .setPublicVersion(version(content.publicText).build()).build()
        }
        // Checked beside notify(), where lint looks for it: without leave to notify, the run shows nothing.
        if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return
        runCatching { NotificationManagerCompat.from(context).notify(NOTIFICATION, notification) }
    }
}

/**
 * What a shopping run's notification says. [text] has its figures: what's left of what was
 * assigned, or how far over. [chip] is the status bar's figure on Android 16. [publicText] is what
 * the lock screen says in their place while the phone hides notifications' sensitive content: how
 * the category stands, in Left to spend's words, never a figure. [progress] is what's left, of
 * 1000: the bar either way.
 */
internal data class ShoppingRunContent(val title: String, val text: String, val chip: String?, val publicText: String, val progress: Int)

/**
 * A run's words for [category], under Settings › Widgets' "Show colours without amounts"
 * ([noAmounts]): with it on there's no figure anywhere, only the category, the bar and how it
 * stands, as on the widgets. The app's own Hide amounts doesn't change a run, as it doesn't change
 * the widgets. [words] are the widgets' words; [money] and [whole] write amounts as they do.
 */
internal fun shoppingRunContent(category: WidgetCategory, noAmounts: Boolean, words: (Int, Array<out Any>) -> String,
                                money: (Long) -> String, whole: (Long) -> String): ShoppingRunContent {
    val left = category.available
    val total = maxOf(category.assigned, category.spent + maxOf(left, 0L), 0L)
    val standing = words(categoryStatusWord(category.status), emptyArray())
    val text = when {
        noAmounts -> standing
        left >= 0 -> words(R.string.widget_shopping_left, arrayOf(money(left), money(total)))
        else -> words(R.string.widget_shopping_over, arrayOf(money(-left)))
    }
    return ShoppingRunContent(words(R.string.widget_shopping_title, arrayOf(category.name)), text,
        if (noAmounts) null else whole(left), standing, if (total == 0L) 0 else (maxOf(left, 0L) * 1000 / total).toInt())
}

/** End on a shopping run's notification: it goes, without opening the app. */
class ShoppingRunReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) = ShoppingRun.end(context)
}
