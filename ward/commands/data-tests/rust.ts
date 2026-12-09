// Rust の字句と構文（識別子・関数の本体・波括弧・UTF-16の位置）。
import { trimWhitespace } from "../../lib/ja-style-read.ts";
import { describeError } from "../../lib/json.ts";
import { type Lexeme, lex, partitionPoint } from "../../lib/rust-lex.ts";

/** 識別子の文字（Rust の `char::is_alphanumeric` と `_`）。 */
const IDENTIFIER_CHARS = "\\p{Alphabetic}\\p{N}_";

/** 作った正規表現の置き場。フラグと名前が同じなら使い回す。 */
const IDENTIFIER_PATTERNS = new Map<string, RegExp>();

/** 識別子として独立した `name` に適合する正規表現。 */
function identifierPattern(name: string, flags: string): RegExp {
  const key = `${flags}:${name}`;
  const cached = IDENTIFIER_PATTERNS.get(key);
  if (cached !== undefined) {
    return cached;
  }
  const pattern = new RegExp(
    `(?<![${IDENTIFIER_CHARS}])${RegExp.escape(name)}(?![${IDENTIFIER_CHARS}])`,
    flags,
  );
  IDENTIFIER_PATTERNS.set(key, pattern);
  return pattern;
}

/** `fn` と、その直後の名前。 */
const FN_DECLARATION =
  /(?<![\p{Alphabetic}\p{N}_])fn(?![\p{Alphabetic}\p{N}_])\s+(?<name>[\p{Alphabetic}\p{N}_]+)/gu;
/** 行の中で `fn` を探す。 */
const FN_TOKEN = /(?<![\p{Alphabetic}\p{N}_])fn(?![\p{Alphabetic}\p{N}_])/u;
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

/**
 * `text` の `[start, end)` の中で、識別子として独立した `name` の最初の位置。
 *
 * 前後の文字は後読み・先読みで見る。位置は `text` 全体のUTF-16の添え字。
 */
export function findIdentifier(
  text: string,
  start: number,
  end: number,
  name: string,
): number | undefined {
  const pattern = identifierPattern(name, "gu");
  pattern.lastIndex = start;
  const found = pattern.exec(text);
  if (found === null || found.index + found[0].length > end) {
    return undefined;
  }
  return found.index;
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

/** `text` の中に、識別子として独立した `name` があるか。 */
export function hasIdentifier(text: string, name: string): boolean {
  return identifierPattern(name, "u").test(text);
}

/** ソースを字句に分ける。失敗はファイル名つきのエラー。 */
export function lexSource(file: string, source: string): readonly Lexeme[] {
  try {
    return lex(source);
  } catch (error) {
    throw new Error(`${file}: ${describeError(error)}`, { cause: error });
  }
}

/** コードポイントの添え字をUTF-16の添え字に直す。 */
export function asUtf16(lexemes: readonly Lexeme[], source: string): readonly Lexeme[] {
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

/** `#[ignore]` の付いたテストの本体の範囲（UTF-16の添え字）。 */
export function ignoredRanges(code: string): readonly (readonly [number, number])[] {
  const starts = lineStartsUtf16(code);
  const ranges: [number, number][] = [];
  let pending = false;
  for (let line = 0; line < starts.length; line += 1) {
    const start = starts[line] ?? 0;
    const end = starts[line + 1] ?? code.length;
    const text = code.slice(start, end);
    const trimmed = trimWhitespace(text);
    if (trimmed.startsWith("#[")) {
      if (trimmed.includes("ignore")) {
        pending = true;
      }
      continue;
    }
    if (!pending) {
      continue;
    }
    const found = FN_TOKEN.exec(text);
    if (found === null) {
      continue;
    }
    const open = code.indexOf("{", start + found.index + found[0].length);
    if (open < 0) {
      continue;
    }
    const close = matchingBrace(code, open);
    if (close === undefined) {
      continue;
    }
    ranges.push([start + found.index, close + 1]);
    pending = false;
  }
  return ranges;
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
