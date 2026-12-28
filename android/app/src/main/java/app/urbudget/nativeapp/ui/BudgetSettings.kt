package app.urbudget.nativeapp.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.ui.res.stringResource
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.SetupFormat
import app.urbudget.nativeapp.Words
import org.json.JSONObject
import java.util.Currency
import java.util.Locale

/** The desktop's number formats (newBudget.ts numberPresets): decimal and thousands separators together. */
private val numberPresets = listOf("." to ",", "," to ".", "," to " ", "." to "'", "." to "")
private fun numberExample(currency: String, decimal: String, group: String) =
    Money.unsigned(if (Money.usesWholeUnits(currency)) 123_400L else 123_456L, currency, decimal, group)
/**
 * The date formats, each shown by an example date. A named month is English in every language, as
 * the budget writes it (Money.date) on this phone, the iPhone and the desktop.
 */
internal fun dateFormatChoices() = listOf("iso" to "2026-10-15", "dmy" to "15/10/2026", "mdy" to "10/15/2026", "dmmmy" to "15 Oct 2026")

private fun symbolOf(code: String) = runCatching { Currency.getInstance(code).getSymbol(Locale.ENGLISH) }.getOrDefault(code)

/** Every ISO currency the phone knows, "SAR · Saudi Riyal" (named in the interface's language), with `current` kept even if it isn't one of them. */
internal fun currencyChoices(current: String): List<Pair<String, String>> {
    val known = Currency.getAvailableCurrencies().sortedBy { it.currencyCode }.map { it.currencyCode to "${it.currencyCode} · ${it.getDisplayName(Money.interfaceLocale)}" }
    return if (current.isBlank() || known.any { it.first == current }) known else listOf(current to current) + known
}

/**
 * The open budget's name, currency, number and date formats, as the desktop's Settings › Budget
 * edits them. The currency only relabels amounts.
 */
@Composable
internal fun BudgetSettingsDialog(budget: JSONObject, vm: BudgetViewModel, close: () -> Unit) {
    val state by vm.state.collectAsStateWithLifecycle()
    val opened = remember { budget }
    val identity = remember { vm.state.value.budgetIdentity }
    val toast = LocalToast.current
    var name by remember { mutableStateOf(budget.text("name")) }
    var format by remember { mutableStateOf(SetupFormat.of(budget)) }
    retainEditorDraft(vm, "budgetSettings", opened, JSONObject().put("name", name).put("currency", format.currency).put("decimal", format.decimal).put("group", format.group)
        .put("symbol", format.symbol).put("dateFormat", format.date))
    FormDialog(stringResource(R.string.budget_settings), rememberLeave(changed(name, format), close), enabled = !state.busy && name.isNotBlank(), onConfirm = {
        if (identity != state.budgetIdentity) vm.notifyError(Words[R.string.budget_settings_changed])
        else withCurrentBudget(opened, vm) {
            // The engine's `setBudgetSettings` checks each and merges the number format, keeping what this app doesn't show.
            vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "setBudgetSettings").put("name", name).put("currency", format.currency)
                .put("numberFormat", format.number()).put("dateFormat", format.date)))
            toast(Words[R.string.budget_settings_saved], true)
            close()
        }
    }) {
        Field(name, { name = it.take(200) }, stringResource(R.string.budget_name))
        FormatFields(format, { format = it }, stringResource(R.string.budget_currency_help))
    }
}

/** The currency, number and date formats a budget is written in, each as an example: a budget's settings, and a new one's on the first screen. */
@Composable
internal fun FormatFields(format: SetupFormat, onChange: (SetupFormat) -> Unit, currencyHelp: String? = null) {
    val opened = remember { format.currency }
    val currency = format.currency
    fun example(place: String): String {
        val number = numberExample(currency, format.decimal, format.group)
        val mark = symbolOf(currency)
        return when (place) { "before" -> if (mark.length == 1) "$mark$number" else "$mark $number"; "after" -> "$number $mark"; else -> number }
    }
    Choice(stringResource(R.string.budget_currency), currency, remember(languageKey()) { currencyChoices(opened) }, { onChange(format.withCurrency(it)) })
    currencyHelp?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = ur.muted) }
    Choice(stringResource(R.string.budget_number_format), numberPresets.indexOf(format.decimal to format.group).coerceAtLeast(0).toString(),
        numberPresets.mapIndexed { i, (d, g) -> i.toString() to Money.ltr(numberExample(currency, d, g)) }, { i ->
            numberPresets.getOrNull(i.toInt())?.let { (d, g) -> onChange(format.copy(decimal = d, group = g)) }
        })
    Choice(stringResource(R.string.budget_symbol_placement), format.symbol, listOf("before" to stringResource(R.string.budget_symbol_before, Money.ltr(example("before"))),
        "after" to stringResource(R.string.budget_symbol_after, Money.ltr(example("after"))), "none" to stringResource(R.string.budget_symbol_none, Money.ltr(example("none")))),
        { onChange(format.copy(symbol = it)) })
    Choice(stringResource(R.string.budget_date_format), format.date, remember(languageKey()) { dateFormatChoices().map { (id, example) -> id to Money.ltr(example) } },
        { onChange(format.copy(date = it)) })
}

/** Names for the flag colours, such as Reimburse or Tax. */
@Composable
internal fun FlagNamesDialog(budget: JSONObject, vm: BudgetViewModel, close: () -> Unit) {
    val state by vm.state.collectAsStateWithLifecycle()
    val opened = remember { budget }
    val identity = remember { vm.state.value.budgetIdentity }
    var names by remember { mutableStateOf(flagColors.associateWith { budget.optJSONObject("flagNames")?.text(it).orEmpty() }) }
    retainEditorDraft(vm, "flagNames", opened, JSONObject(names))
    FormDialog(stringResource(R.string.settings_flag_names), rememberLeave(changed(names), close), enabled = !state.busy, onConfirm = {
        if (identity != state.budgetIdentity) vm.notifyError(Words[R.string.editor_budget_switched])
        else withCurrentBudget(opened, vm) {
            // Each colour's name as typed: the engine trims it, an empty one takes the name away, and colours this app doesn't know stay.
            vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "setBudgetSettings").put("flagNames", JSONObject(names))))
            close()
        }
    }) {
        Text(stringResource(R.string.flag_names_help), style = MaterialTheme.typography.bodySmall, color = ur.muted)
        flagColors.forEach { color ->
            val label = when (color) {
                "red" -> R.string.flag_field_red; "orange" -> R.string.flag_field_orange; "yellow" -> R.string.flag_field_yellow
                "green" -> R.string.flag_field_green; "blue" -> R.string.flag_field_blue; else -> R.string.flag_field_purple
            }
            Field(names[color].orEmpty(), { names = names + (color to it.take(40)) }, stringResource(label))
        }
    }
}

/** How the open budget writes amounts and dates, for a settings row. */
internal fun formatSummary(budget: JSONObject): String {
    val saved = budget.optJSONObject("numberFormat")
    val number = numberExample(budget.text("currency"), saved?.text("decimal", ".") ?: ".", saved?.text("group", ",") ?: ",")
    val date = dateFormatChoices().firstOrNull { it.first == budget.text("dateFormat", "iso") }?.second ?: "2026-10-15"
    return Money.joined(listOf(budget.text("currency"), number, date))
}
