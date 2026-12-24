package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.requestRating
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Test

class AppRatingTest {
    @Test fun firstEntryOnlyAndNoRepeatIfPlaySuppressesTheSheet() = runBlocking {
        var asked = false
        var launches = 0
        repeat(2) { requestRating({ !asked }, { { launches++ } }, { asked = true }) }
        assertEquals(1,launches)
    }

    @Test fun notReadyUnavailableOrBackgroundedDoesNotConsumeRequest() = runBlocking {
        var ready = false
        val forbidden = { error("Should not launch a review") }
        requestRating({ ready }, { forbidden() }, forbidden)
        ready = true
        requestRating({ ready }, { null }, forbidden)
        requestRating({ ready }, { ready = false; forbidden }, forbidden)
    }
}
