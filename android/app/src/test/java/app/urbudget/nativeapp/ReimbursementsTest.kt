package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.reducedDetailNotice
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/** Reimbursements as the engine keeps them (reimburse.rs): who can be paid back, and how much has been. */
class ReimbursementsTest {
    /** A dinner of 120.00 on the card, paid back 40.00 by Sam, and a taxi of 30.00 paid back in full out of a bank deposit that also has 50.00 free. */
    private fun budget() = JSONObject("""{"accounts":[
        {"id":"card","name":"Visa","kind":"credit"},{"id":"cash","name":"Checking","kind":"cash"},
        {"id":"off","name":"Off budget","kind":"cash","onBudget":false},{"id":"house","name":"House","kind":"tracking"}],
        "categories":[{"id":"food","name":"Dining"},{"id":"travel","name":"Travel"}],"transactions":[
        {"id":"dinner","date":"2026-10-15","accountId":"card","amount":-12000,"payee":"Bistro","splits":[{"amount":-12000,"categoryId":"food"}]},
        {"id":"sam","date":"2026-10-16","accountId":"cash","amount":4000,"payee":"Sam","splits":[{"amount":4000,"categoryId":"food","reimburses":"dinner"}]},
        {"id":"taxi","date":"2026-10-15","accountId":"cash","amount":-3000,"payee":"Cab","splits":[{"amount":-3000,"categoryId":"travel"}]},
        {"id":"bank","date":"2026-10-20","accountId":"cash","amount":8000,"payee":"ACME","splits":[
            {"amount":5000,"categoryId":null},{"amount":3000,"categoryId":"travel","reimburses":"taxi"}]},
        {"id":"lunch","date":"2026-10-17","accountId":"cash","amount":-2500,"payee":"Cafe","splits":[{"amount":-2500,"categoryId":"food"}]}]}""")

    private fun JSONObject.transaction(id: String): JSONObject = Reimbursements.find(this, id)!!

    @Test fun staleLinksNeverCountTransfersOrSpending() {
        val b = budget()
        val sam = b.transaction("sam")
        sam.put("transferAccountId", "card")
        assertEquals(0L, Reimbursements.of(b).reimbursed("dinner"))
        sam.remove("transferAccountId")
        sam.put("amount", -4000)
        sam.getJSONArray("splits").getJSONObject(0).put("amount", -4000)
        val index = Reimbursements.of(b)
        assertEquals(0L, index.reimbursed("dinner"))
        assertFalse(index.isReimbursement(sam))
    }

    @Test fun whatHasComeBackAddsUpPerExpenseAndSaysFullOrPartial() {
        val b = budget()
        val r = Reimbursements.of(b)
        assertEquals(4000L, r.reimbursed("dinner"))
        assertEquals(3000L, r.reimbursed("taxi"))
        assertEquals(0L, r.reimbursed("lunch"))
        assertEquals(Reimbursements.Back(12000, 4000), r.of(b.transaction("dinner")))
        assertEquals(Reimbursements.State.Partial, r.of(b.transaction("dinner"))!!.state)
        assertEquals(Reimbursements.State.Full, r.of(b.transaction("taxi"))!!.state)
        assertEquals(Reimbursements.State.None, r.of(b.transaction("lunch"))!!.state)
        // Money in is no expense: it has no status of its own.
        assertNull(r.of(b.transaction("sam")))
        assertSame(b.transaction("bank"), r.transaction("bank"))
    }

    @Test fun severalDepositsAddUpAndALineOnTheExpenseItselfDoesNot() {
        val b = budget()
        b.getJSONArray("transactions").put(JSONObject("""{"id":"alex","date":"2026-10-18","accountId":"cash","amount":9000,"payee":"Alex","splits":[
            {"amount":8000,"categoryId":"food","reimburses":"dinner"},{"amount":1000,"categoryId":"food","reimburses":""}]}"""))
        b.transaction("lunch").getJSONArray("splits").getJSONObject(0).put("reimburses", "lunch")
        val r = Reimbursements.of(b)
        assertEquals(Reimbursements.Back(12000, 12000), r.of(b.transaction("dinner")))
        assertEquals(Reimbursements.State.Full, r.of(b.transaction("dinner"))!!.state)
        assertEquals(0L, r.reimbursed("lunch"))
    }

    @Test fun onlySpendingFromABudgetAccountCanBeReimbursed() {
        val b = budget()
        val accounts = Reimbursements.budgetAccounts(b)
        assertEquals(setOf("card", "cash"), accounts)
        fun eligible(json: String) = Reimbursements.eligible(JSONObject(json), accounts)
        assertTrue(eligible("""{"id":"a","accountId":"cash","amount":-100,"splits":[{"amount":-100,"categoryId":null}]}"""))
        // A transfer, on the transaction or as its only line.
        assertFalse(eligible("""{"id":"a","accountId":"cash","amount":-100,"transferAccountId":"card","splits":[{"amount":-100}]}"""))
        assertFalse(eligible("""{"id":"a","accountId":"cash","amount":-100,"splits":[{"amount":-100,"transferAccountId":"house"}]}"""))
        // Off the budget, a tracking account, or an account that's gone.
        assertFalse(eligible("""{"id":"a","accountId":"off","amount":-100,"splits":[{"amount":-100,"categoryId":"food"}]}"""))
        assertFalse(eligible("""{"id":"a","accountId":"house","amount":-100,"splits":[{"amount":-100,"categoryId":"food"}]}"""))
        assertFalse(eligible("""{"id":"a","accountId":"gone","amount":-100,"splits":[{"amount":-100,"categoryId":"food"}]}"""))
        // Money in, and money the app wrote: a broker's values, a starting balance.
        assertFalse(eligible("""{"id":"a","accountId":"cash","amount":100,"splits":[{"amount":100,"categoryId":null}]}"""))
        assertFalse(eligible("""{"id":"a","accountId":"cash","amount":-100,"investment":{"kind":"value"},"splits":[{"amount":-100,"categoryId":null}]}"""))
        assertFalse(eligible("""{"id":"a","accountId":"card","amount":-100,"payee":"Starting Balance","startingBalance":true,"splits":[{"amount":-100,"categoryId":null}]}"""))
        // A payee named so without the mark, or a marked one with a category, is the person's own.
        assertTrue(eligible("""{"id":"a","accountId":"card","amount":-100,"payee":"Starting Balance","splits":[{"amount":-100,"categoryId":null}]}"""))
        assertTrue(eligible("""{"id":"a","accountId":"card","amount":-100,"payee":"Starting Balance","startingBalance":true,"splits":[{"amount":-100,"categoryId":"food"}]}"""))
        assertTrue(eligible("""{"id":"a","accountId":"cash","amount":-100,"investment":null,"splits":[{"amount":-100,"categoryId":"food"}]}"""))
    }

    @Test fun spentCountsMoneyOutLinesThatArentTransfers() {
        val t = JSONObject("""{"id":"a","accountId":"cash","amount":-7000,"splits":[
            {"amount":-5000,"categoryId":"food"},{"amount":-3000,"transferAccountId":"house"},{"amount":1000,"categoryId":"travel"}]}""")
        assertEquals(5000L, Reimbursements.spent(t))
        assertTrue(Reimbursements.eligible(t, setOf("cash")))
    }

    @Test fun aReimbursementNamesWhatItPaysBackOnceEachInOrder() {
        val b = budget()
        b.getJSONArray("transactions").put(JSONObject("""{"id":"in","date":"2026-10-21","accountId":"cash","amount":9000,"splits":[
            {"amount":1000,"reimburses":"taxi"},{"amount":5000,"categoryId":null},
            {"amount":2000,"reimburses":"dinner"},{"amount":1000,"reimburses":"taxi"},{"amount":0,"reimburses":"in"}]}"""))
        val r = Reimbursements.of(b)
        val t = b.transaction("in")
        assertTrue(r.isReimbursement(t))
        assertEquals(listOf("taxi", "dinner"), r.paysBack(t))
        assertEquals(listOf("dinner"), r.paysBack(b.transaction("sam")))
        assertFalse(r.isReimbursement(JSONObject("""{"id":"x","splits":[{"amount":100,"reimburses":""},{"amount":100,"reimburses":null}]}""")))
        assertEquals(emptyList<String>(), r.paysBack(JSONObject("""{"id":"x","splits":[]}""")))
        assertFalse(r.isReimbursement(b.transaction("lunch")))
    }

    @Test fun aLinkToAnExpenseDeletedOrMadeATransferCountsForNothingUntilItsBack() {
        val b = budget()
        val all = b.getJSONArray("transactions")
        // The dinner is deleted: Sam's deposit pays back nothing now, and has no chip or row for it.
        val dinner = (0 until all.length()).first { all.getJSONObject(it).optString("id") == "dinner" }
        val deleted = all.remove(dinner) as JSONObject
        // The taxi becomes a transfer: what came back for it no longer counts either.
        b.transaction("taxi").put("transferAccountId", "card")
        var r = Reimbursements.of(b)
        assertFalse(r.isReimbursement(b.transaction("sam")))
        assertEquals(emptyList<String>(), r.paysBack(b.transaction("sam")))
        assertFalse(r.isReimbursement(b.transaction("bank")))
        assertEquals(emptyList<String>(), r.paysBack(b.transaction("bank")))
        assertEquals(0L, r.reimbursed("dinner"))
        assertEquals(0L, r.reimbursed("taxi"))
        // Undone, the dinner comes back, and with it the link.
        all.put(deleted)
        r = Reimbursements.of(b)
        assertTrue(r.isReimbursement(b.transaction("sam")))
        assertEquals(listOf("dinner"), r.paysBack(b.transaction("sam")))
        assertEquals(Reimbursements.Back(12000, 4000), r.of(b.transaction("dinner")))
    }

    @Test fun theRegisterIndexCarriesWhatCameBackForItsChips() = runTest {
        val index = RegisterIndex.build(budget())
        val entries = index.matching(RegisterIndex.Filter()).associateBy { it.id }
        assertEquals(Reimbursements.Back(12000, 4000), entries.getValue("dinner").back)
        assertEquals(Reimbursements.State.Full, entries.getValue("taxi").back?.state)
        // Nothing back yet: no chip.
        assertNull(entries.getValue("lunch").back)
        assertTrue(entries.getValue("sam").reimbursement)
        assertTrue(entries.getValue("bank").reimbursement)
        assertFalse(entries.getValue("dinner").reimbursement)
        assertNull(entries.getValue("bank").back)
        // A deposit whose link names an expense that isn't there has no chip.
        val orphan = budget().also { it.getJSONArray("transactions").put(JSONObject("""{"id":"orphan","date":"2026-10-22","accountId":"cash","amount":500,
            "splits":[{"amount":500,"categoryId":"food","reimburses":"gone"}]}""")) }
        assertFalse(RegisterIndex.build(orphan).matching(RegisterIndex.Filter()).first { it.id == "orphan" }.reimbursement)
    }

    /**
     * Review 5, A5-03 (A30): when money back must drop subcategory detail, the notice names the
     * deposit's limit, 100 lines, as iPhone and the desktop do: never the preview's `lineCount`
     * (the lines the deposit has after this, 65 in the review's example).
     */
    @Test fun theReducedDetailNoticeNamesTheLineLimit() {
        EnglishWords.install()
        assertEquals(100, Reimbursements.MAX_LINES)
        assertEquals("This deposit can only take 100 lines, so each category's share goes on one line without its subcategories.", reducedDetailNotice())
    }
}
