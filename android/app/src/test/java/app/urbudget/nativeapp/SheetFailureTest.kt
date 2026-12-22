package app.urbudget.nativeapp

import android.app.Application
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.viewModelScope
import app.urbudget.nativeapp.ui.awaitChange
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test
import java.util.concurrent.Executors

/**
 * A sheet that waits for its change and says why it wasn't saved under its own fields (awaitChange,
 * showingOwnFailure): the app-wide error doesn't say it too, as the owner decided. Every other failure,
 * and one whose sheet has closed meanwhile, still does.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class SheetFailureTest {
    @Before fun english() = EnglishWords.install()
    @After fun format() = Money.configure(JSONObject().put("currency", "SAR"))

    private val refusal = "Enter a positive amount."

    /** A budget whose every write is refused with [refusal]. */
    private inner class Refusing : BudgetStorage {
        private val stored = JSONObject().put("schemaVersion", 2).put("name", "Home").put("currency", "SAR")
        private var opened = false
        override val identity = "budget-1"
        override val revision = "token-1"
        override fun read() = stored.toString()
        override fun open(): StoredBudget = if (opened) StoredBudget.Unchanged else { opened = true; StoredBudget.Parsed(JSONObject(stored.toString())) }
        override fun edit(steps: JSONArray, month: String, asOfMonth: String): BudgetEdit = throw IllegalStateException(refusal)
        override fun query(method: String, params: JSONObject, revision: String?): Any? = JSONObject()
    }

    private val engine = BudgetEngine { JSONObject().put("ok", true).put("value", JSONObject()).toString() }

    /** The model, loaded, run on a main thread of its own; [test] runs on that thread, as a sheet's tap does. */
    private fun withModel(test: suspend (BudgetViewModel) -> Unit) {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        Dispatchers.setMain(main)
        val store = ViewModelStore()
        var work: Job? = null
        try {
            val vm = ViewModelProvider(store, object : ViewModelProvider.Factory {
                @Suppress("UNCHECKED_CAST")
                override fun <T : ViewModel> create(modelClass: Class<T>): T = BudgetViewModel(Application(), BudgetRepository(Refusing(), engine, "2026-10")) as T
            })[BudgetViewModel::class.java]
            work = vm.viewModelScope.coroutineContext.job
            vm.settle()
            runBlocking { withTimeout(20_000) { withContext(main) { test(vm) } } }
        } finally {
            store.clear()
            work?.let { runBlocking { withTimeout(20_000) { it.join() } } }
            Dispatchers.resetMain(); main.close()
        }
    }

    private fun BudgetViewModel.settle() = runBlocking {
        val done = CompletableDeferred<Unit>()
        afterPending { done.complete(Unit) }
        withTimeout(20_000) { done.await() }
    }

    /** The budget renamed, as Settings › Budget sends it. */
    private fun BudgetViewModel.rename(onSuccess: () -> Unit = {}) =
        runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "setBudgetSettings").put("name", "Home again")), onSuccess = onSuccess)

    /** Sends a refused edit as a sheet does, [shown] saying whether the sheet is still there; what it said, once it's back. */
    private suspend fun BudgetViewModel.sheetSends(shown: Boolean): String {
        val said = CompletableDeferred<String>()
        awaitChange({ saved -> rename(saved) }, failed = { said.complete(it) }, shown = { shown }) { said.complete("saved") }
        return withTimeout(20_000) { said.await() }
    }

    @Test fun aFailureTheSheetSaysIsNotTheAppWideErrorToo() = withModel { vm ->
        val failures = vm.operationFailureEpoch
        assertEquals(refusal, vm.sheetSends(shown = true))
        assertEquals(failures + 1, vm.operationFailureEpoch)
        assertNull(vm.state.value.error)
    }

    @Test fun aSheetThatHasClosedLeavesItToTheAppWideError() = withModel { vm ->
        assertEquals(refusal, vm.sheetSends(shown = false))
        assertEquals(refusal, vm.state.value.error)
    }

    @Test fun everyOtherFailureIsStillTheAppWideError() = withModel { vm ->
        vm.sheetSends(shown = true)
        // The same edit sent by anything but a waiting sheet: the dialog says it.
        val done = CompletableDeferred<Unit>()
        vm.rename()
        vm.afterPending { done.complete(Unit) }
        withTimeout(20_000) { done.await() }
        assertEquals(refusal, vm.state.value.error)
        assertEquals(refusal, vm.operationFailureMessage)
    }
}
