// `pnpm ward data-tests`：取得したデータ・撮影したデータを読むテストに、出どころの接頭辞を付ける。
//
// 公開版はこの接頭辞の付いたファイルを落とす（データを持たないため）。
// 接頭辞の無いテストがデータを読むと、データの無い写しで理由の分からない失敗になる。
//
// 接頭辞：
//
// * `fetched_` — `data/fetched`（公式サイトから取ったデータ）を読む。
// * `captured_` — `data/dev/eye`（開発の素材）を読む。
//
// `crates/` のテストは、本物のデータディレクトリの `user/` を読まない。接頭辞が `captured_` でも違反にする。
// 開発の仕事が読む撮影は `data/dev/eye/sessions/` に写し、テストはそこから読む（`user/` はいつでも空にしてよい）。
//
// データを読む箇所は、共通の関数の名前（`FETCHED_FUNCTIONS`・`CAPTURED_FUNCTIONS`）と、`data_dirs()` から引いた場所の名前（`FETCHED_PLACES`・`CAPTURED_PLACES`・`USER_PLACES`）で見つける。
// パスの文字列（`data/fetched`・`data/dev/eye`）と、`DataDirs::from_env(…)` から引いた `user/` の3つでも見つける。
// 共通の関数を増やしたら一覧にも足す。
// 足し忘れは、その関数の本体がデータを読むことで落ちる。
//
// 見るのは `crates/` の下だけ。製品の crate のテストは、本物のデータを読むなら接頭辞を付け、読まないならパスを書かない。`-lab` の crate は見ない。
//
// `#[ignore]` の付いたテストも数える。走らなくても、公開版にデータを読むコードが残る。
//
// 位置はこのファイル全体でUTF-16の添え字（JavaScript の文字列の添え字）で数える。
// 字句（`ward/lib/rust-lex.ts`）はコードポイントの添え字を持つので、読んだ直後の `asUtf16` で直し、行は行の先頭の位置（`lineStartsUtf16`）から二分探索で引く。
import { isLabCrate } from "../../lib/crates.ts";
import { describeError } from "../../lib/json.ts";
import { mapLimit } from "../../lib/parallel.ts";

import { firstTestSection, functionViolations, packageConstants } from "./constants.ts";
import { isPythonTest, isReadablePythonTest, pythonViolations } from "./python.ts";
import {
  type Target,
  listedSources,
  packageSource,
  read,
  srcRelative,
  targets,
  testTarget,
  testsRelative,
} from "./paths.ts";
import { parseRust, type ParsedRust } from "./rust.ts";
import { scanSource } from "./scan.ts";

/** `data/fetched` を読むテストの接頭辞。 */
const FETCHED_PREFIX = "fetched_";
/** `data/dev/eye` を読むテストの接頭辞。 */
const CAPTURED_PREFIX = "captured_";

/** `crates/` のテストが本物のデータディレクトリの `user/` を読んだときの文。置き場は `data/dev/eye/`。 */
function userReadMessage(subject: string): string {
  return (
    `${subject} reads the real data directory's user/; ` +
    "the captures for the tests are copied to data/dev/eye/sessions/"
  );
}

/** 読み込んだソース。 */
export interface SourceFile {
  readonly path: string;
  readonly source: string;
}

/** 違反。 */
export interface Violation {
  readonly path: string;
  readonly line: number | undefined;
  readonly message: string;
}

/** 違反を1行にする。行番号が無ければ省く。 */
export function formatViolation(violation: Violation): string {
  return violation.line === undefined
    ? `${violation.path}: ${violation.message}`
    : `${violation.path}:${violation.line}: ${violation.message}`;
}

/** テストの接頭辞を検査する。違反があれば1を返す。 */
export async function run(root: string): Promise<number> {
  try {
    const listed = await listedSources(root);
    const report = writeReport(check(await readSources(root, listed)));
    console.log(report.text);
    return report.code;
  } catch (error) {
    console.error(describeError(error));
    return 1;
  }
}

/** 報告の本文と終了コードを作る。違反があれば1。 */
export function writeReport(violations: readonly Violation[]): {
  readonly code: number;
  readonly text: string;
} {
  const lines = violations.map(formatViolation);
  if (violations.length === 0) {
    lines.push("every test that reads the data has a fetched_ or captured_ prefix");
    return { code: 0, text: lines.join("\n") };
  }
  lines.push(`${violations.length} test file(s) have the wrong data prefix`);
  return { code: 1, text: lines.join("\n") };
}

/** ファイルの一覧について検査する。 */
export function check(listed: readonly SourceFile[]): readonly Violation[] {
  const sources = listed.filter(({ path }) => !isLabCrate(path));
  const paths = sources.map(({ path }) => path);
  const { dirs, flat } = targets(paths);
  const violations: Violation[] = [];
  const parsed = new Map<string, ParsedRust>();
  for (const { path, source } of sources) {
    if (path.endsWith(".rs") && packageSource(path) !== undefined) {
      parsed.set(path, parseRust(path, source));
    }
  }
  const constants = packageConstants(sources, parsed);
  const testTargets = new Map<string, Target>();
  for (const { path, source } of sources) {
    const rust = parsed.get(path);
    const relative = testsRelative(path);
    if (relative !== undefined) {
      const [packageName, rest] = relative;
      const constantsHere = constants.get(packageName) ?? [];
      if (rest.endsWith(".rs")) {
        if (rust === undefined) {
          continue;
        }
        const name = testTarget(packageName, rest, dirs, flat);
        if (name !== undefined) {
          const key = `${packageName}:${name}`;
          const scan = scanSource(rust, 0, constantsHere);
          const target = testTargets.get(key);
          if (target === undefined) {
            testTargets.set(key, { name, path, scan });
          } else {
            target.scan.merge(scan);
          }
        } else {
          violations.push(...functionViolations(rust, constantsHere));
        }
      } else if (isPythonTest(rest)) {
        violations.push(...pythonViolations(path, rest, source));
      }
      continue;
    }
    const sourceRelative = srcRelative(path);
    if (sourceRelative === undefined || !path.endsWith(".rs") || rust === undefined) {
      continue;
    }
    const testSection = firstTestSection(source);
    if (testSection === undefined) {
      continue;
    }
    const scan = scanSource(rust, testSection, constants.get(sourceRelative[0]) ?? []);
    if (scan.user) {
      violations.push({
        path,
        line: scan.userLine,
        message: userReadMessage("a test in `#[cfg(test)]`"),
      });
    } else if (scan.any()) {
      violations.push({
        path,
        line: scan.line ?? 0,
        message:
          "a test in `#[cfg(test)]` reads the data; move it to " +
          "`crates/<package>/tests/` with the fetched_ or captured_ prefix",
      });
    }
  }
  for (const target of testTargets.values()) {
    if (target.scan.user) {
      violations.push({
        path: target.path,
        line: target.scan.userLine,
        message: userReadMessage(`the test \`${target.name}\``),
      });
      continue;
    }
    const fetchedName = target.name.startsWith(FETCHED_PREFIX);
    const capturedName = target.name.startsWith(CAPTURED_PREFIX);
    const prefixed = fetchedName || capturedName;
    if (target.scan.any() && !prefixed) {
      violations.push({
        path: target.path,
        line: target.scan.line,
        message:
          `the test \`${target.name}\` reads the data; rename it to ` +
          `${FETCHED_PREFIX}${target.name} or ${CAPTURED_PREFIX}${target.name}`,
      });
    } else if (!target.scan.any() && prefixed) {
      violations.push({
        path: target.path,
        line: undefined,
        message: `the test \`${target.name}\` has a data prefix but reads no data`,
      });
    } else if (target.scan.captured && !target.scan.fetched && !capturedName) {
      // 撮影の場所を引くテストは `captured_`。`fetched_` では公開版に撮影を読むテストが残る。
      violations.push({
        path: target.path,
        line: target.scan.line,
        message:
          `the test \`${target.name}\` reads the captured data; rename it to ` +
          `${CAPTURED_PREFIX}${target.name}`,
      });
    } else if (target.scan.fetched && !target.scan.captured && !fetchedName) {
      violations.push({
        path: target.path,
        line: target.scan.line,
        message:
          `the test \`${target.name}\` reads the fetched data; rename it to ` +
          `${FETCHED_PREFIX}${target.name}`,
      });
    }
  }
  return violations.toSorted(compareViolations);
}

/** パス、行の順に並べる。 */
function compareViolations(a: Violation, b: Violation): number {
  const pathOrder = Buffer.compare(Buffer.from(a.path, "utf8"), Buffer.from(b.path, "utf8"));
  if (pathOrder !== 0) {
    return pathOrder;
  }
  return (a.line ?? -1) - (b.line ?? -1);
}

/** 検査に要るファイルだけを読む。 */
async function readSources(
  root: string,
  listed: readonly string[],
): Promise<readonly SourceFile[]> {
  const paths = listed.filter((path) => path.endsWith(".rs") || isReadablePythonTest(path));
  return await mapLimit(paths, 32, async (path) => ({ path, source: await read(root, path) }));
}
