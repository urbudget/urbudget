package app.urbudget.nativeapp.ui

import androidx.compose.ui.unit.dp
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The checks that decide, at large text, whether words keep their line beside a figure (Requests
 * 35, 36; A6-F67, A6-F10).
 */
class LargeTextFitTest {
    @Test fun aNameBrokenInsideAWordIsSeenWhateverItsHyphen() {
        // Font scale 2.0's account row: "High-Yiel / d / Savings". Compose's widest word stops at the
        // hyphen, but Android never breaks a line there, so the word was broken inside.
        assertFalse(wholeWords("High-Yield Savings", listOf(9, 11), Locale.US))
        assertFalse(wholeWords("High-Yield Savings", listOf(9), Locale.US))
        assertFalse(wholeWords("Rewards Card", listOf(6), Locale.US))
    }

    @Test fun linesBetweenWordsKeepThemWhole() {
        // Font scale 2.0's "Everyday / Checking" and 1.3's "High-Yield / Savings" stay beside their balances.
        assertTrue(wholeWords("Everyday Checking", listOf(9), Locale.US))
        assertTrue(wholeWords("High-Yield Savings", listOf(11), Locale.US))
        // A line that ends at the hyphen leaves both halves whole.
        assertTrue(wholeWords("High-Yield Savings", listOf(5, 11), Locale.US))
        assertTrue(wholeWords("Cash Wallet", emptyList(), Locale.US))
        // Chinese and Japanese lines may end between any two characters.
        assertTrue(wholeWords("日本語の名前", listOf(3), Locale.JAPAN))
    }

    @Test fun theRingsLastLineIsTooNarrowForItsLinkAtLargeText() {
        // The middle's lines at font scale 1.0 and, capped there, 1.3 and over: figure, name, link.
        val normal = holeWidths(200.dp, listOf(22.dp, 16.dp, 18.dp))
        val large = holeWidths(200.dp, listOf(28.6.dp, 20.8.dp, 22.8.dp))
        assertEquals(87.7f, normal.last().value, 0.5f)
        assertEquals(75.0f, large.last().value, 0.5f)
        // Each line is narrower the further it is from the middle.
        assertTrue(large[2] < large[1] && large[0] < large[1])
        // With the link on its own line under the ring, the figure and name are centred as when
        // nothing is picked, and the figure has more room.
        assertEquals(91.6f, holeWidths(200.dp, listOf(28.6.dp, 20.8.dp))[0].value, 0.5f)
        // A line past the hole has no room.
        assertEquals(0.dp, holeWidths(100.dp, listOf(80.dp, 20.dp))[1])
    }
}
