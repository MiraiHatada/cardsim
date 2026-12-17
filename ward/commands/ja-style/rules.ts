// `ja-style` の1行ごとの判定と、見つけた違反・注意の報告。
import {
  charsOf,
  findFrom,
  isSpaceOrTab,
  isWhiteSpace,
  type Prose,
} from "../../lib/ja-style-read.ts";

import { isAsciiDigit } from "./chars.ts";
import type { ChangedFile } from "./diff.ts";
import { outsidePublic } from "../refs/patterns.ts";
import type { Words } from "../refs/words-read.ts";
import { isConfigFile, isMarkdown } from "./path.ts";
import {
  copyBody,
  continuationIsMarked,
  hasJapanese,
  isJapaneseChar,
  isKanji,
  snippet,
} from "./prose.ts";
import { widthFinding } from "./width.ts";

/** 使わない語。文体の決まりが禁じる語の一覧。 */
const BANNED_WORDS: readonly string[] = ["指紋", "大域", "トライブ", "台本"];

/**
 * 注意にする語（終了コードに影響しない）。
 * `1つ` は数が要点のときだけ使う。古い実装との比較になりうる語は、経緯を書かない決まりに反しうる。
 */
const HISTORY_WORDS: readonly string[] = ["昔", "以前は", "以前の", "前と同じ", "従来", "かつて"];

/**
 * 経緯の語の直前に漢字が来ても、経緯の語として当てる語。
 *
 * `以前は`・`以前の` は `第6弾以前の`・`発売日以前は` のように漢字の名詞に直接続く。
 */
const NOTED_AFTER_KANJI: readonly string[] = ["以前は", "以前の"];

/**
 * `前と同じ` の `前` が末尾になる語。この語の末尾なら当てない。
 *
 * これ以外の漢字の後ろでは当てる（`以前`・`一年前`・`変更前` のような経緯を表す書き方を残す）。
 */
const WORDS_ENDING_IN_BEFORE: readonly string[] = ["名前", "直前", "午前", "手前"];

/** コードスパンを置き換える字。空白でも字句の文字でもないので、空白の判定を分断する。 */
const MASK = "\u0000";

/** 違反・注意の1件。`position` は行の中の文字（コードポイント）の位置。 */
export interface Hit {
  readonly position: number;
  readonly kind: string;
  readonly hit: string;
}

/** 1行分の違反・注意。 */
interface Finding {
  readonly path: string;
  readonly line: number;
  readonly kind: string;
  readonly hit: string;
}

/** 1行を判定する。`bold` はコメントの太字を見るか、`heading` は見出しか。 */
export function checkLine(text: readonly string[], bold: boolean, heading: boolean): Hit[] {
  const masked = maskCodeSpans(text);
  const found: Hit[] = [];
  if (!heading) {
    found.push(...spaceHits(text, masked));
  }
  if (bold) {
    found.push(...boldHits(text, masked));
  }
  if (!heading) {
    found.push(...dashHits(text, masked));
  }
  found.push(...parenHits(text, masked));
  found.push(...bannedHits(masked));
  found.sort(compareHits);
  return found;
}

/**
 * 物理的な行の幅の違反。`text` はコメントの印・字下げ・同じ行のコードを含む行そのもの。
 *
 * 幅と文の数を、違反の表示の先頭に添える。
 */
export function widthHits(text: string, prose: string): Hit[] {
  const finding = widthFinding(text, prose);
  if (finding === undefined) {
    return [];
  }
  const chars = charsOf(text);
  return [
    {
      position: 0,
      kind: finding.kind,
      hit: `${finding.width}桁 ${finding.sentences}文 ${snippet(chars, 0, chars.length)}`,
    },
  ];
}

/** 1行の注意。 */
export function noteLine(text: readonly string[]): Hit[] {
  const masked = maskCodeSpans(text);
  const maskedText = masked.join("");
  const found: Hit[] = [];
  for (const match of maskedText.matchAll(COUNT_NOTES)) {
    found.push({
      position: codePointLength(maskedText.slice(0, match.index)),
      kind: "note-count",
      hit: match[0],
    });
  }
  const named = maskCardNames(masked);
  for (const word of HISTORY_WORDS) {
    const needle = charsOf(word);
    let from = 0;
    let position = findFrom(named, from, needle);
    while (position !== undefined) {
      if (!insideWord(named, position, word)) {
        found.push({ position, kind: "note-history", hit: word });
      }
      from = position + needle.length;
      position = findFrom(named, from, needle);
    }
  }
  found.sort(compareHits);
  return found;
}

/**
 * 経緯の語が別の語の一部か。
 *
 * 直前が漢字なら、その語を漢字の語の末尾とみなす。語の先頭がかななら、漢字の語の末尾にはなりえない（`かつて`）。
 * `以前は`・`以前の` は漢字の名詞に直接続くので当てる。
 * `前と同じ` は、`前` を末尾に含む語（`名前`・`直前`・`午前`・`手前`）のときだけ末尾とみなす。
 */
function insideWord(masked: readonly string[], position: number, word: string): boolean {
  if (position === 0 || !isKanji(masked[position - 1] ?? "")) {
    return false;
  }
  if (word === "前と同じ") {
    return endsWithAnyWord(masked, position, WORDS_ENDING_IN_BEFORE);
  }
  const first = charsOf(word)[0] ?? "";
  return isKanji(first) && !NOTED_AFTER_KANJI.includes(word);
}

/** `position` の字で終わる語が `words` にあるか。 */
function endsWithAnyWord(
  chars: readonly string[],
  position: number,
  words: readonly string[],
): boolean {
  return words.some((word) => {
    const letters = charsOf(word);
    return (
      position + 1 >= letters.length &&
      chars.slice(position + 1 - letters.length, position + 1).join("") === word
    );
  });
}

/** バッククォートの中を置き換える。 */
function maskCodeSpans(text: readonly string[]): string[] {
  const chars = [...text];
  const n = text.length;
  let i = 0;
  while (i < n) {
    if (text[i] !== "`") {
      i += 1;
      continue;
    }
    let j = i;
    while (j < n && text[j] === "`") {
      j += 1;
    }
    const width = j - i;
    let k = j;
    let end: number | undefined = undefined;
    while (k < n) {
      if (text[k] !== "`") {
        k += 1;
        continue;
      }
      let m = k;
      while (m < n && text[m] === "`") {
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
      chars[index] = MASK;
    }
    i = end;
  }
  return chars;
}

/**
 * `『…』` の中を置き換える。二重かぎ括弧はカード名にだけ使うので、中の語は経緯を表さない。
 * 閉じない `『` は行の終わりまでを中とみなす（開いた印の後ろはカード名の続きだから）。
 */
function maskCardNames(text: readonly string[]): string[] {
  const chars = [...text];
  const n = text.length;
  let i = 0;
  while (i < n) {
    if (text[i] !== "『") {
      i += 1;
      continue;
    }
    let end: number | undefined = undefined;
    for (let j = i + 1; j < n; j += 1) {
      if (text[j] === "』") {
        end = j;
        break;
      }
    }
    if (end === undefined) {
      for (let index = i; index < n; index += 1) {
        chars[index] = MASK;
      }
      break;
    }
    for (let index = i; index <= end; index += 1) {
      chars[index] = MASK;
    }
    i = end + 1;
  }
  return chars;
}

/**
 * 数字・変数の文字・略語。空白を挟んで日本語に続くものを違反にする。
 *
 * - 数字は小数点と桁区切りを含めて1字句として読む。数字はASCIIの `0-9` だけ（決まりが言うのは半角の数字）。
 * - 大文字だけの語（`MCTS`・`PP`・`CPU`）は略語として読む。
 * - 1文字の英字は変数として読む。
 */
const TOKEN = /[0-9]+(?:[.,][0-9]+)*|[A-Z][A-Z0-9]*(?:-[0-9]+)?|[a-z]/uy;

/** コメントの太字。内側には改行以外のどの字も入る（JSの `.` は行区切り `U+2028`・`U+2029` に一致しないので、`[^\n]` と書く）。 */
const BOLD = /\*\*([^\n]+?)\*\*/gu;

/** `1つの`・`1人の`・`一つの` という数え方。 */
const COUNT_NOTES = /[\u0031\uFF11]つの|[\u0031\uFF11]人の|一つの/gu;

/** 文字（コードポイント）の位置から、UTF-16の添字への対応。 */
function codePointOffsets(text: string): number[] {
  const offsets: number[] = [];
  let unit = 0;
  for (const c of text) {
    offsets.push(unit);
    unit += c.length;
  }
  offsets.push(unit);
  return offsets;
}

function codePointLength(text: string): number {
  return Array.from(text).length;
}

/** `start` から始まる字句と、その次の位置（文字の位置）。 */
function tokenAt(
  text: string,
  offsets: readonly number[],
  start: number,
): { readonly token: string; readonly end: number } | undefined {
  TOKEN.lastIndex = offsets[start] ?? 0;
  const found = TOKEN.exec(text);
  if (found === null) {
    return undefined;
  }
  return { token: found[0], end: start + codePointLength(found[0]) };
}

/** `c` が字句の直前に来たとき、字句の続きとみなすか。 */
function tokenNeighborBefore(c: string): boolean {
  return (
    (c >= "0" && c <= "9") ||
    (c >= "A" && c <= "Z") ||
    (c >= "a" && c <= "z") ||
    c === "_" ||
    c === "." ||
    c === "|"
  );
}

/** `c` が字句の直後に来たとき、字句の続きとみなすか。 */
function tokenNeighborAfter(c: string): boolean {
  return (
    (c >= "0" && c <= "9") ||
    (c >= "A" && c <= "Z") ||
    (c >= "a" && c <= "z") ||
    c === "_" ||
    c === "|"
  );
}

/** 数字・変数・略語と日本語の間の空白。 */
function spaceHits(text: readonly string[], masked: readonly string[]): Hit[] {
  const maskedText = masked.join("");
  const offsets = codePointOffsets(maskedText);
  const found: Hit[] = [];

  // 字句・空白・日本語の順。字句の先頭ごとに照らす。前から順に消費する照合では、長い字句（`MPL-2`）の後ろに隠れた短い字句（`2.0`）を読み落とす。
  let start = 0;
  while (start < masked.length) {
    const at = tokenAt(maskedText, offsets, start);
    if (at === undefined) {
      start += 1;
      continue;
    }
    if (start > 0 && tokenNeighborBefore(masked[start - 1] ?? "")) {
      start += 1;
      continue;
    }
    if (at.end < masked.length && tokenNeighborAfter(masked[at.end] ?? "")) {
      start += 1;
      continue;
    }
    let after = at.end;
    while (after < masked.length && (masked[after] === " " || masked[after] === "\u3000")) {
      after += 1;
    }
    // 照合が成立すれば、英語の句なので違反にしないときも、その先へ進む（隠れた字句を読まない）。
    if (after > at.end && after < masked.length && isJapaneseChar(masked[after] ?? "")) {
      if (!englishPhrase(at.token, masked.slice(0, start), masked.slice(after + 1))) {
        found.push({ position: start, kind: "space", hit: snippet(text, start, after + 1) });
      }
      start = after + 1;
      continue;
    }
    start += 1;
  }

  // 日本語・空白・字句の順。
  let japanese = 0;
  while (japanese < masked.length) {
    if (!isJapaneseChar(masked[japanese] ?? "")) {
      japanese += 1;
      continue;
    }
    let tokenStart = japanese + 1;
    while (
      tokenStart < masked.length &&
      (masked[tokenStart] === " " || masked[tokenStart] === "\u3000")
    ) {
      tokenStart += 1;
    }
    if (tokenStart === japanese + 1) {
      japanese += 1;
      continue;
    }
    const at = tokenAt(maskedText, offsets, tokenStart);
    if (at === undefined) {
      japanese += 1;
      continue;
    }
    if (at.end < masked.length && tokenNeighborAfter(masked[at.end] ?? "")) {
      japanese += 1;
      continue;
    }
    // 照合が成立すれば、英語の句なので違反にしないときも、その先へ進む。
    if (!englishPhrase(at.token, masked.slice(0, japanese), masked.slice(at.end))) {
      found.push({ position: japanese, kind: "space", hit: snippet(text, japanese, at.end) });
    }
    japanese = at.end;
  }
  return found;
}

/** 大文字の語が英語の句の一部か（`RUSH WARD` の `RUSH`）。略語なら偽。 */
function englishPhrase(
  token: string,
  before: readonly string[],
  after: readonly string[],
): boolean {
  const chars = charsOf(token);
  if (
    chars.length < 2 ||
    !isAscii(token) ||
    chars.some(isAsciiLowerCase) ||
    !chars.some(isAsciiUpperCase)
  ) {
    return false;
  }
  const latinBefore = (() => {
    let i = before.length;
    while (i > 0 && (before[i - 1] === " " || before[i - 1] === "\u3000")) {
      i -= 1;
    }
    const spaced = i < before.length;
    const end = i;
    while (i > 0 && isLatinWordChar(before[i - 1] ?? "")) {
      i -= 1;
    }
    return spaced && i < end && before.slice(i, end).some(isAsciiAlphabetic);
  })();
  const latinAfter = (() => {
    let i = 0;
    while (i < after.length && (after[i] === " " || after[i] === "\u3000")) {
      i += 1;
    }
    return i > 0 && i < after.length && isAsciiAlphabetic(after[i] ?? "");
  })();
  return latinBefore || latinAfter;
}

function isAscii(text: string): boolean {
  for (const c of text) {
    if ((c.codePointAt(0) ?? 0) > 0x7f) {
      return false;
    }
  }
  return true;
}

function isAsciiLowerCase(c: string): boolean {
  return c >= "a" && c <= "z";
}

function isAsciiUpperCase(c: string): boolean {
  return c >= "A" && c <= "Z";
}

function isAsciiAlphabetic(c: string): boolean {
  return isAsciiLowerCase(c) || isAsciiUpperCase(c);
}

function isLatinWordChar(c: string): boolean {
  return isAsciiAlphabetic(c) || isAsciiDigit(c) || c === "_" || c === "-";
}

function boldHits(text: readonly string[], masked: readonly string[]): Hit[] {
  const maskedText = masked.join("");
  const found: Hit[] = [];
  for (const match of maskedText.matchAll(BOLD)) {
    const start = codePointLength(maskedText.slice(0, match.index));
    const end = start + codePointLength(match[0]);
    // 識別子の一部（`xoshiro256**`・`**kwargs`）は太字と読まない。
    if (start > 0 && isBoldNeighbor(masked[start - 1] ?? "")) {
      continue;
    }
    if (end < masked.length && isBoldNeighbor(masked[end] ?? "")) {
      continue;
    }
    const inner = maskedText.slice(match.index + 2, match.index + match[0].length - 2);
    const innerChars = charsOf(inner);
    const first = innerChars[0];
    const last = innerChars[innerChars.length - 1];
    if (first === undefined || isWhiteSpace(first) || last === undefined || isWhiteSpace(last)) {
      continue;
    }
    // 日本語の有無は問わない（決まりが禁じるのはコメントの太字そのもの）。
    found.push({ position: start, kind: "bold", hit: snippet(text, start, end) });
  }
  return found;
}

function isBoldNeighbor(c: string): boolean {
  return (
    (c >= "0" && c <= "9") ||
    (c >= "A" && c <= "Z") ||
    (c >= "a" && c <= "z") ||
    c === "_" ||
    c === "*"
  );
}

function dashHits(text: readonly string[], masked: readonly string[]): Hit[] {
  const n = masked.length;
  const found: Hit[] = [];
  let i = 0;
  while (i < n) {
    if (!isDash(masked[i] ?? "") || (i > 0 && isDash(masked[i - 1] ?? ""))) {
      i += 1;
      continue;
    }
    let left = i;
    while (left > 0 && isSpaceOrTab(masked[left - 1] ?? "")) {
      left -= 1;
    }
    let leftStart = left;
    while (
      leftStart > 0 &&
      !isSpaceOrTab(masked[leftStart - 1] ?? "") &&
      !isDash(masked[leftStart - 1] ?? "")
    ) {
      leftStart -= 1;
    }
    let right = i;
    while (right < n && isDash(masked[right] ?? "")) {
      right += 1;
    }
    while (right < n && isSpaceOrTab(masked[right] ?? "")) {
      right += 1;
    }
    let rightEnd = right;
    while (rightEnd < n && !isSpaceOrTab(masked[rightEnd] ?? "")) {
      rightEnd += 1;
    }
    const before = masked.slice(leftStart, left);
    const after = masked.slice(right, rightEnd);
    if (isAsciiDigit(before[before.length - 1] ?? "") && isAsciiDigit(after[0] ?? "")) {
      // 数字と数字の間（`10—20枚` の範囲）は文をつながない。
      i += 1;
      continue;
    }
    const afterStartsUrl =
      (after.length >= 7 && after.slice(0, 7).join("") === "http://") ||
      (after.length >= 8 && after.slice(0, 8).join("") === "https://");
    if (
      before.some(isJapaneseChar) &&
      (after.some(isJapaneseChar) || after.length === 0) &&
      !afterStartsUrl
    ) {
      found.push({ position: i, kind: "dash", hit: snippet(text, leftStart, rightEnd) });
      i = Math.max(rightEnd, i + 1);
      continue;
    }
    i += 1;
  }
  return found;
}

function parenHits(text: readonly string[], masked: readonly string[]): Hit[] {
  const opens: number[] = [];
  for (let index = 0; index < masked.length; index += 1) {
    const c = masked[index] ?? "";
    if (c === "（" || c === "(") {
      opens.push(index);
    } else if ((c === "）" || c === ")") && opens.length > 0) {
      opens.pop();
    }
  }
  const first = opens[0];
  if (first === undefined) {
    return [];
  }
  return [{ position: first, kind: "paren", hit: snippet(text, first, text.length) }];
}

function bannedHits(masked: readonly string[]): Hit[] {
  const found: Hit[] = [];
  for (const word of BANNED_WORDS) {
    const needle = charsOf(word);
    let from = 0;
    let position = findFrom(masked, from, needle);
    while (position !== undefined) {
      found.push({ position, kind: "banned-word", hit: word });
      from = position + needle.length;
      position = findFrom(masked, from, needle);
    }
  }
  return found;
}

function compareHits(a: Hit, b: Hit): number {
  if (a.position !== b.position) {
    return a.position - b.position;
  }
  return a.kind < b.kind ? -1 : a.kind > b.kind ? 1 : 0;
}

function isDash(c: string): boolean {
  return c === "\u2014" || c === "\u2015";
}

/** 見つけた違反と注意。 */
export class Findings {
  readonly violations: Finding[] = [];
  readonly warnings: Finding[] = [];

  /**
   * `words` は開発のリポジトリの目印の `[refs]` 節（公開版では `undefined`）。
   * 公開版に入る設定ファイルのコメントは英語だけで書くので、日本語を違反にする。
   */
  private readonly words: Words | undefined;

  constructor(words?: Words) {
    this.words = words;
  }

  /** 差分のファイルの変わった行を判定する。`lines` はファイルの行、`prose` は行番号から本文への対応。 */
  checkFile(file: ChangedFile, lines: readonly string[], prose: Prose): void {
    const document = isMarkdown(file.path);
    const configFile = isConfigFile(file.path) && !outsidePublic(file.path, this.words);
    for (const number of file.lines) {
      if (number < 1 || number > lines.length) {
        continue;
      }
      const text = prose.get(number);
      if (text === undefined) {
        continue;
      }
      const body = copyBody(text);
      // 幅は日本語の有無によらず、コメントの行すべてで見る。
      if (body === undefined && !document) {
        for (const hit of widthHits(lines[number - 1] ?? "", text)) {
          this.violations.push({
            path: file.path,
            line: number,
            kind: hit.kind,
            hit: hit.hit,
          });
        }
      }
      if (!hasJapanese(text)) {
        continue;
      }
      if (configFile) {
        const chars = charsOf(text);
        this.violations.push({
          path: file.path,
          line: number,
          kind: "config-ja",
          hit: snippet(chars, 0, chars.length),
        });
        continue;
      }
      if (body !== undefined) {
        // 写した区画は文体を判定しない。印の無い `｜` の行だけを違反にする。
        if (body.startsWith("｜") && !continuationIsMarked(prose, number)) {
          const chars = charsOf(text);
          this.violations.push({
            path: file.path,
            line: number,
            kind: "copy",
            hit: snippet(chars, 0, chars.length),
          });
        }
        continue;
      }
      const chars = charsOf(text);
      const heading =
        document && chars.find((c) => c !== " " && c !== "\t" && c !== "\n" && c !== "\r") === "#";
      for (const hit of checkLine(chars, !document, heading)) {
        this.violations.push({
          path: file.path,
          line: number,
          kind: hit.kind,
          hit: hit.hit,
        });
      }
      for (const hit of noteLine(chars)) {
        this.warnings.push({
          path: file.path,
          line: number,
          kind: hit.kind,
          hit: hit.hit,
        });
      }
    }
  }

  /**
   * 報告を書き、終了コードを返す。違反があれば1。注意は終了コードに効かない。
   * `listWarnings` が偽なら注意は1件ずつ出さず、件数だけを出す。
   */
  write(listWarnings = true): { readonly code: number; readonly text: string } {
    let text = "";
    for (const finding of this.violations) {
      text += `${"VIOLATION".padEnd(14)}${finding.kind.padEnd(14)}${finding.path}:${finding.line}  ${finding.hit}\n`;
    }
    if (listWarnings) {
      for (const finding of this.warnings) {
        text += `${"WARNING".padEnd(14)}${finding.kind.padEnd(14)}${finding.path}:${finding.line}  ${finding.hit}\n`;
      }
    }
    text += `${this.violations.length} violation(s), ${this.warnings.length} warning(s)\n`;
    return { code: this.violations.length === 0 ? 0 : 1, text };
  }
}
