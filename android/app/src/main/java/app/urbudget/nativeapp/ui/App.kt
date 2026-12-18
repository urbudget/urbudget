package app.urbudget.nativeapp.ui

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.*
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.*
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.AccountTypes
import app.urbudget.nativeapp.AssistantController
import app.urbudget.nativeapp.AssistantPlace
import app.urbudget.nativeapp.AssistantShow
import app.urbudget.nativeapp.assistantMorePage
import app.urbudget.nativeapp.AssistantStart
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.CardDone
import app.urbudget.nativeapp.NativePreferences
import app.urbudget.nativeapp.NativeServices
import app.urbudget.nativeapp.ReviewAnswer
import app.urbudget.nativeapp.PageRequests
import app.urbudget.nativeapp.ProposalCards
import app.urbudget.nativeapp.BudgetUiState
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.SavedViews
import app.urbudget.nativeapp.search.RegisterHandoff
import app.urbudget.nativeapp.search.RegisterReadsHolder
import app.urbudget.nativeapp.search.SearchBackends
import app.urbudget.nativeapp.search.SearchRoute
import app.urbudget.nativeapp.search.SearchRoutes
import app.urbudget.nativeapp.search.SearchScope
import app.urbudget.nativeapp.TourStops
import app.urbudget.nativeapp.PageHelp
import app.urbudget.nativeapp.WeeklyReminder
import app.urbudget.nativeapp.isPracticeBudget
import app.urbudget.nativeapp.Words
import androidx.compose.ui.res.stringResource
import app.urbudget.nativeapp.fixImportText
import app.urbudget.nativeapp.widgets.AppLink
import app.urbudget.nativeapp.widgets.KeypadWidget
import app.urbudget.nativeapp.widgets.ShoppingRun
import app.urbudget.nativeapp.widgets.WidgetLinkKey
import app.urbudget.nativeapp.fixOutcome
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.time.LocalDate
import java.util.Currency
import java.util.Locale

@Composable
fun UrBudgetApp(vm: BudgetViewModel = viewModel()) {
    val state by vm.state.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val preferences = remember { UiPreferences(NativePreferences(context.applicationContext)) }
    // Search UrBudget (Request 57): one session for the window, above Welcome and the budget's own
    // content, so it outlives a page change, a rotation or a fold and ends with the budget or profile.
    val searchScope = rememberCoroutineScope()
    val search = remember { SearchController(searchScope) }
    val syncStatus by NativeServices.syncStatus.collectAsStateWithLifecycle()
    val profile = SavedViews.profileOf(syncStatus) ?: "local"
    // The register reads its matches from the engine's prepared index (register_prepare/query/release).
    // Set once, before any page composes; a test's double, set first, is kept.
    if (RegisterReadsHolder.native == null) RegisterReadsHolder.native = NativeSearch
    // The register's prepared indexes go with the budget, and after a minute behind another app.
    LaunchedEffect(state.budgetIdentity) { if (state.budgetIdentity == null) RegisterReadsHolder.close() }
    val lifecycleOwner = androidx.lifecycle.compose.LocalLifecycleOwner.current
    LaunchedEffect(lifecycleOwner) {
        lifecycleOwner.lifecycle.currentStateFlow.collectLatest { now ->
            if (!now.isAtLeast(androidx.lifecycle.Lifecycle.State.STARTED)) { kotlinx.coroutines.delay(60_000); RegisterReadsHolder.close() }
        }
    }
    // Every form, picker and report belongs to one library entry, even when two budgets are identical.
    CompositionLocalProvider(LocalPreferences provides preferences, LocalSearch provides search) {
        ProvideFold {
            key(state.budgetIdentity) { BudgetContent(vm, state) }
            SearchHost(search, state.budgetIdentity, profile)
        }
    }
}

/** Budget, Transactions, Accounts and Reports are tabs; More opens a drawer of everything else. */
private val tabs = listOf(R.string.tab_budget to Icons.Outlined.GridView, R.string.tab_transactions to Icons.Outlined.SwapHoriz,
    R.string.tab_accounts to Icons.Outlined.AccountBalance, R.string.tab_reports to Icons.Outlined.BarChart, R.string.tab_more to Icons.Outlined.Menu)

/**
 * The pages More leads to, with what each is for. A page is known by its English `key`, which the
 * navigation state keeps; people see its title in their language.
 */
internal data class MorePage(val key: String, val title: Int, val detail: Int, val icon: ImageVector)
/** Learn's page: the lessons, practice, the weekly check-in, the tours and the glossary (LearnViews.kt), first in More. */
internal const val LEARN_PAGE = "Learn"

internal val morePages = listOf(
    MorePage(LEARN_PAGE, R.string.guide_learn, R.string.guide_learn_page_detail, Icons.Outlined.School),
    MorePage("Scheduled", R.string.page_scheduled, R.string.page_scheduled_detail, Icons.Outlined.EventRepeat),
    MorePage("Payees & rules", R.string.page_payees, R.string.page_payees_detail, Icons.Outlined.People),
    MorePage("Bank connections", R.string.page_banks, R.string.page_banks_detail, Icons.Outlined.AccountBalance),
    // Interactive Brokers' own connection is a page under it.
    MorePage("Investments", R.string.page_investments, R.string.page_ibkr_detail, Icons.Outlined.PieChart),
    MorePage("Bank messages", R.string.sms_title, R.string.sms_detail, Icons.Outlined.Sms),
    MorePage("Account & sync", R.string.page_account_sync, R.string.page_account_sync_detail, Icons.Outlined.CloudSync),
    MorePage("Budget library", R.string.page_library, R.string.page_library_detail, Icons.Outlined.FolderOpen),
    MorePage("Settings & data", R.string.page_settings, R.string.page_settings_detail, Icons.Outlined.Settings),
)

/**
 * "Ask the assistant" on a page: hands the assistant the selected transactions, a category to
 * ask about, or a request in words with the transactions it's about, and opens its panel on
 * them with nothing sent.
 */
internal class AssistantAsk(val transactions: (List<String>) -> Unit, val category: (JSONObject) -> Unit,
                            val request: (text: String, transactions: List<String>) -> Unit)
internal val LocalAssistantAsk = staticCompositionLocalOf<AssistantAsk?> { null }

/**
 * Says that an import added transactions, once the budget has them: [before] and [after] are the
 * budget either side of it, and [fromBank] tells a bank sync from a bank file. With some of them
 * still without a category, the message offers to categorize those with the assistant.
 */
internal val LocalImportSaid = staticCompositionLocalOf<(before: JSONObject?, after: JSONObject?, fromBank: Boolean) -> Unit> { { _, _, _ -> } }

/** Where an assistant card's "Show in the budget" last led, for the page it led to: [key] tells one request from the next. */
internal class Showing(val key: Int, val what: AssistantShow)

/** The change a message's Undo takes back, by its number among the changes sent (EditCount). */
private class UndoMark(var edit: Long)

/** A page's title in the interface's language, from its key. */
@Composable
internal fun pageTitle(page: String): String = morePages.firstOrNull { it.key == page }?.let { stringResource(it.title) }
    ?: when (page) { "Assistant" -> stringResource(R.string.assistant_title); "Widgets" -> stringResource(R.string.widget_settings_title); else -> page }

/** Where the app is: what Back from one of search's results goes back to (Request 57). In memory only. */
private data class NavPlace(val tab: Int, val morePage: String, val parentPage: String, val account: String, val category: String, val subcategory: String,
                            val from: String, val through: String, val search: String, val returnTab: Int, val holdings: String, val assistant: Boolean,
                            val handoff: RegisterHandoff?)

@Composable
private fun BudgetContent(vm: BudgetViewModel, state: BudgetUiState) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val preferences = LocalPreferences.current
    val startPage = preferences.startPage
    var tab by rememberSaveable { mutableStateOf(if (startPage == "transactions") 1 else 0) }
    var lastTab by rememberSaveable { mutableStateOf(0) }
    var morePage by rememberSaveable { mutableStateOf("") }
    // A page opened from another page (Settings › Budget library) goes back to it.
    var parentPage by rememberSaveable { mutableStateOf("") }
    // The tab a filtered register was opened from, so Back returns there.
    var returnTab by rememberSaveable { mutableStateOf(-1) }
    var drawer by remember { mutableStateOf(false) }
    var assistant by rememberSaveable { mutableStateOf(false) }
    val assistantController: AssistantController = viewModel()
    // Brief 01: a card's change that needs approval is reviewed as any other change is.
    SideEffect { assistantController.reviewer = vm::approveReview }
    // Another budget has its own conversations; one opened clears an error from before it was.
    LaunchedEffect(state.budgetIdentity) { state.budgetIdentity?.let(assistantController::budgetOpened) }
    // The budget changed, by whatever hand (an edit, the ⋯ menu's Undo or Redo, a message's Undo, a sync):
    // the open conversation's cards that the budget moves show where they now stand.
    LaunchedEffect(state.budgetRevision) { assistantController.budgetChanged() }
    // "Ask the assistant" on a page: the panel opens on what's handed over, in a new conversation unless the open one is empty, and nothing is sent.
    val askAssistant = remember(assistantController, context) {
        AssistantAsk(
            transactions = { ids -> assistantController.handOver(selected = ids); assistant = true },
            category = { category ->
                assistantController.handOver(context.getString(R.string.assistant_help_category, category.text("name")), categoryId = category.text("id"))
                assistant = true
            },
            request = { text, ids -> assistantController.handOver(text, selected = ids); assistant = true })
    }
    // Where a card's "Show in the budget" led: the page it led to takes it from here.
    var showing by remember { mutableStateOf<Showing?>(null) }
    // Its requests are counted on when the activity is made again, as the pages keep the number they last took.
    var showingKey by rememberSaveable { mutableIntStateOf(0) }
    // The tour of a page (GuideViews.kt): Budget's asked for from Help or Budget, another page's from its help, shown over that page.
    val tour = remember { Tour() }
    // What the guide has open over the app (LearnViews.kt): Learn, the weekly check-in, a page's help.
    val guide = remember { GuideHost() }
    // A bank file being imported: kept while the assistant is open over it, to fix its lines. A rotation
    // or the Fold opening no longer remakes the screen, so the review keeps its choices too; this
    // holder still brings the import back if the activity is made again (a new text size, which it
    // doesn't follow in place).
    val imports = viewModel<BankImportHolder>().forBudget(state.budgetIdentity)
    var bankImport by imports::draft
    var editor by remember { mutableStateOf(if (imports.draft != null) "bankImport" else null) }
    // The form open was asked for by the guide (the first month's or the check-in's Add a transaction or
    // Add an account): its tour may start by itself (formTourStarts), where an ordinary open's never does.
    var editorFromGuide by remember { mutableStateOf(false) }
    var selected by remember { mutableStateOf<JSONObject?>(null) }
    // Brief 06: the what-if a payoff plan opens with, and the planned loan payment whose lines are reviewed.
    var planSeed by remember { mutableStateOf(LoanPlanSeed()) }
    var reshaping by remember { mutableStateOf<Pair<String, String>?>(null) }
    // A new transaction's payee, category and account from a widget (Quick add, a shopping run's + Add).
    var prefill by remember { mutableStateOf<JSONObject?>(null) }
    // What a widget asked Budget to open, taken there once (BudgetScreen).
    var budgetRequest by remember { mutableStateOf<BudgetRequest?>(null) }
    var accountFilter by rememberSaveable { mutableStateOf("") }
    var categoryFilter by rememberSaveable { mutableStateOf("") }
    // The subcategory choice a report's drill opened the register on, with the category it's of: it holds
    // only while the register shows that category. Back to Reports from there is counted, for the drill to open again.
    var subcategoryFor by rememberSaveable { mutableStateOf("") }
    val subcategoryFilter = subcategoryFor.substringAfter('\u0000', "").takeIf { categoryFilter.isNotEmpty() && subcategoryFor.substringBefore('\u0000') == categoryFilter }.orEmpty()
    var reportsReturns by rememberSaveable { mutableIntStateOf(0) }
    // A date range the register opens with, when a budget figure leads to one month's transactions.
    var rangeFrom by rememberSaveable { mutableStateOf("") }
    var rangeThrough by rememberSaveable { mutableStateOf("") }
    var rangeSearch by rememberSaveable { mutableStateOf("") }
    // An investment account's page of performance and holdings, open in its register's place. Held
    // here rather than by the account's card, so folding or unfolding (which lays the register out
    // anew) keeps it open.
    var holdingsFor by rememberSaveable { mutableStateOf("") }
    val holdingsOpen = tab == 1 && holdingsFor.isNotEmpty() && holdingsFor == accountFilter && categoryFilter.isEmpty()
    var dockHidden by remember { mutableStateOf(false) }
    var addExpanded by remember { mutableStateOf(true) }
    var fileError by remember { mutableStateOf<String?>(null) }
    var pendingImport by remember { mutableStateOf<String?>(null) }
    var confirmRestore by remember { mutableStateOf(false) }
    var pendingCreate by remember { mutableStateOf<NewBudget?>(null) }
    // Messages over the page, above the dock (Toasts.kt); their glass blurs the page under them.
    val toasts = remember { Toasts() }
    val toastBackdrop = rememberToastBackdrop()
    // A debug copy started with `--ez toasts true` shows a few messages one after another, to see how they stack.
    if (app.urbudget.nativeapp.BuildConfig.DEBUG) LaunchedEffect(Unit) {
        if ((context as? android.app.Activity)?.intent?.getBooleanExtra("toasts", false) != true) return@LaunchedEffect
        val undo = ToastAction(context.getString(R.string.common_undo), undo = true) {}
        kotlinx.coroutines.delay(1_500)
        toasts.show("Moved 50.00 SAR from Groceries to Dining out.", undo, lastChange = true)
        kotlinx.coroutines.delay(700)
        toasts.show("Always use Starbucks for bank payees with “STARBUCKS 0412”?", ToastAction("Add rule") {})
        kotlinx.coroutines.delay(700)
        toasts.show("Imported 12 transactions into Checking. They're waiting for your approval.", undo,
            ToastAction(context.getString(R.string.assistant_categorize)) {}, lastChange = true)
    }
    // A large screen has the tabs in a rail at its start instead of the dock. With room for both, the
    // register and Reports show their list and detail side by side, and the register's transaction
    // form opens beside it rather than over the screen (Adaptive.kt).
    val fullWide = wideWindow() && state.budget != null
    val fullHinge = if (fullWide) verticalHinge() else null
    // The assistant on a large screen shares it as a second screen: it stands at the window's end (the
    // far side of a hinge) and the app keeps the rest as a screen of its own, both in use at once. A
    // phone-wide side lays the app out as a phone (the dock, sheets from its own foot) (ProvideAppSide).
    val assistantBeside = fullWide && assistant
    val assistantWidth = panelWidth(max = 520.dp)
    val appWidth = when {
        !assistantBeside -> null
        fullHinge != null -> fullHinge.start
        else -> windowWidth() - assistantWidth - PanelMargin * 2 -
            RailInsets.only(WindowInsetsSides.End).asPaddingValues().calculateEndPadding(androidx.compose.ui.platform.LocalLayoutDirection.current)
    }
    val appWindow = appWidth ?: windowWidth()
    val wide = appWindow >= MediumWidth && state.budget != null
    // A hinge splitting the screen top to bottom (a Fold half open, a dual-screen phone): its start side
    // is a phone of its own, with the dock, and a list ends where the hinge runs, with what's chosen
    // from it (or anything opened, floating) on the other side. Without one the tabs stand in a rail.
    val hinge = if (wide && appWidth == null) fullHinge else null
    val rail = wide && hinge == null
    val room = if (rail) appWindow - RailRoom - railStartInset() else appWindow
    val pageStart = if (rail) railStartInset() + RailRoom else 0.dp
    val hingeRoom = hinge?.let { it.start - pageStart }?.takeIf { it >= 280.dp }
    val split = wide && (hingeRoom != null || (rail && room >= SplitWidth))
    val formBeside = split && tab == 1 && morePage.isEmpty() && !holdingsOpen
    // An editor or a tour owns the screen: Ctrl+K waits for it, as the magnifier does under it. The
    // transaction form beside a large screen's register isn't one; leaving it asks first (leaveForm).
    GuardSearch(editor != null && !(formBeside && editor == "transaction") || tour.active)
    // Elsewhere on a large screen the form floats at the side, over the page, rather than taking the screen.
    val formAtSide = appWindow >= MediumWidth && !formBeside
    val paneForm = remember { PaneForm() }
    // A new form each time one opens, so the next row's opens fresh in the same place.
    var formKey by remember { mutableIntStateOf(0) }
    // Where the person was going when the form beside the register still held changes.
    var afterForm by remember { mutableStateOf<(() -> Unit)?>(null) }
    /** Moves on from the form beside the register: at once if it holds nothing new, else once the person agrees to drop it. */
    fun leaveForm(then: () -> Unit) {
        if (!formBeside || editor != "transaction") return then()
        if (paneForm.dirty) afterForm = then else { paneForm.discard(); editor = null; then() }
    }
    val leaveFormLater by rememberUpdatedState<(() -> Unit) -> Unit> { then -> leaveForm(then) }
    // Each tab keeps its place (scroll position, the report open) while another is shown; a filtered
    // register keeps its own, so opening a new filter starts fresh.
    val pageStates = rememberSaveableStateHolder()
    val openFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) scope.launch {
            runCatching {
                withContext(Dispatchers.IO) {
                    context.contentResolver.openInputStream(uri)?.use { input ->
                        val output = java.io.ByteArrayOutputStream()
                        val buffer = ByteArray(8192)
                        while (true) {
                            val count = input.read(buffer)
                            if (count < 0) break
                            require(output.size() + count <= 32 * 1024 * 1024) { context.getString(R.string.backup_too_large) }
                            output.write(buffer, 0, count)
                        }
                        output.toString("UTF-8")
                    } ?: error(context.getString(R.string.error_file_not_opened))
                }
            }.onSuccess { json ->
                if (!vm.hasExport()) vm.importBudget(json) else pendingImport = json
            }.onFailure { fileError = it.message ?: context.getString(R.string.backup_open_failed) }
        }
    }
    // Asks before the file leaves while amounts are hidden (AmountPrivacy).
    val realValues = rememberRealValues()
    realValues.Host()
    val saveFile = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        // Written after this screen may have gone, so it holds nothing of the screen's.
        val resolver = context.applicationContext.contentResolver
        val notSaved = context.getString(R.string.backup_not_saved)
        if (uri != null) vm.exportBudget { json -> replacing { mode -> resolver.openOutputStream(uri, mode) }?.use { it.write(json.toByteArray(Charsets.UTF_8)) } ?: error(notSaved) }
    }
    fun openEditor(kind: String, record: JSONObject? = null, fill: JSONObject? = null, fromGuide: Boolean = false) {
        // The row already open beside the register stays as it is.
        if (formBeside && editor == "transaction" && kind == "transaction" && record != null && record.text("id") == selected?.text("id")) return
        leaveForm {
            selected = record; prefill = fill; editor = kind; editorFromGuide = fromGuide; formKey++
            if (kind == "bankImport" && bankImport == null) state.budget?.let { bankImport = newBankImport(it) }
        }
    }
    // The import the assistant is open over: it's told the file's lines, and its fixes apply there.
    val importing = bankImport?.takeIf { editor == "bankImport" }
    val importScreen = remember(importing) {
        importing?.session?.let { JSONObject().put("account", importing.account).put("content", importing.content).put("session", it) }
    }
    /**
     * Applies a card's fixes to the import it's for. The card offers this only over that import,
     * so anything else here is said and nothing is done. The card is then marked as the import
     * took them: applied when any did, with a note naming the ones that didn't.
     */
    fun applyFix(proposal: JSONObject) {
        val open = importing
        val fixes = proposal.optJSONObject("fixes")
        val session = open?.session
        if (open == null || fixes == null || session == null) return assistantController.showError(context.getString(R.string.assistant_fix_open_import))
        if (fixes.optJSONObject("scope")?.optString("session") != open.sessionId) return assistantController.showError(context.getString(R.string.assistant_fix_other_import))
        val beside = assistantBeside
        assistantController.carryOut(proposal.text("id")) {
            // A change to the import still fits after an edit to the budget meanwhile.
            val applied = vm.ask("bankApplyFixes", JSONObject().put("accountId", open.account).put("content", open.content).put("session", session).put("fixes", fixes), anyRevision = true)
            val outcome = fixOutcome(applied)
            bankImport = bankImport?.let {
                if (it.sessionId == open.sessionId) it.copy(session = applied.getJSONObject("session"), view = "lines", assisted = it.assisted + outcome.lines, notice = outcome.notice) else it
            }
            // Back to the import, to see them; beside the assistant it's already in view.
            if (!beside) assistant = false
            // With none taken the card still waits, and says which didn't take.
            CardDone(if (outcome.applied > 0) "applied" else "proposed", ProposalCards.fixNote(proposal, applied))
        }
    }
    /**
     * Goes to what an assistant's card names: the register with its transactions selected, the
     * Budget tab on its month with its categories marked, or a page of the app (an account's
     * transactions, a tab, a page under More). Over the app the panel gives way; beside it both
     * stay in view.
     */
    fun show(target: AssistantShow) {
        leaveForm {
            val from = tab
            morePage = ""; parentPage = ""; accountFilter = ""; categoryFilter = ""; rangeFrom = ""; rangeThrough = ""; rangeSearch = ""; returnTab = -1
            dockHidden = false; addExpanded = true
            val more = assistantMorePage(target.page)
            when {
                target.transactions.isNotEmpty() -> tab = 1
                more != null -> { if (from != 4) lastTab = from; tab = 4; morePage = more }
                // An account's own transactions, as tapping it on Accounts opens them.
                target.page == "transactions" -> {
                    accountFilter = target.account?.takeIf { id -> state.budget?.row("accounts", id) != null }.orEmpty()
                    if (accountFilter.isNotEmpty()) returnTab = 2
                    tab = 1
                }
                // Loans are on their accounts here.
                target.page == "accounts" || target.page == "loans" -> tab = 2
                target.page == "reports" -> tab = 3
                else -> { target.month?.takeIf { it != state.month }?.let(vm::selectMonth); tab = 0 }
            }
            showing = Showing(++showingKey, target)
            if (!assistantBeside) assistant = false
        }
    }
    fun openTab(index: Int) {
        if (index == 4) { drawer = true; return }
        leaveForm {
            tab = index; morePage = ""; parentPage = ""; accountFilter = ""; categoryFilter = ""; rangeFrom = ""; rangeThrough = ""; rangeSearch = ""; returnTab = -1
            dockHidden = false; addExpanded = true
        }
    }
    // Where the user is, for the assistant: the page, and the account or category a register shows.
    val assistantPlace = when {
        tab == 4 && morePage.isNotEmpty() -> AssistantPlace(when (morePage) {
            "Bank messages" -> "bankMessages"; "Bank connections" -> "bankConnections"; "Scheduled" -> "scheduled"
            "Payees & rules" -> "payees"; "Settings & data" -> "settings"; else -> morePage
        })
        tab == 1 -> AssistantPlace("transactions", accountFilter.ifBlank { null }, categoryFilter.ifBlank { null })
        tab == 2 -> AssistantPlace("accounts")
        tab == 3 -> AssistantPlace("reports")
        else -> AssistantPlace("budget")
    }
    fun openPage(page: String) {
        drawer = false
        if (page == "Assistant") { assistant = true; return }
        leaveForm {
            if (tab != 4) lastTab = tab
            tab = 4; morePage = page; parentPage = ""; dockHidden = false
        }
    }
    // A notification's page, such as Bank messages when texts need the user.
    val requested by PageRequests.page.collectAsStateWithLifecycle()
    // Taken only once loading is over: at a cold start the budget's arrival replaces this group (the
    // key() above), and a page opened before then would be lost. With no budget only Account & sync
    // is there to open: a new phone has none yet when its camera opens the app with a sync code.
    LaunchedEffect(requested, state.loading) {
        val page = requested ?: return@LaunchedEffect
        if (state.loading) return@LaunchedEffect
        // The weekly check-in's reminder opens the check-in over the page in front.
        if (page == WeeklyReminder.PAGE) { if (state.budget != null) guide.checkin = true }
        else if (state.budget != null) openPage(page) else if (page == "Account & sync") morePage = page
        PageRequests.page.value = null
    }
    fun openChildPage(page: String) {
        if (page == "Assistant") { assistant = true; return }
        parentPage = morePage; morePage = page
    }
    // Budget's tour, asked for from Help, goes there first, where Budget takes the request. Another page's
    // is asked for from its own help: once that's closed and the page has settled, it starts on the stops on screen.
    val tourTop = with(androidx.compose.ui.platform.LocalDensity.current) { WindowInsets.statusBars.getTop(this) + 64.dp.toPx() }
    LaunchedEffect(tour.requested) {
        if (tour.requested <= tour.handled) return@LaunchedEffect
        if (tour.page == PageHelp.BUDGET) {
            if (tab != 0 || morePage.isNotEmpty() || accountFilter.isNotEmpty() || categoryFilter.isNotEmpty()) openTab(0)
            return@LaunchedEffect
        }
        tour.handled = tour.requested
        tour.settle()
        tour.beginPage(tourTop)
    }
    fun closePage() {
        if (parentPage.isNotEmpty()) { morePage = parentPage; parentPage = "" } else { morePage = ""; tab = lastTab }
    }
    fun openRegister(target: RegisterTarget, from: Int) {
        categoryFilter = target.category; accountFilter = target.account; rangeFrom = target.from; rangeThrough = target.through; rangeSearch = target.search
        subcategoryFor = if (target.subcategory.isEmpty() || target.category.isEmpty()) "" else "${target.category}\u0000${target.subcategory}"
        returnTab = from; tab = 1
    }
    fun closeRegister() {
        val back = returnTab
        categoryFilter = ""; accountFilter = ""; rangeFrom = ""; rangeThrough = ""; rangeSearch = ""; returnTab = -1; subcategoryFor = ""
        if (back == 3) reportsReturns++
        tab = back
    }
    // A widget's, the Quick Settings tile's or a shortcut's place in the app (widgets/WidgetLinks.kt), taken once
    // loading is over, as a notification's page is. Money-changing places open their sheet filled in, to confirm there.
    val linked by PageRequests.link.collectAsStateWithLifecycle()
    // Counted on when the activity is made again, as Budget keeps the number it last took.
    var requestKey by rememberSaveable { mutableIntStateOf(0) }
    LaunchedEffect(linked, state.loading) {
        val link = linked ?: return@LaunchedEffect
        if (state.loading) return@LaunchedEffect
        PageRequests.link.value = null
        if (state.budget == null) return@LaunchedEffect
        drawer = false
        fun budget(kind: String, id: String? = null, amount: Long? = null) {
            assistant = false; openTab(0); budgetRequest = BudgetRequest(++requestKey, kind, id, amount)
        }
        when (link) {
            AppLink.Budget -> { assistant = false; openTab(0) }
            is AppLink.Category -> budget("category", link.id)
            is AppLink.Cover -> budget("cover", link.id, link.amount)
            is AppLink.Assign -> budget("assign", link.id, link.amount)
            AppLink.Unassigned -> budget("unassigned")
            is AppLink.NewTransaction -> {
                assistant = false
                val fill = JSONObject().apply {
                    link.payee?.let { put("payee", it) }; link.category?.let { put("categoryId", it) }; link.account?.let { put("accountId", it) }
                    link.amount?.let { put("amount", it) }
                }
                // The keypad widget's Add: what was typed there is in the editor now, so the widget starts over.
                if (link.amount != null && link.payee == null) KeypadWidget.clear(context)
                openEditor("transaction", fill = fill.takeIf { it.length() > 0 })
            }
            AppLink.Scheduled -> { assistant = false; openPage("Scheduled") }
            AppLink.Uncategorized -> { assistant = false; leaveForm { morePage = ""; parentPage = ""; accountFilter = ""; openRegister(RegisterTarget.needsCategory(), 0) } }
            AppLink.Reports -> { assistant = false; openTab(3) }
            AppLink.Accounts -> { assistant = false; openTab(2) }
            // An account's own transactions, as tapping it on Accounts opens them; one that's gone opens Accounts.
            is AppLink.Account -> {
                assistant = false
                if (state.budget?.row("accounts", link.id) != null) show(AssistantShow(null, emptyList(), emptyList(), page = "transactions", account = link.id))
                else openTab(2)
            }
            // One transaction: itself in the editor, over wherever the app is; one that's gone opens Transactions, showing them all.
            is AppLink.Transaction -> {
                assistant = false
                val found = state.budget?.row("transactions", link.id)
                if (found != null) openEditor("transaction", found) else openTab(1)
            }
            is AppLink.Assistant -> {
                when {
                    link.thread != null -> assistantController.openThread(link.thread)
                    // A question is sent for the person only when one of this app's own widgets asked
                    // it (WidgetLinkKey). Any app can open such a link: its words wait in the field.
                    link.ask != null && WidgetLinkKey.matches(context, link.key) -> { assistantController.newChat(); assistantController.send(link.ask) }
                    link.ask != null -> assistantController.handOver(link.ask)
                    link.receipt -> { assistantController.handOver(context.getString(R.string.widget_receipt_prompt)); assistantController.pickFile() }
                }
                assistant = true
            }
            AppLink.BankTexts -> { assistant = false; openPage("Bank messages") }
            AppLink.WidgetSettings -> { assistant = false; openPage("Settings & data"); openChildPage("Widgets") }
            is AppLink.ShoppingRun -> if (link.end) ShoppingRun.end(context)
                else ShoppingRun.category(context)?.let { openEditor("transaction", fill = JSONObject().put("categoryId", it)) }
        }
    }
    /**
     * Does what a guide's button says (a tip, a milestone, a check-in step, How it adds up, Learn), in
     * the app's own flows. Covering, assigning, funding a category and its target happen on Budget,
     * which takes them from [GuideHost.budgetAsk] once it's showing.
     */
    fun guideAct(act: GuideAct) {
        when (act.kind) {
            "learn" -> guide.openLearn(act.lesson, tryIt = !act.own)
            "lesson" -> guide.openLearn("minute")
            "tour" -> tour.request()
            "cover", "assign", "fund", "target" -> leaveForm { guide.budgetAsk = act; if (tab != 0 || morePage.isNotEmpty() || accountFilter.isNotEmpty() || categoryFilter.isNotEmpty()) openTab(0) }
            "categorize" -> leaveForm { morePage = ""; parentPage = ""; openRegister(RegisterTarget.needsCategory(), 0) }
            "reconcile" -> act.accountId?.let { id -> state.budget?.row("accounts", id) }?.let { openEditor("reconcile", it) }
            "add" -> openEditor("transaction", fromGuide = true)
            "import" -> openEditor("bankImport")
            "addAccount" -> openEditor("account", fromGuide = true)
            "guide" -> act.path?.let { vm.service("account_open", JSONObject().put("next", it)) }
        }
    }
    // Learn's ways on, from its page or a lesson: practice (the task picked, or the first not done) on the
    // practice budget's Budget page, and a page's tour, on its tab.
    val learnNow = rememberLearn()?.firstOrNull()
    fun practiceFrom(task: String?) {
        val open = state.budget ?: return
        preferences.practiceTask = task
        guide.learn = null
        openTab(0)
        if (!isPracticeBudget(open)) vm.openPractice(open.text("currency"))
    }
    fun showAround(page: String) {
        guide.learn = null
        leaveForm {
            openTab(when (page) { PageHelp.TRANSACTIONS -> 1; PageHelp.ACCOUNTS -> 2; PageHelp.REPORTS -> 3; else -> 0 })
            tour.request(page, learnNow?.tour(page)?.stops.orEmpty())
        }
    }
    // One lambda for the app's life, so providing it never redraws the pages; it does what guideAct does now.
    val latestGuideAct by rememberUpdatedState<(GuideAct) -> Unit> { guideAct(it) }
    val guideActs = remember { { act: GuideAct -> latestGuideAct(act) } }
    // Search UrBudget's results (Request 57), opened with the app's own navigation. A temporary
    // register view (search's handoff) lives in memory only: never restored or saved.
    val search = LocalSearch.current
    var handoff by remember { mutableStateOf<RegisterHandoff?>(null) }
    var handoffKey by remember { mutableIntStateOf(0) }
    var reportRequest by remember { mutableStateOf<ReportRequest?>(null) }
    val pageAnchor = remember { PageAnchor() }
    // Where search was opened over, to come back to with Back from a result; and where the result went.
    var searchOrigin by remember { mutableStateOf<NavPlace?>(null) }
    var searchLanding by remember { mutableStateOf<NavPlace?>(null) }
    var returnKey by remember { mutableIntStateOf(0) }
    fun here() = NavPlace(tab, morePage, parentPage, accountFilter, categoryFilter, subcategoryFor, rangeFrom, rangeThrough, rangeSearch, returnTab, holdingsFor, assistant, handoff)
    fun goBackTo(place: NavPlace) {
        tab = place.tab; morePage = place.morePage; parentPage = place.parentPage; accountFilter = place.account; categoryFilter = place.category
        subcategoryFor = place.subcategory; rangeFrom = place.from; rangeThrough = place.through; rangeSearch = place.search; returnTab = place.returnTab
        holdingsFor = place.holdings; assistant = place.assistant; handoff = place.handoff
    }
    fun openHandoff(next: RegisterHandoff) {
        val budgetNow = state.budget ?: return
        morePage = ""; parentPage = ""; categoryFilter = ""; rangeFrom = ""; rangeThrough = ""; rangeSearch = ""; subcategoryFor = ""; returnTab = -1; holdingsFor = ""
        accountFilter = next.account.takeIf { it.isNotEmpty() && budgetNow.row("accounts", it) != null }.orEmpty()
        // A saved view opens through the register's own hand-over, as one from another account's register does.
        if (next.savedView != null) {
            val key = app.urbudget.nativeapp.GuideMemory.budgetKey(state.budgetIdentity)
            val scope = SavedViews.Scope(SavedViews.profileOf(NativeServices.syncStatus.value) ?: "local", key)
            SavedViews.load(SavedViews.PreferenceStore(context.applicationContext), scope).firstOrNull { it.id == next.savedView }?.let { view ->
                // One a newer UrBudget saved, or one with a problem, is never run: the register opens on
                // what the views list says of it (update, or repair), and the view stays as it is.
                if (!SavedViews.opensAsSaved(view, budgetNow)) SavedViews.handAsking(key, view.id)
                else {
                    val viewState = SavedViews.stateOf(view)
                    accountFilter = viewState.account
                    SavedViews.hand(key, viewState.account, view.id, viewState)
                }
            }
            handoff = null
        } else handoff = next.takeIf { !it.plain }
        handoffKey++
        tab = 1
    }
    fun applySearch(route: SearchRoute) {
        drawer = false
        if (route is SearchRoute.Confirm) { if (route.action == "undo") vm.undo() else vm.redo(); return }
        if (searchOrigin == null) searchOrigin = here()
        leaveForm {
            when (route) {
                is SearchRoute.Tab -> openTab(route.index)
                is SearchRoute.Budget -> {
                    assistant = false; openTab(0)
                    budgetRequest = BudgetRequest(++requestKey, route.kind, route.id, month = route.month ?: state.month, page = route.page)
                }
                is SearchRoute.Report -> { openTab(3); reportRequest = ReportRequest(++requestKey, route.view, route.from, route.to) }
                is SearchRoute.Register -> openHandoff(route.handoff)
                is SearchRoute.Editor -> {
                    val budgetNow = state.budget
                    val record = route.record?.let { id ->
                        when (route.kind) {
                            "schedule" -> budgetNow?.row("schedules", id)
                            "cardPayment" -> JSONObject().put("id", id)
                            else -> budgetNow?.row("accounts", id)
                        }
                    }
                    if (route.record != null && record == null) search?.notice = R.string.search_no_longer_there
                    else openEditor(route.kind, record, route.fill)
                }
                is SearchRoute.Page -> { openPage(route.page); pageAnchor.ask(route.page, route.anchor) }
                is SearchRoute.Holdings -> { morePage = ""; categoryFilter = ""; accountFilter = route.accountId; holdingsFor = route.accountId; returnTab = -1; tab = 1 }
                is SearchRoute.Assistant -> assistant = true
                // A preview: it never saves progress or starts practice.
                is SearchRoute.Learn -> when {
                    route.kind == "lesson" && route.id != null -> guide.openLearn(route.id, tryIt = false, preview = true)
                    // A term opens the lesson it belongs to, or Learn with its glossary.
                    route.kind == "term" && route.id != null -> learnNow?.glossary?.firstOrNull { it.id == route.id }?.lesson
                        ?.let { guide.openLearn(it, tryIt = false, preview = true) } ?: openPage(LEARN_PAGE)
                    route.kind == "tour" && route.id != null -> showAround(route.id)
                    route.part == "checkin" -> guide.checkin = true
                    else -> openPage(LEARN_PAGE)
                }
                is SearchRoute.Help -> guide.help = route.anchor ?: when (tab) { 1 -> PageHelp.TRANSACTIONS; 2 -> PageHelp.ACCOUNTS; 3 -> PageHelp.REPORTS; else -> PageHelp.BUDGET }
                is SearchRoute.Confirm -> Unit
            }
            returnKey++
            searchLanding = here()
        }
    }
    LaunchedEffect(search?.route) {
        val request = search?.route ?: return@LaunchedEffect
        search.opened(request)
        applySearch(request.route)
    }
    // Going elsewhere from a result (a tab, another page) ends the way back to search.
    LaunchedEffect(tab, morePage, accountFilter, categoryFilter, holdingsFor) {
        val landing = searchLanding ?: return@LaunchedEffect
        val now = here()
        if (now.tab != landing.tab || now.morePage != landing.morePage || now.account != landing.account || now.category != landing.category || now.holdings != landing.holdings) {
            searchLanding = null; searchOrigin = null; search?.returning = false
        }
    }
    // What search reads from the page under it, and its handlers' visible titles.
    val searchNames = remember(state.budget) {
        state.budget?.let { b ->
            val own = (b.rows("accounts") + b.rows("categories")).associate { it.text("id") to it.text("name") }
            // A child by its parent's id and its own (SearchViews.subjectName): "Groceries › Fruit".
            own + b.rows("subcategories").associate { "${it.text("categoryId")}/${it.text("id")}" to "${own[it.text("categoryId")].orEmpty()} › ${it.text("name")}" }
        }.orEmpty()
    }
    // Every destination's title in the app's language (SearchTitles), read again when it changes.
    val searchConfiguration = LocalConfiguration.current
    val searchTitles = remember(searchConfiguration, context) { app.urbudget.nativeapp.search.SearchTitles.of(context.resources) }
    val searchLanguage = stringResource(R.string.language_code)
    val searchProfile = SavedViews.profileOf(NativeServices.syncStatus.collectAsStateWithLifecycle().value) ?: "local"
    val searchPlace = SearchPlace(
        budgetId = state.budgetIdentity, revision = state.budgetRevision, month = state.month,
        page = when { state.budget == null -> "welcome"; tab == 4 && morePage.isNotEmpty() -> morePage; else -> listOf("budget", "transactions", "accounts", "reports").getOrElse(tab) { "budget" } },
        account = accountFilter.ifEmpty { null }, category = categoryFilter.ifEmpty { null }, currency = state.budget?.text("currency").orEmpty(),
        dateFormat = state.budget?.text("dateFormat")?.ifEmpty { null },
        access = when { state.budget == null -> "noBudget"; isPracticeBudget(state.budget) -> "practice"; else -> "open" }, names = searchNames,
    )
    SideEffect {
        search?.titles = searchTitles; search?.language = searchLanguage
        if (SearchBackends.override != null) SearchBackends.debugBudget = state.budget
    }
    // Search's own sources for this window: the budget's saved views by name, and bank messages
    // waiting, by the inbox's own count (the budget's attention groups are the engine's).
    val appContext = context.applicationContext
    val identityNow = state.budgetIdentity
    val revisionNow = state.budgetRevision
    SideEffect {
        // The engine knows a budget by its library id (the store's own), not by the database path the
        // phone's state keeps; asked as a session opens, off the main thread.
        search?.engineId = { engineBudgetId() }
        search?.savedViews = {
            val budgetNow = vm.state.value.budget
            if (identityNow == null || budgetNow == null) emptyList() else {
                val scope = SavedViews.Scope(searchProfile, app.urbudget.nativeapp.GuideMemory.budgetKey(identityNow))
                SavedViews.load(SavedViews.PreferenceStore(appContext), scope).map { view ->
                    app.urbudget.nativeapp.search.SavedViewSource(view.id, view.name,
                        if (SavedViews.newer(view)) view.json.optString("account") else runCatching { SavedViews.stateOf(view, lenient = true).account }.getOrDefault(""),
                        SavedViews.newer(view) || SavedViews.problems(view, budgetNow).isNotEmpty())
                }
            }
        }
        search?.attention = {
            val libraryId = engineBudgetId()
            if (identityNow == null || libraryId == null) null else {
                val waiting = runCatching { app.urbudget.nativeapp.SmsInbox.get(appContext).pendingCount(identityNow) }.getOrNull()
                if (waiting == null || waiting == 0) null
                else app.urbudget.nativeapp.search.ClientAttention(searchProfile, libraryId, revisionNow.orEmpty(), java.time.Instant.now().toString(),
                    listOf(app.urbudget.nativeapp.search.ClientAttention.Group("bankMessages", "complete", waiting, "bankMessages.pending", "bankMessages")))
            }
        }
    }
    LaunchedEffect(searchPlace, searchProfile) { search?.placeChanged(searchPlace, searchProfile) }
    // A loan's actions, from its register, its payment category and its account menu (Planning.tsx's
    // LoanActions). Without details saved, each opens the account form at them.
    val loanActions = remember(vm) {
        fun terms(id: String) = vm.state.value.budget?.rows("loans")?.firstOrNull { it.text("accountId") == id }
        fun open(kind: String, account: JSONObject) { leaveFormLater { selected = account; editor = kind } }
        LoanActions(
            record = { account -> open(if (terms(account.text("id")) != null) "loanPayment" else "loanDetails", account) },
            plan = { account ->
                val id = account.text("id")
                val balance = vm.state.value.summary?.rows("accounts")?.firstOrNull { it.text("id") == id }?.optLong("balance") ?: account.optLong("openingBalance")
                // Nothing to plan without details, or once it's paid off.
                if (terms(id) == null || balance >= 0) open("loanDetails", account)
                else {
                    // The planner opens over the loan's register; Back returns to where it was opened from.
                    if (tab != 1 || accountFilter != id || categoryFilter.isNotEmpty()) openRegister(RegisterTarget(account = id), tab)
                    open("loanPlanner", account)
                }
            },
            details = { account -> open("loanDetails", account) },
            // Brief 06: every entry point opens the same plan; without details, the details first.
            setup = { account -> planSeed = LoanPlanSeed(); open(if (terms(account.text("id")) != null) "loanPlan" else "loanDetails", account) },
            compare = { leaveFormLater { editor = "loanCompare" } },
            reshape = { transaction, loan -> leaveFormLater { reshaping = transaction to loan; editor = "loanReshape" } },
            find = { id -> vm.state.value.budget?.row("accounts", id) })
    }
    // The old Loan planner page, which a restored session may still be on: loans are on their
    // accounts now, so it opens the first loan's register (one with details first), as the desktop does.
    LaunchedEffect(morePage, state.budget) {
        val budget = state.budget ?: return@LaunchedEffect
        if (morePage != "Loan planner") return@LaunchedEffect
        val open = budget.rows("accounts").filter { !it.optBoolean("archived") }
        val saved = budget.rows("loans").map { it.text("accountId") }.toSet()
        val balances = state.summary?.rows("accounts")?.associate { it.text("id") to it.optLong("balance") }.orEmpty()
        val loan = open.firstOrNull { it.text("id") in saved } ?: open.firstOrNull { AccountTypes.hasLoan(it, balances[it.text("id")] ?: it.optLong("openingBalance"), saved) }
        morePage = ""; parentPage = ""
        if (loan != null) openRegister(RegisterTarget(account = loan.text("id")), 0) else tab = 0
    }
    val importFile = { openFile.launch(arrayOf("application/json", "text/plain", "application/octet-stream")) }
    val exportFile = { realValues.ask(RealValues.Export) { saveFile.launch("UrBudget-${LocalDate.now()}.json") } }
    // Back closes what's open, newest first; pages register their own handlers (search, selection)
    // after this one, so theirs come first. Then an account goes back to Accounts, a page to the first tab.
    // Beside the app the assistant closes once the app has nowhere left to go back to.
    val appBack = morePage.isNotEmpty() || tab != 0 || accountFilter.isNotEmpty() || categoryFilter.isNotEmpty()
    // A bank import the assistant covers on a phone isn't drawn, so it has no Back of its own and
    // Back would leave the app: it closes the assistant instead, back to the import.
    val assistantOverImport = assistant && !assistantBeside && editor == "bankImport"
    // Leaving the account (or the register) leaves its holdings page too: it doesn't open again by itself.
    LaunchedEffect(holdingsOpen) { if (!holdingsOpen) holdingsFor = "" }
    BackHandler((editor == null && (assistant || appBack)) || assistantOverImport) {
        when {
            assistant && (!assistantBeside || !appBack) -> assistant = false
            holdingsOpen -> holdingsFor = ""
            morePage.isNotEmpty() -> closePage()
            tab == 1 && returnTab >= 0 -> closeRegister()
            tab == 1 && accountFilter.isNotEmpty() -> { accountFilter = ""; tab = 2 }
            tab == 1 && categoryFilter.isNotEmpty() -> { categoryFilter = ""; tab = 0 }
            else -> openTab(0)
        }
    }
    // The add button shrinks to its plus while a list scrolls down, and grows back on the way up.
    val scrollWatcher = remember {
        object : NestedScrollConnection {
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
                if (available.y < -6f) addExpanded = false else if (available.y > 6f) addExpanded = true
                return Offset.Zero
            }
        }
    }
    // Captures only stable holders, so it stays the same lambda across state emissions.
    val cloudStatus by NativeServices.syncStatus.collectAsStateWithLifecycle()
    val common: @Composable RowScope.() -> Unit = {
        // On a bar too narrow for every button the assistant is in ⋯, so Search UrBudget keeps its place.
        val compact = LocalCompactBar.current
        if (!compact) RoundIconButton(Icons.AutoMirrored.Outlined.Chat, stringResource(R.string.assistant_title), { assistant = true })
        // Sync's state sits in the menu, so a narrow screen keeps room for the month beside these buttons.
        OverflowMenu(vm, if (cloudStatus?.isNull("email") == false) syncState(cloudStatus) else null, { openPage("Account & sync") },
            library = { openPage("Budget library") }, assistant = if (compact) ({ assistant = true }) else null) { openPage("Settings & data") }
    }
    val budget = state.budget
    // A transaction needs an account to go in: until there's an open one, "+ Transaction" would open a
    // form that can't be saved, so it isn't offered (Budget and Accounts ask for an account instead).
    val canAddTransaction = remember(budget) { budget?.rows("accounts")?.any { !it.optBoolean("archived") } == true }
    // The register and Reports split into list and detail (ListDetail) with room for both, and have it.
    val fontScale = androidx.compose.ui.platform.LocalDensity.current.fontScale
    // The budget splits only while a category is open (BudgetScreen docks it beside the budget).
    val splitList = if (split && morePage.isEmpty() && tab in 0..3 && tab != 2) {
        when {
            hinge != null && hingeRoom != null -> Split(hingeRoom, hinge.width, hinge = true)
            // Reports' list is the reports by name; the report beside it takes the room.
            tab == 3 -> Split(reportsListWidth(room))
            tab == 0 -> Split(budgetListWidth(room))
            else -> Split(splitListWidth(room, fontScale))
        }
    } else null
    val pageWidth = when {
        hingeRoom != null && splitList != null -> androidx.compose.ui.unit.Dp.Infinity
        hingeRoom != null -> minOf(hingeRoom, ReadableWidth)
        splitList != null -> SplitPageWidth
        else -> ReadableWidth
    }
    val formOpenBeside = formBeside && editor == "transaction" && budget != null
    // On a tall enough large screen "+ Transaction" heads the rail, under the thumb that holds that
    // side; half open on a table the rail keeps to the flat half, where there's no room for it.
    val table = tableTop()
    val railHeight = windowHeight() - RailInsets.only(WindowInsetsSides.Vertical).asPaddingValues().let { it.calculateTopPadding() + it.calculateBottomPadding() }
    val railAdd = rail && table == null && railHeight >= 500.dp
    // One form, wherever it shows: beside the register, floating at the side, or over the screen. It
    // moves between them as the phone folds and unfolds, and keeps what's been typed.
    val transactionForm = remember(formKey) {
        movableContentOf { budget: JSONObject, summary: JSONObject?, host: FormHost ->
            TransactionDialog(selected, budget, accountFilter, vm, close = { editor = null }, summary = summary, host = host, prefill = prefill, fromGuide = editorFromGuide)
        }
    }
    val besideList = remember(paneForm) { FormHost.Beside(paneForm) }
    val undoLabel = stringResource(R.string.common_undo)
    // Undo takes back whichever change came last, so a message's Undo is good only while the change it
    // speaks of is still that one. Each message's Undo is kept here with its change's number
    // (BudgetViewModel.edits).
    val undoMarks = remember { java.util.WeakHashMap<ToastAction, UndoMark>() }
    // Undo comes off the messages showing whose change is no longer the last; a tap on one asks again.
    val dropStaleUndo = remember(toasts, vm) {
        {
            for (index in toasts.shown.indices) {
                val shown = toasts.shown[index]
                val mark = shown.action?.let { undoMarks[it] }
                if (mark != null && !vm.edits.isLast(mark.edit)) toasts.shown[index] = shown.copy(action = null, lastChange = false)
            }
        }
    }
    LaunchedEffect(vm, dropStaleUndo) { vm.edits.last.collect { dropStaleUndo() } }
    // A message's Undo, or none when its change is already not the last. The change is [edit], or the
    // one whose own callback is showing the message. Otherwise a page has sent its change and said so
    // in one go, in either order: the last one sent by the end of this turn.
    val undoOf = remember(vm, undoLabel, scope, dropStaleUndo) {
        { edit: Long? ->
            val known = edit ?: vm.edits.reporting
            if (known != null && !vm.edits.isLast(known)) null
            else {
                val mark = UndoMark(known ?: vm.edits.last.value.edit)
                if (known == null) scope.launch { mark.edit = vm.edits.last.value.edit; dropStaleUndo() }
                ToastAction(undoLabel, undo = true) { if (vm.edits.isLast(mark.edit)) vm.undo() }.also { undoMarks[it] = mark }
            }
        }
    }
    // A message above the tab bar, with Undo for the change it's about when asked.
    val toast = remember(toasts, undoOf) {
        { message: String, undo: Boolean ->
            val action = if (undo) undoOf(null) else null
            toasts.show(message, action, lastChange = action != null)
        }
    }
    LaunchedEffect(state.exported) { if (state.exported) { vm.exportSaid(); toast(context.getString(R.string.backup_exported), false) } }
    // An import added transactions: said with Undo, and with those still without a category offered to the assistant.
    val categorizeLabel = stringResource(R.string.assistant_categorize)
    val importSaid = remember(toasts, scope, undoOf, vm, askAssistant, categorizeLabel) {
        { before: JSONObject?, after: JSONObject?, fromBank: Boolean ->
            // The import is the change whose callback this is called from. The message comes later, once
            // the budgets are compared, and its Undo is still about the import.
            val edit = vm.edits.reporting ?: vm.edits.last.value.edit
            if (before != null && after != null) scope.launch {
                // Two budgets are compared, off the main thread.
                val imported = withContext(Dispatchers.Default) { AssistantStart.uncategorized(before, after) }
                if (imported.added > 0) {
                    val message = Words.count(if (fromBank) R.plurals.bank_sync_imported_review else R.plurals.bank_imported_review, imported.added.toLong())
                    val undo = undoOf(edit)
                    if (imported.ids.isEmpty()) toasts.show(message, undo, lastChange = undo != null)
                    // With Undo beside the words and the offer on a line of its own.
                    else toasts.show(message, undo, ToastAction(categorizeLabel) { askAssistant.request(AssistantStart.categorize(imported), imported.ids) }, lastChange = undo != null)
                }
            }
            Unit
        }
    }
    // An investment account's card opens where this device connects to its broker (InvestmentsScreen.kt).
    // A positions file or a typed value keeps one up to date too: their sheets are held here (HoldingsSetup.kt).
    val holdingsSetup = rememberHoldingsSetup()
    val investmentActions = remember(holdingsSetup) { InvestmentActions(connection = { openPage("Interactive Brokers") }, setup = holdingsSetup, holdings = { holdingsFor = it }) }
    // Its accounts sync by themselves once a day when the app opens, where this device has the token.
    DailyIbkrSync(budget, vm, toast)
    if (budget != null && !state.loading) WarmPages(vm, budget, state.summary, state.month,
        tab, registerOpen = tab == 1 && accountFilter.isEmpty() && categoryFilter.isEmpty())
    // The check-in's step left for a form (add, import, reconcile) or the transactions waiting for a category:
    // when that form closes, or the register is left, the check-in comes back for the next step.
    var editorBefore by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(editor) {
        if (editor == null && editorBefore != null) guide.backToCheckin("add", "import", "reconcile")
        editorBefore = editor
    }
    val categorizing = tab == 1 && categoryFilter == "__none"
    var wasCategorizing by remember { mutableStateOf(false) }
    LaunchedEffect(categorizing) {
        if (!categorizing && wasCategorizing) guide.backToCheckin("categorize")
        wasCategorizing = categorizing
    }
    CompositionLocalProvider(LocalToast provides toast, LocalToasts provides toasts, LocalLoanActions provides loanActions, LocalInvestmentActions provides investmentActions,
        LocalSplitList provides splitList, LocalAssistantAsk provides askAssistant, LocalPageAnchor provides pageAnchor,
        LocalImportSaid provides importSaid, LocalTour provides tour, LocalGuide provides guide, LocalGuideAct provides guideActs) {
    Box(Modifier.fillMaxSize().background(ur.bg)) {
    // The app's own screen: the whole window, or its start side while the assistant shares it. Under the
    // assistant on a phone it's out of a screen reader's way, as a page under a sheet is. Only its own
    // lists fold the add button: scrolling the assistant beside it leaves the button as it is.
    Box(Modifier.align(Alignment.TopStart).fillMaxHeight().then(if (appWidth != null) Modifier.width(appWidth) else Modifier.fillMaxWidth())
        .then(if (assistant && !assistantBeside && budget != null) Modifier.clearAndSetSemantics { } else Modifier).nestedScroll(scrollWatcher)) {
    ProvideAppSide(appWidth) {
    Box(Modifier.fillMaxSize()) {
        // The page, its add button and messages. On a large screen they keep a readable width, centred
        // beside the rail; on a phone the width is never reached and the page fills the screen as before.
        Box(Modifier.fillMaxSize().then(if (rail) Modifier.windowInsetsPadding(RailInsets.only(WindowInsetsSides.Start)).padding(start = RailRoom) else Modifier),
            contentAlignment = if (hingeRoom != null) Alignment.TopStart else Alignment.TopCenter) {
        // A page that doesn't split leaves the hinge's far side to what's opened from it.
        if (hingeRoom != null && hinge != null && splitList == null && budget != null && !state.loading) Box(Modifier.fillMaxSize().padding(start = hinge.end - pageStart)) {
            FoldSideHint()
        }
        Box(Modifier.widthIn(max = pageWidth).fillMaxSize()) {
        // The page alone, drawn again for the messages over it to blur (not the add button or the messages themselves).
        Box(Modifier.fillMaxSize().toastBackdrop(toastBackdrop)) {
        when {
            state.loading -> DelayedSpinner(Modifier.fillMaxSize())
            morePage == "Account & sync" && budget == null -> GlassTop(Modifier.fillMaxSize(), top = {
                PhoneTopBar(pageTitle("Account & sync"), onBack = { morePage = ""; tab = 0 })
            }) { CloudScreen(vm) { morePage = "Budget library" } }
            morePage == "Budget library" && budget == null -> GlassTop(Modifier.fillMaxSize(), top = {
                PhoneTopBar(pageTitle("Budget library"), onBack = { morePage = ""; tab = 0 })
            }) { LibraryScreen(null, vm, importFile, exportFile) }
            // Below the status bar; the welcome page's own padding then has no inset left to add.
            budget == null -> Column(Modifier.fillMaxSize().statusBarsPadding()) {
                // A quiet way to the budgets this device has (kept copies, the trash, ones in the
                // account), at the top's far end, lined up with the page: not a title over it.
                Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp), horizontalArrangement = Arrangement.End) {
                    TextButton({ morePage = "Budget library" }) {
                        Icon(Icons.Outlined.FolderOpen, null, Modifier.size(18.dp))
                        Spacer(Modifier.width(6.dp))
                        Text(stringResource(R.string.page_library))
                    }
                    // Search UrBudget: settings, Learn and the budgets, before there's a budget.
                    SearchLauncher()
                }
                WelcomeScreen(state.busy, { made ->
                if (vm.hasExport()) pendingCreate = made else vm.createBudget(made.name, made.currency, made.sample, template = made.template)
            }, importFile, if (vm.hasExport()) exportFile else null, if (state.recoveryAvailable) ({ confirmRestore = true }) else null) { tab = 4; morePage = "Account & sync" }
            }
            // Each page's list scrolls under the bar, which turns to glass over it. Bank messages has screens of its own inside and keeps below the bar.
            tab == 4 && morePage.isNotEmpty() -> pageStates.SaveableStateProvider("page:$morePage") { GlassTop(Modifier.fillMaxSize(), padded = morePage == "Bank messages", top = {
                PhoneTopBar(pageTitle(morePage), budget.text("name"), onBack = ::closePage, actions = common)
            }) {
                Box(Modifier.fillMaxSize()) {
                    when (morePage) {
                        "Account & sync" -> CloudScreen(vm) { openChildPage("Budget library") }
                        "Bank connections" -> BankConnectionsScreen(budget, vm)
                        "Investments" -> InvestmentsPage(budget) { openChildPage("Interactive Brokers") }
                        "Interactive Brokers" -> IbkrScreen(budget, vm)
                        "Bank messages" -> SmsImportScreen(budget, vm, setDockHidden = { dockHidden = it }, decline = ::closePage)
                        LEARN_PAGE -> LearnPage(isPracticeBudget(budget), openLesson = { guide.openLearn(it) }, practice = { practiceFrom(null) },
                            leavePractice = { vm.leavePractice() }, checkin = { guide.checkin = true }, tour = ::showAround,
                            guideSite = { vm.service("account_open", JSONObject().put("next", GUIDE_PATH)) })
                        "Budget library" -> LibraryScreen(budget, vm, importFile, exportFile)
                        "Widgets" -> WidgetSettingsScreen()
                        else -> MoreScreen(morePage, ::openChildPage, budget, vm, importFile, exportFile,
                            if (state.recoveryAvailable) ({ confirmRestore = true }) else null) { kind, item -> openEditor(kind, item) }
                    }
                }
            } }
            // An investment account's page in its register's place (HoldingsScreen.kt): it comes in from the
            // end over the register and goes back the same way, and the register keeps its own place meanwhile.
            else -> {
                val holdingsId = accountFilter.takeIf { holdingsOpen && budget.row("accounts", it) != null }
                if (holdingsOpen && holdingsId == null) LaunchedEffect(Unit) { holdingsFor = "" }
                val ltr = androidx.compose.ui.platform.LocalLayoutDirection.current == androidx.compose.ui.unit.LayoutDirection.Ltr
                AnimatedContent(holdingsId, Modifier.fillMaxSize(), transitionSpec = {
                    // Opening moves on toward the end side, closing back toward the start.
                    val way = (if (targetState != null) 1 else -1) * (if (ltr) 1 else -1)
                    val glide = tween<androidx.compose.ui.unit.IntOffset>(320, easing = androidx.compose.animation.core.FastOutSlowInEasing)
                    (slideInHorizontally(glide) { it * way / 6 } + fadeIn(tween(220, delayMillis = 40))) togetherWith
                        (slideOutHorizontally(glide) { -it * way / 12 } + fadeOut(tween(160)))
                }, label = "holdings page") { openId ->
                val account = openId?.let { budget.row("accounts", it) }
                if (account != null) pageStates.SaveableStateProvider("holdings:$openId") {
                    HoldingsScreen(account, budget, vm, onBack = { holdingsFor = "" }, bar = common)
                }
            else pageStates.SaveableStateProvider(if (tab == 1) "register:$accountFilter|$categoryFilter|$subcategoryFilter|$rangeFrom|$rangeThrough|$rangeSearch|${if (handoff != null) "search:$handoffKey" else ""}" else "tab:$tab") {
            // Search's temporary register view keeps nothing in saved state: no text or ids in a Bundle.
            androidx.compose.runtime.CompositionLocalProvider(androidx.compose.runtime.saveable.LocalSaveableStateRegistry provides
                if (tab == 1 && handoff != null) null else androidx.compose.runtime.saveable.LocalSaveableStateRegistry.current) {
                when (tab) {
                0 -> BudgetScreen(budget, state.summary, state.month, vm::selectMonth, vm, common,
                    onTransactions = { target -> openRegister(target, 0) },
                    onPayCard = { card -> openEditor("cardPayment", JSONObject().put("id", card)) }, addAccount = { openEditor("account") }, showing = showing,
                    request = budgetRequest)
                1 -> TransactionsScreen(budget, state.summary, accountFilter, categoryFilter, subcategoryFilter = subcategoryFilter,
                    onBack = when {
                        returnTab >= 0 -> ({ leaveForm { closeRegister() } })
                        accountFilter.isNotEmpty() -> ({ leaveForm { accountFilter = ""; tab = 2 } })
                        categoryFilter.isNotEmpty() -> ({ leaveForm { categoryFilter = ""; tab = 0 } })
                        else -> null
                    }, initialFrom = rangeFrom, initialThrough = rangeThrough, initialSearch = rangeSearch, payCard = { card -> openEditor("cardPayment", JSONObject().put("id", card)) }, edit = { openEditor("transaction", it) }, add = { openEditor("transaction") }, addAccount = { openEditor("account") },
                    editAccount = { openEditor("account", it) }, reconcile = { openEditor("reconcile", it) },
                    editSchedule = { openEditor("schedule", it) }, vm = vm, bar = common, setDockHidden = { dockHidden = it },
                    openAccount = { id -> accountFilter = id; categoryFilter = ""; rangeFrom = ""; rangeThrough = "" },
                    openId = if (formOpenBeside) selected?.text("id") else null,
                    // An assistant card's transactions are shown in the whole register, where every one of them is.
                    showing = showing?.takeIf { accountFilter.isEmpty() && categoryFilter.isEmpty() && rangeFrom.isEmpty() && rangeThrough.isEmpty() && rangeSearch.isEmpty() },
                    handoff = handoff)
                2 -> AccountsScreen(budget, state.summary, open = { account -> accountFilter = account.text("id"); categoryFilter = ""; tab = 1 },
                    edit = { openEditor("account", it) }, reconcile = { openEditor("reconcile", it) }, add = { openEditor("account") },
                    vm = vm, bar = common)
                else -> ReportsScreen(budget, state.reports, state.summary, state.month, vm::selectMonth, vm, common,
                    openRegister = { target -> openRegister(target, 3) },
                    setUpHoldings = { account -> if (account.isEmpty()) openPage("Investments") else holdingsSetup.choose(account) },
                    editing = editor != null, returned = reportsReturns, request = reportRequest) { openEditor("transaction", it) }
            } } }
            }
            }
        }
        }
        // The form beside the register, over the pane the register leaves for it. It's here, not in the
        // register, so a change of the register's filter can't reset what's being typed.
        if (formOpenBeside && budget != null && splitList != null) {
            Box(Modifier.fillMaxSize().padding(start = splitList.detailStart)) { transactionForm(budget, state.summary, besideList) }
        }
        // Over the page: above the dock on a phone, at the foot of the page beside the rail (or in the
        // rail itself, where it's tall enough). Beside a hinge they keep to the dock's side of it, clear
        // of whatever is open on the other.
        val dockSide = if (hingeRoom != null) Modifier.width(hingeRoom) else Modifier.fillMaxWidth()
        // Messages stand just above the dock (whose top is 76dp up), and the add button rises over them.
        val toastFloor = if (rail) 16.dp else 84.dp
        val addRise by animateDpAsState(if (toasts.height > 0.dp) toasts.height + toastFloor + 10.dp - (if (rail) 16.dp else 92.dp) else 0.dp,
            spring(dampingRatio = 0.82f, stiffness = Spring.StiffnessMediumLow), label = "add button")
        if (budget != null) {
            val showAdd = tab in 0..2 && morePage.isEmpty() && !dockHidden && !state.loading && !formOpenBeside && !railAdd && !holdingsOpen && canAddTransaction
            Box(Modifier.align(Alignment.BottomStart).then(dockSide), contentAlignment = Alignment.BottomEnd) {
                AnimatedVisibility(showAdd, Modifier.navigationBarsPadding().padding(end = 16.dp, bottom = (if (rail) 16.dp else 92.dp) + addRise),
                    enter = fadeIn() + scaleIn(initialScale = .8f), exit = fadeOut() + scaleOut(targetScale = .8f)) {
                    AddButton(addExpanded, Modifier.tourTarget(TourStops.ADD)) { openEditor("transaction") }
                }
            }
        }
        Box(Modifier.align(Alignment.BottomStart).then(dockSide), contentAlignment = Alignment.BottomCenter) {
        ToastHost(toasts, Modifier.navigationBarsPadding().padding(bottom = toastFloor).padding(horizontal = 12.dp).widthIn(max = 560.dp), toastBackdrop)
        }
        } }
        BusyBar(vm, Modifier.align(Alignment.TopCenter))
        // The rail stays while a list selects or the SMS review shows its own bar: those sit at the
        // foot of the page, clear of it, where on a phone they'd take the dock's place.
        if (rail) {
            // Half open on a table the rail sits on the flat half, below the fold, if it fits there.
            val onTable = table != null && windowHeight() - table >= 360.dp
            Box(Modifier.fillMaxSize().padding(top = if (onTable) table!! else 0.dp)) {
                TabRail(if (tab == 4) 4 else tab, ::openTab, Modifier.align(Alignment.CenterStart)
                    .windowInsetsPadding(RailInsets.only(WindowInsetsSides.Start + (if (onTable) WindowInsetsSides.Bottom else WindowInsetsSides.Vertical))).padding(start = RailMargin),
                    add = if (railAdd && !state.loading && canAddTransaction) ({ openEditor("transaction") }) else null)
            }
        }
        // Beside a hinge the dock spans only the start side, the phone it makes.
        else if (budget != null) AnimatedVisibility(!dockHidden, Modifier.align(Alignment.BottomStart).then(if (hingeRoom != null) Modifier.width(hingeRoom) else Modifier),
            enter = slideInVertically { it } + fadeIn(), exit = slideOutVertically { it } + fadeOut()) {
            TabDock(if (tab == 4) 4 else tab, ::openTab)
        }
    }
    }
    }
        // A page's tour, over everything on the app's side while it shows, on the page it's of.
        val tourPage = when (tab) { 0 -> PageHelp.BUDGET; 1 -> PageHelp.TRANSACTIONS; 2 -> PageHelp.ACCOUNTS; 3 -> PageHelp.REPORTS; else -> null }
        if (tour.active && tour.page == tourPage && morePage.isEmpty() && budget != null && !state.loading) TourOverlay(tour)
        // On a phone the assistant rises over a dimmed page; beside the app on a large screen both stay in use.
        AnimatedVisibility(assistant && budget != null && !assistantBeside, enter = fadeIn(tween(180)), exit = fadeOut(tween(180))) {
            // Named for what a tap on it does, as the scrim of a sheet is.
            val closeLabel = stringResource(R.string.assistant_close)
            Box(Modifier.fillMaxSize().background(ur.scrim).clickable(remember { MutableInteractionSource() }, null, onClickLabel = closeLabel) { assistant = false }
                .semantics { contentDescription = closeLabel })
        }
        val assistantDrag = rememberPanelDrag(assistant) { assistant = false }
        // One assistant, wherever it stands: folding moves it between the side and the phone's panel
        // with what's being typed in it.
        // Whether the panel is over the app or beside it, and where a card's Show leads, as they are when asked.
        val covering by rememberUpdatedState(!assistantBeside)
        val showTarget by rememberUpdatedState<(AssistantShow) -> Unit> { show(it) }
        val assistantPanel = remember {
            movableContentOf { importing: JSONObject?, fix: (JSONObject) -> Unit, place: AssistantPlace, drag: Modifier ->
                AssistantScreen(vm, onClose = { assistant = false }, importing = importing, applyFix = fix, place = place, dragArea = drag,
                    covers = { covering }, show = { showTarget(it) })
            }
        }
        // On a large screen the assistant stands at the window's end, full height, as a screen of its own
        // beside the app (the end side, when a hinge splits the screen).
        if (fullWide) AnimatedVisibility(assistant && budget != null, Modifier.align(Alignment.CenterEnd), enter = panelEnter(), exit = panelExit()) {
            Box(Modifier.windowInsetsPadding(RailInsets).padding(PanelMargin).width(assistantWidth).fillMaxHeight()
                .floatingPanel(ur.surface, ur.dark, ur.border).padding(top = 6.dp)) {
                assistantPanel(importScreen, ::applyFix, assistantPlace, Modifier)
            }
        }
        else AnimatedVisibility(assistant && budget != null, Modifier.align(Alignment.BottomCenter),
            enter = slideInVertically(tween(260)) { it }, exit = slideOutVertically(tween(220)) { it }) {
            Column(Modifier.panelDrag(assistantDrag).fillMaxWidth().fillMaxHeight(.94f).clip(RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)).background(ur.surface)
                .then(if (ur.dark) Modifier.border(1.dp, ur.border, RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)) else Modifier)
                .clickable(remember { MutableInteractionSource() }, null) {}) {
                Box(Modifier.fillMaxWidth().then(assistantDrag.dragArea).padding(top = 8.dp, bottom = 4.dp), contentAlignment = Alignment.Center) {
                    Box(Modifier.size(36.dp, 5.dp).clip(CircleShape).background(ur.borderStrong))
                }
                Box(Modifier.weight(1f).navigationBarsPadding()) {
                    assistantPanel(importScreen, ::applyFix, assistantPlace, assistantDrag.dragArea)
                }
            }
        }
    }
    // What the app opens keeps to its own screen while the assistant shares the window.
    ProvideAppSide(appWidth) {
    if (drawer && budget != null) MoreDrawer(budget, { drawer = false }, ::openPage, { openEditor("bankImport"); drawer = false },
        { openEditor("ynabImport"); drawer = false })
    // A positions file being looked over, or a value being typed, for an investment account. A file
    // the app can't read goes to the assistant, attached to its next message with what to do with it.
    if (budget != null) HoldingsSetupDialogs(holdingsSetup, budget, vm, broker = { openPage("Interactive Brokers") },
        ask = { uri, request -> assistantController.handOver(request); assistantController.attach(context, uri); assistant = true })
    if (budget != null) when (editor) {
        // Over the screen, unless it opened beside the register (above).
        "transaction" -> if (!formBeside) transactionForm(budget, state.summary, if (formAtSide) FormHost.Side else FormHost.Screen)
        "cardPayment" -> selected?.let { CardPaymentSheet(it.text("id"), budget, state.summary, vm, addAccount = { openEditor("account") }) { editor = null } }
        "account" -> AccountDialog(selected, budget, vm, fromGuide = editorFromGuide) { editor = null }
        // A loan's details are in its account form; its payment and planner need them saved.
        "loanDetails" -> selected?.let { budget.row("accounts", it.text("id")) }?.let { AccountDialog(it, budget, vm, focusLoan = true) { editor = null } }
            ?: LaunchedEffect(Unit) { editor = null }
        "loanPayment", "loanPlanner", "loanPlan" -> selected?.let { budget.row("accounts", it.text("id")) }?.let { account ->
            val terms = remember(budget, account) { budget.rows("loans").firstOrNull { it.text("accountId") == account.text("id") } }
            if (terms == null) LaunchedEffect(Unit) { editor = null }
            else if (editor == "loanPayment") LoanPaymentSheet(account, terms, budget, state.summary, vm) { editor = null }
            else if (editor == "loanPlan") LoanPlanSheet(account, budget, vm, planSeed) { editor = null }
            // "Use as my plan" and "Edit plan" open the plan in the planner's place; "Compare debts" the comparison.
            else LoanPlannerSheet(account, terms, budget, state.summary, vm, setup = { seed -> planSeed = seed; editor = "loanPlan" },
                compare = { editor = "loanCompare" }) { editor = null }
        }
        "loanCompare" -> LoanCompareSheet(budget, vm, open = { id -> budget.row("accounts", id)?.let { selected = it; planSeed = LoanPlanSeed(); editor = "loanPlan" } }) { editor = null }
        "loanReshape" -> reshaping?.let { (transaction, loan) -> LoanReshapeSheet(transaction, loan, budget, state.summary, vm) { editor = null; reshaping = null } }
            ?: LaunchedEffect(Unit) { editor = null }
        "reconcile" -> selected?.let { ReconcileDialog(it, budget, state.summary, vm) { editor = null } }
        "schedule" -> ScheduleDialog(selected, budget, vm) { editor = null }
        "payee" -> PayeeDialog(selected, budget, vm) { editor = null }
        "rule" -> RuleDialog(selected, budget, vm) { editor = null }
        // Hidden while the assistant is open over it on a phone; beside it on a large screen, the two in
        // view at once. A PDF statement goes to the assistant, attached to its next message.
        "bankImport" -> bankImport?.let { draft ->
            if (!assistant || assistantBeside) BankImportDialog(budget, vm, draft, { change -> bankImport = bankImport?.let(change) },
                askAssistant = { uri -> assistantController.attach(context, uri); editor = null; bankImport = null; assistant = true },
                fixWithAssistant = { assistantController.prefill(fixImportText); assistant = true }) { editor = null; bankImport = null }
        }
        "ynabImport" -> YnabImportDialog(budget, vm) { editor = null }
    }
    // Back from one of search's results: search again, as it was, over the place it was opened from.
    // Made again with each result opened, so it comes before the page's own Back (but after a form's).
    key(returnKey) {
        BackHandler(search?.returning == true && searchOrigin != null && editor == null && !drawer && guide.learn == null && guide.help == null) {
            searchOrigin?.let(::goBackTo)
            searchOrigin = null; searchLanding = null
            search?.comeBack()
        }
    }
    // Learning the method, part two (LearnViews.kt): Learn, a page's help and the weekly check-in, over the app.
    if (budget != null) CompositionLocalProvider(LocalGuide provides guide, LocalGuideAct provides guideActs) {
        guide.help?.let { page ->
            // The tour is offered when any of its stops is on screen now; Budget's goes to its top first, so it always is.
            val learned = rememberLearn()?.firstOrNull()
            val stops = learned?.tour(page)?.stops.orEmpty()
            val tourHere = page == PageHelp.BUDGET || remember(stops) { tour.onScreen(stops, tourTop).isNotEmpty() }
            PageHelpSheet(page, if (tourHere) ({ guide.help = null; tour.request(page, stops) }) else null,
                openLesson = { lesson -> guide.help = null; guide.openLearn(lesson) }) { guide.help = null }
        }
        // A step's button goes where it says, and the check-in comes back once that's done (backToCheckin).
        if (guide.checkin) CheckinSheet(budget, vm, act = { step, action ->
            guide.checkin = false
            guide.checkinFlow = action.kind
            guideAct(GuideAct(action.kind, step.categoryId, step.accountId))
        }) { guide.checkin = false; guide.checkinFlow = null }
        // A lesson opens in the player over what's showing; Learn itself (its list, its glossary) is a page of More.
        guide.learn?.let { start ->
            if (start.isEmpty()) LaunchedEffect(Unit) { guide.learn = null; openPage(LEARN_PAGE) }
            else LearnScreen(start, budget.text("currency"), practice = ::practiceFrom, showAround = ::showAround, startTryIt = guide.learnTryIt,
                preview = guide.learnPreview) { guide.learn = null; guide.learnPreview = false }
        }
    }
    }
    afterForm?.let { then ->
        AlertDialog(onDismissRequest = { afterForm = null }, title = { Text(stringResource(R.string.transaction_unsaved_title)) },
            text = { Text(stringResource(R.string.transaction_unsaved_message)) },
            confirmButton = { TextButton({ afterForm = null; paneForm.discard(); editor = null; then() }) { Text(stringResource(R.string.transaction_unsaved_discard), color = ur.negative) } },
            dismissButton = { TextButton({ afterForm = null }) { Text(stringResource(R.string.transaction_unsaved_keep)) } }, containerColor = ur.surface)
    }
    // Brief 01: a change that needs the person's approval, over everything; "Move to the new sync"
    // opens Account & sync, where the move asks for its own consent.
    val review by vm.review.collectAsStateWithLifecycle()
    review?.let { pending ->
        EditReviewDialog(pending) { answer ->
            vm.answerReview(answer)
            if (answer == ReviewAnswer.MOVE) openPage("Account & sync")
        }
    }
    // Later at a review saved nothing: said so, with the change kept for Try again (brief 01 wave 3).
    LaunchedEffect(vm, toasts) {
        vm.notSaved.collect { number ->
            toasts.show(context.getString(R.string.review_not_saved), ToastAction(context.getString(R.string.page_try_again)) { vm.tryAgain(number) })
        }
    }
    val error = state.error ?: fileError ?: state.exportFailure
    if (error != null) AlertDialog(onDismissRequest = { vm.dismissError(); fileError = null }, title = { Text(stringResource(R.string.error_title)) },
        text = { Text(error) }, confirmButton = { TextButton({ vm.dismissError(); fileError = null }) { Text(stringResource(R.string.common_ok)) } }, containerColor = ur.surface)
    if (pendingImport != null) AlertDialog(onDismissRequest = { pendingImport = null }, title = { Text(stringResource(R.string.import_replace_title)) },
        text = { Text(stringResource(R.string.import_replace_message)) },
        confirmButton = { TextButton({ pendingImport?.let { vm.importBudget(it) }; pendingImport = null }) { Text(stringResource(R.string.import_backup_action)) } },
        dismissButton = { TextButton({ pendingImport = null }) { Text(stringResource(R.string.common_cancel)) } }, containerColor = ur.surface)
    if (confirmRestore) AlertDialog(onDismissRequest = { confirmRestore = false }, title = { Text(stringResource(R.string.restore_previous_title)) },
        text = { Text(stringResource(R.string.restore_previous_message)) },
        confirmButton = { TextButton({ vm.restorePreviousBudget(); confirmRestore = false }) { Text(stringResource(R.string.common_restore)) } }, dismissButton = { TextButton({ confirmRestore = false }) { Text(stringResource(R.string.common_cancel)) } },
        containerColor = ur.surface)
    if (pendingCreate != null) AlertDialog(onDismissRequest = { pendingCreate = null }, title = { Text(stringResource(R.string.create_replace_title)) },
        text = { Text(stringResource(R.string.create_replace_message)) },
        confirmButton = { TextButton({ pendingCreate?.let { vm.createBudget(it.name, it.currency, it.sample, template = it.template) }; pendingCreate = null }) { Text(stringResource(R.string.create_budget_action)) } },
        dismissButton = { TextButton({ pendingCreate = null }) { Text(stringResource(R.string.common_cancel)) } }, containerColor = ur.surface)
    }
}

/** The tab bar floats over the bottom of the page as frosted glass, and the lists scroll on under it. */
@Composable
private fun TabDock(tab: Int, onTab: (Int) -> Unit) {
    val shape = RoundedCornerShape(32.dp)
    Row(Modifier.navigationBarsPadding().padding(start = 12.dp, end = 12.dp, bottom = 10.dp).fillMaxWidth().height(66.dp)
        .floating(shape, ur.dark, ur.border).clip(shape).background(ur.glass).border(0.5.dp, ur.border, shape).padding(5.dp)) {
        tabs.indices.forEach { index -> TabButton(index, index == tab, onTab, Modifier.weight(if (index == 1) 1.35f else 1f).fillMaxHeight()) }
    }
}

/**
 * On a large screen the tabs stand in a rail at the window's start, in the dock's frosted glass. With
 * [add], "+ Transaction" heads it as a round button in the accent, as Material's rail carries its action.
 */
@Composable
private fun TabRail(tab: Int, onTab: (Int) -> Unit, modifier: Modifier, add: (() -> Unit)? = null) {
    val shape = RoundedCornerShape(28.dp)
    Column(modifier.width(RailWidth).floating(shape, ur.dark, ur.border).clip(shape).background(ur.glass).border(0.5.dp, ur.border, shape).padding(4.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        AnimatedVisibility(add != null, enter = fadeIn() + expandVertically(), exit = fadeOut() + shrinkVertically()) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                val label = stringResource(R.string.transaction_add)
                Box(Modifier.padding(top = 6.dp).size(50.dp).tourTarget(TourStops.ADD).clip(RoundedCornerShape(17.dp)).background(ur.accent).testTag("rail-add")
                    .clickable(role = Role.Button, onClickLabel = label) { add?.invoke() }, contentAlignment = Alignment.Center) {
                    Icon(Icons.Outlined.Add, label, Modifier.size(26.dp), tint = if (ur.dark) ur.bg else androidx.compose.ui.graphics.Color.White)
                }
                HorizontalDivider(Modifier.padding(top = 10.dp, bottom = 4.dp).width(32.dp), thickness = 0.5.dp, color = ur.borderStrong)
            }
        }
        tabs.indices.forEach { index -> TabButton(index, index == tab, onTab, Modifier.fillMaxWidth().height(58.dp), compact = true) }
    }
}

/**
 * A tab of the dock or the rail. Both can be narrow with larger text or a long translated label.
 */
@Composable
private fun TabButton(index: Int, active: Boolean, onTab: (Int) -> Unit, modifier: Modifier, compact: Boolean = false) {
    val (labelId, icon) = tabs[index]
    val label = stringResource(labelId)
    val tint = if (active) ur.accent else ur.text
    Column(modifier.clip(RoundedCornerShape(if (compact) 22.dp else 28.dp)).testTag("tab:$index")
        .background(if (active) ur.tabActive else androidx.compose.ui.graphics.Color.Transparent)
        .clickable(role = Role.Tab, onClickLabel = label) { onTab(index) },
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
        Icon(icon, null, Modifier.size(22.dp), tint = tint)
        val size = if (compact) 11.sp else 11.5.sp
        androidx.compose.foundation.text.BasicText(label, Modifier.padding(horizontal = 2.dp),
            style = androidx.compose.ui.text.TextStyle(color = tint, fontWeight = FontWeight.SemiBold, fontSize = size),
            maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
            autoSize = androidx.compose.foundation.text.TextAutoSize.StepBased(minFontSize = 8.5.sp, maxFontSize = size, stepSize = .5.sp))
    }
}

/**
 * Works the main pages out ahead, a moment after the app (or the budget, or its month) settles, so
 * opening one shows its content at once: Reports' overview, Accounts, the whole register's first view
 * and the budget's months either side of the one shown. A page that's open isn't worked out ahead:
 * it does its own work.
 */
@Composable
private fun WarmPages(vm: BudgetViewModel, budget: JSONObject, summary: JSONObject?, month: String, tab: Int, registerOpen: Boolean) {
    val language = languageKey()
    LaunchedEffect(budget, month, language, tab == 3) { warmReportsOverview(vm, budget, month, language, open = tab == 3) }
    LaunchedEffect(budget, summary, language, tab == 2) { if (tab != 2) warmAccounts(vm, budget, summary, language) }
    LaunchedEffect(budget, language, registerOpen) { if (!registerOpen) warmRegister(vm, budget, language) }
    LaunchedEffect(budget, summary, month, language, tab == 0) { warmBudgetMonths(vm, budget, summary, month, language, open = tab == 0) }
}

/** "+ Transaction" floats above the tab bar, and shrinks to its plus while a list scrolls down. */
@Composable
private fun AddButton(expanded: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val shape = RoundedCornerShape(26.dp)
    Row(modifier.height(52.dp).floating(shape, ur.dark, ur.borderStrong).clip(shape).background(ur.glass).border(0.5.dp, ur.border, shape).testTag("tx-add")
        .clickable(role = Role.Button, onClickLabel = stringResource(R.string.transaction_add), onClick = onClick).animateContentSize()
        .padding(horizontal = if (expanded) 20.dp else 14.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(Icons.Outlined.Add, stringResource(R.string.transaction_add), Modifier.size(24.dp), tint = ur.text)
        if (expanded) { Spacer(Modifier.width(8.dp)); Text(stringResource(R.string.transaction_add_short), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = ur.text) }
    }
}

/**
 * A thin bar while an edit is being saved; it reads the busy flag itself. Most saves are done in a
 * moment, so only one that takes a while shows it: a run of quick edits never flickers the bar.
 */
@Composable
private fun BusyBar(vm: BudgetViewModel, modifier: Modifier) {
    // Not while the budget first loads: the page's spinner says that, and one indicator is enough.
    val flow = remember(vm) { vm.state.map { it.busy && !it.loading }.distinctUntilChanged() }
    val busy by flow.collectAsStateWithLifecycle(remember(vm) { vm.state.value.let { it.busy && !it.loading } })
    BusyProgress(busy, modifier.statusBarsPadding().padding(top = 2.dp))
}

/** The ⋯ menu: undo, redo, the budget library and Settings. It follows only the undo, redo and busy flags. */
@Composable
private fun OverflowMenu(vm: BudgetViewModel, sync: Int?, openSync: () -> Unit, library: () -> Unit, assistant: (() -> Unit)? = null, settings: () -> Unit) {
    val state by remember(vm) { vm.state.map { Triple(it.undoAvailable, it.redoAvailable, it.busy) }.distinctUntilChanged() }
        .collectAsStateWithLifecycle(Triple(false, false, false))
    val (undoAvailable, redoAvailable, busy) = state
    var open by remember { mutableStateOf(false) }
    val alert = sync == R.string.sync_status_paused || sync == R.string.sync_status_attention
    Box {
        RoundIconButton(Icons.Outlined.MoreHoriz, stringResource(R.string.common_more_actions), { open = true }, dot = alert)
        UrMenu(open, { open = false }) {
            if (assistant != null) {
                UrMenuItem(text = { Text(stringResource(R.string.assistant_title)) }, leadingIcon = { Icon(Icons.AutoMirrored.Outlined.Chat, null) }, onClick = { assistant(); open = false })
                MenuDivider()
            }
            if (sync != null) {
                val icon = when (sync) {
                    R.string.sync_status_synced -> Icons.Outlined.CloudDone
                    R.string.sync_status_device -> Icons.Outlined.Smartphone
                    R.string.sync_status_waiting -> Icons.Outlined.CloudSync
                    R.string.sync_status_offline, R.string.sync_status_paused -> Icons.Outlined.CloudOff
                    else -> Icons.Outlined.SyncProblem
                }
                UrMenuItem(text = { Text(stringResource(sync)) }, leadingIcon = { Icon(icon, null, tint = if (alert) ur.warning else LocalContentColor.current) },
                    onClick = { openSync(); open = false })
                MenuDivider()
            }
            UrMenuItem(text = { Text(stringResource(R.string.common_undo)) }, leadingIcon = { Icon(Icons.AutoMirrored.Outlined.Undo, null) }, enabled = undoAvailable && !busy,
                onClick = { vm.undo(); open = false })
            UrMenuItem(text = { Text(stringResource(R.string.common_redo)) }, leadingIcon = { Icon(Icons.AutoMirrored.Outlined.Redo, null) }, enabled = redoAvailable && !busy,
                onClick = { vm.redo(); open = false })
            MenuDivider()
            // Hide amounts in the app (AmountPrivacy), from every page with this menu.
            val prefs = LocalPreferences.current
            val hidden = AmountPrivacy.hidden
            UrMenuItem(text = { Text(stringResource(if (hidden) R.string.privacy_show_amounts else R.string.privacy_hide_amounts)) },
                leadingIcon = { Icon(if (hidden) Icons.Outlined.Visibility else Icons.Outlined.VisibilityOff, null) },
                onClick = { prefs.setHideAmounts(!hidden); open = false })
            MenuDivider()
            UrMenuItem(text = { Text(stringResource(R.string.library_budgets)) }, leadingIcon = { Icon(Icons.Outlined.FolderOpen, null) }, onClick = { library(); open = false })
            UrMenuItem(text = { Text(stringResource(R.string.page_settings)) }, leadingIcon = { Icon(Icons.Outlined.Settings, null) }, onClick = { settings(); open = false })
        }
    }
}

/** More: the budget, then every page the tabs don't cover, as a floating panel. */
@Composable
private fun MoreDrawer(budget: JSONObject, close: () -> Unit, open: (String) -> Unit, bankImport: () -> Unit, ynabImport: () -> Unit) {
    UrSheet(close) {
        // A fixed header over the budget's card: More's name, and Search UrBudget at its trailing edge.
        // Search opens over the sheet; closing it leaves the sheet as it was.
        Row(Modifier.fillMaxWidth().padding(start = Gutter, end = 10.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.tab_more), Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.titleLarge, color = ur.text)
            SearchLauncher()
        }
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = Gutter).padding(bottom = 20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(ur.surface2).clickable { open("Budget library") }.padding(14.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(44.dp).clip(RoundedCornerShape(12.dp)).background(ur.accent), contentAlignment = Alignment.Center) {
                    Text(budget.text("name").filter { it.isLetterOrDigit() }.take(2).uppercase().ifEmpty { "UB" }, color = if (ur.dark) ur.bg else androidx.compose.ui.graphics.Color.White,
                        fontWeight = FontWeight.Bold, fontSize = 16.sp)
                }
                Column(Modifier.weight(1f).padding(start = 12.dp)) {
                    Text(budget.text("name"), style = MaterialTheme.typography.titleMedium, color = ur.text)
                    Text(stringResource(R.string.drawer_budget_detail, budget.text("currency")), style = MaterialTheme.typography.bodySmall, color = ur.muted)
                }
                Icon(Icons.Outlined.UnfoldMore, null, tint = ur.muted)
            }
            ListCard {
                morePages.filter { it.key != "Budget library" && it.key != "Settings & data" }.forEachIndexed { index, page ->
                    ListRow(stringResource(page.title), subtitle = stringResource(page.detail), icon = page.icon, onClick = { open(page.key) }, divider = true)
                }
                ListRow(stringResource(R.string.assistant_title), subtitle = stringResource(R.string.drawer_assistant_detail), icon = Icons.AutoMirrored.Outlined.Chat, onClick = { open("Assistant") })
            }
            ListCard {
                ListRow(stringResource(R.string.import_bank_file), subtitle = stringResource(R.string.import_bank_file_detail), icon = Icons.Outlined.FileOpen, onClick = bankImport, divider = true)
                ListRow(stringResource(R.string.import_ynab), subtitle = stringResource(R.string.import_ynab_detail), icon = Icons.Outlined.FileDownload, onClick = ynabImport)
            }
            ListCard { ListRow(stringResource(R.string.page_settings), icon = Icons.Outlined.Settings, iconTint = ur.text2, iconFill = ur.zeroSoft, onClick = { open("Settings & data") }) }
        }
    }
}

/** A budget the welcome screen makes: the sample has no template. */
private data class NewBudget(val name: String, val currency: String, val sample: Boolean, val template: String?)

@Composable
private fun WelcomeScreen(busy: Boolean, create: (NewBudget) -> Unit, importFile: () -> Unit, exportFile: (() -> Unit)?, restore: (() -> Unit)?, signIn: () -> Unit) {
    // A new budget's name starts in the language in use; after that it's the person's data.
    val defaultName = stringResource(R.string.welcome_default_name)
    val sampleName = stringResource(R.string.welcome_sample_name)
    var name by rememberSaveable { mutableStateOf(defaultName) }
    // The device's region suggests the currency, whatever language the app is in.
    var currency by rememberSaveable { mutableStateOf(runCatching { Currency.getInstance(android.content.res.Resources.getSystem().configuration.locales[0]).currencyCode }.getOrDefault("SAR")) }
    var template by rememberSaveable { mutableStateOf(DEFAULT_TEMPLATE) }
    // How budgeting works, from the quiet link under Create my budget; its last card creates the budget.
    var lesson by rememberSaveable { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().background(ur.bg).verticalScroll(rememberScrollState()).statusBarsPadding().navigationBarsPadding().padding(horizontal = 24.dp, vertical = 28.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)) {
        // The app icon's two layers: the mark on the brand purple, as on the home screen. The
        // budget library's link above leaves room enough at the top.
        Box(Modifier.size(64.dp).clip(RoundedCornerShape(18.dp)).background(androidx.compose.ui.graphics.Color(0xFF6D4AE8)), contentAlignment = Alignment.Center) {
            androidx.compose.foundation.Image(androidx.compose.ui.res.painterResource(R.drawable.ic_launcher_foreground), contentDescription = null, modifier = Modifier.fillMaxSize())
        }
        Spacer(Modifier.height(8.dp))
        Text(stringResource(R.string.welcome_title), style = MaterialTheme.typography.displaySmall, color = ur.text)
        Text(stringResource(R.string.welcome_message),
            style = MaterialTheme.typography.bodyLarge, color = ur.text2)
        ListCard {
            Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Field(name, { name = it }, stringResource(R.string.budget_name))
                Choice(stringResource(R.string.budget_currency), currency, remember(languageKey()) { currencyChoices(currency) }, { currency = it })
                TemplateChoice(template) { template = it }
                PrimaryButton(stringResource(R.string.welcome_create), { create(NewBudget(name, currency, false, template)) }, Modifier.fillMaxWidth(), enabled = !busy && name.isNotBlank())
                // A quiet link for anyone who wants the method before starting, its examples in the currency chosen above.
                FirstLessonLink({ lesson = true }, Modifier.align(Alignment.CenterHorizontally))
            }
        }
        ListCard {
            ListRow(stringResource(R.string.welcome_sample), subtitle = stringResource(R.string.welcome_sample_detail), icon = Icons.Outlined.AutoAwesome, onClick = { if (!busy) create(NewBudget(sampleName, currency, true, null)) }, divider = true)
            ListRow(stringResource(R.string.welcome_import), subtitle = stringResource(R.string.welcome_import_detail), icon = Icons.Outlined.FileOpen, onClick = { if (!busy) importFile() }, divider = true)
            ListRow(stringResource(R.string.welcome_sign_in), subtitle = stringResource(R.string.welcome_sign_in_detail), icon = Icons.Outlined.CloudSync, onClick = { if (!busy) signIn() })
        }
        if (exportFile != null || restore != null) ListCard {
            if (exportFile != null) ListRow(stringResource(R.string.welcome_export_recovery), icon = Icons.Outlined.FileUpload, onClick = exportFile, divider = restore != null)
            if (restore != null) ListRow(stringResource(R.string.welcome_restore_previous), icon = Icons.Outlined.Restore, onClick = restore)
        }
    }
    if (lesson) LessonScreen(LessonEnd.Create, currency, close = { lesson = false }, finish = {
        lesson = false
        // Into the create flow as its button would: with the name, currency and template above.
        if (!busy && name.isNotBlank()) create(NewBudget(name, currency, false, template))
    })
}

/** Where sync stands, as the string the menu shows. */
private fun syncState(status: JSONObject?): Int {
    val sync = status?.optJSONObject("sync")
    val report = sync?.optJSONObject("last")
    val rows = report?.optJSONArray("budgets")
    val states = (0 until (rows?.length() ?: 0)).map { rows?.optJSONObject(it)?.optString("state") }
    return when {
        sync?.optBoolean("unlocked") != true && (sync?.optBoolean("enabled") == true || report != null) -> R.string.sync_status_paused
        states.any { it in setOf("conflict", "error", "update_app", "recovery", "subscription_required", "deletion_conflict") } -> R.string.sync_status_attention
        report?.optString("state") == "offline" -> R.string.sync_status_offline
        report?.optString("state") == "waiting" || status?.optBoolean("libraryPending") == true || states.any { it in setOf("waiting", "queued") } -> R.string.sync_status_waiting
        states.any { it in setOf("paused", "locked", "signed_out") } -> R.string.sync_status_paused
        states.any { it == "local_only" } || states.isEmpty() -> R.string.sync_status_device
        report?.optString("state") == "ok" -> R.string.sync_status_synced
        else -> R.string.sync_status_attention
    }
}

/** The open budget's library id, the id the engine's search knows it by (`library_snapshot`'s `activeId`). */
private fun engineBudgetId(): String? =
    runCatching { (NativeServices.call("library_snapshot") as JSONObject).optString("activeId").ifEmpty { null } }.getOrNull()
