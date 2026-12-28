// `ward crate-graph` の文書の比較と、記録した `cargo metadata` から作る文書全体。
import { deepStrictEqual, strictEqual } from "node:assert";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { readMetadata } from "../lib/cargo-metadata.ts";
import { GRAPH_PATH, compareDocument, document, firstDifference } from "./crate-graph.ts";
import { type Row, productRow, toolRow } from "../rules/layers.ts";
import { readCrates } from "../lib/crates.ts";

const RECORDED_ROOT_METADATA = await readFile(
  join(import.meta.dirname, "..", "fixtures", "recorded-root-metadata.json"),
  "utf8",
);

await test("the same document has no difference", () => {
  strictEqual(firstDifference("a.md", "a\nb\n", "a\nb\n"), null);
});

await test("a crlf that normalizes to the same text is no difference", () => {
  strictEqual(firstDifference("a.md", "a\r\nb\r\n", "a\nb\n"), null);
});

await test("the first different line is reported", () => {
  strictEqual(
    firstDifference("a.md", "a\nb\nc\n", "a\nx\nc\n"),
    "crate-graph: a.md differs at line 2\n  a.md: b\n  generated: x",
  );
});

await test("only the last newline is named as such", () => {
  strictEqual(
    firstDifference("a.md", "a\nb\n", "a\nb"),
    "crate-graph: a.md differs: only the last newline (tracked file has one, generated has none)",
  );
  strictEqual(
    firstDifference("a.md", "a\nb", "a\nb\n"),
    "crate-graph: a.md differs: only the last newline (tracked file has none, generated has one)",
  );
});

await test("a missing line is a difference", () => {
  strictEqual(
    firstDifference("a.md", "a\nb\n", "a\nb\nc\n"),
    "crate-graph: a.md differs at line 3\n  a.md: (no line)\n  generated: c",
  );
});

await test("a trailing blank line is a difference", () => {
  strictEqual(
    firstDifference("a.md", "a\nb\n\n", "a\nb\n"),
    "crate-graph: a.md differs at line 3\n  a.md: \n  generated: (no line)",
  );
  strictEqual(
    firstDifference("a.md", "a\nb\n", "a\nb\n\n"),
    "crate-graph: a.md differs at line 3\n  a.md: (no line)\n  generated: ",
  );
});

await test("the check fails on a stale graph and passes on the same text", async () => {
  const root = await mkdtemp(join(tmpdir(), "ward-crate-graph-"));
  try {
    await mkdir(join(root, "docs"), { recursive: true });
    await writeFile(join(root, GRAPH_PATH), "# a\nold\n");
    const stale = await compareDocument(root, "# a\nnew\n");
    strictEqual(stale.code, 1);
    strictEqual(
      stale.line,
      `crate-graph: ${GRAPH_PATH} differs at line 2\n  ${GRAPH_PATH}: old\n  generated: new`,
    );
    const same = await compareDocument(root, "# a\r\nold\r\n");
    strictEqual(same.code, 0);
    strictEqual(same.line, `${GRAPH_PATH} is up to date`);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

await test("the document from the recorded metadata has the layer table the rules and a diagram per group", () => {
  const metadata = readMetadata(null, true, RECORDED_ROOT_METADATA, "");
  const crates = readCrates("C:\\w", metadata);
  const lines = [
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
    "| 段 | crate | 共通すること |",
    "| --- | --- | --- |",
    "| 入口 | — | 入力装置（画面）。bin を持つ crate はこの段にだけいて、ほかの crate はこれらを通常の依存で読まない |",
    "| 窓口 | — | 入力装置ごとに1つ。その入口が読む窓口（`cardsim-app` は画面に隠れた情報を渡さない） |",
    "| サービス | — | アプリケーションサービス。サイト・DB・ファイル・目のプロセス・対局を回す |",
    "| 対局者 | — | エージェント（時刻・スレッドを使い、I/Oを行わない） |",
    "| 組み合わせ | `cardsim-record` | 素材を組み合わせて答えか別の形を作る |",
    "| 素材 | `cardsim-kamo` | core と値だけを読み、それぞれ1つのことを知る |",
    "| 値 | — | 対局に持ち込む値と、プロセスの間で受け渡す値 |",
    "| 土台 | `cardsim-core` | 下に何も持たない |",
    "",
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
    "| 段 | crate | 共通すること |",
    "| --- | --- | --- |",
    "| 入口 | — | 引数を読み、画面を枠に登録する。bin を持つ |",
    "| 画面 | — | 左の一覧の行1つにつき1つ。ほかの画面を知らない |",
    "| 枠 | — | ウィンドウ・メニュー・左の一覧と、画面が共有する状態。どの画面も知らない |",
    "| 盤面 | — | 渡された1枚の盤面を描き、押された場所を返す。共有する状態も対局の決まりも知らない |",
    "| 部品 | — | 色・絵・札など、どの画面も使う見た目。状態を持つビューを知らない |",
    "| 再生 | — | いつ、どの盤面と、どの動きを出すかを決める。gpuiも時刻も知らない |",
    "",
    "## crate ごとの表",
    "",
    "| ディレクトリ | 区分 | 性質 | 種類 | bin | examples | 直接の内部依存（`dev`・`build` は印） |",
    "| --- | --- | --- | --- | --- | --- | --- |",
    "| `crates/core` | 土台 | 純粋 | lib | — | — | — |",
    "| `crates/kamo` | 素材 | 純粋 | lib | — | — | cardsim-core |",
    "| `crates/mock-site` | 道具 | shell | lib+bin | `cardsim-mock-site` | — | cardsim-kamo(dev) |",
    "| `crates/record` | 組み合わせ | 純粋 | lib | — | — | cardsim-core, cardsim-kamo(dev+normal) |",
    "",
    "## 製品",
    "",
    "```mermaid",
    "graph TD",
    '    subgraph combination["組み合わせ"]',
    "        record",
    "    end",
    '    subgraph material["素材"]',
    "        kamo",
    "    end",
    '    subgraph foundation["土台（どこからでも読める。矢印は描かない）"]',
    "        core",
    "    end",
    "    combination ~~~ material",
    "    material ~~~ foundation",
    "    record --> kamo",
    "    classDef shell fill:#f3e3c8,color:#000",
    "    classDef threaded fill:#dcd3ef,color:#000",
    "    classDef pure fill:#d6e8f5,color:#000",
    "    class record,kamo,core pure",
    "```",
    "",
    "## 道具",
    "",
    "```mermaid",
    "graph TD",
    '    subgraph tool["道具"]',
    "        mock-site",
    "    end",
    "    mock-site -.-> kamo",
    "```",
  ];
  deepStrictEqual(document(crates, sampleTable()), `${lines.join("\n")}\n`);
});

/** 記録したワークスペースの段と性質。本物の表を写さず、記録した crate の行だけを持つ。 */
function sampleTable(): readonly Row[] {
  return [
    productRow("cardsim-core", "foundation", "pure"),
    productRow("cardsim-kamo", "material", "pure"),
    productRow("cardsim-record", "combination", "pure"),
    toolRow("cardsim-mock-site", "shell"),
  ];
}
