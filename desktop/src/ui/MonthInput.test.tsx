import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useState } from "react";
import { MonthInput, parseMonth, shiftMonth } from "./MonthInput";
import { configureFormat, type DateFormat } from "../format";
import { setPref } from "../prefs";
import { RateChanges } from "../LoanDetails";

// Request 58: the Mac's window has no month input, so the old <input type=month> was text there,
// and saving each keystroke rewrote it under the cursor. These fields are text everywhere.
// Request 65: they write and read months in the budget's date format, as date fields do.

const dateFormat = (date: DateFormat) => configureFormat({ currency: "USD", dateFormat: date });
afterEach(() => {
  cleanup();
  dateFormat("iso");
  setPref("language", "en");
});

describe("parseMonth", () => {
  it("reads the forms people type", () => {
    expect(parseMonth("2027-01", "2026-12")).toBe("2027-01");
    expect(parseMonth("2026-11", "2026-12")).toBe("2026-11");
    expect(parseMonth("2027/1", "2026-12")).toBe("2027-01");
    expect(parseMonth("2027.10", "2026-12")).toBe("2027-10");
    expect(parseMonth("1/2027", "2026-12")).toBe("2027-01");
    expect(parseMonth("01-27", "2026-12")).toBe("2027-01");
    expect(parseMonth("Jan 2027", "2026-12")).toBe("2027-01");
    expect(parseMonth("january, 2027", "2026-12")).toBe("2027-01");
    expect(parseMonth("Sept. 2027", "2026-12")).toBe("2027-09");
    expect(parseMonth("2027 march", "2026-12")).toBe("2027-03");
    expect(parseMonth("june", "2026-12")).toBe("2026-06");
    expect(parseMonth("2027年1月", "2026-12")).toBe("2027-01");
    expect(parseMonth("2027년 1월", "2026-12")).toBe("2027-01");
    expect(parseMonth("  ⁨2027-01⁩ ", "2026-12")).toBe("2027-01");
  });

  it("refuses what isn't a whole month", () => {
    for (const text of ["", "2027", "2027-", "2027-0", "2027-13", "13/2027", "ju", "Jan 202", "hello", "0/2027"]) {
      expect(parseMonth(text, "2026-12")).toBeNull();
    }
  });

  it("reads what the field shows", () => {
    expect(parseMonth("January 2027", "2026-12")).toBe("2027-01");
    expect(parseMonth("December 2026", "2027-01")).toBe("2026-12");
    expect(parseMonth("01/2027", "2026-12", "dmy")).toBe("2027-01");
    expect(parseMonth("Jan 2027", "2026-12", "dmmmy")).toBe("2027-01");
  });

  it("takes the month of a whole date written in the budget's date format", () => {
    expect(parseMonth("2027-01-15", "2026-12", "iso")).toBe("2027-01");
    expect(parseMonth("15/01/2027", "2026-12", "dmy")).toBe("2027-01");
    expect(parseMonth("01/15/2027", "2026-12", "mdy")).toBe("2027-01");
    expect(parseMonth("15.01.27", "2026-12", "dmy")).toBe("2027-01");
    expect(parseMonth("15 Jan 2027", "2026-12", "dmmmy")).toBe("2027-01");
    expect(parseMonth("Jan 15, 2027", "2026-12", "dmmmy")).toBe("2027-01");
    // Not part of a date, nor one whose year is still being typed.
    for (const text of ["15/10", "1/2", "15/01/2", "15/01/202", "31/02/2027", "15 Jan 2"]) {
      expect(parseMonth(text, "2026-12", "dmy")).toBeNull();
    }
    // A day before a month named in the app's language.
    setPref("language", "fr");
    expect(parseMonth("15 février 2027", "2026-12", "dmmmy")).toBe("2027-02");
  });
});

describe("shiftMonth", () => {
  it("crosses years both ways", () => {
    expect(shiftMonth("2026-12", 1)).toBe("2027-01");
    expect(shiftMonth("2027-01", -1)).toBe("2026-12");
    expect(shiftMonth("2026-12", 12)).toBe("2027-12");
    expect(shiftMonth("2026-03", -15)).toBe("2024-12");
  });
});

function Harness({ start = "2026-12", required = false, spy }: { start?: string; required?: boolean; spy: (m: string) => void }) {
  const [value, setValue] = useState(start);
  return (
    <>
      <MonthInput
        label="Target start month"
        required={required}
        value={value}
        onChange={(m) => {
          spy(m);
          setValue(m);
        }}
      />
      <output data-testid="saved">{value}</output>
    </>
  );
}

/** Types `text` one character at a time, as a person does, after selecting what's there. */
function typeInto(input: HTMLInputElement, text: string) {
  fireEvent.focus(input);
  let typed = "";
  for (const ch of text) {
    typed += ch;
    fireEvent.change(input, { target: { value: typed } });
    // The field keeps exactly what was typed: never rewritten under the cursor.
    expect(input.value).toBe(typed);
  }
}

describe("MonthInput", () => {
  it("takes a typed future month without rewriting the text as it's typed", () => {
    const spy = vi.fn();
    render(<Harness spy={spy} required />);
    const input = screen.getByLabelText("Target start month") as HTMLInputElement;
    expect(input.value).toBe("2026-12");
    typeInto(input, "2027-1");
    expect(spy).toHaveBeenLastCalledWith("2027-01");
    // Nothing partial was saved on the way ("2027-0" isn't a month).
    expect(spy.mock.calls.flat().every((m) => /^\d{4}-\d{2}$/.test(m))).toBe(true);
    expect(screen.getByTestId("saved").textContent).toBe("2027-01");
    fireEvent.blur(input);
    expect(input.value).toBe("2027-01");
  });

  it("keeps a drag selection and accepts a replacement value after an invalid edit", () => {
    const field = (value: string) => <MonthInput label="Month" value={value} onChange={vi.fn()} />;
    const view = render(field("2026-12"));
    const input = screen.getByLabelText("Month") as HTMLInputElement;
    fireEvent.mouseDown(input);
    fireEvent.focus(input);
    input.setSelectionRange(2, 5);
    fireEvent.mouseUp(input);
    expect([input.selectionStart, input.selectionEnd]).toEqual([2, 5]);
    fireEvent.change(input, { target: { value: "nope" } });
    fireEvent.blur(input);
    view.rerender(field("2027-01"));
    expect(input.value).toBe("2027-01");
    expect(input.validity.valid).toBe(true);
  });

  it("selects the whole month when a click brings focus, so typing replaces it", () => {
    // With real keys on a Mac, the click's release dropped focus's selection for a caret where it
    // landed: "2027" typed into "December 2026" made "December 20202726".
    const spy = vi.fn();
    render(<Harness spy={spy} required />);
    const input = screen.getByLabelText("Target start month") as HTMLInputElement;
    fireEvent.mouseDown(input);
    input.focus();
    fireEvent.focus(input);
    input.setSelectionRange(11, 11); // where the release would put the caret
    fireEvent.mouseUp(input);
    expect([input.selectionStart, input.selectionEnd]).toEqual([0, input.value.length]);
    // A second click in a field already being edited places the caret as usual.
    input.setSelectionRange(3, 3);
    fireEvent.mouseDown(input);
    fireEvent.mouseUp(input);
    expect([input.selectionStart, input.selectionEnd]).toEqual([3, 3]);
  });

  it("saves no 2020 on the way to a four-digit year, and a two-digit year once it's done", () => {
    dateFormat("dmy");
    const spy = vi.fn();
    render(<Harness spy={spy} required />);
    const input = screen.getByLabelText("Target start month") as HTMLInputElement;
    typeInto(input, "01/2027");
    // "01/20" and "01/202" were never months to save.
    expect(spy.mock.calls.flat()).toEqual(["2027-01"]);
    expect(input.getAttribute("aria-invalid")).toBeNull();
    // "01/20" left as it is means January 2020, once the field is left.
    spy.mockClear();
    typeInto(input, "01/20");
    expect(spy).not.toHaveBeenCalled();
    expect(input.getAttribute("aria-invalid")).toBeNull();
    fireEvent.blur(input);
    expect(spy).toHaveBeenLastCalledWith("2020-01");
    expect(input.value).toBe("01/2020");
    // Enter counts it too, before a form takes it.
    spy.mockClear();
    fireEvent.focus(input);
    typeInto(input, "03/19");
    fireEvent.keyDown(input, { key: "Enter" });
    expect(spy).toHaveBeenLastCalledWith("2019-03");
  });

  it("marks no year still being typed, but a month field left with one", () => {
    // "01/202" on the way to "01/2027" was marked as it was typed.
    const spy = vi.fn();
    render(<Harness spy={spy} required />);
    const input = screen.getByLabelText("Target start month") as HTMLInputElement;
    for (const typed of ["01/2", "01/202", "Jan 2", "janv. 202"]) {
      typeInto(input, typed);
      expect([typed, input.getAttribute("aria-invalid"), input.checkValidity()]).toEqual([typed, null, false]);
    }
    fireEvent.blur(input);
    expect(input.getAttribute("aria-invalid")).toBe("true");
    expect(input.value).toBe("janv. 202");
    // A month's name alone is that month this year, as before; no year being typed was saved.
    expect(new Set(spy.mock.calls.map(([m]) => m))).toEqual(new Set(["2026-01"]));
  });
  it("takes a past month too", () => {
    const spy = vi.fn();
    render(<Harness spy={spy} required />);
    typeInto(screen.getByLabelText("Target start month") as HTMLInputElement, "2026-11");
    expect(screen.getByTestId("saved").textContent).toBe("2026-11");
  });

  it("marks text that isn't a month, keeps it to correct, and saves nothing", () => {
    const spy = vi.fn();
    render(<Harness spy={spy} required />);
    const input = screen.getByLabelText("Target start month") as HTMLInputElement;
    // Never a whole month on the way ("2027-1" would be January, and count).
    typeInto(input, "13/2027");
    expect(input.validity.customError).toBe(true);
    expect(input.getAttribute("aria-invalid")).toBeNull();
    fireEvent.blur(input);
    expect(input.getAttribute("aria-invalid")).toBe("true");
    expect(input.value).toBe("13/2027");
    expect(screen.getByTestId("saved").textContent).toBe("2026-12");
  });

  it("puts the month back when a required field is emptied", () => {
    const spy = vi.fn();
    render(<Harness spy={spy} required />);
    const input = screen.getByLabelText("Target start month") as HTMLInputElement;
    fireEvent.focus(input);
    fireEvent.change(input, { target: { value: "" } });
    expect(spy).not.toHaveBeenCalled();
    fireEvent.blur(input);
    expect(input.value).toBe("2026-12");
    expect(input.getAttribute("aria-invalid")).toBeNull();
  });

  it("empties a field that isn't required", () => {
    const spy = vi.fn();
    render(<Harness spy={spy} />);
    const input = screen.getByLabelText("Target start month") as HTMLInputElement;
    fireEvent.focus(input);
    fireEvent.change(input, { target: { value: "" } });
    expect(spy).toHaveBeenLastCalledWith("");
  });

  it("steps a month with the arrows and a year with Page Up and Down", () => {
    const spy = vi.fn();
    render(<Harness spy={spy} required />);
    const input = screen.getByLabelText("Target start month");
    fireEvent.keyDown(input, { key: "ArrowUp" });
    expect(screen.getByTestId("saved").textContent).toBe("2027-01");
    fireEvent.keyDown(input, { key: "ArrowDown" });
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(screen.getByTestId("saved").textContent).toBe("2026-11");
    fireEvent.keyDown(input, { key: "PageUp" });
    expect(screen.getByTestId("saved").textContent).toBe("2027-11");
  });

  it("picks a month from the calendar's year of months", () => {
    const spy = vi.fn();
    render(<Harness spy={spy} required />);
    fireEvent.click(screen.getByRole("button", { name: "Choose target start month" }));
    fireEvent.click(screen.getByRole("button", { name: "Next year" }));
    fireEvent.click(screen.getByRole("button", { name: "Jan" }));
    expect(screen.getByTestId("saved").textContent).toBe("2027-01");
    expect((screen.getByLabelText("Target start month") as HTMLInputElement).value).toBe("2027-01");
  });

  it("writes the month in the budget's date format, with its placeholder, in every language", () => {
    const cases: [DateFormat, string, string][] = [
      ["iso", "2026-12", "YYYY-MM"],
      ["dmy", "12/2026", "MM/YYYY"],
      ["mdy", "12/2026", "MM/YYYY"],
      ["dmmmy", "Dec 2026", "Mon YYYY"],
    ];
    for (const [format, shown, placeholder] of cases) {
      dateFormat(format);
      render(<Harness spy={vi.fn()} />);
      const input = screen.getByLabelText("Target start month") as HTMLInputElement;
      expect([input.value, input.placeholder]).toEqual([shown, placeholder]);
      cleanup();
    }
    // Right to left too, without the marks that keep it left to right on the page.
    setPref("language", "ar");
    dateFormat("dmmmy");
    render(<Harness spy={vi.fn()} />);
    expect((screen.getByLabelText("Target start month") as HTMLInputElement).value).toBe("Dec 2026");
  });

  it("takes a whole date typed in the budget's format, and shows its month once left", () => {
    dateFormat("dmy");
    const spy = vi.fn();
    render(<Harness spy={spy} required />);
    const input = screen.getByLabelText("Target start month") as HTMLInputElement;
    typeInto(input, "15/03/2027");
    expect(spy).toHaveBeenLastCalledWith("2027-03");
    // "15/03/2" on the way was never March 2002.
    expect(spy.mock.calls.flat()).not.toContain("2002-03");
    fireEvent.blur(input);
    expect(input.value).toBe("03/2027");
  });

  it("follows a change of date format while it shows a month", () => {
    const view = render(<Harness spy={vi.fn()} />);
    const input = screen.getByLabelText("Target start month") as HTMLInputElement;
    expect(input.value).toBe("2026-12");
    dateFormat("dmmmy");
    view.rerender(<Harness spy={vi.fn()} />);
    expect(input.value).toBe("Dec 2026");
  });

  it("selects the month a key or the year of months put in, so typing replaces it", async () => {
    // The new text left the caret at its end: "2027" typed after ↑ made "2027-012027".
    render(<Harness spy={vi.fn()} required />);
    const input = screen.getByLabelText("Target start month") as HTMLInputElement;
    input.focus();
    input.setSelectionRange(7, 7);
    fireEvent.keyDown(input, { key: "ArrowUp" });
    expect(input.value).toBe("2027-01");
    expect([input.selectionStart, input.selectionEnd]).toEqual([0, 7]);
    fireEvent.keyDown(input, { key: "PageDown" });
    expect([input.selectionStart, input.selectionEnd]).toEqual([0, 7]);
    fireEvent.click(screen.getByRole("button", { name: "Choose target start month" }));
    await waitFor(() => expect(document.activeElement?.textContent).toBe("Jan"));
    fireEvent.click(screen.getByRole("button", { name: "Mar" }));
    expect(input.value).toBe("2026-03");
    expect(document.activeElement).toBe(input);
    expect([input.selectionStart, input.selectionEnd]).toEqual([0, 7]);
  });

  it("puts the month back on Escape when the text isn't one, and only then keeps the Escape", () => {
    const outer = vi.fn();
    render(
      <div onKeyDown={(e) => outer(e.key)}>
        <Harness spy={vi.fn()} required />
      </div>,
    );
    const input = screen.getByLabelText("Target start month") as HTMLInputElement;
    typeInto(input, "2027-1x");
    expect(input.validity.customError).toBe(true);
    fireEvent.keyDown(input, { key: "Escape" });
    // The last month typed whole ("2027-1") was saved; that's what comes back.
    expect(input.value).toBe("2027-01");
    expect(input.getAttribute("aria-invalid")).toBeNull();
    expect(input.validity.valid).toBe(true);
    expect(outer).not.toHaveBeenCalled();
    // A month already: Escape goes on to close what the field is in.
    fireEvent.keyDown(input, { key: "Escape" });
    expect(outer).toHaveBeenCalledWith("Escape");
  });

  it("moves through the year of months with the arrow keys, into the next and last years", async () => {
    render(<Harness spy={vi.fn()} required />);
    const input = screen.getByLabelText("Target start month");
    fireEvent.keyDown(input, { key: "ArrowDown", altKey: true });
    await waitFor(() => expect(document.activeElement?.textContent).toBe("Dec"));
    const key = (k: string) => fireEvent.keyDown(document.activeElement!, { key: k });
    key("ArrowUp");
    expect(document.activeElement?.textContent).toBe("Sep");
    key("ArrowDown");
    key("ArrowRight");
    await waitFor(() => expect(document.activeElement?.textContent).toBe("Jan"));
    expect(screen.getByRole("dialog").querySelector("strong")?.textContent).toBe("2027");
    key("ArrowLeft");
    await waitFor(() => expect(document.activeElement?.textContent).toBe("Dec"));
    expect(screen.getByRole("dialog").querySelector("strong")?.textContent).toBe("2026");
    fireEvent.click(document.activeElement!);
    expect(screen.getByTestId("saved").textContent).toBe("2026-12");
  });

  it("focuses this month in the year of months when the field is empty, not the year's arrow", async () => {
    render(<Harness spy={vi.fn()} start="" />);
    fireEvent.click(screen.getByRole("button", { name: "Choose target start month" }));
    const now = new Date();
    const short = new Date(now.getFullYear(), now.getMonth(), 1).toLocaleString("en", { month: "short" });
    await waitFor(() => expect(document.activeElement?.textContent).toBe(short));
  });

  it("moves the other way right to left", async () => {
    setPref("language", "ar");
    render(<Harness spy={vi.fn()} required />);
    fireEvent.keyDown(screen.getByLabelText("Target start month"), { key: "ArrowDown", altKey: true });
    const months = () => [...screen.getByRole("dialog").querySelectorAll(".month-grid-body button")];
    await waitFor(() => expect(document.activeElement).toBe(months()[11]));
    fireEvent.keyDown(document.activeElement!, { key: "ArrowRight" });
    expect(document.activeElement).toBe(months()[10]);
  });
});

describe("a loan's rate changes", () => {
  it("adds none while the month field's text isn't a month", () => {
    // `month` stayed at the last whole month typed, so the rate was dated from a month that
    // wasn't the one shown.
    const onChange = vi.fn();
    render(<RateChanges value={[]} onChange={onChange} />);
    const month = screen.getByLabelText("Rate change month") as HTMLInputElement;
    typeInto(month, "2028-1");
    typeInto(month, "2028-1x");
    fireEvent.change(screen.getByLabelText("New annual rate"), { target: { value: "5" } });
    fireEvent.click(screen.getByRole("button", { name: "Add rate change" }));
    expect(onChange).not.toHaveBeenCalled();
    expect(screen.getByRole("alert").textContent).toBe("Enter a valid month.");
    act(() => month.focus());
    fireEvent.keyDown(month, { key: "Escape" });
    fireEvent.click(screen.getByRole("button", { name: "Add rate change" }));
    expect(onChange).toHaveBeenCalledWith([{ month: "2028-01", annualRateMilliPercent: expect.any(Number) }]);
  });

  it("goes on to the rate on Enter in the month, not to the loan's form", () => {
    const submit = vi.fn((e: Event) => e.preventDefault());
    render(<form onSubmit={(e) => submit(e.nativeEvent)}><RateChanges value={[]} onChange={vi.fn()} /></form>);
    const month = screen.getByLabelText("Rate change month") as HTMLInputElement;
    typeInto(month, "2028-03");
    const enter = fireEvent.keyDown(month, { key: "Enter" });
    expect(enter).toBe(false);
    expect(document.activeElement).toBe(screen.getByLabelText("New annual rate"));
    expect(submit).not.toHaveBeenCalled();
  });
});
