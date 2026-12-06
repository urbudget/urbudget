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
        traced("notifySaved") {
            syncStatusSource.value?.let { syncStatusSource.value = JSONObject(it.toString()).put("libraryPending", true) }
            savedSource.tryEmit(Unit)
            application?.let { SyncWorker.enqueue(it) }
        }
    }
    /** The interface's language, "en" or "ar", for the engine's own messages (docs/LOCALIZATION.md). */
    @Volatile private var language: String? = null
    /** One at a time and in order, so the engine always ends on the latest language. */
    private val languageLane = Dispatchers.IO.limitedParallelism(1)
    private val languageScope = CoroutineScope(SupervisorJob() + languageLane)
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
        val request = UsageCounts.request(NativePreferences(context)) ?: return
        runCatching { call("usage_report", request) }
    }

    /** Tells the engine the language the interface resolved to, now if it has started, else as it starts. */
    fun setLanguage(code: String) {
        if (language == code) return
        language = code
        if (ready) languageScope.launch { sendLanguage() }
    }

    /** An engine without `set_language` keeps its own messages in English; that's not an error here. */
    private fun sendLanguage() {
        val code = language ?: return
        runCatching { call("set_language", JSONObject().put("language", code)) }
    }

    fun call(method: String, params: JSONObject = JSONObject()): Any? = callText(method, params.toString())

    /** `call`, when the parameters are already text. */
    fun callText(method: String, params: String): Any? = traced("service:$method") {
        check(ready) { Words[R.string.error_services_starting] }
        val changesReadContext = method in setOf("account_verify", "account_sign_out", "account_delete", "simplefin_connect", "simplefin_disconnect", "billing_verify",
            // Each changes the statement Interactive Brokers' status and review read from.
            "ibkr_connect", "ibkr_fetch", "ibkr_file", "ibkr_disconnect",
            // Each changes the account's sync key or the recovery code kept here, which sync_key_info and sync_recovery_unsaved read.
            "sync_setup", "sync_unlock", "sync_reset", "sync_recovery_create", "sync_recovery_saved")
        if (changesReadContext) readEpoch.incrementAndGet()
        try {
            val result = decode(NativeBridge.service("{\"version\":1,\"method\":${JSONObject.quote(method)},\"params\":$params}"))
            if (method in setOf("create_budget", "library_trash", "library_restore", "library_recover", "sync_enable", "sync_setup", "sync_unlock", "sync_upgrade", "save_budget", "edit_budget", "native_apply_patch", "assistant_apply_commit", "assistant_undo_commit", "simplefin_import", "simplefin_holdings", "ibkr_apply", "ibkr_import", "accept_ynab_import", "resolve_ynab", "undo_budget", "redo_budget", "restore_backup_file", "restore_budget", "apply_due_schedules")) runCatching { notifySaved() } // It's committed: a failure here must not read as a refusal.
            if (method in setOf("sync_now", "sync_resolve") && result is JSONObject) syncCompletedSource.tryEmit(result)
            // Each changes what the sync status says: who is signed in, whether this device holds the key, or the recovery code it keeps.
            if (method in setOf("account_verify", "account_sign_out", "account_delete", "sync_setup", "sync_unlock", "sync_upgrade", "sync_enable", "sync_reset", "sync_lock",
                    "sync_recovery_create", "sync_recovery_saved")) refreshSyncStatus()
            // Connecting an AI service, or signing out of one, changes no budget: the widgets hear of it here (widgets/WidgetRefresher.kt).
            if (method == "assistant_status" && result is JSONObject) application?.let { app.urbudget.nativeapp.widgets.WidgetRefresher.assistantSeen(it, result.optBoolean("ready")) }
            result
        } finally {
            // Reads started while a credential transition was in progress must not be joined
            // by a new screen after the transition has finished (including partial failures).
            if (changesReadContext) readEpoch.incrementAndGet()
        }
    }

    /** Results are read-only shared snapshots. Only idempotent reads/downloads may be joined. */
    suspend fun read(method: String, params: JSONObject = JSONObject(), scopeKey: String = ""): Any? {
        require(NativeServicePolicy.coalesce(method)) { "This operation must run as an ordered command." }
        val encoded = withContext(Dispatchers.Default) { params.toString() }
        return reads.request("$method\u0000${readEpoch.get()}\u0000$scopeKey\u0000$encoded") { call(method, JSONObject(encoded)) }
    }

    /** Periodic, resume and save notifications share one automatic attempt across Activities. */
    fun syncAutomatically(): JSONObject? {
        if (!automaticSyncRunning.compareAndSet(false, true)) return null
        try {
            val status = call("cloud_status") as JSONObject
            if (!syncCanReconcile(status)) return null
            return (call("sync_now") as JSONObject).also {
                refreshSyncStatus()
            }
        } finally {
            runCatching { refreshSyncStatus() }
            automaticSyncRunning.set(false)
        }
    }

    private fun refreshSyncStatus() {
        val status = call("cloud_status") as JSONObject
        val entries = (call("library_snapshot") as JSONObject).getJSONArray("entries")
        status.put("libraryPending", (0 until entries.length()).any { entries.getJSONObject(it).optBoolean("pending") })
        syncStatusSource.value = status
        application?.let { SyncWorker.configure(it, syncBackgroundEligible(status)) }
    }

    suspend fun pollEvents() {
        if (!ready) return
        val events = call("host_events") as? JSONArray ?: return
        for (index in 0 until events.length()) events.optJSONObject(index)?.let { eventSource.emit(it) }
    }

    private fun decode(json: String): Any? {
        val response = JSONObject(json)
        check(response.optBoolean("ok")) { response.optString("error").ifEmpty { Words[R.string.error_service_failed] } }
        return response.opt("value").takeUnless { it == JSONObject.NULL }
    }
}
