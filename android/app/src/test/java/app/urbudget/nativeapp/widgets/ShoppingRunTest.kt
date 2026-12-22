package app.urbudget.nativeapp.widgets

import app.urbudget.nativeapp.EnglishWords
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * A shopping run's notification under Settings › Widgets' privacy: the public version the lock
 * screen shows has no figure, "Show colours without amounts" leaves none anywhere (the status
 * bar's chip included), and the bar and how the category stands stay either way.
 */
class ShoppingRunTest {
    @Test fun anEmptyCategoryDoesNotInventAPenny() {
        val empty = groceries().copy(available = 0, assigned = 0, spent = 0)
        val shown = content(empty, false)
        assertFalse(shown.text.contains("0.01"))
        assertEquals(0, shown.progress)
    }

    private val format = WidgetFormat(placement = "before", symbol = "$", currency = "USD")

    /** 86.17 left of 7,341.29 assigned, or 86.17 over it. */
    private fun groceries(over: Boolean = false) = WidgetCategory(
        "groceries", "Groceries", "Everyday", hidden = false, payment = false, assigned = 734129,
        activity = if (over) -742746 else -725512, available = if (over) -8617 else 8617, status = if (over) "negative" else "positive",
        needed = 0, progress = null, spent = if (over) 742746 else 725512, spentWeek = 0, purchases = 12, runsOut = null)

    private fun content(category: WidgetCategory, noAmounts: Boolean) =
        shoppingRunContent(category, noAmounts, EnglishWords::text, { format.money(it) }, { format.whole(it) })

    /** Every way the two figures could be written, whole or not. */
    private val figures = listOf("86.17", "7,341.29", "7341.29", "$86", "$7,341", "7,341", "86 ")

    private fun assertNoFigure(text: String?, what: String) {
        text ?: return
        figures.forEach { assertFalse("$what has $it: $text", text.contains(it)) }
    }

    @Test
    fun thePublicVersionHasNoFigure() {
        for (over in listOf(false, true)) {
            val run = content(groceries(over), noAmounts = false)
            // As it is, unlocked: the figures, and the amount in the status bar's chip.
            assertEquals(if (over) "$86.17 over" else "$86.17 left of $7,341.29", run.text)
            assertEquals(if (over) "−$86" else "$86", run.chip)
            assertEquals("Shopping run · Groceries", run.title)
            // On the lock screen: how the category stands, never a figure.
            assertEquals(if (over) "Overspent" else "On track", run.publicText)
            assertNoFigure(run.publicText, "the public text")
            assertNoFigure(run.title, "the title")
            assertEquals(if (over) 0 else 8617L * 1000 / 734129, run.progress.toLong())
        }
    }

    @Test
    fun withoutAmountsThereIsNoFigureAnywhere() {
        for (over in listOf(false, true)) {
            val run = content(groceries(over), noAmounts = true)
            assertNoFigure(run.title, "the title")
            assertNoFigure(run.text, "the text")
            assertNoFigure(run.publicText, "the public text")
            // The status bar's chip shows its icon alone.
            assertNull(run.chip)
            // The bar and the over-budget state stay.
            assertEquals(if (over) "Overspent" else "On track", run.text)
            assertEquals(run.text, run.publicText)
            assertEquals(content(groceries(over), noAmounts = false).progress, run.progress)
        }
    }

    @Test
    fun theChipFollowsTheRule() {
        // A figure while the run shows figures (Android shows chips only while the phone is unlocked),
        // none with "Show colours without amounts".
        assertNotNull(content(groceries(), noAmounts = false).chip)
        assertTrue(content(groceries(), noAmounts = false).chip!!.contains("86"))
        assertNull(content(groceries(), noAmounts = true).chip)
        assertNull(content(groceries(over = true), noAmounts = true).chip)
    }

    @Test
    fun theWordsAreLeftToSpends() {
        val words = mapOf("negative" to "Overspent", "underfunded" to "Needs money", "credit" to "Needs money", "positive" to "On track", "zero" to "Nothing left")
        for ((status, expected) in words) {
            assertEquals(status, expected, content(groceries().copy(status = status), noAmounts = true).publicText)
        }
    }
}
