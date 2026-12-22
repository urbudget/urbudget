# Brief 09 · Widgets and weekly reminders · wave 1 report

[Brief](../09-widgets-and-reminders.md) · [Inventory](../inventory/09.md) · [Rules](../agent-rules.md)

## 1. Branch and commits

Branch `worktree-agent-aa032231a450a3e41`, worktree `.claude/worktrees/agent-aa032231a450a3e41`, based on `claude/release-2026-12-integration` at `c133b5f9`.

| Commit | What |
| --- | --- |
| `727e1361` | Rust: every bill counted before the widget limits, the day it was due kept, `billNudgeDays` (Requests 56, 49, 48) |
| `05073cc1` | iPhone: weekly check-in reminder on the day and time chosen (Request 55) |
| `c1590d45` | iPhone widgets: warning window, overdue by due date, counts of what's left out (Requests 56, 49) |
| `3250c72e` | Android: weekly check-in reminder on the day and time chosen, clock receiver, Brief 09 strings (Request 55) |
| `eab78244` | Android widgets: warning window, overdue by due date, counts of what's left out (Requests 56, 49) |
| `4eeeb97a` | Widget contract (`docs/plans/2026-12-02-widgets.md` §8.5) and text inventory (Requests 56, 49, 55) |
| `4f44878e` | Review fixes: one read of the window per iPhone request, region week order on Android, nudge detail kept the same on both phones (Requests 55, 56, 49) |

## 2. Delivered

**Engine (Rust, `crates/urbudget-core/src/widgets.rs`).**
- `widgetSnapshot` takes an optional `billNudgeDays` (3, 7 or 14; missing or null is 7; anything else is refused with `Invalid billNudgeDays: <value>`).
- Every occurrence of the next 14 days is worked out (missed ones included, up to 400 per schedule as a bound on the work) and funded in due order before any limit. Coming up then takes its eight bills with at most four per schedule, and the nudges take three short bills inside the window. `moreBills` and `moreBillWarnings` count what each leaves out, and `billNudgeDays` gives the window back. This fixes the old order, where the nudges only saw the first eight bills and a fifth occurrence was never funded.
- Each bill has an optional `scheduleId`, its original `dueDate` next to the legacy clamped `date`, a `fundingStatus` (`funded`, `short` or `unknown`) and a `shortfall` that is left out when unknown. Legacy `status` and `short` are still written: an unknown bill shows as `later` (a later month's) or `none`, never `short`. A billShort nudge also carries `dueDate`. The calendar agenda marks a short occurrence by its schedule and its own due date.
- Funding is decided in one place, `funding(bills, month, categories) -> Vec<Funding>`. For now this month's bills share their category's Available in due order. A later month's bill, a bill with no single category, and a bill whose category is missing are all `Unknown`.
- Reading the snapshot changes nothing in the budget (the B08 test checks that the account balance is unchanged). Widget writes never go into budget sync. Neither phone's path writes to the budget.

**iPhone.**
- **F18:** Learn › Weekly check-in keeps an ISO weekday, hour and minute in standard `UserDefaults`. The default is Sunday at 18:00, and the existing `guide.reminder` bit still decides on or off. Once the reminder is on, a Day picker (weekdays in the region's order) and a Time picker (`.hourAndMinute`, the phone's 12- or 24-hour style) appear. The footnote says "Weekly on Sunday at 18:00, on this phone." and, when notifications are allowed, the next planned time. Without permission it shows the existing "Notifications are off" warning. Permission is read again whenever the page shows or the app comes back. There is always exactly one repeating `UNCalendarNotificationTrigger` request under `guide.weeklyCheckin`: it is removed and added again on each change, and `GuideReminder.ensure()` runs every time the app becomes active, adding it if missing or different and removing it when the reminder is off. Turning it off keeps the chosen time. The notification text stays generic, and the assistant's weekly note is unchanged and separate.
- **F19:** Settings › Widgets has a Due within picker (3, 7 or 14 days) under "Bills that are short". It is greyed while that switch is off, and the switch's detail names the window. All three snapshot requests pass the window: the app write, the background refresh and shopping runs. Changing the window rebuilds the file first and then reloads the timelines.
- **Stale results:** an app write that finishes after the budget or the window changed is dropped and asked for again. A background refresh is dropped if the app wrote the file meanwhile or the window changed.
- **Old files:** if the file's window differs from the setting, the widgets keep only the bill nudges inside the new window and hide the count until the next write. With the switch off, neither bill nudges nor their count show.
- **B08:** Coming up and Next bill show the original due date on the date tile and "Overdue · 18 Dec" once `dueDate` is before the day drawn. A file from an earlier app keeps its `date` and `status` and never shows an overdue day. A late short bill's nudge reads "Internet was due Fri 18 Dec".
- **Counts:** Coming up's heading adds "· N more" (the rows it has no room for plus `moreBills`) and opens Scheduled. After the three bill nudges, one more nudge says "N more bills short" and links to Scheduled. The Needs you all-clear text names the chosen window. The amount masking settings still apply: no new text shows an amount.

**Android.**
- **F18:** Learn's check-in card has Day (ListRow plus UrMenu, in the region's week order) and Time (a new `TimePickerSheet`, the phone's 12- or 24-hour style) under the switch, with the same subtitle lines as iPhone.
  - `Guide.kt` adds `ReminderTime`, `reminderOn`, `nextReminder(now, at = STANDARD)` (the old one-argument call still works), `lastReminder`, `reminderTarget` and `reminderDue`. A skipped local time becomes the first instant after the gap (03:00), the same as iOS `.nextTime`. A repeated hour uses the earlier offset, and the next reminder after it is a week later, so it comes once.
  - `WeeklyReminder.plan` keeps the unique work `weekly-checkin` and records the reminder it waits for (`guide.reminder.planned`). It uses KEEP for the same reminder and REPLACE for a different or stale one.
  - The job carries its occurrence. When it runs it checks that the reminder is on and allowed, that it is the occurrence due now, that it hasn't been shown (`guide.reminder.shown`), and that it is no more than 6 hours late. Then it shows the notification once and plans the next with REPLACE.
  - Turning the reminder on or changing the time first marks what's already past as shown, so nothing fires at once.
  - A new not-exported receiver, `WeeklyReminder$Clock` (TIME_SET, TIMEZONE_CHANGED, BOOT_COMPLETED, with the RECEIVE_BOOT_COMPLETED permission), and `MainActivity.onStart` both call `ensure`. Opening a notification only calls `ensure`, which keeps the job already waiting. The notification channel description no longer mentions Sunday.
- **F19:** Settings › Widgets has a Due within row and menu under the bills switch, and the switch now has a detail line. The file carries `prefs.billDays`. The refresher reads the settings first, asks the engine for that window, and writes nothing if the window changed while the engine worked. The write the change asked for is already waiting on the same lock.
- **B08 and counts:** the same behaviour as iPhone in ComingUpWidget, NextBillWidget and `NudgeView` (including the `billShortMore` nudge and "Overdue · 18 Dec"). An old file falls back the same way. The Needs you and Month all-clear text names the window.

## 3. Contracts published

- **Engine command:** `query_budget` → `{"method":"widgetSnapshot","params":{"today":"YYYY-MM-DD","billNudgeDays":3|7|14}}`. The error for any other window starts with `Invalid billNudgeDays:`. Documented in `docs/plans/2026-12-02-widgets.md` §8.5.
- **New snapshot keys (camelCase):** `billNudgeDays`, `moreBills`, `moreBillWarnings`. Each bill can have `scheduleId?`, `dueDate?`, `fundingStatus` and `shortfall?`. A billShort nudge has `dueDate?`.
- **Rust (`crates/urbudget-core/src/widgets.rs`):**
  - `pub struct Options { bill_nudge_days: u32 }` and `Options::with_bill_nudge_days(Option<i64>)`
  - `pub const BILL_NUDGE_CHOICES` and `DEFAULT_BILL_NUDGE_DAYS`
  - `pub fn snapshot_request(&Budget, &Value)`, the `commands.rs` arm
  - `pub fn snapshot_with(&Budget, &str, Options)`, with `snapshot(&Budget, &str)` kept as the 7-day form
  - `pub enum Funding { Funded, Short(i64), Unknown }`
  - the private `fn funding(...)`, which is where wave 2 plugs in 07's reservations
- **iPhone:**
  - `WidgetPrefs.billDays`, the App Group key `widgets.nudge.billDays`, `WidgetPrefs.billDayChoices` and `WidgetPrefs.billDays(_:)`
  - `WidgetSync.ask(_:)`
  - `WidgetContext.overdue(_:)`, `billWindowMatches`, `moreBillWarnings`, `moreBills(shown:)`, `tileDay(_:)` and `dueWords(_ bill:)`
  - `GuideReminder.Time` (with keys `guide.reminder.weekday`, `.hour` and `.minute`), `GuideReminder.next(after:_:calendar:)`, `weekdays(firstWeekday:)`, `matches(_:_:)`, `ensure()`, `schedule(_:)` and `permission()`
- **Android:**
  - `WidgetSettings.billDays` (file `prefs.billDays`), `WidgetSettings.BILL_DAYS` and `billDays(Int?)`
  - `snapshotParams(today, settings)`
  - `WidgetBill.dueDate`, `fundingStatus` and `shortfall`, and `WidgetNudge.dueDate`
  - `WidgetData.billNudgeDays`, `billWindowMatches`, `moreBillWarnings`, `moreBills(shown)` and `overdue(bill, today)`
  - the nudge kind `billShortMore`
  - `ReminderTime`, `nextReminder`, `lastReminder`, `reminderTarget`, `reminderDue` and `REMINDER_GRACE`
  - `NativePreferences.guideReminderTime`, `guideReminderPlanned` and `guideReminderShown` (keys `guide.reminder.weekday`, `.hour`, `.minute`, `.planned` and `.shown` in `native-preferences`)
  - `WeeklyReminder.plan`, `choose`, `cancel`, `ensure` and `WeeklyReminder.Clock`
  - `TimePickerSheet` in `ui/Components.kt`

## 4. Shared-file edits

- `crates/urbudget-core/src/commands.rs`: the one `widgetSnapshot` arm now calls `widgets::snapshot_request(budget, p)`.
- `android/app/src/main/AndroidManifest.xml`: the `RECEIVE_BOOT_COMPLETED` permission and the `.WeeklyReminder$Clock` receiver.
- `android/app/src/main/res/values/strings.xml`: the `<!-- Brief 09 -->` block at the end (13 entries).
- `android/.../MainActivity.kt`: `WeeklyReminder.ensure` moved from `onCreate` to `onStart`, so it also runs when the app comes back. The debug `reminderNow` hook stays in `onCreate`.
- `android/.../ui/Components.kt`: the new `TimePickerSheet`, next to `DatePickerSheet`.
- `android/.../ui/Preferences.kt`, `NativePreferences.kt`, `Guide.kt`: reminder time state, keys and math.
- `ios/UrBudget/App/UrBudgetApp.swift`: one line in the `.active` scene phase (`Task { await GuideReminder.ensure() }`).
- `docs/plans/2026-12-02-widgets.md`: §1 now mentions the parameter, and the new §8.5 describes it.

## 5. Checks

| Check | Result | Evidence |
| --- | --- | --- |
| **B08** missed bill keeps its due date; overdue only from `dueDate`; reading enters nothing | passed (engine and phone logic); on-device rendering unexecuted | Rust `a_missed_bill_keeps_the_day_it_was_due`: 90 SAR due Dec 18, viewed Dec 17, 18 and 19; overdue only on the 19th; account still 300 SAR; agenda short on its own occurrence; two missed monthly occurrences each keep their own day. iOS `testALateBillShowsTheDayItWasDue`. Android `aLateBillShowsTheDayItWasDue`. No GUI driving was allowed, so no widget was looked at on a device. |
| **B07** Dec 30 → Jan 1 known/partial/unknown | unknown case passed; known and partial cases unexecuted (wait for 07's reservations, wave 2) | Rust `next_months_bill_is_unknown_and_never_short`: `later`/`unknown`, no shortfall, no nudge. Wave 1's funding can't tell a January assignment or carry from December's money, so the known and partial cases can't be built until `funding()` reads 07's result. |
| **F18** weekly check-in day and time | passed (logic and scheduling rules, both phones); real delivery on a device unexecuted | iOS `GuideTests`: `testTheReminderDayMapsBetweenISOAndApple`, `testTheReminderTimeIsKeptOnThePhone` (disabled and re-enabled keep the time), `testTheReminderNextTimeFollowsThePhonesClock` (Sunday evening → Friday morning, DST forward 02:30 → 03:00, DST back once at the first 01:30, time-zone change), `testOnlyOneReminderRequestWaits`, `testTheReminderIsSundaysAtSixInTheEvening`. Android `GuideTest`: `theReminderComesOnTheDayAndAtTheTimeChosen`, `theReminderKeepsToTheClockThroughItsChanges`, `aReminderJobShowsOnlyTheOneDueAndOnlyOnce` (obsolete job, duplicate, long past, re-enable after the time, missed within the evening), plus the existing `theReminderIsSundayAtSixOnThePhonesClock`. WorkManager, the receiver and `UNUserNotificationCenter` were not exercised on a device. |
| **F19** 3/7/14-day window | passed (engine and phone logic); settings screens not viewed | Rust `the_warning_window_takes_its_last_day_and_not_the_next` (boundary in, one day beyond out, at 3, 7 and 14; Coming up the same for every window; no window equals 7) and `the_command_takes_the_phones_window` (missing, null, 3, 7, 14; 5, 0, −7, "7" and 7.5 refused). iOS `testTheBillWindowAndItsCountsRoundTrip`, `testTheBillWindowSettingRoundTrips`, `testMoreBillsAndWarningsAreCounted` (switch off, stale window). Android `theWarningWindowGoesToTheEngineAndRoundTrips`, `moreBillsAndWarningsAreCountedAndFollowTheSwitch`. |
| **A22** The usual pair, Quick add, old snapshots | old-snapshot part passed; The usual and Quick add parts unexecuted (wait for 03a/03b, wave 2) | Rust `legacy_fields_stay_as_earlier_widgets_read_them`. iOS `testEngineSnapshotDecodes` (unchanged) and `testTheBillWindowAndItsCountsRoundTrip` (earlier file without the new keys decodes). Android `aNewFileReadsItsWindowCountsAndDueDates` and the existing `aFileFromAnEarlierAppLacksWhatTheLaterWidgetsNeed`. |
| **X09** restart, travel, calendar month | partly passed (one check-in and due-label day boundaries in unit tests); the end-to-end restart and filters scenario unexecuted | One request (iOS `matches`) and one unique job (Android), time-zone and DST math on both phones, overdue labels from `max(snapshot today, day drawn)` on both phones. Restart after switching budgets, relative filters (08) and "no spurious sync" need a device run and other briefs' work. |
| **X17** Section 8.5 funding, counts, warnings | partly passed; the Dec 30 carry, claims and January assignment parts unexecuted (07, wave 2) | Rust: nine short bills on one day (3 shown, 6 more, Coming up 8 plus 1 more), eight funded then a short one on day 12 (warns with 14, not with 7), the fifth daily occurrence after four funded is the first short one, two bills share one category's money once, unknown never crowds out a shortfall. Phones: disabled warnings, older cache, stale window. "A settings change rebuilds the cache before display" is implemented on both phones but not observed on a device. |

## 6. Tests run

| Area | Command | Result |
| --- | --- | --- |
| Rust | `cd crates && CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 cargo test --locked -p urbudget-core -p urbudget-services` | 1,064 passed, 0 failed, 2 ignored (baseline 1,055, plus 9 new widget tests) |
| Tauri adapter | `cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` | ok (one dead-code warning in `desktop/src-tauri/src/updates.rs` from before this branch) |
| Android JVM | `cd android && JAVA_HOME=/opt/homebrew/opt/openjdk@21 … bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` | 622 run, 621 passed, 1 failed: the expected missing-translation failure below (baseline 615, plus 7 new tests) |
| iOS | `xcodebuild … -derivedDataPath build/dd … test` on the worktree's own simulator `UrBudget-09` (iPhone 17, iOS 27.0) | 423 passed, 0 failed (baseline 415, plus 8 new tests) |
| Desktop | not run: no desktop code changed | — |

The only failing test is the expected missing translation: `StringResourcesTest.everyStringIsTranslated`, which first fails on `values-ar` for `guide_reminder_when`, `guide_reminder_next`, `guide_reminder_day`, `guide_reminder_time`, `widget_set_bill_days`, `widget_overdue_on`, `widget_nudge_bill_late`, `widget_see_bills` and the plurals `widget_set_bills_detail`, `widget_more_bills`, `widget_nudge_more_bills`, `widget_more_bills_detail` and `widget_all_clear_window` (the same keys are missing in all 13 locales).

## 7. UI references

| Surface | Platform | Reference screen and reuse | New component |
| --- | --- | --- | --- |
| Learn › Weekly check-in, Day | iPhone | Settings › Open on (`Screens/Library/SettingsView.swift` around L222): an HStack with the words, Spacer and `Picker(...).labelsHidden().fixedSize()` | none |
| Learn › Weekly check-in, Time | iPhone | Same section; system `DatePicker(.hourAndMinute)` with `.locale(.app)` | none (system control) |
| Learn reminder footnotes | iPhone | The existing toggle title and footnote layout, and the existing warning footnote | none |
| Learn › Weekly check-in, Day | Android | ListRow (title and value) plus UrMenu with a check on the chosen item, as the transaction form's Repeat menu (`TransactionsScreen.kt` around L1200) | none |
| Learn › Weekly check-in, Time | Android | DatePickerSheet's dialog style (`ui/Components.kt`): `ur.surface`, Done and Cancel | `TimePickerSheet` (no screen had a time to pick; M3 `TimePicker` in an `AlertDialog`) |
| Settings › Widgets, Due within | iPhone | Open on pattern; values reuse "%lld days" | none |
| Settings › Widgets, Due within | Android | ListRow plus UrMenu as above; values reuse `widget_days` | none |
| Coming up, Next bill, Needs you, Month | both | Existing rows, tiles, headers and nudges; only text, colour (warning for overdue) and the extra nudge change | none |

Checked in code only, with no screenshots:
- **Colours, light and dark:** only theme colours are used (`Color.wgWarning`, `ur.*`, `Color.secondary`).
- **Narrow and wide screens, large type:** pickers use `fixedSize`; the heading is `lineLimit(1)` with `minimumScaleFactor(0.8)`; the Android subtitle allows 6 lines; footnotes wrap.
- **Right to left:** weekday names come from the app's locale; money keeps its left-to-right isolation; new text with placeholders uses numbered Android arguments.

## 8. Outstanding work and dependencies

- **Wave 2, brief 07:** replace the body of `widgets.rs::funding` with 07's reservation result (later-month assignments, carry, earlier claims), then run B07's known and partial Dec 30 → Jan 1 cases and X17's funding parts. Nothing that reads `funding` needs to change.
- **Wave 2, brief 05:** switch `widgets.rs::bills` (the loop over `schedules::next`) and `agenda` to 05's occurrence iterator. The 400-per-schedule work bound and the missed-occurrence handling are inside that loop.
- **Wave 2, briefs 03a/03b:** The usual's explicit pair, archive fallback and Quick add (A22). Not started.
- **Localization (lead, then Gemini):**
  - Add the new iOS keys to `Localizable.xcstrings`, with English plural variants for `%lld more`, `%lld more bills short`, `Due in the next %lld days.`, `Nothing overspent, and bills due in the next %lld days have what they need.` and `A scheduled bill due in the next %lld days whose category doesn't have enough yet`. Until then, a count of 1 reads "1 more bills short" in English.
  - Translate all new keys for both phones.
  - Review the now-unused old keys (listed in the inventory).
- **Device checks (not allowed in this run):**
  - the reminder actually arriving on both phones, after a reboot and after changing the time and time zone
  - the widgets drawn with an overdue bill and with the counts
  - the new Learn and Settings rows in light and dark, in Arabic and at large text sizes

## 9. Defects found elsewhere

- **Fixed here, from before this branch:** the engine took the bill nudges only from the first eight bills Coming up kept, so a short bill after eight funded ones never warned, and an occurrence after a schedule's fourth was never funded or warned. This is X17's "crowd out" case.
- **Not fixed, iPhone:** Needs you's all-clear text says the bills have their money even when bill nudges are switched off (both phones did this before; the text now names the window but still makes the claim).
- **Not fixed, Android:** `ComingUpWidget` lists `data.upcoming` without the date filter that Next bill and iPhone's Coming up apply. With an earlier app's file it can list a past funded bill that iPhone would hide. New files keep late bills on purpose, so this only matters until the app writes again.
