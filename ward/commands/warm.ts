// `pnpm ward warm`：ループの暖気の `ward` の段。
//
// `check --build-only` の後に `scripts --build-only` を回す。何を温めるかは `check` の項目の並びが決めるので、ここではビルドの選び方を写さない。
// `check` が落ちたら `scripts` は回さない。どちらかが落ちたら0以外で終わる。
// 出力は `check` の表と `total … output: <dir>` の行と項目ごとのログ、`scripts` のビルドの出力、最後に段ごとの短い表。
// ループの `warmup.rs` はこの `total` の行と項目のログから、作り直した外部の crate を数える。
// `--size` は人が `target` の手入れに使う。`target` の下のファイルを合計し、始めと終わりにGB（小数1桁）で出す。終わりには `debug` の内訳も出す。
// `ward` は `internal/` を知らないので `target/internal` は温めない。`pnpm install` もしない（worktree を用意するのはループ）。
import { readdir, stat } from "node:fs/promises";
import { join, relative, sep } from "node:path";
import { parseArgs } from "node:util";

import { isDirectory } from "../lib/fs.ts";
import { describeError } from "../lib/json.ts";
import { compareCodePoints } from "../lib/order.ts";
import { lowerPriority } from "../lib/priority.ts";
import { run as runCheck } from "./check/check.ts";
import { displayWidth, formatSeconds } from "./check/table.ts";
import { run as runScripts } from "./scripts.ts";

/** 引数の説明。`--help` で出す。 */
const USAGE = [
  "usage: pnpm ward warm [options]",
  "",
  "  --heavy-since <base>  build the heavy test programs of the packages the changes touch",
  "  --size                print the size of target before and after (GB)",
  "                        (the end also gives the breakdown of debug)",
  "  --help                show this help",
].join("\n");

/** `target` の大きさを測るときに同時に走らせる `stat` の数。 */
const SIZE_WORKERS = 32;

/** コマンドの引数。 */
export interface WarmOptions {
  /** `check` へそのまま渡す基点。無ければ `check --build-only` の既定。 */
  readonly heavySince: string | undefined;
  /** `target` の大きさを始めと終わりに出すか。 */
  readonly size: boolean;
}

/** 引数を読んだ結果。 */
export type ParsedArguments =
  | { readonly kind: "ok"; readonly options: WarmOptions }
  | { readonly kind: "help"; readonly message: string }
  | { readonly kind: "error"; readonly message: string };

/** 引数を読む。誤りは文にして返す（呼び手は2で終わる）。 */
export function parseArguments(args: readonly string[]): ParsedArguments {
  if (args.includes("--help")) {
    return { kind: "help", message: USAGE };
  }
  const heavySinceCount = args.filter(
    (argument) => argument === "--heavy-since" || argument.startsWith("--heavy-since="),
  ).length;
  if (heavySinceCount > 1) {
    return {
      kind: "error",
      message: "--heavy-since: written more than once\nusage: pnpm ward warm [options]",
    };
  }
  let values;
  try {
    values = parseArgs({
      args,
      options: {
        "heavy-since": { type: "string" },
        size: { type: "boolean" },
      },
      allowPositionals: false,
      strict: true,
    });
  } catch (error) {
    return {
      kind: "error",
      message: `${describeError(error)}\nusage: pnpm ward warm [options]`,
    };
  }
  return {
    kind: "ok",
    options: {
      heavySince: values.values["heavy-since"],
      size: values.values.size ?? false,
    },
  };
}

/** 暖気の段の回し方。本番は `check` と `scripts` を回し、テストはその代わりに記録するものを渡す。 */
export interface WarmStages {
  readonly check: (args: readonly string[]) => Promise<number>;
  readonly scripts: (args: readonly string[]) => Promise<number>;
}

/** 段の結果。 */
export type StageOutcome = "passed" | "failed" | "skipped";

/** 1段の結果。 */
export interface StageResult {
  readonly name: string;
  readonly result: StageOutcome;
  readonly seconds: number;
  /** 段の終了コード。飛ばした段は0。 */
  readonly code: number;
}

/** `check` へ渡す引数。`--build-only` と、指定があれば `--heavy-since`。 */
export function checkArguments(options: WarmOptions): readonly string[] {
  const args = ["--build-only"];
  if (options.heavySince !== undefined) {
    args.push("--heavy-since", options.heavySince);
  }
  return args;
}

/** 暖気の段を順に回し、段ごとの結果と秒を返す。`check` が落ちたら `scripts` は回さず、飛ばした段として返す。 */
export async function runStages(
  stages: WarmStages,
  options: WarmOptions,
): Promise<readonly StageResult[]> {
  const rows: StageResult[] = [];
  const checkStarted = performance.now();
  const checkCode = await stages.check(checkArguments(options));
  rows.push({
    name: "check",
    result: checkCode === 0 ? "passed" : "failed",
    seconds: (performance.now() - checkStarted) / 1000,
    code: checkCode,
  });
  if (checkCode !== 0) {
    rows.push({ name: "scripts", result: "skipped", seconds: 0, code: 0 });
    return rows;
  }
  const scriptsStarted = performance.now();
  const scriptsCode = await stages.scripts(["--build-only"]);
  rows.push({
    name: "scripts",
    result: scriptsCode === 0 ? "passed" : "failed",
    seconds: (performance.now() - scriptsStarted) / 1000,
    code: scriptsCode,
  });
  return rows;
}

/** 段の結果から終了コードを決める。落ちた最初の段のコードを返し、すべて通れば0。 */
export function warmExit(rows: readonly StageResult[]): number {
  for (const row of rows) {
    if (row.code !== 0) {
      return row.code;
    }
  }
  return 0;
}

/** 段の表の見出し。 */
const STAGE_HEADERS: readonly string[] = ["Stage", "Result", "Seconds"];

/** 段の短い表（見出し・区切り・1段1行）。 */
export function stageLines(rows: readonly StageResult[]): readonly string[] {
  const cells = rows.map((row) => [row.name, row.result, formatSeconds(row.seconds)]);
  const widths = STAGE_HEADERS.map((header, index) =>
    Math.max(displayWidth(header), ...cells.map((line) => displayWidth(line[index] ?? ""))),
  );
  const lines = [
    formatCells(STAGE_HEADERS, widths),
    widths.map((width) => "-".repeat(width)).join("  "),
  ];
  for (const line of cells) {
    lines.push(formatCells(line, widths));
  }
  return lines;
}

/** 1行を列の幅に合わせて並べる。 */
function formatCells(cells: readonly string[], widths: readonly number[]): string {
  return cells
    .map((cell, index) => cell + " ".repeat(Math.max(0, (widths[index] ?? 0) - displayWidth(cell))))
    .join("  ")
    .trimEnd();
}

/** `target` の大きさと内訳（バイト）。 */
export interface TargetSize {
  /** `target` の下のファイルの合計。 */
  readonly bytes: number;
  /** `target` の直下のディレクトリごとの合計。名前の順。 */
  readonly children: readonly (readonly [string, number])[];
  /** `target/debug` の直下のディレクトリごとの合計。名前の順。 */
  readonly debugChildren: readonly (readonly [string, number])[];
}

/**
 * `target` の下のファイルの大きさを合計する。
 * `readdir` の再帰でパスを集め、ファイルだけを `stat` する（Windows のディレクトリの `stat` は大きさを持たない）。
 * 直下と `debug` の直下のディレクトリごとの合計も返す。`target` が無ければ0。
 */
export async function targetSize(target: string): Promise<TargetSize> {
  if (!(await isDirectory(target))) {
    return { bytes: 0, children: [], debugChildren: [] };
  }
  let entries;
  try {
    entries = await readdir(target, { recursive: true, withFileTypes: true });
  } catch (error) {
    throw new Error(`cannot read ${target}: ${describeError(error)}`, { cause: error });
  }
  let bytes = 0;
  const children = new Map<string, number>();
  const debugChildren = new Map<string, number>();
  const failures: string[] = [];
  await forEachLimited(
    entries.filter((entry) => entry.isFile()),
    SIZE_WORKERS,
    async (entry) => {
      const path = join(entry.parentPath, entry.name);
      let size: number;
      try {
        size = (await stat(path)).size;
      } catch (error) {
        failures.push(`${path}: ${describeError(error)}`);
        return;
      }
      bytes += size;
      const parts = relative(target, path).split(sep);
      const top = parts[0];
      // 直下のファイルはどのディレクトリにも数えない。
      if (top === undefined || parts.length < 2) {
        return;
      }
      children.set(top, (children.get(top) ?? 0) + size);
      const under = parts[1];
      if (top === "debug" && parts.length >= 3 && under !== undefined) {
        debugChildren.set(under, (debugChildren.get(under) ?? 0) + size);
      }
    },
  );
  const failure = failures[0];
  if (failure !== undefined) {
    throw new Error(`cannot sum the size of ${target}: ${failure}`);
  }
  return {
    bytes,
    children: sortedSizes(children),
    debugChildren: sortedSizes(debugChildren),
  };
}

/** 名前と大きさの組を名前の順に並べる。 */
function sortedSizes(sizes: ReadonlyMap<string, number>): readonly (readonly [string, number])[] {
  return [...sizes]
    .toSorted(([left], [right]) => compareCodePoints(left, right))
    .map(([name, bytes]): readonly [string, number] => [name, bytes]);
}

/** `items` のそれぞれに `operation` を同時に `limit` 個まで走らせ、全部終える。誤りは `operation` の中で受け止める。 */
async function forEachLimited<T>(
  items: readonly T[],
  limit: number,
  operation: (item: T) => Promise<void>,
): Promise<void> {
  let next = 0;
  const workerCount = Math.min(limit, items.length);
  const workers = Array.from({ length: workerCount }, async () => {
    for (;;) {
      const index = next;
      next += 1;
      const item = items[index];
      if (item === undefined) {
        return;
      }
      await operation(item);
    }
  });
  await Promise.all(workers);
}

/** バイト数をGB（小数1桁）で表す。 */
export function formatGigabytes(bytes: number): string {
  return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
}

/** 大きさの行。`withDebug` なら `debug` の内訳を添える。 */
export function sizeLine(size: TargetSize, withDebug: boolean): string {
  const total = `target: ${formatGigabytes(size.bytes)}`;
  if (!withDebug) {
    return total;
  }
  const debug = size.children.find(([name]) => name === "debug")?.[1] ?? 0;
  if (size.debugChildren.length === 0) {
    return `${total} (debug ${formatGigabytes(debug)})`;
  }
  const parts = size.debugChildren.map(([name, bytes]) => `${name} ${formatGigabytes(bytes)}`);
  return `${total} (debug ${formatGigabytes(debug)}: ${parts.join(", ")})`;
}

/** 本物の段。`root` で `check` と `scripts` を回す。 */
function stagesOf(root: string): WarmStages {
  return {
    check: async (args) => await runCheck(root, args, "check"),
    scripts: async (args) => await runScripts(root, args),
  };
}

/** `target` の大きさ。読めなければ知らせて `undefined`（`--size` は補助なので暖気は止めない）。 */
async function measure(root: string): Promise<TargetSize | undefined> {
  try {
    return await targetSize(join(root, "target"));
  } catch (error) {
    console.error(`cannot measure target: ${describeError(error)}`);
    return undefined;
  }
}

/** 暖気を回して終了コードを返す。 */
export async function run(root: string, args: readonly string[]): Promise<number> {
  // 長く回すので、自分の優先度を「通常より下」に下げる。下げるだけで上げない。
  lowerPriority();
  const parsed = parseArguments(args);
  if (parsed.kind === "help") {
    console.log(parsed.message);
    return 0;
  }
  if (parsed.kind === "error") {
    console.error(parsed.message);
    return 2;
  }
  const options = parsed.options;
  if (options.size) {
    const before = await measure(root);
    if (before !== undefined) {
      console.log(sizeLine(before, false));
    }
  }
  const rows = await runStages(stagesOf(root), options);
  if (options.size) {
    const after = await measure(root);
    if (after !== undefined) {
      console.log(sizeLine(after, true));
    }
  }
  console.log();
  for (const line of stageLines(rows)) {
    console.log(line);
  }
  const result = rows.some((row) => row.result === "failed") ? "failed" : "passed";
  const seconds = rows.reduce((sum, row) => sum + row.seconds, 0);
  console.log(`warm-up: ${result} in ${formatSeconds(seconds)} s`);
  return warmExit(rows);
}
