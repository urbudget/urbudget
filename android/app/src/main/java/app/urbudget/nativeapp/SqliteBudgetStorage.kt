package app.urbudget.nativeapp

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

/** Android shares desktop's revision-checked SQLite commits, automatic backups and sync bases. */
class SqliteBudgetStorage(private val context: Context) : BudgetStorage {
    private var token = ""
    private var isNew = true
    private var hasSnapshot = false
    override var identity: String? = null; private set
    override val revision: String? get() = token.takeIf(String::isNotBlank)
    override var canUndo = false; private set
    override var canRedo = false; private set

    override fun open(): StoredBudget = traced("storage.open") {
        NativeServices.initialize(context)
        if (hasSnapshot && !isNew) {
            val status = NativeServices.call("native_budget_status") as JSONObject
            if (status.getString("token") == token) { update(status); return@traced StoredBudget.Unchanged }
        }
        val snapshot = loadLight()
        update(snapshot)
        snapshot.optJSONObject("budget")?.takeUnless { isNew }?.withPolicy(snapshot)?.let(StoredBudget::Parsed) ?: StoredBudget.Empty
    }

    override fun openAfterSync(base: JSONObject, from: String, to: String): StoredBudget {
        if (!hasSnapshot || isNew || token != from) return open()
        val reply = NativeServices.call("load_budget", JSONObject().put("light", true).put("sinceToken", from)) as JSONObject
        // An older host ignores sinceToken. A newer one also sends a snapshot across gaps.
        if (!reply.has("editResult") && reply.has("budget")) {
            update(reply)
            return reply.optJSONObject("budget")?.takeUnless { isNew }?.withPolicy(reply)?.let(StoredBudget::Parsed) ?: StoredBudget.Empty
        }
        val change = BudgetEdit.receive(reply, from, to)
        if (change == null || reply.optString("databasePath") != identity) {
            invalidate()
            return open()
        }
        val next = change.applyTo(base).withPolicy(reply, base)
        update(reply)
        return StoredBudget.Parsed(next)
    }

    /** The light copy: what the app keeps of a budget. The rest stays in the store, and `complete` reads it. */
    private fun loadLight() = NativeServices.call("load_budget", JSONObject().put("light", true)) as JSONObject

    // Never the light copy: anything read here could be written back whole.
    override fun read(): String? = if (open() == StoredBudget.Empty) null else complete()

    override fun invalidate() { hasSnapshot = false; token = "" }
    // Null once sync has closed the budget: there's nothing to copy, and that must not stop a new one.
    override fun complete() = NativeServices.call("export_budget", JSONObject().put("compact", true)) as String?

    override fun restore(json: String, expectedToken: String): StoredBudget = traced("storage.restore") {
        val params = "{\"budget\":$json,\"expectedToken\":${JSONObject.quote(expectedToken)},\"light\":true}"
        val reply = NativeServices.callText("restore_budget", params) as JSONObject
        update(reply)
        StoredBudget.Parsed(reply.getJSONObject("budget").withPolicy(reply))
    }

    override fun edit(steps: JSONArray, month: String, asOfMonth: String): BudgetEdit = edit(steps, month, asOfMonth, null)
    override fun edit(steps: JSONArray, month: String, asOfMonth: String, approval: String?) =
        saved("edit_budget", JSONObject().put("steps", steps), month, asOfMonth, approval)
    override fun restoreRecovery(month: String, asOfMonth: String, approval: String?) = saved("restore_recovery", JSONObject(), month, asOfMonth, approval)
    override fun query(method: String, params: JSONObject, revision: String?): Any? = traced("storage.query") {
        try {
            // Most reads are the engine's, asked through `query_budget`; one the service answers itself goes as it is.
            if (method in NativeServices.STORE_READS) NativeServices.call(method, JSONObject(params, params.keys().asSequence().toList().toTypedArray()).put("expectedToken", revision ?: JSONObject.NULL))
            else NativeServices.call("query_budget", JSONObject().put("method", method).put("params", params)
                .put("expectedToken", revision ?: JSONObject.NULL))
        } catch (refused: ServiceError) {
            if (refused.code == EngineCodes.CONFLICT) throw StaleBudget(Words[R.string.model_changed_preview]) else throw refused
        }
    }
    override fun adopt(reply: JSONObject) = update(reply)
    override fun service(method: String, params: JSONObject): Answer = traced("storage.service") {
        NativeServices.initialize(context)
        NativeServices.answer(method, params)
    }
    override fun undoEdit(month: String, asOfMonth: String) = historyEdit(false, month, asOfMonth, null)
    override fun redoEdit(month: String, asOfMonth: String) = historyEdit(true, month, asOfMonth, null)
    override fun historyEdit(redo: Boolean, month: String, asOfMonth: String, approval: String?) =
        saved(if (redo) "redo_budget" else "undo_budget", JSONObject(), month, asOfMonth, approval)

    /**
     * An edit, Undo, Redo or the recovery file's change, saved by [method]: the reply is what changed,
     * or, with nothing saved, the review it needs first (A3).
     */
    private fun saved(method: String, request: JSONObject, month: String, asOfMonth: String, approval: String?): BudgetEdit = traced("storage.$method") {
        // The storage's own token, not the shown one: a queued second tap would conflict with the first.
        if (!request.has("requestId")) request.put("requestId", java.util.UUID.randomUUID().toString())
        request.put("expectedToken", token).put("month", month).asOf(asOfMonth).put("light", true)
        approval?.let { request.put("approval", JSONObject().put("previewKey", it)) }
        val reply = NativeServices.call(method, request) as JSONObject
        val edit = BudgetEdit.decode(reply, token)
        if (edit == null) {
            invalidate()
            val snapshot = loadLight()
            update(snapshot)
            return@traced BudgetEdit(JSONObject(), null, budget = snapshot.getJSONObject("budget"))
        }
        if (edit.review == null) update(reply)
        edit
    }

    /** The as-of month, and the day when [asOf] is one: the reply's totals are seen on it. */
    private fun JSONObject.asOf(asOf: String): JSONObject =
        put("asOfMonth", asOf.take(7)).also { if (asOf.length > 7) put("asOfDate", asOf) }

    override fun create(json: String) { createWithScope(json, false) }
    override fun createLocal(json: String) { createWithScope(json, true) }
    override fun restoreCopy(json: String) { createWithScope(json, false, restoreCopy = true) }
    private fun createWithScope(json: String, localOnly: Boolean, restoreCopy: Boolean = false) {
        val id = NativeServices.call("create_budget", JSONObject().put("budget", JSONObject(json)).put("localOnly", localOnly).put("restoreCopy", restoreCopy)) as String
        update(NativeServices.call("library_open", JSONObject().put("id", id)) as JSONObject)
    }

    private fun update(snapshot: JSONObject) = traced("storage.update") {
        if (snapshot.has("budget")) hasSnapshot = true
        token = snapshot.getString("token")
        identity = snapshot.optString("databasePath").ifBlank { null }
        isNew = snapshot.optBoolean("isNew")
        canUndo = snapshot.optBoolean("undoAvailable")
        canRedo = snapshot.optBoolean("redoAvailable")
    }
}
