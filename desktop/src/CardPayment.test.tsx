import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { CardPaymentForm } from "./CardPayment";
import { configureFormat } from "./format";
import { demoBudget } from "./demo.fixture";
import { today } from "./types";

afterEach(cleanup);

it("reads a custom payment using the budget's decimal comma", async () => {
  configureFormat({ currency: "EUR", numberFormat: { decimal: ",", group: "." } });
  try {
    const { pay } = setup();
    fireEvent.change(screen.getByLabelText("Payment amount"), { target: { value: "12,34" } });
    expect(screen.getByLabelText("Payment amount")).toHaveProperty("value", "12,34");
    fireEvent.click(await screen.findByRole("button", { name: "Pay €12,34" }));
    await waitFor(() => expect(pay).toHaveBeenCalledWith(expect.objectContaining({ amount: -1234 }), "shown", "other"));
  } finally {
    configureFormat({ currency: "SAR" });
  }
});

it("shows no figures until the engine's are in", () => {
  setup(vi.fn(() => new Promise<never>(() => {})));
  expect(screen.getAllByText("—", { selector: ".pay-facts strong" })).toHaveLength(2);
  expect((screen.getByRole("button", { name: "Pay —" }) as HTMLButtonElement).disabled).toBe(true);
});

/** The engine's quote (accounts.rs card_payment_preview): what's owed, what's set aside, and who pays. */
const quote = (owed: number, aside: number | null, sources = ["checking", "savings"], defaultSource = "checking") =>
  vi.fn(async () => ({ revision: "shown", owed, aside, sources, defaultSource, cardEligible: true }));

function setup(preview = quote(219075, 150000)) {
  const budget = demoBudget();
  const card = budget.accounts.find((a) => a.kind === "credit")!;
  const pay = vi.fn(async () => {});
  render(
    <CardPaymentForm
      budget={budget}
      card={card}
      balances={new Map([[card.id, { balance: -219075 }], ["checking", { balance: 1260660 }], ["savings", { balance: 4250000 }]])}
      preview={preview}
      close={() => {}}
      pay={pay}
    />,
  );
  return { card, pay };
}

it("offers what's set aside, the whole balance, or another amount", async () => {
  setup();
  await screen.findByRole("button", { name: "Pay 1,500.00 SAR" });
  expect(screen.getByRole("radio", { name: /What's set aside/ })).toHaveProperty("checked", true);
  expect(screen.getByText("2,190.75 SAR", { selector: ".pay-facts strong" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Pay 1,500.00 SAR" })).toBeTruthy();
  fireEvent.click(screen.getByRole("radio", { name: /The whole balance/ }));
  expect(screen.getByRole("button", { name: "Pay 2,190.75 SAR" })).toBeTruthy();
});

it("pays the card with a transfer from the chosen account", async () => {
  const { card, pay } = setup();
  await screen.findByRole("button", { name: "Pay 1,500.00 SAR" });
  // Typing another amount chooses it.
  fireEvent.change(screen.getByLabelText("Payment amount"), { target: { value: "500" } });
  expect(screen.getByRole("radio", { name: /Another amount/ })).toHaveProperty("checked", true);
  fireEvent.click(screen.getByRole("button", { name: "Pay 500.00 SAR" }));
  await waitFor(() => expect(pay).toHaveBeenCalled());
  expect(pay).toHaveBeenCalledWith(
    expect.objectContaining({
      // The engine's starting account.
      accountId: "checking",
      transferAccountId: card.id,
      amount: -50000,
      date: today(),
      payee: "",
      splits: [],
    }),
    // Sent with the quote it was shown, so the engine refuses it if that's changed since.
    "shown",
    "other",
  );
});

it.each(["aside", "balance"])("retries a failed %s payment with the same ID and amount", async (choice) => {
  const budget = demoBudget();
  const card = budget.accounts.find((a) => a.kind === "credit")!;
  const pay = vi.fn().mockRejectedValueOnce(new Error("Disk unavailable")).mockResolvedValue(undefined);
  render(<CardPaymentForm budget={budget} card={card} pay={pay} close={() => {}} preview={quote(20000, 10000, ["checking"])}
    balances={new Map([[card.id, { balance: -20000 }], ["checking", { balance: 50000 }]])} />);
  await screen.findByRole("button", { name: "Pay 100.00 SAR" });
  if (choice === "balance") fireEvent.click(screen.getByRole("radio", { name: /The whole balance/ }));
  const expectedAmount = choice === "balance" ? -20000 : -10000;
  fireEvent.click(screen.getByRole("button", { name: /^Pay / }));
  await screen.findByText("Disk unavailable");
  const first = pay.mock.calls[0][0];
  expect(first.amount).toBe(expectedAmount);
  // Read again after the refusal, the same figures pay the same payment.
  await waitFor(() => expect((screen.getByRole("button", { name: /^Pay / }) as HTMLButtonElement).disabled).toBe(false));
  fireEvent.click(screen.getByRole("button", { name: /^Pay / }));
  await waitFor(() => expect(pay).toHaveBeenCalledTimes(2));
  expect(pay.mock.calls[1][0]).toMatchObject({ id: first.id, amount: expectedAmount });
});

it("uses a single engine quote for the offered amount, paying account and save revision", async () => {
  const budget = demoBudget();
  const card = budget.accounts.find((a) => a.kind === "credit")!;
  const preview = vi.fn(async () => ({
    defaultSource: "savings", sources: ["savings"], cardEligible: true, owed: 13000, aside: 8000, revision: "reviewed",
  }));
  const pay = vi.fn(async () => {});
  render(<CardPaymentForm budget={budget} card={card} balances={new Map()} preview={preview} close={vi.fn()} pay={pay} />);
  expect((screen.getByRole("button", { name: /^Pay / }) as HTMLButtonElement).disabled).toBe(true);
  const button = await screen.findByRole("button", { name: "Pay 80.00 SAR" });
  expect(screen.getByText("130.00 SAR", { selector: ".pay-facts strong" })).toBeTruthy();
  expect((screen.getByLabelText("From") as HTMLSelectElement).value).toBe("savings");
  fireEvent.click(button);
  await waitFor(() => expect(pay).toHaveBeenCalledWith(expect.objectContaining({ accountId: "savings", amount: -8000 }), "reviewed", "aside"));
});

it("does not submit a payment after a failed preview", async () => {
  const budget = demoBudget();
  const card = budget.accounts.find((a) => a.kind === "credit")!;
  const preview = vi.fn().mockRejectedValue(new Error("Failed to read balances"));
  const pay = vi.fn(async () => {});
  render(<CardPaymentForm budget={budget} card={card} balances={new Map()} preview={preview} close={vi.fn()} pay={pay} />);
  await screen.findByText(/Failed to read balances/);
  fireEvent.submit(screen.getByLabelText("Payment amount").closest("form")!);
  expect(pay).not.toHaveBeenCalled();
});
