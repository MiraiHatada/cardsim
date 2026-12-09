// ファイルとディレクトリの有無。読めないパスは「無い」に倒す。
import { readdir, stat } from "node:fs/promises";

/** ファイルか。 */
export async function isFile(path: string): Promise<boolean> {
  try {
    return (await stat(path)).isFile();
  } catch {
    return false;
  }
}

/** ディレクトリか。 */
export async function isDirectory(path: string): Promise<boolean> {
  try {
    return (await stat(path)).isDirectory();
  } catch {
    return false;
  }
}

/** パスがあるか（ファイルでもディレクトリでも）。 */
export async function exists(path: string): Promise<boolean> {
  try {
    await stat(path);
    return true;
  } catch {
    return false;
  }
}

/** 存在しないか、空のディレクトリ。あるのに読めないときは「空でない」に倒す。 */
export async function isEmptyOrMissing(path: string): Promise<boolean> {
  try {
    return (await readdir(path)).length === 0;
  } catch {
    return !(await exists(path));
  }
}

/** ファイルが無いことによる誤りか（`ENOENT`）。 */
export function isMissingFile(error: unknown): boolean {
  return typeof error === "object" && error !== null && "code" in error && error.code === "ENOENT";
}
