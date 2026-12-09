// `ja-style` が git を起こす所。git の失敗はエラーにする。
import { describeError } from "../../lib/json.ts";
import { type ProcessResult, runProcess } from "../../lib/process.ts";

interface GitResult {
  readonly code: number;
  readonly stdout: Buffer;
}

/** `git -C root <args>` を走らせ、終了コードと標準出力を返す。走らせられなければ `undefined`。 */
export async function gitTry(
  root: string,
  args: readonly string[],
): Promise<GitResult | undefined> {
  try {
    const result = await runProcess(
      "git",
      ["-C", root, "-c", "core.quotePath=false", ...args],
      root,
    );
    return { code: result.code, stdout: result.stdout };
  } catch {
    return undefined;
  }
}

/** `git -C root <args>` の標準出力。失敗はエラーにする。 */
export async function gitText(root: string, args: readonly string[]): Promise<string> {
  let result: ProcessResult;
  try {
    result = await runProcess("git", ["-C", root, "-c", "core.quotePath=false", ...args], root);
  } catch (error) {
    throw new Error(`cannot run git: ${describeError(error)}`, { cause: error });
  }
  if (result.code !== 0) {
    throw new Error(`git ${args.join(" ")} failed: ${result.stderr.toString("utf8").trim()}`);
  }
  return result.stdout.toString("utf8");
}
