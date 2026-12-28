package app.urbudget.nativeapp.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.urbudget.nativeapp.*
import app.urbudget.nativeapp.R
import androidx.compose.ui.res.stringResource
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.time.LocalDate

@Composable
internal fun LibraryScreen(budget: JSONObject?, vm: BudgetViewModel, importFile: () -> Unit, exportFile: () -> Unit) {
    val state by vm.state.collectAsStateWithLifecycle()
    val syncStatus by NativeServices.syncStatus.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var drafts by remember(syncStatus?.text("email")) { mutableStateOf<List<JSONObject>>(emptyList()) }
    var revision by remember { mutableIntStateOf(0) }
    // The library as last read is kept, so coming back opens on it whole (taking no taps until it's read
    // again); the first time, the page waits for it rather than showing an empty list of budgets that
    // then fills. Read again each visit, and whenever the budget, sync or an action here changes it.
    // Not on every new sync status (one comes with each save): only a sync pass ending, or budgets
    // starting or ending waiting to sync, change what the library shows.
    val syncPass = syncStatus?.optJSONObject("sync")?.optJSONObject("last")?.optString("at").orEmpty() to (syncStatus?.optBoolean("libraryPending") == true)
    val page = rememberPage(vm, "library", Unit, budget, Fresh.of(revision), Fresh.of(syncPass), Fresh.of(languageKey()), remember { Fresh.of(Any()) }) { readLibrary(budget != null) }
    val loaded = page.value != null
    val canManage = page.value?.canManage == true
    val entries = page.value?.entries.orEmpty()
    LaunchedEffect(entries) { SavedViews.forgetPurged(SavedViews.PreferenceStore(context), entries) }
    val backups = page.value?.backups.orEmpty()
    val keep = page.value?.keep ?: "0"
    val token = page.value?.token.orEmpty()
    // `read_recovery`'s reply ({budget, matches}) when an edit couldn't be saved.
    val recovery = page.value?.recovery
    var restoreToken by remember { mutableStateOf("") }
    var dialog by remember { mutableStateOf("") }
    var selected by remember { mutableStateOf<JSONObject?>(null) }
    var localOnly by remember { mutableStateOf(false) }
    var name by remember { mutableStateOf("") }
    var currency by remember { mutableStateOf(budget?.text("currency") ?: "SAR") }
    var template by remember { mutableStateOf(DEFAULT_TEMPLATE) }
    val currencies = remember(languageKey()) { currencyChoices(budget?.text("currency") ?: "SAR") }
    val defaultName = stringResource(R.string.welcome_default_name)
    var asOf by remember { mutableStateOf(LocalDate.now().toString()) }
    var exportPath by remember { mutableStateOf<String?>(null) }
    var notice by remember { mutableStateOf<String?>(null) }
    // Asks before the file leaves while amounts are hidden (AmountPrivacy).
    val realValues = rememberRealValues()
    realValues.Host()
    val exportBackup = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        val path = exportPath
        if (uri != null && path != null) scope.launch {
            runCatching { withContext(Dispatchers.IO) {
                val source = File(path).canonicalFile
                require(source.toPath().startsWith(context.filesDir.canonicalFile.toPath()) && source.isFile)
                replacing { mode -> context.contentResolver.openOutputStream(uri, mode) }?.use { output -> source.inputStream().use { it.copyTo(output) } } ?: error(context.getString(R.string.library_save_backup_failed))
            } }.onSuccess { notice = context.getString(R.string.library_backup_exported) }.onFailure { vm.notifyError(it.message ?: context.getString(R.string.library_export_backup_failed)) }
            exportPath = null
        }
    }
    // The unsaved changes as a budget, written whole to the file the person picks (off the main thread: it can be large).
    var recoveryExport by remember { mutableStateOf<JSONObject?>(null) }
    val exportRecovery = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        val kept = recoveryExport
        if (uri != null && kept != null) scope.launch {
            runCatching { withContext(Dispatchers.IO) {
                val text = kept.toString(2)
                replacing { mode -> context.contentResolver.openOutputStream(uri, mode) }?.use { it.write(text.toByteArray(Charsets.UTF_8)) } ?: error(context.getString(R.string.library_save_backup_failed))
            } }.onSuccess { notice = context.getString(R.string.library_unsaved_exported) }.onFailure { vm.notifyError(it.message ?: context.getString(R.string.library_export_backup_failed)) }
        }
        recoveryExport = null
    }
    // Learn's practice budget: listed after the person's own, named as what it is, and never offered to sync.
    val practiceId = LocalPreferences.current.practiceBudget
    val setup = LocalSetup.current
    var sharing by remember { mutableStateOf(false) }
    var focusedBudget by remember { mutableStateOf("") }
    val account = syncStatus?.text("email").orEmpty()
    if (sharing && account.isNotEmpty()) SharedBudgetsScreen(vm, account, syncStatus?.optJSONObject("sync")?.optBoolean("unlocked") == true, focus = focusedBudget) { sharing = false }
    var recoveredId by remember(account) { mutableStateOf("") }
    var previous by remember { mutableStateOf("") }
    fun review(id: String, recovered: Boolean = false) {
        vm.service("editor_recovery", JSONObject().put("budgetId", id)) { reply ->
            if (NativeServices.syncStatus.value?.text("email").orEmpty() == account) {
                drafts = (reply as? JSONArray)?.objects().orEmpty()
                recoveredId = if (recovered) id else ""
                notice = if (!recovered && drafts.isEmpty()) context.getString(R.string.no_unfinished_edits) else null
            }
        }
    }
    fun recover(entry: JSONObject, secret: String? = null) {
        if (entry.optBoolean("previousKey") && secret == null) {
            selected = entry
            dialog = "previousKey"
            return
        }
        vm.service("library_recover", JSONObject().put("id", entry.text("id")).put("previousSecret", secret)) { result ->
            revision++
            (result as? JSONObject)?.text("recoveredId")?.takeIf { it.isNotEmpty() }?.let { review(it, recovered = true) }
        }
    }
    LaunchedEffect(account) { drafts = emptyList(); previous = ""; selected = null; dialog = "" }
    if (dialog == "previousKey") AlertDialog(onDismissRequest = { dialog = ""; previous = "" },
        title = { Text(stringResource(R.string.library_recover_copy)) },
        text = { FilledField(previous, { previous = it }, Modifier.fillMaxWidth(), label = { Text(stringResource(R.string.library_previous_secret)) },
            visualTransformation = androidx.compose.ui.text.input.PasswordVisualTransformation(), singleLine = true) },
        confirmButton = { TextButton({ selected?.let { recover(it, previous) }; previous = ""; dialog = "" }, enabled = previous.isNotBlank()) { Text(stringResource(R.string.common_open)) } },
        dismissButton = { TextButton({ previous = ""; dialog = "" }) { Text(stringResource(R.string.common_cancel)) } })
    @Composable fun BudgetRow(entry: JSONObject, divider: Boolean = true) {
        val current = entry.optBoolean("current")
        val practice = practiceId.isNotEmpty() && entry.text("id") == practiceId
        val trashed = entry.text("lifecycle") in setOf("trashed", "purged")
        val recovery = entry.text("lifecycle") == "recovery"
        val access = entry.optJSONObject("access")
        val readable = entry.text("closed").isEmpty()
        val manageable = access?.optBoolean("canManage", true) != false
        val resuming = trashed && entry.text("status") == "waiting"
        val remote = entry.text("availability") in setOf("remote", "evicted")
        val missing = entry.optBoolean("missing") && !remote
        val account = entry.text("scope") == "account"
        // Brief 01: made by a newer UrBudget, it stays closed here; every other budget still opens.
        val updateRequired = entry.optBoolean("updateRequired") && !trashed
        var menu by remember { mutableStateOf(false) }
        Box {
            val role = access?.optString("roleLabel")?.takeIf { readable && it.isNotBlank() }
            val status = when {
                updateRequired -> R.string.library_update_required
                resuming -> R.string.sync_state_waiting
                trashed -> R.string.library_trash
                !readable -> R.string.sync_status_paused
                recovery -> R.string.library_recover_by_tapping
                entry.optBoolean("pending") -> R.string.sync_state_waiting
                remote -> R.string.library_available_online
                current -> R.string.library_open_now
                missing -> R.string.library_file_missing
                else -> R.string.library_on_device
            }
            val subtitle = listOfNotNull(
                role,
                if (practice) stringResource(R.string.guide_practice_budget) else null,
                entry.text("currency").takeUnless { updateRequired || it.isBlank() },
                stringResource(status)
            ).joinToString(" · ")
            ListRow(listOf(entry.text("name"), entry.text("copyLabel")).filter(String::isNotBlank).joinToString(" · "), subtitle = subtitle,
                icon = Icons.Outlined.AccountBalanceWallet, iconTint = if (current) ur.accent else ur.text2, iconFill = if (current) ur.accentSoft else ur.zeroSoft,
                onClick = { if (recovery && readable && !state.busy) recover(entry) else if (current && readable && manageable) dialog = "settings" else if (current && role != null) { focusedBudget = entry.text("id"); sharing = true } else if (readable && !state.busy && !missing && !trashed && !recovery && !updateRequired) vm.service("library_open", JSONObject().put("id", entry.text("id"))) },
                onLongClick = { menu = true }, chevron = !current,
                trailing = if (current) ({ TagChip(stringResource(R.string.library_open_chip), fill = ur.accentSoft, color = ur.accent) }) else null, divider = divider)
            UrMenu(menu, { menu = false }) {
                UrMenuItem(text = { Text(stringResource(R.string.common_open)) }, leadingIcon = { Icon(Icons.Outlined.FolderOpen, null) }, enabled = readable && !state.busy && !missing && !trashed && !recovery && !updateRequired,
                    onClick = { menu = false; vm.service("library_open", JSONObject().put("id", entry.text("id"))) })
                if (role != null && !trashed) UrMenuItem(text = { Text(stringResource(R.string.household_sharing)) }, leadingIcon = { Icon(Icons.Outlined.Group, null) }, onClick = { menu = false; focusedBudget = entry.text("id"); sharing = true })
                if (!recovery && !missing && !remote && access?.optBoolean("canWrite", true) != false) UrMenuItem(text = { Text(stringResource(R.string.library_unfinished_edits)) }, onClick = {
                    menu = false; review(entry.text("id"))
                })
                if (readable && manageable && entry.text("lifecycle") == "trashed" && !resuming) UrMenuItem(text = { Text(stringResource(R.string.common_restore)) }, onClick = {
                    menu = false; vm.service("library_restore", JSONObject().put("id", entry.text("id"))) { revision++ }
                })
                if (readable && account && !trashed && !remote && !entry.optBoolean("pending")) UrMenuItem(text = { Text(stringResource(R.string.library_remove_download)) }, onClick = {
                    menu = false; vm.service("library_evict", JSONObject().put("id", entry.text("id"))) { revision++ }
                })
                if ((recovery && readable) || (readable && manageable && trashed && !missing && !remote)) UrMenuItem(text = { Text(stringResource(R.string.library_recover_copy)) }, onClick = {
                    menu = false; recover(entry)
                })
                if (syncStatus?.optJSONObject("sync")?.optInt("protocol") == 2 && !account && !trashed && !recovery && !practice) UrMenuItem(text = { Text(stringResource(R.string.library_add_account)) }, onClick = {
                    menu = false; vm.service("sync_enable", JSONObject().put("enabled", true).put("ids", JSONArray().put(entry.text("id")))) { revision++ }
                })
                if (manageable && !trashed && !recovery) UrMenuItem(text = { Text(stringResource(R.string.library_move_trash), color = ur.negative) }, leadingIcon = { Icon(Icons.Outlined.DeleteOutline, null, tint = ur.negative) },
                    enabled = !state.busy, onClick = { menu = false; selected = entry; dialog = "delete" })
                if (deviceTrash(entry)) UrMenuItem(text = { Text(stringResource(R.string.library_delete_forever), color = ur.negative) }, leadingIcon = { Icon(Icons.Outlined.DeleteForever, null, tint = ur.negative) },
                    enabled = !state.busy, onClick = { menu = false; selected = entry; dialog = "purge" })
            }
        }
    }
    /** [rows], each with what else it offers under it; [more] when something follows them in the card. */
    @Composable fun ColumnScope.BudgetRows(rows: List<JSONObject>, more: Boolean) {
        rows.forEach { entry -> key(entry.text("id")) {
            val saved = entry.optBoolean("recoveryCopy") && entry.text("closed").isBlank()
            val divider = more || entry !== rows.last()
            Box(Modifier.heldBack(page)) { BudgetRow(entry, divider = divider || saved) }
            if (saved) ListRow(stringResource(R.string.library_review_saved_work), icon = Icons.Outlined.EditNote, titleColor = ur.accent, chevron = false, divider = divider,
                onClick = { if (!state.busy) review(entry.text("id")) })
        } }
    }
    @Composable fun SharingRow(divider: Boolean) {
        if (account.isNotEmpty() && entries.any { it.optJSONObject("access") != null })
            ListRow(stringResource(R.string.cloud_household), icon = Icons.Outlined.Group, divider = divider, onClick = {
                focusedBudget = entries.firstOrNull { it.optBoolean("current") }?.text("id").orEmpty()
                sharing = true
            })
    }
    PageContent(page) { PageList(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = Gutter, end = Gutter, top = 4.dp, bottom = DockRoom), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        // Under the page's bar: where a slow read says so, the same height whether it shows or not.
        item(key = "progress") { PageProgress(page) }
        page.error?.let { item(key = "error") { PageError(it, page.retry, pageItem()) } }
        if (!loaded && page.error == null) item(key = "loading") { DelayedSpinner(Modifier.fillMaxWidth().height(240.dp)) }
        if (recoveredId.isNotEmpty()) item(key = "recovered") {
            PrimaryButton(stringResource(R.string.library_open_copy), {
                vm.service("library_open", JSONObject().put("id", recoveredId))
            }, pageItem().fillMaxWidth(), enabled = !state.busy)
        }
        if (drafts.isNotEmpty()) {
            item(key = "drafts:title") { Box(pageItem()) { SectionTitle(stringResource(R.string.unfinished_edits)) } }
            item(key = "drafts") {
                ListCard(pageItem().animateContentSize()) {
                    drafts.forEach { draft -> key(draft.text("editorId")) {
                        val review = draft.optJSONObject("review")
                        fun answer(method: String, more: JSONObject.() -> Unit = {}, done: () -> Unit = {}) {
                            if (!state.busy) vm.service(method, JSONObject().put("budgetId", draft.getString("budgetId")).put("id", draft.getString("editorId")).put("epoch", draft.getString("epoch")).apply(more)) {
                                drafts = drafts.filter { it !== draft }; done()
                            }
                        }
                        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            if (!AmountPrivacy.hidden) Text(review?.text("summary").orEmpty(), style = MaterialTheme.typography.bodyLarge, color = ur.text)
                            Text(review?.text("note").orEmpty(), style = MaterialTheme.typography.bodySmall, color = ur.muted)
                            FlowRow(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                if (review?.optBoolean("canResume") == true && !AmountPrivacy.hidden) SmallAction(stringResource(R.string.library_resume_purchase), {
                                    answer("editor_resume", { put("revision", review.getString("revision")) }) { revision++; notice = context.getString(R.string.library_saved_private) }
                                }, primary = true)
                                SmallAction(stringResource(R.string.library_discard_edits), { answer("editor_discard") })
                            }
                        }
                        if (draft !== drafts.last()) Hairline(start = 16.dp)
                    } }
                }
            }
        }
        notice?.let { item(key = "notice") { Notice(it, pageItem(), tone = "positive", icon = Icons.Outlined.CheckCircle) } }
        if (loaded) {
        // A section for each kind of budget once there's more than one: saved work to look at, the
        // person's own (with New budget), and the ones shared with them.
        val kinds = entries.filterNot(::inTrash).sortedBy { it.text("id") == practiceId }.groupBy { it.text("group").ifBlank { "mine" } }
        val attention = kinds["attention"].orEmpty(); val guest = kinds["guest"].orEmpty(); val mine = kinds.filterKeys { it != "attention" && it != "guest" }.values.flatten()
        if (attention.isNotEmpty()) {
            item(key = "attention:title") { Box(pageItem()) { SectionTitle(attention.first().text("groupTitle")) } }
            item(key = "attention") { ListCard(pageItem().animateContentSize()) { BudgetRows(attention, more = false) } }
        }
        item(key = "budgets:title") {
            val alone = attention.isEmpty() && guest.isEmpty()
            Box(pageItem()) { SectionTitle(mine.firstOrNull()?.text("groupTitle")?.takeUnless { alone || it.isBlank() } ?: stringResource(R.string.library_budgets), stringResource(R.string.library_budgets_detail)) }
        }
        item(key = "budgets") {
            // A budget added, opened elsewhere or moved to the trash grows or shrinks the card rather than jumping it.
            // Its rows act on the budgets as read: not while they're read again. New budget stays live.
            ListCard(pageItem().animateContentSize()) {
                BudgetRows(mine, more = true)
                if (guest.isEmpty()) SharingRow(divider = true)
                if (budget == null) ListRow(stringResource(R.string.page_account_sync), icon = Icons.Outlined.CloudSync, divider = true,
                    onClick = { PageRequests.page.value = "Account & sync" })
                ListRow(stringResource(R.string.library_new_budget), icon = Icons.Outlined.Add, titleColor = ur.accent, onClick = { if (!state.busy) { name = defaultName; currency = budget?.text("currency") ?: "SAR"; template = DEFAULT_TEMPLATE; dialog = "new" } }, chevron = false)
            }
        }
        if (guest.isNotEmpty()) {
            item(key = "guest:title") { Box(pageItem()) { SectionTitle(guest.first().text("groupTitle")) } }
            item(key = "guest") { ListCard(pageItem().animateContentSize()) { BudgetRows(guest, more = account.isNotEmpty()); SharingRow(divider = false) } }
        }
        item(key = "help") { Text(stringResource(R.string.library_help), pageItem().padding(horizontal = 4.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall) }
        val trash = entries.filter(::inTrash)
        if (trash.isNotEmpty()) {
            item(key = "trash:title") { Box(pageItem()) { SectionTitle(stringResource(R.string.library_trash), stringResource(R.string.library_trash_detail)) } }
            item(key = "trash") {
                ListCard(pageItem().animateContentSize().heldBack(page)) {
                    val device = trash.count(::deviceTrash)
                    if (device > 0) ListRow(stringResource(R.string.library_empty_trash), subtitle = countText(R.plurals.library_empty_trash_detail, device), icon = Icons.Outlined.DeleteForever,
                        iconTint = ur.negative, iconFill = ur.negativeSoft, titleColor = ur.negative, chevron = false, divider = true, onClick = { if (!state.busy) dialog = "empty" })
                    trash.forEach { entry -> key(entry.text("id")) { BudgetRow(entry, divider = entry !== trash.last()) } }
                }
            }
        }
        if (canManage) item(key = "start:title") { Box(pageItem()) { SectionTitle(stringResource(R.string.library_start_new)) } }
        if (canManage) item(key = "start") {
            val freshName = stringResource(R.string.library_fresh_name, budget?.text("name").orEmpty())
            ListCard(pageItem()) {
                ListRow(stringResource(R.string.library_fresh_start), subtitle = stringResource(R.string.library_fresh_start_detail),
                    icon = Icons.Outlined.AutoAwesome, onClick = { if (!state.busy && budget != null) { name = freshName; asOf = LocalDate.now().toString(); dialog = "fresh" } })
            }
        }
        // An edit that couldn't be saved, kept in the recovery file: put back as one change Undo takes back
        // (`restore_recovery`) while the budget is still the one it was made on, exported, or let go.
        recovery?.let { kept ->
            val matches = kept.optBoolean("matches")
            item(key = "unsaved:title") { Box(pageItem()) { SectionTitle(stringResource(R.string.library_unsaved_title)) } }
            item(key = "unsaved:notice") {
                Notice(stringResource(if (matches) R.string.library_unsaved_message else R.string.library_unsaved_changed_message), pageItem(), icon = Icons.Outlined.WarningAmber)
            }
            item(key = "unsaved") {
                ListCard(pageItem().heldBack(page)) {
                    if (matches) ListRow(stringResource(R.string.library_unsaved_restore), icon = Icons.Outlined.Restore, chevron = false, divider = true, onClick = {
                        if (!state.busy) vm.restoreRecovery { notice = context.getString(R.string.library_unsaved_restored); revision++ }
                    })
                    ListRow(stringResource(R.string.library_unsaved_export), icon = Icons.Outlined.FileUpload, chevron = false, divider = true, onClick = {
                        recoveryExport = kept.getJSONObject("budget")
                        realValues.ask(RealValues.Export) { exportRecovery.launch("UrBudget-unsaved-changes-${LocalDate.now()}.json") }
                    })
                    ListRow(stringResource(R.string.library_unsaved_keep), icon = Icons.Outlined.Cancel, iconTint = ur.negative, iconFill = ur.negativeSoft, titleColor = ur.negative,
                        chevron = false, onClick = { if (!state.busy) dialog = "discard" })
                }
            }
        }
        page.value?.backupError?.let { item(key = "backup-error") { PageError(it, { revision++ }, pageItem()) } }
        if (canManage) item(key = "backups:title") { Box(pageItem()) { SectionTitle(stringResource(R.string.library_backups), stringResource(R.string.library_backups_detail)) } }
        item(key = "backups:actions") {
            ListCard(pageItem()) {
                if (canManage) ListRow(stringResource(R.string.library_create_backup), subtitle = stringResource(R.string.library_create_backup_detail), icon = Icons.Outlined.Backup,
                    onClick = { if (!state.busy && budget != null) vm.service("backup_database") { path -> exportPath = path as? String; revision++; if (exportPath != null) realValues.ask(RealValues.Export) { exportBackup.launch("UrBudget-${LocalDate.now()}.json") } } }, divider = true)
                if (canManage) ListRow(stringResource(R.string.library_export_json), icon = Icons.Outlined.FileUpload, onClick = exportFile, divider = true)
                ListRow(stringResource(R.string.library_import_json), icon = Icons.Outlined.FileDownload, onClick = importFile)
            }
        }
        if (canManage && page.value?.backupError == null) item(key = "backups:keep") { Box(pageItem()) { Choice(stringResource(R.string.library_keep_backups), keep, listOf("0" to stringResource(R.string.library_keep_all)) + listOf("5", "10", "30").map { it to stringResource(R.string.library_keep_newest, it) }, { value -> page.value?.let { read -> page.put(read.copy(keep = value)) }; vm.service("set_backup_retention", JSONObject().put("keep", value.toInt())) }) } }
        if (backups.isNotEmpty()) item(key = "backups") {
            ListCard(pageItem().animateContentSize().heldBack(page)) {
                backups.forEachIndexed { index, backup ->
                    ListRow(backup.text("name"), subtitle = stringResource(R.string.library_size_kib, "${backup.optLong("bytes") / 1024}"), icon = Icons.Outlined.History, iconTint = ur.text2, iconFill = ur.zeroSoft, chevron = false,
                        trailing = { TextButton({ selected = backup; restoreToken = token; dialog = "restore" }, enabled = !state.busy && token.isNotBlank()) { Text(stringResource(R.string.common_restore), fontWeight = FontWeight.SemiBold) } },
                        divider = index < backups.lastIndex)
                }
            }
        }
        item(key = "hint") { Text(stringResource(R.string.library_settings_hint), pageItem().padding(horizontal = 4.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall) }
        }
    } }
    if (dialog == "settings" && budget != null) BudgetSettingsDialog(budget, vm) { dialog = "" }
    if (dialog == "new") FormDialog(stringResource(R.string.create_budget_action), rememberLeave(changed(name, currency, localOnly, template)) { dialog = "" }, enabled = !state.busy && name.isNotBlank() && currency.isNotBlank(), onConfirm = {
        vm.createBudget(name, currency, localOnly = localOnly, template = template); dialog = ""
    }) {
        CheckRow(stringResource(R.string.library_keep_local), localOnly, { localOnly = it })
        Field(name, { name = it }, stringResource(R.string.budget_name))
        Choice(stringResource(R.string.budget_currency), currency, currencies, { currency = it })
        TemplateChoice(template) { template = it }
    }
    if (dialog == "fresh") FormDialog(stringResource(R.string.library_fresh_start), rememberLeave(changed(name, asOf)) { dialog = "" }, stringResource(R.string.library_fresh_create), enabled = !state.busy && name.isNotBlank(), onConfirm = {
        vm.service("fresh_start", JSONObject().put("name", name).put("asOf", asOf)) { id ->
            dialog = ""; revision++
            // Begun from a budget that was set up already, so it isn't asked to finish setting up.
            setup?.setMark(GuideMemory.budgetKey("$id/budget"), SetupMark(card = false))
            vm.service("library_open", JSONObject().put("id", id))
        }
    }) { Field(name, { name = it }, stringResource(R.string.library_fresh_field)); DateField(asOf, { asOf = it }, stringResource(R.string.library_start_date)); Text(stringResource(R.string.library_fresh_help)) }
    if (dialog == "purge" || dialog == "empty") {
        val trash = entries.filter(::deviceTrash)
        val emptied = countText(R.plurals.library_trash_emptied, trash.size)
        val gone = { deleted: List<JSONObject> ->
            // Its bank texts go with it: the phone keeps them by the budget's file.
            scope.launch(Dispatchers.IO) { deleted.forEach { e -> e.text("path").takeIf { it.isNotBlank() && !File(it).exists() }?.let { SmsInbox.get(context).clear(it) } } }
            // And its saved views, for every profile (SavedViews).
            deleted.forEach { SavedViews.forget(SavedViews.PreferenceStore(context), SavedViews.keyOf(it)) }
            dialog = ""; revision++
        }
        AlertDialog(onDismissRequest = { dialog = "" },
            title = { Text(if (dialog == "purge") stringResource(R.string.library_purge_title, selected?.text("name").orEmpty()) else stringResource(R.string.library_empty_trash_title)) },
            text = { Text(if (dialog == "purge") stringResource(R.string.library_purge_message) else countText(R.plurals.library_empty_trash_message, trash.size)) },
            confirmButton = { TextButton({
                val one = selected
                if (dialog == "purge" && one != null) vm.service("library_purge", JSONObject().put("id", one.text("id"))) { gone(listOf(one)) }
                else vm.service("library_empty_trash") { result ->
                    val failed = (result as? JSONObject)?.optJSONArray("failed")?.objects().orEmpty()
                    val left = failed.map { it.text("id") }.toSet()
                    gone(trash.filter { it.text("id") !in left })
                    if (failed.isEmpty()) notice = emptied else vm.notifyError(failed.first().text("error"))
                }
            }, enabled = !state.busy) { Text(stringResource(if (dialog == "purge") R.string.library_delete_forever else R.string.library_empty_trash), color = ur.negative) } },
            dismissButton = { TextButton({ dialog = "" }) { Text(stringResource(R.string.common_cancel)) } })
    }
    if (dialog == "discard") AlertDialog(onDismissRequest = { dialog = "" }, title = { Text(stringResource(R.string.library_unsaved_discard_title)) },
        text = { Text(stringResource(R.string.library_unsaved_discard_message)) },
        confirmButton = { TextButton({
            vm.service("discard_recovery") { dialog = ""; revision++; notice = context.getString(R.string.library_unsaved_discarded) }
        }, enabled = !state.busy) { Text(stringResource(R.string.library_unsaved_discard), color = ur.negative) } },
        dismissButton = { TextButton({ dialog = "" }) { Text(stringResource(R.string.common_cancel)) } })
    if (dialog == "delete" || dialog == "restore") AlertDialog(onDismissRequest = { dialog = "" },
        title = { Text(if (dialog == "delete") stringResource(R.string.library_delete_title, selected?.text("name").orEmpty()) else stringResource(R.string.library_restore_title)) },
        text = { Text(if (dialog == "delete") stringResource(R.string.library_trash_message) else stringResource(R.string.library_restore_message, selected?.text("name").orEmpty())) }, confirmButton = { TextButton({
        if (dialog == "delete") vm.service("library_trash", JSONObject().put("id", selected!!.text("id"))) { dialog = ""; revision++ }
        else vm.service("restore_backup_file", JSONObject().put("path", selected!!.text("path")).put("expectedToken", restoreToken).put("light", true)) { dialog = ""; revision++ }
    }, enabled = !state.busy) { Text(if (dialog == "delete") stringResource(R.string.library_move_trash) else stringResource(R.string.common_restore)) } }, dismissButton = { TextButton({ dialog = "" }) { Text(stringResource(R.string.common_cancel)) } })
}

private fun JSONArray.objects() = (0 until length()).mapNotNull(::optJSONObject)

/** A budget in Trash: listed under Trash, apart from the others. */
private fun inTrash(entry: JSONObject) = entry.text("lifecycle") in setOf("trashed", "purged")

/** A budget in Trash that lives only on this phone: it can be deleted permanently. */
private fun deviceTrash(entry: JSONObject) = entry.text("lifecycle") in setOf("trashed", "recovery") && entry.text("scope") != "account"

/**
 * What the library page last read: its budgets, backups, the token a restore needs, how many backups
 * are kept and the open budget's unsaved changes.
 */
internal data class LibraryRead(
    val entries: List<JSONObject>,
    val canManage: Boolean = false,
    val backups: List<JSONObject> = emptyList(),
    val token: String = "",
    val keep: String = "0",
    val recovery: JSONObject? = null,
    val backupError: String? = null,
)

private suspend fun readLibrary(open: Boolean): LibraryRead = withContext(Dispatchers.IO) {
    loadLibrary(open) { NativeServices.call(it) }
}

/** The catalog belongs to the user. Backup commands apply only to its open entry. */
internal fun loadLibrary(open: Boolean, call: (String) -> Any?): LibraryRead {
    val entries = (call("library_snapshot") as JSONObject).getJSONArray("entries").objects()
    val current = entries.firstOrNull { it.optBoolean("current") }
    if (!open || current == null || current.optJSONObject("access")?.optBoolean("canManage", true) == false)
        return LibraryRead(entries)

    val recovery = runCatching { call("read_recovery") as? JSONObject }.getOrNull()?.takeIf { it.optJSONObject("budget") != null }
    return try {
        val backups = (call("list_backups") as JSONArray).objects()
        val token = (call("native_budget_status") as JSONObject).getString("token")
        LibraryRead(entries, true, backups, token, call("backup_retention").toString(), recovery)
    } catch (error: Exception) {
        if (error is kotlinx.coroutines.CancellationException) throw error
        // Permissions can change between the catalog read and the owner-only read.
        if (error is ServiceError && error.code == "OWNER_REQUIRED") LibraryRead(entries)
        else LibraryRead(entries, canManage = true, recovery = recovery, backupError = EngineCodes.readable(error.message.orEmpty()))
    }
}
