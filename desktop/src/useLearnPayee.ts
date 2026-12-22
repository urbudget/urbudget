import { api } from "./bridge";
import { workflow } from "./steps";
import type { Transform } from "./useBudget";
import type { PayeeRulePreview } from "./engineReads";
import { payeeRuleSuggestion } from "./payees";
import { errorText } from "./format";
import { useToast } from "./ui";
import { formatCount, t, tn } from "./i18n";
import { id, type Budget, type Transaction } from "./types";

/**
 * Returns a function to call after a transaction is saved: when it came from a bank file and
 * was given a new payee, it offers to name that bank text the same way from now on, and then
 * to do the same to earlier transactions with it.
 */
export function useLearnPayee(transform: Transform, undo?: () => void) {
  const toast = useToast();
  const fail = (e: unknown) => toast({ message: errorText(e), tone: "error" });
  const count = formatCount;
  return (before: Budget, saved: Transaction) => {
    // Only a transaction from a bank file, saved under a new payee, says what its bank text is called.
    const prev = before.transactions.find((t) => t.id === saved.id);
    const raw = prev?.importedPayee;
    if (!prev || !raw || saved.transferAccountId || prev.payee === saved.payee) return;
    // The engine says which rule text would give that bank text this payee from now on, if any would.
    void payeeRuleSuggestion(before, { payee: saved.payee, text: raw }).then(({ match }) => match && offer(match, saved.payee.trim()), () => {});
  };
  function offer(match: string, payee: string) {
    const rule = { id: id(), match, payee, categoryId: null };
    const add = async () => {
      // The engine saves the rule and says what it would change on earlier transactions, with the
      // key that applying it checks (payee_rules.rs): one logic for the count and the change.
      let shown: PayeeRulePreview | null = null;
      await transform(async (b) => {
        const steps = [workflow({ type: "savePayeeRule", rule })];
        shown = await api.payeeRulePreview(b, { ruleIds: [rule.id] }, undefined, steps);
        return steps;
      });
      const preview = shown as PayeeRulePreview | null;
      const others = preview?.count ?? 0;
      const reapply = () =>
        transform([workflow({ type: "reapplyPayeeRules", ruleIds: [rule.id], confirmedPreviewKey: preview?.previewKey })]).then(
          () =>
            toast({
              message: tn(others, "Updated {count} transaction.", "Updated {count} transactions.", { count: count(others) }),
              action: undo && { label: t("Undo"), onClick: undo },
            }),
          fail,
        );
      toast(
        others
          ? {
              message: tn(
                others,
                "Rule added. Apply it to {count} earlier transaction too?",
                "Rule added. Apply it to {count} earlier transactions too?",
                { count: count(others) },
              ),
              duration: 10000,
              action: { label: t("Apply"), onClick: () => void reapply() },
            }
          : { message: t("Rule added."), action: undo && { label: t("Undo"), onClick: undo } },
      );
    };
    toast({
      message: t("Always use {payee} for bank payees with “{match}”?", { payee: rule.payee, match: rule.match }),
      duration: 10000,
      action: { label: t("Add rule"), onClick: () => void add().catch(fail) },
    });
  }
}
