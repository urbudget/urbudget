# Shopping run privacy (Requests 35, 36)

The owner decided that the shopping run follows the widgets' privacy settings on both platforms. This closes tracker item P-shopping-run. All data used is synthetic: unit-test figures of 7,341.29 and 86.17.

## 1. Branch and commits

Branch `worktree-agent-a11d2b5ba99d5d7b4`, fast-forwarded to `lead/merge` at `24d385f9`. Nothing has been pushed.

| Commit | Area |
|---|---|
| `e3bb4260` | iPhone: the Live Activity's state and views, settings-change update, tests |
| `e373b7d6` | Android: private notification with a public version, the chip, tests |
| this report | Report and text inventory |

## 2. Delivered

### What each platform shows

Two figures are involved: what's left (86.17) and what was assigned (7,341.29). The bar, its colour, the category name and the buttons show in every case.

**iPhone** (Live Activity: Lock Screen, StandBy, Dynamic Island expanded, compact and minimal)

| Hide amounts while locked | Show colours without amounts | Unlocked | Locked |
|---|---|---|---|
| off | off | Both figures, as before | Both figures, as before |
| **on (default)** | off | Both figures | The system redacts both figures (`.privacySensitive()`). They come back on unlock with no app work. "Ended" stays readable. |
| off | on | No figure. The headline is the widgets' word for how the category stands: On track, Fully spent, Nothing assigned or Overspent (red). The caption is left out. The compact Dynamic Island shows the spent share as a ring. | Same |
| on | on | Same as the row above | Same |

- The minimal Dynamic Island already showed only the cart, in green or red. It is unchanged.
- With "Show colours without amounts" on, the content state carries no figure at all, so the system never stores one. `left` and `assigned` are nil.
- The in-app "Hide amounts" still doesn't change the run. Its figures are `exactMoney`, as wave 1 decided for widgets.

**Android** (ongoing notification, and the Android 16 status-bar chip)

Android has no "Hide amounts while locked" switch: `docs/plans/2026-12-02-widgets.md` §5 made it iPhone-only. The notification is therefore always `VISIBILITY_PRIVATE`, which matches the switch's default.

| Show colours without amounts | Unlocked: notification, chip | Lock screen, when the phone hides sensitive content | Lock screen, when the phone shows sensitive content |
|---|---|---|---|
| off | "$86.17 left of $7,341.29" (or "$86.17 over"), chip "$86" | Public version: "Shopping run · Groceries", "On track" or "Overspent", the bar, + Add and End. No figure, no chip text. | The private version, figures included (see section 8) |
| on | "On track" (or Needs money, Nothing left, Overspent). The chip shows its icon only. | Same as unlocked: no figure | Same: no figure |

### Updating when a setting changes

- **iPhone:**
  - `WidgetSettingsView`'s `onChange(of: snapshot)` already redraws the widgets. It now also calls `ShoppingRuns.update(store)`.
  - The state includes both switches, so any change differs from the shown state and the activity updates at once.
  - With another month on screen there are no current figures. `ShoppingRuns.following(prefs, shown)` applies the switches to the shown state: it takes figures away or marks them sensitive straight away.
  - The scheduled widget write then refreshes the run with the engine's figures. That is how figures come back after "Show colours without amounts" is turned off.
- **Android:**
  - A settings change already asked `WidgetRefresher` to write the file, and every write ends with `ShoppingRun.refresh`.
  - `show()` now reads the switch from `WidgetPrefs` directly, not from the file's copy, so the run is reposted with the new setting at once.
  - A comment in `WidgetSettings.kt` notes this.

### Other changes

- The false comment in `WidgetSync.swift` ("as the widgets' own setting has them") is replaced by an accurate account on `ShoppingRuns.content`.
- An activity started by an earlier app has no switches in its state. It decodes as hidden while locked, the default, and keeps its figures.

## 3. Contracts published

**iPhone:**
- `ShoppingRunAttributes.ContentState` in `ios/UrBudget/Widgets/WidgetIntents.swift` changed:
  - `left` and `assigned` are now `String?`.
  - New `hideLocked: Bool` (default true) and `standing: Standing` (`left`, `spent`, `empty`, `over`).
  - A custom `init(from:)` decodes earlier states.
- Decisions on the state: `sensitive`, `headline`, `caption(stale:)` and `compact`.
- `ShoppingRuns` in `WidgetSync.swift`:
  - `content(available:assigned:activity:currency:prefs:)`
  - `following(_:_:)`
  - `state(…, prefs:)`
- Views in `WidgetViews.swift`, shared with the extension: `ShoppingRunWords`, `ShoppingRunFigures`, `ShoppingRunIslandAmount`, `ShoppingRunIslandCaption` and `ShoppingRunCompact`.

**Android:**
- In `widgets/WidgetWork.kt`: `ShoppingRunContent` and `shoppingRunContent(category, noAmounts, words, money, whole)`.
- In `widgets/Widgets.kt`: `categoryStatusWord(status)`.

## 4. Shared-file edits

- `ios/UrBudget/Widgets/WidgetViews.swift`: a new section at the end, "MARK: - Shopping run". Nothing above it changed.
- `ios/UrBudgetWidgets/UrBudgetWidgets.swift`: the shopping-run section only.
- `ios/UrBudget/Widgets/WidgetSettingsView.swift`: one call in `onChange`.
- `android/.../widgets/Widgets.kt`: Left to spend's private `statusWord` mapping moved, unchanged, into `internal fun categoryStatusWord` beside it.
- `android/.../ui/WidgetSettings.kt`: one comment line.

No catalog or string resource was touched.

## 5. Checks

| Check | Result | Evidence |
|---|---|---|
| iOS state, four combinations, both figures, also over budget | passed | `ShoppingRunTests.testTheStateFollowsBothSwitches`. With "no amounts" the encoded JSON holds neither figure in any format. The bar share and `over` are unchanged. |
| iOS view decisions, four combinations | passed | `testEachPresentationShowsWhatTheSwitchesAllow`: headline, caption, compact and `sensitive`. Each standing word is checked in English. |
| iOS views react to privacy redaction exactly where figures are | passed | `testRedactionForPrivacyHidesTheFiguresOnly`. It renders the Lock Screen figures, the expanded trailing side and caption, and the compact trailing side with and without `.redacted(reason: .privacy)`. The image changes only when figures are shown and "Hide amounts while locked" is on. This holds in and over budget, and for an ended run. |
| iOS switch applied without new figures | passed | `testASwitchTakesEffectWithoutNewFigures` |
| iOS earlier-app state decodes hidden while locked | passed | `testAnEarlierRunDecodesHiddenWhileLocked` |
| Android public version has no figure; "no amounts" leaves none; the chip follows the rule | passed | `widgets.ShoppingRunTest`, 4 tests. They use the English strings and `WidgetFormat`, and include the over-budget case. |
| The system actually redacts the iPhone Live Activity while locked | unexecuted | See section 8. |
| Lock-screen captures, iPhone | blocked | The simulator panel's access request for my own simulator went unanswered three times. The tool's rule is not to capture another way, so I didn't. No `captures/shopping-run/` folder was created. |
| Android device check | unexecuted | Emulators and the Fold are in use by other agents (brief). |

## 6. Tests run

- **iOS, full:** `CARGO_INCREMENTAL=0 xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination id=<own iPhone 17, iOS 27.0> -derivedDataPath build/dd CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- test`
  - **543 passed, 0 failed.** The baseline at `ebdc3d75` was 538; this branch adds 5 tests.
- **iOS catalog:** `node ios/scripts/check-catalog-coverage.mjs build/dd`
  - 3,235 strings, every one in its catalog.
- **Android, full:** `bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` (JDK 21)
  - **749 run, 1 failed.** The failure is `StringResourcesTest.everyStringIsTranslated`, expected. None of its missing keys are from this branch, which adds no strings.
  - The baseline was 745; this branch adds 4 tests.

## 7. UI references

- **iPhone:**
  - The figures reuse the Live Activity's own fonts and colours, moved unchanged into the shared views.
  - The words without figures are the widgets' own: `categoryDetail` in `WidgetViews.swift` under "no amounts".
  - The compact ring follows ActivityKit's documented compact-trailing `ProgressView(.circular)` pattern.
  - Locked hiding follows the widgets' `SpendingAmount(hide:)`, which uses `.privacySensitive`.
- **Android:**
  - The public version is the same builder with no figure and no chip text.
  - Its words are Left to spend's status words (`LeftToSpendWidget.statusWord`).

## 8. Outstanding work, and what the platforms can't do

1. **iPhone, system redaction not observed.**
   - Apple's guidance points Live Activities to the widget mechanism. The Live Activities HIG says to "redact views that may contain sensitive information", and links to *Creating a widget extension*. That page describes `privacySensitive()`, and Settings › Face ID & Passcode › Allow Access When Locked.
   - I could not watch it on a simulator: there was no panel access, and a simulator has no passcode in any case.
   - Developer reports say that on a Face ID iPhone the redaction lifts as soon as the face is recognised, so it is seen mainly before attention unlock.
   - A device check is left. If the system turns out not to redact Live Activities, the fallback is a one-line change: treat `hideLocked` like `noAmounts` in `ShoppingRuns.content`.
2. **Android, lock screen hiding depends on the phone's own setting.**
   - `VISIBILITY_PRIVATE` makes SystemUI show the public version only while the phone hides sensitive notification content (`NotificationLockscreenUserManagerImpl.getRedactionType`).
   - AOSP's default shows it: `def_lock_screen_allow_private_notifications` is true. On a phone left at its defaults, the lock screen therefore shows the figures.
   - An app can't force hiding. Android resets a channel's lock-screen visibility when an app creates the channel (`PreferencesHelper`: "Reset fields that apps aren't allowed to set").
   - If the owner wants figures off the lock screen whatever the phone's setting, the options are:
     - leave figures out of the notification entirely, which also removes them from an unlocked phone, as "no amounts" does;
     - or use `VISIBILITY_SECRET`, which hides the whole run, bar included.
   - **Owner decision needed.**
3. **Android 16 chip.** It keeps its figure, because AOSP's SystemUI never shows chips while locked (`NotifChipsViewModel`: "Chips are never shown when locked"). The public version's chip has none, for surfaces that use it, such as the AOD promoted notification. Lock-screen surfaces from phone makers (such as Samsung's Now Bar) are not checked.
4. **Android has no "Hide amounts while locked" switch.** If the owner wants one on Android for the run, it needs a new setting and two new strings.
5. **Device checks left:**
   - iPhone: lock and unlock with Face ID; StandBy; the Dynamic Island in all three sizes; both switches toggled during a run.
   - Android 15 and 16: the lock screen with "sensitive content" on and off, the chip, AOD, and toggling "no amounts" during a run.
6. **Settings wording (for Gemini or the owner).** Settings › Widgets' detail lines still describe widgets only: "Widgets show how each category is doing, with no figures", and on Android "Widgets say how categories are doing…". They now govern the shopping run too. No text was changed.

## 9. Defects found elsewhere

None. Pre-existing, unchanged: on Android, a run whose category isn't in a freshly written widget file ends at once (`show()` → `end`). That includes a file written as empty when the snapshot fails.
