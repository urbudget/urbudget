import { useEffect, useState } from "react";
import { Download, LoaderCircle, RefreshCw, RotateCw } from "lucide-react";
import { usePref } from "./prefs";
import type { Updates } from "./updates";
import { t } from "./i18n";
import { textWidth } from "./ui/columns";

// Windows can queue a request without sending a single byte. Don't show a
// frozen percentage as fresh activity. Keep the last measurement visible.
function useStoreWaiting(updates: Updates) {
  const transfer = updates.storeTransfer;
  const [quiet, setQuiet] = useState(false);
  useEffect(() => {
    setQuiet(false);
    if (!transfer) return;
    const timer = setTimeout(() => setQuiet(true), 15_000);
    return () => clearTimeout(timer);
  }, [transfer]);
  return updates.channel === "microsoftStore" && (quiet || (updates.progress == null && !transfer?.bytes));
}

function transferSize(bytes: number) {
  const mb = bytes >= 1_000_000;
  return new Intl.NumberFormat(document.documentElement.lang || undefined, {
    style: "unit", unit: mb ? "megabyte" : "kilobyte", maximumFractionDigits: 1,
  }).format(bytes / (mb ? 1_000_000 : 1_000));
}

/** At 100%, Windows still needs to confirm that the package is ready. */
const downloading = (share: number | null, store: boolean, waiting = false) =>
  store && (waiting || share === 1)
    ? t("Waiting for Microsoft Store…")
    : share === null
      ? t("Downloading")
      : t("Downloading {percent}%", { percent: Math.round(share * 100) });

/** What's waiting: a version from the update server, or the Store's update (no version known). */
function headline({ available, ready, storeHint }: Updates) {
  if (storeHint) return t("Update available: version {version}", { version: storeHint });
  if (!available) return "";
  if (available.version)
    return ready
      ? t("Version {version} is ready to install", { version: available.version })
      : t("Update available: version {version}", { version: available.version });
  return ready
    ? t("Update ready from Microsoft Store")
    : t("Update available from Microsoft Store");
}

/** In the title bar while an update is waiting. Only a ready Store package offers a direct restart. */
export function UpdateChip({
  updates,
  onOpen,
  onRestart,
}: {
  updates: Updates;
  onOpen: () => void;
  onRestart?: () => void;
}) {
  const waiting = useStoreWaiting(updates);
  if (!updates.available && !updates.storeHint) return null;
  const store = updates.channel === "microsoftStore";
  const restart = store && updates.ready && updates.phase === "idle";
  const busy =
    updates.phase === "downloading" || updates.phase === "installing";
  return (
    <button
      className="update-chip"
      title={headline(updates)}
      onClick={restart && onRestart ? onRestart : onOpen}
    >
      {busy ? (
        <LoaderCircle size={13} className="spin" />
      ) : restart ? (
        <RotateCw size={13} />
      ) : (
        <Download size={13} />
      )}
      {/* While it downloads, room for its longest words ("100%"), so the count going up doesn't
          nudge the title bar's other buttons each time it gains a digit. */}
      <span
        className="header-label"
        style={updates.phase === "downloading" ? { minWidth: textWidth(downloading(1, updates.channel === "microsoftStore"), 12, 400, true), fontVariantNumeric: "tabular-nums" } : undefined}
      >
        {updates.phase === "downloading"
          ? downloading(updates.progress, store, waiting)
          : restart ? t("Restart to update") : t("Update")}
      </span>
      {store && updates.phase === "downloading" && (
        <progress className="update-progress" aria-hidden max={1} value={updates.progress ?? undefined} />
      )}
    </button>
  );
}

/** Settings › General: the version running, and a newer one to install. */
export function UpdateSetting({
  updates,
  version,
  onInstall,
}: {
  updates: Updates;
  version: string;
  onInstall: () => void;
}) {
  const { available, phase, storeTransfer } = updates;
  const waiting = useStoreWaiting(updates);
  const [byItself] = usePref("autoUpdate");
  // A copy whose installer asks for a password installs only when the person chooses.
  const automatic = byItself && !updates.asksPassword;
  const store = updates.channel === "microsoftStore";
  return (
    <div className="setting-row update-setting">
      <span>
        <strong>{available || updates.storeHint ? headline(updates) : t("Updates")}</strong>
        {available ? (
          <>
            {store && phase === "downloading" ? (
              <span className="update-transfer">
                <progress className="update-progress" aria-label={t("Downloading")} max={1} value={updates.progress ?? undefined} />
                <small>
                  {t("You can keep using UrBudget while Windows prepares the update.")}
                  {!!storeTransfer?.bytes && (
                    <>
                      {" · "}
                      <bdi>
                        {transferSize(storeTransfer.bytes)}
                        {storeTransfer.total ? ` / ${transferSize(storeTransfer.total)}` : ""}
                      </bdi>
                    </>
                  )}
                </small>
              </span>
            ) : (
              <small className="update-notes">
                {/* The Store's own notes are the app's words (updates.ts); a release's notes stay as written. */}
                {available.notes
                  ? t(available.notes)
                  : t("Installing saves your budget first, then UrBudget restarts.")}
              </small>
            )}
            {updates.ready && (
              <small>
                {!automatic
                  ? t("It installs when you choose. Your budget is saved first.")
                  : !updates.automatic
                    ? t("It didn't install by itself last time, so it waits for you. Your budget is saved first.")
                    : store
                      ? t("UrBudget installs it when you close it, or after it sits unused for a while and then reopens. Your budget is saved first.")
                      : t("UrBudget installs it after it sits unused for a while, and reopens. Your budget is saved first.")}
              </small>
            )}
          </>
        ) : (
          <small>
            {[
              version && t("You have version {version}.", { version }),
              ...(updates.channel === "development"
                ? [t("This development build doesn't look for updates.")]
                : store
                  ? [
                      updates.storeHint && t("Open Microsoft Store and check for updates in Library. If UrBudget still shows Open, try again later. Updates can reach devices at different times."),
                      updates.current && t("Microsoft Store reports no updates available for this copy."),
                      automatic
                        ? t("UrBudget checks the Store at launch and daily, downloads updates in the background, and installs them when you close it or leave it unused.")
                        : t("UrBudget checks the Store at launch and daily, downloads updates in the background, and lets you install them when you choose."),
                    ]
                  : [
                      updates.current && t("You're up to date."),
                      automatic
                        ? t("UrBudget looks for updates when it starts and once a day, downloads them in the background, and installs them after it sits unused for a while.")
                        : t("UrBudget looks for updates when it starts and once a day, downloads them in the background, and lets you install them when you choose."),
                    ]),
            ]
              .filter(Boolean)
              .join(" ")}
          </small>
        )}
        {updates.error && <small className="form-error">{updates.error}</small>}
      </span>
      <div className="update-actions">
        {available ? (
          <button
            className="primary"
            disabled={phase !== "idle"}
            onClick={onInstall}
          >
            {phase === "idle" ? (
              <Download size={14} />
            ) : (
              <LoaderCircle size={14} className="spin" />
            )}
            {phase === "downloading"
              ? downloading(updates.progress, store, waiting)
              : phase === "installing"
                ? t("Installing…")
                : updates.ready
                  ? t("Restart to update")
                  : updates.channel === "microsoftStore"
                    ? t("Install Store update")
                    : t("Install & restart")}
          </button>
        ) : (
          <button
            className="secondary"
            disabled={phase !== "idle"}
            onClick={() => void updates.check(true)}
          >
            {phase === "checking" ? (
              <LoaderCircle size={14} className="spin" />
            ) : (
              <RefreshCw size={14} />
            )}
            {phase === "checking" ? t("Checking…") : t("Check now")}
          </button>
        )}
        {updates.channel === "microsoftStore" && (
          <button
            className="secondary"
            disabled={phase === "installing"}
            onClick={() => void updates.openStore()}
          >
            {t("Open Microsoft Store")}
          </button>
        )}
      </div>
    </div>
  );
}

/** Windows can still finish an install while cancellation is pending, so keep edits locked. */
export function UpdateInstalling({ updates, onClose }: { updates: Updates; onClose: () => void }) {
  const status = updates.installStatus;
  const stopping = status?.stage === "stopping";
  const share = status?.stage === "installing" ? status.progress : null;
  return (
    <>
      <p role="status">
        {stopping
          ? t("Microsoft Store is taking longer than expected. Your budget is saved. Windows is stopping the update; you can close UrBudget or open Microsoft Store while it finishes.")
          : updates.channel === "microsoftStore"
            ? t("Your budget is saved first, then Windows installs the update, which closes UrBudget and opens it again. Windows may ask for permission first.")
            : t("Your budget is saved first, then UrBudget restarts on the new version.")}
      </p>
      {/* How far it has got once Windows says so; until then only that it's working. */}
      {share === null ? (
        <LoaderCircle className="spin" />
      ) : (
        <div className="update-installing">
          <p id="update-install-progress">{t("Installing {percent}%", { percent: Math.round(share * 100) })}</p>
          <progress className="update-progress" aria-labelledby="update-install-progress" max={1} value={share} />
        </div>
      )}
      {stopping && (
        <div className="modal-actions">
          <button className="secondary" onClick={() => void updates.openStore()}>{t("Open Microsoft Store")}</button>
          <button className="primary" onClick={onClose}>{t("Close UrBudget")}</button>
        </div>
      )}
    </>
  );
}
