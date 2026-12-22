package app.urbudget.nativeapp

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class NativeEngineTest {
    private fun asset(name: String): String = InstrumentationRegistry.getInstrumentation().context.assets.open(name)
        .bufferedReader().use { it.readText() }

    @Test fun anEditThroughTheStoreKeepsDesktopExtensions(): Unit = runBlocking {
        // A budget of its own, sent to the Trash afterwards: on a phone, this app's files are someone's real budget.
        val session = EditSession()
        try {
            session.make(JSONObject(asset("native-roundtrip.json")))
            val repository = BudgetRepository(SqliteBudgetStorage(session.context), initialMonth = "2026-10")
            repository.load()
            repository.command("accountUpdate", JSONObject().put("id", "checking").put("name", "Renamed"))
            val stored = storedBudget()
            val checking = stored.records("accounts").first { it.getString("id") == "checking" }
            assertEquals("Renamed", checking.getString("name"))
            assertEquals("preserve", checking.getString("futureAccountField"))
            assertEquals("preserve", stored.records("assignments").first { it.getString("categoryId") == "food" }.getString("futureAssignmentField"))
            assertTrue(stored.getJSONObject("futureClientMetadata").getJSONArray("keep").getJSONObject(2).getBoolean("three"))
        } finally {
            session.close()
        }
    }

    @Test fun invalidProtocolIsReportedWithoutCrossingJniWithAnException() {
        val result = JSONObject(NativeBridge.invoke("""{"version":999,"method":"validate","params":{}}"""))
        assertFalse(result.getBoolean("ok"))
        assertTrue(result.getString("error").contains("version"))
    }
}
