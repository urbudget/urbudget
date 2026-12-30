// Separate Worker. It has no budget database, billing, file or live sync bindings.
import { Hono } from "hono";
import { requireAdmin } from "./access";
import type { AppEnv, Env } from "./env";
import { ApiError } from "./util";
import { expireReports, insights, reporting } from "./reporting";
import { reconcile, stores } from "./reporting-recovery";
import { reportingPage } from "./reporting-page";

export const reportApp = new Hono<AppEnv>();
reportApp.onError((error, c) =>
  c.body(null, error instanceof ApiError && error.status === 403 ? 403 : 503),
);
reportApp.route("/api/v1/reports/v1", reporting);
reportApp.get("/api/v1/admin/insights", requireAdmin, async (c) => {
  c.header("Cache-Control", "no-store");
  const pair = stores(c.env);
  if (
    !pair ||
    !c.env.REPORT_ADMINS?.split(",")
      .map((s) => s.trim().toLowerCase())
      .includes(c.get("admin"))
  )
    return c.json({ available: false });
  if (!(await reconcile(c.env))) return c.json({ available: false }, 503);
  const result = await insights(pair.db);
  c.header("Vary", "Accept");
  if (c.req.header("Accept")?.includes("text/html")) {
    const nonce = crypto.randomUUID();
    c.header(
      "Content-Security-Policy",
      `default-src 'none'; style-src 'nonce-${nonce}'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`,
    );
    c.header("Referrer-Policy", "no-referrer");
    c.header("X-Content-Type-Options", "nosniff");
    const collecting = Boolean(
      c.env.REPORT_LIMIT &&
      c.env.REPORT_DELETE_LIMIT &&
      c.env.REPORT_POLICY_LIMIT &&
      c.env.REPORT_COLLECT === "1",
    );
    return c.html(
      reportingPage(
        result,
        collecting,
        collecting && c.env.REPORT_UPLOAD === "1",
        nonce,
      ),
    );
  }
  return c.json({ available: true, ...result });
});
export default {
  fetch: reportApp.fetch,
  async scheduled(_controller: ScheduledController, env: Env) {
    await expireReports(env);
  },
};
