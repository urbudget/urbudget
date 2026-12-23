package app.urbudget.nativeapp.ui

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.*
import java.time.LocalDate
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Requires messages seeded through the emulator. Keep it separate from the strict edit run. */
@RunWith(AndroidJUnit4::class)
class DeliveredSmsUiTest : SmsImportFixture() {
    /**
     * With `-e deliveredSms 1`, after `adb emu sms send QABank "Purchase SAR 1,234.50 at QA SHOP card *1234"`
     * and the same text from OtherSender: search finds the chosen sender's in Messages, never the
     * other's, and a card brings it into the review. (An emulator takes sender names of 11 letters at most.)
     */
    @Test fun searchFindsTheChosenSendersTextsInMessages() {
        assumeTrue(InstrumentationRegistry.getArguments().getString("deliveredSms") == "1")
        val vm = fixture("search")
        val inbox = SmsInbox.get(context)
        inbox.configure(identity!!, setOf("QABank"), 0)
        inbox.saveState(identity!!, "consent", smsConsent(connection))
        fun ask(tool: String, args: JSONObject) = runBlocking { BankTextsAssistant.answer(context, vm, JSONObject().put("tool", tool).put("args", args)) { connection } }
        val found = ask("search_bank_texts", JSONObject().put("amount", 1234.5).put("words", "qa shop").put("from", LocalDate.now().minusDays(2).toString()))
        val texts = found.getJSONObject("output").getJSONArray("texts")
        assertEquals(found.toString(), 1, texts.length())
        val text = texts.getJSONObject(0)
        assertEquals("QABank", text.getString("sender"))
        assertTrue(text.getString("text").contains("1,234.50"))
        // Another sender is never searched, even when asked for.
        assertTrue(ask("search_bank_texts", JSONObject().put("sender", "OtherSender")).has("error"))
        // Found, it can be brought into the review.
        val add = ask("propose_bank_texts", JSONObject().put("action", "add").put("textIds", JSONArray().put(text.getString("id"))))
        // The card names the text without its words, which aren't to stay in the conversation.
        assertFalse(add.getJSONObject("apply").toString().contains("1,234.50"))
        assertEquals(BankTextsAssistant.Applied("Bank messages"), runBlocking { BankTextsAssistant.apply(context, vm, add.getJSONObject("apply")) })
        BankTextsAssistant.reads.value = null
        assertEquals(false, inbox.records(identity!!, listOf(text.getString("id"))).getValue(text.getString("id")).done)
        assertTrue(ask("search_bank_texts", JSONObject().put("amount", 999999)).getJSONObject("output").getJSONArray("texts").length() == 0)
    }
}
