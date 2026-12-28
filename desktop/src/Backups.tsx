import { useState } from "react";
import { api, desktop, type Backup } from "./bridge";
import { fileSize } from "./format";
import { formatCount, localDateTime, t } from "./i18n";
import { SlowSpinner, usePageData } from "./ui";

/** How many show before "Show all": the ones someone is likely to want back. */
const FEW = 5;

/** When a backup was made, from its name ("budget-20261021-143005-123456789.sqlite3", in UTC); its name if that isn't one. */
export function backupTitle({ name }: Pick<Backup, "name">) {
  const at = /^budget-(\d{4})(\d\d)(\d\d)-(\d\d)(\d\d)(\d\d)/.exec(name);
  const date = at && new Date(`${at[1]}-${at[2]}-${at[3]}T${at[4]}:${at[5]}:${at[6]}Z`);
  return date && !Number.isNaN(date.getTime()) ? localDateTime(date, { dateStyle: "medium", timeStyle: "short" }) : name;
}

/** The open budget's own backups, newest first, each with a way back to it. `made` reads them again. */
export function BackupList({ budgetId, made, onRestore }: { budgetId: string; made: unknown; onRestore: (backup: Backup) => void }) {
  const page = usePageData<Backup[]>("backups", budgetId, desktop ? () => api.listBackups() : null, [made], { service: true });
  const [all, setAll] = useState(false);
  const backups = page.data;
  return (
    <section className="panel">
      <h2>{t("Backups of this budget")}</h2>
      {page.error && (
        <p className="form-error" role="alert">
          {page.error}{" "}
          <button type="button" className="link-button" onClick={page.reload}>
            {t("Try again")}
          </button>
        </p>
      )}
      {!backups ? (
        !page.error && <SlowSpinner label={t("Backups of this budget")} />
      ) : !backups.length ? (
        <p className="help">{t("No backups yet.")}</p>
      ) : (
        <div className="setting-list">
          {(all ? backups : backups.slice(0, FEW)).map((backup) => {
            const title = backupTitle(backup);
            return (
              <div className="setting-row" key={backup.path}>
                <span>
                  <strong title={backup.name}>{title}</strong>
                  <small>{fileSize(backup.bytes)}</small>
                </span>
                <button className="secondary" aria-label={t("Restore the backup from {arg1}", { arg1: title })} onClick={() => onRestore(backup)}>
                  {t("Restore…")}
                </button>
              </div>
            );
          })}
        </div>
      )}
      {backups && backups.length > FEW && (
        <button type="button" className="link-button" aria-expanded={all} onClick={() => setAll(!all)}>
          {all ? t("Show less") : t("Show all {count}", { count: formatCount(backups.length) })}
        </button>
      )}
    </section>
  );
}
