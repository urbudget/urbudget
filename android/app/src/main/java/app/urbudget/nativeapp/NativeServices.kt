package app.urbudget.nativeapp

import android.content.Context
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicBoolean

/**
 * A refusal from the runtime (`{"error": {code, message}}`): its [code] (CONFLICT, CONFIRM_RECONCILED,
 * STALE_PREVIEW…), or null, and the sentence a person reads, never with the code in it.
 */
class ServiceError(val code: String?, message: String) : IllegalStateException(message)

/** The runtime's code of a refusal, or of the one it was wrapped around ([ServiceError.code]). */
fun Throwable.serviceCode(): String? = generateSequence(this) { it.cause }.firstNotNullOfOrNull { (it as? ServiceError)?.code }

/** The open budget after a call (the envelope's `budget`): its revision moved ([changed]), or something else is in its place ([replaced]). */
data class OpenBudget(val id: String?, val token: String?, val changed: Boolean, val replaced: Boolean)

/**
 * A method's reply, and the open budget after it: null when that isn't known (the request never
 * reached the runtime, or the store was busy as a call beside the command queue ran). A queued
 * call, one that saves or replaces, waits for the store, so it always says.
 */
class Answer(val value: Any?, val budget: OpenBudget?) {
    /** Whether the call changed the open budget; not known (only beside the queue) reads as no change. */
    val changed: Boolean get() = budget?.changed == true
}

/** IO-only calls to the same account, sync, bank and assistant implementations used by desktop. */
object NativeServices {
    @Volatile private var ready = false
    private val eventSource = MutableSharedFlow<JSONObject>(extraBufferCapacity = 256)
    val events = eventSource.asSharedFlow()
    private val savedSource = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    private val reads = SharedServiceReads(CoroutineScope(SupervisorJob() + Dispatchers.IO))
    private val readEpoch = AtomicLong()
    private val automaticSyncRunning = AtomicBoolean(false)
    val saved = savedSource.asSharedFlow()
    private val syncCompletedSource = MutableSharedFlow<JSONObject>(replay = 1, extraBufferCapacity = 16)
    val syncCompleted = syncCompletedSource.asSharedFlow()
    @Volatile private var application: Context? = null
    private val syncStatusSource = MutableStateFlow<JSONObject?>(null)
    val syncStatus = syncStatusSource.asStateFlow()
    fun notifySaved() {
        // Only the new sync uploads a save: an account still on protocol 1 has nothing waiting.
        val newSync = syncStatus.value?.optJSONObject("sync")?.optInt("protocol") == 2
        // Include metadata-only library operations, which do not write a budget file.
        if (newSync) runCatching { call("sync_signal") }
        traced("notifySaved") {
            if (newSync) syncStatusSource.value?.let { syncStatusSource.value = JSONObject(it.toString()).put("libraryPending", true) }
            savedSource.tryEmit(Unit)
            application?.let { SyncWorker.enqueue(it) }
        }
    }
    /** The interface's language, "en" or "ar", for the engine's own messages (docs/LOCALIZATION.md). */
    @Volatile private var language: String? = null
    /** One at a time and in order, so the engine always ends on the latest language. */
    private val languageLane = Dispatchers.IO.limitedParallelism(1)
    private val languageScope = CoroutineScope(SupervisorJob() + languageLane)
    fun reportingSignal(name: String) {
        languageScope.launch(Dispatchers.IO) {
            runCatching { call("reporting", JSONObject().put("action", "signal").put("name", name)) }
        }
    }
    @Volatile private var foreground = false
    private val foregroundScope = CoroutineScope(SupervisorJob() + Dispatchers.IO.limitedParallelism(1))

    fun setForeground(active: Boolean) {
        foreground = active
        if (ready) foregroundScope.launch { sendForeground() }
    }
    private fun sendForeground() {
        runCatching { call("assistant_foreground", JSONObject().put("active", foreground)) }
    }

    @Synchronized fun initialize(context: Context) {
        if (ready) return
        // In-place upgrade from the released Tauri Android app keeps its library and sealed vault.
        val directory = if (File(context.filesDir, "budgets.json").exists() || File(context.filesDir, "budget.sqlite3").exists()) context.filesDir else File(context.filesDir, "native")
        // What this phone is called in the account's list of devices (Account & sync): the name its
        // owner gave it, else its model. The engine takes a device's name from here.
        runCatching {
            val named = android.provider.Settings.Global.getString(context.contentResolver, "device_name")?.takeIf { it.isNotBlank() }
            android.system.Os.setenv("COMPUTERNAME", named ?: android.os.Build.MODEL, true)
        }
        // A copy with a debug engine (-PrustDebug) on a phone attached to the Mac talks to the
        // development server there, as the iPhone's debug copy does: `adb reverse tcp:8795 tcp:8795`,
        // then `adb shell setprop debug.urbudget.api http://127.0.0.1:8795`.
        // Its assistant can be pointed at the stand-in for OpenAI there in the same way (scripts/assistant-standin.py):
        // `adb reverse tcp:8796 tcp:8796`, then `adb shell setprop debug.urbudget.openai http://127.0.0.1:8796/v1`.
        if (BuildConfig.RUST_DEBUG) for ((property, variable) in listOf("debug.urbudget.api" to "URBUDGET_API", "debug.urbudget.openai" to "URBUDGET_OPENAI_API")) runCatching {
            val server = ProcessBuilder("getprop", property).start().inputStream.bufferedReader().use { it.readText().trim() }
            if (server.startsWith("http://127.0.0.1:") || server.startsWith("http://localhost:")) android.system.Os.setenv(variable, server, true)
        }
        decode(NativeBridge.initialize(context.applicationContext, directory.absolutePath))
        ready = true
        application = context.applicationContext
        // Which methods answer beside the runtime's command queue: the edit queue here keeps in step with it.
        runCatching { table = (call("method_table") as JSONObject).getJSONObject("independent") }
        refreshSyncStatus()
        foregroundScope.launch { sendForeground() }
        runBlocking(languageLane) { sendLanguage() }
    }

    /**
     * Counts this copy as in use on urbudget.app when the day, week or month is new since it was last
     * counted (UsageCounts). Waits for the network, so it runs on its own; offline, nothing is marked
     * counted and the next time the app comes to the front tries again.
     */
    fun reportUsage(context: Context) {
        // Independent of the legacy daily count and its preference.
        // Custom QA suffixes can also use a release-optimized library.
        if (BuildConfig.BUILD_TYPE == "release" && BuildConfig.APPLICATION_ID == "app.urbudget" || BuildConfig.RUST_DEBUG) {
            runCatching { call("reporting", JSONObject().put("action", "tick").put("channel", "play")) }
        }
        val request = UsageCounts.request(NativePreferences(context)) ?: return
        runCatching { call("usage_report", request) }
    }

    /** Tells the engine the language the interface resolved to, now if it has started, else as it starts. */
    fun setLanguage(code: String) {
        if (language == code) return
        language = code
        if (ready) languageScope.launch { sendLanguage(); languageSentSource.tryEmit(Unit) }
    }

    private val languageSentSource = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    /** The engine took a new language: what it worded before, such as a month's row sentences, is in the old one. */
    val languageSent = languageSentSource.asSharedFlow()

    /** An engine without `set_language` keeps its own messages in English; that's not an error here. */
    private fun sendLanguage() {
        val code = language ?: return
        runCatching { call("set_language", JSONObject().put("language", code)) }
    }

    fun call(method: String, params: JSONObject = JSONObject()): Any? = callText(method, params.toString())

    /** `call`, when the parameters are already text. */
    fun callText(method: String, params: String): Any? = answerText(method, params).value

    /** `call`, with what it did to the open budget. */
    fun answer(method: String, params: JSONObject = JSONObject()): Answer = answerText(method, params.toString())

    /** The runtime's method table (`method_table`), read as the services start. */
    @Volatile private var table: JSONObject? = null

    /**
     * Whether [method] answers beside the runtime's command queue (`method_table`), so it needn't wait
     * in the edit queue either. Before the table is read, every method waits, which is always safe.
     */
    fun independent(method: String): Boolean = independentIn(table, method)

    /** [method] by the method table's `independent` part: its `prefixes`, or one of its `methods`. */
    internal fun independentIn(independent: JSONObject?, method: String): Boolean {
        if (independent == null) return false
        val prefixes = independent.optJSONArray("prefixes")
        val methods = independent.optJSONArray("methods")
        return (0 until (prefixes?.length() ?: 0)).any { method.startsWith(prefixes!!.optString(it)) } ||
            (0 until (methods?.length() ?: 0)).any { methods!!.optString(it) == method }
    }

    /**
     * Reads a screen may join while one is under way ([read]): they change nothing, and two of them
     * at once would download the same. [BUDGET_READS] answer about the open budget's revision.
     */
    private val JOINED_READS = setOf("cloud_status", "account_overview", "billing_context",
        // Device approval (cloud/pairing.rs, cloud/recovery.rs): what the account's key is, the recovery code this device
        // still holds unsaved, and whether a shown code is still waiting. Making, using or taking back a code is a command.
        "sync_key_info", "sync_recovery_unsaved", "sync_pair_state",
        // The devices that sync with the account, as Account & sync lists them, and its shared budgets and
        // their people (cloud/v2.rs). Inviting, joining and every other answer is a command: sync_membership.
        "sync_devices", "sync_household",
        "native_budget_status", "database_status", "library_snapshot", "list_backups", "backup_retention",
        "simplefin_status", "simplefin_accounts", "simplefin_preview", "simplefin_sync", "ynab_tokens", "ynab_plans", "ibkr_status", "ibkr_review_compact")
    /** Joined reads about the open budget as it is: a bank's review (`simplefin_sync`) and the store's own state. */
    val BUDGET_READS = setOf("simplefin_preview", "simplefin_sync", "native_budget_status", "database_status", "list_backups", "backup_retention", "ibkr_review_compact")
    /** Reads of the store with a request of their own (runtime.rs): the plan with changes in it, and any read made as if its `steps` were saved. */
    val STORE_READS = setOf("budget_plan", "query_budget")

    /** A bank's review of the budget shown: it goes with that revision, and one read of another is said to be out of date. */
    val REVIEWS = setOf("simplefin_sync")
    fun joined(method: String) = method in JOINED_READS

    /** Changes to the library that write no budget file, and sync's own setup: each still has something to upload. */
    private val LIBRARY_WRITES = setOf("create_budget", "library_trash", "library_restore", "library_recover", "sync_enable", "sync_setup", "sync_unlock", "sync_upgrade")

    private fun answerText(method: String, params: String): Answer = traced("service:$method") {
        check(ready) { Words[R.string.error_services_starting] }
        val changesReadContext = method in setOf("account_verify", "account_sign_out", "account_delete", "simplefin_connect", "simplefin_disconnect", "billing_verify",
            // Each changes the statement Interactive Brokers' status and review read from.
            "ibkr_connect", "ibkr_fetch", "ibkr_file", "ibkr_disconnect",
            // Each changes the account's sync key or the recovery code kept here, which sync_key_info and sync_recovery_unsaved read.
            "sync_setup", "sync_unlock", "sync_reset", "sync_lock", "sync_now", "sync_membership", "sync_recovery_create", "sync_recovery_saved")
        if (changesReadContext) readEpoch.incrementAndGet()
        try {
            val request = "{\"version\":1,\"method\":${JSONObject.quote(method)},\"params\":$params}"
            val keyed = method in setOf("edit_budget", "undo_budget", "redo_budget", "restore_recovery") &&
                JSONObject(params).optString("requestId").isNotEmpty()
            val answer = serviceReply(keyed) { NativeBridge.service(request) }
            val result = answer.value
            // Saved to the open budget (its revision moved), or to the library: there's something to upload. What sync
            // itself brings has come from the cloud. It's committed: a failure here must not read as a refusal.
            if ((answer.changed || (result is JSONObject && result.optBoolean("replayed"))) && !method.startsWith("sync_") || method in LIBRARY_WRITES) runCatching { notifySaved() }
            if (method == "sync_now" && result is JSONObject) {
                // Publish the new permissions before a listener can dismiss an old editor.
                runCatching { refreshSyncStatus() }
                syncCompletedSource.tryEmit(result)
            }
            // Each changes what the sync status says: who is signed in, whether this device holds the key, or the recovery code it keeps.
            if (method in setOf("account_verify", "account_sign_out", "account_delete", "sync_setup", "sync_unlock", "sync_upgrade", "sync_enable", "sync_reset", "sync_lock",
                    "sync_recovery_create", "sync_recovery_saved", "library_open", "library_recover",
                    "library_trash", "library_restore", "library_purge", "create_budget")) runCatching { refreshSyncStatus() }
            // Connecting an AI service, or signing out of one, changes no budget: the widgets hear of it here (widgets/WidgetRefresher.kt).
            if (method == "assistant_status" && result is JSONObject) application?.let { app.urbudget.nativeapp.widgets.WidgetRefresher.assistantSeen(it, result.optBoolean("ready")) }
            answer
        } finally {
            // Reads started while a credential transition was in progress must not be joined
            // by a new screen after the transition has finished (including partial failures).
            if (changesReadContext) readEpoch.incrementAndGet()
        }
    }

    /** Results are read-only shared snapshots. Only idempotent reads/downloads may be joined. */
    suspend fun read(method: String, params: JSONObject = JSONObject(), scopeKey: String = ""): Any? {
        require(joined(method)) { "This operation must run as an ordered command." }
        val encoded = withContext(Dispatchers.Default) { params.toString() }
        return reads.request("$method\u0000${readEpoch.get()}\u0000$scopeKey\u0000$encoded") { call(method, JSONObject(encoded)) }
    }

    /** Periodic, resume and save notifications share one automatic attempt across Activities. */
    fun syncAutomatically(): JSONObject? {
        if (!automaticSyncRunning.compareAndSet(false, true)) return null
        try {
            val status = call("cloud_status") as JSONObject
            if (!syncCanReconcile(status)) return null
            return call("sync_now", JSONObject().put("automatic", true)) as JSONObject
        } catch (error: Exception) {
            runCatching { refreshSyncStatus() }
            throw error
        } finally {
            automaticSyncRunning.set(false)
        }
    }

    private val statusEpoch = AtomicLong()
    private fun refreshSyncStatus() {
        val ticket = statusEpoch.incrementAndGet()
        val status = call("cloud_status") as JSONObject
        val library = call("library_snapshot") as JSONObject
        val entries = library.getJSONArray("entries")
        status.put("hasSavedWork", library.optBoolean("hasSavedWork"))
        status.put("libraryVersion", library.optString("version"))
        status.put("activeId", library.optString("activeId", ""))
        status.put("hasLibrary", entries.length() != 0 || !library.optBoolean("firstRun", true))
        status.put("libraryPending", (0 until entries.length()).any { entries.getJSONObject(it).optBoolean("pending") })
        status.put("shared", sharedEntries(entries))
        if (ticket != statusEpoch.get()) return
        syncStatusSource.value = status
        application?.let { SyncWorker.configure(it, syncBackgroundEligible(status)) }
    }

    suspend fun pollEvents() {
        if (!ready) return
        val events = call("host_events") as? JSONArray ?: return
        for (index in 0 until events.length()) events.optJSONObject(index)?.let { eventSource.emit(it) }
    }

    /** `initialize`'s reply: `{ok, value}` or `{ok: false, error}`. */
    private fun decode(json: String): Any? {
        val response = JSONObject(json)
        check(response.optBoolean("ok")) { response.optString("error").ifEmpty { Words[R.string.error_service_failed] } }
        return response.opt("value").takeUnless { it == JSONObject.NULL }
    }

    /** Only a keyed edit can safely retry a malformed reply after a commit. */
    internal fun serviceReply(keyed: Boolean, send: () -> String): Answer = try {
        envelope(send())
    } catch (error: org.json.JSONException) {
        if (!keyed) throw error
        envelope(send())
    }

    /** A `service` reply: `{ok, budget}`, or `{error: {code, message}, budget}`; `ok` may be null, so it's the key that counts. */
    internal fun envelope(json: String): Answer {
        val response = JSONObject(json)
        fun JSONObject.textOrNull(key: String) = if (isNull(key)) null else optString(key)
        val budget = response.optJSONObject("budget")?.let { OpenBudget(it.textOrNull("id"), it.textOrNull("token"), it.optBoolean("changed"), it.optBoolean("replaced")) }
        response.optJSONObject("error")?.let { error ->
            throw ServiceError(error.textOrNull("code"), error.textOrNull("message")?.ifBlank { null } ?: Words[R.string.error_service_failed])
        }
        if (!response.has("ok")) throw org.json.JSONException("Missing service result")
        return Answer(response.opt("ok").takeUnless { it == JSONObject.NULL }, budget)
    }
}
