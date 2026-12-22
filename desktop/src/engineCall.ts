import { invoke } from "@tauri-apps/api/core";

/** A refusal from the runtime: its code (`CONFLICT`, `STALE_PREVIEW`, …, or null), apart from the
 * message people read, as the envelope gives them (runtime.rs `envelope`). */
export class EngineError extends Error {
  constructor(
    readonly code: string | null,
    message: string,
  ) {
    super(message);
    this.name = "EngineError";
  }
  toString() {
    return this.message;
  }
}
/** The code of a thrown refusal from the runtime, or null. */
export const codeOf = (e: unknown) => (e instanceof EngineError ? e.code : null);

/** What the host answers (runtime.rs `envelope`): the method's reply under `ok`, or its refusal. */
type Envelope<T> = { ok?: T; error?: { code: string | null; message: string } };

/**
 * One of the runtime's methods (runtime.rs `Runtime::dispatch`), by the name the phones send, with
 * its parameters, answered as the phones are answered: the budget, its library, the account and
 * sync, the bank connections, the assistant and the engine, through the host's one door,
 * `engine_call`. Its reply, or its refusal thrown as an `EngineError`. The host's other commands are
 * the desktop's own (files, updates, printing).
 */
export async function engineCall<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
  const keyed = typeof params.requestId === "string" && params.requestId.length > 0 &&
    ["edit_budget", "undo_budget", "redo_budget", "restore_recovery"].includes(method);
  const call = async () => {
    const answer = await invoke<Envelope<T>>("engine_call", { method, params });
    if (answer?.error) throw new EngineError(answer.error.code, answer.error.message);
    if (!answer || !Object.hasOwn(answer, "ok")) throw new Error("Invalid engine response");
    return answer.ok as T;
  };
  try {
    return await call();
  } catch (error) {
    if (!keyed || error instanceof EngineError) throw error;
    // A committed edit may have lost its reply. Only repeat the same request.
    return call();
  }
}
