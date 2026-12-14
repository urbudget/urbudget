package app.urbudget.nativeapp

import org.junit.Assert.assertEquals
import org.junit.Test

/** Putting a report's list in order: rows that stand alone keep their place, groups take their own rows with them. */
class ReportOrderTest {
    private val names = Comparator<String> { a, b -> a.compareTo(b, ignoreCase = true) }

    private fun row(key: String, amount: Long?, change: Long? = null, style: RowStyle = RowStyle.Plain, fold: String? = null) =
        FigureRow(key, key, style = style, fold = fold, amount = amount, change = change)

    @Test fun listedKeepsTheReportsOrder() {
        val rows = listOf(row("b", 1), row("a", 2))
        assertEquals(rows, orderedRows(rows, RowOrder.LISTED, names))
    }

    @Test fun headingsAndTotalsStayWhereTheyAre() {
        val rows = listOf(row("Assets", null, style = RowStyle.Section), row("small", 10), row("big", 50), row("none", null),
            row("Total", 60, style = RowStyle.Total), row("Debts", null, style = RowStyle.Section), row("card", -5), row("loan", -90))
        assertEquals(listOf("Assets", "big", "small", "none", "Total", "Debts", "card", "loan"), orderedRows(rows, RowOrder.VALUE, names).map { it.key })
    }

    @Test fun aGroupTakesItsRowsAndKeepsItsShowAllLast() {
        val children = (1..8).map { row("c$it", it.toLong(), style = RowStyle.Child, fold = if (it > FOLD_ROWS) "g" else null) }
        val rows = listOf(row("small", 5, style = RowStyle.Group)) + row("s1", 5, style = RowStyle.Child) +
            row("large", 100, style = RowStyle.Group) + children + row("more", null, style = RowStyle.More)
        val ordered = orderedRows(rows, RowOrder.VALUE, names)
        assertEquals(listOf("large", "c8", "c7", "c6", "c5", "c4", "c3", "c2", "c1", "more", "small", "s1"), ordered.map { it.key })
        // The six largest show; the rest fold behind the group's Show all again.
        assertEquals(List(FOLD_ROWS) { null } + listOf("g", "g"), ordered.subList(1, 9).map { it.fold })
    }

    @Test fun changeAndNameOrders() {
        val rows = listOf(row("Bravo", 1, change = -4), row("alpha", 2, change = null), row("Charlie", 3, change = 9))
        assertEquals(listOf("Charlie", "Bravo", "alpha"), orderedRows(rows, RowOrder.CHANGE, names).map { it.key })
        assertEquals(listOf("alpha", "Bravo", "Charlie"), orderedRows(rows, RowOrder.NAME, names).map { it.key })
    }

    @Test fun holdingsByValueGainReturnAndName() {
        fun h(name: String, amount: Long, sign: Long, rate: Double?) =
            HoldingRowModel(name, name, null, "", null, null, sign, null, 0f, 0, null, amount = amount, rateValue = rate)
        val rows = listOf(h("Put", -500, -100, -.25), h("bond", 8000, 0, null), h("Apple", 9000, 3000, .5), h("World", 39000, 5500, .164))
        assertEquals(listOf("World", "Apple", "bond", "Put"), orderedHoldings(rows, RowOrder.VALUE, names).map { it.name })
        assertEquals(listOf("World", "Apple", "bond", "Put"), orderedHoldings(rows, RowOrder.GAIN, names).map { it.name })
        assertEquals(listOf("Apple", "World", "Put", "bond"), orderedHoldings(rows, RowOrder.RATE, names).map { it.name })
        assertEquals(listOf("Apple", "bond", "Put", "World"), orderedHoldings(rows, RowOrder.NAME, names).map { it.name })
        assertEquals(rows, orderedHoldings(rows, RowOrder.LISTED, names))
    }
}
