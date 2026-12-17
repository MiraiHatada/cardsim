// Rust の字句の読み。`refs` と `data-tests` の判定に効く見本で確かめる。
import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { test } from "node:test";

import { blankRanges, lex, lineFinder, testItemRanges } from "./rust-lex.ts";

/** 字句の種類と本文の並び。 */
function kinds(source: string): readonly (readonly [string, string])[] {
  return lex(source).map((lexeme) => [lexeme.kind, lexeme.text]);
}

/** コメント・文字列・その他の字句が分かれる。入れ子のブロックコメントと生の文字列を読む。 */
await test("comments strings and code are apart", () => {
  const lexemes = kinds('// 注\nlet s = "a // b"; /* 内側 /* 入れ子 */ */ let r = r#"*/ x"#;');
  deepStrictEqual(lexemes[0], ["comment", "// 注"]);
  deepStrictEqual(lexemes[1], ["code", "let"]);
  ok(lexemes.some(([kind, text]) => kind === "string" && text === '"a // b"'));
  ok(lexemes.some(([kind, text]) => kind === "comment" && text === "/* 内側 /* 入れ子 */ */"));
  ok(lexemes.some(([kind, text]) => kind === "string" && text === 'r#"*/ x"#'));
});

/** 複数行の文字列も分けず、行は始まりの行。 */
await test("a string spanning lines is one lexeme", () => {
  const source = 'let s = r#"\n// not a comment\n"#;\n// after\n';
  const lexemes = lex(source);
  const string = lexemes.find((lexeme) => lexeme.kind === "string");
  ok(string !== undefined);
  strictEqual(string.line, 1);
  strictEqual(string.text, 'r#"\n// not a comment\n"#');
  const comment = lexemes.find((lexeme) => lexeme.kind === "comment");
  ok(comment !== undefined);
  strictEqual(comment.line, 4);
  strictEqual(comment.text, "// after");
});

/** コメントや文字列の中の波括弧は、コードの字句にしない。 */
await test("braces and semicolons are code", () => {
  const lexemes = kinds('// {\n#[cfg(test)]\nmod tests { fn f() { let _ = "}"; } }\n');
  const braces = lex("// {\n#[cfg(test)]\nmod tests { }")
    .filter((lexeme) => lexeme.kind === "code" && lexeme.text === "{")
    .map((lexeme) => lexeme.start);
  strictEqual(braces.length, 1);
  ok(lexemes.some(([kind, text]) => kind === "string" && text === '"}"'));
});

/** 文字の添字から行の番号を引く。改行の位置はその行に属する。 */
await test("the line finder counts the newlines before an index", () => {
  const chars = Array.from("ab\ncd\n\nef");
  const lineOf = lineFinder(chars);
  strictEqual(lineOf(0), 1);
  strictEqual(lineOf(2), 1, "the newline itself is on the line it ends");
  strictEqual(lineOf(3), 2);
  strictEqual(lineOf(5), 2);
  strictEqual(lineOf(6), 3, "the newline that ends the empty line");
  strictEqual(lineOf(7), 4);
  strictEqual(lineOf(chars.length), 4, "the end of the file");
});

/** 文字リテラルとライフタイムの `'` を読み違えない。 */
await test("characters and lifetimes do not start a string", () => {
  const lexemes = kinds("fn f<'a>(x: &'a str) { let c = 'x'; let d = b'y'; }");
  ok(lexemes.some(([kind, text]) => kind === "code" && text === "'"));
  ok(lexemes.some(([kind, text]) => kind === "code" && text === "x"));
  ok(!lexemes.some(([kind]) => kind === "string"));
});

/** `#[cfg(test)]` の付いた項目だけを空白にする。 */
function blankTestItems(source: string): string {
  return blankRanges(source, testItemRanges(source, lex(source)));
}

await test("test items are blanked and the comments keep their lines", () => {
  const source = "fn f() {}\n#[cfg(test)]\nmod tests {\n    fn g() { 1 }\n}\n// 注\nfn h() {}\n";
  const blanked = blankTestItems(source);
  const lines = blanked.split("\n");
  strictEqual(lines.length, 8);
  ok(lines[1]?.trim() === "");
  ok(lines[2]?.trim() === "");
  ok(lines[3]?.trim() === "");
  ok(lines[4]?.trim() === "");
  strictEqual(lines[5], "// 注");
  strictEqual(lines[6], "fn h() {}");
  strictEqual(lines[7], "");
});

await test("the attribute inside a raw string or a block comment is not a test item", () => {
  const text = 'const A: &str = r#"\n#[cfg(test)]\n"#;\nconst B: u32 = 0;\n';
  strictEqual(blankTestItems(text), text);
  const comment = "/*\n#[cfg(test)]\n*/\nfn f() {}\n";
  strictEqual(blankTestItems(comment), comment);
});
