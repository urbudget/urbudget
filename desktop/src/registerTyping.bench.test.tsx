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
  const started = performance.now();
  render(
    <ToastProvider>
      <Register budget={workload.budget} accountId="all" edit={() => {}} transform={async () => {}} onEdit={() => {}} />
    </ToastProvider>,
  );
  const initial = performance.now() - started;
  const input = screen.getByLabelText("Search transactions");
  const type = (value: string) => {
    const at = performance.now();
    act(() => {
      fireEvent.change(input, { target: { value } });
    });
    return performance.now() - at;
  };
  // The keystrokes, phrase by phrase: each phrase starts from one character in an empty field.
  const phrases: string[][] = [];
  for (const keys of workload.keystrokes) {
    if ([...keys].length === 1 || !phrases.length) phrases.push([]);
    phrases[phrases.length - 1].push(keys);
  }
  const samples: number[] = [];
  const byPhrase = new Map<string, number[]>();
  for (let pass = 0; pass < 4; pass++) {
    for (const phrase of phrases) {
      type("");
      for (const keys of phrase) {
        const ms = type(keys);
        if (pass === 0) continue;
        samples.push(ms);
        const name = phrase[phrase.length - 1];
        byPhrase.set(name, [...(byPhrase.get(name) ?? []), ms]);
      }
    }
  }
  samples.sort((a, b) => a - b);
  const result = {
    client: "desktop",
    label: env.URBUDGET_SEARCH_BENCH_LABEL ?? "",
    environment: "host, vitest jsdom, Register component, React commit",
    transactions: workload.budget.transactions.length,
    keystrokes: workload.keystrokes.length,
    samples: samples.length,
    initialMs: Math.round(initial),
    p50: +percentile(samples, 0.5).toFixed(1),
    p95: +percentile(samples, 0.95).toFixed(1),
    max: +samples[samples.length - 1].toFixed(1),
    phrases: Object.fromEntries([...byPhrase].map(([k, v]) => {
      const s = [...v].sort((a, b) => a - b);
      return [k, { p50: +percentile(s, 0.5).toFixed(1), p95: +percentile(s, 0.95).toFixed(1) }];
    })),
  };
  console.log(`register-typing ${JSON.stringify(result)}`);
  if (env.URBUDGET_SEARCH_BENCH_OUT) fs.writeFileSync(env.URBUDGET_SEARCH_BENCH_OUT, JSON.stringify(result, null, 2));
  vi.useRealTimers();
});
