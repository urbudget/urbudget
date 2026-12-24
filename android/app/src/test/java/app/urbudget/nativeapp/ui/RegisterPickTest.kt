package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.RegisterIndex
import app.urbudget.nativeapp.search.RegisterReads
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Which receipts a register lists (Request 57): whatever is chosen, search's focused receipt
 * included, membership is the shared matcher's; the register's own index only lists the whole
 * register on its account, in order. Synthetic budget.
 */
class RegisterPickTest {
    private val budget = JSONObject("""{"accounts":[{"id":"cash","name":"Checking"},{"id":"savings","name":"Savings"}],"categories":[],"transactions":[
        {"id":"a","date":"2026-12-01","accountId":"cash","amount":-1000,"payee":"Maple Market","memo":"apples","status":"cleared","splits":[]},
        {"id":"b","date":"2026-12-02","accountId":"cash","amount":-2000,"payee":"Corner Cafe","memo":"","status":"cleared","splits":[
            {"amount":-1500,"memo":"coffee"},{"amount":-500,"memo":"apples"}]},
        {"id":"c","date":"2026-12-03","accountId":"savings","amount":3000,"payee":"Interest","memo":"","status":"cleared","splits":[]}]}""")
    private fun matches(members: Set<String>, lines: Map<String, List<Int>> = emptyMap()) =
        RegisterReads.Matches("h1", "r1", members.size, 0, members, lines, emptySet(), emptyMap())

    @Test fun theWarmRegisterAndTheDefaultTabUseOneKeyButMatchesAndFocusStayDistinct() {
        val filter = RegisterIndex.Filter()
        val warm = registerKeys(budget, filter)
        val local = RegisterAsk(revision = "r1", budgetKey = "b")
        assertEquals(warm, registerKeys(budget, filter, local))
        assertTrue(warm != registerKeys(budget, filter, local.copy(focus = "a")))
        assertTrue(warm != registerKeys(budget, filter, local.copy(ids = emptySet())))
        val matching = local.copy(query = "{}")
        assertTrue(registerKeys(budget, filter, matching) != registerKeys(budget, filter, matching.copy(revision = "r2")))
    }

    @Test fun exportUsesEveryMatchWithoutASelectionAndSkipsTheScanForTheWholeRegister() {
        val all = RegisterIndex.Filter()
        assertTrue(!exportRequest("", all, false) { error("unneeded scan") }.has("ids"))
        val filtered = exportRequest("", all.copy(search = "tea"), false) { listOf("a", "b") }
        assertEquals(listOf("a", "b"), filtered.getJSONArray("ids").let { listOf(it.getString(0), it.getString(1)) })
        assertEquals(0, exportRequest("", all, true) { emptyList() }.getJSONArray("ids").length())
    }

    @Test fun aSearchChosenOnSearchsFocusedReceiptIsTheMatchersMembership() = runTest {
        val index = RegisterIndex.build(budget)
        val asked = mutableListOf<String>()
        // Search opened the register on receipt b; "apples" then typed there: the matcher's answer (a, and b's second line).
        val query = """{"terms":[],"text":"apples"}"""
        val typed = registerPick(index, RegisterIndex.Filter(search = "apples"), RegisterAsk(query = query, focus = "b", lineKeys = listOf("b:1"))) {
            asked += it; matches(setOf("a"), mapOf("a" to listOf(0)))
        }
        assertEquals(listOf(query), asked)
        assertTrue(typed.matcher)
        assertEquals(listOf("a"), typed.entries.map { it.id })
        assertEquals(mapOf("a" to listOf(0)), typed.lines)
        // On the Checking register, with the matcher's members on both sides: Checking's only, in the register's order.
        val onChecking = registerPick(index, RegisterIndex.Filter(account = "cash", search = "x", order = "oldest"), RegisterAsk(query = query, focus = "a")) {
            matches(setOf("a", "b", "c"))
        }
        assertEquals(listOf("a", "b"), onChecking.entries.map { it.id })
    }

    @Test fun withNothingChosenTheFocusedReceiptIsShownInTheWholeRegister() = runTest {
        val index = RegisterIndex.build(budget)
        val pick = registerPick(index, RegisterIndex.Filter(), RegisterAsk(focus = "b", lineKeys = listOf("b:1"))) { error("nothing chosen: the matcher isn't asked") }
        assertEquals(listOf("c", "b", "a"), pick.entries.map { it.id })
        assertEquals(mapOf("b" to listOf(1)), pick.lines)
        // Gone, or not on this account's side: the missing state, never another row, whatever is chosen.
        assertTrue(registerPick(index, RegisterIndex.Filter(), RegisterAsk(focus = "gone")) { error("not asked") }.missing)
        assertTrue(registerPick(index, RegisterIndex.Filter(account = "savings", search = "apples"), RegisterAsk(query = "{}", focus = "a")) { error("not asked") }.missing)
    }

    @Test fun withNothingChosenEveryRowShowsAndTheMatchersErrorIsThePages() = runTest {
        val index = RegisterIndex.build(budget)
        assertEquals(listOf("b", "a"), registerPick(index, RegisterIndex.Filter(account = "cash"), RegisterAsk()) { error("not asked") }.entries.map { it.id })
        assertTrue(registerPick(index, RegisterIndex.Filter(invalidAmount = true), RegisterAsk()) { error("not asked") }.entries.isEmpty())
        val failure = runCatching { registerPick(index, RegisterIndex.Filter(search = "apples"), RegisterAsk(query = "{}")) { error("The matcher failed") } }.exceptionOrNull()
        assertEquals("The matcher failed", failure?.message)
    }

    @Test fun searchsIdsNarrowTheMatchersMembers() = runTest {
        val index = RegisterIndex.build(budget)
        val pick = registerPick(index, RegisterIndex.Filter(search = "apples"), RegisterAsk(query = """{"terms":[],"text":"apples"}""", ids = setOf("b", "c"))) {
            matches(setOf("a", "b"))
        }
        assertEquals(listOf("b"), pick.entries.map { it.id })
        assertTrue(registerPick(index, RegisterIndex.Filter(), RegisterAsk(ids = emptySet(), empty = true)) { error("not asked") }.entries.isEmpty())
    }
}
