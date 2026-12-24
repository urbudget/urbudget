package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.isSavingsAccount
import app.urbudget.nativeapp.ui.savingsFilter
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class SavingsReportTest {
    @Test fun onlyExplicitTermDepositMembershipOverridesTracking() {
        val account = JSONObject().put("kind", "tracking").put("accountType", "termDeposit")
        assertFalse(AccountTypes.onBudget(account))
        assertTrue(AccountTypes.onBudget(account.put("onBudget", true)))
        assertFalse(AccountTypes.onBudget(account.put("accountType", "investment")))
        assertTrue(AccountTypes.onBudget(account.put("kind", "cash").put("accountType", "checking")))
    }

    @Test fun reportFiltersDoNotExposeRegisterActions() {
        val p = savingsFilter("", "bank", "2025-10", "2026-03", "2026-04-01")
        assertFalse(p.has("accountId"))
        assertEquals("bank", p.getJSONArray("accountIds").getString(0))
        val account = savingsFilter("save", "save", "2025-10", "2026-03", "2026-04-01")
        assertEquals("save", account.getString("accountId"))
        assertFalse(account.has("accountIds"))
        assertFalse(savingsFilter("", "", "2025-10", "2026-03", "2026-04-01").has("accountIds"))
    }

    @Test fun importedSavingsAndExplicitOverrides() {
        val a = JSONObject().put("kind", "cash").put("source", JSONObject().put("type", "savings"))
        assertTrue(a.isSavingsAccount())
        assertFalse(a.put("accountType", "checking").isSavingsAccount())
        assertTrue(a.put("accountType", "savings").isSavingsAccount())
        assertFalse(a.put("onBudget", false).isSavingsAccount())
    }
}
