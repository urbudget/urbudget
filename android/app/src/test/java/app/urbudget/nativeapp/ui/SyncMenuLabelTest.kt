package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.R
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

/** The ⋯ menu's sync line, and so its dot: "Sync needs you" whenever the last pass didn't end well. */
class SyncMenuLabelTest {
    private fun status(sync: String, pending: Boolean = false) =
        JSONObject("""{"email":"qa@example.test","libraryPending":$pending,"sync":$sync}""")

    @Test fun anAccountStillOnProtocol1NeedsThePerson() {
        val move = "Move to the new sync in Sync settings to keep syncing. Your budgets are saved on this device."
        // Its pass lists no budget, which used to read as kept on this device.
        assertEquals(R.string.sync_status_attention,
            syncMenuLabel(status("""{"protocol":1,"unlocked":true,"last":{"state":"attention","message":"$move","budgets":[]}}""")))
        assertEquals("the new sync off on urbudget.app", R.string.sync_status_attention,
            syncMenuLabel(status("""{"protocol":1,"unlocked":true,"last":{"state":"error","message":"Try again later.","budgets":[]}}""")))
        assertEquals("locked here", R.string.sync_status_paused,
            syncMenuLabel(status("""{"protocol":1,"unlocked":false,"last":{"state":"attention","message":"$move","budgets":[]}}""")))
    }

    @Test fun theOtherLinesStayAsTheyWere() {
        fun label(report: String, pending: Boolean = false) = syncMenuLabel(status("""{"protocol":2,"unlocked":true,"enabled":true,"last":$report}""", pending))
        val synced = """{"id":"a","state":"synced"}"""
        assertEquals(R.string.sync_status_synced, label("""{"state":"ok","budgets":[$synced]}"""))
        assertEquals(R.string.sync_status_device, label("""{"state":"ok","budgets":[]}"""))
        assertEquals(R.string.sync_status_device, label("""{"state":"ok","budgets":[{"id":"b","state":"local_only"}]}"""))
        assertEquals(R.string.sync_status_waiting, label("""{"state":"ok","budgets":[$synced]}""", pending = true))
        assertEquals(R.string.sync_status_offline, label("""{"state":"offline","budgets":[$synced]}"""))
        assertEquals(R.string.sync_status_attention, label("""{"state":"attention","budgets":[{"id":"c","state":"recovery"}]}"""))
        assertEquals(R.string.sync_status_device, syncMenuLabel(status("""{"protocol":2,"unlocked":true,"last":null}""")))
    }
}
