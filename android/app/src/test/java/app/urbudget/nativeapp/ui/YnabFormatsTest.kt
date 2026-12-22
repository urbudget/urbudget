package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.CanonicalJson
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

/** A budget made from YNAB's files takes its formats from the budget it replaces, by the engine's rule (`import_formats`). */
class YnabFormatsTest {
    @Test fun theOpenBudgetsFormatsGoOnTheImportAsTheEngineSays() {
        val open = JSONObject("""{"currency":"EUR","numberFormat":{"decimal":",","group":".","symbol":"after"},"dateFormat":"dmy","name":"Home"}""")
        val candidate = JSONObject("""{"currency":"USD","name":"From YNAB","numberFormat":{"decimal":".","group":","}}""")
        var asked: JSONObject? = null
        val imported = withOpenFormats(candidate, open) {
            asked = it
            // Another currency: the separators only, and the symbol left to the currency (the engine's rule).
            JSONObject("""{"numberFormat":{"decimal":",","group":"."},"dateFormat":"dmy"}""")
        }
        assertEquals("""{"currency":"USD","like":{"currency":"EUR","dateFormat":"dmy","numberFormat":{"decimal":",","group":".","symbol":"after"}}}""", CanonicalJson.write(asked!!))
        assertEquals("""{"currency":"USD","dateFormat":"dmy","name":"From YNAB","numberFormat":{"decimal":",","group":"."}}""", CanonicalJson.write(imported))
        // The preview shown stays as it was.
        assertFalse(candidate.has("dateFormat"))
        // A field the engine leaves out is left as the import made it.
        val kept = withOpenFormats(candidate, JSONObject().put("currency", "USD")) { JSONObject() }
        assertEquals(CanonicalJson.write(candidate), CanonicalJson.write(kept))
    }
}
