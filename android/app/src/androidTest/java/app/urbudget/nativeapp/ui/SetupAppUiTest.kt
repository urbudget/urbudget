package app.urbudget.nativeapp.ui

import android.app.Application
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isEnabled
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.EditSession
import app.urbudget.nativeapp.GuideMemory
import app.urbudget.nativeapp.MainActivity
import app.urbudget.nativeapp.NativePreferences
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.SetupAccount
import app.urbudget.nativeapp.SetupAmount
import app.urbudget.nativeapp.SetupDraft
import app.urbudget.nativeapp.SetupFormat
import app.urbudget.nativeapp.SetupMark
import app.urbudget.nativeapp.SetupRoute
import app.urbudget.nativeapp.requireEmulator
import app.urbudget.nativeapp.settle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.time.YearMonth

/**
 * The setup walkthrough in the real app: an empty budget taken from its setup card to the finished line,
 * tapped and typed as a person does, each step one edit; and a draft made into a funded budget, once.
 */
@RunWith(AndroidJUnit4::class)
class SetupAppUiTest {
    @get:Rule val compose = createEmptyComposeRule()
    private lateinit var session: EditSession
    private lateinit var preferences: NativePreferences
    private var scenario: ActivityScenario<MainActivity>? = null
    private lateinit var vm: BudgetViewModel
    private var keptDraft: String? = null
    private val now = YearMonth.now().toString()

    @Before fun setup() {
        requireEmulator()
        session = EditSession()
        preferences = NativePreferences(session.context)
        preferences.automaticSync = false
        preferences.automaticSchedules = false
        preferences.startPage = "budget"
        keptDraft = preferences.setupDraft
    }

    @After fun clean() {
        try {
            scenario?.close()
        } finally {
            preferences.automaticSync = true
            preferences.automaticSchedules = true
            preferences.setupDraft = keptDraft
            session.close()
        }
    }

    private val budget get() = vm.state.value.budget!!
    private fun mark() = SetupMark.parse(preferences.setupMark(GuideMemory.budgetKey(vm.state.value.budgetIdentity)))
    private fun assigned() = budget.rows("assignments").filter { it.text("month") == now }.sumOf { it.optLong("amount") }

    private fun attach() {
        scenario!!.onActivity { vm = ViewModelProvider(it)[BudgetViewModel::class.java] }
        compose.waitUntil(30_000) { vm.state.value.budget != null }
        vm.settle()
        compose.waitForIdle()
    }

    private fun waitFor(matcher: SemanticsMatcher) = compose.waitUntil(20_000) { compose.onAllNodes(matcher).fetchSemanticsNodes().isNotEmpty() }

    private fun press(matcher: SemanticsMatcher) {
        val button = matcher and hasClickAction() and isEnabled()
        waitFor(button)
        val node = compose.onAllNodes(button).onLast()
        runCatching { node.performScrollTo() }
        node.performClick()
        compose.waitForIdle()
    }

    private fun type(tag: String, text: String) {
        waitFor(hasTestTag(tag))
        val field = compose.onNodeWithTag(tag)
        runCatching { field.performScrollTo() }
        field.performTextInput(text)
        compose.waitForIdle()
    }

    private fun step(number: Int) = waitFor(hasText(session.context.getString(R.string.step_step_of_total, "$number", "5")))

    @Test fun anEmptyBudgetIsSetUpFromItsCardOneEditAStep() {
        assumeTrue("The app's language isn't English", session.context.resources.configuration.locales[0].language == "en")
        session.make(JSONObject().put("schemaVersion", 2).put("name", "Setup ${System.nanoTime()}").put("currency", "USD").put("accounts", JSONArray()).put("categories", JSONArray())
            .put("transactions", JSONArray()).put("assignments", JSONArray()).put("categoryOrder", JSONArray()).put("groupOrder", JSONArray()))
        scenario = ActivityScenario.launch(MainActivity::class.java)
        attach()
        waitFor(hasTestTag("setup-card"))
        assertEquals("Taken into setup as it isn't in use", SetupMark(card = true), mark())
        press(hasTestTag("setup-card-action"))

        step(1)
        press(hasTestTag("setup-next"))
        waitFor(hasText(session.context.getString(R.string.add_one_account_with_a_name_to_go_on)))
        type("setup-account-name:0", "Checking")
        type("setup-account-balance:0", "1000")
        press(hasTestTag("setup-next"))
        step(2)
        assertEquals(listOf("Checking" to 100000L), budget.rows("accounts").map { it.text("name") to it.optLong("openingBalance") })

        // Made again, the walkthrough is where it was.
        scenario!!.recreate()
        attach()
        step(2)
        press(hasText("Phone"))
        press(hasTestTag("setup-add-category"))
        type("setup-category-name", "Dog")
        press(hasTestTag("setup-category-add"))
        press(hasTestTag("setup-next"))
        step(3)
        val names = budget.rows("categories").associate { it.text("name") to it.text("id") }
        assertTrue("Dog" in names)
        assertFalse("Phone" in names)
        vm.undo()
        vm.settle()
        assertTrue("One Undo takes the whole step back", budget.rows("categories").isEmpty())
        vm.redo()
        vm.settle()

        val rent = names.entries.first { it.key.startsWith("Rent") }.value
        type("setup-amount:$rent", "600")
        press(hasTestTag("setup-next"))
        step(4)
        assertEquals(60000L, budget.rows("categories").first { it.text("id") == rent }.optLong("target"))
        waitFor(hasTestTag("setup-plan"))
        press(hasTestTag("setup-spare"))
        press(hasTestTag("setup-next"))
        step(5)
        assertEquals("What's left went to the spare category too", 100000L, assigned())
        assertTrue(mark()!!.assigned)

        press(hasTestTag("setup-route:file"))
        press(hasTestTag("setup-next"))
        waitFor(hasText(session.context.getString(R.string.your_budget_is_ready)))
        assertEquals(SetupMark(card = true, assigned = true, keep = SetupRoute.File, ready = true), mark())
        press(hasTestTag("setup-card-hide"))
        compose.waitUntil(20_000) { compose.onAllNodes(hasTestTag("setup-card")).fetchSemanticsNodes().isEmpty() }
        vm.undo()
        vm.settle()
        assertEquals("The money's jobs are one change", 0L, assigned())
    }

    @Test fun aDraftBecomesAFundedBudgetOnce() {
        preferences.setupDraft = null
        vm = session.model()
        val before = vm.state.value.budgetIdentity
        lateinit var setup: SetupSession
        session.onMain { setup = SetupSession(session.context.applicationContext as Application); setup.open(vm) }
        val flow = setup.flow!!
        fun until(what: String, done: () -> Boolean) {
            val end = System.currentTimeMillis() + 20_000
            while (!done()) { assertTrue("$what; ${flow.error}", System.currentTimeMillis() < end); Thread.sleep(25) }
        }
        fun next(step: Int) {
            until("step ${flow.step} is ready") { flow.ready && !flow.busy }
            session.onMain { flow.next() }
            until("on to step $step") { flow.step == step && !flow.busy }
        }
        session.onMain {
            flow.edit { it.copy(name = "Draft ${System.nanoTime()}", format = SetupFormat("USD", ".", ",", "before", "mdy"),
                accounts = listOf(SetupAccount("Checking", balance = "1000"), SetupAccount("Visa", "creditCard", "200"))) }
        }
        next(2)
        session.onMain { flow.edit { it.copy(leftOut = setOf("0.1"), added = listOf("Dog")) } }
        next(3)
        session.onMain { flow.edit { it.copy(amounts = mapOf("0.0" to SetupAmount("600"), "+0" to SetupAmount("480", yearly = true))) } }
        assertEquals(64000L, flow.cost)
        assertEquals("Left here, the answers are kept", 3, SetupDraft.parse(preferences.setupDraft)!!.step)
        next(4)
        assertFalse("Nothing to assign before the plan is in", flow.ready)
        assertEquals("No budget yet", before, vm.state.value.budgetIdentity)
        runBlocking { withContext(Dispatchers.Main) { flow.loadPlan() } }
        assertEquals(64000L + 20000L, flow.plan!!.total)
        assertEquals("Visa", flow.plan!!.card)
        next(5)
        NativePreferences(session.context).let { assertNull("The draft goes once it's a budget", it.setupDraft) }
        session.track(GuideMemory.budgetKey(vm.state.value.budgetIdentity))
        assertFalse(flow.drafting)
        assertEquals(listOf(100000L, -20000L), budget.rows("accounts").map { it.optLong("openingBalance") })
        assertEquals(84000L, assigned())
        assertEquals(SetupMark(card = true, assigned = true), mark())
        vm.settle()
        vm.undo()
        vm.settle()
        assertEquals("The money's jobs are one change", 0L, assigned())
        assertEquals("and the budget is still there", 2, budget.rows("accounts").size)
        session.onMain { flow.keep = SetupRoute.Texts; flow.finish() }
        assertNull(setup.flow)
        assertEquals(SetupRoute.Texts to true, mark()!!.let { it.keep to it.ready })
    }
}
