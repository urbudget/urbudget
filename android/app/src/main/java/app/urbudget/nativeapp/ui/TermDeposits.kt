package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.R
import org.json.JSONObject
import java.time.LocalDate
import kotlinx.coroutines.launch

/** Both the register and the reports overview use the engine's dated projection. */
@Composable
internal fun TermDepositEntry(budget: JSONObject, vm: BudgetViewModel, modifier: Modifier = Modifier,
                              account: String = "", month: String = "") {
    val today = LocalDate.now().toString()
    var open by remember(account) { mutableStateOf(false) }
    val alerts = rememberPage(vm, "termDepositAlerts", listOf(account, today), budget) {
        vm.await("termDepositAlerts", JSONObject().put("accountId", account).put("today", today)).getOrThrow()
    }
    val due = alerts.value?.optInt("due") ?: 0
    val next = alerts.value?.rows("reminders")?.firstOrNull()?.text("date")
    val title = stringResource(R.string.account_type_term_deposit)
    SecondaryButton(if (due == 0) next?.let { "$title · $it" } ?: title else "$title · " + stringResource(R.string.term_deposits_due, due.toString()), { open = true }, modifier)
    if (open) TermDepositSheet(budget, vm, account, month, today, title) { open = false }
}

@Composable
private fun TermDepositSheet(budget: JSONObject, vm: BudgetViewModel, account: String, month: String,
                             today: String, title: String, close: () -> Unit) {
    var bank by remember { mutableStateOf(account) }
    var from by remember { mutableStateOf(month.ifEmpty { today.take(4) + "-01" }) }
    var to by remember { mutableStateOf(month.ifEmpty { today.take(7) }) }
    val scope = rememberCoroutineScope()
    var form by remember { mutableStateOf<JSONObject?>(null) }
    var action by remember { mutableStateOf<JSONObject?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val page = rememberPage(vm, "termDepositPage", listOf(bank, from, to, today), budget) {
        val p = JSONObject().put("accountId", bank).put("from", from).put("to", to).put("today", today)
        vm.await("termDepositPage", p).getOrThrow()
    }
    fun edit(params: JSONObject) {
        if (action != null || page.held) return
        action = params
        error = null
        scope.launch {
            vm.await("termDepositForm", JSONObject(params.toString()).put("today", today)).fold(
                { form = it }, { error = it.message; action = null })
        }
    }
    val editor = form
    if (editor != null) {
        TermForm(editor, vm) { form = null; action = null }
        return
    }
    FormDialog(title, close) {
        if (account.isEmpty()) {
            Choice(title, bank, listOf("" to stringResource(R.string.term_deposits_all)) +
                budget.rows("accounts").filter { it.text("accountType") == "termDeposit" }
                    .map { it.text("id") to it.text("name") }, { bank = it })
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Box(Modifier.weight(1f)) { DateField("$from-01", { from = it.take(7) }, stringResource(R.string.term_deposits_from)) }
                Box(Modifier.weight(1f)) { DateField("$to-01", { to = it.take(7) }, stringResource(R.string.term_deposits_to)) }
            }
        }
        error?.let { FormError(it) }
        page.error?.let { PageError(it, page.retry) }
        PageProgress(page)
        if (page.loading && page.value == null) Placeholder(160.dp)
        BusyProgress(action != null)
        page.value?.rows("sections")?.forEach { section ->
            Text(section.text("title"), fontWeight = FontWeight.Bold, color = ur.accent)
            section.rows("rows").forEach { line ->
                Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(line.text("title"), Modifier.weight(1f), color = ur.text)
                        val value = money(line.optLong("amount"), budget.text("currency"))
                        Text(value, Modifier.spokenAmounts(value), style = Tabular, fontWeight = FontWeight.SemiBold, color = ur.text)
                    }
                    if (line.text("detail").isNotEmpty()) Text(if (amountsMasked()) "•••" else line.text("detail"), color = ur.muted, style = MaterialTheme.typography.bodySmall)
                    if (account.isNotEmpty()) line.rows("actions").chunked(2).forEach { actions ->
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            actions.forEach { item ->
                                SecondaryButton(item.text("label"), { edit(item.getJSONObject("params")) }, Modifier.weight(1f), action == null)
                            }
                        }
                    }
                }
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun TermForm(form: JSONObject, vm: BudgetViewModel, close: () -> Unit) {
    val fields = remember(form) { form.rows("fields") }
    val inputs = remember(form) { mutableStateMapOf<String, String>().apply {
        fields.forEach { put(it.text("name"), it.text("value")) }
    } }
    var saving by remember { mutableStateOf(false) }
    FormDialog(form.text("title"), { if (!saving) close() }, enabled = !saving, messages = true, onConfirm = {
        if (!saving) {
            val args = JSONObject(form.getJSONObject("params").toString())
            inputs.forEach { (name, value) -> args.put(name, value) }
            saving = true
            vm.runCommand("termDeposit", args, onFailure = { saving = false }, onSuccess = close)
        }
    }) {
        fields.forEach { field ->
            val key = field.text("name")
            val masked = amountsMasked()
            val label = if (masked && key.startsWith("profit_")) field.text("label").substringBefore(" · ") else field.text("label")
            val value = inputs[key].orEmpty()
            when (field.text("kind")) {
                "choice" -> {
                    val options = field.rows("options")
                    Choice(label, value, options.map {
                        val hide = masked && key.endsWith("transactionId", ignoreCase = true) && it.text("id").isNotEmpty()
                        it.text("id") to if (hide) it.text("name").substringBeforeLast(" · ") else it.text("name")
                    }) { id ->
                        inputs[key] = id
                        options.firstOrNull { it.text("id") == id }?.optJSONObject("defaults")?.let { defaults ->
                            defaults.keys().forEach { inputs[it] = defaults.text(it) }
                        }
                    }
                }
                "date" -> DateField(value, { inputs[key] = it }, label)
                "money" -> PrivateAmountField(value, { inputs[key] = it }, label)
                else -> Field(value, { inputs[key] = it }, label)
            }
        }
    }
}

@Composable
internal fun DepositReportSection(budget: JSONObject, vm: BudgetViewModel, focus: String, from: String, to: String, today: String, accounts: List<String>) {
    val page = rememberPage(vm, "termDepositPage", listOf(focus, from, to, today, accounts), budget) {
        val params = JSONObject().put("from", from).put("to", to).put("today", today)
            .put("accountIds", org.json.JSONArray(accounts)).put("focus", focus)
        vm.await("termDepositPage", params).getOrThrow()
    }
    Column(Modifier.fillMaxWidth().padding(vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        PageProgress(page)
        page.error?.let { PageError(it, page.retry) }
        page.value?.let { data ->
            data.rows("sections").forEach { section ->
                Text(section.text("title"), fontWeight = FontWeight.Bold, color = ur.accent)
                section.rows("rows").forEach { line ->
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(line.text("title"), Modifier.weight(1f), color = ur.text)
                        val value = money(line.optLong("amount"), budget.text("currency"))
                        Text(value, Modifier.spokenAmounts(value), style = Tabular, color = ur.text)
                    }
                }
            }
            if (data.text("note").isNotEmpty()) Text(data.text("note"), color = ur.muted, style = MaterialTheme.typography.bodySmall)
        }
    }
}
