// `pnpm ward scripts`：効果文の照合（`crates/parser` の example `probe` の `check`）を回す。
//
// カードのデータ（`data/fetched/cards.json`）が要るので `check` の項目には無い。
// データが無ければ子を起こさずに2で終わる（回せなかったことを通ったことにしない）。
// 子の標準出力は標準出力へ、標準エラーは標準エラーへ、そのまま流す。
//
// `--build-only` は照合の道具のビルドだけを回す（ループの暖気が使う）。ほかのモード（`measure`・`draft` など）は example を直に打つ。
// 終了コードは、照合では子の0を0、1を1（違いかデータに無いスクリプトがある）、それ以外を2にする。`--build-only` はビルドが通れば0、落ちれば2。
import { join } from "node:path";
import { parseArgs } from "node:util";

import { startCommand } from "../lib/arguments.ts";
import { isFile } from "../lib/fs.ts";
import { describeError } from "../lib/json.ts";
import { streamProcess, writeOutputLine } from "../lib/process.ts";
import { UsageError } from "../lib/usage.ts";

/** カードのデータの場所（リポジトリのルートから）。 */
const CARD_DATA = ["data", "fetched", "cards.json"];

/** 効果文の照合のコマンド。 */
const PROBE_COMMAND: readonly string[] = [
  "cargo",
  "run",
  "-q",
  "-p",
  "cardsim-parser",
  "--example",
  "probe",
  "--",
  "check",
];

/** 照合の道具のビルドのコマンド。 */
const BUILD_COMMAND: readonly string[] = [
  "cargo",
  "build",
  "-q",
  "-p",
  "cardsim-parser",
  "--example",
  "probe",
];

/** 引数の説明。`--help` で出す。 */
export function usage(): string {
  return USAGE;
}

const USAGE = [
  "usage: pnpm ward scripts [--build-only]",
  "",
  "  --build-only  build the probe example without running the check",
  "  --help        show this help",
].join("\n");

/** コマンドの引数。 */
export interface ScriptsOptions {
  readonly buildOnly: boolean;
}

/** 引数を読む。誤りは `UsageError` を投げる。 */
export function parseArguments(args: readonly string[]): ScriptsOptions {
  let buildOnly: boolean;
  try {
    const values = parseArgs({
      args,
      options: {
        "build-only": { type: "boolean" },
      },
      allowPositionals: false,
      strict: true,
    });
    buildOnly = values.values["build-only"] ?? false;
  } catch (error) {
    throw new UsageError(describeError(error), "usage: pnpm ward scripts [--build-only]");
  }
  return { buildOnly };
}

/** 照合のコマンド。 */
export function probeCommand(): readonly string[] {
  return PROBE_COMMAND;
}

/** 照合の道具のビルドのコマンド。 */
export function buildCommand(): readonly string[] {
  return BUILD_COMMAND;
}

/** 照合の子の終了コードを、コマンドの終了コードに写す。 */
export function probeExit(code: number): number {
  if (code === 0 || code === 1) {
    return code;
  }
  return 2;
}

/** ビルドの子の終了コードを、コマンドの終了コードに写す。 */
export function buildExit(code: number): number {
  return code === 0 ? 0 : 2;
}

/** カードのデータのパス。 */
export function cardDataPath(root: string): string {
  return join(root, ...CARD_DATA);
}

/** カードのデータが無ければ、そのことを知らせる1行。あれば `undefined`。 */
export async function missingCardData(root: string): Promise<string | undefined> {
  const path = cardDataPath(root);
  if (await isFile(path)) {
    return undefined;
  }
  return `no card data at ${path}: fetch the cards first`;
}

/** コマンドを回し、出力をそのまま流して終了コードを返す。起こせなければ2。 */
async function execute(root: string, command: readonly string[]): Promise<number> {
  try {
    return await streamProcess(command[0] ?? "", command.slice(1), root, {
      env: { CARGO_TERM_COLOR: "never" },
      handle: writeOutputLine,
    });
  } catch (error) {
    console.error(`cannot run ${command.join(" ")}: ${describeError(error)}`);
    return 2;
  }
}

/** 効果文の照合を回して終了コードを返す。 */
export async function run(root: string, args: readonly string[]): Promise<number> {
  const start = startCommand(args, { flags: ["--build-only"] }, usage());
  if (start !== undefined) {
    return start;
  }
  try {
    const options = parseArguments(args);
    if (options.buildOnly) {
      return buildExit(await execute(root, buildCommand()));
    }
    const missing = await missingCardData(root);
    if (missing !== undefined) {
      console.error(missing);
      return 2;
    }
    return probeExit(await execute(root, probeCommand()));
  } catch (error) {
    if (error instanceof UsageError) {
      console.error(error.message);
      if (error.usage !== undefined) {
        console.error(error.usage);
      }
      return 2;
    }
    console.error(describeError(error));
    return 1;
  }
}
