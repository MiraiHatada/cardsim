// `pnpm ward crate-deps`：各 `Cargo.toml` の直接の依存が、許可の一覧 `ALLOWED` に合うか。
//
// 依存は `cargo metadata --format-version 1 --no-deps` のJSONから読む（Cargo の読みをそのまま使う）。
// ワークスペースの各パッケージの `dependencies`（`name` は `package` の別名を解いた名前）を読む。
// そこからリポジトリの中のパッケージ（`source` が無く `path` がリポジトリのルートの中のもの）を除いたものが、一覧でそのクレートを使ってよい所にあることを確かめる。
// ライセンスは `Cargo.lock` だけでは決まらないので、この項目では見ない。
//
// あわせて、ルートのワークスペースでは、`#![no_std]` の crate の `src/` に `extern crate std` が無いことを確かめる。
// 依存を解決した `cargo metadata` の `resolve` から、`raw` の変換の結果を変えうる serde_json の feature が有効でないことも確かめる。
// Cargo は feature を統一するので、`raw` の解析の結果がほかの crate の宣言で変わりうるため。
// `--manifest-path` で別のワークスペースを渡したときは、依存の照合だけを回す。
import { readFile, readdir } from "node:fs/promises";
import { basename, dirname, isAbsolute, join, relative, sep } from "node:path";
import { parseArgs } from "node:util";

import { ALLOWED, NO_STD_CRATES, SERDE_JSON_RESULT_FEATURES } from "../rules/allowed-crates.ts";
import { startCommand } from "../lib/arguments.ts";
import { arrayField, field, loadMetadata, stringField, stringsOf } from "../lib/cargo-metadata.ts";
import { isMissingFile } from "../lib/fs.ts";
import { describeError, isRecord } from "../lib/json.ts";
import { type Lexeme, lex } from "../lib/rust-lex.ts";

/** 検査の結果。`lines` は標準出力に出す行。 */
export interface Report {
  readonly code: number;
  readonly lines: readonly string[];
}

/** `extern crate std` を書いている行（1始まりの行番号と、その行の中身）。 */
export interface StdCrateLine {
  readonly line: number;
  readonly code: string;
}

/** `ALLOWED` を `crate -> 使ってよい所` の形にする。 */
export function allowedPlaces(): ReadonlyMap<string, ReadonlySet<string>> {
  const places = new Map<string, ReadonlySet<string>>();
  for (const entry of ALLOWED) {
    places.set(entry.name, new Set(entry.places));
  }
  return places;
}

/** リポジトリの中のパッケージへの依存か（`source` が無く、`path` がリポジトリのルートの中）。 */
export function isWorkspaceDependency(
  source: string | null,
  path: string | null,
  repository: string,
): boolean {
  if (source !== null || path === null) {
    return false;
  }
  return isInside(repository, path);
}

/**
 * `#![no_std]` にした純粋な crate の `src/` に `extern crate std` が無いことを確かめる。
 * `#![no_std]` は std を使えなくするが、`extern crate std;` を書けばその crate だけ std を取り込める。
 * 書かれていないことはコンパイラが見ないので、ここで見る。テストのモジュールも見る。
 */
export async function checkNoStdSources(root: string): Promise<Report> {
  const files: string[] = [];
  for (const krate of NO_STD_CRATES) {
    await collectRustFiles(join(root, "crates", krate, "src"), files);
  }
  const lines: string[] = [];
  for (const path of files) {
    let text: string;
    try {
      text = await readFile(path, "utf8");
    } catch (error) {
      throw new Error(`${path}: ${describeError(error)}`, { cause: error });
    }
    for (const found of stdCrateLines(text)) {
      lines.push(
        `${shownUnder(root, path)}:${found.line}: a pure crate may not write \`${found.code}\` (the compiler must see the crate is no_std)`,
      );
    }
  }
  if (lines.length > 0) {
    return { code: 1, lines };
  }
  return {
    code: 0,
    lines: [`no_std sources: no \`extern crate std\` in ${NO_STD_CRATES.length.toString()} crates`],
  };
}

/** ワークスペースの各パッケージの直接の依存を許可の一覧と照らす。 */
export function checkDependencies(metadata: unknown, repository: string): Report {
  const memberList = arrayField(metadata, "workspace_members");
  if (memberList === null) {
    throw new Error("the cargo metadata has no workspace_members");
  }
  const members = new Set(stringsOf(memberList));
  const packages = arrayField(metadata, "packages");
  if (packages === null) {
    throw new Error("the cargo metadata has no packages");
  }
  const allowed = allowedPlaces();
  const failures: string[] = [];
  let dependencies = 0;
  let crates = 0;
  for (const packageValue of packages) {
    const id = stringField(packageValue, "id") ?? "";
    if (!members.has(id)) {
      continue;
    }
    crates += 1;
    const manifest = stringField(packageValue, "manifest_path");
    if (manifest === null) {
      throw new Error("a workspace package has no manifest_path");
    }
    const area = basename(dirname(manifest));
    const shown = shownUnder(repository, manifest);
    const list = arrayField(packageValue, "dependencies");
    if (list === null) {
      continue;
    }
    for (const dependency of list) {
      const name = stringField(dependency, "name");
      if (name === null) {
        throw new Error("a dependency has no name in the cargo metadata");
      }
      const source = stringField(dependency, "source");
      const path = stringField(dependency, "path");
      if (isWorkspaceDependency(source, path, repository)) {
        continue;
      }
      dependencies += 1;
      const places = allowed.get(name);
      if (places === undefined || !places.has(area)) {
        failures.push(
          `${shown}: ${area} may not use ${name} (not in the allowed list in ward/rules/allowed-crates.ts; add a dependency only with the user's agreement)`,
        );
      }
    }
  }
  if (failures.length > 0) {
    return { code: 1, lines: failures };
  }
  return {
    code: 0,
    lines: [
      `direct dependencies: ${dependencies.toString()} external in ${crates.toString()} crates; the allowed list allows all`,
    ],
  };
}

/** `cargo metadata` の `resolve` から、`raw` の変換の結果を変えうる serde_json の feature を見る。 */
export function checkJsonFeatures(metadata: unknown): Report {
  const packages = arrayField(metadata, "packages");
  if (packages === null) {
    throw new Error("the cargo metadata has no packages");
  }
  const serdeJson: ReadonlySet<string> = new Set(
    packages
      .filter((packageValue) => stringField(packageValue, "name") === "serde_json")
      .map((packageValue) => stringField(packageValue, "id"))
      .filter((id): id is string => id !== null),
  );
  if (serdeJson.size === 0) {
    return {
      code: 0,
      lines: [
        "serde_json features that can change the raw result: serde_json is not in the workspace",
      ],
    };
  }
  const resolve = field(metadata, "resolve");
  const nodes = isRecord(resolve) ? arrayField(resolve, "nodes") : null;
  if (nodes === null) {
    throw new Error("the resolved cargo metadata has no resolve.nodes");
  }
  const failures: string[] = [];
  for (const node of nodes) {
    const id = stringField(node, "id");
    if (id === null || !serdeJson.has(id)) {
      continue;
    }
    const features = new Set(stringsOf(field(node, "features")));
    for (const feature of SERDE_JSON_RESULT_FEATURES) {
      if (!features.has(feature)) {
        continue;
      }
      const enablers = packages
        .filter((packageValue) =>
          (arrayField(packageValue, "dependencies") ?? []).some(
            (dependency) =>
              stringField(dependency, "name") === "serde_json" &&
              stringsOf(field(dependency, "features")).includes(feature),
          ),
        )
        .map((packageValue) => stringField(packageValue, "name"))
        .filter((name): name is string => name !== null);
      const by = enablers.length === 0 ? "" : ` (declared by ${enablers.join(", ")})`;
      failures.push(
        `serde_json is built with the \`${feature}\` feature${by}, which can change the result of the raw conversion; Cargo unifies features across the workspace, so remove it from the dependencies that enable it`,
      );
    }
  }
  if (failures.length > 0) {
    return { code: 1, lines: failures };
  }
  return {
    code: 0,
    lines: [
      `serde_json features that can change the raw result: none of ${SERDE_JSON_RESULT_FEATURES.join(", ")}`,
    ],
  };
}

/** `extern crate std` を書いている行を、字句から探す。コメントと文字列の中は見ない。 */
export function stdCrateLines(text: string): readonly StdCrateLine[] {
  let lexemes: readonly Lexeme[];
  try {
    lexemes = lex(text);
  } catch {
    return [];
  }
  const code = lexemes.filter((lexeme) => lexeme.kind === "code");
  const lines = sourceLines(text);
  const found: StdCrateLine[] = [];
  for (let index = 0; index + 2 < code.length; index += 1) {
    if (
      code[index]?.text === "extern" &&
      code[index + 1]?.text === "crate" &&
      code[index + 2]?.text === "std"
    ) {
      const line = code[index]?.line ?? 0;
      found.push({ line, code: (lines[line - 1] ?? "").trim() });
    }
  }
  return found;
}

/** 使い方。 */
const USAGE = "usage: pnpm ward crate-deps [--manifest-path <path>]";

/** コマンドの入口。引数の誤りは2、違反は1、通れば0。 */
export async function run(root: string, args: readonly string[]): Promise<number> {
  const start = startCommand(args, { values: ["--manifest-path"] }, USAGE);
  if (start !== undefined) {
    return start;
  }
  const parsed = parseArguments(args);
  if (parsed === null) {
    return 2;
  }
  try {
    const manifestPath = parsed.manifestPath;
    const metadata = await loadMetadata(root, { manifestPath, noDeps: true });
    // ルートのワークスペースか（`--manifest-path Cargo.toml` も同じ）。ルートのときだけ no_std と serde_json の feature を見る。
    // 変換の結果を変えうる feature は、依存を解決した後の feature で見る。
    // 外部の crate が有効にした場合も捕まえる。`--no-deps` のメタデータには `resolve` が無い。
    const workspaceRoot = stringField(metadata, "workspace_root");
    const atRoot = workspaceRoot === null || relative(root, workspaceRoot) === "";
    const resolved = atRoot
      ? await loadMetadata(root, { manifestPath: null, noDeps: false })
      : null;
    const reports: Report[] = [];
    if (atRoot) {
      reports.push(await checkNoStdSources(root));
    }
    reports.push(checkDependencies(metadata, repositoryOf(workspaceRoot, root, !atRoot)));
    if (resolved !== null) {
      reports.push(checkJsonFeatures(resolved));
    }
    const lines = reports.flatMap((report) => report.lines);
    if (lines.length > 0) {
      console.log(lines.join("\n"));
    }
    return reports.some((report) => report.code !== 0) ? 1 : 0;
  } catch (error) {
    console.error(describeError(error));
    return 1;
  }
}

/** `--manifest-path` を読む。誤りなら標準エラーに出して `null`。 */
function parseArguments(args: readonly string[]): { readonly manifestPath: string | null } | null {
  let manifestPath: string | null;
  try {
    const parsed = parseArgs({
      args,
      options: { "manifest-path": { type: "string" } },
      allowPositionals: false,
      strict: true,
    });
    manifestPath = parsed.values["manifest-path"] ?? null;
  } catch (error) {
    console.error(describeError(error));
    console.error(USAGE);
    return null;
  }
  return { manifestPath };
}

/** 比べるリポジトリのルート。ルートのワークスペースは `workspace_root`、別のワークスペースはその親。 */
function repositoryOf(workspaceRoot: string | null, root: string, nested: boolean): string {
  if (workspaceRoot === null) {
    return root;
  }
  return nested ? dirname(workspaceRoot) : workspaceRoot;
}

/** `readdir` の項目。 */
interface Entry {
  readonly name: string;
  isDirectory(): boolean;
}

/** `src/` の下の `.rs` を集める。無いディレクトリは飛ばす（フィクスチャのワークスペースなど）。 */
async function collectRustFiles(directory: string, files: string[]): Promise<void> {
  let entries: Entry[];
  try {
    entries = await readdir(directory, { withFileTypes: true });
  } catch (error) {
    if (isMissingFile(error)) {
      return;
    }
    throw new Error(`${directory}: ${describeError(error)}`, { cause: error });
  }
  for (const entry of entries) {
    const path = join(directory, entry.name);
    if (entry.isDirectory()) {
      await collectRustFiles(path, files);
    } else if (hasRustExtension(entry.name)) {
      files.push(path);
    }
  }
}

/** 拡張子が `rs` の名前か。`.rs` だけの名前は、拡張子が無いと見る。 */
function hasRustExtension(name: string): boolean {
  const dot = name.lastIndexOf(".");
  return dot > 0 && name.slice(dot) === ".rs";
}

/** `path` を `root` からの `/` 区切りのパスにする。外にあれば相対にせず、区切りだけを `/` にする。 */
function shownUnder(root: string, path: string): string {
  const rel = relative(root, path);
  if (rel === "") {
    return "";
  }
  if (rel === ".." || rel.startsWith(`..${sep}`) || isAbsolute(rel)) {
    return path.replaceAll("\\", "/");
  }
  return rel.replaceAll("\\", "/");
}

/** `candidate` が `repository` の中か（文字列の前方一致ではなく、パスの区切りの単位で見る）。 */
function isInside(repository: string, candidate: string): boolean {
  const rel = relative(repository, candidate);
  return rel === "" || (!isAbsolute(rel) && rel !== ".." && !rel.startsWith(`..${sep}`));
}

/** 字句の行番号を引くための、行ごとのソース。 */
function sourceLines(text: string): readonly string[] {
  return text.split("\n").map((line) => (line.endsWith("\r") ? line.slice(0, -1) : line));
}
