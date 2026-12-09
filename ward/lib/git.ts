// git の一覧。`git ls-files` を読む所を、この関数にまとめる。
import { describeError } from "./json.ts";
import { type ProcessResult, runProcess } from "./process.ts";

/** 一覧するファイルの種類。 */
export type FileSelection = "tracked" | "untracked" | "all";

/**
 * `git ls-files -z` の結果。リポジトリのルートからの `/` 区切りのパスを返す。
 * 非ASCIIのパスをそのまま受けるため、`-z` で読み、`core.quotePath=false` を付ける。
 * `paths` は `--` の後ろに渡す絞り込み（リポジトリのルートからのパス）。
 * git を起こせないときと、git が失敗したときは、標準エラーを添えた `Error` にする。
 */
export async function listFiles(
  root: string,
  files: FileSelection,
  paths: readonly string[] = [],
): Promise<readonly string[]> {
  const args = ["-C", root, "-c", "core.quotePath=false", "ls-files", "-z"];
  if (files === "tracked" || files === "all") {
    args.push("--cached");
  }
  if (files === "untracked" || files === "all") {
    args.push("--others", "--exclude-standard");
  }
  if (paths.length > 0) {
    args.push("--", ...paths);
  }
  let result: ProcessResult;
  try {
    result = await runProcess("git", args, root);
  } catch (error) {
    throw new Error(`cannot run git: ${describeError(error)}`, { cause: error });
  }
  if (result.code !== 0) {
    throw new Error(`git ls-files failed: ${result.stderr.toString("utf8").trim()}`);
  }
  return result.stdout
    .toString("utf8")
    .split("\0")
    .filter((path) => path.length > 0);
}
