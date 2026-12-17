package app.urbudget.nativeapp

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

/** Android shares desktop's revision-checked SQLite commits, automatic backups and sync bases. */
class SqliteBudgetStorage(private val context: Context) : BudgetStorage {
    private val legacy = AtomicBudgetStorage(context)
    private var token = ""
    private var isNew = true
    private var hasSnapshot = false
    private val migration = context.getSharedPreferences("library-migration", Context.MODE_PRIVATE)
    override var identity: String? = null; private set
    override val revision: String? get() = token.takeIf(String::isNotBlank)
    override val managesHistory = true
    override var canUndo = false; private set
    override var canRedo = false; private set
    override val editsInStore = true

    override fun open(): StoredBudget = traced("storage.open") {
        NativeServices.initialize(context)
        if (hasSnapshot && !isNew) {
            val status = NativeServices.call("native_budget_status") as JSONObject
            if (status.getString("token") == token) { update(status); return@traced StoredBudget.Unchanged }
        }
        var snapshot = loadLight()
        update(snapshot)
        if (isNew && !migration.getBoolean("complete", false) &&
            (NativeServices.call("library_snapshot") as JSONObject).optBoolean("firstRun", false)) {
            // Keep the original file for recovery. A failed migration never marks it complete.
            legacy.read()?.let { json ->
                // Give the repository the original bytes for a recovery export if validation
                // fails. A valid file still requires a durable SQLite commit before publishing.
                val parsed = runCatching { JSONObject(json) }.getOrNull() ?: return@traced StoredBudget.Text(json)
                val validation = JSONObject(NativeBridge.invoke(JSONObject().put("version", 1).put("method", "validate").put("budget", parsed).toString()))
                if (!validation.optBoolean("ok")) return@traced StoredBudget.Text(json)
                // Not `localOnly`: that records a choice to keep a budget off sync, and nobody made one here.
                val id = NativeServices.call("create_budget", JSONObject().put("budget", parsed)) as String
                NativeServices.call("library_open", JSONObject().put("id", id))
                // library_open's reply has no sourceExport: never adopt it.
                snapshot = loadLight()
                update(snapshot)
            }
        }
        migration.edit().putBoolean("complete", true).commit()
        snapshot.optJSONObject("budget")?.takeUnless { isNew }?.let(StoredBudget::Parsed) ?: StoredBudget.Text(null)
    }

    /** The light copy: what the app keeps of a budget. The rest stays in the store, and `complete` reads it. */
    private fun loadLight() = NativeServices.call("load_budget", JSONObject().put("light", true)) as JSONObject

    // Never the light copy: anything read here could be written back whole.
    override fun read(): String? = when (val stored = open()) {
        is StoredBudget.Text -> stored.json
        else -> complete()
    }

    override fun invalidate() { hasSnapshot = false; token = "" }
    // Null once sync has closed the budget: there's nothing to copy, and that must not stop a new one.
    override fun complete() = NativeServices.call("export_budget", JSONObject().put("compact", true)) as String?

    override fun write(json: String) = traced("storage.write") {
        val params = "{\"budget\":$json,\"expectedToken\":${JSONObject.quote(token)},\"ackOnly\":true}"
        val answer = NativeServices.callText("save_budget", params) as JSONObject
        update(answer)
        hasSnapshot = true
    }

    override fun edit(steps: JSONArray, month: String, asOfMonth: String): BudgetEdit = edit(steps, month, asOfMonth, null)
    override fun edit(steps: JSONArray, month: String, asOfMonth: String, approval: String?): BudgetEdit = traced("storage.edit") {
        // The storage's own token, not the shown one: a queued second tap would conflict with the first.
        val request = JSONObject().put("steps", steps)
            .put("expectedToken", token).put("month", month).asOf(asOfMonth).put("light", true)
        approval?.let { request.put("approval", JSONObject().put("previewKey", it)) }
        val reply = NativeServices.call("edit_budget", request) as JSONObject
        update(reply)
        BudgetEdit(reply.getJSONObject("patch"), reply.optJSONObject("summary"))
    }
    override fun reviewEdit(steps: JSONArray, asOfMonth: String) =
        NativeServices.call("edit_preview", JSONObject().put("steps", steps).put("expectedToken", token).put("asOfMonth", asOfMonth.take(7))) as JSONObject
    override fun reviewHistory(redo: Boolean) =
        NativeServices.call("history_peek", JSONObject().put("redo", redo).put("expectedToken", token)) as? JSONObject
    override fun query(method: String, params: JSONObject, revision: String?): Any? = traced("storage.query") {
        try {
            NativeServices.call("query_budget", JSONObject().put("method", method).put("params", params)
                .put("expectedToken", revision ?: JSONObject.NULL))
        } catch (refused: IllegalStateException) {
            if (refused.message?.startsWith("CONFLICT:") == true) throw StaleBudget(Words[R.string.model_changed_preview]) else throw refused
        }
    }
    override fun undoEdit(month: String, asOfMonth: String) = historyEdit(false, month, asOfMonth, null)
    override fun redoEdit(month: String, asOfMonth: String) = historyEdit(true, month, asOfMonth, null)
    override fun historyEdit(redo: Boolean, month: String, asOfMonth: String, approval: String?): BudgetEdit = traced("storage.historyEdit") {
        val request = JSONObject().put("patchOnly", true).put("expectedToken", token)
            .put("month", month).asOf(asOfMonth).put("light", true)
        approval?.let { request.put("approval", JSONObject().put("previewKey", it)) }
        val reply = NativeServices.call(if (redo) "redo_budget" else "undo_budget", request) as JSONObject
        update(reply)
        BudgetEdit(reply.getJSONObject("patch"), reply.optJSONObject("summary"))
    }

    /** The as-of month, and the day when [asOf] is one: the reply's totals are seen on it. */
    private fun JSONObject.asOf(asOf: String): JSONObject =
        put("asOfMonth", asOf.take(7)).also { if (asOf.length > 7) put("asOfDate", asOf) }

    override fun create(json: String) { createWithScope(json, false) }
    override fun createLocal(json: String) { createWithScope(json, true) }
    private fun createWithScope(json: String, localOnly: Boolean) {
        val id = NativeServices.call("create_budget", JSONObject().put("budget", JSONObject(json)).put("localOnly", localOnly)) as String
        update(NativeServices.call("library_open", JSONObject().put("id", id)) as JSONObject)
    }

    override fun retainRecovery(json: String) = legacy.retainRecovery(json)
    override fun readRecovery() = legacy.readRecovery()
    override fun hasRecovery() = legacy.hasRecovery()

    private fun update(snapshot: JSONObject) = traced("storage.update") {
        if (snapshot.has("budget")) hasSnapshot = true
        token = snapshot.getString("token")
        identity = snapshot.optString("databasePath").ifBlank { null }
        isNew = snapshot.optBoolean("isNew")
        canUndo = snapshot.optBoolean("undoAvailable")
        canRedo = snapshot.optBoolean("redoAvailable")
    }
}
