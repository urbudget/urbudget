# Interactive reports and investment holdings

**Implementation and verification · 14 December 2026**

This branch integrates the category target changes from #107 and the reporting design from #108. The Rust engine supplies monthly account changes, cumulative returns, signed allocation components, position values and payment attribution. Balance sheet, Performance, Allocation and holding details use these figures on desktop, iPhone and Android.

### Review the sample budget

Use the sample in section 8 with a November 2026 clock. In Balance sheet, switch between Asset class and Account and check VWRA in Funds. Open Investment change, then Performance. Pin August and November, then return to the statement. Repeat with Trading excluded from net worth. Check the linked export before selecting Use report settings.

### Verification status

- The desktop production build and UI suite cover the category changes, monthly pins, account exclusions, statement grouping and overview navigation.
- Rust passed 1,080 tests with three ignored and 18 service tests excluded. The full run reached those 18 tests but the host denied the socket operations they require.
- Kotlin and Compose compiled directly using the Android SDK and cached dependencies. The 87 focused JVM tests passed. They cover category target status and the shared fixture, including the negative Options row, VWRA by account, the August split and statement commissions. Gradle could not open its file-lock socket, so APK builds and lint remain unverified.
- The Swift sources passed parsing and the translation catalogs passed validation. A separate type check of the app, report tests and category-status tests used temporary substitutions for macros that the host blocked. The original Swift sources still use their normal macros. Run the Xcode build and simulator tests before release.
- Device interaction, screen readers, motion recordings, real-window resizing, performance profiling, and Windows and Linux renderer checks remain open. The design targets below also describe secondary interactions that still need parity review, especially the phone spending and income drilldowns.

## 1. The experience to build first

Open **Reports → Balance sheet**. Net worth and its change lead. Assets and liabilities sit beside them on desktop, underneath on a phone. The statement shows group totals. Select **Funds** in What you own. The matching statement row lights up and opens in place. The amounts above stay still. Select **VWRA** to see which accounts hold it, what each contributed to its current value and what the broker reported. Back returns to Funds at the same position.

Now expand **Investment change** and open **Performance**. Pick August. The chart marker moves, the account table changes, and the year-to-date header stays put. Long term lost $300, Trading gained $300 and the entire $10,000 increase came from money added. Step to November to see a different story. Back returns to the same Balance sheet.

This path is the design review checkpoint on **all three clients**. It tests whether a person can follow a number, explain it and get back without losing their place. Use the sample budget and freeze the test clock in November 2026. No live brokerage connection is required.

### Page structure

| Area | Desktop | Phone and compact window |
| --- | --- | --- |
| Header | Existing report navigation, period and filters. One prominent result with its period change | Same order, wrapping values and native period controls |
| Balance sheet | What you own and What you owe side by side. One full-width statement below | Put bars in the expandable statement rows to avoid duplicating two long lists. Stack the two sides |
| Allocation | Ring and ranked groups beside the matching holdings list | Ring, group list and matching rows in reading order. Show selection and match count near the ring |
| Time series | One primary plot, a small readout and the existing breakdown | Same plot and readout. Previous and Next controls, labelled rows instead of a squeezed table |
| Holding | Existing modal with focus return | iPhone navigation push. Android saved destination or two-pane detail on a wide foldable |

Keep Overview and the six existing reports. Continue hiding Investments when there are no holdings. Keep the app's typography, formatting, colours and chart primitives. Use tabular amounts, a visible selection mark and text alongside colour. Keep controls by the chart they affect. Put explanations and secondary ratios one disclosure away. Preserve existing useful detail, exports and transactions.

## 2. Interaction and motion in every slice

**Preview, choose, inspect, return.** Pointer hover, keyboard focus or a deliberate horizontal scrub previews a value locally. Click, tap or Enter pins the stable key. A horizontal scrub commits once on release. Vertical scrolling cancels the preview. Hovering elsewhere never replaces a pin. A second click on a disclosure closes it. Explicit **Whole range** or **All holdings** clears local focus. A named security or transaction opens directly. No action depends on hover, double taps or a tiny chart segment.

The page owns selection. Chart, readout and table receive the same key. A chart selection highlights the corresponding row and a row selection marks the chart. Keep full-period totals and denominators stable. Label any selected subtotal. Never turn a legend toggle, group expansion or month pin into an account filter. Keep a visible way to reach an offscreen selection. Only an explicit navigation action moves the viewport.

### Motion specification

| Trigger | Response | Target |
| --- | --- | --- |
| Hover, focus, press | Subtle tint, focus outline and matching mark. Clear on exit unless selected | 90–120 ms |
| Scrub or step through dates | Follow the finger immediately. Move the marker between discrete steps and highlight the corresponding amount | Direct during drag, 140–180 ms on step |
| Expand a section | Rotate the chevron and reveal the rows below the anchored header. Keep the first visible row stable | 180–220 ms ease-out |
| Same measure, same units, new values | Resize keyed bars or arcs and move line points on compatible axes. Keep a meaningful zero and breaks for missing points | 220–280 ms ease-out |
| Change grouping, units or identity | Swap labels and crossfade the plot. Funds cannot turn into an account and dollars cannot morph into percentages | 120–160 ms |
| Open or dismiss details | Use the native push, pane or dialog transition. Restore the invoking row and focus on dismissal | Platform default |
| Fresh data | Commit one coherent result. Briefly highlight changed visible values once, retaining the selection if valid | Up to 180 ms |

These are design targets. Show final monetary text immediately. Never count balances from zero, animate on initial load, replay entrances on scrolling, or loop decorative motion. Use one coordinated transition per action. Interrupt and retarget from the displayed geometry. Coalesce fast input, avoid intermediate report queries and discard obsolete responses. Reordering, crossing zero with a different scale or a very large update can use an immediate redraw. Exiting elements must lose hit testing and accessibility focus.

**Reduced motion** uses an immediate update with the same focus, values, checkmark and selected-state description. Respect changes while the app runs, including system animation scale zero. Mirror navigation in Arabic. Per `docs/LOCALIZATION.md`, keep chart time and bars left to right, numbers isolated and amounts right aligned. Provide keyboard arrows, Enter, Escape, touch targets of at least 44 pt on iPhone and 48 dp on Android, and a table alternative to every chart. Announce the committed selection once. Preserve visible focus, screen-reader order and scroll position with enlarged text.

### State and loading

- Retain existing budget-scoped report exclusions, shared period and remembered report views. The period bar and month strip change the report range. Picking a point inside a chart only inspects the current result.
- Key transient state by budget, view, effective date range and included IDs. Use real month, date, account, instrument and group IDs, never list offsets or translated labels. Keep pin, expansion, legend visibility, origin, scroll anchor and focus separately from financial data. A real filter change clears invalid selections. Changing Value to Gain keeps a valid month.
- A cross-report link passes a temporary scope containing the exact included account IDs, period, optional pin and return state. Display **From Balance sheet · Use report settings**. Never write the override to `useHidden`, native filter storage or the remembered destination. Empty ID lists mean all in the current API. Guard an empty intersection so it cannot expose all accounts. Back restores the source. An explicit change to saved filters exits the override.
- Pair report and portfolio responses by budget revision and effective scope. Retain last good figures only for the same scope, mark updating and disable stale detail actions. On failure keep ledger totals with safe account rows, an explanation and Retry. No zero flash. A removed security returns to its parent with a brief explanation. Keep all values local to the existing app and sync policy.

## 3. Balance sheet and Net worth

### Balance sheet

Keep **Assets**, **Liabilities**, **Net worth** and change visible. Put debt ratio and cash coverage under **Details**. Offer **Asset class / Account** for What you own, with the statement following the same grouping. Liabilities retain debt categories, including margin. Selecting a debt opens its accounts. Keep non-investment assets, overdrawn accounts, closed balances and accounts excluded from net worth visible in their appropriate sections.

1. Start with group lines, amounts, changes and shares. Preserve desktop opening, closing, change and share columns. On mobile show end and change, with opening and share on expansion. Retain Show all for long lists. A collapsed selection never hides the total.
2. Group by asset class across accounts, or show each account once with its signed components underneath. Current holdings replace component rows only when they reconcile exactly for the included accounts. Otherwise show the account amounts. A group holding opens its included accounts together. An account child opens only that position. Prior periods show supported historical totals and account rows. Never substitute today's holdings for an old date.
3. Keep signed values in the statement and in the chart. Use horizontal bars with a shared zero when negative sections exist, including a labelled negative Options row. If an asset section is negative, show signed amounts in the chart and suppress misleading positive-only percentage labels. Keep signed statement shares labelled **of total assets** where the denominator is positive. A negative security is already in the account balance. A margin loan is shown once under liabilities with the corresponding gross assets. Never subtract either twice.
4. Separate **Budget cash**, **Broker cash** and any other cash in Details. Preserve total cash. Calculate **Months of budget spending** only from included positive on-budget cash balances and corresponding average monthly budget spending over the selected months. Exclude broker cash, tracking accounts and credit. Display a dash when spending is zero or scope is incompatible. Do not imply all of this cash is unassigned.
5. Replace the investment footnote with a compact expandable line. Show opening value, net additions, market gain and closing value. Cover tracked investment accounts included in net worth, even when a net balance is negative. For accounts first tracked during the period, explain opening balances brought into tracking. If a ledger change differs from tracked performance, show the difference explicitly. **View performance** opens only that contribution's scope.

**Compact layout.** When only one side has balances, combine the bars and statement into one expandable list even on desktop. Keep the empty side's zero in the summary. Give each row a chevron, name, signed bar, opening, closing, change and share. On narrow phones move opening and share into the expanded row. If both sides are present on desktop and the selected statement row is offscreen, offer **View rows** beside the chart.

**Example of why labels matter.** With the four tracked accounts selected, VWRA is 37.6% of Balance sheet assets ($39,000 of $103,770) and 37.5% of Allocation's positive statement balances ($39,000 of $104,070). Keep the inspector's share label and denominator specific to the entry point. With a legacy opening and a newly classified close, show “Stocks and funds together rose $31,240” and leave their separate opening and change cells blank.

### Net worth

Keep the existing assets, debts and net worth plot. Pin a month to align the marker on the change chart and update By account to that month. Show opening net worth, market change, everything else and closing net worth. Everything else includes other balance movements, so avoid calling it savings. **From markets** opens Performance for the tracked accounts counted here with that month pinned. **View balance sheet** opens the selected month's statement. Hide unavailable links. By account continues to support choosing series without changing the report filter.

## 4. Investments and account Holdings

| View | What changes |
| --- | --- |
| Performance | One **Value / Gain / Return %** plot. Value opens with stacked balances and a dashed opening-plus-net-additions line. Gain shows cumulative market change. Return shows cumulative Modified Dietz from the selected start. Keep the existing monthly gain view under a disclosure. Pin a month in either plot to update By account with opening, net added, gain and closing. Clearly label cumulative readouts. Show full-period return only with its period |
| Allocation | **Kind / Type / Account / Currency**. Choose Funds, then ETFs, or go directly to Type. Keep subtypes visible and distinguish weight within parent from portfolio weight. A selection filters the list and subtotal. The centre stays at **Net at statement dates**. Show the ledger amount, statement dates and an expandable reconciliation when they differ. Allocation remains current even if Performance is historical |
| Income and costs | A month pin shows dated income and costs. Group by account or payer. Link named current holdings to details. Keep statement-wide commissions separate with dates. Show income coverage, period yield, tax and fees. Show unattributed dividends by account. A missing payer name does not erase its known date |
| Account → Holdings | Reuse the local ring, ranked rows and inspector within one account. Kind, Type and Currency remain available with a single kind. For a single slice use a simple label. Retain full tickers such as VWRA.L and BRK.B beside abbreviated badges. Preserve account management and import actions |

**One holding detail** opens from Allocation, current Balance sheet positions, Holdings and eligible income rows. Show identity and instrument, valuation date, native amount, current value, labelled share basis, cost, unrealised gain and return on cost. Then show by-account amounts and the period's attributed income and withholding. Account rows lead to that account's Holdings with a return path. For an account selection use its own income attribution. Hide unavailable figures and explain missing coverage. A former payer reads **Not among current holdings** with no fabricated position. Never call an account position a tax lot.

## 5. The rest of Reports

| Page | Primary action and response |
| --- | --- |
| Overview | Keep each card a clear way into its report. Highlight the inspected preview point and its date where supported. Preserve the historical six-month previews, current Balance sheet snapshot and forward-looking Forecast. Open the remembered view and shared period where applicable. Label preview windows explicitly |
| Spending | Synchronise ring and ranked rows. Retain Group → Category → transactions, payee and calendar drilldowns. Pin a trend month to see that month's groups and open matching transactions. Return to the same group and month |
| Income | Pin a month to align income, spending, surplus and table cells. Select a source to highlight it and open its transactions. Keep cash flow distinct. Correct help on all clients. Transfers to investment accounts leave budget surplus unchanged. Categorised loan payments can reduce it |
| Forecast | Inspect a date on the existing projection to compare expected and known balances and highlight that day's Coming up rows. Lowest point selects its date. Distinguish scheduled events from assumptions. Keep empty days inspectable. Only explicit edits save assumptions. Do not project stock returns |
| Cash age | Select a point or month row to show days and the change from the prior month when available. Preserve unknown gaps and the existing calculation |

No new top-level report, automatic market feed, holdings treemap, extra Holdings-to-Allocation shortcut, fund look-through, investment targets, personal tags, allocation history or manual matching workflow. Keep the existing Spending payee treemap. If classification edits come later, store them outside broker statements under independently merged keys respecting the budget's sync preference.

## 6. Shared engineering contract

Use the existing `reports`, `investmentsReport` and `investmentPage` reads. Add fields to their typed responses, with tolerant readers and defaults. Monetary values are integer budget-currency hundredths. Rates are fractions. Preserve native precision in decimal strings. Keep unknowns distinct from zero. The following names describe the proposed JSON additions.

| Response | Addition and rule |
| --- | --- |
| `months[].split[accountId]` | `{start, put, gain}` for every entry in `byAccount`. Opening is the previous tracked close or zero on joining. Closing comes from `byAccount[id]`. Put equals closing less opening and gain. Reuse the ledger and market arrays |
| `months[].rate` | Nullable cumulative Dietz return with dated flows and the existing late-deposit rule. Verify each point against a report truncated to that month. Do not sum percentages or request a new report per point |
| `holdings[].byAccount[]` | Account ID, value, amount, currency, cost, gain and asOf. Include only selected accounts. Missing cost anywhere suppresses merged cost, gain and rate. Missing gain with known costs suppresses merged gain and rate. Zero cost has no rate. Retain known account figures |
| `allocation` | Add `net`, `balance`, `positiveTotal`, `margin`, `shortValue`, `valueOnly`, `byInstrument` with `parent`, and signed `components[]` with account ID, optional holding key, kind, instrument, currency, source and value. Keep legacy `total` for old consumers. Use a positive magnitude for margin and shortValue and label that convention in tests |
| `startParts`, `endParts` | Carry the grouping convention, date and coverage through to all consumers. Retain signed byKind, cash, accrued and rest. Distinguish balance only, unknown security type and a balance difference. Attribute a difference to a transfer only when supported by dated evidence |
| `income` | Add `byAccount[].incomeReported` and `untied`. Preserve account and month attribution in named payer detail for selected periods. Use a scoped existing read on a committed selection if needed, never on hover. Include accounts with commissions alone in costs. Exclude them from silent and the income yield denominator |
| Account Holdings | Use the same classifier and `totals.byInstrument` as portfolio views. Keep the account-local time range clear. Update CSV grouping and the existing assistant report schema and description. Include only approved report fields |

### Rules that keep the views in agreement

- **Two scopes.** Normal Investments uses all selected tracked investment accounts. Wealth reports apply net-worth inclusion as well. Filter before merging. Use the same included IDs for totals, lists, inspector, contribution links and scoped exports. Keep excluded accounts apart. Inter-account flows cancel when both sides are included. Market gains already include their ledger effects. Never add dividends, fees or realised gains a second time.
- **Two dates.** Use the closing ledger for dated reports and latest statements for Allocation. Derive today's `allocation.balance` independently of a past report end. Combine identical price dates and show a range with per-account detail otherwise. Label stale or sparse prices. Limit today's position drilldown to a current ending month and reconciled account set.
- **One allocation basis.** Separate positive and negative components before grouping. Sum positives for ring weights, including balance-only accounts. Keep shorts, negative cash and other negative adjustments visible outside the ring. Net equals the signed sum. Margin uses negative aggregate broker cash per account. It is explanatory and must never be deducted again from signed cash. Keep offsetting currencies visible. Distinguish gross component weights from signed net positions. With no positive components show net and amounts, no ring or percentage. Use the same weight basis for concentration figures.
- **One classifier.** Map explicit ETFs and closed-end funds to Funds for both STK and FUND. Preserve the raw codes. Carry explicit file subtypes via optional `Position.subKind`. Leave unspecified fund types unspecified. Keep existing stock subtypes, bonds, calls and puts distinct when evidence exists. Reuse for Holdings, Allocation, Balance sheet, snapshots and exports. Continue matching by ISIN, broker contract ID, then symbol or name plus currency. Test collisions and missing IDs. Never guess a match across key types.
- **Preserve history.** Add defaulted flattened extras to Holding, CashHolding, MonthEnd, Movement, MonthIncome, MonthTrades, HoldingIncome and Commissions. Verify load, save, import replacement and sync separately. Ship preservation before relying on new stored fields. Old binaries can still drop them. Set `funds: true` only on snapshots produced with the new grouping. For unlike conventions with possible ETF overlap, show a comparable combined Stocks + Funds change or withhold those two changes. Keep dates, balances, cash, margin and unrelated changes. Compare like conventions directly. Today's holdings cannot identify an ETF sold since an earlier snapshot. Never backfill a prior split from today's positions.

## 7. Build order on the Mac

Keep each slice reviewable. Include its real loading, empty, error, keyboard, reduced-motion and translated states before moving to the next one. Use native chart primitives already in the project.

| Slice | Work | Exit check |
| --- | --- | --- |
| 1 · Baseline and preservation | Capture current desktop and simulator flows. Add legacy, mixed-version and missing-data fixtures, then nested field preservation | Old data still opens and round-trips. Identify replacement and older-writer limits |
| 2 · Shared calculations | Build one classifier, signed breakdown, monthly split, cumulative rates, account attribution, historical compatibility, exports and report schemas. Add optional client decoders | Rust, desktop, Android and iOS read the same expected data. Preserve a separate legacy fixture before regenerating anything |
| 3 · First complete interaction | Build the section 1 walkthrough on desktop, then immediately on iPhone and Android. Introduce only required selection hooks, shared motion timings, context return, inspector and accessible alternatives | Demonstrate both journeys with motion on and off. Include a resize mid-selection and a scope excluding one account |
| 4 · Wealth and holdings | Complete Balance sheet, cash details, Net worth, Performance, Allocation, Income and costs, local Holdings and all inspector entry points on each client | Show current, historical and missing-price cases. Compare tables, charts, scoped exports and Back behaviour |
| 5 · Remaining reports | Extend the same interaction pattern to Overview, Spending, Income, Forecast and Cash age. Keep existing filters and saved forecast edits intact | Each chart has a useful action or is explicitly a preview. Existing transaction drilldowns and report navigation still work |
| 6 · Release review | Profile large budgets, hardware and emulator checks, accessibility, translation catalogs, cross-version sync and desktop platform smoke tests | Record test output, comparison screenshots and short motion recordings for the two journeys. Record any untested platforms separately |

### Starting points in the repository

- **Rust** — `crates/urbudget-core/src/{investment_stats,investments,positions_file,reports,sync_merge}.rs`, with existing bridges, CSV paths and `crates/urbudget-services/src/assistant/tools.rs`. Keep grouping and money in shared code. Cross-check each platform's current Balance sheet projection against shared cases, particularly zero opening balances, sign changes and positions missing at the end.
- **Desktop** — `desktop/src/Reports.tsx`, `reports/{filters,portfolio,balanceSheet}.ts`, report bodies in `reports/`, `Investments.tsx`, `charts/Charts.tsx` and `reports.css`. Extend ColumnChart, LinesChart and LineChart with optional controlled selection. Share active keys between Donut and BarList. Reuse the existing moving arcs where order and keys match. Add opt-in Legend toggles for safe comparisons. Respect existing period transitions, request caching and stale guards.
- **Android** — under `android/app/src/main/java/app/urbudget/nativeapp/`, start with `ReportMath.kt`, `Investments.kt`, `ui/{App,ReportsScreen,ReportViews,Charts,HoldingsScreen}.kt`. Lift chart selection above the composable and keep inspector ID, origin, scope and list anchor in saved state above adaptive layouts. Reuse Compose animation primitives. Check that gestures coexist with vertical lists and system Back.
- **iPhone** — `ios/UrBudget/Screens/Reports/{ReportsView,ReportModels,ReportMath,ReportCharts,ReportBodies}.swift` and `Screens/Accounts/HoldingsPage.swift`. Bind Swift Charts selection to the report and reuse the navigation stack. Scope animation to changed marks, respect Reduce Motion and avoid a second transition from the enclosing view. Both phone legends already support toggling. Give series stable IDs in every locale.

## 8. Acceptance cases

Use `shared/fixtures/investments-report.json` and its expected report. Amounts below are USD in the sample. Include variants so the new classifier cannot pass by changing only the reference data.

| Check | Expected result |
| --- | --- |
| January–November 2026 | $61,000 opening + $32,550 net added + $10,220 gain = $103,770. Return rounds to 12.63%. All 11 monthly and account splits tie to the cent |
| August and November pins | August $84,550 → $94,550, $10,000 added, $0 gained. November $1,700 added, $3,700 gained. Whole range restores the original table. Pins never rewrite the period |
| Current groups | Funds $50,440, direct stocks $13,300, bonds $11,355, balance only $23,000, broker cash $5,850, accrued $125. VWRA $39,000 is 77.3% of Funds and 37.5% of positive statement balances |
| Reconciliation | Allocation $104,070 positive − $500 short = $103,570 net at statement dates. The Nov 5 transfer after Oct 30 pricing adds $200 to the ledger. For the four tracked accounts alone, Balance sheet shows $104,270 of positive components including that $200 and −$500 of Options, totalling $103,770. The short appears once |
| VWRA and exclusions | Long term $32,000 and Trading $7,000. Trading alone shows $7,000. Exclude Trading from net worth and verify the wealth inspector and linked Performance omit it while normal Investments retains the user's choice |
| Incomplete costs | Remove Trading's cost and gain. Full $39,000 value remains. Suppress the misleading 18.52% merged return and keep Long term's $27,000 cost and $5,000 gain visible |
| Income coverage | $92 dividends = $7 named + $85 unattributed to a security in Long term. March and June remain dated. NVDA has no current link. $100 income less $28 dated costs leaves $72. Keep $23.50 statement commission separate. Remove Trading income and retain its $4.20 costs |
| Adverse cases | No holdings, no positive amounts, zero cost, missing rates, margin, mixed-sign currencies, unclassified difference, untracked opening, old/new snapshots including a sold ETF, partial history and a retry after a stale request |
| Interaction stress | Rapid month steps, clear during refresh, switch budgets, open and dismiss details, rotate or fold while inspecting, change accessibility settings during motion. No stale selection, wrong account, stuck overlay, unexpected scroll or hidden balance |

### Verification from repository root

**Review baseline at `a22b23d`.** On Windows, 110 existing desktop chart and report tests and 49 existing Rust investment statistics and reporting tests passed. They establish pre-change behaviour only. Add tests for the new interactions, signed bars, scope handoff and historical compatibility in the slices that implement them. The Mac, simulator and native-device checks below remain to be run.

Follow the current workflows in `.github/workflows/{app,ios-native,android-native}.yml` for installed targets, SDKs and signing. The project uses Xcode with a Rust build phase and Android's Gradle wrapper with JDK 17. Use an available iPhone Simulator UDID for `DEVICE`.

```sh
cargo test --locked --manifest-path crates/Cargo.toml
(cd desktop && npm ci && npm run build && npm run test:ui -- --maxWorkers 2)
node ios/scripts/check-translations.mjs
xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination "id=$DEVICE" \
  -derivedDataPath build CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- test
xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -configuration Release \
  -destination 'generic/platform=iOS' -derivedDataPath build CODE_SIGNING_ALLOWED=NO build
(cd android && bash gradlew --no-daemon :app:testDebugUnitTest :app:lintDebug :app:lintRelease :app:assembleDebug :app:assembleRelease)
```

Run the fixture writer only for deliberate contract changes using `UPDATE_INVESTMENTS_FIXTURE=1` on the single Rust fixture test. Review both input and output diffs, then rerun without the flag. Test real Tauri window sizes, VoiceOver, TalkBack, dark mode, Arabic, large text, Android cover → unfolded → folded and reduced motion. Use each target OS or its CI runner for Windows and Linux evidence. A successful macOS build alone cannot verify those renderers.
