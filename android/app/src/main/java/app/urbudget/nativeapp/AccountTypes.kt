package app.urbudget.nativeapp

import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import org.json.JSONArray
import org.json.JSONObject

private fun JSONObject.str(key: String) = if (isNull(key)) "" else optString(key)

/**
 * Account types as the desktop reads them (desktop/src/accounts.ts): the type chosen, else the
 * type a YNAB import gave the account, else a guess from its kind, tracking accounts by the sign
 * of their balance. The type sets the kind; a kind is never changed by reading a type.
 */
internal object AccountTypes {
    private val known = setOf("checking", "savings", "cash", "investment", "retirement", "property", "vehicle", "receivable", "otherAsset",
        "creditCard", "lineOfCredit", "mortgage", "autoLoan", "studentLoan", "personalLoan", "medicalDebt", "otherDebt")
    private val liabilities = setOf("creditCard", "lineOfCredit", "mortgage", "autoLoan", "studentLoan", "personalLoan", "medicalDebt", "otherDebt")

    fun kindFor(type: String) = when (type) {
        "checking", "savings", "cash" -> "cash"
        "creditCard", "lineOfCredit" -> "credit"
        else -> "tracking"
    }

    fun isLiability(type: String) = type in liabilities

    /** Debts tracked outside the budget (mortgages, loans): the types with loan details and a payoff planner. */
    fun isLoanType(type: String) = isLiability(type) && kindFor(type) == "tracking"

    /** The account's type, as accounts.ts's accountType reads it. */
    fun infer(account: JSONObject, balance: Long = account.optLong("openingBalance")): String {
        val chosen = account.str("accountType")
        if (chosen in known) return chosen
        val imported = account.optJSONObject("source")?.opt("type") as? String ?: ""
        if (imported == "otherLiability") return "otherDebt"
        if (imported in known) return imported
        return when (account.str("kind")) {
            "credit" -> "creditCard"
            "cash" -> "checking"
            else -> if (balance < 0) "otherDebt" else "otherAsset"
        }
    }

    /**
     * The type an account form starts with. An imported description can differ from the stored
     * accounting kind (a tracked card); editing the account must not move its history into or out
     * of the budget, so a type of another kind falls back to the guess from the kind alone.
     */
    fun forEditing(account: JSONObject, balance: Long): String {
        val selected = infer(account, balance)
        if (kindFor(selected) == account.str("kind")) return selected
        return infer(JSONObject().put("kind", account.str("kind")).put("openingBalance", account.optLong("openingBalance")), balance)
    }

    /** Tracking accounts can opt out of net worth; nothing else does. */
    fun inNetWorth(account: JSONObject) = account.opt("netWorth") != false

    /** Whether the account's money is in the budget. */
    fun onBudget(account: JSONObject) = account.str("kind") != "tracking" && account.opt("onBudget") != false

    /** A tracking debt, or any account with loan details saved (Planning.tsx's hasLoan). */
    fun hasLoan(account: JSONObject, balance: Long, loanAccounts: Set<String>) =
        account.str("id") in loanAccounts || account.str("kind") == "tracking" && isLoanType(infer(account, balance))

    /**
     * The accounts with `id` moved next to `neighbour` (after it when `after`), as the desktop's
     * Move up and Move down keep the order: in the accounts list itself.
     */
    fun moveAccount(accounts: List<JSONObject>, id: String, neighbour: String, after: Boolean): List<JSONObject> {
        val moving = accounts.firstOrNull { it.str("id") == id } ?: return accounts
        val rest = accounts.filter { it !== moving }.toMutableList()
        val at = rest.indexOfFirst { it.str("id") == neighbour }
        if (at < 0 || id == neighbour) return accounts
        rest.add(at + if (after) 1 else 0, moving)
        return rest
    }

    fun moveAccount(accounts: JSONArray, id: String, neighbour: String, after: Boolean): JSONArray =
        JSONArray(moveAccount((0 until accounts.length()).mapNotNull(accounts::optJSONObject), id, neighbour, after))

    // ---------- What an account is for (brief 02; crates/urbudget-core/src/accounts.rs is the reference) ----------

    /** Where the accounts list shows an account: Closed when archived, else by its stored kind. */
    fun section(account: JSONObject) = if (account.optBoolean("archived")) "closed" else account.str("kind")

    /** An open account whose money is in the budget: where an ordinary purchase can start. */
    fun purchaseEligible(account: JSONObject) = !account.optBoolean("archived") && onBudget(account)

    /** An account a card can be paid from: open, cash and in the budget. */
    fun paymentSource(account: JSONObject) = purchaseEligible(account) && account.str("kind") == "cash"

    /** A card the payment shortcut can pay: open, credit, in the budget and with its payment category. */
    fun cardDestination(account: JSONObject, paymentAccounts: Set<String>) =
        purchaseEligible(account) && account.str("kind") == "credit" && account.str("id") in paymentAccounts

    /** The accounts that have a payment category (by `paymentAccountId`). */
    fun paymentAccounts(budget: JSONObject) = budget.records("categories").map { it.str("paymentAccountId") }.filter { it.isNotBlank() }.toSet()

    /** The accounts a card can be paid from, in their saved order; none when the card can't take a payment. */
    fun paymentSources(budget: JSONObject, card: JSONObject): List<JSONObject> =
        if (!cardDestination(card, paymentAccounts(budget))) emptyList()
        else budget.records("accounts").filter { paymentSource(it) && it.str("id") != card.str("id") }

    /**
     * The saved order with `id` moved next to `neighbour` (after it when `after`), changing only the
     * places its own section's accounts hold. Null when it isn't a move: another section, an unknown
     * account, itself, no change, or (with `shown`) a section whose order changed since the move began.
     */
    fun moveWithinSection(accounts: List<JSONObject>, id: String, neighbour: String, after: Boolean, shown: List<String>? = null): List<JSONObject>? {
        if (id == neighbour) return null
        val moving = accounts.firstOrNull { it.str("id") == id } ?: return null
        val next = accounts.firstOrNull { it.str("id") == neighbour } ?: return null
        val home = section(moving)
        if (section(next) != home) return null
        val slots = accounts.indices.filter { section(accounts[it]) == home }
        val current = slots.map { accounts[it].str("id") }
        if (shown != null && shown != current) return null
        val order = current.filter { it != id }.toMutableList()
        order.add(order.indexOf(neighbour) + if (after) 1 else 0, id)
        if (order == current) return null
        val byId = accounts.associateBy { it.str("id") }
        val result = accounts.toMutableList()
        slots.forEachIndexed { i, slot -> result[slot] = byId.getValue(order[i]) }
        return result
    }

    /**
     * The account an ordinary purchase starts in: the record's own, a valid draft's, an explicit
     * scope's, then the one Save & add another just used; with none of those, the first open budget
     * account as the sections show them, Cash then Credit. Null when none qualifies: the person
     * chooses or adds one. Tracking, closed and off-budget accounts are never chosen silently.
     */
    fun purchaseAccount(accounts: List<JSONObject>, existing: String = "", draft: String = "", scope: String = "", previous: String = ""): String? {
        if (existing.isNotBlank() && accounts.any { it.str("id") == existing }) return existing
        fun open(id: String) = id.takeIf { id.isNotBlank() && accounts.any { it.str("id") == id && !it.optBoolean("archived") } }
        return open(draft) ?: open(scope) ?: open(previous)
            ?: (accounts.firstOrNull { it.str("kind") == "cash" && purchaseEligible(it) } ?: accounts.firstOrNull { it.str("kind") == "credit" && purchaseEligible(it) })?.str("id")
    }

    /**
     * A new account's opening balance in signed cents from its typed size: owed is below zero and a
     * positive balance above, whatever the typed sign; `signed` is as typed (accounts.rs signed_opening).
     */
    fun signedOpening(entered: Long, mode: String): Long = when (mode) {
        "owed" -> -kotlin.math.abs(entered)
        "positive" -> kotlin.math.abs(entered)
        else -> entered
    }
}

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
        if (t.opt("approved") == false) approvals[t.str("accountId")] = (approvals[t.str("accountId")] ?: 0) + 1
    }
    return AccountBadges(approvals, needs?.byAccount.orEmpty())
}
