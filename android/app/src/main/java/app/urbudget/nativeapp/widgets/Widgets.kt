package app.urbudget.nativeapp.widgets

import android.content.Context
import android.os.Build
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.ColorFilter
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.GlanceTheme
import androidx.glance.Image
import androidx.glance.ImageProvider
import androidx.glance.LocalSize
import androidx.glance.action.Action
import androidx.glance.action.clickable
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetManager
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.SizeMode
import androidx.glance.appwidget.cornerRadius
import androidx.glance.appwidget.provideContent
import androidx.glance.appwidget.updateAll
import androidx.glance.background
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.Column
import androidx.glance.layout.ColumnScope
import androidx.glance.layout.ContentScale
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxHeight
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.fillMaxWidth
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.layout.width
import androidx.glance.text.FontWeight
import androidx.glance.text.TextAlign
import app.urbudget.nativeapp.R
import java.time.LocalDate
import java.time.YearMonth

/**
 * Every UrBudget widget draws the file the app wrote (WidgetRefresher) and nothing else. This base
 * reads it, picks the colours and the words, and stands in for a widget when there's no budget yet
 * or the file is of another month. Widget pickers on Android 15 and later preview each one drawn
 * from an example budget.
 */
internal abstract class UrWidget : GlanceAppWidget() {
    override val sizeMode: SizeMode = SizeMode.Exact

    /** What the widget needs prepared before drawing (Month's chart). */
    open suspend fun prepare(context: Context, data: WidgetData): Any? = null

    @Composable
    abstract fun Content(scope: WidgetScope)

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        val first = WidgetRefresher.read(context)
        // No file yet (the app hasn't run since the widgets came): one is written, and this draws again then.
        if (first == null) WidgetRefresher.request(context, 0)
        val firstData = WidgetData.parse(first)
        val widgetId = runCatching { GlanceAppWidgetManager(context).getAppWidgetId(id) }.getOrDefault(0)
        val firstExtra = firstData?.let { prepare(context, it) }
        provideContent {
            // A widget's session outlives one drawing: each time the app writes the file, it's read
            // again here, or a redraw would show the figures and settings the session began with.
            val written by WidgetRefresher.written.collectAsState()
            val text = remember(written) { if (written == 0L) first else WidgetRefresher.read(context) ?: first }
            val data = remember(text) { if (text == first) firstData else WidgetData.parse(text) }
            val extra by produceState(firstExtra, data) { value = if (data === firstData) firstExtra else data?.let { prepare(context, it) } }
            Draw(context, data, widgetId, extra, text == null)
        }
    }

    override suspend fun providePreview(context: Context, widgetCategory: Int) {
        val data = WidgetSamples.data(context)
        val extra = prepare(context, data)
        provideContent { Draw(context, data, 0, extra, false) }
    }

    @Composable
    private fun Draw(context: Context, data: WidgetData?, widgetId: Int, extra: Any?, waiting: Boolean) {
        GlanceTheme {
            val colors = if (data?.settings?.wallpaper == true && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) WidgetColors.wallpaper() else WidgetColors.urbudget()
            val today = LocalDate.now()
            when {
                data == null -> OpenApp(context, colors, null, if (waiting) R.string.widget_loading else R.string.widget_open_to_start)
                data.stale(today) -> OpenApp(context, colors, WidgetWords(context, data.language, data.format), R.string.widget_open_to_update)
                else -> Content(WidgetScope(context, data, WidgetWords(context, data.language, data.format), colors, today, widgetId, extra))
            }
        }
    }
}

/** What a widget draws with. */
internal class WidgetScope(val context: Context, val data: WidgetData, val w: WidgetWords, val colors: WidgetColors, val today: LocalDate,
                           val widgetId: Int, val extra: Any?) {
    val hide: Boolean get() = data.settings.noAmounts
    fun open(link: AppLink): Action = openAction(context, link)
    fun money(cents: Long): String? = if (hide) null else w.money(cents)
}

/** The widgets, for drawing them all again when the file changes. */
internal object UrWidgets {
    val all: List<GlanceAppWidget> = listOf(LeftToSpendWidget(), EnvelopesWidget(), UnassignedWidget(), QuickAddWidget(), ComingUpWidget(),
        MonthWidget(), NeedsYouWidget(), AskWidget(), AssistantWidget(), BankMessagesWidget())
    val receivers = listOf(LeftToSpendReceiver::class, EnvelopesReceiver::class, UnassignedReceiver::class, QuickAddReceiver::class, ComingUpReceiver::class,
        MonthReceiver::class, NeedsYouReceiver::class, AskReceiver::class, AssistantReceiver::class, BankMessagesReceiver::class)

    suspend fun updateAll(context: Context) { all.forEach { runCatching { it.updateAll(context) } } }

    /** The pickers' previews (Android 15 and later), once for each version of the app: the system limits how often they're set. */
    suspend fun publishPreviews(context: Context) {
        if (Build.VERSION.SDK_INT < 35) return
        val prefs = context.getSharedPreferences("widget-preferences", Context.MODE_PRIVATE)
        val version = runCatching { context.packageManager.getPackageInfo(context.packageName, 0).longVersionCode }.getOrDefault(0)
        if (prefs.getLong("previews", -1) == version) return
        val manager = GlanceAppWidgetManager(context)
        if (receivers.all { runCatching { manager.setWidgetPreviews(it) }.isSuccess }) prefs.edit().putLong("previews", version).apply()
    }
}

// --- Left to spend -------------------------------------------------------------------------------

internal class LeftToSpendWidget : UrWidget() {
    @Composable
    override fun Content(scope: WidgetScope): Unit = with(scope) {
        val chosen = if (widgetId != 0) WidgetPrefs(context).category(widgetId) else null
        val c = data.leftToSpend(chosen) ?: return OpenApp(context, colors, w, R.string.widget_no_categories)
        val negative = c.available < 0
        val link = if (negative) AppLink.Cover(c.id, -c.available) else AppLink.Category(c.id)
        val daysLeft = data.daysLeft(today)
        val daily = data.daily(c, today)
        val fraction = if (negative) 1f else c.spent.toFloat() / maxOf(c.assigned, c.spent + c.available, 1L)
        Card(colors, open(link)) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w.own(c.name))
                Spacer(GlanceModifier.height(8.dp))
                Words(money(c.available) ?: statusWord(c.status), colors.ink(c.status), 27.sp, FontWeight.Bold)
                Words(when {
                    negative -> w[R.string.widget_overspent]
                    hide -> w.count(R.plurals.widget_days_left, daysLeft)
                    c.assigned > 0 -> w[R.string.widget_left_of, w.money(c.assigned)]
                    else -> w[R.string.widget_available]
                }, colors.muted)
                Spacer(GlanceModifier.defaultWeight())
                Bar(colors, fraction, if (negative) "negative" else c.status, 6.dp)
                Spacer(GlanceModifier.height(6.dp))
                Words(when {
                    negative && data.readyToAssign >= -c.available -> w[R.string.widget_cover_from_unassigned]
                    negative -> w[R.string.widget_cover_from_another]
                    daily != null && !hide -> w.count(R.plurals.widget_daily, daysLeft, w.money(daily))
                    daily != null -> w.count(R.plurals.widget_days_left, daysLeft)
                    else -> w[R.string.widget_nothing_left]
                }, if (negative) colors.negative else colors.text2, weight = FontWeight.Medium)
            }
        }
    }

    private fun WidgetScope.statusWord(status: String) = w[when (status) {
        "negative" -> R.string.widget_status_overspent; "underfunded", "credit" -> R.string.widget_status_needs; "positive" -> R.string.widget_status_on_track
        else -> R.string.widget_status_empty
    }]
}

// --- Envelopes -----------------------------------------------------------------------------------

internal class EnvelopesWidget : UrWidget() {
    @Composable
    override fun Content(scope: WidgetScope): Unit = with(scope) {
        val size = LocalSize.current
        // The nudge only from three rows of cells up (a phone's 4×2 is about 200dp and would keep a
        // single category beside it); rows with their detail line only on a large one.
        val nudge = if (size.height >= 280.dp) data.nudges().firstOrNull() else null
        val large = size.height >= 330.dp
        val choice = if (widgetId != 0) WidgetPrefs(context).envelopes(widgetId) else EnvelopeChoice()
        val room = size.height - 28.dp - 22.dp - 8.dp - (if (nudge != null) 100.dp else 0.dp)
        val count = (room.value / (if (large) 46f else 27f)).toInt().coerceIn(1, if (large) 7 else 6)
        val rows = data.envelopes(choice, count)
        Card(colors, null) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w.month(data.month), w[R.string.widget_unassigned_amount, money(data.readyToAssign) ?: ""].trim(),
                    if (data.readyToAssign < 0) colors.negative else colors.positive, action = open(AppLink.Budget))
                if (nudge != null) { Spacer(GlanceModifier.height(8.dp)); NudgeStrip(scope, nudge) }
                Spacer(GlanceModifier.height(if (large) 8.dp else 7.dp))
                if (rows.isEmpty()) Words(w[R.string.widget_no_categories], colors.muted, lines = 2)
                rows.forEach { c ->
                    if (large) LargeRow(scope, c) else SmallRow(scope, c)
                    Spacer(GlanceModifier.height(if (large) 6.dp else 5.dp))
                }
            }
        }
    }

    @Composable
    private fun SmallRow(s: WidgetScope, c: WidgetCategory) {
        Row(GlanceModifier.fillMaxWidth().clickable(s.open(AppLink.Category(c.id))), verticalAlignment = Alignment.CenterVertically) {
            Column(GlanceModifier.defaultWeight()) {
                Words(s.w.own(c.name), s.colors.text, 13.5.sp, FontWeight.Medium)
                Spacer(GlanceModifier.height(2.dp))
                Bar(s.colors, spentFraction(c), c.status, 3.dp)
            }
            Spacer(GlanceModifier.width(10.dp))
            Pill(s.colors, c.status, s.money(c.available), GlanceModifier.width(82.dp))
        }
    }

    @Composable
    private fun LargeRow(s: WidgetScope, c: WidgetCategory) {
        Column(GlanceModifier.fillMaxWidth().clickable(s.open(AppLink.Category(c.id)))) {
            Row(GlanceModifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(GlanceModifier.defaultWeight()) {
                    Words(s.w.own(c.name), s.colors.text, 14.sp, FontWeight.Medium)
                    detail(s, c)?.let { (text, color) -> Words(text, color, 11.5.sp) }
                }
                Spacer(GlanceModifier.width(10.dp))
                Pill(s.colors, c.status, s.money(c.available), GlanceModifier.width(86.dp))
            }
            Spacer(GlanceModifier.height(3.dp))
            Bar(s.colors, spentFraction(c), c.status, 3.dp)
        }
    }

    private fun detail(s: WidgetScope, c: WidgetCategory) = when {
        c.status == "negative" -> s.w[R.string.widget_overspent] to s.colors.negative
        c.status == "underfunded" && !s.hide -> s.w[R.string.widget_more_needed, s.w.money(c.needed)] to s.colors.warning
        c.status == "underfunded" -> s.w[R.string.widget_status_needs] to s.colors.warning
        !s.hide -> s.data.daily(c, s.today)?.let { s.w[R.string.widget_a_day, s.w.money(it)] to s.colors.muted }
        else -> null
    }
}

private fun spentFraction(c: WidgetCategory): Float = if (c.available < 0) 1f else c.spent.toFloat() / maxOf(c.assigned, c.spent + c.available, 1L)

/** A nudge across a wide widget: its badge, words, its fix and, when switched on, Ask. */
@Composable
internal fun NudgeStrip(s: WidgetScope, nudge: WidgetNudge) {
    val view = NudgeView.of(nudge, s.data, s.w)
    Row(GlanceModifier.fillMaxWidth().cornerRadius(16.dp).background(s.colors.surface2).padding(10.dp)
        .then(view.fixLink?.let { GlanceModifier.clickable(s.open(it)) } ?: GlanceModifier), verticalAlignment = Alignment.Top) {
        Badge(s.colors, view.icon, view.tone, 28.dp)
        Spacer(GlanceModifier.width(10.dp))
        Column(GlanceModifier.defaultWeight()) {
            Words(view.title, s.colors.text, 13.5.sp, FontWeight.Bold, lines = 2)
            view.detail?.let { Words(it, s.colors.text2, 12.sp, lines = 2) }
            Spacer(GlanceModifier.height(5.dp))
            Row {
                if (view.fix != null && view.fixLink != null) Button(s.colors, view.fix, s.open(view.fixLink),
                    kind = if (view.tone == Tone.BRAND) "ask" else "accent")
                if (view.ask != null) {
                    Spacer(GlanceModifier.width(6.dp))
                    Button(s.colors, s.w[R.string.widget_ask], s.open(view.ask), kind = "ask", icon = R.drawable.widget_ic_spark)
                }
            }
        }
    }
}

// --- Unassigned ----------------------------------------------------------------------------------

internal class UnassignedWidget : UrWidget() {
    @Composable
    override fun Content(scope: WidgetScope): Unit = with(scope) {
        val rta = data.readyToAssign
        val green = rta > 0
        val ink = if (green) colors.onSolid else colors.text
        Card(colors, open(AppLink.Unassigned), fill = if (green) colors.positive else colors.surface) {
            Column(GlanceModifier.fillMaxSize()) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(R.drawable.widget_logo, null, 16.dp)
                    Spacer(GlanceModifier.width(6.dp))
                    Words(w[R.string.category_unassigned], if (green) colors.onSolid else colors.text2, 13.sp, FontWeight.Medium)
                }
                Spacer(GlanceModifier.height(8.dp))
                Words(money(rta) ?: w[if (green) R.string.widget_status_to_assign else if (rta < 0) R.string.widget_status_over else R.string.widget_status_assigned],
                    if (rta < 0) colors.negative else ink, 27.sp, FontWeight.Bold)
                Words(w[when { green -> R.string.widget_tap_to_assign; rta < 0 -> R.string.widget_over_assigned; else -> R.string.widget_every_dollar }],
                    if (green) colors.onSolid else colors.muted, lines = 2)
                Spacer(GlanceModifier.defaultWeight())
                if (data.needsCategory > 0) Row(GlanceModifier.cornerRadius(12.dp).background(colors.attention).clickable(open(AppLink.Uncategorized))
                    .padding(horizontal = 9.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(R.drawable.widget_ic_tag, colors.onAttention, 12.dp)
                    Spacer(GlanceModifier.width(5.dp))
                    Words(w.count(R.plurals.widget_need_category, data.needsCategory), colors.onAttention, 11.5.sp, FontWeight.Bold)
                }
            }
        }
    }
}

// --- Quick add -----------------------------------------------------------------------------------

internal class QuickAddWidget : UrWidget() {
    @Composable
    override fun Content(scope: WidgetScope): Unit = with(scope) {
        val wide = LocalSize.current.width >= 230.dp
        if (!wide) {
            val last = data.payees.firstOrNull()
            Card(colors, open(AppLink.NewTransaction())) {
                Column(GlanceModifier.fillMaxSize()) {
                    Header(colors, w[R.string.app_name])
                    Spacer(GlanceModifier.height(8.dp))
                    Box(GlanceModifier.width(46.dp).height(46.dp).cornerRadius(16.dp).background(colors.accent), contentAlignment = Alignment.Center) {
                        Icon(R.drawable.widget_ic_plus, colors.onAccent, 24.dp)
                    }
                    Spacer(GlanceModifier.defaultWeight())
                    Words(w[R.string.transaction_new], colors.text, 15.sp, FontWeight.Bold)
                    if (last != null) Words(w[R.string.widget_quick_last, w.own(last.payee)], colors.muted, 12.sp)
                }
            }
            return
        }
        val chips = data.payees.take(3)
        Card(colors, null) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[R.string.widget_quick_title])
                Spacer(GlanceModifier.height(8.dp))
                Row(GlanceModifier.fillMaxWidth().defaultWeight()) {
                    Chip(scope, w[R.string.widget_quick_new], w[R.string.widget_quick_any_payee], AppLink.NewTransaction(), accent = true, modifier = GlanceModifier.defaultWeight())
                    Spacer(GlanceModifier.width(7.dp))
                    chips.getOrNull(0)?.let { PayeeChip(scope, it, GlanceModifier.defaultWeight()) } ?: Spacer(GlanceModifier.defaultWeight())
                }
                Spacer(GlanceModifier.height(7.dp))
                Row(GlanceModifier.fillMaxWidth().defaultWeight()) {
                    chips.getOrNull(1)?.let { PayeeChip(scope, it, GlanceModifier.defaultWeight()) } ?: Spacer(GlanceModifier.defaultWeight())
                    Spacer(GlanceModifier.width(7.dp))
                    chips.getOrNull(2)?.let { PayeeChip(scope, it, GlanceModifier.defaultWeight()) } ?: Spacer(GlanceModifier.defaultWeight())
                }
            }
        }
    }

    @Composable
    private fun PayeeChip(s: WidgetScope, p: WidgetPayee, modifier: GlanceModifier) {
        val detail = listOfNotNull(p.categoryName?.let(s.w::own), s.money(p.amount)).joinToString(" · ")
        Chip(s, s.w.own(p.payee), detail, AppLink.NewTransaction(p.payee, p.categoryId, p.accountId), accent = false, modifier = modifier)
    }

    @Composable
    private fun Chip(s: WidgetScope, title: String, detail: String, link: AppLink, accent: Boolean, modifier: GlanceModifier) {
        // Only the height fills: the row's weight gives the width, which fillMaxSize would take whole.
        Column(modifier.fillMaxHeight().cornerRadius(12.dp).background(if (accent) s.colors.accent else s.colors.surface2).clickable(s.open(link))
            .padding(horizontal = 10.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Words(title, if (accent) s.colors.onAccent else s.colors.text, 13.sp, FontWeight.Bold)
            if (detail.isNotEmpty()) Words(detail, if (accent) s.colors.onAccent else s.colors.muted, 11.5.sp)
        }
    }
}

// --- Coming up -----------------------------------------------------------------------------------

internal class ComingUpWidget : UrWidget() {
    @Composable
    override fun Content(scope: WidgetScope): Unit = with(scope) {
        val height = LocalSize.current.height
        // A row is two lines of date beside the payee, about 40dp with its gap; the header and padding about 58dp.
        val count = ((height.value - 58f) / 40f).toInt().coerceIn(1, 7)
        val bills = data.upcoming.take(count)
        Card(colors, null) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[R.string.widget_coming_up], w[R.string.widget_next_14_days], action = open(AppLink.Scheduled))
                Spacer(GlanceModifier.height(8.dp))
                if (bills.isEmpty()) Box(GlanceModifier.fillMaxSize().clickable(open(AppLink.Scheduled)), contentAlignment = Alignment.Center) {
                    Words(w[R.string.widget_nothing_due], colors.muted, 13.sp, lines = 2, align = TextAlign.Center)
                }
                bills.forEach { bill ->
                    BillRow(scope, bill)
                    Spacer(GlanceModifier.height(6.dp))
                }
            }
        }
    }

    @Composable
    private fun BillRow(s: WidgetScope, bill: WidgetBill) {
        val link = if (bill.status == "short" && bill.categoryId != null) AppLink.Assign(bill.categoryId, bill.short) else AppLink.Scheduled
        Row(GlanceModifier.fillMaxWidth().clickable(s.open(link)), verticalAlignment = Alignment.CenterVertically) {
            Column(GlanceModifier.width(36.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Words(s.w.weekday(bill.date).uppercase(s.w.locale), s.colors.accent, 9.5.sp, FontWeight.Bold)
                Words(s.w.dayOfMonth(bill.date), s.colors.text, 16.sp, FontWeight.Medium)
            }
            Spacer(GlanceModifier.width(10.dp))
            Words(s.w.own(bill.payee), s.colors.text, 13.5.sp, FontWeight.Medium, modifier = GlanceModifier.defaultWeight())
            Column(horizontalAlignment = Alignment.End) {
                Words(s.money(bill.amount) ?: "", s.colors.text, 13.5.sp, FontWeight.Medium)
                val (status, color) = when (bill.status) {
                    "short" -> (if (s.hide) s.w[R.string.widget_status_needs] else s.w[R.string.widget_short, s.w.money(bill.short)]) to s.colors.warning
                    "funded" -> s.w[R.string.widget_funded] to s.colors.positive
                    "later" -> s.w[R.string.widget_next_month] to s.colors.muted
                    else -> "" to s.colors.muted
                }
                if (status.isNotEmpty()) Words(status, color, 11.sp, FontWeight.Medium)
            }
        }
    }
}

// --- Month ---------------------------------------------------------------------------------------

internal class MonthWidget : UrWidget() {
    private class Chart(val spending: android.graphics.Bitmap, val pace: android.graphics.Bitmap)

    override suspend fun prepare(context: Context, data: WidgetData): Any = Chart(
        PaceChart.spending(data.spendingDays, data.spendingAssigned, data.daysInMonth, 600, 320),
        PaceChart.pace(data.spendingAssigned, data.spendingSpent, 600, 320))

    @Composable
    override fun Content(scope: WidgetScope): Unit = with(scope) {
        val chart = extra as? Chart
        val nudges = data.nudges().take(3)
        Card(colors, open(AppLink.Budget)) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w.month(data.month), w.day(today.toString()))
                Spacer(GlanceModifier.height(8.dp))
                Row(GlanceModifier.fillMaxWidth()) {
                    Total(scope, w[R.string.widget_assigned], money(data.assigned), colors.text, GlanceModifier.defaultWeight())
                    Spacer(GlanceModifier.width(7.dp))
                    // The same spending as the chart's (card payments are moves, not spending), so the two figures agree.
                    Total(scope, w[R.string.widget_spent], money(data.spendingSpent), colors.text, GlanceModifier.defaultWeight())
                    Spacer(GlanceModifier.width(7.dp))
                    Total(scope, w[R.string.widget_available_short], money(data.available), if (data.available < 0) colors.negative else colors.positive, GlanceModifier.defaultWeight())
                }
                Spacer(GlanceModifier.height(10.dp))
                // The chart takes the room the nudges leave.
                if (chart != null) Box(GlanceModifier.fillMaxWidth().defaultWeight()) {
                    Image(ImageProvider(chart.pace), null, GlanceModifier.fillMaxSize(), contentScale = ContentScale.FillBounds, colorFilter = ColorFilter.tint(colors.muted))
                    Image(ImageProvider(chart.spending), w[R.string.widget_chart_description], GlanceModifier.fillMaxSize(), contentScale = ContentScale.FillBounds,
                        colorFilter = ColorFilter.tint(colors.accent))
                }
                Row(GlanceModifier.fillMaxWidth()) {
                    Words(if (hide) w[R.string.widget_spending_plain] else w[R.string.widget_spent_of, w.money(data.spendingSpent), w.money(data.spendingAssigned)],
                        colors.muted, 11.5.sp, modifier = GlanceModifier.defaultWeight())
                    Words(w[R.string.widget_even_pace], colors.muted, 11.5.sp)
                }
                if (chart == null) Spacer(GlanceModifier.defaultWeight())
                Spacer(GlanceModifier.height(8.dp))
                if (nudges.isEmpty()) Words(w[R.string.widget_all_clear_detail], colors.text2, 12.5.sp, lines = 2)
                nudges.forEach { n ->
                    val view = NudgeView.of(n, data, w)
                    Row(GlanceModifier.fillMaxWidth().padding(vertical = 3.dp).then(view.fixLink?.let { GlanceModifier.clickable(open(it)) } ?: GlanceModifier),
                        verticalAlignment = Alignment.CenterVertically) {
                        Icon(R.drawable.widget_ic_dot, colors.tone(view.tone).second, 9.dp)
                        Spacer(GlanceModifier.width(8.dp))
                        Words(view.title, colors.text, 12.5.sp)
                    }
                }
            }
        }
    }

    @Composable
    private fun Total(s: WidgetScope, label: String, amount: String?, color: androidx.glance.unit.ColorProvider, modifier: GlanceModifier) {
        Column(modifier.cornerRadius(12.dp).background(s.colors.surface2).padding(horizontal = 9.dp, vertical = 7.dp)) {
            Words(label, s.colors.muted, 11.sp, FontWeight.Medium)
            Words(amount ?: "—", color, 14.sp, FontWeight.Bold)
        }
    }
}

// --- Needs you -----------------------------------------------------------------------------------

internal class NeedsYouWidget : UrWidget() {
    @Composable
    override fun Content(scope: WidgetScope): Unit = with(scope) {
        val nudge = data.nudges().firstOrNull()
        val wide = LocalSize.current.width >= 230.dp
        if (nudge == null) {
            Card(colors, open(AppLink.Budget)) {
                Column(GlanceModifier.fillMaxSize()) {
                    Header(colors, w[R.string.widget_needs_you])
                    Spacer(GlanceModifier.height(8.dp))
                    Badge(colors, R.drawable.widget_ic_check, Tone.POSITIVE, 34.dp)
                    Spacer(GlanceModifier.height(8.dp))
                    Words(w[R.string.widget_all_clear], colors.text, 15.sp, FontWeight.Bold)
                    Words(w[R.string.widget_all_clear_detail], colors.muted, 12.sp, lines = 3)
                }
            }
            return
        }
        if (wide) {
            Card(colors, null) {
                Column(GlanceModifier.fillMaxSize()) {
                    Header(colors, w[R.string.widget_needs_you])
                    Spacer(GlanceModifier.height(8.dp))
                    NudgeStrip(scope, nudge)
                }
            }
            return
        }
        val view = NudgeView.of(nudge, data, w)
        Card(colors, view.fixLink?.let(::open) ?: open(AppLink.Budget)) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[if (view.tone == Tone.BRAND) R.string.assistant_title else R.string.widget_needs_you], assistant = view.tone == Tone.BRAND)
                Spacer(GlanceModifier.height(8.dp))
                Badge(colors, view.icon, view.tone, 32.dp)
                Spacer(GlanceModifier.height(6.dp))
                Words(view.title, colors.text, 14.sp, FontWeight.Bold, lines = 3)
                Spacer(GlanceModifier.defaultWeight())
                val label = view.fix ?: w[R.string.widget_ask]
                Button(colors, label, null, kind = if (view.tone == Tone.BRAND) "ask" else "accent", modifier = GlanceModifier.fillMaxWidth())
            }
        }
    }
}

// --- The assistant -------------------------------------------------------------------------------

internal class AskWidget : UrWidget() {
    @Composable
    override fun Content(scope: WidgetScope): Unit = with(scope) {
        if (!data.assistant.connected) return SetUpAssistant(scope)
        val prompts = listOf(w[R.string.assistant_prompt_where], w[R.string.assistant_prompt_cover])
        val wide = LocalSize.current.width >= 230.dp
        Card(colors, null) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[R.string.assistant_title], assistant = true)
                Spacer(GlanceModifier.height(8.dp))
                Row(GlanceModifier.fillMaxWidth().defaultWeight()) {
                    Column(GlanceModifier.defaultWeight()) {
                        prompts.take(if (wide) 2 else 1).forEach { prompt ->
                            Box(GlanceModifier.fillMaxWidth().cornerRadius(12.dp).background(colors.surface2).clickable(open(AppLink.Assistant(ask = prompt)))
                                .padding(horizontal = 10.dp, vertical = 8.dp)) { Words(prompt, colors.text, 12.5.sp, FontWeight.Medium, lines = 2) }
                            Spacer(GlanceModifier.height(7.dp))
                        }
                    }
                    Spacer(GlanceModifier.width(7.dp))
                    Column(GlanceModifier.width(if (wide) 76.dp else 60.dp).fillMaxHeight().cornerRadius(12.dp).background(colors.brandSoft)
                        .clickable(open(AppLink.Assistant(receipt = true))).padding(6.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalAlignment = Alignment.CenterHorizontally) {
                        Icon(R.drawable.widget_ic_camera, colors.brandInk, 22.dp)
                        Spacer(GlanceModifier.height(4.dp))
                        Words(w[R.string.widget_read_receipt], colors.brandInk, 11.sp, FontWeight.Bold, lines = 2, align = TextAlign.Center)
                    }
                }
            }
        }
    }
}

internal class AssistantWidget : UrWidget() {
    @Composable
    override fun Content(scope: WidgetScope): Unit = with(scope) {
        val a = data.assistant
        if (!a.connected) return SetUpAssistant(scope)
        when {
            data.settings.waiting && a.waiting > 0 -> Card(colors, open(AppLink.Assistant(thread = a.waitingThread))) {
                Column(GlanceModifier.fillMaxSize()) {
                    Header(colors, w[R.string.assistant_title], assistant = true)
                    Spacer(GlanceModifier.height(10.dp))
                    Words(w.count(R.plurals.widget_changes, a.waiting), colors.text, 22.sp, FontWeight.Bold)
                    Words(w[R.string.widget_waiting_for_you] + (a.waitingTitles.firstOrNull()?.let { " · " + w.own(it) } ?: ""), colors.muted, 12.sp, lines = 2)
                    Spacer(GlanceModifier.defaultWeight())
                    Button(colors, w[R.string.common_review], null, kind = "ask", modifier = GlanceModifier.fillMaxWidth())
                }
            }
            data.settings.weeklyNote && !a.note.isNullOrBlank() -> Card(colors, open(AppLink.Assistant(thread = a.noteThread))) {
                Column(GlanceModifier.fillMaxSize()) {
                    Header(colors, w[R.string.widget_this_week], assistant = true)
                    Spacer(GlanceModifier.height(7.dp))
                    Words(a.note, colors.text, 13.sp, lines = if (LocalSize.current.height >= 200.dp) 8 else 4, modifier = GlanceModifier.defaultWeight())
                    Words(w[R.string.widget_from_assistant], colors.brandInk, 11.5.sp, FontWeight.Medium)
                }
            }
            else -> Card(colors, open(AppLink.Assistant(ask = w[R.string.assistant_prompt_where]))) {
                Column(GlanceModifier.fillMaxSize()) {
                    Header(colors, w[R.string.assistant_title], assistant = true)
                    Spacer(GlanceModifier.height(8.dp))
                    Words(w[R.string.assistant_prompt_where], colors.text, 14.sp, FontWeight.Bold, lines = 3)
                    Spacer(GlanceModifier.defaultWeight())
                    Button(colors, w[R.string.widget_ask], null, kind = "ask", icon = R.drawable.widget_ic_spark, modifier = GlanceModifier.fillMaxWidth())
                }
            }
        }
    }
}

/** The assistant's widgets before an AI service is connected: what it does, and the way to connect one. */
@Composable
private fun SetUpAssistant(s: WidgetScope) {
    Card(s.colors, s.open(AppLink.Assistant())) {
        Column(GlanceModifier.fillMaxSize()) {
            Header(s.colors, s.w[R.string.assistant_title], assistant = true)
            Spacer(GlanceModifier.height(8.dp))
            Words(s.w[R.string.widget_assistant_set_up], s.colors.text2, 12.5.sp, lines = 4, modifier = GlanceModifier.defaultWeight())
            Button(s.colors, s.w[R.string.widget_set_up], null, kind = "ask", modifier = GlanceModifier.fillMaxWidth())
        }
    }
}

// --- Bank messages -------------------------------------------------------------------------------

internal class BankMessagesWidget : UrWidget() {
    @Composable
    override fun Content(scope: WidgetScope): Unit = with(scope) {
        val b = data.bankTexts
        Card(colors, open(AppLink.BankTexts)) {
            Column(GlanceModifier.fillMaxSize()) {
                Header(colors, w[R.string.sms_title])
                Spacer(GlanceModifier.height(8.dp))
                if (b.waiting > 0) {
                    Badge(colors, R.drawable.widget_ic_message, Tone.ACCENT, 32.dp)
                    Spacer(GlanceModifier.height(6.dp))
                    Words(w.count(R.plurals.widget_texts_read, b.waiting), colors.text, 15.sp, FontWeight.Bold)
                    Words(w[R.string.widget_bank_texts_split, b.out.toString(), b.inward.toString()], colors.muted, 12.sp)
                    Spacer(GlanceModifier.defaultWeight())
                    Button(colors, w[R.string.common_review], null, modifier = GlanceModifier.fillMaxWidth())
                } else if (b.reading) {
                    Badge(colors, R.drawable.widget_ic_check, Tone.POSITIVE, 32.dp)
                    Spacer(GlanceModifier.height(6.dp))
                    Words(w[R.string.widget_texts_none], colors.text, 14.sp, FontWeight.Bold, lines = 2)
                    Words(w[R.string.widget_texts_none_detail], colors.muted, 12.sp, lines = 3)
                } else {
                    // Not reading texts (never set up, or the permission was taken back): say what it does.
                    Badge(colors, R.drawable.widget_ic_message, Tone.ACCENT, 32.dp)
                    Spacer(GlanceModifier.height(6.dp))
                    Words(w[R.string.sms_detail], colors.text, 14.sp, FontWeight.Bold, lines = 2)
                    Spacer(GlanceModifier.defaultWeight())
                    Button(colors, w[R.string.widget_set_up], null, kind = "soft", modifier = GlanceModifier.fillMaxWidth())
                }
            }
        }
    }
}

// --- Receivers -----------------------------------------------------------------------------------

/** Forgets a widget's choices when it's removed from the home screen. */
abstract class UrReceiver : GlanceAppWidgetReceiver() {
    override fun onDeleted(context: Context, appWidgetIds: IntArray) {
        super.onDeleted(context, appWidgetIds)
        WidgetPrefs(context).forget(appWidgetIds)
    }
    override fun onEnabled(context: Context) {
        super.onEnabled(context)
        WidgetRefresher.request(context, 0)
        WidgetWorker.schedule(context)
    }
}

class LeftToSpendReceiver : UrReceiver() { override val glanceAppWidget: GlanceAppWidget = LeftToSpendWidget() }
class EnvelopesReceiver : UrReceiver() { override val glanceAppWidget: GlanceAppWidget = EnvelopesWidget() }
class UnassignedReceiver : UrReceiver() { override val glanceAppWidget: GlanceAppWidget = UnassignedWidget() }
class QuickAddReceiver : UrReceiver() { override val glanceAppWidget: GlanceAppWidget = QuickAddWidget() }
class ComingUpReceiver : UrReceiver() { override val glanceAppWidget: GlanceAppWidget = ComingUpWidget() }
class MonthReceiver : UrReceiver() { override val glanceAppWidget: GlanceAppWidget = MonthWidget() }
class NeedsYouReceiver : UrReceiver() { override val glanceAppWidget: GlanceAppWidget = NeedsYouWidget() }
class AskReceiver : UrReceiver() { override val glanceAppWidget: GlanceAppWidget = AskWidget() }
class AssistantReceiver : UrReceiver() { override val glanceAppWidget: GlanceAppWidget = AssistantWidget() }
class BankMessagesReceiver : UrReceiver() { override val glanceAppWidget: GlanceAppWidget = BankMessagesWidget() }
