// 正規の文書の走査：項目の名前の定義と引用、内部への参照、カード名、[検証不能] の理由の表。

import { ok, strictEqual } from "node:assert";
import { test } from "node:test";

import { CANONICAL_AREA } from "./patterns.ts";
import { canonical, cleanup, run, tree } from "./testing.ts";

await test("canonical names must be defined once and internal references are rejected", async () => {
  const rules = [
    "# ルール",
    "",
    "- [rule:test.one] [確定] 説明。",
    "- [rule:test.one] [確定] 二重。",
    "`[rule:test.missing]` を引く。",
    // ward-ignore refs: 判定の見本の番号
    "- D12 と private/alpha.md を書く。",
    "- 『名前』 と『試験精霊』を書く。",
    "- 『名前』(12345678) は古い形。",
    "",
  ].join("\n");
  const found = await tree([
    [canonical("alpha.md"), rules],
    ["crates/a/src/lib.rs", "// [rule:test.missing] を引く。\nfn a() {}\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("name defined twice: [rule:test.one]"), result.text);
  ok(result.text.includes("undefined name: [rule:test.missing]"), result.text);
  ok(result.text.includes("internal reference (decision)"), result.text);
  ok(result.text.includes("internal reference (doc)"), result.text);
  ok(result.text.includes("double corner brackets outside a card name"), result.text);
  ok(result.text.includes("card id without card"), result.text);
  ok(result.text.includes(`name:${CANONICAL_AREA} 1`), result.text);
});

await test("a canonical document in the canonical directory is found", async () => {
  const found = await tree([
    [canonical("alpha.md"), "- [rule:test.one] [確定] 説明。\n"],
    ["crates/a/tests/x.rs", "// [rule:test.one] を使う。\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
  ok(result.text.includes("defined 1"), result.text);
});

await test("the language spec defines names on their own code lines", async () => {
  const found = await tree([
    [
      "crates/kamo/spec.md",
      "# 仕様\n\n## 値の行\n\n`[kamo:values]`\n\n## 最後の行\n\n`[kamo:result]`\n",
    ],
    ["crates/a/tests/x.rs", "// [kamo:values] と [kamo:result] を引く。\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
  ok(result.text.includes("defined 2"), result.text);
});

await test("a kamo name in a heading or in prose does not define it", async () => {
  const found = await tree([
    ["crates/kamo/spec.md", "## 値の行 [kamo:values]\n\n値の行は `[kamo:values]` が引く。\n"],
    ["crates/a/tests/x.rs", "// [kamo:values] を引く。\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("undefined name: [kamo:values]"), result.text);
});
await test("a kamo name defined twice and an unknown kamo name are errors", async () => {
  const found = await tree([
    ["crates/kamo/spec.md", "## 値の行\n\n`[kamo:values]`\n\n## 値の行\n\n`[kamo:values]`\n"],
    ["crates/a/tests/x.rs", "// [kamo:values] と [kamo:missing] を引く。\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("name defined twice: [kamo:values]"), result.text);
  ok(result.text.includes("undefined name: [kamo:missing]"), result.text);
});

await test("fact names are defined once and an unknown fact is an error", async () => {
  const facts = [
    "# 事実",
    "",
    "- [fact:test.one] [確定] 説明。",
    "- [fact:test.one] [確定] 二重。",
    "",
  ].join("\n");
  const found = await tree([
    // ward-ignore refs: 判定の見本の正規の文書の名前
    [canonical("facts.md"), facts],
    ["crates/a/src/lib.rs", "// [fact:test.one] と [fact:test.missing] を引く。\nfn a() {}\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("name defined twice: [fact:test.one]"), result.text);
  ok(result.text.includes("undefined name: [fact:test.missing]"), result.text);
  ok(result.text.includes("defined 1"), result.text);
});

await test("a canonical document outside the canonical directory is not read", async () => {
  const found = await tree([
    ["other/alpha.md", "- [rule:test.one] [確定] 説明。\n"],
    ["crates/a/src/lib.rs", "// [rule:test.one] を使う。\nfn a() {}\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("undefined name: [rule:test.one]"), result.text);
});

await test("the public shape still reads the canonical documents", async () => {
  // 目印が無くても正規の文書の場所はコードが持つので、定義と引用の判定は働く。
  const found = await tree(
    [
      [canonical("alpha.md"), "- [rule:test.one] [確定] 説明。\n- [rule:test.one] [確定] 二重。\n"],
      ["crates/a/tests/x.rs", "// [rule:test.one] と [rule:test.missing] を引く。\n"],
    ],
    { publicShape: true },
  );
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("name defined twice: [rule:test.one]"), result.text);
  ok(result.text.includes("undefined name: [rule:test.missing]"), result.text);
  ok(!result.text.includes("undefined name: [rule:test.one]"), result.text);
});

await test("a canonical name without a citation from crates fails", async () => {
  const found = await tree([
    [
      canonical("alpha.md"),
      "- [rule:test.one] [確定] 説明。\n\n文書の中で [rule:test.one] を引く。\n",
    ],
    ["crates/a/src/lib.rs", "fn a() {}\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("canonical names defined but not cited in crates: 1"), result.text);
  ok(result.text.includes(`[rule:test.one] at ${canonical("alpha.md")}:1`), result.text);
});

await test("uncited fact and kamo names fail too", async () => {
  const found = await tree([
    [canonical("beta.md"), "- [fact:test.one] [確定] 説明。\n"],
    [
      "crates/kamo/spec.md",
      "## 最後の行\n\n`[kamo:test.result]`\n\n文書の中で [kamo:test.result] を引く。\n",
    ],
    ["crates/a/src/lib.rs", "fn a() {}\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("canonical names defined but not cited in crates: 2"), result.text);
  ok(result.text.includes(`[fact:test.one] at ${canonical("beta.md")}:1`), result.text);
  ok(result.text.includes("[kamo:test.result] at crates/kamo/spec.md:3"), result.text);
});

await test("a rule cited only in implementation code fails because tests must cite it", async () => {
  const found = await tree([
    [canonical("alpha.md"), "- [rule:test.one] [確定] 説明。\n"],
    ["crates/a/src/lib.rs", "// [rule:test.one] を使う。\nfn a() {}\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("canonical names cited in crates but not in tests: 1"), result.text);
  ok(result.text.includes(`[rule:test.one] at ${canonical("alpha.md")}:1`), result.text);
});

await test("uncited names and names cited only in implementation code are reported separately", async () => {
  const found = await tree([
    [
      canonical("alpha.md"),
      "- [rule:test.nowhere] [確定] 説明。\n- [rule:test.code-only] [確定] 説明。\n",
    ],
    [canonical("beta.md"), "- [fact:test.code-fact] [確定] 説明。\n"],
    [
      "crates/a/src/lib.rs",
      "// [rule:test.code-only] と [fact:test.code-fact] を使う。\nfn a() {}\n",
    ],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  const lines = result.text.split("\n");
  const uncitedHeader = lines.findIndex((line) =>
    line.includes("canonical names defined but not cited in crates: 1"),
  );
  const codeOnlyHeader = lines.findIndex((line) =>
    line.includes("canonical names cited in crates but not in tests: 1"),
  );
  ok(uncitedHeader >= 0, result.text);
  ok(codeOnlyHeader >= 0, result.text);
  const groupAfter = (header: number): string[] => {
    const out: string[] = [];
    for (const line of lines.slice(header + 1)) {
      if (!line.startsWith("  [")) {
        break;
      }
      out.push(line);
    }
    return out;
  };
  const uncited = groupAfter(uncitedHeader);
  const codeOnly = groupAfter(codeOnlyHeader);
  ok(
    uncited.some((line) => line.includes(`[rule:test.nowhere] at ${canonical("alpha.md")}:1`)),
    result.text,
  );
  ok(!uncited.some((line) => line.includes("[rule:test.code-only]")), result.text);
  ok(
    codeOnly.some((line) => line.includes(`[rule:test.code-only] at ${canonical("alpha.md")}:2`)),
    result.text,
  );
  ok(!codeOnly.some((line) => line.includes("[rule:test.nowhere]")), result.text);
  ok(!result.text.includes("[fact:test.code-fact] at"), result.text);
});

await test("a rule cited in a tests directory file passes", async () => {
  const found = await tree([
    [canonical("alpha.md"), "- [rule:test.one] [確定] 説明。\n"],
    ["crates/a/src/lib.rs", "// [rule:test.one] を使う。\nfn a() {}\n"],
    ["crates/a/tests/x.rs", "// [rule:test.one] を確かめる。\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
});

await test("a rule cited in the tests module of a source file passes", async () => {
  const found = await tree([
    [canonical("alpha.md"), "- [rule:test.one] [確定] 説明。\n"],
    [
      "crates/a/src/lib.rs",
      "fn a() {}\n\n#[cfg(test)]\nmod tests {\n    // [rule:test.one] を確かめる。\n}\n",
    ],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
});

await test("a rule cited before the tests module of a source file does not count as a test", async () => {
  const found = await tree([
    [canonical("alpha.md"), "- [rule:test.one] [確定] 説明。\n"],
    [
      "crates/a/src/lib.rs",
      "// [rule:test.one] を使う。\nfn a() {}\n\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n",
    ],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("canonical names cited in crates but not in tests: 1"), result.text);
});

await test("a fact cited only in implementation code passes", async () => {
  const found = await tree([
    [canonical("beta.md"), "- [fact:test.one] [確定] 説明。\n"],
    ["crates/a/src/lib.rs", "// [fact:test.one] を使う。\nfn a() {}\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
});

await test("a kamo name cited only in implementation code fails because tests must cite it", async () => {
  const found = await tree([
    ["crates/kamo/spec.md", "## 値の行\n\n`[kamo:test.values]`\n"],
    ["crates/a/src/lib.rs", "// [kamo:test.values] を使う。\nfn a() {}\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("canonical names cited in crates but not in tests: 1"), result.text);
  ok(result.text.includes("[kamo:test.values] at crates/kamo/spec.md:3"), result.text);
});

await test("a rule in the pending list passes without a test", async () => {
  const found = await tree([
    [canonical("alpha.md"), "- [rule:test.one] [確定] 説明。\n"],
    ["crates/a/src/lib.rs", "// [rule:test.one] を使う。\nfn a() {}\n"],
    ["ward/rules/pending-names.txt", "# 一覧\nrule:test.one\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
});

await test("a rule in the pending list passes before any code cites it", async () => {
  const found = await tree([
    [canonical("alpha.md"), "- [rule:test.one] [確定] 説明。\n"],
    ["ward/rules/pending-names.txt", "rule:test.one\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
});

await test("a rule outside the pending list that no code cites fails", async () => {
  const found = await tree([
    [canonical("alpha.md"), "- [rule:test.one] [確定] 説明。\n- [rule:test.two] [確定] 説明。\n"],
    ["ward/rules/pending-names.txt", "rule:test.one\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("canonical names defined but not cited in crates: 1"), result.text);
  ok(result.text.includes("[rule:test.two]"), result.text);
  ok(result.text.includes("add its name to ward/rules/pending-names.txt"), result.text);
});

await test("a fact in the pending list passes before any code cites it", async () => {
  const found = await tree([
    [canonical("beta.md"), "- [fact:test.one] [確定] 説明。\n"],
    ["ward/rules/pending-names.txt", "fact:test.one\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
  ok(!result.text.includes("add its name to"), result.text);
});

await test("a fact left in the pending list after code cites it fails", async () => {
  const found = await tree([
    [canonical("beta.md"), "- [fact:test.one] [確定] 説明。\n"],
    ["crates/a/src/lib.rs", "// [fact:test.one] を使う。\nfn a() {}\n"],
    ["ward/rules/pending-names.txt", "fact:test.one\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("fact:test.one is cited in crates now"), result.text);
});

await test("a rule left in the pending list after a test cites it fails", async () => {
  const found = await tree([
    [canonical("alpha.md"), "- [rule:test.one] [確定] 説明。\n"],
    ["crates/a/tests/x.rs", "// [rule:test.one] を確かめる。\n"],
    ["ward/rules/pending-names.txt", "rule:test.one\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("rule:test.one is cited by a test now"), result.text);
});

await test("an undefined name in the pending list fails", async () => {
  const found = await tree([
    [canonical("alpha.md"), "- [rule:test.one] [確定] 説明。\n"],
    ["crates/a/tests/x.rs", "// [rule:test.one] を確かめる。\n"],
    ["ward/rules/pending-names.txt", "rule:test.gone\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("rule:test.gone is not defined"), result.text);
});

await test("the unverifiable items and the reasons are one to one", async () => {
  const found = await tree([[canonical("alpha.md"), "- [rule:test.one] [検証不能] 説明。\n"]], {
    rulesNotes:
      "## [検証不能]（今のカードプールでは実機で作れない）\n\n| 項目 | 作れない理由 |\n| --- | --- |\n| `test.other` | どの項目にも無い |\n",
  });
  const result = await run(found);
  await cleanup(found);
  ok(result.text.includes("without a reason in the table: [rule:test.one]"), result.text);
  ok(result.text.includes("without a [検証不能] item: [rule:test.other]"), result.text);
});

await test("an unverifiable line without an item name fails", async () => {
  const found = await tree(
    [
      [
        canonical("alpha.md"),
        "- [rule:test.one] [確定] 説明。\n  - [検証不能] 名前の無い小項目。\n",
      ],
    ],
    {
      rulesNotes:
        "## [検証不能]（今のカードプールでは実機で作れない）\n\n| 項目 | 作れない理由 |\n| --- | --- |\n",
    },
  );
  const result = await run(found);
  await cleanup(found);
  ok(
    result.text.includes(`a [検証不能] line without an item name: ${canonical("alpha.md")}:2`),
    result.text,
  );
});
