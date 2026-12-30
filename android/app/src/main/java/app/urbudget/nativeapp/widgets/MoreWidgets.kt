package app.urbudget.nativeapp.widgets

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.ColorFilter
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.Image
import androidx.glance.ImageProvider
import androidx.glance.LocalSize
import androidx.glance.action.Action
import androidx.glance.action.ActionParameters
import androidx.glance.action.actionParametersOf
import androidx.glance.action.mutableActionParametersOf
import androidx.glance.action.clickable
import androidx.glance.appwidget.action.ActionCallback
import androidx.glance.appwidget.action.actionRunCallback
import androidx.glance.appwidget.cornerRadius
import androidx.glance.background
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.Column
import androidx.glance.layout.ContentScale
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxHeight
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.fillMaxWidth
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.layout.size
import androidx.glance.layout.width
import androidx.glance.text.FontWeight
import androidx.glance.text.TextAlign
import androidx.glance.unit.ColorProvider
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.urbudget.nativeapp.MainActivity
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.UsualPurchases
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import java.time.temporal.WeekFields
import java.util.concurrent.TimeUnit
import kotlin.math.abs
import kotlin.math.roundToInt

/*
 * The widgets of docs/plans/2026-12-02-widgets.md §8: Spending, This week, Target, Next bill, Safe
 * to spend, Accounts, Recent, Until payday, No-spend days, Pace, Keypad, The usual, Runway and Bill
 * calendar. Each draws the file the app wrote, as the first ten do (Widgets.kt); the sums the plan
 * leaves to the phone are WidgetData's, the same as iPhone's. Two of them do more than open the
 * app: Keypad keeps what's typed on it, and The usual adds a purchase (UsualPurchases).
 *
 * A row or a column of a widget holds ten things at most (Glance drops the rest), so rows that
 * repeat are kept under that, or sit in a column of their own.
 */

/** Counts what the widgets keep outside their file (the keypad's amount, the usual just added): widgets that are open draw again when it changes. */
internal object WidgetTicks {
    val kept = MutableStateFlow(0)
    fun bump() = kept.update { it + 1 }
}

/** A widget that needs the figures §8.1 added to the file: one an earlier app wrote asks for the app first. */
internal abstract class MoreWidget(private val needsMore: Boolean = true) : UrWidget() {
    @Composable
    protected abstract fun More(scope: WidgetScope)

    @Composable
    final override fun Content(scope: WidgetScope) {
        if (needsMore && !scope.data.extended) OpenApp(scope.context, scope.colors, scope.w, R.string.widget_open_to_update_widget) else More(scope)
    }
}

/** What stands in for a figure when amounts are hidden (Settings › Widgets). */
private const val HIDDEN = "•••"

private fun WidgetScope.figure(cents: Long): String = money(cents) ?: HIDDEN
/** Money in or out as a list shows it: a plus before what came in, no sign on what went out. */
private fun WidgetScope.signed(cents: Long): String = if (hide) HIDDEN else w.money(abs(cents), plus = cents > 0)
private val WidgetScope.wide: Boolean @Composable get() = LocalSize.current.width >= 230.dp

/** A widget with nothing to show yet: what it is, and what would fill it. */
@Composable
private fun Hint(s: WidgetScope, caption: String, text: String, link: AppLink = AppLink.Budget) {
    Card(s.colors, s.open(link)) {
        Column(GlanceModifier.fillMaxSize()) {
            Header(s.colors, caption)
            Spacer(GlanceModifier.height(8.dp))
            Words(text, s.colors.muted, 13.sp, lines = 5)
        }
    }
}

/** A small label over a figure on a panel, as Month's totals. */
@Composable
private fun Panel(s: WidgetScope, label: String, amount: String, modifier: GlanceModifier) {
    Column(modifier.fillMaxHeight().cornerRadius(12.dp).background(s.colors.surface2).padding(horizontal = 10.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Words(label, s.colors.muted, 11.5.sp, FontWeight.Medium)
        Words(amount, s.colors.text, fitSize(amount, 20f, 9), FontWeight.Bold)
    }
}

/** A day as Coming up writes it, the weekday over its number, on a tile. */
@Composable
private fun DateTile(s: WidgetScope, iso: String) {
    Column(GlanceModifier.width(42.dp).cornerRadius(11.dp).background(s.colors.surface2).padding(vertical = 4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Words(s.w.weekday(iso).uppercase(s.w.locale), s.colors.accent, 9.5.sp, FontWeight.Bold)
        Words(s.w.dayOfMonth(iso), s.colors.text, 17.sp, FontWeight.Bold)
    }
}

/** A round button holding an icon. */
@Composable
private fun RoundIcon(icon: Int, fill: ColorProvider, ink: ColorProvider, size: Dp, action: Action? = null) {
    Box(GlanceModifier.size(size).cornerRadius(size / 2).background(fill).then(if (action != null) GlanceModifier.clickable(action) else GlanceModifier),
        contentAlignment = Alignment.Center) { Icon(icon, ink, size * 0.56f) }
}

/** A picture drawn in white (WidgetArt), in [color]. */
@Composable
private fun Tinted(picture: android.graphics.Bitmap, color: ColorProvider, scale: ContentScale = ContentScale.Fit) {
    Image(ImageProvider(picture), null, GlanceModifier.fillMaxSize(), contentScale = scale, colorFilter = ColorFilter.tint(color))
}

// --- Spending ------------------------------------------------------------------------------------

/** What's been spent today and this month, and the way to add a transaction. */
internal class SpendingWidget : MoreWidget(needsMore = false) {
    @Composable
    override fun More(scope: WidgetScope): Unit = with(scope) {
        val spentToday = figure(data.spentToday(today))
        val month = figure(data.spendingSpent)
        val tall = tallWidget
        if (!wide) {
            Card(colors, open(AppLink.NewTransaction())) {
                Column(GlanceModifier.fillMaxSize()) {
                    Header(colors, w[R.string.widget_spent_today])
                    Spacer(GlanceModifier.height(figureGap(tall)))
                    Words(spentToday, colors.text, fitSize(spentToday, bigFigure(tall)), FontWeight.Bold)
                    Spacer(GlanceModifier.height(3.dp))
                    Words(w[R.string.widget_spent_month], colors.muted, 12.sp, FontWeight.Medium)
                    Words(month, colors.text, 15.sp, FontWeight.Bold)
                    Spacer(GlanceModifier.defaultWeight())
                    Button(colors, w[R.string.common_add], null, modifier = GlanceModifier.fillMaxWidth(), icon = R.drawable.widget_ic_plus)
                }
            }
            return
        }
        Card(colors, null) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[R.string.widget_spending_name], w.day(today.toString()), action = open(AppLink.Reports))
                Spacer(GlanceModifier.height(8.dp))
                Row(GlanceModifier.fillMaxWidth().defaultWeight().clickable(open(AppLink.Reports))) {
                    Panel(scope, w[R.string.widget_spent_today], spentToday, GlanceModifier.defaultWeight())
                    Spacer(GlanceModifier.width(7.dp))
                    Panel(scope, w[R.string.widget_spent_month], month, GlanceModifier.defaultWeight())
                }
                Spacer(GlanceModifier.height(8.dp))
                Button(colors, w[R.string.widget_add_transaction], open(AppLink.NewTransaction()), modifier = GlanceModifier.fillMaxWidth().height(34.dp),
                    icon = R.drawable.widget_ic_plus)
            }
        }
    }
}

// --- Spending and bank texts ---------------------------------------------------------------------

/**
 * Spending's two figures with Bank messages under them in place of Add: for someone whose bank texts
 * bring the transactions in, the button is the texts waiting for review (or new ones not read yet).
 * Small, the whole widget opens Bank messages; wide, the figures open Reports as Spending's do.
 */
internal class SpendingTextsWidget : MoreWidget(needsMore = false) {
    @Composable
    override fun More(scope: WidgetScope): Unit = with(scope) {
        val spentToday = figure(data.spentToday(today))
        val month = figure(data.spendingSpent)
        val tall = tallWidget
        if (!wide) {
            Card(colors, open(AppLink.BankTexts)) {
                Column(GlanceModifier.fillMaxSize()) {
                    Header(colors, w[R.string.widget_spent_today])
                    Spacer(GlanceModifier.height(figureGap(tall)))
                    Words(spentToday, colors.text, fitSize(spentToday, bigFigure(tall)), FontWeight.Bold)
                    Spacer(GlanceModifier.height(3.dp))
                    Words(w[R.string.widget_spent_month], colors.muted, 12.sp, FontWeight.Medium)
                    Words(month, colors.text, 15.sp, FontWeight.Bold)
                    Spacer(GlanceModifier.defaultWeight())
                    TextsButton(scope, null, GlanceModifier.fillMaxWidth())
                }
            }
            return
        }
        Card(colors, null) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[R.string.widget_spending_name], w.day(today.toString()), action = open(AppLink.Reports))
                Spacer(GlanceModifier.height(8.dp))
                Row(GlanceModifier.fillMaxWidth().defaultWeight().clickable(open(AppLink.Reports))) {
                    Panel(scope, w[R.string.widget_spent_today], spentToday, GlanceModifier.defaultWeight())
                    Spacer(GlanceModifier.width(7.dp))
                    Panel(scope, w[R.string.widget_spent_month], month, GlanceModifier.defaultWeight())
                }
                Spacer(GlanceModifier.height(8.dp))
                TextsButton(scope, open(AppLink.BankTexts), GlanceModifier.fillMaxWidth().height(34.dp))
            }
        }
    }
}

/** Bank messages as one button: what waits for review first, then new texts; quieter when nothing does. */
@Composable
private fun TextsButton(s: WidgetScope, action: Action?, modifier: GlanceModifier) {
    val b = s.data.bankTexts
    when (b.state) {
        TextsState.REVIEW -> Button(s.colors, s.w.count(R.plurals.widget_texts_review, b.waiting), action, modifier = modifier, icon = R.drawable.widget_ic_message)
        TextsState.NEW -> Button(s.colors, s.w.count(R.plurals.widget_texts_new, b.unread), action, modifier = modifier, icon = R.drawable.widget_ic_message)
        TextsState.NONE -> Button(s.colors, s.w[R.string.widget_texts_none], action, kind = "soft", modifier = modifier, icon = R.drawable.widget_ic_check)
        TextsState.SET_UP -> Button(s.colors, s.w[R.string.widget_texts_set_up], action, kind = "soft", modifier = modifier, icon = R.drawable.widget_ic_message)
        TextsState.UNKNOWN -> Button(s.colors, s.w[R.string.sms_title], action, kind = "soft", modifier = modifier, icon = R.drawable.widget_ic_message)
    }
}

// --- This week -----------------------------------------------------------------------------------

/** The assistant's weekly note, or how to switch it on. */
internal class ThisWeekWidget : MoreWidget(needsMore = false) {
    @Composable
    override fun More(scope: WidgetScope): Unit = with(scope) {
        val a = data.assistant
        val note = a.note?.takeIf { it.isNotBlank() && a.connected && data.settings.weeklyNote }
        Card(colors, open(if (note != null) AppLink.Assistant(thread = a.noteThread) else AppLink.WidgetSettings)) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[R.string.widget_this_week], if (note != null) a.noteAt?.let(w::dayMonth) else null, assistant = true)
                Spacer(GlanceModifier.height(7.dp))
                if (note != null) {
                    Words(note, colors.text, 13.5.sp, lines = if (LocalSize.current.height >= 200.dp) 6 else 4, modifier = GlanceModifier.defaultWeight())
                    Row(GlanceModifier.fillMaxWidth()) {
                        Words(w[R.string.widget_from_assistant], colors.muted, 11.5.sp, modifier = GlanceModifier.defaultWeight())
                        Words(w[R.string.widget_ask_more_link], colors.brandInk, 11.5.sp, FontWeight.Bold)
                    }
                } else {
                    Words(w[if (a.connected) R.string.widget_note_turn_on else R.string.widget_note_connect], colors.text2, 12.5.sp, lines = 4,
                        modifier = GlanceModifier.defaultWeight())
                    Button(colors, w[R.string.widget_open_settings], null, kind = "ask")
                }
            }
        }
    }
}

// --- Target --------------------------------------------------------------------------------------

/** One category's target as a ring: how full it is, and what it still needs. */
internal class GoalWidget : MoreWidget() {
    @Composable
    override fun More(scope: WidgetScope): Unit = with(scope) {
        val chosen = if (widgetId != 0) WidgetPrefs(context).category(widgetId) else null
        val c = data.goal(chosen) ?: return Hint(scope, w[R.string.widget_target_name], w[R.string.widget_target_none])
        val percent = data.goalPercent(c)
        val done = c.needed <= 0 && percent >= 100
        val ring = remember(percent) { WidgetArt.ring(percent / 100f) }
        val tall = tallWidget
        Card(colors, open(AppLink.Category(c.id))) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w.own(c.name))
                Spacer(GlanceModifier.height(if (tall) 10.dp else 7.dp))
                Box(GlanceModifier.size(if (tall) 92.dp else 76.dp), contentAlignment = Alignment.Center) {
                    Tinted(ring.track, colors.zero)
                    ring.arc?.let { Tinted(it, if (done) colors.positive else colors.accent) }
                    if (done) Icon(R.drawable.widget_ic_check, colors.positive, 26.dp) else Words(w.percent(percent), colors.text, 17.sp, FontWeight.Bold)
                }
                Spacer(GlanceModifier.defaultWeight())
                Words(when {
                    c.needed > 0 && hide -> w[R.string.widget_status_needs]
                    c.needed > 0 -> w[R.string.widget_to_go, w.money(c.needed)]
                    done -> w[R.string.widget_target_funded]
                    else -> w[R.string.widget_status_on_track]
                }, if (c.needed > 0) colors.text else colors.positive, 13.5.sp, FontWeight.Bold)
                if (c.targetRequired > 0 && !hide) Words(w[R.string.widget_of, w.money(c.targetFunded), w.money(c.targetRequired)], colors.muted, 12.sp)
            }
        }
    }
}

// --- Next bill -----------------------------------------------------------------------------------

/** The first bill Coming up lists, alone: its day, who it pays, how much, and whether its money is there. */
internal class NextBillWidget : MoreWidget(needsMore = false) {
    @Composable
    override fun More(scope: WidgetScope): Unit = with(scope) {
        val bill = data.nextBill(today) ?: return Hint(scope, w[R.string.widget_next_bill], w[R.string.widget_nothing_scheduled], AppLink.Scheduled)
        val link = bill.link
        val (status, color) = when (bill.status) {
            "short" -> (if (hide) w[R.string.widget_status_needs] else w[R.string.widget_short, w.money(bill.short)]) to colors.warning
            "funded" -> w[R.string.widget_funded] to colors.positive
            "later" -> w[R.string.widget_next_month] to colors.muted
            else -> (bill.categoryName?.let(w::own) ?: w[R.string.category_split]) to colors.muted
        }
        val amount = figure(bill.amount)
        Card(colors, open(link)) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[R.string.widget_next_bill])
                Spacer(GlanceModifier.height(7.dp))
                // The tile says the day, so beside it go when that is and whether the money's there; the payee has a line to itself.
                Row(GlanceModifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    // The day it was due, which a late bill keeps, and "Overdue" with it once that's past.
                    DateTile(scope, bill.dueDate ?: bill.date)
                    Spacer(GlanceModifier.width(9.dp))
                    Column(GlanceModifier.defaultWeight()) {
                        Words(w.due(bill, data, today), if (data.overdue(bill, today)) colors.warning else colors.text, 13.sp, FontWeight.Bold)
                        Words(status, color, 11.5.sp, FontWeight.Medium)
                    }
                }
                Spacer(GlanceModifier.defaultWeight())
                Words(w.own(bill.payee), colors.text2, 13.5.sp, FontWeight.Medium)
                Words(amount, colors.text, fitSize(amount, 26f, 10), FontWeight.Bold)
            }
        }
    }
}

// --- Safe to spend -------------------------------------------------------------------------------

/** What's left to spend today across the everyday categories (or chosen ones): today's share of what they have, less what today has spent. */
internal class SafeToSpendWidget : MoreWidget() {
    @Composable
    override fun More(scope: WidgetScope): Unit = with(scope) {
        val choice = if (widgetId != 0) WidgetPrefs(context).safe(widgetId) else SafeChoice()
        if (data.safeCategories(choice).isEmpty()) return Hint(scope, w[R.string.widget_safe_name], w[R.string.widget_safe_none])
        val safe = data.safeToSpend(choice, today)
        val over = safe.over > 0
        val amount = figure(if (over) safe.over else safe.left)
        val fraction = if (safe.share > 0) safe.spentToday.toFloat() / safe.share else if (safe.spentToday > 0) 1f else 0f
        val tall = tallWidget
        val height = LocalSize.current.height
        Card(colors, open(AppLink.Budget)) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[R.string.widget_safe_name])
                Spacer(GlanceModifier.height(figureGap(tall)))
                Words(amount, if (over) colors.negative else if (safe.left > 0) colors.positive else colors.text, fitSize(amount, bigFigure(tall)), FontWeight.Bold)
                Words(w[if (over) R.string.widget_over_today else R.string.widget_left_today], colors.muted)
                // The least a home screen may give (110dp) holds the figure and its words: the bar, then the day's line, come with the room.
                if (height >= 125.dp) {
                    // The bar belongs to the figure: right under its words.
                    Spacer(GlanceModifier.height(9.dp))
                    Bar(colors, fraction, if (over) "negative" else "positive", 6.dp)
                }
                Spacer(GlanceModifier.defaultWeight())
                if (height >= 140.dp) Words(if (hide) w.count(R.plurals.widget_days_left, safe.daysLeft) else w.count(R.plurals.widget_daily, safe.daysLeft, w.money(safe.share)),
                    colors.text2, weight = FontWeight.Medium)
            }
        }
    }
}

// --- Accounts ------------------------------------------------------------------------------------

/** Balances: one account small, up to four with net worth across. */
internal class AccountsWidget : MoreWidget() {
    @Composable
    override fun More(scope: WidgetScope): Unit = with(scope) {
        if (data.accounts.isEmpty()) return Hint(scope, w[R.string.tab_accounts], w[R.string.widget_accounts_none], AppLink.Accounts)
        if (!wide) {
            val account = data.account(if (widgetId != 0) WidgetPrefs(context).account(widgetId) else null) ?: return
            val balance = figure(account.balance)
            val tall = tallWidget
            Card(colors, open(AppLink.Account(account.id))) {
                Column(GlanceModifier.fillMaxSize()) {
                    Header(colors, w.own(account.name))
                    Spacer(GlanceModifier.height(figureGap(tall)))
                    Words(balance, if (account.balance < 0) colors.negative else colors.text, fitSize(balance, bigFigure(tall)), FontWeight.Bold)
                    Words(w[kindName(account.kind)], colors.muted)
                    Spacer(GlanceModifier.defaultWeight())
                    Words(w[R.string.net_worth], colors.muted, 12.sp, FontWeight.Medium)
                    Words(figure(data.netWorth), if (data.netWorth < 0) colors.negative else colors.text, 15.sp, FontWeight.Bold)
                }
            }
            return
        }
        // A row is its badge and a little air, about 28dp; the header and the card's padding about 54dp.
        val count = ((LocalSize.current.height.value - 54f) / 28f).toInt().coerceIn(1, 4)
        Card(colors, null) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[R.string.tab_accounts], w[R.string.widget_net_worth_amount, figure(data.netWorth)],
                    if (data.netWorth < 0) colors.negative else null, action = open(AppLink.Accounts))
                Spacer(GlanceModifier.height(6.dp))
                data.accounts.take(count).forEach { AccountRow(scope, it) }
            }
        }
    }

    @Composable
    private fun AccountRow(s: WidgetScope, account: WidgetAccount) {
        Row(GlanceModifier.fillMaxWidth().padding(vertical = 3.dp).clickable(s.open(AppLink.Account(account.id))), verticalAlignment = Alignment.CenterVertically) {
            RoundIcon(when (account.kind) { "credit" -> R.drawable.widget_ic_card; "tracking" -> R.drawable.widget_ic_chart; else -> R.drawable.widget_ic_cash },
                s.colors.accentSoft, s.colors.accent, 22.dp)
            Spacer(GlanceModifier.width(9.dp))
            Words(s.w.own(account.name), s.colors.text, 13.5.sp, FontWeight.Medium, modifier = GlanceModifier.defaultWeight())
            Spacer(GlanceModifier.width(8.dp))
            Words(s.figure(account.balance), if (account.balance < 0) s.colors.negative else s.colors.text, 13.5.sp, FontWeight.Bold)
        }
    }

    private fun kindName(kind: String) = when (kind) {
        "credit" -> R.string.account_kind_credit; "tracking" -> R.string.account_kind_tracking; else -> R.string.account_kind_cash
    }
}

// --- Recent --------------------------------------------------------------------------------------

/** The last transactions, newest first, and a plus for a new one. */
internal class RecentWidget : MoreWidget() {
    @Composable
    override fun More(scope: WidgetScope): Unit = with(scope) {
        // A row is two lines and its gap, about 39dp, and about 46dp in Arabic, whose letters stand taller; the header and the card's padding about 60dp.
        val count = ((LocalSize.current.height.value - 60f) / (if (w.rtl) 46f else 39f)).toInt().coerceIn(1, 7)
        val rows = data.recent.take(count)
        Card(colors, null) {
            Column(GlanceModifier.fillMaxSize()) {
                Row(GlanceModifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Icon(R.drawable.widget_logo, null, 16.dp)
                    Spacer(GlanceModifier.width(6.dp))
                    Words(w[R.string.widget_recent_name], colors.text2, 13.sp, FontWeight.Medium, modifier = GlanceModifier.defaultWeight())
                    RoundIcon(R.drawable.widget_ic_plus, colors.accent, colors.onAccent, 26.dp, open(AppLink.NewTransaction()))
                }
                Spacer(GlanceModifier.height(3.dp))
                if (rows.isEmpty()) Box(GlanceModifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Words(w[R.string.widget_recent_none], colors.muted, 13.sp, lines = 2, align = TextAlign.Center)
                }
                rows.forEach { RecentRow(scope, it) }
            }
        }
    }

    @Composable
    private fun RecentRow(s: WidgetScope, row: WidgetRecent) {
        val w = s.w
        val title = row.payee.takeIf { it.isNotEmpty() }?.let(w::own) ?: if (row.transferAccount != null) w[R.string.transfer_label] else w.own(row.accountName)
        val what = when {
            row.transferAccount != null -> w[if (row.amount < 0) R.string.widget_to_account else R.string.widget_from_account, w.own(row.transferAccount)]
            row.split -> w[R.string.category_split]
            else -> row.categoryName?.let { w.path(it, row.subcategoryName) } ?: w[if (row.amount > 0) R.string.category_unassigned else R.string.widget_no_category]
        }
        Row(GlanceModifier.fillMaxWidth().padding(vertical = 3.dp).clickable(s.open(AppLink.Transaction(row.id))), verticalAlignment = Alignment.CenterVertically) {
            Column(GlanceModifier.defaultWeight()) {
                Words(title, s.colors.text, 13.5.sp, FontWeight.Medium)
                Words(what + " · " + w.nearDay(row.date, s.today), s.colors.muted, 11.5.sp)
            }
            Spacer(GlanceModifier.width(10.dp))
            Words(s.signed(row.amount), if (row.amount > 0 && row.transferAccount == null) s.colors.positive else s.colors.text, 13.5.sp, FontWeight.Bold)
        }
    }
}

// --- Until payday --------------------------------------------------------------------------------

/** Days to the next money coming in, who pays, and what the everyday categories have a day until then. */
internal class PaydayWidget : MoreWidget() {
    @Composable
    override fun More(scope: WidgetScope): Unit = with(scope) {
        val payday = data.payday(today) ?: return Hint(scope, w[R.string.widget_payday], w[R.string.widget_payday_none], AppLink.Scheduled)
        val income = payday.income
        val days = when (payday.days) { 0 -> w[R.string.widget_today]; 1 -> w[R.string.widget_tomorrow]; else -> w.count(R.plurals.widget_days, payday.days) }
        val amount = if (income.estimated) w[R.string.widget_about, figure(income.amount)] else figure(income.amount)
        val tall = tallWidget
        Card(colors, open(AppLink.Scheduled)) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[R.string.widget_payday], w.dayMonth(income.date))
                Spacer(GlanceModifier.height(figureGap(tall)))
                Words(days, if (payday.days <= 1) colors.positive else colors.text, fitSize(days, bigFigure(tall)), FontWeight.Bold)
                // The amount first: a long payee's name is what gets cut short, not the pay.
                Words(if (income.payee.isEmpty()) amount else amount + " · " + w.own(income.payee), colors.muted)
                Spacer(GlanceModifier.defaultWeight())
                if (payday.days > 0) Words(w[R.string.widget_a_day_until, figure(payday.perDay)], colors.text2, weight = FontWeight.Medium, lines = 2)
            }
        }
    }
}

// --- No-spend days -------------------------------------------------------------------------------

/** A day under an even share: a blue of its own, lighter than the accent, that a grey day to come can't be taken for in dark. */
private val underDot = androidx.glance.color.ColorProvider(day = Color(0xFFA9CBF4), night = Color(0xFF4064AE))
/** A day over it: an amber that shows on a white card, which the yellow of a badge's fill didn't. */
private val overDot = androidx.glance.color.ColorProvider(day = Color(0xFFF0A800), night = Color(0xFFE2B44A))

/** Whether the widgets take the wallpaper's colours (Settings › Widgets), where the phone has them. */
private val WidgetScope.matched: Boolean get() = data.settings.wallpaper && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S

/**
 * The colour of a day's dot: green for nothing spent, light blue under an even day's share, amber
 * over it, grey for days to come, and the accent for today's ring. In the wallpaper's colours a
 * day under its share is the accent drawn fainter, so it stays of a piece with the rest.
 */
private fun WidgetScope.dotColor(mark: DayMark): ColorProvider = when (mark) {
    DayMark.NONE -> colors.positive; DayMark.OVER -> overDot; DayMark.AHEAD -> colors.zero
    DayMark.UNDER -> if (matched) colors.accent else underDot
    DayMark.TODAY -> colors.accent
}

/** Days as dots (WidgetArt.dots): each mark's picture in its colour, one over another. */
@Composable
private fun Dots(s: WidgetScope, marks: List<DayMark>, columns: Int, dot: Dp) {
    if (marks.isEmpty()) return
    val soft = s.matched
    val pictures = remember(marks, columns, soft) { WidgetArt.dots(marks, columns, hostRightToLeft(s.context), softUnder = soft) }
    Box(GlanceModifier.width(dot * columns).height(dot * ((marks.size + columns - 1) / columns))) {
        pictures.forEach { (mark, picture) -> Tinted(picture, s.dotColor(mark), ContentScale.FillBounds) }
    }
}

/** How many days this month nothing was spent, the run of them up to yesterday, and a dot for each day. */
internal class NoSpendWidget : MoreWidget(needsMore = false) {
    @Composable
    override fun More(scope: WidgetScope): Unit = with(scope) {
        val days = data.noSpend(today)
        Card(colors, open(AppLink.Reports)) {
            if (!wide) Figures(scope, days, week = true, modifier = GlanceModifier.fillMaxSize())
            else Row(GlanceModifier.fillMaxSize()) {
                Figures(scope, days, week = false, modifier = GlanceModifier.defaultWeight().fillMaxHeight())
                Spacer(GlanceModifier.width(10.dp))
                Column(GlanceModifier.fillMaxHeight(), horizontalAlignment = Alignment.End, verticalAlignment = Alignment.CenterVertically) {
                    Dots(scope, days.marks, 7, 17.dp)
                    Spacer(GlanceModifier.height(7.dp))
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Key(scope, DayMark.NONE, w[R.string.widget_key_none])
                        Spacer(GlanceModifier.width(8.dp))
                        Key(scope, DayMark.UNDER, w[R.string.widget_key_under])
                        Spacer(GlanceModifier.width(8.dp))
                        Key(scope, DayMark.OVER, w[R.string.widget_key_over])
                    }
                }
            }
        }
    }

    @Composable
    private fun Figures(s: WidgetScope, days: NoSpend, week: Boolean, modifier: GlanceModifier) {
        val w = s.w
        val tall = tallWidget
        val size = bigFigure(tall)
        // The days gone by, which the count is out of: on the wide one, where there's the room beside the figure.
        val before = s.today.dayOfMonth - 1
        Column(modifier) {
            Header(s.colors, w[R.string.widget_no_spend_name])
            Spacer(GlanceModifier.height(figureGap(tall)))
            // The figure leads, as the line is read. Where the widget's language runs the other way from the home screen's, the row is laid the other way round, so it still reads "7 of 16 days".
            val turned = LocalRightToLeft.current != hostRightToLeft(s.context)
            Row(verticalAlignment = Alignment.Bottom) {
                val figure = @Composable { Words(days.count.toString(), if (days.count > 0) s.colors.positive else s.colors.text, size.sp, FontWeight.Bold) }
                if (week || before <= 0) figure() else {
                    // Lifted by what the figure's letters hang below their line more than these do, so the two sit on one line.
                    val of = @Composable { Words(w.count(R.plurals.widget_of_days, before), s.colors.muted, 17.sp, modifier = GlanceModifier.padding(bottom = ((size - 17f) * 0.27f).dp)) }
                    if (turned) of() else figure()
                    Spacer(GlanceModifier.width(6.dp))
                    if (turned) figure() else of()
                }
            }
            Words(w[R.string.widget_this_month], s.colors.muted)
            Spacer(GlanceModifier.defaultWeight())
            // The seven days up to today; or, with the whole month beside it, the best run so far when it isn't this one.
            if (week) {
                Dots(s, days.marks.take(s.today.dayOfMonth).takeLast(7), 7, 15.dp)
                Spacer(GlanceModifier.height(6.dp))
            } else if (days.best > days.run) Words(w.count(R.plurals.widget_best_run, days.best), s.colors.muted, 12.5.sp)
            if (days.run > 0) Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(R.drawable.widget_ic_flame, s.colors.attention, 13.dp)
                Spacer(GlanceModifier.width(4.dp))
                Words(w.count(R.plurals.widget_day_run, days.run), s.colors.text2, weight = FontWeight.Bold)
            } else Words(w.count(R.plurals.widget_days_left, s.data.daysLeft(s.today)), s.colors.muted)
        }
    }

    @Composable
    private fun Key(s: WidgetScope, mark: DayMark, text: String) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Dots(s, listOf(mark), 1, 9.dp)
            Spacer(GlanceModifier.width(3.dp))
            Words(text, s.colors.muted, 11.sp)
        }
    }
}

// --- Pace ----------------------------------------------------------------------------------------

/** A half circle that fills with what's spent of what's assigned, and a tick where an even pace would be today. */
internal class PaceWidget : MoreWidget(needsMore = false) {
    @Composable
    override fun More(scope: WidgetScope): Unit = with(scope) {
        val pace = data.paceOn(today)
        if (pace.assigned <= 0) return Hint(scope, w[R.string.widget_pace_name], w[R.string.widget_nothing_assigned], AppLink.Reports)
        val over = -pace.under
        val ink = if (pace.spent > pace.assigned) colors.negative else if (over > 0) colors.warning else colors.positive
        val fraction = (pace.spent.toFloat() / pace.assigned).coerceIn(0f, 1f)
        val even = (pace.even.toFloat() / pace.assigned).coerceIn(0f, 1f)
        val gauge = remember(fraction, even) { WidgetArt.gauge(fraction, even) }
        val height = LocalSize.current.height
        // The gauge grows into a tall widget. The least a home screen may give (110dp) holds a smaller one and the line under it; the second line comes with the room.
        val gaugeHeight = when { tallWidget -> 90.dp; height >= 150.dp -> 74.dp; height >= 125.dp -> 52.dp; else -> 42.dp }
        Card(colors, open(AppLink.Reports)) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[R.string.widget_pace_name])
                Spacer(GlanceModifier.height(if (tallWidget) 8.dp else if (height >= 125.dp) 6.dp else 4.dp))
                Box(GlanceModifier.fillMaxWidth().height(gaugeHeight), contentAlignment = Alignment.BottomCenter) {
                    Tinted(gauge.track, colors.zero)
                    gauge.fill?.let { Tinted(it, if (over > 0) ink else colors.accent) }
                    gauge.halo?.let { Tinted(it, colors.surface) }
                    gauge.tick?.let { Tinted(it, colors.text) }
                    Words(w.percent((pace.spent * 100.0 / pace.assigned).roundToInt()), colors.text, if (height >= 150.dp) 18.sp else 14.sp, FontWeight.Bold)
                }
                Spacer(GlanceModifier.defaultWeight())
                Words(when {
                    over > 0 -> if (hide) w[R.string.widget_over_pace] else w[R.string.widget_over_pace_by, w.money(over)]
                    over < 0 -> if (hide) w[R.string.widget_under_pace] else w[R.string.widget_under_pace_by, w.money(-over)]
                    else -> w[R.string.widget_on_pace]
                }, ink, 13.sp, FontWeight.Bold)
                if (height >= 160.dp) Words(if (hide) w[R.string.widget_spending_plain] else w[R.string.widget_spent_of, w.money(pace.spent), w.money(pace.assigned)], colors.muted, 11.5.sp)
            }
        }
    }
}

// --- Keypad --------------------------------------------------------------------------------------

/**
 * An amount typed on the widget itself, then Add opens the editor with it. Each key is a callback
 * that changes the digits kept in the widgets' settings and draws the keypad again; nothing is saved
 * to the budget from here. The keys stay left to right in Arabic, as the app's own keypad does.
 */
internal class KeypadWidget : MoreWidget(needsMore = false) {
    @Composable
    override fun More(scope: WidgetScope): Unit = with(scope) {
        val cents = KeypadText.cents(WidgetPrefs(context).keypad)
        // The person's own typing: shown even when amounts are hidden.
        val typed = w.money(cents)
        val turned = hostRightToLeft(context)
        Card(colors, null) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[R.string.transaction_new])
                Words(typed, if (cents > 0) colors.text else colors.faint, fitSize(typed, 34f, 10), FontWeight.Bold, modifier = GlanceModifier.fillMaxWidth(), align = TextAlign.End)
                Spacer(GlanceModifier.height(6.dp))
                Column(GlanceModifier.fillMaxWidth().defaultWeight()) {
                    keys.forEachIndexed { index, row ->
                        if (index > 0) Spacer(GlanceModifier.height(6.dp))
                        Row(GlanceModifier.fillMaxWidth().defaultWeight()) {
                            (if (turned) row.reversed() else row).forEachIndexed { place, key ->
                                if (place > 0) Spacer(GlanceModifier.width(6.dp))
                                Key(scope, key, GlanceModifier.defaultWeight().fillMaxHeight())
                            }
                        }
                    }
                }
                Spacer(GlanceModifier.height(8.dp))
                Button(colors, w[R.string.widget_add_transaction], open(AppLink.NewTransaction(amount = cents.takeIf { it > 0 })),
                    modifier = GlanceModifier.fillMaxWidth().height(40.dp), icon = R.drawable.widget_ic_plus)
            }
        }
    }

    @Composable
    private fun Key(s: WidgetScope, key: String, modifier: GlanceModifier) {
        Box(modifier.cornerRadius(12.dp).background(s.colors.surface2)
            .clickable(actionRunCallback<KeypadKeyAction>(actionParametersOf(
                KeypadKeyAction.Key to key, KeypadKeyAction.Currency to s.data.format.currency
            ))), contentAlignment = Alignment.Center) {
            if (key == KeypadText.DELETE) Icon(R.drawable.widget_ic_backspace, s.colors.text, 22.dp) else Words(key, s.colors.text, 21.sp, FontWeight.Medium)
        }
    }

    companion object {
        private val keys = listOf(listOf("1", "2", "3"), listOf("4", "5", "6"), listOf("7", "8", "9"), listOf("00", "0", KeypadText.DELETE))
        private val lock = Any()

        /** A key was pressed: what's kept changes, and every keypad draws it. */
        suspend fun press(context: Context, key: String, currency: String?) {
            synchronized(lock) {
                val prefs = WidgetPrefs(context)
                // A widget still drawn by the previous build supplied only the key.
                val code = currency ?: prefs.format?.currency.orEmpty()
                prefs.keypad = KeypadText.press(key, prefs.keypad, code)
            }
            WidgetTicks.bump()
            UrWidgets.redraw(context, KeypadReceiver::class)
        }

        /** The app opened the editor with what was typed: the keypad starts over. */
        fun clear(context: Context) {
            val app = context.applicationContext
            synchronized(lock) {
                val prefs = WidgetPrefs(app)
                if (prefs.keypad.isEmpty()) return
                prefs.keypad = ""
            }
            WidgetTicks.bump()
            UrWidgets.redrawSoon(app, KeypadReceiver::class)
        }
    }
}

/** A key of the keypad widget; it runs in the app's process. */
class KeypadKeyAction : ActionCallback {
    override suspend fun onAction(context: Context, glanceId: GlanceId, parameters: ActionParameters) {
        KeypadWidget.press(context, parameters[Key] ?: return, parameters[Currency])
    }

    companion object {
        val Key = ActionParameters.Key<String>("key")
        val Currency = ActionParameters.Key<String>("currency")
    }
}

// --- The usual -----------------------------------------------------------------------------------

/**
 * A button for each purchase made over and over: one tap adds it (§8.4, the one widget that
 * changes the budget), and the widget says so with Undo for two minutes.
 */
internal class TheUsualWidget : MoreWidget() {
    @Composable
    override fun More(scope: WidgetScope): Unit = with(scope) {
        val usuals = data.usuals.take(4)
        val added = WidgetPrefs(context).usualAdded?.takeIf { it.shown(System.currentTimeMillis()) }
        Card(colors, null) {
            Column(GlanceModifier.fillMaxSize()) {
                // The same height either way, so the buttons don't move under a finger when one is added.
                Box(GlanceModifier.fillMaxWidth().height(32.dp), contentAlignment = Alignment.CenterStart) {
                    if (added != null) Added(scope, added) else Header(colors, w[R.string.widget_usual_name], w[R.string.widget_usual_hint])
                }
                Spacer(GlanceModifier.height(4.dp))
                if (usuals.isEmpty()) Words(w[R.string.widget_usual_none], colors.muted, 13.sp, lines = 3)
                else {
                    // Two rows always, so one or two purchases keep the size they'd have among four.
                    ChipRow(scope, usuals.getOrNull(0), usuals.getOrNull(1), GlanceModifier.fillMaxWidth().defaultWeight())
                    Spacer(GlanceModifier.height(7.dp))
                    ChipRow(scope, usuals.getOrNull(2), usuals.getOrNull(3), GlanceModifier.fillMaxWidth().defaultWeight())
                }
            }
        }
    }

    @Composable
    private fun Added(s: WidgetScope, added: UsualAdded) {
        val w = s.w
        Row(GlanceModifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Icon(if (added.failed) R.drawable.widget_ic_alert else R.drawable.widget_ic_check, if (added.failed) s.colors.warning else s.colors.positive, 15.dp)
            Spacer(GlanceModifier.width(6.dp))
            Words(if (added.failed) w[R.string.widget_usual_failed, w.own(added.payee)] else w[R.string.widget_usual_added, w.own(added.payee), s.figure(added.amount)],
                s.colors.text, 13.sp, FontWeight.Bold, modifier = GlanceModifier.defaultWeight())
            Spacer(GlanceModifier.width(6.dp))
            // Where the purchase couldn't be added, the editor filled in with it takes Undo's place.
            val action = if (added.failed) s.open(AppLink.NewTransaction(added.payee, added.categoryId, added.accountId, added.amount))
                else actionRunCallback<UsualUndoAction>(actionParametersOf(UsualUndoAction.Id to added.id))
            // The tap reaches past the pill, which alone was a small thing to hit.
            Box(GlanceModifier.clickable(action).padding(horizontal = 8.dp, vertical = 4.dp)) {
                Box(GlanceModifier.cornerRadius(12.dp).background(s.colors.accentSoft).padding(horizontal = 11.dp, vertical = 3.dp)) {
                    Words(w[if (added.failed) R.string.common_open else R.string.common_undo], s.colors.accent, 12.5.sp, FontWeight.Bold)
                }
            }
        }
    }

    @Composable
    private fun ChipRow(s: WidgetScope, first: WidgetUsual?, second: WidgetUsual?, modifier: GlanceModifier) {
        Row(modifier) {
            if (first != null) Chip(s, first, GlanceModifier.defaultWeight().fillMaxHeight()) else Spacer(GlanceModifier.defaultWeight())
            Spacer(GlanceModifier.width(7.dp))
            if (second != null) Chip(s, second, GlanceModifier.defaultWeight().fillMaxHeight()) else Spacer(GlanceModifier.defaultWeight())
        }
    }

    @Composable
    private fun Chip(s: WidgetScope, usual: WidgetUsual, modifier: GlanceModifier) {
        val add = actionRunCallback<UsualAddAction>(UsualAddAction.parameters(usual))
        Row(modifier.cornerRadius(12.dp).background(s.colors.surface2).clickable(add).padding(horizontal = 10.dp, vertical = 5.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(GlanceModifier.defaultWeight()) {
                Words(s.w.own(usual.payee), s.colors.text, 13.sp, FontWeight.Bold)
                Words(s.figure(usual.amount) + " · " + s.w.path(usual.categoryName, usual.subcategoryName), s.colors.muted, 11.5.sp)
            }
            Spacer(GlanceModifier.width(6.dp))
            RoundIcon(R.drawable.widget_ic_plus, s.colors.accent, s.colors.onAccent, 22.dp)
        }
    }

    companion object {
        /**
         * Adds the purchase through the store (UsualPurchases), says so on the widget and writes the
         * widgets' file again. When it can't be added, nothing is: the widget says that, and the editor
         * opens filled in with it. The same purchase tapped again before the widget could say "Added"
         * is the first tap again, and nothing more happens.
         */
        suspend fun add(context: Context, usual: WidgetUsual) {
            val app = context.applicationContext
            val tap = UsualPurchases.tap(app, usual.payee, usual.amount, usual.accountId, usual.categoryId, usual.subcategoryId)
            if (tap == UsualPurchases.Tap.Repeated) return
            val id = (tap as? UsualPurchases.Tap.Added)?.id
            // Undo is offered from when the widget can say so, not from the tap.
            val now = System.currentTimeMillis()
            WidgetPrefs(app).usualAdded = UsualAdded(id.orEmpty(), usual.payee, usual.amount, now, failed = id == null, accountId = usual.accountId, categoryId = usual.categoryId)
            WidgetTicks.bump()
            UrWidgets.redraw(app, TheUsualReceiver::class)
            UsualExpiryWorker.schedule(app)
            if (id != null) WidgetRefresher.refreshNow(app)
            else runCatching {
                app.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(AppLink.NewTransaction(usual.payee, usual.categoryId, usual.accountId, usual.amount).uri()), app, MainActivity::class.java)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP))
            }
        }

        /** Takes the purchase just added out again, by its id, and stops offering Undo. */
        suspend fun undo(context: Context, id: String) {
            val app = context.applicationContext
            // If it can't be taken out, the widget goes on saying it was added, since it still is.
            UsualPurchases.undo(app, id) ?: return
            WidgetPrefs(app).apply { if (usualAdded?.id == id) usualAdded = null }
            WidgetTicks.bump()
            UrWidgets.redraw(app, TheUsualReceiver::class)
            WidgetRefresher.refreshNow(app)
        }
    }
}

/** A tap on one of The usual's purchases; it runs in the app's process. */
class UsualAddAction : ActionCallback {
    override suspend fun onAction(context: Context, glanceId: GlanceId, parameters: ActionParameters) {
        val usual = WidgetUsual(parameters[Payee] ?: return, parameters[Amount] ?: return, parameters[Account] ?: return, parameters[Category] ?: return, "", 0,
            subcategoryId = parameters[Subcategory])
        TheUsualWidget.add(context, usual)
    }

    companion object {
        val Payee = ActionParameters.Key<String>("payee")
        val Amount = ActionParameters.Key<Long>("amount")
        val Account = ActionParameters.Key<String>("account")
        val Category = ActionParameters.Key<String>("category")
        /** The subcategory the widget showed, which the tap checks again; absent for the category alone. */
        val Subcategory = ActionParameters.Key<String>("subcategory")

        /** [usual]'s button: what it adds, and the subcategory it showed when it has one. */
        internal fun parameters(usual: WidgetUsual): ActionParameters = mutableActionParametersOf(Payee to usual.payee, Amount to usual.amount,
            Account to usual.accountId, Category to usual.categoryId).apply { usual.subcategoryId?.let { set(Subcategory, it) } }
    }
}

/** The usual's Undo. */
class UsualUndoAction : ActionCallback {
    override suspend fun onAction(context: Context, glanceId: GlanceId, parameters: ActionParameters) {
        TheUsualWidget.undo(context, parameters[Id] ?: return)
    }

    companion object {
        val Id = ActionParameters.Key<String>("id")
    }
}

/** Draws The usual again once "Added" has had its two minutes. */
class UsualExpiryWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        WidgetTicks.bump()
        UrWidgets.redraw(applicationContext, TheUsualReceiver::class)
        return Result.success()
    }

    companion object {
        fun schedule(context: Context) {
            WorkManager.getInstance(context).enqueueUniqueWork("widgets-usual-added", ExistingWorkPolicy.REPLACE,
                OneTimeWorkRequestBuilder<UsualExpiryWorker>().setInitialDelay(UsualAdded.SHOWN + 2_000, TimeUnit.MILLISECONDS).build())
        }
    }
}

// --- Runway --------------------------------------------------------------------------------------

/** How many days the budget's cash lasts at an average day's spending. */
internal class RunwayWidget : MoreWidget() {
    @Composable
    override fun More(scope: WidgetScope): Unit = with(scope) {
        val days = data.runway?.takeIf { data.spendingAverage > 0 } ?: return Hint(scope, w[R.string.widget_runway_name], w[R.string.widget_runway_none], AppLink.Reports)
        // Past a year the count says little: "Over a year", and no day to name.
        val far = days > 365
        val text = if (far) w[R.string.widget_over_a_year] else w.count(R.plurals.widget_days, days)
        val tall = tallWidget
        Card(colors, open(AppLink.Reports)) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[R.string.widget_runway_name])
                Spacer(GlanceModifier.height(figureGap(tall)))
                Words(text, if (days < 14) colors.negative else if (days < 30) colors.warning else colors.text, fitSize(text, bigFigure(tall)), FontWeight.Bold)
                Words(if (far) w[R.string.widget_cash_at_pace] else w[R.string.widget_until, w.dayMonth(today.plusDays(days.toLong()), today)], colors.muted)
                Spacer(GlanceModifier.defaultWeight())
                Words(w[R.string.widget_cash_amount, figure(data.cash)], colors.text2, weight = FontWeight.Medium)
                Words(w[R.string.widget_a_day, figure(data.spendingAverage)], colors.muted, 12.sp)
            }
        }
    }
}

// --- Bill calendar -------------------------------------------------------------------------------

/**
 * Five weeks from this week's first day (the phone's region says which day that is): a dot under
 * each day something is due (a ring when its money isn't set aside) and one for money coming in, today marked, and
 * the next two written out.
 */
internal class BillCalendarWidget : MoreWidget() {
    @Composable
    override fun More(scope: WidgetScope): Unit = with(scope) {
        val weeks = data.calendar(today, WeekFields.of(hostLocale(context)).firstDayOfWeek)
        // The lines under the calendar only where a row of days keeps the room for its number and dots.
        val next = if (LocalSize.current.height >= 300.dp) data.due(today).take(2) else emptyList()
        Card(colors, open(AppLink.Scheduled)) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[R.string.widget_next_5_weeks], w.dayMonth(today.toString()))
                Spacer(GlanceModifier.height(8.dp))
                Row(GlanceModifier.fillMaxWidth()) {
                    weeks.first().forEach { Words(w.initial(it.date), colors.muted, 10.5.sp, FontWeight.Bold, modifier = GlanceModifier.defaultWeight(), align = TextAlign.Center) }
                }
                Spacer(GlanceModifier.height(2.dp))
                Column(GlanceModifier.fillMaxWidth().defaultWeight()) {
                    weeks.forEach { week ->
                        Row(GlanceModifier.fillMaxWidth().defaultWeight()) { week.forEach { Day(scope, it, GlanceModifier.defaultWeight().fillMaxHeight()) } }
                    }
                }
                if (LocalSize.current.height >= 300.dp) {
                    Spacer(GlanceModifier.height(6.dp))
                    if (next.isEmpty()) Words(w[R.string.widget_nothing_5_weeks], colors.muted)
                    else Column(GlanceModifier.fillMaxWidth()) { next.forEach { Due(scope, it) } }
                }
            }
        }
    }

    @Composable
    private fun Day(s: WidgetScope, day: CalendarDay, modifier: GlanceModifier) {
        val c = s.colors
        Column(modifier, horizontalAlignment = Alignment.CenterHorizontally, verticalAlignment = Alignment.CenterVertically) {
            Box(GlanceModifier.size(25.dp).then(if (day.today) GlanceModifier.cornerRadius(12.5.dp).background(c.accent) else GlanceModifier), contentAlignment = Alignment.Center) {
                Words(day.date.dayOfMonth.toString(), if (day.today) c.onAccent else if (day.before) c.faint else c.text, 12.5.sp,
                    if (day.today) FontWeight.Bold else FontWeight.Medium)
            }
            // The dot fills half its drawable: a 14dp icon is a 7dp dot, with the room between two built in.
            // A payment whose money isn't set aside is a ring, so it's told by its shape as well as its colour.
            if (!day.payment && !day.income) Spacer(GlanceModifier.height(14.dp))
            else Row(GlanceModifier.height(14.dp), verticalAlignment = Alignment.CenterVertically) {
                if (day.payment) Icon(if (day.short) R.drawable.widget_ic_ring else R.drawable.widget_ic_dot, if (day.short) c.warning else c.accent, 14.dp)
                if (day.income) Icon(R.drawable.widget_ic_dot, c.positive, 14.dp)
            }
        }
    }

    @Composable
    private fun Due(s: WidgetScope, due: WidgetDue) {
        val c = s.colors
        Row(GlanceModifier.fillMaxWidth().padding(top = 3.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(R.drawable.widget_ic_dot, if (due.income) c.positive else if (due.short) c.warning else c.accent, 14.dp)
            Spacer(GlanceModifier.width(4.dp))
            Words(s.w.own(due.payee), c.text, 13.sp, FontWeight.Medium, modifier = GlanceModifier.defaultWeight())
            Spacer(GlanceModifier.width(6.dp))
            // Short is said in words too, not left to the amount's colour.
            if (due.short) Words(s.w[R.string.widget_due_short, s.w.due(due.date, s.today)], c.warning, 12.sp, FontWeight.Bold)
            else Words(s.w.due(due.date, s.today), c.muted, 12.sp)
            Spacer(GlanceModifier.width(8.dp))
            Words(if (due.income) s.signed(due.amount) else s.figure(due.amount), if (due.income) c.positive else if (due.short) c.warning else c.text, 13.sp, FontWeight.Bold)
        }
    }
}

// --- Receivers -----------------------------------------------------------------------------------

class SpendingReceiver : UrReceiver() { override val glanceAppWidget: androidx.glance.appwidget.GlanceAppWidget = SpendingWidget() }
class SpendingTextsReceiver : UrReceiver() { override val glanceAppWidget: androidx.glance.appwidget.GlanceAppWidget = SpendingTextsWidget() }
class ThisWeekReceiver : UrReceiver() { override val glanceAppWidget: androidx.glance.appwidget.GlanceAppWidget = ThisWeekWidget() }
class GoalReceiver : UrReceiver() { override val glanceAppWidget: androidx.glance.appwidget.GlanceAppWidget = GoalWidget() }
class NextBillReceiver : UrReceiver() { override val glanceAppWidget: androidx.glance.appwidget.GlanceAppWidget = NextBillWidget() }
class SafeToSpendReceiver : UrReceiver() { override val glanceAppWidget: androidx.glance.appwidget.GlanceAppWidget = SafeToSpendWidget() }
class AccountsReceiver : UrReceiver() { override val glanceAppWidget: androidx.glance.appwidget.GlanceAppWidget = AccountsWidget() }
class RecentReceiver : UrReceiver() { override val glanceAppWidget: androidx.glance.appwidget.GlanceAppWidget = RecentWidget() }
class PaydayReceiver : UrReceiver() { override val glanceAppWidget: androidx.glance.appwidget.GlanceAppWidget = PaydayWidget() }
class NoSpendReceiver : UrReceiver() { override val glanceAppWidget: androidx.glance.appwidget.GlanceAppWidget = NoSpendWidget() }
class PaceReceiver : UrReceiver() { override val glanceAppWidget: androidx.glance.appwidget.GlanceAppWidget = PaceWidget() }
class KeypadReceiver : UrReceiver() { override val glanceAppWidget: androidx.glance.appwidget.GlanceAppWidget = KeypadWidget() }
class TheUsualReceiver : UrReceiver() { override val glanceAppWidget: androidx.glance.appwidget.GlanceAppWidget = TheUsualWidget() }
class RunwayReceiver : UrReceiver() { override val glanceAppWidget: androidx.glance.appwidget.GlanceAppWidget = RunwayWidget() }
class BillCalendarReceiver : UrReceiver() { override val glanceAppWidget: androidx.glance.appwidget.GlanceAppWidget = BillCalendarWidget() }
