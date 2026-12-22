// Hide amounts in the app (F16, Request 54): the policy, its components and its reveals.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useState } from "react";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke, isTauri: () => false }));

import { configureFormat, exactMoney, money, plusMoney, tone } from "./format";
import { compactMoney, compactMoneyBy } from "./charts/scale";
import { ColumnChart, Donut, LinesChart } from "./charts/Charts";
import { MASK, amountsHidden, confirmRealValues, remaskForBudget, resetPrivacyForTests, setAmountsHidden } from "./privacy";
import { Amount, HideAmountsButton, Masked, MaskedBlock, PrivateAmountInput, RevealButton, RevealScope, useHidAmountsNotice, useMoney, useReveal } from "./ui/privacy";
import { ToastProvider } from "./ui";
import { PrivacyPrompt } from "./PrivacyPrompt";
import { PrivacySettings } from "./PrivacySettings";
import { ProposalCard, type CardHandlers } from "./assistant/ProposalCard";
import type { Proposal } from "./assistant/api";
import { demoBudget } from "./demo.fixture";

const hide = (on: boolean) => act(() => setAmountsHidden(on));

beforeEach(() => {
  localStorage.clear();
  resetPrivacyForTests();
  configureFormat({ currency: "USD" });
});
afterEach(() => {
  cleanup();
  act(() => setAmountsHidden(false));
  localStorage.clear();
  resetPrivacyForTests();
  configureFormat({ currency: "SAR" });
});

describe("the policy", () => {
  it("is off until chosen, and kept on this computer only", () => {
    expect(amountsHidden()).toBe(false);
    setAmountsHidden(true);
    expect(amountsHidden()).toBe(true);
    expect(JSON.parse(localStorage.getItem("lb:prefs")!).hideAmounts).toBe(true);
    // A window that opens later reads it before its first frame.
    resetPrivacyForTests();
    expect(amountsHidden()).toBe(true);
  });

  it("writes one constant mask for every figure, length and sign; exact text is unchanged", () => {
    const values = [0, 5, -5, 123456, -98765432, 1_000_000_000_00];
    const shown = values.map((v) => money(v));
    setAmountsHidden(true);
    for (const v of values) {
      expect(money(v)).toBe(MASK);
      expect(money(v, { currency: "EUR", symbol: false })).toBe(MASK);
      expect(compactMoney(v)).toBe(MASK);
      expect(compactMoneyBy(2000)(v)).toBe(MASK);
      expect(plusMoney(v)).toBe(MASK);
    }
    // What's kept, searched, sent or edited: the figure as it was.
    expect(values.map((v) => exactMoney(v))).toEqual(shown);
    expect(money(123456, { exact: true })).toBe("$1,234.56");
  });

  // The mask hides figures, not status: a red ••• stays red (the owner's decision of 18 Dec).
  it("keeps an amount's status colour while the figure is hidden", () => {
    expect([-5, 0, 5].map(tone)).toEqual(["negative", "zero", "positive"]);
    setAmountsHidden(true);
    expect([-5, 0, 5].map(tone)).toEqual(["negative", "zero", "positive"]);
  });

  it("changes no budget, saves nothing and sends nothing when toggled", () => {
    render(<PrivacySettings />);
    const toggle = screen.getByRole("switch", { name: /Hide amounts in the app/ });
    fireEvent.click(toggle);
    expect(amountsHidden()).toBe(true);
    fireEvent.click(toggle);
    expect(amountsHidden()).toBe(false);
    // No engine call: no edit, no save, no upload.
    expect(invoke).not.toHaveBeenCalled();
    expect(Object.keys(localStorage)).toEqual(["lb:prefs"]);
  });
});

describe("hiding them (Request 64)", () => {
  function Window() {
    useHidAmountsNotice();
    return (
      <>
        <HideAmountsButton />
        <PrivacySettings />
      </>
    );
  }
  const notice = () => screen.queryByText("Amounts are hidden on this device.");

  it("says so with a button that shows them again, from the header and from Settings, and says nothing once they show", () => {
    render(<ToastProvider><Window /></ToastProvider>);
    // The header's eye.
    fireEvent.click(screen.getByRole("button", { name: "Hide amounts" }));
    expect(amountsHidden()).toBe(true);
    expect(notice()?.closest(".toast")?.getAttribute("role")).toBe("status");
    fireEvent.click(screen.getByRole("button", { name: "Show amounts" }));
    expect(amountsHidden()).toBe(false);
    expect(notice()).toBeNull();
    expect(document.querySelectorAll(".toast")).toHaveLength(0);

    // Settings' switch; then shown again some other way: the bubble saying they're hidden goes,
    // and none says they show.
    fireEvent.click(screen.getByRole("switch", { name: /Hide amounts in the app/ }));
    expect(notice()).not.toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Hide amounts" }));
    expect(amountsHidden()).toBe(false);
    expect(document.querySelectorAll(".toast")).toHaveLength(0);
  });

  it("says nothing when they were already hidden, or another window hid them", () => {
    render(<ToastProvider><Window /></ToastProvider>);
    // Another window of the app changed the stored setting.
    act(() => {
      localStorage.setItem("lb:prefs", JSON.stringify({ hideAmounts: true }));
      window.dispatchEvent(new StorageEvent("storage"));
    });
    expect(amountsHidden()).toBe(true);
    // Set again while already hidden.
    hide(true);
    expect(document.querySelectorAll(".toast")).toHaveLength(0);
  });
});

describe("what's on screen", () => {
  it("gives the mask an accessible name and no figure anywhere: text, label or title", () => {
    hide(true);
    render(
      <>
        <Amount value={123456} className="amount" />
        <span title={money(98765)} aria-label={`Groceries, available ${money(98765)}`}>
          {money(98765)}
        </span>
      </>,
    );
    expect(screen.getByText("Amount hidden").className).toBe("sr-only");
    const html = document.body.innerHTML;
    expect(html).not.toMatch(/1,234|987/);
    expect(screen.getByTitle(MASK).getAttribute("aria-label")).toBe(`Groceries, available ${MASK}`);
  });

  it("follows the setting without being opened again", () => {
    render(<Amount value={4200} />);
    expect(screen.getByText("$42.00")).toBeTruthy();
    hide(true);
    expect(screen.queryByText("$42.00")).toBeNull();
    expect(screen.getByText("Amount hidden")).toBeTruthy();
    hide(false);
    expect(screen.getByText("$42.00")).toBeTruthy();
  });

  it("keeps a chart of amounts off the page, its description included", () => {
    hide(true);
    render(
      <>
        <ColumnChart months={["2026-10", "2026-11"]} series={[{ key: "s", label: "Spent", color: "red", values: [123456, 65432] }]} label="Spending by month" format={(v) => money(v)} />
        <LinesChart keys={["2026-10", "2026-11"]} series={[{ key: "b", label: "Balance", color: "blue", values: [123456, 65432] }]} label="Net worth" format={(v) => money(v)} />
        <Donut slices={[{ key: "a", label: "Rent", value: 123456, color: "red" }, { key: "b", label: "Food", value: 65432, color: "blue" }]} label="Spending by category" format={(v) => money(v)} center={{ value: money(188888), label: "Spent" }} />
      </>,
    );
    expect(screen.getAllByRole("img", { name: "Chart hidden while amounts are hidden" })).toHaveLength(2);
    expect(document.body.innerHTML).not.toMatch(/1,234|654|1,888/);
    // A rate isn't an amount: its chart stays.
    cleanup();
    render(<LinesChart keys={["2026-10"]} series={[{ key: "r", label: "Rate", color: "blue", values: [0.05] }]} label="Return" format={(v) => `${v}`} axisFormat={(v) => `${v}%`} />);
    expect(screen.queryByRole("img", { name: "Chart hidden while amounts are hidden" })).toBeNull();
  });

  it("keeps text the engine wrote off the page whole, never filtered", () => {
    hide(true);
    render(
      <>
        <Masked label="Change hidden">12.34 SAR: Groceries → Rent</Masked>
        <MaskedBlock label="Reply hidden">
          <p>You spent 4,070.00 on groceries.</p>
        </MaskedBlock>
      </>,
    );
    expect(document.body.textContent).not.toContain("12.34");
    expect(document.body.textContent).not.toContain("4,070");
    expect(screen.getByText("Change hidden").className).toBe("sr-only");
    fireEvent.click(screen.getByRole("button", { name: "Show" }));
    expect(screen.getByText("You spent 4,070.00 on groceries.")).toBeTruthy();
    // Only that block: the other stays hidden.
    expect(document.body.textContent).not.toContain("12.34");
  });
});

/** A review: its own eye, with rows inside that format through `useMoney`. */
function Review({ cents }: { cents: number }) {
  const reveal = useReveal();
  return (
    <section aria-label="Review">
      <RevealButton revealed={reveal.revealed} onToggle={reveal.toggle} label="Show amounts" />
      <RevealScope revealed={reveal.revealed}>
        <Row cents={cents} />
      </RevealScope>
    </section>
  );
}
function Row({ cents }: { cents: number }) {
  const money = useMoney();
  return <span data-testid="row">{money(cents)}</span>;
}

describe("a reveal", () => {
  it("shows only its own review, and every way of leaving ends it", async () => {
    hide(true);
    render(
      <>
        <Review cents={123456} />
        <span data-testid="outside">{money(123456)}</span>
      </>,
    );
    const eye = screen.getByRole("button", { name: "Show amounts" });
    expect(eye.getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(eye);
    expect(screen.getByTestId("row").textContent).toBe("$1,234.56");
    expect(eye.getAttribute("aria-pressed")).toBe("true");
    // Never a global unlock.
    expect(screen.getByTestId("outside").textContent).toBe(MASK);
    // The window goes to the background.
    act(() => {
      window.dispatchEvent(new Event("blur"));
    });
    expect(screen.getByTestId("row").textContent).toBe(MASK);
    // Another budget opens.
    fireEvent.click(eye);
    expect(screen.getByTestId("row").textContent).toBe("$1,234.56");
    remaskForBudget("one");
    // (Said in the same render it opens, and told to the page just after.)
    await act(async () => remaskForBudget("two"));
    expect(screen.getByTestId("row").textContent).toBe(MASK);
    // The setting changes.
    fireEvent.click(eye);
    hide(false);
    hide(true);
    expect(screen.getByTestId("row").textContent).toBe(MASK);
  });

  it("isn't offered while amounts show", () => {
    render(<Review cents={500} />);
    expect(screen.queryByRole("button", { name: "Show amounts" })).toBeNull();
    expect(screen.getByTestId("row").textContent).toBe("$5.00");
  });
});

/** A field as an editor has one: its text in state, saved on blur. */
function Field({ start, onSave = () => {} }: { start: string; onSave?: (text: string) => void }) {
  const [text, setText] = useState(start);
  return (
    <>
      <PrivateAmountInput aria-label="Amount" value={text} onChange={(e) => setText(e.target.value)} onBlur={() => onSave(text)} remaskOnBlur />
      <button>Elsewhere</button>
    </>
  );
}

describe("an amount field", () => {
  it("needs a deliberate reveal before it can be edited; focus alone shows nothing", () => {
    hide(true);
    const saved = vi.fn();
    render(<Field start="1234.56" onSave={saved} />);
    const masked = screen.getByRole("textbox", { name: "Amount, amount hidden" }) as HTMLInputElement;
    expect(masked.value).toBe(MASK);
    expect(masked.readOnly).toBe(true);
    masked.focus();
    expect(document.body.innerHTML).not.toContain("1234.56");
    fireEvent.keyDown(masked, { key: "Enter" });
    const field = screen.getByRole("textbox", { name: "Amount" }) as HTMLInputElement;
    expect(field.value).toBe("1234.56");
    expect(document.activeElement).toBe(field);
    fireEvent.change(field, { target: { value: "99" } });
    // Leaving it saves as before, then hides it again.
    fireEvent.blur(field);
    expect(saved).toHaveBeenCalledWith("99");
    expect((screen.getByRole("textbox", { name: "Amount, amount hidden" }) as HTMLInputElement).value).toBe(MASK);
  });

  it("keeps where focus goes while masked: autoFocus, data-autofocus and a ref", () => {
    hide(true);
    const ref = { current: null as HTMLInputElement | null };
    render(<PrivateAmountInput aria-label="Amount" value="1234.56" onChange={() => {}} autoFocus data-autofocus ref={ref} />);
    const masked = screen.getByRole("textbox", { name: "Amount, amount hidden" }) as HTMLInputElement;
    expect(document.activeElement).toBe(masked);
    expect(masked.hasAttribute("data-autofocus")).toBe(true);
    expect(ref.current).toBe(masked);
    expect(masked.value).toBe(MASK);
  });

  it("leaves what someone is typing in view", () => {
    hide(true);
    render(<Field start="" />);
    const field = screen.getByRole("textbox", { name: "Amount" }) as HTMLInputElement;
    fireEvent.change(field, { target: { value: "42" } });
    expect((screen.getByRole("textbox", { name: "Amount" }) as HTMLInputElement).value).toBe("42");
  });
});

describe("real figures leaving the app", () => {
  it("asks before an export or a copy while hidden, and changes nothing in what leaves", async () => {
    expect(await confirmRealValues("export")).toBe(true);
    hide(true);
    expect(await confirmRealValues("export")).toBe(false);
    render(<PrivacyPrompt />);
    let answer = confirmRealValues("copy");
    expect(await screen.findByRole("dialog", { name: "Copy real amounts?" })).toBeTruthy();
    // Cancel has focus, so Enter doesn't send the real figures out (A6-F28).
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole("button", { name: "Cancel" })));
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(await answer).toBe(false);
    answer = confirmRealValues("export");
    expect(await screen.findByRole("dialog", { name: "Export real amounts?" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Export" }));
    expect(await answer).toBe(true);
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("an assistant's card", () => {
  const card: Proposal = {
    id: "p1",
    title: "Move 240.00 to Dining out",
    kind: "budget",
    status: "proposed",
    made: false,
    actions: ["apply", "discard"],
    rows: 0,
    sheets: 0,
    card: {
      kicker: "Proposal · Budget",
      rows: [{ label: "Dining out", amount: 24000, before: -24000, after: 0 }],
      stats: [{ label: "Left", text: "915.00 left to assign" }],
      more: 0,
      highlight: { categories: [], transactions: [] },
    },
  };
  const on = { apply: vi.fn(), discard: vi.fn() } as unknown as CardHandlers;

  it("is kept off the page, title and all, until its eye shows it to review and apply", () => {
    hide(true);
    render(<ProposalCard proposal={card} budget={demoBudget()} canUndo on={on} />);
    expect(document.body.textContent).not.toMatch(/240|915/);
    expect(screen.queryByRole("button", { name: "Apply" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Show card" }));
    expect(screen.getByText("Move 240.00 to Dining out")).toBeTruthy();
    expect(document.body.textContent).toContain("+$240.00");
    expect(screen.getByRole("button", { name: "Apply" })).toBeTruthy();
  });
});
