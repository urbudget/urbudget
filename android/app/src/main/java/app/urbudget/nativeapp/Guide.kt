package app.urbudget.nativeapp

import org.json.JSONObject

/*
 * The guide for someone new to envelope budgeting (docs/plans/learn-the-method.md), all but the
 * drawing: what's kept on the device, the engine's lesson and tip read from its JSON, a tip's words
 * with its amount and month filled in, and which of the Budget page's tour stops are on screen and
 * where the bubble for one goes. The engine (guide.rs) decides what's taught and when.
 */

/** What the guide keeps on this device, never synced or sent: the tips already seen, and the switch. */
internal object GuideMemory {
    /** NativePreferences' keys: the seen tips' ids, comma-separated, and "off" when tips are turned off. */
    const val SEEN = "guide.seen"
    const val TIPS = "guide.tips"

    fun parseSeen(value: String?): Set<String> =
        value.orEmpty().split(',').map(String::trim).filter(String::isNotEmpty).toCollection(LinkedHashSet())

    fun formatSeen(ids: Set<String>): String = ids.map(String::trim).filter { it.isNotEmpty() && ',' !in it }.distinct().joinToString(",")

    /** On unless it says "off", so a device that never touched the switch has tips. */
    fun tipsOn(value: String?): Boolean = value?.trim() != "off"

    fun tipsValue(on: Boolean): String = if (on) "on" else "off"
}

/** A tip shows on Budget only in today's month, and only while the switch is on. */
internal fun tipsShown(month: String, thisMonth: String, on: Boolean): Boolean = on && month == thisMonth

/**
 * A tip's sentence with the engine's markers filled in: `{amount}` with the amount in the app's money
 * format, `{month}` with the month's name. A marker with nothing to fill it is left as it is.
 */
internal fun fillTip(text: String, amount: String?, month: String?): String {
    var filled = text
    if (amount != null) filled = filled.replace("{amount}", amount)
    if (month != null) filled = filled.replace("{month}", month)
    return filled
}

/** What a tip's button does: "lesson", "tour", "cover", "assign", "guide" or "done", and its words. */
internal data class TipAction(val kind: String, val label: String)

/** The one tip a budget is at (guide::tip), as the engine sends it. */
internal data class GuideTip(val id: String, val title: String, val text: String, val action: TipAction, val other: TipAction?,
                             val amount: Long?, val categoryId: String?, val path: String?)

private fun JSONObject.textOrNull(key: String): String? = if (has(key) && !isNull(key)) optString(key).takeIf { it.isNotEmpty() } else null

private fun tipAction(value: JSONObject?): TipAction? {
    val kind = value?.textOrNull("kind") ?: return null
    return TipAction(kind, value.textOrNull("label") ?: "")
}

/** The engine's tip, or none: a reply without one (null, or `{"items": null}` as a query wraps it) is none. */
internal fun parseTip(value: JSONObject?): GuideTip? {
    val id = value?.textOrNull("id") ?: return null
    val action = tipAction(value.optJSONObject("action")) ?: return null
    return GuideTip(id, value.textOrNull("title") ?: "", value.textOrNull("text") ?: "", action, tipAction(value.optJSONObject("other")),
        if (value.has("amount") && !value.isNull("amount")) value.optLong("amount") else null, value.textOrNull("categoryId"), value.textOrNull("path"))
}

/** A line of a card's example: an amount in cents, what it was before a change, and its tone ("positive", "negative", "attention"). */
internal data class LessonRow(val label: String, val amount: Long, val before: Long?, val tone: String?)

/** One card of How budgeting works (guide::lesson). */
internal data class LessonCard(val id: String, val title: String, val text: String, val rows: List<LessonRow>, val total: LessonRow?)

private fun lessonRow(value: JSONObject?): LessonRow? {
    if (value == null) return null
    return LessonRow(value.textOrNull("label") ?: "", value.optLong("amount"),
        if (value.has("before") && !value.isNull("before")) value.optLong("before") else null, value.textOrNull("tone"))
}

/** The lesson's cards from the engine's `{cards: [...]}`, in order. */
internal fun parseLesson(value: JSONObject?): List<LessonCard> {
    val cards = value?.optJSONArray("cards") ?: return emptyList()
    return (0 until cards.length()).mapNotNull { index ->
        val card = cards.optJSONObject(index) ?: return@mapNotNull null
        val rows = card.optJSONArray("rows")
        LessonCard(card.textOrNull("id") ?: "$index", card.textOrNull("title") ?: "", card.textOrNull("text") ?: "",
            (0 until (rows?.length() ?: 0)).mapNotNull { lessonRow(rows!!.optJSONObject(it)) }, lessonRow(card.optJSONObject("total")))
    }
}

/** A rectangle on the screen, in pixels from its top left (never mirrored for right to left). */
internal data class Area(val left: Float, val top: Float, val right: Float, val bottom: Float) {
    val width get() = right - left
    val height get() = bottom - top
    val isEmpty get() = right <= left || bottom <= top
    val centerX get() = (left + right) / 2

    /** Whether [other] is wholly inside this, give or take [slack] pixels of rounding. */
    fun holds(other: Area, slack: Float = 1f): Boolean =
        !other.isEmpty && other.left >= left - slack && other.top >= top - slack && other.right <= right + slack && other.bottom <= bottom + slack
}

/** A stop of the tour: which one, and the target on the page it points at. */
internal data class TourStop(val name: String, val target: String)

/** The tour of the Budget page, in order: Unassigned, a category's Assigned and Available, adding a transaction, the month. */
internal object TourStops {
    const val UNASSIGNED = "unassigned"
    const val ASSIGNED = "assigned"
    const val AVAILABLE = "available"
    const val ADD = "add"
    const val MONTH = "month"
    /** The budget list's own place, which the list's stops have to be inside. */
    const val LIST = "list"

    fun assigned(category: String) = "$ASSIGNED:$category"
    fun available(category: String) = "$AVAILABLE:$category"
}

/**
 * The stops that are on screen, in order. Unassigned and a category's two figures are in the list,
 * so they count only wholly inside [list] (the list's room between the bar over it and the dock or
 * the add button under it); the category is the first of [rows] (in the page's order) whose figures
 * both are. Adding a transaction and the month are in the bars, and count when they're in [window].
 * A stop whose target isn't there (no categories yet, no account to add to) is left out.
 */
internal fun tourStops(targets: Map<String, Area>, rows: List<String>, list: Area?, window: Area): List<TourStop> {
    val add = targets[TourStops.ADD]?.takeIf { !it.isEmpty && window.holds(it) }
    // Nothing in the list counts behind the add button floating over its foot.
    val room = list?.let { area -> add?.takeIf { it.top < area.bottom && it.bottom > area.top }?.let { area.copy(bottom = minOf(area.bottom, it.top)) } ?: area }
    fun inList(id: String) = room != null && targets[id]?.let(room::holds) == true
    val category = rows.firstOrNull { inList(TourStops.assigned(it)) && inList(TourStops.available(it)) }
    return buildList {
        if (inList(TourStops.UNASSIGNED)) add(TourStop(TourStops.UNASSIGNED, TourStops.UNASSIGNED))
        if (category != null) {
            add(TourStop(TourStops.ASSIGNED, TourStops.assigned(category)))
            add(TourStop(TourStops.AVAILABLE, TourStops.available(category)))
        }
        if (add != null) add(TourStop(TourStops.ADD, TourStops.ADD))
        if (targets[TourStops.MONTH]?.takeIf { !it.isEmpty && window.holds(it) } != null) add(TourStop(TourStops.MONTH, TourStops.MONTH))
    }
}

/** Where a stop's bubble goes: its top left, and whether it's under the target (else over it). */
internal data class BubblePlace(val x: Float, val y: Float, val below: Boolean)

/**
 * The bubble for [target], [width] by [height]: under it when it fits there, over it when it fits
 * there instead, else on the side with more room, kept inside [window] by [margin], [gap] from the
 * target; across, centred on the target as far as the window's edges let it.
 */
internal fun placeBubble(target: Area, width: Float, height: Float, window: Area, margin: Float, gap: Float): BubblePlace {
    val minX = window.left + margin
    val maxX = window.right - margin - width
    val x = if (maxX <= minX) (window.left + window.right - width) / 2 else (target.centerX - width / 2).coerceIn(minX, maxX)
    val under = window.bottom - margin - (target.bottom + gap)
    val over = target.top - gap - (window.top + margin)
    val below = height <= under || (height > over && under >= over)
    val y = if (below) target.bottom + gap else target.top - gap - height
    val top = window.top + margin
    val bottom = window.bottom - margin - height
    return BubblePlace(x, if (bottom <= top) top else y.coerceIn(top, bottom), below)
}
