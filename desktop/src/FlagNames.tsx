import { useState, type FormEvent } from "react";
import { Modal } from "./forms";
import { FLAGS, FlagIcon } from "./TransactionRow";
import type { Budget } from "./types";
import { t } from "./i18n";

/**
 * Names for the six flag colors, kept with the budget. A blank name goes back to the color: `save`
 * gets every color, blank ones as "", for the engine's `setBudgetSettings`.
 */
export function FlagNamesDialog({
  budget,
  close,
  save,
}: {
  budget: Pick<Budget, "flagNames">;
  close: () => void;
  save: (names: Record<string, string>) => void;
}) {
  const [names, setNames] = useState<Record<string, string>>(() => ({ ...budget.flagNames }));
  const submit = (e: FormEvent) => {
    e.preventDefault();
    save(Object.fromEntries(FLAGS.map(([flag]) => [flag, names[flag]?.trim() ?? ""])));
    close();
  };
  return (
    <Modal title={t("Flag names")} close={close}>
      <form onSubmit={submit}>
        <p className="help">{t("Name the flags the way you use them, like Reimburse or Tax. A flag without a name goes by its color.")}</p>
        <div className="flag-names">
          {FLAGS.map(([flag, color]) => (
            <label key={flag}>
              <FlagIcon flag={flag} size={12} />
              <input
                aria-label={t("{color} flag's name", { color: t(color) })}
                placeholder={t(color)}
                maxLength={40}
                value={names[flag] ?? ""}
                onChange={(e) => setNames((n) => ({ ...n, [flag]: e.target.value }))}
              />
            </label>
          ))}
        </div>
        <div className="modal-actions">
          <button type="button" className="secondary" onClick={close}>
            {t("Cancel")}
          </button>
          <button className="primary">{t("Save names")}</button>
        </div>
      </form>
    </Modal>
  );
}
