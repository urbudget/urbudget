package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.MoreHoriz
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.getBoundsInRoot
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.pressKey
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.test.espresso.Espresso
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.search.SearchService
import app.urbudget.nativeapp.search.SearchWire
import kotlinx.coroutines.Dispatchers
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Search UrBudget on screen (Request 57): no magnifier on a page's bar and More's field as a 48 dp
 * button under it (Request 70), the window opening from the field and Close ending it, amounts masked from the first frame with a reveal
 * of one figure, Back (and Escape) collapsing Related before it closes, typing adding to a query
 * search came back with, and Ctrl+K waiting for an editor or a selection to end. The engine is a
 * typed stand-in in the contract's shapes; no budget or engine is opened.
 */
@RunWith(AndroidJUnit4::class)
class SearchUiTest {
    @get:Rule val compose = createComposeRule()
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    private class Engine : SearchService {
        val calls = ArrayList<String>()
        override fun call(method: String, params: JSONObject): Any? {
            synchronized(calls) { calls += method }
            return when (method) {
                "search_open", "search_refresh" -> JSONObject().put("session", "s1").put("contextKey", "k1").put("languageEpoch", 1).put("budget", "complete")
                "search_query" -> {
                    val request = params.getJSONObject("request")
                    val hit = JSONObject().put("key", "transaction:mixed").put("kind", "transaction").put("reason", "words").put("title", "Maple Market")
                        .put("fields", JSONObject().put("date", "2026-12-12").put("accountId", "checking").put("amount", -7240).put("matched", "memo"))
                        .put("destination", JSONObject().put("key", "transactions.focus").put("args", JSONObject().put("transactionId", "mixed")))
                        .put("related", JSONArray().put(JSONObject().put("role", "payeeHistory")
                            .put("destination", JSONObject().put("key", "payees.history").put("args", JSONObject().put("payee", "Maple Market")))))
                    JSONObject().put("contract", SearchWire.CONTRACT).put("session", "s1").put("request", request.getLong("request")).put("contextKey", "k1")
                        .put("languageEpoch", 1).put("interpretation", JSONObject().put("catalogVersion", 1))
                        .apply { if (request.optString("text").isNotEmpty()) put("best", hit) }
                        .put("groups", JSONArray()).put("sources", JSONArray().put(JSONObject().put("source", "budget").put("state", "complete")))
                }
                "search_resolve" -> JSONObject().put("valid", true).put("destination", params.getJSONObject("destination"))
                else -> JSONObject.NULL
            }
        }
        fun count(method: String) = synchronized(calls) { calls.count { it == method } }
    }

    @After fun showAmounts() { AmountPrivacy.load(false) }

    private fun show(engine: Engine, direction: LayoutDirection = LayoutDirection.Ltr, more: Boolean = true, beside: @Composable () -> Unit = {}): () -> SearchController {
        var made: SearchController? = null
        compose.setContent {
            UrBudgetTheme {
                CompositionLocalProvider(LocalLayoutDirection provides direction) {
                    val scope = rememberCoroutineScope()
                    val search = remember { SearchController(scope, { engine }, io = Dispatchers.IO).also { made = it } }
                    search.placeChanged(SearchPlace(budgetId = "budget-a", revision = "t1", month = "2026-12", page = "budget", currency = "USD", access = "open",
                        names = mapOf("checking" to "Checking")), "local")
                    CompositionLocalProvider(LocalSearch provides search) {
                        Box {
                            Column {
                                PhoneTopBar("Budget") { RoundIconButton(Icons.Outlined.MoreHoriz, "More options", {}) }
                                if (more) SearchUrBudgetField()
                            }
                            beside()
                            SearchHost(search, "budget-a", "local")
                        }
                    }
                }
            }
        }
        return { made!! }
    }

    private val label get() = context.getString(R.string.search_open)
    private val field get() = compose.onNode(hasText(label) and hasClickAction())

    /** Request 70: the page bars are as they were before search, in either direction. */
    private fun assertNoMagnifier(direction: LayoutDirection) {
        show(Engine(), direction, more = false)
        compose.onNodeWithContentDescription("More options").assertIsDisplayed()
        compose.onAllNodesWithContentDescription(label).assertCountEquals(0)
        compose.onAllNodes(hasText(label)).assertCountEquals(0)
    }

    @Test fun aPagesBarHasNoMagnifier() = assertNoMagnifier(LayoutDirection.Ltr)

    @Test fun norInArabic() = assertNoMagnifier(LayoutDirection.Rtl)

    @Test fun moresFieldIsA48dpButtonUnderTheBar() {
        show(Engine())
        field.assertIsDisplayed().assertHeightIsAtLeast(48.dp)
        val bar = compose.onNodeWithContentDescription("More options").getBoundsInRoot()
        assertTrue("under the bar", field.getBoundsInRoot().top >= bar.bottom)
        // A field to look at, a button to the screen reader: no text to type into here.
        compose.onAllNodes(hasSetTextAction()).assertCountEquals(0)
    }

    @Test fun itOpensAndCloseEndsTheSession() {
        val engine = Engine()
        val search = show(engine)
        field.performClick()
        compose.waitUntil(5_000) { search().shown }
        compose.onNodeWithContentDescription(context.getString(R.string.search_close)).assertIsDisplayed()
        compose.onNode(hasContentDescription(context.getString(R.string.search_close)) and hasClickAction()).performClick()
        compose.waitUntil(5_000) { engine.count("search_close") == 1 }
        assertFalse(search().shown)
        assertEquals("", search().text)
    }

    /** S06: an editor, a selection or a tour owns the screen; Ctrl+K opens search only once it has ended (plan §3). */
    @Test fun ctrlKWaitsForAnEditorOrSelectionToEnd() {
        var editing by mutableStateOf(true)
        var selecting by mutableStateOf(false)
        val search = show(Engine()) { GuardSearch(editing); GuardSearch(selecting) }
        compose.runOnIdle { SearchKeys.requests.value++ }
        compose.waitForIdle()
        assertFalse("not over the editor", search().shown)
        compose.runOnIdle { editing = false; selecting = true }
        compose.runOnIdle { SearchKeys.requests.value++ }
        compose.waitForIdle()
        assertFalse("not over the selection", search().shown)
        // The presses while one held are gone, not kept for later.
        compose.runOnIdle { selecting = false }
        compose.waitForIdle()
        assertFalse(search().shown)
        compose.runOnIdle { SearchKeys.requests.value++ }
        compose.waitUntil(5_000) { search().shown }
    }

    @Test fun hiddenAmountsAreMaskedFromTheFirstFrameAndOneRevealsAlone() {
        AmountPrivacy.load(true)
        val engine = Engine()
        val search = show(engine)
        compose.runOnIdle { search().show("maple") }
        compose.waitUntil(5_000) { search().page?.best != null }
        val hidden = context.getString(R.string.privacy_amount_hidden)
        compose.onNodeWithContentDescription(hidden).assertIsDisplayed()
        assertEquals("no figure on screen", 0, compose.onAllNodesWithText("72.40", substring = true).fetchSemanticsNodes().size)
        // A memo match while hidden says only that it matched.
        compose.onNodeWithText(context.getString(R.string.search_matched_memo), substring = true).assertIsDisplayed()
        compose.onNodeWithContentDescription(hidden).performClick()
        compose.waitUntil(5_000) { compose.onAllNodesWithText("72.40", substring = true).fetchSemanticsNodes().isNotEmpty() }
        // Leaving the app masks it again.
        compose.runOnIdle { search().leave() }
        compose.runOnIdle { assertFalse(search().revealedAt("transaction:mixed:amount")) }
    }

    @Test fun backCollapsesRelatedBeforeItCloses() {
        val engine = Engine()
        val search = show(engine)
        compose.runOnIdle { search().show("maple") }
        compose.waitUntil(5_000) { search().page?.best != null }
        compose.onNodeWithText(context.getString(R.string.search_related)).performClick()
        compose.onNodeWithText(context.getString(R.string.search_related_payee_history)).assertIsDisplayed()
        // The keyboard may be up first; the system takes that Back. Then Related, then search.
        Espresso.closeSoftKeyboard()
        Espresso.pressBack()
        compose.waitUntil(5_000) { search().related == null }
        assertTrue(search().shown)
        Espresso.pressBack()
        compose.waitUntil(5_000) { !search().shown }
        compose.waitUntil(5_000) { engine.count("search_close") == 1 }
    }

    /** S13: Escape from a keyboard is Back: Related first, then search closes. */
    @OptIn(ExperimentalTestApi::class)
    @Test fun escapeFromAKeyboardIsBack() {
        val engine = Engine()
        val search = show(engine)
        compose.runOnIdle { search().show("maple") }
        compose.waitUntil(5_000) { search().page?.best != null }
        compose.onNodeWithText(context.getString(R.string.search_related)).performClick()
        compose.waitUntil(5_000) { search().related != null }
        val field = compose.onNode(hasSetTextAction())
        field.performKeyInput { pressKey(Key.Escape) }
        compose.waitUntil(5_000) { search().related == null }
        assertTrue(search().shown)
        assertEquals("maple", search().text)
        field.performKeyInput { pressKey(Key.Escape) }
        compose.waitUntil(5_000) { !search().shown }
        compose.waitUntil(5_000) { engine.count("search_close") == 1 }
    }

    /** S12/S13: search that comes back with its query puts the cursor at the end, so typing adds to the query. */
    @Test fun typingAfterTheQueryComesBackAddsToIt() {
        val search = show(Engine())
        compose.runOnIdle { search().show("maple") }
        compose.waitUntil(5_000) { search().page?.best != null }
        // The window closes and opens again on the same query, as Back from a result brings it back.
        compose.runOnIdle { search().close() }
        compose.waitUntil(5_000) { !search().shown }
        compose.runOnIdle { search().show("maple") }
        compose.waitUntil(5_000) { search().page?.best != null }
        compose.onNode(hasSetTextAction()).performTextInput(" market")
        compose.waitUntil(5_000) { search().text != "maple" }
        assertEquals("maple market", search().text)
    }

    @Test fun theRelatedControlSaysWhetherItsOpenAndIsNotTheRowsOwnTap() {
        val search = show(Engine())
        compose.runOnIdle { search().show("maple") }
        compose.waitUntil(5_000) { search().page?.best != null }
        compose.onNodeWithText(context.getString(R.string.search_related)).assert(hasClickAction()).performClick()
        compose.onNodeWithText(context.getString(R.string.search_related_hide)).assertIsDisplayed()
        // Opening Related opened nothing else.
        compose.runOnIdle { assertTrue(search().shown); assertEquals(null, search().route) }
    }
}
