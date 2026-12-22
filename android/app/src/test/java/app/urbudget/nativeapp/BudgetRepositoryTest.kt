package app.urbudget.nativeapp

import kotlinx.coroutines.async
import kotlinx.coroutines.test.runTest
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import java.io.IOException

class BudgetRepositoryTest {
    @Test fun replayWithANewerRevisionCarriesTheCompleteCurrentBudget() {
        val current = JSONObject(BUDGET).put("name", "Newer")
        val reply = JSONObject().put("token", "v3").put("patch", JSONObject())
            .put("replayed", true).put("budget", current)
        assertSame(current, BudgetEdit.decode(reply, "v2")?.budget)
    }

    @org.junit.Before fun english() = EnglishWords.install()
    // The real Rust engine is exercised by instrumentation. This deterministic fake isolates
    // persistence ordering and failure recovery, without implementing any financial arithmetic.
    private val engine = BudgetEngine { text ->
        val request = JSONObject(text)
        if (request.optJSONObject("budget")?.optBoolean("invalid") == true) {
            JSONObject().put("ok", false).put("error", "Invalid test budget").toString()
        } else {
            val value = when (request.getString("method")) {
                "defaultBudget", "sampleBudget" -> JSONObject(BUDGET)
                "validate" -> JSONObject.NULL
                "put" -> put(request.getJSONObject("budget"), request.getJSONObject("params"))
                else -> JSONObject()
            }
            JSONObject().put("ok", true).put("value", value).toString()
        }
    }
    private fun store(saved: String? = null) = MemoryBudgetStore(saved, engine)

    /** A stand-in command: `set`'s keys put on the budget, and each of `records` merged by id into its collection. */
    private fun put(budget: JSONObject, params: JSONObject): JSONObject {
        params.optJSONObject("set")?.let { set -> set.keys().forEach { budget.put(it, set.get(it)) } }
        params.optJSONArray("records")?.let { list ->
            for (i in 0 until list.length()) {
                val change = list.getJSONObject(i)
                val collection = change.getString("collection")
                val record = change.getJSONObject("record")
                val rows = budget.records(collection).toMutableList()
                val at = rows.indexOfFirst { it.optString("id") == record.getString("id") }
                val merged = if (at >= 0) rows[at] else JSONObject().also { rows += it }
                record.keys().forEach { merged.put(it, record.get(it)) }
                budget.put(collection, JSONArray(rows))
            }
        }
        return budget
    }

    /** The stand-in command through the repository, as an editor's change goes: [set] on the budget, [records] merged. */
    private suspend fun BudgetRepository.put(guard: BudgetEditGuard? = null, set: JSONObject = JSONObject(), vararg records: Pair<String, JSONObject>) =
        command("put", JSONObject().put("set", set).put("records", JSONArray(records.map { (collection, record) -> JSONObject().put("collection", collection).put("record", record) })), guard)

    @Test fun failedWriteDoesNotPublish() = runTest {
        val storage = store(BUDGET)
        val repository = BudgetRepository(storage, engine, "2026-10")
        repository.load()
        storage.fail = true
        try { repository.put(set = JSONObject().put("name", "Unsaved")); fail("Expected write failure") } catch (_: IOException) {}
        assertEquals("Original", JSONObject(repository.exportBudget()!!).getString("name"))
        assertFalse(repository.selectMonth("2026-10").undoAvailable)
        storage.fail = false
        repository.put(set = JSONObject().put("name", "Saved"))
        assertEquals("Saved", JSONObject(storage.saved!!).getString("name"))
    }

    @Test fun samplesAreMarkedWhenCreated() = runTest {
        val repository = BudgetRepository(store(), engine, "2026-10")
        repository.load()
        assertNotNull(repository.create("Sample budget", "SAR", sample = true).budget!!.optJSONObject("sample"))
        assertFalse(repository.create("My budget", "SAR", sample = false).budget!!.has("sample"))
    }

    @Test fun invalidImportLeavesLastDurableBudgetUntouched() = runTest {
        val storage = store(BUDGET)
        val repository = BudgetRepository(storage, engine, "2026-10")
        val shown = repository.load().budget
        try { repository.importBudget(JSONObject(BUDGET).put("invalid", true).toString(), shown); fail("Expected validation failure") } catch (_: IllegalArgumentException) {}
        assertEquals(BUDGET, storage.saved)
        assertEquals(BUDGET, repository.exportBudget())
    }

    @Test fun editingPreservesUnknownRootRecordAndNestedFields() = runTest {
        val original = JSONObject(BUDGET).put("futureRoot", JSONObject().put("keep", true))
            .put("accounts", JSONArray().put(JSONObject().put("id", "cash").put("name", "Before").put("futureField", JSONObject().put("nested", 7))))
        val storage = store(original.toString())
        val repository = BudgetRepository(storage, engine, "2026-10")
        repository.load()
        repository.put(records = arrayOf("accounts" to JSONObject().put("id", "cash").put("name", "After")))
        val saved = JSONObject(storage.saved!!)
        assertTrue(saved.getJSONObject("futureRoot").getBoolean("keep"))
        assertEquals(7, saved.getJSONArray("accounts").getJSONObject(0).getJSONObject("futureField").getInt("nested"))
    }

    @Test fun concurrentEditsSerializeAgainstLatestDurableSnapshot() = runTest {
        val storage = store(BUDGET)
        val repository = BudgetRepository(storage, engine, "2026-10")
        repository.load()
        val first = async { repository.put(set = JSONObject().put("first", true)) }
        val second = async { repository.put(set = JSONObject().put("second", true)) }
        first.await(); second.await()
        val saved = JSONObject(storage.saved!!)
        assertTrue(saved.getBoolean("first"))
        assertTrue(saved.getBoolean("second"))
    }

    @Test fun anImportReplacesTheBudgetShownInPlace() = runTest {
        val storage = store(BUDGET)
        val repository = BudgetRepository(storage, engine, "2026-10")
        val shown = repository.load()
        val imported = repository.importBudget(JSONObject(BUDGET).put("name", "Imported").toString(), shown.budget)
        assertEquals("Imported", imported.budget!!.getString("name"))
        assertEquals("Imported", JSONObject(storage.saved!!).getString("name"))
        assertEquals("The same budget, its content replaced", shown.identity, imported.identity)
    }

    @Test fun queuedEditorCannotOverwriteARecordChangedByEarlierRefresh() = runTest {
        val initial = JSONObject(BUDGET).put("accounts", JSONArray().put(JSONObject().put("id", "cash").put("name", "Before")))
        val storage = store(initial.toString())
        val repository = BudgetRepository(storage, engine, "2026-10")
        val opened = repository.load()
        val guard = BudgetEditGuard.record(opened.budget, opened.identity, "accounts", "cash")
        // A sync queued ahead of the edit publishes a fresh durable record after the
        // editor has already confirmed its old values but before its command executes.
        storage.saved = initial.put("accounts", JSONArray().put(JSONObject().put("id", "cash").put("name", "Remote name"))).toString()
        repository.load()
        try {
            repository.put(guard, records = arrayOf("accounts" to JSONObject().put("id", "cash").put("name", "Old editor name")))
            fail("Expected a stale editor conflict")
        } catch (expected: IllegalArgumentException) { assertTrue(expected.message!!.contains("changed")) }
        assertEquals("Remote name", JSONObject(storage.saved!!).records("accounts").single().getString("name"))
        assertFalse(repository.selectMonth("2026-10").undoAvailable)
    }

    @Test fun independentQueuedAccountLinksPreserveBothChangesAndImportedMetadata() = runTest {
        val initial = JSONObject(BUDGET).put("accounts", JSONArray()
            .put(JSONObject().put("id", "cash").put("name", "Cash").put("unknown", JSONObject().put("version", 7)))
            .put(JSONObject().put("id", "card").put("name", "Card")))
        val storage = store(initial.toString())
        val repository = BudgetRepository(storage, engine, "2026-10")
        val opened = repository.load()
        val cash = BudgetEditGuard.record(opened.budget, opened.identity, "accounts", "cash")
        val card = BudgetEditGuard.record(opened.budget, opened.identity, "accounts", "card")
        repository.put(cash, records = arrayOf("accounts" to JSONObject().put("id", "cash").put("simplefinId", "bank-cash")))
        repository.put(card, records = arrayOf("accounts" to JSONObject().put("id", "card").put("simplefinId", "bank-card")))
        val accounts = JSONObject(storage.saved!!).records("accounts")
        assertEquals(listOf("bank-cash", "bank-card"), accounts.map { it.getString("simplefinId") })
        assertEquals(7, accounts.first().getJSONObject("unknown").getInt("version"))
    }

    @Test fun recordGuardAllowsUnrelatedRefreshButRejectsIdenticalOtherBudget() = runTest {
        val original = JSONObject(BUDGET).put("accounts", JSONArray().put(JSONObject().put("id", "cash").put("name", "Cash")))
        val storage = store(original.toString())
        val repository = BudgetRepository(storage, engine, "2026-10")
        val opened = repository.load()
        val guard = BudgetEditGuard.record(opened.budget, opened.identity, "accounts", "cash")
        storage.saved = original.put("remoteField", true).toString()
        repository.load()
        repository.put(guard, records = arrayOf("accounts" to JSONObject().put("id", "cash").put("name", "Updated")))
        assertTrue(JSONObject(storage.saved!!).getBoolean("remoteField"))
        val next = repository.load()
        val nextGuard = BudgetEditGuard.record(next.budget, next.identity, "accounts", "cash")
        storage.identity = "second-budget"
        repository.load()
        try { repository.put(nextGuard, JSONObject().put("name", "Wrong budget")); fail("Expected switched budget conflict") }
        catch (expected: IllegalArgumentException) { assertTrue(expected.message!!.contains("open budget")) }
        assertEquals("Original", JSONObject(storage.saved!!).getString("name"))
    }

    @Test fun movingBankLinkRejectsChangedDestinationBeforeUnlinkingSource() = runTest {
        val original = JSONObject(BUDGET).put("accounts", JSONArray()
            .put(JSONObject().put("id", "source").put("simplefin", JSONObject().put("id", "bank")))
            .put(JSONObject().put("id", "destination").put("name", "Before")))
        val storage = store(original.toString())
        val repository = BudgetRepository(storage, engine, "2026-10")
        val opened = repository.load()
        val guard = BudgetEditGuard.recordSet(opened.budget, opened.identity, "accounts", listOf("source", "destination"))
        storage.saved = original.also { it.records("accounts").last().put("name", "Changed by sync") }.toString()
        repository.load()
        try {
            repository.put(guard, records = arrayOf("accounts" to JSONObject().put("id", "source").put("simplefin", JSONObject.NULL),
                "accounts" to JSONObject().put("id", "destination").put("simplefin", JSONObject().put("id", "bank"))))
            fail("Expected a stale link destination conflict")
        } catch (_: IllegalArgumentException) {}
        assertEquals("bank", JSONObject(storage.saved!!).records("accounts").first().getJSONObject("simplefin").getString("id"))
        assertFalse(JSONObject(storage.saved!!).records("accounts").last().has("simplefin"))
    }

    @Test fun aQueuedImportCannotReplaceANewlyOpenedIdenticalBudget() = runTest {
        val storage = store(BUDGET)
        val repository = BudgetRepository(storage, engine, "2026-10")
        val opened = repository.load()
        storage.identity = "second-budget"
        repository.load()
        try { repository.importBudget(JSONObject(BUDGET).put("name", "Imported").toString(), opened.budget); fail("Expected import identity conflict") }
        catch (conflict: BudgetConflict) { assertEquals("second-budget", conflict.snapshot.identity) }
        assertEquals(BUDGET, storage.saved)
    }

    /** Nothing open makes a new budget; an open one that couldn't be shown is replaced, so a backup can mend it. */
    @Test fun anImportWithNothingShownMakesOrMendsTheBudget() = runTest {
        for (source in listOf(null, JSONObject(BUDGET).put("invalid", true).toString())) {
            val storage = store(source)
            val repository = BudgetRepository(storage, engine, "2026-10")
            try { repository.load() } catch (_: Exception) {}
            repository.importBudget(BUDGET, null)
            assertEquals("Original", JSONObject(storage.saved!!).getString("name"))
        }
    }

    @Test fun replacementRejectsRefreshedBudgetEvenWhenCurrentIdentityIsUnchanged() = runTest {
        val storage = store(BUDGET)
        val repository = BudgetRepository(storage, engine, "2026-10")
        val opened = repository.load()
        storage.saved = JSONObject(BUDGET).put("name", "Synced").toString()
        repository.load()
        try { repository.importBudget(BUDGET, opened.budget); fail("Expected replacement revision conflict") } catch (conflict: BudgetConflict) {
            assertEquals(Words[R.string.guard_replacement_changed], conflict.message)
            assertEquals("Synced", conflict.snapshot.budget!!.getString("name"))
        }
        assertEquals("Synced", JSONObject(storage.saved!!).getString("name"))
    }

    @Test fun guardHandlesReorderedJsonButRejectsNewRecordCollisionAndMonthNoteChanges() = runTest {
        val a = JSONObject(BUDGET).put("accounts", JSONArray("""[{"id":"cash","name":"Cash","value":1}]"""))
        val guard = BudgetEditGuard.record(a, null, "accounts", "cash")
        val reordered = JSONObject(a.toString()).put("accounts", JSONArray("""[{"value":1.0,"name":"Cash","id":"cash"}]"""))
        guard.verify(reordered, null)
        val absent = BudgetEditGuard.record(a, null, "accounts", "new")
        reordered.getJSONArray("accounts").put(JSONObject().put("id", "new"))
        try { absent.verify(reordered, null); fail("Expected ID collision conflict") } catch (_: IllegalArgumentException) {}
        a.put("ynabMonths", JSONArray().put(JSONObject().put("month", "2026-10").put("note", "Before")))
        val planning = BudgetEditGuard.command(a, null, "workflow", JSONObject().put("action", JSONObject().put("type", "setBudgetPlanning").put("month", "2026-10")))
        val later = JSONObject(a.toString())
        later.getJSONArray("ynabMonths").getJSONObject(0).put("note", "Remote")
        try { planning.verify(later, null); fail("Expected month note conflict") } catch (_: IllegalArgumentException) {}
    }

    @Test fun unchangedRefreshReusesPublishedObjectsAndDoesNotRecalculateReports() = runTest {
        val methods = mutableListOf<String>()
        val counted = BudgetEngine { request -> methods += JSONObject(request).getString("method"); engine.invoke(request) }
        val storage = MemoryBudgetStore(BUDGET, counted)
        val repository = BudgetRepository(storage, counted, "2026-10")
        val first = repository.load()
        repeat(5) {
            val refreshed = repository.load()
            assertSame(first.budget, refreshed.budget)
            assertSame(first.summary, refreshed.summary)
        }
        assertEquals(listOf("calculate"), methods)
        assertNull(first.reports)
        val nextMonth = repository.selectMonth("2026-11")
        assertSame(first.budget, nextMonth.budget)
        assertEquals(listOf("calculate", "calculate"), methods)
        repository.querySnapshot("reports", JSONObject().put("from", "2026-11").put("to", "2026-11"), nextMonth.revision)
        assertEquals("reports", methods.last())
    }

    @Test fun revisionAndLibraryChangesInvalidateCacheWithoutMutatingPriorSnapshot() = runTest {
        val storage = store(BUDGET)
        val repository = BudgetRepository(storage, engine, "2026-10")
        val first = repository.load()
        storage.saved = JSONObject(BUDGET).put("name", "Remote").toString()
        val remote = repository.load()
        assertNotSame(first.budget, remote.budget)
        assertEquals("Original", first.budget!!.getString("name"))
        assertEquals("Remote", remote.budget!!.getString("name"))
        storage.identity = "other-budget"
        val other = repository.load()
        assertNotSame(remote.budget, other.budget)
        assertEquals("other-budget", other.identity)
    }

    companion object {
        const val BUDGET = """{"schemaVersion":2,"name":"Original","currency":"USD","accounts":[],"categories":[],"assignments":[],"transactions":[]}"""
    }
}
