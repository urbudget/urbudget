package app.urbudget.nativeapp.widgets

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WidgetLinkKeyTest {
    @Test
    fun aQuestionsKeyTravelsInItsLinkAndIsReadBack() {
        val link = AppLink.Assistant(ask = "Where did my money go?", key = "abc123")
        assertEquals("urbudget://open/assistant?ask=Where%20did%20my%20money%20go%3F&key=abc123", link.uri())
        assertEquals(link, AppLink.parse(link.uri()))
    }

    @Test
    fun aLinkMadeElsewhereHasNoKey() {
        assertEquals(AppLink.Assistant(ask = "hello"), AppLink.parse("urbudget://open/assistant?ask=hello"))
        assertEquals(null, (AppLink.parse("urbudget://open/assistant?ask=hello&key=") as AppLink.Assistant).key)
    }

    @Test
    fun onlyTheWholeKeyMatches() {
        assertTrue(WidgetLinkKey.same("0a1b2c", "0a1b2c"))
        assertFalse(WidgetLinkKey.same("0a1b2c", "0a1b2"))
        assertFalse(WidgetLinkKey.same("0a1b2c", "0a1b2d"))
        assertFalse(WidgetLinkKey.same("0a1b2c", null))
        assertFalse(WidgetLinkKey.same("0a1b2c", ""))
        // No key kept matches nothing, not even an empty one.
        assertFalse(WidgetLinkKey.same(null, null))
        assertFalse(WidgetLinkKey.same("", ""))
    }
}
