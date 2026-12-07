// `refs` の判定。外部のプロセス（git）は起動せず、一時ディレクトリの小さなツリーで確かめる。
// カード名も探す語も、実在しないものだけを使う。判定の見本が内部の形を文字列で持つ行は、直前に `// ward-ignore refs: <理由>` の行を置いて除く。
import { rejects, deepStrictEqual, ok, strictEqual, throws } from "node:assert";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";

import { DEVELOPMENT_MARK, parseDevRepo, readDevRepo, type Sections } from "../../lib/devrepo.ts";
import { compareCodePoints } from "../../lib/order.ts";
import { Corpus, copyText, officialText } from "./copy.ts";
import {
  inKatakanaRun,
  loadCards,
  loadExcludedNameParts,
  nameParts,
  parseStats,
  REFERENCE_FILES,
  textLines,
} from "./data.ts";
import { markedItems } from "../../lib/item-marks.ts";
import { blankMarkedStrings, typescriptMarks } from "./marks.ts";
import {
  CANONICAL_AREA,
  CANONICAL_DIRECTORY,
  canonicalDocuments,
  codeFiles,
  isToolCode,
  outsidePublic,
  Patterns,
} from "./patterns.ts";
import { NameMatcher, parseArguments, run as runCommand, runFiles, type Options } from "./refs.ts";
import { refsWords, type Words } from "./words-read.ts";
import { blankTestItems, lex } from "../../lib/rust-lex.ts";

/** 試験用の架空の公式の文面（20文字より長い）。 */
const OFFICIAL = "試作の精霊が手札を1枚捨ててから架空の山札を2枚引く。";
/** 試験用の架空の文面（スタイルの進化後のフレーバー）。 */
const STYLE = "試験用の進化後のフレーバーがここから二十文字より長く続く文です。";
/** 試験用の架空の文面（カードQ&A）。 */
const QA = "試験用のカードQ&Aの問いがここから二十文字より長く続く文です。";
/** 試験用の架空の文面（カード名 `『…』` を含み、名前の前後を合わせても20文字に満たない）。 */
const NAMED = "試作の精霊『試験の宝珠と星の護符』が2枚引く。";
/** 試験用の架空の用語集・キーワード・FAQの文面。 */
const REFERENCE = "試験用の用語集の説明がここから二十文字より長く続く文です。";
/** 試験用の架空の日本語を含まない用語（製品名やURLの見本）。 */
const ASCII_REFERENCE = "sample product name for the reference check";

/** 試験用の語。実在しない分野・ディレクトリ・語だけを使う。 */
const INTERNAL = "private/";
const ROOT_DOCUMENTS = ["PRIVATE.md", "UNLISTED.md"];
const DOC_PATH = String.raw`(?:^|[^A-Za-z0-9_./-]|\.\./)private/`;

/** 試験用の正規の文書のパス。 */
function canonical(path: string): string {
  return `${CANONICAL_DIRECTORY}${path}`;
}
const TASK_AREAS = ["ZED", "QUX"];
const BATCH_WORDS = ["ぺろ"];
const AVOIDED_WORDS_ASCII = ["QZX", "QzX", "VEK"];
const AVOIDED_WORD_DOTTED = String.raw`Q\.Z\.X\.`;
const AVOIDED_WORDS_JAPANESE = ["ＱＺＸ", "ぬめら", "ほとろ"];
const AVOIDED_WORDS_CASELESS = ["blorp wint", "zan[- ]?fep"];

/** 試験用の `.devrepo` の中身。 */
function devRepoText(): string {
  return [
    "# 試験用の開発のリポジトリの目印。",
    "",
    "[refs]",
    `internal-directory\t${INTERNAL}`,
    ...ROOT_DOCUMENTS.map((name) => `root-document\t${name}`),
    `doc-path\t${DOC_PATH}`,
    ...TASK_AREAS.map((area) => `task-area\t${area}`),
    ...BATCH_WORDS.map((word) => `batch-word\t${word}`),
    ...AVOIDED_WORDS_ASCII.map((word) => `avoided-word-ascii\t${word}`),
    `avoided-word-dotted\t${AVOIDED_WORD_DOTTED}`,
    ...AVOIDED_WORDS_JAPANESE.map((word) => `avoided-word-japanese\t${word}`),
    ...AVOIDED_WORDS_CASELESS.map((word) => `avoided-word-caseless\t${word}`),
    "",
  ].join("\n");
}

/** 試験用の語（`.devrepo` の中身から読む）。 */
const WORDS: Words = refsWords(parseDevRepo(devRepoText()));

/** 試験用のカードIDテーブル（架空のカード）。 */
const CARD_ID_TABLE = [
  "90000001 0 2 0 3 2 2 0 0",
  "90000002 0 2 1 1 0 0 0 0",
  "90000003 0 2 0 2 2 2 0 0",
  "90000005 0 2 0 2 2 2 0 0",
  "90000006 0 2 0 2 2 2 0 0",
  "90000007 0 2 0 2 2 2 0 0",
  "90000010 0 2 1 1 0 0 0 0",
  "90000012 0 2 3 0 0 0 0 0",
].join("\n");

/** 印刷の表。91000001は90000001の再録。 */
const PRINTINGS = [
  "90000001 90000001 10010",
  "90000002 90000002 10010",
  "90000003 90000003 10010",
  "90000005 90000005 10010",
  "90000006 90000006 10010",
  "90000007 90000007 10010",
  "90000010 90000010 10010",
  "90000012 90000012 10010",
  "91000001 90000001 10009",
].join("\n");

/** 試験用のカードのデータ。 */
function cardsJson(): string {
  return JSON.stringify({
    card_details: {
      "90000001": {
        common: { card_id: 90000001, name: "試験精霊", skill_text: OFFICIAL },
        style_card_list: [],
      },
      "90000002": {
        common: { card_id: 90000002, name: "験試の秘術", skill_text: "験試の秘術。" },
        style_card_list: [],
        questions: [{ question: QA, answer: "答え。" }],
      },
      "90000003": {
        common: { card_id: 90000003, name: "レプリカ", skill_text: NAMED },
        style_card_list: [],
      },
      "90000005": {
        common: { card_id: 90000005, name: "検証用の守り手" },
        style_card_list: [{ name: "検証用の見た目", evo_flavour_text: STYLE }],
      },
      "90000006": { common: { card_id: 90000006, name: "象牙の塔・ホシゾラ" } },
      "90000007": { common: { card_id: 90000007, name: "星読み・コア" } },
      "90000010": { common: { card_id: 90000010, name: "験試の秘術" } },
      "91000001": {
        common: { card_id: 91000001, name: "試験精霊", base_card_id: 90000001 },
      },
    },
    specific_effect_card_info: {
      "90000012": { specific_effect_type: 1, cost: 0, skill_text: "守護を持つ。" },
    },
    tribe_names: {},
  });
}

/** 試験用のツリー。 */
interface Tree {
  readonly root: string;
  readonly listed: readonly string[];
}

/** `files` を書いたツリーを作る。`publicShape` なら目印の `.devrepo` を置かない。 */
async function tree(
  files: readonly (readonly [string, string])[],
  options: {
    publicShape?: boolean;
    cardsJson?: string | null;
    references?: readonly string[] | null;
    rulesNotes?: string | null;
  } = {},
): Promise<Tree> {
  const root = await mkdtemp(join(tmpdir(), "refs-"));
  const write = async (path: string, text: string): Promise<void> => {
    const full = join(root, path);
    await mkdir(dirname(full), { recursive: true });
    await writeFile(full, text);
  };
  const listed: string[] = [];
  if (options.publicShape !== true) {
    await write(DEVELOPMENT_MARK, devRepoText());
  }
  const cards = options.cardsJson === undefined ? cardsJson() : options.cardsJson;
  if (cards !== null) {
    await write("data/fetched/cards.json", cards);
  }
  const references = options.references === undefined ? [REFERENCE] : options.references;
  if (references !== null && options.publicShape !== true) {
    // 取得したデータは追跡しないので、`git ls-files` の一覧には入らない。カードのデータと同じ扱い。
    for (const file of REFERENCE_FILES) {
      await write(`data/fetched/${file}`, JSON.stringify({ texts: references }));
    }
  }
  await write("crates/cards/card_id_table.txt", `${CARD_ID_TABLE}\n`);
  await write("crates/cards/card_printings.txt", `${PRINTINGS}\n`);
  await write("ward/rules/excluded-name-parts.txt", "# 試験用の一覧\n");
  if (options.rulesNotes !== null) {
    // ward-ignore refs: 判定の見本の表の場所
    await write(`${INTERNAL}rules-notes.md`, options.rulesNotes ?? "# 試験用のノート\n");
  }
  listed.push("crates/cards/card_id_table.txt", "crates/cards/card_printings.txt");
  listed.push("ward/rules/excluded-name-parts.txt");
  for (const [path, text] of files) {
    await write(path, text);
    listed.push(path);
  }
  return { root, listed };
}

/** ツリーで `runFiles` を回し、報告を集める。 */
async function run(
  found: Tree,
  options: Partial<Options> = {},
): Promise<{ readonly code: number; readonly text: string }> {
  const lines: string[] = [];
  const code = await runFiles(
    found.root,
    found.listed,
    { list: options.list ?? false, copyLength: options.copyLength ?? 20 },
    (line) => lines.push(line),
  );
  return { code, text: lines.join("\n") };
}

/** ツリーを片付ける。 */
async function cleanup(found: Tree): Promise<void> {
  await rm(found.root, { recursive: true, force: true });
}

/** 試験用のパターン。 */
function patterns(): Patterns {
  return new Patterns(WORDS, []);
}

/** 公開版の形のパターン（語が無い）。 */
function publicPatterns(): Patterns {
  return new Patterns(undefined, []);
}

// --- `.devrepo` の読み -------------------------------------------------------

await test("a devrepo without the mark has no sections", async () => {
  const found = await tree([], { publicShape: true, cardsJson: null });
  const repo = await readDevRepo(found.root);
  await cleanup(found);
  deepStrictEqual(repo, { shape: "public", sections: undefined });
});

await test("a devrepo is read into sections of a kind and a value", () => {
  const sections: Sections = parseDevRepo(
    ["# 注", "", "[refs]", "internal-directory\tprivate/", "avoided-word-ascii\t sp ace ", ""].join(
      "\n",
    ),
  );
  const entries = sections.get("refs") ?? [];
  strictEqual(entries.length, 2);
  deepStrictEqual(entries[0], { kind: "internal-directory", value: "private/", line: 4 });
  deepStrictEqual(entries[1], { kind: "avoided-word-ascii", value: " sp ace ", line: 5 });
});

await test("a devrepo with a shape error names the line", () => {
  for (const [text, expected] of [
    ["[other]\nkind\tvalue\n", /:1: unknown section/u],
    ["[refs]\nkind\tvalue\n[refs]\n", /:3: the section \[refs\] is written twice/u],
    ["kind\tvalue\n[refs]\n", /:1: a line before the first section header/u],
    ["[refs]\nkind value\n", /:2: write a kind and a value separated by a tab/u],
  ] as const) {
    throws(() => parseDevRepo(text), expected);
  }
});

await test("a devrepo without the refs section is an error", async () => {
  const found = await tree([]);
  await writeFile(join(found.root, DEVELOPMENT_MARK), "# 注\n");
  await rejects(runFiles(found.root, found.listed, { list: false, copyLength: 20 }), {
    message: /no \[refs\] section/u,
  });
  await cleanup(found);
});

await test("the refs section needs every kind", () => {
  throws(() => refsWords(parseDevRepo("# 注\n")), /no \[refs\] section/u);
  throws(
    () => refsWords(parseDevRepo("[refs]\nunknown\tx\n")),
    /unknown kind in \[refs\]: unknown/u,
  );
  // 正規の文書のディレクトリは語ではないので、この種類は知らない。
  throws(
    () => refsWords(parseDevRepo(`[refs]\ncanonical-directory\t${CANONICAL_DIRECTORY}\n`)),
    /unknown kind in \[refs\]: canonical-directory/u,
  );
  // 1行だけの種類。
  const missingOne = devRepoText().replace("avoided-word-dotted\tQ\\.Z\\.X\\.\n", "");
  throws(() => refsWords(parseDevRepo(missingOne)), /has no avoided-word-dotted/u);
  // 複数行の種類（1行も無いこと）。
  const missingMany = devRepoText().replace(/task-area\t(?:ZED|QUX)\n/gu, "");
  throws(() => refsWords(parseDevRepo(missingMany)), /has no task-area/u);
});

await test("a single kind written twice and an empty value are errors", () => {
  // 1行だけの種類の2行目。黙ってどちらかを選ばない。
  const twice = devRepoText().replace(
    `internal-directory\t${INTERNAL}\n`,
    `internal-directory\t${INTERNAL}\ninternal-directory\tother/\n`,
  );
  throws(() => refsWords(parseDevRepo(twice)), /:5: internal-directory is written more than once/u);
  // 空の値は空の選択肢になって何にでも当たる。1行だけの種類と複数行の種類の両方。
  const emptyOne = devRepoText().replace(`internal-directory\t${INTERNAL}`, "internal-directory\t");
  throws(() => refsWords(parseDevRepo(emptyOne)), /:4: the value of internal-directory is empty/u);
  const emptyMany = devRepoText().replace("[refs]\n", "[refs]\ntask-area\t\n");
  throws(() => refsWords(parseDevRepo(emptyMany)), /:4: the value of task-area is empty/u);
});

await test("a value keeps the spaces around it", () => {
  const text = devRepoText().replace(
    "internal-directory\tprivate/",
    "internal-directory\t private/ ",
  );
  const words = refsWords(parseDevRepo(text));
  strictEqual(words.internalDirectory, " private/ ");
});

// --- カードのデータ ----------------------------------------------------------

await test("every text field of a card is collected", async () => {
  const found = await tree([], { cardsJson: cardsJson() });
  const cards = await loadCards(found.root);
  await cleanup(found);
  const texts = cards.texts.toSorted();
  ok(texts.includes(OFFICIAL));
  ok(texts.includes(STYLE));
  ok(texts.includes(QA));
  ok(texts.includes(NAMED));
});

await test("names are looked up by id, style, reprint and crest", async () => {
  const found = await tree([], { cardsJson: cardsJson() });
  const cards = await loadCards(found.root);
  await cleanup(found);
  deepStrictEqual(cards.names.get(90000001), ["試験精霊"]);
  deepStrictEqual(cards.names.get(90000005), ["検証用の守り手", "検証用の見た目"]);
  deepStrictEqual(cards.names.get(91000001), ["試験精霊"]);
  deepStrictEqual(cards.names.get(90000012), ["クレスト：験試の秘術"]);
});

await test("stats follow the card kind and the printing of a card", async () => {
  const stats = parseStats(`${CARD_ID_TABLE}\n`, `${PRINTINGS}\n`);
  strictEqual(stats.get(90000001), "3コスト 2/2");
  strictEqual(stats.get(90000002), "1コスト スペル");
  strictEqual(stats.get(90000003), "2コスト 2/2");
  strictEqual(stats.get(90000012), "クレスト");
  strictEqual(stats.get(91000001), "3コスト 2/2");
  strictEqual(stats.get(99999999), undefined);
});

await test("a broken row of the card ID table names its line", () => {
  const broken = `${CARD_ID_TABLE}\n90000008 0 2\n`;
  let error: unknown;
  try {
    parseStats(broken, `${PRINTINGS}\n`);
  } catch (caught) {
    error = caught;
  }
  ok(error instanceof Error);
  ok(error.message.includes("card_id_table.txt line 9"), error.message);
});

await test("the exclusion list is read with its reasons", async () => {
  const found = await tree([]);
  await writeFile(
    join(found.root, "ward/rules/excluded-name-parts.txt"),
    "# 見出しの行は飛ばす\n\nライフ\t体力の表示に使う一般の語。\nコア\t演算の単位を指す一般の語。\n",
  );
  const excluded = await loadExcludedNameParts(found.root);
  await cleanup(found);
  deepStrictEqual(excluded, [
    ["ライフ", "体力の表示に使う一般の語。"],
    ["コア", "演算の単位を指す一般の語。"],
  ]);
});

await test("name parts follow the last middle dot and leave out short and whole names", () => {
  deepStrictEqual(nameParts(["旧き天剣・星読み・ホシゾラ"], new Set()), ["ホシゾラ"]);
  deepStrictEqual(
    nameParts(["象牙の塔・コア", "星読み・ホシゾラ", "ホシゾラ", "中黒のない名前"], new Set()),
    [],
  );
  deepStrictEqual(nameParts(["表裏の探偵・ライフ"], new Set(["ライフ"])), []);
  deepStrictEqual(nameParts(["前のコア・ホシゾラ", "後のコア・ホシゾラ"], new Set()), ["ホシゾラ"]);
  strictEqual(inKatakanaRun("アホシゾラ", 1, 5), true);
  strictEqual(inKatakanaRun("連携・ホシゾラ展開", 3, 7), false);
});

// --- 正規表現と1行の判定 ----------------------------------------------------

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

await test("the doc pattern joins the internal path and the canonical directory", () => {
  const p = patterns();
  const doc = p.linePatterns.find(([kind]) => kind === "doc")?.[1];
  // 内部のディレクトリの語に、コードの定数の正規の文書のディレクトリを足したもの。
  strictEqual(doc?.source, new RegExp(`${DOC_PATH}|${CANONICAL_DIRECTORY}`, "u").source);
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
  const events = "[arch:hidden-state.events]";
  const fact = "[fact:deck.draw-random]";
  const kamo = "[kamo:values]";
  deepStrictEqual(p.definition(`- ${order} text`), ["rule", "fusion.material-order"]);
  deepStrictEqual(p.definition(`  - ${events} text`), ["arch", "hidden-state.events"]);
  deepStrictEqual(p.definition(`- ${fact} text`), ["fact", "deck.draw-random"]);
  deepStrictEqual(p.definition(`\`${kamo}\``), ["kamo", "values"]);
  deepStrictEqual(p.definition(`\`${kamo}\` `), ["kamo", "values"]);
  strictEqual(p.definition(`- ${kamo} text`), undefined);
  strictEqual(p.definition(`## 値の行 ${kamo}`), undefined);
  strictEqual(p.definition(kamo), undefined);
  strictEqual(p.definition(`値は \`${kamo}\` が引く`), undefined);
  strictEqual(p.definition(`see ${order}`), undefined);
  deepStrictEqual(p.anchorRefs(`see ${order} [arch:c] ${fact} ${kamo}`), [
    ["rule", "fusion.material-order"],
    ["arch", "c"],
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

// --- 印 ----------------------------------------------------------------------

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
  const measured = blankTestItems(source);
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

// --- 写し --------------------------------------------------------------------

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

/** 印の下のテストの項目に、文字列1つを置いたソース。 */
function testItemWithWord(word: string): string {
  return [
    "// ward-ignore refs: テスト用",
    "#[cfg(test)]",
    "mod tests {",
    "    fn a_test() {",
    `        let _ = "${word}";`,
    "    }",
    "}",
    "",
  ].join("\n");
}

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

await test("the code files and canonical documents come from the list", () => {
  const listed = [
    "crates/a/src/lib.rs",
    "crates/a/README.md",
    "cratesx/a.rs",
    "tools/x.ps1",
    "ward/a.rs",
    "internal/devtask/src/a.rs",
    "ward/npm-deps.ts",
    "wardx/a.ts",
    canonical("alpha.md"),
    canonical("arch/beta.md"),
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
    canonical("arch/beta.md"),
    "crates/kamo/spec.md",
  ]);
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
    [".github/workflows/x.yml", `# ${OFFICIAL}\n`],
    ["README.md", "# 見出し\n"],
  ]);
  const result = await run(found);
  await cleanup(found);
  strictEqual(result.code, 0, result.text);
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

// --- 印の行とカードの対 ------------------------------------------------------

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

await test("a string literal with a card name is counted", async () => {
  const found = await tree([["ward/a.rs", 'const A: &str = "試験精霊";\n']]);
  const result = await run(found);
  await cleanup(found);
  ok(result.text.includes("card names in string literals: string-name:ward 1"), result.text);
});

// --- 正規の文書 --------------------------------------------------------------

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

// --- 公開版の語と形 ----------------------------------------------------------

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
  strictEqual(outsidePublic("internal/devtask/src/main.rs", WORDS), true);
  strictEqual(outsidePublic("crates/core/src/lib.rs", WORDS), false);
  strictEqual(outsidePublic("ml/az_net.py", WORDS), true);
  strictEqual(outsidePublic("crates/cards/tests/fetched_card_text.rs", WORDS), true);
  strictEqual(outsidePublic("crates/cards/tests/other.rs", WORDS), false);
  strictEqual(outsidePublic("fixtures/eye/a.json", WORDS), true);
  strictEqual(outsidePublic("fixtures/decks/a.damo", WORDS), false);
  strictEqual(outsidePublic("README.md", WORDS), false);
  strictEqual(outsidePublic("PRIVATE.md", WORDS), true);
  strictEqual(outsidePublic("UNLISTED.md", WORDS), true);
  // 語の無い公開版の形では、内部の文書のディレクトリとルートの文書を知らない。
  strictEqual(outsidePublic("private/areas/x.md", undefined), false);
  strictEqual(outsidePublic("PRIVATE.md", undefined), false);
  strictEqual(outsidePublic("internal/devtask/src/main.rs", undefined), true);
  strictEqual(outsidePublic("README.md", undefined), false);
});

await test("the tool code is only ward", () => {
  strictEqual(isToolCode("ward/crate-graph.ts"), true);
  strictEqual(isToolCode("crates/core/src/lib.rs"), false);
  strictEqual(isToolCode("internal/devtask/src/main.rs"), false);
  strictEqual(isToolCode("crates/data/src/lib.rs"), false);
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

await test("a broken cards.json is an error", async () => {
  const found = await tree([], { cardsJson: "{" });
  await rejects(
    runFiles(found.root, found.listed, { list: false, copyLength: 20 }),
    /invalid JSON/u,
  );
  await cleanup(found);
});

await test("invalid UTF-8 in cards.json is an error", async () => {
  const found = await tree([]);
  await writeFile(join(found.root, "data/fetched/cards.json"), Buffer.from([0x7b, 0xff, 0x7d]));
  await rejects(
    runFiles(found.root, found.listed, { list: false, copyLength: 20 }),
    /invalid UTF-8/u,
  );
  await cleanup(found);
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

await test("the parsed default copy length is twenty", () => {
  deepStrictEqual(parseArguments([]), { list: false, copyLength: 20 });
  deepStrictEqual(parseArguments(["--list", "--copy-length", "10"]), {
    list: true,
    copyLength: 10,
  });
});

await test("the doc names come from the list of files", () => {
  const p = Patterns.fromFiles(["private/alpha.md", canonical("arch/beta.md"), "README.md"], WORDS);
  ok(p.lineReferenceKinds("see alpha.md").includes("doc"));
  ok(p.lineReferenceKinds("see beta.md").includes("doc"));
  ok(!p.lineReferenceKinds("see README.md").includes("doc"));
});

await test("without the words only the canonical doc names are read", () => {
  const p = Patterns.fromFiles(
    ["private/alpha.md", canonical("arch/beta.md"), "README.md"],
    undefined,
  );
  ok(p.lineReferenceKinds("see beta.md").includes("doc"));
  ok(!p.lineReferenceKinds("see alpha.md").includes("doc"));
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

// --- 報告 --------------------------------------------------------------------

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

/** 区分ごとの数を、区分の順に並べた `区分 件数` の並び。 */
function sortedCounts(counts: ReadonlyMap<string, number>): readonly string[] {
  return [...counts.entries()]
    .map(([area, count]) => `${area} ${count}`)
    .toSorted(compareCodePoints);
}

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
  strictEqual(errors.length, 3, errors.join("\n"));
});
