import { expect, it } from "vitest";
import { arcsBetween } from "./Charts";

const slice = (key: string) => ({ key, label: key, value: 1, color: "red" });
const arc = (key: string, a0: number, a1: number) => ({ s: slice(key), a0, a1 });
const ends = (arcs: { s: { key: string }; a0: number; a1: number }[]) => arcs.map((a) => [a.s.key, +a.a0.toFixed(3), +a.a1.toFixed(3)]);

it("moves a ring's slices to new figures without any crossing another", () => {
  // Bills grows, Food goes, Fun comes: each keeps its place in the one order.
  const from = [arc("bills", 0, 2), arc("food", 2, 4), arc("home", 4, 6)];
  const to = [arc("bills", 0, 3), arc("home", 3, 5), arc("fun", 5, 6)];
  expect(ends(arcsBetween(from, to, 0))).toEqual([["bills", 0, 2], ["food", 2, 4], ["home", 4, 6], ["fun", 6, 6]]);
  // Halfway, Food is closing where it was and Fun opening where it goes; each starts where the one before ends.
  const half = arcsBetween(from, to, 0.5);
  expect(ends(half)).toEqual([["bills", 0, 2.5], ["food", 2.5, 3.5], ["home", 3.5, 5.5], ["fun", 5.5, 6]]);
  half.slice(1).forEach((a, i) => expect(a.a0).toBeCloseTo(half[i].a1));
  // At the end, the new figures as they are.
  expect(arcsBetween(from, to, 1)).toBe(to);
});
