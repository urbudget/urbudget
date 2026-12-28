package app.urbudget.nativeapp

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.isActive
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.flow.updateAndGet
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.time.YearMonth
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.coroutines.resume

data class BudgetUiState(
    val loading: Boolean = true,
    val busy: Boolean = false,
    val budget: JSONObject? = null,
    val summary: JSONObject? = null,
    val ledger: JSONObject? = null,
    val reports: JSONObject? = null,
    val month: String = YearMonth.now().toString(),
    val error: String? = null,
    val undoAvailable: Boolean = false,
    val redoAvailable: Boolean = false,
    val budgetIdentity: String? = null,
    val budgetRevision: String? = null,
    /** How many times [summary] was read again in a new language: the budget is the same object, its rows' sentences aren't. */
    val wording: Int = 0,
    /** How the last export went, until it's been said. A publish leaves these: the refresh after sync closes a budget would take an `error` away unseen. */
    val exported: Boolean = false,
    val exportFailure: String? = null,
)

/**
 * Numbers the changes sent to the engine. Undo takes back whichever change came last, so a message's
 * Undo is good only while the change it speaks of is still that one.
 */
internal class EditCount {
    /** The last change sent, and whether it stands: one that didn't save left nothing of its own to take back. */
    data class Last(val edit: Long = 0, val stands: Boolean = true)

    private val sent = MutableStateFlow(Last())
    val last: StateFlow<Last> = sent.asStateFlow()

    /** The change whose own callback is running now, on the main thread: a message shown from it is about this change. */
    var reporting: Long? = null
        private set

    /** A change is being sent: its number. Every earlier one is no longer the last. */
    fun sending(): Long = sent.updateAndGet { Last(it.edit + 1) }.edit

    /** A change that was sent didn't save. */
    fun failed(edit: Long) = sent.update { if (it.edit == edit) it.copy(stands = false) else it }

    /** Whether Undo would take back this change: none has been sent since, and it wasn't one that didn't save. */
    fun isLast(edit: Long): Boolean = sent.value.let { it.stands && it.edit == edit }

    /** Runs a change's own callback, so that a message it shows knows which change it is about. */
    fun report(edit: Long, callback: () -> Unit) {
        val outer = reporting
        reporting = edit
        try { callback() } finally { reporting = outer }
    }
}

/** Keep the number assigned when this attempt entered the queue, including retries. */
internal class NumberedEdit(val number: Long, val run: suspend (Long) -> Unit) : suspend () -> Unit {
    override suspend fun invoke() = run(number)
}

/** The queue can retry a declined change even when its original screen is gone.
 * The screen can cancel its callbacks until the change has a terminal result. */
internal class ServiceSubscription(parent: Job? = null) {
    val completion = Job(parent)
    private var attempted = false

    suspend fun attempt(run: suspend (active: () -> Boolean, canInvoke: () -> Boolean) -> Unit) {
        val retry = attempted
        if (!retry && !completion.isActive) return
        attempted = true
        var declined = false
        try {
            run({ completion.isActive }, { retry || completion.isActive })
        } catch (failure: ReviewDeclined) {
            declined = true
            throw failure
        } finally {
            if (!declined) completion.complete()
        }
    }
}

/**
 * A transaction typed in for a day ahead, which belongs in Scheduled (the desktop's `scheduledAhead`,
 * types.ts): dated after [today], typed in by hand (no import source, no bank import ids), not a
 * schedule's or a loan's own row, and nothing of it cleared.
 */
internal fun scheduledAhead(t: JSONObject, today: String): Boolean {
    fun JSONObject.status(key: String) = if (isNull(key)) "uncleared" else optString(key, "uncleared")
    val id = t.optString("id")
    val splits = t.records("splits")
    return t.optString("date") > today && !t.optBoolean("hasImportSource") && !t.has("source") &&
        listOf("scheduled:", "loan-interest:", "loan-charge:").none { id.startsWith(it) } &&
        !t.has("loanCharge") && !t.optBoolean("loanInterest") && splits.none { it.has("loanCharge") } &&
        t.optString("status") == "uncleared" && t.status("transferStatus") == "uncleared" &&
        splits.all { it.optString("transferAccountId").isEmpty() || it.isNull("transferAccountId") || it.status("transferStatus") == "uncleared" } &&
        !t.has("bankImportIds")
}

class BudgetViewModel internal constructor(application: Application, private val repository: BudgetRepository) : AndroidViewModel(application) {
    constructor(application: Application) : this(application, BudgetRepository(SqliteBudgetStorage(application)))
    private val mutableState = MutableStateFlow(BudgetUiState())
    val state: StateFlow<BudgetUiState> = mutableState.asStateFlow()
    /** One queued operation: whether it shows as busy, and who says why it failed when it does ([showingOwnFailure]). */
    private class Queued(val showBusy: Boolean, val operation: suspend () -> Unit, val saysOwnFailure: (() -> Boolean)?)
    private val operations = Channel<Queued>(Channel.UNLIMITED)
    /** While a sheet sends its change through [showingOwnFailure]: whether that sheet is still there to say why it failed. */
    private val ownFailure = ThreadLocal<(() -> Boolean)?>()
    private val queryWorkers = Semaphore(2)
    /** Queries made for work done ahead (PageWarmer) wait for this, never for the pages' own two. */
    private val backgroundWorkers = Semaphore(1)
    private val refreshQueued = AtomicBoolean(false)
    var operationFailureEpoch = 0L; private set
    /** The engine's code on the last failure ([EngineCodes]), for a sheet that answers it itself; its message shows without it. */
    var operationFailureCode: String? = null; private set
    /** The last failure's message, as the app-wide error would say it, for a sheet that says it itself; null after a change declined at its review. */
    var operationFailureMessage: String? = null; private set
    private var retryOperation: (suspend () -> Unit)? = null
    /** What each page last showed, so coming back to one opens on it at once (PageKeep.kt). */
    internal val pages = PageKeep()
    /** The main pages, worked out ahead while another is open, into [pages]. */
    internal val warmer = PageWarmer(viewModelScope, pages)
    /** How many times the open budget's content has been replaced whole under its identity: part of every page's scope. */
    @Volatile internal var replacements = 0
        private set
    /** A replacement (a restored backup, a sync reset) has been made: the next snapshot published is of new content. */
    private val replacing = AtomicBoolean(false)
    /** The changes sent to the engine, numbered, for a message's Undo to know whether its change is still the last ([EditCount]). */
    internal val edits = EditCount()
    /** Brief 01: a change waiting on the person's review (EditReview.kt), shown over everything (ui/EditReviewDialog.kt). */
    private val mutableReview = MutableStateFlow<PendingReview?>(null)
    val review: StateFlow<PendingReview?> = mutableReview.asStateFlow()
    /** How a review is answered: shown and waited for; tests answer it themselves. */
    internal var askReview: suspend (JSONObject) -> ReviewAnswer = ::ask
    /** Brief 01 wave 3: a change declined at its review, kept for its message's Try again ([tryAgain]). */
    private val declined = DeclinedChanges()
    private val mutableNotSaved = MutableSharedFlow<Long>(extraBufferCapacity = 1)
    /** A change was declined at its review and kept: its number, for the message that says so and offers Try again. */
    val notSaved: SharedFlow<Long> = mutableNotSaved.asSharedFlow()

    init {
        viewModelScope.launch {
            for (queued in operations) {
                val operation = queued.operation
                if (queued.showBusy) mutableState.update { it.copy(busy = true) }
                try {
                    withContext(Dispatchers.IO) { operation() }
                } catch (cancel: CancellationException) {
                    throw cancel
                } catch (_: ReviewDeclined) {
                    // Later or Cancel at its review: nothing was saved. The change is kept for the
                    // message's Try again, and an editor that sent it keeps its draft, as for any
                    // change that wasn't saved.
                    operationFailureEpoch++; retryOperation = operation; operationFailureMessage = null
                    mutableNotSaved.tryEmit(declined.decline(operation, declineMark()))
                } catch (error: Throwable) {
                    // publish clears the error and the retry, so it goes first.
                    when (error) {
                        is BudgetConflict -> publish(error.snapshot)
                        is SavedNotShown -> error.snapshot?.let { publish(it) }
                    }
                    // Saved is saved: nothing to retry, and no failure for an editor to keep its draft over.
                    // The code comes apart from the sentence the error says.
                    operationFailureCode = EngineCodes.of(error)
                    // A coded refusal wrote nothing and asks for a fresh look: Retry would only send it again.
                    if (error is SavedNotShown || operationFailureCode != null) retryOperation = null
                    if (error !is SavedNotShown) operationFailureEpoch++
                    if (error !is SavedNotShown && operationFailureCode == null) retryOperation = operation
                    val message = error.message?.let(EngineCodes::readable) ?: Words[R.string.model_action_not_saved]
                    if (error !is SavedNotShown) operationFailureMessage = message
                    // A sheet that waits for its change says why it wasn't saved under its own fields: the
                    // app-wide error doesn't say it too, unless that sheet has gone (the owner's decision).
                    // Saved but not shown is saved, which no sheet says: that one is said here.
                    val saidBySheet = error !is SavedNotShown && queued.saysOwnFailure?.invoke() == true
                    mutableState.update { it.copy(error = if (saidBySheet) it.error else message) }
                    if (error is SavedNotShown) refresh()
                } finally {
                    mutableState.update { it.copy(busy = false, loading = false) }
                }
            }
        }
        enqueue { publish(repository.load()) }
        // The month's rows say their targets in the engine's words: a new language reads them again.
        viewModelScope.launch { NativeServices.languageSent.collect { enqueue(showBusy = false) { publish(repository.reword(), reworded = true) } } }
    }

    private fun enqueue(showBusy: Boolean = true, operation: suspend () -> Unit) {
        operations.trySend(Queued(showBusy, operation, ownFailure.get()))
    }

    /**
     * Sends the changes [send] queues as a sheet's that waits for them and says why one wasn't saved
     * under its own fields (awaitChange): while [shown] says the sheet is still there, its failure isn't
     * also the app-wide error. Any other failure, and one whose sheet has closed meanwhile, still is.
     * The sheet reads why from [operationFailureMessage].
     */
    internal fun showingOwnFailure(shown: () -> Boolean, send: () -> Unit) {
        val outer = ownFailure.get()
        ownFailure.set(shown)
        try { send() } finally { ownFailure.set(outer) }
    }

    /**
     * Queues a change to the budget that Undo would take back, numbered in [edits] as it's sent.
     * [onSuccess] runs on the main thread once it's saved and shown, as that change's own callback;
     * [onFailure] once it isn't saved, for a page that showed it ahead to take that back.
     * Not a month change, a reload or a query: those leave what Undo takes back as it was.
     */
    private fun change(onSuccess: (() -> Unit)? = null, onFailure: (() -> Unit)? = null, operation: suspend () -> Unit) {
        enqueue(operation = NumberedEdit(edits.sending()) { edit ->
            try {
                reviewed(operation)
            } catch (cancel: CancellationException) {
                throw cancel
            } catch (failure: Throwable) {
                // Saved is saved, shown or not: Undo still takes it back.
                if (failure !is SavedNotShown) {
                    edits.failed(edit)
                    if (onFailure != null) withContext(Dispatchers.Main) { onFailure() }
                }
                throw failure
            }
            if (onSuccess != null) withContext(Dispatchers.Main) { edits.report(edit, onSuccess) }
        })
    }

    /**
     * Runs a change. One that needs the person's approval (EditReview.kt) is shown to them;
     * approved, it's made with the review's key, and asked again if that review went stale;
     * declined, nothing is saved or moved and [ReviewDeclined] is thrown.
     */
    private suspend fun reviewed(operation: suspend () -> Unit) {
        var needed = try { operation(); return } catch (review: BudgetRepository.ReviewNeeded) { review }
        while (true) {
            val answer = askReview(needed.review)
            if (answer != ReviewAnswer.APPROVE) {
                publish(repository.release())
                throw ReviewDeclined(answer)
            }
            needed = try { publish(repository.approve(needed.review.optString("previewKey"))); return } catch (again: BudgetRepository.ReviewNeeded) { again }
        }
    }

    /** Shows a review and waits for the answer. */
    private suspend fun ask(review: JSONObject): ReviewAnswer {
        val budget = state.value.budget
        val pending = PendingReview(review, budget?.optString("currency")?.ifBlank { null } ?: "SAR", budget?.optString("dateFormat") == "mdy",
            CompletableDeferred())
        mutableReview.value = pending
        return try { pending.answer.await() } finally { mutableReview.compareAndSet(pending, null) }
    }

    /** The person's answer to the review on screen. */
    fun answerReview(answer: ReviewAnswer) { mutableReview.value?.answer?.complete(answer) }

    /**
     * An assistant card's apply or Undo that needs approval comes back as its review with nothing
     * saved (assistant_apply_commit, assistant_undo_commit): it's shown, and the review's key is
     * given back to send again once approved. Null when declined.
     */
    internal suspend fun approveReview(review: JSONObject): String? =
        if (askReview(review) == ReviewAnswer.APPROVE) review.optString("previewKey") else null

    fun afterPending(action: () -> Unit) { enqueue(showBusy = false) { withContext(Dispatchers.Main) { action() } } }

    private suspend fun publish(snapshot: BudgetSnapshot, replaced: Boolean = false, reworded: Boolean = false) = withContext(Dispatchers.Main.immediate) {
        traced("vm.publish") {
            // Configure before emission so the first frame and amount editors use this
            // snapshot's preferences. Unchanged loads/month changes reuse the same object.
            if (snapshot.budget !== mutableState.value.budget) snapshot.budget?.let(Money::configure)
            // Pages open on what they last showed, but never on another budget's: opening a different
            // budget forgets them, and what was being worked out ahead, so its first frames can't be the
            // last one's. So does replacing this one's content whole (an import, a restored backup, a sync
            // reset), which keeps its identity.
            val replacement = replacing.getAndSet(false) || replaced
            if (snapshot.identity != mutableState.value.budgetIdentity || replacement) {
                if (replacement) replacements++
                warmer.forget(); pages.forget()
                // A change declined at its review was for that content.
                declined.forget()
                // Another budget ends every reveal of hidden amounts.
                AmountPrivacy.remask()
                // Whatever a message's Undo spoke of isn't what Undo takes back in this content.
                edits.sending()
            }
            retryOperation = null
            // The home-screen widgets are written again once changes settle (widgets/WidgetRefresher.kt).
            app.urbudget.nativeapp.widgets.WidgetRefresher.budgetShown(getApplication(), snapshot.budget, snapshot.identity)
            mutableState.update { it.copy(budget = snapshot.budget, summary = snapshot.summary, reports = snapshot.reports,
                month = snapshot.month, undoAvailable = snapshot.undoAvailable, redoAvailable = snapshot.redoAvailable, budgetIdentity = snapshot.identity, budgetRevision = snapshot.revision,
                wording = if (reworded) it.wording + 1 else it.wording, error = null, loading = false) }
        }
    }

    /** Says [message] in the model's error. A refusal's engine code is the code-reading logic's, never the person's ([EngineCodes]). */
    fun notifyError(message: String) { mutableState.update { it.copy(error = EngineCodes.readable(message)) } }
    /** A service called outside this model (Account & sync's own calls) has replaced the budget's content whole: what's published next is new. */
    fun replacedElsewhere() { replacing.set(true); refresh() }
    /**
     * A service called outside this model (an assistant's card applied or taken back) has changed the
     * budget, as a change made here does. Its [reply] is an edit's: taken as one when it was made on
     * [base], the revision this model has, else what's stored is read.
     */
    fun editedElsewhere(reply: JSONObject, base: String?) {
        edits.sending()
        enqueue(showBusy = false) { publish(repository.adopt(reply, base)) }
    }
    fun dismissError() { mutableState.update { it.copy(error = null, exportFailure = null) } }
    // What's tried again saves after whatever was sent since it failed: it becomes the change Undo takes back.
    private fun resend(operation: suspend () -> Unit) {
        val number = edits.sending()
        enqueue(operation = if (operation is NumberedEdit) NumberedEdit(number, operation.run) else operation)
    }
    fun retry() { retryOperation?.let(::resend) ?: refresh() }
    /** Sends the change declined at its review again, for its message's Try again: it's reviewed again. Nothing once it was tried or forgotten. */
    fun tryAgain(number: Long) { declined.take(number, declineMark())?.let(::resend) }
    /** What a declined change's Try again holds to: the budget and what's saved in it (review 5, as on the desktop and the iPhone). */
    private fun declineMark(): Any = state.value.let { it.budgetIdentity to it.budgetRevision }
    fun createBudget(name: String, currency: String, sample: Boolean = false, localOnly: Boolean = sample, template: String? = null, onSuccess: () -> Unit = {}) = enqueue {
        publish(repository.create(name, currency, sample, localOnly, template)); withContext(Dispatchers.Main) { onSuccess() }
    }
    /** Keeps and opens the [budget] the setup walkthrough made from its answers, or one read from an export ([BudgetRepository.createFrom]); [said] once it's open. */
    fun createFrom(budget: JSONObject, onSuccess: () -> Unit = {}, said: String? = null) {
        val value = budget.toString()
        enqueue {
            val made = repository.createFrom(JSONObject(value))
            arrival = said
            publish(made)
            withContext(Dispatchers.Main) { onSuccess() }
        }
    }
    /** What to say once the budget being opened is on screen: a message of the page before goes with that page. */
    @Volatile private var arrival: String? = null
    fun takeArrival(): String? = arrival.also { arrival = null }
    /** Makes the practice budget and opens it, off sync (BudgetRepository.practice); [restart] starts the open one over. */
    fun practiceBudget(currency: String, restart: Boolean = false, onSuccess: () -> Unit = {}) {
        val shown = state.value.budget
        enqueue { publish(repository.practice(currency, restart, shown), replaced = restart); withContext(Dispatchers.Main) { onSuccess() } }
    }
    /**
     * Learn's practice: opens the practice budget this device keeps, or makes it (and keeps its id), after
     * noting the budget open now as the one Leave practice goes back to (NativePreferences).
     */
    fun openPractice(currency: String) {
        viewModelScope.launch {
            val prefs = NativePreferences(getApplication())
            val library = runCatching { withContext(Dispatchers.IO) { libraryEntries() } }
                .getOrElse { notifyError(it.message ?: Words[R.string.model_service_failed]); return@launch }
            library.firstOrNull { it.optBoolean("current") }?.optString("id")?.takeIf { it.isNotEmpty() && it != prefs.guidePractice }?.let { prefs.guidePracticeFrom = it }
            val kept = library.firstOrNull { it.optString("id") == prefs.guidePractice && opensFromLibrary(it) }
            // Practice's tasks are about this month, whichever month the budget left was showing.
            thisMonth()
            if (kept != null) service("library_open", JSONObject().put("id", kept.optString("id")))
            else practiceBudget(currency) {
                viewModelScope.launch {
                    runCatching { withContext(Dispatchers.IO) { libraryEntries() } }.getOrNull()?.firstOrNull { it.optBoolean("current") }?.optString("id")
                        ?.takeIf { it.isNotEmpty() }?.let { prefs.guidePractice = it }
                }
            }
        }
    }

    /** Leave practice: back to the budget it was opened from (practiceReturn). */
    fun leavePractice() {
        viewModelScope.launch {
            val prefs = NativePreferences(getApplication())
            val library = runCatching { withContext(Dispatchers.IO) { libraryEntries() } }
                .getOrElse { notifyError(it.message ?: Words[R.string.model_service_failed]); return@launch }
            val target = practiceReturn(prefs.guidePracticeFrom, prefs.guidePractice, library) ?: return@launch
            // Back on this month, where the first month's card is, whichever month practice was showing.
            thisMonth()
            service("library_open", JSONObject().put("id", target.optString("id")))
        }
    }

    /** Turns the month back to this one before another budget opens, which opens on the month last shown. */
    private suspend fun thisMonth() {
        runCatching { withContext(Dispatchers.IO) { repository.selectMonth(YearMonth.now().toString()) } }
    }

    private fun libraryEntries(): List<JSONObject> {
        NativeServices.initialize(getApplication())
        return libraryBudgets(NativeServices.call("library_snapshot") as JSONObject)
    }

    /** Rows ahead already sent to Scheduled this session: one the engine leaves where it is isn't sent again at every return. */
    private val askedAhead = java.util.Collections.synchronizedSet(HashSet<String>())

    /**
     * Posts the schedules that have come due, as an edit of the open budget, in this queue as any
     * edit is (A2), as the desktop posts them (useBudget.ts): one edit, one Undo, that first moves the
     * transactions typed in for a day ahead to Scheduled (`saveTransaction` with today as its
     * `through` runs the engine's schedule_future over the whole budget), then enters what's due
     * (`applySchedules`). Nothing when neither is there, with no budget open, or while a recovery
     * file waits to be put back: an edit would discard it. Nor while an Undo waits to be redone: an
     * edit would end its Redo. Upkeep says nothing when it can't: a budget held for a newer cloud copy
     * is refused.
     */
    fun postDueSchedules() = enqueue(showBusy = false) {
        val budget = state.value.budget ?: return@enqueue
        if (state.value.redoAvailable) return@enqueue
        val today = LocalDate.now().toString()
        val ahead = budget.records("transactions").filter { scheduledAhead(it, today) && it.optString("id") !in askedAhead }
        val due = budget.records("schedules").any { !it.optBoolean("paused") && it.optString("nextDate").let { next -> next.isNotEmpty() && next <= today } }
        if (ahead.isEmpty() && !due) return@enqueue
        runCatching {
            if (NativeServices.call("read_recovery") != null) return@runCatching
            val steps = listOfNotNull(
                ahead.firstOrNull()?.let { "saveTransaction" to JSONObject().put("transaction", JSONObject(it.toString())).put("through", today) },
                "applySchedules" to JSONObject().put("through", today))
            publish(repository.commands(null, steps))
            ahead.forEach { askedAhead += it.optString("id") }
        }.onFailure { if (it is CancellationException) throw it; if (it is SavedNotShown) refresh() }
    }

    /** Replaces the budget shown now with a JSON backup, as one change Undo takes back (BudgetRepository.importBudget). */
    fun importBudget(json: String) {
        val shown = state.value.budget
        enqueue { publish(repository.importBudget(json, shown), replaced = true) }
    }
    fun hasExport(): Boolean = repository.hasExport()
    /**
     * Writes the whole budget with `write`, after any queued edits, and leaves how it went in the state.
     * The picker has made the file by now. So this can't run in a screen's scope, where a rotation would
     * leave it empty with nothing said, and it runs off the queue, so a slow file provider holds up no edit.
     */
    fun exportBudget(write: (String) -> Unit) = enqueue {
        // Null when sync has closed the budget and the refresh that says so hasn't come yet.
        val read = runCatching { repository.exportBudget() ?: error(Words[R.string.backup_save_failed]) }
        viewModelScope.launch(Dispatchers.IO) {
            val failure = read.mapCatching(write).exceptionOrNull()
            mutableState.update { it.copy(exported = failure == null, exportFailure = failure?.let { failed -> failed.message?.let(EngineCodes::readable) ?: Words[R.string.backup_save_failed] }) }
        }
    }
    fun exportSaid() { mutableState.update { it.copy(exported = false) } }
    /** Blocks on the engine: for tests and workers. */
    internal fun exportBudget(): String? = repository.exportBudget()
    // Going to another month saves nothing, so it doesn't flash the bar that says an edit is being saved.
    fun selectMonth(month: String) = enqueue(showBusy = false) { publish(repository.selectMonth(month)) }
    private var consumedSyncReport: String? = null
    @Synchronized fun refreshAfterSync(report: JSONObject) {
        val encoded = report.toString()
        if (encoded == consumedSyncReport) return
        val library = NativeServices.call("library_snapshot") as JSONObject
        val current = state.value
        consumedSyncReport = encoded
        if (!syncInvalidatesActive(report, library, current.budgetIdentity, current.budgetRevision)) return
        val base = current.budget
        val from = current.budgetRevision
        val to = syncRefreshRevision(report, library, from)
        if (base == null || from == null || to == null) refresh()
        else queueRefresh { repository.loadAfterSync(base, from, to) }
    }
    fun refresh() = queueRefresh { repository.load() }
    private fun queueRefresh(load: suspend () -> BudgetSnapshot) {
        if (refreshQueued.compareAndSet(false, true)) enqueue(showBusy = false) {
            refreshQueued.set(false)
            publish(load())
        }
    }
    // Each moves what Undo would take back next, as a change does.
    fun requireEditAccess(): Boolean {
        if (!openForViewing(NativeServices.syncStatus.value, state.value.budgetIdentity)) return true
        notifyError(Words[R.string.household_view_only_detail])
        return false
    }

    fun undo() { if (requireEditAccess()) change { publish(repository.undo()) } }
    fun redo() { if (requireEditAccess()) change { publish(repository.redo()) } }
    /**
     * Puts back the changes an edit couldn't save (the recovery file) as one change Undo takes back,
     * reviewed first when it touches reconciled entries (BudgetRepository.restoreRecovery).
     */
    fun restoreRecovery(onSuccess: () -> Unit) = change(onSuccess) { publish(repository.restoreRecovery()) }

    private fun recordGuard(collection: String, id: String): BudgetEditGuard {
        val shown = state.value
        return BudgetEditGuard.record(shown.budget, shown.budgetIdentity, collection, id)
    }

    /**
     * A service call. What waits in the runtime's command queue (its method table) waits in this edit
     * queue too, and goes with the revision shown, so the engine refuses it when the budget moved on
     * since: a bank's import of the review shown. What it did to the open budget is the reply's own
     * to say (`changed`, `replaced`): one that saves replies as an edit does and is taken as one,
     * reviewed first when it needs approval ([BudgetRepository.service]); one that answers beside the
     * queue and changed the budget (sync, a YNAB import) has it read again.
     */
    fun service(method: String, params: JSONObject = JSONObject(), onError: (String) -> Unit = { notifyError(it) }, onDeclined: () -> Unit = {}, callback: (Any?) -> Unit = {}): Job {
        val shown = state.value
        val independent = NativeServices.independent(method)
        suspend fun perform(active: () -> Boolean, canInvoke: () -> Boolean = active) {
            var invoked = false
            var moved: OpenBudget? = null
            var syncReport: JSONObject? = null
            try {
                NativeServices.initialize(getApplication())
                // Requests become read-only when submitted. Large bank choices/file payloads
                // are encoded on this worker, never while handling a tap on the main thread.
                val request = JSONObject(params.toString())
                if ((!independent || method in NativeServices.REVIEWS) && !request.has("expectedToken")) shown.budgetRevision?.let { request.put("expectedToken", it) }
                if (!canInvoke()) return
                invoked = true
                var edit: Long? = null
                val result = when {
                    NativeServices.joined(method) -> {
                        val scope = if (method in NativeServices.BUDGET_READS) "${shown.budgetIdentity}:${shown.budgetRevision}" else ""
                        NativeServices.read(method, request, scope)
                    }
                    independent -> NativeServices.answer(method, request).also { moved = it.budget }.value
                    else -> {
                        val before = state.value.budgetRevision
                        var value: Any? = null
                        var replaced = false
                        reviewed {
                            val done = repository.service(method, request)
                            value = done.value
                            replaced = done.replaced
                            done.snapshot?.let { publish(it, replaced = done.replaced) }
                        }
                        // What it saved is a change Undo takes back, as an edit is.
                        if (!replaced && state.value.budgetRevision != before) edit = edits.sending()
                        value
                    }
                }
                if (method == "sync_now") syncReport = result as? JSONObject
                withContext(Dispatchers.Main) {
                    if (active()) {
                        if (method in NativeServices.BUDGET_READS && (state.value.budget !== shown.budget || state.value.budgetIdentity != shown.budgetIdentity || state.value.budgetRevision != shown.budgetRevision)) {
                            onError(Words[if (method in NativeServices.REVIEWS) R.string.model_changed_while_downloading else R.string.model_changed_refresh])
                        } else if (edit != null) edits.report(edit) { callback(result) }
                        else callback(result)
                    }
                }
            } catch (cancel: CancellationException) {
                throw cancel
            } catch (decline: ReviewDeclined) {
                // The queue owns the notice. Let the live sheet release its own busy state.
                withContext(Dispatchers.Main) { if (active()) onDeclined() }
                throw decline
            } catch (error: Exception) {
                withContext(Dispatchers.Main) { if (active()) onError(error.message ?: Words[R.string.model_service_failed]) }
                if (!independent) throw error
            } finally {
                // A JNI commit can finish after its screen's coroutine was cancelled. Always
                // refresh the published revision, while suppressing that screen's callback.
                val budget = moved
                if (invoked && budget != null && (budget.changed || budget.replaced)) {
                    if (budget.replaced) replacing.set(true)
                    val report = syncReport
                    if (report != null) refreshAfterSync(report) else refresh()
                }
            }
        }
        if (independent) return viewModelScope.launch(Dispatchers.IO) { perform(active = { isActive }) }
        // The sheet owns the subscription across a decline at the change's review: Try again can still answer it.
        val subscription = ServiceSubscription()
        enqueue { subscription.attempt { active, canInvoke -> perform(active, canInvoke) } }
        return subscription.completion
    }

    fun runCommand(method: String, params: JSONObject = JSONObject(), onFailure: (() -> Unit)? = null, onSuccess: () -> Unit = {}) {
        if (!requireEditAccess()) { onFailure?.invoke(); return }
        val shown = state.value
        // Command parameters are read-only after submission; guards are built from the captured
        // snapshot on the worker so large bulk selections cannot stall Compose input handling.
        change(onSuccess, onFailure) {
            val request = JSONObject(params.toString())
            val guard = BudgetEditGuard.command(shown.budget, shown.budgetIdentity, method, request)
            publish(repository.command(method, request, guard))
        }
    }

    /**
     * Engine commands each on the last one's result, saved as one change with one Undo: a loan
     * repair's answer that takes several typed writes (brief 06's loanRepairChoices).
     */
    fun runCommands(commands: List<Pair<String, JSONObject>>, onFailure: (() -> Unit)? = null, onSuccess: () -> Unit = {}) {
        if (!requireEditAccess()) { onFailure?.invoke(); return }
        if (commands.isEmpty()) return
        if (commands.size == 1) return runCommand(commands[0].first, commands[0].second, onFailure, onSuccess)
        val shown = state.value
        val frozen = commands.map { it.first to it.second.toString() }
        change(onSuccess, onFailure) {
            publish(repository.commands(BudgetEditGuard.budget(shown.budget, shown.budgetIdentity), frozen.map { it.first to JSONObject(it.second) }))
        }
    }

    /** `anyRevision`: the reply still counts after an edit to the same budget (it doesn't depend on its transactions). */
    fun query(method: String, params: JSONObject = JSONObject(), onError: (String) -> Unit = { notifyError(it) }, anyRevision: Boolean = false,
              background: Boolean = false, callback: (JSONObject) -> Unit): Job {
        val shown = state.value
        // Capture published data before scheduling; query work never occupies the write queue.
        // Parameters and published budgets are read-only after passing them to this method.
        return viewModelScope.launch(Dispatchers.Default) {
            suspend fun ask(at: BudgetUiState): Any? = (if (background) backgroundWorkers else queryWorkers).withPermit {
                ensureActive()
                repository.querySnapshot(method, params, if (anyRevision) null else at.budgetRevision)
            }
            try {
                var used = shown
                val value = try { ask(shown) } catch (moved: StaleBudget) {
                    // Sync committed and hasn't reported yet. Catch up now, as an edit does, with no permit held.
                    refresh()
                    queueDrained()
                    used = state.value
                    if (used.budgetIdentity != shown.budgetIdentity) throw moved
                    ask(used)
                }
                ensureActive()
                val objectValue = value as? JSONObject ?: JSONObject().put("items", value ?: JSONObject.NULL)
                withContext(Dispatchers.Main) {
                    if ((anyRevision || state.value.budget === used.budget) && state.value.budgetIdentity == shown.budgetIdentity) callback(objectValue)
                    else onError(Words[R.string.model_changed_preview])
                }
            } catch (cancel: CancellationException) {
                throw cancel
            } catch (error: Exception) {
                val message = error.message ?: Words[R.string.model_engine_failed]
                withContext(Dispatchers.Main) { onError(message) }
            }
        }
    }

    private suspend fun queueDrained() = suspendCancellableCoroutine<Unit> { done ->
        afterPending { if (done.isActive) done.resume(Unit) }
    }

    /**
     * An import rule saved through the engine (payee_rules.rs, brief 03b), which keeps the fields an
     * editor doesn't show and checks the category and subcategory together. With [applyKey], also
     * applied to the transactions already here that it matches, as one change (one Undo): the key
     * is the `payeeRulePreview` whose count the editor showed, and a budget that moved on since is
     * refused with STALE_PREVIEW.
     */
    fun saveRule(rule: JSONObject, applyKey: String? = null, onSuccess: () -> Unit = {}) {
        val action = JSONObject().put("type", "savePayeeRule").put("rule", JSONObject(rule.toString()))
        if (applyKey != null) action.put("apply", true).put("confirmedPreviewKey", applyKey)
        runCommand("workflow", JSONObject().put("action", action), onSuccess = onSuccess)
    }

    /** An engine read of the published budget, awaited off the main thread, for content prepared away from composition. */
    suspend fun read(method: String, params: JSONObject): JSONObject = withContext(Dispatchers.Default) {
        queryWorkers.withPermit { repository.querySnapshot(method, JSONObject(params.toString())) as? JSONObject ?: JSONObject() }
    }

    /**
     * A new transaction that repeats, as the desktop saves one: its schedule from the
     * transaction's date and, when that date has come, the transaction itself entered with the
     * schedule moved on past it, as one change.
     */
    fun saveRepeating(schedule: JSONObject, entered: JSONObject?, editorGuard: BudgetEditGuard? = null, onSuccess: () -> Unit = {}) {
        val id = schedule.optString("id")
        val today = LocalDate.now().toString()
        val commands = entered?.let { t ->
            val date = t.optString("date")
            listOf("saveTransaction" to JSONObject().put("transaction", JSONObject(t.toString())).put("through", today),
                "applySchedules" to JSONObject().put("through", date).put("selected", id).put("skip", true))
        }.orEmpty()
        saveSchedule(schedule, commands, editorGuard, onSuccess)
    }

    /**
     * A schedule as its editor saved it, through the engine's `saveSchedule` (schedule_edits.rs):
     * merged by id into the stored one, whose keys it doesn't name stay, or added. [then] runs on the
     * result in the same change (one Undo): entering it when it's due.
     */
    fun saveSchedule(schedule: JSONObject, then: List<Pair<String, JSONObject>> = emptyList(), editorGuard: BudgetEditGuard? = null, onSuccess: () -> Unit = {}) {
        val guard = editorGuard ?: recordGuard("schedules", schedule.optString("id"))
        val steps = listOf(workflowStep(JSONObject().put("type", "saveSchedule").put("schedule", JSONObject(schedule.toString())))) + then
        change(onSuccess) { publish(repository.commands(guard, steps)) }
    }

    fun setSchedulePaused(id: String, paused: Boolean) =
        runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "setSchedulePaused").put("id", id).put("paused", paused)))

    fun deleteSchedule(id: String) = runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "deleteSchedule").put("id", id)))

    /** New accounts as one change, which one Undo takes back: those set up from bank texts. */
    /**
     * Accounts made together, each through the engine's `accountCreate` (accounts.rs `create`, which
     * makes a card's payment category with it), as one change that one Undo takes back: the bank
     * texts' setup.
     */
    fun createAccounts(accounts: List<JSONObject>, bankLink: JSONObject? = null) {
        val shown = state.value
        val guard = BudgetEditGuard.recordSet(shown.budget, shown.budgetIdentity, "accounts", accounts.map { it.optString("id") })
        val steps = accounts.map { "accountCreate" to JSONObject(it.toString()) } +
            listOfNotNull(bankLink?.let { "workflow" to JSONObject().put("action", JSONObject(it.toString())) })
        change { publish(repository.commands(guard, steps)) }
    }

    /**
     * Brief 02: an account made or edited in the engine (accounts.rs `create` / `update`: a card's
     * payment category with it, found by id, and a cleared limit taken away) and, when `loan` is
     * given, its loan terms (`loanSavePlan`, which keeps a saved plan), as one change that one Undo
     * takes back. `loan` null with `removeLoan` takes them away (`loanRemoveTerms`, which lets the
     * targets that funded the loan go with them). Brief 01: [protect] turns the account's "ask
     * before reconciled entries change" on or off (F05) in the same change; an update with nothing
     * else to change then sends only that.
     */
    fun saveAccountChange(method: String, params: JSONObject, loan: JSONObject? = null, removeLoan: Boolean = false, protect: Boolean? = null, onSuccess: () -> Unit = {}) {
        val shown = state.value
        val request = JSONObject(params.toString())
        val id = request.optString("id")
        val guard = BudgetEditGuard.command(shown.budget, shown.budgetIdentity, method, request)
        val commands = buildList {
            if (method != "accountUpdate" || request.length() > 1) add(method to request)
            if (protect != null) add("workflow" to JSONObject().put("action", JSONObject().put("type", "setReconciledProtection").put("accountId", id).put("enabled", protect)))
            // After the account, which a new one's terms need to exist.
            if (loan != null) add("loanSavePlan" to JSONObject().put("accountId", id).put("terms", JSONObject(loan.toString())))
            else if (removeLoan) add("loanRemoveTerms" to JSONObject().put("accountId", id))
        }
        change(onSuccess) { publish(repository.commands(guard, commands)) }
    }

    /**
     * A category's name, group, note or whether it's hidden, through the engine's `saveCategory`
     * (workflows.rs), which trims and checks the name and group: only what's given changes. A new
     * one ([id] null) needs both and goes last in its group, as does one moved to another group.
     */
    fun saveCategory(id: String? = null, name: String? = null, group: String? = null, note: String? = null, hidden: Boolean? = null) =
        runCommand("workflow", JSONObject().put("action", saveCategoryAction(id ?: UUID.randomUUID().toString(), name, group, note, hidden)))

    /** Categories hidden together, as one change (one Undo): a group's, from its menu. */
    fun hideCategories(ids: List<String>) {
        val shown = state.value
        val guard = BudgetEditGuard.recordSet(shown.budget, shown.budgetIdentity, "categories", ids)
        val steps = ids.map { workflowStep(saveCategoryAction(it, hidden = true)) }
        change { publish(repository.commands(guard, steps)) }
    }

    fun assign(category: String, amount: Long) = runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "assignAmount").put("month", state.value.month).put("categoryId", category).put("amount", amount)))

    /** Save just the target, leaving other category fields on the engine's current record. */
    fun saveTargetRecord(record: JSONObject, treatment: String? = null, onSuccess: () -> Unit = {}) {
        val action = JSONObject().put("type", "setTarget").put("categoryId", record.getString("id"))
            .put("target", record.getLong("target")).put("goal", record.opt("goal") ?: JSONObject.NULL)
        if (treatment != null) action.put("treatment", treatment)
        runCommand("workflow", JSONObject().put("action", action), onSuccess = onSuccess)
    }

    /** A category's goal, or with null its whole target taken away: its changes from later months go with it (Request 59). */
    fun saveTarget(category: String, target: JSONObject?, onSuccess: () -> Unit = {}) {
        if (target != null) {
            saveTargetRecord(JSONObject().put("id", category).put("goal", target).put("target", target.getLong("goal_amount")), onSuccess = onSuccess)
            return
        }
        val action = JSONObject().put("type", "removeTarget").put("categoryId", category)
        runCommand("workflow", JSONObject().put("action", action), onSuccess = onSuccess)
    }

    /**
     * The target editor's save: the engine builds the goal from its [form] (targetForm,
     * target_changes/form.rs) over the version it edits. The category's own target goes as
     * `setTarget`, with the Forecast's [treatment] when given; a change from a later month (the form
     * names its month, Request 59) as `setTargetChange`, which adds it or replaces the one there and
     * keeps the list in order. [onSuccess] once it's saved; a refusal is in the engine's words.
     */
    fun saveTargetForm(category: String, form: JSONObject, treatment: String? = null, onSuccess: () -> Unit = {}) {
        val action = if (!form.isNull("from")) TargetChanges.setAction(category, form)
            else JSONObject().put("action", JSONObject().put("type", "setTarget").put("categoryId", category).put("form", form).put("treatment", treatment))
        runCommand("workflow", action, onSuccess = onSuccess)
    }

    /** Request 59: the change at [from] taken away, the base and the other changes kept (`removeTargetChange`). */
    fun removeTargetChange(category: String, from: String, onSuccess: () -> Unit = {}) =
        runCommand("workflow", TargetChanges.removeAction(category, from), onSuccess = onSuccess)

    fun saveTransaction(record: JSONObject, editorGuard: BudgetEditGuard? = null, onSuccess: () -> Unit = {}) {
        val patch = transactionToSave(record)
        val guard = editorGuard ?: recordGuard("transactions", patch.getString("id"))
        change(onSuccess) {
            publish(repository.saveTransaction(patch, guard))
        }
    }

    /** A transaction deleted, through the engine's `bulk` delete (as the register's bulk edit deletes). */
    fun deleteTransaction(id: String) = runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "bulk").put("ids", JSONArray().put(id)).put("operation", "delete")))

    /** An investment account that stops following its broker (the engine's `unlinkHoldings`): its holdings go, its transactions stay. */
    fun unlinkHoldings(accountId: String) = runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "unlinkHoldings").put("accountId", accountId)))

    override fun onCleared() { operations.close(); super.onCleared() }
}

/** A workflow action as one step of a change. */
internal fun workflowStep(action: JSONObject) = "workflow" to JSONObject().put("action", action)

/** The engine's `saveCategory` action: what's null is left as it is. */
internal fun saveCategoryAction(id: String, name: String? = null, group: String? = null, note: String? = null, hidden: Boolean? = null): JSONObject =
    JSONObject().put("type", "saveCategory").put("id", id).put("name", name).put("group", group).put("note", note).put("hidden", hidden)

/** A transaction as the engine's `saveTransaction` takes it: the editor's record, with what it may leave out filled in. */
internal fun transactionToSave(record: JSONObject): JSONObject {
    val patch = JSONObject(record.toString())
    if (patch.optString("id").isBlank()) patch.put("id", UUID.randomUUID().toString())
    if (!patch.has("memo")) patch.put("memo", "")
    if (!patch.has("status")) patch.put("status", "uncleared")
    if (!patch.has("transferAccountId")) patch.put("transferAccountId", JSONObject.NULL)
    if (!patch.has("transferStatus")) patch.put("transferStatus", JSONObject.NULL)
    if (!patch.has("splits")) patch.put("splits", JSONArray())
    return patch
}

/**
 * The transaction editor's save: the engine's `saveTransaction` on what's stored, entered through
 * today. The usual's widget saves through here too (UsualPurchases), with no screen open.
 */
internal suspend fun BudgetRepository.saveTransaction(patch: JSONObject, guard: BudgetEditGuard? = null): BudgetSnapshot =
    command("saveTransaction", (guard?.transactionInput(patch) ?: JSONObject().put("transaction", patch))
        .put("through", LocalDate.now().toString()), guard)
