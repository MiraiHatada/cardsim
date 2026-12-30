// Rust の字句と構文（識別子・関数の本体・波括弧・UTF-16の位置）。
import { describeError } from "../../lib/json.ts";
import { type Lexeme, lex, partitionPoint } from "../../lib/rust-lex.ts";

/** 識別子の文字（Rust の `char::is_alphanumeric` と `_`）。 */
const IDENTIFIER_CHARS = "\\p{Alphabetic}\\p{N}_";

/** 識別子の文字1つ。ASCII以外の判定に使う。 */
const IDENTIFIER_CHAR = new RegExp(`^[${IDENTIFIER_CHARS}]$`, "u");

/** `fn` と、その直後の名前。 */
const FN_DECLARATION =
  /(?<![\p{Alphabetic}\p{N}_])fn(?![\p{Alphabetic}\p{N}_])\s+(?<name>[\p{Alphabetic}\p{N}_]+)/gu;
/** 波括弧。 */
const BRACES = /[{}]/gu;

/** 先頭の識別子（文字は Rust の `char::is_alphanumeric` と `_`）。 */
export const IDENTIFIER_START = new RegExp(`^[${IDENTIFIER_CHARS}]+`, "u");

/** `index` の `{` が `mod`・`impl`・`trait` のものか（関数の中の `const` を除くため）。 */
export function blockIsModule(lexemes: readonly Lexeme[], index: number): boolean {
  let at = index;
  while (at > 0) {
    at -= 1;
    const lexeme = lexemes[at];
    if (lexeme === undefined || lexeme.kind !== "code") {
      continue;
    }
    switch (lexeme.text) {
      case ";":
      case "{":
      case "}":
        return false;
      case "mod":
      case "impl":
      case "trait":
        return true;
      case "fn":
      case "struct":
      case "enum":
      case "union":
        return false;
      default:
        break;
    }
  }
  return false;
}

/** `index` の位置の文字が識別子の文字か。 */
function isIdentifierCharAt(text: string, index: number): boolean {
  if (index < 0 || index >= text.length) {
    return false;
  }
  const code = text.charCodeAt(index);
  if (code < 0x80) {
    return (
      (code >= 0x30 && code <= 0x39) ||
      (code >= 0x41 && code <= 0x5a) ||
      (code >= 0x61 && code <= 0x7a) ||
      code === 0x5f
    );
  }
  const point = text.codePointAt(index) ?? 0;
  return IDENTIFIER_CHAR.test(String.fromCodePoint(point));
}

/** `index` の直前の文字が識別子の文字か。直前がサロゲートペアならUTF-16の符号単位で2つ戻る。 */
function isIdentifierBefore(text: string, index: number): boolean {
  if (index <= 0) {
    return false;
  }
  let at = index - 1;
  const code = text.charCodeAt(at);
  if (code >= 0xdc00 && code <= 0xdfff && at > 0) {
    const high = text.charCodeAt(at - 1);
    if (high >= 0xd800 && high <= 0xdbff) {
      at -= 1;
    }
  }
  return isIdentifierCharAt(text, at);
}

/**
 * `text` の `[start, end)` の中で、識別子として独立した `name` の最初の位置。
 *
 * 前後に識別子の文字が続く場合は除く。位置は `text` 全体のUTF-16の添え字。
 */
export function findIdentifier(
  text: string,
  start: number,
  end: number,
  name: string,
): number | undefined {
  let from = start;
  for (;;) {
    const found = text.indexOf(name, from);
    if (found < 0 || found + name.length > end) {
      return undefined;
    }
    if (!isIdentifierBefore(text, found) && !isIdentifierCharAt(text, found + name.length)) {
      return found;
    }
    from = found + 1;
  }
}

/** ファイルの中の `fn` の名前と本体の範囲（UTF-16の添え字）。 */
interface FunctionRange {
  readonly name: string;
  readonly start: number;
  readonly end: number;
}

/**
 * コードの `fn <名前>` を探し、本体の範囲を返す。
 *
 * 見つけた関数の本体は飛ばす。関数の中の `fn` は、外側の関数の本体として走査される。
 */
export function functions(code: string): readonly FunctionRange[] {
  const out: FunctionRange[] = [];
  FN_DECLARATION.lastIndex = 0;
  for (;;) {
    const found = FN_DECLARATION.exec(code);
    if (found === null) {
      return out;
    }
    const name = found.groups?.["name"];
    const open = code.indexOf("{", found.index + found[0].length);
    if (name === undefined || open < 0) {
      continue;
    }
    const close = matchingBrace(code, open);
    if (close === undefined) {
      continue;
    }
    out.push({ name, start: open + 1, end: close });
    FN_DECLARATION.lastIndex = close + 1;
  }
}

/** `open` の `{` に対応する `}` の位置。 */
function matchingBrace(text: string, open: number): number | undefined {
  let depth = 0;
  BRACES.lastIndex = open;
  for (;;) {
    const found = BRACES.exec(text);
    if (found === null) {
      return undefined;
    }
    if (found[0] === "{") {
      depth += 1;
    } else {
      depth -= 1;
      if (depth === 0) {
        return found.index;
      }
    }
  }
}

/** ソースを字句に分ける。失敗はファイル名つきのエラー。 */
export function lexSource(file: string, source: string): readonly Lexeme[] {
  try {
    return lex(source);
  } catch (error) {
    throw new Error(`${file}: ${describeError(error)}`, { cause: error });
  }
}

/** コードポイントの添え字をUTF-16の添え字に直す。
 *
 * サロゲートペアは `u` 付きの `[\uD800-\uDFFF]` に一致しないため、`u` なしで符号単位を見る。
 */
export function asUtf16(lexemes: readonly Lexeme[], source: string): readonly Lexeme[] {
  if (!/[\uD800-\uDFFF]/.test(source)) {
    return lexemes;
  }
  const offsets = [0];
  let unit = 0;
  for (const c of source) {
    unit += c.length;
    offsets.push(unit);
  }
  return lexemes.map((lexeme) => ({
    ...lexeme,
    start: offsets[lexeme.start] ?? 0,
    end: offsets[lexeme.end] ?? 0,
  }));
}

/** Rust のソースをファイルごとに一度だけ字句に分け、各検査で結果を共有する。 */
export class ParsedRust {
  readonly file: string;
  readonly source: string;
  readonly lexemes: readonly Lexeme[];
  readonly starts: readonly number[];
  private measuredValue: string | undefined;
  private codeValue: string | undefined;

  constructor(file: string, source: string) {
    this.file = file;
    this.source = source;
    this.lexemes = asUtf16(lexSource(file, source), source);
    this.starts = lineStartsUtf16(source);
  }

  /** コメントと、文字列の接頭辞（`r`・`#`・`b` など）と末尾の `#` を空白にしたソース。 */
  get measured(): string {
    this.measuredValue ??= measuredSource(this.source, this.lexemes);
    return this.measuredValue;
  }

  /** コメントと文字列を空白にしたコード。波括弧の対応を数えるため。 */
  get code(): string {
    this.codeValue ??= codeOnly(this.source, this.lexemes);
    return this.codeValue;
  }
}

/** `source` を字句に分ける。`measured` と `code` は最初の参照時に作る。 */
export function parseRust(file: string, source: string): ParsedRust {
  return new ParsedRust(file, source);
}

/** コメントと文字列を空白にしたコード。波括弧の対応を数えるため。 */
export function codeOnly(source: string, lexemes: readonly Lexeme[]): string {
  return blankRanges(
    source,
    lexemes.filter((lexeme) => lexeme.kind !== "code").map((lexeme) => [lexeme.start, lexeme.end]),
  );
}

/** コメントと、文字列の接頭辞（`r`・`#`・`b` など）と末尾の `#` を空白にしたソース。
 *
 * 文字の位置と行は元のソースと同じ。文字列の中身はそのまま残す。
 */
export function measuredSource(source: string, lexemes: readonly Lexeme[]): string {
  const ranges: [number, number][] = [];
  for (const lexeme of lexemes) {
    if (lexeme.kind === "comment") {
      ranges.push([lexeme.start, lexeme.end]);
    } else if (lexeme.kind === "string") {
      const text = source.slice(lexeme.start, lexeme.end);
      const first = text.indexOf('"');
      const last = text.lastIndexOf('"');
      if (first >= 0 && last >= 0) {
        if (first > 0) {
          ranges.push([lexeme.start, lexeme.start + first]);
        }
        if (last + 1 < text.length) {
          ranges.push([lexeme.start + last + 1, lexeme.end]);
        }
      }
    }
  }
  return blankRanges(source, ranges);
}

/** `ranges` を空白にする。改行は残し、UTF-16の長さは変えない。
 *
 * サロゲートペア（絵文字など）を空白1つにすると、後の字句の位置がずれて末尾の字句を取りこぼす。1文字はUTF-16で同じ長さの空白にする。
 */
function blankRanges(source: string, ranges: readonly (readonly [number, number])[]): string {
  const sorted = ranges.toSorted((a, b) => a[0] - b[0]);
  let out = "";
  let at = 0;
  for (const [start, end] of sorted) {
    if (start > at) {
      out += source.slice(at, start);
    }
    out += source.slice(start, end).replace(/[^\n]/gu, (c) => " ".repeat(c.length));
    at = end;
  }
  return out + source.slice(at);
}

/** 行の先頭の位置（UTF-16の添え字）。 */
export function lineStartsUtf16(text: string): readonly number[] {
  const starts = [0];
  let at = text.indexOf("\n");
  while (at >= 0) {
    starts.push(at + 1);
    at = text.indexOf("\n", at + 1);
  }
  return starts;
}

/** `index` の行（1から）。 */
export function lineAt(starts: readonly number[], index: number): number {
  return partitionPoint(starts, (start) => start <= index);
}
