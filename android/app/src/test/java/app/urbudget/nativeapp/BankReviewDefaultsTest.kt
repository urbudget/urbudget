package app.urbudget.nativeapp

import kotlinx.coroutines.test.runTest
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test

class BankReviewDefaultsTest {
    @Before fun english() = EnglishWords.install()
    @Before fun resetFormat() { Money.configure(JSONObject().put("currency", "SAR")) }

    @Test fun defaultsFollowTheDesktop() {
        // The engine's suggestion, a match only to a candidate the row still has.
        assertEquals("match:a", defaultBankChoice(duplicate = false, possibleDuplicate = false, candidates = listOf("a"), suggestedAction = "match", suggestedMatch = "a"))
        assertEquals("review", defaultBankChoice(duplicate = false, possibleDuplicate = false, candidates = listOf("a"), suggestedAction = "match", suggestedMatch = "b"))
        assertEquals("review", defaultBankChoice(duplicate = false, possibleDuplicate = false, candidates = listOf("a"), suggestedAction = "review"))
        assertEquals("new", defaultBankChoice(duplicate = false, possibleDuplicate = false, candidates = emptyList(), suggestedAction = "new"))
        assertEquals("skip", defaultBankChoice(duplicate = true, possibleDuplicate = false, candidates = emptyList(), suggestedAction = "skip"))
        // A row without one (an older engine's) is never matched on its amount alone.
        assertEquals("skip", defaultBankChoice(duplicate = true, possibleDuplicate = true, candidates = listOf("a")))
        assertEquals("review", defaultBankChoice(duplicate = false, possibleDuplicate = true, candidates = emptyList()))
        assertEquals("new", defaultBankChoice(duplicate = false, possibleDuplicate = false, candidates = emptyList()))
        assertEquals("review", defaultBankChoice(duplicate = false, possibleDuplicate = false, candidates = listOf("a")))
        assertEquals("review", defaultBankChoice(duplicate = false, possibleDuplicate = false, candidates = listOf("a", "b")))
    }

    @Test fun aRowWaitingForAChoiceSaysWhyAndASuggestedMatchSaysWhatBacksIt() {
        assertEquals("Same amount, days apart: choose the matching transaction, or add it as new", Words[bankWaitingText("dateGap", false)])
        assertEquals(R.string.bank_may_be_imported, bankWaitingText("noMerchantEvidence", true))
        assertEquals(R.string.bank_choose_matching, bankWaitingText("", false))
        assertEquals("Suggested: same payee", Words[bankSuggestedBecause("sameMerchant")!!])
        assertNull(bankSuggestedBecause("transferSure"))
    }

    /** Two same-day rows of one amount share a pool: each is judged on its own, and only the one the engine has evidence for is matched. */
    @Test fun rowsSharingAPoolAreEachJudgedOnTheirOwnAndAChoiceGoesBackWithoutTheSuggestion() = runTest {
        val budget = JSONObject("""{"currency":"SAR","transactions":[{"id":"bill","date":"2026-12-01","payee":"Electricity Co","amount":-9000}]}""")
        val pool = JSONArray().put(JSONObject("""{"candidates":["bill"],"previouslyMatchedCandidates":[],"candidateDetails":[]}"""))
        val rows = listOf(
            JSONObject("""{"id":"a","date":"2026-12-01","payee":"ELECTRICITY CO","amount":-9000,"candidateSet":0,"suggestedAction":"match","suggestedMatchId":"bill","matchReason":"sameMerchant"}"""),
            JSONObject("""{"id":"b","date":"2026-12-01","payee":"CORNER MARKET","amount":-9000,"candidateSet":0,"suggestedAction":"review","matchReason":"noMerchantEvidence"}"""),
        )
        val prepared = prepareBankReview(rows, budget, false, pool)
        assertEquals(listOf("match:bill", "review"), prepared.map { it.initial })
        assertEquals(listOf("sameMerchant", "noMerchantEvidence"), prepared.map { it.reason })
        assertTrue(prepared[1].options.any { it.first == "match:bill" })
        assertEquals(1 to 1, bankReviewCounts(prepared, emptyMap()))
        // Left to the review, the match goes with its suggestion; the person's own choice goes without one.
        val sent = bankReviewChoices(prepared, mapOf(1 to "new"), false)
        assertEquals(listOf("match", ""), (0..1).map { sent.getJSONObject(it).getJSONObject("row").getString("suggestedAction") })
        assertEquals(listOf("match", "new"), (0..1).map { sent.getJSONObject(it).getString("action") })
    }

    @Test fun aSingleCleanMatchIsImportedAndClearedByDefault() = runTest {
        val budget = JSONObject("""{"currency":"SAR","transactions":[{"id":"t1","date":"2026-10-01","payee":"Shop","memo":"Weekly","amount":-500,"splits":[{"amount":-500,"memo":""}]}]}""")
        val rows = listOf(JSONObject("""{"id":"bank-1","date":"2026-10-02","payee":"SHOP 123","rename":"Shop","memo":"Card","amount":-500,"candidates":["t1"],
            "suggestedAction":"match","suggestedMatchId":"t1","matchReason":"payeeRule"}"""))
        val prepared = prepareBankReview(rows, budget, true)
        val row = prepared.single()
        assertEquals("match:t1", row.initial)
        assertEquals("Shop", row.payee)
        assertEquals("SHOP 123", row.bankText)
        assertEquals("2026-10-02 · Card", row.detail)
        assertEquals("-5.00\u00A0SAR", row.amountText)
        assertTrue(row.options.contains("match:t1" to "Match: 2026-10-01 · Shop · Weekly"))
        assertEquals("review", row.options.first().first)
        val choice = bankReviewChoices(prepared, emptyMap(), true).getJSONObject(0)
        assertEquals("match", choice.getString("action"))
        assertEquals("t1", choice.getString("matchId"))
        assertEquals("match", choice.getJSONObject("row").getString("suggestedAction"))
        assertEquals(1 to 0, bankReviewCounts(prepared, emptyMap()))
    }

    @Test fun undecidedRowsBlockTheImportAndAreNeverSentAsImports() = runTest {
        val budget = JSONObject("""{"transactions":[{"id":"a","date":"2026-10-01","payee":"A","splits":[{"memo":"first"},{"memo":"second part"}]},{"id":"b","date":"2026-10-01","payee":"B"}]}""")
        val rows = listOf(
            JSONObject("""{"id":"1","amount":-1,"candidates":["a:leg:1","b"],"candidateDetails":[{"id":"a:leg:1","transactionId":"a","splitIndex":1}]}"""),
            JSONObject("""{"id":"2","amount":-1,"possibleDuplicate":true,"idless":true,"candidates":[]}"""),
            JSONObject("""{"id":"3","amount":-1,"candidates":["b"],"previouslyMatchedCandidates":["b"]}"""),
            JSONObject("""{"id":"4","amount":-1,"duplicate":true,"candidates":["b"]}"""))
        val prepared = prepareBankReview(rows, budget, false)
        assertEquals(listOf("review", "review", "review", "skip"), prepared.map { it.initial })
        assertTrue(prepared[0].options.contains("match:a:leg:1" to "Match: 2026-10-01 · A · Split 2 · second part"))
        assertEquals("May already be imported — choose", prepared[1].options.first().second)
        assertTrue(prepared[2].options.contains("match:b" to "Match: 2026-10-01 · B · Previously imported"))
        // Bank sync can't add an already-imported row again, or match it.
        assertTrue(prepared[3].locked)
        assertTrue(prepared[3].options.isEmpty())
        assertEquals("skip", prepared[3].decision("new"))
        assertEquals(0 to 3, bankReviewCounts(prepared, emptyMap()))
        val choices = bankReviewChoices(prepared, emptyMap(), false)
        assertEquals(listOf("skip", "skip", "skip", "skip"), (0 until choices.length()).map { choices.getJSONObject(it).getString("action") })
        val decided = mapOf(0 to "match:a:leg:1", 1 to "new", 2 to "match:b")
        assertEquals(3 to 0, bankReviewCounts(prepared, decided))
        val sent = bankReviewChoices(prepared, decided, false)
        assertEquals(listOf("match", "new", "match", "skip"), (0 until sent.length()).map { sent.getJSONObject(it).getString("action") })
        assertEquals(JSONArray().put("b").toString(), sent.getJSONObject(2).getJSONObject("row").getJSONArray("previouslyMatchedCandidates").toString())
    }

    @Test fun fileImportsCanAddAnIdlessDuplicateSeparately() = runTest {
        val prepared = prepareBankReview(listOf(JSONObject("""{"id":"1","amount":-1,"duplicate":true,"idless":true,"candidates":["x"]}""")), JSONObject(), true)
        val row = prepared.single()
        assertFalse(row.locked)
        assertEquals(listOf("skip", "new"), row.options.map { it.first })
        assertEquals("skip", row.initial)
        assertEquals(1 to 0, bankReviewCounts(prepared, mapOf(0 to "new")))
    }

    @Test fun summaryCountsDuplicatesRenamesAndAllIncomingFiles() = runTest {
        val rows = listOf(
            JSONObject("""{"id":"1","amount":100,"duplicate":true,"rename":"Pay","payee":"PAYROLL"}"""),
            JSONObject("""{"id":"2","amount":100,"rename":"Pay","payee":"PAYROLL"}"""),
            JSONObject("""{"id":"3","amount":100,"rename":"Same","payee":"Same"}"""),
            JSONObject("""{"id":"4","amount":100,"idless":true,"possibleDuplicate":true}"""))
        val summary = summarizeBankReview(prepareBankReview(rows, JSONObject(), true))
        assertEquals(BankReviewSummary(rows = 4, duplicates = 1, renamed = 1, idless = true, allIn = true), summary)
    }

    /** Brief 04 wave 3 (Requests 36, 44): a lender's row on a planned loan's account says which installment's statement it is. */
    @Test fun aLendersChargeSaysWhichInstallmentItIsTheStatementFor() = runTest {
        val charge = """{"dueDate":"2027-01-20","interest":6000,"replaces":["loan-charge:x"],"estimated":6000}"""
        val rows = listOf(JSONObject("""{"id":"1","date":"2027-01-21","payee":"INTEREST","amount":-6000,"statementCharge":$charge}"""),
            JSONObject("""{"id":"2","date":"2027-01-21","payee":"INTEREST","amount":-6000,"duplicate":true,"statementCharge":$charge}"""))
        val prepared = prepareBankReview(rows, JSONObject().put("currency", "USD"), false)
        val text = prepared[0].statement!!
        assertTrue(text, text.startsWith("The lender's charge for the installment due ") && text.contains(" · replaces the estimate of ") && text.contains("60"))
        assertNull(prepared[1].statement)
        assertFalse(statementChargeText(JSONObject("""{"dueDate":"2027-01-20","interest":6010,"replaces":[],"estimated":0}"""), "USD").contains("·"))
    }

    /** Brief 04 wave 3 (Requests 36, 44): a schedule's unentered occurrence is offered after adding plainly, never chosen. */
    @Test fun aScheduleOccurrenceIsOfferedButNeverChosenForThePerson() = runTest {
        val link = """{"scheduleId":"rent","scheduledDate":"2027-01-05","payee":"Rent"}"""
        val rows = listOf(JSONObject("""{"id":"1","date":"2027-01-06","payee":"ACME","amount":-9000,"candidates":[],"suggestedAction":"new","matchReason":"noCandidates","scheduleLink":$link}"""))
        val prepared = prepareBankReview(rows, JSONObject().put("currency", "USD"), false)
        val row = prepared.single()
        val at = row.options.indexOfFirst { it.first == "new" }
        assertEquals("schedule", row.options[at + 1].first)
        assertTrue(row.options[at + 1].second, row.options[at + 1].second.startsWith("Add as the scheduled Rent due "))
        assertEquals("new", row.initial)
        val sent = bankReviewChoices(prepared, mapOf(0 to "schedule"), false).getJSONObject(0)
        assertEquals("schedule", sent.getString("action"))
        assertEquals("rent", sent.getJSONObject("row").getJSONObject("scheduleLink").getString("scheduleId"))
        // Offered no more: the choice falls back to the row's own.
        val unlinked = prepareBankReview(listOf(JSONObject(rows[0].toString()).apply { remove("scheduleLink") }), JSONObject(), false).single()
        assertEquals("new", unlinked.decision("schedule"))
    }
}
