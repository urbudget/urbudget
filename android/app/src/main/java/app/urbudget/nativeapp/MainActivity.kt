package app.urbudget.nativeapp

import android.os.Bundle
import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import androidx.activity.viewModels
import androidx.appcompat.app.AppCompatActivity
import androidx.browser.customtabs.CustomTabsIntent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.FileProvider
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.*
import org.json.JSONObject
import java.io.File
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import app.urbudget.nativeapp.ui.ProvideLanguage
import app.urbudget.nativeapp.ui.TapAwayHost
import app.urbudget.nativeapp.ui.UrBudgetApp
import app.urbudget.nativeapp.ui.UrBudgetTheme
import app.urbudget.nativeapp.ui.AmountPrivacyCover
import androidx.compose.runtime.snapshotFlow

/**
 * AppCompat's activity, so the app's own language (AppLanguage) applies on every Android version.
 * It handles locale changes itself: a new language redraws the screens in place, keeping the page,
 * open editors and unsaved edits.
 */
class MainActivity : AppCompatActivity() {
    private val model: BudgetViewModel by viewModels()
    private val assistant: AssistantController by viewModels()
    /** The configuration the screens are drawn in; a language change replaces it. */
    private var interfaceConfiguration by mutableStateOf<Configuration?>(null)
    /** Whether the activity is started: on screen, or about to be. */
    @Volatile private var inFront = false
    /** Hidden amounts (AmountPrivacy): the plain cover is drawn over the app while it isn't in front. */
    private var covered by mutableStateOf(false)
    /** Pages and files the core asked to open while the app was behind another, for when it's in front again. */
    private val toOpen = ArrayDeque<JSONObject>()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Hidden amounts (AmountPrivacy) are read before the first frame, so it's drawn with masks.
        AmountPrivacy.load(NativePreferences(this).hideAmounts)
        applyLanguage()
        enableEdgeToEdge()
        // Made here, before the workers below can ask for it: `by viewModels()` takes no lock. A worker and
        // the first frame asking at once each make one, the store clears the first, and a screen left on
        // that one shows the welcome page over a budget that's still there.
        val model = model
        val assistant = assistant
        setContent {
            ProvideLanguage(interfaceConfiguration ?: resources.configuration) {
                UrBudgetTheme {
                    androidx.compose.foundation.layout.Box {
                        TapAwayHost { UrBudgetApp(model) }
                        if (covered && AmountPrivacy.hidden) AmountPrivacyCover()
                    }
                }
            }
        }
        // While amounts are hidden, the recents screen keeps no picture of the app (Android 13 on);
        // before that, the cover drawn as it pauses is what it keeps. No FLAG_SECURE: screenshots stay the person's.
        lifecycleScope.launch {
            snapshotFlow { AmountPrivacy.hidden }.collect { hidden ->
                if (!hidden) covered = false
            }
        }
        // Search UrBudget (Request 57) keeps out of the recents picture whether or not amounts are hidden:
        // Android 13 on, by the platform's setRecentsScreenshotEnabled; before that, search's own cover,
        // drawn as the app pauses (SearchHost), is what the picture keeps.
        lifecycleScope.launch {
            snapshotFlow { AmountPrivacy.hidden || app.urbudget.nativeapp.ui.SearchPresence.open }.collect { private ->
                if (android.os.Build.VERSION.SDK_INT >= 33) setRecentsScreenshotEnabled(!private)
            }
        }
        if (savedInstanceState == null) intent?.getStringExtra(SmsWorker.PAGE)?.let { PageRequests.page.value = it }
        if (savedInstanceState == null) takeSyncLink(intent)
        // Debug builds: `--ez reminderNow true` shows the weekly check-in's reminder now, to see it and where it leads.
        if (BuildConfig.DEBUG && intent?.getBooleanExtra("reminderNow", false) == true) WeeklyReminder.showNow(applicationContext)
        // `--ez billsNow true` shows today's bills' reminder, if a bill is due on the day chosen (the day before while they're off).
        if (BuildConfig.DEBUG && intent?.getBooleanExtra("billsNow", false) == true) lifecycleScope.launch { runCatching { BillReminders.showNow(applicationContext) } }
        // Debug builds: `am start -S --el slowPages 1500` makes every page load that much slower, to see a slow one;
        // `--es failPages bank:status,ibkr` (or "all") makes the first load of those pages fail, to see a failure and its Try again.
        intent?.let(::debugPageTiming)
        // The core's events are read by asking for them. At rest that's a few times a second while the
        // app is in front. While a reply runs it's ten times a second and carries on behind another
        // app, for as long as the process lives: the core waits only so long for the phone's answer
        // to a bank-text lookup, and the conversation should be whole when the user comes back.
        lifecycleScope.launch(Dispatchers.IO) {
            runCatching { NativeServices.initialize(applicationContext) }
            while (isActive) {
                val replying = assistant.replyRunning
                if (replying || inFront) runCatching { NativeServices.pollEvents() }
                delay(assistantPollDelay(replying))
            }
        }
        lifecycleScope.launch {
            NativeServices.events.collect { event ->
                val payload = event.optJSONObject("payload") ?: return@collect
                when (event.optString("event")) {
                    // Something to open is opened once the app is in front again.
                    "host://open-url", "host://open-file" -> if (inFront) open(event, payload) else toOpen += event
                    // The assistant's bank-text questions (services assistant/phone.rs), answered here whether or not the app is in front.
                    "assistant://phone" -> launch {
                        val answer = BankTextsAssistant.answer(applicationContext, model, payload)
                        runCatching { withContext(Dispatchers.IO) { NativeServices.call("assistant_phone_reply", JSONObject().put("requestId", payload.optString("requestId")).put("answer", answer)) } }
                    }
                }
            }
        }
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                launch { while (toOpen.isNotEmpty()) toOpen.removeFirst().let { open(it, it.optJSONObject("payload") ?: JSONObject()) } }
                launch(Dispatchers.IO) {
                    runCatching { NativeServices.initialize(applicationContext) }
                    model.refresh()
                    // What's come due is posted in the edit queue, after the budget is read again.
                    if (NativePreferences(applicationContext).automaticSchedules) model.postDueSchedules()
                    // Every thirty seconds while the app is open, as on the iPhone: signed out, it only reads the status again.
                    while (isActive) {
                        syncIfReady()
                        delay(30_000)
                    }
                }
                // Counted as in use, at most once a day, each time the app comes to the front.
                launch(Dispatchers.IO) { runCatching { NativeServices.initialize(applicationContext); NativeServices.reportUsage(applicationContext) } }
                launch(Dispatchers.IO) {
                    // A bounded JNI wait uses an IO thread. Rotation and backgrounding cancel
                    // the collector. The shared service retains unclaimed work for the next one.
                    while (isActive) {
                        val status = NativeServices.syncStatus.value
                        if (status?.optJSONObject("sync")?.optInt("protocol") == 2 &&
                            syncCanReconcile(status) && NativePreferences(applicationContext).automaticSync) {
                            val result = runCatching { NativeServices.call("sync_wait") as JSONObject }.getOrNull()
                            if (isActive && result?.optBoolean("wake") == true) syncIfReady()
                            if (result == null) delay(2000)
                        } else delay(1000)
                    }
                }
                // WorkManager can finish while the Activity is visible. Consume that exact report.
                launch(Dispatchers.IO) { NativeServices.syncCompleted.collect { report -> runCatching { model.refreshAfterSync(report) } } }
                // The usual's widget added or took back a purchase while the app is on screen (split screen): the budget is loaded again.
                launch { UsualPurchases.changed.collect { model.refresh() } }
            }
        }
    }

    private val connectivity = object : android.net.ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: android.net.Network) {
            if (inFront) lifecycleScope.launch(Dispatchers.IO) { syncIfReady() }
        }
    }

    override fun onStart() {
        super.onStart()
        inFront = true
        runCatching { getSystemService(android.net.ConnectivityManager::class.java).registerDefaultNetworkCallback(connectivity) }
        NativeServices.setForeground(true)
        // A reply may have ended while the app was behind another: the open conversation is read again.
        assistant.reloadThread()
        // The weekly check-in's reminder, when it's on, has the right one waiting (WeeklyReminder.kt): after
        // an update or a restore, or leave to notify given in Settings meanwhile. Off, none waits.
        WeeklyReminder.ensure(applicationContext)
        BillReminders.ensure(applicationContext)
        // The widgets: written again, their midnight redraw kept booked, the weekly note asked for when it's due.
        app.urbudget.nativeapp.widgets.WidgetRefresher.request(applicationContext)
        lifecycleScope.launch(Dispatchers.IO) {
            runCatching { app.urbudget.nativeapp.widgets.WidgetWorker.schedule(applicationContext) }
            runCatching { NativeServices.initialize(applicationContext); app.urbudget.nativeapp.widgets.WeeklyNote.maybeAsk(applicationContext) }
            runCatching { app.urbudget.nativeapp.widgets.UrWidgets.publishPreviews(applicationContext) }
        }
    }

    /** Ctrl+K from a hardware keyboard opens Search UrBudget, wherever focus is. */
    override fun dispatchKeyEvent(event: android.view.KeyEvent): Boolean {
        if (event.action == android.view.KeyEvent.ACTION_DOWN && event.keyCode == android.view.KeyEvent.KEYCODE_K && event.isCtrlPressed && event.repeatCount == 0) {
            app.urbudget.nativeapp.ui.SearchKeys.requests.value++
            return true
        }
        return super.dispatchKeyEvent(event)
    }

    override fun onPause() {
        // Hidden amounts: the cover goes over the app as it leaves the front (AmountPrivacy).
        if (AmountPrivacy.hidden) covered = true
        super.onPause()
    }

    override fun onResume() {
        super.onResume()
        covered = false
    }

    override fun onStop() {
        // Every reveal ends as the app goes behind another.
        AmountPrivacy.remask()
        inFront = false
        runCatching { getSystemService(android.net.ConnectivityManager::class.java).unregisterNetworkCallback(connectivity) }
        lifecycleScope.launch(Dispatchers.IO) { runCatching { NativeServices.call("sync_stop_wait") } }
        NativeServices.setForeground(false)
        SyncWorker.enqueue(applicationContext)
        super.onStop()
    }

    /** Opens what the core asked for: a page in a Custom Tab, or a file it made. */
    private suspend fun open(event: JSONObject, payload: JSONObject) {
        runCatching {
            when (event.optString("event")) {
                "host://open-url" -> {
                    val uri = Uri.parse(payload.getString("url"))
                    require(uri.scheme in setOf("https", "http"))
                    // A Custom Tab over the app, as iOS shows these pages in a Safari sheet: its close
                    // button always comes back here, whatever the browser does with the page's own
                    // links (Firefox asks before "Return to UrBudget" opens the app, and a "Stay in
                    // Firefox" leaves no way back). A browser without Custom Tabs opens it as before.
                    CustomTabsIntent.Builder().setShowTitle(true).build().launchUrl(this@MainActivity, uri)
                }
                "host://open-file" -> shareFile(payload.getString("path"))
            }
        }.onFailure { model.notifyError(it.message ?: getString(R.string.error_no_app_to_open)) }
    }

    /**
     * The code that adds a device to sync is a link of UrBudget's own kind, so the phone's camera
     * can open the app with it. It is handed to Account & sync, which does with it what its own
     * scanner would. A link alone unlocks nothing: the engine still needs this account's sign-in.
     */
    private fun takeSyncLink(intent: Intent?) {
        val uri = intent?.data ?: return
        if (intent.action != Intent.ACTION_VIEW || !uri.scheme.equals("urbudget", ignoreCase = true)) return
        // Opened again from the recent apps, Android hands over the link that first opened it: it was dealt with then.
        if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
        // A widget's, the tile's or a shortcut's place in the app (widgets/WidgetLinks.kt), not a sync code.
        if (uri.host.equals("open", ignoreCase = true)) {
            app.urbudget.nativeapp.widgets.AppLink.parse(uri.toString())?.let { PageRequests.link.value = it }
            return
        }
        PageRequests.syncLink.value = uri.toString()
        PageRequests.page.value = "Account & sync"
    }

    /** Debug builds: the page-loading switches from a start's extras, whether it opened the app or came to it open. */
    private fun debugPageTiming(start: Intent) {
        if (!BuildConfig.DEBUG || !(start.hasExtra("slowPages") || start.hasExtra("failPages"))) return
        app.urbudget.nativeapp.ui.PageTiming.debugDelay = start.getLongExtra("slowPages", 0L)
        app.urbudget.nativeapp.ui.PageTiming.debugFail = start.getStringExtra("failPages")?.split(',')?.map(String::trim)?.toSet().orEmpty()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        debugPageTiming(intent)
        intent.getStringExtra(SmsWorker.PAGE)?.let { PageRequests.page.value = it }
        takeSyncLink(intent)
        val uri = intent.data
        if (intent.action == Intent.ACTION_VIEW && uri?.scheme == packageName &&
            uri.host == "assistant" && uri.path == "/sign-in") {
            // Merely refresh; a browser intent can never authenticate an account.
            assistant.refreshSignInStatus()
        }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        // The screens always take the new configuration (a fold, a turn, dark mode); the words, month
        // names and engine are only set again when the language or its direction changed.
        val before = interfaceConfiguration
        if (before == null || before.locales != resources.configuration.locales || before.layoutDirection != resources.configuration.layoutDirection) applyLanguage()
        else {
            interfaceConfiguration = Configuration(resources.configuration)
            AppLanguage.keepWesternDigits()
            window.decorView.post { AppLanguage.keepWesternDigits() }
        }
    }

    /** Points the words, month names and engine at the activity's language, and redraws the screens in it. */
    private fun applyLanguage() {
        val configuration = Configuration(resources.configuration)
        val language = AppLanguage.apply(applicationContext, configuration)
        NativeServices.setLanguage(language)
        interfaceConfiguration = configuration
        // Below Android 13 AppCompat sets the default locale after this callback; keep digits Western after it too.
        window.decorView.post { AppLanguage.keepWesternDigits() }
    }

    private fun syncIfReady() {
        if (!NativePreferences(applicationContext).automaticSync) return
        runCatching {
            NativeServices.syncAutomatically()
        }
    }

    private suspend fun shareFile(path: String) {
        val exported = withContext(Dispatchers.IO) {
            val source = File(path).canonicalFile
            require(source.toPath().startsWith(filesDir.canonicalFile.toPath()) && source.isFile) { getString(R.string.error_generated_file_unavailable) }
            require(source.length() <= 64L * 1024 * 1024) { getString(R.string.error_file_too_large_to_share) }
            val directory = File(cacheDir, "exports").apply { mkdirs() }
            source.copyTo(File(directory, source.name), overwrite = true)
        }
        val uri = FileProvider.getUriForFile(this, "$packageName.files", exported)
        val type = android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(exported.extension.lowercase()) ?: "application/octet-stream"
        try {
            startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri, type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
        } catch (_: android.content.ActivityNotFoundException) {
            startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType(type).putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION),
                getString(R.string.share_file_title, exported.name)))
        }
    }
}
