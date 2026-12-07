// `pnpm ward check` と `pnpm ward fullcheck`：チェックアウトのすべての検査をまとめて走らせる。
//
// 項目（表の Item 列と、`--only` / `--skip` が取る名前）は `items.ts` が持つ。
// 扱うのはルートのワークスペースだけで、どの項目も公開版の中でそのまま動く。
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

import { createLogDir, writeLog } from "../../lib/check-log.ts";
import { isDirectory, isFile } from "../../lib/fs.ts";
import { describeError } from "../../lib/json.ts";
import { compareCodePoints } from "../../lib/order.ts";
import { lowerPriority } from "../../lib/priority.ts";
import { runProcess } from "../../lib/process.ts";
import { nowUtc } from "../../lib/time.ts";
import {
  type Plan,
  type Program,
  PLACES,
  branchPoint,
  changedFiles,
  commentOnlyFiles,
  defaultBase,
  Graph,
  linesOf,
  loadCheckPlaces,
  plan,
  touchesRules,
} from "./changed.ts";
import { type CheckKind, type Item, type WardTask, checkItems } from "./items.ts";
import { type Row, formatSeconds, tableLines } from "./table.ts";
import { type Heavy, type Flaky, buildTests, mergeHeavy, runTests } from "./test-runner.ts";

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

/** 引数の読みの結果。 */
type ParsedArguments =
  | { readonly kind: "ok"; readonly arguments: CheckArguments }
  | { readonly kind: "help"; readonly message: string }
  | { readonly kind: "error"; readonly message: string };

/** 引数の説明。`--help` で出す。 */
function usage(kind: CheckKind): string {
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

/** 引数を読む。誤りは文にして返す（呼び手は2で終わる）。 */
export function parseArguments(kind: CheckKind, args: readonly string[]): ParsedArguments {
  if (args.includes("--help") || args.includes("-h")) {
    return { kind: "help", message: usage(kind) };
  }
  const changedArguments = extractChanged(args);
  if (changedArguments.kind === "error") {
    return {
      kind: "error",
      message: `${changedArguments.message}\nusage: pnpm ward ${kind} [options]`,
    };
  }
  const { rest, changed } = changedArguments;
  const heavySinceCount = rest.filter(
    (argument) => argument === "--heavy-since" || argument.startsWith("--heavy-since="),
  ).length;
  if (heavySinceCount > 1) {
    return {
      kind: "error",
      message: `--heavy-since: written more than once\nusage: pnpm ward ${kind} [options]`,
    };
  }
  let values;
  try {
    values = parseArgs({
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
  } catch (error) {
    return {
      kind: "error",
      message: `${describeError(error)}\nusage: pnpm ward ${kind} [options]`,
    };
  }
  if (kind === "fullcheck") {
    if (values.values["heavy-since"] !== undefined) {
      return {
        kind: "error",
        message: "--heavy-since: only `check` takes it\nusage: pnpm ward fullcheck [options]",
      };
    }
    if (values.values["build-only"] === true) {
      return {
        kind: "error",
        message: "--build-only: only `check` takes it\nusage: pnpm ward fullcheck [options]",
      };
    }
  }
  const jobsText = values.values.j;
  let jobs: number | undefined;
  if (jobsText !== undefined) {
    if (!/^[1-9][0-9]*$/u.test(jobsText)) {
      return {
        kind: "error",
        message: `-j: a positive number is expected: ${jobsText}\nusage: pnpm ward ${kind} [options]`,
      };
    }
    jobs = Number(jobsText);
  }
  return {
    kind: "ok",
    arguments: {
      kind,
      quick: values.values.quick === true,
      changed,
      only: values.values.only ?? [],
      skip: values.values.skip ?? [],
      heavySince: values.values["heavy-since"],
      buildOnly: values.values["build-only"] === true,
      jobs,
    },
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
):
  | { readonly kind: "ok"; readonly jobs: number }
  | { readonly kind: "error"; readonly message: string } {
  if (flag !== undefined) {
    return { kind: "ok", jobs: flag };
  }
  const text = env[JOBS_ENV];
  if (text === undefined) {
    return { kind: "ok", jobs: parallelism };
  }
  if (!/^[1-9][0-9]*$/u.test(text)) {
    return { kind: "error", message: `${JOBS_ENV}: a positive number is expected: ${text}` };
  }
  return { kind: "ok", jobs: Number(text) };
}

/** 引数から `--changed` と、その値（次の引数が `-` で始まらなければ基点）を取り出す。 */
function extractChanged(args: readonly string[]):
  | {
      readonly kind: "ok";
      readonly rest: readonly string[];
      readonly changed: false | { readonly base: string | null };
    }
  | { readonly kind: "error"; readonly message: string } {
  const rest: string[] = [];
  let changed: false | { readonly base: string | null } = false;
  for (let index = 0; index < args.length; index += 1) {
    const argument = args[index] ?? "";
    if (argument === "--changed") {
      if (changed !== false) {
        return { kind: "error", message: "--changed: written more than once" };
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
        return { kind: "error", message: "--changed: written more than once" };
      }
      const value = argument.slice("--changed=".length);
      changed = { base: value === "" ? null : value };
      continue;
    }
    rest.push(argument);
  }
  return { kind: "ok", rest, changed };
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
  const commentLine =
    commentOnly.length === 0
      ? undefined
      : `comment-only (not counted for tests): ${commentOnly.join(", ")}`;
  const lines: string[] = [];
  if (planValue.kind === "everything") {
    lines.push(
      `--changed ${base}: ${files.toString()} files, everything runs (${planValue.reason})`,
    );
    if (commentLine !== undefined) {
      lines.push(commentLine);
    }
    return lines;
  }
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
  if (commentLine !== undefined) {
    lines.push(commentLine);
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

/** 揺れの一覧を、飛ばした項目と同じ形の1行にする。 */
export function flakyLine(flaky: readonly Flaky[]): string | undefined {
  if (flaky.length === 0) {
    return undefined;
  }
  const parts = flaky.map(
    (entry) => `${entry.package} ${entry.program} (${entry.tests.join(", ")})`,
  );
  return `!! flaky: ${parts.join(", ")}`;
}

/** 失敗した項目について出す行。 */
export function failureTail(
  lines: readonly string[],
  count: number,
  name: string,
): readonly string[] {
  const end = name === "test" ? (slowestListStart(lines) ?? lines.length) : lines.length;
  const tailStart = Math.max(0, end - count);
  if (name !== "test") {
    return lines.slice(tailStart, end);
  }
  const list = failedListRange(lines);
  if (list === undefined || list.end > end) {
    return lines.slice(tailStart, end);
  }
  if (list.end <= tailStart) {
    // 一覧と末尾の30行が離れている。間の出力は出さない。
    return [...lines.slice(list.start, list.end), ...lines.slice(tailStart, end)];
  }
  // 一覧が末尾の30行に重なる。重なった行は1度だけ。
  return lines.slice(Math.min(list.start, tailStart), end);
}

/** 最後の `error: N targets failed:` の一覧の範囲。無ければ `undefined`。 */
export function failedListRange(
  lines: readonly string[],
): { readonly start: number; readonly end: number } | undefined {
  let index = -1;
  for (let position = lines.length - 1; position >= 0; position -= 1) {
    const line = lines[position] ?? "";
    if (line.startsWith("error: ") && line.endsWith(" targets failed:")) {
      const count = line.slice("error: ".length, line.length - " targets failed:".length);
      if (/^[0-9]+$/u.test(count)) {
        index = position;
        break;
      }
    }
  }
  if (index < 0) {
    return undefined;
  }
  const line = lines[index] ?? "";
  const count = Number(line.slice("error: ".length, line.length - " targets failed:".length));
  return { start: index, end: Math.min(index + 1 + count, lines.length) };
}

/** 遅いテストの一覧の見出しの行。無ければ `undefined`。 */
export function slowestListStart(lines: readonly string[]): number | undefined {
  for (let position = lines.length - 1; position >= 0; position -= 1) {
    const line = lines[position] ?? "";
    if (
      line.startsWith("the ") &&
      line.includes(" slowest test programs of ") &&
      line.endsWith(":")
    ) {
      return position;
    }
  }
  return undefined;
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

/** ファイルが無いことによる誤りか。 */
function isMissingFile(error: unknown): boolean {
  return typeof error === "object" && error !== null && "code" in error && error.code === "ENOENT";
}

/** 検査の1項目の結果。 */
export interface RunResult {
  readonly code: number;
  readonly log: Buffer;
}

/** 引数を読み、検査を回して終了コードを返す。`kind` が `fullcheck` なら重いテストも流す。 */
export async function run(root: string, args: readonly string[], kind: CheckKind): Promise<number> {
  // 長く回すので、自分の優先度を「通常より下」に下げる。下げるだけで上げない。
  lowerPriority();
  const parsed = parseArguments(kind, args);
  if (parsed.kind === "help") {
    console.log(parsed.message);
    return 0;
  }
  if (parsed.kind === "error") {
    console.error(parsed.message);
    return 2;
  }
  const options = parsed.arguments;
  const only = cleanNames(options.only);
  const skip = cleanNames(options.skip);
  const jobsValue = jobsOf(options.jobs, process.env, availableParallelism());
  if (jobsValue.kind === "error") {
    console.error(`${jobsValue.message}\nusage: pnpm ward ${kind} [options]`);
    return 2;
  }
  const jobs = jobsValue.jobs;
  try {
    const changed =
      options.changed === false ? undefined : (options.changed.base ?? (await defaultBase(root)));
    // `ja-style` の基点は `--changed` と同じ分岐点。`--changed` を付けなくても、分岐点からの差分を見る。
    const jaBase =
      changed === undefined ? await defaultBase(root) : await branchPoint(root, changed);
    const items = checkItems(jaBase);
    const names = items.map((item) => item.name);
    const unknown = unknownItemMessage(names, only, skip);
    if (unknown !== undefined) {
      console.error(unknown);
      return 2;
    }
    if (!(await onPath("cargo"))) {
      console.error("cargo is not on PATH: cannot run the checks");
      return 2;
    }
    let heavy: Heavy = kind === "fullcheck" ? { kind: "run" } : { kind: "skip" };
    let changedLine: readonly string[] | undefined;
    if (changed !== undefined) {
      const files = await changedFiles(root, changed);
      const commentOnly = await commentOnlyFiles(root, changed);
      const graph = await Graph.load(root);
      const places = [...PLACES, ...(await loadCheckPlaces(root))];
      const planValue = plan(files, commentOnly, graph, places);
      heavy = mergeHeavy(heavy, heavyScope(planValue, files, graph));
      changedLine = applyPlan(items, planValue, changed, files.length, commentOnly);
    }
    if (options.heavySince !== undefined) {
      const files = await changedFiles(root, options.heavySince);
      const commentOnly = await commentOnlyFiles(root, options.heavySince);
      const graph = await Graph.load(root);
      const places = [...PLACES, ...(await loadCheckPlaces(root))];
      const planValue = plan(files, commentOnly, graph, places);
      heavy = mergeHeavy(heavy, heavyScope(planValue, files, graph));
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
      console.error("no items to run");
      return 2;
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
          "(cardsim-cards, data, app, gui, runner, vision and the TXT tools)",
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
      if (item.task.kind === "tests") {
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
      } else if (item.task.kind === "ward-command") {
        result = await runWardCommand(root, item.task.args);
      } else if (item.task.kind === "ward") {
        result = await runWard(root, item.task.task);
      } else {
        let command = item.task.command;
        if (options.buildOnly && item.build === "no-run") {
          command = [...command, "--no-run"];
          what = command.join(" ");
        }
        const full = withJobs(command, item.build !== "skip", jobs);
        result = await runCommand(full[0] ?? "", full.slice(1), root);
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

    const skippedRows = rows.filter((row) => row.result === "skipped");
    const skipLine =
      skippedRows.length === 0
        ? undefined
        : `!! skipped: ${skippedRows.map((row) => `${row.name} (${row.reason})`).join(", ")}`;
    if (skipLine !== undefined) {
      console.log();
      console.log(skipLine);
    }

    const flakySummary = flakyLine(flaky);
    if (flakySummary !== undefined) {
      console.log();
      console.log(flakySummary);
    }

    const failed = rows.filter((row) => row.result === "failed");
    if (failed.length > 0) {
      console.log();
      console.log("end of the failed items output (full logs below):");
      for (const row of failed) {
        const logPath = join(logDir, `${row.name}.log`);
        console.log();
        const lines = await logLines(logPath);
        const linesName =
          row.name === "test" && failedListRange(lines) !== undefined
            ? "the failed list and the last 30 lines"
            : "the last 30 lines";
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
    if (skipLine !== undefined) {
      summary.push("", skipLine);
    }
    if (flakySummary !== undefined) {
      summary.push("", flakySummary);
    }
    summary.push("", `total ${formatSeconds(total)} s`);
    await writeLog(join(logDir, "summary.txt"), `${summary.join("\n")}\n`);

    return failed.length > 0 ? 1 : 0;
  } catch (error) {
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
  if (task.kind === "node-test") {
    return { program: "node", args: ["--test", "ward"], cwd: root };
  }
  if (task.kind === "npm-deps") {
    return wardCommandParts(root, ["npm-deps"], nodeExecPath);
  }
  if (pnpm === undefined) {
    throw new Error(PNPM_MISSING);
  }
  return { program: pnpm.program, args: [...pnpm.prefix, "--silent", ...task.args], cwd: root };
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
