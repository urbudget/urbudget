package app.urbudget.nativeapp

import android.app.Application
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import java.util.concurrent.Executors

/**
 * Library › Unsaved changes › Restore changes (BudgetViewModel.restoreRecovery): the recovery file's
 * change is one change Undo takes back, reviewed first when it touches reconciled entries, and the
 * page's own message runs only once it's saved.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class RecoveryRestoreModelTest {
    @Before fun english() = EnglishWords.install()
    @After fun format() = Money.configure(JSONObject().put("currency", "SAR"))

    /** A budget with a recovery file whose change needs approval (`restore_recovery`). */
    private class Recovering : BudgetStorage {
        private var stored = JSONObject().put("schemaVersion", 2).put("name", "Home").put("currency", "SAR")
        private var opened = false
        private var token = 1
        override val identity = "budget-1"
        override val revision get() = "token-$token"
        override var canUndo = false
        /** The name the change that wasn't saved gives the budget; null once it's saved. */
        var kept: String? = "Home, edited"
        val sent = mutableListOf<String?>()
        override fun read() = stored.toString()
        override fun open(): StoredBudget = if (opened) StoredBudget.Unchanged else { opened = true; StoredBudget.Parsed(JSONObject(stored.toString())) }
        override fun query(method: String, params: JSONObject, revision: String?): Any? = JSONObject()
        override fun restoreRecovery(month: String, asOfMonth: String, approval: String?): BudgetEdit {
            sent += approval
            // Its review first, with nothing saved (A3).
            if (approval == null) return BudgetEdit(JSONObject(), null, JSONObject().put("approvals", JSONArray().put("reconciled")).put("previewKey", "key-1"))
            val patch = JSONObject().put("name", kept!!)
            stored = applyBudgetPatch(stored, patch); token++; canUndo = true; kept = null
            return BudgetEdit(patch, null)
        }
    }

    private val engine = BudgetEngine { JSONObject().put("ok", true).put("value", JSONObject()).toString() }

    /** The model on [storage], loaded, run on a main thread of its own, as EngineCodesTest runs it. */
    private fun withModel(storage: BudgetStorage, test: (BudgetViewModel) -> Unit) {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        Dispatchers.setMain(main)
        val store = ViewModelStore()
        var work: Job? = null
        try {
            val vm = ViewModelProvider(store, object : ViewModelProvider.Factory {
                @Suppress("UNCHECKED_CAST")
                override fun <T : ViewModel> create(modelClass: Class<T>): T = BudgetViewModel(Application(), BudgetRepository(storage, engine, "2026-10")) as T
            })[BudgetViewModel::class.java]
            work = vm.viewModelScope.coroutineContext.job
            vm.settle()
            assertEquals("Home", vm.state.value.budget?.optString("name"))
            test(vm)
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

    @Test fun approvedItsSavedOnceWithTheReviewsKey() {
        val storage = Recovering()
        withModel(storage) { vm ->
            val asked = mutableListOf<String>()
            vm.askReview = { asked += it.optString("previewKey"); ReviewAnswer.APPROVE }
            var said = 0
            vm.restoreRecovery { said++ }
            vm.settle()
            assertEquals(listOf("key-1"), asked)
            assertEquals(listOf(null, "key-1"), storage.sent)
            assertEquals("Home, edited", vm.state.value.budget?.optString("name"))
            assertTrue("Undo takes it back", vm.state.value.undoAvailable)
            assertEquals(1, said)
            assertNull(vm.state.value.error)
        }
    }

    @Test fun laterSavesNothingAndKeepsTheFile() {
        val storage = Recovering()
        withModel(storage) { vm ->
            vm.askReview = { ReviewAnswer.LATER }
            var said = 0
            vm.restoreRecovery { said++ }
            vm.settle()
            assertEquals(listOf<String?>(null), storage.sent)
            assertEquals("Home", vm.state.value.budget?.optString("name"))
            assertFalse(vm.state.value.undoAvailable)
            assertEquals("Home, edited", storage.kept)
            assertEquals(0, said)
        }
    }
}
