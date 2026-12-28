package app.urbudget.nativeapp.ui

import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasAnyDescendant
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasScrollToNodeAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isEnabled
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextReplacement
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.EditSession
import app.urbudget.nativeapp.MainActivity
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.NativePreferences
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.requireEmulator
import app.urbudget.nativeapp.settle
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.time.LocalDate
import java.time.YearMonth

/**
 * Savings accounts and certificates in the real app, tapped as a person taps them: a certificate
 * whose day has come settled from its account's card and taken back by one Undo, a renewal switched
 * between its two ways with what was typed kept, an account asked for its rate, and the report.
 */
@RunWith(AndroidJUnit4::class)
class DepositsAppUiTest {
    @get:Rule val compose = createEmptyComposeRule()
    private lateinit var session: EditSession
    private lateinit var preferences: NativePreferences
    private var scenario: ActivityScenario<MainActivity>? = null
    private lateinit var vm: BudgetViewModel

    @Before fun setup() {
        requireEmulator()
        session = EditSession()
        preferences = NativePreferences(session.context)
        preferences.automaticSync = false
        preferences.automaticSchedules = false
        preferences.startPage = "budget"
        session.make(depositsBudget(LocalDate.now()))
    }

    @After fun clean() {
        try {
            scenario?.close()
        } finally {
            preferences.automaticSync = true
            preferences.automaticSchedules = true
            session.close()
        }
    }

    private fun launch() {
        scenario = ActivityScenario.launch(MainActivity::class.java)
        scenario!!.onActivity { vm = ViewModelProvider(it)[BudgetViewModel::class.java] }
        compose.waitUntil(30_000) { vm.state.value.budget != null }
        vm.settle()
        compose.waitForIdle()
    }

    private fun words(id: Int, vararg args: Any): String {
        var text = ""
        scenario!!.onActivity { text = it.getString(id, *args) }
        return text
    }

    private fun waitFor(matcher: SemanticsMatcher) = compose.waitUntil(20_000) { compose.onAllNodes(matcher).fetchSemanticsNodes().isNotEmpty() }

    /** Presses the one of these on screen, scrolling to it where it's further down. */
    private fun press(matcher: SemanticsMatcher) {
        val button = matcher and hasClickAction() and isEnabled()
        waitFor(button)
        val all = compose.onAllNodes(button)
        val seen = all.fetchSemanticsNodes().indices.lastOrNull { runCatching { all[it].assertIsDisplayed() }.isSuccess }
        val node = if (seen != null) all[seen] else all.onLast()
        // A sliver counts as displayed. Scroll both lazy lists and regular
        // forms (the keyboard can move the payout switch off screen).
        if (hasAnyAncestor(hasScrollAction()).matches(node.fetchSemanticsNode())) node.performScrollTo()
        node.assertIsDisplayed().performClick()
        compose.waitForIdle()
    }

    /** Scrolls the list on screen until it shows this. */
    private fun reach(matcher: SemanticsMatcher) {
        compose.waitUntil(20_000) {
            compose.onAllNodes(matcher).fetchSemanticsNodes().isNotEmpty() || run {
                val lists = compose.onAllNodes(hasScrollToNodeAction())
                lists.fetchSemanticsNodes().indices.any { runCatching { lists[it].performScrollToNode(matcher) }.isSuccess }
            }
        }
    }

    private fun openAccount(name: String) {
        press(hasText(words(R.string.tab_accounts)))
        press(hasText(Money.own(name)))
    }

    private fun certificate(reference: String) = vm.state.value.budget!!.rows("termDeposits").first { it.text("reference") == reference }
    private fun closed(reference: String) = certificate(reference).text("closed")

    @Test fun aDueCertificateIsSettledFromItsCardAndUndoTakesItBack() {
        launch()
        openAccount("First National")
        // Its day came five days ago, and cashing out was the plan.
        press(hasText(words(R.string.deposit_cash_out)))
        waitFor(hasText("${words(R.string.deposit_cash_out)} 1170", substring = true))
        press(hasText(words(R.string.common_save)))
        compose.waitUntil(20_000) { vm.settle(); closed("1170").isNotEmpty() }
        // Its 5,000.00 and the 200.00 it was expected to pay, all of it into checking.
        val came = vm.state.value.budget!!.rows("transactions").filter { it.text("accountId") in setOf("checking", "first") }
        assertEquals("$came", listOf("checking" to 520_000L), came.map { it.text("accountId") to it.optLong("amount") })
        vm.undo()
        vm.settle()
        compose.waitUntil(20_000) { closed("1170").isEmpty() }
    }

    @Test fun aRenewalKeepsWhatWasTypedWhenItsProfitIsPaidOut() {
        launch()
        openAccount("First National")
        press(hasText(words(R.string.deposit_certificates)))
        // The engine supplies a localized certificate title. Match the
        // reference in the action label in both LTR and RTL layouts.
        val actions = hasContentDescription("0093", substring = true) and hasClickAction()
        reach(actions)
        // Check the viewport itself before any corrective scrolling. Padding at
        // the end of the list alone leaves middle rows underneath the dock.
        val dock = compose.onAllNodes(hasTestTag("tab-dock")).fetchSemanticsNodes().singleOrNull()
        if (dock != null) {
            val list = compose.onAllNodes(hasScrollToNodeAction() and hasAnyDescendant(actions)).onFirst()
            val bottom = list.fetchSemanticsNode().boundsInRoot.bottom
            assertTrue("List ends at $bottom, dock begins at ${dock.boundsInRoot.top}", bottom <= dock.boundsInRoot.top)
        }
        press(actions)
        press(hasText(words(R.string.deposit_renew)))
        val reference = hasSetTextAction() and hasText("0093", substring = true)
        waitFor(reference)
        compose.onAllNodes(reference).onFirst().performScrollTo().performTextReplacement("0094")
        press(hasText(words(R.string.deposit_pay_the_profit_out)))
        waitFor(hasSetTextAction() and hasText("0094", substring = true))
        press(hasText(words(R.string.deposit_keep_the_profit_in)))
        waitFor(hasSetTextAction() and hasText("0094", substring = true))
    }

    @Test fun aSavingsAccountWithNoRateAsksForIt() {
        launch()
        openAccount("House fund")
        waitFor(hasText(words(R.string.deposit_how_much_does_this_account_earn)))
        press(hasText(words(R.string.deposit_add_interest_rate)))
        waitFor(hasText(words(R.string.deposit_interest_settings)))
        val rate = hasSetTextAction() and hasText("%", substring = true)
        waitFor(rate)
        compose.onAllNodes(rate).onFirst().performTextReplacement("4.1")
        press(hasText(words(R.string.common_save)))
        compose.waitUntil(20_000) { vm.settle(); vm.state.value.budget!!.rows("savingsPlans").any { it.text("id") == "house" && it.rows("terms").isNotEmpty() } }
        // The card says what it earns now, in the prompt's place.
        waitFor(hasText("4.10%", substring = true))
    }

    @Test fun theReportHasItsOwnCardAndTheBudgetSaysWhatIsLocked() {
        launch()
        reach(hasText(words(R.string.deposit_locked_in_certificates), substring = true))
        press(hasText(words(R.string.deposit_locked_in_certificates), substring = true))
        waitFor(hasText(words(R.string.deposit_checking_savings_and_cash_accounts), substring = true))
        androidx.test.espresso.Espresso.pressBack()
        compose.waitForIdle()
        press(hasText(words(R.string.tab_reports)))
        reach(hasText(words(R.string.savings_deposits)) and hasClickAction())
        press(hasText(words(R.string.savings_deposits)))
        waitFor(hasText(words(R.string.deposit_total_balance)))
        reach(hasText(words(R.string.deposit_expected_interest)))
        // The report's other view is the one the budget opened, on the switch at its top.
        reach(hasText(words(R.string.deposit_liquidity)))
        press(hasText(words(R.string.deposit_liquidity)))
        waitFor(hasText(words(R.string.deposit_what_your_whole_budget_can_spend_today)))
        reach(hasText(words(R.string.deposit_categories_with_locked_money)))
    }
}

/** A budget with two savings accounts, one of them with a rate, a goal and interest received, and certificates at two banks, one of the banks in the budget. */
internal fun depositsBudget(today: LocalDate): JSONObject {
    fun list(vararg rows: JSONObject) = JSONArray(rows.toList())
    fun account(id: String, name: String, type: String, opening: Long) = JSONObject().put("id", id).put("name", name).put("kind", if (type == "termDeposit") "tracking" else "cash")
        .put("accountType", type).put("openingBalance", opening).put("archived", false).put("note", "")
    fun term(id: String, account: String, start: LocalDate, end: LocalDate, principal: Long, rate: Int, plan: String) = JSONObject().put("id", "cd-$id").put("accountId", account).put("reference", id)
        .put("start", "$start").put("maturity", "$end").put("principal", principal).put("rate", rate).put("destination", "checking").put("plan", plan).put("interval", 0)
    val month = YearMonth.from(today)
    val credits = (1..5L).map { back -> month.minusMonths(6 - back).atEndOfMonth() }
    fun credit(day: LocalDate, i: Int) = JSONObject().put("id", "$day").put("transactionId", "si-$i").put("date", "$day").put("destination", "savings").put("amount", 20_110L + i * 412)
    return JSONObject().put("schemaVersion", 5).put("name", "Deposits ${System.nanoTime()}").put("currency", "USD")
        .put("accounts", list(account("checking", "Checking", "checking", 940_000), account("savings", "Rainy day savings", "savings", 6_250_000), account("house", "House fund", "savings", 1_800_000),
            account("first", "First National", "termDeposit", 3_500_000), account("harbor", "Harbor Bank", "termDeposit", 1_500_000).put("onBudget", true)))
        .put("categories", list(*listOf("rent" to "Rent", "emergency" to "Emergency Fund", "travel" to "Travel").map { (id, name) ->
            JSONObject().put("id", id).put("name", name).put("group", if (id == "rent") "Bills" else "Savings").put("target", 0) }.toTypedArray()))
        .put("transactions", JSONArray(credits.mapIndexed { i, day -> JSONObject().put("id", "si-$i").put("accountId", "savings").put("date", "$day").put("payee", "Interest").put("amount", 20_110L + i * 412)
            .put("categoryId", JSONObject.NULL).put("memo", "").put("status", "cleared").put("approved", true)
            .put("splits", list(JSONObject().put("categoryId", JSONObject.NULL).put("amount", 20_110L + i * 412))) }))
        .put("assignments", list(JSONObject().put("month", "$month").put("categoryId", "emergency").put("amount", 1_450_000), JSONObject().put("month", "$month").put("categoryId", "travel").put("amount", 320_000)))
        .put("categoryOrder", JSONArray().put("rent").put("emergency").put("travel")).put("groupOrder", JSONArray().put("Bills").put("Savings"))
        .put("termDeposits", list(
            term("1170", "first", today.minusDays(5).minusYears(1), today.minusDays(5), 500_000, 400, "redeem"),
            term("4821", "first", today.minusMonths(6), today.plusDays(3), 2_000_000, 450, "redeem"),
            term("0093", "first", today.minusMonths(9), today.plusMonths(3), 1_000_000, 425, "renewAll"),
            term("7755", "harbor", today.minusMonths(4), today.plusMonths(8), 1_500_000, 480, "redeem").put("interval", 1).put("profitDestination", "savings")
                .put("links", list(JSONObject().put("id", "emergency").put("amount", 1_150_000), JSONObject().put("id", "travel").put("amount", 200_000)))))
        .put("savingsPlans", list(JSONObject().put("id", "savings")
            .put("terms", list(JSONObject().put("id", "${month.minusMonths(11).atDay(1)}").put("ratePpm", 42_000).put("method", "daily365").put("frequency", 1).put("payDay", 0).put("destination", "savings"),
                JSONObject().put("id", "${month.minusMonths(3).atDay(1)}").put("ratePpm", 38_500).put("method", "daily365").put("frequency", 1).put("payDay", 0).put("destination", "savings")))
            .put("goals", list(JSONObject().put("id", "emergency").put("target", 2_000_000), JSONObject().put("id", "travel").put("target", 320_000)))
            .put("credits", JSONArray(credits.mapIndexed { i, day -> credit(day, i) }))))
}
