package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.ResourceWords
import app.urbudget.nativeapp.TargetChange
import app.urbudget.nativeapp.Words
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Request 59: the target editor's Changes ahead, a new change's From month and the whole target's
 * removal, rendered in place with synthetic changes, at the largest font and right to left (the
 * composition's own density and direction: no device setting is changed).
 */
@RunWith(AndroidJUnit4::class)
class TargetChangesUiTest {
    @get:Rule val compose = createComposeRule()

    @Before fun words() {
        Words.source = ResourceWords(InstrumentationRegistry.getInstrumentation().targetContext.resources)
        Money.configure(JSONObject().put("currency", "USD"))
    }

    private fun monthly(amount: Long) = JSONObject().put("goal_type", "NEED").put("goal_cadence", 1).put("goal_cadence_frequency", 1)
        .put("goal_needs_whole_amount", true).put("goal_target", amount * 10)

    private val ahead = listOf(TargetChange("2027-01", 165000, monthly(165000)), TargetChange("2027-07", 170000, monthly(170000)))

    private fun changesAhead(fontScale: Float, direction: LayoutDirection) {
        val opened = mutableListOf<String>()
        val removed = mutableListOf<String>()
        var added = 0
        compose.setContent {
            val density = LocalDensity.current
            CompositionLocalProvider(LocalDensity provides Density(density.density, fontScale = fontScale), LocalLayoutDirection provides direction) {
                MaterialTheme {
                    Column { TargetChangesAhead(ahead, ahead.associate { it.from to "Set aside each month" }, "USD", open = { opened += it }, remove = { removed += it }, add = { added++ }) }
                }
            }
        }
        val january = Words[app.urbudget.nativeapp.R.string.target_change_from, monthLabel("2027-01")]
        compose.onNodeWithText(Words[app.urbudget.nativeapp.R.string.target_changes_ahead]).assertIsDisplayed()
        compose.onNodeWithText(january).assertIsDisplayed().performClick()
        compose.onNodeWithContentDescription(Words[app.urbudget.nativeapp.R.string.target_change_remove_named, monthLabel("2027-07")]).performClick()
        compose.onNodeWithText(Words[app.urbudget.nativeapp.R.string.target_change_later]).performClick()
        compose.runOnIdle {
            assertEquals(listOf("2027-01"), opened)
            assertEquals(listOf("2027-07"), removed)
            assertEquals(1, added)
        }
    }

    @Test fun eachChangeAheadOpensAndRemovesAndANewOneIsOffered() = changesAhead(1f, LayoutDirection.Ltr)

    @Test fun changesAheadWorkAtTheLargestFontRightToLeft() = changesAhead(2f, LayoutDirection.Rtl)

    @Test fun anEarlyFromMonthSaysWhyUnderTheField() {
        // The engine's refusal (targetFields `fromRefusal`), with its month written here.
        val refusal = "Choose a month after ${monthLabel("2026-12")}."
        compose.setContent { MaterialTheme { TargetChangeMonth("2026-11", refusal, app.urbudget.nativeapp.MonthLimits()) {} } }
        // The field writes the month in the budget's date format and reads out its whole name (Request 65).
        compose.onNodeWithContentDescription(monthLabel("2026-11")).assertIsDisplayed()
        compose.onNodeWithText(refusal).assertIsDisplayed()
    }

    @Test fun removingTheWholeTargetSaysHowManyChangesGoWithIt() {
        var removed = false
        compose.setContent { MaterialTheme { RemoveTargetDialog("Rent", 2, remove = { removed = true }) {} } }
        compose.onNodeWithText(Words[app.urbudget.nativeapp.R.string.target_remove_title, "Rent"]).assertIsDisplayed()
        compose.onNodeWithText(Words.count(app.urbudget.nativeapp.R.plurals.target_remove_changes, 2)).assertIsDisplayed()
        compose.onNodeWithText(Words[app.urbudget.nativeapp.R.string.target_remove]).performClick()
        compose.runOnIdle { assertEquals(true, removed) }
    }
}
