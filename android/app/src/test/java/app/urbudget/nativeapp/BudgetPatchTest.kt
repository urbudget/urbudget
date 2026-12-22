package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class BudgetPatchTest {
    @Test fun receiveAcrossSkippedRevisionsPreservesReinsertionOrder() {
        val base = JSONObject("""{"transactions":[{"id":"a"},{"id":"b"},{"id":"c"}]}""")
        val reply = JSONObject("""{"token":"a:6:1","editResult":{"version":1,"kind":"patch","baseToken":"a:1:1"},
            "patch":{"transactions":{"upsert":[{"id":"d"},{"id":"a"}],"delete":["a","c"]}}}""")
        val edit = requireNotNull(BudgetEdit.receive(reply, "a:1:1", "a:6:1"))
        fun ids(value: JSONObject) = value.getJSONArray("transactions").let { rows ->
            (0 until rows.length()).map { rows.getJSONObject(it).getString("id") }
        }
        assertEquals(listOf("b", "d", "a"), ids(edit.applyTo(base)))
        assertEquals(listOf("a", "b", "c"), ids(base))
    }

    @Test fun receivedRowsRequireMatchingIdentityAndRevisions() {
        val library = JSONObject("""{"activeId":"a"}""")
        val report = JSONObject("""{"changedBudgets":[{"id":"a","revision":"a:2:1"}]}""")
        assertEquals("a:2:1", syncRefreshRevision(report, library, "a:1:1"))
        assertNull(syncRefreshRevision(report, library, "b:1:1"))
        assertNull(syncRefreshRevision(report.put("accessChanges", JSONArray().put(JSONObject().put("id","a"))), library, "a:1:1"))
        val reply = JSONObject("""{"token":"a:2:1","editResult":{"version":1,"kind":"patch","baseToken":"a:1:1"},
            "patch":{"transactions":{"upsert":[{"id":"tx"}],"delete":[]}}}""")
        val base = JSONObject("""{"transactions":[]}""")
        val edit = requireNotNull(BudgetEdit.receive(reply, "a:1:1", "a:2:1"))
        assertEquals("tx", edit.applyTo(base).getJSONArray("transactions").getJSONObject(0).getString("id"))
        assertEquals(0, base.getJSONArray("transactions").length())
        assertNull(BudgetEdit.receive(reply, "a:0:1", "a:2:1"))
        assertNull(BudgetEdit.receive(reply, "a:1:1", "a:3:1"))
        reply.getJSONObject("patch").getJSONObject("transactions").remove("delete")
        assertNull(BudgetEdit.receive(reply, "a:1:1", "a:2:1"))
    }

    @Test fun sharedEditResults() {
        val rows = JSONArray(javaClass.classLoader!!.getResourceAsStream("edit-results.json")!!.bufferedReader().use { it.readText() })
        assertTrue(rows.length() > 10)
        for (i in 0 until rows.length()) {
            val row = rows.getJSONObject(i)
            val edit = BudgetEdit.decode(row.getJSONObject("reply"), "a")
            assertEquals(row.getString("name"), row.getBoolean("valid"), edit != null)
            if (edit != null) {
                val base = JSONObject().put("name", "before").put("currency", "USD")
                val next = edit.applyTo(base)
                assertEquals(row.getString("name"), row.getString("expectedName"), next.getString("name"))
                assertEquals(edit.budget == null, next.has("currency"))
            }
        }
    }

    private val cases = JSONArray(javaClass.classLoader!!.getResourceAsStream("patch-cases.json")!!.bufferedReader().use { it.readText() })
    private val base: JSONObject get() = cases.getJSONObject(0).getJSONObject("before")

    @Test fun theCasesEveryClientShares() {
        assertTrue(cases.length() > 10)
        for (i in 0 until cases.length()) {
            val case = cases.getJSONObject(i)
            val before = case.getJSONObject("before")
            val text = before.toString()
            val after = applyBudgetPatch(before, case.getJSONObject("patch"))
            assertTrue(case.getString("name"), sameJson(case.getJSONObject("after"), after))
            assertEquals(case.getString("name"), text, before.toString())
        }
    }

    @Test fun theSchemaIsAFloor() {
        val adopted = JSONObject(base.toString()).put("schemaVersion", 3)
        assertEquals(3, applyBudgetPatch(adopted, JSONObject().put("schemaVersion", 2)).getInt("schemaVersion"))
        assertEquals(4, applyBudgetPatch(adopted, JSONObject().put("schemaVersion", 4)).getInt("schemaVersion"))
    }

    @Test fun anEmptyPatchReturnsTheBudget() {
        val budget = base
        assertSame(budget, applyBudgetPatch(budget, JSONObject()))
    }

    @Test fun untouchedRecordsStayTheSameObjects() {
        val budget = base
        val row = budget.records("transactions")[1]
        val patch = JSONObject().put("transactions", JSONObject().put("delete", JSONArray())
            .put("upsert", JSONArray().put(JSONObject(row.toString()).put("memo", "Edited"))))
        val after = applyBudgetPatch(budget, patch)
        assertNotSame(budget, after)
        assertSame(budget.records("transactions")[0], after.records("transactions")[0])
        assertSame(budget.records("transactions")[2], after.records("transactions")[2])
        assertNotSame(row, after.records("transactions")[1])
        // A collection the patch doesn't mention is the same array.
        assertSame(budget.getJSONArray("accounts"), after.getJSONArray("accounts"))
        assertSame(budget.getJSONArray("assignments"), after.getJSONArray("assignments"))
        assertSame(budget.get("futureBudgetField"), after.get("futureBudgetField"))
    }

    @Test fun thePreviousRootsTextDoesNotChange() {
        for (i in 0 until cases.length()) {
            val case = cases.getJSONObject(i)
            val previous = JSONObject(case.getJSONObject("before").toString())
            val text = previous.toString()
            val arrays = listOf("accounts", "categories", "transactions", "assignments").map { previous.getJSONArray(it) }
            val after = applyBudgetPatch(previous, case.getJSONObject("patch"))
            assertEquals(case.getString("name"), text, previous.toString())
            assertEquals(listOf("accounts", "categories", "transactions", "assignments").map { previous.getJSONArray(it) }, arrays)
            // Changing the new copy reaches nothing the old one holds.
            if (after !== previous) after.put("name", "Changed afterwards")
            assertEquals(case.getString("name"), text, previous.toString())
        }
    }

    @Test fun anAmountPastWhatADoubleHoldsComesThroughExactly() {
        val patch = JSONObject("""{"transactions":{"upsert":[{"id":"t1","amount":9007199254740993}],"delete":[]}}""")
        val after = applyBudgetPatch(base, patch)
        assertEquals(9_007_199_254_740_993L, after.records("transactions")[0].getLong("amount"))
    }

    @Test fun sameBudgetIgnoresTheOrderOfAssignmentsAndNothingElse() {
        val budget = base
        val rows = budget.records("assignments")
        val reversed = JSONObject(budget.toString()).put("assignments", JSONArray(rows.reversed().map { JSONObject(it.toString()) }))
        assertTrue(sameBudget(budget, reversed))
        val moved = JSONObject(budget.toString()).put("transactions", JSONArray(budget.records("transactions").reversed().map { JSONObject(it.toString()) }))
        assertFalse(sameBudget(budget, moved))
        val accounts = JSONObject(budget.toString()).put("accounts", JSONArray(budget.records("accounts").reversed().map { JSONObject(it.toString()) }))
        assertFalse(sameBudget(budget, accounts))
        val amount = JSONObject(reversed.toString())
        amount.getJSONArray("assignments").getJSONObject(0).put("amount", 1)
        assertFalse(sameBudget(budget, amount))
        assertFalse(sameBudget(budget, JSONObject(budget.toString()).put("name", "Other")))
        assertFalse(sameBudget(budget, JSONObject(budget.toString()).put("newField", true)))
    }
}
