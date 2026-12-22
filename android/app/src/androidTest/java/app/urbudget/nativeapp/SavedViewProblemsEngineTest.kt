package app.urbudget.nativeapp

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The phone's own saved-view rule ([SavedViews.problems], answered at once as the views list draws)
 * gives the engine's answer (`saved_view_problems`, search/views.rs), which the iPhone and the desktop
 * use: every kind of problem, each way a view or a chip can't be read, and the views that open as
 * saved, on a budget with an archived child and a child of another category.
 */
@RunWith(AndroidJUnit4::class)
class SavedViewProblemsEngineTest {
    @Test fun androidsAnswerIsTheEnginesForEveryKindOfProblem() {
        // Subcategories need schema 3.
        val budget = ServiceTestRuntime.fixture().put("schemaVersion", 3).put("subcategories", JSONArray("""[
            {"id":"sc-coffee","categoryId":"food","name":"Coffee","archived":true},{"id":"sc-market","categoryId":"food","name":"Market"},
            {"id":"sc-power","categoryId":"utilities","name":"Power"}]"""))
        val id = ServiceTestRuntime.call("create_budget", JSONObject().put("budget", budget).put("localOnly", true)) as String
        ServiceTestRuntime.call("library_open", JSONObject().put("id", id))
        val held = (ServiceTestRuntime.call("saved_budget") as JSONObject).getJSONObject("budget")
        val views = cases.mapIndexed { i, (_, view) -> view.put("id", "v$i") }
        val answers = (ServiceTestRuntime.call("saved_view_problems", JSONObject().put("views", JSONArray(views))) as JSONObject).getJSONArray("views")
        assertEquals(cases.size, answers.length())
        cases.forEachIndexed { i, (what, view) ->
            val answer = answers.getJSONObject(i)
            assertEquals(what, "v$i", answer.getString("id"))
            val engine = answer.getJSONArray("problems").let { list -> (0 until list.length()).map { list.getString(it) } }
            val android = SavedViews.problems(SavedViews.View("v$i", what, view), held).map { it.name.lowercase() }
            assertEquals(what, engine, android)
        }
    }

    /** A stored view from pieces of JSON text; a null [query] or [account] leaves that key out. */
    private fun view(terms: String = "[]", account: String? = "\"\"", query: String? = """{"text":"","terms":$terms}""",
        order: String = """{"key":"date","desc":true}""", schema: String = "2"): JSONObject {
        val keys = listOfNotNull(""""schema":$schema""", query?.let { """"query":$it""" }, """"order":$order""", account?.let { """"account":$it""" })
        return JSONObject(keys.joinToString(",", "{", "}"))
    }
    private fun chip(text: String) = view(terms = "[$text]")

    private val cases: List<Pair<String, JSONObject>> = listOf(
        // Opens as saved.
        "nothing in it" to view(),
        "no account key" to view(account = null),
        "a known account and category" to view(account = "\"card\"", terms = """[{"field":"category","value":"Food","id":"food"},{"field":"account","value":"Checking","id":"checking"}]"""),
        "Unassigned" to chip("""{"field":"category","value":"Unassigned","id":"__rta"}"""),
        "lines with no account" to chip("""{"field":"account","value":"","id":"__no_account"}"""),
        "an empty category id" to chip("""{"field":"category","value":"Food","id":""}"""),
        "an empty account id" to chip("""{"field":"account","value":"Card","id":""}"""),
        "a null id" to chip("""{"field":"category","value":"Food","id":null}"""),
        "an archived child" to chip("""{"field":"category","value":"Food","id":"food","subcategory":{"mode":"id","id":"sc-coffee"}}"""),
        "plain lines" to chip("""{"field":"category","value":"Food","id":"food","subcategory":{"mode":"none"}}"""),
        "plain lines with an id" to chip("""{"field":"category","value":"Food","id":"food","subcategory":{"mode":"none","id":"sc-market"}}"""),
        "a null choice" to chip("""{"field":"category","value":"Food","id":"food","subcategory":null}"""),
        "custom days" to view(query = """{"text":"","terms":[],"dates":{"preset":"custom","from":"2026-12-01"}}"""),
        "every readable kind" to view(terms = """[{"field":"text","value":"x"},{"field":"payee","value":"Vet","exact":true},{"field":"memo","value":"m"},
            {"field":"amount","op":">","value":100,"scope":"split"},{"field":"flag","value":"red"},{"field":"status","value":"unreconciled"},
            {"field":"approval","value":"needed"},{"field":"categorization","value":"needed"},{"field":"kind","value":"transfer","scope":"receipt"}]"""),
        // A newer UrBudget's.
        "a newer schema" to view(schema = "3", query = """{"anything":1}"""),
        "a query key" to view(query = """{"text":"","terms":[],"mood":"happy"}"""),
        "a dates key" to view(query = """{"text":"","terms":[],"dates":{"preset":"last3","zone":"UTC"}}"""),
        "a chip kind" to chip("""{"field":"mood","value":"happy"}"""),
        "a chip key" to chip("""{"field":"payee","value":"Vet","fuzzy":true}"""),
        "a choice key" to chip("""{"field":"category","value":"Food","id":"food","subcategory":{"mode":"id","id":"sc-market","depth":2}}"""),
        // Can't be read as a whole.
        "an older schema" to view(schema = "1"),
        "a schema as text" to view(schema = "\"2\""),
        "no schema" to JSONObject("""{"account":"","query":{"text":"","terms":[]},"order":{"key":"date","desc":true}}"""),
        "no query" to view(query = null),
        "a query that isn't an object" to view(query = "[]"),
        "no text" to view(query = """{"terms":[]}"""),
        "text that isn't text" to view(query = """{"text":5,"terms":[]}"""),
        "no chips" to view(query = """{"text":""}"""),
        "chips that aren't a list" to view(query = """{"text":"","terms":{}}"""),
        "a preset it doesn't know" to view(query = """{"text":"","terms":[],"dates":{"preset":"fortnight"}}"""),
        "null dates" to view(query = """{"text":"","terms":[],"dates":null}"""),
        "a day that isn't text" to view(query = """{"text":"","terms":[],"dates":{"preset":"last3","from":5}}"""),
        "a null day" to view(query = """{"text":"","terms":[],"dates":{"preset":"custom","to":null}}"""),
        "an order that isn't an object" to view(order = "\"newest\""),
        "an order without desc" to view(order = """{"key":"date"}"""),
        "desc that isn't yes or no" to view(order = """{"key":"date","desc":"yes"}"""),
        "an account that isn't text" to view(account = "5"),
        "a null account" to view(account = "null"),
        // Gone from the budget.
        "the view's account" to view(account = "\"gone\""),
        "an account chip" to chip("""{"field":"account","value":"Gone","id":"gone"}"""),
        "a category" to chip("""{"field":"category","value":"Pets","id":"pets"}"""),
        "a gone category's choice" to chip("""{"field":"category","value":"Pets","id":"pets","subcategory":{"mode":"id","id":"sc-market"}}"""),
        "a child" to chip("""{"field":"category","value":"Food","id":"food","subcategory":{"mode":"id","id":"sc-gone"}}"""),
        "another category's child" to chip("""{"field":"category","value":"Food","id":"food","subcategory":{"mode":"id","id":"sc-power"}}"""),
        "a child named like plain lines" to chip("""{"field":"category","value":"Food","id":"food","subcategory":{"mode":"id","id":"__plain"}}"""),
        // A chip it can't read.
        "a status it doesn't know" to chip("""{"field":"status","value":"pending"}"""),
        "a kind it doesn't know" to chip("""{"field":"kind","value":"refund"}"""),
        "approval other than needed" to chip("""{"field":"approval","value":"maybe"}"""),
        "categorization other than needed" to chip("""{"field":"categorization","value":"yes"}"""),
        "a memo with no value" to chip("""{"field":"memo"}"""),
        "an operator it doesn't know" to chip("""{"field":"amount","op":"~","value":100}"""),
        "a fractional amount" to chip("""{"field":"amount","op":">=","value":10.5}"""),
        "an amount as text" to chip("""{"field":"amount","op":">=","value":"100"}"""),
        "a scope it doesn't know" to chip("""{"field":"amount","op":">","value":100,"scope":"line"}"""),
        "exact that isn't yes or no" to chip("""{"field":"payee","value":"Vet","exact":"yes"}"""),
        "a category name that isn't text" to chip("""{"field":"category","value":5,"id":"food"}"""),
        "an account id that isn't text" to chip("""{"field":"account","value":"Card","id":5}"""),
        "a detail that isn't text" to chip("""{"field":"category","value":"Food","id":"food","detail":5}"""),
        "a chip that isn't an object" to chip("\"food\""),
        "a chip with no field" to chip("""{"value":"x"}"""),
        "a choice it doesn't know" to chip("""{"field":"category","value":"Food","id":"food","subcategory":{"mode":"all"}}"""),
        "a child with no id" to chip("""{"field":"category","value":"Food","id":"food","subcategory":{"mode":"id"}}"""),
        "a blank child" to chip("""{"field":"category","value":"Food","id":"food","subcategory":{"mode":"id","id":" "}}"""),
        "a choice as text" to chip("""{"field":"category","value":"Food","id":"food","subcategory":"sc-market"}"""),
        "a gone category with a choice it can't read" to chip("""{"field":"category","value":"Pets","id":"pets","subcategory":"x"}"""),
        "lines on Unassigned" to chip("""{"field":"category","value":"Unassigned","id":"__rta","subcategory":{"mode":"none"}}"""),
        "lines beside an empty id" to chip("""{"field":"category","value":"Food","id":"","subcategory":{"mode":"none"}}"""),
        "lines with no id" to chip("""{"field":"category","value":"Food","subcategory":{"mode":"none"}}"""),
        // Several at once, in the engine's order.
        "everything at once" to view(account = "\"gone\"", terms = """[{"field":"status","value":"pending"},
            {"field":"category","value":"Food","id":"food","subcategory":{"mode":"id","id":"sc-gone"}},
            {"field":"category","value":"Pets","id":"pets"},{"field":"account","value":"Gone","id":"gone"}]"""),
    )
}
