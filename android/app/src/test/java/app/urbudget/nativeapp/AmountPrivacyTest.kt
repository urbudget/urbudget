package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.AmountReveal
import app.urbudget.nativeapp.ui.UiPreferences
import app.urbudget.nativeapp.ui.concealChart
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test

/** Hide amounts in the app (F16, Request 54): the setting, the one mask, the exact forms and reveals. */
class AmountPrivacyTest {
    @Before fun english() = EnglishWords.install()
    @Before @After fun reset() {
        AmountPrivacy.load(false)
        Money.configure(JSONObject().put("currency", "SAR"))
    }

    @Test fun offUntilChosenAndSavedOnlyThroughItsOwnStore() {
        assertFalse(AmountPrivacy.hidden)
        val saved = mutableListOf<Boolean>()
        AmountPrivacy.setHidden(true) { saved += it }
        assertTrue(AmountPrivacy.hidden)
        // The same value again saves nothing.
        AmountPrivacy.setHidden(true) { saved += it }
        AmountPrivacy.setHidden(false) { saved += it }
        assertEquals(listOf(true, false), saved)
    }

    @Test fun everyFigureIsTheSameMaskWhileTheExactFormsKeepTheirs() {
        val shown = listOf(Money.format(123_456, "SAR"), Money.signed(-7_00, "SAR"), Money.signed(98_76, "SAR"), compactMoney(1_250_000.0))
        AmountPrivacy.load(true)
        for (amount in listOf(0L, 5L, -7_00L, 123_456L, 1_000_000_000_00L)) {
            assertEquals(AmountPrivacy.MASK, Money.format(amount, "SAR"))
            assertEquals(AmountPrivacy.MASK, Money.signed(amount, "SAR"))
        }
        assertEquals(AmountPrivacy.MASK, compactMoney(1_250_000.0))
        assertEquals(listOf(shown[0], shown[1], shown[2]), listOf(Money.exact(123_456, "SAR"), Money.exactSigned(-7_00, "SAR"), Money.exactSigned(98_76, "SAR")))
        assertNotEquals(AmountPrivacy.MASK, shown[3])
        // A holding's quantity times price is its worth: masked, its symbol kept.
        val holding = JSONObject().put("symbol", "VWRA").put("name", "Synthetic world fund").put("quantity", "12").put("price", "101.5").put("currency", "USD")
        assertEquals("VWRA · ${AmountPrivacy.MASK}", HoldingsPage.line(holding))
        assertEquals(AmountPrivacy.MASK, HoldingsPage.amountIn("61476", "USD"))
    }

    @Test fun aChartOfAmountsIsConcealedAndOneOfRatesIsNot() {
        AmountPrivacy.load(true)
        assertTrue(concealChart(listOf("0", compactMoney(500_000.0))))
        assertFalse(concealChart(listOf("0%", "50%")))
        AmountPrivacy.load(false)
        assertFalse(concealChart(listOf("0", compactMoney(500_000.0))))
    }

    @Test fun aRevealHoldsUntilTheNextRemask() {
        val reveal = AmountReveal()
        reveal.reveal()
        assertFalse("nothing to reveal while amounts show", reveal.revealed)
        AmountPrivacy.setHidden(true)
        reveal.reveal()
        assertTrue(reveal.revealed)
        // Going behind another app, another budget, or the setting changing ends it.
        AmountPrivacy.remask()
        assertFalse(reveal.revealed)
        reveal.toggle()
        assertTrue(reveal.revealed)
        reveal.toggle()
        assertFalse(reveal.revealed)
        val other = AmountReveal()
        reveal.reveal()
        assertFalse("a reveal is never global", other.revealed)
    }

    @Test fun aPageKeptWithTheOtherSettingIsNeverGivenBack() {
        assertEquals("register", AmountPrivacy.scope("register", hidden = false))
        assertNotEquals(AmountPrivacy.scope("register", hidden = false), AmountPrivacy.scope("register", hidden = true))
        assertEquals(AmountPrivacy.scope("register", hidden = true), AmountPrivacy.scope("register", hidden = true))
    }

    @Test fun togglingChangesNothingInTheBudget() {
        val budget = JSONObject().put("currency", "SAR").put("accounts", org.json.JSONArray().put(JSONObject().put("id", "a").put("name", "Synthetic checking").put("balance", 123_456)))
        val before = budget.toString()
        val prefs = UiPreferences(null)
        prefs.setHideAmounts(true)
        assertTrue(prefs.hideAmounts)
        assertEquals(AmountPrivacy.MASK, Money.format(budget.getJSONArray("accounts").getJSONObject(0).getLong("balance"), "SAR"))
        prefs.setHideAmounts(false)
        assertFalse(prefs.hideAmounts)
        assertEquals(before, budget.toString())
        assertFalse(budget.has(AmountPrivacy.KEY))
    }
}
