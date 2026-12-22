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
 * A2-F5 (Requests 35, 36): an engine refusal is a code, then the sentence a person reads. Android says
 * the sentence after any code, by the iPhone's rule (BudgetStore.readable), while what reads the code
 * (EngineCodes.of, the repository's conflict and review checks) still has it.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class EngineCodesTest {
    @Before fun english() = EnglishWords.install()
    @After fun format() = Money.configure(JSONObject().put("currency", "SAR"))

    private val sentence = "A newer UrBudget changed this budget on another device. Update UrBudget on this device to edit it."
    private val updateRequired = "UPDATE_REQUIRED: $sentence"

    @Test fun everyCodedRefusalReadsAsItsSentence() {
        assertEquals(sentence, EngineCodes.readable(updateRequired))
        assertEquals("The budget changed since it was read.", EngineCodes.readable("CONFLICT: The budget changed since it was read."))
        assertEquals("The category changed.", EngineCodes.readable("STALE_PREVIEW: The category changed."))
        // One the app doesn't know by name goes too, as on the iPhone.
        assertEquals("This device syncs under a new identity now.", EngineCodes.readable("INSTALLATION_REPLACED: This device syncs under a new identity now."))
        assertEquals("Category not found.", EngineCodes.readable("Category not found."))
        // What reads codes reads them from the refusal, where the runtime sends them apart from the sentence.
        assertEquals(EngineCodes.STALE, EngineCodes.of(ServiceError("STALE_PREVIEW", "The category changed.")))
        assertEquals(EngineCodes.STALE, EngineCodes.of(BudgetConflict(BudgetSnapshot(null, null, null, "2026-10", false), "The category changed.", "STALE_PREVIEW")))
        assertNull(EngineCodes.of(ServiceError("UPDATE_REQUIRED", sentence)))
        assertNull(EngineCodes.of(IllegalStateException("STALE_PREVIEW: The category changed.")))
    }

    @Test fun aMessageThatOnlyHasAColonIsLeftAlone() {
        assertEquals("Note: rent", EngineCodes.readable("Note: rent"))
        assertEquals("No payee is named Note: rent.", EngineCodes.readable("No payee is named Note: rent."))
        // A code starts the message: one inside it stays, and so does the sentence's own colon.
        assertEquals("Payee CONFLICT: rent", EngineCodes.readable("Payee CONFLICT: rent"))
        assertEquals("Note: rent", EngineCodes.readable("CONFLICT: Note: rent"))
    }

    /** A budget a newer app's cloud copy holds (A2-F1): it reads, and every write is refused with [refusal]. */
    private class Refusing(private val refusal: String) : BudgetStorage {
        private val stored = JSONObject().put("schemaVersion", 2).put("name", "Home").put("currency", "SAR")
        private var opened = false
        var tries = 0
        override val identity = "budget-1"
        override val revision = "token-1"
        override fun read() = stored.toString()
        override fun open(): StoredBudget = if (opened) StoredBudget.Unchanged else { opened = true; StoredBudget.Parsed(JSONObject(stored.toString())) }
        override fun edit(steps: JSONArray, month: String, asOfMonth: String): BudgetEdit { tries++; throw coded(refusal) }
        override fun query(method: String, params: JSONObject, revision: String?): Any? = JSONObject()
    }

    private val engine = BudgetEngine { JSONObject().put("ok", true).put("value", JSONObject()).toString() }

    /** The model on [storage], loaded, run on a main thread of its own: its writes go on real IO threads. */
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
            // The model's queue ends back on the main thread: it has, before that thread is taken away.
            work?.let { runBlocking { withTimeout(20_000) { it.join() } } }
            Dispatchers.resetMain(); main.close()
        }
    }

    /** Waits until everything queued on the model has run. */
    private fun BudgetViewModel.settle() = runBlocking {
        val done = CompletableDeferred<Unit>()
        afterPending { done.complete(Unit) }
        withTimeout(20_000) { done.await() }
    }

    /** The budget renamed, as Settings › Budget sends it. */
    private fun BudgetViewModel.rename() =
        runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "setBudgetSettings").put("name", "Home again")))

    @Test fun aRefusedEditReachesTheModelsErrorWithoutItsCode() {
        val storage = Refusing(updateRequired)
        withModel(storage) { vm ->
            val failures = vm.operationFailureEpoch
            vm.rename()
            vm.settle()
            assertEquals(1, storage.tries)
            assertEquals(failures + 1, vm.operationFailureEpoch)
            assertEquals(sentence, vm.state.value.error)
            // Not one a sheet answers itself.
            assertNull(vm.operationFailureCode)
            assertEquals("Home", vm.state.value.budget?.optString("name"))
        }
    }

    @Test fun aSheetStillReadsItsCodeWhileTheErrorSaysOnlyTheSentence() {
        withModel(Refusing("STALE_PREVIEW: The transactions these rules would change have changed.")) { vm ->
            vm.rename()
            vm.settle()
            assertEquals(EngineCodes.STALE, vm.operationFailureCode)
            assertEquals("The transactions these rules would change have changed.", vm.state.value.error)
        }
    }

    @Test fun aConflictRefusedAgainSaysOnlyItsSentence() {
        val storage = Refusing("CONFLICT: The budget changed since it was read.")
        withModel(storage) { vm ->
            vm.rename()
            vm.settle()
            // Read as a conflict (the raw code): tried again once on what's stored, then said.
            assertEquals(2, storage.tries)
            assertEquals("The budget changed since it was read.", vm.state.value.error)
        }
    }

    @Test fun whatTheModelIsToldToSayLosesItsCodeToo() {
        // A service's or a query's failure (their default onError), and every screen's notifyError.
        withModel(Refusing(updateRequired)) { vm ->
            vm.notifyError(updateRequired)
            assertEquals(sentence, vm.state.value.error)
            vm.notifyError("Note: rent")
            assertEquals("Note: rent", vm.state.value.error)
        }
    }
}

/** A refusal as the runtime sends it: "CODE: sentence" written here, its code apart. */
internal fun coded(text: String): ServiceError =
    Regex("^([A-Z_]{3,}): (.*)$").find(text)?.let { ServiceError(it.groupValues[1], it.groupValues[2]) } ?: ServiceError(null, text)
