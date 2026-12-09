// `refs` のテストが共有する、架空のツリーと見本の文字。
// カード名も探す語も、実在しないものだけを使う。

import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

import { DEVELOPMENT_MARK, parseDevRepo } from "../../lib/devrepo.ts";
import { compareCodePoints } from "../../lib/order.ts";
import { REFERENCE_FILES } from "./data.ts";
import { CANONICAL_DIRECTORY, Patterns } from "./patterns.ts";
import { runFiles, type Options } from "./refs.ts";
import { refsWords, type Words } from "./words-read.ts";

/** 試験用の架空の公式の文面（20文字より長い）。 */
export const OFFICIAL = "試作の精霊が手札を1枚捨ててから架空の山札を2枚引く。";
/** 試験用の架空の文面（スタイルの進化後のフレーバー）。 */
export const STYLE = "試験用の進化後のフレーバーがここから二十文字より長く続く文です。";
/** 試験用の架空の文面（カードQ&A）。 */
export const QA = "試験用のカードQ&Aの問いがここから二十文字より長く続く文です。";
/** 試験用の架空の文面（カード名 `『…』` を含み、名前の前後を合わせても20文字に満たない）。 */
export const NAMED = "試作の精霊『試験の宝珠と星の護符』が2枚引く。";
/** 試験用の架空の用語集・キーワード・FAQの文面。 */
export const REFERENCE = "試験用の用語集の説明がここから二十文字より長く続く文です。";
/** 試験用の架空の日本語を含まない用語（製品名やURLの見本）。 */
export const ASCII_REFERENCE = "sample product name for the reference check";

/** 試験用の語。実在しない分野・ディレクトリ・語だけを使う。 */
export const INTERNAL = "private/";
const ROOT_DOCUMENTS = ["PRIVATE.md", "UNLISTED.md"];
export const DOC_PATH = String.raw`(?:^|[^A-Za-z0-9_./-]|\.\./)private/`;

/** 試験用の正規の文書のパス。 */
export function canonical(path: string): string {
  return `${CANONICAL_DIRECTORY}${path}`;
}
const PRIVATE_DIRECTORIES = [".hidden/"];
const TASK_AREAS = ["ZED", "QUX"];
const BATCH_WORDS = ["ぺろ"];
const AVOIDED_WORDS_ASCII = ["QZX", "QzX", "VEK"];
const AVOIDED_WORD_DOTTED = String.raw`Q\.Z\.X\.`;
const AVOIDED_WORDS_JAPANESE = ["ＱＺＸ", "ぬめら", "ほとろ"];
const AVOIDED_WORDS_CASELESS = ["blorp wint", "zan[- ]?fep"];

/** 試験用の `.devrepo` の中身。 */
export function devRepoText(): string {
  return [
    "# 試験用の開発のリポジトリの目印。",
    "",
    "[refs]",
    `internal-directory\t${INTERNAL}`,
    ...ROOT_DOCUMENTS.map((name) => `root-document\t${name}`),
    ...PRIVATE_DIRECTORIES.map((directory) => `private-directory\t${directory}`),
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
export const WORDS: Words = refsWords(parseDevRepo(devRepoText()));

/** 試験用のカードIDテーブル（架空のカード）。 */
export const CARD_ID_TABLE = [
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
export const PRINTINGS = [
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
export function cardsJson(): string {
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
export interface Tree {
  readonly root: string;
  readonly listed: readonly string[];
}

/** `files` を書いたツリーを作る。`publicShape` なら目印の `.devrepo` を置かない。 */
export async function tree(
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
export async function run(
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
export async function cleanup(found: Tree): Promise<void> {
  await rm(found.root, { recursive: true, force: true });
}

/** 試験用のパターン。 */
export function patterns(): Patterns {
  return new Patterns(WORDS, []);
}

/** 公開版の形のパターン（語が無い）。 */
export function publicPatterns(): Patterns {
  return new Patterns(undefined, []);
}

/** 印の下のテストの項目に、文字列1つを置いたソース。 */
export function testItemWithWord(word: string): string {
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

/** 区分ごとの数を、区分の順に並べた `区分 件数` の並び。 */
export function sortedCounts(counts: ReadonlyMap<string, number>): readonly string[] {
  return [...counts.entries()]
    .map(([area, count]) => `${area} ${count}`)
    .toSorted(compareCodePoints);
}
