import { useRef } from "react";

/**
 * A figure that moves into place when it changes: the new one rises and fades in over where the old
 * one was (`.tick`). Not when it first shows, so a page that opens doesn't flicker all over; and a
 * figure keeps its class while it stays, so drawing the page again mid-way doesn't cut it short.
 */
export function Tick({ text, className }: { text: string; className?: string }) {
  const last = useRef<{ text: string; tick: boolean } | null>(null);
  if (!last.current) last.current = { text, tick: false };
  else if (last.current.text !== text) last.current = { text, tick: true };
  const name = `${className ?? ""}${last.current.tick ? " tick" : ""}`.trim();
  return (
    <span key={text} className={name || undefined}>
      {text}
    </span>
  );
}
