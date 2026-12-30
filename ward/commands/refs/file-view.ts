// `refs` の各判定でファイルの読み込みと字句分けの結果を共有する。
//
// コードの走査ではBOMを除き、不正なUTF-8を置換する。公開版の走査ではBOMを残し、不正なUTF-8のファイルを除く。
// バイト列は共有し、字句などは復号結果が同じ場合にだけ共有する。
import { readFile } from "node:fs/promises";
import { join } from "node:path";

import { describeError } from "../../lib/json.ts";
import {
  type Lexeme,
  type Range,
  blankRanges,
  lex,
  lineStarts,
  testItemRanges,
} from "../../lib/rust-lex.ts";
import { isWhiteSpace, trimStartWhitespace } from "../../lib/ja-style-read.ts";
import { textLines } from "./data.ts";
import { type Marks, markedItems } from "./item-marks.ts";
import { type MarkedStrings, markedStrings, typescriptMarks } from "./marks.ts";
import { extOf, isToolCode, type Patterns, withoutCommentMarker } from "./patterns.ts";

/** ファイルのバイト列と、復号した文字列ごとの解析結果。 */
export class FileView {
  readonly path: string;
  private readonly root: string;
  private bytesPromise: Promise<Buffer> | undefined;
  private codePromise: Promise<string> | undefined;
  private strictPromise: Promise<string | undefined> | undefined;
  private readonly analyses: { readonly text: string; readonly source: SourceText }[] = [];

  constructor(root: string, path: string) {
    this.root = root;
    this.path = path;
  }

  /** 生のバイト列。 */
  read(): Promise<Buffer> {
    if (this.bytesPromise === undefined) {
      const full = join(this.root, this.path);
      this.bytesPromise = readFile(full).catch((error: unknown) => {
        throw new Error(`cannot read ${full}: ${describeError(error)}`, { cause: error });
      });
    }
    return this.bytesPromise;
  }

  /** UTF-8として読み、読めない部分は置き換える。BOMは行頭の判定をずらすので落とす。 */
  codeText(): Promise<string> {
    if (this.codePromise === undefined) {
      this.codePromise = this.strictText().then((strict) => {
        if (strict !== undefined) {
          return strict.startsWith("\uFEFF") ? strict.slice(1) : strict;
        }
        return this.read().then((bytes) => {
          const text = new TextDecoder("utf-8", { fatal: false, ignoreBOM: true }).decode(bytes);
          return text.startsWith("\uFEFF") ? text.slice(1) : text;
        });
      });
    }
    return this.codePromise;
  }

  /** UTF-8として読む。読めなければ `undefined`。BOMは残す。 */
  strictText(): Promise<string | undefined> {
    if (this.strictPromise === undefined) {
      this.strictPromise = this.read().then((bytes) => {
        try {
          return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes);
        } catch {
          return undefined;
        }
      });
    }
    return this.strictPromise;
  }

  /** 同じ文字列には同じ解析を返す。 */
  analysisOf(text: string): SourceText {
    for (const found of this.analyses) {
      if (found.text === text) {
        return found.source;
      }
    }
    const source = new SourceText(this.path, text);
    this.analyses.push({ text, source });
    return source;
  }

  async codeAnalysis(): Promise<SourceText> {
    return this.analysisOf(await this.codeText());
  }

  async strictAnalysis(): Promise<SourceText | undefined> {
    const text = await this.strictText();
    return text === undefined ? undefined : this.analysisOf(text);
  }
}

/** ファイルを復号した文字列。字句・印・行は必要になったときに求める。 */
export class SourceText {
  readonly path: string;
  readonly text: string;
  private readonly givenLexemes: readonly Lexeme[] | undefined;
  private charsValue: readonly string[] | undefined;
  private startsValue: readonly number[] | undefined;
  private linesValue: readonly string[] | undefined;
  private lexemesValue: readonly Lexeme[] | undefined;
  private lexError: unknown;
  private lexTried = false;
  private marksValue: Marks | undefined;
  private markedStringsValue: MarkedStrings | undefined;
  private markedValue: SourceText | undefined;
  private testsValue: SourceText | undefined;
  private toolValue:
    | { readonly source: SourceText; readonly errors: MarkedStrings["errors"] }
    | undefined;
  private typescriptValue: ReturnType<typeof typescriptMarks> | undefined;
  private markerLinesValue: ReadonlySet<number> | undefined;

  constructor(path: string, text: string, givenLexemes?: readonly Lexeme[]) {
    this.path = path;
    this.text = text;
    this.givenLexemes = givenLexemes;
  }

  /** 文字の並び（コードポイント）。 */
  chars(): readonly string[] {
    this.charsValue ??= Array.from(this.text);
    return this.charsValue;
  }

  /** 行の始まりの位置。 */
  lineStarts(): readonly number[] {
    this.startsValue ??= lineStarts(this.chars());
    return this.startsValue;
  }

  /** Rust の `str::lines` と同じ行。 */
  lines(): readonly string[] {
    this.linesValue ??= textLines(this.text);
    return this.linesValue;
  }

  /** 字句。閉じない文字列・コメントはエラー。 */
  lexemes(): readonly Lexeme[] {
    if (this.givenLexemes !== undefined) {
      return this.givenLexemes;
    }
    if (!this.lexTried) {
      this.lexTried = true;
      try {
        this.lexemesValue = lex(this.text);
      } catch (error) {
        this.lexError = error;
      }
    }
    if (this.lexError !== undefined) {
      throw new Error(
        `cannot read the Rust tokens of ${this.path}: ${describeError(this.lexError)}`,
        {
          cause: this.lexError,
        },
      );
    }
    return this.lexemesValue ?? [];
  }

  /** 印とその範囲。 */
  marks(): Marks {
    this.marksValue ??= markedItems(this.text, this.lexemes());
    return this.marksValue;
  }

  /** 印を付けた項目の文字列を空白にした読み。 */
  markedStrings(): MarkedStrings {
    this.markedStringsValue ??= markedStrings(this.text, this.lexemes(), this.marks());
    return this.markedStringsValue;
  }

  /** 印の文字列だけを空白にした読み。字句は元の字句から範囲の外だけを残す。 */
  marked(): SourceText {
    if (this.markedValue === undefined) {
      const marked = this.markedStrings();
      if (marked.stringRanges.length === 0) {
        this.markedValue = this;
      } else {
        this.markedValue = new SourceText(
          this.path,
          marked.text,
          filterLexemes(this.lexemes(), marked.stringRanges),
        );
      }
    }
    return this.markedValue;
  }

  /** `#[cfg(test)]` の付いた項目だけを空白にした読み。字句は元の字句から範囲の外だけを残す。 */
  tests(): SourceText {
    if (this.testsValue === undefined) {
      const ranges = testItemRanges(this.text, this.lexemes());
      if (ranges.length === 0) {
        this.testsValue = this;
      } else {
        this.testsValue = new SourceText(
          this.path,
          blankRanges(this.text, ranges),
          filterLexemes(this.lexemes(), ranges),
        );
      }
    }
    return this.testsValue;
  }

  /** 道具のコードの判定に使う読み（印の文字列とテストの項目を空白にする）と、印の誤り。 */
  measured(): { readonly source: SourceText; readonly errors: MarkedStrings["errors"] } {
    if (this.toolValue === undefined) {
      const marked = this.marked();
      const ranges = testItemRanges(marked.text, marked.lexemes());
      const source =
        ranges.length === 0
          ? marked
          : new SourceText(
              this.path,
              blankRanges(marked.text, ranges),
              filterLexemes(marked.lexemes(), ranges),
            );
      this.toolValue = { source, errors: this.markedStrings().errors };
    }
    return this.toolValue;
  }

  /** TypeScript の印を読む。 */
  typescriptMarked(): ReturnType<typeof typescriptMarks> {
    this.typescriptValue ??= typescriptMarks(this.text);
    return this.typescriptValue;
  }

  /** 書き出しが除く印の区画の行番号（1オリジン）。字句を読めなければ空集合。 */
  markerLines(patterns: Patterns): ReadonlySet<number> {
    if (this.markerLinesValue !== undefined) {
      return this.markerLinesValue;
    }
    const lines = new Set<number>();
    if (isToolCode(this.path) || extOf(this.path) !== "rust") {
      this.markerLinesValue = lines;
      return lines;
    }
    let lexemes: readonly Lexeme[];
    try {
      lexemes = this.lexemes();
    } catch {
      this.markerLinesValue = lines;
      return lines;
    }
    const chars = this.chars();
    const starts = this.lineStarts();
    for (const lexeme of lexemes) {
      if (lexeme.kind !== "comment" || !lexeme.text.startsWith("//")) {
        continue;
      }
      // 行頭のコメントだけ。コードの後ろのコメントは印の行ではない。
      const lineStart = starts[lexeme.line - 1] ?? 0;
      if (chars.slice(lineStart, lexeme.start).some((c) => !isWhiteSpace(c))) {
        continue;
      }
      const body = trimStartWhitespace(withoutCommentMarker(lexeme.text));
      if (patterns.markerOf(body) !== undefined || body.startsWith("｜")) {
        lines.add(lexeme.line);
      }
    }
    this.markerLinesValue = lines;
    return lines;
  }
}

/** 範囲に重なる字句を除く。空白にした文字の並びと同じ字句だけを残す。 */
export function filterLexemes(
  lexemes: readonly Lexeme[],
  ranges: readonly Range[],
): readonly Lexeme[] {
  if (ranges.length === 0) {
    return lexemes;
  }
  return lexemes.filter(
    (lexeme) => !ranges.some((range) => lexeme.start < range.end && lexeme.end > range.start),
  );
}
