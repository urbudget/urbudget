import { hundredths } from "./paycheck.js";
import { compareTiming, retirement } from "./investment-math.js";
import { project } from "./finance-math.js";

export function readNumber(raw, min, max, whole) {
  const value = raw.trim().replace(/^−/, "-");
  const magnitude = value.replace(/^-/, "");
  if (!magnitude || /^\s/.test(magnitude) || (whole && /[.,٫]/.test(value))) return null;
  const cents = hundredths(magnitude);
  if (cents === null) return null;
  const n = (value.startsWith("-") ? -cents : cents) / 100;
  return n >= min && n <= max ? n : null;
}

export function checkTimeline({ age, retire, end, months, years }) {
  if (retire < age) return ["retire", "Retirement age must be at least your current age."];
  if (end <= retire) return ["end", "Choose an end age after retirement."];
  if (months > years * 12) return ["months", "Finish buying within the investment period."];
  return null;
}

function plot(root, rows, marker, period, money) {
  const values = rows.flatMap(row => row.slice(1));
  const high = Math.max(0, ...values);
  const low = Math.min(0, ...values);
  const x = time => 4 + 492 * (time - rows[0][0]) / (rows.at(-1)[0] - rows[0][0]);
  const y = balance => 170 - 160 * (balance - low) / (high - low || 1);
  root.querySelectorAll("polyline").forEach((line, i) => {
    line.setAttribute("points", rows.map(row => x(row[0]) + "," + y(row[i + 1])).join(" "));
  });
  const rule = root.querySelector("[data-marker]");
  if (rule) {
    rule.setAttribute("x1", x(marker));
    rule.setAttribute("x2", x(marker));
  }
  root.querySelector("[data-peak]").textContent = low < 0 ? money(low) + " to " + money(high) : money(high);
  root.querySelector("[data-start]").textContent = period(rows[0][0]);
  root.querySelector("[data-end]").textContent = period(rows.at(-1)[0]);
}

function table(root, rows, period, money) {
  const body = document.createDocumentFragment();
  for (const [time, ...values] of rows) {
    const row = document.createElement("tr");
    const label = document.createElement("th");
    label.scope = "row";
    label.textContent = period(time);
    row.append(label);
    for (const value of values) row.insertCell().textContent = money(value);
    body.append(row);
  }
  root.querySelector("tbody").replaceChildren(body);
}

function elapsed(months) {
  const years = Math.floor(months / 12);
  const left = months % 12;
  return [years && years + (years === 1 ? " year" : " years"),
    left && left + (left === 1 ? " month" : " months")].filter(Boolean).join(" and ");
}

function mount(root) {
  const tool = root.dataset.finance;
  const isRetirement = root.dataset.invest === "retirement";
  const inputs = [...root.querySelectorAll("input")];
  const results = root.querySelector("[data-results]");
  const status = root.querySelector("[role=status]");
  const write = (key, value) => { root.querySelector("[data-" + key + "]").textContent = value; };

  function update() {
    const values = {};
    let issue = null;
    for (const input of inputs) {
      const min = Number(input.dataset.min);
      const max = Number(input.dataset.max);
      const whole = input.inputMode === "numeric";
      const value = readNumber(input.value, min, max, whole);
      values[input.id] = value;
      input.setAttribute("aria-invalid", String(value === null));
      if (value === null && !issue) {
        const range = whole ? "a whole number" : "a number with up to two decimals";
        issue = [input.id, input.labels[0].textContent + " needs " + range + " between " + min + " and " + max + "."];
      }
    }
    if (!tool) issue ??= checkTimeline(values);
    if (issue) {
      document.getElementById(issue[0]).setAttribute("aria-invalid", "true");
      results.hidden = true;
      status.textContent = issue[1];
      return;
    }
    const currency = root.querySelector("select").value;
    const format = new Intl.NumberFormat("en", {
      ...(currency && { style: "currency", currency }),
      minimumFractionDigits: 2, maximumFractionDigits: 2, trailingZeroDisplay: "stripIfInteger",
    }).format;
    const money = n => format(Math.abs(n) < 0.005 ? 0 : n);
    const model = tool ? project(tool, values) : isRetirement ? retirement(values) : compareTiming(values);
    const invalid = v => typeof v === "number" && (!Number.isFinite(v) || Math.abs(v) > 1e13);
    if (Object.values(model).some(invalid) || model.stats?.some(invalid) ||
        model.series.some(row => row.some(invalid))) {
      results.hidden = true;
      status.textContent = "The projection exceeds 10 trillion. Reduce the amounts, rates or time period.";
      return;
    }
    results.hidden = false;
    status.textContent = "";
    const { series } = model;
    if (tool) {
      write("main", typeof model.main === "number" ? money(model.main) : model.main);
      write("summary", model.summary);
      model.stats.forEach((n, i) => write("stat" + i, money(n)));
      const label = t => t ? (model.period ?? "Year") + " " + t : "Today";
      plot(root, series, null, label, money);
      table(root, series, label, money);
      return;
    }
    const difference = isRetirement ? model.monthly - values.goal : model.lump - model.gradual;
    const amount = money(Math.abs(difference));
    const tie = Math.abs(difference) < 0.005;
    if (isRetirement) {
      const { retire, goal, income, end } = values;
      const { monthly, atRetirement, nominal, required, firstShortfall } = model;
      write("main", money(monthly));
      write("summary", tie ? "Matches your monthly income goal." :
        amount + (difference < 0 ? " below" : " above") + " your monthly goal of " + money(goal) + ".");
      write("balance", money(atRetirement));
      write("nominal", money(nominal));
      write("required", money(required));
      write("draw", money(Math.max(0, goal - income)));
      const label = years => "Age " + years;
      write("detail", firstShortfall === null ?
        "At your spending goal, " + money(series.at(-1)[1]) + " remains at age " + end + "." :
        "Savings first fall short of your goal " + elapsed(firstShortfall) + " after retirement.");
      write("marker-label", "Retirement at " + retire);
      plot(root, series, retire, label, money);
      table(root, series, label, money);
    } else {
      const { months, years, amount: initial } = values;
      const { lump, gradual, contributed } = model;
      write("main", tie ? "Same ending value" : amount);
      write("summary", (tie ? "Both strategies finish together" :
        (difference > 0 ? "Lump sum" : "Monthly investing") + " finishes ahead") +
        " after " + years + (years === 1 ? " year." : " years."));
      write("lump", money(lump));
      write("gradual", money(gradual));
      write("contributed", money(contributed));
      write("payment", money(initial / months));
      write("marker-label", "Final purchase " + (months === 1 ? "today" : "after " + elapsed(months - 1)));
      const label = month => month === 0 ? "Today" : month % 12 ? "Month " + month : "Year " + month / 12;
      const early = root.querySelector("[data-zoom]").getAttribute("aria-pressed") === "true";
      const monthsShown = Math.max(12, months);
      write("zoom", early ? "Show full period" : "Zoom to first " + monthsShown + " months");
      root.querySelector("[data-zoom]").hidden = monthsShown === years * 12;
      plot(root, early ? series.slice(0, monthsShown + 1) : series, months - 1, label, money);
      table(root, series.filter(([m]) => m <= monthsShown || m % 12 === 0), label, money);
    }
  }

  root.addEventListener("input", update);
  root.querySelector("[data-decline]")?.addEventListener("click", () => {
    const firstYear = root.querySelector("#first");
    firstYear.value = "-15";
    update();
    firstYear.focus();
  });
  root.querySelector("[data-reset]").addEventListener("click", () => {
    for (const input of inputs) input.value = input.defaultValue;
    root.querySelector("select").selectedIndex = 0;
    root.querySelector("[data-zoom]")?.setAttribute("aria-pressed", "false");
    update();
    inputs[0].focus();
  });
  root.querySelector("[data-zoom]")?.addEventListener("click", event => {
    const button = event.currentTarget;
    button.setAttribute("aria-pressed", String(button.getAttribute("aria-pressed") !== "true"));
    update();
  });
  update();
  root.hidden = false;
}

if (typeof document !== "undefined") document.querySelectorAll("[data-invest], [data-finance]").forEach(mount);
