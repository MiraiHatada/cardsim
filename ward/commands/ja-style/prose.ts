// コメント・本文の取り出しと、日本語の字の分類。
import type { Prose } from "../../lib/ja-style-read.ts";
import {
  charsOf,
  markdownProse,
  powershellProse,
  rustProse,
  splitWhitespace,
  tomlProse,
  typescriptProse,
  yamlProse,
} from "../../lib/ja-style-read.ts";

import { MARKDOWN, POWERSHELL, RUST, TOML, TYPESCRIPT, YAML, inList, suffix } from "./path.ts";

/** 日本語を含むか。 */
export function hasJapanese(text: string): boolean {
  return charsOf(text).some(isJapaneseChar);
}

/** 抜き出す部分の文。空白を1つに畳み、60文字を超えたら59文字と `…` にする。 */
export function snippet(text: readonly string[], start: number, end: number): string {
  const raw = text.slice(start, end).join("");
  const collapsed = splitWhitespace(raw).join(" ");
  const chars = charsOf(collapsed);
  if (chars.length <= 60) {
    return collapsed;
  }
  return `${chars.slice(0, 59).join("")}…`;
}

/** 行番号（1から）から、その行のコメント・本文への対応。コメントでない行は含まない。 */
export function proseByLine(path: string, lines: readonly string[]): Prose {
  const extension = suffix(path);
  if (inList(extension, RUST)) {
    return rustProse(lines);
  }
  if (inList(extension, POWERSHELL)) {
    return powershellProse(lines);
  }
  if (inList(extension, TYPESCRIPT)) {
    return typescriptProse(lines);
  }
  if (inList(extension, TOML)) {
    return tomlProse(lines);
  }
  if (inList(extension, YAML)) {
    return yamlProse(lines);
  }
  if (inList(extension, MARKDOWN)) {
    return markdownProse(lines);
  }
  return new Map();
}

/** 公式の文面を写した区画の行なら、その本文（行頭の空白と、続く `*` とその後の空白を除く）。 */
export function copyBody(text: string): string | undefined {
  let body = text;
  while (body.startsWith(" ") || body.startsWith("\t")) {
    body = body.slice(1);
  }
  if (body.startsWith("*")) {
    body = body.slice(1);
    while (body.startsWith(" ") || body.startsWith("\t")) {
      body = body.slice(1);
    }
  }
  return body.startsWith("《文面:") || body.startsWith("｜") ? body : undefined;
}

/** `number` 行の `｜` に、直前の印か続きの行があるか。 */
export function continuationIsMarked(prose: Prose, number: number): boolean {
  if (number <= 1) {
    return false;
  }
  const previous = prose.get(number - 1);
  if (previous === undefined) {
    return false;
  }
  const body = copyBody(previous);
  return body !== undefined && (body.startsWith("《文面:") || body.startsWith("｜"));
}

/** 日本語の字か。 */
export function isJapaneseChar(c: string): boolean {
  const code = c.codePointAt(0) ?? 0;
  return (
    c === "々" ||
    c === "〆" ||
    c === "〇" ||
    (code >= 0x3041 && code <= 0x30fa) ||
    (code >= 0x30fc && code <= 0x30ff) ||
    (code >= 0x3400 && code <= 0x4dbf) ||
    (code >= 0x4e00 && code <= 0x9fff) ||
    (code >= 0xf900 && code <= 0xfaff) ||
    (code >= 0xff66 && code <= 0xff9f)
  );
}

/** 漢字。CJK統合漢字（拡張A・互換）と繰り返しの「々」。かなと記号は含めない。 */
export function isKanji(c: string): boolean {
  const code = c.codePointAt(0) ?? 0;
  return (
    c === "々" ||
    (code >= 0x3400 && code <= 0x4dbf) ||
    (code >= 0x4e00 && code <= 0x9fff) ||
    (code >= 0xf900 && code <= 0xfaff)
  );
}
