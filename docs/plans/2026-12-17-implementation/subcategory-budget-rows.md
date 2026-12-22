# Subcategories in the budget

**Owner's decision, 18 Dec 2026:** subcategories show as rows under their category in the budget, and this ships in December (Request 35).

Why: before this, a subcategory was created at the bottom of its category's settings. Its spending showed only in Reports or after opening the category's Activity. The budget showed the parent alone, so the feature was hard to find.

**Unchanged:** the money model ("What is funded?" in the plan). Only the parent is funded. Assigned, Available, targets, status, warnings and Quick assign stay on the parent. A subcategory row describes spending and nothing else. Walkthrough step 1 still holds: only Food & Drinks is a funded row.

Desktop, iPhone, iPad and Android (phones, tablets and folds) behave the same way, each in its own idiom.

## 1. Which categories open

- **When a category gets a chevron.** It has at least one active subcategory, or a subcategory (even archived) with spending in the budget month. The chevron sits before the name and is drawn like a group's.
  - When closed, the row shows the number of subcategories after the name, for example "Dining Out · 2".
- **Open by default.** The open or closed state is remembered per category, on this device only.
  - It is a local preference, never written to the budget file, so it never asks for the newer format.
- **Desktop's Collapse all / Expand all** stay about groups. Subcategory rows keep their own state.

## 2. The rows under an open category

Rows appear in this order, indented one level deeper than categories:

1. **Active subcategories**, in the order the Subcategories settings list shows (creation order).
2. **Archived subcategories that have spending this month**, marked "Archived". Archived ones with no spending this month don't show.
3. **"No subcategory"**, when the parent has spending this month with no subcategory, and at least one row above shows.
4. **"+ Add subcategory"**, for a category that can have subcategories (section 4).

What each row shows:

- **The figure:** its name and its spending in the budget month. This comes from the engine's `subcategoryBreakdown` for that month on every eligible account, the same read the Activity popover (desktop) and the category sheet (phones) already use.
  - The rows, together with No subcategory, add up to the parent's Activity.
  - Refunds show their sign the way Activity does.
- **Where the figure goes:**
  - On desktop and wide tablets, in the Activity column. The Assigned and Available cells stay empty.
  - On phones, as "spent $140.00" (or the Activity convention the app already uses), in secondary style where the parent's figure sits.
- **What a row never has:** a checkbox, target line or bar, status text, pill, over or under colour, or warning.
- **If the read fails** or returns nothing, the category shows no subcategory rows. Never show guessed figures.

## 3. Using the rows

- **Tap or click a subcategory row:** it opens that subcategory's transactions for the month. This is the same destination the Activity popover or category sheet already opens for it.
  - "No subcategory" opens the parent's lines that have no subcategory.
- **What rows aren't part of:** a selection, assigning, Quick assign, drag and drop, or the budget's keyboard selection of categories. Moving or regrouping a category moves its rows with it.
- **Row menu:** a subcategory row's context menu (right-click on desktop, long press on phones) offers Rename… and Archive. These are the Subcategories settings' own actions, with their rules.
- **Filters:** the budget's tabs (All, Underfunded, Overfunded, Money available, Overspent) and "Find a category" show a category's rows only while the category itself shows. Hidden categories hide theirs.
- **Accessibility:**
  - The chevron is a button with an expanded state, labelled "Show subcategories of Groceries" or "Hide subcategories of Groceries".
  - A row reads as its name, then its spending with the month, then "subcategory of Groceries".
  - On desktop the rows are in the Tab order after their category.
  - Right-to-left mirrors everything.
  - At large text sizes, names wrap and figures are never cut.
- **Hidden amounts:** figures are masked exactly as Activity is.

## 4. Adding a subcategory from the budget

- **Who can have them:** the same rule as the Subcategories settings (`canHaveChildren`): ordinary spending categories, not card payments, placeholders or Unassigned.
- **"+ Add subcategory" at the end of an open category's rows:**
  - On desktop, it turns into an inline name field. Enter adds the subcategory; Esc cancels.
  - On phones, it opens a small sheet or alert with a name field and Add.
- **"Add subcategory…" in the category's own row menu**, for every category that can have them. This is how a category gets its first one. After the first is added, the category shows its chevron, open.
- **The same action and the same rules as the Subcategories settings:**
  - the existing create action (one Undo step);
  - its name checks (empty and duplicate names);
  - its format path. The first saved subcategory needs the newer budget format, so adding from the budget goes through the existing explanation, the same one Settings shows. Never write without it.
- **Settings keep their Subcategories section** for Rename, Archive and Restore, and its explanation stays.

## 5. Performance

- Read only open categories that have subcategories. Make one read per category, month and revision, and reuse it until the revision changes.
- Budget scrolling, typing an amount and changing months must not get slower. Measure on the platform's existing perf hooks where they exist.
- If a platform needs one read for all categories at once, stop and tell the lead. Don't add an engine read on your own: the engine is shared.

## 6. Text and help

- New text is English only, reusing existing strings where the meaning is the same (for example "No subcategory" and "Archived").
- List new keys in `inventory/subcategory-rows-<platform>.md`, using `gemini-localization.md`'s columns.
- Help (the Learn lesson in `crates/urbudget-core/src/guide/content.rs` and the assistant guide `crates/urbudget-services/src/assistant/guide.md`) says where subcategories now show and how to add one. Only the desktop agent edits these shared files.
