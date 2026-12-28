// crate の段の表と、通常の依存が段に従うかの検査。
//
// 段は依存の高さを表す。通常の依存は自分より下の段だけを向き、同じ段の横の矢印も持たない。
// 表は1行1 crate で、パッケージ名・段・性質を持つ。道具は段の外（`TOOL_PLACE`）に置く。
//
// 画面は1つの入口をいくつもの crate に分けたもので、その中だけの段（`ScreenLayer`）を持つ。
// 外から見れば1つの入口なので、全体の段の表と図では `foldScreens` で1つにまとめる。
// 検査と図はこの表を引数で受け、本物の表を持つのは `TABLE` だけ。
import type { CrateInfo, Dep } from "../lib/crates.ts";

/** 段。下から上へ並べる（添え字が依存の高さ）。 */
export const BOTTOM_UP = [
  "foundation",
  "value",
  "material",
  "combination",
  "player",
  "service",
  "interface",
  "entry",
] as const;

export type Layer = (typeof BOTTOM_UP)[number];

/** 段の表と図に上から並べる順。 */
export const TOP_DOWN: readonly Layer[] = [
  "entry",
  "interface",
  "service",
  "player",
  "combination",
  "material",
  "value",
  "foundation",
];

/** 依存の高さ。大きいほど上。 */
export function layerRank(layer: Layer): number {
  return BOTTOM_UP.indexOf(layer);
}

/** 文書に出す段の名前。 */
const LAYER_LABELS: Readonly<Record<Layer, string>> = {
  entry: "入口",
  interface: "窓口",
  service: "サービス",
  player: "対局者",
  combination: "組み合わせ",
  material: "素材",
  value: "値",
  foundation: "土台",
};

export function layerLabel(layer: Layer): string {
  return LAYER_LABELS[layer];
}

/** 段に共通すること。段の表の1行に書く。 */
const LAYER_COMMON: Readonly<Record<Layer, string>> = {
  entry:
    "入力装置（画面）。bin を持つ crate はこの段にだけいて、ほかの crate はこれらを通常の依存で読まない",
  interface: "入力装置ごとに1つ。その入口が読む窓口（`cardsim-app` は画面に隠れた情報を渡さない）",
  service: "アプリケーションサービス。サイト・DB・ファイル・目のプロセス・対局を回す",
  player: "エージェント（時刻・スレッドを使い、I/Oを行わない）",
  combination: "素材を組み合わせて答えか別の形を作る",
  material: "core と値だけを読み、それぞれ1つのことを知る",
  value: "対局に持ち込む値と、プロセスの間で受け渡す値",
  foundation: "下に何も持たない",
};

export function layerCommon(layer: Layer): string {
  return LAYER_COMMON[layer];
}

/**
 * crate の性質。段と別の軸で、図では色で分ける。shell はI/Oをする。スレッドを使うものはI/Oをせず、時刻とスレッドを使う。
 * 純粋なものはどちらも使わない。
 */
export type Nature = "shell" | "threaded" | "pure";

/** 表に出す性質の名前。 */
const NATURE_LABELS: Readonly<Record<Nature, string>> = {
  shell: "shell",
  threaded: "スレッドを使う",
  pure: "純粋",
};

export function natureLabel(nature: Nature): string {
  return NATURE_LABELS[nature];
}

/** 図の `classDef` と `class` に出す名前。 */
const NATURE_CLASSES: Readonly<Record<Nature, string>> = {
  shell: "shell",
  threaded: "threaded",
  pure: "pure",
};

export function natureClass(nature: Nature): string {
  return NATURE_CLASSES[nature];
}

/** crate の置き場。製品は段に、道具は段の外に置く。 */
export interface LayerPlace {
  readonly kind: "layer";
  readonly layer: Layer;
}

export interface ToolPlace {
  readonly kind: "tool";
}

/** 画面の中の段。下から上へ並べる。 */
export const SCREENS_BOTTOM_UP = [
  "playback",
  "parts",
  "board",
  "frame",
  "screen",
  "entry",
] as const;

export type ScreenLayer = (typeof SCREENS_BOTTOM_UP)[number];

/** 画面の中の段の表と図に上から並べる順。 */
export const SCREENS_TOP_DOWN: readonly ScreenLayer[] = [
  "entry",
  "screen",
  "frame",
  "board",
  "parts",
  "playback",
];

const SCREEN_LABELS: Readonly<Record<ScreenLayer, string>> = {
  entry: "入口",
  screen: "画面",
  frame: "枠",
  board: "盤面",
  parts: "部品",
  playback: "再生",
};

export function screenLabel(layer: ScreenLayer): string {
  return SCREEN_LABELS[layer];
}

/** 画面の段に共通すること。 */
const SCREEN_COMMON: Readonly<Record<ScreenLayer, string>> = {
  entry: "引数を読み、画面を枠に登録する。bin を持つ",
  screen: "左の一覧の行1つにつき1つ。ほかの画面を知らない",
  frame: "ウィンドウ・メニュー・左の一覧と、画面が共有する状態。どの画面も知らない",
  board: "渡された1枚の盤面を描き、押された場所を返す。共有する状態も対局の決まりも知らない",
  parts: "色・絵・札など、どの画面も使う見た目。状態を持つビューを知らない",
  playback: "いつ、どの盤面と、どの動きを出すかを決める。gpuiも時刻も知らない",
};

/** 画面の入口のパッケージ名。まとめた1つの名前にも使う。 */
export const SCREENS = "cardsim-gui";

/** 画面の crate が、画面の外で読むただ1つの窓口。 */
export const SCREENS_INTERFACE = "cardsim-app";

export interface ScreenPlace {
  readonly kind: "screen";
  readonly layer: ScreenLayer;
}

export type Place = LayerPlace | ScreenPlace | ToolPlace;

/** 段に置く。 */
export function inLayer(layer: Layer): Place {
  return { kind: "layer", layer };
}

/** 段の外（道具）に置く。 */
export const TOOL_PLACE: Place = { kind: "tool" };

/** 検査の文に出す置き場の名前。 */
export function placeLabel(place: Place): string {
  if (place.kind === "tool") {
    return "tool";
  }
  return place.kind === "layer" ? place.layer : `gui/${place.layer}`;
}

/** 表に出す置き場の名前。 */
export function placeDocumentLabel(place: Place): string {
  if (place.kind === "tool") {
    return "道具";
  }
  return place.kind === "layer" ? layerLabel(place.layer) : `画面（${screenLabel(place.layer)}）`;
}

/** 段の表の1行。 */
export interface Row {
  /** 正式なパッケージ名。 */
  readonly name: string;
  readonly place: Place;
  readonly nature: Nature;
  /** 入口が読む窓口の crate。入口だけが持つ。 */
  readonly interface: string | null;
}

function rowOf(name: string, place: Place, nature: Nature, interfaceName: string | null): Row {
  return { name, place, nature, interface: interfaceName };
}

export function entryRow(name: string, interfaceName: string): Row {
  return rowOf(name, inLayer("entry"), "shell", interfaceName);
}

export function productRow(name: string, layer: Layer, nature: Nature): Row {
  return rowOf(name, inLayer(layer), nature, null);
}

/** 画面の crate。どれも shell。 */
export function screenRow(name: string, layer: ScreenLayer): Row {
  return rowOf(name, { kind: "screen", layer }, "shell", null);
}

export function toolRow(name: string, nature: Nature): Row {
  return rowOf(name, TOOL_PLACE, nature, null);
}

/** 本物の段の表。並びは段の中の順と、道具の順。 */
export const TABLE: readonly Row[] = [
  screenRow("cardsim-gui", "entry"),
  screenRow("cardsim-gui-play", "screen"),
  screenRow("cardsim-gui-records", "screen"),
  screenRow("cardsim-gui-frame", "frame"),
  screenRow("cardsim-gui-board", "board"),
  screenRow("cardsim-gui-parts", "parts"),
  screenRow("cardsim-gui-playback", "playback"),
  entryRow("cardsim-eye", "cardsim-vision"),
  productRow("cardsim-app", "interface", "shell"),
  productRow("cardsim-vision", "interface", "shell"),
  productRow("cardsim-fetch", "service", "shell"),
  productRow("cardsim-files", "service", "shell"),
  productRow("cardsim-eye-port", "service", "shell"),
  productRow("cardsim-store", "service", "shell"),
  productRow("cardsim-arena", "service", "threaded"),
  productRow("cardsim-eumenides", "player", "threaded"),
  productRow("cardsim-deckcheck", "combination", "pure"),
  productRow("cardsim-describe", "combination", "pure"),
  productRow("cardsim-drift", "combination", "pure"),
  productRow("cardsim-record", "combination", "pure"),
  productRow("cardsim-raw", "combination", "pure"),
  productRow("cardsim-cards", "material", "pure"),
  productRow("cardsim-data", "material", "pure"),
  productRow("cardsim-kamo", "material", "pure"),
  productRow("cardsim-belief", "material", "pure"),
  productRow("cardsim-solve", "material", "pure"),
  productRow("cardsim-encode", "material", "pure"),
  productRow("cardsim-loadout", "value", "pure"),
  productRow("cardsim-nerve", "value", "pure"),
  productRow("cardsim-core", "foundation", "pure"),
  productRow("cardsim-cv", "foundation", "pure"),
  productRow("cardsim-locale", "foundation", "pure"),
  toolRow("cardsim-mock-site", "shell"),
  toolRow("cardsim-parser", "shell"),
  toolRow("cardsim-probe", "shell"),
  toolRow("cardsim-testcards", "pure"),
];

/** 段の表の行。無ければ `undefined`。 */
export function row(table: readonly Row[], name: string): Row | undefined {
  return table.find((candidate) => candidate.name === name);
}

/**
 * 画面の crate を、窓口だけを読む1つの入口 `SCREENS` にまとめる。画面の crate が無ければそのまま返す。
 */
export function foldScreens(
  crates: readonly CrateInfo[],
  table: readonly Row[],
): { readonly crates: readonly CrateInfo[]; readonly table: readonly Row[] } {
  const isScreen = (name: string) => row(table, name)?.place.kind === "screen";
  const entry = crates.find((info) => info.name === SCREENS);
  if (entry === undefined || !isScreen(SCREENS)) {
    return { crates, table };
  }
  const folded: CrateInfo = {
    ...entry,
    deps: [{ name: SCREENS_INTERFACE, alias: null, kinds: ["normal"] }],
  };
  return {
    crates: [folded, ...crates.filter((info) => !isScreen(info.name))],
    table: [
      entryRow(SCREENS, SCREENS_INTERFACE),
      ...table.filter((candidate) => candidate.place.kind !== "screen"),
    ],
  };
}

/** 画面の中の段の表を Markdown にする。上から下の順。 */
export function screenTable(table: readonly Row[]): string {
  const lines = ["| 段 | crate | 共通すること |", "| --- | --- | --- |"];
  for (const layer of SCREENS_TOP_DOWN) {
    const names = table
      .filter((candidate) => candidate.place.kind === "screen" && candidate.place.layer === layer)
      .map((candidate) => `\`${candidate.name}\``);
    const crates = names.length === 0 ? "—" : names.join("・");
    lines.push(`| ${screenLabel(layer)} | ${crates} | ${SCREEN_COMMON[layer]} |`);
  }
  return `${lines.join("\n")}\n`;
}

/** 段の表を Markdown にする。上から下の順。画面の crate は `foldScreens` でまとめてから渡す。 */
export function layerTable(table: readonly Row[]): string {
  const lines = ["| 段 | crate | 共通すること |", "| --- | --- | --- |"];
  for (const layer of TOP_DOWN) {
    const names = table
      .filter((candidate) => candidate.place.kind === "layer" && candidate.place.layer === layer)
      .map((candidate) => `\`${candidate.name}\``);
    const crates = names.length === 0 ? "—" : names.join("・");
    lines.push(`| ${layerLabel(layer)} | ${crates} | ${layerCommon(layer)} |`);
  }
  return `${lines.join("\n")}\n`;
}

/** 表とワークスペースの食い違いと、通常の依存が段に従わない所。1件1行。 */
export function violations(crates: readonly CrateInfo[], table: readonly Row[]): readonly string[] {
  const found: string[] = [];
  const byName = new Map(crates.map((info) => [info.name, info]));
  for (const candidate of table) {
    if (!byName.has(candidate.name)) {
      found.push(
        `${candidate.name} (${placeLabel(candidate.place)}): in the layer table but not in the workspace`,
      );
    }
  }
  for (const info of crates) {
    if (row(table, info.name) === undefined) {
      found.push(`${info.name}: not in the layer table`);
    }
  }
  for (const info of crates) {
    const entry = row(table, info.name);
    if (entry?.place.kind === "screen") {
      checkScreen(info, entry.place, table, found);
      continue;
    }
    if (entry === undefined || entry.place.kind !== "layer") {
      continue;
    }
    const layer = entry.place.layer;
    if (info.bins.length > 0 && layer !== "entry") {
      found.push(`${info.name} (${layer}): only an entry crate may have a bin`);
    }
    for (const dep of info.deps.filter(isNormal)) {
      const depRow = row(table, dep.name);
      if (depRow === undefined) {
        continue;
      }
      if (depRow.place.kind === "tool") {
        found.push(
          `${info.name} (${layer}) -> ${dep.name} (tool): a product crate must not normally depend on a tool crate`,
        );
        continue;
      }
      if (depRow.place.kind === "screen") {
        found.push(
          `${info.name} (${layer}) -> ${dep.name} (${placeLabel(depRow.place)}): only a screen crate may normally read a screen crate`,
        );
        continue;
      }
      const depLayer = depRow.place.layer;
      const depInfo = byName.get(dep.name);
      if (depInfo !== undefined && depInfo.bins.length > 0) {
        found.push(
          `${info.name} (${layer}) -> ${dep.name} (${depLayer}): a product crate must not normally depend on a crate with a bin`,
        );
      }
      if (layerRank(depLayer) >= layerRank(layer)) {
        found.push(
          `${info.name} (${layer}) -> ${dep.name} (${depLayer}): a normal dependency must point to a lower layer`,
        );
      }
    }
    if (layer === "entry") {
      checkInterface(info, entry, table, found);
    }
  }
  return found;
}

/** 画面の crate の通常の依存が、画面の下の段と窓口 `SCREENS_INTERFACE` だけか。bin を持つのは画面の入口だけ。 */
function checkScreen(
  info: CrateInfo,
  place: ScreenPlace,
  table: readonly Row[],
  found: string[],
): void {
  const from = `${info.name} (${placeLabel(place)})`;
  if (info.bins.length > 0 && place.layer !== "entry") {
    found.push(`${from}: only an entry crate may have a bin`);
  }
  for (const dep of info.deps.filter(isNormal)) {
    const depRow = row(table, dep.name);
    if (depRow === undefined) {
      continue;
    }
    const to = `${dep.name} (${placeLabel(depRow.place)})`;
    if (depRow.place.kind !== "screen") {
      if (dep.name !== SCREENS_INTERFACE) {
        found.push(
          `${from} -> ${to}: outside the screens, a screen crate reads only ${SCREENS_INTERFACE}`,
        );
      }
      continue;
    }
    if (screenRank(depRow.place.layer) >= screenRank(place.layer)) {
      found.push(
        `${from} -> ${to}: a normal dependency must point to a lower layer of the screens`,
      );
    }
  }
}

function screenRank(layer: ScreenLayer): number {
  return SCREENS_BOTTOM_UP.indexOf(layer);
}

/**
 * 入口の通常の依存が、表に書いた窓口1つだけか。窓口を読まないのも、窓口のほかの段の crate を読むのも違反。
 * 入口は入力装置ごとに1つで、その入口のための窓口だけを読む。
 */
function checkInterface(info: CrateInfo, entry: Row, table: readonly Row[], found: string[]): void {
  const normal = info.deps.filter(isNormal).flatMap((dep) => {
    const depRow = row(table, dep.name);
    return depRow !== undefined && depRow.place.kind === "layer"
      ? [{ name: dep.name, place: depRow.place }]
      : [];
  });
  const want = entry.interface;
  if (want === null) {
    for (const dep of normal) {
      found.push(
        `${info.name} (entry) -> ${dep.name} (${placeLabel(dep.place)}): an entry reads only the interface in the layer table`,
      );
    }
    return;
  }
  if (!normal.some((dep) => dep.name === want)) {
    found.push(`${info.name} (entry): an entry must normally read its interface ${want}`);
  }
  for (const dep of normal) {
    if (dep.name !== want) {
      found.push(
        `${info.name} (entry) -> ${dep.name} (${placeLabel(dep.place)}): an entry reads only its own interface (${want})`,
      );
    }
  }
}

/** 通常の依存か（`dev`・`build` だけの依存は見ない）。 */
function isNormal(dep: Dep): boolean {
  return dep.kinds.includes("normal");
}
