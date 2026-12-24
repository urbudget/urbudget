package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.loadLibrary
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class LibraryReadTest {
    private fun snapshot(owner: Boolean?) = JSONObject().put("entries", JSONArray()
        .put(JSONObject().put("id","personal").put("current",false))
        .put(JSONObject().put("id","open").put("current",true)
            .put("access",owner?.let { JSONObject().put("canManage",it) })))

    @Test fun guestKeepsThePersonalLibraryWithoutOwnerReads() {
        val result = loadLibrary(true) { method ->
            assertEquals("library_snapshot", method)
            snapshot(false)
        }
        assertFalse(result.canManage)
        assertEquals(listOf("personal", "open"),result.entries.map { it.getString("id") })
    }

    @Test fun bothOwnedAndLegacyPersonalEntriesReadBackups() {
        for (access in listOf(true,null)) {
            val result = loadLibrary(true) { method ->
                when(method) {
                    "library_snapshot" -> snapshot(access)
                    "list_backups" -> JSONArray().put(JSONObject())
                    "backup_retention" -> 5
                    "native_budget_status" -> JSONObject().put("token","v")
                    else -> null
                }
            }
            assertTrue(result.canManage)
            assertEquals(1,result.backups.size)
            assertEquals("5",result.keep)
        }
    }

    @Test fun backupFailureOrConcurrentRoleChangeCannotHideLibrary() {
        for (code in listOf("OWNER_REQUIRED","IO_ERROR")) {
            val result = loadLibrary(true) { method ->
                when(method) {
                    "library_snapshot" -> snapshot(true)
                    "list_backups" -> throw ServiceError(code, "unavailable")
                    else -> null
                }
            }
            assertEquals(2,result.entries.size)
            assertEquals(code != "OWNER_REQUIRED",result.canManage)
            assertEquals(code != "OWNER_REQUIRED",result.backupError != null)
        }
    }
}
