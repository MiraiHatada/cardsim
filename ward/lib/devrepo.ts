// `.devrepo`：開発のリポジトリの目印と、開発でだけ参照する情報。
//
// ここでは形だけを読む。節の中の「種類<TAB>値」の意味は、その節を使うコマンドが決める。
// 節の名前はこのファイルの一覧が持ち、知らない節・同じ節の二度目・見出しの前の行・タブの無い行は誤りにする。節を足すときは一覧に1行足す。
//
// 目印が無いときは「無い」を型で返し、節の中身の代わりに値を作らない。使う側はその情報を使う処理を何もせずに終える（誤りにしない）。
import { readFile } from "node:fs/promises";
import { join } from "node:path";

import { isMissingFile } from "./fs.ts";
import { describeError } from "./json.ts";
import { linesOf } from "./text.ts";

/** 開発のリポジトリの目印のファイル。書き出しが落とすので、公開版には無い。 */
export const DEVELOPMENT_MARK = ".devrepo";

/** 知っている節の名前。節を足すときは、この一覧に1行足す。 */
const SECTION_NAMES: readonly string[] = ["check", "items", "processors", "refs"];

/** 節の中の1行。 */
export interface Entry {
  /** 種類。 */
  readonly kind: string;
  /** 値。前後の空白もそのまま持つ。 */
  readonly value: string;
  /** 行の番号（1から）。 */
  readonly line: number;
}

/** 節の名前 → 行の並び。 */
export type Sections = ReadonlyMap<string, readonly Entry[]>;

/** チェックアウトの形。 */
export type RepoShape = "development" | "public";

/** 目印と節。目印が無ければ節を持たない。 */
export type DevRepo =
  | { readonly shape: "public"; readonly sections: undefined }
  | { readonly shape: "development"; readonly sections: Sections };

/** 目印のファイルを読み、節に分ける。目印が無ければ `shape` は `public`。 */
export async function readDevRepo(root: string): Promise<DevRepo> {
  let text: string;
  try {
    text = await readFile(join(root, DEVELOPMENT_MARK), "utf8");
  } catch (error) {
    if (isMissingFile(error)) {
      return { shape: "public", sections: undefined };
    }
    throw new Error(`cannot read ${DEVELOPMENT_MARK}: ${describeError(error)}`, { cause: error });
  }
  return { shape: "development", sections: parseDevRepo(text) };
}

/**
 * 本文を節に分ける。
 *
 * `#` で始まる行は注、空行は飛ばす。節の見出しは `[名前]` の1行で、名前は英小文字・数字・`-`・`.`。
 * 節の中の行は「種類<TAB>値」で、値は前後の空白を落とさない。形の誤りは行の番号を添えて落とす。
 */
export function parseDevRepo(text: string): Sections {
  const sections = new Map<string, Entry[]>();
  let current: string | undefined;
  const lines = linesOf(text);
  for (let index = 0; index < lines.length; index += 1) {
    const line = lines[index] ?? "";
    const number = index + 1;
    if (line.length === 0 || line.startsWith("#")) {
      continue;
    }
    const header = /^\[([a-z0-9.-]+)\]$/u.exec(line);
    if (header !== null) {
      const name = header[1];
      if (name === undefined) {
        continue;
      }
      if (!SECTION_NAMES.includes(name)) {
        throw new Error(`${DEVELOPMENT_MARK}:${number}: unknown section: [${name}]`);
      }
      if (sections.has(name)) {
        throw new Error(`${DEVELOPMENT_MARK}:${number}: the section [${name}] is written twice`);
      }
      sections.set(name, []);
      current = name;
      continue;
    }
    if (current === undefined) {
      throw new Error(`${DEVELOPMENT_MARK}:${number}: a line before the first section header`);
    }
    const tab = line.indexOf("\t");
    if (tab < 0) {
      throw new Error(`${DEVELOPMENT_MARK}:${number}: write a kind and a value separated by a tab`);
    }
    const entries = sections.get(current);
    if (entries === undefined) {
      throw new Error(`${DEVELOPMENT_MARK}:${number}: the section [${current}] is not open`);
    }
    entries.push({ kind: line.slice(0, tab), value: line.slice(tab + 1), line: number });
  }
  return sections;
}

/** 本文の1行。 */
export interface Line {
  /** 行の中身。 */
  readonly text: string;
  /** 行の番号（1から）。 */
  readonly line: number;
}

/**
 * 本文を、注（`#` で始まる行）と空行を除いた行に分ける。行番号は元の本文のもの。
 *
 * 節の中の「種類<TAB>値」の意味は読まない。注だけの直しと値の直しを見分ける側が使う。
 */
export function devrepoLines(text: string): readonly Line[] {
  const lines = linesOf(text);
  const out: Line[] = [];
  for (let index = 0; index < lines.length; index += 1) {
    const line = lines[index] ?? "";
    if (line.length === 0 || line.startsWith("#")) {
      continue;
    }
    out.push({ text: line, line: index + 1 });
  }
  return out;
}
