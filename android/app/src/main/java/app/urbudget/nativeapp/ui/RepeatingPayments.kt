package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Repeat
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import org.json.JSONArray
import org.json.JSONObject

/** A payment the register shows again and again with no schedule yet, as the engine finds them (`repeatingPayments`), ready to draw. */
internal data class RepeatingPayment(
    /** What it's told apart by, and hidden under after "Not now". */
    val key: String, val payee: String, val detail: String, val amount: String,
    /** "was $9.99", when its price changed lately. */
    val was: String?,
    /** What the schedule's form opens with ([scheduleStart]). */
    val start: JSONObject)

/** How many show before "Show all": the engine puts the ones that cost most first. */
internal const val FEW_REPEATING = 3

/** The payments in [read], as rows, without those in [dismissed]; one that can't be told apart is left out. */
internal fun repeatingPayments(read: JSONObject, dismissed: Set<String>, currency: String): List<RepeatingPayment> {
    val often = frequencies().toMap()
    return read.rows("found").filter { it.text("key").isNotEmpty() && it.text("key") !in dismissed }.map { row ->
        RepeatingPayment(row.text("key"), row.text("payee"),
            Money.joined(listOfNotNull(often[row.text("frequency")], Words[R.string.repeating_next, Money.date(row.text("nextDate"))])),
            money(-row.optLong("amount"), currency),
            if (row.isNull("previousAmount")) null else Words[R.string.repeating_was, money(-row.optLong("previousAmount"), currency)], scheduleStart(row))
    }
}

/** A new schedule for a found payment: everything the register says of it filled in, to check and save. It has no id, as nothing is saved yet. */
internal fun scheduleStart(row: JSONObject): JSONObject {
    val amount = -row.optLong("amount")
    val line = JSONObject().put("categoryId", row.opt("categoryId") ?: JSONObject.NULL).put("amount", amount)
    if (row.text("subcategoryId").isNotEmpty()) line.put("subcategoryId", row.text("subcategoryId"))
    return JSONObject().put("frequency", row.text("frequency")).put("nextDate", row.text("nextDate"))
        .put("anchorDate", row.text("anchorDate"))
        .put("transaction", JSONObject().put("payee", row.text("payee")).put("accountId", row.text("accountId")).put("amount", amount)
            .put("status", "uncleared").put("splits", JSONArray().put(line)))
}

/**
 * "Found in your transactions" under the schedules: each payment with Schedule, which opens the schedule's
 * own form filled in, and Not now, which hides it. A few, and the rest behind Show all. None: no section.
 */
internal fun LazyListScope.repeatingPayments(found: List<RepeatingPayment>, all: Boolean, showAll: () -> Unit, held: PageState<*>,
                                             schedule: (RepeatingPayment) -> Unit, notNow: (RepeatingPayment) -> Unit) {
    if (found.isEmpty()) return
    val shown = if (all) found else found.take(FEW_REPEATING)
    val more = shown.size < found.size
    item(key = "repeating:title") { Box(pageItem()) { SectionTitle(stringResource(R.string.repeating_found), stringResource(R.string.repeating_found_help)) } }
    itemsIndexed(shown, key = { _, payment -> "repeating:${payment.key}" }, contentType = { _, _ -> "repeating" }) { index, payment ->
        val last = index == shown.lastIndex && !more
        Column(pageItem().cardSegment(index, shown.size + if (more) 1 else 0, cardFill()).heldBack(held)) {
            RepeatingRow(payment, { schedule(payment) }, { notNow(payment) })
            if (!last) Hairline(start = 68.dp)
        }
    }
    if (more) item(key = "repeating:all") {
        ListRow(stringResource(R.string.show_all_count, Money.count(found.size.toLong())), pageItem().cardSegment(shown.size, shown.size + 1, cardFill()).testTag("repeating-all"),
            titleColor = ur.accent, onClick = showAll, chevron = false)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun RepeatingRow(payment: RepeatingPayment, schedule: () -> Unit, notNow: () -> Unit) {
    ListRow(payment.payee, subtitle = payment.detail, icon = Icons.Outlined.Repeat, iconTint = ur.muted, iconFill = ur.zeroSoft, stackable = true, trailing = {
        Column(horizontalAlignment = Alignment.End) {
            Text(payment.amount, Modifier.spokenAmounts(payment.amount), style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, color = ur.text)
            // The price moved: what it was, under what it is.
            payment.was?.let { Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall.merge(Tabular), color = ur.muted) }
        }
    })
    // Under the words, past the icon.
    FlowRow(Modifier.padding(start = 68.dp, end = 16.dp, bottom = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        SmallAction(stringResource(R.string.transaction_schedule_action), schedule, primary = true)
        SmallAction(stringResource(R.string.sms_not_now), notNow)
    }
}
