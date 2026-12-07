// `pnpm ward refs`：コードが正規の文書だけを引いているか、公式の文面の写しに印があるかを確かめる。
//
// 判定は9個。
//
// 1. コードとそのファイル名に、内部への参照が無い。対象は `crates`・`tools`・`ward` の追跡している `.rs`・`.py`・`.ps1`・`.toml`・`.ts`。
//   見るもの：タスク番号、D・I・Qの番号、内部の文書の名前とそのパス、作業の単位の名前、コメントの中の日付。
//   `// ward-ignore refs: <理由>` を置いた項目の文字列は除く（印は次の項目の全体に効く。`.ts` では JSDoc を飛ばした次の1行を丸ごと除く）。
//   テストは `#[cfg(test)]` の付いた項目だけを除く。
// 2. コードと正規の文書が引く `[rule:…]`・`[arch:…]`・`[fact:…]`・`[kamo:…]` が、正規の文書にちょうど1度定義されている。
//   `[kamo:…]` は言語仕様の節の頭の、名前だけを code で囲んだ行（`` `[kamo:values]` ``）が定義で、ほかの名前は箇条書きの頭が定義。
// 3. 正規の文書にも内部への参照が無い。二重かぎ括弧はカード名（`『名前』(card:id)`）にだけ使う。
// 4. `『名前』(card:id)` の名前が、カードデータのその id の名前と合う。
// 5. `《文面:id》` で始まる行は、その直後が `『名前』` で、名前がカードデータと、スタッツがビルドのカードIDテーブルと合う。
// 6. 本文が `｜` で始まる行は、すぐ前の行が印の行か続きの行である。
// 7. 公開版に入るファイルを、書き出しと同じ1本の並びにして、公式の文面と `--copy-length` 文字以上一致する部分があれば1件。
//    照らすのはカードの文面と、用語集・キーワード・FAQの文面（書き出しが読むのと同じ `data/fetched` のファイル）。件数は別々に数える。
//    用語集などは日本語を含む窓だけを数え、製品名やURLのような日本語を含まない一致は写しとしない。
//    印の区画（`《文面:id》` と `｜`）は除き、タグを除いた形と除かない形の両方で、カード名・カードの参照・コメントの記号・行末の `\`・空白・区切り線を除いて比べる。
//    公開版に入らないパスは数えない。`// ward-ignore refs: <理由>` の印は、丸ごとの並びでもその文字列の中身を除き、外す写しが無ければ落とす。
// 8. 印の外のコメントと正規の文書にある、`『名前』(card:id)` の形でないカード名を1行1件と数える。
//    id の無い『カード名』、3文字以上の裸のカード名、カード名の「・」の後ろの部分を数える（3文字以上で、除外の一覧の語を除く）。
//    道具の文字列リテラルにあるカード名も1行1件と数える。
// 9. 正規の文書の `[検証不能]` の項目の名前と、内部のノートにある理由の表の項目が一対一。
//    公開版の形には内部のノートが無いので確かめない。
//
// 1・7・8・9は、1件でもあれば落ちる。
//
// `.ts`（公開版に入るのは `ward/` の道具のコードだけ）で見るのは、判定1・8と公開版で使わない語と写し（7）だけ。
// 字句に分けず、行をそのまま照らす（判定8はコメントか文字列かを問わず行の全体）。
// 道具の `.ts` には項目の名前・カードの対・印の行を書く場面が無いので、2・4・5・6は見ない（守るものに比べてパーサーが重い）。
//
// 探す語は `.devrepo` の `[refs]` の節に置き、実行の時に読む。公開版の形（目印が無い）には語が無く、語を使う判定だけが何もしない。
// 当たるのは、判定1の内部への参照のうちタスク番号・内部の文書の場所・作業の単位・ルートの内部の文書の名指し、判定3の同じ参照、公開版で使わない語。
// 正規の文書のディレクトリは公開版のツリーの形なので語ではない。項目の定義・カードの対・裸のカード名など語に頼らない判定は、公開版の形でも働く。
//
// 4・5・6・9は、チェックアウトの形（`Shape`）で変わる。
// 公開版の形（目印の `.devrepo` が無い）にはカード名も公式の文面も無い。
// そのため、`(card:id)` だけの参照と `《文面:id》` だけの印を合格にし、印の後ろに文字が続くコメントと `｜` で始まるコメントを違反にする。
import { readFile, stat } from "node:fs/promises";
import { join } from "node:path";
import { parseArgs } from "node:util";

import { readDevRepo } from "../../lib/devrepo.ts";
import { describeError } from "../../lib/json.ts";
import { isWhiteSpace } from "../../lib/ja-style-read.ts";
import {
  isJapaneseCodePoint,
  Corpus,
  copyIsCounted,
  copyLine,
  deckCopyText,
  withoutSeparatorRunsWithLines,
} from "./copy.ts";
import {
  inKatakanaRun,
  loadCards,
  loadExcludedNameParts,
  loadReferences,
  loadStats,
  nameParts,
  longestFirst,
  textLines,
  type Cards,
  type References,
  type Stats,
} from "./data.ts";
import { type MarkError, markedItems } from "../../lib/item-marks.ts";
import { blankMarkedStrings, typescriptMarks } from "./marks.ts";
import {
  areaOf,
  CANONICAL_AREA,
  canonicalDocuments,
  codeFiles,
  extOf,
  isDeck,
  isToolCode,
  outsidePublic,
  Patterns,
  regexEscape,
  withoutCommentMarker,
} from "./patterns.ts";
import { refsWords, type Words } from "./words-read.ts";
import { blankTestItems, lex, type Lexeme } from "../../lib/rust-lex.ts";
import { runProcess, type ProcessResult } from "../../lib/process.ts";

/** 公式の文面のフィンガープリントのテスト。道具のコードではないが、印を効かせる。 */
const FINGERPRINTS_TEST = "crates/raw/tests/fetched_official_fingerprints.rs";

/** `[検証不能]` の状態の名前。 */
const UNVERIFIABLE_STATE = "[検証不能]";

/** `pnpm ward refs` の引数。 */
export interface Options {
  /** 該当の行を出す。1行は `ファイル:行: [区分] 断片` で、区分は末尾の要約と同じ語。 */
  readonly list: boolean;
  /** 写しとみなす長さ（文字）。 */
  readonly copyLength: number;
}

/** チェックアウトの形。 */
type Shape = "development" | "public";

/** 写しを照らす文面の集合。読めなかったものは `undefined` で、その照合を飛ばす。 */
interface Corpora {
  /** カードの文面。 */
  readonly cards: Corpus | undefined;
  /** 用語集・キーワード・FAQの文面。 */
  readonly references: Corpus | undefined;
}

/** `(card:id)` 1つ。 */
interface Pair {
  readonly at: string;
  readonly before: string;
  readonly id: string;
}

/** `--list` に出す1件。区分は末尾の要約と同じ語（`copy:crates/a` など）にする。 */
interface Hit {
  /** `ファイル:行`。行を持たないファイル名の誤りもある。 */
  readonly at: string;
  /** 要約と同じ語の区分。 */
  readonly area: string;
  /** 区分の後ろに出す断片。 */
  readonly text: string;
}

/** 区分ごとの件数。並びは出会った順（報告の順を保つ）。 */
class AreaCount {
  private readonly order: string[] = [];
  private readonly counts = new Map<string, number>();

  ensure(area: string): void {
    if (!this.counts.has(area)) {
      this.order.push(area);
      this.counts.set(area, 0);
    }
  }

  add(area: string, count: number): void {
    this.ensure(area);
    this.counts.set(area, (this.counts.get(area) ?? 0) + count);
  }

  total(): number {
    let total = 0;
    for (const count of this.counts.values()) {
      total += count;
    }
    return total;
  }

  areas(): number {
    return this.counts.size;
  }

  /** 件数が1以上の区分を、出会った順に。 */
  nonzero(): readonly (readonly [string, number])[] {
    const out: [string, number][] = [];
    for (const area of this.order) {
      const count = this.counts.get(area) ?? 0;
      if (count > 0) {
        out.push([area, count]);
      }
    }
    return out;
  }
}

/** 数えた結果。 */
class Results {
  readonly counts = new AreaCount();
  readonly copyCounts = new AreaCount();
  readonly referenceCopyCounts = new AreaCount();
  readonly nameCounts = new AreaCount();
  readonly stringNameCounts = new AreaCount();
  readonly hits: Hit[] = [];
  readonly copyHits: Hit[] = [];
  readonly referenceCopyHits: Hit[] = [];
  readonly nameHits: Hit[] = [];
  readonly stringNameHits: Hit[] = [];
  readonly refs: [string, string][] = [];
  readonly pairs: Pair[] = [];
  readonly unverifiable: [string, string][] = [];
  readonly failures: string[] = [];
  defined = 0;
}

/** 引数を読み、検査を回す。 */
export async function run(root: string, args: readonly string[]): Promise<number> {
  const options = parseArguments(args);
  if (options === undefined) {
    return 2;
  }
  try {
    return await runOptions(root, options);
  } catch (error) {
    console.error(describeError(error));
    return 1;
  }
}

/** 引数を読む。誤りは標準エラーに出して `undefined`。 */
export function parseArguments(args: readonly string[]): Options | undefined {
  try {
    const { values } = parseArgs({
      args: [...args],
      options: {
        list: { type: "boolean" },
        "copy-length": { type: "string" },
      },
      strict: true,
      allowPositionals: false,
    });
    const raw = values["copy-length"];
    let copyLength = 20;
    if (raw !== undefined) {
      if (!/^[0-9]+$/u.test(raw)) {
        console.error(`invalid --copy-length: ${raw} (4 to 100)`);
        return undefined;
      }
      copyLength = Number(raw);
      if (copyLength < 4 || copyLength > 100) {
        console.error(`invalid --copy-length: ${raw} (4 to 100)`);
        return undefined;
      }
    }
    return { list: values.list === true, copyLength };
  } catch (error) {
    console.error(describeError(error));
    return undefined;
  }
}

/** ファイルの一覧を読み、検査を回す。 */
async function runOptions(root: string, options: Options): Promise<number> {
  const listed = await gitLsFiles(root);
  return await runFiles(root, listed, options);
}

/** ファイルを読み、検査を回す。`write` は報告の1行ずつを受け取る。 */
export async function runFiles(
  root: string,
  listed: readonly string[],
  options: Options,
  write: (line: string) => void = (line) => {
    console.log(line);
  },
): Promise<number> {
  const loader = new Loader(root);
  const checkout = await shapeOf(root);
  const patterns = Patterns.fromFiles(listed, checkout.words);
  const cards = await loadCards(root);
  // 印の行のスタッツは、取得したデータではなくビルドのカードIDテーブルと照らす。
  // 公開版の形の `《文面:id》` はスタッツを持たないので、カードIDテーブルがあっても読まない。
  const stats =
    checkout.shape === "development" ? await loadStats(root) : new Map<number, string>();
  const excluded = await loadExcludedNameParts(root);
  const excludedWords = new Set(excluded.map(([word]) => word));
  const matcher = NameMatcher.create(cards.allNames, excludedWords);
  const references = await loadReferences(root);
  const corpora: Corpora = {
    cards: cards.available ? Corpus.build(cards.texts, options.copyLength, patterns) : undefined,
    references: references.available
      ? Corpus.buildJapaneseOnly(references.texts, options.copyLength, patterns)
      : undefined,
  };
  // 正規の文書のディレクトリは公開版のツリーの形なので、語が無くても読む。
  const canonical = canonicalDocuments(listed);
  const results = new Results();

  await scanCode(
    loader,
    codeFiles(listed),
    checkout.shape,
    patterns,
    matcher,
    cards,
    stats,
    corpora,
    results,
  );
  if (corpora.cards !== undefined || corpora.references !== undefined) {
    await scanPublicFiles(loader, listed, checkout.words, patterns, corpora, results);
  }
  if (checkout.words !== undefined) {
    results.failures.push(...(await scanAvoidedWords(loader, listed, checkout.words, patterns)));
  }
  const defined = await scanCanonical(root, loader, canonical, patterns, matcher, results);
  // 正規の文書の名前も数え終えてから、区分ごとの件数を失敗にする。
  results.failures.push(...strict(results));
  results.failures.push(
    ...(await unverifiableFailures(root, checkout.shape, checkout.words, results.unverifiable)),
  );
  const undefinedRefs = results.refs
    .filter(([, name]) => !defined.has(name))
    .map(([at, name]) => `undefined name: [${name}] at ${at}`);
  results.failures.push(...undefinedRefs);
  results.defined = defined.size;
  results.failures.push(...checkPairs(checkout.shape, results.pairs, cards));

  const report = renderReport(options, checkout.shape, results, cards, references);
  for (const line of report.lines) {
    write(line);
  }
  return report.code;
}

/** チェックアウトの形と、開発の形なら `.devrepo` から読んだ語。目印が無ければ語を持たない。
 * ほかのファイルの有無で形を推し量らない。別の目的で置いたファイルは、形と関係なく増えも消えもする。
 * 取り違えはどちら向きでも印の行の判定が落ちるので、黙って通らない。 */
async function shapeOf(root: string): Promise<{
  readonly shape: Shape;
  readonly words: Words | undefined;
}> {
  const repo = await readDevRepo(root);
  if (repo.shape === "public") {
    return { shape: "public", words: undefined };
  }
  return { shape: "development", words: refsWords(repo.sections) };
}

// --- ファイルの読み ----------------------------------------------------------

/** ファイルの読み手。同じファイルは1度だけ読み、使い回す。 */
class Loader {
  private readonly root: string;
  private readonly bytes = new Map<string, Promise<Buffer>>();

  constructor(root: string) {
    this.root = root;
  }

  /** 生のバイト列。 */
  read(path: string): Promise<Buffer> {
    const cached = this.bytes.get(path);
    if (cached !== undefined) {
      return cached;
    }
    const full = join(this.root, path);
    const promise = readFile(full).catch((error: unknown) => {
      throw new Error(`cannot read ${full}: ${describeError(error)}`, { cause: error });
    });
    this.bytes.set(path, promise);
    return promise;
  }

  /** UTF-8として読み、読めない部分は置き換える。BOMは行頭の判定をずらすので落とす。 */
  async code(path: string): Promise<string> {
    const bytes = await this.read(path);
    const text = new TextDecoder("utf-8", { fatal: false, ignoreBOM: true }).decode(bytes);
    return text.startsWith("\uFEFF") ? text.slice(1) : text;
  }

  /** UTF-8として読む。読めなければ `undefined`。BOMは残す。 */
  async strict(path: string): Promise<string | undefined> {
    const bytes = await this.read(path);
    try {
      return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes);
    } catch {
      return undefined;
    }
  }
}

/** `git ls-files` の結果。追跡しているファイルと、無視されていない未追跡のファイル。 */
async function gitLsFiles(root: string): Promise<readonly string[]> {
  let result: ProcessResult;
  try {
    result = await runProcess(
      "git",
      ["-C", root, "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--"],
      root,
    );
  } catch (error) {
    throw new Error(`cannot run git: ${describeError(error)}`, { cause: error });
  }
  if (result.code !== 0) {
    throw new Error(`git ls-files failed: ${result.stderr.toString("utf8").trim()}`);
  }
  const paths = result.stdout
    .toString("utf8")
    .split("\0")
    .filter((path) => path.length > 0);
  const exists = await mapLimit(paths, 64, async (path) => {
    try {
      const found = await stat(join(root, path));
      return found.isFile();
    } catch {
      return false;
    }
  });
  const files: string[] = [];
  for (let index = 0; index < paths.length; index += 1) {
    if (exists[index] === true) {
      files.push(paths[index] ?? "");
    }
  }
  return files;
}

/** `items` を `limit` 個ずつ `fn` に通す。 */
async function mapLimit<T, R>(
  items: readonly T[],
  limit: number,
  fn: (item: T, index: number) => Promise<R>,
): Promise<R[]> {
  const out: R[] = [];
  for (let start = 0; start < items.length; start += limit) {
    const chunk = items.slice(start, start + limit);
    const values = await Promise.all(
      chunk.map(async (item, offset) => await fn(item, start + offset)),
    );
    out.push(...values);
  }
  return out;
}

// --- 1・5・6・8・9：コード ----------------------------------------------------

/** コード（`codeFiles` が選んだ `files`）を数える。写しは `scanPublicFiles` が丸ごと見る。 */
async function scanCode(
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
    if (ext === "typescript") {
      // TypeScript は字句に分けない。印が除く1行（JSDoc を飛ばした次の行）のほかは、全部の行を判定1と判定8で照らす。
      // カード名はコメントか文字列かを問わず公開版に残るので、行のどこにあっても数える。
      const measured = typescriptMarks(source);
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
    results.failures.push(...unusedMarkFailures(shape, file, source, patterns, matcher, corpora));
    // 検査のパターンそのものとテストの入力は、判定の対象にしない。
    const measured = measuredSource(file, source);
    results.failures.push(...measured.failures);
    const text = measured.text ?? source;

    let rustLexemes: readonly Lexeme[] | undefined;
    if (ext === "rust") {
      try {
        rustLexemes = lex(text);
      } catch (error) {
        throw new Error(`cannot read the Rust tokens of ${file}: ${describeError(error)}`, {
          cause: error,
        });
      }
    }
    let comments: ReadonlyMap<number, string> | undefined;
    if (rustLexemes !== undefined) {
      comments = rustCommentBodies(text, rustLexemes);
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
    const lines = textLines(text);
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
      for (const [kind, anchorName] of patterns.anchorRefs(line)) {
        results.refs.push([at, `${kind}:${anchorName}`]);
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
  /** 判定に使うソース。`undefined` なら元のソースを使う。 */
  readonly text: string | undefined;
  /** 印の誤り。`ファイル:行: 理由` の形にする。 */
  readonly failures: readonly string[];
}

/**
 * 判定に使うソースを作る。道具のコードは、印を付けた項目の文字列と `#[cfg(test)]` の付いた項目を空白にする。
 * フィンガープリントのテストは印の文字列だけを空白にする。
 *
 * 印は、この検査自身が読む入力と検査のパターンに付ける。ほかの文字列は検査する。
 */
function measuredSource(file: string, source: string): MeasuredSource {
  if (file === FINGERPRINTS_TEST) {
    const blanked = blankMarkedStrings(source);
    return { text: blanked.text, failures: prefixErrors(file, blanked.errors) };
  }
  if (!isToolCode(file)) {
    return { text: undefined, failures: [] };
  }
  const blanked = blankMarkedStrings(source);
  let text = blanked.text;
  try {
    text = blankTestItems(text);
  } catch (error) {
    throw new Error(`cannot read the Rust tokens of ${file}: ${describeError(error)}`, {
      cause: error,
    });
  }
  return { text, failures: prefixErrors(file, blanked.errors) };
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
  source: string,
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
  let lexemes: readonly Lexeme[];
  try {
    lexemes = lex(source);
  } catch (error) {
    throw new Error(`cannot read the Rust tokens of ${file}: ${describeError(error)}`, {
      cause: error,
    });
  }
  const marks = markedItems(source, lexemes);
  // 印が効くファイルの誤りは `blankMarkedStrings` が報告する。効かないファイルでも、書き方の誤りは黙って通さない。
  if (!used) {
    for (const error of marks.errors) {
      failures.push(`${file}:${error.line.toString()}: ${error.message}`);
    }
  }
  const testItems = tool ? blankTestItems(source) : undefined;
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
  source: string,
  lexemes: readonly Lexeme[],
): ReadonlyMap<number, string> {
  const chars = Array.from(source);
  const starts = lineStarts(chars);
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
    bodies.set(lexeme.line, trimStart(body));
  }
  return bodies;
}

/** Rust の `str::trim_start`（White_Space）。 */
function trimStart(text: string): string {
  let index = 0;
  while (index < text.length && isWhiteSpace(text[index] ?? "")) {
    index += 1;
  }
  return text.slice(index);
}

/** 行の始まりの位置（コードポイントの添え字）。 */
function lineStarts(chars: readonly string[]): readonly number[] {
  const starts = [0];
  for (let index = 0; index < chars.length; index += 1) {
    if (chars[index] === "\n") {
      starts.push(index + 1);
    }
  }
  return starts;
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

/** カード名の照合。 */
export class NameMatcher {
  private readonly names: ReadonlySet<string>;
  private readonly whole: RegExp | undefined;
  private readonly parts: RegExp | undefined;

  private constructor(
    names: ReadonlySet<string>,
    whole: RegExp | undefined,
    parts: RegExp | undefined,
  ) {
    this.names = names;
    this.whole = whole;
    this.parts = parts;
  }

  static create(names: readonly string[], excludedParts: ReadonlySet<string>): NameMatcher {
    const seen = new Set<string>();
    const all: string[] = [];
    for (const name of names) {
      if (name.length === 0 || seen.has(name)) {
        continue;
      }
      seen.add(name);
      all.push(name);
    }
    const wholeNames = all.filter((name) => Array.from(name).length >= 3);
    const parts = [...nameParts(all, excludedParts)];
    return new NameMatcher(new Set(all), nameRegex(wholeNames), nameRegex(parts));
  }

  /** 印の外のコメントの本文にある、カード名と名前の部分。 */
  hits(patterns: Patterns, body: string): readonly string[] {
    // 『名前』(card:id) の組は正しい形なので、数える前に除く。
    const text = body.replace(patterns.cardPairName, "");
    const hits: string[] = [];
    // id の無い『カード名』。『』の中は名前そのものなので、前後のカタカナは見ない。
    for (const found of text.matchAll(patterns.cardName)) {
      const whole = found[0];
      const inner = whole.slice(1, -1);
      if (this.names.has(inner)) {
        hits.push(whole);
      }
    }
    // 『』の外にある全体の名前と、名前の部分。
    const rest = text.replace(patterns.cardName, "");
    hits.push(...this.matches(this.whole, rest));
    hits.push(...this.matches(this.parts, rest));
    return hits;
  }

  /** 文字列の中にあるカード名。`『名前』(card:id)` の形でも、文字列には書かない。 */
  namesIn(text: string): readonly string[] {
    return this.matches(this.whole, text);
  }

  /** カタカナの名前の前後にカタカナが続くものは数えない。 */
  private matches(regex: RegExp | undefined, text: string): readonly string[] {
    if (regex === undefined) {
      return [];
    }
    const hits: string[] = [];
    for (const found of text.matchAll(regex)) {
      const start = found.index;
      const end = start + found[0].length;
      if (inKatakanaRun(text, start, end)) {
        continue;
      }
      hits.push(found[0]);
    }
    return hits;
  }
}

/** 名前の候補を長い順に試す正規表現を作る。 */
function nameRegex(names: readonly string[]): RegExp | undefined {
  if (names.length === 0) {
    return undefined;
  }
  const alternatives = longestFirst(names).map((name) => regexEscape(name));
  return new RegExp(`(${alternatives.join("|")})`, "gu");
}

/** 道具のコードの文字列にあるカード名を数える。 */
class ToolStrings {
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
async function scanPublicFiles(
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
    const body = trimStart(withoutCommentMarker(lexeme.text));
    if (patterns.markerOf(body) !== undefined || body.startsWith("｜")) {
      lines.add(lexeme.line);
    }
  }
  return lines;
}

// --- 公開版で使わない語 -------------------------------------------------------

/** 公開版に入るファイルの中身とファイル名から、使わない語を探す。 */
async function scanAvoidedWords(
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

// --- 2・3：正規の文書 ---------------------------------------------------------

/** 正規の文書を数え、定義された名前を返す。 */
async function scanCanonical(
  root: string,
  loader: Loader,
  canonical: readonly string[],
  patterns: Patterns,
  matcher: NameMatcher,
  results: Results,
): Promise<Map<string, string>> {
  const defined = new Map<string, string>();
  for (const document of canonical) {
    try {
      const found = await stat(join(root, document));
      if (!found.isFile()) {
        results.failures.push(`canonical document missing: ${document}`);
        continue;
      }
    } catch {
      results.failures.push(`canonical document missing: ${document}`);
      continue;
    }
    const source = await loader.code(document);
    const lines = textLines(source);
    for (let index = 0; index < lines.length; index += 1) {
      const line = lines[index] ?? "";
      const at = `${document}:${index + 1}`;
      let skip = 0;
      const definition = patterns.definition(line);
      if (definition !== undefined) {
        const [kind, name] = definition;
        if (kind === "rule" && stateOf(line) === UNVERIFIABLE_STATE) {
          results.unverifiable.push([name, at]);
        }
        const key = `${kind}:${name}`;
        const first = defined.get(key);
        if (first !== undefined) {
          results.failures.push(`name defined twice: [${key}] at ${first} and ${at}`);
        } else {
          defined.set(key, at);
        }
        skip = 1;
      }
      for (const [kind, name] of patterns.anchorRefs(line).slice(skip)) {
        results.refs.push([at, `${kind}:${name}`]);
      }
      for (const [kind, pattern] of patterns.linePatterns) {
        if (pattern.test(line)) {
          results.failures.push(`internal reference (${kind}) in a canonical document: ${at}`);
        }
      }
      for (const [start, id] of patterns.cardPairs(line)) {
        results.pairs.push({ at, before: line.slice(0, start), id });
      }
      const bare = matcher.hits(patterns, line);
      if (bare.length > 0) {
        results.nameCounts.add(CANONICAL_AREA, 1);
        results.nameHits.push({
          at,
          area: `name:${CANONICAL_AREA}`,
          text: bare.join(", "),
        });
      }
      if (patterns.doubleCornerBrackets(line)) {
        results.failures.push(`double corner brackets outside a card name: ${at}`);
      }
      if (patterns.oldCardPair.test(line)) {
        results.failures.push(`card id without card: (write 『name』(card:id)): ${at}`);
      }
    }
  }
  return defined;
}

/** 項目の行の、名前の後ろの状態（`[公式]`・`[検証不能]` など）。無ければ `undefined`。 */
function stateOf(line: string): string | undefined {
  const bracket = line.indexOf("]");
  if (bracket < 0) {
    return undefined;
  }
  const rest = trimStart(line.slice(bracket + 1));
  const end = rest.indexOf("]");
  if (end < 0) {
    return undefined;
  }
  return rest.slice(0, end + 1);
}

// --- 9：[検証不能] の項目と理由の表 -------------------------------------------

/** 正規の文書の `[検証不能]` の項目と、内部のノートの理由の表の項目が一対一か。 */
async function unverifiableFailures(
  root: string,
  shape: Shape,
  words: Words | undefined,
  items: readonly (readonly [string, string])[],
): Promise<readonly string[]> {
  if (shape === "public" || words === undefined) {
    // 公開版には内部のノートが無い。
    return [];
  }
  let notes: string;
  try {
    // ward-ignore refs: 検査が読む表の場所
    const bytes = await readFile(join(root, words.internalDirectory, "rules-notes.md"));
    notes = new TextDecoder("utf-8", { fatal: false, ignoreBOM: true }).decode(bytes);
  } catch {
    return [`the table of ${UNVERIFIABLE_STATE} is missing`];
  }
  return tableFailures(items, notes);
}

/** 理由の表の項目の名前。`[検証不能]` の見出しの節の表だけを見る。 */
function reasonNames(notes: string): readonly string[] {
  const names: string[] = [];
  let inSection = false;
  for (const line of textLines(notes)) {
    if (trimStart(line).startsWith("## ")) {
      inSection = line.includes(UNVERIFIABLE_STATE);
      continue;
    }
    if (!inSection || !line.startsWith("|")) {
      continue;
    }
    const rest = trimStart(line.slice(1));
    if (!rest.startsWith("`")) {
      continue;
    }
    const close = rest.indexOf("`", 1);
    if (close < 0) {
      continue;
    }
    const name = rest.slice(1, close);
    if (!/^[a-z0-9][a-z0-9.-]*$/u.test(name)) {
      continue;
    }
    const after = trimStart(rest.slice(close + 1));
    if (after.startsWith("|")) {
      names.push(name);
    }
  }
  return names;
}

/** `[検証不能]` の項目と表の項目の、片方にしか無い名前。両方向に確かめる。 */
function tableFailures(
  items: readonly (readonly [string, string])[],
  notes: string,
): readonly string[] {
  const reasons = reasonNames(notes);
  const named = new Set(items.map(([name]) => name));
  const listed = new Set(reasons);
  const failures: string[] = [];
  for (const [name, at] of items) {
    if (!listed.has(name)) {
      failures.push(
        `a ${UNVERIFIABLE_STATE} item without a reason in the table: [rule:${name}] at ${at}`,
      );
    }
  }
  const seen = new Set<string>();
  for (const name of reasons) {
    if (seen.has(name)) {
      failures.push(`a reason is in the table twice: [rule:${name}]`);
    }
    seen.add(name);
    if (!named.has(name)) {
      failures.push(`a reason in the table without a ${UNVERIFIABLE_STATE} item: [rule:${name}]`);
    }
  }
  return failures;
}

// --- 4・5・6：カードの名前と id の対、印の行 ----------------------------------

/** `『名前』(card:id)` の対をカードデータと照らす。 */
function checkPairs(shape: Shape, pairs: readonly Pair[], cards: Cards): readonly string[] {
  const failures: string[] = [];
  if (shape === "public") {
    // 公開版の形に名前は無い。データがあれば id の実在だけ確かめる。
    if (cards.available) {
      for (const pair of pairs) {
        if (cards.names.get(Number(pair.id)) === undefined) {
          failures.push(`id not in the data: (card:${pair.id}) at ${pair.at}`);
        }
      }
    }
    return failures;
  }
  if (cards.available) {
    for (const pair of pairs) {
      const names = cards.names.get(Number(pair.id));
      if (names === undefined) {
        failures.push(`id not in the data: (card:${pair.id}) at ${pair.at}`);
        continue;
      }
      const ok = names.some((name) => pair.before.endsWith(`『${name}』`));
      if (!ok) {
        failures.push(
          `name and id disagree: (card:${pair.id}) is 『${names[0] ?? ""}』 at ${pair.at}`,
        );
      }
    }
    return failures;
  }
  for (const pair of pairs) {
    if (!pair.before.endsWith("』")) {
      failures.push(`no 『name』 before (card:${pair.id}) at ${pair.at}`);
    }
  }
  return failures;
}

/** 5：印の行の名前とスタッツ。名前は取得したデータと、スタッツはビルドのカードIDテーブルと照らす。
 * 公開版の形では、印は `《文面:id》` だけ。 */
function checkMarker(
  shape: Shape,
  patterns: Patterns,
  cards: Cards,
  stats: Stats,
  at: string,
  id: string,
  after: string,
  failures: string[],
): void {
  if (shape === "public") {
    if (trimStart(after).length > 0) {
      failures.push(`text after 《文面:${id}》 in the public shape at ${at}`);
    } else if (cards.available && cards.names.get(Number(id)) === undefined) {
      failures.push(`id not in the data: 《文面:${id}》 at ${at}`);
    }
    return;
  }
  if (!after.startsWith("『")) {
    failures.push(`no 『name』 after 《文面:${id}》 at ${at}`);
    return;
  }
  // 名前の長さが分かるならそれで切る。データが無いときだけ正規表現で名前を読む。
  let matchedLength: number | undefined;
  if (cards.available) {
    const names = cards.names.get(Number(id));
    if (names === undefined) {
      failures.push(`id not in the data: 《文面:${id}》 at ${at}`);
      return;
    }
    let matched: string | undefined;
    for (const name of names) {
      const prefix = `『${name}』`;
      if (after.startsWith(prefix)) {
        matched = prefix;
        break;
      }
    }
    if (matched === undefined) {
      const shown = Array.from(after).slice(0, 40).join("");
      failures.push(
        `name and id disagree: 《文面:${id}》 is 『${names[0] ?? ""}』 at ${at} (found: ${shown})`,
      );
      return;
    }
    matchedLength = matched.length;
  }
  // 名前の後ろにコストとスタッツを書いたなら、カードIDテーブルの値と照らす。データが無くても照らせる。
  const tail =
    matchedLength !== undefined ? after.slice(matchedLength) : afterName(patterns, after);
  if (tail === undefined) {
    return;
  }
  const found = patterns.statsTail.exec(tail);
  if (found === null) {
    return;
  }
  const value = found[1];
  if (value === undefined) {
    return;
  }
  const expected = stats.get(Number(id));
  if (expected === undefined) {
    failures.push(`id not in the card ID table: 《文面:${id}》 at ${at}`);
  } else if (expected !== value) {
    failures.push(
      `stats and the card ID table disagree: 《文面:${id}》 is ${expected} at ${at} (found: ${value})`,
    );
  }
}

/** 印の行の名前の後ろ（コストとスタッツを書く所）。名前の中に `『』` が入るものも読む。
 * 入れ子は1段まで。 */
function afterName(patterns: Patterns, after: string): string | undefined {
  for (const found of after.matchAll(patterns.cardName)) {
    if (found.index === 0) {
      return after.slice(found[0].length);
    }
    return undefined;
  }
  return undefined;
}

/** 6：`｜` で始まる行。開発の形では印の行か続きの行の次だけ、公開版の形では無い。 */
function checkContinuation(
  shape: Shape,
  previousMarked: boolean,
  at: string,
  failures: string[],
): void {
  if (shape === "development") {
    if (!previousMarked) {
      failures.push(`continuation line without a marker above: ${at}`);
    }
    return;
  }
  failures.push(`continuation line in the public shape: ${at}`);
}

// --- 件数と報告 --------------------------------------------------------------

/** 区分ごとの件数が1以上なら、それぞれを失敗にする。片付けの上限は無い。 */
function strict(results: Results): readonly string[] {
  const failures: string[] = [];
  const check = (counts: AreaCount, prefix: string, message: string): void => {
    for (const [area, count] of counts.nonzero()) {
      failures.push(`${message}: ${prefix}${area} ${count} (see --list)`);
    }
  };
  check(results.counts, "", "internal references");
  check(results.copyCounts, "copy:", "copies of official text");
  check(results.referenceCopyCounts, "reference:", "copies of the glossary, keywords or FAQ");
  check(results.nameCounts, "name:", "card names outside 『name』(card:id)");
  check(results.stringNameCounts, "string-name:", "card names in string literals");
  return failures;
}

/** 報告の1行目に添える、`(card:id)` の検査の範囲。実際に確かめたことだけを書く。 */
function pairNote(shape: Shape, cardsAvailable: boolean): string {
  if (shape === "development") {
    return cardsAvailable
      ? ""
      : " (no cards.json: only checked that a 『name』 comes before each (card:id))";
  }
  return cardsAvailable
    ? " (public shape: checked that each id is in the data; no names to check)"
    : " (public shape, no cards.json: nothing checked about the pairs)";
}

/** `--list` の1行。`ファイル:行: [区分] 断片` の形で、区分は末尾の要約と同じ語にする。 */
function listLine(hit: Hit, note = ""): string {
  return `${hit.at}: [${hit.area}] ${hit.text}${note}`;
}

/** 報告を組み立て、終了コードを返す。 */
function renderReport(
  options: Options,
  shape: Shape,
  results: Results,
  cards: Cards,
  references: References,
): { readonly code: number; readonly lines: readonly string[] } {
  const lines: string[] = [];
  if (options.list) {
    for (const hit of results.hits) {
      lines.push(listLine(hit));
    }
    for (const hit of results.copyHits) {
      lines.push(listLine(hit));
    }
    for (const hit of results.referenceCopyHits) {
      lines.push(listLine(hit, " (shared with the glossary, keywords or FAQ)"));
    }
    for (const hit of results.nameHits) {
      lines.push(listLine(hit, " (a card name not written as 『name』(card:id))"));
    }
    for (const hit of results.stringNameHits) {
      lines.push(listLine(hit, " (card name in a string literal)"));
    }
  }
  const copyNote = cards.available
    ? ""
    : " (no cards.json: skipped the name check and the copy check against the card texts)";
  lines.push(
    `internal references: ${results.counts.total()} lines in ${results.counts.areas()} areas; ` +
      `canonical names cited ${results.refs.length}, defined ${results.defined}; ` +
      `card pairs ${results.pairs.length}${pairNote(shape, cards.available)}`,
  );
  const copyAreas = results.copyCounts.nonzero();
  const copySummary =
    copyAreas.length === 0
      ? "none"
      : copyAreas.map(([area, count]) => `copy:${area} ${count}`).join(", ");
  lines.push(
    `unmarked copies of official text: ${results.copyCounts.total()} in ${copyAreas.length} areas ` +
      `(min ${options.copyLength} chars): ${copySummary}${copyNote}`,
  );
  const referenceAreas = results.referenceCopyCounts.nonzero();
  const referenceSummary =
    referenceAreas.length === 0
      ? "none"
      : referenceAreas.map(([area, count]) => `reference:${area} ${count}`).join(", ");
  const referenceNote = references.available
    ? ""
    : " (no glossary.json, keywords.json or faq.json: skipped the copy check against the glossary, keywords and FAQ)";
  lines.push(
    `unmarked copies of the glossary, keywords or FAQ: ${results.referenceCopyCounts.total()} ` +
      `in ${referenceAreas.length} areas (min ${options.copyLength} chars): ` +
      `${referenceSummary}${referenceNote}`,
  );
  const nameAreas = results.nameCounts.nonzero();
  const nameSummary =
    nameAreas.length === 0
      ? "none"
      : nameAreas.map(([area, count]) => `name:${area} ${count}`).join(", ");
  lines.push(
    `comment and canonical-document lines with a card name outside 『name』(card:id): ` +
      `${results.nameCounts.total()} (${nameSummary})`,
  );
  const stringNameAreas = results.stringNameCounts.nonzero();
  const stringNameSummary =
    stringNameAreas.length === 0
      ? "none"
      : stringNameAreas.map(([area, count]) => `string-name:${area} ${count}`).join(", ");
  lines.push(
    `card names in string literals (the tool itself): ` +
      `${results.stringNameCounts.total()} (${stringNameSummary})`,
  );
  if (results.failures.length > 0) {
    for (const failure of results.failures) {
      lines.push(`  ${failure}`);
    }
    return { code: 1, lines };
  }
  return { code: 0, lines };
}
