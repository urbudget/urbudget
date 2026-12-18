package app.urbudget.nativeapp

import android.os.Debug
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.search.BudgetIdentity
import app.urbudget.nativeapp.search.HandlerInfo
import app.urbudget.nativeapp.search.NativeSearchService
import app.urbudget.nativeapp.search.RegisterReads
import app.urbudget.nativeapp.search.SearchContext
import app.urbudget.nativeapp.search.SearchPage
import app.urbudget.nativeapp.search.SearchRoutes
import app.urbudget.nativeapp.search.SearchScope
import app.urbudget.nativeapp.search.SearchSession
import app.urbudget.nativeapp.search.SearchWire
import app.urbudget.nativeapp.search.SourceState
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.Locale

/**
 * S15 on Android (Request 57), opt-in (`-e perf 1`): global search through the phone's own session
 * client on the search workload (push `workload.json` and `keystrokes.json` to the app's external
 * files folder first). Times the first result from a cold session, warm typing, a superseded request,
 * the first result after an edit and while saves land, and reads the process's memory with the
 * register's index and search's both open. Writes `search-performance.json` there.
 */
@RunWith(AndroidJUnit4::class)
class SearchPerformanceDeviceCheck {
    private lateinit var edits: EditSession
    private val service = NativeSearchService { method, params -> NativeServices.call(method, params) }
    private val files get() = InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir(null)!!

    @Before fun setup() {
        assumeTrue("opt-in: -e perf 1", InstrumentationRegistry.getArguments().getString("perf") == "1")
        requireEmulator()
        edits = EditSession()
    }
    @After fun clean() { if (::edits.isInitialized) edits.close() }

    private fun token() = (NativeServices.call("native_budget_status") as JSONObject).getString("token")
    private fun context(id: String, token: String) = SearchContext(
        scene = "main", profile = "local", budget = BudgetIdentity(id, token), access = "open", capabilities = SearchWire.CAPABILITIES,
        handlers = SearchRoutes.HANDLERS.map { HandlerInfo(it) }, language = "en", hideAmounts = false, viewMonth = "2026-12", asOfDate = "2026-12-17", page = "transactions",
    )

    /** One request to its settled page (the budget's index ready), in ms; null when a newer request superseded it. */
    private fun timed(session: SearchSession, text: String, scope: SearchScope = SearchScope.All): Pair<Double, SearchPage?> {
        val start = System.nanoTime()
        while (true) {
            val (number, request) = session.next(text, scope)!!
            val page = session.query(number, request) ?: return (System.nanoTime() - start) / 1e6 to null
            if (page.source("budget") != SourceState.Loading) return (System.nanoTime() - start) / 1e6 to page
            Thread.sleep(5)
        }
    }

    private fun memory(): JSONObject {
        val status = File("/proc/self/status").readLines().associate { it.substringBefore(':') to it.substringAfter(':').trim() }
        val runtime = Runtime.getRuntime()
        return JSONObject().put("nativeAllocatedMb", mb(Debug.getNativeHeapAllocatedSize())).put("javaUsedMb", mb(runtime.totalMemory() - runtime.freeMemory()))
            .put("rssMb", kb(status["VmRSS"])).put("peakRssMb", kb(status["VmHWM"]))
    }
    private fun mb(bytes: Long) = rounded(bytes / 1_048_576.0)
    private fun kb(value: String?) = value?.substringBefore(' ')?.toLongOrNull()?.let { rounded(it / 1024.0) }
    private fun rounded(v: Double) = String.format(Locale.ROOT, "%.1f", v).toDouble()
    private fun stats(samples: List<Double>): JSONObject {
        val sorted = samples.sorted()
        fun at(p: Double) = sorted[maxOf(0, kotlin.math.ceil(p * sorted.size).toInt() - 1)]
        return JSONObject().put("n", sorted.size).put("p50", rounded(at(0.5))).put("p95", rounded(at(0.95))).put("max", rounded(sorted.last()))
    }

    @Test fun searchOnTheWorkload() {
        val workload = File(files, "workload.json")
        val keystrokes = JSONArray(File(files, "keystrokes.json").readText()).let { a -> List(a.length()) { a.getString(it) } }
        val result = JSONObject().put("client", "android").put("device", "${android.os.Build.MODEL} API ${android.os.Build.VERSION.SDK_INT}")
            .put("environment", "emulator").put("heapLimitMb", Runtime.getRuntime().maxMemory() / 1_048_576)
        result.put("memoryBefore", memory())
        var start = System.nanoTime()
        val id = created(workload)
        edits.track(id)
        NativeServices.call("library_open", JSONObject().put("id", id))
        // The app's own copy of the budget, as every page has it.
        val vm = edits.model()
        result.put("createAndOpenMs", rounded((System.nanoTime() - start) / 1e6)).put("memoryOpened", memory())

        // The register's index, as the Transactions page holds it while search is open.
        val reads = RegisterReads(service)
        start = System.nanoTime()
        val prepared = reads.prepared(token())
        result.put("registerPrepareMs", rounded((System.nanoTime() - start) / 1e6)).put("receipts", prepared.ids.size).put("memoryRegister", memory())

        // Cold: the session opens and its index builds; the first settled result.
        val session = SearchSession(service)
        start = System.nanoTime()
        session.open(context(id, token()))
        val openMs = (System.nanoTime() - start) / 1e6
        val (coldMs, cold) = timed(session, "Market")
        result.put("openMs", rounded(openMs)).put("firstResultMs", rounded(coldMs)).put("firstResultRows", cold?.groups?.sumOf { it.hits.size } ?: 0)
            .put("memorySearchOpen", memory())

        // Warm typing: three passes over the 52 states, each typed from an empty field.
        val warm = mutableListOf<Double>()
        val nativeGrowth = mutableListOf<Double>()
        repeat(3) {
            for (text in keystrokes) {
                val before = Debug.getNativeHeapAllocatedSize()
                warm += timed(session, text).first
                nativeGrowth += (Debug.getNativeHeapAllocatedSize() - before) / 1_048_576.0
            }
        }
        result.put("warm", stats(warm)).put("nativeGrowthPerKeystrokeMb", stats(nativeGrowth)).put("memoryAfterTyping", memory())

        // A superseded request: asked, then a newer one before its reply is read. Its reply is never shown.
        val superseded = mutableListOf<Double>()
        var shown = 0
        repeat(10) { i ->
            val (n1, r1) = session.next("Market Map", SearchScope.All)!!
            session.next("Market Maple $i", SearchScope.All)
            val t = System.nanoTime()
            if (session.query(n1, r1) != null) shown++
            superseded += (System.nanoTime() - t) / 1e6
        }
        result.put("superseded", stats(superseded)).put("supersededShown", shown)

        // An edit, then the first result after the refresh; then typing while saves land between keystrokes.
        val record = savable(vm.state.value.budget!!)
        val afterEdit = mutableListOf<Double>()
        val refreshMs = mutableListOf<Double>()
        for ((i, text) in keystrokes.take(12).withIndex()) {
            edits.onMain { vm.saveTransaction(JSONObject(record.toString()).put("memo", "S15 save $i")) }
            vm.settle()
            val t = System.nanoTime()
            session.refresh(context(id, token()))
            refreshMs += (System.nanoTime() - t) / 1e6
            afterEdit += timed(session, text).first
        }
        result.put("refreshAfterSave", stats(refreshMs)).put("firstResultAfterSave", stats(afterEdit)).put("memoryAfterSaves", memory())
        val (memoMs, memo) = timed(session, "S15 save 11", SearchScope.Transactions)
        // The best match is a hit too: in Transactions the one receipt with that memo is usually it.
        val memoHits = listOfNotNull(memo?.best) + memo?.groups?.flatMap { it.hits }.orEmpty()
        result.put("savedMemoFoundMs", rounded(memoMs)).put("savedMemoFound", memoHits.any { it.kind == "transaction" && it.destination?.text("transactionId") == record.getString("id") })

        session.close(); reads.releaseAll()
        result.put("memoryClosed", memory())
        File(files, "search-performance.json").writeText(result.toString(2))
        InstrumentationRegistry.getInstrumentation().sendStatus(0, android.os.Bundle().apply { putString("search-performance", result.toString()) })
    }

    private fun savable(budget: JSONObject): JSONObject {
        val list = budget.getJSONArray("transactions")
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

    /** `create_budget` with the workload file's own bytes, local only. */
    private fun created(file: File): String {
        val bytes = file.readBytes()
        check(bytes.isNotEmpty() && bytes[0] == '{'.code.toByte()) { "The workload is a JSON object" }
        val head = "{\"version\":1,\"method\":\"create_budget\",\"params\":{\"localOnly\":true,".toByteArray()
        val request = ByteArray(head.size + bytes.size)
        head.copyInto(request)
        bytes.copyInto(request, head.size, 1)
        request[request.size - 1] = '}'.code.toByte()
        val response = JSONObject(NativeBridge.service(String(request, Charsets.UTF_8)))
        check(response.optBoolean("ok")) { response.optString("error") }
        return response.getString("value")
    }
}
