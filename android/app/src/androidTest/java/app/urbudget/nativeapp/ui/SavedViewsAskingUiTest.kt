package app.urbudget.nativeapp.ui

import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.CanonicalJson
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.SavedViews
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A saved view a later build wrote with query fields this one doesn't know (Request 57: the shared
 * matcher refuses them) is met with the views list's word that a newer UrBudget saved it: chosen in
 * the list, or handed over by search. It never opens, Remove them and open is off, and the stored
 * list is untouched. Synthetic views; no budget or engine is opened.
 */
@RunWith(AndroidJUnit4::class)
class SavedViewsAskingUiTest {
    @get:Rule val compose = createComposeRule()
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val scope = SavedViews.Scope("local", "b1")
    private val budget = JSONObject("""{"accounts":[{"id":"checking","name":"Checking"}],"categories":[],"subcategories":[],"transactions":[]}""")

    private class MemoryStore : SavedViews.Store {
        val map = linkedMapOf<String, String>()
        override fun get(key: String) = map[key]
        override fun put(key: String, value: String?) { if (value == null) map.remove(key) else map[key] = value }
        override fun keys() = map.keys.toSet()
    }

    private fun stored(): MemoryStore = MemoryStore().apply {
        val later = JSONObject("""{"account":"","budget":"b1","id":"v8","name":"Rent, weighted","order":{"desc":true,"key":"date"},
            "query":{"mode":"all","terms":[{"field":"memo","value":"rent","weight":2}],"text":"rent"},"schema":2}""")
        put(scope.key, CanonicalJson.write(JSONObject().put("version", 1).put("views", JSONArray().put(later))))
    }

    private fun showSheet(store: MemoryStore, asking: String?, applied: (SavedViews.State) -> Unit) = compose.setContent {
        UrBudgetTheme {
            SavedViewsSheet(SavedViewsUi(scope, store), budget, SavedViews.State(), null, {}, savable = true, apply = { _, state -> applied(state) }, asking = asking) {}
        }
    }

    private fun assertMetWithTheNewerWord() {
        compose.onNodeWithText(context.getString(R.string.views_repair_title, "Rent, weighted")).assertExists()
        compose.onNodeWithText("• " + context.getString(R.string.views_problem_newer)).assertExists()
        compose.onNodeWithText(context.getString(R.string.views_repair_open)).assertIsNotEnabled()
    }

    @Test fun searchsChoiceOfItOpensOnTheNewerWord() {
        val store = stored()
        val before = store.map.getValue(scope.key)
        var applied: SavedViews.State? = null
        showSheet(store, asking = "v8") { applied = it }
        compose.waitForIdle()
        assertMetWithTheNewerWord()
        assertNull("never run", applied)
        assertEquals(before, store.map.getValue(scope.key))
    }

    @Test fun choosingItInTheListSaysTheSame() {
        val store = stored()
        val before = store.map.getValue(scope.key)
        var applied: SavedViews.State? = null
        showSheet(store, asking = null) { applied = it }
        compose.onNodeWithText(context.getString(R.string.views_problem_newer)).assertExists()
        compose.onNodeWithText("Rent, weighted").performClick()
        compose.waitForIdle()
        assertMetWithTheNewerWord()
        assertNull("never run", applied)
        assertEquals(before, store.map.getValue(scope.key))
    }
}
