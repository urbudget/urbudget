package app.urbudget.nativeapp.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.CreditCard
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import androidx.compose.ui.res.stringResource
import org.json.JSONObject
import java.time.LocalDate
import java.util.UUID

internal class CardQuote(private val read: JSONObject, requested: String?) {
    private val ids = read.optJSONArray("sources")
    val sources = (0 until (ids?.length() ?: 0)).map { ids!!.optString(it) }
    val source = requested ?: read.text("defaultSource")
    val owed = read.optLong("owed")
    val aside = read.optLong("aside")
    fun revision(card: String, from: String): String? = read.text("revision").takeIf {
        it.isNotBlank() && read.text("cardId") == card && read.optBoolean("cardEligible")
            && source == from && from in sources
    }
}

/**
 * Paying a credit card, as the desktop's payment form does: what's set aside in its payment
 * category, the whole balance, or another amount, from the cash account that paid it last.
 */
@Composable
internal fun CardPaymentSheet(cardId: String, budget: JSONObject, summary: JSONObject?, vm: BudgetViewModel, addAccount: (() -> Unit)? = null, close: () -> Unit) {
    val openedBudget = remember { budget }
    val toast = LocalToast.current
    val currency = budget.text("currency")
    val card = remember(budget, cardId) { budget.row("accounts", cardId) }
    val balances = remember(summary) { summary?.rows("accounts")?.associate { it.text("id") to it.optLong("balance") }.orEmpty() }
    val category = remember(budget, cardId) { budget.rows("categories").firstOrNull { it.text("paymentAccountId") == cardId } }
    val paymentId = remember(cardId) { UUID.randomUUID().toString() }
    var selected by remember(cardId) { mutableStateOf<String?>(null) }
    val requested = selected
    val page = rememberPage(vm, "cardPaymentPreview", cardId to requested, budget, LocalDate.now().toString()) {
        val params = JSONObject().put("cardId", cardId).put("fromId", requested)
        val current = CardQuote(vm.await("cardPaymentPreview", params).getOrThrow(), requested)
        current
    }
    val quote = page.value.takeIf { page.current && page.error == null }
    val from = selected ?: quote?.source.orEmpty()
    val sources = quote?.sources.orEmpty().mapNotNull { budget.row("accounts", it) }
    val owed = quote?.owed ?: 0L
    val aside = quote?.aside ?: 0L
    val revision = quote?.revision(cardId, from)
    var picked by remember { mutableStateOf<String?>(null) }
    val choice = picked ?: if (aside > 0) "aside" else if (owed > 0) "balance" else "other"
    val pad = rememberPad(null, cardId)
    var keypad by remember { mutableStateOf(false) }
    var date by remember { mutableStateOf(LocalDate.now().toString()) }
    var memo by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var dating by remember { mutableStateOf(false) }
    var picking by remember { mutableStateOf(false) }
    val amount = when (choice) { "aside" -> aside; "balance" -> owed; else -> pad.cents ?: 0 }
    LaunchedEffect(quote) {
        if (quote != null && picked == null && quote.owed == 0L && quote.aside == 0L) keypad = true
    }
    retainEditorDraft(vm, "cardPayment", openedBudget, JSONObject().put("cardId", cardId).put("paymentId", paymentId).put("from", from).put("choice", choice).put("expression", pad.text).put("date", date).put("memo", memo))
    val edited = changed(picked, selected, pad.text, date, memo)
    if (card == null) { close(); return }
    val pay = {
        runCatching {
            requireCurrentBudget(openedBudget, vm)
            // One that can no longer pay it is never swapped for another: the person chooses again.
            require(sources.any { it.text("id") == from }) { Words[R.string.loan_payment_account_required] }
            require(amount > 0) { Words[R.string.loan_payment_amount_required] }
            // A transfer with no category line, checked and recorded in the engine (accounts.rs card_payment):
            // not income, it uses up what's set aside. Dated ahead, it waits as a scheduled payment.
            val payment = JSONObject().put("id", paymentId).put("cardId", cardId).put("fromId", from).put("amount", amount)
                .put("date", date).put("memo", memo).put("status", "uncleared").put("through", LocalDate.now().toString())
            payment.put("revision", requireNotNull(revision)).put("choice", choice)
            vm.runCommand("cardPayment", payment)
            toast(Words[R.string.card_paid_toast, money(amount, currency), card.text("name")], true)
        }.onSuccess { close() }.onFailure { error = it.message }
    }
    val leave = rememberLeave(edited, close)
    UrSheet(leave) {
        SheetHeader(stringResource(R.string.loan_pay_title, card.text("name")), leave, null, null, cancelFirst = true)
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = Gutter).padding(bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            ListCard {
                @Composable
                fun Option(id: String, title: String, detail: String, figure: Long?) {
                    Row(Modifier.fillMaxWidth().clickable(role = Role.RadioButton) { picked = id; keypad = id == "other" }.padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        RadioButton(choice == id, { picked = id; keypad = id == "other" }, colors = RadioButtonDefaults.colors(selectedColor = ur.accent))
                        Column(Modifier.weight(1f).padding(start = 4.dp)) {
                            Text(title, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = ur.text)
                            Text(detail, Modifier.spokenAmounts(detail), style = MaterialTheme.typography.bodySmall, color = ur.muted)
                        }
                        figure?.let { money(it, currency).let { shown -> Text(shown, Modifier.spokenAmounts(shown), style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, color = ur.text) } }
                    }
                }
                if (category != null) { Option("aside", stringResource(R.string.card_set_aside_option), stringResource(R.string.card_set_aside_detail, category.text("name")), aside); Hairline(start = 52.dp) }
                Option("balance", stringResource(R.string.card_whole_balance), stringResource(R.string.card_whole_balance_detail), owed)
                Hairline(start = 52.dp)
                Option("other", stringResource(R.string.card_another_amount), if (choice == "other") (if (pad.isSum) Money.ltr(pad.display()) else money(pad.cents ?: 0, currency)) else stringResource(R.string.card_type_on_keypad), null)
            }
            PageProgress(page)
            page.error?.let { PageError(it, page.retry) }
            if (quote != null && sources.isNotEmpty() && revision == null) {
                PageError(stringResource(R.string.loan_payment_account_required), page.retry)
            }
            if (quote != null && sources.isEmpty()) Notice(stringResource(R.string.card_payment_no_source), tone = "attention", icon = Icons.Outlined.CreditCard,
                action = if (addAccount != null) stringResource(R.string.account_add) else null, onAction = addAccount?.let { add -> { close(); add() } })
            ListCard {
                ListRow(stringResource(R.string.reimburse_from), subtitle = sources.firstOrNull { it.text("id") == from }?.text("name") ?: stringResource(R.string.account_choose),
                    onClick = { if (sources.isNotEmpty()) { picking = true; keypad = false } }, divider = true)
                ListRow(stringResource(R.string.common_date), subtitle = Money.date(date), onClick = { dating = true; keypad = false })
            }
            Field(memo, { memo = it }, stringResource(R.string.memo_optional))
            Text(stringResource(R.string.card_payment_help),
                color = ur.muted, style = MaterialTheme.typography.bodySmall)
            FormError(error)
            if (!keypad) PrimaryButton(stringResource(R.string.loan_pay_amount, money(amount, currency)), { pay() }, Modifier.fillMaxWidth(), enabled = amount > 0 && revision != null, icon = Icons.Outlined.CreditCard)
        }
        if (keypad) AmountKeypad(pad, { keypad = false })
    }
    if (dating) DatePickerSheet(date, { date = it; dating = false }) { dating = false }
    if (picking) UrSheet({ picking = false }) {
        SheetHeader(stringResource(R.string.card_pay_from), { picking = false }, null, null)
        Column(Modifier.padding(horizontal = Gutter).padding(bottom = 24.dp)) {
            ListCard {
                sources.forEachIndexed { index, account ->
                    val id = account.text("id")
                    ListRow(account.text("name"), value = money(balances[id] ?: 0, currency), icon = accountIcon(account), iconTint = ur.positive, iconFill = ur.positiveSoft,
                        onClick = { selected = id; picking = false }, chevron = false, divider = index < sources.lastIndex)
                }
            }
        }
    }
}
