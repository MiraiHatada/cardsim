// `pnpm ward eol`：追跡する文字のファイルの末尾の改行と制御文字を検査する。
//
// 対象は `git ls-files -z` の追跡するファイル。空のファイルと、NULのバイトを含むファイル（画像・`.bin` など）は見ない。
// 末尾が `\n` でないファイルと、許されない制御文字の位置を1件ずつ出す。C1制御文字は検査しない。桁はバイトで数える。
import { readFile } from "node:fs/promises";
import { join } from "node:path";

import { describeError } from "../lib/json.ts";
import { runProcess } from "../lib/process.ts";

/** 追跡するファイルの検査の結果。 */
export interface Report {
  /** 末尾が改行でないファイル。 */
  readonly missingNewline: readonly string[];
  /** 見つけた制御文字。 */
  readonly controlChars: readonly ControlChar[];
}

/** 制御文字1つ。行と桁は1から数え、桁はバイトで数える。 */
export interface ControlChar {
  readonly file: string;
  readonly line: number;
  readonly column: number;
  readonly byte: number;
}

/** パスと中身の組。 */
export interface TextFile {
  readonly path: string;
  readonly bytes: Buffer;
}

/** `git ls-files -z` の出力から、追跡するファイルの並びを読む。非ASCIIのパスもそのまま来る。 */
export function nulSeparated(output: string): readonly string[] {
  return output.split("\0").filter((path) => path.length > 0);
}

/** ファイル（パスと中身の組）の末尾の改行と許されない制御文字を検査する。 */
export function check(files: readonly TextFile[]): Report {
  const missingNewline: string[] = [];
  const controlChars: ControlChar[] = [];
  for (const { path, bytes } of files) {
    if (bytes.length === 0 || bytes.includes(0)) {
      continue;
    }
    if (bytes.at(-1) !== 0x0a) {
      missingNewline.push(path);
    }
    scanControlChars(path, bytes, controlChars);
  }
  return { missingNewline, controlChars };
}

/** `bytes` の制御文字を `found` に足す。行は0x0Aで区切り、桁はバイトで数える。 */
function scanControlChars(file: string, bytes: Buffer, found: ControlChar[]): void {
  let line = 1;
  let column = 0;
  for (let index = 0; index < bytes.length; index += 1) {
    const byte = bytes[index] ?? 0;
    column += 1;
    if (byte === 0x0a) {
      line += 1;
      column = 0;
      continue;
    }
    if (isControl(byte, bytes.at(index + 1))) {
      found.push({ file, line, column, byte });
    }
  }
}

/** 落とす制御文字か。タブと改行は許し、CRは直後が改行のときだけ許す。 */
function isControl(byte: number, next: number | undefined): boolean {
  switch (byte) {
    case 0x09:
    case 0x0a:
      return false;
    case 0x0d:
      return next !== 0x0a;
    default:
      return (
        (byte >= 0x01 && byte <= 0x08) ||
        byte === 0x0b ||
        byte === 0x0c ||
        (byte >= 0x0e && byte <= 0x1f) ||
        byte === 0x7f
      );
  }
}

/** 報告を書き、終了コードを返す。違反があれば1。 */
export function writeReport(report: Report): { readonly code: number; readonly text: string } {
  const lines: string[] = [];
  for (const file of report.missingNewline) {
    lines.push(`${file}: no newline at the end of the file`);
  }
  for (const control of report.controlChars) {
    const hex = control.byte.toString(16).toUpperCase().padStart(4, "0");
    lines.push(`${control.file}:${control.line}:${control.column}: control character U+${hex}`);
  }
  if (report.missingNewline.length === 0 && report.controlChars.length === 0) {
    lines.push(
      "every tracked text file ends with a newline and contains no disallowed control characters",
    );
    return { code: 0, text: lines.join("\n") };
  }
  if (report.missingNewline.length > 0) {
    lines.push(
      `${report.missingNewline.length} file(s) do not end with a newline; add a newline at the end of each file`,
    );
  }
  if (report.controlChars.length > 0) {
    lines.push(
      `${report.controlChars.length} disallowed control character(s) in tracked text files; remove them`,
    );
  }
  return { code: 1, text: lines.join("\n") };
}

/** 追跡するファイルの中身を読む。消してまだステージしていないファイルは読めないので除く。 */
export async function readFiles(
  root: string,
  paths: readonly string[],
): Promise<readonly TextFile[]> {
  const files: TextFile[] = [];
  for (const path of paths) {
    try {
      files.push({ path, bytes: await readFile(join(root, path)) });
    } catch (error) {
      if (!isNotFound(error)) {
        throw new Error(`cannot read ${join(root, path)}: ${describeError(error)}`, {
          cause: error,
        });
      }
    }
  }
  return files;
}

/** ファイルが無いだけの誤りか（消してまだステージしていないだけ）。 */
function isNotFound(error: unknown): boolean {
  return typeof error === "object" && error !== null && "code" in error && error.code === "ENOENT";
}

/** 追跡するファイルの末尾の改行と制御文字を検査する。違反があれば1。 */
export async function run(root: string): Promise<number> {
  let tracked: string;
  try {
    const output = await runProcess(
      "git",
      ["-C", root, "-c", "core.quotePath=false", "ls-files", "-z"],
      root,
    );
    if (output.code !== 0) {
      console.error(`git ls-files -z failed: ${output.stderr.toString("utf8").trim()}`);
      return 1;
    }
    tracked = output.stdout.toString("utf8");
  } catch (error) {
    console.error(`cannot run git: ${describeError(error)}`);
    return 1;
  }
  try {
    const files = await readFiles(root, nulSeparated(tracked));
    const report = writeReport(check(files));
    console.log(report.text);
    return report.code;
  } catch (error) {
    console.error(describeError(error));
    return 1;
  }
}
