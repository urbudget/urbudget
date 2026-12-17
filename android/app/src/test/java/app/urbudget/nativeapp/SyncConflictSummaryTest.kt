package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.describeSyncConflict
import app.urbudget.nativeapp.ui.syncConflictField
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class SyncConflictSummaryTest {
    @Test fun monthlyConflictNamesAmountsAndCategoryImpact() {
        EnglishWords.install()
        val plan = JSONObject("""{"type":"monthPlan","currency":"USD","baseTotal":10000,"total":12500,"readyToAssignChange":-2500,"moveCount":2,"categories":[{"name":"Food","base":10000,"amount":12500,"delta":2500}]}""")
        val text = describeSyncConflict(plan)
        assertTrue(text.contains("Month total: " + Money.format(10000, "USD") + " → " + Money.format(12500,"USD")))
        assertTrue(text.contains("Ready to Assign change: " + Money.format(-2500,"USD")))
        assertTrue(text.contains("Moves: 2"))
        assertTrue(text.contains("Food: "))
        assertTrue(text.contains("Change: " + Money.format(2500,"USD")))
    }
    @Test fun groupedMoneyShowsSourceAccountAndBothReconciliationStates() {
        EnglishWords.install()
        val value = JSONObject("""{"account":"Checking","amount":-1200,"lines":[],"status":"reconciled","transfer":"Savings","transferStatus":"cleared"}""")
        val text = describeSyncConflict(value)
        assertTrue(text.contains("Checking"))
        assertTrue(text.contains("Reconciled"))
        assertTrue(text.contains("Transfer: Savings"))
        assertTrue(text.contains("Transfer status: Cleared"))
    }
    @Test fun groupedMoneyIsInTheConflictedBudgetsCurrency() {
        EnglishWords.install()
        val value = JSONObject("""{"account":"Checking","amount":-1200,"lines":[{"category":"Food","transfer":null,"amount":-1200}],"status":"cleared","transfer":null}""")
        val text = describeSyncConflict(value, "USD")
        assertTrue(text.contains(Money.format(-1200, "USD")))
        assertTrue(text.contains("Food: " + Money.format(-1200, "USD")))
        assertNotEquals(Money.format(-1200, "USD"), Money.format(-1200, "SAR"))
        assertFalse(text.contains(Money.format(-1200, "SAR")))
    }
    /** Requests 35 and 36: subcategory paths, payee pairs and loan decisions read as words. */
    @Test fun subcategoryPathsAndLoanDecisionsReadAsWords() {
        EnglishWords.install()
        // Brief 03 wave 3: the engine sends a path's two names; the shared helper joins them, each isolated.
        val coffee = """{"type":"categoryPath","category":"Food","subcategory":"Coffee"}"""
        val line = JSONObject("""{"account":"Card","amount":-1200,"lines":[{"category":$coffee,"transfer":null,"amount":-1200},{"category":"Rent","transfer":null,"amount":-300}],"transfer":null}""")
        val shown = describeSyncConflict(line, "USD")
        assertTrue(shown, shown.contains("\u2068Food\u2069 › \u2068Coffee\u2069: " + Money.format(-1200, "USD")))
        assertTrue(shown, shown.contains("Rent: " + Money.format(-300, "USD")))
        assertFalse(shown, shown.contains("categoryPath"))
        assertEquals(subcategoryPath("Food", "Bakery"), describeSyncConflict(JSONObject("""{"type":"categoryPath","category":"Food","subcategory":"Bakery"}""")))
        assertEquals("Dining", describeSyncConflict("Dining"))
        val payment = JSONObject("""{"date":"2027-01-16","account":"Checking","amount":-35000,"lines":[],"transfer":"Car loan","loans":[{"loan":"Car loan","dueDate":"2027-01-20","amount":35000,"charge":null}]}""")
        val paid = describeSyncConflict(payment, "USD")
        assertTrue(paid.contains(Money.date("2027-01-16")))
        assertTrue(paid, paid.contains("Car loan · Due date: " + Money.date("2027-01-20") + " · " + Money.format(35000, "USD")))
        val funding = JSONObject("""{"type":"loanFunding","categories":[{"name":"Auto","loans":["Car loan","Zed loan"]}]}""")
        assertEquals("Auto: Car loan, Zed loan", describeSyncConflict(funding))
        assertEquals("Auto: no loans", describeSyncConflict(JSONObject("""{"type":"loanFunding","categories":[{"name":"Auto","loans":[]}]}""")))
        val coverage = JSONObject("""{"type":"loanCoverage","date":"2027-01-18","entries":[{"payee":"Bank","date":"2027-01-17","account":"Checking","amount":-20000}]}""")
        assertEquals("Bank · " + Money.date("2027-01-17") + " · Checking · " + Money.format(-20000, "USD"), describeSyncConflict(coverage, "USD"))
        val plan = JSONObject("""{"type":"loanPlan","hasPlan":true,"category":"Auto","monthlyPayment":35000,"acceptedMonthly":50000,"mode":"monthly","fundFromCategory":true}""")
        assertEquals(Money.format(50000, "USD") + " a month · Paid from Auto", describeSyncConflict(plan, "USD"))
        assertEquals("No payoff plan", describeSyncConflict(JSONObject("""{"type":"loanPlan","hasPlan":false}""")))
        assertEquals("Loans paid from this category", syncConflictField("funding"))
        assertEquals("Subcategory", syncConflictField("subcategoryId"))
        assertEquals("memo", syncConflictField("memo"))
    }
}
