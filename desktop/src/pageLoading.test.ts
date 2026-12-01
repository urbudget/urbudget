// Pages load the one way (ui/page.tsx): what they showed at once, quiet while it's quick, one
// indicator when it's slow. This keeps them to it: outside the shared pieces in src/ui/, no page
// puts up a spinner of its own (LoaderCircle, or anything given the spinning `spin` class), or
// words that say it's busy ("Loading…", "Saving…", "Reading the file…"), except as what it hands
// those pieces (SlowSpinner's words, BusyLabel's `working`). What's left is listed below, by its
// exact line and how many times it's there, each with why it is its own thing rather than a page
// loading: an action under way, mostly, that has its own reason to say so at once.
import { describe, expect, it, vi } from "vitest";

type Fs = {
  readdirSync(path: string, options: { withFileTypes: true }): { name: string; isDirectory(): boolean }[];
  readFileSync(path: string, encoding: "utf8"): string;
};
const fs = await vi.importActual<Fs>("node:fs");

/** The app's own components (not tests, not the shared pieces in src/ui/), from the desktop folder the tests run in. */
function sources(dir = "src"): { name: string; text: string }[] {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = `${dir}/${entry.name}`;
    if (entry.isDirectory()) return path === "src/ui" ? [] : sources(path);
    if (!entry.name.endsWith(".tsx") || entry.name.includes(".test.")) return [];
    return [{ name: path, text: fs.readFileSync(path, "utf8") }];
  });
}

/** A spinner of a page's own, or words that say it's busy: a quoted string with a word in -ing that ends in "…". */
const BUSY = [/<LoaderCircle\b/, /className=.*(["'`\s{]|^)spin(["'`\s}]|$)/, /["'`][^"'`]*\b[A-Za-z]+ing\b[^"'`]*…["'`]/, /\bLoading\.\.\./];
/** What a line hands the shared pieces, which say it only when it's slow. */
const HANDED = [/<SlowSpinner\b/, /<BusyLabel\b/, /\bworking=/, /<PageProgressSlot\b/];

/** What may stay: a file, its exact line (trimmed), how many times it's there, and why. */
const ALLOWED: { file: string; line: string; count: number; why: string }[] = [
  {
    file: "src/App.tsx",
    line: 'loading: msg("Opening…"),',
    count: 1,
    why: "The save chip's word for a budget still opening: the chip shows its state only once it has lasted 700 ms (useSteady).",
  },
  {
    file: "src/App.tsx",
    line: 'saving: msg("Saving…"),',
    count: 1,
    why: "The save chip's word for a save under way: shown only once the save has lasted 700 ms (useSteady).",
  },
  {
    file: "src/App.tsx",
    line: '{sync === "saving" ? <LoaderCircle size={13} className="spin" /> : <span className="dot" />}',
    count: 1,
    why: "The save chip's own state, which it shows only once a save has lasted 700 ms (useSteady).",
  },
  {
    file: "src/App.tsx",
    line: '<p>{model.calculationError ? t("Could not calculate {month}: {error}", { month: monthName(month), error: model.calculationError }) : model.error || (budget ? t("Updating {month} totals…", { month: monthName(month) }) : t("Opening your budget…"))}</p>',
    count: 1,
    why: "The window's own opening screen, before there's a budget to show at all: it says what it's opening.",
  },
  {
    file: "src/CloudBadges.tsx",
    line: 'const routine = (label: string) => label === msg("Waiting to sync") || label === msg("Syncing…");',
    count: 1,
    why: "The sync chip's states: it holds a routine one back for 10 s (useSteady), so a sync doesn't flash it.",
  },
  {
    file: "src/CloudBadges.tsx",
    line: '? msg("Syncing…")',
    count: 1,
    why: "The sync chip's word for a sync under way, held back like its other routine states (useSteady).",
  },
  {
    file: "src/CloudBadges.tsx",
    line: '<Icon size={13} className={spinning ? "spin" : undefined} />',
    count: 1,
    why: "The sync chip's icon turns only once a sync has lasted (useLasted): the chip's own state.",
  },
  {
    file: "src/UpdateNotice.tsx",
    line: '? t("Waiting for Microsoft Store…")',
    count: 1,
    why: "An update the person started, waiting on the Store: seconds to minutes, said at once.",
  },
  {
    file: "src/UpdateNotice.tsx",
    line: '<LoaderCircle size={13} className="spin" />',
    count: 1,
    why: "The update chip while an update downloads or installs: an action the person started, with its percentage beside it.",
  },
  {
    file: "src/UpdateNotice.tsx",
    line: '<LoaderCircle size={14} className="spin" />',
    count: 2,
    why: "Install and Check now, in their own buttons while they run: a download and a network check the person started.",
  },
  {
    file: "src/UpdateNotice.tsx",
    line: '? t("Installing…")',
    count: 1,
    why: "Install's own label while the installer runs: seconds, and the window then restarts.",
  },
  {
    file: "src/UpdateNotice.tsx",
    line: '{phase === "checking" ? t("Checking…") : t("Check now")}',
    count: 1,
    why: "Check now's label while the update server answers: the button's own state, asked for by the person.",
  },
  {
    file: "src/UpdateNotice.tsx",
    line: '<LoaderCircle className="spin" />',
    count: 1,
    why: "Installing an update: a blocking dialog with the installer's progress, while the window can't be used.",
  },
  {
    file: "src/YnabImport.tsx",
    line: 'setMessage(t("Importing…"));',
    count: 1,
    why: "A YNAB import downloads the whole plan over the network and checks it: minutes, with progress said as it goes.",
  },
  {
    file: "src/YnabImport.tsx",
    line: '? plansSlow ? t("Loading your plans…") : ""',
    count: 1,
    why: "The plan select's one option while YNAB is asked for the plans, said only once slow; a select's option can hold only words.",
  },
  {
    file: "src/assistant/Assistant.tsx",
    line: '<LoaderCircle size={15} className="spin" aria-hidden />{" "}',
    count: 1,
    why: "Signing in: waiting on the person, in their browser, beside the way to cancel; not something loading.",
  },
  {
    file: "src/assistant/Assistant.tsx",
    line: '{t("Finish signing in in your browser…")}',
    count: 1,
    why: "Signing in: what the person is to do next, in their browser, said at once.",
  },
  {
    file: "src/assistant/Assistant.tsx",
    line: '<LoaderCircle size={12} className="spin" aria-hidden /> {t("Attaching…")}',
    count: 1,
    why: "A file being attached, on its own chip in the message box: it holds the attachment's place from the moment it's chosen.",
  },
  {
    file: "src/assistant/AssistantSettings.tsx",
    line: '<LoaderCircle size={14} className="spin" /> {t("Cancel sign-in")}',
    count: 1,
    why: "Signing in: waiting on the person, in their browser, on the button that cancels it.",
  },
  {
    file: "src/assistant/ProposalCard.tsx",
    line: "const icon = (usual: ReactNode) => (slow && main ? <LoaderCircle size={13} className=\"spin\" aria-hidden /> : usual);",
    count: 1,
    why: "A card's action under way takes its button's icon only once it's slow (useLasted), so the button keeps its size.",
  },
];

describe("page loading", () => {
  const found = sources().flatMap(({ name, text }) =>
    text
      .split("\n")
      .map((line, i) => ({ file: name, at: i + 1, line: line.trim() }))
      .filter(({ line }) => !line.startsWith("//") && !line.startsWith("*") && BUSY.some((pattern) => pattern.test(line)))
      .filter(({ line }) => !HANDED.some((pattern) => pattern.test(line))),
  );
  const allowed = (file: string, line: string) => ALLOWED.find((entry) => entry.file === file && entry.line === line);

  it("finds the app's components", () => {
    expect(sources().length).toBeGreaterThan(50);
  });

  it("finds what it looks for", () => {
    const busy = (line: string) => BUSY.some((pattern) => pattern.test(line));
    expect(busy('<RefreshCw size={14} className={busy ? "spin" : undefined} />')).toBe(true);
    expect(busy('<p className="help">{t("Reading the file…")}</p>')).toBe(true);
    expect(busy('{busy ? t("Saving…") : t("Save")}')).toBe(true);
    expect(busy("<LoaderCircle size={14} />")).toBe(true);
    expect(busy('<p className="spinach">{t("Sync now")}</p>')).toBe(false);
  });

  it("leaves spinners and busy words to the shared pieces", () => {
    const stray = found.filter(({ file, line }) => !allowed(file, line)).map(({ file, at, line }) => `${file}:${at}  ${line}`);
    expect(stray, "Use usePageData with PageProgress, SlowSpinner, Placeholder, BusySpinner or BusyLabel (src/ui/page.tsx), or list it here with why").toEqual([]);
  });

  it("lists each one as often as it's there, and nothing that isn't there any more", () => {
    const counts = ALLOWED.map((entry) => ({ ...entry, there: found.filter(({ file, line }) => file === entry.file && line === entry.line).length }));
    expect(counts.filter((entry) => entry.there !== entry.count).map(({ file, line, count, there }) => ({ file, line, count, there }))).toEqual([]);
  });

  it("says why each one stays", () => {
    for (const entry of ALLOWED) expect(entry.why.length, `${entry.file}: ${entry.line}`).toBeGreaterThan(30);
  });
});
