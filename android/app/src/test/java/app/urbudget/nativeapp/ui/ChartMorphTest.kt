package app.urbudget.nativeapp.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** How a line chart moves between periods: the line that was showing, read along the new period's days. */
class ChartMorphTest {
    @Test fun resamplingKeepsTheEndsAndReadsBetweenPoints() {
        assertEquals(listOf(0.0, 5.0, 10.0), resampled(listOf(0.0, 10.0), 3))
        assertEquals(listOf(1.0, 3.0), resampled(listOf(1.0, 2.0, 3.0), 2))
        assertEquals(listOf(4.0, 4.0, 4.0), resampled(listOf(4.0), 3))
        assertEquals(emptyList<Double?>(), resampled(listOf(1.0), 0))
    }

    @Test fun aGapTakesTheNearerPoint() {
        val line = resampled(listOf(null, null, 6.0, 8.0), 7)
        assertNull(line[0])
        assertEquals(6.0, line[4]!!, 1e-9)
        assertEquals(8.0, line[6]!!, 1e-9)
    }

    @Test fun sharedPointsFitBothLinesCorners() {
        // 12 days and 31 days: 330 steps, which both 11 and 30 divide.
        assertEquals(331, sharedPoints(12, 31))
        assertEquals(31, sharedPoints(31, 31))
        assertEquals(5, sharedPoints(1, 5))
        // Too many points to draw: the longer line's own.
        assertEquals(1500, sharedPoints(1499, 1500))
    }
}
