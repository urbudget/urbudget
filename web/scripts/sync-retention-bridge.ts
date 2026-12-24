// Transitional entry point for a checkout of the released Worker. Deploy
// before migration 0035 and drain previous requests before taking a bookmark.
// Both cleanup paths already treat failed bucket deletes as retryable and
// preserve their durable queue. Keep the real R2 receiver for all other calls.
import released from "../src/index";
import type { Env } from "../src/env";

export function deferReclamation(env: Env): Env {
  const bucket = new Proxy(env.SYNC, {
    get(target, property) {
      if (property === "delete") return async () => { throw new Error("Reclamation deferred for recovery rollout"); };
      const value = Reflect.get(target, property, target);
      return typeof value === "function" ? value.bind(target) : value;
    },
  });
  return { ...env, SYNC: bucket };
}

export default {
  fetch(request: Request, env: Env, ctx: ExecutionContext) {
    return released.fetch(request, deferReclamation(env), ctx);
  },
  scheduled(controller: ScheduledController, env: Env) {
    return released.scheduled(controller, deferReclamation(env));
  },
};
