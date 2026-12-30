import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { useOneLine } from "./oneLine";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

function Bar({ items }: { items: number }) {
  const line = useOneLine(3);
  return <div role="toolbar" ref={line}>{Array.from({ length: items }, (_, i) => <button key={i}>{i}</button>)}</div>;
}

it("gives way only as far as its contents need, and takes the room back when they go", () => {
  // Each step makes room for one more button on the first line, which has room for two.
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    const bar = this.parentElement!;
    const top = [...bar.children].indexOf(this) < 2 + Number(bar.dataset.tight) ? 0 : 40;
    return { width: 50, top, bottom: top + 30 } as DOMRect;
  });
  const { rerender } = render(<Bar items={2} />);
  const tight = () => screen.getByRole("toolbar").dataset.tight;
  expect(tight()).toBe("0");
  rerender(<Bar items={4} />);
  expect(tight()).toBe("2");
  // More than any step can hold: the last step, over two lines.
  rerender(<Bar items={9} />);
  expect(tight()).toBe("3");
  rerender(<Bar items={3} />);
  expect(tight()).toBe("1");
});
