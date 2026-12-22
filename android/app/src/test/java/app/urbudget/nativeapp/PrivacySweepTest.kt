package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.AmountReveal
import app.urbudget.nativeapp.ui.LoanQuote
import app.urbudget.nativeapp.ui.categoryMoves
import app.urbudget.nativeapp.ui.forecastTreatmentHelp
import app.urbudget.nativeapp.ui.hasFigure
import app.urbudget.nativeapp.ui.spokenAmounts
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.io.File
import java.time.LocalDate

/**
 * Brief 10's sweep of the December surfaces (X07, F16; Requests 35, 36): with amounts hidden, the
 * words each surface is built from, and what a screen reader is given, carry neither of two
 * distinctive synthetic figures, and say "Amount hidden" where a figure was; with them shown, the
 * same words carry both (so each check means something).
 */
class PrivacySweepTest {
    private val big = 734_129L      // 7,341.29
    private val small = 8_617L      // 86.17
    private val figures = listOf("7,341.29", "7341.29", "86.17")

    @Before fun english() = EnglishWords.install()

    @Before fun plainAmounts() {
        AmountPrivacy.load(false)
        Money.configure(JSONObject().put("currency", "USD").put("dateFormat", "iso")
            .put("numberFormat", JSONObject().put("decimal", ".").put("group", ",").put("symbol", "none")))
    }

    @After fun reset() {
        AmountPrivacy.load(false)
        Money.configure(JSONObject().put("currency", "SAR"))
    }

    private fun assertNoFigure(what: String, text: String) {
        for (figure in figures) assertFalse("$what shows $figure while amounts are hidden: $text", text.contains(figure))
    }

    private fun assertBothFigures(what: String, text: String) {
        assertTrue("$what should show 7,341.29 while amounts show: $text", text.contains("7,341.29"))
        assertTrue("$what should show 86.17 while amounts show: $text", text.contains("86.17"))
    }

    /** [build] with amounts shown has both figures; with them hidden, neither, and a mask in their place. */
    private fun checkBoth(what: String, build: () -> String) {
        AmountPrivacy.load(false)
        assertBothFigures(what, build())
        AmountPrivacy.load(true)
        val hidden = build()
        assertNoFigure(what, hidden)
        assertTrue("$what has a mask in place of its figures: $hidden", hidden.contains(AmountPrivacy.MASK))
        AmountPrivacy.load(false)
    }

    @Test fun aScreenReaderHearsAmountHiddenNeverTheBullets() {
        AmountPrivacy.load(true)
        val line = Words[R.string.payoff_funding_of, Money.format(small, "USD"), Money.format(big, "USD"), Money.format(big - small, "USD")]
        assertNoFigure("the line", line)
        val spoken = spokenAmounts(line)
        assertFalse("bullets are never read out: $spoken", spoken.contains(AmountPrivacy.MASK))
        assertTrue(spoken.contains("Amount hidden"))
        assertNoFigure("what is read out", spoken)
        // Text without a mask is left as it is: the person's own words, and lines while amounts show.
        assertEquals("Synthetic groceries", spokenAmounts("Synthetic groceries"))
    }

    @Test fun aFieldIsMaskedOnlyWhenItHoldsAFigure() {
        assertTrue(hasFigure("7,341.29"))
        assertTrue(hasFigure("86.17"))
        assertFalse(hasFigure(""))
        assertFalse(hasFigure("   "))
        assertFalse(hasFigure("0.00"))
        assertFalse(hasFigure("0"))
        // Anything that doesn't read as an amount is kept back too, never shown by mistake.
        assertTrue(hasFigure(AmountPrivacy.MASK))
    }

    @Test fun aLoansStandingFundingReservationsAndRepairsAreMasked() {
        val open = JSONObject().put("dueDate", "2027-01-20").put("required", big + small).put("creditedRequired", small).put("requiredRemaining", big).put("status", "open")
        val quote = JSONObject().put("funded", big).put("remaining", small).put("fundingTotal", big + small)
        checkBoth("the installment and its funding") { LoanQuote.installment(open, "USD") + " " + LoanQuote.funding(quote, "USD") }
        val short = JSONObject().put("dueDate", "2027-02-20").put("status", "short").put("remaining", big).put("shortfall", small)
        checkBoth("a short reservation") { LoanQuote.reservation(short, "USD") }
        val missing = JSONObject().put("kind", "missingCharge").put("dueDate", "2027-01-20").put("estimate", big)
        AmountPrivacy.load(true)
        assertNoFigure("a missing charge", LoanQuote.repair(missing, "USD"))
    }

    @Test fun aCategorysMovesNeverReadTheirFiguresFromAnOldDescription() {
        val budget = JSONObject().put("categories", JSONArray().put(JSONObject().put("id", "c1").put("name", "Synthetic groceries")))
        // The engine's `categoryMoves` for an entry of a kind the apps don't name: its own words.
        val read = JSONObject().put("assigned", small).put("earlier", JSONObject.NULL).put("moves", JSONArray().put(JSONObject().put("index", 0)
            .put("at", "2026-12-03T10:00:00Z").put("kind", "unitemized").put("description", "Covered 7,341.29 and 86.17 from savings").put("amount", small)))
        AmountPrivacy.load(false)
        assertBothFigures("a move's description", categoryMoves(budget, read).joinToString { it.what })
        AmountPrivacy.load(true)
        val lines = categoryMoves(budget, read)
        assertEquals(listOf("Change hidden while amounts are hidden"), lines.map { it.what })
        lines.forEach { assertNoFigure("a move", it.what + " " + it.detail.orEmpty()) }
    }

    @Test fun aTargetsForecastHelpIsMasked() {
        val read = JSONObject().put("offer", true).put("automaticReason", "spendingGroup").put("supersededBy", "typed").put("everyday", big)
        AmountPrivacy.load(false)
        assertTrue(forecastTreatmentHelp(read, "automatic", "USD").contains("7,341.29"))
        AmountPrivacy.load(true)
        val hidden = forecastTreatmentHelp(read, "automatic", "USD")
        assertNoFigure("the forecast help", hidden)
        assertTrue(hidden.contains(AmountPrivacy.MASK))
    }

    @Test fun anImportsStatementChargeAndRefundAreMasked() {
        val charge = JSONObject().put("dueDate", "2027-01-20").put("estimated", big).put("replaces", JSONArray().put("loan-charge:1"))
        val refund = JSONObject().put("payee", "Synthetic grocer").put("amount", -small).put("date", "2026-12-01").put("categoryId", "c1")
        checkBoth("the statement charge and the refund") {
            statementChargeText(charge, "USD") + " " + refundText(refund, mapOf("c1" to "Synthetic groceries"), "USD")
        }
        AmountPrivacy.load(true)
        // The person's own names stay.
        assertTrue(refundText(refund, mapOf("c1" to "Synthetic groceries"), "USD").contains("Synthetic grocer"))
    }

    @Test fun aReportsRowsRingAndTilesAreMaskedButItsSharesAreNot() {
        val today = LocalDate.of(2026, 12, 17)
        val budget = JSONObject().put("currency", "USD")
            .put("categories", JSONArray().put(JSONObject().put("id", "c1").put("name", "Synthetic rent").put("group", "Bills"))
                .put(JSONObject().put("id", "c2").put("name", "Synthetic coffee").put("group", "Food")))
            .put("accounts", JSONArray()).put("transactions", JSONArray()).put("groupOrder", JSONArray())
        val month = ReportMonth("2026-11", 0, big + small, -(big + small), 0, 0, 0, 0, 0, mapOf("c1" to big, "c2" to small), emptyMap(), emptyMap())
        // With the figures the engine works out beside them: the average a day and the biggest category are amounts too.
        val data = ReportData(listOf(month), month.categories, emptyMap(), emptyList(), emptyMap(), 0, big + small, 0, null, emptyMap(), mapOf("2026-11" to null),
            figures = ReportFigures(spendingPerDay = (big + small) / 30, categoriesWithSpending = 2, biggestCategory = "c1"))
        val ctx = parseReportBudget(budget, today)
        checkBoth("the category report") {
            val view = flatCategoryView(data, ctx, today)
            (view.rows.flatMap { listOf(it.valueText, it.detail) } + view.centerValue + view.tiles.map { it.value }).joinToString(" | ")
        }
        AmountPrivacy.load(true)
        val view = flatCategoryView(data, ctx, today)
        // Shares are not amounts: they stay, as the ring and the bars do.
        assertTrue(view.rows.any { it.detail.orEmpty().endsWith("%") })
        assertEquals(listOf("Synthetic rent", "Synthetic coffee"), view.rows.map { it.label })
    }

    @Test fun aRevealShowsOneSurfaceAndEndsWithTheNextRemask() {
        AmountPrivacy.setHidden(true)
        val reveal = AmountReveal()
        assertFalse(reveal.revealed)
        reveal.reveal()
        assertTrue(reveal.revealed)
        // Under a reveal the surface writes exactly, as the edit review and the conflict sheet do.
        val shown = if (reveal.revealed) Money.exact(big, "USD") else Money.format(big, "USD")
        assertEquals("7,341.29", shown)
        assertEquals(AmountPrivacy.MASK, Money.format(big, "USD"))
        AmountPrivacy.remask()
        assertFalse(reveal.revealed)
    }

    // ---------- Source checks: what the JVM can't draw ----------

    private val sources = File("src/main/java/app/urbudget/nativeapp/ui")
    private fun source(name: String) = File(sources, name).readText()

    /**
     * Each amount field seeded from a figure of the budget (a saved plan's monthly payment, an
     * account's opening balance, a split line, a forecast's assumption, an assistant row's amount)
     * is masked until shown while amounts are hidden: its label belongs to a PrivateAmountField.
     */
    @Test fun everyAmountFieldSeededFromTheBudgetIsMaskedUntilShown() {
        val fields = listOf(
            "LoanPayoff.kt" to "R.string.payoff_each_month",
            "LoanDetails.kt" to "R.string.loan_payment_field",
            "LoanDetails.kt" to "R.string.loan_fees_field",
            "AccountsReports.kt" to "R.string.account_opening_balance",
            "AccountsReports.kt" to "R.string.reconcile_bank_balance",
            "BudgetSheets.kt" to "R.string.expected_income_field",
            "ReportsScreen.kt" to "R.string.reports_everyday_field",
            "ReportsScreen.kt" to "R.string.reports_income_field",
            "SmsSetupSection.kt" to "R.string.sms_new_account_balance",
            "TransactionsScreen.kt" to "Modifier.testTag(\"split-amount:",
            "AssistantScreen.kt" to "stringResource(R.string.amount_label), ltr = false",
        )
        val plain = mutableListOf<String>()
        for ((file, label) in fields) {
            val text = source(file)
            val at = text.indexOf(label)
            assertTrue("$label is in $file", at >= 0)
            val before = text.substring(0, at)
            val field = before.lastIndexOf("Field(")
            if (field < 0 || !before.substring(0, field).endsWith("PrivateAmount")) plain += "$file: $label"
        }
        assertEquals("amount fields seeded from the budget and shown plainly", emptyList<String>(), plain)
    }

    /**
     * "An amount you can edit shows once you tap it": the category sheet's Assigned, up on the keypad
     * to be changed, shows the figure it opened with (as PadAmount does), and masks it again once the
     * keypad is put away. Before, it stayed masked while the person typed over it.
     */
    @Test fun aCategorysAssignedShowsOnceItsUpToChange() {
        val text = source("BudgetSheets.kt")
        assertTrue(text.contains("val assignedReveal = rememberAmountReveal()"))
        assertTrue(text.contains("if (editingAssigned) assignedReveal.reveal() else assignedReveal.hide()"))
        val row = text.lines().first { it.contains("R.string.category_assigned_in") && it.contains("onClick") }
        assertTrue("tapping Assigned reveals it", row.contains("assignedReveal.reveal()"))
        assertTrue("the opened figure is masked only until revealed", text.contains("pad.fresh && !assignedReveal.revealed) money("))
    }

    /** A bank's texts are its words, figures and all: each one drawn is behind its own eye (SmsBodies, a MaskedBlock). */
    @Test fun aBanksTextsStayBehindTheirEye() {
        val text = source("SmsAnalysisReview.kt")
        val lines = text.lines()
        val bodies = lines.withIndex().filter { (_, line) -> Regex("""Text\((it|source)\.body\b""").containsMatchIn(line) }
        assertTrue("found the review's bank texts", bodies.size >= 3)
        for ((number, _) in bodies) {
            val above = lines.subList(maxOf(0, number - 4), number + 1).joinToString("\n")
            assertTrue("SmsAnalysisReview.kt:${number + 1} draws a bank text in the open", above.contains("SmsBodies(") || above.contains("MaskedBlock("))
        }
        assertTrue(text.contains("MaskedBlock(rememberAmountReveal(), stringResource(R.string.privacy_amount_hidden)"))
        val inbox = source("SmsImportScreen.kt").lines()
        val message = inbox.indexOfFirst { it.contains("Text(message.body") }
        assertTrue(message > 0)
        assertTrue("the inbox's bank texts are behind their eye",
            inbox.subList(maxOf(0, message - 8), message + 1).any { it.contains("MaskedBlock(") || it.contains("SmsBodies(") })
    }

    /** Printing an assistant report or opening its file in another app takes real figures out: each asks first while amounts are hidden. */
    @Test fun printingOrOpeningAnAssistantsFileAsksFirst() {
        val lines = source("AssistantScreen.kt").lines()
        val leaving = lines.withIndex().filter { (_, line) -> line.contains("printAssistantReport(") || line.contains("controller.spreadsheet(id, true)") ||
            line.contains("Intent.ACTION_SEND") }
        assertTrue("found print, open and share", leaving.size >= 4)
        for ((number, line) in leaving)
            assertTrue("AssistantScreen.kt:${number + 1} lets real figures out without asking", line.contains("realValues.ask(RealValues."))
    }
}
