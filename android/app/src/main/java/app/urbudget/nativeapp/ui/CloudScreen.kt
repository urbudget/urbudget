package app.urbudget.nativeapp.ui

import android.app.Activity
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.ui.Alignment
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.*
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.R
import androidx.compose.ui.res.stringResource
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.time.Instant
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle

/**
 * Account & sync, top to bottom: the account, the plan when there's something to do or know, sync
 * (off, locked here, or on with one status line), the devices that sync, the budgets that need
 * something, and More (docs/plans/2026-11-24-sync-device-approval.md, section 14). [openLibrary]
 * leads to the Budget library, where the budgets that are simply syncing are.
 */
@Composable
internal fun CloudScreen(vm: BudgetViewModel, openLibrary: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val toast = LocalToast.current
    val preferences = remember { NativePreferences(context) }
    val billing = remember { BillingGateway(context as Activity) }
    DisposableEffect(billing) { onDispose { billing.close() } }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    // Each time the page comes into view (opened, or come back to from another app): what it shows is
    // asked for again then, over what it showed.
    val visit = remember { Fresh.of(Any()) }
    var shownTimes by remember { mutableIntStateOf(0) }
    LaunchedEffect(lifecycle) {
        var first = true
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) { if (first) first = false else shownTimes++ }
    }
    // What the page last knew is kept, so coming back to it opens on the account, plan and devices as
    // they were rather than building up a section at a time; each is asked for again at once all the
    // same, what acts on the account's status taking no taps until it's back.
    val statusPage = rememberPage(vm, "cloud:status", Unit, visit, Fresh.of(shownTimes)) { withContext(Dispatchers.IO) { NativeServices.read("cloud_status") as JSONObject } }
    val status = statusPage.value
    // The same status, with the shared budgets the library has (NativeServices.refreshSyncStatus).
    val sharing by NativeServices.syncStatus.collectAsStateWithLifecycle()
    val signedIn = status?.text("email").orEmpty()
    var overviewRevision by remember { mutableIntStateOf(0) }
    // Optional subscription details, asked for on their own: a slow /me request must not hold up the
    // local sync controls. Offline, the last ones stay.
    val overviewPage = rememberPage(vm, "cloud:overview", signedIn, Fresh.of(overviewRevision), visit, Fresh.of(shownTimes)) {
        if (signedIn.isBlank()) null else withContext(Dispatchers.IO) { NativeServices.read("account_overview") as JSONObject }
    }
    val overview = overviewPage.value
    val owned = overview?.optJSONObject("sync")?.optString("ownedShares")?.takeIf { it.isNotBlank() }
    var catalog by remember { mutableStateOf<JSONObject?>(null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var notice by remember { mutableStateOf<String?>(null) }
    var email by remember { mutableStateOf("") }
    var code by remember { mutableStateOf("") }
    var sent by remember { mutableStateOf(false) }
    var dialog by remember { mutableStateOf("") }
    // The Shared budgets page over this one: open, or opened by just having joined one. Kept like the
    // app's other pages when Android makes the screen again (a new text size, a return much later).
    var sharedPage by rememberSaveable { mutableStateOf("") }
    var phrase by remember { mutableStateOf("") }
    var confirmation by remember { mutableStateOf("") }
    // What the account's sync key is, as the engine last answered `sync_key_info` while sync is locked here.
    var keyInfo by remember { mutableStateOf<JSONObject?>(null) }
    var askingKey by remember { mutableStateOf(false) }
    // A recovery code the person hasn't said they've saved, and the one they last said they had.
    var recoveryCode by remember { mutableStateOf("") }
    var savedCode by remember { mutableStateOf("") }
    // What's typed to unlock sync, and what went wrong with it, said beside the box rather than up the page.
    var secret by remember { mutableStateOf("") }
    var unlockError by remember { mutableStateOf<String?>(null) }
    var scanning by remember { mutableStateOf(false) }
    // What few people need (Sync automatically, a new recovery code, lock, reset, the plan's details) stays folded away until asked for.
    var more by remember { mutableStateOf(false) }
    var removingDevice by remember(signedIn) { mutableStateOf<SyncDevice?>(null) }
    var devicesRevision by remember { mutableIntStateOf(0) }
    // The moment "Last synced 2 minutes ago" counts from, moved on twice a minute and whenever the status changes.
    var now by remember { mutableStateOf(Instant.now()) }
    var automatic by remember { mutableStateOf(preferences.automaticSync) }
    // The latest status, for a read to compare with before the page has drawn it.
    val latestStatus by rememberUpdatedState(status)
    suspend fun reloadStatus() {
        val previous = latestStatus
        val next = NativeServices.read("cloud_status") as JSONObject
        val changed = withContext(Dispatchers.Default) { !sameJson(previous, next) }
        if (changed) statusPage.put(next)
    }
    fun work(operation: suspend () -> Unit) {
        if (busy) return
        busy = true; error = null; notice = null
        scope.launch {
            try { operation(); reloadStatus(); overviewRevision++ }
            catch (cancel: CancellationException) { throw cancel }
            catch (failure: Exception) { error = failure.message ?: context.getString(R.string.common_try_again) }
            finally { busy = false }
        }
    }
    fun call(method: String, params: JSONObject = JSONObject(), done: (Any?) -> Unit = {}) = work {
        var answered: Answer? = null
        var syncReport: JSONObject? = null
        try {
            val result = withContext(Dispatchers.IO) {
                NativeServices.answer(method, params).also { answered = it }.value
            }
            if (method == "sync_now") syncReport = result as? JSONObject
            // A key made here, or a code that replaces a lost one: shown until it's saved (RecoveryCodeDialog).
            recoveryCodeIn(result)?.let { recoveryCode = it }
            done(result)
        } finally {
            // JNI can complete a sync commit after this screen is disposed. Queue the
            // revision probe even when cancellation prevents delivering the result.
            val answer = answered
            if (answer?.budget?.replaced == true) vm.replacedElsewhere()
            else if (answer?.changed == true || syncReport != null) {
                val report = syncReport
                if (report != null) withContext(Dispatchers.IO) { vm.refreshAfterSync(report) } else vm.refresh()
            }
        }
    }
    // While the page is in view the status is asked for again every few seconds, after the first read.
    // Not while the page's own read is under way (it brings the same): after it, whether it worked or not.
    LaunchedEffect(lifecycle, statusPage.loading) {
        if (statusPage.loading) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                delay(5_000)
                try { reloadStatus() }
                catch (cancel: CancellationException) { throw cancel }
                catch (failure: Exception) { error = failure.message }
            }
        }
    }
    LaunchedEffect(signedIn) { if (signedIn.isBlank()) catalog = null }
    val sync = status?.optJSONObject("sync")
    val unlocked = sync?.optBoolean("unlocked") == true
    // While sync is locked here, what this screen offers depends on the account's key, asked fresh:
    // turning sync on for an account that has none, or unlocking with what its key is made from.
    LaunchedEffect(signedIn, unlocked) {
        keyInfo = null
        if (signedIn.isBlank()) { secret = ""; unlockError = null }
        else if (!unlocked) try { askingKey = true; keyInfo = NativeServices.read("sync_key_info") as? JSONObject }
            catch (cancel: CancellationException) { throw cancel }
            catch (_: Exception) { /* Offline: the row asks again when it's tapped. */ }
            finally { askingKey = false }
    }
    // Asked again after each sync pass while the screen is open: a device added or cut off from
    // another one, and when each last synced.
    val lastPass = sync?.optJSONObject("last")?.optString("at").orEmpty()
    // Offline, or an account on the older sync: the list stays as it was, and Add a device is still offered.
    val devicesPage = rememberPage(vm, "cloud:devices", signedIn to unlocked, Fresh.of(devicesRevision), Fresh.of(lastPass), visit, Fresh.of(shownTimes)) {
        if (signedIn.isBlank() || !unlocked) emptyList() else withContext(Dispatchers.IO) { syncDevices(NativeServices.read("sync_devices")) }
    }
    val devices = devicesPage.value.orEmpty()
    LaunchedEffect(lifecycle) { lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) { while (true) { now = Instant.now(); delay(30_000) } } }
    LaunchedEffect(status) { now = Instant.now() }
    /** A device was added: the list is asked for again now, and once more when the new device has had a moment to sync. */
    fun deviceAdded() {
        toast(context.getString(R.string.pair_device_added), false)
        scope.launch { devicesRevision++; delay(6_000); devicesRevision++ }
    }
    val key = syncKey(status, keyInfo)
    val secretKind = syncSecret(status, keyInfo)
    // A guest can set up a device without subscribing to personal sync.
    val turnOn = key == SyncKey.None && canSync(overview) != false
    val askKey = key == SyncKey.Unknown && !askingKey
    // The engine keeps a recovery code on this device until it's confirmed saved, so one that was
    // never confirmed (the app closed, the answer was lost) is shown again when this screen opens.
    val unsaved = sync?.optBoolean("recoveryUnsaved") == true
    LaunchedEffect(unsaved) {
        if (unsaved && recoveryCode.isBlank()) try {
            recoveryCodeIn(NativeServices.read("sync_recovery_unsaved"))?.takeIf { it != savedCode }?.let { recoveryCode = it }
        } catch (cancel: CancellationException) { throw cancel }
        catch (_: Exception) { /* Asked for again the next time the status says one is kept. */ }
    }
    // A computer's code that arrived as a link, until the person says whether to add it.
    var approvingLink by remember { mutableStateOf<String?>(null) }
    /** Unlocks sync here with whatever was scanned or typed: the engine works out which kind of code, or a passphrase, it is. */
    fun unlock(given: String) = work {
        unlockError = null
        try {
            val answer = withContext(Dispatchers.IO) { NativeServices.call("sync_unlock", JSONObject().put("secret", given)) }
            recoveryCodeIn(answer)?.let { recoveryCode = it }
            secret = ""
            vm.service("sync_now")
        } catch (cancel: CancellationException) { throw cancel }
        catch (failure: Exception) { unlockError = failure.message ?: context.getString(R.string.common_try_again) }
    }
    /** The person says the code is saved, so it's put away even if the engine couldn't let go of it just now: then it shows again the next time this screen opens. */
    fun codeSaved() {
        val code = recoveryCode
        work {
            try { withContext(Dispatchers.IO) { NativeServices.call("sync_recovery_saved") } }
            finally { savedCode = code; recoveryCode = "" }
        }
    }
    fun purchaseMessage(result: JSONObject) {
        notice = context.getString(when {
            result.optBoolean("cancelled") -> R.string.billing_cancelled
            result.optBoolean("pending") -> R.string.billing_pending
            result.optInt("restored") > 0 -> R.string.billing_restored
            else -> R.string.billing_none_found
        })
    }
    val household = overview?.optJSONObject("sync")?.optBoolean("household") == true &&
        overview.optJSONObject("user")?.optString("email") == signedIn
    // An invitation to a shared budget that arrived as a link or was scanned here, and one accepted
    // before sync was set up here, which finishes joining once it is.
    var joining by remember(signedIn) { mutableStateOf("") }
    val scannedLink by PageRequests.syncLink.collectAsStateWithLifecycle()
    val heldInvitation by PageRequests.heldInvitation.collectAsStateWithLifecycle()
    val held = heldInvitation?.takeIf { it.account == signedIn }
    fun finishJoining(invitation: HeldInvitation) = work {
        try {
            withContext(Dispatchers.IO) { NativeServices.call("sync_membership", householdRequest(JSONObject().put("action", "accept"), invitation.account, code = invitation.code)) }
        } catch (cancel: CancellationException) { throw cancel }
        catch (failure: Exception) { PageRequests.heldInvitation.value = invitation.copy(failed = true); throw failure }
        PageRequests.heldInvitation.value = null
        sharedPage = "joined"
        syncForSharing(vm)
    }
    // Joining can replace this screen. Keep the recovery code visible until
    // its owner acknowledges it, including after a restart during setup.
    val readyToJoin = unlocked && recoveryCode.isBlank() && (!unsaved || savedCode.isNotBlank())
    LaunchedEffect(held, readyToJoin, busy) {
        if (held != null && readyToJoin && !busy && !held.failed) finishJoining(held)
    }
    val plan = planNotice(status, overview)
    val budgets = remember(status) { syncBudgets(status) }
    val newSync = sync?.optInt("protocol", 1) == 2
    val moveOffered = syncMoveOffered(status)
    // Until it's known whether anyone is signed in here, neither way is shown: a signed-in person saw
    // the sign-in form for a moment, and the page then built itself up under it.
    val known = status != null || error != null || statusPage.error != null
    // Most work is done in a moment: only a slow one shows the line, under the page's bar, or in the
    // locked card when that's what's in view.
    val slow = heldFor(busy)
    // What acts on the account's status (its cards' buttons) is held back while the status is read
    // again; the sign-in fields, and what's typed into them, never are.
    val heldStatus = Modifier.heldBack(statusPage)
    PageContent(statusPage) { PageList(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = Gutter, end = Gutter, top = 4.dp, bottom = DockRoom), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item(key = "progress") { PageProgress(slow && key != SyncKey.Locked || statusPage.slow && status != null) }
        if (!known) item(key = "loading") { DelayedSpinner(Modifier.fillMaxWidth().height(240.dp)) }
        if (known && signedIn.isBlank() && scannedLink?.let(::syncCodeIsInvitation) == true) item(key = "invited") { Notice(stringResource(R.string.household_sign_in), pageItem(), tone = "info", icon = Icons.Outlined.Group) }
        else if (known && signedIn.isBlank()) item(key = "intro") { Text(stringResource(R.string.cloud_intro), pageItem().padding(horizontal = 4.dp), color = ur.muted, style = MaterialTheme.typography.bodyMedium) }
        statusPage.error?.let { item(key = "status-error") { PageError(it, statusPage.retry, pageItem()) } }
        error?.let { item(key = "error") { Box(pageItem()) { FormError(it) } } }
        notice?.let { item(key = "notice") { Notice(it, pageItem(), tone = "info") } }
        if (held != null && !unlocked) item(key = "held") { Notice(stringResource(R.string.household_setup), pageItem(), tone = "info", icon = Icons.Outlined.Group) }
        if (held?.failed == true && readyToJoin) item(key = "finish") { SecondaryButton(stringResource(R.string.household_finish), { finishJoining(held) }, pageItem().fillMaxWidth(), enabled = !busy) }
        // 1. The account: signed out, the email and then its code; signed in, the email with a quiet way out.
        if (known) item(key = "account:title") { Box(pageItem()) { SectionTitle(stringResource(R.string.cloud_account)) } }
        if (known) item(key = if (signedIn.isBlank()) "account:sign-in" else "account") { Box(pageItem().then(if (signedIn.isBlank()) Modifier else heldStatus)) {
            if (signedIn.isBlank()) CloudCard {
                Text(stringResource(R.string.cloud_sign_in_intro), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
                Field(email, { email = it; sent = false; code = "" }, stringResource(R.string.cloud_email))
                if (sent) Field(code, { code = it }, stringResource(R.string.cloud_code))
                val sendCode = { call("account_start", JSONObject().put("email", email.trim())) { sent = true; notice = context.getString(R.string.cloud_check_email) } }
                if (sent) Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    PrimaryButton(stringResource(R.string.cloud_sign_in), { call("account_verify", JSONObject().put("email", email.trim()).put("code", code.trim())) { code = "" } }, Modifier.weight(1f), enabled = !busy && code.isNotBlank())
                    SecondaryButton(stringResource(R.string.cloud_new_code), sendCode, Modifier.weight(1f), enabled = !busy && email.contains('@'))
                } else PrimaryButton(stringResource(R.string.cloud_send_code), sendCode, Modifier.fillMaxWidth(), enabled = !busy && email.contains('@'))
            } else ListCard {
                ListRow(signedIn, icon = Icons.Outlined.Person, chevron = false)
                // Under the email, past its icon.
                TextButton({ if (!busy) dialog = "signOut" }, Modifier.padding(start = 56.dp, bottom = 4.dp), enabled = !busy) { Text(stringResource(R.string.cloud_sign_out), color = ur.text2) }
            }
        } }
        if (signedIn.isNotBlank()) {
            if (household) item(key = "household") { Box(pageItem()) {
                ListCard { ListRow(stringResource(R.string.cloud_household), subtitle = stringResource(R.string.household_row), icon = Icons.Outlined.Group, onClick = {
                    if (!busy) sharedPage = "open"
                }) }
            } }
            // 2. The plan, only when there's something to do or to know. One in good standing is under More.
            if (household && plan == PlanNotice.Subscribe) item(key = "guest-free") {
                Notice(stringResource(R.string.household_free_join), pageItem(), tone = "info", icon = Icons.Outlined.Group)
            }
            if (plan != PlanNotice.None) {
                item(key = "plan:title") { Box(pageItem()) { SectionTitle(stringResource(R.string.cloud_subscription)) } }
                item(key = "plan") { Box(pageItem().heldBack(overviewPage).then(heldStatus)) {
                    CloudCard {
                        when (plan) {
                            PlanNotice.Subscribe -> {
                                Text(stringResource(R.string.cloud_subscription_intro), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
                                val product = catalog?.optJSONObject("sync")
                                if (catalog == null) PrimaryButton(stringResource(R.string.cloud_show_price), { work { catalog = billing.products() } }, Modifier.fillMaxWidth(), enabled = !busy)
                                if (product != null) LaunchedEffect(Unit) { app.urbudget.nativeapp.NativeServices.reportingSignal("offer") }
                                if (product != null) PrimaryButton(stringResource(R.string.cloud_subscribe, product.text("price")), { app.urbudget.nativeapp.NativeServices.reportingSignal("checkout"); work { purchaseMessage(billing.subscribe()) } }, Modifier.fillMaxWidth(), enabled = !busy)
                                catalog?.optJSONObject("errors")?.text("sync")?.takeIf(String::isNotBlank)?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = ur.negative) }
                                Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                                    TextButton({ work { purchaseMessage(billing.restore()) } }, enabled = !busy) { Text(stringResource(R.string.cloud_restore_purchases)) }
                                    TextButton({ work { billing.manage() } }, enabled = !busy) { Text(stringResource(R.string.cloud_manage_subscription)) }
                                }
                            }
                            PlanNotice.Ending -> {
                                Text(stringResource(R.string.cloud_plan_ending, Money.date(planDay(overview, "endsAt").toString())), color = ur.text, style = MaterialTheme.typography.bodyMedium)
                                SecondaryButton(stringResource(R.string.cloud_manage_subscription), { work { billing.manage() } }, Modifier.fillMaxWidth(), enabled = !busy)
                            }
                            PlanNotice.PaymentFailed -> {
                                Text(stringResource(R.string.cloud_plan_payment_failed), color = ur.text, style = MaterialTheme.typography.bodyMedium)
                                PrimaryButton(stringResource(R.string.cloud_manage_subscription), { work { billing.manage() } }, Modifier.fillMaxWidth(), enabled = !busy)
                            }
                            PlanNotice.None -> {}
                        }
                    }
                } }
            }
            // 3. Sync: off, locked here, or on with one line that says how it stands.
            if (moveOffered || key != SyncKey.Unknown || askKey) item(key = "sync:title") { Box(pageItem()) { SectionTitle(stringResource(R.string.cloud_sync_title)) } }
            if (moveOffered) item(key = "sync:move") { Box(pageItem()) {
                CloudCard {
                    Text(stringResource(R.string.cloud_move_title), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold, color = ur.text)
                    Text(stringResource(R.string.cloud_move_detail), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
                    PrimaryButton(stringResource(R.string.cloud_move_action), { if (!busy) { phrase = ""; error = null; dialog = "move" } }, Modifier.fillMaxWidth(), enabled = !busy)
                }
            } }
            when (key) {
                SyncKey.Unlocked -> item(key = "sync:on") { Box(pageItem().then(heldStatus)) {
                    CloudCard {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            Text(syncLineText(status, now), Modifier.weight(1f), color = ur.text, style = MaterialTheme.typography.bodyMedium)
                            SecondaryButton(stringResource(R.string.cloud_sync_now), { if (!busy) call("sync_now") }, enabled = !busy)
                        }
                    }
                } }
                SyncKey.Locked -> item(key = "sync:locked") { Box(pageItem()) {
                    CloudCard {
                        Text(stringResource(R.string.cloud_locked_title), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold, color = ur.text)
                        // Another device reset sync: why this one asks to unlock when it used to sync.
                        if (sync?.optBoolean("resetElsewhere") == true) Text(stringResource(R.string.cloud_locked_reset), color = ur.text, style = MaterialTheme.typography.bodyMedium)
                        Text(stringResource(R.string.cloud_locked_detail), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
                        // Stretching a typed code into a key takes a moment, and this card may be all that's in view.
                        PageProgress(slow)
                        FormError(unlockError)
                        PrimaryButton(stringResource(R.string.cloud_scan_code), {
                            unlockError = null
                            scanning = true
                        }, Modifier.fillMaxWidth(), enabled = !busy, icon = Icons.Outlined.QrCodeScanner)
                        // One box for whatever they have: the engine tells a device code, a recovery code and a passphrase apart.
                        val label = stringResource(syncUnlockLabel(secretKind))
                        Text(label, color = ur.text2, style = MaterialTheme.typography.bodyMedium)
                        SecretField(secret, { secret = it; unlockError = null }, label, hidden = secretKind == "passphrase") { if (!busy && secret.isNotBlank()) unlock(secret) }
                        SecondaryButton(stringResource(R.string.cloud_unlock), { unlock(secret) }, Modifier.fillMaxWidth(), enabled = !busy && secret.isNotBlank())
                        TextButton({ if (!busy) { error = null; dialog = "reset" } }, contentPadding = PaddingValues(horizontal = 0.dp, vertical = 8.dp)) { Text(stringResource(R.string.cloud_cant_unlock), color = ur.muted) }
                    }
                } }
                // One tap: the key is made here with its recovery code, which comes back to be shown. Without the plan there's nothing to turn on yet.
                SyncKey.None -> if (turnOn || !household || plan != PlanNotice.Subscribe) item(key = "sync:off") { Box(pageItem().then(heldStatus)) {
                    CloudCard {
                        if (turnOn) {
                            Text(stringResource(if (household) R.string.cloud_household_encrypted else R.string.cloud_encrypted_sync_detail), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
                            PrimaryButton(stringResource(R.string.cloud_turn_on_sync), { if (!busy) call("sync_setup") { vm.service("sync_now") } }, Modifier.fillMaxWidth(), enabled = !busy)
                        } else Text(stringResource(R.string.cloud_subscription_needed), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
                    }
                } }
                // The engine couldn't say (offline, most likely): tapping asks again and says what's wrong.
                SyncKey.Unknown -> if (askKey) item(key = "sync:ask") {
                    ListCard(pageItem()) { ListRow(stringResource(R.string.cloud_set_up_or_unlock), icon = Icons.Outlined.Key, onClick = { if (!busy) work { keyInfo = NativeServices.read("sync_key_info") as? JSONObject } }) }
                }
            }
            // 4. Devices registered for sync.
            if (unlocked) {
                item(key = "devices:title") { Box(pageItem()) { SectionTitle(stringResource(R.string.cloud_devices)) } }
                item(key = "devices") {
                    ListCard(pageItem().animateContentSize().heldBack(devicesPage)) {
                        devices.forEach { device ->
                            ListRow(deviceTitle(device), subtitle = deviceDetail(device, now), note = deviceNote(device), stackable = true,
                                icon = if (device.current) Icons.Outlined.Smartphone else Icons.Outlined.Devices,
                                iconTint = ur.text2, iconFill = ur.zeroSoft, chevron = false, divider = true,
                                trailing = if (device.current) null else ({
                                    TextButton({ removingDevice = device }, enabled = !busy && !device.pending) {
                                        Text(stringResource(R.string.common_remove), color = ur.negative)
                                    }
                                }))
                        }
                        ListRow(stringResource(R.string.pair_add_device), icon = Icons.Outlined.Add, onClick = { if (!busy) { error = null; dialog = "addDevice" } })
                    }
                }
                item(key = "devices:note") { Text(stringResource(R.string.cloud_devices_note), pageItem().padding(horizontal = 4.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall) }
            }
            // 5. Budgets, only the ones that need something: a name, one sentence and one action. The rest are counted.
            if (budgets.rows.isNotEmpty() || budgets.syncing > 0) {
                item(key = "budgets:title") { Box(pageItem()) { SectionTitle(stringResource(R.string.cloud_budgets)) } }
                item(key = "budgets") {
                    ListCard(pageItem().animateContentSize().then(heldStatus)) {
                        budgets.rows.forEachIndexed { index, row ->
                            val entry = row.entry
                            Column(Modifier.padding(horizontal = 16.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Text(entry.text("name"), Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold, color = ur.text)
                                }
                                if (row.need != BudgetNeed.Notice || entry.text("message").isNotBlank()) {
                                    Text(budgetSentence(row), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
                                }
                                entry.optJSONArray("notes")?.let { notes -> for (i in 0 until notes.length()) Text(notes.optString(i), style = MaterialTheme.typography.bodySmall, color = ur.muted) }
                                when (row.need) {
                                    BudgetNeed.Notice -> if (entry.text("noticeToken").isNotBlank()) SecondaryButton(stringResource(android.R.string.ok), {
                                        call("sync_dismiss_notes", JSONObject().put("id", entry.text("id")).put("token",entry.text("noticeToken"))) { vm.service("sync_now") }
                                    }, enabled = !busy)
                                    // A budget kept only on this device: one tap adds it to the account.
                                    BudgetNeed.DeviceOnly -> SecondaryButton(stringResource(R.string.cloud_start_syncing), {
                                        call("sync_enable", JSONObject().put("enabled", true).put("ids", JSONArray().put(entry.text("id")))) { vm.service("sync_now") }
                                    }, enabled = !busy)
                                    BudgetNeed.Failed -> SecondaryButton(stringResource(R.string.cloud_sync_now), { if (!busy) call("sync_now") }, enabled = !busy)
                                    // Recovering a kept copy is the library's.
                                    BudgetNeed.KeptCopy -> SecondaryButton(stringResource(R.string.cloud_open_library), openLibrary)
                                    BudgetNeed.Update, BudgetNeed.NeedsPlan -> {}
                                }
                            }
                            if (index < budgets.rows.lastIndex || budgets.syncing > 0) Hairline(start = 16.dp)
                        }
                        if (budgets.syncing > 0) ListRow(Words.count(R.plurals.cloud_budgets_syncing, budgets.syncing.toLong()), onClick = openLibrary)
                    }
                }
            }
        }
        // 6. What few people need, and nobody often, stays closed until it's opened. It opens and closes by sliding.
        if (known) item(key = "more") {
            ListCard(pageItem().animateContentSize().then(heldStatus)) {
                ListRow(stringResource(R.string.cloud_more), onClick = { more = !more }, chevron = false, divider = more,
                    trailing = { Icon(if (more) Icons.Outlined.ExpandLess else Icons.Outlined.ExpandMore, null, Modifier.size(20.dp), tint = ur.muted) })
                if (more) {
                    if (signedIn.isNotBlank()) {
                        SwitchRow(stringResource(R.string.cloud_sync_automatically), automatic, { automatic = it; preferences.automaticSync = it }, subtitle = stringResource(R.string.cloud_while_open), divider = true)
                        if (unlocked) {
                            // A replacement code needs the new sync (cloud/recovery.rs).
                            if (newSync) ListRow(stringResource(R.string.cloud_new_recovery_code), onClick = { if (!busy) { error = null; dialog = "newCode" } }, divider = true)
                            ListRow(stringResource(R.string.cloud_lock), onClick = { if (!busy) call("sync_lock") }, chevron = false, divider = true)
                            ListRow(stringResource(R.string.cloud_reset_sync), onClick = { if (!busy) { error = null; dialog = "reset" } }, divider = true)
                        }
                        // The plan's details: how it stands, and the store's own pages for it.
                        overview?.optJSONObject("sync")?.let { standing ->
                            val day = planDay(overview, "endsAt")?.let { stringResource(R.string.cloud_plan_ends, Money.date(it.toString())) }
                                ?: planDay(overview, "renewsAt")?.let { stringResource(R.string.cloud_plan_renews, Money.date(it.toString())) }
                            if (standing.optBoolean("active") || (!household && canSync(overview) == false)) ListRow(stringResource(if (standing.optBoolean("active")) R.string.cloud_subscription_active else R.string.cloud_subscription_needed), subtitle = day, chevron = false, divider = true)
                        }
                        ListRow(stringResource(R.string.cloud_manage_subscription), onClick = { work { billing.manage() } }, divider = true)
                        ListRow(stringResource(R.string.cloud_restore_purchases), onClick = { work { purchaseMessage(billing.restore()) } }, chevron = false, divider = true)
                    }
                    ListRow(stringResource(R.string.cloud_privacy), onClick = { if (!busy) call("account_open", JSONObject().put("next", "/privacy/app/")) }, divider = signedIn.isNotBlank())
                    if (signedIn.isNotBlank()) ListRow(stringResource(R.string.cloud_delete_account), titleColor = ur.negative, onClick = { if (!busy) { confirmation = ""; dialog = "deleteAccount" } })
                }
            }
        }
    } }
    // A code the phone's own camera opened the app with: done with as this screen's scanner would.
    // Signed out, it waits for the sign-in.
    LaunchedEffect(scannedLink, signedIn, unlocked, status == null) {
        val link = scannedLink ?: return@LaunchedEffect
        if (status == null || signedIn.isBlank()) return@LaunchedEffect
        PageRequests.syncLink.value = null
        when {
            syncCodeIsInvitation(link) -> joining = link
            syncCodeIsRequest(link) && unlocked -> approvingLink = link
            syncCodeIsRequest(link) -> toast(context.getString(R.string.cloud_link_unlock_first), false)
            unlocked -> toast(context.getString(R.string.cloud_link_already_syncs), false)
            else -> unlock(link)
        }
    }
    approvingLink?.let { code ->
        AlertDialog(onDismissRequest = { if (!busy) approvingLink = null },
            title = { Text(stringResource(R.string.pair_approve_title)) },
            text = { Text(stringResource(R.string.pair_approve_message)) },
            confirmButton = { TextButton({
                approvingLink = null
                call("sync_pair_approve", JSONObject().put("code", code)) { deviceAdded() }
            }, enabled = !busy) { Text(stringResource(R.string.pair_approve)) } },
            dismissButton = { TextButton({ approvingLink = null }, enabled = !busy) { Text(stringResource(R.string.common_cancel)) } })
    }
    // From joining one, it's where the budget is and opens; but a recovery code is saved first.
    if (signedIn.isNotBlank() && (sharedPage == "open" && household || sharedPage == "joined" && recoveryCode.isBlank())) key(signedIn, unlocked) {
        SharedBudgetsScreen(vm, signedIn, unlocked, justJoined = sharedPage == "joined") { sharedPage = ""; work {} }
    }
    if (joining.isNotEmpty()) key(joining) {
        JoinBudgetSheet(signedIn, joining, { joining = "" }) { held ->
            joining = ""
            if (!held) sharedPage = "joined"
            work { if (!held) syncForSharing(vm) }
        }
    }
    if (dialog == "signOut") AlertDialog(onDismissRequest = { dialog = "" }, title = { Text(stringResource(R.string.sign_out_of_urbudget)) },
        text = { Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(stringResource(R.string.sync_stops_on_this_device_and_it_forgets_the))
            if ((sharing?.optJSONArray("shared")?.length() ?: 0) > 0) Text(stringResource(R.string.household_sign_out))
        } },
        confirmButton = { TextButton({ dialog = ""; call("account_sign_out") }) { Text(stringResource(R.string.assistant_sign_out), color = ur.negative) } },
        dismissButton = { TextButton({ dialog = "" }) { Text(stringResource(R.string.common_cancel)) } })
    if (dialog == "addDevice") AddDeviceDialog({ dialog = "" }) { dialog = ""; deviceAdded() }
    // What was scanned goes to the engine as it is: it says what the code is, and what's wrong with one that isn't UrBudget's.
    if (scanning) SyncCodeScanner(
        found = { scanning = false; if (syncCodeIsInvitation(it)) joining = it else unlock(it) },
        unavailable = { scanning = false; unlockError = context.getString(R.string.pair_scanner_unavailable) },
        close = { scanning = false })
    // Nothing to choose or type: a reset makes the new key here, and its recovery code comes back to be shown.
    if (dialog == "reset") AlertDialog(onDismissRequest = { if (!busy) dialog = "" }, title = { Text(stringResource(R.string.cloud_reset_title)) },
        text = { Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(stringResource(R.string.cloud_reset_recovery_warning))
            Text(stringResource(R.string.cloud_reset_message))
            // On the new sync the device that resets uploads the budgets it was syncing by itself, and every other
            // device receives them and keeps its own copy to recover. An account still on the older sync moves to the
            // new one with the new key (sync.rs `reset_and_move`), and every budget on this device uploads again.
            val newSync = syncProtocol(status, keyInfo) == 2
            Text(stringResource(if (newSync) R.string.cloud_reset_resyncs else R.string.cloud_reset_keeps_upload))
            Text(stringResource(R.string.cloud_reset_devices))
            if (newSync) Text(stringResource(R.string.cloud_reset_copies))
            // Asked from a device that can't unlock: there may be a way that deletes nothing.
            if (owned != null) Text(stringResource(R.string.cloud_close_shared))
            if (!unlocked) Text(stringResource(R.string.cloud_reset_instead))
            error?.let { FormError(it) }
        } },
        confirmButton = { TextButton({ call("sync_reset", JSONObject().put("closeOwned", owned)) { dialog = ""; vm.service("sync_now") } }, enabled = !busy) { Text(stringResource(R.string.cloud_reset_sync), color = ur.negative) } },
        dismissButton = { TextButton({ dialog = "" }, enabled = !busy) { Text(stringResource(R.string.common_cancel)) } })
    // The code or passphrase the key was made from can't be shown again, so a lost one is replaced. Only a reset retires it.
    removingDevice?.let { device ->
        AlertDialog(
            onDismissRequest = { if (!busy) removingDevice = null },
            title = { Text(stringResource(R.string.cloud_remove_device)) },
            text = { Text(listOfNotNull(deviceTitle(device), device.deviceInfo).joinToString(" · ") + "\n\n" + stringResource(R.string.cloud_remove_device_detail)) },
            confirmButton = {
                TextButton({
                    removingDevice = null
                    call("sync_remove_device", JSONObject().put("id", device.id)) {
                        devicesRevision++
                        vm.service("sync_now")
                    }
                }, enabled = !busy) { Text(stringResource(R.string.common_remove), color = ur.negative) }
            },
            dismissButton = { TextButton({ removingDevice = null }, enabled = !busy) { Text(stringResource(R.string.common_cancel)) } },
        )
    }
    if (dialog == "newCode") AlertDialog(onDismissRequest = { if (!busy) dialog = "" }, title = { Text(stringResource(R.string.cloud_new_code_title)) },
        text = { Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(stringResource(R.string.cloud_new_code_message))
            // The server keeps one replacement at a time (`recovery` in the status).
            if (sync?.optBoolean("recovery") == true) Text(stringResource(R.string.cloud_new_code_replaces))
            error?.let { FormError(it) }
        } },
        confirmButton = { TextButton({ call("sync_recovery_create") { dialog = "" } }, enabled = !busy) { Text(stringResource(R.string.cloud_new_code_confirm)) } },
        dismissButton = { TextButton({ dialog = "" }, enabled = !busy) { Text(stringResource(R.string.common_cancel)) } })
    if (dialog == "move") {
        // Moving is the person's choice: devices on older versions stop syncing until updated.
        val needsPassphrase = syncMoveNeedsPassphrase(status)
        FormDialog(stringResource(R.string.cloud_move_confirm_title), { dialog = ""; phrase = "" }, confirm = stringResource(R.string.cloud_move_action),
            enabled = !busy && (!needsPassphrase || phrase.length >= 8), onConfirm = {
            call("sync_upgrade", syncMoveParams(status, phrase)) { dialog = ""; phrase = ""; notice = context.getString(R.string.cloud_move_done); vm.service("sync_now") }
        }) {
            Text(stringResource(R.string.cloud_move_warning))
            if (needsPassphrase) FilledField(phrase, { phrase = it }, label = { Text(stringResource(R.string.cloud_passphrase_field)) }, visualTransformation = PasswordVisualTransformation(), singleLine = true)
            // A saved key from before a passphrase reset elsewhere fails here; the status poll then asks for the passphrase.
            error?.let { FormError(it) }
        }
    }
    if (dialog == "deleteAccount") FormDialog(stringResource(R.string.cloud_delete_title), { dialog = "" }, stringResource(R.string.cloud_delete_confirm), enabled = !busy && confirmation.trim().equals(signedIn, ignoreCase = true), onConfirm = {
        call("account_delete", JSONObject().put("confirm", confirmation).put("closeOwned", owned)) { dialog = "" }
    }) { Text(stringResource(R.string.cloud_delete_message)); if (owned != null) Text(stringResource(R.string.cloud_close_shared)); Field(confirmation, { confirmation = it }, stringResource(R.string.cloud_delete_type, signedIn)) }
    // Last, so it rises over whatever else is open.
    if (recoveryCode.isNotBlank()) RecoveryCodeDialog(recoveryCode, busy) { codeSaved() }
}

/**
 * The box a sync code or passphrase is typed into: left to right in any language, and with no
 * suggestions or corrections from the keyboard. A passphrase is [hidden] as it's typed until the
 * eye is tapped; a code is 24 characters to check against another screen, so it shows.
 */
@Composable
private fun SecretField(value: String, onChange: (String) -> Unit, label: String, hidden: Boolean, onDone: () -> Unit) {
    var shown by remember(hidden) { mutableStateOf(!hidden) }
    TextField(value, onChange, Modifier.fillMaxWidth().semantics { contentDescription = label }, singleLine = true, shape = RoundedCornerShape(12.dp), colors = fieldColors(),
        textStyle = LocalTextStyle.current.copy(fontFamily = FontFamily.Monospace, textDirection = TextDirection.Ltr),
        visualTransformation = if (shown) VisualTransformation.None else PasswordVisualTransformation(),
        trailingIcon = if (hidden) ({ IconButton({ shown = !shown }) {
            Icon(if (shown) Icons.Outlined.VisibilityOff else Icons.Outlined.Visibility, stringResource(if (shown) R.string.cloud_hide_typed else R.string.cloud_show_typed), tint = ur.muted)
        } }) else null,
        keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Password, imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { onDone() }))
}

/** A white card with its contents padded, for a section of controls. */
@Composable
private fun CloudCard(content: @Composable ColumnScope.() -> Unit) {
    // A line that comes or goes inside (a bar while unlocking, a problem, the code field) grows or shrinks the card smoothly.
    ListCard(Modifier.animateContentSize()) { Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp), content = content) }
}
