// 公開版に入るファイルの走査：公式の文面の写しと、公開版で使わない語。
// 印の区画は、書き出しが落とす行だけを除く。

import { isWhiteSpace, trimStartWhitespace } from "../../lib/ja-style-read.ts";
import { lex, type Lexeme } from "../../lib/rust-lex.ts";
import {
  copyLine,
  deckCopyText,
  isJapaneseCodePoint,
  type Corpus,
  withoutSeparatorRunsWithLines,
} from "./copy.ts";
import type { NameMatcher } from "./check-cards.ts";
import { type Corpora, type Hit, type Loader } from "./load.ts";
import { blankMarkedStrings, typescriptMarks } from "./marks.ts";
import {
  areaOf,
  extOf,
  isDeck,
  isToolCode,
  outsidePublic,
  withoutCommentMarker,
  type Patterns,
} from "./patterns.ts";
import { type AreaCount, type Results } from "./report.ts";
import type { Words } from "./words-read.ts";

/** 公式の文面のフィンガープリントのテスト。道具のコードではないが、印を効かせる。 */
export const FINGERPRINTS_TEST = "crates/raw/tests/fetched_official_fingerprints.rs";

/** 道具のコードの文字列にあるカード名を数える。 */
export class ToolStrings {
  private readonly patterns: Patterns;
  private readonly matcher: NameMatcher;

  constructor(patterns: Patterns, matcher: NameMatcher) {
    this.patterns = patterns;
    this.matcher = matcher;
  }

  /** 文字列の中身1つ。 */
  scanText(inner: string, at: string, area: string, results: Results): void {
    const bare = this.matcher.namesIn(inner);
    if (bare.length === 0) {
      return;
    }
    results.stringNameCounts.add(area, 1);
    results.stringNameHits.push({ at, area: `string-name:${area}`, text: bare.join(", ") });
  }

  /** 1行の文字列リテラル（Rust 以外のファイル）。 */
  scanLine(line: string, at: string, area: string, results: Results): void {
    for (const found of line.matchAll(this.patterns.stringLiteral)) {
      const value = found[0];
      if (Array.from(value).length <= 2) {
        continue;
      }
      this.scanText(value.slice(1, -1), at, area, results);
    }
  }
}

// --- 7：公開版のファイル -----------------------------------------------------

/**
 * 公開版に入るすべてのテキストファイルを、1本の並びにして照らす。
 *
 * 書き出しと同じく印の区画を除き、タグを除く形と除かない形の2つを作る。UTF-8で読めないファイル（バイナリ）だけを飛ばす。
 * 同じ並びを、カードの文面、用語集・キーワード・FAQの文面とそれぞれ照らし、件数も別々に数える。
 */
export async function scanPublicFiles(
  loader: Loader,
  listed: readonly string[],
  words: Words | undefined,
  patterns: Patterns,
  corpora: Corpora,
  results: Results,
): Promise<void> {
  const paths = listed.filter((path) => !outsidePublic(path, words));
  for (const path of paths) {
    const source = await loader.strict(path);
    if (source === undefined) {
      continue;
    }
    const area = areaOf(path);
    // カードの文面は、`ward-ignore refs:` の印が文字列の中身（`.ts` は JSDoc を飛ばした次の1行）を除いた形で照らす。
    // 用語集・キーワード・FAQは、書き出しと同じく印を読まずに照らす（書き出しは印で外さずに止まる）。
    scanCopies(path, area, copySource(path, source), patterns, corpora.cards, "copy:", {
      counts: results.copyCounts,
      hits: results.copyHits,
    });
    scanCopies(
      path,
      area,
      unmarkedCopySource(path, source),
      patterns,
      corpora.references,
      "reference:",
      {
        counts: results.referenceCopyCounts,
        hits: results.referenceCopyHits,
      },
    );
  }
}

/** `text` を1本の並びにして `corpus` と照らし、`into` に数える。区分は `prefix` と `area` を合わせた語にする。 */
function scanCopies(
  path: string,
  area: string,
  text: string,
  patterns: Patterns,
  corpus: Corpus | undefined,
  prefix: string,
  into: { readonly counts: AreaCount; readonly hits: Hit[] },
): void {
  if (corpus === undefined) {
    return;
  }
  // 印の区画は、書き出しが落とす行（Rust の行コメント）だけを除く。
  const markers = markerSectionLines(path, text, patterns);
  const hasTags = patterns.hasTag(text);
  // 同じ行から始まる一致は1件にまとめる（書き出しの重複の除き方と同じ）。タグの2つの形をまたいでまとめる。
  const seen = new Set<number>();
  for (const stripTags of [true, false]) {
    // タグが無ければ2つの形は同じ。1度だけ見る。
    if (!stripTags && !hasTags) {
      continue;
    }
    const stream = copyStream(text, stripTags, patterns, markers);
    const japanese = stream.chars.some(isJapaneseCodePoint);
    collectCopies(corpus, stream, japanese, path, area, prefix, into.counts, into.hits, seen);
  }
}

/** `stream` の中の `corpus` の写しを数える。同じ行から始まる一致は1件にまとめる。 */
function collectCopies(
  corpus: Corpus | undefined,
  stream: { readonly chars: readonly number[]; readonly lines: readonly number[] },
  japanese: boolean,
  path: string,
  area: string,
  prefix: string,
  counts: AreaCount,
  hits: Hit[],
  seen: Set<number>,
): void {
  if (corpus === undefined) {
    return;
  }
  for (const found of corpus.runsChars(stream.chars, japanese)) {
    const line = stream.lines[found.start] ?? 1;
    if (seen.has(line)) {
      continue;
    }
    seen.add(line);
    counts.add(area, 1);
    hits.push({ at: `${path}:${line}`, area: `${prefix}${area}`, text: found.fragment });
  }
}

/**
 * 印の付いた文字列の中身（`.ts` は印が除く1行）を除いた、写しを照らすソース。
 *
 * 印は道具のコードと、正規の文書を読むテストにだけ効く。テストの項目は除かない（公開版のテストの文字列も照らす）。
 */
function copySource(file: string, source: string): string {
  const text = unmarkedCopySource(file, source);
  if (!(isToolCode(file) || file === FINGERPRINTS_TEST)) {
    return text;
  }
  if (extOf(file) === "typescript") {
    return typescriptMarks(text).text;
  }
  return blankMarkedStrings(text).text;
}

/** 印を読まずに照らすソース。書き出しはデッキの注釈とカード名を落としてから照らす。 */
function unmarkedCopySource(file: string, source: string): string {
  return isDeck(file) ? deckCopyText(source) : source;
}

/** 1本の並びを作る。`markers` の行（印の区画）は除く。 */
function copyStream(
  text: string,
  stripTags: boolean,
  patterns: Patterns,
  markers: ReadonlySet<number>,
): { readonly chars: number[]; readonly lines: number[] } {
  const chars: number[] = [];
  const lines: number[] = [];
  const rawLines = text.split("\n");
  for (let index = 0; index < rawLines.length; index += 1) {
    const number = index + 1;
    if (markers.has(number)) {
      continue;
    }
    const line = rawLines[index] ?? "";
    const body = line.endsWith("\r") ? line.slice(0, -1) : line;
    for (const c of copyLine(body, stripTags, patterns)) {
      chars.push(c.codePointAt(0) ?? 0);
      lines.push(number);
    }
  }
  return withoutSeparatorRunsWithLines(chars, lines);
}

/**
 * 書き出しが落とす印の区画の行（1から）。
 *
 * 書き出しは、道具のコードを除く Rust のファイルの `//` コメントだけを、印の行と続きの行として落とす。
 * 印の行は `《文面:id》` で始まり、続きの行は `｜` で始まる。文字列リテラルの中や、コメントでない行、ほかの言語のファイルは落とさない。
 */
function markerSectionLines(file: string, text: string, patterns: Patterns): ReadonlySet<number> {
  const lines = new Set<number>();
  if (isToolCode(file) || extOf(file) !== "rust") {
    return lines;
  }
  let lexemes: readonly Lexeme[];
  try {
    lexemes = lex(text);
  } catch {
    return lines;
  }
  const chars = Array.from(text);
  for (const lexeme of lexemes) {
    if (lexeme.kind !== "comment" || !lexeme.text.startsWith("//")) {
      continue;
    }
    // 行頭のコメントだけ。コードの後ろのコメントは印の行ではない。
    let lineStart = 0;
    for (let index = lexeme.start - 1; index >= 0; index -= 1) {
      if (chars[index] === "\n") {
        lineStart = index + 1;
        break;
      }
    }
    if (chars.slice(lineStart, lexeme.start).some((c) => !isWhiteSpace(c))) {
      continue;
    }
    const body = trimStartWhitespace(withoutCommentMarker(lexeme.text));
    if (patterns.markerOf(body) !== undefined || body.startsWith("｜")) {
      lines.add(lexeme.line);
    }
  }
  return lines;
}

// --- 公開版で使わない語 -------------------------------------------------------

/** 公開版に入るファイルの中身とファイル名から、使わない語を探す。 */
export async function scanAvoidedWords(
  loader: Loader,
  listed: readonly string[],
  words: Words,
  patterns: Patterns,
): Promise<readonly string[]> {
  const failures: string[] = [];
  for (const path of listed) {
    if (outsidePublic(path, words)) {
      continue;
    }
    if (patterns.hasAvoidedWord(path)) {
      failures.push(`avoided word: in the file name ${path}`);
    }
    const bytes = await loader.read(path);
    // NULを含むファイルとUTF-8でないファイルはバイナリとして読まない。
    if (bytes.includes(0)) {
      continue;
    }
    const source = await loader.strict(path);
    if (source === undefined) {
      continue;
    }
    // テストも公開版に入るので除かない。除くのは、項目に付けた印の範囲だけ。
    let measured = source;
    if (isToolCode(path)) {
      if (extOf(path) === "rust") {
        measured = blankMarkedStrings(source).text;
      } else if (extOf(path) === "typescript") {
        measured = typescriptMarks(source).text;
      }
    }
    for (const line of patterns.avoidedWordLines(measured)) {
      failures.push(`avoided word: ${path}:${line}`);
    }
  }
  return failures;
}
