package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.EditReview
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.PendingReview
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.ReviewAnswer
import app.urbudget.nativeapp.Words
import org.json.JSONObject

/**
 * Brief 01 (Requests 35, 36, 50): the review of a change that needs the person's approval
 * (EditReview.kt), as a sheet over everything, laid out as the sync conflict viewer is
 * (CloudScreen.kt SyncConflictDialog): the format update with its reasons (or the move to the new
 * sync first, for a budget the old sync keeps), and changed reconciled entries, each side of a
 * transfer, with their accounts' balance and cleared balance before and after. Closing it is Later.
 */
@Composable
internal fun EditReviewDialog(pending: PendingReview, answer: (ReviewAnswer) -> Unit) {
    val review = pending.review
    val approvals = remember(review) { review.optJSONArray("approvals")?.let { a -> (0 until a.length()).map { a.optString(it) } }.orEmpty() }
    val upgrade = "upgrade" in approvals
    val reconciled = "reconciled" in approvals
    val name = pending.budgetName
    val title = when {
        upgrade && pending.oldSync -> stringResource(R.string.review_title_move)
        upgrade -> stringResource(R.string.review_title_upgrade, name)
        else -> stringResource(R.string.review_title_reconciled)
    }
    UrSheet({ answer(ReviewAnswer.LATER) }) {
        SheetHeader(title, null, null, null)
        Column(Modifier.fillMaxWidth().weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = 18.dp).padding(bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp)) {
            if (upgrade) {
                val reasons = review.optJSONObject("upgrade")?.optJSONArray("reasons")
                val features = (0 until (reasons?.length() ?: 0)).joinToString(", ") { EditReview.reason(reasons!!.optString(it)) }
                Text(stringResource(R.string.review_upgrade_features, features))
                if (pending.oldSync) {
                    Text(stringResource(R.string.review_old_sync, name))
                    Text(stringResource(R.string.review_old_sync_until, name), color = ur.muted)
                } else {
                    Text(stringResource(R.string.review_upgrade_after, name))
                    Notice(stringResource(R.string.review_upgrade_advice))
                    Text(stringResource(R.string.review_upgrade_later), color = ur.muted)
                }
            }
            if (reconciled) ReconciledChanges(review.optJSONObject("reconciled") ?: JSONObject(), pending.currency)
            // Sections this build doesn't know (another brief's), shown plainly.
            val sections = review.optJSONObject("sections")
            sections?.keys()?.asSequence()?.sorted()?.forEach { key ->
                EditReview.genericLine(key, sections.opt(key))?.let { Text(it, color = ur.muted) }
            }
            val primary = when {
                upgrade && pending.oldSync -> stringResource(R.string.review_move) to ReviewAnswer.MOVE
                upgrade -> stringResource(R.string.review_upgrade) to ReviewAnswer.APPROVE
                else -> stringResource(R.string.review_save) to ReviewAnswer.APPROVE
            }
            PrimaryButton(primary.first, { answer(primary.second) }, Modifier.fillMaxWidth())
            SecondaryButton(if (upgrade) stringResource(R.string.review_later) else stringResource(R.string.common_cancel), { answer(ReviewAnswer.LATER) }, Modifier.fillMaxWidth())
        }
    }
}

@Composable
private fun ReconciledChanges(impact: JSONObject, currency: String) {
    val accounts = remember(impact) { impact.optJSONArray("accounts")?.let { a -> (0 until a.length()).map { a.getJSONObject(it) } }.orEmpty() }
    val changes = remember(impact) { impact.optJSONArray("changes")?.let { a -> (0 until a.length()).map { a.getJSONObject(it) } }.orEmpty() }
    val names = remember(accounts) { accounts.associate { it.optString("accountId") to it.optString("name") } }
    val counts = remember(changes) { changes.groupingBy { it.optString("transactionId") }.eachCount() }
    // Hidden amounts (AmountPrivacy): the entries' and balances' figures show, exactly, with this review's eye.
    val reveal = rememberAmountReveal()
    val amount: (Long) -> String = if (reveal.revealed) { cents -> Money.exact(cents, currency) } else { cents -> Money.format(cents, currency) }
    Text(stringResource(R.string.review_reconciled_intro))
    if (AmountPrivacy.hidden) Row(verticalAlignment = Alignment.CenterVertically) {
        Text(stringResource(R.string.privacy_compare_hidden), Modifier.weight(1f), color = ur.muted)
        AmountRevealButton(reveal)
    }
    for (change in changes) Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        val posting = change.optJSONObject("after") ?: change.optJSONObject("before") ?: JSONObject()
        val side = change.optString("side")
        // A transfer's two sides are named; an ordinary entry's one isn't.
        val sideName = if ((counts[change.optString("transactionId")] ?: 0) > 1 || side == "destination")
            stringResource(if (side == "source") R.string.review_side_outgoing else R.string.review_side_incoming) else ""
        Text(change.optString("payee").ifBlank { stringResource(R.string.review_no_payee) }, fontWeight = FontWeight.Bold)
        val place = listOf(names[posting.optString("accountId")].orEmpty(), sideName).filter { it.isNotBlank() }.joinToString(" · ")
        if (place.isNotBlank()) Text(place, style = MaterialTheme.typography.bodySmall, color = ur.muted)
        val before = stringResource(R.string.review_before, describe(change.optJSONObject("before"), amount))
        val after = stringResource(R.string.review_after, change.optJSONObject("after")?.let { describe(it, amount) } ?: stringResource(R.string.review_deleted))
        Text(before, Modifier.spokenAmounts(before), style = MaterialTheme.typography.bodyMedium.merge(Tabular))
        Text(after, Modifier.spokenAmounts(after), style = MaterialTheme.typography.bodyMedium.merge(Tabular))
    }
    for (account in accounts) Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(account.optString("name"), fontWeight = FontWeight.Bold)
        val balance = stringResource(R.string.review_balance, amount(account.optLong("balanceBefore")), amount(account.optLong("balanceAfter")))
        val cleared = stringResource(R.string.review_cleared, amount(account.optLong("clearedBefore")), amount(account.optLong("clearedAfter")))
        Text(balance, Modifier.spokenAmounts(balance), style = MaterialTheme.typography.bodyMedium.merge(Tabular))
        Text(cleared, Modifier.spokenAmounts(cleared), style = MaterialTheme.typography.bodyMedium.merge(Tabular))
    }
}

/** One side of a changed entry: its date, amount (written with [amount]) and status. */
private fun describe(posting: JSONObject?, amount: (Long) -> String): String {
    if (posting == null) return Words[R.string.review_none]
    val status = when (posting.optString("status")) {
        "reconciled" -> Words[R.string.status_reconciled]
        "cleared" -> Words[R.string.status_cleared]
        else -> Words[R.string.status_uncleared]
    }
    return listOf(Money.date(posting.optString("date")), amount(posting.optLong("amount")), status).joinToString(" · ")
}
