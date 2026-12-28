package app.urbudget.nativeapp

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.ui.repeatingPayments
import app.urbudget.nativeapp.ui.rows
import app.urbudget.nativeapp.ui.scheduleStart
import app.urbudget.nativeapp.ui.text
import app.urbudget.nativeapp.ui.usageText
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.time.LocalDate

/**
 * What the app reads of 1.2.0's new answers, from the engine itself: bills' reminders, payments that
 * repeat, a forecast that leaves a payout out, a certificate's rate and early end, a goal's category,
 * and the months an average is over.
 */
@RunWith(AndroidJUnit4::class)
class BillsAndRepeatsEngineTest {
    private val today = "2026-12-10"

    /** The app's own English, which an activity would have loaded. */
    @Before fun words() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        if (Words.source == null) AppLanguage.apply(context, context.resources.configuration)
    }

    private fun rows(vararg rows: JSONObject) = JSONArray(rows.toList())
    private fun account(id: String, name: String, type: String = "checking", kind: String = "cash") =
        JSONObject().put("id", id).put("name", name).put("kind", kind).put("accountType", type).put("openingBalance", 1_000_000).put("archived", false)
    private fun spent(id: String, date: String, payee: String, amount: Long, category: String = "fun") = JSONObject().put("id", id).put("date", date).put("accountId", "bank")
        .put("payee", payee).put("memo", "").put("amount", -amount).put("status", "cleared").put("transferAccountId", JSONObject.NULL).put("transferStatus", JSONObject.NULL)
        .put("splits", rows(JSONObject().put("categoryId", category).put("amount", -amount)))
    private fun budget() = JSONObject().put("schemaVersion", 2).put("name", "Reads").put("currency", "USD")
        .put("accounts", rows(account("bank", "Checking")))
        .put("categories", rows(JSONObject().put("id", "fun").put("name", "Fun").put("group", "Everyday").put("target", 0), JSONObject().put("id", "rent").put("name", "Rent").put("group", "Bills").put("target", 0)))
        .put("transactions", JSONArray()).put("assignments", JSONArray()).put("schedules", JSONArray())

    private fun plain(text: String?) = text?.filterNot { it in '\u2066'..'\u2069' }

    @Test fun aBillsReminderComesTheChosenDaysBeforeIt() {
        val bill = JSONObject().put("id", "s1").put("frequency", "monthly").put("nextDate", "2026-12-11").put("anchorDate", "2026-12-11").put("paused", false)
            .put("transaction", spent("s1-t", "2026-12-11", "Landlord", 120_000, "rent"))
        val budget = budget().put("schedules", rows(bill))
        fun notice(lead: Int, hidden: Boolean = false) = billNotice(stateless("billReminders", budget, JSONObject().put("today", today).put("lead", lead)), today, hidden) { "$it" }
        val eve = notice(1)!!
        assertEquals(Words[R.string.bill_due_tomorrow, "Landlord"], plain(eve.title))
        // Nothing is assigned to Rent: all of it is still needed.
        assertEquals(Words[R.string.bill_still_needs, "120000", "120000"], plain(eve.text))
        assertFalse(notice(1, hidden = true)!!.text.any(Char::isDigit))
        assertNull("due tomorrow, not today", notice(0))
        assertNull("its three days' notice was the 8th", notice(3))
    }

    @Test fun aPaymentThatRepeatsOpensAsAScheduleTheEngineTakes() {
        val months = (7..12).map { "2026-%02d-05".format(it) }
        val budget = budget().put("transactions", JSONArray(months.mapIndexed { i, day -> spent("n$i", day, "Streamly", if (i == 5) 1_799 else 1_549) }))
        fun found(vararg dismissed: String) = stateless("repeatingPayments", budget, JSONObject().put("today", today).put("dismissed", JSONArray(dismissed.toList())))
        val read = found()
        val payment = repeatingPayments(read, emptySet(), "USD").single()
        assertEquals("Streamly", payment.payee)
        assertNotNull("its price went up this month", payment.was)
        assertEquals(0, repeatingPayments(found(payment.key), emptySet(), "USD").size)
        val start = scheduleStart(read.rows("found").single())
        assertEquals(listOf("monthly", "2027-01-05"), listOf(start.text("frequency"), start.text("nextDate")))
        val line = start.getJSONObject("transaction")
        assertEquals(listOf("bank", "-1799"), listOf(line.text("accountId"), line.optLong("amount").toString()))
        assertEquals("fun", line.rows("splits").single().text("categoryId"))
        // With its schedule there, it isn't found again.
        val saved = JSONObject(start.toString()).put("id", "new").put("anchorDate", "2027-01-05").put("paused", false)
        saved.getJSONObject("transaction").put("id", "new-t").put("date", "2027-01-05").put("memo", "")
        val again = stateless("repeatingPayments", budget.put("schedules", rows(saved)), JSONObject().put("today", today))
        assertEquals(0, again.rows("found").size)
    }

    private fun certificate(rate: Int, ppm: Int? = null) = JSONObject().put("id", "t1").put("accountId", "cd").put("reference", "0060").put("start", "2026-01-01").put("maturity", "2027-01-01")
        .put("principal", 1_000_000).put("rate", rate).put("interval", 1).put("destination", "bank").put("plan", "redeem").put("payments", JSONArray())
        .put("paidBefore", 0).apply { if (ppm != null) put("ratePpm", ppm) }
    private fun withCertificate(rate: Int, ppm: Int? = null) = budget().apply {
        getJSONArray("accounts").put(account("cd", "First National", "termDeposit", "tracking"))
        put("termDeposits", rows(certificate(rate, ppm)))
    }

    @Test fun aCertificateKeepsItsFourDecimalsAndAsksWhatAnEarlyEndPaid() {
        val budget = withCertificate(413, 41_250)
        val row = stateless("termDepositReport", budget, Deposits.accountRequest("cd", today)).rows("certificates").single()
        assertEquals("4.125%", plain(Deposits.certificateRate(row)))
        val form = stateless("termDepositForm", budget, JSONObject().put("accountId", "cd").put("mode", "redeem").put("id", "t1").put("today", today))
        assertTrue("it hasn't matured", form.text("message").isNotEmpty())
        val due = stateless("termDepositForm", budget, JSONObject().put("accountId", "cd").put("mode", "redeem").put("id", "t1").put("today", "2027-01-01"))
        assertEquals("", due.text("message"))
    }

    @Test fun theForecastNamesAPayoutThatGoesNowhere() {
        val budget = withCertificate(450)
        val params = JSONObject().put("today", today).put("through", LocalDate.parse(today).plusDays(60).toString())
        assertEquals(emptyList<ClosedPayout>(), parseForecast(stateless("forecast", budget, params)).closedPayouts)
        budget.rows("accounts").first { it.text("id") == "bank" }.put("archived", true)
        val left = parseForecast(stateless("forecast", budget, params)).closedPayouts.single()
        assertEquals("Checking", left.destination)
        assertTrue(left.name.contains("0060"))
    }

    @Test fun aGoalsCategorySaysSoBeforeItsDeleted() {
        val budget = budget()
        budget.getJSONArray("accounts").put(account("save", "Rainy day", "savings"))
        budget.put("savingsPlans", rows(JSONObject().put("id", "save").put("goals", rows(JSONObject().put("id", "fun").put("target", 200_000)))))
        val shown = stateless("categoryReplacementPreview", budget, JSONObject().put("id", "fun").put("replacement", "rent"))
        assertTrue("$shown", usageText(shown.getJSONObject("usage")).contains(Words[R.string.category_usage_savings_goals]))
    }

    @Test fun anAverageKnowsItsMonths() {
        val budget = budget().put("transactions", rows(spent("a", "2026-11-05", "Shop", 1_000), spent("b", "2026-12-05", "Shop", 3_000)))
        val report = parseReport(stateless("reports", budget, JSONObject().put("from", "2026-01").put("to", "2026-12").put("today", today)))
        assertEquals(12, report.months.size)
        assertEquals(2, report.figures.averageMonths)
        assertEquals(2_000L, report.figures.spendingPerMonth)
    }
}
