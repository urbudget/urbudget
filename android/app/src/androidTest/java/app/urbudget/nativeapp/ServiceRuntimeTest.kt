package app.urbudget.nativeapp

import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.urbudget.SecretStore
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.UUID

/** A single isolated process runtime shared by service instrumentation tests. No live accounts. */
object ServiceTestRuntime {
    private var initialized = false
    @Synchronized fun call(method: String, params: JSONObject = JSONObject()): Any? {
        if (!initialized) {
            val context = InstrumentationRegistry.getInstrumentation().targetContext
            check(context.packageName.endsWith(".nativeapp")) { "Service tests require the isolated debug app." }
            val directory = File(context.cacheDir, "service-tests-${UUID.randomUUID()}")
            decode(NativeBridge.initialize(context, directory.absolutePath))
            initialized = true
        }
        // The runtime's envelope: the reply, or its refusal thrown.
        return NativeServices.envelope(NativeBridge.service(JSONObject().put("version", 1).put("method", method).put("params", params).toString())).value
    }
    fun fixture(): JSONObject {
        val context = InstrumentationRegistry.getInstrumentation().context
        return JSONObject(context.assets.open("native-roundtrip.json").bufferedReader().use { it.readText() })
    }
    fun openFixture(): JSONObject {
        val id = call("create_budget", JSONObject().put("budget", fixture())) as String
        return call("library_open", JSONObject().put("id", id)) as JSONObject
    }
    /**
     * [method] on [budget] as the app saves a change now: the budget made and opened here, the change
     * one edit (`edit_budget`), and the budget the store then holds. `invoke` takes no change.
     */
    fun edited(budget: JSONObject, method: String, params: JSONObject): JSONObject {
        val id = call("create_budget", JSONObject().put("budget", budget).put("localOnly", true)) as String
        call("library_open", JSONObject().put("id", id))
        val token = (call("native_budget_status") as JSONObject).getString("token")
        call("edit_budget", JSONObject().put("expectedToken", token)
            .put("steps", JSONArray().put(JSONObject().put("method", method).put("params", params))))
        return (call("saved_budget") as JSONObject).getJSONObject("budget")
    }
    /** `initialize`'s reply, which keeps the older `{ok, value}` shape. */
    private fun decode(raw: String): Any? {
        val response = JSONObject(raw)
        check(response.optBoolean("ok")) { response.optString("error") }
        return response.opt("value").takeUnless { it == JSONObject.NULL }
    }
}

@RunWith(AndroidJUnit4::class)
class ServiceRuntimeTest {
    @Test fun androidKeystoreAuthenticatesSecretsAndSignedOutSyncIsSafe() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val name = "native-test-${UUID.randomUUID()}"
        val secret = "synthetic credential only".toByteArray()
        assertTrue(SecretStore.save(context, name, secret))
        assertArrayEquals(secret, SecretStore.read(context, name))
        val path = File(context.noBackupFilesDir, "secrets/$name")
        val encrypted = path.readBytes()
        assertFalse(encrypted.toString(Charsets.UTF_8).contains("synthetic credential"))
        path.writeBytes(encrypted.clone().also { it[it.lastIndex] = (it.last().toInt() xor 1).toByte() })
        assertThrows(Exception::class.java) { SecretStore.read(context, name) }
        path.writeBytes(encrypted)
        assertTrue(SecretStore.delete(context, name))
        assertNull(SecretStore.read(context, name))
        val status = ServiceTestRuntime.call("sync_now") as JSONObject
        assertEquals("signed_out", status.getString("state"))
    }
}
