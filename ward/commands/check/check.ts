// `pnpm ward check` と `pnpm ward fullcheck`：チェックアウトのすべての検査をまとめて走らせる。
//
// 項目（表の Item 列と、`--only` / `--skip` が取る名前）は `items.ts` が持つ。
// 開発のリポジトリでは `.devrepo` の `[items]` の項目を組み込みの項目の後ろに足す。
// 組み込みの項目はルートのワークスペースを扱い、公開版でもそのまま動く。`[items]` の項目は公開版に入らない開発の道具を回す。
//
// `--changed [<基点>]` は、基点（既定は `main`）との分岐点からの差分に関係する項目だけを回す。回さない項目は飛ばしたものとして表に並ぶ。
// `--quick` は `fmt`・`clippy`・`clippy-gui` を飛ばす。`--changed` でルールを実装するディレクトリが変わったときは、`check` でも重いテストを流す。
// `--heavy-since <基点>` は全項目を回したまま、重いテストだけをその基点との分岐点からの変更が影響するパッケージの分にする。
// `--build-only` は、ビルドする項目のビルドだけをしてテストを起こさない（ループの暖気）。
//
// 出力は Item / What / Result / Seconds / Skip reason の表。1つでも失敗すれば終了コード1。
// 飛ばしただけなら終了コード0で、どれをなぜ飛ばしたかを表の下に1行で出す。揺れも表の下に1行で出す。失敗した項目は表の後に出す。
// 各項目の出力全体は `out/check-all/<日時>/` に残す。
import { readFile } from "node:fs/promises";
import { availableParallelism } from "node:os";
import { delimiter, join } from "node:path";
import { parseArgs } from "node:util";

import { createLogDir, writeLog } from "./log.ts";
import { isDirectory, isFile, isMissingFile } from "../../lib/fs.ts";
import { type ArgumentNames, startCommand } from "../../lib/arguments.ts";
import { describeError } from "../../lib/json.ts";
import { compareCodePoints } from "../../lib/order.ts";
import { lowerPriority } from "../../lib/priority.ts";
import { runProcess } from "../../lib/process.ts";
import { linesOf } from "../../lib/text.ts";
import { nowUtc } from "../../lib/time.ts";
import { UsageError } from "../../lib/usage.ts";
import {
  type Plan,
  type Program,
  branchPoint,
  changedFiles,
  commentOnlyFiles,
  defaultBase,
  Graph,
  loadPlaces,
  plan,
  touchesRules,
} from "./changed.ts";
import {
  type CheckKind,
  type Item,
  type WardTask,
  checkItems,
  loadDevItems,
  withDevItems,
} from "./items.ts";
import { type Row, formatSeconds, tableLines } from "./table.ts";
import { type Flaky, failedListRange, failureSections, slowestListStart } from "./libtest.ts";
import { type Heavy, buildTests, mergeHeavy, runTests } from "./runner.ts";

/** `--quick` が飛ばす項目。 */
const QUICK_SKIPS: readonly string[] = ["fmt", "clippy", "clippy-gui"];

/** `-j` の既定にする環境変数の名前。 */
export const JOBS_ENV = "CARDSIM_WARD_JOBS";

/** `pnpm` を起こせないときのメッセージ。Node はシェル無しで `.cmd` を起こせないので、`pnpm ward check` から起こすよう案内する。 */
export const PNPM_MISSING: string =
  "cannot run the pnpm the ward items need: start the check with `pnpm ward check` or `pnpm ward fullcheck`, which passes the pnpm that started it";

/** 引数を読んだ結果。 */
export interface CheckArguments {
  readonly kind: CheckKind;
  readonly quick: boolean;
  /** `--changed`。`false` なら指定なし、`base` が `null` なら基点は既定。 */
  readonly changed: false | { readonly base: string | null };
  readonly only: readonly string[];
  readonly skip: readonly string[];
  readonly heavySince: string | undefined;
  readonly buildOnly: boolean;
  /** `-j`。指定が無ければ `undefined`（既定は `CARDSIM_WARD_JOBS`、それも無ければ `os.availableParallelism()`）。 */
  readonly jobs: number | undefined;
}

/** 引数の説明。`--help` で出す。 */
export function usage(kind: CheckKind): string {
  const common = [
    `usage: pnpm ward ${kind} [options]`,
    "",
    "  --quick                skip fmt, clippy and clippy-gui",
    "  --changed [<base>]     run only the items that the changes from the base touch",
    "  --only <items>         run only these items (comma-separated; repeatable)",
    "  --skip <items>         skip these items (comma-separated; repeatable)",
    "  -j <N>                 run N test programs at once and pass -j N to cargo",
  ];
  if (kind === "check") {
    common.push(
      "  --heavy-since <base>   run the heavy test programs of the packages the changes touch",
    );
    common.push("  --build-only           build what the items build and run no tests");
  }
  common.push("  --help                 show this help");
  return common.join("\n");
}

/** 引数を読む。誤りは `UsageError` を投げる。 */
export function parseArguments(kind: CheckKind, args: readonly string[]): CheckArguments {
  const usageLine = `usage: pnpm ward ${kind} [options]`;
  const { rest, changed } = extractChanged(args, usageLine);
  const heavySinceCount = rest.filter(
    (argument) => argument === "--heavy-since" || argument.startsWith("--heavy-since="),
  ).length;
  if (heavySinceCount > 1) {
    throw new UsageError("--heavy-since: written more than once", usageLine);
  }
  let quick: boolean;
  let only: readonly string[];
  let skip: readonly string[];
  let heavySince: string | undefined;
  let buildOnly: boolean;
  let jobsText: string | undefined;
  try {
    const values = parseArgs({
      args: rest,
      options: {
        quick: { type: "boolean" },
        only: { type: "string", multiple: true },
        skip: { type: "string", multiple: true },
        "heavy-since": { type: "string" },
        "build-only": { type: "boolean" },
        j: { type: "string", short: "j" },
      },
      allowPositionals: false,
      strict: true,
    });
    quick = values.values.quick === true;
    only = values.values.only ?? [];
    skip = values.values.skip ?? [];
    heavySince = values.values["heavy-since"];
    buildOnly = values.values["build-only"] === true;
    jobsText = values.values.j;
  } catch (error) {
    throw new UsageError(describeError(error), usageLine);
  }
  if (kind === "fullcheck") {
    if (heavySince !== undefined) {
      throw new UsageError(
        "--heavy-since: only `check` takes it",
        "usage: pnpm ward fullcheck [options]",
      );
    }
    if (buildOnly) {
      throw new UsageError(
        "--build-only: only `check` takes it",
        "usage: pnpm ward fullcheck [options]",
      );
    }
  }
  let jobs: number | undefined;
  if (jobsText !== undefined) {
    if (!/^[1-9][0-9]*$/u.test(jobsText)) {
      throw new UsageError(`-j: a positive number is expected: ${jobsText}`, usageLine);
    }
    jobs = Number(jobsText);
  }
  return {
    kind,
    quick,
    changed,
    only,
    skip,
    heavySince,
    buildOnly,
    jobs,
  };
}

/**
 * 同時に回す数。`-j` が勝ち、無ければ `CARDSIM_WARD_JOBS`、それも無ければ `parallelism`。
 * 環境変数の値が正の整数でなければエラーにして、黙って既定へ落とさない。
 */
export function jobsOf(
  flag: number | undefined,
  env: Readonly<Record<string, string | undefined>>,
  parallelism: number,
  usageLine?: string,
): number {
  if (flag !== undefined) {
    return flag;
  }
  const text = env[JOBS_ENV];
  if (text === undefined) {
    return parallelism;
  }
  if (!/^[1-9][0-9]*$/u.test(text)) {
    throw new UsageError(`${JOBS_ENV}: a positive number is expected: ${text}`, usageLine);
  }
  return Number(text);
}

/** 引数から `--changed` と、その値（次の引数が `-` で始まらなければ基点）を取り出す。 */
function extractChanged(
  args: readonly string[],
  usageLine: string,
): {
  readonly rest: readonly string[];
  readonly changed: false | { readonly base: string | null };
} {
  const rest: string[] = [];
  let changed: false | { readonly base: string | null } = false;
  for (let index = 0; index < args.length; index += 1) {
    const argument = args[index] ?? "";
    if (argument === "--changed") {
      if (changed !== false) {
        throw new UsageError("--changed: written more than once", usageLine);
      }
      const next = args[index + 1];
      if (next !== undefined && !next.startsWith("-")) {
        changed = { base: next };
        index += 1;
      } else {
        changed = { base: null };
      }
      continue;
    }
    if (argument.startsWith("--changed=")) {
      if (changed !== false) {
        throw new UsageError("--changed: written more than once", usageLine);
      }
      const value = argument.slice("--changed=".length);
      changed = { base: value === "" ? null : value };
      continue;
    }
    rest.push(argument);
  }
  return { rest, changed };
}

/** `--only`・`--skip` の値を、カンマで切り、前後の空白を落として並べる。 */
export function cleanNames(values: readonly string[]): readonly string[] {
  const names: string[] = [];
  for (const value of values) {
    for (const name of value.split(",")) {
      const trimmed = name.trim();
      if (trimmed !== "") {
        names.push(trimmed);
      }
    }
  }
  return names;
}

/** `--only`・`--skip` が項目に無い名前を指したときの案内（最初の1つと、項目の一覧）。すべて項目にあれば `undefined`。 */
export function unknownItemMessage(
  names: readonly string[],
  only: readonly string[],
  skip: readonly string[],
): string | undefined {
  const unknown = [...only, ...skip].find((name) => !names.includes(name));
  if (unknown === undefined) {
    return undefined;
  }
  return `unknown item: ${unknown}\nitems: ${names.join(", ")}`;
}

/** `--changed` の計画を項目に当てる。回さない項目には飛ばす理由を書き、見出しの行を返す。 */
export function applyPlan(
  items: Item[],
  planValue: Plan,
  base: string,
  files: number,
  commentOnly: readonly string[],
): readonly string[] {
  const lines: string[] = [];
  if (planValue.kind === "everything") {
    lines.push(
      `--changed ${base}: ${files.toString()} files, everything runs (${planValue.reason})`,
    );
  } else {
    for (const item of items) {
      if (!planValue.items.includes(item.name) && item.skipReason === "") {
        item.skipReason = `--changed: nothing from ${base} touches this`;
      }
      if (item.name === "test") {
        const testPackages = [
          ...new Set([
            ...planValue.packages,
            ...planValue.programs.map((program) => program.package),
          ]),
        ].toSorted(compareCodePoints);
        item.what = testWhat(planValue.packages, planValue.programs);
        item.task = {
          kind: "tests",
          scope: { kind: "selected", packages: testPackages, programs: planValue.programs },
        };
      }
    }
    let detail: string;
    if (planValue.packages.length === 0 && planValue.programs.length === 0) {
      detail = "0 packages";
    } else if (planValue.packages.length === 0) {
      detail = `${planValue.programs.length.toString()} test programs: ${programLabels(planValue.programs)}`;
    } else if (planValue.programs.length === 0) {
      detail = `${planValue.packages.length.toString()} packages`;
    } else {
      detail = `${planValue.packages.length.toString()} packages and ${planValue.programs.length.toString()} test programs: ${programLabels(planValue.programs)}`;
    }
    lines.push(`--changed ${base}: ${files.toString()} files, ${detail}`);
  }
  if (commentOnly.length > 0) {
    lines.push("comment-only (not counted for tests):");
    for (const file of commentOnly) {
      lines.push(`  ${file}`);
    }
  }
  return lines;
}

/** 表の `test` の行に書く、流すテストの範囲。 */
export function testWhat(packages: readonly string[], programs: readonly Program[]): string {
  const parts: string[] = [];
  if (packages.length > 0) {
    parts.push(`the test programs of ${packages.join(", ")}`);
  }
  if (programs.length > 0) {
    parts.push(`the test programs: ${programLabels(programs)}`);
  }
  return parts.length === 0 ? "no test programs" : parts.join("; ");
}

/** 名指したテストプログラムを、そのまま打てる `cargo test` の形で並べる。 */
export function programLabels(programs: readonly Program[]): string {
  return programs
    .map((program) => `cargo test -p ${program.package} --test ${program.target}`)
    .join(", ");
}

/** 基点との分岐点からの差分で、重いテストを流す範囲。 */
export function heavyScope(planValue: Plan, files: readonly string[], graph: Graph): Heavy {
  if (planValue.kind === "everything") {
    return { kind: "run" };
  }
  if (touchesRules(files, planValue.commentOnly, graph)) {
    return { kind: "run" };
  }
  return { kind: "packages", packages: new Set(planValue.packages) };
}

/** 重いテストプログラムを飛ばしたことを、表の `test` の行に出す文。 */
export function heavyNote(skipped: number): string | undefined {
  return skipped > 0
    ? `${skipped.toString()} heavy test programs skipped (fullcheck runs them)`
    : undefined;
}

/** 回し直しで通ったテストの数。 */
function flakyCount(flaky: readonly Flaky[]): number {
  return flaky.reduce((total, entry) => total + entry.tests.length, 0);
}

/** 揺れとして扱ったテストを、表の `test` の行に出す文。 */
export function flakyNote(count: number): string | undefined {
  return count > 0 ? `${count.toString()} flaky tests passed on the rerun` : undefined;
}

/** 揺れとして扱ったテストを、見出しの下に1件1行で表す。 */
export function flakyLines(flaky: readonly Flaky[]): readonly string[] {
  if (flaky.length === 0) {
    return [];
  }
  return [
    "!! flaky:",
    ...flaky.map((entry) => `  ${entry.package} ${entry.program} (${entry.tests.join(", ")})`),
  ];
}

/** 飛ばした項目を、見出しの下に1項目1行（理由つき）で表す。 */
export function skippedLines(rows: readonly Row[]): readonly string[] {
  const skipped = rows.filter((row) => row.result === "skipped");
  if (skipped.length === 0) {
    return [];
  }
  return ["!! skipped:", ...skipped.map((row) => `  ${row.name} (${row.reason})`)];
}

/**
 * 失敗した項目について出す行：libtest の落ちたテストの区画、`test` の落ちたプログラムの一覧、最後の `count` 行。
 *
 * ログは標準出力の後に標準エラーが続くので、ビルドの行が長いと、落ちたテストの名前は最後の `count` 行に入らない。
 * 区画の間の出力は出さず、重なった行は1度だけ出す。
 */
export function failureTail(
  lines: readonly string[],
  count: number,
  name: string,
): readonly string[] {
  const end = name === "test" ? (slowestListStart(lines) ?? lines.length) : lines.length;
  const ranges = [...failureSections(lines)];
  const list = name === "test" ? failedListRange(lines) : undefined;
  if (list !== undefined) {
    ranges.push(list);
  }
  ranges.push({ start: Math.max(0, end - count), end });
  return lines.filter(
    (_, index) => index < end && ranges.some((range) => range.start <= index && index < range.end),
  );
}

/** ログを行に分ける。無ければ空。 */
async function logLines(path: string): Promise<readonly string[]> {
  let bytes: Buffer;
  try {
    bytes = await readFile(path);
  } catch (error) {
    if (isMissingFile(error)) {
      return [];
    }
    throw new Error(`cannot read ${path}: ${describeError(error)}`, { cause: error });
  }
  return linesOf(bytes.toString("utf8"));
}

/** 検査の1項目の結果。 */
export interface RunResult {
  readonly code: number;
  readonly log: Buffer;
}

/** 基点との差分から、流す重いテストの範囲を決める。`--changed` の見出しは呼び手が作る。 */
async function changePlan(
  root: string,
  base: string,
  heavy: Heavy,
): Promise<{
  readonly heavy: Heavy;
  readonly planValue: Plan;
  readonly files: readonly string[];
  readonly commentOnly: readonly string[];
}> {
  const files = await changedFiles(root, base);
  const commentOnly = await commentOnlyFiles(root, base);
  const graph = await Graph.load(root);
  const places = await loadPlaces(root);
  const planValue = plan(files, commentOnly, graph, places);
  return {
    heavy: mergeHeavy(heavy, heavyScope(planValue, files, graph)),
    planValue,
    files,
    commentOnly,
  };
}

/** `check` と `fullcheck` の引数の名前。`--j` は `-j` と同じもの。 */
export const ARGUMENT_NAMES: ArgumentNames = {
  values: ["--only", "--skip", "--heavy-since", "-j", "--j"],
  optionalValues: ["--changed"],
  flags: ["--quick", "--build-only"],
};

/** 引数を読み、検査を回して終了コードを返す。`kind` が `fullcheck` なら重いテストも流す。 */
export async function run(root: string, args: readonly string[], kind: CheckKind): Promise<number> {
  // 長く回すので、自分の優先度を「通常より下」に下げる。下げるだけで上げない。
  lowerPriority();
  const start = startCommand(args, ARGUMENT_NAMES, usage(kind));
  if (start !== undefined) {
    return start;
  }
  try {
    const options = parseArguments(kind, args);
    const only = cleanNames(options.only);
    const skip = cleanNames(options.skip);
    const jobs = jobsOf(
      options.jobs,
      process.env,
      availableParallelism(),
      `usage: pnpm ward ${kind} [options]`,
    );
    const changed =
      options.changed === false ? undefined : (options.changed.base ?? (await defaultBase(root)));
    // `ja-style` の基点は `--changed` と同じ分岐点。`--changed` を付けなくても、分岐点からの差分を見る。
    const jaBase =
      changed === undefined ? await defaultBase(root) : await branchPoint(root, changed);
    const builtinItems = checkItems(jaBase);
    const items = withDevItems(
      builtinItems,
      await loadDevItems(
        root,
        builtinItems.map((item) => item.name),
      ),
    );
    const names = items.map((item) => item.name);
    const unknown = unknownItemMessage(names, only, skip);
    if (unknown !== undefined) {
      throw new UsageError(unknown);
    }
    if (!(await onPath("cargo"))) {
      console.error("cargo is not on PATH: cannot run the checks");
      return 2;
    }
    let heavy: Heavy = kind === "fullcheck" ? { kind: "run" } : { kind: "skip" };
    let changedLine: readonly string[] | undefined;
    if (changed !== undefined) {
      const change = await changePlan(root, changed, heavy);
      heavy = change.heavy;
      changedLine = applyPlan(
        items,
        change.planValue,
        changed,
        change.files.length,
        change.commentOnly,
      );
    }
    if (options.heavySince !== undefined) {
      heavy = (await changePlan(root, options.heavySince, heavy)).heavy;
    }
    // 重いテストをすべて流すときは、選んだパッケージの外の重いテストも流れる。飛ばす `test` の行には書かない。
    if (heavy.kind === "run" && !skip.includes("test")) {
      const testItem = items.find(
        (item) =>
          item.name === "test" &&
          item.skipReason === "" &&
          item.task.kind === "tests" &&
          item.task.scope.kind === "selected",
      );
      if (testItem !== undefined) {
        testItem.what += " and all the heavy test programs";
      }
    }
    const selected = only.length === 0 ? items : items.filter((item) => only.includes(item.name));
    if (selected.length === 0) {
      throw new UsageError("no items to run");
    }

    const logDir = await createLogDir(root);
    const header: string[] = [`checking everything: ${root}`];
    const branch = await gitFirstLine(root, ["rev-parse", "--abbrev-ref", "HEAD"]);
    const commit = await gitFirstLine(root, ["rev-parse", "--short", "HEAD"]);
    const now = nowUtc();
    if (branch !== undefined) {
      header.push(`branch ${branch} (${commit ?? ""}) / ${now}`);
    } else {
      header.push(now);
    }
    if (only.length > 0) {
      header.push(`--only: ${only.join(", ")}`);
    }
    if (skip.length > 0) {
      header.push(`--skip: ${skip.join(", ")}`);
    }
    if (options.quick) {
      header.push("--quick: skipping fmt, clippy and clippy-gui");
    }
    if (kind === "fullcheck") {
      header.push("fullcheck: the heavy test programs run too");
    }
    if (options.heavySince !== undefined) {
      header.push(`--heavy-since: ${options.heavySince}`);
    }
    if (options.buildOnly) {
      header.push("--build-only: builds what the items build and runs no tests");
    }
    if (options.jobs !== undefined) {
      header.push(`-j: ${jobs.toString()}`);
    }
    if (changedLine !== undefined) {
      header.push(...changedLine);
    }
    if (!(await isFile(join(root, "data", "fetched", "cards.json")))) {
      header.push(
        "! data/fetched/cards.json is missing: tests that read the data fail " +
          "(cardsim-cards, data, app, gui, probe, vision and the TXT tools)",
      );
    }
    for (const line of header) {
      console.log(line);
    }
    console.log();

    const rows: Row[] = [];
    let flaky: readonly Flaky[] = [];
    for (let index = 0; index < selected.length; index += 1) {
      const item = selected[index];
      if (item === undefined) {
        continue;
      }
      const label = `[${(index + 1).toString()}/${selected.length.toString()}] ${item.name}`;
      const logPath = join(logDir, `${item.name}.log`);
      const reason = skipReasonOf(item, {
        skip,
        buildOnly: options.buildOnly,
        quick: options.quick,
      });
      if (reason !== undefined) {
        await writeLog(logPath, `skipped: ${reason}\n`);
        console.log(`${label} ... skipped (${reason})`);
        rows.push({
          name: item.name,
          what: item.what,
          result: "skipped",
          seconds: 0,
          reason,
        });
        continue;
      }

      console.log(`${label} … ${item.what}`);
      const started = performance.now();
      let what = item.what;
      let result: RunResult;
      switch (item.task.kind) {
        case "tests": {
          if (options.buildOnly) {
            what += " (build only)";
            result = await buildTests(root, item.task.scope, heavy, jobs);
          } else {
            const ran = await runTests(root, item.task.scope, heavy, jobs);
            const heavyLine = heavyNote(ran.skipped);
            if (heavyLine !== undefined) {
              what += `; ${heavyLine}`;
            }
            const flakyLineText = flakyNote(flakyCount(ran.flaky));
            if (flakyLineText !== undefined) {
              what += `; ${flakyLineText}`;
            }
            flaky = ran.flaky;
            result = ran;
          }
          break;
        }
        case "ward-command": {
          result = await runWardCommand(root, item.task.args);
          break;
        }
        case "ward": {
          result = await runWard(root, item.task.task);
          break;
        }
        case "command": {
          let command = item.task.command;
          if (options.buildOnly && item.build === "no-run") {
            command = [...command, "--no-run"];
            what = command.join(" ");
          }
          const full = withJobs(command, item.build !== "skip", jobs);
          result = await runItemCommand(full, root);
          break;
        }
        default: {
          const exhaustive: never = item.task;
          throw new Error(`unknown task kind: ${String(exhaustive)}`);
        }
      }
      const seconds = (performance.now() - started) / 1000;
      await writeLog(logPath, result.log);
      const outcome = result.code === 0 ? "passed" : "failed";
      console.log(`${label} ... ${outcome} (${formatSeconds(seconds)}) s`);
      rows.push({
        name: item.name,
        what,
        result: outcome,
        seconds,
        reason: "",
      });
    }

    const table = tableLines(rows);
    console.log();
    for (const line of table) {
      console.log(line);
    }

    const skipLines = skippedLines(rows);
    if (skipLines.length > 0) {
      console.log();
      for (const line of skipLines) {
        console.log(line);
      }
    }

    const flakySummary = flakyLines(flaky);
    if (flakySummary.length > 0) {
      console.log();
      for (const line of flakySummary) {
        console.log(line);
      }
    }

    const failed = rows.filter((row) => row.result === "failed");
    if (failed.length > 0) {
      console.log();
      console.log("end of the failed items output (full logs below):");
      for (const row of failed) {
        const logPath = join(logDir, `${row.name}.log`);
        console.log();
        const lines = await logLines(logPath);
        const hasFailures =
          failureSections(lines).length > 0 ||
          (row.name === "test" && failedListRange(lines) !== undefined);
        const linesName = hasFailures ? "the failures and the last 30 lines" : "the last 30 lines";
        console.log(`--- ${row.name} (${logPath}) ${linesName} ---`);
        const tail = failureTail(lines, 30, row.name);
        if (tail.length === 0) {
          console.log("(no output left)");
        } else {
          for (const line of tail) {
            console.log(line);
          }
        }
      }
    }

    const total = rows.reduce((sum, row) => sum + row.seconds, 0);
    console.log();
    console.log(`total ${formatSeconds(total)} s  output: ${logDir}`);

    const summary: string[] = [...header, "", ...table];
    if (skipLines.length > 0) {
      summary.push("", ...skipLines);
    }
    if (flakySummary.length > 0) {
      summary.push("", ...flakySummary);
    }
    summary.push("", `total ${formatSeconds(total)} s`);
    await writeLog(join(logDir, "summary.txt"), `${summary.join("\n")}\n`);

    return failed.length > 0 ? 1 : 0;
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

/** 項目を飛ばす理由。回すなら `undefined`。 */
export function skipReasonOf(
  item: Item,
  options: {
    readonly skip: readonly string[];
    readonly buildOnly: boolean;
    readonly quick: boolean;
  },
): string | undefined {
  if (options.skip.includes(item.name)) {
    return "requested with --skip";
  }
  if (options.buildOnly && item.build === "skip") {
    return "--build-only (builds nothing)";
  }
  if (options.quick && QUICK_SKIPS.includes(item.name)) {
    return "--quick (skips fmt, clippy and clippy-gui)";
  }
  if (item.skipReason !== "") {
    return item.skipReason;
  }
  return undefined;
}

/**
 * コマンドの項目を走らせる。先頭が `pnpm` なら、`pnpm ward check` を起こした pnpm を使う。
 * Node はシェルを通さずに Windows の `pnpm.cmd` を起こせないため。
 */
async function runItemCommand(command: readonly string[], root: string): Promise<RunResult> {
  const program = command[0] ?? "";
  const args = command.slice(1);
  if (program !== "pnpm") {
    return await runCommand(program, args, root);
  }
  let pnpm: PnpmCommand;
  try {
    pnpm = await currentPnpm();
  } catch (error) {
    return { code: 1, log: Buffer.from(`${describeError(error)}\n`) };
  }
  return await runCommand(pnpm.program, [...pnpm.prefix, ...args], root);
}

/** コマンド1つを走らせ、終了コードとログ（標準出力と標準エラー）を返す。 */
async function runCommand(
  program: string,
  args: readonly string[],
  dir: string,
): Promise<RunResult> {
  try {
    const result = await runProcess(program, args, dir, {
      env: { CARGO_TERM_COLOR: "never" },
    });
    return { code: result.code, log: mergeOutput(result.stdout, result.stderr) };
  } catch (error) {
    return { code: 1, log: Buffer.from(`exception: ${describeError(error)}\n`) };
  }
}

/** 標準出力と標準エラーをつなぐ。区切りを失わないよう、必要なら改行を挟む。 */
function mergeOutput(stdout: Buffer, stderr: Buffer): Buffer {
  if (stderr.length === 0) {
    return stdout;
  }
  const parts: Buffer[] = [stdout];
  if (stdout.length > 0 && stdout.at(-1) !== 0x0a) {
    parts.push(Buffer.from("\n"));
  }
  parts.push(stderr);
  return Buffer.concat(parts);
}

/** `cargo` のコマンドに `-j <jobs>` を足す（`--` の後ろの rustc の引数にしない）。 */
export function withJobs(
  command: readonly string[],
  build: boolean,
  jobs: number,
): readonly string[] {
  if (!build || command[0] !== "cargo") {
    return command;
  }
  return ["cargo", command[1] ?? "", "-j", jobs.toString(), ...command.slice(2)];
}

/** `ward` のコマンドの項目の起こし方。 */
export interface SpawnParts {
  readonly program: string;
  readonly args: readonly string[];
  readonly cwd: string;
}

/** `ward` のコマンドを `ward/main.ts` の子のプロセスで回す起こし方。 */
export function wardCommandParts(
  root: string,
  args: readonly string[],
  nodeExecPath: string,
): SpawnParts {
  return { program: nodeExecPath, args: [join(root, "ward", "main.ts"), ...args], cwd: root };
}

/** `ward-` の項目の起こし方。`pnpm` は `pnpm` を使う項目だけが渡す。 */
export function wardItemParts(
  root: string,
  task: WardTask,
  pnpm: PnpmCommand | undefined,
  nodeExecPath: string,
): SpawnParts {
  switch (task.kind) {
    case "node-test": {
      return { program: "node", args: ["--test", "ward"], cwd: root };
    }
    case "npm-deps": {
      return wardCommandParts(root, ["npm-deps"], nodeExecPath);
    }
    case "pnpm": {
      if (pnpm === undefined) {
        throw new Error(PNPM_MISSING);
      }
      return {
        program: pnpm.program,
        args: [...pnpm.prefix, "--silent", ...task.args],
        cwd: root,
      };
    }
    default: {
      const exhaustive: never = task;
      throw new Error(`unknown ward task: ${String(exhaustive)}`);
    }
  }
}

/** `ward` のコマンドを `ward/main.ts` の子のプロセスで回す。 */
async function runWardCommand(root: string, args: readonly string[]): Promise<RunResult> {
  const parts = wardCommandParts(root, args, process.execPath);
  return await runCommand(parts.program, parts.args, parts.cwd);
}

/** `ward-` の項目を回す。`node_modules` が無ければ、依存を入れる1行だけを出して落ちる。 */
export async function runWard(root: string, task: WardTask): Promise<RunResult> {
  if (!(await isDirectory(join(root, "node_modules")))) {
    return {
      code: 1,
      log: Buffer.from(
        "node_modules is missing: run `pnpm install --frozen-lockfile` in the repository root\n",
      ),
    };
  }
  let pnpm: PnpmCommand | undefined;
  if (task.kind === "pnpm") {
    try {
      pnpm = await currentPnpm();
    } catch (error) {
      return { code: 1, log: Buffer.from(`${describeError(error)}\n`) };
    }
  }
  const parts = wardItemParts(root, task, pnpm, process.execPath);
  return await runCommand(parts.program, parts.args, parts.cwd);
}

/** `pnpm` の起こし方。`prefix` は pnpm の前の引数（JSの入口を通すとき）。 */
export interface PnpmCommand {
  readonly program: string;
  readonly prefix: readonly string[];
}

/** `pnpm` の起こし方を決める材料。 */
export interface PnpmOptions {
  /** `npm_execpath`（pnpm が自分を起こしたときの入口）。 */
  readonly npmExecPath: string | undefined;
  /** `PATH`。 */
  readonly pathValue: string;
  /** 今の Node の実行ファイル。 */
  readonly nodeExecPath: string;
  /** Windows か（`pnpm.exe` を探すか、拡張子の無い `pnpm` を探すか）。 */
  readonly windows: boolean;
  /** ファイルがあるか。 */
  readonly isFile: (candidate: string) => Promise<boolean>;
}

/**
 * `pnpm` を起こすコマンド。Node はシェルを通さずに `.cmd` を起こせないので、自分を起こした pnpm（`npm_execpath`）かPATHの `pnpm.exe` を使う。
 * 見つからなければエラーにする。
 */
export async function pnpmCommand(options: PnpmOptions): Promise<PnpmCommand> {
  const execPath = options.npmExecPath;
  if (execPath !== undefined && execPath !== "") {
    if (/\.exe$/iu.test(execPath) && (await options.isFile(execPath))) {
      return { program: execPath, prefix: [] };
    }
    if (/\.(?:c|m)?js$/iu.test(execPath) && (await options.isFile(execPath))) {
      return { program: options.nodeExecPath, prefix: [execPath] };
    }
  }
  const extensions = options.windows ? ["exe"] : [""];
  for (const directory of options.pathValue.split(delimiter)) {
    for (const extension of extensions) {
      const candidate =
        extension === "" ? join(directory, "pnpm") : join(directory, `pnpm.${extension}`);
      if (await options.isFile(candidate)) {
        return { program: candidate, prefix: [] };
      }
    }
  }
  throw new Error(PNPM_MISSING);
}

/** 今の環境とPATHから `pnpm` の起こし方を決める。 */
async function currentPnpm(): Promise<PnpmCommand> {
  return await pnpmCommand({
    npmExecPath: process.env["npm_execpath"],
    pathValue: process.env["PATH"] ?? "",
    nodeExecPath: process.execPath,
    windows: process.platform === "win32",
    isFile,
  });
}

/** PATHの並び。 */
function pathEntries(): readonly string[] {
  return (process.env["PATH"] ?? "").split(delimiter);
}

/** PATHにあるか。 */
async function onPath(name: string): Promise<boolean> {
  for (const directory of pathEntries()) {
    if ((await isFile(join(directory, name))) || (await isFile(join(directory, `${name}.exe`)))) {
      return true;
    }
  }
  return false;
}

/** `git` の最初の行。走らせられない、または空なら `undefined`。 */
async function gitFirstLine(root: string, args: readonly string[]): Promise<string | undefined> {
  try {
    const result = await runProcess("git", ["-C", root, ...args], root);
    if (result.code !== 0) {
      return undefined;
    }
    const line = (result.stdout.toString("utf8").split("\n")[0] ?? "").trim();
    return line === "" ? undefined : line;
  } catch {
    return undefined;
  }
}
