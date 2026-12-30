package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.matchingOptions
import app.urbudget.nativeapp.ui.rows
import app.urbudget.nativeapp.ui.text
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test

/**
 * One of the engine's own answers about a small budget: a checking and a savings account at 4.1375%,
 * three certificates at two banks (0007 and 0042 off budget, 7755 backing it) and a goal, as of
 * 16 October 2026 ("matured": a week later). The file is what `test_engine` replied, less what no screen reads.
 */
internal fun deposits(name: String): JSONObject = JSONObject(answers).getJSONObject(name)
private val answers by lazy { DepositsTest::class.java.getResource("/deposits.json")!!.readText() }

/** The accounts those answers are about. */
internal fun depositBudget(): JSONObject {
    fun account(id: String, name: String, kind: String, type: String) = JSONObject().put("id", id).put("name", name).put("kind", kind).put("accountType", type)
    return JSONObject().put("currency", "USD").put("transactions", JSONArray()).put("categories", JSONArray()).put("accounts", JSONArray()
        .put(account("bank", "Checking", "cash", "checking")).put(account("save", "Rainy day", "cash", "savings"))
        .put(account("cd", "First National", "tracking", "termDeposit")).put(account("cb", "Harbor Bank", "tracking", "termDeposit").put("onBudget", true)))
}

/** Savings and certificates as their card, page and forms say them. */
class DepositsTest {
    private val names = mapOf("bank" to "Checking", "save" to "Rainy day", "cd" to "First National", "cb" to "Harbor Bank")
    private fun name(id: String) = names[id].orEmpty()
    private fun certificates(answer: String) = Deposits.certificates(deposits(answer), "USD", ::name)
    private fun savings(report: JSONObject = deposits("savings")) = Deposits.savings(report, "USD", ::name)
    private fun draft(answer: String, mode: String, id: String = "") = DepositDraft(DepositAsk.certificate(mode, id), deposits(answer))
    private fun plain(text: String) = text.filterNot { it in "\u200E\u200F\u2066\u2067\u2068\u2069" }

    @Before fun english() = EnglishWords.install()

    @Before fun plainAmounts() = Money.configure(JSONObject().put("currency", "USD").put("dateFormat", "iso")
        .put("numberFormat", JSONObject().put("decimal", ".").put("group", ",").put("symbol", "none")))

    @After fun resetFormat() = Money.configure(JSONObject().put("currency", "SAR"))

    @Test fun ratesKeepTheDecimalsTheyHave() {
        assertEquals("4.50%", plain(Deposits.certificateRate(JSONObject().put("ratePpm", 45_000))!!))
        assertEquals("4.125%", plain(Deposits.certificateRate(JSONObject().put("ratePpm", 41_250))!!))
        assertNull("only its profit was given", Deposits.certificateRate(JSONObject().put("ratePpm", 0)))
        assertEquals("4.20%", plain(Deposits.savingsRate(42_000)))
        assertEquals("4.1375%", plain(Deposits.savingsRate(41_375)))
        assertEquals("0.71%", plain(Deposits.yieldRate(deposits("savings").rows("accounts")[0])!!))
        assertNull(Deposits.yieldRate(JSONObject().put("yieldPercent", JSONObject.NULL)))
    }

    @Test fun daysArePlainWords() {
        assertEquals(listOf("4 days left", "1 day left", "Today"), listOf(4L, 1L, 0L).map(Deposits::days))
    }

    @Test fun anAccountsCardAndPageAskForTheTwelveMonthsThroughThisOne() {
        val asked = Deposits.accountRequest("save", "2026-03-31")
        assertEquals(listOf("save", "2026-03-31", "2025-04", "2026-03"), listOf("accountId", "today", "from", "to").map(asked::getString))
        assertFalse(asked.has("accountIds"))
    }

    @Test fun nothingNeedsAnAnswerBeforeItsDay() {
        val view = certificates("certificates")
        assertTrue(view.issues.isEmpty())
        assertEquals("6,500.00", view.locked)
        assertEquals("Off budget", view.lockedNote)
        assertEquals(listOf("Next Maturity" to "4 days left", "Expected Profit" to null), view.stats.map { it.label to it.note })
        assertEquals("259.69", view.stats[1].value)
        assertEquals(listOf("Certificate 0007", "Certificate 0042"), view.certificates.map { it.name })
        // Its last day is this week, which its line says in colour.
        val line = view.certificates[0].line
        assertEquals(listOf("4.50% · Matures 2026-10-20", "4 days left"), listOf(line.ends, line.standing).map(::plain))
        assertTrue(line.soon && !line.due && line.detail == null)
        // Each card says when it ends: there is nothing to list that comes before.
        assertTrue(view.upcoming.isEmpty())
        assertTrue(view.canCombine)
        // Nothing to link on an account outside the budget.
        assertTrue(view.certificates.all { it.links.isEmpty() && it.free == null })
        assertEquals(listOf("New certificates"), view.year.map { it.title }.take(1))
    }

    @Test fun aMaturedCertificatesButtonOpensTheFormForWhatWasPlanned() {
        val view = certificates("matured")
        val issue = view.issues.single()
        assertTrue(issue.text, plain(issue.text).startsWith("Certificate 0007 matured on 2026-10-20."))
        // Its own card says which one it is already.
        assertEquals("What did the bank do with the money?", issue.brief)
        assertEquals(issue, view.certificates.first().issue)
        assertNull(view.certificates.last().issue)
        assertEquals("Cash out", issue.answers.first().label)
        assertEquals(DepositAsk("termDeposit", "redeem", "t7"), issue.answers.first().ask)
        // What its form is asked with: the certificate, its account and the day.
        val asked = issue.answers.first().ask.params("cd", "2026-10-23")
        assertEquals(listOf("redeem", "cd", "2026-10-23", "t7"), listOf("mode", "accountId", "today", "id").map(asked::getString))
        assertEquals("termDepositForm", issue.answers.first().ask.form)
        val late = view.certificates.first()
        assertEquals("Matured" to true, late.standing to late.due)
        assertEquals("4.50% · 2026-10-20", plain(late.line.ends))
        // The next maturity is the one still ahead.
        assertEquals("143 days left", view.stats[0].note)
    }

    @Test fun aBankEntryThatLooksLikeACertificatesIsAskedAboutOnce() {
        val report = deposits("matured").put("matches", JSONArray().put(JSONObject().put("transactionId", "x1").put("date", "2026-10-20").put("amount", 258_969).put("payee", "First National 0007")
            .put("actions", JSONArray().put(JSONObject().put("mode", "redeem").put("id", "t7").put("reference", "0007")))))
        val issue = Deposits.issues(report, "USD").single()
        assertTrue(issue.text, plain(issue.text).contains("2,589.69 from First National 0007 came in"))
        assertEquals(DepositAsk("termDeposit", "redeem", "t7", match = "x1"), issue.answers.single().ask)
        // It's asked over the certificates, whose cards then say nothing of it.
        assertNull(issue.brief)
        assertTrue(Deposits.certificates(report, "USD", ::name).certificates.all { it.issue == null })
    }

    @Test fun whatHappensAtMaturity() {
        fun outcome(plan: String) = Deposits.outcome(deposits("certificates").rows("certificates")[0].put("plan", plan), ::name).let { it.value to it.note?.let(::plain) }
        assertEquals("Cash out" to "Into Checking", outcome("redeem"))
        assertEquals("Renew" to "Profit paid out", outcome("renewPrincipal"))
        assertEquals("Renew" to "With the profit", outcome("renewAll"))
        assertEquals("Decide then" to null, outcome("review"))
    }

    @Test fun moneyOutsideACertificateIsPointedOut() {
        val loose = deposits("certificates").apply { getJSONObject("totals").put("difference", 50_000) }
        assertEquals(listOf("existing"), Deposits.issues(loose, "USD").single().answers.map { it.ask.mode })
        assertTrue(Deposits.certificates(loose, "USD", ::name).hasLoose)
        // More in certificates than the account holds has no button that would settle it.
        val short = deposits("certificates").apply { getJSONObject("totals").put("difference", -50_000) }
        assertTrue(Deposits.issues(short, "USD").single().answers.isEmpty())
    }

    @Test fun aCertificateInTheBudgetShowsWhatItBacks() {
        val view = certificates("onBudget")
        val card = view.certificates.single()
        // A lone certificate's card says the rest itself.
        assertEquals("On budget" to 0, view.lockedNote to view.stats.size)
        assertEquals(listOf("Emergency" to "9,000.00"), card.links.map { it.name to it.amount })
        assertEquals("6,000.00 not in a category", card.free)
        // Its monthly profit is due: said once, with the button that records it.
        assertEquals("Payment due", card.standing)
        assertEquals(listOf(DepositAsk("termDeposit", "payout", "t7755")), view.issues.single().answers.map { it.ask })
        assertTrue(card.issue!!.brief!!, card.issue.brief!!.startsWith("About "))
        assertFalse(card.pays)
        // The payments before its last day are worth a list, and each says whose it is.
        assertTrue(view.upcoming.isNotEmpty() && view.upcoming.all { it.detail!!.startsWith("Certificate 7755 · ") })
        // Never both: a certificate that pays along the way has Record profit on its card while nothing waits.
        val ahead = deposits("onBudget").apply { rows("certificates")[0].getJSONObject("next").put("due", false) }
        val quiet = Deposits.certificates(ahead, "USD", ::name).certificates.single()
        assertTrue(quiet.pays && quiet.issue == null)
        assertTrue(quiet.profit.note!!, quiet.profit.note!!.startsWith("Next payment "))
    }

    @Test fun anAccountWithNoRateAsksForIt() {
        val without = deposits("savings").apply { rows("accounts")[0].put("terms", JSONArray()).put("current", JSONObject.NULL) }
        assertTrue(savings(without).now.isEmpty())
        val with = savings()
        assertEquals(listOf("Rate", "Next Interest", "Earned in 12 Months", "Next 12 months"), (with.now + with.stats).map { it.label })
        assertEquals(listOf("4.1375%", "157.06", "214.10", "634.28"), (with.now + with.stats).map { plain(it.value) })
        assertEquals("Every 3 months · Into Checking", plain(with.now[0].note!!))
        // Interest that stays in the account has nowhere to say it goes.
        val stays = deposits("savings").apply { rows("accounts")[0].getJSONObject("current").put("destination", "save") }
        assertEquals("Every 3 months", savings(stays).now[0].note)
        assertEquals("+214.10", with.history.single().value)
        // A rate that stopped is still the account's: nothing asks for it again.
        assertEquals("—", savings(deposits("savings").apply { rows("accounts")[0].put("current", JSONObject.NULL) }).now[0].value)
    }

    @Test fun aGoalSaysHowFarThereIsToGo() {
        val goal = Deposits.goal(deposits("report").rows("goals").single(), "USD")
        assertEquals("5,000.00 to go of 25,000.00", goal.status)
        assertEquals(0.8f, goal.progress!!, 0.001f)
        val reached = Deposits.goal(deposits("report").rows("goals").single().put("remaining", 0).put("progress", 100), "USD")
        assertTrue(reached.reached)
        assertEquals("Reached: 25,000.00", reached.status)
        assertNull(Deposits.goal(deposits("report").rows("goals").single().put("target", JSONObject.NULL), "USD").progress)
    }

    // ---------- Forms ----------

    @Test fun whatFewNeedStaysClosedUntilOneOfThemSaysSomething() {
        val credit = DepositDraft(DepositAsk.savings("credit"), deposits("credit"))
        // Interest through a day is there with a day in it, and that is only its default.
        assertEquals(listOf("through"), credit.extra.map { it.text("name") })
        assertFalse(credit.startsOpen)
        assertEquals(listOf("date", "destination", "amount"), credit.main.map { it.text("name") })
        // One bank entry to choose from is no choice.
        assertTrue(credit.entries.isEmpty())
        // Its profit goes to another account, which nobody should save without seeing.
        assertTrue(draft("edit", "edit", "t7755").startsOpen)
        assertFalse(draft("open", "open").startsOpen)
    }

    @Test fun switchingARenewalKeepsWhatWasTyped() {
        val typed = draft("renewAll", "renewAll", "t42").with("reference", "0043").with("profit", "171.25").with("rate", "3.9")
        val other = typed.renewed("renewPrincipal", deposits("renewPrincipal"))
        assertEquals("renewPrincipal", other.ask.mode)
        assertEquals("t42", other.ask.id)
        assertEquals(listOf("0043", "171.25", "3.9"), listOf("reference", "profit", "rate").map(other::value))
        // Its own fields come with it, and its own parameters are what's sent.
        assertTrue(other.fields.any { it.text("name") == "feeCategoryId" })
        assertEquals("renewPrincipal", other.args().getString("mode"))
        assertEquals("0043", other.args().getString("reference"))
        assertEquals("Renew 0042", plain(other.title))
        // And back again.
        assertEquals("0043", other.renewed("renewAll", deposits("renewAll")).value("reference"))
    }

    @Test fun aFormSaysWhatItComesTo() {
        val typed = draft("renewAll", "renewAll", "t42").with("profit", "170.00").with("fee", "10")
        assertEquals("New certificate" to "4,160.00", typed.total("USD"))
        // A figure still being typed counts for nothing.
        assertEquals("4,170.00", typed.with("fee", "x").total("USD")!!.second)
        // Its profit alone is paid out.
        assertEquals("Total paid out" to "160.00", typed.renewed("renewPrincipal", deposits("renewPrincipal")).total("USD"))
        assertNull(draft("edit", "edit", "t7755").total("USD"))
        assertNull(draft("open", "open").total("USD"))
        // Nothing is paid until it matures: where it goes is asked last.
        assertEquals("destination", typed.main.last().text("name"))
    }

    @Test fun choosingABankEntryBringsItsDateAndAmount() {
        val form = deposits("open").apply {
            getJSONArray("fields").put(JSONObject().put("name", "transactionId").put("label", "Match bank entry").put("kind", "choice").put("role", "entry").put("value", "").put("options", JSONArray()
                .put(JSONObject().put("id", "").put("name", "Create transaction"))
                .put(JSONObject().put("id", "x1").put("name", "2026-10-02 · Checking · Transfer · -2500.00")
                    .put("entry", JSONObject().put("date", "2026-10-02").put("account", "Checking").put("payee", "Transfer").put("amount", -250_000))
                    .put("defaults", JSONObject().put("date", "2026-10-02").put("principal", "2500.00").put("source", "save")))))
        }
        val chosen = DepositDraft(DepositAsk.certificate("open"), form).with("transactionId", "x1")
        assertEquals(listOf("2026-10-02", "2500.00", "save"), listOf("date", "principal", "source").map(chosen::value))
        assertEquals(1, chosen.entries.size)
        // The list behind it is searched by any of an entry's parts.
        val options = chosen.entries.single().rows("options")
        assertEquals(listOf("x1"), matchingOptions(options, "transfer 2,500", "USD").map { it.text("id") })
        assertTrue(matchingOptions(options, "2500", "USD", hidden = true).isEmpty())
        assertEquals(2, matchingOptions(options, " ", "USD").size)
    }

    @Test fun interestCoversTheDaysToItsDateUntilSomeoneSaysOtherwise() {
        val credit = DepositDraft(DepositAsk.savings("credit"), deposits("credit"))
        val moved = credit.with("date", "2026-09-30")
        assertEquals("2026-09-30", moved.value("through"))
        val apart = moved.with("through", "2026-09-28").with("date", "2026-10-01")
        assertEquals("2026-09-28", apart.value("through"))
    }

    @Test fun oneCreditForSeveralCertificatesAsksEachOnesProfit() {
        val batch = draft("batch", "batch")
        assertEquals(listOf("0007", "0042"), batch.certificates.map { it.getJSONObject("term").text("reference") })
        assertEquals("Certificate 0007", batch.certificates[0].getJSONObject("term").text("name"))
        assertEquals(listOf("date", "destination", "total"), batch.main.map { it.text("name") })
        val sent = batch.with("total", "2,589.69").with("profit_t7", "89.69").args()
        assertEquals(listOf("2589.69", "89.69", ""), listOf("total", "profit_t7", "profit_t42").map(sent::getString))
        assertTrue(sent.getJSONObject("revisions").length() >= 0)
    }

    @Test fun wholeAmountsKeepTheirValueAndRatesKeepTheirDecimals() {
        Money.configure(JSONObject().put("currency", "VND").put("numberFormat", JSONObject().put("decimal", ",").put("group", ".")))
        val renewal = draft("renewAll", "renewAll", "t42")
        assertEquals("170", renewal.value("profit"))
        assertEquals("170.00", renewal.args().getString("profit"))
        val form = JSONObject().put("fields", JSONArray()
            .put(JSONObject().put("name", "profit").put("kind", "money").put("value", "170.50"))
            .put(JSONObject().put("name", "rate").put("kind", "percent").put("value", "5.00")))
        val draft = DepositDraft(DepositAsk.savings("configure"), form)
        assertEquals("170,50", draft.value("profit"))
        assertEquals("5,00", draft.value("rate"))
    }

    @Test fun amountsAreTypedWithTheBudgetsOwnDecimalMark() {
        Money.configure(JSONObject().put("currency", "EUR").put("dateFormat", "iso").put("numberFormat", JSONObject().put("decimal", ",").put("group", ".").put("symbol", "none")))
        val renewal = draft("renewAll", "renewAll", "t42")
        assertEquals("170,00", renewal.value("profit"))
        assertEquals("4,1375", DepositDraft(DepositAsk.savings("configure"), deposits("configure")).value("rate"))
        // The engine reads plain decimals; what isn't an amount goes as it was typed, for it to say so.
        assertEquals("2589.69", renewal.with("profit", "2.589,69").args().getString("profit"))
        assertEquals("x", renewal.with("profit", "x").args().getString("profit"))
    }

    @Test fun theUndoMessageSaysWhatWasRecorded() {
        assertEquals("Certificate 0007 · Cashed out", Deposits.done(DepositAsk.certificate("redeem", "t7"), "Certificate 0007"))
        assertEquals("Interest Received", Deposits.done(DepositAsk.savings("credit"), ""))
        assertNull(Deposits.done(DepositAsk.certificate("edit", "t7"), "0007"))
        assertNull(Deposits.done(DepositAsk.savings("configure"), ""))
    }

    // ---------- Liquidity ----------

    @Test fun liquidityReadsAsTheForecastDoes() {
        val view = Liquidity.view(deposits("liquidity"), "USD")
        assertNull(view.warning)
        assertEquals(listOf("Cash you can spend now" to "16,214.10", "Locked in Certificates" to "15,000.00", "Lowest Balance" to "16,214.10", "Next Maturity" to "2026-10-20"), view.tiles.map { it.label to plain(it.value) })
        assertEquals(listOf("6,000.00 not in a category", "today", "Certificate 0007 · 4 days left"), view.tiles.drop(1).map { plain(it.note!!) })
        // A balance a day from today, named at today and at each month's first day.
        val chart = view.chart!!
        assertEquals(listOf("2026-10-16", "2027-01-14"), listOf(chart.keys.first(), chart.keys.last()))
        assertEquals(listOf("Today", "Nov", "Dec", "Jan"), chart.xTicks.mapNotNull { it?.short })
        assertEquals(listOf(false, true), view.legend.map { it.dashed })
        val category = view.categories.single()
        assertEquals("Emergency" to "11,000.00", category.row.title to category.row.value)
        assertEquals("Available 20,000.00 · 9,000.00 locked", plain(category.row.subtitle!!))
        assertNull(category.gap)
    }

    @Test fun cashThatRunsShortSaysByHowMuchAndFromWhen() {
        val short = Liquidity.view(deposits("liquidity").put("gap", JSONObject().put("amount", 90_000).put("date", "2026-10-28"))
            .put("lowest", JSONObject().put("amount", -90_000).put("date", "2026-11-03")), "USD")
        assertEquals("Cash could run 900.00 short from 2026-10-28", plain(short.warning!!))
        // The lowest it shows is that same gap.
        val lowest = short.tiles.single { it.label == "Lowest Balance" }
        assertEquals(Triple("-900.00", "2026-11-03", Tone.Negative), Triple(plain(lowest.value), lowest.note, lowest.tone))
    }

    @Test fun aCategoryShortOfWhatsLockedSaysSo() {
        val short = deposits("liquidity").apply { rows("categories")[0].put("fundingGap", 25_000) }
        assertEquals("250.00 short of what's locked", Liquidity.view(short, "USD").categories.single().gap)
    }

    @Test fun hiddenAmountsStayHiddenEverywhere() {
        AmountPrivacy.load(true)
        try {
            val view = certificates("matured")
            val said = listOf(view.locked, view.stats[1].value, view.issues.single().text) +
                view.certificates.flatMap { listOfNotNull(it.amount, it.profit.value, it.profit.note, it.line.amount) } + view.year.map { it.value.orEmpty() }
            said.forEach { assertFalse(it, Regex("""\d,\d{3}|\d\.\d{2}(?!%)""").containsMatchIn(it)) }
            val cash = Liquidity.view(deposits("liquidity"), "USD")
            assertEquals(List(3) { AmountPrivacy.MASK }, listOf(cash.locked) + cash.tiles.take(1).map { it.value } + cash.categories.map { it.row.value })
            assertFalse(cash.categories.single().row.subtitle!!, cash.categories.single().row.subtitle!!.any(Char::isDigit))
        } finally { AmountPrivacy.load(false) }
    }
}
