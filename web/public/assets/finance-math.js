// Amounts are in the user's currency. Annual rates are effective percentages
// except for the quoted mortgage rate. Cash flows occur at month end.
const factor = annual => 1 + annual / 100;
const monthly = annual => factor(annual) ** (1 / 12);
const positive = n => Math.max(0, n);
const years = (n, project) => Array.from({ length: n + 1 }, (_, i) => [i, ...project(i)]);
const duration = n => n + (n === 1 ? " month" : " months");
const reach = n => !n ? "The starting balance covers the target." :
  "The balance first reaches the target after " + duration(n) + ".";

function independence(v, coast) {
  const gap = positive(v.spend - v.income);
  const goal = gap * 100 / v.withdraw;
  const growth = factor(v.rate) / factor(v.inflation);
  const required = goal / growth ** v.years;
  const add = coast ? 0 : v.add;
  const series = [[0, v.start, goal]];
  let balance = v.start;
  let met = balance >= goal ? 0 : null;
  for (let m = 1; m <= 12 * v.years; m++) {
    balance = balance * growth ** (1 / 12) + add;
    if (met === null && balance >= goal - 1e-7) met = m;
    if (m % 12 === 0) series.push([m / 12, balance, goal]);
  }
  return {
    series, main: coast ? required : goal,
    summary: coast ? (v.start + 1e-7 >= required ?
      "With these assumptions, your existing savings cover the projected target at retirement." :
      "Your current savings fall short of the amount needed today.") :
      met === null ? "The target is beyond the selected projection." : reach(met),
    stats: [gap, balance, coast ? goal : positive(goal - v.start),
      coast ? positive(required - v.start) : positive(goal - balance)],
  };
}

function wealth(v, fees) {
  let gross = v.start, net = v.start;
  const growth = monthly(v.rate);
  const afterFee = growth * (1 - (fees ? v.fee : 0) / 100) ** (1 / 12);
  const series = [[0, gross, net]];
  for (let m = 1; m <= v.years * 12; m++) {
    gross = gross * growth + v.add;
    net = net * afterFee + v.add;
    if (m % 12 === 0) series.push([m / 12, gross, fees ? net : v.start + v.add * m]);
  }
  const principal = v.start + v.add * v.years * 12;
  return {
    series, main: fees ? gross - net : gross,
    summary: fees ? "This includes the returns you could have earned on fees." :
      "The balance includes your initial deposit and each monthly contribution.",
    stats: fees ? [gross, net, principal, net - principal] :
      [principal, gross - principal, v.start, principal - v.start],
  };
}

function buffer(v) {
  const goal = v.cost * v.months;
  const gap = positive(goal - v.start);
  const wait = gap === 0 ? 0 : v.add === 0 ? null : Math.ceil(gap / v.add - 1e-10);
  const end = Math.min(120, Math.max(1, wait ?? 12));
  return {
    main: goal, summary: wait === null ? "Add monthly savings to close the gap." : reach(wait),
    stats: [v.start, gap, gap / 6, gap / 12], period: "Month",
    series: years(end, m => [v.start + m * v.add, goal]),
  };
}

function runway(v) {
  const draw = positive(v.cost - v.income);
  const rate = monthly(v.rate);
  let balance = v.start, short = null;
  const series = [[0, balance, 0]];
  for (let m = 1; m <= v.years * 12; m++) {
    const available = balance * rate;
    if (short === null && available + 1e-7 < draw) short = m;
    balance = positive(available - draw);
    if (m % 12 === 0 || m === short || m <= 12) series.push([m, balance, draw * m]);
  }
  return {
    series, period: "Month", main: short === null ? "At least " + duration(v.years * 12) : duration(short - 1),
    summary: !draw ? "Income covers the monthly expenses entered." : short === null ?
      "All withdrawals fit within this projection." : "The first incomplete withdrawal is in month " + short + ".",
    stats: [draw, balance, v.start, draw * 12],
  };
}

// A fixed-rate amortizing loan. Settle the last payment exactly and release
// any unused portion of the monthly budget for investing immediately.
function mortgage(principal, apr, term) {
  const r = apr / 1200, n = term * 12;
  const payment = r ? principal * r / -Math.expm1(-n * Math.log1p(r)) : principal / n;
  let balance = principal;
  function pay(month, extra = 0) {
    const owing = balance * (1 + r);
    const paid = month >= n ? owing : Math.min(owing, payment + extra);
    balance = owing - paid;
    return { paid, balance };
  }
  return { payment, pay };
}

function housing(v) {
  const down = v.price * v.down / 100;
  const initial = down + v.price * v.close / 100;
  const loan = mortgage(v.price - down, v.apr, v.term);
  const growth = monthly(v.rate);
  const sale = v.price * (1 - v.sell / 100);
  let renter = initial, owner = 0, equity = sale - (v.price - down);
  const series = [[0, renter, equity]];
  for (let m = 1; m <= v.years * 12; m++) {
    const { paid, balance } = loan.pay(m);
    const rent = v.rent * factor(v.rentRise) ** Math.floor((m - 1) / 12);
    const difference = paid + v.ongoing - rent;
    renter = renter * growth + positive(difference);
    owner = owner * growth + positive(-difference);
    if (m % 12 === 0) {
      equity = sale * factor(v.rise) ** (m / 12) - balance;
      series.push([m / 12, renter, equity + owner]);
    }
  }
  return comparison(series, "Renting", "Buying", [loan.payment, equity]);
}

function prepay(v) {
  const loan = mortgage(v.principal, v.apr, v.term);
  const regular = mortgage(v.principal, v.apr, v.term);
  const growth = monthly(v.rate), cash = loan.payment + v.extra;
  let invest = 0, early = 0, saved = 0;
  const series = [[0, 0, 0]];
  for (let m = 1; m <= v.term * 12; m++) {
    const a = regular.pay(m), b = loan.pay(m, v.extra);
    invest = invest * growth + positive(cash - a.paid);
    early = early * growth + positive(cash - b.paid);
    saved += a.paid - b.paid;
    if (m % 12 === 0) series.push([m / 12, invest, early + a.balance - b.balance]);
  }
  return comparison(series, "Investing first", "Prepaying first", [loan.payment, saved]);
}

function comparison(series, a, b, extra) {
  const [, first, second] = series.at(-1);
  const main = Math.abs(first - second);
  return { series, main, stats: [first, second, ...extra], summary: main < 0.005 ?
    "Both scenarios finish together." : (first > second ? a : b) + " finishes ahead under these assumptions." };
}

function income(v) {
  const annual = v.start * v.yieldRate / 100;
  const keep = 1 - v.tax / 100;
  const series = years(v.years, t => {
    const amount = annual * factor(v.rise) ** t;
    return [amount, amount * keep];
  });
  return {
    series, main: annual * keep / 12, summary: "Actual payment dates and amounts can vary.",
    stats: [annual, annual * (1 - keep), annual * keep, series.at(-1)[2] / 12],
  };
}

function prices(v, raise) {
  const next = raise ? v.start * factor(v.raise) : v.start;
  const series = years(v.years, t => {
    const prices = factor(v.inflation) ** t;
    return raise ? [next, v.start * prices] : [v.start * prices, v.start / prices];
  });
  const [, cost, equivalent] = series.at(-1);
  const real = next / factor(v.inflation) ** v.years;
  return {
    series, main: raise ? (next - v.start) / 12 : cost,
    summary: raise ? "Monthly change in gross pay before taxes and deductions." :
      "Future cost of buying the same goods at the stated average inflation rate.",
    stats: raise ? [next, next - v.start, real, real - v.start] : [v.start, cost - v.start, equivalent, v.start - equivalent],
  };
}

function worth(v) {
  const assets = v.cash + v.investments + v.property + v.other;
  const debts = v.loan + v.card + v.debt;
  const series = years(v.years, t => [assets + v.add * 12 * t, positive(debts - v.pay * 12 * t)]);
  const [, futureAssets, futureDebt] = series.at(-1);
  return {
    series, main: assets - debts, summary: "The estimated value of what you own less what you owe today.",
    stats: [assets, debts, futureAssets - futureDebt, futureDebt],
  };
}

const models = {
  fire: v => independence(v, false),
  coast: v => independence(v, true),
  compound: v => wealth(v, false),
  fees: v => wealth(v, true),
  emergency: buffer,
  runway,
  rent: housing,
  prepay,
  dividends: income,
  salary: v => prices(v, true),
  inflation: v => prices(v, false),
  worth,
};

export function project(type, values) {
  return models[type](values);
}
