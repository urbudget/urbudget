package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.io.File

/**
 * The setup walkthrough's answers, what the phone keeps of them, and what its steps say
 * (SetupModel.kt). What a budget holds and what it lacks are the engine's (setup.rs, setup/open.rs).
 */
class SetupModelTest {
    private val dollars = SetupFormat("USD", ".", ",", "before", "mdy")
    private val euros = SetupFormat("EUR", ",", ".", "after", "dmy")

    /** The budget open is in neither format: a draft's money never follows it. */
    @Before fun open() {
        EnglishWords.install()
        AmountPrivacy.load(false)
        Money.configure(JSONObject().put("currency", "SAR"))
    }
    @After fun reset() { AmountPrivacy.load(false); Money.configure(JSONObject().put("currency", "SAR")) }

    private fun draft(format: SetupFormat = dollars) = SetupDraft(name = " Home ", format = format,
        accounts = listOf(SetupAccount(" Checking ", "checking", "3200"), SetupAccount("Visa", "creditCard", "420"), SetupAccount("  ", "savings", "9")),
        leftOut = setOf("1.2"), added = listOf("", "Dog"), income = "5000",
        amounts = mapOf("0.0" to SetupAmount("1500"), "1.3" to SetupAmount("900", yearly = true), "+1" to SetupAmount("-40"), "1.0" to SetupAmount("x")))

    private fun JSONObject.list(key: String) = getJSONArray(key).let { list -> List(list.length()) { list.get(it).toString() } }

    /** Typed accounts always count; the categories and what they cost only once someone has been through the second step. */
    @Test fun answersHoldWhatWasAnsweredUpToAStep() {
        val early = draft().answers(2)
        assertEquals("Home", early.getString("name"))
        val accounts = early.records("accounts")
        assertEquals(listOf("Checking", "Visa"), accounts.map { it.getString("name") })
        // A card's balance is its size, with whether it's owed.
        assertEquals(listOf(320000L, 42000L), accounts.map { it.getLong("balance") })
        assertEquals(listOf("signed", "owed"), accounts.map { it.getString("balanceMode") })
        for (key in listOf("template", "leftOut", "added", "amounts", "expectedIncome")) assertFalse(key, early.has(key))
        val answers = draft().answers(3)
        assertEquals("everyday", answers.getString("template"))
        assertEquals(listOf("1.2"), answers.list("leftOut"))
        assertEquals(listOf("", "Dog"), answers.list("added"))
        assertEquals(500000L, answers.getLong("expectedIncome"))
        // One that doesn't read counts as blank; a minus means the same.
        assertEquals(listOf(Triple("+1", 4000L, "month"), Triple("0.0", 150000L, "month"), Triple("1.3", 90000L, "year")),
            answers.records("amounts").map { Triple(it.getString("category"), it.getLong("amount"), it.getString("period")) })
        assertFalse(draft().copy(income = "").answers(4).has("expectedIncome"))
        assertEquals("positive", SetupAccount("Visa", "creditCard", "5", positive = true).answer(dollars).getString("balanceMode"))
    }

    /** Amounts are typed and written in the draft's own format, whatever budget (or none) is open. */
    @Test fun amountsReadInTheDraftsFormat() {
        assertEquals(123450L, euros.cents("1.234,50"))
        assertEquals(123450L, dollars.cents("1,234.50"))
        assertNull(dollars.cents("  "))
        assertThrows(IllegalArgumentException::class.java) { dollars.cents("12.345") }
        assertEquals(0L, euros.loose("12,345x"))
        assertEquals("1234,50", euros.editable(123450))
        assertEquals("$1,234.50", dollars.exact(123450))
        // Figures typed here show, even while the open budget's are hidden.
        AmountPrivacy.load(true)
        assertEquals("$1,234.50", dollars.exact(123450))
        // A year's amount covers itself in twelve months.
        assertEquals(9L, SetupAmount("1", yearly = true).monthly(dollars))
        assertEquals(100L, SetupAmount("12", yearly = true).monthly(dollars))
    }

    /** A symbol left where the old currency puts it moves to where the new one does; one chosen stays. */
    @Test fun aNewCurrencyPlacesItsSymbol() {
        assertEquals("after", dollars.withCurrency("SAR").symbol)
        assertEquals("before", dollars.withCurrency("SAR").withCurrency("USD").symbol)
        assertEquals("none", dollars.copy(symbol = "none").withCurrency("SAR").symbol)
    }

    @Test fun aCardsMinusMeansOwed() {
        val card = SetupAccount("Visa", "creditCard", positive = true).typed(" −420.00")
        assertEquals("420.00" to false, card.balance to card.positive)
        assertEquals(-2000L, SetupAccount("Checking").typed("-20").answer(dollars).getLong("balance"))
    }

    private val templates = setupTemplates(listOf(
        JSONObject("""{"id":"everyday","name":"Everyday","groups":[{"name":"Bills","categories":["Rent","Phone"]},{"name":"Needs","categories":["Food","Car","Gifts"]}]}"""),
        JSONObject("""{"id":"empty","name":"Empty","groups":[]}""")))

    /** Another set has other categories in the same places: what was left out and typed goes with the old one, and what was added stays. */
    @Test fun choosingAnotherTemplateKeepsOnlyWhatWasAdded() {
        assertEquals(listOf("everyday"), templates.map { it.id })
        assertEquals(setOf("1.2"), draft().choose("everyday").leftOut)
        val other = draft().choose("student")
        assertEquals(emptySet<String>(), other.leftOut)
        assertEquals(setOf("+1"), other.amounts.keys)
        assertEquals(listOf(SetupCategory("0.0", "Rent", "Bills"), SetupCategory("0.1", "Phone", "Bills"), SetupCategory("1.0", "Food", "Needs"),
            SetupCategory("1.1", "Car", "Needs"), SetupCategory("+1", "Dog", "Other")), draft().categories(templates[0], "Other"))
    }

    @Test fun theDraftIsKeptAsTyped() {
        val typed = draft(euros).run { copy(step = 3, accounts = accounts.map { if (it.card) it.copy(positive = true) else it }) }
        val back = SetupDraft.parse(typed.text())!!
        assertEquals(typed.answers(4).toString(), back.answers(4).toString())
        assertEquals(3 to euros, back.step to back.format)
        assertEquals(typed.amounts, back.amounts)
        assertEquals(typed.accounts.map { listOf(it.name, it.type, it.balance, it.positive) }, back.accounts.map { listOf(it.name, it.type, it.balance, it.positive) })
        // One that lost parts is a new draft where they were.
        val partial = SetupDraft.parse("""{"currency":"USD","step":9,"accounts":[{"type":"boat"}],"amounts":[]}""")!!
        assertEquals(4, partial.step)
        assertEquals(listOf("checking"), partial.accounts.map { it.type })
        assertEquals("everyday" to dollars.copy(date = "iso"), partial.template to partial.format)
        assertEquals(1, SetupDraft.parse("""{"currency":"USD"}""")!!.accounts.size)
        for (none in listOf(null, "", "not json", "{}")) assertNull(SetupDraft.parse(none))
    }

    @Test fun aBudgetsMarkIsKeptAndSaysWhatItsCardShows() {
        val mark = SetupMark(card = false, assigned = true, keep = SetupRoute.Texts, ready = true)
        assertEquals(mark, SetupMark.parse(mark.text()))
        assertEquals(SetupMark(), SetupMark.parse(SetupMark().text()))
        for (none in listOf(null, "", "x", "{}")) assertNull(SetupMark.parse(none))
        // A way this version doesn't know is none.
        assertNull(SetupMark.parse("""{"card":true,"keep":"pigeon"}""")!!.keep)

        val left = SetupStatus(listOf(3, 5))
        assertNull(setupCardKind(null, SetupMark()))
        assertNull(setupCardKind(left, null))
        assertEquals(SetupCardKind.Steps(listOf(3, 5)), setupCardKind(left, SetupMark()))
        assertNull(setupCardKind(left, SetupMark(card = false)))
        assertEquals(SetupCardKind.Ready(SetupRoute.Bank), setupCardKind(left, SetupMark(keep = SetupRoute.Bank, ready = true)))
        assertNull(setupCardKind(SetupStatus(emptyList()), SetupMark()))
        // A sample or an import was set up somewhere else.
        assertNull(setupCardKind(SetupStatus(listOf(1), offered = false), SetupMark(keep = SetupRoute.Type, ready = true)))
    }

    /** The engine's answers about a budget (the fixture its own tests check), read as the app reads them and asked for as it asks. */
    @Test fun theStatusIsReadAsTheEngineSaysIt() {
        val file = JSONArray(File("../../shared/fixtures/setup-status.json").readText())
        val cases = List(file.length()) { file.getJSONObject(it) }.associate { it.getString("name") to it }
        fun status(name: String) = SetupStatus.parse(cases.getValue(name).getJSONObject("status"))
        assertEquals(SetupStatus(listOf(1, 2, 3, 5), offered = true, takeIn = true), status("Empty"))
        assertEquals(emptyList<Int>(), status("Finished").left)
        assertFalse(status("The sample").offered)
        assertFalse(status("In use").takeIn)
        val asked = setOf("unassigned", "assigned", "kept")
        cases.values.forEach { case -> assertTrue(asked.containsAll(case.getJSONObject("known").keys().asSequence().toSet())) }
        val params = SetupStatus.params(350000, SetupMark(assigned = true, keep = SetupRoute.File))
        assertEquals(asked, params.keys().asSequence().toSet())
        assertEquals(listOf(true, true), listOf(params.getBoolean("assigned"), params.getBoolean("kept")))
        assertEquals(listOf(false, false), SetupStatus.params(0, null).let { listOf(it.getBoolean("assigned"), it.getBoolean("kept")) })
    }

    // ---------- What the steps say ----------

    private fun shown(cents: Long) = "$${cents / 100}"
    private val List<PhrasePart>?.said get() = this?.joinToString("") { it.text }

    @Test fun whatTheMoneyComesTo() {
        val rows = draft().accounts
        val cash = SetupNotes.cash(null, rows, dollars)
        val cards = SetupNotes.cards(null, rows, dollars)
        // The one without a name isn't an account yet.
        assertEquals(320000L, cash)
        assertEquals(listOf(SetupNotes.Card("Visa", 42000)), cards)
        assertEquals("You have $3200 to plan with, and owe $420 on cards.", SetupNotes.accounts(cash, cards, ::shown).said)
        assertEquals("You have $3200 to plan with.", SetupNotes.accounts(cash, emptyList(), ::shown).said)
        assertEquals("Your month costs $1000, plus $420 owed on Visa. You have $3200.", SetupNotes.cost(100000, cash, cards, ::shown).said)
        assertEquals("Your month costs $1000, plus $840 owed on your cards. You have $3200.", SetupNotes.cost(100000, cash, cards + cards, ::shown).said)
        assertEquals("Your month costs $1000. You have $3200.", SetupNotes.cost(100000, cash, emptyList(), ::shown).said)
        // An open budget's own accounts count with what's typed; a card in credit owes nothing.
        val page = SetupPage(listOf(SetupPage.Account("a", "Cash", "cash", false, 5000), SetupPage.Account("b", "Amex", "creditCard", true, -700), SetupPage.Account("c", "Gold", "creditCard", true, 900)), emptyList(), 0)
        assertEquals(325000L, SetupNotes.cash(page, rows, dollars))
        assertEquals(listOf("Amex", "Visa"), SetupNotes.cards(page, rows, dollars).map { it.name })
    }

    @Test fun whyAStepCantGoOn() {
        assertEquals("Add one account with a name to go on.", SetupNotes.accountsProblem(listOf(SetupAccount()), 0, dollars))
        assertNull(SetupNotes.accountsProblem(listOf(SetupAccount()), 1, dollars))
        assertEquals("Give the account a name, or clear its balance.", SetupNotes.accountsProblem(listOf(SetupAccount(balance = "5")), 1, dollars))
        assertNotNull(SetupNotes.accountsProblem(listOf(SetupAccount("A", balance = "5.555")), 0, dollars))
        assertNull(SetupNotes.amountsProblem(listOf("", "12", "3.50"), dollars))
        assertNotNull(SetupNotes.amountsProblem(listOf("", "12 apples"), dollars))
    }

    @Test fun thePlanSaysTheMonthThenTheCards() {
        assertTrue(SetupPlan().month(false, ::shown).said!!.startsWith("There's nothing to assign yet."))
        assertEquals(SetupTone.Plain, SetupPlan().tone(false))
        var plan = SetupPlan(total = 10000)
        assertEquals("All of it has a job.", plan.month(false, ::shown).said)
        plan = plan.copy(left = 5000)
        assertEquals("$50 is left over. It stays in Unassigned for next month.", plan.month(false, ::shown).said)
        assertEquals(0L, plan.spared(true))
        plan = plan.copy(spare = "Emergency fund")
        assertEquals("$50 is left over. Put it in Emergency fund, or keep it for next month.", plan.month(false, ::shown).said)
        assertEquals("All of it has a job.", plan.month(true, ::shown).said)
        assertEquals(listOf(5000L, 0L), listOf(plan.spared(true), plan.spared(false)))
        assertEquals(SetupTone.Good, plan.tone(false))
        plan = plan.copy(short = 2000)
        assertTrue(plan.month(false, ::shown).said!!.startsWith("Your month costs $20 more than you have right now."))
        assertEquals(SetupTone.Warning, plan.tone(false))
        assertNull(plan.cards(::shown))

        var cards = SetupPlan(cards = 1, card = "Visa", toCards = 10000, owed = 42000, cardsShort = 32000)
        assertEquals("Everything this month is covered.", cards.month(false, ::shown).said)
        assertEquals("$100 of the $420 you owe on Visa is set aside; the other $320 waits for payday.", cards.cards(::shown).said)
        assertEquals("$100 of the $420 you owe on your cards is set aside; the other $320 waits for payday.", cards.copy(cards = 2, card = null).cards(::shown).said)
        cards = cards.copy(toCards = 0)
        assertEquals("The $420 you owe on Visa waits for payday.", cards.cards(::shown).said)
        assertEquals("The $420 you owe on your cards waits for payday.", cards.copy(cards = 2, card = null).cards(::shown).said)
        cards = cards.copy(cards = 2, card = null, toCards = 42000, cardsShort = 0)
        assertEquals("$420 is set aside to pay your cards.", cards.cards(::shown).said)
        assertEquals("$420 is set aside to pay your card.", cards.copy(cards = 1).cards(::shown).said)
    }

    /** Only the figures are bold, even one that reads like another part of the sentence. */
    @Test fun onlyFiguresAreBold() {
        val line = setupLine("12", "Visa 12") { "Visa 12: ${it[0]} of ${it[1]}." }
        assertEquals(listOf("Visa 12: ", "12", " of ", "Visa 12", "."), line.map { it.text })
        assertEquals(listOf(false, true, false, true, false), line.map { it.amount })
    }

    @Test fun thePageAndThePlanAreReadAsTheEngineWritesThem() {
        val page = SetupPage.parse(JSONObject("""{"accounts":[{"id":"a","name":"Visa","type":"creditCard","card":true,"balance":-500}],
            "groups":[{"name":"Bills","categories":[{"id":"r","name":"Rent","unused":true,"plain":true,"target":900},{"id":"g","name":"Trip","unused":false,"plain":false,"target":0}]}],"expectedIncome":70}"""))
        assertEquals(listOf(SetupCategory("r", "Rent", "Bills")), page.costed)
        assertEquals(listOf(true, false), page.categories.map { it.unused })
        assertEquals(70L, page.expectedIncome)
        val plan = SetupPlan.parse(JSONObject("""{"have":10,"total":7,"left":3,"short":0,"cards":2,"card":null,"toCards":1,"owed":1,"cardsShort":0,
            "spare":{"id":"e","name":"Emergency fund","assigned":0},"groups":[{"name":"Bills","amount":7,"categories":[{"id":"r","name":"Rent","amount":7}]}]}"""))
        assertNull(plan.card)
        assertEquals("Emergency fund", plan.spare)
        assertEquals(listOf(7L), plan.groups.single().categories.map { it.amount })
        assertNull(SetupPlan.parse(JSONObject("""{"spare":null}""")).spare)
    }
}
