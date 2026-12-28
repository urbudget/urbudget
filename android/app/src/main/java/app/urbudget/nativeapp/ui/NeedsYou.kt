package app.urbudget.nativeapp.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.R

/** Something on Budget that needs the person: a row of the Needs you card. */
internal sealed interface Need {
    /** What the card, and the page's list, know the row by. */
    val key: String

    data class Overspent(val count: Int, val amount: Long) : Need { override val key get() = "overspent" }
    /** The engine's Needs-a-category set through [day]. */
    data class Categorize(val count: Int, val amount: Long, val day: String) : Need { override val key get() = "categorize" }
    data class ShortMonth(val month: String, val amount: Long) : Need { override val key get() = "short:$month" }
    /** Cash runs short before a certificate matures, in the engine's [words] for it (Liquidity.kt). */
    data class ShortCash(val words: String) : Need { override val key get() = "cash" }
}

/** The later months said to be short at once: past these, the rest show as these are put right. */
private const val ShortMonths = 3

/**
 * What needs the person in [model]'s month, in the card's order: overspent categories (in the whole
 * budget's [view] only, as they're what its Overspent one shows), spending with no category, later
 * months that are short, and [cash] that runs short before a certificate matures. A bank import's placeholder category isn't counted as overspent: what it holds
 * is waiting for a category, which the second row says, so no money is in two rows.
 */
internal fun budgetNeeds(model: BudgetModel, showHidden: Boolean, view: String, cash: String? = null): List<Need> = buildList {
    if (view == "all") {
        val over = model.groups.filter { showHidden || !it.hidden }.flatMap { it.rows }.filter { it.inView("overspent") && !it.placeholder }
        if (over.isNotEmpty()) add(Need.Overspent(over.size, over.sumOf { -it.available }))
    }
    model.needsCategory?.takeIf { it.total > 0 }?.let { add(Need.Categorize(it.total, it.amount, it.day)) }
    model.shortfalls.take(ShortMonths).forEach { (month, amount) -> add(Need.ShortMonth(month, amount)) }
    if (cash != null) add(Need.ShortCash(cash))
}

/**
 * What's set aside for later months, for the line under Unassigned, or null when there's nothing to say.
 * With a later month short it isn't all there, and that month's row says so instead.
 */
internal fun setAsideForLater(model: BudgetModel): Long? = model.futureAssigned.takeIf { it > 0 && model.shortfalls.isEmpty() }

/**
 * The guide's tips that would only repeat what the page already says: a row of [needs], or the line for
 * later months ([later]). They wait, unseen, until it's gone.
 */
internal fun tipsSaidBy(needs: List<Need>, later: Boolean): Set<String> = buildSet {
    if (needs.any { it is Need.Overspent }) { add("overspent"); add("cardOverspent"); add("overspendCarried") }
    if (needs.any { it is Need.Categorize }) add("toCategorize")
    if (later || needs.any { it is Need.ShortMonth }) add("ahead")
}

/**
 * What needs the person, as one quiet card under Unassigned: a row each, opening where it's put right.
 * [fix] asks the assistant to cover what's overspent.
 */
@Composable
internal fun NeedsYouCard(needs: List<Need>, currency: String, modifier: Modifier = Modifier, fix: (() -> Unit)?, open: (Need) -> Unit) {
    val name = stringResource(R.string.widget_needs_you)
    ListCard(modifier.semantics { contentDescription = name; isTraversalGroup = true }.testTag("needs-you")) {
        needs.forEachIndexed { index, need ->
            if (index > 0) Hairline(start = 58.dp)
            when (need) {
                is Need.Overspent -> NeedRow(Icons.Outlined.ErrorOutline, ur.negative, ur.negativeSoft, countText(R.plurals.search_attention_overspent, need.count),
                    stringResource(R.string.needs_to_cover, money(need.amount, currency)), Modifier.testTag("need:${need.key}"), fix) { open(need) }
                is Need.Categorize -> NeedRow(Icons.Outlined.Sell, ur.warning, ur.warningSoft, countText(R.plurals.widget_nudge_needs_category, need.count),
                    pluralStringResource(R.plurals.needs_counts_as_overspending, need.count, money(need.amount, currency)), Modifier.testTag("need:${need.key}")) { open(need) }
                is Need.ShortMonth -> NeedRow(Icons.Outlined.CalendarMonth, ur.negative, ur.negativeSoft, stringResource(R.string.needs_month_short, monthLabel(need.month), money(need.amount, currency)),
                    stringResource(R.string.future_move_back), Modifier.testTag("need:${need.key}")) { open(need) }
                is Need.ShortCash -> NeedRow(Icons.Outlined.WarningAmber, ur.warning, ur.warningSoft, need.words, null, Modifier.testTag("need:${need.key}")) { open(need) }
            }
        }
    }
}

/** A row of the card: its mark, what it is over what it comes to, and the way there. [fix] stands before the chevron. */
@Composable
private fun NeedRow(icon: ImageVector, tint: Color, fill: Color, title: String, detail: String?, modifier: Modifier = Modifier, fix: (() -> Unit)? = null, open: () -> Unit) {
    Row(modifier.fillMaxWidth().clickable(role = Role.Button, onClick = open).heightIn(min = 56.dp).padding(start = 14.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(32.dp).clip(CircleShape).background(fill), contentAlignment = Alignment.Center) {
            Icon(icon, null, Modifier.size(18.dp), tint = tint)
        }
        Column(Modifier.weight(1f).padding(start = 12.dp)) {
            Text(title, Modifier.spokenAmounts(title), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold, color = ur.text)
            detail?.let { Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = ur.muted) }
        }
        if (fix != null) IconButton(fix, Modifier.size(40.dp).testTag("overspent-cover")) {
            Icon(Icons.Outlined.AutoAwesome, stringResource(R.string.bank_fix_with_assistant), Modifier.size(20.dp), tint = ur.accent)
        }
        Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.padding(start = 4.dp).size(20.dp), tint = ur.muted)
    }
}
