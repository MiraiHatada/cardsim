// `ward crate-graph` の段の表と、通常の依存が段に従うかの検査。
import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { test } from "node:test";

import { PURE_CRATES } from "./allowed-crates.ts";
import { type CrateInfo, type Dep, type Kind } from "../lib/crates.ts";
import {
  type Row,
  TABLE,
  entryRow,
  foldScreens,
  inLayer,
  layerTable,
  productRow,
  row,
  screenRow,
  screenTable,
  toolRow,
  violations,
} from "./layers.ts";

function dep(name: string, kinds: readonly string[]): Dep {
  return { name, alias: null, kinds: [...kinds] };
}

function info(name: string, bins: readonly string[], deps: readonly Dep[]): CrateInfo {
  const kind: Kind = bins.length === 0 ? "lib" : "lib+bin";
  return { name, dir: `crates/${name}`, kind, bins: [...bins], examples: [], deps: [...deps] };
}

function sampleTable(): Row[] {
  return [
    entryRow("cardsim-gui", "cardsim-app"),
    productRow("cardsim-app", "interface", "shell"),
    productRow("cardsim-vision", "interface", "shell"),
    productRow("cardsim-fetch", "service", "shell"),
    productRow("cardsim-eumenides", "player", "threaded"),
    productRow("cardsim-record", "combination", "pure"),
    productRow("cardsim-kamo", "material", "pure"),
    productRow("cardsim-core", "foundation", "pure"),
    toolRow("cardsim-testcards", "pure"),
  ];
}

/** 表にある crate すべてと、入口が読む窓口の依存。 */
function workspace(): CrateInfo[] {
  return sampleTable().map((candidate) =>
    info(
      candidate.name,
      [],
      candidate.interface === null ? [] : [dep(candidate.interface, ["normal"])],
    ),
  );
}

function withDeps(name: string, deps: readonly Dep[]): CrateInfo[] {
  return workspace().map((candidate) =>
    candidate.name === name ? { ...candidate, deps: [...deps] } : candidate,
  );
}

await test("a normal dependency must point to a lower layer", () => {
  const crates = withDeps("cardsim-kamo", [dep("cardsim-record", ["normal"])]);
  deepStrictEqual(violations(crates, sampleTable()), [
    "cardsim-kamo (material) -> cardsim-record (combination): a normal dependency must point to a lower layer",
  ]);
  // 下の段へ向く依存は通り、`dev` だけの依存も見ない。
  const down = withDeps("cardsim-record", [
    dep("cardsim-kamo", ["normal"]),
    dep("cardsim-kamo", ["dev"]),
  ]);
  deepStrictEqual(violations(down, sampleTable()), []);
});

await test("a dependency on the same layer is a violation", () => {
  const crates = withDeps("cardsim-kamo", [dep("cardsim-record", ["normal"])]).map((candidate) =>
    candidate.name === "cardsim-record" ? { ...candidate, deps: [] } : candidate,
  );
  const table = sampleTable().map((candidate) =>
    candidate.name === "cardsim-record" ? { ...candidate, place: inLayer("material") } : candidate,
  );
  deepStrictEqual(violations(crates, table), [
    "cardsim-kamo (material) -> cardsim-record (material): a normal dependency must point to a lower layer",
  ]);
});

await test("every product crate is in the layer table", () => {
  const crates = workspace();
  crates.push(info("cardsim-new", [], []));
  deepStrictEqual(violations(crates, sampleTable()), ["cardsim-new: not in the layer table"]);
  deepStrictEqual(violations(workspace(), sampleTable()), []);
});

await test("every layer row is in the workspace", () => {
  const table = sampleTable();
  table.push(productRow("cardsim-new", "service", "shell"));
  deepStrictEqual(violations(workspace(), table), [
    "cardsim-new (service): in the layer table but not in the workspace",
  ]);
  deepStrictEqual(violations(workspace(), sampleTable()), []);
});

await test("only an entry crate may have a bin", () => {
  const crates = workspace().map((candidate) =>
    candidate.name === "cardsim-app"
      ? { ...candidate, bins: ["cardsim-app"], kind: "lib+bin" as const }
      : candidate,
  );
  ok(
    violations(crates, sampleTable()).includes(
      "cardsim-app (interface): only an entry crate may have a bin",
    ),
  );
  const gui = workspace().map((candidate) =>
    candidate.name === "cardsim-gui"
      ? { ...candidate, bins: ["cardsim-gui"], kind: "lib+bin" as const }
      : candidate,
  );
  deepStrictEqual(violations(gui, sampleTable()), []);
});

await test("a product crate must not normally depend on a crate with a bin", () => {
  const crates = withDeps("cardsim-record", [dep("cardsim-gui", ["normal"])]).map((candidate) =>
    candidate.name === "cardsim-gui"
      ? { ...candidate, bins: ["cardsim-gui"], kind: "lib+bin" as const }
      : candidate,
  );
  ok(
    violations(crates, sampleTable()).includes(
      "cardsim-record (combination) -> cardsim-gui (entry): a product crate must not normally depend on a crate with a bin",
    ),
  );
  deepStrictEqual(
    violations(withDeps("cardsim-record", [dep("cardsim-gui", ["dev"])]), sampleTable()),
    [],
  );
});

await test("a product crate must not normally depend on a tool", () => {
  const crates = withDeps("cardsim-record", [dep("cardsim-testcards", ["normal"])]);
  deepStrictEqual(violations(crates, sampleTable()), [
    "cardsim-record (combination) -> cardsim-testcards (tool): a product crate must not normally depend on a tool crate",
  ]);
  deepStrictEqual(
    violations(withDeps("cardsim-record", [dep("cardsim-testcards", ["dev"])]), sampleTable()),
    [],
  );
});

await test("an entry reads only its own interface and nothing else", () => {
  // 窓口だけを読む入口は通る。
  deepStrictEqual(violations(workspace(), sampleTable()), []);

  // 窓口のほかに素材の crate を読むのは違反。
  const extra = withDeps("cardsim-gui", [
    dep("cardsim-app", ["normal"]),
    dep("cardsim-core", ["normal"]),
  ]);
  deepStrictEqual(violations(extra, sampleTable()), [
    "cardsim-gui (entry) -> cardsim-core (foundation): an entry reads only its own interface (cardsim-app)",
  ]);

  // 窓口を読まない入口は違反。
  const missing = withDeps("cardsim-gui", [dep("cardsim-fetch", ["normal"])]);
  deepStrictEqual(violations(missing, sampleTable()), [
    "cardsim-gui (entry): an entry must normally read its interface cardsim-app",
    "cardsim-gui (entry) -> cardsim-fetch (service): an entry reads only its own interface (cardsim-app)",
  ]);

  // ほかの窓口を読むのは違反。
  const otherInterface = withDeps("cardsim-gui", [
    dep("cardsim-app", ["normal"]),
    dep("cardsim-vision", ["normal"]),
  ]);
  deepStrictEqual(violations(otherInterface, sampleTable()), [
    "cardsim-gui (entry) -> cardsim-vision (interface): an entry reads only its own interface (cardsim-app)",
  ]);

  // `dev` だけの依存は見ない。
  const devOnly = withDeps("cardsim-gui", [
    dep("cardsim-app", ["normal"]),
    dep("cardsim-core", ["dev"]),
  ]);
  deepStrictEqual(violations(devOnly, sampleTable()), []);
});

/** 画面を6つの段に分けた表。窓口だけを読む形で組む。 */
function screensTable(): Row[] {
  return [
    screenRow("cardsim-gui", "entry"),
    screenRow("cardsim-gui-play", "screen"),
    screenRow("cardsim-gui-deck", "screen"),
    screenRow("cardsim-gui-frame", "frame"),
    screenRow("cardsim-gui-board", "board"),
    screenRow("cardsim-gui-parts", "parts"),
    screenRow("cardsim-gui-playback", "playback"),
    ...sampleTable().filter((candidate) => candidate.name !== "cardsim-gui"),
  ];
}

/** `screensTable` の crate。`name` の依存だけを `deps` にする。 */
function screens(name: string, deps: readonly Dep[], bins: readonly string[] = []): CrateInfo[] {
  return screensTable().map((candidate) =>
    candidate.name === name ? info(name, bins, deps) : info(candidate.name, [], []),
  );
}

await test("a screen crate reads the lower layers of the screens and the interface", () => {
  const all = ["play", "frame", "board", "parts", "playback"].map((name) =>
    dep(`cardsim-gui-${name}`, ["normal"]),
  );
  const app = dep("cardsim-app", ["normal"]);
  deepStrictEqual(
    violations(screens("cardsim-gui", [app, ...all], ["cardsim-gui"]), screensTable()),
    [],
  );
  deepStrictEqual(
    violations(
      screens("cardsim-gui-play", [
        dep("cardsim-gui-deck", ["normal"]),
        dep("cardsim-gui", ["normal"]),
      ]),
      screensTable(),
    ),
    [
      "cardsim-gui-play (gui/screen) -> cardsim-gui-deck (gui/screen): a normal dependency must point to a lower layer of the screens",
      "cardsim-gui-play (gui/screen) -> cardsim-gui (gui/entry): a normal dependency must point to a lower layer of the screens",
    ],
  );
  deepStrictEqual(
    violations(
      screens("cardsim-gui-frame", [dep("cardsim-core", ["normal"]), dep("cardsim-kamo", ["dev"])]),
      screensTable(),
    ),
    [
      "cardsim-gui-frame (gui/frame) -> cardsim-core (foundation): outside the screens, a screen crate reads only cardsim-app",
    ],
  );
  // 盤面は共有する状態を持つ枠を読まない。
  deepStrictEqual(
    violations(
      screens("cardsim-gui-board", [
        dep("cardsim-gui-frame", ["normal"]),
        dep("cardsim-gui-parts", ["normal"]),
      ]),
      screensTable(),
    ),
    [
      "cardsim-gui-board (gui/board) -> cardsim-gui-frame (gui/frame): a normal dependency must point to a lower layer of the screens",
    ],
  );
});

await test("only the screens read a screen crate, and only their entry has a bin", () => {
  deepStrictEqual(
    violations(screens("cardsim-app", [dep("cardsim-gui-parts", ["normal"])]), screensTable()),
    [
      "cardsim-app (interface) -> cardsim-gui-parts (gui/parts): only a screen crate may normally read a screen crate",
    ],
  );
  deepStrictEqual(violations(screens("cardsim-gui-play", [], ["play"]), screensTable()), [
    "cardsim-gui-play (gui/screen): only an entry crate may have a bin",
  ]);
});

await test("the screens fold into one entry that reads the interface", () => {
  const folded = foldScreens(screens("cardsim-gui", []), screensTable());
  deepStrictEqual(folded.table, sampleTable());
  deepStrictEqual(
    folded.crates.filter((candidate) => candidate.name.startsWith("cardsim-gui")),
    [info("cardsim-gui", [], [dep("cardsim-app", ["normal"])])],
  );
  deepStrictEqual(
    screenTable(screensTable())
      .split("\n")
      .slice(2, 8)
      .map((line) => line.split("|")[2]),
    [
      " `cardsim-gui` ",
      " `cardsim-gui-play`・`cardsim-gui-deck` ",
      " `cardsim-gui-frame` ",
      " `cardsim-gui-board` ",
      " `cardsim-gui-parts` ",
      " `cardsim-gui-playback` ",
    ],
  );
});

await test("the pure and threaded crates are the pure list", () => {
  const fromTable = TABLE.filter(
    (candidate) => candidate.place.kind === "layer" && candidate.nature !== "shell",
  )
    .map((candidate) =>
      candidate.name.startsWith("cardsim-")
        ? candidate.name.slice("cardsim-".length)
        : candidate.name,
    )
    .toSorted();
  const fromDeps = PURE_CRATES.filter((name) => name !== "testcards").toSorted();
  deepStrictEqual(fromTable, fromDeps);
});

await test("the layer table lists every layer and the crates in it", () => {
  deepStrictEqual(
    layerTable(sampleTable()),
    [
      "| 段 | crate | 共通すること |",
      "| --- | --- | --- |",
      "| 入口 | `cardsim-gui` | 入力装置（画面）。bin を持つ crate はこの段にだけいて、ほかの crate はこれらを通常の依存で読まない |",
      "| 窓口 | `cardsim-app`・`cardsim-vision` | 入力装置ごとに1つ。その入口が読む窓口（`cardsim-app` は画面に隠れた情報を渡さない） |",
      "| サービス | `cardsim-fetch` | アプリケーションサービス。サイト・DB・ファイル・目のプロセス・対局を回す |",
      "| 対局者 | `cardsim-eumenides` | エージェント（時刻・スレッドを使い、I/Oを行わない） |",
      "| 組み合わせ | `cardsim-record` | 素材を組み合わせて答えか別の形を作る |",
      "| 素材 | `cardsim-kamo` | core と値だけを読み、それぞれ1つのことを知る |",
      "| 値 | — | 対局に持ち込む値と、プロセスの間で受け渡す値 |",
      "| 土台 | `cardsim-core` | 下に何も持たない |",
      "",
    ].join("\n"),
  );
});

await test("a crate is a tool only by its row", () => {
  const table = sampleTable();
  strictEqual(row(table, "cardsim-testcards")?.place.kind, "tool");
  strictEqual(row(table, "cardsim-core")?.place.kind, "layer");
  deepStrictEqual(row(table, "cardsim-core")?.place, inLayer("foundation"));
  strictEqual(row(table, "cardsim-new"), undefined);
});
