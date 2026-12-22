package app.urbudget.nativeapp

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class SharedServiceReadsTest {
    @Test fun reopeningAScreenJoinsItsDownloadAndCancellationOnlyDetachesTheSubscriber() = runTest {
        val reads = SharedServiceReads(backgroundScope)
        val release = CompletableDeferred<Unit>()
        var requests = 0
        val first = async { reads.request("bank:budget-a:revision-1") { requests++; release.await(); "review" } }
        runCurrent()
        assertEquals(1, requests)
        first.cancelAndJoin()
        val reopened = async { reads.request("bank:budget-a:revision-1") { error("Must join the existing download") } }
        runCurrent()
        release.complete(Unit)
        assertEquals("review", reopened.await())
        assertEquals("fresh", reads.request("bank:budget-a:revision-1") { requests++; "fresh" })
        assertEquals(2, requests)
    }

    @Test fun anotherBudgetRevisionNeverReceivesTheOldReview() = runTest {
        val reads = SharedServiceReads(backgroundScope)
        val release = CompletableDeferred<Unit>()
        val old = async { reads.request("bank:budget-a:revision-1") { release.await(); "old" } }
        runCurrent()
        assertEquals("new", reads.request("bank:budget-a:revision-2") { "new" })
        assertFalse(old.isCompleted)
        release.complete(Unit)
        assertEquals("old", old.await())
    }

    /** `read` refuses a method that isn't a shared read, which only shows once its page opens. */
    @Test fun everyReadTheAppAsksForIsOne() {
        val asked = java.io.File("src/main/java").walkTopDown().filter { it.extension == "kt" }
            .flatMap { file -> Regex("""NativeServices\.read\("(\w+)"""").findAll(file.readText()).map { it.groupValues[1] } }.toSet()
        assertTrue(asked.toString(), "sync_household" in asked && "cloud_status" in asked)
        assertEquals(emptyList<String>(), asked.filterNot(NativeServices::joined))
    }

    @Test fun onlyReadsJoinAndBudgetCommitsKeepTheirOrderedPath() {
        for (read in listOf("simplefin_status", "simplefin_accounts", "simplefin_sync", "ynab_tokens", "ynab_plans", "account_overview", "ibkr_status", "ibkr_review_compact",
                "sync_key_info", "sync_recovery_unsaved", "sync_pair_state", "sync_devices", "sync_household", "library_snapshot")) assertTrue(read, NativeServices.joined(read))
        for (command in listOf("simplefin_import", "ibkr_apply", "ibkr_import", "accept_ynab_import", "resolve_ynab", "edit_budget", "library_open", "restore_backup_file",
                "sync_ynab", "simplefin_connect", "ibkr_connect", "ibkr_fetch", "ibkr_file", "ibkr_disconnect", "ibkr_open",
                "sync_setup", "sync_unlock", "sync_reset", "sync_recovery_create", "sync_recovery_saved", "sync_pair_offer", "sync_pair_cancel", "sync_pair_approve", "sync_membership")) {
            assertFalse(command, NativeServices.joined(command))
        }
        for (budgetRead in listOf("simplefin_sync", "ibkr_review_compact", "native_budget_status", "database_status", "list_backups", "backup_retention")) {
            assertTrue(budgetRead, budgetRead in NativeServices.BUDGET_READS)
        }
        for (globalRead in listOf("cloud_status", "account_overview", "library_snapshot", "simplefin_accounts", "ynab_tokens", "ibkr_status")) {
            assertFalse(globalRead, globalRead in NativeServices.BUDGET_READS)
        }
    }

    /** What waits in the edit queue is what waits in the runtime's command queue: its method table (services `method_table`). */
    @Test fun theRuntimesMethodTableSaysWhatAnswersBesideTheQueue() {
        val table = JSONObject("""{"prefixes":["account_","billing_","sync_","library_","editor_","register_"],"methods":["cloud_status","simplefin_sync","ibkr_fetch","scheduleDates"]}""")
        for (method in listOf("sync_now", "sync_ynab", "library_open", "account_overview", "cloud_status", "simplefin_sync", "ibkr_fetch", "scheduleDates")) {
            assertTrue(method, NativeServices.independentIn(table, method))
        }
        for (method in listOf("edit_budget", "simplefin_import", "ibkr_import", "accept_ynab_import", "restore_backup_file", "assistant_apply_commit")) {
            assertFalse(method, NativeServices.independentIn(table, method))
        }
        // Before the table is read, everything waits.
        assertFalse(NativeServices.independentIn(null, "sync_now"))
    }

    @Test fun onlyInterruptedKeyedEditsRetry() {
        var sends = 0
        val reply = NativeServices.serviceReply(true) {
            if (++sends == 1) "{" else """{"ok":false}"""
        }
        assertEquals(false, reply.value)
        assertEquals(2, sends)
        for (valid in listOf("""{"ok":null}""", """{"ok":true}""", """{"ok":false}""")) {
            sends = 0
            NativeServices.serviceReply(true) { sends++; valid }
            assertEquals(1, sends)
        }
        sends = 0
        assertThrows(ServiceError::class.java) {
            NativeServices.serviceReply(true) { sends++; """{"error":{"code":"CONFLICT","message":"stale"}}""" }
        }
        assertEquals(1, sends)
        sends = 0
        assertThrows(org.json.JSONException::class.java) { NativeServices.serviceReply(false) { sends++; "{" } }
        assertEquals(1, sends)
    }

    /** Every reply comes in the runtime's envelope: the method's reply or its refusal, and the open budget after it. */
    @Test fun theEnvelopeSaysTheReplyApartFromWhatItDidToTheOpenBudget() {
        val saved = NativeServices.envelope("""{"ok":{"token":"b:2:2","patch":{}},"budget":{"id":"b","token":"b:2:2","changed":true,"replaced":false}}""")
        assertEquals("b:2:2", (saved.value as JSONObject).getString("token"))
        assertEquals(OpenBudget("b", "b:2:2", changed = true, replaced = false), saved.budget)
        // A reply that is null is still a reply.
        val none = NativeServices.envelope("""{"ok":null,"budget":{"id":null,"token":null,"changed":false,"replaced":true}}""")
        assertNull(none.value)
        assertEquals(OpenBudget(null, null, changed = false, replaced = true), none.budget)
        assertTrue(saved.changed)
        // The store was busy as a call beside the queue ran: what it did isn't known, read as no
        // change. (A queued call waits for the store, so it always says.)
        val busy = NativeServices.envelope("""{"ok":{"state":"ok"},"budget":null}""")
        assertNull(busy.budget)
        assertEquals("ok", (busy.value as JSONObject).getString("state"))
        assertFalse(busy.changed)
        assertFalse(NativeServices.envelope("""{"ok":1,"budget":{"id":"b","token":"t","changed":false,"replaced":false}}""").changed)
        // A refusal's code comes apart from the sentence a person reads.
        val refused = assertThrows(ServiceError::class.java) {
            NativeServices.envelope("""{"error":{"code":"CONFLICT","message":"The budget changed. Reload it before saving your edit."},"budget":{"id":"b","token":"b:2:2","changed":false,"replaced":false}}""")
        }
        assertEquals("CONFLICT" to "The budget changed. Reload it before saving your edit.", refused.code to refused.message)
        val early = assertThrows(ServiceError::class.java) { NativeServices.envelope("""{"error":{"code":null,"message":"Initialize the native services first."}}""") }
        assertNull(early.code)
        assertEquals("Initialize the native services first.", early.message)
    }
}
