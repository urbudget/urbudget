# The budget in other AI apps: connectors for ChatGPT, Gemini and Claude, and MCP on computers

**Status:** exploration of 1 December 2026. Nothing is built. Section 1 was checked against the
code and a debug build. What the AI apps and phone systems accept was read from their own
documentation that day (links in sections 2, 5 and 8); it changes month to month, so check it
again before building.
**Question:** should people be able to ask ChatGPT, Gemini or Claude about their budget, on a
phone as well as a computer, and how, without giving up "urbudget.app can't read it"?

## 1. What there is today

There are two directions, and UrBudget already does a little of each.

**UrBudget calls the model** (the assistant, on all three apps). The person picks ChatGPT (their
plan, through Sign in with ChatGPT), an OpenAI key, an Anthropic key or a model on their own
network (`assistant/llm.rs`). The assistant reads through tools and changes nothing itself: every
change is a card the person applies or discards ([assistant-review.md](../plans/assistant-review.md)).

**Another app calls UrBudget** (computers only). `urbudget --mcp` (`assistant/mcp.rs`, started from
`desktop/src-tauri/src/main.rs`) is a stdio MCP server with nine read tools: `get_month`,
`find_transactions`, `payee_history`, `get_report`, `get_forecast`, `get_setup`, `get_holdings`,
`get_investments_report` and `project_loan` (assistant-review.md still says seven). It opens the
budget that's current in the app, as last saved, on every call, and never writes. Settings ›
Assistant shows a Claude Desktop config snippet to paste. Run against today's debug build it
answers `initialize` and `tools/list` as it should.

What it doesn't do yet:

- **Only the current budget.** `Budgets::peek` returns the one open in the app; there's no way to
  ask about another.
- **Probably broken in the Microsoft Store build** (not checked on Windows). The snippet's command is
  `current_exe()`, which for the MSIX install is a path under `WindowsApps` that carries the
  version and changes with every update. And a process started by that path runs without the
  package's identity, so its `%APPDATA%` is the real one, while the packaged app's writes there
  are redirected into the package's own folder: `--mcp` would find no budget. The manifest
  (`desktop/msix/AppxManifest.xml`) has no app execution alias that would fix both.
- **Setup is a JSON file edited by hand**, and only Claude Desktop is named.
- **No changes**, not even as proposals for review.
- `initialize` repeats whatever protocol version the client asks for, including ones it doesn't
  know. Harmless with today's clients; it should answer with one it supports.

On the phones: the iPhone app has one App Shortcut, Add a transaction (`ios/UrBudget/App/AppActions.swift`),
for Siri, Spotlight and the Action button. Android has nothing an assistant can call. Neither
phone can run the `--mcp` server, because only an app on a computer can start it
([archive](tauri-phone-apps-2026-10.md)).

## 2. What the AI apps accept (1 December 2026)

| | Local server on a computer (stdio) | Remote server (HTTPS), added by the person | Listed for everyone | On iPhone and Android |
|---|---|---|---|---|
| **Claude** | Claude Desktop: config file, or a `.mcpb` bundle opened by double-click. The directory no longer takes `.mcpb` listings; local servers are listed only inside plugins, which work in Claude Code and Cowork, not chat | Every plan, Free included (one custom connector on Free). Added on web or desktop; adding on mobile is in beta | Connectors Directory: remote servers only, every tool marked read-only or destructive, privacy policy, automated scan, some get a human "Verified" review | A connector added anywhere works in the phone apps. MCP Apps (cards in the chat) render on iOS and Android |
| **ChatGPT** | Desktop app, through the Codex config (`~/.codex/config.toml`). One open issue says local servers reach only Codex threads, not chat. Listing a local one ("desktop-only plugin") is for allowlisted partners | Web only. Read and write on Business and Enterprise; read-only on Pro; Plus, Go and Free not listed. A "Secure MCP Tunnel" can reach a private server | Plugin Directory (renamed from App Directory, July 2026): verified developer, domain check, demo account, test cases, video, privacy policy. Must work on desktop and mobile | Published plugins work on mobile. Whether a custom server added on web then works on the phone isn't documented |
| **Gemini** | Not in the Gemini app. Antigravity CLI (which replaced Gemini CLI for consumers in June 2026) runs stdio servers | Gemini web only, then usable on the phones too. US, 18+, personal account, English. Write actions always confirmed | Connected Apps Platform, preview since 28 October 2026, by interest form: a cloud MCP server, or "Android MCP" (AppFunctions, below) | Yes, for both routes |

What they share:

- **The phone apps only call servers on the internet.** The call comes from OpenAI's, Anthropic's
  or Google's cloud to a public HTTPS address. None of them can reach an app on the phone it runs
  on (Gemini's Android MCP is the exception, section 5).
- **Sign-in is OAuth 2.1 with PKCE.** Claude and ChatGPT accept client ID metadata documents (the
  spec's preferred way since 2025-11-25) or dynamic client registration; Gemini needs dynamic
  registration or a client registered by hand ("CIMD alone is not sufficient"). Claude and ChatGPT
  also accept servers without sign-in, which a budget can't use.
- **Directory rules all allow reading a budget.** All three forbid moving money; Anthropic and Google
  ask for the least data needed and no profiling from conversations; OpenAI also forbids collecting
  account credentials. Nothing bans a budgeting app.
- **The protocol moved on.** The current spec is 2026-07-28: stateless, no `initialize` handshake,
  version and capabilities in each request's `_meta`, and a new `server/discover`. `--mcp` speaks
  the 2025 versions. Whether every current client still falls back to the 2025 handshake wasn't
  checked.

Two things that change the case for a connector:

- **ChatGPT now does personal finance itself.** Its Finances feature (Plaid, US only) reached Plus
  and Pro in June 2026 and Free and Go in October. A US user who wants ChatGPT to see their
  spending already has a way that needs no UrBudget.
- **Only Claude lets anyone connect an unlisted server**, on any plan (one on Free) and in any
  country, and use it on the phone. ChatGPT limits custom servers to paid plans (read-only below
  Business), and Gemini to US personal accounts in English. Reaching most ChatGPT and Gemini users
  means a directory listing, with its review.

Sources: Claude [connectors](https://support.claude.com/en/articles/11176164),
[authentication](https://claude.com/docs/connectors/building/authentication),
[submission](https://claude.com/docs/connectors/building/submission),
[directory policy](https://support.claude.com/en/articles/13145358),
[MCPB](https://claude.com/docs/connectors/building/mcpb),
[MCP Apps](https://support.claude.com/en/articles/13454812); ChatGPT
[custom servers](https://help.openai.com/en/articles/12584461),
[auth](https://developers.openai.com/apps-sdk/build/auth),
[submission](https://developers.openai.com/apps-sdk/deploy/submission),
[guidelines](https://developers.openai.com/apps-sdk/app-submission-guidelines),
[desktop-only plugins](https://developers.openai.com/plugins/deploy/desktop-only),
[Finances](https://openai.com/index/personal-finance-chatgpt); Gemini
[custom apps](https://support.google.com/gemini/answer/17209137),
[Connected Apps](https://developers.google.com/connected-apps/mcp),
[OAuth](https://developers.google.com/connected-apps/mcp/oauth),
[policy](https://developers.google.com/connected-apps/connected-apps-policy); MCP
[2026-07-28 spec](https://modelcontextprotocol.io/specification/versioning),
[authorization](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization).
Not confirmed from a primary source: ChatGPT Plus's access, ChatGPT's mobile use of a server added
on web, and whether ChatGPT desktop's local servers reach ordinary chats.

## 3. The catch: a phone's AI app calls a server, and ours can't read the budget

A connector in the ChatGPT, Claude or Gemini phone app is an address on the internet that their
cloud calls. The budget is only on the person's devices; urbudget.app holds sealed snapshots it
can't open. So something reachable from the internet has to be able to read the budget at the
moment the AI app asks. Whatever answers, the answer goes to OpenAI, Anthropic or Google in plain
text (that's the point of asking). What's in question is what urbudget.app can see, and when.

The options below differ in exactly that, and in whether a device has to be on.

## 4. Ways to answer from the internet

### A. Relay to one of the person's devices

`urbudget.app/mcp` takes the AI app's call and passes it to a device of theirs that is online,
which runs the tool on its own copy and answers. The relay stores nothing, but it sees each
question and answer go by: TLS ends at Cloudflare, and the AI app's cloud must get plain JSON.

- **Computers:** works while UrBudget is open, or a small helper keeps a connection open. The
  desktop already has everything else (`mcp::handle`).
- **Android:** a high-priority FCM message can wake the app to answer in a few seconds. Doze and
  some makers' battery rules make that unreliable.
- **iPhone:** can't be relied on. No sockets in the background, and background pushes are
  throttled.

So in practice it means "works while your computer is on", which doesn't help the people who ask
for this on a phone. OpenAI's Secure MCP Tunnel looks like the same idea, run by OpenAI for
ChatGPT alone (not looked into).

### B. A copy for the connector, opened only when the AI app asks

The person connects, say, Claude. Claude's sign-in sends them to `urbudget.app`, which shows a code;
they approve it in UrBudget on a device that syncs, the way a new device is approved today
([sync device approval](../plans/2026-11-24-sync-device-approval.md)), and choose what Claude may see: which
budget, how many months back, memos or not, accounts left out.

- That device makes a **connector key**, separate from the account key, and uploads a copy of the
  budget sealed with it. Sync already uploads the budget as one JSON snapshot (`cloud/v2.rs`,
  `seal`), so the copy is the same snapshot, trimmed to what was chosen and sealed again.
- The connector key is also left sealed with the account key, so every device that syncs can
  refresh the copy after its own upload. The server can't open that one.
- The server receives the connector key once, at approval, and from then on keeps it only
  wrapped with Claude's tokens: it stores a hash of each token and the key wrapped with it, and
  rewraps it when a token is refreshed. When Claude calls with a token, the Worker unwraps the key,
  opens the copy in memory, runs the read tool and answers. Without a token in hand there's nothing
  it can open.
- Disconnecting (in UrBudget or in Claude) deletes the copy and the wrapped keys.

What it costs:

- **The promise changes, a little.** "urbudget.app can't read your budget" becomes "can't, except
  for the copy you connect to an AI app, which it opens only when that app asks, and keeps no key
  for". That has to be said where the person connects, in the privacy policy, and in the README.
- **The read tools have to run in the Worker.** They work on the in-memory `Budget`, not SQLite,
  but they live in `urbudget-services` beside `reqwest`, `tokio`, `rusqlite` and the proposal and
  workbook code. They'd move into a crate that builds for WebAssembly. Worth a spike first:
  Worker CPU limits against a large budget's `find_transactions`.
- **An OAuth 2.1 server on the Worker:** protected resource metadata, authorization with PKCE,
  client ID metadata documents and dynamic registration (Gemini needs the latter), token rotation.
  Sign-in today is email codes, which the approval-by-code step can stand in for.
- **It needs an account and an upload**, so it fits with Sync ($3 a month): someone who doesn't
  sync has no copy on the server.
- **It's fresh as of the last sync.** Fine for "how's the month going"; not for a transaction
  entered a minute ago on a device that hasn't synced.

### C. A copy the server can always read

Simplest to build, and it ends the promise. Not considered further.

## 5. On the phone itself, with no server

Both phone systems now let their own assistant call an app on the device. The app answers on the
phone, the assistant's model (Apple's, or Google's) gets the answer, and urbudget.app isn't
involved, so the promise stands as it is. Neither reaches the ChatGPT or Claude apps.

### iPhone: App Intents for Siri

- **Siri AI**, announced for iOS 27, opened a developer preview in the 27.3 betas on 3 November
  2026. "Any app" can bring content and actions to it through App Intents, and it can find "any
  entity in the Spotlight semantic index, not just the ones that fit an existing schema". App Store
  submission opens "in the spring". It needs an iPhone 15 Pro or later, isn't in the EU at first,
  and runs on device or on Apple's Private Cloud Compute
  ([Apple](https://developer.apple.com/news/?id=gdk2umrf)).
- There's **no finance schema** (Apple's domains are mail, calendar, notes, photos and the like). In
  June Apple said a schema was needed; November's preview relaxed that for entities. For actions
  without a schema it's unclear.
- **Apple has no MCP for apps.** Code for it turned up in the 26.1 betas in 2025, but Apple has
  shipped MCP only in Xcode and, on macOS 27, in Keynote, Pages and Numbers.
- **What UrBudget would add:** entities for categories, accounts and payees, each with what's
  available, assigned and spent, indexed for Spotlight (`IndexedEntity`, iOS 18); intents for
  "how much is left in Groceries", "how's this month going" and "what did I spend at Costco"; and
  the existing Add a transaction taking a category and account. Each intent calls the same Rust
  tools the assistant does, through `urbudget-ios`. The app targets iOS 17, so the newer pieces
  are gated by version.
- **Useful before spring:** the same intents work in Shortcuts today, where the Use Model action
  (iOS 27) can pass their output to Apple's model or to ChatGPT.
- **One thing to decide:** indexing amounts puts them in Spotlight search on the phone. That should
  be a setting, off until turned on.

### Android: AppFunctions for Gemini

- **AppFunctions** (`androidx.appfunctions` 1.0.0, stable since 18 November 2026) let an app expose
  functions that "behave like on-device MCP servers". Android 16 and later only, and only a
  system assistant may call them: today that means Gemini
  ([Android](https://developer.android.com/ai/appfunctions)).
- **Gemini reaches them through the Connected Apps Platform** preview: apply, register the app in
  Google Connected Console against its Play listing, test with named Gmail testers, and Google
  reviews it with a production Play release. People then call it with "@UrBudget" in Gemini on
  Android, in the Play listing's countries
  ([Android](https://developer.android.com/ai/appfunctions/create-manage-connected-apps)).
- So it waits on UrBudget's **Play production release** (Android is in a closed test today) and an
  accepted application. No third-party app is publicly confirmed live in Gemini this way yet.
- **What UrBudget would add:** the same reads as on the iPhone, as Kotlin functions that call the
  Rust tools through `urbudget-android`, plus Add a transaction as a proposal for review.

### Or bring the model into UrBudget

UrBudget already works this way round. Someone who wants "ChatGPT with my budget" on a phone can
have it today: the assistant signs in with their ChatGPT plan, and it can propose changes, which
no connector does as well. Gemini isn't one of its services. Adding it, with a key from Google,
would answer "can I use Gemini" on all three apps without touching the promise. Gemini's current
API terms weren't researched for this.

## 6. Changes asked for in another AI app

The assistant's rule should hold here too: nothing changes the budget until the person applies it in
UrBudget. So a connector's change tools would make proposals, not changes:

- An AI app's `propose_transactions` (or any `propose_*`) lands in UrBudget as the same card the
  assistant makes, marked with where it came from ("From Claude"), and is applied through the same
  `proposals::recheck`. That needs a new place for cards that arrive outside a conversation: an
  inbox, like the bank-text review on Android.
- On a computer, or through relay A, the card goes straight to the running app.
- Through B the server can't touch the budget. It seals the proposal with the connector key, which
  every syncing device has, and the next sync brings it in. (The server saw it in plain text as it
  arrived from the AI app; sealing only keeps it unreadable while it waits.)
- For the directories, these tools aren't destructive: they change nothing until applied
  (`readOnlyHint: false`, `destructiveHint: false`).
- The use that earns it on a phone: "add a $14 lunch at Chipotle to Dining Out", said to Claude
  or ChatGPT in voice mode, waiting in UrBudget for a tap. MCP Apps could show the card in the chat
  as well, but applying would still happen in UrBudget.

## 7. Computers

The desktop server works and reaches the most capable local clients. What would make it better,
smallest first:

1. **Make it work from the Microsoft Store build** (section 1). Add an app execution alias
   (`urbudget`) to the MSIX manifest, so the command is the same after every update and runs with
   the package's identity, which also points `%APPDATA%` at the packaged app's data. Check it on
   the Windows PC, with Claude Desktop, before and after.
2. **Speak the 2026-07-28 protocol** as well: answer `server/discover`, take version and
   capabilities from each request's `_meta`, and answer `initialize` with a version it supports.
3. **Any budget, not just the open one:** a `list_budgets` tool and an optional `budget` argument.
4. **One-click setup instead of a JSON file.** "Add to Claude Desktop" writes its config entry (after
   asking); the snippet stays for Cursor, VS Code, LM Studio, Goose and ChatGPT's desktop app (whose
   Codex config is TOML). A `.mcpb` bundle is the other route to Claude Desktop; its directory no
   longer lists them, so it would be a download from urbudget.app, not a listing.
5. **Windows' agent registry:** the MSIX manifest can declare the server
   (`com.microsoft.windows.ai.mcpServer`, with an MCPB `manifest.json` in the package and the
   execution alias from step 1) and Windows registers it on install. Still prerelease, and
   its users today are Windows Settings and GitHub Copilot in Visual Studio and VS Code, so cheap
   but of little use yet. macOS has nothing like it.
6. **Proposals into the running app** (section 6), once the inbox exists.

## 8. What others have done

| | What | Where it runs | Read or write |
|---|---|---|---|
| **YNAB** | Official, 19 Nov 2026, for Claude and ChatGPT; directory listings "coming soon" | Remote (`api.ynab.com/mcp`) | Person chooses read-only or read and write |
| **Monarch** | Official, relaunched Oct 2026; "approved AI apps" only | Remote | Read, or read and write |
| **PocketSmith** | Official, Apr 2026; listed in Claude's and ChatGPT's directories | Remote, OAuth | Two endpoints: full (66 tools) and read-only (40); deletes need approval |
| **Lunch Money** | Community servers only; the company says it "will never share your data with AI systems" | Local | Varies |
| **Actual Budget, Firefly III, Copilot Money** | Community servers only | Local | Mostly read |
| **ChatGPT Finances, Claude Personal Finance** | The AI apps' own, through Plaid, US only; Claude's is a beta (5 Nov 2026) for paid plans | Their cloud | Read only |

Every official one is a cloud service whose server already reads the data, so a remote connector
cost them little. The local-first apps have only what their communities built. The YNAB launch
matters for UrBudget most: "works with Claude and ChatGPT" is now on the list someone switching
from YNAB may check.

Sources: [YNAB](https://www.ynab.com/whats-new/connect-ynab-to-chatgpt-claude),
[Monarch](https://www.monarch.com/blog/monarch-mcp),
[PocketSmith](https://developers.pocketsmith.com/docs/pocketsmith-mcp-server),
[Lunch Money](https://lunchmoney.app/blog/2025-10-09-community-newsletter),
[ChatGPT Finances](https://help.openai.com/en/articles/20001222-finances-in-chatgpt),
[Claude Personal Finance](https://support.claude.com/en/articles/18185620-use-personal-finance-in-claude).

## 9. Risks

- **Untrusted text reaching an AI that can send things.** Payee names, memos, imported statements
  and (on Android) bank texts are written by others. In UrBudget's assistant the model can only
  read and propose. In ChatGPT or Claude it may also browse, email or use other connectors, and a
  memo crafted as an instruction could ask it to send the budget somewhere. Connectors should
  leave memos out unless the person turns them on, never offer bank texts (as `--mcp` already
  doesn't), stay read-only or proposal-only, and say in their tool descriptions that what they
  return is data.
- **The promise is in many places.** The README, the privacy policy, the website, the App Store's
  privacy details and Play's data safety form all say the server can't read the budget. Option B
  changes each of them: a connected copy is financial data the developer holds.
- **iPhone wording.** Settings for any of this on the iPhone can name ChatGPT, Claude and Gemini
  (the app already names ChatGPT), but must not name other platforms: say "on a computer", never
  Windows, Mac or Android (the 1.0.3 rejection under 2.3.10).
- **Keeping up.** The MCP spec changed twice in 2026, ChatGPT renamed its directory, Claude stopped
  listing `.mcpb` bundles, and Gemini's program is a preview. A server on the internet with three
  directory listings is ongoing work. On-device intents change less often.
- **What the person can see.** With B, UrBudget should list each connected AI app, what it may see
  and when it last read, with Disconnect, as it does for devices.
- **Writing another app's config file** (section 7) is what malware does too. Write only UrBudget's
  own entry, and only after the person clicks.

## 10. Recommendation

In this order, each worth doing without the next:

1. **Computers (small).** The Store-build fix, the 2026-07-28 protocol, any budget, and "Add to
   Claude Desktop" (section 7). It repairs what's shipped and reaches Claude Desktop, ChatGPT's
   desktop app (in Codex at least), Cursor, VS Code and LM Studio.
2. **iPhone App Intents (medium).** Read intents and entities for categories, accounts and payees,
   and a richer Add a transaction. Useful in Shortcuts now, and ready for Siri AI when App Store
   submission opens in the spring. The promise doesn't change.
3. **Android AppFunctions for Gemini (medium, gated).** Apply to the Connected Apps preview now
   (access opens in phases); build when the Play production release is near.
4. **A remote connector, option B (large), only by decision.** It's the only way into the ChatGPT
   and Claude phone apps, and YNAB now has one. But it bends the promise, needs an OAuth server
   and the tools in WebAssembly, and makes three directory reviews. If it goes ahead: first a spike
   (the read tools in a Worker against a large budget), then Claude alone, which any plan can add by
   URL with no listing, read-only, for Sync subscribers. ChatGPT's and Gemini's directories after
   that, and proposals (section 6) last.

Not recommended: relay A (it needs a computer that's on, which is no help on a phone) and a copy
the server can always read (C).

Open questions for that decision:

- Is "opened only when your AI app asks; no key kept" a promise UrBudget is willing to make, next
  to "can't read it"?
- Is the connector part of Sync, or free with an account?
- Is there demand beyond YNAB's launch? A post asking the people who switched would say.
