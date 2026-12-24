// A real Rust service on a disposable data directory, shared by local QA harnesses.
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { web } from "./sync-v2-local.mjs";

export function serviceDevice(name, folder, program, fault) {
  if (!/^http:\/\/127\.0\.0\.1:\d+$/.test(fault.url)) throw Error("Expected an isolated local Worker");
  const d = { name, fault, folder, pending: new Map(), child: null, stderr: "", next: 0 };
  d.start = (next = program) => {
    program = next;
    d.child = spawn(program, ["device", folder], {
      cwd: web,
      env: { ...process.env, URBUDGET_API: fault.url, LOCAL_BUDGET_DATA_DIR: folder, COMPUTERNAME: name, ...d.env },
      windowsHide: true,
      stdio: ["pipe", "pipe", "pipe"],
    });
    d.child.stderr.on("data", (data) => {
      d.stderr += data;
    });
    createInterface({ input: d.child.stdout }).on("line", (line) => {
      try {
        const reply = JSON.parse(line),
          pending = d.pending.get(reply.id);
        if (!pending) return;
        d.pending.delete(reply.id);
        clearTimeout(pending.timer);
        reply.ok
          ? pending.resolve(reply.value)
          : pending.reject(new Error(`${name}: ${pending.method}: ${reply.error}`));
      } catch (error) {
        d.stderr += `${error}\n${line}\n`;
      }
    });
  };
  d.call = (method, params = {}) =>
    new Promise((resolve, reject) => {
      const id = ++d.next;
      const timer = setTimeout(() => {
        d.pending.delete(id);
        reject(new Error(`${name}: ${method} timed out: ${d.stderr}`));
      }, Number(process.env.SYNC_QA_TIMEOUT) || 45000);
      d.pending.set(id, { resolve, reject, timer, method });
      d.child.stdin.write(JSON.stringify({ id, method, params }) + "\n");
    });
  d.halt = async () => {
    const child = d.child;
    child.kill();
    await new Promise((r) => child.once("exit", r));
  };
  d.restart = async () => {
    await d.halt();
    d.start();
  };
  d.stop = () => {
    d.child.kill();
    fault.stop();
    for (const p of d.pending.values()) clearTimeout(p.timer);
  };
  d.start();
  return d;
}
