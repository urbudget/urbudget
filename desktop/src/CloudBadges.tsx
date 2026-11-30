import { Cloud as CloudIcon, CloudAlert, CloudOff, LoaderCircle } from "lucide-react";
import type { Cloud, SyncReport } from "./cloud";
import { ago } from "./CloudSettings";
import { msg, t } from "./i18n";
import { useLasted, useSteady } from "./useSteady";

export function syncLabel(report: SyncReport | null | undefined, activeId?: string, pending = false): string {
  if (!report) return pending ? msg("Waiting to sync") : msg("Sync");
  const active = activeId ? report.budgets.find((b) => b.id === activeId) : undefined;
  if (report.state === "offline") return msg("Offline");
  if (report.budgets.some((b) => ["conflict", "error", "update_app", "recovery", "subscription_required", "deletion_conflict"].includes(b.state))) return msg("Sync needs you");
  if (report.state === "waiting" || report.budgets.some(b => b.state === "queued")) return msg("Waiting to sync");
  if (report.budgets.some(b => ["paused", "locked", "signed_out"].includes(b.state))) return msg("Sync paused");
  if (report.state !== "ok") return msg("Sync needs you");
  if (active?.state === "local_only") return msg("Saved on this device");
  if (pending) return msg("Waiting to sync");
  if (active?.state === "waiting" || report.budgets.some((b) => b.state === "waiting")) return msg("Waiting to sync");
  if (activeId && !active) return msg("Saved on this device");
  if (!activeId && report.budgets.some((b) => b.state === "local_only")) return msg("Saved on this device");
  return report.budgets.length ? msg("Synced") : msg("Sync");
}

/** A change waiting its turn, or on its way: what every edit goes through in a few seconds. */
const routine = (label: string) => label === msg("Waiting to sync") || label === msg("Syncing…");

export function SyncChip({ cloud, onOpen }: { cloud: Cloud; onOpen: () => void }) {
  const status = cloud.status;
  const report = status?.sync.last;
  const now = !status?.email
    ? ""
    : !status.sync.unlocked && (status.sync.enabled || report)
      ? msg("Sync paused")
      : cloud.syncing
        ? msg("Syncing…")
        : syncLabel(report, cloud.activeBudgetId, cloud.pending);
  // An ordinary edit waits a moment and syncs in a few seconds: the chip keeps its word through
  // that, rather than changing width three times, and says so only if it goes on. The spinner
  // shows a sync that takes a moment, and the tooltip always says where it's at.
  const label = useSteady(now, routine, 10_000);
  const spinning = useLasted(cloud.syncing);
  if (!status?.email) return null;
  const trouble = label === msg("Sync needs you") || label === msg("Sync paused");
  const Icon = spinning ? LoaderCircle : trouble ? CloudAlert : label === msg("Offline") ? CloudOff : CloudIcon;
  return (
    <button className={"sync-chip" + (trouble ? " trouble" : "")} title={now === msg("Synced") && report ? t("Last synced {time}", { time: ago(report.at) }) : t(now)} onClick={onOpen}>
      <Icon size={13} className={spinning ? "spin" : undefined} />
      <span className="header-label">{t(label)}</span>
    </button>
  );
}
