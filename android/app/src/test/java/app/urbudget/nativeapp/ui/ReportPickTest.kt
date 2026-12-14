package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.EnglishWords
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** What a report keeps pinned and open as its figures change, and how a pinned point is named. */
class ReportPickTest {
    @Before fun english() = EnglishWords.install()

    private fun pinned() = ChartPick().apply {
        key = "groceries"; month = "2026-09"; measure = "gain"; security = "AAPL"; account = "ib"; performance = true; statement = true
    }

    @Test fun newFiguresKeepWhatTheyStillHave() {
        val pick = pinned()
        pick.keepTo(setOf("2026-08", "2026-09"), setOf("groceries", "rent"), setOf("AAPL"), hasPerformance = true)
        assertEquals(pinned().snapshot(), pick.snapshot())
    }

    @Test fun newFiguresLetGoOfWhatTheyNoLongerHave() {
        val pick = pinned()
        pick.keepTo(setOf("2026-10"), setOf("rent"), emptySet(), hasPerformance = false)
        assertNull(pick.month)
        // A month's statement goes with its month, a holding's account with the holding.
        assertFalse(pick.statement)
        assertNull(pick.key)
        assertNull(pick.security)
        assertNull(pick.account)
        assertFalse(pick.performance)
        // How the performance is measured isn't about the figures.
        assertEquals("gain", pick.measure)
    }

    @Test fun aPickComesBackAsItWas() {
        val again = ChartPick.from(pinned().snapshot())
        assertEquals(pinned().snapshot(), again.snapshot())
        assertTrue(again.performance && again.statement)
        // Something saved before a field was added still opens.
        assertEquals("value", ChartPick.from(listOf("", "2026-09")).measure)
        assertEquals("2026-09", ChartPick.from(listOf("", "2026-09")).month)
    }

    @Test fun aPinnedPointIsNamedAsItsChartNamesIt() {
        val keys = listOf("2026-08", "2026-09")
        assertEquals("Sep 2026", pinnedTitle(keys, listOf("Aug 2026", "Sep 2026"), "2026-09"))
        // A key the chart doesn't name is still a month, not its ISO form.
        assertEquals("October 2026", pinnedTitle(keys, listOf("Aug 2026", "Sep 2026"), "2026-10"))
        assertNull(pinnedTitle(keys, listOf("Aug 2026", "Sep 2026"), null))
    }
}
