package app.urbudget.nativeapp.widgets

import android.content.Context
import java.net.URLDecoder
import java.net.URLEncoder
import java.security.MessageDigest
import java.security.SecureRandom

/**
 * Where a widget, the Quick Settings tile or a shortcut opens the app: `urbudget://open/<place>`
 * (docs/plans/2026-12-02-widgets.md §4). Sync codes use other hosts of the same scheme, so the two
 * never meet. Money-changing places open their sheet filled in, for the person to confirm there.
 */
internal sealed class AppLink {
    data object Budget : AppLink()
    data class Category(val id: String) : AppLink()
    data class Cover(val id: String, val amount: Long?) : AppLink()
    data class Assign(val id: String, val amount: Long?) : AppLink()
    data object Unassigned : AppLink()
    /** The editor on a new transaction, filled in; [amount] in cents (the keypad widget's, or a usual purchase's). */
    data class NewTransaction(val payee: String? = null, val category: String? = null, val account: String? = null, val amount: Long? = null) : AppLink()
    data object Scheduled : AppLink()
    data object Uncategorized : AppLink()
    data object Reports : AppLink()
    data object Accounts : AppLink()
    /** An account's transactions. */
    data class Account(val id: String) : AppLink()
    /** One transaction, in Transactions. */
    data class Transaction(val id: String) : AppLink()
    /** [key] says a question to send ([ask]) is from one of this app's own widgets ([WidgetLinkKey]). */
    data class Assistant(val ask: String? = null, val thread: String? = null, val receipt: Boolean = false, val key: String? = null) : AppLink()
    data object BankTexts : AppLink()
    data object WidgetSettings : AppLink()
    /** Shopping run's + Add: the editor on its category, and End: the run stops. */
    data class ShoppingRun(val end: Boolean) : AppLink()

    /** The link as text, for a widget's tap. */
    fun uri(): String = when (this) {
        Budget -> "$BASE/budget"
        is Category -> "$BASE/category${query("id" to id)}"
        is Cover -> "$BASE/cover${query("id" to id, "amount" to amount?.toString())}"
        is Assign -> "$BASE/assign${query("id" to id, "amount" to amount?.toString())}"
        Unassigned -> "$BASE/unassigned"
        is NewTransaction -> "$BASE/new${query("payee" to payee, "category" to category, "account" to account, "amount" to amount?.toString())}"
        Scheduled -> "$BASE/scheduled"
        Uncategorized -> "$BASE/uncategorized"
        Reports -> "$BASE/reports"
        Accounts -> "$BASE/accounts"
        is Account -> "$BASE/account${query("id" to id)}"
        is Transaction -> "$BASE/transaction${query("id" to id)}"
        is Assistant -> "$BASE/assistant${query("ask" to ask, "thread" to thread, "receipt" to if (receipt) "1" else null, "key" to key)}"
        BankTexts -> "$BASE/banktexts"
        WidgetSettings -> "$BASE/widgets"
        is ShoppingRun -> "$BASE/shopping${query("end" to if (end) "1" else null)}"
    }

    /** The link as one of this app's own widgets opens it: a question to send carries the key that says so. */
    fun keyed(context: Context): AppLink =
        if (this is Assistant && !ask.isNullOrEmpty()) copy(key = WidgetLinkKey.current(context)) else this

    companion object {
        private const val BASE = "urbudget://open"

        private fun query(vararg pairs: Pair<String, String?>): String {
            val parts = pairs.filter { !it.second.isNullOrEmpty() }.map { (k, v) -> "$k=${URLEncoder.encode(v, "UTF-8").replace("+", "%20")}" }
            return if (parts.isEmpty()) "" else "?" + parts.joinToString("&")
        }

        /** A link from outside: `urbudget://open/...` only; anything else is null, so it falls to the sync-code handling. */
        fun parse(link: String?): AppLink? {
            link ?: return null
            val prefix = "urbudget://open/"
            if (!link.startsWith(prefix, ignoreCase = true)) return null
            val rest = link.substring(prefix.length)
            val place = rest.substringBefore('?').trimEnd('/').lowercase()
            val params = rest.substringAfter('?', "").split('&').filter { it.contains('=') }.associate { pair ->
                val (k, v) = pair.split('=', limit = 2)
                k to runCatching { URLDecoder.decode(v, "UTF-8") }.getOrDefault(v)
            }
            fun text(key: String) = params[key]?.takeIf { it.isNotBlank() }
            fun cents(key: String) = text(key)?.toLongOrNull()?.takeIf { it > 0 }
            return when (place) {
                "budget" -> Budget
                "category" -> text("id")?.let(::Category)
                "cover" -> text("id")?.let { Cover(it, cents("amount")) }
                "assign" -> text("id")?.let { Assign(it, cents("amount")) }
                "unassigned" -> Unassigned
                "new" -> NewTransaction(text("payee"), text("category"), text("account"), cents("amount"))
                "scheduled" -> Scheduled
                "uncategorized" -> Uncategorized
                "reports" -> Reports
                "accounts" -> Accounts
                "account" -> text("id")?.let(::Account)
                "transaction" -> text("id")?.let(::Transaction)
                "assistant" -> Assistant(text("ask"), text("thread"), text("receipt") == "1", text("key"))
                "banktexts" -> BankTexts
                "widgets" -> WidgetSettings
                "shopping" -> ShoppingRun(text("end") == "1")
                else -> null
            }
        }
    }
}

/**
 * What tells a widget's own question from a link made anywhere else. Any app on the phone can open
 * `urbudget://open/assistant?ask=…`, and the words of one would go to the assistant as the person's
 * own message. Only this app knows the key, kept in its own storage and made the first time a widget
 * needs it: a question that comes with it is sent, as the widget's button says; one without it
 * waits in the field, unsent, for the person to send or clear.
 */
internal object WidgetLinkKey {
    private const val STORE = "widget-links"
    private const val NAME = "key"

    /** The key, made the first time it's asked for. */
    fun current(context: Context): String = synchronized(this) {
        val store = context.applicationContext.getSharedPreferences(STORE, Context.MODE_PRIVATE)
        store.getString(NAME, null)?.takeIf { it.isNotEmpty() }
            ?: ByteArray(24).also { SecureRandom().nextBytes(it) }.joinToString("") { "%02x".format(it) }
                .also { store.edit().putString(NAME, it).apply() }
    }

    /** Whether [given] is this app's key. */
    fun matches(context: Context, given: String?): Boolean = !given.isNullOrEmpty() && same(current(context), given)

    /** Compared whole, taking as long whatever the two share. Nothing matches no key. */
    fun same(kept: String?, given: String?): Boolean =
        !kept.isNullOrEmpty() && !given.isNullOrEmpty() && MessageDigest.isEqual(kept.toByteArray(), given.toByteArray())
}
