# iPhone and iPad release checks · English

Search UrBudget (Request 57) · the strings the I column's fixes ([checks-ios.md](../../../plans/2026-12-17-search-review/reports/checks-ios.md)) added or changed in `ios/UrBudget/Localizable.xcstrings`.

**No new or changed English keys.** The catalog was not edited.

| Key | Where | Note |
| --- | --- | --- |
| `Show more` | `SearchSheet.groupSection`, the expanded group's next 50 rows | Already in the catalog (search's fallback label for "Show all"), not yet translated. Now also shown under an expanded group while the engine says there are more rows. |
| `Show all %lld` | `SearchSheet.groupSection` | Unchanged key; its number now counts the best match when the engine took it from the group. |
| `See all %lld matching transactions` | `SearchSheet.groupSection` | Unchanged key; as above. |
| `Search UrBudget` | `SearchBarButton` on Welcome and on pages and Learn opened from search | Unchanged key (the magnifier's label), now on two more bars. |
| `Your budget can't be searched right now. Other results are shown.`, `No matches so far`, `Some of your budget couldn't be searched.` | `SearchSheet.sourceNotices`, `noMatches` | Unchanged keys; no longer shown with no budget open, where there's no budget to search. |
| `A newer version of UrBudget saved this view. Update UrBudget on this device to open it.` | `SavedViewsAlerts.words(.newer)` | Unchanged key; now also for a schema 2 view whose query has fields a later build added (it said `It has a filter this version of UrBudget can’t use.` before). |

Translations for these keys come with the other Search strings (expected failure until then: `ios/scripts/check-translations.mjs`).
