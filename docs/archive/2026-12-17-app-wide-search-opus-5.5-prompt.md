# Opus 5.5 · Implement Search UrBudget

You are the lead implementation engineer for UrBudget. Implement the [final search plan](../plans/2026-12-17-app-wide-search.md) in full across Rust, desktop on Windows, macOS and Linux, iOS and iPadOS, and Android phones, tablets and foldables. Deliver one integrated, tested release candidate after the December 2026 release. The two checkpoints below are internal to that single implementation. Continue through integration, regression fixes and verification.

## Start in the repository

1. Read `docs/plans/2026-12-17-app-wide-search.md` in full. It defines the product decisions and checks S01–S15. Use [the test evidence](../plans/2026-12-17-search-review/README.md) and [synthetic budget](../../shared/fixtures/search-sample.json) to reproduce the cases. Earlier reviews are background. Follow the final plan where the reviews differ.
2. Inspect the current branch and working tree. Preserve unrelated work and untracked files. Keep these handoff documents available in the implementation checkout. Use the finished December work as the base. Compare with review commit `1253d9bc`, record the actual starting commit and identify fixes that have already landed. Keep changes out of any still-active December release candidate.
3. Follow [CLAUDE.md](../../CLAUDE.md) for Requests. Search for an existing entry first. Reuse it or create one feature Request at kickoff under the applicable authorization. Record its ID in the tracker and reference it in commits and PRs. Report any production changes. If access is unavailable, record that gap and continue local work.
4. Create `docs/plans/2026-12-17-search-review/tracker.md` with one row per check S01–S15. Track owner, status by client, dependencies, commit, fixture, commands, device, timings, evidence and open failures. Capture baseline test results and register typing latency before editing. Use disposable synthetic data.

## Checkpoint 1 · Prove the shared behaviour

- Start with failing regression tests for the split transfer counted by check-in and the first-month guide, and the split card payment omitted from How it adds up. Fix remaining defects in the shared reads. Use the ledger predicate through today and explicit calculation context. Preserve the seven count cases and the A4 figures.
- Implement one Rust matcher for existing registers, saved views and global search. Pass resolved membership, account side and line references through to the destination. Preserve independent desktop receiving rows, clearing and reconciliation. Apply shared word matching to old unquoted text and preserve saved inclusive bounds.
- Keep saved-view list version 1. Read schema 1 without rewriting it. Write schema 2 with top-level `account` (`""` for all accounts), `query` and no `predicates`. Test editing a different view on an older build and reopening on the new build.
- Run S01–S05 on the shared reads and all three registers. Use the ten sample cases and a deterministic 50,000-transaction workload. Resolve discrepancies and latency regressions before connecting global search. Record any inaccessible test environment explicitly.

## Checkpoint 2 · Complete the experience

- Implement every journey and applicable destination in sections 2–5. Use the typed registry, local attention summaries, explicit language, immutable search snapshots and independent query reads. Cancel obsolete work and revalidate identities before opening a result. No network, writes or automatic Assistant requests from searching.
- Follow section 3 exactly. Desktop gets a pinned launcher below the budget switcher, a collapsed rail icon and ⌘K or Ctrl+K. Respect each platform's title bar. Phones get one fixed trailing magnifier, mirrored for RTL. Preserve the month control, contextual Help and local filters. Verify one action to a focused field, including scrolled, empty-library and covered browsing screens. Protect drafts and restore the original task on Back.
- Verify numbers against the same contributing lines that open from the answer. Cover exact days, refunds, targets, paused schedules, arrears, paired loans and unknown funding. Use the timeline for installments and label planless estimates. Verify both phones' conditional Only available money suggestion.
- Apply section 6 before first paint. Check private state on focus loss, background, timeout and budget switch. Test arrow navigation followed by typing, forward and backward Tab access to scopes, chips, Related and Close, and VoiceOver, TalkBack and desktop screen readers.
- Update Help, release notes and the English inventory for interface copy, accessibility and local intent phrases. Follow the [Gemini localization handoff](../plans/2026-12-17-implementation/gemini-localization.md) for English review and 13 translations. Verify all 14 locales and platform exclusions.

## Finish and report

Run the [repository verification commands](../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#verification) and S01–S15 against one candidate. Repeat affected checks after fixes. Include before-and-after register timings, cold and warm search latency, memory and representative desktop and phone screenshots. Keep blocked or unrun checks visible. A required check without evidence prevents a release-ready verdict.

Return the candidate commit or working-tree status, Request ID, tracker link, changed areas, test results, remaining risks and a single readiness recommendation. Prepare the coordinated release described in section 7 and [RELEASING.md](../../RELEASING.md). Leave publication, store submissions and marking the Request shipped for explicit release authorization.
