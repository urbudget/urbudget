import { afterEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { DateInput } from "./ui";
import { useState } from "react";
import { today } from "./types";
import { configureFormat, type DateFormat } from "./format";
import { DateRangePicker } from "./ui/DatePickers";

const dateFormat = (date: DateFormat) => configureFormat({ currency: "USD", dateFormat: date });
afterEach(() => {
  cleanup();
  dateFormat("iso");
});

/** A date field that keeps what it's given, as a form's state does. */
function Field({ start = "2026-12-19", required = false, spy = () => {} }: { start?: string; required?: boolean; spy?: (iso: string) => void }) {
  const [date, setDate] = useState(start);
  return (
    <>
      <DateInput
        required={required}
        value={date}
        onChange={(iso) => {
          spy(iso);
          setDate(iso);
        }}
      />
      <output data-testid="saved">{date}</output>
    </>
  );
}
/** Typed a key at a time, as a person types. */
function typeInto(input: HTMLInputElement, text: string) {
  fireEvent.focus(input);
  let typed = "";
  for (const ch of text) {
    typed += ch;
    fireEvent.change(input, { target: { value: typed } });
    expect(input.value).toBe(typed);
  }
}

it("today and t use the current day when an old transaction date is being edited", () => {
  const onChange = vi.fn();
  render(<DateInput value="2020-01-01" onChange={onChange} />);
  for (const text of ["today", "t"]) {
    fireEvent.change(screen.getByLabelText("Date"), { target: { value: text } });
    expect(onChange).toHaveBeenLastCalledWith(today());
  }
});

it("takes typed dates, steps with the arrow keys, and picks from the calendar", () => {
  const onChange = vi.fn();
  render(<DateInput value="2026-10-15" onChange={onChange} />);
  const input = screen.getByLabelText("Date") as HTMLInputElement;
  expect(input.value).toBe("2026-10-15");
  fireEvent.focus(input);
  fireEvent.change(input, { target: { value: "5 oct" } });
  expect(onChange).toHaveBeenLastCalledWith("2026-10-05");
  fireEvent.change(input, { target: { value: "not a date" } });
  // Held back from saving at once, and marked once the field is left.
  expect(input.checkValidity()).toBe(false);
  expect(input.getAttribute("aria-invalid")).toBeNull();
  fireEvent.blur(input);
  expect(input.getAttribute("aria-invalid")).toBe("true");
  expect(input.value).toBe("not a date");
  expect(input.checkValidity()).toBe(false);
  fireEvent.keyDown(input, { key: "ArrowUp" });
  expect(onChange).toHaveBeenLastCalledWith("2026-10-16");
  expect(input.checkValidity()).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Choose date" }));
  fireEvent.click(screen.getByRole("button", { name: "2026-10-20" }));
  expect(onChange).toHaveBeenLastCalledWith("2026-10-20");
  expect(screen.queryByRole("grid")).toBeNull();
});

it("keeps an invalid date visible and blocks the form until it is corrected", () => {
  const save = vi.fn();
  function Harness() {
    const [date, setDate] = useState("2026-10-15");
    return <form onSubmit={(e) => { e.preventDefault(); save(date); }}>
      <DateInput value={date} onChange={setDate} required />
      <button>Save</button>
    </form>;
  }
  render(<Harness />);
  const input = screen.getByLabelText("Date") as HTMLInputElement;
  fireEvent.focus(input);
  fireEvent.change(input, { target: { value: "2026-02-31" } });
  fireEvent.blur(input);
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(save).not.toHaveBeenCalled();
  expect(input.value).toBe("2026-02-31");
  expect(input.validationMessage).toBe("Enter a valid date.");
  fireEvent.focus(input);
  fireEvent.change(input, { target: { value: "20 Oct" } });
  fireEvent.blur(input);
  expect(input.value).toBe("2026-10-20");
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(save).toHaveBeenCalledWith("2026-10-20");
});

it("clears an optional date instead of restoring its previous value on blur", () => {
  const onChange = vi.fn();
  function Harness() {
    const [date, setDate] = useState("2026-10-15");
    return <DateInput value={date} onChange={(value) => { onChange(value); setDate(value); }} />;
  }
  render(<Harness />);
  const input = screen.getByLabelText("Date") as HTMLInputElement;
  fireEvent.focus(input);
  fireEvent.change(input, { target: { value: "" } });
  fireEvent.blur(input);
  expect(onChange).toHaveBeenLastCalledWith("");
  expect(input.value).toBe("");
  expect(input.checkValidity()).toBe(true);
});

it("saves no date on the way to a four-digit year, and none with a year of three or five digits", () => {
  // "1/15/202" saved 0202-01-15, shown as if it were fine; "20263" (typed after ↑) saved 20263-12-20.
  dateFormat("mdy");
  const spy = vi.fn();
  render(<Field spy={spy} />);
  const input = screen.getByLabelText("Date") as HTMLInputElement;
  typeInto(input, "1/15/202");
  expect(spy.mock.calls.map(([iso]) => iso)).toEqual(["2026-01-01", "2026-01-15", "2026-01-15"]);
  // Not marked while the year is typed, but not a date: the form can't save it.
  expect(input.getAttribute("aria-invalid")).toBeNull();
  expect(input.checkValidity()).toBe(false);
  fireEvent.blur(input);
  expect(input.getAttribute("aria-invalid")).toBe("true");
  expect(input.value).toBe("1/15/202");
  expect(screen.getByTestId("saved").textContent).toBe("2026-01-15");
  typeInto(input, "1/15/2027");
  expect(spy).toHaveBeenLastCalledWith("2027-01-15");
  expect(input.getAttribute("aria-invalid")).toBeNull();
  typeInto(input, "1/15/20271");
  expect(spy).toHaveBeenLastCalledWith("2027-01-15");
  expect(input.checkValidity()).toBe(false);
});

it("counts a year of 20 as 2020 only once the field is left or Enter is pressed", () => {
  dateFormat("dmy");
  const spy = vi.fn();
  render(<Field spy={spy} />);
  const input = screen.getByLabelText("Date") as HTMLInputElement;
  typeInto(input, "15/01/20");
  expect(spy).not.toHaveBeenCalledWith("2020-01-15");
  expect(input.checkValidity()).toBe(true);
  fireEvent.keyDown(input, { key: "Enter" });
  expect(spy).toHaveBeenLastCalledWith("2020-01-15");
  typeInto(input, "16/01/19");
  fireEvent.blur(input);
  expect(spy).toHaveBeenLastCalledWith("2019-01-16");
  expect(input.value).toBe("16/01/2019");
  // Two other digits are a year already.
  typeInto(input, "17/01/27");
  expect(spy).toHaveBeenLastCalledWith("2027-01-17");
});

it("selects the whole date when a click brings focus, so typing replaces it", () => {
  render(<Field />);
  const input = screen.getByLabelText("Date") as HTMLInputElement;
  fireEvent.mouseDown(input);
  input.focus();
  fireEvent.focus(input);
  input.setSelectionRange(5, 5); // where a Mac's release of the click puts the caret
  fireEvent.mouseUp(input);
  expect([input.selectionStart, input.selectionEnd]).toEqual([0, input.value.length]);
  // A second click in a field already being edited places the caret as usual.
  input.setSelectionRange(3, 3);
  fireEvent.mouseDown(input);
  fireEvent.mouseUp(input);
  expect([input.selectionStart, input.selectionEnd]).toEqual([3, 3]);
});

it("selects the date a key or the calendar put in, so typing replaces it", () => {
  render(<Field />);
  const input = screen.getByLabelText("Date") as HTMLInputElement;
  act(() => input.focus());
  fireEvent.keyDown(input, { key: "ArrowUp" });
  expect(input.value).toBe("2026-12-20");
  expect([input.selectionStart, input.selectionEnd]).toEqual([0, 10]);
  fireEvent.keyDown(input, { key: "PageUp" });
  expect(input.value).toBe("2027-01-20");
  expect([input.selectionStart, input.selectionEnd]).toEqual([0, 10]);
  fireEvent.click(screen.getByRole("button", { name: "Choose date" }));
  fireEvent.click(screen.getByRole("button", { name: "2027-01-23" }));
  expect(document.activeElement).toBe(input);
  expect(input.value).toBe("2027-01-23");
  expect([input.selectionStart, input.selectionEnd]).toEqual([0, 10]);
});

it("puts the date back on Escape when the text isn't one, and only then keeps the Escape", () => {
  const outer = vi.fn();
  render(
    <div onKeyDown={(e) => outer(e.key)}>
      <Field />
    </div>,
  );
  const input = screen.getByLabelText("Date") as HTMLInputElement;
  typeInto(input, "2026-12-1x");
  fireEvent.keyDown(input, { key: "Escape" });
  // The last date typed whole ("2026-12-1") was saved; that's what comes back.
  expect(input.value).toBe("2026-12-01");
  expect(input.validity.valid).toBe(true);
  expect(outer).not.toHaveBeenCalled();
  fireEvent.keyDown(input, { key: "Escape" });
  expect(outer).toHaveBeenCalledWith("Escape");
});

it("puts a required date back when it's emptied and left, saving no empty date", () => {
  const spy = vi.fn();
  render(<Field required spy={spy} />);
  const input = screen.getByLabelText("Date") as HTMLInputElement;
  fireEvent.focus(input);
  fireEvent.change(input, { target: { value: "" } });
  expect(input.checkValidity()).toBe(false);
  fireEvent.blur(input);
  expect(spy).not.toHaveBeenCalled();
  expect(input.value).toBe("2026-12-19");
  expect(input.validity.valid).toBe(true);
});

it("follows a change of date format while it shows a date", () => {
  const view = render(<Field />);
  const input = screen.getByLabelText("Date") as HTMLInputElement;
  expect(input.value).toBe("2026-12-19");
  dateFormat("dmmmy");
  view.rerender(<Field />);
  expect(input.value).toBe("19 Dec 2026");
});

it("gives a range of months month fields, not the browser's month box the Mac shows as text", () => {
  const onChange = vi.fn();
  render(<DateRangePicker granularity="month" value={{ preset: "custom", from: "2026-01", to: "2026-03" }} onChange={onChange} />);
  fireEvent.click(screen.getByRole("button", { name: /Date range/ }));
  const from = screen.getByRole("textbox", { name: "From" }) as HTMLInputElement;
  expect([from.type, from.value]).toEqual(["text", "2026-01"]);
  typeInto(from, "2025-11");
  fireEvent.click(screen.getByRole("button", { name: "Apply" }));
  expect(onChange).toHaveBeenCalledWith({ preset: "custom", from: "2025-11", to: "2026-03" });
});
