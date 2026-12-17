// ファイルの中身の読み。
import { readFile } from "node:fs/promises";
import { join } from "node:path";

import { isMissingFile } from "../../lib/fs.ts";
import { describeError } from "../../lib/json.ts";
import { type ProcessResult, runProcess } from "../../lib/process.ts";

/** ファイルのバイトをUTF-8の文字列として読む。BOMを落とし、改行をLFにそろえる。 */
export function decode(bytes: Buffer): string {
  let text = bytes.toString("utf8");
  if (text.startsWith("\uFEFF")) {
    text = text.slice(1);
  }
  return text.replaceAll("\r\n", "\n");
}

/** 作業ツリーのファイルの中身。無いファイルだけ `undefined`。ほかの理由で読めなければエラー。 */
export async function readWorktree(root: string, path: string): Promise<string | undefined> {
  try {
    return decode(await readFile(join(root, path)));
  } catch (error) {
    if (isMissingFile(error)) {
      return undefined;
    }
    throw new Error(`cannot read ${path}: ${describeError(error)}`, { cause: error });
  }
}

/** `head` の側の中身を `git cat-file --batch` 1つでまとめて読む。無いファイルは含めない。 */
export async function readAtHead(
  root: string,
  head: string,
  paths: readonly string[],
): Promise<Map<string, string>> {
  const out = new Map<string, string>();
  if (paths.length === 0) {
    return out;
  }
  const input = `${paths.map((path) => `${head}:${path}`).join("\n")}\n`;
  let result: ProcessResult;
  try {
    result = await runProcess(
      "git",
      ["-C", root, "-c", "core.quotePath=false", "cat-file", "--batch"],
      root,
      {
        input,
      },
    );
  } catch (error) {
    throw new Error(`cannot run git: ${describeError(error)}`, { cause: error });
  }
  if (result.code !== 0) {
    throw new Error(`git cat-file --batch failed: ${result.stderr.toString("utf8").trim()}`);
  }
  const bytes = result.stdout;
  let offset = 0;
  for (const path of paths) {
    const newline = bytes.indexOf(0x0a, offset);
    if (newline < 0) {
      throw new Error(`git cat-file --batch ended before ${path}`);
    }
    const header = bytes.subarray(offset, newline).toString("utf8");
    offset = newline + 1;
    if (header.endsWith(" missing")) {
      continue;
    }
    const fields = header.split(" ");
    const size = Number(fields[2] ?? "");
    if (!Number.isInteger(size) || size < 0 || offset + size > bytes.length) {
      throw new Error(
        `cannot read the git cat-file --batch output for ${path}: ${JSON.stringify(header)}`,
      );
    }
    out.set(path, decode(bytes.subarray(offset, offset + size)));
    offset += size;
    if (bytes[offset] === 0x0a) {
      offset += 1;
    }
  }
  return out;
}

/** ファイルの全部の行の番号（1から）。 */
export function lineNumbers(content: string): number[] {
  const count = content.split("\n").length;
  const numbers: number[] = [];
  for (let number = 1; number <= count; number += 1) {
    numbers.push(number);
  }
  return numbers;
}
