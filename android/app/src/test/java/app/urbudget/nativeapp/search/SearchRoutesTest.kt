package app.urbudget.nativeapp.search

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Search UrBudget's routes on Android (Request 57, contract section 4): every destination of the
 * registry whose platforms include Android has a handler and opens somewhere; the handlers are
 * exactly those keys; record routes take ids, never labels. Reads shared/fixtures/search-destinations.json.
 */
class SearchRoutesTest {
    private val registry: JSONObject = JSONObject(checkNotNull(javaClass.classLoader!!.getResource("search-destinations.json")) { "search-destinations.json is not on the test classpath" }.readText())
    private val destinations = registry.getJSONArray("destinations").let { a -> (0 until a.length()).map { a.getJSONObject(it) } }
    private val android = destinations.filter { d -> d.getJSONArray("platforms").let { p -> (0 until p.length()).any { p.getString(it) == "android" } } }

    /** Synthetic values for a spec's arguments: ids, days, a payee, a Learn item. */
    private fun sample(name: String): Any = when (name) {
        "accountId" -> "checking"; "categoryId" -> "food"; "subcategoryId" -> "sc-1"; "group" -> "Everyday"; "month" -> "2026-12"
        "from" -> "2026-12-01"; "to" -> "2026-12-31"; "transactionId" -> "mixed"; "lineKeys" -> JSONArray(listOf("mixed:0"))
        "transactionIds" -> JSONArray(listOf("small", "mixed")); "payee" -> "Maple Market"; "scheduleId" -> "power"; "dueDate" -> "2026-12-17"
        "symbol" -> "VTI"; "savedViewId" -> "v1"; "learnKind" -> "lesson"; "learnId" -> "unassigned"; "anchor" -> "privacy"; "handle" -> "bankMessages"
        "filters" -> JSONArray(); "text" -> "apples"; "revision" -> "r1"
        else -> "x"
    }

    private fun args(spec: JSONObject, optional: Boolean): JSONObject {
        val json = JSONObject()
        val required = spec.getJSONArray("required")
        for (i in 0 until required.length()) json.put(required.getString(i), sample(required.getString(i)))
        if (optional) spec.getJSONArray("optional").let { o -> for (i in 0 until o.length()) json.put(o.getString(i), sample(o.getString(i))) }
        return json
    }

    @Test fun everyAndroidDestinationHasAHandlerAndARoute() {
        assertTrue("the fixture lists Android destinations", android.size > 100)
        val missing = android.map { it.getString("id") }.filter { it !in SearchRoutes.HANDLERS }
        assertEquals("destinations without a handler", emptyList<String>(), missing)
        android.forEach { spec ->
            val key = spec.getString("id")
            assertNotNull("$key opens with its required arguments", SearchRoutes.route(SearchDestination(key, args(spec, optional = false))))
            assertNotNull("$key opens with every argument", SearchRoutes.route(SearchDestination(key, args(spec, optional = true))))
        }
    }

    @Test fun handlersAreExactlyTheAndroidKeys() {
        val keys = android.map { it.getString("id") }.toSet()
        assertEquals("handlers for keys the registry doesn't give Android", emptySet<String>(), SearchRoutes.HANDLERS.toSet() - keys)
        assertEquals(SearchRoutes.HANDLERS.size, SearchRoutes.HANDLERS.toSet().size)
        // The platform differences the contract names.
        listOf("payees.bankNames", "export.ynabPlan", "export.ynab", "settings.shortcuts", "settings.updates").forEach { assertTrue(it !in SearchRoutes.HANDLERS) }
        assertTrue("imports.bankMessages" in SearchRoutes.HANDLERS)
    }

    @Test fun anUnknownKeyOpensNothing() {
        assertNull(SearchRoutes.route(SearchDestination("budget.nowhere", JSONObject())))
    }

    @Test fun focusIsInspectionOnlyWithItsLines() {
        val route = SearchRoutes.route(SearchDestination("transactions.focus", JSONObject().put("transactionId", "mixed").put("accountId", "checking").put("lineKeys", JSONArray(listOf("mixed:0")))))
        val handoff = (route as SearchRoute.Register).handoff
        assertEquals("mixed", handoff.focus)
        assertEquals(listOf("mixed:0"), handoff.lineKeys)
        assertEquals("checking", handoff.account)
        assertTrue("a focus is not a temporary query view", !handoff.temporary)
    }

    @Test fun idsAreTheWholeMembershipAndAnEmptyListIsAnEmptyView() {
        val some = (SearchRoutes.route(SearchDestination("transactions.query", JSONObject().put("transactionIds", JSONArray(listOf("small", "mixed"))))) as SearchRoute.Register).handoff
        assertEquals(listOf("small", "mixed"), some.ids)
        assertTrue(some.temporary && !some.empty)
        val none = (SearchRoutes.route(SearchDestination("transactions.query", JSONObject().put("transactionIds", JSONArray()))) as SearchRoute.Register).handoff
        assertEquals(emptyList<String>(), none.ids)
        assertTrue("[] is an empty view, never the whole register", none.empty)
        val absent = (SearchRoutes.route(SearchDestination("transactions.query", JSONObject().put("text", "apples"))) as SearchRoute.Register).handoff
        assertNull("absent ids: no id restriction", absent.ids)
        assertTrue(!absent.empty)
    }

    @Test fun actionsOpenAFormAndNeverRun() {
        assertTrue(SearchRoutes.route(SearchDestination("transactions.add", JSONObject())) is SearchRoute.Editor)
        assertTrue(SearchRoutes.route(SearchDestination("budget.moveMoney", JSONObject())) is SearchRoute.Budget)
        // Undo and Redo only ask first.
        assertEquals(SearchRoute.Confirm("undo"), SearchRoutes.route(SearchDestination("budget.undo", JSONObject())))
    }

    @Test fun reportsKeepTheirPeriod() {
        val route = SearchRoutes.route(SearchDestination("report.spending.categories", JSONObject().put("from", "2026-11-01").put("to", "2026-11-30"))) as SearchRoute.Report
        assertEquals("categories", route.view)
        assertEquals("2026-11-01" to "2026-11-30", route.from to route.to)
    }

    // S11: Due within (how far ahead a short bill warns) is on the Widgets page, with the bill nudge it
    // belongs to; Settings has no such row.
    @Test fun dueWithinOpensTheWidgetsPageAtItsNudges() {
        // The anchor is the one the Widgets page answers.
        assertEquals(SearchRoute.Page(SearchRoutes.WIDGETS, app.urbudget.nativeapp.ui.WIDGET_NUDGES),
            SearchRoutes.route(SearchDestination("settings.dueWithin", JSONObject())))
    }

    @Test fun attentionGroupsOpenByTheirKeys() {
        assertEquals(SearchRoute.Page(SearchRoutes.MESSAGES), SearchRoutes.route(SearchDestination("bankMessages.pending", JSONObject().put("handle", "bankMessages"))))
        val needs = (SearchRoutes.route(SearchDestination("transactions.needsCategory", JSONObject())) as SearchRoute.Register).handoff
        assertTrue(needs.chips.toString().contains("needsCategory"))
        // A count opens exactly its members: the engine's ids, or a range ending on the count's day
        // (a needsCategory chip alone also finds later-dated entries).
        val counted = (SearchRoutes.route(SearchDestination("transactions.needsCategory", JSONObject()
            .put("transactionIds", JSONArray(listOf("t1", "t2")))
            .put("filters", JSONArray().put(JSONObject().put("kind", "dateRange").put("from", "2026-01-01").put("to", "2026-12-17"))))) as SearchRoute.Register).handoff
        assertEquals(listOf("t1", "t2"), counted.ids)
        assertTrue(counted.chips.toString().contains("needsCategory") && counted.chips.toString().contains("\"to\":\"2026-12-17\""))
        assertTrue(SearchRoutes.route(SearchDestination("budget.overspent", JSONObject().put("month", "2026-12"))) is SearchRoute.Budget)
    }

    // S04: the engine dates Needs a category through the day the shared set counts (`to`), from the
    // attention answer and from Go to. The register opens on that: the chip, through the day, from
    // the start, as Budget's notice opens it, so a later entry isn't listed under today's count.
    @Test fun needsACategoryOpensThroughTheDayTheEngineCounted() {
        val handoff = (SearchRoutes.route(SearchDestination("transactions.needsCategory", JSONObject().put("to", "2026-12-17"))) as SearchRoute.Register).handoff
        val state = app.urbudget.nativeapp.RegisterQueries.fromChips(handoff.chips, handoff.text, handoff.account)
        assertEquals("__none", state.category)
        assertEquals(Triple("custom", "", "2026-12-17"), Triple(state.preset, state.from, state.through))
        assertEquals("", state.terms)
        assertNull(handoff.ids)
        // The query the register sends the shared matcher: the chip, ending on the day.
        val live = app.urbudget.nativeapp.RegisterQueries.live(state)
        val dates = live.getJSONObject("dates")
        assertEquals(Triple("custom", false, "2026-12-17"), Triple(dates.getString("preset"), dates.has("from"), dates.getString("to")))
        assertTrue(live.getJSONArray("terms").toString().contains("\"field\":\"categorization\""))
        // With no day, the register's own chip: no dates.
        val undated = (SearchRoutes.route(SearchDestination("transactions.needsCategory", JSONObject())) as SearchRoute.Register).handoff
        assertEquals("all", app.urbudget.nativeapp.RegisterQueries.fromChips(undated.chips, undated.text, undated.account).preset)
    }

    // Window follow-up 4: Unapproved and Flagged are dated through the day the shared read counts
    // them (`to`), from the attention answer and Go to, as Needs a category is: the register opens
    // on the chip through that day, so a later entry isn't listed under today's count.
    @Test fun unapprovedAndFlaggedOpenThroughTheDayTheEngineCounted() {
        for ((key, chip) in listOf("transactions.unapproved" to "unapproved", "transactions.flagged" to "flagged")) {
            val handoff = (SearchRoutes.route(SearchDestination(key, JSONObject().put("to", "2026-12-17"))) as SearchRoute.Register).handoff
            assertTrue(key, handoff.chips.toString().contains("\"kind\":\"$chip\""))
            val state = app.urbudget.nativeapp.RegisterQueries.fromChips(handoff.chips, handoff.text, handoff.account)
            assertEquals(key, Triple("custom", "", "2026-12-17"), Triple(state.preset, state.from, state.through))
            val undated = (SearchRoutes.route(SearchDestination(key, JSONObject())) as SearchRoute.Register).handoff
            assertEquals(key, "all", app.urbudget.nativeapp.RegisterQueries.fromChips(undated.chips, undated.text, undated.account).preset)
        }
    }

    // Window follow-up 1: a category row's snoozing and forecast treatment links read as Go to
    // titles those places, never the role's raw name.
    @Test fun aCategorysSnoozeAndForecastTreatmentLinksHaveTheirPlacesWords() {
        val ui = app.urbudget.nativeapp.ui.RelatedTitles
        assertEquals(SearchTitles.PARTS.getValue("budget.snooze").last(), ui["snooze"])
        assertEquals(SearchTitles.PARTS.getValue("budget.forecastTreatment").last(), ui["forecastTreatment"])
        // With a category, they open its target and the treatment, as before.
        assertEquals(SearchRoute.Budget("category", "rent", "2026-12", "target"), SearchRoutes.route(SearchDestination("budget.snooze", JSONObject().put("categoryId", "rent").put("month", "2026-12"))))
        assertTrue(SearchRoutes.route(SearchDestination("budget.forecastTreatment", JSONObject().put("categoryId", "rent"))) is SearchRoute.Budget)
    }

    /**
     * Every handler has a title from the app's own strings (SearchTitles), none of which formats an
     * argument; a Go to row's title is said once, so two the registry lists apart never read alike.
     */
    @Test fun everyHandlerHasATitleFromTheAppsStrings() {
        assertEquals(SearchRoutes.HANDLERS.toSet(), SearchTitles.PARTS.keys)
        val names = app.urbudget.nativeapp.R.string::class.java.fields.associate { it.getInt(null) to it.name }
        val english = app.urbudget.nativeapp.StringFile.of("values")
        fun title(key: String) = SearchTitles.PARTS.getValue(key).joinToString(" › ") { id ->
            val name = checkNotNull(names[id]) { "$key: not a string resource" }
            val text = checkNotNull(english.strings[name]) { "$key: $name isn't in values/strings.xml" }
            assertTrue("$key: $name formats an argument", !Regex("%\\d|%s|%d").containsMatchIn(text))
            text
        }
        val listed = android.filter { it.getString("kind") !in setOf("record", "learn") }.map { it.getString("id") }
        assertTrue("Go to destinations", listed.size > 80)
        val byTitle = listed.groupBy(::title).filterValues { it.size > 1 }
        assertEquals("Go to rows that read alike", emptyMap<String, List<String>>(), byTitle)
        assertEquals("Spending › Over time", title("report.spending.trends"))
    }

    @Test fun learnItemsArePreviewsByKind() {
        val route = SearchRoutes.route(SearchDestination("learn.item", JSONObject().put("learnKind", "term").put("learnId", "unassigned"))) as SearchRoute.Learn
        assertEquals("term" to "unassigned", route.kind to route.id)
    }
}
