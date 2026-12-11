// Every translated catalog against the code: every string the code translates has a translation,
// and every catalog entry fits its English source.
import { describe, expect, it, vi } from "vitest";
import ts from "typescript";
import { ar } from "./ar";
import { es } from "./es";
import { de } from "./de";
import { fr } from "./fr";
import { ptBR } from "./pt-BR";
import { ja } from "./ja";
import { ko } from "./ko";
import { it as itCatalog } from "./it";
import { tr } from "./tr";
import { pl } from "./pl";
import { ru } from "./ru";
import { zhHans } from "./zh-Hans";
import { zhHant } from "./zh-Hant";
import type { Catalog, Language, PluralForms } from "./index";

type Fs = {
  readdirSync(path: string, options: { withFileTypes: true }): { name: string; isDirectory(): boolean }[];
  readFileSync(path: string, encoding: "utf8"): string;
};
const fs = await vi.importActual<Fs>("node:fs");

const AR_FORMS = ["zero", "one", "two", "few", "many", "other"] as const;
const SLAVIC_FORMS = ["one", "few", "many", "other"] as const;
const ONE_OTHER = ["one", "other"] as const;
const OTHER_ONLY = ["other"] as const;

type LangSpec = {
  code: Exclude<Language, "en">;
  name: string;
  catalog: Catalog;
  forms: readonly (keyof PluralForms)[];
  zeroUsesOne?: boolean;
  oneNeedsCount?: boolean;
};

const CATALOGS: LangSpec[] = [
  { code: "ar", name: "Arabic", catalog: ar, forms: AR_FORMS },
  { code: "es", name: "Spanish", catalog: es, forms: ONE_OTHER },
  { code: "de", name: "German", catalog: de, forms: ONE_OTHER },
  { code: "fr", name: "French", catalog: fr, forms: ONE_OTHER, zeroUsesOne: true },
  { code: "pt-BR", name: "Brazilian Portuguese", catalog: ptBR, forms: ONE_OTHER, zeroUsesOne: true },
  { code: "ja", name: "Japanese", catalog: ja, forms: OTHER_ONLY },
  { code: "ko", name: "Korean", catalog: ko, forms: OTHER_ONLY },
  { code: "it", name: "Italian", catalog: itCatalog, forms: ONE_OTHER },
  { code: "tr", name: "Turkish", catalog: tr, forms: ONE_OTHER },
  { code: "pl", name: "Polish", catalog: pl, forms: SLAVIC_FORMS },
  { code: "ru", name: "Russian", catalog: ru, forms: SLAVIC_FORMS, oneNeedsCount: true },
  { code: "zh-Hans", name: "Simplified Chinese", catalog: zhHans, forms: OTHER_ONLY },
  { code: "zh-Hant", name: "Traditional Chinese", catalog: zhHant, forms: OTHER_ONLY },
];

/** The app's own source files (not tests, not the catalog), from the desktop folder the tests run in. */
function sources(dir = "src"): { name: string; text: string }[] {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = `${dir}/${entry.name}`;
    if (entry.isDirectory()) return entry.name === "i18n" ? [] : sources(path);
    if (!/\.tsx?$/.test(entry.name) || /\.test\.|\.d\.ts$/.test(entry.name)) return [];
    return [{ name: path, text: fs.readFileSync(path, "utf8") }];
  });
}

type Use = { key: string; plural: boolean; where: string };
/** Every literal key passed to t, tc, msg, msgc (strings) and tn, tnc (plurals). */
function uses(): { found: Use[]; dynamic: string[] } {
  const found: Use[] = [];
  const dynamic: string[] = [];
  for (const file of sources()) {
    const sf = ts.createSourceFile(file.name, file.text, ts.ScriptTarget.Latest, true, file.name.endsWith("x") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
    const literal = (n: ts.Node | undefined) =>
      n && (ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n)) ? n.text : null;
    const visit = (node: ts.Node) => {
      if (ts.isCallExpression(node) && ts.isIdentifier(node.expression)) {
        const name = node.expression.text;
        const args = node.arguments;
        const where = `${file.name}:${sf.getLineAndCharacterOfPosition(node.getStart()).line + 1}`;
        const keyArgs: Record<string, number[]> = { t: [0], msg: [0], tc: [1], msgc: [1], tn: [1, 2], tnc: [2, 3] };
        for (const i of keyArgs[name] ?? []) if (args[i] && ts.isTemplateExpression(args[i])) dynamic.push(where);
        const context = name === "tc" || name === "msgc" || name === "tnc" ? literal(args[0]) : null;
        const withContext = (key: string | null) => (key === null ? null : context === null ? key : `${key} (${context})`);
        if (name === "t" || name === "msg" || name === "tc" || name === "msgc") {
          const key = withContext(literal(args[context === null ? 0 : 1]));
          if (key !== null) found.push({ key, plural: false, where });
        }
        if (name === "tn" || name === "tnc") {
          const key = withContext(literal(args[name === "tn" ? 2 : 3]));
          if (key !== null) found.push({ key, plural: true, where });
        }
      }
      ts.forEachChild(node, visit);
    };
    visit(sf);
  }
  return { found, dynamic };
}

const placeholders = (text: string) => new Set([...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]));
const sorted = (set: Set<string>) => [...set].sort();
const { found, dynamic } = uses();

describe("translated catalogs", () => {
  it("finds the app's strings and only uses literal keys", () => {
    expect(found.length).toBeGreaterThan(1500);
    expect(found.some((u) => u.key === "Save" && !u.plural)).toBe(true);
    expect(found.some((u) => u.key === "{count} transactions" && u.plural)).toBe(true);
    expect(dynamic).toEqual([]);
  });

  for (const { code, name, catalog, forms, zeroUsesOne, oneNeedsCount } of CATALOGS) {
    describe(`${name} (${code})`, () => {
      it("translates every string the code uses and has nothing unused", () => {
        const missing = found.filter((u) => !(u.key in catalog)).map((u) => `${u.where} ${JSON.stringify(u.key)}`);
        expect(missing).toEqual([]);
        const used = new Set(found.map((u) => u.key));
        expect(Object.keys(catalog).filter((key) => !used.has(key))).toEqual([]);
      });

      it("has plural forms exactly where the code counts", () => {
        const wrong = found
          .filter((u) => u.key in catalog && (typeof catalog[u.key] === "object") !== u.plural)
          .map((u) => `${u.where} ${JSON.stringify(u.key)} ${u.plural ? "needs plural forms" : "is not a count"}`);
        expect(wrong).toEqual([]);
      });

      it("has no empty translations, keeps placeholders, and covers required plural forms", () => {
        const problems: string[] = [];
        for (const [key, entry] of Object.entries(catalog)) {
          const english = placeholders(key);
          if (typeof entry === "string") {
            if (!entry.trim()) problems.push(`empty: ${key}`);
            else if (sorted(placeholders(entry)).join() !== sorted(english).join()) problems.push(`placeholders: ${key} -> ${entry}`);
            continue;
          }
          for (const form of forms) {
            const text = (entry as PluralForms)[form];
            if (!text?.trim()) {
              problems.push(`empty ${form}: ${key}`);
              continue;
            }
            const got = placeholders(text);
            const allowDropCount =
              code === "ar"
                ? ["zero", "one", "two"].includes(form)
                : !zeroUsesOne && !oneNeedsCount && form === "one";
            const needed = [...english].filter((n) => n !== "count" || !allowDropCount);
            const extra = [...got].filter((n) => !english.has(n));
            if (extra.length || needed.some((n) => !got.has(n))) problems.push(`placeholders (${form}): ${key} -> ${text}`);
          }
        }
        expect(problems).toEqual([]);
      });
    });
  }

  it("writes Arabic punctuation, not English, between Arabic words", () => {
    const english = Object.entries(ar)
      .flatMap(([key, entry]) => (typeof entry === "string" ? [[key, entry]] : Object.values(entry).map((text) => [key, text])))
      .filter(([, text]) => /[؀-ۿ] ?[,;?]|[,;?] ?[؀-ۿ]/.test(text))
      .map(([key, text]) => `${key} -> ${text}`);
    expect(english).toEqual([]);
  });
});
