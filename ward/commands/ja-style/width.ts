// `ja-style` の行の幅と文の数。
//
// 幅は `ward/lib/width.ts` の定義（全角は2桁、タブは4桁、曖昧な幅（A）の字は1桁）。
// 文の数は、行の中の「。」のうち、行末（後ろに空白しか無い）でないものを区切りとして数える。
// バッククォートの中、「」の中、括弧の中の「。」は数えない（引用と例文）。

import { displayWidth } from "../../lib/width.ts";
import { charsOf, isWhiteSpace } from "../../lib/ja-style-read.ts";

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
