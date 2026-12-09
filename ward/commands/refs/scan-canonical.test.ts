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
    ["crates/a/src/lib.rs", "// [rule:test.one] を使う。\nfn a() {}\n"],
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
    ["crates/a/src/lib.rs", "// [kamo:values] と [kamo:result] を引く。\nfn a() {}\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
  ok(result.text.includes("defined 2"), result.text);
});

await test("a kamo name in a heading or in prose does not define it", async () => {
  const found = await tree([
    ["crates/kamo/spec.md", "## 値の行 [kamo:values]\n\n値の行は `[kamo:values]` が引く。\n"],
    ["crates/a/src/lib.rs", "// [kamo:values] を引く。\nfn a() {}\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("undefined name: [kamo:values]"), result.text);
});
await test("a kamo name defined twice and an unknown kamo name are errors", async () => {
  const found = await tree([
    ["crates/kamo/spec.md", "## 値の行\n\n`[kamo:values]`\n\n## 値の行\n\n`[kamo:values]`\n"],
    ["crates/a/src/lib.rs", "// [kamo:values] と [kamo:missing] を引く。\nfn a() {}\n"],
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
      ["crates/a/src/lib.rs", "// [rule:test.one] と [rule:test.missing] を引く。\nfn a() {}\n"],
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
