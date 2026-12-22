package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/**
 * Brief 02: account sections, budget membership, payment and loan eligibility and the first purchase
 * account are the engine's (accounts.rs `accountView`), as are opening balance signs (`balanceMode`)
 * and moves (`moveAccount`), all checked there against shared/fixtures/accounts.json. Here: the app
 * reads the engine's answer, as that fixture writes it, field for field.
 */
class AccountRulesTest {
    private val fixture = JSONObject(javaClass.classLoader!!.getResourceAsStream("accounts.json")!!.bufferedReader().use { it.readText() })

    private fun JSONArray.objects() = (0 until length()).map { getJSONObject(it) }
    private fun JSONArray.strings() = (0 until length()).map { getString(it) }

    /** The case's expected answer read as the app reads `accountView`, then checked against the same answer. */
    private fun readsTheAnswer(case: String) {
        val expected = fixture.getJSONObject(case).getJSONObject("expected")
        val view = AccountView.of(JSONObject(expected.toString()).put("types", JSONArray(engineTypes)))
        expected.getJSONArray("accounts").objects().forEach { want ->
            val seen = view[want.getString("id")] ?: error("${want.getString("id")} not read")
            val read = mapOf("accountType" to seen.type, "section" to seen.section, "onBudget" to seen.onBudget, "inNetWorth" to seen.inNetWorth,
                "paymentSource" to seen.paymentSource, "cardDestination" to seen.cardDestination, "purchaseEligible" to seen.purchaseEligible,
                "loanCapable" to seen.loanCapable, "balance" to seen.balance)
            read.forEach { (key, value) -> if (want.has(key)) assertEquals("$case ${seen.id} $key", want.get(key).toString(), value.toString()) }
        }
        expected.optJSONArray("sections")?.let { sections ->
            assertEquals(case, sections.objects().map { it.getString("section") to it.getJSONArray("accountIds").strings() }, view.sections)
        }
        assertEquals(case, if (expected.isNull("purchaseDefault")) null else expected.getString("purchaseDefault"), view.purchaseDefault)
    }

    @Test fun c01SectionsMembershipAndThePurchaseAccountAreReadAsTheEngineAnswers() = readsTheAnswer("c01")

    @Test fun x20AnImportedTrackingCardIsReadWithItsImportedType() {
        readsTheAnswer("x20")
        val view = AccountView.of(JSONObject(fixture.getJSONObject("x20").getJSONObject("expected").toString()).put("types", JSONArray(engineTypes)))
        // It's a credit card by its import, in Tracking, and not a loan.
        assertEquals("creditCard", view["trackedCard"]!!.type)
        assertEquals("tracking", view["trackedCard"]!!.section)
        assertFalse(view["trackedCard"]!!.loanCapable)
    }
}
