// `--changed`：変更したファイルに関係する項目だけを選ぶ。
//
// 分からないファイルに触れたら全項目を回す。飛ばして見逃すより、余分に回す方を選ぶ。
// 変わった行がすべてふつうのコメント（`//`）か空行の `.rs` は、テストに数えずに `fmt`・`clippy`・`refs`・`ja-style` を選ぶ（画面の crate なら `clippy-gui` も）。
// doc コメント（`///`・`//!`）は doc テストと clap のヘルプに入りうるので、変われば読み分けずにテストに数える。
// crate の直下の `README.md` だけの変更は文書として扱い、テストを選ばない（READMEは `include_str!` でコードに取り込まない決まり）。
// `.cargo/config.toml` は、変わった行がすべて `#` のコメントか空行なら何も選ばない。
// 値が変わると全パッケージのテストと `ward` に効くので、それ以外の変更は全項目を回す。
//
// 開発のリポジトリにだけある場所は `.devrepo` の `[check]` の節から読む。
// 公開版にはその節が無いが、その場所のファイルも公開版に無いので、何も選ばないものとして扱う。
import { readFile } from "node:fs/promises";
import { dirname, extname, isAbsolute, join, relative, sep } from "node:path";

import { arrayField, field, loadMetadata, stringField } from "../../lib/cargo-metadata.ts";
import { DEVELOPMENT_MARK, readDevRepo } from "../../lib/devrepo.ts";
import { listFiles } from "../../lib/git.ts";
import { describeError } from "../../lib/json.ts";
import { compareCodePoints } from "../../lib/order.ts";
import { type ProcessResult, runProcess } from "../../lib/process.ts";
import { type Lexeme, lex } from "../../lib/rust-lex.ts";
import { linesOf } from "../../lib/text.ts";
import { parseDevItems } from "./items.ts";

/** コメントだけの変更なら何も選ばない設定ファイル。`[env]` の値が全パッケージのテストと `ward` に効くので、それ以外の変更は全項目を回す。 */
const CARGO_CONFIG = ".cargo/config.toml";

/** 依存へ広げずに流すテストプログラム。パッケージと `--test` の名前。 */
export interface Program {
  readonly package: string;
  readonly target: string;
}

/** パッケージとターゲットの組の順。 */
export function comparePrograms(a: Program, b: Program): number {
  const byPackage = compareCodePoints(a.package, b.package);
  return byPackage !== 0 ? byPackage : compareCodePoints(a.target, b.target);
}

/** ルートのワークスペースのパッケージと、パスで結ばれた依存。 */
export class Graph {
  /** パッケージの名前 → リポジトリのルートからのディレクトリ（`/` 区切り）。 */
  readonly dirs: ReadonlyMap<string, string>;
  /** パッケージの名前 → それに依存するパッケージ。開発用の依存も数える。 */
  readonly dependents: ReadonlyMap<string, ReadonlySet<string>>;
  /** マニフェストの絶対パス → パッケージの名前。 */
  readonly manifests: ReadonlyMap<string, string>;
  /** ライブラリを持つパッケージ。 */
  readonly libraries: ReadonlySet<string>;
  /** パッケージの名前 → Cargo がテストに渡す `CARGO_PKG_*` の欄。 */
  readonly packageEnv: ReadonlyMap<string, readonly (readonly [string, string])[]>;
  /** ルートのワークスペースのメンバー（`cargo metadata` の順）。 */
  readonly packageNames: readonly string[];

  private constructor(
    dirs: ReadonlyMap<string, string>,
    dependents: ReadonlyMap<string, ReadonlySet<string>>,
    manifests: ReadonlyMap<string, string>,
    libraries: ReadonlySet<string>,
    packageEnv: ReadonlyMap<string, readonly (readonly [string, string])[]>,
    packageNames: readonly string[],
  ) {
    this.dirs = dirs;
    this.dependents = dependents;
    this.manifests = manifests;
    this.libraries = libraries;
    this.packageEnv = packageEnv;
    this.packageNames = packageNames;
  }

  /** ルートのワークスペースの `cargo metadata` から読む。 */
  static async load(root: string): Promise<Graph> {
    const metadata = await loadMetadata(root, { manifestPath: null, noDeps: true });
    return Graph.fromMetadata(root, metadata);
  }

  /** ワークスペースのメタデータから作る。`root` はリポジトリのルートで、パッケージのディレクトリをここからの相対パスにする。 */
  static fromMetadata(root: string, metadata: unknown): Graph {
    const dirs = new Map<string, string>();
    const dependents = new Map<string, Set<string>>();
    const manifests = new Map<string, string>();
    const libraries = new Set<string>();
    const packageEnv = new Map<string, readonly (readonly [string, string])[]>();
    const packageNames: string[] = [];
    for (const packageValue of arrayField(metadata, "packages") ?? []) {
      const name = stringField(packageValue, "name") ?? "";
      const manifest = stringField(packageValue, "manifest_path") ?? "";
      const directory = dirname(manifest);
      packageNames.push(name);
      dirs.set(name, relativeDirectory(root, directory));
      packageEnv.set(name, packageEnvOf(packageValue));
      manifests.set(manifest, name);
      const targets = arrayField(packageValue, "targets") ?? [];
      if (
        targets.some((target) => (arrayField(target, "kind") ?? []).some((kind) => kind === "lib"))
      ) {
        libraries.add(name);
      }
      for (const dependency of arrayField(packageValue, "dependencies") ?? []) {
        if (typeof field(dependency, "path") === "string") {
          const dependencyName = stringField(dependency, "name") ?? "";
          const entries = dependents.get(dependencyName) ?? new Set<string>();
          entries.add(name);
          dependents.set(dependencyName, entries);
        }
      }
    }
    return new Graph(dirs, dependents, manifests, libraries, packageEnv, packageNames);
  }

  /** マニフェストのパスからパッケージの名前。 */
  packageOfManifest(manifest: string): string | undefined {
    return this.manifests.get(manifest);
  }

  /** パッケージの `CARGO_PKG_*`。 */
  envOf(packageName: string): readonly (readonly [string, string])[] {
    return this.packageEnv.get(packageName) ?? [];
  }

  /** ライブラリを持つパッケージか。 */
  hasLibrary(packageName: string): boolean {
    return this.libraries.has(packageName);
  }

  /** `file` が入っているパッケージ。 */
  packageOfFile(file: string): string | undefined {
    let found: string | undefined;
    let foundLength = -1;
    for (const [name, directory] of this.dirs) {
      if (directory === "" || !file.startsWith(`${directory}/`)) {
        continue;
      }
      if (directory.length > foundLength) {
        found = name;
        foundLength = directory.length;
      }
    }
    return found;
  }

  /** `file` がパッケージの直下の `README.md` か。 */
  isPackageReadme(file: string): boolean {
    const packageName = this.packageOfFile(file);
    if (packageName === undefined) {
      return false;
    }
    return file === `${this.dirs.get(packageName) ?? ""}/README.md`;
  }

  /** `packages` と、それに直接・間接に依存するパッケージ。 */
  withDependents(packages: ReadonlySet<string>): ReadonlySet<string> {
    const seen = new Set(packages);
    const stack = [...packages];
    for (;;) {
      const current = stack.pop();
      if (current === undefined) {
        break;
      }
      for (const dependent of this.dependents.get(current) ?? []) {
        if (!seen.has(dependent)) {
          seen.add(dependent);
          stack.push(dependent);
        }
      }
    }
    return seen;
  }

  /** ワークスペースのパッケージのうち、`packages` が名指すもの（`null` ならすべて）。`cargo metadata` の順。 */
  selectedPackages(packages: readonly string[] | null): readonly string[] {
    return this.packageNames.filter((name) => packages === null || packages.includes(name));
  }
}

/** ルートからの、`/` 区切りの相対パス。ルートの外なら絶対パスを `\` から `/` に直して返す。 */
function relativeDirectory(root: string, directory: string): string {
  if (directory === "") {
    return "";
  }
  const path = relative(root, directory);
  if (path === "") {
    return "";
  }
  if (isAbsolute(path) || path === ".." || path.startsWith(`..${sep}`) || path.startsWith("../")) {
    return directory.replaceAll("\\", "/");
  }
  return path.replaceAll("\\", "/");
}

/** `cargo metadata` のパッケージから、Cargo がテストに渡す `CARGO_PKG_*` を作る。無い欄は空文字列。 */
function packageEnvOf(packageValue: unknown): readonly (readonly [string, string])[] {
  const text = (key: string): string => stringField(packageValue, key) ?? "";
  const version = text("version");
  const buildIndex = version.indexOf("+");
  const withoutBuild = buildIndex < 0 ? version : version.slice(0, buildIndex);
  const dashIndex = withoutBuild.indexOf("-");
  const numbers = dashIndex < 0 ? withoutBuild : withoutBuild.slice(0, dashIndex);
  const pre = dashIndex < 0 ? "" : withoutBuild.slice(dashIndex + 1);
  const [major = "", minor = "", patch = ""] = numbers.split(".");
  const authors = (arrayField(packageValue, "authors") ?? []).filter(
    (author): author is string => typeof author === "string",
  );
  const values: readonly (readonly [string, string])[] = [
    ["NAME", text("name")],
    ["VERSION", version],
    ["VERSION_MAJOR", major],
    ["VERSION_MINOR", minor],
    ["VERSION_PATCH", patch],
    ["VERSION_PRE", pre],
    ["AUTHORS", authors.join(":")],
    ["DESCRIPTION", text("description")],
    ["HOMEPAGE", text("homepage")],
    ["REPOSITORY", text("repository")],
    ["LICENSE", text("license")],
    ["LICENSE_FILE", text("license_file")],
    ["RUST_VERSION", text("rust_version")],
    ["README", text("readme")],
  ];
  return values.map(([name, value]): readonly [string, string] => [`CARGO_PKG_${name}`, value]);
}

/** どの項目を回すか。 */
export type Plan =
  | { readonly kind: "everything"; readonly reason: string }
  | {
      readonly kind: "items";
      readonly items: readonly string[];
      readonly packages: readonly string[];
      /** 依存へ広げずに流すテストプログラム。パッケージは `packages` に含めない。 */
      readonly programs: readonly Program[];
      /** 変わった行がすべてコメントか空行のファイル（`.rs` と `.cargo/config.toml`）。テストに数えない。 */
      readonly commentOnly: readonly string[];
    };

/**
 * 基点との分岐点からの差分（未コミットと未追跡を含む）のファイル。リネームは移動元と移動先の両方を返す。
 * 移動元のディレクトリを読むテストも回すため。
 */
export async function changedFiles(root: string, base: string): Promise<readonly string[]> {
  const comparison = await branchPoint(root, base);
  // 未追跡の一覧（`listFiles`）と同じく引用しない形で受ける。引用されたパスはどの置き場にも当たらない。
  const diff = await gitText(root, [
    "-c",
    "core.quotePath=false",
    "diff",
    "--name-only",
    "--no-renames",
    comparison,
  ]);
  const untracked = await listFiles(root, "untracked");
  return changedList(diff, untracked);
}

/** `git diff --name-only` の出力と未追跡のファイルの並びを合わせた、重なりの無い並び（名前の順）。 */
export function changedList(diff: string, untracked: readonly string[]): readonly string[] {
  const names = new Set<string>();
  for (const line of [...linesOf(diff), ...untracked]) {
    if (line !== "") {
      names.add(line);
    }
  }
  return [...names].toSorted(compareCodePoints);
}

/**
 * 変わった行がすべてコメントか空行のファイル。分岐点からの差分で見る。
 * 新しいファイル・消したファイル・名前を変えたファイルは含めない（テストに数える）。
 * `.rs` は `//` のコメントを、`.cargo/config.toml` は `#` のコメントを見る。
 */
export async function commentOnlyFiles(root: string, base: string): Promise<readonly string[]> {
  const comparison = await branchPoint(root, base);
  const text = await gitText(root, [
    "-c",
    "core.quotePath=false",
    "diff",
    "--name-only",
    "--no-renames",
    "--diff-filter=M",
    comparison,
  ]);
  const files: string[] = [];
  if (
    linesOf(text).includes(CARGO_CONFIG) &&
    (await oneFileIsCommentOnly(root, comparison, CARGO_CONFIG))
  ) {
    files.push(CARGO_CONFIG);
  }
  for (const file of rustFiles(text)) {
    if (await oneFileIsCommentOnly(root, comparison, file)) {
      files.push(file);
    }
  }
  return files.toSorted(compareCodePoints);
}

/** `git diff --name-only` の出力のうち `.rs` のファイル。 */
export function rustFiles(nameOnly: string): readonly string[] {
  return linesOf(nameOnly).filter((file) => extensionOf(file).toLowerCase() === "rs");
}

/**
 * `file` の分岐点からの差分（足した行と消した行の両方）が、すべてコメントか空行か。差分も前後の中身も読めなければ、安全側で `false`。
 */
async function oneFileIsCommentOnly(
  root: string,
  comparison: string,
  file: string,
): Promise<boolean> {
  const texts = await readFileDiff(root, comparison, file);
  if (texts === undefined) {
    return false;
  }
  return file === CARGO_CONFIG
    ? cargoConfigDiffIsCommentOnly(texts.diff, texts.old, texts.written)
    : diffIsCommentOnly(texts.diff, texts.old, texts.written);
}

/** ファイルの分岐点からの差分と、その前後の中身。どれかが読めなければ `undefined`。 */
async function readFileDiff(
  root: string,
  comparison: string,
  file: string,
): Promise<{ readonly diff: string; readonly old: string; readonly written: string } | undefined> {
  let diff: string;
  try {
    diff = await gitText(root, [
      "diff",
      "--no-renames",
      "--unified=0",
      // `diff.interHunkContext` の設定によらず、ハンクの中に文脈の行を出さない。
      "--inter-hunk-context=0",
      comparison,
      "--",
      file,
    ]);
  } catch {
    return undefined;
  }
  let old: string;
  try {
    old = await gitText(root, ["show", `${comparison}:${file}`]);
  } catch {
    return undefined;
  }
  let written: Buffer;
  try {
    written = await readFile(join(root, file));
  } catch {
    return undefined;
  }
  return { diff, old, written: written.toString("utf8") };
}

/**
 * `git diff --unified=0` の1ファイルの差分 `diff` で変わった行が、すべてコメントか空行か。`old` と `written` は差分の前後の中身。
 * 変わった行が無い（モードだけの変更など）なら、安全側で `false`。
 */
export function diffIsCommentOnly(diff: string, old: string, written: string): boolean {
  const oldStrings = stringLines(old);
  const newStrings = stringLines(written);
  if (oldStrings === undefined || newStrings === undefined) {
    return false;
  }
  let changed = false;
  let inHunk = false;
  let oldLine = 0;
  let newLine = 0;
  for (const line of linesOf(diff)) {
    const start = hunkStart(line);
    if (start !== undefined) {
      inHunk = true;
      oldLine = start.old;
      newLine = start.next;
      continue;
    }
    if (!inHunk) {
      continue;
    }
    if (line.startsWith("-")) {
      changed = true;
      if (!commentLineIsSafe(line.slice(1), oldLine, oldStrings)) {
        return false;
      }
      oldLine += 1;
    } else if (line.startsWith("+")) {
      changed = true;
      if (!commentLineIsSafe(line.slice(1), newLine, newStrings)) {
        return false;
      }
      newLine += 1;
    } else if (!line.startsWith("\\")) {
      // 文脈の行。`--inter-hunk-context=0` では出ないが、出ても前後両方の行番号を進める。
      oldLine += 1;
      newLine += 1;
    }
  }
  return changed;
}

/**
 * `.cargo/config.toml` の差分 `diff` で変わった行が、すべて `#` のコメントか空行か。`old` と `written` は差分の前後の中身。
 * 値の後ろに注がある行（`key = "v" # 注`）は `#` で始まらないので、キーの行として扱う。
 * 前か後の中身に複数行の文字列（`'''`・`"""`）の印があれば、その中の `#` や空行をコメントと見違えないよう、コメントだけとしない。
 * 変わった行が無い（モードだけの変更など）なら、安全側で `false`。
 */
export function cargoConfigDiffIsCommentOnly(diff: string, old: string, written: string): boolean {
  if (hasMultilineStringMark(old) || hasMultilineStringMark(written)) {
    return false;
  }
  let changed = false;
  let inHunk = false;
  for (const line of linesOf(diff)) {
    if (hunkStart(line) !== undefined) {
      inHunk = true;
      continue;
    }
    if (!inHunk || (!line.startsWith("-") && !line.startsWith("+"))) {
      continue;
    }
    changed = true;
    const trimmed = line.slice(1).trim();
    if (trimmed !== "" && !trimmed.startsWith("#")) {
      return false;
    }
  }
  return changed;
}

/** TOMLの複数行の文字列（`'''`・`"""`）の印があるか。 */
function hasMultilineStringMark(text: string): boolean {
  return text.includes("'''") || text.includes('"""');
}

/**
 * 変わった1行が、テストに数えなくてよいコメントか空行か。
 * ふつうの `//` のコメントと空行だけで、doc コメント（`///`・`//!`）は doc テストと clap のヘルプに入りうるので、いつもテストに数える。
 * `line` は1始まりの行番号、`strings` は複数行の文字列の2行目以降の行（0始まり）。
 */
export function commentLineIsSafe(
  text: string,
  line: number,
  strings: ReadonlySet<number>,
): boolean {
  if (line < 1) {
    return false;
  }
  const index = line - 1;
  // 文字列の中の `//` や空行はコメントではない。行が `//` で始まっても空白だけでも、複数行の文字列の内側なら文字列の値が変わる。
  if (strings.has(index)) {
    return false;
  }
  const trimmed = text.trim();
  if (trimmed === "") {
    return true;
  }
  const doc =
    (trimmed.startsWith("///") && !trimmed.startsWith("////")) || trimmed.startsWith("//!");
  return trimmed.startsWith("//") && !doc;
}

/**
 * 複数行の文字列と、複数行の `/* *\/` のコメントの2行目以降の行（0始まり）。
 * 文字列の中の `//` と、`*\/` の後ろにコードが続きうる行をコメントと見違えないため。
 * 字句に分けられないソースは `undefined` （コメントだけと見なさない）。
 */
export function stringLines(source: string): Set<number> | undefined {
  let lexemes: readonly Lexeme[];
  try {
    lexemes = lex(source);
  } catch {
    return undefined;
  }
  const lines = new Set<number>();
  for (const lexeme of lexemes) {
    const blockComment = lexeme.kind === "comment" && lexeme.text.startsWith("/*");
    if (lexeme.kind === "string" || blockComment) {
      const count = lexeme.text.split("\n").length - 1;
      for (let offset = 1; offset <= count; offset += 1) {
        lines.add(lexeme.line - 1 + offset);
      }
    }
  }
  return lines;
}

/** `@@ -old,count +new,count @@` の、古い側と新しい側の始まりの行（1始まり）。 */
export function hunkStart(
  line: string,
): { readonly old: number; readonly next: number } | undefined {
  if (!line.startsWith("@@ -")) {
    return undefined;
  }
  const rest = line.slice(4);
  const oldEnd = rest.indexOf(" ");
  if (oldEnd < 0) {
    return undefined;
  }
  const old = rangeStart(rest.slice(0, oldEnd));
  const restNext = rest.slice(oldEnd + 1);
  if (!restNext.startsWith("+")) {
    return undefined;
  }
  const after = restNext.slice(1);
  const nextEnd = after.indexOf(" ");
  const next = rangeStart(nextEnd < 0 ? after : after.slice(0, nextEnd));
  if (old === undefined || next === undefined) {
    return undefined;
  }
  return { old, next };
}

/** 差分の範囲（`12`・`12,3`・`0,0`）の始まり。 */
export function rangeStart(range: string): number | undefined {
  const first = range.split(",")[0] ?? "";
  if (!/^[0-9]+$/u.test(first)) {
    return undefined;
  }
  return Number(first);
}

/** 基点と `HEAD` の分岐点。決まらない（共通の祖先が無い）ときは基点そのものを返す。 */
export async function branchPoint(root: string, base: string): Promise<string> {
  try {
    const result = await runProcess("git", ["-C", root, "merge-base", base, "HEAD"], root);
    const point = result.stdout.toString("utf8").trim();
    if (result.code === 0 && point !== "") {
      return point;
    }
  } catch {
    // git を起こせないときは、呼び手がこの後に続く git の呼び出しで気づく。
  }
  return base;
}

/** 既定の基点：`main` との分岐点。`main` の上にいれば `HEAD`。 */
export async function defaultBase(root: string): Promise<string> {
  try {
    const result = await runProcess("git", ["-C", root, "merge-base", "HEAD", "main"], root);
    if (result.code === 0) {
      return result.stdout.toString("utf8").trim();
    }
  } catch {
    // git を起こせないときは `HEAD` を基点にする。
  }
  return "HEAD";
}

/** `git -C root <args>` の標準出力。失敗はエラーにする。 */
async function gitText(root: string, args: readonly string[]): Promise<string> {
  let result: ProcessResult;
  try {
    result = await runProcess("git", ["-C", root, ...args], root);
  } catch (error) {
    throw new Error(`cannot run git: ${describeError(error)}`, { cause: error });
  }
  if (result.code !== 0) {
    throw new Error(`git ${args.join(" ")} failed: ${result.stderr.toString("utf8").trim()}`);
  }
  return result.stdout.toString("utf8");
}

/** ファイルの拡張子（点を含まない）。無ければ空。 */
function extensionOf(file: string): string {
  const extension = extname(file);
  return extension.startsWith(".") ? extension.slice(1) : extension;
}

const CARDS = "cardsim-cards";
const VISION = "cardsim-vision";
const GUI = "cardsim-gui";

/** 画面の crate か（入口と、`cardsim-gui-` で始まるもの）。 */
function isGui(packageName: string): boolean {
  return packageName === GUI || packageName.startsWith(`${GUI}-`);
}
const RAW = "cardsim-raw";
// ward-ignore refs: 図の出力先
/** crate の依存の図（リポジトリのルートから）。 */
export const CRATE_GRAPH_PATH = "docs/crate-graph.md";

/** パッケージの外の場所。パスの先頭で見分け、当たった場所すべてを使う（入れ子になった場所も両方を使う）。 */
export interface Place {
  readonly prefix: string;
  readonly items: readonly string[];
  /** この場所のファイルを読むテストのパッケージ。依存するパッケージも回る。 */
  readonly packages: readonly string[];
  /** 依存へ広げずに流すテストプログラム。パッケージと `--test` の名前。 */
  readonly programs: readonly Program[];
}

/** 何も選ばない場所。 */
function place(
  prefix: string,
  items: readonly string[] = [],
  packages: readonly string[] = [],
): Place {
  return { prefix, items, packages, programs: [] };
}

/** テストプログラム1本だけを選ぶ場所。パッケージのテスト全体にも、依存のパッケージにも広げない。 */
function placeProgram(prefix: string, programs: readonly Program[]): Place {
  return { prefix, items: [], packages: [], programs };
}

/** ルールを実装するディレクトリ。`--changed` でここが変わったら、`check` でも重いテストを流す。 */
const RULE_DIRS: readonly string[] = [
  "crates/core/",
  "crates/cards/",
  "crates/belief/",
  "crates/eumenides/",
  "crates/encode/",
  "crates/testcards/",
];

/** 日本語を含みうるファイルの拡張子。`ja-style` が見る。 */
const JAPANESE_EXTENSIONS: readonly string[] = [
  "md",
  "rs",
  "py",
  "ps1",
  "psm1",
  "psd1",
  "toml",
  "yaml",
  "yml",
  "ts",
];

/** `ward`（`pnpm ward`）の検査の項目。`ward/` と、その設定の変更で選ぶ。 */
const WARD_ITEMS: readonly string[] = [
  "gui-layers",
  "ja-style",
  "deps",
  "crate-graph",
  "refs",
  "ward-types",
  "ward-lint",
  "ward-fmt",
  "ward-test",
  "ward-deps",
];

/** テストするパッケージに付いて回る項目。画面の crate はどれも `cardsim-gui` が読むので、変われば `cardsim-gui` も回る。 */
const PACKAGE_ITEMS: readonly (readonly [string, readonly string[]])[] = [
  [GUI, ["clippy-gui", "gui-window", "gui-layers"]],
];

/** コードが持つ場所。開発のリポジトリにだけある場所は `.devrepo` の `[check]` の節が持つ。 */
export const PLACES: readonly Place[] = [
  // 開発の道具 `ward` と、そのパッケージ・pnpm・Biome の設定。`ward-` の項目だけを選ぶ。
  place("ward/", WARD_ITEMS),
  place("package.json", WARD_ITEMS),
  place("pnpm-lock.yaml", WARD_ITEMS),
  place("pnpm-workspace.yaml", WARD_ITEMS),
  place(".npmrc", WARD_ITEMS),
  place("biome.json", WARD_ITEMS),
  // 製品の質に効かないので、何も回さない。
  place(".gitignore"),
  // Python の版。uv が読む。`ja-style` は変わった `.py` を読むときにこの版を使うが、版だけが変わっても見る行が無いので、何も回さない。
  place(".python-version"),
  // ルールの項目と公式の文面のフィンガープリントは、`cardsim-raw` のテストが読む。
  // その1本だけを選び、パッケージのほかのテストにも依存のパッケージにも広げない。
  // ward-ignore refs: 検査のパターン
  placeProgram("docs/rules.md", [{ package: RAW, target: "fetched_official_fingerprints" }]),
  // ward-ignore refs: 検査のパターン
  placeProgram("docs/official_fingerprints.txt", [
    { package: RAW, target: "fetched_official_fingerprints" },
  ]),
  // ward-ignore refs: 検査のパターン
  place("docs/"),
  // 開発のリポジトリの目印。`refs` が形の判定と探す語の読み込みに使う。
  place(".devrepo", ["refs"]),
  // 公開版の表示の文書。`refs`・`eol`（と `.md` の `ja-style`）はいつも選ばれるので、ほかに何も足さない。
  place("LICENSE"),
  place("NOTICE"),
  place("README.md"),
  // カードのテストと、それに依存する app・gui のテストが読む。
  place("fixtures/decks/", [], [CARDS]),
  // 実行ファイルに埋め込む成果物の置き場。目のテストが読む。
  place("assets/", [], [VISION]),
];

/** `plan` が選ぶ項目の名前。`check` の項目を足したら、ここと `plan` に足す。`check` の項目の一覧と合っているかはテストが見張る。 */
export const KNOWN_ITEMS: readonly string[] = [
  "fmt",
  "refs",
  "eol",
  "ja-style",
  "deps",
  "crate-graph",
  "gui-layers",
  "data-tests",
  "ward-types",
  "ward-lint",
  "ward-fmt",
  "ward-test",
  "ward-deps",
  "clippy",
  "clippy-gui",
  "gui-window",
  "test",
];

/**
 * `.devrepo` の `[check]` の節から、開発のリポジトリにだけある場所を読む。目印が無い（公開版の）ときは空。
 * 形の誤りは、行の番号を添えたエラーにする。
 *
 * 行は「種類<TAB>値」で、種類は次の3つ。
 *
 * * `nothing`：値は場所の前置き。何も選ばない。
 * * `test-packages`：値は「前置き（空白）パッケージの並び（`,` 区切り）」。その場所のファイルを読むテストのパッケージを選ぶ。
 * * `items`：値は「前置き（空白）検査の項目の並び（`,` 区切り）」。その場所のファイルの影響を受ける `check` の項目だけを選ぶ。
 *
 * `items` には組み込みの項目の名前に加えて、同じ `.devrepo` の `[items]` の項目の名前を書ける。
 *
 * この節の場所どうしは入れ子になってよい（`vase/` と `vase/eye/labels/`）。そのファイルは、当たった場所すべてを選ぶ。
 * コードが持つ場所（[`PLACES`]）と重なる前置きは誤り。
 */
export async function loadCheckPlaces(root: string): Promise<readonly Place[]> {
  const repo = await readDevRepo(root);
  if (repo.shape === "public") {
    return [];
  }
  const entries = repo.sections.get("check");
  if (entries === undefined) {
    throw new Error(`${DEVELOPMENT_MARK}: the section [check] is missing`);
  }
  const devItemNames = parseDevItems(repo.sections.get("items") ?? [], KNOWN_ITEMS).map(
    (item) => item.name,
  );
  const places: Place[] = [];
  for (const entry of entries) {
    if (entry.kind === "nothing") {
      if (entry.value === "") {
        throw new Error(`${DEVELOPMENT_MARK}:${entry.line}: the [check] line has no place`);
      }
      places.push(place(entry.value));
      continue;
    }
    if (entry.kind === "test-packages") {
      const split = entry.value.indexOf(" ");
      if (split <= 0) {
        throw new Error(
          `${DEVELOPMENT_MARK}:${entry.line}: write a place and its packages separated by a space`,
        );
      }
      const prefix = entry.value.slice(0, split);
      const packages = entry.value
        .slice(split + 1)
        .split(",")
        .filter((name) => name !== "");
      if (prefix === "" || packages.length === 0) {
        throw new Error(
          `${DEVELOPMENT_MARK}:${entry.line}: write a place and its packages separated by a space`,
        );
      }
      places.push(place(prefix, [], packages));
      continue;
    }
    if (entry.kind === "items") {
      const split = entry.value.indexOf(" ");
      const prefix = split <= 0 ? "" : entry.value.slice(0, split);
      const items =
        split <= 0
          ? []
          : entry.value
              .slice(split + 1)
              .split(",")
              .filter((name) => name !== "");
      if (prefix === "" || items.length === 0) {
        throw new Error(
          `${DEVELOPMENT_MARK}:${entry.line}: write a place and its check items separated by a space`,
        );
      }
      const unknown = items.find(
        (item) => !KNOWN_ITEMS.includes(item) && !devItemNames.includes(item),
      );
      if (unknown !== undefined) {
        throw new Error(
          `${DEVELOPMENT_MARK}:${entry.line}: unknown check item in [check]: ${unknown}`,
        );
      }
      places.push(place(prefix, items));
      continue;
    }
    throw new Error(`${DEVELOPMENT_MARK}:${entry.line}: unknown kind in [check]: ${entry.kind}`);
  }
  for (let index = 0; index < places.length; index += 1) {
    const prefix = places[index]?.prefix ?? "";
    for (const codePlace of PLACES) {
      if (prefixesOverlap(prefix, codePlace.prefix)) {
        throw new Error(
          `${DEVELOPMENT_MARK}:${entries[index]?.line ?? 0}: the place ${prefix} overlaps the place ${codePlace.prefix}`,
        );
      }
    }
  }
  return places;
}

/**
 * `--changed` が使う場所の全部。コードが持つ場所に、`.devrepo` の `[check]` の場所を続ける。
 * `.devrepo` が変わったら `[items]` の項目もすべて選ぶ。足した項目や直したコマンドを、一度も回さずに取り込まないため。
 */
export async function loadPlaces(root: string): Promise<readonly Place[]> {
  const repo = await readDevRepo(root);
  const devItemNames =
    repo.shape === "public"
      ? []
      : parseDevItems(repo.sections.get("items") ?? [], KNOWN_ITEMS).map((item) => item.name);
  const code = PLACES.map((entry) =>
    entry.prefix === DEVELOPMENT_MARK
      ? { ...entry, items: [...entry.items, ...devItemNames] }
      : entry,
  );
  return [...code, ...(await loadCheckPlaces(root))];
}

/** 2つの前置きのどちらかが他方で始まるか。 */
function prefixesOverlap(a: string, b: string): boolean {
  return a.startsWith(b) || b.startsWith(a);
}

/**
 * `file` の変更が crate の依存の図を変えうるか。ルートかワークスペースのパッケージの `Cargo.toml` と、図そのもの。
 * 図を作るコードと段の表は `ward/` にあり、`ward/` の変更は `WARD_ITEMS` で選ぶ。
 */
export function selectsCrateGraph(file: string, graph: Graph): boolean {
  return (
    file === "Cargo.toml" ||
    (file.endsWith("/Cargo.toml") && graph.packageOfFile(file) !== undefined) ||
    file === CRATE_GRAPH_PATH
  );
}

/** ルールを実装するディレクトリのファイルが変わったか。コメントだけの `.rs` と crate の READMEは数えない。 */
export function touchesRules(
  files: readonly string[],
  commentOnly: readonly string[],
  graph: Graph,
): boolean {
  const comments = new Set(commentOnly);
  return files.some(
    (file) =>
      !comments.has(file) &&
      !graph.isPackageReadme(file) &&
      RULE_DIRS.some((directory) => file.startsWith(directory)),
  );
}

/**
 * ファイルの一覧から、回す項目を決める。`commentOnly` は変わった行がすべてコメントか空行のファイル（`.rs` と `.cargo/config.toml`）。
 */
export function plan(
  files: readonly string[],
  commentOnly: readonly string[],
  graph: Graph,
  places: readonly Place[],
): Plan {
  // `data-tests` はワークスペース全体を見る。`refs` と、末尾の改行を見る `eol` は、どのファイルの変更でも回す。
  const items = new Set<string>(["data-tests", "refs", "eol"]);
  const packages = new Set<string>();
  const programs = new Map<string, Program>();
  const comments = new Set<string>();
  const commentFiles = new Set(commentOnly);
  for (const file of files) {
    if (selectsCrateGraph(file, graph) && !commentFiles.has(file)) {
      items.add("crate-graph");
    }
    const extension = extensionOf(file).toLowerCase();
    // 日本語の文体は、日本語を書けるファイルすべてで見る。
    if (JAPANESE_EXTENSIONS.includes(extension)) {
      items.add("ja-style");
    }
    if (file === CARGO_CONFIG) {
      // 値が変われば全パッケージのテストと `ward` に効くので、コメントだけの変更のときだけ何も選ばない。
      if (commentFiles.has(file)) {
        comments.add(file);
        continue;
      }
      return {
        kind: "everything",
        reason: `${file} is not a comment-only change`,
      };
    }
    const rust = extension === "rs";
    // 前置きが入れ子になった場所（`vase/` と `vase/eye/labels/`）は、どちらも選ぶ。
    const found = places.filter((candidate) => file.startsWith(candidate.prefix));
    if (found.length > 0) {
      if (rust && commentFiles.has(file)) {
        items.add("fmt");
        items.add("clippy");
        comments.add(file);
        continue;
      }
      for (const matched of found) {
        for (const item of matched.items) {
          items.add(item);
        }
        for (const packageName of matched.packages) {
          packages.add(packageName);
        }
        for (const program of matched.programs) {
          programs.set(`${program.package}\u0000${program.target}`, program);
        }
      }
    } else if (extension === "md" && !file.includes("/")) {
      // ルートの文書は `refs` だけ。
    } else if (graph.isPackageReadme(file)) {
      // crate の READMEは文書。READMEは `include_str!` でコードに取り込まない決まりなので、テストは選ばない。
    } else {
      const packageName = graph.packageOfFile(file);
      if (packageName === undefined) {
        return { kind: "everything", reason: `${file} is not classified` };
      }
      if (rust && commentFiles.has(file)) {
        // clippy はコメントを読む（`// SAFETY:` の注や doc の lint）。テストは選ばない。
        items.add("fmt");
        items.add("clippy");
        if (isGui(packageName)) {
          items.add("clippy-gui");
        }
        comments.add(file);
        continue;
      }
      if (file.endsWith("Cargo.toml")) {
        items.add("deps");
      }
      packages.add(packageName);
    }
  }
  const tested = graph.withDependents(packages);
  if (tested.size > 0) {
    items.add("fmt");
    items.add("clippy");
    items.add("test");
  }
  // パッケージそのものがほかの変更から選ばれたら、テストはパッケージ全体で回るので1本に絞らない。
  const namedPrograms = [...programs.values()]
    .filter((program) => !tested.has(program.package))
    .toSorted(comparePrograms);
  if (namedPrograms.length > 0) {
    // テストをビルドして流すのは `test` の項目だけ。`fmt`・`clippy` はこのテストに要らない。
    items.add("test");
  }
  for (const [packageName, packageItems] of PACKAGE_ITEMS) {
    if (tested.has(packageName)) {
      for (const item of packageItems) {
        items.add(item);
      }
    }
  }
  return {
    kind: "items",
    items: [...items].toSorted(compareCodePoints),
    packages: [...tested].toSorted(compareCodePoints),
    programs: namedPrograms,
    commentOnly: [...comments].toSorted(compareCodePoints),
  };
}
