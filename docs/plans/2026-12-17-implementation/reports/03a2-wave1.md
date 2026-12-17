# 03a part 2 · wave 1 report: payee provenance and split identity

B01 = Request 42, B04 = Request 45, split identity (A16) = Request 35.

## 1. Branch and commits

Branch `worktree-agent-a35a834c8b5c5ab88`, worktree `/Users/ahmedhoranieh/Documents/projects/urbudget/.claude/worktrees/agent-a35a834c8b5c5ab88`, from `c133b5f9`.

| Commit | What |
| --- | --- |
| `542327f1` | Suggest a payee's category from one engine projection (Requests 42, 45): `payee_choice.rs`, read command, Tauri command, shared fixture |
| `440ef4b9` | Keep the desktop editors' category provenance and split lines (Requests 42, 45, 35) |
| `e6c8c77c` | Keep Android's category provenance and split lines (Requests 42, 45, 35) |
| `3e77ad91` | Keep the shared payee fixture a budget the engine accepts (Requests 42, 45) |
| `cd066667` | Keep the iPhone's category provenance and split lines (Requests 42, 45, 35) |
| `94b77d7c` | Check that a schedule's new parent drops its old subcategory (Request 35; A20 on the desktop) |
| last commit on the branch | This report and the text inventory (`inventory/03a2.md`) |

## 2. Delivered

**One suggestion source (Rust).** `crates/urbudget-core/src/payee_choice.rs` works out, once per budget revision, the category each editor fills in for a payee, keyed by account context (`budget`; nothing for `offBudget` or `transfer`), direction (`outflow`/`inflow`) and normalized payee (`workflows::normalize_payee`).

- An eligible saved default comes first, as a whole pair. Its child is included only when it is active under that parent (otherwise `childUnavailable: true` with the parent only). A default of Unassigned applies to inflow only. A deleted payee, a deleted or placeholder default category and YNAB `Transfer : …` payees are skipped.
- Otherwise the payee's most recent compatible single ordinary posting supplies the parent only. Excluded: transfers, split transfers, multi-line, zero amounts, off-budget and tracking accounts, starting balances, payment categories, placeholders and deleted categories. Purposeful Unassigned (`ledger::explicitly_unassigned`, or any inflow without a category) is respected.
- `settled` is true when the latest ten compatible postings agree. The desktop row's Tab goes past only a settled suggestion with no child.
- No suggestion is explicit: a missing key means "none".

Memo, amount and income habits stay where they were (`payees.ts` `payeeHabits`), independent of the category.

**Provenance state machine, on every editor.** States: `none`, `suggested`, `manual`, `existing`, `split`, `preset`. Only `none` and `suggested` follow the payee. The same reducers exist on each platform: `committed`, `answered`, `typed`, `picked`, `reevaluated`, `saving`, `reset`, `opening`, `collapsed` and `restored`. All of them are run against the 24 scenarios in `shared/fixtures/payee-choices.json`.

- A committed payee replaces an untouched suggestion, and clears it when the new payee has none. Commits come from a list choice, Enter, Tab, blur, or a re-check before saving (desktop); from the payee picker on the phones.
- A category chosen by hand is kept, even when it is the suggestion already shown. So are Unassigned, a manual clear, a saved record's own category, a split and a widget or import preset.
- A late or superseded engine answer only settles the lookup still pending. Typing drops a pending lookup.
- A change of direction, account or transfer looks the committed payee up again.
- Save re-checks the payee as it stands. If the projection hasn't arrived, an untouched suggestion is not saved.
- A programmatic clear never opens a picker or moves focus. On the phones, the category picker opens after a payee only when the category was already empty and nothing is pending.

By platform:

- **Desktop, inline row (`TransactionRow.tsx`)** covers pointer, keyboard (Enter/Tab), blur and save-straight-after-typing.
  - Save & add another clears the detail and keeps the account.
  - The hand-off to the full form carries the provenance (`handChoice`/`takeChoice`).
  - The checkpoint saves `categoryChoices` beside the fields (`editorCheckpoint.ts`).
- **Desktop, full form and schedule dialog (`forms.tsx`)** behave the same way. Schedules use the same form.
- **Android, `TransactionDialog` (`ui/TransactionsScreen.kt`)** fetches `vm.query("payeeChoices")` per budget revision, only for a new transaction or new schedule.
  - `MoreScreen.ScheduleDialog` passes `fresh = original == null`, because a new schedule's `original` is only its start date.
  - `rawDraft` carries `categoryChoice` (provenance, key and committed payee) and each line's saved id (`line`).
- **iOS, `TransactionEditor` and `ScheduleEditor`** share `PayeeChoices` (in `Core/PayeeIndex.swift`) and fetch through `store.query("payeeChoices")`.
  - The carried draft (`EditorCarry.draft`, used when the wide-layout pane moves) holds `categoryChoice`. A carried suggestion is re-checked against the engine when it answers.
  - The schedule editor's retained draft holds `categoryChoice` as well.
  - Save & add another resets the choice.

**Split identity (A16), on every client.**

- The first line of a new split is the original line object: id, bank IDs, reimbursement links, loan fields and memo. New lines start clean.
- Taking a split back to one line keeps the surviving line itself, including when the first line was removed. In that case the new line survives and carries none of the removed line's records.
- A line whose parent category changes drops its old `subcategoryId`. An unchanged line keeps it.
- Desktop rows have stable keys. A row removed above another no longer shifts fields, and a failed save retried saves the same lines.
- Save & add another forgets the previous line. Reset clears it.
- Fixed in:
  - iOS: `TransactionEditor` save (former ~L755), `ScheduleEditor.startSplit` (it used to drop the saved line), and the collapse in both editors.
  - Android: `firstSplit` (it used to create two fresh lines), the collapse (`unsplit`) and the non-split save (`singleLine`/`splitLine`).
  - Desktop: `TransactionRow` (`single`/`removeLine`) and `forms.tsx` (`addLine`/`removeLine`).
- Loss warning: with the actual line carried through every rewrite, no path lacks a reliable correspondence. A removed line's own links leave with it, which is the user's explicit removal. So no new loss UI was needed, and no text was added.

## 3. Contracts published

**Rust, `crates/urbudget-core/src/payee_choice.rs`.**

- `pub fn projection(b: &Budget) -> Projection`
- `pub fn lookup<'a>(p: &'a Projection, context: &str, direction: Direction, payee: &str) -> Option<&'a Choice>`
- Types:
  - `Projection { version: u32, contexts: BTreeMap<String, Directions> }`
  - `Directions { outflow, inflow: BTreeMap<String, Choice> }`
  - `Choice { source: Source, category_id, subcategory_id: Option<String>, settled: bool, child_unavailable: bool }`
  - `Source { Default, History }` and `Direction { Outflow, Inflow }`, serde camelCase
- Constants: `UNASSIGNED = "__rta"`, `BUDGET_CONTEXT = "budget"`, `VERSION = 1`.
- Private `active_child(b, parent, child)` is marked **INTEGRATION POINT for 03a `subcategories.rs`**. It reads `budget.extra.subcategories` with a unique id, a matching `categoryId` and not archived. The first 03a agent should replace its body with the shared resolver.

**Wire.** `{"version":1,"contexts":{"budget":{"outflow":{"<normalized payee>":{"source":"default|history","categoryId":"…","subcategoryId":"…"?,"settled":bool,"childUnavailable":true?}},"inflow":{…}}}}`.

- Phones: the read method `payeeChoices` (no params) in `commands::read`.
- Desktop: the Tauri command `payee_choices` (`{ patch? }`) and the `api.payeeChoices(budget, signal?)` method in `desktop/src/bridge.ts`.
- No new error prefixes.

**Client keys.** A lookup key is `"<context>|<direction>|<normalized payee>"`, with context `budget`, `offBudget` or `transfer`. A choice draft is `{categoryId, provenance, subcategoryId?, key?}`, plus `payee` (the committed payee) on the phones. It is stored as:

- desktop checkpoint: `categoryChoices: {inline|form: CategoryChoice}`
- Android `rawDraft.categoryChoice`
- iOS draft `categoryChoice`

Draft split lines also carry `line` (the saved line id) on the phones.

**Client modules.**

- Desktop: `desktop/src/payeeChoice.ts` (types, `normalizePayee`, `contextOf`, `lookupKey`, the reducers, `draftOf`, `handChoice`/`takeChoice`, `passes`, test slot `standInPayeeChoices`), `desktop/src/usePayeeChoices.ts` (`usePayeeChoices(budget|null)`, cached per budget object) and `publishEditorChoice(editor, choice|null)` in `editorCheckpoint.ts`.
- Android, in `PayeeIndex.kt`: `internal object PayeeChoices` and `internal object SplitIdentity` (`unique`, `kept`). In `ui/TransactionsScreen.kt`: `internal fun firstSplit(single, category, total)`, `survivingLine(rows)`, `singleLine(single, category, cents)` and `splitLine(part, sign)`. `TransactionDialog` has the new parameter `fresh`.
- iOS, in `Core/PayeeIndex.swift`: `enum PayeeChoices` (with `Projection`, `Choice` and `fetch(store)`) and `enum SplitIdentity` (`unique`, `kept`, `surviving`). `ScheduleOpening.choice` is new.

**Shared fixture.** `shared/fixtures/payee-choices.json` holds `budget` (valid for the engine), `projection`, `normalize` vectors and 24 `scenarios`. Regenerate the projection with `UPDATE_PAYEE_CHOICES_FIXTURE=1 cargo test -p urbudget-core payee_choice`. Scenarios are kept as written.

## 4. Shared-file edits

| File | Edit |
| --- | --- |
| `crates/urbudget-core/src/lib.rs` | One line: `pub mod payee_choice;` |
| `crates/urbudget-core/src/commands.rs` | One read arm: `"payeeChoices" => encode(crate::payee_choice::projection(budget)),` |
| `desktop/src-tauri/src/lib.rs` | The `payee_choices` command (6 lines) and one `generate_handler!` entry |
| `desktop/src/bridge.ts` | The `api.payeeChoices` entry and a type import |
| `desktop/src/editorCheckpoint.ts` | `publishEditorChoice`; checkpoints save `categoryChoices` beside the fields |
| `desktop/src/testSetup.ts` | `beforeEach` stands the engine in with `payeeChoice.fixture.ts` |
| `desktop/src/payees.ts` | `payeeHabits` no longer computes a category, which moved to the engine; `payeeIndex` is unchanged |
| `desktop/src/payees.test.ts`, `desktop/src/TransactionRow.test.tsx` | Category tests ported to Rust; one test uses a new budget object instead of mutating one in place |
| `android/.../PayeeIndex.kt` | `PayeeChoices` and `SplitIdentity` appended |
| `android/.../ui/MoreScreen.kt` | `ScheduleDialog` passes `fresh = original == null` (one argument) |
| `ios/UrBudget/Core/PayeeIndex.swift` | `PayeeChoices` and `SplitIdentity` appended; `payeeIndex` is unchanged |
| `ios/project.yml`, `ios/UrBudget.xcodeproj/project.pbxproj` | The test file `PayeeChoicesTests.swift` and the resource `payee-choices.json` (four pbxproj entries each, by hand) |

There are no edits to `runtime.rs`, the shared models, any `.xcstrings` file or `strings.xml`.

## 5. Checks

| Check | Result | Evidence |
| --- | --- | --- |
| B01 (Request 42): Electricity → Bills, then Corner Market → Groceries, then a payee with no history | **passed** on all clients at reducer level; desktop also at UI level | Rust `payee_choice` tests (7); desktop `payeeChoice.test.ts` (26: the fixture's projection, normalization and all 24 scenarios) and `payeeChoiceEditors.test.tsx`; Android `PayeeChoicesTest` (6); iOS `PayeeChoicesTests` (7, incl. the engine's FFI answer equal to the fixture's projection). |
| B01, desktop UI paths | **passed** | `payeeChoiceEditors.test.tsx` covers the inline row by pointer, keyboard (Enter/Tab, unsettled stops), blur, save-straight-after-typing, Save & add another, direction flip, deletion, late answer, pending answer, existing record and the hand-off to the full form; the full form by pointer, keyboard, manual choice and submit-after-typing; and the restored checkpoint (`editorCheckpoint.test.ts`). |
| B04 (Request 45): a manual choice survives a payee correction; the displayed suggestion picked by hand becomes manual; manual Unassigned and manual clear are kept | **passed** | Fixture scenarios 2–5 on every client; desktop UI test "a category chosen by hand stays… even the one suggested". |
| B01/B04 on phone screens (Compose `TransactionDialog`, SwiftUI editors) driven through the UI | **unexecuted** | No GUI driving was allowed. Android has no JVM Compose tests. The wiring compiled and the full suites pass. |
| A16 (Request 35): split, remove the first line, collapse; repeat for a schedule | **passed** on desktop (UI); **passed** at helper level on Android and iOS | Desktop: 9 A16 tests (inline, full form and `ScheduleDialog`, incl. stable rows, retry and Save & add another). Android `TransactionLinesTest` (5). iOS `SplitIdentityTests` (5, incl. `ScheduleOpening` lines). Phone screens themselves: **unexecuted** (no GUI). |
| A16 resizing, label-only dirty state | **unexecuted** | Resizing on the iPhone carries `EditorCarry.lines` and `categoryChoice`, but it was not driven. A label-only edit needs the child picker (not in wave 1). |
| A20 (shared with the first 03a agent) | **partially passed** | Editing a schedule template line's parent drops its stale `subcategoryId` on every client: desktop UI test "A20 schedule…", Android `TransactionLinesTest`, iOS `SplitIdentityTests`. **Unexecuted**: the proposal path, posting an occurrence, the duplicate-payment check and the label-only edit after restart (they need the 03a child picker and resolver). |

## 6. Tests run

Final runs on the committed tree (the counts are passes; none failed):

| Area | Command | Result | Baseline |
| --- | --- | --- | --- |
| Rust | `cd crates && CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 cargo test --locked -p urbudget-core -p urbudget-services` | 1,062 passed, 0 failed | 1,055 |
| Tauri | `CARGO_INCREMENTAL=0 cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` | exit 0; one warning, pre-existing (`StoreInstallStatus` never constructed, `src/updates.rs`) | n/a |
| Desktop types | `cd desktop && npx tsc --noEmit -p tsconfig.json` | exit 0 | n/a |
| Desktop | `cd desktop && npx vitest run` | 105 files, 1,248 passed, 0 failed | 1,203 |
| Android | `cd android && JAVA_HOME=… bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a --rerun` | 626 passed, 0 failed (62 suites) | 615 |
| iOS | `xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination id=<UrBudget-03a2> -derivedDataPath build/dd CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- test` | 427 passed, 0 failed (`** TEST SUCCEEDED **`) | 415 |

Focused iOS: `-only-testing:UrBudgetTests/PayeeChoicesTests -only-testing:UrBudgetTests/SplitIdentityTests` gave 12 passed.

Once, under heavy CPU load from a concurrent `xcodebuild`, the first desktop editor test hit vitest's 5 s timeout. It took 6.3 s against 0.55 s normally, and passed on rerun.

## 7. UI references

No new visual components or text. The existing combobox, category picker, payee picker and split rows are reused on each surface, so no UI references were consulted.

## 8. Outstanding work and dependencies

- **Child (subcategory) choice in the editors** waits for the first 03a agent's resolver and picker.
  - The projection already carries a default's active child, and the choice state, checkpoints and drafts keep `subcategoryId`.
  - Wave 1 does **not** write a suggested `subcategoryId` into saved lines.
  - The desktop Tab rule already refuses to skip a suggestion with a child.
  - Replace the body of `payee_choice::active_child` with the shared resolver.
- **Rule settings and rule application (03b).** `workflows::fill_category` (via `apply_payee_rules` on add) can still fill a new outflow saved with no category when a payee rule names one. It does skip explicitly Unassigned splits. A manual *clear* (no category, not Unassigned) on a new transaction can therefore be refilled by a rule. Decide this with section 3.6.
- **SMS review picker (04)** does not use the provenance machine yet. It can use `PayeeChoices`/`payeeChoice.ts` with the same projection.
- **A20 remainder**: proposal path, occurrence posting and label-only persistence, together with the first 03a agent.
- **A16 resizing / label-only dirty state** are not driven on devices, and B01/B04/A16 were not driven on phone screens (no GUI in this brief). Suggested for the lead's device pass.
- **Widget quick add**: a preset payee without a preset category is not looked up. This matches the old behaviour on Android and iOS. Revisit if widgets (09) want suggestions.
- **Android has no Save & add another**, so there was nothing to change there.

## 9. Defects found elsewhere

- **Old suggestion behaviour (fixed here, recorded for review).** The editors used to suggest from a payment category, from a deleted category, and from an un-normalized payee (case and punctuation split one payee into several). They also applied a payee's Unassigned default to money out.
- **Shared fixture validity.** The engine refuses a budget with a payment category on spending ("Card payments must be recorded as transfers…"), including on read through the phone FFI. The shared fixture no longer contains such a row, and a Rust test now validates the fixture budget. The payment-category exclusion stays covered by a Rust test on unvalidated data.
- **Pre-existing warnings** seen during iOS builds: Swift 6 actor-isolation warnings in `Widgets/UsualPurchases.swift`, `App/UrBudgetApp.swift`, `UrBudgetTests/AssistantTests.swift` and `UrBudgetTests/WideLayoutTests.swift`. Not touched.
- **A fresh simulator's first test launch** failed with "Simulator device failed to launch app.urbudget.native". It passed once the simulator had finished booting.
