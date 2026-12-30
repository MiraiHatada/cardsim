// Cargo の `--message-format=json` の出力から、テストプログラムを取り出す。
// 実行ファイルの場所から一時ディレクトリと `<target>` を追い、回し直しのコマンドも組み立てる。
import { basename, delimiter, dirname, isAbsolute, join, relative, sep } from "node:path";

import { arrayField, field, stringField, stringsOf } from "../../lib/cargo-metadata.ts";
import { isRecord } from "../../lib/json.ts";
import { compareCodePoints } from "../../lib/order.ts";
import { Graph } from "./changed.ts";

/** ビルドしたテストプログラム。 */
export interface TestBinary {
  readonly package: string;
  readonly target: string;
  readonly kind: TargetKind;
  readonly executable: string;
  readonly manifest: string;
  /** Cargo がこのプログラムに渡す欄のうち、パッケージとビルドスクリプトから決まるもの。 */
  readonly env: readonly (readonly [string, string])[];
}

/** テストプログラムの種類。回し直しのコマンドの選び方が変わる。 */
export type TargetKind = "lib" | "bin" | "example" | "integration";

/** 子のプロセスに渡すコマンドの組み立て。 */
export interface CommandParts {
  readonly program: string;
  readonly args: readonly string[];
  readonly cwd: string;
  readonly env: Record<string, string>;
}

/** ライブラリのターゲットの種類。どれも `cargo test --lib` で選べる。 */
const LIBRARY_KINDS: readonly string[] = [
  "lib",
  "rlib",
  "dylib",
  "cdylib",
  "staticlib",
  "proc-macro",
];

/** テストプログラム間でのCPUの取り合いを減らすため、各プログラムで libtest が同時に実行するテスト数を制限する。 */
const TEST_THREADS = 4;

/** ターゲットの種類の並びから、テストプログラムの種類を決める。知らない種類は、打てるコマンドが無いのでエラーにする。 */
export function targetKind(kinds: readonly string[]): TargetKind {
  if (kinds.includes("test")) {
    return "integration";
  }
  if (LIBRARY_KINDS.some((kind) => kinds.includes(kind))) {
    return "lib";
  }
  if (kinds.includes("bin")) {
    return "bin";
  }
  if (kinds.includes("example")) {
    return "example";
  }
  throw new Error(
    `a test program of an unknown target kind: [${kinds.map((kind) => JSON.stringify(kind)).join(", ")}]`,
  );
}

/** JSONの1行を読む。オブジェクトでなければ `undefined`。 */
function parseMessage(line: string): Record<string, unknown> | undefined {
  let value: unknown;
  try {
    value = JSON.parse(line);
  } catch {
    return undefined;
  }
  return isRecord(value) ? value : undefined;
}

/** `--message-format=json` の出力から、テストプログラムを取り出す。知らないパッケージのものは黙って飛ばさない。 */
export function parseBinaries(messages: string, graph: Graph): TestBinary[] {
  const scriptEnv = buildScriptEnv(messages);
  const programs = builtPrograms(messages);
  const binaries: TestBinary[] = [];
  for (const line of messages.split("\n")) {
    const message = parseMessage(line);
    if (message === undefined) {
      continue;
    }
    if (field(message, "reason") !== "compiler-artifact") {
      continue;
    }
    if (field(field(message, "profile"), "test") !== true) {
      continue;
    }
    const executable = stringField(message, "executable");
    const manifest = stringField(message, "manifest_path");
    if (executable === null || manifest === null) {
      continue;
    }
    const packageName = graph.packageOfManifest(manifest);
    if (packageName === undefined) {
      throw new Error(`a test program of an unknown package: ${manifest}`);
    }
    const kinds = stringsOf(field(field(message, "target"), "kind"));
    const kind = targetKind(kinds);
    const env: (readonly [string, string])[] = [...graph.envOf(packageName)];
    const packageId = stringField(message, "package_id");
    if (kind === "integration" && packageId !== null) {
      env.push(...(programs.get(packageId) ?? []));
    }
    if (packageId !== null) {
      env.push(...(scriptEnv.get(packageId) ?? []));
    }
    binaries.push({
      package: packageName,
      target: stringField(field(message, "target"), "name") ?? "",
      kind,
      executable,
      manifest,
      env,
    });
  }
  return binaries;
}

/** パッケージID → ビルドスクリプトが決めた欄（`OUT_DIR` と `cargo:rustc-env`）。Cargo は実行時にも渡す。 */
export function buildScriptEnv(
  messages: string,
): ReadonlyMap<string, readonly (readonly [string, string])[]> {
  const scripts = new Map<string, (readonly [string, string])[]>();
  for (const line of messages.split("\n")) {
    const message = parseMessage(line);
    if (message === undefined || field(message, "reason") !== "build-script-executed") {
      continue;
    }
    const packageId = stringField(message, "package_id");
    if (packageId === null) {
      continue;
    }
    const env: (readonly [string, string])[] = [];
    const outDir = stringField(message, "out_dir");
    if (outDir !== null) {
      env.push(["OUT_DIR", outDir]);
    }
    for (const pair of arrayField(message, "env") ?? []) {
      if (Array.isArray(pair)) {
        const name: unknown = pair[0];
        const value: unknown = pair[1];
        if (typeof name === "string" && typeof value === "string") {
          env.push([name, value]);
        }
      }
    }
    scripts.set(packageId, env);
  }
  return scripts;
}

/** パッケージのID → `CARGO_BIN_EXE_<name>` の欄。Cargo は結合テストに実行時にも渡す。 */
export function builtPrograms(
  messages: string,
): ReadonlyMap<string, readonly (readonly [string, string])[]> {
  const programs = new Map<string, (readonly [string, string])[]>();
  for (const line of messages.split("\n")) {
    const message = parseMessage(line);
    if (message === undefined || field(message, "reason") !== "compiler-artifact") {
      continue;
    }
    if (field(field(message, "profile"), "test") === true) {
      continue;
    }
    if (!stringsOf(field(field(message, "target"), "kind")).includes("bin")) {
      continue;
    }
    const packageId = stringField(message, "package_id");
    const name = stringField(field(message, "target"), "name");
    const executable = stringField(message, "executable");
    if (packageId === null || name === null || executable === null) {
      continue;
    }
    const entries = programs.get(packageId) ?? [];
    entries.push([`CARGO_BIN_EXE_${name}`, executable]);
    programs.set(packageId, entries);
  }
  return programs;
}

/** ビルドスクリプトが指定したリンク先。ターゲットの中のものを、Cargo と同じく実行時のDLLの探索に足す。 */
export function linkedDirs(messages: string): readonly string[] {
  const dirs = new Set<string>();
  for (const line of messages.split("\n")) {
    const message = parseMessage(line);
    if (message === undefined || field(message, "reason") !== "build-script-executed") {
      continue;
    }
    for (const pathValue of arrayField(message, "linked_paths") ?? []) {
      if (typeof pathValue !== "string") {
        continue;
      }
      // `native=<dir>` の形でも `<dir>` の形でも来る。
      const equals = pathValue.indexOf("=");
      dirs.add(equals < 0 ? pathValue : pathValue.slice(equals + 1));
    }
  }
  return [...dirs].toSorted(compareCodePoints);
}

/** 実行ファイルの `<target>/<profile>`。 */
export function profileDir(executable: string): string {
  const directory = dirname(executable);
  if (basename(directory) === "deps") {
    return dirname(directory);
  }
  // テストの実行ファイルを `build` の下に置く Cargo の形。
  if (basename(directory) === "out") {
    const build = ancestor(directory, 3);
    if (build !== undefined && basename(build) === "build") {
      return ancestor(directory, 4) ?? directory;
    }
  }
  return dirname(directory);
}

/** 実行ファイルのワークスペースの `<target>`。`CARGO_TARGET_DIR` を変えても実行ファイルのパスから追える。 */
export function targetDir(executable: string): string {
  const profile = profileDir(executable);
  return dirname(profile);
}

/** `path` の `count` 個上のディレクトリ。無ければ `undefined`。 */
function ancestor(path: string, count: number): string | undefined {
  let current: string | undefined = path;
  for (let index = 0; index < count; index += 1) {
    if (current === undefined) {
      return undefined;
    }
    const parent = dirname(current);
    current = parent === current ? undefined : parent;
  }
  return current;
}

/** 一時ファイルを `<target>/t` に置く。Defender による一時ファイルの走査を減らすため。 */
export function tempRoot(binary: TestBinary): string {
  return join(targetDir(binary.executable), "t");
}

/**
 * テストプログラム1つを、Cargo と同じ作業ディレクトリと環境で動かすコマンド。
 * 自分も Cargo から起こされることがあるので、受け継いだ `CARGO_PKG_*` を消してから書き込む。
 */
export function testCommandParts(binary: TestBinary, linked: readonly string[]): CommandParts {
  const manifestDir = dirname(binary.manifest);
  const temp = tempRoot(binary);
  const env: Record<string, string> = {};
  for (const [name, value] of Object.entries(process.env)) {
    if (value === undefined || name.startsWith("CARGO_PKG_")) {
      continue;
    }
    env[name] = value;
  }
  env["CARGO_MANIFEST_DIR"] = manifestDir;
  env["CARGO_MANIFEST_PATH"] = binary.manifest;
  for (const [name, value] of binary.env) {
    env[name] = value;
  }
  env["RUST_TEST_THREADS"] = TEST_THREADS.toString();
  env["TEMP"] = temp;
  env["TMP"] = temp;
  // 一時のフォルダーから親のチェックアウトの `.git` を見つけないようにする。
  env["GIT_CEILING_DIRECTORIES"] = temp;

  // 実行ファイルは `<target>/<profile>/deps` か `.../build/<パッケージ>/<hash>/out` にある。
  const out = dirname(binary.executable);
  const profile = profileDir(binary.executable);
  const target = targetDir(binary.executable);
  const path: string[] = linked.filter((directory) => isInside(directory, target));
  path.push(profile, out);
  const existing = process.env["PATH"];
  if (existing !== undefined) {
    path.push(...existing.split(delimiter));
  }
  // Windows の環境変数の名前は大文字・小文字を区別しないので、写した `Path` を消してから書き込む。
  for (const name of Object.keys(env)) {
    if (name.toLowerCase() === "path") {
      delete env[name];
    }
  }
  env["PATH"] = path.join(delimiter);
  return { program: binary.executable, args: [], cwd: manifestDir, env };
}

/** `child` が `parent` の中か（同じパスも含む）。 */
function isInside(child: string, parent: string): boolean {
  const path = relative(parent, child);
  return path !== "" && !path.startsWith("..") && !isAbsolute(path) && !path.startsWith(`..${sep}`);
}

/** 回し直すコマンドの引数。ターゲットの種類ごとに選び方が変わる。 */
function rerunArgs(binary: TestBinary): string {
  let selector: string;
  if (binary.kind === "lib") {
    selector = "--lib";
  } else if (binary.kind === "bin") {
    selector = `--bin ${binary.target}`;
  } else if (binary.kind === "example") {
    selector = `--example ${binary.target}`;
  } else {
    selector = `--test ${binary.target}`;
  }
  return `-p ${binary.package} ${selector}`;
}

/** リポジトリのルートからそのまま打てる回し直しのコマンド。 */
export function rerunCommand(binary: TestBinary): string {
  return `cargo test ${rerunArgs(binary)}`;
}
