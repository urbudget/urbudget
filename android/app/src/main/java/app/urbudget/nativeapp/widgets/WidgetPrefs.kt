package app.urbudget.nativeapp.widgets

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

/**
 * What the widgets keep on this device: Settings › Widgets, each placed widget's choice (its
 * category, or how Envelopes picks rows), the budget's number format for writing the file when the
 * app isn't open, the assistant's weekly note, and a shopping run under way.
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

    /** Left to spend's category for widget [id]: an id, or null for Automatic. */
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
    fun forget(ids: IntArray) {
        preferences.edit().apply { ids.forEach { remove("category.$it"); remove("envelopes.$it") } }.apply()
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
