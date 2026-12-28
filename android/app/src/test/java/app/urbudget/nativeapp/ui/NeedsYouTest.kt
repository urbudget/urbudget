package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.EnglishWords
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.Uncategorized
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test

/** The budget's Needs you card: what's on it, what isn't, and what it makes unnecessary elsewhere on the page. */
class NeedsYouTest {
    @Before fun english() {
        EnglishWords.install()
        Money.configure(JSONObject().put("currency", "USD"))
    }

    private fun category(id: String, name: String = id, hidden: Boolean = false) = JSONObject().put("id", id).put("name", name).put("group", "Everyday").put("hidden", hidden)
    private fun total(id: String, available: Long) = JSONObject().put("id", id).put("assigned", 0).put("available", available).put("activity", available).put("carried", 0)

    /** November's page with [totals] over [categories], and what the engine says of later months and of spending with no category. */
    private fun model(categories: List<JSONObject>, totals: List<JSONObject>, short: List<Pair<String, Long>> = emptyList(), future: Long = 0,
                      needs: Uncategorized.Counts? = null) =
        buildBudgetModel(JSONObject().put("currency", "USD").put("categories", JSONArray(categories)),
            JSONObject().put("categories", JSONArray(totals)), "2026-11").copy(shortfalls = short, futureAssigned = future, needsCategory = needs)

    private val food = category("food")
    private val rent = category("rent")
    private fun fine() = model(listOf(food), listOf(total("food", 500)))

    @Test fun aMonthWithNothingWrongHasNoCard() = assertEquals(emptyList<Need>(), budgetNeeds(fine(), showHidden = false, view = "all"))

    @Test fun everythingThatNeedsThePersonIsOneRowEachInTheCardsOrder() {
        val model = model(listOf(food, rent, category("fun")), listOf(total("food", -500), total("rent", -1_250), total("fun", 900)),
            short = listOf("2026-12" to 9_000L), needs = Uncategorized.Counts(7, 14_200, emptyMap(), day = "2026-11-20"))
        assertEquals(listOf(Need.Overspent(2, 1_750), Need.Categorize(7, 14_200, "2026-11-20"), Need.ShortMonth("2026-12", 9_000)),
            budgetNeeds(model, showHidden = false, view = "all"))
    }

    @Test fun cashThatRunsShortBeforeACertificateMaturesIsTheLastRow() {
        val rows = budgetNeeds(fine().copy(shortfalls = listOf("2026-12" to 100L)), showHidden = false, view = "all", cash = "Cash runs short on 5 December.")
        assertEquals(listOf(Need.ShortMonth("2026-12", 100), Need.ShortCash("Cash runs short on 5 December.")), rows)
    }

    @Test fun moneyWaitingForACategoryIsInOneRowOnly() {
        // A bank import's place for it goes below zero until it's given one: that isn't overspending of its own.
        val placeholder = category("local-uncategorized", "Uncategorized")
        val model = model(listOf(food, placeholder), listOf(total("food", 500), total("local-uncategorized", -14_200)),
            needs = Uncategorized.Counts(7, 14_200, emptyMap(), day = "2026-11-20"))
        assertEquals(listOf(Need.Categorize(7, 14_200, "2026-11-20")), budgetNeeds(model, showHidden = false, view = "all"))
    }

    @Test fun aHiddenOverspentCategoryCountsWhileTheHiddenOnesShow() {
        val model = model(listOf(food, category("old", hidden = true)), listOf(total("food", 500), total("old", -300)))
        assertEquals(emptyList<Need>(), budgetNeeds(model, showHidden = false, view = "all"))
        assertEquals(listOf(Need.Overspent(1, 300)), budgetNeeds(model, showHidden = true, view = "all"))
    }

    @Test fun theOverspentViewDoesNotSayOverspentAgain() {
        val model = model(listOf(food), listOf(total("food", -500)), needs = Uncategorized.Counts(1, 200, emptyMap(), day = "2026-11-20"))
        assertEquals(listOf(Need.Categorize(1, 200, "2026-11-20")), budgetNeeds(model, showHidden = false, view = "overspent"))
    }

    @Test fun nothingToCategorizeIsNoRow() {
        val model = model(listOf(food), listOf(total("food", 500)), needs = Uncategorized.Counts(0, 0, emptyMap()))
        assertEquals(emptyList<Need>(), budgetNeeds(model, showHidden = false, view = "all"))
    }

    @Test fun aLongRunOfShortMonthsShowsItsFirstThree() {
        val months = listOf("2026-12", "2027-01", "2027-02", "2027-03", "2027-04")
        val rows = budgetNeeds(fine().copy(shortfalls = months.map { it to 100L }), showHidden = false, view = "all")
        assertEquals(months.take(3), rows.map { (it as Need.ShortMonth).month })
        assertEquals("each row is told apart", rows.size, rows.map { it.key }.toSet().size)
    }

    @Test fun moneyForLaterMonthsIsSaidOnlyWhileItsAllThere() {
        assertNull(setAsideForLater(fine()))
        assertEquals(40_000L, setAsideForLater(fine().copy(futureAssigned = 40_000)))
        // A later month is short: its row says so, and the line would say otherwise.
        assertNull(setAsideForLater(fine().copy(futureAssigned = 40_000, shortfalls = listOf("2026-12" to 9_000L))))
    }

    @Test fun theGuideWaitsWithATipARowAlreadySays() {
        assertEquals(emptySet<String>(), tipsSaidBy(emptyList(), later = false))
        assertEquals(setOf("overspent", "cardOverspent", "overspendCarried"), tipsSaidBy(listOf(Need.Overspent(1, 100)), later = false))
        assertEquals(setOf("toCategorize"), tipsSaidBy(listOf(Need.Categorize(1, 100, "2026-11-20")), later = false))
        assertEquals(setOf("ahead"), tipsSaidBy(listOf(Need.ShortMonth("2026-12", 100)), later = false))
        assertEquals(setOf("ahead"), tipsSaidBy(emptyList(), later = true))
    }
}
