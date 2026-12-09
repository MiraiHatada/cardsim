// 印と、その印が効く項目の範囲。外部のプロセスは起こさず、ソースの文字列を渡して確かめる。
import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { test } from "node:test";

import { type MarkedItem, type Marks, markedItems } from "./item-marks.ts";
import { lex, lineStarts } from "../../lib/rust-lex.ts";

/** 印を読む。 */
function marked(source: string): Marks {
  return markedItems(source, lex(source));
}

/** 印の範囲の本文。 */
function range(source: string, item: MarkedItem): string {
  return Array.from(source).slice(item.start, item.end).join("");
}

/** 印は普通の関数だけを覆う。 */
await test("a mark covers a plain function only", () => {
  const source = '// ward-ignore refs: test\nfn a() {\n    let _ = "}";\n}\nfn b() {}\n';
  const marks = marked(source);
  deepStrictEqual(marks.errors, []);
  strictEqual(marks.items.length, 1);
  const item = marks.items[0];
  ok(item !== undefined);
  strictEqual(item.reason, "test");
  const text = range(source, item);
  ok(text.includes("fn a"), text);
  ok(!text.includes("fn b"), text);
});

/** 印は属性と doc コメントを飛ばす。 */
await test("a mark skips the attributes and the doc comment", () => {
  const source = '// ward-ignore refs: test\n/// 説明。\n#[test]\n#[ignore = "slow"]\nfn a() {}\n';
  const marks = marked(source);
  deepStrictEqual(marks.errors, []);
  const item = marks.items[0];
  ok(item !== undefined);
  const text = range(source, item);
  ok(text.includes("#[test]"), text);
  ok(text.includes("fn a"), text);
});

/** 印はテストの mod を覆う。 */
await test("a mark covers a test module", () => {
  const source =
    "// ward-ignore refs: test\n#[cfg(test)]\nmod tests {\n    fn a() {}\n}\nconst B: u8 = 1;\n";
  const marks = marked(source);
  deepStrictEqual(marks.errors, []);
  const item = marks.items[0];
  ok(item !== undefined);
  const text = range(source, item);
  ok(text.includes("mod tests"), text);
  ok(!text.includes("const B"), text);
});

/** 印は impl を覆う。 */
await test("a mark covers an impl", () => {
  const source =
    '// ward-ignore refs: test\nimpl A {\n    fn a() {\n        let _ = "}";\n    }\n}\nfn b() {}\n';
  const marks = marked(source);
  deepStrictEqual(marks.errors, []);
  const item = marks.items[0];
  ok(item !== undefined);
  const text = range(source, item);
  ok(text.includes("impl A"), text);
  ok(!text.includes("fn b"), text);
});

/** 生文字列を持つ定数も覆う。 */
await test("a mark covers a const with a raw string", () => {
  const source = '// ward-ignore refs: test\nconst A: &str = r#"\nfn fake() {}\n"#;\nfn b() {}\n';
  const marks = marked(source);
  deepStrictEqual(marks.errors, []);
  const item = marks.items[0];
  ok(item !== undefined);
  const text = range(source, item);
  ok(text.includes("fn fake"), text);
  ok(text.endsWith(";"), text);
  ok(!text.includes("fn b"), text);
});

/** 波括弧を持つ定数は `;` で終わる。 */
await test("a const with a braced value ends at the semicolon", () => {
  const source = '// ward-ignore refs: test\nconst A: Foo = Foo { x: "samples/" };\nfn b() {}\n';
  const marks = marked(source);
  deepStrictEqual(marks.errors, []);
  const item = marks.items[0];
  ok(item !== undefined);
  const text = range(source, item);
  ok(text.includes("samples/"), text);
  ok(text.trimEnd().endsWith(";"), text);
  ok(!text.includes("fn b"), text);
});

/** 波括弧を持つ `let` は、その後の文字列も覆う。 */
await test("a let with a braced value keeps the strings after the brace", () => {
  const source = [
    "fn a() {",
    "    // ward-ignore refs: test",
    '    let x = Foo { y: 1 }.method("data/fetched");',
    "    let z = 2;",
    "}",
    "",
  ].join("\n");
  const marks = marked(source);
  deepStrictEqual(marks.errors, []);
  const item = marks.items[0];
  ok(item !== undefined);
  const text = range(source, item);
  ok(text.includes("data/fetched"), text);
  ok(text.trimEnd().endsWith(";"), text);
  ok(!text.includes("let z"), text);
});

/** `const extern fn` は閉じの `}` で終わる。 */
await test("a const extern fn ends at its closing brace", () => {
  const source = [
    "// ward-ignore refs: test",
    'const extern "C" fn a() -> &\'static str {',
    '    "samples/"',
    "}",
    "const B: u8 = 1;",
    "",
  ].join("\n");
  const marks = marked(source);
  deepStrictEqual(marks.errors, []);
  const item = marks.items[0];
  ok(item !== undefined);
  const text = range(source, item);
  ok(text.trimEnd().endsWith("}"), text);
  ok(!text.includes("const B"), text);
});

/** 制御の文は `else` の後の閉じの `}` で終わる。 */
await test("a control statement ends at its closing brace after the else", () => {
  const source = [
    "fn a(x: bool) {",
    "    // ward-ignore refs: test",
    "    if x {",
    '        f("samples/");',
    "    } else {",
    '        f("notes/");',
    "    }",
    '    let y = g("data/fetched");',
    "}",
    "",
  ].join("\n");
  const marks = marked(source);
  deepStrictEqual(marks.errors, []);
  const item = marks.items[0];
  ok(item !== undefined);
  const text = range(source, item);
  ok(text.includes("notes/"), text);
  ok(!text.includes("let y"), text);
});

/** 印は `let` の文を覆う。 */
await test("a mark covers a let statement", () => {
  const source =
    "fn a() {\n    // ward-ignore refs: test\n    let x = f({ 1 });\n    let y = 2;\n}\n";
  const marks = marked(source);
  deepStrictEqual(marks.errors, []);
  const item = marks.items[0];
  ok(item !== undefined);
  const text = range(source, item);
  ok(text.includes("let x"), text);
  ok(!text.includes("let y"), text);
});

/** 空行は印を切る。 */
await test("a blank line breaks the mark", () => {
  const marks = marked("// ward-ignore refs: test\n\nfn a() {}\n");
  deepStrictEqual(marks.items, []);
  ok(marks.errors[0]?.message.includes("blank line") === true);
});

/** 普通のコメントは印を切る。 */
await test("an ordinary comment breaks the mark", () => {
  const marks = marked("// ward-ignore refs: test\n// 説明。\nfn a() {}\n");
  deepStrictEqual(marks.items, []);
  ok(marks.errors[0]?.message.includes("ordinary comment") === true);
});

/** 項目の無い印は誤り。 */
await test("a mark without an item is an error", () => {
  const marks = marked("// ward-ignore refs: test\n");
  deepStrictEqual(marks.items, []);
  ok(marks.errors[0]?.message.includes("no item") === true);
  const inBlock = marked("fn a() {\n    // ward-ignore refs: test\n}\n");
  deepStrictEqual(inBlock.items, []);
  ok(inBlock.errors[0]?.message.includes("no item") === true);
});

/** 印は検査の名前と `:` と理由を持つ。 */
await test("a mark needs the refs name, a colon and a reason", () => {
  for (const [source, expected] of [
    ["// ward-ignore other: test\nfn a() {}\n", "only `refs`"],
    ["// ward-ignore refs\nfn a() {}\n", "no `:`"],
    ["// ward-ignore refs:\nfn a() {}\n", "no reason"],
  ] as const) {
    const marks = marked(source);
    deepStrictEqual(marks.items, []);
    ok(
      marks.errors[0]?.message.includes(expected) === true,
      `${source}: ${marks.errors.map((error) => error.message).join("\n")}`,
    );
  }
});

/** 文字リテラルの中の括弧は深さを変えない。 */
await test("brackets in char literals do not change the depth", () => {
  const source = [
    "// ward-ignore refs: test",
    "fn helper() {",
    "    let _ = '{';",
    "    let _ = '(';",
    "    let _ = '[';",
    "    let _ = '}';",
    "    let _ = ')';",
    "    let _ = ']';",
    "    let _ = ';';",
    "    let _ = '\\'';",
    "    let _ = b'{';",
    "}",
    "fn other() {",
    '    let _ = "data/fetched";',
    "}",
    "",
  ].join("\n");
  const marks = marked(source);
  deepStrictEqual(marks.errors, []);
  strictEqual(marks.items.length, 1);
  const item = marks.items[0];
  ok(item !== undefined);
  const text = range(source, item);
  ok(text.includes("fn helper"), text);
  ok(text.includes("b'{'"), text);
  ok(!text.includes("fn other"), text);
});

/** 文字列とコメントの中の括弧は項目を終わらせない。 */
await test("brackets in strings and comments do not end the item", () => {
  const source = '// ward-ignore refs: test\nconst A: &str = "}{"; // }\nfn b() {}\n';
  const marks = marked(source);
  deepStrictEqual(marks.errors, []);
  const item = marks.items[0];
  ok(item !== undefined);
  const text = range(source, item);
  ok(!text.includes("fn b"), text);
});

/** 行の始まりの位置は改行の次。 */
await test("the line starts follow the newlines", () => {
  deepStrictEqual(lineStarts(Array.from("a\nb\r\nc")), [0, 2, 5]);
});
