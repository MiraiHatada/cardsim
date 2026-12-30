// 公式の文面と、公開版のファイルの写しを照らす。
//
// 窓はコードポイントで数え、ハッシュは32ビットの2つ（Math.imul で計算する）で持つ。
// 窓の文字列も集めておき、ハッシュが両方とも一致したときに実物で確かめる（衝突で数え過ぎない）。
import { trimEndWhitespace } from "../../lib/ja-style-read.ts";
import { isAlphanumericChar, type Patterns, withoutCommentMarker } from "./patterns.ts";
import { textLines } from "./data.ts";

/** 窓のハッシュの基数1。 */
const BASE_A = 0x9e37_79b1 | 0;
/** 窓のハッシュの基数2。 */
const BASE_B = 0x85eb_ca77 | 0;

/** 文字の並びのハッシュ（`base` で、`start` から `length` 文字）。 */
function hashOf(points: readonly number[], start: number, length: number, base: number): number {
  let hash = 0;
  for (let index = 0; index < length; index += 1) {
    hash = (Math.imul(hash, base) + (points[start + index] ?? 0) + 1) | 0;
  }
  return hash;
}

/** `base` の `length - 1` 乗（32ビットで計算する）。 */
function hashPower(length: number, base: number): number {
  let power = 1;
  for (let index = 1; index < length; index += 1) {
    power = Math.imul(power, base);
  }
  return power;
}

/** 窓を1文字ずつずらしたハッシュ。`removing` と `adding` は文字の値に1を足したもの。 */
function stepHash(
  hash: number,
  base: number,
  power: number,
  removing: number,
  adding: number,
): number {
  return (Math.imul((hash - Math.imul(removing, power)) | 0, base) + adding) | 0;
}

/** 文字の並びを文字列にする。 */
export function codePointsToString(points: readonly number[]): string {
  let out = "";
  for (const point of points) {
    out += String.fromCodePoint(point);
  }
  return out;
}

/** 文字列をコードポイントの並びにする。 */
export function charsOf(text: string): readonly number[] {
  const out: number[] = [];
  for (const c of text) {
    out.push(c.codePointAt(0) ?? 0);
  }
  return out;
}

/** 日本語の文字か（区切り線の判定と、窓の集合の選び方に使う）。 */
export function isJapaneseCodePoint(point: number): boolean {
  return (
    (point >= 0x3040 && point <= 0x30ff) ||
    (point >= 0x3400 && point <= 0x9fff) ||
    (point >= 0xff66 && point <= 0xff9f)
  );
}

/** 日本語の文字を含むか。 */
export function hasJapanese(points: readonly number[]): boolean {
  return points.some(isJapaneseCodePoint);
}

/** Rust の `char::is_alphanumeric` の結果を覚えておく。 */
const alphanumericCache = new Map<number, boolean>();

/** 文字が英数字（Rust の `is_alphanumeric`）か。 */
function isAlphanumeric(point: number): boolean {
  if (point < 0x80) {
    return (
      (point >= 0x30 && point <= 0x39) ||
      (point >= 0x41 && point <= 0x5a) ||
      (point >= 0x61 && point <= 0x7a)
    );
  }
  const cached = alphanumericCache.get(point);
  if (cached !== undefined) {
    return cached;
  }
  const value = isAlphanumericChar(String.fromCodePoint(point));
  alphanumericCache.set(point, value);
  return value;
}

/** 同じ記号が3文字以上続く区切り線を除く。記号は、日本語でも英数字でもない文字。
 *
 * `starts` は各行の先頭の添え字、`lines` は元の行番号。区切り線を除いた後の添え字に直し、文字が残った行だけを返す。
 */
export function withoutSeparatorRunsWithSegments(
  points: readonly number[],
  starts: readonly number[],
  lines: readonly number[],
): { readonly chars: number[]; readonly lineStarts: number[]; readonly lineNumbers: number[] } {
  const keptChars: number[] = [];
  const keptStarts: number[] = [];
  const keptLines: number[] = [];
  let segment = 0;
  let currentSegment = -1;
  let start = 0;
  while (start < points.length) {
    const point = points[start] ?? 0;
    let run = 1;
    while (start + run < points.length && points[start + run] === point) {
      run += 1;
    }
    const symbol = !isJapaneseCodePoint(point) && !isAlphanumeric(point);
    if (symbol && run >= 3) {
      start += run;
      continue;
    }
    for (let offset = 0; offset < run; offset += 1) {
      const index = start + offset;
      while (segment + 1 < starts.length && (starts[segment + 1] ?? 0) <= index) {
        segment += 1;
      }
      if (segment !== currentSegment) {
        keptStarts.push(keptChars.length);
        keptLines.push(lines[segment] ?? 1);
        currentSegment = segment;
      }
      keptChars.push(point);
    }
    start += run;
  }
  return { chars: keptChars, lineStarts: keptStarts, lineNumbers: keptLines };
}

/** 文字列から区切り線を除く。 */
function withoutSeparatorRuns(text: string): string {
  return codePointsToString(withoutSeparatorRunsWithSegments(charsOf(text), [0], [1]).chars);
}

/**
 * 公式の文面を、リポジトリの側と比べる1本の並びにする。
 *
 * 1行ずつ、タグ・行末の `\`・カード名 `『…』`・カードの参照 `(card:id)`・行頭のコメント記号・空白を除き、最後に3文字以上続く記号の区切り線を除く。
 * カード名は文面の一部ではない。
 *
 * `keepNames` のときはカード名 `『…』` を中身ごと残す。
 * リポジトリの側は `(card:id)` の付かない `『…』` を残すので、公式の文面に `『…』` が入っていると、名前を除いた形だけでは括弧ごと写した写しに一致しない。
 * 両方の形を窓の集合に入れる。
 */
export function officialText(text: string, keepNames: boolean, patterns: Patterns): string {
  let out = "";
  for (const line of textLines(text)) {
    out += officialLine(line, keepNames, patterns);
  }
  return withoutSeparatorRuns(out);
}

/** 公式の文面の1行。 */
function officialLine(line: string, keepNames: boolean, patterns: Patterns): string {
  let text = line.replace(patterns.tag, "");
  text = trimEndWhitespace(text);
  if (text.endsWith("\\")) {
    text = text.slice(0, -1);
  }
  if (keepNames) {
    text = text.replace(patterns.cardPair, "");
  } else {
    text = text.replace(patterns.cardName, "");
    text = text.replace(patterns.cardPair, "");
  }
  text = withoutCommentMarker(text);
  return text.replace(patterns.whitespace, "");
}

/**
 * リポジトリの側のテキストを、公式の文面と比べる1本の並びにする。
 *
 * 除くのは、書き出しが名前を落とす `『名前』(card:id)` の形と、残った `(card:id)` だけ。
 * `(card:id)` の付かない `『…』` は、文字列リテラルや道具のコードでは公開版に残るので、中身を残して照らす。
 */
export function copyText(text: string, stripTags: boolean, patterns: Patterns): string {
  let out = "";
  for (const line of textLines(text)) {
    out += copyLine(line, stripTags, patterns);
  }
  return withoutSeparatorRuns(out);
}

/** リポジトリの側の1行を、写しを比べる形にする。印の区画かどうかは、並びを作る側が先に見る。 */
export function copyLine(line: string, stripTags: boolean, patterns: Patterns): string {
  let text = stripTags && line.includes("<") ? line.replace(patterns.tag, "") : line;
  // 行末の `\`（Rust の文字列の行継続）は、次の行とつなぐために除く。
  text = trimEndWhitespace(text);
  if (text.endsWith("\\")) {
    text = text.slice(0, -1);
  }
  if (text.includes("『")) {
    text = text.replace(patterns.cardPairName, "");
  }
  if (text.includes("(card:")) {
    text = text.replace(patterns.cardPair, "");
  }
  text = withoutCommentMarker(text);
  return text.replace(patterns.whitespace, "");
}

/** 窓のハッシュ値を記録するビット数（2の累乗）。 */
const FILTER_BITS = 1 << 21;
/** ビット表の `Uint32Array` の長さ。 */
const FILTER_WORDS = FILTER_BITS >>> 5;
/** ハッシュ値から `Uint32Array` の添え字を求めるマスク。 */
const FILTER_WORD_MASK = FILTER_WORDS - 1;

/** 窓の2つのハッシュと、窓の文字列。 */
interface WindowSets {
  readonly hashesA: Set<number>;
  readonly hashesB: Set<number>;
  readonly windows: Set<string>;
  readonly filter: Uint32Array;
}

/** 長さ `length` の窓をすべて `sets` に入れる。`japaneseOnly` なら日本語を含む窓だけを入れる。 */
function insertWindows(
  points: readonly number[],
  length: number,
  powerA: number,
  powerB: number,
  sets: WindowSets,
  japaneseOnly: boolean,
): void {
  if (points.length < length) {
    return;
  }
  let hashA = hashOf(points, 0, length, BASE_A);
  let hashB = hashOf(points, 0, length, BASE_B);
  const add = (start: number): void => {
    const window = points.slice(start, start + length);
    if (japaneseOnly && !hasJapanese(window)) {
      return;
    }
    sets.hashesA.add(hashA);
    sets.hashesB.add(hashB);
    sets.windows.add(codePointsToString(window));
    const word = (hashA >>> 5) & FILTER_WORD_MASK;
    sets.filter[word] = (sets.filter[word] ?? 0) | (1 << (hashA & 31));
  };
  add(0);
  for (let index = 1; index + length <= points.length; index += 1) {
    const removing = (points[index - 1] ?? 0) + 1;
    const adding = (points[index + length - 1] ?? 0) + 1;
    hashA = stepHash(hashA, BASE_A, powerA, removing, adding);
    hashB = stepHash(hashB, BASE_B, powerB, removing, adding);
    add(index);
  }
}

/**
 * 公式の文面から作った、長さ `length` の部分文字列の集合。窓はハッシュと実物で持つ。
 *
 * カード名 `『…』` を含む文面は、名前を除いた形と残した形の両方を入れる。日本語を含まない文字列の比較対象は、日本語を含まない部分文字列に限る。
 */
export class Corpus {
  readonly length: number;
  private readonly grams: WindowSets;
  private readonly ascii: WindowSets;
  private readonly powerA: number;
  private readonly powerB: number;

  private constructor(length: number, grams: WindowSets, ascii: WindowSets) {
    this.length = length;
    this.grams = grams;
    this.ascii = ascii;
    this.powerA = hashPower(length, BASE_A);
    this.powerB = hashPower(length, BASE_B);
  }

  /** `texts`（タグを除く前の公式の文面）から作る。 */
  static build(texts: readonly string[], length: number, patterns: Patterns): Corpus {
    return Corpus.buildFrom(texts, length, patterns, false);
  }

  /**
   * `texts` から、日本語を含む窓だけを持つ `Corpus` を作る。
   *
   * 用語集・キーワード・FAQには製品名やURLのような日本語を含まない語も載る。それらは文面の写しではないので数えない。
   */
  static buildJapaneseOnly(texts: readonly string[], length: number, patterns: Patterns): Corpus {
    return Corpus.buildFrom(texts, length, patterns, true);
  }

  /** `japaneseOnly` なら日本語を含む窓だけを入れる。 */
  private static buildFrom(
    texts: readonly string[],
    length: number,
    patterns: Patterns,
    japaneseOnly: boolean,
  ): Corpus {
    const grams: WindowSets = {
      hashesA: new Set(),
      hashesB: new Set(),
      windows: new Set(),
      filter: new Uint32Array(FILTER_WORDS),
    };
    const ascii: WindowSets = {
      hashesA: new Set(),
      hashesB: new Set(),
      windows: new Set(),
      filter: new Uint32Array(FILTER_WORDS),
    };
    const powerA = hashPower(length, BASE_A);
    const powerB = hashPower(length, BASE_B);
    const insert = (text: string): void => {
      const points = charsOf(text);
      insertWindows(points, length, powerA, powerB, grams, japaneseOnly);
      for (const run of text.split(patterns.jp)) {
        insertWindows(charsOf(run), length, powerA, powerB, ascii, japaneseOnly);
      }
    };
    for (const text of texts) {
      insert(officialText(text, false, patterns));
      if (text.includes("『")) {
        insert(officialText(text, true, patterns));
      }
    }
    return new Corpus(length, grams, ascii);
  }

  /**
   * 同じ文字の並びを複数の `Corpus` と照合し、照合先ごとに一致箇所を返す。
   * 窓の長さが等しければハッシュの更新を共有する。
   */
  static runsCharsMany(
    corpora: readonly Corpus[],
    points: readonly number[],
    japanese: boolean,
  ): (readonly { readonly start: number; readonly fragment: string }[])[] {
    if (corpora.length === 0) {
      return [];
    }
    const length = corpora[0]?.length ?? 0;
    if (corpora.some((corpus) => corpus.length !== length)) {
      return corpora.map((corpus) => corpus.runsChars(points, japanese));
    }
    const out: { start: number; end: number }[][] = corpora.map(() => []);
    const running: ({ start: number; end: number } | undefined)[] = corpora.map(() => undefined);
    const activeIndices: number[] = [];
    const activeA: Set<number>[] = [];
    const activeB: Set<number>[] = [];
    const activeWindows: Set<string>[] = [];
    const activeFilters: Uint32Array[] = [];
    for (let index = 0; index < corpora.length; index += 1) {
      const corpus = corpora[index];
      if (corpus === undefined) {
        continue;
      }
      const sets = japanese ? corpus.grams : corpus.ascii;
      if (sets.hashesA.size > 0 && points.length >= length) {
        activeIndices.push(index);
        activeA.push(sets.hashesA);
        activeB.push(sets.hashesB);
        activeWindows.push(sets.windows);
        activeFilters.push(sets.filter);
      }
    }
    const activeCount = activeIndices.length;
    if (activeCount === 0) {
      return out.map(() => []);
    }
    const first = corpora[0];
    const powerA = first === undefined ? 1 : first.powerA;
    const powerB = first === undefined ? 1 : first.powerB;
    let hashA = hashOf(points, 0, length, BASE_A);
    let hashB = hashOf(points, 0, length, BASE_B);
    const total = points.length - length;
    for (let index = 0; index <= total; index += 1) {
      if (index > 0) {
        const removing = (points[index - 1] ?? 0) + 1;
        const adding = (points[index + length - 1] ?? 0) + 1;
        hashA = stepHash(hashA, BASE_A, powerA, removing, adding);
        hashB = stepHash(hashB, BASE_B, powerB, removing, adding);
      }
      for (let active = 0; active < activeCount; active += 1) {
        const hashesA = activeA[active];
        const hashesB = activeB[active];
        const windows = activeWindows[active];
        const filter = activeFilters[active];
        const corpusIndex = activeIndices[active] ?? 0;
        const end = index + length;
        const matched =
          filter !== undefined &&
          ((filter[(hashA >>> 5) & FILTER_WORD_MASK] ?? 0) & (1 << (hashA & 31))) !== 0 &&
          hashesA !== undefined &&
          hashesB !== undefined &&
          hashesA.has(hashA) &&
          hashesB.has(hashB) &&
          windows !== undefined &&
          windows.has(codePointsToString(points.slice(index, end)));
        if (!matched) {
          const run = running[corpusIndex];
          if (run !== undefined) {
            out[corpusIndex]?.push(run);
            running[corpusIndex] = undefined;
          }
          continue;
        }
        const run = running[corpusIndex];
        if (run === undefined) {
          running[corpusIndex] = { start: index, end };
        } else if (index < run.end) {
          run.end = end;
        } else {
          out[corpusIndex]?.push(run);
          running[corpusIndex] = { start: index, end };
        }
      }
    }
    for (let active = 0; active < activeCount; active += 1) {
      const corpusIndex = activeIndices[active] ?? 0;
      const run = running[corpusIndex];
      if (run !== undefined) {
        out[corpusIndex]?.push(run);
        running[corpusIndex] = undefined;
      }
    }
    return out.map((runs) =>
      runs.map((run) => ({
        start: run.start,
        fragment: codePointsToString(points.slice(run.start, run.end)),
      })),
    );
  }

  /** 最初に一致した部分文字列。一致が無ければ `undefined`。 */
  find(text: string): string | undefined {
    const points = charsOf(text);
    const runs = this.runsChars(points, hasJapanese(points));
    return runs[0]?.fragment;
  }

  /** 一致した所を、重なった窓を1つにまとめて前から返す。 */
  runsChars(
    points: readonly number[],
    japanese: boolean,
  ): readonly { readonly start: number; readonly fragment: string }[] {
    const sets = japanese ? this.grams : this.ascii;
    if (sets.hashesA.size === 0 || points.length < this.length) {
      return [];
    }
    let hashA = hashOf(points, 0, this.length, BASE_A);
    let hashB = hashOf(points, 0, this.length, BASE_B);
    const matched: boolean[] = [];
    matched.push(
      ((sets.filter[(hashA >>> 5) & FILTER_WORD_MASK] ?? 0) & (1 << (hashA & 31))) !== 0 &&
        sets.hashesA.has(hashA) &&
        sets.hashesB.has(hashB) &&
        sets.windows.has(codePointsToString(points.slice(0, this.length))),
    );
    for (let index = 1; index + this.length <= points.length; index += 1) {
      const removing = (points[index - 1] ?? 0) + 1;
      const adding = (points[index + this.length - 1] ?? 0) + 1;
      hashA = stepHash(hashA, BASE_A, this.powerA, removing, adding);
      hashB = stepHash(hashB, BASE_B, this.powerB, removing, adding);
      matched.push(
        ((sets.filter[(hashA >>> 5) & FILTER_WORD_MASK] ?? 0) & (1 << (hashA & 31))) !== 0 &&
          sets.hashesA.has(hashA) &&
          sets.hashesB.has(hashB) &&
          sets.windows.has(codePointsToString(points.slice(index, index + this.length))),
      );
    }
    const runs: { start: number; fragment: string }[] = [];
    let run: { start: number; end: number } | undefined;
    for (let start = 0; start < matched.length; start += 1) {
      if (matched[start] !== true) {
        if (run !== undefined) {
          runs.push({
            start: run.start,
            fragment: codePointsToString(points.slice(run.start, run.end)),
          });
          run = undefined;
        }
        continue;
      }
      const end = start + this.length;
      if (run !== undefined && start < run.end) {
        run.end = Math.max(run.end, end);
      } else {
        if (run !== undefined) {
          runs.push({
            start: run.start,
            fragment: codePointsToString(points.slice(run.start, run.end)),
          });
        }
        run = { start, end };
      }
    }
    if (run !== undefined) {
      runs.push({
        start: run.start,
        fragment: codePointsToString(points.slice(run.start, run.end)),
      });
    }
    return runs;
  }
}

/** 印が外す文字列の中に、照らす写しがあるか。丸ごとの並びと同じ比べ方で見る。 */
export function copyIsCounted(body: string, patterns: Patterns, corpus: Corpus): boolean {
  return (
    corpus.find(copyText(body, true, patterns)) !== undefined ||
    corpus.find(copyText(body, false, patterns)) !== undefined
  );
}

/** 書き出しが落とすデッキの注釈（`;` から行末）とカード名（`[ … ]`）を除く。
 * 行はそのまま残すので、一致した所の行番号は変わらない。 */
export function deckCopyText(text: string): string {
  let out = "";
  for (const line of textLines(text)) {
    const comment = line.indexOf(";");
    const body = comment < 0 ? line : line.slice(0, comment);
    let inName = false;
    for (const c of body) {
      if (c === "[") {
        inName = true;
      } else if (c === "]") {
        inName = false;
      } else if (!inName) {
        out += c;
      }
    }
    out += "\n";
  }
  return out;
}
