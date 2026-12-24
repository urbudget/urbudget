package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.await
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import org.json.JSONArray
import org.json.JSONObject

private fun JSONObject.str(key: String) = if (isNull(key)) "" else optString(key)

/** What an account's own record says, where nothing else needs working out. */
internal object AccountTypes {
    fun onBudget(account: JSONObject): Boolean = if (account.str("kind") == "tracking")
        account.str("accountType") == "termDeposit" && account.optBoolean("onBudget")
    else account.optBoolean("onBudget", true)
    /** Tracking accounts can opt out of net worth; nothing else does. */
    fun inNetWorth(account: JSONObject) = account.opt("netWorth") != false
}

/** One of the 17 account types (accounts.rs `TYPES`): the kind it makes an account, whether it's money owed, and whether it can have loan details. */
internal data class AccountType(val type: String, val kind: String, val liability: Boolean, val loan: Boolean)

/** One account as the engine reads it for every app (accounts.rs `AccountView`). */
internal data class AccountFacts(
    val id: String, val type: String, val kind: String, val section: String, val archived: Boolean,
    val onBudget: Boolean, val inNetWorth: Boolean, val paymentSource: Boolean, val cardDestination: Boolean,
    val purchaseEligible: Boolean, val loanCapable: Boolean, val balance: Long,
    /** The type its form opens on: its type, unless that's of another kind (a tracked card imported as a credit card). */
    val editingType: String, val hasTerms: Boolean,
    /** Its group in the reports' accounts filter: "budget", "tracking" or "closed" (`onBudget: false` honoured). */
    val reportGroup: String = "",
)

/**
 * The accounts as the engine reads them for every app (`accountView`, accounts.rs): each one's type,
 * section and what it's for, the sections in order with their accounts, where a purchase starts, and
 * the 17 types. Read once per budget snapshot (ui/AccountsReports.kt's rememberAccountView).
 */
internal class AccountView(val accounts: List<AccountFacts>, val sections: List<Pair<String, List<String>>>, val purchaseDefault: String?, val types: List<AccountType>) {
    private val byId = accounts.associateBy { it.id }
    private val byType = types.associateBy { it.type }

    operator fun get(id: String): AccountFacts? = byId[id]
    fun type(type: String): AccountType? = byType[type]
    fun kindOf(type: String): String? = byType[type]?.kind
    fun liability(type: String) = byType[type]?.liability == true
    fun loanType(type: String) = byType[type]?.loan == true

    /**
     * [type] as one of the 17 the engine's `accountCreate` takes: one it doesn't know is Other debt
     * when the account starts owing, else Other asset.
     */
    fun creatable(type: String, balance: Long) = if (type in byType) type else if (balance < 0) "otherDebt" else "otherAsset"

    companion object {
        fun of(json: JSONObject): AccountView {
            fun JSONObject.list(key: String) = optJSONArray(key)?.let { a -> (0 until a.length()).mapNotNull(a::optJSONObject) }.orEmpty()
            fun JSONArray?.strings() = this?.let { a -> (0 until a.length()).map(a::optString) }.orEmpty()
            val accounts = json.list("accounts").map {
                AccountFacts(it.str("id"), it.str("accountType"), it.str("kind"), it.str("section"), it.optBoolean("archived"),
                    it.optBoolean("onBudget"), it.optBoolean("inNetWorth"), it.optBoolean("paymentSource"), it.optBoolean("cardDestination"),
                    it.optBoolean("purchaseEligible"), it.optBoolean("loanCapable"), it.optLong("balance"), it.str("editingType"), it.optBoolean("hasTerms"), it.str("reportGroup"))
            }
            val sections = json.list("sections").map { it.str("section") to it.optJSONArray("accountIds").strings() }
            val types = json.list("types").map { AccountType(it.str("type"), it.str("kind"), it.optBoolean("liability"), it.optBoolean("loan")) }
            return AccountView(accounts, sections, json.str("purchaseDefault").ifEmpty { null }, types)
        }
    }
}

/**
 * The engine's account facts for the published budget (`accountView`). [purchase] is what an ordinary
 * purchase's account starts from (`existing`, `draft`, `scope`, `previous` account ids), for
 * [AccountView.purchaseDefault].
 */
internal suspend fun BudgetViewModel.accountView(purchase: JSONObject? = null): AccountView =
    AccountView.of(await("accountView", JSONObject().apply { if (purchase != null) put("purchase", purchase) }).getOrThrow())

/** What an account row marks: transactions waiting for approval, and spending that needs a category. */
internal data class AccountBadges(val approvals: Map<String, Int>, val uncategorized: Map<String, Int>)

/**
 * Per-account marks: imported transactions not yet approved, and the engine's Needs-a-category set
 * by the budget account whose money it spends ([needs], `needsCategory`), counted once for each.
 */
internal suspend fun accountBadges(budget: JSONObject, needs: Uncategorized.Counts?): AccountBadges {
    val context = currentCoroutineContext()
    context.ensureActive()
    val approvals = HashMap<String, Int>()
    val transactions = budget.optJSONArray("transactions") ?: JSONArray()
    for (i in 0 until transactions.length()) {
        if (i % 256 == 0) context.ensureActive()
        val t = transactions.optJSONObject(i) ?: continue
        if (t.opt("approved") == false) for (id in RegisterIndex.accountIds(t)) {
            approvals[id] = (approvals[id] ?: 0) + 1
        }
    }
    return AccountBadges(approvals, needs?.byAccount.orEmpty())
}
