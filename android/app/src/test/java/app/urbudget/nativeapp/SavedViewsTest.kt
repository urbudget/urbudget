package app.urbudget.nativeapp

import kotlinx.coroutines.launch
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDate

/** Saved transaction views (SavedViews, F07): what's kept, where, and what opening one gives. Synthetic budgets only. */
class SavedViewsTest {
    @org.junit.Before fun presets() = EnginePresets.install()

    @Test fun repairingACarriedChipKeepsThePrimaryCategory() {
        val state = SavedViews.State(category = "food", terms =
            """[{"field":"category","id":"hidden","value":"Old hobby","subcategory":{"mode":"id","id":"gone"}}]""")
        val view = SavedViews.viewOf(local, "Two filters", state)
        val repaired = SavedViews.stateOf(SavedViews.withoutProblems(view, budget()))
        assertEquals("food", repaired.category)
        assertEquals(0, repaired.carried().length())
    }

    /** A preferences file in memory; a second one over the same map is the app started again. */
    private class MemoryStore(val map: MutableMap<String, String> = linkedMapOf()) : SavedViews.Store {
        override fun get(key: String) = map[key]
        override fun put(key: String, value: String?) { if (value == null) map.remove(key) else map[key] = value }
        override fun keys() = map.keys.toSet()
    }
    private val local = SavedViews.Scope("local", "budget-a")
    private val december = LocalDate.of(2026, 12, 15)
    private val january = LocalDate.of(2027, 1, 15)

    private fun budget() = JSONObject("""{"accounts":[
        {"id":"checking","name":"Everyday","kind":"cash"},{"id":"card","name":"Credit card","kind":"credit"},{"id":"old","name":"Closed","kind":"cash","archived":true}],
        "categories":[{"id":"food","name":"Groceries"},{"id":"hidden","name":"Old hobby","hidden":true}],
        "subcategories":[{"id":"sc-coffee","categoryId":"food","name":"Coffee","archived":true}],
        "transactions":[
        {"id":"dec-market","date":"2026-12-05","accountId":"card","amount":-1000,"payee":"Market","status":"uncleared","splits":[{"amount":-1000,"categoryId":"food"}]},
        {"id":"dec-cafe","date":"2026-12-10","accountId":"card","amount":-500,"payee":"Cafe","status":"reconciled","splits":[{"amount":-500,"categoryId":"food"}]},
        {"id":"jan-market","date":"2027-01-05","accountId":"card","amount":-2000,"payee":"Market","status":"cleared","splits":[{"amount":-2000,"categoryId":"food"}]},
        {"id":"jan-payment","date":"2027-01-07","accountId":"checking","transferAccountId":"card","amount":-5000,"payee":"Payment","status":"cleared","transferStatus":"uncleared","splits":[]}]}""")

    private fun unreconciledCardThisMonth(today: LocalDate): SavedViews.State {
        val (from, through) = SavedViews.range("thisMonth", today)
        return SavedViews.State(account = "card", status = "notReconciled", preset = "thisMonth", from = from, through = through)
    }

    @Test fun unreconciledOnMyCardThisMonthSavedInDecemberOpensOnJanuaryWithTheCardsSideOfAPayment() = runTest {
        val store = MemoryStore()
        val index = RegisterIndex.build(budget())
        val shown = unreconciledCardThisMonth(december)
        val saved = SavedViews.save(store, local, " Unreconciled on my card this month ", shown)
        assertEquals("Unreconciled on my card this month", saved.name)
        // The rule, never December's dates or what they matched (schema 2 keeps it in the query, Request 57).
        assertEquals("thisMonth", saved.json.getJSONObject("query").getJSONObject("dates").getString("preset"))
        assertFalse(saved.json.toString().contains("2026-12"))
        assertFalse(saved.json.toString().contains("dec-market"))

        // The app started again in January.
        val restarted = MemoryStore(store.map)
        val view = SavedViews.load(restarted, local).single()
        val opened = SavedViews.stateOf(view, january)
        assertEquals("2027-01-01" to "2027-01-31", opened.from to opened.through)
        assertEquals("card" to "notReconciled", opened.account to opened.status)
        // The payment from checking, from the card's side: money in.
        assertEquals(5000L, index.entry("jan-payment")!!.amountFor("card"))
        assertTrue(SavedViews.shows(view, opened))
    }

    @Test fun aFixedDecemberRangeStaysFixedAndNoPresetIsGuessedFromDates() {
        val store = MemoryStore()
        val view = SavedViews.save(store, local, "December", SavedViews.State(account = "card", preset = "custom", from = "2026-12-01", through = "2026-12-31"))
        assertEquals("custom", view.json.getJSONObject("query").getJSONObject("dates").getString("preset"))
        val opened = SavedViews.stateOf(SavedViews.load(store, local).single(), LocalDate.of(2027, 6, 1))
        assertEquals(Triple("custom", "2026-12-01", "2026-12-31"), Triple(opened.preset, opened.from, opened.through))
        val open = SavedViews.stateOf(SavedViews.viewOf(local, "From", SavedViews.State(preset = "custom", from = "2026-12-01")), january)
        assertEquals("2026-12-01" to "", open.from to open.through)
    }

    /** The days are the engine's (`date_presets`): what the app does is ask for a day once and read the reply. */
    @Test fun presetsAreTheEnginesDaysAskedOncePerDay() {
        val asked = mutableListOf<String>()
        DatePresets.forget()
        DatePresets.ask = { day ->
            asked += day
            JSONObject("""{"presets":[{"preset":"last3","from":"2027-04-01","to":"2027-06-30","fromMonth":"2027-04","toMonth":"2027-06"},
                {"preset":"all","from":null,"to":null,"fromMonth":null,"toMonth":null}]}""")
        }
        val june = LocalDate.of(2027, 6, 10)
        assertEquals("2027-04-01" to "2027-06-30", SavedViews.range("last3", june))
        assertEquals("2027-04-01" to "2027-06-30", SavedViews.range("last3", june))
        assertEquals(listOf("2027-06-10"), asked)
        // All dates and a custom range have no days of their own, and a preset the reply lacks has none either.
        assertEquals("" to "", SavedViews.range("all", june))
        assertEquals("" to "", SavedViews.range("custom", june))
        assertEquals("" to "", SavedViews.range("last6", june))
        // While the engine can't answer, no preset narrows the register.
        DatePresets.forget()
        DatePresets.ask = { error("not started") }
        assertEquals("" to "", SavedViews.range("last3", june))
        EnginePresets.install()
        assertTrue(SavedViews.relative("last6"))
        assertFalse(SavedViews.relative("custom"))
        assertFalse(SavedViews.relative("all"))
    }

    @Test fun keepsTheOrderAndTypedAmountsAndRenamingFollowsIds() {
        val store = MemoryStore()
        val state = SavedViews.State(category = "food", flag = "__any", minimum = 2500, maximum = null, search = "market", order = "amount")
        val view = SavedViews.save(store, local, "Big groceries", state)
        // Schema 2 (Request 57): the typed minimum is an inclusive amount chip, and no maximum is written.
        val terms = CanonicalJson.write(view.json.getJSONObject("query").getJSONArray("terms"))
        assertTrue(terms, terms.contains("""{"field":"amount","op":">=","value":2500}"""))
        assertFalse(terms, terms.contains(""""op":"<=""""))
        val opened = SavedViews.stateOf(SavedViews.load(store, local).single(), january)
        assertEquals(state.copy(from = "", through = ""), opened)
        SavedViews.rename(store, local, view.id, "Large shops")
        assertEquals(listOf(view.id to "Large shops"), SavedViews.load(store, local).map { it.id to it.name })
        // The budget's names change; the ids the view keeps don't, so nothing needs repair.
        val renamed = budget().also {
            it.getJSONArray("categories").getJSONObject(0).put("name", "Food at home")
            it.getJSONArray("accounts").getJSONObject(1).put("name", "Travel card")
        }
        assertTrue(SavedViews.problems(SavedViews.viewOf(local, "Card food", state.copy(account = "card")), renamed).isEmpty())
        // Sorted another way, it no longer shows the view; Update keeps the new order.
        assertFalse(SavedViews.shows(SavedViews.load(store, local).single(), opened.copy(order = "payee")))
        SavedViews.update(store, local, view.id, opened.copy(order = "payee"))
        assertEquals("payee", SavedViews.load(store, local).single().json.getJSONObject("order").getString("key"))
        assertEquals("Large shops", SavedViews.load(store, local).single().name)
    }

    @Test fun asksForRepairWhenAnAccountIsRemovedButNotForClosedOrHiddenOnes() {
        val store = MemoryStore()
        val view = SavedViews.save(store, local, "Card", SavedViews.State(account = "card", status = "notReconciled"))
        assertTrue(SavedViews.problems(SavedViews.viewOf(local, "Closed", SavedViews.State(account = "old", category = "hidden")), budget()).isEmpty())
        val withoutCard = budget().also { b ->
            val accounts = b.getJSONArray("accounts")
            accounts.remove((0 until accounts.length()).first { accounts.getJSONObject(it).getString("id") == "card" })
        }
        assertEquals(listOf(SavedViews.Problem.ACCOUNT), SavedViews.problems(view, withoutCard))
        val repaired = SavedViews.withoutProblems(view, withoutCard)
        assertEquals("", repaired.json.getString("account"))
        assertEquals("notReconciled", SavedViews.stateOf(repaired).status)
        assertEquals(view.id, repaired.id)
        SavedViews.replace(store, local, repaired)
        assertTrue(SavedViews.problems(SavedViews.load(store, local).single(), withoutCard).isEmpty())
    }

    @Test fun findsMissingCategoriesChildrenAndFiltersItCantRead() {
        val base = SavedViews.viewOf(local, "Base", SavedViews.State(category = "food"))
        fun with(change: (JSONObject) -> Unit) = SavedViews.View(base.id, base.name, JSONObject(base.json.toString()).also(change))
        fun chip(change: (JSONObject) -> Unit) = with { change(it.getJSONObject("query").getJSONArray("terms").getJSONObject(0)) }
        assertEquals(listOf(SavedViews.Problem.CATEGORY), SavedViews.problems(chip { it.put("id", "gone") }, budget()))
        assertTrue(SavedViews.problems(chip { it.put("id", "__rta") }, budget()).isEmpty())
        assertEquals(listOf(SavedViews.Problem.SUBCATEGORY), SavedViews.problems(chip {
            it.put("subcategory", JSONObject().put("mode", "id").put("id", "sc-gone"))
        }, budget()))
        // An archived child is still there, and the register narrows to it, or to the plain lines, as saved.
        assertTrue(SavedViews.problems(chip { it.put("subcategory", JSONObject().put("mode", "id").put("id", "sc-coffee")) }, budget()).isEmpty())
        assertTrue(SavedViews.problems(chip { it.put("subcategory", JSONObject().put("mode", "none")) }, budget()).isEmpty())
        // The matcher reads plain lines whatever else the choice holds.
        assertTrue(SavedViews.problems(chip { it.put("subcategory", JSONObject().put("mode", "none").put("id", "x")) }, budget()).isEmpty())
        // Selectors it can't read never widen.
        for (odd in listOf(JSONObject().put("mode", "all"), JSONObject().put("mode", "id"), JSONObject().put("mode", "id").put("id", " "), "sc-coffee"))
            assertEquals(odd.toString(), listOf(SavedViews.Problem.UNREADABLE), SavedViews.problems(chip { it.put("subcategory", odd) }, budget()))
        assertEquals(listOf(SavedViews.Problem.UNREADABLE), SavedViews.problems(with {
            it.getJSONObject("query").getJSONArray("terms").put(JSONObject().put("field", "status").put("value", "pending"))
        }, budget()))
        assertEquals(listOf(SavedViews.Problem.UNREADABLE), SavedViews.problems(with { it.put("order", "random") }, budget()))
        assertEquals(listOf(SavedViews.Problem.UNREADABLE), SavedViews.problems(with { it.put("schema", 1) }, budget()))
    }

    /**
     * The engine's rule (`saved_view_problems`, search/views.rs), which the iPhone asks: a chip that
     * can't be read is reported beside the view's other problems, an empty id is no id, a choice of
     * lines needs its category (Unassigned has none), days that aren't text don't read, and a view
     * needs its text, its chips and its order but not an account. The androidTest
     * SavedViewProblemsEngineTest compares these answers with the engine's on a device.
     */
    @Test fun problemsAreTheEnginesRule() {
        fun view(account: Any? = "", terms: String = "[]", query: String? = null, order: String = """{"key":"date","desc":true}""", schema: Any = 2) =
            SavedViews.View("v1", "V", JSONObject().put("id", "v1").put("name", "V").put("schema", schema)
                .put("query", JSONObject(query ?: """{"text":"","terms":$terms}""")).put("order", JSONObject(order))
                .also { if (account != null) it.put("account", account) })
        val cases = listOf(
            Triple("no account key", view(account = null), ""),
            Triple("account null", view(account = JSONObject.NULL), "unreadable"),
            Triple("schema as text", view(schema = "2"), "unreadable"),
            Triple("no text", view(query = """{"terms":[]}"""), "unreadable"),
            Triple("no chips", view(query = """{"text":""}"""), "unreadable"),
            Triple("a day that isn't text", view(query = """{"text":"","terms":[],"dates":{"preset":"last3","from":5}}"""), "unreadable"),
            Triple("custom days", view(query = """{"text":"","terms":[],"dates":{"preset":"custom","from":"2026-12-01"}}"""), ""),
            Triple("order without desc", view(order = """{"key":"date"}"""), "unreadable"),
            Triple("lines on Unassigned", view(terms = """[{"field":"category","value":"Unassigned","id":"__rta","subcategory":{"mode":"none"}}]"""), "unreadable"),
            Triple("lines beside an empty id", view(terms = """[{"field":"category","value":"Food","id":"","subcategory":{"mode":"none"}}]"""), "unreadable"),
            Triple("lines with no id", view(terms = """[{"field":"category","value":"Food","subcategory":{"mode":"none"}}]"""), "unreadable"),
            Triple("empty category id", view(terms = """[{"field":"category","value":"Food","id":""}]"""), ""),
            Triple("empty account id", view(terms = """[{"field":"account","value":"Card","id":""}]"""), ""),
            Triple("lines with no account", view(terms = """[{"field":"account","value":"","id":"__no_account"}]"""), ""),
            Triple("null choice", view(terms = """[{"field":"category","value":"Food","id":"food","subcategory":null}]"""), ""),
            Triple("a child named like plain lines", view(terms = """[{"field":"category","value":"Food","id":"food","subcategory":{"mode":"id","id":"__plain"}}]"""), "subcategory"),
            Triple("a fractional amount", view(terms = """[{"field":"amount","op":">=","value":10.5}]"""), "unreadable"),
            Triple("exact that isn't yes or no", view(terms = """[{"field":"payee","value":"Vet","exact":"yes"}]"""), "unreadable"),
            Triple("a numeric id", view(terms = """[{"field":"account","value":"Card","id":5}]"""), "unreadable"),
            Triple("a chip that isn't an object", view(terms = """["food"]"""), "unreadable"),
            Triple("a gone category with a choice it can't read", view(terms = """[{"field":"category","value":"Pets","id":"pets","subcategory":"x"}]"""), "unreadable"),
            Triple("everything at once", view(account = "gone", terms = """[{"field":"status","value":"pending"},
                {"field":"category","value":"Food","id":"food","subcategory":{"mode":"id","id":"sc-gone"}},
                {"field":"category","value":"Pets","id":"pets"},{"field":"account","value":"Gone","id":"gone"}]"""), "account,category,subcategory,unreadable"),
        )
        for ((what, view, expected) in cases) {
            val problems = SavedViews.problems(view, budget()).map { it.name.lowercase() }
            assertEquals(what, expected.split(",").filter { it.isNotEmpty() }, problems)
            // Opening it anyway leaves out what the problems were.
            assertEquals(what, emptyList<SavedViews.Problem>(), SavedViews.problems(SavedViews.withoutProblems(view, budget()), budget()))
        }
    }

    @Test fun deletesJustTheViewAndPutsItBack() {
        val store = MemoryStore()
        val first = SavedViews.save(store, local, "One", SavedViews.State(search = "a"))
        SavedViews.save(store, local, "Two", SavedViews.State(search = "b"))
        val other = SavedViews.Scope("local", "budget-b")
        SavedViews.save(store, other, "Elsewhere", SavedViews.State())
        val undo = SavedViews.delete(store, local, first.id)
        assertEquals(listOf("Two"), SavedViews.load(store, local).map { it.name })
        assertEquals(listOf("Elsewhere"), SavedViews.load(store, other).map { it.name })
        undo()
        assertEquals(listOf("One", "Two"), SavedViews.load(store, local).map { it.name })
    }

    @Test fun eachBudgetAndProfileHasItsOwnAndACopyStartsWithNone() {
        val store = MemoryStore()
        SavedViews.save(store, local, "Card", SavedViews.State(account = "card"))
        val signedIn = SavedViews.Scope(SavedViews.profileKey("someone@example.test"), "budget-a")
        for (scope in listOf(SavedViews.Scope("local", "budget-b"), signedIn, SavedViews.Scope("local", "budget-a-copy"))) {
            assertTrue(SavedViews.load(store, scope).isEmpty())
        }
        assertEquals(1, SavedViews.load(store, local).size)
        assertFalse(store.keys().any { it.contains("example") })
    }

    @Test fun profileKeysMatchTheDesktopsAndHideTheEmail() {
        assertEquals("cbf29ce484222325", SavedViews.fnv1a64(""))
        assertEquals("af63dc4c8601ec8c", SavedViews.fnv1a64("a"))
        assertEquals(SavedViews.profileKey("someone@example.test"), SavedViews.profileKey(" Someone@Example.TEST "))
        assertEquals("local", SavedViews.profileKey(null))
        assertEquals("local", SavedViews.profileOf(JSONObject().put("email", JSONObject.NULL)))
        assertNull(SavedViews.profileOf(null))
        assertEquals(SavedViews.profileKey("someone@example.test"), SavedViews.profileOf(JSONObject().put("email", "someone@example.test")))
    }

    @Test fun permanentRemovalForgetsEveryProfilesViewsAndTrashKeepsThem() {
        val store = MemoryStore()
        val signedIn = SavedViews.Scope(SavedViews.profileKey("someone@example.test"), "budget-a")
        SavedViews.save(store, local, "A", SavedViews.State())
        SavedViews.save(store, signedIn, "A signed in", SavedViews.State())
        SavedViews.save(store, SavedViews.Scope("local", "budget-b"), "B", SavedViews.State())
        val entry = { id: String, lifecycle: String -> JSONObject().put("id", id).put("lifecycle", lifecycle).put("path", "/data/native/v2/budgets/$id/budget.sqlite3") }
        SavedViews.forgetPurged(store, listOf(entry("budget-a", "trashed"), entry("budget-b", "active")))
        assertEquals(1, SavedViews.load(store, local).size)
        assertEquals(1, SavedViews.load(store, signedIn).size)
        SavedViews.forgetPurged(store, listOf(entry("budget-a", "purged"), entry("budget-b", "active")))
        assertTrue(SavedViews.load(store, local).isEmpty())
        assertTrue(SavedViews.load(store, signedIn).isEmpty())
        assertEquals(1, SavedViews.load(store, SavedViews.Scope("local", "budget-b")).size)
        assertEquals("budget-b", SavedViews.keyOf(entry("budget-b", "active")))
        SavedViews.forget(store, "budget-b")
        assertTrue(store.map.isEmpty())
    }

    @Test fun aListFromANewerVersionIsLeftAlone() {
        val store = MemoryStore()
        store.put(local.key, """{"version":2,"views":[{"id":"v","name":"New"}]}""")
        assertTrue(SavedViews.load(store, local).isEmpty())
        SavedViews.save(store, local, "Mine", SavedViews.State())
        assertEquals(2, JSONObject(store.get(local.key)!!).getInt("version"))
    }

    @Test fun theDayIsToldAgainOnlyWhenItChanges() = runTest {
        var today = LocalDate.of(2026, 12, 31)
        val seen = mutableListOf<LocalDate>()
        val watching = launch { SavedViews.days { today }.collect { seen += it } }
        testScheduler.runCurrent()
        testScheduler.advanceTimeBy(60_001)
        today = LocalDate.of(2027, 1, 1)
        testScheduler.advanceTimeBy(60_001)
        testScheduler.advanceTimeBy(60_001)
        watching.cancel()
        assertEquals(listOf(LocalDate.of(2026, 12, 31), LocalDate.of(2027, 1, 1)), seen)
        // A view open on "this month" then shows January.
        assertEquals("2027-01-01" to "2027-01-31", SavedViews.range("thisMonth", seen.last()))
    }

    @Test fun aViewOpenedForAnotherAccountIsTakenOnceByThatAccountsRegister() {
        val state = SavedViews.State(account = "card", status = "notReconciled")
        SavedViews.hand("budget-a", "card", "v1", state)
        assertNull(SavedViews.take("budget-b", "card"))
        SavedViews.hand("budget-a", "card", "v1", state)
        assertEquals("v1" to state, SavedViews.take("budget-a", "card"))
        assertNull(SavedViews.take("budget-a", "card"))
    }

    @Test fun aChildSelectorOpensAsSavedAndOneThatNoLongerFitsIsRemovedWithItsCategory() = runTest {
        val b = budget()
        b.getJSONArray("subcategories").put(JSONObject("""{"id":"sc-market","categoryId":"food","name":"Market"}"""))
        b.getJSONArray("transactions").getJSONObject(0).getJSONArray("splits").getJSONObject(0).put("subcategoryId", "sc-market")
        b.getJSONArray("transactions").getJSONObject(1).getJSONArray("splits").getJSONObject(0).put("subcategoryId", "sc-coffee")
        for (choice in listOf("sc-market", "sc-coffee", SubcategoryChoice.PLAIN)) {
            val view = SavedViews.viewOf(local, "Food", SavedViews.State(category = "food", subcategory = choice))
            assertTrue(SavedViews.problems(view, b).isEmpty())
            val state = SavedViews.stateOf(view)
            assertEquals(choice, state.subcategory)
            assertTrue(SavedViews.shows(view, state))
        }
        // The register's own choices keep no child.
        assertFalse(CanonicalJson.write(SavedViews.viewOf(local, "None", SavedViews.State(category = "__none", subcategory = "sc-market")).json.getJSONObject("query")).contains("subcategory"))
        // Market moved to another category: repair, and Remove takes the category with it rather than list all of Food.
        val moved = JSONObject(b.toString())
        moved.getJSONArray("categories").put(JSONObject("""{"id":"dining","name":"Dining"}"""))
        moved.getJSONArray("subcategories").getJSONObject(1).put("categoryId", "dining")
        val market = SavedViews.viewOf(local, "Market", SavedViews.State(category = "food", subcategory = "sc-market"))
        assertEquals(listOf(SavedViews.Problem.SUBCATEGORY), SavedViews.problems(market, moved))
        val repaired = SavedViews.stateOf(SavedViews.withoutProblems(market, moved))
        assertEquals("", repaired.category)
        assertEquals("", repaired.subcategory)
    }
}
