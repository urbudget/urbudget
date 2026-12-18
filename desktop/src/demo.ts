import { type Budget, type Subcategory, type Transaction, today } from "./types";
export function demoBudget(): Budget {
  const month = today().slice(0, 7);
  return {
    schemaVersion: 2,
    name: "A little more intentional",
    currency: "SAR",
    accounts: [
      {
        id: "checking",
        name: "Everyday account",
        kind: "cash",
        openingBalance: 1850000,
        archived: false,
      },
      {
        id: "savings",
        name: "Savings",
        kind: "cash",
        openingBalance: 4250000,
        archived: false,
      },
      {
        id: "credit",
        name: "Credit card",
        kind: "credit",
        openingBalance: -150000,
        archived: false,
      },
    ],
    categories: [
      {
        id: "card-payment",
        name: "Credit card",
        group: "Credit Card Payments",
        target: 0,
        paymentAccountId: "credit",
      },
      { id: "rent", name: "Rent", group: "Essentials", target: 500000 },
      {
        id: "groceries",
        name: "Groceries",
        group: "Essentials",
        target: 180000,
      },
      {
        id: "bills",
        name: "Bills & utilities",
        group: "Essentials",
        target: 65000,
      },
      {
        id: "transport",
        name: "Getting around",
        group: "Essentials",
        target: 50000,
      },
      {
        id: "dining",
        name: "Dining out",
        group: "Everyday joys",
        target: 120000,
      },
      {
        id: "coffee",
        name: "Coffee & snacks",
        group: "Everyday joys",
        target: 30000,
      },
      { id: "gifts", name: "Gifts", group: "Everyday joys", target: 50000 },
      {
        id: "travel",
        name: "Next adventure",
        group: "Looking ahead",
        target: 200000,
      },
      {
        id: "buffer",
        name: "Peace of mind",
        group: "Looking ahead",
        target: 1000000,
      },
    ],
    assignments: Object.entries({
      "card-payment": 150000,
      rent: 500000,
      groceries: 180000,
      bills: 65000,
      transport: 50000,
      dining: 120000,
      coffee: 30000,
      gifts: 50000,
      travel: 200000,
      buffer: 4500000,
    }).map(([categoryId, amount]) => ({ month, categoryId, amount })),
    transactions: [
      ["t1", "02", "checking", "Home", -500000, "rent", "Monthly rent"],
      [
        "t2",
        "04",
        "credit",
        "The neighborhood market",
        -28750,
        "groceries",
        "The weekly shop",
      ],
      ["t3", "06", "credit", "Little café", -2600, "coffee", ""],
      ["t4", "08", "checking", "Electricity", -31840, "bills", ""],
      ["t5", "10", "credit", "Dinner with friends", -18500, "dining", ""],
      [
        "t6",
        "12",
        "checking",
        "A thoughtful something",
        -57500,
        "gifts",
        "Birthday gift",
      ],
      [
        "t7",
        "13",
        "credit",
        "The neighborhood market",
        -19225,
        "groceries",
        "",
      ],
    ].map(([txId, day, accountId, payee, amount, categoryId, memo]) => ({
      id: String(txId),
      date: `${month}-${day}`,
      accountId: String(accountId),
      payee: String(payee),
      memo: String(memo),
      amount: Number(amount),
      status: "cleared" as const,
      splits: [{ categoryId: String(categoryId), amount: Number(amount) }],
      transferAccountId: null,
      transferStatus: null,
    })),
  };
}

/**
 * The sample Welcome opens to look around (`openSample`): `demoBudget()` with subcategories under
 * Groceries and Dining out (Request 35), as the phones' sample has them (guide/practice.rs). Most
 * of those categories' purchases are labelled, one market trip stays plain (No subcategory), and
 * the two purchases added for them are from the Everyday account, so the card, its payment category
 * and every other category's figures are as `demoBudget()` has them. Subcategories need budget
 * schema 3, so it's made at 3. Tests that want a plain budget keep using `demoBudget()`.
 */
export function sampleBudget(): Budget {
  const demo = demoBudget();
  const month = today().slice(0, 7);
  const subcategories: Subcategory[] = [
    { id: "sc-sample-fresh-food", categoryId: "groceries", name: "Fresh food" },
    { id: "sc-sample-pantry", categoryId: "groceries", name: "Pantry" },
    { id: "sc-sample-dinners", categoryId: "dining", name: "Dinners" },
    { id: "sc-sample-lunches", categoryId: "dining", name: "Lunches" },
  ];
  // The weekly shop and the dinner; the second market trip (t7) is left without one.
  const labels: Record<string, string> = { t2: "sc-sample-fresh-food", t5: "sc-sample-dinners" };
  const labelled = demo.transactions.map((t) =>
    labels[t.id] ? { ...t, splits: t.splits.map((s) => ({ ...s, subcategoryId: labels[t.id] })) } : t,
  );
  const added: Transaction[] = (
    [
      ["t8", "07", "Spice market", -12400, "groceries", "sc-sample-pantry"],
      ["t9", "09", "Lunch near work", -4500, "dining", "sc-sample-lunches"],
    ] as const
  ).map(([id, day, payee, amount, categoryId, subcategoryId]) => ({
    id,
    date: `${month}-${day}`,
    accountId: "checking",
    payee,
    memo: "",
    amount,
    status: "cleared" as const,
    splits: [{ categoryId, subcategoryId, amount }],
    transferAccountId: null,
    transferStatus: null,
  }));
  return { ...demo, schemaVersion: 3, subcategories, transactions: [...labelled, ...added] };
}
