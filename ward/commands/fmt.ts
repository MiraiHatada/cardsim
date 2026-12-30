// `pnpm ward fmt [--check]`：ルートのワークスペースの全部の crate を `cargo fmt` で整形する。`--check` は書かずに比べる。
//
// `cargo fmt --all` は全部のターゲットの絶対パスを1本のコマンドラインで rustfmt に渡すので、深いディレクトリのチェックアウトでは Windows の上限を超えて起動しない。
// パスの長さの合計が上限に収まるように crate を組に分け、`cargo fmt -p …` を組の数だけ回す。
import { parseArgs } from "node:util";

import { startCommand } from "../lib/arguments.ts";
import { arrayField, loadMetadata, stringField } from "../lib/cargo-metadata.ts";
import { describeError } from "../lib/json.ts";
import { type OutputLine, streamProcess, writeOutputLine } from "../lib/process.ts";

/** 使い方。 */
const USAGE = "usage: pnpm ward fmt [--check]";

/** 1回の rustfmt に渡すパスの合計文字数の目安。並列に実行する組を増やすため、Windows の上限（32,767文字）より小さくする。 */
export const PATHS_LIMIT = 5_000;

/** パス1つに付く文字：先頭の `\\?\`、引用符2つ、区切りの空白。 */
const PATH_EXTRA = 7;

/** crate と、rustfmt に渡すパスの文字数。 */
export interface FormatPackage {
  readonly name: string;
  readonly characters: number;
}

/** `cargo metadata --no-deps` から crate を読む。 */
export function readPackages(metadata: unknown): readonly FormatPackage[] {
  return (arrayField(metadata, "packages") ?? []).map((packageValue) => {
    const name = stringField(packageValue, "name");
    if (name === null) {
      throw new Error("cargo metadata has a package without name");
    }
    let characters = 0;
    for (const target of arrayField(packageValue, "targets") ?? []) {
      const path = stringField(target, "src_path");
      if (path === null) {
        throw new Error(`cargo metadata has a target of ${name} without src_path`);
      }
      characters += path.length + PATH_EXTRA;
    }
    return { name, characters };
  });
}

/** crate を並びのまま、文字数の合計が `limit` までの組に分ける。1つで超える crate は1つだけの組にする。 */
export function batches(
  packages: readonly FormatPackage[],
  limit: number,
): readonly (readonly string[])[] {
  const found: string[][] = [];
  let used = 0;
  for (const { name, characters } of packages) {
    const current = found.at(-1);
    if (current === undefined || used + characters > limit) {
      found.push([name]);
      used = characters;
    } else {
      current.push(name);
      used += characters;
    }
  }
  return found;
}

/** 1つの組の `cargo` の引数。 */
export function formatArguments(names: readonly string[], check: boolean): readonly string[] {
  const args = ["fmt", ...names.flatMap((name) => ["-p", name])];
  if (check) {
    args.push("--check");
  }
  return args;
}

/** 組ごとの実行結果。出力行は受け取った順に保持する。 */
export interface BatchResult {
  readonly code: number;
  readonly lines: readonly OutputLine[];
}

/** 全組を並列に実行し、組の順に出力する。失敗した組が複数あれば、完了順ではなく組の順で最初の終了コードを返す。 */
export async function runBatches(
  groups: readonly (readonly string[])[],
  runBatch: (names: readonly string[]) => Promise<BatchResult>,
  write: (line: OutputLine) => Promise<void>,
): Promise<number> {
  const results = await Promise.all(groups.map((names) => runBatch(names)));
  let failed = 0;
  for (const result of results) {
    for (const line of result.lines) {
      await write(line);
    }
    failed = failed === 0 ? result.code : failed;
  }
  return failed;
}

/** 全部の組を回す。落ちた組があっても残りを回し、最初に落ちた組の終了コードを返す。 */
export async function run(root: string, args: readonly string[]): Promise<number> {
  const start = startCommand(args, { flags: ["--check"] }, USAGE);
  if (start !== undefined) {
    return start;
  }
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
    return 2;
  }
  try {
    const packages = readPackages(await loadMetadata(root, { manifestPath: null, noDeps: true }));
    return await runBatches(
      batches(packages, PATHS_LIMIT),
      async (names) => {
        const lines: OutputLine[] = [];
        const code = await streamProcess("cargo", formatArguments(names, check), root, {
          handle: (line) => {
            lines.push(line);
            return Promise.resolve();
          },
        });
        return { code, lines };
      },
      writeOutputLine,
    );
  } catch (error) {
    console.error(describeError(error));
    return 1;
  }
}
