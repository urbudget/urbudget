package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.supportsDeposits

import app.urbudget.nativeapp.AccountTypes

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.*
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.*
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.Uncategorized
import app.urbudget.nativeapp.RegisterQueries
import app.urbudget.nativeapp.keepsDeposits
import app.urbudget.nativeapp.search.RegisterHandoff
import app.urbudget.nativeapp.search.RegisterReads
import app.urbudget.nativeapp.search.RegisterReadsHolder
import app.urbudget.nativeapp.AccountView
import app.urbudget.nativeapp.accountView
import app.urbudget.nativeapp.EditorCheckpoint
import app.urbudget.nativeapp.BudgetEditGuard
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.Investments
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.PayeeInfo
import app.urbudget.nativeapp.PayeeChoices
import app.urbudget.nativeapp.SplitIdentity
import app.urbudget.nativeapp.SubcategoryIndex
import app.urbudget.nativeapp.traced
import app.urbudget.nativeapp.payees
import app.urbudget.nativeapp.payeesRead
import app.urbudget.nativeapp.RegisterIndex
import app.urbudget.nativeapp.SubcategoryChoice
import app.urbudget.nativeapp.Reimbursements
import app.urbudget.nativeapp.Fresh
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.PageHelp
import app.urbudget.nativeapp.leavesBudget
import app.urbudget.nativeapp.pageTarget
import app.urbudget.nativeapp.FormTours
import app.urbudget.nativeapp.formTarget
import app.urbudget.nativeapp.isPracticeBudget
import app.urbudget.nativeapp.refundLine
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.SavedViews
import app.urbudget.nativeapp.GuideMemory
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import androidx.compose.ui.res.stringResource
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale
import java.util.UUID
import kotlin.math.abs

/** A cheap description of a lazy list item. Only composed items get display strings. */
private sealed interface RegisterLine

/** The selection's count and total as its bar last showed them, for the bar to keep while it fades away. */
private class LastSelection { var count = 0; var total = 0L }
private class Selection(val ids: Set<String> = emptySet(), val total: Long = 0L, val all: Boolean = false, val unapproved: Boolean = false)

/**
 * What a register is of: an account or a category (or neither, for all of them), and the dates and
 * search it was opened on (a report's figure opens it on its months), in a language, as of a day.
 */
private data class RegisterScope(val account: String, val category: String, val from: String, val through: String, val search: String,
                                 val language: Any?, val today: String)

/** A register's lines, and how many of its transactions wait for approval, worked out together so they change together. */
private class RegisterContent(val lines: List<RegisterLine>, val awaiting: Int, val missing: Boolean = false, val matcher: Boolean = false)

/**
 * What the shared matcher is asked for this register (Request 57): the query's wire form (null with
 * nothing to match: the whole register), the budget revision it reads, and search's handoff: the
 * ids that are the whole membership (an empty set is an empty view), the receipt to focus and its
 * lines. A plain data class of strings, so it keys the page.
 */
internal data class RegisterAsk(
    val query: String? = null, val revision: String = "", val budgetKey: String? = null, val ids: Set<String>? = null,
    val focus: String? = null, val lineKeys: List<String> = emptyList(), val empty: Boolean = false,
)

/** Both background and foreground loads use this key. Only a matcher read uses the
 * engine revision. Local filters, search handoffs and focus still distinguish the choices. */
internal fun registerKeys(budget: JSONObject, filter: RegisterIndex.Filter, ask: RegisterAsk = RegisterAsk()) =
    listOf(budget, filter, if (ask.query == null) ask.copy(revision = "", budgetKey = null) else ask)

/** Where the register keeps its lines, for the last accounts or categories it showed. */
private const val RegisterPage = "register"

/** How many registers' lines are kept: each holds the entries for one snapshot. */
private const val RegisterScopes = 2

/** Which receipts a register lists, with the lines to expand, before they're drawn ([registerPick]). */
internal class RegisterPick(val entries: List<RegisterIndex.Entry>, val lines: Map<String, List<Int>> = emptyMap(), val missing: Boolean = false, val matcher: Boolean = false)

/**
 * Which receipts a register lists (Request 57). Whenever anything is chosen ([RegisterAsk.query]),
 * membership and matched lines are the shared matcher's ([matches] asks it, and its error is the
 * page's), search's focused receipt included: once a search or filter is chosen on it, the register
 * lists what the matcher finds, as any other register does. With nothing chosen it lists every
 * receipt on its account's side, or search's handoff. The register's own index scopes to the
 * account and orders.
 */
internal suspend fun registerPick(index: RegisterIndex, filter: RegisterIndex.Filter, ask: RegisterAsk,
                                  matches: suspend (String) -> RegisterReads.Matches): RegisterPick {
    if (ask.empty) return RegisterPick(emptyList(), matcher = true)
    // A focused receipt gone (or not on this account's side): the missing state, never another row.
    val focused = ask.focus?.let { focus ->
        index.entry(focus)?.takeIf { filter.account.isEmpty() || filter.account in it.accountAmounts } ?: return RegisterPick(emptyList(), missing = true)
    }
    // Membership and matched lines from the shared matcher; the account's side, the order and the drawing stay here.
    ask.query?.let { query ->
        val found = matches(query)
        return RegisterPick(index.select(ask.ids?.let { found.members intersect it } ?: found.members, filter.account, filter.order), found.lines, matcher = true)
    }
    if (focused == null && ask.ids != null) return RegisterPick(index.select(ask.ids, filter.account, filter.order))
    // The whole register (none for an amount that can't be read); a focused receipt is scrolled to, its matched lines expanded.
    val whole = if (filter.invalidAmount) emptyList() else index.select(null, filter.account, filter.order)
    return RegisterPick(whole, focused?.let { mapOf(it.id to ask.lineKeys.mapNotNull { key -> key.substringAfterLast(':').toIntOrNull() }) }.orEmpty())
}

/** The register's lines for [filter], from the snapshot's index (made once for each snapshot, whichever asks first). */
private suspend fun registerContent(vm: BudgetViewModel, budget: JSONObject, filter: RegisterIndex.Filter, today: String, ask: RegisterAsk = RegisterAsk()): RegisterContent {
    val index = vm.pages.updating<RegisterIndex>("registerIndex", budget) { previous ->
        traced("ui.registerIndex") { RegisterIndex.build(budget, reimbursementsOf(vm, budget), needsCategoryLinesOf(vm, budget), previous) }
    }
    val awaiting = index.awaitingApproval(filter.account)
    if (ask.empty) return RegisterContent(emptyList(), awaiting, matcher = true)
    val pick = registerPick(index, filter, ask) { query ->
        val reads = RegisterReadsHolder.of(ask.budgetKey) ?: error(Words[R.string.model_engine_failed])
        withContext(Dispatchers.IO) { reads.matches(ask.revision, JSONObject(query), filter.account, today) }
    }
    if (pick.missing) return RegisterContent(emptyList(), awaiting, missing = true)
    val lines = traced("ui.registerLines") { registerLines(pick.entries, filter.order, filter.account, budget, today, pick.lines, ask.focus) }
    return RegisterContent(lines, awaiting, matcher = pick.matcher)
}

/** What Export asks the engine for, of what the list shows: an account's own transactions, and with a search or a filter on, the lines it leaves ([ids]). */
internal fun exportRequest(account: String, filter: RegisterIndex.Filter, narrowed: Boolean, ids: () -> List<String>): JSONObject {
    val shown = JSONObject()
    if (account.isNotBlank()) shown.put("accountId", account)
    if (narrowed || filter != RegisterIndex.Filter()) shown.put("ids", JSONArray(ids()))
    return shown
}

/**
 * Works the whole register's first view (every account, nothing filtered, newest first) out ahead
 * while another page is open (App.kt), as the register itself keeps it.
 */
internal fun warmRegister(vm: BudgetViewModel, budget: JSONObject, language: Any?) {
    val today = LocalDate.now().toString()
    val filter = RegisterIndex.Filter()
    vm.warm(RegisterPage, RegisterScope("", "", "", "", "", language, today), registerKeys(budget, filter),
        scopes = RegisterScopes, tab = true) { registerContent(vm, budget, filter, today) }
}

/**
 * The register's count of transactions to approve as it's worked out while the register is open, to
 * tell the last of them being approved here from a count that was simply kept from before.
 */
private class ApprovalWatch {
    private var seen: RegisterContent? = null
    private var account: String? = null
    private var count = -1
    /** The lines in which the last approval here was seen, while the notice says so. */
    var approvedIn: RegisterContent? = null
        private set

    fun see(content: RegisterContent?, current: Boolean, account: String) {
        if (content == null || !current || content === seen) return
        val before = if (account == this.account) count else -1
        approvedIn = if (content.awaiting == 0 && (before > 0 || approvedIn != null && before == 0)) content else null
        seen = content; this.account = account; count = content.awaiting
    }
}

/** Of [approving], the ones [lines] still show waiting for approval: approved here, ahead of the save. */
private fun approvedAhead(lines: List<RegisterLine>?, approving: Set<String>): Set<String> =
    if (approving.isEmpty() || lines == null) emptySet() else lines.mapNotNullTo(HashSet()) { line -> (line as? Receipt)?.takeIf { !it.approved && it.id in approving }?.id }

/** [lines] without the transactions in [gone], and without a day's band that's left with none under it. */
private fun withoutApproved(lines: List<RegisterLine>?, gone: Set<String>): List<RegisterLine>? {
    if (lines == null || gone.isEmpty()) return lines
    val kept = lines.filterNot { it is Receipt && it.id in gone }
    return kept.filterIndexed { index, line -> line !is DayLine || kept.getOrNull(index + 1) is Receipt }
}

/**
 * The notice counting transactions to approve. The card stays put as they're approved, so it never
 * blinks: its words roll with the count (up as it falls, down as it rises), and once none are left it
 * turns green with a tick and lets its action go, before the list folds it away.
 */
@Composable
private fun ApprovalNotice(count: Int, action: String, act: () -> Unit, modifier: Modifier) {
    val done = count == 0
    val fill by animateColorAsState(if (done) ur.positiveSoft else ur.accentSoft, tween(280), label = "to approve fill")
    val ink by animateColorAsState(if (done) ur.positive else ur.accent, tween(280), label = "to approve ink")
    // As tall with its action as without, so turning to the tick doesn't move what's under it.
    Row(modifier.fillMaxWidth().defaultMinSize(minHeight = 60.dp).clip(RoundedCornerShape(18.dp)).background(fill)
        .padding(start = 14.dp, end = 8.dp, top = 10.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Crossfade(done, animationSpec = tween(220), label = "to approve icon") { finished ->
            Icon(if (finished) Icons.Outlined.CheckCircle else Icons.Outlined.NewReleases, null, Modifier.size(20.dp), tint = ink)
        }
        Spacer(Modifier.width(10.dp))
        AnimatedContent(count, Modifier.weight(1f), transitionSpec = {
            val falling = targetState < initialState
            ((slideInVertically(tween(240)) { if (falling) it / 2 else -it / 2 } + fadeIn(tween(200))) togetherWith
                (slideOutVertically(tween(240)) { if (falling) -it / 2 else it / 2 } + fadeOut(tween(140)))).using(SizeTransform(clip = false))
        }, contentAlignment = Alignment.CenterStart, label = "to approve count") { shown ->
            Text(if (shown > 0) countText(R.plurals.transactions_to_approve, shown) else stringResource(R.string.transactions_all_approved),
                Modifier.padding(vertical = 4.dp), style = MaterialTheme.typography.bodyMedium, color = ur.text)
        }
        AnimatedVisibility(!done, enter = fadeIn(tween(180)) + expandHorizontally(tween(220)), exit = fadeOut(tween(120)) + shrinkHorizontally(tween(220))) {
            TextButton(act) { Text(action, color = ink, fontWeight = FontWeight.Bold) }
        }
    }
}
@Immutable private data class DayLine(val date: String, val monthFirst: Boolean) : RegisterLine
private class Receipt(val entry: RegisterIndex.Entry, val display: RegisterDisplay) : RegisterLine {
    val id get() = entry.id
    val approved get() = entry.approved
}
@Immutable private data class TxChip(val text: String, val kind: Int)
/** One transaction as the register draws it, remembered for the life of the composed row. */
@Immutable private data class TxLine(
    val id: String, val date: String, val payee: String, val transfer: Boolean, val card: Boolean, val otherAccount: String,
    val amount: Long, val amountText: String, val chips: List<TxChip>, val accountName: String, val memo: String,
    val cleared: String, val future: Boolean, val flag: String, val approved: Boolean,
    /** The lines a search matched (a split's, a transfer leg's), opened under the row; none when the whole receipt matched. */
    val matched: List<MatchedLine> = emptyList(),
    /** The receipt search opened the register on: scrolled to and highlighted for a moment, never selected. */
    val focused: Boolean = false,
)

/** A matched line under its receipt: its category or transfer, its own amount, memo and flag. */
@Immutable private data class MatchedLine(val label: String, val amountText: String, val memo: String, val flag: String)

private const val ChipNormal = 0
private const val ChipNeeds = 1
private const val ChipMore = 2
/** Money back: an expense reimbursed, in full or in part, or the reimbursement itself. */
private const val ChipBack = 3

/** A day band's date written out, in the budget's order with the interface's day and month names. */
private fun dayLabel(iso: String, monthFirst: Boolean) = runCatching {
    LocalDate.parse(iso).format(Money.pattern(Words[if (monthFirst) R.string.date_pattern_weekday_month_first else R.string.date_pattern_weekday_day_first]))
}.getOrDefault(iso)

/** Group on the worker. Keep the display context with each row so held rows always use their own snapshot. */
private fun registerLines(entries: List<RegisterIndex.Entry>, order: String, accountFilter: String, budget: JSONObject, today: String,
                          matchedLines: Map<String, List<Int>> = emptyMap(), focus: String? = null): List<RegisterLine> {
    val display = RegisterDisplay(budget, today, accountFilter, matchedLines, focus)
    val lines = ArrayList<RegisterLine>(entries.size + 64)
    val byDay = order == "newest" || order == "oldest"
    var day = ""
    entries.forEach { entry ->
        if (byDay && entry.date != day) { day = entry.date; lines.add(DayLine(day, display.monthFirst)) }
        lines.add(Receipt(entry, display))
    }
    return lines
}

private class RegisterDisplay(budget: JSONObject, private val today: String, private val accountFilter: String,
                              private val matchedLines: Map<String, List<Int>>, private val focus: String?) {
    private val currency = budget.text("currency")
    val monthFirst = budget.text("dateFormat") == "mdy"
    private val accounts = budget.rows("accounts").associateBy { it.text("id") }
    private val categories = budget.rows("categories").associate { it.text("id") to it.text("name") }
    private val uncategorized = Uncategorized(budget)
    // A line with a subcategory shows its path, "Food & Drinks › Coffee" (Request 35).
    private val subcategories = SubcategoryIndex.of(budget)

    fun format(entry: RegisterIndex.Entry, stale: Boolean): TxLine {
        val t = entry.transaction
        val amount = entry.amountFor(accountFilter)
        val transferId = t.text("transferAccountId")
        // Seen from the receiving account, a transfer shows its own side's memo and flag.
        val reverse = accountFilter.isNotBlank() && transferId == accountFilter
        val side = entry.side(accountFilter)
        val other = if (reverse) t.text("accountId") else transferId
        val otherAccount = accounts[other]
        val splits = t.rows("splits")
        val chips = when {
            splits.size > 1 -> splits.take(2).mapIndexed { i, part ->
                TxChip("${if (i in entry.needsCategory) Words[R.string.category_needed] else splitName(t, part, categories, uncategorized, subcategories)} ${money(part.optLong("amount"), currency)}", if (i in entry.needsCategory) ChipNeeds else ChipNormal)
            } + if (splits.size > 2) listOf(TxChip(Money.ltr("+${splits.size - 2}"), ChipMore)) else emptyList()
            0 in entry.needsCategory -> listOf(TxChip(Words[R.string.category_needed], ChipNeeds))
            splits.isEmpty() -> emptyList()
            uncategorized.unassigned(t, splits.first()) -> listOf(TxChip(Words[R.string.category_unassigned], ChipNormal))
            splits.first().text("categoryId").isBlank() -> emptyList()
            else -> listOf(TxChip(subcategories.lineName(t, splits.first()) ?: Words[R.string.category_fallback], ChipNormal))
        } + listOfNotNull(backChip(entry, currency))
        val otherName = otherAccount?.text("name") ?: Words[R.string.account_fallback]
        // The lines the search matched, opened under the row: on a leg's side, its own memo, flag and amount.
        val matched = matchedLines[entry.id].orEmpty().mapNotNull { ordinal ->
            val part = splits.getOrNull(ordinal) ?: return@mapNotNull null
            val legTo = part.text("transferAccountId")
            val leg = accountFilter.isNotBlank() && legTo == accountFilter
            val source = part.optJSONObject("transferSource")
            val lineAmount = if (leg) -part.optLong("amount") else part.optLong("amount")
            val label = when {
                legTo.isNotBlank() -> Words[if (lineAmount < 0) R.string.transfer_line_to else R.string.transfer_line_from,
                    (if (leg) accounts[t.text("accountId")] else accounts[legTo])?.text("name") ?: Words[R.string.account_fallback]]
                0 in entry.needsCategory && splits.size == 1 -> Words[R.string.category_needed]
                else -> splitName(t, part, categories, uncategorized, subcategories)
            }
            MatchedLine(label, if (stale) "–" else Money.signed(lineAmount, currency), (if (leg) source?.text("memo") else null)?.ifBlank { null } ?: part.text("memo"),
                if (leg) source?.text("flag_color").orEmpty() else "")
        }
        val legMatch = matched.firstOrNull { it.flag.isNotEmpty() || it.memo.isNotEmpty() }?.takeIf { accountFilter.isNotBlank() && side !== entry.primary }
        return TxLine(
            id = entry.id, date = entry.date,
            payee = if (transferId.isNotBlank()) Words[if (amount < 0) R.string.transfer_line_to else R.string.transfer_line_from, otherName] else t.text("payee").ifBlank { Words[R.string.payee_none] },
            transfer = transferId.isNotBlank(), card = transferId.isNotBlank() && otherAccount?.text("kind") == "credit", otherAccount = other,
            amount = amount, amountText = if (stale) "–" else Money.signed(amount, currency), chips = chips,
            accountName = if (accountFilter.isBlank()) accounts[t.text("accountId")]?.text("name").orEmpty() else "",
            memo = legMatch?.memo ?: side.memo,
            cleared = if (accountFilter.isBlank()) entry.status else entry.accountStatuses[accountFilter]?.firstOrNull() ?: entry.status,
            future = entry.date > today,
            flag = legMatch?.flag?.ifEmpty { null } ?: side.flag,
            approved = entry.approved,
            matched = matched,
            focused = entry.id == focus,
        )
    }
}

/** After the categories, what has come back for an expense, or that the transaction is money back for one. */
private fun backChip(entry: RegisterIndex.Entry, currency: String): TxChip? {
    val back = entry.back
    return when {
        back != null && back.state == Reimbursements.State.Full -> TxChip(Words[R.string.reimburse_chip_full], ChipBack)
        back != null -> TxChip(Words[R.string.reimburse_chip_partial, money(back.reimbursed, currency)], ChipBack)
        entry.reimbursement -> TxChip(Words[R.string.reimburse_chip_deposit], ChipBack)
        else -> null
    }
}

/** Date range presets, as the desktop's register offers them, worked out for today (SavedViews.range). */
private fun datePreset(id: String): Pair<String, String> = SavedViews.range(id)
private val datePresets = listOf("thisMonth" to R.string.range_this_month, "lastMonth" to R.string.range_last_month, "last3" to R.string.range_last_3_months,
    "last6" to R.string.range_last_6_months, "last12" to R.string.range_last_12_months, "ytd" to R.string.range_year_to_date, "lastYear" to R.string.range_last_year)

/**
 * Transactions on a phone: the days as bands with the date written out, each transaction its payee
 * and amount over its categories as chips, the account and the memo. Search and filters fold away
 * behind the search button. An account's transactions lead with its balances. A long press selects;
 * the selection's actions take the tab bar's place. The list keeps showing while a change or a
 * search recomputes it, and every line is formatted on a worker.
 */
@Composable
internal fun TransactionsScreen(budget: JSONObject, summary: JSONObject?, accountFilter: String, categoryFilter: String, subcategoryFilter: String = "", onBack: (() -> Unit)?,
                                budgetIdentity: String?, revision: String, savedProfile: String?, viewOnly: Boolean,
                                edit: (JSONObject) -> Unit, add: () -> Unit, editAccount: (JSONObject) -> Unit,
                                reconcile: (JSONObject) -> Unit, importFile: (JSONObject) -> Unit, editSchedule: (JSONObject?) -> Unit, vm: BudgetViewModel,
                                bar: @Composable RowScope.() -> Unit, setDockHidden: (Boolean) -> Unit,
                                initialFrom: String = "", initialThrough: String = "", initialSearch: String = "", payCard: (String) -> Unit = {}, openAccount: (String) -> Unit = {},
                                openId: String? = null, showing: Showing? = null, addAccount: () -> Unit = {}, handoff: RegisterHandoff? = null) {
    val currency = budget.text("currency")
    val monthFirst = budget.text("dateFormat") == "mdy"
    // Saved views are this budget's for the signed-in profile; one opened from another account's register starts this one on it.
    val budgetKey = remember(budgetIdentity) { GuideMemory.budgetKey(budgetIdentity) }
    // The forms a savings or certificate account's card opens are the register's to hold: the card comes and goes as it scrolls.
    val deposits = rememberDepositDesk(vm)
    val investments = LocalInvestmentActions.current
    DepositForms(deposits, vm, viewOnly)
    val viewerRows = if (viewOnly) 1 else 0
    val savedViews = rememberSavedViews(savedProfile?.let { SavedViews.Scope(it, budgetKey) })
    val opening = remember { SavedViews.take(budgetKey, accountFilter) }
    // A view search chose that can't open as saved: the views list opens on what it says of it.
    val asking = remember { SavedViews.takeAsking(budgetKey) }
    // Search's handoff (Request 57): its text and chips as this register's filters, in memory only. A
    // temporary view is never restored or saved; one with ids lists only them.
    val handed = remember(handoff) { handoff?.takeIf { it.temporary }?.let { RegisterQueries.fromChips(it.chips, it.text, accountFilter) } }
    val opened = handed ?: opening?.second
    var currentView by rememberSaveable { mutableStateOf(opening?.first) }
    var viewsOpen by remember { mutableStateOf(asking != null) }
    var searching by rememberSaveable { mutableStateOf(initialSearch.isNotEmpty() || opened != null && !(handed != null && handed.search.isEmpty() && handed.terms.isEmpty() && handoff?.ids != null)) }
    // A schema 2 view's or search's chips the register has no filter of its own for, and an order it
    // doesn't sort by: sent with every query, written back as they were. Never saved state.
    var carried by remember { mutableStateOf(opened?.terms.orEmpty()) }
    var orderAs by remember { mutableStateOf(opened?.orderAs.orEmpty()) }
    var search by rememberSaveable { mutableStateOf(opened?.search ?: initialSearch) }
    var status by rememberSaveable { mutableStateOf(opened?.status ?: "") }
    // The category shown: the one the register was opened on ([categoryFilter], which names it to the
    // rest of the app), until another is chosen here ("Needs a category", the Filters sheet), as any
    // other filter is.
    var category by rememberSaveable { mutableStateOf(opened?.category ?: categoryFilter) }
    // Which of that category's lines (a report's subcategory choice, or a saved view's), kept with the category
    // it's of: another category chosen here leaves it behind.
    var subcategoryFor by rememberSaveable { mutableStateOf(RegisterIndex.pair(opened?.category ?: categoryFilter, opened?.subcategory ?: subcategoryFilter)) }
    val subcategory = subcategoryFor.substringAfter('\u0000', "").takeIf { category.isNotEmpty() && RegisterIndex.pair(category, it) == subcategoryFor }.orEmpty()
    var flagFilter by rememberSaveable { mutableStateOf(opened?.flag ?: "") }
    var from by rememberSaveable { mutableStateOf(opened?.from ?: initialFrom) }
    var through by rememberSaveable { mutableStateOf(opened?.through ?: initialThrough) }
    // The dates' rule, kept as chosen (a preset's key, "custom" or "all"), never guessed from the dates.
    var datePreset by rememberSaveable { mutableStateOf(opened?.preset ?: if (initialFrom.isNotEmpty() || initialThrough.isNotEmpty()) "custom" else "all") }
    var minimum by rememberSaveable { mutableStateOf(opened?.minimum?.let(::amountText) ?: "") }
    var maximum by rememberSaveable { mutableStateOf(opened?.maximum?.let(::amountText) ?: "") }
    var order by rememberSaveable { mutableStateOf(opened?.order ?: "newest") }
    var filtersOpen by remember { mutableStateOf(false) }
    var datesOpen by remember { mutableStateOf(false) }
    var selected by remember { mutableStateOf(setOf<String>()) }
    // Transactions approved here that the lines don't show approved yet. They're shown approved from the
    // tap (the row, the count and the notice change with it, not a save later); a save that fails puts them back.
    var approving by remember { mutableStateOf(setOf<String>()) }
    var bulk by remember { mutableStateOf(false) }
    var bulkCategory by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf(false) }
    // A planned loan's estimated charge, chosen alone to delete: the engine says what removing it takes (brief 06).
    var removingEstimate by remember { mutableStateOf<JSONObject?>(null) }
    // The expense whose money back is being recorded, from the selection's More.
    var reimbursing by remember { mutableStateOf<String?>(null) }
    var showAllScheduled by remember { mutableStateOf(false) }
    // Schedules start folded or open as Settings says; the band switches them.
    val upcomingOpen = LocalPreferences.current.showUpcoming
    var scheduledOpen by rememberSaveable { mutableStateOf(upcomingOpen) }
    val selecting = selected.isNotEmpty()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    DisposableEffect(selecting) { setDockHidden(selecting); onDispose { setDockHidden(false) } }
    BackHandler(selecting) { selected = emptySet() }
    // A selection owns the register until it's ended: Ctrl+K waits too, as the magnifier is gone from its bar.
    GuardSearch(selecting)
    BackHandler(searching && !selecting) { searching = false; search = "" }
    // Typing settles for a moment before the list recomputes.
    var query by remember { mutableStateOf(search) }
    LaunchedEffect(search) { if (search.isNotEmpty()) delay(150); query = search }
    val account = remember(budget, accountFilter) { if (accountFilter.isBlank()) null else budget.row("accounts", accountFilter) }
    val accountBalance = remember(summary, account) { account?.let { a -> summary?.rows("accounts")?.firstOrNull { it.text("id") == accountFilter }?.optLong("balance") ?: a.optLong("openingBalance") } ?: 0L }
    // A debt, or any account with loan details, shows where the loan stands.
    val holdingsShown = remember(budget, accountFilter) { accountFilter.isNotEmpty() && Investments.of(budget, accountFilter) != null }
    // An investment account no broker fills is asked about once; "Not now" puts the question away.
    val brokerAsked = LocalPreferences.current.ibkrPromptHidden
    // The account's type, and what it's for, as the engine reads them (accountView).
    val accountsView = rememberAccountView(vm, budget)
    val brokerPrompt = remember(budget, account, brokerAsked, accountsView) { account != null && !brokerAsked && accountsView != null && Investments.promptable(account, budget, accountsView) }
    val loanShown = account != null && accountsView?.get(accountFilter)?.loanCapable == true
    val categories = remember(budget) { budget.rows("categories").associate { it.text("id") to it.text("name") } }
    val language = languageKey()
    val flags = remember(budget, language) { flagChoices(budget) }
    val minimumAmount = remember(budget, minimum) { if (minimum.isBlank()) null else runCatching { amountValue(minimum) }.getOrNull() }
    val maximumAmount = remember(budget, maximum) { if (maximum.isBlank()) null else runCatching { amountValue(maximum) }.getOrNull() }
    val filter = remember(accountFilter, status, category, subcategory, flagFilter, from, through, minimum, maximum, minimumAmount, maximumAmount, query, order) {
        RegisterIndex.Filter(accountFilter, status, category, flagFilter, from, through, minimumAmount, maximumAmount,
            minimum.isNotBlank() && minimumAmount == null || maximum.isNotBlank() && maximumAmount == null, query, order, subcategory)
    }
    val today = LocalDate.now().toString()
    // A preset (this month, the last 3 months) moves on with the date: on coming back to the app, and as the month turns while it's open.
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(datePreset) {
        if (!SavedViews.relative(datePreset)) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            SavedViews.days().collect { day ->
                val (a, b) = SavedViews.range(datePreset, day)
                if (a != from || b != through) { from = a; through = b }
            }
        }
    }
    fun viewState() = SavedViews.State(accountFilter, search, status, flagFilter, category, datePreset, from, through, minimumAmount, maximumAmount, order, subcategory,
        terms = carried, orderAs = if (order == "newest") orderAs else "")
    fun applyView(id: String, view: SavedViews.State) {
        if (view.account != accountFilter) {
            SavedViews.hand(budgetKey, view.account, id, view)
            openAccount(view.account)
            return
        }
        currentView = id
        searching = true; search = view.search; status = view.status; flagFilter = view.flag; category = view.category
        subcategoryFor = RegisterIndex.pair(view.category, view.subcategory)
        datePreset = view.preset; from = view.from; through = view.through
        minimum = view.minimum?.let(::amountText).orEmpty(); maximum = view.maximum?.let(::amountText).orEmpty(); order = view.order
        carried = view.terms; orderAs = view.orderAs
    }
    // One visit to this register: what's on it (the holdings card's broker answer) is asked for again each time it opens.
    val visit = remember { Fresh.of(Any()) }
    // An investment account's Sync is held here, above the list: its card leaves as the list is scrolled, and the sync carries on.
    val holdingsSync = rememberHoldingsSync(accountFilter)
    // The lines are kept, so coming back to this register opens on them rather than on a loading bar;
    // after an edit made elsewhere, or while a search or filter changes, the last lines stand in
    // (taking no taps) while the new ones are worked out. Another account's or category's never do.
    // The filter (search, dates, status and the rest) is a choice made here: lines kept for other
    // choices never show when the register opens, though within a visit the last lines stay, held,
    // while a new search or filter is worked out.
    // The shared matcher's query for what's chosen (Request 57): none for the whole register.
    val ask = remember(filter, carried, handoff, budgetIdentity, revision, datePreset) {
        val state = SavedViews.State(accountFilter, filter.search, status, flagFilter, category, datePreset, from, through, minimumAmount, maximumAmount, order, subcategory, carried)
        val whole = filter.copy(order = "newest") == RegisterIndex.Filter(account = accountFilter) && carried.isEmpty()
        val query = if (whole || filter.invalidAmount) null else RegisterQueries.live(state).toString()
        RegisterAsk(query = query, revision = revision, budgetKey = budgetIdentity,
            ids = handoff?.ids?.toSet(), focus = handoff?.focus, lineKeys = handoff?.lineKeys.orEmpty(),
            empty = handoff?.empty == true)
    }
    val page = rememberPage(vm, RegisterPage, RegisterScope(accountFilter, categoryFilter, initialFrom, initialThrough, initialSearch, language, today),
        *registerKeys(budget, filter, ask).toTypedArray(), scopes = RegisterScopes) {
        registerContent(vm, budget, filter, today, ask)
    }
    // An edit made since the matches were read: the list holds its place, amounts it could change are
    // withheld and bulk actions and export wait until the matches are read again.
    val stale = ask.query != null && page.value != null && !page.current
    // The receipt search opened the register on, highlighted for a moment once it's in view.
    var flash by remember { mutableStateOf(handoff?.focus) }
    val worked = page.value?.lines
    // The ones approved here that the lines still show waiting: ahead of the save. Once current lines show
    // them approved (or don't show them), they're let go.
    val ahead = remember(worked, approving) { approvedAhead(worked, approving) }
    LaunchedEffect(worked, page.current) { if (page.current && approving.isNotEmpty()) approving = approving intersect ahead }
    // Reviewing what waits, an approved one leaves the list at once, its day's band with it when it was the day's last.
    val lines = remember(worked, ahead, status) { if (status == "approval") withoutApproved(worked, ahead) else worked }
    // How many wait for approval, counted with the lines so the notice and the rows change in the same frame;
    // once the last of them is approved here, the notice says so for a moment, then folds away.
    val approvals = remember { ApprovalWatch() }
    approvals.see(page.value, page.current, accountFilter)
    var said by remember { mutableStateOf<Any?>(null) }
    val approvedIn = approvals.approvedIn
    LaunchedEffect(approvedIn) { if (approvedIn != null) { delay(1600); said = approvedIn } }
    val latestPage by rememberUpdatedState(page)
    val latestFilter by rememberUpdatedState(filter)
    // What Export writes is made when it's tapped and held while the system's picker is open. Android
    // may put the app away meanwhile: started again with a file chosen, it has nothing held, and makes
    // the export again from what the list shows once its lines are back.
    var csv by remember { mutableStateOf("") }
    // Asks before the file leaves while amounts are hidden (AmountPrivacy).
    val realValues = rememberRealValues()
    realValues.Host()
    val exporter = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/csv")) { uri ->
        val made = csv
        if (uri != null) scope.launch {
            try {
                val content = if (made.isNotEmpty()) made else {
                    val shown = snapshotFlow { latestPage }.first { it.current || it.error != null }
                    val rows = shown.takeIf { it.current }?.value?.lines ?: error(context.getString(R.string.export_register_failed))
                    vm.await("exportRegister", exportRequest(accountFilter, latestFilter, handoff?.ids != null || carried.isNotEmpty()) {
                        rows.mapNotNull { (it as? Receipt)?.id }
                    }).getOrThrow().text("items")
                }
                withContext(Dispatchers.IO) { replacing { mode -> context.contentResolver.openOutputStream(uri, mode) }?.bufferedWriter()?.use { it.write(content) } ?: error(context.getString(R.string.export_destination_failed)) }
            } catch (cancel: kotlinx.coroutines.CancellationException) {
                throw cancel
            } catch (failure: Throwable) {
                vm.notifyError(failure.message ?: context.getString(R.string.export_register_failed))
            }
        }
    }
    // "Show in the budget" on an assistant's card that names transactions: they're selected here, in
    // the register's own selection, with the search and filters that could hide them put away and
    // the first of them in view. Each request is taken once, so coming back doesn't select them again.
    val registerList = rememberLazyListState()
    // Search's focused receipt: scrolled into view once its lines are there, highlighted a moment, never
    // selected. Once: an edit made here afterwards (lines read again) leaves the list where it is.
    LaunchedEffect(handoff?.focus) {
        val focus = handoff?.focus ?: return@LaunchedEffect
        val shown = snapshotFlow { latestPage }.first { it.current || it.error != null }
        val index = shown.takeIf { it.current }?.value?.lines?.indexOfFirst { it is Receipt && it.id == focus } ?: return@LaunchedEffect
        if (index < 0) return@LaunchedEffect
        repeat(2) { withFrameNanos { } }
        registerList.scrollToItem((index + viewerRows - 1).coerceAtLeast(0))
        delay(1800); flash = null
    }
    var shownKey by rememberSaveable { mutableIntStateOf(0) }
    LaunchedEffect(showing?.key) {
        val target = showing?.takeIf { it.key != shownKey && it.what.transactions.isNotEmpty() } ?: return@LaunchedEffect
        shownKey = target.key
        val wanted = target.what.transactions.toSet()
        searching = false; search = ""; status = ""; category = categoryFilter; flagFilter = ""; from = ""; through = ""; datePreset = "all"; minimum = ""; maximum = ""
        // The whole register's lines as the budget is now, once they're worked out: the ones kept from
        // before a change (the assistant's own, which the card is about) or standing in for the last
        // filter's don't have what was just added. The order isn't a filter: it stays as chosen.
        val unfiltered = RegisterIndex.Filter(account = accountFilter, category = categoryFilter)
        val whole = snapshotFlow { latestPage.takeIf { it.current && latestFilter.copy(order = "newest") == unfiltered } }.first { it != null }?.value?.lines.orEmpty()
        // One that has gone from the budget since the card was made isn't there to select.
        val found = whole.mapNotNullTo(LinkedHashSet()) { line -> (line as? Receipt)?.id?.takeIf { it in wanted } }
        selected = found
        if (found.isEmpty()) return@LaunchedEffect
        // A frame for the selection to take the place of what stands above the lines, and one for the list to be laid out.
        repeat(2) { withFrameNanos { } }
        // With a selection open the lines are the list's only items: the day's band above the first of them comes into view with it.
        registerList.scrollToItem((whole.indexOfFirst { it is Receipt && it.id in found } + viewerRows - 1).coerceAtLeast(0))
    }
    // Export and select-all need every matching ID. Ordinary navigation needs neither a scan nor a copy.
    fun matchingIds() = lines.orEmpty().mapNotNull { (it as? Receipt)?.id }
    val selection = remember(selected, lines, accountFilter) {
        if (!selecting) Selection() else {
            val ids = linkedSetOf<String>()
            var total = 0L
            var all = true
            var unapproved = false
            lines.orEmpty().forEach { row ->
                if (row is Receipt) {
                    if (row.id in selected) {
                        ids.add(row.id)
                        total += row.entry.amountFor(accountFilter)
                        if (!row.approved) unapproved = true
                    } else all = false
                }
            }
            Selection(ids, total, all, unapproved)
        }
    }
    fun chosen(): Set<String> = selection.ids
    val toast = LocalToast.current
    /** Approves [ids], shown so from the tap and said once it's saved, with Undo. */
    fun approve(ids: Set<String>) = withCurrentBudget(budget, vm) {
        approving = approving + ids
        vm.runCommand("workflow", bulkAction(ids, "approve", "", accountFilter), onFailure = { approving = approving - ids }) {
            toast(Words[R.string.bulk_approved, Words.count(R.plurals.report_transactions_count, ids.size.toLong())], true)
        }
    }
    val lastSelection = remember { LastSelection() }
    val allSelected = selection.all
    val selectedTotal = selection.total
    val anyUnapproved = selection.unapproved
    // Among the ones to approve, it's those the list shows, which Approve all is for.
    val reviewing = status == "approval"
    val listed = remember(lines, reviewing) { if (reviewing) lines?.mapNotNullTo(LinkedHashSet()) { line -> (line as? Receipt)?.takeIf { !it.approved }?.id }.orEmpty() else emptySet() }
    val toApprove = if (reviewing) listed.size else ((page.value?.awaiting ?: 0) - ahead.size).coerceAtLeast(0)
    // Approving the last one here shows the tick from the tap; the lines' own count then holds it a moment.
    val approvedHere = (approvedIn != null && said !== approvedIn || ahead.isNotEmpty()) && lines != null
    // The notice (or the bands a selection put away) coming back while the list is at its top shows there,
    // rather than landing above the screen's edge as the list holds its first line in place.
    // Among the ones that need a category (Budget's notice leads here), how many past purchases or a rule can file.
    val needing = category == "__none" && accountFilter.isBlank() && !viewOnly
    // A loan payment's estimate is removed with what it stands for; anything else is asked about first.
    val askToDelete = {
        val estimate = chosen().singleOrNull()?.let { budget.row("transactions", it) }?.takeIf { LoanQuote.isEstimate(budget, it) }
        if (estimate != null) removingEstimate = estimate else confirmDelete = true
    }
    val filable = rememberFilingCounts(vm, budget, needing).suggested
    var filing by remember { mutableStateOf(false) }
    val approvalShown = toApprove > 0 || approvedHere && !reviewing
    val noticeShown = (approvalShown || filable > 0) && selected.isEmpty()
    KeepAtTop(registerList, Triple(viewOnly, noticeShown, selected.isEmpty()))
    val schedules = remember(budget, accountFilter, category) {
        if (category.isNotBlank()) emptyList() else budget.rows("schedules").filter { schedule ->
            // A schedule with no next date has finished.
            val t = schedule.optJSONObject("transaction") ?: return@filter false
            schedule.text("nextDate").isNotBlank() && (accountFilter.isBlank() || t.text("accountId") == accountFilter || t.text("transferAccountId") == accountFilter)
        }.sortedWith(compareBy<JSONObject> { it.optBoolean("paused") }.thenBy { it.text("nextDate") })
    }
    // The next 30 days' scheduled money in and out (schedules.rs `schedulesSummary`): every account's, or this one's.
    val scheduledRead = rememberPage(vm, "register:scheduled", today, budget) {
        vm.await("schedulesSummary", JSONObject().put("today", today)).getOrThrow()
    }.value
    val scheduledSoon = remember(scheduledRead, accountFilter) {
        val figures = if (accountFilter.isBlank()) scheduledRead else scheduledRead?.rows("accounts")?.firstOrNull { it.text("accountId") == accountFilter }
        (figures?.optLong("comingIn") ?: 0L) to -(figures?.optLong("goingOut") ?: 0L)
    }
    // The Filters pill counts what its sheet sets (a category other than the one the register opened on is one); dates have their own pill.
    val sheetFilters = listOf(status, flagFilter, minimum, maximum).count { it.isNotBlank() } + (if (order != "newest") 1 else 0) + (if (category != categoryFilter) 1 else 0)
    val activeFilters = sheetFilters + if (from.isNotBlank() || through.isNotBlank()) 1 else 0
    // Filtered to a subcategory, the child is the title and its parent the line under it: the bar's
    // round buttons leave no room for the whole path, and the child is what tells it apart.
    var parentTitle: String? = null
    val title = when {
        account != null -> account.text("name")
        category == "__none" -> stringResource(R.string.category_uncategorized)
        category == Unassigned -> stringResource(R.string.category_unassigned)
        category.isNotBlank() -> (categories[category] ?: stringResource(R.string.category_fallback)).let { name ->
            val child = when (subcategory) {
                "" -> null
                SubcategoryChoice.PLAIN -> stringResource(R.string.reports_no_subcategory)
                else -> SubcategoryIndex.of(budget).let { index -> index.get(subcategory)?.let(index::displayName) }
            }
            if (child == null) name else child.also { parentTitle = name }
        }
        else -> stringResource(R.string.tab_transactions)
    }
    val practicing = remember(budget) { app.urbudget.nativeapp.isPracticeBudget(budget) }
    // On a large screen the register is the list, and a transaction opens beside it (the app puts the form there).
    ListDetail(detail = { RegisterPaneHint(viewOnly) }, list = { Box(Modifier.fillMaxSize()) {
        // The bar, and the search under it while it's open, float over the register, glass once transactions have scrolled under them.
        GlassTop(Modifier.fillMaxSize(), top = {
            // A selection's bar takes the title bar's place with a fade, keeping the count it last had as it goes.
            if (selecting) { lastSelection.count = selected.size; lastSelection.total = selectedTotal }
            AnimatedContent(selecting, transitionSpec = {
                (fadeIn(tween(200, delayMillis = 60)) togetherWith fadeOut(tween(120))).using(SizeTransform(clip = false))
            }, contentAlignment = Alignment.TopStart, label = "selection bar") { selectionBar ->
            if (selectionBar) Row(Modifier.fillMaxWidth().statusBarsPadding().height(64.dp).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                RoundIconButton(Icons.Outlined.Close, stringResource(R.string.selection_end), { selected = emptySet() })
                Column(Modifier.weight(1f).padding(start = 12.dp)) {
                    Text(countText(R.plurals.transactions_selected, if (selecting) selected.size else lastSelection.count), style = MaterialTheme.typography.headlineSmall, color = ur.text)
                    val selectedSum = money(if (selecting) selectedTotal else lastSelection.total, currency)
                    Text(selectedSum, Modifier.spokenAmounts(selectedSum), style = MaterialTheme.typography.bodySmall.merge(Tabular), color = ur.muted)
                }
                // All of the lines as they are, not as they were while new ones are worked out.
                TextButton({ selected = if (allSelected) emptySet() else matchingIds().toSet() }, enabled = page.current) {
                    Text(if (allSelected) stringResource(R.string.selection_none) else stringResource(R.string.selection_all), color = ur.accent, fontWeight = FontWeight.Bold)
                }
            } else PhoneTopBar(title, subtitle = account?.let { accountTypeLabel(it, accountsView) } ?: parentTitle ?: if (from.isNotBlank() || through.isNotBlank()) dateRangeLabel(from, through)
                // Learn's practice budget says so on every page.
                else if (practicing) stringResource(R.string.guide_practice_budget) else null,
                onBack = onBack, actions = {
                PageHelpButton(PageHelp.TRANSACTIONS)
                // The register's own search and filters, under its magnifier as before Search UrBudget (Request 70):
                // Search UrBudget is in More and on Ctrl+K, and the field's "Search all of UrBudget" leads there.
                RoundIconButton(Icons.Outlined.Search, stringResource(R.string.common_search), { searching = !searching; if (!searching) search = "" },
                    Modifier.tourTarget(pageTarget(PageHelp.TRANSACTIONS, "search")), tint = if (searching) ur.accent else ur.text, dot = (activeFilters > 0 || carried.isNotEmpty()) && !searching)
                bar()
            })
            }
            AnimatedVisibility(searching && !selecting) {
                Column(Modifier.fillMaxWidth().padding(bottom = 8.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    SearchField(search, { search = it }, stringResource(R.string.register_search_hint), Modifier.padding(horizontal = Gutter))
                    Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Gutter), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        // The field's words, and only them, to search all of UrBudget.
                        LocalSearch.current?.let { app -> FilterPill(stringResource(R.string.search_all_of_urbudget), false, { app.show(search) }, Icons.Outlined.Search) }
                        if (carried.isNotEmpty()) FilterPill(countText(R.plurals.search_register_more_filters, runCatching { JSONArray(carried).length() }.getOrDefault(0)), true, { carried = "" }, Icons.Outlined.Close)
                        FilterPill(if (sheetFilters > 0) stringResource(R.string.filters_count, "$sheetFilters") else stringResource(R.string.filters_title), sheetFilters > 0, { filtersOpen = true }, Icons.Outlined.Tune)
                        FilterPill(if (from.isNotBlank() || through.isNotBlank()) dateRangeLabel(from, through) else stringResource(R.string.dates_title), from.isNotBlank() || through.isNotBlank(), { datesOpen = true }, Icons.Outlined.DateRange)
                        SavedViewsPill(savedViews, currentView) { viewsOpen = true }
                        FilterPill(stringResource(R.string.status_needs_approval), status == "approval", { status = if (status == "approval") "" else "approval" })
                        FilterPill(stringResource(R.string.status_uncleared), status == "uncleared", { status = if (status == "uncleared") "" else "uncleared" })
                        if (accountFilter.isBlank()) FilterPill(stringResource(R.string.category_needed), category == "__none", { category = if (category == "__none") "" else "__none" })
                        FilterPill(stringResource(R.string.flag_flagged), flagFilter == "__any", { flagFilter = if (flagFilter == "__any") "" else "__any" }, Icons.Outlined.Flag)
                        // The export is of what the list shows: an account's own transactions, and with a search or a filter on, the lines it leaves.
                        if (!stale) FilterPill(stringResource(R.string.common_export), false, {
                            vm.query("exportRegister", exportRequest(accountFilter, filter, ask.ids != null || carried.isNotEmpty(), ::matchingIds)) { csv = it.text("items"); realValues.ask(RealValues.Export) { exporter.launch("urbudget-register.csv") } }
                        }, Icons.Outlined.FileUpload)
                    }
                }
            }
            PageProgress(page)
        }) { PageContent(page) {
            val room = glassRoom(registerList)
            // Beside a transaction the register is a card of its own, inset from the pane's edges, so its
            // bands don't run up against the rail or the form: its first band rounds at the top, its last
            // row at the bottom, and the cards above it line up with its edges.
            val beside = LocalSplitList.current != null
            val cardInset = if (beside) 0.dp else Gutter
            val scheduledShown = schedules.isNotEmpty() && !searching && !selecting
            LazyColumn(Modifier.fillMaxSize().then(if (beside) Modifier.padding(horizontal = 10.dp) else Modifier).testTag("register"), state = registerList,
                contentPadding = PaddingValues(top = room, bottom = DockRoom)) {
                if (viewOnly) item(key = "view-only", contentType = "notice") {
                    ViewOnlyChip(pageItem().padding(horizontal = cardInset).padding(bottom = 8.dp))
                }
                if (account != null && summary != null) item(key = "summary", contentType = "summary") {
                    AccountSummaryCard(account, summary.rows("accounts").firstOrNull { it.text("id") == accountFilter }, currency,
                        { reconcile(account) }, { importFile(account) }, { editAccount(account) }, if (accountsView?.get(accountFilter)?.cardDestination == true) ({ payCard(account.text("id")) }) else null,
                        pageItem().padding(horizontal = cardInset).padding(bottom = 14.dp))
                }
                // What a savings or certificate account earns and what's next for it (DepositPages.kt).
                if (budget.supportsDeposits && account != null && account.keepsDeposits() && !selecting) item(key = "deposits", contentType = "holdings") {
                    DepositCard(account, budget, vm, deposits, viewOnly, pageItem().padding(horizontal = cardInset).padding(bottom = 14.dp)) { investments?.holdings?.invoke(accountFilter) }
                }
                // A loan's figures and payoff planner (LoanHeader.kt), or a debt's prompt to add them.
                if (account != null && summary != null && loanShown) item(key = "loan", contentType = "loan") {
                    LoanHeader(account, budget, accountBalance, vm, pageItem().padding(horizontal = cardInset).padding(bottom = 14.dp))
                }
                // What an investment account holds, as its broker reports it (InvestmentsScreen.kt).
                if (account != null && holdingsShown) item(key = "holdings", contentType = "holdings") {
                    HoldingsCard(account, budget, vm, visit, holdingsSync, pageItem().padding(horizontal = cardInset).padding(bottom = 14.dp))
                }
                if (brokerPrompt && !selecting) item(key = "broker-prompt", contentType = "holdings") {
                    IbkrPrompt(accountFilter, pageItem().padding(horizontal = cardInset).padding(bottom = 14.dp))
                }
                if (approvalShown && !selecting) item(key = "approve", contentType = "notice") {
                    // The card stays put while its count rolls; the last one turns it to a tick before it goes.
                    // One thing to do at a time: Review first, and Approve all once they're the ones on screen.
                    ApprovalNotice(toApprove, stringResource(if (reviewing) R.string.transactions_approve_all else R.string.common_review),
                        { if (reviewing) approve(listed) else { status = "approval"; searching = true } }, pageItem().padding(horizontal = cardInset).padding(bottom = 12.dp))
                }
                if (filable > 0 && !selecting) item(key = "filable", contentType = "notice") {
                    Notice(countText(R.plurals.filing_have_suggestion, filable), pageItem().padding(horizontal = cardInset).padding(bottom = 12.dp), tone = "info",
                        action = stringResource(R.string.common_review), onAction = { filing = true }, icon = Icons.Outlined.Category)
                }
                if (scheduledShown) {
                    item(key = "scheduled", contentType = "band") {
                        val (incoming, outgoing) = scheduledSoon
                        // Masked, the signs no longer tell money in from money out: each says which it is.
                        val hidden = AmountPrivacy.hidden
                        val soon = listOfNotNull(
                            if (incoming != 0L) Money.signed(incoming, currency).let { if (hidden) stringResource(R.string.scheduled_band_in, it) else it } else null,
                            if (outgoing != 0L) money(outgoing, currency).let { if (hidden) stringResource(R.string.scheduled_band_out, it) else it } else null)
                        Box(pageItem().then(if (beside) Modifier.clip(PaneListShape) else Modifier)) {
                            Band(stringResource(R.string.scheduled_band, "${schedules.size}"), trailing = if (soon.isEmpty()) null else stringResource(R.string.scheduled_band_30_days, soon.joinToString("  ")),
                                open = scheduledOpen, onClick = { scheduledOpen = !scheduledOpen })
                        }
                    }
                    val shown = if (!scheduledOpen) emptyList() else if (showAllScheduled) schedules else schedules.take(3)
                    items(shown, key = { "s:${it.text("id")}" }, contentType = { "schedule" }) { schedule ->
                        Box(pageItem()) {
                            ScheduleLine(schedule, budget, categories, currency, accountFilter, edit = { editSchedule(schedule) }, vm = vm,
                                last = schedule === shown.last() && schedules.size <= 3)
                        }
                    }
                    if (scheduledOpen && schedules.size > 3) item(key = "scheduled-more", contentType = "more") {
                        Column(pageItem().background(ur.surface)) {
                            Hairline(start = Gutter)
                            TextButton({ showAllScheduled = !showAllScheduled }, Modifier.padding(horizontal = 6.dp)) {
                                Text(if (showAllScheduled) stringResource(R.string.show_fewer) else countText(R.plurals.show_more, schedules.size - 3), color = ur.accent, fontWeight = FontWeight.SemiBold)
                            }
                        }
                    }
                }
                val list = lines
                val firstLine = list?.firstOrNull { it is Receipt }
                // Lines that are worked out quickly come in with nothing before them; only a slow start shows the bar.
                page.error?.let { message -> item(key = "error", contentType = "notice") { PageError(message, page.retry, pageItem().padding(horizontal = cardInset).padding(bottom = 12.dp)) } }
                // Search's states, each its own: missing (the receipt is gone), loading (no rows shown as matches yet), stale (an edit since).
                if (page.value?.missing == true) item(key = "missing", contentType = "notice") {
                    Box(pageItem()) { EmptyState(stringResource(R.string.search_register_missing), "") }
                }
                if (stale) item(key = "stale", contentType = "notice") {
                    Text(stringResource(R.string.search_register_stale), pageItem().padding(horizontal = Gutter, vertical = 6.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall)
                }
                if (list == null && ask.query != null && page.error == null) item(key = "finding", contentType = "notice") {
                    Text(stringResource(R.string.search_register_loading), pageItem().padding(horizontal = Gutter, vertical = 6.dp), color = ur.muted, style = MaterialTheme.typography.bodyMedium)
                }
                if (list == null) { if (page.error == null) item(key = "loading", contentType = "loading") { DelayedSpinner(Modifier.fillMaxWidth().height(240.dp)) } }
                else if (list.isEmpty() && page.value?.missing == true) Unit
                else if (list.isEmpty() && handoff?.temporary == true) item(key = "empty", contentType = "empty") {
                    Box(pageItem()) { EmptyState(stringResource(R.string.search_register_empty), "") }
                }
                else if (list.isEmpty()) item(key = "empty", contentType = "empty") {
                    val empty = when {
                        // Reviewing what waits for approval, once the last of it is approved.
                        status == "approval" && search.isBlank() && toApprove == 0 -> "approved"
                        search.isNotBlank() || activeFilters > 0 -> "matches"
                        // A transaction needs an account to go in: with none open, that's what's asked for.
                        budget.rows("accounts").none { !it.optBoolean("archived") } -> "accounts"
                        else -> "register"
                    }
                    // The empty list fades in and out with the lines, and one reason for it gives way to the next in place.
                    AnimatedContent(empty, pageItem(), transitionSpec = {
                        (fadeIn(tween(220, delayMillis = 60)) togetherWith fadeOut(tween(120))).using(SizeTransform(clip = false))
                    }, contentAlignment = Alignment.TopCenter, label = "register empty") { shown ->
                        when (shown) {
                            "approved" -> EmptyState(stringResource(R.string.transactions_all_approved), stringResource(R.string.transactions_all_approved_detail),
                                stringResource(R.string.transactions_show_all)) { status = ""; searching = false }
                            "matches" -> EmptyState(stringResource(R.string.register_no_matches), stringResource(R.string.register_no_matches_detail), stringResource(R.string.filters_clear)) {
                                search = ""; status = ""; category = categoryFilter; flagFilter = ""; from = ""; through = ""; datePreset = "all"; minimum = ""; maximum = ""; order = "newest"; carried = ""
                            }
                            "accounts" -> EmptyState(stringResource(R.string.accounts_empty_title), stringResource(R.string.accounts_empty_detail), stringResource(R.string.account_add), addAccount)
                            else -> EmptyState(stringResource(R.string.register_empty_title), stringResource(R.string.register_empty_detail), stringResource(R.string.transaction_add), add)
                        }
                    }
                }
                items(list.orEmpty(), key = { line -> when (line) { is DayLine -> "d:${line.date}"; is Receipt -> line.id } },
                    contentType = { if (it is DayLine) 0 else 1 }) { item ->
                    val edge = when {
                        !beside -> null
                        item === list?.firstOrNull() && !scheduledShown -> PaneListShape
                        item === list?.lastOrNull() -> PaneListFoot
                        else -> null
                    }
                    // A line acts on what it says (cleared, approved, which transaction): not while it's being replaced.
                    // The first transaction is where the tour points to say a tap opens one.
                    val first = item is Receipt && item === firstLine
                    Box(pageItem().then(if (edge != null) Modifier.clip(edge) else Modifier).heldBack(page)
                        .then(if (first) Modifier.tourTarget(pageTarget(PageHelp.TRANSACTIONS, "row")) else Modifier)) { when (item) {
                        is DayLine -> Band(remember(item, language) { dayLabel(item.date, item.monthFirst) })
                        is Receipt -> {
                            val line = remember(item, stale) { item.display.format(item.entry, stale) }
                            TransactionLine(line, selecting, line.id in selected || !selecting && (line.id == openId || line.id == flash),
                                open = {
                                    if (selecting) selected = if (line.id in selected) selected - line.id else selected + line.id
                                    else budget.row("transactions", line.id)?.let(edit)
                                },
                                select = {
                                    if (vm.requireEditAccess()) {
                                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                    selected = if (line.id in selected) selected - line.id else selected + line.id
                                    }
                                },
                                toggleCleared = {
                                    if (vm.requireEditAccess() && line.cleared != "reconciled") withCurrentBudget(budget, vm) {
                                        vm.runCommand("workflow", bulkAction(setOf(line.id), "status", if (line.cleared == "cleared") "uncleared" else "cleared", accountFilter))
                                    }
                                },
                                approve = {
                                    withCurrentBudget(budget, vm) {
                                        haptics.performHapticFeedback(HapticFeedbackType.Confirm)
                                        approving = approving + line.id
                                        vm.runCommand("workflow", bulkAction(setOf(line.id), "approve", "", accountFilter), onFailure = { approving = approving - line.id })
                                    }
                                },
                                jump = { if (line.otherAccount.isNotBlank()) openAccount(line.otherAccount) }, ahead = line.id in ahead)
                        }
                    } }
                }
            }
        } }
        AnimatedVisibility(selecting, Modifier.align(Alignment.BottomCenter), enter = slideInVertically { it } + fadeIn(), exit = slideOutVertically { it } + fadeOut()) {
            // Acts on the selection among the lines as they are: not while they're being replaced.
            SelectionDock(
                approve = if (anyUnapproved) ({ approve(chosen()); selected = emptySet() }) else null,
                category = { bulkCategory = true },
                cleared = { withCurrentBudget(budget, vm) { vm.runCommand("workflow", bulkAction(chosen(), "status", "cleared", accountFilter)); selected = emptySet() } },
                flag = { value -> withCurrentBudget(budget, vm) { vm.runCommand("workflow", bulkAction(chosen(), "flag", value, accountFilter)); selected = emptySet() } },
                delete = askToDelete,
                more = { bulk = true }, flags = flags, modifier = Modifier.heldBack(page))
        }
    } })
    if (filtersOpen) FiltersSheet(budget, status, { status = it }, flagFilter, { flagFilter = it }, minimum, { minimum = it }, maximum, { maximum = it },
        order, { order = it }, category, { category = it }, categoryFilter, accountFilter.isBlank()) { filtersOpen = false }
    if (datesOpen) DatesSheet(datePreset, from, through, { p, f, t -> datePreset = p; from = f; through = t }) { datesOpen = false }
    // A list of ids from search isn't a rule to keep: Save view says why rather than saving it.
    val refusal = if (handoff?.ids != null) stringResource(R.string.search_register_not_savable) else null
    if (filing) NeedsCategorySheet(budget, vm) { filing = false }
    if (viewsOpen) SavedViewsSheet(savedViews, budget, viewState(), currentView, { currentView = it }, savable = refusal == null && (minimum.isBlank() || minimumAmount != null) && (maximum.isBlank() || maximumAmount != null),
        apply = ::applyView, refusal = refusal, names = categories, asking = asking) { viewsOpen = false }
    if (bulk) BulkActionsSheet(chosen(), budget, vm, anyUnapproved, close = { bulk = false },
        run = { operation, value ->
            val ids = chosen()
            if (operation == "approve") approve(ids) else withCurrentBudget(budget, vm) {
                vm.runCommand("workflow", bulkAction(ids, operation, value, accountFilter)) {
                    if (operation == "duplicate") toast(Words[R.string.bulk_duplicated, Words.count(R.plurals.report_transactions_count, ids.size.toLong())], true)
                }
            }
            bulk = false; selected = emptySet()
        },
        reimburse = { id -> reimbursing = id; bulk = false; selected = emptySet() }, delete = { bulk = false; askToDelete() }) { bulk = false; selected = emptySet() }
    reimbursing?.let { id -> ReimburseSheet(id, budget, summary, vm) { reimbursing = null } }
    if (bulkCategory) CategoryPickerSheet(budget, summary, LocalDate.now().toString().take(7), "", stringResource(R.string.bulk_categorize, "${selected.size}"), includeUnassigned = true, includePayment = false,
        onPick = { id -> withCurrentBudget(budget, vm) { vm.runCommand("workflow", bulkAction(chosen(), "category", id, accountFilter)); selected = emptySet() }; bulkCategory = false },
        // Subcategories are offered when every entry chosen can take one: unsplit spending from a budget account.
        children = ChildOffer(null, bulkTakesChild(budget, chosen())) { id, child ->
            withCurrentBudget(budget, vm) { vm.runCommand("workflow", bulkAction(chosen(), "category", id, accountFilter, child)); selected = emptySet() }; bulkCategory = false
        }) { bulkCategory = false }
    removingEstimate?.let { t ->
        LoanEstimateSheet(t.text("id"), t.text("accountId"), budget, vm, removed = { selected = emptySet() }) { removingEstimate = null }
    }
    if (confirmDelete) AlertDialog(onDismissRequest = { confirmDelete = false }, title = { Text(countText(R.plurals.delete_transactions_title, selected.size)) },
        text = { Text(stringResource(R.string.delete_transactions_message)) }, containerColor = ur.surface,
        confirmButton = { TextButton({ withCurrentBudget(budget, vm) { vm.runCommand("workflow", bulkAction(chosen(), "delete", "", accountFilter)); selected = emptySet() }; confirmDelete = false }) { Text(stringResource(R.string.common_delete), color = ur.negative) } },
        dismissButton = { TextButton({ confirmDelete = false }) { Text(stringResource(R.string.common_cancel)) } })
}

/**
 * The lines a search matched, inside their receipt's row (its tap and selection), under its words:
 * each its own category or transfer, memo, flag and amount, marked as the match. On a row washed as
 * chosen they're marked in the card's colour instead, so they don't vanish into the wash.
 */
@Composable
private fun MatchedLines(lines: List<MatchedLine>, chosen: Boolean) {
    Column(Modifier.fillMaxWidth().padding(end = ClearedColumn), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        lines.forEach { line ->
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(if (chosen) ur.surface else ur.accentSoft).padding(horizontal = 10.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically) {
                if (line.flag.isNotEmpty()) { FlagDot(line.flag, size = 10.dp); Spacer(Modifier.width(6.dp)) }
                Column(Modifier.weight(1f)) {
                    Text(Money.own(line.label), color = ur.text, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (line.memo.isNotEmpty()) Text(Money.own(line.memo), color = ur.muted, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Text(line.amountText, Modifier.padding(start = 8.dp).spokenAmounts(line.amountText), color = ur.text, style = MaterialTheme.typography.bodyMedium.merge(Tabular), maxLines = 1)
            }
        }
    }
}

/** Beside the register on a large screen, until a transaction is opened there. */
@Composable
private fun RegisterPaneHint(viewOnly: Boolean) {
    Box(Modifier.fillMaxSize().statusBarsPadding(), contentAlignment = Alignment.Center) {
        EmptyState(stringResource(R.string.register_pane_title), stringResource(if (viewOnly) R.string.household_view_only_detail else R.string.register_pane_detail))
    }
}

/** A date range as the register's pill shows it: "5 Oct 2026 – 4 Nov 2026", with the interface's month names. */
private fun dateRangeLabel(from: String, through: String): String {
    fun d(iso: String) = runCatching { Money.dated(LocalDate.parse(iso).format(Money.pattern("d MMM yyyy"))) }.getOrDefault(iso)
    return when {
        from.isNotBlank() && through.isNotBlank() -> Words[R.string.date_range, d(from), d(through)]
        from.isNotBlank() -> Words[R.string.date_range_from, d(from)]
        through.isNotBlank() -> Words[R.string.date_range_through, d(through)]
        else -> Words[R.string.date_any]
    }
}

private fun bulkAction(ids: Set<String>, operation: String, value: String, account: String, subcategory: String? = null) =
    JSONObject().put("action", JSONObject().put("type", "bulk").put("ids", JSONArray(ids.toList())).put("operation", operation).put("value", value).put("accountId", account.ifBlank { "all" })
        .also { action -> subcategory?.let { action.put("subcategoryId", it) } })

/** Whether every transaction in [ids] can take a subcategory with bulk categorize: unsplit, no transfer, from a budget account. */
internal fun bulkTakesChild(budget: JSONObject, ids: Set<String>): Boolean {
    if (ids.isEmpty()) return false
    val index = SubcategoryIndex.of(budget)
    val chosen = budget.rows("transactions").filter { it.text("id") in ids }
    return chosen.size == ids.size && chosen.all { t ->
        val splits = t.rows("splits")
        t.text("transferAccountId").isBlank() && splits.size == 1 && splits[0].text("transferAccountId").isBlank() && index.carries(t.text("accountId"), null)
    }
}

/** An account's type by name: as the engine reads it ([view]: its own, else the bank's), else as saved, else its kind's. */
internal fun accountTypeLabel(account: JSONObject, view: AccountView? = null) =
    accountTypes().firstOrNull { it.first == (view?.get(account.text("id"))?.type ?: account.text("accountType")) }?.second
    ?: when (account.text("kind")) { "credit" -> Words[R.string.account_kind_credit]; "tracking" -> Words[R.string.account_kind_tracking]; else -> Words[R.string.account_kind_cash] }

/** A band across the screen: a day's date, or a section's name. */
@Composable
internal fun Band(text: String, trailing: String? = null, open: Boolean? = null, onClick: (() -> Unit)? = null) {
    Column(Modifier.background(ur.surface2)) {
        Hairline()
        Row(Modifier.fillMaxWidth().then(if (onClick != null) Modifier.clickable(onClickLabel = if (open == true) stringResource(R.string.band_fold, text) else stringResource(R.string.band_show, text), onClick = onClick) else Modifier)
            .heightIn(min = 44.dp).padding(horizontal = Gutter), verticalAlignment = Alignment.CenterVertically) {
            if (open != null) Icon(if (open) Icons.Outlined.ExpandMore else Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.padding(end = 6.dp).size(20.dp), tint = ur.muted)
            // The title keeps its line; figures beside it in a narrow pane wrap onto a second line of their own.
            Text(text, fontSize = 16.sp, fontWeight = FontWeight.Bold, color = ur.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            trailing?.let { Text(it, Modifier.weight(1f).padding(start = 12.dp).spokenAmounts(it), color = ur.muted, fontWeight = FontWeight.SemiBold, style = Tabular, textAlign = TextAlign.End, maxLines = 3) }
        }
        Hairline()
    }
}

@OptIn(ExperimentalFoundationApi::class, androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun TransactionLine(line: TxLine, selecting: Boolean, selected: Boolean, open: () -> Unit, select: () -> Unit, toggleCleared: () -> Unit,
                            approve: () -> Unit, jump: () -> Unit, ahead: Boolean = false) {
    // Approved here and not saved yet ([ahead]) looks approved already.
    val approved = line.approved || ahead
    // Starting a selection opens a column for the checks: the lines ease over to make room rather than jumping.
    val start by animateDpAsState(if (selecting) 12.dp else Gutter, tween(220), label = "selection inset")
    Column(Modifier.chosenWash(selected, ur.accentSoft, ur.surface).then(if (line.future) Modifier.alpha(.6f) else Modifier)) {
        Row(Modifier.fillMaxWidth().testTag("tx:${line.id}").combinedClickable(onClick = open, onLongClick = select, onClickLabel = if (selecting) stringResource(R.string.selection_select) else stringResource(R.string.transaction_edit))
            .padding(start = start, end = 10.dp, top = 9.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            AnimatedVisibility(selecting, enter = expandHorizontally(tween(220), expandFrom = Alignment.Start) + fadeIn(tween(160, delayMillis = 60)),
                exit = shrinkHorizontally(tween(220), shrinkTowards = Alignment.Start) + fadeOut(tween(120))) {
                ChoiceMark(selected, Modifier.padding(end = 10.dp))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(5.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (line.transfer) Box(Modifier.padding(end = 8.dp).size(26.dp).clip(RoundedCornerShape(7.dp)).background(ur.accentSoft)
                        .clickable(enabled = !selecting, onClickLabel = stringResource(R.string.transfer_open_other_account), onClick = jump), contentAlignment = Alignment.Center) {
                        Icon(if (line.card) Icons.Outlined.CreditCard else Icons.Outlined.SwapHoriz, null, Modifier.size(16.dp), tint = ur.accent)
                    }
                    if (line.flag.isNotBlank()) FlagDot(line.flag, Modifier.padding(end = 6.dp), 10.dp)
                    val payeeInk by animateColorAsState(if (!approved) ur.accent else ur.text, tween(260), label = "payee")
                    Text(Money.own(line.payee), Modifier.weight(1f), fontSize = 16.5.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        color = payeeInk)
                    Text(line.amountText, Modifier.padding(start = 8.dp).spokenAmounts(line.amountText), fontSize = 16.5.sp, fontWeight = FontWeight.SemiBold,
                        color = if (line.amount > 0) ur.positive else ur.text, style = Tabular, maxLines = 1)
                    // Cleared sits beside the amount it's about, in a column of its own.
                    ClearedMark(line.cleared, Modifier.padding(start = 6.dp).testTag("tx-cleared:${line.id}"), onClick = if (selecting || line.cleared == "reconciled") null else toggleCleared)
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    // Each chip readable to at least "Groceries ›…": chips that don't fit beside each other go
                    // on to another line rather than shrinking to nothing, and the account's name gives way first.
                    val scale = LocalDensity.current.fontScale.coerceIn(1f, 2f)
                    FlowRow(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        line.chips.forEach { chip ->
                            if (chip.kind == ChipNeeds) TagChip(chip.text, fill = ur.attention.copy(alpha = if (ur.dark) .25f else 1f), color = if (ur.dark) ur.attention else ur.onAttention)
                            // Money back keeps its few words whole.
                            else if (chip.kind == ChipBack) TagChip(chip.text, Modifier.widthIn(max = 180.dp * scale), fill = ur.positiveSoft, color = ur.positive)
                            else TagChip(chip.text, if (chip.kind == ChipMore) Modifier else Modifier.widthIn(max = ChipWidest * scale))
                        }
                    }
                    if (line.accountName.isNotBlank()) Text(Money.own(line.accountName), Modifier.padding(start = 8.dp).widthIn(max = AccountWidest), color = ur.muted, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    // Approving is a labelled button under the amount, so it never reads as a second cleared mark.
                    // Tapped, it turns green with its tick for a beat, then shrinks away rather than vanishing.
                    // It comes back a beat after a selection ends, by when the rows that selection approved have gone.
                    AnimatedVisibility(!approved && !selecting, enter = fadeIn(tween(180, delayMillis = 200)) + expandHorizontally(tween(220, delayMillis = 200)),
                        exit = if (approved && !selecting) fadeOut(tween(140, delayMillis = 180)) + shrinkHorizontally(tween(240, delayMillis = 180))
                        else fadeOut(tween(140)) + shrinkHorizontally(tween(240))) {
                        val fill by animateColorAsState(if (approved) ur.positiveSoft else ur.accentSoft, tween(160), label = "approve fill")
                        val ink by animateColorAsState(if (approved) ur.positive else ur.accent, tween(160), label = "approve ink")
                        val tick by animateFloatAsState(if (approved) 1.25f else 1f, spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium), label = "approve tick")
                        Row(Modifier.padding(start = 8.dp).height(26.dp).clip(RoundedCornerShape(13.dp)).background(fill).testTag("tx-approve:${line.id}")
                            .clickable(enabled = !approved, role = Role.Button, onClick = approve).padding(start = 8.dp, end = 10.dp), verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                            Icon(Icons.Outlined.Check, null, Modifier.size(15.dp).graphicsLayer { scaleX = tick; scaleY = tick }, tint = ink)
                            Text(stringResource(R.string.common_approve), color = ink, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
                        }
                    }
                    Spacer(Modifier.width(ClearedColumn))
                }
                if (line.memo.isNotBlank()) Text(Money.own(line.memo), Modifier.padding(end = ClearedColumn), color = ur.muted, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                // Search's matched lines: the row's own, above its divider, in its tap and selection.
                if (line.matched.isNotEmpty()) MatchedLines(line.matched, selected)
            }
        }
        Hairline(start = Gutter)
    }
}

/** The cleared mark's column at a row's end: its 28dp and the 6dp before it. Lines under the amount stop short of it. */
private val ClearedColumn = 34.dp

private fun splitName(t: JSONObject, part: JSONObject, categories: Map<String, String>, uncategorized: Uncategorized, subcategories: SubcategoryIndex) = when {
    part.text("transferAccountId").isNotBlank() -> Words[R.string.transfer_label]
    // Money in with no category is income, for Unassigned, marked or not.
    uncategorized.unassigned(t, part) -> Words[R.string.category_unassigned]
    else -> subcategories.lineName(t, part) ?: Words[R.string.category_uncategorized]
}

/** A scheduled transaction atop the list: payee and amount, category and next date, Enter and Skip. */
@Composable
private fun ScheduleLine(schedule: JSONObject, budget: JSONObject, categories: Map<String, String>, currency: String, accountFilter: String,
                         edit: () -> Unit, vm: BudgetViewModel, last: Boolean) {
    val t = schedule.optJSONObject("transaction") ?: JSONObject()
    val amount = if (accountFilter.isNotBlank() && t.text("transferAccountId") == accountFilter) -t.optLong("amount") else t.optLong("amount")
    val paused = schedule.optBoolean("paused")
    var menu by remember { mutableStateOf(false) }
    val today = LocalDate.now().toString()
    val split = t.rows("splits")
    val unassigned = remember(budget, t) { split.firstOrNull()?.let { Uncategorized(budget).unassigned(t, it) } == true }
    val category = when {
        split.size > 1 -> stringResource(R.string.category_split)
        unassigned -> stringResource(R.string.category_to_unassigned)
        else -> split.firstOrNull()?.let { SubcategoryIndex.of(budget).lineName(t, it) }
    }
    val transferName = remember(budget, t) { budget.row("accounts", t.text("transferAccountId"))?.text("name") }
    Column(Modifier.background(ur.surface).then(if (paused) Modifier.alpha(.55f) else Modifier)) {
        Row(Modifier.fillMaxWidth().clickable(onClick = edit).padding(start = Gutter, end = 6.dp, top = 10.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Outlined.Repeat, null, Modifier.size(18.dp), tint = ur.muted)
            Text(t.text("payee").ifBlank { transferName?.let { stringResource(R.string.transfer_to_account, it) } ?: stringResource(R.string.schedule_unnamed_short) },
                Modifier.weight(1f).padding(start = 8.dp), fontSize = 16.5.sp, fontWeight = FontWeight.SemiBold, color = ur.text2, maxLines = 2, overflow = TextOverflow.Ellipsis)
            val shownAmount = Money.signed(amount, currency)
            Text(shownAmount, Modifier.padding(end = 10.dp).spokenAmounts(shownAmount), fontSize = 16.5.sp, fontWeight = FontWeight.SemiBold,
                color = if (amount > 0) ur.positive else ur.text2, style = Tabular)
        }
        // The category and date beside the actions while both fit whole; in a narrow list the actions go under them.
        BesideOrUnder(Modifier.fillMaxWidth().padding(start = Gutter, end = 4.dp, bottom = 8.dp), gap = 6.dp, underAtEnd = true, whole = true, start = { Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (category != null) TagChip(category, Modifier.weight(1f, fill = false))
            Text(if (paused) stringResource(R.string.schedule_paused) else if (schedule.text("nextDate") <= today) stringResource(R.string.schedule_due_on, Money.date(schedule.text("nextDate")))
                else Money.date(schedule.text("nextDate")),
                color = if (!paused && schedule.text("nextDate") <= today) ur.warning else ur.muted, fontSize = 14.sp, maxLines = 1)
        } }) { Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            if (!paused) {
                SmallAction(stringResource(R.string.schedule_enter), { vm.runCommand("applySchedules", JSONObject().put("through", today).put("selected", schedule.text("id"))) }, primary = true)
                SmallAction(stringResource(R.string.schedule_skip), { vm.runCommand("applySchedules", JSONObject().put("through", today).put("selected", schedule.text("id")).put("skip", true)) })
            }
            Box {
                IconButton({ menu = true }, Modifier.size(36.dp)) { Icon(Icons.Outlined.MoreHoriz, stringResource(R.string.schedule_actions), Modifier.size(18.dp), tint = ur.muted) }
                UrMenu(menu, { menu = false }) {
                    UrMenuItem(text = { Text(stringResource(R.string.common_edit)) }, leadingIcon = { Icon(Icons.Outlined.Edit, null) }, onClick = { edit(); menu = false })
                    UrMenuItem(text = { Text(if (paused) stringResource(R.string.schedule_resume) else stringResource(R.string.schedule_pause)) }, leadingIcon = { Icon(if (paused) Icons.Outlined.PlayArrow else Icons.Outlined.Pause, null) },
                        onClick = { withCurrentBudget(budget, vm) { vm.setSchedulePaused(schedule.text("id"), !paused) }; menu = false })
                    UrMenuItem(text = { Text(stringResource(R.string.common_delete), color = ur.negative) }, leadingIcon = { Icon(Icons.Outlined.DeleteOutline, null, tint = ur.negative) },
                        onClick = { withCurrentBudget(budget, vm) { vm.deleteSchedule(schedule.text("id")) }; menu = false })
                }
            }
        } }
        if (!last) Hairline(start = Gutter)
    }
}

/** An account's balances above its transactions: working balance, cleared and uncleared, and its actions. */
@Composable
private fun AccountSummaryCard(account: JSONObject, total: JSONObject?, currency: String, reconcile: () -> Unit, importFile: () -> Unit, edit: () -> Unit, pay: (() -> Unit)?,
                               modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(ur.surface).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(stringResource(R.string.account_working_balance), color = ur.muted, style = MaterialTheme.typography.bodyMedium)
        val working = money(total?.optLong("balance") ?: 0, currency)
        Text(working, Modifier.spokenAmounts(working), fontSize = 28.sp, fontWeight = FontWeight.ExtraBold, style = Tabular,
            color = if ((total?.optLong("balance") ?: 0) < 0) ur.negative else ur.text)
        Row(horizontalArrangement = Arrangement.spacedBy(24.dp)) {
            Figure(stringResource(R.string.balance_cleared), money(total?.optLong("cleared") ?: 0, currency))
            Figure(stringResource(R.string.balance_uncleared), money(total?.optLong("uncleared") ?: 0, currency))
            // A card with a limit: the engine's credit left, the limit plus the balance (below zero when over it).
            if (total != null && !total.isNull("creditLeft")) Figure(stringResource(R.string.account_credit_left), money(total.optLong("creditLeft"), currency))
        }
        if (pay != null && !account.optBoolean("archived")) PrimaryButton(stringResource(R.string.card_make_payment), pay, Modifier.fillMaxWidth(), icon = Icons.Outlined.CreditCard)
        // Side by side while each fits on one line, with their symbols where there's room for them too; at
        // the largest text each on its own line.
        BoxWithConstraints {
            val open = !account.optBoolean("archived")
            val names = listOf(stringResource(R.string.reconcile_action), stringResource(R.string.account_import), stringResource(R.string.common_edit))
            val measurer = rememberTextMeasurer()
            val style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold)
            val gap = 8.dp
            val sides = 10.dp
            val density = LocalDensity.current
            val widest = remember(names, style, density) { with(density) { names.maxOf { measurer.measure(it, style).size.width }.toDp() } }
            val room = (maxWidth - gap * 2) / 3 - sides * 2 - 1.dp
            val symbols = widest + ButtonSymbolRoom <= room || widest > room
            EvenOrStacked(gap = gap) {
                SecondaryButton(names[0], reconcile, enabled = total != null && open, icon = Icons.Outlined.Lock.takeIf { symbols }, sides = sides)
                SecondaryButton(names[1], importFile, enabled = open, icon = Icons.Outlined.FileDownload.takeIf { symbols }, sides = sides)
                val editName = stringResource(R.string.account_edit)
                SecondaryButton(names[2], edit, Modifier.semantics { contentDescription = editName }, icon = Icons.Outlined.Edit.takeIf { symbols }, sides = sides)
            }
        }
    }
}

/** The selection's actions, on the same glass as the tab bar whose place they take. */
@Composable
private fun SelectionDock(approve: (() -> Unit)?, category: () -> Unit, cleared: () -> Unit, flag: (String) -> Unit, delete: () -> Unit, more: () -> Unit,
                          flags: List<Pair<String, String>>, modifier: Modifier = Modifier) {
    val shape = RoundedCornerShape(32.dp)
    var flagMenu by remember { mutableStateOf(false) }
    Row(modifier.navigationBarsPadding().padding(start = 12.dp, end = 12.dp, bottom = 10.dp).fillMaxWidth().height(66.dp)
        .floating(shape, ur.dark, ur.border).clip(shape).background(ur.glass).border(0.5.dp, ur.border, shape).padding(5.dp)) {
        @Composable
        fun RowScope.Action(label: String, icon: androidx.compose.ui.graphics.vector.ImageVector, tint: Color = ur.text, onClick: () -> Unit) {
            Column(Modifier.weight(1f).fillMaxHeight().clip(RoundedCornerShape(28.dp)).clickable(role = Role.Button, onClickLabel = label, onClick = onClick),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                Icon(icon, null, Modifier.size(22.dp), tint = tint)
                Text(label, fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold, color = tint, maxLines = 1)
            }
        }
        // Approve only appears when something selected is waiting for it.
        if (approve != null) Action(stringResource(R.string.common_approve), Icons.Outlined.ThumbUp, onClick = approve)
        Action(stringResource(R.string.category_label), Icons.Outlined.Category, onClick = category)
        Action(stringResource(R.string.status_cleared), Icons.Outlined.CheckCircle, onClick = cleared)
        Box(Modifier.weight(1f)) {
            Row { Action(stringResource(R.string.flag_label), Icons.Outlined.Flag) { flagMenu = true } }
            UrMenu(flagMenu, { flagMenu = false }) {
                UrMenuItem(text = { Text(stringResource(R.string.flag_none)) }, leadingIcon = { Icon(Icons.Outlined.OutlinedFlag, null) }, onClick = { flag(""); flagMenu = false })
                flags.forEach { (id, name) -> UrMenuItem(text = { Text(Money.own(name)) }, leadingIcon = { FlagDot(id, size = 14.dp) }, onClick = { flag(id); flagMenu = false }) }
            }
        }
        Action(stringResource(R.string.common_delete), Icons.Outlined.DeleteOutline, ur.negative, delete)
        Action(stringResource(R.string.tab_more), Icons.Outlined.MoreHoriz, onClick = more)
    }
}

@Composable
private fun FiltersSheet(budget: JSONObject, status: String, setStatus: (String) -> Unit, flag: String, setFlag: (String) -> Unit,
                         minimum: String, setMinimum: (String) -> Unit, maximum: String, setMaximum: (String) -> Unit,
                         order: String, setOrder: (String) -> Unit, category: String, setCategory: (String) -> Unit, openedCategory: String, allowCategory: Boolean, close: () -> Unit) {
    val categories = remember(budget, languageKey()) { listOf("" to Words[R.string.category_all], "__none" to Words[R.string.category_needed], Unassigned to Words[R.string.category_unassigned]) + budget.rows("categories").map { it.text("id") to it.text("name") } }
    FormDialog(stringResource(R.string.filters_title), close, confirm = stringResource(R.string.common_done), onConfirm = close) {
        Choice(stringResource(R.string.status_label), status, listOf("" to stringResource(R.string.status_any), "uncleared" to stringResource(R.string.status_uncleared),
            "cleared" to stringResource(R.string.status_cleared), "reconciled" to stringResource(R.string.status_reconciled), "notReconciled" to stringResource(R.string.status_not_reconciled),
            "approval" to stringResource(R.string.status_needs_approval)), setStatus)
        if (allowCategory) Choice(stringResource(R.string.category_label), category, categories, setCategory)
        Choice(stringResource(R.string.flag_label), flag, listOf("" to stringResource(R.string.flag_any_or_none), "__any" to stringResource(R.string.flag_flagged), "__none" to stringResource(R.string.flag_not_flagged)) + flagChoices(budget), setFlag)
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Box(Modifier.weight(1f)) { Field(minimum, setMinimum, stringResource(R.string.amount_at_least), true) }
            Box(Modifier.weight(1f)) { Field(maximum, setMaximum, stringResource(R.string.amount_at_most), true) }
        }
        Text(stringResource(R.string.filters_amount_help), color = ur.muted, style = MaterialTheme.typography.bodySmall)
        Choice(stringResource(R.string.sort_label), order, listOf("newest" to stringResource(R.string.sort_newest), "oldest" to stringResource(R.string.sort_oldest),
            "amount" to stringResource(R.string.amount_label), "payee" to stringResource(R.string.payee_label)), setOrder)
        // Clearing goes back to the category the register was opened on, which isn't a filter set here.
        TextButton({ setStatus(""); setFlag(""); setMinimum(""); setMaximum(""); setOrder("newest"); if (allowCategory) setCategory(openedCategory) }) {
            Text(stringResource(R.string.filters_clear), color = ur.negative)
        }
    }
}

/** Dates: the desktop's presets, or a range of your own. */
@Composable
private fun DatesSheet(preset: String, from: String, through: String, set: (String, String, String) -> Unit, close: () -> Unit) {
    var custom by remember { mutableStateOf(false) }
    var start by remember { mutableStateOf(from.ifBlank { LocalDate.now().minusMonths(1).toString() }) }
    var end by remember { mutableStateOf(through.ifBlank { LocalDate.now().toString() }) }
    UrSheet(close) {
        SheetHeader(stringResource(R.string.dates_title), close, if (custom) stringResource(R.string.common_apply) else null, if (custom) ({ val (a, b) = if (start <= end) start to end else end to start; set("custom", a, b); close() }) else null)
        Column(Modifier.padding(horizontal = Gutter).padding(bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            ListCard {
                // The one chosen is marked by its rule, never by dates that happen to match a preset.
                ListRow(stringResource(R.string.date_any), onClick = { set("all", "", ""); close() }, chevron = false, divider = true,
                    trailing = if (preset == "all") ({ Icon(Icons.Outlined.Check, null, tint = ur.accent) }) else null)
                datePresets.forEach { (id, label) ->
                    ListRow(stringResource(label), onClick = { val (a, b) = datePreset(id); set(id, a, b); close() }, chevron = false, divider = true,
                        trailing = if (preset == id) ({ Icon(Icons.Outlined.Check, null, tint = ur.accent) }) else null)
                }
                ListRow(stringResource(R.string.range_custom), titleColor = ur.accent, onClick = { custom = true }, chevron = false,
                    trailing = if (preset == "custom") ({ Icon(Icons.Outlined.Check, null, tint = ur.accent) }) else null)
            }
            if (custom) {
                DateField(start, { start = it }, stringResource(R.string.date_from))
                DateField(end, { end = it }, stringResource(R.string.date_through))
            }
        }
    }
}

/**
 * A split line as it's edited. [original] is the saved line it came from, with all it carries (its
 * id, what it pays back, its bank ids), or an empty one for a new line. [auto] is a new last line
 * the user hasn't typed an amount into: it takes what the others leave of the total ([balanced]).
 */
internal data class SplitDraft(val original: JSONObject, val category: String, val amount: String, val memo: String, val transfer: String = "", val payee: String = "", val transferStatus: String = "uncleared",
                               val auto: Boolean = false, val key: String = UUID.randomUUID().toString(),
                               /** The line's subcategory, chosen with its category (its saved line's own until changed). */
                               val subcategory: String? = null)

/** The lines as a new split starts: the line there was ([single], with all it carries, and its memo) holding the whole total in the
 * category chosen so far, and a clean line for the rest. */
internal fun firstSplit(single: JSONObject?, category: String, total: Long, subcategory: String? = SplitIdentity.child(single, category)) =
    listOf(SplitDraft(single?.copyJson() ?: JSONObject(), category, amountText(total), single?.text("memo").orEmpty(), subcategory = subcategory), SplitDraft(JSONObject(), "", amountText(0), "", auto = true))

/** The one line left when a split goes back to one category, as the form keeps it: the saved line it is (none for a new line), with its memo. */
internal fun survivingLine(rows: List<SplitDraft>): JSONObject? {
    val left = rows.firstOrNull() ?: return null
    if (left.original.length() == 0 && left.memo.isEmpty()) return null
    return left.original.copyJson().also { if (left.memo.isNotEmpty() || it.has("memo")) it.put("memo", left.memo) }
}

/** The transaction's one line with [category] ("" for none, Unassigned) and [subcategory] (by default the saved line's own while its
 * category stays), built on the line it keeps ([single]: never another line's records). */
internal fun singleLine(single: JSONObject?, category: String, cents: Long, subcategory: String? = SplitIdentity.child(single, category)): JSONObject =
    SplitIdentity.withChild(SplitIdentity.kept(single, category), subcategory.takeIf { category.isNotBlank() && category != Unassigned })
        .put("categoryId", if (category.isBlank() || category == Unassigned) JSONObject.NULL else category)
        .put("unassigned", category == Unassigned).put("amount", cents)

/** A split line as saved: its own saved line's fields, never another's. */
internal fun splitLine(part: SplitDraft, sign: Long): JSONObject =
    SplitIdentity.withChild(SplitIdentity.kept(part.original, part.category), part.subcategory.takeIf { part.category.isNotBlank() && part.category != Unassigned }).put("categoryId", if (part.category.isBlank() || part.category == Unassigned) JSONObject.NULL else part.category)
        .put("unassigned", part.category == Unassigned).put("amount", amountValue(part.amount) * sign).put("memo", part.memo).put("payee", part.payee.ifBlank { null } ?: JSONObject.NULL)
        .put("transferAccountId", part.transfer.ifBlank { null } ?: JSONObject.NULL).put("transferStatus", if (part.transfer.isNotEmpty()) part.transferStatus else JSONObject.NULL)

/** The lines with their last, while the user hasn't typed into it, holding what the others leave of [total] (none when they're over it). */
private fun balanced(rows: List<SplitDraft>, total: Long): List<SplitDraft> {
    val last = rows.lastOrNull()?.takeIf { it.auto } ?: return rows
    val others = rows.dropLast(1).sumOf { runCatching { amountValue(it.amount) }.getOrDefault(0L) }
    return rows.dropLast(1) + last.copy(amount = amountText(maxOf(0L, total - others)))
}

/**
 * Adding or editing a transaction takes the whole screen, as YNAB's app does: Outflow or Inflow, the
 * amount large on the keypad (digits fill in as cents and it does sums), then the payee, category,
 * account and date as rows of a card, and the rest in a second card. Without [categorizeTransfers]
 * a transfer takes no category even across the budget's edge: what a bank text's review can add.
 * Its tour (the amount, the payee, a transfer, the category, cleared, splitting) is its ?'s, and starts
 * by itself once when [fromGuide] opened it (the first month's or the check-in's Add a transaction) or
 * on the practice budget (formTourStarts). [extraFields] are another form's own (a schedule's repeat),
 * handed what drops the draft kept for this form: for an action of theirs that closes it, as Cancel does.
 */
@Composable
internal fun TransactionDialog(original: JSONObject?, budget: JSONObject, initialAccount: String, vm: BudgetViewModel, close: () -> Unit, saveOverride: ((JSONObject) -> Unit)? = null, dialogTitle: String? = null, extraFields: (@Composable (dropDraft: () -> Unit) -> Unit)? = null,
                               summary: JSONObject? = null, host: FormHost? = null, categorizeTransfers: Boolean = true, fromGuide: Boolean = false,
                               /** A new transaction's payee, category, account and amount (cents), filled in by a widget (Quick add, the keypad) or a shopping run. */
                               prefill: JSONObject? = null,
                               /** Nothing saved yet: a new schedule's [original] is only its start. Its payee's category is suggested, as a new transaction's is. */
                               fresh: Boolean = original == null,
                               /** Whether the category list offers subcategories. A bank text's review keeps the form parent-only and puts its
                                * own choice in [extraFields] ([SubcategoryReviewPicker]); a saved line's own child stays while its category does. */
                               allowSubcategories: Boolean = true,
                               /** Whether the [extraFields] hold a change of their own, asked about with the form's when it's left. */
                               changedOutside: Boolean = false) {
    val placed = host ?: if (wideWindow()) FormHost.SideWindow else FormHost.Screen
    val formTour = rememberFormTour(FormTours.TRANSACTION, fromGuide, isPracticeBudget(budget))
    val pane = (placed as? FormHost.Beside)?.pane
    val editorState by vm.state.collectAsStateWithLifecycle()
    val openedBudget = remember { budget }
    val openedIdentity = remember { vm.state.value.budgetIdentity }
    val checkpoint = remember { EditorCheckpoint(openedIdentity, "transaction", original ?: JSONObject(), vm::notifyError) }
    val saved = { checkpoint.discard(); close() }
    val requestRating = LocalRating.current
    val posted = {
        saved()
        if (original == null && !fromGuide) requestRating()
    }
    // A new transaction's id, made once for the form: saving it again saves the same one, never a second.
    val newId = remember { UUID.randomUUID().toString() }
    // Read once: the form doesn't follow every state emission while it's open.
    val summary = summary ?: remember { vm.state.value.summary }
    val accounts = remember(budget, original) { val used = original?.rows("splits")?.map { it.text("transferAccountId") }.orEmpty().toSet(); budget.rows("accounts").filter { !it.optBoolean("archived") || it.text("id") == original?.text("accountId") || it.text("id") == original?.text("transferAccountId") || it.text("id") in used } }
    val currency = budget.text("currency")
    val flags = remember(budget, languageKey()) { flagChoices(budget) }
    // Payees most used first, each with its usual category, worked out once off the main thread.
    val payees by produceState(emptyList<PayeeInfo>(), budget) { value = runCatching { payees(vm.read("payees", payeesRead()), budget).list }.getOrDefault(emptyList()) }
    val toast = LocalToast.current
    val toasts = LocalToasts.current
    // A widget's payee, category and account apply to a new transaction, each only while it's still in the budget.
    val filled = prefill?.takeIf { original == null }
    val filledAccount = filled?.text("accountId")?.takeIf { id -> accounts.any { it.text("id") == id } }
    // What the transaction opened doesn't say (a new schedule's has no account or amount yet) starts as a new one's does: the usual account, money out.
    // The usual account, the engine's (accountView's purchaseDefault): an open register's, else the first budget account,
    // Cash then Credit; with none, chosen. It's filled in as soon as the engine says, unless one was chosen first.
    var account by remember { mutableStateOf(original?.takeIf { it.has("accountId") }?.text("accountId") ?: filledAccount ?: "") }
    var usual by remember { mutableStateOf<String?>(null) }
    if (original?.has("accountId") != true && filledAccount == null) LaunchedEffect(Unit) {
        val purchase = JSONObject().apply { if (initialAccount.isNotBlank()) put("scope", initialAccount) }
        runCatching { vm.accountView(purchase) }.getOrNull()?.purchaseDefault?.let { if (account.isEmpty()) { account = it; usual = it } }
    }
    val accountsView = rememberAccountView(vm, budget)
    var payee by remember { mutableStateOf(original?.text("payee") ?: filled?.text("payee") ?: "") }
    var date by remember { mutableStateOf(original?.text("date") ?: LocalDate.now().toString()) }
    var memo by remember { mutableStateOf(original?.text("memo") ?: "") }
    // The keypad widget's amount is already typed: the form opens on its other fields, with the keypad put away.
    val filledAmount = filled?.optLong("amount")?.takeIf { it > 0 }
    val pad = rememberPad(original?.optLong("amount")?.let { abs(it) } ?: filledAmount)
    var keypad by remember { mutableStateOf(original == null && filledAmount == null) }
    var direction by remember { mutableStateOf(if ((original?.takeIf { it.has("amount") }?.optLong("amount") ?: -1) >= 0) "in" else "out") }
    val startCleared = LocalPreferences.current.newCleared
    var status by remember { mutableStateOf(original?.text("status") ?: if (startCleared) "cleared" else "uncleared") }
    // Nothing dated ahead has cleared yet: a new one moved ahead goes uncleared, until the switch is set by hand.
    var statusSet by remember { mutableStateOf(false) }
    var transfer by remember { mutableStateOf(original?.text("transferAccountId") ?: "") }
    var peerStatus by remember { mutableStateOf(original?.text("transferStatus", "uncleared") ?: "uncleared") }
    var flag by remember { mutableStateOf(original?.text("flag") ?: "") }
    var approved by remember { mutableStateOf(original?.optBoolean("approved", true) ?: true) }
    var splitMode by remember { mutableStateOf((original?.rows("splits")?.size ?: 0) > 1) }
    // Income with no category opens on Unassigned, marked or not, as the money counts it.
    // A category wins over a mark left from before it was given one: saving keeps the category.
    val unassignedLine = remember(budget) { Uncategorized(budget) }.let { u -> { part: JSONObject -> original != null && u.unassigned(original, part) } }
    // The category and where it came from (PayeeChoices): on a new transaction one the payee suggested follows the payee until a
    // category is chosen by hand; a widget's, a saved transaction's and a split's stay.
    var choice by remember { mutableStateOf(PayeeChoices.opening(fresh, original?.rows("splits")?.size ?: 0,
        original?.rows("splits")?.firstOrNull()?.let { if (unassignedLine(it)) Unassigned else it.text("categoryId") }.orEmpty(),
        filled?.text("categoryId")?.takeIf { budget.row("categories", it) != null }.orEmpty(),
        ownChild = original?.rows("splits")?.firstOrNull()?.text("subcategoryId"))) }
    val category = choice.category
    // The saved line the one category keeps, with all it carries (none for a new one); after a split goes back to one line, that line.
    var single by remember { mutableStateOf(original?.rows("splits")?.singleOrNull()?.copyJson()) }
    // Split lines are each one's share of the total, entered without a sign, as on the desktop.
    val splitSign = if ((original?.optLong("amount") ?: 0) < 0) -1 else 1
    var splitRows by remember { mutableStateOf(original?.rows("splits")?.map { SplitDraft(it, if (unassignedLine(it)) Unassigned else it.text("categoryId"), amountText(it.optLong("amount") * splitSign), it.text("memo"), it.text("transferAccountId"), it.text("payee"), it.text("transferStatus", "uncleared"), subcategory = it.text("subcategoryId").ifBlank { null }) }.orEmpty()) }
    var repeat by remember { mutableStateOf("never") }
    var repeatMenu by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var confirmDelete by remember { mutableStateOf(false) }
    // Deleting a planned loan's estimated charge asks what removing it takes instead (brief 06).
    var removingEstimate by remember { mutableStateOf(false) }
    var picker by remember { mutableStateOf<String?>(null) }
    var splitPicker by remember { mutableStateOf<Int?>(null) }
    var flagMenu by remember { mutableStateOf(false) }
    // Money back, for a transaction already in the budget: what came back for it as an expense, or the
    // expenses it pays back. Read from the budget as saved, as the Reimburse sheet works on it.
    val reimbursements = if (original != null && saveOverride == null) rememberReimbursements(vm, budget, original.text("id")) else null
    var reimbursing by remember { mutableStateOf<String?>(null) }
    val accountName = { id: String -> budget.row("accounts", id)?.text("name") }
    val unassignedName = stringResource(R.string.category_unassigned)
    fun categoryName(id: String) = when (id) { "" -> null; Unassigned -> unassignedName; else -> budget.row("categories", id)?.text("name") }
    // Subcategories (Request 35): offered where the line can carry one, shown as the category's path while the child holds.
    val subcategories = remember(budget) { SubcategoryIndex.of(budget) }
    fun carries(lineTransfer: String = "") = allowSubcategories && subcategories.carries(account, lineTransfer.ifBlank { transfer }.ifBlank { null })
    fun holds(id: String, child: String?, lineTransfer: String = "") = child != null && subcategories.get(child)?.categoryId == id && carries(lineTransfer)
    fun lineLabel(id: String, child: String?, lineTransfer: String = "") =
        if (holds(id, child, lineTransfer)) subcategories.pathText(subcategories.get(child!!)!!) else categoryName(id)
    val today = LocalDate.now().toString()
    val schedule = saveOverride == null && date > today && status == "uncleared" && (transfer.isBlank() || peerStatus == "uncleared")
    // Repeat makes a new transaction a schedule too; it's offered while adding one.
    val repeatable = original == null && saveOverride == null
    // A transfer between two budget accounts (or two tracking ones) moves money without a category.
    val needsCategory = remember(budget, account, transfer) {
        transfer.isBlank() || categorizeTransfers && budget.row("accounts", account)?.let(AccountTypes::onBudget) != budget.row("accounts", transfer)?.let(AccountTypes::onBudget)
    }
    // Money in with a category is a refund to it; a transfer out to a tracking account is spending, so it takes one.
    val tracking = { id: String -> budget.row("accounts", id)?.let(AccountTypes::onBudget) == false }
    val refunds = refundLine(direction, category.isNotBlank() && category != Unassigned, transfer.isNotBlank(), splitMode)
    val leaves = transfer.isNotBlank() && needsCategory && leavesBudget(direction, tracking(account), tracking(transfer))
    // A new transaction's category comes from the engine's suggestions for this budget (payee_choice.rs), looked up when a
    // payee is chosen and again before saving. One for an earlier revision is never used.
    var choices by remember { mutableStateOf<PayeeChoices.Projection?>(null) }
    DisposableEffect(budget) {
        choices = null
        val job = if (fresh) vm.query("payeeChoices", onError = {}) { choices = PayeeChoices.Projection(it) } else null
        onDispose { job?.cancel() }
    }
    var committedPayee by remember { mutableStateOf(payee) }
    fun keyFor(name: String) = PayeeChoices.key(PayeeChoices.context(accountsView, account, transfer), if (direction == "in") "inflow" else "outflow", name)
    // Money in or out, another account or a transfer: the payee chosen last is looked up again; and a lookup waiting for the
    // engine takes its answer when it comes.
    val lookup = keyFor(committedPayee)
    LaunchedEffect(lookup) { choice = PayeeChoices.reevaluated(choice, lookup, choices) }
    LaunchedEffect(choices) { choices?.let { found -> choice.pending?.let { choice = PayeeChoices.answered(choice, it, found) } } }
    val rawDraft = JSONObject().put("account", account).put("payee", payee).put("date", date).put("memo", memo)
        .put("amountExpression", pad.text).put("direction", direction).put("status", status).put("transfer", transfer)
        .put("peerStatus", peerStatus).put("flag", flag).put("approved", approved).put("splitMode", splitMode)
        .put("category", category).put("categoryChoice", choice.draft().put("payee", committedPayee))
        .put("repeat", repeat).put("splits", JSONArray(splitRows.map {
            JSONObject().put("category", it.category).put("amount", it.amount).put("memo", it.memo)
                .put("transfer", it.transfer).put("payee", it.payee).put("transferStatus", it.transferStatus)
                .also { line -> it.original.text("id").takeIf(String::isNotBlank)?.let { id -> line.put("line", id) } }
        }))
    if (original == null && saveOverride == null) {
        rawDraft.put("draftVersion", 1).put("purchaseId", newId).put("cents", pad.cents ?: JSONObject.NULL)
            .put("child", choice.subcategory.orEmpty()).put("unassigned", category == Unassigned)
    }
    SideEffect { checkpoint.save(rawDraft) }
    // Beside the register, the app asks before dropping changes when another row or tab is chosen. What
    // it opened with is kept wherever the form is, so folding and unfolding the phone doesn't forget it.
    val opened = remember { rawDraft.toString() }
    // The usual account the engine filled in is part of how the form opened, not a change.
    val opening = remember(usual) { usual?.let { JSONObject(opened).put("account", it).toString() } ?: opened }
    val dirty = rawDraft.toString() != opening || changedOutside
    if (pane != null) SideEffect { pane.dirty = dirty; pane.discard = checkpoint::discard }
    val cancel = rememberLeave(dirty) { checkpoint.discard(); close() }
    // Half open on a table, the keypad keeps to the flat half below the fold and the form stays above it.
    // The form's foot is measured all along, so it's current the moment the phone is set on a table.
    val table = tableTop()
    val density = androidx.compose.ui.platform.LocalDensity.current
    var formBottom by remember { mutableStateOf<Float?>(null) }
    val save: () -> Unit = {
        runCatching {
            require(account.isNotBlank()) { Words[R.string.transaction_choose_account] }; LocalDate.parse(date)
            val parsed = pad.cents ?: error(Words[R.string.transaction_finish_sum]); require(parsed >= 0) { Words[R.string.transaction_use_direction] }
            val sign = if (direction == "out") -1L else 1L
            val cents = parsed * sign
            require(transfer != account) { Words[R.string.transaction_different_transfer] }
            val record = (original?.copyJson() ?: JSONObject().put("id", newId))
                .put("date", date).put("accountId", account).put("payee", payee).put("memo", memo).put("amount", cents).put("status", status)
                .put("approved", approved).put("flag", flag.ifBlank { null } ?: JSONObject.NULL)
                .put("transferAccountId", transfer.ifBlank { null } ?: JSONObject.NULL).put("transferStatus", if (transfer.isNotEmpty()) peerStatus else JSONObject.NULL)
            // An untouched suggestion answers the payee as it is now.
            val final = PayeeChoices.saving(choice, keyFor(payee), choices).also { choice = it }
            val parts = if (!needsCategory) {
                listOf(singleLine(single, "", cents).put("unassigned", false))
            } else if (splitMode) {
                require(splitRows.size >= 2) { Words[R.string.split_two_lines] }
                splitRows.map { part -> splitLine(part, sign) }.also { require(it.sumOf { row -> row.optLong("amount") } == cents) { Words[R.string.split_must_equal_total] } }
            } else listOf(singleLine(single, final.category, cents, if (allowSubcategories) final.subcategory else SplitIdentity.child(single, final.category)))
            // Each line keeps the child chosen with its category only where it holds (its saved line's own as it was stays);
            // a payee's suggested child only while it's active.
            val savedLines = if (splitMode) splitRows.map { it.original } else listOf(single)
            parts.forEachIndexed { i, part ->
                SplitIdentity.withChild(part, subcategories.childToSave(record, part, savedLines.getOrNull(i), activeOnly = !splitMode && final.provenance == "suggested"))
            }
            for (part in parts) {
                if (transfer.isNotBlank() || Reimbursements.link(part) == null) {
                    part.remove(Reimbursements.LINK)
                    part.remove("reimbursementDeposit")
                }
            }
            record.put("splits", jsonArray(parts))
            val often = frequencies().firstOrNull { it.first == repeat }?.second?.lowercase(Locale.ROOT).orEmpty()
            when {
                saveOverride != null -> { requireCurrentBudget(openedBudget, vm); val failureEpoch = vm.operationFailureEpoch; saveOverride(record); vm.afterPending { if (vm.operationFailureEpoch == failureEpoch) saved() } }
                repeatable && repeat != "never" -> {
                    // One schedule from this date: entered now when it's due, and repeating from there.
                    val id = record.text("id")
                    vm.saveRepeating(JSONObject().put("id", id).put("transaction", record).put("nextDate", date).put("anchorDate", date)
                        .put("frequency", repeat).put("paused", false), entered = record.takeIf { date <= today }, editorGuard = BudgetEditGuard.record(openedBudget, openedIdentity, "schedules", id), onSuccess = if (date <= today) posted else saved)
                    toast(if (date <= today) Words[R.string.transaction_saved_repeats, often] else Words[R.string.transaction_scheduled_repeating, often, Money.date(date)], false)
                }
                else -> {
                    // A new entry's category cleared on purpose stays cleared: no payee rule fills it in (brief 03b).
                    if (needsCategory && !splitMode && PayeeChoices.clearedOnPurpose(final, fresh)) record.put(PayeeChoices.KEEP_CATEGORY, true)
                    // A bank payee renamed by hand: offer to name that bank text the same way from now on.
                    val bankText = BankNames.renamed(original, record.text("payee"), transfer.isNotBlank())
                    vm.saveTransaction(record, BudgetEditGuard.record(openedBudget, openedIdentity, "transactions", record.getString("id"))) {
                        if (schedule) saved() else posted()
                        if (bankText != null && toasts != null) BankNames.offerRule(vm, toasts, toast, record.text("payee"), bankText)
                    }
                    if (schedule) toast(Words[R.string.transaction_scheduled_for, Money.date(date)], false)
                }
            }
        }.onFailure { error = it.message }
    }
    val form: @Composable () -> Unit = {
        // Cancel, the title and Save float over the form, glass once its fields have scrolled under them.
        val formScroll = rememberScrollState()
        // The tour over the whole form, inside whatever holds it (the screen, a side panel, the pane beside the register).
        FormTourFrame(formTour, Modifier.fillMaxSize(), formScroll) {
        Column(Modifier.fillMaxSize().navigationBarsPadding().imePadding()
            .onGloballyPositioned { formBottom = it.boundsInWindow().bottom }) {
            GlassTop(Modifier.weight(1f), bar = 56.dp, top = {
            Box(Modifier.fillMaxWidth().statusBarsPadding().height(56.dp).padding(horizontal = 6.dp).tourTarget(FormTours.BAR)) {
                IconButton(cancel, Modifier.align(Alignment.CenterStart)) { Icon(Icons.Outlined.Close, stringResource(R.string.common_cancel), tint = ur.text) }
                // The title, and the form's ? beside it.
                TitleWithHelp(96.dp, Modifier.align(Alignment.Center).fillMaxWidth(), title = {
                    Text(dialogTitle ?: if (original == null) stringResource(R.string.transaction_new) else stringResource(R.string.transaction_edit),
                        style = MaterialTheme.typography.titleMedium, color = ur.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }) { FormHelpButton(formTour) }
                TextButton(save, Modifier.align(Alignment.CenterEnd).testTag("tx-save"), enabled = accounts.isNotEmpty() && !editorState.busy) {
                    Text(if (schedule || repeatable && repeat != "never" && date > today) stringResource(R.string.transaction_schedule_action) else stringResource(R.string.common_save), color = if (accounts.isNotEmpty()) ur.accent else ur.muted, fontWeight = FontWeight.Bold, fontSize = 16.sp)
                }
            }
            }) {
            Column(Modifier.fillMaxSize().tourTarget(FormTours.VIEW).verticalScroll(formScroll).padding(horizontal = Gutter).padding(top = glassRoom(formScroll)), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                // Which way and how much: the tour's amount is both.
                Column(Modifier.tourTarget(formTarget(FormTours.TRANSACTION, "amount")), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Segmented(listOf("out" to stringResource(R.string.direction_outflow), "in" to stringResource(R.string.direction_inflow)), direction, { direction = it })
                Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(if (keypad) ur.accentSoft else ur.surface)
                    .clickable(onClickLabel = stringResource(R.string.amount_edit)) { keypad = true; pad.fresh = true }.padding(vertical = 16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    PadAmount(pad, currency, color = if (direction == "in") ur.positive else ur.text, sign = if (direction == "in") "+" else "−")
                    Text(if (keypad) stringResource(R.string.amount_type) else stringResource(R.string.amount_tap_to_change), color = ur.muted, style = MaterialTheme.typography.bodySmall)
                }
                }
                if (accounts.isEmpty()) Notice(stringResource(R.string.transaction_needs_account), tone = "info")
                if (original?.text("status") == "reconciled" || original?.text("transferStatus") == "reconciled")
                    Notice(stringResource(R.string.transaction_reconciled_warning), icon = Icons.Outlined.Lock)
                ListCard {
                    // A transfer is chosen here too, from the other accounts at the top of the payee's list.
                    FormRow(Icons.Outlined.Storefront, stringResource(R.string.payee_label), when {
                        transfer.isNotBlank() -> stringResource(if (direction == "out") R.string.transfer_to else R.string.transfer_from, accountName(transfer) ?: stringResource(R.string.account_fallback_lower))
                        else -> payee.ifBlank { null }
                    }, stringResource(R.string.payee_choose), divider = true, modifier = Modifier.tourTarget(formTarget(FormTours.TRANSACTION, "payee"))) { keypad = false; picker = "payee" }
                    AnimatedVisibility(!splitMode && needsCategory, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
                        Column {
                            val stale = choice.subcategory != null && category.isNotBlank() && category != Unassigned && !holds(category, choice.subcategory) && allowSubcategories
                            FormRow(Icons.Outlined.Category, stringResource(R.string.category_label), lineLabel(category, choice.subcategory), stringResource(R.string.category_choose),
                                divider = !refunds && !leaves && !stale, attention = category.isBlank(), modifier = Modifier.tourTarget(formTarget(FormTours.TRANSACTION, "category"))) { keypad = false; picker = "category" }
                            // A saved subcategory that no longer holds here counts as the category's own spending, and stays until cleared or replaced.
                            if (stale) Row(Modifier.fillMaxWidth().padding(start = 52.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                                Text(stringResource(R.string.subcategory_unavailable), Modifier.weight(1f), style = MaterialTheme.typography.bodySmall, color = ur.warning)
                                TextButton({ choice = PayeeChoices.picked(category) }, Modifier.heightIn(min = 48.dp).testTag("subcategory-clear")) { Text(stringResource(R.string.subcategory_clear)) }
                            }
                            // What the category means here, at the moment of choosing it (docs/plans/learn-the-method-2.md, part 2).
                            AnimatedVisibility(refunds || leaves, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
                                Column {
                                    FormLine(stringResource(if (leaves) R.string.guide_leaves_line else R.string.guide_refund_line))
                                    Hairline(start = 52.dp)
                                }
                            }
                        }
                    }
                    FormRow(budget.row("accounts", account)?.let { accountIcon(it, accountsView) } ?: Icons.Outlined.AccountBalance, stringResource(R.string.account_label), accountName(account), stringResource(R.string.account_choose), divider = true) {
                        keypad = false; picker = "account"
                    }
                    var dating by remember { mutableStateOf(false) }
                    FormRow(Icons.Outlined.CalendarToday, stringResource(R.string.common_date), if (date == today) stringResource(R.string.date_today_suffix, Money.date(date))
                        else if (schedule) stringResource(R.string.date_scheduled_suffix, Money.date(date)) else Money.date(date), "",
                        divider = repeatable) { keypad = false; dating = true }
                    if (dating) DatePickerSheet(date, { picked ->
                        date = picked; dating = false
                        if (original == null && !statusSet) { status = if (picked > today || !startCleared) "uncleared" else "cleared"; peerStatus = "uncleared" }
                    }) { dating = false }
                    if (repeatable) Box {
                        val repeatChoices = remember(languageKey()) { frequencies() }
                        val never = stringResource(if (date > today) R.string.repeat_never else R.string.repeat_none)
                        FormRow(Icons.Outlined.Repeat, stringResource(R.string.schedule_repeat), if (repeat == "never") never else repeatChoices.firstOrNull { it.first == repeat }?.second, "") {
                            keypad = false; repeatMenu = true
                        }
                        UrMenu(repeatMenu, { repeatMenu = false }) {
                            repeatChoices.forEach { (id, name) ->
                                UrMenuItem(text = { Text(if (id == "never") never else name) },
                                    trailingIcon = if (id == repeat) ({ Icon(Icons.Outlined.Check, null, tint = ur.accent) }) else null,
                                    onClick = { repeat = id; repeatMenu = false })
                            }
                        }
                    }
                }
                // The split takes the category's place, under the fields it belongs with.
                AnimatedVisibility(splitMode && needsCategory, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
                    SplitCard(splitRows, { splitRows = it }, pad.cents ?: 0L, currency, { part -> lineLabel(part.category, part.subcategory, part.transfer) },
                        pickCategory = { keypad = false; splitPicker = it }, unsplit = {
                            // One line again, even after the first was taken away: that line, as it is, with its subcategory.
                            splitMode = false; single = survivingLine(splitRows)
                            choice = PayeeChoices.collapsed(fresh, splitRows.firstOrNull()?.category.orEmpty(), splitRows.firstOrNull()?.subcategory)
                        },
                        modifier = Modifier.tourTarget(formTarget(FormTours.TRANSACTION, "split")))
                }
                // Another form's fields read the line being edited (LocalEditorLine): a review's own subcategory choice, say.
                extraFields?.let { fields ->
                    CompositionLocalProvider(LocalEditorLine provides EditorLine(budget, if (splitMode) "" else category, subcategories.carries(account, transfer.ifBlank { null }))) {
                        fields { checkpoint.discard() }
                    }
                }
                ListCard {
                    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 14.dp), verticalAlignment = Alignment.Top) {
                        Icon(Icons.AutoMirrored.Outlined.Notes, null, Modifier.size(22.dp), tint = ur.muted)
                        Box(Modifier.weight(1f).padding(start = 14.dp)) {
                            if (memo.isEmpty()) Text(stringResource(R.string.memo_label), color = ur.muted, style = MaterialTheme.typography.bodyLarge)
                            BasicTextField(memo, { memo = it }, Modifier.fillMaxWidth().testTag("tx-memo"), textStyle = MaterialTheme.typography.bodyLarge.copy(color = ur.text), cursorBrush = SolidColor(ur.accent))
                        }
                    }
                    Hairline(start = 52.dp)
                    val here = accountName(account) ?: stringResource(R.string.account_this)
                    val there = accountName(transfer) ?: stringResource(R.string.account_other)
                    ClearedRow(if (transfer.isNotBlank()) stringResource(R.string.cleared_in, here) else stringResource(R.string.status_cleared),
                        if (transfer.isNotBlank()) stringResource(R.string.reconciled_in, here) else stringResource(R.string.status_reconciled), status,
                        Modifier.tourTarget(formTarget(FormTours.TRANSACTION, "cleared"))) { status = it; statusSet = true }
                    Hairline(start = 52.dp)
                    if (transfer.isNotBlank()) {
                        ClearedRow(stringResource(R.string.cleared_in, there), stringResource(R.string.reconciled_in, there), peerStatus) { peerStatus = it; statusSet = true }
                        Hairline(start = 52.dp)
                    }
                    Box {
                        FormRow(Icons.Outlined.Flag, stringResource(R.string.flag_label), flags.firstOrNull { it.first == flag }?.second, stringResource(R.string.flag_none),
                            leading = if (flag.isNotBlank()) ({ FlagDot(flag, size = 16.dp) }) else null) { flagMenu = true }
                        UrMenu(flagMenu, { flagMenu = false }) {
                            UrMenuItem(text = { Text(stringResource(R.string.flag_none)) }, leadingIcon = { Icon(Icons.Outlined.OutlinedFlag, null) }, onClick = { flag = ""; flagMenu = false })
                            flags.forEach { (id, name) -> UrMenuItem(text = { Text(Money.own(name)) }, leadingIcon = { FlagDot(id, size = 14.dp) }, onClick = { flag = id; flagMenu = false }) }
                        }
                    }
                    // Approving folds the row away, and splitting folds its row away as the split opens above.
                    AnimatedVisibility(!approved, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
                        Column {
                            Hairline(start = 52.dp)
                            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                                Icon(Icons.Outlined.NewReleases, null, Modifier.size(22.dp), tint = ur.accent)
                                Text(stringResource(R.string.transaction_imported_unapproved), Modifier.weight(1f).padding(start = 14.dp), color = ur.text, style = MaterialTheme.typography.bodyLarge)
                                TextButton({ approved = true }) { Text(stringResource(R.string.common_approve), color = ur.accent, fontWeight = FontWeight.Bold) }
                            }
                        }
                    }
                    AnimatedVisibility(!splitMode && needsCategory, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
                        Column {
                            Hairline(start = 52.dp)
                            FormRow(Icons.AutoMirrored.Outlined.CallSplit, stringResource(R.string.split_label), null, stringResource(R.string.split_between_categories),
                                modifier = Modifier.tourTarget(formTarget(FormTours.TRANSACTION, "split")), onClick = {
                                keypad = false; splitMode = true
                                if (splitRows.size < 2) splitRows = firstSplit(single, category, pad.cents ?: 0L, choice.subcategory)
                                choice = PayeeChoices.Choice("", "split")
                            })
                        }
                    }
                    val saved = reimbursements?.transaction(original?.text("id").orEmpty())
                    if (reimbursements != null && saved != null) {
                        reimbursements.of(saved)?.let { back ->
                            Hairline(start = 52.dp)
                            ReimburseRow(stringResource(R.string.reimburse_action), when (back.state) {
                                Reimbursements.State.Full -> stringResource(R.string.reimburse_chip_full)
                                Reimbursements.State.Partial -> stringResource(R.string.reimburse_progress, money(back.reimbursed, currency), money(back.spent, currency))
                                Reimbursements.State.None -> null
                            }, button = true) { keypad = false; reimbursing = saved.text("id") }
                        }
                        // Money back: a row for each expense it pays back, which opens that expense's reimbursements.
                        // A link to an expense that's gone (or can't be reimbursed now) counts for nothing, and shows nothing.
                        reimbursements.paysBack(saved).forEach { id ->
                            val expense = reimbursements.transaction(id) ?: return@forEach
                            Hairline(start = 52.dp)
                            ReimburseRow(if (expense.text("payee").isBlank()) stringResource(R.string.reimburse_chip_deposit) else stringResource(R.string.reimburse_for, expense.text("payee")),
                                Money.joined(listOf(Money.date(expense.text("date")), Money.signed(expense.optLong("amount"), currency))), button = false) {
                                keypad = false; reimbursing = id
                            }
                        }
                    }
                }
                FormError(error)
                if (original != null && saveOverride == null) TextButton({ if (LoanQuote.isEstimate(budget, original)) removingEstimate = true else confirmDelete = true },
                    Modifier.align(Alignment.CenterHorizontally)) {
                    Icon(Icons.Outlined.DeleteOutline, null, tint = ur.negative); Spacer(Modifier.width(6.dp)); Text(stringResource(R.string.transaction_delete), color = ur.negative, fontWeight = FontWeight.SemiBold)
                }
                Spacer(Modifier.height(24.dp))
            }
            }
            AnimatedVisibility(keypad, enter = slideInVertically { it } + fadeIn(), exit = slideOutVertically { it } + fadeOut()) {
                // On a table: the whole flat half, the keys centred in it, like a calculator lying on the desk.
                val flatHalf = if (table != null) formBottom?.let { bottom -> with(density) { bottom.toDp() } - table } else null
                Box(Modifier.fillMaxWidth().then(if (flatHalf != null && flatHalf > 160.dp) Modifier.height(flatHalf) else Modifier), contentAlignment = Alignment.Center) {
                    AmountKeypad(pad, { keypad = false; if (original == null && payee.isBlank() && transfer.isBlank()) picker = "payee" })
                }
            }
        }
        }
    }
    when (placed) {
        is FormHost.Beside -> FormPane(cancel, form)
        FormHost.Side -> SidePanel(cancel, ownWindow = false, form)
        FormHost.SideWindow -> SidePanel(cancel, ownWindow = true, form)
        FormHost.Screen -> FullScreenDialog(cancel, form)
    }
    when (picker) {
        "payee" -> PayeePickerSheet(budget, payees, account, payee, transfer, onPayee = { name ->
            val before = choice
            payee = name; transfer = ""; committedPayee = name
            // Its saved default, else its latest category, for an untouched category; a payee with none clears what an earlier
            // one suggested. The category's list opens next only when there was none to clear and none is on its way.
            choice = PayeeChoices.committed(choice, keyFor(name), choices)
            picker = if (choice.category.isBlank() && before.category.isBlank() && choice.pending == null && !splitMode) "category" else null
        }, onTransfer = { id -> transfer = id; picker = null }) { picker = null }
        "category" -> CategoryPickerSheet(budget, summary, date.take(7), category, stringResource(R.string.category_label), includeUnassigned = true, includeUncategorized = true, includePayment = false,
            top = {
                Row(Modifier.fillMaxWidth().clickable { picker = null; splitMode = true
                    if (splitRows.size < 2) splitRows = firstSplit(single, category, pad.cents ?: 0L, choice.subcategory)
                    choice = PayeeChoices.Choice("", "split")
                }.padding(horizontal = 20.dp, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.AutoMirrored.Outlined.CallSplit, null, tint = ur.accent); Text(stringResource(R.string.split_between_categories), Modifier.padding(start = 12.dp), color = ur.accent, fontWeight = FontWeight.SemiBold)
                }
            }, onPick = { choice = PayeeChoices.picked(it); picker = null },
            children = ChildOffer(choice.subcategory, carries()) { parent, child -> choice = PayeeChoices.picked(parent, child); picker = null }) { picker = null }
        "account" -> AccountPickerSheet(budget, summary, account, { account = it; if (transfer == it) transfer = ""; picker = null }, view = accountsView) { picker = null }
    }
    splitPicker?.let { index ->
        CategoryPickerSheet(budget, summary, date.take(7), splitRows.getOrNull(index)?.category.orEmpty(), stringResource(R.string.split_category), includeUnassigned = true, includeUncategorized = true, includePayment = false,
            onPick = { value -> splitRows = splitRows.mapIndexed { i, row -> if (i == index) row.copy(category = value, subcategory = null) else row }; splitPicker = null },
            children = splitRows.getOrNull(index)?.let { row -> ChildOffer(row.subcategory, carries(row.transfer)) { parent, child ->
                splitRows = splitRows.mapIndexed { i, r -> if (i == index) r.copy(category = parent, subcategory = child) else r }; splitPicker = null
            } }) { splitPicker = null }
    }
    // It records against the expense as saved, whatever is being changed here.
    reimbursing?.let { id -> ReimburseSheet(id, budget, summary, vm, onDeleted = { deleted ->
        if (deleted == original?.text("id")) saved()
    }) { reimbursing = null } }
    if (removingEstimate && original != null) LoanEstimateSheet(original.text("id"), original.text("accountId"), budget, vm, removed = { saved() }) { removingEstimate = false }
    // Only a transfer, or one with a transfer line, has another side to remove with it (A6-F60).
    val transferred = original != null && (original.text("transferAccountId").isNotBlank() || original.rows("splits").any { it.text("transferAccountId").isNotBlank() })
    if (confirmDelete) AlertDialog(onDismissRequest = { confirmDelete = false }, title = { Text(stringResource(R.string.transaction_delete_title)) },
        text = { Text(stringResource(if (transferred) R.string.transaction_delete_message else R.string.transaction_delete_message_plain)) },
        containerColor = ur.surface,
        // Deleted, the form has nothing left to recover: its draft goes with it, as on Cancel.
        confirmButton = { TextButton({ withCurrentBudget(openedBudget, vm) { vm.deleteTransaction(original!!.text("id")); saved() } }) { Text(stringResource(R.string.common_delete), color = ur.negative) } }, dismissButton = { TextButton({ confirmDelete = false }) { Text(stringResource(R.string.common_cancel)) } })
}

/** Cleared as a switch, or locked once reconciled ([reconciledLabel] then). */
@Composable
private fun ClearedRow(label: String, reconciledLabel: String, status: String, modifier: Modifier = Modifier, set: (String) -> Unit) {
    if (status == "reconciled") FormRow(Icons.Outlined.Lock, reconciledLabel, stringResource(R.string.reconciled_locked), "", modifier = modifier, onClick = null)
    else Row(modifier.fillMaxWidth().clickable(role = Role.Switch) { set(if (status == "cleared") "uncleared" else "cleared") }.padding(horizontal = 16.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically) {
        ClearedMark(status, Modifier.size(22.dp))
        Text(label, Modifier.weight(1f).padding(start = 14.dp), style = MaterialTheme.typography.bodyLarge, color = ur.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Switch(status == "cleared", { set(if (it) "cleared" else "uncleared") }, colors = SwitchDefaults.colors(checkedTrackColor = ur.positive, uncheckedTrackColor = ur.zeroSoft, uncheckedBorderColor = ur.zeroSoft, uncheckedThumbColor = Color.White))
    }
}

/**
 * Money back in the transaction form: Reimburse as a button with what has come back beside it, or,
 * on money in that pays something back, the expense it's for with its date and amount under it.
 */
@Composable
private fun ReimburseRow(title: String, detail: String?, button: Boolean, onClick: (() -> Unit)?) {
    Row(Modifier.fillMaxWidth().then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
        .heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 8.dp).testTag(if (button) "tx-reimburse" else "tx-reimbursement"), verticalAlignment = Alignment.CenterVertically) {
        Icon(ReimburseIcon, null, Modifier.size(22.dp), tint = if (button) ur.accent else ur.muted)
        if (button) {
            // The action keeps its word; what has come back takes the rest of the line.
            Text(title, Modifier.padding(start = 14.dp), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold, color = ur.accent, maxLines = 1)
            Text(detail.orEmpty(), Modifier.weight(1f).padding(start = 10.dp).spokenAmounts(detail), style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium, color = ur.positive,
                textAlign = TextAlign.End, maxLines = 2, overflow = TextOverflow.Ellipsis)
        } else Column(Modifier.weight(1f).padding(start = 14.dp)) {
            Text(title, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = ur.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            detail?.let { Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = ur.muted, maxLines = 1) }
        }
        if (onClick != null) Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.padding(start = 4.dp).size(20.dp), tint = ur.muted)
    }
}

/** A row of the transaction form: an icon, the field's value (or what to choose), a chevron. */
@Composable
internal fun FormRow(icon: androidx.compose.ui.graphics.vector.ImageVector, label: String, value: String?, placeholder: String, modifier: Modifier = Modifier,
                    divider: Boolean = false, attention: Boolean = false, leading: (@Composable () -> Unit)? = null, onClick: (() -> Unit)?) {
    Column(modifier) {
        Row(Modifier.fillMaxWidth().then(if (onClick != null) Modifier.clickable(onClickLabel = stringResource(R.string.choose_field, label), onClick = onClick) else Modifier)
            .heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, null, Modifier.size(22.dp), tint = if (attention) ur.warning else ur.muted)
            Column(Modifier.weight(1f).padding(start = 14.dp)) {
                if (value != null) Text(label, style = MaterialTheme.typography.bodySmall, color = ur.muted)
                Row(verticalAlignment = Alignment.CenterVertically) {
                    leading?.let { it(); Spacer(Modifier.width(8.dp)) }
                    // Two lines: a subcategory's path keeps the child, the only thing telling split lines apart.
                    Text(value ?: placeholder, style = MaterialTheme.typography.bodyLarge, fontWeight = if (value != null) FontWeight.Medium else FontWeight.Normal,
                        color = if (value != null) ur.text else if (attention) ur.warning else ur.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
            }
            if (onClick != null) Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.size(20.dp), tint = ur.muted)
        }
        if (divider) Hairline(start = 52.dp)
    }
}

/**
 * The split being made: each line one row (its category, its share of the total and a way to take
 * it out) with its memo under it, and how much is left to split. A new last line fills with
 * what the others leave until it's typed into, so splitting in two is one amount typed. Taking
 * out all but one line goes back to one category.
 */
@Composable
private fun SplitCard(rows: List<SplitDraft>, update: (List<SplitDraft>) -> Unit, total: Long, currency: String, categoryName: (SplitDraft) -> String?,
                      pickCategory: (Int) -> Unit, unsplit: () -> Unit, modifier: Modifier = Modifier) {
    val assigned = rows.sumOf { runCatching { amountValue(it.amount) }.getOrDefault(0L) }
    val left = total - assigned
    val latest by rememberUpdatedState(rows)
    // A new total (the amount changed under the split) is taken up by the line that fills itself.
    LaunchedEffect(total) { balanced(latest, total).takeIf { it != latest }?.let(update) }
    fun change(index: Int, edit: (SplitDraft) -> SplitDraft) = update(balanced(rows.mapIndexed { i, row -> if (i == index) edit(row) else row }, total))
    val largeText = LocalDensity.current.fontScale >= SplitStackScale
    // A line added or taken away grows or shrinks the card, rather than the fields under it jumping.
    ListCard(modifier.testTag("split-card").animateContentSize()) {
        Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 12.dp, top = 12.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.AutoMirrored.Outlined.CallSplit, null, Modifier.size(22.dp), tint = ur.accent)
            Text(stringResource(R.string.split_label), Modifier.weight(1f).padding(start = 14.dp), style = MaterialTheme.typography.titleMedium, color = ur.text)
            if (rows.size <= 1) TextButton(unsplit) { Text(stringResource(R.string.split_undo)) }
            else TagChip(when { left == 0L -> stringResource(R.string.split_fully); left > 0 -> stringResource(R.string.split_left, money(left, currency)); else -> stringResource(R.string.split_over, money(-left, currency)) },
                Modifier.testTag("split-left"), fill = if (left == 0L) ur.positiveSoft else ur.warningSoft, color = if (left == 0L) ur.positive else ur.warning,
                icon = if (left == 0L) Icons.Outlined.Check else null)
        }
        rows.forEachIndexed { index, part ->
            key(part.key) {
                CompositionLocalProvider(LocalFieldFill provides ur.surface) {
                    Column(Modifier.padding(horizontal = 12.dp, vertical = 4.dp).clip(RoundedCornerShape(14.dp)).background(ur.surface2).padding(start = 4.dp, end = 2.dp, top = 6.dp, bottom = 2.dp)
                        .testTag("split-line:$index")) {
                        val name = if (part.transfer.isNotBlank()) stringResource(R.string.transfer_label) else categoryName(part)
                        val category = @Composable { modifier: Modifier ->
                            Row(modifier.clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = stringResource(R.string.split_category)) { pickCategory(index) }
                                .heightIn(min = 48.dp).padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                                Text(name ?: stringResource(R.string.category_choose), Modifier.weight(1f), color = if (name == null) ur.warning else ur.text,
                                    fontWeight = FontWeight.SemiBold, maxLines = if (largeText) 3 else 2, overflow = TextOverflow.Ellipsis)
                                Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.size(18.dp), tint = ur.muted)
                            }
                        }
                        val amount = @Composable { modifier: Modifier ->
                            Box(modifier.padding(start = 6.dp)) {
                                // A saved line's figure, or one worked out from the total, is masked until shown while amounts are hidden.
                                PrivateAmountField(part.amount, { value -> change(index) { it.copy(amount = value, auto = false) } }, stringResource(R.string.amount_label),
                                    Modifier.testTag("split-amount:$index"))
                            }
                        }
                        val remove = @Composable {
                            IconButton({
                                val rest = rows.filterIndexed { i, _ -> i != index }
                                // Down to one line, it's one category again; a transfer line stays to be undone by hand.
                                if (rest.size == 1 && rest[0].transfer.isBlank()) { update(rest); unsplit() } else update(balanced(rest, total))
                            }, Modifier.size(40.dp)) { Icon(Icons.Outlined.Close, stringResource(R.string.split_remove_line, "${index + 1}"), Modifier.size(18.dp), tint = ur.muted) }
                        }
                        // At large text the category takes the line and the amount field its own under it, so
                        // neither the path nor the field's label ("Amoun / t") is broken.
                        if (largeText) {
                            category(Modifier.fillMaxWidth())
                            Row(verticalAlignment = Alignment.CenterVertically) { amount(Modifier.weight(1f)); remove() }
                        } else Row(verticalAlignment = Alignment.CenterVertically) {
                            category(Modifier.weight(1f))
                            amount(Modifier.width(124.dp))
                            remove()
                        }
                        Row(Modifier.fillMaxWidth().padding(start = 8.dp, end = 8.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                            Box(Modifier.weight(1f).padding(vertical = 6.dp)) {
                                if (part.memo.isEmpty()) Text(stringResource(R.string.memo_label), color = ur.muted, style = MaterialTheme.typography.bodyMedium)
                                BasicTextField(part.memo, { value -> change(index) { it.copy(memo = value) } }, Modifier.fillMaxWidth().testTag("split-memo:$index"),
                                    textStyle = MaterialTheme.typography.bodyMedium.copy(color = ur.text2), cursorBrush = SolidColor(ur.accent), singleLine = true)
                            }
                            // What's left, put on a line that has nothing yet.
                            if (left > 0 && runCatching { amountValue(part.amount) }.getOrDefault(0L) == 0L)
                                SmallAction(stringResource(R.string.split_use_left, money(left, currency)), { change(index) { it.copy(amount = amountText(left), auto = false) } }, primary = true)
                        }
                    }
                }
            }
        }
        TextButton({ update(balanced(rows.map { it.copy(auto = false) } + SplitDraft(JSONObject(), "", amountText(0), "", auto = true), total)) },
            Modifier.padding(horizontal = 6.dp, vertical = 2.dp).testTag("split-add")) {
            Icon(Icons.Outlined.Add, null, tint = ur.accent); Spacer(Modifier.width(6.dp)); Text(stringResource(R.string.split_add_line), color = ur.accent, fontWeight = FontWeight.SemiBold)
        }
    }
}

/** The widest a register row's category chip grows: "Groceries › Pantry st…" at the default size. */
private val ChipWidest = 150.dp

/** The widest a register row's account name grows, so its chips keep the room. */
private val AccountWidest = 120.dp

/** The text size from which a split line puts its amount field under its category. */
private const val SplitStackScale = 1.3f

/** Payees: type to search or name a new one; transfers to the other accounts come first, as YNAB lists them. Without
 * [offersTransfers] there are none, for who paid something back, which an account of your own can't be. */
@Composable
internal fun PayeePickerSheet(budget: JSONObject, payees: List<PayeeInfo>, account: String, payee: String, transfer: String, onPayee: (String) -> Unit, onTransfer: (String) -> Unit,
                              offersTransfers: Boolean = true, onDismiss: () -> Unit) {
    var search by remember { mutableStateOf(payee) }
    // Most used first, as the desktop suggests them.
    val names = remember(payees) { payees.map { it.name } }
    val matches = remember(names, search) { if (search.isBlank()) names else names.filter { it.contains(search.trim(), true) } }
    val transfers = remember(budget, account, search) { if (!offersTransfers) emptyList() else budget.rows("accounts").filter { !it.optBoolean("archived") && it.text("id") != account && (search.isBlank() || it.text("name").contains(search, true)) } }
    val height = screenHeight()
    UrSheet(onDismiss) {
        SheetHeader(stringResource(R.string.payee_label), onDismiss, null, null)
        SearchField(search, { search = it }, stringResource(R.string.payee_search_or_add), Modifier.padding(horizontal = Gutter))
        LazyColumn(Modifier.fillMaxWidth().height(height * .62f), contentPadding = PaddingValues(top = 8.dp, bottom = 24.dp)) {
            if (search.isNotBlank() && matches.none { it.equals(search.trim(), true) }) item {
                Row(Modifier.fillMaxWidth().clickable { onPayee(search.trim()) }.padding(horizontal = 20.dp, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Outlined.Add, null, tint = ur.accent)
                    Text(stringResource(R.string.payee_add_named, search.trim()), Modifier.padding(start = 12.dp), color = ur.accent, fontWeight = FontWeight.SemiBold)
                }
            }
            if (transfers.isNotEmpty()) {
                item { Text(stringResource(R.string.payee_section_transfers), Modifier.fillMaxWidth().background(ur.surface2).padding(horizontal = 20.dp, vertical = 8.dp), style = MaterialTheme.typography.labelSmall, color = ur.muted, letterSpacing = headerTracking) }
                items(transfers, key = { "t:${it.text("id")}" }) { other ->
                    Row(Modifier.fillMaxWidth().clickable { onTransfer(other.text("id")) }.padding(horizontal = 20.dp, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Outlined.SwapHoriz, null, tint = ur.accent)
                        Text(other.text("name"), Modifier.weight(1f).padding(start = 12.dp), color = ur.text, fontWeight = if (transfer == other.text("id")) FontWeight.Bold else FontWeight.Normal)
                        if (transfer == other.text("id")) Icon(Icons.Outlined.Check, null, tint = ur.accent)
                    }
                }
            }
            if (matches.isNotEmpty()) item { Text(stringResource(R.string.payee_section_payees), Modifier.fillMaxWidth().background(ur.surface2).padding(horizontal = 20.dp, vertical = 8.dp), style = MaterialTheme.typography.labelSmall, color = ur.muted, letterSpacing = headerTracking) }
            items(matches, key = { "p:$it" }) { name ->
                Row(Modifier.fillMaxWidth().clickable { onPayee(name) }.padding(horizontal = 20.dp, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(Money.own(name), Modifier.weight(1f), color = ur.text, fontWeight = if (name == payee && transfer.isBlank()) FontWeight.Bold else FontWeight.Normal)
                    if (name == payee && transfer.isBlank()) Icon(Icons.Outlined.Check, null, tint = ur.accent)
                }
            }
        }
    }
}

/** The accounts to choose from: the open ones, or those of them [offered] keeps (and the one chosen already). */
@Composable
internal fun AccountPickerSheet(budget: JSONObject, summary: JSONObject?, selected: String, onPick: (String) -> Unit, offered: (JSONObject) -> Boolean = { true },
                                view: AccountView? = null, onDismiss: () -> Unit) {
    val currency = budget.text("currency")
    val balances = remember(summary) { summary?.rows("accounts")?.associate { it.text("id") to it.optLong("balance") }.orEmpty() }
    UrSheet(onDismiss) {
        SheetHeader(stringResource(R.string.account_label), onDismiss, null, null)
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = Gutter).padding(bottom = 24.dp)) {
            ListCard {
                val accounts = budget.rows("accounts").filter { !it.optBoolean("archived") && offered(it) || it.text("id") == selected }
                accounts.forEachIndexed { index, account ->
                    val id = account.text("id")
                    ListRow(account.text("name"), subtitle = accountTypeLabel(account, view), value = money(balances[id] ?: 0, currency),
                        valueColor = if ((balances[id] ?: 0) < 0) ur.negative else ur.text, icon = accountIcon(account, view), onClick = { onPick(id) }, chevron = false,
                        trailing = if (id == selected) ({ Icon(Icons.Outlined.Check, null, tint = ur.accent) }) else null, divider = index < accounts.lastIndex)
                }
            }
        }
    }
}

/** A line of words under a field of the transaction form, lined up with the fields' text. */
@Composable
private fun FormLine(text: String) {
    Text(text, Modifier.fillMaxWidth().padding(start = 52.dp, end = 16.dp, top = 2.dp, bottom = 12.dp).testTag("tx-guide-line"),
        style = MaterialTheme.typography.bodySmall, color = ur.text2)
}
