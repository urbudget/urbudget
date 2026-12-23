package app.urbudget.nativeapp

import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class AccountTypesTest {
    @Test fun badgeCountsEachTransferOncePerRegister() = runTest {
        val budget = JSONObject("""{"transactions":[
          {"approved":false,"accountId":"a","transferAccountId":"b"},
          {"approved":false,"accountId":"a","splits":[{"transferAccountId":"b"},{"transferAccountId":"b"}]}]}""")
        assertEquals(mapOf("a" to 2, "b" to 2), accountBadges(budget, null).approvals)
    }

    @Test fun openingBalanceRequiresTheMarkerAndTheOriginalPosting() {
        val t = JSONObject("""{"accountId":"a","payee":"Starting Balance","startingBalance":true,"splits":[{"amount":2500}]}""")
        val budget = JSONObject("""{"accounts":[{"id":"a","kind":"cash"}]}""")
        val line = t.getJSONArray("splits").getJSONObject(0)
        val rules = Uncategorized(budget)
        assertFalse(rules.unassigned(t, line))
        t.remove("startingBalance")
        assertTrue(rules.unassigned(t, line))
    }

    private fun account(json: String) = JSONObject(json)

    /** The engine's `accountView` as it answers (accounts.rs `View`): what the app reads of it. */
    @Test fun theViewReadsTheEnginesAnswer() {
        val view = AccountView.of(JSONObject("""{
          "accounts":[
            {"id":"visa","accountType":"creditCard","kind":"credit","section":"credit","archived":false,"onBudget":true,"inNetWorth":true,"paymentSource":false,
             "cardDestination":true,"purchaseEligible":true,"loanCapable":false,"balance":-20000,"editingType":"creditCard","hasTerms":false},
            {"id":"tracked","accountType":"creditCard","kind":"tracking","section":"tracking","archived":false,"onBudget":false,"inNetWorth":true,"paymentSource":false,
             "cardDestination":false,"purchaseEligible":false,"loanCapable":false,"balance":-40000,"editingType":"otherDebt","hasTerms":false},
            {"id":"home","accountType":"mortgage","kind":"tracking","section":"tracking","archived":false,"onBudget":false,"inNetWorth":true,"paymentSource":false,
             "cardDestination":false,"purchaseEligible":false,"loanCapable":true,"balance":-15000000,"editingType":"mortgage","hasTerms":true}],
          "sections":[{"section":"credit","total":-20000,"accountIds":["visa"]},{"section":"tracking","total":-15040000,"accountIds":["tracked","home"]}],
          "includedTotal":-15060000,"purchaseDefault":null,"types":${engineTypes}}"""))
        assertEquals(listOf("credit" to listOf("visa"), "tracking" to listOf("tracked", "home")), view.sections)
        assertNull("No budget account to start a purchase in", view.purchaseDefault)
        // A tracked card imported as a credit card reads as one, and opens its form as a tracking type.
        assertEquals("creditCard", view["tracked"]!!.type)
        assertEquals("otherDebt", view["tracked"]!!.editingType)
        assertTrue(view["home"]!!.hasTerms && view["home"]!!.loanCapable)
        assertTrue(view["visa"]!!.cardDestination && view["visa"]!!.purchaseEligible)
        assertNull(view["gone"])
    }

    @Test fun theTypesAreTheEngines() {
        val view = testAccountView()
        assertEquals(17, view.types.size)
        assertEquals("tracking", view.kindOf("otherDebt"))
        assertEquals("credit", view.kindOf("lineOfCredit"))
        assertNull(view.kindOf("weird"))
        assertTrue(view.loanType("mortgage"))
        assertTrue(view.loanType("otherDebt"))
        assertFalse("Credit cards are liabilities in the budget, not loans", view.loanType("creditCard"))
        assertTrue(view.liability("creditCard"))
        assertFalse(view.loanType("vehicle"))
        // A type the engine doesn't know is made Other debt or Other asset by the balance it starts with.
        assertEquals("savings", view.creatable("savings", 100))
        assertEquals("otherDebt", view.creatable("weird", -1))
        assertEquals("otherAsset", view.creatable("weird", 0))
    }

    @Test fun netWorthMembership() {
        assertTrue(AccountTypes.inNetWorth(account("""{"kind":"tracking"}""")))
        assertTrue(AccountTypes.inNetWorth(account("""{"kind":"tracking","netWorth":null}""")))
        assertFalse(AccountTypes.inNetWorth(account("""{"kind":"tracking","netWorth":false}""")))
    }

    @Test fun badgesCountApprovalsAndSpendingThatNeedsACategory() = runTest {
        val budget = JSONObject("""{
          "accounts":[{"id":"cash","kind":"cash"},{"id":"card","kind":"credit"},{"id":"loan","kind":"tracking"},{"id":"off","kind":"cash","onBudget":false}],
          "categories":[{"id":"food","name":"Food"},{"id":"unc","name":"Uncategorized"}],
          "transactions":[
            {"id":"1","date":"2026-10-01","accountId":"cash","amount":-500,"approved":false,"splits":[{"categoryId":null,"amount":-500}]},
            {"id":"2","date":"2026-10-02","accountId":"cash","amount":-500,"splits":[{"categoryId":"food","amount":-500}]},
            {"id":"3","date":"2026-10-03","accountId":"card","amount":-200,"approved":false,"splits":[{"categoryId":"unc","amount":-200}]},
            {"id":"4","date":"2026-10-04","accountId":"cash","amount":900,"splits":[{"categoryId":null,"amount":900}]},
            {"id":"5","date":"2026-12-01","accountId":"cash","amount":-100,"splits":[{"categoryId":null,"amount":-100}]},
            {"id":"6","date":"2026-10-05","accountId":"loan","amount":300,"transferAccountId":"cash","splits":[{"categoryId":null,"amount":300}]},
            {"id":"7","date":"2026-10-05","accountId":"cash","amount":-50,"transferAccountId":"card","splits":[{"categoryId":null,"amount":-50}]},
            {"id":"8","date":"2026-10-06","accountId":"cash","amount":-40,"payee":"Reconciliation adjustment","splits":[{"categoryId":null,"amount":-40}]},
            {"id":"9","date":"2026-10-06","accountId":"cash","amount":-30,"splits":[{"categoryId":null,"unassigned":true,"amount":-30}]}
          ]}""")
        // What needs a category is the engine's set (needsCategory), read for the budget: never counted here.
        val needs = Uncategorized.Counts(3, 1000, mapOf("cash" to 2, "card" to 1), listOf("1", "3", "6"), "2026-10-21")
        val badges = accountBadges(budget, needs)
        assertEquals(mapOf("cash" to 1, "card" to 1), badges.approvals)
        assertEquals(mapOf("cash" to 2, "card" to 1), badges.uncategorized)
        // Without the engine's answer, no marks: never a count of its own.
        assertEquals(emptyMap<String, Int>(), accountBadges(budget, null).uncategorized)
    }
}
