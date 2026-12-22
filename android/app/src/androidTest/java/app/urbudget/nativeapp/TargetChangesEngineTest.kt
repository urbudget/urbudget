package app.urbudget.nativeapp

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.ui.row
import app.urbudget.nativeapp.ui.rows
import app.urbudget.nativeapp.ui.text
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.time.YearMonth

/**
 * Request 59 on the real engine, through the view model as the target editor calls it: a change
 * added, read on its month's row, edited, removed and undone; the whole target removed with its
 * changes; a month that isn't later refused; an older app's round trip, which keeps them; and the
 * shared fixture (shared/fixtures/target-changes.json) calculated on the engine and read by the app.
 */
@RunWith(AndroidJUnit4::class)
class TargetChangesEngineTest {
    private lateinit var session: EditSession
    private val now = YearMonth.now()
    private val next = now.plusMonths(1)
    private val later = now.plusMonths(7)

    @Before fun setup() { requireEmulator(); session = EditSession() }
    @After fun clean() { if (::session.isInitialized) session.close() }

    private fun monthly(amount: Long, from: YearMonth) = JSONObject().put("goal_type", "NEED").put("goal_cadence", 1).put("goal_cadence_frequency", 1)
        .put("goal_needs_whole_amount", true).put("goal_target", amount * 10).put("goal_creation_month", "$from-01")

    /** Rent, $1,500.00 a month from this month, and nothing else: a budget of its own on this emulator. */
    private fun opened(): BudgetViewModel {
        val budget = JSONObject().put("schemaVersion", 2).put("name", "Target changes").put("currency", "USD")
            .put("accounts", JSONArray().put(JSONObject().put("id", "checking").put("name", "Checking").put("kind", "cash")
                .put("openingBalance", 1_000_000).put("archived", false).put("note", "")))
            .put("categories", JSONArray().put(JSONObject().put("id", "rent").put("name", "Rent").put("group", "Bills")
                .put("target", 150000).put("goal", monthly(150000, now))))
            .put("transactions", JSONArray()).put("assignments", JSONArray())
            .put("categoryOrder", JSONArray().put("rent")).put("groupOrder", JSONArray().put("Bills"))
        session.make(budget)
        return session.model()
    }

    /** A change from [from] for [amount] with a monthly goal, as `setTargetChange` also takes one (the editor sends its form). */
    private fun BudgetViewModel.saveChange(from: YearMonth, amount: Long) = runCommand("workflow", JSONObject().put("action", JSONObject()
        .put("type", "setTargetChange").put("categoryId", "rent").put("from", from.toString()).put("target", amount).put("goal", monthly(amount, from))))

    private fun rent(vm: BudgetViewModel) = vm.state.value.budget!!.row("categories", "rent")!!
    /** Rent's changes as the editor reads them: the list on its row of the month shown (`targetVersions`). */
    private fun versions(vm: BudgetViewModel) = TargetChanges.of(vm.state.value.summary!!.rows("categories").first { it.text("id") == "rent" })
    private fun changes(vm: BudgetViewModel) = versions(vm).map { it.from to it.target }

    /** Rent's row in [month], with the budget shown on it. */
    private fun row(vm: BudgetViewModel, month: YearMonth): JSONObject {
        vm.selectMonth(month.toString())
        vm.settle()
        return vm.state.value.summary!!.rows("categories").first { it.text("id") == "rent" }
    }

    private fun done(vm: BudgetViewModel, what: String, step: () -> Unit) {
        step()
        vm.settle()
        assertNull("$what: ${vm.state.value.error}", vm.state.value.error)
    }

    @Test fun aChangeIsAddedReadOnItsMonthsRowEditedRemovedAndUndone() {
        val vm = opened()
        done(vm, "add") { vm.saveChange(next, 165000) }
        assertEquals(listOf(next.toString() to 165000L), changes(vm))
        assertEquals("$next-01", versions(vm).single().goal!!.getString("goal_creation_month"))
        // This month keeps the base; next month's row names the change, and the app reads its figures from it.
        assertNull(TargetChanges.inRow(row(vm, now)))
        assertEquals(150000L, TargetChanges.inMonth(rent(vm), row(vm, now)).optLong("target"))
        val nextRow = row(vm, next)
        assertEquals(next.toString(), TargetChanges.inRow(nextRow)!!.from)
        assertEquals(165000L, TargetChanges.inMonth(rent(vm), nextRow).optLong("target"))
        assertEquals(165000L, CategoryStatuses.of(nextRow).needed)

        done(vm, "a second, later") { vm.saveChange(later, 170000) }
        // Edited: the change at its month is replaced, the other kept.
        done(vm, "edit") { vm.saveChange(next, 160000) }
        assertEquals(listOf(next.toString() to 160000L, later.toString() to 170000L), changes(vm))
        assertEquals(160000L, TargetChanges.inRow(row(vm, later.minusMonths(1)))!!.target)
        assertEquals(170000L, TargetChanges.inRow(row(vm, later))!!.target)

        done(vm, "remove one") { vm.removeTargetChange("rent", later.toString()) }
        assertEquals(listOf(next.toString() to 160000L), changes(vm))
        done(vm, "undo") { vm.undo() }
        assertEquals(listOf(next.toString() to 160000L, later.toString() to 170000L), changes(vm))

        // The last one removed takes the key with it.
        done(vm, "remove both") { vm.removeTargetChange("rent", later.toString()) }
        done(vm, "remove both") { vm.removeTargetChange("rent", next.toString()) }
        assertFalse(rent(vm).has("targetChanges"))
    }

    @Test fun removingTheWholeTargetRemovesItsChangesAndUndoBringsThemBack() {
        val vm = opened()
        done(vm, "add") { vm.saveChange(next, 165000) }
        done(vm, "remove the target") { vm.saveTarget("rent", null) }
        assertEquals(0L, rent(vm).optLong("target"))
        assertFalse(rent(vm).has("goal"))
        assertFalse(rent(vm).has("targetChanges"))
        assertNull(TargetChanges.inRow(row(vm, next)))
        done(vm, "undo") { vm.undo() }
        assertEquals(listOf(next.toString() to 165000L), changes(vm))
    }

    @Test fun aNewChangeFromThisMonthIsRefusedAndNothingChanges() {
        val vm = opened()
        vm.saveChange(now, 165000)
        vm.settle()
        assertNotNull("The engine refuses a change from this month", vm.state.value.error)
        vm.dismissError()
        assertEquals(emptyList<Pair<String, Long>>(), changes(vm))
    }

    @Test fun anOlderAppsRoundTripKeepsTheChanges() {
        val vm = opened()
        done(vm, "add") { vm.saveChange(next, 165000) }
        // An older app, synced in, edits the base as a record, knowing nothing of the key: the changes stay.
        fun olderApp(rent: (JSONObject) -> Unit) {
            saveFromElsewhere { b -> b.records("categories").first { it.optString("id") == "rent" }.let(rent) }
            vm.refresh()
        }
        done(vm, "edit the base") { olderApp { it.put("target", 155000).put("goal", monthly(155000, now)) } }
        assertEquals(155000L, rent(vm).optLong("target"))
        assertEquals(listOf(next.toString() to 165000L), changes(vm))
        // An older app removes the target as a whole record without goal or amount: the changes are left, and ignored.
        done(vm, "remove as an older app") { olderApp { it.put("target", 0).remove("goal") } }
        assertTrue(rent(vm).has("targetChanges"))
        assertEquals(emptyList<Pair<String, Long>>(), changes(vm))
        assertNull(TargetChanges.inRow(row(vm, next)))
    }

    private val fixture by lazy {
        JSONObject(InstrumentationRegistry.getInstrumentation().context.assets.open("target-changes.json").bufferedReader().use { it.readText() })
    }

    private fun case(name: String): JSONObject {
        val cases = fixture.getJSONArray("cases")
        return (0 until cases.length()).map(cases::getJSONObject).single { it.getString("name") == name }
    }

    @Test fun theSharedFixturesRowsAreTheEnginesAndTheAppReadsThem() {
        val cases = fixture.getJSONArray("cases")
        assertEquals(9, cases.length())
        for (i in 0 until cases.length()) {
            val case = cases.getJSONObject(i)
            val name = case.getString("name")
            // As of 18 December 2026, as the engine's own replay has it.
            val budget = JSONObject(case.getJSONObject("budget").toString())
                .put("calculationAsOfMonth", fixture.getString("asOfMonth")).put("calculationAsOfDate", fixture.getString("today"))
            val id = case.getString("categoryId")
            val category = budget.getJSONArray("categories").let { list -> (0 until list.length()).map(list::getJSONObject).single { it.getString("id") == id } }
            val expected = case.getJSONObject("expected")
            for (month in expected.keys()) {
                val e = expected.getJSONObject(month)
                val at = "$name $month"
                val response = JSONObject(NativeBridge.invoke(JSONObject().put("version", 1).put("method", "calculate").put("budget", budget)
                    .put("params", JSONObject().put("month", month).put("asOfMonth", fixture.getString("asOfMonth"))).toString()))
                assertTrue("$at: ${response.optString("error")}", response.getBoolean("ok"))
                val row = response.getJSONObject("value").rows("categories").single { it.text("id") == id }
                val from = if (e.isNull("from")) null else e.getString("from")
                assertEquals("$at: the row's change", from, TargetChanges.inRow(row)?.from)
                assertEquals("$at: the editor's list", from, TargetChanges.of(row).lastOrNull { it.from <= month }?.from)
                assertEquals("$at: target", e.getLong("target"), TargetChanges.inMonth(category, row).optLong("target"))
                assertEquals("$at: needed", e.getLong("needed"), row.getLong("needed"))
                assertEquals("$at: funded", e.getLong("funded"), row.getLong("targetFundingFunded"))
                assertEquals("$at: indicator", e.getString("indicator"), row.getString("availableIndicator"))
                val status = CategoryStatuses.of(row)
                assertEquals("$at: snoozed", e.getString("indicator") == "snoozed", status.snoozed)
                assertEquals("$at: the app's needed", e.getLong("needed"), status.needed)
            }
        }
    }
}
