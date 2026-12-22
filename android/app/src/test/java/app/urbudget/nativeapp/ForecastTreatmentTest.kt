package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.forecastTreatmentHelp
import app.urbudget.nativeapp.ui.forecastTreatmentName
import app.urbudget.nativeapp.ui.forecastTreatmentParams
import app.urbudget.nativeapp.ui.forecastTreatmentToSave
import app.urbudget.nativeapp.ui.quickAssignParams
import app.urbudget.nativeapp.ui.underfundedPreviewParams
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.time.YearMonth

/** Brief 07: how the Forecast counts a target (F11), and Underfunded kept to the money there is (F08), on Android. */
class ForecastTreatmentTest {
    @Before fun english() = EnglishWords.install()

    @Before fun plainAmounts() {
        Money.configure(JSONObject().put("currency", "USD").put("dateFormat", "iso")
            .put("numberFormat", JSONObject().put("decimal", ".").put("group", ",").put("symbol", "none")))
    }

    @After fun resetFormat() { Money.configure(JSONObject().put("currency", "SAR")) }

    /** The engine's read for a monthly target in "Savings": Automatic counts it as set aside. */
    private fun read() = JSONObject("""{"categoryId":"trip","eligible":true,"automatic":"setAside","automaticReason":"savingsGroup",
        "stale":false,"offer":true,"everyday":0,"options":[{"treatment":"automatic","suggested":0,"delta":0},
        {"treatment":"everyday","suggested":50000,"delta":50000},{"treatment":"setAside","suggested":0,"delta":0}]}""")

    @Test fun aSaveChangesOnlyWhatWasChosenAndResetsWhatTheTargetCantKeep() {
        assertNull(forecastTreatmentToSave(null, "everyday"))
        assertNull(forecastTreatmentToSave(read(), "automatic"))
        assertEquals("everyday", forecastTreatmentToSave(read(), "everyday"))
        val saved = read().put("saved", "everyday")
        assertNull(forecastTreatmentToSave(saved, "everyday"))
        assertEquals("automatic", forecastTreatmentToSave(saved, "automatic"))
        // A target of another kind: the choice goes with the old target, whatever is picked.
        assertEquals("automatic", forecastTreatmentToSave(read().put("saved", "everyday").put("stale", true).put("offer", false), "everyday"))
        // A repeating schedule counts instead: no new choice, but Reset works.
        val dormant = read().put("offer", false).put("saved", "setAside").put("suppressed", "schedule")
        assertNull(forecastTreatmentToSave(dormant, "everyday"))
        assertNull(forecastTreatmentToSave(dormant, "setAside"))
        assertEquals("automatic", forecastTreatmentToSave(dormant, "automatic"))
    }

    @Test fun theExplanationFollowsTheEngine() {
        assertEquals("Money set aside", forecastTreatmentName("setAside"))
        assertEquals("Everyday spending", forecastTreatmentName("everyday"))
        assertEquals("Automatic counts it as money set aside, because its group is named for saving.", forecastTreatmentHelp(read(), "automatic", "USD"))
        assertTrue(forecastTreatmentHelp(read(), "everyday", "USD").endsWith("Suggested everyday spending becomes ${Money.format(50000, "USD")} a month."))
        assertTrue(forecastTreatmentHelp(read().put("supersededBy", "history"), "everyday", "USD").contains("so this choice doesn't change it"))
        assertTrue(forecastTreatmentHelp(read().put("supersededBy", "typed").put("everyday", 120000), "everyday", "USD")
            .contains("You typed everyday spending of ${Money.format(120000, "USD")} a month"))
        assertEquals("Kept as Everyday spending, but not used now: the Forecast leaves out hidden categories.",
            forecastTreatmentHelp(read().put("saved", "everyday").put("suppressed", "hidden"), "everyday", "USD"))
        // A planned loan pays from the category: its payment is the Forecast's one outflow there.
        assertEquals("Kept as Everyday spending, but not used now: a loan's payoff plan pays from this category and already counts in the Forecast.",
            forecastTreatmentHelp(read().put("saved", "everyday").put("suppressed", "loan"), "everyday", "USD"))
    }

    @Test fun theReadsAskAboutTheTargetAsItWouldBeSaved() {
        // The editor's form: the engine works out the target it would save.
        val form = JSONObject().put("amount", 50000).put("month", "2026-12")
        val drafted = forecastTreatmentParams("trip", "2026-12-17", form)
        assertSame(form, drafted.getJSONObject("form"))
        assertFalse(drafted.has("draft"))
        assertFalse(forecastTreatmentParams("trip", "2026-12-17", null).has("form"))

        // One category's limited Underfunded, as of this month; the single-category chips keep their
        // whole-shortfall suggestions, and every category's Quick assign stays limited.
        val preview = underfundedPreviewParams("2026-12", listOf("rent"), limit = true)
        assertEquals(true, preview.getBoolean("limitToAvailable"))
        assertEquals("rent", preview.getJSONArray("categories").getString(0))
        assertEquals(YearMonth.now().toString(), preview.getString("asOfMonth"))
        val budget = JSONObject().put("categories", JSONArray())
        assertFalse(quickAssignParams(budget, "2026-12", "spentLastMonth", listOf("rent"), limit = false).getJSONObject("action").getBoolean("limitToAvailable"))
        assertTrue(quickAssignParams(budget, "2026-12", "underfunded").getJSONObject("action").getBoolean("limitToAvailable"))
    }
}
