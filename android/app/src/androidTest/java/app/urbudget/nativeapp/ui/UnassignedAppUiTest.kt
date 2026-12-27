package app.urbudget.nativeapp.ui

import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasClickAction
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
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.NativePreferences
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.requireEmulator
import app.urbudget.nativeapp.settle
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.time.YearMonth

/** The actual Unassigned sheet, preview and saved edit, in a local synthetic budget. */
@RunWith(AndroidJUnit4::class)
class UnassignedAppUiTest {
    @get:Rule val compose = createEmptyComposeRule()
    private lateinit var session: EditSession
    private lateinit var preferences: NativePreferences
    private var scenario: ActivityScenario<MainActivity>? = null
    private lateinit var vm: BudgetViewModel
    private val now = YearMonth.now()

    private fun category(id: String, name: String, group: String, target: Long) = JSONObject().put("id", id).put("name", name).put("group", group).put("target", target)
        .put("goal", JSONObject().put("goal_type", "NEED").put("goal_cadence", 1).put("goal_cadence_frequency", 1).put("goal_needs_whole_amount", true)
            .put("goal_target", target * 10).put("goal_creation_month", "${now.minusMonths(2)}-01"))

    private fun budget() = JSONObject().put("schemaVersion", 2).put("name", "Assign ${System.nanoTime()}").put("currency", "USD")
        .put("accounts", JSONArray().put(JSONObject().put("id", "checking").put("name", "Checking").put("kind", "cash").put("openingBalance", 1_000_000).put("archived", false).put("note", "")))
        .put("categories", JSONArray().put(category("rent", "Rent", "Bills", 150000)).put(category("groceries", "Groceries", "Everyday", 60000)))
        .put("transactions", JSONArray())
        .put("assignments", JSONArray())
        .put("categoryOrder", JSONArray().put("rent").put("groceries")).put("groupOrder", JSONArray().put("Bills").put("Everyday"))

    @Before fun setup() {
        requireEmulator()
        session = EditSession()
        preferences = NativePreferences(session.context)
        preferences.automaticSync = false
        preferences.automaticSchedules = false
        preferences.startPage = "budget"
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

    private fun ready() = vm.state.value.summary?.optLong("readyToAssign")

    private fun open(balance: Long) {
        val fixture = budget()
        fixture.getJSONArray("accounts").getJSONObject(0).put("openingBalance", balance)
        session.make(fixture)
        scenario = ActivityScenario.launch(MainActivity::class.java)
        attach()
        compose.waitUntil(20_000) { ready() == balance }
        press(hasText(words(R.string.unassigned_tap_to_assign)))
        waitFor(hasTestTag("unassigned-actions"))
        waitFor(hasText(words(R.string.unassigned_assign)) and isEnabled())
    }

    @Test fun previewThenFundBothTargetsAndUndoOnce() {
        open(1_000_000)
        waitFor(hasText(words(R.string.unassigned_covers_all, Money.exact(790_000, "USD"))))
        press(hasText(words(R.string.quick_group_fund)))
        val apply = hasText(session.context.resources.getQuantityString(R.plurals.quick_apply_to, 2, Money.count(2)))
        waitFor(apply and isEnabled())
        assertEquals(1_000_000L, ready())
        press(apply)
        compose.waitUntil(20_000) { ready() == 790_000L }
        vm.settle()
        vm.undo()
        vm.settle()
        compose.waitUntil(20_000) { ready() == 1_000_000L }
    }

    @Test fun partialFundingShowsTheLimitAndKeepsManualAssignmentAvailable() {
        open(50_000)
        waitFor(hasText(words(R.string.unassigned_covers_part, Money.exact(50_000, "USD"), Money.exact(210_000, "USD"))))
        press(hasText(words(R.string.unassigned_assign)))
        compose.waitUntil(20_000) { compose.onAllNodes(hasTestTag("unassigned-actions")).fetchSemanticsNodes().isEmpty() }
        waitFor(hasText(words(R.string.move_to_label)))
        assertEquals(50_000L, ready())
    }
}
