// /admin/: accounts and the numbers behind UrBudget. Cloudflare Access signs the admin in before
// this page loads, and the API checks again on every call. Values from the server (emails, notes,
// sources) are untrusted, so every one goes into the page as text, never as HTML.

import { api, ApiError } from "/assets/api.js";
import { copyText, formatBytes, setStatus } from "/assets/site.js";

const $ = (id) => document.getElementById(id);

/* ---------- Building the page ---------- */

/** An element with attributes and children (strings become text nodes): h("td", { class: "num" }, 3) */
function h(tag, attrs = {}, ...children) {
  const el = document.createElement(tag);
  for (const [name, value] of Object.entries(attrs)) {
    if (value === null || value === undefined || value === false) continue;
    if (name.startsWith("on")) el.addEventListener(name.slice(2), value);
    else el.setAttribute(name === "className" ? "class" : name, value === true ? "" : String(value));
  }
  append(el, children);
  return el;
}
function append(el, children) {
  for (const child of children.flat(Infinity)) {
    if (child === null || child === undefined || child === false) continue;
    el.append(child instanceof Node ? child : document.createTextNode(String(child)));
  }
}
const SVG = "http://www.w3.org/2000/svg";
function s(tag, attrs = {}) {
  const el = document.createElementNS(SVG, tag);
  for (const [name, value] of Object.entries(attrs)) el.setAttribute(name, String(value));
  return el;
}

/** Fills a table body; `empty` is shown in one row when there's nothing. */
function fillTable(table, rows, empty) {
  const body = table.tBodies[0];
  const columns = table.tHead?.rows[0]?.cells.length || 1;
  body.replaceChildren(...(rows.length ? rows : [h("tr", { class: "empty" }, h("td", { colspan: columns }, empty))]));
}

/* ---------- Formatting ---------- */

const numberFormat = new Intl.NumberFormat("en-US");
const num = (n) => numberFormat.format(Number(n) || 0);
const compact = new Intl.NumberFormat("en-US", { notation: "compact", maximumFractionDigits: 1 });
const money = (cents) =>
  new Intl.NumberFormat("en-US", {
    style: "currency",
    currency: "USD",
    minimumFractionDigits: Math.round(cents) % 100 ? 2 : 0,
    maximumFractionDigits: 2,
  }).format((Number(cents) || 0) / 100);
const percent = (ratio) => `${(ratio * 100).toFixed(ratio > 0 && ratio < 0.1 ? 1 : 0)}%`;
const plural = (n, one, many = `${one}s`) => `${num(n)} ${n === 1 ? one : many}`;
const STORES = { polar: "Polar", google: "Google Play", apple: "App Store", comp: "given" };
/** "3 Polar, 1 App Store" from live subscriptions per store; empty when there are none. */
const storeCounts = (counts = {}) =>
  Object.entries(STORES)
    .filter(([key]) => counts[key])
    .map(([key, name]) => `${num(counts[key])} ${name}`)
    .join(", ");

const thisYear = new Date().getFullYear();
/** "Oct 17, 2:05 PM" (with the year when it isn't this one), in this computer's time zone. */
function when(iso) {
  if (!iso) return "";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleString("en-US", {
    month: "short",
    day: "numeric",
    ...(date.getFullYear() === thisYear ? {} : { year: "numeric" }),
    hour: "numeric",
    minute: "2-digit",
  });
}
/** "Oct 17, 2026" from a timestamp or a YYYY-MM-DD day (read as UTC). */
function dateOnly(iso) {
  if (!iso) return "";
  const date = new Date(iso.length === 10 ? `${iso}T00:00:00Z` : iso);
  return date.toLocaleDateString("en-US", { month: "short", day: "numeric", year: "numeric", timeZone: "UTC" });
}
/** "Oct 17" for a chart axis. */
const shortDay = (day) => new Date(`${day.slice(0, 10)}T00:00:00Z`).toLocaleDateString("en-US", { month: "short", day: "numeric", timeZone: "UTC" });
const sum = (values) => values.reduce((total, v) => total + (Number(v) || 0), 0);

function badge(text, kind = "") {
  return h("span", { class: `badge${kind ? ` badge-${kind}` : ""}` }, text);
}

/* ---------- Stat tiles ---------- */

/** "↑ 25% more than the 30 days before", or nothing when both periods had none. */
function trend([now, before], than = "the 30 days before") {
  if (!now && !before) return null;
  const title = `${num(now)} now, ${num(before)} in ${than}`;
  if (!before) return h("span", { class: "tile-trend is-up", title }, `New: none in ${than}`);
  if (now === before) return h("span", { class: "tile-trend", title }, `Same as ${than}`);
  const up = now > before;
  return h(
    "span",
    { class: `tile-trend is-${up ? "up" : "down"}`, title },
    h("span", { "aria-hidden": "true" }, up ? "↑ " : "↓ "),
    `${percent(Math.abs(now - before) / before)} ${up ? "more" : "fewer"} than ${than}`,
  );
}

/** Tiles of { label, value, sub?, trend?: [now, before], than?: what `before` was (the 30 days before) }. */
function tiles(container, items) {
  container.replaceChildren(
    ...items.map((item) =>
      h(
        "div",
        { class: "tile" },
        h("span", { class: "tile-label" }, item.label),
        h("span", { class: "tile-value" }, item.value),
        item.sub ? h("span", { class: "tile-sub" }, item.sub) : null,
        item.trend ? trend(item.trend, item.than) : null,
      ),
    ),
  );
}

/* ---------- Column chart ---------- */

// Each chart card redraws to its own width.
const resizer = new ResizeObserver((entries) => {
  for (const entry of entries) entry.target._draw?.();
});

/** A round step that splits 0..max into about three gridlines. Counts never step below 1. */
function niceStep(max) {
  const raw = max / 3;
  const power = 10 ** Math.floor(Math.log10(raw));
  const n = raw / power;
  return Math.max(1, (n <= 1 ? 1 : n <= 2 ? 2 : n <= 5 ? 5 : 10) * power);
}

/** A column for the top of a stack: 4px rounded data end, square at the baseline. */
function columnPath(x, y, width, height, round) {
  const r = round ? Math.min(4, width / 2, height) : 0;
  return `M${x},${y + height}V${y + r}Q${x},${y} ${x + r},${y}H${x + width - r}Q${x + width},${y} ${x + width},${y + r}V${y + height}Z`;
}

/**
 * Stacked columns over time, with a legend (two or more series), a hover/keyboard tooltip and a
 * table view. `labels` are the x positions' names (days, weeks or months); `tips` their long form.
 * `partial`: the last column is still counting (today, this week), so it's drawn faded and its
 * tooltip and table row say "so far": a short last column isn't a drop.
 */
function columnChart(card, { title, sub, labels, tips = labels, series, format = num, axis = (v) => compact.format(v), empty, partial = false }) {
  card.replaceChildren();
  if (partial) tips = [...tips.slice(0, -1), `${tips.at(-1)} (so far)`];
  const totals = series.map((one) => sum(one.values));
  const caption = h(
    "figcaption",
    { class: "chart-head" },
    h("div", {}, h("div", { class: "chart-title" }, title), sub ? h("div", { class: "chart-sub" }, sub) : null),
    series.length > 1
      ? h(
          "ul",
          { class: "legend", "aria-label": "Legend" },
          series.map((one, i) =>
            h("li", {}, h("span", { class: "swatch", style: `background:${one.color}` }), one.name, " ", h("b", {}, format(totals[i]))),
          ),
        )
      : null,
  );
  card.append(caption);

  const stacks = labels.map((_, i) => sum(series.map((one) => one.values[i])));
  const max = Math.max(0, ...stacks);
  if (max === 0) {
    card.append(h("p", { class: "chart-empty" }, empty || "Nothing in this period yet."));
    card._draw = null;
    return;
  }

  const host = h("div", { class: "chart-plot" });
  const tooltip = h("div", { class: "chart-tooltip", hidden: true, "aria-live": "polite" });
  card.append(host, tooltip, chartTable({ labels: tips, series, format }));

  const step = niceStep(max);
  const top = Math.ceil(max / step) * step;
  const ticks = Array.from({ length: Math.round(top / step) + 1 }, (_, i) => i * step);
  let active = -1;

  card._draw = () => {
    const W = Math.max(260, Math.floor(host.clientWidth));
    const H = 180;
    const m = { top: 8, right: 2, bottom: 22, left: Math.max(28, 8 + 7 * axis(top).length) };
    const pw = W - m.left - m.right;
    const ph = H - m.top - m.bottom;
    const n = labels.length;
    const slot = pw / n;
    const bar = Math.max(1, Math.min(24, slot - 2));
    const y = (v) => m.top + ph - (v / top) * ph;

    const root = s("svg", { class: "chart-svg", viewBox: `0 0 ${W} ${H}`, width: W, height: H, tabindex: 0, role: "img" });
    root.setAttribute("aria-label", `${title}. ${series.map((one, i) => `${one.name}: ${format(totals[i])}`).join(", ")}. Arrow keys step through the ${n} columns.`);
    for (const t of ticks) {
      root.append(s("line", { class: "grid", x1: m.left, x2: W - m.right, y1: Math.round(y(t)) + 0.5, y2: Math.round(y(t)) + 0.5 }));
      const label = s("text", { class: "tick", x: m.left - 6, y: y(t) + 4, "text-anchor": "end" });
      label.textContent = axis(t);
      root.append(label);
    }
    // About one x label per 80px, never cut off at the edges.
    const every = Math.max(1, Math.ceil(n / Math.max(2, Math.floor(pw / 80))));
    for (let i = n - 1; i >= 0; i -= every) {
      const cx = m.left + slot * (i + 0.5);
      const label = s("text", { class: "tick", x: cx, y: H - 6, "text-anchor": i === n - 1 ? "end" : "middle" });
      if (i === n - 1) label.setAttribute("x", W - m.right);
      label.textContent = labels[i];
      if (cx > m.left + 24 || i === n - 1) root.append(label);
    }

    const band = s("rect", { class: "hover-band", x: 0, y: m.top, width: slot, height: ph, rx: 3 });
    root.append(band);
    for (let i = 0; i < n; i++) {
      const x = m.left + slot * i + (slot - bar) / 2;
      let base = 0;
      const lastSeries = series.findLastIndex((one) => one.values[i] > 0);
      series.forEach((one, k) => {
        const value = one.values[i] || 0;
        if (value <= 0) return;
        const yTop = y(base + value);
        // A 2px surface gap between stacked segments.
        const gap = base > 0 ? 2 : 0;
        const height = Math.max(1, y(base) - yTop - gap);
        const column = { d: columnPath(x, yTop, bar, height, k === lastSeries), fill: one.color };
        root.append(s("path", partial && i === n - 1 ? { ...column, class: "is-partial" } : column));
        base += value;
      });
    }

    const show = (i) => {
      active = Math.max(0, Math.min(n - 1, i));
      band.setAttribute("x", m.left + slot * active);
      band.classList.add("is-on");
      tooltip.replaceChildren();
      append(tooltip, [
        h("div", { class: "tip-date" }, tips[active]),
        series.map((one) =>
          h("div", { class: "tip-row" }, h("span", { class: "tip-key", style: `background:${one.color}` }), h("b", {}, format(one.values[active] || 0)), one.name),
        ),
      ]);
      tooltip.hidden = false;
      const scale = root.getBoundingClientRect().width / W;
      const left = host.offsetLeft + (m.left + slot * (active + 0.5)) * scale;
      const width = tooltip.offsetWidth;
      tooltip.style.left = `${Math.max(4, Math.min(card.clientWidth - width - 4, left - width / 2))}px`;
      tooltip.style.top = `${Math.max(4, host.offsetTop - tooltip.offsetHeight + 8)}px`;
    };
    const hide = () => {
      band.classList.remove("is-on");
      tooltip.hidden = true;
    };
    root.addEventListener("pointermove", (event) => {
      const rect = root.getBoundingClientRect();
      const x = ((event.clientX - rect.left) / rect.width) * W;
      if (x < m.left) return hide();
      show(Math.floor((x - m.left) / slot));
    });
    root.addEventListener("pointerleave", hide);
    root.addEventListener("blur", hide);
    root.addEventListener("focus", () => show(active >= 0 ? active : n - 1));
    root.addEventListener("keydown", (event) => {
      const moves = { ArrowLeft: active - 1, ArrowRight: active + 1, Home: 0, End: n - 1 };
      if (event.key in moves) {
        event.preventDefault();
        show(moves[event.key]);
      } else if (event.key === "Escape") hide();
    });
    host.replaceChildren(root);
  };
  card._draw();
  resizer.observe(card);
}

/** The chart's numbers as a table: every period with anything in it, newest first. */
function chartTable({ labels, series, format }) {
  const rows = [];
  for (let i = labels.length - 1; i >= 0; i--) {
    const values = series.map((one) => one.values[i] || 0);
    if (values.some((v) => v)) rows.push(h("tr", {}, h("td", {}, labels[i]), values.map((v) => h("td", { class: "num" }, format(v)))));
  }
  return h(
    "details",
    { class: "chart-table" },
    h("summary", {}, "Show as a table"),
    h(
      "div",
      { class: "table-wrap" },
      h(
        "table",
        { class: "data-table" },
        h("thead", {}, h("tr", {}, h("th", { scope: "col" }, "Period"), series.map((one) => h("th", { scope: "col", class: "num" }, one.name)))),
        h("tbody", {}, rows),
      ),
    ),
    h("p", { class: "muted" }, "Periods that aren't listed had none."),
  );
}

/* ---------- Tabs ---------- */

const tabButtons = [...document.querySelectorAll('[role="tab"]')];
const tabName = (button) => button.id.replace("tab-", "");
const loaded = new Set();
const loaders = {};
let current = "overview";

async function run(name) {
  const panel = $(`panel-${name}`);
  panel.classList.add("is-loading");
  try {
    await loaders[name]();
    loaded.add(name);
    $("load-error").hidden = true;
  } catch (error) {
    const message =
      error instanceof ApiError && error.code === "not_admin"
        ? "Your Cloudflare Access sign-in isn't on the admin list (ADMIN_EMAILS), or it has expired. Reload the page to sign in again."
        : error.message || "That didn't load.";
    $("load-error").textContent = message;
    $("load-error").hidden = false;
  } finally {
    panel.classList.remove("is-loading");
  }
}

function select(name, { focus = false } = {}) {
  if (!loaders[name]) name = "overview";
  current = name;
  for (const button of tabButtons) {
    const on = tabName(button) === name;
    button.setAttribute("aria-selected", String(on));
    button.tabIndex = on ? 0 : -1;
    $(button.getAttribute("aria-controls")).hidden = !on;
    if (on && focus) button.focus();
  }
  if (location.hash.slice(1) !== name) history.replaceState(null, "", `#${name}`);
  if (!loaded.has(name)) run(name);
}

for (const button of tabButtons) button.addEventListener("click", () => select(tabName(button)));
document.querySelector('[role="tablist"]').addEventListener("keydown", (event) => {
  const index = tabButtons.findIndex((b) => b.getAttribute("aria-selected") === "true");
  const moves = { ArrowRight: index + 1, ArrowLeft: index - 1, Home: 0, End: tabButtons.length - 1 };
  if (!(event.key in moves)) return;
  event.preventDefault();
  select(tabName(tabButtons[(moves[event.key] + tabButtons.length) % tabButtons.length]), { focus: true });
});
$("refresh").addEventListener("click", () => run(current));

/* ---------- Overview ---------- */

function header(data) {
  $("who").textContent = `Signed in as ${data.admin}`;
  const env = $("environment");
  env.hidden = false;
  env.className = `badge ${data.environment === "production" ? "badge-success" : "badge-warn"}`;
  env.textContent = data.environment === "production" ? "Live payments" : "Sandbox payments";
}

function attention(text, kind, label, onclick) {
  return h(
    "div",
    { class: `notice notice-${kind}` },
    h("span", {}, text),
    label ? h("button", { class: "link-button", type: "button", onclick, style: "margin-left:auto" }, label) : null,
  );
}

const regionNames = new Intl.DisplayNames(["en"], { type: "region" });
const stars = (average) => `★ ${Number(average).toFixed(1)}`;

/**
 * The App Store's star ratings: every country's added up (the store shows each country's own), with
 * the countries that have any.
 */
function appStoreRatingsTile(r) {
  const a = r.appStore;
  const countries = a.countries.slice(0, 3).map((c) => `${regionNames.of(c.country) ?? c.country} ${stars(c.average)} (${num(c.count)})`);
  if (a.countries.length > 3) countries.push(`${num(a.countries.length - 3)} more`);
  const sub = a.count
    ? `${plural(a.count, "rating")} · ${countries.join(", ")}`
    : a.checked
      ? `None yet in ${num(a.checked)} of ${num(a.of)} countries`
      : "Not asked yet";
  return {
    label: "App Store ratings",
    value: a.count ? stars(a.average) : "—",
    sub: `${sub}${r.fetched?.error ? ` · Last check failed: ${r.fetched.error}` : ""}`,
  };
}

/**
 * Google Play's star ratings: the count from Play's page (every country's together), and the average
 * from Play Console's report, or else the one Play's page shows in the US. Play's page shows no
 * rating until Play has a few; its report has one from the first.
 */
function playRatingsTile(r) {
  const p = r.play;
  const sub = !p
    ? r.playFetched?.okAt ? "None yet" : "Not asked yet"
    : p.count
      ? `${plural(p.count, "rating")}, every country's${p.asOf ? "" : " · the average Play shows in the US"}`
      : p.average !== null
        ? "From Play Console: too few for Play to show yet"
        : "None yet";
  return {
    label: "Google Play ratings",
    value: p?.average != null ? stars(p.average) : "—",
    sub: `${sub}${r.playFetched?.error ? ` · Last check failed: ${r.playFetched.error}` : ""}`,
  };
}

loaders.overview = async () => {
  const o = await api("/admin/overview");
  header(o);
  const p = o.previous30;
  const u = o.usage;
  tiles($("overview-tiles"), [
    {
      label: "Downloads, 30 days",
      value: num(o.downloads.last30),
      sub: `${platformSplit(o.downloads, o.phones)}${notPeople(o.downloads.bots, o.downloads.team)}`,
      trend: [o.downloads.last30, p.downloads],
    },
    {
      label: "First opens, 30 days",
      value: num(u.opens30),
      sub: u.since
        ? `Desktop ${num(u.bySystem.opens30.desktop)}, including GitHub installs · Android ${num(u.bySystem.opens30.android)} · iOS ${num(u.bySystem.opens30.ios)}`
        : "None counted yet: copies count themselves from the next desktop release",
      trend: [u.opens30, p.opens],
    },
    {
      label: "In use last week",
      value: num(u.lastWeek),
      sub: `Desktop ${num(u.bySystem.lastWeek.desktop)} · Android ${num(u.bySystem.lastWeek.android)} · iOS ${num(u.bySystem.lastWeek.ios)} · ${num(u.thisWeek)} this week so far · ${num(u.yesterday)} yesterday`,
      trend: [u.lastWeek, u.weekBefore],
      than: "the week before",
    },
    {
      label: "Page views, 30 days",
      value: num(o.pageViews.last30),
      sub: `${num(o.pageViews.home)} of the home page`,
      trend: [o.pageViews.last30, p.pageViews],
    },
    {
      label: "Accounts",
      value: num(o.accounts.total),
      sub: `${num(o.accounts.last30)} new · ${num(o.accounts.activeDesktop)} used the app, last 30 days`,
      trend: [o.accounts.last30, p.accounts],
    },
    {
      label: "Sync subscribers",
      value: num(o.sync.subscribers),
      sub: [storeCounts(o.sync.byProvider), `${plural(o.sync.budgets, "budget")} · ${formatBytes(o.sync.bytes)} stored`]
        .filter(Boolean)
        .join(" · "),
    },
    {
      label: "Sync checkouts, 30 days",
      value: num(o.funnel.checkouts),
      sub: "Opened at Polar, paid or not",
      trend: [o.funnel.checkouts, p.checkouts],
    },
    playRatingsTile(o.ratings),
    appStoreRatingsTile(o.ratings),
  ]);

  const notes = [];
  if (o.environment !== "production") notes.push(attention("Payments are in Polar's sandbox: checkout takes test cards only.", "warn"));
  const problems = sum(Object.values(o.health.problems30));
  if (problems)
    notes.push(attention(`${plural(problems, "problem")} in the last 30 days, such as emails that didn't send.`, "warn", "Open Health", () => select("health")));
  const mail = o.health.emails;
  if (nearLimit(mail.today, mail.perDay) || nearLimit(mail.month, mail.perMonth))
    notes.push(
      attention(
        `${num(mail.today)} emails sent today and ${num(mail.month)} this month: Resend's free plan stops at ${num(mail.perDay)} a day and ${num(mail.perMonth)} a month, and sign-in codes stop with it.`,
        "warn",
        "Open Health",
        () => select("health"),
      ),
    );
  const cleanup = cleanupLate(o.health.lastCleanup, o.countingSince);
  if (cleanup) notes.push(attention(cleanup, "warn", "Open Health", () => select("health")));
  $("overview-attention").replaceChildren(...notes);

  funnel(o.funnel, o.countingSince, u.since);
  weeks(o.weeks, o.countingSince);

  const days = o.daily.days;
  const labels = days.map(shortDay);
  const tips = days.map(dateOnly);
  columnChart($("chart-downloads"), {
    partial: true,
    title: "Downloads per day",
    sub: downloadsChartSub(o.downloads.storeSource === "partner-center"),
    labels,
    tips,
    series: downloadSeries(o.daily),
    empty: "No downloads counted yet.",
  });
  columnChart($("chart-in-use"), {
    partial: true,
    title: "Copies in use per day",
    sub: "Last 90 days · copies of the app opened that day, as they count themselves",
    labels,
    tips,
    series: [{ name: "In use", values: o.daily.active, color: "var(--series-1)" }],
    empty: "No copies have counted themselves yet. Usage counts start with the next desktop release.",
  });
  columnChart($("chart-checkouts"), {
    partial: true,
    title: "Sync checkouts per day",
    sub: "Last 90 days · opened at Polar, paid or not",
    labels,
    tips,
    series: [{ name: "Checkouts", values: o.daily.checkouts, color: "var(--series-1)" }],
    empty: "No Sync checkouts opened yet.",
  });
  columnChart($("chart-signups"), {
    partial: true,
    title: "New accounts per day",
    sub: "Last 90 days",
    labels,
    tips,
    series: [{ name: "New accounts", values: o.daily.signups, color: "var(--series-1)" }],
  });
};

/* ---------- Downloads, every platform ---------- */

const PHONES = { android: "Android", ios: "iOS" };
const PHONE_STORES = { android: "Google Play", ios: "App Store" };

/**
 * Every platform's downloads per day, one series each: the site's installers, the phone stores'
 * first-time installs and the Microsoft Store. In the Usage charts' order and colors, so Android's
 * orange never stands beside iOS's yellow. Unfiltered GitHub activity has its own chart.
 */
function downloadSeries({ website, store, android, ios }) {
  return [
    { name: "urbudget.app", values: website, color: "var(--series-1)" },
    { name: "Google Play", values: android, color: "var(--series-2)" },
    { name: "Microsoft Store", values: store, color: "var(--series-3)" },
    { name: "App Store", values: ios, color: "var(--series-4)" },
  ];
}

/** What the downloads chart counts, under its title. */
function downloadsChartSub(partnerCenter) {
  const store = partnerCenter ? "the Microsoft Store's acquisitions" : "the Microsoft Store as clicks on the site's Store button";
  return `Last 90 days · GitHub left out · ${store} · the phone stores' first-time installs, a day (App Store) to a week (Google Play) late`;
}

/** A phone store's state in a few words: "Android 12", or why there's no number. */
function phoneState(platform, phone, count) {
  const name = PHONES[platform];
  if (!phone.configured) return `${name} not set up`;
  if (!phone.fetched) return `${name} waiting for its first report`;
  if (!phone.fetched.okAt) return `${name} not answering yet`;
  return `${name} ${num(count)}`;
}

/** "Computers 77 · Android 12 · iOS 31": a period's downloads by platform. */
function platformSplit(d, phones) {
  return `Computers ${num(d.desktop)} · ${phoneState("android", phones.android, d.android)} · ${phoneState("ios", phones.ios, d.ios)}`;
}

/** A week's downloads by channel, for the weekly table's tooltip. */
const weekSplit = (week) =>
  `urbudget.app ${num(week.website)} · Microsoft Store ${num(week.store)} · Google Play ${num(week.android)} · App Store ${num(week.ios)}`;

/** The steps from a visit to a Sync checkout, each with its share of the step before. */
function funnel(f, countingSince, usageSince) {
  const steps = [
    ["Page views", f.views],
    ["Downloads, every platform", f.downloads],
    ["First opens of the app", f.opens],
    ["Sync checkouts opened", f.checkouts],
  ];
  $("funnel").replaceChildren(
    ...steps.map(([label, n], i) => {
      const before = i ? steps[i - 1][1] : 0;
      // First opens include GitHub installs, which have no comparable user download count.
      const share = i !== 2 && before && n <= before ? `${percent(n / before)} of the step before` : "";
      return h("li", {}, h("span", { class: "funnel-value" }, num(n)), h("span", { class: "funnel-label" }, label), share ? h("span", { class: "funnel-share" }, share) : null);
    }),
  );
  const since =
    !countingSince || countingSince > daysAgo(29)
      ? ` Checkouts are counted from ${countingSince ? dateOnly(countingSince) : "this version of the Worker"} on.`
      : "";
  const opens = !usageSince || usageSince > daysAgo(29) ? ` First opens are counted from ${usageSince ? dateOnly(usageSince) : "the next desktop release"} on.` : "";
  $("funnel-note").textContent = `Last 30 days. Downloads exclude GitHub file activity; first opens include GitHub installs, so no download-to-open rate is shown. A step can outnumber the one before it: someone who found UrBudget in the Store, or a checkout from someone who downloaded earlier.${since}${opens}`;
}

/** YYYY-MM-DD for `n` days before today (UTC), as the API counts days. */
const daysAgo = (n) => new Date(Date.now() - n * 86_400_000).toISOString().slice(0, 10);

/** Whether emails sent are within 20% of one of Resend's limits. */
const nearLimit = (sent, limit) => sent >= limit * 0.8;

/** Why the daily clean-up looks stuck, or "" when it ran in the last two days (or nothing was counted yet). */
function cleanupLate(last, countingSince) {
  if (last) return last < daysAgo(2) ? `The daily clean-up last ran on ${dateOnly(last)}. Check the Worker's cron trigger.` : "";
  return countingSince && countingSince < daysAgo(2) ? `The daily clean-up hasn't run since counting began on ${dateOnly(countingSince)}. Check the Worker's cron trigger.` : "";
}

/** "hn 12, tool-loan 5, …": the most-used link tags. */
const tagList = (tags, top) => `${tags.slice(0, top).map((t) => `${t.tag} ${num(t.n)}`).join(", ")}${tags.length > top ? ", …" : ""}`;
/** "34 (hn 12, tool-loan 5)": a week's downloads with its top link tags. */
const withTags = (downloads, tags) => `${num(downloads)}${tags.length ? ` (${tagList(tags, 3)})` : ""}`;

/** The week's row for marketing/weekly-log.md: this page's columns filled, the rest blank. */
function weeklyLogRow(week) {
  const cells = [dateOnly(week.start), "", "", "", "", withTags(week.downloads, week.tags), "", "", ""];
  return `| ${cells.map((cell) => cell.replace(/\|/g, "\\|")).join(" | ")} |`.replace(/ {2,}/g, " ");
}

/** YYYY-MM-DD `n` days after a YYYY-MM-DD day. */
const addDays = (day, n) => new Date(Date.parse(`${day}T00:00:00Z`) + n * 86_400_000).toISOString().slice(0, 10);

/** The weeks, newest first. The first is this week so far, which isn't ready for the weekly log yet. */
function weeks(rows, countingSince) {
  const notCounted = () => h("span", { class: "muted", title: "Checkouts weren't counted yet" }, "—");
  fillTable(
    $("weeks-table"),
    rows.map((week, i) =>
      h(
        "tr",
        {},
        h("td", { class: "mono" }, shortDay(week.start), i === 0 ? h("span", { class: "muted" }, " so far") : null),
        h("td", { class: "num" }, num(week.views)),
        h("td", { class: "num", title: weekSplit(week) }, num(week.downloads)),
        h("td", { class: "detail" }, week.tags.length ? tagList(week.tags, 5) : h("span", { class: "muted" }, "None")),
        h("td", { class: "num" }, num(week.opens)),
        h("td", { class: "num" }, num(week.active)),
        h("td", { class: "num" }, countingSince && addDays(week.start, 6) >= countingSince ? num(week.checkouts) : notCounted()),
        h("td", { class: "num" }, num(week.accounts)),
        h(
          "td",
          {},
          i === 0
            ? null
            : h(
                "button",
                {
                  class: "btn btn-sm btn-ghost",
                  type: "button",
                  title: `Copy the week of ${dateOnly(week.start)} as a row for marketing/weekly-log.md`,
                  onclick: (event) => copyText(weeklyLogRow(week), event.currentTarget),
                },
                h("span", { "data-label": true }, "Copy"),
              ),
        ),
      ),
    ),
    "No weeks yet.",
  );
}

/* ---------- Requests ---------- */

// Features people asked for and problems they (or we) found. The list comes most-asked first;
// one opens in a dialog with its fields, Save, and who asked. scripts/requests.mjs changes the
// same tables for Claude and other tools.

const REQUEST_STATUS = { new: "New", planned: "Planned", building: "Building", shipped: "Shipped", declined: "Declined" };
const REQUEST_STATUS_KIND = { planned: "brand", building: "warn", shipped: "success" };
const REQUEST_KIND = { feature: "Feature", problem: "Problem" };
const REQUEST_VIEW = { open: "Open", shipped: "Shipped", declined: "Declined", all: "All" };
const PLATFORM_NAME = { desktop: "Desktop", android: "Android", ios: "iPhone", web: "Website" };
const ASK_SOURCE = { email: "Email", app_store: "App Store review", google_play: "Google Play review", us: "We found it", other: "Other" };
const requestState = { view: "open", kind: "", q: "" };

const platformNames = (list) => (list ? list.split(",").map((p) => PLATFORM_NAME[p] || p).join(", ") : "");
/** "Dec 6, 2026" in this computer's time zone: when someone asked is a moment, not a UTC day. */
const localDate = (iso) => (iso ? new Date(iso).toLocaleDateString("en-US", { month: "short", day: "numeric", year: "numeric" }) : "");
/** This computer's date, YYYY-MM-DD, for a date field. */
const localDay = () => new Date().toLocaleDateString("en-CA");

function setRequestView(view) {
  requestState.view = view;
  for (const button of $("request-views").querySelectorAll("[data-view]"))
    button.setAttribute("aria-checked", String(button.dataset.view === view));
  run("requests");
}
for (const button of $("request-views").querySelectorAll("[data-view]"))
  button.addEventListener("click", () => setRequestView(button.dataset.view));
$("request-search").addEventListener("submit", (event) => {
  event.preventDefault();
  requestState.q = $("request-q").value.trim();
  requestState.kind = $("request-kind").value;
  run("requests");
});
$("request-kind").addEventListener("change", () => $("request-search").requestSubmit());
// Clearing the search box (its ×, or Escape) shows everything again.
$("request-q").addEventListener("search", () => $("request-search").requestSubmit());

loaders.requests = async () => {
  const { view, kind, q } = requestState;
  const data = await api(`/admin/requests?${new URLSearchParams({ view, kind, q })}`);
  for (const button of $("request-views").querySelectorAll("[data-view]")) {
    const n = data.counts[button.dataset.view];
    button.textContent = n ? `${REQUEST_VIEW[button.dataset.view]} ${num(n)}` : REQUEST_VIEW[button.dataset.view];
  }
  $("request-attention").replaceChildren(
    ...(data.toTell && view !== "shipped"
      ? [attention(`${plural(data.toTell, "person is", "people are")} waiting to hear that what they asked for shipped.`, "info", "Show them", () => setRequestView("shipped"))]
      : []),
  );
  fillTable(
    $("request-table"),
    data.requests.map((r) =>
      h(
        "tr",
        { onclick: (event) => !event.target.closest("button") && openRequest(r.id) },
        h("td", { class: "num mono" }, r.id),
        h(
          "td",
          {},
          h("button", { class: "row-button row-button-text", type: "button", onclick: () => openRequest(r.id) }, r.title),
          h(
            "div",
            { class: "muted request-meta" },
            [REQUEST_KIND[r.kind] || r.kind, platformNames(r.platforms), r.shippedIn && `Shipped in ${r.shippedIn}`].filter(Boolean).join(" · "),
          ),
        ),
        h(
          "td",
          {},
          h(
            "span",
            { class: "badges" },
            badge(REQUEST_STATUS[r.status] || r.status, REQUEST_STATUS_KIND[r.status]),
            r.status === "shipped" && r.untold ? badge(`${num(r.untold)} to tell`, "warn") : null,
          ),
        ),
        h("td", { class: "num" }, num(r.asks)),
        h("td", {}, r.lastAskedAt ? localDate(r.lastAskedAt) : h("span", { class: "muted" }, "Nobody yet")),
      ),
    ),
    q || kind ? "No requests match." : view === "open" ? "Nothing open. Add a request, or ask Claude to log one from an email." : "None yet.",
  );
};

/** Who asked: where from, when, their name and email, the app they had, their words. */
function askFields(prefix, { optional = false } = {}) {
  const id = (name) => `${prefix}-${name}`;
  const field = (name, label, control) => h("div", { class: "field" }, h("label", { for: id(name) }, label), control);
  const source = h(
    "select",
    { id: id("source"), class: "input select" },
    optional ? h("option", { value: "" }, "Nobody yet") : null,
    Object.entries(ASK_SOURCE).map(([value, label]) => h("option", { value }, label)),
  );
  const date = h("input", { id: id("date"), class: "input", type: "date" });
  const name = h("input", { id: id("name"), class: "input", maxlength: 200, autocomplete: "off" });
  const contact = h("input", { id: id("contact"), class: "input", type: "email", maxlength: 320, autocomplete: "off", spellcheck: "false", placeholder: "To tell them when it ships" });
  const version = h("input", { id: id("version"), class: "input", maxlength: 100, autocomplete: "off", placeholder: "iOS 1.0.8" });
  const words = h("textarea", { id: id("words"), class: "input", rows: 3, maxlength: 4000, placeholder: "What they wrote" });
  return {
    element: h(
      "div",
      { class: "ask-fields" },
      h("div", { class: "field-row" }, field("source", "From", source), field("date", "Asked on", date)),
      h("div", { class: "field-row" }, field("name", "Name", name), field("contact", "Email", contact)),
      field("version", "App version", version),
      field("words", "Their words", words),
    ),
    reset() {
      source.value = optional ? "" : "email";
      for (const input of [name, contact, version, words]) input.value = "";
      date.value = localDay();
    },
    /** The ask to send, or null when it's optional and nobody is chosen. Today means now. */
    read() {
      if (!source.value) return null;
      const ask = { source: source.value, name: name.value, contact: contact.value, appVersion: version.value, words: words.value };
      if (date.value && date.value !== localDay()) ask.askedAt = date.value;
      return ask;
    },
  };
}

const firstAsk = askFields("first-ask", { optional: true });
$("request-first-ask-fields").append(firstAsk.element);
const moreAsk = askFields("more-ask");
$("ask-form-fields").append(moreAsk.element);

const requestDialog = $("request-dialog");
let requestId = null; // The open request, or null while adding one.

requestDialog.addEventListener("click", (event) => {
  if (event.target.closest("[data-close]")) return requestDialog.close();
  if (event.target !== requestDialog) return;
  const box = requestDialog.getBoundingClientRect();
  const inside = event.clientX >= box.left && event.clientX <= box.right && event.clientY >= box.top && event.clientY <= box.bottom;
  if (!inside) requestDialog.close();
});
$("request-field-status").addEventListener("change", () => {
  $("request-shipped-field").hidden = $("request-field-status").value !== "shipped";
});

function fillRequestForm(request = {}) {
  $("request-field-title").value = request.title || "";
  $("request-field-kind").value = request.kind || "feature";
  $("request-field-status").value = request.status || "new";
  $("request-field-shipped").value = request.shippedIn || "";
  $("request-shipped-field").hidden = request.status !== "shipped";
  $("request-field-details").value = request.details || "";
  const chosen = new Set((request.platforms || "").split(","));
  for (const box of requestDialog.querySelectorAll('[name="platform"]')) box.checked = chosen.has(box.value);
  setStatus($("request-status"), "");
}

$("request-add").addEventListener("click", () => {
  requestId = null;
  $("request-title").textContent = "New request";
  fillRequestForm();
  firstAsk.reset();
  $("request-first-ask").open = false;
  $("request-first-ask").hidden = false;
  $("request-status-field").hidden = true;
  $("request-asks-section").hidden = true;
  $("request-save").textContent = "Add request";
  requestDialog.showModal();
  $("request-field-title").focus();
});

async function openRequest(id) {
  try {
    const data = await api(`/admin/requests/${encodeURIComponent(id)}`);
    showRequest(data);
    if (!requestDialog.open) requestDialog.showModal();
  } catch (error) {
    if (requestDialog.open) return setStatus($("request-status"), error.message, "error");
    $("load-error").textContent = error.message;
    $("load-error").hidden = false;
  }
}

function showRequest({ request, asks }) {
  requestId = request.id;
  $("request-title").textContent = `Request ${request.id}`;
  fillRequestForm(request);
  $("request-first-ask").hidden = true;
  $("request-status-field").hidden = false;
  $("request-asks-section").hidden = false;
  $("request-save").textContent = "Save";
  moreAsk.reset();
  const shipped = request.status === "shipped";
  $("request-asks").replaceChildren(
    ...(asks.length
      ? asks.map((ask) => {
          const who = [ask.name, ask.contact && `<${ask.contact}>`].filter(Boolean).join(" ");
          const told = async (value) => {
            await changeAsk(() => api(`/admin/requests/${request.id}/asks/${ask.id}`, { method: "PATCH", body: { told: value } }));
          };
          return h(
            "li",
            { class: "ask" },
            h("div", {}, [localDate(ask.askedAt), ASK_SOURCE[ask.source] || ask.source, who, ask.appVersion].filter(Boolean).join(" · ")),
            // What they wrote is text, whatever it looks like.
            ask.words ? h("blockquote", {}, ask.words) : null,
            h(
              "div",
              { class: "ask-actions" },
              ask.contact && shipped
                ? ask.toldAt
                  ? [h("span", { class: "muted" }, `Told ${localDate(ask.toldAt)}`), h("button", { class: "link-button", type: "button", onclick: () => told(false) }, "Undo")]
                  : h("button", { class: "btn btn-sm", type: "button", onclick: () => told(true) }, "Mark as told")
                : null,
              ask.contact ? h("button", { class: "link-button", type: "button", onclick: (event) => copyText(ask.contact, event.currentTarget) }, "Copy email") : null,
              h(
                "button",
                {
                  class: "link-button link-danger",
                  type: "button",
                  onclick: () =>
                    window.confirm(`Remove this ask${who ? ` from ${who}` : ""}? Their words and email go too.`) &&
                    changeAsk(() => api(`/admin/requests/${request.id}/asks/${ask.id}`, { method: "DELETE" })),
                },
                "Remove",
              ),
            ),
          );
        })
      : [h("li", { class: "muted" }, "Nobody yet.")]),
  );
}

/** Runs a change to who asked, then shows the request and the list again. */
async function changeAsk(change) {
  try {
    await change();
    loaded.delete("log");
    await openRequest(requestId);
    run("requests");
  } catch (error) {
    setStatus($("request-status"), error.message, "error");
  }
}

$("request-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const body = {
    title: $("request-field-title").value,
    kind: $("request-field-kind").value,
    platforms: [...requestDialog.querySelectorAll('[name="platform"]:checked')].map((box) => box.value),
    details: $("request-field-details").value,
  };
  if (requestId) {
    body.status = $("request-field-status").value;
    body.shippedIn = $("request-field-shipped").value;
  } else {
    const ask = firstAsk.read();
    if (ask) body.ask = ask;
  }
  const save = $("request-save");
  save.disabled = true;
  try {
    if (requestId) await api(`/admin/requests/${requestId}`, { method: "PATCH", body });
    else await api("/admin/requests", { method: "POST", body });
    loaded.delete("log");
    requestDialog.close();
    run("requests");
  } catch (error) {
    setStatus($("request-status"), error.message, "error");
  } finally {
    save.disabled = false;
  }
});

$("ask-form").addEventListener("submit", (event) => {
  event.preventDefault();
  const id = requestId;
  changeAsk(() => api(`/admin/requests/${id}/asks`, { method: "POST", body: moreAsk.read() }));
});

$("request-delete").addEventListener("click", async () => {
  if (!window.confirm(`Delete request ${requestId} and everyone who asked for it? This can't be undone.`)) return;
  try {
    await api(`/admin/requests/${requestId}`, { method: "DELETE" });
    loaded.delete("log");
    requestDialog.close();
    run("requests");
  } catch (error) {
    setStatus($("request-status"), error.message, "error");
  }
});

/* ---------- Accounts ---------- */

const accountState = { q: "", filter: "all", page: 0 };
const SUBSCRIPTION = { active: "Active", trialing: "Trial", past_due: "Payment due", canceled: "Canceled", unpaid: "Unpaid", incomplete: "Incomplete", paused: "Paused" };
const LIVE = new Set(["active", "trialing", "past_due"]);

function subscriptionBadge(status) {
  return badge(`Sync: ${SUBSCRIPTION[status] || status}`, status === "active" || status === "trialing" ? "success" : LIVE.has(status) ? "warn" : "");
}

loaders.accounts = async () => {
  const { q, filter, page } = accountState;
  const data = await api(`/admin/accounts?${new URLSearchParams({ q, filter, page: String(page) })}`);
  fillTable(
    $("account-table"),
    data.accounts.map((account) =>
      h(
        "tr",
        { onclick: (event) => !event.target.closest("button") && openAccount(account.id) },
        h("td", {}, h("button", { class: "row-button row-button-text", type: "button", onclick: () => openAccount(account.id) }, account.email)),
        h(
          "td",
          {},
          h(
            "span",
            { class: "badges" },
            account.subscription ? subscriptionBadge(account.subscription) : h("span", { class: "muted" }, "Nothing"),
          ),
        ),
        h("td", { class: "num" }, num(account.devices)),
        h("td", { class: "num" }, num(account.budgets)),
        h("td", {}, account.lastSeenAt ? dateOnly(account.lastSeenAt) : h("span", { class: "muted" }, "Signed out")),
        h("td", {}, dateOnly(account.createdAt)),
      ),
    ),
    q || filter !== "all" ? "No accounts match." : "No accounts yet.",
  );
  const from = data.total ? page * data.pageSize + 1 : 0;
  const to = Math.min(data.total, (page + 1) * data.pageSize);
  $("account-count").textContent = data.total ? `${num(from)}–${num(to)} of ${plural(data.total, "account")}` : "";
  $("account-prev").disabled = page === 0;
  $("account-next").disabled = to >= data.total;
};

$("account-search").addEventListener("submit", (event) => {
  event.preventDefault();
  accountState.q = $("account-q").value.trim();
  accountState.filter = $("account-filter").value;
  accountState.page = 0;
  run("accounts");
});
$("account-filter").addEventListener("change", () => $("account-search").requestSubmit());
$("account-prev").addEventListener("click", () => {
  accountState.page = Math.max(0, accountState.page - 1);
  run("accounts");
});
$("account-next").addEventListener("click", () => {
  accountState.page += 1;
  run("accounts");
});

const accountDialog = $("account-dialog");
accountDialog.addEventListener("click", (event) => {
  if (event.target.closest("[data-close]")) return accountDialog.close();
  if (event.target !== accountDialog) return;
  const box = accountDialog.getBoundingClientRect();
  const inside = event.clientX >= box.left && event.clientX <= box.right && event.clientY >= box.top && event.clientY <= box.bottom;
  if (!inside) accountDialog.close();
});

/** Shows an error where the admin is looking: in the account dialog if it's open, or above the tabs. */
function showError(message) {
  if (accountDialog.open) return setStatus($("account-status"), message, "error");
  $("load-error").textContent = message;
  $("load-error").hidden = false;
}

async function openAccount(id) {
  try {
    const data = await api(`/admin/accounts/${encodeURIComponent(id)}`);
    setStatus($("account-status"), "");
    renderAccount(data);
    if (!accountDialog.open) accountDialog.showModal();
  } catch (error) {
    showError(error.message);
  }
}

function renderAccount({ account, subscriptions, sessions, budgets, syncKeySetAt, syncKeySet }) {
  $("account-title").textContent = account.email;
  const fact = (term, ...value) => [h("dt", {}, term), h("dd", {}, ...value)];
  const seen = sessions.map((s) => s.lastSeenAt).sort().at(-1);
  $("account-facts").replaceChildren(
    ...fact("Created", when(account.createdAt)),
    ...fact("Last seen", seen ? when(seen) : h("span", { class: "muted" }, "Signed out everywhere")),
    ...fact("Polar customer", account.customerId ? h("span", { class: "mono" }, account.customerId) : h("span", { class: "muted" }, "None yet")),
    ...fact("Sync key", syncKeySetAt ? `Set ${when(syncKeySetAt)}` : syncKeySet ? "Set" : h("span", { class: "muted" }, "Not set")),
    ...fact("Account id", h("span", { class: "mono" }, account.id)),
  );
  $("account-subscriptions").replaceChildren(
    ...(subscriptions.length
      ? subscriptions.map((sub) =>
          h(
            "li",
            {},
            subscriptionBadge(sub.status),
            " ",
            sub.cancelAt
              ? `Ends ${dateOnly(sub.cancelAt)}`
              : sub.live && sub.currentPeriodEnd
                ? `Renews ${dateOnly(sub.currentPeriodEnd)}`
                : sub.currentPeriodEnd
                  ? `Ended ${dateOnly(sub.currentPeriodEnd)}`
                  : "",
            h("div", { class: "muted" }, `Updated ${when(sub.updatedAt)} · `, h("span", { class: "mono" }, sub.id)),
          ),
        )
      : [h("li", { class: "muted" }, "Never subscribed.")]),
  );
  fillTable(
    $("account-sessions"),
    sessions.map((s) =>
      h(
        "tr",
        {},
        h("td", {}, s.kind === "desktop" ? ["The app", s.deviceName ? h("span", { class: "muted" }, ` · ${s.deviceName}`) : null] : "The website"),
        h("td", {}, when(s.lastSeenAt)),
        h("td", {}, dateOnly(s.createdAt)),
      ),
    ),
    "Not signed in anywhere.",
  );
  fillTable(
    $("account-budgets"),
    budgets.map((b) =>
      h(
        "tr",
        {},
        h("td", { class: "mono" }, b.id, b.state === "trashed" ? h("span", { class: "muted" }, " · In Trash") : null),
        h("td", { class: "num" }, formatBytes(b.size)),
        h("td", { class: "num" }, num(b.revision)),
        h("td", {}, b.device || h("span", { class: "muted" }, "Not known")),
        h("td", {}, when(b.updatedAt)),
      ),
    ),
    "Nothing synced.",
  );
}

/* ---------- Traffic ---------- */

loaders.traffic = async () => {
  const t = await api("/admin/traffic");
  tiles($("traffic-tiles"), [
    { label: "Page views, 30 days", value: num(t.last30.people), sub: `${num(sum(t.views))} in 90 days` },
    {
      label: "Download rate, 30 days",
      value: t.last30.people ? percent(t.last30.downloads / t.last30.people) : "—",
      sub: `${num(t.last30.downloads)} clicks on the site's download buttons for ${num(t.last30.people)} page views`,
    },
    {
      label: "Bots and team, 30 days",
      value: num(t.last30.bots + t.last30.team),
      sub: `${num(t.last30.bots)} bots and agents · ${num(t.last30.team)} from this page's browsers`,
    },
  ]);
  columnChart($("chart-views-90"), {
    partial: true,
    title: "Page views per day",
    sub: "Last 90 days · people only; bots, AI agents and the team are counted apart",
    labels: t.days.map(shortDay),
    tips: t.days.map(dateOnly),
    series: [{ name: "Page views", values: t.views, color: "var(--series-1)" }],
    empty: "No page views counted yet.",
  });
  fillTable(
    $("pages-table"),
    t.pages.map((row) => h("tr", {}, h("td", { class: "mono" }, row.path), h("td", { class: "num" }, num(row.n)))),
    "No page views yet.",
  );
  fillTable(
    $("visit-sources-table"),
    t.sources.map((row) => h("tr", {}, h("td", {}, row.source ? row.source : h("span", { class: "muted" }, "Not known")), h("td", { class: "num" }, num(row.n)))),
    "No page views yet.",
  );
  fillTable(
    $("tags-table"),
    t.tags.map((row) =>
      h(
        "tr",
        {},
        h("td", { class: "mono" }, row.tag),
        h("td", { class: "num" }, num(row.views)),
        h("td", { class: "num" }, num(row.downloads)),
        h("td", { class: "num" }, row.views ? percent(row.downloads / row.views) : "—"),
        h("td", {}, dateOnly(row.first)),
        h("td", {}, dateOnly(row.last)),
      ),
    ),
    "No tagged links counted yet. Add ?ref=name to a link you post.",
  );
};

/* ---------- Downloads: every channel ---------- */

/** " · 6 bots and team left out", or nothing. Only people count as downloads. */
function notPeople(bots, team) {
  const n = (bots ?? 0) + (team ?? 0);
  return n ? ` · ${num(n)} bots and team left out` : "";
}

/** Series of the same length added up, day by day. */
const add = (...series) => series[0].map((_, i) => sum(series.map((values) => values[i])));
/** The last `n` days of a daily series, added up; with `before`, the `n` days before those. */
const lastDaysOf = (values, n, before = false) => sum(before ? values.slice(-2 * n, -n) : values.slice(-n));

/** A source's state: a badge and what it means. */
function statusItem(badgeText, kind, ...text) {
  return h("li", {}, badge(badgeText, kind), h("span", {}, ...text));
}
/** How an outside source last answered: never yet, an error, or fine. */
function fetchedItem(name, fetched, waiting, fine) {
  if (!fetched) return statusItem("Waiting", "", h("b", {}, name), `: ${waiting}`);
  if (fetched.error)
    return statusItem(
      "Error",
      "warn",
      h("b", {}, name),
      `: ${fetched.error} Last tried ${when(fetched.triedAt)}${fetched.okAt ? `; last answered ${when(fetched.okAt)}` : ""}.`,
    );
  return statusItem("Fine", "success", h("b", {}, name), `: ${fine} Last answered ${when(fetched.okAt)}.`);
}

/** A phone store's tile on Downloads: its first-time installs, or why there are none. */
function phoneStoreTile(platform, phone, values, detail) {
  const label = `${PHONE_STORES[platform]}, 30 days`;
  if (!phone.configured) return { label, value: "Not set up", sub: "Where the numbers come from, below, says what it needs" };
  if (!phone.fetched?.okAt) return { label, value: "—", sub: phone.fetched ? "Not answering yet: see the note above" : "Waiting for the first report" };
  return { label, value: num(lastDaysOf(values, 30)), sub: detail, trend: [lastDaysOf(values, 30), lastDaysOf(values, 30, true)] };
}

/** Opens Where the numbers come from and brings it into view. */
function showSources() {
  const fold = $("sources-fold");
  fold.open = true;
  fold.scrollIntoView({ behavior: "smooth", block: "start" });
}

/**
 * Where each number comes from, as a line each; and the channels a total leans on that aren't
 * answering, for a note at the top. GitHub's file counts are in no total, so their hiccups (its
 * rate limit, without GITHUB_TOKEN) stay in the list.
 */
function downloadSources(d, opens) {
  const items = [
    statusItem(
      "Every click",
      "success",
      h("b", {}, "urbudget.app"),
      ": clicks on the installers and on the Store button, counted as they happen. Bots, AI agents' browsers and browsers that opened this page are counted apart.",
    ),
    d.store.configured
      ? fetchedItem(
          "Microsoft Store",
          d.store.fetched,
          "the Worker asks Partner Center once a day.",
          "acquisitions and installs from Partner Center, fetched daily for the last 30 days. The latest days fill in a few days late.",
        )
      : statusItem(
          "Button clicks",
          "",
          h("b", {}, "Microsoft Store"),
          ": counted as clicks on the site's Store button, which miss everyone who finds UrBudget in the Store itself. For the Store's own acquisitions, set MSSTORE_TENANT_ID, MSSTORE_CLIENT_ID and MSSTORE_CLIENT_SECRET (the Entra application the Store workflow uses, with the Manager role).",
        ),
    d.android.configured
      ? fetchedItem(
          "Google Play",
          d.android.fetched,
          "the Worker reads Play Console's installs reports once a day.",
          "first-time installs, device installs, updates and uninstalls from Play Console's monthly installs reports, read daily for this month and last. Days land 3 to 7 days late, and testers' installs count too.",
        )
      : statusItem(
          "Not set up",
          "warn",
          h("b", {}, "Google Play"),
          ': set the PLAY_REPORTS_BUCKET secret to the Cloud Storage URI from Play Console (Download reports, Statistics), and give the GOOGLE_PLAY_SERVICE_ACCOUNT the "View app information and download bulk reports" permission for all apps.',
        ),
    d.ios.configured
      ? fetchedItem(
          "App Store",
          d.ios.fetched,
          "the Worker asks App Store Connect once a day.",
          "first-time downloads, re-downloads and updates from the App Store's daily sales summaries: the last week once a day, and every three hours while a day is missing, until Apple publishes it (by about 13:00 UTC the day after).",
        )
      : statusItem(
          "Not set up",
          "warn",
          h("b", {}, "App Store"),
          ": set the ASC_ISSUER_ID, ASC_KEY_ID and ASC_PRIVATE_KEY secrets (a Team API key with the Sales and Reports role) and ASC_VENDOR_NUMBER (Payments and Financial Reports).",
        ),
    sum(opens)
      ? statusItem("Counting", "success", h("b", {}, "First opens"), ": copies count themselves once a day, with nothing that identifies them. A first open is a copy installed and opened.")
      : statusItem("None yet", "", h("b", {}, "First opens"), ": copies count themselves from the next release on, unless someone turns it off in Settings → Privacy & data."),
    d.github.configured
      ? fetchedItem(
          "GitHub release files",
          d.github.fetched,
          "unfiltered file downloads, including release workflows, QA and automation; in no total. Waiting for the first hourly snapshot.",
          "unfiltered file downloads, including release workflows, QA and automation; in no total. Daily changes are noted hourly; the first snapshot is a baseline.",
        )
      : statusItem("Not set", "", h("b", {}, "GitHub"), ": set GITHUB_REPO to count downloads from GitHub's releases."),
  ];
  // The channels in the total that are set up but not answering.
  const silent = [
    ["Microsoft Store", d.store],
    ["Google Play", d.android],
    ["App Store", d.ios],
  ].filter(([, channel]) => channel.configured && channel.fetched?.error);
  return { items, silent };
}

loaders.downloads = async () => {
  const d = await api("/admin/downloads");
  const in30 = (values) => lastDaysOf(values, 30);
  const before30 = (values) => lastDaysOf(values, 30, true);
  const website = add(d.website.windows, d.website.macos, d.website.linux);
  const github = add(d.github.windows, d.github.macos, d.github.linux);
  const store = d.store.partnerCenter ? d.store.acquisitions : d.website.store;
  const android = d.android.userInstalls;
  const ios = d.ios.downloads;
  // First opens by where the copy came from; the site's include copies from GitHub.
  const opens = { website: d.opens.direct, store: d.opens.store, android: d.opens.play, ios: d.opens.appstore };
  const allOpens = add(...Object.values(d.opens));

  tiles($("downloads-tiles"), [
    {
      label: "Downloads, 30 days",
      value: num(in30(d.total)),
      sub: `${platformSplit({ desktop: in30(d.desktop), android: in30(android), ios: in30(ios) }, d)} · ${num(sum(d.total))} in 90 days`,
      trend: [in30(d.total), before30(d.total)],
    },
    {
      label: "urbudget.app, 30 days",
      value: num(in30(website)),
      sub: `Windows ${num(in30(d.website.windows))} · macOS ${num(in30(d.website.macos))} · Linux ${num(in30(d.website.linux))}${notPeople(d.others.bots.last30, d.others.team.last30)}`,
      trend: [in30(website), before30(website)],
    },
    {
      label: "Microsoft Store, 30 days",
      value: num(in30(store)),
      sub: d.store.partnerCenter ? `Acquisitions · ${num(in30(d.store.installs))} installs` : "Clicks on the site's Store button",
      trend: [in30(store), before30(store)],
    },
    phoneStoreTile(
      "android",
      d.android,
      android,
      `First-time installs · ${num(in30(d.android.deviceInstalls))} device installs · ${num(in30(d.android.updates))} updates · ${num(in30(d.android.uninstalls))} uninstalls`,
    ),
    phoneStoreTile("ios", d.ios, ios, `First-time downloads · ${num(in30(d.ios.redownloads))} re-downloads · ${num(in30(d.ios.updates))} updates`),
    {
      label: "First opens, 30 days",
      value: num(in30(allOpens)),
      sub: "Copies installed and opened, every platform",
      trend: [in30(allOpens), before30(allOpens)],
    },
  ]);

  const sources = downloadSources(d, allOpens);
  $("channel-status").replaceChildren(...sources.items);
  $("sources-summary").textContent = sources.silent.length
    ? `${sources.silent.map(([name]) => name).join(" and ")} not answering`
    : d.store.partnerCenter
      ? "Every channel answering"
      : "Every channel answering · the Microsoft Store as button clicks";
  $("downloads-attention").replaceChildren(
    ...sources.silent.map(([name, channel]) =>
      attention(
        channel.fetched.okAt
          ? `${name} hasn't answered since ${dateOnly(channel.fetched.okAt)}, so its last days are missing from the total.`
          : `${name} isn't answering yet, so it's missing from the total.`,
        "warn",
        "Why",
        showSources,
      ),
    ),
  );

  columnChart($("chart-downloads-90"), {
    partial: true,
    title: "Downloads per day",
    sub: downloadsChartSub(d.store.partnerCenter),
    labels: d.days.map(shortDay),
    tips: d.days.map(dateOnly),
    series: downloadSeries({ website, store, android, ios }),
    empty: "No downloads counted yet.",
  });

  columnChart($("chart-github-downloads"), {
    partial: true,
    title: "GitHub installer downloads",
    sub: "Last 90 days · unfiltered, including release, QA and automation",
    labels: d.days.map(shortDay),
    tips: d.days.map(dateOnly),
    series: [{ name: "GitHub installer downloads (unfiltered)", values: github, color: "var(--series-2)" }],
    empty: "No file download activity recorded since the first snapshot.",
  });

  // A channel's row: its name with a line of detail under it, its downloads over 7, 30 and 90 days,
  // and its first opens; or why it has no numbers yet.
  const counts = (values) => [7, 30, 90].map((n) => h("td", { class: "num" }, num(lastDaysOf(values, n))));
  const channel = (name, detail, values, firstOpens, missing) =>
    h(
      "tr",
      {},
      h("td", {}, h("span", { class: "channel-name" }, name), detail ? h("span", { class: "channel-detail" }, detail) : null),
      missing ? h("td", { class: "muted", colspan: 3 }, missing) : counts(values),
      h("td", { class: "num" }, num(in30(firstOpens))),
    );
  const phoneMissing = (phone) => (!phone.configured ? "Not set up" : !phone.fetched?.okAt ? "Not answering yet" : null);
  // Copies of test builds opened for the first time: in the total, under no channel.
  const testOpens = in30(add(d.opens.preview, d.opens.testflight));
  fillTable(
    $("channels-table"),
    [
      channel(
        "urbudget.app",
        `Installer clicks: Windows ${num(in30(d.website.windows))} · macOS ${num(in30(d.website.macos))} · Linux ${num(in30(d.website.linux))}, 30 days`,
        website,
        opens.website,
      ),
      channel(
        "Microsoft Store",
        d.store.partnerCenter ? `Acquisitions, from Partner Center · ${num(in30(d.store.installs))} installs, 30 days` : "Clicks on the site's Store button",
        store,
        opens.store,
      ),
      channel(
        "Google Play",
        phoneMissing(d.android)
          ? "First-time installs, from Play Console's installs reports"
          : `First-time installs, from Play Console · ${num(in30(d.android.deviceInstalls))} device installs · ${num(in30(d.android.updates))} updates · ${num(in30(d.android.uninstalls))} uninstalls, 30 days`,
        android,
        opens.android,
        phoneMissing(d.android),
      ),
      channel(
        "App Store",
        phoneMissing(d.ios)
          ? "First-time downloads, from App Store Connect's sales reports"
          : `First-time downloads, from App Store Connect · ${num(in30(d.ios.redownloads))} re-downloads · ${num(in30(d.ios.updates))} updates, 30 days`,
        ios,
        opens.ios,
        phoneMissing(d.ios),
      ),
      h(
        "tr",
        { class: "total-row" },
        h(
          "td",
          {},
          h("span", { class: "channel-name" }, "Every platform"),
          testOpens ? h("span", { class: "channel-detail" }, `First opens include ${plural(testOpens, "test build")} (TestFlight or a preview APK)`) : null,
        ),
        [7, 30, 90].map((n) => h("td", { class: "num" }, num(lastDaysOf(d.total, n)))),
        h("td", { class: "num" }, num(in30(allOpens))),
      ),
    ],
    "",
  );

  fillTable(
    $("sources-table"),
    d.sources.map((r) =>
      h(
        "tr",
        {},
        h("td", {}, r.source ? (r.source.startsWith("/") ? h("span", { class: "mono" }, r.source) : r.source) : h("span", { class: "muted" }, "Not known")),
        h("td", { class: "num" }, num(r.n)),
      ),
    ),
    "No clicks yet.",
  );
  fillTable(
    $("versions-table"),
    d.versions.map((r) =>
      h(
        "tr",
        {},
        h("td", {}, r.version),
        h("td", {}, PLATFORM[r.platform] || r.platform),
        h("td", { class: "num" }, num(r.n)),
        h("td", {}, dateOnly(r.last)),
      ),
    ),
    "No clicks yet.",
  );

  const githubPanel = $("github");
  if (!d.github.configured) githubPanel.replaceChildren(h("p", { class: "muted small" }, "Set GITHUB_REPO, and optionally the GITHUB_TOKEN secret, to see these."));
  else if (d.github.error) githubPanel.replaceChildren(h("p", { class: "notice notice-warn" }, d.github.error));
  else if (!d.github.releases.length) githubPanel.replaceChildren(h("p", { class: "muted small" }, "No published releases."));
  else
    githubPanel.replaceChildren(
      ...d.github.releases.map((release) =>
        h(
          "div",
          { class: "github-release" },
          h("h3", {}, release.name, " ", h("span", { class: "muted" }, release.publishedAt ? `· ${dateOnly(release.publishedAt)}` : ""), release.prerelease ? [" ", badge("Pre-release", "warn")] : null),
          h(
            "div",
            { class: "table-wrap" },
            h(
              "table",
              { class: "data-table" },
              h("thead", {}, h("tr", {}, h("th", { scope: "col" }, "File"), h("th", { scope: "col", class: "num" }, "Size"), h("th", { scope: "col", class: "num" }, "Downloads"))),
              h(
                "tbody",
                {},
                release.assets.length
                  ? release.assets.map((asset) =>
                      h("tr", {}, h("td", { class: "mono" }, asset.name), h("td", { class: "num" }, formatBytes(asset.size)), h("td", { class: "num" }, num(asset.downloads))),
                    )
                  : h("tr", { class: "empty" }, h("td", { colspan: 3 }, "No files.")),
              ),
            ),
          ),
        ),
      ),
    );
};

/* ---------- Usage: copies of the app in use ---------- */

const PLATFORM = { windows: "Windows", macos: "macOS", darwin: "macOS", linux: "Linux", android: "Android", ios: "iOS" };
const CHANNEL = {
  direct: "urbudget.app or GitHub",
  store: "Microsoft Store",
  play: "Google Play",
  preview: "Preview APK",
  appstore: "App Store",
  testflight: "TestFlight",
};
/**
 * Copies by where they were installed from: the desktop's two, then each phone with its test
 * builds (Android's preview APKs, iOS's TestFlight). The Store in its color on every chart, and
 * Android's orange never beside iOS's yellow (admin.css).
 */
const usageSeries = ({ direct, store, play, preview, appstore, testflight }) => [
  { name: "urbudget.app or GitHub", values: direct, color: "var(--series-1)" },
  { name: "Android", values: add(play, preview), color: "var(--series-2)" },
  { name: "Microsoft Store", values: store, color: "var(--series-3)" },
  { name: "iOS", values: add(appstore, testflight), color: "var(--series-4)" },
];
/** Every channel's series added up. */
const allChannels = (byChannel) => add(...Object.values(byChannel));
/** "October 2026" from YYYY-MM. */
const monthName = (month) => new Date(`${month}-01T00:00:00Z`).toLocaleDateString("en-US", { month: "long", year: "numeric", timeZone: "UTC" });

/* ---------- Sync rollout (read-only) ---------- */
const rolloutNames = {
  live: "Live updates", fast: "Faster saves", private: "Private upgrades", sharing: "New sharing",
  import: "Protocol 1 import", guest: "Joining members", publication: "Sync publications",
};

function renderRollout(root, { at, inventory: i, settings, policy, history }) {
  const cards = h("div", {class:"tiles"});
  const ratio = (n,d) => d ? `${num(n)} / ${num(d)}` : "No data";
  tiles(cards, [
    {label:"Private readers ready", value:ratio(i.readers,i.accounts), sub:"Accounts on protocol 2"},
    {label:"Sharing builds verified", value:ratio(i.owners,i.accounts), sub:"All owner devices, before plan checks"},
    {label:"Older devices offline", value:num(i.dormant), sub:`${num(i.hidden)} accounts look ready in the 30-day sample`},
    {label:"Protocol 1 accounts", value:num(i.legacy), sub:"Require a separate upgrade decision"},
    {label:"Pending uploads", value:num(i.staged), sub:[`${num(i.expired)} past expiry`,i.oldestMinutes != null && `oldest ${num(i.oldestMinutes)} min`].filter(Boolean).join(" · ")},
  ]);
  const targets = settings.features.map(({feature,mode,percent}) => {
    const enabled = mode === true || ["updated","budget"].includes(mode);
    const valid = /^(100|[1-9]?\d)$/.test(percent);
    const gate = enabled && valid && Number(percent) ? percent+"%" : "off";
    const detail = feature === "private" && gate !== "off" ? " ("+mode+")" : "";
    return rolloutNames[feature]+" "+gate+detail;
  });
  const flags = [
    settings.conversion ? "Legacy conversion permitted by switch" : "Legacy conversion off",
    settings.restricted && "Pilot list required", settings.paused && "Publication paused",
    !settings.admissions && "Admissions closed", settings.sharedPaused && "Shared writes paused",
    settings.shadow && "Live hints in shadow mode",
  ].filter(Boolean);
  const today = at.slice(0,10);
  const current = today+" · "+policy;
  const periods = [...new Set([current,...history.map(r=>r.day+" · "+r.policy)])];
  const select = h("select", {class:"input input-sm",id:"rollout-period"},
    periods.map(value=>h("option",{value},value+(value===current?" · current":""))));
  const columns = ["Feature","Evaluated","Eligible","Selected","Offered","Tried","Completed","Refused"];
  const table = h("table",{class:"data-table","aria-label":"Accounts by rollout stage"},
    h("thead",{},h("tr",{},columns.map((text,j)=>h("th",{scope:"col",class:j?"num":""},text)))),h("tbody"));
  const reasons = h("div",{class:"small","aria-live":"polite"});
  const draw = () => {
    const rows = history.filter(r=>r.day+" · "+r.policy===select.value);
    const descriptions = [];
    const lines = Object.entries(rolloutNames).flatMap(([key,label])=>{
      const row=rows.find(r=>r.feature===key);
      if(!row) return [];
      if (row.evaluated) {
        const holds = [["older","older reader"],["unverified","unconfirmed device"],["plan","no active plan"],["closed","closed policy"]]
          .filter(([field])=>row[field]).map(([field,title])=>num(row[field])+" "+title);
        if(holds.length) descriptions.push(h("li",{},h("b",{},label)," · ",holds.join(" · ")));
      }
      const values = [row.evaluated,row.eligible,row.selected,row.offered,row.attempted,row.completed,row.refused];
      return [h("tr",{},h("td",{},label),values.map((n,j)=>{
        const measured = j < 4 ? !!row.evaluated : key !== "fast";
        return h("td",{class:"num"},measured?num(n):"—");
      }))];
    });
    fillTable(table,lines,settings.enabled?"No observations for this day and policy.":"Monitoring is off. No new observations are being recorded.");
    reasons.replaceChildren(...(descriptions.length?[h("ul",{},descriptions)]:[]));
  };
  select.addEventListener("change",draw);
  draw();
  const note = text=>h("p",{class:"small muted"},text);
  root.replaceChildren(
    note(`Snapshot ${at.slice(0,16).replace("T"," ")} UTC · ${settings.revision} · ${settings.enabled?"Monitoring on":"Monitoring off"}`),
    cards,
    note(`${num(i.currentVersion)} of ${num(i.installations)} devices report ${settings.sharingRelease}. ${num(i.unknownVersions)} have no version. ${num(i.missing)} accounts have no active registration. ${ratio(i.multiReady,i.multi)} multi-device accounts can read the private format across all registrations, including dormant devices.`),
    note(`${num(i.reservations)} pending upgrades · ${num(i.shared)} shared budgets · ${num(i.waiting)} members awaiting keys · ${num(i.members)} active memberships · ${num(i.holds)} retained files`),
    h("h3",{class:"h4"},"Current settings"),h("p",{class:"small"},targets.join(" · ")),
    flags.length?h("p",{class:"small"},flags.join(" · ")):null,
    h("div",{class:"toolbar"},h("label",{for:"rollout-period"},"Activity by UTC day and policy"),select),
    h("div",{class:"table-wrap"},table),reasons,
    note("Counts are distinct accounts per day. Eligibility and selection reflect the latest recorded check. A server offer can still require an app update or user approval. Activity includes any recorded attempt that day. One account can have both successes and refusals. Dashes indicate unavailable measurements."),
    note("Completion means a connection opened, a first checkpoint committed, a member received access or a publication succeeded on the server. Verify delivery on the other device separately. These observations can miss interrupted requests.")
  );
}

async function loadInsights(panel) {
  if (!panel) return;
  panel.textContent = "Checking optional reports…";
  try {
    const data = await api("/admin/insights");
    if (!data.available) {
      panel.textContent = "Reporting unavailable or access restricted.";
      return;
    }
    const table = (labels, rows) => rows.length ? h("div", {class:"table-wrap"}, h("table", {class:"data-table"},
      h("thead",{},h("tr",{},labels.map(l=>h("th",{},l)))),
      h("tbody",{},rows.map(row=>h("tr",{},row.map(v=>h("td",{},v))))))) :
      h("p",{class:"muted"},"Insufficient data for this period.");
    const name = key => key.replace(/([a-z])([A-Z0-9])/g,"$1 $2").toLowerCase();
    panel.replaceChildren(
      h("p",{class:"muted"},data.start+" – "+data.end+" UTC · Two complete weeks, with seven days for late reports. Participation is optional. Missing rows may be suppressed or unavailable."),
      h("h3",{},"Participation and checkout"),
      h("p",{},"Each participating reporting ID counts once per week. Checkout counts only copies that saw an offer that week and started checkout that day or later. Purchases are tracked separately."),
      table(["Week","Copies","Daily reports","Offer shown","Checkout started"],data.coverage.map(r=>
        [r.week,num(r.copies),num(r.reports),r.offers==null?"—":num(r.offers),
          r.checkouts==null?"—":num(r.checkouts)+" ("+Math.round(100*r.checkouts/r.offers)+"%)"])),
      h("h3",{},"First budget and day-seven return"),
      h("p",{},data.cohortStart+" – "+data.cohortEnd+" UTC · New participating copies starting setup on their first observed day. Activation means a budget and either a manual save or an import within seven days. The paths overlap. Counts below ten are withheld."),
      table(["Start week","Started","Created","Manual","Import","Activated","Day 7"],data.activation.map(r=>
        [r.week,num(r.starters),...["made","manual","imported","activated","returned"].map(k=>r[k]==null?"—":num(r[k])+" ("+Math.round(100*r[k]/r.starters)+"%)")])),
      h("h3",{},"Feature use and returns"),
      h("p",{},"At least ten reporting IDs per row. A reset can count one installation twice. Repeat means use on two or more days that week. Daily counters stop at 255. Daily visits and completed actions are separate measures."),
      table(["Week","Platform","Channel","Version","Measure","Copies","Repeat","Count"],data.product.map(r=>
        [r.week,r.platform,r.channel,r.version,name(r.metric),num(r.copies),r.repeatCopies==null?"—":num(r.repeatCopies),num(r.operations)])),
      h("h3",{},"Technical diagnostics"),
      h("p",{},"All platforms combined. At least ten daily reports per row. Save and read times are under 100 ms, 100–499 ms or 500 ms and up."),
      table(["Week","Measure","Operations"],data.health.map(r=>[r.week,name(r.metric),num(r.operations)]))
    );
  } catch { panel.textContent = "Couldn’t load optional reports."; }
}

loaders.usage = async () => {
  void loadInsights($("insights"));
  const panel = $("sync-rollout");
  if (panel) {
    panel.textContent = "Checking sync rollout…";
    try {
      renderRollout(panel, await api("/admin/sync-rollout"));
    } catch {
      panel.textContent = "Rollout data unavailable. Refresh before changing any settings.";
    }
  }
  const u = await api("/admin/usage");
  $("usage-note").textContent = u.since
    ? `Counted since ${dateOnly(u.since)}. Each copy says once a day only whether it's new today, this week or this month, with nothing that identifies it, so these are copies rather than people: someone with a computer and a phone is two. Copies from before the usage counts, and people who turned them off in Settings (Privacy & data on the desktop, Settings & data on the phones), aren't in these numbers; the update checks below include the older desktop copies. Android and iOS include their test builds: preview APKs and TestFlight.`
    : "No copy has counted itself yet. Copies count themselves from the next desktop release on, once a day, with nothing that identifies them; people can turn it off in Settings → Privacy & data. Until then, the update checks below are the only sign of use.";
  const [thisWeek, lastWeek, weekBefore] = u.weeks;
  const daily = allChannels(u.daily);
  const opens = allChannels(u.opens);
  const currentMonth = new Date().toISOString().slice(0, 7);
  const month = u.months.find((m) => m.month === currentMonth);
  const previousMonth = u.months.find((m) => m.month < currentMonth);
  // Came back the week after: copies first opened in a week whose next week is over.
  const settled = u.cohorts.filter((c) => c.back.length >= 2).slice(0, 4);
  const settledOpens = sum(settled.map((c) => c.opens));
  const cameBack = sum(settled.map((c) => c.back[0]));
  tiles($("usage-tiles"), [
    { label: "In use this week", value: num(thisWeek?.active), sub: "Copies used since Monday (UTC)" },
    {
      label: "In use last week",
      value: num(lastWeek?.active),
      sub: `Windows ${num(lastWeek?.windows)} · macOS ${num(lastWeek?.macos)} · Linux ${num(lastWeek?.linux)} · Store ${num(lastWeek?.store)} · Android ${num(lastWeek?.android)} · iOS ${num(lastWeek?.ios)}`,
      trend: [lastWeek?.active ?? 0, weekBefore?.active ?? 0],
      than: "the week before",
    },
    { label: "In use yesterday", value: num(daily.at(-2)), sub: `${num(daily.at(-1))} today so far` },
    {
      label: "In use this month",
      value: num(month?.active),
      sub: previousMonth ? `${num(previousMonth.active)} in ${monthName(previousMonth.month)}` : "Copies used since the 1st (UTC)",
    },
    {
      label: "First opens, 30 days",
      value: num(lastDaysOf(opens, 30)),
      sub: "Copies installed and opened",
      trend: [lastDaysOf(opens, 30), lastDaysOf(opens, 30, true)],
    },
    {
      label: "Came back the week after",
      value: settledOpens ? percent(cameBack / settledOpens) : "—",
      sub: settledOpens ? `${num(cameBack)} of ${plural(settledOpens, "copy", "copies")} first opened in the last ${plural(settled.length, "finished week")}` : "Needs a week of first opens and the whole week after it",
    },
  ]);

  const labels = u.days.map(shortDay);
  const tips = u.days.map(dateOnly);
  const none = "No copies have counted themselves yet.";
  columnChart($("chart-active-90"), {
    partial: true,
    title: "Copies in use per day",
    sub: "Last 90 days · by where they were installed from",
    labels,
    tips,
    series: usageSeries(u.daily),
    empty: none,
  });
  columnChart($("chart-opens-90"), {
    partial: true,
    title: "First opens per day",
    sub: "Last 90 days · copies installed and opened for the first time",
    labels,
    tips,
    series: usageSeries(u.opens),
    empty: none,
  });
  const oldestFirst = [...u.weeks].reverse();
  columnChart($("chart-weekly"), {
    partial: true,
    title: "Copies in use per week",
    sub: "Last 12 weeks, Monday to Sunday (UTC) · the last is this week so far",
    labels: oldestFirst.map((w) => shortDay(w.start)),
    tips: oldestFirst.map((w) => `Week of ${dateOnly(w.start)}`),
    series: usageSeries(Object.fromEntries(Object.keys(CHANNEL).map((channel) => [channel, oldestFirst.map((w) => w[channel])]))),
    empty: none,
  });

  retention(u.cohorts, thisWeek?.start);
  fillTable(
    $("usage-weeks-table"),
    u.weeks.map((week, i) =>
      h(
        "tr",
        {},
        h("td", { class: "mono" }, shortDay(week.start), i === 0 ? h("span", { class: "muted" }, " so far") : null),
        h("td", { class: "num" }, h("b", {}, num(week.active))),
        h("td", { class: "num" }, num(week.windows)),
        h("td", { class: "num" }, num(week.macos)),
        h("td", { class: "num" }, num(week.linux)),
        h("td", { class: "num" }, num(week.direct)),
        h("td", { class: "num" }, num(week.store)),
        h("td", { class: "num" }, num(week.android)),
        h("td", { class: "num" }, num(week.ios)),
        h("td", { class: "num" }, num(week.opens)),
      ),
    ),
    "No weeks yet.",
  );
  const rollout = $("usage-compatibility");
  if (rollout && u.compatibility) {
    const { devices, store } = u.compatibility;
    const share = (n, total) => total ? num(n) + " of " + num(total) + " (" + percent(n / total) + ")" : "No data";
    rollout.textContent = [
      "Sync devices with newer format support — " + share(devices.capable, devices.installations),
      "Multi-device accounts with every active device updated — " + share(devices.allCapable, devices.multi),
      "Microsoft Store reports on 1.1.1 or later — " + share(store.updated, store.reports),
    ].join(" · ");
  }
  fillTable(
    $("usage-versions-table"),
    u.versions.map((r) =>
      h(
        "tr",
        {},
        h("td", {}, r.version),
        h("td", {}, PLATFORM[r.platform] || r.platform),
        h("td", {}, CHANNEL[r.channel] || r.channel),
        h("td", { class: "num" }, num(r.thisWeek)),
        h("td", { class: "num" }, num(r.lastWeek)),
      ),
    ),
    none,
  );

  columnChart($("chart-launches-90"), {
    partial: true,
    title: "Update checks per day",
    sub: "Last 90 days · copies of 1.0.2 and later, outside the Store · about one a launch, not users or installs",
    labels,
    tips,
    series: [
      { name: "Windows", values: u.launches.windows, color: "var(--series-1)" },
      { name: "macOS", values: u.launches.macos, color: "var(--series-2)" },
      { name: "Linux", values: u.launches.linux, color: "var(--series-3)" },
    ],
    empty: "No update checks yet. Copies from 1.0.2 on are counted.",
  });
  fillTable(
    $("launch-versions-table"),
    u.launches.versions.map((r) =>
      h(
        "tr",
        {},
        h("td", {}, r.version),
        h("td", {}, PLATFORM[r.platform] || r.platform),
        h("td", { class: "num" }, num(r.n)),
        h("td", {}, dateOnly(r.last)),
      ),
    ),
    "No update checks yet.",
  );
};

/** Each week's new copies, and the share used again in each week after. */
function retention(cohorts, thisWeek) {
  const table = $("retention-table");
  const weeksAfter = Math.max(0, ...cohorts.map((c) => c.back.length));
  table.tHead.replaceChildren(
    h(
      "tr",
      {},
      h("th", { scope: "col" }, "First opened"),
      h("th", { scope: "col", class: "num" }, "Copies"),
      Array.from({ length: weeksAfter }, (_, k) => h("th", { scope: "col", class: "num" }, `Week ${k + 1}`)),
    ),
  );
  fillTable(
    table,
    cohorts.map((cohort) =>
      h(
        "tr",
        {},
        h("td", { class: "mono" }, `Week of ${shortDay(cohort.week)}`),
        h("td", { class: "num" }, num(cohort.opens)),
        Array.from({ length: weeksAfter }, (_, k) => {
          if (k >= cohort.back.length) return h("td", {});
          const share = cohort.opens ? Math.min(1, cohort.back[k] / cohort.opens) : 0;
          const current = addDays(cohort.week, 7 * (k + 1)) === thisWeek;
          return h(
            "td",
            {
              class: "num share",
              style: `--share:${share.toFixed(2)}`,
              title: `${num(cohort.back[k])} of ${plural(cohort.opens, "copy", "copies")} used in week ${k + 1}${current ? " (this week, so far)" : ""}`,
            },
            percent(share),
            h("small", {}, `${num(cohort.back[k])}${current ? " so far" : ""}`),
          );
        }),
      ),
    ),
    "No copies first opened yet.",
  );
}

/* ---------- Revenue ---------- */

let revenueDays = "30";
// The order tiles appear in; stock numbers (MRR, active subscriptions) show their latest value.
const TILES = [
  ["revenue", "total"],
  ["net_revenue", "total"],
  ["orders", "total"],
  ["one_time_products", "total"],
  ["monthly_recurring_revenue", "latest"],
  ["active_subscriptions", "latest"],
  ["new_subscriptions", "total"],
  ["churned_subscriptions", "total"],
  ["checkouts_conversion", "total"],
];
const PERIOD = { day: "day", week: "week", month: "month" };

function metricFormat(type) {
  if (type === "currency") return money;
  if (type === "percentage") return (v) => percent(v);
  return num;
}
function periodLabel(start, interval, long = false) {
  const date = new Date(start);
  if (interval === "month") return date.toLocaleDateString("en-US", { month: long ? "long" : "short", year: "numeric", timeZone: "UTC" });
  const day = date.toLocaleDateString("en-US", { month: "short", day: "numeric", ...(long ? { year: "numeric" } : {}), timeZone: "UTC" });
  return interval === "week" && long ? `Week of ${day}` : day;
}

for (const button of document.querySelectorAll(".segmented [data-days]")) {
  button.addEventListener("click", () => {
    revenueDays = button.dataset.days;
    for (const other of document.querySelectorAll(".segmented [data-days]")) other.setAttribute("aria-checked", String(other === button));
    run("revenue");
  });
}

// The App Store's Sync numbers, as tiles and table columns: [key, name, kind].
const APP_STORE_NUMBERS = [
  ["sales", "App Store sales", "money"],
  ["proceeds", "App Store proceeds", "money"],
  ["new", "First paid months", "count"],
  ["renewals", "Renewals", "count"],
  ["refunds", "Refunds", "count"],
  ["free", "Months at no charge", "count"],
];

loaders.revenue = async () => {
  const error = $("revenue-error");
  const appStoreError = $("revenue-appstore-error");
  let r;
  try {
    r = await api(`/admin/revenue?days=${revenueDays}`);
  } catch (failure) {
    if (!(failure instanceof ApiError) || failure.code === "not_admin" || failure.status === 0) throw failure;
    error.textContent = failure.message;
    error.hidden = false;
    appStoreError.hidden = true;
    for (const id of ["revenue-tiles", "revenue-polar-tiles", "revenue-appstore-tiles"]) $(id).replaceChildren();
    $("chart-revenue").hidden = true;
    $("revenue-table").tHead.replaceChildren();
    fillTable($("revenue-table"), [], "No numbers.");
    return;
  }
  const polar = r.polar.error ? null : r.polar;
  const a = r.appStore;
  // Polar's periods when it answered; the App Store's have the same starts either way.
  const periods = a.periods;
  error.textContent = polar ? "" : `Polar: ${r.polar.message}`;
  error.hidden = Boolean(polar);
  const appStoreProblem = !a.configured
    ? "App Store: the ASC_* settings aren't there, so there are no iPhone numbers. The Health tab lists them."
    : a.fetched?.error
      ? `App Store: the last try to read Apple's sales reports failed: ${a.fetched.error}`
      : a.unconverted.length
        ? `App Store: no exchange rate for ${a.unconverted.map((u) => `${u.currency} (${num(u.sales)} in sales, ${num(u.proceeds)} in proceeds)`).join(", ")}, so those amounts aren't in the dollars below.`
        : "";
  appStoreError.textContent = appStoreProblem;
  appStoreError.hidden = !appStoreProblem;

  const sources = [
    polar ? `Website and desktop: Polar (${r.environment === "production" ? "live" : "sandbox"})` : null,
    a.through ? `iPhone: App Store sales reports, through ${dateOnly(a.through)}` : a.configured ? "iPhone: App Store sales reports, none read yet" : null,
  ].filter(Boolean);
  $("revenue-source").textContent = `${sources.join(" · ")} · by ${PERIOD[r.interval]}, since ${dateOnly(r.start)}`;

  // Every store together: Polar's revenue and the App Store's sales before fees; after them, Polar's
  // net revenue and the App Store's proceeds.
  const polarTotal = (slug) => (polar && typeof polar.totals[slug] === "number" ? polar.totals[slug] : null);
  const split = (polarCents, appStoreCents) =>
    [polar ? `Polar ${polarCents === null ? "—" : money(polarCents)}` : "Polar unavailable", `App Store ${money(appStoreCents)}`].join(" · ");
  tiles($("revenue-tiles"), [
    {
      label: "Revenue, every store",
      value: money((polarTotal("revenue") ?? 0) + a.totals.sales),
      sub: `${split(polarTotal("revenue"), a.totals.sales)}. Before fees`,
    },
    {
      label: "After fees, every store",
      value: money((polarTotal("net_revenue") ?? 0) + a.totals.proceeds),
      sub: `${split(polarTotal("net_revenue"), a.totals.proceeds)}. Polar's net revenue, Apple's proceeds`,
    },
  ]);

  // Polar's own tiles, as before.
  const known = new Map((polar?.metrics ?? []).map((m) => [m.slug, m]));
  const latest = polar?.periods.at(-1) ?? {};
  const items = [];
  for (const [slug, how] of TILES) {
    const metric = known.get(slug);
    if (!metric) continue;
    const value = how === "latest" ? latest[slug] : polar.totals[slug];
    items.push({ label: metric.name, value: value === null || value === undefined ? "—" : metricFormat(metric.type)(value), sub: how === "latest" ? "Now" : null });
  }
  tiles($("revenue-polar-tiles"), items);
  if (!polar) $("revenue-polar-tiles").replaceChildren(h("p", { class: "muted small" }, `No numbers from Polar: ${r.polar.message}`));

  // Months at no charge only once there are any (Sync has no free trial).
  const appStoreNumbers = APP_STORE_NUMBERS.filter(([key]) => key !== "free" || a.totals.free);
  tiles(
    $("revenue-appstore-tiles"),
    appStoreNumbers.map(([key, name, kind]) => ({
      label: name,
      value: kind === "money" ? money(a.totals[key]) : num(a.totals[key]),
      sub:
        key === "sales"
          ? "What people paid"
          : key === "proceeds"
            ? "What Apple pays"
            : key === "refunds" && a.totals.refunds
              ? "Taken off sales and proceeds"
              : null,
    })),
  );

  $("chart-revenue").hidden = false;
  const polarRevenue = polar && known.has("revenue") ? polar.periods.map((p) => p.revenue || 0) : null;
  columnChart($("chart-revenue"), {
    title: `Revenue per ${PERIOD[r.interval]}`,
    sub: "Before fees: Polar's revenue, and what App Store customers paid",
    labels: periods.map((p) => periodLabel(p.start, r.interval)),
    tips: periods.map((p) => periodLabel(p.start, r.interval, true)),
    series: [
      ...(polarRevenue ? [{ name: "Website and desktop (Polar)", values: polarRevenue, color: "var(--series-1)" }] : []),
      { name: "iPhone (App Store)", values: periods.map((p) => p.sales), color: "var(--series-2)" },
    ],
    format: money,
    axis: (cents) => `$${compact.format(cents / 100)}`,
    empty: "No revenue in this range yet.",
  });

  const columns = [
    ...(polar?.metrics ?? []).map((m) => ({ name: `${m.name} (Polar)`, value: (i) => polar.periods[i]?.[m.slug], format: metricFormat(m.type) })),
    ...appStoreNumbers.map(([key, name, kind]) => ({
      name: kind === "money" ? name : `${name} (App Store)`,
      value: (i) => periods[i][key],
      format: kind === "money" ? money : num,
    })),
  ];
  $("revenue-table").tHead.replaceChildren(
    h("tr", {}, h("th", { scope: "col" }, "Period"), columns.map((column) => h("th", { scope: "col", class: "num" }, column.name))),
  );
  fillTable(
    $("revenue-table"),
    periods
      .map((period, i) =>
        h(
          "tr",
          {},
          h("td", {}, periodLabel(period.start, r.interval, true)),
          columns.map((column) => {
            const value = column.value(i);
            return h("td", { class: "num" }, value === null || value === undefined ? "—" : column.format(value));
          }),
        ),
      )
      .reverse(),
    "No periods.",
  );
};

/* ---------- Health ---------- */

const PROBLEM = { email: "Email not sent", webhook: "Webhook failed", rate_limit: "Rate limit hit" };
// What each counted event is, in the order the Activity table lists them.
const ACTIVITY = {
  "sign_in:web": "Sign-ins on the website",
  "sign_in:desktop": "Sign-ins in the app",
  "sign_in:link": "The app opening the website signed in",
  "email:sign-in code": "Sign-in codes emailed",
  "checkout:sync": "Sync checkouts opened",
  "sync_upload:ok": "Budgets uploaded to sync",
  "sync_upload:conflict": "Sync uploads refused: another computer synced first",
  "account_deleted:": "Accounts deleted by their owners",
};
const activityOrder = Object.keys(ACTIVITY);
const activityRank = (key) => (activityOrder.includes(key) ? activityOrder.indexOf(key) : activityOrder.length);

let reportOffset = 0;
let reportsBusy = false;

async function loadAssistantReports(offset = reportOffset) {
  if (reportsBusy) return;
  reportsBusy = true;
  $("assistant-reports-newer").disabled = true;
  $("assistant-reports-older").disabled = true;
  setStatus($("assistant-reports-status"), "");
  try {
    const data = await api(`/admin/assistant-reports?offset=${offset}`);
    reportOffset = offset;
    $("assistant-reports").replaceChildren(...data.reports.map((report) => {
      const remove = h("button", { class: "btn btn-sm", type: "button", onclick: async () => {
        if (!window.confirm(`Delete report ${report.id}? This cannot be undone.`)) return;
        remove.disabled = true;
        try {
          await api(`/admin/assistant-reports/${encodeURIComponent(report.id)}`, { method: "DELETE" });
          loaded.delete("log");
          await loadAssistantReports();
        } catch (error) {
          setStatus($("assistant-reports-status"), error.message, "error");
          remove.disabled = false;
        }
      } }, "Delete report");
      // Treat submitted text as text, including markup, links and instructions.
      return h("details", { class: "assistant-report" },
        h("summary", {}, `${when(report.createdAt)} · ${report.id}`),
        h("p", {}, h("strong", {}, "Reason: "), report.reason || "No reason supplied."),
        h("pre", {}, report.reply), remove);
    }));
    if (!data.reports.length) $("assistant-reports").append(h("p", { class: "muted" }, "No reports on this page."));
    $("assistant-reports-newer").disabled = reportOffset === 0;
    $("assistant-reports-older").disabled = !data.hasMore;
  } catch (error) {
    setStatus($("assistant-reports-status"), error.message, "error");
    $("assistant-reports-newer").disabled = reportOffset === 0;
  } finally {
    reportsBusy = false;
  }
}

$("assistant-reports-newer").addEventListener("click", () => loadAssistantReports(Math.max(0, reportOffset - 50)));
$("assistant-reports-older").addEventListener("click", () => loadAssistantReports(reportOffset + 50));

loaders.health = async () => {
  await loadAssistantReports();
  const data = await api("/admin/health");
  const mail = data.emails;
  const usage = (sent, limit) => badge(`${num(sent)} of ${num(limit)}`, nearLimit(sent, limit) ? "warn" : "success");
  const late = cleanupLate(data.lastCleanup, data.countingSince);
  $("activity-limits").replaceChildren(
    h("li", {}, usage(mail.today, mail.perDay), "Emails sent today"),
    h("li", {}, usage(mail.month, mail.perMonth), "Emails sent this month"),
    h(
      "li",
      {},
      data.lastCleanup ? badge(dateOnly(data.lastCleanup), late ? "warn" : "success") : badge("Not yet", late ? "warn" : ""),
      "Daily clean-up last ran",
    ),
  );
  $("activity-note").textContent = data.countingSince
    ? `Daily totals counted since ${dateOnly(data.countingSince)}, nothing about who. Email limits are Resend's free plan.`
    : "Nothing counted yet: counting starts with this version of the Worker. Email limits are Resend's free plan.";
  fillTable(
    $("activity-table"),
    [...data.activity]
      .sort((a, b) => activityRank(`${a.name}:${a.detail}`) - activityRank(`${b.name}:${b.detail}`))
      .map((row) =>
        h(
          "tr",
          {},
          h("td", {}, ACTIVITY[`${row.name}:${row.detail}`] || `${row.name}${row.detail ? ` (${row.detail})` : ""}`),
          h("td", { class: "num" }, num(row.last7)),
          h("td", { class: "num" }, num(row.last30)),
        ),
      ),
    "Nothing in the last 30 days.",
  );
  $("settings").replaceChildren(
    ...data.settings.map((setting) =>
      h(
        "li",
        {},
        setting.value ? badge(setting.value, setting.ok ? "success" : "warn") : setting.ok ? badge("Set", "success") : badge("Not set", "warn"),
        h("code", {}, setting.name),
      ),
    ),
  );
  fillTable(
    $("problems-table"),
    data.problems.map((p) =>
      h("tr", {}, h("td", { class: "mono" }, when(p.at)), h("td", {}, PROBLEM[p.kind] || p.kind), h("td", {}, p.subject), h("td", { class: "detail" }, p.detail)),
    ),
    "No problems in the last 90 days.",
  );
  fillTable(
    $("webhook-types"),
    data.webhookTypes.map((w) => h("tr", {}, h("td", { class: "mono" }, w.type), h("td", { class: "num" }, num(w.n)), h("td", {}, when(w.last)))),
    "No webhooks in the last 30 days.",
  );
  fillTable(
    $("webhook-recent"),
    data.webhooks.map((w) => h("tr", {}, h("td", { class: "mono" }, w.type), h("td", {}, when(w.at)))),
    "No webhooks yet.",
  );
};

/* ---------- Log ---------- */

// delete_android_tester is from the email sign-up for the Android test, gone since 14 November
// 2026; older log entries still use it.
const ACTIONS = {
  delete_assistant_report: "Deleted assistant report",
  delete_android_tester: "Removed an Android tester",
  add_request: "Added a request",
  update_request: "Changed a request",
  delete_request: "Deleted a request",
  add_request_ask: "Added someone who asked",
  told_request_ask: "Marked someone as told",
  untold_request_ask: "Unmarked someone as told",
  delete_request_ask: "Removed someone who asked",
};

loaders.log = async () => {
  const { entries } = await api("/admin/log");
  fillTable(
    $("log-table"),
    entries.map((e) =>
      h(
        "tr",
        {},
        h("td", { class: "mono" }, when(e.at)),
        h("td", {}, e.admin),
        h("td", {}, ACTIONS[e.action] || e.action),
        h("td", { class: "detail" }, e.detail),
      ),
    ),
    "Nothing changed from this page yet.",
  );
};

/* ---------- Start ---------- */

const first = location.hash.slice(1);
select(loaders[first] ? first : "overview");
// The header (who's signed in, sandbox or live) comes with the overview.
if (current !== "overview") run("overview");
