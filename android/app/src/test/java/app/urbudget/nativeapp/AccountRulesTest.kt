package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/**
 * Brief 02: account sections, budget membership, payment and loan eligibility, opening balance
 * signs, moves within a section and the first purchase account, checked against the cases in
 * shared/fixtures/accounts.json that the engine (accounts.rs), the desktop and the iPhone check too.
 */
class AccountRulesTest {
    private val fixture = JSONObject(javaClass.classLoader!!.getResourceAsStream("accounts.json")!!.bufferedReader().use { it.readText() })

    private fun JSONArray.objects() = (0 until length()).map { getJSONObject(it) }
    private fun JSONArray.strings() = (0 until length()).map { getString(it) }
    private fun budget(case: String) = fixture.getJSONObject(case).getJSONObject("budget")
    /** The fixture's move and purchase cases' accounts: an id, a kind, archived, and onBudget when false. */
    private fun accounts(rows: JSONArray) = rows.objects().map { JSONObject(it.toString()).put("name", it.getString("id")).put("openingBalance", 0) }

    /** One account as every client projects it (accounts.rs AccountView), balances being opening balances here. */
    private fun projection(budget: JSONObject, account: JSONObject): JSONObject {
        val balance = account.optLong("openingBalance")
        val loans = budget.records("loans").map { it.optString("accountId") }.toSet()
        val payments = AccountTypes.paymentAccounts(budget)
        return JSONObject().put("id", account.getString("id")).put("accountType", AccountTypes.infer(account, balance))
            .put("section", AccountTypes.section(account)).put("onBudget", AccountTypes.onBudget(account)).put("inNetWorth", AccountTypes.inNetWorth(account))
            .put("paymentSource", AccountTypes.paymentSource(account)).put("cardDestination", AccountTypes.cardDestination(account, payments))
            .put("purchaseEligible", AccountTypes.purchaseEligible(account)).put("loanCapable", AccountTypes.hasLoan(account, balance, loans))
            .put("balance", balance)
    }

    private fun assertSame(expected: JSONObject, seen: JSONObject) =
        expected.keys().forEach { key -> assertEquals("${expected.getString("id")} $key", expected.get(key).toString(), seen.get(key).toString()) }

    @Test fun c01SectionsMembershipAndTotalsMatchTheSharedFixture() {
        val b = budget("c01")
        val expected = fixture.getJSONObject("c01").getJSONObject("expected")
        val all = b.records("accounts")
        expected.getJSONArray("accounts").objects().zip(all).forEach { (want, account) -> assertSame(want, projection(b, account)) }
        // Cash, Credit, Tracking, Closed: each in the saved order, its total the balances counted in net worth.
        val sections = listOf("cash", "credit", "tracking", "closed").mapNotNull { key ->
            val rows = all.filter { AccountTypes.section(it) == key }
            if (rows.isEmpty()) null else Triple(key, rows.sumOf { if (AccountTypes.inNetWorth(it)) it.optLong("openingBalance") else 0L }, rows.map { it.getString("id") })
        }
        assertEquals(expected.getJSONArray("sections").objects().map { Triple(it.getString("section"), it.getLong("total"), it.getJSONArray("accountIds").strings()) }, sections)
        assertEquals(expected.getLong("includedTotal"), sections.sumOf { it.second })
        assertEquals(expected.getString("purchaseDefault"), AccountTypes.purchaseAccount(all))
        val cards = expected.getJSONObject("cardSources")
        cards.keys().forEach { card ->
            assertEquals(card, cards.getJSONArray(card).strings(), AccountTypes.paymentSources(b, all.first { it.getString("id") == card }).map { it.getString("id") })
        }
    }

    @Test fun x20AnImportedTrackingCardKeepsItsTypeAndHasNoLoanDetails() {
        val b = budget("x20")
        val expected = fixture.getJSONObject("x20").getJSONObject("expected")
        val all = b.records("accounts")
        expected.getJSONArray("accounts").objects().forEach { want -> assertSame(want, projection(b, all.first { it.getString("id") == want.getString("id") })) }
        assertEquals(expected.getString("purchaseDefault"), AccountTypes.purchaseAccount(all))
        // After a fresh start the engine has written the imported type down and dropped the source.
        val card = JSONObject(all.first { it.getString("id") == "trackedCard" }.toString()).apply { remove("source"); put("accountType", "creditCard") }
        assertEquals("creditCard", AccountTypes.infer(card, -40000))
        assertFalse(AccountTypes.hasLoan(card, -40000, emptySet()))
        // The account form keeps it a tracking account, and a rename sends no type.
        assertEquals("tracking", AccountTypes.kindFor(AccountTypes.forEditing(card, -40000)))
        // Saved terms stay reachable.
        assertTrue(AccountTypes.hasLoan(card, -40000, setOf("trackedCard")))
    }

    @Test fun c02TheSignedOpeningMatchesTheEngineForTheSharedCases() {
        fixture.getJSONArray("c02").objects().filter { it.getString("route") == "create" && !it.isNull("mode") }.forEach { case ->
            assertEquals(case.toString(), case.getLong("expected"), AccountTypes.signedOpening(case.getLong("balance"), case.getString("mode")))
        }
        assertEquals(0L, AccountTypes.signedOpening(0, "owed"))
    }

    @Test fun c03OnlyOpenBudgetCashPaysAnOpenBudgetCardWithItsPaymentCategory() {
        val b = budget("x20")
        val all = b.records("accounts")
        val visa = all.first { it.getString("id") == "visa" }
        // Joint checking is cash but outside the budget; savings is the only source.
        assertEquals(listOf("savings"), AccountTypes.paymentSources(b, visa).map { it.getString("id") })
        // A tracked card takes no payment here, nor a card without its payment category, nor a closed one.
        assertTrue(AccountTypes.paymentSources(b, all.first { it.getString("id") == "trackedCard" }).isEmpty())
        val orphan = JSONObject(b.toString()).put("categories", JSONArray())
        assertTrue(AccountTypes.paymentSources(orphan, visa).isEmpty())
        assertTrue(AccountTypes.paymentSources(b, JSONObject(visa.toString()).put("archived", true)).isEmpty())
    }

    @Test fun c04MovesStayWithinASectionAndKeepEveryOtherPlace() {
        fixture.getJSONArray("c04").objects().forEach { case ->
            val move = case.getJSONObject("move")
            val shown = move.optJSONArray("expectedSection")?.strings()
            val moved = AccountTypes.moveWithinSection(accounts(case.getJSONArray("accounts")), move.getString("id"), move.getString("neighbour"), move.getBoolean("after"), shown)
            val expected = if (case.isNull("expected")) null else case.getJSONArray("expected").strings()
            assertEquals(case.getString("name"), expected, moved?.map { it.getString("id") })
        }
    }

    @Test fun b05AnOrdinaryPurchaseStartsInTheFirstBudgetAccountCashThenCredit() {
        fixture.getJSONArray("b05").objects().forEach { case ->
            val context = case.optJSONObject("context") ?: JSONObject()
            val chosen = AccountTypes.purchaseAccount(accounts(case.getJSONArray("accounts")), existing = context.optString("existing"), draft = context.optString("draft"),
                scope = context.optString("scope"), previous = context.optString("previous"))
            assertEquals(case.getString("name"), if (case.isNull("expected")) null else case.getString("expected"), chosen)
        }
    }

    @Test fun c06OnlyATrackedDebtOffersNewLoanDetails() {
        val trackedCard = JSONObject("""{"id":"t","kind":"tracking","openingBalance":-2000,"source":{"type":"creditCard"}}""")
        val loc = JSONObject("""{"id":"l","kind":"tracking","openingBalance":-2000,"accountType":"lineOfCredit"}""")
        val mortgage = JSONObject("""{"id":"m","kind":"tracking","openingBalance":-2000,"accountType":"mortgage"}""")
        val iou = JSONObject("""{"id":"i","kind":"tracking","openingBalance":-2000}""")
        assertFalse(AccountTypes.hasLoan(trackedCard, -2000, emptySet()))
        assertFalse(AccountTypes.hasLoan(loc, -2000, emptySet()))
        assertTrue(AccountTypes.hasLoan(mortgage, -2000, emptySet()))
        // An untyped tracking account read as a debt by its balance: Other debt, a loan type.
        assertTrue(AccountTypes.hasLoan(iou, -2000, emptySet()))
        assertFalse(AccountTypes.hasLoan(iou, 2000, emptySet()))
    }
}
