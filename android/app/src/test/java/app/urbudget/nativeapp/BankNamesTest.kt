package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.BankNames
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** The bank names a payee goes by (ui/BankNames.kt), without the payee's form: the rules are found and run by the engine. */
class BankNamesTest {
    @Before fun english() = EnglishWords.install()

    /** Only a bank's transaction, saved under another name, is worth remembering. */
    @Test fun aRenamedBankPayeeIsOffered() {
        val bank = JSONObject().put("importedPayee", "PANDA 1123 RIYADH").put("payee", "PANDA 1123 RIYADH")
        assertEquals("PANDA 1123 RIYADH", BankNames.renamed(bank, "Panda", transfer = false))
        assertNull(BankNames.renamed(bank, "PANDA 1123 RIYADH", transfer = false))
        assertNull(BankNames.renamed(bank, " ", transfer = false))
        assertNull(BankNames.renamed(bank, "Panda", transfer = true))
        assertNull(BankNames.renamed(JSONObject().put("payee", "Corner shop"), "Panda", transfer = false))
        assertNull(BankNames.renamed(null, "Panda", transfer = false))
    }

    /** A name that's a rule already says whose it is, however it's written. */
    @Test fun aNameAlreadyTakenSaysWhose() {
        val rules = listOf(BankNames.rule("PANDA 1123", "Panda"), BankNames.rule("Aldi", ""))
        assertNull(BankNames.taken(rules, "Carrefour", "Panda"))
        val own = BankNames.taken(rules, "panda 1123", "Panda")!!
        val others = BankNames.taken(rules, "PANDA 1123", "Bakery")!!
        val unnamed = BankNames.taken(rules, "ALDI", "Panda")!!
        assertTrue(own, own.contains("panda 1123") && own.contains("Panda"))
        assertTrue(others, others.contains("PANDA 1123") && others.contains("Panda"))
        assertTrue(unnamed, unnamed.contains("ALDI"))
        assertEquals(3, setOf(own.lowercase(), others.lowercase(), unnamed.lowercase()).size)
        assertNotEquals(rules[0].getString("id"), rules[1].getString("id"))
        assertTrue(rules[0].isNull("categoryId"))
    }

    @Test fun seenTextsComeWithTheRuleThatNamesThem() {
        assertEquals(listOf(BankNames.Seen("PANDA 1123 RIYADH", "PANDA")), BankNames.seen(JSONObject("""{"seen":[{"text":"PANDA 1123 RIYADH","match":"PANDA"}]}""")))
        assertEquals(emptyList<BankNames.Seen>(), BankNames.seen(JSONObject()))
    }
}
