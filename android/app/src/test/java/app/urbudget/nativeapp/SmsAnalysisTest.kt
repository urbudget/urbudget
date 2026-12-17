package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.smsEditable
import app.urbudget.nativeapp.ui.smsEdited
import app.urbudget.nativeapp.ui.rows
import app.urbudget.nativeapp.ui.smsBankIds
import app.urbudget.nativeapp.ui.smsChanged
import app.urbudget.nativeapp.ui.smsOwnName
import app.urbudget.nativeapp.ui.smsBankKey
import app.urbudget.nativeapp.ui.SmsSameName
import app.urbudget.nativeapp.ui.smsSameName
import app.urbudget.nativeapp.ui.smsSameTransaction
import app.urbudget.nativeapp.ui.smsSort
import app.urbudget.nativeapp.ui.SmsShownLabel
import app.urbudget.nativeapp.ui.smsDecisions
import app.urbudget.nativeapp.ui.smsShownLabel
import app.urbudget.nativeapp.ui.smsEditorPick
import app.urbudget.nativeapp.ui.smsReviewPick
import app.urbudget.nativeapp.ui.ReviewSubcategory
import app.urbudget.nativeapp.ui.SmsRowNames
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class SmsAnalysisTest {
    private fun message(sender: String = "Bank", body: String = "Purchase card *1234") = BankSms(smsId(sender, 1000, body), sender, 1000, body)
    private val accounts = listOf("visa" to "Bank Visa - 4417 (50,000)", "checking" to "ANB Checking - 0091 (SAR)", "savings" to "Savings")
    private fun item(sms: BankSms, transaction: JSONObject?, disposition: String = "transaction") = JSONObject()
        .put("sourceIds", JSONArray().put(sms.id)).put("disposition", disposition).put("skip", if (disposition == "ignore") "code" else JSONObject.NULL)
        .put("note", "Note").put("evidence", JSONArray()).put("unsure", JSONArray().put("date")).put("transaction", transaction ?: JSONObject.NULL)
    private fun purchase(ref: String?, amount: String? = "-12.34", kind: String = "expense", other: String? = null) = JSONObject()
        .put("date", "2026-10-28").put("amount", amount ?: JSONObject.NULL).put("currency", if (amount == null) "EUR" else "SAR").put("writtenAmount", "12.34")
        .put("payee", "Shop").put("memo", "").put("kind", kind).put("accountRef", ref ?: JSONObject.NULL).put("otherRef", other ?: JSONObject.NULL).put("categoryId", JSONObject.NULL)

    @Test fun exactMoneyRejectsRoundingZeroGroupingAndOverflow() {
        listOf("0", "-0.00", "1.001", "1,000", "1e2", "NaN", "10000000000.01", "--1").forEach { assertNull(it, smsCents(it)) }
        assertEquals(-1L, smsCents("-0.01")); assertEquals(1_000_000_000_000L, smsCents("10000000000"))
        assertEquals("-12.30", smsDecimal(-1230)); assertEquals("0.05", smsDecimal(5)); assertEquals(-1230L, smsCents(smsDecimal(-1230)))
    }
    @Test fun fingerprintsKeepDistinctPurchasesAndNormalizeProviderFormatting() {
        assertEquals(smsId("BANK", 1000, "a\r\nb"), smsId("bank", 1000, "a\nb"))
        assertEquals(smsSenderKey("+966 (50) 123-4567"), smsSenderKey("+966501234567"))
        assertNotEquals(smsId("bank", 1000, "a"), smsId("bank", 1001, "a"))
        assertNotEquals(smsId("bank", 1000, "a"), smsId("other", 1000, "a"))
    }
    @Test fun aPersonsNumberIsToldApartFromABanksNameOrShortCode() {
        assertTrue(smsPersonal("+966 50 123 4567")); assertFalse(smsPersonal("ANB")); assertFalse(smsPersonal("3323")); assertFalse(smsPersonal("AlRajhiBank"))
    }
    @Test fun draftsRestoreOnlyIfEveryOriginalMessageStillExistsAndKeepTheUsersChoices() {
        val sms = message(); val batch = SmsBatch(listOf(sms), JSONObject("{\"items\":[]}"), mapOf(0 to false), setOf(0))
        val saved = batch.saved(); assertFalse(saved.contains(sms.body))
        val waiting = { ids: List<String> -> listOf(sms).filter { it.id in ids } }
        val restored = SmsBatch.restore(saved, waiting)!!
        assertEquals(sms, restored.messages.single()); assertEquals(mapOf(0 to false), restored.ticked); assertEquals(setOf(0), restored.dismissed)
        assertNull(SmsBatch.restore(saved) { emptyList() }); assertNull(SmsBatch.restore("broken", waiting))
        // A draft from the earlier review has no version and isn't shown.
        assertNull(SmsBatch.restore(JSONObject().put("ids", JSONArray().put(sms.id)).put("analysis", JSONObject()).toString(), waiting))
    }
    @Test fun aReviewGrowsBatchByBatchAndEveryChoiceKeepsItsItem() {
        val first = message(); val second = BankSms(smsId("Bank", 2, "Code 1234"), "Bank", 2, "Code 1234")
        fun read(sms: BankSms) = JSONObject().put("items", JSONArray().put(JSONObject().put("sourceIds", JSONArray().put(sms.id)).put("disposition", "ignore")))
        val grown = SmsBatch(listOf(first), read(first), mapOf(0 to false), setOf(0)).plus(listOf(second), read(second))
        assertEquals(listOf(first, second), grown.messages)
        assertEquals(listOf(first.id, second.id), grown.analysis.rows("items").map { it.getJSONArray("sourceIds").getString(0) })
        assertEquals(mapOf(0 to false), grown.ticked); assertEquals(setOf(0), grown.dismissed)
    }
    @Test fun aCardIsTheRememberedAccountFirstThenTheOneAccountWhoseNameCarriesItsDigits() {
        val none = SmsAccounts(accounts, JSONArray())
        assertEquals("visa" to SmsAccountSource.Name, none.find("anb", "VISA Card:4417"))
        assertEquals("checking" to SmsAccountSource.Name, none.find("anb", "***0091"))
        assertNull(none.find("anb", "3358")); assertNull(none.find("anb", null)); assertNull(none.find("anb", "**12"))
        // Digits in another script name the same card.
        assertEquals("visa" to SmsAccountSource.Name, none.find("bank", "****٤٤١٧")); assertEquals("4417", smsRefKey("٤٤١٧"))
        val remembered = SmsAccounts(accounts, smsRememberCard(JSONArray(), "anb", "3358", "savings"))
        assertEquals("savings" to SmsAccountSource.Remembered, remembered.find("ANB", "مدى أثير:3358"))
        assertNull(remembered.find("OtherBank", "3358"))
        // Two accounts carrying the digits can't be told apart; one open account is the only choice.
        assertNull(SmsAccounts(listOf("a" to "Visa 4417", "b" to "Old Visa 4417"), JSONArray()).find("anb", "4417"))
        assertNull(SmsAccounts(listOf("a" to "Visa (50,000)", "b" to "Savings"), JSONArray()).find("anb", "5000"))
        assertEquals("a" to SmsAccountSource.Only, SmsAccounts(listOf("a" to "Everyday"), JSONArray()).find("anb", null))
        // A remembered card whose account closed falls back to matching.
        assertNull(SmsAccounts(accounts.filter { it.first != "savings" }, smsRememberCard(JSONArray(), "anb", "3358", "savings")).find("anb", "3358"))
    }
    @Test fun rememberingACardReplacesItForItsSenderOnly() {
        var mappings = smsRememberCard(JSONArray(), "Bank", "*1234", "main")
        mappings = smsRememberCard(mappings, "BANK", "card 1234", "card")
        assertEquals(1, mappings.length()); assertEquals("card", mappings.getJSONObject(0).getString("accountId"))
        mappings = smsRememberCard(mappings, "Other", "*1234", "other")
        assertEquals(2, mappings.length())
        // The other side of a card's transfers is remembered beside its account, and replaced on its own.
        mappings = smsRememberCard(mappings, "Bank", "*1234", "checking", SmsForTransfer)
        mappings = smsRememberCard(mappings, "Bank", "1234", "savings", SmsForTransfer)
        assertEquals(3, mappings.length()); assertEquals("card", SmsAccounts(listOf("card" to "Visa", "savings" to "Savings"), mappings).find("Bank", "1234")?.first)
        assertThrows(IllegalArgumentException::class.java) { smsRememberCard(mappings, "Bank", " ", "main") }
    }
    @Test fun itemsResolveTheirAccountsAndSayWhatTheUserStillGives() {
        val messages = listOf("Visa 4417 SAR 12.34", "mada 3358 SAR 12.34", "Visa 4417 EUR 12.34", "***0091 to card 4417", "OTP 1234").map { message(body = it) }
        val analysis = JSONObject().put("items", JSONArray()
            .put(item(messages[0], purchase("4417"))).put(item(messages[1], purchase("3358"))).put(item(messages[2], purchase("4417", amount = null)))
            .put(item(messages[3], purchase("***0091", kind = "transfer", other = "4417"))).put(item(messages[4], null, "ignore")))
        val batch = SmsBatch(messages, analysis)
        val items = batch.items(SmsAccounts(accounts, JSONArray()))
        assertEquals(listOf(null, "account", "amount", null, null), items.map { it.needs })
        assertEquals(listOf("visa", "", "visa", "checking"), items.take(4).map { it.transaction!!.optString("accountId") })
        assertEquals("visa", items[3].transaction!!.getString("transferAccountId"))
        assertNotNull(items[1].card); assertNull(items[0].card); assertNull(items[4].transaction)
        assertEquals(setOf("date"), items[0].unsure)
        val resolved = batch.resolved(items).getJSONArray("items")
        assertEquals("visa", resolved.getJSONObject(0).getJSONObject("transaction").getString("accountId"))
        assertTrue(resolved.getJSONObject(1).getJSONObject("transaction").isNull("accountId"))
        assertTrue(resolved.getJSONObject(0).getJSONObject("transaction").isNull("transferAccountId"))
        // The draft itself keeps only what the user chose; matching is redone each time.
        assertFalse(batch.analysis.getJSONArray("items").getJSONObject(0).getJSONObject("transaction").has("accountId"))
    }
    @Test fun aCardTheUserDoesntAddIsSettledAndARowTheyWontAddWaitsForNothing() {
        val messages = listOf("mada 3358 SAR 12.34", "mada 3358 SAR 5.00", "Visa 4417 EUR 12.34", "Visa 4417 SAR 1.00").map { message(body = it) }
        val analysis = JSONObject().put("items", JSONArray().put(item(messages[0], purchase("3358"))).put(item(messages[1], purchase("3358")))
            .put(item(messages[2], purchase("4417", amount = null))).put(item(messages[3], purchase("4417"))))
        val skipping = SmsAccounts(accounts, smsRememberCard(JSONArray(), "Bank", "3358", SmsSkipCard))
        val batch = SmsBatch(messages, analysis)
        val items = batch.items(skipping)
        // The card's texts are settled like codes, with nothing left to choose.
        assertEquals(listOf("ignore", "ignore", "transaction", "transaction"), items.map { it.disposition })
        assertEquals(listOf("card", "card"), items.take(2).map { it.skip })
        assertNull(items[0].needs); assertNull(items[0].card); assertNull(skipping.find("Bank", "3358"))
        // A row still waiting for its amount that the user won't add waits for nothing.
        val sorted = smsSort(batch.copy(dismissed = setOf(2)), items, emptyMap())
        assertTrue(sorted.waiting.isEmpty())
        assertEquals(listOf(0, 1, 2), sorted.skipped.map { it.index }); assertEquals(listOf(3), sorted.ready.map { it.index })
        assertEquals(listOf(2), smsSort(batch, items, emptyMap()).waiting.map { it.index })
    }
    @Test fun theEditorsRecordComesBackAsTheUsersTransaction() {
        val sms = message(body = "Visa 4417 SAR 12.34"); val other = message(body = "Multiple purchases")
        val batch = SmsBatch(listOf(sms, other), JSONObject().put("items", JSONArray().put(item(sms, purchase("4417"))).put(item(other, null, "unclear").put("skip", JSONObject.NULL))), dismissed = setOf(1))
        val items = batch.items(SmsAccounts(accounts, JSONArray()))
        val record = smsEditable(items[0], "SAR")
        assertEquals(-1234L, record.getLong("amount")); assertEquals("visa", record.getString("accountId"))
        record.put("amount", -1500L).put("payee", "Shop & Co").getJSONArray("splits").getJSONObject(0).put("categoryId", "food")
        val budget = JSONObject().put("currency", "SAR").put("accounts", JSONArray())
        val edited = smsEdited(batch, items[0], record, budget).analysis.getJSONArray("items").getJSONObject(0)
        val t = edited.getJSONObject("transaction")
        assertEquals("-15.00", t.getString("amount")); assertEquals("15.00", t.getString("writtenAmount")); assertEquals("food", t.getString("categoryId"))
        assertEquals("visa", t.getString("accountId")); assertEquals("4417", t.getString("accountRef")); assertEquals(0, edited.getJSONArray("unsure").length())
        assertFalse(t.has("unassigned"))
        // Unassigned picked for the purchase is kept, so it's taken from Unassigned rather than left
        // waiting for a category, and the editor opens on it again.
        record.getJSONArray("splits").getJSONObject(0).put("categoryId", JSONObject.NULL).put("unassigned", true)
        val pot = smsEdited(batch, items[0], record, budget)
        val potT = pot.analysis.getJSONArray("items").getJSONObject(0).getJSONObject("transaction")
        assertTrue(potT.isNull("categoryId")); assertTrue(potT.getBoolean("unassigned"))
        val again = smsEditable(pot.items(SmsAccounts(accounts, JSONArray()))[0], "SAR").getJSONArray("splits").getJSONObject(0)
        assertTrue(again.getBoolean("unassigned"))
        // Entering a message the assistant couldn't read makes it a transaction, ticked and no longer dismissed.
        val entered = smsEdited(batch, items[1], smsEditable(items[1], "SAR").put("accountId", "checking").put("amount", 5000L).put("payee", "Refund"), budget)
        val made = entered.analysis.getJSONArray("items").getJSONObject(1)
        assertEquals("transaction", made.getString("disposition")); assertTrue(made.isNull("skip"))
        assertEquals("income", made.getJSONObject("transaction").getString("kind")); assertEquals("SAR", made.getJSONObject("transaction").getString("currency"))
        assertEquals(true, entered.ticked[1]); assertFalse(1 in entered.dismissed)
    }
    @Test fun aSplitMadeInTheEditorIsKeptLineByLineAndComesBackToIt() {
        val sms = message(body = "Visa 4417 SAR 12.34")
        val batch = SmsBatch(listOf(sms), JSONObject().put("items", JSONArray().put(item(sms, purchase("4417").put("categoryId", "food")))))
        val items = batch.items(SmsAccounts(accounts, JSONArray()))
        val budget = JSONObject().put("currency", "SAR").put("accounts", JSONArray())
        // As the transaction form saves a split: signed shares, Ready to Assign apart from no category, and a line left at nothing.
        fun line(category: String?, cents: Long, memo: String = "", unassigned: Boolean = false) =
            JSONObject().put("categoryId", category ?: JSONObject.NULL).put("amount", cents).put("memo", memo).put("unassigned", unassigned)
        val record = smsEditable(items[0], "SAR").put("splits", JSONArray().put(line("food", -1000, "Lunch")).put(line(null, -234)).put(line("home", 0)))
        val (fields, category) = smsChanged(items[0], record)
        // Split, there's no one category to learn or count against the reading.
        assertEquals(emptySet<String>() to "food", fields to category)
        val edited = smsEdited(batch, items[0], record, budget)
        val t = edited.analysis.getJSONArray("items").getJSONObject(0).getJSONObject("transaction")
        assertTrue(t.isNull("categoryId"))
        assertEquals(listOf(Triple("-10.00", "food", "Lunch"), Triple("-2.34", "", "")),
            t.getJSONArray("splits").let { a -> (0 until a.length()).map { a.getJSONObject(it).let { l -> Triple(l.getString("amount"), l.optString("categoryId").takeUnless { l.isNull("categoryId") }.orEmpty(), l.getString("memo")) } } })
        // The row shows it split, and the editor opens on the same lines.
        val again = edited.items(SmsAccounts(accounts, JSONArray()))[0]
        assertEquals(2, again.splits.size)
        val reopened = smsEditable(again, "SAR").getJSONArray("splits")
        assertEquals(listOf(-1000L, -234L), (0 until reopened.length()).map { reopened.getJSONObject(it).getLong("amount") })
        assertEquals(listOf("food", null), (0 until reopened.length()).map { reopened.getJSONObject(it).let { l -> if (l.isNull("categoryId")) null else l.getString("categoryId") } })
        // Back to one line, it's that line's category again.
        val one = smsEditable(again, "SAR").put("splits", JSONArray().put(line("home", -1234)).put(line(null, 0)))
        assertEquals(setOf("category") to "home", smsChanged(again, one))
        val unsplit = smsEdited(edited, again, one, budget).analysis.getJSONArray("items").getJSONObject(0).getJSONObject("transaction")
        assertFalse(unsplit.has("splits")); assertEquals("home", unsplit.getString("categoryId"))
    }
    @Test fun aSplitThatNoLongerFitsItsRowIsDroppedRatherThanSentOn() {
        val sms = message(body = "Visa 4417 SAR 12.34")
        fun reading(splits: JSONArray, change: (JSONObject) -> Unit = {}) = SmsBatch(listOf(sms), JSONObject().put("items", JSONArray()
            .put(item(sms, purchase("4417").put("splits", splits).also(change))))).let { b -> b to b.items(SmsAccounts(accounts, JSONArray())) }
        fun lines(vararg amounts: String) = JSONArray(amounts.map { JSONObject().put("amount", it).put("categoryId", JSONObject.NULL) })
        val (fits, fitting) = reading(lines("-10.00", "-2.34")) { it.put("categoryId", "food") }
        assertEquals(2, fitting[0].splits.size)
        // A category beside the lines is the lines'.
        assertTrue(fits.resolved(fitting).getJSONArray("items").getJSONObject(0).getJSONObject("transaction").isNull("categoryId"))
        // Another amount since, or a transfer now: the lines go, and the import never sees them.
        for ((batch, items) in listOf(reading(lines("-10.00", "-2.00")), reading(lines("-10.00", "-2.34")) { it.put("kind", "transfer").put("transferAccountId", "savings") }, reading(lines("-12.34")))) {
            assertTrue(items[0].splits.isEmpty())
            assertFalse(batch.resolved(items).getJSONArray("items").getJSONObject(0).getJSONObject("transaction").has("splits"))
        }
    }
    @Test fun sendingIsAllowedOncePerProviderAndModel() {
        val connection = JSONObject().put("provider", "anthropic").put("model", "claude-x")
        val saved = smsConsent(connection)
        assertTrue(smsConsented(saved, connection))
        assertFalse(smsConsented(saved, JSONObject().put("provider", "anthropic").put("model", "claude-y")))
        assertFalse(smsConsented(saved, JSONObject().put("provider", "openai").put("model", "claude-x")))
        assertFalse(smsConsented(null, connection))
        // Given when reading only happened on a tap: asked again now the page reads by itself.
        assertFalse(smsConsented("""{"provider":"anthropic","model":"claude-x"}""", connection))
    }
    @Test fun anMmsIsReadOnlyWhenItIsNothingButText() {
        assertEquals("Purchase SAR 12.00", smsMmsText(listOf("application/smil" to null, "text/plain" to "Purchase ", "text/plain" to "SAR 12.00")))
        assertNull(smsMmsText(listOf("text/plain" to "Your statement", "image/jpeg" to null)))
        assertNull(smsMmsText(listOf("application/smil" to null)))
        assertNull(smsMmsText(emptyList()))
        // A short code's latest text is shown to recognise it by, never the code in it; an amount stays.
        assertEquals("Your code is •••••• for SAR 120.50 at Shop", smsPreviewText("Your code is 482193\nfor SAR 120.50  at Shop"))
        assertEquals("رمز: ••••", smsPreviewText("رمز: ٤٨٢١"))
    }

    @Test fun aTextMatchesWhatsThereOnlyOnTheSameDayInTheSameAccountUnlessAnotherTextHasIt() {
        val text = JSONObject().put("date", "2026-10-29").put("accountId", "card").put("payee", "HungerStation")
        fun there(date: String = "2026-10-29", account: String = "card", ids: List<String> = listOf("bank:from-a-file")) =
            JSONObject().put("date", date).put("accountId", account).put("payee", "Adam Pharmacy").put("bankImportIds", JSONArray(ids))
        // The engine's id for the text "sms:earlier" imported into "card".
        val claimed = smsBankIds("card", listOf("sms:earlier"))
        assertEquals(setOf("bank:5df1d97bb416496bf74f6c926b501649419dea6d387197deba1c701345e464c5"), claimed)
        assertTrue(smsSameTransaction(text, there(), claimed))
        assertFalse(smsSameTransaction(text, there(date = "2026-10-31"), claimed))
        assertFalse(smsSameTransaction(text, there(account = "checking"), claimed))
        assertFalse(smsSameTransaction(text, there(ids = claimed.toList()), claimed))
        // A card payment the user entered from the current account is the same transfer as the card's text.
        val payment = JSONObject(text.toString()).put("transferAccountId", "checking")
        assertTrue(smsSameTransaction(payment, there(account = "checking").put("transferAccountId", "card"), claimed))
        assertFalse(smsSameTransaction(payment, there(account = "checking").put("transferAccountId", "savings"), claimed))
    }

    @Test fun aTransfersOtherAccountIsTheOneTheBudgetHasThenTheUsersChoiceThenTheAssistantsThenTheUsualOne() {
        fun moved(id: String, date: String, from: String, to: String, cents: Long) =
            JSONObject().put("id", id).put("date", date).put("accountId", from).put("transferAccountId", to).put("amount", cents)
        // The card paid from checking three times, the second entered on the card's side; a split part into savings.
        val sides = smsTransferSides(JSONObject().put("transactions", JSONArray().put(moved("a", "2026-08-31", "checking", "visa", -700_000))
            .put(moved("b", "2026-09-30", "visa", "checking", 955_784)).put(moved("c", "2026-10-28", "checking", "visa", -323_233))
            .put(JSONObject().put("id", "d").put("date", "2026-07-01").put("accountId", "checking").put("amount", -1000L)
                .put("splits", JSONArray().put(JSONObject().put("amount", -1000L).put("transferAccountId", "savings"))))))
        assertEquals(8, sides.size)
        assertTrue(SmsTransferSide("visa", "checking", 323_233, "2026-10-28") in sides)
        assertTrue(SmsTransferSide("savings", "checking", 1000, "2026-07-01") in sides)
        val plain = SmsAccounts(accounts, JSONArray(), transfers = sides)
        // Entered already: the other side of the transfer the budget has, a day or two apart.
        assertEquals("checking" to SmsAccountSource.Budget, plain.other("anb", "4417", null, null, "visa", 323_233, "2026-10-30"))
        // A new payment: the account that paid the card the last three times.
        assertEquals("checking" to SmsAccountSource.Usual, plain.other("anb", "4417", null, null, "visa", 50_000, "2026-11-03"))
        // Not for money the other way, nor for a text naming an account the phone can't find.
        assertNull(plain.other("anb", "4417", null, null, "visa", -50_000, "2026-11-03"))
        assertNull(plain.other("anb", "0091", "0044", null, "checking", -50_000, "2026-11-03"))
        // The assistant names it from what the text says it is; the user's choice for the card comes first.
        assertEquals("savings" to SmsAccountSource.Assistant, plain.other("anb", "0091", "0044", "SAVINGS", "checking", -50_000, "2026-11-03"))
        val chosen = SmsAccounts(accounts, smsRememberCard(JSONArray(), "anb", "4417", "savings", SmsForTransfer), transfers = sides)
        assertEquals("savings" to SmsAccountSource.Remembered, chosen.other("ANB", "VISA Card:4417", null, "ANB Checking - 0091 (SAR)", "visa", 50_000, "2026-11-03"))
        // The digits a text names still win, and the card itself is still the card.
        assertEquals("visa" to SmsAccountSource.Name, chosen.other("anb", "0091", "4417", "Savings", "checking", -50_000, "2026-11-03"))
        assertEquals("visa", chosen.find("anb", "4417")?.first)
        // A transfer the phone places goes to the ready list with what it was found from; one it can't waits under its card.
        val texts = listOf("Card Payment VISA Card:4417 SAR 500", "Murabaha 0044 from 0091 SAR 500").map { message(sender = "anb", body = it) }
        val batch = SmsBatch(texts, JSONObject().put("items", JSONArray().put(item(texts[0], purchase("4417", "500.00", "transfer"))).put(item(texts[1], purchase("0091", "-500.00", "transfer", "0044")))))
        val items = batch.items(SmsAccounts.of(JSONObject().put("accounts", JSONArray(accounts.map { (id, name) -> JSONObject().put("id", id).put("name", name) }))
            .put("transactions", JSONArray()), JSONArray(), emptyMap()))
        assertEquals(listOf("transfer", "transfer"), items.map { it.needs })
        assertNotEquals(items[0].transfer, items[1].transfer)
        val placed = batch.items(plain)
        assertEquals(listOf(null, "transfer"), placed.map { it.needs })
        assertEquals("checking", placed[0].transaction!!.getString("transferAccountId")); assertTrue(placed[0].otherGuessed)
    }

    @Test fun depositsTheBankNumbersAfreshAreAnsweredOnceAndRememberedForTheirFormat() {
        val texts = (44..46).map { message(sender = "anb", body = "SAR 500 from 0091 to your term deposit 00$it") }
        fun placement(i: Int, template: String?) = item(texts[i], purchase("0091", "-500.00", "transfer", "00${44 + i}"))
            .put("note", "Transfer to term deposit").apply { template?.let { put("template", it) } }
        val batch = SmsBatch(texts, JSONObject().put("items", JSONArray().put(placement(0, null)).put(placement(1, "tdeposit")).put(placement(2, "tdeposit"))))
        val waiting = batch.items(SmsAccounts(accounts, JSONArray()))
        // One question for all three, though each names its own deposit.
        assertEquals(listOf("transfer", "transfer", "transfer"), waiting.map { it.needs }); assertEquals(1, waiting.map { it.transfer }.distinct().size)
        // Nothing names them all but the format that read them: that's what the answer is kept for.
        assertEquals(listOf("tdeposit" to SmsForFormat), smsOtherKeys(waiting))
        val mappings = smsOtherKeys(waiting).fold(JSONArray()) { kept, (ref, kind) -> smsRememberCard(kept, "anb", ref, "savings", kind) }
        val next = batch.items(SmsAccounts(accounts, mappings))
        assertEquals(listOf("transfer", null, null), next.map { it.needs }); assertEquals(SmsAccountSource.Remembered, next[2].otherSource)
        assertEquals("savings", next[2].transaction!!.getString("transferAccountId"))
        // A card's payments that name no other account are kept for the card; transfers all naming one account, for its digits.
        val payments = listOf("Card Payment VISA Card:4417 SAR 5", "Card Payment VISA Card:4417 SAR 6").map { message(sender = "anb", body = it) }
        val paid = SmsBatch(payments, JSONObject().put("items", JSONArray(payments.map { item(it, purchase("4417", "5.00", "transfer")) }))).items(SmsAccounts(accounts, JSONArray()))
        assertEquals(listOf("4417" to SmsForTransfer), smsOtherKeys(paid))
        assertEquals(listOf("0044" to ""), smsOtherKeys(waiting.take(1)))
    }

    @Test fun moneyFromANameTheUserMadeATransferIsATransferWithThatAccountNextTime() {
        val sms = message(sender = "anb", body = "حوالة واردة بـ:SAR 10129.47 من:AHMAD S HORANIEH إلى:0091")
        val income = purchase("0091", amount = "10129.47", kind = "income").put("payee", "Ahmad S Horanieh")
        val batch = SmsBatch(listOf(sms), JSONObject().put("items", JSONArray().put(item(sms, income))))
        val before = batch.items(SmsAccounts(accounts, JSONArray()))[0]
        // Made a transfer from savings in the editor: the bank's name for the account holder is what's remembered.
        val record = smsEditable(before, "SAR").put("transferAccountId", "savings").put("payee", "")
        assertEquals("Ahmad S Horanieh", smsOwnName(before, record))
        // A transfer has no payee or category for a format to learn.
        assertEquals(emptySet<String>(), smsChanged(before, record).first)
        val mappings = smsRememberCard(JSONArray(), sms.sender, "Ahmad S Horanieh", "savings", SmsForOwn)
        val after = batch.items(SmsAccounts(accounts, mappings))[0]
        assertEquals("transfer", after.transaction!!.getString("kind")); assertEquals("savings", after.transaction!!.getString("transferAccountId"))
        assertTrue(after.transaction!!.isNull("categoryId")); assertNull(after.needs); assertEquals(SmsAccountSource.Remembered, after.otherSource)
        // The name in a template's capitals is the same person; another sender's isn't; a transfer has none to remember.
        assertEquals("savings", SmsAccounts(accounts, mappings).own("ANB", "AHMAD  S HORANIEH"))
        assertNull(SmsAccounts(accounts, mappings).own("Other", "Ahmad S Horanieh"))
        assertNull(smsOwnName(after, smsEditable(after, "SAR")))
    }

    @Test fun aStartIsAWholeDayOrTheMomentNewMessagesBegan() {
        val day = SmsStart("date", "2026-10-03")
        val midnight = java.time.LocalDate.parse("2026-10-03").atStartOfDay(java.time.ZoneId.systemDefault()).toInstant().toEpochMilli()
        // A text at 01:22 on the start day is collected: "Since 3 Oct" holds all of 3 Oct.
        assertEquals(midnight, day.since()); assertEquals(day, SmsStart.of(midnight))
        assertEquals(SmsStart("now", "2026-10-03"), SmsStart.of(midnight + 70_638_000))
        assertEquals("all", SmsStart.of(0).mode); assertEquals(0L, SmsStart("all", "2026-10-03").since())
        assertEquals(1234L, SmsStart("now", "2026-10-03").since(now = 1234L))
        assertTrue(day.valid); assertFalse(SmsStart("date", java.time.LocalDate.now().plusDays(1).toString()).valid); assertFalse(SmsStart("date", "").valid)
    }
    @Test fun anEmptyBudgetCollectsTwoMonthsANewOneNewMessagesAndOneWithHistoryAMonthButNotBeforeItBegins() {
        val today = java.time.LocalDate.parse("2026-11-02")
        fun budget(vararg dates: String, archived: Boolean = false) = JSONObject()
            .put("accounts", JSONArray().put(JSONObject().put("id", "a").put("archived", archived)))
            .put("transactions", JSONArray(dates.map { JSONObject().put("accountId", "a").put("date", it) }))
        // Balances entered as they are now: earlier texts are already in them.
        assertEquals(SmsStart("now", "2026-11-02"), SmsStart.suggested(budget(), today))
        assertEquals(SmsStart("now", "2026-11-02"), SmsStart.suggested(budget("2026-12-01"), today))
        // No accounts to hold a balance: the texts set them up and fill them.
        assertEquals(SmsStart("date", "2026-09-02"), SmsStart.suggested(budget("2026-10-20", archived = true), today))
        assertEquals(SmsStart("date", "2026-09-02"), SmsStart.suggested(JSONObject(), today))
        assertEquals(SmsStart("date", "2026-10-20"), SmsStart.suggested(budget("2026-10-20", "2026-10-25"), today))
        assertEquals(SmsStart("date", "2026-10-03"), SmsStart.suggested(budget("2024-12-13"), today))
    }
    @Test fun aTransactionFromBeforeItsAccountsRecordsIsNotTickedToAdd() {
        val budget = JSONObject().put("accounts", JSONArray(listOf("visa", "checking", "savings").map { JSONObject().put("id", it) }))
            .put("transactions", JSONArray().put(JSONObject().put("accountId", "visa").put("date", "2026-10-20"))
                .put(JSONObject().put("accountId", "savings").put("transferAccountId", "checking").put("date", "2026-10-25")))
        val starts = smsStarts(budget, today = "2026-11-02")
        assertEquals(mapOf("visa" to "2026-10-20", "checking" to "2026-10-25", "savings" to "2026-10-25"), starts)
        // An account with nothing in it yet starts today.
        assertEquals("2026-11-02", smsStarts(budget.put("transactions", JSONArray()), today = "2026-11-02")["visa"])
        val messages = listOf("Visa 4417 SAR 12.34", "***0091 SAR 12.34", "Visa 4417 SAR 9.00").map { message(body = it) }
        fun on(date: String, ref: String) = purchase(ref).put("date", date)
        val batch = SmsBatch(messages, JSONObject().put("items", JSONArray().put(item(messages[0], on("2026-10-19", "4417")))
            .put(item(messages[1], on("2026-10-28", "***0091"))).put(item(messages[2], on("2026-10-20", "4417")))))
        val items = batch.items(SmsAccounts(accounts, JSONArray(), starts))
        assertEquals(listOf(true, false, false), items.map { it.early })
        assertEquals(listOf(false, true, true), items.map { it.tickedIn(batch) })
        // The user can still add it, and without starts nothing is held back.
        assertTrue(items[0].tickedIn(batch.copy(ticked = mapOf(0 to true))))
        assertFalse(batch.items(SmsAccounts(accounts, JSONArray())).any { it.early })
    }
    @Test fun collectingCarriesOnRightAfterTheLastTextHandled() {
        val handled = java.time.LocalDate.parse("2026-11-02").atTime(7, 47).atZone(java.time.ZoneId.systemDefault()).toInstant().toEpochMilli()
        val after = SmsStart.after(handled)
        assertEquals(SmsStart("after", "2026-11-02", handled), after)
        // Nothing handled is read again, and nothing after it is missed.
        assertEquals(handled + 1, after.since()); assertTrue(after.valid)
        assertEquals(after, SmsStart.of(handled + 1, handled))
        // Once a newer text is handled, the saved start reads back as the moment it is.
        assertEquals("now", SmsStart.of(handled + 1, handled + 60_000).mode)
    }
    @Test fun eachAccountSaysWhereItsBankDataAndReconcilingEnd() {
        fun t(account: String, date: String, status: String = "uncleared", bank: Boolean = false, transfer: String? = null, transferStatus: String? = null) = JSONObject()
            .put("accountId", account).put("date", date).put("status", status).put("bankImportIds", JSONArray(if (bank) listOf("bank:x") else emptyList()))
            .put("transferAccountId", transfer ?: JSONObject.NULL).put("transferStatus", transferStatus ?: JSONObject.NULL)
        val budget = JSONObject().put("accounts", JSONArray(listOf("anb" to "Everyday", "visa" to "Visa", "cash" to "Cash", "old" to "Old").map { (id, name) ->
            JSONObject().put("id", id).put("name", name).put("archived", id == "old") }))
            .put("transactions", JSONArray(listOf(
                t("anb", "2026-10-20", bank = true), t("anb", "2026-11-01", bank = true), t("anb", "2026-10-28", status = "reconciled"),
                t("anb", "2026-12-01", bank = true), t("cash", "2026-10-30"), t("anb", "2026-10-29", transfer = "visa", transferStatus = "reconciled"),
                t("old", "2026-10-31", bank = true))))
        val marks = smsAccountMarks(budget, today = "2026-11-02")
        // A scheduled transaction isn't bank data yet; an account with neither, or archived, isn't listed.
        assertEquals(listOf(SmsAccountMark("anb", "Everyday", "2026-11-01", "2026-10-28"), SmsAccountMark("visa", "Visa", null, "2026-10-29")), marks)
        assertEquals("2026-11-01", marks[0].day); assertEquals("2026-10-29", marks[1].day)
    }
    @Test fun readingSaysItsRequestsAndTimeOnceThereIsAPace() {
        assertEquals(SmsReadingSize(205, 2, null), smsReadingSize(205, null))
        // 700 ms a text, from the budget's last full request: 2,913 texts are 15 requests, about 34 minutes.
        assertEquals(SmsReadingSize(2_913, 15, 34), smsReadingSize(2_913, 700))
        assertEquals(1, smsReadingSize(3, 700).minutes); assertEquals(SmsReadingSize(0, 0, null), smsReadingSize(0, 700))
        // With learned formats a request carries more than it reads in full: the minutes say how long, the requests only without them.
        assertEquals(SmsReadingSize(631, 0, 4), smsReadingSize(631, 321, learned = true))
        assertEquals(SmsReadingSize(631, 4, null), smsReadingSize(631, null, learned = true))
    }
    @Test fun addingMovesEachBalanceByItsTransactionsAndATransfersOtherSide() {
        val messages = listOf("Visa 4417 SAR 12.34", "***0091 to card 4417", "mada 3358 SAR 12.34", "Visa 4417 SAR 5.00").map { message(body = it) }
        val batch = SmsBatch(messages, JSONObject().put("items", JSONArray().put(item(messages[0], purchase("4417")))
            .put(item(messages[1], purchase("***0091", kind = "transfer", other = "4417").put("amount", "-100.00")))
            .put(item(messages[2], purchase("3358"))).put(item(messages[3], purchase("4417").put("amount", "-5.00")))))
        val items = batch.items(SmsAccounts(accounts, JSONArray()))
        // A match and an item still needing an account change nothing.
        val changes = smsBalanceChanges(items, listOf(0 to "new", 1 to "new", 2 to "new", 3 to "match:t1"))
        assertEquals(mapOf("visa" to -1_234L + 10_000L, "checking" to -10_000L), changes)
        assertTrue(smsBalanceChanges(items, listOf(3 to "match:t1")).isEmpty())
    }
    @Test fun anAccountMadeForTheReviewHoldsNothingBackAndIsKeptWithIt() {
        val budget = JSONObject().put("accounts", JSONArray(listOf("checking", "cd").map { JSONObject().put("id", it) }))
            .put("transactions", JSONArray().put(JSONObject().put("accountId", "checking").put("date", "2026-10-01")))
        val sms = message(body = "***0091 to deposit 4321")
        val batch = SmsBatch(listOf(sms), JSONObject().put("items", JSONArray().put(item(sms, purchase("***0091", kind = "transfer", other = "4321").put("date", "2026-10-24")))))
        val open = listOf("checking" to "ANB 0091", "cd" to "ANB 4321")
        // A new CD has no transactions, so it starts today and the transfer into it would be held back...
        assertTrue(batch.items(SmsAccounts(open, JSONArray(), batch.starts(budget))).single().early)
        // ...unless it was made for this review, its balance from before these texts.
        val made = batch.copy(fresh = setOf("cd"))
        assertFalse(made.items(SmsAccounts(open, JSONArray(), made.starts(budget))).single().early)
        val restored = SmsBatch.restore(made.saved()) { ids -> listOf(sms).filter { it.id in ids } }!!
        assertEquals(setOf("cd"), restored.fresh); assertEquals(setOf("cd"), restored.only(listOf(0))!!.fresh)
    }
    @Test fun rowsAreNewestFirstAndANewAccountIsNamedForItsSenderAndDigits() {
        val messages = listOf("a", "b", "c").map { message(body = it) }
        val batch = SmsBatch(messages, JSONObject().put("items", JSONArray(listOf("2026-10-03", "2026-10-05", "2026-10-03").mapIndexed { i, day -> item(messages[i], purchase("4417").put("date", day)) })))
        val items = batch.items(SmsAccounts(accounts, JSONArray()))
        assertEquals(listOf(1, 2, 0), app.urbudget.nativeapp.ui.smsNewestFirst(items).map { it.index })
        assertEquals("ANB 4321", app.urbudget.nativeapp.ui.smsAccountName("anb", "***4321"))
        assertEquals("ANB Savings", app.urbudget.nativeapp.ui.smsAccountName(" anb ", "Savings"))
    }
    @Test fun aTemplatesRowsAreCountedAndWhatTheUserChangesInThemIsNamed() {
        val sms = message(body = "Visa 4417 SAR 12.34"); val code = message(body = "Code 1234")
        val batch = SmsBatch(listOf(sms, code), JSONObject().put("items", JSONArray()
            .put(item(sms, purchase("4417")).put("template", "t1").put("raw", "SHOP")).put(item(code, null, "ignore"))))
        assertEquals(1, batch.templated)
        val read = batch.items(SmsAccounts(accounts, JSONArray()))[0]
        assertEquals("t1" to "SHOP", read.template to read.raw)
        assertEquals(emptySet<String>() to null, app.urbudget.nativeapp.ui.smsChanged(read, smsEditable(read, "SAR")))
        val record = smsEditable(read, "SAR").put("payee", "Shop & Co").put("amount", -1500L)
        record.getJSONArray("splits").getJSONObject(0).put("categoryId", "food")
        assertEquals(setOf("payee", "amount", "category") to "food", app.urbudget.nativeapp.ui.smsChanged(read, record))
    }

    @Test fun renamingOneRowRenamesTheOtherRowsWithTheBanksNameButNotOnesTheUserNamed() {
        val texts = (0..4).map { i -> BankSms(smsId(if (i == 4) "Other" else "Bank", 1000L + i, "text $i"), if (i == 4) "Other" else "Bank", 1000L + i, "text $i") }
        fun row(i: Int, payee: String, raw: String?) = item(texts[i], purchase("4417").put("payee", payee)).put("raw", raw ?: JSONObject.NULL)
            .put("note", "Purchase at $payee").put("unsure", JSONArray().put("payee").put("date"))
        val batch = SmsBatch(texts, JSONObject().put("items", JSONArray()
            .put(row(0, "SALON A", "SALON A").put("template", "t1"))
            // The assistant's reading of the same name, with a branch number.
            .put(row(1, "Salon A", "SALON A 0533"))
            // One the user already gave a name of its own, another name, and another bank's.
            .put(row(2, "Barber X", "SALON A")).put(row(3, "Noon", "NOON")).put(row(4, "SALON A", "SALON A"))))
        val items = batch.items(SmsAccounts(accounts, JSONArray()))
        val record = smsEditable(items[0], "SAR").put("payee", "Blade and Fade")
        record.getJSONArray("splits").getJSONObject(0).put("categoryId", "personal")
        val (fields, category) = smsChanged(items[0], record)
        val budget = JSONObject().put("currency", "SAR").put("accounts", JSONArray())
        val after = smsSameName(smsEdited(batch, items[0], record, budget), items[0], fields, "Blade and Fade", category).batch.analysis.getJSONArray("items")
        fun t(i: Int) = after.getJSONObject(i).getJSONObject("transaction")
        assertEquals(listOf("Blade and Fade", "Blade and Fade", "Barber X", "Noon", "SALON A"), (0..4).map { t(it).getString("payee") })
        assertEquals("personal", t(1).getString("categoryId")); assertTrue(t(2).isNull("categoryId"))
        // A row the user split keeps its lines when another row's category changes.
        val split = JSONArray().put(JSONObject().put("amount", "-10.00").put("categoryId", "food")).put(JSONObject().put("amount", "-2.34").put("categoryId", JSONObject.NULL))
        val splitBatch = batch.edit(1) { it.getJSONObject("transaction").put("splits", split) }
        val kept = smsSameName(smsEdited(splitBatch, items[0], record, budget), items[0], fields, "Blade and Fade", category).batch.analysis.getJSONArray("items").getJSONObject(1).getJSONObject("transaction")
        assertTrue(kept.isNull("categoryId")); assertEquals(2, kept.getJSONArray("splits").length()); assertEquals("Blade and Fade", kept.getString("payee"))
        assertEquals("Purchase at Blade and Fade", after.getJSONObject(1).getString("note"))
        assertEquals(listOf("date"), after.getJSONObject(1).getJSONArray("unsure").let { a -> (0 until a.length()).map(a::getString) })
        assertEquals(smsBankKey("SALON A"), smsBankKey("Salon-A  0533"))
    }

    @Test fun aRequestTakesWhatTheAssistantCanReadAndTextsKeptOnThePhoneAreCountedApart() {
        assertEquals(SmsBatchSize, smsRequestSize(null))
        // Junk costs the assistant nothing; up to 400 reviewed and 200 read in full go in one request.
        assertEquals(1_000, smsRequestSize(List(1_000) { "junk" }))
        assertEquals(600, smsRequestSize(List(400) { "review" } + List(205) { "read" }))
        assertEquals(400, smsRequestSize(List(401) { "review" }))
        assertEquals(250, smsRequestSize(List(50) { "junk" } + List(201) { "read" }))
        // Before a budget knows any format, its first request reads fewer in full.
        assertEquals(SmsFirstRead + 50, smsRequestSize(List(50) { "junk" } + List(201) { "read" }, SmsFirstRead))
        assertEquals(SmsBatchSize, smsRequestSize(null, SmsFirstRead))
        // A sender the budget has no format for yet is read fewer at a time, whatever it knows of the others.
        val known = List(100) { false }; val new = List(100) { true }
        assertEquals(100 + SmsFirstRead, smsRequestSize(List(200) { "read" }, fresh = known + new))
        assertEquals(SmsFirstRead, smsRequestSize(List(200) { "read" }, fresh = new + known))
        assertEquals(200, smsRequestSize(List(200) { "read" }, fresh = known + known))
        // Texts a format reads cost little, new sender or not; and a request halved after a failure reads fewer still.
        assertEquals(200, smsRequestSize(List(200) { "review" }, fresh = new + new))
        assertEquals(30, smsRequestSize(List(200) { "read" }, 30, known + known))
        val code = message(body = "Code 1234")
        val batch = SmsBatch(listOf(code), JSONObject().put("items", JSONArray().put(item(code, null, "ignore").put("template", "filter:code").put("kept", true))))
        assertEquals(0 to 1, batch.templated to batch.kept)
        assertTrue(batch.items(SmsAccounts(accounts, JSONArray()))[0].kept)
    }

    @Test fun formatsAreTrustedOnceReviewsConfirmThemOftenEnoughAndASenderDriftsWhenItsTextsTurnNew() {
        val skip = JSONObject().put("outcome", JSONObject().put("disposition", "ignore").put("skip", "rewards"))
        val money = JSONObject().put("outcome", JSONObject().put("disposition", "transaction").put("skip", JSONObject.NULL))
        val confirmed = JSONObject().put("agreed", 1).put("confirmed", SmsSkipTrust).put("requests", SmsSkipTrustRequests)
        assertTrue(smsTrusted(skip, confirmed))
        // A money format's readings become transactions: it needs more reviews, over more requests.
        assertFalse(smsTrusted(money, confirmed))
        assertTrue(smsTrusted(money, JSONObject().put("confirmed", SmsMoneyTrust).put("requests", SmsMoneyTrustRequests)))
        assertFalse(smsTrusted(money, JSONObject().put("confirmed", SmsMoneyTrust).put("requests", SmsMoneyTrustRequests - 1)))
        assertFalse(smsTrusted(money, JSONObject().put("confirmed", SmsMoneyTrust - 1).put("requests", SmsMoneyTrustRequests)))
        // The request that wrote a format agrees with itself, which says nothing; nor is one later request enough.
        assertFalse(smsTrusted(skip, JSONObject().put("agreed", 30)))
        assertFalse(smsTrusted(skip, JSONObject().put("agreed", 1).put("confirmed", SmsSkipTrust).put("requests", 1)))
        // Any correction takes it away, by the assistant or the user.
        assertFalse(smsTrusted(skip, JSONObject(confirmed.toString()).put("corrected", JSONObject().put("skip", 1))))
        assertFalse(smsTrusted(skip, JSONObject(confirmed.toString()).put("edited", JSONObject().put("payee", 1))))
        assertFalse(smsTrusted(money, JSONObject().put("confirmed", 40).put("requests", 9).put("edited", JSONObject().put("amount", 1))))
        assertEquals(66, smsAccuracy(JSONObject().put("filled", 3).put("confirmed", 2)))
        assertNull(smsAccuracy(JSONObject()))
        // Six of the last twenty new, after twenty known: the bank changed its wording.
        val changed = List(14) { true } + List(6) { false }
        assertTrue(smsDrifting(List(20) { true } + changed))
        assertFalse(smsDrifting(List(20) { true } + List(15) { true } + List(5) { false }))
        // A sender that was always partly new, or too new to tell, isn't drifting.
        assertFalse(smsDrifting(List(20) { it % 7 != 0 } + changed))
        assertFalse(smsDrifting(List(4) { true } + changed))
    }
    @Test fun aReviewKeepsWhatStillWaitsAndALaterStartOrARemovedSenderTakesTheRestOut() {
        val texts = listOf(BankSms(smsId("anb", 1, "a"), "anb", 1_000, "a"), BankSms(smsId("anb", 2, "b"), "anb", 2_000, "b"),
            BankSms(smsId("Other", 3, "c"), "Other", 3_000, "c"), BankSms(smsId("ANB", 4, "d"), "ANB", 4_000, "d"))
        fun of(vararg sms: BankSms) = JSONObject().put("sourceIds", JSONArray(sms.map { it.id })).put("disposition", "ignore")
        val batch = SmsBatch(texts, JSONObject().put("v", 2).put("items", JSONArray().put(of(texts[0])).put(of(texts[1], texts[2])).put(of(texts[3]))),
            ticked = mapOf(0 to true, 2 to false), dismissed = setOf(1))
        val rest = batch.only(listOf(2, 1))!!
        assertEquals(listOf(texts[1], texts[2], texts[3]), rest.messages)
        assertEquals(mapOf(1 to false), rest.ticked); assertEquals(setOf(0), rest.dismissed)
        assertEquals(2, rest.analysis.getJSONArray("items").length()); assertEquals(2, rest.analysis.getInt("v"))
        assertNull(batch.only(emptyList()))
        // An item stays while one of its texts is from the start on.
        assertEquals(listOf(texts[1], texts[2], texts[3]), batch.from(2_500)!!.messages)
        assertEquals(listOf(texts[3]), batch.from(3_500)!!.messages); assertNull(batch.from(5_000))
        // Removing a sender takes out every item with one of its texts.
        assertEquals(listOf(texts[0], texts[3]), batch.fromSenders(setOf("anb"))!!.messages)
        // What's kept restores from the texts still waiting.
        assertEquals(rest.messages, SmsBatch.restore(rest.saved()) { ids -> texts.filter { it.id in ids } }!!.messages)
    }

    /**
     * A row's subcategory, as the review shows and sends it: a payee rule's child for the reviewed category until the user
     * chooses, the user's choice (a child, or the parent alone on purpose) kept apart from the analysis, which stays
     * parent-only, and bound to the row's texts and category through sorting, regrouping, a partial submit and a restore.
     */
    @Test fun aRowsSubcategoryIsTheRulesUntilChosenAndTheChoiceStaysWithItsTextsAndCategory() {
        val batch = pharmacy(3)
        val items = batch.items(SmsAccounts(accounts, JSONArray()))
        val rule = JSONObject().put("ruleId", "r-nahdi").put("categoryId", "shopping").put("subcategoryId", "sc-pharmacy")
        // Untouched: the rule's child for the category reviewed; another category's, or none, shows the parent alone.
        assertEquals(SmsShownLabel("rule", "shopping", "sc-pharmacy", "r-nahdi"), smsShownLabel(items[0], batch, rule))
        assertNull(smsShownLabel(items[0], batch, JSONObject(rule.toString()).put("categoryId", "health")))
        assertNull(smsShownLabel(items[0], batch, null))
        // Chosen: a child, or the parent alone; never written into the analysis.
        val chosen = batch.labelled(items[0], SmsSubcategoryPick.Child("sc-vitamins")).labelled(items[1], SmsSubcategoryPick.ParentOnly)
        assertEquals(SmsShownLabel("manual", "shopping", "sc-vitamins"), smsShownLabel(items[0], chosen, rule))
        assertEquals(SmsShownLabel("none", "shopping", null), smsShownLabel(items[1], chosen, rule))
        assertEquals(batch.analysis.toString(), chosen.analysis.toString())
        assertFalse(chosen.analysis.toString().contains("sc-"))
        // Untouched again, the rule's suggestion is back.
        assertEquals("rule", smsShownLabel(items[0], chosen.labelled(items[0], SmsSubcategoryPick.Untouched), rule)?.source)
        // The category changed since: the choice no longer holds, and the row is untouched.
        val recategorized = chosen.edit(0) { it.getJSONObject("transaction").put("categoryId", "health") }
        assertNull(smsShownLabel(recategorized.items(SmsAccounts(accounts, JSONArray()))[0], recategorized, null))
        // Partly submitted: what stays keeps its own choice at its new place, and none moves to another row.
        val rest = chosen.only(listOf(1, 2))!!
        val restItems = rest.items(SmsAccounts(accounts, JSONArray()))
        assertEquals(listOf<String?>("none", null), restItems.map { smsShownLabel(it, rest, null)?.source })
        // Regrouped, the choice is found by its texts; and a restored review has it too.
        val regrouped = SmsBatch(chosen.messages, chosen.analysis, labels = mapOf(2 to chosen.labels.getValue(0)))
        assertEquals("sc-vitamins", smsShownLabel(regrouped.items(SmsAccounts(accounts, JSONArray()))[0], regrouped, null)?.subcategoryId)
        val restored = SmsBatch.restore(chosen.saved()) { ids -> chosen.messages.filter { it.id in ids } }!!
        assertEquals(chosen.labels, restored.labels)
        // Sent as reviewed with a row added new, and with whether it was the core's own suggestion; never with a match.
        val sent = smsDecisions(listOf(0 to "new", 1 to "match:t1"), suggested = { it == 0 }, label = { SmsShownLabel("rule", "shopping", "sc-pharmacy", "r-nahdi") })
        val reviewed = sent.getJSONObject(0).getJSONObject("reviewedSubcategory")
        assertEquals(mapOf("source" to "rule", "categoryId" to "shopping", "ruleId" to "r-nahdi", "subcategoryId" to "sc-pharmacy"),
            reviewed.keys().asSequence().associateWith { reviewed.getString(it) })
        assertTrue(sent.getJSONObject(0).getBoolean("suggested")); assertFalse(sent.getJSONObject(1).getBoolean("suggested"))
        assertFalse(sent.getJSONObject(1).has("reviewedSubcategory"))
        // The assistant's path sends neither.
        val assistant = smsDecisions(listOf(0 to "new")).getJSONObject(0)
        assertFalse(assistant.has("reviewedSubcategory") || assistant.has("suggested"))
        // Added, a row whose child went stale before the add is marked in its local result; one saved with it isn't.
        val outcomes = items.take(2).flatMap { item -> item.sources.map { it.id to JSONObject().put("outcome", "added") } }.toMap()
        fun saved(item: SmsItem, child: String?) = JSONObject().put("id", app.urbudget.nativeapp.ui.smsBankIds(item.transaction!!.optString("accountId"), item.sources.map { it.id }).first())
            .put("splits", JSONArray().put(JSONObject().put("categoryId", "shopping").put("subcategoryId", child ?: JSONObject.NULL)))
        val after = JSONObject().put("transactions", JSONArray().put(saved(items[0], null)).put(saved(items[1], "sc-pharmacy")))
        val marked = smsMarkFallbacks(outcomes, items.take(2), mapOf(0 to "sc-vitamins", 1 to "sc-pharmacy"), after)
        assertEquals(listOf(true, false), items.take(2).map { marked.getValue(it.sources.first().id).optBoolean("subcategoryFallback") })
    }

    /**
     * Brief 04 wave 3 (Request 35): a bank text's editor stays parent-only and carries 03a's review-only picker. It starts
     * from the row's own choice, and what it's left at is kept with the row for the category the row is saved with:
     * nothing while untouched, the parent alone, or a child only while it's an active one of that category. The row's
     * Change chip shows for a category with active children.
     */
    @Test fun aTextsEditorKeepsItsPickedSubcategoryForTheCategoryItsSavedWith() {
        val budget = JSONObject().put("categories", JSONArray().put(JSONObject().put("id", "shopping").put("name", "Shopping"))
            .put(JSONObject().put("id", "health").put("name", "Health")).put(JSONObject().put("id", "rent").put("name", "Rent")))
            .put("subcategories", JSONArray().put(JSONObject().put("id", "sc-pharmacy").put("categoryId", "shopping").put("name", "Pharmacy"))
                .put(JSONObject().put("id", "sc-vitamins").put("categoryId", "shopping").put("name", "Vitamins"))
                .put(JSONObject().put("id", "sc-old").put("categoryId", "shopping").put("name", "Old").put("archived", true))
                .put(JSONObject().put("id", "sc-gp").put("categoryId", "health").put("name", "Doctor")))
        val batch = pharmacy(2)
        val items = batch.items(SmsAccounts(accounts, JSONArray()))
        // Where the picker starts: untouched, the parent alone, or the chosen child.
        assertEquals(ReviewSubcategory.Untouched, smsReviewPick(batch.label(items[0])))
        val chosen = batch.labelled(items[0], SmsSubcategoryPick.Child("sc-vitamins")).labelled(items[1], SmsSubcategoryPick.ParentOnly)
        assertEquals(ReviewSubcategory.Child("sc-vitamins"), smsReviewPick(chosen.label(items[0])))
        assertEquals(ReviewSubcategory.ParentOnly, smsReviewPick(chosen.label(items[1])))
        // What's kept on save, for the category saved.
        assertNull(smsEditorPick(ReviewSubcategory.Untouched, "shopping", budget))
        assertEquals(SmsSubcategoryPick.ParentOnly, smsEditorPick(ReviewSubcategory.ParentOnly, "shopping", budget))
        assertEquals(SmsSubcategoryPick.Child("sc-pharmacy"), smsEditorPick(ReviewSubcategory.Child("sc-pharmacy"), "shopping", budget))
        assertNull("another category's child", smsEditorPick(ReviewSubcategory.Child("sc-pharmacy"), "health", budget))
        assertNull("an archived child", smsEditorPick(ReviewSubcategory.Child("sc-old"), "shopping", budget))
        assertNull("no category", smsEditorPick(ReviewSubcategory.ParentOnly, "", budget))
        // Saved under Health with its Doctor child: the edit moves the row there, and the choice holds for it.
        val moved = chosen.edit(0) { it.getJSONObject("transaction").put("categoryId", "health") }
            .labelled(items[0], SmsSubcategoryPick.Child("sc-gp"), "health")
        val now = moved.items(SmsAccounts(accounts, JSONArray()))
        assertEquals(SmsShownLabel("manual", "health", "sc-gp"), smsShownLabel(now[0], moved, null))
        assertEquals(SmsShownLabel("none", "shopping", null), smsShownLabel(now[1], moved, null))
        // Change shows for categories with active children only.
        assertEquals(setOf("shopping", "health"), SmsRowNames.of(budget).withChildren)
    }

    /** [count] purchases at one pharmacy, as the bank names it, all read as shopping. */
    private fun pharmacy(count: Int): SmsBatch {
        val texts = (0 until count).map { i -> BankSms(smsId("Bank", 2_000L + i, "pharmacy $i"), "Bank", 2_000L + i, "pharmacy $i") }
        val items = JSONArray()
        texts.forEach { items.put(item(it, purchase("4417").put("payee", "NAHDI").put("categoryId", "shopping")).put("raw", "NAHDI 0412")) }
        return SmsBatch(texts, JSONObject().put("items", items))
    }
    /** Row [index] saved from its editor with [category], and [payee] when given, as the review saves it. */
    private fun save(batch: SmsBatch, index: Int, category: String, payee: String? = null): SmsSameName {
        val item = batch.items(SmsAccounts(accounts, JSONArray())).first { it.index == index }
        val record = smsEditable(item, "SAR")
        payee?.let { record.put("payee", it) }
        record.getJSONArray("splits").getJSONObject(0).put("categoryId", category)
        val (fields, chosen) = smsChanged(item, record)
        return smsSameName(smsEdited(batch, item, record, JSONObject().put("currency", "SAR").put("accounts", JSONArray())), item, fields, record.getString("payee"), chosen)
    }
    private fun categories(batch: SmsBatch) = batch.analysis.rows("items").map { it.getJSONObject("transaction").getString("categoryId") }
    private fun payees(batch: SmsBatch) = batch.analysis.rows("items").map { it.getJSONObject("transaction").getString("payee") }
    private fun unsure(batch: SmsBatch, index: Int) = batch.analysis.rows("items")[index].getJSONArray("unsure").let { a -> (0 until a.length()).map(a::getString) }

    @Test fun aCategoryTheUserSetOnARowIsntChangedBySettingAnotherFromThePayee() {
        // Health for the first follows to the second, the way it's said with Undo.
        val first = save(pharmacy(2), 0, "health")
        assertEquals(listOf(1), first.copied); assertEquals(listOf("health", "health"), categories(first.batch))
        // Then food for the second: the first keeps the health the user gave it.
        val second = save(first.batch, 1, "food")
        assertEquals(listOf("health", "food"), categories(second.batch))
        assertEquals(emptyList<Int>(), second.copied); assertEquals(emptyList<Int>(), second.marked)
        assertEquals(mapOf(0 to setOf("category"), 1 to setOf("category")), second.batch.mine)
    }

    @Test fun aPayeeTheUserGaveTwoCategoriesStopsFollowingAndItsOtherRowsAreMarkedToCheck() {
        val first = save(pharmacy(5), 0, "health")
        assertEquals(listOf(1, 2, 3, 4), first.copied)
        val second = save(first.batch, 1, "food")
        assertEquals(listOf("health", "food", "health", "health", "health"), categories(second.batch))
        assertEquals(listOf(2, 3, 4), second.marked); assertEquals(emptyList<Int>(), second.copied)
        assertTrue((2..4).all { "category" in unsure(second.batch, it) }); assertFalse("category" in unsure(second.batch, 0))
        // One more set by the user changes no other row, and they're marked already: nothing to say.
        val third = save(second.batch, 2, "health")
        assertEquals(emptyList<Int>(), third.copied); assertEquals(emptyList<Int>(), third.marked)
        assertFalse("category" in unsure(third.batch, 2)); assertTrue("category" in unsure(third.batch, 3))
        // Undo takes the marks off.
        assertTrue((2..4).none { "category" in unsure(second.undo(second.batch), it) })
    }

    @Test fun undoPutsBackTheRowsTheChangeWasCopiedToUnlessChangedSince() {
        val first = save(pharmacy(3), 0, "health")
        val later = first.batch.edit(2) { it.getJSONObject("transaction").put("memo", "changed since") }
        val undone = first.undo(later)
        assertEquals(listOf("health", "shopping", "health"), categories(undone))
        assertEquals("changed since", undone.analysis.rows("items")[2].getJSONObject("transaction").getString("memo"))
        // Changing their mind on the row they set, the rows that followed it follow again.
        assertEquals(listOf("food", "food", "food"), categories(save(first.batch, 0, "food").batch))
    }

    @Test fun aNameTheUserGaveARowIsntReplacedByRenamingAnother() {
        val first = save(pharmacy(3), 0, "shopping", payee = "Nahdi Pharmacy")
        assertEquals(listOf(1, 2), first.copied); assertEquals(List(3) { "Nahdi Pharmacy" }, payees(first.batch))
        val second = save(first.batch, 1, "shopping", payee = "Nahdi Cafe")
        assertEquals(listOf("Nahdi Pharmacy", "Nahdi Cafe", "Nahdi Pharmacy"), payees(second.batch))
        assertEquals(listOf(2), second.marked); assertTrue("payee" in unsure(second.batch, 2))
    }

    @Test fun whatTheUserSetOnARowStaysWithTheDraft() {
        val batch = save(pharmacy(3), 1, "health").batch
        assertEquals(mapOf(1 to setOf("category")), batch.mine)
        val restored = SmsBatch.restore(batch.saved()) { ids -> batch.messages.filter { it.id in ids } }!!
        assertEquals(mapOf(1 to setOf("category")), restored.mine)
        assertEquals(mapOf(0 to setOf("category")), restored.only(listOf(1, 2))!!.mine)
    }
}
