// The runtime's envelope (runtime.rs `envelope`) around a test's stand-in for the host's
// `engine_call`: the reply under `ok`, or what it throws under `error`, with a leading `CODE:` taken
// apart from the message as the runtime does (`failure`).
export async function envelope(run: () => unknown) {
  try {
    return { ok: await run() };
  } catch (e) {
    const text = e instanceof Error ? e.message : String(e);
    const coded = /^([A-Z][A-Z0-9_]+):\s*([\s\S]*)$/.exec(text);
    return { error: coded ? { code: coded[1], message: coded[2] } : { code: null, message: text } };
  }
}
