// `pnpm ward data-tests`：取得したデータ・撮影したデータを読むテストに、出どころの接頭辞を付ける。
//
// 公開版はこの接頭辞の付いたファイルを落とす（データを持たないため）。
// 接頭辞の無いテストがデータを読むと、データの無い写しで理由の分からない失敗になる。
//
// 接頭辞：
//
// * `fetched_` — `data/fetched`（公式サイトから取ったデータ）を読む。
// * `captured_` — `data/dev/eye`（開発の素材）と `data/user/eye`（撮影）を読む。
//
// データを読む箇所は、共通の関数の名前（`FETCHED_FUNCTIONS`・`CAPTURED_FUNCTIONS`）と、`data_dirs()` から引いた場所の名前（`FETCHED_PLACES`・`CAPTURED_PLACES`）で見つける。
// パスの文字列（`data/fetched`・`data/dev/eye`・`data/user/eye`）でも見つける。
// 共通の関数を増やしたら一覧にも足す。
// 足し忘れは、その関数の本体がデータを読むことで落ちる。
//
// 見るのは `crates/` の下だけ。製品の crate のテストは、本物のデータを読むなら接頭辞を付け、読まないならパスを書かない。
//
// `#[ignore]` の付いたテストは、データの無い環境でも走らないので数えない。
//
// 位置はこのファイル全体でUTF-16の添え字（JavaScript の文字列の添え字）で数える。
// 字句（`ward/lib/rust-lex.ts`）はコードポイントの添え字を持つので、読んだ直後の `asUtf16` で直し、行は行の先頭の位置（`lineStartsUtf16`）から二分探索で引く。
import { readFile, stat } from "node:fs/promises";
import { join } from "node:path";

import { isWhiteSpace, trimStartWhitespace, trimWhitespace } from "../lib/ja-style-read.ts";
import { describeError } from "../lib/json.ts";
import { runProcess, type ProcessResult } from "../lib/process.ts";
import { type Lexeme, lex, partitionPoint } from "../lib/rust-lex.ts";

/** `data/fetched` を読む共通の関数。増やしたらここに足す。 */
export const FETCHED_FUNCTIONS: readonly string[] = [
  "require_catalog",
  "require_cards",
  "require_cards_json",
  "require_cards_path",
  "require_data_dir",
  "require_db",
  "require_raw_file",
];

/** `data/dev/eye` と `data/user/eye` を読む共通の関数。増やしたらここに足す。 */
export const CAPTURED_FUNCTIONS: readonly string[] = [
  "cases_root",
  "require_cases",
  "require_frame",
];

/** `data_dirs()` から引く取得の場所の名前。`data_dirs` 自体は取得と撮影のどちらでもないので、引いた先の名前で分ける。 */
const FETCHED_PLACES: readonly string[] = [
  "cards_json",
  "catalog_dir",
  "details",
  "dev_gamewith",
  "dev_svlabo",
  "dev_svmagazine",
  "dev_wayback",
  "eye_board",
  "eye_board_all",
  "eye_index",
  "faq",
  "fetched",
  "glossary",
  "history",
  "images",
  "keywords",
];

/** `data_dirs()` から引く撮影の場所の名前。 */
const CAPTURED_PLACES: readonly string[] = [
  "dev_eye_cases",
  "dev_eye_frames",
  "dev_eye_samples",
  "eye_captures",
  "eye_sessions",
  "eye_snaps",
];

/** `data/fetched` を読むテストの接頭辞。 */
const FETCHED_PREFIX = "fetched_";
/** `data/dev/eye` と `data/user/eye` を読むテストの接頭辞。 */
const CAPTURED_PREFIX = "captured_";

/** 識別子の文字（Rust の `char::is_alphanumeric` と `_`）。 */
const IDENTIFIER_CHARS = "\\p{Alphabetic}\\p{N}_";

/** 作った正規表現の置き場。フラグと名前が同じなら使い回す。 */
const IDENTIFIER_PATTERNS = new Map<string, RegExp>();

/** 識別子として独立した `name` に適合する正規表現。 */
function identifierPattern(name: string, flags: string): RegExp {
  const key = `${flags}:${name}`;
  const cached = IDENTIFIER_PATTERNS.get(key);
  if (cached !== undefined) {
    return cached;
  }
  const pattern = new RegExp(
    `(?<![${IDENTIFIER_CHARS}])${escapeRegExp(name)}(?![${IDENTIFIER_CHARS}])`,
    flags,
  );
  IDENTIFIER_PATTERNS.set(key, pattern);
  return pattern;
}

/** 正規表現のメタ文字をエスケープする。 */
function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/gu, "\\$&");
}

/** `fn` と、その直後の名前。 */
const FN_DECLARATION =
  /(?<![\p{Alphabetic}\p{N}_])fn(?![\p{Alphabetic}\p{N}_])\s+(?<name>[\p{Alphabetic}\p{N}_]+)/gu;
/** 行の中で `fn` を探す。 */
const FN_TOKEN = /(?<![\p{Alphabetic}\p{N}_])fn(?![\p{Alphabetic}\p{N}_])/u;
/** 波括弧。 */
const BRACES = /[{}]/gu;
/** 定数の終わりを探すための波括弧とセミコロン。 */
const CONST_TOKENS = /[{};]/gu;

/** データを読む共通の関数の名前すべて。 */
function dataFunctions(): readonly string[] {
  return [...FETCHED_FUNCTIONS, ...CAPTURED_FUNCTIONS];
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
    const listed = await gitLsFiles(root);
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
export function check(sources: readonly SourceFile[]): readonly Violation[] {
  const paths = sources.map(({ path }) => path);
  const { dirs, flat } = targets(paths);
  const violations: Violation[] = [];
  const constants = packageConstants(sources);
  const testTargets = new Map<string, Target>();
  for (const { path, source } of sources) {
    const relative = testsRelative(path);
    if (relative !== undefined) {
      const [packageName, rest] = relative;
      const constantsHere = constants.get(packageName) ?? [];
      if (rest.endsWith(".rs")) {
        const name = testTarget(packageName, rest, dirs, flat);
        if (name !== undefined) {
          const key = `${packageName}:${name}`;
          const scan = scanSource(path, source, 0, true, constantsHere);
          const target = testTargets.get(key);
          if (target === undefined) {
            testTargets.set(key, { name, path, scan });
          } else {
            target.scan.merge(scan);
          }
        } else {
          violations.push(...functionViolations(path, source, constantsHere));
        }
      } else if (isPythonTest(rest)) {
        violations.push(...pythonViolations(path, rest, source));
      }
      continue;
    }
    const sourceRelative = srcRelative(path);
    if (sourceRelative === undefined || !path.endsWith(".rs")) {
      continue;
    }
    const testSection = firstTestSection(source);
    if (testSection === undefined) {
      continue;
    }
    const scan = scanSource(
      path,
      source,
      testSection,
      true,
      constants.get(sourceRelative[0]) ?? [],
    );
    if (scan.any()) {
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

/** データのパスを持つ定数。 */
interface DataConstant {
  readonly name: string;
  readonly scan: DataScan;
}

/**
 * パッケージごとの、データのパスを持つ定数。
 *
 * `src/` と `tests/` の定数をパッケージごとの表にまとめる。定数と、それを使うテスト・関数は別のファイルにあってよい。
 *
 * たどらないもの：
 *
 * * 別のパッケージの定数。名前だけで引き当てるので、パッケージをまたぐと同じ名前の別の定数を取り違える。
 * * 関数の戻り値、`concat!`・`format!` で組み立てる値、環境変数、2段以上の定数（定数が別の定数を引く形）。
 */
function packageConstants(
  sources: readonly SourceFile[],
): ReadonlyMap<string, readonly DataConstant[]> {
  const byPackage = new Map<string, Map<string, DataScan>>();
  for (const { path, source } of sources) {
    const relative = packageSource(path);
    if (relative === undefined) {
      continue;
    }
    const [packageName, rest] = relative;
    if (!rest.endsWith(".rs")) {
      continue;
    }
    const lexemes = asUtf16(lexSource(path, source), source);
    const measured = measuredSource(source, lexemes);
    let constants = byPackage.get(packageName);
    if (constants === undefined) {
      constants = new Map();
      byPackage.set(packageName, constants);
    }
    for (const constant of dataConstants(lexemes, measured)) {
      const scan = constants.get(constant.name);
      if (scan === undefined) {
        constants.set(constant.name, constant.scan);
      } else {
        scan.merge(constant.scan);
      }
    }
  }
  const table = new Map<string, readonly DataConstant[]>();
  for (const [packageName, constants] of byPackage) {
    table.set(
      packageName,
      [...constants].map(([name, scan]) => ({ name, scan })),
    );
  }
  return table;
}

/** テストの区画の始まり（UTF-16の添え字）。`use` でない項目に付いた最初の `#[cfg(test)]`。
 *
 * `#[cfg(test)] use …` の後ろのテストでないコードはテストとして見ない。
 */
function firstTestSection(source: string): number | undefined {
  const attribute = "#[cfg(test)]";
  let from = 0;
  for (;;) {
    const at = source.indexOf(attribute, from);
    if (at < 0) {
      return undefined;
    }
    let rest = source.slice(at + attribute.length);
    let closed = true;
    for (;;) {
      rest = trimStartWhitespace(rest);
      if (rest.startsWith("#[")) {
        const close = rest.indexOf("]");
        if (close < 0) {
          closed = false;
          break;
        }
        rest = rest.slice(close + 1);
      } else if (rest.startsWith("//")) {
        const newline = rest.indexOf("\n");
        rest = newline < 0 ? "" : rest.slice(newline);
      } else {
        break;
      }
    }
    if (closed) {
      if (rest.startsWith("pub")) {
        rest = trimStartWhitespace(rest.slice(3));
        if (rest.startsWith("(")) {
          const close = rest.indexOf(")");
          if (close < 0) {
            closed = false;
          } else {
            rest = rest.slice(close + 1);
          }
        }
      }
      if (closed) {
        const trimmed = trimStartWhitespace(rest);
        let isUse = false;
        if (trimmed.startsWith("use")) {
          const after = trimmed.slice(3);
          isUse = after.length > 0 && isWhiteSpace(after[0] ?? "");
        }
        if (!isUse) {
          return at;
        }
      }
    }
    from = at + attribute.length;
  }
}

/** テストの対象。 */
interface Target {
  readonly name: string;
  readonly path: string;
  readonly scan: DataScan;
}

/** `tests/<name>.rs` か `tests/<name>/main.rs` の `<name>`。共通の補助なら `undefined`。 */
function testTarget(
  packageName: string,
  rest: string,
  dirs: ReadonlySet<string>,
  flat: ReadonlySet<string>,
): string | undefined {
  if (rest.includes("/")) {
    const dir = rest.slice(0, rest.indexOf("/"));
    const key = `${packageName}/${dir}`;
    return dirs.has(key) || flat.has(key) ? dir : undefined;
  }
  return rest.endsWith(".rs") ? rest.slice(0, -3) : undefined;
}

/** テストの対象のディレクトリと、`tests/<name>.rs` の名前。 */
function targets(paths: readonly string[]): {
  readonly dirs: ReadonlySet<string>;
  readonly flat: ReadonlySet<string>;
} {
  const dirs = new Set<string>();
  const flat = new Set<string>();
  for (const path of paths) {
    const relative = testsRelative(path);
    if (relative === undefined) {
      continue;
    }
    const [packageName, rest] = relative;
    const slash = rest.indexOf("/");
    if (slash >= 0) {
      const dir = rest.slice(0, slash);
      if (rest.slice(slash + 1) === "main.rs" && !dir.includes("/")) {
        dirs.add(`${packageName}/${dir}`);
      }
    } else if (rest.endsWith(".rs")) {
      let name = rest;
      while (name.endsWith(".rs")) {
        name = name.slice(0, -3);
      }
      flat.add(`${packageName}/${name}`);
    }
  }
  return { dirs, flat };
}

/** `crates/<package>/tests/<rest>`。 */
function testsRelative(path: string): readonly [string, string] | undefined {
  return packageRelative(path, "tests/");
}

/** `crates/<package>/src/<rest>`、または同じパッケージの `tests/<rest>`。 */
function packageSource(path: string): readonly [string, string] | undefined {
  return srcRelative(path) ?? testsRelative(path);
}

/** `crates/<package>/src/<rest>`。 */
function srcRelative(path: string): readonly [string, string] | undefined {
  return packageRelative(path, "src/");
}

/** `crates/<package>/<subdirectory><rest>`。 */
function packageRelative(
  path: string,
  subdirectory: string,
): readonly [string, string] | undefined {
  const prefix = "crates/";
  if (!path.startsWith(prefix)) {
    return undefined;
  }
  const rest = path.slice(prefix.length);
  const slash = rest.indexOf("/");
  if (slash < 0) {
    return undefined;
  }
  const packageName = rest.slice(0, slash);
  const after = rest.slice(slash + 1);
  if (!after.startsWith(subdirectory)) {
    return undefined;
  }
  if (packageName.length === 0 || packageName.includes("/")) {
    return undefined;
  }
  return [packageName, after.slice(subdirectory.length)];
}

/** pytest が拾う名前か。 */
function isPythonTest(rest: string): boolean {
  const name = rest.slice(rest.lastIndexOf("/") + 1);
  return name.startsWith("test_") && name.slice(-3).toLowerCase() === ".py";
}

/** Python のテストの接頭辞。 */
function pythonViolations(file: string, rest: string, source: string): readonly Violation[] {
  const name = rest.slice(rest.lastIndexOf("/") + 1);
  const prefixed = name.startsWith("test_fetched_") || name.startsWith("test_captured_");
  const reads = pythonReads(source);
  let bare = name;
  while (bare.startsWith("test_")) {
    bare = bare.slice("test_".length);
  }
  if (reads[0] && !prefixed) {
    return [
      {
        path: file,
        line: reads[1],
        message:
          `the Python test \`${name}\` reads the data; rename it to ` +
          `test_fetched_${bare} or test_captured_${bare}`,
      },
    ];
  }
  if (prefixed && !reads[0]) {
    return [
      {
        path: file,
        line: undefined,
        message: `the Python test \`${name}\` has a data prefix but reads no data`,
      },
    ];
  }
  return [];
}

/** Python の中のデータのパス。`(読むか, 行)`。 */
function pythonReads(source: string): readonly [boolean, number | undefined] {
  const lines = source.split("\n");
  for (let index = 0; index < lines.length; index += 1) {
    const code = (lines[index] ?? "").split("#")[0] ?? "";
    const literal = code.includes('"data"') || code.includes("'data'");
    const part = ['"fetched"', "'fetched'", '"user"', "'user'"].some((text) => code.includes(text));
    if (
      code.includes("data/fetched") ||
      code.includes("data/dev/eye") ||
      code.includes("data/user/eye") ||
      (literal && part)
    ) {
      return [true, index + 1];
    }
  }
  return [false, undefined];
}

/** 共通の関数がデータを読むのに、一覧に無ければ違反にする。 */
function functionViolations(
  file: string,
  source: string,
  constants: readonly DataConstant[],
): readonly Violation[] {
  const lexemes = asUtf16(lexSource(file, source), source);
  const measured = measuredSource(source, lexemes);
  const code = codeOnly(source, lexemes);
  const starts = lineStartsUtf16(code);
  const violations: Violation[] = [];
  for (const found of functions(code)) {
    const scan = scanRange(measured, lexemes, found.start, found.end, []);
    // モジュールの段の定数にデータのパスがあれば、その名前を使う関数もデータを読む。
    for (const constant of constants) {
      const at = findIdentifier(code, found.start, found.end, constant.name);
      if (at !== undefined) {
        scan.mergeAt(constant.scan, lineAt(starts, at));
      }
    }
    if (scan.any() && !dataFunctions().includes(found.name)) {
      violations.push({
        path: file,
        line: scan.line ?? lineAt(starts, found.start),
        message:
          `\`${found.name}\` reads the data but is not in ` +
          "`FETCHED_FUNCTIONS` or `CAPTURED_FUNCTIONS`; add it so the tests that call it are found",
      });
    }
  }
  return violations;
}

/**
 * モジュールの段の `const`・`static` のうち、値にデータのパスを持つもの。
 *
 * その名前を使う関数は、パスを直接書かなくてもデータを読む。
 */
function dataConstants(lexemes: readonly Lexeme[], measured: string): readonly DataConstant[] {
  const constants: DataConstant[] = [];
  const blocks: boolean[] = [];
  const starts = lineStartsUtf16(measured);
  let index = 0;
  while (index < lexemes.length) {
    const lexeme = lexemes[index];
    if (lexeme === undefined) {
      break;
    }
    if (lexeme.kind === "code") {
      const lifetimeStatic = lexeme.text === "static" && lexemes[index - 1]?.text === "'";
      // ファイルの直下と `mod`・`impl`・`trait` の中だけを見る。関数の中の `const` は数えない。
      if (
        blocks.every((module) => module) &&
        !lifetimeStatic &&
        (lexeme.text === "const" || lexeme.text === "static")
      ) {
        let nameIndex: number | undefined;
        let name: string | undefined;
        for (let at = index + 1; at < lexemes.length; at += 1) {
          const next = lexemes[at];
          if (next === undefined || next.kind !== "code") {
            continue;
          }
          if (next.text === "mut") {
            continue;
          }
          // `const fn`・`const unsafe fn` は定数の宣言ではない。
          if (next.text === "fn" || next.text === "unsafe") {
            break;
          }
          const found = IDENTIFIER_START.exec(next.text);
          if (found !== null) {
            nameIndex = at;
            name = found[0];
            break;
          }
        }
        if (nameIndex !== undefined && name !== undefined) {
          let end = lexemes.length;
          let inner = 0;
          for (let at = nameIndex + 1; at < lexemes.length; at += 1) {
            const next = lexemes[at];
            if (next === undefined || next.kind !== "code") {
              continue;
            }
            let closed = false;
            for (const symbol of next.text.matchAll(CONST_TOKENS)) {
              const c = symbol[0];
              if (c === "{") {
                inner += 1;
              } else if (c === "}") {
                inner = Math.max(0, inner - 1);
              } else if (c === ";" && inner === 0) {
                end = at;
                closed = true;
                break;
              }
            }
            if (closed) {
              break;
            }
          }
          const from = lexemes[nameIndex]?.end ?? 0;
          const to = lexemes[end]?.start ?? measured.length;
          const scan = scanLexemes(lexemes, from, to, []);
          const split = splitPath(measured, starts, from, to, []);
          if (split !== undefined) {
            scan.mark(split.fetched, split.line);
          }
          if (scan.any()) {
            constants.push({ name, scan });
          }
        }
      }
      for (const c of lexeme.text) {
        if (c === "{") {
          blocks.push(blockIsModule(lexemes, index));
        } else if (c === "}") {
          blocks.pop();
        }
      }
    }
    index += 1;
  }
  return constants;
}

/** 先頭の識別子（文字は Rust の `char::is_alphanumeric` と `_`）。 */
const IDENTIFIER_START = new RegExp(`^[${IDENTIFIER_CHARS}]+`, "u");

/** `index` の `{` が `mod`・`impl`・`trait` のものか（関数の中の `const` を除くため）。 */
function blockIsModule(lexemes: readonly Lexeme[], index: number): boolean {
  let at = index;
  while (at > 0) {
    at -= 1;
    const lexeme = lexemes[at];
    if (lexeme === undefined || lexeme.kind !== "code") {
      continue;
    }
    switch (lexeme.text) {
      case ";":
      case "{":
      case "}":
        return false;
      case "mod":
      case "impl":
      case "trait":
        return true;
      case "fn":
      case "struct":
      case "enum":
      case "union":
        return false;
      default:
        break;
    }
  }
  return false;
}

/**
 * `text` の `[start, end)` の中で、識別子として独立した `name` の最初の位置。
 *
 * 前後の文字は後読み・先読みで見る。位置は `text` 全体のUTF-16の添え字。
 */
function findIdentifier(
  text: string,
  start: number,
  end: number,
  name: string,
): number | undefined {
  const pattern = identifierPattern(name, "gu");
  pattern.lastIndex = start;
  const found = pattern.exec(text);
  if (found === null || found.index + found[0].length > end) {
    return undefined;
  }
  return found.index;
}

/** ファイルの中の `fn` の名前と本体の範囲（UTF-16の添え字）。 */
interface FunctionRange {
  readonly name: string;
  readonly start: number;
  readonly end: number;
}

/**
 * コードの `fn <名前>` を探し、本体の範囲を返す。
 *
 * 見つけた関数の本体は飛ばす。関数の中の `fn` は、外側の関数の本体として走査される。
 */
function functions(code: string): readonly FunctionRange[] {
  const out: FunctionRange[] = [];
  FN_DECLARATION.lastIndex = 0;
  for (;;) {
    const found = FN_DECLARATION.exec(code);
    if (found === null) {
      return out;
    }
    const name = found.groups?.["name"];
    const open = code.indexOf("{", found.index + found[0].length);
    if (name === undefined || open < 0) {
      continue;
    }
    const close = matchingBrace(code, open);
    if (close === undefined) {
      continue;
    }
    out.push({ name, start: open + 1, end: close });
    FN_DECLARATION.lastIndex = close + 1;
  }
}

/** `open` の `{` に対応する `}` の位置。 */
function matchingBrace(text: string, open: number): number | undefined {
  let depth = 0;
  BRACES.lastIndex = open;
  for (;;) {
    const found = BRACES.exec(text);
    if (found === null) {
      return undefined;
    }
    if (found[0] === "{") {
      depth += 1;
    } else {
      depth -= 1;
      if (depth === 0) {
        return found.index;
      }
    }
  }
}

/** `text` の中に、識別子として独立した `name` があるか。 */
function hasIdentifier(text: string, name: string): boolean {
  return identifierPattern(name, "u").test(text);
}

/** ソースを字句に分ける。失敗はファイル名つきのエラー。 */
function lexSource(file: string, source: string): readonly Lexeme[] {
  try {
    return lex(source);
  } catch (error) {
    throw new Error(`${file}: ${describeError(error)}`, { cause: error });
  }
}

/** コードポイントの添え字をUTF-16の添え字に直す。 */
function asUtf16(lexemes: readonly Lexeme[], source: string): readonly Lexeme[] {
  const offsets = [0];
  let unit = 0;
  for (const c of source) {
    unit += c.length;
    offsets.push(unit);
  }
  return lexemes.map((lexeme) => ({
    ...lexeme,
    start: offsets[lexeme.start] ?? 0,
    end: offsets[lexeme.end] ?? 0,
  }));
}

/** コメントと文字列を空白にしたコード。波括弧の対応を数えるため。 */
function codeOnly(source: string, lexemes: readonly Lexeme[]): string {
  return blankRanges(
    source,
    lexemes.filter((lexeme) => lexeme.kind !== "code").map((lexeme) => [lexeme.start, lexeme.end]),
  );
}

/** コメントと、文字列の接頭辞（`r`・`#`・`b` など）と末尾の `#` を空白にしたソース。
 *
 * 文字の位置と行は元のソースと同じ。文字列の中身はそのまま残す。
 */
function measuredSource(source: string, lexemes: readonly Lexeme[]): string {
  const ranges: [number, number][] = [];
  for (const lexeme of lexemes) {
    if (lexeme.kind === "comment") {
      ranges.push([lexeme.start, lexeme.end]);
    } else if (lexeme.kind === "string") {
      const text = source.slice(lexeme.start, lexeme.end);
      const first = text.indexOf('"');
      const last = text.lastIndexOf('"');
      if (first >= 0 && last >= 0) {
        if (first > 0) {
          ranges.push([lexeme.start, lexeme.start + first]);
        }
        if (last + 1 < text.length) {
          ranges.push([lexeme.start + last + 1, lexeme.end]);
        }
      }
    }
  }
  return blankRanges(source, ranges);
}

/** `ranges` を空白にする。改行は残し、UTF-16の長さは変えない。
 *
 * サロゲートペア（絵文字など）を空白1つにすると、後の字句の位置がずれて末尾の字句を取りこぼす。1文字はUTF-16で同じ長さの空白にする。
 */
function blankRanges(source: string, ranges: readonly (readonly [number, number])[]): string {
  const sorted = ranges.toSorted((a, b) => a[0] - b[0]);
  let out = "";
  let at = 0;
  for (const [start, end] of sorted) {
    if (start > at) {
      out += source.slice(at, start);
    }
    out += source.slice(start, end).replace(/[^\n]/gu, (c) => " ".repeat(c.length));
    at = end;
  }
  return out + source.slice(at);
}

/** `#[ignore]` の付いたテストの本体の範囲（UTF-16の添え字）。 */
function ignoredRanges(code: string): readonly (readonly [number, number])[] {
  const starts = lineStartsUtf16(code);
  const ranges: [number, number][] = [];
  let pending = false;
  for (let line = 0; line < starts.length; line += 1) {
    const start = starts[line] ?? 0;
    const end = starts[line + 1] ?? code.length;
    const text = code.slice(start, end);
    const trimmed = trimWhitespace(text);
    if (trimmed.startsWith("#[")) {
      if (trimmed.includes("ignore")) {
        pending = true;
      }
      continue;
    }
    if (!pending) {
      continue;
    }
    const found = FN_TOKEN.exec(text);
    if (found === null) {
      continue;
    }
    const open = code.indexOf("{", start + found.index + found[0].length);
    if (open < 0) {
      continue;
    }
    const close = matchingBrace(code, open);
    if (close === undefined) {
      continue;
    }
    ranges.push([start + found.index, close + 1]);
    pending = false;
  }
  return ranges;
}

/** 行の先頭の位置（UTF-16の添え字）。 */
function lineStartsUtf16(text: string): readonly number[] {
  const starts = [0];
  let at = text.indexOf("\n");
  while (at >= 0) {
    starts.push(at + 1);
    at = text.indexOf("\n", at + 1);
  }
  return starts;
}

/** `index` の行（1から）。 */
function lineAt(starts: readonly number[], index: number): number {
  return partitionPoint(starts, (start) => start <= index);
}

/** データを読む箇所の走査結果。 */
class DataScan {
  fetched = false;
  captured = false;
  /** 最初に見つけた行。 */
  line: number | undefined = undefined;

  any(): boolean {
    return this.fetched || this.captured;
  }

  merge(other: DataScan): void {
    this.fetched = this.fetched || other.fetched;
    this.captured = this.captured || other.captured;
    if (other.line !== undefined) {
      this.line = Math.min(this.line ?? other.line, other.line);
    }
  }

  mark(fetched: boolean, line: number): void {
    this.fetched = this.fetched || fetched;
    this.captured = this.captured || !fetched;
    this.line = Math.min(this.line ?? line, line);
  }

  /** 別の走査の結果を、使った行 `line` で合わせる。定数のように宣言と使用で行が違うときに使う。 */
  mergeAt(other: DataScan, line: number): void {
    this.fetched = this.fetched || other.fetched;
    this.captured = this.captured || other.captured;
    if (other.any()) {
      this.line = Math.min(this.line ?? line, line);
    }
  }
}

/** `start` から後ろを走査する。`skipIgnored` なら `#[ignore]` のテストを除く。 */
function scanSource(
  file: string,
  source: string,
  start: number,
  skipIgnored: boolean,
  constants: readonly DataConstant[],
): DataScan {
  const lexemes = asUtf16(lexSource(file, source), source);
  const measured = measuredSource(source, lexemes);
  const code = codeOnly(source, lexemes);
  const starts = lineStartsUtf16(code);
  const ignored = skipIgnored ? ignoredRanges(code) : [];
  const scan = scanRange(measured, lexemes, start, code.length, ignored);
  // ほかのファイルの定数を使うテストも、データを読む。
  for (const constant of constants) {
    const at = findIdentifier(code, start, code.length, constant.name);
    if (at !== undefined) {
      scan.mergeAt(constant.scan, lineAt(starts, at));
    }
  }
  return scan;
}

/** 字句と、分けて組み立てたパスの両方を走査する。 */
function scanRange(
  measured: string,
  lexemes: readonly Lexeme[],
  start: number,
  end: number,
  ignored: readonly (readonly [number, number])[],
): DataScan {
  const starts = lineStartsUtf16(measured);
  const scan = scanLexemes(lexemes, start, end, ignored);
  const split = splitPath(measured, starts, start, end, ignored);
  if (split !== undefined) {
    scan.mark(split.fetched, split.line);
  }
  scanDataDirsPlaces(measured, starts, start, end, ignored, scan);
  return scan;
}

/** 位置 `at` が `#[ignore]` のテストの中か。 */
function isIgnored(ignored: readonly (readonly [number, number])[], at: number): boolean {
  return ignored.some(([first, last]) => at >= first && at < last);
}

/** `data_dirs().eye_sessions()` のように、`DataDirs` のAPIから引いた名前で取得と撮影を分ける。
 *
 * 関数の名前（`data_dirs`）だけでは、撮影を読むテストに `fetched_` を付けても通ってしまう。
 */
function scanDataDirsPlaces(
  measured: string,
  starts: readonly number[],
  start: number,
  end: number,
  ignored: readonly (readonly [number, number])[],
  scan: DataScan,
): void {
  const text = measured.slice(start, end);
  for (const found of text.matchAll(DATA_DIRS_CALLS)) {
    const at = start + found.index;
    if (isIgnored(ignored, at)) {
      continue;
    }
    const method = found.groups?.["method"];
    if (method === undefined) {
      continue;
    }
    const fetched = FETCHED_PLACES.includes(method);
    const captured = CAPTURED_PLACES.includes(method);
    if (fetched || captured) {
      scan.mark(fetched, lineAt(starts, at));
    }
  }
}

/** `data_dirs()` の後ろの `.name`。 */
const DATA_DIRS_CALLS = /data_dirs\s*\(\s*\)\s*\.\s*(?<method>[A-Za-z_][A-Za-z0-9_]*)/gu;

/** `Path::new("data").join("fetched")` のように分けて組み立てたデータのパス。
 *
 * 完成した `"data/fetched"` だけを見ると、この形を見逃す。
 * コメントは空白にし、raw 文字列の接頭辞を落とした `measured` の上で見る（文字の位置は元のソースと同じ）。
 */
function splitPath(
  measured: string,
  starts: readonly number[],
  start: number,
  end: number,
  ignored: readonly (readonly [number, number])[],
): { readonly fetched: boolean; readonly line: number } | undefined {
  const text = measured.slice(start, end);
  let at: number | undefined;
  for (const found of text.matchAll(SPLIT_DATA)) {
    const position = start + found.index;
    if (!isIgnored(ignored, position)) {
      at = position;
      break;
    }
  }
  if (at === undefined) {
    return undefined;
  }
  const fetched = SPLIT_FETCHED.test(text);
  const captured = SPLIT_CAPTURED.test(text);
  if (!fetched && !captured) {
    return undefined;
  }
  return { fetched, line: lineAt(starts, at) };
}

const SPLIT_DATA = /(?:Path::new|PathBuf::from|\.join|\.push)\s*\(\s*"data"\s*\)/gu;
const SPLIT_FETCHED = /(?:Path::new|PathBuf::from|\.join|\.push)\s*\(\s*"fetched(?:\/|")/u;
const SPLIT_CAPTURED = /(?:Path::new|PathBuf::from|\.join|\.push)\s*\(\s*"(?:user|dev)(?:\/|")/u;

/** 字句の範囲を走査する。 */
function scanLexemes(
  lexemes: readonly Lexeme[],
  start: number,
  end: number,
  ignored: readonly (readonly [number, number])[],
): DataScan {
  const scan = new DataScan();
  for (const lexeme of lexemes) {
    if (lexeme.start < start || lexeme.end > end) {
      continue;
    }
    if (isIgnored(ignored, lexeme.start)) {
      continue;
    }
    if (lexeme.kind === "code") {
      for (const name of FETCHED_FUNCTIONS) {
        if (hasIdentifier(lexeme.text, name)) {
          scan.mark(true, lexeme.line);
        }
      }
      for (const name of CAPTURED_FUNCTIONS) {
        if (hasIdentifier(lexeme.text, name)) {
          scan.mark(false, lexeme.line);
        }
      }
    } else if (lexeme.kind === "string") {
      const body = stringBody(lexeme.text);
      if (body !== undefined) {
        if (body.includes("data/fetched")) {
          scan.mark(true, lexeme.line);
        }
        if (body.includes("data/dev/eye") || body.includes("data/user/eye")) {
          scan.mark(false, lexeme.line);
        }
      }
    }
  }
  return scan;
}

/** 文字列リテラルの内側。接頭辞（`b`・`c`・`r`）・raw 文字列の `#`・引用符を落とす。 */
function stringBody(text: string): string | undefined {
  const rest = text.replace(/^(?:br|cr|r|b|c)/u, "");
  const hashes = /^#*/u.exec(rest)?.[0].length ?? 0;
  const quoted = rest.slice(hashes);
  if (!quoted.startsWith('"')) {
    return undefined;
  }
  const body = quoted.slice(1);
  const end = body.length - 1 - hashes;
  return end < 0 ? undefined : body.slice(0, end);
}

/** `crates/` の下の、追跡しているファイルと無視していない未追跡のファイルの並び。 */
async function gitLsFiles(root: string): Promise<readonly string[]> {
  let result: ProcessResult;
  try {
    result = await runProcess(
      "git",
      ["-C", root, "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", "crates"],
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
  const found: string[] = [];
  for (const path of paths) {
    try {
      if ((await stat(join(root, path))).isFile()) {
        found.push(path);
      }
    } catch {
      // 消してまだステージしていないファイルは読めないので除く。
    }
  }
  return found;
}

/** 検査に要るファイルだけを読む。 */
async function readSources(
  root: string,
  listed: readonly string[],
): Promise<readonly SourceFile[]> {
  const sources: SourceFile[] = [];
  for (const path of listed) {
    if (path.endsWith(".rs") || isReadablePythonTest(path)) {
      sources.push({ path, source: await read(root, path) });
    }
  }
  return sources;
}

/** 読む Python のテストか（`tests/` の下の pytest のテストだけ）。 */
function isReadablePythonTest(path: string): boolean {
  const relative = testsRelative(path);
  return relative !== undefined && isPythonTest(relative[1]);
}

/** ファイルをUTF-8の文字列として読む。不正なバイト列は置換する。 */
async function read(root: string, path: string): Promise<string> {
  const full = join(root, path);
  try {
    const bytes = await readFile(full);
    return new TextDecoder("utf-8", { fatal: false, ignoreBOM: true }).decode(bytes);
  } catch (error) {
    throw new Error(`cannot read ${full}: ${describeError(error)}`, { cause: error });
  }
}
