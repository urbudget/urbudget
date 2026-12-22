package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.EnglishWords
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.SubcategoryChoice
import app.urbudget.nativeapp.SubcategoryIndex
import app.urbudget.nativeapp.activitySpending
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test

/**
 * Request 35, the owner's decision of 18 December: subcategories as rows under their category on the
 * budget (docs/plans/2026-12-17-implementation/subcategory-budget-rows.md), on the shared budget
 * (shared/fixtures/subcategories.json): Food & Drinks has Groceries, Coffee and an archived Old label;
 * Dining Out has Lunch; Card is a card's payment category.
 */
class SubcategoryBudgetRowsTest {
    @Before fun english() {
        EnglishWords.install()
        Money.configure(JSONObject().put("currency", "SAR"))
        AmountPrivacy.load(false)
    }

    private fun resource(name: String) = javaClass.classLoader!!.getResourceAsStream(name)!!.bufferedReader().use { it.readText() }
    private val fixture = JSONObject(resource("subcategories.json"))
    private fun budget() = JSONObject(fixture.getJSONObject("budget").toString())
    private val index get() = SubcategoryIndex(budget())

    /** A category of a `subcategoryActivity` answer: each row a child's id (null for none), its archived flag and what it spent. */
    private fun answer(vararg rows: Triple<String?, Boolean, Long>): JSONObject = JSONObject()
        .put("total", rows.sumOf { it.third })
        .put("rows", JSONArray().apply {
            rows.forEach { (id, archived, amount) ->
                put(JSONObject().put("subcategoryId", id ?: JSONObject.NULL).put("name", id?.let { names[it] } ?: JSONObject.NULL)
                    .put("archived", archived).put("amount", amount).put("transactionCount", 1))
            }
        })
    private val names = mapOf("sc-groceries" to "Groceries", "sc-coffee" to "Coffee", "sc-old" to "Old label", "sc-lunch" to "Lunch")
    /** The answer as the engine sends it for the month's [activity]: what Spending leaves out, and the category's own row. */
    private fun done(activity: Long, vararg rows: Triple<String?, Boolean, Long>) = SubcategoryRead.Done(activitySpending(JSONObject().put("categories",
        JSONObject().put("food", answer(*rows).put("activity", activity).put("excluded", activity + rows.sumOf { it.third })
            .put("own", -activity - rows.filter { it.first != null }.sumOf { it.third })))).getValue("food"))
    private fun SubcategoryFold.shown() = rows.map { it.kind to it.name }

    // ---------- Order, archived rows with spending, No subcategory ----------

    @Test fun rowsAreTheSettingsOrderThenArchivedWithSpendingThenNoSubcategoryThenAdd() {
        // The engine orders by spending; the budget keeps the Subcategories list's order.
        val read = done(-8_500, Triple("sc-coffee", false, 4_000), Triple("sc-groceries", false, 2_500), Triple("sc-old", true, 1_000), Triple(null, false, 1_000))
        val fold = SubcategoryRows.fold(index, "food", open = true, read)!!
        assertEquals(listOf(
            SubcategoryBudgetRow.Kind.Child to "Groceries", SubcategoryBudgetRow.Kind.Child to "Coffee", SubcategoryBudgetRow.Kind.Child to "Old label",
            SubcategoryBudgetRow.Kind.Plain to "No subcategory", SubcategoryBudgetRow.Kind.Add to "Add subcategory"), fold.shown())
        assertEquals(listOf(2_500L, 4_000L, 1_000L, 1_000L, null), fold.rows.map { it.spent })
        assertEquals(listOf(false, false, true, false, false), fold.rows.map { it.archived })
        // Each opens its own lines: a child by its id, No subcategory the category's own.
        assertEquals(listOf("sc-groceries", "sc-coffee", "sc-old", SubcategoryChoice.PLAIN), fold.rows.dropLast(1).map { it.choice })
        assertEquals(3, fold.count)
    }

    @Test fun anArchivedSubcategoryShowsOnlyInAMonthItSpentAndAnActiveOneAlways() {
        val fold = SubcategoryRows.fold(index, "food", open = true, done(-4_000, Triple("sc-coffee", false, 4_000)))!!
        // Groceries spent nothing and still shows; Old label spent nothing and doesn't; no spending without one, no No subcategory.
        assertEquals(listOf("Groceries", "Coffee", "Add subcategory"), fold.rows.map { it.name })
        assertEquals(listOf(0L, 4_000L, null), fold.rows.map { it.spent })
        assertEquals(2, fold.count)
    }

    @Test fun noSubcategoryShowsForSpendingWithoutOneEvenWhenItNetsToNothing() {
        // A refund that cancels a purchase with no subcategory: the bucket has lines, so it shows at zero.
        val fold = SubcategoryRows.fold(index, "food", open = true, done(0, Triple(null, false, 0)))!!
        assertEquals(SubcategoryBudgetRow.Kind.Plain, fold.rows[2].kind)
        assertEquals(0L, fold.rows[2].spent)
    }

    // ---------- The rows add up to Activity, refunds keep their sign ----------

    @Test fun theRowsAddUpToTheCategorysActivity() {
        // $30 moved to an investment account counts in Activity, not in Spending: it's the category's own.
        val activity = -(4_000L + 2_500 + 500) - 3_000
        val fold = SubcategoryRows.fold(index, "food", open = true, done(activity, Triple("sc-coffee", false, 4_000), Triple("sc-groceries", false, 2_500), Triple(null, false, 500)))!!
        val figures = fold.rows.filter { it.kind != SubcategoryBudgetRow.Kind.Add }
        assertEquals(activity, figures.sumOf { it.activity!! })
        assertEquals(3_500L, figures.single { it.kind == SubcategoryBudgetRow.Kind.Plain }.spent)
        // With nothing outside Spending, No subcategory is the engine's own bucket.
        val plain = SubcategoryRows.fold(index, "food", open = true, done(-7_000, Triple("sc-coffee", false, 4_000), Triple("sc-groceries", false, 2_500), Triple(null, false, 500)))!!
        assertEquals(500L, plain.rows.single { it.kind == SubcategoryBudgetRow.Kind.Plain }.spent)
        assertEquals(-7_000L, plain.rows.mapNotNull { it.activity }.sum())
    }

    @Test fun refundsShowTheirSign() {
        val fold = SubcategoryRows.fold(index, "food", open = true, done(1_500, Triple("sc-coffee", false, -1_500)))!!
        val coffee = fold.rows.single { it.name == "Coffee" }
        assertEquals(-1_500L, coffee.spent)
        assertEquals(1_500L, coffee.activity)
        assertEquals("Spent ${Money.exact(-1_500, "SAR")}", SubcategoryRows.figure(coffee.spent!!, "SAR"))
        assertTrue(SubcategoryRows.figure(coffee.spent!!, "SAR").contains("-"))
    }

    // ---------- Eligibility ----------

    @Test fun onlyOrdinaryCategoriesWithSubcategoriesToShowOpen() {
        val i = index
        // A card's payment category never has subcategories: no chevron, nothing read, no Add.
        assertNull(SubcategoryRows.fold(i, "card-payment", open = true, SubcategoryRead.Pending))
        assertFalse(SubcategoryRows.needsRead(i, "card-payment", open = true))
        assertFalse(i.canHaveChildren("card-payment"))
        // An ordinary category with none yet has no chevron; it can have one (its menu's Add subcategory).
        val bare = budget().put("subcategories", JSONArray())
        val none = SubcategoryIndex(bare)
        assertNull(SubcategoryRows.fold(none, "food", open = true, SubcategoryRead.Pending))
        assertTrue(none.canHaveChildren("food"))
        assertFalse(SubcategoryRows.needsRead(none, "food", open = true))
        // Open with an active one: read. Folded with an active one: its chevron needs no read.
        assertTrue(SubcategoryRows.needsRead(i, "dining", open = true))
        assertFalse(SubcategoryRows.needsRead(i, "dining", open = false))
        assertEquals(SubcategoryFold(false, 1, emptyList()), SubcategoryRows.fold(i, "dining", open = false, SubcategoryRead.Pending))
    }

    @Test fun aCategoryWithOnlyArchivedOnesOpensInAMonthOneOfThemSpent() {
        val b = budget()
        val subs = b.getJSONArray("subcategories")
        for (k in 0 until subs.length()) if (subs.getJSONObject(k).getString("categoryId") == "food") subs.getJSONObject(k).put("archived", true)
        val i = SubcategoryIndex(b)
        // Whether it has a chevron depends on the month: it's read even while folded.
        assertTrue(SubcategoryRows.needsRead(i, "food", open = false))
        assertNull(SubcategoryRows.fold(i, "food", open = true, SubcategoryRead.Pending))
        assertNull(SubcategoryRows.fold(i, "food", open = true, done(0)))
        val spent = SubcategoryRows.fold(i, "food", open = true, done(-1_000, Triple("sc-old", true, 1_000)))!!
        assertEquals(listOf("Old label", "Add subcategory"), spent.rows.map { it.name })
        assertEquals(SubcategoryFold(false, 1, emptyList()), SubcategoryRows.fold(i, "food", open = false, done(-1_000, Triple("sc-old", true, 1_000))))
    }

    @Test fun whileReadingTheNamesShowWithoutFiguresAndAFailedReadShowsNoRows() {
        val pending = SubcategoryRows.fold(index, "food", open = true, SubcategoryRead.Pending)!!
        assertEquals(listOf("Groceries", "Coffee", "Add subcategory"), pending.rows.map { it.name })
        assertTrue(pending.rows.all { it.spent == null })
        // Never a guessed figure: a read that failed leaves the category with no rows.
        assertEquals(SubcategoryFold(true, 2, emptyList()), SubcategoryRows.fold(index, "food", open = true, SubcategoryRead.Failed))
    }

    @Test fun readsAreForOpenCategoriesThatHaveSubcategoriesAndHiddenOnesOnlyWhileShown() {
        val b = budget()
        val open = mutableSetOf("food", "dining")
        assertTrue(SubcategoryRows.wanted(b, SubcategoryIndex(b), showHidden = false) { it in open })
        open -= "dining"
        assertTrue(SubcategoryRows.wanted(b, SubcategoryIndex(b), showHidden = false) { it in open })
        assertFalse(SubcategoryRows.wanted(b, SubcategoryIndex(b), showHidden = false) { false })
        // A folded group's categories show no rows, so they ask for nothing.
        assertFalse(SubcategoryRows.wanted(b, SubcategoryIndex(b), showHidden = false, folded = listOf("group:Everyday")) { it in open })
        b.getJSONArray("categories").getJSONObject(0).put("hidden", true)
        assertFalse(SubcategoryRows.wanted(b, SubcategoryIndex(b), showHidden = false) { it in open })
        assertTrue(SubcategoryRows.wanted(b, SubcategoryIndex(b), showHidden = true) { it in open })
        // Hidden categories start folded, as on the desktop.
        assertFalse(SubcategoryRows.wanted(b, SubcategoryIndex(b), showHidden = true, folded = listOf(HiddenGroup)) { it in open })
    }

    // ---------- Filters follow the parent ----------

    private fun summary(food: Long, dining: Long) = JSONObject().put("readyToAssign", 0).put("categories", JSONArray()
        .put(JSONObject().put("id", "food").put("assigned", 50_000).put("activity", -(50_000 - food)).put("available", food).put("carried", 0))
        .put(JSONObject().put("id", "dining").put("assigned", 0).put("activity", -dining).put("available", dining).put("carried", 0))
        .put(JSONObject().put("id", "card-payment").put("assigned", 0).put("activity", 0).put("available", 0).put("carried", 0)))

    private fun lines(b: JSONObject, view: String, showHidden: Boolean = false): List<String> {
        val model = buildBudgetModel(b, summary(food = -1_000, dining = 2_000), "2026-10")
        val i = SubcategoryIndex(b)
        return model.groups.filter { showHidden || !it.hidden }.flatMap { g ->
            tableLines(g.rows.filter { it.inView(view) }) { SubcategoryRows.fold(i, it.id, open = true, SubcategoryRead.Pending) }
        }.map { it.key }
    }

    @Test fun aViewShowsACategorysRowsOnlyWhileTheCategoryShows() {
        val b = budget()
        // All: both categories with their rows, the card's payment category alone.
        assertEquals(listOf("food", "sub:food:sc-groceries", "sub:food:sc-coffee", "subadd:food", "dining", "sub:dining:sc-lunch", "subadd:dining", "card-payment"),
            lines(b, "all"))
        // Overspent shows Food & Drinks, so its rows; Dining Out and Lunch stay out of it.
        assertEquals(listOf("food", "sub:food:sc-groceries", "sub:food:sc-coffee", "subadd:food"), lines(b, "overspent"))
        assertEquals(listOf("dining", "sub:dining:sc-lunch", "subadd:dining"), lines(b, "available"))
        assertEquals(emptyList<String>(), lines(b, "underfunded"))
        // A hidden category hides its rows; shown with the hidden ones, they come with it.
        b.getJSONArray("categories").getJSONObject(1).put("hidden", true)
        assertFalse(lines(b, "all").any { it.contains("dining") })
        assertEquals(listOf("dining", "sub:dining:sc-lunch", "subadd:dining"), lines(b, "all", showHidden = true).takeLast(3))
    }

    @Test fun aGroupsLastItemDrawsNoLineUnderIt() {
        val model = buildBudgetModel(budget(), summary(0, 0), "2026-10")
        val everyday = model.groups.first { it.rows.any { r -> r.id == "food" } }
        val open = tableLines(everyday.rows) { SubcategoryRows.fold(index, it.id, open = true, SubcategoryRead.Pending) }
        assertEquals(listOf("subadd:dining"), open.filter { it.last }.map { it.key })
        val folded = tableLines(everyday.rows) { SubcategoryRows.fold(index, it.id, open = false, SubcategoryRead.Pending) }
        assertEquals(listOf("food", "dining"), folded.map { it.key })
        assertEquals(listOf("dining"), folded.filter { it.last }.map { it.key })
        assertEquals(2, (folded.first() as TableLine.Category).fold!!.count)
    }

    /** The line under a category's last row runs from the gutter, so the next category doesn't read as one of its rows. */
    @Test fun eachCategorysLastRowClosesIt() {
        val model = buildBudgetModel(budget(), summary(0, 0), "2026-10")
        val everyday = model.groups.first { it.rows.any { r -> r.id == "food" } }
        val open = tableLines(everyday.rows) { SubcategoryRows.fold(index, it.id, open = true, SubcategoryRead.Pending) }
        assertEquals(listOf("subadd:food", "subadd:dining"), open.filter { it is TableLine.Child && it.closes }.map { it.key })
        // Folded, a category has no rows: its own line is the one under it.
        val folded = tableLines(everyday.rows) { SubcategoryRows.fold(index, it.id, open = false, SubcategoryRead.Pending) }
        assertTrue(folded.none { it is TableLine.Child })
    }

    // ---------- Masks and what TalkBack says ----------

    @Test fun aRowSaysItsNameSpendingMonthAndParent() {
        val fold = SubcategoryRows.fold(index, "food", open = true, done(-5_000, Triple("sc-coffee", false, 4_000), Triple("sc-old", true, 1_000)))!!
        val coffee = fold.rows.single { it.name == "Coffee" }
        assertEquals("Coffee, spent ${Money.exact(4_000, "SAR")} in ${monthLabel("2026-10")}, subcategory of Food & Drinks",
            SubcategoryRows.spoken(coffee, "Food & Drinks", "2026-10", "SAR"))
        val old = fold.rows.single { it.name == "Old label" }
        assertTrue(SubcategoryRows.spoken(old, "Food & Drinks", "2026-10", "SAR").startsWith("Old label, Archived, spent "))
        // While being read: no figure is said either.
        val pending = SubcategoryRows.fold(index, "food", open = true, SubcategoryRead.Pending)!!.rows.first()
        assertEquals("Groceries, subcategory of Food & Drinks", SubcategoryRows.spoken(pending, "Food & Drinks", "2026-10", "SAR"))
    }

    @Test fun figuresAreMaskedAsActivityIsWhileAmountsAreHidden() {
        AmountPrivacy.load(true)
        try {
            assertEquals("Spent ${AmountPrivacy.MASK}", SubcategoryRows.figure(4_000, "SAR"))
            val coffee = SubcategoryRows.fold(index, "food", open = true, done(-4_000, Triple("sc-coffee", false, 4_000)))!!.rows.single { it.name == "Coffee" }
            val said = SubcategoryRows.spoken(coffee, "Food & Drinks", "2026-10", "SAR")
            assertEquals("Coffee, spent Amount hidden in ${monthLabel("2026-10")}, subcategory of Food & Drinks", said)
            assertFalse(said.contains("40"))
            assertFalse(said.contains(AmountPrivacy.MASK))
        } finally { AmountPrivacy.load(false) }
    }

    // ---------- The open or folded state: this device's, per budget ----------

    @Test fun everyCategoryIsOpenUntilFoldedAndEachBudgetKeepsItsOwn() {
        val prefs = UiPreferences(null)
        val mine = prefs.subcategoryFolds("budget-a")
        assertTrue(mine.isOpen("food"))
        mine.toggle("food")
        assertFalse(mine.isOpen("food"))
        assertTrue(prefs.subcategoryFolds("budget-b").isOpen("food"))
        assertSame(mine, prefs.subcategoryFolds("budget-a"))
        // Adding the first subcategory opens its category, even one folded before.
        mine.setOpen("food", true)
        assertTrue(mine.isOpen("food"))
        assertEquals(emptySet<String>(), mine.closed)
    }

    @Test fun theFoldedCategoriesAreKeptAsAListAnyIdSurvives() {
        val ids = setOf("food", "a,b", "\"quoted\"")
        assertEquals(ids, SubcategoryFolds.parse(SubcategoryFolds.format(ids)))
        assertEquals(emptySet<String>(), SubcategoryFolds.parse(null))
        assertEquals(emptySet<String>(), SubcategoryFolds.parse("food,dining"))
        assertEquals(emptySet<String>(), SubcategoryFolds.parse(""))
    }

    // ---------- One read per month and revision ----------

    @Test fun aMonthIsReadOncePerRevisionAndItsLastAnswerStandsInMeanwhile() {
        val reads = SubcategoryReads()
        val first = Any()
        val second = Any()
        assertEquals(SubcategoryRead.Pending, reads.read("food", "2026-10"))
        assertFalse(reads.isCurrent("2026-10", first))
        val answer = done(-4_000, Triple("sc-coffee", false, 4_000))
        reads.put("2026-10", first, mapOf("food" to answer.spending))
        assertTrue(reads.isCurrent("2026-10", first))
        // A later revision reads again; until it has, the month's last answer stands in.
        assertFalse(reads.isCurrent("2026-10", second))
        assertEquals(answer, reads.read("food", "2026-10"))
        // Another month's never does, and a category the answer has nothing for is still being read (its first subcategory was just added).
        assertEquals(SubcategoryRead.Pending, reads.read("food", "2026-11"))
        assertEquals(SubcategoryRead.Pending, reads.read("dining", "2026-10"))
        reads.put("2026-10", second, null)
        assertEquals(SubcategoryRead.Failed, reads.read("food", "2026-10"))
    }

    // ---------- Adding ----------

    @Test fun addingFromTheBudgetSendsSettingsOwnAction() {
        val action = createSubcategoryAction("sc-new", "food", "Bakery")
        assertEquals("createSubcategory", action.getString("type"))
        assertEquals("sc-new", action.getString("id"))
        assertEquals("food", action.getString("categoryId"))
        assertEquals("Bakery", action.getString("name"))
        assertEquals(JSONObject().put("type", "setSubcategoryArchived").put("id", "sc-coffee").put("archived", true).toString(),
            archiveSubcategoryAction("sc-coffee", true).toString())
        assertEquals(JSONObject().put("type", "renameSubcategory").put("id", "sc-coffee").put("name", "Café").toString(),
            renameSubcategoryAction("sc-coffee", "Café").toString())
        assertNotEquals(newSubcategoryId(), newSubcategoryId())
        assertTrue(newSubcategoryId().startsWith("sc-"))
    }

    @Test fun afterTheFirstIsAddedTheCategoryShowsItsChevronOpen() {
        val b = budget().put("subcategories", JSONArray())
        val folds = UiPreferences(null).subcategoryFolds("budget-a")
        folds.setOpen("food", false)
        assertNull(SubcategoryRows.fold(SubcategoryIndex(b), "food", folds.isOpen("food"), SubcategoryRead.Pending))
        // What the engine saved, and the sheet's `added`.
        b.getJSONArray("subcategories").put(JSONObject().put("id", "sc-new").put("categoryId", "food").put("name", "Bakery"))
        folds.setOpen("food", true)
        val fold = SubcategoryRows.fold(SubcategoryIndex(b), "food", folds.isOpen("food"), SubcategoryRead.Pending)!!
        assertTrue(fold.open)
        assertEquals(listOf("Bakery", "Add subcategory"), fold.rows.map { it.name })
    }
}
