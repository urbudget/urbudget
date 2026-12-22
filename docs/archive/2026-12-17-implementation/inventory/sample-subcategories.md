# Inventory · The sample budget's subcategories (Request 35)

[Format](../../../plans/2026-12-17-implementation/gemini-localization.md#inventory) · [Plan, section 3](../../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#subcategories)

The owner's decision of 19 December: the sample budget people open to look around ("Explore with
sample money" on the phones, Look around a sample on the desktop's Welcome) and Learn's Practice
budget already have a few subcategories with labelled purchases. Groceries has Fresh food and
Pantry, Dining out has Dinners and Lunches, and two purchases were added so each has something
under it. These are sample-budget names: they become the new budget's own data, shown wherever
the person's own category labels are (the budget page's subcategory rows, a category's Activity
"Spending by subcategory", Reports › Spending › Groceries, the register's category column as
"Groceries › Fresh food", and the transaction form's picker). The person can rename or archive
them like their own.

English only. Rust uses `t!` with the English as the key, as the sample's other names do; the 13
translated catalogs in `crates/urbudget-core/src/i18n/` were not edited, so these keys are among
the expected failures of `i18n::tests::every_message…` until translation. The phones' sample and
Practice are made in the language in use when they're made, from those catalogs. The desktop's
own sample (`desktop/src/demo.ts` `sampleBudget`) writes all its names as literal English, as
`demoBudget()` always has, so it adds no desktop catalog keys.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| Request 35 · the sample and Practice budgets, a subcategory of Groceries | `crates/urbudget-core/src/guide/practice.rs` `sample_budget`; key `Fresh food`. Desktop: `desktop/src/demo.ts` `sampleBudget`, literal | Add "Fresh food" | A subcategory's name, shown as a category label under Groceries ("Groceries › Fresh food"): fruit, vegetables, bread and the like. The sample's weekly shop at the Neighborhood market is labelled with it. | None | A label in a narrow budget row and a chart legend: short, a noun phrase, sentence case. Must differ from "Pantry" under the same parent. |
| Request 35 · the sample and Practice budgets, a subcategory of Groceries | same; key `Pantry` | Add "Pantry" | A subcategory's name under Groceries: food that keeps (rice, oil, spices, tins). The Spice market purchase is labelled with it. | None | As above. One word where the language allows. |
| Request 35 · the sample and Practice budgets, a subcategory of Dining out | same; key `Dinners` | Add "Dinners" | A subcategory's name under Dining out: evening meals out. The sample's "Dinner with friends" is labelled with it. | None | As above. Plural noun as a heading for a kind of spending, not a count. |
| Request 35 · the sample and Practice budgets, a subcategory of Dining out | same; key `Lunches` | Add "Lunches" | A subcategory's name under Dining out: midday meals out. The "Lunch near work" purchase is labelled with it. | None | As above. Must differ from "Dinners". |
| Request 35 · the sample and Practice budgets, a purchase's payee | same, the `sample-pantry` purchase; key `Spice market` | Add "Spice market" | Who was paid: a shop for dry goods and spices, where the sample bought its pantry food (124.00, from the Everyday account, labelled Groceries › Pantry). A made-up local shop, not a brand. | None | Payee name in register rows and report lines. Distinct from "Neighborhood market", the sample's other grocery shop. |
| Request 35 · the sample and Practice budgets, a purchase's payee | same, the `sample-lunch` purchase; key `Lunch near work` | Add "Lunch near work" | Who was paid, written as the sample's other made-up payees are ("Dinner with friends", "A thoughtful something"): a lunch bought near the office (45.00, from the Everyday account, labelled Dining out › Lunches). | None | Payee name in register rows and report lines: short. |

Reused, unchanged: the sample's existing names ("Groceries", "Dining out", "Neighborhood market",
"Dinner with friends", "The weekly shop", "Everyday account"). "No subcategory", the name of the
plain bucket the sample's second market trip shows under, is each app's existing string.
