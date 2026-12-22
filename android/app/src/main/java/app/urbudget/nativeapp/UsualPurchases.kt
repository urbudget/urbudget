package app.urbudget.nativeapp

import android.content.Context
import android.os.SystemClock
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.util.UUID

/**
 * The usual's widget (docs/plans/2026-12-02-widgets.md §8.4): the one widget that changes the
 * budget. A tap adds the purchase with no screen open, here in the app's own process, through the
 * same repository and the same `saveTransaction` the transaction editor's Save uses, on the
 * store's own copy; Undo takes that one transaction out as the editor's Delete does. The store
 * tells sync of it as of any save (NativeServices.notifySaved), and an Activity that's running
 * loads the budget again ([changed]).
 *
 * Taps are carried out one at a time, and the same usual tapped again within two seconds of being
 * added isn't added twice ([tap]): that's a tap made before the widget could say "Added" (the app
 * was still starting), not a second purchase.
 *
 * When in doubt nothing is added: with no budget open, or the purchase's account or category
 * gone, hidden or archived since the widget was drawn, [add] gives null and the widget opens the
 * editor filled in.
 */
internal object UsualPurchases {
    private val changedSource = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    /** A change was made here: what a running Activity shows is behind the store until it loads again. */
    val changed = changedSource.asSharedFlow()
    /** One at a time: each tap, and each Undo, works on what the one before it left. */
    private val lane = Mutex()

    /** The same usual tapped again this soon after it was added is the first tap again. */
    const val AGAIN = 2_000L

    /** What a tap on a usual came to. */
    sealed interface Tap {
        data class Added(val id: String) : Tap
        /** The purchase just added, tapped again: nothing more was added. */
        data object Repeated : Tap
        /** Nothing was added: no budget open, or its account or category gone. */
        data object Failed : Tap
    }

    private data class Last(val id: String, val usual: List<Any>, val at: Long)
    /** The purchase last added here, and when its save finished on [tap]'s clock. */
    private var last: Last? = null

    /**
     * The purchase as the editor would save it: dated [today], uncleared, money out of [accountId], all of it in [categoryId],
     * under [subcategoryId] when it has one.
     */
    fun record(id: String, payee: String, amount: Long, accountId: String, categoryId: String, today: LocalDate,
               subcategoryId: String? = null): JSONObject =
        JSONObject().put("id", id).put("date", today.toString()).put("accountId", accountId).put("payee", payee).put("memo", "")
            .put("amount", -amount).put("status", "uncleared").put("approved", true).put("flag", JSONObject.NULL)
            .put("transferAccountId", JSONObject.NULL).put("transferStatus", JSONObject.NULL)
            .put("splits", JSONArray().put(JSONObject().put("categoryId", categoryId).put("unassigned", false).put("amount", -amount)
                .apply { subcategoryId?.let { put("subcategoryId", it) } }))

    /**
     * The subcategory to save (plan 3.6, A22): [intended], the one the widget showed, while the engine says the payee's own rule
     * or saved default still gives exactly it under [categoryId] (`widgetUsualChild`); changed, archived or gone since, none,
     * so the purchase is saved under the category alone and never under another subcategory. A read that fails gives none too.
     */
    fun child(repository: BudgetRepository, intended: String?, payee: String, accountId: String, categoryId: String): String? {
        if (intended.isNullOrEmpty()) return null
        val asked = JSONObject().put("payee", payee).put("categoryId", categoryId).put("accountId", accountId).put("subcategoryId", intended)
        val answer = runCatching { repository.querySnapshot("widgetUsualChild", asked) as? JSONObject }.getOrNull()
        return answer?.optString("subcategoryId")?.takeIf { it == intended }
    }

    /** Whether [budget] can still take the purchase as it was: its account open, its category there and shown. */
    fun fits(budget: JSONObject, payee: String, amount: Long, accountId: String, categoryId: String): Boolean {
        if (payee.isBlank() || amount <= 0) return false
        val account = budget.records("accounts").firstOrNull { it.optString("id") == accountId } ?: return false
        val category = budget.records("categories").firstOrNull { it.optString("id") == categoryId } ?: return false
        return !account.optBoolean("archived") && !category.optBoolean("hidden")
    }

    /** Adds the purchase to what [repository] stores, under [subcategoryId] while [child] says it holds. The new transaction's id, or null when nothing was added. */
    suspend fun add(repository: BudgetRepository, payee: String, amount: Long, accountId: String, categoryId: String,
                    today: LocalDate = LocalDate.now(), id: String = UUID.randomUUID().toString(), subcategoryId: String? = null): String? {
        val budget = repository.load().budget ?: return null
        if (!fits(budget, payee, amount, accountId, categoryId)) return null
        val child = child(repository, subcategoryId, payee, accountId, categoryId)
        val saved = try {
            repository.saveTransaction(transactionToSave(record(id, payee, amount, accountId, categoryId, today, child)))
        } catch (_: SavedNotShown) {
            return id // It's in the store: saying otherwise would have the person enter it twice.
        }
        return id.takeIf { saved.budget?.records("transactions")?.any { it.optString("id") == id } == true }
    }

    /** Takes the transaction [id] out of what [repository] stores. False when it wasn't there any more. */
    suspend fun remove(repository: BudgetRepository, id: String): Boolean {
        val budget = repository.load().budget ?: return false
        if (budget.records("transactions").none { it.optString("id") == id }) return false
        repository.command("workflow", JSONObject().put("action", JSONObject().put("type", "bulk").put("ids", JSONArray().put(id)).put("operation", "delete")))
        return true
    }

    /**
     * One tap on a usual, in its turn: the purchase is added unless it's the one just added, tapped
     * again within [AGAIN] of that save finishing ([now], in ms, is the clock both are read on).
     */
    suspend fun tap(repository: BudgetRepository, payee: String, amount: Long, accountId: String, categoryId: String,
                    today: LocalDate = LocalDate.now(), subcategoryId: String? = null, now: () -> Long = SystemClock::elapsedRealtime): Tap = lane.withLock {
        val usual = listOf<Any>(payee, amount, accountId, categoryId)
        if (last?.let { it.usual == usual && now() - it.at in 0 until AGAIN } == true) return@withLock Tap.Repeated
        val id = add(repository, payee, amount, accountId, categoryId, today, subcategoryId = subcategoryId) ?: return@withLock Tap.Failed
        // Timed from the save finishing, not from the tap: a slow start is the very case this is for.
        last = Last(id, usual, now())
        Tap.Added(id)
    }

    /** Undo, in its turn: [remove], after which the same usual may be added again at once. */
    suspend fun undo(repository: BudgetRepository, id: String): Boolean = lane.withLock {
        remove(repository, id).also { if (last?.id == id) last = null }
    }

    /** [tap] on the open budget. Never throws: any failure adds nothing. */
    suspend fun tap(context: Context, payee: String, amount: Long, accountId: String, categoryId: String, subcategoryId: String? = null): Tap =
        (onStore(context) { tap(it, payee, amount, accountId, categoryId, subcategoryId = subcategoryId) } ?: Tap.Failed).also { if (it is Tap.Added) changedSource.tryEmit(Unit) }

    /** [undo] on the open budget. Never throws: null when the store couldn't be read or changed, so the purchase is still in it. */
    suspend fun undo(context: Context, id: String): Boolean? =
        onStore(context) { undo(it, id) }.also { if (it == true) changedSource.tryEmit(Unit) }

    private suspend fun <T : Any> onStore(context: Context, change: suspend (BudgetRepository) -> T): T? = withContext(Dispatchers.IO) {
        runCatching {
            val app = context.applicationContext
            NativeServices.initialize(app)
            change(BudgetRepository(SqliteBudgetStorage(app)))
        }.getOrNull()
    }
}
