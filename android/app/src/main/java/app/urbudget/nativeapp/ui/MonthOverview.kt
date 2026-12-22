package app.urbudget.nativeapp.ui

import androidx.compose.animation.AnimatedVisibility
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
import androidx.compose.material.icons.outlined.CheckCircle
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import kotlin.math.abs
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

/** [text] with [part] in it set in bold (an amount in a sentence), in [color] when given. */
internal fun boldIn(text: String, part: String, color: Color = Color.Unspecified): AnnotatedString = buildAnnotatedString {
    val at = if (part.isEmpty()) -1 else text.indexOf(part)
    if (at < 0) append(text)
    else {
        append(text.substring(0, at))
        withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = color)) { append(part) }
        append(text.substring(at + part.length))
    }
}

/**
 * Unassigned's Targets card (Request 68), as desktop's This month leads with it: how much of the
 * month's targets is funded, what's still needed with one button to fund it ([fund], the Underfunded
 * option's effect), what's held beyond the targets with a way to see it and give it back ([reduce]),
 * then the month's targets against expected income.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun MonthTargetsCard(funding: MonthFunding, currency: String, month: String, fund: QuickEffect, reduce: QuickEffect,
                              fundTargets: () -> Unit, returnExtra: () -> Unit, showView: (String) -> Unit, editIncome: () -> Unit) {
    ListCard {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (funding.targets > 0) FundingBar(funding.percent)
            if (funding.needed > 0) {
                // What Fund targets would assign: all that's needed, or what Unassigned can give of it.
                val covers = (fund as? QuickEffect.Moves)?.net?.coerceAtLeast(0) ?: 0L
                BesideOrUnder(start = {
                    Column {
                        val needed = money(funding.needed, currency)
                        Text(needed, Modifier.spokenAmounts(needed), fontSize = 26.sp, fontWeight = FontWeight.ExtraBold, style = Tabular, color = ur.text)
                        Text(stringResource(R.string.funding_still_needed), style = MaterialTheme.typography.bodyMedium, color = ur.text2)
                    }
                }) {
                    // A preview that couldn't be worked out here still opens: it says why there and can try again.
                    PrimaryButton(stringResource(R.string.quick_group_fund), fundTargets, enabled = covers > 0 || fund is QuickEffect.Failed)
                }
                when {
                    fund is QuickEffect.None || fund is QuickEffect.Moves && covers == 0L ->
                        Text(stringResource(R.string.funding_nothing_left), style = MaterialTheme.typography.bodyMedium, color = ur.muted)
                    fund is QuickEffect.Moves && covers < funding.needed -> stringResource(R.string.funding_covers, money(covers, currency)).let {
                        Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodyMedium, color = ur.muted)
                    }
                }
                if (funding.overspent > 0) BesideOrUnder(start = {
                    val said = countText(R.plurals.funding_overspent, funding.overspentCount, money(funding.overspent, currency))
                    Text(said, Modifier.spokenAmounts(said), style = MaterialTheme.typography.bodyMedium, color = ur.negative)
                }) { ViewLink(stringResource(R.string.common_show), stringResource(R.string.funding_show_overspent)) { showView("overspent") } }
            } else if (funding.targets > 0) Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Outlined.CheckCircle, null, Modifier.size(20.dp), tint = ur.positive)
                Spacer(Modifier.width(8.dp))
                Text(stringResource(R.string.unassigned_funding_complete), style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold, color = ur.positive)
            } else Text(stringResource(R.string.funding_no_targets), style = MaterialTheme.typography.bodyMedium, color = ur.muted)
            if (funding.extraCount > 0) Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(fieldFill())
                .padding(start = 12.dp, end = 4.dp, top = 10.dp)) {
                val amount = money(funding.extra, currency)
                val said = countText(R.plurals.funding_extra, funding.extraCount, amount)
                Text(boldIn(said, amount, ur.text), Modifier.padding(end = 8.dp).spokenAmounts(said), style = MaterialTheme.typography.bodyMedium, color = ur.text2)
                FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    ViewLink(stringResource(R.string.common_show), stringResource(R.string.funding_show_extra)) { showView("overfunded") }
                    // As Fund targets: once it's worked out what it would return, or to say why it couldn't.
                    ViewLink(stringResource(R.string.funding_return), enabled = reduce is QuickEffect.Moves || reduce is QuickEffect.Failed, onClick = returnExtra)
                }
            }
        }
        Hairline()
        // The month's targets beside what's expected to come in.
        ListRow(stringResource(R.string.unassigned_month_targets, shortMonthLabel(month)), value = money(funding.monthTargets, currency), divider = true)
        val left = funding.leftAfterTargets
        ListRow(stringResource(R.string.expected_income), value = funding.expectedIncome?.let { money(it, currency) } ?: stringResource(R.string.common_add),
            valueColor = if (funding.expectedIncome == null) ur.accent else ur.text, onClick = editIncome,
            subtitle = when {
                left == null -> stringResource(R.string.expected_income_compare)
                left < 0 -> stringResource(R.string.expected_income_short, money(-left, currency))
                else -> stringResource(R.string.expected_income_left, money(left, currency))
            })
    }
}

/** A link on the card; [spoken], what a screen reader says for it where its words alone ("Show") don't say what it shows. */
@Composable
private fun ViewLink(label: String, spoken: String? = null, enabled: Boolean = true, onClick: () -> Unit) {
    TextButton(onClick, enabled = enabled) {
        Text(label, if (spoken != null) Modifier.clearAndSetSemantics { contentDescription = spoken } else Modifier,
            color = if (enabled) ur.accent else ur.muted, fontWeight = FontWeight.SemiBold)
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
 * A Quick assign option (Request 68): its name, what it would change and where the money goes (the
 * amount in bold), then what it does, so the list reads without opening each one. One with nothing
 * to change is dimmed and can't be opened; the others open their preview, which shows every change.
 */
@Composable
internal fun QuickOptionRow(mode: QuickMode, effect: QuickEffect, currency: String, divider: Boolean, open: () -> Unit) {
    val idle = effect is QuickEffect.None
    Column {
        Column(Modifier.fillMaxWidth().clickable(enabled = !idle, role = Role.Button, onClick = open).heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 10.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(stringResource(mode.label), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = if (idle) ur.muted else ur.text)
            val line = when (effect) {
                QuickEffect.Pending -> AnnotatedString("…")
                QuickEffect.Failed -> AnnotatedString("—")
                QuickEffect.None -> AnnotatedString(stringResource(R.string.quick_no_change))
                is QuickEffect.Moves -> money(abs(effect.net), currency).let { amount ->
                    boldIn(stringResource(if (effect.net >= 0) R.string.quick_to_categories else R.string.quick_back_to_unassigned, amount), amount)
                }
            }
            // Assigning more is the notable direction; giving money back to Unassigned stays quiet.
            Text(line, Modifier.spokenAmounts(line), style = MaterialTheme.typography.bodyMedium.merge(Tabular),
                color = if (effect is QuickEffect.Moves) (if (effect.net > 0) ur.positive else ur.text2) else ur.muted)
            Text(stringResource(mode.hint), style = MaterialTheme.typography.bodySmall, color = ur.muted)
        }
        if (divider) Hairline(Modifier.padding(start = 16.dp))
    }
}
