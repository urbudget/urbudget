# Android bank messages in 1.2.0

## What changes for a person importing texts

1. Choose the bank senders to collect. Android asks for SMS permission separately from permission to send anything to an assistant. The reader accepts SMS and text-only MMS. RCS stays outside this import.
2. Choose **On this phone** to prepare transactions without an assistant. **AI-assisted (recommended)** adds help for unfamiliar formats and uncertain readings. The app asks for consent before sending to the chosen assistant. Switching to phone-only mode cancels the current reading and revokes the saved permission for assistant access to bank texts. It cannot recall a request already sent.
3. Check the proposed amounts, accounts, matches and categories. An unreadable message stays available with its original text. A foreign price without a supported conversion waits for the amount in the budget currency. A person decides what gets added.
4. Correcting an unfamiliar expense or income can teach a format. The example must have one clear price and a literal payee, and its replay must match the correction. The format belongs to this budget and sender. A later factual correction removes the taught format. Explicit merchant names and categories keep their separate correction history.
5. If the assistant fails while preparing new messages, the phone prepares the rest. A failed second reading leaves the existing draft intact. Background reading still requires the user's setting and SMS permission.

## Architecture and review

* The shared Rust reader in `sms_local.rs` routes both paths. It recognizes supported English and Arabic alert layouts, runs stored templates and uses the existing payee and category history. The device endpoint accepts messages and local context only. It receives no assistant settings, credentials, user note or network client.
* The assisted path keeps settled readings and detected verification codes out of its analysis prompt. A requested second reading with a note can reopen money items. Provider consent still covers context such as accounts, categories and payee history. A separate explicit assistant chat search has its own prompt and history. The code filter cannot guarantee that every possible bank's security message will be recognized.
* Known headings, pending status and labelled amounts constrain model proposals and existing templates. A conflicting proposal becomes an unresolved item with its original source IDs. Rejected examples cannot create new templates. The same repeat-alert handling applies to both paths within each batch.
* Source identity, import matching, the ledger and sync protocol are unchanged. None of the new settings or learned patterns requires a server rollout. Other platforms see accepted transactions through their ordinary budget interfaces. They do not gain Android inbox access.
* Existing version 2 consent is reused only for the same provider, model and applicable endpoint. An older self-hosted consent missing the server address needs renewed consent. The native service also checks the destination against the credentials it actually acquired. On-device mode uses a value older builds cannot interpret as a valid assistant grant.

## Recovery boundaries

The existing inbox database and review format remain readable. An ordinary draft is written to a private temporary file, flushed and atomically renamed over the previous file. For partial completion the app stages the remaining review, then commits acknowledgements and a publication marker in the same SQLite transaction. A shared lock covers draft readers, cleanup, sender changes and publication.

| Interruption | Next read |
| --- | --- |
| Before the acknowledgement transaction commits | Retain the previous draft and ignore uncommitted staging. |
| After commit and before rename | Publish the staged remainder. |
| After rename and before clearing the marker | Keep the current file and remove the marker. |
| After confirming all items | Complete any pending draft removal. |
| Ledger saved before inbox acknowledgement | Existing stable source IDs and matching protect a retry. |
| Replacement reading interrupted | Keep the prior draft through the last batch. |

The emulator tests construct interrupted states and also exercise a real partial completion. They do not simulate storage hardware failure. The inbox and budget still use separate durable stores.

## Qualification limits

The offline comparison covered one bank's messages and a local model using masked layouts. It checks extraction and routing. It cannot establish reconciliation, category accuracy, coverage for unrelated banks, or performance of a specific provider. Both paths remain review-first. Before extending automation, repeat with independently labelled transfers, reversals, holds, foreign amounts and multiple senders. Keep identifiable messages and personal test results outside the source tree.
