// `refs` の印（`// ward-ignore refs: <理由>`）を効かせる部品。
//
// 印と項目の範囲を読む規則は `item-marks.ts`。
// このファイルは `refs` だけが使う、印の付いた項目の文字列を空白にする処理と、TypeScript の印を読む処理を持つ。
import {
  type MarkedItem,
  type MarkError,
  type Marks,
  isMarkBody,
  markedItems,
  parseMark,
} from "./item-marks.ts";
import { trimStartWhitespace, trimWhitespace } from "../../lib/ja-style-read.ts";
import { type Lexeme, type Range, lex, lineStarts } from "../../lib/rust-lex.ts";

/** 印を付けた項目の文字列を空白にしたソースと、その誤り、空白にした範囲。 */
export interface MarkedStrings {
  readonly text: string;
  readonly errors: readonly MarkError[];
  readonly items: readonly MarkedItem[];
  readonly stringRanges: readonly Range[];
}

/** 印を付けた項目の文字列だけを空白にする。字句と印は呼び手が持つものを渡せる。 */
export function markedStrings(
  source: string,
  lexemes: readonly Lexeme[],
  marks: Marks = markedItems(source, lexemes),
): MarkedStrings {
  if (marks.items.length === 0) {
    return { text: source, errors: [...marks.errors], items: marks.items, stringRanges: [] };
  }
  const chars = Array.from(source);
  const errors: MarkError[] = [...marks.errors];
  const stringRanges: Range[] = [];
  for (const item of marks.items) {
    let found = false;
    for (const lexeme of lexemes) {
      if (lexeme.kind === "string" && lexeme.start >= item.start && lexeme.end <= item.end) {
        blankRange(chars, lexeme.start, lexeme.end);
        stringRanges.push({ start: lexeme.start, end: lexeme.end });
        found = true;
      }
    }
    if (!found) {
      errors.push({
        line: item.line,
        message: "the mark excludes no string; remove it",
      });
    }
  }
  return { text: chars.join(""), errors, items: marks.items, stringRanges };
}

/** 印を付けた項目の文字列だけを空白にしたソースと、その誤り。 */
export function blankMarkedStrings(
  source: string,
  lexemes: readonly Lexeme[] = lex(source),
): {
  readonly text: string;
  readonly errors: readonly MarkError[];
} {
  const marked = markedStrings(source, lexemes);
  return { text: marked.text, errors: marked.errors };
}

/** 範囲を空白にする。改行は残す。 */
function blankRange(chars: string[], start: number, end: number): void {
  for (let index = start; index < end; index += 1) {
    if (chars[index] !== "\n") {
      chars[index] = " ";
    }
  }
}

// --- TypeScript の印 ---------------------------------------------------------

/** TypeScript の印（`// ward-ignore refs: <理由>` だけの行）が除く、JSDoc を飛ばした次の1行。 */
export interface TypescriptMarkItem {
  /** 印の行（1から）。 */
  readonly line: number;
  /** 除く行（1から）。 */
  readonly itemLine: number;
  readonly reason: string;
  /** 除く行の範囲（ソース全体のコードポイントの添え字）。 */
  readonly start: number;
  readonly end: number;
  /** 除く行の本文。 */
  readonly text: string;
}

/** JSDoc の始まり。 */
const JSDOC_OPEN = "/**";
/** JSDoc の終わり。 */
const JSDOC_CLOSE = "*/";

/**
 * TypeScript の印を読み、印の次の1行（JSDoc があればその後ろの最初の1行）を空白にしたソースを返す。
 *
 * TypeScript は字句に分けない。`.ts` に当てる判定はコメント・文字列・コードを区別しないで行を見るので、分ける必要が無い。
 * 印は行の全体が `// ward-ignore refs: <理由>` の行だけで、項目の終わりは読まず、JSDoc を飛ばした次の1行を丸ごと除く。
 * 印の後ろが空行・ファイルの終わり・別の印・ふつうのコメントなら誤り。
 * JSDoc が閉じないときと、閉じと同じ行にコードがあるときも誤り。
 */
export function typescriptMarks(source: string): {
  readonly text: string;
  readonly items: readonly TypescriptMarkItem[];
  readonly errors: readonly MarkError[];
} {
  const lines = source.split("\n");
  const chars = Array.from(source);
  const starts = lineStarts(chars);
  const out = [...chars];
  const items: TypescriptMarkItem[] = [];
  const errors: MarkError[] = [];
  for (let index = 0; index < lines.length; index += 1) {
    const body = markBody(lines[index] ?? "");
    if (body === undefined) {
      continue;
    }
    const reason = parseMark(body);
    if (typeof reason !== "string") {
      errors.push({ line: index + 1, message: reason.message });
      continue;
    }
    const itemIndex = skipJsDoc(lines, index + 1);
    if (typeof itemIndex !== "number") {
      errors.push({ line: index + 1, message: itemIndex.message });
      continue;
    }
    if (itemIndex >= lines.length) {
      errors.push({ line: index + 1, message: "no line after the mark; remove it" });
      continue;
    }
    const itemText = lines[itemIndex] ?? "";
    if (trimWhitespace(itemText).length === 0) {
      errors.push({ line: index + 1, message: "a blank line after the mark" });
      continue;
    }
    if (markBody(itemText) !== undefined) {
      errors.push({ line: index + 1, message: "another mark follows the mark" });
      continue;
    }
    const trimmed = trimStartWhitespace(itemText);
    if (trimmed.startsWith("//") || trimmed.startsWith("/*")) {
      errors.push({
        line: index + 1,
        message: `an ordinary comment is between the mark and its item (line ${itemIndex + 1})`,
      });
      continue;
    }
    const start = starts[itemIndex] ?? 0;
    const end = start + Array.from(itemText).length;
    blankRange(out, start, end);
    items.push({ line: index + 1, itemLine: itemIndex + 1, reason, start, end, text: itemText });
  }
  return { text: out.join(""), items, errors };
}

/** `index` の行から JSDoc を飛ばし、除く行の添え字を返す。 */
function skipJsDoc(lines: readonly string[], index: number): number | { readonly message: string } {
  let at = index;
  while (at < lines.length && trimStartWhitespace(lines[at] ?? "").startsWith(JSDOC_OPEN)) {
    let text = lines[at] ?? "";
    while (!text.includes(JSDOC_CLOSE)) {
      at += 1;
      if (at >= lines.length) {
        return { message: "the JSDoc after the mark does not close" };
      }
      text = lines[at] ?? "";
    }
    // 閉じと同じ行のコードは、除く行がどれか紛れるので受け付けない。
    const after = text.slice(text.indexOf(JSDOC_CLOSE) + JSDOC_CLOSE.length);
    if (trimWhitespace(after).length > 0) {
      return {
        message: `code follows the JSDoc close on the same line (line ${at + 1}); put it on its own line`,
      };
    }
    at += 1;
  }
  return at;
}

/** 行の全体が `// ward-ignore` の印（書き方を誤ったものも含む）なら、`//` の後ろの本文。 */
function markBody(line: string): string | undefined {
  const trimmed = trimStartWhitespace(line);
  if (!trimmed.startsWith("//") || trimmed.startsWith("///") || trimmed.startsWith("//!")) {
    return undefined;
  }
  const body = trimStartWhitespace(trimmed.slice(2));
  return isMarkBody(body) ? body : undefined;
}
