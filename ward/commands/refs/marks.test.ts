// `refs` の印：印の付いた文字列を空白にする処理と、TypeScript の印の読み。

import { ok, strictEqual } from "node:assert";
import { test } from "node:test";

import { blankRanges, lex, testItemRanges } from "../../lib/rust-lex.ts";
import { markedItems } from "./item-marks.ts";
import { blankMarkedStrings, typescriptMarks } from "./marks.ts";
import { cleanup, run, tree } from "./testing.ts";

await test("a mark covers only the next item", () => {
  const source =
    '// ward-ignore refs: 検査のパターン\nconst FIRST: &str = "private/";\nconst SECOND: &str = "private/";\n';
  const lexemes = lex(source);
  const marks = markedItems(source, lexemes);
  strictEqual(marks.items.length, 1);
  const blanked = blankMarkedStrings(source).text;
  strictEqual(blanked.match(/"private\/"/gu)?.length, 1);
});

await test("a mark that excludes no counted string is reported", async () => {
  const source = '// ward-ignore refs: テスト用\nconst SAFE: &str = "nothing to count";\n';
  const found = await tree([["ward/a.rs", source]]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("the mark excludes no counted string"), result.text);
});

await test("a mark that excludes a counted string is not reported", async () => {
  const source = '// ward-ignore refs: テスト用\nconst DOC: &str = "private/alpha.md";\n';
  const found = await tree([["ward/a.rs", source]]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
});

await test("a mark in code that blanks nothing is reported", async () => {
  const source = '// ward-ignore refs: テスト用\nconst DOC: &str = "private/alpha.md";\n';
  const found = await tree([["crates/a/src/lib.rs", source]]);
  const result = await run(found);
  await cleanup(found);
  ok(result.text.includes("the mark does not blank any string in this file"), result.text);
});

await test("a malformed mark in code that blanks nothing is reported", async () => {
  const cases: readonly (readonly [string, string])[] = [
    ["// ward-ignore foo: テスト用", "only `refs` is a mark"],
    ["// ward-ignore refs:", "the mark has no reason"],
  ];
  for (const [mark, expected] of cases) {
    const source = `${mark}\nconst DOC: &str = "nothing to count";\n`;
    const found = await tree([["crates/a/src/lib.rs", source]]);
    const result = await run(found);
    await cleanup(found);
    strictEqual(result.code, 1, result.text);
    ok(result.text.includes(expected), result.text);
  }
});

await test("the measured source keeps the code after the tests", () => {
  const source = [
    "#[cfg(test)]",
    "mod tests {",
    "    fn f() {",
    '        let _ = "{ not a brace }";',
    "        let _ = '}';",
    "    }",
    "}",
    "fn after_the_tests() {",
    '    let _ = "private/alpha.md";',
    "}",
    "",
  ].join("\n");
  const measured = blankRanges(source, testItemRanges(source, lex(source)));
  ok(!measured.includes("not a brace"));
  ok(!measured.includes("#[cfg(test)]"));
  ok(measured.includes("after_the_tests"));
  ok(measured.includes("private/alpha.md"));
});

await test("a broken mark is reported", () => {
  const cases: readonly (readonly [string, string])[] = [
    ['// ward-ignore other: test\nconst A: &str = "private/";\n', "only `refs`"],
    ['// ward-ignore refs\nconst A: &str = "private/";\n', "no `:`"],
    ['// ward-ignore refs:\nconst A: &str = "private/";\n', "no reason"],
    ['// ward-ignore refs: test\n\nconst A: &str = "private/";\n', "blank line"],
    ["// ward-ignore refs: test\nconst A: u8 = 1;\n", "no string"],
    ["// ward-ignore refs: test\n", "no item"],
  ];
  for (const [source, expected] of cases) {
    const blanked = blankMarkedStrings(source);
    ok(
      blanked.errors.some((error) => error.message.includes(expected)),
      `${source}: ${expected}`,
    );
  }
});

await test("a TypeScript mark removes only the next line", () => {
  const source = [
    "// ward-ignore refs: テスト用",
    'const A = "private/alpha.md";',
    'const B = "private/kept";',
    "",
  ].join("\n");
  const marks = typescriptMarks(source);
  strictEqual(marks.errors.length, 0);
  strictEqual(marks.items.length, 1);
  ok(!marks.text.includes("private/alpha.md"));
  ok(marks.text.includes("private/kept"));
});

await test("a TypeScript mark removes the line after the JSDoc", () => {
  const source = [
    "// ward-ignore refs: テスト用",
    "/**",
    " * 説明。",
    " */",
    'const A = "private/alpha.md";',
    'const B = "private/kept";',
    "",
  ].join("\n");
  const marks = typescriptMarks(source);
  strictEqual(marks.errors.length, 0);
  strictEqual(marks.items.length, 1);
  strictEqual(marks.items[0]?.itemLine, 5);
  ok(!marks.text.includes("private/alpha.md"));
  ok(marks.text.includes("private/kept"));
});

await test("a JSDoc after the mark that does not close is an error", () => {
  const source = ["// ward-ignore refs: テスト用", "/**", " * 説明。", 'const A = "x";', ""].join(
    "\n",
  );
  const marks = typescriptMarks(source);
  strictEqual(marks.items.length, 0);
  ok(marks.errors[0]?.message.includes("does not close") === true);
});

await test("code on the line of the JSDoc close is an error", () => {
  const source = [
    "// ward-ignore refs: テスト用",
    '/** 説明。 */ const A = "private/alpha.md";',
    'const B = "private/kept";',
    "",
  ].join("\n");
  const marks = typescriptMarks(source);
  strictEqual(marks.items.length, 0);
  ok(marks.errors[0]?.message.includes("JSDoc close") === true);
});

await test("an ordinary comment between the mark and its line is an error", () => {
  const source = [
    "// ward-ignore refs: テスト用",
    "/** 説明。 */",
    "// 説明。",
    'const A = "private/alpha.md";',
    "",
  ].join("\n");
  const marks = typescriptMarks(source);
  strictEqual(marks.items.length, 0);
  ok(marks.errors[0]?.message.includes("ordinary comment") === true);
});

await test("a TypeScript mark needs a next line that is not blank or another mark", () => {
  for (const [source, expected] of [
    ["// ward-ignore refs: テスト用", "no line after the mark"],
    ["// ward-ignore refs: テスト用\n\nconst A = 1;\n", "a blank line after the mark"],
    [
      "// ward-ignore refs: 一\n// ward-ignore refs: 二\nconst A = 1;\n",
      "another mark follows the mark",
    ],
    ["// ward-ignore refs:\nconst A = 1;\n", "no reason"],
  ] as const) {
    const marks = typescriptMarks(source);
    ok(
      marks.errors.some((error) => error.message.includes(expected)),
      `${expected}: ${marks.errors.map((error) => error.message).join("\n")}`,
    );
  }
});

await test("a block comment and a string are counted like code", async () => {
  const found = await tree([
    ["ward/a.ts", '/* private/alpha.md */\nconst A = "private/alpha.md";\n'],
  ]);
  const result = await run(found, { list: true });
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("ward/a.ts:1: [ward] doc"), result.text);
  ok(result.text.includes("ward/a.ts:2: [ward] doc"), result.text);
});

await test("a mark line inside a block comment is a mark and the next line is removed", () => {
  // 行で見るので、`/* */` の中の `//` の行も印になる。
  const source = [
    "/*",
    "// ward-ignore refs: テスト用",
    'const A = "private/alpha.md";',
    "*/",
    'const B = "private/kept";',
    "",
  ].join("\n");
  const marks = typescriptMarks(source);
  strictEqual(marks.errors.length, 0);
  ok(!marks.text.includes("private/alpha.md"));
  ok(marks.text.includes("private/kept"));
});

await test("a mark line inside a template is a mark and the next line is removed", () => {
  // 行で見るので、テンプレートの中の `//` の行も印になる。
  const source = [
    "const a = `x",
    "// ward-ignore refs: テスト用",
    'const b = "private/alpha.md";',
    "`;",
    "",
  ].join("\n");
  const marks = typescriptMarks(source);
  strictEqual(marks.errors.length, 0);
  ok(!marks.text.includes("private/alpha.md"));
});

await test("a regex with a quote does not hide the comment after it", async () => {
  // `return /'/;` を2つ並べた間のコメントは、行で見るので隠れない（判定1の対象）。
  const found = await tree([
    [
      "ward/sample.test.ts",
      [
        "const f = () => {",
        "  return /'/;",
        "  // private/alpha.md",
        "  return /'/;",
        "};",
        "",
      ].join("\n"),
    ],
  ]);
  const result = await run(found, { list: true });
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("ward/sample.test.ts:3: [ward] doc"), result.text);
});

await test("a mark that excludes no counted line is reported", async () => {
  const found = await tree([["ward/sample.ts", "// ward-ignore refs: テスト用\nconst A = 1;\n"]]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("the mark excludes no counted string"), result.text);
});

await test("a mark that hides only a card name is needed", async () => {
  const marked = await tree([
    ["ward/sample.ts", '// ward-ignore refs: テスト用\nconst A = "試験精霊";\n'],
  ]);
  const markedResult = await run(marked);
  await cleanup(marked);
  strictEqual(markedResult.code, 0, markedResult.text);

  const unmarked = await tree([["ward/sample.ts", 'const A = "試験精霊";\n']]);
  const unmarkedResult = await run(unmarked);
  await cleanup(unmarked);
  strictEqual(unmarkedResult.code, 1, unmarkedResult.text);
  ok(unmarkedResult.text.includes("name:ward 1"), unmarkedResult.text);
});
