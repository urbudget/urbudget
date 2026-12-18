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

    /**
     * The ring's middle as DonutMiddle measures it, with each character a fixed width: the name and
     * link at the middle's smallest size, the share at its own, the figure in bold.
     */
    private fun middle(name: String, share: String, figure: String, link: String?, large: Boolean): MiddleName {
        val char = if (large) 6.4f else 5f
        val shareChar = if (large) 9.4f else 7.2f
        val (figureLine, line) = if (large) 28.6.dp to 20.8.dp else 22.dp to 16.dp
        fun width(text: String, each: Float) = text.length * each
        // Greedy wrapping between words, as a line breaker does; a word wider than the line doesn't fit.
        fun wraps(text: String, room: Float, lines: Int): Boolean {
            var used = 0
            var at = 0f
            for (word in text.split(' ')) {
                val w = width(word, char)
                if (w > room) return false
                if (at == 0f) { used++; at = w } else if (at + char + w <= room) at += char + w else { used++; at = w }
            }
            return used <= lines
        }
        return pickMiddle(200.dp, share.isNotEmpty(), figureLine, line, link?.let { line + 2.dp }) { way, widths ->
            width(figure, char * 1.1f) <= widths[0].value && (link == null || width(link, char) <= widths.last().value) && when (way) {
                MiddleName.Inline -> width(name, char) + width(" · $share", shareChar) <= widths[1].value
                MiddleName.ShareUnder -> width(name, char) <= widths[1].value && width(share, shareChar) <= widths[2].value
                MiddleName.TwoLines -> wraps(name, minOf(widths[1], widths[2]).value, 2) && width(share, shareChar) <= widths[3].value
                MiddleName.TwoLinesNoShare -> wraps(name, minOf(widths[1], widths[2]).value, 2)
            }
        }
    }

    @Test fun theRingsMiddleKeepsAGroupsNameWhole() {
        // At the default size, "Everyday Spe… · 20.5%" with See categories under it: the share takes its own line.
        assertEquals(MiddleName.ShareUnder, middle("Everyday Spending", "20.5%", "$476.30", "See categories", large = false))
        // At 1.3 and 2.0, with the link under the ring (a5016055): "Groce… · 70.7%" becomes the name over its share.
        assertEquals(MiddleName.ShareUnder, middle("Groceries", "70.7%", "$358.00", null, large = true))
        // A short name keeps its share beside it, as before.
        assertEquals(MiddleName.Inline, middle("Rent", "5.0%", "$900.00", "See categories", large = false))
        // A name too long for one line wraps between its words, over its share while there's room for it.
        assertEquals(MiddleName.TwoLines, middle("Entertainment and Subscriptions", "4.2%", "$84.00", null, large = false))
        assertEquals(MiddleName.TwoLinesNoShare, middle("Entertainment and Subscriptions", "4.2%", "$84.00", "See categories", large = false))
        // Nothing fitting (a figure wider than the hole), the name stays on its line as before, cut short.
        assertEquals(MiddleName.Inline, middle("Groceries", "70.7%", "$1,234,567,890.00", null, large = true))
        // With no share (a small ring, or nothing picked), only the name's own ways.
        assertEquals(MiddleName.TwoLinesNoShare, pickMiddle(200.dp, false, 22.dp, 16.dp, null) { way, _ -> way.nameLines == 2 })
    }

    @Test fun theMiddlesLinesStackAboutItsCentre() {
        // The figure, the name and the share on its own line, and the link: the name's line is the widest.
        val widths = holeWidths(200.dp, middleHeights(MiddleName.ShareUnder, 22.dp, 16.dp, 18.dp))
        assertEquals(4, widths.size)
        assertEquals(100.2f, widths[1].value, 0.5f)
        assertEquals(75.1f, widths.last().value, 0.5f)
        assertEquals(listOf(22.dp, 16.dp, 16.dp, 16.dp), middleHeights(MiddleName.TwoLines, 22.dp, 16.dp, null))
        assertEquals(listOf(22.dp, 16.dp, 16.dp, 18.dp), middleHeights(MiddleName.TwoLinesNoShare, 22.dp, 16.dp, 18.dp))
    }

    @Test fun theReimburseHeadersDetailKeepsItsWordsOrItsFigureGoesUnder() {
        // Font scale 2.0: beside -$96.00 the date and card took two lines, the second cut ("12/14/2026 · Rewar…").
        val detail = "12/14/2026 · Rewards Card"
        assertFalse(fitsWhole(detail, listOf(13), ExpenseDetailLines))
        assertFalse(fitsWhole(detail, listOf(18), 2))
        // On one line it stays beside the figure; the payee may take two, between its words.
        assertTrue(fitsWhole(detail, emptyList(), ExpenseDetailLines))
        assertTrue(fitsWhole("Greenleaf Grocers", listOf(10), ExpensePayeeLines))
        assertFalse(fitsWhole("Greenleaf Grocers", listOf(7), ExpensePayeeLines))
        // Under the figure's line it has the card's width, and may wrap between words.
        assertTrue(fitsWhole(detail, listOf(13), 2))
    }
}
