// Work in hundredths. Allow a local decimal separator and Arabic keyboards.
// Reject grouped and ambiguous amounts instead of dropping punctuation.
export function hundredths(raw) {
  const value = raw.trim()
    .replace(/[٠-٩]/g, d => String(d.charCodeAt(0) - 0x660))
    .replace(/[۰-۹]/g, d => String(d.charCodeAt(0) - 0x6f0))
    .replace(/[٫,]/, ".");
  if (!value) return 0;
  if (!/^(?:\d{1,10}(?:\.\d{0,2})?|\.\d{1,2})$/.test(value)) return null;
  const [whole, cents = ""] = value.split(".");
  return Number(whole) * 100 + Number(cents.padEnd(2, "0"));
}

export function remaining(entries) {
  const values = entries.map(hundredths);
  if (values.includes(null)) return null;
  const [cash, ...items] = values;
  return items.reduce((left, amount) => left - amount, cash);
}

function plan(box) {
  const inputs = Array.from(box.querySelectorAll("input"));
  const status = box.querySelector("output");
  const meter = box.querySelector("progress");
  const format = new Intl.NumberFormat(document.documentElement.lang, { maximumFractionDigits: 2 });
  function update() {
    const amounts = inputs.map(input => input.value);
    const left = remaining(amounts);
    inputs.forEach(input => input.setAttribute("aria-invalid", String(hundredths(input.value) === null)));
    const state = left === null ? "invalid" : left < 0 ? "over" : left === 0 ? "even" : "left";
    box.dataset.state = state;
    status.textContent = status.dataset[state].replace("{amount}", format.format(Math.abs(left) / 100));
    meter.hidden = left === null;
    const cash = hundredths(amounts[0]);
    meter.max = cash || 1;
    meter.value = cash ? cash - left : left < 0 ? 1 : 0;
  }
  box.addEventListener("input", update);
  box.querySelector("[data-restart]").addEventListener("click", () => {
    inputs.forEach(input => { input.value = input.defaultValue; });
    update();
    inputs[0].focus();
  });
  box.querySelector("[data-clear]").addEventListener("click", () => {
    inputs.forEach(input => { input.value = ""; });
    update();
    inputs[0].focus();
  });
  update();
  box.hidden = false;
}

if (typeof document !== "undefined") document.querySelectorAll("[data-planner]").forEach(plan);
