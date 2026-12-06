package app.urbudget.nativeapp.widgets

import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.Path
import android.net.Uri
import androidx.annotation.DrawableRes
import androidx.annotation.PluralsRes
import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.ColorFilter
import androidx.glance.GlanceModifier
import androidx.glance.GlanceTheme
import androidx.glance.Image
import androidx.glance.ImageProvider
import androidx.glance.action.Action
import androidx.glance.action.clickable
import androidx.glance.appwidget.LinearProgressIndicator
import androidx.glance.appwidget.action.actionStartActivity
import androidx.glance.appwidget.appWidgetBackground
import androidx.glance.appwidget.cornerRadius
import androidx.glance.background
import androidx.glance.color.ColorProvider
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.Column
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.fillMaxWidth
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.layout.size
import androidx.glance.layout.width
import androidx.glance.text.FontWeight
import androidx.glance.text.Text
import androidx.glance.text.TextAlign
import androidx.glance.text.TextStyle
import androidx.glance.unit.ColorProvider
import app.urbudget.nativeapp.MainActivity
import app.urbudget.nativeapp.R
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.TextStyle as DayStyle
import java.util.Locale

/**
 * The widgets' words in the app's language, which may not be the phone's: the file says which,
 * and these resources follow it. Amounts are kept left to right as a whole inside Arabic.
 */
internal class WidgetWords(context: Context, val language: String, private val format: WidgetFormat) {
    val locale: Locale = if (language == "ar") Locale.forLanguageTag("ar-u-nu-latn") else Locale.ENGLISH
    private val resources = context.createConfigurationContext(Configuration(context.resources.configuration).apply { setLocale(locale); setLayoutDirection(locale) }).resources
    val rtl = language == "ar"
    /** What goes between names in a list: Arabic's own comma there. */
    val comma = if (rtl) "، " else ", "

    operator fun get(@StringRes id: Int, vararg args: Any): String = if (args.isEmpty()) resources.getString(id) else resources.getString(id, *args)
    /** A counted phrase; the count is written in Western digits, as everywhere in the app. */
    fun count(@PluralsRes id: Int, count: Int, vararg more: Any): String = resources.getQuantityString(id, count, count.toString(), *more)

    private fun ltr(text: String) = if (rtl) "\u2066$text\u2069" else text
    fun money(cents: Long, plus: Boolean = false): String = ltr(format.money(cents, plus))
    fun whole(cents: Long): String = ltr(format.whole(cents))
    /** "Sun 20 Dec": a bill's or a nudge's day, in the app's language. */
    fun day(iso: String): String = runCatching { LocalDate.parse(iso).format(DateTimeFormatter.ofPattern("EEE d MMM", locale)) }.getOrDefault(iso)
    fun weekday(iso: String): String = runCatching { LocalDate.parse(iso).dayOfWeek.getDisplayName(DayStyle.SHORT, locale) }.getOrDefault("")
    fun dayOfMonth(iso: String): String = iso.takeLast(2).trimStart('0')
    fun month(month: String): String = runCatching { java.time.YearMonth.parse(month).format(DateTimeFormatter.ofPattern("LLLL", locale)) }.getOrDefault(month)
    /** A name the person wrote, kept in its own direction inside Arabic. */
    fun own(text: String): String = if (rtl && text.any { Character.getDirectionality(it) == Character.DIRECTIONALITY_LEFT_TO_RIGHT }) "\u2068$text\u2069" else text
}

/** The widgets' colours: UrBudget's own (ui/Theme.kt) in light and dark, or the wallpaper's where status colours don't decide. */
internal class WidgetColors(
    val surface: ColorProvider, val surface2: ColorProvider, val text: ColorProvider, val text2: ColorProvider, val muted: ColorProvider,
    val accent: ColorProvider, val accentSoft: ColorProvider, val onAccent: ColorProvider,
    val positive: ColorProvider, val positiveSoft: ColorProvider, val negative: ColorProvider, val negativeSoft: ColorProvider,
    val warning: ColorProvider, val warningSoft: ColorProvider, val attention: ColorProvider, val onAttention: ColorProvider,
    val zero: ColorProvider, val onSolid: ColorProvider, val brand: ColorProvider, val brandSoft: ColorProvider, val brandInk: ColorProvider,
) {
    /** The Available pill's fill and words for a category's status, as Budget draws it. */
    fun pill(status: String): Pair<ColorProvider, ColorProvider> = when (status) {
        "positive" -> positive to onSolid
        "negative" -> negative to onSolid
        "underfunded", "credit" -> warning to onSolid
        else -> zero to muted
    }
    /** The colour of a category's amount in words. */
    fun ink(status: String): ColorProvider = when (status) {
        "positive" -> positive; "negative" -> negative; "underfunded", "credit" -> warning; else -> text
    }
    fun tone(tone: Tone): Pair<ColorProvider, ColorProvider> = when (tone) {
        Tone.NEGATIVE -> negativeSoft to negative
        Tone.WARNING -> warningSoft to warning
        Tone.ATTENTION -> attention to onAttention
        Tone.ACCENT -> accentSoft to accent
        Tone.BRAND -> brandSoft to brandInk
        Tone.POSITIVE -> positiveSoft to positive
    }

    companion object {
        private fun c(day: Long, night: Long) = ColorProvider(day = Color(day), night = Color(night))
        private val status = mapOf(
            "positive" to c(0xFF197A35, 0xFF56C67F), "positiveSoft" to c(0xFFE6F6EB, 0xFF15301F),
            "negative" to c(0xFFCC2229, 0xFFFF8077), "negativeSoft" to c(0xFFFFEBEA, 0xFF3B1D1B),
            "warning" to c(0xFFAD4F00, 0xFFE2B44A), "warningSoft" to c(0xFFFFF1DF, 0xFF392E13),
            "attention" to c(0xFFFFCC00, 0xFFE2B44A), "onAttention" to c(0xFF1D1D1F, 0xFF14161A),
            "zero" to c(0xFFE9E9EE, 0xFF252A3C), "onSolid" to c(0xFFFFFFFF, 0xFF0C0E18),
            "brand" to c(0xFF6D4AE8, 0xFF7C5CF0), "brandSoft" to c(0xFFEFEBFD, 0xFF241D45), "brandInk" to c(0xFF5B3BD6, 0xFFA88FFF),
        )

        fun urbudget() = WidgetColors(
            surface = c(0xFFFFFFFF, 0xFF171A28), surface2 = c(0xFFF2F2F7, 0xFF1D2133), text = c(0xFF1D1D1F, 0xFFE5E8EC),
            text2 = c(0xFF4B4B52, 0xFFB7BBCC), muted = c(0xFF65656C, 0xFF8C91A7),
            accent = c(0xFF0068DA, 0xFF5B93FF), accentSoft = c(0xFFE8F1FE, 0xFF1B2944), onAccent = c(0xFFFFFFFF, 0xFF0C0E18),
            positive = status.getValue("positive"), positiveSoft = status.getValue("positiveSoft"), negative = status.getValue("negative"),
            negativeSoft = status.getValue("negativeSoft"), warning = status.getValue("warning"), warningSoft = status.getValue("warningSoft"),
            attention = status.getValue("attention"), onAttention = status.getValue("onAttention"), zero = status.getValue("zero"),
            onSolid = status.getValue("onSolid"), brand = status.getValue("brand"), brandSoft = status.getValue("brandSoft"), brandInk = status.getValue("brandInk"),
        )

        /** The wallpaper's colours (Android 12 and later) for surfaces, words and the accent; green, amber and red stay UrBudget's. */
        @Composable
        fun wallpaper(): WidgetColors {
            val m = GlanceTheme.colors
            val own = urbudget()
            return WidgetColors(
                surface = m.widgetBackground, surface2 = m.secondaryContainer, text = m.onSurface, text2 = m.onSurfaceVariant, muted = m.onSurfaceVariant,
                accent = m.primary, accentSoft = m.primaryContainer, onAccent = m.onPrimary,
                positive = own.positive, positiveSoft = own.positiveSoft, negative = own.negative, negativeSoft = own.negativeSoft,
                warning = own.warning, warningSoft = own.warningSoft, attention = own.attention, onAttention = own.onAttention,
                zero = m.surfaceVariant, onSolid = own.onSolid, brand = own.brand, brandSoft = own.brandSoft, brandInk = own.brandInk,
            )
        }
    }
}

internal enum class Tone { NEGATIVE, WARNING, ATTENTION, ACCENT, BRAND, POSITIVE }

/** Opens the app at [link] (WidgetLinks.kt), on top of whatever it has open. */
internal fun openAction(context: Context, link: AppLink): Action = actionStartActivity(
    Intent(Intent.ACTION_VIEW, Uri.parse(link.keyed(context).uri()), context, MainActivity::class.java)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP))

/** A widget's card: its fill, rounded corners and padding; a tap anywhere opens [action]. */
@Composable
internal fun Card(colors: WidgetColors, action: Action?, fill: ColorProvider = colors.surface, padding: Dp = 14.dp, content: @Composable () -> Unit) {
    Box(GlanceModifier.fillMaxSize().appWidgetBackground().cornerRadius(24.dp).background(fill)
        .then(if (action != null) GlanceModifier.clickable(action) else GlanceModifier).padding(padding)) { content() }
}

@Composable
internal fun Icon(@DrawableRes icon: Int, tint: ColorProvider?, size: Dp, modifier: GlanceModifier = GlanceModifier) {
    Image(ImageProvider(icon), null, modifier.size(size), colorFilter = tint?.let { ColorFilter.tint(it) })
}

/** A widget's first line: UrBudget's mark (or the assistant's sparkles), what it is, and something at its end. */
@Composable
internal fun Header(colors: WidgetColors, title: String, trailing: String? = null, trailingColor: ColorProvider? = null, assistant: Boolean = false,
                    action: Action? = null) {
    Row(GlanceModifier.fillMaxWidth().then(if (action != null) GlanceModifier.clickable(action) else GlanceModifier), verticalAlignment = Alignment.CenterVertically) {
        if (assistant) Icon(R.drawable.widget_ic_spark, colors.brandInk, 15.dp) else Icon(R.drawable.widget_logo, null, 16.dp)
        Spacer(GlanceModifier.width(6.dp))
        Text(title, GlanceModifier.defaultWeight(), style = TextStyle(color = colors.text2, fontSize = 13.sp, fontWeight = FontWeight.Medium), maxLines = 1)
        if (trailing != null) Text(trailing, style = TextStyle(color = trailingColor ?: colors.muted, fontSize = 12.5.sp, fontWeight = FontWeight.Medium), maxLines = 1)
    }
}

/** The Available pill: the status's colour, its amount, or no amount when figures are hidden. */
@Composable
internal fun Pill(colors: WidgetColors, status: String, text: String?, modifier: GlanceModifier = GlanceModifier) {
    val (fill, ink) = colors.pill(status)
    Box(modifier.cornerRadius(9.dp).background(fill).padding(horizontal = 8.dp, vertical = 2.dp), contentAlignment = Alignment.CenterEnd) {
        Text(text ?: "  ", style = TextStyle(color = ink, fontSize = 12.5.sp, fontWeight = FontWeight.Bold), maxLines = 1)
    }
}

@Composable
internal fun Bar(colors: WidgetColors, fraction: Float, status: String, height: Dp = 4.dp) {
    // A category spent to nothing has no green left to show: its bar is grey.
    val tint = when (status) { "negative" -> colors.negative; "underfunded", "credit" -> colors.warning; "positive" -> colors.positive; else -> colors.muted }
    LinearProgressIndicator(fraction.coerceIn(0f, 1f), GlanceModifier.fillMaxWidth().height(height).cornerRadius(height / 2), color = tint, backgroundColor = colors.zero)
}

/** A rounded button-like label: the widget's tap target made visible. */
@Composable
internal fun Button(colors: WidgetColors, text: String, action: Action?, kind: String = "accent", modifier: GlanceModifier = GlanceModifier, icon: Int? = null) {
    val (fill, ink) = when (kind) {
        "ask" -> colors.brandSoft to colors.brandInk
        "soft" -> colors.accentSoft to colors.accent
        else -> colors.accent to colors.onAccent
    }
    Row(modifier.cornerRadius(14.dp).background(fill).then(if (action != null) GlanceModifier.clickable(action) else GlanceModifier)
        .padding(horizontal = 12.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalAlignment = Alignment.CenterHorizontally) {
        if (icon != null) { Icon(icon, ink, 13.dp); Spacer(GlanceModifier.width(4.dp)) }
        Text(text, style = TextStyle(color = ink, fontSize = 13.sp, fontWeight = FontWeight.Bold), maxLines = 1)
    }
}

/** A round badge holding an icon, in a nudge's tone. */
@Composable
internal fun Badge(colors: WidgetColors, @DrawableRes icon: Int, tone: Tone, size: Dp = 30.dp) {
    val (fill, ink) = colors.tone(tone)
    Box(GlanceModifier.size(size).cornerRadius(size / 2).background(fill), contentAlignment = Alignment.Center) { Icon(icon, ink, size * 0.55f) }
}

@Composable
internal fun Words(text: String, color: ColorProvider, size: TextUnit = 12.5.sp, weight: FontWeight = FontWeight.Normal, lines: Int = 1,
                   modifier: GlanceModifier = GlanceModifier, align: TextAlign? = null) {
    Text(text, modifier, style = TextStyle(color = color, fontSize = size, fontWeight = weight, textAlign = align), maxLines = lines)
}

/** A widget's state when there's nothing to show yet: no budget, or a snapshot from another month. */
@Composable
internal fun OpenApp(context: Context, colors: WidgetColors, words: WidgetWords?, message: Int) {
    val w = words
    Card(colors, openAction(context, AppLink.Budget)) {
        Column(GlanceModifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically, horizontalAlignment = Alignment.CenterHorizontally) {
            Icon(R.drawable.widget_logo, null, 28.dp)
            Spacer(GlanceModifier.height(8.dp))
            Words(w?.get(message) ?: context.getString(message), colors.text2, 13.sp, FontWeight.Medium, lines = 3, align = TextAlign.Center)
        }
    }
}

/** What a nudge says and where its buttons lead (docs/plans/2026-12-02-widgets.md §1). */
internal class NudgeView(val icon: Int, val tone: Tone, val title: String, val detail: String?, val fix: String?, val fixLink: AppLink?, val ask: AppLink?) {
    companion object {
        fun of(n: WidgetNudge, data: WidgetData, w: WidgetWords): NudgeView {
            val hide = data.settings.noAmounts
            fun m(cents: Long?) = w.money(cents ?: 0)
            val name = n.name?.let(w::own).orEmpty()
            val ask = { prompt: String -> if (data.askable(n)) AppLink.Assistant(ask = prompt) else null }
            return when (n.kind) {
                "overAssigned" -> NudgeView(R.drawable.widget_ic_alert, Tone.NEGATIVE, w[R.string.widget_nudge_over_assigned],
                    if (hide) null else w[R.string.widget_nudge_over_assigned_detail, m(n.amount)], w[R.string.widget_fix_it], AppLink.Unassigned,
                    ask(w[R.string.widget_ask_over_assigned]))
                "overspent" -> NudgeView(R.drawable.widget_ic_alert, Tone.NEGATIVE,
                    if (hide) w[R.string.widget_nudge_overspent_plain, name] else w[R.string.widget_nudge_overspent, name, m(n.amount)],
                    w[if (n.coverable) R.string.widget_nudge_overspent_cover else R.string.widget_nudge_overspent_move],
                    w[R.string.widget_cover_it], n.categoryId?.let { AppLink.Cover(it, n.amount) }, ask(w[R.string.widget_ask_cover, name]))
                "billShort" -> NudgeView(R.drawable.widget_ic_calendar, Tone.WARNING,
                    w[R.string.widget_nudge_bill, w.own(n.payee.orEmpty()), w.day(n.date.orEmpty())],
                    if (hide) w[R.string.widget_nudge_bill_plain] else w[R.string.widget_nudge_bill_short, m(n.amount)],
                    if (hide) w[R.string.widget_assign] else w[R.string.widget_assign_amount, m(n.amount)],
                    n.categoryId?.let { AppLink.Assign(it, n.amount) } ?: AppLink.Scheduled,
                    ask(w[R.string.widget_ask_bill, w.own(n.payee.orEmpty()), w.day(n.date.orEmpty())]))
                "needsCategory" -> NudgeView(R.drawable.widget_ic_tag, Tone.ATTENTION, w.count(R.plurals.widget_nudge_needs_category, n.count ?: 0),
                    n.payees.takeIf { it.isNotEmpty() }?.let { payees ->
                        val more = (n.count ?: 0) - payees.size
                        val names = payees.joinToString(w.comma) { w.own(it) }
                        if (more > 0) w.count(R.plurals.widget_and_more, more, names) else names
                    }, w[R.string.widget_categorize], AppLink.Uncategorized, null)
                "runningOut" -> NudgeView(R.drawable.widget_ic_gauge, Tone.ACCENT, w[R.string.widget_nudge_running_out, name, w.day(n.date.orEmpty())],
                    if (hide || n.pace == null) null else w[R.string.widget_nudge_running_out_detail, m(n.pace), m(n.daily)],
                    w[R.string.widget_see_category], n.categoryId?.let(AppLink::Category), ask(w[R.string.widget_ask_last, name]))
                "newMonth" -> NudgeView(R.drawable.widget_ic_check, Tone.POSITIVE,
                    if (hide) w[R.string.widget_nudge_new_month_plain] else w[R.string.widget_nudge_new_month, m(n.amount)],
                    w[R.string.widget_nudge_new_month_detail, w.month(n.date.orEmpty().take(7))], w[R.string.widget_assign], AppLink.Unassigned, null)
                "bankTexts" -> NudgeView(R.drawable.widget_ic_message, Tone.ACCENT, w.count(R.plurals.widget_nudge_bank_texts, n.count ?: 0),
                    w[R.string.widget_bank_texts_split, n.out.toString(), n.inward.toString()], w[R.string.common_review], AppLink.BankTexts, null)
                "assistantWaiting" -> NudgeView(R.drawable.widget_ic_spark, Tone.BRAND, w.count(R.plurals.widget_nudge_waiting, n.count ?: 0),
                    n.payees.takeIf { it.isNotEmpty() }?.joinToString(w.comma), w[R.string.common_review],
                    AppLink.Assistant(thread = n.threadId), null)
                "weeklyNote" -> NudgeView(R.drawable.widget_ic_spark, Tone.BRAND, w[R.string.widget_this_week], n.text, w[R.string.widget_ask_more],
                    AppLink.Assistant(thread = n.threadId), null)
                else -> NudgeView(R.drawable.widget_ic_check, Tone.POSITIVE, w[R.string.widget_all_clear], null, null, AppLink.Budget, null)
            }
        }
    }
}

/**
 * Month's chart as two pictures to lay one over the other: the spending line with its fill, and
 * the even pace with the axis. Each is drawn in white and tinted by the widget, so it follows
 * light and dark like the rest. Line widths follow the bitmap's width, since the widget stretches
 * it to whatever height its other rows leave.
 */
internal object PaceChart {
    fun spending(days: List<Long>, assigned: Long, daysInMonth: Int, width: Int, height: Int): Bitmap = draw(width, height) { canvas, x, y ->
        if (days.isEmpty()) return@draw
        val top = maxOf(assigned, days.maxOrNull() ?: 0L, 1L)
        val path = Path().apply { moveTo(x(0f), y(0f, top)) }
        days.forEachIndexed { index, total -> path.lineTo(x((index + 1).toFloat() / daysInMonth), y(total.toFloat(), top)) }
        val area = Path(path).apply { lineTo(x(days.size.toFloat() / daysInMonth), y(0f, top)); close() }
        canvas.drawPath(area, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = android.graphics.Color.argb(46, 255, 255, 255); style = Paint.Style.FILL })
        canvas.drawPath(path, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = android.graphics.Color.WHITE; style = Paint.Style.STROKE; strokeWidth = width / 160f; strokeJoin = Paint.Join.ROUND; strokeCap = Paint.Cap.ROUND })
        val endX = x(days.size.toFloat() / daysInMonth); val endY = y(days.last().toFloat(), top)
        canvas.drawCircle(endX, endY, width / 95f, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = android.graphics.Color.WHITE })
    }

    fun pace(assigned: Long, spent: Long, width: Int, height: Int): Bitmap = draw(width, height) { canvas, x, y ->
        val top = maxOf(assigned, spent, 1L)
        val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = android.graphics.Color.WHITE; style = Paint.Style.STROKE; strokeWidth = width / 300f }
        canvas.drawLine(x(0f), y(0f, top), x(1f), y(0f, top), line)
        canvas.drawLine(x(0f), y(0f, top), x(1f), y(assigned.toFloat(), top),
            Paint(line).apply { strokeWidth = width / 260f; pathEffect = DashPathEffect(floatArrayOf(width / 60f, width / 75f), 0f) })
    }

    private fun draw(width: Int, height: Int, paint: (Canvas, (Float) -> Float, (Float, Long) -> Float) -> Unit): Bitmap {
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        val margin = width / 50f
        val x = { f: Float -> margin + f * (width - 2 * margin) }
        val y = { v: Float, top: Long -> height - margin - v / top * (height - 2 * margin) }
        paint(Canvas(bitmap), x, y)
        return bitmap
    }
}
