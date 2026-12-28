package app.urbudget.nativeapp.widgets

import android.content.Context
import app.urbudget.nativeapp.BillReminders
import app.urbudget.nativeapp.GuideMemory
import android.util.Log
import app.urbudget.nativeapp.NativeServices
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.SmsInbox
import app.urbudget.nativeapp.smsStorageLane
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.time.LocalDate
import java.util.Currency
import java.util.Locale

/**
 * Writes the file the widgets draw (docs/plans/2026-12-02-widgets.md §2): the engine's snapshot of
 * the open budget for today (`widgetSnapshot`), with the budget's number format, the Widgets
 * settings, the assistant's waiting cards and weekly note, and Bank messages' review. Then the
 * placed widgets are drawn again. The widgets never call the engine themselves.
 */
internal object WidgetRefresher {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val writing = Mutex()

    /** When this process last wrote the file (0 before the first): open widget sessions read it again when it changes. */
    val written = kotlinx.coroutines.flow.MutableStateFlow(0L)
    private var pending: Job? = null
    /** The budget last shown, by its key. */
    @Volatile private var shownKey: String? = null

    fun file(context: Context): File = File(context.applicationContext.filesDir, "widgets/widget.json")

    /** The file as it was last written, or null before the first. */
    fun read(context: Context): String? = file(context).takeIf { it.isFile }?.let { runCatching { it.readText() }.getOrNull() }

    /**
     * The app showed [budget] (loaded, edited, synced): its format is kept for later writes, and the
     * file is written again once changes have settled for a second.
     */
    fun budgetShown(context: Context, budget: JSONObject?, identity: String?) {
        runCatching {
            val app = context.applicationContext ?: return
            val run = WidgetPrefs(app).shopping
            if (run != null && (budget == null || identity == null ||
                    run.optString("budgetKey") != GuideMemory.budgetKey(identity))) ShoppingRun.end(app)
            // Opened over another: a reminder still showing was of that one's bills.
            val key = identity?.let(GuideMemory::budgetKey)
            if (key != null && shownKey != null && shownKey != key) BillReminders.budgetChanged(app)
            if (key != null) shownKey = key
            if (budget != null) WidgetPrefs(app).format = WidgetFormat.ofBudget(budget, ::currencySymbol)
            request(app)
        }
    }

    /** Whether the file as this process last wrote it says the assistant is connected (null before the first, or with no budget). */
    @Volatile private var connected: Boolean? = null

    /**
     * The app read the assistant's status ([ready]: an AI service is connected). Connecting one, or
     * signing out, changes no budget, so nothing else would write the file again, and the assistant's
     * widgets went on asking to connect one until the next edit. When the file says otherwise,
     * it's written again.
     */
    @Synchronized fun assistantSeen(context: Context, ready: Boolean) {
        val said = connected ?: return // Nothing written yet: the first write reads the status itself.
        if (said == ready) return
        connected = ready
        request(context)
    }

    /** Writes the file again after [wait] ms; a later request in the meantime replaces this one. */
    @Synchronized fun request(context: Context, wait: Long = 1_000) {
        val app = context.applicationContext
        pending?.cancel()
        pending = scope.launch { delay(wait); refreshNow(app) }
    }

    /** Writes the file now and redraws the widgets. Never throws: a widget keeps the last file it had. */
    suspend fun refreshNow(context: Context) = withContext(Dispatchers.IO) {
        val app = context.applicationContext
        writing.withLock {
            runCatching {
                val prefs = WidgetPrefs(app)
                NativeServices.initialize(app)
                var assistant: Boolean? = null
                val text = runCatching {
                    val composed = compose(app, prefs)
                    // The warning window changed while the engine worked: this file is of the old one, and the
                    // write the change asked for (waiting on this lock) has the new. Nothing is written or drawn.
                    if (composed.optJSONObject("prefs")?.optInt("billDays") != prefs.settings.billDays) return@withLock
                    composed.also { assistant = it.optJSONObject("assistant")?.optBoolean("connected") }.toString()
                }.getOrElse { failure ->
                    // No budget open yet (a new phone), or it couldn't be read: the widgets ask to open the app.
                    Log.i("UrBudgetWidgets", "No snapshot: ${failure.javaClass.simpleName}")
                    JSONObject().put("empty", true).put("writtenAt", System.currentTimeMillis()).put("language", language(app)).toString()
                }
                write(file(app), text)
                connected = assistant
                written.value = System.currentTimeMillis()
            }.onFailure { Log.w("UrBudgetWidgets", "Widget file not written: ${it.javaClass.simpleName}") }
            UrWidgets.updateAll(app)
            runCatching { Shortcuts.update(app) }
            // A shopping run's notification follows the same figures.
            runCatching { ShoppingRun.refresh(app) }
        }
    }

    private fun compose(context: Context, prefs: WidgetPrefs): JSONObject {
        val today = LocalDate.now()
        // The settings first: the file carries the warning window its nudges were worked out for.
        val settings = prefs.settings
        val snapshot = NativeServices.call("query_budget", JSONObject().put("method", "widgetSnapshot")
            .put("params", snapshotParams(today, settings))) as JSONObject
        val format = formatFor(snapshot, prefs.format, ::currencySymbol)
        val status = runCatching { NativeServices.call("assistant_status") as JSONObject }.getOrNull()
        val connected = status?.optBoolean("ready") == true
        val assistant = JSONObject().put("connected", connected)
        if (connected && settings.waiting) runCatching { assistant.put("waiting", NativeServices.call("assistant_waiting") as JSONObject) }
        if (connected && settings.weeklyNote) prefs.note?.let { assistant.put("note", it) }
        // Always counted: Bank messages' own widget shows them whatever the nudge's switch says.
        val bank = bankTexts(context)
        return composeFile(snapshot, format, settings, assistant, bank, System.currentTimeMillis(), language(context))
    }

    /**
     * Bank messages for the open budget ([bankTextsState]): whether it's set up and reads texts as
     * they arrive, its review (how many wait, and which way their money goes) and the texts not read
     * yet. Null when it can't be told, which the widget doesn't take for "not set up".
     */
    private fun bankTexts(context: Context): JSONObject? = runCatching {
        val identity = (NativeServices.call("native_budget_status") as JSONObject).optString("databasePath").takeIf { it.isNotEmpty() } ?: return null
        val canRead = app.urbudget.nativeapp.SmsReader.canRead(context)
        kotlinx.coroutines.runBlocking(smsStorageLane) {
            val inbox = SmsInbox.get(context)
            val draft = inbox.state(identity, "draft")
            // The review's texts are read; the rest of what waits isn't.
            val inReview = inbox.waiting(identity, reviewIds(draft)).size
            bankTextsState(draft, canRead, inbox.sources(identity).isNotEmpty(), inbox.state(identity, "auto") == "on", inbox.pendingCount(identity) - inReview)
        }
    }.onFailure { Log.w("UrBudgetWidgets", "Bank messages not read for the widgets: ${it.javaClass.simpleName}") }.getOrNull()

    private fun language(context: Context): String = runCatching { app.urbudget.nativeapp.Words[R.string.language_code] }
        .getOrElse { context.getString(R.string.language_code) }

    private fun currencySymbol(currency: String): String = runCatching { Currency.getInstance(currency).getSymbol(Locale.ENGLISH) }.getOrDefault(currency)

    private fun write(target: File, text: String) {
        target.parentFile?.mkdirs()
        val temporary = File(target.parentFile, target.name + ".tmp")
        temporary.writeText(text)
        if (!temporary.renameTo(target)) { target.delete(); check(temporary.renameTo(target)) { "rename" } }
    }
}

/**
 * How the widgets write amounts: the budget's own format as the snapshot carries it (its
 * `numberFormat` and `dateFormat`), so a write in the background before the app has shown the
 * budget is right too; else the one kept when the app last showed this currency's budget; else
 * the currency's defaults.
 */
internal fun formatFor(snapshot: JSONObject, cached: WidgetFormat?, symbolOf: (String) -> String): WidgetFormat {
    val currency = snapshot.optString("currency", "SAR")
    if (snapshot.has("dateFormat")) return WidgetFormat.ofBudget(snapshot, symbolOf)
    cached?.takeIf { it.currency == currency }?.let { return it }
    val symbol = symbolOf(currency)
    return WidgetFormat(symbol = symbol, currency = currency, placement = if (symbol == currency) "after" else "before")
}

/** What `widgetSnapshot` is asked for: [today], and the phone's warning window for bills. */
internal fun snapshotParams(today: LocalDate, settings: WidgetSettings): JSONObject =
    JSONObject().put("today", today.toString()).put("billNudgeDays", WidgetSettings.billDays(settings.billDays))

/** The widget file: the engine's snapshot as it came, with what the phone adds (spec §2). */
internal fun composeFile(snapshot: JSONObject, format: WidgetFormat, settings: WidgetSettings, assistant: JSONObject, bank: JSONObject?,
                         writtenAt: Long, language: String): JSONObject {
    val file = JSONObject(snapshot.toString())
    file.put("format", format.json()).put("prefs", settings.json()).put("assistant", assistant)
    if (bank != null) file.put("bankTexts", bank)
    return file.put("writtenAt", writtenAt).put("language", language)
}

/**
 * What the Bank messages widget is told about a budget: the review's counts ([bankTextCounts]);
 * whether it's set up, which is senders chosen with SMS access, as Bank messages and the assistant
 * count it; whether it reads texts as they arrive ("auto"), a choice made inside that set-up, not
 * the set-up itself; and how many texts came that aren't read yet.
 */
internal fun bankTextsState(draft: String?, canRead: Boolean, senders: Boolean, auto: Boolean, unread: Int): JSONObject {
    val setUp = canRead && senders
    // Without SMS access Bank messages shows no review, so the widgets don't offer one.
    return ((if (canRead) bankTextCounts(draft) else null) ?: JSONObject().put("waiting", 0).put("out", 0).put("in", 0))
        .put("setUp", setUp).put("reading", setUp && auto).put("unread", if (setUp) unread.coerceAtLeast(0) else 0)
}

/** The texts in Bank messages' review draft (SmsBatch.saved), by id. */
internal fun reviewIds(draft: String?): List<String> {
    val ids = draft?.let { runCatching { JSONObject(it) }.getOrNull() }?.optJSONArray("ids") ?: return emptyList()
    return (0 until ids.length()).map(ids::optString).filter(String::isNotEmpty)
}

/**
 * Counts Bank messages' review draft (SmsBatch.saved): rows about money that haven't been set
 * aside, and how many of them take money out and bring it in. Null when there's no review.
 */
internal fun bankTextCounts(draft: String?): JSONObject? {
    val saved = draft?.let { runCatching { JSONObject(it) }.getOrNull() } ?: return null
    val items = saved.optJSONObject("analysis")?.optJSONArray("items") ?: return null
    val dismissed = saved.optJSONArray("dismissed")?.let { a -> (0 until a.length()).map { a.optInt(it) }.toSet() }.orEmpty()
    var out = 0
    var inward = 0
    for (index in 0 until items.length()) {
        if (index in dismissed) continue
        val item = items.optJSONObject(index) ?: continue
        if (item.optString("disposition") == "ignore") continue
        val amount = item.optJSONObject("transaction")?.optString("amount").orEmpty()
        if (amount.startsWith("-")) out++ else inward++
    }
    return JSONObject().put("waiting", out + inward).put("out", out).put("in", inward)
}
