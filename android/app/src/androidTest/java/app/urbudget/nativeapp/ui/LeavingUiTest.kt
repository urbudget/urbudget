package app.urbudget.nativeapp.ui

import android.os.ParcelFileDescriptor
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.R
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Every way out of a form that takes typing asks once something was typed, and none asks before (Leaving.kt). */
@RunWith(AndroidJUnit4::class)
class LeavingUiTest {
    @get:Rule val compose = createComposeRule()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private fun word(id: Int) = instrumentation.targetContext.getString(id)
    private var open by mutableStateOf(true)
    private var saved = 0

    private fun form() {
        compose.setContent {
            UrBudgetTheme {
                if (open) {
                    var memo by remember { mutableStateOf("") }
                    FormDialog("Form", rememberLeave(changed(memo)) { open = false }, onConfirm = { saved++; open = false }) {
                        Field(memo, { memo = it }, "Memo", modifier = Modifier.testTag("memo"))
                    }
                }
            }
        }
        compose.waitForIdle()
    }

    private fun type() {
        compose.onNodeWithTag("memo").performTextInput("Lunch")
        compose.waitForIdle()
    }

    /** The question is up; Keep editing leaves everything as it was. */
    private fun asked(how: String) {
        compose.waitForIdle()
        compose.onNodeWithText(word(R.string.transaction_unsaved_title)).assertExists("$how asks")
        compose.onNodeWithText(word(R.string.transaction_unsaved_keep)).performClick()
        compose.waitForIdle()
        assertTrue("$how keeps the form", open)
        compose.onNodeWithTag("memo").assertTextContains("Lunch")
    }

    /** Runs [command] on the phone, as adb would, and waits for its answer. */
    private fun shell(command: String): String =
        ParcelFileDescriptor.AutoCloseInputStream(instrumentation.uiAutomation.executeShellCommand(command)).bufferedReader().use { it.readText() }

    /** Back as the person presses it: with the keyboard up, the first press only closes that. */
    private fun back() {
        if ("mInputShown=true" in shell("dumpsys input_method")) { shell("input keyevent BACK"); compose.waitForIdle(); Thread.sleep(600) }
        shell("input keyevent BACK")
        Thread.sleep(300)
    }

    @Test fun backADragDownAndCancelAskOnceSomethingWasTyped() {
        form(); type()
        back(); asked("Back")
        compose.onNodeWithText("Form").performTouchInput { swipeDown(startY = centerY, endY = centerY + 1_500f) }
        asked("A drag down")
        compose.onNodeWithText(word(R.string.common_cancel)).performClick()
        asked("Cancel")
        // Agreed to, it goes.
        compose.onNodeWithText(word(R.string.common_cancel)).performClick()
        compose.onNodeWithText(word(R.string.transaction_unsaved_discard)).performClick()
        compose.waitUntil(5_000) { !open }
        assertEquals(0, saved)
    }

    @Test fun aFormAsItOpenedClosesOnBackWithNoQuestion() {
        form()
        back()
        compose.waitUntil(5_000) { !open }
        compose.onNodeWithText(word(R.string.transaction_unsaved_title)).assertDoesNotExist()
    }

    @Test fun savingClosesWithNoQuestion() {
        form(); type()
        compose.onNodeWithText(word(R.string.common_save)).performClick()
        compose.waitUntil(5_000) { !open }
        assertEquals(1, saved)
        compose.onNodeWithText(word(R.string.transaction_unsaved_title)).assertDoesNotExist()
    }
}
