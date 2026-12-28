package app.urbudget.nativeapp.ui

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.FactCheck
import androidx.compose.material.icons.outlined.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.Fresh
import app.urbudget.nativeapp.BankReviewRow
import app.urbudget.nativeapp.BankReviewSummary
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.ScopedResult
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.bankReviewChoices
import app.urbudget.nativeapp.prepareBankReview
import app.urbudget.nativeapp.summarizeBankReview
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate

/** Nothing to import: every row is already in the budget (BankSync.tsx's nothingNew). */
private fun nothingNew(review: JSONObject) = review.text("error").isBlank() && review.rows("rows").all { it.optBoolean("duplicate") }

/** One linked account's download, as the screen and the review show it. */
private data class SyncEntry(val accountId: String, val review: JSONObject, val name: String, val bank: String, val fresh: Int, val quiet: Boolean,
                             val error: String, val bankBalance: String?, val bankDate: String?)

private fun syncEntries(download: JSONObject?, budget: JSONObject): List<SyncEntry> {
    val currency = budget.text("currency")
    val names = budget.rows("accounts").associate { it.text("id") to it.text("name") }
    return download?.rows("reviews").orEmpty().map { review ->
        val rows = review.rows("rows")
        SyncEntry(review.text("accountId"), review, names[review.text("accountId")] ?: review.text("name"), review.text("name"), rows.count { !it.optBoolean("duplicate") },
            nothingNew(review), review.text("error"),
            if (review.isNull("balance") || !review.has("balance")) null
            else money(review.optLong("balance"), currency), review.text("balanceDate").ifBlank { null }?.let(Money::date))
    }
}

@Composable
internal fun BankConnectionsScreen(budget: JSONObject, vm: BudgetViewModel, viewOnly: Boolean = false) {
    val scope = rememberCoroutineScope()
    val summary = vm.state.collectAsStateWithLifecycle().value.summary
    // The connection as last read is kept, so coming back opens on it: a connected bank showed the
    // form for a new connection until the status came back. Each action's answer takes its place.
    // Asked for again each time the page opens, over what it showed last time (which takes no taps meanwhile).
    val page = rememberPage(vm, "bank:status", Unit, remember { Fresh.of(Any()) }) { vm.serve("simplefin_status") as? JSONObject }
    val status = page.value
    var token by remember { mutableStateOf("") }
    var download by remember { mutableStateOf<JSONObject?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var loading by remember { mutableStateOf(false) }
    var linking by remember { mutableStateOf<JSONObject?>(null) }
    var reviewBudget by remember { mutableStateOf<JSONObject?>(null) }
    // A sync reviews one account at a time; skipped and imported ones are left for later.
    var reviewing by remember { mutableStateOf(false) }
    var skipped by remember { mutableStateOf(setOf<String>()) }
    var imported by remember { mutableStateOf(setOf<String>()) }
    var first by remember { mutableStateOf<String?>(null) }
    val requests = rememberPreviewJobs()
    // Purchases still without a category, and their page.
    val uncategorized = rememberFilingCounts(vm, budget, wanted = !viewOnly)
    var filing by remember { mutableStateOf(false) }
    val accounts = remember(budget) { budget.rows("accounts") }
    val linkedAccounts = remember(accounts) { accounts.mapNotNull { account -> account.optJSONObject("simplefin")?.text("id")?.let { it to account } }.toMap() }
    val bankAccounts = remember(status) { status?.rows("accounts").orEmpty() }
    val prepared = rememberPrepared(download, budget, languageKey()) { download to syncEntries(download, budget) }
    // The rows on screen belong to this download, not one still being prepared.
    val ready = prepared != null && prepared.first === download
    val entries = prepared?.second.orEmpty()
    val pending = remember(entries, skipped, imported, first) {
        entries.filter { !it.quiet && it.error.isBlank() && it.accountId !in skipped && it.accountId !in imported }.sortedByDescending { it.accountId == first }
    }
    fun call(method: String, params: JSONObject = JSONObject(), callback: (JSONObject) -> Unit = { page.put(it) }) {
        loading = true; error = null
        requests.track(vm.service(method, params, onError = { error = it; loading = false }) { value -> loading = false; (value as? JSONObject)?.let(callback) })
    }
    val drafts = rememberBankDrafts()
    var confirmDisconnect by remember { mutableStateOf(false) }
    if (confirmDisconnect) AlertDialog(
        onDismissRequest = { confirmDisconnect = false },
        title = { Text(stringResource(R.string.bank_disconnect)) },
        text = { Text(stringResource(R.string.bank_retained)) },
        dismissButton = { TextButton({ confirmDisconnect = false }) { Text(stringResource(R.string.common_cancel)) } },
        confirmButton = { TextButton({
            confirmDisconnect = false
            call("simplefin_disconnect") { drafts.edit().clear().apply(); page.put(it); download = null; reviewing = false }
        }) { Text(stringResource(R.string.bank_disconnect), color = ur.negative) } }
    )
    fun sync(refresh: Boolean, after: (JSONObject) -> Unit = {}) = call("simplefin_sync", JSONObject().put("refresh", refresh)) {
        download = it; reviewBudget = vm.state.value.budget; after(it)
    }
    // Accounts with nothing new are recorded as checked through the download, one import each with
    // no rows; ones already marked are left alone, so a quiet sync adds no empty undo step.
    fun markChecked(ids: List<String>, through: String) {
        if (ids.isEmpty()) { sync(false) { reviewing = true }; return }
        loading = true; error = null
        requests.track(vm.service("simplefin_import", JSONObject().put("account", ids.first()).put("through", through).put("choices", JSONArray()),
            onError = { error = it; loading = false }, onDeclined = { loading = false }) { markChecked(ids.drop(1), through) })
    }
    fun downloadActivity() {
        skipped = emptySet(); imported = emptySet(); first = null; reviewing = false
        fun settle(result: JSONObject) {
            requests.track(scope.launch {
                val through = result.text("through")
                val current = vm.state.value.budget
                val quiet = withContext(Dispatchers.Default) {
                    result.rows("reviews").filter { nothingNew(it) && current?.row("accounts", it.text("accountId"))?.optJSONObject("simplefin")?.text("lastSync") != through }
                        .map { it.text("accountId") }
                }
                if (quiet.isEmpty()) reviewing = true else markChecked(quiet, through)
            })
        }
        sync(true) { result ->
            if (result.rows("reviews").none { it.optInt("holdings") > 0 }) settle(result)
            else {
                // What a brokerage sends of its holdings goes in with the sync, with nothing to review; the
                // download is then checked again against the budget that has them. If that can't be saved
                // now, the bank's rows are still reviewed, and the next sync brings the holdings.
                loading = true
                requests.track(vm.service("simplefin_holdings", onError = { loading = false; settle(result) }) { sync(false) { settle(it) } })
            }
        }
    }
    LaunchedEffect(reviewing, pending, loading, ready) { if (reviewing && ready && !loading && pending.isEmpty()) reviewing = false }
    // Until the connection is known neither way is shown, and a request that's answered in a moment shows no line.
    val known = status != null || error != null || page.error != null
    val slow = heldFor(loading) || page.slow && status != null
    // What acts on the connection as read (its rows, the bank's accounts) is held back while it's read
    // again; the token field and Connect never are.
    PageContent(page) { PageList(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = Gutter, end = Gutter, top = 4.dp, bottom = DockRoom), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        // Under the page's bar: where slow work says so, the same height whether it shows or not.
        item(key = "progress") { PageProgress(slow) }
        item(key = "intro") { Text(stringResource(R.string.bank_sync_intro), pageItem().padding(horizontal = 4.dp), color = ur.muted, style = MaterialTheme.typography.bodyMedium) }
        page.error?.let { item(key = "status-error") { PageError(it, page.retry, pageItem()) } }
        error?.let { item(key = "error") { Box(pageItem()) { FormError(it) } } }
        if (!known) item(key = "loading") { DelayedSpinner(Modifier.fillMaxWidth().height(200.dp)) }
        // A connection that couldn't be read is neither: only why, and Try again.
        else if (status == null) Unit
        else if (status.optBoolean("connected") != true) {
            item(key = "connect") {
                ListCard(pageItem()) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Text(stringResource(R.string.bank_login_note),
                            color = ur.text2, style = MaterialTheme.typography.bodyMedium)
                        FilledField(token, { token = it }, Modifier.fillMaxWidth(), label = { Text(stringResource(R.string.bank_setup_token)) }, visualTransformation = PasswordVisualTransformation(), singleLine = true)
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            PrimaryButton(stringResource(R.string.bank_connect), { val pasted = token; token = ""; call("simplefin_connect", JSONObject().put("token", pasted)) }, Modifier.weight(1f), enabled = token.isNotBlank() && !loading)
                            SecondaryButton(stringResource(R.string.bank_get_token), { call("simplefin_open") }, Modifier.weight(1f), enabled = !loading)
                        }
                    }
                }
            }
        } else {
            item(key = "connected") {
                ListCard(pageItem().heldBack(page)) {
                    ListRow(stringResource(R.string.bank_connected), subtitle = pluralStringResource(R.plurals.bank_requests_used_count, status.optInt("dailyLimit"), "${status.optInt("dailyLimit")}", "${status.optInt("requestsToday")}"), icon = Icons.Outlined.Link,
                        iconTint = ur.positive, iconFill = ur.positiveSoft, chevron = false, divider = true)
                    ListRow(stringResource(R.string.bank_download_activity), subtitle = stringResource(if (linkedAccounts.isEmpty()) R.string.bank_link_first else R.string.bank_download_detail),
                        icon = Icons.Outlined.CloudDownload, onClick = if (!loading && linkedAccounts.isNotEmpty()) ({ downloadActivity() }) else null, chevron = false, divider = true)
                    ListRow(stringResource(R.string.bank_refresh_accounts), icon = Icons.Outlined.Refresh, onClick = { if (!loading) call("simplefin_accounts") }, chevron = false, divider = true)
                    ListRow(stringResource(R.string.bank_disconnect), titleColor = ur.negative, onClick = { if (!loading) confirmDisconnect = true }, chevron = false)
                }
            }
            if (bankAccounts.isNotEmpty()) {
                item(key = "accounts:title") { Box(pageItem()) { SectionTitle(stringResource(R.string.bank_accounts), stringResource(R.string.bank_accounts_detail)) } }
                item(key = "accounts") {
                    val never = stringResource(R.string.bank_never_synced)
                    val notLinked = stringResource(R.string.bank_not_linked)
                    ListCard(pageItem().animateContentSize().heldBack(page)) {
                        bankAccounts.forEachIndexed { index, bank ->
                            val linked = linkedAccounts[bank.text("id")]
                            ListRow(bank.text("name"), subtitle = listOfNotNull(bank.text("org").ifBlank { null }?.let(Money::own),
                                linked?.let { stringResource(R.string.bank_linked_to, it.text("name"), it.optJSONObject("simplefin")?.text("lastSync").orEmpty().ifBlank { null }?.let(Money::date) ?: never) } ?: notLinked).let(Money::joined),
                                value = if (bank.isNull("balance")) null else money(bank.optLong("balance"), bank.text("currency", budget.text("currency"))),
                                icon = Icons.Outlined.AccountBalance, iconTint = if (linked != null) ur.accent else ur.text2, iconFill = if (linked != null) ur.accentSoft else ur.zeroSoft,
                                onClick = { linking = bank }, divider = index < bankAccounts.lastIndex)
                        }
                    }
                }
            }
        }
        val messages = (status?.optJSONArray("messages")?.let { (0 until it.length()).map(it::optString) }.orEmpty() + download?.optJSONArray("messages")?.let { (0 until it.length()).map(it::optString) }.orEmpty()).distinct()
        items(messages, key = { "message:$it" }) { Notice(it, pageItem(), tone = "attention", icon = Icons.Outlined.WarningAmber) }
        if (download != null) {
            item(key = "download:title") { Box(pageItem()) { SectionTitle(stringResource(R.string.bank_downloaded_activity), download?.let { d -> pluralStringResource(R.plurals.bank_downloaded_detail_count, d.optInt("dailyLimit"), "${d.optInt("dailyLimit")}", Money.date(d.text("through")), "${d.optInt("requestsToday")}") }.orEmpty()) } }
            if (entries.isNotEmpty()) item(key = "download") {
                ListCard(pageItem().animateContentSize()) {
                    entries.forEachIndexed { index, entry ->
                        val open = !entry.quiet && entry.error.isBlank() && entry.accountId !in imported
                        ListRow(entry.name, subtitle = listOfNotNull(when {
                            entry.error.isNotBlank() -> entry.error
                            entry.accountId in imported -> stringResource(R.string.bank_reviewed)
                            entry.quiet -> stringResource(R.string.bank_up_to_date)
                            entry.accountId in skipped -> countText(R.plurals.bank_skipped_new, entry.fresh)
                            else -> countText(R.plurals.bank_new_to_review, entry.fresh)
                        }, entry.bankBalance?.let { balance -> entry.bankDate?.let { stringResource(R.string.bank_balance_on, balance, it) } ?: stringResource(R.string.bank_balance, balance) }).let(Money::joined),
                            icon = Icons.AutoMirrored.Outlined.FactCheck, iconTint = if (entry.error.isNotBlank()) ur.negative else if (open) ur.accent else ur.positive,
                            iconFill = if (entry.error.isNotBlank()) ur.negativeSoft else if (open) ur.accentSoft else ur.positiveSoft,
                            onClick = if (open && !loading) ({ skipped = skipped - entry.accountId; first = entry.accountId; reviewing = true }) else null, divider = index < entries.lastIndex)
                    }
                }
            }
            if (pending.isNotEmpty() && !reviewing) item(key = "review") {
                PrimaryButton(countText(R.plurals.bank_review_accounts, pending.size), { first = null; reviewing = true }, pageItem().fillMaxWidth(), enabled = !loading)
            }
        }
        if (uncategorized.total > 0) item(key = "categories") {
            ListCard(pageItem()) {
                ListRow(countText(R.plurals.widget_nudge_needs_category, uncategorized.total), subtitle = stringResource(R.string.filing_open_detail), icon = Icons.Outlined.Category, onClick = { filing = true })
            }
        }
    } }
    if (filing) NeedsCategorySheet(budget, vm) { filing = false }
    linking?.let { bank -> BankLinkDialog(bank, budget, vm) { linking = null; download = null; reviewing = false } }
    val current = pending.firstOrNull()
    if (reviewing && ready && !loading && current != null) key(current.accountId) {
        val ours = summary?.rows("accounts")?.firstOrNull { it.text("id") == current.accountId }?.optLong("balance")
            ?: budget.row("accounts", current.accountId)?.optLong("openingBalance") ?: 0L
        BankConnectionReview(current, download?.text("through").orEmpty(), reviewBudget, budget, vm, pending.size - 1, money(ours, budget.text("currency")),
            close = { reviewing = false }, skip = { skipped = skipped + current.accountId; if (first == current.accountId) first = null }) {
            imported = imported + current.accountId; if (first == current.accountId) first = null
            sync(false)
        }
    }
}

/**
 * Which budget account a SimpleFIN account fills, from which day, and whether its signs are reversed.
 * The account can be a new one, which starts at the balance the bank's own balance and activity give
 * it: seen first, and added together with its link.
 */
@Composable
private fun BankLinkDialog(bank: JSONObject, budget: JSONObject, vm: BudgetViewModel, close: () -> Unit) {
    val openedBudget = remember { budget }
    val bankId = bank.text("id")
    val currency = budget.text("currency")
    val existing = remember(budget, bank) { budget.rows("accounts").firstOrNull { it.optJSONObject("simplefin")?.text("id") == bankId } }
    val link = existing?.optJSONObject("simplefin")
    val chooseAccount = stringResource(R.string.bank_choose_account)
    val accountChoices = remember(budget, chooseAccount) { listOf("" to chooseAccount) + budget.rows("accounts").filterNot { it.optBoolean("archived") }.map { it.text("id") to it.text("name") } }
    // One that isn't linked opens on the account of the same name, when there's just one.
    var account by remember { mutableStateOf(existing?.text("id") ?: bankAccountNamed(budget, bank.text("name"))?.text("id").orEmpty()) }
    val first = remember { link?.text("from")?.ifBlank { null } ?: LocalDate.now().minusDays(30).toString() }
    var from by remember { mutableStateOf(first) }
    var flip by remember { mutableStateOf(link?.optBoolean("flipSigns") ?: false) }
    // A new account is added for it, rather than one the budget has.
    var creating by remember { mutableStateOf(false) }
    var type by remember { mutableStateOf("checking") }
    // The next download goes further back than the last one did.
    var older by remember { mutableStateOf(false) }
    var unlinking by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    // What was seen no longer holds once what it was asked with changes.
    var preview by remember(from, flip, budget) { mutableStateOf<JSONObject?>(null) }
    val requests = rememberPreviewJobs()
    val continued = !creating && !link?.text("lastSync").isNullOrBlank() && account == existing?.text("id")
    fun loadPreview() {
        error = null; busy = true
        val day = from; val reversed = flip
        requests.track(vm.service("simplefin_preview", JSONObject().put("id", bankId).put("from", day).put("flipSigns", reversed), onError = { busy = false; error = it }) {
            busy = false
            if (day == from && reversed == flip && openedBudget === vm.state.value.budget) preview = it as? JSONObject
        })
    }
    FormDialog(stringResource(R.string.bank_link_title, bank.text("name")), close, confirm = stringResource(if (creating) R.string.account_add else R.string.common_save),
        enabled = !busy && (if (creating) preview?.isNull("openingBalance") == false else account.isNotBlank()), onConfirm = {
        runCatching {
            requireCurrentBudget(openedBudget, vm)
            val date = LocalDate.parse(from); require(!date.isAfter(LocalDate.now())) { Words[R.string.bank_date_not_future] }
            require(bank.text("currency").isBlank() || bank.text("currency") == currency) { Words[R.string.bank_currency_differs] }
            val id = if (creating) java.util.UUID.randomUUID().toString() else account
            // The engine's `setBankLink` keeps the link (its last sync too) when it's the same account again, and
            // unlinks any other budget account from this bank account.
            val action = JSONObject().put("type", "setBankLink").put("accountId", id).put("bankId", bankId).put("from", from).put("flipSigns", flip)
                .put("backfill", older && continued).put("name", bank.text("name")).put("org", bank.text("org")).put("requireUnlinked", creating)
            if (creating) vm.createAccounts(listOf(JSONObject().put("id", id).put("name", bank.text("name")).put("accountType", type)
                .put("balance", requireNotNull(preview).getLong("openingBalance"))), action)
            else vm.runCommand("workflow", JSONObject().put("action", action))
            close()
        }.onFailure { error = it.message }
    }) {
        Column(Modifier.animateContentSize(), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            if (existing == null) Segmented(listOf("have" to stringResource(R.string.bank_have_account), "new" to stringResource(R.string.sms_new_account_title)), if (creating) "new" else "have", { creating = it == "new" })
            if (creating) Choice(stringResource(R.string.account_type), type, listOf("checking" to stringResource(R.string.account_type_checking), "savings" to stringResource(R.string.account_type_savings),
                "creditCard" to stringResource(R.string.account_kind_credit)), { type = it })
            else Choice(stringResource(R.string.bank_budget_account), account, accountChoices, { account = it })
            // From a year back through today, as the iPhone offers it: the engine starts no further back (Up to one year), and a later day is refused.
            val window = remember { app.urbudget.nativeapp.DateLimits.bankFirstImport(LocalDate.now()) }
            if (continued) CheckRow(stringResource(R.string.bank_backfill), older, {
                older = it
                from = if (it) maxOf(runCatching { LocalDate.parse(first).minusDays(30).toString() }.getOrDefault(first), window.earliest?.toString().orEmpty()) else first
            })
            if (!continued || older) DateField(from, { from = it }, stringResource(R.string.bank_first_import), earliest = window.earliest?.toString(), latest = window.latest?.toString())
            CheckRow(stringResource(R.string.bank_reverse_signs), flip, { flip = it })
            Text(if (continued && older) stringResource(R.string.bank_backfill_help)
                else (if (continued) stringResource(R.string.bank_synced_through, Money.date(link?.text("lastSync").orEmpty())) else stringResource(R.string.bank_history_note)) + " " + stringResource(R.string.bank_reverse_help),
                style = MaterialTheme.typography.bodySmall, color = ur.muted)
            // Each 45 days of history is a request of its own.
            if (creating) BankOpeningPreview(preview, currency, 1 + (1..8).count { LocalDate.now().minusDays(45L * it).toString() >= from }, busy, ::loadPreview)
        }
        FormError(error)
        // Unlinking the bank account unlinks every budget account linked to it.
        if (existing != null) ListCard { ListRow(stringResource(R.string.bank_unlink), titleColor = ur.negative, onClick = { if (!busy) unlinking = true }, chevron = false) }
    }
    if (unlinking) AlertDialog(onDismissRequest = { unlinking = false },
        title = { Text(stringResource(R.string.bank_unlink_title, bank.text("name"))) },
        text = { Text(stringResource(R.string.bank_unlink_help)) },
        dismissButton = { TextButton({ unlinking = false }) { Text(stringResource(R.string.common_cancel)) } },
        confirmButton = { TextButton({
            unlinking = false
            withCurrentBudget(openedBudget, vm) { vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "unlinkBank").put("bankId", bankId))); close() }
        }) { Text(stringResource(R.string.ibkr_unlink), color = ur.negative) } })
}

/** The one open account named as the bank account is, that no bank account fills yet. */
internal fun bankAccountNamed(budget: JSONObject, name: String): JSONObject? =
    budget.rows("accounts").filter { !it.optBoolean("archived") && it.isNull("simplefin") && it.text("name").equals(name, ignoreCase = true) }.singleOrNull()

/**
 * What a new account will start at, and its latest transaction, which shows whether the bank's signs
 * are the right way round. Asked for, as each look uses [requests].
 */
@Composable
private fun BankOpeningPreview(preview: JSONObject?, currency: String, requests: Int, busy: Boolean, load: () -> Unit) = ListCard {
    val known = preview?.isNull("openingBalance") == false
    Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (preview == null) {
            Text(stringResource(R.string.bank_preview_help), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
            Text(countText(R.plurals.bank_preview_cost, requests), color = ur.muted, style = MaterialTheme.typography.bodySmall)
        } else {
            if (known) {
                val opening = preview.optLong("openingBalance")
                Figure(stringResource(R.string.bank_estimate), money(opening, currency), color = if (opening < 0 && !AmountPrivacy.hidden) ur.negative else ur.text)
            } else Notice(stringResource(R.string.bank_no_balance), icon = Icons.Outlined.WarningAmber)
            if (!preview.isNull("amount")) Row(verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.bank_latest, Money.own(preview.text("example"))), Modifier.weight(1f), color = ur.text2, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                val amount = money(preview.optLong("amount"), currency)
                Text(amount, Modifier.padding(start = 10.dp).spokenAmounts(amount), color = ur.text, style = MaterialTheme.typography.bodyMedium.merge(Tabular), maxLines = 1)
            }
        }
        if (!known) SecondaryButton(stringResource(if (preview == null) R.string.assistant_preview else R.string.page_try_again), load, Modifier.fillMaxWidth(), enabled = !busy)
    }
}

/**
 * One account's downloaded rows (BankSync.tsx): what each does, the bank's balance beside
 * UrBudget's, and Skip this account to come back to it later.
 */
@Composable
private fun BankConnectionReview(entry: SyncEntry, through: String, reviewedBudget: JSONObject?, budget: JSONObject, vm: BudgetViewModel, after: Int, ours: String,
                                 close: () -> Unit, skip: () -> Unit, imported: () -> Unit) {
    val review = entry.review
    val scope = rememberCoroutineScope()
    val importSaid = LocalImportSaid.current
    val requests = rememberPreviewJobs(review)
    // The options name themselves in the interface language; the choices made so far stay.
    // Rows are only ever for this review and these snapshots: decisions are made by a row's place.
    val prepared = rememberPage(vm, "bank:review", review to languageKey(), reviewedBudget, budget) {
        val rows = prepareBankReview(review.rows("rows"), reviewedBudget ?: budget, false, review.optJSONArray("candidateSets"))
        rows to summarizeBankReview(rows)
    }
    val ready = prepared.value?.takeIf { prepared.current }
    val preparing = prepared.error
    val rows = ready?.first
    val filing = rememberFiling(reviewedBudget ?: budget, rows)
    val decisions = remember(review) { mutableStateMapOf<Int, String>() }
    val drafts = rememberBankDrafts()
    val draftKey = review.text("draftKey")
    var restored by remember(review) { mutableStateOf(false) }
    var saved by remember(review) { mutableStateOf(false) }
    LaunchedEffect(filing, draftKey, rows) {
        if (rows == null || draftKey.length != 64) return@LaunchedEffect
        val now = System.currentTimeMillis()
        val data = runCatching { JSONObject(drafts.getString(draftKey, "{}") ?: "{}") }.getOrNull()
        if (data != null && now - data.optLong("at") < 604800000L) {
            for (item in data.rows("choices")) {
                val i = item.optInt("index", -1)
                if (i !in rows.indices) continue
                item.text("action").takeIf { it.isNotEmpty() }?.let { decisions[i] = it }
                item.optJSONObject("pick")?.let { filing.picks[i] = it }
            }
            restored = decisions.isNotEmpty() || filing.picks.isNotEmpty()
        }
        snapshotFlow { decisions.toMap() to filing.picks.toMap() }.collect { (actions, picks) ->
            if (!saved) {
                val edit = drafts.edit()
                drafts.all.entries.filter { it.key != draftKey }.sortedByDescending {
                    runCatching { JSONObject(it.value as String).optLong("at") }.getOrDefault(0L)
                }.drop(7).forEach { edit.remove(it.key) }
                val choices = JSONArray()
                for (i in actions.keys + picks.keys) choices.put(JSONObject().put("index", i).put("action", actions[i]).put("pick", picks[i]))
                if (choices.length() == 0) edit.remove(draftKey)
                else edit.putString(draftKey, JSONObject().put("at", System.currentTimeMillis()).put("choices", choices).toString())
                edit.apply()
            }
        }
    }
    val counts by rememberBankReviewCounts(rows, decisions)
    val (importing, undecided) = counts
    var error by remember { mutableStateOf<String?>(null) }
    var loading by remember { mutableStateOf(false) }
    // Matches are usually found in a moment: only a slow check, or a slow import, shows the bar.
    val slow = heldFor(loading || rows == null)
    LazyFormDialog(stringResource(R.string.bank_review_title), close, confirm = if (loading) stringResource(R.string.bank_importing) else if (importing > 0) stringResource(R.string.bank_import_count, "$importing") else stringResource(R.string.bank_mark_checked),
        enabled = rows != null && !loading && undecided == 0 && review.text("error").isBlank(), onConfirm = {
        if (reviewedBudget !== vm.state.value.budget) error = Words[R.string.bank_budget_changed_close]
        else {
            loading = true
            val mode = filing.mode; val categoryPicks = filing.picks.toMap()
            val selected = decisions.toMap(); val sourceRows = rows.orEmpty()
            scope.launch {
                try {
                    val choices = withContext(Dispatchers.Default) { bankReviewChoices(sourceRows, selected, false, mode, categoryPicks) }
                    require(reviewedBudget === vm.state.value.budget) { Words[R.string.bank_budget_changed_download] }
                    requests.track(vm.service("simplefin_import", JSONObject().put("account", review.text("accountId")).put("through", through).put("choices", choices), onError = { loading = false; error = it }, onDeclined = { loading = false }) {
                        // The budget has them now: said, with the ones still without a category offered to the assistant.
                        importSaid(reviewedBudget, vm.state.value.budget, true)
                        saved = true
                        drafts.edit().remove(draftKey).apply()
                        imported()
                    })
                } catch (cancel: CancellationException) { throw cancel } catch (failure: Exception) { loading = false; error = failure.message }
            }
        }
    }) {
        if (restored) item(key = "sync:restored") { Notice(stringResource(R.string.bank_resumed), tone = "info", icon = Icons.Outlined.Restore) }
        item(key = "sync:title") {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(stringResource(R.string.bank_source_into, entry.bank.ifBlank { "SimpleFIN" }, entry.name), style = MaterialTheme.typography.titleSmall, color = ur.text)
                    Text(listOfNotNull(ready?.second?.let(::reviewCounts), if (after > 0) countText(R.plurals.bank_more_after, after) else null).joinToString(" · ").ifEmpty { stringResource(R.string.bank_checking_matches) },
                        style = MaterialTheme.typography.bodySmall, color = ur.muted)
                }
                TextButton(skip, enabled = !loading) { Text(stringResource(R.string.bank_skip_account), color = ur.accent, fontWeight = FontWeight.SemiBold) }
            }
        }
        item(key = "sync:balances") {
            ListCard {
                Row(Modifier.padding(16.dp)) {
                    Figure(entry.bankDate?.let { stringResource(R.string.bank_at_bank_on, it) } ?: stringResource(R.string.bank_at_bank), entry.bankBalance ?: stringResource(R.string.bank_not_sent), Modifier.weight(1f))
                    Figure(stringResource(R.string.bank_ours_before), ours, Modifier.weight(1f))
                }
            }
        }
        item(key = "sync:progress") { PageProgress(slow) }
        preparing?.let { item(key = "sync:preparing") { PageError(it, prepared.retry) } }
        error?.let { item(key = "sync:error") { FormError(it) } }
        ready?.second?.let { bankReviewNotes(it, undecided) }
        rows?.let { suggestedTransfers(it, decisions, !loading) }
        if (rows?.isEmpty() == true) item(key = "sync:none") { Text(stringResource(R.string.bank_no_new, Money.date(through)), color = ur.text2) }
        bankReviewRows(rows.orEmpty(), decisions, !loading, filing) { index, value -> decisions[index] = value }
    }
    FilingPicker(filing, reviewedBudget ?: budget, vm)
}

@Composable
private fun rememberBankDrafts(): android.content.SharedPreferences {
    val context = LocalContext.current
    return remember(context) { context.getSharedPreferences("simplefin.review.1", 0) }
}
