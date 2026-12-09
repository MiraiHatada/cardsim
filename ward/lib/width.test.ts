// 端末に出す字の幅のテスト。
//
// 期待値は手で数えた値で書く。全角は2桁、ほかは1桁、タブは4桁。
import assert from "node:assert/strict";
import { test } from "node:test";

import { charWidth, displayWidth, isWideCodePoint } from "./width.ts";

await test("full-width characters count as two columns", () => {
  assert.equal(displayWidth("あa"), 3);
  assert.equal(displayWidth("。"), 2);
  assert.equal(displayWidth("Ａ"), 2);
  assert.equal(displayWidth("ｱ"), 1);
  assert.equal(displayWidth("😀"), 2);
  assert.equal(displayWidth("𠮟"), 2);
});

await test("ambiguous-width characters count as one column", () => {
  assert.equal(displayWidth("—"), 1);
  assert.equal(displayWidth("①"), 1);
  assert.equal(displayWidth("・"), 2);
});

await test("a tab counts as four columns", () => {
  assert.equal(displayWidth("\ta"), 5);
  assert.equal(charWidth("\t"), 4);
});

await test("the wide ranges are read by code point", () => {
  assert.equal(isWideCodePoint(0x1100), true);
  assert.equal(isWideCodePoint(0x115f), true);
  assert.equal(isWideCodePoint(0x1160), false);
  assert.equal(isWideCodePoint(0x3042), true);
  assert.equal(isWideCodePoint(0xff01), true);
  assert.equal(isWideCodePoint(0xff61), false);
  assert.equal(isWideCodePoint(0x20000), true);
});
