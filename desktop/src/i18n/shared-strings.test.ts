// shared/strings/ is the one catalog of every app's words: the desktop reads it itself (index.ts),
// and Android's res/values*/strings.xml and iOS's Localizable.xcstrings are written from it. This
// fails when an app's files hold a string the source lacks or a different text, or a translation
// breaks an app's placeholder, plural or Arabic rules. `node scripts/strings.mjs write` fixes what it
// can; docs/LOCALIZATION.md says how to add, change and remove a string.
import { expect, it } from "vitest";
import { check } from "../../../scripts/strings.mjs";

it("every app's files agree with shared/strings", () => {
  expect(check()).toEqual([]);
});
