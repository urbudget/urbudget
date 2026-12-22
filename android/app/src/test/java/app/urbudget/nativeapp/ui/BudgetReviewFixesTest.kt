package app.urbudget.nativeapp.ui

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The budget sheets' reads checked by the December review of budgeting and targets (H-16, H-17, H-18). */
class BudgetReviewFixesTest {
    @Test fun uncategorizedIsAmberOnlyWhenCardsSpentAllOfIt() {
        assertTrue(uncategorizedOnCredit(-5000, 5000))
        // Some of it from cash: red, as cash overspending outranks credit (H-17).
        assertFalse(uncategorizedOnCredit(-5000, 2000))
        assertFalse(uncategorizedOnCredit(-5000, 0))
    }
}
