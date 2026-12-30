package app.urbudget.nativeapp.ui

import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isEnabled
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeUp
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.EditSession
import app.urbudget.nativeapp.MainActivity
import app.urbudget.nativeapp.NativePreferences
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.requireEmulator
import app.urbudget.nativeapp.settle
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.time.YearMonth

/**
 * Requests 72 and 73 in the real app, tapped as a person taps it: a later month opened from its bar, a
 * target in it stepped up, kept as it's typed when the activity is made again (a rotation, the app
 * closed behind another), and saved by its own button as one edit that one Undo takes back.
 */
@RunWith(AndroidJUnit4::class)
class PlannerAppUiTest {
    @get:Rule val compose = createEmptyComposeRule()
    private lateinit var session: EditSession
    private lateinit var preferences: NativePreferences
    private var scenario: ActivityScenario<MainActivity>? = null
    private lateinit var vm: BudgetViewModel
    private val now = YearMonth.now()
    private val next = now.plusMonths(1)

    private fun category(id: String, name: String, group: String, target: Long) = JSONObject().put("id", id).put("name", name).put("group", group).put("target", target)
        .put("goal", JSONObject().put("goal_type", "NEED").put("goal_cadence", 1).put("goal_cadence_frequency", 1).put("goal_needs_whole_amount", true)
            .put("goal_target", target * 10).put("goal_creation_month", "${now.minusMonths(2)}-01"))

    private fun budget(more: Int = 0) = JSONObject().put("schemaVersion", 2).put("name", "Planner ${System.nanoTime()}").put("currency", "USD")
        .put("accounts", JSONArray().put(JSONObject().put("id", "checking").put("name", "Checking").put("kind", "cash").put("openingBalance", 1_000_000).put("archived", false).put("note", "")))
        .put("categories", JSONArray().put(category("rent", "Rent", "Bills", 150000)).put(category("groceries", "Groceries", "Everyday", 60000)).also { all -> repeat(more) { all.put(category("more$it", "More $it", "Everyday", 1000)) } })
        .put("transactions", JSONArray())
        .put("assignments", JSONArray().put(JSONObject().put("month", now.toString()).put("categoryId", "rent").put("amount", 150000)))
        .put("categoryOrder", JSONArray().put("rent").put("groceries")).put("groupOrder", JSONArray().put("Bills").put("Everyday"))

    @Before fun setup() {
        requireEmulator()
        session = EditSession()
        preferences = NativePreferences(session.context)
        preferences.automaticSync = false
        preferences.automaticSchedules = false
        preferences.startPage = "budget"
        session.make(budget())
    }

    @After fun clean() {
        try {
            scenario?.close()
        } finally {
            preferences.automaticSync = true
            preferences.automaticSchedules = true
            session.close()
        }
    }

    private fun attach() {
        scenario!!.onActivity { vm = ViewModelProvider(it)[BudgetViewModel::class.java] }
        compose.waitUntil(30_000) { vm.state.value.budget != null }
        vm.settle()
        compose.waitForIdle()
    }

    private fun words(id: Int, vararg args: Any): String {
        var text = ""
        scenario!!.onActivity { text = it.getString(id, *args) }
        return text
    }

    private fun waitFor(matcher: SemanticsMatcher) = compose.waitUntil(20_000) { compose.onAllNodes(matcher).fetchSemanticsNodes().isNotEmpty() }

    private fun press(matcher: SemanticsMatcher) {
        val button = matcher and hasClickAction() and isEnabled()
        waitFor(button)
        // The one on screen, if one is: the month after the open one is made ready beside it, out of sight.
        val all = compose.onAllNodes(button)
        val seen = all.fetchSemanticsNodes().indices.lastOrNull { runCatching { all[it].assertIsDisplayed() }.isSuccess }
        val node = if (seen != null) all[seen] else all.onLast()
        if (seen == null) runCatching { node.performScrollTo() }
        node.performClick()
        compose.waitForIdle()
    }

    private fun changes(): JSONArray? = vm.state.value.budget!!.rows("categories").first { it.text("id") == "rent" }.optJSONArray("targetChanges")?.takeIf { it.length() > 0 }

    /** The planner, on next month, picked on the bars. */
    private fun openNextMonth() {
        assumeTrue("The app's language isn't English", session.context.resources.configuration.locales[0].language == "en")
        scenario = ActivityScenario.launch(MainActivity::class.java)
        attach()
        press(hasContentDescription(words(R.string.budget_views)))
        press(hasText(words(R.string.plan_ahead)))
        waitFor(hasTestTag("planner"))
        assumeTrue("A window as wide as this has the grid", compose.onAllNodes(hasTestTag("planner-grid")).fetchSemanticsNodes().isEmpty())
        press(hasContentDescription(monthLabel(next.toString()), substring = true) and hasAnyAncestor(hasTestTag("plan-bars")))
    }

    @Test fun aLaterMonthsTargetIsTriedThenSavedByItsOwnButton() {
        openNextMonth()
        // Its Rent, stepped up once: 1,500.00 to 1,600.00.
        press(hasText("Rent", substring = true) and hasAnyAncestor(hasTestTag("plan-month")))
        waitFor(hasTestTag("planner-panel"))
        press(hasContentDescription(words(R.string.chart_more)) and !hasText(words(R.string.chart_more)))
        val save = hasText(words(R.string.common_save)) and hasClickAction() and isEnabled()
        waitFor(save)
        assertEquals("Nothing is saved before Save", null, changes())

        // Made again, the month and what's typed are still there.
        scenario!!.recreate()
        attach()
        waitFor(save)
        press(hasText(words(R.string.common_save)))
        compose.waitUntil(20_000) { vm.settle(); changes() != null }
        val saved = changes()!!
        assertEquals("Only that month: the target goes back after it", listOf(next.toString() to 160000L, next.plusMonths(1).toString() to 150000L),
            List(saved.length()) { saved.getJSONObject(it).getString("from") to saved.getJSONObject(it).getLong("target") })
        compose.waitUntil(20_000) { compose.onAllNodes(hasTestTag("planner-panel")).fetchSemanticsNodes().isEmpty() }
        assertEquals("A phone's change never waits for Apply", 0, compose.onAllNodes(hasTestTag("planner-drafts")).fetchSemanticsNodes().size)
        vm.undo()
        vm.settle()
        compose.waitUntil(20_000) { changes() == null }
    }

    /** The bars over a month get out of the way of its rows, and come back with them. */
    @Test fun aMonthScrolledUpFoldsTheBarsOverItAndScrollingBackOpensThem() {
        session.make(budget(more = 24))
        openNextMonth()
        val bars = compose.onNode(hasTestTag("plan-bars"))
        val month = compose.onAllNodes(hasTestTag("plan-month"))
        fun height() = bars.fetchSemanticsNode().size.height
        fun shown() = month[month.fetchSemanticsNodes().indices.first { runCatching { month[it].assertIsDisplayed() }.isSuccess }]
        val open = height()
        shown().performTouchInput { swipeUp(startY = bottom * .8f, endY = bottom * .2f) }
        compose.waitForIdle()
        val folded = height()
        assertTrue("$folded is at most half of $open", folded * 2 <= open)
        // A bar still opens its month, with the bars as they are.
        press(hasContentDescription(monthLabel(next.plusMonths(2).toString()), substring = true) and hasAnyAncestor(hasTestTag("plan-bars")))
        assertEquals(folded, height())
        repeat(3) { shown().performTouchInput { swipeDown(startY = bottom * .2f, endY = bottom * .8f) }; compose.waitForIdle() }
        assertEquals(open, height())
    }

    @Test fun daysWithNothingComingInAskForIncomeThenShowTheBalance() {
        openNextMonth()
        press(hasText(words(R.string.day_by_day)))
        waitFor(hasTestTag("planner-days-income"))
        val balance = hasText(words(R.string.balance_at_the_end))
        assertEquals("No balance that could only fall", 0, compose.onAllNodes(balance).fetchSemanticsNodes().size)
        press(hasText(words(R.string.add_income)) and hasAnyAncestor(hasTestTag("planner-days-income")))
        waitFor(hasTestTag("planner-panel"))
        // 4,000.00, on the keypad it opens with.
        "400000".forEach { press(hasText(it.toString())) }
        press(hasText(words(R.string.common_done)))
        press(hasText(words(R.string.common_save)))
        compose.waitUntil(20_000) { vm.settle(); vm.state.value.budget!!.optLong("expectedIncome") == 400000L }
        waitFor(balance)
        compose.waitUntil(20_000) { compose.onAllNodes(hasTestTag("planner-days-income")).fetchSemanticsNodes().isEmpty() }
    }
}
