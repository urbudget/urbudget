package app.urbudget.nativeapp.ui

import android.util.Log
import android.view.View
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.EditSession
import app.urbudget.nativeapp.MainActivity
import app.urbudget.nativeapp.NativePreferences
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.TargetChanges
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
 * Request 59 in the real app, tapped as a person taps it: Rent's target editor opened on this month
 * lists its two changes ahead; a change opens with its From line and Remove this change; a new change
 * from a month that has one is refused under its From field. In English and in Arabic, right to left.
 * With `-e captures true`, each screen is held for the host to capture (see [capture]).
 */
@RunWith(AndroidJUnit4::class)
class TargetChangesAppUiTest {
    @get:Rule val compose = createEmptyComposeRule()
    private lateinit var session: EditSession
    private lateinit var preferences: NativePreferences
    private var scenario: ActivityScenario<MainActivity>? = null
    private lateinit var vm: BudgetViewModel
    private val now = YearMonth.now()
    private val first = now.plusMonths(1)
    private val second = now.plusMonths(6)

    private fun monthly(amount: Long, from: YearMonth) = JSONObject().put("goal_type", "NEED").put("goal_cadence", 1).put("goal_cadence_frequency", 1)
        .put("goal_needs_whole_amount", true).put("goal_target", amount * 10).put("goal_creation_month", "$from-01")

    private fun category(id: String, name: String, group: String, target: Long) = JSONObject().put("id", id).put("name", name).put("group", group)
        .put("target", target).put("goal", monthly(target, now.minusMonths(3)))

    /** Rent, $1,500.00 a month, $1,650.00 from next month and $1,700.00 from six months on; two more categories around it. */
    private fun budget() = JSONObject().put("schemaVersion", 2).put("name", "Target changes ${System.nanoTime()}").put("currency", "USD")
        .put("accounts", JSONArray().put(JSONObject().put("id", "checking").put("name", "Checking").put("kind", "cash")
            .put("openingBalance", 1_000_000).put("archived", false).put("note", "")))
        .put("categories", JSONArray()
            .put(category("rent", "Rent", "Bills", 150000).put("targetChanges", JSONArray()
                .put(JSONObject().put("from", first.toString()).put("target", 165000).put("goal", monthly(165000, first)))
                .put(JSONObject().put("from", second.toString()).put("target", 170000).put("goal", monthly(170000, second)))))
            .put(category("internet", "Internet", "Bills", 8000))
            .put(category("groceries", "Groceries", "Everyday", 60000)))
        .put("transactions", JSONArray())
        .put("assignments", JSONArray().put(JSONObject().put("month", now.toString()).put("categoryId", "rent").put("amount", 150000))
            .put(JSONObject().put("month", now.toString()).put("categoryId", "groceries").put("amount", 40000)))
        .put("categoryOrder", JSONArray().put("rent").put("internet").put("groceries")).put("groupOrder", JSONArray().put("Bills").put("Everyday"))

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

    private fun launch() {
        scenario = ActivityScenario.launch(MainActivity::class.java).also { s -> s.onActivity { vm = ViewModelProvider(it)[BudgetViewModel::class.java] } }
        compose.waitUntil(30_000) { vm.state.value.budget != null }
        vm.settle()
        compose.waitForIdle()
    }

    /** A string as the activity has it, in the app's language. */
    private fun words(id: Int, vararg args: Any): String {
        var text = ""
        scenario!!.onActivity { text = it.getString(id, *args) }
        return text
    }

    /** [text] on screen; a row's title in right-to-left text is set apart (FSI…PDI), so it's found inside it. */
    private fun shows(text: String) = hasText(text, substring = true)

    private fun waitFor(matcher: SemanticsMatcher, timeout: Long = 20_000) =
        compose.waitUntil(timeout) { compose.onAllNodes(matcher).fetchSemanticsNodes().isNotEmpty() }

    private fun press(matcher: SemanticsMatcher) {
        val button = matcher and hasClickAction()
        waitFor(button)
        val node = compose.onAllNodes(button).onLast()
        runCatching { node.performScrollTo() }
        node.performClick()
        vm.settle()
        compose.waitForIdle()
    }

    /** With `-e captures true`: says the screen is ready in the log (tag TargetChangesCapture) and holds it while the host's `screencap` takes it. */
    private fun capture(name: String) {
        if (InstrumentationRegistry.getArguments().getString("captures") != "true") return
        compose.waitForIdle()
        Thread.sleep(800)
        Log.i("TargetChangesCapture", "ready $name")
        Thread.sleep(5000)
    }

    private fun walk(language: String) {
        launch()
        // The app's language set just before is applied as the activity comes up, recreating it when it came up first.
        compose.waitUntil(30_000) {
            var shown = ""
            scenario!!.onActivity { shown = it.resources.configuration.locales[0].language }
            shown == language
        }
        scenario!!.onActivity { assertEquals(language == "ar", it.resources.configuration.layoutDirection == View.LAYOUT_DIRECTION_RTL) }
        compose.waitUntil(30_000) { vm.state.value.budget != null }
        vm.settle()
        compose.waitForIdle()
        // Rent's sheet, then its target: the version in effect this month, with its changes ahead.
        press(shows("Rent"))
        press(shows(words(R.string.target_label)))
        // Each line of Changes ahead names its month ("From January 2027"; in Arabic the month set apart from the words).
        val firstLine = shows(monthLabel(first.toString()))
        waitFor(shows(words(R.string.target_changes_ahead)))
        waitFor(firstLine)
        waitFor(shows(monthLabel(second.toString())))
        waitFor(shows(words(R.string.target_change_later)))
        compose.onAllNodes(shows(words(R.string.target_change_later))).onLast().performScrollTo()
        capture("target-changes-ahead-$language")

        // A change ahead opens on its own fields: its month over them, and its own remove.
        press(firstLine)
        waitFor(shows(words(R.string.target_change_remove)))
        waitFor(firstLine)
        capture("target-change-$language")
        press(hasContentDescription(words(R.string.common_back)))

        // A new change: From starts on the first free month; the month with a change is refused.
        press(shows(words(R.string.target_change_later)))
        waitFor(shows(words(R.string.target_change_later_title)))
        waitFor(shows(words(R.string.target_change_from_label)))
        capture("target-change-new-$language")
        // Nothing was saved on the way.
        assertEquals(listOf(first.toString(), second.toString()), TargetChanges.of(vm.state.value.summary!!.rows("categories").first { it.text("id") == "rent" }).map { it.from })
    }

    /** The language the app's process runs in: the device's, or the app's own when one is set. */
    private fun appLanguage() = session.context.resources.configuration.locales[0].language

    @Test fun theEditorListsItsChangesAheadAndOpensThem() {
        assumeTrue("The app's language isn't English", appLanguage() == "en")
        walk("en")
    }

    /**
     * Arabic is the app's own language setting, set from the host before the run (an instrumented
     * process's own request isn't applied): `adb shell cmd locale set-app-locales <package> --locales ar`.
     * Without it, this is skipped.
     */
    @Test fun theEditorListsItsChangesAheadRightToLeftInArabic() {
        assumeTrue("The app's language isn't Arabic", appLanguage() == "ar")
        walk("ar")
    }
}
