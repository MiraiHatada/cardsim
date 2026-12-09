// `cargo metadata` を `process.ts` のAPIで起こし、そのJSONを読む。
//
// 引数は、ルートのワークスペースでも `--manifest-path` で名指したワークスペースでも同じ形で組む（`--format-version 1`・`--no-deps` の有無・`--manifest-path`）。
// JSONのどの欄を読むかは各検査が決める。
import { describeError, isRecord, parseJson } from "./json.ts";
import { type ProcessResult, runProcess } from "./process.ts";

/** `cargo metadata` の起こし方。 */
export interface MetadataOptions {
  /** リポジトリのルートからのマニフェスト。`null` ならルートの `Cargo.toml`。 */
  readonly manifestPath: string | null;
  /** 依存を解決しない（`--no-deps`）。 */
  readonly noDeps: boolean;
}

/** 子のプロセスに渡すコマンドの組み立て。 */
export interface MetadataCommand {
  readonly program: string;
  readonly args: readonly string[];
  readonly cwd: string;
}

/** `cargo metadata` の起こし方。ルートで起こし、`CARGO_TARGET_DIR` や `--target-dir` は足さない。 */
export function metadataCommand(root: string, options: MetadataOptions): MetadataCommand {
  // 失敗のときに写す Cargo のエラーに、色の制御文字を混ぜない。
  const args = ["--color", "never", "metadata", "--format-version", "1"];
  if (options.noDeps) {
    args.push("--no-deps");
  }
  if (options.manifestPath !== null) {
    args.push("--manifest-path", options.manifestPath);
  }
  return { program: "cargo", args, cwd: root };
}

/** `cargo metadata` を起こし、出力のJSONを読む。 */
export async function loadMetadata(root: string, options: MetadataOptions): Promise<unknown> {
  const command = metadataCommand(root, options);
  let output: ProcessResult;
  try {
    output = await runProcess(command.program, command.args, command.cwd);
  } catch (error) {
    throw new Error(`cannot run cargo metadata: ${describeError(error)}`, { cause: error });
  }
  return readMetadata(
    options.manifestPath,
    output.code === 0,
    output.stdout.toString("utf8"),
    output.stderr.toString("utf8"),
  );
}

/** `cargo metadata` の結果を読む。失敗は、どのマニフェストかと Cargo のエラーを添えたエラーにする。 */
export function readMetadata(
  manifestPath: string | null,
  success: boolean,
  stdout: string,
  stderr: string,
): unknown {
  if (!success) {
    throw new Error(`cargo metadata failed for ${manifestPath ?? "Cargo.toml"}: ${stderr.trim()}`);
  }
  try {
    return parseJson(stdout, "the cargo metadata");
  } catch (error) {
    throw new Error(`cannot read the cargo metadata JSON: ${describeError(error)}`, {
      cause: error,
    });
  }
}

/** オブジェクトの欄。オブジェクトでなければ `undefined`。 */
export function field(value: unknown, key: string): unknown {
  return isRecord(value) ? value[key] : undefined;
}

/** 欄の文字列。文字列でなければ `null`。 */
export function stringField(value: unknown, key: string): string | null {
  const item = field(value, key);
  return typeof item === "string" ? item : null;
}

/** 欄の並び。並びでなければ `null`。 */
export function arrayField(value: unknown, key: string): readonly unknown[] | null {
  const item = field(value, key);
  return Array.isArray(item) ? item : null;
}

/** 文字列だけを残した並び。 */
export function stringsOf(value: unknown): readonly string[] {
  return Array.isArray(value)
    ? value.filter((item): item is string => typeof item === "string")
    : [];
}
