// `refs` が読むファイルの読み手と、走査の間で渡す型。
// ファイルの読み込みはパスごとに一度だけ。ファイルの有無は64個ずつまとめて確かめる。

import { stat } from "node:fs/promises";
import { join } from "node:path";

import { FileView } from "./file-view.ts";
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

/** パスごとにファイルのビューを共有する。 */
export class Loader {
  private readonly root: string;
  private readonly views = new Map<string, FileView>();

  constructor(root: string) {
    this.root = root;
  }

  /** `path` のビュー。 */
  view(path: string): FileView {
    let view = this.views.get(path);
    if (view === undefined) {
      view = new FileView(this.root, path);
      this.views.set(path, view);
    }
    return view;
  }

  /** 生のバイト列。 */
  read(path: string): Promise<Buffer> {
    return this.view(path).read();
  }

  /** UTF-8として読み、読めない部分は置き換える。BOMは行頭の判定をずらすので落とす。 */
  code(path: string): Promise<string> {
    return this.view(path).codeText();
  }

  /** UTF-8として読む。読めなければ `undefined`。BOMは残す。 */
  strict(path: string): Promise<string | undefined> {
    return this.view(path).strictText();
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
