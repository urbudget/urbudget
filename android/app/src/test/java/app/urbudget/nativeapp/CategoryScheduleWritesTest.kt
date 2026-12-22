package app.urbudget.nativeapp

import android.app.Application
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import java.util.concurrent.Executors

/**
 * A category's, a schedule's and a target's writes go to the engine as its workflow actions
 * (workflows.rs `saveCategory`, schedule_edits.rs, target_changes/form.rs), each person's change as
 * one edit (one Undo), guarded by the record it changes.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class CategoryScheduleWritesTest {
    @Before fun english() = EnglishWords.install()
    @After fun format() = Money.configure(JSONObject().put("currency", "SAR"))

    private val budget = JSONObject().put("schemaVersion", 3).put("name", "Home").put("currency", "SAR")
        .put("categories", JSONArray().put(JSONObject().put("id", "rent").put("name", "Rent").put("group", "Bills"))
            .put(JSONObject().put("id", "food").put("name", "Food").put("group", "Everyday")))
        .put("schedules", JSONArray().put(JSONObject().put("id", "gym").put("frequency", "monthly").put("nextDate", "2026-10-05")))

    /** Keeps each edit's steps; saves nothing. */
    private inner class Recording : BudgetStorage {
        val edits = mutableListOf<JSONArray>()
        private var opened = false
        override val identity = "budget-1"
        override val revision = "token-1"
        override fun read() = budget.toString()
        override fun open(): StoredBudget = if (opened) StoredBudget.Unchanged else { opened = true; StoredBudget.Parsed(JSONObject(budget.toString())) }
        override fun edit(steps: JSONArray, month: String, asOfMonth: String): BudgetEdit { edits += JSONArray(steps.toString()); return BudgetEdit(JSONObject(), null) }
        override fun query(method: String, params: JSONObject, revision: String?): Any? = JSONObject()
    }

    private val engine = BudgetEngine { JSONObject().put("ok", true).put("value", JSONObject()).toString() }

    /** The model, loaded, run on a main thread of its own; [test] taps as a screen would, then reads what was sent. */
    private fun withModel(test: (BudgetViewModel, Recording) -> Unit) {
        val storage = Recording()
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        Dispatchers.setMain(main)
        val store = ViewModelStore()
        var work: Job? = null
        try {
            val vm = ViewModelProvider(store, object : ViewModelProvider.Factory {
                @Suppress("UNCHECKED_CAST")
                override fun <T : ViewModel> create(modelClass: Class<T>): T = BudgetViewModel(Application(), BudgetRepository(storage, engine, "2026-10")) as T
            })[BudgetViewModel::class.java]
            work = vm.viewModelScope.coroutineContext.job
            vm.settle()
            test(vm, storage)
        } finally {
            store.clear()
            work?.let { runBlocking { withTimeout(20_000) { it.join() } } }
            Dispatchers.resetMain(); main.close()
        }
    }

    private fun BudgetViewModel.settle() = runBlocking {
        val done = CompletableDeferred<Unit>()
        afterPending { done.complete(Unit) }
        withTimeout(20_000) { done.await() }
    }

    /** The one edit [run] sent, as its steps. */
    private fun BudgetViewModel.sent(storage: Recording, run: BudgetViewModel.() -> Unit): List<JSONObject> {
        val before = storage.edits.size
        run()
        settle()
        assertNull(state.value.error)
        assertEquals("one change, one Undo", before + 1, storage.edits.size)
        val steps = storage.edits.last()
        return (0 until steps.length()).map(steps::getJSONObject)
    }

    private fun assertSameJson(expected: JSONObject, actual: JSONObject) = assertTrue("Expected $expected, sent $actual", sameJson(expected, actual))

    private fun action(step: JSONObject): JSONObject {
        assertEquals("workflow", step.getString("method"))
        return step.getJSONObject("params").getJSONObject("action")
    }

    @Test fun aCategorySaveSendsOnlyWhatChanged() = withModel { vm, storage ->
        val note = vm.sent(storage) { saveCategory("rent", note = "Due on the 1st") }.single()
        assertSameJson(JSONObject().put("type", "saveCategory").put("id", "rent").put("note", "Due on the 1st"), action(note))
        val details = vm.sent(storage) { saveCategory("rent", "Housing ", "Home", "", false) }.single()
        assertSameJson(JSONObject().put("type", "saveCategory").put("id", "rent").put("name", "Housing ").put("group", "Home").put("note", "").put("hidden", false), action(details))
        // A new one gets its id here, and the engine puts it last in its group.
        val added = action(vm.sent(storage) { saveCategory(name = "Gym", group = "Health") }.single())
        assertEquals(setOf("type", "id", "name", "group"), added.keys().asSequence().toSet())
        assertTrue(added.getString("id").isNotBlank())
        assertEquals("Gym", added.getString("name"))
    }

    @Test fun aGroupHiddenFromItsMenuIsOneChange() = withModel { vm, storage ->
        val steps = vm.sent(storage) { hideCategories(listOf("rent", "food")) }
        assertEquals(listOf("rent", "food"), steps.map { action(it).getString("id") })
        assertTrue(steps.all { action(it).getString("type") == "saveCategory" && action(it).getBoolean("hidden") && !action(it).has("name") })
    }

    @Test fun aSchedulesPauseAndDeleteAreItsActions() = withModel { vm, storage ->
        assertSameJson(JSONObject().put("type", "setSchedulePaused").put("id", "gym").put("paused", true), action(vm.sent(storage) { setSchedulePaused("gym", true) }.single()))
        assertSameJson(JSONObject().put("type", "deleteSchedule").put("id", "gym"), action(vm.sent(storage) { deleteSchedule("gym") }.single()))
    }

    @Test fun aDueScheduleIsSavedThenEnteredInOneChange() = withModel { vm, storage ->
        val schedule = JSONObject().put("id", "gym").put("frequency", "weekly").put("nextDate", "2026-10-01").put("paused", false)
        val enter = JSONObject().put("through", "2026-10-02").put("only", "gym")
        val steps = vm.sent(storage) { saveSchedule(schedule, listOf("applySchedules" to enter)) }
        assertEquals(2, steps.size)
        assertSameJson(JSONObject().put("type", "saveSchedule").put("schedule", schedule), action(steps[0]))
        assertEquals("applySchedules", steps[1].getString("method"))
        assertSameJson(enter, steps[1].getJSONObject("params"))
    }

    /** The target editor sends its form, never a goal: the engine builds that (target_changes/form.rs). */
    /** The bank texts' setup: each account the engine's `accountCreate` (a card's payment category with it), all in one change. */
    @Test fun theTextsSetupSendsEachAccountAsAccountCreateInOneChange() = withModel { vm, storage ->
        val checking = JSONObject().put("id", "n1").put("name", "CHASE Checking").put("accountType", "checking").put("balance", 130_000).put("balanceMode", "signed")
        val card = JSONObject().put("id", "n2").put("name", "CHASE Visa").put("accountType", "creditCard").put("balance", -24_000).put("balanceMode", "signed")
            .put("creditLimit", 500_000)
        val steps = vm.sent(storage) { createAccounts(listOf(checking, card)) }
        assertEquals(listOf("accountCreate", "accountCreate"), steps.map { it.getString("method") })
        assertSameJson(checking, steps[0].getJSONObject("params"))
        assertSameJson(card, steps[1].getJSONObject("params"))
    }

    @Test fun aTargetSaveSendsTheEditorsForm() = withModel { vm, storage ->
        val opened = app.urbudget.nativeapp.ui.TargetFields("set", "1", "1", "0", "0", "2026-10-28", "2026-10")
        val own = app.urbudget.nativeapp.ui.targetForm(opened.copy(monthDay = "15"), opened, 120000, "2026-10", null, false, null)
        val base = action(vm.sent(storage) { saveTargetForm("rent", own, "everyday") }.single())
        assertEquals(setOf("type", "categoryId", "form", "treatment"), base.keys().asSequence().toSet())
        assertEquals("setTarget", base.getString("type"))
        assertSameJson(own, base.getJSONObject("form"))
        assertEquals(15, base.getJSONObject("form").getJSONObject("fields").getInt("monthDay"))
        // A change from a later month: its form names the month.
        val later = app.urbudget.nativeapp.ui.targetForm(opened, opened, 130000, "2026-10", "2027-01", true, null)
        val change = action(vm.sent(storage) { saveTargetForm("rent", later) }.single())
        assertEquals(setOf("type", "categoryId", "form"), change.keys().asSequence().toSet())
        assertEquals("setTargetChange", change.getString("type"))
        assertEquals("2027-01", change.getJSONObject("form").getString("from"))
    }

    @Test fun eachActionIsGuardedByItsOwnRecord() {
        fun guard(action: JSONObject) = BudgetEditGuard.command(budget, null, "workflow", JSONObject().put("action", action))
        fun changed(collection: String, id: String) = JSONObject(budget.toString()).also { b ->
            val rows = b.getJSONArray(collection)
            (0 until rows.length()).map(rows::getJSONObject).first { it.optString("id") == id }.put("note", "Changed elsewhere")
        }
        val guards = listOf(
            "categories" to guard(saveCategoryAction("rent", hidden = true)),
            "schedules" to guard(JSONObject().put("type", "saveSchedule").put("schedule", JSONObject().put("id", "gym"))),
            "schedules" to guard(JSONObject().put("type", "setSchedulePaused").put("id", "gym").put("paused", true)),
            "schedules" to guard(JSONObject().put("type", "deleteSchedule").put("id", "gym")),
            "schedules" to guard(JSONObject().put("type", "changeSchedule").put("id", "gym").put("amount", -500)),
        )
        for ((collection, it) in guards) {
            // Another category changed meanwhile is no reason to refuse.
            it.verify(changed("categories", "food"), null)
            val id = if (collection == "categories") "rent" else "gym"
            try { it.verify(changed(collection, id), null); fail("Expected a conflict on $collection/$id") } catch (_: IllegalArgumentException) {}
        }
    }
}
