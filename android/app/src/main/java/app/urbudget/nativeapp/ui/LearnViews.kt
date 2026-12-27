package app.urbudget.nativeapp.ui

import android.Manifest
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ExitToApp
import androidx.compose.material.icons.automirrored.outlined.HelpOutline
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.Checkin
import app.urbudget.nativeapp.CheckinStep
import app.urbudget.nativeapp.Explanation
import app.urbudget.nativeapp.GuideMemory
import app.urbudget.nativeapp.Journey
import app.urbudget.nativeapp.Learn
import app.urbudget.nativeapp.LearnLesson
import app.urbudget.nativeapp.Milestone
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.NativeBridge
import app.urbudget.nativeapp.PageHelp
import app.urbudget.nativeapp.ReminderTime
import app.urbudget.nativeapp.Phrase
import app.urbudget.nativeapp.Question
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.TaskWords
import app.urbudget.nativeapp.Term
import app.urbudget.nativeapp.TipAction
import app.urbudget.nativeapp.WeeklyReminder
import app.urbudget.nativeapp.fillPhrase
import app.urbudget.nativeapp.parseCheckin
import app.urbudget.nativeapp.parseExplanation
import app.urbudget.nativeapp.nextReminder
import app.urbudget.nativeapp.parseLearn
import org.json.JSONObject
import androidx.lifecycle.compose.LifecycleResumeEffect
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.format.TextStyle
import java.time.temporal.WeekFields
import java.time.YearMonth

/*
 * Learning the method, part two (docs/plans/learn-the-method-2.md), as Android draws it: Learn (the
 * practice budget, the four tracks and the glossary), each page's help, How it adds up, practice's task
 * bar, the first month's card and the weekly check-in. Guide.kt has the logic and the engine (guide*.rs)
 * the words. Nothing here opens by itself, and each closes in one tap.
 */

/** Learn's lessons, glossary, tours and tasks as the engine words them for Android, in the language in use. Needs no budget. */
internal fun guideLearn(): Learn? = runCatching {
    val request = JSONObject().put("version", 1).put("method", "guideLearn").put("params", JSONObject().put("platform", "android"))
    parseLearn(JSONObject(NativeBridge.invoke(request.toString())).optJSONObject("value"))
}.getOrNull()

/**
 * Learn, worked out off the main thread once per language: null while it's read, and an empty list when
 * the engine couldn't say (whatever shows it then closes, rather than standing empty).
 */
@Composable
internal fun rememberLearn(): List<Learn>? {
    // The engine is told the app's language with the configuration, so a change asks again.
    val language = LocalConfiguration.current.locales[0].toLanguageTag()
    return rememberPrepared(language) { listOfNotNull(guideLearn()) }
}

/**
 * One of the guide's buttons, with what it's about: the engine's action kind (TipAction) and its category,
 * account or lesson. [own] says it's for doing in your own budget (the first month's card): a lesson it
 * opens doesn't offer Try it, which leaves for the practice budget.
 */
internal data class GuideAct(val kind: String, val categoryId: String? = null, val accountId: String? = null, val lesson: String? = null, val path: String? = null,
                             val own: Boolean = false)

/**
 * What the guide has open over the app: Learn (at a lesson, or "" for its list), the weekly check-in
 * (and the step it left for, to come back to it), a page's help, and a flow asked of Budget from
 * somewhere else (the check-in's "Cover it", a lesson's Try it) that Budget takes once it's showing.
 * Made afresh with each budget opened.
 */
@Stable
internal class GuideHost {
    var learn by mutableStateOf<String?>(null)
    /** Whether the lesson Learn was opened at offers Try it: not when it was opened for doing in your own budget. */
    var learnTryIt by mutableStateOf(true)
    var checkin by mutableStateOf(false)
    /** The check-in step's button whose flow is open (its action's kind), to come back to the check-in once it ends. */
    var checkinFlow by mutableStateOf<String?>(null)
    var help by mutableStateOf<String?>(null)
    var budgetAsk by mutableStateOf<GuideAct?>(null)

    /** A flow of one of [kinds] has ended (its sheet or screen closed, done or not): back to the check-in, for its next step. */
    fun backToCheckin(vararg kinds: String) {
        if (checkinFlow !in kinds) return
        checkinFlow = null
        checkin = true
    }

    /** Opened from search (Request 57): a preview, which never marks the lesson done or starts practice. */
    var learnPreview by mutableStateOf(false)

    fun openLearn(lesson: String? = null, tryIt: Boolean = true, preview: Boolean = false) { learn = lesson.orEmpty(); learnTryIt = tryIt; learnPreview = preview }
}

internal val LocalGuide = staticCompositionLocalOf<GuideHost?> { null }
/** Does what one of the guide's buttons says, in the app's own flows (App.kt). Outside the app it does nothing. */
internal val LocalGuideAct = staticCompositionLocalOf<(GuideAct) -> Unit> { {} }

/** A month's name ("October") in the interface's language. */
internal fun monthName(month: String): String = runCatching { YearMonth.parse(month).format(Money.pattern("MMMM")) }.getOrDefault(month)

/**
 * One of the engine's sentences filled in: amounts in [currency] as the budget writes them, in bold, and
 * months by name. A sentence whose `{month}` has no month of its own is about [month].
 */
@Composable
internal fun phraseText(phrase: Phrase, currency: String, month: String? = null): AnnotatedString {
    val language = languageKey()
    return remember(phrase, currency, month, language, AmountPrivacy.hidden) {
        val parts = fillPhrase(phrase.text, phrase.amounts.map { money(it, currency) }, phrase.months.ifEmpty { listOfNotNull(month) }.map(::monthName))
        buildAnnotatedString {
            parts.forEach { part -> if (part.amount) withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(part.text) } else append(part.text) }
        }
    }
}

/** The tick a lesson, task or milestone gets once done; [label] says so to a screen reader. */
@Composable
private fun DoneTick(done: Boolean, number: Int? = null, label: String? = null) {
    Box(Modifier.size(28.dp).clip(CircleShape).background(if (done) ur.positive else ur.zeroSoft), contentAlignment = Alignment.Center) {
        if (done) Icon(Icons.Outlined.Check, label, Modifier.size(17.dp), tint = if (ur.dark) ur.bg else Color.White)
        else if (number != null) Text("$number", color = ur.text2, fontSize = 13.sp, fontWeight = FontWeight.Bold, style = Tabular)
    }
}

// ---------- Learn ----------

/**
 * A lesson of Learn in the player, in a window of its own over whatever is showing (Learn's page, a tip,
 * the first month's card, a page's help, How it adds up), and back there when it's done or closed.
 * [start] is the lesson; it offers Try it only when [startTryIt] (not for doing in your own budget).
 */
@Composable
internal fun LearnScreen(start: String, currency: String, practice: (String?) -> Unit, showAround: (String) -> Unit, startTryIt: Boolean = true,
                         preview: Boolean = false, close: () -> Unit) {
    val loaded = rememberLearn()
    val prefs = LocalPreferences.current
    ScreenWindow(close) {
        val learn = (loaded ?: return@ScreenWindow).firstOrNull()
        val lesson = learn?.lesson(start)
        if (lesson == null) { LaunchedEffect(Unit) { close() }; return@ScreenWindow }
        BackHandler(onBack = close)
        val tour = lesson.tour
        // The minute lesson goes by the name Learn's Start here and the first screen give it.
        val title = if (lesson.id == GuideMemory.MINUTE_LESSON) stringResource(R.string.guide_lesson) else lesson.title
        // A lesson's figures are made up, not the budget's: shown even while amounts are hidden (AmountPrivacy), as LessonScreen does.
        LessonPlayer(lesson, title, { Money.exact(it, currency) }, stringResource(R.string.common_done), close = close, finish = close,
            extra = when {
                // A preview from search starts nothing.
                preview -> null
                // Opened from the first month's card, the lesson is done in your own budget, not practice's.
                lesson.task != null && startTryIt -> stringResource(R.string.guide_try_it) to { practice(lesson.task) }
                tour != null -> stringResource(R.string.guide_show_around) to { showAround(tour) }
                else -> null
            }, reached = { if (!preview) prefs.markLessonDone(lesson.id) })
    }
}

/** The pages with a tour, in the tabs' order, and their names and marks in Learn's list of tours. */
private val tourPages = listOf(
    Triple(PageHelp.BUDGET, R.string.tab_budget, Icons.Outlined.GridView),
    Triple(PageHelp.TRANSACTIONS, R.string.tab_transactions, Icons.Outlined.SwapHoriz),
    Triple(PageHelp.ACCOUNTS, R.string.tab_accounts, Icons.Outlined.AccountBalance),
    Triple(PageHelp.REPORTS, R.string.tab_reports, Icons.Outlined.BarChart),
)

/**
 * The weekly check-in's reminder, in Learn's card and setup's last step: its switch, saying when it comes and, once it's on and
 * allowed, the next one; then the day (from a menu, in the order the region's week runs) and the time (on a
 * clock, in the phone's 12- or 24-hour style), as rows like a form's. Without leave to notify it says where
 * to give it.
 */
@Composable
internal fun ReminderRows(on: Boolean, at: ReminderTime, allowed: Boolean, blocked: Boolean, setOn: (Boolean) -> Unit, setAt: (ReminderTime) -> Unit) {
    val context = LocalContext.current
    val locale = Money.interfaceLocale
    val day = { d: DayOfWeek -> d.getDisplayName(TextStyle.FULL_STANDALONE, locale) }
    val clock = remember(at.hour, at.minute, locale) {
        val pattern = android.text.format.DateFormat.getBestDateTimePattern(locale, if (android.text.format.DateFormat.is24HourFormat(context)) "Hm" else "hm")
        LocalTime.of(at.hour, at.minute).format(DateTimeFormatter.ofPattern(pattern, locale))
    }
    val lines = buildList {
        add(stringResource(R.string.guide_reminder_when, day(at.day), clock))
        if (on && allowed) {
            val next = nextReminder(ZonedDateTime.now(), at)
            val pattern = android.text.format.DateFormat.getBestDateTimePattern(locale,
                if (android.text.format.DateFormat.is24HourFormat(context)) "EEEdMMMHm" else "EEEdMMMhm")
            add(stringResource(R.string.guide_reminder_next, next.format(DateTimeFormatter.ofPattern(pattern, locale))))
        }
        if ((blocked && !on) || (on && !allowed)) add(stringResource(R.string.guide_reminder_blocked))
    }
    // Each row has its symbol, in the column of the check-in's above it (A6-F96).
    SwitchRow(stringResource(R.string.guide_reminder), on, setOn, subtitle = lines.joinToString("\n"), subtitleLines = 6, divider = on, icon = Icons.Outlined.NotificationsActive)
    if (!on) return
    var dayMenu by remember { mutableStateOf(false) }
    var picking by remember { mutableStateOf(false) }
    Box {
        ListRow(stringResource(R.string.guide_reminder_day), Modifier.testTag("learn-reminder-day"), value = day(at.day), icon = Icons.Outlined.Today, onClick = { dayMenu = true }, divider = true)
        UrMenu(dayMenu, { dayMenu = false }) {
            // The region's week, as Reports' weeks start (localeWeekStart), whatever the app's language.
            val first = WeekFields.of(java.util.Locale.getDefault()).firstDayOfWeek
            (0L until 7L).map { first.plus(it) }.forEach { option ->
                UrMenuItem(text = { Text(day(option)) },
                    trailingIcon = if (option == at.day) ({ Icon(Icons.Outlined.Check, null, tint = ur.accent) }) else null,
                    onClick = { dayMenu = false; if (option != at.day) setAt(at.copy(day = option)) })
            }
        }
    }
    ListRow(stringResource(R.string.guide_reminder_time), Modifier.testTag("learn-reminder-time"), value = clock, icon = Icons.Outlined.Schedule, onClick = { picking = true })
    if (picking) TimePickerSheet(at.hour, at.minute, { hour, minute ->
        picking = false
        if (hour != at.hour || minute != at.minute) setAt(at.copy(hour = hour, minute = minute))
    }) { picking = false }
}

/**
 * Learn, a page of its own from More: Start here (How budgeting works), the lessons by track, practice,
 * the weekly check-in with its reminder right under it, a tour of each page, the glossary, and the
 * website's guide. A lesson opens in the player over the page ([openLesson]) and comes back here.
 * [practicing] says the practice budget is the one open.
 */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
internal fun LearnPage(practicing: Boolean, openLesson: (String) -> Unit, practice: () -> Unit, leavePractice: () -> Unit, checkin: () -> Unit,
                       tour: (String) -> Unit, guideSite: () -> Unit) {
    val learn = rememberLearn()?.firstOrNull()
    val prefs = LocalPreferences.current
    val context = LocalContext.current
    // The weekly reminder needs leave to notify (Android 13 on): asked as it's turned on, and on only with it.
    // Refused, the switch stays off and says why under it, rather than in a passing message.
    var reminderBlocked by rememberSaveable { mutableStateOf(false) }
    // Read again as the page comes back: leave to notify may have been given or taken in Settings.
    var reminderAllowed by remember { mutableStateOf(WeeklyReminder.allowed(context)) }
    LifecycleResumeEffect(Unit) {
        reminderAllowed = WeeklyReminder.allowed(context)
        onPauseOrDispose { }
    }
    val notifications = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        reminderBlocked = !granted
        reminderAllowed = granted
        if (granted) { prefs.setGuideReminder(true); WeeklyReminder.choose(context) }
    }
    fun setReminder(on: Boolean) {
        // Off, nothing waits; the day and time are kept for when it's on again.
        if (!on) { prefs.setGuideReminder(false); WeeklyReminder.cancel(context); reminderBlocked = false; return }
        if (WeeklyReminder.allowed(context)) { reminderBlocked = false; prefs.setGuideReminder(true); WeeklyReminder.choose(context) }
        else notifications.launch(Manifest.permission.POST_NOTIFICATIONS)
    }
    fun setReminderTime(at: ReminderTime) {
        prefs.showGuideReminderTime(at)
        WeeklyReminder.choose(context, at)
    }
    var query by rememberSaveable { mutableStateOf("") }
    val terms = remember(learn, query) {
        val q = query.trim().lowercase()
        if (learn == null) emptyList() else if (q.isEmpty()) learn.glossary else learn.glossary.filter { q in it.term.lowercase() || q in it.text.lowercase() }
    }
    val list = rememberLazyListState()
    val room = glassRoom(list)
    val roomPx = with(LocalDensity.current) { room.roundToPx() }
    // Typing a search brings the glossary's search up under the bar, its words in view above the keyboard.
    LaunchedEffect(query.isNotEmpty(), query.length) {
        if (query.isNotEmpty()) { list.scrollToItem(searchIndex(list.layoutInfo.totalItemsCount)); list.scrollBy(-roomPx.toFloat()) }
    }
    if (learn == null) { DelayedSpinner(Modifier.fillMaxSize()); return }
    val lessonsDone = prefs.guideLessons
    val minute = learn.lesson(GuideMemory.MINUTE_LESSON)
    LazyColumn(Modifier.fillMaxSize().imePadding().testTag("guide-learn"), state = list,
        contentPadding = PaddingValues(start = Gutter, end = Gutter, top = 4.dp + room, bottom = DockRoom), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        // Start here: How budgeting works, the method in a minute.
        if (minute != null) {
            item(key = "start") { SectionTitle(stringResource(R.string.guide_start_here)) }
            item(key = "start:lesson") {
                ListCard {
                    ListRow(stringResource(R.string.guide_lesson), Modifier.testTag("guide-lesson:${minute.id}"), subtitle = stringResource(R.string.guide_lesson_detail),
                        icon = Icons.Outlined.School, onClick = { openLesson(minute.id) },
                        trailing = if (minute.id in lessonsDone) ({ DoneMark() }) else null)
                }
            }
        }
        // The lessons, by track; the minute lesson is Start here's.
        item(key = "lessons") { SectionTitle(stringResource(R.string.guide_lessons)) }
        learn.tracks.forEach { track ->
            val lessons = track.lessons.filter { it.id != GuideMemory.MINUTE_LESSON }
            if (lessons.isEmpty()) return@forEach
            item(key = "track:${track.id}") { Text(track.title, Modifier.padding(start = 4.dp, top = 4.dp), style = MaterialTheme.typography.titleSmall, color = ur.text2) }
            item(key = "lessons:${track.id}") {
                ListCard {
                    lessons.forEachIndexed { index, lesson -> LessonRow(lesson, lesson.id in lessonsDone, index < lessons.lastIndex) { openLesson(lesson.id) } }
                }
            }
        }
        item(key = "practice") { SectionTitle(stringResource(R.string.guide_practice)) }
        item(key = "practice:card") {
            PracticeCard(learn.tasks.count { it.id in prefs.guideTasks }, learn.tasks.size, practicing, practice, leavePractice)
        }
        // The weekly check-in, and its reminder right under it, with the day and time it comes once it's on.
        item(key = "checkin") { SectionTitle(stringResource(R.string.guide_checkin)) }
        item(key = "checkin:card") {
            ListCard {
                ListRow(stringResource(R.string.guide_checkin_open), Modifier.testTag("learn-checkin"), subtitle = stringResource(R.string.guide_checkin_detail),
                    icon = Icons.Outlined.EventAvailable, onClick = checkin, divider = true)
                ReminderRows(prefs.guideReminder, prefs.guideReminderTime, reminderAllowed, reminderBlocked, ::setReminder, ::setReminderTime)
            }
        }
        // A tour of each page: to its tab, and the tour starts there.
        item(key = "tours") { SectionTitle(stringResource(R.string.guide_tours), stringResource(R.string.guide_tours_detail)) }
        item(key = "tours:list") {
            ListCard {
                tourPages.forEachIndexed { index, (page, name, icon) ->
                    ListRow(stringResource(name), Modifier.testTag("learn-tour:$page"), icon = icon, onClick = { tour(page) }, divider = index < tourPages.lastIndex)
                }
            }
        }
        item(key = "glossary") { SectionTitle(stringResource(R.string.guide_glossary), stringResource(R.string.guide_glossary_detail)) }
        item(key = "glossary:search") { SearchField(query, { query = it }, stringResource(R.string.guide_glossary_search)) }
        // The glossary's field stays the glossary's; its words can search all of Learn (Request 57).
        if (query.isNotBlank()) item(key = "glossary:learn") { SearchEverywhereButton(query, app.urbudget.nativeapp.search.SearchScope.Learn, R.string.search_learn) }
        item(key = "glossary:terms") {
            if (terms.isEmpty()) Text(stringResource(R.string.guide_glossary_none, query.trim()), Modifier.padding(8.dp), color = ur.muted)
            else ListCard(Modifier.animateContentSize()) {
                terms.forEachIndexed { index, term -> TermRow(term, index < terms.lastIndex, openLesson) }
            }
        }
        item(key = "site") { ListCard(Modifier.padding(top = 6.dp)) { HowThisWorksRow(open = guideSite) } }
    }
}

/** Where the glossary's search is in Learn's page: third from its end, before the words and the website's guide. */
private fun searchIndex(total: Int): Int = (total - 3).coerceAtLeast(0)

/** A lesson's tick in Learn's lists, once it's been seen to its end. */
@Composable
private fun DoneMark() = Icon(Icons.Outlined.CheckCircle, stringResource(R.string.common_done), Modifier.size(20.dp), tint = ur.positive)

/** Learn's way into practice: what it is, how many tasks are done, and Practice (or the way back out, while it's open). */
@Composable
private fun PracticeCard(done: Int, total: Int, practicing: Boolean, open: () -> Unit, leave: () -> Unit) {
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(ur.accentSoft).padding(16.dp).testTag("guide-practice-card"),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.Top) {
            Box(Modifier.size(40.dp).clip(CircleShape).background(ur.surface), contentAlignment = Alignment.Center) {
                Icon(Icons.Outlined.Science, null, Modifier.size(22.dp), tint = ur.accent)
            }
            Column(Modifier.weight(1f).padding(start = 12.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(stringResource(R.string.guide_practice_budget), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold, color = ur.text)
                Text(stringResource(R.string.guide_practice_detail), style = MaterialTheme.typography.bodyMedium, color = ur.text2)
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f).padding(end = 10.dp)) {
                Text(pluralStringResource(R.plurals.guide_tasks_done_count, total, "$total", "$done"), style = MaterialTheme.typography.bodyMedium.merge(Tabular), fontWeight = FontWeight.SemiBold, color = ur.text)
                Text(stringResource(R.string.guide_practice_not_synced), style = MaterialTheme.typography.bodySmall, color = ur.muted)
            }
            if (practicing) SecondaryButton(stringResource(R.string.guide_leave_practice), leave, Modifier.testTag("guide-practice-leave"))
            else PrimaryButton(stringResource(if (done > 0) R.string.guide_practice_continue else R.string.guide_practice), open, Modifier.testTag("guide-practice-open"))
        }
    }
}

/** A lesson in Learn's page, or in a page's help: its title over its summary, with a tick once done. */
@Composable
private fun LessonRow(lesson: LearnLesson, done: Boolean, divider: Boolean, open: () -> Unit) {
    ListRow(lesson.title, Modifier.testTag("guide-lesson:${lesson.id}"), subtitle = lesson.summary.ifBlank { null }, onClick = open, divider = divider,
        trailing = if (done) ({ DoneMark() }) else null)
}

/**
 * A word of the glossary: the word over its line or two. One with a lesson opens it, as a row with a
 * chevron does elsewhere in the app ("Learn more" to a screen reader).
 */
@Composable
private fun TermRow(term: Term, divider: Boolean, open: (String) -> Unit) {
    val learnMore = stringResource(R.string.guide_learn_more)
    Column {
        Row(Modifier.fillMaxWidth().then(term.lesson?.let { lesson -> Modifier.clickable(onClickLabel = learnMore) { open(lesson) } } ?: Modifier)
            .padding(start = 16.dp, end = 12.dp, top = 12.dp, bottom = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(term.term, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold, color = ur.text)
                Text(term.text, style = MaterialTheme.typography.bodyMedium, color = ur.text2)
            }
            if (term.lesson != null) Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.padding(start = 8.dp).size(20.dp), tint = ur.muted)
        }
        if (divider) Hairline(start = 16.dp)
    }
}

// ---------- The lesson player's question ----------

/**
 * A lesson's last step: its question, and three answers. Choosing one marks it right or not, the right
 * one too, and says why. Another can be chosen after; nothing is scored or kept.
 */
@Composable
internal fun QuestionPage(question: Question, chosen: Int?, choose: (Int) -> Unit) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = Gutter + 4.dp).padding(top = 24.dp, bottom = 16.dp).testTag("guide-question"),
        verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Box(Modifier.size(56.dp).clip(CircleShape).background(ur.accentSoft), contentAlignment = Alignment.Center) {
            Icon(Icons.Outlined.Quiz, null, Modifier.size(28.dp), tint = ur.accent)
        }
        Text(stringResource(R.string.guide_check_yourself), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold, color = ur.accent)
        Text(question.text, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold, color = ur.text)
        question.answers.forEachIndexed { index, answer ->
            val right = index == question.right
            val picked = chosen == index
            // Once one is chosen, the right answer shows as right whichever it was.
            val mark = when { chosen == null -> null; right -> true; picked -> false; else -> null }
            val edge = when (mark) { true -> ur.positive; false -> ur.negative; null -> if (picked) ur.accent else ur.border }
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(ur.surface).border(if (mark != null || picked) 2.dp else 1.dp, edge, RoundedCornerShape(16.dp))
                .semantics { selected = picked }.clickable(role = Role.RadioButton) { choose(index) }.heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 12.dp)
                .testTag("guide-answer:$index"), verticalAlignment = Alignment.CenterVertically) {
                Text(answer, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge, color = ur.text, fontWeight = if (picked) FontWeight.SemiBold else FontWeight.Normal)
                if (mark != null) Icon(if (mark) Icons.Outlined.CheckCircle else Icons.Outlined.Cancel, null, Modifier.padding(start = 10.dp).size(22.dp),
                    tint = if (mark) ur.positive else ur.negative)
            }
        }
        AnimatedVisibility(chosen != null, enter = fadeIn() + expandVertically(), exit = fadeOut() + shrinkVertically()) {
            val right = chosen == question.right
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(if (right) ur.positiveSoft else ur.warningSoft).padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(stringResource(if (right) R.string.guide_right else R.string.guide_not_quite), fontWeight = FontWeight.Bold,
                    color = if (right) ur.positive else ur.warning, style = MaterialTheme.typography.bodyLarge)
                Text(question.why, style = MaterialTheme.typography.bodyMedium, color = ur.text)
            }
        }
    }
}

// ---------- A page's help ----------

/**
 * A page's help, from the ? in its bar: its tour (when [tour] is there to start: a stop on screen), its
 * lessons and its words from the glossary. A lesson opens Learn at it.
 */
@Composable
internal fun PageHelpSheet(page: String, tour: (() -> Unit)?, openLesson: (String) -> Unit, close: () -> Unit) {
    val learn = rememberLearn()?.firstOrNull()
    val prefs = LocalPreferences.current
    UrSheet(close) {
        SheetHeader(stringResource(R.string.guide_page_help), close, null, null)
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = Gutter).padding(bottom = 24.dp).testTag("guide-page-help"),
            verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (tour != null) ListCard {
                ListRow(stringResource(R.string.guide_page_tour), Modifier.testTag("guide-page-tour"), icon = Icons.Outlined.Explore, onClick = tour)
            }
            // Help's way into Learn by words: Search UrBudget in its Learn scope (Request 57).
            LocalSearch.current?.let { search ->
                ListCard { ListRow(stringResource(R.string.search_learn), icon = Icons.Outlined.Search, onClick = { search.show("", app.urbudget.nativeapp.search.SearchScope.Learn) }) }
            }
            val lessons = remember(learn, page) { learn?.let { PageHelp.lessons(page, it) }.orEmpty() }
            if (lessons.isNotEmpty()) {
                SectionTitle(stringResource(R.string.guide_lessons))
                ListCard { lessons.forEachIndexed { index, lesson -> LessonRow(lesson, lesson.id in prefs.guideLessons, index < lessons.lastIndex) { openLesson(lesson.id) } } }
            }
            val words = remember(learn, page) { learn?.let { PageHelp.words(page, it) }.orEmpty() }
            if (words.isNotEmpty()) {
                SectionTitle(stringResource(R.string.guide_page_words))
                ListCard { words.forEachIndexed { index, term -> TermRow(term, index < words.lastIndex, openLesson) } }
            }
        }
    }
}

/** The ? in a page's bar: that page's help. */
@Composable
internal fun PageHelpButton(page: String) {
    val guide = LocalGuide.current ?: return
    RoundIconButton(Icons.AutoMirrored.Outlined.HelpOutline, stringResource(R.string.guide_page_help), { guide.help = page }, Modifier.testTag("page-help:$page"))
}

// ---------- How it adds up ----------

/**
 * "How it adds up" in a sheet: folded to its heading until it's opened, then the sum (each line signed as
 * it counts, a rule, the total), what it means, its action and Learn more. [explanation] is the engine's,
 * worked out for the figure the sheet shows.
 */
@Composable
internal fun AddsUpCard(explanation: Explanation?, currency: String, month: String, act: (TipAction) -> Unit, learnMore: (String) -> Unit, modifier: Modifier = Modifier) {
    var open by rememberSaveable { mutableStateOf(false) }
    ListCard(modifier.animateContentSize().testTag("guide-adds-up")) {
        ListRow(stringResource(R.string.guide_adds_up), Modifier.testTag("guide-adds-up-toggle"), icon = Icons.Outlined.Calculate, iconTint = ur.accent,
            onClick = { open = !open }, chevron = false, trailing = {
                Icon(if (open) Icons.Outlined.KeyboardArrowUp else Icons.Outlined.KeyboardArrowDown, null, tint = ur.muted)
            })
        val shown = explanation
        if (open && shown != null) Column(Modifier.padding(start = 16.dp, end = 16.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            shown.lines.forEach { line -> AddsUpLine(line.label, line.amount, currency, total = false) }
            Hairline(Modifier.padding(vertical = 6.dp))
            AddsUpLine(shown.total.label, shown.total.amount, currency, total = true)
            shown.says.forEach { said ->
                phraseText(said, currency, month).let { Text(it, Modifier.padding(top = 8.dp).spokenAmounts(it), style = MaterialTheme.typography.bodyMedium, color = ur.text) }
            }
            Row(Modifier.fillMaxWidth().padding(top = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                shown.action?.let { action -> SecondaryButton(action.label, { act(action) }, Modifier.testTag("guide-adds-up-action")) }
                shown.lesson?.let { lesson ->
                    TextButton({ learnMore(lesson) }, Modifier.testTag("guide-adds-up-learn")) { Text(stringResource(R.string.guide_learn_more), color = ur.accent, fontWeight = FontWeight.SemiBold) }
                }
            }
        }
    }
}

@Composable
internal fun AddsUpLine(label: String, amount: Long, currency: String, total: Boolean) {
    Row(Modifier.fillMaxWidth().heightIn(min = 32.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f).padding(end = 10.dp), style = MaterialTheme.typography.bodyMedium, color = if (total) ur.text else ur.text2,
            fontWeight = if (total) FontWeight.Bold else FontWeight.Normal)
        val shown = money(amount, currency)
        Text(shown, Modifier.spokenAmounts(shown), style = MaterialTheme.typography.bodyMedium.merge(Tabular), maxLines = 1,
            fontWeight = if (total) FontWeight.ExtraBold else FontWeight.SemiBold, color = if (total && amount < 0) ur.negative else ur.text)
    }
}

/** The engine's "How it adds up" for [subject] ({kind: "unassigned"} or a category) in [month], worked out once per snapshot and language. */
@Composable
internal fun rememberExplanation(vm: BudgetViewModel, budget: JSONObject, summary: JSONObject?, month: String, subject: JSONObject): Explanation? {
    val language = languageKey()
    val key = subject.toString()
    return rememberPrepared(budget, summary, month, key, language) {
        // Seen today, as Budget's figures are: day rules such as a loan minimum past due apply.
        vm.await("guideExplain", JSONObject().put("month", month).put("subject", JSONObject(key))
            .put("asOfDate", java.time.LocalDate.now().toString())).getOrNull()?.let(::parseExplanation)
    }
}

// ---------- Practice ----------

/**
 * Practice's bar at the top of Budget: the task (its title and hint, "Task 3 of 10"), or once the engine
 * says it's done, what to notice and Next task; Tasks to pick another, Leave practice, and Start over in
 * its menu. With every task tried, it says so.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun PracticeBar(task: TaskWords?, step: Int, total: Int, done: Boolean, next: () -> Unit, tasks: () -> Unit, leave: () -> Unit, startOver: () -> Unit,
                         modifier: Modifier = Modifier) {
    var menu by remember { mutableStateOf(false) }
    Column(modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(ur.accentSoft).padding(start = 14.dp, end = 6.dp, top = 6.dp, bottom = 12.dp)
        .animateContentSize().testTag("guide-practice-bar"), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Outlined.Science, null, Modifier.size(18.dp), tint = ur.accent)
            Text(stringResource(R.string.guide_practice), Modifier.padding(start = 6.dp), color = ur.accent, fontWeight = FontWeight.Bold, style = MaterialTheme.typography.bodyMedium)
            if (task != null) Text(" · " + stringResource(R.string.guide_task_of, "$step", "$total"), Modifier.weight(1f), color = ur.text2,
                style = MaterialTheme.typography.bodyMedium.merge(Tabular), maxLines = 1)
            else Spacer(Modifier.weight(1f))
            Box {
                androidx.compose.material3.IconButton({ menu = true }, Modifier.size(40.dp)) {
                    Icon(Icons.Outlined.MoreHoriz, stringResource(R.string.common_more_actions), Modifier.size(20.dp), tint = ur.text2)
                }
                UrMenu(menu, { menu = false }) {
                    UrMenuItem(text = { Text(stringResource(R.string.guide_start_over)) }, leadingIcon = { Icon(Icons.Outlined.RestartAlt, null) }, onClick = { menu = false; startOver() })
                    UrMenuItem(text = { Text(stringResource(R.string.guide_leave_practice)) }, leadingIcon = { Icon(Icons.AutoMirrored.Outlined.ExitToApp, null) }, onClick = { menu = false; leave() })
                }
            }
        }
        Column(Modifier.padding(end = 8.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            when {
                task == null -> Text(stringResource(R.string.guide_all_tasks_done), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold, color = ur.text)
                done -> {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Outlined.CheckCircle, null, Modifier.size(20.dp), tint = ur.positive)
                        Text(task.title, Modifier.padding(start = 6.dp), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold, color = ur.text)
                    }
                    Text(task.done, style = MaterialTheme.typography.bodyMedium, color = ur.text)
                }
                else -> {
                    Text(task.title, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold, color = ur.text)
                    Text(task.hint, style = MaterialTheme.typography.bodyMedium, color = ur.text2)
                }
            }
        }
        FlowRow(Modifier.padding(top = 4.dp, end = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (task != null && done) PrimaryButton(stringResource(R.string.guide_next_task), next, Modifier.testTag("guide-practice-next"))
            SecondaryButton(stringResource(R.string.guide_tasks), tasks, Modifier.testTag("guide-practice-tasks"))
            if (task == null || !done) TextButton(leave, Modifier.testTag("guide-practice-leave")) { Text(stringResource(R.string.guide_leave_practice), color = ur.accent, fontWeight = FontWeight.SemiBold) }
        }
    }
}

/** Practice's ten tasks with ticks; any can be picked. Under them, that it isn't synced, and Start over. */
@Composable
internal fun PracticeTasksSheet(tasks: List<TaskWords>, done: Set<String>, current: String?, pick: (String) -> Unit, startOver: () -> Unit, close: () -> Unit) {
    UrSheet(close) {
        SheetHeader(stringResource(R.string.guide_tasks), close, null, null)
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = Gutter).padding(bottom = 24.dp).testTag("guide-practice-tasks-sheet"),
            verticalArrangement = Arrangement.spacedBy(12.dp)) {
            ListCard {
                tasks.forEachIndexed { index, task ->
                    Column(Modifier.background(if (task.id == current) ur.accentSoft else Color.Transparent)) {
                        Row(Modifier.fillMaxWidth().clickable { pick(task.id) }.heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 10.dp).testTag("guide-task:${task.id}"),
                            verticalAlignment = Alignment.CenterVertically) {
                            DoneTick(task.id in done, index + 1, stringResource(R.string.common_done))
                            Column(Modifier.weight(1f).padding(start = 14.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                Text(task.title, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = ur.text)
                                Text(task.hint, style = MaterialTheme.typography.bodySmall, color = ur.muted)
                            }
                        }
                        if (index < tasks.lastIndex) Hairline(start = 58.dp)
                    }
                }
            }
            Text(stringResource(R.string.guide_practice_not_synced), Modifier.padding(horizontal = 4.dp), style = MaterialTheme.typography.bodySmall, color = ur.muted)
            SecondaryButton(stringResource(R.string.guide_start_over), startOver, Modifier.fillMaxWidth(), icon = Icons.Outlined.RestartAlt)
        }
    }
}

// ---------- Your first month ----------

/**
 * Your first month, under the tip card on Budget: folded, how many of the five milestones are done and
 * the next with its action; open, all five with ticks. From the third on it offers the weekly check-in.
 * With all five done it shows the month in numbers once, and then it's gone.
 */
@Composable
internal fun JourneyCard(journey: Journey, currency: String, act: (Milestone, TipAction) -> Unit, checkin: () -> Unit, hide: () -> Unit, modifier: Modifier = Modifier) {
    var open by rememberSaveable { mutableStateOf(false) }
    val next = journey.next
    ListCard(modifier.animateContentSize().testTag("guide-journey")) {
        if (next == null) {
            // All five: the month in numbers, once.
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    JourneyMark()
                    Text(stringResource(R.string.guide_first_month_done), Modifier.weight(1f).padding(start = 12.dp), style = MaterialTheme.typography.bodyLarge,
                        fontWeight = FontWeight.SemiBold, color = ur.text)
                }
                journey.summary?.let { phraseText(it, currency).let { said -> Text(said, Modifier.spokenAmounts(said), style = MaterialTheme.typography.bodyMedium, color = ur.text2) } }
                PrimaryButton(stringResource(R.string.common_done), hide, Modifier.align(Alignment.End).testTag("guide-journey-done"))
            }
            return@ListCard
        }
        Row(Modifier.fillMaxWidth().clickable(onClickLabel = stringResource(if (open) R.string.common_collapse_all else R.string.common_expand_all)) { open = !open }
            .padding(start = 14.dp, end = 8.dp, top = 12.dp, bottom = if (open) 4.dp else 6.dp).testTag("guide-journey-toggle"), verticalAlignment = Alignment.CenterVertically) {
            JourneyMark()
            Column(Modifier.weight(1f).padding(start = 12.dp)) {
                Text(stringResource(R.string.guide_first_month) + " · " + stringResource(R.string.guide_step_of, "${journey.doneCount}", "${journey.milestones.size}"),
                    style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold, color = ur.text)
                if (!open) Text(stringResource(R.string.guide_next_step, next.title), style = MaterialTheme.typography.bodyMedium, color = ur.text2)
            }
            Icon(if (open) Icons.Outlined.KeyboardArrowUp else Icons.Outlined.KeyboardArrowDown, null, tint = ur.muted)
        }
        if (!open) {
            MilestoneButtons(next, act, Modifier.padding(start = 58.dp, end = 12.dp, bottom = 10.dp))
            return@ListCard
        }
        journey.milestones.forEachIndexed { index, milestone ->
            Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 12.dp, top = 10.dp), verticalAlignment = Alignment.Top) {
                DoneTick(milestone.done, index + 1, stringResource(R.string.common_done))
                Column(Modifier.weight(1f).padding(start = 14.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(milestone.title, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = if (milestone.done) ur.text2 else ur.text)
                    if (!milestone.done) {
                        Text(milestone.text, style = MaterialTheme.typography.bodyMedium, color = ur.text2)
                        // The next one's way on stands out; the later ones' are quieter, so the card doesn't fill with buttons.
                        MilestoneButtons(milestone, act, Modifier.padding(top = 4.dp), quiet = milestone !== next)
                    }
                }
            }
        }
        Row(Modifier.fillMaxWidth().padding(start = 8.dp, end = 8.dp, top = 6.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            // From the third milestone on, spending is coming in: the weekly routine keeps it so.
            if (journey.milestones.indexOf(next) >= 2) TextButton(checkin, Modifier.testTag("guide-journey-checkin")) {
                Icon(Icons.Outlined.EventAvailable, null, Modifier.size(18.dp), tint = ur.accent)
                Spacer(Modifier.width(6.dp))
                Text(stringResource(R.string.guide_checkin), color = ur.accent, fontWeight = FontWeight.SemiBold)
            }
            Spacer(Modifier.weight(1f))
            TextButton(hide, Modifier.testTag("guide-journey-hide")) { Text(stringResource(R.string.guide_hide), color = ur.muted, fontWeight = FontWeight.SemiBold) }
        }
    }
}

@Composable
private fun JourneyMark() {
    Box(Modifier.size(32.dp).clip(CircleShape).background(ur.accentSoft), contentAlignment = Alignment.Center) {
        Icon(Icons.Outlined.Timeline, null, Modifier.size(18.dp), tint = ur.accent)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun MilestoneButtons(milestone: Milestone, act: (Milestone, TipAction) -> Unit, modifier: Modifier = Modifier, quiet: Boolean = false) {
    FlowRow(modifier, horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp), itemVerticalAlignment = Alignment.CenterVertically) {
        if (milestone.action.kind != "done") {
            if (quiet) TextButton({ act(milestone, milestone.action) }, Modifier.offset(x = (-12).dp).testTag("guide-milestone:${milestone.id}"),
                contentPadding = PaddingValues(horizontal = 12.dp)) { Text(milestone.action.label, color = ur.accent, fontWeight = FontWeight.SemiBold) }
            else SecondaryButton(milestone.action.label, { act(milestone, milestone.action) }, Modifier.testTag("guide-milestone:${milestone.id}"))
        }
        milestone.other?.let { other ->
            TextButton({ act(milestone, other) }, Modifier.testTag("guide-milestone-other:${milestone.id}")) { Text(other.label, color = ur.accent, fontWeight = FontWeight.SemiBold) }
        }
    }
}

// ---------- The weekly check-in ----------

/**
 * The weekly check-in: the five steps in order, each with a tick when there's nothing to do in it this
 * week, what it found, and its action; then the line it ends with, and Done. A step's action closes the
 * sheet and goes where it says ([act]).
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun CheckinSheet(budget: JSONObject, vm: BudgetViewModel, act: (CheckinStep, TipAction) -> Unit, close: () -> Unit) {
    val currency = budget.text("currency")
    val language = languageKey()
    val today = LocalDate.now().toString()
    val checkin: Checkin? = rememberPrepared(budget, language, today) {
        vm.await("guideCheckin", JSONObject().put("today", today)).getOrNull()?.let(::parseCheckin)
    }
    UrSheet(close) {
        // Its Done is at its foot, after the line it ends with.
        SheetHeader(stringResource(R.string.guide_checkin), null, null, null)
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = Gutter).padding(bottom = 24.dp).testTag("guide-checkin"),
            verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(stringResource(R.string.guide_checkin_detail), Modifier.padding(horizontal = 4.dp), style = MaterialTheme.typography.bodyMedium, color = ur.text2)
            if (checkin == null) { DelayedSpinner(Modifier.fillMaxWidth().height(200.dp)); return@Column }
            ListCard {
                checkin.steps.forEachIndexed { index, step ->
                    Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 12.dp, top = 12.dp, bottom = if (index == checkin.steps.lastIndex) 12.dp else 8.dp).testTag("guide-step:${step.id}"),
                        verticalAlignment = Alignment.Top) {
                        DoneTick(step.done, index + 1, stringResource(R.string.common_done))
                        Column(Modifier.weight(1f).padding(start = 14.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(step.title, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = if (step.done) ur.text2 else ur.text)
                            phraseText(step.detail, currency).let { Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodyMedium, color = ur.text2) }
                            if (!step.done && (step.action != null || step.other != null)) {
                                FlowRow(Modifier.padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp),
                                    itemVerticalAlignment = Alignment.CenterVertically) {
                                    step.action?.let { SecondaryButton(it.label, { act(step, it) }, Modifier.testTag("guide-step-action:${step.id}")) }
                                    step.other?.let { other -> TextButton({ act(step, other) }) { Text(other.label, color = ur.accent, fontWeight = FontWeight.SemiBold) } }
                                }
                            }
                        }
                    }
                    if (index < checkin.steps.lastIndex) Hairline(start = 58.dp)
                }
            }
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(ur.positiveSoft).padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Outlined.EventAvailable, null, Modifier.size(20.dp), tint = ur.positive)
                phraseText(checkin.closing, currency).let { closing -> Text(closing, Modifier.padding(start = 10.dp).spokenAmounts(closing), style = MaterialTheme.typography.bodyMedium, color = ur.text) }
            }
            PrimaryButton(stringResource(R.string.common_done), close, Modifier.fillMaxWidth().testTag("guide-checkin-done"))
        }
    }
}
