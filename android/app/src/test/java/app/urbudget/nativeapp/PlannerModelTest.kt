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
import java.io.File

/** The Budget calendar and a category's plan (Requests 72 and 73) without their screens: PlannerModel.kt. */
class PlannerModelTest {
    @Before fun english() = EnglishWords.install()

    @Before fun plainAmounts() {
        AmountPrivacy.load(false)
        Money.configure(JSONObject().put("currency", "USD").put("dateFormat", "iso")
            .put("numberFormat", JSONObject().put("decimal", ".").put("group", ",").put("symbol", "none")))
    }

    @After fun resetFormat() { AmountPrivacy.load(false); Money.configure(JSONObject().put("currency", "SAR")) }

    private fun row(id: String, target: Long = 50000, available: Long = 0, assigned: Long = 0, activity: Long = 0, status: String = "zero", surplus: Long = 0) =
        """{"id":"$id","assigned":$assigned,"activity":$activity,"available":$available,"carried":0,"monthTarget":$target,"hasTarget":${target != 0L},"status":"$status","removableSurplus":$surplus}"""

    private fun month(month: String, planned: Boolean, rows: List<String>, more: String = "") =
        """{"month":"$month","planned":$planned,"targets":50000,"addsUp":["food"],"expected":[],"categories":[${rows.joinToString(",")}]$more}"""

    /** December 2026 now: food asks 500.00 a month, 600.00 from March; rent is a card's payment; the budget began in November. */
    private fun plan(food: Long = 50000, extra: String = ""): BudgetPlan = parsePlan(JSONObject("""{"currentMonth":"2026-12","expectedIncome":900000,
        "months":[${month("2026-10", false, emptyList())},
          ${month("2026-11", false, listOf(row("food", activity = -61000, available = -1000, status = "negative"), row("card", target = 0, activity = 30000)), ""","income":880000""")},
          ${month("2026-12", false, listOf(row("food", available = 20000, assigned = 50000, activity = -30000, status = "positive"), row("card", target = 0)), ""","unassigned":12300,"ending":{"food":10000}""")},
          ${month("2027-01", true, listOf(row("food", target = food, available = -4000, status = "negative"), row("card", target = 0)), ""","unassigned":-500,"income":900000""")},
          ${month("2027-02", true, listOf(row("food", target = food, available = 8000, status = "underfunded"), row("card", target = 0)), ""","unassigned":400""")}],
        "shortfalls":[{"categoryId":"food","month":"2027-01","amount":4000,"from":"2027-01","perMonth":4000}],
        "usual":[{"categoryId":"food","amount":52345,"overRunning":2,"months":[{"month":"2026-11","target":50000,"spent":61000}]}],
        "targetVersions":{"food":[{"from":null,"target":50000,"addsUp":true},{"from":"2027-03","target":60000,"addsUp":true}]}$extra}"""))

    @Test fun thePlanReadsAsTheEngineWritesIt() {
        val plan = plan()
        assertEquals("2026-12", plan.currentMonth)
        assertTrue(plan.months.first().empty)
        assertEquals(20000L, plan.row("2026-12", "food")!!.available)
        assertEquals(10000L, plan.month("2026-12")!!.ending["food"])
        assertNull(plan.month("2027-02")!!.income)
        // The version in force is the last that starts by the month.
        assertEquals(50000L, plan.target("food", "2027-02"))
        assertEquals(60000L, plan.target("food", "2027-09"))
        assertTrue(plan.startsIn("food", "2027-03"))
        assertFalse(plan.startsIn("food", "2027-04"))
        assertEquals(0L, plan.target("unknown", "2027-04"))
        assertEquals(4000L, plan.shortfall("food")!!.perMonth)
    }

    /** Every edit of the shared fixture is written as the engine takes it, and read back the same (kept through a rotation). */
    @Test fun editsAreWrittenAsTheEngineTakesThem() {
        val cases = JSONObject(File("../../shared/fixtures/plan-edits.json").readText()).getJSONArray("cases")
        assertTrue(cases.length() > 0)
        for (i in 0 until cases.length()) {
            val edits = cases.getJSONObject(i).getJSONArray("edits")
            val read = List(edits.length()) { PlanEdit.parse(edits.getJSONObject(it))!! }
            val written = PlanSteps.json(read)
            for (j in 0 until edits.length()) assertTrue("${cases.getJSONObject(i).getString("name")}: ${written.getJSONObject(j)}", same(edits.getJSONObject(j), written.getJSONObject(j)))
            assertEquals(listOf(read), PlanSteps.read(PlanSteps.write(listOf(read))))
        }
        val income = PlanEdit.Income("2027-02", null, true)
        assertEquals(income, PlanEdit.parse(income.json()))
        assertEquals(emptyList<PlanStep>(), PlanSteps.read("not json"))
    }

    /** The same fields and values; a through left out is a null one. */
    private fun same(a: JSONObject, b: JSONObject): Boolean = (a.keys().asSequence() + b.keys().asSequence()).toSet().all { key ->
        val x = a.opt(key); val y = b.opt(key)
        fun none(v: Any?) = v == null || v == JSONObject.NULL
        none(x) && none(y) || x is Number && y is Number && x.toLong() == y.toLong() || x == y
    }

    @Test fun removingAChangeDropsWhatWasMadeHereAndTakesAwayWhatWasSaved() {
        val made = listOf<PlanEdit>(PlanEdit.Target("food", "2027-03", "2027-03", 60000))
        val other = listOf<PlanEdit>(PlanEdit.Target("food", "2027-06", null, 70000))
        val rent = listOf<PlanEdit>(PlanEdit.Target("rent", "2027-03", null, 90000))
        val steps = listOf(made, other, rent)
        fun entry(saved: Boolean, vararg froms: String) = PlanEntry(froms.first(), null, froms.toList(), 60000, null, !saved, false, saved)
        // One made here goes with its step; the others stay, another category's in the same month too.
        assertEquals(listOf(other, rent), PlanSteps.without(steps, "food", entry(false, "2027-03", "2027-04"), plan()))
        // One the budget has is taken away by a step of its own, and what was changed of it here is dropped.
        val saved = plan(extra = ""","changes":{"food":[{"from":"2027-03","through":null,"froms":["2027-03"],"amount":55000,"pending":false,"removed":false,"saved":true}]}""")
        assertEquals(listOf(other, rent, listOf(PlanEdit.Remove("food", "2027-03"))), PlanSteps.without(steps, "food", entry(true, "2027-03", "2027-04"), saved))
    }

    /** December 2026 on, with food snoozed in the [asleep] months, as the engine lists them. */
    private fun sleeping(asleep: List<String>): BudgetPlan = parsePlan(JSONObject().put("currentMonth", "2026-12")
        .put("months", JSONArray().apply {
            PlanPeriods.months("2026-12", "2027-04").forEach { m ->
                val on = m in asleep
                put(JSONObject().put("month", m).put("planned", m > "2026-12").put("categories", JSONArray().put(JSONObject().put("id", "food").put("monthTarget", if (on) 0 else 50000)
                    .put("hasTarget", true).put("snooze", if (on) "on" else "can").put("snoozed", on).put("snoozedUntil", if (on) "2027-04" else JSONObject.NULL))))
            }
        })
        .put("snoozes", JSONObject().put("food", JSONArray().apply { asleep.forEach { put(JSONObject().put("from", it).put("through", it).put("pending", false).put("removed", false)) } })))

    @Test fun aSnoozedMonthSaysSoAndShowsTheMoon() {
        val plan = sleeping(listOf("2027-02"))
        val row = plan.row("2027-02", "food")!!
        assertEquals(PlanCell.Snoozed, PlannerRules.cell(row))
        assertEquals("Snoozed", PlannerRules.words(PlanCell.Snoozed, true))
        assertEquals(true, row.snooze)
        assertEquals("2027-04", row.snoozedUntil)
        assertTrue(PlannerRules.asleep(PlanShow.Target, row))
        assertTrue(PlannerRules.asleep(PlanShow.Status, row))
        // Its other figures are still figures.
        assertFalse(PlannerRules.asleep(PlanShow.Available, row))
        val awake = plan.row("2027-03", "food")!!
        assertEquals(false, awake.snooze)
        assertFalse(PlannerRules.asleep(PlanShow.Target, awake))
        assertTrue(PlannerRules.moved(PlanShow.Status, row, sleeping(emptyList()).row("2027-02", "food"), false))
        // Money over comes first, as on the Budget page.
        assertEquals(PlanCell.Overfunded, PlannerRules.cell(row.copy(surplus = 100)))
    }

    @Test fun aSnoozeMadeHereIsTakenBackAndASavedOneEnded() {
        fun step(from: String, through: String, on: Boolean) = listOf<PlanEdit>(PlanEdit.Snooze("food", from, through, on))
        val awake = sleeping(emptyList())
        val made = PlanSteps.withSnooze(emptyList(), "food", "2027-02", "2027-02", true, awake)
        assertEquals(listOf(step("2027-02", "2027-02", true)), made)
        assertEquals(emptyList<PlanStep>(), PlanSteps.withSnooze(made, "food", "2027-02", "2027-02", false, awake))
        // One the budget has takes a step of its own, which snoozing it again takes back.
        val saved = sleeping(listOf("2027-02"))
        val ended = PlanSteps.withSnooze(emptyList(), "food", "2027-02", "2027-02", false, saved)
        assertEquals(listOf(step("2027-02", "2027-02", false)), ended)
        assertEquals(emptyList<PlanStep>(), PlanSteps.withSnooze(ended, "food", "2027-02", "2027-02", true, saved))
        // March alone woken, after two were snoozed: both steps stay.
        val two = PlanSteps.withSnooze(emptyList(), "food", "2027-02", "2027-03", true, awake)
        assertEquals(listOf(step("2027-02", "2027-03", true), step("2027-03", "2027-03", false)), PlanSteps.withSnooze(two, "food", "2027-03", "2027-03", false, awake))
        // Taking away the first of two that overlap would leave February snoozed: it's ended by a step instead.
        val both = PlanSteps.withSnooze(PlanSteps.withSnooze(emptyList(), "food", "2027-02", "2027-02", true, awake), "food", "2027-01", "2027-03", true, awake)
        assertEquals(3, PlanSteps.withSnooze(both, "food", "2027-02", "2027-02", false, awake).size)
        assertEquals(made, PlanSteps.read(PlanSteps.write(made)))
    }

    @Test fun howTheForecastCountsATargetReplacesAnEarlierChoice() {
        val steps = PlanSteps.withTreatment(emptyList(), "food", "everyday", "automatic")
        assertEquals("everyday", PlanSteps.treatment(steps, "food"))
        assertEquals("setAside", PlanSteps.treatment(PlanSteps.withTreatment(steps, "food", "setAside", "automatic"), "food"))
        assertEquals(emptyList<PlanStep>(), PlanSteps.withTreatment(steps, "food", "automatic", "automatic"))
        assertEquals(listOf("food"), PlanSteps.categories(steps + steps))
    }

    @Test fun periods() {
        assertEquals("2026-09" to "2027-12", PlanPeriods.of("default", "2026-12"))
        assertEquals("2027-01" to "2027-12", PlanPeriods.of("next12", "2026-12"))
        assertEquals("2026-01" to "2026-12", PlanPeriods.of("thisYear", "2026-12"))
        assertEquals("2027-01" to "2027-12", PlanPeriods.of("nextYear", "2026-12"))
        assertEquals("2026-01" to "2026-12", PlanPeriods.of("last12", "2026-12"))
        val year = "2027-01" to "2027-12"
        assertEquals("2027-05" to "2027-12", PlanPeriods.from("2027-05", year))
        // Past the other end, or too long, the other end comes along.
        assertEquals("2028-02" to "2028-02", PlanPeriods.from("2028-02", year))
        assertEquals("2024-01" to "2026-12", PlanPeriods.from("2024-01", year))
        assertEquals("2026-06" to "2026-06", PlanPeriods.through("2026-06", year))
        assertEquals("2028-01" to "2030-12", PlanPeriods.through("2030-12", year))
        assertEquals(listOf("2026-12", "2027-01", "2027-02"), PlanPeriods.months("2026-12", "2027-02"))
    }

    @Test fun theStepperMovesByAboutATwentieth() {
        assertEquals(1000L, PlanAmounts.stepFor(0))
        assertEquals(2000L, PlanAmounts.stepFor(50000))
        assertEquals(5000L, PlanAmounts.stepFor(100000))
        assertEquals(10000L, PlanAmounts.stepFor(160000))
        // Onto the step's own multiples, and never below zero.
        assertEquals(52000L, PlanAmounts.stepped(51234, true))
        assertEquals(50000L, PlanAmounts.stepped(51234, false))
        assertEquals(48000L, PlanAmounts.stepped(50000, false))
        assertEquals(0L, PlanAmounts.stepped(500, false))
        assertEquals(0L, PlanAmounts.stepped(0, false))
        assertEquals(50100L, PlanAmounts.perMonth(300100, "2027-01", "2027-06"))
        assertEquals(52400L, PlanAmounts.usualTarget(52345))
        assertEquals(listOf(55000L, 45000L), PlanAmounts.tenPercent(50000).map { it.second })
        assertEquals(emptyList<Pair<String, Long>>(), PlanAmounts.tenPercent(0))
    }

    @Test fun aChangeIsTriedOnlyWhenItChangesSomething() {
        val plan = plan()
        assertNull(PlanTrial.month(plan, "food", "2027-01", "2027-01", PlanSpan.Only, 50000))
        assertNull(PlanTrial.month(plan, "food", "2027-01", "2027-01", PlanSpan.Only, null))
        assertEquals(PlanEdit.Target("food", "2027-01", "2027-01", 0), PlanTrial.month(plan, "food", "2027-01", "2027-01", PlanSpan.Only, 0))
        assertEquals(PlanEdit.Target("food", "2027-01", null, 55000), PlanTrial.month(plan, "food", "2027-01", "2027-01", PlanSpan.On, 55000))
        // Several months: one of them asking for something else already is a change.
        assertEquals(PlanEdit.Target("food", "2027-02", "2027-03", 60000), PlanTrial.month(plan, "food", "2027-02", "2027-03", PlanSpan.Several, 60000))
        assertNull(PlanTrial.month(plan, "food", "2027-03", "2027-04", PlanSpan.Several, 60000))
        assertEquals(PlanEdit.Raise("food", "2027-02", "2027-02", 5000), PlanTrial.tool(plan, PlanEditing.OneOff, "food", "2027-02", 5000))
        assertEquals(PlanEdit.Raise("food", "2027-01", "2027-06", 50000, 300000), PlanTrial.tool(plan, PlanEditing.Save, "food", "2027-06", 300000))
        assertNull(PlanTrial.tool(plan, PlanEditing.Save, "food", "2026-12", 300000))
        assertNull(PlanTrial.tool(plan, PlanEditing.OneOff, "food", "2027-02", 0))
    }

    @Test fun aSquareSaysHowTheMonthStands() {
        val plan = plan()
        fun cell(month: String) = PlannerRules.cell(plan.row(month, "food"))
        assertEquals(listOf(PlanCell.Empty, PlanCell.Overspent, PlanCell.Funded, PlanCell.Overspent, PlanCell.Underfunded),
            plan.months.map { cell(it.month) })
        assertEquals(PlanCell.None, PlannerRules.cell(plan.row("2026-12", "card")))
        assertEquals("Overspent", PlannerRules.words(PlanCell.Overspent, false))
        assertEquals("Planned: runs short", PlannerRules.words(PlanCell.Overspent, true))
        assertEquals(PlanCell.Overspent, PlannerRules.worst(listOf(PlanCell.Funded, PlanCell.Overspent, PlanCell.Empty)))
        // A card's payment takes money in as the card is spent on: its Activity, not less than nothing.
        assertEquals(30000L, PlannerRules.figure(PlanShow.Spending, plan.row("2026-11", "card")!!, true))
        assertEquals(61000L, PlannerRules.figure(PlanShow.Spending, plan.row("2026-11", "food")!!, false))
    }

    private fun category(id: String, more: String = "") = JSONObject("""{"id":"$id","name":"${id.replaceFirstChar(Char::uppercase)}","target":${if (id == "food") 50000 else 0}$more}""")

    @Test fun theCalendarFiltersCountsAndTotals() {
        val groups = listOf("Living" to listOf(category("food"), category("card", ""","paymentAccountId":"a1"""")))
        val saved = plan()
        val changed = plan(food = 55000)
        val calendar = PlanCalendar.of(groups, changed, saved, "all", null, trim = true)
        // The default period starts where the budget does.
        assertEquals("2026-11", calendar.months.first().month)
        assertNull(calendar.began)
        assertEquals(1, calendar.current)
        assertEquals(mapOf("all" to 2, "targets" to 1, "attention" to 1), calendar.counts)
        val whole = PlanCalendar.of(groups, changed, saved, "targets", null, trim = false)
        assertEquals("2026-11", whole.began)
        assertTrue(whole.anyEmpty)
        assertEquals(listOf("food"), whole.groups.flatMap { it.categories }.map { it.id })
        // The one being changed stays listed whatever the filter.
        assertEquals(listOf("food", "card"), PlanCalendar.of(groups, changed, saved, "targets", "card", false).groups.flatMap { it.categories }.map { it.id })
        // Spending leaves out what a card's payment takes in, in the group and the month alike.
        assertEquals(61000L to 61000L, calendar.total(calendar.groups[0], PlanShow.Spending, 0))
        assertEquals(55000L to 50000L, calendar.total(calendar.groups[0], PlanShow.Target, 2))
        val totals = whole.totals.associateBy { it.kind }
        assertEquals(listOf(null, 61000L, 30000L, 0L, 0L), totals.getValue(PlanTotal.Kind.Spending).values)
        // Unassigned from this month on; nothing before it, nor before the budget began.
        assertEquals(listOf(null, null, 12300L, -500L, 400L), totals.getValue(PlanTotal.Kind.Unassigned).values)
        assertEquals(listOf(null, 880000L, null, 900000L, null), totals.getValue(PlanTotal.Kind.Income).values)
        assertTrue(PlannerRules.moved(PlanShow.Target, changed.row("2027-01", "food"), saved.row("2027-01", "food"), false))
        assertFalse(PlannerRules.moved(PlanShow.Available, changed.row("2027-01", "food"), saved.row("2027-01", "food"), false))
        assertTrue(PlannerRules.moved(PlanShow.Status, changed.row("2027-01", "food"), saved.row("2027-01", "food"), false))
    }

    @Test fun whatCanBePlanned() {
        assertTrue(PlannerRules.canPlan(category("food")))
        assertTrue(PlannerRules.plannable(category("food")))
        assertNull(PlannerRules.notPlanned(category("food")))
        assertTrue(PlannerRules.canPlan(category("fun")))
        assertFalse(PlannerRules.plannable(category("fun")))
        assertFalse(PlannerRules.canPlan(category("card", ""","paymentAccountId":"a1"""")))
        assertFalse(PlannerRules.canPlan(category("loan", ""","goal":{"goal_type":"LOAN"}""")))
        assertFalse(PlannerRules.canPlan(category("old", ""","hidden":true""")))
        assertTrue(plan().editable(category("food"), "2027-01", "2027-02"))
        assertFalse(plan().editable(category("food"), "2026-12", "2026-12"))
    }

    @Test fun aCategorysFigures() {
        val figures = PlanFigures.of(plan(), "food")
        assertEquals(PlanFigures(0, 0, -4000, "2027-01", 8000), figures)
        assertEquals(PlanOutcome("2027-02", 8000, PlanShortfall("food", "2027-01", 4000, "2027-01", 4000)), plan().outcome("food"))
    }

    @Test fun expectedOnceWhenEachMonthIsTheSame() {
        fun e(date: String, amount: Long, kind: String = "everyday") = PlanExpected("food", date, amount, kind, "", false)
        fun of(vararg items: PlanExpected) = plan().let { p -> p.copy(months = p.months.map { m -> m.copy(expected = items.filter { it.date.startsWith(m.month) }) }) }.expectedLines("food").map { it.kind to it.item.date }
        assertEquals(listOf(PlanExpectedLine.Kind.Rest to "2026-12-31", PlanExpectedLine.Kind.EachMonth to "2027-01-31", PlanExpectedLine.Kind.Dated to "2027-01-04"),
            of(e("2026-12-31", 900), e("2027-01-31", 5000), e("2027-02-28", 5000), e("2027-01-04", 700, "scheduled")))
        assertEquals(listOf(PlanExpectedLine.Kind.Month to "2027-01-31", PlanExpectedLine.Kind.Month to "2027-02-28"), of(e("2027-01-31", 5000), e("2027-02-28", 6000)))
    }

    @Test fun amountsThatDifferNeverReadTheSame() {
        assertEquals("22K", compactMoney(2200000.0))
        assertEquals("21.8K", compactApart(2180000, 2200000))
        assertEquals("22K", compactApart(2200000, 2200000))
        assertEquals("550", compactApart(55000, 50000))
        assertEquals("500.2", compactApart(50020, 50000))
        AmountPrivacy.load(true)
        assertEquals(AmountPrivacy.MASK, compactApart(55000, 50000))
    }

    @Test fun aMonthDayByDayAddsUp() {
        val forecast = parseForecast(JSONObject().put("opening", 100000).put("line", JSONArray((0..41).map { i -> if (i >= 10) 90000 - i * 100 else 100000 - i * 100 }))
            .put("ahead", JSONObject().put("change", JSONArray((0..41).map { -it * 100 })).put("planned", JSONArray()).put("incomeSource", "expected"))
            .put("events", JSONArray().put(JSONObject().put("date", "2027-01-01").put("amount", -10000).put("payee", "Rent").put("accountId", "a")))
            .put("comingUp", JSONArray().put(JSONObject().put("date", "2027-01-01").put("amount", -10000).put("event", 0).put("balance", 89000)))
            .put("pastDays", JSONArray().put(JSONObject().put("date", "2026-12-03").put("moneyIn", 5000).put("moneyOut", 2000))))
        val december = PlanDays.of("2026-12", "2026-12-22", forecast) { null }
        assertEquals(31, december.days.size)
        assertEquals(5000L, december.days[2].moneyIn)
        assertNull(december.days[20].balance)
        assertEquals(100000L, december.days[21].balance)
        val january = PlanDays.of("2027-01", "2026-12-22", forecast) { null }
        assertEquals("Rent", january.days[0].items.single().name)
        val of = january.figures.associate { it.label to it.amount }
        // What it starts with, less what's known, and what the plan spreads over the days, is what it ends with.
        assertEquals(of.getValue(R.string.balance_at_the_end),
            of.getValue(R.string.balance_at_the_start) + of.getValue(R.string.report_known_money_in) - of.getValue(R.string.report_known_money_out) + of.getValue(R.string.reports_everyday))
        assertEquals("2027-01-31", january.days.last().date)
        // The lowest day is the last: nothing lower to point at before it.
        assertNull(january.lowest)
        val asked = PlanDays.params("2026-12", "2026-12-22")
        assertEquals(listOf("2026-12-22", "2026-12-31", "2026-12-01"), listOf("today", "through", "from").map { asked.getString(it) })
        assertFalse(PlanDays.params("2027-01", "2026-12-22").has("from"))
    }

    @Test fun aMonthNothingComesInToHasNoBalanceToFall() {
        fun days(month: String, ahead: JSONObject = JSONObject(), pay: Boolean = false) = PlanDays.of(month, "2026-12-22", parseForecast(JSONObject().put("opening", 100000).put("line", JSONArray((0..41).map { 100000 - it * 5000 }))
            .put("ahead", ahead.put("change", JSONArray((0..41).map { -it * 5000 })).put("planned", JSONArray()))
            .put("events", JSONArray().put(JSONObject().put("date", "2027-01-05").put("amount", -10000).put("payee", "Rent").put("accountId", "a")).put(JSONObject().put("date", "2026-12-28").put("amount", 300000).put("payee", "Work").put("accountId", "a")))
            .put("comingUp", JSONArray().put(JSONObject().put("date", "2027-01-05").put("amount", -10000).put("event", 0).put("balance", 0)).apply { if (pay) put(JSONObject().put("date", "2026-12-28").put("amount", 300000).put("event", 1).put("balance", 0)) }))) { null }
        val january = days("2027-01")
        assertTrue(january.noIncome)
        assertTrue(january.days.all { it.balance == null })
        assertEquals(0, january.below)
        assertNull(january.lowest)
        // What goes out is still there, and nothing says what's left of it.
        assertEquals("Rent", january.days[4].items.single().name)
        assertEquals(listOf(R.string.report_known_money_in, R.string.report_known_money_out, R.string.reports_everyday), january.figures.map { it.label })
        // This month starts from what's in the accounts.
        val december = days("2026-12")
        assertTrue(december.noIncome)
        assertEquals(100000L, december.days[21].balance)
        assertEquals(55000L, december.days[30].balance)
        // A figure typed (0 too), what came in lately or something scheduled is income to count on.
        listOf(days("2027-01", JSONObject().put("incomeSource", "expected")), days("2027-01", JSONObject().put("incomeSource", "history").put("incomeMonthly", 300000)),
            days("2027-01", JSONObject().put("income", 300000)), days("2027-01", pay = true)).forEach {
            assertFalse(it.noIncome)
            assertEquals(50000L, it.days[0].balance)
        }
        // None came in over the last months either.
        assertTrue(days("2027-01", JSONObject().put("incomeSource", "history")).noIncome)
        // Income with no payday is in what's spread over the days, and said to be.
        assertTrue(days("2027-01", JSONObject().put("income", 300000)).figures.any { it.label == R.string.expected_income_less_everyday_spending })
    }
}
