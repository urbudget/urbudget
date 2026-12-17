package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Android's saved views against shared/fixtures/saved-views-v2.json (Request 57, register contract
 * section 4), the fixture a Python script wrote independently of every client: the bytes each view
 * writes, schema 1 read without rewriting, a rename writing schema 2, and a newer schema kept as found.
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

    /** An edit of a view with fields this version doesn't know writes them back as found, sorted, at every level. */
    @Test fun aViewFromALaterBuildKeepsItsUnknownFieldsWhenEdited() {
        val case = (0 until fixture.getJSONArray("views").length()).map { fixture.getJSONArray("views").getJSONObject(it) }.first { it.getJSONObject("view").has("zeta") }
        val store = MemoryStore()
        store.put(scope.key, list(listOf(case.getString("bytes"))))
        val view = SavedViews.load(store, scope).single()
        val state = SavedViews.stateOf(view, java.time.LocalDate.of(2026, 12, 17))
        val written = CanonicalJson.write(SavedViews.update(store, scope, view.id, state)!!.json)
        assertEquals(case.getString("bytes"), written)
    }

    /** Schema 1: each view reads as `reads`, in memory: inclusive bounds kept, all dates as no dates. */
    @Test fun schemaOneReadsAsTheFixtureSays() {
        val schema1 = fixture.getJSONObject("schema1")
        val store = MemoryStore()
        store.put(scope.key, schema1.getString("stored"))
        val views = SavedViews.load(store, scope)
        val reads = schema1.getJSONArray("reads")
        assertEquals(reads.length(), views.size)
        views.forEachIndexed { i, view ->
            val read = JSONObject().put("id", view.id).put("schema", view.json.getInt("schema")).put("account", view.json.getString("account"))
                .put("order", SavedViews.orderOf(view)).put("query", SavedViews.queryOf(view))
            assertEquals(view.id, CanonicalJson.write(reads.getJSONObject(i)), CanonicalJson.write(read))
            assertEquals(view.id, emptyList<SavedViews.Problem>(), SavedViews.problems(view, JSONObject("""{"accounts":[{"id":"card"}],"categories":[]}""")))
        }
    }

    /** Saving the first example appends it and leaves every schema 1 view's bytes as they were. */
    @Test fun savingLeavesSchemaOneBytesAsTheyWere() {
        val schema1 = fixture.getJSONObject("schema1")
        val store = MemoryStore()
        store.put(scope.key, schema1.getString("stored"))
        val example = fixture.getJSONArray("views").getJSONObject(0).getJSONObject("view")
        val state = SavedViews.State(search = "apples", preset = "lastMonth", terms = """[{"field":"payee","value":"Maple Market"}]""")
        val saved = SavedViews.save(store, scope, example.getString("name"), state, id = example.getString("id"))
        assertEquals(fixture.getJSONArray("views").getJSONObject(0).getString("bytes"), CanonicalJson.write(saved.json))
        assertEquals(schema1.getString("afterSave"), store.map.getValue(scope.key))
    }

    /** Renaming s2 writes it as schema 2. */
    @Test fun renamingWritesSchemaTwo() {
        val schema1 = fixture.getJSONObject("schema1")
        val store = MemoryStore()
        store.put(scope.key, schema1.getString("stored"))
        SavedViews.rename(store, scope, "s2", "December spending")
        val stored = JSONObject(store.map.getValue(scope.key)).getJSONArray("views")
        val renamed = (0 until stored.length()).map { stored.getJSONObject(it) }.first { it.getString("id") == "s2" }
        assertEquals(schema1.getString("renamed"), CanonicalJson.write(renamed))
        // The others are still schema 1, byte for byte.
        val before = JsonSpans.items(schema1.getString("stored"), "views")!!
        val after = JsonSpans.items(store.map.getValue(scope.key), "views")!!
        assertEquals(listOf(before[0], schema1.getString("renamed"), before[2]), after)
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
