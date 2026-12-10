// `pnpm ward crate-graph`：crate の段の表、依存の図、段をまたぐ約束を追跡するファイルに書き出す。
//
// 表と図はルートのワークスペースの `cargo metadata` から作る。crate の段と性質は `layers.TABLE` が決める。
// 通常の依存が段に従わない所があれば、図を書かずに1で終わる。
// `--check` は追跡するファイルと比べ、違えば最初の違いを出して1で終わる。
// `pnpm ward check` の `crate-graph` がこれで図の古さと段の違反を見る。
import { readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { parseArgs } from "node:util";

import { startCommand } from "../lib/arguments.ts";
import { loadMetadata } from "../lib/cargo-metadata.ts";
import { type CrateInfo, GROUPS, diagram, groupLabel, readCrates, table } from "../lib/crates.ts";
import { describeError } from "../lib/json.ts";
import {
  type Row,
  TABLE,
  foldScreens,
  layerTable,
  screenTable,
  violations,
} from "../rules/layers.ts";

// ward-ignore refs: 図の出力先
/** 図の出力先（リポジトリのルートから）。 */
export const GRAPH_PATH = "docs/crate-graph.md";

/** 使い方。 */
const USAGE = "usage: pnpm ward crate-graph [--check]";

/** 段の違反を出し、図を作り、書くか `--check` で比べる。 */
export async function run(root: string, args: readonly string[]): Promise<number> {
  const start = startCommand(args, { flags: ["--check"] }, USAGE);
  if (start !== undefined) {
    return start;
  }
  const parsed = parseArguments(args);
  if (parsed === null) {
    return 2;
  }
  try {
    const metadata = await loadMetadata(root, { manifestPath: null, noDeps: true });
    const crates = readCrates(root, metadata);
    const found = violations(crates, TABLE);
    if (found.length > 0) {
      console.log(found.join("\n"));
      return 1;
    }
    const text = document(crates, TABLE);
    if (parsed.check) {
      const compared = await compareDocument(root, text);
      console.log(compared.line);
      return compared.code;
    }
    try {
      await writeFile(join(root, GRAPH_PATH), text);
    } catch (error) {
      throw new Error(`cannot write ${GRAPH_PATH}: ${describeError(error)}`, { cause: error });
    }
    console.log(`wrote ${GRAPH_PATH} (${lines(text).length.toString()} lines)`);
    return 0;
  } catch (error) {
    console.error(describeError(error));
    return 1;
  }
}

/** 図の文書。日時・時間は書かない（同じ作業ツリーから同じ文書にする）。 */
export function document(crates: readonly CrateInfo[], layers: readonly Row[]): string {
  const header = [
    "# crate の依存の図",
    "",
    "このファイルは `pnpm ward crate-graph` が作る。手で直さない。",
    "`pnpm ward check` の `crate-graph` が `--check` で古さを見る。直すのは `pnpm ward crate-graph`。",
    "",
    "ルートのワークスペースの crate を段に分ける。段は依存の高さで、通常の依存は下の段だけを向く。道具は段の外に置く。図は製品・画面の中・道具の3つで、図の中の名前は `cardsim-` を省く。表と検査の文は正式な名前で書く。性質（shell・スレッドを使う・純粋）は段と別の軸で、図では色で分ける。製品の図は通常の依存を描き、ほかの道でも届く矢印（段を飛ばして直に読む所。消すかを判断する材料）は細い灰色の破線にする。土台は下に何も持たず、どこから読んでもよい段なので、土台への矢印は描かない（crate ごとの表にはある）。",
    "",
    "画面（`cardsim-gui` と `cardsim-gui-*`）は、1つの入口をいくつもの crate に分けたもので、中だけの段を持つ。段の表と製品の図では1つの `cardsim-gui` にまとめる。",
    "",
    "## 段の表",
    "",
  ].join("\n");
  const rules = [
    "## 段をまたぐ3つの約束",
    "",
    "- 矢印は下の段だけを向く。同じ段で横に依存したくなったら、新しい段が要る。",
    "- 概念の置き場は1つ。同じ数の組を2つの型で持ちたくなったら、値の段に下ろす。",
    "- 純粋なものは使い手の数でなく性質で置き、shell に置かない。",
    "",
    "## 入口の原則",
    "",
    "bin を持つのは入口だけ。入口は入力装置ごとに1つの窓口を読み、窓口どうしは呼び合わない。",
    "",
    "## 画面の中の段",
    "",
    "画面の crate は、画面の中では下の段だけを、画面の外では `cardsim-app` だけを読む。画面の crate を読むのは画面の crate だけ。",
    "",
  ].join("\n");
  const perCrate = ["## crate ごとの表", ""].join("\n");
  const folded = foldScreens(crates, layers);
  let text = `${header}\n${layerTable(folded.table)}\n${rules}\n${screenTable(layers)}\n${perCrate}\n${table(crates, layers)}`;
  for (const group of GROUPS) {
    const picture = diagram(crates, layers, group);
    if (picture !== null) {
      text += `\n## ${groupLabel(group)}\n\n\`\`\`mermaid\n${picture}\`\`\`\n`;
    }
  }
  return text;
}

/** 図を比べる。違えば最初の違いを出して1を返す。 */
export async function compareDocument(
  root: string,
  generated: string,
): Promise<{ readonly code: number; readonly line: string }> {
  let tracked: string;
  try {
    tracked = await readFile(join(root, GRAPH_PATH), "utf8");
  } catch (error) {
    throw new Error(
      `cannot read ${GRAPH_PATH}: ${describeError(error)}; write it with \`pnpm ward crate-graph\``,
      { cause: error },
    );
  }
  const difference = firstDifference(GRAPH_PATH, tracked, generated);
  if (difference === null) {
    return { code: 0, line: `${GRAPH_PATH} is up to date` };
  }
  return { code: 1, line: difference };
}

/** 追跡するファイルと作った文書の最初の違い。違いが無ければ `null`。 */
export function firstDifference(path: string, tracked: string, generated: string): string | null {
  const trackedText = normalize(tracked);
  const generatedText = normalize(generated);
  if (trackedText === generatedText) {
    return null;
  }
  const old = lines(trackedText);
  const next = lines(generatedText);
  if (old.length === next.length && old.every((line, index) => line === next[index])) {
    return `crate-graph: ${path} differs: only the last newline (tracked file ${newlineWord(trackedText)}, generated ${newlineWord(generatedText)})`;
  }
  const length = Math.max(old.length, next.length);
  for (let index = 0; index < length; index += 1) {
    const before = old[index] === undefined ? "(no line)" : old[index];
    const after = next[index] === undefined ? "(no line)" : next[index];
    if (before === after) {
      continue;
    }
    return `crate-graph: ${path} differs at line ${(index + 1).toString()}\n  ${path}: ${before}\n  generated: ${after}`;
  }
  return null;
}

/** 比べる前に改行をLFにそろえる（CRLFで保存しただけの違いは違いにしない）。 */
function normalize(text: string): string {
  return text.replaceAll("\r\n", "\n");
}

/** LFで区切った行。末尾の改行は行を作らず、空の文字列は0行。 */
export function lines(text: string): readonly string[] {
  if (text === "") {
    return [];
  }
  const parts = text.split("\n");
  if (parts.at(-1) === "") {
    parts.pop();
  }
  return parts;
}

function newlineWord(text: string): string {
  return text.endsWith("\n") ? "has one" : "has none";
}

/** `--check` を読む。誤りなら標準エラーに出して `null`。 */
function parseArguments(args: readonly string[]): { readonly check: boolean } | null {
  let check: boolean;
  try {
    const parsed = parseArgs({
      args,
      options: { check: { type: "boolean" } },
      allowPositionals: false,
      strict: true,
    });
    check = parsed.values.check === true;
  } catch (error) {
    console.error(describeError(error));
    console.error(USAGE);
    return null;
  }
  return { check };
}
