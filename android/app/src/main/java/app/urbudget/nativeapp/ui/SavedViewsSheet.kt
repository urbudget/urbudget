package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.SavedViews
import org.json.JSONObject

/**
 * The register's saved views (SavedViews): a pill beside Dates, and a sheet like the Dates sheet
 * listing the budget's views, with Save, Update, Rename and Delete for the one open. A view of
 * another account opens that account's register ([apply] does).
 */
internal class SavedViewsUi(val scope: SavedViews.Scope?, val store: SavedViews.Store) {
    var revision by mutableIntStateOf(0)
    fun views() = scope?.let { SavedViews.load(store, it) }.orEmpty()
    fun changed() { revision++ }
}

@Composable
internal fun rememberSavedViews(scope: SavedViews.Scope?): SavedViewsUi {
    val context = LocalContext.current
    return remember(scope) { SavedViewsUi(scope, SavedViews.PreferenceStore(context.applicationContext)) }
}

/** The pill: the open view's name, or Views. */
@Composable
internal fun SavedViewsPill(ui: SavedViewsUi, current: String?, open: () -> Unit) {
    val name = remember(ui.revision, current, ui.scope) { ui.views().firstOrNull { it.id == current }?.name }
    if (ui.scope != null) FilterPill(name ?: stringResource(R.string.views_title), name != null, open, Icons.Outlined.BookmarkBorder)
}

@Composable
internal fun SavedViewsSheet(ui: SavedViewsUi, budget: JSONObject, state: SavedViews.State, current: String?, setCurrent: (String?) -> Unit,
                             savable: Boolean, apply: (String, SavedViews.State) -> Unit, refusal: String? = null, names: Map<String, String> = emptyMap(),
                             asking: String? = null, close: () -> Unit) {
    val scope = ui.scope ?: return
    val views = remember(ui.revision) { ui.views() }
    val open = views.firstOrNull { it.id == current }
    val writable = remember(ui.revision) { SavedViews.writable(ui.store, scope) }
    var naming by remember { mutableStateOf<String?>(null) }
    var deleting by remember { mutableStateOf<SavedViews.View?>(null) }
    // [asking]: a view search chose that can't open as saved, met with what choosing it here says.
    var repairing by remember { mutableStateOf(views.firstOrNull { it.id == asking }?.let { it to SavedViews.problems(it, budget) }?.takeIf { it.second.isNotEmpty() }) }
    fun show(view: SavedViews.View) {
        setCurrent(view.id)
        apply(view.id, SavedViews.stateOf(view))
        close()
    }
    UrSheet(close) {
        SheetHeader(stringResource(R.string.views_saved), close, null, null)
        Column(Modifier.padding(horizontal = Gutter).padding(bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (views.isEmpty()) Text(stringResource(R.string.views_none), color = ur.muted, style = MaterialTheme.typography.bodyMedium)
            else ListCard {
                views.forEachIndexed { i, view ->
                    // A view a newer UrBudget saved is listed, with a line saying so; opening it offers no repair.
                    ListRow(view.name, subtitle = if (SavedViews.newer(view)) stringResource(R.string.views_problem_newer) else null, onClick = {
                        val problems = SavedViews.problems(view, budget)
                        if (problems.isEmpty()) show(view) else repairing = view to problems
                    }, chevron = false, divider = i < views.lastIndex,
                        trailing = if (view.id == current) ({ Icon(Icons.Outlined.Check, null, tint = ur.accent) }) else null)
                }
            }
            ListCard {
                ListRow(stringResource(R.string.views_save), titleColor = if (writable && savable) ur.accent else ur.muted, onClick = if (writable && savable) ({ naming = "save" }) else null,
                    chevron = false, divider = open != null && refusal == null)
                // Why Save can't: under Save, above the line that ends its part of the card.
                refusal?.let {
                    Text(it, Modifier.padding(start = 16.dp, end = 16.dp, bottom = 10.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall)
                    if (open != null) Hairline(start = 16.dp)
                }
                if (open != null) {
                    val changed = !SavedViews.shows(open, state)
                    ListRow(stringResource(R.string.views_update, open.name), titleColor = if (changed && writable && savable) ur.accent else ur.muted,
                        onClick = if (changed && writable && savable && !SavedViews.newer(open)) ({ SavedViews.update(ui.store, scope, open.id, state, names); ui.changed() }) else null, chevron = false, divider = true)
                    ListRow(stringResource(R.string.views_rename, open.name), titleColor = if (writable) ur.accent else ur.muted,
                        onClick = if (writable) ({ naming = "rename" }) else null, chevron = false, divider = true)
                    ListRow(stringResource(R.string.views_delete, open.name), titleColor = if (writable) ur.negative else ur.muted,
                        onClick = if (writable) ({ deleting = open }) else null, chevron = false)
                }
            }
        }
    }
    naming?.let { mode ->
        var name by remember(mode) { mutableStateOf(if (mode == "rename") open?.name.orEmpty() else "") }
        FormDialog(stringResource(if (mode == "rename") R.string.views_rename_title else R.string.views_save_title), rememberLeave(changed(name)) { naming = null },
            confirm = stringResource(if (mode == "rename") R.string.views_rename_confirm else R.string.common_save), enabled = name.isNotBlank(), onConfirm = {
                if (mode == "rename" && open != null) SavedViews.rename(ui.store, scope, open.id, name)
                else setCurrent(SavedViews.save(ui.store, scope, name.take(80), state, names).id)
                ui.changed()
                naming = null
            }) {
            Field(name, { name = it.take(80) }, stringResource(R.string.views_name))
        }
    }
    deleting?.let { view ->
        AlertDialog(onDismissRequest = { deleting = null }, title = { Text(stringResource(R.string.views_delete_title, view.name)) },
            text = { Text(stringResource(R.string.views_delete_message)) }, containerColor = ur.surface,
            confirmButton = { TextButton({
                SavedViews.delete(ui.store, scope, view.id)
                if (current == view.id) setCurrent(null)
                ui.changed()
                deleting = null
            }) { Text(stringResource(R.string.common_delete), color = ur.negative) } },
            dismissButton = { TextButton({ deleting = null }) { Text(stringResource(R.string.common_cancel)) } })
    }
    repairing?.let { (view, problems) ->
        AlertDialog(onDismissRequest = { repairing = null }, title = { Text(stringResource(R.string.views_repair_title, view.name)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    problems.forEach { problem ->
                        Text("• " + stringResource(when (problem) {
                            SavedViews.Problem.ACCOUNT -> R.string.views_problem_account
                            SavedViews.Problem.CATEGORY -> R.string.views_problem_category
                            SavedViews.Problem.SUBCATEGORY -> R.string.views_problem_subcategory
                            SavedViews.Problem.UNREADABLE -> R.string.views_problem_unreadable
                            SavedViews.Problem.NEWER -> R.string.views_problem_newer
                        }))
                    }
                    Text(stringResource(R.string.views_repair_message), color = ur.muted, style = MaterialTheme.typography.bodySmall)
                }
            }, containerColor = ur.surface,
            confirmButton = {
                // Repair only what this version understands: never a newer UrBudget's view.
                val newer = SavedViews.newer(view)
                TextButton({
                    val repaired = SavedViews.withoutProblems(view, budget)
                    SavedViews.replace(ui.store, scope, repaired)
                    ui.changed()
                    repairing = null
                    show(repaired)
                }, enabled = writable && !newer) { Text(stringResource(R.string.views_repair_open)) }
            },
            dismissButton = {
                Row {
                    TextButton({
                        SavedViews.delete(ui.store, scope, view.id)
                        if (current == view.id) setCurrent(null)
                        ui.changed()
                        repairing = null
                    }, enabled = writable) { Text(stringResource(R.string.views_repair_delete), color = ur.negative) }
                    TextButton({ repairing = null }) { Text(stringResource(R.string.common_cancel)) }
                }
            })
    }
}
