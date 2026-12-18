package app.urbudget.nativeapp

import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File
import kotlin.time.Duration.Companion.minutes

/**
 * Register typing on the shared search workload (Search UrBudget, Request 57, check S05): the
 * register index is prepared once, then each state of the workload's keystrokes is matched by the
 * register's own filter ([RegisterIndex.matching]), timed on the host JVM. That is the base, and
 * the register's fallback now. What the register does now (`register_prepare`, then
 * `register_query`, then [RegisterIndex.select]) needs the engine, which the host JVM can't load:
 * its JNI entry points are built for Android only and start through the Android Keystore. A device
 * times it, against this base, in RegisterTypingDeviceCheck.
 *
 * Opt-in, as the Rust benchmarks are. Write the workload, then run (a single-use daemon takes the
 * variables from this shell):
 *
 *     cargo run -p urbudget-core --features test-support --example search_workload -- crates/target/search-workload/workload.json
 *     URBUDGET_SEARCH_BENCH=1 URBUDGET_SEARCH_BENCH_LABEL=baseline bash gradlew --no-daemon :app:testDebugUnitTest \
 *       --offline -PandroidAbis=arm64-v8a --tests '*RegisterTypingBenchTest*'
 *
 * One warm-up pass, then three timed passes of every keystroke; p50 and p95 are over all timed
 * keystrokes (the sorted sample at ⌈0.5n⌉ and ⌈0.95n⌉), as the desktop and iOS report them.
 */
class RegisterTypingBenchTest {
    @Test fun registerTypingOnTheSharedSearchWorkload() = runTest(timeout = 30.minutes) {
        assumeTrue("Opt-in: set URBUDGET_SEARCH_BENCH=1.", System.getenv("URBUDGET_SEARCH_BENCH") == "1")
        val path = System.getenv("URBUDGET_SEARCH_WORKLOAD") ?: File("../../crates/target/search-workload/workload.json").absolutePath
        val document = JSONObject(File(path).readText())
        assertEquals("urbudget-search-workload", document.getString("format"))
        val keystrokes = document.getJSONArray("keystrokes").let { list -> (0 until list.length()).map(list::getString) }
        val budget = document.getJSONObject("budget")

        var started = System.nanoTime()
        val index = RegisterIndex.build(budget)
        val initial = (System.nanoTime() - started) / 1e6

        // The keystrokes, phrase by phrase: each phrase starts from one character in an empty field.
        val phrases = mutableListOf<MutableList<String>>()
        for (keys in keystrokes) {
            if (keys.codePointCount(0, keys.length) == 1 || phrases.isEmpty()) phrases.add(mutableListOf())
            phrases.last().add(keys)
        }
        val samples = mutableListOf<Double>()
        val byPhrase = linkedMapOf<String, MutableList<Double>>()
        var found = 0
        repeat(4) { pass ->
            for (phrase in phrases) for (keys in phrase) {
                started = System.nanoTime()
                found += index.matching(RegisterIndex.Filter(search = keys)).size
                val ms = (System.nanoTime() - started) / 1e6
                if (pass == 0) continue
                samples.add(ms)
                byPhrase.getOrPut(phrase.last()) { mutableListOf() }.add(ms)
            }
        }
        samples.sort()
        fun percentile(sorted: List<Double>, p: Double) = sorted[maxOf(0, kotlin.math.ceil(p * sorted.size).toInt() - 1)]
        fun rounded(v: Double) = Math.round(v * 10) / 10.0
        val result = JSONObject()
            .put("client", "android")
            .put("label", System.getenv("URBUDGET_SEARCH_BENCH_LABEL") ?: "")
            .put("environment", "host JVM ${System.getProperty("java.version")}, RegisterIndex.matching")
            .put("transactions", budget.getJSONArray("transactions").length())
            .put("keystrokes", keystrokes.size)
            .put("samples", samples.size)
            .put("initialMs", rounded(initial))
            .put("p50", rounded(percentile(samples, 0.5)))
            .put("p95", rounded(percentile(samples, 0.95)))
            .put("max", rounded(samples.last()))
            .put("phrases", JSONObject().apply {
                byPhrase.forEach { (name, values) ->
                    val sorted = values.sorted()
                    put(name, JSONObject().put("p50", rounded(percentile(sorted, 0.5))).put("p95", rounded(percentile(sorted, 0.95))))
                }
            })
            .put("found", found)
        println("register-typing $result")
        System.getenv("URBUDGET_SEARCH_BENCH_OUT")?.let { File(it).writeText(result.toString(2)) }
    }
}
