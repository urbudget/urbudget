package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.reducedDetailNotice
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/** Reimbursements as the engine reads them (reimburse.rs `reimbursements`): each expense's money back, and each deposit's. */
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

    /** The engine's `reimbursements` for [budget] (reimburse.rs `Overview`): the expenses with money back, and the deposits. */
    private val read = JSONObject("""{"expenses":{"dinner":{"spent":12000,"reimbursed":4000,"state":"partial"},
        "taxi":{"spent":3000,"reimbursed":3000,"state":"full"}},"deposits":["sam","bank"]}""")

    @Test fun theEnginesFiguresAreEachExpensesAndEachDepositsMarks() {
        val b = budget()
        val r = Reimbursements.of(b, read)
        assertEquals(Reimbursements.Back(12000, 4000, Reimbursements.State.Partial), r.of(b.transaction("dinner")))
        assertEquals(Reimbursements.State.Full, r.of(b.transaction("taxi"))!!.state)
        // Nothing back and not asked about, or money in: no figures.
        assertNull(r.of(b.transaction("lunch")))
        assertNull(r.of(b.transaction("sam")))
        assertSame(b.transaction("bank"), r.transaction("bank"))
        // Asked about by ID, an expense that can be paid back has its figures with nothing back yet.
        val asked = Reimbursements.of(b, JSONObject(read.toString()).apply { getJSONObject("expenses").put("lunch", JSONObject("""{"spent":2500,"reimbursed":0,"state":"none"}""")) })
        assertEquals(Reimbursements.Back(2500, 0, Reimbursements.State.None), asked.of(b.transaction("lunch")))
    }

    @Test fun aReimbursementNamesWhatItPaysBackOnceEachInOrder() {
        val b = budget()
        b.getJSONArray("transactions").put(JSONObject("""{"id":"in","date":"2026-10-21","accountId":"cash","amount":9000,"splits":[
            {"amount":1000,"reimburses":"taxi"},{"amount":5000,"categoryId":null},
            {"amount":2000,"reimburses":"dinner"},{"amount":1000,"reimburses":"taxi"},{"amount":0,"reimburses":"in"},{"amount":500,"reimburses":"gone"}]}"""))
        val r = Reimbursements.of(b, JSONObject(read.toString()).apply { getJSONArray("deposits").put("in") })
        val t = b.transaction("in")
        assertTrue(r.isReimbursement(t))
        // Only links to expenses the engine counts: one to an expense that's gone names nothing.
        assertEquals(listOf("taxi", "dinner"), r.paysBack(t))
        assertEquals(listOf("dinner"), r.paysBack(b.transaction("sam")))
        assertEquals(emptyList<String>(), r.paysBack(JSONObject("""{"id":"x","splits":[]}""")))
        assertFalse(r.isReimbursement(b.transaction("lunch")))
        // A deposit the engine doesn't count (its expense deleted, say) pays back nothing.
        assertEquals(emptyList<String>(), Reimbursements.of(b, JSONObject("""{"expenses":{},"deposits":[]}""")).paysBack(b.transaction("sam")))
    }

    @Test fun theRegisterIndexCarriesWhatCameBackForItsChips() = runTest {
        val b = budget()
        val index = RegisterIndex.build(b, Reimbursements.of(b, read))
        val entries = index.select(null, "", "newest").associateBy { it.id }
        assertEquals(Reimbursements.Back(12000, 4000, Reimbursements.State.Partial), entries.getValue("dinner").back)
        assertEquals(Reimbursements.State.Full, entries.getValue("taxi").back?.state)
        // Nothing back yet: no chip.
        assertNull(entries.getValue("lunch").back)
        assertTrue(entries.getValue("sam").reimbursement)
        assertTrue(entries.getValue("bank").reimbursement)
        assertFalse(entries.getValue("dinner").reimbursement)
        assertNull(entries.getValue("bank").back)
        // Before the engine's marks are read, none.
        assertFalse(RegisterIndex.build(b, previous = index).select(null, "", "newest").any { it.reimbursement || it.back != null })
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
