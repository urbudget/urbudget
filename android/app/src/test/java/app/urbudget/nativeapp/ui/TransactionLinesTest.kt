package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.SplitIdentity
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/**
 * A16 (Request 35) on Android: a split's lines keep their own saved line. The first line starts from
 * the line there was, a new line starts clean, and going back to one category keeps the line that's
 * left, even when it's the new one. A schedule's template goes through the same form.
 */
class TransactionLinesTest {
    private val saved = JSONObject().put("id", "s1").put("categoryId", "bills").put("amount", -9000).put("memo", "meter")
        .put("bankImportIds", JSONArray(listOf("bank-1"))).put("reimburses", "x").put("subcategoryId", "sc-x")

    private fun carriesNothing(line: JSONObject) = SplitIdentity.unique.forEach { assertFalse("$it in $line", line.has(it)) }

    @Test fun theFirstLineIsTheSavedOneAndANewLineStartsClean() {
        val (first, second) = firstSplit(saved, "bills", 9000)
        assertEquals("s1", first.original.getString("id"))
        assertEquals("meter", first.memo)
        assertEquals(0, second.original.length())
        val lines = listOf(first.copy(amount = "60.00"), second.copy(category = "groceries", amount = "30.00")).map { splitLine(it, -1) }
        assertEquals("s1", lines[0].getString("id"))
        assertEquals("bank-1", lines[0].getJSONArray("bankImportIds").getString(0))
        assertEquals("sc-x", lines[0].getString("subcategoryId"))
        carriesNothing(lines[1])
        assertEquals(-3000L, lines[1].getLong("amount"))
        // The saved line itself is never changed by editing the form.
        assertEquals(-9000L, saved.getLong("amount"))
    }

    @Test fun takingTheFirstLineAwayKeepsTheOtherWithoutTheFirstOnesRecords() {
        val (_, second) = firstSplit(saved, "bills", 9000)
        val left = survivingLine(listOf(second.copy(category = "groceries")))
        assertNull(left)
        val line = singleLine(left, "groceries", -9000)
        carriesNothing(line)
        assertEquals("groceries", line.getString("categoryId"))
        assertFalse(line.getBoolean("unassigned"))
    }

    @Test fun takingTheNewLineAwayKeepsTheSavedLineWhole() {
        val (first, _) = firstSplit(saved, "bills", 9000)
        val line = singleLine(survivingLine(listOf(first)), "bills", -9000)
        for (key in listOf("id", "bankImportIds", "reimburses", "subcategoryId", "memo")) assertEquals(key, saved.get(key).toString(), line.get(key).toString())
    }

    @Test fun aNewLinesMemoStaysWithItAndAnotherParentDropsTheOldDetail() {
        val (_, second) = firstSplit(saved, "bills", 9000)
        assertEquals("kept", survivingLine(listOf(second.copy(memo = "kept")))!!.getString("memo"))
        val moved = singleLine(saved, "groceries", -9000)
        assertFalse(moved.has("subcategoryId"))
        assertEquals("s1", moved.getString("id"))
        assertFalse(singleLine(saved, "__rta", -9000).has("subcategoryId"))
        assertTrue(singleLine(saved, "__rta", -9000).getBoolean("unassigned"))
    }

    @Test fun aNewTransactionStartsItsSplitFromNothing() {
        val (first, second) = firstSplit(null, "", 0)
        assertEquals(0, first.original.length())
        assertEquals(0, second.original.length())
        assertNotEquals(first.key, second.key)
    }
}
