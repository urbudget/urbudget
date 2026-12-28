package app.urbudget.nativeapp

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class SmsModeTest {
    private fun connection() = JSONObject().put("provider", "custom").put("customAddress", "http://localhost")
        .put("model", "example").put("ready", true)

    @Test fun consentSurvivesAnUpgradeOnlyForTheSameDestination() {
        val saved = """{"v":2,"provider":"custom","model":"example","address":"http://localhost"}"""
        assertNotNull(smsReaderConnection(saved, connection()))
        for (change in listOf("customAddress", "provider", "model")) {
            assertNull(smsReaderConnection(saved, connection().put(change, "changed")))
        }
        assertNull(smsReaderConnection(saved, connection().put("ready", false)))
        val server = connection().put("provider", "local").put("localAddress", "http://localhost:1234")
        val consent = smsConsent(server)
        assertNotNull(smsReaderConnection(consent, server))
        assertNull(smsReaderConnection("""{"v":2,"provider":"local","model":"example"}""", server))
        assertNull(smsReaderConnection(consent, server.put("localAddress", "http://localhost:4321")))
        for (mode in listOf(null, "broken", SmsDeviceOnly)) {
            assertNull(smsReaderConnection(mode, connection()))
            assertFalse(bankTextsAllowed(true, 1, mode, connection()))
        }
    }

    private val localKeys = setOf("budgetId", "messages", "templates", "payees", "trusted")
    private fun request() = connection().put("note", "private").apply { localKeys.forEach { put(it, "fixture") } }
    private class Reader(val failure: Exception? = null) : SmsAnalyzer {
        var local: JSONObject? = null
        var sent = 0
        override suspend fun status(): JSONObject = throw IllegalStateException()
        override suspend fun analyze(request: JSONObject, live: (SmsLive) -> Unit): JSONObject {
            sent++
            failure?.let { throw it }
            return JSONObject().put("assisted", true)
        }
        override suspend fun device(request: JSONObject): JSONObject {
            local = request
            return JSONObject()
        }
    }

    @Test fun unavailableAndDisabledBothUseTheSameRestrictedRequest() = runBlocking {
        for (enabled in listOf(false, true)) {
            val reader = Reader(IllegalStateException())
            assertNull(smsAvailable(reader))
            assertTrue(smsReadPart(reader, request(), enabled, false) {}.second)
            assertEquals(if (enabled) 1 else 0, reader.sent)
            assertEquals(localKeys, reader.local!!.keys().asSequence().toSet())
        }
    }

    @Test fun noRetryOnCancellationOrReplacingAnExistingReview() = runBlocking {
        for (retry in listOf(false, true)) {
            val failure = if (retry) IllegalStateException() else CancellationException()
            val reader = Reader(failure)
            assertSame(failure, runCatching { smsReadPart(reader, request(), true, retry) {} }.exceptionOrNull())
            assertNull(reader.local)
        }
    }

    @Test fun aSuccessfulAssistantDoesNotRunTheFallback() = runBlocking {
        val reader = Reader()
        val (answer, local) = smsReadPart(reader, request(), true, false) {}
        assertTrue(answer.getBoolean("assisted"))
        assertFalse(local)
        assertNull(reader.local)
    }
}
