package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.BudgetEngine
import app.urbudget.nativeapp.BudgetRepository
import app.urbudget.nativeapp.EnglishWords
import app.urbudget.nativeapp.MemoryBudgetStore
import app.urbudget.nativeapp.Money
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.runTest
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test

/**
 * Brief 06 (Request 36): what the phone's payoff screens ask the engine and send it, against the
 * cases of shared/fixtures/loan-payoff.json, whose answers the engine's own tests (loan_views) and
 * the iPhone's replay (LoanPayoffTests) check to the cent. The JVM has no engine: the questions,
 * the words and the writes are what's checked here, and one plan save goes through the repository's
 * command path, the one BudgetViewModel.runCommand takes.
 */
class LoanPayoffTest {
    @Test fun quotesBindAccountAndCategory() {
        val request = LoanQuote.paymentParams("p", "car", "cash", 125, "2027-01-02", "2027-01-03", "new-category", "principal")
        val ask = LoanQuote.paymentPreview(request)
        assertEquals("cash", ask.getString("from"))
        assertEquals("car", ask.getString("accountId"))
        for (key in listOf("id", "categoryId", "amount", "match", "date", "asOfDate")) {
            assertEquals(request.get(key).toString(), ask.get(key).toString())
        }
        val read = JSONObject().put("cardId", "cc").put("cardEligible", true).put("revision", "bound")
            .put("defaultSource", "cash").put("sources", JSONArray(listOf("cash", "other")))
        val quote = CardQuote(read, null)
        assertEquals("bound", quote.revision("cc", "cash"))
        assertNull(quote.revision("cc", "other"))
        assertNull(quote.revision("another", "cash"))
        assertNull(CardQuote(JSONObject(), "cash").revision("cc", "cash"))
    }

    private fun resource(name: String) = javaClass.classLoader!!.getResourceAsStream(name)!!.bufferedReader().use { it.readText() }
    private val fixture by lazy { JSONObject(resource("loan-payoff.json")) }
    private fun case(prefix: String) = fixture.getJSONArray("cases").let { a -> (0 until a.length()).map(a::getJSONObject).first { it.getString("name").startsWith(prefix) } }

    @Before fun english() = EnglishWords.install()

    @Before fun plainAmounts() {
        Money.configure(JSONObject().put("currency", "USD").put("dateFormat", "iso")
            .put("numberFormat", JSONObject().put("decimal", ".").put("group", ",").put("symbol", "none")))
    }

    @After fun resetFormat() { Money.configure(JSONObject().put("currency", "SAR")) }

    /** The planner's what-ifs ask the fixture's questions: more each month, a lump sum, a date. */
    @Test fun thePlannerAsksTheEnginesQuestions() {
        val today = "2026-12-17"
        fun asked(scenario: JSONObject) = LoanQuote.ask("car", today, JSONObject().put("scenario", scenario))
        // As LoanPlannerSheet builds them: the regular payment plus the extra, a lump, a date.
        val extra = asked(JSONObject().put("acceptedMonthly", 35_000L + 10_000L).put("lump", 0L))
        val lump = asked(JSONObject().put("acceptedMonthly", 35_000L).put("lump", 100_000L))
        val deadline = asked(JSONObject().put("payoffBy", "2028-12-20").put("lump", 0L))
        for ((prefix, sent) in listOf("Extra:" to extra, "Lump sum:" to lump, "Deadline: paid off" to deadline)) {
            val wanted = case(prefix).getJSONObject("params")
            assertEquals(prefix, wanted.getString("accountId"), sent.getString("accountId"))
            assertEquals(prefix, wanted.getString("asOfDate"), sent.getString("asOfDate"))
            val scenario = wanted.getJSONObject("scenario")
            scenario.keys().forEach { key -> assertEquals("$prefix $key", scenario.get(key).toString(), sent.getJSONObject("scenario").get(key).toString()) }
        }
        assertEquals(case("Minimum:").getJSONObject("params").toString(), LoanQuote.ask("car", today).toString())
    }

    /** "Paid off" only for a confirmed payoff; else the estimate's month, or a dash. */
    @Test fun theWordsComeFromTheQuote() {
        val minimum = case("Minimum:").getJSONObject("expect")
        val quote = JSONObject().put("basis", "plan").put("owed", minimum.getLong("/quote/owed"))
            .put("estimate", JSONObject().put("payoffDate", minimum.getString("/quote/estimate/payoffDate"))
                .put("remainingInterest", minimum.getLong("/quote/estimate/remainingInterest")).put("regularMonthly", minimum.getLong("/quote/estimate/regularMonthly")))
        assertEquals(shortMonthLabel("2030-02"), LoanQuote.payoff(quote))
        assertEquals("1,196.75", LoanQuote.interest(quote, "USD"))
        assertEquals(35_000L, LoanQuote.payment(quote, null, null))

        val paidOff = case("Payoff with a balance credit").getJSONObject("expect")
        val confirmed = JSONObject().put("unavailable", paidOff.getString("/unavailable")).put("owed", paidOff.getLong("/owed"))
        assertEquals("Paid off", LoanQuote.payoff(confirmed))
        assertEquals("0.00", LoanQuote.interest(confirmed, "USD"))
        // Not worked out is never paid off.
        assertEquals("—", LoanQuote.payoff(JSONObject().put("unavailable", "needsRepair")))
        assertEquals("This loan's details need repair before anything is worked out from them.", LoanQuote.unavailable("needsRepair"))

        // Upcoming, late, part paid and paid are told apart.
        val missed = case("Missed period: nothing paid").getJSONObject("expect")
        val late = JSONObject().put("dueDate", missed.getString("/firstOpen/dueDate")).put("required", missed.getLong("/firstOpen/required"))
            .put("creditedRequired", 0).put("requiredRemaining", missed.getLong("/firstOpen/required")).put("waived", 0)
            .put("status", missed.getString("/firstOpen/status")).put("overdue", missed.getBoolean("/firstOpen/overdue"))
        assertEquals("Late: 350.00 was due 2027-01-20.", LoanQuote.installment(late, "USD"))
        assertEquals("Next: 350.00 due 2027-01-20.", LoanQuote.installment(late.copyJson().put("overdue", false), "USD"))
        assertEquals("200.00 still to pay by 2027-01-20.", LoanQuote.installment(late.copyJson().put("overdue", false).put("creditedRequired", 15_000).put("requiredRemaining", 20_000), "USD"))
        assertEquals("The installment due 2027-01-20 is paid.", LoanQuote.installment(late.copyJson().put("status", "covered"), "USD"))
        // Funding only once brief 07 has read it.
        assertNull(LoanQuote.funding(JSONObject().put("funded", JSONObject.NULL).put("remaining", JSONObject.NULL).put("fundingTotal", JSONObject.NULL), "USD"))
        // Review 6 (A6-F41): with the whole they're part of, the month's transfer, which can be more than the installment.
        assertEquals("100.00 of 350.00 set aside · 250.00 still needed", LoanQuote.funding(JSONObject().put("funded", 10_000).put("remaining", 25_000).put("fundingTotal", 35_000), "USD"))
    }

    /**
     * A6-F8: the visual review's Auto Loan on December 17, as the engine reads it (loan_reads.rs
     * `review_auto_loan`): every screen's "Owed" is the quote's 8,083.45, not the register's
     * 8,043.92, and says what's in it; Pay's preview says what the payment brings with it.
     */
    @Test fun owedIsTheQuotesWithTheEstimateItIncludesNamed() {
        val quote = JSONObject().put("basis", "plan").put("balance", 804_392L).put("owed", 808_345L).put("estimatedCharges", 3953L)
        // The header, the category card, the planner and Pay all take it from here.
        assertEquals(808_345L, LoanQuote.owed(quote, -804_392L))
        assertEquals("Includes 39.53 of estimated interest and fees.", LoanQuote.owedIncludes(quote, "USD"))
        // The register's balance only until the quote is in, and nothing to say without an estimate.
        assertEquals(804_392L, LoanQuote.owed(null, -804_392L))
        assertNull(LoanQuote.owedIncludes(quote.copyJson().put("estimatedCharges", 0), "USD"))
        assertNull(LoanQuote.owedIncludes(null, "USD"))
        // The planner's total cost: what's owed and the interest still to pay, as on every client.
        assertEquals(860_970L, LoanQuote.owed(quote, -804_392L) + 52_625L)

        val preview = JSONObject().put("owed", 780_043L).put("payment", JSONObject().put("amount", 32_000L).put("charges", 3698L))
        val payment = preview.getJSONObject("payment")
        assertEquals("Interest and fees added: 36.98", LoanQuote.chargesAdded(payment, "USD"))
        // Owed after = owed − the payment + what it brings with it.
        assertEquals(preview.getLong("owed"), LoanQuote.owed(quote, 0) - payment.getLong("amount") + payment.getLong("charges"))
        assertNull(LoanQuote.chargesAdded(payment.copyJson().put("charges", 0), "USD"))
    }

    /** A loan's reservations are its installments' and its linked transfer's, never another loan's. */
    @Test fun aLoanShowsOnlyItsOwnReservations() {
        // As funding.rs writes them: a short one says its shortfall.
        fun item(key: JSONObject, status: String) = JSONObject().put("key", key).put("dueDate", key.getString("dueDate")).put("remaining", 35_000).put("reserved", 20_000).put("status", status)
            .apply { if (status == "short") put("shortfall", 15_000) }
        val reply = JSONObject().put("items", JSONArray()
            .put(item(JSONObject().put("kind", "loan").put("loanAccountId", "car").put("dueDate", "2027-01-20"), "short"))
            .put(item(JSONObject().put("kind", "loan").put("loanAccountId", "bike").put("dueDate", "2027-01-05"), "funded"))
            .put(item(JSONObject().put("kind", "schedule").put("scheduleId", "car-transfer").put("dueDate", "2027-01-18"), "funded"))
            .put(item(JSONObject().put("kind", "schedule").put("scheduleId", "other").put("dueDate", "2027-01-18"), "funded")))
        val plan = JSONObject().put("linkedScheduleId", "car-transfer")
        assertEquals(listOf("2027-01-20", "2027-01-18"), LoanQuote.reservations(reply, "car", plan).map { it.getString("dueDate") })
        assertEquals(listOf("2027-01-20"), LoanQuote.reservations(reply, "car", null).map { it.getString("dueDate") })
        assertEquals("2027-01-20: 150.00 short of 350.00", LoanQuote.reservation(LoanQuote.reservations(reply, "car", plan)[0], "USD"))
        assertEquals("2027-02-28", LoanQuote.reservationsThrough("2026-12-17"))
    }

    /** Review 6 (A6-F44): the loan's late installments are listed, once per due date, never another loan's. */
    @Test fun aLoansLateInstallmentsAreListed() {
        val reply = JSONObject().put("arrears", JSONArray()
            .put(JSONObject().put("source", "loan").put("loanAccountId", "car").put("count", 1).put("earliest", "2026-12-05").put("latest", "2026-12-05").put("total", 32_000))
            .put(JSONObject().put("source", "schedule").put("scheduleId", "car-transfer").put("count", 1).put("earliest", "2026-12-05").put("latest", "2026-12-05").put("total", 32_000))
            .put(JSONObject().put("source", "loan").put("loanAccountId", "bike").put("count", 1).put("earliest", "2026-11-05").put("latest", "2026-11-05").put("total", 9_000)))
        val late = LoanQuote.arrears(reply, "car", JSONObject().put("linkedScheduleId", "car-transfer"))
        assertEquals(listOf("2026-12-05"), late.map { it.getString("earliest") })
        assertEquals("Late: 320.00 was due 2026-12-05.", LoanQuote.late(late.single(), "USD"))
        assertTrue(LoanQuote.arrears(JSONObject(), "car", null).isEmpty())
    }

    /**
     * A loan with no payment category saves its plan without setting money aside (the engine refuses
     * `fundFromCategory` with no category: `PlanCategory`), and the form doesn't offer it; a loan with
     * one keeps the choice.
     */
    @Test fun aLoanWithoutAPaymentCategoryPlansWithoutFundingIt() {
        val none = JSONObject().put("funding", JSONArray())
        val car = JSONObject().put("category", JSONObject().put("id", "getting-around").put("name", "Getting around"))
        assertFalse(LoanQuote.funds(true, none))
        assertTrue("the choice stands while the setup read comes", LoanQuote.funds(true, null))
        assertTrue(LoanQuote.funds(true, car))
        assertFalse(LoanQuote.funds(false, car))
        val plan = LoanQuote.draft(null, "2027-01-01", 1, "required", 10_000, null, LoanQuote.funds(true, none), "cash", null, null)
        assertFalse(plan.getBoolean("fundFromCategory"))
        val form = java.io.File("src/main/java/app/urbudget/nativeapp/ui/LoanPayoff.kt").readText()
        assertTrue("the draft funds only as funds() says", form.contains("LoanQuote.funds(fund, setup)"))
        assertTrue("offered only with a payment category", form.contains("if (category != null) CheckRow(stringResource(R.string.payoff_fund_in,"))
    }

    /**
     * A plan is saved with the exact funding sets its setup read showed (loanSavePlan), through the
     * repository's command, as the plan form's Save sends it; the plan keeps what this app doesn't
     * know of and never moves its first month later.
     */
    @Test fun aPlanIsSavedWithTheFundingSetItsSetupShowed() = runTest {
        val shared = case("Shared funding: a bike plan")
        val funding = shared.getJSONObject("expect").getJSONArray("/funding").let { a -> (0 until a.length()).map(a::getJSONObject) }
        val plan = LoanQuote.draft(null, "2027-01-05", 5, "required", 15_000, null, true, "cash", null, null)
        assertEquals(shared.getJSONObject("params").getJSONObject("plan").toString(), JSONObject(plan.toString()).let { p ->
            JSONObject().put("version", p.get("version")).put("effectiveMonth", p.get("effectiveMonth")).put("firstDueDate", p.get("firstDueDate"))
                .put("dueDay", p.get("dueDay")).put("mode", p.get("mode")).put("acceptedMonthly", p.get("acceptedMonthly"))
                .put("fundFromCategory", p.get("fundFromCategory")).put("sourceAccountId", p.get("sourceAccountId"))
        }.toString())
        val params = LoanQuote.saveParams("bike", plan, funding, "loan-new" to "2027-01-03")
        assertEquals("""[{"categoryId":"auto","loanAccountIds":["bike","car"]}]""", params.getJSONArray("funding").toString())
        assertEquals("2027-01-03", params.getJSONObject("schedule").getString("firstDate"))

        // The save, as BudgetViewModel.runCommand sends it: the engine gets loanSavePlan with these
        // parameters and the budget it returns is what's saved.
        val sent = mutableListOf<JSONObject>()
        val engine = BudgetEngine { text ->
            val request = JSONObject(text)
            val value: Any = when (request.getString("method")) {
                "loanSavePlan" -> {
                    sent += request
                    val budget = request.getJSONObject("budget")
                    budget.put("loans", JSONArray().put(JSONObject().put("accountId", "bike").put("payoffPlan", request.getJSONObject("params").get("plan"))))
                }
                "validate" -> JSONObject.NULL
                else -> JSONObject()
            }
            JSONObject().put("ok", true).put("value", value).toString()
        }
        val storage = MemoryBudgetStore(fixture.getJSONObject("budget").toString(), engine)
        val repository = BudgetRepository(storage, engine, "2026-12")
        repository.load()
        repository.command("loanSavePlan", params)
        assertEquals(params.toString(), sent.single().getJSONObject("params").toString())
        assertEquals("2027-01-05", LoanQuote.plan(JSONObject(storage.saved!!), "bike")!!.getString("firstDueDate"))

        val edited = LoanQuote.draft(JSONObject().put("effectiveMonth", "2027-01").put("note", "kept").put("payoffBy", "2029-01-01"), "2027-03-31", 31,
            "monthly", 20_000, "2029-01-01", false, null, null, null)
        assertEquals("2027-01", edited.getString("effectiveMonth"))
        assertEquals(31, edited.getInt("dueDay"))
        assertEquals("kept", edited.getString("note"))
        assertFalse(edited.has("payoffBy"))
        // Removing a plan sends no plan, with the sets that release its category.
        assertTrue(LoanQuote.saveParams("car", null, emptyList()).isNull("plan"))
    }

    /** A planned payment sends its choices; the category is the payment's; its lines can be reviewed from the register. */
    @Test fun aPlannedPaymentSendsItsChoicesAndItsLinesCanBeReviewed() {
        val params = LoanQuote.paymentParams("pay-1", "car", "cash", 40_000, "2026-12-17", "2026-12-17", "fun", match = "principal")
        assertEquals("principal", params.getString("match"))
        assertEquals("fun", params.getString("categoryId"))
        assertFalse(params.has("costs"))
        val costs = LoanQuote.paymentParams("pay-2", "car", "cash", 35_000, "2026-12-17", "2026-12-17", "auto", cost = 6_000, component = "interest")
        assertEquals("""[{"component":"interest","amount":6000}]""", costs.getJSONArray("costs").toString())
        assertFalse(costs.has("match"))

        val budget = fixture.getJSONObject("budget")
        fun payment(transfer: String?, splits: JSONArray = JSONArray()) = JSONObject().put("id", "p").put("accountId", "cash").put("amount", -40_000)
            .put("transferAccountId", transfer ?: JSONObject.NULL).put("splits", splits)
        assertEquals("car", LoanQuote.plannedLoanPaid(budget, payment("car")))
        assertNull("the bike has no plan", LoanQuote.plannedLoanPaid(budget, payment("bike")))
        // A split payment with one line to the loan, as the review sheet leaves one.
        val split = JSONArray().put(JSONObject().put("transferAccountId", "car").put("amount", -34_000)).put(JSONObject().put("categoryId", "auto").put("amount", -6_000))
        assertEquals("car", LoanQuote.plannedLoanPaid(budget, payment(null, split)))
    }

    /** The statement sheet sends the lender's parts and the estimates they replace (loanRepairCharge `useStatement`). */
    @Test fun theStatementSheetSendsTheLendersPartsAndTheEstimatesTheyReplace() {
        val params = LoanQuote.statementParams("car", "lender-1", "2027-01-20", mapOf("interest" to 5_000L, "fees" to 1_500L), listOf("est-b", "est-a"))
        assertEquals("useStatement", params.getString("action"))
        assertEquals("lender-1", params.getString("transactionId"))
        assertEquals("car", params.getString("loanAccountId"))
        assertEquals("2027-01-20", params.getString("dueDate"))
        assertEquals(listOf(5_000L, 1_500L, 0L, 0L), listOf("interest", "fees", "escrow", "unclassified").map(params::getLong))
        assertEquals("""["est-a","est-b"]""", params.getJSONArray("replaces").toString())
        // Nothing replaced is said as such, not left out.
        assertEquals(0, LoanQuote.statementParams("car", "lender-1", "2027-01-20", mapOf("interest" to 5_000L), emptyList()).getJSONArray("replaces").length())
    }

    /** A5-05: Review payment lines takes as many cost lines as the statement has: interest and fees here. */
    @Test fun reviewPaymentLinesTakesInterestAndFees() {
        val costs = LoanQuote.costs(listOf(LoanCostLine("interest", "45.20"), LoanCostLine("fees", "5", "bank"), LoanCostLine("escrow", " ")))
        assertEquals("""[{"component":"interest","amount":4520},{"component":"fees","amount":500,"categoryId":"bank"}]""", costs.toString())
        assertNull("a line that doesn't read stops the save", LoanQuote.costs(listOf(LoanCostLine("interest", "45.20"), LoanCostLine("fees", "five"))))
        assertNull("nor does a zero", LoanQuote.costs(listOf(LoanCostLine("fees", "0"))))
        assertEquals(0, LoanQuote.costs(listOf(LoanCostLine()))!!.length())
    }

    /** An answer's writes (loanRepairChoices) go as one change's commands, each asking for an ID given a fresh one. */
    @Test fun anAnswersWritesGoAsCommandsWithTheirOwnIds() {
        val waive = JSONObject().put("method", "loanWaive").put("needsId", "id")
            .put("params", JSONObject().put("loanAccountId", "car").put("dueDate", "2027-01-20").put("component", "interest"))
        val estimate = JSONObject().put("method", "loanRepairCharge").put("params", JSONObject().put("loanAccountId", "car").put("action", "addEstimate"))
        var n = 0
        val commands = LoanQuote.commands(listOf(waive, estimate)) { "adj-${++n}" }
        assertEquals(listOf("loanWaive", "loanRepairCharge"), commands.map { it.first })
        assertEquals("adj-1", commands[0].second.getString("id"))
        assertEquals("interest", commands[0].second.getString("component"))
        assertFalse(commands[1].second.has("id"))
        assertFalse("the engine's write itself is left as it was", waive.getJSONObject("params").has("id"))
        val delete = JSONObject().put("method", "loanRepairCharge").put("needsId", "waiverId").put("params", JSONObject().put("action", "delete").put("waive", true))
        assertTrue(LoanQuote.commands(listOf(delete)).single().second.getString("waiverId").startsWith("adj-"))
    }

    /** L03: once the month's installment is paid, a payment is extra principal unless the next installment is chosen by its date. */
    @Test fun aPaymentAfterItsMonthsInstallmentIsPaidCountsOnlyAsChosen() {
        assertTrue(LoanQuote.early("2027-02-20", "2027-01-25"))
        assertFalse(LoanQuote.early("2027-01-20", "2027-01-25"))
        assertEquals("principal", LoanQuote.entryMatch("", "2027-02-20", "2027-01-25"))
        assertEquals("2027-02-20", LoanQuote.entryMatch("2027-02-20", "2027-02-20", "2027-01-25"))
        assertEquals("principal", LoanQuote.entryMatch("principal", "2027-02-20", "2027-01-25"))
        // Before it's paid, the next installment due is the default.
        assertEquals("", LoanQuote.entryMatch("", "2027-01-20", "2027-01-10"))
        assertEquals("principal", LoanQuote.entryMatch("principal", "2027-01-20", "2027-01-10"))
        assertEquals("", LoanQuote.entryMatch("", null, "2027-01-10"))
    }

    /** Removing a row asks what it takes only for a planned loan's generated estimate. */
    @Test fun onlyAPlannedLoansEstimateAsksBeforeItsRemoved() {
        val budget = fixture.getJSONObject("budget")
        fun row(id: String, account: String) = JSONObject().put("id", id).put("accountId", account)
        assertTrue(LoanQuote.isEstimate(budget, row("loan-charge:abc", "car")))
        assertFalse("the bike has no plan", LoanQuote.isEstimate(budget, row("loan-charge:abc", "bike")))
        assertFalse(LoanQuote.isEstimate(budget, row("lender-1", "car")))
    }

    /** A5-04: the loan sentences that count take their plural forms. */
    @Test fun countedLoanSentencesTakeTheirPluralForms() {
        assertEquals("1 estimated charge is removed.", app.urbudget.nativeapp.Words.count(app.urbudget.nativeapp.R.plurals.payoff_reshape_removed, 1))
        assertEquals("2 estimated charges are removed.", app.urbudget.nativeapp.Words.count(app.urbudget.nativeapp.R.plurals.payoff_reshape_removed, 2))
        assertEquals("Paid off February 2029: 1 payment, the last 12.00, with 0.40 of interest.",
            app.urbudget.nativeapp.Words.count(app.urbudget.nativeapp.R.plurals.payoff_preview, 1, "February 2029", "12.00", "0.40"))
        assertTrue(app.urbudget.nativeapp.Words.count(app.urbudget.nativeapp.R.plurals.payoff_reshape_collapse, 1, "6.00").startsWith("Its 1 cost line (6.00) will become one charge on the loan"))
    }

    /** A5-08: the loan screens' day is the register's: told again at midnight, and only when it changes. */
    @Test fun theLoanScreensDayMovesAtMidnight() = runTest {
        var today = java.time.LocalDate.of(2026, 12, 31)
        val seen = mutableListOf<String>()
        val watching = launch { LoanDay.flow { today }.collect { seen += it } }
        testScheduler.runCurrent()
        testScheduler.advanceTimeBy(60_001)
        today = java.time.LocalDate.of(2027, 1, 1)
        testScheduler.advanceTimeBy(60_001)
        testScheduler.advanceTimeBy(60_001)
        watching.cancel()
        assertEquals(listOf("2026-12-31", "2027-01-01"), seen)
        // A quote asked after midnight is asked for the new day.
        assertEquals("2027-01-01", LoanQuote.ask("car", seen.last()).getString("asOfDate"))
    }
}
