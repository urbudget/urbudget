package app.urbudget.nativeapp.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.R
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.util.Locale

/**
 * The date picker itself, Material's own (Request 74): it opens on a day outside its usual 1900–2100,
 * which closed the app, and in Arabic draws its title and headline in Western digits.
 */
@RunWith(AndroidJUnit4::class)
class DatePickerUiTest {
    @get:Rule val compose = createComposeRule()
    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext

    @Test fun aDayFarAheadOpensAndComesBackAsItWas() {
        var picked: String? = null
        compose.setContent { MaterialTheme { DatePickerSheet("2206-01-15", onPick = { picked = it }, onDismiss = {}) } }
        compose.onNodeWithText(context.getString(R.string.common_done)).performClick()
        compose.waitForIdle()
        assertEquals("2206-01-15", picked)
    }

    /** A month on its own, by the phone's own patterns: "май", never the "мая" of "1 мая"; year first where the language puts it first. */
    @Test fun aMonthsHeadingFollowsTheLanguage() {
        val may = java.time.YearMonth.of(2026, 5)
        val heading = { tag: String -> app.urbudget.nativeapp.Money.useInterface(Locale.forLanguageTag(tag), tag == "ar"); app.urbudget.nativeapp.Money.monthYear(may) }
        try {
            val ru = heading("ru")
            assertTrue(ru, ru.startsWith("май 2026"))
            assertTrue(heading("pl"), heading("pl").startsWith("maj 2026"))
            assertEquals("2026年5月", heading("ja"))
            assertTrue(heading("ko"), heading("ko").replace('\u00A0', ' ').startsWith("2026년 5월"))
            assertEquals("May 2026", heading("en"))
        } finally {
            app.urbudget.nativeapp.Money.useInterface(Locale.ENGLISH, false)
        }
    }

}

/**
 * A check run by hand, with the app's language set to Arabic before it starts, as the phone's Settings
 * (or the app's own language choice) sets it, so the dialog's own window has it too:
 * `adb shell cmd locale set-app-locales <app id> --locales ar`, then this class, then `--locales ""`.
 * Skipped in any other language.
 */
@RunWith(AndroidJUnit4::class)
class DatePickerArabicUiCheck {
    @get:Rule val compose = createComposeRule()

    @Test fun inArabicItsFiguresAreWestern() {
        val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext
        assumeTrue(app.resources.configuration.locales[0].language == "ar")
        compose.setContent { MaterialTheme { DatePickerSheet("2026-12-20", onPick = {}, onDismiss = {}) } }
        compose.waitForIdle()
        val words = compose.onAllNodes(SemanticsMatcher("any node") { true }, useUnmergedTree = true).fetchSemanticsNodes().flatMap { node ->
            (node.config.getOrNull(SemanticsProperties.Text)?.map { it.text } ?: emptyList()) + (node.config.getOrNull(SemanticsProperties.ContentDescription) ?: emptyList())
        }
        assertTrue("the picker is in Arabic: $words", words.any { w -> w.any { Character.UnicodeBlock.of(it) == Character.UnicodeBlock.ARABIC && it !in '\u0660'..'\u0669' } })
        val eastern = words.filter { w -> w.any { it in '\u0660'..'\u0669' || it in '\u06F0'..'\u06F9' } }
        assertTrue("Arabic-Indic digits in $eastern", eastern.isEmpty())
    }
}
