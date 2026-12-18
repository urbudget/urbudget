/**
 * Answer sentences on the engine's own figures (Search UrBudget, Request 57, check S09 in the
 * window): the release seed on 18 December 2026, as `search_query` answered it. The desktop read
 * figure roles the engine doesn't send, so it said "0 bills due" for three, left the due date out
 * of "Did I pay…?" and gave one loan's payment as everything owed this month.
 */
import { describe, expect, it } from "vitest";
import { render } from "@testing-library/react";
import { AnswerSentence, relatedLabel, type Names } from "./answers";
import type { Answer, SearchHit } from "./contract";

const names: Names = { category: () => undefined, account: (id) => ({ "acc-personal": "Personal Loan" })[id] };
const hit = (answer: Partial<Answer> & Pick<Answer, "summary" | "figures">, title = ""): SearchHit =>
  ({ key: `answer:${answer.summary}`, kind: "answer", reason: "intent", title, fields: {}, answer: { intent: "billsDue", asOf: "2026-12-18", ...answer } }) as unknown as SearchHit;
const sentence = (h: SearchHit) => render(<AnswerSentence hit={h} names={names} />).container.textContent ?? "";

describe("answer sentences read the engine's figures", () => {
  it("counts the bills due from the total", () => {
    const text = sentence(
      hit({
        summary: "billsDue",
        period: { from: "2026-12-18", to: "2026-12-25", rule: "next7Days", wholeMonths: false },
        figures: [
          { role: "total", amount: 40700, count: 3 },
          { role: "bill", amount: 25000, date: "2026-12-20", subject: { kind: "schedule", scheduleId: "sched-student-loan" }, detail: "open" },
          { role: "bill", amount: 2200, date: "2026-12-21", subject: { kind: "schedule", scheduleId: "sched-streaming" }, detail: "open" },
          { role: "bill", amount: 13500, date: "2026-12-25", subject: { kind: "schedule", scheduleId: "sched-insurance" }, detail: "open" },
          { role: "arrears", amount: 15000, count: 1, date: "2026-11-28", subject: { kind: "loan", accountId: "acc-personal" }, detail: "2026-11-28" },
        ],
      }),
    );
    expect(text).toMatch(/^3 bills due, .*407\.00.* in all$/);
  });

  it("names the due date of a bill with or without its entry", () => {
    const linked = sentence(hit({ summary: "linkedEntry", figures: [{ role: "due", amount: 4500, date: "2026-12-17" }] }, "Mobile phone plan"));
    expect(linked).toMatch(/17.*: linked entry$/);
    expect(linked).not.toMatch(/^: /);
    const missing = sentence(hit({ summary: "noLinkedEntry", figures: [{ role: "due", amount: 13500, date: "2026-12-25" }] }, "Shield Auto Insurance"));
    expect(missing).toMatch(/^No linked entry found for .*25/);
  });

  it("gives what every loan owes this month, not the first loan's", () => {
    const text = sentence(
      hit({
        summary: "loanOwed",
        period: { from: "2026-12-01", to: "2026-12-31", rule: "thisMonth", wholeMonths: true },
        figures: [
          { role: "totalRequired", amount: 65500 },
          { role: "totalArrears", amount: 15000 },
          { role: "totalExtra", amount: 6500 },
          { role: "required", amount: 32000, subject: { kind: "loan", accountId: "acc-loan" } },
          { role: "arrears", amount: 0, subject: { kind: "loan", accountId: "acc-loan" } },
          { role: "extra", amount: 0, subject: { kind: "loan", accountId: "acc-loan" } },
          { role: "required", amount: 18500, subject: { kind: "loan", accountId: "acc-student" } },
          { role: "arrears", amount: 0, subject: { kind: "loan", accountId: "acc-student" } },
          { role: "extra", amount: 6500, subject: { kind: "loan", accountId: "acc-student" } },
          { role: "required", amount: 15000, subject: { kind: "loan", accountId: "acc-personal" } },
          { role: "arrears", amount: 15000, subject: { kind: "loan", accountId: "acc-personal" } },
          { role: "extra", amount: 0, subject: { kind: "loan", accountId: "acc-personal" } },
        ],
      }),
    );
    expect(text).toMatch(/655\.00.* due this month, .*150\.00.* overdue, .*65\.00.* optional extra/);
  });
});

describe("related links say where they go", () => {
  it("names each attention group and every role the engine sends", () => {
    // "What needs attention?" on the release seed: seven links, each read "Open".
    const groups = ["overspent", "underfunded", "overdueBills", "fundingReview", "needsCategory", "unapproved", "loanRepairs"];
    expect(groups.map((role) => relatedLabel({ role, destination: { key: "attention.overview", args: {} } }))).toEqual([
      "Overspent",
      "Underfunded",
      "Overdue bills",
      "Funding to review",
      "Needs a category",
      "Unapproved",
      "Loans to review",
    ]);
    expect(["available", "moves", "payCard", "shortBills"].map((role) => relatedLabel({ role }))).toEqual(["Available", "Movement history", "Pay a card", "Bills to fund"]);
    // A bill's link to its next date (the release seed's Student Loan payment read "Open").
    expect(relatedLabel({ role: "occurrence" })).toBe("Scheduled date");
    expect(relatedLabel({ role: "somethingNew" })).toBe("Open");
  });
});

describe("refunds", () => {
  it("counts a split credit once, as the engine does", () => {
    const text = sentence(
      hit({
        intent: "refunds",
        summary: "refunds",
        period: { from: "2026-12-01", to: "2026-12-31", rule: "viewedMonth", wholeMonths: true },
        figures: [
          { role: "count", count: 3 },
          { role: "refund", amount: 1200, date: "2026-12-05", subject: { kind: "category", categoryId: "food" } },
          { role: "refund", amount: 4500, date: "2026-12-12", subject: { kind: "category", categoryId: "food" } },
          { role: "refund", amount: 2000, date: "2026-12-14", subject: { kind: "category", categoryId: "food" } },
          { role: "refund", amount: 1000, date: "2026-12-14", subject: { kind: "category", categoryId: "home" } },
        ],
      } as Partial<Answer> & Pick<Answer, "summary" | "figures">),
    );
    expect(text).toMatch(/^3 refunds in /);
  });
});

describe("a payee's category", () => {
  const ask = (figures: Answer["figures"], payee = "Maple Market") =>
    sentence(hit({ intent: "payeeCategory", summary: "payeeChoice", subject: { kind: "payee", payee }, figures } as Partial<Answer> & Pick<Answer, "summary" | "figures">, payee));
  const byName: Names = { ...names, category: (id) => ({ food: "Groceries", home: "Household" })[id] };
  const say = (figures: Answer["figures"]) => render(<AnswerSentence hit={hit({ intent: "payeeCategory", summary: "payeeChoice", subject: { kind: "payee", payee: "Maple Market" }, figures } as Partial<Answer> & Pick<Answer, "summary" | "figures">, "Maple Market")} names={byName} />).container.textContent;

  it("says the category once when its receipts are all there", () => {
    // Window check S10: "Its receipts were saved in Groceries, Groceries."
    expect(
      say([
        { role: "today", subject: { kind: "category", categoryId: "food" }, detail: "history" },
        { role: "saved", count: 1, date: "2026-12-02", subject: { kind: "category", categoryId: "food" } },
      ]),
    ).toBe("Today Maple Market gets Groceries (from its receipts).");
  });

  it("lists every category its receipts were saved in when there are others", () => {
    expect(
      say([
        { role: "today", subject: { kind: "category", categoryId: "food" }, detail: "savedDefault" },
        { role: "saved", count: 3, date: "2026-12-02", subject: { kind: "category", categoryId: "food" } },
        { role: "saved", count: 1, date: "2026-11-02", subject: { kind: "category", categoryId: "home" } },
      ]),
    ).toMatch(/^Today Maple Market gets Groceries \(its saved default\)\. Its receipts were saved in Groceries(,| and) Household\.$/);
    expect(ask([{ role: "today", detail: "none" }], "Corner kiosk")).toBe("Corner kiosk has no category yet.");
  });
});
