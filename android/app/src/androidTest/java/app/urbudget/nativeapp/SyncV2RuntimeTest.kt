package app.urbudget.nativeapp

import android.system.Os
import kotlinx.coroutines.runBlocking
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.work.WorkInfo
import androidx.work.WorkManager
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.Assume.assumeTrue
import org.junit.runner.RunWith
import java.util.UUID
import java.util.concurrent.TimeUnit

/** Run only on the disposable CodexSyncV2Qa emulator against wrangler dev. No production account. */
@RunWith(AndroidJUnit4::class)
class SyncV2RuntimeTest {
    @Test fun automaticLibraryRetriesAndDeletionSurviveActivityBackgrounding() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val args = InstrumentationRegistry.getArguments()
        val origin = args.getString("syncQaOrigin")
        assumeTrue("Opt-in local Worker test", origin in setOf("http://10.0.2.2:8788", "http://127.0.0.1:8788"))
        val context = instrumentation.targetContext
        require(BuildConfig.DEBUG && context.packageName in setOf("app.urbudget.nativeapp", "app.urbudget.syncqa"))
        Os.setenv("URBUDGET_API", origin!!, true)
        // Instrumentation starts before the activity installs its string resources.
        Words.source = ResourceWords(context.resources)
        NativeServices.initialize(context)
        assertEquals(origin, (NativeServices.call("cloud_status") as JSONObject).getString("site"))
        /** The open budget renamed, as Settings › Budget saves it: one edit. Its reply has the new token. */
        fun rename(name: String, token: String) = NativeServices.call("edit_budget", JSONObject().put("expectedToken", token).put("steps", JSONArray()
            .put(JSONObject().put("method", "workflow").put("params", JSONObject().put("action", JSONObject().put("type", "setBudgetSettings").put("name", name)))))) as JSONObject
        val email = "sync-v2-android-20261028@example.test"
        val login = NativeServices.call("account_start", JSONObject().put("email", email)) as JSONObject
        val code = login.getString("devCode")
        NativeServices.call("account_verify", JSONObject().put("email", email).put("code", code))
        NativeServices.call("sync_setup", JSONObject().put("passphrase", "synthetic sync v2 qa only"))
        val fixture = JSONObject(instrumentation.context.assets.open("native-roundtrip.json").bufferedReader().use { it.readText() })
            .put("name", "Android lifecycle ${UUID.randomUUID()}")
        val id = NativeServices.call("create_budget", JSONObject().put("budget", fixture)) as String
        var snapshot = NativeServices.call("library_open", JSONObject().put("id", id)) as JSONObject
        val first = NativeServices.call("sync_now") as JSONObject
        assertEquals(first.toString(), "ok", first.getString("state"))

        // Locked v2 still consumes the catalog through the actual scheduled worker. It must
        // retain this local edit in the outgoing queue until the passphrase is unlocked again.
        NativeServices.call("sync_lock")
        // Follow the same repository/SQLite commit boundary as an accepted SMS review.
        // With sync locked, its transaction and duplicate marker must remain queued.
        val sms = BankSms("sms:sync-v2-qa-${UUID.randomUUID()}", "SyntheticBank", 1000,
            "Purchase USD 12.34 at Synthetic Shop on 2026-10-24")
        val smsRequest = SmsBatch(listOf(sms), syntheticSmsAnalysis(sms)).params()
            .put("decisions", JSONArray().put(JSONObject().put("index", 0).put("action", "new").put("matchId", JSONObject.NULL)))
        val imported = runBlocking {
            val repository = BudgetRepository(SqliteBudgetStorage(context))
            val shown = repository.load()
            repository.command("smsBatchApply", smsRequest,
                BudgetEditGuard.command(shown.budget, shown.identity, "smsBatchApply", smsRequest))
        }.budget!!
        val smsTransactionId = imported.getJSONArray("transactions").let { it.getJSONObject(it.length() - 1).getString("id") }
        assertEquals(fixture.getJSONArray("transactions").length() + 1, imported.getJSONArray("transactions").length())
        snapshot = NativeServices.call("load_budget") as JSONObject
        rename("Locked pending edit ${UUID.randomUUID()}", snapshot.getString("token"))
        val lockedDeadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(45)
        var lockedReport = NativeServices.syncStatus.value?.optJSONObject("sync")?.optJSONObject("last")
        fun lockedAttemptCompleted() = lockedReport?.let { it.optString("state") == "locked" && it.has("changedBudgets") && it.optString("at") != first.optString("at") } == true
        while (!lockedAttemptCompleted() && System.nanoTime() < lockedDeadline) {
            Thread.sleep(200)
            lockedReport = NativeServices.syncStatus.value?.optJSONObject("sync")?.optJSONObject("last")
        }
        assertTrue("Locked v2 must run a new scheduled catalog reconciliation: $lockedReport", lockedAttemptCompleted())
        assertTrue("Locked report must include v2 invalidations", lockedReport?.has("changedBudgets") == true)
        val lockedEntries = (NativeServices.call("library_snapshot") as JSONObject).getJSONArray("entries")
        assertTrue("Locked worker must not upload pending financial edits", (0 until lockedEntries.length()).map(lockedEntries::getJSONObject).first { it.getString("id") == id }.optBoolean("pending"))
        NativeServices.call("sync_setup", JSONObject().put("passphrase", "synthetic sync v2 qa only"))
        val unlocked = NativeServices.call("sync_now") as JSONObject
        assertEquals("First unlocked delivery failed: $unlocked", "ok", unlocked.getString("state"))

        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            instrumentation.waitForIdleSync()
            snapshot = NativeServices.call("load_budget") as JSONObject
            snapshot = rename("Android background save ${UUID.randomUUID()}", snapshot.getString("token"))
            activity.moveToState(Lifecycle.State.CREATED)
            // The save/onStop hooks must enqueue this unique request themselves.
            val manager = WorkManager.getInstance(context)
            val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(90)
            var scheduled = manager.getWorkInfosForUniqueWork("account-sync").get(10, TimeUnit.SECONDS)
            while (scheduled.none { it.state == WorkInfo.State.SUCCEEDED } && System.nanoTime() < deadline) {
                Thread.sleep(200)
                scheduled = manager.getWorkInfosForUniqueWork("account-sync").get(10, TimeUnit.SECONDS)
            }
            assertTrue("App lifecycle must schedule and complete sync: $scheduled", scheduled.any { it.state == WorkInfo.State.SUCCEEDED })
            val uploadDeadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(30)
            var pending = true
            while (pending && System.nanoTime() < uploadDeadline) {
                val entries = (NativeServices.call("library_snapshot") as JSONObject).getJSONArray("entries")
                pending = (0 until entries.length()).map(entries::getJSONObject).first { it.getString("id") == id }.optBoolean("pending")
                if (pending) Thread.sleep(200)
            }
            if (pending) {
                val last = (NativeServices.call("cloud_status") as JSONObject).optJSONObject("sync")?.optJSONObject("last")
                throw AssertionError("Outgoing queue did not drain. First delivery $unlocked, latest $last")
            }
            activity.moveToState(Lifecycle.State.RESUMED)
        }
        val status = NativeServices.call("cloud_status") as JSONObject
        assertEquals(status.toString(), "ok", status.getJSONObject("sync").getJSONObject("last").getString("state"))
        NativeServices.call("editor_checkpoint", JSONObject().put("budgetId", id).put("id", "qa-editor").put("epoch", "2")
            .put("target", "transaction").put("baseline", JSONObject()).put("values", JSONObject().put("amount", "12 +")))
        NativeServices.call("editor_discard", JSONObject().put("budgetId", id).put("id", "qa-editor").put("epoch", "1"))
        val drafts = NativeServices.call("editor_recovery", JSONObject().put("budgetId", id)) as JSONArray
        assertEquals(2L, drafts.getJSONObject(0).getLong("epoch"))
        assertEquals("12 +", drafts.getJSONObject(0).getJSONObject("draft").getString("amount"))
        NativeServices.call("editor_discard", JSONObject().put("budgetId", id).put("id", "qa-editor").put("epoch", "2"))
        NativeServices.call("library_trash", JSONObject().put("id", id))
        assertTrue((NativeServices.call("load_budget") as JSONObject).isNull("budget"))
        assertNull(SqliteBudgetStorage(context).read())
        // With no budget open, an edit is refused.
        assertThrows(Exception::class.java) { rename("Nowhere", snapshot.getString("token")) }
        NativeServices.call("sync_now")
        NativeServices.call("library_restore", JSONObject().put("id", id))
        NativeServices.call("sync_now")
        NativeServices.call("library_open", JSONObject().put("id", id))
        NativeServices.call("library_evict", JSONObject().put("id", id))
        assertTrue((NativeServices.call("load_budget") as JSONObject).isNull("budget"))
        val restored = NativeServices.call("library_open", JSONObject().put("id", id)) as JSONObject
        assertTrue(restored.getJSONObject("budget").getString("name").startsWith("Android background save"))
        val restoredBudget = restored.getJSONObject("budget")
        val restoredTransactions = restoredBudget.getJSONArray("transactions")
        val restoredSms = (0 until restoredTransactions.length()).map(restoredTransactions::getJSONObject).single { it.getString("id") == smsTransactionId }
        assertEquals(-1234L, restoredSms.getLong("amount"))
        assertEquals("uncleared", restoredSms.getString("status"))
        val restoredSources = restoredBudget.getJSONArray("smsImportedMessageIds")
        assertTrue("SMS duplicate protection must survive a cloud-only restore", (0 until restoredSources.length()).any { restoredSources.getString(it) == sms.id })
        // Use the same displayed actions and scope as the account screen, through JNI.
        fun household() = NativeServices.call("sync_household", JSONObject().put("forEmail", email)) as JSONObject
        val sync = (NativeServices.call("account_overview") as JSONObject).getJSONObject("sync")
        // This local server deliberately offers sharing. Derive the expectation from the
        // release under test, never from the response whose correctness we want to test.
        if (BuildConfig.VERSION_NAME.startsWith("1.1.")) {
            assertNull("A peer invitation test needs the feature release", args.getString("peerKey"))
            assertFalse(sync.optBoolean("household"))
            val panel = household()
            assertTrue(panel.isNull("join"))
            assertEquals(0, panel.getJSONArray("rows").length())
            val promote = JSONObject().put("forEmail", email).put("action", "promote").put("uid", id)
            assertThrows(ServiceError::class.java) { NativeServices.call("sync_membership", promote) }
        } else {
            fun firstRow() = household().getJSONArray("rows").getJSONObject(0)
            fun act(row: JSONObject, name: String, role: String? = null): JSONObject {
                val actions = row.getJSONArray("actions")
                val request = (0 until actions.length()).map { actions.getJSONObject(it).getJSONObject("request") }
                    .first { it.getString("action") == name && (role == null || it.optString("role") == role) }
                val params = app.urbudget.nativeapp.ui.householdRequest(request, email, "guest@example.test", "")
                return NativeServices.call("sync_membership", params) as JSONObject
            }
            assertTrue(sync.getBoolean("household"))
            act(firstRow(), "promote")
            repeat(3) { NativeServices.call("sync_now") }
            val invitation = act(firstRow(), "invite", "editor").getString("invitation")
            assertTrue(invitation.isNotBlank())
            val peerKey = args.getString("peerKey")
            fun peer(step: String, body: String = "") {
                val connection = java.net.URL("http://127.0.0.1:8791/$step").openConnection() as java.net.HttpURLConnection
                try {
                    connection.instanceFollowRedirects = false
                    connection.connectTimeout = 5000
                    connection.readTimeout = 45000
                    connection.setRequestProperty("Authorization", "Bearer $peerKey")
                    connection.requestMethod = "POST"
                    connection.doOutput = true
                    connection.outputStream.use { it.write(body.toByteArray()) }
                    assertEquals(step, 204, connection.responseCode)
                } finally {
                    connection.disconnect()
                }
            }
            if (peerKey != null) {
                peer("accept", invitation)
                repeat(3) { NativeServices.call("sync_now") }
                peer("edit")
                repeat(3) { NativeServices.call("sync_now") }
                val shared = (NativeServices.call("load_budget") as JSONObject).getJSONObject("budget")
                assertEquals("Edited on desktop", shared.getString("name"))
                val sources = shared.getJSONArray("smsImportedMessageIds")
                assertTrue((0 until sources.length()).any { sources.getString(it) == sms.id })
                val repository = BudgetRepository(SqliteBudgetStorage(context))
                val shown = runBlocking { repository.load() }
                val from = requireNotNull(shown.revision)
                peer("transaction")
                val report = NativeServices.call("sync_now") as JSONObject
                val library = NativeServices.call("library_snapshot") as JSONObject
                val to = requireNotNull(syncRefreshRevision(report, library, from)) { report.toString() }
                val delta = NativeServices.call("load_budget", JSONObject().put("light", true).put("sinceToken", from)) as JSONObject
                assertNotNull(BudgetEdit.receive(delta, from, to))
                val refreshed = runBlocking { repository.loadAfterSync(requireNotNull(shown.budget), from, to) }
                assertEquals(to, refreshed.revision)
                val next = requireNotNull(refreshed.budget)
                assertNotNull(next.getJSONArray("transactions").let { rows ->
                    (0 until rows.length()).map(rows::getJSONObject).firstOrNull { it.optString("id") == "desktop-row" }
                })
                assertTrue(sameBudget(next, (NativeServices.call("load_budget", JSONObject().put("light", true)) as JSONObject).getJSONObject("budget")))
            }
            val person = firstRow().getJSONArray("people").getJSONObject(0)
            assertEquals("guest@example.test", person.getString("title"))
            act(person, "remove")
            if (peerKey != null) {
                repeat(3) { NativeServices.call("sync_now") }
                peer("removed")
            }
            assertEquals(0, firstRow().getJSONArray("people").length())
        }
        NativeServices.call("sync_lock")
        assertEquals(0, household().getJSONArray("rows").length())
        NativeServices.call("account_sign_out")
        val privateId = NativeServices.call("create_budget", JSONObject().put("budget", fixture)) as String
        val rows = (NativeServices.call("library_snapshot") as JSONObject).getJSONArray("entries")
        val privateEntry = (0 until rows.length()).map(rows::getJSONObject).first { it.getString("id") == privateId }
        assertEquals("local", privateEntry.getString("scope"))
    }
}
