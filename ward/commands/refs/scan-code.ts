// 道具のコードを走査し、内部への参照・カード名・印の誤りを数える。
// TypeScript は字句に分けず、行をそのまま照らす。

import { mapLimit } from "../../lib/parallel.ts";
import { isWhiteSpace, trimStartWhitespace } from "../../lib/ja-style-read.ts";
import { type Lexeme } from "../../lib/rust-lex.ts";
import { checkContinuation, checkMarker, type NameMatcher } from "./check-cards.ts";
import { copyIsCounted } from "./copy.ts";
import { type Cards, type Stats, textLines } from "./data.ts";
import type { SourceText } from "./file-view.ts";
import { type MarkError } from "./item-marks.ts";
import { type Corpora, type Loader } from "./load.ts";
import { areaOf, extOf, isToolCode, type Patterns } from "./patterns.ts";
import type { Shape } from "./refs.ts";
import type { Results } from "./report.ts";
import { FINGERPRINTS_TEST, ToolStrings } from "./scan-public.ts";

// --- 1・5・6・8・9：コード ----------------------------------------------------

/** コード（`codeFiles` が選んだ `files`）を数える。写しは `scanPublicFiles` が丸ごと見る。 */
export async function scanCode(
  loader: Loader,
  files: readonly string[],
  shape: Shape,
  patterns: Patterns,
  matcher: NameMatcher,
  cards: Cards,
  stats: Stats,
  corpora: Corpora,
  results: Results,
): Promise<void> {
  const sources = await mapLimit(files, 32, async (file) => loader.code(file));
  const toolStrings = new ToolStrings(patterns, matcher);
  for (let index = 0; index < files.length; index += 1) {
    const file = files[index] ?? "";
    const source = sources[index] ?? "";
    const area = areaOf(file);
    for (const counts of [
      results.counts,
      results.copyCounts,
      results.nameCounts,
      results.stringNameCounts,
    ]) {
      counts.ensure(area);
    }
    const ext = extOf(file);
    const name = file.slice(file.lastIndexOf("/") + 1);
    if (patterns.badFileName.test(name)) {
      results.counts.add(area, 1);
      results.hits.push({ at: file, area, text: "file name" });
    }
    const base = loader.view(file).analysisOf(source);
    if (ext === "typescript") {
      // TypeScript は字句に分けない。印が除く1行（JSDoc を飛ばした次の行）のほかは、全部の行を判定1と判定8で照らす。
      // カード名はコメントか文字列かを問わず公開版に残るので、行のどこにあっても数える。
      const measured = base.typescriptMarked();
      results.failures.push(...prefixErrors(file, measured.errors));
      results.failures.push(
        ...unusedTypescriptMarks(shape, file, measured, patterns, matcher, corpora),
      );
      const lines = textLines(measured.text);
      for (let lineIndex = 0; lineIndex < lines.length; lineIndex += 1) {
        const at = `${file}:${lineIndex + 1}`;
        const line = lines[lineIndex] ?? "";
        const kinds = typescriptLineKinds(patterns, line);
        if (kinds.length > 0) {
          results.counts.add(area, 1);
          results.hits.push({ at, area, text: kinds.join(",") });
        }
        const bare = matcher.hits(patterns, line);
        if (bare.length > 0) {
          results.nameCounts.add(area, 1);
          results.nameHits.push({ at, area: `name:${area}`, text: bare.join(", ") });
        }
      }
      continue;
    }
    results.failures.push(...unusedMarkFailures(shape, file, base, patterns, matcher, corpora));
    // 検査のパターンそのものとテストの入力は、判定の対象にしない。
    const measured = measuredSource(file, base);
    results.failures.push(...measured.failures);
    const textSource = measured.source;

    let rustLexemes: readonly Lexeme[] | undefined;
    if (ext === "rust") {
      rustLexemes = textSource.lexemes();
    }
    let comments: ReadonlyMap<number, string> | undefined;
    if (rustLexemes !== undefined) {
      comments = rustCommentBodies(textSource.chars(), textSource.lineStarts(), rustLexemes);
    }
    const dates = new Set<number>();
    if (rustLexemes !== undefined) {
      for (const lexeme of rustLexemes) {
        if (
          lexeme.kind === "comment" &&
          lexeme.text.startsWith("//") &&
          patterns.commentDate.test(lexeme.text)
        ) {
          dates.add(lexeme.line);
        }
      }
    }
    const hasComments = comments !== undefined;
    const strings: [number, string][] = [];
    if (rustLexemes !== undefined) {
      for (const lexeme of rustLexemes) {
        if (lexeme.kind !== "string") {
          continue;
        }
        const body = stringBody(lexeme.text);
        if (body !== undefined) {
          strings.push([lexeme.line, body]);
        }
      }
    }
    let previousMarked = false;
    const lines = textSource.lines();
    const testStart = ext === "rust" ? sourceTestStart(file, lines) : undefined;
    for (let lineIndex = 0; lineIndex < lines.length; lineIndex += 1) {
      const line = lines[lineIndex] ?? "";
      const number = lineIndex + 1;
      const at = `${file}:${number}`;
      let kinds: readonly string[];
      if (hasComments) {
        kinds = patterns.lineReferenceKinds(line);
        if (dates.has(number)) {
          kinds = [...kinds, "date"];
        }
      } else {
        kinds = patterns.internalReferenceKinds(line, ext);
      }
      if (kinds.length > 0) {
        results.counts.add(area, 1);
        results.hits.push({ at, area, text: kinds.join(",") });
      }
      const inTest = isTestPath(file) || (testStart !== undefined && number >= testStart);
      for (const [kind, anchorName] of patterns.anchorRefs(line)) {
        results.refs.push([at, `${kind}:${anchorName}`, inTest]);
      }
      for (const [start, id] of patterns.cardPairs(line)) {
        results.pairs.push({ at, before: line.slice(0, start), id });
      }

      const body = hasComments ? comments?.get(number) : patterns.commentBody(line, ext);
      let marked = false;
      if (body !== undefined) {
        const marker = patterns.markerOf(body);
        if (marker !== undefined) {
          marked = true;
          checkMarker(shape, patterns, cards, stats, at, marker.id, marker.after, results.failures);
        } else if (body.startsWith("｜")) {
          checkContinuation(shape, previousMarked, at, results.failures);
        } else {
          const bare = matcher.hits(patterns, body);
          if (bare.length > 0) {
            results.nameCounts.add(area, 1);
            results.nameHits.push({ at, area: `name:${area}`, text: bare.join(", ") });
          }
        }
        previousMarked = marked || body.startsWith("｜");
      } else {
        previousMarked = false;
      }

      // Rust 以外の道具の文字列も、カード名の検査だけ行で見る（TypeScript は上で行ごと見た）。
      if (ext === "other" && isToolCode(file)) {
        toolStrings.scanLine(line, at, area, results);
      }
    }

    // Rust の道具の文字列は、字句ごとに1度だけカード名を見る。
    if (isToolCode(file)) {
      for (const [line, inner] of strings) {
        toolStrings.scanText(inner, `${file}:${line}`, area, results);
      }
    }
  }
}

/**
 * TypeScript の1行の判定1の種類。日付は `//` の後ろだけを見る。
 *
 * `/* … *\/` の中の日付は見落とす。TypeScript は字句に分けずに行で見るので、コメントの始まりを区別しない。
 */
function typescriptLineKinds(patterns: Patterns, line: string): readonly string[] {
  const kinds = [...patterns.lineReferenceKinds(line)];
  const comment = line.indexOf("//");
  if (comment >= 0 && patterns.commentDate.test(line.slice(comment))) {
    kinds.push("date");
  }
  return kinds;
}

/** 判定に使うソース。 */
interface MeasuredSource {
  /** 判定に使うソース。 */
  readonly source: SourceText;
  /** 印の誤り。`ファイル:行: 理由` の形にする。 */
  readonly failures: readonly string[];
}

/**
 * 判定に使うソースを作る。道具のコードは、印を付けた項目の文字列と `#[cfg(test)]` の付いた項目を空白にする。
 * フィンガープリントのテストは印の文字列だけを空白にする。
 *
 * 印は、この検査自身が読む入力と検査のパターンに付ける。ほかの文字列は検査する。
 */
function measuredSource(file: string, base: SourceText): MeasuredSource {
  if (file === FINGERPRINTS_TEST) {
    return {
      source: base.marked(),
      failures: prefixErrors(file, base.markedStrings().errors),
    };
  }
  if (!isToolCode(file)) {
    return { source: base, failures: [] };
  }
  const measured = base.measured();
  return { source: measured.source, failures: prefixErrors(file, measured.errors) };
}

/** 印の誤りを `ファイル:行: 理由` にする。 */
function prefixErrors(file: string, errors: readonly MarkError[]): readonly string[] {
  return errors.map((error) => `${file}:${error.line}: ${error.message}`);
}

/**
 * 外しても結果の変わらない印を報告する。
 *
 * 印の範囲の文字列のどれも、印が無ければ数えられるものでなければ、要らない印。
 * 数えるもの：内部への参照、正規の文書の項目の名前、カードの対、公式の文面の写し、道具の文字列のカード名、公開版で使わない語。
 */
function unusedMarkFailures(
  shape: Shape,
  file: string,
  base: SourceText,
  patterns: Patterns,
  matcher: NameMatcher,
  corpora: Corpora,
): readonly string[] {
  if (shape === "public") {
    // 公開版のツリーは開発の形の印をそのまま持つ。開発の文書の名前で要否を決めると、開発の形で要る印を公開版で要らないと言ってしまう。
    return [];
  }
  const tool = isToolCode(file);
  const used = tool || file === FINGERPRINTS_TEST;
  const failures: string[] = [];
  const lexemes = base.lexemes();
  const marks = base.marks();
  // 印が効くファイルの誤りは `blankMarkedStrings` が報告する。効かないファイルでも、書き方の誤りは黙って通さない。
  if (!used) {
    for (const error of marks.errors) {
      failures.push(`${file}:${error.line.toString()}: ${error.message}`);
    }
  }
  const testItems = tool && marks.items.length > 0 ? base.tests().text : undefined;
  for (const item of marks.items) {
    const strings: string[] = [];
    for (const lexeme of lexemes) {
      if (lexeme.kind === "string" && lexeme.start >= item.start && lexeme.end <= item.end) {
        const body = stringBody(lexeme.text);
        if (body !== undefined) {
          strings.push(body);
        }
      }
    }
    if (strings.length === 0) {
      // 文字列の無い印は `blankMarkedStrings` が報告する。
      continue;
    }
    if (!used) {
      failures.push(
        `${file}:${item.line}: the mark does not blank any string in this file; remove it`,
      );
      continue;
    }
    // 道具のコードの `#[cfg(test)]` の項目は、内部への参照の検査では丸ごと外れる。
    // 公開の語の検査はテストも読むので、そこだけは印に意味がある。
    const insideTest = testItems !== undefined && isInsideTest(testItems, item.start, item.end);
    const needed = strings.some((body) =>
      stringNeedsMark(body, insideTest, tool, patterns, matcher, corpora),
    );
    if (!needed) {
      failures.push(`${file}:${item.line}: the mark excludes no counted string; remove it`);
    }
  }
  return failures;
}

/** 印の範囲が、空白にしたテストの項目の中にあるか。 */
function isInsideTest(testItems: string, start: number, end: number): boolean {
  const text = Array.from(testItems);
  // 印の行はテストの項目の外にあるので、次の行から見る。
  let contentStart = end;
  for (let index = start; index < text.length; index += 1) {
    if (text[index] === "\n") {
      contentStart = index + 1;
      break;
    }
  }
  const content = text.slice(contentStart, end);
  return content.length > 0 && content.every((c) => c === " " || c === "\n");
}

/** 文字列が、印を外さなければ数えられるものか。 */
function stringNeedsMark(
  body: string,
  insideTest: boolean,
  tool: boolean,
  patterns: Patterns,
  matcher: NameMatcher,
  corpora: Corpora,
): boolean {
  // 写しは、丸ごとの並びと同じ比べ方で見る。
  if (copyIsCountedIn(body, patterns, corpora)) {
    return true;
  }
  if (insideTest) {
    return patterns.hasAvoidedWord(body);
  }
  if (
    patterns.lineReferenceKinds(body).length > 0 ||
    patterns.anchorRefs(body).length > 0 ||
    patterns.cardPairs(body).length > 0
  ) {
    return true;
  }
  if (tool && matcher.namesIn(body).length > 0) {
    return true;
  }
  return patterns.hasAvoidedWord(body);
}

/**
 * カードの文面と、`--copy-length` 文字以上の一致があるか。
 *
 * 用語集・キーワード・FAQの写しは印で外せない（書き出しは印を読まずに照らして止まる）ので、印が要る理由に数えない。
 */
function copyIsCountedIn(text: string, patterns: Patterns, corpora: Corpora): boolean {
  return corpora.cards !== undefined && copyIsCounted(text, patterns, corpora.cards);
}

/** 除く1行（JSDoc を飛ばした次の行）に数えるものが無い TypeScript の印を報告する。 */
function unusedTypescriptMarks(
  shape: Shape,
  file: string,
  measured: {
    readonly items: readonly {
      readonly line: number;
      readonly reason: string;
      readonly text: string;
    }[];
  },
  patterns: Patterns,
  matcher: NameMatcher,
  corpora: Corpora,
): readonly string[] {
  if (shape === "public") {
    // 公開版のツリーは開発の形の印をそのまま持つ。開発の形で要る印を公開版で要らないと言わない。
    return [];
  }
  const used = isToolCode(file) || file === FINGERPRINTS_TEST;
  const failures: string[] = [];
  for (const item of measured.items) {
    if (!used) {
      failures.push(
        `${file}:${item.line}: the mark does not blank any string in this file; remove it`,
      );
      continue;
    }
    if (!typescriptLineNeedsMark(item.text, patterns, matcher, corpora)) {
      failures.push(`${file}:${item.line}: the mark excludes no counted string; remove it`);
    }
  }
  return failures;
}

/** 印を外せば数えられる行か。TypeScript は判定1・7・8と公開版で使わない語を見る。 */
function typescriptLineNeedsMark(
  line: string,
  patterns: Patterns,
  matcher: NameMatcher,
  corpora: Corpora,
): boolean {
  // 写しは、丸ごとの並びと同じ比べ方で見る。
  if (copyIsCountedIn(line, patterns, corpora)) {
    return true;
  }
  if (typescriptLineKinds(patterns, line).length > 0) {
    return true;
  }
  if (matcher.hits(patterns, line).length > 0) {
    return true;
  }
  return patterns.hasAvoidedWord(line);
}

/** 行の先頭の `//` コメントの本文。行の途中から始まるコメントは本文にしない。 */
function rustCommentBodies(
  chars: readonly string[],
  starts: readonly number[],
  lexemes: readonly Lexeme[],
): ReadonlyMap<number, string> {
  const bodies = new Map<number, string>();
  for (const lexeme of lexemes) {
    if (lexeme.kind !== "comment" || !lexeme.text.startsWith("//")) {
      continue;
    }
    const start = starts[lexeme.line - 1] ?? 0;
    if (start > lexeme.start || chars.slice(start, lexeme.start).some((c) => !isWhiteSpace(c))) {
      continue;
    }
    let body = lexeme.text.slice(2);
    if (body.startsWith("/") || body.startsWith("!")) {
      body = body.slice(1);
    }
    bodies.set(lexeme.line, trimStartWhitespace(body));
  }
  return bodies;
}

/** `crates/<crate>/tests/` の下のファイルか。 */
function isTestPath(file: string): boolean {
  return /^crates\/[^/]+\/tests\//u.test(file);
}

/**
 * `crates/<crate>/src/` でテスト区画が始まる行番号（1オリジン）。
 *
 * `#[cfg(test)]` に `mod tests` が続く形を探し、その属性の行以降をテストとみなす。
 * 関数や定数に付いた `#[cfg(test)]` からは区画を始めない。
 */
function sourceTestStart(file: string, lines: readonly string[]): number | undefined {
  if (!/^crates\/[^/]+\/src\//u.test(file)) {
    return undefined;
  }
  for (let index = 0; index < lines.length; index += 1) {
    if ((lines[index] ?? "").trim() !== "#[cfg(test)]") {
      continue;
    }
    for (let next = index + 1; next < lines.length; next += 1) {
      const text = (lines[next] ?? "").trim();
      if (text === "") {
        continue;
      }
      if (/^(?:pub(?:\([^)]*\))?\s+)?mod tests\b/u.test(text)) {
        return index + 1;
      }
      break;
    }
  }
  return undefined;
}

/** 文字列リテラルの内側。接頭辞・生文字列の `#`・引用符を落とす。 */
function stringBody(text: string): string | undefined {
  let rest = text;
  if (rest.startsWith("br") || rest.startsWith("cr")) {
    rest = rest.slice(2);
  } else if (rest.startsWith("r") || rest.startsWith("b") || rest.startsWith("c")) {
    rest = rest.slice(1);
  }
  let hashes = 0;
  while (rest[hashes] === "#") {
    hashes += 1;
  }
  rest = rest.slice(hashes);
  if (!rest.startsWith('"')) {
    return undefined;
  }
  const body = rest.slice(1);
  if (body.length < 1 + hashes) {
    return undefined;
  }
  return body.slice(0, body.length - 1 - hashes);
}
