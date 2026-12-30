package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.HelpOutline
import androidx.compose.material.icons.automirrored.outlined.KeyboardReturn
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.saveable.rememberSaveable
import android.content.Intent
import android.net.Uri
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import app.urbudget.nativeapp.Uncategorized
import app.urbudget.nativeapp.AppLanguage
import app.urbudget.nativeapp.BuildConfig
import app.urbudget.nativeapp.GuideMemory
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.NativeServices
import app.urbudget.nativeapp.NativePreferences
import app.urbudget.nativeapp.ScheduleSummary
import app.urbudget.nativeapp.upcomingSchedules
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.util.UUID

/** The pages More leads to: cards of rows, as Settings and Payees are on the desktop's phone layout. */
@Composable
internal fun MoreScreen(page: String, navigate: (String) -> Unit, budget: JSONObject, vm: BudgetViewModel,
                        importFile: () -> Unit, exportFile: () -> Unit, edit: (String, JSONObject?) -> Unit) {
    when (page) {
        "Scheduled" -> SchedulesPage(budget, vm, edit)
        "Payees & rules" -> PayeesPage(budget, vm, edit)
        "Settings & data" -> SettingsPage(navigate, budget, vm, exportFile, importFile, edit)
        else -> PageList(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = Gutter, end = Gutter, top = 4.dp, bottom = DockRoom)) {
            item(key = "pages") {
                ListCard {
                    morePages.forEachIndexed { index, item -> ListRow(stringResource(item.title), subtitle = stringResource(item.detail), icon = item.icon, onClick = { navigate(item.key) }, divider = index < morePages.lastIndex) }
                }
            }
        }
    }
}

/** How often a schedule repeats: its stored value and how it reads, in the interface's language. */
internal fun frequencies(): List<Pair<String, String>> = listOf("never" to Words[R.string.repeat_never], "daily" to Words[R.string.repeat_daily],
    "weekly" to Words[R.string.repeat_weekly], "everyOtherWeek" to Words[R.string.repeat_every_other_week], "every4Weeks" to Words[R.string.repeat_every_4_weeks],
    "twiceAMonth" to Words[R.string.repeat_twice_a_month], "monthly" to Words[R.string.repeat_monthly], "everyOtherMonth" to Words[R.string.repeat_every_other_month],
    "every3Months" to Words[R.string.repeat_every_3_months], "every4Months" to Words[R.string.repeat_every_4_months], "twiceAYear" to Words[R.string.repeat_twice_a_year],
    "yearly" to Words[R.string.repeat_yearly], "everyOtherYear" to Words[R.string.repeat_every_other_year])

/** A schedule row, prepared away from composition. */
private data class ScheduleItem(val id: String, val schedule: JSONObject, val title: String, val subtitle: String, val amount: String, val positive: Boolean,
                                val due: Boolean, val paused: Boolean, val once: Boolean, val date: String)

private data class SchedulesModel(val lines: List<ScheduleItem>, val summary: ScheduleSummary, val goingOut: String, val comingIn: String)

private fun schedulesModel(budget: JSONObject, today: LocalDate, read: JSONObject): SchedulesModel {
    val currency = budget.text("currency")
    val frequencies = frequencies()
    val accounts = budget.rows("accounts").associate { it.text("id") to it.text("name") }
    val categories = budget.rows("categories").associate { it.text("id") to it.text("name") }
    val uncategorized = Uncategorized(budget)
    val upcoming = upcomingSchedules(budget.rows("schedules"))
    val summary = ScheduleSummary.of(read)
    val now = today.toString()
    val lines = upcoming.map { schedule ->
        val t = schedule.optJSONObject("transaction") ?: JSONObject()
        val next = schedule.text("nextDate")
        val paused = schedule.optBoolean("paused")
        val due = !paused && next <= now
        val splits = t.rows("splits")
        val category = when {
            t.text("transferAccountId").isNotBlank() -> null
            splits.size > 1 -> Words[R.string.category_split]
            splits.firstOrNull()?.let { uncategorized.unassigned(t, it) } == true -> Words[R.string.category_unassigned]
            else -> splits.firstOrNull()?.text("categoryId")?.let { categories[it] }
        }
        val frequency = schedule.text("frequency")
        ScheduleItem(schedule.text("id"), schedule,
            t.text("payee").ifBlank { accounts[t.text("transferAccountId")]?.let { Words[R.string.transfer_to_account, it] } ?: Words[R.string.schedule_unnamed] },
            Money.joined(listOfNotNull(if (due) Words[R.string.schedule_due_on, Money.date(next)] else Money.date(next), frequencies.firstOrNull { it.first == frequency }?.second ?: frequency,
                accounts[t.text("accountId")], category, if (paused) Words[R.string.schedule_paused] else null)),
            money(t.optLong("amount"), currency), t.optLong("amount") > 0, due, paused, frequency == "never" || frequency.isBlank(), Money.date(next))
    }
    return SchedulesModel(lines, summary, money(summary.goingOut, currency), money(summary.comingIn, currency))
}

/**
 * Scheduled: what's due in the next 30 days, then every schedule soonest first with paused ones
 * after (SchedulesModal.tsx). Each opens in the editor; its menu enters, skips, pauses or deletes it.
 */
@Composable
private fun SchedulesPage(budget: JSONObject, vm: BudgetViewModel, edit: (String, JSONObject?) -> Unit) {
    // Opens on the schedules as last worked out, updated in place; another day's or language's never stand in.
    val today = LocalDate.now()
    val page = rememberPage(vm, "schedules", languageKey() to today, budget) {
        schedulesModel(budget, today, vm.await("schedulesSummary", JSONObject().put("today", today.toString())).getOrThrow())
    }
    val model = page.value
    // What repeats in the register with no schedule: read on its own, so it never holds the schedules back, and nothing shows
    // when it can't be read.
    val prefs = LocalPreferences.current
    val budgetKey = remember(vm) { GuideMemory.budgetKey(vm.state.value.budgetIdentity) }
    val dismissed = prefs.repeatingDismissed(budgetKey)
    val repeating = rememberPage(vm, "schedules:repeating", languageKey() to today, budget) {
        val params = JSONObject().put("today", today.toString()).put("dismissed", JSONArray(prefs.repeatingDismissed(budgetKey).sorted()))
        repeatingPayments(vm.await("repeatingPayments", params).getOrThrow(), emptySet(), budget.text("currency"))
    }
    val found = repeating.value.orEmpty().filter { it.key !in dismissed }
    var allFound by rememberSaveable { mutableStateOf(false) }
    var deleting by remember { mutableStateOf<ScheduleItem?>(null) }
    fun apply(line: ScheduleItem, skip: Boolean) = withCurrentBudget(budget, vm) {
        vm.runCommand("applySchedules", JSONObject().put("through", LocalDate.now().toString()).put("selected", line.id).put("skip", skip))
    }
    PageContent(page) { PageList(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = Gutter, end = Gutter, top = 4.dp, bottom = DockRoom)) {
        // Under the page's bar: where a slow update says so, the same height whether it shows or not.
        item(key = "schedules:progress") { PageProgress(page) }
        item(key = "schedules:actions") {
            EvenOrStacked(Modifier.padding(bottom = 12.dp)) {
                PrimaryButton(stringResource(R.string.schedule_add), { edit("schedule", null) }, icon = Icons.Outlined.Add)
                SecondaryButton(stringResource(R.string.schedule_enter_all_due), { withCurrentBudget(budget, vm) { vm.runCommand("applySchedules", JSONObject().put("through", LocalDate.now().toString())) } },
                    enabled = model?.lines?.any { it.due } == true)
            }
        }
        when {
            model == null -> item(key = "schedules:loading") {
                page.error?.let { PageError(it, page.retry) } ?: DelayedSpinner(Modifier.fillMaxWidth().height(240.dp))
            }
            model.lines.isEmpty() -> {
                item(key = "schedules:empty") {
                    Box(pageItem()) { EmptyState(stringResource(R.string.schedules_empty_title), stringResource(R.string.schedules_empty_detail), stringResource(R.string.schedule_add)) { edit("schedule", null) } }
                }
                // A loan's payments are bills with no schedule of their own.
                item(key = "schedules:reminders") { ListCard(pageItem().padding(top = 8.dp)) { BillRemindersRow() } }
            }
            else -> {
                item(key = "schedules:summary") {
                    ListCard(pageItem().padding(bottom = 8.dp)) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            Row {
                                Figure(stringResource(R.string.page_scheduled), if (model.summary.paused > 0) pluralStringResource(R.plurals.schedules_active_paused_count, model.summary.paused, "${model.summary.paused}", "${model.summary.active}")
                                    else "${model.summary.active}", Modifier.weight(1f))
                                Figure(stringResource(R.string.schedules_due_soon), "${model.summary.dueSoon}", Modifier.weight(1f))
                            }
                            Row {
                                Figure(stringResource(R.string.schedules_going_out), model.goingOut, Modifier.weight(1f))
                                Figure(stringResource(R.string.schedules_coming_in), model.comingIn, Modifier.weight(1f), color = if (model.summary.comingIn > 0) ur.positive else ur.text)
                            }
                        }
                        Hairline()
                        BillRemindersRow()
                    }
                }
                item(key = "schedules:help") {
                    Text(stringResource(R.string.schedules_help),
                        pageItem().padding(start = 4.dp, end = 4.dp, bottom = 12.dp), style = MaterialTheme.typography.bodySmall, color = ur.muted)
                }
                page.error?.let { message -> item(key = "schedules:error") { PageError(message, page.retry, pageItem().padding(bottom = 8.dp)) } }
                itemsIndexed(model.lines, key = { _, line -> "schedule:${line.id}" }, contentType = { _, _ -> "schedule" }) { index, line ->
                    // Entered, skipped or paused, a schedule slides to its new place among the rest. Its menu
                    // acts on the schedule as drawn: not while that's being replaced.
                    ScheduleRow(line, pageItem().cardSegment(index, model.lines.size, cardFill()).heldBack(page), index < model.lines.lastIndex,
                        edit = { edit("schedule", line.schedule) }, enter = { apply(line, false) }, skip = { apply(line, true) },
                        pause = { withCurrentBudget(budget, vm) { vm.setSchedulePaused(line.id, !line.paused) } },
                        delete = { deleting = line })
                }
            }
        }
        if (model != null) repeatingPayments(found, allFound, { allFound = true }, repeating, schedule = { edit("schedule", it.start) }, notNow = { prefs.dismissRepeating(budgetKey, it.key) })
    } }
    deleting?.let { line ->
        AlertDialog(onDismissRequest = { deleting = null }, containerColor = ur.surface, title = { Text(stringResource(R.string.schedule_delete_title)) },
            text = { Text(stringResource(R.string.schedule_delete_message, line.title)) },
            confirmButton = { TextButton({ deleting = null; withCurrentBudget(budget, vm) { vm.deleteSchedule(line.id) } }) { Text(stringResource(R.string.common_delete), color = ur.negative) } },
            dismissButton = { TextButton({ deleting = null }) { Text(stringResource(R.string.common_cancel)) } })
    }
}

@Composable
private fun ScheduleRow(line: ScheduleItem, modifier: Modifier, divider: Boolean, edit: () -> Unit, enter: () -> Unit, skip: () -> Unit, pause: () -> Unit, delete: () -> Unit) {
    var menu by remember { mutableStateOf(false) }
    Box(modifier) {
        ListRow(line.title, Modifier.alpha(if (line.paused) .6f else 1f), subtitle = line.subtitle, value = line.amount, valueColor = if (line.positive) ur.positive else ur.text,
            icon = if (line.paused) Icons.Outlined.Pause else Icons.Outlined.Repeat, iconTint = if (line.due) ur.warning else if (line.paused) ur.muted else ur.accent,
            iconFill = if (line.due) ur.warningSoft else if (line.paused) ur.zeroSoft else ur.accentSoft,
            onClick = edit, onLongClick = { menu = true }, chevron = false, divider = divider, trailing = {
                Box {
                    IconButton({ menu = true }, Modifier.size(36.dp)) { Icon(Icons.Outlined.MoreHoriz, stringResource(R.string.common_actions_for, line.title), Modifier.size(20.dp), tint = ur.muted) }
                    UrMenu(menu, { menu = false }) {
                        UrMenuItem(text = { Text(stringResource(R.string.schedule_enter_now)) }, leadingIcon = { Icon(Icons.AutoMirrored.Outlined.KeyboardReturn, null) }, onClick = { menu = false; enter() })
                        UrMenuItem(text = { Text(if (line.once) stringResource(R.string.schedule_skip_once) else stringResource(R.string.schedule_skip_date, line.date)) }, leadingIcon = { Icon(Icons.Outlined.SkipNext, null) }, onClick = { menu = false; skip() })
                        UrMenuItem(text = { Text(if (line.paused) stringResource(R.string.schedule_resume) else stringResource(R.string.schedule_pause)) }, leadingIcon = { Icon(if (line.paused) Icons.Outlined.PlayArrow else Icons.Outlined.Pause, null) },
                            onClick = { menu = false; pause() })
                        UrMenuItem(text = { Text(stringResource(R.string.common_edit)) }, leadingIcon = { Icon(Icons.Outlined.Edit, null) }, onClick = { menu = false; edit() })
                        MenuDivider()
                        UrMenuItem(text = { Text(stringResource(R.string.common_delete), color = ur.negative) }, leadingIcon = { Icon(Icons.Outlined.DeleteOutline, null, tint = ur.negative) },
                            onClick = { menu = false; delete() })
                    }
                }
            })
    }
}

/**
 * Settings as the desktop arranges them for a phone: the budget's name and formats, appearance and
 * the preferences that mean something here, then backups, imports and the rest.
 */
private const val SETTINGS_PAGE = "Settings & data"
/** Search's anchors on Settings (SearchRoutes), and the list item each section's title is: formats and flag names, appearance, language, preferences, backups, imports, CSV exports, More, privacy. */
private val SettingsAnchors = listOf("formats", "flagNames", "appearance", "language", "preferences", "backups", "imports", "exports", "more", "privacy")
private val SettingsAnchorItems = listOf(0, 0, 2, 4, 6, 9, 11, 13, 15, 17)

@Composable
private fun SettingsPage(navigate: (String) -> Unit, budget: JSONObject, vm: BudgetViewModel, exportFile: () -> Unit, importFile: () -> Unit,
                         edit: (String, JSONObject?) -> Unit) {
    val context = LocalContext.current
    val preferences = remember { NativePreferences(context) }
    val prefs = LocalPreferences.current
    var theme by remember { mutableStateOf(preferences.theme) }
    var language by remember { mutableStateOf(AppLanguage.choice()) }
    var dialog by remember { mutableStateOf("") }
    val flagNames = remember(budget) { budget.optJSONObject("flagNames")?.let { names -> flagColors.mapNotNull { names.text(it).ifBlank { null } } }.orEmpty() }
    // A setting search opened (Request 57): its section scrolled to the top once, then the page is the person's.
    val list = androidx.compose.foundation.lazy.rememberLazyListState()
    val anchors = LocalPageAnchor.current
    LaunchedEffect(anchors?.key) {
        val anchor = anchors?.take(SETTINGS_PAGE) ?: return@LaunchedEffect
        val index = SettingsAnchors.indexOf(anchor).takeIf { it >= 0 } ?: return@LaunchedEffect
        withFrameNanos { }
        list.scrollToItem(SettingsAnchorItems[index])
    }
    PageList(Modifier.fillMaxSize(), state = list, contentPadding = PaddingValues(start = Gutter, end = Gutter, top = 4.dp, bottom = DockRoom), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item { SectionTitle(stringResource(R.string.tab_budget)) }
        item {
            ListCard {
                ListRow(stringResource(R.string.settings_budget_formats), subtitle = "${Money.own(budget.text("name"))} · ${formatSummary(budget)}", icon = Icons.Outlined.Tune, onClick = { dialog = "budget" }, divider = true)
                ListRow(stringResource(R.string.settings_flag_names), subtitle = Money.joined(flagNames).ifBlank { stringResource(R.string.settings_flag_names_hint) }, icon = Icons.Outlined.Flag, onClick = { dialog = "flags" })
            }
        }
        item { SectionTitle(stringResource(R.string.settings_appearance)) }
        item { Segmented(listOf("system" to stringResource(R.string.settings_theme_device), "light" to stringResource(R.string.settings_theme_light), "dark" to stringResource(R.string.settings_theme_dark)), theme, { theme = it; preferences.theme = it }) }
        // Language names are in their own language; System follows the phone (docs/LOCALIZATION.md).
        item { SectionTitle(stringResource(R.string.settings_language), stringResource(R.string.settings_language_detail)) }
        item {
            Choice(
                stringResource(R.string.settings_language),
                language,
                listOf(
                    AppLanguage.SYSTEM to stringResource(R.string.language_system),
                    "en" to stringResource(R.string.language_english),
                    "ar" to stringResource(R.string.language_arabic),
                    "es" to stringResource(R.string.language_spanish),
                    "de" to stringResource(R.string.language_german),
                    "fr" to stringResource(R.string.language_french),
                    "pt-BR" to stringResource(R.string.language_portuguese_br),
                    "ja" to stringResource(R.string.language_japanese),
                    "ko" to stringResource(R.string.language_korean),
                    "it" to stringResource(R.string.language_italian),
                    "tr" to stringResource(R.string.language_turkish),
                    "pl" to stringResource(R.string.language_polish),
                    "ru" to stringResource(R.string.language_russian),
                    "zh-Hans" to stringResource(R.string.language_chinese_hans),
                    "zh-Hant" to stringResource(R.string.language_chinese_hant),
                ),
                { if (it != language) { language = it; AppLanguage.choose(it) } },
            )
        }
        item { SectionTitle(stringResource(R.string.settings_preferences), stringResource(R.string.settings_preferences_detail)) }
        item {
            ListCard {
                SwitchRow(stringResource(R.string.settings_target_bars), prefs.showTargetBars, prefs::setShowTargetBars, subtitle = stringResource(R.string.settings_target_bars_detail), divider = true)
                SwitchRow(stringResource(R.string.settings_show_needed), prefs.showNeeded, prefs::setShowNeeded, subtitle = stringResource(R.string.settings_show_needed_detail), divider = true)
                SwitchRow(stringResource(R.string.settings_new_cleared), prefs.newCleared, prefs::setNewCleared, subtitle = stringResource(R.string.settings_new_cleared_detail), divider = true)
                SwitchRow(stringResource(R.string.settings_open_scheduled), prefs.showUpcoming, prefs::setShowUpcoming, subtitle = stringResource(R.string.settings_open_scheduled_detail), divider = true)
                SwitchRow(stringResource(R.string.settings_enter_due), prefs.automaticSchedules, prefs::setAutomaticSchedules, subtitle = stringResource(R.string.settings_enter_due_detail), divider = true)
                // The guide's tips on Budget; the rest of the guide is Learn's page, in More.
                SwitchRow(stringResource(R.string.guide_tips), prefs.guideTips, prefs::setGuideTips, subtitle = stringResource(R.string.guide_tips_detail))
            }
        }
        item {
            Choice(stringResource(R.string.settings_open_on), prefs.startPage, listOf("budget" to stringResource(R.string.tab_budget), "transactions" to stringResource(R.string.settings_all_transactions)), prefs::setStartPage)
            Text(stringResource(R.string.settings_open_on_detail), Modifier.padding(top = 6.dp, start = 4.dp), style = MaterialTheme.typography.bodySmall, color = ur.muted)
        }
        item { SectionTitle(stringResource(R.string.settings_backups)) }
        item {
            ListCard {
                ListRow(stringResource(R.string.settings_export_backup), subtitle = stringResource(R.string.settings_export_backup_detail), icon = Icons.Outlined.FileUpload, onClick = exportFile, divider = true)
                ListRow(stringResource(R.string.settings_import_backup), subtitle = stringResource(R.string.settings_import_backup_detail), icon = Icons.Outlined.FileDownload, onClick = importFile)
            }
        }
        item { SectionTitle(stringResource(R.string.settings_imports)) }
        item {
            ListCard {
                ListRow(stringResource(R.string.import_bank_file), subtitle = stringResource(R.string.import_bank_file_detail), icon = Icons.Outlined.FileOpen, onClick = { edit("bankImport", null) }, divider = true)
                ListRow(stringResource(R.string.sms_title), subtitle = stringResource(R.string.sms_detail), icon = Icons.Outlined.Sms, onClick = { navigate("Bank messages") }, divider = true)
                ListRow(stringResource(R.string.import_ynab), subtitle = stringResource(R.string.import_ynab_detail), icon = Icons.Outlined.FileDownload, onClick = { edit("ynabImport", null) })
            }
        }
        item { SectionTitle(stringResource(R.string.csv_exports), stringResource(R.string.spreadsheets_and_ynab_can_read_both_files)) }
        item { CsvExports(vm) }
        item { SectionTitle(stringResource(R.string.tab_more)) }
        item {
            ListCard {
                ListRow(stringResource(R.string.page_library), subtitle = stringResource(R.string.page_library_detail), icon = Icons.Outlined.FolderOpen, onClick = { navigate("Budget library") }, divider = true)
                ListRow(stringResource(R.string.page_account_sync), subtitle = stringResource(R.string.page_account_sync_detail), icon = Icons.Outlined.CloudSync, onClick = { navigate("Account & sync") }, divider = true)
                ListRow(stringResource(R.string.widget_settings_title), subtitle = stringResource(R.string.widget_settings_detail), icon = Icons.Outlined.Widgets, onClick = { navigate("Widgets") }, divider = true)
                FeedbackRow(divider = true)
                RateRow()
            }
        }
        item { SectionTitle(stringResource(R.string.settings_privacy_data)) }
        item { PrivacyCard(prefs) { vm.service("account_open", JSONObject().put("next", "/privacy/app/")) } }
        item {
            Text(stringResource(R.string.settings_footer, budget.text("name")),
                Modifier.padding(top = 8.dp, start = 4.dp, end = 4.dp), style = MaterialTheme.typography.bodySmall, color = ur.muted)
        }
    }
    if (dialog == "budget") BudgetSettingsDialog(budget, vm) { dialog = "" }
    if (dialog == "flags") FlagNamesDialog(budget, vm) { dialog = "" }
}

/** The register and the plan as CSV files, in the columns YNAB reads (ynab.rs): on the desktop and the iPhone too. */
private enum class CsvExport(val method: String, val file: String, val title: Int, val detail: Int, val done: Int, val icon: androidx.compose.ui.graphics.vector.ImageVector) {
    Register("exportRegister", "urbudget-register.csv", R.string.register, R.string.every_transaction_in_ynab_s_register_columns, R.string.register_exported, Icons.Outlined.TableRows),
    Plan("exportPlan", "urbudget-plan.csv", R.string.ynab_plan, R.string.assigned_activity_and_available_for_each, R.string.plan_exported, Icons.Outlined.GridOn),
}

@Composable
private fun CsvExports(vm: BudgetViewModel) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val toast = LocalToast.current
    // Asks before the file leaves while amounts are hidden (AmountPrivacy).
    val realValues = rememberRealValues()
    realValues.Host()
    // Which file the system's picker is open for: Android may put the app away meanwhile.
    var picking by rememberSaveable { mutableStateOf("") }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/csv")) { uri ->
        val export = CsvExport.entries.firstOrNull { it.name == picking }
        picking = ""
        if (uri == null || export == null) return@rememberLauncherForActivityResult
        val resolver = context.applicationContext.contentResolver
        val failed = context.getString(R.string.export_destination_failed)
        scope.launch {
            try {
                val content = vm.await(export.method, JSONObject()).getOrThrow().text("items")
                withContext(Dispatchers.IO) { replacing { mode -> resolver.openOutputStream(uri, mode) }?.bufferedWriter()?.use { it.write(content) } ?: error(failed) }
                toast(Words[export.done], false)
            } catch (cancel: kotlinx.coroutines.CancellationException) {
                throw cancel
            } catch (failure: Throwable) {
                vm.notifyError(failure.message ?: failed)
            }
        }
    }
    ListCard {
        CsvExport.entries.forEachIndexed { index, export ->
            ListRow(stringResource(export.title), subtitle = stringResource(export.detail), icon = export.icon, divider = index < CsvExport.entries.lastIndex,
                onClick = { realValues.ask(RealValues.Export) { picking = export.name; picker.launch(export.file) } })
        }
    }
}

/** The getting-started guide as the phone apps open it: urbudget.app's copy without site navigation, checkout or account links. */
internal const val GUIDE_PATH = "/getting-started/app/"

/** The way to the website's guide, at the foot of Learn's page. */
@Composable
internal fun HowThisWorksRow(divider: Boolean = false, open: () -> Unit) =
    ListRow(stringResource(R.string.help_how_this_works), subtitle = stringResource(R.string.help_how_this_works_detail), icon = Icons.AutoMirrored.Outlined.HelpOutline, onClick = open, divider = divider)

/** Where Settings sends people outside the app: the support address and UrBudget's page on Google Play. */
internal object AppLinks {
    const val SUPPORT = "support@urbudget.app"
    /** The released app's id whatever build this is: a debug or preview build's own id has no page. */
    private const val PLAY_ID = "app.urbudget"
    const val PLAY_APP = "market://details?id=$PLAY_ID"
    const val PLAY_WEB = "https://play.google.com/store/apps/details?id=$PLAY_ID"

    /** A new email to support that says only which app and version it's from. Its subject stays in English for whoever reads it. */
    fun feedbackMail(version: String) =
        "mailto:$SUPPORT?subject=" + java.net.URLEncoder.encode("UrBudget feedback (Android $version)", "UTF-8").replace("+", "%20")
}

/** Starts an email to support. With no mail app on the phone the address is copied instead, and a message says so. */
@Composable
internal fun FeedbackRow(divider: Boolean = false) {
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    val toast = LocalToast.current
    val copied = stringResource(R.string.feedback_no_mail, AppLinks.SUPPORT)
    ListRow(stringResource(R.string.feedback_title), subtitle = stringResource(R.string.feedback_detail, AppLinks.SUPPORT), icon = Icons.Outlined.MailOutline, divider = divider, onClick = {
        runCatching { context.startActivity(Intent(Intent.ACTION_SENDTO, Uri.parse(AppLinks.feedbackMail(BuildConfig.VERSION_NAME)))) }
            .onFailure { clipboard.setText(AnnotatedString(AppLinks.SUPPORT)); toast(copied, false) }
    })
}

/** Opens UrBudget's page on Google Play, where a review is written: in the Play app, or in a browser without it. */
@Composable
internal fun RateRow(divider: Boolean = false) {
    val context = LocalContext.current
    ListRow(stringResource(R.string.rate_title), subtitle = stringResource(R.string.rate_detail), icon = Icons.Outlined.StarOutline, divider = divider, onClick = {
        runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(AppLinks.PLAY_APP)).setPackage("com.android.vending")) }
            .recoverCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(AppLinks.PLAY_WEB))) }
    })
}

/** As the desktop's Privacy & data: the switch for the anonymous usage counts (UsageCounts), then the policy. */
@Composable
internal fun PrivacyCard(prefs: UiPreferences, openPolicy: () -> Unit) {
    ListCard {
        // On this device alone (AmountPrivacy): never in the budget, a backup or sync.
        SwitchRow(stringResource(R.string.settings_hide_amounts), prefs.hideAmounts, prefs::setHideAmounts, subtitle = stringResource(R.string.settings_hide_amounts_help),
            divider = true, subtitleLines = Int.MAX_VALUE)
        // What it sends is read whole, not cut off after three lines.
        SwitchRow(stringResource(R.string.settings_usage_counts), prefs.usageCounts, prefs::setUsageCounts, subtitle = stringResource(R.string.settings_usage_counts_detail), divider = true,
            subtitleLines = Int.MAX_VALUE)
        OptionalReports(prefs)
        ListRow(stringResource(R.string.settings_privacy), subtitle = stringResource(R.string.settings_privacy_detail), icon = Icons.Outlined.Shield, onClick = openPolicy)
    }
}

/**
 * A schedule in the transaction editor, with how often it repeats. One that's due (dated today or
 * earlier) is entered as soon as it's saved, as the desktop does (Register.tsx's saveSchedule).
 */
@Composable
internal fun ScheduleDialog(opened: JSONObject?, budget: JSONObject, vm: BudgetViewModel, close: () -> Unit) {
    val openedBudget = remember { budget }
    // One with no id is a new schedule filled in from a payment that repeats already (scheduleStart).
    val original = opened?.takeIf { it.text("id").isNotEmpty() }
    val id = remember { original?.text("id") ?: UUID.randomUUID().toString() }
    var frequency by remember { mutableStateOf(opened?.text("frequency")?.ifBlank { null } ?: "monthly") }
    var paused by remember { mutableStateOf(original?.optBoolean("paused") ?: false) }
    // A new schedule's transaction says nothing of its account or amount: the form starts those as a new transaction's, on the usual account and as money out.
    val transaction = remember { (original?.optJSONObject("transaction")?.copyJson()
        ?: (opened?.optJSONObject("transaction")?.copyJson() ?: JSONObject().put("status", "uncleared")).put("id", "schedule:$id")).put("date", opened?.text("nextDate")?.ifBlank { null } ?: LocalDate.now().plusDays(1).toString()) }
    retainEditorDraft(vm, "schedule", openedBudget, JSONObject().put("id", id).put("frequency", frequency).put("paused", paused))
    TransactionDialog(transaction, budget, "", vm, close = close, changedOutside = changed(frequency, paused), saveOverride = { record ->
        val date = record.text("date")
        val today = LocalDate.now().toString()
        // Due, it's entered in the same change (one Undo). `only`: this schedule's occurrences due by
        // today, each on its own date, and no other schedule's (`selected` would enter one, dated
        // today, whatever date was just saved).
        val entering = if (!paused && date <= today) listOf("applySchedules" to JSONObject().put("through", today).put("only", id)) else emptyList()
        vm.saveSchedule(JSONObject().put("id", id).put("transaction", record).put("nextDate", date)
            .put("anchorDate", opened?.takeIf { it.text("nextDate") == date }?.text("anchorDate")?.ifBlank { null } ?: date).put("frequency", frequency).put("paused", paused), entering)
    }, dialogTitle = if (original == null) stringResource(R.string.schedule_new) else stringResource(R.string.schedule_edit), // Its payee's category is suggested, unless it came with one.
        fresh = original == null && transaction.rows("splits").firstOrNull()?.text("categoryId").isNullOrEmpty(), extraFields = { dropDraft ->
        Choice(stringResource(R.string.schedule_repeat), frequency, remember(languageKey()) { frequencies() }, { frequency = it })
        ListCard { SwitchRow(stringResource(R.string.schedule_paused), paused, { paused = it }) }
        if (!paused) Text(stringResource(R.string.schedule_due_entered_on_save), style = MaterialTheme.typography.bodySmall, color = ur.muted)
        // Deleted, the form's draft of the schedule's transaction goes with it.
        if (original != null) TextButton({ withCurrentBudget(openedBudget, vm) { vm.deleteSchedule(id); dropDraft(); close() } }) { Text(stringResource(R.string.schedule_delete), color = ur.negative) }
    })
}

// The shared service owns both switches. Don't restore a remembered choice after
// process death or a change of display. Read the committed state again.
@Composable
internal fun OptionalReports(prefs: UiPreferences, welcome: Boolean = false) {
    var state by remember { mutableStateOf<JSONObject?>(null) }
    var busy by remember { mutableStateOf(false) }
    var failed by remember { mutableStateOf(false) }
    var expanded by rememberSaveable { mutableStateOf(false) }
    var confirm by remember { mutableStateOf("") }
    val scope = rememberCoroutineScope()
    fun submit(action: String, enabled: Boolean = false) {
        if (busy) return
        busy = true
        confirm = ""
        if (action == "off") prefs.setUsageCounts(false)
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    NativeServices.call("reporting", JSONObject().put("action",action).put("enabled",enabled)) as JSONObject
                }
            }
            result.onSuccess { state = it }
            failed = result.isFailure
            busy = false
        }
    }
    LaunchedEffect(Unit) { submit("status") }
    if (failed) ListRow(stringResource(R.string.reports_retry), onClick = { submit("status") })
    val data = state ?: return
    if (data.optBoolean("hidden")) return
    if (welcome && (!prefs.usageCounts || data.optBoolean("asked") && !data.optBoolean("product") && !data.optBoolean("diagnostics"))) return
    val pending = data.optBoolean("pendingDeletion") || (!data.optBoolean("collecting") && (data.optBoolean("product") || data.optBoolean("diagnostics")))
    LaunchedEffect(pending) {
        if (pending) {
            kotlinx.coroutines.delay(5_000)
            submit("status")
        }
    }
    val labels = data.optJSONObject("labels") ?: return
    fun label(key: String) = labels.optString(key)
    ListRow(label("title"), icon = Icons.Outlined.Shield, onClick = { expanded = !expanded })
    if (!expanded) return
    for (key in listOf("product","diagnostics")) {
        SwitchRow(label(key),data.optBoolean(key),{ submit(key,it) },enabled = !busy,
            subtitle = label(key+"Help"),subtitleLines = Int.MAX_VALUE,divider = true)
    }
    if (data.optBoolean("pendingDeletion")) ListRow(label("pending"), subtitle = label("retry"), onClick = { submit("retry") })
    if (!data.optBoolean("collecting") && (data.optBoolean("product") || data.optBoolean("diagnostics"))) ListRow(label("paused"))
    var show by remember { mutableStateOf(false) }
    ListRow(label("view"),subtitle = label("example")+" · reports × 1 · saveFast × 2",onClick = { show = !show })
    if (show) {
        val queue = data.optJSONArray("queue")
        Text(if (queue == null || queue.length()==0) label("empty") else queue.toString(2),
            modifier = Modifier.padding(16.dp), style = MaterialTheme.typography.bodySmall)
    }
    if (!data.optBoolean("asked") && prefs.usageCounts) ListRow(label("decline"),onClick={ submit("decline") })
    if (welcome) return
    ListRow(label("off"),onClick = { submit("off") })
    for (key in listOf("reset","delete")) ListRow(label(key),onClick = { confirm = key })
    if (confirm.isNotEmpty()) AlertDialog(onDismissRequest = { confirm = "" },
        title = { Text(label(confirm)+"?") },
        confirmButton = { TextButton({ submit(confirm) },enabled = !busy) { Text(label(confirm)) } },
        dismissButton = { TextButton({ confirm = "" }) { Text(stringResource(R.string.common_cancel)) } })
}
