// `cargo metadata` から crate の表と、直接の内部依存の図を作る。
//
// 並びはディレクトリ（`crates/…`）のパスの順にする。同じJSONから同じ並びが出るので、図の差分は crate と依存の変化だけになる。
//
// crate は2つに分ける。段の外の道具と、段にいる製品。どちらに入るかは `layers` の表が決める。
import { dirname, isAbsolute, relative } from "node:path";

import { arrayField, field, stringField, stringsOf } from "./cargo-metadata.ts";
import {
  type Layer,
  type Nature,
  type Row,
  SCREENS_TOP_DOWN,
  TOP_DOWN,
  foldScreens,
  layerLabel,
  natureClass,
  natureLabel,
  placeDocumentLabel,
  row,
  screenLabel,
} from "../rules/layers.ts";

/** crate の種類。 */
export type Kind = "lib" | "bin" | "lib+bin" | "cdylib";

/** crate の区分。図はこの区分ごとに1つずつ描く。 */
export type Group = "product" | "screens" | "tool";

/** 図を描く順の区分。 */
export const GROUPS: readonly Group[] = ["product", "screens", "tool"];

/** 表と図に出す語。 */
const GROUP_LABELS: Readonly<Record<Group, string>> = {
  product: "製品",
  screens: "画面の中",
  tool: "道具",
};

export function groupLabel(group: Group): string {
  return GROUP_LABELS[group];
}

/** 内部の crate への直接の依存。`kinds` は `"build"`・`"dev"`・`"normal"` を並べたもの。 */
export interface Dep {
  readonly name: string;
  readonly alias: string | null;
  readonly kinds: readonly string[];
}

/** 図に載せる crate。 */
export interface CrateInfo {
  readonly name: string;
  /** リポジトリのルートからのパス（`crates/app`）。 */
  readonly dir: string;
  readonly kind: Kind;
  readonly bins: readonly string[];
  readonly examples: readonly string[];
  readonly deps: readonly Dep[];
}

/** ルートのワークスペースの `cargo metadata --no-deps` から、すべての crate を読む。 */
export function readCrates(root: string, metadata: unknown): readonly CrateInfo[] {
  const memberIds = new Set(stringsOf(field(metadata, "workspace_members")));
  const packages = arrayField(metadata, "packages") ?? [];
  const memberNames = new Set(
    packages.map((packageValue) => stringField(packageValue, "name") ?? ""),
  );
  const crates: CrateInfo[] = [];
  for (const packageValue of packages) {
    const id = stringField(packageValue, "id");
    if (id === null || !memberIds.has(id)) {
      continue;
    }
    const dir = relativeDir(root, stringField(packageValue, "manifest_path"));
    crates.push(crateInfo(packageValue, dir, memberNames));
  }
  crates.sort(compareCrates);
  return crates;
}

/** ディレクトリのパスの順、同じなら名前の順。 */
function compareCrates(left: CrateInfo, right: CrateInfo): number {
  if (left.dir !== right.dir) {
    return left.dir < right.dir ? -1 : 1;
  }
  if (left.name === right.name) {
    return 0;
  }
  return left.name < right.name ? -1 : 1;
}

/** `cargo metadata` のパッケージから、表の1行を作る。 */
export function crateInfo(
  packageValue: unknown,
  dir: string,
  memberNames: ReadonlySet<string>,
): CrateInfo {
  const name = stringField(packageValue, "name") ?? "";
  let hasLib = false;
  let hasCdylib = false;
  let hasBin = false;
  const bins: string[] = [];
  const examples: string[] = [];
  for (const target of arrayField(packageValue, "targets") ?? []) {
    const kinds = stringsOf(field(target, "kind"));
    if (kinds.includes("bin")) {
      hasBin = true;
      const targetName = stringField(target, "name");
      if (targetName !== null) {
        bins.push(targetName);
      }
    }
    if (kinds.includes("example")) {
      const targetName = stringField(target, "name");
      if (targetName !== null) {
        examples.push(targetName);
      }
    }
    for (const kind of kinds) {
      switch (kind) {
        case "lib":
        case "rlib":
        case "proc-macro":
          hasLib = true;
          break;
        case "cdylib":
          hasCdylib = true;
          break;
        default:
          break;
      }
    }
  }
  const sortedBins = bins.toSorted();
  const sortedExamples = examples.toSorted();
  let kind: Kind;
  if (hasLib && hasBin) {
    kind = "lib+bin";
  } else if (hasBin) {
    kind = "bin";
  } else if (hasCdylib) {
    kind = "cdylib";
  } else {
    kind = "lib";
  }

  interface Merged {
    readonly name: string;
    readonly alias: string | null;
    readonly kinds: Set<string>;
  }
  const merged = new Map<string, Merged>();
  for (const dependency of arrayField(packageValue, "dependencies") ?? []) {
    const depName = stringField(dependency, "name");
    if (depName === null) {
      continue;
    }
    const alias = stringField(dependency, "rename");
    // `name` は元のパッケージ名で、`rename` は別名。依存の照合は元の名前でする。
    if (!memberNames.has(depName)) {
      continue;
    }
    const depKind = stringField(dependency, "kind") ?? "normal";
    const key = `${depName}\u0000${alias ?? ""}`;
    const entry = merged.get(key);
    if (entry === undefined) {
      merged.set(key, { name: depName, alias, kinds: new Set([depKind]) });
    } else {
      entry.kinds.add(depKind);
    }
  }
  const deps: Dep[] = [...merged.values()]
    .map((entry) => ({
      name: entry.name,
      alias: entry.alias,
      kinds: [...entry.kinds].toSorted(),
    }))
    .toSorted(compareDeps);
  // 通常の依存を先に、`dev`・`build` だけの依存を後に並べる（それぞれの中は名前の順）。
  const normalFirst = deps.toSorted(
    (left, right) =>
      Number(!left.kinds.includes("normal")) - Number(!right.kinds.includes("normal")),
  );

  return { name, dir, kind, bins: sortedBins, examples: sortedExamples, deps: normalFirst };
}

/** パッケージ名の順、同じなら別名の順（無い方が先）。 */
function compareDeps(left: Dep, right: Dep): number {
  if (left.name !== right.name) {
    return left.name < right.name ? -1 : 1;
  }
  if (left.alias === right.alias) {
    return 0;
  }
  if (left.alias === null) {
    return -1;
  }
  if (right.alias === null) {
    return 1;
  }
  return left.alias < right.alias ? -1 : 1;
}

/** `manifest_path` の親を、リポジトリのルートからの `/` 区切りのパスにする。 */
function relativeDir(root: string, manifest: string | null): string {
  if (manifest === null) {
    throw new Error("cargo metadata has a package without manifest_path");
  }
  const parent = dirname(manifest);
  const rel = relative(root, parent);
  if (rel === ".." || rel.startsWith("..\\") || rel.startsWith("../") || isAbsolute(rel)) {
    throw new Error(`the package at ${parent} is outside the repository`);
  }
  return rel === "" ? "" : rel.replaceAll("\\", "/");
}

/** 依存の表示（`cardsim-kamo`、`cardsim-kamo(dev+normal)`、`kamo→cardsim-kamo`）。 */
export function depLabel(dep: Dep): string {
  const name = dep.alias === null ? dep.name : `${dep.alias}→${dep.name}`;
  if (dep.kinds.length === 1 && dep.kinds[0] === "normal") {
    return name;
  }
  return `${name}(${dep.kinds.join("+")})`;
}

/** crate の表（Markdown）。区分は段の名前（道具は「道具」）、性質を並べる。 */
export function table(crates: readonly CrateInfo[], layers: readonly Row[]): string {
  const lines = [
    "| ディレクトリ | 区分 | 性質 | 種類 | bin | examples | 直接の内部依存（`dev`・`build` は印） |",
    "| --- | --- | --- | --- | --- | --- | --- |",
  ];
  for (const info of crates) {
    const entry = row(layers, info.name);
    const place = entry === undefined ? "—" : placeDocumentLabel(entry.place);
    const nature = entry === undefined ? "—" : natureLabel(entry.nature);
    const bins = info.bins.length === 0 ? "—" : info.bins.map((name) => `\`${name}\``).join(", ");
    const examples =
      info.examples.length === 0 ? "—" : info.examples.map((name) => `\`${name}\``).join(", ");
    const deps = info.deps.length === 0 ? "—" : info.deps.map(depLabel).join(", ");
    lines.push(
      `| \`${info.dir}\` | ${place} | ${nature} | ${info.kind} | ${bins} | ${examples} | ${deps} |`,
    );
  }
  return `${lines.join("\n")}\n`;
}

/** 区分 `group` の依存の図（Mermaid の中身）。その区分に crate が無ければ `null`。 */
export function diagram(
  crates: readonly CrateInfo[],
  layers: readonly Row[],
  group: Group,
): string | null {
  if (group === "product") {
    const folded = foldScreens(crates, layers);
    return productDiagram(folded.crates, folded.table);
  }
  return group === "screens" ? screenDiagram(crates, layers) : toolDiagram(crates, layers);
}

function productDiagram(crates: readonly CrateInfo[], layers: readonly Row[]): string | null {
  const byName = new Map(crates.map((info) => [info.name, info]));
  const groups: { readonly layer: Layer; readonly members: readonly CrateInfo[] }[] = [];
  for (const layer of TOP_DOWN) {
    const members = layers
      .filter((candidate) => candidate.place.kind === "layer" && candidate.place.layer === layer)
      .flatMap((candidate) => {
        const info = byName.get(candidate.name);
        return info === undefined ? [] : [info];
      });
    if (members.length > 0) {
      groups.push({ layer, members });
    }
  }
  if (groups.length === 0) {
    return null;
  }
  const lines = ["graph TD"];
  for (const group of groups) {
    // 土台へは矢印を描かないので、箱の名前でそう言う。
    const label =
      group.layer === "foundation"
        ? `${layerLabel(group.layer)}（どこからでも読める。矢印は描かない）`
        : layerLabel(group.layer);
    lines.push(`    subgraph ${group.layer}["${label}"]`);
    for (const info of group.members) {
      lines.push(`        ${short(info.name)}`);
    }
    lines.push("    end");
  }
  for (let index = 0; index + 1 < groups.length; index += 1) {
    const current = groups[index];
    const next = groups[index + 1];
    if (current !== undefined && next !== undefined) {
      lines.push(`    ${current.layer} ~~~ ${next.layer}`);
    }
  }
  const edges: (readonly [string, string])[] = [];
  for (const group of groups) {
    for (const info of group.members) {
      for (const dep of info.deps) {
        if (!dep.kinds.includes("normal")) {
          continue;
        }
        const depRow = row(layers, dep.name);
        if (depRow !== undefined && depRow.place.kind === "layer") {
          edges.push([info.name, dep.name]);
        }
      }
    }
  }
  // 骨組み（ほかの道では届かない矢印）を実線で先に描き、ほかの道でも届く矢印を細い灰色の破線で後に描く。
  // 土台への矢印は描かない（どこから読んでもよい段なので、線が増えるだけになる）。
  const drawn = edges.filter(([, to]) => {
    const toRow = row(layers, to);
    return !(
      toRow !== undefined &&
      toRow.place.kind === "layer" &&
      toRow.place.layer === "foundation"
    );
  });
  const backbone: (readonly [string, string])[] = [];
  const shortcuts: (readonly [string, string])[] = [];
  for (const edge of drawn) {
    if (isReachable(edges, edge[0], edge[1])) {
      shortcuts.push(edge);
    } else {
      backbone.push(edge);
    }
  }
  for (const [from, to] of backbone) {
    lines.push(`    ${short(from)} --> ${short(to)}`);
  }
  for (const [from, to] of shortcuts) {
    lines.push(`    ${short(from)} -.-> ${short(to)}`);
  }
  if (shortcuts.length > 0) {
    // `linkStyle` の番号は、段を並べる見えない線も含めて描いた順に数える。
    const first = groups.length - 1 + backbone.length;
    const indexes: string[] = [];
    for (let index = first; index < first + shortcuts.length; index += 1) {
      indexes.push(index.toString());
    }
    lines.push(`    linkStyle ${indexes.join(",")} stroke:#999,stroke-width:1px`);
  }
  for (const nature of ["shell", "threaded", "pure"] as const) {
    const [fill, color] = natureColors(nature);
    lines.push(`    classDef ${natureClass(nature)} ${fill},${color}`);
  }
  for (const nature of ["shell", "threaded", "pure"] as const) {
    const members = groups
      .flatMap((group) => group.members)
      .filter((info) => {
        const entry = row(layers, info.name);
        return entry !== undefined && entry.nature === nature;
      })
      .map((info) => short(info.name));
    if (members.length > 0) {
      lines.push(`    class ${members.join(",")} ${natureClass(nature)}`);
    }
  }
  return `${lines.join("\n")}\n`;
}

/** 画面の crate の段と、画面の中の通常の依存。窓口はどの crate からも読めるので、矢印を描かない。 */
function screenDiagram(crates: readonly CrateInfo[], layers: readonly Row[]): string | null {
  const byName = new Map(crates.map((info) => [info.name, info]));
  const groups = SCREENS_TOP_DOWN.map((layer) => ({
    layer,
    members: layers
      .filter((candidate) => candidate.place.kind === "screen" && candidate.place.layer === layer)
      .flatMap((candidate) => byName.get(candidate.name) ?? []),
  })).filter((group) => group.members.length > 0);
  if (groups.length === 0) {
    return null;
  }
  const lines = ["graph TD"];
  for (const group of groups) {
    lines.push(`    subgraph ${group.layer}["${screenLabel(group.layer)}"]`);
    for (const info of group.members) {
      lines.push(`        ${short(info.name)}`);
    }
    lines.push("    end");
  }
  for (const info of groups.flatMap((group) => group.members)) {
    for (const dep of info.deps) {
      if (dep.kinds.includes("normal") && row(layers, dep.name)?.place.kind === "screen") {
        lines.push(`    ${short(info.name)} --> ${short(dep.name)}`);
      }
    }
  }
  return `${lines.join("\n")}\n`;
}

function toolDiagram(crates: readonly CrateInfo[], layers: readonly Row[]): string | null {
  const names = new Set(crates.map((info) => info.name));
  const byName = new Map(crates.map((info) => [info.name, info]));
  const members = layers
    .filter((candidate) => candidate.place.kind === "tool")
    .flatMap((candidate) => {
      const info = byName.get(candidate.name);
      return info === undefined ? [] : [info];
    });
  if (members.length === 0) {
    return null;
  }
  const lines = ["graph TD", '    subgraph tool["道具"]'];
  for (const info of members) {
    lines.push(`        ${short(info.name)}`);
  }
  lines.push("    end");
  for (const info of members) {
    for (const dep of info.deps) {
      if (!names.has(dep.name)) {
        continue;
      }
      const arrow = dep.kinds.length === 1 && dep.kinds[0] === "dev" ? "-.->" : "-->";
      lines.push(`    ${short(info.name)} ${arrow} ${short(dep.name)}`);
    }
  }
  return `${lines.join("\n")}\n`;
}

/** 図の名前。`cardsim-` を省く。 */
function short(name: string): string {
  return name.startsWith("cardsim-") ? name.slice("cardsim-".length) : name;
}

/** `to` がほかの辺を通って `from` から届くか。`from -> to` の辺そのものは通らない。 */
function isReachable(
  edges: readonly (readonly [string, string])[],
  from: string,
  to: string,
): boolean {
  const seen = new Set([from]);
  const stack = [from];
  while (stack.length > 0) {
    const node = stack.pop();
    if (node === undefined) {
      break;
    }
    for (const [a, b] of edges) {
      if (a !== node) {
        continue;
      }
      if (a === from && b === to) {
        continue;
      }
      if (b === to) {
        return true;
      }
      if (!seen.has(b)) {
        seen.add(b);
        stack.push(b);
      }
    }
  }
  return false;
}

/** 性質の色。`classDef` に書く。 */
const NATURE_COLORS: Readonly<Record<Nature, readonly [string, string]>> = {
  shell: ["fill:#f3e3c8", "color:#000"],
  threaded: ["fill:#dcd3ef", "color:#000"],
  pure: ["fill:#d6e8f5", "color:#000"],
};

function natureColors(nature: Nature): readonly [string, string] {
  return NATURE_COLORS[nature];
}

/** 使う人だけが組む道具の crate（`crates/<名前>-lab/`）。どの決まりも見ず、公開版にも入らない。 */
export function isLabCrate(path: string): boolean {
  return /^crates\/[^/]+-lab\//.test(path);
}
