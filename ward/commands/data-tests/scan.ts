// データを読む箇所の走査。
import type { Lexeme } from "../../lib/rust-lex.ts";

import { CAPTURED_FUNCTIONS, FETCHED_FUNCTIONS, type DataConstant } from "./constants.ts";
import { stringBody } from "./python.ts";
import {
  asUtf16,
  codeOnly,
  findIdentifier,
  hasIdentifier,
  ignoredRanges,
  lexSource,
  lineAt,
  lineStartsUtf16,
  measuredSource,
} from "./rust.ts";

/** `data_dirs()` から引く取得の場所の名前。`data_dirs` 自体は取得と撮影のどちらでもないので、引いた先の名前で分ける。 */
const FETCHED_PLACES: readonly string[] = [
  "cards_json",
  "catalog_dir",
  "details",
  "dev_gamewith",
  "dev_svlabo",
  "dev_svmagazine",
  "dev_wayback",
  "eye_board",
  "eye_board_all",
  "eye_index",
  "faq",
  "fetched",
  "glossary",
  "history",
  "images",
  "keywords",
];

/** `data_dirs()` から引く撮影の場所の名前。 */
const CAPTURED_PLACES: readonly string[] = [
  "dev_eye_cases",
  "dev_eye_frames",
  "dev_eye_samples",
  "eye_captures",
  "eye_sessions",
  "eye_snaps",
];

/** データを読む箇所の走査結果。 */
export class DataScan {
  fetched = false;
  captured = false;
  /** 最初に見つけた行。 */
  line: number | undefined = undefined;

  any(): boolean {
    return this.fetched || this.captured;
  }

  merge(other: DataScan): void {
    this.fetched = this.fetched || other.fetched;
    this.captured = this.captured || other.captured;
    if (other.line !== undefined) {
      this.line = Math.min(this.line ?? other.line, other.line);
    }
  }

  mark(fetched: boolean, line: number): void {
    this.fetched = this.fetched || fetched;
    this.captured = this.captured || !fetched;
    this.line = Math.min(this.line ?? line, line);
  }

  /** 別の走査の結果を、使った行 `line` で合わせる。定数のように宣言と使用で行が違うときに使う。 */
  mergeAt(other: DataScan, line: number): void {
    this.fetched = this.fetched || other.fetched;
    this.captured = this.captured || other.captured;
    if (other.any()) {
      this.line = Math.min(this.line ?? line, line);
    }
  }
}

/** `start` から後ろを走査する。`skipIgnored` なら `#[ignore]` のテストを除く。 */
export function scanSource(
  file: string,
  source: string,
  start: number,
  skipIgnored: boolean,
  constants: readonly DataConstant[],
): DataScan {
  const lexemes = asUtf16(lexSource(file, source), source);
  const measured = measuredSource(source, lexemes);
  const code = codeOnly(source, lexemes);
  const starts = lineStartsUtf16(code);
  const ignored = skipIgnored ? ignoredRanges(code) : [];
  const scan = scanRange(measured, lexemes, start, code.length, ignored);
  // ほかのファイルの定数を使うテストも、データを読む。
  for (const constant of constants) {
    const at = findIdentifier(code, start, code.length, constant.name);
    if (at !== undefined) {
      scan.mergeAt(constant.scan, lineAt(starts, at));
    }
  }
  return scan;
}

/** 字句と、分けて組み立てたパスの両方を走査する。 */
export function scanRange(
  measured: string,
  lexemes: readonly Lexeme[],
  start: number,
  end: number,
  ignored: readonly (readonly [number, number])[],
): DataScan {
  const starts = lineStartsUtf16(measured);
  const scan = scanLexemes(lexemes, start, end, ignored);
  const split = splitPath(measured, starts, start, end, ignored);
  if (split !== undefined) {
    scan.mark(split.fetched, split.line);
  }
  scanDataDirsPlaces(measured, starts, start, end, ignored, scan);
  return scan;
}

/** 位置 `at` が `#[ignore]` のテストの中か。 */
function isIgnored(ignored: readonly (readonly [number, number])[], at: number): boolean {
  return ignored.some(([first, last]) => at >= first && at < last);
}

/** `data_dirs().eye_sessions()` のように、`DataDirs` のAPIから引いた名前で取得と撮影を分ける。
 *
 * 関数の名前（`data_dirs`）だけでは、撮影を読むテストに `fetched_` を付けても通ってしまう。
 */
function scanDataDirsPlaces(
  measured: string,
  starts: readonly number[],
  start: number,
  end: number,
  ignored: readonly (readonly [number, number])[],
  scan: DataScan,
): void {
  const text = measured.slice(start, end);
  for (const found of text.matchAll(DATA_DIRS_CALLS)) {
    const at = start + found.index;
    if (isIgnored(ignored, at)) {
      continue;
    }
    const method = found.groups?.["method"];
    if (method === undefined) {
      continue;
    }
    const fetched = FETCHED_PLACES.includes(method);
    const captured = CAPTURED_PLACES.includes(method);
    if (fetched || captured) {
      scan.mark(fetched, lineAt(starts, at));
    }
  }
}

/** `data_dirs()` の後ろの `.name`。 */
const DATA_DIRS_CALLS = /data_dirs\s*\(\s*\)\s*\.\s*(?<method>[A-Za-z_][A-Za-z0-9_]*)/gu;

/** `Path::new("data").join("fetched")` のように分けて組み立てたデータのパス。
 *
 * 完成した `"data/fetched"` だけを見ると、この形を見逃す。
 * コメントは空白にし、raw 文字列の接頭辞を落とした `measured` の上で見る（文字の位置は元のソースと同じ）。
 */
export function splitPath(
  measured: string,
  starts: readonly number[],
  start: number,
  end: number,
  ignored: readonly (readonly [number, number])[],
): { readonly fetched: boolean; readonly line: number } | undefined {
  const text = measured.slice(start, end);
  let at: number | undefined;
  for (const found of text.matchAll(SPLIT_DATA)) {
    const position = start + found.index;
    if (!isIgnored(ignored, position)) {
      at = position;
      break;
    }
  }
  if (at === undefined) {
    return undefined;
  }
  const fetched = SPLIT_FETCHED.test(text);
  const captured = SPLIT_CAPTURED.test(text);
  if (!fetched && !captured) {
    return undefined;
  }
  return { fetched, line: lineAt(starts, at) };
}

const SPLIT_DATA = /(?:Path::new|PathBuf::from|\.join|\.push)\s*\(\s*"data"\s*\)/gu;
const SPLIT_FETCHED = /(?:Path::new|PathBuf::from|\.join|\.push)\s*\(\s*"fetched(?:\/|")/u;
const SPLIT_CAPTURED = /(?:Path::new|PathBuf::from|\.join|\.push)\s*\(\s*"(?:user|dev)(?:\/|")/u;

/** 字句の範囲を走査する。 */
export function scanLexemes(
  lexemes: readonly Lexeme[],
  start: number,
  end: number,
  ignored: readonly (readonly [number, number])[],
): DataScan {
  const scan = new DataScan();
  for (const lexeme of lexemes) {
    if (lexeme.start < start || lexeme.end > end) {
      continue;
    }
    if (isIgnored(ignored, lexeme.start)) {
      continue;
    }
    if (lexeme.kind === "code") {
      for (const name of FETCHED_FUNCTIONS) {
        if (hasIdentifier(lexeme.text, name)) {
          scan.mark(true, lexeme.line);
        }
      }
      for (const name of CAPTURED_FUNCTIONS) {
        if (hasIdentifier(lexeme.text, name)) {
          scan.mark(false, lexeme.line);
        }
      }
    } else if (lexeme.kind === "string") {
      const body = stringBody(lexeme.text);
      if (body !== undefined) {
        if (body.includes("data/fetched")) {
          scan.mark(true, lexeme.line);
        }
        if (body.includes("data/dev/eye") || body.includes("data/user/eye")) {
          scan.mark(false, lexeme.line);
        }
      }
    }
  }
  return scan;
}
