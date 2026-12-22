// Executable Stage 4 design examples. No product code, network or persistent state.
// The real Worker and Rust clients must pass the same scenarios before rollout.
import assert from "node:assert/strict";
import test from "node:test";

const row = (recipient, through, epoch = "e") =>
  ({ live_recipient: recipient, live_epoch: epoch, live_sequence: String(through) });

// Input is the committed feed INSERT results only. No subsequent membership lookup.
function hints(results) {
  const byScope = new Map();
  for (const { results: rows } of results) {
    for (const { live_recipient: recipient, live_epoch: epoch, live_sequence: through } of rows) {
      const key = JSON.stringify([recipient, epoch]);
      const previous = byScope.get(key);
      if (!previous || BigInt(through) > BigInt(previous.frame.through)) {
        byScope.set(key, { recipient, frame: { v: 1, type: "changed", epoch, through } });
      }
    }
  }
  return [...byScope.values()];
}

function device(epoch, cursor) {
  return { epoch, cursor: BigInt(cursor), highestHint: 0n, grants: new Map(), pending: new Map(), fences: new Map() };
}

function wake(d, frame) {
  if (frame.v !== 1 || frame.type !== "changed" || frame.epoch !== d.epoch) return false;
  const target = BigInt(frame.through);
  if (target <= d.cursor || target <= d.highestHint) return false;
  d.highestHint = target;
  return true;
}

// A complete page transaction. Each row already includes the result of current HTTP
// authorization. A removal refers only to the old grant. A newly installed grant
// starts without pending work inherited from that old grant.
function applyPage(d, epoch, after, through, events) {
  assert.equal(epoch, d.epoch);
  assert.equal(BigInt(after), d.cursor);
  const next = structuredClone(d);
  for (const e of events) {
    assert.equal(BigInt(e.seq), next.cursor + 1n);
    assert.ok(BigInt(e.seq) <= BigInt(through));
    const old = next.grants.get(e.uid);
    const fence = next.fences.get(e.uid) ?? 0n;
    const access = BigInt(e.access);
    if (e.kind === "removed") {
      if ((!old || old.grant === e.grant) && access >= fence) {
        next.fences.set(e.uid, access);
        next.grants.delete(e.uid);
        next.pending.delete(e.uid);
      }
    } else {
      assert.equal(e.kind, "current");
      const sameGrant = old?.grant === e.grant;
      if (access > fence || (access === fence && sameGrant)) {
        next.fences.set(e.uid, access);
        next.grants.set(e.uid, { grant: e.grant, role: e.role, access: e.access });
        const prior = sameGrant ? next.pending.get(e.uid)?.version : undefined;
        const version = prior !== undefined && BigInt(prior) > BigInt(e.version) ? prior : e.version;
        next.pending.set(e.uid, { grant: e.grant, version });
      }
    }
    next.cursor = BigInt(e.seq);
  }
  Object.assign(d, next);
}

test("one commit yields each recipient's own position, including rows after the first", () => {
  const batch = [
    { results: [row("a", 802), row("b", 9), row("c", "9007199254740993")] },
    { results: [row("b", 10), row("c", "9007199254740992"), row("a", 1, "reset")] },
  ];
  assert.deepEqual(hints(batch), [
    { recipient: "a", frame: { v: 1, type: "changed", epoch: "e", through: "802" } },
    { recipient: "b", frame: { v: 1, type: "changed", epoch: "e", through: "10" } },
    { recipient: "c", frame: { v: 1, type: "changed", epoch: "e", through: "9007199254740993" } },
    { recipient: "a", frame: { v: 1, type: "changed", epoch: "reset", through: "1" } },
  ]);
  assert.deepEqual(hints([{ results: [] }]), []); // retry returned a receipt only
});

const current = (seq, grant = "g1", access = 1, role = "editor", version = 41) =>
  ({ seq, kind: "current", uid: "shared", grant, access, role, version });
const removed = (seq, grant, access = 2) => ({ seq, kind: "removed", uid: "shared", grant, access });
const changed = n => hints([{ results: [row("b", n)] }])[0].frame;

test("hints can be late or duplicated and never advance a cursor or grant access", () => {
  const d = device("e", 8);
  assert.equal(wake(d, changed(10)), true);
  assert.equal(wake(d, changed(9)), false);
  assert.equal(wake(d, changed(10)), false);
  assert.equal(wake(d, { ...changed(11), epoch: "old" }), false);
  assert.equal(wake(d, { ...changed(11), type: "shadow-changed" }), false);
  assert.equal(d.cursor, 8n);
  assert.equal(d.grants.size, 0);
  applyPage(d, "e", 8, 10, [
    current(9, "g1", 1, "editor", "9007199254740993"),
    current(10, "g1", 1, "editor", "9007199254740992"),
  ]);
  assert.equal(wake(d, changed(10)), false);
  assert.equal(d.pending.get("shared").version, "9007199254740993");
});

test("a hint during pagination leaves work after the fixed HTTP boundary", () => {
  const d = device("e", 8);
  applyPage(d, "e", 8, 10, [current(9)]);
  wake(d, changed(11));
  applyPage(d, "e", 9, 10, [current(10)]);
  assert.ok(d.highestHint > d.cursor);
  applyPage(d, "e", 10, 11, [current(11, "g1", 2, "viewer")]);
  assert.equal(d.grants.get("shared").role, "viewer"); // no financial revision change
  assert.equal(d.cursor, 11n);
});

test("an incomplete page cannot consume a removal or skip a peer event", () => {
  const d = device("e", 7);
  applyPage(d, "e", 7, 8, [current(8)]);
  const before = structuredClone(d);
  assert.throws(() => applyPage(d, "e", 8, 11, [removed(9, "g1"), current(11)]));
  assert.deepEqual(d, before);
  assert.throws(() => applyPage(d, "old", 8, 9, [removed(9, "g1")]));
  assert.deepEqual(d, before);
});

test("periodic HTTP alone repairs a missed removal even with a blocked download", () => {
  const d = device("e", 8);
  applyPage(d, "e", 8, 9, [current(9)]);
  const restarted = structuredClone(d);
  assert.deepEqual(restarted.pending.get("shared"), { grant: "g1", version: 41 });
  applyPage(restarted, "e", 9, 10, [removed(10, "g1")]);
  assert.equal(restarted.grants.size, 0);
  assert.equal(restarted.pending.size, 0);
});

test("an old removal or delayed access result cannot evict a replacement grant", () => {
  const d = device("e", 8);
  applyPage(d, "e", 8, 12, [
    current(9), current(10, "g2", 4, "viewer", 45), removed(11, "g1"), current(12),
  ]);
  assert.deepEqual(d.grants.get("shared"), { grant: "g2", role: "viewer", access: 4 });
  assert.deepEqual(d.pending.get("shared"), { grant: "g2", version: 45 });
});

test("the access fence survives removal and a later stale response at the same cursor window", () => {
  const d = device("e", 0);
  applyPage(d, "e", 0, 4, [current(1), removed(2, "g1"), current(3)]);
  assert.equal(d.grants.size, 0);
  applyPage(d, "e", 3, 4, [current(4, "g2", 3)]);
  assert.equal(d.grants.get("shared").grant, "g2");
});

test("the sender's own acceptance at 10 cannot hide a peer's access event at 9", () => {
  const d = device("e", 8);
  const receipt = { actorPosition: 10n, version: 42 };
  // A receipt beyond the next position requests a pass. It never writes the HTTP cursor.
  if (receipt.actorPosition > d.cursor + 1n) wake(d, changed(receipt.actorPosition));
  assert.equal(d.cursor, 8n);
  assert.ok(d.highestHint > d.cursor);
  applyPage(d, "e", 8, 10, [current(9, "g1", 2, "viewer"), { ...current(10), uid: "private" }]);
  assert.equal(d.grants.get("shared").role, "viewer");
  assert.equal(d.cursor, 10n);
});
