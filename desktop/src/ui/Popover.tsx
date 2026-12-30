import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import { getDirection } from "../i18n";

/** An element to attach to, or a point (for right-click menus). */
export type Anchor = RefObject<HTMLElement | null> | { x: number; y: number };
export type Placement = "bottom-start" | "bottom-end" | "top-start" | "right-start";
const isRef = (a: Anchor): a is RefObject<HTMLElement | null> => "current" in a;
/** Where a menu opened from `rect` starts: its left edge, or its right edge right to left. */
export const startEdge = (rect: DOMRect) => (getDirection() === "rtl" ? rect.right : rect.left);

/**
 * A floating panel attached to an anchor. It stays inside the window, flips above the
 * anchor when there is no room below (and beside it, when there's none above either, so what it
 * was opened from still shows), and closes on Escape or a click outside. A menu also
 * closes on a second press of its button, and when the window loses focus.
 *
 * Placed again as its size changes, it can go from below its anchor to above it. A form that's
 * typed in mustn't (`hold`): it stays where it opened, beside what it was opened from as the page
 * scrolls, and moves up only by what no longer fits under it.
 */
export function Popover({
  open,
  onClose,
  anchor,
  placement = "bottom-start",
  matchWidth = false,
  hold,
  focus = true,
  focusNow = false,
  className = "",
  role = "dialog",
  modal = role === "menu",
  label,
  children,
}: {
  open: boolean;
  onClose: (reason: "outside" | "escape" | "blur") => void;
  anchor: Anchor;
  placement?: Placement;
  /** At least as wide as the anchor (for dropdown lists). */
  matchWidth?: boolean;
  /** Keep the place it opened in as its content changes size, rather than choosing again: one with this much room under it, for what may yet show in it. */
  hold?: number;
  /** Move focus into the panel when it opens, and back when it closes. */
  focus?: boolean;
  /** To its `data-autofocus` field at once, where typing opened it and goes on. */
  focusNow?: boolean;
  className?: string;
  role?: string;
  /**
   * A click outside only closes it, without acting on what's under it, as with a menu (the
   * default for one). For panels whose page clicks would undo their context, such as the
   * register's selection.
   */
  modal?: boolean;
  label?: string;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const previousFocus = useRef<HTMLElement | null>(null);
  // A calendar moves focus in its own passive effect, before the parent's effect runs.
  // Remember the opener earlier and only when opening, not on panel rerenders.
  useLayoutEffect(() => {
    if (open) previousFocus.current = document.activeElement as HTMLElement | null;
  }, [open]);
  const [position, setPosition] = useState<{ left: number; top: number; minWidth?: number } | null>(null);
  const close = useRef(onClose);
  close.current = onClose;
  /** It went above its anchor, or beside it, this time it opened. */
  const above = useRef(false);
  const beside = useRef(false);
  /** With `hold`, where it opened: its start edge and its top, and where its anchor was then. */
  const held = useRef<{ start: number; top: number; anchor: DOMRect } | null>(null);

  useLayoutEffect(() => {
    held.current = null;
    if (!open) {
      setPosition(null);
      above.current = beside.current = false;
      return;
    }
    const place = (scrolled = false) => {
      const el = ref.current;
      const rect = isRef(anchor)
        ? anchor.current?.getBoundingClientRect()
        : new DOMRect(anchor.x, anchor.y, 0, 0);
      if (!el || !rect) return;
      const gap = 4,
        margin = 8,
        w = el.offsetWidth,
        h = el.offsetHeight,
        room = hold ?? 0;
      // Start and end are the anchor's left and right edges, the other way round right to left;
      // "right-start" opens beside the anchor, on its left right to left.
      const rtl = getDirection() === "rtl";
      if (held.current) {
        // With the page as it scrolls, and with nothing else its anchor does (lifted as it's marked).
        if (scrolled) held.current = { start: held.current.start + rect.left - held.current.anchor.left, top: held.current.top + rect.top - held.current.anchor.top, anchor: rect };
        const { start, top } = held.current;
        setPosition({
          left: Math.min(Math.max(margin, rtl ? start - w : start), innerWidth - w - margin),
          top: Math.max(margin, Math.min(top, innerHeight - margin - h)),
          minWidth: matchWidth ? rect.width : undefined,
        });
        return;
      }
      let left =
        placement === "bottom-end"
          ? rtl ? rect.left : rect.right - w
          : placement === "right-start"
            ? rtl ? rect.left - gap - w : rect.right + gap
            : rtl ? rect.right - w : rect.left;
      let top =
        placement === "top-start"
          ? rect.top - h - gap
          : placement === "right-start"
            ? rect.top
            : rect.bottom + gap;
      // Once above, it stays above while it fits there, rather than flipping back and forth as its
      // content shrinks and grows (a list filtered as it's typed in).
      const stays = above.current && rect.top - h - gap >= margin;
      if (top + h + room > innerHeight - margin || stays) top = Math.max(margin, rect.top - h - gap);
      if (top < margin) top = margin;
      above.current = top < rect.top;
      // Taller than the room above and below: beside it, on the side it reads to if that has room.
      const covers = top < rect.bottom && top + h > rect.top;
      if (isRef(anchor) && !matchWidth && placement !== "right-start" && (covers || beside.current)) {
        const after = rect.right + gap, before = rect.left - gap - w;
        const side = (rtl ? [before, after] : [after, before]).find((x) => x >= margin && x + w <= innerWidth - margin);
        beside.current = side !== undefined;
        if (side !== undefined) {
          left = side;
          top = Math.max(margin, Math.min(rect.top, innerHeight - margin - h - room));
        }
      }
      left = Math.min(Math.max(margin, left), innerWidth - w - margin);
      if (hold !== undefined) held.current = { start: rtl ? left + w : left, top, anchor: rect };
      setPosition({ left, top, minWidth: matchWidth ? rect.width : undefined });
    };
    place();
    // It follows its own size, and its anchor's (a search box that widens as it opens). Another
    // window size is another place to choose.
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(() => place());
    if (ref.current) observer?.observe(ref.current);
    if (hold === undefined && isRef(anchor) && anchor.current) observer?.observe(anchor.current);
    const resized = () => {
      held.current = null;
      place();
    };
    addEventListener("resize", resized);
    const scrolled = () => place(true);
    addEventListener("scroll", scrolled, true);
    return () => {
      observer?.disconnect();
      removeEventListener("resize", resized);
      removeEventListener("scroll", scrolled, true);
    };
  }, [open, anchor, placement, matchWidth, hold]);

  // Opened by typing (`focusNow`): its field has focus before the next key, rather than a frame later.
  const placed = open && position !== null;
  useLayoutEffect(() => {
    if (placed && focusNow) ref.current?.querySelector<HTMLElement>("[data-autofocus]")?.focus({ preventScroll: true });
  }, [placed, focusNow]);

  useEffect(() => {
    if (!open) return;
    const previous = previousFocus.current;
    const panel = ref.current;
    const frame = focus
      ? requestAnimationFrame(() => {
        const panel = ref.current;
        (
          panel?.querySelector<HTMLElement>("[data-autofocus]") ??
          panel?.querySelector<HTMLElement>(
            "[role=menuitem]:not([aria-disabled=true]),input,select,textarea,button:not(:disabled)",
          )
        )?.focus();
      })
      : undefined;
    // Popovers opened from inside this one (a category list in a filter panel) are portals
    // added after it: clicks in them are inside, and Escape closes only the topmost.
    const nested = (el: Element | null) =>
      !!el && !!ref.current && el !== ref.current && !!(ref.current.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING);
    // The press that closes a menu (or a modal panel) does only that, as a native menu's does: its
    // click doesn't go on to act on what's under it (reopen the menu from its button, pick a row,
    // tick a box). It's let go once the press ends, or after a second if it ends elsewhere.
    const takePress = (e: MouseEvent) => {
      e.preventDefault();
      e.stopPropagation();
      const swallow = (c: MouseEvent) => {
        c.stopPropagation();
        c.preventDefault();
      };
      const release = () => document.removeEventListener("click", swallow, true);
      document.addEventListener("click", swallow, true);
      document.addEventListener("mouseup", () => setTimeout(release), { capture: true, once: true });
      setTimeout(release, 1000);
    };
    const outside = (e: MouseEvent) => {
      const target = e.target as Node;
      if (ref.current?.contains(target)) return;
      const onAnchor = isRef(anchor) && !!anchor.current?.contains(target);
      // A panel other than a menu leaves a press on its anchor to the anchor (a combobox's field
      // stays open as it's clicked in; a button may toggle it).
      if (onAnchor && role !== "menu") return;
      if (!onAnchor && nested((target as Element).closest?.(".popover") ?? null)) return;
      if (onAnchor || modal) takePress(e);
      close.current("outside");
    };
    // A menu also closes when the window loses focus (switching to another app), as native menus do.
    const blur = () => {
      if (role === "menu") close.current("blur");
    };
    // Capture phase, so an Escape that closes the popover does not also close a dialog under it.
    const key = (e: KeyboardEvent) => {
      const all = document.querySelectorAll(".popover");
      if (e.key === "Escape" && all[all.length - 1] === ref.current) {
        e.stopPropagation();
        e.preventDefault();
        close.current("escape");
      }
    };
    document.addEventListener("mousedown", outside, true);
    document.addEventListener("keydown", key, true);
    addEventListener("blur", blur);
    return () => {
      if (frame !== undefined) cancelAnimationFrame(frame);
      document.removeEventListener("mousedown", outside, true);
      document.removeEventListener("keydown", key, true);
      removeEventListener("blur", blur);
      // React can remove the portal and clear its ref before this cleanup.
      // A removed focused control leaves focus on body; retain outside focus.
      if (focus && previous?.isConnected &&
          (panel?.contains(document.activeElement) || document.activeElement === document.body))
        previous.focus();
    };
  }, [open, anchor, focus, role, modal]);

  if (!open) return null;
  return createPortal(
    <div
      ref={ref}
      className={`popover ${className}`}
      role={role}
      aria-label={label}
      style={{
        left: position?.left ?? 0,
        top: position?.top ?? 0,
        minWidth: position?.minWidth,
        visibility: position ? "visible" : "hidden",
      }}
    >
      {children}
    </div>,
    document.body,
  );
}
