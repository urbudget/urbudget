package app.urbudget.nativeapp.ui

import android.app.Application
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.GuideMemory
import app.urbudget.nativeapp.NativePreferences
import app.urbudget.nativeapp.PhrasePart
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.ReminderTime
import app.urbudget.nativeapp.SETUP_STEPS
import app.urbudget.nativeapp.SetupAccount
import app.urbudget.nativeapp.SetupAmount
import app.urbudget.nativeapp.SetupCategory
import app.urbudget.nativeapp.SetupDraft
import app.urbudget.nativeapp.SetupFormat
import app.urbudget.nativeapp.SetupMark
import app.urbudget.nativeapp.SetupNotes
import app.urbudget.nativeapp.SetupPage
import app.urbudget.nativeapp.SetupPlan
import app.urbudget.nativeapp.SetupRoute
import app.urbudget.nativeapp.SetupTemplate
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.records
import app.urbudget.nativeapp.setupTemplates
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.time.YearMonth

/** The sample left for a budget of one's own: its library id, and whether to delete it once that budget opens. */
internal class LeavingSample(val id: String, val delete: Boolean)

/** The setup walkthrough and what this phone keeps for it; null where there's none to open (a component's own test). */
internal val LocalSetup = staticCompositionLocalOf<SetupSession?> { null }

/**
 * The walkthrough open over the app, asked for by the first screen or by Budget's setup card, with the
 * draft and each budget's mark as this phone keeps them. It stands above both: making the budget takes
 * the first screen away under it, and the budget's content is made again as it opens. A view model, so
 * an activity made again finds the walkthrough where it was.
 */
internal class SetupSession(application: Application) : AndroidViewModel(application) {
    private val store = NativePreferences(application)
    var flow by mutableStateOf<SetupFlow?>(null)
        private set
    /** The first screen's draft, if a walkthrough was started there and not finished. */
    var draft by mutableStateOf(SetupDraft.parse(store.setupDraft))
        private set
    /** What the app says once the walkthrough has closed. */
    var said by mutableStateOf<String?>(null)
    private val marks = HashMap<String, MutableState<SetupMark?>>()

    fun keep(next: SetupDraft) { draft = next; store.setupDraft = next.text() }
    fun dropDraft() { draft = null; store.setupDraft = null }

    private fun kept(budget: String) = marks.getOrPut(budget) { mutableStateOf(SetupMark.parse(store.setupMark(budget))) }
    /** A budget's mark, by its key (GuideMemory.budgetKey), or null for one this phone hasn't given one. */
    fun mark(budget: String): SetupMark? = kept(budget).value
    fun setMark(budget: String, mark: SetupMark) {
        if (kept(budget).value == mark) return
        kept(budget).value = mark
        store.setSetupMark(budget, mark.text())
    }
    /** Changes a budget's mark, making one (with the card showing) if it has none. */
    fun update(budget: String, change: (SetupMark) -> SetupMark) = setMark(budget, change(mark(budget) ?: SetupMark()))

    /** Opens the walkthrough: on [step] of the open budget, or on the draft of a budget that isn't made yet. */
    fun open(vm: BudgetViewModel, step: Int? = null, leaving: LeavingSample? = null) {
        flow = SetupFlow(vm, this, store, viewModelScope, step, leaving).also { it.start() }
    }
    fun close() { flow = null }
}

/**
 * A walkthrough in progress. Before the budget exists the answers are a draft kept on the phone, and the
 * engine builds the budget from them when they're skipped or assigned (setup.rs). On a budget that
 * exists each step is saved as one change to it (setup/open.rs `edits`).
 */
@Stable
internal class SetupFlow(private val vm: BudgetViewModel, private val session: SetupSession, store: NativePreferences, private val scope: CoroutineScope,
                         start: Int?, private var leaving: LeavingSample?) {
    /** The budget isn't made yet. */
    var drafting by mutableStateOf(start == null)
        private set
    /** What's typed. On an open budget it holds only the step's own answers, until they're saved. */
    var answers by mutableStateOf(opening(start))
        private set
    var step by mutableStateOf(start?.coerceIn(1, SETUP_STEPS) ?: answers.step)
        private set
    /** The way the last step change went, for the pages to follow. */
    var forward by mutableStateOf(true)
        private set
    /** An open budget's unused categories to leave out. */
    var removed by mutableStateOf<Set<String>>(emptySet())
        private set
    /** The leftover goes to the spare category too. */
    var toSpare by mutableStateOf(false)
    /** The last step's choice, and its weekly reminder: on unless it was turned off on this phone before. */
    var keep by mutableStateOf(if (start == null) SetupRoute.Type else session.mark(key)?.keep ?: SetupRoute.Type)
    var reminder by mutableStateOf(!store.guideReminderDeclined)
    var reminderAt: ReminderTime by mutableStateOf(store.guideReminderTime)
    var page by mutableStateOf<SetupPage?>(null)
        private set
    var plan by mutableStateOf<SetupPlan?>(null)
        private set
    private var templates by mutableStateOf<List<SetupTemplate>?>(null)
    var busy by mutableStateOf(false)
        private set
    var error by mutableStateOf<String?>(null)
        private set
    /** The draft as a budget, with its plan (`setupDraft`). */
    private var built: JSONObject? = null
    /** The open budget the walkthrough is on: another one opened under it ends it. */
    private var on: String? = if (start == null) null else vm.state.value.budgetIdentity

    /** The open budget's key for what this phone keeps about it. */
    private val key get() = GuideMemory.budgetKey(vm.state.value.budgetIdentity)

    private fun opening(start: Int?): SetupDraft {
        if (start == null) return session.draft ?: SetupDraft.new(Words[R.string.welcome_default_name])
        val budget = vm.state.value.budget ?: JSONObject()
        return SetupDraft(name = "", format = SetupFormat.of(budget), accounts = if (budget.rows("accounts").isEmpty()) listOf(SetupAccount()) else emptyList())
    }

    val format get() = answers.format
    /** Money typed in a draft shows; an open budget's is hidden while amounts are (AmountPrivacy). */
    fun money(cents: Long): String = if (drafting) format.exact(cents) else money(cents, format.currency)

    /** Changes the answers, kept as they're typed until the budget is made. */
    fun edit(change: (SetupDraft) -> SetupDraft) {
        answers = change(answers)
        error = null
        if (drafting) session.keep(answers)
    }
    fun account(key: String, change: (SetupAccount) -> SetupAccount) = edit { all -> all.copy(accounts = all.accounts.map { if (it.key == key) change(it) else it }) }
    fun amount(id: String, change: (SetupAmount) -> SetupAmount) = edit { it.copy(amounts = it.amounts + (id to change(it.amounts[id] ?: SetupAmount()))) }
    fun leaveOut(id: String) { removed = if (id in removed) removed - id else removed + id; error = null }

    // ---------- What the steps show ----------

    /** The budget's own categories, when it has some; else a template is offered. */
    val existing: List<SetupPage.Group>? get() = page?.groups?.ifEmpty { null }
    val offered: List<SetupTemplate> get() = templates.orEmpty()
    val template: SetupTemplate? get() = offered.firstOrNull { it.id == answers.template } ?: offered.firstOrNull()
    /** The categories the third step asks about. */
    val costed: List<SetupCategory> get() = if (drafting) answers.categories(template, Words[R.string.report_other]) else page?.costed.orEmpty()

    val cash: Long get() = SetupNotes.cash(page, answers.accounts, format)
    val cost: Long get() = costed.sumOf { answers.amounts[it.id]?.monthly(format) ?: 0L }
    private val cards get() = SetupNotes.cards(page, answers.accounts, format)

    /** The running total over the step's button. */
    val note: List<PhrasePart>? get() = when (step) {
        1 -> SetupNotes.accounts(cash, cards, ::money)
        3 -> SetupNotes.cost(cost, cash, cards, ::money)
        else -> null
    }
    val noteWarns: Boolean get() = step == 3 && cost > cash

    /** The step's own reads are in. */
    val ready: Boolean get() = (drafting || page != null) && when (step) {
        2 -> existing != null || templates != null
        3 -> !drafting || templates != null
        4 -> plan != null
        else -> true
    }

    // ---------- Moving between the steps ----------

    /**
     * The templates, and an open budget as it stands. Opened on a budget, its card shows from now on, so
     * leaving at any step keeps the way back in.
     */
    fun start() {
        if (!drafting) session.update(key) { it.copy(card = true) }
        scope.launch {
            templates = withContext(Dispatchers.Default) { setupTemplates(budgetTemplates()) }
            read()
        }
    }

    /** The open budget again, as a change made here or brought in by sync leaves it. Another budget opened under it ends the walkthrough. */
    suspend fun read() {
        if (drafting || busy) return
        if (vm.state.value.budgetIdentity != on) return session.close()
        load()
    }
    private suspend fun load() {
        page = SetupPage.parse(vm.await("setupPage", JSONObject()).getOrNull() ?: return)
        if (step == 3) fillAmounts()
    }

    private fun go(next: Int) {
        error = null
        forward = next > step
        if (drafting) edit { it.copy(step = next.coerceAtMost(4)) }
        if (next == 3 && !drafting) fillAmounts()
        if (next == 4) { plan = null; built = null }
        step = next
    }

    /**
     * Back is left out where there's nothing behind: an open budget's first step, and the last one, where
     * the budget is made and funded. Back from a draft's first step leaves it, kept.
     */
    val canGoBack: Boolean get() = step < SETUP_STEPS && (drafting || step > 1)
    /** The phone's own Back: the step's, or out of the walkthrough where it has none. */
    fun back() { if (!busy) { if (canGoBack && step > 1) go(step - 1) else session.close() } }

    /** The third step opens on what the budget says a month costs already. */
    private fun fillAmounts() {
        val asked = page ?: return
        val saved = asked.categories.filter { it.plain && it.target > 0 && it.id !in answers.amounts }.associate { it.id to SetupAmount(format.editable(it.target)) }
        answers = answers.copy(amounts = answers.amounts + saved,
            income = answers.income.ifEmpty { if (asked.expectedIncome > 0) format.editable(asked.expectedIncome) else "" })
    }

    /** What giving the money its jobs would do: of the draft as a budget, or of the open one. */
    suspend fun loadPlan() {
        if (step != 4 || busy) return
        val month = YearMonth.now().toString()
        val draft = drafting
        val reply = if (draft) vm.await("setupDraft", JSONObject().put("answers", answers.answers(4)).put("month", month), anyRevision = true)
            else vm.await("setupPlan", JSONObject().put("month", month))
        if (step != 4 || drafting != draft) return
        reply.onSuccess {
            if (draft) built = it.optJSONObject("budget")
            plan = SetupPlan.parse(if (draft) it.optJSONObject("plan") ?: JSONObject() else it)
        }.onFailure { error = it.message }
    }

    // ---------- The step's button ----------

    fun next() {
        if (busy || !ready) return
        when (step) {
            1 -> {
                SetupNotes.accountsProblem(answers.accounts, page?.accounts?.size ?: 0, format)?.let { error = it; return }
                save(JSONObject().put("step", "accounts").put("accounts", JSONArray(answers.accounts.filter { it.named }.map { it.answer(format) }))) { it.copy(accounts = emptyList()) }
            }
            2 -> {
                val own = existing.orEmpty().flatMap { it.categories }
                val leaving = own.filter { it.unused && it.id in removed }.map { it.id }
                val adding = if (existing == null) answers.categories(template, "") else answers.own("")
                if (own.size - leaving.size + adding.size <= 0) { error = Words[R.string.keep_or_add_at_least_one_category_to_go_on]; return }
                val answered = JSONObject().put("step", "categories").put("added", JSONArray(answers.added)).put("removed", JSONArray(leaving))
                if (existing == null) answered.put("template", template?.id ?: answers.template).put("leftOut", JSONArray(answers.leftOut.sorted()))
                save(answered) { removed = emptySet(); it.copy(leftOut = emptySet(), added = emptyList()) }
            }
            3 -> {
                val amounts = costed.associate { it.id to (answers.amounts[it.id] ?: SetupAmount()) }
                SetupNotes.amountsProblem(amounts.values.map { it.text } + answers.income, format)?.let { error = it; return }
                save(JSONObject().put("step", "amounts").put("amounts", JSONArray(SetupDraft.amountAnswers(amounts, format))).put("expectedIncome", format.size(answers.income))) {
                    it.copy(amounts = emptyMap(), income = "")
                }
            }
            4 -> assign()
        }
    }

    /** Goes on to the next step: straight away in a draft, and on an open budget once the step's answers are in it, as one change Undo takes back. */
    private fun save(answered: JSONObject, clear: (SetupDraft) -> SetupDraft) {
        val next = step + 1
        if (drafting) return go(next)
        run {
            commit(answered)
            answers = clear(answers)
            load()
            go(next)
        }
    }

    private suspend fun commit(answered: JSONObject) {
        val edits = vm.await("setupEdits", JSONObject().put("answers", answered)).getOrThrow().records("items").map { it.getString("method") to it.getJSONObject("params") }
        if (edits.isNotEmpty()) saved { vm.runCommands(edits, onSuccess = it) }
    }

    /** A change sent and waited for ([awaitChange]): why it wasn't saved is thrown, for the step to say. */
    private suspend fun saved(send: (onSaved: () -> Unit) -> Unit) {
        val answer = CompletableDeferred<String?>()
        vm.awaitChange(send, { answer.complete(it) }, { session.flow === this }) { answer.complete(null) }
        answer.await()?.let { throw IllegalStateException(it) }
    }

    private fun run(work: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = null
        scope.launch {
            try { work() } catch (cancel: CancellationException) { throw cancel } catch (failure: Exception) { error = failure.message ?: Words[R.string.model_action_not_saved] } finally { busy = false }
        }
    }

    /** Skip setup makes the budget from what's been answered up to this step. On an open one it only leaves. */
    fun skip() {
        if (!drafting) { if (!busy) session.close(); return }
        run {
            val budget = built.takeIf { step == 4 } ?: vm.await("setupBudget", JSONObject().put("answers", answers.answers(step)), anyRevision = true).getOrThrow()
            make(budget)
            session.close()
        }
    }

    /** Keeps the draft's budget and opens it. From here on the walkthrough works on that budget, so trying again never makes a second one. */
    private suspend fun make(budget: JSONObject) {
        saved { vm.createFrom(budget, it) }
        drafting = false
        on = vm.state.value.budgetIdentity
        session.dropDraft()
        session.update(key) { it.copy(card = true) }
        answers = SetupDraft(name = "", format = format, accounts = emptyList())
        load()
        leaving?.takeIf { it.delete }?.let { vm.service("library_trash", JSONObject().put("id", it.id)) }
        leaving = null
    }

    private fun assign() {
        val toSpare = toSpare && plan?.spare != null
        run {
            if (drafting) make(built ?: return@run)
            // The budget is made and open by now: a failure here can be tried again on it.
            commit(JSONObject().put("step", "assign").put("month", YearMonth.now().toString()).put("toSpare", toSpare))
            session.update(key) { it.copy(assigned = true) }
            go(5)
        }
    }

    /** Leaves with the way chosen kept: Budget says once that it's ready, with the first thing to do for it. */
    fun finish() {
        session.update(key) { it.copy(keep = keep, ready = true) }
        session.close()
    }
}
