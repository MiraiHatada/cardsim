// 行の分け方。子のプロセスの出力と、取得したデータの本文の両方がこれを使う。
import { deepStrictEqual } from "node:assert";
import { test } from "node:test";

import { linesOf } from "./text.ts";

/** LFで切り、最後の改行の後の空行は作らない。 */
await test("lines end at the newlines and no empty line follows the last", () => {
  deepStrictEqual(linesOf("a\nb\n"), ["a", "b"]);
  deepStrictEqual(linesOf("a\nb"), ["a", "b"]);
  deepStrictEqual(linesOf(""), []);
  deepStrictEqual(linesOf("\n"), [""]);
  deepStrictEqual(linesOf("a\n\nb\n"), ["a", "", "b"]);
});

/** `\r\n` の `\r` は行に残さない。 */
await test("a CR before the LF is dropped", () => {
  deepStrictEqual(linesOf("a\r\nb\r\n"), ["a", "b"]);
  deepStrictEqual(linesOf("a\rb"), ["a\rb"]);
});
