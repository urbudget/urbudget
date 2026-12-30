// The real engine for the desktop's tests (crates/urbudget-core/examples/test_engine.rs): built
// once before a run (vitest.config.ts's globalSetup), then one process per test worker, asked a
// JSON line at a time. src/testEngine.ts gives it the bridge's shape.
import { spawn, spawnSync } from "node:child_process";
import { homedir } from "node:os";
import { delimiter, dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { MessageChannel, Worker, receiveMessageOnPort, workerData } from "node:worker_threads";

const crates = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "crates");
const binary = join(process.env.CARGO_TARGET_DIR || join(crates, "target"), "debug", "examples", process.platform === "win32" ? "test_engine.exe" : "test_engine");

/** globalSetup: builds the example, reusing crates/target. */
export function setup() {
  const built = spawnSync("cargo", ["build", "--quiet", "--manifest-path", join(crates, "Cargo.toml"), "-p", "urbudget-core", "--features", "feature-release", "--example", "test_engine"], {
    stdio: "inherit",
    env: { ...process.env, PATH: `${join(homedir(), ".cargo", "bin")}${delimiter}${process.env.PATH ?? ""}` },
  });
  if (built.status !== 0) throw new Error(`Building the test engine failed (${built.error?.message ?? `exit ${built.status}`}).`);
  // Run once here, with nothing asked: macOS checks a newly built program the first time it starts,
  // about a second that would otherwise come out of the first test's own.
  spawnSync(binary, [], { input: "", stdio: ["pipe", "ignore", "ignore"], timeout: 30_000 });
}

let engine = null;
function start() {
  const child = spawn(binary, [], { stdio: ["pipe", "pipe", "inherit"] });
  const waiting = new Map();
  const fail = (error) => {
    for (const { reject } of waiting.values()) reject(error);
    waiting.clear();
    engine = null;
  };
  createInterface({ input: child.stdout }).on("line", (line) => {
    const reply = JSON.parse(line);
    const asked = waiting.get(reply.id);
    waiting.delete(reply.id);
    if (!asked) return;
    if (reply.error != null) asked.reject(new Error(reply.error));
    else asked.resolve(reply.ok);
  });
  child.on("error", fail);
  child.on("exit", (code) => fail(new Error(`The test engine stopped (${code}).`)));
  // A worker ends when its tests do, whatever the engine is doing.
  child.unref();
  child.stdin.unref?.();
  child.stdout.unref?.();
  return { child, waiting, next: 0 };
}

/** One request (`{method, budget?, params?, steps?}`); its `ok` answer, or its error thrown. */
export function ask(request) {
  engine ??= start();
  const { child, waiting } = engine;
  const id = ++engine.next;
  const answer = new Promise((resolve, reject) => {
    waiting.set(id, { resolve, reject });
    child.stdin.write(`${JSON.stringify({ ...request, id })}\n`);
  });
  waiting.get(id).answer = answer;
  return answer;
}

/** The requests not answered yet, settled or not. */
export const pending = () => [...(engine?.waiting.values() ?? [])].map((w) => w.answer.catch(() => {}));

// Answered at once, for what a test's component reads as it renders: a second engine process,
// kept by a worker thread, while this thread waits for its reply (Atomics.wait). Its register
// handles are its own, apart from `ask`'s.
let sync = null;
function startSync() {
  const signal = new Int32Array(new SharedArrayBuffer(4));
  const { port1, port2 } = new MessageChannel();
  const worker = new Worker(new URL(import.meta.url), { workerData: { testEngineWorker: true, signal, port: port2 }, transferList: [port2] });
  worker.unref();
  port1.unref();
  return { signal, port: port1 };
}
if (workerData?.testEngineWorker) {
  const { signal, port } = workerData;
  const child = spawn(binary, [], { stdio: ["pipe", "pipe", "inherit"] });
  child.on("exit", (code) => answer(JSON.stringify({ error: `The test engine stopped (${code}).` })));
  const answer = (line) => {
    port.postMessage(line);
    Atomics.store(signal, 0, 1);
    Atomics.notify(signal, 0);
  };
  createInterface({ input: child.stdout }).on("line", answer);
  port.on("message", (line) => child.stdin.write(`${line}\n`));
}

/** As `ask`, answered before it returns: its `ok` answer, or its error thrown. */
export function askSync(request) {
  sync ??= startSync();
  Atomics.store(sync.signal, 0, 0);
  sync.port.postMessage(JSON.stringify({ ...request, id: 0 }));
  if (Atomics.wait(sync.signal, 0, 0, 60000) === "timed-out") throw new Error("The test engine didn't answer.");
  const reply = JSON.parse(receiveMessageOnPort(sync.port).message);
  if (reply.error != null) throw new Error(reply.error);
  return reply.ok;
}
