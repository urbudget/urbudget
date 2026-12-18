package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.Unassigned
import app.urbudget.nativeapp.ui.buildBudgetModel
import app.urbudget.nativeapp.ui.singleLine
import kotlinx.coroutines.test.runTest
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test

/**
 * Brief 03 wave 3 (Requests 35 and 51): the pieces joined on Android. The save-time hint for a
 * category cleared on purpose (03b's `keepCategory`), the first subcategory saved with no review
 * (the newer format asks nothing), 03b's previews gone stale answered by their sheets and never by a
 * review, A2 and A3 through
 * the budget's UI model, A10's clear, change parent and hide, A21's register scope and a
 * definition-only rename, and a category's Spending by subcategory beside its Activity.
 */
class SubcategoryJoinTest {
    @Before fun english() = EnglishWords.install()

    private fun resource(name: String) = javaClass.classLoader!!.getResourceAsStream(name)!!.bufferedReader().use { it.readText() }
    private val fixture = JSONObject(resource("subcategories.json"))
    private val expected = JSONObject(resource("subcategories-expected.json"))
    private fun budget() = JSONObject(fixture.getJSONObject("budget").toString())

    /**
     * The store's side: every step sent is kept. A step named in [refuse] is refused with that message
     * until it's sent with the review's key ([key]); the review is read only through [reviewEdit].
     * [made] is what a step changes, as the engine's patch (by default the name, unchanged).
     */
    private class Store(var stored: JSONObject, val refuse: Map<String, String> = emptyMap(), val made: ((JSONObject) -> JSONObject)? = null) : BudgetStorage {
        override val identity = "budget-1"
        override val managesHistory = true
        override val editsInStore = true
        override val canUndo = false
        override val canRedo = false
        override val revision get() = "token-$token"
        var token = 1
        private var seen: Int? = null
        val key = "key-1"
        val steps = mutableListOf<JSONObject>()
        val approvals = mutableListOf<String?>()
        val reviews = mutableListOf<JSONArray>()

        private fun name(step: JSONObject): String {
            val params = step.optJSONObject("params") ?: return "patch"
            return params.optJSONObject("action")?.optString("type")?.ifBlank { null } ?: step.optString("method")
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
            val step = steps.getJSONObject(0)
            this.steps += step
            approvals += approval
            refuse[name(step)]?.let { refusal -> if (approval != key) throw IllegalStateException(refusal) }
            val patch = made?.invoke(step) ?: JSONObject().put("name", stored.optString("name"))
            stored = applyBudgetPatch(stored, patch)
            token++; seen = token
            return BudgetEdit(patch, null)
        }
        override fun historyEdit(redo: Boolean, month: String, asOfMonth: String, approval: String?) = error("No history here")
        override fun reviewEdit(steps: JSONArray, asOfMonth: String): JSONObject {
            reviews += steps
            return JSONObject().put("approvals", JSONArray()).put("previewKey", key)
        }
        override fun reviewHistory(redo: Boolean): JSONObject = error("No history here")
        override fun query(method: String, params: JSONObject, revision: String?): Any? = JSONObject()
    }

    private val engine = BudgetEngine { JSONObject().put("ok", true).put("value", JSONObject()).toString() }
    private fun workflow(action: JSONObject) = JSONObject().put("action", action)

    // ---------- Item 1: brief 03b's keepCategory ----------

    @Test fun aCategoryClearedOnPurposeIsSentWithTheHintOnlyForANewEntry() = runTest {
        // Cleared by hand: the hint. Never chosen, a suggestion, Unassigned or an edit of a saved entry: none.
        assertTrue(PayeeChoices.clearedOnPurpose(PayeeChoices.picked(""), isNew = true))
        assertFalse(PayeeChoices.clearedOnPurpose(PayeeChoices.picked(""), isNew = false))
        assertFalse(PayeeChoices.clearedOnPurpose(PayeeChoices.Choice(), isNew = true))
        assertFalse(PayeeChoices.clearedOnPurpose(PayeeChoices.picked(Unassigned), isNew = true))
        assertFalse(PayeeChoices.clearedOnPurpose(PayeeChoices.picked("food", "sc-coffee"), isNew = true))
        // It reaches the engine's saveTransaction as the form put it.
        val store = Store(budget())
        val repository = BudgetRepository(store, engine, "2026-10")
        repository.load()
        val record = JSONObject().put("id", "new").put("date", "2026-10-05").put("accountId", "cash").put("payee", "CORNER CAFE").put("amount", -400)
            .put("splits", JSONArray().put(singleLine(null, "", -400))).put(PayeeChoices.KEEP_CATEGORY, true)
        repository.saveTransaction(transactionToSave(record))
        val sent = store.steps.single()
        assertEquals("saveTransaction", sent.getString("method"))
        assertTrue(sent.getJSONObject("params").getJSONObject("transaction").getBoolean(PayeeChoices.KEEP_CATEGORY))
        assertTrue(sent.getJSONObject("params").getJSONObject("transaction").getJSONArray("splits").getJSONObject(0).isNull("categoryId"))
    }

    // ---------- Item 6: the review and the sheets' own refusals ----------

    /**
     * The engine's answer to a budget's first subcategory since the owner's decision of 19 Dec 2026:
     * no refusal, the budget at schema 3 with the subcategory in it (a review would need no approval).
     */
    private fun firstSubcategory(step: JSONObject): JSONObject {
        val action = step.getJSONObject("params").getJSONObject("action")
        val made = JSONObject().put("id", action.getString("id")).put("categoryId", action.getString("categoryId"))
            .put("name", action.getString("name")).put("archived", false)
        return JSONObject().put("schemaVersion", 3).put("extras", JSONObject().put("set", JSONObject().put("subcategories", JSONArray().put(made))))
    }

    @Test fun theFirstSubcategoryFromTheManagerMovesTheBudgetToTheNewerFormatWithNoReview() = runTest {
        val store = Store(budget().put("subcategories", JSONArray()), made = ::firstSubcategory)
        val repository = BudgetRepository(store, engine, "2026-10")
        assertEquals(2, repository.load().budget!!.getInt("schemaVersion"))
        // What SubcategoriesEditor sends (vm.runCommand("workflow", …), reviewed in BudgetViewModel.change).
        val add = workflow(JSONObject().put("type", "createSubcategory").put("id", "sc-new").put("categoryId", "food").put("name", "Coffee"))
        val saved = repository.command("workflow", add)
        // Saved at once: sent once, with no key, and no review read.
        assertTrue(store.reviews.isEmpty())
        assertEquals(listOf<String?>(null), store.approvals)
        assertEquals(3, saved.budget!!.getInt("schemaVersion"))
        assertEquals(listOf("Coffee"), saved.budget!!.records("subcategories").map { it.getString("name") })
    }

    @Test fun theFirstSubcategoryFromTheBudgetIsSavedTheSameWay() = runTest {
        // Request 35's budget rows: "+ Add subcategory" and a category's Add subcategory send Settings'
        // own action (AddSubcategoryDialog, vm.runCommand("workflow", …)): a budget's first is saved at
        // once, with no review.
        val store = Store(budget().put("subcategories", JSONArray()), made = ::firstSubcategory)
        val repository = BudgetRepository(store, engine, "2026-10")
        repository.load()
        val add = workflow(app.urbudget.nativeapp.ui.createSubcategoryAction("sc-bakery", "food", "Bakery"))
        val saved = repository.command("workflow", add)
        assertTrue(store.reviews.isEmpty())
        assertEquals(listOf<String?>(null), store.approvals)
        assertEquals("sc-bakery", store.steps.single().getJSONObject("params").getJSONObject("action").getString("id"))
        assertEquals(3, saved.budget!!.getInt("schemaVersion"))
    }

    @Test fun aSheetsPreviewGoneStaleIsTheSheetsToAnswerNeverAReview() = runTest {
        val refusals = mapOf(
            "reimburse" to "STALE_PREVIEW: The expense, the deposit or what came back has changed since you checked.",
            "deleteCategory" to "STALE_PREVIEW: The category or its history has changed since you checked.",
            "savePayeeRule" to "STALE_PREVIEW: The transactions these rules would change have changed.",
        )
        val sent = listOf(
            "reimburse" to JSONObject().put("expenseId", "a2-coffee").put("amount", 1000).put("confirmedPreviewKey", "old"),
            "workflow" to workflow(JSONObject().put("type", "deleteCategory").put("id", "dining").put("replacement", "food").put("confirmedPreviewKey", "old")),
            "workflow" to workflow(JSONObject().put("type", "savePayeeRule").put("rule", JSONObject().put("id", "r1").put("match", "CAFE")).put("apply", true).put("confirmedPreviewKey", "old")),
        )
        for ((method, params) in sent) {
            val store = Store(budget(), refusals)
            val repository = BudgetRepository(store, engine, "2026-10")
            repository.load()
            val refused = try { repository.command(method, params); null } catch (e: IllegalStateException) { e }
            assertNotNull("$method $params", refused)
            // The code stays for the sheet (EngineCodes), which reads afresh; nothing was reviewed or held.
            assertEquals(EngineCodes.STALE, EngineCodes.of(refused!!.message))
            assertTrue(store.reviews.isEmpty())
            assertEquals(listOf<String?>(null), store.approvals)
            assertFalse(EngineCodes.readable(refused.message!!).startsWith("STALE_PREVIEW"))
        }
        // Sent with a review's key, the same code is that review gone stale: reviewed again.
        assertTrue(IllegalStateException("STALE_PREVIEW: x").needsReview(keySent = true))
        assertFalse(IllegalStateException("STALE_PREVIEW: x").needsReview())
        assertTrue(IllegalStateException("CONFIRM_RECONCILED: x").needsReview())
    }

    // ---------- Item 7: A2, A3, A10, A14's hiding and A21 ----------

    /** A category's figures as the engine gave them for a case (subcategories-expected.json), as a summary row. */
    private fun summary(case: String): JSONObject {
        val want = expected.getJSONObject("cases").getJSONObject(case)
        val food = want.getJSONObject("food")
        return JSONObject().put("readyToAssign", want.getLong("readyToAssign")).put("categories", JSONArray()
            .put(JSONObject().put("id", "food").put("assigned", 50000).put("activity", food.getLong("activity")).put("available", food.getLong("available"))
                .put("carried", 0).put("creditOverspending", food.getLong("creditOverspending")).put("availableIndicator", food.getString("indicator")))
            .put(JSONObject().put("id", "dining").put("assigned", 0).put("activity", 0).put("available", 0).put("carried", 0))
            .put(JSONObject().put("id", "card-payment").put("assigned", 0).put("activity", 0).put("available", want.getJSONObject("cardPayment").getLong("available")).put("carried", 0)))
    }

    @Test fun a2AndA3ReadOnTheBudgetAsTheParentsFiguresOnly() {
        for ((case, status) in listOf("A2" to "positive", "A3" to "credit")) {
            val b = budget().put("transactions", fixture.getJSONObject("cases").getJSONObject(case).getJSONArray("transactions"))
            val want = expected.getJSONObject("cases").getJSONObject(case)
            val model = buildBudgetModel(b, summary(case), "2026-10")
            val rows = model.groups.flatMap { it.rows }
            val food = rows.single { it.id == "food" }
            assertEquals(case, want.getJSONObject("food").getLong("available"), food.available)
            assertEquals(case, status, food.status)
            assertEquals(case, want.getJSONObject("food").getString("indicator"), food.indicator)
            assertEquals(case, want.getJSONObject("cardPayment").getLong("available"), rows.single { it.id == "card-payment" }.available)
            // Only the parent warns: no child has a row, a pill or a figure of its own.
            assertTrue(case, rows.none { it.name in setOf("Coffee", "Groceries", "Old label") || it.id.startsWith("sc-") })
            assertTrue(case, rows.filter { it.id != "food" }.none { it.status == "credit" || it.status == "negative" })
            // Changing only the child leaves every figure: the same summary, the same row.
            val relabeled = JSONObject(b.toString())
            relabeled.getJSONArray("transactions").getJSONObject(0).getJSONArray("splits").getJSONObject(0).put("subcategoryId", "sc-groceries")
            assertEquals(case, food, buildBudgetModel(relabeled, summary(case), "2026-10").groups.flatMap { it.rows }.single { it.id == "food" })
        }
    }

    @Test fun a10ClearAndAnotherParentLeaveNoChildBehind() {
        val saved = JSONObject().put("id", "s1").put("categoryId", "food").put("subcategoryId", "sc-coffee").put("amount", -4000)
        // Cleared: no category, no child.
        val cleared = singleLine(saved, "", -4000)
        assertTrue(cleared.isNull("categoryId"))
        assertFalse(cleared.has("subcategoryId"))
        // Another parent: none of the old one's, or that parent's own child as chosen; never a crossed pair.
        assertFalse(singleLine(saved, "dining", -4000).has("subcategoryId"))
        assertEquals("sc-lunch", singleLine(saved, "dining", -4000, "sc-lunch").getString("subcategoryId"))
        val index = SubcategoryIndex.of(budget())
        val tx = JSONObject().put("id", "t").put("accountId", "cash").put("transferAccountId", JSONObject.NULL)
        assertNull(index.childToSave(tx, JSONObject().put("categoryId", "dining").put("subcategoryId", "sc-coffee"), saved))
    }

    @Test fun a14HidingTheParentKeepsEveryLinesPairAndPath() {
        val b = budget().put("transactions", fixture.getJSONObject("cases").getJSONObject("A2").getJSONArray("transactions"))
        val before = b.toString()
        // What the category sheet's Hide saves: the record with the flag, nothing else.
        val food = b.getJSONArray("categories").getJSONObject(0)
        val hidden = JSONObject(before)
        hidden.getJSONArray("categories").put(0, JSONObject(food.toString()).put("hidden", true))
        assertEquals(JSONObject(before).getJSONArray("transactions").toString(), hidden.getJSONArray("transactions").toString())
        assertEquals(JSONObject(before).getJSONArray("subcategories").toString(), hidden.getJSONArray("subcategories").toString())
        val index = SubcategoryIndex.of(hidden)
        val t = hidden.getJSONArray("transactions").getJSONObject(0)
        val line = t.getJSONArray("splits").getJSONObject(0)
        assertEquals(subcategoryPath("Food & Drinks", "Coffee"), index.lineName(t, line))
        // An edit of that line keeps its child as it was.
        assertEquals("sc-coffee", index.childToSave(t, line, line))
    }

    @Test fun a21TheRegistersScopeFollowsItsDatesAndARenameLeavesNoStaleChoice() = runTest {
        val b = budget().put("transactions", fixture.getJSONObject("cases").getJSONObject("A3").getJSONArray("transactions"))
        val index = RegisterIndex.build(b)
        val coffee = RegisterIndex.Filter(category = "food", subcategory = "sc-coffee", from = "2026-10-01", through = "2026-10-31")
        assertEquals(listOf("a3-coffee"), index.matching(coffee).map { it.id })
        assertEquals(listOf("a3-groceries"), index.matching(coffee.copy(subcategory = "sc-groceries")).map { it.id })
        // Other dates: worked out again, not the set from before.
        assertTrue(index.matching(coffee.copy(from = "2026-10-01", through = "2026-10-05")).isEmpty())
        // A definition-only rename: the same choice by id, shown by its new name.
        val renamed = JSONObject(b.toString())
        renamed.getJSONArray("subcategories").getJSONObject(1).put("name", "Café")
        assertEquals(listOf("a3-coffee"), RegisterIndex.build(renamed).matching(coffee).map { it.id })
        val t = renamed.getJSONArray("transactions").getJSONObject(1)
        assertEquals(subcategoryPath("Food & Drinks", "Café"), SubcategoryIndex.of(renamed).lineName(t, t.getJSONArray("splits").getJSONObject(0)))
        assertEquals("sc-coffee", SubcategoryChoice.current(renamed, "food", "sc-coffee"))
    }

    // ---------- Item 3: Activity by child ----------

    @Test fun activityBySubcategoryIsTheMonthsSpendingWithWhatItLeavesOut() {
        val request = activitySpendingRequest("food", "2026-10")
        assertEquals("2026-10", request.getString("from"))
        assertEquals("2026-10", request.getString("to"))
        assertEquals(0, request.getJSONArray("accountIds").length())
        assertEquals(0, request.getJSONArray("categoryIds").length())
        assertEquals("food", request.getString("parentCategoryId"))
        assertFalse(request.has("subcategory"))
        val answer = JSONObject("""{"total":51500,"rows":[
            {"subcategoryId":"sc-coffee","name":"Coffee","amount":6500,"transactionCount":1,"lineCount":1},
            {"subcategoryId":"sc-old","name":"Old label","archived":true,"amount":0,"transactionCount":1,"lineCount":2},
            {"subcategoryId":null,"amount":45000,"transactionCount":1,"lineCount":1}]}""")
        // Activity as the budget counts it also has 20.00 moved to an investment account.
        val spending = activitySpending(answer, activity = -53500)
        assertEquals(51500, spending.total)
        assertEquals(-2000, spending.excluded)
        assertEquals(listOf("sc-coffee", "sc-old", SubcategoryChoice.PLAIN), spending.rows.map { it.choice })
        assertEquals(listOf("Coffee", "Old label", "No subcategory"), spending.rows.map { it.name })
        assertEquals(listOf(false, true, false), spending.rows.map { it.archived })
        assertEquals(0, activitySpending(answer, activity = -51500).excluded)
        // Each row opens the register on its lines: the choice is the register's own filter.
        val index = kotlinx.coroutines.runBlocking { RegisterIndex.build(budget().put("transactions", fixture.getJSONObject("cases").getJSONObject("A3").getJSONArray("transactions"))) }
        val plain = kotlinx.coroutines.runBlocking { index.matching(RegisterIndex.Filter(category = "food", subcategory = SubcategoryChoice.PLAIN)) }
        assertTrue(plain.isEmpty())
    }
}
