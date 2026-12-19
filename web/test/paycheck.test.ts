import { describe, expect, it } from "vitest";
// @ts-expect-error The static site's JavaScript modules have no type declarations.
import { hundredths, remaining } from "../public/assets/paycheck.js";

describe("paycheck planner", () => {
  it("allocates to the last cent with either keyboard", () => {
    expect(remaining(["0.30", "0.10", "٠٫٢٠"])).toBe(0);
    expect(remaining(["8", "10,50", ""])).toBe(-250);
    expect(remaining(["۱۰۰", ".50"])).toBe(9950);
  });
  it("rejects negative, grouped, oversized or ambiguous entries", () => {
    for (const text of ["1e6", "-1", "1,200", "1,1.2", "1٫234", "10000000000", "NaN", "."]) {
      expect(hundredths(text)).toBeNull();
      expect(remaining(["500", text])).toBeNull();
    }
  });
  it("matches both worked examples", () => {
    expect(remaining(["1800", "800", "200", "280", "120", "250", "50"])).toBe(10000);
    expect(remaining(["٨٠٠٠", "3000", "700", "1300", "600", "1500", "500"])).toBe(40000);
  });
});
