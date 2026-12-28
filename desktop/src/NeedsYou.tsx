import { useId, type ReactNode } from "react";
import { CalendarMinus, ChevronRight, Tag, TrendingDown, TriangleAlert } from "lucide-react";
import { shortfall, useLiquidity } from "./deposits";
import { money, monthName } from "./format";
import { t, tn } from "./i18n";
import type { NeedsCategory } from "./needsCategory";
import type { Budget, Summary } from "./types";
import { Reveal } from "./ui/Reveal";

/** The most short months listed: past that, the first ones are where to start. */
const MONTHS = 3;

type RowProps = { tone: "negative" | "attention" | "warning"; icon: ReactNode; title: string; detail?: string; action?: string; onAction?: () => void };

/** One thing that needs the person: its mark, what it is, what it comes to, and the way to it. */
function Row({ tone, icon, title, detail, action, onAction }: RowProps) {
  const id = useId();
  return (
    <div className="needs-row">
      <span className={`needs-icon ${tone}`} aria-hidden>
        {icon}
      </span>
      <p>
        <strong id={id}>{title}</strong>
        {detail && <span>{detail}</span>}
      </p>
      {onAction && (
        <button className="link-button" aria-describedby={id} onClick={onAction}>
          {action}
          <ChevronRight size={14} aria-hidden />
        </button>
      )}
    </div>
  );
}

/**
 * What needs the person on Budget, in one quiet card under Unassigned: a line each, most urgent
 * first, and no card with nothing to say. Overspending with no category yet is its own line: the
 * categories' overspending never counts it (`Summary.uncategorized`).
 */
export function NeedsYou({ overspent, needs, shortfalls, cash, onOverspent, onCategorize, onMonth }: {
  /** The month's overspent categories: how many, and what it takes to cover them. */
  overspent: { count: number; amount: number };
  needs?: Pick<NeedsCategory, "count" | "amount">;
  shortfalls: Summary["futureShortfalls"];
  /** Said while certificates hold some of the budget's money (CashShort); null when none do. */
  cash: { budget: Budget; onOpen?: () => void } | null;
  onOverspent: () => void;
  onCategorize?: () => void;
  /** Shows a later month, one that's short. */
  onMonth?: (month: string) => void;
}) {
  const props = { overspent, needs, shortfalls, onOverspent, onCategorize, onMonth };
  // Read only for a budget with certificates: a hook of its own, so in a component of its own.
  return cash ? <WithCash {...props} {...cash} /> : <Card {...props} />;
}

type CardProps = Omit<Parameters<typeof NeedsYou>[0], "cash">;

function WithCash({ budget, onOpen, ...props }: CardProps & { budget: Budget; onOpen?: () => void }) {
  const { data } = useLiquidity(budget);
  return <Card {...props} cash={data?.gap ? { title: shortfall(data.gap), onOpen } : null} />;
}

function Card({ overspent, needs, shortfalls, cash = null, onOverspent, onCategorize, onMonth }: CardProps & { cash?: { title: string; onOpen?: () => void } | null }) {
  const waiting = needs?.count ?? 0;
  const open = overspent.count > 0 || waiting > 0 || shortfalls.length > 0 || !!cash;
  return (
    <Reveal open={open}>
      <section className="needs-you" aria-label={t("Needs you")}>
        <Reveal open={overspent.count > 0}>
          <Row
            tone="negative"
            icon={<TriangleAlert size={14} />}
            title={tn(overspent.count, "{count} overspent category", "{count} overspent categories")}
            detail={t("{amount} to cover", { amount: money(overspent.amount, { symbol: true }) })}
            action={t("Show")}
            onAction={onOverspent}
          />
        </Reveal>
        <Reveal open={waiting > 0}>
          <Row
            tone="attention"
            icon={<Tag size={14} />}
            title={tn(waiting, "{count} transaction needs a category", "{count} transactions need a category")}
            detail={tn(
              waiting,
              "{amount} counts as overspending until it has one.",
              "{amount} counts as overspending until they have one.",
              { amount: money(needs?.amount ?? 0, { symbol: true }) },
            )}
            action={t("Review")}
            onAction={onCategorize}
          />
        </Reveal>
        {/* By place, not by month: with the first one put right, the others move up and the last folds. */}
        {Array.from({ length: MONTHS }, (_, i) => {
          const short = shortfalls[i];
          return (
            <Reveal key={i} open={!!short}>
              {short && (
                <Row
                  tone="negative"
                  icon={<CalendarMinus size={14} />}
                  title={t("{month} is short by {amount}", { month: monthName(short.month), amount: money(short.amount, { symbol: true }) })}
                  detail={t("Move money back from a future month.")}
                  action={t("Show")}
                  onAction={onMonth && (() => onMonth(short.month))}
                />
              )}
            </Reveal>
          );
        })}
        <Reveal open={!!cash}>{cash && <Row tone="warning" icon={<TrendingDown size={14} />} title={cash.title} action={t("Show")} onAction={cash.onOpen} />}</Reveal>
      </section>
    </Reveal>
  );
}
