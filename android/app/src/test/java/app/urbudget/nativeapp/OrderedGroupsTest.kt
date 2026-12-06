package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.HiddenGroup
import app.urbudget.nativeapp.ui.orderedGroups
import app.urbudget.nativeapp.ui.reservedGroupName
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The category picker's groups: the budget's in their order, then the hidden categories, which no group's name is taken for. */
class OrderedGroupsTest {
    private fun category(id: String, group: String, hidden: Boolean = false, payment: Boolean = false) =
        JSONObject().put("id", id).put("name", id).put("group", group).put("hidden", hidden).put("paymentAccountId", if (payment) "card" else "")

    private fun budget(vararg categories: JSONObject, order: List<String>, groups: List<String>) = JSONObject()
        .put("categories", JSONArray(categories.toList())).put("categoryOrder", JSONArray(order)).put("groupOrder", JSONArray(groups))

    /** Each group as its name, its categories' ids, and whether it's the hidden categories' place. */
    private fun listed(budget: JSONObject, include: (JSONObject) -> Boolean = { true }) =
        orderedGroups(budget, include).map { group -> Triple(group.name, group.categories.map { it.getString("id") }, group.hidden) }

    @Test fun groupsComeInTheirOrderWithTheHiddenCategoriesLast() {
        val budget = budget(category("rent", "Bills"), category("gym", "Bills", hidden = true), category("phone", "Bills"), category("food", "Everyday"),
            category("old", "Gone", hidden = true), order = listOf("phone", "old", "rent", "gym", "food"), groups = listOf("Everyday", "Bills"))
        assertEquals(listOf(Triple("Everyday", listOf("food"), false), Triple("Bills", listOf("phone", "rent"), false), Triple(HiddenGroup, listOf("old", "gym"), true)),
            listed(budget))
    }

    @Test fun aGroupNamedAsTheHiddenHeadingIsStillAGroupOfTheBudgets() {
        val budget = budget(category("toys", HiddenGroup), category("gym", "Bills", hidden = true), category("rent", "Bills"),
            order = listOf("toys", "gym", "rent"), groups = listOf(HiddenGroup, "Bills"))
        // In its own place in the order, with only its own categories; the hidden one is under the heading, apart.
        assertEquals(listOf(Triple(HiddenGroup, listOf("toys"), false), Triple("Bills", listOf("rent"), false), Triple(HiddenGroup, listOf("gym"), true)),
            listed(budget))
    }

    @Test fun withNothingHiddenThereIsNoHiddenPlaceAndAGroupOutsideTheOrderComesLast() {
        val budget = budget(category("fun", "Wants"), category("food", "Everyday"), category("card", "Cards", payment = true),
            order = listOf("fun", "food", "card"), groups = listOf("Everyday"))
        assertEquals(listOf(Triple("Everyday", listOf("food"), false), Triple("Wants", listOf("fun"), false), Triple("Cards", listOf("card"), false)), listed(budget))
        // The picker leaves card payment categories out when it's asked to.
        assertEquals(listOf("Everyday", "Wants"), listed(budget) { it.optString("paymentAccountId").isEmpty() }.map { it.first })
    }

    @Test fun onlyTheHiddenHeadingsOwnNameIsRefusedForAGroup() {
        assertTrue(reservedGroupName(HiddenGroup))
        assertTrue(reservedGroupName("  $HiddenGroup "))
        assertFalse(reservedGroupName("Hidden"))
        assertFalse(reservedGroupName("Bills"))
        assertFalse(reservedGroupName(""))
    }
}
