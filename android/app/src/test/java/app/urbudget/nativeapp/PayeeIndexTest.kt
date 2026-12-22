package app.urbudget.nativeapp

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class PayeeIndexTest {
    private val budget = JSONObject("""{
      "accounts":[{"id":"cash","kind":"cash"},{"id":"save","kind":"cash"},{"id":"house","kind":"tracking"}],
      "categories":[{"id":"food","name":"Food"},{"id":"fun","name":"Fun"},{"id":"unc","name":"Uncategorized"}],
      "payees":[{"id":"saved-shop","name":"Shop","categoryId":"fun","note":"kept"},{"id":"t","name":"Transfer : Savings"},
                {"id":"gone","name":"Old","categoryId":"deleted-category"},{"id":"fresh","name":"Fresh"}],
      "schedules":[{"transaction":{"payee":"Landlord"}}],
      "payeeRules":[{"id":"r1","match":"AMZN","payee":"Amazon","categoryId":null},{"id":"r2","match":"amzn mktp","payee":"Amazon Marketplace","categoryId":"fun"},
                    {"id":"r3","match":"CARREFOUR","payee":"","categoryId":"food"}],
      "transactions":[
        {"id":"1","date":"2026-10-01","accountId":"cash","payee":"Shop","amount":-500,"splits":[{"categoryId":"food","amount":-500}]},
        {"id":"2","date":"2026-10-09","accountId":"cash","payee":"Shop ","amount":-700,"splits":[{"categoryId":"fun","amount":-400},{"categoryId":"food","amount":-300}]},
        {"id":"3","date":"2026-10-05","accountId":"cash","payee":"Cafe","amount":-300,"splits":[{"categoryId":"food","amount":-300}]},
        {"id":"4","date":"2026-10-06","accountId":"cash","payee":"Shop","amount":-100,"transferAccountId":"save","splits":[{"amount":-100}]},
        {"id":"5","date":"2026-10-07","accountId":"cash","payee":"Cafe","amount":-200,"splits":[{"categoryId":null,"amount":-200,"payee":"Split only"}]},
        {"id":"6","date":"2026-10-10","accountId":"cash","payee":"Bank text","importedPayee":"POS AMZN MKTP 123","amount":-900,"splits":[{"categoryId":null,"amount":-900}]},
        {"id":"7","date":"2026-10-11","accountId":"cash","payee":"Carrefour city","amount":-400,"splits":[{"categoryId":"unc","amount":-400}]},
        {"id":"8","date":"2026-10-12","accountId":"house","payee":"Carrefour city","amount":-400,"splits":[{"categoryId":null,"amount":-400}]},
        {"id":"9","date":"2026-10-13","accountId":"cash","payee":"Amazon","amount":-100,"splits":[{"categoryId":"food","amount":-100}]}
      ]}""")

    /** The engine's `payees` (payee_list.rs and its tests) counts, orders and picks the categories; the app reads its answer. */
    private val answer = JSONObject("""{"payees":[
        {"name":"Shop","count":2,"last":"2026-10-09","lastUsed":"food","defaultCategory":"fun"},
        {"name":"Cafe","count":2,"last":"2026-10-07","lastUsed":"","defaultCategory":null},
        {"name":"Fresh","count":0,"last":null,"lastUsed":null,"defaultCategory":null},
        {"name":"Landlord","count":0,"last":null,"lastUsed":null,"defaultCategory":null}],
      "detail":null}""")

    @Test fun eachPayeeIsReadWithTheRecordItsPageEdits() {
        val list = payees(answer, budget).list
        assertEquals(listOf("Shop", "Cafe", "Fresh", "Landlord"), list.map { it.name })
        val shop = list[0]
        assertEquals(2, shop.count)
        assertEquals("2026-10-09", shop.last)
        assertEquals("fun", shop.default)
        assertEquals("food", shop.lastUsed)
        assertEquals("fun", shop.category)
        assertTrue(shop.fixed)
        assertEquals("The saved record, with what this app doesn't show", "kept", shop.record.getString("note"))
        assertEquals("", list[1].lastUsed)
        assertNull(list[1].default)
        assertEquals("", list[2].last)
        assertNull(list[2].lastUsed)
        assertEquals("fresh", list[2].record.getString("id"))
        // A name with no saved record gets one whose id its name decides, the same each time.
        val landlord = list[3].record
        assertEquals("Landlord", landlord.getString("name"))
        assertEquals(landlord.getString("id"), payees(answer, budget).list[3].record.getString("id"))
    }

    /** Review 6 (A6-F71): a recent line names its subcategory's path, as the register does. */
    @Test fun aRecentLineNamesItsSubcategory() {
        EnglishWords.install()
        val budget = JSONObject().put("categories", org.json.JSONArray().put(JSONObject().put("id", "food").put("name", "Groceries").put("group", "Everyday")))
            .put("subcategories", org.json.JSONArray().put(JSONObject().put("id", "produce").put("categoryId", "food").put("name", "Produce")))
        val answer = JSONObject("""{"payees":[],"detail":{"name":"Market","count":3,"total":-1700,"recent":[
            {"transactionId":"a","date":"2026-12-05","accountId":"cash","lines":1,"categoryId":"food","subcategoryId":"produce","unassigned":false,"needsCategory":false,"amount":-1000},
            {"transactionId":"b","date":"2026-12-01","accountId":"cash","lines":1,"categoryId":"food","subcategoryId":null,"unassigned":false,"needsCategory":false,"amount":-500},
            {"transactionId":"c","date":"2026-11-30","accountId":"cash","lines":2,"categoryId":"food","subcategoryId":null,"unassigned":false,"needsCategory":false,"amount":-200},
            {"transactionId":"d","date":"2026-11-29","accountId":"cash","lines":1,"categoryId":null,"subcategoryId":null,"unassigned":false,"needsCategory":true,"amount":-100}],
          "usage":{"transactions":3,"schedules":0,"rules":0}}}""")
        val detail = payees(answer, budget).detail!!
        assertEquals(3, detail.count)
        assertEquals(-1700, detail.total)
        assertEquals(listOf("a", "b", "c", "d"), detail.recent.map { it.id })
        assertEquals(listOf(subcategoryPath("Groceries", "Produce"), "Groceries", null, null), detail.recent.map { it.categoryName })
        assertEquals(2, detail.recent[2].splits)
        assertEquals("", detail.recent[3].categoryId)
        assertTrue(detail.recent[3].needsCategory)
    }

    // What a rule would change is the engine's payeeRulePreview now (payee_rules.rs and its tests, brief 03b).
    @Test fun bankTextIsNormalizedAsTheRulesReadIt() {
        assertEquals("pos amzn mktp 123", PayeeRules.normalize("POS*AMZN  MKTP-123"))
    }
}
