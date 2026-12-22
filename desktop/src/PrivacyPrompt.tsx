import { useEffect, useState } from "react";
import { Modal } from "./forms";
import { t } from "./i18n";
import { hostRealValuesPrompt, type RealValues } from "./privacy";

/**
 * Asks before an export or a copy while amounts are hidden (privacy.ts `confirmRealValues`): the
 * file or the copied text keeps the real figures. Mounted once, beside the window's dialogs.
 */
export function PrivacyPrompt() {
  const [ask, setAsk] = useState<{ kind: RealValues; answer: (go: boolean) => void } | null>(null);
  useEffect(() => hostRealValuesPrompt(setAsk), []);
  if (!ask) return null;
  const copy = ask.kind === "copy";
  return (
    // Its own class: drawn over what asked, which may be above the dialogs (a report's preview, search).
    <Modal className="privacy-prompt" title={copy ? t("Copy real amounts?") : t("Export real amounts?")} close={() => ask.answer(false)}>
      <p>
        {copy
          ? t("Amounts are hidden in the app, but what you copy has the real figures.")
          : t("Amounts are hidden in the app, but the file you export has the real figures.")}
      </p>
      <div className="modal-actions">
        {/* Enter keeps the figures in: the safe choice has focus, as in the app's other risky confirms (A6-F28). */}
        <button className="secondary" data-autofocus onClick={() => ask.answer(false)}>
          {t("Cancel")}
        </button>
        <button className="primary" onClick={() => ask.answer(true)}>
          {copy ? t("Copy") : t("Export")}
        </button>
      </div>
    </Modal>
  );
}
