// `ja-style` の行の幅と文の数のテスト。
//
// 期待値は手で数えた値で書く。全角は2桁、ほかは1桁、タブは4桁。
import assert from "node:assert/strict";
import { test } from "node:test";

import {
  charWidth,
  displayWidth,
  isWideCodePoint,
  sentenceBreakPositions,
  sentenceCount,
  widthFinding,
} from "./ja-style-width.ts";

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

await test("a period at the end of the line does not separate sentences", () => {
  assert.equal(sentenceCount("a。"), 1);
  assert.equal(sentenceCount("a。 "), 1);
  assert.equal(sentenceCount("a。b。"), 2);
  assert.equal(sentenceCount("a。b"), 2);
  assert.equal(sentenceCount("a。b。c。"), 3);
});

await test("a period inside parentheses or quotes is not a separator", () => {
  assert.equal(sentenceCount("a。（b。c）d。"), 2);
  assert.equal(sentenceCount("a。「b。c」d。"), 2);
  assert.equal(sentenceCount("a。`b。c`d。"), 2);
  assert.equal(sentenceCount("（a。b。c）。"), 1);
  assert.equal(sentenceCount("「a。b。c」"), 1);
  // 入れ子の「」は外側が閉じるまでを中とする。
  assert.equal(sentenceCount("a。「b「c」d。e」f。"), 2);
});

await test("a period inside a half-width parenthesis is not a separator", () => {
  assert.equal(sentenceCount("a。(b。c)d。"), 2);
  assert.equal(sentenceCount("(a。b。c)。"), 1);
});

await test("a separator inside an unclosed quote or parenthesis is not counted", () => {
  assert.equal(sentenceCount("a「b。c"), 1);
  assert.equal(sentenceCount("a（b。c"), 1);
});

await test("the sentence boundaries are the positions of the separators", () => {
  assert.deepEqual(sentenceBreakPositions("a。b。c。"), [1, 3]);
  assert.deepEqual(sentenceBreakPositions("a。（b。c）d。"), [1]);
  assert.deepEqual(sentenceBreakPositions("a。b"), [1]);
});

await test("a line of 150 columns may hold two sentences", () => {
  assert.equal(widthFinding(`${"a".repeat(145)}。a。`), undefined);
});

await test("a line of 151 columns may hold only one sentence", () => {
  assert.deepEqual(widthFinding(`${"a".repeat(146)}。a。`), {
    width: 151,
    sentences: 2,
    kind: "width-150",
  });
  assert.equal(widthFinding(`${"a".repeat(149)}。`), undefined);
});

await test("a line wider than 150 columns with two sentences is a violation", () => {
  assert.deepEqual(widthFinding(`${"a".repeat(195)}。a。`), {
    width: 200,
    sentences: 2,
    kind: "width-150",
  });
});

await test("a line of 201 columns is a violation even with one sentence", () => {
  assert.deepEqual(widthFinding(`${"a".repeat(199)}。`), {
    width: 201,
    sentences: 1,
    kind: "width-200",
  });
  assert.deepEqual(widthFinding(`${"a".repeat(196)}。a。`), {
    width: 201,
    sentences: 2,
    kind: "width-200",
  });
});

await test("the sentences of a closed block comment come from the prose", () => {
  const line = ` * ${"あ".repeat(80)}。 */`;
  assert.equal(displayWidth(line), 168);
  // 閉じる印の前の「。」は行末として数えない。
  assert.equal(widthFinding(line, ` ${"あ".repeat(80)}。 `), undefined);
  // 本文を渡さなければ、閉じる印の後ろに字があるので区切りと読む。
  assert.deepEqual(widthFinding(line), { width: 168, sentences: 2, kind: "width-150" });
});

await test("a line with a url skips only the 200-column check", () => {
  const one = `https://example.invalid/${"a".repeat(175)}。`;
  assert.equal(displayWidth(one), 201);
  assert.equal(widthFinding(one), undefined);
  const two = `https://example.invalid/${"a".repeat(172)}。a。`;
  assert.equal(displayWidth(two), 201);
  assert.deepEqual(widthFinding(two), { width: 201, sentences: 2, kind: "width-150" });
});
