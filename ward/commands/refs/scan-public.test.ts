// 公開版に入るファイルの写しと、公開版で使わない語・道具の文字列のカード名。

import { deepStrictEqual, ok, rejects, strictEqual } from "node:assert";
import { writeFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";

import { Corpus, charsOf, copyText, officialText } from "./copy.ts";
import { runFiles } from "./refs.ts";
import {
  ASCII_REFERENCE,
  NAMED,
  OFFICIAL,
  QA,
  REFERENCE,
  STYLE,
  canonical,
  cleanup,
  patterns,
  run,
  testItemWithWord,
  tree,
} from "./testing.ts";

await test("copy text drops tags, pairs and spaces", () => {
  const p = patterns();
  const pair = "『名前』(card:12345678)";
  strictEqual(copyText(`<color=Keyword>守護</color>${pair} を 持つ`, true, p), "守護を持つ");
  strictEqual(copyText("『名前』 だけ", true, p), "『名前』だけ");
  strictEqual(copyText("", true, p), "");
});

await test("official text drops bare card names", () => {
  const p = patterns();
  strictEqual(officialText("『名前』 を 持つ", false, p), "を持つ");
  strictEqual(officialText("『名前』 を 持つ", true, p), "『名前』を持つ");
});

await test("a card pair is removed and a bare name is kept", () => {
  const p = patterns();
  const official = "試作の精霊が手札を1枚捨てる。";
  const pair = `『${official}』(card:12345678)`;
  strictEqual(copyText(pair, true, p), "");
  ok(copyText(`『${official}』`, true, p).includes(official));
});

await test("a copy is found at the minimum length only", () => {
  const p = patterns();
  const official = "試作の精霊が手札を1枚捨てる。";
  const corpus = Corpus.build([official], 12, p);
  ok(corpus.find("試作の精霊が手札を1枚捨てる") !== undefined);
  strictEqual(corpus.find("試作の精霊が手札を"), undefined);
  strictEqual(corpus.find("試作の精霊がデッキを1枚捨てる"), undefined);
});

await test("the ascii set does not compare japanese", () => {
  const p = patterns();
  const official = "sample words for the ascii check";
  const corpus = Corpus.build([official], 12, p);
  ok(corpus.find(copyText("sample words for the", true, p)) !== undefined);
  strictEqual(corpus.find(copyText("試験用の日本語の文", true, p)), undefined);
});

await test("matching runs split by a non-matching window stay apart", () => {
  const p = patterns();
  const corpus = Corpus.build(["abcd", "cdef"], 4, p);
  const points = charsOf("abcdef");
  const runs = corpus.runsChars(points, false);
  deepStrictEqual(runs, [
    { start: 0, fragment: "abcd" },
    { start: 2, fragment: "cdef" },
  ]);
  const [shared] = Corpus.runsCharsMany([corpus, corpus], points, false);
  deepStrictEqual(shared, runs);
});

await test("a copy in a comment, a string and a split line is found", async () => {
  for (const [name, source] of [
    ["comment", `// ${OFFICIAL}\n`],
    ["string", `const A: &str = "${OFFICIAL}";\n`],
    ["lines", `// ${OFFICIAL.slice(0, 10)}\n// ${OFFICIAL.slice(10)}\n`],
  ] as const) {
    const found = await tree([["crates/a/src/lib.rs", source]]);
    const result = await run(found);
    await cleanup(found);
    strictEqual(result.code, 1, `${name}: ${result.text}`);
    ok(result.text.includes("copy:crates/a 1"), `${name}: ${result.text}`);
  }
  const short = await tree([["crates/a/src/lib.rs", `// ${OFFICIAL.slice(0, 19)}\n`]]);
  const result = await run(short);
  await cleanup(short);
  strictEqual(result.code, 0, result.text);
});

await test("the copy check joins across tags, references, separators and continuations", async () => {
  const first = OFFICIAL.slice(0, 10);
  const rest = OFFICIAL.slice(10);
  for (const [name, source] of [
    ["angles", `// if a < b { x } ${OFFICIAL} > c\n`],
    ["separator", `// ${first}------${rest}\n`],
    ["reference", `// ${first}(card:90000001)${rest}\n`],
    ["continuation", `const A: &str = "${first}\\\n    ${rest}";\n`],
    ["line-end", `fn a() {} // ${OFFICIAL}\n`],
    ["bracketed-string", `const A: &str = "『${OFFICIAL}』";\n`],
  ] as const) {
    const found = await tree([["crates/a/src/lib.rs", source]]);
    const result = await run(found);
    await cleanup(found);
    strictEqual(result.code, 1, `${name}: ${result.text}`);
    ok(result.text.includes("copy:crates/a 1"), `${name}: ${result.text}`);
  }
});

await test("a copy in a card Q&A, a style flavour, a document and README is found", async () => {
  for (const [name, path, text] of [
    ["qa", "crates/a/src/lib.rs", `// ${QA}\n`],
    ["style", "crates/a/src/lib.rs", `// ${STYLE}\n`],
    ["document", canonical("alpha.md"), `- 見出し\n${OFFICIAL}\n`],
    ["readme", "README.md", `# 見出し\n${OFFICIAL}\n`],
  ] as const) {
    const found = await tree([[path, text]]);
    const result = await run(found);
    await cleanup(found);
    strictEqual(result.code, 1, `${name}: ${result.text}`);
    ok(result.text.includes("copies of official text"), `${name}: ${result.text}`);
  }
});

await test("a copy in a binary-looking or test file is still found", async () => {
  const cases: readonly (readonly [string, string])[] = [
    ["assets/note.txt", `\0${OFFICIAL}\n`],
    ["ward/a.rs", `#[cfg(test)]\nmod tests {\n    fn a() { let _ = "${OFFICIAL}"; }\n}\n`],
  ];
  for (const [path, text] of cases) {
    const found = await tree([[path, text]]);
    const result = await run(found);
    await cleanup(found);
    strictEqual(result.code, 1, `${path}: ${result.text}`);
    ok(result.text.includes("copies of official text"), `${path}: ${result.text}`);
  }
});

await test("a copy of the glossary, keywords or FAQ is counted apart from the card texts", async () => {
  const found = await tree([["crates/a/src/lib.rs", `// ${REFERENCE}\n`]]);
  const result = await run(found, { list: true });
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("reference:crates/a 1"), result.text);
  ok(
    result.text.includes("copies of the glossary, keywords or FAQ: reference:crates/a 1"),
    result.text,
  );
  ok(result.text.includes("shared with the glossary, keywords or FAQ"), result.text);
  ok(result.text.includes("unmarked copies of official text: 0"), result.text);
});

await test("the card texts and the glossary are counted apart", async () => {
  const found = await tree([["crates/a/src/lib.rs", `// ${OFFICIAL}\n`]], {
    references: [OFFICIAL],
  });
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("copies of official text: copy:crates/a 1"), result.text);
  ok(
    result.text.includes("copies of the glossary, keywords or FAQ: reference:crates/a 1"),
    result.text,
  );
});

await test("a copy of the glossary needs twenty characters", async () => {
  const nineteen = Array.from(REFERENCE).slice(0, 19).join("");
  const found = await tree([["crates/a/src/lib.rs", `// ${nineteen}\n`]]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
});

await test("a marker section is not counted as a copy of the glossary", async () => {
  const source = `// 《文面:90000001》『試験精霊』\n// ｜${REFERENCE}\nfn a() {}\n`;
  const found = await tree([["crates/a/src/lib.rs", source]]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
});

await test("a mark does not exclude a copy of the glossary", async () => {
  for (const [path, source] of [
    ["ward/a.rs", `// ward-ignore refs: 試験用\nconst A: &str = "${REFERENCE}";\n`],
    ["ward/a.ts", `// ward-ignore refs: 試験用\nconst A = "${REFERENCE}";\n`],
  ] as const) {
    const found = await tree([[path, source]]);
    const result = await run(found);
    await cleanup(found);
    strictEqual(result.code, 1, `${path}: ${result.text}`);
    ok(result.text.includes("reference:ward 1"), `${path}: ${result.text}`);
    ok(result.text.includes("the mark excludes no counted string"), `${path}: ${result.text}`);
  }
});

await test("a window without japanese is not a copy of the glossary", async () => {
  // 日本語の行があると、並びは日本語を含むものとして照らされる。日本語を含まない窓だけが外れることを見る。
  const found = await tree([["README.md", `# 試験用の見出し\n${ASCII_REFERENCE}\n`]], {
    references: [ASCII_REFERENCE],
  });
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
});

await test("a missing glossary, keywords or FAQ skips the copy check", async () => {
  const found = await tree([["crates/a/src/lib.rs", `// ${REFERENCE}\n`]], { references: null });
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
  ok(result.text.includes("no glossary.json, keywords.json or faq.json"), result.text);
});

await test("a reference file without texts is an error", async () => {
  const found = await tree([], { references: null });
  await writeFile(join(found.root, "data/fetched/glossary.json"), "{}", "utf8");
  await rejects(
    runFiles(found.root, found.listed, { list: false, copyLength: 20 }),
    /glossary\.json has no texts/u,
  );
  await cleanup(found);
});

await test("a broken reference file is an error with its file", async () => {
  const found = await tree([], { references: null });
  await writeFile(
    join(found.root, "data/fetched/glossary.json"),
    JSON.stringify({ texts: [REFERENCE] }),
    "utf8",
  );
  await writeFile(join(found.root, "data/fetched/keywords.json"), "{", "utf8");
  await rejects(
    runFiles(found.root, found.listed, { list: false, copyLength: 20 }),
    /keywords\.json/u,
  );
  await cleanup(found);
});

await test("a marker section in a Rust comment is not counted", async () => {
  const source = `// 《文面:90000001》『試験精霊』\n// ｜${OFFICIAL}\nfn a() {}\n`;
  const found = await tree([["crates/a/src/lib.rs", source]]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
});

await test("a marker-like line in a string or a non-Rust file is counted", async () => {
  const stringSource = `const A: &str = "\\\n// 《文面:90000001》${OFFICIAL}";\n`;
  for (const [path, source] of [
    ["crates/a/src/lib.rs", stringSource],
    ["ward/a.rs", stringSource],
    ["README.md", `// 《文面:90000001》${OFFICIAL}\n`],
  ] as const) {
    const found = await tree([[path, source]]);
    const result = await run(found);
    await cleanup(found);
    strictEqual(result.code, 1, `${path}: ${result.text}`);
    ok(result.text.includes("copies of official text"), `${path}: ${result.text}`);
  }
});

await test("a mark that excludes a copy is not reported", async () => {
  const source = `// ward-ignore refs: テスト用\nconst A: &str = "${OFFICIAL}";\n`;
  const found = await tree([["ward/a.rs", source]]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
});

await test("a mark inside a test item needs a avoided word", async () => {
  const internal = await tree([["ward/a.rs", testItemWithWord("private/alpha.md")]]);
  const internalResult = await run(internal);
  await cleanup(internal);
  strictEqual(internalResult.code, 1, internalResult.text);
  ok(internalResult.text.includes("the mark excludes no counted string"), internalResult.text);
  const avoidedWord = await tree([["ward/a.rs", testItemWithWord("QZX")]]);
  const publicResult = await run(avoidedWord);
  await cleanup(avoidedWord);
  strictEqual(publicResult.code, 0, publicResult.text);
});

await test("a copy of official text with a bracketed name or a pair is found", async () => {
  for (const [source, official] of [
    [`// ${NAMED}\n`, NAMED],
    [
      "// 試作の精霊は手札を1枚捨ててから『試験精霊』(card:90000001)を山札に戻す。\n",
      "試作の精霊は手札を1枚捨ててから『試験の宝珠』を山札に戻す。",
    ],
  ] as const) {
    const found = await tree([["crates/a/src/lib.rs", source]], {
      cardsJson: JSON.stringify({
        card_details: {
          "90000001": { common: { card_id: 90000001, name: "試験精霊", skill_text: official } },
        },
        specific_effect_card_info: {},
      }),
    });
    const result = await run(found);
    await cleanup(found);
    strictEqual(result.code, 1, result.text);
    ok(result.text.includes("copy:crates/a 1"), result.text);
  }
});

await test("a marked string is not counted", async () => {
  const source = `// ward-ignore refs: 試験用\nconst A: &str = "${OFFICIAL}";\n`;
  const found = await tree([["ward/a.rs", source]]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
});

await test("the public paths are not counted", async () => {
  const found = await tree([
    ["private/alpha.md", `// ${OFFICIAL}\n`],
    ["tools/x.py", `# ${OFFICIAL}\n`],
    ["crates/cards/tests/fetched_copy.rs", `// ${OFFICIAL}\n`],
    [".github/x.yml", `# ${OFFICIAL}\n`],
    ["README.md", "# 見出し\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
});

await test("a public workflow is counted", async () => {
  // 書き出しは `.github/workflows/` を公開版へ入れる。
  const found = await tree([[".github/workflows/x.yml", `# ${OFFICIAL}\n`]]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
});

await test("a deck annotation is not counted", async () => {
  const name = "試験用の長いカード名がここに二十文字より長く続きます";
  const flavour = `試作の精霊『${name}』が2枚引く。`;
  const found = await tree([["fixtures/decks/a.damo", `damo 1\ncard 1 [${name}] count:3\n`]], {
    cardsJson: JSON.stringify({
      card_details: {
        "90000001": { common: { card_id: 90000001, name: "試験精霊", flavour_text: flavour } },
      },
      specific_effect_card_info: {},
    }),
  });
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
});

await test("a string literal with a card name is counted", async () => {
  const found = await tree([["ward/a.rs", 'const A: &str = "試験精霊";\n']]);
  const result = await run(found);
  await cleanup(found);
  ok(result.text.includes("card names in string literals: string-name:ward 1"), result.text);
});

await test("the avoided words are found in the content and in the file name", async () => {
  const found = await tree([
    ["public.md", "QZXがここにある。\n"],
    ["QZX.md", "x\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  ok(result.text.includes("avoided word: public.md:1"), result.text);
  ok(result.text.includes("avoided word: in the file name QZX.md"), result.text);
});

await test("every kind of word in the refs section is used", async () => {
  for (const [name, path, source] of [
    ["task area", "crates/a/src/lib.rs", "// ZED-52\n"],
    ["batch word", "crates/a/src/lib.rs", "// 3ぺろ\n"],
    ["doc path", "crates/a/src/lib.rs", "// private/alpha.md\n"],
    ["avoided word", "crates/a/src/lib.rs", "// QZX\n"],
  ] as const) {
    const found = await tree([[path, source]]);
    const result = await run(found);
    await cleanup(found);
    strictEqual(result.code, 1, `${name}: ${result.text}`);
  }
  const named = await tree([["ward/QZX.ts", "const A = 1;\n"]]);
  const namedResult = await run(named);
  await cleanup(named);
  strictEqual(namedResult.code, 1, namedResult.text);
  ok(namedResult.text.includes("avoided word: in the file name ward/QZX.ts"), namedResult.text);
});

await test("the public shape does not use the words", async () => {
  const found = await tree(
    [
      ["ward/QZX.ts", "// QZX\n// ZED-52\n"],
      ["public.md", "QZXがここにある。\n"],
    ],
    { publicShape: true, cardsJson: null },
  );
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
});

await test("a copy length counts code points, not UTF-16 units", async () => {
  const text = `😀${"あ".repeat(19)}`;
  const data = JSON.stringify({
    card_details: {
      "90000001": { common: { card_id: 90000001, name: "試験精霊", skill_text: text } },
    },
    specific_effect_card_info: {},
  });
  const found = await tree([["crates/a/src/lib.rs", `// ${text}\n`]], { cardsJson: data });
  const result = await run(found, { copyLength: 20 });
  await cleanup(found);
  strictEqual(result.code, 1, result.text);

  const short = await tree([["crates/a/src/lib.rs", `// 😀${"あ".repeat(18)}\n`]], {
    cardsJson: data,
  });
  const shortResult = await run(short, { copyLength: 20 });
  await cleanup(short);
  strictEqual(shortResult.code, 0, shortResult.text);
});

await test("a card text and a glossary copy on the same line are counted apart", async () => {
  const found = await tree([["crates/a/src/lib.rs", `// ${OFFICIAL} ${REFERENCE}\n`]]);
  const result = await run(found, { list: true });
  await cleanup(found);
  strictEqual(result.code, 1, result.text);
  ok(result.text.includes("copy:crates/a 1"), result.text);
  ok(result.text.includes("reference:crates/a 1"), result.text);
  ok(result.text.includes("crates/a/src/lib.rs:1: [copy:crates/a]"), result.text);
  ok(result.text.includes("crates/a/src/lib.rs:1: [reference:crates/a]"), result.text);
});
