// `pnpm ward refs` の正規表現と、1行ずつの判定。
//
// Rust の `regex` の `\b` は Unicode の語の境界で、`\d` は Unicode の数字（`\p{Nd}`）、`\s` は Unicode の White_Space。
// JavaScript の `\b`・`\d` はASCIIだけ、`\s` はU+FEFFを含みU+0085を含まないので、判定ごとに名前を付けた集合で明示する。
// `\b` は `WORD_START`・`WORD_END` の見回し（Rust の `\w` と同じ文字の集合）で書く。
// ASCIIの語の境界が要る所（公開版で使わない語）は `ASCII_BOUNDARY_START`・`ASCII_BOUNDARY_END` を使う。
// JavaScript の `u` フラグの `\b` はASCIIの境界でもあるが、ここでは読み手に分かるよう見回しで書く。
import { isLabCrate } from "../../lib/crates.ts";
import { DEVELOPMENT_MARK } from "../../lib/devrepo.ts";
import { trimStartWhitespace } from "../../lib/ja-style-read.ts";
import { charAt, charBefore } from "./data.ts";
import type { Words } from "./words-read.ts";

/** 言語の種類。コメントの本文の読み方が変わる。 */
export type Ext = "rust" | "typescript" | "other";

/** パスの拡張子から言語の種類を決める。 */
export function extOf(path: string): Ext {
  const extension = extensionOf(path);
  if (extension === "rs") {
    return "rust";
  }
  if (extension === "ts") {
    return "typescript";
  }
  return "other";
}

/** 拡張子（小文字）。無ければ空。 */
export function extensionOf(path: string): string {
  const slash = path.lastIndexOf("/");
  const dot = path.lastIndexOf(".");
  if (dot <= slash) {
    return "";
  }
  return path.slice(dot + 1).toLowerCase();
}

/** Unicode の White_Space（Rust の `\s` と同じ）。 */
const WHITESPACE_CODE_POINTS =
  "\\u0009-\\u000d\\u0020\\u0085\\u00a0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000";
/** Unicode の数字（Rust の `\d` と同じ `\p{Nd}`）。 */
const DIGITS = String.raw`\p{Nd}`;
/** Rust の `\w` と同じ文字の集合。 */
const WORD = String.raw`[\p{Alphabetic}\p{M}\p{Nd}\p{Pc}\p{Join_Control}]`;
/** Unicode の語の境界の前側。 */
const WORD_START = `(?<!${WORD})`;
/** Unicode の語の境界の後ろ側。 */
const WORD_END = `(?!${WORD})`;
/** Rust の `\w` と同じ文字1つ。 */
const WORD_CHAR = new RegExp(`^${WORD}$`, "u");
/** ASCIIの語の境界の前側。 */
const ASCII_BOUNDARY_START = "(?<![A-Za-z0-9_])";
/** ASCIIの語の境界の後ろ側。 */
const ASCII_BOUNDARY_END = "(?![A-Za-z0-9_])";

// ward-ignore refs: 正規の文書のディレクトリ
/** 正規の文書のディレクトリ。公開版のツリーの形そのものなので、`.devrepo` の語ではなくコードの定数。
 * `doc-path` の語は内部のディレクトリの部分だけを持ち、この定数と組み合わせて正規表現にする。 */
export const CANONICAL_DIRECTORY = "docs/";
/** 正規の文書の報告の区分（末尾の `/` を除いたディレクトリ名）。 */
export const CANONICAL_AREA = CANONICAL_DIRECTORY.replace(/\/$/u, "");

/** 正規のディレクトリの外にある正規の文書。 */
export const CANONICAL_OTHER_DOCUMENTS: readonly string[] = ["crates/kamo/spec.md"];

/** 参照の検査の正規表現。 */
export class Patterns {
  readonly linePatterns: readonly (readonly [string, RegExp])[];
  private readonly docPathPattern: RegExp;
  private readonly docNames: ReadonlySet<string>;
  private readonly docNameLengths: readonly number[];
  readonly commentDate: RegExp;
  readonly badFileName: RegExp;
  readonly anchorRef: RegExp;
  readonly anchorDef: RegExp;
  readonly nameLineDef: RegExp;
  readonly cardPair: RegExp;
  readonly oldCardPair: RegExp;
  readonly jp: RegExp;
  readonly stringLiteral: RegExp;
  readonly marker: RegExp;
  readonly statsTail: RegExp;
  readonly tag: RegExp;
  readonly cardName: RegExp;
  readonly cardPairName: RegExp;
  readonly whitespace: RegExp;
  readonly codeSpan: RegExp;
  /** 公開版で使わない語（語が無ければ `undefined`）。 */
  private readonly avoidedWord: RegExp | undefined;
  /** 公開版で使わない語のうち大文字と小文字を区別しないもの（境界は `hasAvoidedWord` が見る）。 */
  private readonly avoidedWordCaseless: RegExp | undefined;
  /** タグがあるか（`tag` は `g` フラグを持つので、`test` に使わない）。 */
  private readonly tagTest: RegExp;

  /**
   * `words` は `.devrepo` の `[refs]` の節から読んだ語。
   * 公開版の形（語が無い）では、語を使う判定の正規表現（タスク番号・内部のパス・作業の単位）を作らない。
   * 正規の文書のディレクトリは語ではないので、どちらの形でも `doc` の判定を作る。`docNames` は文書のファイル名。
   */
  constructor(words: Words | undefined, docNames: readonly string[]) {
    const linePatterns: [string, RegExp][] = [];
    if (words !== undefined) {
      linePatterns.push([
        "task",
        new RegExp(`${WORD_START}(${words.taskAreas.join("|")})-${DIGITS}+${WORD_END}`, "u"),
      ]);
    }
    linePatterns.push(
      ["decision", new RegExp(`${WORD_START}D${DIGITS}{1,3}${WORD_END}`, "u")],
      ["issue", new RegExp(`${WORD_START}I-${DIGITS}{2,3}${WORD_END}`, "u")],
      ["check", new RegExp(`${WORD_START}Q${DIGITS}{1,3}${WORD_END}`, "u")],
    );
    const docPath =
      words === undefined ? CANONICAL_DIRECTORY : `${words.docPath}|${CANONICAL_DIRECTORY}`;
    this.docPathPattern = new RegExp(docPath, "u");
    this.docNames = new Set(docNames);
    this.docNameLengths = [...new Set(docNames.map((name) => name.length))];
    if (words !== undefined) {
      linePatterns.push([
        "batch",
        new RegExp(
          `${WORD_START}W[1-5]a?${WORD_END}|${words.batchWords.join("|")}|past[-_]w${DIGITS}`,
          "u",
        ),
      ]);
    }
    this.linePatterns = linePatterns;
    this.commentDate = new RegExp(
      `${WORD_START}20${DIGITS}${DIGITS}-${DIGITS}{2}-${DIGITS}{2}${WORD_END}`,
      "u",
    );
    // ファイル名の判定は大文字と小文字を区別しない。
    this.badFileName = new RegExp(
      `(^|_)(rest|more|bulk|writable|past_sets?)(_|\\.rs$)|past_w${DIGITS}|[a-z]${DIGITS}+(_[a-z]+)?\\.rs$`,
      "iu",
    );
    this.anchorRef = new RegExp(`\\[(rule|fact|kamo):([a-z0-9][a-z0-9.-]*)\\]`, "gu");
    this.anchorDef = new RegExp(
      `^[${WHITESPACE_CODE_POINTS}]*- \\[(rule|fact):([a-z0-9][a-z0-9.-]*)\\]`,
      "u",
    );
    // 言語仕様は、節の頭に名前だけを code で囲んだ行を置いて項目を定義する（`` `[kamo:values]` ``）。
    this.nameLineDef = new RegExp(
      `^\`\\[(kamo):([a-z0-9][a-z0-9.-]*)\\]\`[${WHITESPACE_CODE_POINTS}]*$`,
      "u",
    );
    this.cardPair = new RegExp(`\\(card:(${DIGITS}{8})\\)`, "gu");
    this.oldCardPair = new RegExp(`』\\(${DIGITS}{8}\\)`, "u");
    this.jp = /[\u3040-\u30ff\u3400-\u9fff\uff66-\uff9f]/u;
    this.stringLiteral = /"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'/gu;
    this.marker = new RegExp(`^《文面:(${DIGITS}{8})》`, "u");
    this.statsTail = new RegExp(`^ (${DIGITS}+コスト [^${WHITESPACE_CODE_POINTS}]+|クレスト)`, "u");
    this.tag = /<[^>]*>/gu;
    this.cardName = new RegExp(`『(?:『[^』]*』|[^『』])*』(\\(card:${DIGITS}{8}\\))?`, "gu");
    this.cardPairName = new RegExp(`『(?:『[^』]*』|[^『』])*』\\(card:${DIGITS}{8}\\)`, "gu");
    this.whitespace = new RegExp(`[${WHITESPACE_CODE_POINTS}]`, "gu");
    this.codeSpan = /`[^`]*`/gu;
    this.tagTest = /<[^>]*>/u;
    if (words === undefined) {
      this.avoidedWord = undefined;
      this.avoidedWordCaseless = undefined;
    } else {
      this.avoidedWord = new RegExp(
        `${ASCII_BOUNDARY_START}(?:${words.avoidedWordsAscii.join("|")})${ASCII_BOUNDARY_END}|` +
          `${ASCII_BOUNDARY_START}${words.avoidedWordDotted}(?:$|[^A-Za-z0-9_])|` +
          words.avoidedWordsJapanese.join("|"),
        "u",
      );
      this.avoidedWordCaseless = new RegExp(words.avoidedWordsCaseless.join("|"), "giu");
    }
  }

  /** タグがあるか。 */
  hasTag(text: string): boolean {
    return this.tagTest.test(text);
  }

  /**
   * 公開版で使わない語があるか。語が無ければ常に false（語の検査をしない）。
   *
   * 日本語に続けて書くことが多いので、英字の境界はASCIIで判定する。大文字小文字を区別しない語は、一致した後で前後をASCIIの語の文字で確かめる。
   * `i` フラグを付けた `[A-Za-z]` は `U+017F`・`U+212A` にも一致するため。
   */
  hasAvoidedWord(text: string): boolean {
    if (this.avoidedWord === undefined || this.avoidedWordCaseless === undefined) {
      return false;
    }
    if (this.avoidedWord.test(text)) {
      return true;
    }
    for (const found of text.matchAll(this.avoidedWordCaseless)) {
      const start = found.index;
      const end = start + found[0].length;
      if (asciiWordBoundary(text, start, end)) {
        return true;
      }
    }
    return false;
  }

  /** 公開版で使わない語がある行の番号（1から）。 */
  avoidedWordLines(text: string): readonly number[] {
    if (this.avoidedWord === undefined) {
      return [];
    }
    const lines = text.split("\n");
    const out: number[] = [];
    for (let index = 0; index < lines.length; index += 1) {
      if (this.hasAvoidedWord(lines[index] ?? "")) {
        out.push(index + 1);
      }
    }
    return out;
  }

  /** リポジトリのファイルの一覧から、ルートと内部の文書と正規の文書のファイル名を読み、`doc` の判定に使う。READMEは除く。
   * 公開版の形（語が無い）では正規の文書のファイル名だけを読む（ルートと内部の文書の名指しは語を使う判定）。 */
  static fromFiles(files: readonly string[], words: Words | undefined): Patterns {
    const docNames = files
      .filter((path) => {
        const extension = extensionOf(path);
        const slash = path.lastIndexOf("/");
        const inPlace =
          path.startsWith(CANONICAL_DIRECTORY) ||
          (words !== undefined && (slash < 0 || path.startsWith(words.internalDirectory)));
        return (
          extension === "md" && inPlace && path !== "README.md" && !path.endsWith("/README.md")
        );
      })
      .map((path) => path.slice(path.lastIndexOf("/") + 1));
    docNames.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
    return new Patterns(words, [...new Set(docNames)]);
  }

  /** コードの行に見る内部への参照の種類。当てはまらなければ空。 */
  internalReferenceKinds(line: string, ext: Ext): readonly string[] {
    const kinds = [...this.lineReferenceKinds(line)];
    if (this.commentDate.test(commentText(line, ext))) {
      kinds.push("date");
    }
    return kinds;
  }

  /** コメントの中の日付を除いた、内部への参照の種類。 */
  lineReferenceKinds(line: string): readonly string[] {
    const kinds: string[] = [];
    let docAdded = false;
    const addDoc = (): void => {
      if (!docAdded && this.hasDocReference(line)) {
        docAdded = true;
        kinds.push("doc");
      }
    };
    for (const [kind, pattern] of this.linePatterns) {
      if (kind === "batch") {
        addDoc();
      }
      if (pattern.test(line)) {
        kinds.push(kind);
      }
    }
    addDoc();
    return kinds;
  }

  /** `doc` の判定。内部の場所のパスか、一覧にある文書のファイル名。 */
  hasDocReference(line: string): boolean {
    if (this.docPathPattern.test(line)) {
      return true;
    }
    if (this.docNames.size === 0 || !/\.md/iu.test(line)) {
      return false;
    }
    for (const found of line.matchAll(/\.md/giu)) {
      const end = found.index + found[0].length;
      const after = charAt(line, end);
      if (after !== undefined && WORD_CHAR.test(after)) {
        continue;
      }
      for (const length of this.docNameLengths) {
        const start = end - length;
        if (start < 0) {
          continue;
        }
        if (!this.docNames.has(line.slice(start, end))) {
          continue;
        }
        const before = charBefore(line, start);
        if (before === undefined || !WORD_CHAR.test(before)) {
          return true;
        }
      }
    }
    return false;
  }

  /** 行コメントの本文（記号の後の空白を除く）。コメントの行でなければ `undefined`。 */
  commentBody(line: string, ext: Ext): string | undefined {
    const text = trimStartWhitespace(line);
    if (ext === "rust" || ext === "typescript") {
      for (const marker of ["///", "//!", "//"]) {
        if (text.startsWith(marker)) {
          return trimStartWhitespace(text.slice(marker.length));
        }
      }
      return undefined;
    }
    if (text.startsWith("#")) {
      return trimStartWhitespace(text.slice(1));
    }
    return undefined;
  }

  /** `《文面:id》` で始まる行の、id と後ろの文。 */
  markerOf(body: string): { readonly id: string; readonly after: string } | undefined {
    const found = this.marker.exec(body);
    if (found === null) {
      return undefined;
    }
    const id = found[1];
    if (id === undefined) {
      return undefined;
    }
    return { id, after: body.slice(found[0].length) };
  }

  /** 行の中の `[rule:…]`・`[fact:…]`・`[kamo:…]` の名前。 */
  anchorRefs(line: string): readonly (readonly [string, string])[] {
    if (!line.includes("[")) {
      return [];
    }
    const out: [string, string][] = [];
    for (const found of line.matchAll(this.anchorRef)) {
      const kind = found[1];
      const name = found[2];
      if (kind !== undefined && name !== undefined) {
        out.push([kind, name]);
      }
    }
    return out;
  }

  /** 正規の文書の項目の定義。箇条書きの頭の名前か、名前だけを code で囲んだ行。 */
  definition(line: string): readonly [string, string] | undefined {
    for (const pattern of [this.anchorDef, this.nameLineDef]) {
      const found = pattern.exec(line);
      if (found === null) {
        continue;
      }
      const kind = found[1];
      const name = found[2];
      if (kind !== undefined && name !== undefined) {
        return [kind, name];
      }
    }
    return undefined;
  }

  /** 行の中の `(card:id)` の、`(card:` の位置と id。 */
  cardPairs(line: string): readonly (readonly [number, string])[] {
    if (!line.includes("(card:")) {
      return [];
    }
    const out: [number, string][] = [];
    for (const found of line.matchAll(this.cardPair)) {
      const id = found[1];
      if (id !== undefined) {
        out.push([found.index, id]);
      }
    }
    return out;
  }

  /** カード名ではない二重かぎ括弧（『』）が残るか。 */
  doubleCornerBrackets(line: string): boolean {
    const rest = line.replace(this.codeSpan, "");
    const stripped = rest.replace(this.cardPairName, "");
    return stripped.includes("『") || stripped.includes("』");
  }
}

/** 行コメントの記号から後ろの文。コメントが無ければ空。 */
function commentText(line: string, ext: Ext): string {
  const marker = ext === "rust" || ext === "typescript" ? "//" : "#";
  const index = line.indexOf(marker);
  return index < 0 ? "" : line.slice(index);
}

/** 行頭のコメント記号を除く。書き出しの並びと同じく、`///`・`//!`・`//`・`#` を落とす。 */
export function withoutCommentMarker(line: string): string {
  const text = trimStartWhitespace(line);
  for (const marker of ["///", "//!", "//", "#"]) {
    if (text.startsWith(marker)) {
      return text.slice(marker.length);
    }
  }
  return text;
}

// --- ファイルの分類 ----------------------------------------------------------

/** コードとして見る拡張子（`.rs`・`.py`・`.ps1`・`.toml`・`.ts`）。 */
export function isCodeFile(path: string): boolean {
  const extension = extensionOf(path);
  return ["rs", "py", "ps1", "toml", "ts"].includes(extension);
}

/** コードとして数えるファイル（`crates`・`tools`・`ward` の下のコード。`-lab` の crate を除く）。 */
export function codeFiles(listed: readonly string[]): readonly string[] {
  const places = ["crates/", "tools/", "ward/"];
  return listed.filter(
    (path) =>
      places.some((place) => path.startsWith(place)) && !isLabCrate(path) && isCodeFile(path),
  );
}

/** 一覧のうち、正規の文書。正規の文書のディレクトリの下の `.md`（下のディレクトリも含む）と、言語仕様の文書。 */
export function canonicalDocuments(listed: readonly string[]): readonly string[] {
  return listed.filter(
    (path) =>
      (path.startsWith(CANONICAL_DIRECTORY) && extensionOf(path) === "md") ||
      CANONICAL_OTHER_DOCUMENTS.includes(path),
  );
}

/** 道具のコード（`ward/…`）。 */
export function isToolCode(path: string): boolean {
  return path.startsWith("ward/");
}

/** 書き出しが注釈とカード名を落とすデッキ（`fixtures/decks/…` の `.damo`）。 */
export function isDeck(path: string): boolean {
  return path.startsWith("fixtures/decks/") && extensionOf(path) === "damo";
}

/** 区分：`crates/foo/…` なら `crates/foo`、`fixtures/decks/x.json` なら `fixtures/decks`。 */
export function areaOf(path: string): string {
  const parts = path.split("/");
  if (parts.length >= 3) {
    return `${parts[0] ?? ""}/${parts[1] ?? ""}`;
  }
  return parts[0] ?? "";
}

/**
 * 公開版に入らないパス。公開版の書き出しが落とすパスの分類と同じ範囲にし、どちらかを変えたらもう一方も直す。
 *
 * 内部の文書のディレクトリとルートの内部の文書は `.devrepo` から読む語。
 * 語が無ければ、その2つを除いた固定の場所だけを見る（公開版の形にはその2つが無い）。
 */
export function outsidePublic(path: string, words: Words | undefined): boolean {
  return (
    (words !== undefined &&
      (path.startsWith(words.internalDirectory) ||
        words.rootDocuments.some((name) => path === name) ||
        words.privateDirectories.some((directory) => path.startsWith(directory)))) ||
    isLabCrate(path) ||
    path.startsWith("tools/") ||
    (path.startsWith(".github/") && !path.startsWith(".github/workflows/")) ||
    readsFetchedData(path) ||
    path === ".ignore" ||
    path === "zaako.config.json" ||
    path === "zaako.models.json" ||
    path === DEVELOPMENT_MARK
  );
}

/** `tests/` の下で、ファイルか親のディレクトリの名前が取得・撮影のデータを読むテストの接頭辞で始まる。公開版の書き出しは、この形のテストを落とす。 */
export function readsFetchedData(path: string): boolean {
  const parts = path.split("/");
  const tests = parts.indexOf("tests");
  if (tests < 0) {
    return false;
  }
  return parts
    .slice(tests + 1)
    .some((part) => part.startsWith("fetched_") || part.startsWith("captured_"));
}

// --- 公開版で使わない語 ------------------------------------------------------

/** `start..end` の前後がASCIIの語の境界か。 */
function asciiWordBoundary(text: string, start: number, end: number): boolean {
  const before = Array.from(text.slice(0, start)).at(-1);
  const after = Array.from(text.slice(end))[0];
  return (
    (before === undefined || !isAsciiWordChar(before)) &&
    (after === undefined || !isAsciiWordChar(after))
  );
}

/** ASCIIの語の文字か（`i` フラグを通さない）。 */
function isAsciiWordChar(c: string): boolean {
  return (c >= "a" && c <= "z") || (c >= "A" && c <= "Z") || (c >= "0" && c <= "9") || c === "_";
}

/** 正規表現に埋め込む文字列の特殊文字をエスケープする。 */
export function regexEscape(text: string): string {
  return RegExp.escape(text);
}

/** Rust の `char::is_alphanumeric` と同じ文字（Alphabetic か Numeric）。 */
const ALPHANUMERIC = /^[\p{Alphabetic}\p{N}]$/u;

/** Rust の `char::is_alphanumeric` と同じか。 */
export function isAlphanumericChar(c: string): boolean {
  return ALPHANUMERIC.test(c);
}
