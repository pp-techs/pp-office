// Where pages break, from the blocks' measured places. `bun test unit`.
import { expect, test } from "bun:test";
import { paginate, type Measured } from "../src/text/pages";

/** Blocks of these heights one under the other, with no space between. */
const stack = (heights: number[], breakAfter: number[] = []): Measured[] => {
  let y = 0;
  return heights.map((h, i) => ({ pos: i, top: y, bottom: (y += h), after: 0, inset: 0, breaks: breakAfter.includes(i) }));
};

test("a block that would cross the bottom of a page starts the next one", () => {
  expect(paginate(stack([60, 30, 30]), 100, 3)).toEqual({ gaps: [{ pos: 2, rest: 10, inset: 0, cut: 0 }], end: 70 });
});

test("a block taller than a page keeps its page, which grows", () => {
  expect(paginate(stack([250, 30]), 100, 2)).toEqual({ gaps: [{ pos: 1, rest: -150, inset: 0, cut: 0 }], end: 70 });
});

test("a page break ends its page, also at the very end", () => {
  expect(paginate(stack([20, 20], [0]), 100, 2).gaps).toEqual([{ pos: 1, rest: 80, inset: 0, cut: 0 }]);
  expect(paginate(stack([20], [0]), 100, 9)).toEqual({ gaps: [{ pos: 9, rest: 80, inset: 0, cut: 0 }], end: 100 });
});
