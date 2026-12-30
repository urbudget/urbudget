import { useEffect, useState } from "react";
import { engineCall } from "./engineCall";
import { usePref } from "./prefs";
import { t } from "./i18n";

type Reports = {
  hidden?: boolean;
  labels: Record<string, string>;
  product: boolean;
  diagnostics: boolean;
  pendingDeletion: boolean;
  collecting: boolean;
  asked: boolean;
  queue: unknown[];
};

export function Reporting({ welcome = false }: { welcome?: boolean }) {
  const [reports, setReports] = useState<Reports>();
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const [confirm, setConfirm] = useState("");
  const [usage, setUsage] = usePref("usageCounts");
  async function submit(action: string, enabled = false) {
    if (busy) return;
    setBusy(true);
    setConfirm("");
    if (action === "off") setUsage(false);
    try {
      const view = await engineCall<Reports>("reporting", { action, enabled });
      if (!view?.hidden && !view?.labels) throw Error();
      setReports(view);
      setFailed(false);
    } catch {
      setFailed(true);
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    void submit("status");
  }, []);
  useEffect(() => {
    if (failed || !reports) return;
    if (
      !reports.pendingDeletion &&
      (reports.collecting || !(reports.product || reports.diagnostics))
    )
      return;
    const timer = window.setTimeout(() => void submit("status"), 5000);
    return () => window.clearTimeout(timer);
  }, [
    reports?.pendingDeletion,
    reports?.collecting,
    reports?.product,
    reports?.diagnostics,
    failed,
  ]);
  if (reports?.hidden) return null;
  const l = reports?.labels;
  if (
    welcome &&
    (!usage || (reports?.asked && !reports.product && !reports.diagnostics))
  )
    return null;
  return (
    <>
      {reports && l && (
        <fieldset disabled={busy} className="optional-reports">
          <legend>{l.title}</legend>
          <div className="setting-list">
            {(["product", "diagnostics"] as const).map((key) => (
              <label className="setting-row toggle" key={key}>
                <span>
                  <strong>{l[key]}</strong>
                  <small>{l[key + "Help"]}</small>
                </span>
                <input
                  type="checkbox"
                  role="switch"
                  checked={reports[key]}
                  onChange={(e) => void submit(key, e.target.checked)}
                />
              </label>
            ))}
          </div>
          <details>
            <summary>{l.view}</summary>
            <small>{l.example} · reports × 1 · saveFast × 2</small>
            <pre>
              {reports.queue.length
                ? JSON.stringify(reports.queue, null, 2)
                : l.empty}
            </pre>
          </details>
          {reports.pendingDeletion && <p role="status">{l.pending}</p>}
          {!reports.collecting && (reports.product || reports.diagnostics) && (
            <p>{l.paused}</p>
          )}
          <div className="report-actions">
            {!reports.asked && usage && (
              <button
                className="secondary"
                onClick={() => void submit("decline")}
              >
                {l.decline}
              </button>
            )}
            {!welcome && (
              <>
                <button
                  className="secondary"
                  onClick={() => void submit("off")}
                >
                  {l.off}
                </button>
                {["reset", "delete"].map((a) => (
                  <button
                    className="secondary"
                    key={a}
                    onClick={() => setConfirm(a)}
                  >
                    {l[a]}
                  </button>
                ))}
                {reports.pendingDeletion && (
                  <button
                    className="secondary"
                    onClick={() => void submit("retry")}
                  >
                    {l.retry}
                  </button>
                )}
              </>
            )}
          </div>
          {confirm && (
            <div className="report-actions" role="group">
              <strong>{l[confirm]}?</strong>
              <button className="secondary" onClick={() => setConfirm("")}>
                {t("Cancel")}
              </button>
              <button className="primary" onClick={() => void submit(confirm)}>
                {l[confirm]}
              </button>
            </div>
          )}
        </fieldset>
      )}
      {failed && (
        <button className="secondary" onClick={() => void submit("status")}>
          {l?.retry ?? t("Try again")}
        </button>
      )}
    </>
  );
}
