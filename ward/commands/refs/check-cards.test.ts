// カード名と `(card:id)` の対、印の行、続きの行の検査。

import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { test } from "node:test";

import { NameMatcher } from "./check-cards.ts";
import { cleanup, patterns, run, tree } from "./testing.ts";

await test("a marker must carry the name and the stats of the card", async () => {
  const source = [
    `// 《文面:90000001》『試験精霊』 3コスト 2/2`,
    `// 《文面:90000001》『試験精霊』 4コスト 2/2`,
    `// 《文面:90000001》『別の名前』 3コスト 2/2`,
    `// 《文面:90000005》『検証用の見た目』 2コスト 2/2`,
    `// 《文面:90000012》『クレスト：験試の秘術』 クレスト`,
    `fn a() {}`,
  ].join("\n");
  const found = await tree([["crates/a/src/lib.rs", source]]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("stats and the card ID table disagree"), result.text);
  ok(result.text.includes("name and id disagree"), result.text);
  ok(!result.text.includes("90000005》"), result.text);
  ok(!result.text.includes("90000012》"), result.text);
});

await test("a card pair must match the data", async () => {
  const source = [
    "// 『試験精霊』(card:90000001)",
    "// 『験試の秘術』(card:90000001)",
    "// 『試験精霊』(card:99999999)",
    "fn a() {}",
  ].join("\n");
  const found = await tree([["crates/a/src/lib.rs", source]]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("id not in the data: (card:99999999)"), result.text);
  ok(result.text.includes("name and id disagree: (card:90000001)"), result.text);
});

await test("without the card data a pair only needs closing brackets", async () => {
  const found = await tree(
    [
      [
        "crates/a/src/lib.rs",
        "// 『試験精霊』(card:90000001)\n// 試験精霊(card:90000001)\nfn a() {}\n",
      ],
    ],
    { cardsJson: null },
  );
  const result = await run(found);
  await cleanup(found);
  ok(result.text.includes("only checked that a 『name』 comes before"), result.text);
  ok(result.text.includes("no 『name』 before (card:90000001)"), result.text);
});

await test("a continuation line needs a marker above it", async () => {
  const found = await tree([["crates/a/src/lib.rs", "// ｜続き\nfn a() {}\n"]]);
  const result = await run(found);
  await cleanup(found);
  ok(result.text.includes("continuation line without a marker above"), result.text);
});

await test("bare card names are counted once", async () => {
  const source = [
    "// 『試験精霊』が場に出る",
    "// 試験精霊が場に出る",
    "// クレスト：験試の秘術が場に出る",
    "// アレプリカ",
    "// レプリカカ",
    "// ・レプリカ",
    "// ホシゾラ",
    "// 星読み",
    "// コア",
    "fn a() {}",
  ].join("\n");
  const found = await tree([["crates/a/src/lib.rs", source]]);
  const result = await run(found, { list: true });
  await cleanup(found);
  ok(result.text.includes("name:crates/a"), result.text);
  ok(result.text.includes("『試験精霊』 (a card name not written as"), result.text);
  ok(result.text.includes("ホシゾラ (a card name not written as"), result.text);
});

await test("a card name anywhere on a typescript line is counted", async () => {
  const source = [
    "// 試験精霊が場に出る",
    'const A = "験試の秘術";',
    "/* ホシゾラ */",
    "const B = 1;",
  ].join("\n");
  const found = await tree([["ward/sample.ts", `${source}\n`]]);
  const result = await run(found, { list: true });
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("name:ward 3"), result.text);
  ok(result.text.includes("ward/sample.ts:1:"), result.text);
  ok(result.text.includes("ward/sample.ts:2:"), result.text);
  ok(result.text.includes("ward/sample.ts:3:"), result.text);
});

await test("the public shape accepts bare markers and pairs only", async () => {
  const found = await tree(
    [["crates/a/src/lib.rs", "// 《文面:90000001》\n// (card:90000001)\nfn a() {}\n"]],
    { publicShape: true, cardsJson: null, rulesNotes: null },
  );
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
  ok(result.text.includes("public shape, no cards.json"), result.text);

  const bad = await tree(
    [["crates/a/src/lib.rs", "// 《文面:90000001》『試験精霊』\n// ｜続き\nfn a() {}\n"]],
    { publicShape: true, cardsJson: null, rulesNotes: null },
  );
  const badResult = await run(bad);
  await cleanup(bad);
  strictEqual(badResult.code, 1, badResult.text);
  ok(badResult.text.includes("text after 《文面:90000001》 in the public shape"), badResult.text);
  ok(badResult.text.includes("continuation line in the public shape"), badResult.text);
});

await test("bare card names are counted unless they are pairs", () => {
  const p = patterns();
  const m = NameMatcher.create(
    ["試験精霊", "レプリカ", "象牙の塔・ホシゾラ", "星読み・コア"],
    new Set(),
  );
  deepStrictEqual(m.hits(p, "『試験精霊』(card:90000001) が場に出る"), []);
  deepStrictEqual(m.hits(p, "試験精霊が場に出る"), ["試験精霊"]);
  deepStrictEqual(m.hits(p, "アレプリカ"), []);
  deepStrictEqual(m.hits(p, "レプリカカ"), []);
  deepStrictEqual(m.hits(p, "・レプリカ"), ["レプリカ"]);
  deepStrictEqual(m.hits(p, "レプリカです"), ["レプリカ"]);
  deepStrictEqual(m.hits(p, "レプリカ試作"), ["レプリカ"]);
  deepStrictEqual(m.hits(p, "ホシゾラ"), ["ホシゾラ"]);
  deepStrictEqual(m.hits(p, "アホシゾラ"), []);
  deepStrictEqual(m.hits(p, "ホシゾラカ"), []);
  deepStrictEqual(m.hits(p, "星読み"), []);
  deepStrictEqual(m.hits(p, "コア"), []);
});
