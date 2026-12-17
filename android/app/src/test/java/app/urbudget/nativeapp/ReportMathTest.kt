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

    private fun month(m: String, income: Long = 0, spending: Long = 0, categories: Map<String, Long> = emptyMap(), accounts: Map<String, Long> = emptyMap(),
                      assets: Long = 0, debt: Long = 0, sources: Map<String, Long> = emptyMap()) =
        ReportMonth(m, income, spending, income - spending, assets, debt, assets - debt, 0, 0, categories, sources, accounts)

    private fun data(months: List<ReportMonth>, opening: Map<String, Long>? = null, days: Map<String, Long> = emptyMap(), age: Long? = null) = ReportData(
        months, months.flatMap { it.categories.entries }.groupBy({ it.key }, { it.value }).mapValues { it.value.sum() },
        months.flatMap { it.incomeSources.entries }.groupBy({ it.key }, { it.value }).mapValues { it.value.sum() }, emptyList(), days,
        months.sumOf { it.income }, months.sumOf { it.spending }, null, age, opening, months.associate { it.month to null })

    @Test fun presetsCoverTheDesktopsMonths() {
        val now = YearMonth.of(2026, 10)
        assertEquals(MonthRange(RangePreset.ThisMonth, "2026-10", "2026-10"), rangeFor(RangePreset.ThisMonth, now, ""))
        assertEquals(MonthRange(RangePreset.LastMonth, "2026-09", "2026-09"), rangeFor(RangePreset.LastMonth, now, ""))
        assertEquals(MonthRange(RangePreset.Last3, "2026-08", "2026-10"), rangeFor(RangePreset.Last3, now, ""))
        assertEquals(MonthRange(RangePreset.Last6, "2026-05", "2026-10"), rangeFor(RangePreset.Last6, now, ""))
        assertEquals(MonthRange(RangePreset.Last12, "2025-11", "2026-10"), rangeFor(RangePreset.Last12, now, ""))
        assertEquals(MonthRange(RangePreset.Ytd, "2026-01", "2026-10"), rangeFor(RangePreset.Ytd, now, ""))
        assertEquals(MonthRange(RangePreset.LastYear, "2025-01", "2025-12"), rangeFor(RangePreset.LastYear, now, ""))
        assertEquals(MonthRange(RangePreset.All, "2024-03", "2026-10"), rangeFor(RangePreset.All, now, "2024-03-15"))
        assertEquals(MonthRange(RangePreset.Custom, "2026-01", "2026-09"), customRange("2026-09", "2026-01"))
        assertEquals(rangeFor(RangePreset.Last12, now, ""), defaultRange("2026-10", now))
        assertEquals(MonthRange(RangePreset.Custom, "2025-04", "2026-03"), defaultRange("2026-03", now))
        assertEquals("Last 6 months", describeRange(rangeFor(RangePreset.Last6, now, "")))
        assertEquals("Apr 2025 – Mar 2026", describeRange(customRange("2025-04", "2026-03")))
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
        assertEquals(PeriodKind.Year, periodKind(rangeFor(RangePreset.Ytd, YearMonth.of(2026, 11), "")))

        // All dates has no before or after; nothing steps back past the first month with anything in it.
        val all = rangeFor(RangePreset.All, YearMonth.of(2026, 11), "2024-03-15")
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
        // A month is averaged over its days; this month over the days so far.
        assertEquals(30, daysSoFar("2026-09", LocalDate.of(2026, 11, 30)))
        assertEquals(29, daysSoFar("2028-02", LocalDate.of(2026, 11, 30)))
        assertEquals(7, daysSoFar("2026-11", LocalDate.of(2026, 11, 7)))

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
        val grouped = listOf(month("2026-10", spending = 1_500, categories = mapOf("c1" to 400L, "c2" to 1_100L)), month("2026-11", spending = 700, categories = mapOf("c1" to 700L)))
        val inFood = stripModel(grouped, food, now, now, now, group = "Food")
        assertEquals(listOf(400L, 700L), inFood.values)
        assertEquals("3.00 more than October 2026 so far", inFood.note)
        assertEquals(listOf(1_100L, 0L), stripModel(grouped, food, now, now, now, group = "Bills").values)
        // Long month names are written under every second column, the last among them.
        val wide = october.copy(labelStep = 2)
        assertEquals(listOf(1, 3), wide.months.indices.filter(wide::labelled))
    }

    /** Every category on one ring: the ring keeps each group's categories together, in tints of the group's colour; the list ranks them all, each with its group. */
    @Test fun categoriesShareOneRingInTheirGroupsColours() {
        val ctx = parseReportBudget(budget(listOf(Triple("c1", "Groceries", "Food"), Triple("c2", "Takeaway", "Food"), Triple("c3", "Rent", "Bills"), Triple("c4", "Power", "Bills")),
            groupOrder = listOf("Bills", "Food")), today)
        val report = data(listOf(
            month("2026-09", spending = 1450, categories = mapOf("c1" to 400L, "c2" to 50L, "c3" to 900L, "c4" to 100L)),
            month("2026-10", spending = 1250, categories = mapOf("c1" to 300L, "c2" to 200L, "c3" to 900L, "c4" to -150L)),
        ))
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
        assertEquals(listOf("Spending", "Monthly average", "Biggest category", "Categories with spending"), view.tiles.map { it.label })
        assertEquals("Rent", view.tiles[2].value)
        assertEquals("3", view.tiles[3].value)
        // The month against the average is by category too.
        assertEquals(listOf("Power", "Takeaway", "Groceries"), changesView(report, ctx, null, "2026-11", flat = true).rows.map { it.label })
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

    @Test fun trendComparesTheLaterHalfWithTheEarlier() {
        val up = trendTile(listOf(100, 100, 200, 200))
        assertEquals("+100%", up.value)
        assertEquals(Tone.Negative, up.tone)
        assertEquals("last 2 months against the 2 before", up.note)
        val down = trendTile(listOf(300, 100))
        assertEquals("-67%", down.value)
        assertEquals(Tone.Positive, down.tone)
        assertEquals("+100%", trendTile(listOf(100, 999, 200)).value)
        val single = trendTile(listOf(500))
        assertEquals("—", single.value)
        assertEquals("needs two months or more", single.note)
        assertEquals("—", trendTile(listOf(0, 0, 50, 50)).value)
    }

    @Test fun changesSetTheLastFullMonthAgainstTheAverageBefore() {
        val ctx = parseReportBudget(budget(listOf(Triple("c1", "Groceries", "Food"), Triple("c2", "Takeaway", "Food"), Triple("c3", "Rent", "Bills")),
            groupOrder = listOf("Bills", "Food")), today)
        assertEquals(listOf("Bills", "Food", NEEDS_CATEGORY), ctx.spendingGroups)
        val report = data(listOf(
            month("2026-07", categories = mapOf("c1" to 100L, "c3" to 300L)),
            month("2026-08", categories = mapOf("c1" to 200L, "c3" to 300L)),
            month("2026-09", categories = mapOf("c1" to 600L, "c2" to 50L, "c3" to 300L)),
            month("2026-10", categories = mapOf("c1" to 10L)),
        ))
        val groups = changesView(report, ctx, null, "2026-10")
        assertEquals("September 2026 against your average", groups.title)
        assertEquals("the 2-month average before it", groups.aside)
        assertEquals(listOf("Food"), groups.rows.map { it.label })
        assertEquals("+5.00", groups.rows[0].valueText)
        assertEquals("avg 1.50", groups.rows[0].detail)
        assertEquals(ReportColors.DIVERGING_NEGATIVE, groups.rows[0].color)
        val food = changesView(report, ctx, "Food", "2026-10")
        assertEquals(listOf("Groceries" to "+4.50", "Takeaway" to "+0.50"), food.rows.map { it.label to it.valueText })
        val partial = changesView(data(listOf(month("2026-09", categories = mapOf("c1" to 100L)), month("2026-10", categories = mapOf("c1" to 40L)))), ctx, null, "2026-10")
        assertEquals("October 2026 so far against your average", partial.title)
        assertEquals("-0.60", partial.rows.single().valueText)
        assertEquals(ReportColors.DIVERGING_POSITIVE, partial.rows.single().color)
    }

    @Test fun groupsPastTheSeventhShareTheOtherColour() {
        val categories = (1..8).map { Triple("c$it", "Cat $it", "G$it") }
        val ctx = parseReportBudget(budget(categories), today)
        assertEquals(6, ctx.colorOf("G7"))
        assertEquals(ReportColors.OTHER, ctx.colorOf("G8"))
        val view = categoryView(data(listOf(month("2026-09", spending = 1500, categories = mapOf("c8" to 1000L, "c1" to 500L)))), ctx, null, today)
        assertEquals(listOf("G8", "G1"), view.rows.map { it.label })
        assertEquals(listOf("G1", "Other"), view.slices.map { it.label })
        assertEquals("G8", view.tiles[2].value)
        assertEquals("10.00 · 66.7%", view.tiles[2].note)
        // One month's average is a day's: September's 15.00 over its 30 days. Its total says nothing of how many months.
        assertNull(view.tiles[0].note)
        assertEquals("Average a day" to "0.50", view.tiles[1].label to view.tiles[1].value)
        val trends = overTimeView(data(listOf(month("2026-09", spending = 1500, categories = mapOf("c8" to 1000L, "c1" to 500L)))), ctx, byGroup = true)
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

    @Test fun lowestMonthIsAFinishedOne() {
        // The month in progress and one still to come have spent little or nothing yet: neither is the lowest.
        val ctx = parseReportBudget(budget(), today)
        val months = listOf(month("2026-09", spending = 900), month("2026-10", spending = 400), month("2026-11"), month("2026-12"))
        val trends = overTimeView(data(months), ctx, byGroup = false, today = LocalDate.of(2026, 11, 2))
        assertEquals("4.00" to reportMonthName("2026-10"), trends.tiles[2].value to trends.tiles[2].note)
        // With no finished month, the only one there is still says what it has.
        val alone = overTimeView(data(listOf(month("2026-11", spending = 250))), ctx, byGroup = false, today = LocalDate.of(2026, 11, 2))
        assertEquals("2.50", alone.tiles[2].value)
    }

    @Test fun calendarCountsDaysUpToTodayAndAveragesWeekdays() {
        val days = calendarDays("2026-10", "2026-10", LocalDate.of(2026, 10, 5))
        assertEquals(listOf("2026-10-01", "2026-10-02", "2026-10-03", "2026-10-04", "2026-10-05"), days)
        val values = mapOf("2026-10-01" to 1000L, "2026-10-03" to 500L, "2026-10-05" to 301L)
        assertEquals(listOf(301L, 0, 0, 1000, 0, 500, 0), weekdayAverages(days, values, 1))
        assertEquals(listOf(0L, 301, 0, 0, 1000, 0, 500), weekdayAverages(days, values, 0))
        val ctx = parseReportBudget(budget(), today)
        val view = calendarView(data(listOf(month("2026-10")), days = values), ctx, ReportScope("2026-10", "2026-10", emptySet(), false, LocalDate.of(2026, 10, 5), 1))
        assertEquals(listOf("3.60", "2", "10.00", "Thursday"), view.tiles.map { it.value })
        assertEquals("of 5 days · 40.0%", view.tiles[1].note)
        assertEquals("2026-10-01", view.tiles[2].note)
        assertEquals("10.00 on average", view.tiles[3].note)
        val heat = view.heat!!
        assertEquals(3, heat.lead)
        assertEquals(2, heat.weeks)
        assertEquals(listOf(4, 0, 2, 0, 1), heat.levels)
        assertEquals(listOf("Tue", "Thu", "Sat"), heat.weekdayLabels)
        assertEquals(listOf("2026-10-01", "2026-10-03", "2026-10-05"), view.biggest.map { it.key })
        assertEquals(DrillTarget("Thursday 2026-10-01", "day", "2026-10-01", "2026-10-01", "2026-10-01"), view.biggest[0].drill)
    }

    @Test fun balanceSheetSidesFollowTheBalance() {
        val ctx = parseReportBudget(budget(accounts = listOf(
            account("a1", "Checking", "cash", "checking"), account("a2", "Savings", "cash", "savings"), account("a3", "Visa", "credit"),
            account("a4", "Amex", "credit"), account("a5", "Invest", "tracking", "investment", netWorth = false),
            account("a6", "Old", "tracking", archived = true), account("a7", "Spare", "tracking"),
        )), today)
        val last = mapOf("a1" to 5000L, "a2" to -200L, "a3" to -1500L, "a4" to 300L, "a5" to 10000L, "a6" to 0L, "a7" to 0L)
        val opening = mapOf("a1" to 4000L, "a2" to 100L, "a3" to -1000L, "a4" to 0L, "a5" to 9000L, "a6" to 0L, "a7" to 0L)
        val report = data(listOf(month("2026-10", spending = 2000, accounts = last)), opening = opening)
        val lines = balanceSheetLines(report, ctx, emptySet())
        assertEquals(listOf("a1" to "Cash and bank", "a2" to "Overdrawn accounts", "a3" to "Credit cards", "a4" to "Accounts in credit",
            "a5" to "Other investments", "a7" to "Other assets"), lines.map { it.account.id to it.section })
        assertEquals(SheetLine(lines[1].account, "Overdrawn accounts", true, -100, 200), lines[1])
        val view = balanceSheetView(report, ctx, emptySet())
        // Net worth leads, its change its note; what's owed says its share of what's owned.
        assertEquals(listOf("Net worth", "Total assets", "Total liabilities"), view.tiles.map { it.label })
        assertEquals(listOf("36.00", "53.00", "17.00"), view.tiles.map { it.value })
        assertEquals(listOf("+5.00 in this period", null, "32.1% of assets"), view.tiles.map { it.note })
        // The cash, part by part: nothing at a broker without investments, and no other cash where there's none.
        assertEquals(SheetCash("50.00", listOf(FigureRow("cash:budget", "Budget cash", "50.00")), "Budget cash covers 2.5 months of budget spending."), view.cash)
        assertEquals(listOf("Cash and bank", "Accounts in credit"), view.own.map { it.label })
        assertEquals(listOf("94.3%", "5.7%"), view.own.map { it.detail })
        assertEquals(listOf("Credit cards", "Overdrawn accounts"), view.owe.map { it.label })
        assertTrue(view.statement.any { it.title == "Invest · other investments" })
        assertTrue(view.help.endsWith("whatever their type."))
    }

    @Test fun cashCoverageSaysTenthsUnderTenMonthsWholeMonthsToTenYearsAndNoMore() {
        assertEquals("Budget cash covers 2.5 months of budget spending.", cashCoverage(2.46))
        assertEquals("Budget cash covers 1 month of budget spending.", cashCoverage(.96))
        assertEquals("Budget cash covers 0.4 months of budget spending.", cashCoverage(.4))
        assertEquals("Budget cash covers 10 months of budget spending.", cashCoverage(9.97))
        assertEquals("Budget cash covers 37 months of budget spending.", cashCoverage(36.6))
        assertEquals("Budget cash covers 120 months of budget spending.", cashCoverage(120.0))
        assertEquals("Budget cash covers more than 10 years of budget spending.", cashCoverage(1676.0))
        assertNull(cashCoverage(0.02))
        assertNull(cashCoverage(0.0))
        assertNull(cashCoverage(Double.NaN))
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
        val ctx = parseReportBudget(budget(accounts = listOf(
            account("a1", "Checking", "cash", "checking"), account("a2", "Savings", "cash", "savings"), account("a4", "Amex", "credit"), account("a7", "Spare", "tracking"),
        )), today)
        val last = mapOf("a1" to 5000L, "a2" to -200L, "a4" to 300L, "a7" to 0L)
        val view = balanceSheetView(data(listOf(month("2026-10", accounts = last)), opening = last), ctx, emptySet())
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
              "change":[0,398800,397600,376400,375200]}}"""))
        assertEquals(listOf(false, true), data.events.map { it.invested })
        assertEquals(22, data.ahead.payday)
        val plan = forecastPlan(data, emptySet(), today, LocalDate.parse("2026-10-25"))
        // Known and planned in date order, money in first on a day.
        assertEquals(listOf(400000L, -3000L, -20000L, -60000L), plan.items.map { it.amount })
        assertEquals(listOf(500000L, 497000L, 477000L, 417000L), plan.balances)
        assertEquals(listOf(100000L, 97000L, 97000L, 97000L, 37000L), plan.knownLine)
        assertEquals(listOf(100000L, 495800L, 494600L, 473400L, 412200L), forecastLine(plan))
        // Typed, the difference shows at once: 365.00 more a month is 12.00 a day.
        assertEquals(listOf(100000L, 494600L, 492200L, 469800L, 407400L), forecastLine(plan, 73000))
        val view = forecastView(data, parseReportBudget(budget(listOf(Triple("c1", "Rent", "Bills"))), today), emptySet(), 3, today)
        assertEquals(listOf("Income · expected", "Gym", "Rent · target", "Broker"), view.rows.take(4).map { it.title })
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

    @Test fun scheduledSpendingWithNoCategoryNeedsOneAndMoneyInAndOutOfUnassignedIsItsOwn() {
        // The gym has no category: it needs one. The salary and a payment taken from Unassigned are Unassigned's.
        val data = parseForecast(JSONObject("""{"balances":{"b1":100000},"recentSpending":30000,"events":[
            {"date":"2026-10-22","amount":-6000,"payee":"Gym","accountId":"b1","scheduleId":"s1","spending":6000,"needsCategory":true},
            {"date":"2026-10-23","amount":90000,"payee":"Employer","accountId":"b1","scheduleId":"s2","spending":0},
            {"date":"2026-10-24","amount":-2000,"payee":"Fix","accountId":"b1","scheduleId":"s3","spending":0}]}"""))
        val rows = forecastView(data, parseReportBudget(budget(), today), emptySet(), 3, today).rows
        assertEquals(listOf(true, false, false), rows.map { it.detail.endsWith(Words[R.string.category_needed]) })
        assertEquals(listOf(false, true, true), rows.map { it.detail.endsWith(Words[R.string.category_unassigned]) })
    }

    /** Review 6 (A6-F51): a scheduled transfer with no payee is named as the register names it, in Coming up and Due now alike. */
    @Test fun aScheduledTransferIsNamedAsTheRegisterNamesIt() {
        val accounts = listOf(JSONObject().put("id", "b1").put("name", "Checking").put("kind", "cash"),
            JSONObject().put("id", "loan").put("name", "Auto Loan").put("kind", "tracking").put("onBudget", false))
        val b = budget(listOf(Triple("c1", "Car Payment", "Bills")), accounts).put("schedules", JSONArray().put(JSONObject().put("id", "s1")
            .put("transaction", JSONObject().put("accountId", "b1").put("transferAccountId", "loan").put("payee", ""))))
        val data = ForecastData(mapOf("b1" to 100000L), listOf(ForecastEvent("2026-10-22", -32000, "", "b1", null, "c1", "s1")), 0,
            dueNow = listOf(ForecastDue("schedule", "s1", null, "", "b1", "c1", -32000, "2026-10-05", "2026-10-05", 1, null)))
        val view = forecastView(data, parseReportBudget(b, today), emptySet(), 3, today)
        assertEquals("Transfer: Auto Loan", view.rows.first().title)
        assertEquals("Transfer: Auto Loan", view.dueNow.single().title)
    }

    @Test fun forecastDropsTransfersInsideTheChosenAccounts() {
        val data = ForecastData(mapOf("b1" to 100000L, "b2" to 50000L, "b3" to 20000L), listOf(
            ForecastEvent("2026-10-22", -3000, "Rent", "b1", null, "c1", "s1", spending = 3000),
            ForecastEvent("2026-10-23", -1000, "Shop", "b3", null, "c2", null, spending = 1000),
            ForecastEvent("2026-10-25", -5000, "Move", "b1", "b2", null, "s2"),
            ForecastEvent("2026-10-25", 5000, "Move", "b2", "b1", null, "s2"),
            ForecastEvent("2026-11-01", 200000, "Salary", "b1", null, null, "s3"),
        ), 30000, ForecastAhead(everyday = 29000, suggested = 29000, everydaySource = "history", historyMonths = 3))
        val plan = forecastPlan(data, setOf("b1", "b2"), today, today.plusMonths(3))
        assertEquals(listOf("Rent", "Salary"), plan.events.map { it.payee })
        assertEquals(150000L, plan.opening)
        assertEquals(93, plan.days.size)
        assertEquals(listOf(150000L, 147000L), plan.knownLine.take(2))
        assertEquals(347000L, plan.knownLine.last())
        assertEquals(listOf(147000L, 347000L), plan.balances)
        // With nothing else assumed, everyday spending is taken off evenly: 365.00 a month is 12.00 a day.
        val line = forecastLine(plan.copy(ahead = ForecastAhead()), 36500)
        assertEquals(listOf(150000L, 145800L), line.take(2))
        assertEquals(236600L, line.last())
        val all = forecastPlan(data, emptySet(), today, today.plusMonths(3))
        assertEquals(listOf("Rent", "Shop", "Salary"), all.events.map { it.payee })
        val view = forecastView(data, parseReportBudget(budget(), today), setOf("b1", "b2"), 3, today)
        assertEquals("1,500.00", view.tiles[0].value)
        assertEquals("in 2 budget accounts", view.tiles[0].note)
        assertEquals("290.00", view.everydayText)
        assertNull(view.suggestion)
        assertEquals("Balances here count known transactions only.", view.footnote)
        assertNull("it goes by what came in: nothing typed to change", view.expected)
        val typed = data.copy(ahead = data.ahead.copy(everyday = 100, everydayTyped = true))
        val edited = forecastView(typed, parseReportBudget(budget(), today), setOf("b1", "b2"), 3, today)
        assertEquals("Use the suggested 290.00" to "Typed by you, and kept with the budget.", edited.suggestion to edited.help)
    }

    @Test fun incomeAgainstExpenseMatchesTheDesktopTiles() {
        val ctx = parseReportBudget(budget(listOf(Triple("c1", "Groceries", "Food"))), today)
        val view = incomeExpenseView(data(listOf(
            month("2026-09", income = 100000, spending = 80000, categories = mapOf("c1" to 80000L), sources = mapOf("Employer" to 100000L)),
            month("2026-10", spending = 30000, categories = mapOf("c1" to 30000L)),
        )), ctx, someCategories = false)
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
        assertEquals(listOf("Income", "Employer", "Total income", "Spending", "Food", "Total spending", "Budget surplus", "Budget surplus rate"), view.table.map { it.title })
        assertEquals(listOf("Groceries"), view.children["Food"]?.map { it.title })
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
        val view = payeeView(data(listOf(month("2026-10", spending = 16_000))).copy(payees = payees), ctx)
        val colors = view.map.associate { it.key to it.color }
        assertEquals(ctx.colorOf("Bills"), colors["Landlord"])
        assertEquals(ctx.colorOf("Food"), colors["Market"])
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

    @Test fun accountTypesFallBackLikeTheDesktop() {
        assertEquals("checking", accountType("", "", "cash", 0))
        assertEquals("creditCard", accountType("", "", "credit", 0))
        assertEquals("otherDebt", accountType("", "otherLiability", "tracking", 5))
        assertEquals("otherDebt", accountType("", "", "tracking", -5))
        assertEquals("otherAsset", accountType("", "", "tracking", 5))
        assertEquals("mortgage", accountType("mortgage", "investment", "tracking", 5))
        assertEquals("Loans", sectionOf("autoLoan"))
        assertEquals("Other assets", sectionOf("somethingElse"))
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
        assertNull(report.openingAccounts)
        // An engine from before money moved into investments was left out says nothing of it: none.
        assertEquals(0L, report.invested)
        assertEquals(0L, report.months.single().invested)
        val invested = parseReport(json.put("invested", 250000).put("months", JSONArray()
            .put(JSONObject().put("month", "2026-09").put("invested", 300000)).put(JSONObject().put("month", "2026-10").put("invested", -50000))))
        assertEquals(250000L, invested.invested)
        assertEquals(listOf(300000L, -50000L), invested.months.map { it.invested })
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

    /** The store writes `unassigned` from `source` on every read, so a copy without `source` answers the same. */
    @Test fun incomeLinesOfALightCopyAreThoseOfTheWholeOne() {
        val accounts = listOf(account("chk", "Checking", "cash"))
        val categories = listOf(Triple("c1", "Food", "Everyday"))
        val whole = budget(categories, accounts, listOf(
            transaction("t1", "2026-10-05", "chk", "Employer", split(500000)).put("source", JSONObject().put("category_name", "Inflow: Ready to Assign")),
            transaction("t2", "2026-10-06", "chk", "Employer", split(-400)).put("source", JSONObject().put("category_name", "Inflow: To be Budgeted")),
        ))
        val light = budget(categories, accounts, listOf(
            transaction("t1", "2026-10-05", "chk", "Employer", split(500000, unassigned = true)).put("hasImportSource", true),
            transaction("t2", "2026-10-06", "chk", "Employer", split(-400, unassigned = true)).put("hasImportSource", true),
        ))
        val a = incomeDrill(whole, parseReportBudget(whole, today), "Employer", "2026-10", "2026-10", emptySet())
        val b = incomeDrill(light, parseReportBudget(light, today), "Employer", "2026-10", "2026-10", emptySet())
        assertEquals(setOf("t1", "t2"), a.lines.map { it.transactionId }.toSet())
        assertEquals(a.lines, b.lines)
        assertEquals(a.figure, b.figure)
    }

    @Test fun incomeLinesFollowTheBudgetSideOfTransfers() {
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
        val model = incomeDrill(budget, ctx, "Employer", "2026-10", "2026-10", emptySet())
        assertEquals(listOf("t6", "t2", "t1"), model.lines.map { it.transactionId })
        assertEquals("Transfer: Investments", model.lines[0].payee)
        assertEquals("70.00", model.lines[0].amount)
        assertEquals("Received", model.figureLabel)
        assertEquals("6,070.00", model.figure)
        assertEquals("3", model.count)
        assertEquals("2,023.33", model.average)
        assertEquals("2026-10-01 – 2026-10-31", model.range)
        val chosen = incomeDrill(budget, ctx, "Employer", "2026-10", "2026-10", setOf("inv"))
        assertTrue(chosen.lines.isEmpty())
        assertEquals("—", chosen.average)
        assertTrue(chosen.range.endsWith(" · chosen accounts"))
        // Typed an investment account, what's taken out of it is invested, not income, as in the figure.
        budget.getJSONArray("accounts").getJSONObject(1).put("accountType", "investment")
        val invested = incomeDrill(budget, parseReportBudget(budget, today), "Employer", "2026-10", "2026-10", emptySet())
        assertEquals(listOf("t2", "t1"), invested.lines.map { it.transactionId })

        val details = drillFromDetails(listOf(JSONObject().put("transactionId", "t3").put("date", "2026-10-12").put("accountId", "chk")
            .put("categoryId", "c1").put("payee", "Employer").put("memo", "").put("amount", 2000)), budget, ctx, "2026-10-01", "2026-10-31", emptySet())
        assertEquals("-20.00", details.lines.single().amount)
        assertEquals("2026-10-12 · Checking · Food", details.lines.single().detail)
        assertEquals("Spent", details.figureLabel)
        assertEquals("20.00", details.figure)
        assertEquals("t3", details.records.keys.single())
    }

    @Test fun theOverviewHasACardForEachReport() {
        val ctx = parseReportBudget(budget(listOf(Triple("c1", "Groceries", "Food"))), today)
        val report = data(listOf(
            month("2026-09", income = 100, spending = 100, assets = 700, debt = 300),
            month("2026-10", income = 100, spending = 9000, assets = 1000, debt = 500),
        ))
        val forecast = ForecastData(mapOf("b1" to 100000L), listOf(
            ForecastEvent("2026-11-05", -150000, "Rent", "b1", null, "c1", "s1", spending = 150000), ForecastEvent("2026-12-01", 200000, "Salary", "b1", null, null, "s2")), 0)
        val model = overviewModel(report, ctx, forecast = forecast, today = today)!!
        // Five cards without holdings, in the reports' order; each opens its report.
        assertEquals(listOf("spending", "income", "networth", "balance", "forecast"), model.cards.map { it.report })
        assertTrue(model.cards.all { card -> ReportPlaces.any { it.id == card.report } })
        val (spending, income, worth, sheet, ahead) = model.cards
        // Spending: this month's, with the monthly average as its note, over spending by month.
        assertEquals("90.00" to "October 2026 · Monthly average 45.50", spending.figure to spending.note)
        assertEquals(listOf("1.00", "90.00"), spending.bars!!.texts[0])
        // Income: income less spending over the months, against the two month by month.
        assertEquals(listOf("-89.00", Tone.Negative, "On average, you're spending more than you make."), listOf(income.figure, income.tone, income.note))
        assertEquals(listOf("Income", "Spending"), income.bars!!.series.map { it.label })
        assertEquals(listOf("1.00", "90.00"), income.bars!!.texts[1])
        // Net worth now, with its change over the months as the note.
        assertEquals("5.00" to "+1.00 in this period", worth.figure to worth.note)
        assertEquals("5", worth.bars!!.short[0][1])
        // The Balance sheet: what is owned, with what is owed as the note and beside it in one bar.
        assertEquals("10.00" to "Total assets · Total liabilities 5.00", sheet.figure to sheet.note)
        assertEquals(listOf("Assets" to 1000L, "Debts" to 500L), sheet.split.map { it.label to it.weight })
        assertNull(sheet.bars)
        // The forecast: the lowest the balance gets ahead and when, over the balance at each month's end.
        assertEquals(listOf("-500.00", Tone.Negative, "Lowest balance ahead · 2026-11-05"), listOf(ahead.figure, ahead.tone, ahead.note))
        assertEquals(listOf("1,000.00", "-500.00", "1,500.00"), ahead.bars!!.texts[0].take(3))
        assertEquals(7, ahead.bars!!.labels.size)
        assertEquals("2026-10-31", ahead.bars!!.titles[0])
        // Today is the lowest point when nothing ahead takes the balance lower; with no forecast read there is no card for it.
        assertEquals("Lowest balance ahead · today", forecastCard(ForecastData(mapOf("b1" to 100L), emptyList(), 0), ctx, today)!!.note)
        assertEquals(listOf("spending", "income", "networth", "balance"), overviewModel(report, ctx)!!.cards.map { it.report })
        assertNull(overviewModel(data(emptyList()), ctx))
        assertEquals("Nothing earned or spent in these months.", incomeLead(listOf(month("2026-10"))))
        assertEquals("On average, you're spending about what you make.", incomeLead(listOf(month("2026-10", income = 1000, spending = 990))))
        assertEquals("On average, you're spending less than you make.", incomeLead(listOf(month("2026-10", income = 1000, spending = 500))))
    }

    @Test fun sixReportsHoldTheReportsThereWereAsViews() {
        assertEquals(listOf("spending", "income", "networth", "balance", "investments", "forecast"), ReportPlaces.map { it.id })
        assertEquals(listOf(4, 3, 2, 1, 3, 2), ReportPlaces.map { it.views.size })
        assertEquals(15, ReportPlaces.flatMap { it.views }.toSet().size)
        // Investments is there only with holdings.
        assertEquals(listOf("spending", "income", "networth", "balance", "forecast"), shownReports(false).map { it.id })
        assertEquals(ReportPlaces, shownReports(true))
        // A report opens on its first view, and afterwards on the one it was last on.
        assertEquals(listOf("categories", "incomeExpense", "networth", "balance", "performance", "forecast"), ReportPlaces.map { viewToOpen(it.id, "") })
        val saved = rememberView(rememberView(rememberView("", "payees"), "cashflow"), "calendar")
        assertEquals("spending=calendar|income=cashflow", saved)
        assertEquals(listOf("calendar", "cashflow", "networth"), listOf("spending", "income", "networth").map { viewToOpen(it, saved) })
        // A view of another report, or what was remembered by the groups there were, is not taken.
        assertEquals("networth", viewToOpen("networth", "networth=age"))
        assertEquals("categories", viewToOpen("spending", "Spending=payees|Wealth=balances"))
        assertNull(viewToOpen("nothing", saved))
        assertEquals(saved, rememberView(saved, "nothing"))
        // The Categories filter applies where spending splits by category, and a range everywhere but the forecast and today's holdings.
        assertEquals(setOf("categories", "payees", "trends", "calendar", "incomeExpense", "cashflow"), ReportPlaces.flatMap { it.views }.filter(::categoriesApply).toSet())
        assertEquals(setOf("forecast", "allocation"), ReportPlaces.flatMap { it.views }.filterNot(::rangeApplies).toSet())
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

    @Test fun chartAccountsTakeTheFirstFreeSlot() {
        val ctx = parseReportBudget(budget(accounts = (1..9).map { account("a$it", "A$it", "cash") }), today)
        val report = data(listOf(month("2026-10", accounts = (1..9).associate { "a$it" to it * 100L })))
        val eligible = balanceAccounts(report, ctx, emptySet())
        val chosen = defaultChartAccounts(report, eligible)
        assertEquals(mapOf("a5" to 0, "a6" to 1, "a7" to 2, "a8" to 3, "a9" to 4), chosen)
        val fewer = toggleChartAccount(chosen, eligible, "a6")
        assertEquals(mapOf("a5" to 0, "a7" to 2, "a8" to 3, "a9" to 4, "a1" to 1), toggleChartAccount(fewer, eligible, "a1"))
        val full = (1..8).associate { "a$it" to it - 1 }
        assertEquals(full, toggleChartAccount(full, eligible, "a9"))
        val view = balancesView(report, ctx, emptySet(), null)
        assertEquals("5 of 9", view.tiles[0].value)
        assertEquals(5, view.chart?.series?.size)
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
        val all = drillFromDetails(items, budget, ctx, "2026-10-01", "2026-10-31", emptySet())
        assertEquals("55.00", all.figure)
        assertEquals("3", all.count)
        assertTrue(all.lines.any { it.detail.endsWith(subcategoryPath("Food & Drinks", "Coffee")) })
        assertTrue(all.lines.any { it.detail.endsWith("Food & Drinks") })
        for ((choice, figure, keys) in listOf(Triple("sc-coffee", "5.00", setOf("a4-receipt:1")), Triple("sc-groceries", "40.00", setOf("a4-receipt:0", "a4-refund:0")),
                Triple(SubcategoryChoice.PLAIN, "10.00", setOf("a4-cash:0")))) {
            val chosen = drillFromDetails(items.filter { SubcategoryChoice.takes(choice, it.optString("subcategoryId").ifEmpty { null }) }, budget, ctx, "2026-10-01", "2026-10-31", emptySet())
            assertEquals(choice, figure, chosen.figure)
            assertEquals(choice, keys.map { it.substringBefore(':') }.sorted(), chosen.lines.map { it.transactionId }.sorted())
        }
        // The rows as the engine answers them: plain last, archived marked, a shared name numbered.
        val answer = JSONObject("""{"rows":[{"subcategoryId":"sc-groceries","name":"Groceries","amount":4000,"transactionCount":2,"lineCount":2},
            {"subcategoryId":"sc-old","name":"Old label","archived":true,"amount":0,"transactionCount":1,"lineCount":2},
            {"subcategoryId":"sc-coffee","name":"Coffee","ordinal":2,"amount":-500,"transactionCount":1,"lineCount":1},
            {"subcategoryId":null,"amount":1000,"transactionCount":1,"lineCount":1}]}""")
        val rows = subcategoryRows(answer, ctx)
        assertEquals(listOf("sc-groceries", "sc-old", "sc-coffee", null), rows.map { it.id })
        assertEquals(listOf("Groceries", "Old label", "Coffee (2)", "No subcategory"), rows.map { it.name })
        assertEquals(listOf(false, true, false, false), rows.map { it.archived })
        assertEquals(listOf("40.00", "0.00", "-5.00", "10.00"), rows.map { it.amount })
        assertEquals(listOf(false, false, true, false), rows.map { it.negative })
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
