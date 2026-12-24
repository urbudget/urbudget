package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TabViewportUiTest {
    @get:Rule val compose = createComposeRule()

    @Test fun onlyCurrentPassiveListsStayMountedAndOnlyOnePageIsExposed() {
        var selected by mutableIntStateOf(3)
        var budget by mutableStateOf(JSONObject())
        var replacement by mutableIntStateOf(0)
        var pending by mutableStateOf(false)
        val starts = IntArray(4)
        val saved = IntArray(4)
        val mounted = mutableSetOf<Int>()
        val visible = mutableSetOf<Int>()
        compose.setContent {
            val states = rememberSaveableStateHolder()
            TabViewport(selected, budget, null, "2026-12", replacement, { null }) { tab ->
                states.SaveableStateProvider("tab:$tab") {
                    remember { ++starts[tab] }
                    rememberSaveable { ++saved[tab] }
                    if (tab == 2 || tab == 3) KeepSettledTab(!pending)
                    DisposableEffect(Unit) {
                        mounted.add(tab)
                        onDispose { mounted.remove(tab) }
                    }
                    if (LocalTabVisible.current) DisposableEffect(Unit) {
                        visible.add(tab)
                        onDispose { visible.remove(tab) }
                    }
                    Box(Modifier.fillMaxSize().testTag("page$tab"))
                }
            }
        }
        fun visit(index: Int, vararg kept: Int) {
            compose.runOnIdle { selected = index }
            compose.onNodeWithTag("page$index").assertIsDisplayed()
            for (other in 0..3) if (index != other) compose.onNodeWithTag("page$other").assertIsNotDisplayed()
            compose.runOnIdle {
                assertEquals(setOf(index), visible)
                assertEquals(kept.toSet() + index, mounted)
            }
        }
        visit(2, 3)
        visit(1, 2, 3)
        visit(0, 2, 3)
        visit(3, 2)
        compose.runOnIdle {
            assertEquals(1, starts[3])
            budget = JSONObject()
        }
        visit(2, 3)
        compose.runOnIdle {
            assertEquals(2, starts[2])
            assertEquals(1, saved[2])
            replacement++
        }
        visit(0, 2)
        visit(3, 2)
        compose.runOnIdle {
            assertEquals(2, starts[3])
            pending = true
        }
        visit(0)
        visit(3)
        compose.runOnIdle {
            assertEquals(3, starts[3])
            assertEquals(1, saved[3])
        }
    }
}
