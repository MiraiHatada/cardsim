// テストの見本を読み、テストプログラムと結果の値を組み立てる、テストが共有するヘルパー。
import { readFile } from "node:fs/promises";
import { join } from "node:path";

import { type TargetKind, type TestBinary } from "./cargo-messages.ts";
import { Graph, type Program } from "./changed.ts";
import { type Outcome, type ProgramTime } from "./libtest.ts";
import { type Heavy, type HeavyList, selectBinaries } from "./runner.ts";

/** 見本のチェックアウトのルート。 */
export const FIXTURE_ROOT = "C:\\w";

/** 見本のファイルを読む。 */
export async function fixture(name: string): Promise<string> {
  return await readFile(join(import.meta.dirname, "..", "..", "fixtures", "check", name), "utf8");
}

/** `cargo test --no-run --message-format=json --workspace` の記録。 */
export const BUILD_WORKSPACE = await fixture("build-workspace.jsonl");
/** `cargo test --no-run --message-format=json -p a --test chosen` の記録。 */
export const BUILD_PROGRAM = await fixture("build-program.jsonl");
/** `cargo test --no-run --message-format=json -p a -p cardsim-fetch` の記録。 */
export const BUILD_PACKAGES = await fixture("build-packages.jsonl");
/** `cargo test --no-run --message-format=json -p cardsim-gui` の記録（`replay` だけ）。 */
export const BUILD_GUI = await fixture("build-gui.jsonl");
/** 重いテストの一覧の見本。実際の一覧に依存せずにテストの選び方を確かめる。 */
export const HEAVY_SAMPLE: HeavyList = [
  ["cardsim-gui-play", "replay"],
  ["cardsim-probe", "fuzz"],
];
/** 1回目で落ち、2回目で通るテスト1本の出力。 */
export const FLAKY_FIRST = await fixture("libtest-flaky-first.txt");
/** 上のテストを `--exact` で回し直した出力。 */
export const FLAKY_RERUN = await fixture("libtest-flaky-rerun.txt");
/** 毎回落ちるテスト1本の出力。 */
export const ALWAYS_FAILS = await fixture("libtest-always-fails.txt");

/** 記録したルートのワークスペースの依存。 */
export async function recordedGraph(): Promise<Graph> {
  return Graph.fromMetadata(FIXTURE_ROOT, JSON.parse(await fixture("recorded-metadata.json")));
}

/** パッケージとターゲットの組。 */
export function program(packageName: string, target: string): Program {
  return { package: packageName, target };
}

/** 名前の並びを文字列にする。 */
export function names(list: readonly string[]): string[] {
  return [...list];
}

/** テストプログラム。 */
export function binaryOf(
  packageName: string,
  target: string,
  kind: TargetKind = "integration",
): TestBinary {
  return {
    package: packageName,
    target,
    kind,
    executable: join(FIXTURE_ROOT, "target", "debug", "deps", "x.exe"),
    manifest: join(FIXTURE_ROOT, "Cargo.toml"),
    env: [],
  };
}

/** テストプログラムの (パッケージ, ターゲット)。名前の順。 */
export function pairs(binaries: readonly TestBinary[]): [string, string][] {
  return binaries
    .map((binary): [string, string] => [binary.package, binary.target])
    .toSorted((a, b) => (a[0] === b[0] ? (a[1] < b[1] ? -1 : 1) : a[0] < b[0] ? -1 : 1));
}

/** 期待する (パッケージ, ターゲット) の並び。 */
export function expected(list: readonly (readonly [string, string])[]): [string, string][] {
  return list.map(([packageName, target]): [string, string] => [packageName, target]);
}

/** 記録したビルド `messages` から選ぶ。 */
export async function select(
  messages: string,
  packages: readonly string[] | null,
  programs: readonly Program[],
  heavy: Heavy,
): Promise<Awaited<ReturnType<typeof selectBinaries>>> {
  return selectBinaries(messages, await recordedGraph(), packages, programs, heavy, HEAVY_SAMPLE);
}

/** テストプログラム1つにかかった時間。 */
export function programTime(command: string, seconds: number): ProgramTime {
  return { command, seconds };
}

/** 1項目の結果。 */
export function outcome(
  packageName: string,
  target: string,
  kind: TargetKind,
  code: number,
  output: string,
): Outcome {
  return {
    binary: binaryOf(packageName, target, kind),
    passed: code === 0,
    code,
    output,
    seconds: 1.5,
  };
}

/** 例外の文を返す。 */
export function messageOf(operation: () => unknown): string {
  try {
    operation();
  } catch (error) {
    return error instanceof Error ? error.message : String(error);
  }
  throw new Error("the operation did not fail");
}

/** 非同期の例外の文を返す。 */
export async function messageOfAsync(operation: () => Promise<unknown>): Promise<string> {
  try {
    await operation();
  } catch (error) {
    return error instanceof Error ? error.message : String(error);
  }
  throw new Error("the operation did not fail");
}
