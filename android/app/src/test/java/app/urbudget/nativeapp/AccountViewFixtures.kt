package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject

/** The 17 types as the engine's `accountView` lists them (accounts.rs `TYPES`, `LIABILITIES`, `is_loan_type`). */
internal val engineTypes: String = run {
    val kinds = listOf("checking" to "cash", "savings" to "cash", "cash" to "cash", "creditCard" to "credit", "lineOfCredit" to "credit",
        "investment" to "tracking", "termDeposit" to "tracking", "retirement" to "tracking", "property" to "tracking", "vehicle" to "tracking", "receivable" to "tracking",
        "otherAsset" to "tracking", "mortgage" to "tracking", "autoLoan" to "tracking", "studentLoan" to "tracking", "personalLoan" to "tracking",
        "medicalDebt" to "tracking", "otherDebt" to "tracking")
    val liabilities = setOf("creditCard", "lineOfCredit", "mortgage", "autoLoan", "studentLoan", "personalLoan", "medicalDebt", "otherDebt")
    JSONArray(kinds.map { (type, kind) ->
        JSONObject().put("type", type).put("kind", kind).put("liability", type in liabilities).put("loan", type in liabilities && kind == "tracking")
    }).toString()
}

/**
 * An engine `accountView` answer for unit tests, which have no engine: the 17 types, and [types]
 * as each account's type (id to type) with its kind from the table. Only what a test reads is filled in.
 */
internal fun testAccountView(types: Map<String, String> = emptyMap()): AccountView {
    val table = JSONArray(engineTypes)
    val kinds = (0 until table.length()).associate { table.getJSONObject(it).let { t -> t.getString("type") to t.getString("kind") } }
    val accounts = JSONArray(types.map { (id, type) ->
        JSONObject().put("id", id).put("accountType", type).put("kind", kinds[type] ?: "tracking").put("editingType", type)
    })
    return AccountView.of(JSONObject().put("accounts", accounts).put("sections", JSONArray()).put("types", table))
}
