package app.urbudget.nativeapp.ui

import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.CallMade
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.Tone
import app.urbudget.nativeapp.*
import app.urbudget.nativeapp.R
import org.json.JSONObject
import java.time.LocalDate

/*
 * What an account of certificates or savings shows of itself: a card over its transactions, and the
 * page the card opens in the register's place, as an investment account's does (HoldingsScreen.kt).
 * The card and the page are one read, so the page opens on what the card showed. Every step on them
 * is a button or a menu that opens a form (DepositForm.kt).
 */

/** An account's own report in words: one or the other, by what the account is. */
@Immutable
internal class DepositsView(val certificates: CertificatesView?, val savings: SavingsPageView?)

internal fun depositsView(report: JSONObject, account: JSONObject, budget: JSONObject): DepositsView {
    val names = budget.rows("accounts").associate { it.text("id") to it.text("name") }
    val currency = budget.text("currency")
    return if (account.isSavingsAccount()) DepositsView(null, Deposits.savings(report, currency) { names[it].orEmpty() })
    else DepositsView(Deposits.certificates(report, currency) { names[it].orEmpty() }, null)
}

@Composable
internal fun rememberDeposits(vm: BudgetViewModel, budget: JSONObject, account: JSONObject): PageState<DepositsView> {
    val today = LocalDate.now().toString()
    return rememberPage(vm, "deposits", account.text("id") to languageKey(), budget, today) {
        depositsView(vm.await(Deposits.report(account), Deposits.accountRequest(account.text("id"), today)).getOrThrow(), account, budget)
    }
}

/** What a tap on a page's step does; null where the budget is open for viewing or the account is closed. */
private typealias Act = ((DepositAsk) -> Unit)?

// ---------- The account's card ----------

/** Certificates or goals on an account's card; its page has them all. */
private const val CardLines = 3

/**
 * A savings or certificate account's card, over its transactions: the certificates it holds, or what
 * it earns and is for, and whatever needs an answer with the buttons that give it. The account's
 * balance is over it. [open] opens the page.
 */
@Composable
internal fun DepositCard(account: JSONObject, budget: JSONObject, vm: BudgetViewModel, desk: DepositDesk, viewOnly: Boolean, modifier: Modifier = Modifier, open: () -> Unit) {
    val accountId = account.text("id")
    val savings = account.isSavingsAccount()
    val page = rememberDeposits(vm, budget, account)
    val changes = !viewOnly && !account.optBoolean("archived")
    val act: Act = if (changes) ({ desk.begin(it, accountId) }) else null
    ListCard(modifier) {
        PageProgress(page, Modifier.offset(y = 2.dp))
        // The heading opens the page, where there's anything on it.
        val opens = savings || page.value?.certificates?.let { it.certificates.isNotEmpty() || it.past.isNotEmpty() } == true
        Row(Modifier.fillMaxWidth().then(if (opens) Modifier.clickable(role = Role.Button, onClick = open) else Modifier).heightIn(min = 48.dp).padding(start = 16.dp, end = 12.dp, top = 4.dp),
            verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(if (savings) R.string.deposit_interest_and_goals else R.string.deposit_certificates), Modifier.weight(1f).semantics { heading() },
                style = MaterialTheme.typography.titleSmall, color = ur.text)
            if (opens) Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.size(20.dp), tint = ur.muted)
        }
        PageContent(page) {
            val view = page.value
            Column(Modifier.animateContentSize().heldBack(page)) {
                when {
                    view?.certificates != null -> CertificatesSummary(view.certificates, act, open)
                    view?.savings != null -> SavingsSummary(view.savings, act)
                    page.error != null -> PageError(page.error, page.retry, Modifier.padding(16.dp))
                    // What's coming takes this much room, so the transactions under the card stay put as it arrives.
                    else -> Placeholder(remember(budget, accountId) { cardRoom(account, budget) })
                }
            }
        }
    }
}

private fun cardRoom(account: JSONObject, budget: JSONObject): Dp {
    val id = account.text("id")
    if (account.isSavingsAccount()) {
        val plan = budget.rows("savingsPlans").firstOrNull { it.text("id") == id }
        return 80.dp + 76.dp * (plan?.rows("goals")?.size ?: 0).coerceAtMost(CardLines) + 64.dp
    }
    return 79.dp * budget.rows("termDeposits").count { it.text("accountId") == id && it.isNull("closed") }.coerceIn(1, CardLines)
}

@Composable
private fun CertificatesSummary(view: CertificatesView, act: Act, open: () -> Unit) {
    if (view.certificates.isEmpty() && view.issues.isEmpty()) {
        DepositPrompt(Icons.Outlined.AccountBalance, stringResource(R.string.deposit_no_certificates_open), stringResource(R.string.deposit_add_each_deposit_your_bank_is_holding_to),
            Modifier.padding(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 16.dp)) {
            act?.let { SecondaryButton(stringResource(R.string.deposit_open_certificate), { it(DepositAsk.certificate("open")) }, Modifier.fillMaxWidth(), icon = Icons.Outlined.Add) }
        }
        return
    }
    // One question at a time, and the certificate it's about isn't listed again under it.
    val first = view.issues.firstOrNull()
    val rest = view.certificates.filter { it.id != first?.key }
    val more = rest.size > CardLines || view.issues.size > 1
    first?.let {
        IssueRow(it, act, Modifier.padding(start = 16.dp, end = 16.dp, top = 6.dp, bottom = 16.dp))
        if (rest.isNotEmpty() || more) Hairline(start = 16.dp)
    }
    val shown = rest.take(CardLines)
    shown.forEachIndexed { i, certificate -> key(certificate.id) { CertificateLineRow(certificate.line, i < shown.lastIndex || more, open) } }
    if (more) TextButton(open, Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
        Text(stringResource(R.string.show_all_count, Money.count(view.certificates.size.toLong())), color = ur.accent, fontWeight = FontWeight.SemiBold)
    }
}

@Composable
private fun SavingsSummary(view: SavingsPageView, act: Act) {
    if (view.now.isEmpty()) RatePrompt(act, Modifier.padding(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 16.dp), primary = false)
    else StatGrid(view.now, Modifier.padding(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 14.dp))
    view.goals.take(CardLines).forEach { goal -> key(goal.category) { Hairline(start = 16.dp); GoalRow(goal) } }
    if (act != null && view.now.isNotEmpty())
        SecondaryButton(stringResource(R.string.deposit_record_interest), { act(DepositAsk.savings("credit")) }, Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 16.dp), icon = Icons.Outlined.Add)
}

/** An account that says nothing of what it earns yet, and the step that starts it. */
@Composable
private fun RatePrompt(act: Act, modifier: Modifier = Modifier, primary: Boolean) {
    DepositPrompt(Icons.Outlined.Percent, stringResource(R.string.deposit_how_much_does_this_account_earn), stringResource(R.string.deposit_add_its_interest_rate_to_see_the_next), modifier) {
        if (act != null) {
            val label = stringResource(R.string.deposit_add_interest_rate)
            if (primary) EvenOrStacked {
                PrimaryButton(label, { act(DepositAsk.savings("configure")) }, icon = Icons.Outlined.Add)
                SecondaryButton(stringResource(R.string.deposit_record_interest), { act(DepositAsk.savings("credit")) })
            } else SecondaryButton(label, { act(DepositAsk.savings("configure")) }, Modifier.fillMaxWidth(), icon = Icons.Outlined.Add)
        }
    }
}

// ---------- The account's page ----------

/** Wide enough for two columns, as the holdings page has it. */
private val TwoColumns = 700.dp
/** A page's top bar under the status bar (PhoneTopBar). */
private val BarHeight = 64.dp

/**
 * A savings or certificate account's own page: what it holds and earns, whatever needs an answer, and
 * every step a button away. In two columns where there's room, and either side of a hinge.
 */
@Composable
internal fun DepositScreen(account: JSONObject, budget: JSONObject, vm: BudgetViewModel, viewOnly: Boolean, onBack: () -> Unit, bar: @Composable RowScope.() -> Unit, docked: Boolean = true) {
    val accountId = account.text("id")
    val savings = account.isSavingsAccount()
    val page = rememberDeposits(vm, budget, account)
    val desk = rememberDepositDesk(vm)
    val changes = !viewOnly
    val act: Act = if (changes) ({ desk.begin(it, accountId) }) else null
    // A closed account's certificates can still be settled; nothing new is started on it.
    val opens = changes && !account.optBoolean("archived")
    // The lists opened out, by their card.
    var expanded by rememberSaveable(accountId) { mutableStateOf(emptyList<String>()) }
    val folds = Folds(expanded.toSet()) { key -> expanded = if (key in expanded) expanded - key else expanded + key }
    val view = page.value
    val parts = remember(view, act != null, opens, expanded) {
        DepositParts(view, act, opens, folds, page)
    }
    DepositLayout(page, account.text("name"), stringResource(if (savings) R.string.deposit_interest_and_goals else R.string.deposit_certificates), onBack, docked, bar, parts)
    DepositForms(desk, vm, viewOnly)
}

/** The page's cards, for one column or two. */
private class DepositParts(private val view: DepositsView?, private val act: Act, private val opens: Boolean, private val folds: Folds, private val page: PageState<*>) {
    val whole: LazyListScope.() -> Unit = {
        view?.certificates?.let { certificatesHeader(it, act, opens, page); certificates(it, act, opens, page); ahead(it, folds, page); past(it, folds, page) }
        view?.savings?.let { savingsHeader(it, act.takeIf { opens }, page); goals(it, act.takeIf { opens }, page); interestMonths(it); history(it, act.takeIf { opens }, folds, page); rates(it, act.takeIf { opens }, folds, page) }
    }
    /** In two columns: what it holds, and beside it what's coming up and what's past. */
    val start: LazyListScope.() -> Unit = {
        view?.certificates?.let { certificatesHeader(it, act, opens, page); certificates(it, act, opens, page) }
        view?.savings?.let { savingsHeader(it, act.takeIf { opens }, page); goals(it, act.takeIf { opens }, page); interestMonths(it) }
    }
    val end: LazyListScope.() -> Unit = {
        view?.certificates?.let { ahead(it, folds, page); past(it, folds, page) }
        view?.savings?.let { history(it, act.takeIf { opens }, folds, page); rates(it, act.takeIf { opens }, folds, page) }
    }
}

/** The steps few need: one credit for several certificates, and whether the account's money is in the budget. */
@Composable
private fun PageMenu(view: CertificatesView, act: (DepositAsk) -> Unit) = CardMenu(stringResource(R.string.common_more_actions)) { close ->
    fun ask(mode: String) { close(); act(DepositAsk.certificate(mode)) }
    if (view.canCombine) MenuStep(R.string.deposit_combined_credit, Icons.Outlined.Layers) { ask("batch") }
    if (view.hasLoose) MenuStep(R.string.deposit_use_existing_balance, Icons.Outlined.MoveToInbox) { ask("existing") }
    if (view.onBudget) MenuStep(R.string.deposit_exclude_from_budget, Icons.Outlined.RemoveCircleOutline) { ask("excludeBudget") }
    else MenuStep(R.string.deposit_include_in_budget, Icons.Outlined.AddCircleOutline) { ask("includeBudget") }
}

@Composable
private fun MenuStep(label: Int, icon: ImageVector, color: Color = ur.text, onClick: () -> Unit) {
    UrMenuItem(text = { Text(stringResource(label), color = color) }, onClick = onClick, leadingIcon = { Icon(icon, null, tint = if (color == ur.text) ur.text2 else color) })
}

/** The page under its bar: one list, two columns, or a list either side of the hinge, as the holdings page is laid out. */
@Composable
private fun DepositLayout(page: PageState<*>, title: String, subtitle: String, onBack: () -> Unit, docked: Boolean, bar: @Composable RowScope.() -> Unit, parts: DepositParts) {
    val single = remember { LazyListState() }
    val start = remember { LazyListState() }
    val end = remember { LazyListState() }
    val topBar: @Composable ColumnScope.() -> Unit = {
        PhoneTopBar(title, subtitle, onBack = onBack, actions = bar)
        PageProgress(page)
    }
    val waiting = page.value == null && page.error == null && !page.current
    val gap = Arrangement.spacedBy(12.dp)
    val hinge = verticalHinge()
    PageContent(page) { Box(Modifier.fillMaxSize()) {
        if (hinge != null) Row(Modifier.fillMaxSize()) {
            Box(Modifier.width(hinge.start).fillMaxHeight()) {
                GlassTop(Modifier.fillMaxSize(), top = topBar) {
                    LazyColumn(Modifier.fillMaxSize(), start, PaddingValues(start = Gutter, end = Gutter, top = glassRoom(start) + 4.dp, bottom = if (docked) DockRoom else footRoom()), verticalArrangement = gap) {
                        status(page.error, waiting, page.retry)
                        parts.start(this)
                    }
                }
            }
            Spacer(Modifier.width(hinge.width))
            LazyColumn(Modifier.weight(1f).fillMaxHeight().statusBarsPadding(), end, PaddingValues(start = Gutter, end = Gutter, top = BarHeight + 4.dp, bottom = footRoom()), verticalArrangement = gap) { parts.end(this) }
        } else GlassTop(Modifier.fillMaxSize(), top = topBar) {
            BoxWithConstraints(Modifier.fillMaxSize()) {
                // What's coming up and what's past, a little narrower than the certificates or goals.
                val side = minOf(420.dp, maxWidth * .4f)
                if (maxWidth >= TwoColumns) Row(Modifier.fillMaxSize()) {
                    val room = glassRoom(start, end)
                    LazyColumn(Modifier.weight(1f).fillMaxHeight(), start, PaddingValues(start = Gutter, top = room + 4.dp, bottom = footRoom()), verticalArrangement = gap) {
                        status(page.error, waiting, page.retry)
                        parts.start(this)
                    }
                    Spacer(Modifier.width(16.dp))
                    LazyColumn(Modifier.width(side).fillMaxHeight(), end, PaddingValues(end = Gutter, top = room + 4.dp, bottom = footRoom()), verticalArrangement = gap) { parts.end(this) }
                } else {
                    val room = glassRoom(single)
                    LazyColumn(Modifier.fillMaxSize(), single, PaddingValues(start = Gutter, end = Gutter, top = room + 4.dp, bottom = if (docked && !wideWindow()) DockRoom else footRoom()), verticalArrangement = gap) {
                        status(page.error, waiting, page.retry)
                        parts.whole(this)
                    }
                }
            }
        }
    } }
}

private fun LazyListScope.status(error: String?, waiting: Boolean, retry: () -> Unit) {
    error?.let { item(key = "deposits:error") { PageError(it, retry, Modifier.animateItem()) } }
    if (waiting) item(key = "deposits:waiting") { DelayedSpinner(Modifier.fillMaxWidth().height(320.dp)) }
}

// ---------- Certificates ----------

private fun LazyListScope.certificatesHeader(view: CertificatesView, act: Act, opens: Boolean, page: PageState<*>) {
    val menu: (@Composable () -> Unit)? = if (opens && act != null) ({ PageMenu(view, act) }) else null
    if (view.certificates.isNotEmpty()) item(key = "deposits:header", contentType = "header") {
        ListCard(Modifier.animateItem()) {
            Column(Modifier.padding(16.dp).heldBack(page), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                Row {
                    LeadFigure(stringResource(R.string.deposit_locked), view.locked, view.lockedNote, Modifier.weight(1f))
                    menu?.invoke()
                }
                if (view.stats.isNotEmpty()) StatGrid(view.stats)
            }
        }
    }
    // A certificate asks on its own card; what isn't about one asks over them all.
    val apart = view.issues.filter { it.brief == null }
    if (apart.isNotEmpty()) item(key = "deposits:issues", contentType = "issues") {
        ListCard(Modifier.animateItem()) {
            CardTitle(stringResource(R.string.payoff_needs_a_look))
            Column(Modifier.animateContentSize().heldBack(page)) {
                apart.forEachIndexed { i, issue ->
                    if (i > 0) Hairline(start = 16.dp)
                    IssueRow(issue, act, Modifier.padding(start = 16.dp, end = 16.dp, top = if (i > 0) 16.dp else 4.dp, bottom = 16.dp))
                }
            }
        }
    }
    if (view.certificates.isEmpty()) item(key = "deposits:none", contentType = "prompt") {
        ListCard(Modifier.animateItem()) {
            DepositPrompt(Icons.Outlined.AccountBalance, stringResource(R.string.deposit_no_certificates_open), stringResource(R.string.deposit_add_each_deposit_your_bank_is_holding_to), Modifier.padding(16.dp), menu) {
                if (opens && act != null) PrimaryButton(stringResource(R.string.deposit_open_certificate), { act(DepositAsk.certificate("open")) }, Modifier.fillMaxWidth(), icon = Icons.Outlined.Add)
            }
        }
    }
}

private fun LazyListScope.certificates(view: CertificatesView, act: Act, opens: Boolean, page: PageState<*>) {
    if (view.certificates.isEmpty()) return
    item(key = "deposits:certificates", contentType = "title") {
        Row(Modifier.animateItem().fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.deposit_certificates), Modifier.weight(1f).padding(start = 4.dp).semantics { heading() }, style = MaterialTheme.typography.titleMedium, color = ur.text)
            if (opens && act != null) AddButton(stringResource(R.string.deposit_open_certificate)) { act(DepositAsk.certificate("open")) }
        }
    }
    items(view.certificates, key = { "certificate:${it.id}" }, contentType = { "certificate" }) { CertificateRow(it, act, Modifier.animateItem(), page) }
}

/**
 * A certificate in a list: what it's called and holds, how far through its term it is, and when that
 * ends. The account's card and the report draw the same one.
 */
@Composable
internal fun CertificateLineRow(line: CertificateLine, divider: Boolean, onClick: (() -> Unit)?, arrow: Boolean = false) {
    val click = live(onClick)
    Column {
        Row(Modifier.fillMaxWidth().then(if (click != null) Modifier.clickable(onClick = click) else Modifier).padding(start = 16.dp, end = if (arrow && onClick != null) 12.dp else 16.dp, top = 12.dp, bottom = 12.dp)
            .semantics(mergeDescendants = true) {}, verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                BesideOrUnder(start = {
                    Text(Money.own(line.name), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = ur.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }) { Text(line.amount, Modifier.spokenAmounts(line.amount), style = MaterialTheme.typography.bodyLarge.merge(Tabular), color = ur.text, fontWeight = FontWeight.SemiBold, maxLines = 1) }
                line.detail?.let { Text(it, Modifier.offset(y = (-3).dp).spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = ur.muted) }
                TermBar(line.progress, if (line.due) ur.warning else ur.accent)
                val style = MaterialTheme.typography.bodySmall.merge(Tabular)
                val strong = line.due || line.soon
                BesideOrUnder(start = { Text(line.ends, style = style, color = ur.muted) }) {
                    Text(line.standing, style = style, color = if (strong) ur.warning else ur.text2, fontWeight = if (strong) FontWeight.SemiBold else FontWeight.Medium)
                }
            }
            if (arrow && onClick != null) Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.padding(start = 4.dp).size(18.dp), tint = ur.muted)
        }
        if (divider) Hairline(start = 16.dp)
    }
}

/**
 * One certificate: its name, rate and money, how far through its term it is, what happens at the end
 * (or, once its day has come, what the bank did), and what it backs. What can be done to it is on the
 * card or under its dots.
 */
@Composable
private fun CertificateRow(certificate: CertificateCard, act: Act, modifier: Modifier, page: PageState<*>) {
    fun ask(mode: String, category: String = "") { act?.invoke(DepositAsk.certificate(mode, certificate.id, category)) }
    ListCard(modifier) {
        Column(Modifier.padding(start = 16.dp, end = 16.dp, top = 14.dp, bottom = 16.dp).heldBack(page), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Row {
                Column(Modifier.weight(1f).semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(Money.own(certificate.name), Modifier.weight(1f, fill = false), style = MaterialTheme.typography.titleSmall, color = ur.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        certificate.rate?.let { RatePill(it, Tone.None) }
                    }
                    FittedAmount(certificate.amount, MaterialTheme.typography.titleLarge)
                }
                if (act != null) RowMenu(certificate.name) { close ->
                    fun step(mode: String) { close(); ask(mode) }
                    MenuStep(R.string.deposit_cash_out, Icons.Outlined.Payments) { step("redeem") }
                    MenuStep(R.string.deposit_renew, Icons.Outlined.Autorenew) { step(certificate.renew) }
                    MenuStep(R.string.deposit_record_profit, Icons.Outlined.AddCircleOutline) { step("payout") }
                    MenuStep(R.string.deposit_partial_withdrawal, Icons.AutoMirrored.Outlined.CallMade) { step("partial") }
                    MenuDivider()
                    MenuStep(R.string.deposit_edit_terms, Icons.Outlined.Edit) { step("edit") }
                }
            }
            Column(Modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(6.dp)) {
                TermBar(certificate.progress, if (certificate.due) ur.warning else ur.accent)
                Term(certificate.start, certificate.standing, certificate.maturity, certificate.attention)
            }
            if (certificate.issue != null) IssueRow(certificate.issue, act, own = true) else StatGrid(listOf(certificate.outcome, certificate.profit))
            if (act != null && certificate.pays) SecondaryButton(stringResource(R.string.deposit_record_profit), { ask("payout") }, Modifier.fillMaxWidth())
            if (certificate.links.isNotEmpty() || certificate.free != null) CertificateLinks(certificate, act != null, ::ask)
        }
    }
}

/** The day it started, how long it has left, and the day it matures, under its bar; the days on a line of their own where the three don't fit. */
@Composable
private fun Term(start: String, standing: String, maturity: String, attention: Boolean) {
    val style = MaterialTheme.typography.bodySmall.merge(Tabular)
    val words: @Composable () -> Unit = { Text(standing, style = style, color = if (attention) ur.warning else ur.text2, fontWeight = if (attention) FontWeight.SemiBold else FontWeight.Medium) }
    if (largeText()) words()
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(start, Modifier.weight(1f), style = style, color = ur.muted)
        if (!largeText()) words()
        Text(maturity, Modifier.weight(1f), style = style, color = ur.muted, textAlign = androidx.compose.ui.text.style.TextAlign.End)
    }
}

/** The categories its principal backs, as chips that open their steps, and the way to link what isn't yet. */
@Composable
private fun CertificateLinks(certificate: CertificateCard, changes: Boolean, ask: (String, String) -> Unit) {
    Hairline()
    Column(Modifier.animateContentSize()) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
            certificate.links.forEach { link ->
                key(link.category) {
                    Box {
                        var open by remember { mutableStateOf(false) }
                        LinkChip(link.name, link.amount, if (changes) ({ open = true }) else null)
                        UrMenu(open, { open = false }) {
                            MenuStep(R.string.common_edit, Icons.Outlined.Edit) { open = false; ask("link", link.category) }
                            MenuStep(R.string.ibkr_unlink, Icons.Outlined.LinkOff) { open = false; ask("unlink", link.category) }
                        }
                    }
                }
            }
            if (changes && certificate.free != null) FilterPill(stringResource(R.string.deposit_link_category), false, { ask("link", "") }, Icons.Outlined.Add,
                modifier = Modifier.minimumInteractiveComponentSize())
        }
        certificate.free?.let { HelpText(it, Modifier.padding(top = 4.dp)) }
    }
}

@Composable
private fun LinkChip(name: String, amount: String, open: (() -> Unit)?) {
    Row((if (open != null) Modifier.minimumInteractiveComponentSize() else Modifier.padding(vertical = 4.dp)).heightIn(min = 34.dp).clip(RoundedCornerShape(17.dp)).background(ur.zeroSoft)
        .then(if (open != null) Modifier.clickable(role = Role.Button, onClickLabel = stringResource(R.string.common_actions_for, name), onClick = open) else Modifier)
        .padding(start = 13.dp, end = if (open != null) 8.dp else 13.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(Money.own(name), Modifier.weight(1f, fill = false), color = ur.text, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(amount, Modifier.padding(start = 7.dp).spokenAmounts(amount), color = ur.text, style = Tabular, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
        if (open != null) Icon(Icons.Outlined.KeyboardArrowDown, null, Modifier.padding(start = 3.dp).size(17.dp), tint = ur.muted)
    }
}

/** What's coming, and how the last twelve months went. */
private fun LazyListScope.ahead(view: CertificatesView, folds: Folds, page: PageState<*>) {
    lines("deposits:upcoming", R.string.deposit_coming_up, view.upcoming, folds, page)
    lines("deposits:year", R.string.range_last_12_months, view.year, folds, page, first = Int.MAX_VALUE)
}

private fun LazyListScope.past(view: CertificatesView, folds: Folds, page: PageState<*>) = lines("deposits:past", R.string.deposit_past_certificates, view.past, folds, page)

// ---------- Savings ----------

private fun LazyListScope.savingsHeader(view: SavingsPageView, act: Act, page: PageState<*>) {
    item(key = "savings:header", contentType = "header") {
        ListCard(Modifier.animateItem()) {
            Column(Modifier.animateContentSize().padding(16.dp).heldBack(page), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                if (view.now.isEmpty()) RatePrompt(act, primary = true)
                else {
                    StatGrid(view.now, large = true)
                    StatGrid(view.stats)
                    if (act != null) EvenOrStacked {
                        PrimaryButton(stringResource(R.string.deposit_record_interest), { act(DepositAsk.savings("credit")) }, icon = Icons.Outlined.Add)
                        SecondaryButton(stringResource(R.string.deposit_interest_settings), { act(DepositAsk.savings("configure")) })
                    }
                }
            }
        }
    }
}

private fun LazyListScope.goals(view: SavingsPageView, act: Act, page: PageState<*>) {
    if (view.goals.isEmpty() && act == null) return
    item(key = "savings:goals", contentType = "goals") {
        ListCard(Modifier.animateItem()) {
            Column(Modifier.animateContentSize().heldBack(page)) {
                if (view.goals.isEmpty()) DepositPrompt(Icons.Outlined.TrackChanges, stringResource(R.string.deposit_what_are_you_saving_for), stringResource(R.string.deposit_link_a_category_to_follow_its_progress_here), Modifier.padding(16.dp)) {
                    SecondaryButton(stringResource(R.string.deposit_link_goal), { act?.invoke(DepositAsk.savings("goal")) }, Modifier.fillMaxWidth(), icon = Icons.Outlined.Add)
                } else {
                    CardTitle(stringResource(R.string.deposit_savings_goals), if (act == null) null else stringResource(R.string.deposit_link_goal)) { act?.invoke(DepositAsk.savings("goal")) }
                    view.goals.forEachIndexed { i, goal ->
                        if (i > 0) Hairline(start = 16.dp)
                        GoalRow(goal, menu = if (act == null) null else ({ close ->
                            MenuStep(R.string.common_edit, Icons.Outlined.Edit) { close(); act(DepositAsk.savings("goal", goal.category)) }
                            MenuStep(R.string.ibkr_unlink, Icons.Outlined.LinkOff) { close(); act(DepositAsk.savings("unlinkGoal", goal.category)) }
                        }))
                    }
                }
            }
        }
    }
}

/** A category being saved for: what it has, how close that is to its target. The report shows it too, there with its account. */
@Composable
internal fun GoalRow(goal: SavingsGoal, note: String? = null, menu: (@Composable ColumnScope.(close: () -> Unit) -> Unit)? = null) {
    Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = if (menu != null) 6.dp else 12.dp, bottom = 12.dp)) {
        Column(Modifier.weight(1f).padding(top = if (menu != null) 8.dp else 0.dp).semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(6.dp)) {
            BesideOrUnder(start = {
                Text(Money.own(goal.name), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = ur.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }) { Text(goal.available, Modifier.spokenAmounts(goal.available), style = MaterialTheme.typography.bodyLarge.merge(Tabular), color = ur.text, fontWeight = FontWeight.SemiBold, maxLines = 1) }
            // How full it is would give a hidden amount away.
            if (goal.progress != null && !AmountPrivacy.hidden) TermBar(goal.progress, if (goal.reached) ur.positive else ur.accent)
            listOfNotNull(goal.status, note).takeIf { it.isNotEmpty() }?.let { HelpText(Money.joined(it)) }
        }
        if (menu != null) RowMenu(goal.name, menu)
    }
}

private fun LazyListScope.interestMonths(view: SavingsPageView) {
    val model = view.months ?: return
    item(key = "savings:months", contentType = "chart") {
        ListCard(Modifier.animateItem()) {
            Column(Modifier.padding(start = 12.dp, end = 12.dp, top = 14.dp, bottom = 10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(stringResource(R.string.deposit_interest_by_month), Modifier.padding(horizontal = 4.dp).semantics { heading() }, style = MaterialTheme.typography.titleSmall, color = ur.text)
                ColumnChart(model, height = 180.dp, readout = false)
            }
        }
    }
}

private fun LazyListScope.history(view: SavingsPageView, act: Act, folds: Folds, page: PageState<*>) =
    lines("savings:history", R.string.deposit_interest_received, view.history, folds, page, menu = if (act == null) null else ({ line, close ->
        MenuStep(R.string.ibkr_unlink, Icons.Outlined.LinkOff) { close(); act(DepositAsk.savings("unlinkCredit", line.key)) }
    }))

private fun LazyListScope.rates(view: SavingsPageView, act: Act, folds: Folds, page: PageState<*>) =
    lines("savings:rates", R.string.deposit_rates, view.rates, folds, page, first = 3, menu = if (act == null) null else ({ line, close ->
        MenuStep(R.string.common_edit, Icons.Outlined.Edit) { close(); act(DepositAsk.savings("configure", line.key)) }
        MenuStep(R.string.common_remove, Icons.Outlined.DeleteOutline, ur.negative) { close(); act(DepositAsk.savings("removeRate", line.key)) }
    }))

// ---------- Shared pieces ----------

/** A card of lines that starts short: the rest is one button away. */
private fun LazyListScope.lines(key: String, title: Int, lines: List<DepositLine>, folds: Folds, page: PageState<*>, first: Int = 5,
                                menu: (@Composable ColumnScope.(DepositLine, close: () -> Unit) -> Unit)? = null) {
    if (lines.isEmpty()) return
    item(key = key, contentType = "lines") {
        val fold = folds.of(key)
        val shown = if (fold.open) lines else lines.take(first)
        ListCard(Modifier.animateItem()) {
            CardTitle(stringResource(title))
            Column(Modifier.animateContentSize(tween(220, easing = FastOutSlowInEasing)).heldBack(page)) {
                shown.forEachIndexed { i, line ->
                    key(line.key) { DepositLineRow(line, i < shown.lastIndex || lines.size > first, if (menu == null) null else ({ close -> menu(line, close) })) }
                }
                if (lines.size > first) TextButton(fold.toggle, Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                    Text(if (fold.open) stringResource(R.string.show_fewer) else stringResource(R.string.show_all_count, Money.count(lines.size.toLong())), color = ur.accent, fontWeight = FontWeight.SemiBold)
                }
            }
        }
    }
}

@Composable
internal fun DepositLineRow(line: DepositLine, divider: Boolean, menu: (@Composable ColumnScope.(close: () -> Unit) -> Unit)? = null) {
    ListRow(line.title, subtitle = line.detail, value = line.value, valueColor = if (line.quiet) ur.muted else toneColor(line.tone), divider = divider, stackable = true, total = line.total,
        trailing = if (menu == null) null else ({ RowMenu(line.title, menu) }))
}

/** A row's steps, under the dots at its end. */
@Composable
private fun RowMenu(name: String, items: @Composable ColumnScope.(close: () -> Unit) -> Unit) = CardMenu(stringResource(R.string.common_actions_for, name), items)

@Composable
private fun CardMenu(label: String, items: @Composable ColumnScope.(close: () -> Unit) -> Unit) {
    var open by remember { mutableStateOf(false) }
    // Its own room round the dots reaches into the card's edge, so the dots line up with the figures over and under them.
    Box(Modifier.offset(x = 12.dp)) {
        IconButton({ open = true }) { Icon(Icons.Outlined.MoreHoriz, label, Modifier.size(20.dp), tint = ur.muted) }
        UrMenu(open, { open = false }) { items { open = false } }
    }
}

/** A card's own title, with a step across from it. */
@Composable
internal fun CardTitle(text: String, action: String? = null, onAction: () -> Unit = {}) {
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(start = 16.dp, end = 4.dp, top = if (action == null) 4.dp else 2.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(text, Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.titleSmall, color = ur.text)
        if (action != null) AddButton(action, onAction)
    }
}

/** What a card or a list can be added to with, across from its title. */
@Composable
private fun AddButton(label: String, onClick: () -> Unit) = TextButton(onClick) {
    Icon(Icons.Outlined.Add, null, Modifier.size(18.dp), tint = ur.accent)
    Spacer(Modifier.width(4.dp))
    Text(label, color = ur.accent, fontWeight = FontWeight.SemiBold)
}

/** The figure a card or page is about, large, with a line of detail under it. */
@Composable
internal fun LeadFigure(label: String, value: String, note: String?, modifier: Modifier = Modifier) {
    Column(modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(1.dp)) {
        Text(label, style = MaterialTheme.typography.bodySmall, color = ur.muted)
        Rolling(value) { FittedAmount(it, MaterialTheme.typography.headlineMedium) }
        note?.let { Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = ur.muted) }
    }
}

/** An amount on one line, smaller rather than cut short where it's long. */
@Composable
internal fun FittedAmount(value: String, style: TextStyle) {
    BasicText(value, Modifier.spokenAmounts(value), style = style.merge(Tabular).merge(TextStyle(color = ur.text, fontWeight = FontWeight.Bold)), maxLines = 1,
        autoSize = TextAutoSize.StepBased(minFontSize = 14.sp, maxFontSize = style.fontSize.takeIf { it.isSp } ?: 24.sp, stepSize = 1.sp))
}

/** How far along something is, from its start to its end: a certificate's term, a goal's target. It fills as it first shows. */
@Composable
internal fun TermBar(progress: Float, color: Color, modifier: Modifier = Modifier) {
    var shown by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(progress) { shown = progress }
    val reach by animateFloatAsState(shown, tween(520, easing = FastOutSlowInEasing), label = "term")
    Box(modifier.fillMaxWidth().height(6.dp).clip(CircleShape).background(ur.text.copy(alpha = .08f))) {
        Box(Modifier.fillMaxHeight().fillMaxWidth(reach.coerceIn(0f, 1f)).clip(CircleShape).background(color))
    }
}

/** Something that needs an answer: what's going on, and under it the buttons that settle it. */
@Composable
internal fun IssueRow(issue: DepositIssue, act: ((DepositAsk) -> Unit)?, modifier: Modifier = Modifier, /** On the certificate's own card. */ own: Boolean = false) {
    val text = if (own) issue.brief ?: issue.text else issue.text
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row {
            Icon(Icons.Outlined.ErrorOutline, null, Modifier.padding(top = 1.dp).size(20.dp), tint = ur.warning)
            Spacer(Modifier.width(12.dp))
            Text(text, Modifier.weight(1f).spokenAmounts(text), style = MaterialTheme.typography.bodyMedium, color = ur.text)
        }
        if (act != null && issue.answers.isNotEmpty()) EvenOrStacked {
            issue.answers.forEachIndexed { i, answer ->
                if (i == 0) PrimaryButton(answer.label, { act(answer.ask) }) else SecondaryButton(answer.label, { act(answer.ask) })
            }
        }
    }
}

/** What a card says while the account has nothing to show yet, and the step that starts it. */
@Composable
internal fun DepositPrompt(icon: ImageVector, title: String, detail: String, modifier: Modifier = Modifier, trailing: (@Composable () -> Unit)? = null, action: (@Composable () -> Unit)? = null) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row {
            Icon(icon, null, Modifier.padding(top = 2.dp).size(20.dp), tint = ur.accent)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(title, style = MaterialTheme.typography.titleSmall, color = ur.text)
                Text(detail, style = MaterialTheme.typography.bodySmall, color = ur.muted)
            }
            trailing?.invoke()
        }
        action?.invoke()
    }
}
