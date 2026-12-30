import { Reporting } from "./Reporting";
import { desktop } from "./bridge";
import { cloud } from "./cloud";
import { errorText } from "./format";
import { usePref } from "./prefs";
import { useToast } from "./ui";
import { t } from "./i18n";

export function PrivacySettings() {
  const toast = useToast();
  const [usageCounts, setUsageCounts] = usePref("usageCounts");
  // On this computer only, like every setting here: never in a budget, a backup or sync (privacy.ts).
  const [hideAmounts, setHideAmounts] = usePref("hideAmounts");
  return <section className="panel">
    <h2>{t("Privacy & data")}</h2>
    <p>{t("Learn what stays on your device and what optional sync, bank connections, purchases and the assistant share. To delete your account and cloud budgets, open Account & sync and choose Delete account.")}</p>
    {/* A list, as every other panel's rows are, with a line between them (A6-F78). */}
    <div className="setting-list">
    <label className="setting-row toggle">
      <span>
        <strong>{t("Hide amounts in the app")}</strong>
        {/* Desktop's masks have no eye of their own: an amount field shows once chosen, and a
            review of money has an eye for its figures (A6-F27). */}
        <small>{t("Shows ••• in place of amounts on this computer, for sharing your screen or working in public. An amount you can edit shows once you click it, and a review before a change, such as Quick assign's, has an eye that shows its amounts until it closes. Text you type yourself, such as memos, names and messages to the assistant, can still show amounts, and exports and downloaded files keep the real figures.")}</small>
      </span>
      <input type="checkbox" role="switch" checked={hideAmounts} onChange={(e) => setHideAmounts(e.target.checked)} />
    </label>
    <label className="setting-row toggle">
      <span>
        <strong>{t("Count this copy as in use")}</strong>
        <small>{t("Once a day, tells urbudget.app that a copy of UrBudget was opened, and whether that's its first time, or its first this week or month, with its version, system, where it was installed from and the week it was first opened. Nothing identifies you, this computer or your budgets.")}</small>
      </span>
      <input type="checkbox" role="switch" checked={usageCounts} onChange={(e) => setUsageCounts(e.target.checked)} />
    </label>
    </div>
    {desktop && <Reporting />}
    <button className="secondary" onClick={() => void cloud.open("/privacy/")
      .catch(e => toast({ message: errorText(e), tone: "error" }))}>{t("Privacy policy")}</button>
  </section>;
}
