package app.urbudget.nativeapp.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.ui.platform.LocalContext
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.R
import org.json.JSONArray
import org.json.JSONObject
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.time.LocalDate
import kotlinx.coroutines.launch

internal fun JSONObject.isSavingsAccount() = text("kind") == "cash" && optBoolean("onBudget", true) &&
    text("accountType").ifEmpty { optJSONObject("source")?.text("type").orEmpty() } == "savings"

internal fun savingsFilter(account: String, bank: String, from: String, to: String, today: String) =
    JSONObject().put("from", from).put("to", to).put("today", today).apply {
        if (account.isNotEmpty()) put("accountId", account)
        else if (bank.isNotEmpty()) put("accountIds", JSONArray().put(bank))
    }

/** Both the register and the reports overview use the engine's dated projection. */
@Composable
internal fun TermDepositEntry(budget: JSONObject, vm: BudgetViewModel, modifier: Modifier = Modifier,
                              account: String = "", month: String = "", savings: Boolean = false) {
    val today = LocalDate.now().toString()
    var open by remember(account, savings) { mutableStateOf(false) }
    if (savings) {
        val title = stringResource(if (account.isEmpty()) R.string.savings_deposits else R.string.account_type_savings)
        SecondaryButton(title, { open = true }, modifier)
        if (open) TermDepositSheet(budget, vm, account, month, today, title, true) { open = false }
        return
    }
    val alerts = rememberPage(vm, "termDepositAlerts", listOf(account, today), budget) {
        vm.await("termDepositAlerts", JSONObject().put("accountId", account).put("today", today)).getOrThrow()
    }
    val due = alerts.value?.optInt("due") ?: 0
    val next = alerts.value?.rows("reminders")?.firstOrNull()?.text("date")
    val title = stringResource(R.string.account_type_term_deposit)
    SecondaryButton(if (due == 0) next?.let { "$title · $it" } ?: title else "$title · " + stringResource(R.string.term_deposits_due, due.toString()), { open = true }, modifier)
    if (open) TermDepositSheet(budget, vm, account, month, today, title, false) { open = false }
}

@Composable
private fun TermDepositSheet(budget: JSONObject, vm: BudgetViewModel, account: String, month: String,
                             today: String, title: String, savings: Boolean, close: () -> Unit) {
    val command = if (savings) "savings" else "termDeposit"
    var bank by remember { mutableStateOf(account) }
    var from by remember { mutableStateOf(month.ifEmpty { today.take(4) + "-01" }) }
    var to by remember { mutableStateOf(month.ifEmpty { today.take(7) }) }
    val scope = rememberCoroutineScope()
    var form by remember { mutableStateOf<JSONObject?>(null) }
    var action by remember { mutableStateOf<JSONObject?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val page = rememberPage(vm, command + "Page", listOf(account, bank, from, to, today), budget) {
        val p = savingsFilter(account, bank, from, to, today)
        vm.await(command + "Page", p).getOrThrow()
    }
    fun edit(params: JSONObject) {
        if (action != null || page.held) return
        action = params
        error = null
        scope.launch {
            vm.await(command + "Form", JSONObject(params.toString()).put("today", today)).fold(
                { form = it }, { error = it.message; action = null })
        }
    }
    val editor = form
    if (editor != null) {
        TermForm(editor, vm, command, budget.text("currency")) { form = null; action = null }
        return
    }
    FormDialog(title, close) {
        if (account.isEmpty()) {
            Choice(title, bank, listOf("" to stringResource(R.string.term_deposits_all)) +
                budget.rows("accounts").filter { it.text("accountType") == "termDeposit" || (savings && it.isSavingsAccount()) }
                    .map { it.text("id") to it.text("name") }, { bank = it })
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Box(Modifier.weight(1f)) { DateField("$from-01", { from = it.take(7) }, stringResource(R.string.term_deposits_from)) }
                Box(Modifier.weight(1f)) { DateField("$to-01", { to = it.take(7) }, stringResource(R.string.term_deposits_to)) }
            }
            if (savings) SavingsExport(vm, bank, from, to, today, page.current) { error = it }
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
                        if (!line.optBoolean("hideAmount")) Text(value, Modifier.spokenAmounts(value), style = Tabular, fontWeight = FontWeight.SemiBold, color = ur.text)
                    }
                    if (line.text("detail").isNotEmpty()) Text(if (amountsMasked()) "•••" else line.text("detail"), color = ur.muted, style = MaterialTheme.typography.bodySmall)
                    if (line.has("barPercent") && !amountsMasked()) {
                        Box(Modifier.fillMaxWidth().height(5.dp).background(ur.accentSoft, CircleShape)) {
                            Box(Modifier.fillMaxWidth(line.optInt("barPercent") / 100f).height(5.dp).background(ur.accent, CircleShape))
                        }
                    }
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
private fun TermForm(form: JSONObject, vm: BudgetViewModel, command: String, currency: String, close: () -> Unit) {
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
            vm.runCommand(command, args, onFailure = { saving = false }, onSuccess = close)
        }
    }) {
        form.text("message").takeIf { it.isNotEmpty() }?.let { Text(it, color = ur.muted) }
        form.rows("review").forEach { line ->
            Text(line.text("label"), color = ur.muted)
            val amounts = money(line.optLong("before"), currency) + " → " + money(line.optLong("after"), currency)
            Text(amounts, Modifier.spokenAmounts(amounts), style = Tabular, color = ur.text)
        }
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
                "date" -> DateField(value, {
                    if (key == "date" && inputs["through"] == value) inputs["through"] = it
                    inputs[key] = it
                }, label)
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

@Composable
private fun SavingsExport(vm: BudgetViewModel, bank: String, from: String, to: String, today: String,
                          current: Boolean, fail: (String?) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var csv by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    val realValues = rememberRealValues()
    realValues.Host()
    val exporter = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/csv")) { uri ->
        val content = csv
        if (uri != null) scope.launch {
            runCatching {
                withContext(Dispatchers.IO) {
                    replacing { mode -> context.contentResolver.openOutputStream(uri, mode) }?.bufferedWriter()?.use { it.write(content) }
                        ?: error(context.getString(R.string.export_destination_failed))
                }
            }.onFailure { fail(it.message) }
        }
    }
    SecondaryButton(stringResource(R.string.reports_export_csv), {
        busy = true
        scope.launch {
            vm.await("savingsCsv", savingsFilter("", bank, from, to, today)).fold(
                { json ->
                    csv = json.text("items")
                    realValues.ask(RealValues.Export) { exporter.launch("urbudget-savings-$from-$to.csv") }
                }, { fail(it.message) })
            busy = false
        }
    }, enabled = current && !busy)
}

@Composable
internal fun LiquidityEntry(budget: JSONObject, vm: BudgetViewModel, modifier: Modifier = Modifier) {
    val today = LocalDate.now().toString()
    val currency = budget.text("currency")
    val page = rememberPage(vm, "liquidityPage", listOf(today), budget) {
        vm.await("liquidityPage", JSONObject().put("today", today)).getOrThrow()
    }
    val badge = page.value?.optJSONObject("badge")
    val title = stringResource(R.string.deposit_liquidity)
    var open by remember { mutableStateOf(false) }
    Column(modifier) {
        SecondaryButton(title, { open = true }, Modifier.fillMaxWidth())
        if (badge != null) {
            val summary = badge.text("label") + " " + money(badge.optLong("amount"), currency) +
                " · " + badge.text("lockedLabel") + " " + money(badge.optLong("locked"), currency)
            Text(summary, Modifier.spokenAmounts(summary).padding(top = 4.dp),
                color = if (badge.optBoolean("warning")) MaterialTheme.colorScheme.error else ur.muted,
                style = MaterialTheme.typography.bodySmall)
        }
    }
    if (open) FormDialog(title, { open = false }) {
        page.error?.let { PageError(it, page.retry) }
        PageProgress(page)
        page.value?.rows("sections")?.forEach { section ->
            Text(section.text("title"), color = ur.accent, fontWeight = FontWeight.Bold)
            section.rows("rows").forEach { line ->
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(line.text("title"), Modifier.weight(1f), color = ur.text)
                    if (!line.optBoolean("hideAmount")) {
                        val amount = money(line.optLong("amount"), currency)
                        Text(amount, Modifier.spokenAmounts(amount), style = Tabular, color = ur.text)
                    }
                }
                Text(if (amountsMasked()) "•••" else line.text("detail"), style = MaterialTheme.typography.bodySmall, color = ur.muted)
                HorizontalDivider()
            }
        }
    }
}
