import {
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { ChevronDown, ChevronRight, Plus } from "lucide-react";
import { Popover } from "./Popover";
import { t, tn, useLanguage } from "../i18n";

/** The id of the "Create “…”" row that `create` adds. */
const CREATE = "\u0000create";

export type Option = {
  id: string;
  label: string;
  /** Supporting text beneath the label, also included when searching. */
  description?: string;
  /** Heading the option is listed under. */
  group?: string;
  /** Right-aligned text, e.g. an available balance. */
  detail?: ReactNode;
  detailTone?: string;
  /** Extra words that match a search but are not shown. */
  keywords?: string;
  disabled?: boolean;
  /**
   * The option this one is listed under while browsing (a subcategory under its category). It
   * shows once that option is opened (its button, or → on it), and search finds it at any time.
   */
  parent?: string;
  /** The text it shows while listed under its parent; `label` (the whole path, which the field
   * shows once it's chosen) is what search shows. */
  short?: string;
  /** Shown in place of `detail` while searching only: a subcategory's parent's balance, once a
   * search lists it on its own. */
  searchDetail?: ReactNode;
};
const LIMIT = 200;
/** Bidi isolation and direction marks, which labels may carry for right-to-left text: not part of a search. */
const plain = (text: string) => text.replace(/[\u2066-\u2069\u200e\u200f]/g, "");

/**
 * A text field with a filtered list. In select mode `value` is an option id; in free-text
 * mode (`freeText`) the field's text is the value and options are suggestions.
 */
export function Combobox({
  options,
  value,
  onChange,
  freeText = false,
  text,
  onTextChange,
  label,
  placeholder,
  autoFocus,
  className = "",
  popoverClassName = "",
  footer,
  emptyText = t("No matches"),
  onKeyDown,
  disabled,
  groupHints = true,
  create,
  onClear,
}: {
  options: Option[];
  /** Selected option id (select mode). */
  value?: string | null;
  onChange: (id: string, option: Option) => void;
  freeText?: boolean;
  /** Current text (free-text mode). */
  text?: string;
  onTextChange?: (text: string) => void;
  label: string;
  placeholder?: string;
  autoFocus?: boolean;
  className?: string;
  popoverClassName?: string;
  footer?: ReactNode;
  emptyText?: string;
  /** Called for keys the combobox does not handle (Enter when closed, Escape when closed…). */
  onKeyDown?: (e: KeyboardEvent<HTMLInputElement>) => void;
  disabled?: boolean;
  /** While searching, show each match's group beside it (e.g. a category's group). */
  groupHints?: boolean;
  /**
   * Offer to create what was typed when no option has that name: a row pinned below the
   * matches, "Create category “Pet food”", that calls `onCreate` with the text instead of
   * choosing an option. With `blank`, the row is there before anything is typed too, and
   * calls `onCreate("")`. In free-text mode the row is highlighted unless an option starts
   * with the text (or a word in it does), so Enter and Tab keep a new name as typed.
   */
  create?: { label: string; blank?: string; onCreate: (text: string) => void };
  /** Select mode: emptying the field and leaving it (or pressing Enter) chooses nothing, instead
   * of putting the choice back. */
  onClear?: () => void;
}) {
  const id = useId();
  const box = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState<string | null>(null);
  const [active, setActive] = useState(0);
  // Options opened while browsing, to list what's under them (a category's subcategories).
  const [opened, setOpened] = useState<ReadonlySet<string>>(new Set());
  const nesting = useMemo(() => {
    const counts = new Map<string, number>();
    for (const o of options) if (o.parent && !o.disabled) counts.set(o.parent, (counts.get(o.parent) ?? 0) + 1);
    return counts;
  }, [options]);
  useEffect(() => {
    if (disabled) {
      setOpen(false);
      setQuery(null);
    }
  }, [disabled]);
  const selected = options.find((o) => o.id === value);
  // Opening the list shows the chosen option where it is: under its parent, opened.
  useEffect(() => {
    if (open) setOpened(new Set(selected?.parent ? [selected.parent] : []));
  }, [open]);
  const shown = freeText ? (text ?? "") : (query ?? selected?.label ?? "");
  const search = (freeText ? (text ?? "") : (query ?? "")).trim().toLowerCase();
  // The field was emptied by hand: with onClear, that's a choice of nothing.
  const emptied = !!onClear && !freeText && query !== null && !query.trim();

  const typed = (freeText ? (text ?? "") : (query ?? "")).trim();
  const language = useLanguage();
  const { matches, strong } = useMemo(() => {
    let found: Option[],
      strong = 0;
    if (!search) found = options.filter((o) => !o.disabled && (!o.parent || opened.has(o.parent))).slice(0, LIMIT);
    else {
      const starts: Option[] = [],
        words: Option[] = [],
        contains: Option[] = [];
      for (const o of options) {
        if (o.disabled) continue;
        const name = plain(o.label).toLowerCase();
        if (name.startsWith(search) || (o.short && plain(o.short).toLowerCase().startsWith(search))) starts.push(o);
        else if (name.includes(` ${search}`)) words.push(o);
        else if (
          name.includes(search) ||
          o.description?.toLowerCase().includes(search) ||
          o.group?.toLowerCase().includes(search) ||
          o.keywords?.toLowerCase().includes(search)
        )
          contains.push(o);
        if (starts.length >= LIMIT) break;
      }
      // Keep group order, but prefer names that start with the search, then a word that does.
      found = [...starts, ...words, ...contains].slice(0, LIMIT);
      strong = Math.min(found.length, starts.length + words.length);
    }
    // Only a top-level option of that name counts: a subcategory called that still offers to create it.
    const exact = !!search && options.some((o) => !o.parent && plain(o.label).toLowerCase() === search);
    const row = search && !exact ? t("{action} “{name}”", { action: create?.label ?? "", name: typed }) : create?.blank;
    return { matches: create && row ? [...found, { id: CREATE, label: row }] : found, strong };
  }, [options, search, create, typed, language, opened]);
  const grouped = !search && options.some((o) => o.group);
  const creating = matches.at(-1)?.id === CREATE;

  // The option opened or closed stays highlighted as the list changes around it.
  const stay = useRef<string | null>(null);
  useEffect(() => {
    const kept = stay.current === null ? -1 : matches.findIndex((o) => o.id === stay.current);
    stay.current = null;
    if (kept >= 0) return setActive(kept);
    const index = matches.findIndex((o) => o.id === value);
    // Typing a new name keeps it: nothing starts like it, so the create row comes first.
    if (freeText && search && creating && !strong) setActive(matches.length - 1);
    // Leave no row highlighted for a pending clear. Arrow keys or the pointer can
    // still highlight a category explicitly before Enter chooses it.
    else setActive(emptied ? -1 : index >= 0 && !search ? index : 0);
  }, [matches, value, search, freeText, creating, strong, emptied]);
  useEffect(() => {
    list.current
      ?.querySelector<HTMLElement>(`[data-index="${active}"]`)
      ?.scrollIntoView?.({ block: "nearest" });
  }, [active, open]);

  const toggle = (id: string, show = !opened.has(id)) => {
    stay.current = id;
    setOpened((now) => {
      const next = new Set(now);
      if (show) next.add(id);
      else next.delete(id);
      return next;
    });
  };
  const choose = (option: Option | undefined) => {
    if (!option || disabled) return;
    setOpen(false);
    setQuery(null);
    if (option.id === CREATE) return create?.onCreate(option.label === create.blank ? "" : typed);
    if (freeText) onTextChange?.(option.label);
    onChange(option.id, option);
  };
  const key = (e: KeyboardEvent<HTMLInputElement>) => {
    // Browsing (nothing typed): → opens the highlighted option's list and ← closes it, or goes
    // back up to the option a listed one is under (mirrored right to left).
    if (open && !search && query === null && (e.key === "ArrowRight" || e.key === "ArrowLeft") && matches[active]) {
      const rtl = box.current?.closest("[dir]")?.getAttribute("dir") === "rtl";
      const forward = (e.key === "ArrowRight") !== rtl;
      const o = matches[active];
      if (forward && nesting.has(o.id) && !opened.has(o.id)) {
        e.preventDefault();
        toggle(o.id, true);
        return;
      }
      const up = !forward ? (opened.has(o.id) ? o.id : o.parent) : undefined;
      if (up) {
        e.preventDefault();
        toggle(up, false);
        return;
      }
    }
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (!open) return setOpen(true);
      const step = e.key === "ArrowDown" ? 1 : -1;
      setActive((i) => Math.min(Math.max(0, i + step), matches.length - 1));
      return;
    }
    if (e.key === "Enter" && emptied && (!open || !matches[active])) {
      // Clearing is a selection, just like choosing a row. Let the parent receive the
      // next Enter after it has rendered the new value, rather than saving stale state.
      e.preventDefault();
      setOpen(false);
      setQuery(null);
      onClear!();
      return;
    }
    if (open && e.key === "Enter" && (matches[active] && (!freeText || search))) {
      // Keeping typed text chooses nothing, so Enter carries on as it would with no list.
      if (freeText && matches[active].id === CREATE) {
        setOpen(false);
        onKeyDown?.(e);
        return;
      }
      e.preventDefault();
      choose(matches[active]);
      return;
    }
    if (open && e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      setOpen(false);
      setQuery(null);
      return;
    }
    // Tab takes the highlighted match, but never creates anything on its way to the next field.
    if (open && e.key === "Tab" && (search || emptied) && matches[active] && matches[active].id !== CREATE) choose(matches[active]);
    onKeyDown?.(e);
  };

  let lastGroup: string | undefined;
  // While browsing a list where some options open (a category's subcategories), every row keeps
  // room for the button that opens them, so the amounts line up in one column (A6-F18).
  const expands = !search && matches.some((o) => nesting.has(o.id));
  return (
    <div className={`combobox ${className}`} ref={box}>
      <input
        role="combobox"
        aria-label={label}
        aria-expanded={open}
        aria-controls={`${id}-list`}
        aria-autocomplete="list"
        aria-activedescendant={open && matches[active] ? `${id}-${active}` : undefined}
        placeholder={placeholder ?? (freeText ? undefined : selected ? undefined : t("Choose…"))}
        value={shown}
        // The whole choice, for a field too narrow to show it (a subcategory's path, A6-F17).
        title={selected ? (selected.description ? `${selected.label} · ${selected.description}` : selected.label) : undefined}
        autoFocus={autoFocus}
        disabled={disabled}
        onFocus={(e) => {
          if (!freeText) e.currentTarget.select();
        }}
        onClick={() => setOpen(true)}
        onChange={(e) => {
          if (freeText) onTextChange?.(e.target.value);
          else {
            setQuery(e.target.value);
            if (onClear && !e.target.value.trim()) setActive(-1);
          }
          setOpen(true);
        }}
        onBlur={() => {
          if (emptied) onClear!();
          setOpen(false);
          setQuery(null);
        }}
        onKeyDown={key}
      />
      {!freeText && (
        <ChevronDown
          size={14}
          className="combobox-caret"
          aria-hidden
          onMouseDown={(e) => {
            e.preventDefault();
            if (disabled) return;
            box.current?.querySelector("input")?.focus();
            setOpen((o) => !o);
          }}
        />
      )}
      <Popover
        open={!disabled && open && (matches.length > 0 || !freeText)}
        onClose={(reason) => {
          // Outside mousedown closes the list before the input's blur can commit the
          // empty value. Escape and Back cancel the edit instead.
          if (reason === "outside" && emptied) onClear!();
          setOpen(false);
          setQuery(null);
        }}
        anchor={box}
        matchWidth
        focus={false}
        role="presentation"
        className={`combobox-popover ${popoverClassName}`}
      >
        <ul id={`${id}-list`} role="listbox" aria-label={label} ref={list} className={expands ? "expands" : undefined} onMouseDown={(e) => e.preventDefault()}>
          {matches.map((o, i) => {
            const heading = grouped && o.group !== lastGroup ? o.group : undefined;
            lastGroup = o.group;
            const nested = !search && !!o.parent;
            const under = !search ? nesting.get(o.id) : undefined;
            const detail = search && o.searchDetail !== undefined ? o.searchDetail : o.detail;
            const Option = under ? "div" : "li";
            const option = (
              <Option
                key={o.id}
                id={`${id}-${i}`}
                data-index={i}
                role="option"
                aria-selected={o.id === value}
                className={`combobox-option${i === active ? " active" : ""}${o.id === value ? " selected" : ""}${o.id === CREATE ? " create" : ""}${nested ? " nested" : ""}`}
                onMouseEnter={() => setActive(i)}
                onClick={() => choose(o)}
              >
                {o.id === CREATE && <Plus size={14} aria-hidden />}
                <span>
                  {nested ? (
                    <>
                      <span aria-hidden>{o.short ?? o.label}</span>
                      <span className="sr-only">{o.label}</span>
                    </>
                  ) : (
                    o.label
                  )}
                  {o.description && <> <small className="combobox-description">{o.description}</small></>}
                  {under && <span className="sr-only">{tn(under, "{count} subcategory", "{count} subcategories")}</span>}
                </span>
                {!grouped && search && groupHints && o.group && <small>{o.group}</small>}
                {detail !== undefined && <span className={`combobox-detail ${o.detailTone ?? ""}`}>{detail}</span>}
              </Option>
            );
            const shown = opened.has(o.id);
            return [
              heading && (
                <li key={`g-${heading}-${i}`} className="combobox-group" role="presentation">
                  {heading}
                </li>
              ),
              under ? (
                // What's under an option opens with its own button, beside the option rather than in it.
                <li key={o.id} role="none" className={`combobox-row${i === active ? " active" : ""}`}>
                  {option}
                  <button
                    type="button"
                    tabIndex={-1}
                    className="combobox-expand"
                    aria-expanded={shown}
                    aria-label={shown ? t("Hide subcategories of {category}", { category: o.label }) : t("Show subcategories of {category}", { category: o.label })}
                    title={shown ? t("Hide subcategories") : t("Show subcategories")}
                    onClick={() => toggle(o.id)}
                  >
                    {/* Closed, it points the way the list opens; right to left, the stylesheet mirrors it (A6-F16). */}
                    {shown ? <ChevronDown size={14} aria-hidden /> : <ChevronRight size={14} aria-hidden />}
                  </button>
                </li>
              ) : (
                option
              ),
            ];
          })}
          {!matches.length && <li className="combobox-empty">{emptyText}</li>}
        </ul>
        {footer}
      </Popover>
    </div>
  );
}
