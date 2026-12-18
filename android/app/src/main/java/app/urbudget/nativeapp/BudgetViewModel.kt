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
    val recoveryAvailable: Boolean = false,
    val redoAvailable: Boolean = false,
    val budgetIdentity: String? = null,
    val budgetRevision: String? = null,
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

class BudgetViewModel internal constructor(application: Application, private val repository: BudgetRepository) : AndroidViewModel(application) {
    constructor(application: Application) : this(application, BudgetRepository(SqliteBudgetStorage(application)))
    private val mutableState = MutableStateFlow(BudgetUiState())
    val state: StateFlow<BudgetUiState> = mutableState.asStateFlow()
    private val operations = Channel<Pair<Boolean, suspend () -> Unit>>(Channel.UNLIMITED)
    private val queryWorkers = Semaphore(2)
    /** Queries made for work done ahead (PageWarmer) wait for this, never for the pages' own two. */
    private val backgroundWorkers = Semaphore(1)
    private val refreshQueued = AtomicBoolean(false)
    var operationFailureEpoch = 0L; private set
    /** The engine's code on the last failure ([EngineCodes]), for a sheet that answers it itself; its message shows without it. */
    var operationFailureCode: String? = null; private set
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
            for ((showBusy, operation) in operations) {
                if (showBusy) mutableState.update { it.copy(busy = true) }
                try {
                    withContext(Dispatchers.IO) { operation() }
                } catch (cancel: CancellationException) {
                    throw cancel
                } catch (_: ReviewDeclined) {
                    // Later or Cancel at its review: nothing was saved. The change is kept for the
                    // message's Try again, and an editor that sent it keeps its draft, as for any
                    // change that wasn't saved.
                    operationFailureEpoch++; retryOperation = operation
                    mutableNotSaved.tryEmit(declined.decline(operation, declineMark()))
                } catch (error: Throwable) {
                    // publish clears the error and the retry, so it goes first.
                    when (error) {
                        is BudgetConflict -> publish(error.snapshot)
                        is SavedNotShown -> error.snapshot?.let { publish(it) }
                    }
                    // Saved is saved: nothing to retry, and no failure for an editor to keep its draft over.
                    // The code is read from the raw message; the error says only the sentence after it.
                    operationFailureCode = EngineCodes.of(error.message)
                    // A coded refusal wrote nothing and asks for a fresh look: Retry would only send it again.
                    if (error is SavedNotShown || operationFailureCode != null) retryOperation = null
                    if (error !is SavedNotShown) operationFailureEpoch++
                    if (error !is SavedNotShown && operationFailureCode == null) retryOperation = operation
                    mutableState.update { it.copy(error = error.message?.let(EngineCodes::readable) ?: Words[R.string.model_action_not_saved], recoveryAvailable = repository.hasRecovery()) }
                    if (error is SavedNotShown) refresh()
                } finally {
                    mutableState.update { it.copy(busy = false, loading = false) }
                }
            }
        }
        enqueue { publish(repository.load()) }
    }

    private fun enqueue(showBusy: Boolean = true, operation: suspend () -> Unit) {
        operations.trySend(showBusy to operation)
    }

    /**
     * Queues a change to the budget that Undo would take back, numbered in [edits] as it's sent.
     * [onSuccess] runs on the main thread once it's saved and shown, as that change's own callback;
     * [onFailure] once it isn't saved, for a page that showed it ahead to take that back.
     * Not a month change, a reload or a query: those leave what Undo takes back as it was.
     */
    private fun change(onSuccess: (() -> Unit)? = null, onFailure: (() -> Unit)? = null, operation: suspend () -> Unit) {
        val edit = edits.sending()
        enqueue {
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
        }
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

    /** Shows a review and waits for the answer. A budget the old sync keeps waits for the account's move before the newer format. */
    private suspend fun ask(review: JSONObject): ReviewAnswer {
        val shown = state.value
        val oldSync = withContext(Dispatchers.IO) {
            runCatching { EditReview.oldSync(NativeServices.call("cloud_status") as JSONObject, GuideMemory.budgetKey(shown.budgetIdentity)) }.getOrDefault(false)
        }
        val budget = shown.budget
        val pending = PendingReview(review, budget?.optString("name").orEmpty(), budget?.optString("currency")?.ifBlank { null } ?: "SAR",
            budget?.optString("dateFormat") == "mdy", oldSync, CompletableDeferred())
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

    private suspend fun publish(snapshot: BudgetSnapshot, replaced: Boolean = false) = withContext(Dispatchers.Main.immediate) {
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
                pages.forget(); warmer.forget()
                // A change declined at its review was for that content.
                declined.forget()
                // Another budget ends every reveal of hidden amounts.
                AmountPrivacy.remask()
                // Whatever a message's Undo spoke of isn't what Undo takes back in this content.
                edits.sending()
            }
            retryOperation = null
            // The home-screen widgets are written again once changes settle (widgets/WidgetRefresher.kt).
            app.urbudget.nativeapp.widgets.WidgetRefresher.budgetShown(getApplication(), snapshot.budget)
            mutableState.update { it.copy(budget = snapshot.budget, summary = snapshot.summary, reports = snapshot.reports,
                month = snapshot.month, undoAvailable = snapshot.undoAvailable, recoveryAvailable = snapshot.recoveryAvailable, redoAvailable = snapshot.redoAvailable, budgetIdentity = snapshot.identity, budgetRevision = snapshot.revision, error = null, loading = false) }
        }
    }

    /** Says [message] in the model's error. A refusal's engine code is the code-reading logic's, never the person's ([EngineCodes]). */
    fun notifyError(message: String) { mutableState.update { it.copy(error = EngineCodes.readable(message)) } }
    /** A service called outside this model (Account & sync's own calls) has replaced the budget's content whole: what's published next is new. */
    fun replacedElsewhere() { replacing.set(true); refresh() }
    /** A service called outside this model (an assistant's card applied or taken back) has changed the budget, as a change made here does. */
    fun editedElsewhere() { edits.sending(); refresh() }
    fun dismissError() { mutableState.update { it.copy(error = null, exportFailure = null) } }
    // What's tried again saves after whatever was sent since it failed: it becomes the change Undo takes back.
    fun retry() { retryOperation?.let { edits.sending(); enqueue(operation = it) } ?: refresh() }
    /** Sends the change declined at its review again, for its message's Try again: it's reviewed again. Nothing once it was tried or forgotten. */
    fun tryAgain(number: Long) { declined.take(number, declineMark())?.let { edits.sending(); enqueue(operation = it) } }
    /** What a declined change's Try again holds to: the budget and what's saved in it (review 5, as on the desktop and the iPhone). */
    private fun declineMark(): Any = state.value.let { it.budgetIdentity to it.budgetRevision }
    fun createBudget(name: String, currency: String, sample: Boolean = false, localOnly: Boolean = sample, template: String? = null, onSuccess: () -> Unit = {}) = enqueue {
        publish(repository.create(name, currency, sample, localOnly, template)); withContext(Dispatchers.Main) { onSuccess() }
    }
    /** Makes the practice budget and opens it, off sync (BudgetRepository.practice); [restart] starts the open one over. */
    fun practiceBudget(currency: String, restart: Boolean = false, onSuccess: () -> Unit = {}) {
        val shown = state.value
        val guard = if (restart) repository.replacementGuard(shown.budget, shown.budgetIdentity) else null
        enqueue { publish(repository.practice(currency, restart, guard), replaced = restart); withContext(Dispatchers.Main) { onSuccess() } }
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
            if (kept != null) service("open_budget", JSONObject().put("id", kept.optString("id")))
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
            service("open_budget", JSONObject().put("id", target.optString("id")))
        }
    }

    /** Turns the month back to this one before another budget opens, which opens on the month last shown. */
    private suspend fun thisMonth() {
        runCatching { withContext(Dispatchers.IO) { repository.selectMonth(YearMonth.now().toString()) } }
    }

    private fun libraryEntries(): List<JSONObject> {
        NativeServices.initialize(getApplication())
        val list = NativeServices.call("list_budgets") as JSONArray
        return (0 until list.length()).mapNotNull(list::optJSONObject)
    }

    fun importBudget(json: String) {
        val shown = state.value
        val guard = repository.replacementGuard(shown.budget, shown.budgetIdentity)
        enqueue { publish(repository.importBudget(json, guard), replaced = true) }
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
        if (syncInvalidatesActive(report, library, current.budgetIdentity, current.budgetRevision)) refresh()
    }
    fun refresh() {
        if (refreshQueued.compareAndSet(false, true)) enqueue(showBusy = false) {
            refreshQueued.set(false)
            publish(repository.load())
        }
    }
    // Each moves what Undo would take back next, as a change does.
    fun undo() = change { publish(repository.undo()) }
    fun redo() = change { publish(repository.redo()) }
    fun restorePreviousBudget() {
        val shown = state.value
        val guard = repository.replacementGuard(shown.budget, shown.budgetIdentity)
        enqueue { publish(repository.restoreRecovery(guard), replaced = true) }
    }
    fun editBudget(transform: (JSONObject) -> Unit) {
        val shown = state.value
        val guard = BudgetEditGuard.whole(shown.budget, shown.budgetIdentity)
        change { publish(repository.edit(guard, transform)) }
    }

    private fun recordGuard(collection: String, id: String): BudgetEditGuard {
        val shown = state.value
        return BudgetEditGuard.record(shown.budget, shown.budgetIdentity, collection, id)
    }

    fun service(method: String, params: JSONObject = JSONObject(), onError: (String) -> Unit = { notifyError(it) }, callback: (Any?) -> Unit = {}): Job {
        val shown = state.value
        val guard = if (method in setOf("simplefin_import", "simplefin_holdings", "ibkr_apply", "ibkr_import", "sync_ynab", "accept_ynab_import", "resolve_ynab", "assistant_apply") && shown.budget != null) BudgetEditGuard.whole(shown.budget, shown.budgetIdentity) else null
        val independent = NativeServicePolicy.independent(method)
        // One that commits to the budget is a change Undo takes back, as an edit is.
        val edit = if (guard != null) edits.sending() else null
        suspend fun perform(active: () -> Boolean, canInvoke: () -> Boolean = active) {
            var invoked = false
            var syncReport: JSONObject? = null
            try {
                guard?.let { repository.verify(it) }
                NativeServices.initialize(getApplication())
                // Requests become read-only when submitted. Large bank choices/file payloads
                // are encoded on this worker, never while handling a tap on the main thread.
                val request = JSONObject(params.toString())
                if ((guard != null || NativeServicePolicy.review(method)) && !request.has("expectedToken")) shown.budgetRevision?.let { request.put("expectedToken", it) }
                if (!canInvoke()) return
                invoked = true
                var result = if (NativeServicePolicy.coalesce(method)) {
                    val scope = if (NativeServicePolicy.budgetRead(method)) "${shown.budgetIdentity}:${shown.budgetRevision}" else ""
                    NativeServices.read(method, request, scope)
                } else NativeServices.call(method, request)
                // An import that needs the person's approval (F05) saves nothing and comes back as its
                // review: shown, and sent again with its key once approved; declined, nothing is saved.
                if (method in EditReview.reviewedImports) result = EditReview.untilApproved(result, request, askReview) { NativeServices.call(method, it) }
                if (method in setOf("sync_now", "sync_resolve")) syncReport = result as? JSONObject
                if (NativeServicePolicy.replaces(method)) replacing.set(true)
                if (!independent) publish(repository.load())
                withContext(Dispatchers.Main) {
                    if (active()) {
                        if (NativeServicePolicy.budgetRead(method) && (state.value.budget !== shown.budget || state.value.budgetIdentity != shown.budgetIdentity || state.value.budgetRevision != shown.budgetRevision)) {
                            onError(Words[if (NativeServicePolicy.review(method)) R.string.model_changed_while_downloading else R.string.model_changed_refresh])
                        } else if (edit != null) edits.report(edit) { callback(result) }
                        else callback(result)
                    }
                }
            } catch (cancel: CancellationException) {
                throw cancel
            } catch (error: Exception) {
                edit?.let(edits::failed)
                withContext(Dispatchers.Main) { if (active()) onError(error.message ?: Words[R.string.model_service_failed]) }
                if (!independent) throw error
            } finally {
                // A JNI commit can finish after its screen's coroutine was cancelled. Always
                // refresh the published revision, while suppressing that screen's callback.
                if (independent && invoked && NativeServicePolicy.budgetResult(method)) {
                    val report = syncReport
                    if (report != null) refreshAfterSync(report) else refresh()
                }
            }
        }
        if (independent) return viewModelScope.launch(Dispatchers.IO) { perform(active = { isActive }) }
        val completion = Job(viewModelScope.coroutineContext[Job])
        var attempted = false
        enqueue {
            val retry = attempted
            try {
                if (retry || completion.isActive) {
                    attempted = true
                    // The global Retry action can replay a failed command after its original
                    // subscriber finished. Keep its guard, but never revive its UI callbacks.
                    perform(active = { completion.isActive }, canInvoke = { retry || completion.isActive })
                }
            }
            finally { completion.complete() }
        }
        return completion
    }

    fun runCommand(method: String, params: JSONObject = JSONObject(), onFailure: (() -> Unit)? = null, onSuccess: () -> Unit = {}) {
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
        if (commands.isEmpty()) return
        if (commands.size == 1) return runCommand(commands[0].first, commands[0].second, onFailure, onSuccess)
        val shown = state.value
        val frozen = commands.map { it.first to it.second.toString() }
        change(onSuccess, onFailure) {
            val guard = BudgetEditGuard.whole(shown.budget, shown.budgetIdentity)
            publish(repository.editThenCommands(guard, {}, frozen.map { it.first to JSONObject(it.second) }))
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
                repository.querySnapshot(method, params, at.budget, if (anyRevision) null else at.budgetRevision)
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

    /** A credit account's limit in cents, or none: an upsert can't take a key away, so this edits the account itself. */
    fun setCreditLimit(id: String, limit: Long?) {
        val guard = recordGuard("accounts", id)
        change { publish(repository.edit(guard) { budget ->
            val rows = budget.records("accounts").map { JSONObject(it.toString()) }
            rows.firstOrNull { it.optString("id") == id }?.let { if (limit != null && limit > 0) it.put("creditLimit", limit) else it.remove("creditLimit") }
            budget.put("accounts", JSONArray(rows))
        }) }
    }

    /** An account's edited record saved with its credit limit taken away, as one change: an upsert can't take a key away. */
    fun saveAccountWithoutLimit(account: JSONObject) {
        val frozen = account.toString()
        val id = account.optString("id")
        val guard = recordGuard("accounts", id)
        change { publish(repository.edit(guard) { budget ->
            budget.upsertRecord("accounts", JSONObject(frozen))
            withoutCreditLimit(budget, id)
        }) }
    }

    /** Takes an account's credit limit away in the budget being edited, in a copy of its record: the one there may be the published one. */
    private fun withoutCreditLimit(budget: JSONObject, id: String) {
        budget.put("accounts", JSONArray(budget.records("accounts").map { if (it.optString("id") == id) JSONObject(it.toString()).apply { remove("creditLimit") } else it }))
    }

    fun upsert(collection: String, record: JSONObject) {
        val frozen = record.toString()
        val guard = recordGuard(collection, record.optString(if (collection == "loans") "accountId" else "id"))
        change { publish(repository.edit(guard) { it.upsertRecord(collection, JSONObject(frozen)) }) }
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
    suspend fun read(method: String, params: JSONObject): JSONObject {
        val shown = state.value
        return withContext(Dispatchers.Default) {
            queryWorkers.withPermit { repository.querySnapshot(method, JSONObject(params.toString()), shown.budget) as? JSONObject ?: JSONObject() }
        }
    }

    /**
     * A new transaction that repeats, as the desktop saves one: its schedule from the
     * transaction's date and, when that date has come, the transaction itself entered with the
     * schedule moved on past it, as one change.
     */
    fun saveRepeating(schedule: JSONObject, entered: JSONObject?, editorGuard: BudgetEditGuard? = null, onSuccess: () -> Unit = {}) {
        val frozen = schedule.toString()
        val id = schedule.optString("id")
        val guard = editorGuard ?: recordGuard("schedules", id)
        val today = LocalDate.now().toString()
        val commands = entered?.let { t ->
            val date = t.optString("date")
            listOf("saveTransaction" to JSONObject().put("transaction", JSONObject(t.toString())).put("through", today),
                "applySchedules" to JSONObject().put("through", date).put("selected", id).put("skip", true))
        }.orEmpty()
        change(onSuccess) { publish(repository.editThenCommands(guard, { it.upsertRecord("schedules", JSONObject(frozen)) }, commands)) }
    }

    fun upsertMany(collection: String, records: List<JSONObject>) {
        val frozen = records.map(JSONObject::toString)
        val shown = state.value
        val guard = BudgetEditGuard.recordSet(shown.budget, shown.budgetIdentity, collection, records.map { it.optString(if (collection == "loans") "accountId" else "id") })
        change { publish(repository.edit(guard) { budget -> frozen.forEach { budget.upsertRecord(collection, JSONObject(it)) } }) }
    }

    fun remove(collection: String, id: String) {
        val guard = recordGuard(collection, id)
        change { publish(repository.edit(guard) { budget -> budget.removeRecord(collection, id) }) }
    }

    fun saveAccount(id: String? = null, name: String, kind: String, openingBalance: Long = 0, accountType: String? = null) {
        val recordId = id ?: UUID.randomUUID().toString()
        val guard = recordGuard("accounts", recordId)
        change { publish(repository.edit(guard) { budget ->
            val existing = budget.records("accounts").firstOrNull { it.optString("id") == recordId }
            val record = JSONObject().put("id", recordId).put("name", name.trim()).put("kind", kind)
                .put("openingBalance", openingBalance).put("archived", existing?.optBoolean("archived") ?: false)
            if (accountType != null) record.put("accountType", accountType)
            budget.upsertRecord("accounts", record)
            paymentCategory(budget, record)
        }) }
    }

    /**
     * An account and its loan details as one change, which one Undo takes back; a null `loan` removes them.
     * `clearCreditLimit` takes the account's credit limit away in the same change.
     */
    fun saveAccountLoan(account: JSONObject, loan: JSONObject?, clearCreditLimit: Boolean = false) {
        val frozen = account.toString()
        val terms = loan?.toString()
        val id = account.optString("id")
        val shown = state.value
        val guard = BudgetEditGuard.rows(shown.budget, shown.budgetIdentity, "accounts" to id, "loans" to id)
        change { publish(repository.edit(guard) { budget ->
            budget.upsertRecord("accounts", JSONObject(frozen))
            if (clearCreditLimit) withoutCreditLimit(budget, id)
            if (terms != null) budget.upsertRecord("loans", JSONObject(terms))
            else if (budget.records("loans").any { it.optString("accountId") == id })
                budget.put("loans", JSONArray(budget.records("loans").filter { it.optString("accountId") != id }))
        }) }
    }

    /**
     * Records a loan payment (loans.rs's record). `saveCategory`: the category chosen for it becomes
     * the loan's payment category, in the same change, as the desktop does when the loan had none.
     */
    /**
     * A loan payment through loan_writes.rs's loanRecordPayment (brief 06): gross, principal and
     * costs together, with brief 01's review. [relink] is the category to make the loan's payment
     * category, in the same change, when a loan without a plan had none; a plan's never moves.
     */
    fun recordLoanPayment(params: JSONObject, relink: String?, onSuccess: () -> Unit = {}) {
        if (relink == null) return runCommand("loanRecordPayment", params, onSuccess = onSuccess)
        val shown = state.value
        val request = JSONObject(params.toString())
        val accountId = request.optString("loanAccountId")
        val guard = BudgetEditGuard.command(shown.budget, shown.budgetIdentity, "loanRecordPayment", request)
        change(onSuccess) {
            publish(repository.editThenCommands(guard, { budget ->
                if (budget.records("loans").any { it.optString("accountId") == accountId })
                    budget.upsertRecord("loans", JSONObject().put("accountId", accountId).put("categoryId", relink))
            }, listOf("loanRecordPayment" to request)))
        }
    }

    /** New accounts as one change, which one Undo takes back: those set up from bank texts. */
    fun saveAccounts(records: List<JSONObject>) {
        val frozen = records.map(JSONObject::toString)
        val shown = state.value
        val guard = BudgetEditGuard.recordSet(shown.budget, shown.budgetIdentity, "accounts", records.map { it.optString("id") })
        change { publish(repository.edit(guard) { budget ->
            frozen.map(::JSONObject).forEach { record -> budget.upsertRecord("accounts", record.put("archived", false)); paymentCategory(budget, record) }
        }) }
    }

    /**
     * Brief 02: an account made or edited in the engine (accounts.rs `create` / `update`: a card's
     * payment category with it, found by id, and a cleared limit taken away) and, when `loan` is
     * given, its loan details, as one change that one Undo takes back. `loan` null with
     * `removeLoan` takes them away. Brief 01: [protect] turns the account's "ask before reconciled
     * entries change" on or off (F05) in the same change; an update with nothing else to change
     * then sends only that.
     */
    fun saveAccountChange(method: String, params: JSONObject, loan: JSONObject? = null, removeLoan: Boolean = false, protect: Boolean? = null, onSuccess: () -> Unit = {}) {
        val shown = state.value
        val request = JSONObject(params.toString())
        val terms = loan?.toString()
        val id = request.optString("id")
        val guard = BudgetEditGuard.command(shown.budget, shown.budgetIdentity, method, request)
        val commands = buildList {
            if (method != "accountUpdate" || request.length() > 1) add(method to request)
            if (protect != null) add("workflow" to JSONObject().put("action", JSONObject().put("type", "setReconciledProtection").put("accountId", id).put("enabled", protect)))
        }
        change(onSuccess) {
            publish(repository.editThenCommands(guard, { budget ->
                if (terms != null) budget.upsertRecord("loans", JSONObject(terms))
                else if (removeLoan && budget.records("loans").any { it.optString("accountId") == id })
                    budget.put("loans", JSONArray(budget.records("loans").filter { it.optString("accountId") != id }))
            }, commands))
        }
    }

    /** A credit card's payment category, made with the card unless it has one. */
    private fun paymentCategory(budget: JSONObject, account: JSONObject) {
        val id = account.optString("id")
        if (account.optString("kind") != "credit" || budget.records("categories").any { it.optString("paymentAccountId") == id }) return
        budget.upsertRecord("categories", JSONObject().put("id", UUID.randomUUID().toString()).put("name", account.optString("name").trim())
            .put("group", "Credit Card Payments").put("target", 0).put("paymentAccountId", id))
    }

    fun saveCategory(id: String? = null, name: String, group: String) = upsert("categories", JSONObject()
        .put("id", id ?: UUID.randomUUID().toString()).put("name", name.trim()).put("group", group.trim())
        .also { if (id == null) it.put("target", 0) })

    fun assign(category: String, amount: Long) = runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "assignAmount").put("month", state.value.month).put("categoryId", category).put("amount", amount)))

    /**
     * A category's target saved with how the Forecast counts it, as one change: one Undo takes both back (F11).
     * [whole]: the record replaces the stored one rather than merging into it (replaceCategory).
     */
    fun saveTargetWithTreatment(record: JSONObject, treatment: String, whole: Boolean = false) {
        val frozen = record.toString()
        val id = record.optString("id")
        val guard = recordGuard("categories", id)
        val action = JSONObject().put("action", JSONObject().put("type", "setForecastTreatment").put("categoryId", id).put("treatment", treatment))
        change { publish(repository.editThenCommands(guard, { if (whole) it.putWholeCategory(JSONObject(frozen)) else it.upsertRecord("categories", JSONObject(frozen)) }, listOf("workflow" to action))) }
    }

    /**
     * A category's record put in place whole, not merged as `upsert` does, so a key it no longer has
     * goes: a new target's leftover changes from one an older UrBudget removed (Request 59).
     */
    fun replaceCategory(record: JSONObject) {
        val frozen = record.toString()
        val guard = recordGuard("categories", record.optString("id"))
        change { publish(repository.edit(guard) { it.putWholeCategory(JSONObject(frozen)) }) }
    }

    private fun JSONObject.putWholeCategory(record: JSONObject) {
        val id = record.optString("id")
        require(records("categories").any { it.optString("id") == id }) { Words[R.string.model_category_not_found] }
        put("categories", JSONArray(records("categories").map { if (it.optString("id") == id) record else it }))
    }

    /** A category's goal, or with null its whole target taken away: its changes from later months go with it (Request 59). */
    fun saveTarget(category: String, target: JSONObject?) {
        val guard = recordGuard("categories", category)
        val frozen = target?.toString()
        change { publish(repository.edit(guard) { budget ->
            val record = budget.records("categories").firstOrNull { it.optString("id") == category } ?: error(Words[R.string.model_category_not_found])
            // A copy, and not `upsertRecord`: that merges, and so can't remove `goal`.
            val next = JSONObject(record.toString())
            if (frozen == null) TargetChanges.withoutTarget(next)
            else { val goal = JSONObject(frozen); next.put("goal", goal); goal.opt("goal_amount")?.let { next.put("target", it) } }
            budget.put("categories", JSONArray(budget.records("categories").map { if (it === record) next else it }))
        }) }
    }

    /**
     * Request 59: a target change from a later month, added at [from] or replacing the one there
     * (the engine's `setTargetChange`, which sets the goal's start month and keeps the list in order).
     * [onSuccess] once it's saved; a refusal shows as any failed change does.
     */
    fun saveTargetChange(category: String, from: String, target: Long, goal: JSONObject?, onSuccess: () -> Unit = {}) =
        runCommand("workflow", TargetChanges.setAction(category, from, target, goal), onSuccess = onSuccess)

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

    fun deleteTransaction(id: String) = remove("transactions", id)

    override fun onCleared() { operations.close(); super.onCleared() }
}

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
    command("saveTransaction", JSONObject().put("transaction", patch).put("through", LocalDate.now().toString()), guard)
