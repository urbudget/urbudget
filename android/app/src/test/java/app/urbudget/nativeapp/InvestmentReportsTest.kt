package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.time.LocalDate

/** The reports that read holdings: the Investments group, net worth's market split, and the Balance sheet by what the money is in. */
class InvestmentReportsTest {
    private val today = LocalDate.of(2026, 10, 21)

    @Before fun english() = EnglishWords.install()

    @Before fun plainAmounts() {
        Money.configure(JSONObject().put("currency", "USD").put("dateFormat", "iso")
            .put("numberFormat", JSONObject().put("decimal", ".").put("group", ",").put("symbol", "none")))
    }

    @After fun resetFormat() { Money.configure(JSONObject().put("currency", "SAR")) }

    private fun account(id: String, name: String, kind: String, type: String = "") =
        JSONObject().put("id", id).put("name", name).put("kind", kind).put("accountType", type).put("archived", false).put("netWorth", true).put("openingBalance", 0)

    /** A budget with a bank account, two accounts with holdings, a pension nothing fills and a card. */
    private fun budget(held: List<String> = listOf("ib", "fd")) = JSONObject().put("currency", "USD")
        .put("accounts", JSONArray(listOf(account("chk", "Checking", "cash", "checking"), account("ib", "Brokerage", "tracking", "investment"),
            account("fd", "Fund platform", "tracking", "investment"), account("rt", "Pension", "tracking", "retirement"), account("visa", "Visa", "credit"))))
        .put("investments", JSONArray(held.map { JSONObject().put("accountId", it) }))

    private fun month(m: String, accounts: Map<String, Long> = emptyMap(), netWorth: Long = 0, market: Long = 0) =
        ReportMonth(m, 0, 0, 0, maxOf(0L, netWorth), 0, netWorth, 0, 0, emptyMap(), emptyMap(), accounts, market)

    private fun data(months: List<ReportMonth>, opening: Map<String, Long>) =
        ReportData(months, emptyMap(), emptyMap(), emptyList(), emptyMap(), 0, 0, 0, null, opening, months.associate { it.month to null })

    /** The engine's `investmentsReport`, written to the shape the engine and the three apps agreed (the plan's Appendix A). */
    private val wire = """
    {
      "from": "2026-08", "to": "2026-10",
      "total": { "start": 100000, "end": 150000, "put": 30000, "gain": 20000, "rate": 0.16, "yearly": null, "days": 92 },
      "months": [
        { "month": "2026-08", "value": 110000, "gain": 10000, "put": 0, "byAccount": { "ib": 110000 }, "start": 100000, "putIn": 100000, "cumulativeGain": 10000 },
        { "month": "2026-09", "value": 135000, "gain": 5000, "put": 20000, "byAccount": { "ib": 115000, "fd": 20000 }, "start": 110000, "putIn": 120000, "cumulativeGain": 15000 },
        { "month": "2026-10", "value": 150000, "gain": 5000, "put": 10000, "byAccount": { "ib": 128000, "fd": 22000 }, "start": 135000, "putIn": 130000, "cumulativeGain": 20000 }
      ],
      "accounts": [ {
        "accountId": "ib", "source": "ibkr", "sourceAccount": "U1234567", "asOf": "2026-10-20", "joined": "2025-11-14",
        "start": 100000, "end": 128000, "put": 10000, "gain": 18000, "rate": 0.17, "estimatedDays": 2, "missing": ["Transfers"], "sparse": false,
        "startParts": { "month": "2026-07", "asOf": "2026-07-31", "byKind": [ { "key": "Stocks", "value": 60000 }, { "key": "Bonds", "value": 30000 } ], "cash": 8000, "accrued": 2000, "rest": 0 },
        "endParts": { "month": "2026-10", "asOf": "2026-10-20",
          "byKind": [ { "key": "Stocks", "value": 90000 }, { "key": "Options", "value": -2000 }, { "key": "Holdings", "value": 5000 } ], "cash": 30000, "accrued": 3000, "rest": 2000 }
      }, {
        "accountId": "fd", "source": "file", "sourceAccount": "positions.csv", "asOf": "2026-10-19", "joined": "2026-09-05",
        "start": 0, "end": 22000, "put": 20000, "gain": 2000, "rate": null, "estimatedDays": 0, "missing": [], "sparse": true,
        "startParts": null,
        "endParts": { "month": "2026-10", "asOf": "2026-10-19", "byKind": [ { "key": "Funds", "value": 20000 } ], "cash": 2000, "accrued": 0, "rest": 0 }
      } ],
      "allocation": {
        "asOf": "2026-10-19", "total": 150000, "count": 4, "cash": 32000, "accrued": 3000, "cost": 86500, "unrealised": 21500, "unrealisedRate": 0.2486,
        "largestShare": 0.6, "topFiveShare": 0.7566, "net": 148000, "positiveTotal": 150000, "balance": 148000, "difference": 0, "cashShare": 0.2133,
        "byKind": [ { "key": "Stocks", "value": 90000, "positive": 90000, "negative": 0, "share": 0.6 }, { "key": "Funds", "value": 20000, "positive": 20000, "negative": 0, "share": 0.1333 },
          { "key": "Holdings", "value": 5000, "positive": 5000, "negative": 0, "share": 0.0333 }, { "key": "Options", "value": -2000, "positive": 0, "negative": -2000, "share": 0 } ],
        "kinds": [ { "key": "Stocks", "value": 90000, "positive": 90000, "negative": 0, "share": 0.6 }, { "key": "Cash", "value": 32000, "positive": 32000, "negative": 0, "share": 0.2133 },
          { "key": "Funds", "value": 20000, "positive": 20000, "negative": 0, "share": 0.1333 }, { "key": "Other investments", "value": 5000, "positive": 5000, "negative": 0, "share": 0.0333 },
          { "key": "Accrued", "value": 3000, "positive": 3000, "negative": 0, "share": 0.02 }, { "key": "Options", "value": -2000, "positive": 0, "negative": -2000, "share": 0 } ],
        "byAccount": [ { "key": "ib", "value": 128000, "positive": 128000, "negative": 0, "share": 0.8533 }, { "key": "fd", "value": 22000, "positive": 22000, "negative": 0, "share": 0.1467 } ],
        "byCurrency": [ { "key": "USD", "value": 130000, "positive": 130000, "negative": 0, "share": 0.8667 }, { "key": "EUR", "value": 20000, "positive": 20000, "negative": 0, "share": 0.1333 } ]
      },
      "holdings": [
        { "key": "US0378331005", "symbol": "AAPL", "name": "Apple", "group": "Stocks", "one": "Stock", "currency": "USD", "value": 90000, "cost": 70000, "gain": 20000, "rate": 0.2857, "share": 0.6, "accounts": ["ib"] },
        { "key": "IE00B4L5Y983", "symbol": "IWDA", "name": "World fund", "group": "Funds", "one": "Fund", "currency": "EUR", "value": 20000, "cost": 18000, "gain": 2000, "rate": 0.1111, "share": 0.1333, "accounts": ["fd", "ib"] },
        { "key": "MYST USD", "symbol": "", "name": "Mystery", "group": "Holdings", "one": "", "currency": "USD", "value": 5000, "cost": null, "gain": null, "rate": null, "share": 0.0333, "accounts": ["ib"] },
        { "key": "SPY P", "symbol": "SPY 18DEC26 710 P", "name": "SPY put", "group": "Options", "one": "Option", "currency": "USD", "value": -2000, "cost": -1500, "gain": -500, "rate": null, "share": null, "accounts": ["ib"] }
      ],
      "income": {
        "months": [ { "month": "2026-08", "dividends": 400, "interest": 100, "tax": -60, "fees": 0, "other": 0 },
          { "month": "2026-09", "dividends": 0, "interest": 100, "tax": 0, "fees": -50, "other": 0 },
          { "month": "2026-10", "dividends": 800, "interest": 100, "tax": -120, "fees": 0, "other": 0 } ],
        "dividends": 1200, "interest": 300, "tax": -180, "fees": -50, "other": 0, "yield": 0.0123,
        "earned": 1500, "commissionsByMonth": null, "costs": -230, "net": 1270,
        "commissions": [ { "accountId": "ib", "from": "2025-10-21", "to": "2026-10-20", "amount": -700 } ],
        "reporting": ["ib"], "silent": ["fd"],
        "byAccount": [ { "accountId": "ib", "dividends": 1200, "interest": 300, "tax": -180, "fees": -50, "other": 0, "commissions": -700, "untied": 0, "incomeReported": true,
          "earned": 1500, "costs": -230, "net": 1270 } ]
      },
      "unfilled": ["rt"]
    }
    """

    private fun portfolio(change: (JSONObject) -> Unit = {}) = parsePortfolio(JSONObject(wire).also(change))

    /** Balances at the end of July and of October, the range the portfolio above covers. */
    private val report = data(listOf(month("2026-08"), month("2026-09"),
        month("2026-10", accounts = mapOf("chk" to 60000L, "ib" to 128000L, "fd" to 22000L, "rt" to 41000L, "visa" to -5000L))),
        opening = mapOf("chk" to 50000L, "ib" to 100000L, "fd" to 0L, "rt" to 40000L, "visa" to -10000L))

    @Test fun thePortfolioParsesFromTheEnginesShape() {
        val p = portfolio()
        assertEquals("2026-08" to "2026-10", p.from to p.to)
        assertEquals(PortfolioTotal(100000, 150000, 30000, 20000, 0.16, null, 92), p.total)
        assertEquals(listOf(110000L, 135000L, 150000L), p.months.map { it.value })
        assertEquals(mapOf("fd" to 20000L, "ib" to 115000L), p.months[1].byAccount)
        val (broker, file) = p.accounts
        assertEquals(listOf("Transfers"), broker.missing)
        assertEquals(2, broker.estimatedDays)
        // What can't be known arrives as null, and stays unknown.
        assertNull(file.rate)
        assertTrue(file.sparse)
        assertEquals("2026-09-05", file.joined)
        assertEquals(86500L, p.allocation.cost)
        assertEquals(0.6, p.allocation.largestShare!!, 0.0)
        // Every parts list stays in the order the engine sent it (it sorts them, allocation.rs).
        assertEquals(listOf("USD", "EUR"), p.allocation.byCurrency.map { it.key })
        assertEquals(listOf("fd", "ib"), p.holdings[1].accounts)
        assertNull(p.holdings[2].cost)
        assertNull(p.holdings[3].share)
        assertEquals(IncomeMonth("2026-09", 0, 100, 0, -50, 0), p.income.months[1])
        assertEquals(0.0123, p.income.yield!!, 0.0)
        assertEquals(listOf(Commission("ib", "2025-10-21", "2026-10-20", -700)), p.income.commissions)
        assertEquals(listOf("ib") to listOf("fd"), p.income.reporting to p.income.silent)
        assertEquals(listOf(AccountIncome("ib", 1200, 300, -180, -50, 0, -700, 0, true, 1500, -230, 1270)), p.income.byAccount)
        assertEquals(listOf(1500L, -230L, 1270L), listOf(p.income.earned, p.income.costs, p.income.net))
        assertNull(p.income.commissionsByMonth)
        assertEquals(listOf(100000L, 120000L, 130000L) to listOf(10000L, 15000L, 20000L), p.months.map { it.putIn } to p.months.map { it.cumulativeGain })
        assertEquals(listOf("Stocks", "Cash", "Funds", "Other investments", "Accrued", "Options"), p.allocation.kinds.map { it.key })
        assertEquals(SharePart("Options", -2000, 0.0), p.allocation.kinds.last())
        assertEquals(0.2133, p.allocation.cashShare!!, 0.0)
        // An engine that knows nothing of trades says nothing of them.
        assertNull(p.total.realised)
        assertTrue(p.months.all { it.realised == null } && p.accounts.all { it.realised == null } && p.income.months.all { it.commissions == null })
        assertTrue(p.income.byHolding.isEmpty())
        assertEquals(listOf("rt"), p.unfilled)
        // An older engine's months carry no market figure: it reads as none.
        assertEquals(0L, parseReport(JSONObject().put("months", JSONArray().put(JSONObject().put("month", "2026-10")))).months.single().market)
        assertEquals(250L, parseReport(JSONObject().put("months", JSONArray().put(JSONObject().put("month", "2026-10").put("market", 250)))).months.single().market)
    }

    @Test fun theInvestmentsGroupShowsOnlyWithHoldings() {
        assertTrue(holdingAccountIds(budget(emptyList())).isEmpty())
        // An entry for an account that's gone doesn't count.
        assertEquals(setOf("ib"), holdingAccountIds(budget(listOf("ib", "deleted"))))
        val ctx = parseReportBudget(budget(), today)
        assertEquals(setOf("ib", "fd"), ctx.holdings)
        // The investment reports' account filter lists only the accounts with holdings, in the engine's groups (accountView's reportGroup).
        val groups = mapOf("ib" to "tracking", "fd" to "closed")
        assertEquals(listOf("Brokerage", "Fund platform"), accountFilterGroups(ctx, { groups[it] ?: "budget" }, budgetOnly = false, holdingsOnly = true).flatMap { it.items }.map { it.label })
        assertEquals(5, accountFilterGroups(ctx, { groups[it] ?: "budget" }, budgetOnly = false).flatMap { it.items }.size)
        assertEquals(3, accountFilterGroups(ctx, { groups[it] ?: "budget" }, budgetOnly = true).flatMap { it.items }.size)
        assertTrue(accountFilterGroups(ctx, { null }, budgetOnly = false).isEmpty())
    }

    @Test fun netWorthsChangeSplitsIntoMarketsAndEverythingElse() {
        val ctx = parseReportBudget(JSONObject().put("currency", "USD").put("accounts", JSONArray(listOf(account("a1", "All", "tracking")))), today)
        // Supply the monthly and range changes that the engine sends alongside balances.
        fun report(markets: List<Long>, share: Long? = null): ReportData {
            val changes = listOf(200L, 500L, -100L)
            val months = listOf("2026-08" to 1000L, "2026-09" to 1500L, "2026-10" to 1400L).mapIndexed { i, (name, worth) ->
                month(name, mapOf("a1" to worth), worth, markets[i]).copy(
                    netWorthChange = changes[i], otherChange = changes[i] - markets[i])
            }
            return data(months, mapOf("a1" to 800L)).copy(
                figures = ReportFigures(openingNetWorth = 800, netWorthChange = 600, market = markets.sum(), marketShare = share))
        }
        val plain = netWorthView(report(listOf(0, 0, 0)), ctx, emptySet())
        // The engine's share of the change markets made, in thousandths of a percent: 100 of 600.
        val split = netWorthView(report(listOf(300, -200, 0), 16_667), ctx, emptySet())
        // A budget without investments sees what it always did.
        assertEquals(listOf("Grew", "Shrank"), plain.change.series.map { it.label })
        assertEquals(4, plain.tiles.size)
        assertEquals(listOf("Market Change", "Other Changes"), split.change.series.map { it.label })
        assertEquals(listOf("Market Change", "Other Changes"), split.changeLegend.map { it.label })
        assertEquals(listOf(300.0, -200.0, 0.0), split.change.series[0].values)
        assertEquals(listOf(-100.0, 700.0, -100.0), split.change.series[1].values)
        // The two add up to the one series there was, month by month.
        fun sums(view: NetWorthView) = view.change.keys.indices.map { i -> view.change.series.sumOf { it.values[i] } }
        assertEquals(listOf(200.0, 500.0, -100.0), sums(plain))
        assertEquals(sums(plain), sums(split))
        assertEquals("+5.00", split.change.readouts[1].last().value)
        assertEquals(plain.tiles, split.tiles.take(4))
        assertEquals(Tile("Market Change", "+1.00", "16.7% of the change", Tone.Positive), split.tiles[4])
        // Markets against the change's direction are no share of it: the engine has none.
        assertNull(netWorthView(report(listOf(-300, 0, 0)), ctx, emptySet()).tiles[4].note)
    }

    /** A line of the statement, as the engine sends it: an account whole, or a part of one ("<account>:<part>"). */
    private fun line(key: String, section: String, part: String, start: Long?, end: Long, asOf: String? = null) = JSONObject().put("key", key)
        .put("accountId", key.substringBefore(':')).put("section", section).put("part", part).put("asOf", asOf ?: JSONObject.NULL)
        .put("start", start ?: JSONObject.NULL).put("end", end)
    private fun total(section: String, start: Long?, end: Long) = JSONObject().put("section", section).put("start", start ?: JSONObject.NULL).put("end", end)
    private fun span(start: Long, end: Long) = JSONObject().put("start", start).put("end", end)
    private fun JSONArray.objects() = (0 until length()).map { getJSONObject(it) }

    /**
     * The engine's `balanceSheet` for [report] over the portfolio [p] (balance_sheet.rs): the brokerage spread over what
     * it held at each end, the fund platform (nothing in it at the start) over its fund and cash, the pension nothing fills whole.
     */
    private fun sheet(wire: JSONObject = JSONObject(this.wire), change: (JSONObject) -> Unit = {}): BalanceSheetData {
        val json = JSONObject().put("from", "2026-08").put("to", "2026-10")
            .put("assets", JSONArray(listOf(
                line("chk", "cash", "whole", 50000, 60000),
                line("ib:kind:Stocks", "Stocks", "kind", 60000, 90000, "2026-10-20"),
                line("ib:kind:Options", "Options", "kind", 0, -2000, "2026-10-20"),
                line("ib:kind:Other investments", "Other investments", "kind", 0, 5000, "2026-10-20"),
                line("ib:cash", "brokerCash", "cash", 8000, 30000, "2026-10-20"),
                line("ib:accrued", "accruedIncome", "accrued", 2000, 3000, "2026-10-20"),
                line("ib:rest", "Other investments", "rest", 0, 2000, "2026-10-20"),
                line("ib:kind:Bonds", "Bonds", "kind", 30000, 0, "2026-07-31"),
                line("fd:kind:Funds", "Funds", "kind", 0, 20000, "2026-10-19"),
                line("fd:cash", "brokerCash", "cash", 0, 2000, "2026-10-19"),
                line("rt", "Other investments", "whole", 40000, 41000))))
            .put("debts", JSONArray(listOf(line("visa", "creditCards", "whole", 10000, 5000))))
            .put("apart", JSONArray())
            .put("sections", JSONObject()
                .put("assets", JSONArray(listOf(total("cash", 50000, 60000), total("brokerCash", 8000, 32000), total("Stocks", 60000, 90000), total("Funds", 0, 20000), total("Bonds", 30000, 0),
                    total("Options", 0, -2000), total("Other investments", 40000, 48000), total("accruedIncome", 2000, 3000))))
                .put("debts", JSONArray(listOf(total("creditCards", 10000, 5000)))))
            .put("totals", JSONObject().put("assets", span(190000, 251000)).put("debts", span(10000, 5000)).put("netWorth", span(180000, 246000)))
            .put("startUnknown", JSONArray()).put("unsplit", JSONArray()).put("mixed", JSONArray()).put("stocksAndFunds", JSONObject.NULL).put("crossed", false)
            .put("cash", JSONObject().put("liquid", 92000).put("budget", 60000).put("broker", 32000).put("other", 0).put("showBroker", true).put("covered", JSONObject.NULL))
            .put("investments", JSONObject().put("start", 100000).put("put", 30000).put("gain", 20000).put("end", 150000)
                .put("firstTracked", JSONArray(listOf(JSONObject().put("accountId", "fd").put("joined", "2026-09-05")))).put("balances", 50000).put("difference", 0))
            .put("held", JSONObject()).put("portfolio", wire)
            // Each account's own start (the engine's: what it held, with what it owed its broker), the pension's unknown.
            .put("byAccount", JSONArray(listOf("chk" to 50000L, "ib" to 100000L, "fd" to 0L).map { (id, start) -> JSONObject().put("accountId", id).put("start", start) }))
        change(json)
        return parseBalanceSheet(json)
    }

    @Test fun theBalanceSheetParsesFromTheEnginesShape() {
        val s = sheet()
        assertEquals("2026-08" to "2026-10", s.from to s.to)
        assertEquals(SheetLine("ib:kind:Bonds", "ib", "Bonds", "kind", "2026-07-31", 30000, 0), s.assets[7])
        assertEquals(SheetLine("rt", "rt", "Other investments", "whole", "", 40000, 41000), s.assets.last())
        assertEquals(listOf(SectionTotal("cash", 50000, 60000), SectionTotal("brokerCash", 8000, 32000)), s.assetSections.take(2))
        assertEquals(listOf(SheetSpan(190000, 251000), SheetSpan(10000, 5000), SheetSpan(180000, 246000)), listOf(s.totalAssets, s.totalDebts, s.netWorth))
        assertEquals(CashOnHand(92000, 60000, 32000, 0, true, null), s.cash)
        assertEquals(InvestmentChange(100000, 30000, 20000, 150000, listOf("fd" to "2026-09-05"), 50000, 0), s.investments)
        assertEquals(listOf("ib", "fd"), s.portfolio!!.accounts.map { it.accountId })
        // What can't be known arrives as null, and stays unknown.
        val unknown = sheet { json ->
            json.getJSONArray("assets").getJSONObject(1).put("start", JSONObject.NULL)
            json.getJSONObject("cash").put("covered", JSONObject().put("tenths", 25).put("months", 3).put("moreThanTenYears", false))
            json.put("investments", JSONObject.NULL).put("portfolio", JSONObject.NULL).put("stocksAndFunds", -500).put("held", JSONObject().put("Stocks", JSONArray(listOf("US0378331005"))))
        }
        assertNull(unknown.assets[1].start)
        assertEquals(Coverage(25, 3, false), unknown.cash.covered)
        assertTrue(unknown.investments == null && unknown.portfolio == null)
        assertEquals(-500L, unknown.stocksAndFunds)
        assertEquals(mapOf("Stocks" to listOf("US0378331005")), unknown.held)
    }

    @Test fun theBalanceSheetShowsTheEnginesStatementByWhatTheMoneyIsIn() {
        val ctx = parseReportBudget(budget(), today)
        val view = balanceSheetView(sheet(), ctx, LocalDate.of(2026, 11, 20))
        fun row(key: String) = view.statement.first { it.key == key }

        assertEquals(listOf("2,460.00", "2,510.00", "50.00"), view.tiles.map { it.value })
        assertEquals("+660.00 in this period", view.tiles[0].note)
        // Cash on hand is the Cash and bank section with the cash at brokers.
        assertEquals("920.00", view.cash.total)
        assertEquals(listOf("Budget Cash", "Broker Cash"), view.cash.rows.map { it.title })

        // How the investments changed, in the Performance report's words, adding up to their value; the fund platform
        // was first tracked in September, so its value then counts as money put in, and the footnote says so.
        assertEquals(listOf("Start" to "1,000.00", "Net Contributions" to "+300.00", "Gain" to "+200.00", "End" to "1,500.00"),
            view.change.map { it.title to it.value })
        assertEquals(listOf(Tone.None, Tone.None, Tone.Positive, Tone.None), view.change.map { it.tone })
        assertEquals(RowStyle.Total, view.change.last().style)
        assertEquals("+500.00", view.changeTotal)
        assertEquals("First valued in this period, with that value counted as net contributions: Fund\u00A0platform\u00A0(2026-09-05).", view.changeNote)
        assertTrue(view.performance != null)
        // Where the accounts' balances moved by other than the investments' figures, the footnote says by how much.
        val moved = balanceSheetView(sheet { it.getJSONObject("investments").put("balances", 52000).put("difference", 2000).put("firstTracked", JSONArray()) },
            ctx, LocalDate.of(2026, 11, 20))
        assertEquals("In the statement their balances changed by +520.00, a difference of +20.00.", moved.changeNote)
        // No account with holdings: no change, and no performance.
        val none = balanceSheetView(sheet { it.put("investments", JSONObject.NULL).put("portfolio", JSONObject.NULL) }, ctx, today)
        assertTrue(none.change.isEmpty() && none.changeNote == null && none.performance == null && none.securities.isEmpty())

        // The sections in the engine's order, each with its figures and its share of what's owned.
        assertEquals(listOf("Cash and bank", "Cash at brokers", "Stocks", "Funds", "Bonds", "Options", "Other investments", "Accrued income"),
            view.statement.filter { it.key.startsWith("s:Assets:") }.map { it.title })
        assertEquals("600.00" to "From 500.00 · Change 100.00 · 23.9%", row("s:Assets:cash").let { it.value to it.subtitle })
        assertEquals("320.00" to "From 80.00 · Change 240.00 · 12.7%", row("s:Assets:brokerCash").let { it.value to it.subtitle })
        assertEquals("480.00" to "From 400.00 · Change 80.00 · 19.1%", row("s:Assets:Other investments").let { it.value to it.subtitle })
        assertEquals("From 400.00 · Change 10.00 · 16.3%", row("a:rt").subtitle)
        assertEquals("-20.00", row("a:ib:kind:Options").value)
        // A part says what of the account it is; what's left over is the move since the prices' day.
        assertEquals(listOf("Cash at Brokerage", "Brokerage", "Accrued income at Brokerage", "Brokerage · Activity Since 2026-10-20"),
            listOf("a:ib:cash", "a:ib:kind:Stocks", "a:ib:accrued", "a:ib:rest").map { row(it).title })
        assertTrue(view.statement.none { it.style == RowStyle.Note })
        assertTrue(view.loans.isEmpty())

        // By account: each account's own start and change, its parts under it, cash first and what's left last.
        val broker = view.byAccount.dropWhile { it.key != "group:ib" }.drop(1).takeWhile { it.style == RowStyle.Child }
        assertEquals(listOf("Cash at brokers", "Stocks", "Bonds", "Options", "Other investments", "Accrued income", "Other investments"), broker.map { it.title })
        assertEquals(listOf("a:ib:cash", "a:ib:kind:Stocks", "a:ib:kind:Bonds", "a:ib:kind:Options", "a:ib:kind:Other investments", "a:ib:accrued", "a:ib:rest"),
            broker.map { it.key })
        assertEquals("1,280.00" to "From 1,000.00 · Change 280.00 · 51.0%", view.byAccount.single { it.key == "group:ib" }.let { it.value to it.subtitle })
        // The accounts, then what's owed by section as the statement has it.
        assertEquals(listOf("group:chk", "group:ib", "group:fd", "group:rt", "s:Liabilities:creditCards"), view.byAccount.filter { it.style == RowStyle.Group }.map { it.key })
    }

    @Test fun moneyBorrowedFromABrokerIsOwedBesideAllOfWhatTheAccountHolds() {
        val ctx = parseReportBudget(budget(), today)
        // The broker lent 200.00 by the end of October: a line of its own among the debts.
        fun lent(start: Long? = 0, wire: JSONObject = JSONObject(this.wire)) = sheet(wire = wire) { json ->
            json.getJSONArray("debts").put(line("ib:margin", "linesOfCredit", "margin", start, 20000))
            json.getJSONObject("sections").getJSONArray("debts").put(total("linesOfCredit", start, 20000))
            json.getJSONObject("totals").put("assets", span(190000, 271000)).put("debts", span(10000, 25000))
        }
        val past = LocalDate.of(2026, 11, 20)
        val view = balanceSheetView(lent(), ctx, past)
        fun row(view: BalanceSheetView, key: String) = view.statement.first { it.key == key }
        assertEquals(Triple("Margin loan at Brokerage", "200.00", "From 0.00 · Change 200.00 · 80.0%"), row(view, "a:ib:margin").let { Triple(it.title, it.value, it.subtitle) })
        assertEquals("Lines of credit" to "200.00", row(view, "s:Liabilities:linesOfCredit").let { it.title to it.value })
        // A margin loan has no loan details: only loans tracked outside the budget open them.
        assertTrue(view.loans.isEmpty())

        // Where what the account held at the start isn't kept, neither is what it owed: the line says its share of what's owed.
        val unknown = balanceSheetView(lent(start = null), ctx, past)
        assertEquals("80.0% of debts", row(unknown, "a:ib:margin").subtitle)
        assertEquals("80.0% of debts", row(unknown, "s:Liabilities:linesOfCredit").subtitle)
        assertEquals("From 100.00 · Change -50.00 · 20.0%", row(unknown, "s:Liabilities:creditCards").subtitle)

        // Ending this month, the loan says what the cash is in.
        val cash = JSONObject(wire).also { it.getJSONArray("accounts").getJSONObject(0).put("cash", JSONArray(listOf(
            JSONObject().put("currency", "USD").put("amount", "100.00").put("value", 10000),
            JSONObject().put("currency", "EUR").put("amount", "-277.80").put("value", -30000)))) }
        assertEquals("100.00 USD · -277.80 EUR\nFrom 0.00 · Change 200.00 · 80.0%", row(balanceSheetView(lent(wire = cash), ctx, today), "a:ib:margin").subtitle)
        assertEquals("From 0.00 · Change 200.00 · 80.0%", row(balanceSheetView(lent(wire = cash), ctx, past), "a:ib:margin").subtitle)
    }

    @Test fun aLoanOpensItsOwnLineAndWhatsLeftOutOfNetWorthIsApart() {
        val ctx = parseReportBudget(budget(), today)
        val view = balanceSheetView(sheet { json ->
            json.getJSONArray("debts").put(line("home", "mortgages", "whole", 0, 0)).put(line("car", "loans", "whole", 0, 0)).put(line("tab", "otherDebts", "whole", 0, 0))
            json.put("apart", JSONArray(listOf(line("rt", "Other investments", "whole", 40000, 41000)))).put("crossed", true)
        }, ctx, today)
        assertEquals(mapOf("a:home" to "home", "a:car" to "car", "a:tab" to "tab"), view.loans)
        assertEquals("Pension · other investments" to "From 400.00 · Change 10.00", view.statement.single { it.key == "x:rt" }.let { it.title to it.subtitle })
        assertTrue(view.help.endsWith("whatever their type."))
    }

    @Test fun aStartThatIsntKeptShowsOnlyItsShare() {
        val ctx = parseReportBudget(budget(), today)
        val view = balanceSheetView(sheet { json ->
            val assets = json.getJSONArray("assets").objects().filter { it.getString("key") != "ib:kind:Bonds" }
            assets.filter { it.getString("key").startsWith("ib:") }.forEach { it.put("start", JSONObject.NULL) }
            json.put("assets", JSONArray(assets))
            val sections = json.getJSONObject("sections").getJSONArray("assets").objects().filter { it.getString("section") != "Bonds" }
            sections.filter { it.getString("section") !in listOf("cash", "Funds") }.forEach { it.put("start", JSONObject.NULL) }
            json.getJSONObject("sections").put("assets", JSONArray(sections))
            json.put("startUnknown", JSONArray(listOf("ib")))
        }, ctx, today)
        fun row(key: String) = view.statement.first { it.key == key }
        // Each of the account's lines, and every section holding one, has no start and no change: it says its share of what's owned.
        assertEquals("35.9% of assets", row("a:ib:kind:Stocks").subtitle)
        assertEquals("12.0% of assets", row("a:ib:cash").subtitle)
        assertEquals("12.7% of assets", row("s:Assets:brokerCash").subtitle)
        // The bank's start is known, whatever isn't of the broker's cash.
        assertEquals("From 500.00 · Change 100.00 · 23.9%", row("s:Assets:cash").subtitle)
        assertEquals("35.9% of assets", row("s:Assets:Stocks").subtitle)
        // A section without one keeps its figures, and the totals are the engine's.
        assertEquals("From 0.00 · Change 200.00 · 8.0%", row("s:Assets:Funds").subtitle)
        assertEquals("From 1,900.00 · Change 610.00", row("t:Assets").subtitle)
        assertEquals("From 1,800.00 · Change 660.00", row("__net").subtitle)
        assertEquals(listOf("Start and change not shown by type, because what was held then isn't kept: Brokerage (1,000.00)."),
            view.statement.filter { it.style == RowStyle.Note }.map { it.title })
        // By account, the account still has its own start, from the report's balances.
        assertEquals("From 1,000.00 · Change 280.00 · 51.0%", view.byAccount.single { it.key == "group:ib" }.subtitle)
    }

    @Test fun anAccountThatCantBeSplitGoesWholeUnderOtherInvestments() {
        val ctx = parseReportBudget(budget(), today)
        val view = balanceSheetView(sheet { json ->
            val assets = json.getJSONArray("assets").objects().filter { !it.getString("key").startsWith("fd:") }.toMutableList()
            assets.add(assets.size - 1, line("fd", "Other investments", "whole", 0, 22000))
            json.put("assets", JSONArray(assets))
            json.getJSONObject("sections").put("assets", JSONArray(listOf(total("cash", 50000, 60000), total("brokerCash", 8000, 30000), total("Stocks", 60000, 90000), total("Bonds", 30000, 0),
                total("Options", 0, -2000), total("Other investments", 40000, 70000), total("accruedIncome", 2000, 3000))))
            json.put("unsplit", JSONArray(listOf("fd")))
        }, ctx, today)
        val fund = view.statement.first { it.key == "a:fd" }
        assertEquals("Fund platform" to "220.00", fund.title to fund.value)
        assertEquals("From 0.00 · Change 220.00 · 8.8%", fund.subtitle)
        val other = view.statement.indexOfFirst { it.key == "s:Assets:Other investments" }
        assertTrue(view.statement.indexOf(fund) > other && view.statement.none { it.key == "s:Assets:Funds" })
        assertEquals("700.00", view.statement[other].value)
        assertEquals("Not broken down, because what was held then isn't kept: Fund platform.", view.statement.last { it.style == RowStyle.Note }.title)
    }

    @Test fun whereFundsAndStocksCantBeToldApartTheirChangeTogetherIsSaid() {
        val ctx = parseReportBudget(budget(), today)
        fun notes(together: Long?) = balanceSheetView(sheet { it.put("mixed", JSONArray(listOf("ib"))).put("stocksAndFunds", together ?: JSONObject.NULL) }, ctx, today)
            .statement.filter { it.style == RowStyle.Note }.map { it.title }
        assertEquals(listOf("Stocks and funds together rose 312.40"), notes(31240))
        assertEquals(listOf("Stocks and funds together fell 5.00"), notes(-500))
        // Nothing to say when they came out even, or when the engine has no figure for them.
        assertTrue(notes(0).isEmpty() && notes(null).isEmpty())
    }

    @Test fun performanceLaysOutThePortfolio() {
        val ctx = parseReportBudget(budget(), today)
        val view = performanceView(portfolio(), ctx, today)!!
        assertEquals(listOf("Current Value", "Gain", "Total Return", "Net Contributions"), view.tiles.map { it.label })
        assertEquals(listOf("1,500.00", "+200.00", "+16.0%", "+300.00"), view.tiles.map { it.value })
        assertEquals(listOf("Prices from 2026-10-19", "over 3 months", null, null), view.tiles.map { it.note })
        assertEquals(listOf("Brokerage", "Fund platform"), view.value.series.map { it.label })
        assertEquals(listOf(0.0, 20000.0, 22000.0), view.value.series[1].values)
        // The line is what was there to begin with and what was put in since, and the gain so far is the room above it.
        assertEquals(listOf(100000.0, 120000.0, 130000.0), view.value.line?.values)
        assertEquals(listOf(10000.0, 15000.0, 20000.0), view.cumulative?.series?.single()?.values)
        assertEquals(listOf("Brokerage", "Fund platform", "Net Contributions"), view.valueLegend.map { it.label })
        assertEquals(listOf("+100.00" to "Gain"), view.gains!!.readouts[0].map { it.value to it.label })
        val (broker, file) = view.accounts
        assertEquals("Interactive\u00A0Brokers\u00A0· Start\u00A01,000.00\u00A0· Net\u00A0Contributions\u00A0+\u2060100.00", broker.line)
        assertEquals(listOf("1,280.00", "+180.00", "+17.0%", "ib"), listOf(broker.value, broker.gain, broker.rate, broker.open))
        assertEquals("Positions\u00A0file\u00A0· Start\u00A00.00\u00A0· Net\u00A0Contributions\u00A0+\u2060200.00", file.line)
        assertNull(file.rate)
        assertEquals(listOf(0, 1), view.accounts.map { it.color })
        assertEquals(listOf("lacking", "estimated", "sparse", "unfilled"), view.notes.map { it.key })
        assertEquals("Valued only when updated, so a gain shows in the month of the next update: Fund platform.", view.notes[2].text)
        assertEquals("Not counted here, because nothing keeps them up to date: Pension." to "rt", view.notes[3].let { it.text to it.setUp })
        // A range that ended before this month is a value on that day, and prices a few days old are said.
        val past = performanceView(portfolio(), ctx, LocalDate.of(2026, 11, 20))!!
        assertEquals(Tile("Ending Value", "1,500.00", "end of October 2026"), past.tiles[0])
        assertTrue(performanceView(portfolio(), ctx, LocalDate.of(2026, 10, 30))!!.notes.any { it.key == "stale" })
        // With no account chosen there is nothing to show.
        assertNull(performanceView(portfolio { it.put("accounts", JSONArray()) }, ctx, today))
    }

    @Test fun currencyOffsetKeepsItsGrossBarAndNetAmount() {
        val p = portfolio()
        // Cash in euros and a put sold in euros net to nothing; the ring and the share count the cash.
        val allocation = p.allocation.copy(positiveTotal = 30000L, byCurrency = listOf(
            SharePart("USD", 20000, 0.6667, positive = 20000),
            SharePart("EUR", 0, 0.3333, positive = 10000),
        ))
        val view = allocationView(p.copy(allocation = allocation), parseReportBudget(budget(), today), "currency", today)!!
        val euro = view.bars.single { it.key == "EUR" }
        assertEquals("0.00", euro.valueText)
        assertEquals("33%", euro.detail)
        assertEquals(0.5f, euro.fraction, 0.0001f)
        assertEquals(10000L, view.slices.single { it.key == "EUR" }.value)
    }

    @Test fun oldResponsesHaveNoEmptyMeasureOrGroupingAndCommissionOnlyAccountsAreNamed() {
        val ctx = parseReportBudget(budget(), today)
        val p = portfolio()
        val legacy = p.copy(months = p.months.map { it.copy(rate = null) })
        assertNull(performanceView(legacy, ctx, today)!!.returns)
        val allocation = allocationView(legacy, ctx, "type", today)!!
        assertFalse(allocation.hasType)
        assertEquals("kind", allocation.by)
        val cost = AccountIncome("fd", 0, 0, 0, 0, 0, commissions = -420, incomeReported = false, costs = -420, net = -420)
        val income = investIncomeView(p.copy(income = p.income.copy(byAccount = p.income.byAccount + cost)), ctx)!!
        val row = income.accounts.single { it.key == "a:fd" }
        assertEquals("Trade costs only", row.subtitle)
        assertEquals("-4.20", row.value)
    }

    @Test fun aShortOnlyPortfolioHasNoPositiveShares() {
        val p = portfolio()
        val allocation = p.allocation.copy(total = 0, positiveTotal = 0, net = -2000, count = 1,
            cash = 0, largestShare = null, topFiveShare = null, cashShare = null,
            components = listOf(Component("ib", "Options", "Put option", "USD", -2000)), kinds = listOf(SharePart("Options", -2000, 0.0)))
        val short = p.copy(holdings = p.holdings.filter { it.value < 0 }, allocation = allocation)
        val view = allocationView(short, parseReportBudget(budget(), today), "kind", today)!!
        assertTrue(view.slices.isEmpty())
        assertEquals("-20.00", view.bars.single().valueText)
        assertEquals(listOf("—", "—", "—"), view.tiles.drop(1).map { it.value })
        assertNull(view.tiles[1].note)
        assertNull(view.holdings.single().share)
    }

    @Test fun accountSelectionUsesMembershipOnOlderReportsWithoutPositions() {
        val ctx = parseReportBudget(budget(), today)
        val allocation = allocationView(portfolio(), ctx, "account", today)!!
        assertEquals(listOf("Apple", "World fund", "Mystery", "SPY put"), allocation.holdingsIn("ib").map { it.name })
        val fund = allocation.holdingsIn("fd").single()
        assertEquals("World fund", fund.name)
        assertEquals(20000L, fund.amount)
        assertTrue(fund.line!!.contains("Fund platform, Brokerage"))
        assertTrue(allocation.holdingsIn("rt").isEmpty())
        assertEquals("", allocation.securities.getValue("MYST USD").what)
        assertEquals("Fund platform, Brokerage", allocation.securities.getValue("IE00B4L5Y983").note)
    }

    @Test fun onlyUnsignedStatementBarsMirrorInArabic() {
        val positive = SheetBar(0f, .25f)
        assertEquals(positive, positive.forLayout(false))
        assertEquals(SheetBar(1f, .75f), positive.forLayout(true))
        val signed = SheetBar(.2f, 0f)
        assertEquals(signed, signed.forLayout(true))
        assertEquals(SheetBar(1f, 0f), SheetBar(1f, 0f).forLayout(true))
    }

    @Test fun allocationMergesWhatTheAccountsHold() {
        val ctx = parseReportBudget(budget(), today)
        val view = allocationView(portfolio(), ctx, "kind", today)!!
        assertEquals(listOf("4", "60%", "76%", "21%"), view.tiles.map { it.value })
        assertEquals("Apple", view.tiles[1].note)
        assertEquals("Prices from 2026-10-19", view.asOf)
        // Cash and income still to be paid are kinds too; an option sold is listed and is no share.
        // What no source gave a kind for is "Other investments", as on the Balance sheet.
        assertEquals(listOf("Stocks", "Cash", "Funds", "Other investments", "Accrued"), view.slices.map { it.label })
        assertEquals(view.slices.map { it.label } + "Options", view.bars.map { it.label })
        assertEquals(listOf("60%", "21%", "13%", "3%", "2%"), view.slices.map { it.share })
        assertEquals("Options" to "—", view.bars.last().let { it.label to it.detail })
        assertEquals(listOf("Brokerage", "Fund platform"), allocationView(portfolio(), ctx, "account", today)!!.slices.map { it.label })
        assertEquals(listOf("USD", "EUR"), allocationView(portfolio(), ctx, "currency", today)!!.slices.map { it.label })
        // The ring and bars show the parts in the engine's order: nothing here sorts them again.
        val sentFirst = allocationView(portfolio { json ->
            val sent = json.getJSONObject("allocation").getJSONArray("byCurrency")
            json.getJSONObject("allocation").put("byCurrency", JSONArray(listOf(sent.getJSONObject(1), sent.getJSONObject(0))))
        }, ctx, "currency", today)!!
        assertEquals(listOf("EUR", "USD"), sentFirst.bars.map { it.label })
        assertEquals("4 holdings", view.holdingsAside)
        assertEquals("Unrealized Gain +215.00 · Return on Cost +24.9%", view.onCost)
        // Before the next sync names what each one is, a holding is called by its kind's singular; an option's long code is left out.
        assertEquals(listOf("Stock · AAPL · Brokerage", "Fund · IWDA · Fund platform, Brokerage", "Other investments · Brokerage", "Option · Brokerage"),
            view.holdings.map { it.line })
        assertEquals(listOf("AAPL", "IWDA", "MYSTER", "SPY"), view.holdings.map { it.mark })
        assertEquals(listOf("60%", "13%", "3%", null), view.holdings.map { it.share })
        assertEquals(listOf("+28.6%", "+11.1%", null, null), view.holdings.map { it.rate })
        // A holding wears its kind's colour in the ring.
        assertEquals(view.slices.first { it.key == "Funds" }.color, view.holdings[1].color)
        assertEquals(view.slices.first { it.label == "Other investments" }.color, view.holdings[2].color)
        // Holdings of both unnamed kinds are one part of the ring, as the engine adds them up, and a holding of either is in it.
        val both = allocationView(portfolio {
            it.getJSONObject("allocation").getJSONArray("kinds").getJSONObject(3).put("value", 6000).put("positive", 6000)
            it.getJSONArray("holdings").getJSONObject(2).put("group", "Other holdings")
        }, ctx, "kind", today)!!
        assertEquals(1, both.bars.count { it.label == "Other investments" })
        assertEquals("60.00", both.bars.first { it.label == "Other investments" }.valueText)
        assertEquals(listOf("Mystery"), both.holdingsIn("Other investments").map { it.name })
        // The accounts' prices are from different days, so each is dated.
        assertEquals(listOf("Brokerage" to "2026-10-20", "Fund platform" to "2026-10-19"), view.prices.map { it.title to it.value })
    }

    @Test fun aPartOfTheRingFindsTheHoldingsInIt() {
        val ctx = parseReportBudget(budget(), today)
        // By kind: what no source gave a kind for is Other investments, its holding with it.
        val kinds = allocationView(portfolio(), ctx, "kind", today)!!
        assertEquals(listOf("Mystery"), kinds.holdingsIn("Other investments").map { it.name })
        assertEquals(listOf("Apple"), kinds.holdingsIn("Stocks").map { it.name })
        assertEquals(listOf("SPY put"), kinds.holdingsIn("Options").map { it.name })
        assertEquals(4, kinds.holdingsIn(null).size)
        // By type: a holding of no named type is in its kind's part, as the engine adds them up.
        val types = allocationView(named { json -> json.getJSONObject("allocation").put("byInstrument", JSONArray(listOf(
            JSONObject().put("key", "Stock").put("parent", "Stocks").put("value", 90000).put("positive", 90000).put("share", .6),
            JSONObject().put("key", "ETF").put("parent", "Funds").put("value", 20000).put("positive", 20000).put("share", .1333),
            JSONObject().put("key", "Holdings").put("parent", "Holdings").put("value", 5000).put("positive", 5000).put("share", .0333),
            JSONObject().put("key", "Put option").put("parent", "Options").put("value", -2000).put("negative", -2000).put("share", 0)))) },
            ctx, "type", today)!!
        assertEquals(listOf("Mystery"), types.holdingsIn("Holdings").map { it.name })
        assertEquals(listOf("World fund"), types.holdingsIn("ETF").map { it.name })
        // Every part of the ring has its holdings, under the keys its rows have.
        assertTrue(types.bars.all { types.holdingsIn(it.key).isNotEmpty() })
        val currencies = allocationView(portfolio(), ctx, "currency", today)!!
        assertEquals(listOf("World fund"), currencies.holdingsIn("EUR").map { it.name })
        assertEquals(listOf("Apple", "Mystery", "SPY put"), currencies.holdingsIn("USD").map { it.name })
    }

    @Test fun incomeAndCostsAddUp() {
        val ctx = parseReportBudget(budget(), today)
        val view = investIncomeView(portfolio(), ctx)!!
        assertEquals(listOf("Dividends & Interest", "Fees, Tax & Commissions", "Net", "Income Yield"), view.tiles.map { it.label })
        // A statement's commissions as one figure have dates of their own: they're said under the totals, not in them.
        assertEquals(listOf("+15.00", "-2.30", "+12.70", "1.2%"), view.tiles.map { it.value })
        assertEquals("Period income over average value (not annualized)", view.tiles[3].note)
        // Only what has a figure is charted: what arrived goes up, what was paid goes down.
        assertEquals(listOf("Dividends", "Interest", "Tax Withheld", "Account Fees"), view.chart!!.series.map { it.label })
        assertEquals(listOf(-60.0, 0.0, -120.0), view.chart!!.series[2].values)
        assertEquals("+4.40", view.chart!!.readouts[0].last().value)
        assertEquals(listOf("dividends", "interest", "tax", "fees", "__net", "statement:0"), view.lines.map { it.key })
        assertEquals("-7.00" to "Brokerage · 2025-10-21 to 2026-10-20", view.lines[5].let { it.value to it.subtitle })
        assertEquals("Aug 2026 – Oct 2026", view.dates)
        assertEquals(listOf("No income or costs reported: Fund platform."), view.notes.map { it.text })
        // One account reporting is the totals already: it has no row of its own.
        assertTrue(view.accounts.isEmpty())
        // When no account reports income, the note is all there is to say.
        val silent = investIncomeView(portfolio { it.getJSONObject("income").put("reporting", JSONArray()).put("commissions", JSONArray()).put("silent", JSONArray(listOf("ib", "fd"))) }, ctx)!!
        assertTrue(silent.tiles.isEmpty() && silent.chart == null && silent.lines.isEmpty())
        assertEquals("No income or costs reported: Brokerage, Fund platform.", silent.notes.single().text)
    }

    /**
     * The engine's own answer for the budget the engine and the three apps share
     * (shared/fixtures/investments-report.json): what it writes is what these reports read. The
     * figures are the engine's to change, so what's checked is how they hang together.
     */
    @Test fun theSharedFixtureBuildsEveryReport() {
        val fixtures = java.io.File("../../shared/fixtures")
        val budget = JSONObject(java.io.File(fixtures, "investments-report.json").readText()).getJSONObject("budget")
        val p = parsePortfolio(JSONObject(java.io.File(fixtures, "investments-report-expected.json").readText()))
        val ctx = parseReportBudget(budget, today)
        assertEquals(ctx.holdings, p.accounts.mapTo(HashSet()) { it.accountId })
        assertTrue(p.accounts.isNotEmpty() && p.months.isNotEmpty() && p.holdings.isNotEmpty())
        // The months are the accounts added up, and the range's figures the months'.
        p.months.forEach { m -> assertEquals(m.month, m.value, m.byAccount.values.sum()) }
        assertEquals(p.total.gain, p.months.sumOf { it.gain })
        assertEquals(p.total.end - p.total.start, p.total.put + p.total.gain)

        val performance = performanceView(p, ctx, today)!!
        assertEquals(p.months.size, performance.value.keys.size)
        assertEquals((p.total.end - p.total.gain).toDouble(), performance.value.line!!.values.last()!!, 0.0)
        assertEquals(p.accounts.map { ctx.accountName(it.accountId) }, performance.accounts.map { it.name })
        assertTrue(performance.notes.any { it.key == "unfilled" && it.setUp == p.unfilled.single() })
        val allocation = allocationView(p, ctx, "kind", today)!!
        assertEquals(p.allocation.total, allocation.slices.sumOf { it.value })
        assertEquals(p.holdings.map { it.name }, allocation.holdings.map { it.name })
        assertEquals(p.accounts.size, allocationView(p, ctx, "account", today)!!.bars.size)
        val income = investIncomeView(p, ctx)!!
        // More than one account reports income here: each has its row, adding up to the totals, with its commissions under it.
        assertEquals(p.income.reporting, p.income.byAccount.map { it.accountId })
        assertEquals(p.income.dividends + p.income.interest + p.income.tax + p.income.fees + p.income.other,
            p.income.byAccount.sumOf { it.dividends + it.interest + it.tax + it.fees + it.other })
        assertEquals(p.income.reporting.map { "a:$it" }, income.accounts.filter { it.style != RowStyle.Child }.map { it.key })
        assertEquals(p.income.commissions.size, income.accounts.count { it.key.startsWith("c:") })
        assertEquals("85.00", income.accounts.single { it.key == "untied:broker" }.value)
        assertEquals(income.accounts.indexOfFirst { it.key == "a:broker" } + 1, income.accounts.indexOfFirst { it.key == "untied:broker" })
        val august = performance.monthRows.getValue("2026-08")
        assertTrue(august.all { it.rateValue == null && it.amount == p.months[7].byAccount[it.key] })
        val trading = allocationView(p, ctx, "account", today)!!.holdingsIn("trading")
        val vwra = trading.single { it.name == "World fund" }
        assertTrue(vwra.bar > 0f && vwra.share != null)
        assertEquals(700000L, vwra.amount)
        assertEquals(50000L, vwra.sign)
        assertEquals(50000.0 / 650000, vwra.rateValue!!, 1e-9)
        assertEquals("2026-11-17", p.allocation.balanceOn)
        assertEquals(20000L, p.allocation.reconcile.single { it.accountId == "euro" }.moved)
        assertTrue(allocationView(p, ctx, "currency", today)!!.bars.first { it.key == "USD" }.detail!!.contains("85%"))
        assertEquals(-30000L, august.single { it.key == "broker" }.sign)
        assertEquals(30000L, august.single { it.key == "trading" }.sign)
        assertEquals(1000000L, p.months.single { it.month == "2026-08" }.put)
        assertEquals(10357000L, p.allocation.net)
        assertEquals(10377000L, p.allocation.balance)
        val fund = allocation.securities.values.single { it.what.contains("VWRA") }
        assertEquals("7,000.00", fund.positions.single { it.key == "trading" }.value)
        assertEquals("Cost 6,500.00", fund.positions.single { it.key == "trading" }.subtitle!!.split(" · ").single { it.startsWith("Cost") })
        assertEquals("37.5%", fund.facts.single { it.key == "share" }.value)
        assertTrue(fund.facts.single { it.key == "share" }.subtitle!!.startsWith("Long Holdings Total "))
        assertEquals("gain", fund.facts.first().key)
        assertEquals("+500.00", fund.factsByAccount.getValue("trading").first { it.key == "gain" }.value)
        assertTrue(fund.datesByAccount.getValue("trading").contains("2026-11-17"))
        assertTrue(allocationView(p, ctx, "type", today)!!.ofParent.getValue("ETF").contains("Funds"))
        assertTrue(income.holdings.first { it.title.contains("NVIDIA", ignoreCase = true) || it.subtitle.orEmpty().contains("NVDA") }.subtitle.orEmpty().contains("2026"))
        assertTrue(allocationView(p, ctx, "type", today)!!.bars.any { it.key == "ETF" })
        assertEquals(1, income.lines.count { it.key == "commissions" })
        // The fixture's trading account lists its trades: realized gains, commissions by month and dividends by holding.
        assertEquals(p.months.mapNotNull { it.realised }.sum(), p.total.realised)
        assertTrue(performance.tiles[1].note!!.startsWith("Realized "))
        val byMonth = p.income.commissionsByMonth!!
        assertTrue(byMonth != 0L)
        assertEquals(p.income.months.map { (it.commissions ?: 0L).toDouble() }, income.chart!!.series.first { it.label == "Trade Commissions" }.values)
        assertEquals(ctx.signed(byMonth), income.lines.first { it.key == "commissions" }.value)
        assertEquals(p.income.byHolding.map { it.name }, income.holdings.map { it.title })
        // Each account's row is the engine's net for it, and the totals are the engine's.
        assertEquals(7200L, p.income.net)
        assertEquals(p.income.byAccount.map { ctx.signed(it.net) }, income.accounts.filter { it.style != RowStyle.Child }.map { it.value })
        assertEquals(ctx.signed(p.income.net), income.lines.first { it.key == "__net" }.value)
        assertEquals(listOf(p.income.earned, p.income.costs, p.income.net).map { ctx.signed(it) }, income.tiles.take(3).map { it.value })
        assertTrue(income.notes.single().text.startsWith("No income or costs reported: "))

        // Net worth over the same range lists each account's value in a month.
        val last = p.months.last()
        val balances = data(listOf(month(last.month, accounts = last.byAccount)), opening = p.accounts.associate { it.accountId to it.start })
        val netWorth = netWorthView(balances, ctx, emptySet(), p)
        assertTrue(netWorth.monthRows.getValue(last.month).any { it.key == "trading" })
    }

    @Test fun incomeAndCostsAreSaidByAccountWhenSeveralReport() {
        val ctx = parseReportBudget(budget(), today)
        val view = investIncomeView(portfolio {
            it.getJSONObject("income").put("reporting", JSONArray(listOf("ib", "fd"))).put("silent", JSONArray())
                .put("byAccount", JSONArray(listOf(
                    accountIncome("ib", 1000, 300, -150, -50, commissions = -700),
                    accountIncome("fd", 200, 0, -30, 0))))
        }, ctx)!!
        // Each account's row: what it earned and what it was charged; then its statement's commissions, dated, on their own line.
        assertEquals(listOf("a:ib", "c:ib:0", "a:fd"), view.accounts.map { it.key })
        val (broker, traded, fund) = view.accounts
        assertEquals(listOf("Brokerage", "+11.00", "Dividends & Interest +13.00 · Fees, Tax & Commissions -2.00"), listOf(broker.title, broker.value, broker.subtitle))
        assertEquals(listOf("Trade Commissions", "-7.00", "2025-10-21 to 2026-10-20"), listOf(traded.title, traded.value, traded.subtitle))
        assertEquals(RowStyle.Child, traded.style)
        assertEquals(listOf("Fund platform", "+1.70", "Dividends & Interest +2.00 · Fees, Tax & Commissions -0.30"), listOf(fund.title, fund.value, fund.subtitle))
        // The accounts' rows add up to the net (11.00 and 1.70).
        assertEquals("+12.70", view.lines.last().value)
        assertEquals(listOf("dividends", "interest", "tax", "fees", "__net"), view.lines.map { it.key })
        assertTrue(view.notes.isEmpty())
    }

    /** An account's income and costs as the engine sends them: costs leave out a statement's one figure for commissions, which has dates of its own. */
    private fun accountIncome(id: String, dividends: Long, interest: Long, tax: Long, fees: Long, commissions: Long? = null, byMonth: Long = 0) = JSONObject()
        .put("accountId", id).put("dividends", dividends).put("interest", interest).put("tax", tax).put("fees", fees).put("other", 0)
        .put("commissions", commissions ?: JSONObject.NULL).put("untied", 0).put("incomeReported", true)
        .put("earned", dividends + interest).put("costs", tax + fees + byMonth).put("net", dividends + interest + tax + fees + byMonth)

    /** The engine's figures from a statement that lists its trades and names the holdings its dividends came from. */
    private fun traded() = portfolio {
        it.getJSONObject("total").put("realised", 1700)
        it.getJSONArray("accounts").getJSONObject(0).put("realised", 1700)
        it.getJSONArray("months").getJSONObject(2).put("realised", 1700)
        val income = it.getJSONObject("income")
        // The account's commissions come by month now, so its statement's one figure is gone.
        income.put("commissions", JSONArray()).put("commissionsByMonth", -200).put("costs", -430).put("net", 1070)
        income.getJSONArray("byAccount").put(0, accountIncome("ib", 1200, 300, -180, -50, commissions = -200, byMonth = -200))
        listOf(JSONObject.NULL, -120, -80).forEachIndexed { i, paid -> income.getJSONArray("months").getJSONObject(i).put("commissions", paid) }
        income.put("byHolding", JSONArray((1..12).map { n ->
            JSONObject().put("key", "K$n").put("symbol", if (n == 2) "" else "S$n").put("name", "Holding $n").put("dividends", 1300 - n * 100).put("tax", if (n == 1) -180 else 0)
                .put("value", if (n == 1) 90000 else JSONObject.NULL).put("yield", if (n == 1) 0.0133 else JSONObject.NULL)
        }))
    }

    @Test fun tradesAddRealisedGainsAndCommissionsByMonth() {
        val ctx = parseReportBudget(budget(), today)
        val p = traded()
        assertEquals(1700L, p.total.realised)
        assertEquals(listOf(null, null, 1700L), p.months.map { it.realised })
        assertEquals(listOf(1700L, null), p.accounts.map { it.realised })
        assertEquals(listOf(null, -120L, -80L), p.income.months.map { it.commissions })
        // The Gain tile says how much of the gain was taken by selling.
        assertEquals(Tile("Gain", "+200.00", "Realized +17.00", Tone.Positive), performanceView(p, ctx, today)!!.tiles[1])
        val view = investIncomeView(p, ctx)!!
        // Commissions are a series of the chart, and are in the month's total and the range's.
        assertEquals(listOf("Dividends", "Interest", "Tax Withheld", "Account Fees", "Trade Commissions"), view.chart!!.series.map { it.label })
        assertEquals(listOf(0.0, -120.0, -80.0), view.chart!!.series.last().values)
        assertEquals("-0.70", view.chart!!.readouts[1].last().value)
        assertEquals(listOf("+15.00", "-4.30", "+10.70"), view.tiles.take(3).map { it.value })
        assertEquals(listOf("dividends", "interest", "tax", "fees", "commissions", "__net"), view.lines.map { it.key })
        assertEquals("-2.00" to null, view.lines[4].let { it.value to it.subtitle })
        assertEquals("+10.70", view.lines.last().value)
        // Each account's row counts the commissions its months list; one whose statement gives them as one figure has it on a dated line under it.
        val split = investIncomeView(portfolio { json ->
            val income = json.getJSONObject("income").put("reporting", JSONArray(listOf("ib", "fd"))).put("silent", JSONArray())
                .put("commissionsByMonth", -200).put("costs", -430).put("net", 1070)
            income.getJSONArray("commissions").getJSONObject(0).put("accountId", "fd")
            income.getJSONArray("months").getJSONObject(1).put("commissions", -200)
            income.put("byAccount", JSONArray(listOf(
                accountIncome("ib", 1000, 300, -150, -50, commissions = -200, byMonth = -200),
                accountIncome("fd", 200, 0, -30, 0, commissions = -700))))
        }, ctx)!!
        assertEquals(listOf("a:ib", "a:fd", "c:fd:0"), split.accounts.map { it.key })
        assertEquals("+9.00" to "Dividends & Interest +13.00 · Fees, Tax & Commissions -4.00", split.accounts[0].let { it.value to it.subtitle })
        assertEquals("+1.70" to "Dividends & Interest +2.00 · Fees, Tax & Commissions -0.30", split.accounts[1].let { it.value to it.subtitle })
        assertEquals("-7.00" to "2025-10-21 to 2026-10-20", split.accounts[2].let { it.value to it.subtitle })
        assertEquals("+10.70", split.lines.last().value)
        // What's known by month is in the totals; another account's statement figure is said under them, with its dates.
        val both = investIncomeView(portfolio { json ->
            json.getJSONObject("income").put("commissionsByMonth", -120).put("costs", -350).put("net", 1150).getJSONArray("months").getJSONObject(1).put("commissions", -120)
        }, ctx)!!
        assertEquals("-1.20", both.lines.first { it.key == "commissions" }.value)
        assertEquals(listOf("commissions", "__net", "statement:0"), both.lines.takeLast(3).map { it.key })
        assertEquals("-7.00", both.lines.last().value)
    }

    @Test fun dividendsAreListedByHolding() {
        val ctx = parseReportBudget(budget(), today)
        val p = traded()
        assertEquals(HoldingIncome("K1", "S1", "Holding 1", 1200, -180, 90000, 0.0133), p.income.byHolding.first())
        assertNull(p.income.byHolding[1].value)
        val view = investIncomeView(p, ctx)!!
        // Every holding is there, largest first as the engine sends them; the screen shows ten and folds the rest.
        assertEquals(12, view.holdings.size)
        assertEquals(listOf("Holding 1", "+12.00", "S1 · Tax Withheld -1.80"), view.holdings[0].let { listOf(it.title, it.value, it.subtitle) })
        // No tax withheld and no symbol leave nothing to say under the name; no yield is shown for a holding.
        assertEquals(listOf("Holding 2", "+11.00", null), view.holdings[1].let { listOf(it.title, it.value, it.subtitle) })
        assertEquals("S3", view.holdings[2].subtitle)
        assertEquals(12, view.holdings.map { it.key }.toSet().size)
        assertTrue(investIncomeView(portfolio(), ctx)!!.holdings.isEmpty())
    }

    /** What a sync on a build that names instruments and own-currency amounts brings: the same portfolio, with them. */
    private fun named(change: (JSONObject) -> Unit = {}) = portfolio { json ->
        val holdings = json.getJSONArray("holdings")
        holdings.getJSONObject(0).put("instrument", "Stock").put("amount", "900.00")
        holdings.getJSONObject(1).put("instrument", "ETF").put("amount", "18540.00")
        holdings.getJSONObject(3).put("instrument", "Put option").put("amount", "-20.00")
        val currencies = json.getJSONObject("allocation").getJSONArray("byCurrency")
        currencies.getJSONObject(0).put("amount", "1300.00")
        currencies.getJSONObject(1).put("amount", "18540.00")
        json.getJSONArray("accounts").getJSONObject(0).put("cash", JSONArray(listOf(
            JSONObject().put("currency", "USD").put("amount", "250.00").put("value", 25000),
            JSONObject().put("currency", "EUR").put("amount", "46.30").put("value", 5000))))
        json.getJSONArray("accounts").getJSONObject(1).put("cash", JSONArray(listOf(JSONObject().put("currency", "USD").put("amount", "20.00").put("value", 2000))))
        change(json)
    }

    @Test fun whatsHeldIsNamedWithItsOwnCurrency() {
        val p = named()
        assertEquals(listOf("Stock" to "900.00", "ETF" to "18540.00", "" to null, "Put option" to "-20.00"), p.holdings.map { it.instrument to it.amount })
        assertEquals(listOf("1300.00", "18540.00"), p.allocation.byCurrency.map { it.amount })
        assertEquals(listOf(CashAmount("USD", "250.00", 25000), CashAmount("EUR", "46.30", 5000)), p.accounts[0].cash)
        // Stored before the engine kept them: no instrument, no own amount, no cash by currency.
        val old = portfolio()
        assertTrue(old.holdings.all { it.instrument.isEmpty() && it.amount == null })
        assertTrue(old.allocation.byCurrency.all { it.amount == null } && old.accounts.all { it.cash.isEmpty() })

        // An own-currency amount keeps its currency's decimals as the engine gives them, grouped as the budget writes amounts.
        assertEquals("61,476.00 USD", HoldingsPage.amountIn("61476.00", "usd"))
        assertEquals("1.250 KWD", HoldingsPage.amountIn("1.250", "KWD"))
        assertEquals("150,000 JPY", HoldingsPage.amountIn("150000", "JPY"))
        assertEquals("-4,000.00 EUR", HoldingsPage.amountIn("-4000.00", "EUR"))
        // It's said only where it adds something: not in the budget's own currency, and not when it isn't known.
        assertNull(HoldingsPage.ownAmount("900.00", "USD", "USD"))
        assertNull(HoldingsPage.ownAmount(null, "EUR", "USD"))
        assertNull(HoldingsPage.ownAmount("5.00", "", "USD"))
        assertEquals("18,540.00 EUR", HoldingsPage.ownAmount("18540.00", "EUR", "USD"))

        // What it is: the engine's names, the kinds' singulars for the rest, and a stored holding's kind until the next sync.
        assertEquals(listOf("ETF", "Put option", "Government bond", "Stock", "Fund"), listOf("ETF", "Put option", "Government bond", "Stock", "Fund").map(HoldingsPage::instrumentName))
        assertEquals("ETF", HoldingsPage.instrument(JSONObject().put("instrument", "ETF").put("one", "Stock")))
        assertEquals("Stock", HoldingsPage.instrument(JSONObject().put("one", "Stock")))
        assertNull(HoldingsPage.instrument(JSONObject().put("instrument", JSONObject.NULL).put("one", "")))

        // Allocation: each holding's line, and each currency's own amount under it.
        val ctx = parseReportBudget(budget(), today)
        val allocation = allocationView(p, ctx, "kind", today)!!
        assertEquals(listOf("Stock · AAPL · Brokerage", "ETF · IWDA · 18,540.00 EUR · Fund platform, Brokerage", "Other investments · Brokerage",
            "Put option · Brokerage"), allocation.holdings.map { it.line })
        // A symbol is there when it adds to the title and is twelve characters or fewer, as on an account's own page.
        assertEquals("AAPL", HoldingsPage.shownSymbol("AAPL", "Apple"))
        assertEquals("T 4 02/15/34", HoldingsPage.shownSymbol("T 4 02/15/34", "Treasury note"))
        assertNull(HoldingsPage.shownSymbol("AAPL 261218C00250000", "AAPL 18DEC26 250 C"))
        assertNull(HoldingsPage.shownSymbol("BUND", "BUND"))
        assertNull(HoldingsPage.shownSymbol("", "Mystery"))
        assertEquals(listOf(null, "18,540.00 EUR"), allocationView(p, ctx, "currency", today)!!.bars.map { it.note })
        assertTrue(allocation.bars.all { it.note == null })
    }

    /** The holdings the engine lists in place of the sections' lines of a kind, for a range ending this month. */
    private val heldNow = JSONObject().put("Stocks", JSONArray(listOf("US0378331005"))).put("Funds", JSONArray(listOf("IE00B4L5Y983")))
        .put("Options", JSONArray(listOf("SPY P"))).put("Other investments", JSONArray(listOf("MYST USD")))

    /** [named], as the engine sends it inside its statement, the fund platform's part of the world fund said by account. */
    private fun namedWire(change: (JSONObject) -> Unit = {}) = JSONObject(wire).also { json ->
        json.getJSONArray("accounts").getJSONObject(0).put("cash", JSONArray(listOf(
            JSONObject().put("currency", "USD").put("amount", "250.00").put("value", 25000),
            JSONObject().put("currency", "EUR").put("amount", "46.30").put("value", 5000))))
        json.getJSONArray("accounts").getJSONObject(1).put("cash", JSONArray(listOf(JSONObject().put("currency", "USD").put("amount", "20.00").put("value", 2000))))
        val holdings = json.getJSONArray("holdings")
        holdings.getJSONObject(0).put("instrument", "Stock").put("amount", "900.00")
        holdings.getJSONObject(1).put("instrument", "ETF").put("amount", "18540.00").put("byAccount", JSONArray(listOf(JSONObject().put("accountId", "fd")
            .put("asOf", "2026-10-19").put("value", 20000).put("currency", "EUR").put("amount", "18540.00").put("cost", 18000).put("gain", 2000).put("rate", 0.1111).put("share", 0.1333))))
        holdings.getJSONObject(3).put("instrument", "Put option").put("amount", "-20.00")
        change(json)
    }

    @Test fun theBalanceSheetEndingThisMonthListsWhatsHeld() {
        val ctx = parseReportBudget(budget(), today)
        val view = balanceSheetView(sheet(namedWire()) { it.put("held", heldNow) }, ctx, today)
        fun row(key: String) = view.statement.first { it.key == key }
        fun section(name: String): List<FigureRow> {
            val from = view.statement.indexOfFirst { it.key == "s:Assets:$name" }
            return view.statement.drop(from + 1).takeWhile { it.style == RowStyle.Child || it.style == RowStyle.More }
        }
        // Each investment section lists the holdings themselves, largest first, with what they are, their symbol and their own-currency amount;
        // two accounts hold investments, so each line says which.
        assertEquals(listOf(Triple("Apple", "900.00", "Stock · AAPL · Brokerage")), section("Stocks").map { Triple(it.title, it.value, it.subtitle) })
        assertEquals(listOf(Triple("World fund", "200.00", "ETF · IWDA · 18,540.00 EUR · Fund platform, Brokerage")), section("Funds").map { Triple(it.title, it.value, it.subtitle) })
        assertEquals(listOf(Triple("SPY put", "-20.00", "Put option · Brokerage")), section("Options").map { Triple(it.title, it.value, it.subtitle) })
        // What the holdings don't explain stays one line for the account, and so does an account nothing breaks down.
        assertEquals(listOf("Mystery", "Brokerage · Activity Since 2026-10-20", "Pension"), section("Other investments").map { it.title })
        assertEquals("Brokerage", section("Other investments").first().subtitle)
        // A kind nothing is held of any more keeps the account's line, with its start.
        assertEquals(listOf("a:ib:kind:Bonds"), section("Bonds").map { it.key })
        // Cash at the broker says how much of each currency, then its figures; cash all in the budget's currency doesn't.
        assertEquals("250.00 USD · 46.30 EUR\nFrom 80.00 · Change 220.00 · 12.0%", row("a:ib:cash").subtitle)
        assertEquals("From 0.00 · Change 20.00 · 0.8%", row("a:fd:cash").subtitle)
        // By account, a kind's line is what the account holds of each holding of that kind; the holding opens its details.
        val fund = view.byAccount.single { it.key.startsWith("position:fd:") }
        assertEquals(listOf("World fund", "200.00", "fd", "IE00B4L5Y983"), listOf(fund.title, fund.value, fund.positionAccount, fund.security))
        assertTrue("IE00B4L5Y983" in view.securities)
        // A range that ended before this month keeps the accounts' lines.
        val past = balanceSheetView(sheet(namedWire()) { it.put("held", heldNow) }, ctx, LocalDate.of(2026, 11, 20))
        assertTrue(past.statement.none { it.key.startsWith("held:") } && past.byAccount.none { it.security != null } && past.securities.isEmpty())
        assertEquals(listOf("a:ib:kind:Stocks"), past.statement.filter { it.key.startsWith("a:ib:kind:Stocks") }.map { it.key })
        assertEquals("From 80.00 · Change 220.00 · 12.0%", past.statement.first { it.key == "a:ib:cash" }.subtitle)
        // Old data lists the holdings too, by their kind's singular, with no own-currency amounts.
        val old = balanceSheetView(sheet { it.put("held", heldNow) }, ctx, today)
        assertEquals("Fund · IWDA · Fund platform, Brokerage", old.statement.first { it.title == "World fund" }.subtitle)
        assertEquals("From 80.00 · Change 220.00 · 12.0%", old.statement.first { it.key == "a:ib:cash" }.subtitle)
        // A section the engine lists no holdings for keeps its account lines.
        val off = balanceSheetView(sheet(namedWire()) { it.put("held", JSONObject(heldNow.toString()).also { held -> held.remove("Stocks") }) }, ctx, today)
        assertTrue(off.statement.any { it.key == "a:ib:kind:Stocks" } && off.statement.none { it.title == "Apple" })
        assertTrue(off.statement.any { it.title == "World fund" })
    }

    @Test fun aSectionOfManyHoldingsFoldsToSix() {
        val ctx = parseReportBudget(budget(), today)
        val many = namedWire { json ->
            json.put("holdings", JSONArray((1..10).map { n ->
                JSONObject().put("key", "K$n").put("symbol", "S$n").put("name", "Stock $n").put("group", "Stocks").put("one", "Stock").put("instrument", "Stock")
                    .put("currency", "USD").put("value", 9000).put("accounts", JSONArray(listOf("ib")))
            } + listOf(JSONObject().put("key", "M").put("symbol", "").put("name", "Mystery").put("group", "Holdings").put("currency", "USD").put("value", 5000)
                .put("accounts", JSONArray(listOf("ib"))))))
        }
        val view = balanceSheetView(sheet(many) { it.put("held", JSONObject().put("Stocks", JSONArray((1..10).map { n -> "K$n" })).put("Other investments", JSONArray(listOf("M")))) },
            ctx, today)
        val stocks = view.statement.filter { it.key.startsWith("held:Stocks:") }
        assertEquals(10, stocks.size)
        assertEquals(listOf(null, null, null, null, null, null, "sheet:Stocks", "sheet:Stocks", "sheet:Stocks", "sheet:Stocks"), stocks.map { it.fold })
        val more = view.statement.single { it.style == RowStyle.More }
        assertEquals(Triple("more:Stocks", "Show all 10", "sheet:Stocks"), Triple(more.key, more.title, more.expand))
        // Folded, the statement shows six of them and the row that opens the rest; opened out, all ten.
        assertEquals(6, shownRows(view.statement) { false }.count { it.key.startsWith("held:Stocks:") })
        assertEquals(10, shownRows(view.statement) { it == "sheet:Stocks" }.count { it.key.startsWith("held:Stocks:") })
        assertEquals(view.statement.size - 4, shownRows(view.statement) { false }.size)
        // Fewer than nine don't fold.
        assertTrue(balanceSheetView(sheet(namedWire()) { it.put("held", heldNow) }, ctx, today).statement.none { it.fold != null || it.style == RowStyle.More })
    }

    @Test fun theOverviewHasAnInvestmentsCard() {
        val ctx = parseReportBudget(budget(), today)
        val ahead = ForecastData(mapOf("chk" to 60000L), emptyList())
        // Six cards with holdings, Investments before the forecast; five without.
        val model = overviewModel(report, ctx, portfolio(), ahead, today)!!
        assertEquals(listOf("spending", "income", "networth", "balance", "investments", "forecast"), model.cards.map { it.report })
        assertEquals(listOf("spending", "income", "networth", "balance", "forecast"), overviewModel(report, ctx, null, ahead, today)!!.cards.map { it.report })
        // Savings & Deposits comes after it, with an account for either.
        assertEquals(listOf("investments", SAVINGS_REPORT, "forecast"), overviewModel(report, ctx, portfolio(), ahead, today, deposits("report"))!!.cards.map { it.report }.drop(4))
        val card = model.cards[4]
        // Value now, with the gain as the note, over the value by month.
        assertEquals("1,500.00" to "Gain +200.00 · +16.0%", card.figure to card.note)
        assertEquals(listOf("1,100.00", "1,350.00", "1,500.00"), card.bars!!.texts[0])
        assertNull(investmentsCard(portfolio { it.put("accounts", JSONArray()) }, ctx))
        val mixed = portfolio { it.put("termDeposits", JSONObject()
            .put("totals", JSONObject().put("gain", 2500))
            .put("months", JSONArray().put(JSONObject().put("month", "2026-10").put("balance", 500000)))) }
        val combined = investmentsCard(mixed, ctx)!!
        assertEquals("6,500.00", combined.figure)
        assertEquals(listOf("1,100.00", "1,350.00", "6,500.00"), combined.bars!!.texts[0])
        assertEquals(portfolio().total.gain, mixed.total.gain)
        assertTrue(investmentsCard(mixed.copy(accounts = emptyList()), ctx) != null)
    }
}
