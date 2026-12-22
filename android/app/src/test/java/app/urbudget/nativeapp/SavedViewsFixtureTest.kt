package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Android's saved views against shared/fixtures/saved-views-v2.json (Request 57, register contract
 * section 4), the fixture a Python script wrote independently of every client: the bytes each view
 * writes, and an older or newer schema kept as found.
 */
class SavedViewsFixtureTest {
    private class MemoryStore : SavedViews.Store {
        val map = linkedMapOf<String, String>()
        override fun get(key: String) = map[key]
        override fun put(key: String, value: String?) { if (value == null) map.remove(key) else map[key] = value }
        override fun keys() = map.keys.toSet()
    }
    private val fixture = JSONObject(checkNotNull(javaClass.classLoader!!.getResource("saved-views-v2.json")) { "saved-views-v2.json is not on the test classpath" }.readText())
    private val scope = SavedViews.Scope("local", "b1")
    private fun list(views: List<String>) = views.joinToString(",", "{\"version\":1,\"views\":[", "]}")

    /** Each `view` (keys unsorted) writes `bytes` exactly; `bytes` read and written back give `bytes`. */
    @Test fun everyViewWritesItsBytes() {
        val views = fixture.getJSONArray("views")
        assertEquals(4, views.length())
        for (i in 0 until views.length()) {
            val case = views.getJSONObject(i)
            val bytes = case.getString("bytes")
            assertEquals(case.getString("name"), bytes, CanonicalJson.write(case.getJSONObject("view")))
            assertEquals(case.getString("name"), bytes, CanonicalJson.write(JSONObject(bytes)))
            // Through the list: kept as stored while another view is saved beside it.
            val store = MemoryStore()
            store.put(scope.key, list(listOf(bytes)))
            SavedViews.save(store, scope, "Another", SavedViews.State(search = "x"))
            val stored = store.map.getValue(scope.key)
            assertTrue(case.getString("name"), stored.startsWith("{\"version\":1,\"views\":[$bytes,"))
        }
    }

    /**
     * An edit of a view with fields this version doesn't know writes them back as found, sorted, at
     * every level outside its query. The fixture's view also has query fields a later build added
     * (`mode`, a chip's `weight`): the shared matcher refuses those, so that view is a newer
     * UrBudget's, never edited or sent, and its bytes stay as stored.
     */
    @Test fun aViewFromALaterBuildKeepsItsUnknownFieldsWhenEdited() {
        val case = (0 until fixture.getJSONArray("views").length()).map { fixture.getJSONArray("views").getJSONObject(it) }.first { it.getJSONObject("view").has("zeta") }
        val today = java.time.LocalDate.of(2026, 12, 17)
        // As the fixture has it: a newer UrBudget's.
        val asStored = MemoryStore()
        asStored.put(scope.key, list(listOf(case.getString("bytes"))))
        val later = SavedViews.load(asStored, scope).single()
        assertTrue(SavedViews.newer(later))
        assertNull(SavedViews.update(asStored, scope, later.id, SavedViews.stateOf(later, today)))
        assertEquals(list(listOf(case.getString("bytes"))), asStored.map.getValue(scope.key))
        // Its query as this version writes one: every other unknown field (top level, nested, the order's) goes back as found.
        val view = JSONObject(case.getString("bytes")).put("query", JSONObject("""{"terms":[{"field":"memo","value":"rent"}],"text":"rent"}"""))
        val bytes = CanonicalJson.write(view)
        val store = MemoryStore()
        store.put(scope.key, list(listOf(bytes)))
        val loaded = SavedViews.load(store, scope).single()
        assertFalse(SavedViews.newer(loaded))
        val written = CanonicalJson.write(SavedViews.update(store, scope, loaded.id, SavedViews.stateOf(loaded, today))!!.json)
        assertEquals(bytes, written)
        assertTrue(written.contains("\"zeta\":{\"a\":[2,{\"x\":null,\"y\":true}],\"b\":1}") && written.contains("\"tie\":\"date\"") && written.contains("\"color\":\"blue\""))
    }

    /** An older schema is listed as one this version can't read, never renamed, and written back as found. */
    @Test fun anOlderSchemaIsKeptAsFound() {
        val older = fixture.getJSONObject("older")
        val store = MemoryStore()
        store.put(scope.key, older.getString("stored"))
        val view = SavedViews.load(store, scope).single()
        assertEquals(older.getString("id"), view.id)
        assertFalse(SavedViews.newer(view))
        assertEquals(listOf(SavedViews.Problem.UNREADABLE), SavedViews.problems(view, JSONObject("{}")))
        SavedViews.rename(store, scope, view.id, "Renamed")
        assertEquals(older.getString("stored"), store.map.getValue(scope.key))
        SavedViews.save(store, scope, "Mine", SavedViews.State(search = "c"))
        assertEquals(JsonSpans.items(older.getString("stored"), "views")!!.single(), JsonSpans.items(store.map.getValue(scope.key), "views")!!.first())
    }

    /** A schema this version doesn't know is listed, never repaired or updated, and written back as found. */
    @Test fun aNewerSchemaIsKeptAsFound() {
        val newer = fixture.getJSONObject("newer")
        val store = MemoryStore()
        store.put(scope.key, newer.getString("stored"))
        val view = SavedViews.load(store, scope).single()
        assertEquals(newer.getString("id"), view.id)
        assertTrue(SavedViews.newer(view))
        assertEquals(listOf(SavedViews.Problem.NEWER), SavedViews.problems(view, JSONObject("{}")))
        assertEquals(null, SavedViews.update(store, scope, view.id, SavedViews.State(search = "x")))
        SavedViews.rename(store, scope, view.id, "Renamed")
        assertEquals(newer.getString("stored"), store.map.getValue(scope.key))
        SavedViews.save(store, scope, "Mine", SavedViews.State(search = "c"))
        val items = JsonSpans.items(store.map.getValue(scope.key), "views")!!
        assertEquals(JsonSpans.items(newer.getString("stored"), "views")!!.single(), items.first())
        assertEquals(2, JSONArray(JSONObject(store.map.getValue(scope.key)).getJSONArray("views").toString()).length())
    }
}
