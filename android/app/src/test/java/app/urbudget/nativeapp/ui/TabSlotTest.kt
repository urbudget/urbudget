package app.urbudget.nativeapp.ui

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TabSlotTest {
    @Test fun aChangedSnapshotAndAnOldDisposalCannotResurrectOrRemoveAList() {
        val slot = TabSlot()
        val first = Any()
        val second = Any()
        val old = Any()
        val current = Any()
        assertFalse(slot.matches(first))
        slot.keep(old, first)
        assertTrue(slot.matches(first))
        assertFalse(slot.matches(second))
        slot.keep(current, second)
        slot.release(old)
        assertFalse(slot.matches(first))
        assertTrue(slot.matches(second))
        slot.release(current)
        assertFalse(slot.matches(second))
    }
}
