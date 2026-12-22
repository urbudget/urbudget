package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.AmountReveal
import app.urbudget.nativeapp.ui.UiPreferences
import app.urbudget.nativeapp.ui.concealChart
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import java.io.File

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

    @Test fun hidingAmountsIsSaidEachTimeTheyGoFromShownToHiddenAndTakenBackWhenShown() = runTest {
        // Request 64: the bubble comes when they're hidden, from whichever switch; showing them again
        // takes it away rather than leave it saying they're hidden.
        assertEquals(listOf(true, false), AmountPrivacy.changes(flowOf(false, true, false)).toList())
        assertEquals(listOf(true, false, true), AmountPrivacy.changes(flowOf(false, true, true, false, true)).toList())
        // Opened with them already hidden (the first value) says nothing.
        assertEquals(emptyList<Boolean>(), AmountPrivacy.changes(flowOf(true)).toList())
        assertEquals(listOf(false), AmountPrivacy.changes(flowOf(true, false)).toList())
        assertEquals(listOf(false, true), AmountPrivacy.changes(flowOf(true, false, true)).toList())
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

    /**
     * Review 5, A5-01 (plan 8.7, X07): a file saved from the app has the real figures, so while
     * amounts are hidden every save asks first. Each document a screen saves (a CreateDocument
     * launcher) is launched only from inside `realValues.ask`, on the same line; the report drill's
     * subcategory CSV once launched straight away.
     */
    @Test fun everyFileSavedFromTheAppAsksFirstWhileAmountsAreHidden() {
        val declared = Regex("""val (\w+) = rememberLauncherForActivityResult\(ActivityResultContracts\.CreateDocument\(""")
        val sources = File("src/main/java/app/urbudget/nativeapp").walkTopDown().filter { it.extension == "kt" }.toList()
        val unasked = mutableListOf<String>()
        var launches = 0
        for (file in sources) {
            val text = file.readText()
            for (name in declared.findAll(text).map { it.groupValues[1] }.toSet()) {
                text.lines().forEachIndexed { number, line ->
                    val at = Regex("""\b$name\.launch\(""").find(line) ?: return@forEachIndexed
                    launches++
                    if (!line.substring(0, at.range.first).contains("realValues.ask(RealValues.Export)")) unasked += "${file.name}:${number + 1}"
                }
            }
        }
        assertTrue("found the app's document saves", launches >= 6)
        assertEquals("saved without asking about real amounts", emptyList<String>(), unasked)
    }

    /** Review 6 (A6-F101): an arrow between masks is lifted to their middle; beside figures it stays where it is. */
    @Test fun anArrowBetweenMasksIsLifted() {
        assertTrue(app.urbudget.nativeapp.ui.maskArrows("12.00 → 15.00").spanStyles.isEmpty())
        val masked = app.urbudget.nativeapp.ui.maskArrows("${AmountPrivacy.MASK} → ${AmountPrivacy.MASK}")
        assertEquals("••• → •••", masked.text)
        assertEquals(listOf(4 until 5), masked.spanStyles.map { it.start until it.end })
        assertEquals(androidx.compose.ui.text.style.BaselineShift(app.urbudget.nativeapp.ui.MaskArrowLift), masked.spanStyles.single().item.baselineShift)
        assertEquals(1, app.urbudget.nativeapp.ui.maskArrows("\u2068•••\u2069 ← \u2068•••\u2069").spanStyles.size)
    }

    /** Quick assign's row line, a list row's detail, lifts its arrow as the figure box does (A6-F101). */
    @Test fun quickAssignsRowLineLiftsItsArrow() {
        val mask = AmountPrivacy.MASK
        val english = Words[R.string.quick_row_detail, mask, mask, mask]
        assertEquals("••• → ••• · Available •••", english)
        val lifted = app.urbudget.nativeapp.ui.maskArrows(english)
        assertEquals(listOf(4 until 5), lifted.spanStyles.map { it.start until it.end })
        assertEquals(androidx.compose.ui.text.style.BaselineShift(app.urbudget.nativeapp.ui.MaskArrowLift), lifted.spanStyles.single().item.baselineShift)
        // Arabic's line runs the other way, with its own arrow.
        val arabic = StringFile.of("values-ar").strings.getValue("quick_row_detail").format(mask, mask, mask)
        val liftedArabic = app.urbudget.nativeapp.ui.maskArrows(arabic)
        assertEquals("←", liftedArabic.spanStyles.single().let { arabic.substring(it.start, it.end) })
    }
}
