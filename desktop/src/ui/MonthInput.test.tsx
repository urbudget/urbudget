import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { MonthInput, parseMonth, shiftMonth } from "./MonthInput";

// Request 58: the Mac's window has no month input, so the old <input type=month> was text there,
// and saving each keystroke rewrote it under the cursor. These fields are text everywhere.

afterEach(cleanup);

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
    expect(input.value).toBe("December 2026");
    typeInto(input, "2027-01");
    expect(spy).toHaveBeenLastCalledWith("2027-01");
    // Nothing partial was saved on the way ("2027-0" isn't a month).
    expect(spy.mock.calls.flat().every((m) => /^\d{4}-\d{2}$/.test(m))).toBe(true);
    expect(screen.getByTestId("saved").textContent).toBe("2027-01");
    fireEvent.blur(input);
    expect(input.value).toBe("January 2027");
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
    expect(input.getAttribute("aria-invalid")).toBe("true");
    expect(input.validity.customError).toBe(true);
    fireEvent.blur(input);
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
    expect(input.value).toBe("December 2026");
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
    expect((screen.getByLabelText("Target start month") as HTMLInputElement).value).toBe("January 2027");
  });
});
