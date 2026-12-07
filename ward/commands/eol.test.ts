// `ward eol` の判定。外部のプロセスは起こさず、記録した中身の見本を読む。
import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { test } from "node:test";

import { check, nulSeparated, writeReport } from "./eol.ts";

/** パスと中身の組を検査し、終了コードと報告を返す。 */
function runOn(files: readonly (readonly [string, Buffer])[]): {
  readonly code: number;
  readonly text: string;
} {
  return writeReport(check(files.map(([path, bytes]) => ({ path, bytes }))));
}

/** 改行なしで終わるファイル1つが見つかる。改行で終わるもの・空のもの・NULを含むもの・CRLFで終わるものは数えない。 */
await test("a tracked file without a final newline is reported", () => {
  const { code, text } = runOn([
    ["no-newline.txt", Buffer.from("text")],
    ["with-newline.txt", Buffer.from("text\n")],
    ["empty.txt", Buffer.from("")],
    ["image.bin", Buffer.from("text\0more")],
    ["crlf.txt", Buffer.from("text\r\n")],
  ]);
  strictEqual(code, 1, text);
  ok(text.includes("no-newline.txt: no newline"), text);
  ok(!text.includes("with-newline.txt"), text);
  ok(!text.includes("empty.txt"), text);
  ok(!text.includes("image.bin"), text);
  ok(!text.includes("crlf.txt"), text);
  ok(text.includes("add a newline"), text);
});

/** 改行で終わるファイルだけなら通る。 */
await test("a newline at the end passes", () => {
  const { code, text } = runOn([["text.txt", Buffer.from("text\n")]]);
  strictEqual(code, 0, text);
  ok(text.includes("every tracked text file"), text);
});

/** `git ls-files -z` の出力から追跡するファイルを読む。非ASCIIのパスも引用されずにそのまま来る。 */
await test("the tracked files are read from the nul separated list", () => {
  deepStrictEqual(nulSeparated("text.txt\0検査/日本語.md\0"), ["text.txt", "検査/日本語.md"]);
  deepStrictEqual(nulSeparated(""), []);
});

/** 各制御文字が行と桁とともに落ちる。2行目の文字で行と桁の両方を確かめる。 */
await test("control characters are reported with line and column", () => {
  const { code, text } = runOn([
    ["backspace.txt", Buffer.from("a\x08b\n")],
    ["bell.txt", Buffer.from("head\nxxa\x07b\n")],
    ["escape.txt", Buffer.from("a\x1bb\n")],
    ["delete.txt", Buffer.from("a\x7fb\n")],
  ]);
  strictEqual(code, 1, text);
  ok(text.includes("backspace.txt:1:2: control character U+0008"), text);
  ok(text.includes("bell.txt:2:4: control character U+0007"), text);
  ok(text.includes("escape.txt:1:2: control character U+001B"), text);
  ok(text.includes("delete.txt:1:2: control character U+007F"), text);
  ok(text.includes("4 disallowed control character(s)"), text);
  ok(!text.includes("no newline"), text);
});

/** タブ・LF・CRLFは通る。 */
await test("tabs line feeds and crlf pass", () => {
  const { code, text } = runOn([
    ["tabs.txt", Buffer.from("a\tb\tc\n")],
    ["line-feeds.txt", Buffer.from("a\nb\n")],
    ["crlf.txt", Buffer.from("a\r\nb\r\n")],
  ]);
  strictEqual(code, 0, text);
  ok(text.includes("every tracked text file"), text);
});

/** 改行の前でないCRは落ちる。末尾のCRは改行の欠けとしても数える。 */
await test("a carriage return without a line feed is reported", () => {
  const { code, text } = runOn([
    ["stray.txt", Buffer.from("a\rb\n")],
    ["trailing.txt", Buffer.from("a\r")],
  ]);
  strictEqual(code, 1, text);
  ok(text.includes("stray.txt:1:2: control character U+000D"), text);
  ok(text.includes("trailing.txt:1:2: control character U+000D"), text);
  ok(text.includes("2 disallowed control character(s)"), text);
  ok(text.includes("1 file(s) do not end with a newline"), text);
});

/** NULを含むファイルは見ない（制御文字も改行の欠けも数えない）。 */
await test("a file with a nul byte is ignored", () => {
  const { code, text } = runOn([["binary.bin", Buffer.from("\x08a\r\0")]]);
  strictEqual(code, 0, text);
  ok(text.includes("every tracked text file"), text);
});
