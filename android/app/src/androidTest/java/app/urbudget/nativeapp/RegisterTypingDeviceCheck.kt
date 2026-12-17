package app.urbudget.nativeapp

import android.app.Activity
import android.os.Bundle
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.search.NativeSearchService
import app.urbudget.nativeapp.search.RegisterReads
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.Locale

/**
 * Register typing on the shared search workload, on the device (Search UrBudget, Request 57, check
 * S05): the base's way (the register's own [RegisterIndex.matching]) against the candidate's (the
 * shared matcher's `register_query` on a prepared index, then [RegisterIndex.select] for the
 * account's side and the order), interleaved in one run, at least three rounds each. Drawing the
 * lines is the same work either way and isn't timed. Not a test, and it runs only when asked:
 *
 *   adb push crates/target/search-workload/workload.json /sdcard/Android/data/app.urbudget.search/files/workload.json
 *   adb shell am instrument -w -e perf 1 -e class app.urbudget.nativeapp.RegisterTypingDeviceCheck \
 *     app.urbudget.search.test/androidx.test.runner.AndroidJUnitRunner
 *
 * Each round: one warm-up pass, then three timed passes of every keystroke; p50 and p95 over the
 * round's timed keystrokes (the sorted sample at ⌈0.5n⌉ and ⌈0.95n⌉). The report is the rounds and
 * their medians, in register-typing.json in the app's external files folder and in the output.
 */
@RunWith(AndroidJUnit4::class)
class RegisterTypingDeviceCheck {
    private lateinit var session: EditSession
    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()

    @Before fun setup() {
        assumeTrue("Run only when asked: -e perf 1", InstrumentationRegistry.getArguments().getString("perf") == "1")
        requireEmulator()
        session = EditSession()
    }
    @After fun clean() { if (::session.isInitialized) session.close() }

    @Test fun baseAndCandidateInterleaved() = runBlocking {
        val file = File(session.context.getExternalFilesDir(null), "workload.json")
        assumeTrue("Push the workload first: $file", file.exists())
        // The engine gets the workload's own bytes: re-serializing 50,000 transactions in the test's
        // heap (192 MB on this device) runs out of memory before anything is timed.
        val id = created(file)
        session.track(id)
        NativeServices.call("library_open", JSONObject().put("id", id))
        val (keystrokes, budget) = JSONObject(file.readText()).let { document ->
            assertEquals("urbudget-search-workload", document.getString("format"))
            document.getJSONArray("keystrokes").let { list -> (0 until list.length()).map(list::getString) } to document.getJSONObject("budget")
        }
        val transactions = budget.getJSONArray("transactions").length()
        var began = System.nanoTime()
        val index = RegisterIndex.build(budget)
        val indexMs = (System.nanoTime() - began) / 1e6
        val reads = RegisterReads(NativeSearchService { method, params -> NativeServices.call(method, params) })
        began = System.nanoTime()
        val prepared = reads.prepared("")
        val prepareMs = (System.nanoTime() - began) / 1e6
        val today = java.time.LocalDate.now().toString()

        fun base(keys: String) = runBlocking { index.matching(RegisterIndex.Filter(search = keys)).size }
        fun candidate(keys: String): Int = runBlocking {
            val matches = reads.matches(prepared.revision, RegisterQueries.live(SavedViews.State(search = keys)), "", today)
            assertNotNull("The engine has register reads", matches)
            index.select(matches!!.members, "", "newest").size
        }
        // Both ways list the same receipts for every keystroke (the matcher's rules may differ from the
        // register's own on purpose; the count of keystrokes that differ is reported, not asserted).
        val differing = keystrokes.count { base(it) != candidate(it) }

        val rounds = JSONArray()
        val p50 = mutableMapOf("base" to mutableListOf<Double>(), "candidate" to mutableListOf())
        val p95 = mutableMapOf("base" to mutableListOf<Double>(), "candidate" to mutableListOf())
        repeat(ROUNDS * 2) { round ->
            val label = if (round % 2 == 0) "base" else "candidate"
            val samples = mutableListOf<Double>()
            repeat(4) { pass ->
                for (keys in keystrokes) {
                    val started = System.nanoTime()
                    if (label == "base") base(keys) else candidate(keys)
                    val ms = (System.nanoTime() - started) / 1e6
                    if (pass > 0) samples.add(ms)
                }
            }
            samples.sort()
            val (a, b) = percentile(samples, 0.5) to percentile(samples, 0.95)
            p50.getValue(label).add(a); p95.getValue(label).add(b)
            rounds.put(JSONObject().put("label", label).put("round", round / 2 + 1).put("p50", rounded(a)).put("p95", rounded(b)).put("max", rounded(samples.last()))
                // Apps can't read /proc/loadavg; the host's load is sampled beside the run by this time.
                .put("at", System.currentTimeMillis()))
        }
        val result = JSONObject()
            .put("client", "android device")
            .put("environment", "${android.os.Build.MODEL}, API ${android.os.Build.VERSION.SDK_INT}, ${android.os.Build.SUPPORTED_ABIS.first()}")
            .put("transactions", transactions).put("keystrokes", keystrokes.size)
            .put("indexMs", rounded(indexMs)).put("prepareMs", rounded(prepareMs))
            .put("differingKeystrokes", differing)
            .put("rounds", rounds)
            .put("median", JSONObject().apply {
                for (label in listOf("base", "candidate")) put(label, JSONObject().put("p50", rounded(median(p50.getValue(label)))).put("p95", rounded(median(p95.getValue(label)))))
            })
        val text = result.toString(2)
        Log.i("RegisterTyping", text)
        File(session.context.getExternalFilesDir(null), "register-typing.json").writeText(text)
        instrumentation.sendStatus(Activity.RESULT_FIRST_USER, Bundle().apply { putString("register-typing", result.toString()) })
        reads.releaseAll()
    }

    private fun percentile(sorted: List<Double>, p: Double) = sorted[maxOf(0, kotlin.math.ceil(p * sorted.size).toInt() - 1)]
    private fun median(values: List<Double>) = values.sorted()[values.size / 2]
    private fun rounded(v: Double) = String.format(Locale.ROOT, "%.1f", v).toDouble()

    private companion object { const val ROUNDS = 3 }

    /**
     * `create_budget` with the workload file's `budget`, local only, sent as the file's own bytes
     * (`{"budget":…,"format":…}` with `"localOnly":true` put first; the engine reads only the fields
     * it knows), so no copy of the budget is serialized in the Java heap.
     */
    private fun created(file: File): String {
        val bytes = file.readBytes()
        check(bytes.isNotEmpty() && bytes[0] == '{'.code.toByte()) { "The workload is a JSON object" }
        val head = "{\"version\":1,\"method\":\"create_budget\",\"params\":{\"localOnly\":true,".toByteArray()
        val request = ByteArray(head.size + bytes.size - 1 + 1)
        head.copyInto(request)
        bytes.copyInto(request, head.size, 1)
        request[request.size - 1] = '}'.code.toByte()
        val response = JSONObject(NativeBridge.service(String(request, Charsets.UTF_8)))
        check(response.optBoolean("ok")) { response.optString("error") }
        return response.getString("value")
    }
}
