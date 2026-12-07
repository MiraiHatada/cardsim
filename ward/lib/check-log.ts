// 検査のログのディレクトリと、ログの書き込み。
//
// `check` は `out/check-all/<日時>/` に項目ごとの `<項目>.log` と `summary.txt` を残す。日時の形とディレクトリの形は `fuzz` も使う。
import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";

import { describeError } from "./json.ts";
import { fileStamp } from "./time.ts";

/** 検査のログのディレクトリ（`out/check-all/<日時>`）。 */
export function checkLogDir(root: string, stamp: string): string {
  return join(root, "out", "check-all", stamp);
}

/** ログのディレクトリを作り、パスを返す。日時は1回だけ読み、名前を固定する。 */
export async function createLogDir(root: string): Promise<string> {
  const directory = checkLogDir(root, fileStamp());
  try {
    await mkdir(directory, { recursive: true });
  } catch (error) {
    throw new Error(`cannot make the log directory ${directory}: ${describeError(error)}`, {
      cause: error,
    });
  }
  return directory;
}

/** ログを書く。中身は文字列か、子のプロセスの出力のバイト列。 */
export async function writeLog(path: string, contents: string | Buffer): Promise<void> {
  try {
    await writeFile(path, contents);
  } catch (error) {
    throw new Error(`cannot write ${path}: ${describeError(error)}`, { cause: error });
  }
}
