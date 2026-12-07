// `pnpm ward gui-layers`：`crates/gui` の中の依存の向き。
//
// クレートの中の境界はコンパイラが守らないので、ソースの字面で見張る。
// コメントと `#[cfg(test)]` の項目は数えない（テストの土台はビューを作ってよい）。
//
// - 画面の層は `cardsim-app` だけを読む。core の型・`Game`・合法手・カードの一覧を直接読まない。
// - 共有の部品（`widgets/`）は画面のモジュールを読まない。読むのは `WIDGET_DEPS` だけ。
// - 画面のフォルダはほかの画面を読まない。
// - 画面の部品のファイル（ビューの側のファイルの外）は状態のビューを読まず、`Context` も `cx.listener` も持たない。入力は呼び出し側から値で受ける。
import { readFile, readdir } from "node:fs/promises";
import { join, relative, sep } from "node:path";

import { compareCodePoints } from "../lib/order.ts";
import { blankTestItems, lex } from "../lib/rust-lex.ts";

/** 画面のフォルダ。 */
export interface Screen {
  /** `crates/gui/src` の下のフォルダ。モジュールの名前でもある。 */
  readonly dir: string;
  /** 状態を持つビューの型。部品はこれを読まない。 */
  readonly view: string;
  /** ビューの側のファイル（状態・入力の処理・配線・全体の組み立て・エンティティ）。フォルダからの相対。 */
  readonly viewFiles: readonly string[];
}

/** 検査の決まり。テストは小さなツリーと自分の決まりで回す。 */
export interface Rules {
  readonly src: string;
  readonly widgets: string;
  readonly widgetDeps: readonly string[];
  readonly screens: readonly Screen[];
}

export const RULES: Rules = {
  src: "crates/gui/src",
  widgets: "widgets",
  widgetDeps: ["palette", "art", "ids", "widgets"],
  screens: [
    {
      dir: "play",
      view: "PlayView",
      viewFiles: ["mod.rs", "view.rs", "layout.rs", "input.rs", "panels.rs", "agent.rs", "drag.rs"],
    },
  ],
};

/** 見つけた違反。`line` が0ならファイル全体。 */
export interface Problem {
  readonly path: string;
  readonly line: number;
  readonly message: string;
}

/** Rust の正規表現の `\w` と同じ文字（Unicode の単語構成文字）。 */
const WORD = String.raw`[\p{Alphabetic}\p{M}\p{Nd}\p{Pc}\p{Join_Control}]`;
/** Rust の `\b` の前側。 */
const WORD_START = `(?<!${WORD})`;
/** Rust の `\b` の後ろ側。 */
const WORD_END = `(?!${WORD})`;

/** 違反を書き出し、1つでもあれば1を返す。 */
export async function run(root: string): Promise<number> {
  let problems: readonly Problem[];
  try {
    problems = await check(root, RULES);
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    return 1;
  }
  for (const problem of problems) {
    if (problem.line === 0) {
      console.log(`${problem.path}: ${problem.message}`);
    } else {
      console.log(`${problem.path}:${problem.line}: ${problem.message}`);
    }
  }
  console.log(`gui-layers: ${problems.length} problems`);
  return problems.length === 0 ? 0 : 1;
}

/** `root` の下を `rules` で調べる。 */
export async function check(root: string, rules: Rules): Promise<readonly Problem[]> {
  const src = join(root, rules.src);
  const boundary = new RegExp(
    String.raw`cardsim_core|\.game\(\)|legal_actions|describe_action|\.catalog\(\)|\.db\(\)`,
    "u",
  );
  const cratePath = new RegExp(`${WORD_START}crate::(${WORD}+)`, "gu");
  const viewCode = new RegExp(
    `${WORD_START}Context<|\\.listener\\(|${WORD_START}WeakEntity${WORD_END}|${WORD_START}cx\\.entity\\(\\)`,
    "u",
  );
  const views = rules.screens.map(
    (screen) => new RegExp(`${WORD_START}${escapeRegExp(screen.view)}${WORD_END}`, "u"),
  );

  const problems: Problem[] = [];
  for (const file of await rustFiles(src)) {
    const path = relativePath(src, file);
    const display = `${rules.src}/${path}`;
    let source: string;
    try {
      source = await readFile(file, "utf8");
    } catch (error) {
      throw new Error(`${display}: ${error instanceof Error ? error.message : String(error)}`, {
        cause: error,
      });
    }
    let code: string;
    try {
      code = codeOnly(source);
    } catch (error) {
      throw new Error(`${display}: ${error instanceof Error ? error.message : String(error)}`, {
        cause: error,
      });
    }
    const inWidgets = path.startsWith(`${rules.widgets}/`);
    const screen = rules.screens.find((candidate) => path.startsWith(`${candidate.dir}/`));
    const partFile =
      screen !== undefined && !screen.viewFiles.includes(path.slice(screen.dir.length + 1));
    const lines = code.split("\n");
    for (let index = 0; index < lines.length; index += 1) {
      const line = lines[index] ?? "";
      const number = index + 1;
      const found = boundary.exec(line);
      if (found !== null) {
        problems.push({
          path: display,
          line: number,
          message: `the screens read only cardsim-app, not \`${found[0]}\``,
        });
      }
      for (const match of line.matchAll(cratePath)) {
        const module = match[1];
        if (module === undefined) {
          continue;
        }
        if (inWidgets && !rules.widgetDeps.includes(module)) {
          problems.push({
            path: display,
            line: number,
            message: `widgets must not read \`crate::${module}\``,
          });
        }
        if (
          screen !== undefined &&
          module !== screen.dir &&
          rules.screens.some((other) => other.dir === module)
        ) {
          problems.push({
            path: display,
            line: number,
            message: `the screen \`${screen.dir}\` must not read the screen \`${module}\``,
          });
        }
      }
      if (inWidgets && line.includes("super::super")) {
        problems.push({
          path: display,
          line: number,
          message: "widgets must not reach outside through `super::super`",
        });
      }
      if (inWidgets || partFile) {
        const partUse =
          viewCode.exec(line)?.[0] ??
          views
            .map((view) => view.exec(line))
            .find((match) => match !== null)
            ?.at(0);
        if (partUse !== undefined) {
          problems.push({
            path: display,
            line: number,
            message: `a part must not use \`${partUse}\`; take values and handlers from the caller`,
          });
        }
      }
    }
  }
  problems.sort((a, b) => {
    if (a.path !== b.path) {
      return compareCodePoints(a.path, b.path);
    }
    return a.line - b.line;
  });
  return problems;
}

/** コメントと `#[cfg(test)]` の項目を空白にしたソース。行の番号は変えない。 */
export function codeOnly(source: string): string {
  const withoutTests = blankTestItems(source);
  const chars = Array.from(withoutTests);
  for (const token of lex(withoutTests)) {
    if (token.kind !== "comment") {
      continue;
    }
    for (let index = token.start; index < token.end; index += 1) {
      if (chars[index] !== "\n") {
        chars[index] = " ";
      }
    }
  }
  return chars.join("");
}

/** `dir` の下の `.rs` を並べる（名前の順）。 */
async function rustFiles(dir: string): Promise<readonly string[]> {
  const entries = await readdir(dir, { recursive: true });
  const files = entries
    .filter((entry) => entry.endsWith(".rs"))
    .map((entry) => join(dir, entry))
    .toSorted(compareCodePoints);
  return files;
}

/** `base` からの相対パス。区切りは `/`。 */
function relativePath(base: string, file: string): string {
  return relative(base, file).split(sep).join("/");
}

/** 正規表現のリテラルに入れる文字を逃がす。 */
function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/gu, "\\$&");
}
