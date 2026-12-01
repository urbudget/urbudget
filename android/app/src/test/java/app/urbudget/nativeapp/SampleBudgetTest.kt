package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SampleBudgetTest {
    private fun rows(vararg ids: String) = JSONArray(ids.map { JSONObject().put("id", it) })
    private fun marked(from: String? = null) = JSONObject().put("sample", JSONObject().apply { if (from != null) put("from", from) })

    @Test fun samplesAreKnownByTheirMarkOrTheEngineSamplesRecords() {
        assertTrue(isSampleBudget(marked()))
        assertTrue(isSampleBudget(marked("b1")))
        // One made before samples were marked.
        assertTrue(isSampleBudget(JSONObject().put("accounts", rows("sample-checking")).put("transactions", rows("sample-market"))))
        // A fresh start from it keeps the account but not the cleared purchase.
        assertFalse(isSampleBudget(JSONObject().put("accounts", rows("sample-checking")).put("transactions", rows())))
        assertFalse(isSampleBudget(JSONObject().put("name", "My budget").put("accounts", rows("checking"))))
    }

    @Test fun leavingASampleGoesToTheBudgetItCameFromElseTheLastOpened() {
        val library = listOf(
            JSONObject().put("id", "sample").put("current", true),
            JSONObject().put("id", "missing").put("missing", true),
            JSONObject().put("id", "recent"),
            JSONObject().put("id", "home"),
        )
        assertEquals("home", sampleExit(marked("home"), library)?.optString("id"))
        assertEquals("recent", sampleExit(marked(), library)?.optString("id"))
        assertEquals("recent", sampleExit(marked("gone"), library)?.optString("id"))
        assertNull(sampleExit(marked(), listOf(JSONObject().put("id", "sample").put("current", true))))
    }

    @Test fun thePracticeBudgetIsKnownByItsMarkAndIsntTheSample() {
        // The sample's records under the name Practice: practice's bar, not the sample's banner.
        val practice = JSONObject().put("practice", JSONObject()).put("accounts", rows("sample-checking")).put("transactions", rows("sample-market"))
        assertTrue(isPracticeBudget(practice))
        assertFalse(isSampleBudget(practice))
        assertFalse(isPracticeBudget(marked()))
    }

    @Test fun leavingPracticeGoesBackWhereItWasOpenedFromNeverToItself() {
        val library = listOf(
            JSONObject().put("id", "practice").put("current", true),
            JSONObject().put("id", "trashed").put("lifecycle", "trashed"),
            JSONObject().put("id", "online").put("availability", "remote"),
            JSONObject().put("id", "recent"),
            JSONObject().put("id", "home"),
        )
        assertEquals("home", practiceReturn("home", "practice", library)?.optString("id"))
        // Gone, or one that can't open here: the one opened most recently.
        assertEquals("recent", practiceReturn("trashed", "practice", library)?.optString("id"))
        assertEquals("recent", practiceReturn("", "practice", library)?.optString("id"))
        // Opened from the library while not current, it still isn't where practice goes back to.
        val notCurrent = library.map { JSONObject(it.toString()).put("current", false) }
        assertEquals("recent", practiceReturn("practice", "practice", notCurrent)?.optString("id"))
        assertNull(practiceReturn("home", "practice", library.take(1)))
        assertTrue(opensFromLibrary(JSONObject().put("id", "x")))
        assertFalse(opensFromLibrary(JSONObject().put("id", "x").put("missing", true)))
        assertFalse(opensFromLibrary(JSONObject().put("id", "x").put("lifecycle", "recovery")))
    }
}
