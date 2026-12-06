package app.urbudget.nativeapp.widgets

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

/**
 * A usual purchase its widget added, kept while Undo is offered: the transaction's id, what it was,
 * its account and category, and when the save finished (ms). One that couldn't be added ([failed])
 * has no id: the widget offers the editor filled in with it instead.
 */
internal data class UsualAdded(val id: String, val payee: String, val amount: Long, val at: Long,
                               val failed: Boolean = false, val accountId: String? = null, val categoryId: String? = null) {
    /** Still said on the widget at [now]; a clock set back a little doesn't hide it. */
    fun shown(now: Long): Boolean = now - at in -60_000L until SHOWN

    companion object {
        /** How long Undo is offered. */
        const val SHOWN = 120_000L
    }
}

/**
 * What the widgets keep on this device: Settings › Widgets, each placed widget's choice (its
 * category, account, or how Envelopes and Safe to spend pick theirs), the budget's number format
 * for writing the file when the app isn't open, the assistant's weekly note, a shopping run under
 * way, what's typed on the keypad widget, and the usual purchase just added.
 */
internal class WidgetPrefs(context: Context) {
    private val preferences = context.applicationContext.getSharedPreferences("widget-preferences", Context.MODE_PRIVATE)

    var settings: WidgetSettings
        get() = WidgetSettings.from(preferences.getString("settings", null)?.let { runCatching { JSONObject(it) }.getOrNull() })
        set(value) { preferences.edit().putString("settings", value.json().toString()).apply() }

    /** The open budget's number and date format, written by the app each time it shows the budget. */
    var format: WidgetFormat?
        get() = preferences.getString("format", null)?.let { runCatching { WidgetFormat.from(JSONObject(it)) }.getOrNull() }
        set(value) { preferences.edit().putString("format", value?.json()?.toString()).apply() }

    /** Left to spend's or Goal's category for widget [id]: an id, or null for Automatic. */
    fun category(id: Int): String? = preferences.getString("category.$id", null)?.takeIf { it.isNotEmpty() }
    fun setCategory(id: Int, category: String?) { preferences.edit().putString("category.$id", category.orEmpty()).apply() }

    fun envelopes(id: Int): EnvelopeChoice {
        val saved = preferences.getString("envelopes.$id", null)?.let { runCatching { JSONObject(it) }.getOrNull() } ?: return EnvelopeChoice()
        val pinned = saved.optJSONArray("pinned")?.let { a -> (0 until a.length()).map { a.optString(it) } }.orEmpty()
        return EnvelopeChoice(saved.optString("mode", EnvelopeChoice.ATTENTION), pinned, saved.optString("group"))
    }
    fun setEnvelopes(id: Int, choice: EnvelopeChoice) {
        preferences.edit().putString("envelopes.$id", JSONObject().put("mode", choice.mode).put("pinned", JSONArray(choice.pinned)).put("group", choice.group).toString()).apply()
    }
    fun safe(id: Int): SafeChoice {
        val saved = preferences.getString("safe.$id", null)?.let { runCatching { JSONObject(it) }.getOrNull() } ?: return SafeChoice()
        val chosen = saved.optJSONArray("categories")?.let { a -> (0 until a.length()).map { a.optString(it) } }.orEmpty()
        return SafeChoice(saved.optString("mode", SafeChoice.EVERYDAY), chosen, saved.optString("group"))
    }
    fun setSafe(id: Int, choice: SafeChoice) {
        preferences.edit().putString("safe.$id", JSONObject().put("mode", choice.mode).put("categories", JSONArray(choice.categories)).put("group", choice.group).toString()).apply()
    }
    /** Accounts' one account for widget [id]: an id, or null for the first cash account. */
    fun account(id: Int): String? = preferences.getString("account.$id", null)?.takeIf { it.isNotEmpty() }
    fun setAccount(id: Int, account: String?) { preferences.edit().putString("account.$id", account.orEmpty()).apply() }

    fun forget(ids: IntArray) {
        preferences.edit().apply { ids.forEach { remove("category.$it"); remove("envelopes.$it"); remove("safe.$it"); remove("account.$it") } }.apply()
    }

    /** What's typed on the keypad widget: digits of cents (KeypadText). The app clears it when Add opens the editor. */
    var keypad: String
        get() = KeypadText.digits(preferences.getString("keypad", null).orEmpty())
        set(value) { preferences.edit().putString("keypad", KeypadText.digits(value)).apply() }

    /** The usual purchase its widget just added, while Undo is offered. */
    var usualAdded: UsualAdded?
        get() = preferences.getString("usualAdded", null)?.let { runCatching { JSONObject(it) }.getOrNull() }?.let {
            UsualAdded(it.optString("id"), it.optString("payee"), it.optLong("amount"), it.optLong("at"), it.optBoolean("failed"),
                it.optString("accountId").takeIf(String::isNotEmpty), it.optString("categoryId").takeIf(String::isNotEmpty))
                .takeIf { added -> added.id.isNotEmpty() || added.failed }
        }
        set(value) {
            preferences.edit().putString("usualAdded", value?.let {
                JSONObject().put("id", it.id).put("payee", it.payee).put("amount", it.amount).put("at", it.at).put("failed", it.failed)
                    .put("accountId", it.accountId.orEmpty()).put("categoryId", it.categoryId.orEmpty()).toString()
            }).apply()
        }

    /** This week's note from the assistant: its words, the conversation it came from, and when. */
    var note: JSONObject?
        get() = preferences.getString("note", null)?.let { runCatching { JSONObject(it) }.getOrNull() }
        set(value) { preferences.edit().putString("note", value?.toString()).apply() }
    /** When a note was last asked for, so a failure doesn't ask again every time the app opens. */
    var noteAskedAt: Long
        get() = preferences.getLong("noteAskedAt", 0)
        set(value) { preferences.edit().putLong("noteAskedAt", value).apply() }

    /** A shopping run under way: its category and when it ends. */
    var shopping: JSONObject?
        get() = preferences.getString("shopping", null)?.let { runCatching { JSONObject(it) }.getOrNull() }
        set(value) { preferences.edit().putString("shopping", value?.toString()).apply() }
}
