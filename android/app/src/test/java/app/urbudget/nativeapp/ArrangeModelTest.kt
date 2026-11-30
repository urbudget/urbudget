package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.ArrangeCategory
import app.urbudget.nativeapp.ui.ArrangeGroup
import app.urbudget.nativeapp.ui.ArrangeLine
import app.urbudget.nativeapp.ui.arrangeAction
import app.urbudget.nativeapp.ui.arrangement
import app.urbudget.nativeapp.ui.groups
import app.urbudget.nativeapp.ui.lines
import app.urbudget.nativeapp.ui.movedItem
import app.urbudget.nativeapp.ui.movedLine
import app.urbudget.nativeapp.ui.movedTo
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The Arrange screen's model: what it lists, what a drag or Move to group does, and what Done saves. */
class ArrangeModelTest {
    private fun category(id: String, group: String, hidden: Boolean = false) = JSONObject().put("id", id).put("name", id.replaceFirstChar { it.uppercase() }).put("group", group).put("hidden", hidden)

    private val budget = JSONObject()
        .put("categories", JSONArray(listOf(category("rent", "Bills"), category("gym", "Bills", hidden = true), category("phone", "Bills"),
            category("food", "Everyday"), category("fun", "Wants"))))
        .put("categoryOrder", JSONArray(listOf("phone", "rent", "gym", "fun", "food")))
        .put("groupOrder", JSONArray(listOf("Everyday", "Bills", "Kids", "Wants")))

    private fun names(groups: List<ArrangeGroup>) = groups.map { g -> g.name to g.categories.map { it.id } }

    @Test fun itListsTheGroupsInOrderWithTheirShownCategoriesAndEmptyGroups() {
        assertEquals(listOf("Everyday" to listOf("food"), "Bills" to listOf("phone", "rent"), "Kids" to emptyList(), "Wants" to listOf("fun")), names(arrangement(budget)))
    }

    @Test fun aCategoryDraggedPastAHeadingJoinsThatGroup() {
        val lines = arrangement(budget).lines()
        // Everyday, food, Bills, phone, rent, Kids, Wants, fun: rent goes down past Kids's heading, into Kids.
        assertEquals(listOf("group:Everyday", "category:food", "group:Bills", "category:phone", "category:rent", "group:Kids", "group:Wants", "category:fun"), lines.map { it.key })
        val down = lines.movedLine(4, 5)!!.groups()
        assertEquals(listOf("Everyday" to listOf("food"), "Bills" to listOf("phone"), "Kids" to listOf("rent"), "Wants" to listOf("fun")), names(down))
        // fun goes up past Wants's heading, to the end of Kids.
        val up = lines.movedLine(7, 6)!!.groups()
        assertEquals("Kids" to listOf("fun"), names(up)[2])
    }

    @Test fun onlyCategoriesMoveAndNeverAboveTheFirstHeading() {
        val lines = arrangement(budget).lines()
        assertNull(lines.movedLine(1, 0))
        assertNull(lines.movedLine(2, 3))
        assertNull(lines.movedLine(3, 3))
    }

    @Test fun moveToGroupPutsTheSelectionAtTheEndInTheirOrderAndCanMakeAGroup() {
        val groups = arrangement(budget)
        assertEquals(listOf("Everyday" to listOf("food", "phone", "fun"), "Bills" to listOf("rent"), "Kids" to emptyList(), "Wants" to emptyList()),
            names(groups.movedTo(setOf("fun", "phone"), "Everyday")))
        assertEquals("Subscriptions" to listOf("rent"), names(groups.movedTo(listOf("rent"), "Subscriptions")).last())
    }

    @Test fun groupsReorderWithTheirCategories() {
        assertEquals(listOf("Bills", "Kids", "Everyday", "Wants"), arrangement(budget).movedItem(0, 2).map { it.name })
    }

    @Test fun doneSavesEveryGroupInOrder() {
        val action = arrangeAction(listOf(ArrangeGroup("Bills", listOf(ArrangeCategory("rent", "Rent"))), ArrangeGroup("Kids", emptyList())))
        assertEquals("arrangeCategories", action.getString("type"))
        assertEquals("""[{"name":"Bills","categories":["rent"]},{"name":"Kids","categories":[]}]""", action.getJSONArray("groups").toString())
        assertEquals(ArrangeLine.Heading("Bills").key, "group:Bills")
    }
}
