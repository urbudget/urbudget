package app.urbudget.nativeapp.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.PersistableBundle
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.urbudget.nativeapp.*
import app.urbudget.nativeapp.R
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/**
 * What a sharing request sends: the scope the person saw when they chose it, and the one thing they
 * typed that it needs. An invitation only ever goes with its own answers.
 */
internal fun householdRequest(request: JSONObject, account: String, recipient: String = "", code: String = ""): JSONObject =
    JSONObject(request.toString()).apply {
        put("forEmail", account)
        when (getString("action")) {
            "invite" -> put("email", recipient.trim())
            "preview", "accept", "decline" -> put("invitation", code.trim())
        }
    }

/** An invitation accepted before sync was set up here: Account & sync finishes joining once it is. It holds a secret, so it's only ever kept in memory. */
internal data class HeldInvitation(val account: String, val code: String, /** Finishing it failed once: it waits to be asked again instead of trying on and on. */ val failed: Boolean = false)

private fun JSONObject.items(name: String): List<JSONObject> {
    val array = optJSONArray(name) ?: return emptyList()
    return List(array.length()) { array.getJSONObject(it) }
}
private fun JSONObject.words(name: String): String = if (isNull(name)) "" else optString(name)

/**
 * Something sharing can do now, in the engine's words (sharing/panel.rs). Without a question it is
 * done at once; with one it is asked about first, `detail` saying what follows from it.
 */
internal class SharingAction(value: JSONObject) {
    val label = value.words("label")
    val detail = value.words("detail")
    val question = value.words("confirm")
    val destructive = value.optBoolean("destructive")
    val request: JSONObject = value.optJSONObject("request") ?: JSONObject()
    val name = request.words("action")
    val role = request.words("role")
}

/** Someone in a shared budget, or invited to it. */
internal class SharedPerson(value: JSONObject) {
    val email = value.words("title")
    val role = value.words("role")
    val info = value.words("info")
    val about = value.words("about")
    /** "Invited", "Joining": they aren't in yet. */
    val tag = value.words("tag")
    val note = value.words("note")
    private val actions = value.items("actions").map(::SharingAction)
    val changeRole = actions.firstOrNull { it.name == "role" }
    val show = actions.firstOrNull { it.name == "code" }
    /** The rest, behind the ⋯ button. */
    val others = actions.filter { it.name != "role" && it.name != "code" }
}

/** A budget that is shared, or that could be. */
internal class SharedBudget(value: JSONObject) {
    /** Its entry in the budget library, once it's on this device. */
    val entry = value.words("id")
    val id = value.words("uid").ifEmpty { entry }
    val title = value.words("title")
    val needsPlan = value.optBoolean("needsPlan")
    val shared = value.optBoolean("shared")
    val mine = value.words("role") == "owner"
    val info = value.words("info")
    val summary = listOf(info, value.words("summary")).filter(String::isNotEmpty).joinToString(" · ")
    val about = value.words("about")
    val note = value.words("note")
    val people = value.items("people").map(::SharedPerson)
    private val actions = value.items("actions").map(::SharingAction)
    /** One per role someone can be invited with; none while nobody can be. */
    val invites = actions.filter { it.name == "invite" }
    val share = actions.firstOrNull { it.name == "promote" }
    val others = actions.filter { it.name != "invite" && it.name != "promote" }
}

/** An invitation to pass on. It holds a secret, so it is only ever in a sheet's state. */
internal class SharingInvitation(reply: JSONObject) {
    val person = reply.words("person")
    val message = reply.words("message")
    val notice = reply.words("notice")
    val qr = qrGrid(reply.optJSONObject("qr"))

    companion object {
        fun of(reply: JSONObject): SharingInvitation? = if (reply.words("invitation").isEmpty()) null else SharingInvitation(reply)
    }
}

private fun actionIcon(name: String): ImageVector = when (name) {
    "leave" -> Icons.Outlined.MeetingRoom
    "remove" -> Icons.Outlined.PersonRemove
    "offer" -> Icons.Outlined.Key
    "consent" -> Icons.Outlined.CheckCircle
    "cancel" -> Icons.Outlined.Cancel
    "restore" -> Icons.Outlined.Restore
    else -> Icons.Outlined.Group
}

private suspend fun membership(params: JSONObject): JSONObject =
    withContext(Dispatchers.IO) { NativeServices.answer("sync_membership", params).value as JSONObject }

/** One sync pass, with the open budget read again if it brought something. */
internal suspend fun syncForSharing(vm: BudgetViewModel) = withContext(Dispatchers.IO) {
    val report = NativeServices.answer("sync_now", JSONObject()).value as JSONObject
    vm.refreshAfterSync(report)
}

/** The sheet or question over the page. */
private sealed interface SharingStep {
    class Ask(val action: SharingAction, val run: () -> Unit) : SharingStep
    class Invite(val budget: SharedBudget) : SharingStep
    class Show(val invitation: SharingInvitation) : SharingStep
    data object Join : SharingStep
}

/**
 * Budgets shared with other people, as a screen of its own: who is in each, inviting them, and
 * joining someone else's. The caller keys it by [account] and whether sync is [unlocked] here.
 * [justJoined]: they come from joining one, which may still be on its way here.
 */
@Composable
internal fun SharedBudgetsScreen(vm: BudgetViewModel, account: String, unlocked: Boolean, justJoined: Boolean = false, focus: String = "", close: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val status by NativeServices.syncStatus.collectAsStateWithLifecycle()
    val state by vm.state.collectAsStateWithLifecycle()
    var revision by remember { mutableIntStateOf(0) }
    // Read again after each sync pass: what others did (joined, left) shows without asking.
    val lastPass = status?.optJSONObject("sync")?.optJSONObject("last")?.optString("at").orEmpty()
    val page = rememberPage(vm, "cloud:shared", account to unlocked, Fresh.of(revision), Fresh.of(lastPass), remember { Fresh.of(Any()) }) { readShared(account) }
    var step by remember { mutableStateOf<SharingStep?>(null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var joined by remember { mutableStateOf(justJoined) }
    var choosing by remember { mutableStateOf(false) }
    val panel = page.value
    val rows = remember(panel) { panel?.items("rows").orEmpty().map(::SharedBudget) }
    val shared = rows.filter { it.shared }.sortedByDescending { focus.isNotBlank() && it.entry == focus }
    val shareable = rows.filterNot { it.shared }

    /** After a change: sync carries it to everyone, then who is in is read again. */
    suspend fun settle(): List<SharedBudget> {
        if (unlocked) try { syncForSharing(vm) } catch (cancel: CancellationException) { throw cancel } catch (_: Exception) { /* Offline: it goes with the next pass. */ }
        val fresh = readShared(account)
        page.put(fresh)
        return fresh.items("rows").map(::SharedBudget)
    }
    fun work(operation: suspend () -> Unit) {
        if (busy) return
        busy = true; error = null
        scope.launch {
            try { operation() }
            catch (cancel: CancellationException) { throw cancel }
            catch (failure: Exception) { error = failure.message ?: context.getString(R.string.common_try_again) }
            finally { busy = false }
        }
    }
    /** Does it, or asks first when it has a question. */
    fun ask(action: SharingAction, run: () -> Unit) {
        if (busy) return
        error = null
        if (action.question.isEmpty()) run() else step = SharingStep.Ask(action, run)
    }
    fun start(action: SharingAction) = ask(action) {
        work {
            val reply = membership(householdRequest(action.request, account))
            val invitation = SharingInvitation.of(reply)
            if (invitation != null) step = SharingStep.Show(invitation) else settle()
        }
    }
    /** Shares a budget, then opens the invite form: nobody shares one to stop there. */
    fun share(budget: SharedBudget, action: SharingAction) = ask(action) {
        work {
            membership(householdRequest(action.request, account))
            // The first pass makes it a shared budget; another may be needed before it takes people.
            for (pass in 0 until 3) {
                val ready = settle().firstOrNull { it.id == budget.id && it.invites.isNotEmpty() } ?: continue
                step = SharingStep.Invite(ready)
                break
            }
        }
    }

    ScreenWindow(close) {
        GlassTop(Modifier.fillMaxSize(), top = { PhoneTopBar(stringResource(R.string.cloud_household), onBack = close) }) {
            val foot = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding() + 28.dp
            PageContent(page) { PageList(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = Gutter, end = Gutter, top = 4.dp, bottom = foot), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                item(key = "progress") { PageProgress(heldFor(busy) || page.slow && panel != null) }
                error?.let { item(key = "error") { Box(Modifier.animateItem()) { FormError(it) } } }
                if (joined && shared.any { !it.mine && it.entry.isEmpty() }) item(key = "joined") { Notice(stringResource(R.string.household_joined), tone = "info", icon = Icons.Outlined.Group) }
                page.error?.let { item(key = "page-error") { PageError(it, page.retry) } }
                if (panel == null && page.error == null) item(key = "loading") { DelayedSpinner(Modifier.fillMaxWidth().height(240.dp)) }
                if (panel != null && shared.isEmpty()) item(key = "intro") {
                    Text(stringResource(R.string.cloud_household_detail), Modifier.padding(horizontal = 4.dp), color = ur.muted, style = MaterialTheme.typography.bodyMedium)
                }
                panel?.words("notice")?.takeIf(String::isNotEmpty)?.let { item(key = "held") { Notice(it, tone = "info") } }
                shared.forEach { budget ->
                    item(key = budget.id) {
                        BudgetCard(budget, account, busy, Modifier.animateItem(), plan = {
                            close()
                            PageRequests.page.value = "Account & sync"
                        }, start = ::start, invite = { error = null; step = SharingStep.Invite(budget) },
                            // Someone else's starts here once it's on this device.
                            open = if (budget.mine || budget.entry.isEmpty() || sharedIsOpen(status, budget.entry, state.budgetIdentity)) null else ({
                                vm.service("library_open", JSONObject().put("id", budget.entry), onError = { error = it }) { close(); PageRequests.page.value = PageRequests.BUDGET }
                            }))
                    }
                }
                if (panel != null && (shareable.isNotEmpty() || !panel.isNull("join"))) item(key = "actions") {
                    ListCard {
                        if (shareable.isNotEmpty()) Box {
                            ListRow(stringResource(R.string.household_share), icon = Icons.Outlined.Add, titleColor = ur.accent, chevron = false, divider = !panel.isNull("join"),
                                onClick = { if (!busy) choosing = true })
                            UrMenu(choosing, { choosing = false }) {
                                shareable.forEach { budget ->
                                    val action = budget.share
                                    UrMenuItem(text = { MenuWords(budget.title, if (action == null) budget.note else "") }, enabled = action != null, onClick = {
                                        choosing = false
                                        if (action != null) share(budget, action)
                                    })
                                }
                            }
                        }
                        if (!panel.isNull("join")) ListRow(stringResource(R.string.household_join), icon = Icons.Outlined.MailOutline, titleColor = ur.accent, chevron = false,
                            onClick = { if (!busy) { error = null; step = SharingStep.Join } })
                    }
                }
            } }
        }
        when (val shown = step) {
            is SharingStep.Ask -> Question(shown.action, { step = null }) { step = null; shown.run() }
            is SharingStep.Invite -> InviteSheet(shown.budget, account, null, { step = null }) { work { settle() } }
            is SharingStep.Show -> InviteSheet(null, account, shown.invitation, { step = null }) {}
            is SharingStep.Join -> JoinBudgetSheet(account, "", { step = null }) { held ->
                step = null
                // Sync is set up on the page under this one, which says so and finishes joining.
                if (held) close() else { joined = true; work { settle() } }
            }
            null -> {}
        }
    }
}

private suspend fun readShared(account: String): JSONObject =
    withContext(Dispatchers.IO) { NativeServices.read("sync_household", JSONObject().put("forEmail", account)) as JSONObject }

/** A question whose yes takes something away, or gives it, with what follows from it. */
@Composable
private fun Question(action: SharingAction, close: () -> Unit, yes: () -> Unit) {
    AlertDialog(onDismissRequest = close, title = { Text(action.question) }, text = { Text(action.detail) },
        confirmButton = { TextButton(yes) { Text(action.label, color = if (action.destructive) ur.negative else ur.accent) } },
        dismissButton = { TextButton(close) { Text(stringResource(R.string.common_cancel)) } })
}

/** A menu item's words, with what it means under them. */
@Composable
private fun MenuWords(title: String, detail: String) {
    Column(Modifier.widthIn(max = 280.dp).padding(vertical = if (detail.isEmpty()) 0.dp else 8.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(Money.own(title))
        if (detail.isNotEmpty()) Text(detail, style = MaterialTheme.typography.bodySmall, color = ur.muted)
    }
}

/** One shared budget: what it is, its people when it's yours, and what can be done with it. */
@Composable
private fun BudgetCard(budget: SharedBudget, account: String, busy: Boolean, modifier: Modifier, plan: () -> Unit, start: (SharingAction) -> Unit, invite: () -> Unit, open: (() -> Unit)?) {
    ListCard(modifier.animateContentSize()) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 14.dp).semantics(mergeDescendants = true) { heading() }, verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(Money.own(budget.title), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold, color = ur.text)
            Text(budget.summary, style = MaterialTheme.typography.bodySmall, color = ur.muted)
            if (budget.about.isNotEmpty()) Text(budget.about, style = MaterialTheme.typography.bodySmall, color = ur.muted)
            if (budget.note.isNotEmpty()) Text(budget.note, style = MaterialTheme.typography.bodySmall, color = ur.warning)
        }
        Hairline(start = 16.dp)
        if (budget.needsPlan) ListRow(stringResource(R.string.household_plan_link), onClick = plan)
        if (budget.mine && budget.people.isNotEmpty()) {
            PersonRow(account, "${stringResource(R.string.household_you)} · ${budget.info}")
            budget.people.forEach { person -> key(person.email) { PersonRow(person, busy, start) } }
        }
        val last = budget.others.lastOrNull()
        if (budget.invites.isNotEmpty()) ListRow(stringResource(R.string.household_invite), icon = Icons.Outlined.PersonAdd, titleColor = ur.accent, chevron = false,
            onClick = { if (!busy) invite() }, divider = last != null)
        if (open != null) ListRow(stringResource(R.string.common_open), icon = Icons.Outlined.FolderOpen, titleColor = ur.accent, chevron = false, onClick = { if (!busy) open() }, divider = last != null)
        budget.others.forEach { action ->
            ListRow(action.label, icon = actionIcon(action.name), iconTint = if (action.destructive) ur.negative else ur.accent, iconFill = if (action.destructive) ur.negativeSoft else ur.accentSoft,
                titleColor = if (action.destructive) ur.negative else ur.accent, chevron = false, onClick = { start(action) }, divider = action !== last)
        }
    }
}

/** The first letter of someone's address, in a circle. */
@Composable
private fun PersonMark(name: String) {
    Box(Modifier.size(38.dp).clip(CircleShape).background(ur.accentSoft).clearAndSetSemantics {}, contentAlignment = Alignment.Center) {
        Text(name.take(1).uppercase(Money.interfaceLocale), color = ur.accent, fontWeight = FontWeight.SemiBold, style = MaterialTheme.typography.bodyLarge)
    }
}

@Composable
private fun PersonRow(name: String, detail: String) = PersonLine(name) {
    Text(detail, style = MaterialTheme.typography.bodySmall, color = ur.muted)
}

/** Someone in a shared budget: their address, what they may do (a tap changes it), and ⋯ for the rest. */
@Composable
private fun PersonRow(person: SharedPerson, busy: Boolean, start: (SharingAction) -> Unit) {
    var menu by remember { mutableStateOf("") }
    PersonLine(person.email, trailing = if (person.others.isEmpty()) null else ({
        Box {
            IconButton({ menu = "more" }, enabled = !busy) { Icon(Icons.Outlined.MoreHoriz, stringResource(R.string.household_more, person.email), tint = ur.text2) }
            UrMenu(menu == "more", { menu = "" }) {
                person.others.forEach { action ->
                    val color = if (action.destructive) ur.negative else ur.text
                    UrMenuItem(text = { Text(action.label, color = color) }, leadingIcon = { Icon(actionIcon(action.name), null, tint = color) }, onClick = { menu = ""; start(action) })
                }
            }
        }
    })) {
        val change = person.changeRole
        if (change == null) Text(listOf(person.tag, person.info).filter(String::isNotEmpty).joinToString(" · "), style = MaterialTheme.typography.bodySmall, color = ur.muted)
        else Box {
            val spoken = stringResource(R.string.household_change_role, person.email, person.info)
            Row(Modifier.offset(x = (-8).dp).clip(RoundedCornerShape(10.dp)).clickable(enabled = !busy, role = Role.DropdownList) { menu = "role" }.heightIn(min = 32.dp)
                .padding(start = 8.dp, end = 6.dp).semantics(mergeDescendants = true) { contentDescription = spoken }, verticalAlignment = Alignment.CenterVertically) {
                Text(person.info, Modifier.clearAndSetSemantics {}, style = MaterialTheme.typography.bodyMedium, color = ur.accent, fontWeight = FontWeight.SemiBold)
                Icon(Icons.Outlined.ExpandMore, null, Modifier.size(18.dp), tint = ur.accent)
            }
            UrMenu(menu == "role", { menu = "" }) {
                listOf("viewer", "editor").forEach { role ->
                    val now = role == person.role
                    UrMenuItem(text = { MenuWords(if (now) person.info else change.label, if (now) person.about else change.detail) },
                        trailingIcon = if (now) ({ Icon(Icons.Outlined.Check, null, tint = ur.accent) }) else null, onClick = { menu = ""; if (!now) start(change) })
                }
            }
        }
        if (person.note.isNotEmpty()) Text(person.note, style = MaterialTheme.typography.bodySmall, color = ur.muted)
        person.show?.let { show -> Box(Modifier.padding(top = 6.dp)) { SmallAction(show.label, { start(show) }, primary = true) } }
    }
}

@Composable
private fun PersonLine(name: String, trailing: (@Composable () -> Unit)? = null, under: @Composable ColumnScope.() -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).padding(start = 16.dp, end = if (trailing == null) 16.dp else 6.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        PersonMark(name)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
            // One line cut in the middle keeps both ends of an address; at the largest text sizes it
            // wraps whole, after its @ where it can.
            val large = LocalDensity.current.fontScale >= 1.5f
            Text(Money.own(if (large) name.replace("@", "@\u200B") else name), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = ur.text,
                maxLines = if (large) 3 else 1, overflow = if (large) TextOverflow.Ellipsis else TextOverflow.MiddleEllipsis)
            under()
        }
        trailing?.invoke()
    }
    Hairline(start = 68.dp)
}

/**
 * Inviting someone to [budget]: who, and what they may do. Then the invitation to send them, which is
 * also where one made earlier ([made]) is shown again.
 */
@Composable
private fun InviteSheet(budget: SharedBudget?, account: String, made: SharingInvitation?, close: () -> Unit, invited: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var invitation by remember { mutableStateOf(made) }
    var email by remember { mutableStateOf("") }
    var role by remember { mutableStateOf("viewer") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var copied by remember { mutableStateOf(false) }
    val shown = invitation
    if (shown == null) {
        val inviting = budget ?: return
        SharingForm(stringResource(R.string.household_invite_to, inviting.title), { if (!busy) close() }, cancel = true) {
            PageProgress(heldFor(busy))
            FormError(error)
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                TextField(email, { email = it }, Modifier.fillMaxWidth(), enabled = !busy, singleLine = true, label = { Text(stringResource(R.string.household_email)) },
                    shape = RoundedCornerShape(12.dp), colors = fieldColors(), keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Email))
                Text(stringResource(R.string.household_email_help), Modifier.padding(horizontal = 4.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall)
            }
            Text(stringResource(R.string.household_role), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold, color = ur.text)
            ListCard(Modifier.selectableGroup()) {
                inviting.invites.forEach { choice ->
                    val chosen = role == choice.role
                    Row(Modifier.fillMaxWidth().selectable(chosen, enabled = !busy, role = Role.RadioButton) { role = choice.role }.padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(choice.label, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = ur.text)
                            Text(choice.detail, style = MaterialTheme.typography.bodySmall, color = ur.muted)
                        }
                        Icon(if (chosen) Icons.Outlined.CheckCircle else Icons.Outlined.RadioButtonUnchecked, null, Modifier.padding(start = 12.dp), tint = if (chosen) ur.accent else ur.muted)
                    }
                    if (choice !== inviting.invites.last()) Hairline(start = 16.dp)
                }
            }
            PrimaryButton(stringResource(R.string.household_create), {
                val action = inviting.invites.firstOrNull { it.role == role }
                if (action != null && !busy) {
                    busy = true; error = null
                    scope.launch {
                        try {
                            invitation = SharingInvitation.of(membership(householdRequest(action.request, account, recipient = email)))
                            invited()
                        } catch (cancel: CancellationException) { throw cancel }
                        catch (failure: Exception) { error = failure.message ?: context.getString(R.string.common_try_again) }
                        finally { busy = false }
                    }
                }
            }, Modifier.fillMaxWidth(), enabled = !busy && '@' in email)
        }
    } else SharingForm(stringResource(R.string.household_invitation_for, shown.person), close) {
        Text(shown.notice, color = ur.text2, style = MaterialTheme.typography.bodyMedium)
        val send = stringResource(R.string.household_send)
        PrimaryButton(send, {
            context.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, shown.message), send))
        }, Modifier.fillMaxWidth(), icon = Icons.Outlined.Share)
        SecondaryButton(stringResource(if (copied) R.string.recovery_copied else R.string.household_copy), {
            val clip = ClipData.newPlainText(context.getString(R.string.household_invitation), shown.message)
            clip.description.extras = PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
            (context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager).setPrimaryClip(clip)
            copied = true
        }, Modifier.fillMaxWidth(), icon = if (copied) Icons.Outlined.Check else Icons.Outlined.ContentCopy)
        shown.qr?.let { grid ->
            Column(Modifier.fillMaxWidth().padding(top = 6.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                QrCode(grid, stringResource(R.string.household_qr), 280.dp)
                Text(stringResource(R.string.household_scan_help), color = ur.muted, style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center)
            }
        }
    }
}

/** A sheet of this screen's: Cancel at its start while something would be lost, or Done at its end. */
@Composable
private fun SharingForm(title: String, close: () -> Unit, cancel: Boolean = false, content: @Composable ColumnScope.() -> Unit) = UrSheet(close) {
    SheetHeader(title, close, null, null, cancelFirst = cancel)
    Column(Modifier.fillMaxWidth().weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = 18.dp).padding(bottom = 20.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp), content = content)
}

/**
 * Joining a budget someone shares: their invitation, pasted, scanned or opened from its link ([given]),
 * then whose it is and what it lets them do, then the answer. [joined] hears `true` when joining waits
 * until sync is set up here (`PageRequests.heldInvitation`).
 */
@Composable
internal fun JoinBudgetSheet(account: String, given: String, close: () -> Unit, joined: (Boolean) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var code by remember { mutableStateOf(given) }
    var preview by remember { mutableStateOf<JSONObject?>(null) }
    var declining by remember { mutableStateOf<SharingAction?>(null) }
    var scanning by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    fun send(request: JSONObject, done: (JSONObject) -> Unit) {
        if (busy) return
        busy = true; error = null
        val params = householdRequest(request, account, code = code)
        scope.launch {
            try { done(membership(params)) }
            catch (cancel: CancellationException) { throw cancel }
            catch (failure: Exception) {
                // An invitation can be withdrawn after preview. Recheck it
                // before showing actions again, retaining the input for retry.
                preview = null
                error = failure.message ?: context.getString(R.string.common_try_again)
            }
            finally { busy = false }
        }
    }
    fun review() = send(JSONObject().put("action", "preview")) { preview = it.optJSONObject("preview") }
    fun answer(action: SharingAction) = send(action.request) { reply ->
        if (action.name != "accept") return@send close()
        val held = reply.optBoolean("needsSync")
        if (held) PageRequests.heldInvitation.value = HeldInvitation(account, code)
        joined(held)
    }
    // Opened from its link: it's read straight away.
    LaunchedEffect(Unit) { if (given.isNotEmpty()) review() }
    SharingForm(stringResource(R.string.household_join), { if (!busy) close() }, cancel = true) {
        PageProgress(heldFor(busy))
        FormError(error)
        val offer = preview
        if (offer == null) {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Field(code, { if (!busy) { code = it; error = null } }, stringResource(R.string.household_paste), lines = 5)
                Text(stringResource(R.string.household_paste_help), Modifier.padding(horizontal = 4.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall)
            }
            SecondaryButton(stringResource(R.string.cloud_scan_code), { error = null; scanning = true }, Modifier.fillMaxWidth(), enabled = !busy, icon = Icons.Outlined.QrCodeScanner)
            PrimaryButton(stringResource(R.string.common_continue), ::review, Modifier.fillMaxWidth(), enabled = !busy && code.isNotBlank())
        } else {
            Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                PersonMark(offer.words("title"))
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(stringResource(R.string.household_invited_you, offer.words("title")), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold, color = ur.text)
                    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(offer.words("info"), style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold, color = ur.text)
                        Text(offer.words("about"), style = MaterialTheme.typography.bodyMedium, color = ur.text2)
                    }
                }
            }
            Text(offer.words("note"), color = ur.muted, style = MaterialTheme.typography.bodySmall)
            offer.items("actions").map(::SharingAction).forEach { action ->
                if (action.name == "accept") PrimaryButton(action.label, { answer(action) }, Modifier.fillMaxWidth(), enabled = !busy)
                else TextButton({ declining = action }, Modifier.fillMaxWidth(), enabled = !busy) { Text(action.label, color = ur.negative, fontWeight = FontWeight.SemiBold) }
            }
        }
    }
    if (scanning) SyncCodeScanner(found = { scanning = false; code = it; review() },
        unavailable = { scanning = false; error = context.getString(R.string.household_scanner_unavailable) }, close = { scanning = false })
    declining?.let { action -> Question(action, { declining = null }) { declining = null; answer(action) } }
}

/** In a budget someone shares for viewing only: why an edit would be refused, where the eye starts. */
@Composable
internal fun ViewOnlyChip(modifier: Modifier = Modifier) {
    var explaining by remember { mutableStateOf(false) }
    Row(modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Center) {
        FilterPill(stringResource(R.string.household_view_only), false, { explaining = true }, Icons.Outlined.Visibility)
    }
    if (explaining) AlertDialog(onDismissRequest = { explaining = false }, title = { Text(stringResource(R.string.household_view_only)) }, text = { Text(stringResource(R.string.household_view_only_detail)) },
        confirmButton = { TextButton({ explaining = false }) { Text(stringResource(R.string.common_ok)) } })
}
