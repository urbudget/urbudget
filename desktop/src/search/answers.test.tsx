/**
 * Answer sentences on the engine's own figures (Search UrBudget, Request 57, check S09 in the
 * window): the release seed on 18 December 2026, as `search_query` answered it. The desktop read
 * figure roles the engine doesn't send, so it said "0 bills due" for three, left the due date out
 * of "Did I pay…?" and gave one loan's payment as everything owed this month.
 */
import { describe, expect, it } from "vitest";
import { render } from "@testing-library/react";
import { AnswerSentence, type Names } from "./answers";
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
