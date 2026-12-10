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
        // A target is what it asks for and what it has of that; without one a category bought from often is everyday spending.
        fun category(id: String, en: String, arabic: String, group: String, assigned: Long, available: Long, status: String, spent: Long, week: Long, needed: Long = 0,
                     today: Long = 0, target: Pair<Long, Long>? = null) =
            JSONObject().put("id", id).put("name", name(en, arabic)).put("group", group).put("hidden", false).put("payment", false)
                .put("assigned", assigned).put("activity", -spent).put("available", available).put("status", status).put("needed", needed)
                .put("spent", spent).put("spentWeek", week).put("purchases", 4).put("spentToday", today).put("everyday", target == null)
                .put("targetRequired", target?.first ?: 0).put("targetFunded", target?.second ?: 0).apply {
                    if (target != null) put("progress", (target.second * 100 / target.first).toInt())
                }
        val categories = JSONArray()
            .put(category("groceries", "Groceries", "البقالة", "Everyday", 60000, 18765, "positive", 41235, 10235, today = 320))
            .put(category("dining", "Dining out", "المطاعم", "Everyday", 25000, 9600, "positive", 15400, 15400))
            .put(category("coffee", "Coffee", "القهوة", "Everyday", 6000, -1240, "negative", 7240, 2840, today = 475))
            .put(category("phone", "Mobile plan", "باقة الجوال", "Bills", 5000, 5000, "underfunded", 0, 0, 1500, target = 6500L to 5000L))
            .put(category("fuel", "Fuel", "الوقود", "Everyday", 16000, 3820, "positive", 12180, 4500))
            .put(category("gifts", "Holiday", "العطلة", "Saving", 20000, 124000, "positive", 0, 0, target = 200000L to 124000L))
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
        val ahead = { n: Int -> today.plusDays(n.toLong()).toString() }
        val ago = { n: Int -> today.minusDays(n.toLong()).toString() }
        fun account(id: String, en: String, arabic: String, kind: String, balance: Long) =
            JSONObject().put("id", id).put("name", name(en, arabic)).put("kind", kind).put("onBudget", kind != "tracking").put("balance", balance)
        val accounts = JSONArray()
            .put(account("checking", "Checking", "الجاري", "cash", 384250)).put(account("savings", "Savings", "التوفير", "cash", 1250000))
            .put(account("card", "Credit card", "بطاقة الائتمان", "credit", -45210)).put(account("fund", "Index fund", "صندوق المؤشر", "tracking", 2310000))
        fun recent(id: String, daysAgo: Int, en: String, arabic: String, amount: Long, category: String? = null, transfer: String? = null, split: Boolean = false) =
            JSONObject().put("id", id).put("date", ago(daysAgo)).put("payee", name(en, arabic)).put("amount", amount).put("accountId", "checking")
                .put("accountName", name("Checking", "الجاري")).put("split", split).apply {
                    category?.let { put("categoryName", it) }; transfer?.let { put("transferAccount", it) }
                }
        val recent = JSONArray()
            .put(recent("r1", 0, "Corner Café", "مقهى الزاوية", -475, name("Coffee", "القهوة")))
            .put(recent("r2", 0, "Bakery", "المخبز", -320, name("Groceries", "البقالة")))
            .put(recent("r3", 1, "Salary", "الراتب", 420000))
            .put(recent("r4", 1, "Fuel stop", "محطة الوقود", -4500, name("Fuel", "الوقود")))
            .put(recent("r5", 2, "", "", -50000, transfer = name("Savings", "التوفير")))
            .put(recent("r6", 3, "Streaming", "البث", -1199, name("Dining out", "المطاعم")))
            .put(recent("r7", 4, "Hardware store", "متجر العدد", -6400, split = true))
            .put(recent("r8", 5, "Fresh Market", "السوق الطازج", -8240, name("Groceries", "البقالة")))
        fun due(days: Int, en: String, arabic: String, amount: Long, income: Boolean = false, short: Boolean = false) =
            JSONObject().put("date", ahead(days)).put("payee", name(en, arabic)).put("amount", amount).put("income", income).put("short", short)
        val agenda = JSONArray()
            .put(due(3, "Mobile plan", "باقة الجوال", 6500, short = true)).put(due(4, "Streaming", "البث", 1199))
            .put(due(9, "Salary", "الراتب", 420000, income = true)).put(due(11, "Car insurance", "تأمين السيارة", 14200))
            .put(due(18, "Rent", "الإيجار", 180000)).put(due(25, "Internet", "الإنترنت", 8900)).put(due(33, "Mobile plan", "باقة الجوال", 6500))
        fun usual(en: String, arabic: String, amount: Long, category: String, categoryName: String, count: Int) =
            JSONObject().put("payee", name(en, arabic)).put("amount", amount).put("accountId", "checking").put("categoryId", category)
                .put("categoryName", categoryName).put("count", count)
        val usuals = JSONArray()
            .put(usual("Corner Café", "مقهى الزاوية", 475, "coffee", name("Coffee", "القهوة"), 9))
            .put(usual("Bakery", "المخبز", 320, "groceries", name("Groceries", "البقالة"), 6))
            .put(usual("Lunch special", "وجبة الغداء", 1250, "dining", name("Dining out", "المطاعم"), 4))
            .put(usual("Parking", "الموقف", 500, "fuel", name("Fuel", "الوقود"), 3))
        val running = mutableListOf(0L)
        val daily = listOf(4200L, 6500, 1800, 9000, 2500, 6000, 11000, 3000, 5500, 4800, 7200, 2000, 9500, 5800, 6600, 8000, 7600)
        val days = JSONArray()
        // A quiet day now and then, and today's purchases so far, so the days differ as real ones do.
        for (d in 1..today.dayOfMonth) days.put(running.last().plus(if (d == today.dayOfMonth) 795L else if (d % 4 == 2) 0L else daily[(d - 1) % daily.size]).also { running += it })
        return JSONObject().put("today", today.toString()).put("month", month).put("daysInMonth", today.lengthOfMonth())
            .put("daysLeft", today.lengthOfMonth() - today.dayOfMonth + 1).put("name", name("Home", "المنزل")).put("currency", "USD")
            .put("readyToAssign", 24000).put("needsCategory", 3).put("assigned", 482000).put("activity", -310400).put("available", 171600)
            .put("spending", JSONObject().put("assigned", 160000).put("spent", running.last()).put("days", days).put("today", 795).put("average", 6100))
            .put("accounts", accounts).put("cash", 1589040).put("netWorth", 3899040).put("runway", 260).put("recent", recent)
            .put("income", JSONObject().put("date", ahead(9)).put("payee", name("Salary", "الراتب")).put("amount", 420000).put("scheduleId", "salary").put("estimated", false))
            .put("agenda", agenda).put("usuals", usuals)
            .put("categories", categories).put("upcoming", bills).put("payees", payees).put("nudges", nudges)
            .put("format", WidgetFormat(symbol = "$", currency = "USD", placement = "before").json())
            .put("prefs", WidgetSettings().json())
            .put("assistant", JSONObject().put("connected", true)
                .put("waiting", JSONObject().put("count", 2).put("titles", JSONArray().put(name("Cover Coffee", "تغطية القهوة")))))
            .put("bankTexts", JSONObject().put("waiting", 3).put("out", 2).put("in", 1).put("setUp", true).put("reading", true))
            .put("writtenAt", System.currentTimeMillis()).put("language", language)
    }
}
