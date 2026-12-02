package app.urbudget.nativeapp.widgets

import android.content.Context
import app.urbudget.nativeapp.R
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate

/**
 * An example budget for the widget picker's previews (Android 15 and later), the one the
 * proposal's mockups show: never the person's own figures, which a preview would put on show
 * before a widget is even placed.
 */
internal object WidgetSamples {
    fun data(context: Context, today: LocalDate = LocalDate.now()): WidgetData = WidgetData.parse(json(context.getString(R.string.language_code), today))!!

    fun json(language: String, today: LocalDate): JSONObject {
        val ar = language == "ar"
        fun name(en: String, arabic: String) = if (ar) arabic else en
        val month = today.toString().take(7)
        val day = { d: Int -> today.withDayOfMonth(minOf(d, today.lengthOfMonth())).toString() }
        fun category(id: String, en: String, arabic: String, group: String, assigned: Long, available: Long, status: String, spent: Long, week: Long, needed: Long = 0) =
            JSONObject().put("id", id).put("name", name(en, arabic)).put("group", group).put("hidden", false).put("payment", false)
                .put("assigned", assigned).put("activity", -spent).put("available", available).put("status", status).put("needed", needed)
                .put("spent", spent).put("spentWeek", week).put("purchases", 4)
        val categories = JSONArray()
            .put(category("groceries", "Groceries", "البقالة", "Everyday", 60000, 18765, "positive", 41235, 10235))
            .put(category("dining", "Dining out", "المطاعم", "Everyday", 25000, 9600, "positive", 15400, 15400))
            .put(category("coffee", "Coffee", "القهوة", "Everyday", 6000, -1240, "negative", 7240, 2840))
            .put(category("phone", "Mobile plan", "باقة الجوال", "Bills", 5000, 5000, "underfunded", 0, 0, 1500))
            .put(category("fuel", "Fuel", "الوقود", "Everyday", 16000, 3820, "positive", 12180, 4500))
            .put(category("gifts", "Gifts", "الهدايا", "Saving", 20000, 14000, "positive", 6000, 0))
        val bills = JSONArray()
            .put(JSONObject().put("scheduleId", "phone").put("date", day(today.dayOfMonth + 3)).put("payee", name("Mobile plan", "باقة الجوال")).put("amount", 6500)
                .put("categoryId", "phone").put("categoryName", name("Mobile plan", "باقة الجوال")).put("status", "short").put("short", 1500))
            .put(JSONObject().put("scheduleId", "music").put("date", day(today.dayOfMonth + 4)).put("payee", name("Streaming", "البث")).put("amount", 1199)
                .put("categoryId", "dining").put("status", "funded").put("short", 0))
            .put(JSONObject().put("scheduleId", "car").put("date", day(today.dayOfMonth + 11)).put("payee", name("Car insurance", "تأمين السيارة")).put("amount", 14200)
                .put("status", "funded").put("short", 0))
        val payees = JSONArray()
            .put(JSONObject().put("payee", name("Corner Café", "مقهى الزاوية")).put("accountId", "checking").put("categoryId", "coffee").put("categoryName", name("Coffee", "القهوة")).put("amount", 475).put("count", 9))
            .put(JSONObject().put("payee", name("Fresh Market", "السوق الطازج")).put("accountId", "checking").put("categoryId", "groceries").put("categoryName", name("Groceries", "البقالة")).put("amount", 8240).put("count", 6))
            .put(JSONObject().put("payee", name("Fuel stop", "محطة الوقود")).put("accountId", "checking").put("categoryId", "fuel").put("categoryName", name("Fuel", "الوقود")).put("amount", 4500).put("count", 4))
        val nudges = JSONArray()
            .put(JSONObject().put("kind", "overspent").put("categoryId", "coffee").put("name", name("Coffee", "القهوة")).put("amount", 1240).put("coverable", true))
            .put(JSONObject().put("kind", "billShort").put("categoryId", "phone").put("name", name("Mobile plan", "باقة الجوال")).put("payee", name("Mobile plan", "باقة الجوال"))
                .put("date", day(today.dayOfMonth + 3)).put("amount", 1500).put("scheduleId", "phone"))
            .put(JSONObject().put("kind", "needsCategory").put("count", 3).put("payees", JSONArray().put(name("Fresh Market", "السوق الطازج")).put(name("Fuel stop", "محطة الوقود"))))
        val running = mutableListOf(0L)
        val daily = listOf(4200L, 6500, 1800, 9000, 2500, 6000, 11000, 3000, 5500, 4800, 7200, 2000, 9500, 5800, 6600, 8000, 7600)
        val days = JSONArray()
        for (d in 1..today.dayOfMonth) days.put(running.last().plus(daily[(d - 1) % daily.size]).also { running += it })
        return JSONObject().put("today", today.toString()).put("month", month).put("daysInMonth", today.lengthOfMonth())
            .put("daysLeft", today.lengthOfMonth() - today.dayOfMonth + 1).put("name", name("Home", "المنزل")).put("currency", "USD")
            .put("readyToAssign", 24000).put("needsCategory", 3).put("assigned", 482000).put("activity", -310400).put("available", 171600)
            .put("spending", JSONObject().put("assigned", 160000).put("spent", running.last()).put("days", days))
            .put("categories", categories).put("upcoming", bills).put("payees", payees).put("nudges", nudges)
            .put("format", WidgetFormat(symbol = "$", currency = "USD", placement = "before").json())
            .put("prefs", WidgetSettings().json())
            .put("assistant", JSONObject().put("connected", true)
                .put("waiting", JSONObject().put("count", 2).put("titles", JSONArray().put(name("Cover Coffee", "تغطية القهوة")))))
            .put("bankTexts", JSONObject().put("waiting", 3).put("out", 2).put("in", 1))
            .put("writtenAt", System.currentTimeMillis()).put("language", language)
    }
}
