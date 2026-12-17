package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/** The examples the engine, desktop and iOS read too (shared/fixtures/subcategories*.json, Request 35). */
class SubcategoriesTest {
    private fun resource(name: String) = javaClass.classLoader!!.getResourceAsStream(name)!!.bufferedReader().use { it.readText() }
    private val fixture = JSONObject(resource("subcategories.json"))
    private val expected = JSONObject(resource("subcategories-expected.json"))
    private val lines get() = fixture.getJSONObject("lines").getJSONObject("budget")

    private fun JSONArray.objectsIn() = (0 until length()).map { getJSONObject(it) }

    @Test fun namesCompareAsTheEngineDoes() {
        val names = fixture.getJSONArray("names")
        val keys = expected.getJSONArray("nameKeys")
        assertEquals(keys.length(), names.length())
        for (i in 0 until names.length()) assertEquals(names.getString(i), keys.getString(i), subcategoryNameKey(names.getString(i)))
    }

    @Test fun storedChoicesReadAsTheFixtureExpects() {
        val budget = lines
        val index = SubcategoryIndex.of(budget)
        assertSame("indexed once per revision", index, SubcategoryIndex.of(budget))
        val transactions = budget.getJSONArray("transactions").objectsIn().associateBy { it.getString("id") }
        val results = expected.getJSONObject("lines")
        for (want in results.getJSONArray("resolutions").objectsIn()) {
            val t = transactions.getValue(want.getString("transaction"))
            val line = t.getJSONArray("splits").getJSONObject(want.getInt("line"))
            assertEquals(want.toString(), want.getBoolean("eligible"), index.eligible(t, line))
            when (val got = index.resolve(t, line)) {
                SubcategoryResolution.Plain -> assertEquals(want.toString(), "plain", want.getString("resolution"))
                is SubcategoryResolution.Valid -> {
                    assertEquals(want.toString(), "valid", want.getString("resolution"))
                    assertEquals(want.getString("subcategoryId"), got.subcategory.id)
                    assertEquals(want.getBoolean("archived"), got.subcategory.archived)
                    assertEquals(want.getJSONArray("path").toString(), JSONArray(index.path(got.subcategory)).toString())
                }
                is SubcategoryResolution.Unavailable -> {
                    assertEquals(want.toString(), "unavailable", want.getString("resolution"))
                    assertEquals(want.getString("reason"), got.reason.name.replaceFirstChar { it.lowercase() })
                }
            }
        }
        for (want in results.getJSONArray("categories").objectsIn()) {
            val category = want.getString("categoryId")
            assertEquals(category, want.getBoolean("canHaveChildren"), index.canHaveChildren(category))
            val children = index.children(category)
            val wanted = want.getJSONArray("children").objectsIn()
            assertEquals(category, wanted.map { it.getString("id") }, children.map { it.id })
            for ((s, w) in children.zip(wanted)) {
                assertEquals(w.getString("name"), s.name)
                assertEquals(w.getBoolean("archived"), s.archived)
                assertEquals(s.id, w.getInt("ordinal"), index.ordinal(s))
                assertEquals(w.getJSONArray("path").toString(), JSONArray(index.path(s)).toString())
            }
        }
        for (want in results.getJSONArray("defaults").objectsIn()) {
            val record = budget.getJSONArray(want.getString("list")).objectsIn().first { it.getString("id") == want.getString("id") }
            when (val got = index.resolveDefault(record)) {
                is SubcategoryResolution.Valid -> assertEquals(want.getString("subcategoryId"), got.subcategory.id)
                is SubcategoryResolution.Unavailable -> assertEquals(want.getString("reason"), got.reason.name.replaceFirstChar { it.lowercase() })
                else -> fail(want.toString())
            }
        }
        assertEquals("sc-snacks-a", index.named("dining", " SNACKS")?.id)
    }

    @Test fun aBudgetWithoutAnyReadsAsBefore() {
        val legacy = JSONObject(lines.toString()).apply { remove("subcategories") }
        val index = SubcategoryIndex(legacy)
        assertTrue(index.list.isEmpty())
        val line = JSONObject().put("categoryId", "food").put("amount", -100)
        assertSame(SubcategoryResolution.Plain, index.resolve(JSONObject().put("accountId", "cash"), line))
    }

    @Test fun choicesAndUnknownFieldsTravelThroughPatches() {
        val before = lines
        val list = JSONArray(before.getJSONArray("subcategories").toString())
            .put(JSONObject().put("id", "sc-new").put("categoryId", "food").put("name", "New"))
        val row = JSONObject(before.getJSONArray("transactions").getJSONObject(2).toString())
        row.getJSONArray("splits").getJSONObject(0).put("subcategoryId", "sc-groceries")
        val patch = JSONObject()
            .put("transactions", JSONObject().put("upsert", JSONArray().put(row)).put("delete", JSONArray()))
            .put("extras", JSONObject().put("set", JSONObject().put("subcategories", list)).put("delete", JSONArray()))
        val after = applyBudgetPatch(before, patch)
        val index = SubcategoryIndex(after)
        assertEquals("New", index.get("sc-new")?.name)
        val t = after.getJSONArray("transactions").getJSONObject(2)
        assertEquals("sc-groceries", (index.resolve(t, t.getJSONArray("splits").getJSONObject(0)) as SubcategoryResolution.Valid).subcategory.id)
        assertTrue(after.toString().contains("futureDefinitionField"))
        assertTrue(after.toString().contains("futureLineField"))
    }
}
