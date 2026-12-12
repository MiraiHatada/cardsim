// データのパスを持つ定数の解析。
import { isWhiteSpace, trimStartWhitespace } from "../../lib/ja-style-read.ts";
import type { Lexeme } from "../../lib/rust-lex.ts";

import type { SourceFile, Violation } from "./data-tests.ts";
import { packageSource } from "./paths.ts";
import {
  IDENTIFIER_START,
  asUtf16,
  blockIsModule,
  codeOnly,
  findIdentifier,
  functions,
  lexSource,
  lineAt,
  lineStartsUtf16,
  measuredSource,
} from "./rust.ts";
import { type DataScan, scanLexemes, scanRange, splitPath } from "./scan.ts";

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

/** 定数の終わりを探すための波括弧とセミコロン。 */
const CONST_TOKENS = /[{};]/gu;

/** データを読む共通の関数の名前すべて。 */
function dataFunctions(): readonly string[] {
  return [...FETCHED_FUNCTIONS, ...CAPTURED_FUNCTIONS];
}

/** データのパスを持つ定数。 */
export interface DataConstant {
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
export function packageConstants(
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
export function firstTestSection(source: string): number | undefined {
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

/** 共通の関数がデータを読むのに、一覧に無ければ違反にする。 */
export function functionViolations(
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
    if (scan.user) {
      violations.push({
        path: file,
        line: scan.userLine,
        message:
          `\`${found.name}\` reads the real data directory's user/; ` +
          "the captures for the tests are copied to data/dev/eye/sessions/",
      });
    } else if (scan.any() && !dataFunctions().includes(found.name)) {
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
            if (split.user) {
              scan.markUser(split.line);
            } else {
              scan.mark(split.fetched, split.line);
            }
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
