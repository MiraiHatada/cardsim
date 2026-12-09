// 幅の決まりに反したコメントの行を、文の切れ目で改行する。
import { charsOf, isSpaceOrTab, type Prose } from "../../lib/ja-style-read.ts";
import { displayWidth } from "../../lib/width.ts";

import { isMarkdown, isPython } from "./path.ts";
import { copyBody, proseByLine } from "./prose.ts";
import { sentenceBreakPositions, widthFinding } from "./width.ts";

/** 幅の直しの結果。 */
export interface WidthFix {
  /** 直したファイルの行。 */
  readonly lines: string[];
  /** 直せなかった行。 */
  readonly unfixable: readonly UnfixableLine[];
}

/** 幅の決まりに反したまま残る行。 */
export interface UnfixableLine {
  /** ファイルの中の行番号（1から）。 */
  readonly line: number;
  readonly kind: string;
  readonly width: number;
  readonly sentences: number;
}

/** コメントの行を、字下げ・印・本文に分けたもの。 */
interface CommentPrefix {
  /** 行頭の空白。 */
  readonly indent: string;
  /** 1行目で本文の前にある字（字下げ・コード・印）。 */
  readonly head: string;
  /** 続きの行で本文の前にある字（字下げ・印）。 */
  readonly continuation: string;
  /** 印と本文の間の空白。 */
  readonly separator: string;
  /** 印と空白を除いたコメントの本文。 */
  readonly content: string;
  /** この行でコメントを閉じる印。閉じなければ空。 */
  readonly close: string;
}

/** 箇条書きの続きに要る字下げ。`- ` は2、`1. ` は3。 */
function listIndent(content: string): string {
  const marker = content.match(/^(?:[-*+] |[0-9]+\. )/u);
  return marker === null ? "" : " ".repeat(marker[0].length);
}

/** 字の並びの先頭の空白（マークダウンの字下げも含む）。 */
function leadingWhitespace(text: string): string {
  let end = 0;
  while (end < text.length && isSpaceOrTab(text[end] ?? "")) {
    end += 1;
  }
  return text.slice(0, end);
}

/**
 * 行のコメントの印を読む。`body` は `proseByLine` が返した本文。
 *
 * Python の本文は `#` を含むので、`#` で始まるときは `#` を印として分ける。
 * `//` などの印を読めない行でも、ブロックコメントの `*` の行ならその印で分ける。
 */
function commentPrefix(text: string, body: string, python: boolean): CommentPrefix | undefined {
  if (body === "") {
    return undefined;
  }
  // 同じ行で閉じるブロックコメントは、閉じる印を最後の行に残す。
  let target = text;
  let close = "";
  if (!target.endsWith(body) && target.endsWith(`${body}*/`)) {
    target = target.slice(0, target.length - 2);
    close = "*/";
  }
  if (!target.endsWith(body)) {
    return undefined;
  }
  const before = target.slice(0, target.length - body.length);
  const indent = leadingWhitespace(target);
  if (python && body.startsWith("#")) {
    const separator = leadingWhitespace(body.slice(1));
    return {
      indent,
      head: `${before}#`,
      continuation: `${indent}#`,
      separator,
      content: body.slice(1 + separator.length),
      close,
    };
  }
  const marker = commentMarker(before);
  if (marker !== undefined) {
    const separator = leadingWhitespace(body);
    return {
      indent,
      head: before,
      continuation: indent + marker,
      separator,
      content: body.slice(separator.length),
      close,
    };
  }
  return blockCommentPrefix(target, before, indent, close);
}

/**
 * ブロックコメントの行の印を読む。読めなければ `undefined`。
 *
 * `/** 説明` の1行目は `/**` で始め、続きは ` * ` で始める。` * 説明` の行はそのまま ` * ` で始める。
 * `close` は呼び出し側が行末から外した閉じる印で、最後の行に付ける。閉じる印だけの行は読まない。
 */
function blockCommentPrefix(
  text: string,
  before: string,
  indent: string,
  close: string,
): CommentPrefix | undefined {
  const rest = text.slice(indent.length);
  if (before === "" && rest.startsWith("*") && !rest.startsWith("*/")) {
    const separator = leadingWhitespace(rest.slice(1));
    return {
      indent,
      head: `${indent}*`,
      continuation: `${indent}*`,
      separator,
      content: rest.slice(1 + separator.length),
      close,
    };
  }
  if (before.endsWith("/*") && rest.startsWith("/*")) {
    const marker = rest.startsWith("/**") ? "/**" : "/*";
    const separator = leadingWhitespace(rest.slice(marker.length));
    return {
      indent,
      head: indent + marker,
      continuation: `${indent} *`,
      separator,
      content: rest.slice(marker.length + separator.length),
      close,
    };
  }
  return undefined;
}

/**
 * 行頭からコメントの本文の直前までの字の末尾にあるコメントの印。
 *
 * `//`・`///`・`//!`・`#` だけを印とし、`/*` などの印は読まない（ブロックコメントは別に読む）。
 */
function commentMarker(before: string): string | undefined {
  if (before.endsWith("#")) {
    return "#";
  }
  let end = before.length;
  if (end > 0 && before[end - 1] === "!") {
    end -= 1;
  }
  let start = end;
  while (start > 0 && before[start - 1] === "/") {
    start -= 1;
  }
  return end - start >= 2 ? before.slice(start) : undefined;
}

/** 文の区切りで本文を分ける。区切りの「。」は前の部分に入れる。 */
function chunksAt(content: string, breaks: readonly number[]): string[] {
  const chars = charsOf(content);
  const chunks: string[] = [];
  let start = 0;
  for (const position of breaks) {
    chunks.push(chars.slice(start, position + 1).join(""));
    start = position + 1;
  }
  chunks.push(chars.slice(start).join(""));
  return chunks;
}

/**
 * 長いコメントの行を、文の切れ目で改行した行にする。
 *
 * 改行は「。」の後ろだけに入れ、字は変えない。次の行は同じ字下げと同じコメントの印で始める。
 * `/*`・`/**` で始まる行の続きは ` * ` で始める。その行に文の区切りが無いとき（1文だけの行）と、印を読めないときは `undefined`。
 */
function splitCommentLine(text: string, body: string, python: boolean): string[] | undefined {
  const prefix = commentPrefix(text, body, python);
  if (prefix === undefined) {
    return undefined;
  }
  const chunks = chunksAt(prefix.content, sentenceBreakPositions(prefix.content));
  if (chunks.length < 2) {
    return undefined;
  }
  const head = prefix.head + prefix.separator;
  // 箇条書きの続きは、どの印のコメントでも項目の中として読めるよう字下げする。
  const indent = listIndent(prefix.content);
  const continuation = prefix.continuation + indent + prefix.separator;
  const lines: string[] = [];
  let current = head + (chunks[0] ?? "");
  let width = displayWidth(current);
  for (let index = 1; index < chunks.length; index += 1) {
    const chunk = chunks[index] ?? "";
    // 150桁に収まる文は同じ行に残す。収まらなければ次の行を始める。
    if (width + displayWidth(chunk) <= 150) {
      current += chunk;
      width += displayWidth(chunk);
      continue;
    }
    lines.push(current);
    current = continuation + chunk;
    width = displayWidth(current);
  }
  lines.push(current + prefix.close);
  return lines;
}

/** コメント本文の対応 `prose` を使って、幅の決まりに反したコメントの行を改行する。 */
export function splitWidthLines(path: string, lines: readonly string[], prose: Prose): string[] {
  if (isMarkdown(path)) {
    return [...lines];
  }
  const python = isPython(path);
  const fixed: string[] = [];
  for (let index = 0; index < lines.length; index += 1) {
    const text = lines[index] ?? "";
    const body = prose.get(index + 1);
    if (body === undefined || copyBody(body) !== undefined) {
      fixed.push(text);
      continue;
    }
    if (widthFinding(text, body) === undefined) {
      fixed.push(text);
      continue;
    }
    const split = splitCommentLine(text, body, python);
    if (split === undefined) {
      fixed.push(text);
      continue;
    }
    fixed.push(...split);
  }
  return fixed;
}

/** 直した後の行のうち、幅の決まりに反したまま残る行。 */
export function unfixableWidthLines(lines: readonly string[], prose: Prose): UnfixableLine[] {
  const found: UnfixableLine[] = [];
  for (let index = 0; index < lines.length; index += 1) {
    const text = lines[index] ?? "";
    const body = prose.get(index + 1);
    if (body === undefined || copyBody(body) !== undefined) {
      continue;
    }
    const finding = widthFinding(text, body);
    if (finding === undefined) {
      continue;
    }
    found.push({
      line: index + 1,
      kind: finding.kind,
      width: finding.width,
      sentences: finding.sentences,
    });
  }
  return found;
}

/** 幅の決まりに反したコメントの行を直し、直せなかった行を返す。 */
export function fixWidthLines(path: string, lines: readonly string[]): WidthFix {
  const fixed = splitWidthLines(path, lines, proseByLine(path, lines));
  return { lines: fixed, unfixable: unfixableWidthLines(fixed, proseByLine(path, fixed)) };
}
