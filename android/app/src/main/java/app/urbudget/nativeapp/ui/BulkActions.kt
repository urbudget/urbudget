package app.urbudget.nativeapp.ui

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Chat
import androidx.compose.material.icons.automirrored.outlined.Notes
import androidx.compose.material.icons.outlined.AccountBalance
import androidx.compose.material.icons.outlined.CheckCircle
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material.icons.outlined.DeleteOutline
import androidx.compose.material.icons.outlined.RadioButtonUnchecked
import androidx.compose.material.icons.outlined.Storefront
import androidx.compose.material.icons.outlined.ThumbUp
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.R
import org.json.JSONObject

/** What the selection's More can still be about to do: the step of its sheet after the list of actions. */
internal enum class BulkStep { PAYEE, MEMO, STATUS }

/** Whether [step] can be applied with [value]: every payee can't be blanked at once, while an empty memo clears them. */
internal fun bulkReady(step: BulkStep?, value: String): Boolean = step == BulkStep.MEMO || step == BulkStep.PAYEE && value.isNotBlank()

/**
 * Everything that can be done to the selected transactions, by name; a payee, a memo or a status goes
 * on to its own step of the same sheet. [run] makes a change (an operation and its value) and ends the
 * selection; [delete] asks first, as the bar's own Delete does. [approve]: whether any is waiting for it.
 */
@Composable
internal fun BulkActionsSheet(ids: Set<String>, budget: JSONObject, vm: BudgetViewModel, approve: Boolean, close: () -> Unit,
                              run: (operation: String, value: String) -> Unit, reimburse: (String) -> Unit, delete: () -> Unit, done: () -> Unit) {
    // One expense selected that money can come back for: it can be reimbursed from here.
    val reimbursable = ids.singleOrNull()?.let { id -> rememberReimbursements(vm, budget, id)?.let { r -> id.takeIf { r.transaction(id)?.let(r::of) != null } } }
    // Brief 06: one planned loan payment selected: its lines can be reviewed (LoanReshapeSheet).
    val loans = LocalLoanActions.current
    val loanPaid = remember(budget, ids) { ids.singleOrNull()?.let { id -> budget.row("transactions", id)?.let { LoanQuote.plannedLoanPaid(budget, it) }?.let { id to it } } }
        ?.takeIf { loans?.reshape != null }
    // The selection can go to the assistant instead, to ask about: its panel opens on it, with nothing sent.
    val ask = LocalAssistantAsk.current
    var step by remember { mutableStateOf<BulkStep?>(null) }
    var value by remember(step) { mutableStateOf("") }
    val leave = rememberLeave(value.isNotEmpty(), close)
    UrSheet(leave) {
        val typing = step == BulkStep.PAYEE || step == BulkStep.MEMO
        SheetHeader(when (step) {
            null -> countText(R.plurals.bulk_edit_title, ids.size)
            BulkStep.PAYEE -> stringResource(R.string.bulk_change_payee)
            BulkStep.MEMO -> stringResource(R.string.bulk_change_memo)
            BulkStep.STATUS -> stringResource(R.string.bulk_cleared_status)
        }, leave, if (typing) stringResource(R.string.common_apply) else null, if (typing) ({ run(if (step == BulkStep.PAYEE) "payee" else "memo", value.trim()) }) else null,
            enabled = bulkReady(step, value), onBack = if (step == null) null else ({ leave.to { step = null } }))
        Column(Modifier.fillMaxWidth().weight(1f, fill = false).animateContentSize().verticalScroll(rememberScrollState()).padding(horizontal = Gutter).padding(top = 4.dp, bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)) {
            when (step) {
                null -> {
                    ListCard {
                        ListRow(stringResource(R.string.bulk_change_payee), Modifier.testTag("bulk-payee"), icon = Icons.Outlined.Storefront, onClick = { step = BulkStep.PAYEE }, divider = true)
                        ListRow(stringResource(R.string.bulk_change_memo), Modifier.testTag("bulk-memo"), icon = Icons.AutoMirrored.Outlined.Notes, onClick = { step = BulkStep.MEMO }, divider = true)
                        ListRow(stringResource(R.string.bulk_cleared_status), Modifier.testTag("bulk-status"), icon = Icons.Outlined.CheckCircle, onClick = { step = BulkStep.STATUS }, divider = true)
                        ListRow(stringResource(R.string.bulk_duplicate), Modifier.testTag("bulk-duplicate"), subtitle = stringResource(R.string.bulk_duplicate_help), icon = Icons.Outlined.ContentCopy,
                            onClick = { run("duplicate", "") }, chevron = false, divider = approve)
                        if (approve) ListRow(stringResource(R.string.common_approve), Modifier.testTag("bulk-approve"), icon = Icons.Outlined.ThumbUp, onClick = { run("approve", "") }, chevron = false)
                    }
                    if (ask != null || reimbursable != null || loanPaid != null) ListCard {
                        reimbursable?.let { id ->
                            ListRow(stringResource(R.string.reimburse_action), Modifier.testTag("bulk-reimburse"), icon = ReimburseIcon, divider = ask != null || loanPaid != null,
                                onClick = { reimburse(id) })
                        }
                        loanPaid?.let { (id, loan) ->
                            ListRow(stringResource(R.string.payoff_review_lines_action), Modifier.testTag("bulk-loan-lines"), icon = Icons.Outlined.AccountBalance, divider = ask != null,
                                onClick = { loans?.reshape?.invoke(id, loan); done() })
                        }
                        ask?.let { ListRow(stringResource(R.string.assistant_ask_assistant), Modifier.testTag("bulk-ask-assistant"), icon = Icons.AutoMirrored.Outlined.Chat,
                            onClick = { it.transactions(ids.toList()); done() }) }
                    }
                    ListCard {
                        ListRow(stringResource(R.string.common_delete), Modifier.testTag("bulk-delete"), icon = Icons.Outlined.DeleteOutline, iconTint = ur.negative, iconFill = ur.negativeSoft,
                            titleColor = ur.negative, onClick = delete, chevron = false)
                    }
                }
                BulkStep.STATUS -> ListCard {
                    ListRow(stringResource(R.string.status_cleared), icon = Icons.Outlined.CheckCircle, onClick = { run("status", "cleared") }, chevron = false, divider = true)
                    ListRow(stringResource(R.string.status_uncleared), icon = Icons.Outlined.RadioButtonUnchecked, onClick = { run("status", "uncleared") }, chevron = false)
                }
                else -> {
                    Field(value, { value = it }, stringResource(if (step == BulkStep.PAYEE) R.string.payee_label else R.string.memo_label), modifier = Modifier.testTag("bulk-value"))
                    val applies = countText(R.plurals.bulk_applies, ids.size)
                    HelpText(if (step == BulkStep.MEMO) "$applies ${stringResource(R.string.bulk_memo_empty)}" else applies, Modifier.padding(horizontal = 4.dp))
                }
            }
        }
    }
}
