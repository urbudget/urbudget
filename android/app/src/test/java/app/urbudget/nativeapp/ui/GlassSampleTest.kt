package app.urbudget.nativeapp.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class GlassSampleTest {
    @Test
    fun sampleCoversOddAndResizedWindowsWithoutAllocatingAnExtraRowOnExactEdges() {
        val d = GlassSample.divisor
        for (width in listOf(0, 1, 3, 4, 5, 1248, 2448, 2449)) {
            for (height in listOf(0, 1, 31, 132, 257)) {
                val size = GlassSample.size(width, height)
                assertTrue(size.width * d - width in 0 until d)
                assertTrue(size.height * d - height in 0 until d)
                val last = GlassSample.half(GlassSample.half(GlassSample.half(size)))
                assertTrue(last.width * 8 * d - width in 0 until 8 * d)
                assertTrue(last.height * 8 * d - height in 0 until 8 * d)
            }
        }
        val sample = GlassSample.size(2448, 240)
        assertEquals(2448 * 240 / 16, sample.width * sample.height)
    }
}
