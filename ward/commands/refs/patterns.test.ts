// `refs` の正規表現と、1行ずつの判定。

import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { test } from "node:test";

import {
  CANONICAL_DIRECTORY,
  Patterns,
  canonicalDocuments,
  codeFiles,
  isToolCode,
  outsidePublic,
} from "./patterns.ts";
import { WORDS, canonical, patterns, publicPatterns } from "./testing.ts";

await test("internal reference kinds are found in order", () => {
  const p = patterns();
  deepStrictEqual(p.lineReferenceKinds("// ZED-52 done"), ["task"]);
  // ward-ignore refs: 判定の見本の番号
  deepStrictEqual(p.lineReferenceKinds("// D12 and I-27"), ["decision", "issue"]);
  deepStrictEqual(p.lineReferenceKinds("// see private/design/rows.md"), ["doc"]);
  // ward-ignore refs: 判定の見本の作業の単位
  deepStrictEqual(p.lineReferenceKinds("// W2a of the batch"), ["batch"]);
  deepStrictEqual(p.lineReferenceKinds("// 3ぺろ"), ["batch"]);
  // ward-ignore refs: 判定の見本の番号
  deepStrictEqual(p.lineReferenceKinds("# Q3 in a python comment"), ["check"]);
  // ward-ignore refs: 判定の見本の日付
  deepStrictEqual(p.internalReferenceKinds("// fixed on 2026-10-31", "rust"), ["date"]);
  deepStrictEqual(p.internalReferenceKinds("let day = 2026_10_31;", "rust"), []);
  deepStrictEqual(p.internalReferenceKinds('let day = "2026-10-31";', "rust"), []);
});

await test("internal references need a whole number and a real path", () => {
  const p = patterns();
  deepStrictEqual(p.lineReferenceKinds("// ZED-"), []);
  deepStrictEqual(p.lineReferenceKinds("// D1234"), []);
  deepStrictEqual(p.lineReferenceKinds("// Q1234"), []);
  deepStrictEqual(p.lineReferenceKinds("// I-1234"), []);
  deepStrictEqual(p.lineReferenceKinds("let engine = 1;"), []);
  deepStrictEqual(p.lineReferenceKinds("// privatex/ and docsx/ and specs/"), []);
  deepStrictEqual(p.lineReferenceKinds("// write the log to /private/null"), []);
  deepStrictEqual(p.lineReferenceKinds("// see ../private/alpha.md"), ["doc"]);
  deepStrictEqual(p.lineReferenceKinds(`// see ${canonical("alpha.md")}`), ["doc"]);
});

await test("the doc check joins the internal path and the canonical directory", () => {
  const p = patterns();
  // 内部のディレクトリの語に、コードの定数の正規の文書のディレクトリを足したもの。
  strictEqual(p.hasDocReference("private/x"), true);
  strictEqual(p.hasDocReference(CANONICAL_DIRECTORY), true);
  ok(p.lineReferenceKinds("// see private/alpha.md").includes("doc"));
  ok(p.lineReferenceKinds(`// see ${canonical("alpha.md")}`).includes("doc"));
  ok(p.lineReferenceKinds("// see ../private/alpha.md").includes("doc"));
  strictEqual(p.lineReferenceKinds("// write to /private/null").includes("doc"), false);
  strictEqual(p.lineReferenceKinds("// see privatex/alpha.md").includes("doc"), false);
});

await test("bad file names are rejected", () => {
  const p = patterns();
  for (const name of [
    // ward-ignore refs: 判定の見本の作業の単位
    "past_w1_conds.rs",
    "cost2.rs",
    "nemesis_rest.rs",
    "old_more.rs",
    "report1.rs",
  ]) {
    strictEqual(p.badFileName.test(name), true, name);
  }
  for (const name of ["refs.rs", "notes.md", "wide.rs", "main.rs"]) {
    strictEqual(p.badFileName.test(name), false, name);
  }
});

await test("anchor definitions and references are apart", () => {
  const p = patterns();
  const order = "[rule:fusion.material-order]";
  const fact = "[fact:deck.draw-random]";
  const kamo = "[kamo:values]";
  deepStrictEqual(p.definition(`- ${order} text`), ["rule", "fusion.material-order"]);
  deepStrictEqual(p.definition(`- ${fact} text`), ["fact", "deck.draw-random"]);
  deepStrictEqual(p.definition(`\`${kamo}\``), ["kamo", "values"]);
  deepStrictEqual(p.definition(`\`${kamo}\` `), ["kamo", "values"]);
  strictEqual(p.definition(`- ${kamo} text`), undefined);
  strictEqual(p.definition(`## 値の行 ${kamo}`), undefined);
  strictEqual(p.definition(kamo), undefined);
  strictEqual(p.definition(`値は \`${kamo}\` が引く`), undefined);
  strictEqual(p.definition(`see ${order}`), undefined);
  deepStrictEqual(p.anchorRefs(`see ${order} ${fact} ${kamo}`), [
    ["rule", "fusion.material-order"],
    ["fact", "deck.draw-random"],
    ["kamo", "values"],
  ]);
  deepStrictEqual(p.anchorRefs("[rule:Fusion.Order]"), []);
});

await test("card pairs and the old shape", () => {
  const p = patterns();
  const line = "『名前』(card:12345678) と (card:87654321)";
  const pairs = p.cardPairs(line);
  strictEqual(pairs.length, 2);
  let firstStart = -1;
  let firstId = "";
  for (const [start, id] of pairs) {
    firstStart = start;
    firstId = id;
    break;
  }
  strictEqual(firstId, "12345678");
  ok(line.slice(0, firstStart).endsWith("』"));
  strictEqual(p.oldCardPair.test("『名前』(12345678)"), true);
  strictEqual(p.oldCardPair.test(line), false);
});

await test("double corner brackets are for card names", () => {
  const p = patterns();
  strictEqual(p.doubleCornerBrackets("『名前』(card:12345678) は強い"), false);
  strictEqual(p.doubleCornerBrackets("内側『『試験』の架空』(card:12345678)"), false);
  strictEqual(p.doubleCornerBrackets("コードの `『』` は見ない"), false);
  strictEqual(p.doubleCornerBrackets("『名前』は id が無い"), true);
  strictEqual(p.doubleCornerBrackets("『名前』(12345678) は古い形"), true);
});

await test("comment bodies follow the comment marker", () => {
  const p = patterns();
  strictEqual(p.commentBody("/// note text", "rust"), "note text");
  strictEqual(p.commentBody("  // ZED-52", "rust"), "ZED-52");
  // ward-ignore refs: 判定の見本の番号
  strictEqual(p.commentBody("let x = 1; // Q1", "rust"), undefined);
  // ward-ignore refs: 判定の見本の作業の単位
  strictEqual(p.commentBody("# W1", "other"), "W1");
  strictEqual(p.commentBody("x = 1", "other"), undefined);
  strictEqual(p.commentBody("// ZED-52", "typescript"), "ZED-52");
  // ward-ignore refs: 判定の見本の日付
  deepStrictEqual(p.internalReferenceKinds("// fixed on 2026-10-31", "typescript"), ["date"]);
  deepStrictEqual(p.internalReferenceKinds("const day = 2026_10_31;", "typescript"), []);
});

await test("a marker gives the id and the rest", () => {
  const p = patterns();
  deepStrictEqual(p.markerOf("《文面:90000001》『名前』 3コスト 2/2"), {
    id: "90000001",
    after: "『名前』 3コスト 2/2",
  });
  strictEqual(p.markerOf("｜ continuation"), undefined);
  strictEqual(p.markerOf("《文面:123》"), undefined);
});

await test("the code files and canonical documents come from the list", () => {
  const listed = [
    "crates/a/src/lib.rs",
    "crates/a/README.md",
    "cratesx/a.rs",
    "tools/x.ps1",
    "ward/a.rs",
    "zaako/a.ts",
    "crates/eye-lab/src/main.rs",
    "ward/npm-deps.ts",
    "wardx/a.ts",
    canonical("alpha.md"),
    canonical("beta.md"),
    canonical("image.png"),
    "crates/kamo/spec.md",
    "private/alpha.md",
    "README.md",
  ];
  deepStrictEqual(codeFiles(listed), [
    "crates/a/src/lib.rs",
    "tools/x.ps1",
    "ward/a.rs",
    "ward/npm-deps.ts",
  ]);
  deepStrictEqual(canonicalDocuments(listed), [
    canonical("alpha.md"),
    canonical("beta.md"),
    "crates/kamo/spec.md",
  ]);
});

/** `avoidedWordLines` の見本と、数える行。 */
const AVOIDED_WORD_CASES: readonly (readonly [string, readonly number[]])[] = [
  ["QZXがここにある。", [1]],
  ["the QZX here", [1]],
  ["QzX and qzx", [1]],
  ["Q.Z.X.がある", [1]],
  ["x\nＱＺＸとぬめら", [2]],
  ["Blorp Wint", [1]],
  ["VEKがある", [1]],
  ["Zan Fep と zanfep", [1]],
  ["zan-fepがある", [1]],
  ["ほとろ", [1]],
  ["ぬめらの形", [1]],
];

await test("the avoided words follow the old word boundaries", () => {
  const p = patterns();
  for (const [text, lines] of AVOIDED_WORD_CASES) {
    deepStrictEqual(p.avoidedWordLines(text), lines, text);
  }
  deepStrictEqual(p.avoidedWordLines("let qzx = 0; QZXS MAIN_QZX_X QzxKind Q.Z.X.foo"), []);
  deepStrictEqual(p.avoidedWordLines("let vek = 0; VEKS VEK_SIZE Vek"), []);
  deepStrictEqual(p.avoidedWordLines("zanfep_cache blorpwint"), []);
  // `i` フラグを付けた `[A-Za-z]` は`U+017F`・`U+212A`にも一致するので、境界はASCIIの文字で見る。
  strictEqual(p.hasAvoidedWord("ſblorp wint"), true);
  strictEqual(p.hasAvoidedWord("blorp wintK"), false);
});

await test("the avoided words are not checked without the words", () => {
  const p = publicPatterns();
  strictEqual(p.hasAvoidedWord("QZXがここにある。"), false);
  deepStrictEqual(p.avoidedWordLines("QZXがここにある。\nぬめら"), []);
});

await test("the outside of the public version is not scanned", () => {
  strictEqual(outsidePublic("private/areas/x.md", WORDS), true);
  strictEqual(outsidePublic("crates/core/src/lib.rs", WORDS), false);
  strictEqual(outsidePublic("crates/opencv-lab/src/native.rs", WORDS), true);
  // 書き出しは `.github/workflows/` だけを公開版へ入れる。
  strictEqual(outsidePublic(".github/workflows/ci.yml", WORDS), false);
  strictEqual(outsidePublic(".github/dependabot.yml", WORDS), true);
  strictEqual(outsidePublic("crates/lab/src/lib.rs", WORDS), false);
  strictEqual(outsidePublic("crates/cards/tests/fetched_card_text.rs", WORDS), true);
  strictEqual(outsidePublic("crates/cards/tests/other.rs", WORDS), false);
  strictEqual(outsidePublic("fixtures/decks/a.damo", WORDS), false);
  strictEqual(outsidePublic("README.md", WORDS), false);
  strictEqual(outsidePublic("PRIVATE.md", WORDS), true);
  strictEqual(outsidePublic("UNLISTED.md", WORDS), true);
  strictEqual(outsidePublic(".hidden/skills/a.md", WORDS), true);
  strictEqual(outsidePublic(".hiddenx/a.md", WORDS), false);
  // 語の無い公開版の形では、内部の文書のディレクトリとルートの文書を知らない。
  strictEqual(outsidePublic("private/areas/x.md", undefined), false);
  strictEqual(outsidePublic("PRIVATE.md", undefined), false);
  strictEqual(outsidePublic("README.md", undefined), false);
});

await test("the tool code is only ward", () => {
  strictEqual(isToolCode("ward/crate-graph.ts"), true);
  strictEqual(isToolCode("crates/core/src/lib.rs"), false);
  strictEqual(isToolCode("yard/commands/export/tree.ts"), false);
  strictEqual(isToolCode("crates/data/src/lib.rs"), false);
});

await test("the doc names come from the list of files", () => {
  const p = Patterns.fromFiles(["private/alpha.md", canonical("beta.md"), "README.md"], WORDS);
  ok(p.lineReferenceKinds("see alpha.md").includes("doc"));
  ok(p.lineReferenceKinds("see beta.md").includes("doc"));
  ok(!p.lineReferenceKinds("see README.md").includes("doc"));
});

await test("without the words only the canonical doc names are read", () => {
  const p = Patterns.fromFiles(["private/alpha.md", canonical("beta.md"), "README.md"], undefined);
  ok(p.lineReferenceKinds("see beta.md").includes("doc"));
  ok(!p.lineReferenceKinds("see alpha.md").includes("doc"));
});

/** 文書のファイル名は大文字小文字を区別し、前後に語の文字が続くものは数えない。 */
await test("doc names follow the word boundaries of the old pattern", () => {
  const p = Patterns.fromFiles([canonical("foo.md"), canonical("bar.md")], WORDS);
  for (const [line, hit] of [
    ["x-foo.md", true],
    ["x/foo.md", true],
    ["-foo.md", true],
    ["日本語foo.md", false],
    ["xfoo.md", false],
    ["foo.md-", true],
    ["foo.md/", true],
    ["foo.md日本語", false],
    ["foo.mdEnglish", false],
    ["foo.md1", false],
    ["foo.md_", false],
    ["foo.MD", false],
    [`${canonical("foo.md")} and ${canonical("foo.md")}`, true],
  ] as const) {
    strictEqual(p.hasDocReference(line), hit, line);
    strictEqual(
      p.lineReferenceKinds(line).filter((kind) => kind === "doc").length,
      hit ? 1 : 0,
      line,
    );
  }
  // パスと名前が同じ行にあっても、文書の参照は1行に1件。
  const kinds = p.lineReferenceKinds("private/alpha.md and foo.md");
  deepStrictEqual(
    kinds.filter((kind) => kind === "doc"),
    ["doc"],
  );
});
