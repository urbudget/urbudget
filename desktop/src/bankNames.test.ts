import { describe, expect, it } from "vitest";
import { normalizePayee } from "./bankNames";

// These are workflows.rs `normalize_payee`'s own cases, which the engine gives the same answers.
// Which rule names some bank text, and which rule text a payee's bank name could be remembered by,
// are the engine's (workflows.rs `payee_rule`, payee_rules/suggestion.rs), with their own tests.
describe("matching, as workflows.rs does it", () => {
  it("reads bank text without case or punctuation", () => {
    expect(normalizePayee("SQ *BLUE-BOTTLE  #12 ")).toBe("sq blue bottle 12");
    expect(normalizePayee("  Café ÑANDÚ ")).toBe("café ñandú");
    expect(normalizePayee("بنده — الرياض")).toBe("بنده الرياض");
    expect(normalizePayee("*** ")).toBe("");
  });

  it("lowers one character at a time, as Rust's char::to_lowercase does", () => {
    expect(normalizePayee("İSTANBUL KEBAP")).toBe("i\u0307stanbul kebap");
    expect(normalizePayee("ΟΔΟΣ ΑΘΗΝΑΣ")).toBe("οδοσ αθηνασ");
    expect(normalizePayee("ΟΔΟΣ")).toBe(normalizePayee("οδοσ"));
  });
});
