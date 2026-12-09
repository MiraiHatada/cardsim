// `pnpm ward ja-style`：差分に入った日本語の文体を機械的に検査する。
//
// `pnpm ward ja-style <base> [<head>]`。
// 差分の始まりは `<base>` と `<head>`（言わなければ `HEAD`）の分岐点、終わりは `<head>`（言わなければ作業ツリーと索引）。
// `<base>` が分岐点より先へ進んでいても、`<base>` の側だけで直した行は見ない。
// 分岐点から足された・変わった行のうち、日本語を含むものだけを見る（行の幅は日本語の有無によらず見る）。
//
// - `.rs`・`.py`・`.ps1`（`.psm1`・`.psd1` も同じ書き方）：コメントと Python の docstring。
//   文字列リテラルの中はコメントとして読まない。複数行の生文字列も読む。
// - `.ts`：`//` と `/* */`。文字列とテンプレートのリテラル（`${}` の入れ子も）の中はコメントとして読まない。
//   正規表現リテラルの始まりは直前の字から推し量る（除算と紛れうる所は、その制限のまま）。
// - `.toml`・`.yaml`・`.yml`：`#` から行末まで。文字列の中の `#` はコメントとして読まない。
//   toml では基本・リテラル・複数行の文字列を読み、yaml では引用を読む。yaml の `#` は、行頭か空白の直後のときだけコメントの始まりになる。
// - `.md`：先頭のディレクトリが `dev`（`sessions` を除く）・`docs`・`crates` のものと、README。
//   crate の中の文書は、言語仕様のように正の文書になりうるので、置いたときに漏れないよう全部を見る。
//   フェンスのコードブロックの中は除く。
// - 公式の文面を写した区画（`《文面:…》` の行と、続く `｜` の行）は、文体の判定をしない。
//   印の無い `｜` の行は違反にする。
// - バッククォートの中は引用された字句なので、どの判定もしない。
// - `<head>` を渡さないときは、追跡していない新しいファイルも全部の行が足された行として見る。
// - 行の幅は、コメントの行すべてで、物理的な行（コメントの印・字下げ・同じ行のコードも含む）で測る。全角は2桁、ほかは1桁、タブは4桁。
//   150桁以下の行は何文あってもよく、150桁を超える行は1文だけ、どの行も200桁を超えない。
//   `.md`・公式の文面の写し・URLを含む行の200桁は見ない。
//
// `pnpm ward ja-style --fix-width [<file>…]`：幅の決まりに反したコメントの行を、文の切れ目で改行する。
// ファイルを渡さなければ、追跡していて ja-style が見るファイルを全部直す。直せなかった行は残して報告する。
//
// 違反が1つでもあれば終了コード1。注意は数を出すだけで、終了コードに影響しない。
import { writeFile } from "node:fs/promises";
import { isAbsolute, join, relative, resolve, sep } from "node:path";
import { parseArgs } from "node:util";

import { startCommand } from "../../lib/arguments.ts";
import { listFiles } from "../../lib/git.ts";
import { readDevRepo } from "../../lib/devrepo.ts";
import { describeError } from "../../lib/json.ts";
import { refsWords } from "../refs/words-read.ts";

import { inScope, isMarkdown, isPython } from "./path.ts";
import { proseByLine } from "./prose.ts";
import { pythonProse } from "./python.ts";
import { readWorktree } from "./read.ts";
import { Findings } from "./rules.ts";
import { collectAllSources, collectSources, type Source } from "./sources.ts";
import { splitWidthLines, unfixableWidthLines, type UnfixableLine } from "./wrap.ts";

/** 集めたファイルを判定し、報告を書く。 */
async function checkSources(root: string, sources: readonly Source[]): Promise<number> {
  const pythons = await pythonProse(
    root,
    sources
      .filter((source) => isPython(source.file.path))
      .map((source) => ({ path: source.file.path, source: source.content })),
  );
  const repo = await readDevRepo(root);
  const findings = new Findings(
    repo.shape === "development" ? refsWords(repo.sections) : undefined,
  );
  for (const source of sources) {
    const lines = source.content.split("\n");
    const prose = isPython(source.file.path)
      ? (pythons.get(source.file.path) ?? new Map<number, string>())
      : proseByLine(source.file.path, lines);
    findings.checkFile(source.file, lines, prose);
  }
  const report = findings.write();
  process.stdout.write(report.text);
  return report.code;
}

/** 使い方の文。 */
const USAGE = [
  "usage:",
  "  pnpm ward ja-style <base> [<head>]",
  "  pnpm ward ja-style --all",
  "  pnpm ward ja-style --fix-width [<file>...]",
  "  pnpm ward ja-style --help",
  "",
  "Checks the style of the Japanese in the lines that <base>..<head> added or changed, and",
  "the width of every comment line (with or without Japanese; .md files are not measured).",
  "Without <head>, the working tree and the index are checked; without <base> the command exits 2.",
  "--all checks every line of every tracked file that the check reads, not only the changes.",
  "",
  "--fix-width splits comment lines that are wider than 150 columns and hold two or more",
  "sentences at the sentence ends. Without files, it fixes every tracked file that the check",
  "reads. Lines it cannot split are printed as UNFIXED and left for a person: a sentence alone",
  "wider than 200 columns, or a comment whose marker the command cannot rewrite. The command",
  "exits 1 while such lines remain.",
].join("\n");

/** 引数のパスを、リポジトリの中の `/` 区切りのパスにする。リポジトリの外なら `undefined`。 */
function repositoryPath(root: string, path: string): string | undefined {
  const rest = relative(root, resolve(root, path));
  if (rest === "" || isAbsolute(rest) || rest === ".." || rest.startsWith(`..${sep}`)) {
    return undefined;
  }
  return rest.split(sep).join("/");
}

/** 追跡していて、ja-style が本文を読むファイル。`.md` は幅を見ないので除く。 */
async function trackedFiles(root: string): Promise<string[]> {
  return (await listFiles(root, "tracked")).filter((path) => inScope(path) && !isMarkdown(path));
}

/** `--fix-width` を回し、直した行と直せなかった行を報告する。 */
async function runFixWidth(root: string, paths: readonly string[]): Promise<number> {
  const explicit = paths.length > 0;
  let files: string[];
  if (!explicit) {
    try {
      files = await trackedFiles(root);
    } catch (error) {
      console.error(describeError(error));
      return 1;
    }
  } else {
    files = [];
    for (const path of paths) {
      const relativePath = repositoryPath(root, path);
      if (relativePath === undefined) {
        console.error(`not in the repository: ${path}`);
        return 2;
      }
      if (!inScope(relativePath)) {
        console.error(`not a file the check reads: ${path}`);
        return 2;
      }
      if (!isMarkdown(relativePath)) {
        files.push(relativePath);
      }
    }
  }
  let changed = 0;
  let added = 0;
  const unfixable: (UnfixableLine & { readonly path: string })[] = [];
  for (const path of files) {
    const content = await readWorktree(root, path);
    if (content === undefined) {
      if (explicit) {
        console.error(`cannot read: ${path}`);
        return 2;
      }
      continue;
    }
    const lines = content.split("\n");
    // Python の本文は `#` と docstring の構文木を読んで得るので、このコマンドでは Python に任せる。
    const python = isPython(path);
    const input = python
      ? ((await pythonProse(root, [{ path, source: content }])).get(path) ??
        new Map<number, string>())
      : proseByLine(path, lines);
    const fixedLines = splitWidthLines(path, lines, input);
    const text = fixedLines.join("\n");
    const output =
      text === content
        ? input
        : python
          ? ((await pythonProse(root, [{ path, source: text }])).get(path) ??
            new Map<number, string>())
          : proseByLine(path, fixedLines);
    if (text !== content) {
      await writeFile(join(root, path), text, "utf8");
      changed += 1;
      added += fixedLines.length - lines.length;
    }
    for (const line of unfixableWidthLines(fixedLines, output)) {
      unfixable.push({ path, ...line });
    }
  }
  let report = "";
  for (const line of unfixable) {
    report += `${"UNFIXED".padEnd(14)}${line.kind.padEnd(14)}${line.path}:${line.line}  ${line.width}桁 ${line.sentences}文\n`;
  }
  report += `${added} line(s) split, ${changed} file(s) changed, ${unfixable.length} line(s) left\n`;
  process.stdout.write(report);
  return unfixable.length === 0 ? 0 : 1;
}

/** 引数を読む。読めなければ理由を出して `undefined`。 */
function parseOptions(args: readonly string[]) {
  try {
    return parseArgs({
      args,
      options: {
        all: { type: "boolean" },
        "fix-width": { type: "boolean" },
      },
      allowPositionals: true,
      strict: true,
    });
  } catch (error) {
    console.error(describeError(error));
    return undefined;
  }
}

/** 引数を読み、検査を回して終了コードを返す。 */
export async function run(root: string, args: readonly string[]): Promise<number> {
  const names = { flags: ["--all", "--fix-width"], positionals: true };
  const start = startCommand(args, names, USAGE);
  if (start !== undefined) {
    return start;
  }
  const parsed = parseOptions(args);
  if (parsed === undefined) {
    return 2;
  }
  if (parsed.values.all === true && parsed.values["fix-width"] === true) {
    console.error("--all and --fix-width cannot be used together");
    return 2;
  }
  if (parsed.values["fix-width"] === true) {
    return runFixWidth(root, parsed.positionals);
  }
  if (parsed.values.all === true) {
    if (parsed.positionals.length > 0) {
      console.error(`unexpected argument: ${parsed.positionals[0] ?? ""}`);
      return 2;
    }
    try {
      return await checkSources(root, await collectAllSources(root));
    } catch (error) {
      console.error(describeError(error));
      return 1;
    }
  }
  const [base, head, extra] = parsed.positionals;
  if (base === undefined) {
    console.error("a base revision is required");
    return 2;
  }
  if (extra !== undefined) {
    console.error(`unexpected argument: ${extra}`);
    return 2;
  }
  try {
    return await checkSources(root, await collectSources(root, base, head));
  } catch (error) {
    console.error(describeError(error));
    return 1;
  }
}
