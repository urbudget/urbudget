package app.urbudget.nativeapp.ui

import org.junit.Assert.*
import org.junit.Test

/** How a form that takes typing is left (Leaving.kt), and what the selection's More lets through. */
class LeavingTest {
    private fun leave(dirty: Boolean, close: () -> Unit) = Leave().also { it.dirty = dirty; it.close = close }

    @Test fun aFormAsItOpenedClosesAtOnce() {
        var closed = 0
        val leave = leave(dirty = false) { closed++ }
        assertFalse(leave.asks())
        leave()
        assertEquals(1, closed)
        assertNull("nothing was asked", leave.going)
    }

    @Test fun aChangedFormAsksAndClosesOnlyOnceAgreed() {
        var closed = 0
        val leave = leave(dirty = true) { closed++ }
        leave()
        assertEquals("it waits for the answer", 0, closed)
        leave.going!!()
        assertEquals(1, closed)
    }

    @Test fun aStepBackAsksJustTheSameAndGoesWhereItWasGoing() {
        var closed = 0
        var back = 0
        val leave = leave(dirty = true) { closed++ }
        leave.to { back++ }
        leave.going!!()
        assertEquals(listOf(0, 1), listOf(closed, back))
    }

    @Test fun everyPayeeCannotBeBlankedAtOnceButMemosCanBeCleared() {
        assertFalse(bulkReady(BulkStep.PAYEE, ""))
        assertFalse(bulkReady(BulkStep.PAYEE, "  "))
        assertTrue(bulkReady(BulkStep.PAYEE, "Corner Market"))
        assertTrue(bulkReady(BulkStep.MEMO, ""))
        // The list itself, and the statuses, apply with a tap of their own.
        assertFalse(bulkReady(null, "x"))
        assertFalse(bulkReady(BulkStep.STATUS, "x"))
    }
}
