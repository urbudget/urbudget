package app.urbudget.nativeapp.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.PersistableBundle
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.SecureFlagPolicy
import app.urbudget.nativeapp.NativeServices
import app.urbudget.nativeapp.R
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** Keep the entire confirmation scope from Rust. Invitation text only accompanies its own actions. */
internal fun householdRequest(request: JSONObject, account: String, recipient: String, code: String): JSONObject =
    JSONObject(request.toString()).apply {
        put("forEmail", account)
        when (getString("action")) {
            "invite" -> put("email", recipient.trim())
            "preview", "accept", "decline" -> put("invitation", code.trim())
        }
    }

private fun JSONObject.items(name: String): List<JSONObject> {
    val array = optJSONArray(name) ?: return emptyList()
    return List(array.length()) { array.getJSONObject(it) }
}

@Composable
internal fun HouseholdDialog(
    account: String, unlocked: Boolean, pending: String,
    close: (String, String?) -> Unit, refresh: suspend (Boolean) -> Unit
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var panel by remember { mutableStateOf(JSONObject()) }
    var preview by remember { mutableStateOf<JSONObject?>(null) }
    var picked by remember { mutableStateOf<JSONObject?>(null) }
    var title by remember { mutableStateOf("") }
    var recipient by remember { mutableStateOf("") }
    var code by remember { mutableStateOf(pending) }
    var issued by remember { mutableStateOf<JSONObject?>(null) }
    var copied by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    fun run(request: JSONObject? = null, sync: Boolean = true) {
        if (busy) return
        busy = true
        error = null
        scope.launch {
            try {
                if (request != null) {
                    val answer = withContext(Dispatchers.IO) {
                        NativeServices.answer("sync_membership", householdRequest(request, account, recipient, code)).value as JSONObject
                    }
                    picked = null
                    recipient = ""
                    if (answer.has("preview")) {
                        preview = answer.getJSONObject("preview")
                        return@launch
                    }
                    if (answer.optBoolean("needsSync")) {
                        refresh(false)
                        close(code, panel.optString("setup"))
                        return@launch
                    }
                    code = ""
                    preview = null
                    if (answer.has("invitation")) {
                        issued = answer
                        copied = false
                    }
                }
                panel = JSONObject()
                if (sync) refresh(unlocked)
                panel = withContext(Dispatchers.IO) {
                    NativeServices.answer("sync_household", JSONObject().put("forEmail", account)).value as JSONObject
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                error = e.message ?: context.getString(R.string.common_try_again)
                picked = null
            } finally {
                busy = false
            }
        }
    }
    LaunchedEffect(Unit) { run(sync = false) }
    fun dismiss() {
        if (busy) return
        when {
            picked != null -> { picked = null; recipient = "" }
            issued != null -> issued = null
            preview != null -> { preview = null; code = "" }
            else -> close("", null)
        }
    }
    val choice = picked
    val reviewing = preview
    val result = issued
    val inviting = choice?.getJSONObject("request")?.optString("action") == "invite"
    AlertDialog(
        properties = DialogProperties(securePolicy = SecureFlagPolicy.SecureOn),
        onDismissRequest = ::dismiss,
        title = { Text(choice?.getString("label") ?: stringResource(R.string.cloud_household)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                PageProgress(heldFor(busy), Modifier.fillMaxWidth())
                error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                when {
                    result != null -> {
                        Text(result.getString("notice"))
                        SecondaryButton(stringResource(if (copied) R.string.recovery_copied else R.string.recovery_copy), {
                            val clip = ClipData.newPlainText(context.getString(R.string.cloud_household), result.getString("invitation"))
                            clip.description.extras = PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
                            (context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager).setPrimaryClip(clip)
                            copied = true
                        })
                    }
                    choice != null -> {
                        Text(title, style = MaterialTheme.typography.titleSmall)
                        choice.optString("detail").takeIf { it.isNotBlank() }?.let { Text(it) }
                        if (inviting) TextField(recipient, { recipient = it }, singleLine = true, enabled = !busy,
                            label = { Text(stringResource(R.string.cloud_email)) },
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email))
                    }
                    reviewing != null -> HouseholdRow(reviewing, busy) { title = reviewing.getString("title"); picked = it }
                    else -> {
                        Text(stringResource(R.string.cloud_household_detail))
                        if (!panel.isNull("join")) {
                            TextField(code, { code = it.take(2048) }, singleLine = true, enabled = !busy,
                                label = { Text(panel.getString("join")) }, visualTransformation = PasswordVisualTransformation(),
                                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password))
                            SecondaryButton(stringResource(R.string.common_review), { run(JSONObject().put("action", "preview")) },
                                enabled = !busy && code.isNotBlank())
                        }
                        if (panel.has("notice")) Text(panel.getString("notice"))
                        for (row in panel.items("rows")) {
                            HorizontalDivider()
                            HouseholdRow(row, busy) { title = row.getString("title"); picked = it }
                            for (person in row.items("people")) Column(Modifier.padding(start = 12.dp)) {
                                HouseholdRow(person, busy) {
                                    title = row.getString("title") + " · " + person.getString("title")
                                    picked = it
                                }
                            }
                        }
                    }
                }
            }
        },
        confirmButton = {
            if (choice != null) TextButton({ run(choice.getJSONObject("request")) }, enabled = !busy && (!inviting || '@' in recipient)) {
                Text(choice.getString("label"))
            } else if (result == null && reviewing == null) TextButton({ run() }, enabled = !busy) {
                Text(stringResource(if (unlocked) R.string.cloud_sync_now else R.string.page_try_again))
            }
        },
        dismissButton = { TextButton(::dismiss, enabled = !busy) {
            Text(stringResource(if (choice != null || reviewing != null) R.string.common_cancel else R.string.common_done))
        } }
    )
}

@Composable
private fun HouseholdRow(row: JSONObject, busy: Boolean, pick: (JSONObject) -> Unit) {
    Text(row.getString("title"), style = MaterialTheme.typography.titleSmall)
    Text(row.getString("info"))
    for (action in row.items("actions")) TextButton({ pick(action) }, enabled = !busy) { Text(action.getString("label")) }
}
