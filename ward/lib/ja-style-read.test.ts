// TypeScript の読み。`comment-diff` が使うコメント・テンプレートの範囲と、`ja-style` の本文の読みを確かめる。
import { deepStrictEqual } from "node:assert";
import { test } from "node:test";

import { type TypeScriptRange, typescriptProse, typescriptRead } from "./ja-style-read.ts";

/** 範囲の文字列。 */
function rangeText(source: string, range: TypeScriptRange): string {
  return Array.from(source).slice(range.start, range.end).join("");
}

/** コメントの文字列の並び。 */
function commentTexts(source: string): readonly string[] {
  return typescriptRead(source).comments.map((range) => rangeText(source, range));
}

await test("typescript comment ranges hold the markers and skip strings", () => {
  const source = 'const a = "// 文字列"; // 注\n/* ブロック */\nconst b = `/x/`;\n';
  deepStrictEqual(commentTexts(source), ["// 注", "/* ブロック */"]);
  deepStrictEqual(typescriptRead(source).errors, []);
});

await test("typescript template ranges are the text outside the substitutions", () => {
  const source = "const t = `a\n\n${/* 古い */ x}\n`;\n";
  const read = typescriptRead(source);
  deepStrictEqual(
    read.templates.map((range) => rangeText(source, range)),
    ["a\n\n", "\n"],
  );
  // テンプレートの式の中のブロックコメントはコメント。
  deepStrictEqual(
    read.comments.map((range) => rangeText(source, range)),
    ["/* 古い */"],
  );
});

await test("a regular expression inside a substitution closes the template", () => {
  // `${}` の中の正規表現が `\//` で終わっても行コメントと読まない。テンプレートは閉じ、その後のコメントを読む。
  const source = 'const r = `review/${branch.replace(/^session\\//u, "")}`;\n// 注\n';
  deepStrictEqual(commentTexts(source), ["// 注"]);
  deepStrictEqual(typescriptRead(source).errors, []);
});
await test("a negated regular expression is read as a regular expression", () => {
  // `return !/…/` の `/` は正規表現。中の `/*` をコメントの始まりと読まない。
  const source = "function f(s) {\n  return !/[/*]/.test(s) && one;\n}\n// 注\n";
  deepStrictEqual(commentTexts(source), ["// 注"]);
  deepStrictEqual(typescriptRead("return !/a\\//.test(s) && one;\n").comments, []);
  // 式に続く `!` は非 null の印で、その後の `/` は除算。
  deepStrictEqual(commentTexts("const r = x! / y; // 注\n"), ["// 注"]);
});
await test("typescript unclosed comments strings and templates are errors", () => {
  deepStrictEqual(typescriptRead('const a = "x;\n').errors, ["line 1: Unterminated string"]);
  deepStrictEqual(typescriptRead("/* 注\n").errors, ["line 1: Unterminated multiline comment"]);
  deepStrictEqual(typescriptRead("const a = 1;\n\n/* 注\n").errors, [
    "line 3: Unterminated multiline comment",
  ]);
  deepStrictEqual(typescriptRead("const a = 1;\nconst t = `x;\n").errors, [
    "line 2: Unterminated string",
  ]);
});

await test("typescript prose is the comment bodies only", () => {
  const prose = typescriptProse([
    "const a = 1; // 注",
    "/* ブロック",
    "続き */",
    "const t = `// 本文`;",
    "/// 説明",
    "//! 説明",
  ]);
  deepStrictEqual(
    [...prose.entries()],
    [
      [1, " 注"],
      [2, " ブロック"],
      [3, "続き "],
      [5, " 説明"],
      [6, " 説明"],
    ],
  );
});

await test("typescript prose reads a regex after return and keeps the comment after it", () => {
  const prose = typescriptProse(["  return /[/*]/;", "  // 注"]);
  deepStrictEqual([...prose.entries()], [[2, " 注"]]);
});
