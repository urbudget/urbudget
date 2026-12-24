package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** How the months ahead stand, as the engine works it out, and the words a phone puts it in (PlanOutlook.kt); the iPhone's PlannerTests say the same. */
class PlanOutlookTest {
    @Before fun setup() {
        EnglishWords.install()
        AmountPrivacy.load(false)
        Money.configure(JSONObject().put("currency", "USD").put("dateFormat", "iso")
            .put("numberFormat", JSONObject().put("decimal", ".").put("group", ",").put("symbol", "before")))
    }

    @After fun resetFormat() { AmountPrivacy.load(false); Money.configure(JSONObject().put("currency", "SAR")) }

    /** The outlook with one month in it: March 2027, 3,300 of its 4,000 planned. */
    private fun plan(verdict: String, left: Long = 70_000, notes: String = "[]", shorts: String = "[]", of: String? = null): BudgetPlan {
        val at = of?.let { "\"$it\"" } ?: "null"
        return parsePlan(JSONObject("""{"currentMonth":"2026-12","months":[],"shortfalls":[],"usual":[],"targetVersions":{},
            "outlook":{"verdict":"$verdict","month":$at,"shorts":$shorts,"usual":{"planned":330000,"income":400000,"left":70000},
              "months":[{"month":"2027-03","verdict":"$verdict","planned":330000,"income":400000,"left":$left,"notes":$notes}]}}"""))
    }

    private fun say(plan: BudgetPlan, month: String? = null) = PlanSay.of(plan, month, "USD") { "Car insurance" }

    private val short = """[{"categoryId":"car","month":"2027-03","amount":94000,"from":"2027-01","perMonth":15700,"bill":{"date":"2027-03-14","amount":190000}}]"""

    @Test fun unchangedSentenceHasTheSameIdentityAcrossMonths() {
        val nothing = plan("nothing")
        assertEquals(say(nothing, "2027-03"), say(nothing, "2027-04"))
        assertNotEquals(say(nothing, "2027-03"), say(plan("noIncome"), "2027-03"))
    }

    @Test fun theOutlookReadsAsTheEngineWritesIt() {
        val look = plan("runsOut", of = "2027-03", shorts = short, notes = """[{"kind":"onward","categoryId":"car","amount":330000,"was":300000,"told":true,"payee":""},
            {"kind":"due","categoryId":"car","amount":1,"date":"2027-03-14","payee":"Insurer"},{"kind":"unheard of","amount":1},{"kind":"once","categoryId":null,"amount":5,"through":"2027-04"}]""").outlook
        assertEquals(PlanOutlook.Verdict.RunsOut, look.verdict)
        assertEquals("2027-03", look.month)
        assertEquals(PlanOutlook.Gap("car", "2027-03", 94_000, "2027-01", 15_700, PlanOutlook.Bill("2027-03-14", 190_000)), look.gaps.single())
        assertEquals(PlanOutlook.Usual(330_000, 400_000, 70_000), look.usual)
        assertEquals("one it doesn't know is left out", listOf(PlanOutlook.Note.Kind.Onward, PlanOutlook.Note.Kind.Due, PlanOutlook.Note.Kind.Once), look.month("2027-03")!!.notes.map { it.kind })
        assertTrue(look.month("2027-03")!!.notes[0].told)
        assertEquals("Insurer", look.month("2027-03")!!.notes[1].payee)
        assertNull("income is no category's", look.month("2027-03")!!.notes[2].categoryId)
        assertEquals("an engine from before it", PlanOutlook.None, parsePlan(JSONObject("""{"currentMonth":"2026-12","months":[]}""")).outlook)
    }

    @Test fun howTheMonthsStandIsSaidInASentence() {
        val runs = plan("short", shorts = short, of = "2027-03")
        assertEquals("Car insurance runs short in March", say(runs).title)
        assertEquals("Car insurance is $940 short", say(runs, "2027-03").title)
        assertEquals("Its $1,900 bill is due ${Money.dayMonth("2027-03-14")}. $157 more a month covers it.", say(runs).detail)
        assertEquals(PlanSay.Act.Cover(runs.outlook.gaps[0]), say(runs).act)
        val never = """[{"categoryId":"car","month":"2027-03","amount":94000,"from":"2027-01","perMonth":0}]"""
        assertNull("nothing even covers it, so there's nothing to press", say(plan("short", shorts = never)).act)

        assertEquals("Money runs out in March", say(plan("runsOut", of = "2027-03")).title)
        assertEquals("You're covered through March", say(plan("covered")).title)
        assertEquals("March goes over by $250.50", say(plan("over", left = -25_050), "2027-03").title)
        assertEquals(PlanSay.Act.Income, say(plan("noIncome")).act)
        assertEquals("March asks for $3,300", say(plan("noIncome"), "2027-03").title)
        assertEquals("Nothing is planned yet", say(plan("nothing")).title)
        assertEquals("Nothing out of the ordinary.", say(plan("covered"), "2027-03").detail)
        val notes = """[{"kind":"onward","categoryId":"car","amount":330000,"was":300000,"told":true,"payee":""},{"kind":"once","amount":100000,"told":false,"payee":""}]"""
        assertEquals("what begins that month comes before what goes on", "Income +$1,000, Car insurance $3,300", say(plan("covered", notes = notes), "2027-03").detail)
    }

    @Test fun whatDiffersSaysItsAmountOnceInAMonthsOwnList() {
        fun note(json: String) = plan("covered", notes = "[$json]").outlook.months[0].notes[0]
        val onward = note("""{"kind":"onward","categoryId":"car","amount":330000,"was":300000}""")
        assertEquals("$3,300.00", onward.value("USD"))
        assertEquals("From Mar 2027 on", onward.detail("2027-03", "USD", row = false))
        assertEquals("+$300.00 · From Mar 2027 on", onward.detail("2027-03", "USD", row = true))
        val snoozed = note("""{"kind":"snoozed","categoryId":"car","amount":0,"through":"2027-05"}""")
        assertEquals("Mar 2027 to May 2027", snoozed.detail("2027-03", "USD", row = false))
        assertEquals("Snoozed · Mar 2027 to May 2027", snoozed.detail("2027-03", "USD", row = true))
        assertNull("the amount is at the row's end, so there's nothing more", note("""{"kind":"short","categoryId":"car","amount":94000}""").detail("2027-03", "USD", row = false))
    }

    @Test fun roundAmountsAreShortInSentencesAndOverBars() {
        assertEquals("$4,050", Money.trimmed(405_000, "USD"))
        assertEquals("$4,050.50", Money.trimmed(405_050, "USD"))
        assertEquals("4,050", barLabel(405_049))
        assertEquals("-500", barLabel(-50_000))
        AmountPrivacy.load(true)
        assertTrue("an amount kept hidden is hidden there too", barLabel(405_049).none(Char::isDigit) && Money.trimmed(405_000, "USD").none(Char::isDigit))
    }
}
