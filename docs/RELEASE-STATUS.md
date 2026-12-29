# Release status

For 1.2.0, start with the **[operator handoff and decision log](plans/1.2.0-rollout/STATUS.md)**.
It records the frozen revision, distribution status, server feature holds and outstanding checks.
Use the [rollout plan](plans/1.2.0-rollout/README.md) for measurements and decisions.
The observations below describe their dated checks. Verify current store and
server state under the appropriate authorization before relying on them.

Reviewed 29 December 2026. After a release or verified account milestone, replace the relevant
platform entry. Earlier entries are in this page's Git history
(`git log -p docs/RELEASE-STATUS.md`), and each desktop release's runs are linked from its
[GitHub release](https://github.com/urbudget/urbudget/releases); how to release is in
[RELEASING.md](../RELEASING.md).

| Platform | Status |
| --- | --- |
| Desktop | Published [desktop-v1.2.0](https://github.com/urbudget/urbudget/releases/tag/desktop-v1.2.0) from `d361dd79` on 29 December 2026. The [signed build](https://github.com/urbudget/urbudget/actions/runs/52371722511) passed the installed Windows smoke checks. All four updater signatures, both Mac architectures and notarization were verified. |
| Website | The [installer publication](https://github.com/urbudget/urbudget/actions/runs/52489184587) updated direct downloads and signed update feeds. All four installer hashes matched. All five updater paths offered 1.2.0 to 1.1.2 and returned no update to 1.2.0. The compatible server remains on schema 0039 with new feature gates closed. |
| Microsoft Store | [Submission](https://github.com/urbudget/urbudget/actions/runs/52489184493) `1152921505702876508` entered PreProcessing. The [status check](https://github.com/urbudget/urbudget/actions/runs/52490126142) confirmed the uploaded 1.2.0.0 package. Certification and availability are pending. The previous published package was 1.1.2. |
| Android | Published [1.2.0 (1002000)](https://github.com/urbudget/urbudget/actions/runs/52371722187) on 29 December 2026. Google Play confirmed the latest production release at 100%. Managed publishing remains on for future changes. |
| iOS | Released 1.2.0 build 24 manually on 29 December 2026. App Store Connect confirmed Ready for Distribution. |

## Open from earlier releases

- Sync v2 went on without a staging rehearsal of restore and rollback, production monitoring, or
  the physical-device checks (process termination, protected data, changing connectivity,
  background expiry, the largest budgets) from
  [the blocker review](reviews/2026-10-29-sync-v2-release-blockers.md#remaining-work-and-release-gates).
- When Linux shipped (desktop 1.0.13, 17 November 2026) it had been run only in containers, never
  on a real Linux desktop: the keyring's unlock prompt, KWallet and KeePassXC, the `.deb` update's
  password prompt and a real graphics driver were untried. There is no arm64 Linux build.

## Notes

The owner's private Play checklist covers the remaining account, product, review-access and real-purchase testing steps. The [mobile guide](MOBILE.md) covers the build procedure and platform limits.

These are separate actions:
- publishing a desktop release,
- uploading a mobile bundle,
- deploying the website,
- pushing source to `main`.

A source push alone doesn't update installed desktop apps.
