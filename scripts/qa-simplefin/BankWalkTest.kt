package app.urbudget.nativeapp

import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.ext.junit.runners.AndroidJUnit4
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/** Each launch runs in a different instrumentation process with the same private local library. */
@RunWith(AndroidJUnit4::class)
class BankWalkTest {
    @Test fun exercise() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        Words.source = ResourceWords(context.resources)
        check(context.packageName == "app.urbudget.qual120bank.nativeapp")
        val phase = requireNotNull(InstrumentationRegistry.getArguments().getString("phase"))
        val directory = File(context.filesDir, "synthetic-bank")
        check(JSONObject(NativeBridge.initialize(context, directory.absolutePath)).getBoolean("ok"))
        fun call(method: String, params: JSONObject = JSONObject()): JSONObject {
            val request = JSONObject().put("version",1).put("method", method).put("params", params)
            return NativeServices.envelope(NativeBridge.service(request.toString())).value as JSONObject
        }
        check(call("cloud_status").getString("site") == "http://127.0.0.1:9765")
        val request = JSONObject().put("phase", phase)
        if (phase == "import") runBlocking {
            val budget = call("saved_budget").getJSONObject("budget")
            val checking = call("simplefin_sync").getJSONArray("reviews").getJSONObject(0)
            check(checking.getString("accountId") == "cash")
            val source = checking.getJSONArray("rows")
            val rows = prepareBankReview(List(source.length()) { source.getJSONObject(it) }, budget, false, checking.optJSONArray("candidateSets"))
            check(rows.size == 4)
            val editor = app.urbudget.nativeapp.ui.FilingEditor(emptyList(), rows, "smart") {}
            check(editor.remaining("PayPal", emptyMap()).isEmpty())
            val choices = bankReviewChoices(rows, rows.indices.associateWith { "new" }, false, "smart")
            request.put("nativeChoices",choices)
        }
        val result = call("qa_bank",request)
        check(result.getBoolean("passed") && result.getString("phase") == phase)
    }
}
