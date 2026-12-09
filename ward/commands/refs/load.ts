// `refs` が読むファイルの読み手と、走査の間で渡す型。
// 同じファイルは1度だけ読む。ファイルの有無は64個ずつまとめて確かめる。

import { readFile, stat } from "node:fs/promises";
import { join } from "node:path";

import { describeError } from "../../lib/json.ts";
import type { Corpus } from "./copy.ts";

/** 写しを照らす文面の集合。読めなかったものは `undefined` で、その照合を飛ばす。 */
export interface Corpora {
  /** カードの文面。 */
  readonly cards: Corpus | undefined;
  /** 用語集・キーワード・FAQの文面。 */
  readonly references: Corpus | undefined;
}

/** `(card:id)` 1つ。 */
export interface Pair {
  readonly at: string;
  readonly before: string;
  readonly id: string;
}

/** `--list` に出す1件。区分は末尾の要約と同じ語（`copy:crates/a` など）にする。 */
export interface Hit {
  /** `ファイル:行`。行を持たないファイル名の誤りもある。 */
  readonly at: string;
  /** 要約と同じ語の区分。 */
  readonly area: string;
  /** 区分の後ろに出す断片。 */
  readonly text: string;
}

// --- ファイルの読み ----------------------------------------------------------

/** ファイルの読み手。同じファイルは1度だけ読み、使い回す。 */
export class Loader {
  private readonly root: string;
  private readonly bytes = new Map<string, Promise<Buffer>>();

  constructor(root: string) {
    this.root = root;
  }

  /** 生のバイト列。 */
  read(path: string): Promise<Buffer> {
    const cached = this.bytes.get(path);
    if (cached !== undefined) {
      return cached;
    }
    const full = join(this.root, path);
    const promise = readFile(full).catch((error: unknown) => {
      throw new Error(`cannot read ${full}: ${describeError(error)}`, { cause: error });
    });
    this.bytes.set(path, promise);
    return promise;
  }

  /** UTF-8として読み、読めない部分は置き換える。BOMは行頭の判定をずらすので落とす。 */
  async code(path: string): Promise<string> {
    const bytes = await this.read(path);
    const text = new TextDecoder("utf-8", { fatal: false, ignoreBOM: true }).decode(bytes);
    return text.startsWith("\uFEFF") ? text.slice(1) : text;
  }

  /** UTF-8として読む。読めなければ `undefined`。BOMは残す。 */
  async strict(path: string): Promise<string | undefined> {
    const bytes = await this.read(path);
    try {
      return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes);
    } catch {
      return undefined;
    }
  }
}

/** `paths` のうち、実在するファイルの並び。消してまだステージしていないファイルは読めないので除く。 */
export async function existingFiles(
  root: string,
  paths: readonly string[],
): Promise<readonly string[]> {
  const exists = await mapLimit(paths, 64, async (path) => {
    try {
      const found = await stat(join(root, path));
      return found.isFile();
    } catch {
      return false;
    }
  });
  const files: string[] = [];
  for (let index = 0; index < paths.length; index += 1) {
    if (exists[index] === true) {
      files.push(paths[index] ?? "");
    }
  }
  return files;
}

/** `items` を `limit` 個ずつ `fn` に通す。 */
export async function mapLimit<T, R>(
  items: readonly T[],
  limit: number,
  fn: (item: T, index: number) => Promise<R>,
): Promise<R[]> {
  const out: R[] = [];
  for (let start = 0; start < items.length; start += limit) {
    const chunk = items.slice(start, start + limit);
    const values = await Promise.all(
      chunk.map(async (item, offset) => await fn(item, start + offset)),
    );
    out.push(...values);
  }
  return out;
}
