package app.urbudget.nativeapp.ui

import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isEnabled
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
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
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.time.YearMonth

/**
 * Requests 72 and 73 in the real app, tapped as a person taps it: a later month's target changed on the
 * Budget calendar is a change not applied yet, kept when the activity is made again (a rotation, the
 * app closed behind another), and saved by Apply as one edit that one Undo takes back.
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

    private fun budget() = JSONObject().put("schemaVersion", 2).put("name", "Planner ${System.nanoTime()}").put("currency", "USD")
        .put("accounts", JSONArray().put(JSONObject().put("id", "checking").put("name", "Checking").put("kind", "cash").put("openingBalance", 1_000_000).put("archived", false).put("note", "")))
        .put("categories", JSONArray().put(category("rent", "Rent", "Bills", 150000)).put(category("groceries", "Groceries", "Everyday", 60000)))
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
        val node = compose.onAllNodes(button).onLast()
        runCatching { node.performScrollTo() }
        node.performClick()
        compose.waitForIdle()
    }

    private fun changes(): JSONArray? = vm.state.value.budget!!.rows("categories").first { it.text("id") == "rent" }.optJSONArray("targetChanges")?.takeIf { it.length() > 0 }

    @Test fun aLaterMonthsTargetIsTriedKeptAndAppliedAsOneEdit() {
        assumeTrue("The app's language isn't English", session.context.resources.configuration.locales[0].language == "en")
        scenario = ActivityScenario.launch(MainActivity::class.java)
        attach()
        press(hasContentDescription(words(R.string.budget_views)))
        press(hasText(words(R.string.budget_calendar)))
        // Next month's Rent, opened on its own editor and stepped up once: 1,500.00 to 1,600.00.
        press(hasContentDescription("Rent, ${monthLabel(next.toString())}", substring = true))
        press(hasContentDescription(words(R.string.chart_more)) and !hasText(words(R.string.chart_more)))
        compose.waitUntil(20_000) { compose.onAllNodes(hasText(words(R.string.keep_this_change))).fetchSemanticsNodes().isNotEmpty() }
        press(hasText(words(R.string.keep_this_change)))
        waitFor(hasTestTag("planner-drafts"))
        assertEquals("Nothing is saved before Apply", null, changes())

        // Made again, the page and the change are still there.
        scenario!!.recreate()
        attach()
        waitFor(hasTestTag("planner-drafts"))

        Thread.sleep(700) // The bar takes no tap just as it comes up: it may be the second of a double tap on Done.
        press(hasText(words(R.string.common_apply)))
        compose.waitUntil(20_000) { vm.settle(); changes() != null }
        val saved = changes()!!
        assertEquals("Only that month: the target goes back after it", listOf(next.toString() to 160000L, next.plusMonths(1).toString() to 150000L),
            List(saved.length()) { saved.getJSONObject(it).getString("from") to saved.getJSONObject(it).getLong("target") })
        compose.waitUntil(20_000) { compose.onAllNodes(hasTestTag("planner-drafts")).fetchSemanticsNodes().isEmpty() }
        vm.undo()
        vm.settle()
        compose.waitUntil(20_000) { changes() == null }
    }
}
