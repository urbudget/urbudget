# Notes for Claude

## Requests: what people ask for, and problems they find

UrBudget keeps one list of feature requests and problems, with who asked for each, in the
production database. The admin page shows it (urbudget.app/admin/ → Requests), and you keep the
same list from `web/` (after `npx wrangler login`):

```
npm run requests -- list
npm run requests -- show 3
```

- **When feedback comes in** (an email to support@, a store review, something the user found
  themselves), search before adding: `npm run requests -- list --view all --q "a few words"`.
  If it's there, add the person to it with `ask <id>`; if not, `add` it with them as its first
  ask. One request per idea: an email asking for two things makes two.
  - The title says what the person wants, in plain words ("Pick a due day for monthly
    targets"), not how to build it. `--kind problem` for something broken, `feature` otherwise.
  - `--source email|app_store|google_play|us|other`; `us` is what the user found themselves.
  - `--words` keeps what they wrote, as they wrote it. `--contact` is their email, only when they
    wrote in, so they can be told when it ships. `--version` comes from the email's subject
    ("UrBudget feedback (iOS 1.0.8)" → `--version "iOS 1.0.8"`). `--asked` is the date they wrote.
- **When work starts or ships:** `set <id> --status planned` or `building`, with the PR link in
  `--details`. Once it's in a published release, `set <id> --status shipped --shipped-in "iOS
  1.0.9"`; `show <id>` then lists who to tell. After the user has replied to someone,
  `told <id> <ask id>`.
- Name the request in commit messages and PR descriptions ("Request 3").
- It changes production: say what you added or changed. Requesters' emails and words are
  private: never put them in the repository, an issue, a PR, a commit or a memory file.
- `--json` prints JSON, and `--local` uses `npm run dev`'s database. The top of
  `web/scripts/requests.mjs` lists every option.
