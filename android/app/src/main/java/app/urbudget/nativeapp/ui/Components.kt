package app.urbudget.nativeapp.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.zIndex
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.json.JSONArray
import org.json.JSONObject
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.MonthLimits
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.EngineCodes
import java.time.Instant
import java.time.LocalDate
import java.time.YearMonth
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import app.urbudget.nativeapp.FormTours
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import androidx.compose.ui.res.stringResource
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight

internal fun JSONObject.rows(key: String): List<JSONObject> = optJSONArray(key)?.let { a ->
    (0 until a.length()).mapNotNull { a.optJSONObject(it) }
}.orEmpty()
internal fun JSONObject.copyJson() = JSONObject(toString())
internal fun JSONObject.text(key: String, fallback: String = "") = if (isNull(key)) fallback else optString(key, fallback)
internal fun JSONObject.row(key: String, id: String) = rows(key).firstOrNull { it.text("id") == id }
internal fun money(value: Long, currency: String) = Money.format(value, currency)
internal fun amountText(value: Long) = Money.editable(value)
internal fun amountValue(value: String) = Money.parse(value)
/** "October 2026": month names and their order follow the interface's language (Money.monthYear), digits stay Western. */
internal fun monthLabel(month: String) = runCatching { Money.monthYear(YearMonth.parse(month)) }.getOrDefault(month)
/** "Oct 2026", as the phone's month header shows it. */
internal fun shortMonthLabel(month: String) = runCatching { Money.monthYear(YearMonth.parse(month), short = true) }.getOrDefault(month)
/** A month on its own, as the month picker's buttons show it: "Oct" (its standalone form, "май" not "мая"). */
internal fun shortMonthName(month: YearMonth): String = Money.monthName(month, short = true)
internal fun jsonArray(values: List<JSONObject>) = JSONArray().apply { values.forEach { put(it) } }
internal val flagColors = listOf("red", "orange", "yellow", "green", "blue", "purple")
/** A flag's default name, until the budget names it. */
internal fun flagDefaultName(color: String): String = when (color) {
    "red" -> Words[R.string.flag_red]; "orange" -> Words[R.string.flag_orange]; "yellow" -> Words[R.string.flag_yellow]
    "green" -> Words[R.string.flag_green]; "blue" -> Words[R.string.flag_blue]; "purple" -> Words[R.string.flag_purple]
    else -> color.replaceFirstChar(Char::uppercase)
}
internal fun flagChoices(budget: JSONObject) = flagColors.map { color ->
    color to (budget.optJSONObject("flagNames")?.text(color)?.takeIf(String::isNotBlank) ?: flagDefaultName(color))
}

/** A form must not apply the full record it opened over changes arriving from sync. */
internal fun requireCurrentBudget(opened: JSONObject, vm: BudgetViewModel) {
    require(opened === vm.state.value.budget) { Words[R.string.error_editor_budget_changed] }
}
internal fun withCurrentBudget(opened: JSONObject, vm: BudgetViewModel, action: () -> Unit) {
    runCatching { requireCurrentBudget(opened, vm); action() }.onFailure { vm.notifyError(it.message ?: Words[R.string.error_reopen_editor]) }
}

/** Stop obsolete preview work when its inputs change or its form closes. */
internal class PreviewJobs {
    private val jobs = mutableListOf<Job>()
    private var closed = false
    fun track(job: Job) { if (closed) job.cancel() else { jobs.removeAll { it.isCompleted }; jobs.add(job) } }
    fun cancel() { closed = true; jobs.forEach { it.cancel() }; jobs.clear() }
}
@Composable
internal fun rememberPreviewJobs(vararg keys: Any?): PreviewJobs {
    val requests = remember(*keys) { PreviewJobs() }
    DisposableEffect(requests) { onDispose(requests::cancel) }
    return requests
}

/** What a figure says, rolling up into place when it changes (a new period, an amount being typed), the old one rising away. */
@Composable
internal fun <T> Rolling(target: T, modifier: Modifier = Modifier, align: Alignment = Alignment.CenterStart, content: @Composable (T) -> Unit) {
    AnimatedContent(target, modifier, transitionSpec = {
        (fadeIn(tween(220, delayMillis = 50)) + slideInVertically(tween(300, easing = FastOutSlowInEasing)) { it / 2 }) togetherWith
            (fadeOut(tween(130)) + slideOutVertically(tween(220, easing = FastOutSlowInEasing)) { -it / 2 }) using SizeTransform(clip = false)
    }, contentAlignment = align, label = "rolling") { content(it) }
}

/** A heading over a group of cards: 20sp bold, with an optional total or button at the end. */
@Composable
internal fun SectionTitle(title: String, subtitle: String? = null, action: (@Composable () -> Unit)? = null) {
    Row(Modifier.fillMaxWidth().padding(top = 10.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleLarge, color = ur.text)
            subtitle?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = ur.muted) }
        }
        action?.invoke()
    }
}

/**
 * "Oct 2026 ⌄": tapping opens a sheet of months, as YNAB's month header does. It names [shown], the month
 * of the figures under it, which is [month] unless the page is still on the month it's leaving (Budget).
 */
@Composable
internal fun MonthSelector(month: String, onChange: (String) -> Unit, shown: String = month, style: TextStyle = MaterialTheme.typography.titleLarge) {
    var picking by remember { mutableStateOf(false) }
    // Abbreviated on screen ("Dec 2026"); read out in full.
    val full = monthLabel(shown)
    Row(Modifier.clip(RoundedCornerShape(12.dp)).clickable { picking = true }.semantics { contentDescription = full }.padding(horizontal = 10.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically) {
        // The next month slides in from the side its arrow is on (mirrored in Arabic); its name is the one
        // drawn from the first frame, in the same frame as its figures.
        SlidingLabel(shortMonthLabel(shown), shown, style = style)
        Icon(Icons.Outlined.KeyboardArrowDown, stringResource(R.string.month_choose), Modifier.padding(start = 2.dp), tint = ur.text)
    }
    if (picking) MonthPickerSheet(month, { onChange(it); picking = false }) { picking = false }
}

/**
 * A year of months, opened on [month]'s year with [month] marked. Months [limits] leaves out are
 * drawn faded and can't be picked, and the arrows don't go to a year without one to pick (Request 65).
 */
@Composable
internal fun MonthPickerSheet(month: String, onPick: (String) -> Unit, limits: MonthLimits = MonthLimits(), onDismiss: () -> Unit) {
    val now = remember { YearMonth.now() }
    val current = remember(month) { MonthLimits.parse(month) }
    var year by remember(month) { mutableIntStateOf(limits.openingYear(month, now)) }
    UrSheet(onDismiss) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton({ year-- }, enabled = limits.allowsYear(year - 1)) {
                Icon(Icons.AutoMirrored.Outlined.KeyboardArrowLeft, stringResource(R.string.month_previous_year), tint = if (limits.allowsYear(year - 1)) ur.text else ur.muted.copy(alpha = .4f))
            }
            Text("$year", Modifier.weight(1f), style = MaterialTheme.typography.titleLarge, color = ur.text, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
            IconButton({ year++ }, enabled = limits.allowsYear(year + 1)) {
                Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, stringResource(R.string.month_next_year), tint = if (limits.allowsYear(year + 1)) ur.text else ur.muted.copy(alpha = .4f))
            }
        }
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            (1..12).chunked(4).forEach { row ->
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    row.forEach { m ->
                        val value = YearMonth.of(year, m)
                        val chosen = value == current
                        val allowed = limits.allows(value)
                        // Each says its whole name ("January 2027") and whether it's the one chosen.
                        Box(Modifier.weight(1f).height(48.dp).clip(RoundedCornerShape(14.dp))
                            .background(if (chosen) ur.accent else if (value == now && allowed) ur.accentSoft else ur.surface2)
                            .clickable(enabled = allowed) { onPick(value.toString()) }.semantics { selected = chosen }, contentAlignment = Alignment.Center) {
                            Text(shortMonthName(value), Modifier.semantics { contentDescription = monthLabel(value.toString()) }, fontWeight = FontWeight.SemiBold,
                                color = when {
                                    chosen -> MaterialTheme.colorScheme.onPrimary
                                    !allowed -> ur.muted.copy(alpha = .45f)
                                    value == now -> ur.accent
                                    else -> ur.text
                                })
                        }
                    }
                }
            }
            if (current != now && limits.allows(now)) TextButton({ onPick(now.toString()) }, Modifier.align(Alignment.CenterHorizontally)) { Text(stringResource(R.string.month_go_to_current)) }
        }
    }
}

/**
 * A form rises from the bottom as a sheet over the dimmed page, with Cancel and its action in a
 * header so they stay in reach above the keyboard.
 */
@Composable
internal fun FormDialog(title: String, onDismiss: () -> Unit, confirm: String = stringResource(R.string.common_save), onConfirm: (() -> Unit)? = null,
                        enabled: Boolean = true, tour: FormTour? = null, /** Whether the app's messages also show over this form's foot: one that saves something, with Undo, while it stays open. */ messages: Boolean = false,
                        content: @Composable ColumnScope.() -> Unit) {
    UrSheet(onDismiss, holdsTour = tour != null) {
        if (tour == null) {
            SheetHeader(title, onDismiss, if (onConfirm == null) null else confirm, onConfirm, enabled)
            Box(Modifier.fillMaxWidth().weight(1f, fill = false)) {
                Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 18.dp).padding(bottom = 20.dp),
                    verticalArrangement = Arrangement.spacedBy(14.dp), content = content)
                if (messages) LocalToasts.current?.let { ToastHost(it, Modifier.align(Alignment.BottomCenter).padding(horizontal = 12.dp, vertical = 10.dp)) }
            }
        } else {
            // A form with a tour (FormTourFrame): its ? beside the title, and the tour drawn over the whole sheet.
            val scroll = rememberScrollState()
            FormTourFrame(tour, Modifier.fillMaxWidth(), scroll) {
                Column {
                    SheetHeader(title, onDismiss, if (onConfirm == null) null else confirm, onConfirm, enabled, help = tour)
                    Column(Modifier.fillMaxWidth().weight(1f, fill = false).tourTarget(FormTours.VIEW).verticalScroll(scroll).padding(horizontal = 18.dp).padding(bottom = 20.dp),
                        verticalArrangement = Arrangement.spacedBy(14.dp), content = content)
                }
            }
        }
    }
}

/** Fixed viewport keeps arbitrarily long editors virtualized without nested scrolling. */
@Composable
internal fun LazyFormDialog(title: String, onDismiss: () -> Unit, confirm: String = stringResource(R.string.common_save), onConfirm: (() -> Unit)? = null,
                            enabled: Boolean = true, content: LazyListScope.() -> Unit) {
    val height = screenHeight()
    UrSheet(onDismiss) {
        SheetHeader(title, onDismiss, if (onConfirm == null) null else confirm, onConfirm, enabled)
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = height * .8f).testTag("lazy-form:$title"),
            contentPadding = PaddingValues(start = 18.dp, end = 18.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp), content = content)
    }
}

/** `ltr`: what is typed reads left to right whatever the interface's direction (a date or an amount the person writes out). */
@Composable
internal fun Field(value: String, onChange: (String) -> Unit, label: String, numeric: Boolean = false, lines: Int = 1, ltr: Boolean = false, modifier: Modifier = Modifier,
                   /** An example of what to type, while the field is empty and typed in. */ placeholder: String? = null) {
    val style = if (numeric) LocalTextStyle.current.merge(Tabular) else LocalTextStyle.current
    TextField(value, onChange, label = { Text(label) }, placeholder = placeholder?.let { { Text(it, color = ur.muted) } }, modifier = modifier.fillMaxWidth(), singleLine = lines == 1, maxLines = lines,
        minLines = if (lines > 1) 2 else 1, shape = RoundedCornerShape(12.dp), colors = fieldColors(),
        textStyle = if (ltr) style.copy(textDirection = androidx.compose.ui.text.style.TextDirection.Ltr) else style,
        keyboardOptions = KeyboardOptions(keyboardType = if (numeric) KeyboardType.Decimal else KeyboardType.Text))
}

/**
 * A free text field in the app's filled style, for secrets, chat and other inputs Field doesn't cover.
 * A [placeholder] stands in the field until something is typed, where a [label] stays over what's typed.
 */
@Composable
internal fun FilledField(value: String, onValueChange: (String) -> Unit, modifier: Modifier = Modifier, label: (@Composable () -> Unit)? = null,
                         visualTransformation: androidx.compose.ui.text.input.VisualTransformation = androidx.compose.ui.text.input.VisualTransformation.None,
                         singleLine: Boolean = false, maxLines: Int = if (singleLine) 1 else Int.MAX_VALUE, placeholder: (@Composable () -> Unit)? = null,
                         keyboardOptions: KeyboardOptions = KeyboardOptions.Default) {
    TextField(value, onValueChange, modifier, label = label, placeholder = placeholder, keyboardOptions = keyboardOptions, visualTransformation = visualTransformation, singleLine = singleLine, maxLines = maxLines,
        shape = RoundedCornerShape(12.dp), colors = fieldColors())
}

@Composable
internal fun fieldColors() = TextFieldDefaults.colors(
    focusedContainerColor = fieldFill(), unfocusedContainerColor = fieldFill(), disabledContainerColor = fieldFill(),
    focusedIndicatorColor = androidx.compose.ui.graphics.Color.Transparent, unfocusedIndicatorColor = androidx.compose.ui.graphics.Color.Transparent,
    disabledIndicatorColor = androidx.compose.ui.graphics.Color.Transparent, focusedLabelColor = ur.accent, unfocusedLabelColor = ur.muted,
    cursorColor = ur.accent, focusedTextColor = ur.text, unfocusedTextColor = ur.text,
)

/** A labelled value that opens its options: a menu by the field, or a searchable sheet for long lists. */
@Composable
internal fun Choice(label: String, selected: String, choices: List<Pair<String, String>>, onChange: (String) -> Unit) {
    var expanded by remember { mutableStateOf(false) }
    val choose = stringResource(R.string.common_choose)
    val chosen = remember(choices, selected, choose) { choices.firstOrNull { it.first == selected }?.second ?: choose }
    Box {
        Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(fieldFill()).clickable { expanded = true }
            .testTag("choice-open:$label").padding(start = 16.dp, end = 10.dp, top = 8.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(label, style = MaterialTheme.typography.bodySmall, color = ur.muted)
                Text(Money.own(chosen), Modifier.spokenAmounts(chosen), style = MaterialTheme.typography.bodyLarge, color = ur.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Icon(Icons.Outlined.UnfoldMore, null, tint = ur.muted)
        }
        UrMenu(expanded && choices.size <= 20, { expanded = false }, modifier = Modifier.heightIn(max = 360.dp)) {
            choices.forEach { (id, name) ->
                UrMenuItem(text = { Text(Money.own(name), Modifier.spokenAmounts(name), fontWeight = if (id == selected) FontWeight.SemiBold else FontWeight.Normal) },
                    trailingIcon = if (id == selected) ({ Icon(Icons.Outlined.Check, null, tint = ur.accent) }) else null,
                    onClick = { onChange(id); expanded = false })
            }
        }
    }
    if (expanded && choices.size > 20) {
        var search by remember { mutableStateOf("") }
        val filtered = rememberPrepared(choices, search) { FilteredChoices(choices, search, filterChoices(choices, search)) }
        // While the next search is filtered, the last one's options stay where they are (never another
        // list's), and only a slow one shows the bar, over the options so they never move for it.
        val latest = filtered?.takeIf { it.choices === choices }
        val visible = latest?.options
        val filtering = latest == null || latest.search != search
        val height = screenHeight()
        UrSheet({ expanded = false }) {
            SheetHeader(label, { expanded = false }, null, null)
            SearchField(search, { search = it }, stringResource(R.string.common_search), Modifier.padding(horizontal = 16.dp), Modifier.testTag("choice-search:$label"))
            Box {
            PageProgress(heldFor(filtering), Modifier.padding(horizontal = 16.dp).padding(top = 6.dp).zIndex(1f))
            LazyColumn(Modifier.fillMaxWidth().height(height * .6f).testTag("choice-options:$label"), contentPadding = PaddingValues(vertical = 8.dp)) {
                itemsIndexed(visible.orEmpty()) { _, option ->
                    Row(Modifier.fillMaxWidth().clickable { onChange(option.first); expanded = false }.padding(horizontal = 20.dp, vertical = 14.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        Text(Money.own(option.second), Modifier.weight(1f).spokenAmounts(option.second), color = ur.text, fontWeight = if (option.first == selected) FontWeight.SemiBold else FontWeight.Normal)
                        if (option.first == selected) Icon(Icons.Outlined.Check, null, tint = ur.accent)
                    }
                }
                if (visible?.isEmpty() == true) item { Text(stringResource(R.string.common_no_matching_options), Modifier.padding(20.dp), color = ur.muted) }
            }
            }
        }
    }
}

/** A long list's options that match a search, with the list and search they were found for. */
private class FilteredChoices(val choices: List<Pair<String, String>>, val search: String, val options: List<Pair<String, String>>)

internal suspend fun filterChoices(choices: List<Pair<String, String>>, search: String): List<Pair<String, String>> {
    val context = currentCoroutineContext()
    context.ensureActive()
    if (search.isBlank()) return choices
    val result = ArrayList<Pair<String, String>>()
    choices.forEachIndexed { index, option ->
        if (index % 128 == 0) context.ensureActive()
        if (option.second.contains(search, ignoreCase = true)) result.add(option)
    }
    return result
}

/**
 * A date row that opens the Material date picker, which offers only the days from [earliest] through
 * [latest] ("2026-12-20"), either open.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun DateField(value: String, onChange: (String) -> Unit, label: String = stringResource(R.string.common_date),
                       earliest: String? = null, latest: String? = null) {
    var picking by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(fieldFill()).clickable { picking = true }
        .padding(start = 16.dp, end = 12.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(label, style = MaterialTheme.typography.bodySmall, color = ur.muted)
            Text(Money.date(value), style = MaterialTheme.typography.bodyLarge, color = ur.text)
        }
        Icon(Icons.Outlined.CalendarToday, null, tint = ur.muted)
    }
    if (picking) DatePickerSheet(value, { onChange(it); picking = false }, latest = latest, earliest = earliest) { picking = false }
}

/**
 * The Material date picker, opened on [value] (today when it isn't a day). With limits, the days before
 * [earliest] or after [latest] can't be picked (money that came back can't be ahead of today, a target
 * due once can't be due before it starts), and a value outside them starts with nothing chosen. Its
 * years take in whatever day it opens on (DateLimits.years), so a day outside Material's own 1900–2100
 * opens rather than closing the app.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun DatePickerSheet(value: String, onPick: (String) -> Unit, latest: String? = null, earliest: String? = null, onDismiss: () -> Unit) {
    val limits = remember(earliest, latest) { app.urbudget.nativeapp.DateLimits.of(earliest, latest) }
    val day = remember(value) { app.urbudget.nativeapp.DateLimits.day(value) ?: LocalDate.now() }
    val opening = remember(day, limits) { limits.opening(day) }
    val selectable = remember(limits) {
        if (limits.earliest == null && limits.latest == null) DatePickerDefaults.AllDates else object : SelectableDates {
            override fun isSelectableDate(utcTimeMillis: Long) = limits.allows(Instant.ofEpochMilli(utcTimeMillis).atZone(ZoneOffset.UTC).toLocalDate())
            override fun isSelectableYear(year: Int) = limits.allowsYear(year)
        }
    }
    PickerLocale {
        val state = rememberDatePickerState(initialSelectedDateMillis = limits.selected(day)?.let(::utcMillis), initialDisplayedMonthMillis = utcMillis(opening),
            yearRange = limits.years(opening), selectableDates = selectable)
        DatePickerDialog(onDismissRequest = onDismiss, confirmButton = {
            TextButton({ state.selectedDateMillis?.let { onPick(Instant.ofEpochMilli(it).atZone(ZoneOffset.UTC).toLocalDate().toString()) } ?: onDismiss() }) { Text(stringResource(R.string.common_done)) }
        }, dismissButton = { TextButton(onDismiss) { Text(stringResource(R.string.common_cancel)) } },
            colors = DatePickerDefaults.colors(containerColor = ur.surface)) {
            // The dialog's window gives its content its own configuration again: the picker needs the locale inside it too.
            PickerLocale {
                DatePicker(state, showModeToggle = false, colors = DatePickerDefaults.colors(containerColor = ur.surface,
                    selectedDayContainerColor = ur.accent, todayDateBorderColor = ur.accent, todayContentColor = ur.accent))
            }
        }
    }
}

private fun utcMillis(day: LocalDate): Long = day.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()

/**
 * [content] in the date picker's locale (AppLanguage.calendarLocale): the app's language with the
 * phone's region and first day of the week, in Western digits. Material takes its locale from
 * LocalConfiguration, which after a language chosen in the app is the bare language ("ar", "en"): its
 * headline and month title came out in Arabic-Indic digits, and its weeks started on the language's day.
 */
@Composable
private fun PickerLocale(content: @Composable () -> Unit) {
    val base = androidx.compose.ui.platform.LocalConfiguration.current
    val code = stringResource(R.string.language_code)
    val configuration = remember(base, code) {
        android.content.res.Configuration(base).apply {
            setLocale(app.urbudget.nativeapp.AppLanguage.calendarLocale(app.urbudget.nativeapp.AppLanguage.localeFor(code), app.urbudget.nativeapp.DeviceFormats.deviceLocale()))
        }
    }
    CompositionLocalProvider(androidx.compose.ui.platform.LocalConfiguration provides configuration, content = content)
}

/**
 * A time of day picked on a clock, as DatePickerSheet picks a day: in the phone's 12- or 24-hour style.
 * No screen had a time to pick before the weekly check-in's reminder.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun TimePickerSheet(hour: Int, minute: Int, onPick: (Int, Int) -> Unit, onDismiss: () -> Unit) {
    val context = LocalContext.current
    val state = rememberTimePickerState(hour, minute, is24Hour = android.text.format.DateFormat.is24HourFormat(context))
    AlertDialog(onDismissRequest = onDismiss, containerColor = ur.surface,
        confirmButton = { TextButton({ onPick(state.hour, state.minute) }) { Text(stringResource(R.string.common_done)) } },
        dismissButton = { TextButton(onDismiss) { Text(stringResource(R.string.common_cancel)) } },
        text = {
            TimePicker(state, colors = TimePickerDefaults.colors(clockDialColor = ur.zeroSoft, selectorColor = ur.accent,
                timeSelectorSelectedContainerColor = ur.accentSoft, timeSelectorSelectedContentColor = ur.accent,
                periodSelectorSelectedContainerColor = ur.accentSoft, periodSelectorSelectedContentColor = ur.accent))
        })
}

/**
 * What went wrong, over the form it's about. A message that comes or goes after the form is shown
 * folds open or shut, keeping its words as it goes, so what's under it slides rather than jumps.
 * Every sheet's and page's failure shows here, however it came (the model's callbacks, a service
 * called directly, a page's load), so this is where a refusal's engine code comes off ([EngineCodes]).
 */
@Composable
internal fun FormError(error: String?) {
    val said = error?.let(EngineCodes::readable)
    val last = remember { LastWords() }
    if (said != null) last.text = said
    AnimatedVisibility(said != null, enter = expandVertically(tween(220)) + fadeIn(tween(180, delayMillis = 40)), exit = shrinkVertically(tween(200)) + fadeOut(tween(120))) {
        Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(ur.negativeSoft).padding(12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(Icons.Outlined.ErrorOutline, null, Modifier.size(18.dp), tint = ur.negative)
            (said ?: last.text).let { Text(it, Modifier.spokenAmounts(it), color = ur.negative, style = MaterialTheme.typography.bodySmall) }
        }
    }
}

/** The words a message last had, for it to keep while it folds away. */
private class LastWords { var text = "" }

@Composable
internal fun EmptyState(title: String, detail: String, action: String? = null, onAction: (() -> Unit)? = null) {
    Column(Modifier.fillMaxWidth().padding(vertical = 36.dp, horizontal = 24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Box(Modifier.size(56.dp).clip(RoundedCornerShape(28.dp)).background(ur.accentSoft), contentAlignment = Alignment.Center) {
            Icon(Icons.Outlined.Savings, null, Modifier.size(28.dp), tint = ur.accent)
        }
        Text(title, style = MaterialTheme.typography.titleMedium, color = ur.text, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        // A state that has nothing to add under its title leaves no blank line there.
        if (detail.isNotBlank()) Text(detail, Modifier.spokenAmounts(detail), style = MaterialTheme.typography.bodyMedium, color = ur.muted, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        if (action != null && onAction != null) PrimaryButton(action, onAction, Modifier.padding(top = 6.dp))
    }
}

/** A second prompt under an [EmptyState]: no mark and an outlined button, so the first keeps the one filled action. */
@Composable
internal fun QuietPrompt(title: String, detail: String, action: String, onAction: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp).padding(bottom = 36.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(title, style = MaterialTheme.typography.titleMedium, color = ur.text, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        Text(detail, Modifier.spokenAmounts(detail), style = MaterialTheme.typography.bodyMedium, color = ur.muted, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        SecondaryButton(action, onAction, Modifier.padding(top = 6.dp))
    }
}
