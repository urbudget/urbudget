package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.time.LocalDate
import java.time.YearMonth

class ReportMathTest {
    private val today = LocalDate.of(2026, 10, 21)

    @Before fun english() = EnglishWords.install()

    @Before fun plainAmounts() {
        Money.configure(JSONObject().put("currency", "USD").put("dateFormat", "iso")
            .put("numberFormat", JSONObject().put("decimal", ".").put("group", ",").put("symbol", "none")))
    }

    @After fun resetFormat() { Money.configure(JSONObject().put("currency", "SAR")) }

    private fun account(id: String, name: String, kind: String, type: String = "", archived: Boolean = false, netWorth: Boolean = true) =
        JSONObject().put("id", id).put("name", name).put("kind", kind).put("accountType", type).put("archived", archived).put("netWorth", netWorth).put("openingBalance", 0)

    private fun split(amount: Long, category: String? = null, unassigned: Boolean? = null) = JSONObject().put("amount", amount)
        .put("categoryId", category ?: JSONObject.NULL).also { if (unassigned != null) it.put("unassigned", unassigned) }

    private fun transaction(id: String, date: String, accountId: String, payee: String, vararg splits: JSONObject, transferTo: String? = null) =
        JSONObject().put("id", id).put("date", date).put("accountId", accountId).put("payee", payee).put("splits", JSONArray(splits.toList()))
            .also { if (transferTo != null) it.put("transferAccountId", transferTo) }

    private fun budget(categories: List<Triple<String, String, String>> = emptyList(), accounts: List<JSONObject> = emptyList(),
                       transactions: List<JSONObject> = emptyList(), groupOrder: List<String> = emptyList()) =
        JSONObject().put("currency", "USD")
            .put("categories", JSONArray(categories.map { (id, name, group) -> JSONObject().put("id", id).put("name", name).put("group", group) }))
            .put("accounts", JSONArray(accounts)).put("transactions", JSONArray(transactions)).put("groupOrder", JSONArray(groupOrder))

    /** A month as the engine sends it; [groups] and [rate] are its figures (rates in thousandths of a percent). */
    private fun month(m: String, income: Long = 0, spending: Long = 0, categories: Map<String, Long> = emptyMap(), accounts: Map<String, Long> = emptyMap(),
                      assets: Long = 0, debt: Long = 0, sources: Map<String, Long> = emptyMap(), groups: Map<String, Long> = emptyMap(),
                      rate: Long? = null, runningNetIncome: Long = 0) =
        ReportMonth(m, income, spending, income - spending, assets, debt, assets - debt, 0, 0, categories, sources, accounts,
            groups = groups, surplusRate = rate, runningNetIncome = runningNetIncome)

    /** A report as the engine sends it, with the [figures] it would work out beside its totals. */
    private fun data(months: List<ReportMonth>, opening: Map<String, Long> = emptyMap(), days: Map<String, Long> = emptyMap(), age: Long? = null, count: Long = 0,
                     figures: ReportFigures = ReportFigures(), folds: ReportFolds = ReportFolds()) = ReportData(
        months, months.flatMap { it.categories.entries }.groupBy({ it.key }, { it.value }).mapValues { it.value.sum() },
        months.flatMap { it.incomeSources.entries }.groupBy({ it.key }, { it.value }).mapValues { it.value.sum() }, emptyList(), days,
        months.sumOf { it.income }, months.sumOf { it.spending }, count, age, opening, months.associate { it.month to null }, figures = figures, folds = folds)

    /** The engine's fold of spending groups, as it sends it: [slotted] groups each with its colour in order, then any folded into Other. */
    private fun groupFold(months: List<ReportMonth>, slotted: List<String>, folded: List<String> = emptyList()): ReportFolds {
        fun monthly(g: String) = months.map { it.groups[g] ?: 0L }
        val parts = slotted.mapIndexed { i, g -> FoldPart(g, i, monthly(g).sum(), monthly(g)) } + folded.map { g -> FoldPart(g, null, monthly(g).sum(), monthly(g)) }
        val other = folded.takeIf { it.isNotEmpty() }?.let { keys -> FoldOther(keys.toSet(), keys.sumOf { monthly(it).sum() }, months.indices.map { i -> keys.sumOf { monthly(it)[i] } }) }
        return ReportFolds(Fold(parts, other))
    }

    /** The register's presets are the engine's (`date_presets`); a report's ranges are its periods. */
    @Test fun aReportOpensOnTheLastTwelveMonthsOrAllDates() {
        val now = YearMonth.of(2026, 10)
        assertEquals(MonthRange(RangePreset.All, "2024-03", "2026-10"), allDates(now, "2024-03-15"))
        assertEquals(MonthRange(RangePreset.Custom, "2026-01", "2026-09"), customRange("2026-09", "2026-01"))
        assertEquals(MonthRange(RangePreset.Last12, "2025-11", "2026-10"), defaultRange("2026-10", now))
        assertEquals(MonthRange(RangePreset.Custom, "2025-04", "2026-03"), defaultRange("2026-03", now))
    }

    /** A report's months are a period the arrows step: a month, a calendar quarter or year, or a run of months that slides one month at a time. */
    @Test fun periodsStepByTheirOwnLength() {
        val now = "2026-11"
        val november = period(PeriodKind.Month, now, now)
        assertEquals(MonthRange(RangePreset.Month, "2026-11", "2026-11"), november)
        assertEquals("November 2026", periodLabel(november))
        assertEquals(MonthRange(RangePreset.Month, "2026-10", "2026-10"), stepPeriod(november, -1, now, "2024-03"))
        // Nothing comes after this month.
        assertNull(stepPeriod(november, 1, now, "2024-03"))
        // A year's first month steps back into the year before.
        assertEquals("2025-12", stepPeriod(period(PeriodKind.Month, "2026-01", now), -1, now, "")?.from)

        // A quarter or year under way ends at this month, and is still that quarter or year.
        val quarter = period(PeriodKind.Quarter, now, now)
        assertEquals(MonthRange(RangePreset.Quarter, "2026-10", "2026-11"), quarter)
        assertEquals("Q4 2026", periodLabel(quarter))
        assertEquals(PeriodKind.Quarter, periodKind(quarter))
        val third = stepPeriod(quarter, -1, now, "")
        assertEquals(MonthRange(RangePreset.Quarter, "2026-07", "2026-09"), third)
        assertEquals(quarter, third?.let { stepPeriod(it, 1, now, "") })
        assertNull(stepPeriod(quarter, 1, now, ""))
        val year = period(PeriodKind.Year, now, now)
        assertEquals(MonthRange(RangePreset.Year, "2026-01", "2026-11"), year)
        assertEquals("2026", periodLabel(year))
        assertEquals(MonthRange(RangePreset.Year, "2025-01", "2025-12"), stepPeriod(year, -1, now, ""))
        // In January a year is one month long, and still a year: it steps by years.
        val january = period(PeriodKind.Year, "2026-01", "2026-01")
        assertEquals(MonthRange(RangePreset.Year, "2026-01", "2026-01"), january)
        assertEquals(PeriodKind.Year, periodKind(january))
        assertEquals("2025-01", stepPeriod(january, -1, "2026-01", "")?.from)

        // A run of months slides by one, and is named by its ends.
        val twelve = period(PeriodKind.Months(12), now, now)
        assertEquals(MonthRange(RangePreset.Last12, "2025-12", "2026-11"), twelve)
        assertEquals(PeriodKind.Months(12), periodKind(twelve))
        assertEquals("Dec 2025 – Nov 2026", periodLabel(twelve))
        assertEquals(MonthRange(RangePreset.Custom, "2025-11", "2026-10"), stepPeriod(twelve, -1, now, ""))
        assertNull(stepPeriod(twelve, 1, now, ""))
        assertEquals(PeriodKind.Month, periodKind(customRange("2026-03", "2026-03")))

        // All dates has no before or after; nothing steps back past the first month with anything in it.
        val all = allDates(YearMonth.of(2026, 11), "2024-03-15")
        assertEquals(PeriodKind.All, periodKind(all))
        assertEquals("All dates", periodLabel(all))
        assertNull(stepPeriod(all, -1, now, "2024-03"))
        val first = period(PeriodKind.Month, "2024-03", now)
        assertNull(stepPeriod(first, -1, now, "2024-03-15"))
        assertEquals("2024-04", stepPeriod(first, 1, now, "2024-03-15")?.from)
        // A new period is built around the end of the one in force, never past this month.
        assertEquals("2026-09", periodAnchor(customRange("2026-07", "2026-09"), now))
        assertEquals(now, periodAnchor(customRange("2026-07", "2027-02"), now))
        // A month chosen by name keeps the period's length: the quarter or year that holds it, or as many months ending with it.
        assertEquals(MonthRange(RangePreset.Month, "2026-03", "2026-03"), periodAt(period(PeriodKind.Month, now, now), "2026-03", now))
        assertEquals(MonthRange(RangePreset.Quarter, "2026-01", "2026-03"), periodAt(period(PeriodKind.Quarter, now, now), "2026-02", now))
        assertEquals(MonthRange(RangePreset.Year, "2025-01", "2025-12"), periodAt(period(PeriodKind.Year, now, now), "2025-06", now))
        assertEquals(MonthRange(RangePreset.Custom, "2025-04", "2026-03"), periodAt(twelve, "2026-03", now))
        assertEquals(twelve, periodAt(twelve, "2027-02", now))
        assertEquals(MonthRange(RangePreset.Month, "2025-01", "2025-01"), periodAt(all, "2025-01", now))

        // The views that say where a period's spending went open on the budget's month; the rest on twelve.
        assertEquals(MonthRange(RangePreset.Month, "2026-09", "2026-09"), defaultRange("2026-09", YearMonth.of(2026, 11), single = true))
        assertEquals(listOf("categories", "payees", "calendar"), listOf("categories", "payees", "trends", "calendar", "incomeExpense", "networth", "forecast").filter(::showsStrip))
    }

    @Test fun theStripShowsTwelveMonthsAndMarksTheReportsOwn() {
        val now = "2026-11"
        // Pages of twelve counted back from this month: every month of a page shows the same twelve.
        assertEquals("2025-12" to "2026-11", stripWindow("2026-11", "2026-11", now))
        assertEquals("2025-12" to "2026-11", stripWindow("2025-12", "2025-12", now))
        assertEquals("2026-11", stripWindow("2026-03", "2026-03", now).second)
        // An older month turns to the page it's on, and stays there while stepping inside it.
        assertEquals("2024-12" to "2025-11", stripWindow("2025-11", "2025-11", now))
        assertEquals("2024-12" to "2025-11", stripWindow("2025-02", "2025-02", now))
        assertEquals("2024-12" to "2025-11", stripWindow("2024-12", "2024-12", now))
        assertEquals("2023-12" to "2024-11", stripWindow("2024-11", "2024-11", now))
        // A period across two pages ends the strip with it; a longer one shows its last twelve.
        assertEquals("2024-12" to "2025-11", stripWindow("2025-09", "2025-11", now))
        assertEquals("2025-01" to "2025-12", stripWindow("2025-10", "2025-12", now))
        assertEquals("2025-07" to "2026-06", stripWindow("2024-01", "2026-06", now))

        val ctx = parseReportBudget(budget(listOf(Triple("c1", "Groceries", "Food"))), today)
        val months = listOf(month("2026-08", spending = 40_000), month("2026-09", spending = 52_000), month("2026-10", spending = 50_000), month("2026-11", spending = 20_000))
        val october = stripModel(months, ctx, "2026-10", "2026-10", now)
        assertEquals(listOf("Aug", "Sep", "Oct", "Nov"), october.labels)
        assertEquals(2..2, october.selected)
        assertEquals("October 2026, 500.00", october.texts[2])
        assertEquals("20.00 less than September 2026", october.note)
        assertEquals(1, october.labelStep)
        assertEquals("120.00 more than August 2026", stripModel(months, ctx, "2026-09", "2026-09", now).note)
        // The month under way says so; a longer period has no single month to compare.
        assertEquals("300.00 less than October 2026 so far", stripModel(months, ctx, now, now, now).note)
        val quarter = stripModel(months, ctx, "2026-10", "2026-11", now)
        assertEquals(2..3, quarter.selected)
        assertNull(quarter.note)
        // The first column has no month before it, and a period off the strip marks nothing.
        assertNull(stripModel(months, ctx, "2026-08", "2026-08", now).note)
        assertNull(stripModel(months, ctx, "2025-01", "2025-01", now).selected)
        // While a group is open, its columns are that group's spending.
        val food = parseReportBudget(budget(listOf(Triple("c1", "Groceries", "Food"), Triple("c2", "Rent", "Bills"))), today)
        val grouped = listOf(month("2026-10", spending = 1_500, categories = mapOf("c1" to 400L, "c2" to 1_100L), groups = mapOf("Bills" to 1_100L, "Food" to 400L)),
            month("2026-11", spending = 700, categories = mapOf("c1" to 700L), groups = mapOf("Food" to 700L)))
        val inFood = stripModel(grouped, food, now, now, now, group = "Food")
        assertEquals(listOf(400L, 700L), inFood.values)
        assertEquals("3.00 more than October 2026 so far", inFood.note)
        assertEquals(listOf(1_100L, 0L), stripModel(grouped, food, now, now, now, group = "Bills").values)
        // Long month names are written under every second column, the last among them.
        val wide = october.copy(labelStep = 2)
        assertEquals(listOf(1, 3), wide.months.indices.filter(wide::labelled))
        // Large text leaves room for fewer: counted from the month shown, so it keeps its name.
        assertEquals(listOf(october.selected!!.last % 3, october.selected!!.last % 3 + 3).filter { it < october.months.size },
            october.months.indices.filter { october.labelled(it, 3) })
    }

    /** Every category on one ring: the ring keeps each group's categories together, in tints of the group's colour; the list ranks them all, each with its group. */
    @Test fun categoriesShareOneRingInTheirGroupsColours() {
        val ctx = parseReportBudget(budget(listOf(Triple("c1", "Groceries", "Food"), Triple("c2", "Takeaway", "Food"), Triple("c3", "Rent", "Bills"), Triple("c4", "Power", "Bills")),
            groupOrder = listOf("Bills", "Food")), today)
        // October against September, as the engine compares them (by group and by category).
        val changes = MonthChanges("2026-10", 1, mapOf("Bills" to MonthChange(-250, 1000), "Food" to MonthChange(50, 450)),
            mapOf("c1" to MonthChange(-100, 400), "c2" to MonthChange(150, 50), "c4" to MonthChange(-250, 100)))
        val months = listOf(
            month("2026-09", spending = 1450, categories = mapOf("c1" to 400L, "c2" to 50L, "c3" to 900L, "c4" to 100L)),
            month("2026-10", spending = 1250, categories = mapOf("c1" to 300L, "c2" to 200L, "c3" to 900L, "c4" to -150L)),
        )
        val report = data(months, figures = ReportFigures(spendingPerMonth = 1350, categoriesWithSpending = 3, biggestCategory = "c3", changes = changes),
            folds = groupFold(months, listOf("Bills", "Food")))
        val view = flatCategoryView(report, ctx, today)
        assertTrue(view.flat)
        assertNull(view.group)
        // The ring: Bills then Food, each largest first; a refund's net isn't a slice.
        assertEquals(listOf("Rent", "Groceries", "Takeaway"), view.slices.map { it.label })
        assertEquals(listOf(0, 1, 1), view.slices.map { it.color })
        assertEquals(listOf(0f, 0f, .4f), view.slices.map { it.tint })
        // The list: every category by amount, with its group and its tint.
        assertEquals(listOf("Rent", "Groceries", "Takeaway", "Power"), view.rows.map { it.label })
        assertEquals(listOf("Bills", "Food", "Food", "Bills"), view.rows.map { it.note })
        assertEquals(listOf("18.00", "7.00", "2.50", "-0.50"), view.rows.map { it.valueText })
        assertEquals("66.7%", view.rows[0].detail)
        assertEquals(listOf(0f, 0f, .4f, .4f), view.rows.map { it.tint })
        // Down a group they alternate lighter and darker, evenly, the first in the group's own colour.
        assertEquals(listOf(0f, .2f, -.15f, .4f, -.3f), (0..4).map { categoryTint(it, 5) })
        assertEquals(0f, categoryTint(0, 1))
        assertEquals("27.00", view.centerValue)
        assertEquals(listOf("Spending", "Monthly Average", "Top Category", "Categories With Spending"), view.tiles.map { it.label })
        assertEquals("13.50", view.tiles[1].value)
        assertEquals("Rent" to "18.00 · 66.7%", view.tiles[2].value to view.tiles[2].note)
        assertEquals("3", view.tiles[3].value)
        // The month against the average is by category too.
        assertEquals(listOf("Power", "Takeaway", "Groceries"), view.changes!!.rows.map { it.label })
        assertEquals(listOf("Bills", "Food"), changesView(report, ctx, null, "2026-11")!!.rows.map { it.label })
        // The report asks for it only where no group is open.
        val scope = ReportScope("2026-09", "2026-10", emptySet(), false, today, 1)
        assertTrue((reportView("categories", report, ctx, scope, ReportOptions(flat = true)) as CategoryView).flat)
        val grouped = reportView("categories", report, ctx, scope, ReportOptions(group = "Food", flat = true)) as CategoryView
        assertTrue(!grouped.flat)
        assertEquals(listOf("Groceries", "Takeaway"), grouped.rows.map { it.label })
    }

    @Test fun earliestMonthIsTheFirstTransactionOrThisMonth() {
        val ctx = parseReportBudget(budget(transactions = listOf(transaction("t", "2024-02-29", "a", "x", split(1)))), today)
        assertEquals("2024-02", ctx.earliestMonth)
        assertEquals("2026-10", parseReportBudget(budget(), today).earliestMonth)
    }

    @Test fun payeesFoldIntoTilesTheWayTheDesktopDoes() {
        val same = List(20) { 100L }
        assertEquals(14, foldPayees(same) { it }.first.size)
        val eightAndTwoSmall = List(8) { 1000L } + listOf(10L, 10L)
        assertEquals(8 to 2, foldPayees(eightAndTwoSmall) { it }.let { it.first.size to it.second.size })
        val eightAndOneSmall = List(8) { 1000L } + listOf(10L)
        assertEquals(9 to 0, foldPayees(eightAndOneSmall) { it }.let { it.first.size to it.second.size })
        assertEquals(3, foldPayees(listOf(5L, 3L, 1L)) { it }.first.size)
    }

    @Test fun trendSaysTheEnginesLaterHalfAgainstTheEarlier() {
        // The engine's change is in thousandths of a percent.
        val up = trendTile(SpendingTrend(2, 200, 100, 100_000, "up"))
        assertEquals("+100%", up.value)
        assertEquals(Tone.Negative, up.tone)
        assertEquals("last 2 months against the 2 before", up.note)
        val down = trendTile(SpendingTrend(1, 100, 300, -66_667, "down"))
        assertEquals("-67%", down.value)
        assertEquals(Tone.Positive, down.tone)
        val single = trendTile(null)
        assertEquals("—", single.value)
        assertEquals("needs two months or more", single.note)
        assertEquals("—" to Tone.None, trendTile(SpendingTrend(2, 50, 0, null, "up")).let { it.value to it.tone })
        // The tone is the engine's direction, never the change's sign: spending up from refunds' negative earlier half is red.
        assertEquals(Tone.Negative, trendTile(SpendingTrend(2, 100, -50, -300_000, "up")).tone)
    }

    @Test fun changesSetTheLastFullMonthAgainstTheAverageBefore() {
        val ctx = parseReportBudget(budget(listOf(Triple("c1", "Groceries", "Food"), Triple("c2", "Takeaway", "Food"), Triple("c3", "Rent", "Bills")),
            groupOrder = listOf("Bills", "Food")), today)
        assertEquals(listOf("Bills", "Food", UNCATEGORIZED_BUCKET), ctx.spendingGroups)
        // October is still going: the engine compares September with the two months before it.
        val report = data(listOf(
            month("2026-07", categories = mapOf("c1" to 100L, "c3" to 300L)),
            month("2026-08", categories = mapOf("c1" to 200L, "c3" to 300L)),
            month("2026-09", categories = mapOf("c1" to 600L, "c2" to 50L, "c3" to 300L)),
            month("2026-10", categories = mapOf("c1" to 10L)),
        ), figures = ReportFigures(changes = MonthChanges("2026-09", 2, mapOf("Food" to MonthChange(500, 150)),
            mapOf("c1" to MonthChange(450, 150), "c2" to MonthChange(50, 0)))))
        val groups = changesView(report, ctx, null, "2026-10")!!
        assertEquals("September 2026 against your average", groups.title)
        assertEquals("the 2-month average before it", groups.aside)
        assertEquals(listOf("Food"), groups.rows.map { it.label })
        assertEquals("+5.00", groups.rows[0].valueText)
        assertEquals("avg 1.50", groups.rows[0].detail)
        assertEquals(ReportColors.DIVERGING_NEGATIVE, groups.rows[0].color)
        val food = changesView(report, ctx, "Food", "2026-10")!!
        assertEquals(listOf("Groceries" to "+4.50", "Takeaway" to "+0.50"), food.rows.map { it.label to it.valueText })
        assertTrue(changesView(report, ctx, "Bills", "2026-10")!!.rows.isEmpty())
        val partial = changesView(data(listOf(month("2026-09", categories = mapOf("c1" to 100L)), month("2026-10", categories = mapOf("c1" to 40L))),
            figures = ReportFigures(changes = MonthChanges("2026-10", 1, mapOf("Food" to MonthChange(-60, 100)), mapOf("c1" to MonthChange(-60, 100))))), ctx, null, "2026-10")!!
        assertEquals("October 2026 so far against your average", partial.title)
        assertEquals("-0.60", partial.rows.single().valueText)
        assertEquals(ReportColors.DIVERGING_POSITIVE, partial.rows.single().color)
        // Fewer than two months to compare: none.
        assertNull(changesView(data(listOf(month("2026-10"))), ctx, null, "2026-10"))
    }

    /** The shared `subcategories` figures of a category's page, as the iPhone's test has them. */
    @Test fun aCategoryOpensOnItsSubcategories() {
        val ctx = parseReportBudget(budget(listOf(Triple("c1", "Groceries", "Food"), Triple("c2", "Takeaway", "Food"))), today)
        val subcategories = parseFigures(JSONObject().put("subcategories", JSONObject().put("c1", JSONObject("""
            {"rows":[{"subcategoryId":"s-fresh","name":"Fresh food","slot":1,"amount":500,"months":[200,300],"average":250,"change":{"change":100,"average":200}},
              {"subcategoryId":"s-old","name":"Baby","archived":true,"slot":0,"amount":200,"months":[200,0],"average":100,"change":{"change":-200,"average":200}},
              {"subcategoryId":"s-many","name":"Snacks","ordinal":2,"slot":null,"amount":100,"months":[0,100],"average":50},
              {"subcategoryId":"s-back","name":"Household","slot":2,"amount":-50,"months":[0,-50],"average":-25},
              {"subcategoryId":null,"slot":null,"amount":50,"months":[0,50],"average":25}],
             "averagePerDay":13,"other":{"keys":["s-many"],"amount":100,"months":[0,100],"average":50}}""")))).subcategories
        val months = listOf(month("2026-09", spending = 400, categories = mapOf("c1" to 400L), groups = mapOf("Food" to 400L)),
            month("2026-10", spending = 1_400, categories = mapOf("c1" to 400L, "c2" to 1_000L), groups = mapOf("Food" to 1_400L)))
        val figures = ReportFigures(groups = mapOf("Food" to 1_800L), averages = ReportAverages(categories = mapOf("c1" to 400L, "c2" to 500L)),
            changes = MonthChanges("2026-10", 1, emptyMap(), emptyMap()), subcategories = subcategories)
        val report = data(months, figures = figures, folds = groupFold(months, listOf("Food")))
        // The group's list says which of its categories go deeper, and how they do.
        val food = categoryView(report, ctx, "Food", today)
        assertEquals(setOf("c1"), food.deeper)
        assertEquals(listOf(null, "4 subcategories"), food.rows.map { it.note })
        assertTrue(food.help.startsWith("Select a category to see its subcategories, or its transactions when it has none."))
        assertEquals(listOf("Food", "Food · 4 subcategories"), flatCategoryView(report, ctx, today).rows.map { it.note })

        val scope = ReportScope("2026-09", "2026-10", emptySet(), false, today, 1)
        val view = reportView("categories", report, ctx, scope, ReportOptions(group = "Food", category = "c1")) as CategoryView
        assertEquals("c1" to "Food", view.category to view.groupLabel)
        assertEquals(listOf("Spent in Groceries", "Monthly Average", "Top Subcategory", "Subcategories With Spending"), view.tiles.map { it.label })
        assertEquals(listOf("8.00", "4.00", "Fresh food", "3"), view.tiles.map { it.value })
        assertEquals("44.4% of all spending", view.tiles[0].note)
        // The list ranks them, No subcategory last; the ring keeps their own order, a refund's net left out.
        assertEquals(listOf("Fresh food", "Baby", "Snacks (2)", "Household", "No subcategory"), view.rows.map { it.label })
        assertEquals(listOf(null, "Archived", null, null, null), view.rows.map { it.note })
        assertEquals(listOf(1, 0, ReportColors.OTHER, 2, ReportColors.PLAIN), view.rows.map { it.color })
        assertEquals(listOf("Baby", "Fresh food", "Other", "No subcategory"), view.slices.map { it.label })
        assertEquals(listOf("Baby", "Fresh food"), view.changes?.rows?.map { it.label })
        // The months stack them in the ring's order; a pinned one lists its own, each opening that month's lines.
        val chart = view.months!!
        assertEquals(listOf("Baby", "Fresh food", "Household", "Other", "No subcategory"), chart.chart.series.map { it.label })
        val october = chart.picked.getValue("2026-10")
        assertEquals(listOf("Fresh food", "Snacks (2)", "No subcategory", "Household"), october.map { it.title })
        assertNull("No shares beside a refund", october[0].subtitle)
        assertEquals(listOf<String?>("50.0%", "50.0%"), chart.picked.getValue("2026-09").map { it.subtitle })
        assertEquals(DrillTarget("Groceries", "category", "c1", "2026-10-01", "2026-10-31", "s-fresh"), october[0].drill)
        assertEquals(SubcategoryChoice.PLAIN, october[2].drill?.choice)
        // One month has an average a day, and no months to stack.
        val one = subcategoryView(data(listOf(months[1]), figures = figures), ctx, "c1", null, today)
        assertEquals("0.13", one.tiles[1].value)
        assertNull(one.months)
        // The strip is the category's own spending.
        assertEquals(listOf(400L, 400L), stripModel(months, ctx, "2026-10", "2026-10", "2026-11", "Food", "c1").values)
    }

    @Test fun groupsPastTheSeventhShareTheOtherColour() {
        val categories = (1..8).map { Triple("c$it", "Cat $it", "G$it") }
        val ctx = parseReportBudget(budget(categories), today)
        val september = month("2026-09", spending = 1500, categories = mapOf("c8" to 1000L, "c1" to 500L), groups = mapOf("G1" to 500L, "G8" to 1000L))
        // The engine colours the first seven groups and folds the rest into Other.
        val folds = groupFold(listOf(september), (1..7).map { "G$it" }, listOf("G8"))
        assertEquals(6, folds.groups.color("G7"))
        assertEquals(ReportColors.OTHER, folds.groups.color("G8"))
        val view = categoryView(data(listOf(september), figures = ReportFigures(groups = september.groups, spendingPerDay = 50, groupsWithSpending = 2, biggestGroup = "G8"), folds = folds), ctx, null, today)
        assertEquals(listOf("G8", "G1"), view.rows.map { it.label })
        assertEquals(listOf("G1", "Other"), view.slices.map { it.label })
        assertEquals("G8", view.tiles[2].value)
        assertEquals("10.00 · 66.7%", view.tiles[2].note)
        assertEquals("2", view.tiles[3].value)
        // One month's average is a day's: the engine's, September's 15.00 over its 30 days. Its total says nothing of how many months.
        assertNull(view.tiles[0].note)
        assertEquals("Daily Average" to "0.50", view.tiles[1].label to view.tiles[1].value)
        // A month with no days yet has no average a day.
        assertEquals("—", categoryView(data(listOf(september)), ctx, null, today).tiles[1].value)
        val trends = overTimeView(data(listOf(september), folds = folds), ctx, byGroup = true)
        assertEquals(listOf("G1", "Other"), trends.chart.series.map { it.label })
    }

    @Test fun aPinnedMonthOnOverTimeListsItsCategoriesEachOpeningThatMonth() {
        // As the desktop's Over time: the pinned month's categories, largest first, each opening its transactions that month alone.
        val ctx = parseReportBudget(budget(listOf(Triple("c1", "Groceries", "Food"), Triple("c2", "Takeaway", "Food"), Triple("c3", "Rent", "Bills"))), today)
        val trends = overTimeView(data(listOf(month("2026-09", spending = 1500, categories = mapOf("c1" to 500L, "c3" to 1000L)),
            month("2026-10", spending = 300, categories = mapOf("c2" to 400L, "c1" to -100L, "c3" to 0L)))), ctx, byGroup = true)
        val september = trends.monthCategories.getValue("2026-09")
        assertEquals(listOf("Rent", "Groceries"), september.map { it.title })
        assertEquals(listOf("10.00", "5.00"), september.map { it.value })
        assertEquals("Bills · 66.7%", september[0].subtitle)
        assertEquals(DrillTarget("Rent", "category", "c3", "2026-09-01", "2026-09-30"), september[0].drill)
        assertEquals("2026-09" to "2026-09", drillMonths(september[0].drill!!))
        // A refund makes the month's figures signed: no shares, and no zero rows.
        val october = trends.monthCategories.getValue("2026-10")
        assertEquals(listOf("c2", "c1"), october.map { it.key })
        assertEquals("Food", october[1].subtitle)
        assertEquals(Tone.Positive, october[1].tone)
        // A category opened from the report's own list reads the report's months.
        assertNull(drillMonths(DrillTarget("Rent", "category", "c3")))
        assertNull(drillMonths(DrillTarget("1 Sep", "day", "2026-09-01", "2026-09-01", "2026-09-01")))
    }

    @Test fun overTimesMonthsAreBarsInTheChartsColours() {
        val ctx = parseReportBudget(budget(listOf(Triple("c1", "Groceries", "Food"), Triple("c3", "Rent", "Bills")), groupOrder = listOf("Bills", "Food")), today)
        val months = listOf(month("2026-09", spending = 1500, categories = mapOf("c1" to 500L, "c3" to 1000L), groups = mapOf("Food" to 500L, "Bills" to 1000L)),
            month("2026-10", spending = 300, categories = mapOf("c1" to 300L), groups = mapOf("Food" to 300L)), month("2026-11"))
        val trends = overTimeView(data(months, folds = groupFold(months, listOf("Bills", "Food"))), ctx, byGroup = true)
        // The rows say the month and what it came to; what it was made of is its bar.
        assertTrue(trends.rows.all { it.subtitle == null })
        val colours = trends.chart.series.associate { it.label to it.color }
        val september = trends.splits.getValue("2026-09")
        assertEquals(listOf(colours["Bills"] to 1000f, colours["Food"] to 500f), september.parts)
        assertEquals(1f, september.fraction)
        assertEquals(listOf("Bills" to "10.00", "Food" to "5.00"), september.figures.map { it.label to it.value })
        // A shorter month is a shorter bar, of its own groups alone; one with no spending has none.
        val october = trends.splits.getValue("2026-10")
        assertEquals(.2f, october.fraction)
        assertEquals(listOf("Food"), october.figures.map { it.label })
        assertNull(trends.splits["2026-11"])
        // In total there's one part, which the row's own figure says.
        assertEquals(emptyList<Readout>(), overTimeView(data(months), ctx, byGroup = false).splits.getValue("2026-09").figures)
    }

    @Test fun overTimesHighestAndLowestMonthsAreTheEngines() {
        val ctx = parseReportBudget(budget(), today)
        val months = listOf(month("2026-09", spending = 900), month("2026-10", spending = 400), month("2026-11"))
        val trends = overTimeView(data(months, figures = ReportFigures(highestMonth = "2026-09", lowestMonth = "2026-10")), ctx, byGroup = false)
        assertEquals("9.00" to reportMonthName("2026-09"), trends.tiles[1].value to trends.tiles[1].note)
        assertEquals("4.00" to reportMonthName("2026-10"), trends.tiles[2].value to trends.tiles[2].note)
        // None from the engine: nothing to show.
        assertEquals("—" to null, overTimeView(data(months), ctx, byGroup = false).tiles[2].let { it.value to it.note })
    }

    @Test fun calendarCountsDaysUpToTodayAndAveragesWeekdays() {
        val days = calendarDays("2026-10-01", "2026-10-05")
        assertEquals(listOf("2026-10-01", "2026-10-02", "2026-10-03", "2026-10-04", "2026-10-05"), days)
        val values = mapOf("2026-10-01" to 1000L, "2026-10-03" to 500L, "2026-10-05" to 301L)
        // The engine's calendar through today, its weekdays Sunday first; the chart starts the week on Monday here.
        val calendar = CalendarFigures(5, 360, 2, "2026-10-01", 1000, listOf(0L, 301, 0, 0, 1000, 0, 500),
            listOf("2026-10-01" to 1000L, "2026-10-03" to 500L, "2026-10-05" to 301L), "2026-10-01", "2026-10-05")
        val ctx = parseReportBudget(budget(), today)
        val view = calendarView(data(listOf(month("2026-10")), days = values, figures = ReportFigures(calendar = calendar)), ctx,
            ReportScope("2026-10", "2026-10", emptySet(), false, LocalDate.of(2026, 10, 5), 1))
        assertEquals(listOf(301.0, 0.0, 0.0, 1000.0, 0.0, 500.0, 0.0), view.weekdays.series.single().values)
        assertEquals(listOf("3.60", "2", "10.00", "Thursday"), view.tiles.map { it.value })
        assertEquals("of 5 days · 40.0%", view.tiles[1].note)
        assertEquals("2026-10-01", view.tiles[2].note)
        assertEquals("10.00 on average", view.tiles[3].note)
        val heat = view.heat!!
        assertEquals(3, heat.lead)
        assertEquals(listOf(4, 0, 2, 0, 1), heat.levels)
        assertEquals(listOf("2026-10-01", "2026-10-03", "2026-10-05"), view.biggest.map { it.key })
        assertEquals(DrillTarget("Thursday 2026-10-01", "day", "2026-10-01", "2026-10-01", "2026-10-01"), view.biggest[0].drill)
    }

    private fun line(key: String, section: String, start: Long, end: Long) = JSONObject().put("key", key).put("accountId", key).put("section", section)
        .put("part", "whole").put("asOf", JSONObject.NULL).put("start", start).put("end", end)
    private fun total(section: String, start: Long, end: Long) = JSONObject().put("section", section).put("start", start).put("end", end)
    private fun span(start: Long, end: Long) = JSONObject().put("start", start).put("end", end)

    private val sideAccounts = listOf(account("a1", "Checking", "cash", "checking"), account("a2", "Savings", "cash", "savings"), account("a3", "Visa", "credit"),
        account("a4", "Amex", "credit"), account("a5", "Invest", "tracking", "investment", netWorth = false), account("a7", "Spare", "tracking"))

    /**
     * The engine's statement (`balanceSheet`) over [sideAccounts]: the side follows the balance, so an overdrawn bank
     * account is owed and a card in credit owned, and the account left out of net worth is apart.
     */
    private fun sides() = parseBalanceSheet(JSONObject().put("from", "2026-10").put("to", "2026-10")
        .put("assets", JSONArray(listOf(line("a1", "cash", 4000, 5000), line("a4", "inCredit", 0, 300), line("a7", "otherAssets", 0, 0))))
        .put("debts", JSONArray(listOf(line("a2", "overdrawn", -100, 200), line("a3", "creditCards", 1000, 1500))))
        .put("apart", JSONArray(listOf(line("a5", "Other investments", 9000, 10000))))
        .put("sections", JSONObject().put("assets", JSONArray(listOf(total("cash", 4000, 5000), total("otherAssets", 0, 0), total("inCredit", 0, 300))))
            .put("debts", JSONArray(listOf(total("creditCards", 1000, 1500), total("overdrawn", -100, 200)))))
        .put("totals", JSONObject().put("assets", span(4000, 5300)).put("debts", span(900, 1700)).put("netWorth", span(3100, 3600)))
        .put("startUnknown", JSONArray()).put("unsplit", JSONArray()).put("crossed", true)
        .put("cash", JSONObject().put("liquid", 5000).put("budget", 5000).put("broker", 0).put("other", 0).put("showBroker", false)
            .put("covered", JSONObject().put("tenths", 25).put("months", 3).put("moreThanTenYears", false)))
        .put("held", JSONObject()))

    @Test fun balanceSheetSaysTheEnginesStatement() {
        val ctx = parseReportBudget(budget(accounts = sideAccounts), today)
        val view = balanceSheetView(sides(), ctx, today)
        // Net worth leads, its change its note; what's owed says its share of what's owned.
        assertEquals(listOf("Net Worth", "Total Assets", "Total Debts"), view.tiles.map { it.label })
        assertEquals(listOf("36.00", "53.00", "17.00"), view.tiles.map { it.value })
        assertEquals(listOf("+5.00 in this period", null, "32.1% of assets"), view.tiles.map { it.note })
        // The cash, part by part: nothing at a broker without investments, and no other cash where there's none.
        assertEquals(SheetCash("50.00", listOf(FigureRow("cash:budget", "Budget Cash", "50.00")), "Budget cash covers 2.5 months of budget spending."), view.cash)
        assertTrue(view.statement.any { it.title == "Invest · other investments" })
        assertTrue(view.help.endsWith("whatever their type."))
        assertTrue(view.help.startsWith("Balances at the start of October 2026 and the end of October 2026."))
    }

    @Test fun cashCoverageSaysTenthsUnderTenMonthsWholeMonthsToTenYearsAndNoMore() {
        // The engine's rounding: 2.46 months, 0.96, 0.4, 9.97, 36.6, 120 and 1,676.
        assertEquals("Budget cash covers 2.5 months of budget spending.", cashCoverage(Coverage(25, 2, false)))
        assertEquals("Budget cash covers 1 month of budget spending.", cashCoverage(Coverage(10, 1, false)))
        assertEquals("Budget cash covers 0.4 months of budget spending.", cashCoverage(Coverage(4, 0, false)))
        assertEquals("Budget cash covers 10 months of budget spending.", cashCoverage(Coverage(100, 10, false)))
        assertEquals("Budget cash covers 37 months of budget spending.", cashCoverage(Coverage(366, 37, false)))
        assertEquals("Budget cash covers 120 months of budget spending.", cashCoverage(Coverage(1200, 120, false)))
        assertEquals("Budget cash covers more than 10 years of budget spending.", cashCoverage(Coverage(16760, 1676, true)))
        assertNull(cashCoverage(null))
    }

    @Test fun signedBarsUseEachListsFullExtentAndAnIndependentZero() {
        val assets = sheetBars(mapOf("fund" to 900L, "option" to -100L))
        assertEquals(SheetBar(.1f, 1f), assets["fund"])
        assertEquals(SheetBar(.1f, 0f), assets["option"])
        assertEquals(SheetBar(0f, 1f), sheetBars(mapOf("card" to 75L))["card"])
        assertEquals(SheetBar(1f, 0f), sheetBars(mapOf("short" to -5L))["short"])
        assertEquals(SheetBar(0f, 0f), sheetBars(mapOf("none" to 0L))["none"])
    }

    @Test fun eachAccountsBarIsAShareOfTheLargestBalanceAndStaysInItsRow() {
        val ctx = parseReportBudget(budget(accounts = sideAccounts), today)
        val view = balanceSheetView(sides(), ctx, today)
        val bars = view.bars.filterKeys { it.startsWith("group:") }.mapValues { it.value.end - it.value.zero }
        // An account below zero is owed, on the other side: no asset's bar runs backwards, and none past its row.
        assertEquals(setOf("group:a1", "group:a4", "group:a7"), bars.keys)
        assertEquals(1f, bars.getValue("group:a1"), 1e-6f)
        assertEquals(.06f, bars.getValue("group:a4"), 1e-6f)
        assertEquals(0f, bars.getValue("group:a7"), 1e-6f)
        assertTrue(bars.values.all { it in -1f..1f })
    }

    @Test fun theForecastListsTheBillsAndIncomeItPlansAndAddsWhatItAssumesToTheLine() {
        val data = parseForecast(JSONObject("""{"balances":{"b1":100000},"recentSpending":30000,"events":[
            {"date":"2026-10-22","amount":-3000,"payee":"Gym","accountId":"b1","categoryId":"c1","scheduleId":"s1","spending":3000},
            {"date":"2026-10-25","amount":-60000,"payee":"Broker","accountId":"b1","categoryId":"c9","scheduleId":"s9","invested":true,"spending":0}],
            "ahead":{"everyday":36500,"suggested":36500,"everydaySource":"both","everydayTyped":false,"historyMonths":2,"historySpending":40000,"covered":0,
              "income":400000,"incomeMonthly":400000,"incomeSource":"expected","payday":22,"paydayTyped":true,"wholeBudget":true,
              "planned":[{"date":"2026-10-22","amount":400000},{"date":"2026-10-24","amount":-20000,"categoryId":"c1"}],
              "change":[0,398800,397600,376400,375200]},
            "opening":100000,"knownIn":0,"knownOut":63000,"known":[100000,97000,97000,97000,37000],"line":[100000,495800,494600,473400,412200],
            "lowest":{"date":"2026-10-21","balance":100000},"end":412200,"monthEnds":[{"date":"2026-10-25","balance":412200}],
            "comingUp":[{"date":"2026-10-22","amount":400000,"planned":0,"balance":500000},{"date":"2026-10-22","amount":-3000,"event":0,"balance":497000},
              {"date":"2026-10-24","amount":-20000,"planned":1,"balance":477000},{"date":"2026-10-25","amount":-60000,"event":1,"balance":417000}]}"""))
        assertEquals(listOf(false, true), data.events.map { it.invested })
        assertEquals(22, data.ahead.payday)
        // The engine's lines and Coming up, each line naming its event or planned bill.
        assertEquals(listOf(100000L, 495800L, 494600L, 473400L, 412200L), data.line)
        assertEquals(listOf("Gym", "Broker"), data.comingUp.mapNotNull { it.event?.payee })
        assertEquals(listOf(400000L, -20000L), data.comingUp.mapNotNull { it.planned?.amount })
        val view = forecastView(data, parseReportBudget(budget(listOf(Triple("c1", "Rent", "Bills"))), today), 3, today)
        assertEquals(listOf("Income · expected", "Gym", "Rent · target", "Broker"), view.rows.take(4).map { it.title })
        assertEquals(listOf("5,000.00", "4,970.00", "4,770.00", "4,170.00"), view.rows.map { it.balance })
        assertEquals(listOf("2026-10-21", "2026-10-25"), view.chart.keys.let { listOf(it.first(), it.last()) })
        assertEquals(listOf("1,000.00", "1,000.00", "4,122.00", "0.00", "630.00"), view.tiles.map { it.value })
        assertEquals("today", view.tiles[1].note)
        assertTrue(view.rows[2].detail.endsWith("From your target"))
        assertEquals("365.00", view.everydayText)
        assertEquals("From your monthly targets and your last 2 months of spending (400.00 a month). Each month you record counts for more, until three.", view.help)
        assertEquals("4,000.00", view.incomeText)
        assertEquals("Your expected income, less what's already scheduled. It arrives on the 22nd.", view.incomeHelp)
        // The income sheet starts from the budget's expected income, the one it would change.
        assertEquals(400000L, view.expected)
        assertEquals("Balances here count known transactions, and bills and income from your plan; not everyday spending.", view.footnote)
        assertTrue(view.wholeBudget)
    }

    @Test fun theForecastSaysWhatItLeavesOutAndWhy() {
        fun view(more: String) = forecastView(parseForecast(JSONObject("""{"balances":{"b1":100000},"recentSpending":0,"events":[]$more}""")),
            parseReportBudget(budget(), today), 3, today)
        fun missing(more: String) = view(more).missing.map { line -> line.filterNot { it in '\u2066'..'\u2069' } }
        assertEquals(emptyList<String>(), missing(""))
        assertNull(view("").incomplete)
        // A certificate that pays into a closed account: its money arrives nowhere the forecast can count.
        assertEquals(listOf("Certificate 3 pays into Old savings, which is closed, so its money is missing here."),
            missing(""","closedPayouts":[{"name":"Certificate 3","destination":"Old savings"}]"""))
        // A loan that couldn't be projected is said apart, with what's due.
        val both = view(""","incomplete":true,"closedPayouts":[{"name":"Certificate 3","destination":"Old savings"}]""")
        assertEquals("A planned loan couldn't be projected, so its payments are missing here." to 1, both.incomplete to both.missing.size)
    }

    @Test fun scheduledSpendingWithNoCategoryNeedsOneAndMoneyInAndOutOfUnassignedIsItsOwn() {
        // The gym has no category: it needs one. The salary and a payment taken from Unassigned are Unassigned's.
        val data = parseForecast(JSONObject("""{"balances":{"b1":100000},"recentSpending":30000,"events":[
            {"date":"2026-10-22","amount":-6000,"payee":"Gym","accountId":"b1","scheduleId":"s1","spending":6000,"needsCategory":true},
            {"date":"2026-10-23","amount":90000,"payee":"Employer","accountId":"b1","scheduleId":"s2","spending":0},
            {"date":"2026-10-24","amount":-2000,"payee":"Fix","accountId":"b1","scheduleId":"s3","spending":0}],
            "comingUp":[{"date":"2026-10-22","amount":-6000,"event":0,"balance":94000},{"date":"2026-10-23","amount":90000,"event":1,"balance":184000},
              {"date":"2026-10-24","amount":-2000,"event":2,"balance":182000}]}"""))
        val rows = forecastView(data, parseReportBudget(budget(), today), 3, today).rows
        assertEquals(listOf(true, false, false), rows.map { it.detail.endsWith(Words[R.string.category_needed]) })
        assertEquals(listOf(false, true, true), rows.map { it.detail.endsWith(Words[R.string.category_unassigned]) })
    }

    @Test fun moneyThatHasNotArrivedIsExpectedNotEntered() {
        // Savings interest to come and a payment dated ahead: neither is a schedule's, and only one is entered.
        val data = parseForecast(JSONObject("""{"balances":{"b1":100000},"recentSpending":0,"events":[
            {"date":"2026-10-22","amount":900,"payee":"Estimated savings interest","accountId":"b1","expected":true},
            {"date":"2026-10-23","amount":-6000,"payee":"Gym","accountId":"b1","categoryId":"c1"}],
            "comingUp":[{"date":"2026-10-22","amount":900,"event":0,"balance":100900},{"date":"2026-10-23","amount":-6000,"event":1,"balance":94900}]}"""))
        assertEquals(listOf("Estimated savings interest · expected", "Gym · entered"), forecastView(data, parseReportBudget(budget(), today), 3, today).rows.map { it.title })
    }

    /** Review 6 (A6-F51): a scheduled transfer with no payee is named as the register names it, in Coming up and Due now alike. */
    @Test fun aScheduledTransferIsNamedAsTheRegisterNamesIt() {
        val accounts = listOf(JSONObject().put("id", "b1").put("name", "Checking").put("kind", "cash"),
            JSONObject().put("id", "loan").put("name", "Auto Loan").put("kind", "tracking").put("onBudget", false))
        val b = budget(listOf(Triple("c1", "Car Payment", "Bills")), accounts).put("schedules", JSONArray().put(JSONObject().put("id", "s1")
            .put("transaction", JSONObject().put("accountId", "b1").put("transferAccountId", "loan").put("payee", ""))))
        val transfer = ForecastEvent("2026-10-22", -32000, "", "b1", null, "c1", "s1")
        val data = ForecastData(mapOf("b1" to 100000L), listOf(transfer),
            dueNow = listOf(ForecastDue("schedule", "s1", null, "", "b1", "c1", -32000, "2026-10-05", "2026-10-05", 1, null)),
            opening = 100000, comingUp = listOf(ForecastItem("2026-10-22", -32000, transfer, null, 68000)))
        val view = forecastView(data, parseReportBudget(b, today), 3, today)
        assertEquals("Transfer: Auto Loan", view.rows.first().title)
        assertEquals("Transfer: Auto Loan", view.dueNow.single().title)
    }

    @Test fun theForecastSaysTheChosenAccountsAndWhatItAssumes() {
        // What the engine sends for two of three accounts: how many, their opening balance, the move between them left out.
        val data = ForecastData(mapOf("b1" to 100000L, "b2" to 50000L, "b3" to 20000L), listOf(
            ForecastEvent("2026-10-22", -3000, "Rent", "b1", null, "c1", "s1", spending = 3000),
            ForecastEvent("2026-11-01", 200000, "Salary", "b1", null, null, "s3"),
        ), ForecastAhead(everyday = 29000, suggested = 29000, everydaySource = "history", historyMonths = 3), accountCount = 2, opening = 150000, knownIn = 200000, knownOut = 3000)
        val view = forecastView(data, parseReportBudget(budget(), today), 3, today)
        assertEquals("1,500.00", view.tiles[0].value)
        assertEquals("in 2 budget accounts", view.tiles[0].note)
        assertEquals("290.00", view.everydayText)
        assertNull(view.suggestion)
        assertEquals("Balances here count known transactions only.", view.footnote)
        assertNull("it goes by what came in: nothing typed to change", view.expected)
        val typed = data.copy(ahead = data.ahead.copy(everyday = 100, everydayTyped = true))
        val edited = forecastView(typed, parseReportBudget(budget(), today), 3, today)
        assertEquals("Use the suggested 290.00" to "Typed by you, and kept with the budget.", edited.suggestion to edited.help)
    }

    @Test fun anAverageSaysHowManyMonthsItsOverOnlyWhenTheReportShowsMore() {
        val ctx = parseReportBudget(budget(listOf(Triple("c1", "Groceries", "Food"))), today)
        fun report(over: Int) = data(listOf("2026-08", "2026-09", "2026-10").map { month(it, spending = 30000, categories = mapOf("c1" to 30000L), groups = mapOf("Food" to 30000L)) },
            figures = ReportFigures(spendingPerMonth = 45000, averageMonths = over, averages = ReportAverages(groups = mapOf("Food" to 45000L))))
        assertEquals("450.00 a month · over 2 months", incomeExpenseView(report(2), ctx, someCategories = false).tiles[1].note)
        assertEquals("450.00 a month", incomeExpenseView(report(3), ctx, someCategories = false).tiles[1].note)
        assertEquals("over 2 months", categoryView(report(2), ctx, null, today).tiles[1].note)
        assertNull(categoryView(report(3), ctx, null, today).tiles[1].note)
    }

    @Test fun incomeAgainstExpenseMatchesTheDesktopTiles() {
        val ctx = parseReportBudget(budget(listOf(Triple("c1", "Groceries", "Food"))), today)
        val view = incomeExpenseView(data(listOf(
            month("2026-09", income = 100000, spending = 80000, categories = mapOf("c1" to 80000L), sources = mapOf("Employer" to 100000L),
                groups = mapOf("Food" to 80000L), rate = 20_000, runningNetIncome = 20000),
            month("2026-10", spending = 30000, categories = mapOf("c1" to 30000L), groups = mapOf("Food" to 30000L), runningNetIncome = -10000),
        ), figures = ReportFigures(netIncome = -10000, surplusRate = -10_000, surplusMonths = 1, bestMonth = "2026-09", spendingPerMonth = 55000,
            incomePerMonth = 50000, surplusPerMonth = -5000, averages = ReportAverages(groups = mapOf("Food" to 55000L)))),
            ctx, someCategories = false)
        assertEquals(listOf("1,000.00", "1,100.00", "-100.00", "-10.0%", "1 of 2"), view.tiles.map { it.value })
        assertEquals("500.00 a month", view.tiles[0].note)
        assertEquals("-50.00 a month", view.tiles[2].note)
        assertEquals(Tone.Negative, view.tiles[2].tone)
        assertEquals("best: September 2026", view.tiles[4].note)
        assertEquals(listOf(20.0, null), view.rate.series.single().values)
        assertEquals(listOf(20000.0, -10000.0), view.cumulative.series.single().values)
        assertEquals("Income 1,000.00 · Spending 800.00 · Rate 20%", view.months[0].subtitle)
        assertEquals("Income 0.00 · Spending 300.00 · Rate —", view.months[1].subtitle)
        assertEquals(Tone.Negative, view.months[1].tone)
        assertEquals(listOf("Income", "Employer", "Total Income", "Spending", "Food", "Total Spending", "Budget Surplus", "Surplus Rate"), view.table.map { it.title })
        assertEquals(listOf("Groceries"), view.children["Food"]?.map { it.title })
        assertEquals("1,100.00" to "avg 550.00 a month", view.table.single { it.key == "g:Food" }.let { it.value to it.subtitle })
    }

    @Test fun axisLabelsAreShort() {
        assertEquals("0", compactMoney(0.0, "."))
        assertEquals("950", compactMoney(95000.0, "."))
        assertEquals("1000", compactMoney(99999.0, "."))
        assertEquals("1K", compactMoney(100000.0, "."))
        assertEquals("1.5K", compactMoney(150000.0, "."))
        assertEquals("12K", compactMoney(1200000.0, "."))
        assertEquals("1.2M", compactMoney(120000000.0, "."))
        assertEquals("15M", compactMoney(1500000000.0, "."))
        assertEquals("-1.5K", compactMoney(-150000.0, "."))
        assertEquals("1,5K", compactMoney(150000.0, ","))
        assertEquals(XTick("Oct", "Oct 2026", 2026), monthXTick("2026-10"))
        assertEquals("Sep", monthAbbrev("2026-09-01"))
        assertEquals("33.3%", share(1, 3))
        assertEquals("—", share(5, 0))
        assertEquals("-25.0%", share(-1, 4))
        assertEquals("12.3", jsNumber(12.3))
        assertEquals("20", jsNumber(20.0))
    }

    @Test fun chartsOpenOnTheLastCompleteMonthAndSayWhichIsUnderWay() {
        val keys = listOf("2026-08", "2026-09", "2026-10")
        val series = listOf(ColumnSeries("in", "Income", 0, listOf(100.0, 200.0, 50.0)), ColumnSeries("out", "Spending", 1, listOf(-80.0, -120.0, -10.0)))
        val chart = columnModel("Chart", keys, series, { it.toLong().toString() }, { it.toLong().toString() }, null, current = "2026-10")
        assertEquals(2, chart.partial)
        assertEquals(1, chart.opening)
        assertEquals("October 2026 so far", chart.titles[2])
        assertEquals("September 2026", chart.titles[1])
        // A finished range opens on its last month; a plan ahead has none under way.
        assertEquals(2, columnModel("Chart", keys, series, { "" }, { "" }, null, current = "2026-11").opening)
        assertEquals(-1, linesModel("Plan", keys, listOf(LineSeries("a", "A", 0, listOf(1.0, 2.0, 3.0))), { "" }, { "" }, null, current = null).partial)
    }

    @Test fun aPartOnItsOwnIsItsOwnTotalAndAChartCanOpenElsewhere() {
        val keys = listOf("2026-09", "2026-10")
        val series = listOf(ColumnSeries("a", "Bills", 0, listOf(100.0, 50.0)), ColumnSeries("b", "Food", 1, listOf(20.0, 0.0)))
        val chart = columnModel("Chart", keys, series, { it.toLong().toString() }, { it.toLong().toString() }, null, current = null, opensOn = 0)
        assertEquals(listOf("100", "20", "120"), chart.readouts[0].map { it.value })
        assertEquals(listOf("Bills"), chart.readouts[1].map { it.label })
        assertEquals(0, chart.opening)
    }

    @Test fun hidingASeriesRescalesTheRestAndDropsTheTotal() {
        val keys = listOf("2026-09", "2026-10")
        val chart = columnModel("Chart", keys, listOf(ColumnSeries("a", "Assets", 0, listOf(90_000.0, 100_000.0)), ColumnSeries("d", "Debts", 1, listOf(-2_000.0, -3_000.0))),
            { it.toLong().toString() }, { it.toLong().toString() }, null, line = LineOverlay("Net worth", ReportColors.LINE, listOf(88_000.0, 97_000.0)), current = null)
        val debts = chart.without(setOf("Assets", "Net worth"))
        assertEquals(listOf("d"), debts.series.map { it.key })
        assertNull(debts.line)
        // The scale is the debts' alone now, and says so.
        assertTrue(debts.ticks.last() <= 0.0 && debts.ticks.first() >= -5_000.0)
        assertEquals(debts.ticks.map { it.toLong().toString() }, debts.tickLabels)
        assertEquals(listOf("Debts"), debts.readouts[1].map { it.label })
        // Hiding everything hides nothing.
        assertEquals(chart, chart.without(setOf("Assets", "Debts", "Net worth")))
        assertEquals(chart, chart.without(emptySet()))
    }

    @Test fun payeeTilesTakeTheirGroupsColour() {
        val ctx = parseReportBudget(budget(listOf(Triple("c1", "Groceries", "Food"), Triple("c2", "Rent", "Bills")), groupOrder = listOf("Bills", "Food")), today)
        val payees = listOf(PayeeSpend("Landlord", 10_000, 1, "c2"), PayeeSpend("Market", 4_000, 6, "c1")) + (1..8).map { PayeeSpend("Shop $it", 500, 1, null) }
        val october = listOf(month("2026-10", spending = 16_000, groups = mapOf("Bills" to 10_000L, "Food" to 4_000L)))
        val view = payeeView(data(october, folds = groupFold(october, listOf("Bills", "Food"))).copy(payees = payees), ctx)
        val colors = view.map.associate { it.key to it.color }
        assertEquals(0, colors["Landlord"])
        assertEquals(1, colors["Market"])
        assertEquals(ReportColors.OTHER, colors["Shop 1"])
        assertEquals(listOf("Bills", "Food"), view.legend.map { it.label })
    }

    @Test fun ticksAreRoundAndIncludeZero() {
        assertEquals(listOf(0.0, 250.0, 500.0, 750.0, 1000.0, 1250.0), niceTicks(0.0, 1234.0))
        assertEquals(listOf(-500.0, -250.0, 0.0, 250.0, 500.0, 750.0, 1000.0), niceTicks(-300.0, 900.0))
        assertEquals(listOf(0.0, 1.0), niceTicks(0.0, 0.0))
        assertEquals(listOf(0.0, 0.2, 0.4, 0.6, 0.8, 1.0), niceTicks(0.0, 1.0))
    }

    @Test fun heatLevelsAreQuintiles() {
        val scale = heatLevels(listOf(0L, 10, 20, 30, 40, 50))
        assertEquals(listOf(0, 1, 1, 2, 4, 5), listOf(0L, 10, 20, 25, 50, 60).map(scale::level))
        assertEquals(0, heatLevels(listOf(0L, -5)).level(100))
    }

    @Test fun squarifiedTilesFillTheBox() {
        val values = listOf(6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0)
        val tiles = squarify(values, { it }, 6.0, 4.0)
        assertEquals(values.size, tiles.size)
        tiles.forEach { t ->
            assertEquals(t.item, t.w * t.h, 1e-9)
            assertTrue(t.x >= -1e-9 && t.y >= -1e-9 && t.x + t.w <= 6 + 1e-9 && t.y + t.h <= 4 + 1e-9)
        }
        assertEquals(24.0, tiles.sumOf { it.w * it.h }, 1e-9)
        assertTrue(squarify(values, { it }, 0.0, 4.0).isEmpty())
    }

    @Test fun filtersReadAsAllNoneOneOrACount() {
        val groups = listOf(FilterGroup("Budget", listOf(FilterItem("a", "Checking"), FilterItem("b", "Savings"))), FilterGroup("Tracking", listOf(FilterItem("c", "House"))))
        assertEquals("All accounts", filterSummary(groups, emptySet(), "All accounts", "accounts"))
        assertEquals("Checking", filterSummary(groups, setOf("a"), "All accounts", "accounts"))
        assertEquals("2 accounts", filterSummary(groups, setOf("a", "c"), "All accounts", "accounts"))
        assertEquals("None", filterSummary(groups, setOf(""), "All accounts", "accounts"))
        assertEquals(setOf("b", "c"), filterToggle(groups, emptySet(), listOf("a"), false))
        assertEquals(emptySet<String>(), filterToggle(groups, setOf("b", "c"), listOf("a"), true))
        assertEquals(setOf(""), filterToggle(groups, setOf("a"), listOf("a"), false))
        assertEquals(setOf("c"), filterToggle(groups, emptySet(), listOf("a", "b"), false))
        assertTrue(filterIsOn(emptySet(), "x"))
        assertTrue(!filterIsOn(setOf(""), "a"))
    }

    @Test fun reportsParseInEngineOrder() {
        val json = JSONObject().put("months", JSONArray().put(JSONObject().put("month", "2026-10").put("income", 5).put("spending", 3)
            .put("categories", JSONObject().put("b", 2).put("a", 1))))
            .put("payees", JSONObject().put("B", JSONObject().put("amount", 100).put("count", 2)).put("A", JSONObject().put("amount", 300).put("count", 1)))
            .put("ageOfMoney", JSONObject.NULL).put("ageOfMoneyByMonth", JSONObject().put("2026-10", JSONObject.NULL).put("2026-09", 12))
            .put("transactionCount", 3).put("income", 5).put("spending", 3)
        val report = parseReport(json)
        assertEquals(listOf("A", "B"), report.payees.map { it.name })
        assertEquals(listOf("a", "b"), report.months.single().categories.keys.toList())
        assertNull(report.ageOfMoney)
        assertEquals(mapOf("2026-09" to 12L, "2026-10" to null), report.ageOfMoneyByMonth)
        assertEquals(3L, report.transactionCount)
        assertEquals(emptyMap<String, Long>(), report.openingAccounts)
        // An engine from before money moved into investments was left out says nothing of it: none.
        assertEquals(0L, report.invested)
        assertEquals(0L, report.months.single().invested)
        val invested = parseReport(json.put("invested", 250000).put("months", JSONArray()
            .put(JSONObject().put("month", "2026-09").put("invested", 300000)).put(JSONObject().put("month", "2026-10").put("invested", -50000))))
        assertEquals(250000L, invested.invested)
        assertEquals(listOf(300000L, -50000L), invested.months.map { it.invested })
    }

    /** The engine's figures beside the totals (reports/figures.rs): spending that needs a category is a group of its own, by the engine's key. */
    @Test fun reportFiguresParseAsTheEngineSendsThem() {
        val report = parseReport(JSONObject("""{"months":[{"month":"2026-10","groups":{"Food":700,"__uncategorized":300},"netFlow":-50,"runningNetFlow":-50,
              "runningNetIncome":200,"surplusRate":null,"netWorthChange":40,"otherChange":10}],
            "groups":{"Food":700,"__uncategorized":300},"biggestGroup":"Food","netIncome":200,"surplusRate":16667,"bestMonth":null,
            "accountsRange":[{"accountId":"a1","start":10,"end":50,"change":40,"low":20,"high":60,"idle":false}],"biggestMover":"a1",
            "biggestSource":"","spendingPerDay":null,"averagePerTransaction":250,"trend":null,"incomePerMonth":600,"surplusPerMonth":200,"netFlowPerMonth":-50,
            "inflowPerMonth":650,"outflowPerMonth":700,"highestMonth":"2026-10","lowestMonth":null,"netWorthChangeRate":400000,"marketShare":null,
            "averages":{"groups":{"Food":700,"__uncategorized":300},"categories":{"c1":700},"incomeSources":{"":600},"groupsPerDay":{"Food":33}},
            "calendar":{"days":21,"average":48,"noSpendDays":20,"biggestDay":{"date":"2026-10-03","amount":1000},"weekdays":[0,1,2,3,4,5,6],
              "biggestDays":[{"date":"2026-10-03","amount":1000},{"date":"2026-10-01","amount":5}],"from":"2026-10-01","to":"2026-10-21"},
            "changes":{"month":"2026-09","months":2,"groups":{"__uncategorized":{"change":-5,"average":20}},"categories":{"c1":{"change":7,"average":3}}},
            "cashAge":{"change":null,"highest":12,"lowest":12},"incomeLead":"spendingMore"}"""))
        val m = report.months.single()
        assertEquals(mapOf("Food" to 700L, UNCATEGORIZED_BUCKET to 300L), m.groups)
        assertEquals(listOf(-50L, -50L, 200L, 40L, 10L), listOf(m.netFlow, m.runningNetFlow, m.runningNetIncome, m.netWorthChange, m.otherChange))
        assertNull(m.surplusRate)
        val f = report.figures
        assertEquals(mapOf("Food" to 700L, UNCATEGORIZED_BUCKET to 300L), f.groups)
        assertEquals(listOf<Any?>("Food", 200L, 16667L, null), listOf(f.biggestGroup, f.netIncome, f.surplusRate, f.bestMonth))
        assertEquals(listOf(AccountRange("a1", 10, 50, 40, 20, 60)), f.accountsRange)
        // A blank payee is a source like any other; none is none.
        assertEquals("", f.biggestSource)
        assertNull(f.spendingPerDay)
        assertEquals(250L, f.averagePerTransaction)
        assertEquals(listOf(600L, 200L, -50L, 650L, 700L), listOf(f.incomePerMonth, f.surplusPerMonth, f.netFlowPerMonth, f.inflowPerMonth, f.outflowPerMonth))
        assertEquals(ReportAverages(mapOf("Food" to 700L, UNCATEGORIZED_BUCKET to 300L), mapOf("c1" to 700L), mapOf("" to 600L), mapOf("Food" to 33L)), f.averages)
        assertEquals(listOf<Any?>("2026-10", null, 400000L, null), listOf(f.highestMonth, f.lowestMonth, f.netWorthChangeRate, f.marketShare))
        assertNull(f.trend)
        assertEquals(CalendarFigures(21, 48, 20, "2026-10-03", 1000, listOf(0L, 1, 2, 3, 4, 5, 6), listOf("2026-10-03" to 1000L, "2026-10-01" to 5L),
            "2026-10-01", "2026-10-21"), f.calendar)
        assertEquals(MonthChanges("2026-09", 2, mapOf(UNCATEGORIZED_BUCKET to MonthChange(-5, 20)), mapOf("c1" to MonthChange(7, 3))), f.changes)
        assertEquals(listOf(null, 12L, 12L), listOf(f.cashAgeChange, f.cashAgeHighest, f.cashAgeLowest))
        assertEquals("spendingMore", f.incomeLead)
    }

    @Test fun spendingAndIncomeSayWhatMovedIntoInvestments() {
        val spending = listOf("categories", "payees", "trends", "calendar")
        val income = listOf("incomeExpense", "income", "cashflow")
        // Every view of the two reports says it, in the sentence for the way the money went.
        (spending + income).forEach { view ->
            assertEquals(view, "2,500.00 moved into investments isn't counted here.", investedNote(view, 250000, "USD"))
            assertEquals(view, "500.00 taken out of investments isn't counted here.", investedNote(view, -50000, "USD"))
            assertNull(view, investedNote(view, 0, "USD"))
        }
        // The other reports' views count no spending or income to leave it out of.
        (ReportPlaces.flatMap { it.views } - (spending + income).toSet()).forEach { view -> assertNull(view, investedNote(view, 250000, "USD")) }
        assertNull(investedNote("unknown", 250000, "USD"))
    }

    /** A line of the engine's drill-down (`reportDrill`'s items). */
    private fun drillLine(id: String, date: String, account: String, payee: String, amount: Long, category: String = "") = JSONObject().put("transactionId", id)
        .put("date", date).put("accountId", account).put("categoryId", category).put("payee", payee).put("memo", "").put("amount", amount).put("lineKey", "$id:0")

    private fun drillAnswer(total: Long, count: Int, average: Long?, vararg items: JSONObject) = JSONObject().put("items", JSONArray(items.toList()))
        .put("total", total).put("transactionCount", count).put("average", average ?: JSONObject.NULL)

    @Test fun incomeLinesShowTheEnginesFiguresFromTheBudgetSide() {
        val budget = budget(listOf(Triple("c1", "Food", "Everyday")), listOf(account("chk", "Checking", "cash"), account("inv", "Investments", "tracking")), listOf(
            transaction("t1", "2026-10-05", "chk", "Employer", split(500000, unassigned = true)),
            transaction("t2", "2026-10-10", "chk", "Employer", split(100000)),
            transaction("t3", "2026-10-12", "chk", "Employer", split(-2000, "c1")),
            transaction("t4", "2026-11-01", "chk", "Employer", split(1000, unassigned = true)),
            transaction("t5", "2026-10-15", "inv", "Employer", split(3000)),
            transaction("t6", "2026-10-20", "inv", "Employer", split(-7000), transferTo = "chk"),
            transaction("t7", "2026-10-21", "chk", "Employer", split(-400)),
        ))
        val ctx = parseReportBudget(budget, today)
        // The engine's income lines, newest first: money received positive, a transfer in from outside the budget on its budget side.
        val answer = drillAnswer(607000, 3, 202333, drillLine("t6", "2026-10-20", "chk", "Employer", 7000),
            drillLine("t2", "2026-10-10", "chk", "Employer", 100000), drillLine("t1", "2026-10-05", "chk", "Employer", 500000))
        val model = drillFrom(answer, "income", budget, ctx, "2026-10-01", "2026-10-31", emptySet())
        assertEquals(listOf("t6", "t2", "t1"), model.lines.map { it.transactionId })
        assertEquals("Transfer: Investments", model.lines[0].payee)
        assertEquals("70.00", model.lines[0].amount)
        assertEquals("2026-10-20 · Checking · Unassigned", model.lines[0].detail)
        assertEquals("Received", model.figureLabel)
        assertEquals("6,070.00", model.figure)
        assertEquals("3", model.count)
        assertEquals("2,023.33", model.average)
        assertEquals("2026-10-01 – 2026-10-31", model.range)
        val chosen = drillFrom(drillAnswer(0, 0, null), "income", budget, ctx, "2026-10-01", "2026-10-31", setOf("inv"))
        assertTrue(chosen.lines.isEmpty())
        assertEquals("0.00" to "—", chosen.figure to chosen.average)
        assertTrue(chosen.range.endsWith(" · chosen accounts"))

        val details = drillFrom(drillAnswer(2000, 1, 2000, drillLine("t3", "2026-10-12", "chk", "Employer", 2000, "c1")), "category", budget, ctx,
            "2026-10-01", "2026-10-31", emptySet())
        assertEquals("-20.00", details.lines.single().amount)
        assertEquals("2026-10-12 · Checking · Food", details.lines.single().detail)
        assertEquals("Spent", details.figureLabel)
        assertEquals("20.00", details.figure)
        assertEquals("t3", details.records.keys.single())
    }

    @Test fun overviewNeedsOnlyCurrencyAndTheHeadlineForecastFields() {
        val source = object : JSONObject() {
            override fun opt(name: String): Any? {
                check(name == "currency") { "Overview read budget field $name" }
                return super.opt(name)
            }
        }.put("currency", "USD")
        val totals = JSONObject().put("balances", JSONObject().put("checking", 12345))
            .put("opening", 2000).put("lowest", JSONObject().put("date", "2026-10-22").put("balance", -70))
            .put("monthEnds", JSONArray().put(JSONObject().put("date", "2026-10-31").put("balance", 250)))
        val summary = parseForecastSummary(totals)
        // No retained JSON. Later changes to a response cannot change the other months' cards.
        totals.put("events", JSONArray().put(JSONObject().put("date", "2026-10-22").put("payee", "Rent")))
        val full = parseForecast(totals)
        totals.getJSONObject("balances").put("checking", 0)
        totals.getJSONArray("monthEnds").getJSONObject(0).put("balance", 0)
        assertEquals(12345L, summary.balances.getValue("checking"))
        assertEquals(250L, summary.monthEnds.single().balance)
        assertEquals(ForecastPoint("2026-10-22", -70), summary.lowest)
        assertEquals(2000L, summary.opening)
        assertEquals("Rent", full.events.single().payee)
        val money = reportMoney(source)
        val detail = parseReportBudget(budget(), today)
        val report = data(listOf(month("2026-10", income = 2000, spending = 250)))
        assertEquals(overviewModel(report, detail, forecast = full, today = today),
            overviewModel(report, money, forecast = summary, today = today))
        assertNull(forecastCard(parseForecastSummary(JSONObject()), money, today))
    }

    @Test fun theOverviewHasACardForEachReport() {
        val ctx = parseReportBudget(budget(listOf(Triple("c1", "Groceries", "Food")), listOf(account("b1", "Checking", "cash"))), today)
        // Net worth before the range: the engine's balances just before it.
        val report = data(listOf(
            month("2026-09", income = 100, spending = 100, assets = 700, debt = 300),
            month("2026-10", income = 100, spending = 9000, assets = 1000, debt = 500),
        ), opening = mapOf("b1" to 400L), figures = ReportFigures(netIncome = -8900, spendingPerMonth = 4550, openingNetWorth = 400, netWorthChange = 100, incomeLead = "spendingMore"))
        // The engine's forecast six months ahead: its lowest day and the balance at each month's end.
        val ends = listOf("2026-10-31" to 100000L, "2026-11-30" to -50000L, "2026-12-31" to 150000L, "2027-01-31" to 150000L, "2027-02-28" to 150000L,
            "2027-03-31" to 150000L, "2027-04-21" to 150000L).map { (date, balance) -> ForecastPoint(date, balance) }
        val forecast = ForecastData(mapOf("b1" to 100000L), listOf(
            ForecastEvent("2026-11-05", -150000, "Rent", "b1", null, "c1", "s1", spending = 150000), ForecastEvent("2026-12-01", 200000, "Salary", "b1", null, null, "s2")),
            opening = 100000, lowest = ForecastPoint("2026-11-05", -50000), end = 150000, monthEnds = ends)
        val model = overviewModel(report, ctx, forecast = forecast, today = today)!!
        // Five cards without holdings, in the reports' order; each opens its report.
        assertEquals(listOf("spending", "income", "networth", "balance", "forecast"), model.cards.map { it.report })
        assertTrue(model.cards.all { card -> ReportPlaces.any { it.id == card.report } })
        val (spending, income, worth, sheet, ahead) = model.cards
        // Spending: this month's, with the monthly average as its note, over spending by month.
        assertEquals("90.00" to "October 2026 · Monthly Average 45.50", spending.figure to spending.note)
        assertEquals(listOf("1.00", "90.00"), spending.bars!!.texts[0])
        // Income: income less spending over the months, against the two month by month.
        assertEquals(listOf("-89.00", Tone.Negative, "On average, you're spending more than you make."), listOf(income.figure, income.tone, income.note))
        assertEquals(listOf("Income", "Spending"), income.bars!!.series.map { it.label })
        assertEquals(listOf("1.00", "90.00"), income.bars!!.texts[1])
        // Net worth now, with its change over the months as the note.
        assertEquals("5.00" to "+1.00 in this period", worth.figure to worth.note)
        assertEquals("5", worth.bars!!.short[0][1])
        // The Balance sheet: what is owned, with what is owed as the note and beside it in one bar.
        assertEquals("10.00" to "Total Assets · Total Debts 5.00", sheet.figure to sheet.note)
        assertEquals(listOf("Assets" to 1000L, "Debts" to 500L), sheet.split.map { it.label to it.weight })
        assertNull(sheet.bars)
        // The forecast: the lowest the balance gets ahead and when, over the balance at each month's end.
        assertEquals(listOf("-500.00", Tone.Negative, "Lowest Projected Balance · 2026-11-05"), listOf(ahead.figure, ahead.tone, ahead.note))
        assertEquals(listOf("1,000.00", "-500.00", "1,500.00"), ahead.bars!!.texts[0].take(3))
        assertEquals(7, ahead.bars!!.labels.size)
        assertEquals("2026-10-31", ahead.bars!!.titles[0])
        // Today is the lowest point when nothing ahead takes the balance lower; with no forecast read there is no card for it.
        assertEquals("Lowest Projected Balance · today", forecastCard(ForecastData(mapOf("b1" to 100L), emptyList()), ctx, today)!!.note)
        assertEquals(listOf("spending", "income", "networth", "balance"), overviewModel(report, ctx)!!.cards.map { it.report })
        assertNull(overviewModel(data(emptyList()), ctx))
        assertEquals("Nothing earned or spent in these months.", incomeLead("nothing"))
        assertEquals("On average, you're spending about what you make.", incomeLead("about"))
        assertEquals("On average, you're spending less than you make.", incomeLead("spendingLess"))
    }

    @Test fun theReportsHoldTheReportsThereWereAsViews() {
        assertEquals(listOf("spending", "income", "networth", "balance", "investments", "savingsDeposits", "forecast"), ReportPlaces.map { it.id })
        assertEquals(listOf(4, 3, 2, 1, 3, 2, 2), ReportPlaces.map { it.views.size })
        assertEquals(17, ReportPlaces.flatMap { it.views }.toSet().size)
        // A report opens on its first view, and afterwards on the one it was last on.
        assertEquals(listOf("categories", "incomeExpense", "networth", "balance", "performance", "savingsDeposits", "forecast"), ReportPlaces.map { viewToOpen(it.id, "") })
        val saved = rememberView(rememberView(rememberView("", "payees"), "cashflow"), "calendar")
        assertEquals("spending=calendar|income=cashflow", saved)
        assertEquals(listOf("calendar", "cashflow", "networth"), listOf("spending", "income", "networth").map { viewToOpen(it, saved) })
        // A view of another report, or what was remembered by the groups there were, is not taken.
        assertEquals("networth", viewToOpen("networth", "networth=age"))
        assertEquals("categories", viewToOpen("spending", "Spending=payees|Wealth=balances"))
        assertNull(viewToOpen("nothing", saved))
        assertEquals(saved, rememberView(saved, "nothing"))
        // The Categories filter applies where spending splits by category, and a range everywhere but the forecast, liquidity and today's holdings.
        assertEquals(setOf("categories", "payees", "trends", "calendar", "incomeExpense", "cashflow"), ReportPlaces.flatMap { it.views }.filter(::categoriesApply).toSet())
        assertEquals(setOf("forecast", "allocation", "liquidity"), ReportPlaces.flatMap { it.views }.filterNot(::rangeApplies).toSet())
    }

    @Test fun anOldReportsIdOpensItsReportAtThatView() {
        // The fifteen ids a saved place or a link may still name.
        val old = mapOf(
            "categories" to "spending", "payees" to "spending", "trends" to "spending", "calendar" to "spending",
            "incomeExpense" to "income", "income" to "income", "cashflow" to "income",
            "networth" to "networth", "balances" to "networth", "balance" to "balance",
            "performance" to "investments", "allocation" to "investments", "investIncome" to "investments",
            "forecast" to "forecast", "age" to "forecast")
        old.forEach { (id, report) -> assertEquals(id, report to id, reportPlace(id)) }
        // "income" was the income sources, and still opens them; the report's other ids open it at its first view.
        assertEquals("income" to "income", reportPlace("income"))
        assertEquals("spending" to "categories", reportPlace("spending"))
        assertEquals("investments" to "performance", reportPlace("investments"))
        assertNull(reportPlace("wealth"))
        assertEquals("forecast", reportOfView("age")?.id)
    }

    @Test fun theFilterLineSaysWhatIsInForce() {
        assertEquals("Last 12 months · All accounts", filterLine("Last 12 months", "All accounts", null))
        // Categories join it only when they're narrowed.
        assertEquals("Last 12 months · 2 accounts · 3 categories",
            filterLine("Last 12 months", Words.count(R.plurals.filter_accounts, 2), Words.count(R.plurals.filter_categories, 3)))
        // A view with no range leaves it out.
        assertEquals("All budget accounts", filterLine(null, "All budget accounts", null))
        assertEquals("Checking", filterLine(null, "Checking", null))
    }

    @Test fun aLongListFoldsAtSixWhenThatHidesAtLeastThreeRows() {
        assertEquals(6, FOLD_ROWS)
        assertTrue(!folds(6) && !folds(8) && folds(9))
        assertEquals((1..6).toList(), foldRows((1..6).toList(), open = false))
        assertEquals((1..8).toList(), foldRows((1..8).toList(), open = false))
        assertEquals((1..6).toList(), foldRows((1..9).toList(), open = false))
        assertEquals((1..9).toList(), foldRows((1..9).toList(), open = true))
        assertEquals(emptyList<Int>(), foldRows(emptyList<Int>(), open = false))
    }

    @Test fun linesThatEndTogetherShareOneFigure() {
        fun ends(known: List<Double?>) = linesModel("Forecast", listOf("2026-11", "2026-12"),
            listOf(LineSeries("forecast", "Forecast", 0, listOf(100.0, 80.0)), LineSeries("known", "Only what's scheduled", 1, known, dashed = true)),
            format = { it.toInt().toString() }, axis = { it.toString() }, unit = null)
        assertEquals(listOf("80", null), ends(listOf(100.0, 80.0)).endFigures)
        assertEquals(listOf("80", "90"), ends(listOf(100.0, 90.0)).endFigures)
        // The same figure a month apart is written at both ends, and the line left when the other is hidden keeps its own.
        assertEquals(listOf("80", "80"), ends(listOf(80.0, null)).endFigures)
        assertEquals(listOf("80"), ends(listOf(100.0, 80.0)).without(setOf("Forecast")).endFigures)
    }

    @Test fun chartAccountsTakeTheFirstFreeSlot() {
        val ctx = parseReportBudget(budget(accounts = (1..9).map { account("a$it", "A$it", "cash") }), today)
        val balances = (1..9).associate { "a$it" to it * 100L }
        // A closed account that held nothing all through the range is idle: it isn't offered.
        val ranges = balances.map { (id, n) -> AccountRange(id, 0, n, n, n, n) } + AccountRange("gone", 0, 0, 0, 0, 0, idle = true)
        val report = data(listOf(month("2026-10", accounts = balances)), figures = ReportFigures(accountsRange = ranges, biggestMover = "a9"))
        val eligible = balanceAccounts(report, ctx)
        assertEquals(9, eligible.size)
        val chosen = defaultChartAccounts(report, eligible)
        assertEquals(mapOf("a5" to 0, "a6" to 1, "a7" to 2, "a8" to 3, "a9" to 4), chosen)
        val fewer = toggleChartAccount(chosen, eligible, "a6")
        assertEquals(mapOf("a5" to 0, "a7" to 2, "a8" to 3, "a9" to 4, "a1" to 1), toggleChartAccount(fewer, eligible, "a1"))
        val full = (1..8).associate { "a$it" to it - 1 }
        assertEquals(full, toggleChartAccount(full, eligible, "a9"))
        val view = balancesView(report, ctx, null)
        assertEquals("5 of 9", view.tiles[0].value)
        assertEquals(5, view.chart?.series?.size)
        assertEquals("A9" to "+9.00 since October 2026 began", view.tiles[2].let { it.value to it.note })
        assertEquals("Start 0.00 · Change 9.00 · Lowest 9.00 · Highest 9.00", view.rows.last().subtitle)
    }

    /** The shared A4 receipt: what `reportDetails` and `subcategoryBreakdown` give for Food (the Rust tests check them against the expected file). */
    @Test fun a4FoodsLinesShowTheirPathsAndARowNarrowsThem() {
        val fixture = JSONObject(javaClass.classLoader!!.getResourceAsStream("subcategories.json")!!.bufferedReader().use { it.readText() })
        val budget = JSONObject(fixture.getJSONObject("budget").toString()).put("transactions", fixture.getJSONObject("cases").getJSONObject("A4").getJSONArray("transactions"))
        val ctx = parseReportBudget(budget, today)
        fun line(id: String, at: Int, account: String, payee: String, amount: Long, child: String?) = JSONObject().put("transactionId", id).put("date", "2026-10-0${at + 1}")
            .put("accountId", account).put("categoryId", "food").put("payee", payee).put("memo", "").put("amount", amount).put("lineKey", "$id:$at")
            .apply { child?.let { put("subcategoryId", it) } }
        val items = listOf(line("a4-receipt", 0, "card", "Market", 4500, "sc-groceries"), line("a4-receipt", 1, "card", "Market", 500, "sc-coffee"),
            line("a4-cash", 0, "cash", "Kiosk", 1000, null), line("a4-refund", 0, "card", "Market", -500, "sc-groceries"))
        val all = drillFrom(drillAnswer(5500, 3, 1833, *items.toTypedArray()), "category", budget, ctx, "2026-10-01", "2026-10-31", emptySet())
        assertEquals("55.00", all.figure)
        assertEquals("3" to "18.33", all.count to all.average)
        assertTrue(all.lines.any { it.detail.endsWith(subcategoryPath("Food & Drinks", "Coffee")) })
        assertTrue(all.lines.any { it.detail.endsWith("Food & Drinks") })
        // A row narrows the lines in the engine (`reportDrill` with the choice's selector); they show as it sends them.
        val coffee = drillFrom(drillAnswer(500, 1, 500, items[1]), "category", budget, ctx, "2026-10-01", "2026-10-31", emptySet())
        assertEquals(listOf("5.00", "a4-receipt"), listOf(coffee.figure, coffee.lines.single().transactionId))
        assertEquals("-5.00", coffee.lines.single().amount)
        // The rows as the engine answers them: plain last, archived marked, a shared name numbered.
        val answer = JSONObject("""{"rows":[{"subcategoryId":"sc-groceries","name":"Groceries","amount":4000,"transactionCount":2,"lineCount":2},
            {"subcategoryId":"sc-old","name":"Old label","archived":true,"amount":0,"transactionCount":1,"lineCount":2},
            {"subcategoryId":"sc-coffee","name":"Coffee","ordinal":2,"amount":-500,"transactionCount":1,"lineCount":1},
            {"subcategoryId":null,"amount":1000,"transactionCount":1,"lineCount":1}]}""")
        val breakdown = categoryBreakdown(answer.put("total", 4500), ctx)
        val rows = breakdown.rows
        assertEquals("45.00", breakdown.total)
        assertEquals(listOf("sc-groceries", "sc-old", "sc-coffee", null), rows.map { it.id })
        assertEquals(listOf("Groceries", "Old label", "Coffee (2)", "No subcategory"), rows.map { it.name })
        assertEquals(listOf(false, true, false, false), rows.map { it.archived })
        assertEquals(listOf("40.00", "0.00", "-5.00", "10.00"), rows.map { it.amount })
        // The request is the report's own scope; a choice adds its selector.
        val request = subcategoryRequest("2026-10", "2026-10", listOf("card"), emptyList(), "food", "sc-coffee")
        assertEquals(listOf("2026-10", "2026-10", "[\"card\"]", "[]", "food", "id", "sc-coffee"), listOf(request.getString("from"), request.getString("to"),
            request.getJSONArray("accountIds").toString(), request.getJSONArray("categoryIds").toString(), request.getString("parentCategoryId"),
            request.getJSONObject("subcategory").getString("mode"), request.getJSONObject("subcategory").getString("id")))
        assertEquals(setOf("from", "to", "accountIds", "categoryIds", "parentCategoryId", "subcategory"), request.keys().asSequence().toSet())
        assertEquals("""{"mode":"none"}""", subcategoryRequest("2026-10", "2026-10", emptyList(), emptyList(), "food", SubcategoryChoice.PLAIN).getJSONObject("subcategory").toString())
        assertTrue(!subcategoryRequest("2026-10", "2026-10", emptyList(), emptyList(), "food").has("subcategory"))
        // A child gone or another category's falls back to the whole category; Dining's own child is Dining's.
        assertEquals("sc-coffee", SubcategoryChoice.current(budget, "food", "sc-coffee"))
        assertEquals(SubcategoryChoice.ALL, SubcategoryChoice.current(budget, "food", "sc-lunch"))
        assertEquals(SubcategoryChoice.ALL, SubcategoryChoice.current(budget, "food", "sc-gone"))
        assertEquals(SubcategoryChoice.PLAIN, SubcategoryChoice.current(budget, "food", SubcategoryChoice.PLAIN))
        assertTrue(SubcategoryChoice.has(budget, "food"))
        assertTrue(!SubcategoryChoice.has(budget, "card-payment"))
    }
}
