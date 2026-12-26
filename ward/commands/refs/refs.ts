// `pnpm ward refs`：コードが正規の文書だけを引いているか、公式の文面の写しに印があるかを確かめる。
//
// 判定は10個。
//
// 1. コードとそのファイル名に、内部への参照が無い。対象は `crates`・`tools`・`ward` の追跡している `.rs`・`.py`・`.ps1`・`.toml`・`.ts`。
//   見るもの：タスク番号、D・I・Qの番号、内部の文書の名前とそのパス、作業の単位の名前、コメントの中の日付。
//   `// ward-ignore refs: <理由>` を置いた項目の文字列は除く（印は次の項目の全体に効く。`.ts` では JSDoc を飛ばした次の1行を丸ごと除く）。
//   テストは `#[cfg(test)]` の付いた項目だけを除く。
// 2. コードと正規の文書が引く `[rule:…]`・`[fact:…]`・`[kamo:…]` が、正規の文書にちょうど1度定義されている。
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
// 9. 正規の文書の `[検証不能]` の項目の名前と、内部のノートにある理由の表の項目が一対一。名前の無い `[検証不能]` の行は落とす。
//    公開版の形には内部のノートが無いので確かめない。
// 10. 正規の文書の全項目（`[rule:…]`・`[fact:…]`・`[kamo:…]`）を `crates/` から引いている。
//     正規の文書からの引用は数えない。`rule:`・`kamo:` はテストから引かれていなければ落とす。
//     テストは `crates/<crate>/tests/` のファイルと、`crates/<crate>/src/` の `#[cfg(test)]` の直後の `mod tests` から後ろ。
//     `fact:` はコードかテストのどちらかから引かれていればよい。
//     実装とテストより先に書いた `rule:`・`fact:` は `ward/rules/pending-names.txt` に並べ、`rule:` はテストから、`fact:` は `crates/` のどこかから引かれたら消す。
//
// 1・7・8・9・10は、1件でもあれば落ちる。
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

import { parseArgs } from "node:util";

import { readDevRepo } from "../../lib/devrepo.ts";
import { startCommand } from "../../lib/arguments.ts";
import { listFiles } from "../../lib/git.ts";
import { describeError } from "../../lib/json.ts";
import { checkPairs, NameMatcher } from "./check-cards.ts";
import { Corpus } from "./copy.ts";
import {
  loadCards,
  loadExcludedNameParts,
  loadReferences,
  loadStats,
  loadPendingNames,
  PENDING_NAMES_FILE,
} from "./data.ts";
import { type Corpora, Loader, existingFiles } from "./load.ts";
import { canonicalDocuments, codeFiles, Patterns } from "./patterns.ts";
import { Results, renderReport, strict } from "./report.ts";
import { scanCanonical, unverifiableFailures } from "./scan-canonical.ts";
import { scanCode } from "./scan-code.ts";
import { scanAvoidedWords, scanPublicFiles } from "./scan-public.ts";
import { refsWords, type Words } from "./words-read.ts";

/** `pnpm ward refs` の引数。 */
export interface Options {
  /** 該当の行を出す。1行は `ファイル:行: [区分] 断片` で、区分は末尾の要約と同じ語。 */
  readonly list: boolean;
  /** 写しとみなす長さ（文字）。 */
  readonly copyLength: number;
}

/** チェックアウトの形。 */
export type Shape = "development" | "public";

/** 使い方。 */
const USAGE = [
  "usage: pnpm ward refs [options]",
  "",
  "  --list                list every hit",
  "  --copy-length <n>     length of a copied run of text to count (4 to 100; default: 20)",
  "  --help                show this help",
].join("\n");

/** 引数を読み、検査を回す。 */
export async function run(root: string, args: readonly string[]): Promise<number> {
  const start = startCommand(args, { flags: ["--list"], values: ["--copy-length"] }, USAGE);
  if (start !== undefined) {
    return start;
  }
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
      args,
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
  const listed = await existingFiles(root, await listFiles(root, "all"));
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
  results.failures.push(
    ...uncitedFailures(defined, results.refs, canonical, await loadPendingNames(root)),
  );
  results.defined = defined.size;
  results.failures.push(...checkPairs(checkout.shape, results.pairs, cards));

  const report = renderReport(options, checkout.shape, results, cards, references);
  for (const line of report.lines) {
    write(line);
  }
  return report.code;
}

/**
 * `crates/` に引用の無い項目と、`crates/` の実装コードにだけ引用のある `rule:`・`kamo:` を分けて報告する。
 * 正規の文書からの引用は数えない。
 * `pending` にある名前は引用を免除する（実機で確かめた正を、実装とテストより先に文書へ入れたもの）。
 * もう引かれている名前（`rule:` はテストから、`fact:` は `crates/` のどこかから）や定義の無い名前が一覧に残っていればエラーにする。
 */
function uncitedFailures(
  defined: ReadonlyMap<string, string>,
  refs: readonly (readonly [string, string, boolean])[],
  canonical: readonly string[],
  pending: readonly string[],
): readonly string[] {
  const cited = new Set<string>();
  const citedByTest = new Set<string>();
  for (const [at, name, inTest] of refs) {
    if (!at.startsWith("crates/")) {
      continue;
    }
    const path = at.slice(0, at.lastIndexOf(":"));
    if (canonical.includes(path)) {
      continue;
    }
    cited.add(name);
    if (inTest) {
      citedByTest.add(name);
    }
  }
  const uncited: [string, string][] = [];
  const notInTests: [string, string][] = [];
  for (const [name, at] of defined) {
    if (pending.includes(name)) {
      continue;
    }
    if (!cited.has(name)) {
      uncited.push([name, at]);
    } else if (needsTest(name) && !citedByTest.has(name)) {
      notInTests.push([name, at]);
    }
  }
  const failures: string[] = [];
  if (uncited.length > 0) {
    failures.push(
      `canonical names defined but not cited in crates: ${uncited.length}`,
      ...uncited.map(([name, at]) => `[${name}] at ${at}`),
    );
  }
  if (notInTests.length > 0) {
    failures.push(
      `canonical names cited in crates but not in tests: ${notInTests.length}`,
      ...notInTests.map(([name, at]) => `[${name}] at ${at}`),
    );
  }
  if ([...uncited, ...notInTests].some(([name]) => /^(?:rule|fact):/u.test(name))) {
    failures.push(
      `if a rule or fact was verified and written before its code and tests, add its name to ${PENDING_NAMES_FILE}; otherwise cite it`,
    );
  }
  for (const name of pending) {
    if (!defined.has(name)) {
      failures.push(`${PENDING_NAMES_FILE}: ${name} is not defined`);
    } else if (needsTest(name) ? citedByTest.has(name) : cited.has(name)) {
      const where = needsTest(name) ? "by a test" : "in crates";
      failures.push(
        `${PENDING_NAMES_FILE}: ${name} is cited ${where} now; remove it from the list`,
      );
    }
  }
  return failures;
}

/** `rule:`・`kamo:` の項目はテストから引かれていなければならない。`fact:` はコードだけでも通す。 */
function needsTest(name: string): boolean {
  return name.startsWith("rule:") || name.startsWith("kamo:");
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
