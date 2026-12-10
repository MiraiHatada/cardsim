// `pnpm ward gui-layers`：画面の crate が、隠れた情報に触れる書き方をしていないか。
//
// crate どうしの向きは段の表とコンパイラが守る。
// `cardsim-app` が返す型からは、`use` を書かなくても対局（`Game`）とカードの一覧へ届いてしまうので、ソースの字面で見張る。
// 画面がこれらを直に読むと、伏せた手札や山札を出してしまう。
// コメントと `#[cfg(test)]` の項目は数えない。
import { readFile, readdir } from "node:fs/promises";
import { join, relative, sep } from "node:path";

import { compareCodePoints } from "../lib/order.ts";
import { blankTestItems, lex } from "../lib/rust-lex.ts";

/** 見つけた違反。 */
export interface Problem {
  readonly path: string;
  readonly line: number;
  readonly message: string;
}

/** `cardsim-app` を通さずに対局とカードへ届く書き方。 */
const BOUNDARY = /cardsim_core|\.game\(\)|legal_actions|describe_action|\.catalog\(\)|\.db\(\)/u;
/** 違反を書き出し、1つでもあれば1を返す。 */
export async function run(root: string): Promise<number> {
  let problems: readonly Problem[];
  try {
    problems = await check(root);
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    return 1;
  }
  for (const problem of problems) {
    console.log(`${problem.path}:${problem.line}: ${problem.message}`);
  }
  console.log(`gui-layers: ${problems.length} problems`);
  return problems.length === 0 ? 0 : 1;
}

/** `root` の下の、すべての画面の crate を調べる。 */
export async function check(root: string): Promise<readonly Problem[]> {
  const problems: Problem[] = [];
  for (const dir of await screenCrates(root)) {
    const src = join(root, dir, "src");
    for (const file of await rustFiles(src)) {
      const path = `${dir}/src/${relativePath(src, file)}`;
      let code: string;
      try {
        code = codeOnly(await readFile(file, "utf8"));
      } catch (error) {
        throw new Error(`${path}: ${error instanceof Error ? error.message : String(error)}`, {
          cause: error,
        });
      }
      for (const [index, line] of code.split("\n").entries()) {
        const found = BOUNDARY.exec(line);
        if (found !== null) {
          problems.push({
            path,
            line: index + 1,
            message: `the screens read only cardsim-app, not \`${found[0]}\``,
          });
        }
      }
    }
  }
  return problems;
}

/** 画面の crate のディレクトリ（`crates/gui` と `crates/gui-*`）。1つも無ければ、名前が変わって何も見ていないので落とす。 */
async function screenCrates(root: string): Promise<readonly string[]> {
  const dirs = (await readdir(join(root, "crates")))
    .filter((name) => name === "gui" || name.startsWith("gui-"))
    .toSorted(compareCodePoints);
  if (dirs.length === 0) {
    throw new Error("crates/ has no screen crate (gui or gui-*)");
  }
  return dirs.map((name) => `crates/${name}`);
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
