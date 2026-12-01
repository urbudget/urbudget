import { useLayoutEffect, useRef, type RefObject } from "react";
import { moving } from "./Reveal";

/**
 * Rows that change places glide there rather than jump: after a render in which `moved` is true,
 * each element in `ref` marked `data-flip` (a key) that now sits higher or lower is drawn where it
 * was and eased to where it is, and one that's new fades in. Places are read within the list
 * (offsetTop), so scrolling doesn't count as moving. Other renders (another filter, say) just
 * note where everything is.
 */
export function useFlip(ref: RefObject<HTMLElement | null>, moved: boolean) {
  const last = useRef(new Map<string, number>());
  useLayoutEffect(() => {
    const list = ref.current;
    if (!list) return;
    const nodes = [...list.querySelectorAll<HTMLElement>("[data-flip]")];
    const now = new Map(nodes.map((node) => [node.dataset.flip!, node.offsetTop]));
    if (moved && moving())
      for (const node of nodes) {
        if (typeof node.animate !== "function") continue;
        const was = last.current.get(node.dataset.flip!);
        const timing = { duration: 240, easing: "cubic-bezier(0.2, 0.7, 0.3, 1)" };
        // A row that's new fades in where the others make room for it.
        if (was === undefined) node.animate([{ opacity: 0 }, { opacity: 1 }], timing);
        else if (Math.abs(was - node.offsetTop) >= 1)
          node.animate([{ transform: `translateY(${was - node.offsetTop}px)` }, { transform: "none" }], timing);
      }
    last.current = now;
  });
}
