package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.EnglishWords
import app.urbudget.nativeapp.Money
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test

/** Payments found in the register (`repeatingPayments`), as the Scheduled page lists them and opens them as a schedule. */
class RepeatingPaymentsTest {
    @Before fun english() {
        EnglishWords.install()
        Money.configure(JSONObject().put("currency", "USD"))
    }

    private fun found(key: String, amount: Long = 1_799, previous: Long? = null, subcategory: String? = null) = JSONObject().put("key", key).put("payee", "Streamly")
        .put("accountId", "card").put("categoryId", "fun").put("subcategoryId", subcategory ?: JSONObject.NULL).put("frequency", "monthly")
        .put("nextDate", "2027-01-05").put("anchorDate", "2027-01-31").put("amount", amount).put("previousAmount", previous ?: JSONObject.NULL).put("lastDate", "2026-12-05").put("count", 6)
    private fun read(vararg rows: JSONObject) = JSONObject().put("found", JSONArray(rows.toList()))

    @Test fun aRowSaysHowOftenWhenItsNextAndWhatItWas() {
        val rows = repeatingPayments(read(found("a"), found("b", previous = 1_549)), emptySet(), "USD")
        assertEquals("Monthly · next 2027-01-05", rows[0].detail)
        assertEquals("Streamly", rows[0].payee)
        assertNull(rows[0].was)
        assertEquals("was ${money(-1_549, "USD")}", rows[1].was)
        assertEquals(money(-1_799, "USD"), rows[1].amount)
    }

    @Test fun notNowHidesThatOneOnly() {
        assertEquals(listOf("b"), repeatingPayments(read(found("a"), found("b")), setOf("a"), "USD").map { it.key })
        assertEquals(emptyList<RepeatingPayment>(), repeatingPayments(JSONObject(), emptySet(), "USD"))
    }

    @Test fun scheduleOpensTheFormFilledInAsAPaymentGoingOut() {
        val start = scheduleStart(found("a", subcategory = "sc-video"))
        assertFalse("nothing is saved yet", start.has("id"))
        assertEquals(listOf("monthly", "2027-01-05", "2027-01-31"), listOf(start.getString("frequency"), start.getString("nextDate"), start.getString("anchorDate")))
        val transaction = start.getJSONObject("transaction")
        assertEquals(listOf("Streamly", "card"), listOf(transaction.getString("payee"), transaction.getString("accountId")))
        assertEquals(-1_799L, transaction.getLong("amount"))
        val line = transaction.getJSONArray("splits").getJSONObject(0)
        assertEquals(listOf("fun", "sc-video", -1_799L), listOf(line.getString("categoryId"), line.getString("subcategoryId"), line.getLong("amount")))
    }

    @Test fun aPaymentWithNoSubcategoryOrCategorySaysNeither() {
        val line = scheduleStart(found("a").put("categoryId", JSONObject.NULL)).getJSONObject("transaction").getJSONArray("splits").getJSONObject(0)
        assertTrue(line.isNull("categoryId"))
        assertFalse(line.has("subcategoryId"))
    }
}
