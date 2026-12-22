/**
 * Register typing on the shared search workload (Search UrBudget, Request 57, check S05): the
 * register's search field takes each state of the workload's keystrokes, and each is timed from
 * the change to React's commit of the filtered list (jsdom on the host: React work, not frames).
 *
 * Opt-in, as the Rust benchmarks are: write the workload, then run with URBUDGET_SEARCH_BENCH=1.
 *
 *   cargo run -p urbudget-core --features test-support --example search_workload -- crates/target/search-workload/workload.json
 *   URBUDGET_SEARCH_BENCH=1 URBUDGET_SEARCH_BENCH_LABEL=baseline npx vitest run src/registerTyping.bench.test.tsx
 *
 * One warm-up pass, then three timed passes of every keystroke; p50 and p95 are over all timed
 * keystrokes (the sorted sample at ⌈0.5n⌉ and ⌈0.95n⌉), as the phones' benchmarks report them.
 *
 * On the shared matcher (Register.tsx from Request 57), the register's reads answer with the
 * engine's own replies, written beforehand by the core's benchmark, at once: the time is the
 * register's work with the matches (decoding them, filtering, sorting, rendering). The engine's
 * own time per keystroke is the core benchmark's, and IPC isn't in either.
 *
 *   URBUDGET_REGISTER_REPLIES=crates/target/search-workload/core-replies.json \
 *     cargo run --release -p urbudget-core --example register_bench -- crates/target/search-workload/workload.json
 *   URBUDGET_SEARCH_REPLIES=../crates/target/search-workload/core-replies.json URBUDGET_SEARCH_BENCH=1 ... npx vitest run src/registerTyping.bench.test.tsx
 */
import { expect, it, vi } from "vitest";
import { act, fireEvent, render, screen } from "@testing-library/react";
import type { Budget } from "./types";

vi.mock("./bridge", () => ({ api: {} }));
import { Register } from "./Register";
import { ToastProvider } from "./ui";

type Env = Record<string, string | undefined>;
const env: Env = (globalThis as unknown as { process?: { env: Env } }).process?.env ?? {};
const enabled = env.URBUDGET_SEARCH_BENCH === "1";
const path = env.URBUDGET_SEARCH_WORKLOAD ?? "../crates/target/search-workload/workload.json";
type Fs = { readFileSync(path: string, encoding: string): string; writeFileSync(path: string, data: string): void };
type Workload = { format: string; version: number; today: string; keystrokes: string[]; budget: Budget };

export const percentile = (sorted: number[], p: number) => sorted[Math.max(0, Math.ceil(p * sorted.length) - 1)];

it.runIf(enabled)("register typing on the shared search workload", { timeout: 1_800_000 }, async () => {
  const fs = (await import(/* @vite-ignore */ "node:fs" as string)) as Fs;
  const text = fs.readFileSync(path, "utf8");
  const workload = JSON.parse(text) as Workload;
  expect(workload.format).toBe("urbudget-search-workload");
  vi.useFakeTimers({ toFake: ["Date"], now: new Date(`${workload.today}T12:00:00`) });
  // The engine's replies, when the register asks the shared matcher (imported only then, so this
  // file also runs on a register from before it).
  let engine = "";
  let expected: ((text: string) => number) | null = null;
  if (env.URBUDGET_SEARCH_REPLIES) {
    type Replies = { account: string; today: string; prepared: unknown; replies: Record<string, unknown> };
    const dump = JSON.parse(fs.readFileSync(env.URBUDGET_SEARCH_REPLIES, "utf8")) as Replies;
    expect(dump.today).toBe(workload.today);
    // A glob, so a register from before the shared matcher (no registerReads.ts) still builds this file.
    type Glob = { glob(pattern: string): Record<string, () => Promise<unknown>> };
    const load = (import.meta as unknown as Glob).glob("./registerReads.ts")["./registerReads.ts"];
    if (!load) throw new Error("this register has no shared matcher reads");
    const reads = (await load()) as { standInRegisterReads(reads: unknown): void };
    const answer = (query: { text: string; terms: unknown[]; dates?: unknown }) => {
      const reply = dump.replies[query.text];
      if (!reply || query.terms.length || query.dates) throw new Error(`no engine reply for ${JSON.stringify(query)}`);
      return reply;
    };
    reads.standInRegisterReads({
      prepare: async () => dump.prepared,
      query: async (_handle: string, query: { text: string; terms: unknown[] }) => answer(query),
      release: () => {},
      now: { prepare: () => dump.prepared, query: (_handle: string, query: { text: string; terms: unknown[] }) => answer(query) },
    });
    engine = ", engine replies precomputed (core register_bench)";
    expected = (text) => (dump.replies[text] as { count: number }).count;
  }
  const started = performance.now();
  render(
    <ToastProvider>
      <Register budget={workload.budget} accountId="all" edit={() => {}} transform={async () => {}} onEdit={() => {}} />
    </ToastProvider>,
  );
  const initial = performance.now() - started;
  const input = screen.getByLabelText("Search transactions");
  // Wall time, and the process's CPU time over the same span: on a loaded host the second is the
  // work itself, without the time spent waiting for a core.
  type Cpu = { cpuUsage(previous?: { user: number; system: number }): { user: number; system: number } };
  const cpu = (globalThis as unknown as { process: Cpu }).process;
  let lastCpu = 0;
  const type = (value: string) => {
    const at = performance.now();
    const before = cpu.cpuUsage();
    act(() => {
      fireEvent.change(input, { target: { value } });
    });
    const used = cpu.cpuUsage(before);
    lastCpu = (used.user + used.system) / 1000;
    return performance.now() - at;
  };
  // The keystrokes, phrase by phrase: each phrase starts from one character in an empty field.
  const phrases: string[][] = [];
  for (const keys of workload.keystrokes) {
    if ([...keys].length === 1 || !phrases.length) phrases.push([]);
    phrases[phrases.length - 1].push(keys);
  }
  const samples: number[] = [];
  const cpuSamples: number[] = [];
  const counts: Record<string, number> = {};
  const byKeys: Record<string, number[]> = {};
  const byPhrase = new Map<string, number[]>();
  for (let pass = 0; pass < 4; pass++) {
    for (const phrase of phrases) {
      type("");
      for (const keys of phrase) {
        const ms = type(keys);
        if (pass === 0) {
          // Untimed: how many receipts the register lists (the toolbar's count), and on the shared
          // matcher, that it's what the engine matched.
          const listed = Number(document.querySelector(".register-toolbar .count")!.textContent!.replace(/\D/g, ""));
          counts[keys] = listed;
          if (expected) expect(listed).toBe(expected(keys));
          continue;
        }
        samples.push(ms);
        cpuSamples.push(lastCpu);
        (byKeys[keys] ??= []).push(+ms.toFixed(2));
        const name = phrase[phrase.length - 1];
        byPhrase.set(name, [...(byPhrase.get(name) ?? []), ms]);
      }
    }
  }
  samples.sort((a, b) => a - b);
  cpuSamples.sort((a, b) => a - b);
  const result = {
    client: "desktop",
    label: env.URBUDGET_SEARCH_BENCH_LABEL ?? "",
    environment: `host, vitest jsdom, Register component, React commit${engine}`,
    transactions: workload.budget.transactions.length,
    keystrokes: workload.keystrokes.length,
    samples: samples.length,
    initialMs: Math.round(initial),
    p50: +percentile(samples, 0.5).toFixed(1),
    p95: +percentile(samples, 0.95).toFixed(1),
    max: +samples[samples.length - 1].toFixed(1),
    cpuP50: +percentile(cpuSamples, 0.5).toFixed(1),
    cpuP95: +percentile(cpuSamples, 0.95).toFixed(1),
    listed: counts,
    // Each keystroke state's timed samples, to compare states that list the same receipts.
    byKeys,
    phrases: Object.fromEntries([...byPhrase].map(([k, v]) => {
      const s = [...v].sort((a, b) => a - b);
      return [k, { p50: +percentile(s, 0.5).toFixed(1), p95: +percentile(s, 0.95).toFixed(1) }];
    })),
  };
  console.log(`register-typing ${JSON.stringify(result)}`);
  if (env.URBUDGET_SEARCH_BENCH_OUT) fs.writeFileSync(env.URBUDGET_SEARCH_BENCH_OUT, JSON.stringify(result, null, 2));
  vi.useRealTimers();
});
