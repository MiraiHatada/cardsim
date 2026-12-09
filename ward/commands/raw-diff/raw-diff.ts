// `pnpm ward raw-diff`：取得した一次資料の2つの版を比べる（`data/fetched` と `data/fetched/history`）。
//
// 比べるファイルは Cygames, Inc. の著作物。結果は標準出力と `--json` のファイルにだけ出し、コミットも再配布もしない。
//
// 種類：`cards`・`glossary`・`keywords`・`faq`。
// 版は `current`（`data/fetched/<kind>.json`）、history のファイルの取得日時の頭、または `.json` のパス。
//
// ```text
// pnpm ward raw-diff list [<kind>...]
// pnpm ward raw-diff diff glossary
// pnpm ward raw-diff diff cards <取得日時> current --json out.json
// ```
//
// カードの差分は数値、段の先頭のキーワード、効果文（基本と進化）、Q&A、別の形、その他に分ける。
// `--json` はカードの改訂履歴の逆パッチを書くための入力になる。
import { mkdir, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { parseArgs } from "node:util";

import { exists } from "../../lib/fs.ts";
import { startCommand } from "../../lib/arguments.ts";
import { describeError } from "../../lib/json.ts";
import { UsageError } from "../../lib/usage.ts";
import { diffEntries, entries } from "./diff.ts";
import { diffJson, pretty, render } from "./report.ts";
import {
  fetchedAtOf,
  historyFiles,
  KINDS,
  load,
  placeAt,
  rawDir,
  resolveVersion,
  stampOfFile,
  type Place,
} from "./versions.ts";

// --- コマンド ---------------------------------------------------------------

/** `diff` の引数。 */
interface DiffArguments {
  readonly kind: string;
  readonly old: string | undefined;
  readonly new: string | undefined;
  readonly json: string | undefined;
}

/** `diff` の引数を読む。誤りは `UsageError` を投げる。 */
function parseDiffArguments(args: readonly string[]): DiffArguments {
  let positionals: string[];
  let json: string | undefined;
  try {
    const parsed = parseArgs({
      args,
      options: { json: { type: "string" } },
      allowPositionals: true,
      strict: true,
    });
    positionals = parsed.positionals;
    json = parsed.values.json;
  } catch (error) {
    throw new UsageError(describeError(error));
  }
  const [kind, old, updated, extra] = positionals;
  if (kind === undefined) {
    throw new UsageError("a kind is required");
  }
  if (extra !== undefined) {
    throw new UsageError(`unexpected argument: ${extra}`);
  }
  if (!isKind(kind)) {
    throw new UsageError(`unknown kind: ${kind}`);
  }
  return { kind, old, new: updated, json };
}

/** `list` の引数を読む。誤りは `UsageError` を投げる。 */
function parseListArguments(args: readonly string[]): readonly string[] {
  let positionals: string[];
  try {
    ({ positionals } = parseArgs({ args, options: {}, allowPositionals: true, strict: true }));
  } catch (error) {
    throw new UsageError(describeError(error));
  }
  for (const kind of positionals) {
    if (!isKind(kind)) {
      throw new UsageError(`unknown kind: ${kind}`);
    }
  }
  return positionals;
}

function isKind(value: string): value is (typeof KINDS)[number] {
  return KINDS.some((kind) => kind === value);
}

/** 版のファイルの一覧を標準出力に書く。途中で読めなくても、そこまでの行は残るよう1行ずつ書く。 */
async function listVersions(root: string, kinds: readonly string[], raw: Place): Promise<void> {
  for (const kind of kinds) {
    console.log(`${kind}:`);
    for (const file of await historyFiles(kind, raw)) {
      console.log(`  ${stampOfFile(kind, file.name)}`);
    }
    const current = placeAt(root, join(raw.shown, `${kind}.json`));
    if (await exists(current.full)) {
      const data = await load(current);
      console.log(`  current (${await fetchedAtOf(current, data)})`);
    }
  }
}

/** 2つの版を比べ、報告とJSONを出す。 */
async function diffVersions(root: string, options: DiffArguments, raw: Place): Promise<void> {
  const oldPath =
    options.old === undefined
      ? await newestHistory(options.kind, raw)
      : await resolveVersion(root, options.kind, options.old, raw);
  const newPath = await resolveVersion(root, options.kind, options.new ?? "current", raw);
  const oldData = await load(oldPath);
  const newData = await load(newPath);
  const diff = diffEntries(options.kind, oldData, newData);
  diff.old = await fetchedAtOf(oldPath, oldData);
  diff.new = await fetchedAtOf(newPath, newData);
  const text = render(diff, diff.old, diff.new, entries(options.kind, newData));
  if (options.json !== undefined) {
    await writeReport(root, options.json, pretty(diffJson(diff)));
  }
  process.stdout.write(text);
}

/** history の最新の版。無ければエラー。 */
export async function newestHistory(kind: string, raw: Place): Promise<Place> {
  const files = await historyFiles(kind, raw);
  const latest = files[files.length - 1];
  if (latest === undefined) {
    throw new Error(`no history for ${kind}`);
  }
  return latest.place;
}

/** 報告をLFで書く。 */
async function writeReport(root: string, shown: string, text: string): Promise<void> {
  try {
    const full = resolve(root, shown);
    // 書き先の `out/` などは追跡しないので、無ければ親ディレクトリから作る。
    await mkdir(dirname(full), { recursive: true });
    await writeFile(full, text);
  } catch (error) {
    throw new Error(`cannot write ${shown}: ${describeError(error)}`, { cause: error });
  }
}

/** 使い方。 */
const USAGE = [
  "usage: pnpm ward raw-diff <command> [options]",
  "",
  "  list [<kind>...]              list the history of the fetched sources",
  "  diff <kind> [<old>] [<new>]   compare two versions of a kind",
  "",
  "  --json <out>   write the diff as JSON",
  "  --help         show this help",
].join("\n");

/** `raw-diff` のサブコマンドを回す。 */
export async function run(root: string, args: readonly string[]): Promise<number> {
  const start = startCommand(args, { values: ["--json"], positionals: true }, USAGE);
  if (start !== undefined) {
    return start;
  }
  const [subcommand, ...rest] = args;
  const raw = rawDir(root);
  try {
    if (subcommand === "list") {
      const kinds = parseListArguments(rest);
      await listVersions(root, kinds.length === 0 ? KINDS : kinds, raw);
      return 0;
    }
    if (subcommand === "diff") {
      const options = parseDiffArguments(rest);
      await diffVersions(root, options, raw);
      return 0;
    }
    if (subcommand === undefined) {
      throw new UsageError("a subcommand is required: list or diff");
    }
    throw new UsageError(`unknown raw-diff command: ${subcommand}`);
  } catch (error) {
    if (error instanceof UsageError) {
      console.error(error.message);
      if (error.usage !== undefined) {
        console.error(error.usage);
      }
      return 2;
    }
    console.error(describeError(error));
    return 1;
  }
}
