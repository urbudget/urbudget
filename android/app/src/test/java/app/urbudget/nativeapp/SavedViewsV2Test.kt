package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDate

/**
 * Saved views schema 2 (Request 57, register contract section 4): the bytes Android writes, unknown
 * fields kept, a newer schema listed with no repair, and an older one unreadable. Synthetic budgets only.
 */
class SavedViewsV2Test {
    private class MemoryStore(val map: MutableMap<String, String> = linkedMapOf()) : SavedViews.Store {
        override fun get(key: String) = map[key]
        override fun put(key: String, value: String?) { if (value == null) map.remove(key) else map[key] = value }
        override fun keys() = map.keys.toSet()
    }
    private val scope = SavedViews.Scope("local", "b1")
    private val today = LocalDate.of(2026, 12, 17)
    @org.junit.Before fun presets() = EnginePresets.install()
    private val budget = JSONObject("""{"accounts":[{"id":"checking","name":"Checking"},{"id":"savings","name":"Savings"}],
        "categories":[{"id":"food","name":"Groceries"},{"id":"home","name":"Household"}],"subcategories":[],"transactions":[]}""")

    /** The contract's example, byte for byte. */
    @Test fun writesTheContractsExampleBytes() {
        val state = SavedViews.State(search = "apples", preset = "lastMonth", terms = """[{"field":"payee","value":"Maple Market"}]""")
        val view = SavedViews.viewOf(scope, "Market runs", state, id = "v1")
        assertEquals("""{"account":"","budget":"b1","id":"v1","name":"Market runs","order":{"desc":true,"key":"date"},"query":{"dates":{"preset":"lastMonth"},"terms":[{"field":"payee","value":"Maple Market"}],"text":"apples"},"schema":2}""",
            CanonicalJson.write(view.json))
    }

    @Test fun canonicalBytesSortKeysByCodePointAndKeepSlashesAndIntegers() {
        val json = JSONObject().put("b", 1).put("a", JSONObject().put("z", "a/b").put("Z", 7240L)).put("é", JSONArray().put(1.0).put("\u0001"))
        assertEquals("""{"a":{"Z":7240,"z":"a/b"},"b":1,"é":[1,"\u0001"]}""", CanonicalJson.write(json))
    }

    @Test fun everyFilterAndOrderWritesAsTheContractSays() {
        val state = SavedViews.State(account = "checking", search = "rent", status = "notReconciled", flag = "__any", category = "food",
            preset = "custom", from = "2026-11-01", through = "2026-11-30", minimum = 7240, maximum = 10000, order = "amount")
        val json = SavedViews.viewOf(scope, "All of it", state, id = "v2", names = mapOf("food" to "Groceries")).json
        assertEquals(2, json.getInt("schema"))
        assertTrue("no predicates, so an earlier build can't rewrite it", !json.has("predicates"))
        assertEquals("checking", json.getString("account"))
        assertEquals("""{"desc":false,"key":"amount"}""", CanonicalJson.write(json.getJSONObject("order")))
        assertEquals("""{"dates":{"from":"2026-11-01","preset":"custom","to":"2026-11-30"},"terms":[""" +
            """{"field":"status","value":"unreconciled"},{"field":"flag","value":"any"},{"field":"category","id":"food","value":"Groceries"},""" +
            """{"field":"amount","op":">=","value":7240},{"field":"amount","op":"<=","value":10000}],"text":"rent"}""", CanonicalJson.write(json.getJSONObject("query")))
        // And back: the same filters.
        val back = SavedViews.stateOf(SavedViews.View("v2", "All of it", json), today)
        assertEquals(state.copy(), back.copy(terms = ""))
        assertEquals("", back.terms)
    }

    /**
     * A view of an older schema (schema 1, from test builds of 17 Dec 2026) can't be read: listed,
     * never renamed, kept as found while another view is saved; its repair writes schema 2 with its
     * account and no filters, and nothing of schema 1's.
     */
    @Test fun anOlderSchemaIsUnreadableAndItsRepairWritesSchemaTwo() {
        val store = MemoryStore()
        val older = JSONObject("""{"account":"checking","budget":"b1","category":{"id":"food"},"dates":{"preset":"thisMonth"},"id":"s1","name":"Big groceries",
            "order":"oldest","predicates":{"flag":"","minimum":7240,"search":"","status":""},"schema":1}""")
        store.put(scope.key, CanonicalJson.write(JSONObject().put("version", 1).put("views", JSONArray().put(older))))
        val view = SavedViews.load(store, scope).single()
        assertTrue(!SavedViews.newer(view))
        assertEquals(listOf(SavedViews.Problem.UNREADABLE), SavedViews.problems(view, budget))
        assertNull(SavedViews.queryOf(view))
        SavedViews.rename(store, scope, "s1", "Renamed")
        SavedViews.save(store, scope, "Another", SavedViews.State(search = "apples"))
        assertEquals(CanonicalJson.write(older), CanonicalJson.write(SavedViews.load(store, scope).first { it.id == "s1" }.json))
        val repaired = SavedViews.withoutProblems(view, budget)
        assertEquals("""{"account":"checking","budget":"b1","id":"s1","name":"Big groceries","order":{"desc":true,"key":"date"},"query":{"terms":[],"text":""},"schema":2}""",
            CanonicalJson.write(repaired.json))
        assertEquals(emptyList<SavedViews.Problem>(), SavedViews.problems(repaired, budget))
    }

    /**
     * Fields this version doesn't know outside the query (the view's own, its order's) are kept as
     * found when it's edited. Inside the query (the query's own, its dates', a chip's) they make it a
     * newer UrBudget's (register contract section 4): never edited, its bytes kept.
     */
    @Test fun unknownFieldsAreKeptAtEveryLevel() {
        val store = MemoryStore()
        val desktop = JSONObject("""{"account":"","budget":"b1","color":"teal","id":"v9","name":"Desk","order":{"desc":true,"key":"date","nulls":"last"},
            "query":{"dates":{"preset":"last3"},"terms":[{"field":"payee","value":"Maple Market","exact":true},
            {"field":"memo","value":"apples"}],"text":"x"},"schema":2}""")
        store.put(scope.key, CanonicalJson.write(JSONObject().put("version", 1).put("views", JSONArray().put(desktop))))
        val view = SavedViews.load(store, scope).single()
        assertEquals(emptyList<SavedViews.Problem>(), SavedViews.problems(view, budget))
        val state = SavedViews.stateOf(view, today)
        val written = SavedViews.update(store, scope, "v9", state.copy(search = "y"))!!.json
        assertEquals("teal", written.getString("color"))
        assertEquals("last", written.getJSONObject("order").getString("nulls"))
        assertEquals("y", written.getJSONObject("query").getString("text"))
        val terms = written.getJSONObject("query").getJSONArray("terms").toString()
        assertTrue(terms, terms.contains(""""exact":true""") && terms.contains(""""value":"apples""""))
        // The same view with query fields a later desktop added: a newer UrBudget's, left as stored.
        for ((where, change) in listOf<Pair<String, (JSONObject) -> Unit>>(
            "mode" to { it.getJSONObject("query").put("mode", "any") },
            "dates.tz" to { it.getJSONObject("query").getJSONObject("dates").put("tz", "local") },
            "chip source" to { it.getJSONObject("query").getJSONArray("terms").getJSONObject(0).put("source", "chip") },
            "chip weight" to { it.getJSONObject("query").getJSONArray("terms").getJSONObject(1).put("weight", 2) },
        )) {
            val later = JSONObject(desktop.toString()).also(change)
            val laterStore = MemoryStore()
            laterStore.put(scope.key, CanonicalJson.write(JSONObject().put("version", 1).put("views", JSONArray().put(later))))
            val listed = SavedViews.load(laterStore, scope).single()
            assertEquals(where, listOf(SavedViews.Problem.NEWER), SavedViews.problems(listed, budget))
            assertNull(where, SavedViews.update(laterStore, scope, "v9", SavedViews.stateOf(listed, today).copy(search = "y")))
            assertEquals(where, CanonicalJson.write(later), CanonicalJson.write(SavedViews.load(laterStore, scope).single().json))
        }
    }

    /** An order the phone doesn't sort by opens newest first and goes back unchanged. */
    @Test fun aDesktopOrderOpensNewestAndIsWrittenBackUnchanged() {
        val view = SavedViews.View("v3", "By account", JSONObject("""{"account":"","budget":"b1","id":"v3","name":"By account","order":{"desc":false,"key":"account"},"query":{"terms":[],"text":""},"schema":2}"""))
        val state = SavedViews.stateOf(view, today)
        assertEquals("newest", state.order)
        val again = SavedViews.viewOf(scope, "By account", state, id = "v3", old = view.json)
        assertEquals("""{"desc":false,"key":"account"}""", CanonicalJson.write(again.json.getJSONObject("order")))
    }

    /** A schema this version doesn't know: listed, saying a newer UrBudget saved it, and never repaired or overwritten. */
    @Test fun aNewerSchemaIsListedWithNoRepair() {
        val store = MemoryStore()
        val newer = JSONObject("""{"account":"","budget":"b1","id":"v5","name":"From the future","query":{"text":"a","terms":[]},"schema":3,"lens":{"x":1}}""")
        store.put(scope.key, CanonicalJson.write(JSONObject().put("version", 1).put("views", JSONArray().put(newer))))
        val view = SavedViews.load(store, scope).single()
        assertTrue(SavedViews.newer(view))
        assertEquals(listOf(SavedViews.Problem.NEWER), SavedViews.problems(view, budget))
        assertEquals(view, SavedViews.withoutProblems(view, budget))
        assertNull("Update refuses it", SavedViews.update(store, scope, "v5", SavedViews.State(search = "b")))
        SavedViews.save(store, scope, "Mine", SavedViews.State(search = "c"))
        assertEquals(CanonicalJson.write(newer), CanonicalJson.write(SavedViews.load(store, scope).first { it.id == "v5" }.json))
    }

    /**
     * A view a later build saved with query fields or a chip kind this one doesn't know (the shared
     * matcher refuses them: `deny_unknown_fields`) is a newer UrBudget's at every level of its query: listed with the
     * newer line, no repair, never sent (no query, no carried chip), never updated or renamed, and its
     * bytes kept while the list changes. The register keeps working: other views open, Save works.
     */
    @Test fun queryFieldsALaterBuildAddedMakeItANewerView() {
        val base = JSONObject("""{"account":"","budget":"b1","id":"v8","name":"Later","order":{"desc":true,"key":"date"},
            "query":{"terms":[{"field":"memo","value":"rent"},{"field":"category","id":"food","value":"Groceries","subcategory":{"mode":"none"}},
            {"field":"amount","op":">","value":5420,"scope":"split"}],"text":"rent","dates":{"preset":"custom","from":"2026-11-01","to":"2026-11-30"}},"schema":2}""")
        fun later(change: (JSONObject) -> Unit) = SavedViews.View("v8", "Later", JSONObject(base.toString()).also(change))
        assertTrue("every key this version reads", !SavedViews.newer(later { }) && SavedViews.problems(later { }, budget).isEmpty())
        val unknowns = mapOf<String, (JSONObject) -> Unit>(
            "the query's own" to { it.getJSONObject("query").put("mode", "all") },
            "a chip's" to { it.getJSONObject("query").getJSONArray("terms").getJSONObject(0).put("weight", 2) },
            "an amount chip's" to { it.getJSONObject("query").getJSONArray("terms").getJSONObject(2).put("currency", "USD") },
            "the dates'" to { it.getJSONObject("query").getJSONObject("dates").put("zone", "UTC") },
            "a choice of lines'" to { it.getJSONObject("query").getJSONArray("terms").getJSONObject(1).getJSONObject("subcategory").put("depth", 1) },
            "a chip kind" to { it.getJSONObject("query").getJSONArray("terms").put(JSONObject("""{"field":"mood","value":"happy"}""")) },
        )
        for ((where, change) in unknowns) {
            val view = later(change)
            assertTrue(where, SavedViews.newer(view))
            assertEquals(where, listOf(SavedViews.Problem.NEWER), SavedViews.problems(view, budget))
            assertNull(where, SavedViews.queryOf(view))
            assertEquals(where, view, SavedViews.withoutProblems(view, budget))
            assertTrue(where, SavedViews.stateOf(view, today).terms.isEmpty())
            assertTrue(where, !SavedViews.opensAsSaved(view, budget))
        }
        // Through the list: never updated or renamed, its bytes kept while another view is saved; this version's own still saves and opens.
        val store = MemoryStore()
        val stored = later(unknowns.getValue("a chip's")).json
        store.put(scope.key, CanonicalJson.write(JSONObject().put("version", 1).put("views", JSONArray().put(stored))))
        assertNull(SavedViews.update(store, scope, "v8", SavedViews.State(search = "b")))
        SavedViews.rename(store, scope, "v8", "Renamed")
        val mine = SavedViews.save(store, scope, "Mine", SavedViews.State(search = "apples"))
        val listed = SavedViews.load(store, scope)
        assertEquals(CanonicalJson.write(stored), CanonicalJson.write(listed.first { it.id == "v8" }.json))
        assertTrue(SavedViews.opensAsSaved(listed.first { it.id == mine.id }, budget))
        assertEquals("apples", SavedViews.stateOf(listed.first { it.id == mine.id }, today).search)
    }

    /**
     * Remove them and open, on a view with a chip of a known kind whose value this version can't read
     * (one the matcher doesn't take), leaves that chip out, so the register's query is one the
     * matcher reads. (A chip of an unknown kind is a newer UrBudget's view: no repair.)
     */
    @Test fun openingAnywayLeavesOutAChipThisVersionCantRead() {
        for (odd in listOf("""{"field":"status","value":"pending"}""", """{"field":"kind","value":"refund"}""",
            """{"field":"approval","value":"maybe"}""", """{"field":"memo"}""", """{"field":"amount","op":">","value":100,"scope":"line"}""")) {
            val view = SavedViews.View("v9", "Odd", JSONObject("""{"account":"","budget":"b1","id":"v9","name":"Odd","order":{"desc":true,"key":"date"},
                "query":{"terms":[$odd,{"field":"payee","value":"Vet"}],"text":"x"},"schema":2}"""))
            assertTrue(odd, !SavedViews.newer(view))
            assertEquals(odd, listOf(SavedViews.Problem.UNREADABLE), SavedViews.problems(view, budget))
            val opened = SavedViews.withoutProblems(view, budget)
            assertEquals(odd, """[{"field":"payee","value":"Vet"}]""", opened.json.getJSONObject("query").getJSONArray("terms").toString())
            assertEquals(odd, emptyList<SavedViews.Problem>(), SavedViews.problems(opened, budget))
            assertTrue(odd, RegisterQueries.known(RegisterQueries.live(SavedViews.stateOf(opened, today))))
        }
    }

    /** Search's choice of a view that can't open as saved is handed to the register as one to ask about, for that budget only, once. */
    @Test fun searchHandsAViewToAskAbout() {
        SavedViews.handAsking("b1", "v8")
        assertNull(SavedViews.takeAsking("b2"))
        SavedViews.handAsking("b1", "v8")
        assertEquals("v8", SavedViews.takeAsking("b1"))
        assertNull(SavedViews.takeAsking("b1"))
        val gone = SavedViews.View("v6", "Gone", JSONObject("""{"account":"closed","budget":"b1","id":"v6","name":"Gone","order":{"desc":true,"key":"date"},
            "query":{"terms":[],"text":""},"schema":2}"""))
        assertTrue(!SavedViews.opensAsSaved(gone, budget))
    }

    /**
     * Repair is offered for problems this version understands: a deleted account or category. A chip
     * of a kind this version doesn't know is a newer UrBudget's view (register contract section 4):
     * no repair, never sent, never rewritten without it.
     */
    @Test fun repairIsOnlyForProblemsItUnderstands() {
        val gone = SavedViews.View("v6", "Gone", JSONObject("""{"account":"closed","budget":"b1","id":"v6","name":"Gone","order":{"desc":true,"key":"date"},
            "query":{"terms":[{"field":"category","id":"pets","value":"Pets"},{"field":"payee","value":"Vet"}],"text":""},"schema":2}"""))
        assertEquals(listOf(SavedViews.Problem.ACCOUNT, SavedViews.Problem.CATEGORY), SavedViews.problems(gone, budget))
        val repaired = SavedViews.withoutProblems(gone, budget)
        assertEquals("", repaired.json.getString("account"))
        assertEquals("""[{"field":"payee","value":"Vet"}]""", repaired.json.getJSONObject("query").getJSONArray("terms").toString())
        val strange = SavedViews.View("v7", "Strange", JSONObject("""{"account":"","budget":"b1","id":"v7","name":"Strange","order":{"desc":true,"key":"date"},
            "query":{"terms":[{"field":"mood","value":"happy"}],"text":""},"schema":2}"""))
        assertEquals(listOf(SavedViews.Problem.NEWER), SavedViews.problems(strange, budget))
        assertTrue(SavedViews.newer(strange))
        assertEquals(strange, SavedViews.withoutProblems(strange, budget))
        assertTrue(!SavedViews.opensAsSaved(strange, budget))
    }
}
