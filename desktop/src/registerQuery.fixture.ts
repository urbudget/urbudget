/**
 * The register matcher as tests stand it in (Search UrBudget, Request 57). There's no Rust in a
 * test: this does what `search::register` does (crates/urbudget-core/src/search/{query,normalize,
 * matcher}.rs) over the window's budget, answering at once. registerQuery.test.ts checks it against
 * the cases Rust checks too (shared/fixtures/search-register.json); the app never uses it.
 */
import { lineBudgetAmount, splitRole } from "./accounting";
import { subcategoryIndex } from "./categories";
import { t as translate } from "./i18n";
import { paysBack, reimbursedOf } from "./reimbursements";
import type { RegisterMatches, RegisterPrepared, RegisterQuery, RegisterReads, QueryTerm } from "./registerReads";
import type { Budget, Split, Transaction } from "./types";
import { uncategorizedTest } from "./uncategorized";

const MARKS = /[̀-ͯ᪰-᫿᷀-᷿⃐-⃿︠-︯ؐ-ًؚ-ٰٟۖ-ۜ۟-۪ۤۧۨ-ۭـ‌-‏⁦-⁩‪-‮]/g;
const SWAPS: Record<string, string> = { ß: "ss", ẞ: "ss", ı: "i", İ: "i", I: "i", ł: "l", Ł: "l", ٱ: "ا", ٲ: "ا", ٳ: "ا", ٵ: "ا", ة: "ه", ى: "ي", ی: "ي", ک: "ك" };
/** search::normalize::fold. */
export function fold(text: string) {
  if (/^[\x00-\x7f]*$/.test(text)) return text.toLowerCase();
  let out = "";
  for (const c of text.normalize("NFKD").replace(MARKS, "")) {
    const code = c.codePointAt(0)!;
    if (SWAPS[c]) out += SWAPS[c];
    else if (code >= 0x660 && code <= 0x669) out += String(code - 0x660);
    else if (code >= 0x6f0 && code <= 0x6f9) out += String(code - 0x6f0);
    else out += c.toLowerCase();
  }
  return out.normalize("NFC");
}

type Format = { decimal: "." | ","; group: string | null; whole: boolean };
const WHOLE = new Set(["BIF", "CLP", "DJF", "GNF", "ISK", "JPY", "KMF", "KRW", "PYG", "RWF", "UGX", "VND", "VUV", "XAF", "XOF", "XPF"]);
function formatOf(b: Budget): Format {
  const f = (b as { numberFormat?: { decimal?: string; group?: string } }).numberFormat;
  const decimal = f?.decimal === "," ? "," : ".";
  const group = f?.group === "" ? null : f?.group && f.group !== decimal ? f.group[0] : decimal === "," ? "." : ",";
  return { decimal, group, whole: WHOLE.has(b.currency ?? "") };
}
function digits(text: string, f: Format) {
  let out = "";
  for (const c of text) {
    const code = c.codePointAt(0)!;
    if (code >= 0x660 && code <= 0x669) out += String(code - 0x660);
    else if (code >= 0x6f0 && code <= 0x6f9) out += String(code - 0x6f0);
    else if (code >= 0xff10 && code <= 0xff19) out += String(code - 0xff10);
    else if (c === "٫") out += f.decimal;
    else if (c === "٬") out += f.group ?? "";
    else if (c === "．") out += ".";
    else if (c === "，") out += ",";
    else if ("−－‒–".includes(c)) out += "-";
    else if (c === "＋") out += "+";
    else if ("   　".includes(c)) out += " ";
    else if (!/[‎‏⁦-⁩‪-‮]/.test(c)) out += c;
  }
  return out;
}
/** NumberFormat::parse: hundredths, sign kept, or null. */
function parseAmount(text: string, f: Format): number | null {
  let s = digits(text, f).trim();
  let negative = false;
  if (s.startsWith("-")) [negative, s] = [true, s.slice(1).trimStart()];
  else if (s.startsWith("+")) s = s.slice(1).trimStart();
  if (!s || !/\d/.test(s)) return null;
  const parts = s.split(f.decimal);
  if (parts.length > 2) return null;
  const [integer, fraction = ""] = parts;
  if (fraction.length > 2 || !/^\d*$/.test(fraction)) return null;
  const groups = f.group ? integer.split(f.group) : [integer];
  if (groups.length > 1 && (groups[0].length < 1 || groups[0].length > 3 || groups.slice(1).some((g) => g.length !== 3))) return null;
  const whole = groups.join("");
  if (!/^\d*$/.test(whole) || (!whole && !fraction)) return null;
  const cents = Number(whole || "0") * 100 + Number(fraction.padEnd(2, "0"));
  if (cents > 1e12) return null;
  return negative ? -cents : cents;
}
const plain = (cents: number, f: Format) => {
  const a = Math.abs(cents);
  const units = Math.floor(a / 100);
  const fraction = a % 100;
  return f.whole && !fraction ? String(units) : `${units}${f.decimal}${String(fraction).padStart(2, "0")}`;
};

type Literal = { text: string; phrase: boolean; amount: number | null };
const STATES: Record<string, QueryTerm> = {
  uncleared: { field: "status", value: "uncleared" },
  cleared: { field: "status", value: "cleared" },
  reconciled: { field: "status", value: "reconciled" },
  unreconciled: { field: "status", value: "unreconciled" },
  notreconciled: { field: "status", value: "unreconciled" },
  unapproved: { field: "approval", value: "needed" },
  approval: { field: "approval", value: "needed" },
  needsapproval: { field: "approval", value: "needed" },
  uncategorized: { field: "categorization", value: "needed" },
  needscategory: { field: "categorization", value: "needed" },
  needsacategory: { field: "categorization", value: "needed" },
  flagged: { field: "flag", value: "any" },
  unflagged: { field: "flag", value: "none" },
  split: { field: "kind", value: "split" },
  transfer: { field: "kind", value: "transfer" },
  inflow: { field: "kind", value: "inflow" },
  outflow: { field: "kind", value: "outflow" },
};
for (const color of ["red", "orange", "yellow", "green", "blue", "purple"]) STATES[color] = { field: "flag", value: color };
const OPS: [string, ">=" | "<=" | ">" | "<" | "="][] = [[">=", ">="], ["<=", "<="], ["≥", ">="], ["≤", "<="], [">", ">"], ["<", "<"], ["=", "="]];
function comparison(word: string, f: Format): QueryTerm | null {
  for (const [sign, op] of OPS)
    if (word.startsWith(sign)) {
      const v = parseAmount(word.slice(sign.length), f);
      return v === null ? null : { field: "amount", op, value: Math.abs(v) };
    }
  return null;
}
function tokens(text: string) {
  const out: { word?: string; phrase?: string }[] = [];
  const close: Record<string, string> = { "“": "”", "«": "»", "「": "」" };
  let word = "";
  const chars = [...text];
  for (let i = 0; i < chars.length; i++) {
    const c = chars[i];
    if (/\s/.test(c)) {
      if (word) out.push({ word }), (word = "");
    } else if ('"“«「”'.includes(c)) {
      const end = close[c] ?? '"';
      let phrase = "";
      for (i++; i < chars.length; i++) {
        if (chars[i] === end || (end === '"' && chars[i] === "”")) break;
        phrase += chars[i];
      }
      if (word.endsWith(":")) out.push({ word: `${word}"${phrase}` }), (word = "");
      else {
        if (word) out.push({ word }), (word = "");
        out.push({ phrase });
      }
    } else word += c;
  }
  if (word) out.push({ word });
  return out;
}
const PREFIX: Record<string, string> = { payee: "payee", category: "category", cat: "category", account: "account", acct: "account", memo: "memo", amount: "amount", amt: "amount", is: "is", flag: "is", status: "is" };
function read(text: string, f: Format, terms: QueryTerm[], literals: Literal[]) {
  for (const t of tokens(text)) {
    if (t.phrase !== undefined) {
      const folded = fold(t.phrase);
      if (folded.trim()) literals.push({ text: folded, phrase: true, amount: null });
      continue;
    }
    const word = t.word!;
    const colon = word.indexOf(":");
    const field = colon >= 0 ? PREFIX[word.slice(0, colon).toLowerCase()] : undefined;
    if (field) {
      let value = word.slice(colon + 1);
      if (value.startsWith('"')) value = value.slice(1);
      if (!value.trim()) continue;
      let term: QueryTerm | null = null;
      if (field === "payee") term = { field: "payee", value };
      else if (field === "category") term = { field: "category", value };
      else if (field === "account") term = { field: "account", value };
      else if (field === "memo") term = { field: "memo", value };
      else if (field === "amount") {
        const v = parseAmount(value, f);
        term = comparison(value, f) ?? (v === null ? null : { field: "amount", op: "=", value: Math.abs(v) });
      } else term = STATES[fold(value)] ?? null;
      if (term) {
        terms.push(term);
        continue;
      }
    }
    const bound = comparison(word, f);
    if (bound) {
      terms.push(bound);
      continue;
    }
    const v = parseAmount(word, f);
    literals.push({ text: fold(word), phrase: false, amount: v === null ? null : Math.abs(v) });
  }
}

type Line = {
  ordinal: number; amount: number; category: string | null; child: string | null; unassigned: boolean; needs: boolean;
  peer: string | null; transfer: boolean; payee: string | null; payeeFolded: string; memo: string; text: string;
  status: string | null; flag: string | null;
};
type Side = {
  account: string; perLeg: boolean; amount: number; status: string; flag: string | null; payee: string; payeeFolded: string;
  memo: string; text: string; accounts: string[]; lines: Line[];
};
/** Money back's derived terms: "Reimbursed" (money back for spending, in full or in part) and "Reimbursement" (pays something back). */
type Entry = { date: string; approved: boolean; split: boolean; template: boolean; reimbursed: boolean; reimbursement: boolean; sides: Side[] };

function index(b: Budget) {
  const f = formatOf(b);
  const children = subcategoryIndex(b);
  const accountName = new Map(b.accounts.map((a) => [a.id, fold(a.name)]));
  const categoryName = new Map(b.categories.map((c) => [c.id, fold(c.name)]));
  const childName = (id: string | null) => (id ? fold(children.get(id)?.name ?? "") : "");
  const onBudget = (id: string) => {
    const a = b.accounts.find((x) => x.id === id);
    return !!a && a.kind !== "tracking" && a.onBudget !== false;
  };
  const needs = uncategorizedTest(b, "9999-12-31");
  const flagOf = (v: unknown) => (typeof v === "string" && v ? v.toLowerCase() : null);
  const unassigned = (t: Transaction, s: Split) => {
    if (s.categoryId !== null || s.transferAccountId || t.startingBalance) return false;
    const amount = lineBudgetAmount(t, s, onBudget);
    return amount === null ? s.unassigned === true : splitRole(t, s, amount) === "income";
  };
  const line = (t: Transaction, s: Split, ordinal: number, direction: number, legMemo: string | null, status: string | null, flag: string | null): Line => {
    const resolved = children.resolve(t, s);
    const child = resolved.kind === "valid" ? resolved.subcategory.id : null;
    const ownPayee = s.payee || null;
    const memo = fold(legMemo ?? s.memo ?? "");
    const payeeFolded = ownPayee ? fold(ownPayee) : "";
    const peerId = s.transferAccountId ?? null;
    const peer = direction < 0 ? t.accountId : peerId;
    const amount = s.amount * direction;
    const peerName = peer && (peerId || direction < 0) ? (accountName.get(peer) ?? "") : "";
    return {
      ordinal, amount, child, needs: needs(t, s), unassigned: unassigned(t, s),
      category: s.categoryId && categoryName.has(s.categoryId) ? s.categoryId : null,
      peer: peerId ? peer : null, transfer: !!peerId || !!t.transferAccountId, payee: ownPayee, payeeFolded, memo, status, flag,
      text: [payeeFolded, memo, s.categoryId ? (categoryName.get(s.categoryId) ?? "") : "", childName(child), peerName, plain(amount, f)].join("\n"),
    };
  };
  const side = (t: Transaction, account: string, perLeg: boolean, amount: number, status: string, flag: string | null, memo: string, date: string, accounts: string[], lines: Line[]): Side => {
    const payeeFolded = fold(t.payee);
    const memoFolded = perLeg ? "" : fold(memo);
    const names = accounts.map((a) => accountName.get(a) ?? "");
    return { account, perLeg, amount, status, flag, payee: t.payee, payeeFolded, memo: memoFolded, accounts, lines,
      text: [payeeFolded, memoFolded, date, ...names, plain(amount, f)].join("\n") };
  };
  const entry = (t: Transaction, date: string, template: boolean): Entry => {
    const status = template ? "uncleared" : t.status;
    const source = t.transferSource as { memo?: unknown; flag_color?: unknown } | null | undefined;
    const sides = [side(t, t.accountId, false, t.amount, status, flagOf(t.flag), t.memo, date,
      t.transferAccountId ? [t.accountId, t.transferAccountId] : [t.accountId],
      t.splits.map((s, i) => line(t, s, i, 1, null, null, null)))];
    if (t.transferAccountId)
      sides.push(side(t, t.transferAccountId, false, -t.amount, template ? "uncleared" : (t.transferStatus ?? "uncleared"), flagOf(source?.flag_color),
        typeof source?.memo === "string" ? source.memo : t.memo, date, [t.transferAccountId, t.accountId], t.splits.map((s, i) => line(t, s, i, -1, null, null, null))));
    const reached: string[] = [];
    for (const s of t.splits) if (s.transferAccountId && !reached.includes(s.transferAccountId) && s.transferAccountId !== t.transferAccountId) reached.push(s.transferAccountId);
    for (const a of reached) {
      const legs = t.splits.flatMap((s, i) => {
        if (s.transferAccountId !== a) return [];
        const from = s.transferSource as { memo?: unknown; flag_color?: unknown } | null | undefined;
        return [line(t, s, i, -1, typeof from?.memo === "string" ? from.memo : t.memo, template ? "uncleared" : (s.transferStatus ?? "uncleared"), flagOf(from?.flag_color))];
      });
      sides.push(side(t, a, true, legs.reduce((n, l) => n + l.amount, 0), status, null, "", date, [a, t.accountId], legs));
    }
    // The rows the register labels (reimbursements.ts); a schedule's template pays nothing back.
    const reimbursed = !template && reimbursedOf(b, t) !== null;
    const reimbursement = !template && paysBack(b, t).length > 0;
    return { date, approved: template ? false : t.approved !== false, split: t.splits.length > 1, template, reimbursed, reimbursement, sides };
  };
  const schedules = (b.schedules ?? []).filter((s) => s.nextDate);
  return {
    f, accountName, categoryName, children,
    ids: b.transactions.map((t) => t.id),
    entries: b.transactions.map((t) => entry(t, t.date, false)),
    scheduleIds: schedules.map((s) => s.id),
    schedules: schedules.map((s) => entry(s.transaction, s.nextDate!, true)),
  };
}
type Index = ReturnType<typeof index>;

/** Dates::bounds: a preset worked out on `today`, or custom days (a month is its first or last day). */
function bounds(d: { preset: string; from?: string; to?: string }, today: string): [string | null, string | null] {
  const [y, m] = today.split("-").map(Number);
  const iso = (year: number, month: number, day: number) => {
    const date = new Date(Date.UTC(year, month - 1, day));
    return date.toISOString().slice(0, 10);
  };
  const first = (back: number) => iso(y, m - back, 1);
  const last = (back: number) => iso(y, m - back + 1, 0);
  const end = (v: string | undefined, isEnd: boolean) => {
    if (!v) return null;
    if (v.length !== 7) return v;
    const [vy, vm] = v.split("-").map(Number);
    return isEnd ? iso(vy, vm + 1, 0) : `${v}-01`;
  };
  switch (d.preset) {
    case "thisMonth": return [first(0), last(0)];
    case "lastMonth": return [first(1), last(1)];
    case "last3": return [first(2), last(0)];
    case "last6": return [first(5), last(0)];
    case "last12": return [first(11), last(0)];
    case "ytd": return [`${y}-01-01`, last(0)];
    case "lastYear": return [`${y - 1}-01-01`, `${y - 1}-12-31`];
    case "custom": return [end(d.from, false), end(d.to, true)];
    default: throw new Error(`Unknown date preset ${d.preset}.`);
  }
}

type Cond = { kind: string; scope?: string; op?: string; value?: number | string; text?: string; literal?: Literal; derived?: Derived; selector?: unknown; id?: string };
type Derived = { reimbursed: boolean; reimbursement: boolean };
/** matcher.rs `Labels::now`: the labels' words in the language, with the English. */
function labels() {
  const words = (own: string[], english: string) =>
    [...new Set([...own, english].map((w) => fold(w).trim()).filter(Boolean))];
  return {
    reimbursed: words([translate("Reimbursed"), translate("{amount} reimbursed", { amount: "" })], "Reimbursed"),
    reimbursement: words([translate("Reimbursement")], "Reimbursement"),
  };
}
function holds(op: string, a: number, v: number) {
  return op === "=" ? a === v : op === ">" ? a > v : op === "<" ? a < v : op === ">=" ? a >= v : a <= v;
}
function statusHolds(want: string, have: string) {
  return want === "unreconciled" ? have !== "reconciled" : want === have;
}
function flagHolds(want: string, have: string | null) {
  return want === "any" ? !!have : want === "none" ? !have : have === want;
}

/** The stand-in's query: what `RegisterIndex::query` and `hits` give. */
export function matchRegister(b: Budget, query: RegisterQuery, account: string, today: string, built: Index = index(b)) {
  const ix = built;
  const terms: QueryTerm[] = [];
  const literals: Literal[] = [];
  for (const t of query.terms) if (t.field === "text") read(t.value, ix.f, terms, literals); else terms.push(t);
  read(query.text, ix.f, terms, literals);
  let from: string | null = null;
  let to: string | null = null;
  if (query.dates && query.dates.preset !== "all") [from, to] = bounds(query.dates, today);
  const groups = new Map<string, Cond[]>();
  terms.forEach((t, n) => {
    let key: string = t.field;
    let c: Cond;
    switch (t.field) {
      case "payee": c = t.exact ? { kind: "payeeIs", text: t.value } : { kind: "payee", text: fold(t.value) }; break;
      case "memo": c = { kind: "memo", text: fold(t.value) }; break;
      case "account": c = t.id ? { kind: "account", id: t.id } : { kind: "accountName", text: fold(t.value) }; break;
      case "category":
        c = t.id === "__rta" ? { kind: "unassigned" } : t.id ? { kind: "category", id: t.id, selector: t.subcategory }
          : t.subcategory ? { kind: "never" } : { kind: "categoryName", text: fold(t.value) };
        break;
      case "status": c = { kind: "status", text: t.value }; break;
      case "flag": c = { kind: "flag", text: t.value.toLowerCase() }; break;
      case "approval": c = { kind: "approval" }; break;
      case "categorization": c = { kind: "needs" }; break;
      case "amount": key = `amount:${n}`; c = { kind: "amount", op: t.op, value: t.value, scope: t.scope ?? "receipt" }; break;
      case "kind":
        key = t.value === "inflow" || t.value === "outflow" ? "direction" : t.value;
        c = { kind: t.value, scope: t.scope ?? "receipt" };
        break;
      default: return;
    }
    groups.set(key, [...(groups.get(key) ?? []), c]);
  });
  const words = labels();
  const derived = (l: Literal): Derived => ({
    reimbursed: words.reimbursed.some((w) => w.includes(l.text)),
    reimbursement: words.reimbursement.some((w) => w.includes(l.text)),
  });
  const all = [...groups.values(), ...literals.map((l) => [{ kind: "literal", literal: l, derived: derived(l) }])];
  const receipt = (c: Cond, e: Entry, s: Side) => {
    switch (c.kind) {
      case "literal":
        return s.text.includes(c.literal!.text) || c.literal!.amount === Math.abs(s.amount)
          || (c.derived!.reimbursed && e.reimbursed) || (c.derived!.reimbursement && e.reimbursement);
      case "payee": return s.payeeFolded.includes(c.text!);
      case "memo": return !s.perLeg && s.memo.includes(c.text!);
      case "account": return s.accounts.includes(c.id!);
      case "accountName": return s.accounts.some((a) => (ix.accountName.get(a) ?? "").includes(c.text!));
      case "status": return !s.perLeg && statusHolds(c.text!, s.status);
      case "flag": return !s.perLeg && flagHolds(c.text!, s.flag);
      case "approval": return !e.approved;
      case "amount": return c.scope === "receipt" && holds(c.op!, Math.abs(s.amount), c.value as number);
      case "split": return e.split;
      case "inflow": return c.scope === "receipt" && s.amount > 0;
      case "outflow": return c.scope === "receipt" && s.amount < 0;
      default: return false;
    }
  };
  const onLines = (c: Cond, s: Side) =>
    c.kind === "status" || c.kind === "flag" ? s.perLeg
      : !(c.kind === "never" || c.kind === "approval" || c.kind === "split" || ((c.kind === "amount" || c.kind === "inflow" || c.kind === "outflow") && c.scope === "receipt"));
  const onLine = (c: Cond, s: Side, l: Line) => {
    switch (c.kind) {
      case "literal": return l.text.includes(c.literal!.text) || c.literal!.amount === Math.abs(l.amount);
      case "payee": return l.payeeFolded.includes(c.text!);
      case "payeeIs": return (l.payee ?? s.payee) === c.text;
      case "memo": return l.memo.includes(c.text!);
      case "account": return l.peer === c.id;
      case "accountName": return !!l.peer && (ix.accountName.get(l.peer) ?? "").includes(c.text!);
      case "category": {
        if (l.category !== c.id) return false;
        const sel = c.selector as { mode: string; id?: string } | undefined;
        return !sel || (sel.mode === "none" ? !l.child : !!l.child && l.child === sel.id);
      }
      case "unassigned": return l.unassigned;
      case "categoryName":
        return (!!l.category && (ix.categoryName.get(l.category) ?? "").includes(c.text!)) || (!!l.child && fold(ix.children.get(l.child)?.name ?? "").includes(c.text!));
      // Any date, and schedules too: a count's own list adds its day and leaves schedules out.
      case "needs": return l.needs;
      case "status": return !!l.status && statusHolds(c.text!, l.status);
      case "flag": return s.perLeg && flagHolds(c.text!, l.flag);
      case "amount": return c.scope === "split" && holds(c.op!, Math.abs(l.amount), c.value as number);
      case "transfer": return l.transfer;
      case "inflow": return c.scope === "split" && l.amount > 0;
      case "outflow": return c.scope === "split" && l.amount < 0;
      default: return false;
    }
  };
  // On All accounts, the group naming accounts (an account chip or `account:`): a receipt that
  // doesn't match on its own side is also read on theirs (matcher.rs `Compiled::named`).
  const named: Cond[] | undefined = account ? undefined : all.find((g) => g.some((c) => c.kind === "account" || c.kind === "accountName"));
  /** Whether the query names this account (All accounts only; `Compiled::names`). */
  const names = (id: string) =>
    !!named?.some((c) => (c.kind === "account" ? c.id === id : c.kind === "accountName" && (ix.accountName.get(id) ?? "").includes(c.text!)));
  const match = (e: Entry): { side: Side; lines: number[] | null } | null => {
    if ((from && e.date < from) || (to && e.date > to)) return null;
    const s = account ? e.sides.find((x) => x.account === account) : e.sides[0];
    if (!s) return null;
    const found = onSide(e, s);
    if (found || !named) return found;
    // All accounts with an account named: the receipt on that account's side, with that side's
    // lines as its matched ones (a whole match there is its lines, not every line of the receipt).
    for (const other of e.sides.slice(1)) {
      if (!names(other.account)) continue;
      const there = onSide(e, other);
      if (there) return { side: there.side, lines: there.lines ?? (other.lines.length !== s.lines.length ? other.lines.map((l) => l.ordinal) : null) };
    }
    return null;
  };
  /** The match on one side of `e` (matcher.rs `on_side`): its matched lines, null for all of them. */
  const onSide = (e: Entry, s: Side): { side: Side; lines: number[] | null } | null => {
    const open: Cond[][] = [];
    for (const g of all) {
      if (g.some((c) => receipt(c, e, s))) continue;
      if (!g.some((c) => onLines(c, s))) return null;
      open.push(g);
    }
    if (!open.length) return { side: s, lines: null };
    const candidates = s.lines.length ? s.lines : [{ ordinal: 0, amount: s.amount, category: null, child: null, unassigned: false, needs: false, peer: null,
      transfer: s.accounts.length > 1, payee: null, payeeFolded: "", memo: "", text: "", status: null, flag: null }];
    const matched = candidates.filter((l) => open.every((g) => g.some((c) => onLine(c, s, l)))).map((l) => l.ordinal);
    if (!matched.length) return null;
    if (!s.lines.length) return { side: s, lines: [] };
    return { side: s, lines: matched.length === s.lines.length ? null : matched };
  };
  const run = (entries: Entry[], ids: string[]) => {
    const hits: { id: string; lines: string[]; index: number; partial: number[] | null; perLeg: boolean; count: number }[] = [];
    entries.forEach((e, i) => {
      const m = match(e);
      if (m) hits.push({ id: ids[i], index: i, partial: m.lines, perLeg: m.side.perLeg, count: m.lines?.length ?? m.side.lines.length,
        lines: (m.lines ?? m.side.lines.map((l) => l.ordinal)).map((o) => `${ids[i]}:${o}`) });
    });
    return hits;
  };
  const receipts = run(ix.entries, ix.ids);
  return {
    count: receipts.length,
    // The register's own rows for legs: an account's register only.
    receivingRows: account ? receipts.filter((h) => h.perLeg).reduce((n, h) => n + h.count, 0) : 0,
    hits: receipts,
    schedules: run(ix.schedules, ix.scheduleIds),
  };
}

const bits = (indices: number[], length: number) => {
  const bytes = new Uint8Array(Math.ceil(length / 8));
  for (const i of indices) bytes[i >> 3] |= 1 << (i & 7);
  return btoa(String.fromCharCode(...bytes));
};
/**
 * A stand-in for the engine's register reads. By default it also answers at once (`now`), so a
 * test sees a register filtered in the same act as the typing; `{ later: true }` answers only
 * through promises, as the engine does, for tests of the loading and stale states.
 */
export function registerStandIn(options: { later?: boolean } = {}): RegisterReads & { prepared: number } {
  const open = new Map<string, { budget: Budget; built: Index; ids: string[] }>();
  const byBudget = new WeakMap<Budget, RegisterPrepared>();
  let next = 0;
  const prepareNow = (budget: Budget): RegisterPrepared => {
    const known = byBudget.get(budget);
    if (known && open.has(known.handle)) return known;
    const built = index(budget);
    const handle = `register-${++next}`;
    open.set(handle, { budget, built, ids: built.ids });
    reads.prepared++;
    const prepared = { handle, revision: String(next), count: built.ids.length, ids: built.ids, schedules: built.scheduleIds };
    byBudget.set(budget, prepared);
    return prepared;
  };
  const queryNow = (handle: string, query: RegisterQuery, account: string, today: string): RegisterMatches => {
    const found = open.get(handle);
    if (!found) throw new Error(`REGISTER_NO_INDEX: ${handle}`);
    const m = matchRegister(found.budget, query, account, today, found.built);
    const lines = (hits: typeof m.hits) => Object.fromEntries(hits.filter((h) => h.partial).map((h) => [String(h.index), h.partial!]));
    return {
      handle,
      count: m.count,
      receivingRows: m.receivingRows,
      members: bits(m.hits.map((h) => h.index), found.built.ids.length),
      lines: lines(m.hits),
      scheduleCount: m.schedules.length,
      scheduleMembers: bits(m.schedules.map((h) => h.index), found.built.scheduleIds.length),
      scheduleLines: lines(m.schedules),
    };
  };
  const reads: RegisterReads & { prepared: number } = {
    prepared: 0,
    prepare: async (budget: Budget) => prepareNow(budget),
    query: async (handle, query, account, today) => queryNow(handle, query, account, today),
    release: (handle: string) => void open.delete(handle),
    ...(options.later ? {} : { now: { prepare: prepareNow, query: queryNow } }),
  };
  return reads;
}
