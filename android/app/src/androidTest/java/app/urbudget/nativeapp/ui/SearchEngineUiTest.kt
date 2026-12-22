package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.EditSession
import app.urbudget.nativeapp.NativeServices
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.requireEmulator
import app.urbudget.nativeapp.search.NativeSearchService
import app.urbudget.nativeapp.search.SourceState
import kotlinx.coroutines.Dispatchers
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Search UrBudget on screen against the engine itself (Request 57, S12 and S14): the review's sample
 * budget made and opened on the device, the phone's search window asking the shared service's
 * `search_*` commands. Amounts hidden: masked from the first frame, a memo match said without its
 * text, one figure revealed on its own tap, and masked again on leaving. An answer is worded on the
 * phone from the engine's sentence id.
 */
@RunWith(AndroidJUnit4::class)
class SearchEngineUiTest {
    @get:Rule val compose = createComposeRule()
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private lateinit var edits: EditSession

    @Before fun setup() {
        requireEmulator()
        edits = EditSession()
    }
    @After fun clean() {
        AmountPrivacy.load(false)
        if (::edits.isInitialized) edits.close()
    }

    private fun show(): () -> SearchController {
        val budget = InstrumentationRegistry.getInstrumentation().context.assets.open("search-register.json").bufferedReader()
            .use { JSONObject(it.readText()) }.getJSONObject("budget")
        val id = edits.make(JSONObject(budget.toString()))
        val token = (NativeServices.call("native_budget_status") as JSONObject).getString("token")
        val names = buildMap {
            for (key in listOf("accounts", "categories")) budget.optJSONArray(key)?.let { a -> for (i in 0 until a.length()) a.getJSONObject(i).let { put(it.getString("id"), it.optString("name")) } }
        }
        var made: SearchController? = null
        compose.setContent {
            UrBudgetTheme {
                val scope = rememberCoroutineScope()
                val search = remember { SearchController(scope, { NativeSearchService { method, params -> NativeServices.call(method, params) } }, io = Dispatchers.IO).also { made = it } }
                search.placeChanged(SearchPlace(budgetId = id, revision = token, month = "2026-12", page = "budget", currency = budget.optString("currency", "USD"),
                    access = "open", names = names), "local")
                CompositionLocalProvider(LocalSearch provides search) {
                    Box { SearchHost(search, id, "local") }
                }
            }
        }
        return { made!! }
    }

    @Test fun onTheEngineHiddenAmountsAreMaskedAndAMemoMatchSaysOnlyThatItMatched() {
        AmountPrivacy.load(true)
        val search = show()
        compose.runOnIdle { search().show("apples") }
        compose.waitUntil(20_000) { search().page?.let { it.source("budget") == SourceState.Complete && (it.best != null || it.groups.isNotEmpty()) } == true }
        val hidden = context.getString(R.string.privacy_amount_hidden)
        assertTrue("a masked figure", compose.onAllNodesWithContentDescription(hidden).fetchSemanticsNodes().isNotEmpty())
        assertEquals("no figure on screen", 0, compose.onAllNodesWithText("72.40", substring = true).fetchSemanticsNodes().size)
        assertEquals("no memo text", 0, compose.onAllNodesWithText("“apples”", substring = true).fetchSemanticsNodes().size)
        compose.onNodeWithText(context.getString(R.string.search_matched_memo), substring = true).assertIsDisplayed()
        compose.onAllNodesWithContentDescription(hidden)[0].performClick()
        compose.waitUntil(5_000) { compose.onAllNodesWithText("72.40", substring = true).fetchSemanticsNodes().isNotEmpty() }
        compose.runOnIdle { assertTrue(search().revealedAt("transaction:mixed:amount")) }
        compose.runOnIdle { search().leave() }
        compose.runOnIdle { assertFalse("leaving masks it again", search().revealedAt("transaction:mixed:amount")) }
    }

    @Test fun onTheEngineAnAnswerIsWordedHereFromItsSentence() {
        val search = show()
        compose.runOnIdle { search().show("How much did I spend on groceries in December 2026?") }
        compose.waitUntil(20_000) { search().page?.best?.answer != null }
        val answer = search().page!!.best!!.answer!!
        assertEquals("spentAcross", answer.summary)
        // 3 transactions, $64.20 (S07): the phone's own sentence, not the row's title.
        // In sight once the sheet has slid up.
        compose.waitUntil(5_000) { runCatching { compose.onNodeWithText("64.20", substring = true).assertIsDisplayed() }.isSuccess }
        compose.onNodeWithText("3 transactions", substring = true).assertIsDisplayed()
        compose.runOnIdle { search().close() }
    }

    /**
     * Typing on into a question: a half-typed word leaves no answer but Learn, and the finished question puts its
     * answer and the budget's groups above Learn. The list starts at the top again, so the answer is in
     * sight (it held on to Learn's row before, the answer scrolled out above it).
     */
    @Test fun aFinishedQuestionShowsItsAnswerAtTheTopAfterAHalfTypedOne() {
        val search = show()
        compose.runOnIdle { search().show("How much did I spend on groceries this mo") }
        compose.waitUntil(20_000) { search().page?.let { p -> p.source("budget") == SourceState.Complete && !search().loading && p.groups.isNotEmpty() } == true }
        compose.runOnIdle {
            val first = search().page!!
            // "mo" may also be the start of a page's name (a category's Moves), so Learn needn't be alone.
            assertTrue("the half-typed question has no answer, but Learn: ${first.groups.map { it.kind }}", first.best == null && first.groups.any { it.kind == "learn" })
        }
        compose.waitForIdle()
        compose.runOnIdle { search().type("How much did I spend on groceries this month") }
        compose.waitUntil(20_000) { search().page?.best?.answer != null }
        compose.waitForIdle()
        compose.onNodeWithText(context.getString(R.string.search_best_match)).assertIsDisplayed()
        compose.runOnIdle { search().close() }
    }
}
