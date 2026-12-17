package app.urbudget.nativeapp

import kotlinx.coroutines.test.runTest
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test

/**
 * Brief 01 (Requests 35, 36, 50; checks X18, X23): an edit, Undo or Redo the store refuses until
 * the person approves it comes back as its review with nothing saved or moved, is made with that
 * review's key once approved, is reviewed again when the review went stale, and is let go on Later.
 */
class EditReviewTest {
    /** The store's side, with one protected entry: changing it, or undoing a change to it, needs approval. */
    private class ReviewingStorage(var stored: JSONObject) : BudgetStorage {
        override val identity = "budget-1"
        override val managesHistory = true
        override val editsInStore = true
        override var canUndo = false
        override var canRedo = false
        override val revision get() = "token-$token"
        var token = 1
        private var seen: Int? = null
        /** The key the store's review gives now: changed to make an approval stale. */
        var key = "key-1"
        private var undoPatch: JSONObject? = null
        /** The last edit's own patch, which Redo makes again after its Undo. */
        private var redoPatch: JSONObject? = null
        private var lastPatch: JSONObject? = null
        val sent = mutableListOf<String?>()
        val reviews = mutableListOf<String>()

        private fun protectedChange(steps: JSONArray) = (0 until steps.length()).any { steps.getJSONObject(it).optJSONObject("patch") != null }
        private fun review() = JSONObject().put("approvals", JSONArray().put("reconciled")).put("previewKey", key)
            .put("reconciled", JSONObject().put("accounts", JSONArray().put(JSONObject().put("accountId", "cash").put("name", "Cash")
                .put("balanceBefore", -9000).put("balanceAfter", -11200).put("clearedBefore", -9000).put("clearedAfter", -11200))))
        private fun approved(approval: String?) {
            sent += approval
            if (approval == null) throw IllegalStateException("CONFIRM_RECONCILED: Review the change to reconciled entries first.")
            if (approval != key) throw IllegalStateException("STALE_PREVIEW: The change was reviewed on an older version.")
        }

        override fun read() = stored.toString()
        override fun write(json: String) = error("Not written whole")
        override fun open(): StoredBudget {
            if (seen == token) return StoredBudget.Unchanged
            seen = token
            return StoredBudget.Parsed(JSONObject(stored.toString()))
        }
        override fun edit(steps: JSONArray, month: String, asOfMonth: String) = edit(steps, month, asOfMonth, null)
        override fun edit(steps: JSONArray, month: String, asOfMonth: String, approval: String?): BudgetEdit {
            if (seen != token) throw IllegalStateException("CONFLICT: The budget changed.")
            if (protectedChange(steps)) approved(approval) else sent += approval
            val patch = steps.getJSONObject(0).optJSONObject("patch") ?: JSONObject().put("name", steps.getJSONObject(0).getJSONObject("params").getString("name"))
            undoPatch = JSONObject().put("transactions", JSONObject().put("delete", JSONArray()).put("upsert", JSONArray().put(stored.records("transactions")[0])))
            stored = applyBudgetPatch(stored, patch); token++; seen = token; canUndo = true; canRedo = false; lastPatch = patch
            return BudgetEdit(patch, null)
        }
        override fun historyEdit(redo: Boolean, month: String, asOfMonth: String, approval: String?): BudgetEdit {
            approved(approval)
            val patch = if (redo) redoPatch!! else undoPatch!!.also { redoPatch = lastPatch }
            stored = applyBudgetPatch(stored, patch); token++; seen = token; canUndo = redo; canRedo = !redo
            return BudgetEdit(patch, null)
        }
        override fun reviewEdit(steps: JSONArray, asOfMonth: String): JSONObject { reviews += "edit"; return review() }
        override fun reviewHistory(redo: Boolean): JSONObject { reviews += if (redo) "redo" else "undo"; return review() }
        override fun query(method: String, params: JSONObject, revision: String?): Any? = JSONObject()
    }

    private val engine = BudgetEngine { JSONObject().put("ok", true).put("value", JSONObject()).toString() }

    @Before fun english() = EnglishWords.install()

    private fun entry(amount: Long) = JSONObject().put("id", "rec-1").put("accountId", "cash").put("amount", amount).put("status", "reconciled")
    private fun budget() = JSONObject("""{"schemaVersion":3,"name":"Home","currency":"SAR","accounts":[{"id":"cash","name":"Cash","confirmReconciledChanges":true}],"categories":[],"assignments":[],"transactions":[]}""")
        .put("transactions", JSONArray().put(entry(-9000)))
    private fun BudgetSnapshot.amount() = budget!!.records("transactions")[0].getLong("amount")

    @Test fun aProtectedEditIsReviewedFirstAndMadeOnlyWithItsKey() = runTest {
        val storage = ReviewingStorage(budget())
        val repository = BudgetRepository(storage, engine, "2026-12")
        repository.load()
        val needed = reviewOf { repository.upsertEntry(-11200) }
        assertEquals(listOf("edit"), storage.reviews)
        assertEquals("key-1", needed.getString("previewKey"))
        assertEquals(-9000, storage.stored.records("transactions")[0].getLong("amount"))
        assertEquals("token-1", storage.revision)

        // Another review's key: reviewed and asked again, still nothing saved.
        storage.key = "key-2"
        val again = reviewOf { repository.approve("key-1") }
        assertEquals("key-2", again.getString("previewKey"))
        assertEquals(-9000, storage.stored.records("transactions")[0].getLong("amount"))
        // With its own key it's made once.
        val saved = repository.approve("key-2")
        assertEquals(-11200, saved.amount())
        assertEquals(listOf(null, "key-1", "key-2"), storage.sent)
        // Nothing held any more: approving again saves nothing.
        assertEquals(-11200, repository.approve("key-2").amount())
        assertEquals(3, storage.sent.size)
    }

    private suspend fun BudgetRepository.upsertEntry(amount: Long) = edit { it.upsertRecord("transactions", entry(amount)) }
    /** The review a refused change comes back as. */
    private suspend fun reviewOf(work: suspend () -> Unit): JSONObject =
        try { work(); throw AssertionError("Needs approval") } catch (needed: BudgetRepository.ReviewNeeded) { needed.review }

    @Test fun undoIsReviewedAndLaterKeepsBothStacks() = runTest {
        val storage = ReviewingStorage(budget())
        val repository = BudgetRepository(storage, engine, "2026-12")
        repository.load()
        // An ordinary change first (a rename), immediate, then the protected entry's change approved.
        repository.command("rename", JSONObject().put("name", "Renamed"))
        repository.approve(reviewOf { repository.upsertEntry(-11200) }.getString("previewKey"))
        val before = storage.revision

        // Undo needs approval: its review comes from history_peek; Later moves nothing.
        reviewOf { repository.undo() }
        assertEquals(listOf("edit", "undo"), storage.reviews)
        val kept = repository.release()
        assertEquals(before, storage.revision)
        assertEquals(-11200, kept.amount())
        assertTrue(kept.undoAvailable)
        assertFalse(kept.redoAvailable)

        // Approved, it moves once, with the key.
        val undone = repository.approve(reviewOf { repository.undo() }.getString("previewKey"))
        assertEquals(-9000, undone.amount())
        assertTrue(undone.redoAvailable)

        // Redo after that protected Undo is its own review (X18): Later moves nothing and keeps Redo.
        val afterUndo = storage.revision
        reviewOf { repository.redo() }
        assertEquals(listOf("edit", "undo", "undo", "redo"), storage.reviews)
        val waiting = repository.release()
        assertEquals(afterUndo, storage.revision)
        assertEquals(-9000, waiting.amount())
        assertTrue(waiting.redoAvailable)
        // Approved, it moves once with its own key, and Undo is back.
        val redone = repository.approve(reviewOf { repository.redo() }.getString("previewKey"))
        assertEquals(-11200, redone.amount())
        assertTrue(redone.undoAvailable)
        assertFalse(redone.redoAvailable)
        // The rename needed no key; each protected step was refused without one, then made with it.
        assertEquals(listOf(null, null, "key-1", null, null, "key-1", null, null, "key-1"), storage.sent)
    }

    /** Brief 01 wave 3: Later says "Not saved" with Try again; the change waits for it, as on the desktop (Redo) and the iPhone (its sheet). */
    @Test fun laterKeepsTheChangeForItsMessagesTryAgainOnce() = runTest {
        val storage = ReviewingStorage(budget())
        val repository = BudgetRepository(storage, engine, "2026-12")
        repository.load()
        val changes = DeclinedChanges()
        val change: suspend () -> Unit = { repository.upsertEntry(-11200) }
        // Later: nothing saved, the change kept under the message's number.
        reviewOf(change)
        repository.release()
        val first = changes.decline(change)
        assertEquals(-9000, storage.stored.records("transactions")[0].getLong("amount"))
        assertEquals("Not saved. Your change is still here to try again.", ReviewDeclined(ReviewAnswer.LATER).message)
        // A newer declined change takes its place: the older message's Try again sends nothing.
        val newer = changes.decline(change)
        assertNull(changes.take(first))
        // Try again sends it once: reviewed again, and saved with that review's key.
        val again = changes.take(newer) ?: throw AssertionError("Kept for Try again")
        assertNull(changes.take(newer))
        assertEquals(-11200, repository.approve(reviewOf(again).getString("previewKey")).amount())
        // Another budget forgets it.
        val other = changes.decline(change)
        changes.forget()
        assertNull(changes.take(other))
    }

    /** Review 5: Try again sends nothing once something else was saved since the decline, so a declined Undo can't take back a newer change. */
    @Test fun tryAgainSendsNothingOnceSomethingElseWasSaved() {
        val changes = DeclinedChanges()
        val change: suspend () -> Unit = {}
        val declined = changes.decline(change, "budget-a" to "token-1")
        // A newer edit was saved: the budget's token moved on.
        assertNull(changes.take(declined, "budget-a" to "token-2"))
        // Still the newest message, but its change isn't kept for another content.
        val again = changes.decline(change, "budget-a" to "token-2")
        assertNull(changes.take(again, "budget-b" to "token-2"))
        // Nothing saved since, on the same budget: sent once.
        val kept = changes.decline(change, "budget-a" to "token-3")
        assertNotNull(changes.take(kept, "budget-a" to "token-3"))
        assertNull(changes.take(kept, "budget-a" to "token-3"))
    }

    @Test fun theOldSyncAndAnAccountChangesImpactReadAsSaid() {
        val status = JSONObject().put("email", "someone@example.test").put("sync", JSONObject().put("protocol", 1)
            .put("last", JSONObject().put("budgets", JSONArray().put(JSONObject().put("id", "home").put("state", "synced"))
                .put(JSONObject().put("id", "local").put("state", "local_only")))))
        assertTrue(EditReview.oldSync(status, "home"))
        assertFalse(EditReview.oldSync(status, "local"))
        assertFalse(EditReview.oldSync(status, "other"))
        status.getJSONObject("sync").put("protocol", 2)
        assertFalse(EditReview.oldSync(status, "home"))
        assertFalse(EditReview.oldSync(JSONObject().put("sync", JSONObject().put("protocol", 1)), "home"))

        val budget = JSONObject().put("schedules", JSONArray().put(JSONObject().put("id", "s1").put("transaction", JSONObject().put("payee", "Rent"))))
        val impact = JSONObject().put("paymentCategoryAdded", false).put("loanCapableBefore", true).put("loanCapableAfter", false)
            .put("loanTerms", true).put("schedules", JSONArray().put("s1")).put("pausedPlans", JSONArray().put("p1").put("p2"))
        assertEquals(listOf(
            "Scheduled transactions that use this account stay as they are: Rent.",
            "Its loan details are kept.",
            "Loan details won't be offered for this account type.",
            "Paused plans: 2",
        ), EditReview.impactLines(impact, budget))
        assertTrue(EditReview.impactLines(JSONObject().put("loanCapableBefore", false).put("loanCapableAfter", false)
            .put("loanTerms", false).put("schedules", JSONArray()), budget).isEmpty())
        assertTrue(IllegalStateException("CONFIRM_UPGRADE: Upgrade first.").needsReview())
        assertFalse(IllegalStateException("CONFLICT: The budget changed.").needsReview())
        assertEquals("Subcategories", EditReview.reason("subcategories"))
    }

    /**
     * Brief 04 (Request 45, F05 in imports): a bank connection's or brokerage's import that needs
     * approval answers with its review and saves nothing; approved, it's sent again with that
     * review's key (asked again when the key went stale); declined, it's not sent again.
     */
    /** Review 6 (A6-F13, A6-F14): the loan plans an account is part of read as a sentence, and payees as the language lists them. */
    @Test fun anAccountsLoanPlansAndSchedulesReadAsSentences() {
        val budget = JSONObject().put("schedules", JSONArray()
            .put(JSONObject().put("id", "s1").put("transaction", JSONObject().put("payee", "Rent")))
            .put(JSONObject().put("id", "s2").put("transaction", JSONObject().put("payee", "Gym"))))
        val plans = JSONArray().put(JSONObject().put("loanAccountId", "l1").put("role", "source"))
            .put(JSONObject().put("loanAccountId", "l2").put("role", "source")).put(JSONObject().put("loanAccountId", "l3").put("role", "source"))
        assertEquals(listOf("Scheduled transactions that use this account stay as they are: Rent, Gym.", "3 payoff plans use this account."),
            EditReview.impactLines(JSONObject().put("schedules", JSONArray().put("s1").put("s2")).put("loans", plans), budget))
        assertEquals(listOf("1 payoff plan uses this account."),
            EditReview.impactLines(JSONObject().put("loans", JSONArray().put(JSONObject().put("loanAccountId", "l1").put("role", "loan"))), budget))
        assertTrue(EditReview.impactLines(JSONObject().put("loans", JSONArray()), budget).isEmpty())
    }

    /** Before Android 13 (and here) a list is joined with the language's own separator: Arabic's "، ", never a Latin comma. */
    @Test fun aListUsesTheLanguagesSeparator() {
        assertEquals("", Words.list(emptyList()))
        assertEquals("Rent", Words.list(listOf("Rent")))
        assertEquals("Rent, Gym, Salary", Words.list(listOf("Rent", "Gym", "Salary")))
        val arabic = StringFile.of("values-ar")
        Words.source = object : WordSource {
            override fun text(id: Int, args: Array<out Any>) =
                if (id == R.string.list_separator) arabic.strings.getValue("list_separator") else EnglishWords.text(id, args)
            override fun plural(id: Int, count: Int, args: Array<out Any>) = EnglishWords.plural(id, count, args)
        }
        try {
            assertEquals("الإيجار، النادي", Words.list(listOf("الإيجار", "النادي")))
        } finally {
            EnglishWords.install()
        }
    }

    @Test fun anImportNeedingApprovalIsSentAgainOnlyWithItsReviewsKey() = runTest {
        val review = { key: String -> JSONObject().put("review", JSONObject().put("approvals", JSONArray().put("reconciled")).put("previewKey", key)) }
        val saved = JSONObject().put("token", "token-2")
        assertEquals(setOf("simplefin_import", "ibkr_apply", "ibkr_import"), EditReview.reviewedImports)
        // Saved at once: nothing asked.
        var asked = 0
        assertSame(saved, EditReview.untilApproved(saved, JSONObject(), { asked++; ReviewAnswer.APPROVE }) { fail("sent again"); null })
        assertEquals(0, asked)
        // Approved, stale once, approved again: sent with each review's key in turn.
        val sent = mutableListOf<String>()
        val replies = ArrayDeque(listOf<Any?>(review("key-2"), saved))
        val request = JSONObject().put("account", "car")
        val reply = EditReview.untilApproved(review("key-1"), request, { asked++; ReviewAnswer.APPROVE }) {
            sent += it.getJSONObject("approval").getString("previewKey"); replies.removeFirst()
        }
        assertSame(saved, reply)
        assertEquals(listOf("key-1", "key-2"), sent)
        assertEquals(2, asked)
        assertEquals("car", request.getString("account"))
        // Later: not sent again, and nothing saved.
        val declined = runCatching { EditReview.untilApproved(review("key-3"), JSONObject(), { ReviewAnswer.LATER }) { fail("sent"); null } }
        assertEquals(ReviewAnswer.LATER, (declined.exceptionOrNull() as ReviewDeclined).answer)
    }
}
