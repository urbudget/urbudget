package app.urbudget.nativeapp

import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.time.YearMonth

/** What's stored now, as `load` needs it. */
sealed interface StoredBudget {
    /** The same revision the storage last gave or wrote. */
    data object Unchanged : StoredBudget
    class Parsed(val budget: JSONObject) : StoredBudget
    /** No budget is open. */
    data object Empty : StoredBudget
}

/** What an edit saved ([patch], the month's [summary]), or, with nothing saved, the [review] it needs the person's approval for first. */
class BudgetEdit(val patch: JSONObject, val summary: JSONObject?, val review: JSONObject? = null, val budget: JSONObject? = null) {
    fun applyTo(base: JSONObject): JSONObject = budget?.withPolicy(JSONObject(), base) ?: applyBudgetPatch(base, patch)

    companion object {
        /** An optional sync refresh may advance only the light copy it was computed from. */
        fun receive(reply: JSONObject, from: String, to: String): BudgetEdit? {
            if (from == to || from.substringBefore(':') != to.substringBefore(':') || reply.opt("token") != to ||
                reply.optJSONObject("editResult")?.opt("kind") != "patch") return null
            val edit = decode(reply, from) ?: return null
            val rows = edit.patch.optJSONObject("transactions") ?: return null
            val upsert = rows.optJSONArray("upsert") ?: return null
            val delete = rows.optJSONArray("delete") ?: return null
            if (edit.patch.length() != 1 || rows.has("order") ||
                (0 until upsert.length()).any { upsert.optJSONObject(it)?.opt("id") !is String } ||
                (0 until delete.length()).any { delete.opt(it) !is String }) return null
            return edit
        }

        /** Decode before adopting the token. Null requires a fresh read of the saved budget. */
        fun decode(reply: JSONObject, expected: String): BudgetEdit? {
            reply.optJSONObject("review")?.let { return BudgetEdit(JSONObject(), null, it) }
            val token = (reply.opt("token") as? String)?.takeIf { it.isNotEmpty() } ?: return null
            val patch = reply.optJSONObject("patch")
            val snapshot = reply.optJSONObject("budget")
            val summary = reply.optJSONObject("summary")
            if (reply.has("editResult")) {
                val result = reply.optJSONObject("editResult") ?: return null
                if (result.opt("version") != 1) return null
                when (result.opt("kind")) {
                    "snapshot" -> if (snapshot == null || result.has("baseToken")) return null
                    "patch", "unchanged" -> {
                        if (reply.has("budget") || patch == null || expected.isEmpty() || result.opt("baseToken") != expected) return null
                        if (result.opt("kind") == "unchanged" && (token != expected || patch.length() != 0)) return null
                    }
                    else -> return null
                }
            }
            if (snapshot != null) {
                if (reply.has("patch") && patch?.length() != 0) return null
                return BudgetEdit(JSONObject(), summary, budget = snapshot)
            }
            return BudgetEdit(patch ?: return null, summary)
        }
    }
}

/** The store: edits run on the engine's own copy (`edit_budget`), so the app keeps no whole budgets. */
interface BudgetStorage {
    fun read(): String?
    /**
     * [json] in place of the open budget, if that's still at [expectedToken] (`restore_budget`): one
     * change Undo takes back, made after the store's verified backup of what it replaces. Returns
     * what's stored now, as `open` would.
     */
    fun restore(json: String, expectedToken: String): StoredBudget = error("Not an engine-edit storage")
    fun create(json: String): Unit = error("Not an engine-edit storage")
    fun createLocal(json: String) { create(json) }
    fun restoreCopy(json: String) { create(json) }
    val identity: String? get() = null
    val revision: String? get() = null
    /** Undo and Redo are the store's own. */
    val canUndo: Boolean get() = false
    val canRedo: Boolean get() = false
    fun open(): StoredBudget
    fun openAfterSync(base: JSONObject, from: String, to: String): StoredBudget = open()
    /** Forget the revision, so the next `open` reads the budget. */
    fun invalidate() {}
    /** The whole stored budget as compact text, on a worker: exports. Null when none is open. */
    fun complete(): String? = read()
    /**
     * `asOfMonth` is the as-of month, or a day (`yyyy-MM-dd`) whose month it is: the reply's totals
     * are then seen on that day, so day rules such as a loan minimum past due are right at once
     * (brief 01 wave 3). The same for Undo and Redo.
     */
    fun edit(steps: JSONArray, month: String, asOfMonth: String): BudgetEdit = error("Not an engine-edit storage")
    fun undoEdit(month: String, asOfMonth: String): BudgetEdit = error("Not an engine-edit storage")
    fun redoEdit(month: String, asOfMonth: String): BudgetEdit = error("Not an engine-edit storage")
    /** A read or a dry run on the store's copy. With `revision`, throws `StaleBudget` if that's no longer what's stored. */
    fun query(method: String, params: JSONObject, revision: String?): Any? = error("Not an engine-edit storage")
    /**
     * Brief 01: an edit, Undo or Redo again with the key of the review the person approved
     * ([BudgetRepository.ReviewNeeded]); without one, as ever. One that needs approval saves nothing
     * and comes back as its review ([BudgetEdit.review]).
     */
    fun edit(steps: JSONArray, month: String, asOfMonth: String, approval: String?): BudgetEdit =
        if (approval == null) edit(steps, month, asOfMonth) else error("Not an engine-edit storage")
    fun historyEdit(redo: Boolean, month: String, asOfMonth: String, approval: String?): BudgetEdit = when {
        approval != null -> error("Not an engine-edit storage")
        redo -> redoEdit(month, asOfMonth)
        else -> undoEdit(month, asOfMonth)
    }
    /**
     * The change the recovery file keeps (an edit that couldn't be saved) saved as one edit, as [edit]
     * saves steps (`restore_recovery`); without a file, nothing changes.
     */
    fun restoreRecovery(month: String, asOfMonth: String, approval: String?): BudgetEdit = error("Not an engine-edit storage")
    /**
     * A service that waits in the runtime's command queue: a bank's or a brokerage's import saves into
     * the open budget and replies as an edit does. The repository adopts the token after decoding.
     */
    fun service(method: String, params: JSONObject): Answer = error("Not an engine-edit storage")
    /** An edit's reply from a call made elsewhere, on the revision this storage has: its token is the store's now. */
    fun adopt(reply: JSONObject) {}
}

data class BudgetSnapshot(
    val budget: JSONObject?,
    val summary: JSONObject?,
    val reports: JSONObject?,
    val month: String,
    val undoAvailable: Boolean,
    val redoAvailable: Boolean = false,
    val identity: String? = null,
    val revision: String? = null,
)

/** Refused by the store, with what it holds now already loaded. Publish it, then show `message`. Nothing was saved. [code]: the refusal's own, if it had one. */
internal class BudgetConflict(val snapshot: BudgetSnapshot, message: String, val code: String? = null) : IllegalStateException(message)

/** Saved, but it can't be shown as it should. `snapshot` is the best view of it, if there is one. Never a failed edit. */
internal class SavedNotShown(val snapshot: BudgetSnapshot?, message: String) : RuntimeException(message)

/** The store has moved past the revision this asked about, or closed the budget. Nothing changed. */
internal class StaleBudget(message: String) : IllegalArgumentException(message)

/** The store moved on since the edit was planned: nothing was written. */
private fun Throwable.isConflict() = this is ServiceError && code == EngineCodes.CONFLICT

internal fun commandStep(method: String, params: JSONObject) = JSONObject().put("method", method).put("params", params)

/**
 * Serial transactional boundary around the shared engine. JSON is the portable desktop format:
 * unknown fields survive imports and local record edits. A new snapshot is published only after
 * validation, calculation and an atomic, durable write have all succeeded.
 */
class BudgetRepository(
    private val storage: BudgetStorage,
    private val engine: BudgetEngine = BudgetEngine { NativeBridge.invoke(it) },
    initialMonth: String = YearMonth.now().toString(),
    /** Whether the engine answers a method from its parameters alone: the runtime's method table. */
    private val budgetless: (String) -> Boolean = NativeServices::independent,
) {
    private val mutex = Mutex()
    /**
     * The working copy, published as it stands and never changed afterwards. It's the store's light
     * copy, with no `source` or `sourceExport`, so it must never go back as a whole budget.
     */
    @Volatile private var root: JSONObject? = null
    private var month: String = initialMonth
    /**
     * Brief 01: the edit, Undo or Redo waiting on its review: what it was planned on, its steps (null
     * for history, and for the recovery file's change) and as-of month; or a service's import, with
     * its [service] call.
     */
    private class Held(val base: JSONObject, val plan: JSONArray?, val asOf: String, val redo: Boolean, val recovery: Boolean = false,
                       val service: Pair<String, JSONObject>? = null)
    private var held: Held? = null
    private var cachedIdentity: String? = null
    private var cachedSummary: JSONObject? = null
    private var cachedMonth: String? = null
    /** The day [cachedSummary] was seen on. */
    private var cachedAsOf: String? = null

    fun hasExport(): Boolean = root != null
    /** The whole budget as text. Blocks on the engine: never on the main thread. */
    fun exportBudget(): String? = root?.let { storage.complete() }

    suspend fun load(): BudgetSnapshot = mutex.withLock { reload() }

    suspend fun loadAfterSync(base: JSONObject, from: String, to: String): BudgetSnapshot = mutex.withLock {
        if (base !== root || storage.revision != from || cachedIdentity != storage.identity) return@withLock reload()
        val stored = storage.openAfterSync(base, from, to)
        try { opened(stored) } catch (moved: StaleBudget) { reload() }
    }

    /** `reloadOnce`, until rows and totals come from one revision. */
    private fun reload(): BudgetSnapshot {
        repeat(2) {
            try { return reloadOnce() } catch (moved: StaleBudget) { /* Sync committed between the read and its totals. `open` sees the new token. */ }
        }
        return reloadOnce()
    }

    /** What's stored now. */
    private fun reloadOnce(): BudgetSnapshot {
        val first = storage.open()
        return opened(if (first === StoredBudget.Unchanged && root == null) { storage.invalidate(); storage.open() } else first)
    }

    /** [stored] as the working copy. The same budget keeps the same object: editors compare by identity. */
    private fun opened(stored: StoredBudget): BudgetSnapshot = when (stored) {
        StoredBudget.Unchanged -> summarised(root, month)
        is StoredBudget.Parsed -> {
            // A token can move with no change at all (a second connection, v2.rs:651).
            val kept = root?.takeIf { cachedIdentity == storage.identity && sameBudget(it, stored.budget) }
            if (kept == null) { root = stored.budget; cachedSummary = null; cachedMonth = null }
            cachedIdentity = storage.identity
            summarised(root, month)
        }
        StoredBudget.Empty -> { root = null; cachedSummary = null; cachedMonth = null; summarised(null, month) }
    }

    /** The month's totals read again, as the engine words them now that its language changed. */
    suspend fun reword(): BudgetSnapshot = mutex.withLock {
        cachedSummary = null
        settled(root, month)
    }

    suspend fun selectMonth(value: String): BudgetSnapshot = mutex.withLock {
        require(YearMonth.parse(value).toString() == value) { Words[R.string.model_choose_valid_month] }
        val previous = month
        month = value // settled's reload reads it.
        try { settled(root, value) } catch (failed: Exception) { month = previous; throw failed }
    }

    /** `template`: a category template's id (`budgetTemplates`); without one a new budget has no categories. */
    suspend fun create(name: String, currency: String, sample: Boolean, localOnly: Boolean = sample, template: String? = null): BudgetSnapshot = mutex.withLock {
        val params = JSONObject().put("name", name.trim()).put("currency", currency.uppercase()).put("month", month)
        if (!sample && template != null) params.put("template", template)
        // The sample dates none of its purchases after today.
        if (sample) params.put("today", java.time.LocalDate.now().toString())
        val value = call(if (sample) "sampleBudget" else "defaultBudget", params) as? JSONObject
            ?: error(Words[R.string.model_invalid_budget])
        // Marked as the desktop marks its sample, so Budget offers the way back out of it.
        if (sample) value.put("sample", JSONObject())
        // Dates and numbers as the device writes them, as the desktop and iPhone start a budget.
        DeviceFormats.applyTo(value, DeviceFormats.deviceLocale())
        persistNew(value, localOnly)
    }

    /** A budget the setup walkthrough's answers made (setupBudget and setupDraft, setup.rs), kept and opened. It has its name and formats already. */
    suspend fun createFrom(value: JSONObject): BudgetSnapshot = mutex.withLock { persistNew(value) }

    /**
     * The practice budget (guide/practice.rs): the sample under the name Practice, for today, in
     * [currency], marked so the app knows it. A new one is kept on this device only, as the sample is,
     * so it's never synced; [restart] starts [shown], the open one, over in place instead ([replace]),
     * keeping its place in the library.
     */
    suspend fun practice(currency: String, restart: Boolean, shown: JSONObject? = null): BudgetSnapshot = mutex.withLock {
        val today = java.time.LocalDate.now()
        val params = JSONObject().put("month", YearMonth.from(today).toString()).put("today", today.toString()).put("currency", currency.uppercase())
        val value = call("practiceBudget", params) as? JSONObject ?: error(Words[R.string.model_invalid_budget])
        value.put("practice", JSONObject())
        DeviceFormats.applyTo(value, DeviceFormats.deviceLocale())
        if (restart) replace(value, shown) else persistNew(value, localOnly = true)
    }

    /** A JSON backup in place of [shown], the open budget as the person saw it ([replace]). With none open, it's a new budget. */
    suspend fun importBudget(json: String, shown: JSONObject?): BudgetSnapshot = mutex.withLock {
        require(json.toByteArray(Charsets.UTF_8).size <= MAX_IMPORT_BYTES) { Words[R.string.model_backup_too_large] }
        val parsed = JSONObject(json.removePrefix("\uFEFF"))
        // Desktop JSON backups are bare budgets; also accept the documented versioned export envelope.
        val value = if (parsed.has("schemaVersion")) parsed else parsed.optJSONObject("budget")
            ?: throw IllegalArgumentException(Words[R.string.model_not_a_backup])
        if (shown == null && root == null) persistNew(value, restoreCopy = true) else replace(value, shown)
    }

    suspend fun command(method: String, params: JSONObject, guard: BudgetEditGuard? = null): BudgetSnapshot = mutex.withLock {
        traced("repo.command") { submit(guard) { JSONArray().put(commandStep(method, params)) } }
    }

    /** Commands each on the last one's result, saved as one change (one undo). None sends nothing. */
    suspend fun commands(guard: BudgetEditGuard?, commands: List<Pair<String, JSONObject>>): BudgetSnapshot = mutex.withLock {
        traced("repo.commands") {
            submit(guard) { JSONArray().apply { commands.forEach { (method, params) -> put(commandStep(method, params)) } }.takeIf { it.length() > 0 } }
        }
    }

    // A question for the store, at `revision` when given. It holds no persistence mutex, so a
    // report request never delays a later edit.
    fun querySnapshot(method: String, params: JSONObject, revision: String? = null): Any? =
        if (budgetless(method) && method !in NativeServices.STORE_READS) call(method, params) else storage.query(method, params, revision)

    /** Undo and Redo are the store's (50 steps). */
    suspend fun undo(): BudgetSnapshot = mutex.withLock { traced("repo.undo") { historyStep(redo = false) } }

    suspend fun redo(): BudgetSnapshot = mutex.withLock { traced("repo.redo") { historyStep(redo = true) } }

    /**
     * Saves the change the recovery file keeps (an edit that couldn't be saved) as one edit Undo takes
     * back, and the file goes (`restore_recovery`); one that touches reconciled entries is reviewed
     * first, as any edit is. One kept on an older revision is refused with the store's message, and
     * stays to be exported.
     */
    suspend fun restoreRecovery(): BudgetSnapshot = mutex.withLock {
        traced("repo.restoreRecovery") {
            held = null
            val base = root ?: error(Words[R.string.model_no_budget])
            val asOf = LocalDate.now().toString()
            val first = try { storage.restoreRecovery(month, asOf, null) } catch (refused: IllegalStateException) {
                if (!refused.isConflict()) throw refused
                null
            }
            first?.review?.let { throw hold(Held(base, null, asOf, redo = false, recovery = true), it) }
            if (first != null) return@traced applied(base, first, asOf)
            // Sync committed first: once more over what's stored now, as an edit goes again.
            val fresh = reload()
            val next = fresh.budget ?: error(Words[R.string.model_no_budget])
            val second = try { storage.restoreRecovery(month, asOf, null) } catch (refused: IllegalStateException) {
                throw if (refused.isConflict()) BudgetConflict(fresh, refused.message!!, EngineCodes.CONFLICT) else refused
            }
            second.review?.let { throw hold(Held(next, null, asOf, redo = false, recovery = true), it) }
            applied(next, second, asOf) // Outside the try: from here it's saved, not a conflict.
        }
    }

    /** [value] as a new budget, opened: synced, or kept on this device only. The store checks it before anything is written. */
    private fun persistNew(value: JSONObject, localOnly: Boolean = false, restoreCopy: Boolean = false): BudgetSnapshot = traced("repo.persist") {
        when {
            localOnly -> storage.createLocal(value.toString())
            restoreCopy -> storage.restoreCopy(value.toString())
            else -> storage.create(value.toString())
        }
        storage.invalidate()
        // The write is durable, so this can't read as a failed one: `retry()` would write it again.
        shownAfterSave(null) { reload() }
    }

    /**
     * [value] in place of [shown], the open budget the person chose to replace ([BudgetStorage.restore]):
     * one change Undo takes back. Refused by another writer, it goes once more if what's stored is
     * still [shown] (a token can move with no change); if it isn't, nothing is written and what's
     * stored is shown. With nothing shown (the open budget couldn't be read), it replaces what's open.
     * The store checks [value] before anything is written (`restore_budget`).
     */
    private fun replace(value: JSONObject, shown: JSONObject?): BudgetSnapshot = traced("repo.replace") {
        val json = value.toString()
        fun attempt(): StoredBudget {
            // A reload keeps the same object while the budget is unchanged (`opened`): another object isn't what was chosen.
            if (shown != null && root !== shown) throw BudgetConflict(reload(), Words[R.string.guard_replacement_changed])
            return storage.restore(json, storage.revision.orEmpty())
        }
        val restored = try { attempt() } catch (refused: IllegalStateException) {
            if (!refused.isConflict()) throw refused
            val fresh = reload()
            try { attempt() } catch (again: IllegalStateException) { throw if (again.isConflict()) BudgetConflict(fresh, again.message!!, EngineCodes.CONFLICT) else again }
        }
        // Saved: nothing from here may read as a failed replacement.
        shownAfterSave(null) { try { opened(restored) } catch (moved: StaleBudget) { reload() } }
    }

    /**
     * Totals for `budget`, what the store holds: they're asked of the store, at the revision they'll
     * be published with, and `StaleBudget` means it has moved on.
     */
    private fun summarised(budget: JSONObject?, month: String): BudgetSnapshot {
        if (budget == null) return BudgetSnapshot(null, null, null, month, storage.canUndo, identity = storage.identity, revision = storage.revision)
        val today = LocalDate.now().toString()
        val asOf = today
        if (cachedSummary == null || cachedMonth != month || cachedAsOf != asOf) {
            val params = calculateParams(month, today)
            // calculate validates through the shared engine before producing any totals.
            cachedSummary = storage.query("calculate", params, storage.revision) as JSONObject
            cachedMonth = month; cachedAsOf = asOf
        }
        return published(budget, cachedSummary, month)
    }

    /**
     * The month's totals seen on `today`: the day lets day rules apply, such as a loan minimum
     * past due (funding.rs). Totals after an edit come from the store seen on the edit's day too,
     * so they're kept for that day only.
     */
    private fun calculateParams(month: String, today: String) =
        JSONObject().put("month", month).put("asOfMonth", today.take(7)).put("asOfDate", today)

    /** Totals for what's shown. If the store has moved on, load it, so rows and totals move together. */
    private fun settled(budget: JSONObject?, month: String) = try { summarised(budget, month) } catch (moved: StaleBudget) { reload() }

    // Reports are computed when their screen requests its actual range and filters.
    private fun published(budget: JSONObject, summary: JSONObject?, month: String) =
        BudgetSnapshot(budget, summary, null, month, storage.canUndo, storage.canRedo, storage.identity, storage.revision)

    /**
     * One edit, run in the store. `steps` builds it from a budget, or gives null for no change: a
     * patch holds whole records and arrays, so after a refusal it's rebuilt on what's stored, never
     * resent.
     */
    private fun submit(guard: BudgetEditGuard?, steps: (JSONObject) -> JSONArray?): BudgetSnapshot {
        held = null
        val base = root ?: error(Words[R.string.model_no_budget])
        guard?.verify(base, storage.identity)
        val plan = steps(base) ?: return settled(base, month)
        val asOf = LocalDate.now().toString() // The day: its month binds a review.
        val first = try { storage.edit(plan, month, asOf) } catch (refused: IllegalStateException) {
            if (!refused.isConflict()) throw refused
            null
        }
        first?.review?.let { throw hold(Held(base, plan, asOf, false), it) }
        if (first != null) return applied(base, first, asOf)
        // Something else wrote and nothing of this edit was saved. Once more on what's stored now.
        val fresh = reload()
        val (next, second) = try {
            val next = fresh.budget ?: error(Words[R.string.model_no_budget])
            guard?.verify(next, storage.identity)
            val again = steps(next) ?: return fresh
            val edit = storage.edit(again, month, asOf)
            edit.review?.let { throw hold(Held(next, again, asOf, false), it) }
            next to edit
        } catch (needed: ReviewNeeded) {
            throw needed
        } catch (failed: Exception) {
            throw BudgetConflict(fresh, failed.message ?: Words[R.string.model_action_not_saved], (failed as? ServiceError)?.code)
        }
        return applied(next, second, asOf) // Outside the try: from here it's saved, not a conflict.
    }

    /**
     * The edit is saved. From here nothing may read as a failed edit: the screen would stay on the
     * budget from before it, and `retry()` would apply it twice. Whatever fails is `SavedNotShown`.
     * Never call this inside a try that turns failures into something else.
     */
    private fun applied(base: JSONObject, edit: BudgetEdit, asOf: String): BudgetSnapshot {
        val next = try { edit.applyTo(base) } catch (broken: Exception) {
            storage.invalidate()
            return shownAfterSave(null) { reload() }
        }
        if (next !== base) root = next
        cachedIdentity = storage.identity
        val keep = next === base && cachedSummary != null && cachedMonth == month && cachedAsOf == asOf
        if (!keep) { cachedSummary = edit.summary; cachedMonth = month.takeIf { edit.summary != null }; cachedAsOf = asOf }
        return shownAfterSave(next) { settled(next, month) }
    }

    /** `budget` without totals rather than with another revision's. Every screen takes a null summary. */
    private inline fun shownAfterSave(budget: JSONObject?, show: () -> BudgetSnapshot): BudgetSnapshot = try { show() } catch (failed: Exception) {
        throw SavedNotShown(budget?.let { published(it, null, month) }, failed.message ?: Words[R.string.model_engine_failed])
    }

    private fun historyStep(redo: Boolean): BudgetSnapshot {
        held = null
        val base = root ?: error(Words[R.string.model_no_budget])
        val asOf = LocalDate.now().toString()
        val edit = try { storage.historyEdit(redo, month, asOf, null) } catch (refused: IllegalStateException) {
            if (refused.isConflict()) throw BudgetConflict(reload(), refused.message!!, EngineCodes.CONFLICT) else throw refused
        }
        // A protected change (F05): its review first, with nothing moved.
        edit.review?.let { throw hold(Held(base, null, asOf, redo), it) }
        return applied(base, edit, asOf)
    }

    /**
     * An edit's [reply] from a call made outside this queue (an assistant's card): taken as an edit's
     * is when it was made on [base] and that's the revision here, else what's stored is read.
     */
    suspend fun adopt(reply: JSONObject, base: String?): BudgetSnapshot = mutex.withLock {
        traced("repo.adopt") {
            val shown = root
            val edit = base?.let { BudgetEdit.decode(reply, it) }
            if (shown == null || base != storage.revision || edit == null || edit.review != null) {
                storage.invalidate()
                return@traced reload()
            }
            storage.adopt(reply)
            applied(shown, edit, LocalDate.now().toString())
        }
    }

    /** A service's reply ([value]), and the budget to show after it, if it changed: [replaced] when other content is in its place. */
    class Serviced(val value: Any?, val snapshot: BudgetSnapshot?, val replaced: Boolean = false)

    /**
     * A service that waits in the runtime's command queue (A1). One that saves into the open budget (a
     * bank's or a brokerage's import, its holdings) replies as an edit does: what it changed, taken
     * here as an edit's is with no reload, or the review it needs first ([ReviewNeeded], made with
     * [approve]). One that puts other content in the open budget's place says so (`replaced`), and
     * what's stored is read. [params] goes with the month and day for the reply's totals.
     */
    suspend fun service(method: String, params: JSONObject): Serviced = mutex.withLock {
        traced("repo.service") {
            held = null
            val asOf = LocalDate.now().toString()
            val request = JSONObject(params.toString())
            if (!request.has("month")) request.put("month", month)
            if (!request.has("asOfMonth")) request.put("asOfMonth", asOf.take(7)).put("asOfDate", asOf)
            if (!request.has("light")) request.put("light", true)
            serviced(root, method, request, asOf)
        }
    }

    private fun serviced(base: JSONObject?, method: String, request: JSONObject, asOf: String): Serviced {
        // The patch is of the revision the call was sent at: what's here, when that's what it named.
        val expected = storage.revision?.takeIf { base != null && request.optString("expectedToken") == it }
        val answer = try { storage.service(method, request) } catch (refused: IllegalStateException) {
            held = null
            if (refused.isConflict()) throw BudgetConflict(reload(), refused.message!!, EngineCodes.CONFLICT) else throw refused
        }
        val reply = answer.value as? JSONObject
        reply?.optJSONObject("review")?.let { review ->
            if (base == null) throw IllegalStateException(Words[R.string.model_no_budget])
            throw hold(Held(base, null, asOf, false, service = method to JSONObject(request.toString()).apply { remove("approval") }), review)
        }
        held = null
        val edit = if (expected != null && reply != null) BudgetEdit.decode(reply, expected) else null
        return when {
            answer.budget?.replaced == true -> { storage.invalidate(); Serviced(answer.value, shownAfterSave(null) { reload() }, replaced = true) }
            !answer.changed -> Serviced(answer.value, null)
            edit != null -> {
                storage.adopt(reply!!)
                Serviced(answer.value, applied(base!!, edit, asOf))
            }
            else -> { storage.invalidate(); Serviced(answer.value, shownAfterSave(null) { reload() }) }
        }
    }

    /**
     * Brief 01: refused until the person approves it. [review] is what they see (EditReview.kt);
     * nothing was saved, and the repository keeps the edit to make with the review's key
     * ([approve]) or let go ([release]).
     */
    class ReviewNeeded(val review: JSONObject) : RuntimeException(review.optString("summary"))

    /** Keeps the edit the store answered with its [review] (worked out on the same revision, so its key is the edit's). */
    private fun hold(edit: Held, review: JSONObject): ReviewNeeded {
        held = edit
        return ReviewNeeded(review)
    }

    /**
     * Makes the held edit with the key of the review the person approved. A review gone stale is
     * read and asked again ([ReviewNeeded]); a budget changed underneath is a conflict, as for any edit.
     */
    suspend fun approve(key: String): BudgetSnapshot = mutex.withLock {
        traced("repo.approve") {
            val edit = held ?: return@traced root?.let { settled(it, month) } ?: reload()
            edit.service?.let { (method, params) ->
                return@traced serviced(edit.base, method, JSONObject(params.toString()).put("approval", JSONObject().put("previewKey", key)), edit.asOf).snapshot
                    ?: settled(edit.base, month)
            }
            val reply = try {
                when {
                    edit.recovery -> storage.restoreRecovery(month, edit.asOf, key)
                    edit.plan == null -> storage.historyEdit(edit.redo, month, edit.asOf, key)
                    else -> storage.edit(edit.plan, month, edit.asOf, key)
                }
            } catch (refused: IllegalStateException) {
                held = null
                if (refused.isConflict()) throw BudgetConflict(reload(), refused.message!!, EngineCodes.CONFLICT) else throw refused
            }
            // A review gone stale, or another review's key: the review as it is now, asked again.
            reply.review?.let { throw hold(edit, it) }
            held = null
            applied(edit.base, reply, edit.asOf)
        }
    }

    /** Lets the held edit go: nothing was saved. The budget as the repository has it now. */
    suspend fun release(): BudgetSnapshot = mutex.withLock {
        held = null
        root?.let { settled(it, month) } ?: reload()
    }

    /** An engine call that needs no budget (`engine_calls::BUDGETLESS`): budgets are the store's, read with `query`. */
    private fun call(method: String, params: JSONObject = JSONObject()): Any? = traced("repo.call:$method") {
        val request = JSONObject().put("version", 1).put("method", method).put("params", params)
        val response = JSONObject(engine.invoke(request.toString()))
        if (!response.optBoolean("ok")) throw IllegalArgumentException(if (response.has("error")) response.optString("error") else Words[R.string.model_engine_failed])
        response.opt("value").takeUnless { it == JSONObject.NULL }
    }

    companion object {
        const val MAX_IMPORT_BYTES = 32 * 1024 * 1024
    }
}

internal fun JSONObject.records(key: String): List<JSONObject> {
    val array = optJSONArray(key) ?: return emptyList()
    return (0 until array.length()).mapNotNull(array::optJSONObject)
}
