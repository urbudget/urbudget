package app.urbudget.nativeapp.ui

import androidx.compose.runtime.saveable.SaverScope
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.PlanEdit
import app.urbudget.nativeapp.PlanEditing
import app.urbudget.nativeapp.PlanSpan
import app.urbudget.nativeapp.PlanStep
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the planner holds as its window goes from a phone's to a wide one and back, and how it's laid out in each. */
class PlannerStateTest {
    private val raise = listOf<PlanStep>(listOf(PlanEdit.Target("food", "2027-02", null, 60_000)))
    private val more = raise + listOf<PlanStep>(listOf(PlanEdit.Target("food", "2027-04", "2027-04", 10_000)))

    @Test fun howAWindowIsLaidOut() {
        fun of(width: Int, height: Int, hinge: Split? = null, crease: Int? = null, table: Boolean = false) = PlanLayout.of(width.dp, height.dp, hinge, crease?.dp, table)
        assertEquals(PlanLayout.Page, of(412, 892))
        assertEquals("a phone on its side has a side each for the year and the month", PlanLayout.Sides(Split((892.dp - SplitGap) / 2)), of(892, 412))
        assertEquals(PlanLayout.Grid, of(1280, 800))
        assertEquals("too low for the grid", PlanLayout.Sides(Split((1280.dp - SplitGap) / 2)), of(1280, 560))
        // An open fold: at its hinge while half open, at its crease lying flat.
        val hinge = Split(440.dp, 0.dp, hinge = true)
        assertEquals(PlanLayout.Sides(hinge), of(880, 840, hinge))
        assertEquals(PlanLayout.Sides(Split(440.dp - SplitGap / 2)), of(880, 840, crease = 440))
        assertEquals("a crease too near an edge isn't where to part it", PlanLayout.Sides(Split((880.dp - SplitGap) / 2)), of(880, 840, crease = 200))
        assertEquals("standing on a table, one page with the bars over the fold", PlanLayout.Page, of(880, 840, table = true))
    }

    @Test fun aMonthDayByDayStaysOpenFromAWideWindowToAPhoneAndBack() {
        val state = PlannerState()
        state.lay(false, "2026-12")
        state.days = "2027-02"
        state.lay(true, "2026-12")
        assertEquals("2027-02", state.at)
        assertTrue(state.byDay)
        assertNull(state.days)
        state.at = "2027-04"
        state.lay(false, "2026-12")
        assertEquals("2027-04", state.days)
        // A month that's over isn't one a phone shows.
        state.days = "2026-10"
        state.lay(true, "2026-12")
        assertNull(state.at)
    }

    @Test fun aPhonesChangeIsOnItsWayAtOnceButAWideWindowsWaits() {
        val phone = PlannerState()
        phone.redraft(raise, pocket = true)
        assertTrue(phone.hasty)
        phone.redraft(more, pocket = true)
        assertTrue("one made while the first is being saved goes too", phone.hasty)
        phone.redraft(emptyList(), pocket = true)
        assertFalse(phone.hasty)

        val wide = PlannerState()
        wide.redraft(raise, pocket = false)
        assertFalse(wide.hasty)
        wide.redraft(more, pocket = true)
        assertFalse("folding the phone doesn't save what waits for Apply, nor what's added to it", wide.hasty)
    }

    @Test fun whatsOpenIsKeptWhenTheAppIsClosedBehindAnother() {
        val state = PlannerState("food").apply {
            lay(true, "2026-12")
            fromCalendar = true
            at = "2027-03"; byDay = true; untargeted = true
            redraft(raise, pocket = true)
            editor = PlanEditor(PlanEditing.Month, "food", "2027-03", span = PlanSpan.On).apply { pad.press("7") }
        }
        val saved = with(PlannerState.Saver) { SaverScope { true }.save(state) }!!
        val back = PlannerState.Saver.restore(saved)!!
        assertEquals("food", back.focus)
        assertEquals("2027-03", back.at)
        assertTrue(back.byDay && back.untargeted && back.hasty && back.fromCalendar)
        assertEquals(raise, back.steps)
        assertEquals(PlanSpan.On, back.editor!!.span)
        assertEquals(state.editor!!.pad.text, back.editor!!.pad.text)
        // It still knows it was a phone's, so a wide window takes the month up day by day.
        back.focus = null
        back.lay(false, "2026-12")
        assertEquals("2027-03", back.days)
        // Something being saved up for, with its category still to choose.
        val save = PlanEditor(PlanEditing.Save, "", "2027-03")
        assertEquals("", PlanEditor.parse(save.json()).categoryId)
    }
}
