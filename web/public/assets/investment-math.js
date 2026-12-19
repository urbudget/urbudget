// Rates are effective annual percentages. Keep full precision until display.
function monthlyFactor(rate, inflation = 0) {
  return Math.exp((Math.log1p(rate / 100) - Math.log1p(inflation / 100)) / 12);
}

// Present value of one unit withdrawn at the end of each month. Summing the
// discount factors also handles a zero or nearly zero real return.
function withdrawalCost(factor, months) {
  let cost = 0;
  for (let month = 0; month < months; month++) cost = (cost + 1) / factor;
  return cost;
}

export function retirement({ age, retire, end, savings, contribution, before, after, inflation, goal, income }) {
  const workingMonths = (retire - age) * 12;
  const retiredMonths = (end - retire) * 12;
  const growth = monthlyFactor(before, inflation);
  const drawGrowth = monthlyFactor(after, inflation);
  const draw = Math.max(0, goal - income);
  const cost = withdrawalCost(drawGrowth, retiredMonths);
  let balance = savings;
  const series = [[age, balance]];
  for (let month = 1; month <= workingMonths; month++) {
    balance = balance * growth + contribution;
    if (month % 12 === 0) series.push([age + month / 12, balance]);
  }
  const atRetirement = balance;
  const nominal = balance * (1 + inflation / 100) ** (retire - age);
  const monthly = income + balance / cost;
  let firstShortfall = null;
  for (let month = 1; month <= retiredMonths; month++) {
    const left = balance * drawGrowth - draw;
    // Ignore sub-cent floating point noise at a fully funded last withdrawal.
    if (left < -0.005 && firstShortfall === null) firstShortfall = month;
    balance = Math.max(0, left);
    if (month % 12 === 0) series.push([retire + month / 12, balance]);
  }
  return { atRetirement, nominal, monthly, required: draw * cost, firstShortfall, series };
}

export function compareTiming({ amount, months, years, first, later, cash, extra }) {
  const initialGrowth = monthlyFactor(first);
  const growth = monthlyFactor(later);
  const cashGrowth = monthlyFactor(cash);
  let lump = amount;
  let gradual = 0;
  let waiting = amount;
  const series = [[0, lump, waiting]];
  for (let month = 1; month <= years * 12; month++) {
    if (month <= months) {
      // First purchase today. Split principal equally, sweeping accumulated
      // cash interest into the last purchase so no money disappears.
      const buy = month === months ? waiting : amount / months;
      gradual += buy;
      waiting -= buy;
    }
    const factor = month <= 12 ? initialGrowth : growth;
    lump = lump * factor + extra;
    gradual = gradual * factor + extra;
    waiting *= cashGrowth;
    series.push([month, lump, gradual + waiting]);
  }
  return { lump, gradual, contributed: amount + years * 12 * extra, series };
}
