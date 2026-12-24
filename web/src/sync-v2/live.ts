import type { Env } from "../env";

// Routing is always by the authenticated recipient of a catalog, never a caller-selected budget.
export interface Lease {
  recipient: string;
  installation: string;
  session: string;
  epoch: string;
  generation: string;
  expires: number;
}
type Change = { epoch: string; through: string };
const ttl = 15 * 60_000;
// Stable across devices, sessions and workers. This only selects a rollout cohort.
// All session and installation checks are independent of cohort selection.
export function included(recipient: string, percentage: string | undefined) {
  if (percentage === undefined) return true;
  if (!/^(?:100|[1-9]?\d)$/.test(percentage)) return false;
  let bucket = 2166136261;
  for (const c of recipient) bucket = Math.imul(bucket ^ c.charCodeAt(0), 16777619);
  return (bucket >>> 0) % 100 < Number(percentage);
}
export const enabled = (env: Env, recipient: string) =>
  env.SYNC_LIVE_ENABLED === "1" && !!env.SYNC_LIVE &&
  included(recipient, env.SYNC_LIVE_PERCENT);
export const fastSaves = (env: Env, recipient: string) =>
  env.SYNC_FAST_SAVES === "1" && included(recipient, env.SYNC_FAST_SAVES_PERCENT);
function room(env: Env, recipient: string) {
  const ns = env.SYNC_LIVE!;
  return ns.get(ns.idFromName(recipient));
}

export function subscribe(env: Env, lease: Omit<Lease, "expires">) {
  return room(env, lease.recipient).fetch("https://live/subscribe", {
    headers: {
      Upgrade: "websocket",
      "X-Lease": JSON.stringify({ ...lease, expires: Date.now() + ttl }),
    },
  });
}

// Only the conditional event INSERT returns these aliases. A receipt replay cannot publish.
export function committed(results: D1Result[], fallback: string) {
  const positions = new Map<string, Change & { recipient: string }>();
  for (const result of results) for (const row of result.results ?? []) {
    const { live_recipient: recipient = fallback, live_epoch: epoch, live_sequence: through } = row as Record<string,unknown>;
    if (typeof recipient !== "string" || typeof epoch !== "string" || typeof through !== "string") continue;
    const key = JSON.stringify([recipient,epoch]);
    const last = positions.get(key);
    if (!last || BigInt(last.through) < BigInt(through)) positions.set(key,{recipient,epoch,through});
  }
  return [...positions.values()];
}

export type Defer = (job: Promise<void>) => void;

// Delivery is per recipient. The writer may have no live subscription, while
// someone else affected by this same transaction has one.
export async function dispatch(env: Env, results: D1Result[], actor: string, defer?: Defer) {
  const recipients = committed(results, actor).filter(r => enabled(env, r.recipient));
  if (!recipients.length) return;
  const delivery = Promise.allSettled(recipients.map(({recipient, epoch, through}) =>
    notify(env, recipient, {epoch, through}))).then(() => {});
  if (defer) {
    try { defer(delivery); return; } catch { /* This host has no execution context. */ }
  }
  await delivery;
}

// Without a change this just revalidates existing subscriptions after revocation.
export async function notify(env: Env, recipient: string, change?: Change) {
  if (!enabled(env, recipient)) return;
  try {
    const response = await room(env, recipient).fetch("https://live/notify", {
      method: "POST",
      body: JSON.stringify(change ?? null),
    });
    if (!response.ok) throw new Error();
  } catch {
    // The durable journal repairs missed broadcasts. Never fail a committed mutation.
    console.warn("sync_live_delivery_failed");
  }
}

export class SyncLive {
  constructor(
    private state: DurableObjectState,
    private env: Env,
  ) {}

  // At most 32 hibernating sockets. Check the complete tuple from each
  // attachment in one snapshot. Returning indices keeps two devices on the
  // same session distinct, including an installation that was retired.
  private async authorized(leases: Lease[]) {
    const candidates = leases.map(l => l.expires > Date.now() && enabled(this.env, l.recipient) ? l : null);
    if (!candidates.some(Boolean)) return new Set<number>();
    const rows = await this.env.DB.prepare(
      `SELECT l.key AS position FROM json_each(?1) l
       JOIN sessions s ON s.id=json_extract(l.value,'$.session') AND s.user_id=json_extract(l.value,'$.recipient')
       JOIN sync_installations_v2 i ON i.user_id=s.user_id AND i.installation_id=json_extract(l.value,'$.installation')
       JOIN sync_accounts_v2 a ON a.user_id=s.user_id
       WHERE s.kind='desktop' AND s.expires_at>?2 AND i.status='active' AND i.cut_off=0
       AND a.protocol=2 AND a.catalog_epoch=json_extract(l.value,'$.epoch')
       AND a.key_generation=json_extract(l.value,'$.generation')`,
    ).bind(JSON.stringify(candidates), new Date().toISOString()).all<{position:number}>();
    return new Set(rows.results.map(r => r.position));
  }

  async fetch(request: Request): Promise<Response> {
    if (new URL(request.url).pathname === "/subscribe") {
      const lease: Lease = JSON.parse(request.headers.get("X-Lease")!);
      if (!(await this.authorized([lease])).has(0))
        return new Response(null, { status: 403 });
      const sockets = this.state.getWebSockets();
      if (
        sockets.length >= 32 ||
        sockets.filter(
          (s) => s.deserializeAttachment()?.installation === lease.installation,
        ).length >= 3
      )
        return new Response(null, { status: 429 });
      const { 0: client, 1: server } = new WebSocketPair();
      this.state.acceptWebSocket(server);
      server.serializeAttachment(lease);
      server.send(JSON.stringify({ v: 1, type: this.env.SYNC_LIVE_SHADOW === "1" ? "shadow-ready" : "ready" }));
      if ((await this.state.storage.getAlarm()) === null)
        await this.state.storage.setAlarm(lease.expires);
      return new Response(null, { status: 101, webSocket: client });
    }
    await this.broadcast(await request.json<Change | null>());
    return new Response(null, { status: 204 });
  }

  private async broadcast(change: Change | null) {
    const entries: {socket: WebSocket; lease: Lease}[] = [];
    for (const socket of this.state.getWebSockets()) {
      try {
        const lease: Lease = socket.deserializeAttachment();
        if (!lease) throw new Error("Missing lease");
        entries.push({socket, lease});
      } catch {
        socket.close(1011, "Retry");
      }
    }
    let allowed: Set<number>;
    try {
      allowed = await this.authorized(entries.map(e => e.lease));
    } catch {
      for (const {socket} of entries) socket.close(1011, "Retry");
      return;
    }
    for (const [index, {socket, lease}] of entries.entries()) {
      try {
        if (!allowed.has(index) || lease.expires <= Date.now()) {
          socket.close(4001, "Refresh access");
        } else if (change && change.epoch === lease.epoch) {
          const shadow = this.env.SYNC_LIVE_SHADOW === "1";
          socket.send(JSON.stringify({
            v: 1, type: shadow ? "shadow-changed" : "changed",
            epoch: change.epoch, through: change.through,
          }));
          if (shadow) console.info("sync_live_shadow_sent");
        }
      } catch {
        socket.close(1011, "Retry");
      }
    }
  }

  async alarm() {
    await this.broadcast(null);
    const pending = this.state
      .getWebSockets()
      .map((s) => s.deserializeAttachment().expires as number)
      .filter((t) => t > Date.now());
    if (pending.length) await this.state.storage.setAlarm(Math.min(...pending));
  }

  webSocketMessage(socket: WebSocket, data: string | ArrayBuffer) {
    const lease = socket.deserializeAttachment();
    if (
      data !== "ping" ||
      Date.now() - (lease.ping ?? 0) < 5000 ||
      lease.expires <= Date.now()
    )
      return socket.close(1008, "Invalid control");
    socket.serializeAttachment({ ...lease, ping: Date.now() });
    socket.send("pong");
  }
  webSocketClose(socket: WebSocket) {
    socket.close(1000);
  }
  webSocketError(socket: WebSocket) {
    socket.close(1011);
  }
}
