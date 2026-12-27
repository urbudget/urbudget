package app.urbudget.nativeapp.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Undo
import androidx.compose.material.icons.outlined.CheckCircle
import androidx.compose.material.icons.outlined.SwapHoriz
import androidx.compose.material.icons.outlined.TrackChanges
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import org.json.JSONObject

/**
 * What a Quick assign option would do, as its row and the Targets card's buttons say it (desktop
 * QuickAssign.tsx `quickEffect`): still being worked out, not worked out (its preview says why and
 * can try again), nothing to change, or a net change to what's assigned.
 */
internal sealed interface QuickEffect {
    object Pending : QuickEffect
    object Failed : QuickEffect
    object None : QuickEffect
    /** Assigns [net] to categories when positive; gives that much back to Unassigned when negative. */
    data class Moves(val net: Long) : QuickEffect
}

/**
 * [mode]'s effect in the engine's `autoAssignOptions` ([options], null until it's read): null for an
 * option that can't run. One that changes categories changes something even when the changes net
 * to nothing (+50 here, −50 there): it's offered by its count, not its net (H-16).
 */
internal fun quickEffect(options: JSONObject?, mode: String, failed: Boolean): QuickEffect {
    if (options == null) return if (failed) QuickEffect.Failed else QuickEffect.Pending
    val effect = options.optJSONObject(mode) ?: return QuickEffect.Failed
    return if (effect.optInt("count") == 0) QuickEffect.None else QuickEffect.Moves(effect.optLong("net"))
}

/** How far Unassigned goes, as its sheet says it in a line under the figure (UnassignedSheet.swift `UnassignedStanding`). */
internal sealed interface UnassignedStanding {
    object Over : UnassignedStanding
    object AllAssigned : UnassignedStanding
    object Ready : UnassignedStanding
    /** It gives [covers] of what's still [needed]. */
    data class Part(val covers: Long, val needed: Long) : UnassignedStanding
    /** Every target gets what it needs, and [left] stays. */
    data class Enough(val left: Long) : UnassignedStanding

    companion object {
        /** [needed]: what [targets] targets still need, overspending included; [covers]: what Fund targets would assign, null until it's worked out. */
        fun of(unassigned: Long, needed: Long, targets: Int, covers: Long?): UnassignedStanding = when {
            unassigned < 0 -> Over
            unassigned == 0L -> AllAssigned
            targets == 0 || needed <= 0 || covers == null || covers <= 0 -> Ready
            covers < needed -> Part(covers, needed)
            else -> Enough(unassigned - covers)
        }
    }
}

/**
 * Unassigned's sheet opens as a category's does: the figure, one line for how far it goes, and what to
 * do with it as buttons. Fund targets ([fund], the Underfunded option's effect) leads while there's
 * something to fund and money for it.
 */
@Composable
internal fun UnassignedHeader(unassigned: Long, funding: MonthFunding, fund: QuickEffect, currency: String, fundTargets: (Int) -> Unit, assignTo: () -> Unit) {
    val covers = fundCovers(fund)
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        val shown = money(unassigned, currency)
        Text(shown, Modifier.spokenAmounts(shown), fontSize = 36.sp, fontWeight = FontWeight.ExtraBold, style = Tabular,
            color = when { unassigned > 0 -> ur.positive; unassigned < 0 -> ur.negative; else -> ur.text })
        Crossfade(when (val standing = UnassignedStanding.of(unassigned, funding.needed, funding.targets, covers)) {
            UnassignedStanding.Over -> stringResource(R.string.unassigned_over_assigned)
            UnassignedStanding.AllAssigned -> stringResource(R.string.unassigned_all_assigned)
            UnassignedStanding.Ready -> stringResource(R.string.unassigned_available_to_assign)
            is UnassignedStanding.Part -> stringResource(R.string.unassigned_covers_part, money(standing.covers, currency), money(standing.needed, currency))
            is UnassignedStanding.Enough -> stringResource(R.string.unassigned_covers_all, money(standing.left, currency))
        }, label = "standing") { Text(it, Modifier.fillMaxWidth().spokenAmounts(it), style = MaterialTheme.typography.bodyMedium, color = ur.muted, textAlign = TextAlign.Center) }
        EvenOrStacked(Modifier.fillMaxWidth().padding(top = 14.dp).testTag("unassigned-actions")) {
            if (funding.needed > 0 && unassigned > 0 && covers != 0L) {
                // A preview that couldn't be worked out here still opens: it says why there and can try again.
                // With no targets, what's needed is what's overspent.
                val title = if (funding.targets > 0) R.string.quick_group_fund else R.string.cover_overspending
                PrimaryButton(stringResource(title), { fundTargets(title) }, enabled = fund !is QuickEffect.Pending, icon = Icons.Outlined.TrackChanges, sides = 12.dp)
                SecondaryButton(stringResource(R.string.unassigned_assign), assignTo, icon = Icons.Outlined.SwapHoriz, sides = 12.dp)
            } else PrimaryButton(stringResource(if (unassigned < 0) R.string.unassigned_take_back else R.string.unassigned_assign), assignTo, icon = Icons.Outlined.SwapHoriz)
        }
    }
}

/** What Fund targets would assign: all that's needed, or what Unassigned can give of it; null until it's known. */
internal fun fundCovers(fund: QuickEffect): Long? = when (fund) {
    QuickEffect.None -> 0L
    is QuickEffect.Moves -> fund.net.coerceAtLeast(0)
    else -> null
}

/**
 * What the month's targets still need and how far along they are (Request 68, as desktop's This month
 * leads with it), then what's overspent and what's held beyond the targets, each opening the budget on
 * its categories; what's held beyond them can be given back ([reduce], that option's effect).
 */
@Composable
internal fun MonthTargetsCard(funding: MonthFunding, currency: String, fund: QuickEffect, reduce: QuickEffect, returnExtra: () -> Unit, showView: (String) -> Unit) {
    ListCard {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (funding.needed > 0) Column {
                val needed = money(funding.needed, currency)
                Text(needed, Modifier.spokenAmounts(needed), fontSize = 24.sp, fontWeight = FontWeight.ExtraBold, style = Tabular, color = ur.text)
                Text(stringResource(R.string.funding_still_needed), style = MaterialTheme.typography.bodyMedium, color = ur.text2)
            } else if (funding.targets > 0) Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Outlined.CheckCircle, null, Modifier.size(20.dp), tint = ur.positive)
                Spacer(Modifier.width(8.dp))
                Text(stringResource(R.string.unassigned_funding_complete), style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold, color = ur.positive)
            } else Text(stringResource(R.string.funding_no_targets), style = MaterialTheme.typography.bodyMedium, color = ur.muted)
            if (funding.targets > 0) FundingBar(funding.percent)
            if (funding.needed > 0 && fundCovers(fund) == 0L) Text(stringResource(R.string.funding_nothing_left), style = MaterialTheme.typography.bodySmall, color = ur.muted)
        }
        if (funding.overspent > 0) {
            Hairline(start = 16.dp)
            ListRow(stringResource(R.string.view_overspent), subtitle = countText(R.plurals.filter_categories, funding.overspentCount),
                value = money(funding.overspent, currency), valueColor = ur.negative, onClick = { showView("overspent") })
        }
        if (funding.extraCount > 0) {
            Hairline(start = 16.dp)
            ListRow(stringResource(R.string.view_overfunded), subtitle = countText(R.plurals.filter_categories, funding.extraCount), value = money(funding.extra, currency),
                onClick = { showView("overfunded") })
            // As Fund targets: once it's worked out what it would return, or to say why it couldn't.
            SecondaryButton(stringResource(R.string.funding_return), returnExtra, Modifier.padding(start = 16.dp, end = 16.dp, bottom = 14.dp),
                enabled = reduce is QuickEffect.Moves || reduce is QuickEffect.Failed, icon = Icons.AutoMirrored.Outlined.Undo)
        }
    }
}

/** The month's income beside its targets, as Plan ahead sets a month out, and its [note]. */
@Composable
internal fun MonthIncomeCard(funding: MonthFunding, note: String, currency: String, edit: () -> Unit) {
    ListCard {
        PlanFigureRow(buildList {
            add(PlanAmountFigure(stringResource(R.string.schedules_coming_in), funding.expectedIncome?.let { money(it, currency) } ?: "–", change = edit))
            add(PlanAmountFigure(stringResource(R.string.funding_targets), money(funding.monthTargets, currency)))
            funding.leftAfterTargets?.let { add(PlanAmountFigure(stringResource(R.string.left_over), money(it, currency), if (it < 0) ur.warning else ur.positive)) }
        })
        if (funding.expectedIncome == null) Text(stringResource(R.string.expected_income_compare), Modifier.padding(start = 16.dp, end = 16.dp, bottom = 12.dp), style = MaterialTheme.typography.bodySmall, color = ur.muted)
        Hairline(start = 16.dp)
        ListRow(stringResource(R.string.month_note), subtitle = note.ifBlank { null }, value = if (note.isBlank()) stringResource(R.string.common_add) else null, valueColor = ur.accent, onClick = edit)
    }
}

/** How much of the month's targets is funded, drawn as a category row's target bar: short of them, then funded. */
@Composable
private fun FundingBar(percent: Int) {
    val label = stringResource(R.string.funding_bar)
    val state = stringResource(R.string.funding_percent, Money.count(percent.toLong()))
    TargetBar(percent, if (percent >= 100) "positive" else "underfunded", Modifier.fillMaxWidth()
        .semantics { contentDescription = label; stateDescription = state; progressBarRangeInfo = ProgressBarRangeInfo(percent / 100f, 0f..1f) })
}

/**
 * A heading that folds what's under it away, as the sheet's other headings are set, with what to see
 * without opening it ([aside]) and a chevron at the end; [content] eases open and shut under it.
 */
@Composable
internal fun SheetFold(title: String, open: Boolean, toggle: () -> Unit, aside: String? = null, asideColor: Color = ur.text, content: @Composable ColumnScope.() -> Unit) {
    Column {
        Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).disclosure(open, toggle, foldWords(title)).heightIn(min = 48.dp).padding(top = 6.dp),
            verticalAlignment = Alignment.CenterVertically) {
            // The title beside its figure while its words fit whole; at large text the figure goes under it.
            BesideOrUnder(Modifier.weight(1f), gap = 8.dp, start = { Text(title, style = MaterialTheme.typography.titleLarge, color = ur.text) }) {
                aside?.let { Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, color = asideColor, maxLines = 1) }
            }
            Chevron(open, Modifier.padding(start = 8.dp).size(24.dp), tint = ur.muted)
        }
        AnimatedVisibility(open, enter = expandVertically(tween(200, easing = FastOutSlowInEasing)) + fadeIn(tween(200)),
            exit = shrinkVertically(tween(200, easing = FastOutSlowInEasing)) + fadeOut(tween(160))) {
            Column(Modifier.padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(10.dp), content = content)
        }
    }
}

/**
 * A Quick assign option (Request 68): its name and what it does, with what it would add to the
 * categories (or give back) at the end, so the list reads without opening each one. One with nothing
 * to change is dimmed and can't be opened; the others open their preview, which shows every change.
 */
@Composable
internal fun QuickOptionRow(mode: QuickMode, effect: QuickEffect, currency: String, divider: Boolean, open: () -> Unit) {
    val idle = effect is QuickEffect.None
    ListRow(stringResource(mode.label), subtitle = stringResource(mode.hint), titleColor = if (idle) ur.muted else ur.text, divider = divider, stackable = true,
        value = when (effect) {
            QuickEffect.Pending -> "…"
            QuickEffect.Failed -> "—"
            QuickEffect.None -> stringResource(R.string.quick_no_change)
            is QuickEffect.Moves -> Money.signed(effect.net, currency)
        },
        // Assigning more is the notable direction; giving money back to Unassigned stays quiet.
        valueColor = if (effect is QuickEffect.Moves) (if (effect.net > 0) ur.positive else ur.text2) else ur.muted,
        onClick = if (idle) null else open)
}
