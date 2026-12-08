// The runs of a cell formatted in parts, as its text is edited.
import { expect, test } from "bun:test";
import { formatRuns, lookAt, lookRuns, runsAfterEdit, tidyRuns, type Run } from "../src/grid/rich-edit";

const runs: Run[] = [{ t: "Số tiền: " }, { t: "1.000", b: true }, { t: " đồng" }];
const before = "Số tiền: 1.000 đồng";

test("typed text takes the look of the text before it", () => {
  expect(runsAfterEdit(runs, before, "Số tiền: 1.000.000 đồng")).toEqual([{ t: "Số tiền: " }, { t: "1.000.000", b: true }, { t: " đồng" }]);
  expect(runsAfterEdit(runs, before, "Số tiền: 1.000 đồng VN")).toEqual([{ t: "Số tiền: " }, { t: "1.000", b: true }, { t: " đồng VN" }]);
});

test("at the start, typed text takes the look of what follows", () => {
  const bold: Run[] = [{ t: "Lưu ý", b: true }, { t: ": hạn chót" }];
  expect(runsAfterEdit(bold, "Lưu ý: hạn chót", "* Lưu ý: hạn chót")).toEqual([{ t: "* Lưu ý", b: true }, { t: ": hạn chót" }]);
});

test("deleting keeps the looks of what is left", () => {
  expect(runsAfterEdit(runs, before, "Số tiền: 1 đồng")).toEqual([{ t: "Số tiền: " }, { t: "1", b: true }, { t: " đồng" }]);
  expect(runsAfterEdit(runs, before, "Số tiền: đồng")).toEqual([{ t: "Số tiền: " }, { t: "đồng" }]);
});

test("replacing across runs takes the look of the first", () => {
  expect(runsAfterEdit(runs, before, "Số tiền: 2 USD")).toEqual([{ t: "Số tiền: " }, { t: "2 USD", b: true }]);
});

test("runs that all look like the cell are no formatting", () => {
  expect(tidyRuns([{ t: "a" }, { t: "" }, { t: "b" }])).toBeNull();
  expect(tidyRuns([{ t: "a", b: true }, { t: "b", b: true }, { t: "c" }])).toEqual([{ t: "ab", b: true }, { t: "c" }]);
});

test("a mark goes on the selected part, and off when all of it has it", () => {
  const plain: Run[] = [{ t: "Nội dung chi tiết" }];
  const bold = formatRuns(plain, 0, 8, "b", {});
  expect(bold).toEqual([{ t: "Nội dung", b: true }, { t: " chi tiết" }]);
  expect(formatRuns(bold, 4, 8, "b", {})).toEqual([{ t: "Nội ", b: true }, { t: "dung chi tiết" }]);
  // Part bold: the whole selection becomes bold.
  expect(formatRuns(bold, 4, 12, "b", {})).toEqual([{ t: "Nội dung chi", b: true }, { t: " tiết" }]);
  // All of it, part bold: all bold; again: no formatting left.
  const all = formatRuns(bold, 0, 17, "b", {});
  expect(all).toEqual([{ t: "Nội dung chi tiết", b: true }]);
  expect(formatRuns(all, 0, 17, "b", {})).toEqual([{ t: "Nội dung chi tiết" }]);
});

test("in a bold cell, a part is made not bold", () => {
  expect(formatRuns([{ t: "abc" }], 1, 2, "b", { b: 1 })).toEqual([{ t: "a" }, { t: "b", b: false }, { t: "c" }]);
  expect(formatRuns([{ t: "a" }, { t: "b", b: false }, { t: "c" }], 0, 3, "b", { b: 1 })).toEqual([{ t: "abc" }]);
});

test("a colour, size or font goes on the selected part; the cell's own is none", () => {
  const red = lookRuns([{ t: "Tổng: 100" }], 6, 9, { key: "fc", value: "#ff0000" }, {});
  expect(red).toEqual([{ t: "Tổng: " }, { t: "100", fc: "#ff0000" }]);
  expect(lookRuns(red, 6, 9, { key: "fc", value: "#000000" }, {})).toEqual([{ t: "Tổng: 100" }]);
  expect(lookRuns(red, 0, 4, { key: "sz", value: 14 }, { sz: 11 })).toEqual([{ t: "Tổng", sz: 14 }, { t: ": " }, { t: "100", fc: "#ff0000" }]);
});

test("the look at a point is the run's over the cell's", () => {
  const runs: Run[] = [{ t: "ab" }, { t: "cd", b: true, fc: "#ff0000" }];
  expect(lookAt(runs, 0, { sz: 12 })).toEqual({ sz: 12 });
  expect(lookAt(runs, 2, { sz: 12 })).toEqual({ sz: 12, b: 1, fc: "#ff0000" });
  expect(lookAt(runs, 4, {})).toEqual({ b: 1, fc: "#ff0000" });
});
