// `refs` の判定のうち、報告の形と引数、カードデータが無いときの扱い。
// 外部のプロセス（git）は起動せず、一時ディレクトリの小さなツリーで確かめる。

import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { writeFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";

import { textLines } from "./data.ts";
import { Loader } from "./load.ts";
import { parseArguments, run as runCommand } from "./refs.ts";
import { cleanup, OFFICIAL, REFERENCE, run, sortedCounts, tree } from "./testing.ts";

await test("a tree without cards.json skips the names and the card copies", async () => {
  const found = await tree([["crates/a/src/lib.rs", `// ${OFFICIAL}\n`]], { cardsJson: null });
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
  ok(
    result.text.includes(
      "no cards.json: skipped the name check and the copy check against the card texts",
    ),
    result.text,
  );
  ok(result.text.includes("only checked that a 『name』 comes before each (card:id)"), result.text);
  ok(result.text.includes("unmarked copies of the glossary, keywords or FAQ: 0"), result.text);
});

await test("the parsed default copy length is twenty", () => {
  deepStrictEqual(parseArguments([]), { list: false, copyLength: 20 });
  deepStrictEqual(parseArguments(["--list", "--copy-length", "10"]), {
    list: true,
    copyLength: 10,
  });
});

await test("one hit per area fails the run", async () => {
  const found = await tree([["crates/a/src/lib.rs", "// ZED-52\n"]]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("internal references: crates/a 1 (see --list)"), result.text);
});

/** `--list` の行の区分ごとの数が、末尾の要約の区分ごとの数と一致する。2件以上ある区分も入れる。 */
await test("the listed lines show the areas that the summary counts", async () => {
  const found = await tree([
    [
      "crates/a/src/lib.rs",
      "// ZED-52\n// QUX-7\n// 試験精霊が場に出る\n// 試験精霊と験試の秘術が場に出る\n",
    ],
    ["crates/b/src/lib.rs", `// ${OFFICIAL}\n`],
    ["crates/c/src/lib.rs", `// ${REFERENCE}\n`],
    ["ward/a.rs", 'const A: &str = "試験精霊";\n'],
  ]);
  const result = await run(found, { list: true });
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  const lines = textLines(result.text);
  // `--list` の行は末尾の要約より前にある。
  const summaryStart = lines.findIndex((line) => line.startsWith("internal references: "));
  ok(summaryStart > 0, result.text);

  const listedAreas = new Map<string, number>();
  for (const line of lines.slice(0, summaryStart)) {
    const foundArea = /^.+?: \[([^\]]+)\] /u.exec(line);
    ok(foundArea !== null, line);
    const area = foundArea[1] ?? "";
    listedAreas.set(area, (listedAreas.get(area) ?? 0) + 1);
  }
  // 内部の参照は2行、カード名も2行（2行目は1行に2つ）ある。
  ok((listedAreas.get("crates/a") ?? 0) >= 2, result.text);
  ok((listedAreas.get("name:crates/a") ?? 0) >= 2, result.text);
  // 数えた区分は、失敗の行の `区分 件数` と同じ。
  const countedAreas = new Map<string, number>();
  for (const line of lines.slice(summaryStart)) {
    const foundCount =
      /^\s*(?:internal references|copies of official text|copies of the glossary, keywords or FAQ|card names outside 『name』\(card:id\)|card names in string literals): (\S+) (\d+) \(see --list\)$/u.exec(
        line,
      );
    if (foundCount !== null) {
      countedAreas.set(foundCount[1] ?? "", Number(foundCount[2]));
    }
  }
  deepStrictEqual(sortedCounts(listedAreas), sortedCounts(countedAreas));
});

await test("a tree with no findings passes with the five summary lines", async () => {
  const found = await tree([["crates/a/src/lib.rs", "fn a() {}\n"]]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
  deepStrictEqual(textLines(result.text).length, 5);
  ok(result.text.startsWith("internal references: 0 lines in 1 areas;"), result.text);
});

await test("the copy length changes what counts as a copy", async () => {
  const source = `// ${OFFICIAL.slice(0, 15)}\n`;
  const found = await tree([["crates/a/src/lib.rs", source]]);
  const ten = await run(found, { copyLength: 10 });
  const twenty = await run(found, { copyLength: 20 });
  await cleanup(found);
  strictEqual(ten.code, 1, ten.text);
  strictEqual(twenty.code, 0, twenty.text);
});

await test("the default copy length is twenty", async () => {
  const twenty: string = OFFICIAL.slice(0, 20);
  const nineteen: string = OFFICIAL.slice(0, 19);
  const atTwenty = await tree([["crates/a/src/lib.rs", `// ${twenty}\n`]]);
  const atTwentyResult = await run(atTwenty);
  await cleanup(atTwenty);
  strictEqual(atTwentyResult.code, 1, atTwentyResult.text);
  const atNineteen = await tree([["crates/a/src/lib.rs", `// ${nineteen}\n`]]);
  const atNineteenResult = await run(atNineteen);
  await cleanup(atNineteen);
  strictEqual(atNineteenResult.code, 0, atNineteenResult.text);
});

await test("a copy length outside 4 to 100 is an argument error", async () => {
  const found = await tree([]);
  const errors: string[] = [];
  const original = console.error;
  console.error = (...args: readonly unknown[]): void => {
    errors.push(args.map((arg) => String(arg)).join(" "));
  };
  try {
    strictEqual(await runCommand(found.root, ["--copy-length", "3"]), 2);
    strictEqual(await runCommand(found.root, ["--copy-length", "101"]), 2);
    strictEqual(await runCommand(found.root, ["--list", "extra"]), 2);
  } finally {
    console.error = original;
    await cleanup(found);
  }
  strictEqual(errors.length, 4, errors.join("\n"));
  ok(
    errors.some((line) => line.includes("invalid --copy-length: 3")),
    errors.join("\n"),
  );
  ok(
    errors.some((line) => line.includes("invalid --copy-length: 101")),
    errors.join("\n"),
  );
  ok(
    errors.some((line) => line.includes("unknown argument: extra")),
    errors.join("\n"),
  );
});

await test("BOM is dropped for the code scan and CRLF and surrogate pairs keep their lines", async () => {
  const found = await tree([
    ["crates/a/src/lib.rs", "\uFEFF// ZED-52\n"],
    ["crates/b/src/lib.rs", "// QUX-7\r\n// 😀𠮟 ZED-52\r\n"],
  ]);
  const result = await run(found, { list: true });
  const loader = new Loader(found.root);
  const code = await loader.code("crates/a/src/lib.rs");
  const strict = await loader.strict("crates/a/src/lib.rs");
  await cleanup(found);
  strictEqual(code, "// ZED-52\n");
  strictEqual(strict, "\uFEFF// ZED-52\n", "the public scan keeps the BOM");
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("crates/a/src/lib.rs:1: [crates/a] task"), result.text);
  ok(result.text.includes("crates/b/src/lib.rs:1: [crates/b] task"), result.text);
  ok(result.text.includes("crates/b/src/lib.rs:2: [crates/b] task"), result.text);
});

await test("invalid UTF-8 is read by the code scan and skipped by the public scan", async () => {
  const found = await tree([["crates/a/src/lib.rs", "placeholder\n"]]);
  const bytes = Buffer.concat([
    Buffer.from("// ZED-52\n", "utf8"),
    Buffer.from([0xff, 0xfe]),
    Buffer.from(`\n// ${REFERENCE}\n`, "utf8"),
  ]);
  await writeFile(join(found.root, "crates/a/src/lib.rs"), bytes);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("internal references: crates/a 1"), result.text);
  ok(
    result.text.includes("unmarked copies of the glossary, keywords or FAQ: 0 in 0 areas"),
    result.text,
  );
});

await test("a NUL file is read by the code scan and skipped by the avoided word scan", async () => {
  const found = await tree([["crates/a/src/lib.rs", "placeholder\n"]]);
  const bytes = Buffer.concat([Buffer.from([0]), Buffer.from("\n// ZED-52\n// QZX\n", "utf8")]);
  await writeFile(join(found.root, "crates/a/src/lib.rs"), bytes);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("internal references: crates/a 1"), result.text);
  ok(!result.text.includes("avoided word:"), result.text);
});
