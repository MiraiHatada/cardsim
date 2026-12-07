// `ja-style` の行の幅と文の数。
//
// 幅は、全角（East Asian Width がW・Fの字）を2桁、ほかの字を1桁で数える。タブは4桁、曖昧な幅（A）の字は1桁。
// 文の数は、行の中の「。」のうち、行末（後ろに空白しか無い）でないものを区切りとして数える。
// バッククォートの中、「」の中、括弧の中の「。」は数えない（引用と例文）。

import { charsOf, isWhiteSpace } from "./ja-style-read.ts";

/**
 * 全角（W・F）の字の範囲。Unicode 16.0の EastAsianWidth.txt のW・Fを、昇順にまとめたもの。
 *
 * 曖昧な幅（A）の字は入っていない。`—`（U+2014）・`①`（U+2460）は1桁と数える。
 */
const WIDE_RANGES: readonly (readonly [number, number])[] = [
  [0x1100, 0x115f],
  [0x231a, 0x231b],
  [0x2329, 0x232a],
  [0x23e9, 0x23ec],
  [0x23f0, 0x23f0],
  [0x23f3, 0x23f3],
  [0x25fd, 0x25fe],
  [0x2614, 0x2615],
  [0x2630, 0x2637],
  [0x2648, 0x2653],
  [0x267f, 0x267f],
  [0x268a, 0x268f],
  [0x2693, 0x2693],
  [0x26a1, 0x26a1],
  [0x26aa, 0x26ab],
  [0x26bd, 0x26be],
  [0x26c4, 0x26c5],
  [0x26ce, 0x26ce],
  [0x26d4, 0x26d4],
  [0x26ea, 0x26ea],
  [0x26f2, 0x26f3],
  [0x26f5, 0x26f5],
  [0x26fa, 0x26fa],
  [0x26fd, 0x26fd],
  [0x2705, 0x2705],
  [0x270a, 0x270b],
  [0x2728, 0x2728],
  [0x274c, 0x274c],
  [0x274e, 0x274e],
  [0x2753, 0x2755],
  [0x2757, 0x2757],
  [0x2795, 0x2797],
  [0x27b0, 0x27b0],
  [0x27bf, 0x27bf],
  [0x2b1b, 0x2b1c],
  [0x2b50, 0x2b50],
  [0x2b55, 0x2b55],
  [0x2e80, 0x2e99],
  [0x2e9b, 0x2ef3],
  [0x2f00, 0x2fd5],
  [0x2ff0, 0x303e],
  [0x3041, 0x3096],
  [0x3099, 0x30ff],
  [0x3105, 0x312f],
  [0x3131, 0x318e],
  [0x3190, 0x31e5],
  [0x31ef, 0x321e],
  [0x3220, 0x3247],
  [0x3250, 0xa48c],
  [0xa490, 0xa4c6],
  [0xa960, 0xa97c],
  [0xac00, 0xd7a3],
  [0xf900, 0xfaff],
  [0xfe10, 0xfe19],
  [0xfe30, 0xfe52],
  [0xfe54, 0xfe66],
  [0xfe68, 0xfe6b],
  [0xff01, 0xff60],
  [0xffe0, 0xffe6],
  [0x16fe0, 0x16fe4],
  [0x16ff0, 0x16ff1],
  [0x17000, 0x187f7],
  [0x18800, 0x18cd5],
  [0x18cff, 0x18d08],
  [0x1aff0, 0x1aff3],
  [0x1aff5, 0x1affb],
  [0x1affd, 0x1affe],
  [0x1b000, 0x1b122],
  [0x1b132, 0x1b132],
  [0x1b150, 0x1b152],
  [0x1b155, 0x1b155],
  [0x1b164, 0x1b167],
  [0x1b170, 0x1b2fb],
  [0x1d300, 0x1d356],
  [0x1d360, 0x1d376],
  [0x1f004, 0x1f004],
  [0x1f0cf, 0x1f0cf],
  [0x1f18e, 0x1f18e],
  [0x1f191, 0x1f19a],
  [0x1f200, 0x1f202],
  [0x1f210, 0x1f23b],
  [0x1f240, 0x1f248],
  [0x1f250, 0x1f251],
  [0x1f260, 0x1f265],
  [0x1f300, 0x1f320],
  [0x1f32d, 0x1f335],
  [0x1f337, 0x1f37c],
  [0x1f37e, 0x1f393],
  [0x1f3a0, 0x1f3ca],
  [0x1f3cf, 0x1f3d3],
  [0x1f3e0, 0x1f3f0],
  [0x1f3f4, 0x1f3f4],
  [0x1f3f8, 0x1f43e],
  [0x1f440, 0x1f440],
  [0x1f442, 0x1f4fc],
  [0x1f4ff, 0x1f53d],
  [0x1f54b, 0x1f54e],
  [0x1f550, 0x1f567],
  [0x1f57a, 0x1f57a],
  [0x1f595, 0x1f596],
  [0x1f5a4, 0x1f5a4],
  [0x1f5fb, 0x1f64f],
  [0x1f680, 0x1f6c5],
  [0x1f6cc, 0x1f6cc],
  [0x1f6d0, 0x1f6d2],
  [0x1f6d5, 0x1f6d7],
  [0x1f6dc, 0x1f6df],
  [0x1f6eb, 0x1f6ec],
  [0x1f6f4, 0x1f6fc],
  [0x1f7e0, 0x1f7eb],
  [0x1f7f0, 0x1f7f0],
  [0x1f90c, 0x1f93a],
  [0x1f93c, 0x1f945],
  [0x1f947, 0x1f9ff],
  [0x1fa70, 0x1fa7c],
  [0x1fa80, 0x1fa89],
  [0x1fa8f, 0x1fac6],
  [0x1face, 0x1fadc],
  [0x1fadf, 0x1fae9],
  [0x1faf0, 0x1faf8],
  [0x20000, 0x2fffd],
  [0x30000, 0x3fffd],
];

/** 幅が2桁になる字の範囲に入るか。範囲は昇順なので二分探索する。 */
export function isWideCodePoint(codePoint: number): boolean {
  let low = 0;
  let high = WIDE_RANGES.length - 1;
  while (low <= high) {
    const middle = (low + high) >> 1;
    const range = WIDE_RANGES[middle];
    if (range === undefined) {
      return false;
    }
    if (codePoint < range[0]) {
      high = middle - 1;
    } else if (codePoint > range[1]) {
      low = middle + 1;
    } else {
      return true;
    }
  }
  return false;
}

/** 1字の幅。タブは4桁。 */
export function charWidth(c: string): number {
  if (c === "\t") {
    return 4;
  }
  return isWideCodePoint(c.codePointAt(0) ?? 0) ? 2 : 1;
}

/** 字の並びの幅。全角は2桁、ほかは1桁、タブは4桁。 */
export function displayWidth(text: string): number {
  let width = 0;
  for (const c of text) {
    width += charWidth(c);
  }
  return width;
}

/** `chars` の位置ごとに、「。」を文の区切りに数えない範囲（バッククォート・「」・括弧の中）かを表す並び。 */
function maskSentenceScopes(chars: readonly string[]): boolean[] {
  const masked = chars.map(() => false);
  const n = chars.length;

  // バッククォートの中。
  let i = 0;
  while (i < n) {
    if (chars[i] !== "`") {
      i += 1;
      continue;
    }
    let j = i;
    while (j < n && chars[j] === "`") {
      j += 1;
    }
    const width = j - i;
    let k = j;
    let end: number | undefined = undefined;
    while (k < n) {
      if (chars[k] !== "`") {
        k += 1;
        continue;
      }
      let m = k;
      while (m < n && chars[m] === "`") {
        m += 1;
      }
      if (m - k === width) {
        end = m;
        break;
      }
      k = m;
    }
    if (end === undefined) {
      i = j;
      continue;
    }
    for (let index = i; index < end; index += 1) {
      masked[index] = true;
    }
    i = end;
  }

  // 「」の中。入れ子を数え、外側の「」が閉じるまでを中とする。閉じない「」は行の終わりまでを中とみなす。
  i = 0;
  while (i < n) {
    if (chars[i] !== "「") {
      i += 1;
      continue;
    }
    let end = n - 1;
    let depth = 1;
    for (let j = i + 1; j < n; j += 1) {
      if (chars[j] === "「") {
        depth += 1;
      } else if (chars[j] === "」") {
        depth -= 1;
        if (depth === 0) {
          end = j;
          break;
        }
      }
    }
    for (let index = i; index <= end; index += 1) {
      masked[index] = true;
    }
    i = end + 1;
  }

  // 括弧の中。全角と半角の両方を読む。閉じない括弧は行の終わりまでを中とみなす。
  const opens: number[] = [];
  for (let index = 0; index < n; index += 1) {
    const c = chars[index] ?? "";
    if (c === "（" || c === "(") {
      opens.push(index);
    } else if ((c === "）" || c === ")") && opens.length > 0) {
      const start = opens.pop() ?? 0;
      for (let inner = start; inner <= index; inner += 1) {
        masked[inner] = true;
      }
    }
  }
  for (const start of opens) {
    for (let index = start; index < n; index += 1) {
      masked[index] = true;
    }
  }

  return masked;
}

/** 文の区切りになる「。」の位置（文字（コードポイント）の添字）。 */
export function sentenceBreakPositions(text: string): number[] {
  const chars = charsOf(text);
  const masked = maskSentenceScopes(chars);
  const found: number[] = [];
  for (let index = 0; index < chars.length; index += 1) {
    if (chars[index] !== "。" || masked[index] === true) {
      continue;
    }
    // 行末の「。」は文を区切らない。
    let after = index + 1;
    while (after < chars.length && isWhiteSpace(chars[after] ?? "")) {
      after += 1;
    }
    if (after < chars.length) {
      found.push(index);
    }
  }
  return found;
}

/** 行の中の文の数。区切りの「。」の数に最後の文を足したもの。 */
export function sentenceCount(text: string): number {
  return sentenceBreakPositions(text).length + 1;
}

/** 行の幅の判定。 */
export interface WidthFinding {
  /** 物理的な行の幅（タブは4桁、全角は2桁）。 */
  readonly width: number;
  /** 行の中の文の数。 */
  readonly sentences: number;
  /** `width-150` は150桁を超えて2文以上、`width-200` は200桁を超える。 */
  readonly kind: "width-150" | "width-200";
}

/**
 * 行が幅の決まりに反しているか。URLを含む行は200桁の判定をしない（URLは切れない）。
 *
 * 幅は物理的な行 `line` で測り、文はコメントの本文 `prose` で数える。`prose` を渡さなければ `line` を読む。
 */
export function widthFinding(line: string, prose?: string): WidthFinding | undefined {
  const width = displayWidth(line);
  if (width <= 150) {
    return undefined;
  }
  const sentences = sentenceCount(prose ?? line);
  if (width > 200 && !line.includes("http://") && !line.includes("https://")) {
    return { width, sentences, kind: "width-200" };
  }
  if (sentences >= 2) {
    return { width, sentences, kind: "width-150" };
  }
  return undefined;
}
