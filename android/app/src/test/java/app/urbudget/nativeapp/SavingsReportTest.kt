package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.rows
import app.urbudget.nativeapp.ui.text
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import java.time.LocalDate

/** The Savings & Deposits report, its card and the certificates' part of the investment reports, from the engine's own answers ([deposits]). */
class SavingsReportTest {
    private val today = LocalDate.of(2026, 10, 16)
    private val ctx by lazy { parseReportBudget(depositBudget(), today) }
    private val scope = ReportScope("2026-05", "2026-10", emptySet(), false, today, 0)

    @Before fun english() = EnglishWords.install()

    @Before fun plainAmounts() = Money.configure(JSONObject().put("currency", "USD").put("dateFormat", "iso")
        .put("numberFormat", JSONObject().put("decimal", ".").put("group", ",").put("symbol", "none")))

    @After fun resetFormat() = Money.configure(JSONObject().put("currency", "SAR"))

    @Test fun savingsWithoutInterestTrackingShowBalancesAndChange() {
        val read = JSONObject("""{"balancesOnly":true,"from":"2026-10","to":"2026-10",
            "combined":{"growth":200},"accounts":[{"accountId":"s","name":"Savings","balance":500,"growth":200}],
            "months":[{"month":"2026-10","liquid":500,"combined":500}]}""")
        val view = savingsView(read, ctx)!!
        assertTrue(view.balancesOnly)
        assertEquals(listOf("Total balance", "Change"), view.tiles.map { it.label })
        assertNull(view.earnings)
        assertFalse(savingsCard(read, ctx)!!.note.contains("earnings"))
    }

    @Test fun savingsAndCertificatesAreOneReport() {
        val view = savingsView(deposits("report"), ctx)!!
        assertEquals(listOf("Total balance", "Savings", "Term deposits", "Net earnings", "Change"), view.tiles.map { it.label })
        assertEquals(listOf("36,500.00", "15,000.00", "21,500.00"), view.tiles.take(3).map { it.value })
        // Some of the certificates back the budget: how much, and Liquidity is there beside it.
        assertEquals("15,000.00 on budget", view.tiles[2].note)
        assertTrue(depositBudget().backsBudget())
        // One stack a month, with a key to tell the two apart; no chart of earnings in months that earned nothing.
        assertEquals(listOf("2026-05", "2026-06", "2026-07", "2026-08", "2026-09", "2026-10"), view.balance.keys)
        assertEquals(listOf("Savings", "Term deposits"), view.balanceLegend.map { it.label })
        assertNull(view.earnings)
        // One savings account needs no total under it.
        assertEquals(listOf("save"), view.accounts.map { it.key })
        assertTrue(view.accounts[0].subtitle!!, view.accounts[0].subtitle!!.contains("4.1375%"))
        // The certificates in the order they end, each opening its own account.
        assertEquals(listOf("Certificate 0007" to "cd", "Certificate 0042" to "cd", "Certificate 7755" to "cb"), view.certificates.map { it.name to it.account })
        assertEquals("21,500.00", view.locked)
        assertEquals(listOf(false, false, true), view.certificates.map { it.due })
        // A monthly profit that's due, months before the certificate's own day.
        assertEquals("Payment due", view.certificates[2].standing)
        assertEquals(listOf("Emergency"), view.goals.map { it.name })
        assertEquals(4, view.estimates.size)
        assertEquals("634.28", view.projected)
    }

    @Test fun anAccountThatEarnsNothingSaysNothingOfIt() {
        fun detail(change: JSONObject.() -> Unit) = savingsView(deposits("report").apply { rows("accounts")[0].put("current", JSONObject.NULL).put("earned", 0).put("yieldPercent", 0).change() }, ctx)!!.accounts[0].subtitle
        assertNull(detail { })
        assertEquals("Closed", detail { put("archived", true) })
        assertEquals("Interest 1.00", detail { put("earned", 100).put("yieldPercent", JSONObject.NULL) })
    }

    @Test fun oneKindAloneSaysItOnce() {
        val certificates = deposits("report").apply { put("accounts", JSONArray()) }
        val view = savingsView(certificates, ctx)!!
        assertEquals(listOf("Total balance", "Net earnings", "Change"), view.tiles.map { it.label })
        assertTrue(view.balanceLegend.isEmpty())
        // A chart of one thing is in the first colour, as everywhere.
        assertEquals(listOf("deposits" to 0), view.balance.series.map { it.key to it.color })
    }

    @Test fun accountsOfNeitherKindHaveNothingToReport() {
        val none = deposits("report").apply { put("accounts", JSONArray()); getJSONObject("deposits").put("allocation", JSONArray()) }
        assertNull(savingsView(none, ctx))
        assertNull(savingsCard(none, ctx))
    }

    @Test fun theOverviewsCardIsTheLastMonthsTotal() {
        val card = savingsCard(deposits("report"), ctx)!!
        assertEquals(listOf(SAVINGS_REPORT, "36,500.00", "Net earnings 0.00"), listOf(card.report, card.figure, card.note))
        assertEquals(6, card.bars!!.series.single().values.size)
        assertTrue(ReportPlaces.any { it.id == card.report })
    }

    @Test fun certificatesWithNoInvestmentsAreTheWholeInvestmentReport() {
        val portfolio = parsePortfolio(deposits("portfolio"))
        for (id in listOf("performance", "allocation", "investIncome")) {
            val view = investmentsView(id, portfolio, ctx, scope, ReportOptions())
            assertTrue("$id: $view", view is DepositsOnlyView)
            assertEquals(id, view!!.id)
            assertFalse((view as DepositsOnlyView).part.beside)
        }
        // Each bank opens its account, over what its certificates earned in the months chosen; today's allocation says only what they hold.
        val performance = depositsPart(portfolio.deposits!!, "performance", ctx)
        assertEquals(listOf("cb", "cd"), performance.rows.map { it.key })
        assertEquals(listOf("Harbor Bank" to "15,000.00", "First National" to "6,500.00"), performance.rows.map { it.title to it.value })
        assertEquals("Total" to "21,500.00", performance.total!!.title to performance.total!!.value)
        assertTrue((performance.rows + performance.total!!).all { it.subtitle == "Net earnings 0.00" })
        assertTrue(depositsPart(portfolio.deposits!!, "allocation", ctx).rows.all { it.subtitle == null })
        // Nothing at all where there are neither.
        assertNull(investmentsView("performance", portfolio.copy(deposits = null), ctx, scope, ReportOptions()))
    }

    @Test fun besideInvestmentsThePartSaysTheRestIsOnlyThem() {
        val one = deposits("portfolio").getJSONObject("termDeposits").apply {
            getJSONObject("combined").put("brokerAccounts", 1)
            put("allocation", JSONArray().put(rows("allocation")[0].put("gain", 12_345)))
        }
        val part = depositsPart(one, "investIncome", ctx)
        assertTrue(part.beside)
        assertEquals("Net earnings +123.45", part.rows.single().subtitle)
        // One bank needs no total under it.
        assertNull(part.total)
    }

    @Test fun liquidityIsTheReportsOtherView() {
        assertEquals(SAVINGS_REPORT to LIQUIDITY_VIEW, reportPlace(LIQUIDITY_VIEW))
        assertEquals(SAVINGS_REPORT to SAVINGS_REPORT, reportPlace(SAVINGS_REPORT))
        // It's of today and the whole budget: no months, no categories.
        assertFalse(rangeApplies(LIQUIDITY_VIEW) || categoriesApply(LIQUIDITY_VIEW))
        // Only certificates in the budget lock any of its money.
        val off = depositBudget().apply { rows("accounts").first { it.text("id") == "cb" }.put("onBudget", false) }
        assertFalse(off.backsBudget())
    }

    @Test fun theFilterOffersOnlySavingsAndCertificates() {
        val budget = depositBudget()
        assertEquals(listOf("Savings" to listOf("save"), "Term deposits" to listOf("cd", "cb")), savingsFilterGroups(budget).map { g -> g.name to g.items.map { it.id } })
        budget.rows("accounts").first { it.text("id") == "cd" }.put("archived", true)
        assertEquals(listOf("Savings", "Term deposits", "Closed"), savingsFilterGroups(budget).map { it.name })
    }

    @Test fun onlyExplicitTermDepositMembershipOverridesTracking() {
        val account = JSONObject().put("kind", "tracking").put("accountType", "termDeposit")
        assertFalse(AccountTypes.onBudget(account))
        assertTrue(AccountTypes.onBudget(account.put("onBudget", true)))
        assertFalse(AccountTypes.onBudget(account.put("accountType", "investment")))
        assertTrue(AccountTypes.onBudget(account.put("kind", "cash").put("accountType", "checking")))
    }

    @Test fun importedSavingsAndExplicitOverrides() {
        val a = JSONObject().put("kind", "cash").put("source", JSONObject().put("type", "savings"))
        assertTrue(a.isSavingsAccount())
        assertFalse(a.put("accountType", "checking").isSavingsAccount())
        assertTrue(a.put("accountType", "savings").isSavingsAccount())
        assertFalse(a.put("onBudget", false).isSavingsAccount())
    }
}
