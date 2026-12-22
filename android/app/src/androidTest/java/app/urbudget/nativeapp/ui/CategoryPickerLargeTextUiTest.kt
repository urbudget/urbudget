package app.urbudget.nativeapp.ui

import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.requiredWidth
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.ResourceWords
import app.urbudget.nativeapp.Words
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The category list's subcategories at Android's largest font (Requests 35, 36): a long name wraps
 * whole, as the subcategory manager shows it, where it stopped at two lines ("…vegetables from the
 * Sat…", category-picker-children-large2.png). Synthetic budget, rendered in place (no window, no
 * device setting changed): the font scale is the composition's own.
 */
@RunWith(AndroidJUnit4::class)
class CategoryPickerLargeTextUiTest {
    @get:Rule val compose = createComposeRule()

    @Before fun words() {
        Words.source = ResourceWords(InstrumentationRegistry.getInstrumentation().targetContext.resources)
    }

    @Test fun aLongSubcategoryNameWrapsWholeAtTheLargestFont() {
        val long = "Organic fruit and vegetables from the Saturday farmers' market"
        val budget = JSONObject().put("currency", "USD")
            .put("categories", JSONArray().put(JSONObject().put("id", "groceries").put("name", "Groceries").put("group", "Everyday Spending")))
            .put("subcategories", JSONArray().put(JSONObject().put("id", "sc-long").put("categoryId", "groceries").put("name", long)))
        compose.setContent {
            val density = LocalDensity.current
            // In the page's detail pane (LocalSheetPane) the sheet draws in place, so it takes this font scale.
            CompositionLocalProvider(LocalDensity provides Density(density.density, fontScale = 2f), LocalSheetPane provides true) {
                // A phone's width, whatever the device: that's where the name needs a third line.
                MaterialTheme { androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.requiredWidth(360.dp)) {
                    CategoryAndChildrenSheet(budget, null, "2026-12", "", "Category", includeUnassigned = false, includeUncategorized = false,
                        includePayment = false, top = null, onPick = {}, children = ChildOffer(null, true) { _, _ -> }, onDismiss = {})
                } }
            }
        }
        compose.waitUntil(10_000) { compose.onAllNodes(androidx.compose.ui.test.hasTestTag("subcategories-toggle")).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("subcategories-toggle").performClick()
        compose.waitUntil(10_000) { compose.onAllNodes(hasText(long, substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        val node = compose.onNode(hasText(long, substring = true), useUnmergedTree = true).fetchSemanticsNode()
        val layouts = mutableListOf<TextLayoutResult>()
        node.config[SemanticsActions.GetTextLayoutResult].action!!.invoke(layouts)
        val layout = layouts.single()
        assertFalse("the name is cut: ${layout.lineCount} lines", layout.hasVisualOverflow)
        assertTrue("at twice the font size the name takes more than two lines: ${layout.lineCount}", layout.lineCount > 2)
    }
}
