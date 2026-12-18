package app.urbudget.nativeapp.ui

import android.app.Activity
import android.os.Bundle
import android.util.Log
import android.view.Choreographer
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasAnySibling
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.performClick
import androidx.compose.ui.text.AnnotatedString
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.EditSession
import app.urbudget.nativeapp.Kept
import app.urbudget.nativeapp.MainActivity
import app.urbudget.nativeapp.NativeBridge
import app.urbudget.nativeapp.NativePreferences
import app.urbudget.nativeapp.NativeServices
import app.urbudget.nativeapp.PageKeep
import app.urbudget.nativeapp.RegisterIndex
import app.urbudget.nativeapp.pageKey
import app.urbudget.nativeapp.requireEmulator
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong

/**
 * Register typing in the real app, input to rendered list (Search UrBudget, Request 57, check S05),
 * written so the same file builds against December without Search (`ce4c9093`) and the candidate:
 * it uses only what both have (the register's field, the view model's page keep, the register's
 * filter). Not a test, and it runs only when asked, one round per run:
 *
 *   adb push crates/target/search-workload/workload.json /sdcard/Android/data/<pkg>/files/workload.json
 *   adb push <the workload's "keystrokes" array as JSON> /sdcard/Android/data/<pkg>/files/keystrokes.json
 *   adb shell am instrument -w -e perf 1 -e class app.urbudget.nativeapp.ui.RegisterTypingUiCheck <pkg>.test/androidx.test.runner.AndroidJUnitRunner
 *
 * The workload's budget (50,611 transactions) is made and opened, the app starts on Transactions and
 * its own search field is opened. Each sample is one change of the field's text, from the change
 * (on the main thread) to the frame after the register's content for that text, on the budget as it
 * is then, was worked out and put on screen: the 150 ms the register waits for typing to settle is
 * in it, as a person sees it. Sets:
 * - `type`: the workload's 52 keystroke states (7 phrases, each typed from an empty field); one
 *   untimed pass, then three timed;
 * - `edit`: each phrase deleted from its end one character at a time (backspace), three timed passes;
 * - `save`: a transaction's memo saved at the same moment as the middle keystroke of each phrase, the
 *   sample ending only once the register shows that text on the saved budget; three passes.
 * The result is in `register-typing-ui.json` in the app's external files folder and in the output.
 * A change not on screen within 90 s (`-e stall <seconds>` for another limit; opening waits at least
 * 180 s) stops the round there, with what was measured, where it stopped and the heap then.
 */
@RunWith(AndroidJUnit4::class)
class RegisterTypingUiCheck {
    @get:Rule val compose = createEmptyComposeRule()
    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private lateinit var session: EditSession
    private lateinit var preferences: NativePreferences
    private var scenario: ActivityScenario<MainActivity>? = null
    private lateinit var vm: BudgetViewModel
    private lateinit var field: SemanticsMatcher

    @Before fun setup() {
        assumeTrue("Run only when asked: -e perf 1", InstrumentationRegistry.getArguments().getString("perf") == "1")
        requireEmulator()
        session = EditSession()
        preferences = NativePreferences(session.context)
        preferences.automaticSync = false
        preferences.automaticSchedules = false
        preferences.startPage = "transactions"
        AmountPrivacy.load(false)
    }

    @After fun clean() {
        scenario?.close()
        if (::preferences.isInitialized) { preferences.automaticSync = true; preferences.automaticSchedules = true; preferences.startPage = "budget" }
        if (::session.isInitialized) session.close()
    }

    @Test fun typingInTheRegister() {
        val file = File(session.context.getExternalFilesDir(null), "workload.json")
        assumeTrue("Push the workload first: $file", file.exists())
        // The keystrokes alone (keystrokes.json, the workload's list), so the 24 MB file isn't parsed in the app's heap.
        val keystrokes = JSONArray(File(file.parentFile, "keystrokes.json").readText()).let { list -> (0 until list.length()).map(list::getString) }
        var began = System.nanoTime()
        val id = created(file)
        session.track(id)
        NativeServices.call("library_open", JSONObject().put("id", id))
        val createMs = (System.nanoTime() - began) / 1e6

        began = System.nanoTime()
        scenario = ActivityScenario.launch(MainActivity::class.java).also { it.onActivity { activity -> vm = ViewModelProvider(activity)[BudgetViewModel::class.java] } }
        compose.waitUntil(maxOf(180L, stallSeconds) * 1000) { vm.state.value.budget != null }
        val transactions = vm.state.value.budget!!.getJSONArray("transactions").length()
        assertTrue("the workload's budget is open: $transactions", transactions > 50_000)
        // The whole register on screen first.
        compose.waitUntil(maxOf(180L, stallSeconds) * 1000) { shown("") != null }
        val openMs = (System.nanoTime() - began) / 1e6
        val heapAtOpen = usedHeapMb()

        // The register's own search: "Search and filter transactions" with Search, "Search" before it.
        val resources = session.context.resources
        val label = resources.getIdentifier("search_filter_transactions", "string", session.context.packageName).takeIf { it != 0 }
            ?: resources.getIdentifier("common_search", "string", session.context.packageName)
        compose.onAllNodes(hasContentDescription(resources.getString(label)) and hasClickAction()).onFirst().performClick()
        // The register's own field, beside its hint (other pages' fields may be composed out of sight), by its node from then on.
        val hint = resources.getString(resources.getIdentifier("register_search_hint", "string", session.context.packageName))
        val beside = hasSetTextAction() and hasAnySibling(hasText(hint))
        compose.waitUntil(10_000) { compose.onAllNodes(beside).fetchSemanticsNodes().size == 1 }
        val fieldId = compose.onNode(beside).fetchSemanticsNode().id
        field = SemanticsMatcher("the register's search field") { it.id == fieldId }

        // The phrases the keystrokes type (each starts from an empty field), for the edit and save sets.
        val phrases = buildList {
            for ((i, keys) in keystrokes.withIndex()) if (i + 1 == keystrokes.size || keystrokes[i + 1].length <= keys.length) add(keys)
        }
        val samples = linkedMapOf("type" to mutableListOf<Double>(), "edit" to mutableListOf(), "save" to mutableListOf())
        val counts = JSONObject()
        val saved = savable()
        var saves = 0

        var heapMax = heapAtOpen
        fun result() = JSONObject()
            .put("client", "android device, UI")
            .put("package", session.context.packageName)
            .put("environment", "${android.os.Build.MODEL}, API ${android.os.Build.VERSION.SDK_INT}, ${android.os.Build.SUPPORTED_ABIS.first()}")
            .put("heapLimitMb", Runtime.getRuntime().maxMemory() / 1_048_576)
            .put("transactions", transactions).put("keystrokes", keystrokes.size).put("saves", saves)
            .put("createMs", rounded(createMs)).put("openMs", rounded(openMs))
            .put("heapAtOpenMb", heapAtOpen).put("heapMaxMb", heapMax)
            .put("at", System.currentTimeMillis())
            .put("lines", counts)
            .apply {
                for ((set, values) in samples) {
                    if (values.isEmpty()) continue
                    val sorted = values.sorted()
                    put(set, JSONObject().put("n", sorted.size).put("p50", rounded(percentile(sorted, 0.5))).put("p95", rounded(percentile(sorted, 0.95)))
                        .put("max", rounded(sorted.last())).put("samples", JSONArray(values.map(::rounded))))
                }
            }
        fun run(text: String, set: String?, save: Boolean = false) {
            val ms = try { sample(text, if (save) saved.put("memo", "S05 save ${++saves}") else null) } catch (stalled: IllegalStateException) {
                // What was measured until then, and where it stopped, before failing.
                File(session.context.getExternalFilesDir(null), "register-typing-ui.json").writeText(result().put("stalledAt", text).put("stall", stalled.message).put("heapNowMb", usedHeapMb()).toString(2))
                throw stalled
            }
            if (set != null) samples.getValue(set).add(ms)
            if (set == "type") counts.put(text, lineCount(text))
            heapMax = maxOf(heapMax, usedHeapMb())
        }
        fun clear() = run("", null)

        // Untimed pass. `-e passes N` times N passes (3 unless asked).
        val passes = InstrumentationRegistry.getArguments().getString("passes")?.toIntOrNull() ?: 3
        for (keys in keystrokes) { if (keys.length == 1) clear(); run(keys, null) }
        repeat(passes) {
            for (keys in keystrokes) { if (keys.length == 1) clear(); run(keys, "type") }
            for (phrase in phrases) {
                clear(); run(phrase, null)
                for (n in phrase.length - 1 downTo 1) run(phrase.substring(0, n), "edit")
            }
            for (phrase in phrases) {
                clear()
                val middle = (phrase.length + 1) / 2
                for (n in 1..phrase.length) run(phrase.substring(0, n), if (n == middle) "save" else null, save = n == middle)
            }
        }
        clear()

        val result = result()
        val text = result.toString()
        Log.i("RegisterTypingUi", text)
        File(session.context.getExternalFilesDir(null), "register-typing-ui.json").writeText(result.toString(2))
        instrumentation.sendStatus(Activity.RESULT_FIRST_USER, Bundle().apply {
            putString("register-typing-ui", samples.entries.joinToString("; ") { (set, v) -> v.sorted().let { "$set n=${it.size} p50=${rounded(percentile(it, 0.5))} p95=${rounded(percentile(it, 0.95))}" } })
        })
    }

    /**
     * Sets the field to [text] (and saves [save] in the same main-thread turn), then waits for the
     * frame after the register's content for [text] on the current budget is kept: in milliseconds.
     */
    private fun sample(text: String, save: JSONObject?): Double {
        val done = CountDownLatch(1)
        val started = AtomicLong(0)
        val stop = AtomicBoolean(false)
        var rendered = 0L
        // Watching frames from before the change: from the change on, each frame asks whether the
        // content is kept, and the frame after the one that finds it is when it was on screen.
        instrumentation.runOnMainSync {
            val before = vm.state.value.budget
            val frames = object : Choreographer.FrameCallback {
                var seen = false
                override fun doFrame(frameTimeNanos: Long) {
                    if (stop.get()) return
                    if (seen) { rendered = System.nanoTime(); done.countDown(); return }
                    if (started.get() != 0L) seen = (save == null || vm.state.value.budget !== before) && shown(text) != null
                    Choreographer.getInstance().postFrameCallback(this)
                }
            }
            Choreographer.getInstance().postFrameCallback(frames)
        }
        compose.onNode(field).performSemanticsAction(SemanticsActions.SetText) { setText ->
            started.set(System.nanoTime())
            setText(AnnotatedString(text))
            if (save != null) vm.saveTransaction(JSONObject(save.toString()))
        }
        if (!done.await(stallSeconds, TimeUnit.SECONDS)) {
            stop.set(true)
            val field = compose.onNode(field).fetchSemanticsNode().config.getOrNull(SemanticsProperties.EditableText)
            var kept = ""
            instrumentation.runOnMainSync {
                @Suppress("UNCHECKED_CAST")
                kept = synchronized(vm.pages) { (PagesField.get(vm.pages) as HashMap<String, ArrayDeque<Kept>>)["register"]?.joinToString { k -> k.keys.drop(1).joinToString("|") }.orEmpty() }
            }
            error("“$text” never showed; the field says “$field”; the register keeps $kept")
        }
        return (rendered - started.get()) / 1e6
    }

    /** The register's content kept for [text] on the open budget, if it's been worked out. Main thread. */
    @Suppress("UNCHECKED_CAST")
    private fun shown(text: String): Kept? {
        val budget = vm.state.value.budget ?: return null
        val key = pageKey(budget)
        val pages = synchronized(vm.pages) { (PagesField.get(vm.pages) as HashMap<String, ArrayDeque<Kept>>)["register"]?.toList() }.orEmpty()
        return pages.firstOrNull { kept ->
            kept.keys.size >= 2 && kept.keys[0] == key && (kept.keys[1] as? RegisterIndex.Filter)?.let { it.search == text && it.account.isEmpty() } == true
        }
    }

    /** How many transactions the register lists for [text] (the content is the screen's own private class). */
    private fun lineCount(text: String): Int {
        var count = -1
        instrumentation.runOnMainSync {
            val content = shown(text)?.value ?: return@runOnMainSync
            val lines = content.javaClass.getDeclaredMethod("getLines").apply { isAccessible = true }.invoke(content) as List<*>
            count = lines.count { it?.javaClass?.simpleName == "TxLine" }
        }
        return count
    }

    /** A plain expense (one categorized line, no transfer) to save a new memo on. */
    private fun savable(): JSONObject {
        val list = vm.state.value.budget!!.getJSONArray("transactions")
        for (i in 0 until list.length()) {
            val t = list.getJSONObject(i)
            val splits = t.optJSONArray("splits")
            if (splits == null || splits.length() != 1 || splits.getJSONObject(0).isNull("categoryId")) continue
            if (!t.isNull("transferAccountId") && t.optString("transferAccountId").isNotEmpty()) continue
            if (t.optLong("amount") >= 0) continue
            return JSONObject(t.toString())
        }
        error("no plain expense in the workload")
    }

    private fun usedHeapMb(): Long = Runtime.getRuntime().let { (it.totalMemory() - it.freeMemory()) / 1_048_576 }

    private fun percentile(sorted: List<Double>, p: Double) = sorted[maxOf(0, kotlin.math.ceil(p * sorted.size).toInt() - 1)]
    private fun rounded(v: Double) = String.format(Locale.ROOT, "%.1f", v).toDouble()

    /** `create_budget` with the workload file's own bytes (as RegisterTypingDeviceCheck does), local only. */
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

    private companion object {
        /** A change whose content isn't on screen by then has stalled (GC-bound, starved or stuck): the round stops there. */
        val stallSeconds get() = InstrumentationRegistry.getArguments().getString("stall")?.toLongOrNull() ?: 90L
        val PagesField = PageKeep::class.java.getDeclaredField("pages").apply { isAccessible = true }
    }
}
