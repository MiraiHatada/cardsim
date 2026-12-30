// 公開版に入るファイルの走査：公式の文面の写しと、公開版で使わない語。
// 印の区画は、書き出しが落とす行だけを除く。

import {
  Corpus,
  copyLine,
  deckCopyText,
  isJapaneseCodePoint,
  withoutSeparatorRunsWithSegments,
} from "./copy.ts";
import { mapLimit } from "../../lib/parallel.ts";
import type { NameMatcher } from "./check-cards.ts";
import type { SourceText } from "./file-view.ts";
import { type Corpora, type Hit, type Loader } from "./load.ts";
import { areaOf, extOf, isDeck, isToolCode, outsidePublic, type Patterns } from "./patterns.ts";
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
  const texts = await mapLimit(paths, 32, async (path) => await loader.view(path).strictText());
  for (let index = 0; index < paths.length; index += 1) {
    const path = paths[index] ?? "";
    const source = texts[index];
    if (source === undefined) {
      continue;
    }
    const view = loader.view(path);
    const area = areaOf(path);
    const base = view.analysisOf(source);
    const markers = base.markerLines(patterns);
    const streams = streamCache(patterns, markers);
    // カードの文面は、`ward-ignore refs:` の印が文字列の中身（`.ts` は JSDoc を飛ばした次の1行）を除いた形で照らす。
    // 用語集・キーワード・FAQは、書き出しと同じく印を読まずに照らす（書き出しは印で外さずに止まる）。
    const cardText = corpora.cards === undefined ? undefined : copySource(path, base);
    const referenceText =
      corpora.references === undefined ? undefined : unmarkedCopySource(path, source);
    if (
      corpora.cards !== undefined &&
      corpora.references !== undefined &&
      cardText === referenceText
    ) {
      scanCopyTargets(path, area, cardText ?? "", patterns, streams, [
        {
          corpus: corpora.cards,
          prefix: "copy:",
          counts: results.copyCounts,
          hits: results.copyHits,
          seen: new Set<number>(),
        },
        {
          corpus: corpora.references,
          prefix: "reference:",
          counts: results.referenceCopyCounts,
          hits: results.referenceCopyHits,
          seen: new Set<number>(),
        },
      ]);
    } else {
      if (corpora.cards !== undefined && cardText !== undefined) {
        scanCopyTargets(path, area, cardText, patterns, streams, [
          {
            corpus: corpora.cards,
            prefix: "copy:",
            counts: results.copyCounts,
            hits: results.copyHits,
            seen: new Set<number>(),
          },
        ]);
      }
      if (corpora.references !== undefined && referenceText !== undefined) {
        scanCopyTargets(path, area, referenceText, patterns, streams, [
          {
            corpus: corpora.references,
            prefix: "reference:",
            counts: results.referenceCopyCounts,
            hits: results.referenceCopyHits,
            seen: new Set<number>(),
          },
        ]);
      }
    }
  }
}

/** ファイル内の照合用の文字の並びと、各行の先頭の添え字・元の行番号。 */
interface CopyStream {
  readonly chars: readonly number[];
  readonly lineStarts: readonly number[];
  readonly lineNumbers: readonly number[];
  readonly japanese: boolean;
}

/** ファイル内では文字列とタグの処理が同じなら照合用の並びを再利用する。 */
function streamCache(
  patterns: Patterns,
  markers: ReadonlySet<number>,
): (text: string, stripTags: boolean) => CopyStream {
  const cache = new Map<string, Map<boolean, CopyStream>>();
  return (text, stripTags) => {
    let byFlags = cache.get(text);
    if (byFlags === undefined) {
      byFlags = new Map();
      cache.set(text, byFlags);
    }
    let stream = byFlags.get(stripTags);
    if (stream === undefined) {
      stream = copyStream(text, stripTags, patterns, markers);
      byFlags.set(stripTags, stream);
    }
    return stream;
  };
}

/** 照合する文面の集合と、見つかった写しの集計先。 */
interface CopyTarget {
  readonly corpus: Corpus;
  readonly prefix: string;
  readonly counts: AreaCount;
  readonly hits: Hit[];
  readonly seen: Set<number>;
}

/** 照合用の並びの `index` 番目の文字が元のファイルに現れる行番号。 */
function lineOfStream(stream: CopyStream, index: number): number {
  let low = 0;
  let high = stream.lineStarts.length;
  while (low < high) {
    const middle = (low + high) >>> 1;
    if ((stream.lineStarts[middle] ?? 0) <= index) {
      low = middle + 1;
    } else {
      high = middle;
    }
  }
  return stream.lineNumbers[low - 1] ?? 1;
}

/** `text` を1本の並びにして、各 `target` の文面と照らし、それぞれに数える。 */
function scanCopyTargets(
  path: string,
  area: string,
  text: string,
  patterns: Patterns,
  streams: (text: string, stripTags: boolean) => CopyStream,
  targets: readonly CopyTarget[],
): void {
  const hasTags = patterns.hasTag(text);
  for (const stripTags of [true, false]) {
    // タグが無ければ2つの形は同じ。1度だけ見る。
    if (!stripTags && !hasTags) {
      continue;
    }
    const stream = streams(text, stripTags);
    const results = Corpus.runsCharsMany(
      targets.map((target) => target.corpus),
      stream.chars,
      stream.japanese,
    );
    for (let index = 0; index < targets.length; index += 1) {
      const target = targets[index];
      if (target === undefined) {
        continue;
      }
      for (const found of results[index] ?? []) {
        const line = lineOfStream(stream, found.start);
        if (target.seen.has(line)) {
          continue;
        }
        target.seen.add(line);
        target.counts.add(area, 1);
        target.hits.push({
          at: `${path}:${line}`,
          area: `${target.prefix}${area}`,
          text: found.fragment,
        });
      }
    }
  }
}

/**
 * 印の付いた文字列の中身（`.ts` は印が除く1行）を除いた、写しを照らすソース。
 *
 * 印は道具のコードと、正規の文書を読むテストにだけ効く。テストの項目は除かない（公開版のテストの文字列も照らす）。
 */
function copySource(file: string, base: SourceText): string {
  const text = unmarkedCopySource(file, base.text);
  if (!(isToolCode(file) || file === FINGERPRINTS_TEST)) {
    return text;
  }
  if (extOf(file) === "typescript") {
    return base.typescriptMarked().text;
  }
  return base.markedStrings().text;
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
): CopyStream {
  const chars: number[] = [];
  const starts: number[] = [];
  const numbers: number[] = [];
  let japanese = false;
  const rawLines = text.split("\n");
  for (let index = 0; index < rawLines.length; index += 1) {
    const number = index + 1;
    if (markers.has(number)) {
      continue;
    }
    const line = rawLines[index] ?? "";
    const body = line.endsWith("\r") ? line.slice(0, -1) : line;
    const copied = copyLine(body, stripTags, patterns);
    if (copied.length === 0) {
      continue;
    }
    starts.push(chars.length);
    numbers.push(number);
    for (const c of copied) {
      const point = c.codePointAt(0) ?? 0;
      japanese ||= isJapaneseCodePoint(point);
      chars.push(point);
    }
  }
  const stream = withoutSeparatorRunsWithSegments(chars, starts, numbers);
  return {
    chars: stream.chars,
    lineStarts: stream.lineStarts,
    lineNumbers: stream.lineNumbers,
    japanese,
  };
}

// --- 公開版で使わない語 -------------------------------------------------------

/** 公開版に入るファイルの中身とファイル名から、使わない語を探す。 */
export async function scanAvoidedWords(
  loader: Loader,
  listed: readonly string[],
  words: Words,
  patterns: Patterns,
): Promise<readonly string[]> {
  const paths = listed.filter((path) => !outsidePublic(path, words));
  const failures = await mapLimit(paths, 32, async (path) => {
    const found: string[] = [];
    if (patterns.hasAvoidedWord(path)) {
      found.push(`avoided word: in the file name ${path}`);
    }
    const view = loader.view(path);
    const source = await view.strictText();
    // NULを含むファイルとUTF-8でないファイルはバイナリとして読まない。
    if (source === undefined || source.includes("\0")) {
      return found;
    }
    // テストも公開版に入るので除かない。除くのは、項目に付けた印の範囲だけ。
    let measured = source;
    if (isToolCode(path)) {
      const base = view.analysisOf(source);
      if (extOf(path) === "rust") {
        measured = base.markedStrings().text;
      } else if (extOf(path) === "typescript") {
        measured = base.typescriptMarked().text;
      }
    }
    for (const line of patterns.avoidedWordLines(measured)) {
      found.push(`avoided word: ${path}:${line}`);
    }
    return found;
  });
  return failures.flat();
}
