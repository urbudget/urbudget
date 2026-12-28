package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.supportsDeposits
import app.urbudget.nativeapp.supportsPlans

import app.urbudget.nativeapp.smsCreditLimit
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.AccountTypes
import app.urbudget.nativeapp.AccountView
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.accountView
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.PageHelp
import app.urbudget.nativeapp.pageTarget
import app.urbudget.nativeapp.FormTours
import app.urbudget.nativeapp.formTarget
import app.urbudget.nativeapp.isPracticeBudget
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.EditReview
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.urbudget.nativeapp.Uncategorized
import app.urbudget.nativeapp.accountBadges
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.util.UUID

/** An account type's icon, as the desktop's accounts list draws them. */
internal fun iconForType(type: String, kind: String): ImageVector = when (type) {
    "checking", "termDeposit" -> Icons.Outlined.AccountBalance
    "savings" -> Icons.Outlined.Savings
    "cash" -> Icons.Outlined.Payments
    "creditCard", "lineOfCredit" -> Icons.Outlined.CreditCard
    "mortgage", "property" -> Icons.Outlined.House
    "autoLoan", "vehicle" -> Icons.Outlined.DirectionsCar
    "studentLoan" -> Icons.Outlined.School
    "investment", "retirement" -> RisingChart
    "receivable", "personalLoan" -> Icons.Outlined.VolunteerActivism
    "medicalDebt" -> Icons.Outlined.LocalHospital
    "otherDebt" -> Icons.Outlined.Receipt
    else -> when (kind) { "credit" -> Icons.Outlined.CreditCard; "tracking" -> Icons.Outlined.MonetizationOn; else -> Icons.Outlined.AccountBalance }
}

/** An account's icon, by its type as the engine reads it ([view]: its own, else the bank's); without the view, by its own type, else its kind. */
internal fun accountIcon(account: JSONObject, view: AccountView? = null): ImageVector =
    iconForType(view?.get(account.text("id"))?.type ?: account.text("accountType"), account.text("kind"))

/**
 * The engine's account facts ([accountView]) for [budget], kept as a page's content is: worked out
 * once per budget snapshot and shared by every screen that asks, null until they first come.
 */
@Composable
internal fun rememberAccountView(vm: BudgetViewModel, budget: JSONObject?): AccountView? =
    rememberPage(vm, "accountView", Unit, budget) { if (budget == null) null else vm.accountView() }.value

private fun typeLabel(type: String) = accountTypes().firstOrNull { it.first == type }?.second ?: type

/** One account as its row shows it, prepared away from composition. */
private data class AccountLine(val id: String, val account: JSONObject, val name: String, val type: String, val kind: String, val subtitle: String,
                               val balance: Long, val balanceText: String, val approvals: Int, val needsCategory: Int, val inNetWorth: Boolean,
                               val loan: Boolean, val archived: Boolean)

private data class AccountSection(val key: String, val name: String, val lines: List<AccountLine>, val total: Long, val totalText: String)

/** The sections in the engine's order ([AccountView.sections]: Cash, Credit, Tracking, Closed, those with accounts), each account's type and loan details its. */
private suspend fun accountSections(budget: JSONObject, summary: JSONObject?, needs: Uncategorized.Counts?, view: AccountView): List<AccountSection> {
    val currency = budget.text("currency")
    val balances = summary?.rows("accounts")?.associate { it.text("id") to it.optLong("balance") }
    val totals = summary?.optJSONObject("accountTotals")
    val badges = accountBadges(budget, needs)
    val records = budget.rows("accounts").associateBy { it.text("id") }
    val names = mapOf("cash" to Words[R.string.accounts_section_cash], "credit" to Words[R.string.accounts_section_credit],
        "tracking" to Words[R.string.accounts_section_tracking], "closed" to Words[R.string.accounts_section_closed])
    fun line(account: JSONObject): AccountLine? {
        val id = account.text("id")
        val facts = view[id] ?: return null
        val balance = balances?.get(id) ?: account.optLong("openingBalance")
        return AccountLine(id, account, account.text("name"), facts.type, facts.kind,
            if (facts.inNetWorth) typeLabel(facts.type) else Words[R.string.account_not_in_net_worth, typeLabel(facts.type)], balance, if (balances == null) "—" else money(balance, currency),
            badges.approvals[id] ?: 0, badges.uncategorized[id] ?: 0, facts.inNetWorth, facts.loanCapable, facts.archived)
    }
    return view.sections.mapNotNull { (key, ids) ->
        val lines = ids.mapNotNull { id -> records[id]?.let(::line) }
        // The engine's section total (domain.rs `AccountTotals`): accounts left out of net worth are left out, as in the sidebar.
        val total = totals?.optLong(key) ?: 0L
        if (lines.isEmpty()) null else AccountSection(key, names[key] ?: key, lines, total, if (totals == null) "—" else money(total, currency))
    }
}

/** Folded sections, remembered for the session per budget, as the desktop remembers them. */
private object AccountSectionMemory {
    private val folded = HashMap<String, Set<String>>()
    fun get(budget: String) = folded[budget] ?: setOf("closed")
    fun set(budget: String, value: Set<String>) { folded[budget] = value }
}

/** Where the Accounts page keeps what it shows. */
private const val AccountsPage = "accounts"

/** Works the Accounts page out ahead while another is open (App.kt), as the page itself keeps it. */
internal fun warmAccounts(vm: BudgetViewModel, budget: JSONObject, summary: JSONObject?, language: Any?) {
    val today = LocalDate.now().toString()
    vm.warm(AccountsPage, language to today, listOf(budget, summary), tab = true) { accountSections(budget, summary, vm.needsCategory(today), vm.accountView()) }
    // The account facts the register, the account form and the loan cards read (rememberAccountView).
    vm.warm("accountView", Unit, listOf(budget)) { vm.accountView() }
}

/**
 * Accounts on a phone: cash, credit, tracking and closed accounts, each kind a card with its total.
 * A tap opens the account's transactions; a long press, its actions.
 */
@Composable
internal fun AccountsScreen(budget: JSONObject, summary: JSONObject?, open: (JSONObject) -> Unit, edit: (JSONObject) -> Unit, reconcile: (JSONObject) -> Unit,
                            add: () -> Unit, vm: BudgetViewModel, bar: @Composable RowScope.() -> Unit) {
    val currency = budget.text("currency")
    val identity = remember { vm.state.value.budgetIdentity.orEmpty() }
    var folded by remember(identity) { mutableStateOf(AccountSectionMemory.get(identity)) }
    // Opens on the accounts as last worked out (or as worked out ahead, App.kt), updated in place.
    // As of a day: what needs a category is the engine's set through today.
    val today = LocalDate.now().toString()
    val page = rememberPage(vm, AccountsPage, languageKey() to today, budget, summary) { accountSections(budget, summary, vm.needsCategory(today), vm.accountView()) }
    val sections = page.value
    val undo = stringResource(R.string.common_undo)
    val toasts = LocalToasts.current
    val loans = LocalLoanActions.current
    fun move(line: AccountLine, section: AccountSection, delta: Int) {
        val index = section.lines.indexOfFirst { it.id == line.id }
        val neighbour = section.lines.getOrNull(index + delta) ?: return
        // Only the section's own places change, and only from the order shown (the engine's `moveAccount`).
        val shown = JSONArray(section.lines.map { it.id })
        withCurrentBudget(budget, vm) {
            vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "moveAccount").put("id", line.id).put("neighbour", neighbour.id)
                .put("after", delta > 0).put("shown", shown)))
        }
    }
    // Brief 01: a close or reopen that touches more than the account, said first.
    val visible = LocalTabVisible.current
    var closing by remember(visible) { mutableStateOf<Triple<AccountLine, Boolean, List<String>>?>(null) }
    KeepSettledTab(page.current && closing == null)
    // Closing and reopening are one engine edit (accounts.rs update), with its Undo the same edit back.
    fun closeNow(line: AccountLine, archived: Boolean) = withCurrentBudget(budget, vm) {
        vm.saveAccountChange("accountUpdate", JSONObject().put("id", line.id).put("archived", archived))
        val message = when {
            !archived -> Words[R.string.account_reopened, line.name]
            line.balance != 0L -> Words[R.string.account_closed_with_balance, line.name, line.balanceText]
            else -> Words[R.string.account_closed_toast, line.name]
        }
        // Its Undo puts this account back as it was, whatever has changed since.
        toasts?.show(message, ToastAction(undo, undo = true) { vm.saveAccountChange("accountUpdate", JSONObject().put("id", line.id).put("archived", !archived)) })
    }
    // What else it touches (schedules, loan details) is said first; else it's at once.
    fun setClosed(line: AccountLine, archived: Boolean) {
        vm.query("accountUpdatePreview", JSONObject().put("id", line.id).put("archived", archived), onError = { closeNow(line, archived) }) { found ->
            val lines = EditReview.impactLines(found, budget)
            if (lines.isEmpty()) closeNow(line, archived) else closing = Triple(line, archived, lines)
        }
    }
    if (visible) closing?.let { (line, archived, lines) ->
        AlertDialog(onDismissRequest = { closing = null },
            title = { Text(if (archived) stringResource(R.string.account_close_title, line.name) else stringResource(R.string.account_reopen_title, line.name)) },
            text = { Text(lines.joinToString("\n")) },
            confirmButton = { TextButton({ closing = null; closeNow(line, archived) }) { Text(if (archived) stringResource(R.string.account_close) else stringResource(R.string.account_reopen)) } },
            dismissButton = { TextButton({ closing = null }) { Text(stringResource(R.string.common_cancel)) } }, containerColor = ur.surface)
    }
    Box(Modifier.fillMaxSize()) {
        GlassTop(Modifier.fillMaxSize(), top = {
            // Learn's practice budget says so on every page.
            val practicing = remember(budget) { app.urbudget.nativeapp.isPracticeBudget(budget) }
            PhoneTopBar(stringResource(R.string.tab_accounts), subtitle = if (practicing) stringResource(R.string.guide_practice_budget) else null, actions = {
                PageHelpButton(PageHelp.ACCOUNTS)
                if (!app.urbudget.nativeapp.openForViewing(app.urbudget.nativeapp.NativeServices.syncStatus.collectAsStateWithLifecycle().value, identity))
                    RoundIconButton(Icons.Outlined.Add, stringResource(R.string.account_add), add, Modifier.tourTarget(pageTarget(PageHelp.ACCOUNTS, "add")))
                if (visible) bar()
            })
            PageProgress(page)
        }) { PageContent(page) {
            PageList(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = Gutter, end = Gutter, bottom = DockRoom)) {
                if (summary != null) item(key = "networth", contentType = "networth") {
                    val worth = summary.optLong("netWorth")
                    Row(pageItem().fillMaxWidth().padding(bottom = 4.dp).clip(RoundedCornerShape(18.dp)).background(ur.surface).padding(horizontal = 18.dp, vertical = 14.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(stringResource(R.string.net_worth), color = ur.muted, style = MaterialTheme.typography.bodyMedium)
                            val shown = money(worth, currency)
                            Text(shown, Modifier.spokenAmounts(shown), fontSize = 26.sp, fontWeight = FontWeight.ExtraBold, style = Tabular, color = if (worth < 0) ur.negative else ur.text)
                        }
                        Icon(Icons.Outlined.AccountBalanceWallet, null, Modifier.size(28.dp), tint = ur.accent)
                    }
                }
                page.error?.let { message -> item(key = "error") { PageError(message, page.retry, pageItem().padding(vertical = 8.dp)) } }
                when {
                    // Worked out quickly, the accounts come in with nothing before them; only a slow first time shows the spinner.
                    sections == null -> if (page.error == null) item(key = "loading") { DelayedSpinner(Modifier.fillMaxWidth().height(240.dp)) }
                    sections.isEmpty() -> item(key = "empty") { Box(pageItem()) { EmptyState(stringResource(R.string.accounts_empty_title), stringResource(R.string.accounts_empty_detail), stringResource(R.string.account_add), add) } }
                }
                sections.orEmpty().forEach { section ->
                    val isOpen = section.key !in folded
                    item(key = "section:${section.key}", contentType = "section") {
                        Box(pageItem().padding(top = 6.dp, bottom = 6.dp)) {
                            FoldingHeader(section.name, isOpen, {
                                folded = if (isOpen) folded + section.key else folded - section.key
                                AccountSectionMemory.set(identity, folded)
                            }, section.totalText, if (section.key != "closed" && section.total < 0) ur.negative else ur.text)
                        }
                    }
                    if (isOpen) itemsIndexed(section.lines, key = { _, line -> "account:${line.id}" }, contentType = { _, _ -> "account" }) { index, line ->
                        // A row acts on the account as drawn (its menu moves, closes, reconciles it): not while that's being replaced.
                        // The first account is where the tour points to say what the list is.
                        val first = section === sections?.firstOrNull() && index == 0
                        AccountRow(line, pageItem().cardSegment(index, section.lines.size, cardFill()).heldBack(page)
                            .then(if (first) Modifier.tourTarget(pageTarget(PageHelp.ACCOUNTS, "list")) else Modifier), divider = index < section.lines.lastIndex,
                            open = { open(line.account) }, edit = { edit(line.account) }, reconcile = { reconcile(line.account) },
                            loan = if (line.loan && loans != null) ({ loans.plan(line.account) }) else null,
                            moveUp = if (index > 0) ({ move(line, section, -1) }) else null,
                            moveDown = if (index < section.lines.lastIndex) ({ move(line, section, 1) }) else null,
                            toggleClosed = { setClosed(line, !line.archived) })
                    }
                }
            }
        } }
    }
}

@Composable
private fun AccountRow(line: AccountLine, modifier: Modifier, divider: Boolean, open: () -> Unit, edit: () -> Unit, reconcile: () -> Unit, loan: (() -> Unit)?,
                       moveUp: (() -> Unit)?, moveDown: (() -> Unit)?, toggleClosed: () -> Unit) {
    var menu by remember(LocalTabVisible.current) { mutableStateOf(false) }
    val outside = !line.inNetWorth
    Box(modifier) {
        ListRow(line.name, subtitle = line.subtitle, icon = iconForType(line.type, line.kind),
            iconTint = when { outside -> ur.muted; line.kind == "cash" -> ur.positive; line.kind == "credit" -> ur.accent; else -> ur.text2 },
            iconFill = when { outside -> ur.zeroSoft; line.kind == "cash" -> ur.positiveSoft; line.kind == "credit" -> ur.accentSoft; else -> ur.zeroSoft },
            // At the largest text the balance goes under the name rather than breaking it inside a word.
            titleColor = if (outside) ur.text2 else ur.text, onClick = open, onLongClick = { menu = true }, divider = divider, stackable = true, trailing = {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    // A mark coming or going eases in beside the balance rather than popping.
                    AnimatedVisibility(line.needsCategory > 0, enter = fadeIn() + scaleIn(), exit = fadeOut() + scaleOut()) { AttentionDot() }
                    val approvals = remember { intArrayOf(0) }
                    if (line.approvals > 0) approvals[0] = line.approvals
                    AnimatedVisibility(line.approvals > 0, enter = fadeIn() + scaleIn(), exit = fadeOut() + scaleOut()) { CountBadge(approvals[0]) }
                    Text(line.balanceText, Modifier.spokenAmounts(line.balanceText), style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1,
                        color = when { outside -> ur.muted; line.balance < 0 -> ur.negative; else -> ur.text })
                }
            })
        UrMenu(menu, { menu = false }) {
            UrMenuItem(text = { Text(stringResource(R.string.account_edit)) }, leadingIcon = { Icon(Icons.Outlined.Edit, null) }, onClick = { menu = false; edit() })
            UrMenuItem(text = { Text(stringResource(R.string.reconcile_action)) }, leadingIcon = { Icon(Icons.Outlined.Lock, null) }, enabled = !line.archived, onClick = { menu = false; reconcile() })
            if (loan != null) UrMenuItem(text = { Text(stringResource(R.string.account_loan_details)) }, leadingIcon = { Icon(Icons.Outlined.Calculate, null) }, onClick = { menu = false; loan() })
            MenuDivider()
            UrMenuItem(text = { Text(stringResource(R.string.common_move_up)) }, leadingIcon = { Icon(Icons.Outlined.ArrowUpward, null) }, enabled = moveUp != null, onClick = { menu = false; moveUp?.invoke() })
            UrMenuItem(text = { Text(stringResource(R.string.common_move_down)) }, leadingIcon = { Icon(Icons.Outlined.ArrowDownward, null) }, enabled = moveDown != null, onClick = { menu = false; moveDown?.invoke() })
            MenuDivider()
            UrMenuItem(text = { Text(if (line.archived) stringResource(R.string.account_reopen) else stringResource(R.string.account_close)) },
                leadingIcon = { Icon(if (line.archived) Icons.Outlined.Unarchive else Icons.Outlined.Archive, null) }, onClick = { menu = false; toggleClosed() })
        }
    }
}

/**
 * Adding or editing an account. A debt's loan details are part of it, as on the desktop: `focusLoan`
 * opens it at them (a loan's "Loan details", or recording a payment before there are any). Its tour
 * (the type, the balance, net worth) is its ?'s, and starts by itself once when [fromGuide] opened it
 * (the first month's Add an account) or on the practice budget (formTourStarts).
 */
@Composable
internal fun AccountDialog(original: JSONObject?, budget: JSONObject, vm: BudgetViewModel, focusLoan: Boolean = false, fromGuide: Boolean = false, close: () -> Unit) {
    val openedBudget = remember { budget }
    val formTour = rememberFormTour(FormTours.ACCOUNT, fromGuide, isPracticeBudget(budget))
    val state by vm.state.collectAsStateWithLifecycle()
    val accountId = remember { original?.text("id")?.ifBlank { null } ?: UUID.randomUUID().toString() }
    // The types and what each makes an account are the engine's (accountView); the form opens once they're read.
    val view = rememberAccountView(vm, budget) ?: return
    var name by remember { mutableStateOf(original?.text("name") ?: "") }
    val existingKind = original?.text("kind")?.ifBlank { null }
    // An account opens on the type the engine reads it as (an imported debt stays a debt), unless that
    // type is of another kind: then on the guess from its kind, so an edit never moves its history.
    val startType = remember { if (original == null) "checking" else view[accountId]?.editingType ?: original.text("accountType").ifBlank { "checking" } }
    var type by remember { mutableStateOf(startType) }
    val kind = view.kindOf(type) ?: "tracking"
    // A new debt's balance is typed as its size, and said to be owed (the default) or a positive
    // balance. An existing account's stays signed, as saved: an overpaid card keeps its credit.
    val sized = original == null && view.liability(type)
    var mode by remember { mutableStateOf("owed") }
    // A new account's balance starts empty, as on iPhone: a "0.00" already there would have the typed
    // balance added after it ("0.003500"). Left empty, it's saved as 0.
    var balance by remember { mutableStateOf(original?.let { amountText(it.optLong("openingBalance")) } ?: "") }
    // A card's limit: the credit left shows on the account, and its texts' credit left gives what's owed.
    var limit by remember { mutableStateOf(smsCreditLimit(original)?.let(::amountText) ?: "") }
    var note by remember { mutableStateOf(original?.text("note") ?: "") }
    var archived by remember { mutableStateOf(original?.optBoolean("archived") ?: false) }
    var includeCD by remember { mutableStateOf(false) }
    var netWorth by remember { mutableStateOf(original?.let(AccountTypes::inNetWorth) ?: true) }
    // F05 (brief 01): changes to its reconciled entries are reviewed first.
    val protecting = original?.optBoolean("confirmReconciledChanges") ?: false
    var protect by remember { mutableStateOf(protecting) }
    // A close, reopen or type change that touches more than the account, said before it's saved.
    var impact by remember { mutableStateOf<Pair<String, List<String>>?>(null) }
    var afterImpact by remember { mutableStateOf<(() -> Unit)?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val typeChoices = remember(existingKind, languageKey(), budget.supportsDeposits) { editableAccountTypes(budget).filter { existingKind == null || view.kindOf(it.first) == existingKind } }
    // A debt's loan details (LoanDetails.kt), saved with the account.
    val savedLoan = remember { original?.let { budget.rows("loans").firstOrNull { it.text("accountId") == accountId } } }
    var loan by remember { mutableStateOf(loanDraft(savedLoan)) }
    var loanChanged by remember { mutableStateOf(false) }
    // A loan imported from YNAB can start from its imported terms, but only when asked: filling
    // them in unasked would save them (and start charging interest) with any edit to the account,
    // and bring them back after they'd been cleared.
    var importable by remember { mutableStateOf<JSONObject?>(null) }
    var imported by remember { mutableStateOf(false) }
    val lookups = rememberPreviewJobs(Unit)
    LaunchedEffect(Unit) {
        if (original == null || !original.has("source") || savedLoan != null) return@LaunchedEffect
        lookups.track(vm.query("loanTerms", JSONObject().put("accountId", accountId), onError = {}, anyRevision = true) { terms ->
            if (terms.optLong("monthlyPayment") > 0) importable = terms
        })
    }
    // Loan details are for debts outside the budget, and stay editable on any account that has them.
    val showLoan = view.loanType(type) || savedLoan != null
    retainEditorDraft(vm, "account", openedBudget, JSONObject().put("name", name).put("type", type).put("balance", balance).put("limit", limit)
        .put("note", note).put("archived", archived).put("netWorth", netWorth)
        .put("loanRate", loan.rate).put("loanPayment", loan.payment).put("loanFees", loan.fees).put("loanCategory", loan.category))
    FormDialog(if (original == null) stringResource(R.string.account_add) else stringResource(R.string.account_edit), rememberLeave(changed(name, type, balance, limit, note, archived, netWorth, protect, includeCD, mode, loan), close),
        confirm = if (original == null) stringResource(R.string.common_add) else stringResource(R.string.common_save), onConfirm = {
        runCatching {
            requireCurrentBudget(openedBudget, vm)
            require(name.isNotBlank()) { Words[R.string.account_name_required] }
            val typed = amountValue(balance.ifBlank { "0" })
            // Only tracking accounts can stay out of net worth.
            val counted = kind != "tracking" || netWorth
            // Saved only when touched; null terms remove them.
            val changeLoan = showLoan && loanChanged
            val terms = if (changeLoan) loanTermsOf(loan) else null
            val creditLimit = if (kind == "credit" && limit.isNotBlank()) amountValue(limit).also { require(it > 0) { Words[R.string.account_credit_limit_positive] } } else null
            // One engine change (accounts.rs): the account with a card's payment category (renamed with it, by
            // id), a cleared limit taken away, and the loan's details when they changed.
            if (original == null) {
                // The balance as typed, with what it means: the engine signs it, once.
                val params = JSONObject().put("id", accountId).put("name", name.trim()).put("accountType", type)
                    .put("balance", if (sized) kotlin.math.abs(typed) else typed).put("balanceMode", if (sized) mode else "signed")
                    .put("note", note).put("netWorth", counted)
                if (type == "termDeposit") params.put("onBudget", includeCD)
                creditLimit?.let { params.put("creditLimit", it) }
                vm.saveAccountChange("accountCreate", params, terms)
            } else {
                val change = JSONObject().put("id", accountId)
                if (name.trim() != original.text("name")) change.put("name", name.trim())
                // A type left as the form found it stays as saved: renaming an imported tracked card never makes it a debt.
                if (type != startType) change.put("accountType", type)
                if (note != original.text("note")) change.put("note", note)
                if (typed != original.optLong("openingBalance")) change.put("openingBalance", typed)
                if (archived != original.optBoolean("archived")) change.put("archived", archived)
                if (counted != AccountTypes.inNetWorth(original)) change.put("netWorth", counted)
                if (kind == "credit" && creditLimit != smsCreditLimit(original)) change.put("creditLimit", creditLimit ?: JSONObject.NULL)
                val save = {
                    vm.saveAccountChange("accountUpdate", change, terms, removeLoan = changeLoan && terms == null, protect = protect.takeIf { it != protecting })
                    close()
                }
                // What a close, reopen or type change touches beyond the account is said first (accountUpdatePreview).
                if (!change.has("archived") && !change.has("accountType")) save()
                else vm.query("accountUpdatePreview", JSONObject(change.toString()), onError = { save() }) { found ->
                    val lines = EditReview.impactLines(found, budget)
                    if (lines.isEmpty()) save()
                    else {
                        val title = when {
                            !change.has("archived") -> Words[R.string.account_retype_title, original.text("name")]
                            archived -> Words[R.string.account_close_title, original.text("name")]
                            else -> Words[R.string.account_reopen_title, original.text("name")]
                        }
                        impact = title to lines
                        afterImpact = save
                    }
                }
                return@runCatching
            }
            close()
        }.onFailure { error = it.message }
    }, tour = formTour) {
        Field(name, { name = it }, stringResource(R.string.account_name))
        Box(Modifier.tourTarget(formTarget(FormTours.ACCOUNT, "type"))) { Choice(stringResource(R.string.account_type), type, typeChoices, { type = it }) }
        Notice(when {
            type == "termDeposit" -> stringResource(R.string.deposit_budget_help)
            kind == "cash" -> stringResource(R.string.account_kind_cash_help)
            kind == "credit" -> stringResource(R.string.account_kind_credit_help)
            else -> stringResource(R.string.account_kind_tracking_help)
        },
            tone = "info", icon = iconForType(type, kind))
        // An existing account's opening balance is a figure of the budget's: masked until shown (Hide amounts).
        PrivateAmountField(balance, { typedNow ->
            // A debt's size: a pasted minus means owed, and goes.
            if (sized && typedNow.trimStart().startsWith("-") || sized && typedNow.trimStart().startsWith("−")) { mode = "owed"; balance = typedNow.trimStart().drop(1).trimStart() }
            else balance = typedNow
        }, if (original == null) stringResource(R.string.account_current_balance, budget.text("currency")) else stringResource(R.string.account_opening_balance, budget.text("currency")),
            Modifier.tourTarget(formTarget(FormTours.ACCOUNT, "balance")), ltr = false)
        if (sized) {
            Segmented(listOf("owed" to stringResource(R.string.account_balance_owed), "positive" to stringResource(R.string.account_balance_positive)), mode, { mode = it })
            // What it's saved as: the size typed, below zero when owed (the engine signs it by `balanceMode`).
            val preview = runCatching { kotlin.math.abs(amountValue(balance.ifBlank { "0" })).let { if (mode == "owed") -it else it } }.getOrNull()
            if (preview != null) stringResource(R.string.account_balance_starts, money(preview, budget.text("currency"))).let {
                Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall.merge(Tabular), color = if (preview < 0) ur.negative else ur.muted)
            }
        }
        // How to write what's owed, on an account that is a debt; a checking account's form doesn't mention debt.
        val balanceHelp = listOfNotNull(if (view.liability(type) && !sized) stringResource(R.string.account_owed_negative) else null,
            if (original == null) null else stringResource(R.string.account_opening_changes_history)).joinToString(" ")
        if (balanceHelp.isNotEmpty()) Text(balanceHelp, style = MaterialTheme.typography.bodySmall, color = ur.muted)
        if (kind == "credit") {
            PrivateAmountField(limit, { limit = it }, stringResource(R.string.account_credit_limit, budget.text("currency")), ltr = false)
            Text(stringResource(R.string.account_credit_limit_help), style = MaterialTheme.typography.bodySmall, color = ur.muted)
        }
        if (original != null) Text(stringResource(R.string.account_kind_switch_help),
            style = MaterialTheme.typography.bodySmall, color = ur.muted)
        if (showLoan) {
            LoanDetailsFields(budget, state.summary, type, loan, { loan = it; loanChanged = true }, imported,
                importable?.let { terms -> { loan = loanDraft(terms); loanChanged = true; imported = true } }, focusLoan)
            if (!view.loanType(type)) Text(stringResource(R.string.loan_details_not_loan_type, typeLabel(type).lowercase()),
                style = MaterialTheme.typography.bodySmall, color = ur.muted)
        }
        Field(note, { note = it }, stringResource(R.string.note_label), lines = 3)
        if (kind == "tracking" || original != null) ListCard {
            if (original == null && type == "termDeposit") {
                SwitchRow(stringResource(R.string.deposit_in_budget), includeCD, { includeCD = it }, divider = true)
            }
            if (kind == "tracking") Box(Modifier.tourTarget(formTarget(FormTours.ACCOUNT, "netWorth"))) {
                SwitchRow(stringResource(R.string.account_count_in_net_worth), netWorth, { netWorth = it }, divider = original != null,
                    subtitle = if (netWorth) null else stringResource(R.string.account_count_in_net_worth_off))
            }
            if (original != null) SwitchRow(stringResource(R.string.account_closed), archived, { archived = it }, subtitle = stringResource(R.string.account_closed_detail))
        }
        if (original != null && budget.supportsPlans) ListCard {
            SwitchRow(stringResource(R.string.account_protect_reconciled), protect, { protect = it },
                subtitle = listOf(stringResource(R.string.account_protect_reconciled_help), stringResource(R.string.account_protect_reconciled_older)).joinToString(" "),
                // Every sentence: what it does and what older apps do are read whole.
                subtitleLines = Int.MAX_VALUE)
        }
        FormError(error)
    }
    impact?.let { (title, lines) ->
        AlertDialog(onDismissRequest = { impact = null; afterImpact = null }, title = { Text(title) }, text = { Text(lines.joinToString("\n")) },
            confirmButton = { TextButton({ val then = afterImpact; impact = null; afterImpact = null; then?.invoke() }) { Text(stringResource(R.string.common_save)) } },
            dismissButton = { TextButton({ impact = null; afterImpact = null }) { Text(stringResource(R.string.common_cancel)) } }, containerColor = ur.surface)
    }
}

/** Reconciling, as YNAB asks it: is the cleared balance what the bank says? If not, enter the bank's. */
@Composable
internal fun ReconcileDialog(account: JSONObject, budget: JSONObject, summary: JSONObject?, vm: BudgetViewModel, close: () -> Unit) {
    val openedBudget = remember { budget }
    val currency = budget.text("currency")
    val total = remember(summary, account) { summary?.rows("accounts")?.firstOrNull { it.text("id") == account.text("id") } }
    val statementBalance = total?.let { it.optLong("clearedThroughToday", it.optLong("cleared")) } ?: 0L
    var differs by remember { mutableStateOf(false) }
    var balance by remember { mutableStateOf(amountText(statementBalance)) }
    var date by remember { mutableStateOf(LocalDate.now().toString()) }
    var preview by remember { mutableStateOf<Long?>(null) }
    var loading by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val adjustmentId = remember { UUID.randomUUID().toString() }
    val contextKey = remember(budget, balance, date) { Any() }
    val currentContext by rememberUpdatedState(contextKey)
    val previews = rememberPreviewJobs(contextKey)
    LaunchedEffect(budget) { preview = null; loading = false }
    fun review() = runCatching {
        requireCurrentBudget(openedBudget, vm)
        val params = JSONObject().put("accountId", account.text("id")).put("balance", amountValue(balance)).put("date", date).put("adjustmentId", adjustmentId)
        loading = true
        previews.track(vm.query("reconcile", params, onError = { if (currentContext == contextKey) loading = false }) { candidate ->
            if (currentContext == contextKey) { preview = candidate.row("transactions", adjustmentId)?.optLong("amount") ?: 0; loading = false }
        })
    }.onFailure { error = it.message }
    retainEditorDraft(vm, "reconcile", openedBudget, JSONObject().put("account", account).put("balance", balance).put("date", date).put("differs", differs))
    FormDialog(stringResource(R.string.reconcile_title, account.text("name")), rememberLeave(changed(balance, date), close),
        confirm = if (preview == null) stringResource(R.string.common_review) else if (preview == 0L) stringResource(R.string.reconcile_action) else stringResource(R.string.reconcile_adjust_finish), onConfirm = {
        runCatching {
            requireCurrentBudget(openedBudget, vm)
            if (preview == null) review()
            else { vm.runCommand("reconcile", JSONObject().put("accountId", account.text("id")).put("balance", amountValue(balance)).put("date", date).put("adjustmentId", adjustmentId)); close() }
        }.onFailure { error = it.message }
    }, enabled = total != null && !loading && (differs || preview != null)) {
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            Text(stringResource(R.string.reconcile_question_start), color = ur.text2, style = MaterialTheme.typography.bodyLarge)
            val cleared = money(statementBalance, currency)
            Text(cleared, Modifier.spokenAmounts(cleared), fontSize = 34.sp, fontWeight = FontWeight.ExtraBold, style = Tabular, color = ur.text)
            Text(stringResource(R.string.reconcile_question_end), color = ur.text2, style = MaterialTheme.typography.bodyLarge)
        }
        if (!differs && preview == null) Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            SecondaryButton(stringResource(R.string.common_no), { differs = true }, Modifier.weight(1f))
            PrimaryButton(stringResource(R.string.common_yes), { balance = amountText(statementBalance); review() }, Modifier.weight(1f), enabled = total != null && !loading, color = ur.positive)
        }
        if (differs) {
            // It starts at the cleared balance, a figure of the budget's: masked until shown (Hide amounts).
            PrivateAmountField(balance, { balance = it; preview = null; loading = false }, stringResource(R.string.reconcile_bank_balance), ltr = false)
            DateField(date, { date = it; preview = null; loading = false }, stringResource(R.string.reconcile_statement_date))
            Text(stringResource(R.string.reconcile_help), color = ur.muted, style = MaterialTheme.typography.bodySmall)
        }
        // The check is usually back in a moment: only a slow one shows the line, in a slot that's always there.
        PageProgress(heldFor(loading))
        preview?.let {
            if (it == 0L) Notice(stringResource(R.string.reconcile_match), tone = "positive", icon = Icons.Outlined.Lock)
            else Notice(stringResource(R.string.reconcile_adjustment, money(it, currency)), tone = "attention", icon = Icons.Outlined.WarningAmber)
        }
        FormError(error)
    }
}

internal fun editableAccountTypes(budget: JSONObject) =
    accountTypes().filter { budget.supportsDeposits || it.first != "termDeposit" }

/** The account types, as stored ids and their names in the interface's language. */
internal fun accountTypes(): List<Pair<String, String>> = listOf(
    "checking" to R.string.account_type_checking, "savings" to R.string.account_type_savings, "cash" to R.string.account_type_cash,
    "creditCard" to R.string.account_kind_credit, "lineOfCredit" to R.string.account_type_line_of_credit, "investment" to R.string.account_type_investment,
    "termDeposit" to R.string.account_type_term_deposit_one,
    "retirement" to R.string.account_type_retirement, "mortgage" to R.string.account_type_mortgage, "autoLoan" to R.string.account_type_auto_loan,
    "studentLoan" to R.string.account_type_student_loan, "personalLoan" to R.string.account_type_personal_loan, "medicalDebt" to R.string.account_type_medical_debt,
    "property" to R.string.account_type_property, "vehicle" to R.string.account_type_vehicle, "receivable" to R.string.account_type_receivable,
    "otherAsset" to R.string.account_type_other_asset, "otherDebt" to R.string.account_type_other_debt,
).map { (id, name) -> id to Words[name] }
