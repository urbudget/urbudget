package app.urbudget.nativeapp

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Which change a message's Undo would take back (EditCount): only the last one sent, and only if it saved. */
class EditCountTest {
    @Test
    fun aChangeIsTheLastUntilAnotherIsSent() {
        val edits = EditCount()
        val moved = edits.sending()
        assertTrue(edits.isLast(moved))
        val renamed = edits.sending()
        assertEquals(moved + 1, renamed)
        // The first message's Undo would now take back the rename.
        assertFalse(edits.isLast(moved))
        assertTrue(edits.isLast(renamed))
        assertEquals(renamed, edits.last.value.edit)
    }

    @Test
    fun aChangeThatDidNotSaveLeavesNothingToTakeBack() {
        val edits = EditCount()
        val earlier = edits.sending()
        val failed = edits.sending()
        edits.failed(failed)
        // Undo would take back the earlier change, which neither message is about any more.
        assertFalse(edits.isLast(failed))
        assertFalse(edits.isLast(earlier))
        assertFalse(edits.last.value.stands)
        // The next change stands by itself.
        val next = edits.sending()
        assertTrue(edits.isLast(next))
    }

    @Test
    fun anEarlierChangeFailingLeavesTheLastOneStanding() {
        val edits = EditCount()
        val first = edits.sending()
        val second = edits.sending()
        // The first fails once the second is already on its way: the second is still what Undo takes back.
        edits.failed(first)
        assertTrue(edits.isLast(second))
        assertFalse(edits.isLast(first))
    }

    @Test
    fun aMessageShownFromAChangesCallbackIsAboutThatChange() {
        val edits = EditCount()
        assertNull(edits.reporting)
        val imported = edits.sending()
        // Another change is sent while the import is still being saved.
        val later = edits.sending()
        var during: Long? = null
        edits.report(imported) { during = edits.reporting }
        assertEquals(imported, during)
        assertNull(edits.reporting)
        // The import's message has no Undo to offer: Undo would take back the later change.
        assertFalse(edits.isLast(imported))
        assertTrue(edits.isLast(later))
    }

    @Test
    fun aCallbackInsideAnotherAndOneThatThrowsLeaveReportingAsItWas() {
        val edits = EditCount()
        val outer = edits.sending()
        val inner = edits.sending()
        val seen = mutableListOf<Long?>()
        edits.report(outer) {
            seen += edits.reporting
            edits.report(inner) { seen += edits.reporting }
            seen += edits.reporting
        }
        assertEquals(listOf<Long?>(outer, inner, outer), seen)
        assertNull(edits.reporting)
        runCatching { edits.report(outer) { error("the screen's callback failed") } }
        assertNull(edits.reporting)
    }

    @Test
    fun beforeAnyChangeIsSentUndoIsAsItWasLeft() {
        val edits = EditCount()
        // A message shown before any change was numbered keeps the Undo it always had.
        assertTrue(edits.isLast(edits.last.value.edit))
    }
}
