// Same aggregate response as the Admin usage panel, reachable directly through
// the existing Cloudflare Access application when the site deploys independently.
import { html } from "hono/html";
import type { insights } from "./reporting";
type Report = Awaited<ReturnType<typeof insights>>;
type Columns = Record<string, string>;

function table(rows: Record<string, unknown>[], columns: Columns) {
  if (!rows.length)
    return html`<p class="empty">
      No group reached the reporting threshold in this period.
    </p>`;
  return html`<div class="scroll">
    <table>
      <thead>
        <tr>
          ${Object.values(columns).map((label) => html`<th scope="col">${label}</th>`)}
        </tr>
      </thead>
      <tbody>
        ${rows.map(
          (row) =>
            html`<tr>
              ${Object.keys(columns).map((key) => {
                const v = row[key];
                return html`<td>
                  ${v == null ? "—" : typeof v === "number" ? v.toLocaleString("en-US") : String(v)}
                </td>`;
              })}
            </tr>`,
        )}
      </tbody>
    </table>
  </div>`;
}

export function reportingPage(
  data: Report,
  collecting: boolean,
  uploading: boolean,
  nonce: string,
) {
  return html`<!doctype html>
    <html lang="en">
      <head>
        <meta charset="utf-8" />
        <meta name="viewport" content="width=device-width,initial-scale=1" />
        <title>Optional reports · UrBudget Admin</title>
        <style nonce="${nonce}">
          :root {
            color-scheme: light dark;
            font:
              16px/1.55 system-ui,
              sans-serif;
          }
          body {
            max-width: 68rem;
            margin: 3rem auto;
            padding: 0 1.3rem;
          }
          a {
            color: inherit;
          }
          h1 {
            margin: 0.4rem 0;
          }
          h2 {
            font-size: 1.22rem;
            margin: 2rem 0 0.25rem;
          }
          p {
            max-width: 80ch;
            margin: 0.5rem 0 1rem;
          }
          .state {
            display: flex;
            gap: 0.75rem;
            flex-wrap: wrap;
          }
          .state b {
            border-radius: 1.5rem;
            padding: 0.4rem 0.85rem;
            background: light-dark(#e9eafc, #303357);
          }
          .scroll {
            overflow: auto;
          }
          table {
            width: 100%;
            font-variant-numeric: tabular-nums;
            border-collapse: collapse;
          }
          th,
          td {
            text-align: left;
            padding: 0.55rem;
            white-space: nowrap;
            border-bottom: 1px solid #8886;
          }
          .empty {
            opacity: 0.76;
            border-left: 3px solid #8886;
            padding-left: 0.8rem;
          }
        </style>
      </head>
      <body>
        <main>
          <a href="/admin/">UrBudget Admin</a>
          <h1>Optional reports</h1>
          <div class="state">
            <b>Collection ${collecting ? "enabled" : "paused"}</b
            ><b>Uploads ${uploading ? "enabled" : "paused"}</b>
          </div>
          <p>
            ${data.start} – ${data.end} UTC · Two full weeks with seven days for
            delivery. Participation is optional. A dash means the count is
            unavailable or below ten.
          </p>
          <h2>Participation and checkout</h2>
          <p>
            One participating copy per reporting ID each week. Checkout starts
            count only after an offer on the same day or earlier that week.
          </p>
          ${table(data.coverage, { week: "Week", copies: "Copies", reports: "Daily reports", offers: "Offer shown", checkouts: "Checkout started" })}
          <h2>First budget and day-seven return</h2>
          <p>
            ${data.cohortStart} – ${data.cohortEnd} UTC · Activation means
            creation followed by a manual save or an import within seven days.
            The paths can overlap.
          </p>
          ${table(data.activation, { week: "Start week", starters: "Started", made: "Created", manual: "Manual", imported: "Import", activated: "Activated", returned: "Day 7" })}
          <h2>Feature use and returns</h2>
          <p>
            At least ten reporting IDs per row. Repeat means use on two or more
            days. Resetting a reporting ID can count a copy twice.
          </p>
          ${table(data.product, { week: "Week", platform: "Platform", channel: "Channel", version: "Version", metric: "Measure", copies: "Copies", repeatCopies: "Repeat", operations: "Count" })}
          <h2>Technical diagnostics</h2>
          <p>
            Across all platforms. Each row represents at least ten daily
            summaries. Time ranges for reads and saves are under 100 ms, 100–499
            ms and 500 ms or more.
          </p>
          ${table(data.health, { week: "Week", metric: "Measure", operations: "Count" })}
        </main>
      </body>
    </html>`;
}
