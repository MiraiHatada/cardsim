// 差分の起点と、足された・変わった行を持つファイルの読み。
import { trimWhitespace } from "../../lib/ja-style-read.ts";

import { gitTry } from "./git.ts";
import { isAsciiDigit } from "./chars.ts";
import { inScope } from "./path.ts";
import { decode } from "./read.ts";

/** 足された・変わった行を持つファイル。`lines` は `head` の側の行番号（1から）。 */
export interface ChangedFile {
  readonly path: string;
  /** 足された・変わった行の行番号（1から）。差分の順を保つ。 */
  readonly lines: number[];
}

/** 差分の起点。`base` と `head`（無ければ `HEAD`）の分岐点。決まらなければ `base` をそのまま使う。 */
export async function diffBase(
  root: string,
  base: string,
  head: string | undefined,
): Promise<string> {
  const result = await gitTry(root, ["merge-base", base, head ?? "HEAD"]);
  if (result === undefined) {
    return base;
  }
  return forkPoint(base, result.code, decode(result.stdout));
}

/** `git merge-base` の終了コードと標準出力から、差分の起点を選ぶ。決まらなければ `base`。 */
export function forkPoint(base: string, code: number, stdout: string): string {
  const point = trimWhitespace(stdout);
  return code === 0 && point !== "" ? point : base;
}

/** `git diff --unified=0` の出力から、足された・変わった行を持つファイルとその行番号を読む。 */
export function parseChangedLines(text: string): ChangedFile[] {
  const result: ChangedFile[] = [];
  let current: number | undefined = undefined;
  let number = 0;
  let inHunk = false;
  for (const line of text.split("\n")) {
    if (inHunk) {
      if (line.startsWith("+")) {
        if (current !== undefined) {
          const file = result[current];
          if (file !== undefined) {
            file.lines.push(number);
          }
        }
        number += 1;
        continue;
      }
      if (line.startsWith("-") || line.startsWith("\\")) {
        continue;
      }
      inHunk = false;
    }
    if (line.startsWith("diff --git ")) {
      current = undefined;
    } else if (line.startsWith("+++ ")) {
      // 空白を含むパスは、git が後ろにタブを付ける。
      const target = line.slice(4).replace(/\t$/u, "");
      if (target.startsWith("b/")) {
        result.push({ path: target.slice(2), lines: [] });
        current = result.length - 1;
      } else {
        current = undefined;
      }
    } else if (line.startsWith("@@ ")) {
      const start = hunkStart(line);
      if (start === undefined) {
        inHunk = false;
      } else {
        number = start;
        inHunk = true;
      }
    }
  }
  return result.filter((file) => file.lines.length > 0);
}

/** `@@ -a,b +c,d @@` の `c`。 */
function hunkStart(line: string): number | undefined {
  if (!line.startsWith("@@ -")) {
    return undefined;
  }
  const rest = line.slice(4);
  const plus = rest.indexOf(" +");
  if (plus < 0) {
    return undefined;
  }
  let end = plus + 2;
  while (end < rest.length && isAsciiDigit(rest[end] ?? "")) {
    end += 1;
  }
  const digits = rest.slice(plus + 2, end);
  if (digits === "") {
    return undefined;
  }
  return Number(digits);
}

/** 追跡していないファイルのうち、差分に無くて検査の対象になるもの。`head` を渡したときは空。 */
export function newFiles(
  files: readonly ChangedFile[],
  untracked: readonly string[],
  head: string | undefined,
): string[] {
  if (head !== undefined) {
    return [];
  }
  const seen = new Set(files.map((file) => file.path));
  return untracked.filter((path) => path !== "" && inScope(path) && !seen.has(path));
}
