// The React side of hiding amounts (privacy.ts has the policy). Every amount on screen goes
// through `money()`, which already shows the mask while amounts are hidden; these are for what a
// plain string can't do: an accessible name for the mask, a reveal, a whole block or chart kept
// out of the page, and an amount field that needs a deliberate reveal before it can be edited.
//
// Examples (the developer note for brief 10):
//
//   // Masked text with an accessible name ("Amount hidden") while hidden; the figure otherwise.
//   <Amount value={balance} className="amount" />
//
//   // A component whose amounts a reveal can show: shadow the imported `money` with the hook.
//   function ReviewRow({ cents }) { const money = useMoney(); return <td>{money(cents)}</td>; }
//
//   // A review (an impact preview, a conflict, a proposal): one eye shows all its amounts, until
//   // it closes, the window goes to the background, another budget opens or the setting changes.
//   const reveal = useReveal();
//   <RevealButton revealed={reveal.revealed} onToggle={reveal.toggle} label={t("Show amounts")} />
//   <RevealScope revealed={reveal.revealed}>…rows using useMoney()…</RevealScope>
//
//   // Text the engine wrote with amounts in it: never filtered, kept out of the page whole.
//   <Masked label={t("Description hidden")}>{move.description}</Masked>
//
//   // A field holding an amount: masked and read only until a click, Enter or Space reveals it.
//   <PrivateAmountInput value={text} onChange={…} aria-label={t("Amount")} remaskOnBlur />
//
//   // A chart whose shape would still give the figures away.
//   if (useMasked()) return <ConcealedChart height={180} />;
//
// Exports and copies of real figures ask first: `if (!(await confirmRealValues("export"))) return;`
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  useSyncExternalStore,
  type InputHTMLAttributes,
  type KeyboardEvent,
  type ReactNode,
  type Ref,
} from "react";
import { Eye, EyeOff } from "lucide-react";
import "./privacy.css";
import { money as formatMoney } from "../format";
import { t } from "../i18n";
import { amountsHidden, MASK, remaskEpoch, setAmountsHidden, subscribeHid, subscribePrivacy } from "../privacy";
import { useToast } from "./Toast";

/** Whether amounts are hidden now; the component renders again when that changes. */
export const useAmountsHidden = () => useSyncExternalStore(subscribePrivacy, amountsHidden, amountsHidden);
/** Moves on whenever reveals end (privacy.ts `remaskEpoch`). */
export const useRemaskEpoch = () => useSyncExternalStore(subscribePrivacy, remaskEpoch, remaskEpoch);

const Scope = createContext(false);

/** A review whose amounts one reveal shows: inside it, `useMasked` and `useMoney` follow `revealed`. */
export function RevealScope({ revealed, children }: { revealed: boolean; children: ReactNode }) {
  const outer = useContext(Scope);
  return <Scope.Provider value={outer || revealed}>{children}</Scope.Provider>;
}

/** Whether amounts here show as the mask: hidden, and no reveal around this component. */
export function useMasked() {
  const hidden = useAmountsHidden();
  const revealed = useContext(Scope);
  return hidden && !revealed;
}

/**
 * `money()` for a component a reveal can show: `const money = useMoney();` at the top of the
 * component shadows the import, and every amount in it follows the reveal around it.
 */
export function useMoney(): typeof formatMoney {
  const masked = useMasked();
  return useCallback<typeof formatMoney>(
    (value, options) => formatMoney(value, { ...options, exact: options?.exact || !masked }),
    [masked],
  );
}

/**
 * A deliberate, local reveal: of one field, one response or one review, never everything. It
 * ends when the component closes, the window goes to the background, another budget opens or the
 * setting changes (each moves `remaskEpoch` on).
 */
export function useReveal() {
  const epoch = useRemaskEpoch();
  const [at, setAt] = useState<number | null>(null);
  const revealed = at !== null && at === epoch;
  const reveal = useCallback(() => setAt(remaskEpoch()), []);
  const hide = useCallback(() => setAt(null), []);
  const toggle = useCallback(() => setAt((was) => (was !== null && was === remaskEpoch() ? null : remaskEpoch())), []);
  return { revealed, reveal, hide, toggle };
}

/**
 * The eye beside something hidden: an ordinary icon button that says what it shows, pressed while
 * it's shown. Nothing renders while amounts aren't hidden (unless `always`).
 */
export function RevealButton({
  revealed,
  onToggle,
  label = t("Show amounts"),
  always = false,
  className = "icon-button",
  size = 15,
}: {
  revealed: boolean;
  onToggle: () => void;
  /** What it shows: "Show amount", "Show reply". The same words while pressed (aria-pressed says so). */
  label?: string;
  always?: boolean;
  className?: string;
  size?: number;
}) {
  const hidden = useAmountsHidden();
  if (!hidden && !always) return null;
  return (
    <button type="button" className={className} aria-label={label} aria-pressed={revealed} title={label} onClick={onToggle}>
      {revealed ? <EyeOff size={size} aria-hidden /> : <Eye size={size} aria-hidden />}
    </button>
  );
}

/** The mask as it's seen and as it's read: "•••" on screen, "Amount hidden" to a screen reader. */
export function MaskText({ label = t("Amount hidden") }: { label?: string }) {
  return (
    <>
      <span aria-hidden="true">{MASK}</span>
      <span className="sr-only">{label}</span>
    </>
  );
}

/** An amount, or the mask with an accessible name while amounts are hidden here. */
export function Amount({
  value,
  currency,
  className,
  symbol,
}: {
  value: number;
  currency?: string | null;
  className?: string;
  symbol?: boolean;
}) {
  const masked = useMasked();
  return <span className={className}>{masked ? <MaskText /> : formatMoney(value, { currency, symbol, exact: true })}</span>;
}

/**
 * Text with amounts in it that the app didn't write through `money()` (a description the engine
 * wrote, a file's figures, an error): while amounts are hidden here it isn't on the page at all,
 * neither shown nor read out, and `label` says what's hidden. Never filtered for digits.
 */
export function Masked({
  children,
  label = t("Hidden while amounts are hidden"),
  className,
}: {
  children: ReactNode;
  label?: string;
  className?: string;
}) {
  const masked = useMasked();
  if (!masked) return <>{children}</>;
  return (
    <span className={`masked-text${className ? ` ${className}` : ""}`}>
      <span aria-hidden="true">{MASK}</span>
      <span className="sr-only">{label}</span>
    </span>
  );
}

/**
 * A block with amounts in it (an assistant's reply, a summary the engine wrote) kept off the page
 * while hidden, with an eye that reveals this block alone. `label` says what's hidden.
 */
export function MaskedBlock({
  children,
  label,
  revealLabel = t("Show"),
  className,
}: {
  children: ReactNode;
  label: string;
  revealLabel?: string;
  className?: string;
}) {
  const masked = useMasked();
  const reveal = useReveal();
  if (!masked || reveal.revealed)
    return (
      <>
        {masked && (
          <div className="masked-block-bar">
            <RevealButton revealed onToggle={reveal.hide} label={revealLabel} />
          </div>
        )}
        {children}
      </>
    );
  return (
    <div className={`masked-block${className ? ` ${className}` : ""}`}>
      <span className="masked-block-text">{label}</span>
      <RevealButton revealed={false} onToggle={reveal.reveal} label={revealLabel} />
    </div>
  );
}

/**
 * In place of a chart while amounts are hidden: its room kept, nothing of its shape or figures,
 * and one name for a screen reader. Charts don't reveal one at a time: Show amounts brings them back.
 */
export function ConcealedChart({ height, label = t("Chart hidden while amounts are hidden") }: { height?: number; label?: string }) {
  return (
    <div className="concealed-chart" role="img" aria-label={label} style={height ? { minHeight: height } : undefined}>
      <span aria-hidden="true">{label}</span>
    </div>
  );
}

type InputProps = InputHTMLAttributes<HTMLInputElement> & {
  ref?: Ref<HTMLInputElement>;
  /** Hide the amount again as soon as the field is left (a grid's cell); else when it closes. */
  remaskOnBlur?: boolean;
};

/**
 * An amount field: while amounts are hidden, one holding an amount the person didn't just type
 * shows the mask, read only, until they choose it (click, Enter or Space). Then it's the field as
 * it was, focused, until it closes (or is left, with `remaskOnBlur`), the window goes to the
 * background or another budget opens. Focus alone never shows the figure. What someone is
 * typing stays visible to them.
 */
export function PrivateAmountInput({ remaskOnBlur = false, ...props }: InputProps) {
  const masked = useMasked();
  const reveal = useReveal();
  // Typed by the person since this field was last empty: theirs to see.
  const [own, setOwn] = useState(false);
  const focusNext = useRef(false);
  const field = useRef<HTMLInputElement | null>(null);
  const empty = props.value === undefined || props.value === null || String(props.value) === "";
  useEffect(() => {
    if (empty) setOwn(false);
  }, [empty]);
  useEffect(() => {
    if (reveal.revealed && focusNext.current) {
      focusNext.current = false;
      field.current?.focus();
    }
  }, [reveal.revealed]);
  const hiding = masked && !reveal.revealed && !own && !empty;
  if (hiding) {
    const show = () => {
      focusNext.current = true;
      reveal.reveal();
    };
    const name = props["aria-label"];
    // Where focus goes is kept (autoFocus, a popover's data-autofocus, a ref that focuses it):
    // focus alone shows nothing, and without them it falls to the page or the wrong control.
    const data = Object.fromEntries(Object.entries(props).filter(([key]) => key.startsWith("data-")));
    return (
      <input
        {...data}
        ref={props.ref}
        autoFocus={props.autoFocus}
        id={props.id}
        className={`${props.className ?? ""} amount-masked`.trim()}
        style={props.style}
        size={props.size}
        disabled={props.disabled}
        readOnly
        value={MASK}
        // Its own name where it has one; else its <label>'s, which still points at this id.
        aria-label={name ? t("{field}, amount hidden", { field: name }) : undefined}
        aria-description={name ? undefined : t("Amount hidden")}
        title={t("Click or press Enter to show and edit")}
        data-masked=""
        onClick={show}
        onKeyDown={(e: KeyboardEvent<HTMLInputElement>) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            show();
          }
        }}
      />
    );
  }
  const { ref, onChange, onBlur, ...rest } = props;
  return (
    <input
      {...rest}
      ref={(el) => {
        field.current = el;
        if (typeof ref === "function") ref(el);
        else if (ref) (ref as { current: HTMLInputElement | null }).current = el;
      }}
      onChange={(e) => {
        if (masked && !reveal.revealed) setOwn(true);
        onChange?.(e);
      }}
      onBlur={(e) => {
        onBlur?.(e);
        if (remaskOnBlur) reveal.hide();
      }}
    />
  );
}

/**
 * The quick switch in the window's header: hides or shows amounts in the app, on this computer.
 * Nothing open closes: a draft keeps what was typed, its amount masked until revealed again.
 */
export function HideAmountsButton() {
  const hidden = useAmountsHidden();
  return (
    <button
      className="icon-button"
      aria-label={t("Hide amounts")}
      aria-pressed={hidden}
      title={hidden ? t("Show amounts") : t("Hide amounts")}
      onClick={() => setAmountsHidden(!hidden)}
    >
      {hidden ? <EyeOff size={16} aria-hidden /> : <Eye size={16} aria-hidden />}
    </button>
  );
}

/**
 * Hiding amounts in this window, from the header's eye, Settings or anywhere else, says so in the
 * usual bubble, with a button that shows them again (Request 64). Showing them says nothing, and
 * takes away a bubble still saying they're hidden. Mounted once, in App.
 */
export function useHidAmountsNotice() {
  const toast = useToast();
  useEffect(() => {
    let notice: AbortController | null = null;
    const offHid = subscribeHid(() => {
      notice?.abort();
      notice = new AbortController();
      toast({
        message: t("Amounts are hidden on this device."),
        action: { label: t("Show amounts"), onClick: () => setAmountsHidden(false) },
        signal: notice.signal,
      });
    });
    const offChange = subscribePrivacy(() => {
      if (amountsHidden()) return;
      notice?.abort();
      notice = null;
    });
    return () => {
      offHid();
      offChange();
      notice?.abort();
    };
  }, [toast]);
}
